// church_looks - what is seen of a church (church.rs, docs/design/church.md) besides the nave's walls: outside the roof, the tower over
// the eaves with its arches, the bell, the sheet-metal helmet and the cross; inside the loft, the ladders and what stands in the nave.
// The tower over the eaves is the same from afar (`steeple`, landmarks.rs). Solid things are closed shapes, never flat plates.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_INDOOR, MAT_PLASTER, MAT_ROCK, MAT_TILE, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin};
use worldgen::hash::mix;
use worldgen::houseplan::{OPEN_FRONT, OPEN_INNER, OPEN_WINDOW};

use crate::church::{self, Fitting, BELFRY_UP, OPEN_HALF, OPEN_UP, SILL, TOWER_DEEP, TOWER_HIGH, TOWER_T, TOWER_X0, TOWER_X1};
use crate::doors::FRONT_HALF;
use crate::gfx::Pal;
use crate::housewalk::{Block, GROUND_UP, OUTER_T};
use crate::shapes::{blob, prism, quad_pts, tri_pts};
use crate::stairlooks;
use crate::town::{rich_window, weathered, Frame, HouseSpec, ROOF_THICK};
use crate::walls::Walls;
use crate::wharf;

const METAL: u32 = 0x454d4b; // the helmet's sheet, painted dark long ago
const RUST: u32 = 0x6e4f3c;
const STONE: u32 = 0x8b877e;
const TIMBER: u32 = 0x6f5b45;
const DARK_WOOD: u32 = 0x58432f;
const CLOTH: u32 = 0xc9c3b0;
const BRONZE: u32 = 0x5e533a;
const GILT: u32 = 0x8f7a42;
const DARK: u32 = 0x22211f;

fn cube(b: &mut Batch, fr: &Frame, q: Block, col: Color) {
    fr.cuboid(b, q.a0, q.a1, q.f0, q.f1, q.z0, q.z1, col);
}

// Where (a, f) of the house's frame is in the batch's ground plane.
fn over(fr: &Frame, a: f64, f: f64) -> (f64, f64) {
    (fr.x - fr.fy * a + fr.fx * f, fr.y + fr.fx * a + fr.fy * f)
}

// An upright round thing: `sides` faces about (a, f) from z up, closed at the top.
fn post(b: &mut Batch, fr: &Frame, a: f64, f: f64, z: f64, r: f64, h: f64, sides: usize, col: Color) {
    let (x, y) = over(fr, a, f);
    prism(b, x, y, z, r, h, sides, true, col);
}

// Eight faces between two rings about (a, f): radius r0 at z0, r1 at z1.
fn ring(b: &mut Batch, fr: &Frame, a: f64, f: f64, z0: f64, r0: f64, z1: f64, r1: f64, col: [Color; 2]) {
    let inside = fr.at(a, f, (z0 + z1) * 0.5);
    let p = |k: usize, r: f64, z: f64| {
        let t = (k as f32 + 0.5) * 0.7853982;
        fr.at(a + r * cos(t) as f64, f + r * sin(t) as f64, z)
    };
    for k in 0..8 {
        quad_pts(b, p(k, r0, z0), p(k + 1, r0, z0), p(k + 1, r1, z1), p(k, r1, z1), inside, col[(k * 3 + 1) % 5 % 2]);
    }
}

// A band round the tower between z0 and z1, standing `out` of its walls.
fn band(b: &mut Batch, fr: &Frame, s: &HouseSpec, out: f64, z0: f64, z1: f64, col: Color) {
    let (a0, a1) = (s.shift - s.w * 0.5 + TOWER_X0, s.shift - s.w * 0.5 + TOWER_X1);
    let (f0, f1) = (s.front_b - TOWER_DEEP, s.front_b);
    fr.cuboid(b, a0 - out, a1 + out, f1, f1 + out, z0, z1, col);
    fr.cuboid(b, a0 - out, a1 + out, f0 - out, f0, z0, z1, col);
    fr.cuboid(b, a0 - out, a0, f0, f1, z0, z1, col);
    fr.cuboid(b, a1, a1 + out, f0, f1, z0, z1, col);
}

// ---------------------------------------------------------------- outside

// An arched head over a window or a door of a wall (`side` as walls.rs has it): a half round of `fill` over `z` with a rim of `rim`.
fn arch(b: &mut Batch, w: &Walls, side: usize, u: f64, z: f64, r: f64, fill: Color, rim: Color) {
    let p = |k: usize, r: f64, o: f64| {
        let t = (k as f32) * (3.1415927 / 7.0);
        w.at(side, u + r * cos(t) as f64, o, z + r * sin(t) as f64)
    };
    let behind = w.at(side, u, -8.0, z);
    for k in 0..7 {
        b.mat = MAT_PLAIN;
        tri_pts(b, w.at(side, u, 1.2, z), p(k, r, 1.2), p(k + 1, r, 1.2), behind, fill);
        b.mat = MAT_CONCRETE;
        quad_pts(b, p(k, r, 2.6), p(k + 1, r, 2.6), p(k + 1, r + 4.0, 2.6), p(k, r + 4.0, 2.6), behind, rim);
        quad_pts(b, p(k, r + 4.0, 0.0), p(k + 1, r + 4.0, 0.0), p(k + 1, r + 4.0, 2.6), p(k, r + 4.0, 2.6), w.at(side, u, 1.0, z), rim.scaled(0.86));
    }
}

// Where the openings of the plan are on the closed walls: the kind, walls.rs's side, the place along the wall, half the width, and the
// window's heights over the ground floor.
fn openings(s: &HouseSpec) -> Vec<(u8, usize, f64, f64, f64, f64)> {
    let p = church::plan(s);
    let mut out = Vec::new();
    for o in p.floors[0].openings.iter() {
        if o.kind == OPEN_INNER {
            continue;
        }
        let back = o.at == 0.0;
        let (side, start) = if o.along_i { (if back { 1 } else { 0 }, s.shift - s.w * 0.5) } else { (if back { 3 } else { 2 }, s.front_b - s.d) };
        let mid = (o.from + o.to) * wharf::CELL * 0.5;
        // (church.rs counts its walls as the open house's cuts do: back, front, and the two ends)
        let cut = if o.along_i { if back { 0 } else { 1 } } else if back { 2 } else { 3 };
        let (z0, z1) = church::window(s, cut, mid);
        out.push((o.kind, side, start + mid, (o.to - o.from) * wharf::CELL * 0.5, z0, z1));
    }
    out
}

