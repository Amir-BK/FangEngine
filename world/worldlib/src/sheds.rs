// sheds - the fishermen's smokehouse and boat sheds (docs/design/landmarks.md, "The fishing village"), houses of wharf.rs. A boat shed is
// grey boards under a gable to the sea: a wide doorway to the water with its two leaves slid aside, a small door in the side, a rowing
// boat on a cradle inside, nets and oars on the walls. The smokehouse is tarred black with a low chimney: a room with a bench, and the
// smoke room, where the fish still hang from their rods over a cold stove.
//
// Places are the plan's, in units: x along the front, y from the back wall to the front.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_BRICK, MAT_CONCRETE, MAT_INDOOR, MAT_SHINGLE, MAT_SIDING, MAT_WOOD};
use fang::color::Color;
use survival::item::{self, ItemId};
use worldgen::civic::{BOATSHED, SMOKEHOUSE};
use worldgen::furnish::{Piece, CHAIR, COUNTER, TABLE, WARDROBE};
use worldgen::hash::mix;
use worldgen::houseplan::{HousePlan, OPEN_BACK, OPEN_FRONT, OPEN_INNER, OPEN_WINDOW};

use crate::civic::SERVICE;
use crate::gfx::Pal;
use crate::housewalk::{HouseWalk, GROUND_UP, OUTER_T};
use crate::obstacle::Obstacle;
use crate::shapes::{link, quad_pts, tri_pts};
use crate::solids::Here;
use crate::town::{Frame, HouseSpec};
use crate::wharf::{self, block, piece, Make};

// (kinds of rooms of their own: SERVICE + 90 to 94)
pub const SHED: u8 = SERVICE + 90;
pub const BENCH: u8 = SERVICE + 91;
pub const SMOKE: u8 = SERVICE + 92;

const STOREY: f64 = 120.0;
const GATE_HALF: f64 = 80.0; // half the doorway to the water, and how high it is above the floor
const GATE_HIGH: f64 = 102.0;
const SIDE_DOOR: f64 = 330.0; // where the small door of a boat shed is, from the back

pub fn is(civic: u8) -> bool {
    civic == SMOKEHOUSE || civic == BOATSHED
}

pub fn spec(mut s: HouseSpec) -> HouseSpec {
    s.storeys = 1;
    s.pitched = true;
    s.ridge_lat = false; // the gables are front and back
    s
}

pub fn storey(civic: u8) -> Option<f64> {
    if is(civic) { Some(STOREY) } else { None }
}

pub fn wall_colour(pal: &Pal, s: &HouseSpec) -> Color {
    if s.civic == SMOKEHOUSE {
        pal.hex(if pal.rich { 0xb6ac9a } else { 0x66564a }) // (the tar has weathered grey)
    } else if pal.rich {
        pal.hex([0xc6c0ae, 0xbab29f][s.wi & 1])
    } else {
        pal.hex([0x8d877a, 0x7e776a][s.wi & 1])
    }
}

pub fn wall_material(_s: &HouseSpec) -> u8 {
    MAT_SIDING
}

pub fn rise(s: &HouseSpec) -> Option<f64> {
    if is(s.civic) { Some(if s.civic == SMOKEHOUSE { 82.0 } else { 106.0 }) } else { None }
}

