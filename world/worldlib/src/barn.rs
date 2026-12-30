// barn - the barn beside a farmhouse of the island's roads (docs/design/buildings.md): a lot of its own (worldgen's isleroads.rs puts
// it there), one hall of timber boards open to a pitched roof whose ridge runs from front to back. In the front a double door whose
// two leaves slide apart along the outside of the wall, as the hangar's do (sites.rs), and in the back an ordinary door. A hay loft's
// edge stands over the back of the hall, with a ladder up to it (ladders.rs), and bales and two posts stop walkers. Its code is worldgen's (civic.rs); worldlib's civic.rs
// hands it on to here.
//
// Places are the plan's, in units: x along the front from the end at `a` = shift - w/2, y from the back wall to the front.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_INDOOR, MAT_SIDING, MAT_WOOD};
use fang::color::Color;
use worldgen::civic::BARN;
use worldgen::furnish::{Piece, BOOKSHELF, COUNTER, OF_SEED, WARDROBE};
use worldgen::hash::mix;
use worldgen::houseplan::{Floor, HousePlan, Opening, Room, OPEN_BACK, OPEN_FRONT, OPEN_WINDOW};

use crate::civic::SERVICE;
use crate::gfx::Pal;
use crate::housewalk::{Block, HouseWalk, GROUND_UP, OUTER_T};
use crate::shapes::{quad_pts, tri_pts};
use crate::stairlooks;
use crate::town::{rich_window, Frame, HouseSpec};

pub const HALL: u8 = SERVICE + BARN; // the kind of its one room

pub const GATE_HALF: f64 = 55.0; // half the way in at the front
pub const GATE_HIGH: f64 = 130.0; // the doorway above the floor
const LEAF_W: f64 = 60.0; // each of its two leaves
pub const LOFT_UP: f64 = 136.0; // the underside of the hay loft above the floor
pub const LOFT_T: f64 = 8.0;
pub const LADDER_A: f64 = 46.0; // the ladder to it, beside the way from door to door
pub const POST_A: f64 = 80.0; // the loft's posts, as far to either side of the middle
pub const BALE: (f64, f64, f64) = (72.0, 44.0, 30.0); // a stack in a back corner: along the back wall, out from it, and one bale's height

const CW: i32 = 24;
const CH: i32 = 16;
const HAY: u32 = 0xc7a64e;
const BOARD: u32 = 0x8a6f4d;

pub fn is(civic: u8) -> bool {
    civic == BARN
}

pub fn spec(mut s: HouseSpec) -> HouseSpec {
    s.storeys = 1;
    s.pitched = true;
    s.ridge_lat = false; // the gables are front and back
    s
}

// Dark red or weathered boards. In the richer look what is left of the red, and grey, light enough to tell the boards apart in the shade.
pub fn wall_colour(pal: &Pal, s: &HouseSpec) -> Color {
    if pal.rich {
        let tones: [u32; 4] = [0xbc9482, 0xb08c7e, 0xb8ae9c, 0xc2b4a0];
        return pal.hex(tones[s.wi & 3]);
    }
    boards_colour(pal, s)
}

// What its boards are inside.
fn boards_colour(pal: &Pal, s: &HouseSpec) -> Color {
    let tones: [u32; 4] = [0x8a3b2c, 0x74302a, 0x7d6c55, 0x8b7b64];
    pal.hex(tones[s.wi & 3])
}

// How far the hay loft reaches out from the back wall.
pub fn loft_deep(s: &HouseSpec) -> f64 {
    (s.d * 0.3).max(108.0)
}

fn opening(f: &mut Floor, s: &HouseSpec, kind: u8, along: bool, at: f64, mid: f64, half: f64) {
    let cell = if along { (CW as f64) / s.w } else { (CH as f64) / s.d };
    f.openings.push(Opening { kind: kind, along_i: along, at: at, from: (mid - half) * cell, to: (mid + half) * cell, a: 0, b: -1 });
}