// The doors and windows of the closed house.
pub(crate) fn closed(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool, ajar: bool) {
    let floor = s.base + GROUND_UP;
    for (kind, side, u, hw, z0, z1) in openings(s) {
        if kind == OPEN_WINDOW {
            rich_window(b, fr, pal, s, side, u, floor + z0, hw, z1 - z0, near);
        } else if kind == OPEN_FRONT {
            let half = FRONT_HALF - 1.0;
            let f = s.front_b;
            let top = floor + church::DOOR_UP - 1.0; // (as the open house's leaf)
            b.mat = if ajar { MAT_PLAIN } else { MAT_WOOD };
            fr.cuboid(b, u - half, u + half, f - 3.0, f + 1.5, floor + 0.5, top, if ajar { pal.hex(DARK) } else { pal.door });
            if near {
                if !ajar {
                    b.mat = MAT_PLAIN;
                    fr.cuboid(b, u - 0.8, u + 0.8, f + 1.5, f + 2.2, floor + 2.0, top - 2.0, pal.hex(DARK));
                }
                b.mat = MAT_CONCRETE;
                stairlooks::doorstep(b, fr, u - FRONT_HALF - 17.0, u + FRONT_HALF + 17.0, f, f + 30.0, s.base - 12.0, floor, pal.kerb);
                stairlooks::doorstep(b, fr, u - FRONT_HALF - 17.0, u + FRONT_HALF + 17.0, f + 28.5, f + 46.0, s.base - 12.0, s.base + 9.0, pal.kerb);
            }
        } else {
            crate::premises::closed_door(b, fr, pal, s, kind, u, near, ajar);
        }
    }
}

// The roof: the nave's two slopes, cut round the tower, the gables, and the gutters.
fn roof(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let am = s.shift;
    let (f0, f1) = (s.front_b - s.d, s.front_b);
    let tower = (TOWER_X1 - TOWER_X0) * 0.5;
    let top = s.top();
    let rh = church::RISE;
    let half = s.w * 0.5;
    let slope = rh / half;
    let over_by = 12.0;
    let low = top - slope * over_by;
    let trim = crate::oldtrade::eaves(pal);
    let wall = church::wall_colour(pal, s);
    let roof = pal.roofs[s.ri];
    let thick = ROOF_THICK;
    let high = |v: f64| top + rh - slope * v.abs();
    // the gables: the back one whole, the front one to either side of the tower
    b.mat = MAT_PLASTER;
    let was = b.grain;
    b.grain = weathered(pal, s, top + rh);
    let inside = fr.at(am, (f0 + f1) * 0.5, top);
    tri_pts(b, fr.at(am - half, f0, top), fr.at(am + half, f0, top), fr.at(am, f0, top + rh), inside, wall);
    for sg in [-1.0, 1.0] {
        quad_pts(b, fr.at(am + sg * tower, f1, top), fr.at(am + sg * half, f1, top), fr.at(am + sg * half, f1, high(half)), fr.at(am + sg * tower, f1, high(tower)), inside, wall);
    }
    b.grain = was;
    // the slopes: the whole width behind the tower, and beside it from the tower's back to the eave over the front
    let back = f1 - TOWER_DEEP;
    for sg in [-1.0, 1.0] {
        for (fa, fb, inner) in [(f0 - 16.0, back, 0.0), (back, f1 + 14.0, tower)] {
            let v0 = sg * inner;
            let v1 = sg * (half + over_by);
            let at = |v: f64, f: f64, h: f64| fr.at(am + v, f, h);
            let mid = at((v0 + v1) * 0.5, (fa + fb) * 0.5, high((v0 + v1) * 0.5) + thick * 0.5 - 2.0);
            b.mat = MAT_TILE;
            quad_pts(b, at(v0, fa, high(v0) + thick), at(v0, fb, high(v0) + thick), at(v1, fb, low + thick), at(v1, fa, low + thick), mid, roof);
            b.mat = MAT_WOOD;
            quad_pts(b, at(v0, fa, high(v0)), at(v0, fb, high(v0)), at(v1, fb, low), at(v1, fa, low), at((v0 + v1) * 0.5, (fa + fb) * 0.5, top + rh + 30.0), trim);
            b.mat = MAT_PLAIN;
            quad_pts(b, at(v1, fa, low - 3.0), at(v1, fb, low - 3.0), at(v1, fb, low + thick), at(v1, fa, low + thick), mid, trim);
            for end in [fa, fb] {
                // (the barge boards at the two gables)
                if (end - f0).abs() < 20.0 || (end - f1).abs() < 20.0 {
                    quad_pts(b, at(v0, end, high(v0) - 4.0), at(v1, end, low - 4.0), at(v1, end, low + thick), at(v0, end, high(v0) + thick), mid, trim);
                }
            }
        }
    }
    // the ridge's cap, to the tower
    b.mat = MAT_TILE;
    fr.cuboid(b, am - 4.0, am + 4.0, f0 - 16.0, back, top + rh + thick - 1.5, top + rh + thick + 3.0, roof.scaled(0.82));
    if near {
        crate::oldtrade::gutters(b, fr, pal, s, low, over_by);
    }
    b.mat = MAT_PLAIN;
}

