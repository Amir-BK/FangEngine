// airfield - the geometry of an airfield (worldgen::airfield has where it is and how the terrain is levelled for it): the runway and
// apron as surface layers that follow the terrain mesh exactly like roads (town::road_poly), centre dashes and threshold bars, the
// white edge markers every 50 m, the hangar and the windsock, and the dirt track to the nearest road. Layers (lift above the mesh):
// runway and track 3, apron 4, markings 6; the roads of towns are at 5 and above, and no layer shares a plane with another.

use fang::batch::{Batch, MAT_DIRT, MAT_GROUND, MAT_PLAIN, MAT_SIDING, MAT_TILE, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::airfield::{Airfield, HALF_LEN, HALF_WID};
use worldgen::terrain::Ctx;

use crate::chunk::surf;
use crate::gfx::Pal;
use crate::obstacle::{Obstacle, KIND_BOX, KIND_POLE, RIDGE_U};
use crate::shapes::{pt, prism, quad_pts, tri_pts};
use crate::town::{road_poly, strip};

const LIFT_RUNWAY: f64 = 3.0;
const LIFT_APRON: f64 = 4.0;
const LIFT_TRACK: f64 = 3.0;
const LIFT_MARK: f64 = 6.0;
const TRACK_HW: f64 = 60.0; // a 4 m wide dirt track
const MARKER_STEP: f64 = HALF_LEN * 2.0 / 12.0; // 50 m
const HANGAR_WALL: f64 = 200.0;
const HANGAR_RISE: f64 = 120.0;
const POLE_H: f64 = 330.0;

// A rectangle of the runway frame as a chunk-local polygon (u0..u1 along the runway, v0..v1 across it).
fn rect_poly(af: &Airfield, u0: f64, u1: f64, v0: f64, v1: f64, ox: f64, oy: f64) -> Vec<(f64, f64)> {
    let a = af.world(u0, v0);
    let b = af.world(u1, v0);
    let c = af.world(u1, v1);
    let d = af.world(u0, v1);
    vec![(a.0 - ox, a.1 - oy), (b.0 - ox, b.1 - oy), (c.0 - ox, c.1 - oy), (d.0 - ox, d.1 - oy)]
}

// A small upright box, centre (x, y) chunk-local, half sizes hx along (ax, ay) and hy across, from `base` up `h`.
fn add_box(b: &mut Batch, x: f64, y: f64, base: f64, hx: f64, hy: f64, h: f64, ax: f64, ay: f64, col: Color) {
    let bx = -ay;
    let by = ax;
    let mut cx = [0.0f64; 4];
    let mut cy = [0.0f64; 4];
    let s = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    for i in 0..4 {
        cx[i] = x + ax * hx * s[i][0] + bx * hy * s[i][1];
        cy[i] = y + ay * hx * s[i][0] + by * hy * s[i][1];
    }
    let inside = pt(x, base + h * 0.5, y);
    for i in 0..4 {
        let j = (i + 1) % 4;
        quad_pts(b, pt(cx[i], base, cy[i]), pt(cx[j], base, cy[j]), pt(cx[j], base + h, cy[j]), pt(cx[i], base + h, cy[i]), inside, col);
    }
    quad_pts(b, pt(cx[0], base + h, cy[0]), pt(cx[1], base + h, cy[1]), pt(cx[2], base + h, cy[2]), pt(cx[3], base + h, cy[3]), inside, col);
}

// Is a point inside the chunk (world coordinates against its square)?
fn in_chunk(x: f64, y: f64, x_lo: f64, y_lo: f64) -> bool {
    x >= x_lo && x < x_lo + 1000.0 && y >= y_lo && y < y_lo + 1000.0
}

// Is a point within `m` of the chunk square?
fn near_chunk(x: f64, y: f64, x_lo: f64, y_lo: f64, m: f64) -> bool {
    x >= x_lo - m && x < x_lo + 1000.0 + m && y >= y_lo - m && y < y_lo + 1000.0 + m
}

// The hangar: a box with a gabled roof, the big door on the side that faces the runway. Also its collision volume.
fn hangar_obstacle(af: &Airfield) -> Obstacle {
    let h = af.hangar();
    let c = af.world(h[0], h[1]);
    let mut o = Obstacle::new(KIND_BOX);
    o.x = c.0;
    o.y = c.1;
    o.ux = af.dx;
    o.uy = af.dy;
    o.hu = h[2];
    o.hv = h[3];
    o.z0 = af.alt - 10.0;
    o.top = af.alt + HANGAR_WALL;
    o.rise = HANGAR_RISE;
    o.ridge = RIDGE_U;
    o
}

fn add_hangar(b: &mut Batch, af: &Airfield, pal: &Pal, ox: f64, oy: f64, detail: bool) {
    let h = af.hangar();
    let floor = af.alt - 10.0;
    let top = af.alt + HANGAR_WALL;
    // corners in order back-left, back-right, front-right, front-left, with the back at -side (away from the runway)
    let s = af.side;
    let uv = [[-h[2], s * h[3]], [h[2], s * h[3]], [h[2], -s * h[3]], [-h[2], -s * h[3]]];
    let mut cx = [0.0f64; 4];
    let mut cy = [0.0f64; 4];
    for i in 0..4 {
        let w = af.world(h[0] + uv[i][0], h[1] + uv[i][1]);
        cx[i] = w.0 - ox;
        cy[i] = w.1 - oy;
    }
    let mid = af.world(h[0], h[1]);
    let inside = pt(mid.0 - ox, (floor + top) * 0.5, mid.1 - oy);
    let wall = pal.walls[1];
    let roof = pal.roofs[1];
    for i in 0..4 {
        let j = (i + 1) % 4;
        b.mat = MAT_SIDING;
        quad_pts(b, pt(cx[i], floor, cy[i]), pt(cx[j], floor, cy[j]), pt(cx[j], top, cy[j]), pt(cx[i], top, cy[i]), inside, wall);
    }
    // the gabled roof: the ridge runs along the runway (u), from the middle of the left end to the middle of the right end
    let mut pxs = [Vec3::ZERO; 4];
    let mut mids = [Vec3::ZERO; 4];
    for i in 0..4 {
        let j = (i + 1) % 4;
        pxs[i] = pt(cx[i], top, cy[i]);
        mids[i] = pt((cx[i] + cx[j]) * 0.5, top + HANGAR_RISE, (cy[i] + cy[j]) * 0.5);
    }
    b.mat = MAT_TILE;
    quad_pts(b, pxs[0], pxs[1], mids[1], mids[3], inside, roof);
    b.mat = MAT_TILE;
    quad_pts(b, pxs[2], pxs[3], mids[3], mids[1], inside, roof);
    tri_pts(b, pxs[3], pxs[0], mids[3], inside, wall);
    tri_pts(b, pxs[1], pxs[2], mids[1], inside, wall);
    if detail {
        // the big door on the front wall (edge 2, a hair in front of it), 20 m wide, 4.5 m high
        let door_hw = h[2] * 0.7;
        let a = af.world(h[0] - door_hw, h[1] - s * (h[3] + 2.0));
        let c = af.world(h[0] + door_hw, h[1] - s * (h[3] + 2.0));
        b.mat = MAT_WOOD;
        quad_pts(b, pt(a.0 - ox, floor + 10.0, a.1 - oy), pt(c.0 - ox, floor + 10.0, c.1 - oy), pt(c.0 - ox, floor + 160.0, c.1 - oy), pt(a.0 - ox, floor + 160.0, a.1 - oy), inside, pal.door);
    }
}

// The windsock: a pole with three tapering bands (orange, white, orange) streaming downwind.
fn add_sock(b: &mut Batch, af: &Airfield, pal: &Pal, x: f64, y: f64, base: f64) {
    // the pole
    b.mat = MAT_PLAIN;
    prism(b, x, y, base, 5.0, POLE_H, 4, false, pal.marker);
    // the sock: a light breeze along the runway's axis, three bands narrowing downwind and drooping a little
    let wx = af.dx * 0.8;
    let wy = af.dy * 0.8;
    let nx = -wy / 0.8;
    let ny = wx / 0.8;
    let top = base + POLE_H - 20.0;
    let radii = [40.0, 31.0, 22.0, 14.0];
    let sides = 6;
    let mut rings: Vec<Vec<Vec3>> = Vec::new();
    for r in 0..4 {
        let along = (r as f64) * 75.0;
        let drop = (r as f64) * (r as f64) * 3.0;
        let cx = x + wx * along;
        let cy = y + wy * along;
        let cz = top - drop;
        let mut ring: Vec<Vec3> = Vec::new();
        for k in 0..sides {
            let a = (k as f32) * (6.2831855 / (sides as f32));
            let ca = cos(a) as f64;
            let sa = sin(a) as f64;
            ring.push(pt(cx + nx * radii[r] * ca, cz + radii[r] * sa, cy + ny * radii[r] * ca));
        }
        rings.push(ring);
    }
    for r in 0..3 {
        let col = if r == 1 { pal.marker } else { pal.sock };
        let mid = pt(x + wx * ((r as f64) * 75.0 + 37.0), top - ((r as f64) * (r as f64) * 3.0 + 4.0), y + wy * ((r as f64) * 75.0 + 37.0));
        for k in 0..sides {
            let k1 = (k + 1) % sides;
            quad_pts(b, rings[r][k], rings[r][k1], rings[r + 1][k1], rings[r + 1][k], mid, col);
        }
    }
}

// Adds what the airfields near the chunk put in it: surfaces, markings, buildings; `obs` gets the hangar and the pole of every
// airfield within reach (so that the chunk's collision knows what overhangs it from the next chunk).
pub fn add_airfields(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], lifts: &mut Vec<u8>, obs: &mut Vec<Obstacle>, cx: i32, cy: i32, detail: bool) {
    let x_lo = (cx as f64) * 1000.0;
    let y_lo = (cy as f64) * 1000.0;
    let mx = x_lo + 500.0;
    let my = y_lo + 500.0;
    for k in 0..ctx.air.len() {
        let af = ctx.air[k];
        let ap = af.apron();
        let hg = af.hangar();
        let hgc = af.world(hg[0], hg[1]);
        if near_chunk(hgc.0, hgc.1, x_lo, y_lo, 1500.0) {
            obs.push(hangar_obstacle(&af));
        }
        let pole = af.pole_pos();
        if near_chunk(pole.0, pole.1, x_lo, y_lo, 100.0) {
            obs.push(Obstacle::circle(KIND_POLE, pole.0, pole.1, 8.0, af.alt, af.alt + POLE_H));
        }
        // the runway and the apron
        if af.footprint_distance(mx, my) < 1000.0 {
            let rw = rect_poly(&af, -HALF_LEN, HALF_LEN, -HALF_WID, HALF_WID, x_lo, y_lo);
            b.mat = MAT_GROUND;
            road_poly(b, hn, lifts, &rw, LIFT_RUNWAY, pal.runway, true);
            let aw = rect_poly(&af, ap[0] - ap[2], ap[0] + ap[2], ap[1] - ap[3], ap[1] + ap[3], x_lo, y_lo);
            b.mat = MAT_DIRT;
            road_poly(b, hn, lifts, &aw, LIFT_APRON, pal.apron, true);
            if detail {
                // centre dashes: 24 m long, every 60 m
                let mut u = -HALF_LEN + 1000.0;
                while u + 800.0 < HALF_LEN - 1000.0 {
                    b.mat = MAT_PLAIN;
                    road_poly(b, hn, lifts, &rect_poly(&af, u, u + 800.0, -30.0, 30.0, x_lo, y_lo), LIFT_MARK, pal.marker, false);
                    u += 2000.0;
                }
                // threshold bars: six across each end
                for end in 0..2 {
                    for q in 0..6 {
                        let v = ((q as f64) - 2.5) * 200.0;
                        let (u0, u1) = if end == 0 { (-HALF_LEN + 200.0, -HALF_LEN + 700.0) } else { (HALF_LEN - 700.0, HALF_LEN - 200.0) };
                        b.mat = MAT_PLAIN;
                        road_poly(b, hn, lifts, &rect_poly(&af, u0, u1, v - 40.0, v + 40.0, x_lo, y_lo), LIFT_MARK, pal.marker, false);
                    }
                }
                // white edge markers every 50 m
                for q in 0..13 {
                    for side in 0..2 {
                        let v = if side == 0 { HALF_WID + 90.0 } else { -HALF_WID - 90.0 };
                        let p = af.world(-HALF_LEN + (q as f64) * MARKER_STEP, v);
                        if in_chunk(p.0, p.1, x_lo, y_lo) {
                            let lx = p.0 - x_lo;
                            let ly = p.1 - y_lo;
                            let g = surf(hn, lx, ly);
                            b.mat = MAT_PLAIN;
                            add_box(b, lx, ly, g, 18.0, 18.0, 36.0, af.dx, af.dy, pal.marker);
                        }
                    }
                }
            }
        }
        // the track
        let m = if ctx.organic { 1 } else { 0 };
        if af.has_track[m] {
            let t = af.track[m];
            let d = af.track_distance(ctx.organic, mx, my);
            if d < 1000.0 {
                b.mat = MAT_DIRT;
                road_poly(b, hn, lifts, &strip(t[0], t[1], t[2], t[3], TRACK_HW, x_lo, y_lo), LIFT_TRACK, pal.track, true);
            }
        }
        // the hangar and the windsock
        if in_chunk(hgc.0, hgc.1, x_lo, y_lo) {
            add_hangar(b, &af, pal, x_lo, y_lo, detail);
        }
        if detail && in_chunk(pole.0, pole.1, x_lo, y_lo) {
            add_sock(b, &af, pal, pole.0 - x_lo, pole.1 - y_lo, af.alt);
        }
    }
}
