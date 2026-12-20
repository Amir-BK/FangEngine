// town - the road lattice of a chunk (asphalt, kerbs, centre dashes, junction squares draped on the ground) and the simple box
// buildings on the lots beside the roads (walls, plinth, gable or flat roof, door and windows, colours by hash from the palette).

use fang::batch::Batch;
use fang::color::Color;
use fang::math::Vec3;
use worldgen::hash::hash2;
use worldgen::rng::MixRng;
use worldgen::roads::{dir_x, dir_y, OMT, WN};
use worldgen::terrain::{Ctx, STOREY};

use crate::chunk::LIFT_N;
use crate::gfx::Pal;
use crate::shapes::{pt, quad_pts, tri_pts};

const HALF: f64 = 120.0; // half of the road width (ROAD_W 240)
const CURB_IN: f64 = 95.0;
const LIFT_ASPHALT: f64 = 5.0;
const LIFT_KERB: f64 = 7.0;
const LIFT_DASH: f64 = 8.0;
const STEP: f64 = 96.0; // 10 steps per 960-unit segment

// A node of the lattice that is not just the straight middle of a road gets a junction square and its kerbs stop short.
fn open_node(ctx: &Ctx, x: i32, y: i32) -> bool {
    let n = ctx.lat.at(x, y - 1) != 0;
    let e = ctx.lat.at(x + 1, y) != 0;
    let s = ctx.lat.at(x, y + 1) != 0;
    let w = ctx.lat.at(x - 1, y) != 0;
    let deg = (n as i32) + (e as i32) + (s as i32) + (w as i32);
    if deg == 2 && ((n && s) || (e && w)) {
        return false;
    }
    true
}

// A flat quad on the ground in the frame of a road: origin (ax, ay), direction (dx, dy), t along it, o across (to the left).
fn road_quad(b: &mut Batch, ctx: &Ctx, lifts: &mut Vec<u8>, ox: f64, oy: f64, ax: f64, ay: f64, dx: f64, dy: f64, t0: f64, t1: f64, o0: f64, o1: f64, lift: f64, col: Color) {
    let nx = -dy;
    let ny = dx;
    let x00 = ax + dx * t0 + nx * o0;
    let y00 = ay + dy * t0 + ny * o0;
    let x10 = ax + dx * t1 + nx * o0;
    let y10 = ay + dy * t1 + ny * o0;
    let x11 = ax + dx * t1 + nx * o1;
    let y11 = ay + dy * t1 + ny * o1;
    let x01 = ax + dx * t0 + nx * o1;
    let y01 = ay + dy * t0 + ny * o1;
    let h00 = ctx.ground(x00, y00) + lift;
    let h10 = ctx.ground(x10, y10) + lift;
    let h11 = ctx.ground(x11, y11) + lift;
    let h01 = ctx.ground(x01, y01) + lift;
    // remember the lift of the asphalt and kerbs for whoever stands here (lane markings are too thin to matter)
    if lift < LIFT_DASH && lifts.len() == LIFT_N * LIFT_N {
        let cell = 1000.0 / (LIFT_N as f64);
        let cx0 = (((x00.min(x11) - ox) / cell).floor() as i32).max(0);
        let cx1 = (((x00.max(x11) - ox) / cell).ceil() as i32).min(LIFT_N as i32);
        let cy0 = (((y00.min(y11) - oy) / cell).floor() as i32).max(0);
        let cy1 = (((y00.max(y11) - oy) / cell).ceil() as i32).min(LIFT_N as i32);
        for yy in cy0..cy1 {
            for xx in cx0..cx1 {
                let i = (yy as usize) * LIFT_N + (xx as usize);
                if (lifts[i] as f64) < lift {
                    lifts[i] = lift as u8;
                }
            }
        }
    }
    let low = h00.min(h10).min(h11).min(h01) - 200.0;
    let below = pt((x00 + x11) * 0.5 - ox, low, (y00 + y11) * 0.5 - oy);
    quad_pts(b, pt(x00 - ox, h00, y00 - oy), pt(x10 - ox, h10, y10 - oy), pt(x11 - ox, h11, y11 - oy), pt(x01 - ox, h01, y01 - oy), below, col);
}