pub fn plan(s: &HouseSpec) -> HousePlan {
    let (cw, ch) = wharf::cells(s);
    let (w, h) = (cw as f64, ch as f64);
    let mut m = Make::new();
    if s.civic == SMOKEHOUSE {
        m.room(BENCH, vec![[0.0, 0.0, 10.0, h]]);
        m.room(SMOKE, vec![[10.0, 0.0, w, h]]);
        m.wall(false, 10.5, 0.0, h);
        m.hole(OPEN_FRONT, true, h, 80.0, 21.0, 0, -1);
        m.hole(OPEN_INNER, false, 10.5, 214.0, 21.0, 1, 0);
        m.hole(OPEN_WINDOW, false, 0.0, 120.0, 22.0, 0, -1);
        m.hole(OPEN_WINDOW, false, 0.0, 230.0, 22.0, 0, -1);
        m.hole(OPEN_WINDOW, true, 0.0, 80.0, 20.0, 0, -1);
        m.hole(OPEN_WINDOW, true, h, 250.0, 14.0, 1, -1);
    } else {
        m.room(SHED, vec![[0.0, 0.0, w, h]]);
        // (the small door is the front one, which the rules count; the wide one to the water is a second way out)
        m.hole(OPEN_FRONT, false, 0.0, SIDE_DOOR, 21.0, 0, -1);
        m.hole(OPEN_BACK, true, h, s.w * 0.5, GATE_HALF, 0, -1);
        m.hole(OPEN_WINDOW, false, 0.0, 130.0, 24.0, 0, -1);
        m.hole(OPEN_WINDOW, false, w, 130.0, 24.0, 0, -1);
        m.hole(OPEN_WINDOW, false, w, 320.0, 24.0, 0, -1);
        m.hole(OPEN_WINDOW, true, 0.0, s.w * 0.5, 26.0, 0, -1);
    }
    HousePlan { cw: cw, ch: ch, floors: vec![m.f] }
}

pub fn furnish(plan: &HousePlan, s: &HouseSpec, seed: u32, floor: usize, room: usize, out: &mut Vec<Piece>) {
    let kind = plan.floors[floor].rooms[room].kind;
    let (w, d) = (s.w, s.d);
    if kind == SHED {
        piece(seed, floor, room, COUNTER, 76.0, OUTER_T + 14.0, [100.0, 26.0, 27.0], 0, out);
        piece(seed, floor, room, WARDROBE, w - OUTER_T - 25.0, OUTER_T + 11.0, [38.0, 20.0, 62.0], 0, out);
        piece(seed, floor, room, WARDROBE, w - OUTER_T - 11.0, 222.0, [38.0, 20.0, 62.0], 3, out);
    } else if kind == BENCH {
        piece(seed, floor, room, TABLE, 46.0, 176.0, [62.0, 34.0, 25.0], 1, out);
        piece(seed, floor, room, CHAIR, 80.0, 164.0, [15.0, 15.0, 30.0], 1, out);
        piece(seed, floor, room, COUNTER, 94.0, OUTER_T + 14.0, [80.0, 26.0, 27.0], 0, out); // (its end not in line with the end of the sill over it)
        piece(seed, floor, room, WARDROBE, 134.0, d - OUTER_T - 11.0, [38.0, 20.0, 62.0], 2, out);
    } else {
        piece(seed, floor, room, TABLE, w - OUTER_T - 17.0, 150.0, [72.0, 30.0, 25.0], 3, out);
    }
}

// The wide doorway is higher than a door, and no leaf hangs in it.
pub fn fit(h: &mut HouseWalk) {
    if h.spec.civic == SMOKEHOUSE {
        // the smoke stove
        let s = h.spec;
        let floor = s.base + GROUND_UP;
        h.pieces.push(block(&s, 222.0, 266.0, OUTER_T, OUTER_T + 34.0, floor, floor + 36.0));
    }
    if h.spec.civic != BOATSHED {
        return;
    }
    let s = h.spec;
    let floor = s.base + GROUND_UP;
    for n in 0..h.cuts.len() {
        if h.cuts[n].door && !h.cuts[n].front {
            h.cuts[n].z1 = floor + GATE_HIGH;
        }
    }
    let mut n = 0;
    while n < h.doors.len() {
        if h.cuts[h.doors[n].cut].front {
            n += 1;
        } else {
            h.doors.remove(n);
        }
    }
    h.leaves.clear();
    h.solid.clear();
    h.add_solid();
    // the boat on its cradle
    h.pieces.push(block(&s, s.w * 0.5 - 25.0, s.w * 0.5 + 25.0, 118.0, 254.0, floor, floor + 36.0));
}