// One hall: the doors in the middle of the front and of the back, a small window near each front corner and one in each side.
pub fn plan(s: &HouseSpec) -> HousePlan {
    let (cw, ch) = (CW as f64, CH as f64);
    let mut f = Floor { rooms: Vec::new(), walls: Vec::new(), openings: Vec::new(), stairs: Vec::new() };
    f.rooms.push(Room { kind: HALL, rects: vec![[0.0, 0.0, cw, ch]] });
    let mid = s.w * 0.5;
    opening(&mut f, s, OPEN_FRONT, true, ch, mid, 21.0);
    opening(&mut f, s, OPEN_BACK, true, 0.0, mid, 21.0);
    for u in [50.0, s.w - 50.0] {
        opening(&mut f, s, OPEN_WINDOW, true, ch, u, 20.0);
    }
    for side in [0.0, cw] {
        opening(&mut f, s, OPEN_WINDOW, false, side, s.d * 0.3, 20.0);
    }
    HousePlan { cw: CW, ch: CH, floors: vec![f] }
}

// A workbench by one side wall, shelves by the other and a locker by the front.
pub fn furnish(s: &HouseSpec, seed: u32, room: usize, out: &mut Vec<Piece>) {
    let (w, d) = (s.w, s.d);
    let mut add = |kind: u8, x: f64, y: f64, wide: f64, deep: f64, high: f64, turn: u8| {
        let (hx, hy) = if turn % 2 == 0 { (wide * 0.5, deep * 0.5) } else { (deep * 0.5, wide * 0.5) };
        let tint = mix(seed, out.len() as u32);
        out.push(Piece { kind: kind, floor: 0, room: room, x: x, y: y, hx: hx, hy: hy, base: 0.0, height: high, turn: turn, blocks: true, house: seed, tint: tint, state: OF_SEED });
    };
    add(COUNTER, w - OUTER_T - 14.0, d * 0.6, 90.0, 26.0, 27.0, 3);
    for k in 0..2 {
        add(BOOKSHELF, OUTER_T + 6.5, d * 0.42 + 23.0 + (k as f64) * 47.0, 46.0, 12.0, 60.0, 1);
    }
    add(WARDROBE, OUTER_T + 11.0, d - OUTER_T - 40.0, 38.0, 20.0, 62.0, 1);
    // the free end of the other side wall, where the lot is deep enough for it: a second bench, clear of the window and the first one
    if d >= 400.0 {
        add(COUNTER, w - OUTER_T - 14.0, d * 0.84, 68.0, 26.0, 27.0, 3);
    }
}

// The front door's hole is the double door's, whatever the plan's cells make of it.
pub fn reshape(h: &mut HouseWalk) {
    if !is(h.spec.civic) {
        return;
    }
    for n in 0..h.cuts.len() {
        if h.cuts[n].front {
            h.cuts[n].lo = h.spec.shift - GATE_HALF;
            h.cuts[n].hi = h.spec.shift + GATE_HALF;
            h.cuts[n].z1 = h.floor_z(0) + GATE_HIGH;
        }
    }
}

// The stacks of bales in the back corners and the two posts under the loft, in the house's frame.
pub fn standing(s: &HouseSpec) -> [Block; 4] {
    let floor = s.base + GROUND_UP;
    let (a0, a1) = (s.shift - s.w * 0.5 + OUTER_T, s.shift + s.w * 0.5 - OUTER_T);
    let back = s.front_b - s.d + OUTER_T;
    let edge = s.front_b - s.d + loft_deep(s);
    let post = |a: f64| Block::new(a - 6.0, a + 6.0, edge - 14.0, edge - 2.0, floor, floor + LOFT_UP);
    [
        Block::new(a0, a0 + BALE.0, back, back + BALE.1, floor, floor + 2.0 * BALE.2),
        Block::new(a1 - BALE.0, a1, back, back + BALE.1, floor, floor + 2.0 * BALE.2),
        post(s.shift - POST_A),
        post(s.shift + POST_A),
    ]
}

// The hay on the loft, with room left where the ladder comes up.
pub fn loft_bales(s: &HouseSpec) -> Vec<Block> {
    let edge = s.front_b - s.d + loft_deep(s);
    let (a0, a1) = (s.shift - s.w * 0.5 + OUTER_T, s.shift + s.w * 0.5 - OUTER_T);
    let z = s.base + GROUND_UP + LOFT_UP + LOFT_T;
    let seed = mix(s.lcx.floor() as i32 as u32, s.lcy.floor() as i32 as u32);
    let count = ((a1 - a0) / 66.0) as u32;
    let mut out = Vec::new();
    for k in 0..count {
        let roll = mix(seed, 40 + k);
        let u = a0 + (a1 - a0) * (k as f64 + 0.5) / (count as f64);
        if roll % 4 == 0 || (u - s.shift - LADDER_A).abs() < 58.0 {
            continue;
        }
        out.push(Block::new(u - 29.0, u + 29.0, edge - 52.0, edge - 12.0, z, z + 28.0));
        if roll % 3 == 0 {
            out.push(Block::new(u - 26.0, u + 26.0, edge - 88.0, edge - 54.0, z, z + 26.0));
        }
    }
    out
}