// The bell on its beam, over the shaft the ladder comes up, beside where the climber gets off.
fn bell(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let a0 = s.shift - s.w * 0.5;
    let bz = s.base + BELFRY_UP;
    let (a, f) = (a0 + (TOWER_X0 + TOWER_X1) * 0.5 + 40.0, s.front_b - 116.0);
    b.mat = MAT_WOOD;
    let wood = pal.hex(TIMBER);
    fr.cuboid(b, a0 + TOWER_X0 + TOWER_T, a0 + TOWER_X1 - TOWER_T, f - 4.0, f + 4.0, bz + 84.0, bz + 92.0, wood);
    b.mat = MAT_PLAIN;
    let bronze = pal.hex(BRONZE);
    let dark = pal.hex(DARK);
    fr.cuboid(b, a - 2.5, a + 2.5, f - 2.5, f + 2.5, bz + 74.0, bz + 84.0, dark);
    // its side from the lip up to the crown: (height over the deck, radius)
    let side: [(f64, f64); 8] = [(44.0, 17.0), (46.5, 16.6), (50.0, 13.6), (56.0, 11.6), (65.0, 10.4), (71.0, 9.4), (74.5, 6.6), (76.0, 2.0)];
    for n in 0..side.len() - 1 {
        let ((z0, r0), (z1, r1)) = (side[n], side[n + 1]);
        let col = if n == 0 || n == 4 { bronze.scaled(1.18) } else { bronze };
        let p = |k: usize, r: f64, z: f64| {
            let t = (k as f32) * 0.5235988;
            fr.at(a + r * cos(t) as f64, f + r * sin(t) as f64, bz + z)
        };
        for k in 0..12 {
            quad_pts(b, p(k, r0, z0), p(k + 1, r0, z0), p(k + 1, r1, z1), p(k, r1, z1), fr.at(a, f, bz + (z0 + z1) * 0.5), col);
        }
    }
    // (the dark of its mouth, seen from below, and the clapper that hangs still)
    for k in 0..12 {
        let p = |n: usize| {
            let t = (n as f32) * 0.5235988;
            fr.at(a + 17.0 * cos(t) as f64, f + 17.0 * sin(t) as f64, bz + 44.0)
        };
        tri_pts(b, fr.at(a, f, bz + 44.0), p(k), p(k + 1), fr.at(a, f, bz + 60.0), dark);
    }
    fr.cuboid(b, a - 1.0, a + 1.0, f - 1.0, f + 1.0, bz + 34.0, bz + 44.0, dark);
    post(b, fr, a, f, bz + 31.0, 3.0, 4.0, 6, dark);
}

// The belfry: its floor and ceiling, the bell, and in each of its four arches a stone sill, what rounds its head and the slats that
// are left.
fn belfry(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let a0 = s.shift - s.w * 0.5;
    let bz = s.base + BELFRY_UP;
    let (f0, f1) = (s.front_b - TOWER_DEEP, s.front_b);
    let (in0, in1) = (a0 + TOWER_X0 + TOWER_T, a0 + TOWER_X1 - TOWER_T);
    let deck = s.front_b - church::DECK_DEEP;
    let wood = pal.hex(TIMBER);
    // boards on two joists, and a ceiling under the helmet
    b.mat = MAT_WOOD;
    fr.cuboid(b, in0, in1, deck, f1 - TOWER_T, bz - 4.0, bz, wood);
    fr.cuboid(b, in0, in1, deck, deck + 6.0, bz - 10.0, bz - 4.0, wood.scaled(0.8));
    fr.cuboid(b, in0, in1, f1 - TOWER_T - 30.0, f1 - TOWER_T - 24.0, bz - 10.0, bz - 4.0, wood.scaled(0.8));
    fr.cuboid(b, in0, in1, f0 + TOWER_T, f1 - TOWER_T, s.base + TOWER_HIGH - 4.0, s.base + TOWER_HIGH, wood.scaled(0.7));
    bell(b, fr, pal, s);
    let am = a0 + (TOWER_X0 + TOWER_X1) * 0.5;
    let fm = (f0 + f1) * 0.5;
    let wall = church::wall_colour(pal, s);
    let stone = pal.hex(STONE);
    for face in 0..4 {
        // a box in the face's arch: u from the arch's middle along the wall, v in from the tower's outer face
        let put = |b: &mut Batch, u0: f64, u1: f64, v0: f64, v1: f64, z0: f64, z1: f64, col: Color| {
            let half = (TOWER_X1 - TOWER_X0) * 0.5;
            if face == 0 {
                fr.cuboid(b, am + u0, am + u1, f1 - v1, f1 - v0, z0, z1, col);
            } else if face == 1 {
                fr.cuboid(b, am + u0, am + u1, f0 + v0, f0 + v1, z0, z1, col);
            } else if face == 2 {
                fr.cuboid(b, am - half + v0, am - half + v1, fm + u0, fm + u1, z0, z1, col);
            } else {
                fr.cuboid(b, am + half - v1, am + half - v0, fm + u0, fm + u1, z0, z1, col);
            }
        };
        b.mat = MAT_CONCRETE;
        put(b, -OPEN_HALF - 3.0, OPEN_HALF + 3.0, -5.0, TOWER_T + 1.0, bz + SILL - 1.0, bz + SILL + 2.5, stone);
        b.mat = MAT_PLASTER;
        for sg in [-1.0, 1.0] {
            // (the head rounded off in two steps)
            for (wide, deep) in [(11.0, 7.0), (5.0, 15.0)] {
                let (u0, u1): (f64, f64) = (sg * (OPEN_HALF - wide), sg * OPEN_HALF);
                put(b, u0.min(u1), u0.max(u1), 0.2, TOWER_T - 0.2, bz + OPEN_UP - deep, bz + OPEN_UP - if deep > 10.0 { 7.0 } else { 0.0 }, wall);
            }
        }
        b.mat = MAT_WOOD;
        for k in 0..3 {
            if mix(s.lcx as i32 as u32 ^ s.lcy as i32 as u32, 9000 + 7 * face + k) % 4 == 0 {
                continue; // (gone)
            }
            let z = bz + 68.0 + 8.0 * (k as f64);
            let short = if mix(s.lcx as i32 as u32, 9100 + 5 * face + k) % 5 == 0 { 14.0 } else { 0.0 };
            put(b, -OPEN_HALF, OPEN_HALF - short, 2.0, 8.0, z, z + 2.5, wood.scaled(0.85));
        }
    }
    b.mat = MAT_PLAIN;
}