pub(crate) fn inside(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    if !is(s.civic) {
        return;
    }
    let floor = s.base + GROUND_UP;
    let (a0, f0) = (s.shift - s.w * 0.5, s.front_b - s.d);
    let top = s.top();
    let timber = pal.hex(0x5f4a36);
    let seed = mix(s.lcx.floor() as i32 as u32, s.lcy.floor() as i32 as u32);
    b.mat = MAT_WOOD | MAT_INDOOR;
    if s.civic == SMOKEHOUSE {
        // rods under the ceiling of the smoke room, and what still hangs from them
        let (dark, pale) = (pal.hex(0x4a3826), pal.hex(0x8a6436));
        for (k, y) in [62.0, 112.0, 162.0, 250.0].iter().enumerate() {
            let y = *y;
            link(b, fr.at(a0 + 170.0, f0 + y, floor + 84.0), fr.at(a0 + s.w - OUTER_T, f0 + y, floor + 84.0), 2.0, 2.0, timber);
            for j in 0..9 {
                let roll = mix(seed, (k * 20 + j) as u32);
                if roll % 5 == 0 {
                    continue;
                }
                let u = a0 + 182.0 + 13.5 * (j as f64);
                let long = 14.0 + (roll % 5) as f64;
                // smoked brown, tied by the tail
                let o = fr.at(u, f0 + y, floor + 83.0);
                let bed = Here { origin: o, u: fr.at(u + 1.0, f0 + y, floor + 83.0) - o, w: fr.at(u, f0 + y + 1.0, floor + 83.0) - o, up: fr.at(u, f0 + y, floor + 84.0) - o };
                b.mat = MAT_PLAIN | MAT_INDOOR;
                let hung = bed.moved(0.0, 0.0, 0.0, ((roll >> 9) % 628) as f64 * 0.01);
                crate::fishers::dried(b, &hung, long * 1.2, 0.8 + ((roll >> 4) % 5) as f32 * 0.1, dark, pale);
                b.mat = MAT_WOOD | MAT_INDOOR;
            }
        }
        // soot on the wall behind the stove, and its pipe
        b.mat = MAT_PLAIN | MAT_INDOOR;
        fr.cuboid(b, a0 + 212.0, a0 + 276.0, f0 + OUTER_T, f0 + OUTER_T + 0.8, floor, floor + 76.0, pal.hex(0x1d1a18));
        // the stove it was all done with: a drum of riveted iron, its door hanging open on cold ash
        let iron = pal.hex(0x4a423a);
        fr.cuboid(b, a0 + 222.0, a0 + 266.0, f0 + OUTER_T + 1.0, f0 + OUTER_T + 34.0, floor, floor + 36.0, iron);
        fr.cuboid(b, a0 + 232.0, a0 + 256.0, f0 + OUTER_T + 34.0, f0 + OUTER_T + 34.8, floor + 6.0, floor + 24.0, pal.hex(0x14100e));
        fr.cuboid(b, a0 + 256.8, a0 + 259.0, f0 + OUTER_T + 34.8, f0 + OUTER_T + 52.0, floor + 6.0, floor + 24.0, iron.scaled(1.4));
        for z in [floor + 3.0, floor + 30.0] {
            fr.cuboid(b, a0 + 221.2, a0 + 266.8, f0 + OUTER_T + 0.4, f0 + OUTER_T + 35.6, z, z + 3.0, iron.scaled(0.6));
        }
        fr.cuboid(b, a0 + 240.0, a0 + 248.0, f0 + OUTER_T + 6.0, f0 + OUTER_T + 14.0, floor + 36.0, top - 1.5, pal.hex(0x2f2c2a));
        return;
    }
    // tie beams
    for y in [96.0, 224.0, 352.0] {
        fr.cuboid(b, a0 + OUTER_T, a0 + s.w - OUTER_T, f0 + y - 4.0, f0 + y + 4.0, top - 11.0, top - 1.6, timber);
    }
    // the boat, keel on two trestles, bow to the water
    let (mid, along) = (a0 + s.w * 0.5, f0 + 184.0);
    for y in [146.0, 222.0] {
        fr.cuboid(b, mid - 27.0, mid + 27.0, f0 + y - 4.0, f0 + y + 4.0, floor + 9.0, floor + 15.0, timber);
        for u in [mid - 22.0, mid + 22.0] {
            fr.cuboid(b, u - 4.0, u + 4.0, f0 + y - 3.0, f0 + y + 3.0, floor, floor + 9.0, timber);
            link(b, fr.at(u, f0 + y, floor + 13.0), fr.at(u + (u - mid) * 0.15, f0 + y, floor + 34.0), 2.5, 2.0, timber);
        }
    }
    let heading = fang::math::atan2(fr.fy as f32, fr.fx as f32) as f64;
    crate::fishers::boat(b, (seed % 4) as u8, fr.at(mid, along, floor + 23.0), heading, false, true);
    // oars on pegs along one wall
    b.mat = MAT_WOOD | MAT_INDOOR;
    let oar = pal.hex(0xa08a66);
    let face = a0 + s.w - OUTER_T - 3.0;
    for (k, z) in [58.0, 70.0, 82.0].iter().enumerate() {
        let y = f0 + 262.0 + 9.0 * (k as f64);
        link(b, fr.at(face, y, floor + *z), fr.at(face, y + 116.0, floor + *z), 1.8, 1.8, oar);
        fr.cuboid(b, face - 1.0, face + 1.0, y + 110.0, y + 138.0, floor + *z - 4.5, floor + *z + 4.5, oar.scaled(0.85));
    }
    // a net hung on the other, and coils of rope on the floor
    b.mat = MAT_PLAIN | MAT_INDOOR;
    let net = pal.hex(0x3f4c47);
    let face = a0 + OUTER_T + 1.5;
    let hang = |i: i32, j: i32| {
        let y = f0 + 176.0 + 14.0 * (j as f64);
        fr.at(face, y, floor + 98.0 - 13.0 * (i as f64) - 4.0 * ((j * (8 - j)) as f64) * (i as f64) / 16.0)
    };
    for j in 0..9 {
        for i in 0..5 {
            if i < 4 {
                link(b, hang(i, j), hang(i + 1, j), 0.6, 0.6, net);
            }
            if j < 8 {
                link(b, hang(i, j), hang(i, j + 1), 0.6, 0.6, net);
            }
        }
    }
    let rope = pal.hex(0xb8a078);
    for (x, y) in [(52.0, 420.0), (268.0, 72.0)] {
        for k in 0..3 {
            let r = 13.0 - 3.0 * (k as f64);
            for i in 0..8 {
                let p = |t: i32| {
                    let t = (t as f64) * 0.7853981633974483;
                    fr.at(a0 + x + worldgen::water::cos64(t) * r, f0 + y + worldgen::water::sin64(t) * r, floor + 2.0 + 3.0 * (k as f64))
                };
                link(b, p(i), p(i + 1), 2.2, 2.2, rope);
            }
        }
    }
}

