// townsign - DayZ/Arma-style town-entrance signs with 3D vector-stroke Cyrillic lettering.
// White enamel rectangular plate with a crisp dark border mounted on two steel posts beside every
// country road entering a town (both grid and organic modes).
//   Front face (facing oncoming traffic entering the town): Cyrillic town name in dark charcoal.
//   Back face  (facing traffic leaving the town):          same Cyrillic name + red diagonal slash.

use fang::batch::{Batch, MAT_ENAMEL, MAT_PLAIN};
use fang::color::Color;
use fang::math::Vec3;
use worldgen::roads::{dir_x, dir_y, region_of, town_at, KIND_CONN, KIND_STREET, OMT_F, ROAD_HALF};
use worldgen::terrain::Ctx;
use worldgen::townname::town_name;

use crate::chunk::surf;
use crate::cyrillic;
use crate::gfx::Pal;
use crate::obstacle::{Obstacle, KIND_POLE};
use crate::shapes::{prism, pt, quad_pts, SCALE};

const SC: f32 = SCALE as f32;
const SHOULDER_OFF: f64 = ROAD_HALF + 46.0;
const PLATE_H: f32 = 26.0 * SC;
const PLATE_BOTTOM: f64 = 68.0;
const PLATE_THICK: f32 = 1.6 * SC; // half thickness (total 3.2 game units)
const BORDER: f32 = 2.0 * SC;

#[derive(Clone, Copy)]
pub struct EntranceSign {
    pub x: f64,
    pub y: f64,
    pub dx: f64, // unit direction along road ENTERING the town
    pub dy: f64,
    pub tx: i32,
    pub ty: i32,
}

fn push_unique(out: &mut Vec<EntranceSign>, s: EntranceSign) {
    for i in 0..out.len() {
        let ex = out[i].x - s.x;
        let ey = out[i].y - s.y;
        if ex * ex + ey * ey < 220.0 * 220.0 {
            return;
        }
    }
    out.push(s);
}

// Find all town-entrance signs owned by chunk (cx, cy).
pub fn list_signs(ctx: &Ctx, cx: i32, cy: i32, out: &mut Vec<EntranceSign>) {
    out.clear();
    let x_lo = (cx as f64) * 1000.0;
    let y_lo = (cy as f64) * 1000.0;
    let x_hi = x_lo + 1000.0;
    let y_hi = y_lo + 1000.0;

    // 1. Grid lattice transitions: KIND_CONN <-> KIND_STREET.
    for k in 0..ctx.lat.nseg {
        let seg = ctx.lat.seg[k];
        let k0 = ctx.lat.at(seg[0], seg[1]);
        let k1 = ctx.lat.at(seg[2], seg[3]);
        let (ax, ay, bx, by) = if k0 == KIND_CONN && k1 == KIND_STREET {
            (seg[0], seg[1], seg[2], seg[3])
        } else if k1 == KIND_CONN && k0 == KIND_STREET {
            (seg[2], seg[3], seg[0], seg[1])
        } else {
            continue;
        };
        let tx = region_of(bx);
        let ty = region_of(by);
        if !town_at(&ctx.seed, tx, ty).ok {
            continue;
        }
        let dx = (bx - ax) as f64;
        let dy = (by - ay) as f64;
        let rx = -dy; // right-hand shoulder for traffic moving along (dx, dy)
        let ry = dx;
        let sx = (ax as f64) * OMT_F + dx * (0.55 * OMT_F) + rx * SHOULDER_OFF;
        let sy = (ay as f64) * OMT_F + dy * (0.55 * OMT_F) + ry * SHOULDER_OFF;
        if sx < x_lo || sx >= x_hi || sy < y_lo || sy >= y_hi {
            continue;
        }
        if ctx.depth(sx, sy) >= -20.0 {
            continue;
        }
        push_unique(out, EntranceSign { x: sx, y: sy, dx: dx, dy: dy, tx: tx, ty: ty });
    }

    // 2. Organic mode transitions: virtual stubs leaving a KIND_CONN node into a town ring.
    for k in 0..ctx.lat.nvirt {
        let v = ctx.lat.virt[k];
        let vx = v[0];
        let vy = v[1];
        let d = v[2];
        if ctx.lat.at(vx, vy) != KIND_CONN {
            continue;
        }
        let dxi = dir_x(d);
        let dyi = dir_y(d);
        let tx = region_of(vx + dxi);
        let ty = region_of(vy + dyi);
        if !town_at(&ctx.seed, tx, ty).ok {
            continue;
        }
        let dx = dxi as f64;
        let dy = dyi as f64;
        let rx = -dy;
        let ry = dx;
        let sx = (vx as f64) * OMT_F + dx * 360.0 + rx * SHOULDER_OFF;
        let sy = (vy as f64) * OMT_F + dy * 360.0 + ry * SHOULDER_OFF;
        if sx < x_lo || sx >= x_hi || sy < y_lo || sy >= y_hi {
            continue;
        }
        if ctx.depth(sx, sy) >= -20.0 {
            continue;
        }
        push_unique(out, EntranceSign { x: sx, y: sy, dx: dx, dy: dy, tx: tx, ty: ty });
    }
}