// The stopped clock on the tower's front, under the belfry.
fn clock(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let a = s.shift - s.w * 0.5 + (TOWER_X0 + TOWER_X1) * 0.5;
    let f = s.front_b;
    let z = s.base + 330.0;
    let behind = fr.at(a, f - 10.0, z);
    let disc = |b: &mut Batch, r: f64, out: f64, col: Color| {
        for k in 0..12 {
            let p = |n: usize| {
                let t = (n as f32) * 0.5235988;
                fr.at(a + r * cos(t) as f64, f + out, z + r * sin(t) as f64)
            };
            tri_pts(b, fr.at(a, f + out, z), p(k), p(k + 1), behind, col);
        }
    };
    b.mat = MAT_CONCRETE;
    disc(b, 30.0, 1.4, pal.hex(STONE));
    b.mat = MAT_PLAIN;
    disc(b, 25.0, 2.6, pal.hex(0xcfc7ab));
    let dark = pal.hex(DARK);
    for k in 0..12 {
        let t = (k as f32) * 0.5235988;
        let (x, y) = (a + 21.0 * cos(t) as f64, z + 21.0 * sin(t) as f64);
        fr.cuboid(b, x - 1.2, x + 1.2, f + 2.8, f + 3.4, y - 1.2, y + 1.2, dark);
    }
    // the hands, at ten past ten
    for (angle, long) in [(2.62, 14.0), (0.52, 20.0)] {
        let t = angle as f32;
        let tip = (a + long * cos(t) as f64, z + long * sin(t) as f64);
        for k in 0..6 {
            let at = k as f64 / 6.0;
            let (x, y) = (a + (tip.0 - a) * at, z + (tip.1 - z) * at);
            let (x1, y1) = (a + (tip.0 - a) * (at + 1.0 / 6.0), z + (tip.1 - z) * (at + 1.0 / 6.0));
            fr.cuboid(b, x.min(x1) - 1.0, x.max(x1) + 1.0, f + 3.6, f + 4.6, y.min(y1) - 1.0, y.max(y1) + 1.0, dark);
        }
    }
}

// The helmet of sheet metal, waisted, and the cross.
fn helmet(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let a = s.shift - s.w * 0.5 + (TOWER_X0 + TOWER_X1) * 0.5;
    let f = s.front_b - TOWER_DEEP * 0.5;
    let base = s.base;
    let half = (TOWER_X1 - TOWER_X0) * 0.5;
    let metal = [pal.hex(METAL), pal.hex(METAL).mix(pal.hex(RUST), 0.45)];
    b.mat = MAT_PLAIN;
    // the eave that the square walls end in
    fr.cuboid(b, a - half - 10.0, a + half + 10.0, f - half - 10.0, f + half + 10.0, base + TOWER_HIGH, base + TOWER_HIGH + 4.0, metal[0].scaled(0.8));
    let profile: [(f64, f64); 11] = [(524.0, 92.0), (536.0, 74.0), (560.0, 68.0), (586.0, 56.0), (604.0, 36.0), (614.0, 24.0), (626.0, 26.0), (640.0, 30.0), (652.0, 24.0), (664.0, 10.0), (690.0, 3.0)];
    for k in 0..profile.len() - 1 {
        ring(b, fr, a, f, base + profile[k].0, profile[k].1, base + profile[k + 1].0, profile[k + 1].1, metal);
    }
    let gilt = pal.hex(GILT);
    post(b, fr, a, f, base + 688.0, 5.0, 8.0, 8, gilt);
    fr.cuboid(b, a - 2.0, a + 2.0, f - 2.0, f + 2.0, base + 696.0, base + church::CROSS_TOP, gilt);
    fr.cuboid(b, a - 13.0, a - 2.0, f - 1.8, f + 1.8, base + 718.0, base + 722.0, gilt);
    fr.cuboid(b, a + 2.0, a + 13.0, f - 1.8, f + 1.8, base + 718.0, base + 722.0, gilt);
}

// The tower above the nave's eaves, with all it has: near as far (landmarks.rs draws the same while its chunk is not).
pub fn steeple(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let eaves = s.base + GROUND_UP + church::WALL_HIGH;
    let wall = church::wall_colour(pal, s);
    let was = b.grain;
    b.mat = MAT_PLASTER;
    b.grain = weathered(pal, s, s.base + TOWER_HIGH);
    for q in church::tower_walls(s) {
        if q.z1 > eaves {
            cube(b, fr, Block::new(q.a0, q.a1, q.f0, q.f1, q.z0.max(eaves), q.z1), wall);
        }
    }
    b.grain = was;
    let stone = pal.hex(0xaaa492);
    b.mat = MAT_CONCRETE;
    // the cornices: over the clock under the arches, and under the helmet
    band(b, fr, s, 5.0, s.base + BELFRY_UP + SILL - 12.0, s.base + BELFRY_UP + SILL - 4.0, stone);
    band(b, fr, s, 7.0, s.base + TOWER_HIGH - 10.0, s.base + TOWER_HIGH, stone);
    belfry(b, fr, pal, s);
    clock(b, fr, pal, s);
    helmet(b, fr, pal, s);
    b.mat = MAT_PLAIN;
}