pub(crate) fn closed(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool, _ajar: bool) {
    let p = plan(s);
    let floor = s.base + GROUND_UP;
    for o in p.floors[0].openings.iter() {
        if o.kind == OPEN_INNER {
            continue;
        }
        let (side, start) = if o.along_i { (if o.at == 0.0 { 1 } else { 0 }, s.shift - s.w * 0.5) } else { (if o.at == 0.0 { 3 } else { 2 }, s.front_b - s.d) };
        let u = start + (o.from + o.to) * wharf::CELL * 0.5;
        let half = (o.to - o.from) * wharf::CELL * 0.5;
        if o.kind == OPEN_WINDOW {
            crate::town::rich_window(b, fr, pal, s, side, u, s.base + 44.0, half, 38.0, near);
        } else if o.kind == OPEN_BACK {
            // dark inside the wide doorway
            b.mat = MAT_PLAIN;
            fr.cuboid(b, u - half, u + half, s.front_b - 1.0, s.front_b + 0.6, floor + 0.5, floor + GATE_HIGH, pal.hex(0x2b2420));
        } else {
            b.mat = MAT_WOOD;
            let top = floor + s.door_h();
            if side == 0 {
                fr.cuboid(b, u - half, u + half, s.front_b - 1.0, s.front_b + 2.0, floor, top, pal.door.scaled(0.8));
            } else {
                let wall = s.shift - s.w * 0.5;
                fr.cuboid(b, wall - 2.0, wall + 1.0, u - half, u + half, floor, top, pal.door.scaled(0.8));
            }
        }
    }
}