pub fn add_roads(b: &mut Batch, ctx: &Ctx, pal: &Pal, lifts: &mut Vec<u8>, cx: i32, cy: i32) {
    let x_lo = (cx as f64) * 1000.0;
    let y_lo = (cy as f64) * 1000.0;
    let x_hi = x_lo + 1000.0;
    let y_hi = y_lo + 1000.0;
    let o = OMT as f64;
    for k in 0..ctx.lat.nseg {
        let s = ctx.lat.seg[k];
        let ax = (s[0] as f64) * o;
        let ay = (s[1] as f64) * o;
        let bx = (s[2] as f64) * o;
        let by = (s[3] as f64) * o;
        if ax.max(bx) + 130.0 < x_lo || ax.min(bx) - 130.0 >= x_hi || ay.max(by) + 130.0 < y_lo || ay.min(by) - 130.0 >= y_hi {
            continue;
        }
        let horizontal = s[1] == s[3];
        let dx = if horizontal { 1.0 } else { 0.0 };
        let dy = if horizontal { 0.0 } else { 1.0 };
        let open_a = open_node(ctx, s[0], s[1]);
        let open_b = open_node(ctx, s[2], s[3]);
        let kt0 = if open_a { HALF } else { 0.0 };
        let kt1 = if open_b { o - HALF } else { o };
        for st in 0..10 {
            let t0 = (st as f64) * STEP;
            let t1 = t0 + STEP;
            let mx = ax + dx * (t0 + t1) * 0.5;
            let my = ay + dy * (t0 + t1) * 0.5;
            if mx < x_lo || mx >= x_hi || my < y_lo || my >= y_hi {
                continue;
            }
            let patch = hash2(s[0] * 11 + (st as i32), s[1] * 7 + s[3] * 3, 91) > 0.82;
            let asphalt = if patch { pal.asphalt_patch } else { pal.asphalt };
            road_quad(b, ctx, lifts, x_lo, y_lo, ax, ay, dx, dy, t0, t1, -CURB_IN, CURB_IN, LIFT_ASPHALT, asphalt);
            let k0 = t0.max(kt0);
            let k1 = t1.min(kt1);
            if k1 > k0 {
                road_quad(b, ctx, lifts, x_lo, y_lo, ax, ay, dx, dy, k0, k1, CURB_IN, HALF, LIFT_KERB, pal.kerb);
                road_quad(b, ctx, lifts, x_lo, y_lo, ax, ay, dx, dy, k0, k1, -HALF, -CURB_IN, LIFT_KERB, pal.kerb);
            }
            if st % 2 == 0 && t0 >= kt0 && t1 <= kt1 {
                road_quad(b, ctx, lifts, x_lo, y_lo, ax, ay, dx, dy, t0 + 16.0, t1 - 16.0, -5.0, 5.0, LIFT_DASH, pal.dash);
            }
        }
    }
    // junction squares
    for gy in 0..WN {
        for gx in 0..WN {
            if ctx.lat.kind[(gy * WN + gx) as usize] == 0 {
                continue;
            }
            let nx = ctx.lat.x0 + gx;
            let ny = ctx.lat.y0 + gy;
            let px = (nx as f64) * o;
            let py = (ny as f64) * o;
            if px < x_lo || px >= x_hi || py < y_lo || py >= y_hi {
                continue;
            }
            if open_node(ctx, nx, ny) {
                road_quad(b, ctx, lifts, x_lo, y_lo, px, py, 1.0, 0.0, -HALF, HALF, -HALF, HALF, LIFT_ASPHALT, pal.asphalt);
            }
        }
    }
}