// What of the hall stops walkers beside its furniture, and the loft, which stops the camera.
pub fn fit(h: &mut HouseWalk) {
    if !is(h.spec.civic) {
        return;
    }
    let s = h.spec;
    for b in standing(&s) {
        h.pieces.push(b);
    }
    let floor = s.base + GROUND_UP;
    let back = s.front_b - s.d;
    h.cover.push(Block::new(s.shift - s.w * 0.5, s.shift + s.w * 0.5, back, back + loft_deep(&s), floor + LOFT_UP, floor + LOFT_UP + LOFT_T));
}

// The two leaves of the front door, slid apart by `t` of their way (0 shut, 1 open), in front of the frame.
pub(crate) fn gate(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, t: f64, wood: Color) {
    let floor = s.base + GROUND_UP;
    let f = s.front_b;
    for sg in [-1.0, 1.0] {
        let near = s.shift + sg * (0.5 + (GATE_HALF - 0.5) * t);
        let far = near + sg * LEAF_W;
        let (u0, u1) = (near.min(far), near.max(far));
        b.mat = MAT_WOOD;
        fr.cuboid(b, u0, u1, f + 5.2, f + 7.0, floor + 1.0, floor + GATE_HIGH - 1.0, wood);
        // white braces: a rail at the foot, one at the head and one across
        b.mat = MAT_PLAIN;
        let brace = if pal.rich { crate::oldtrade::eaves(pal) } else { pal.trim };
        for z in [8.0, GATE_HIGH - 14.0] {
            fr.cuboid(b, u0 + 3.0, u1 - 3.0, f + 7.0, f + 7.8, floor + z, floor + z + 6.0, brace);
        }
        let p = |u: f64, z: f64| fr.at(u, f + 7.6, floor + z);
        quad_pts(b, p(u0 + 3.0, 14.0), p(u0 + 10.0, 14.0), p(u1 - 3.0, GATE_HIGH - 14.0), p(u1 - 10.0, GATE_HIGH - 14.0), fr.at(u0, f, floor), brace);
    }
}

// The rail the leaves hang on.
fn rail(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let z = s.base + GROUND_UP + GATE_HIGH + 6.0;
    let reach = GATE_HALF + LEAF_W + 4.0;
    b.mat = MAT_PLAIN;
    fr.cuboid(b, s.shift - reach, s.shift + reach, s.front_b - 1.0, s.front_b + 9.0, z, z + 5.0, pal.hex(if pal.rich { 0x6e5646 } else { 0x3a3330 }));
}

