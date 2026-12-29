// townsign - DayZ/Arma-style town-entrance signs with 3D vector-stroke Cyrillic lettering.
// White enamel rectangular plate with a crisp dark border mounted on two steel posts beside every
// country road entering a town (both grid and organic modes).
//   Front face (facing oncoming traffic entering the town): Cyrillic town name in dark charcoal.
//   Back face  (facing traffic leaving the town):          same Cyrillic name + red diagonal slash.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::MAT_ENAMEL;
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::roads::{dir_x, dir_y, region_of, town_at, KIND_CONN, KIND_STREET, OMT_F, ROAD_HALF};
use worldgen::terrain::Ctx;
use worldgen::signs::GATE;
use worldgen::townname::town_name;

use crate::chunk::surf;
use crate::cyrillic;
use crate::gfx::Pal;
use crate::obstacle::{Obstacle, KIND_POLE};
use crate::shapes::{prism, pt, quad_pts, SCALE};
use crate::signfall::{self, Stood};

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
    // an island with its own roads has listed them, one before every gate (signs.rs)
    if ctx.seed.laid() {
        for i in 0..ctx.signs.len() {
            let s = ctx.signs[i];
            if s.kind == GATE {
                out.push(EntranceSign { x: s.x, y: s.y, dx: s.dx, dy: s.dy, tx: s.tx, ty: s.ty });
            }
        }
        return;
    }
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

pub(crate) fn add_box_oriented(b: &mut Batch, center: Vec3, right: Vec3, up: Vec3, fwd: Vec3, hw: f32, hh: f32, ht: f32, col: Color) {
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

pub fn add_signs(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], obs: &mut Vec<Obstacle>, keep: &mut Vec<[f64; 6]>, stood: &mut Vec<Stood>, cx: i32, cy: i32) {
    if ctx.seed.laid() {
        crate::roadsigns::add(b, ctx, pal, hn, obs, keep, stood, cx, cy);
    }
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
        let post_end = if ctx.seed.civic { g + PLATE_BOTTOM + 0.5 } else { post_top };
        let mut whole = true;
        let mut marks = [b.colors.len(); 4];
        let mut posts = [[0.0; 2]; 2];
        for side in 0..2 {
            let sg = if side == 0 { -1.0 } else { 1.0 };
            let px = lx + rx * post_off * sg;
            let py = ly + ry * post_off * sg;
            let pg = surf(hn, px, py);
            posts[side] = [ox + px, oy + py];
            if signfall::down(ctx, ox + px, oy + py) {
                signfall::stub(b, px, py, pg, 2.4, post_col);
                whole = false;
                marks[side + 1] = b.colors.len();
                continue;
            }
            let post_base = pg - 8.0;
            let post_h = (post_end - post_base).max(20.0);
            prism(b, px, py, post_base, 2.4, post_h, 6, true, post_col);
            obs.push(signfall::gives(Obstacle::circle(KIND_POLE, ox + px, oy + py, 5.0, pg - 2.0, post_top)));
            marks[side + 1] = b.colors.len();
        }
        // Keep bushes/grass clear around the sign base.
        keep.push([s.x, s.y, rx, ry, (plate_w_gu as f64) * 0.5 + 18.0, 28.0]);
        if !whole {
            signfall::keep(stood, b, &posts, &marks[..3]); // (the plate has gone with the first post)
            continue;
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

        if ctx.seed.civic {
            // The village marker keeps the enamel plates.
            // The upper fin and stepped beam carry the star above both faces.
            let beam = base_c + up * (hh + 0.035);
            let red = pal.hex(0xa63326);
            let cream = pal.hex(0xd7ccb3);
            add_box_oriented(b, beam, right_front, up, fwd, hw + 0.04, 0.035, 0.04, cream);
            let crest = beam + up * 0.145;
            add_box_oriented(b, crest, right_front, up, fwd, 0.145, 0.15, 0.034, red);
            for side in [-1.0, 1.0] {
                let n = fwd * side;
                let centre = crest + n * 0.039;
                for j in 0..5 {
                    let tip = |k: i32| {
                        let angle = k as f32 * 0.62831855;
                        let r = if k % 2 == 0 { 0.126 } else { 0.055 };
                        centre + up * (cos(angle) * r) + right_front * (sin(angle) * r)
                    };
                    let i = j * 2;
                    quad_pts(b, centre, tip(i - 1), tip(i), tip(i + 1), crest, pal.hex(0xf5cc70));
                }
                for k in 0..3 {
                    let len = (hw - 0.16) * (3 - k) as f32 / 6.0;
                    let c = beam + right_front * (side * (0.15 + len)) + up * (0.06 + k as f32 * 0.048);
                    add_box_oriented(b, c, right_front, up, fwd, len, 0.019, 0.024, red);
                }
            }
        }
        marks[3] = b.colors.len();
        signfall::keep(stood, b, &posts, &marks);
    }
    b.mat = MAT_PLAIN;
}

// PROP_SIGN variants 0..2 belong to the original streets and editor.
pub(crate) const STOP: u8 = 3;
pub(crate) const CROSSING: u8 = 4;
pub(crate) const NAMES: u8 = 5;
pub(crate) const LIMIT: u8 = 6;