pub fn add_buildings(b: &mut Batch, ctx: &Ctx, pal: &Pal, cx: i32, cy: i32) {
    let x_lo = (cx as f64) * 1000.0;
    let y_lo = (cy as f64) * 1000.0;
    let x_hi = x_lo + 1000.0;
    let y_hi = y_lo + 1000.0;
    for k in 0..ctx.nlots {
        let lot = ctx.lots[k];
        let lcx = (lot.x * OMT) as f64;
        let lcy = (lot.y * OMT) as f64;
        if lcx < x_lo || lcx >= x_hi || lcy < y_lo || lcy >= y_hi {
            continue;
        }
        let mut key = ctx.seed.key();
        key.word("bld");
        key.int(lot.x as i64);
        key.int(lot.y as i64);
        let mut r = MixRng::from_key(&key);
        let w = 520.0 + r.next() * 280.0;
        let d = 400.0 + r.next() * 220.0;
        let front_b = 690.0 - r.next() * 40.0;
        let shift = (r.next() - 0.5) * 80.0;
        let mut storeys = 1 + (r.next() * (if lot.town { 3.0 } else { 2.0 })) as i32;
        if storeys > 3 {
            storeys = 3;
        }
        let mut wi = (r.next() * 4.0) as usize;
        if wi > 3 {
            wi = 3;
        }
        let mut ri = (r.next() * 4.0) as usize;
        if ri > 3 {
            ri = 3;
        }
        let pitched = r.next() < 0.7;
        let ridge_lat = r.next() < 0.7;
        let wall = pal.walls[wi];
        let roof = pal.roofs[ri];
        let fx = dir_x(lot.front) as f64;
        let fy = dir_y(lot.front) as f64;
        let lx = -fy;
        let ly = fx;
        let a0 = -w * 0.5 + shift;
        let a1 = w * 0.5 + shift;
        let b0 = front_b - d;
        let b1 = front_b;
        // corners (back-left, back-right, front-right, front-left) in game coordinates
        let mut cxs = [0.0f64; 4];
        let mut cys = [0.0f64; 4];
        let ab = [[a0, b0], [a1, b0], [a1, b1], [a0, b1]];
        for i in 0..4 {
            cxs[i] = lcx + lx * ab[i][0] + fx * ab[i][1];
            cys[i] = lcy + ly * ab[i][0] + fy * ab[i][1];
        }
        let mut floor_y = 1.0e9;
        for i in 0..4 {
            let g = ctx.ground(cxs[i], cys[i]);
            if g < floor_y {
                floor_y = g;
            }
        }
        floor_y -= 10.0;
        let base = ctx.lot_h[k];
        let top = base + (storeys as f64) * STOREY;
        let plinth_top = base + 18.0;
        let ox = x_lo;
        let oy = y_lo;
        let mid_x = lcx + lx * (shift) + fx * (b0 + b1) * 0.5;
        let mid_y = lcy + ly * (shift) + fy * (b0 + b1) * 0.5;
        let inside = pt(mid_x - ox, (floor_y + top) * 0.5, mid_y - oy);
        // walls
        for i in 0..4 {
            let j = (i + 1) % 4;
            let p0 = pt(cxs[i] - ox, floor_y, cys[i] - oy);
            let p1 = pt(cxs[j] - ox, floor_y, cys[j] - oy);
            let q1 = pt(cxs[j] - ox, plinth_top, cys[j] - oy);
            let q0 = pt(cxs[i] - ox, plinth_top, cys[i] - oy);
            quad_pts(b, p0, p1, q1, q0, inside, pal.plinth);
            let t1 = pt(cxs[j] - ox, top, cys[j] - oy);
            let t0 = pt(cxs[i] - ox, top, cys[i] - oy);
            quad_pts(b, q0, q1, t1, t0, inside, wall);
        }
        // roof
        let rh = (if ridge_lat { d } else { w }) * 0.32;
        if pitched {
            let mut pxs = [Vec3::ZERO; 4];
            let mut mids = [Vec3::ZERO; 4]; // ridge height above the middle of edge i
            for i in 0..4 {
                let j = (i + 1) % 4;
                pxs[i] = pt(cxs[i] - ox, top, cys[i] - oy);
                mids[i] = pt((cxs[i] + cxs[j]) * 0.5 - ox, top + rh, (cys[i] + cys[j]) * 0.5 - oy);
            }
            if ridge_lat {
                // ridge from the middle of edge 3 to the middle of edge 1: slopes on edges 0 and 2, gables on 3 and 1
                quad_pts(b, pxs[0], pxs[1], mids[1], mids[3], inside, roof);
                quad_pts(b, pxs[2], pxs[3], mids[3], mids[1], inside, roof);
                tri_pts(b, pxs[3], pxs[0], mids[3], inside, wall);
                tri_pts(b, pxs[1], pxs[2], mids[1], inside, wall);
            } else {
                quad_pts(b, pxs[1], pxs[2], mids[2], mids[0], inside, roof);
                quad_pts(b, pxs[3], pxs[0], mids[0], mids[2], inside, roof);
                tri_pts(b, pxs[0], pxs[1], mids[0], inside, wall);
                tri_pts(b, pxs[2], pxs[3], mids[2], inside, wall);
            }
        } else {
            quad_pts(b, pt(cxs[0] - ox, top + 6.0, cys[0] - oy), pt(cxs[1] - ox, top + 6.0, cys[1] - oy), pt(cxs[2] - ox, top + 6.0, cys[2] - oy), pt(cxs[3] - ox, top + 6.0, cys[3] - oy), inside, roof);
        }
        // door and windows on the front wall (a hair in front of it)
        let fb = b1 + 2.0;
        let am = (a0 + a1) * 0.5;
        let door_hw = 32.0;
        let fgx = lcx + fx * fb;
        let fgy = lcy + fy * fb;
        quad_pts(
            b,
            pt(fgx + lx * (am - door_hw) - ox, base + 18.0, fgy + ly * (am - door_hw) - oy),
            pt(fgx + lx * (am + door_hw) - ox, base + 18.0, fgy + ly * (am + door_hw) - oy),
            pt(fgx + lx * (am + door_hw) - ox, base + 78.0, fgy + ly * (am + door_hw) - oy),
            pt(fgx + lx * (am - door_hw) - ox, base + 78.0, fgy + ly * (am - door_hw) - oy),
            inside,
            pal.door,
        );
        for s in 0..storeys {
            let wy = base + (s as f64) * STOREY + 40.0;
            for side in 0..3 {
                if side == 1 && s == 0 {
                    continue;
                }
                let ac = am + (((side as f64) - 1.0) * w * 0.3);
                quad_pts(
                    b,
                    pt(fgx + lx * (ac - 24.0) - ox, wy, fgy + ly * (ac - 24.0) - oy),
                    pt(fgx + lx * (ac + 24.0) - ox, wy, fgy + ly * (ac + 24.0) - oy),
                    pt(fgx + lx * (ac + 24.0) - ox, wy + 34.0, fgy + ly * (ac + 24.0) - oy),
                    pt(fgx + lx * (ac - 24.0) - ox, wy + 34.0, fgy + ly * (ac - 24.0) - oy),
                    inside,
                    pal.glass,
                );
            }
        }
    }
}