// The inside of the hall that the walls do not say: the roof's underside and the gables, the tie beams, the loft with its hay, the posts
// and the bales on the floor. Where doors do not work, the front door's leaves stand open.
pub(crate) fn inside(b: &mut Batch, fr: &Frame, pal: &Pal, h: &HouseWalk, worked: bool) {
    let s = &h.spec;
    let top = s.top();
    let rise = s.w * 0.32; // town.rs, roof_rise
    let floor = s.base + GROUND_UP;
    let (mid, half) = (s.shift, s.w * 0.5);
    let back = s.front_b - s.d;
    let (f0, f1) = (back + OUTER_T, s.front_b - OUTER_T);
    let boards = pal.hex(BOARD);
    let timber = pal.hex(0x6a5138);
    let wall = boards_colour(pal, s).scaled(0.9);
    // the underside of the two slopes, a hair under the roof's own, and the gables from inside
    b.mat = MAT_WOOD | MAT_INDOOR;
    let above = fr.at(mid, (back + s.front_b) * 0.5, top + rise + 200.0);
    for sg in [-1.0, 1.0] {
        let a = mid + sg * half;
        quad_pts(b, fr.at(mid, f0, top + rise - 0.8), fr.at(mid, f1, top + rise - 0.8), fr.at(a, f1, top - 0.8), fr.at(a, f0, top - 0.8), above, boards);
    }
    b.mat = MAT_SIDING | MAT_INDOOR;
    for (f, way) in [(f0, -1.0), (f1, 1.0)] {
        tri_pts(b, fr.at(mid - half, f, top), fr.at(mid + half, f, top), fr.at(mid, f, top + rise), fr.at(mid, f + way * 50.0, top), wall);
    }
    // tie beams with a king post each, and the ridge
    b.mat = MAT_WOOD | MAT_INDOOR;
    let beams = 3;
    let open = back + loft_deep(s) + 6.0; // none over the loft, where a head would meet it
    for k in 0..beams {
        let f = open + (f1 - open) * (k as f64 + 0.5) / (beams as f64);
        fr.cuboid(b, mid - half + OUTER_T, mid + half - OUTER_T, f - 4.0, f + 4.0, top - 9.0, top, timber);
        fr.cuboid(b, mid - 3.5, mid + 3.5, f - 3.5, f + 3.5, top, top + rise - 4.0, timber);
    }
    fr.cuboid(b, mid - 3.0, mid + 3.0, f0, f1, top + rise - 9.0, top + rise - 2.0, timber);
    // the loft, its front beam, and hay on it
    let edge = back + loft_deep(s);
    let (a0, a1) = (mid - half + OUTER_T, mid + half - OUTER_T);
    fr.cuboid(b, a0, a1, f0, edge, floor + LOFT_UP, floor + LOFT_UP + LOFT_T, boards);
    // (its ends are in the walls: flush with the loft's they would lie in one plane with them)
    fr.cuboid(b, a0 - 2.0, a1 + 2.0, edge - 6.0, edge + 2.0, floor + LOFT_UP - 7.0, floor + LOFT_UP + LOFT_T + 1.0, timber);
    for q in loft_bales(s) {
        bale(b, fr, pal, q.a0, q.a1, q.f0, q.f1, q.z0, q.z1);
    }
    crate::ladders::inside_barn(b, fr, s, timber);
    let at = standing(s);
    for n in 0..2 {
        let q = at[n];
        for level in 0..2 {
            let z = floor + (level as f64) * BALE.2;
            bale(b, fr, pal, q.a0 + (level as f64) * 4.0, q.a1 - (level as f64) * 4.0, q.f0, q.f1 - (level as f64) * 3.0, z, z + BALE.2);
        }
    }
    b.mat = MAT_WOOD | MAT_INDOOR;
    for n in 2..4 {
        let q = at[n];
        fr.cuboid(b, q.a0, q.a1, q.f0, q.f1, floor, floor + LOFT_UP, timber);
    }
    if !worked {
        gate(b, fr, pal, s, 1.0, pal.door);
    }
}

// A bale of hay, with its two strings.
fn bale(b: &mut Batch, fr: &Frame, pal: &Pal, a0: f64, a1: f64, f0: f64, f1: f64, z0: f64, z1: f64) {
    b.mat = MAT_PLAIN | MAT_INDOOR;
    fr.cuboid(b, a0 + 0.5, a1 - 0.5, f0, f1, z0, z1 - 0.8, pal.hex(HAY));
    for k in [0.28, 0.72] {
        let u = a0 + (a1 - a0) * k;
        fr.cuboid(b, u - 1.2, u + 1.2, f0 - 0.4, f1 + 0.4, z0 + 0.3, z1 - 0.4, pal.hex(0x8b7234));
    }
}

// What the closed barn and the open one both have: the roof, the rail of the big door and the hay door in the front gable.
pub(crate) fn exterior(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    crate::town::roof_on(b, fr, pal, s, MAT_SIDING);
    let top = s.top();
    let f = s.front_b;
    let a = s.shift;
    rail(b, fr, pal, s);
    b.mat = MAT_WOOD;
    // (a shade off the doors' colour, by which the checks know a door)
    fr.cuboid(b, a - 30.0, a + 30.0, f - 0.5, f + 1.6, top + 14.0, top + 70.0, pal.door.scaled(0.9));
    if near {
        b.mat = MAT_PLAIN;
        for q in [[-34.0, -30.0, 14.0, 74.0], [30.0, 34.0, 14.0, 74.0], [-30.0, 30.0, 70.0, 74.0], [-30.0, 30.0, 10.0, 14.0], [-2.0, 2.0, 14.0, 70.0]] {
            let frame = if pal.rich { crate::oldtrade::eaves(pal) } else { pal.trim };
            fr.cuboid(b, a + q[0], a + q[1], f - 0.2, f + 2.4, top + q[2], top + q[3], frame); // (its back is inside the door)
        }
    }
    if pal.rich && near {
        worn(b, fr, pal, s);
    }
    b.mat = MAT_PLAIN;
}