// What the closed house and the open one both have outside.
pub(crate) fn exterior(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let a0 = s.shift - s.w * 0.5;
    let f1 = s.front_b;
    let floor = s.base + GROUND_UP;
    let eaves = floor + church::WALL_HIGH;
    let (tx0, tx1) = (a0 + TOWER_X0, a0 + TOWER_X1);
    let mid = (tx0 + tx1) * 0.5;
    roof(b, fr, pal, s, near);
    steeple(b, fr, pal, s);
    // the strips that mark the tower from the ground up, and the cornice over its foot
    let stone = pal.hex(0xaaa492);
    b.mat = MAT_PLASTER;
    let was = b.grain;
    b.grain = weathered(pal, s, s.base + TOWER_HIGH);
    let strip = pal.hex(0xc4bea9);
    fr.cuboid(b, tx0, tx0 + TOWER_T, f1, f1 + 4.0, floor, s.base + BELFRY_UP + SILL - 12.0, strip);
    fr.cuboid(b, tx1 - TOWER_T, tx1, f1, f1 + 4.0, floor, s.base + BELFRY_UP + SILL - 12.0, strip);
    b.grain = was;
    b.mat = MAT_CONCRETE;
    fr.cuboid(b, tx0 + TOWER_T, tx1 - TOWER_T, f1, f1 + 5.0, eaves - 4.0, eaves + 4.0, stone);
    let w = Walls::of(fr, s);
    // over the door a stone frame with an arched head, and above it a round window
    for sg in [-1.0, 1.0] {
        let (u0, u1): (f64, f64) = (mid + sg * (FRONT_HALF + 4.0), mid + sg * (FRONT_HALF + 12.0));
        fr.cuboid(b, u0.min(u1), u0.max(u1), f1, f1 + 5.0, floor, floor + church::DOOR_UP + 2.0, stone);
    }
    arch(b, &w, 0, mid, floor + church::DOOR_UP + 2.0, FRONT_HALF + 8.0, pal.hex(0x6b6a62), stone);
    b.mat = MAT_PLAIN;
    for (r, out, col) in [(22.0, 1.4, stone), (16.0, 2.4, pal.hex(0x2a2c2c))] {
        let z = floor + 158.0;
        let behind = fr.at(mid, f1 - 10.0, z);
        for k in 0..10 {
            let p = |n: usize| {
                let t = (n as f32) * 0.62831855;
                fr.at(mid + r * cos(t) as f64, f1 + out, z + r * sin(t) as f64)
            };
            tri_pts(b, fr.at(mid, f1 + out, z), p(k), p(k + 1), behind, col);
        }
    }
    fr.cuboid(b, mid - 1.2, mid + 1.2, f1 + 2.4, f1 + 3.4, floor + 142.0, floor + 174.0, stone);
    fr.cuboid(b, mid - 16.0, mid - 1.2, f1 + 2.4, f1 + 3.4, floor + 156.8, floor + 159.2, stone);
    fr.cuboid(b, mid + 1.2, mid + 16.0, f1 + 2.4, f1 + 3.4, floor + 156.8, floor + 159.2, stone);
    if near {
        crate::churchyard::draw(b, fr, pal, s);
    }
    // the windows' arched heads
    for (kind, side, u, hw, _, z1) in openings(s) {
        if kind == OPEN_WINDOW && z1 > 90.0 {
            arch(b, &w, side, u, floor + z1 + 0.8, hw, pal.hex(0x2a2c2c), stone);
        }
    }
    b.mat = MAT_PLAIN;
}

// ---------------------------------------------------------------- inside

// What a church has inside besides its walls and furniture.
pub(crate) fn inside(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let a0 = s.shift - s.w * 0.5;
    let f0 = s.front_b - s.d;
    let floor = s.base + GROUND_UP;
    let loft = floor + church::LOFT_UP;
    let eaves = floor + church::WALL_HIGH;
    let cy = church::choir(s);
    let stone = pal.hex(0x9b978a);
    let wood = pal.hex(TIMBER);
    let plaster = pal.hex(0xc9c3ae);
    // the tower's walls in the nave
    b.mat = MAT_PLASTER | MAT_INDOOR;
    for q in church::tower_walls(s) {
        if q.z0 < eaves {
            // (the wall under the loft's doorway stops at the underside of the boards, or their tops would lie in one plane)
            let top = if (q.z1 - loft).abs() < 0.5 { loft - 5.0 } else { q.z1.min(eaves) };
            cube(b, fr, Block::new(q.a0, q.a1, q.f0, q.f1, q.z0, top), plaster);
        }
    }
    // the choir's step (sunk into the floor and the walls), and the runner that leads up to it from the door
    b.mat = MAT_CONCRETE | MAT_INDOOR;
    let wall = OUTER_T - 1.0;
    cube(b, fr, wharf::block(s, wall, church::SACRISTY_X - 1.0, wall, church::SACRISTY_Y + 2.0, floor - 1.0, floor + 8.0), stone);
    cube(b, fr, wharf::block(s, wall, s.w - wall, church::SACRISTY_Y + 2.0, cy, floor - 1.0, floor + 8.0), stone);
    b.mat = MAT_PLAIN | MAT_INDOOR;
    let mid = (TOWER_X0 + TOWER_X1) * 0.5;
    let porch = s.d - TOWER_DEEP;
    cube(b, fr, wharf::block(s, mid - 14.0, mid + 14.0, cy + 1.0, porch - 1.0, floor + 0.2, floor + 1.0), pal.hex(0x6e3a32));
    // the loft: boards on joists, and two posts under its edge
    let edge = church::loft_edge(s);
    b.mat = MAT_WOOD | MAT_INDOOR;
    cube(b, fr, wharf::block(s, OUTER_T, s.w - OUTER_T, edge, s.d - OUTER_T + 1.0, loft - 5.0, loft), wood);
    cube(b, fr, wharf::block(s, OUTER_T, s.w - OUTER_T, edge, edge + 8.0, loft - 13.0, loft - 5.0), wood.scaled(0.8));
    let mut x = 40.0;
    while x < s.w - 30.0 {
        if x < TOWER_X0 - 6.0 || x > TOWER_X1 + 6.0 || x > TOWER_X0 + 16.0 && x < TOWER_X1 - 16.0 {
            let to = if x > TOWER_X0 - 6.0 && x < TOWER_X1 + 6.0 { s.d - TOWER_DEEP } else { s.d - OUTER_T };
            cube(b, fr, wharf::block(s, x, x + 6.0, edge + 8.0, to, loft - 11.0, loft - 5.0), wood.scaled(0.7));
        }
        x += 44.0;
    }
    crate::ladders::inside_church(b, fr, s, wood);
    b.mat = MAT_PLAIN | MAT_INDOOR;
    for f in church::fittings(s) {
        fitting(b, fr, pal, s, f);
    }
    // the crucifix over the altar
    let at = a0 + mid;
    let wall = f0 + OUTER_T + 8.0;
    b.mat = MAT_WOOD | MAT_INDOOR;
    let cross = pal.hex(DARK_WOOD);
    fr.cuboid(b, at - 2.5, at + 2.5, wall, wall + 3.0, floor + 100.0, floor + 150.0, cross);
    fr.cuboid(b, at - 17.0, at - 2.5, wall + 0.2, wall + 2.8, floor + 134.0, floor + 139.0, cross);
    fr.cuboid(b, at + 2.5, at + 17.0, wall + 0.2, wall + 2.8, floor + 134.0, floor + 139.0, cross);
    b.mat = MAT_PLAIN | MAT_INDOOR;
    let pale = pal.hex(0xb7a58c);
    fr.cuboid(b, at - 2.0, at + 2.0, wall + 3.0, wall + 5.5, floor + 112.0, floor + 134.0, pale);
    fr.cuboid(b, at - 13.0, at + 13.0, wall + 3.0, wall + 4.6, floor + 134.8, floor + 138.0, pale);
    post(b, fr, at, wall + 4.6, floor + 139.0, 2.6, 5.0, 7, pale);
    // the hymn board on the left wall, its numbers on cards
    let board = f0 + cy + 8.0;
    b.mat = MAT_WOOD | MAT_INDOOR;
    fr.cuboid(b, a0 + OUTER_T, a0 + OUTER_T + 2.0, board, board + 22.0, floor + 66.0, floor + 100.0, cross);
    b.mat = MAT_PLAIN | MAT_INDOOR;
    for k in 0..3 {
        let z = floor + 70.0 + 10.0 * (k as f64);
        for n in 0..3 {
            let f = board + 3.5 + 6.0 * (n as f64);
            fr.cuboid(b, a0 + OUTER_T + 2.0, a0 + OUTER_T + 2.6, f, f + 3.6, z, z + 6.0, pal.hex(if (k * 3 + n) % 5 == 4 { DARK } else { CLOTH }));
        }
    }
    // where somebody has slept on the loft: blankets, a bundle for a head and a camp kettle
    let cloth = pal.hex(0x6d6552);
    cube(b, fr, wharf::block(s, 24.0, 78.0, s.d - 112.0, s.d - 52.0, loft, loft + 3.0), cloth);
    cube(b, fr, wharf::block(s, 30.0, 72.0, s.d - 108.0, s.d - 76.0, loft + 3.0, loft + 5.0), pal.hex(0x586150));
    let (x, y) = over(fr, a0 + 50.0, f0 + s.d - 58.0);
    blob(b, x, y, loft + 7.0, 13.0, 4.5, 8.0, 7, 4411, pal.hex(0x8d8676));
    let (ka, kf) = (a0 + 92.0, f0 + s.d - 66.0);
    post(b, fr, ka, kf, loft, 6.0, 9.0, 9, pal.hex(DARK));
    post(b, fr, ka, kf, loft + 9.0, 3.0, 2.0, 6, pal.hex(0x3a3a37));
    fr.cuboid(b, ka + 6.0, ka + 10.0, kf - 1.0, kf + 1.0, loft + 4.0, loft + 7.0, pal.hex(DARK));
    b.mat = MAT_PLAIN;
}