fn add_box_oriented(b: &mut Batch, center: Vec3, right: Vec3, up: Vec3, fwd: Vec3, hw: f32, hh: f32, ht: f32, col: Color) {
    let c000 = center + right * -hw + up * -hh + fwd * -ht;
    let c100 = center + right * hw + up * -hh + fwd * -ht;
    let c110 = center + right * hw + up * hh + fwd * -ht;
    let c010 = center + right * -hw + up * hh + fwd * -ht;
    let c001 = center + right * -hw + up * -hh + fwd * ht;
    let c101 = center + right * hw + up * -hh + fwd * ht;
    let c111 = center + right * hw + up * hh + fwd * ht;
    let c011 = center + right * -hw + up * hh + fwd * ht;
    quad_pts(b, c000, c100, c110, c010, center, col); // -fwd face
    quad_pts(b, c101, c001, c011, c111, center, col); // +fwd face
    quad_pts(b, c001, c000, c010, c011, center, col); // -right face
    quad_pts(b, c100, c101, c111, c110, center, col); // +right face
    quad_pts(b, c010, c110, c111, c011, center, col); // +up face
    quad_pts(b, c001, c101, c100, c000, center, col); // -up face
}

pub fn add_signs(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], obs: &mut Vec<Obstacle>, keep: &mut Vec<[f64; 6]>, cx: i32, cy: i32) {
    let mut signs: Vec<EntranceSign> = Vec::new();
    list_signs(ctx, cx, cy, &mut signs);
    if signs.is_empty() {
        return;
    }
    let ox = (cx as f64) * 1000.0;
    let oy = (cy as f64) * 1000.0;
    let post_col = pal.hex(0x7e848a);
    let border_col = pal.hex(0x1c1e20);
    let white_col = pal.marker;
    let ink_col = pal.hex(0x16181a);
    let slash_col = pal.hex(0xb82824);

    for i in 0..signs.len() {
        let s = signs[i];
        let name = town_name(&ctx.seed, s.tx, s.ty);
        if name.len == 0 {
            continue;
        }
        let lx = s.x - ox;
        let ly = s.y - oy;
        let g = surf(hn, lx, ly);

        // Compute sign width from name length in game units, then scale to Fang units.
        let raw_w = 20.0 + (name.len as f32) * 11.2;
        let plate_w_gu = raw_w.max(78.0).min(156.0);
        let plate_w = plate_w_gu * SC;
        let hw = 0.5 * plate_w;
        let hh = 0.5 * PLATE_H;
        let plate_h_gu = (PLATE_H / SC) as f64;

        // World/Fang basis: shapes::pt maps game (x, elev, y) -> Fang (x * 0.01, elev * 0.01, y * 0.01).
        let base_c = pt(lx, g + PLATE_BOTTOM + 0.5 * plate_h_gu, ly);
        let up = Vec3::new(0.0, 1.0, 0.0);
        let fwd = (pt(lx + s.dx, g, ly + s.dy) - pt(lx, g, ly)).normalized();
        // Right-hand shoulder vector (-dy, dx) in world coordinates matches viewer's right when
        // facing into the town along (+dx, +dy).
        let rx = -s.dy;
        let ry = s.dx;
        let right_front = (pt(lx + rx, g, ly + ry) - pt(lx, g, ly)).normalized();

        // Two steel posts supporting the sign plate (capped just inside the top of the plate so sloped ground never pokes a post above the border).
        b.mat = MAT_PLAIN;
        let post_off = (plate_w_gu as f64) * 0.5 * 0.68;
        let post_top = g + PLATE_BOTTOM + plate_h_gu - 4.0;
        for side in 0..2 {
            let sg = if side == 0 { -1.0 } else { 1.0 };
            let px = lx + rx * post_off * sg;
            let py = ly + ry * post_off * sg;
            let pg = surf(hn, px, py);
            let post_base = pg - 8.0;
            let post_h = (post_top - post_base).max(20.0);
            prism(b, px, py, post_base, 2.4, post_h, 6, true, post_col);
            obs.push(Obstacle::circle(KIND_POLE, ox + px, oy + py, 5.0, pg - 2.0, post_top));
        }

        // Enamel plate: dark backing/border box.
        b.mat = MAT_ENAMEL;
        add_box_oriented(b, base_c, right_front, up, fwd, hw, hh, PLATE_THICK, border_col);

        // Front face (facing incoming traffic: normal = -fwd).
        let n_front = fwd * -1.0;
        let white_front_c = base_c + n_front * (PLATE_THICK + 0.35 * SC);
        quad_pts(
            b,
            white_front_c + right_front * -(hw - BORDER) + up * -(hh - BORDER),
            white_front_c + right_front * (hw - BORDER) + up * -(hh - BORDER),
            white_front_c + right_front * (hw - BORDER) + up * (hh - BORDER),
            white_front_c + right_front * -(hw - BORDER) + up * (hh - BORDER),
            base_c,
            white_col,
        );
        let text_front_c = base_c + n_front * (PLATE_THICK + 0.8 * SC);
        let text_w = plate_w - BORDER * 2.0 - 9.0 * SC;
        let cell_h = PLATE_H - BORDER * 2.0 - 8.0 * SC;
        cyrillic::add_text(b, text_front_c, right_front, up, n_front, &name.cyr[..name.len], text_w, cell_h, 0.85 * SC, ink_col);

        // Back face (facing outgoing traffic: normal = +fwd, viewer's right = -right_front).
        let n_back = fwd;
        let right_back = right_front * -1.0;
        let white_back_c = base_c + n_back * (PLATE_THICK + 0.35 * SC);
        quad_pts(
            b,
            white_back_c + right_back * -(hw - BORDER) + up * -(hh - BORDER),
            white_back_c + right_back * (hw - BORDER) + up * -(hh - BORDER),
            white_back_c + right_back * (hw - BORDER) + up * (hh - BORDER),
            white_back_c + right_back * -(hw - BORDER) + up * (hh - BORDER),
            base_c,
            white_col,
        );
        let text_back_c = base_c + n_back * (PLATE_THICK + 0.8 * SC);
        cyrillic::add_text(b, text_back_c, right_back, up, n_back, &name.cyr[..name.len], text_w, cell_h, 0.85 * SC, ink_col);

        // Red diagonal "leaving town" slash on the back face (bottom-left to top-right).
        let slash_c = base_c + n_back * (PLATE_THICK + 1.2 * SC);
        cyrillic::add_stroke_quad(
            b,
            slash_c,
            right_back,
            up,
            n_back,
            -(hw - BORDER - 1.2 * SC),
            -(hh - BORDER - 1.2 * SC),
            hw - BORDER - 1.2 * SC,
            hh - BORDER - 1.2 * SC,
            1.7 * SC,
            slash_col,
        );

        // Keep bushes/grass clear around the sign base.
        keep.push([s.x, s.y, rx, ry, (plate_w_gu as f64) * 0.5 + 18.0, 28.0]);
    }
    b.mat = MAT_PLAIN;
}