// The doors and windows of the closed barn, where the open one has its holes. `ajar`: the big door stands open.
pub(crate) fn closed(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool, ajar: bool) {
    let p = plan(s);
    let holes = &p.floors[0].openings;
    for n in 0..holes.len() {
        let o = holes[n];
        let (side, start, scale) = if o.along_i {
            (if o.at == 0.0 { 1 } else { 0 }, s.shift - s.w * 0.5, s.w / p.cw as f64)
        } else {
            (if o.at == 0.0 { 3 } else { 2 }, s.front_b - s.d, s.d / p.ch as f64)
        };
        let u = start + (o.from + o.to) * scale * 0.5;
        if o.kind == OPEN_WINDOW {
            rich_window(b, fr, pal, s, side, u, s.base + 44.0, (o.to - o.from) * scale * 0.5, 38.0, near);
        } else if o.kind == OPEN_BACK {
            crate::premises::closed_door(b, fr, pal, s, o.kind, u, near, false);
        }
    }
    // the big door, its frame and the step before it
    let floor = s.base + GROUND_UP;
    let f = s.front_b;
    let a = s.shift;
    if ajar {
        b.mat = MAT_PLAIN;
        fr.cuboid(b, a - GATE_HALF, a + GATE_HALF, f - 1.0, f + 0.6, floor + 0.5, floor + GATE_HIGH, pal.hex(0x2b2420));
    }
    gate(b, fr, pal, s, if ajar { 1.0 } else { 0.0 }, pal.door);
    b.mat = MAT_PLAIN;
    for u in [a - GATE_HALF - 5.0, a + GATE_HALF - 1.0] {
        fr.cuboid(b, u, u + 6.0, f - 1.0, f + 5.0, floor, floor + GATE_HIGH - 1.0, pal.trim);
    }
    fr.cuboid(b, a - GATE_HALF - 5.0, a + GATE_HALF + 5.0, f - 1.0, f + 5.0, floor + GATE_HIGH - 1.0, floor + GATE_HIGH + 5.0, pal.trim);
    b.mat = crate::mats::MAT_CONCRETE;
    stairlooks::doorstep(b, fr, a - GATE_HALF - 17.0, a + GATE_HALF + 17.0, f, f + 30.0, s.base - 12.0, floor, pal.kerb);
    stairlooks::doorstep(b, fr, a - GATE_HALF - 17.0, a + GATE_HALF + 17.0, f + 28.5, f + 46.0, s.base - 12.0, s.base + 9.0, pal.kerb);
    b.mat = MAT_PLAIN;
}

// The boards of the walls inside.
pub fn room_colour(pal: &Pal, s: &HouseSpec) -> Color {
    boards_colour(pal, s).scaled(0.85)
}

// The richer look: gutters, a meter box by the big door, boards nailed over rotten ones.
fn worn(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let w = crate::walls::Walls::of(fr, s);
    let floor = s.base + GROUND_UP;
    let rise = s.w * 0.32; // town.rs, roof_rise
    let slope = rise / (s.w * 0.5);
    let over = (12.0 / slope).min(26.0).max(8.0); // (town.rs, roof_on)
    crate::oldtrade::gutters(b, fr, pal, s, s.top() - slope * over, over);
    crate::oldtrade::meter(b, &w, pal, 0, s.shift + GATE_HALF + LEAF_W + 16.0, floor + 40.0);
    let was = crate::oldtrade::weather(b, MAT_SIDING, floor - 20.0);
    for (side, u, z) in [(1, s.shift - s.w * 0.28, 8.0), (2, w.f[0] + s.d * 0.7, 40.0), (3, w.f[0] + s.d * 0.62, 12.0)] {
        if !crate::upkeep::left(pal) {
            break;
        }
        w.flat(b, side, [u - 34.0, u + 26.0], [floor + z, floor + z + 24.0], 0.5, pal.hex(0xb4ac9e));
        w.flat(b, side, [u - 18.0, u + 40.0], [floor + z + 24.0, floor + z + 36.0], 0.5, pal.hex(0x857a6a));
    }
    b.grain = was;
    b.mat = MAT_PLAIN;
}