// A candlestick with what is left of its candle.
fn candlestick(b: &mut Batch, fr: &Frame, pal: &Pal, a: f64, f: f64, z: f64, high: f64, candle: f64) {
    post(b, fr, a, f, z, 4.0, 2.0, 8, pal.hex(GILT));
    post(b, fr, a, f, z + 2.0, 1.4, high, 6, pal.hex(GILT));
    post(b, fr, a, f, z + 2.0 + high, 3.0, 1.5, 8, pal.hex(GILT));
    post(b, fr, a, f, z + 3.5 + high, 1.7, candle, 6, pal.hex(0xd8d0b4));
}

// One of church::fittings, in its block.
fn fitting(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, it: Fitting) {
    let q = it.b;
    let (am, fm) = ((q.a0 + q.a1) * 0.5, (q.f0 + q.f1) * 0.5);
    let wood = pal.hex(DARK_WOOD);
    let pew = pal.hex(0x76604a);
    let stone = pal.hex(0xa7a294);
    let cloth = pal.hex(CLOTH);
    let box_of = |b: &mut Batch, a0: f64, a1: f64, f0: f64, f1: f64, z0: f64, z1: f64, col: Color| fr.cuboid(b, a0, a1, f0, f1, z0, z1, col);
    b.mat = MAT_WOOD | MAT_INDOOR;
    if it.kind == church::PROP {
        box_of(b, q.a0, q.a1, q.f0, q.f1, q.z0, q.z1, wood);
    } else if it.kind == church::PEW {
        // the altar is towards the back of the plan, so the back rest is on the front side
        box_of(b, q.a0 + 3.0, q.a1 - 3.0, q.f0, q.f1 - 3.0, q.z0 + 14.0, q.z0 + 17.0, pew);
        box_of(b, q.a0 + 3.0, q.a1 - 3.0, q.f1 - 3.0, q.f1, q.z0 + 12.0, q.z0 + 30.0, pew.scaled(0.92));
        for a in [q.a0, q.a1 - 3.0] {
            box_of(b, a, a + 3.0, q.f0 + 1.0, q.f1 + 0.5, q.z0, q.z0 + 27.0, wood);
        }
    } else if it.kind == church::PEW_DOWN {
        // on its back: the back rest along the floor, the seat standing up from it
        box_of(b, q.a0 + 3.0, q.a1 - 3.0, q.f0, q.f1 - 4.0, q.z0 + 0.5, q.z0 + 3.5, pew.scaled(0.92));
        box_of(b, q.a0 + 3.0, q.a1 - 3.0, q.f0 + 4.0, q.f0 + 7.0, q.z0 + 3.5, q.z0 + 15.0, pew);
        for a in [q.a0, q.a1 - 3.0] {
            box_of(b, a, a + 3.0, q.f0 - 1.0, q.f1, q.z0, q.z0 + 8.0, wood);
        }
    } else if it.kind == church::ALTAR {
        b.mat = MAT_ROCK | MAT_INDOOR;
        box_of(b, q.a0 + 4.0, q.a1 - 4.0, q.f0 + 2.0, q.f1 - 5.0, q.z0, q.z1 - 3.0, stone);
        b.mat = MAT_PLAIN | MAT_INDOOR;
        box_of(b, q.a0, q.a1, q.f0, q.f1 - 2.0, q.z1 - 3.0, q.z1, cloth);
        // (the cloth hangs crooked over the front)
        box_of(b, q.a0 + 2.0, am + 6.0, q.f1 - 2.0, q.f1 - 1.0, q.z1 - 16.0, q.z1, cloth.scaled(0.94));
        box_of(b, am + 6.0, q.a1 - 2.0, q.f1 - 2.0, q.f1 - 1.0, q.z1 - 10.0, q.z1, cloth.scaled(0.94));
        candlestick(b, fr, pal, q.a0 + 14.0, fm - 4.0, q.z1, 16.0, 3.0);
        candlestick(b, fr, pal, q.a1 - 14.0, fm - 4.0, q.z1, 16.0, 6.0);
    } else if it.kind == church::RETABLE {
        // a painted panel in a gilt frame with a gable
        let top = q.z1 - 62.0;
        box_of(b, q.a0, q.a1, q.f0, q.f0 + 4.0, q.z0, top, wood);
        for a in [q.a0, q.a1 - 6.0] {
            box_of(b, a, a + 6.0, q.f0 + 4.0, q.f1, q.z0 + 30.0, top, pal.hex(GILT));
        }
        box_of(b, q.a0 - 3.0, q.a1 + 3.0, q.f0 + 4.0, q.f1, top - 6.0, top, pal.hex(GILT));
        let apex = |f: f64| fr.at(am, f, top + 24.0);
        let (l, r) = (|f: f64| fr.at(q.a0 + 6.0, f, top), |f: f64| fr.at(q.a1 - 6.0, f, top));
        let inside = fr.at(am, q.f0 + 2.0, top + 8.0);
        tri_pts(b, l(q.f0 + 4.5), r(q.f0 + 4.5), apex(q.f0 + 4.5), inside, wood.scaled(1.2));
        tri_pts(b, l(q.f0), r(q.f0), apex(q.f0), inside, wood);
        for (from, to) in [(q.a0 + 6.0, am), (q.a1 - 6.0, am)] {
            let z = |a: f64| if a == am { top + 24.0 } else { top };
            quad_pts(b, fr.at(from, q.f0, z(from)), fr.at(to, q.f0, z(to)), fr.at(to, q.f0 + 4.5, z(to)), fr.at(from, q.f0 + 4.5, z(from)), inside, pal.hex(GILT));
        }
        // the picture: a sky, and a saint in it with gold round the head
        b.mat = MAT_PLAIN | MAT_INDOOR;
        let (low, high) = (q.z0 + 42.0, top - 6.0);
        box_of(b, q.a0 + 6.0, q.a1 - 6.0, q.f0 + 4.0, q.f0 + 5.0, low, high, pal.hex(0x4c5564));
        box_of(b, q.a0 + 6.0, q.a1 - 6.0, q.f0 + 5.0, q.f0 + 5.3, low, low + 8.0, pal.hex(0x5c6148));
        let face = |b: &mut Batch, u: f64, z: f64, r: f64, out: f64, col: Color| {
            let p = |k: usize| {
                let t = (k as f32) * 0.7853982;
                fr.at(am + u + r * cos(t) as f64, q.f0 + out, z + r * sin(t) as f64)
            };
            for k in 0..8 {
                tri_pts(b, fr.at(am + u, q.f0 + out, z), p(k), p(k + 1), fr.at(am + u, q.f0, z), col);
            }
        };
        let paint = |b: &mut Batch, x0: f64, x1: f64, z0: f64, w0: f64, w1: f64, z1: f64, out: f64, col: Color| {
            let f = q.f0 + out;
            quad_pts(b, fr.at(am + x0 - w0, f, z0), fr.at(am + x0 + w0, f, z0), fr.at(am + x1 + w1, f, z1), fr.at(am + x1 - w1, f, z1), fr.at(am, q.f0, (z0 + z1) * 0.5), col);
        };
        let head = high - 10.0;
        face(b, 0.0, head, 7.5, 5.4, pal.hex(GILT));
        paint(b, 0.0, 0.0, low + 6.0, 13.0, 6.0, head - 4.0, 5.7, pal.hex(0x74473c));
        paint(b, -3.0, -1.0, low + 6.0, 5.0, 2.0, head - 7.0, 6.0, pal.hex(0x8b7a5a));
        face(b, 0.0, head, 4.0, 6.2, pal.hex(0xb7a58c));
    } else if it.kind == church::STATUE {
        // a saint in a robe on a pedestal, the paint gone to the colour of the stone
        b.mat = MAT_ROCK | MAT_INDOOR;
        box_of(b, q.a0 + 1.0, q.a1 - 1.0, q.f0, q.f1 - 1.0, q.z0, q.z0 + 30.0, stone);
        box_of(b, q.a0, q.a1, q.f0, q.f1, q.z0 + 30.0, q.z0 + 34.0, stone.scaled(0.9));
        b.mat = MAT_PLAIN | MAT_INDOOR;
        let left = am < s.shift;
        let robe = pal.hex(if left { 0x6f5f52 } else { 0x5b6470 });
        let two = [robe, robe.scaled(0.86)];
        let skin = [pal.hex(0xb7a58c), pal.hex(0xa9977f)];
        let z = q.z0 + 34.0;
        post(b, fr, am, fm, z, 8.6, 1.5, 8, two[1]);
        ring(b, fr, am, fm, z + 1.5, 8.6, z + 24.0, 5.2, two);
        ring(b, fr, am, fm, z + 24.0, 5.2, z + 32.0, 8.0, two);
        ring(b, fr, am, fm, z + 32.0, 8.0, z + 35.5, 2.6, two);
        // (one of the two has his head bowed)
        let (hf, hz) = if left { (fm, z) } else { (fm + 2.4, z - 1.6) };
        ring(b, fr, am, hf, hz + 35.0, 2.6, hz + 37.0, 2.6, skin);
        ring(b, fr, am, hf, hz + 36.5, 2.6, hz + 40.0, 4.6, skin);
        ring(b, fr, am, hf, hz + 40.0, 4.6, hz + 44.0, 4.2, skin);
        ring(b, fr, am, hf, hz + 44.0, 4.2, hz + 46.5, 1.6, skin);
        post(b, fr, am, hf, hz + 45.0, 2.2, 2.0, 8, two[1]);
        // the arms bent before the chest
        for side in [-1.0, 1.0] {
            let (a0, a1) = (am + side * 4.0, am + side * 8.0);
            box_of(b, a0.min(a1), a0.max(a1), fm - 2.0, fm + 6.0, z + 24.0, z + 29.0, two[1]);
        }
        if left {
            box_of(b, am - 7.6, am - 4.4, fm + 4.0, fm + 7.0, z + 24.5, z + 28.0, skin[0]);
            // a staff with a cross at its head
            box_of(b, am - 8.5, am - 6.5, fm + 4.5, fm + 6.5, z, z + 50.0, pal.hex(GILT));
            box_of(b, am - 12.0, am - 3.0, fm + 4.2, fm + 5.8, z + 43.0, z + 45.0, pal.hex(GILT));
        } else {
            // the hands folded, fingers up
            box_of(b, am - 4.2, am + 4.2, fm + 4.0, fm + 7.0, z + 24.5, z + 27.5, two[0]);
            box_of(b, am - 1.6, am + 1.6, fm + 6.2, fm + 8.4, z + 27.0, z + 32.0, skin[0]);
        }
    } else if it.kind == church::SIDE_ALTAR {
        box_of(b, q.a0, q.a1 - 2.0, q.f0 + 2.0, q.f1 - 2.0, q.z0, q.z1 - 3.0, wood);
        b.mat = MAT_PLAIN | MAT_INDOOR;
        box_of(b, q.a0, q.a1, q.f0, q.f1, q.z1 - 3.0, q.z1, cloth.scaled(0.9));
        for k in 0..6 {
            let f = q.f0 + 6.0 + 7.0 * (k as f64);
            let h = 2.0 + ((k * 5) % 7) as f64;
            post(b, fr, q.a1 - 8.0 - ((k % 2) as f64) * 6.0, f, q.z1, 2.0, h, 6, pal.hex(0xd8d0b4));
        }
    } else if it.kind == church::PULPIT {
        post(b, fr, am, fm, q.z0, 6.0, 40.0, 8, wood);
        post(b, fr, am, fm, q.z0 + 40.0, 16.0, 4.0, 8, wood.scaled(1.1));
        post(b, fr, am, fm, q.z0 + 44.0, 15.0, 22.0, 8, wood);
        post(b, fr, am, fm, q.z0 + 66.0, 17.0, 3.0, 8, pal.hex(GILT));
        box_of(b, am - 8.0, am + 8.0, q.f1 - 6.0, q.f1 + 1.0, q.z0 + 69.0, q.z0 + 71.5, wood.scaled(1.15));
    } else if it.kind == church::FONT {
        b.mat = MAT_ROCK | MAT_INDOOR;
        post(b, fr, am, fm, q.z0, 9.0, 4.0, 8, stone.scaled(0.9));
        post(b, fr, am, fm, q.z0 + 4.0, 4.5, 18.0, 8, stone);
        post(b, fr, am, fm, q.z0 + 22.0, 11.0, 8.0, 8, stone);
        b.mat = MAT_PLAIN | MAT_INDOOR;
        post(b, fr, am, fm, q.z0 + 30.0, 8.5, 0.4, 8, pal.hex(0x3a3b36));
    } else if it.kind == church::CONFESSIONAL {
        // three stalls facing the nave (towards low a), a curtain across the middle one
        box_of(b, q.a1 - 3.0, q.a1, q.f0, q.f1, q.z0, q.z1 - 8.0, wood.scaled(0.85));
        let third = (q.f1 - q.f0) / 3.0;
        for k in 0..4 {
            let f = q.f0 + third * (k as f64);
            box_of(b, q.a0 + 2.0, q.a1 - 3.0, f - if k == 0 { 0.0 } else { 1.5 }, f + if k == 3 { 0.0 } else { 1.5 }, q.z0, q.z1 - 8.0, wood);
        }
        box_of(b, q.a0, q.a1, q.f0 - 2.0, q.f1 + 2.0, q.z1 - 8.0, q.z1 - 2.0, wood.scaled(1.15));
        box_of(b, q.a0 + 6.0, q.a1 - 6.0, q.f0 + third, q.f1 - third, q.z1 - 2.0, q.z1 + 6.0, wood);
        b.mat = MAT_PLAIN | MAT_INDOOR;
        box_of(b, q.a0 + 3.0, q.a0 + 4.5, q.f0 + third + 1.5, q.f0 + 2.0 * third - 6.0, q.z0 + 10.0, q.z1 - 12.0, pal.hex(0x4c3346));
        b.mat = MAT_WOOD | MAT_INDOOR;
        for (f, g) in [(q.f0 + 1.5, q.f0 + third - 1.5), (q.f1 - third + 1.5, q.f1 - 1.5)] {
            box_of(b, q.a0 + 2.0, q.a0 + 4.0, f, g, q.z0, q.z0 + 28.0, wood);
        }
    } else if it.kind == church::HARMONIUM {
        // its keys towards the back of the loft, where the player sits with his face to the wall
        box_of(b, q.a0, q.a1, q.f0 + 9.0, q.f1, q.z0, q.z0 + 40.0, wood);
        box_of(b, q.a0 - 1.0, q.a1 + 1.0, q.f0 + 8.0, q.f1 + 0.5, q.z0 + 40.0, q.z0 + 43.0, wood.scaled(1.15));
        box_of(b, q.a0, q.a1, q.f0, q.f0 + 9.0, q.z0 + 24.0, q.z0 + 27.0, wood);
        for a in [q.a0, q.a1 - 3.0] {
            box_of(b, a, a + 3.0, q.f0, q.f0 + 9.0, q.z0, q.z0 + 30.0, wood);
        }
        b.mat = MAT_PLAIN | MAT_INDOOR;
        box_of(b, q.a0 + 6.0, q.a1 - 6.0, q.f0 + 1.0, q.f0 + 8.0, q.z0 + 27.0, q.z0 + 28.5, pal.hex(0xd6cfb8));
        for k in 0..8 {
            let a = q.a0 + 9.0 + 5.0 * (k as f64);
            box_of(b, a, a + 2.0, q.f0 + 4.0, q.f0 + 8.0, q.z0 + 28.5, q.z0 + 29.6, pal.hex(DARK));
        }
        box_of(b, q.a0 + 14.0, q.a1 - 14.0, q.f0 + 4.0, q.f0 + 9.0, q.z0 + 2.0, q.z0 + 5.0, pal.hex(DARK));
    } else if it.kind == church::STOOL {
        box_of(b, q.a0, q.a1, q.f0, q.f1, q.z1 - 3.0, q.z1, wood.scaled(1.1));
        for (a, f) in [(q.a0, q.f0), (q.a1 - 3.0, q.f0), (q.a0, q.f1 - 3.0), (q.a1 - 3.0, q.f1 - 3.0)] {
            box_of(b, a, a + 3.0, f, f + 3.0, q.z0, q.z1 - 3.0, wood);
        }
    }
    b.mat = MAT_PLAIN | MAT_INDOOR;
}