// Enamel road furniture. The post's axis points towards approaching traffic.
// A blue corner plate takes its name from the street line, so the next
// intersection along the same street carries the same Cyrillic inscription.
pub(crate) fn road_sign(b: &mut Batch, pal: &Pal, x: f64, y: f64, g: f64, ux: f64, uy: f64, kind: u8, wx: f64, wy: f64) {
    let up = Vec3::new(0.0, 1.0, 0.0);
    let face = Vec3::new(ux as f32, 0.0, uy as f32);
    let right = Vec3::new(uy as f32, 0.0, -ux as f32);
    let red = pal.hex(0xb32b21);
    let white = pal.hex(0xf3ebd6);
    let blue = pal.hex(0x194573);
    let ink = pal.hex(0x24282c);
    let steel = pal.hex(0x696d6a);
    let c = pt(x, g + 73.0, y);
    b.mat = MAT_ENAMEL;
    prism(b, x, y, g - 5.0, 2.0, if kind == NAMES { 99.0 } else { 78.0 }, 6, true, steel);
    for z in [3.0, 19.0, 35.0] {
        prism(b, x, y, g + z, 2.3, 8.0, 6, false, white);
    }
    if kind == NAMES {
        // Mira, Lenina, Sadovaya, Zavodskaya, Pobedy, Shkolnaya.
        for axis in 0..2 {
            let n = if axis == 0 { right } else { face };
            let u = if axis == 0 { face * -1.0 } else { right };
            let line = if axis == 0 { wy } else { wx };
            let key = (line / OMT_F).round() as i32;
            // Keep the two axes disjoint so a junction cannot repeat one name.
            let word = match (key % 3 + 3) % 3 + axis * 3 {
                0 => vec![15,11,19,3],
                1 => vec![14,8,16,11,16,3],
                2 => vec![20,3,7,17,5,3,34],
                3 => vec![10,3,5,17,7,20,13,3,34],
                4 => vec![18,17,4,8,7,30],
                _ => vec![27,13,17,14,31,16,3,34],
            };
            let mid = c + up * (axis as f32 * 0.18);
            add_box_oriented(b, mid, u, up, n, 0.38, 0.078, 0.018, white);
            add_box_oriented(b, mid, u, up, n, 0.37, 0.068, 0.021, blue);
            for side in [-1.0, 1.0] {
                cyrillic::add_text(b, mid + n * (side * 0.025), u * side, up, n * side, &word, 0.68, 0.092, 0.005, white);
            }
        }
    } else if kind == STOP {
        // Red octagon at the stop line.
        for layer in 0..3 {
            let r = if layer == 2 { 0.147 } else { 0.166 };
            let z = if layer == 0 { 0.019 } else { 0.022 + layer as f32 * 0.003 };
            let mid = c + face * z;
            let vertex = |k: i32| {
                let angle = (k as f32 + 0.5) * 0.7853982;
                mid + right * (r * cos(angle)) + up * (r * sin(angle))
            };
            for i in 0..8 {
                crate::shapes::tri_pts(b, mid, vertex(i), vertex(i+1), if layer == 0 { c + face } else { c }, if layer == 0 { steel } else if layer == 1 { white } else { red });
            }
        }
        cyrillic::add_text(b, c + face * 0.033, right, up, face, &[20,21,17,18], 0.23, 0.078, 0.006, white);
    } else if kind == CROSSING {
        // Pedestrian crossing, blue ground and a white triangle.
        let at = |u,h| c + right * u + up * h + face * 0.036;
        add_box_oriented(b, c + face * 0.022, right, up, face, 0.155, 0.155, 0.008, blue);
        crate::shapes::tri_pts(b, at(-0.14,-0.12), at(0.14,-0.12), at(0.0,0.14), c, white);
        let mid = c + face * 0.04;
        crate::shapes::disc(b, mid + up * 0.049, right, up, c, 1.6, ink);
        for seg in [(0.0,0.025,-0.012,-0.042),(-0.01,-0.04,0.043,-0.089),(-0.01,-0.04,-0.056,-0.09),(-0.028,-0.005,0.036,-0.033)] {
            cyrillic::add_stroke_quad(b, mid, right, up, face, seg.0, seg.1, seg.2, seg.3, 0.009, ink);
        }
    } else {
        // 40 km/h on the narrower organic streets.
        crate::shapes::disc(b, c + face * 0.021, right, up, c + face, 15.0, steel);
        crate::shapes::disc(b, c + face * 0.024, right, up, c, 15.0, red);
        crate::shapes::disc(b, c + face * 0.028, right, up, c, 12.0, white);
        let mid = c + face * 0.032;
        cyrillic::add_text(b, mid + right * 0.045, right, up, face, &[17], 0.07, 0.118, 0.009, ink);
        for seg in [(-0.028,0.058,-0.028,-0.058),(-0.028,0.058,-0.083,-0.018),(-0.083,-0.018,-0.008,-0.018)] {
            cyrillic::add_stroke_quad(b, mid, right, up, face, seg.0, seg.1, seg.2, seg.3, 0.009, ink);
        }
    }
    b.mat = MAT_PLAIN;
}