// The roof, which is tar paper and old shingles, the gables, and what is on the walls outside.
pub(crate) fn exterior(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let smoke = s.civic == SMOKEHOUSE;
    let (a0, a1) = (s.shift - s.w * 0.5, s.shift + s.w * 0.5);
    let (f0, f1) = (s.front_b - s.d, s.front_b);
    let am = s.shift;
    let top = s.top();
    let high = match rise(s) {
        Some(h) => h,
        None => return,
    };
    let wall = wall_colour(pal, s);
    let roof = pal.hex(match (smoke, pal.rich) {
        (true, false) => 0x2c2a2a,
        (false, false) => 0x6a6258,
        (true, true) => 0x57534c,
        (false, true) => 0x767064,
    });
    let trim = pal.hex(match (smoke, pal.rich) {
        (true, false) => 0x241f1b,
        (false, false) => 0x5b5348,
        (true, true) => 0x6a6258,
        (false, true) => 0x7a7264,
    });
    b.mat = MAT_SIDING;
    let was = b.grain;
    if pal.rich {
        b.grain = crate::town::weathered(pal, s, top + high);
    }
    for (f, way) in [(f0, -1.0), (f1, 1.0)] {
        tri_pts(b, fr.at(a0, f, top), fr.at(a1, f, top), fr.at(am, f, top + high), fr.at(am, f - way * 60.0, top), wall);
    }
    b.grain = was;
    let slope = high / (s.w * 0.5);
    let over = 16.0;
    let low = top - slope * over;
    let (g0, g1) = (f0 - 16.0, f1 + 22.0);
    for sg in [-1.0, 1.0] {
        let eave = am + sg * (s.w * 0.5 + over);
        let under = fr.at(am + sg * s.w * 0.25, (f0 + f1) * 0.5, top);
        b.mat = MAT_SHINGLE;
        quad_pts(b, fr.at(am, g0, top + high + 6.0), fr.at(am, g1, top + high + 6.0), fr.at(eave, g1, low + 6.0), fr.at(eave, g0, low + 6.0), under, roof);
        b.mat = MAT_WOOD;
        quad_pts(b, fr.at(am, g0, top + high + 0.8), fr.at(am, g1, top + high + 0.8), fr.at(eave, g1, low + 0.8), fr.at(eave, g0, low + 0.8), fr.at(am + sg * s.w * 0.25, (f0 + f1) * 0.5, top + high * 2.0), trim);
        // the boards along the gable's edges, and under the eaves
        for g in [g0, g1] {
            quad_pts(b, fr.at(am, g, top + high - 4.0), fr.at(eave, g, low - 4.0), fr.at(eave, g, low + 6.0), fr.at(am, g, top + high + 6.0), fr.at(am, (f0 + f1) * 0.5, top), trim);
        }
        quad_pts(b, fr.at(eave, g0, low - 2.0), fr.at(eave, g1, low - 2.0), fr.at(eave, g1, low + 6.0), fr.at(eave, g0, low + 6.0), under, trim);
    }
    b.mat = MAT_WOOD;
    for (ca, cf) in [(a0, f0), (a1, f0), (a0, f1), (a1, f1)] {
        fr.cuboid(b, ca - 5.0, ca + 5.0, cf - 5.0, cf + 5.0, s.base - 12.0, top, trim);
    }
    let floor = s.base + GROUND_UP;
    if pal.rich && near {
        crate::oldtrade::gutters(b, fr, pal, s, low - 2.0, over);
        // boards nailed over where others rotted, on the end away from the doors
        let w = crate::walls::Walls::of(fr, s);
        let was = crate::oldtrade::weather(b, MAT_SIDING, floor - 20.0);
        let u = f0 + s.d * if smoke { 0.55 } else { 0.66 };
        if crate::upkeep::left(pal) {
            w.flat(b, 2, [u - 30.0, u + 22.0], [floor + 6.0, floor + 27.0], 0.5, pal.hex(0xada598));
            w.flat(b, 2, [u - 14.0, u + 34.0], [floor + 27.0, floor + 41.0], 0.5, pal.hex(0x8d8272));
        }
        b.grain = was;
    }
    if smoke {
        // the chimney over the smoke room, low and black at the lip
        let ca = am + 80.0;
        b.mat = MAT_BRICK;
        fr.cuboid(b, ca - 20.0, ca + 20.0, f0 + 40.0, f0 + 82.0, top + 20.0, top + high + 30.0, pal.hex(if pal.rich { 0x8c7a6c } else { 0x8a6150 }));
        b.mat = MAT_CONCRETE;
        fr.cuboid(b, ca - 24.0, ca + 24.0, f0 + 36.0, f0 + 86.0, top + high + 30.0, top + high + 37.0, pal.hex(0x262321));
        return;
    }
    // the two leaves of the wide door, slid to the sides along their rail
    b.mat = MAT_WOOD;
    let leaf = pal.hex(if pal.rich { 0x8a7a68 } else { 0x7a5a40 });
    let was = b.grain;
    if pal.rich {
        b.mat = MAT_SIDING;
        b.grain = crate::roompaint::foot_byte(floor - 20.0);
    }
    for (k, sg) in [(0, -1.0), (1, 1.0)] {
        let (u0, u1) = (am + sg * (GATE_HALF + 2.0), am + sg * (s.w * 0.5 - 4.0));
        let (u0, u1) = (u0.min(u1), u0.max(u1));
        let skew = if k == 1 { 1.5 } else { 0.0 }; // (its face not in one plane with the corner post's and the doorway's frame)
        fr.cuboid(b, u0, u1, f1 + 1.0 + skew, f1 + 4.0 + skew, floor - 4.0, floor + GATE_HIGH + 2.0, leaf);
        if near {
            for z in [floor + 12.0, floor + GATE_HIGH - 16.0] {
                fr.cuboid(b, u0 + 3.0, u1 - 3.0, f1 + 4.0 + skew, f1 + 5.5 + skew, z, z + 8.0, trim);
            }
            link(b, fr.at(u0 + 6.0, f1 + 5.0 + skew, floor + 20.0), fr.at(u1 - 6.0, f1 + 5.0 + skew, floor + GATE_HIGH - 14.0), 2.0, 2.0, trim);
        }
    }
    b.grain = was;
    b.mat = MAT_PLAIN;
    fr.cuboid(b, a0 + 2.0, a1 - 2.0, f1 + 0.5, f1 + 7.0, floor + GATE_HIGH + 3.0, floor + GATE_HIGH + 8.0, pal.hex(0x3b3936));
    if !near {
        return;
    }
    // a lifebuoy by the small door and floats strung under the front gable
    let cork = pal.hex(if pal.rich { 0x8a6a52 } else { 0xa2633c });
    for k in 0..7 {
        let u = am - 66.0 + 22.0 * (k as f64);
        let z = top + 14.0 - 3.0 * ((k * (6 - k)) as f64) * 0.5;
        link(b, fr.at(u, f1 + 3.0, z), fr.at(u, f1 + 3.0, z - 9.0), 4.0, 4.0, cork.scaled(if k % 2 == 0 { 1.0 } else { 0.75 }));
    }
    b.mat = MAT_PLAIN;
}

pub fn collision(_s: &HouseSpec, _obs: &mut Vec<Obstacle>) {}

pub fn room_colour(pal: &Pal, room: u8) -> Option<Color> {
    if room == SHED {
        Some(pal.hex(0x6c6354))
    } else if room == BENCH {
        Some(pal.hex(0x8a7356))
    } else if room == SMOKE {
        Some(pal.hex(0x665342))
    } else {
        None
    }
}

pub fn supplies(room: u8) -> Option<(u32, u32, &'static [ItemId])> {
    if room == SHED {
        Some((1, 3, &[item::TWINE, item::CLOTH, item::TAPE, item::BREAD, item::BEANS, item::WATER]))
    } else if room == BENCH {
        Some((1, 2, &[item::SOUP, item::CRACKERS, item::CLOTH, item::TWINE, item::KNIFE]))
    } else if room == SMOKE {
        Some((1, 2, &[item::RATION_BAR, item::BEANS, item::WOOD, item::JAM]))
    } else {
        None
    }
}
