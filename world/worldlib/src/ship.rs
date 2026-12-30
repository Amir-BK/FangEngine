// ship - the freighter that ran ashore beside the port (docs/design/landmarks.md, "The wreck and the light"), a house of wharf.rs. The
// house is the after half of her: the hold, and above it the crew's cabin and the wheelhouse, white. Round it and before and behind it the
// hull is drawn from outside: flat sides a little off the house's walls with holes where the walls have theirs, a round stern, a long low
// foredeck with its hatches and derrick, a raked stem, and on the house's roof the funnel. Her bow is at +a of the house, the sea's side.
//
// Places are the plan's, in units: x along the house from its after end, y from the back wall to the front (the quay's side).

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_INDOOR, MAT_PLASTER, MAT_WOOD};
use fang::color::Color;
use fang::math::Vec3;
use survival::item::{self, ItemId};
use worldgen::civic::FREIGHTER;
use worldgen::furnish::{Piece, BED, CHAIR, COUNTER, DESK, TABLE, WARDROBE};
use worldgen::hash::mix;
use worldgen::houseplan::{FORM_STRAIGHT, HousePlan, OPEN_FRONT, OPEN_INNER, OPEN_WINDOW};

use crate::civic::SERVICE;
use crate::gfx::Pal;
use crate::housewalk::{to_world, Block, HouseWalk, GROUND_UP};
use crate::obstacle::{Obstacle, KIND_STAND};
use crate::shapes::{link, prism, quad_pts, tri_pts};
use crate::town::{Frame, HouseSpec};
use crate::wharf::{self, block, piece, Make};

// (kinds of rooms of its own: SERVICE + 85 to 89)
pub const HOLD: u8 = SERVICE + 85;
pub const CABIN: u8 = SERVICE + 86;
pub const WHEELHOUSE: u8 = SERVICE + 87;

const STOREY: f64 = 104.0;
const WIDE: f64 = 448.0; // the house, along her
const AFT: f64 = -160.0; // its middle from the lot's
const SIDE: f64 = 163.5; // the hull's half beam: the house's walls are 3.5 inside it
const BULWARK: f64 = 22.0;
const KEEL: f64 = -96.0; // from the base: under the sand
const BOOT: f64 = 26.0; // where her red bottom ends, and the white line above it
const LINE: f64 = 33.0;
const HULL_SILL: f64 = 44.0; // the windows, as housewalk has them
const GLASS: f64 = 38.0;
const UPPER: (f64, f64) = (GROUND_UP + 40.0, 32.0); // and in the house on deck: clear of the bulwark, which hides the foot of its walls from outside
const TORN: f64 = 36.0; // half the hole in her side, and how high it goes above the base
const TORN_HIGH: f64 = 98.0;

const BLACK: u32 = 0x25272a;
const RED: u32 = 0x6e2a20;
const WHITE: u32 = 0xc4c0b2;
const RUST: u32 = 0x7a4526;
const DECK: u32 = 0x6b5040;
const IRON: u32 = 0x3b3936;

// The hull's outline from stern to stem: at the deck (a, half beam), and at the keel. From the lot's middle, along her.
const TOP: [[f64; 2]; 12] = [[-520.0, 64.0], [-500.0, 122.0], [-464.0, 152.0], [-420.0, SIDE], [-384.0, SIDE], [64.0, SIDE], [210.0, SIDE], [400.0, 147.0], [480.0, 122.0], [545.0, 84.0], [592.0, 45.0], [624.0, 0.0]];
const BOTTOM: [[f64; 2]; 12] = [[-466.0, 30.0], [-458.0, 80.0], [-440.0, 126.0], [-410.0, 156.0], [-384.0, SIDE], [64.0, SIDE], [210.0, SIDE], [390.0, 138.0], [452.0, 96.0], [500.0, 56.0], [526.0, 24.0], [540.0, 0.0]];

pub fn is(civic: u8) -> bool {
    civic == FREIGHTER
}

pub fn spec(mut s: HouseSpec) -> HouseSpec {
    s.storeys = 2;
    s.pitched = false;
    s.w = WIDE;
    s.shift = AFT;
    s
}

pub fn storey(civic: u8) -> Option<f64> {
    if is(civic) { Some(STOREY) } else { None }
}

pub fn wall_colour(pal: &Pal, _s: &HouseSpec) -> Color {
    pal.hex(WHITE)
}

pub fn wall_material(_s: &HouseSpec) -> u8 {
    MAT_PLASTER
}

pub fn rise(_s: &HouseSpec) -> Option<f64> {
    None
}

pub fn plan(s: &HouseSpec) -> HousePlan {
    let (cw, ch) = wharf::cells(s);
    let (w, h) = (cw as f64, ch as f64);
    // the hold: the hole in the side, the portholes, and the stair along the back, up towards the stern
    let mut g = Make::new();
    g.room(HOLD, vec![[0.0, 0.0, w, h]]);
    g.hole(OPEN_FRONT, true, h, s.w * 0.5, 21.0, 0, -1);
    for x in [64.0, 144.0, 312.0, 392.0] {
        g.hole(OPEN_WINDOW, true, h, x, 12.0, 0, -1);
    }
    // (none behind the stair)
    for x in [64.0, 260.0, 340.0, 400.0] {
        g.hole(OPEN_WINDOW, true, 0.0, x, 12.0, 0, -1);
    }
    g.stair([4.0, 1.0, 13.0, 5.0], 3, FORM_STRAIGHT);
    // over it the cabin, and the wheelhouse that looks over the foredeck
    let mut u = Make::new();
    u.room(CABIN, vec![[0.0, 0.0, 17.0, h]]);
    u.room(WHEELHOUSE, vec![[17.0, 0.0, w, h]]);
    u.wall(false, 17.5, 0.0, h);
    u.hole(OPEN_INNER, false, 17.5, 200.0, 21.0, 1, 0);
    for y in [52.0, 122.0, 198.0, 268.0] {
        u.hole(OPEN_WINDOW, false, w, y, 29.0, 1, -1);
    }
    for x in [330.0, 398.0] {
        u.hole(OPEN_WINDOW, true, h, x, 24.0, 1, -1);
        u.hole(OPEN_WINDOW, true, 0.0, x, 24.0, 1, -1);
    }
    for x in [80.0, 200.0] {
        u.hole(OPEN_WINDOW, true, h, x, 13.0, 0, -1);
        u.hole(OPEN_WINDOW, true, 0.0, x, 13.0, 0, -1);
    }
    for y in [110.0, 214.0] {
        u.hole(OPEN_WINDOW, false, 0.0, y, 13.0, 0, -1);
    }
    HousePlan { cw: cw, ch: ch, floors: vec![g.f, u.f] }
}

// Lockers and a bench in the hold; bunks, a table and lockers in the cabin; the console, the chart table and a stool in the wheelhouse.
pub fn furnish(plan: &HousePlan, s: &HouseSpec, seed: u32, floor: usize, room: usize, out: &mut Vec<Piece>) {
    let kind = plan.floors[floor].rooms[room].kind;
    let (w, d) = (s.w, s.d);
    let wall = crate::housewalk::OUTER_T;
    if kind == HOLD {
        piece(seed, floor, room, WARDROBE, 300.0, wall + 11.0, [38.0, 20.0, 62.0], 0, out); // between the portholes at 260 and 340
        piece(seed, floor, room, WARDROBE, wall + 11.0, 200.0, [38.0, 20.0, 62.0], 1, out); // against the wall away from the cargo
        piece(seed, floor, room, COUNTER, 96.0, d - wall - 14.0, [96.0, 26.0, 27.0], 2, out);
    } else if kind == CABIN {
        piece(seed, floor, room, BED, 56.0, d - wall - 22.0, [40.0, 80.0, 18.0], 1, out);
        piece(seed, floor, room, BED, 146.0, d - wall - 22.0, [40.0, 80.0, 18.0], 1, out);
        piece(seed, floor, room, WARDROBE, 246.0, wall + 11.0, [38.0, 20.0, 62.0], 0, out);
        piece(seed, floor, room, TABLE, 156.0, 160.0, [62.0, 34.0, 25.0], 0, out);
        piece(seed, floor, room, CHAIR, 142.0, 188.0, [15.0, 15.0, 30.0], 2, out);
        piece(seed, floor, room, CHAIR, 172.0, 132.0, [15.0, 15.0, 30.0], 0, out);
    } else if kind == WHEELHOUSE {
        piece(seed, floor, room, COUNTER, w - wall - 13.0, 160.0, [130.0, 24.0, 27.0], 3, out);
        piece(seed, floor, room, DESK, 330.0, wall + 16.0, [56.0, 30.0, 26.0], 0, out);
        piece(seed, floor, room, CHAIR, 380.0, 160.0, [15.0, 15.0, 30.0], 1, out);
        piece(seed, floor, room, WARDROBE, 296.0, 110.0, [38.0, 20.0, 62.0], 1, out); // against the cabin's wall, clear of the windows
    }
}

// The cargo that slid to the forward end of the hold when she struck: crates, some on others.
const CRATES: [[f64; 6]; 7] = [
    [384.0, 436.0, 12.0, 70.0, 0.0, 44.0],
    [392.0, 436.0, 74.0, 124.0, 0.0, 40.0],
    [392.0, 430.0, 24.0, 68.0, 44.0, 78.0],
    [330.0, 372.0, 70.0, 108.0, 0.0, 30.0],
    [388.0, 436.0, 232.0, 290.0, 0.0, 48.0],
    [334.0, 380.0, 258.0, 308.0, 0.0, 36.0],
    [398.0, 432.0, 240.0, 278.0, 48.0, 76.0],
];

// The cargo, and the wheel.
pub(crate) fn standing(s: &HouseSpec) -> Vec<Block> {
    let floor = s.base + GROUND_UP;
    let mut out: Vec<Block> = CRATES.iter().map(|c| block(s, c[0], c[1], c[2], c[3], floor + c[4], floor + c[5])).collect();
    let up = s.level(1) + GROUND_UP;
    out.push(block(s, 398.0, 410.0, 143.0, 177.0, up, up + 44.0));
    out
}

// The windows over the deck, before anything is made of the holes.
pub fn reshape(h: &mut HouseWalk) {
    if !is(h.spec.civic) || !h.rich {
        return;
    }
    let foot = h.spec.level(1);
    for c in h.cuts.iter_mut() {
        if c.floor == 1 && c.side >= 0 && !c.door {
            c.z0 = foot + UPPER.0;
            c.z1 = c.z0 + UPPER.1;
        }
    }
}

pub fn fit(h: &mut HouseWalk) {
    if !is(h.spec.civic) {
        return;
    }
    let s = h.spec;
    for b in standing(&s) {
        h.pieces.push(b);
    }
}

pub(crate) fn inside(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    if !is(s.civic) {
        return;
    }
    let floor = s.base + GROUND_UP;
    let boards = [pal.hex(0x8a6c46), pal.hex(0x6f5638), pal.hex(0x7d6a50)];
    for (k, c) in CRATES.iter().enumerate() {
        let q = block(s, c[0], c[1], c[2], c[3], floor + c[4], floor + c[5]);
        b.mat = MAT_WOOD | MAT_INDOOR;
        fr.cuboid(b, q.a0, q.a1, q.f0, q.f1, q.z0, q.z1, boards[k % 3]);
        b.mat = MAT_PLAIN | MAT_INDOOR;
        let edge = boards[k % 3].scaled(0.6);
        for z in [q.z0 + 3.0, q.z1 - 7.0] {
            fr.cuboid(b, q.a0 - 0.8, q.a1 + 0.8, q.f0 - 0.8, q.f1 + 0.8, z, z + 4.0, edge);
        }
    }
    // the ribs of her sides and the beams overhead
    b.mat = MAT_PLAIN | MAT_INDOOR;
    let rib = pal.hex(0x5a3a2a);
    let (a0, f0, f1) = (s.shift - s.w * 0.5, s.front_b - s.d, s.front_b);
    let top = s.level(1) + GROUND_UP - 6.0;
    for x in [36.0, 104.0, 180.0, 290.0, 366.0] {
        fr.cuboid(b, a0 + x - 3.0, a0 + x + 3.0, f0 + 12.0, f0 + 15.0, floor, top - 9.0, rib);
        fr.cuboid(b, a0 + x - 3.0, a0 + x + 3.0, f1 - 15.0, f1 - 12.0, floor, top - 9.0, rib);
        if x > 210.0 {
            fr.cuboid(b, a0 + x - 4.0, a0 + x + 4.0, f0 + 12.0, f1 - 12.0, top - 8.0, top - 0.6, rib);
        }
    }
    // the wheel on its post, the telegraph and the dead screens of the console
    let up = s.level(1) + GROUND_UP;
    let (wa, wf) = (a0 + 404.0, f0 + 160.0);
    fr.cuboid(b, wa - 4.0, wa + 4.0, wf - 4.0, wf + 4.0, up, up + 24.0, pal.hex(IRON));
    b.mat = MAT_WOOD | MAT_INDOOR;
    let wood = pal.hex(0x8c5a30);
    let hub = fr.at(wa - 6.0, wf, up + 27.0);
    let spoke = |k: i32, r: f64| {
        let t = (k as f64) * 0.7853981633974483;
        fr.at(wa - 6.0, wf + worldgen::water::cos64(t) * r, up + 27.0 + worldgen::water::sin64(t) * r)
    };
    for k in 0..8 {
        link(b, hub, spoke(k, 17.0), 1.4, 1.0, wood);
        link(b, spoke(k, 13.0), spoke(k + 1, 13.0), 1.8, 1.8, wood);
    }
    b.mat = MAT_PLAIN | MAT_INDOOR;
    let brass = pal.hex(0x9a7c3a);
    fr.cuboid(b, wa - 2.0, wa + 2.0, wf + 40.0, wf + 44.0, up, up + 30.0, brass);
    fr.cuboid(b, wa - 5.0, wa + 5.0, wf + 37.0, wf + 47.0, up + 30.0, up + 40.0, brass);
    let face = a0 + s.w - crate::housewalk::OUTER_T - 26.0;
    for y in [110.0, 150.0, 196.0] {
        fr.cuboid(b, face, face + 2.0, f0 + y - 14.0, f0 + y + 14.0, up + 29.0, up + 42.0, pal.hex(0x1d2a2c));
    }
}

// A plate of the hull, or of a wall, in the plane f = `at`: from a0 to a1 and z0 to z1 less the holes [a0, a1, z0, z1]. `behind`: which
// way is outwards.
fn plate(b: &mut Batch, fr: &Frame, at: f64, out: f64, a0: f64, a1: f64, z0: f64, z1: f64, holes: &[[f64; 4]], col: Color) {
    let mut cuts = vec![a0, a1];
    for h in holes {
        for e in [h[0], h[1]] {
            if e > a0 && e < a1 {
                cuts.push(e);
            }
        }
    }
    cuts.sort_by(|p, q| p.partial_cmp(q).unwrap());
    for i in 0..cuts.len() - 1 {
        let (u, v) = (cuts[i], cuts[i + 1]);
        if v - u < 0.01 {
            continue;
        }
        let mid = (u + v) * 0.5;
        let mut z = z0;
        while z < z1 - 0.01 {
            // the next hole above z in this strip
            let mut next = [z1, z1];
            for h in holes {
                if mid > h[0] && mid < h[1] && h[3] > z && h[2] < next[0] {
                    next = [h[2], h[3]];
                }
            }
            let end = next[0].max(z).min(z1);
            if end - z > 0.01 {
                quad_pts(b, fr.at(u, at, z), fr.at(v, at, z), fr.at(v, at, end), fr.at(u, at, end), fr.at(mid, at - out * 30.0, (z + end) * 0.5), col);
            }
            z = next[1].max(end);
        }
    }
}

// How high her deck is at `a` from the lot's middle, above the base: a little sheer to the bow and the stern.
fn sheer(a: f64) -> f64 {
    let floor = STOREY + GROUND_UP;
    if a > 64.0 {
        let t = (a - 64.0) / 560.0;
        floor + 46.0 * t * t
    } else if a < -384.0 {
        floor + 16.0 * (-384.0 - a) / 136.0
    } else {
        floor
    }
}

// The point of the hull's side `sg` at station k and height z above the base, `out` off the plating.
fn skin(fr: &Frame, s: &HouseSpec, sg: f64, k: usize, z: f64, out: f64) -> Vec3 {
    let t = (z - KEEL) / (sheer(TOP[k][0]) - KEEL);
    let t = t.max(0.0).min(1.0);
    let a = BOTTOM[k][0] + (TOP[k][0] - BOTTOM[k][0]) * t;
    let half = BOTTOM[k][1] + (TOP[k][1] - BOTTOM[k][1]) * t;
    fr.at(a, sg * (half + out), s.base + z)
}

// The windows of one side of the house's ground floor, as holes in the hull (a from the lot's origin, heights in the world).
fn hull_holes(s: &HouseSpec, p: &HousePlan, front: bool) -> Vec<[f64; 4]> {
    let mut out = Vec::new();
    for o in p.floors[0].openings.iter() {
        if !o.along_i || o.kind == OPEN_INNER || (o.at == 0.0) == front {
            continue;
        }
        let start = s.shift - s.w * 0.5;
        let (u, v) = (start + o.from * wharf::CELL, start + o.to * wharf::CELL);
        if o.kind == OPEN_WINDOW {
            out.push([u, v, s.base + HULL_SILL, s.base + HULL_SILL + GLASS]);
        } else {
            let mid = (u + v) * 0.5;
            out.push([mid - TORN, mid + TORN, s.base + KEEL, s.base + TORN_HIGH]);
        }
    }
    out
}

fn midships(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let p = plan(s);
    let (a0, a1) = (s.shift - s.w * 0.5, s.shift + s.w * 0.5);
    let deck = s.base + STOREY + GROUND_UP;
    for sg in [-1.0, 1.0] {
        let holes = hull_holes(s, &p, sg > 0.0);
        let at = sg * SIDE;
        b.mat = MAT_PLAIN;
        plate(b, fr, at, sg, a0, a1, s.base + KEEL, s.base + BOOT, &holes, pal.hex(RED));
        plate(b, fr, at, sg, a0, a1, s.base + BOOT, s.base + LINE, &holes, pal.hex(WHITE));
        b.mat = MAT_CONCRETE;
        plate(b, fr, at, sg, a0, a1, s.base + LINE, deck + BULWARK, &holes, pal.hex(BLACK));
        // the rubbing strake and the bulwark's rail
        b.mat = MAT_PLAIN;
        fr.cuboid(b, a0, a1, at.min(at + 4.0 * sg), at.max(at + 4.0 * sg), deck - 5.0, deck + 2.0, pal.hex(IRON));
        fr.cuboid(b, a0, a1, at - 3.0, at + 3.0, deck + BULWARK, deck + BULWARK + 3.5, pal.hex(RUST));
        if !near {
            continue;
        }
        for h in holes.iter() {
            if h[1] - h[0] < 40.0 {
                frame(b, fr, pal, sg, s.front_b - if sg > 0.0 { 0.0 } else { s.d }, [h[0], h[1], h[2], h[3]], 9.0, 9.5);
            }
        }
    }
}

// A heavy iron frame round a hole in her side, on the wall's face at `wall`: it stands out past the plain house's own white one.
fn frame(b: &mut Batch, fr: &Frame, pal: &Pal, sg: f64, wall: f64, h: [f64; 4], wide: f64, out: f64) {
    b.mat = MAT_CONCRETE;
    let col = pal.hex(0x4a3226);
    let (f0, f1) = (wall.min(wall + out * sg), wall.max(wall + out * sg));
    let [u0, u1, z0, z1] = [h[0] + 0.6, h[1] - 0.6, h[2] + 1.2, h[3] - 0.6]; // (over the white sill, whose top is 0.6 up)
    fr.cuboid(b, u0 - wide, u0, f0, f1, z0 - wide, z1 + wide, col);
    fr.cuboid(b, u1, u1 + wide, f0, f1, z0 - wide, z1 + wide, col);
    fr.cuboid(b, u0, u1, f0, f1, z1, z1 + wide, col);
    fr.cuboid(b, u0, u1, f0, f1, z0 - wide, z0, col);
}

// The bow and the stern: plates from station to station, the bulwark over them, the deck between.
fn ends(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let centre = |a: f64, z: f64| fr.at(a, 0.0, s.base + z);
    for k in 0..TOP.len() - 1 {
        if TOP[k][0] >= -384.0 && TOP[k][0] < 64.0 {
            continue;
        }
        let mid = (TOP[k][0] + TOP[k + 1][0]) * 0.5;
        let (d0, d1) = (sheer(TOP[k][0]), sheer(TOP[k + 1][0]));
        for sg in [-1.0, 1.0] {
            // (the heights at the two stations: -1 the deck, -2 the top of the bulwark)
            let bands: [(f64, f64, u32, u8); 4] = [(KEEL, BOOT, RED, MAT_PLAIN), (BOOT, LINE, WHITE, MAT_PLAIN), (LINE, -1.0, BLACK, MAT_CONCRETE), (-1.0, -2.0, BLACK, MAT_CONCRETE)];
            for (lo, hi, col, mat) in bands {
                let z = |v: f64, d: f64| if v == -1.0 { d } else if v == -2.0 { d + BULWARK } else { v };
                b.mat = mat;
                quad_pts(b, skin(fr, s, sg, k, z(lo, d0), 0.0), skin(fr, s, sg, k + 1, z(lo, d1), 0.0), skin(fr, s, sg, k + 1, z(hi, d1), 0.0), skin(fr, s, sg, k, z(hi, d0), 0.0), centre(mid, z(lo, d0)), pal.hex(col));
            }
            // the bulwark from inside, and its rail
            b.mat = MAT_PLAIN;
            let out = fr.at(mid, sg * 600.0, s.base + d0);
            quad_pts(b, skin(fr, s, sg, k, d0, -1.5), skin(fr, s, sg, k + 1, d1, -1.5), skin_top(fr, s, sg, k + 1, d1), skin_top(fr, s, sg, k, d0), out, pal.hex(RUST));
            if near {
                link(b, skin_top(fr, s, sg, k, d0), skin_top(fr, s, sg, k + 1, d1), 3.2, 3.2, pal.hex(RUST));
            }
            if near {
                link(b, skin(fr, s, sg, k, d0 - 2.0, 1.0), skin(fr, s, sg, k + 1, d1 - 2.0, 1.0), 3.5, 3.5, pal.hex(IRON));
            }
        }
        b.mat = MAT_CONCRETE;
        quad_pts(b, skin(fr, s, -1.0, k, d0, -0.5), skin(fr, s, -1.0, k + 1, d1, -0.5), skin(fr, s, 1.0, k + 1, d1, -0.5), skin(fr, s, 1.0, k, d0, -0.5), centre(mid, KEEL), pal.hex(DECK));
    }
    // the transom
    b.mat = MAT_PLAIN;
    let d = sheer(TOP[0][0]);
    for (lo, hi, col) in [(KEEL, BOOT, RED), (BOOT, LINE, WHITE), (LINE, d, BLACK)] {
        quad_pts(b, skin(fr, s, -1.0, 0, lo, 0.0), skin(fr, s, 1.0, 0, lo, 0.0), skin(fr, s, 1.0, 0, hi, 0.0), skin(fr, s, -1.0, 0, hi, 0.0), centre(-400.0, lo), pal.hex(col));
    }
    quad_pts(b, skin(fr, s, -1.0, 0, d, 0.0), skin(fr, s, 1.0, 0, d, 0.0), skin_top(fr, s, 1.0, 0, d), skin_top(fr, s, -1.0, 0, d), centre(-400.0, d), pal.hex(BLACK));
    if near {
        quad_pts(b, skin(fr, s, -1.0, 0, d, -1.5), skin(fr, s, 1.0, 0, d, -1.5), skin_top(fr, s, 1.0, 0, d), skin_top(fr, s, -1.0, 0, d), centre(-700.0, d), pal.hex(RUST));
    }
}

// The top of the bulwark over station k, whose deck is `d` above the base: straight up from the deck's edge.
fn skin_top(fr: &Frame, s: &HouseSpec, sg: f64, k: usize, d: f64) -> Vec3 {
    let p = skin(fr, s, sg, k, d, 0.0);
    Vec3::new(p.x, p.y + (BULWARK * 0.01) as f32, p.z)
}

// Rust that has run down her plates, and her name on both bows.
fn wear(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let seed = mix(s.lcx.floor() as i32 as u32, s.lcy.floor() as i32 as u32);
    b.mat = MAT_CONCRETE;
    let p = plan(s);
    for sg in [-1.0, 1.0] {
        let holes = hull_holes(s, &p, sg > 0.0);
        let mut there: Vec<[f64; 3]> = Vec::new(); // the streaks so far: middle, half width, how far out
        for k in 0..28u32 {
            let roll = mix(seed, k * 2 + (sg > 0.0) as u32);
            // (on the flat sides only: the bows curve)
            let at = -380.0 + ((roll % 1000) as f64) * 0.56;
            if holes.iter().any(|h| at > h[0] - 6.0 && at < h[1] + 6.0) {
                continue;
            }
            let top = s.base + STOREY + GROUND_UP - 6.0 - ((roll >> 10) % 8) as f64;
            let long = 24.0 + ((roll >> 13) % 90) as f64;
            let wide = 1.0 + ((roll >> 20) % 3) as f64;
            let col = pal.hex(if roll & 1 == 0 { 0x5c3420 } else { 0x44291c });
            let f = sg * (SIDE + 0.7 + (k % 4) as f64 * 0.5);
            // (never two of them over each other in one plane)
            if there.iter().any(|t| t[2] == f && (t[0] - at).abs() < t[1] + wide) {
                continue;
            }
            there.push([at, wide, f]);
            tri_pts(b, fr.at(at - wide, f, top), fr.at(at + wide, f, top), fr.at(at, f, top - long), fr.at(at, f - sg * 20.0, top), col);
        }
    }
    // НАДЕЖДА, on the plates before the house
    let name: [u8; 7] = [16, 3, 7, 8, 9, 7, 3];
    b.mat = MAT_PLAIN;
    for sg in [-1.0, 1.0] {
        let z = 74.0;
        let (p, q) = (skin(fr, s, sg, 6, z, 1.6), skin(fr, s, sg, 7, z, 1.6));
        let origin = (p + q) * 0.5;
        // (seen from the quay's side her bow is to the left, from the other to the right)
        let right = if sg > 0.0 { (p - q).normalized() } else { (q - p).normalized() };
        let up = Vec3::new(0.0, 1.0, 0.0);
        let out = fr.at(300.0, sg * 900.0, s.base + z) - origin;
        let normal = right.cross(up);
        let normal = if normal.dot(out) < 0.0 { normal * -1.0 } else { normal };
        crate::cyrillic::add_text(b, origin, right, up, normal, &name, 1.8, 0.34, 0.022, pal.hex(0xd8d4c6));
    }
}

// The hatches, the mast with its derrick, the winch, and what is left on the foredeck.
fn foredeck(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let at = |a: f64, f: f64, z: f64| fr.at(a, f, s.base + z);
    let iron = pal.hex(IRON);
    for k in 0..2u32 {
        let a0 = if k == 0 { 112.0 } else { 320.0 };
        let z = s.base + sheer(a0 + 65.0);
        let half = if k == 0 { 92.0 } else { 76.0 };
        b.mat = MAT_CONCRETE;
        fr.cuboid(b, a0, a0 + 130.0, -half, half, z - 14.0, z + 16.0, pal.hex(0x4f3a2e));
        // its boards, one of them gone on the second
        if !near {
            continue;
        }
        b.mat = MAT_WOOD;
        for j in 0..5 {
            let u = a0 + 6.0 + 24.0 * (j as f64);
            if k == 1 && j == 3 {
                fr.cuboid(b, u, u + 21.0, -half + 6.0, half - 6.0, z + 16.0, z + 16.8, pal.hex(0x14100e));
                continue;
            }
            fr.cuboid(b, u, u + 21.0, -half + 4.0, half - 4.0, z + 16.0, z + 21.0, pal.hex(0x6e6252));
        }
    }
    // the mast between them, its yard, and the derrick that swung over the side
    b.mat = MAT_PLAIN;
    let foot = sheer(280.0);
    prism(b, fr.x - fr.fy * 285.0, fr.y + fr.fx * 285.0, s.base + foot - 6.0, 10.0, 300.0, 8, true, pal.hex(0x8d877a));
    link(b, at(285.0, -60.0, foot + 250.0), at(285.0, 60.0, foot + 250.0), 5.5, 5.5, iron);
    link(b, at(289.0, 0.0, foot + 46.0), at(430.0, 118.0, foot + 200.0), 7.5, 5.5, pal.hex(0x8a5a2c));
    // the winch
    fr.cuboid(b, 258.0, 276.0, -34.0, 34.0, s.base + foot - 6.0, s.base + foot + 18.0, iron);
    if !near {
        return;
    }
    link(b, at(285.0, 0.0, foot + 290.0), at(430.0, 118.0, foot + 200.0), 1.2, 1.2, iron);
    link(b, at(430.0, 118.0, foot + 200.0), at(428.0, 122.0, foot + 96.0), 1.2, 1.2, iron);
    fr.cuboid(b, 424.0, 432.0, 118.0, 126.0, s.base + foot + 82.0, s.base + foot + 96.0, iron);
    for a in [618.0, -505.0] {
        link(b, at(285.0, 0.0, foot + 290.0), at(a, 0.0, sheer(a) + BULWARK), 1.0, 1.0, iron);
    }
    // the windlass and the bitts
    let bow = s.base + sheer(520.0);
    fr.cuboid(b, 512.0, 540.0, -36.0, 36.0, bow - 8.0, bow + 16.0, iron);
    for (a, f) in [(470.0, -96.0), (470.0, 96.0), (86.0, -138.0), (86.0, 138.0), (-440.0, -124.0), (-440.0, 124.0)] {
        let z = s.base + sheer(a);
        fr.cuboid(b, a - 6.0, a + 6.0, f - 6.0, f + 6.0, z - 4.0, z + 16.0, iron);
    }
    // crates that were on deck
    b.mat = MAT_WOOD;
    for (a, f, w, h) in [(92.0, -122.0, 18.0, 38.0), (462.0, -30.0, 26.0, 34.0), (262.0, 112.0, 28.0, 30.0)] {
        let z = s.base + sheer(a);
        fr.cuboid(b, a - w, a + w, f - w, f + w, z - 2.0, z + h, pal.hex(0x74603f));
    }
}

// The anchors at the bow, and a chain down into the sand.
fn anchor(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let iron = pal.hex(IRON);
    b.mat = MAT_PLAIN;
    for sg in [-1.0, 1.0] {
        let head = skin(fr, s, sg, 9, 118.0, 6.0);
        let crown = skin(fr, s, sg, 9, 66.0, 6.0);
        link(b, head, crown, 4.5, 4.5, iron);
        link(b, crown, skin(fr, s, sg, 8, 84.0, 6.0), 5.0, 2.5, iron);
        link(b, crown, skin(fr, s, sg, 10, 84.0, 6.0), 5.0, 2.5, iron);
    }
    let from = skin(fr, s, 1.0, 9, 120.0, 5.0);
    link(b, from, fr.at(650.0, 150.0, s.base - 50.0), 3.0, 3.0, iron);
}

// The roof of the house: the boat deck with its rail, the funnel, and the little mast over the wheelhouse.
fn top_hamper(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let top = s.top();
    let (a0, a1) = (s.shift - s.w * 0.5, s.shift + s.w * 0.5);
    let (f0, f1) = (s.front_b - s.d, s.front_b);
    let iron = pal.hex(IRON);
    let white = pal.hex(WHITE);
    let red = pal.hex(0x8a3324);
    b.mat = MAT_CONCRETE;
    fr.cuboid(b, a0 - 8.0, a1 + 14.0, f0 - 8.0, f1 + 8.0, top, top + 6.0, pal.hex(DECK));
    b.mat = MAT_PLAIN;
    // the funnel, with her owners' band
    let fa = a0 + 110.0;
    let (x, y) = (fr.x - fr.fy * fa, fr.y + fr.fx * fa);
    prism(b, x, y, top + 6.0, 44.0, 70.0, 12, false, red);
    prism(b, x, y, top + 76.0, 44.0, 20.0, 12, false, white);
    prism(b, x, y, top + 96.0, 44.0, 14.0, 12, false, red);
    prism(b, x, y, top + 110.0, 46.0, 28.0, 12, true, pal.hex(0x17181a));
    // a casing round its foot, and the cowls of two ventilators
    b.mat = MAT_PLASTER;
    fr.cuboid(b, fa - 70.0, fa + 76.0, -76.0, 76.0, top + 6.0, top + 36.0, white.scaled(0.9));
    b.mat = MAT_PLAIN;
    for f in [-116.0, 116.0] {
        let (vx, vy) = (fr.x - fr.fy * (fa + 40.0) + fr.fx * f, fr.y + fr.fx * (fa + 40.0) + fr.fy * f);
        prism(b, vx, vy, top + 6.0, 11.0, 44.0, 8, true, red);
        fr.cuboid(b, fa + 40.0, fa + 62.0, f - 12.0, f + 12.0, top + 42.0, top + 64.0, red);
    }
    // the mast over the wheelhouse, its lamp dead
    let ma = a1 - 60.0;
    prism(b, fr.x - fr.fy * ma, fr.y + fr.fx * ma, top + 6.0, 10.0, 130.0, 6, true, iron);
    link(b, fr.at(ma, -46.0, top + 100.0), fr.at(ma, 46.0, top + 100.0), 5.0, 5.0, iron);
    b.mat = MAT_PLASTER;
    fr.cuboid(b, a1 - 126.0, a1 - 96.0, -70.0, -30.0, top + 6.0, top + 30.0, white.scaled(0.8));
    if !near {
        return;
    }
    // a lifeboat still on its davits at the far side; the one on the quay's side is gone
    b.mat = MAT_PLAIN;
    for u in [a0 + 220.0, a0 + 320.0] {
        for sg in [-1.0, 1.0] {
            link(b, fr.at(u, sg * 120.0, top + 6.0), fr.at(u, sg * 126.0, top + 66.0), 4.0, 3.5, iron);
            link(b, fr.at(u, sg * 126.0, top + 66.0), fr.at(u, sg * 158.0, top + 74.0), 3.5, 3.0, iron);
        }
    }
    b.mat = MAT_WOOD;
    fr.cuboid(b, a0 + 210.0, a0 + 330.0, -150.0, -102.0, top + 30.0, top + 56.0, pal.hex(0x9a4a2e));
    fr.cuboid(b, a0 + 216.0, a0 + 324.0, -146.0, -106.0, top + 56.0, top + 61.0, pal.hex(0x6e6252));
    // the rail round the boat deck, a length of it gone over the side
    b.mat = MAT_PLAIN;
    let (r0, r1, g0, g1) = (a0 - 5.0, a1 + 11.0, f0 - 5.0, f1 + 5.0);
    for z in [top + 18.0, top + 32.0] {
        link(b, fr.at(r0, g0, z), fr.at(r1, g0, z), 1.2, 1.2, iron);
        link(b, fr.at(r0, g1, z), fr.at(r1 - 130.0, g1, z), 1.2, 1.2, iron);
        link(b, fr.at(r0, g0, z), fr.at(r0, g1, z), 1.2, 1.2, iron);
        link(b, fr.at(r1, g0, z), fr.at(r1, g1, z), 1.2, 1.2, iron);
    }
    for k in 0..8 {
        let u = r0 + (r1 - r0) * (k as f64) / 7.0;
        for g in [g0, g1] {
            if g == g1 && u > r1 - 130.0 {
                continue;
            }
            link(b, fr.at(u, g, top + 6.0), fr.at(u, g, top + 33.0), 1.3, 1.3, iron);
        }
    }
    link(b, fr.at(r1 - 130.0, g1, top + 32.0), fr.at(r1 - 60.0, g1 + 26.0, top - 30.0), 1.2, 1.2, iron);
}

// The doors and windows of the closed house: glass in the white walls above, dark behind the hull's portholes and its torn side.
pub(crate) fn closed(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool, _ajar: bool) {
    let p = plan(s);
    let deck = s.base + STOREY + GROUND_UP;
    for k in 0..p.floors.len() {
        for o in p.floors[k].openings.iter() {
            if o.kind == OPEN_INNER {
                continue;
            }
            let (side, start) = if o.along_i { (if o.at == 0.0 { 1 } else { 0 }, s.shift - s.w * 0.5) } else { (if o.at == 0.0 { 3 } else { 2 }, s.front_b - s.d) };
            let u = start + (o.from + o.to) * wharf::CELL * 0.5;
            let half = (o.to - o.from) * wharf::CELL * 0.5;
            if k == 0 {
                b.mat = MAT_PLAIN;
                let (z0, z1, half) = if o.kind == OPEN_WINDOW { (s.base + HULL_SILL - 2.0, s.base + HULL_SILL + GLASS + 2.0, half + 2.0) } else { (s.base + GROUND_UP, deck - 40.0, half) };
                let way = if side == 0 { 1.0 } else { -1.0 };
                let face = if side == 0 { s.front_b } else { s.front_b - s.d };
                plate(b, fr, face + 2.2 * way, way, u - half, u + half, z0, z1, &[], pal.hex(0x17191b));
            } else if o.kind == OPEN_WINDOW {
                crate::town::rich_window(b, fr, pal, s, side, u, s.level(1) + UPPER.0, half, UPPER.1, near);
            }
        }
    }
}

// The plates round the hole torn into her side: rust on the wall behind, and the ragged edges bent outwards.
fn tear(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let u = s.shift;
    let f = s.front_b;
    b.mat = MAT_CONCRETE;
    let floor = s.base + GROUND_UP;
    plate(b, fr, f + 1.6, 1.0, u - TORN - 4.0, u + TORN + 4.0, s.base - 40.0, s.base + TORN_HIGH + 4.0, &[[u - 22.0, u + 22.0, floor - 1.0, floor + 71.0]], pal.hex(0x4a2c1c));
    let seed = mix(s.lcx.floor() as i32 as u32, 977);
    let edge = SIDE + 0.6;
    for k in 0..30u32 {
        let roll = mix(seed, k);
        let t = (k % 10) as f64 / 10.0;
        let bend = 2.0 + (roll % 14) as f64;
        let reach = 6.0 + ((roll >> 8) % 11) as f64;
        let col = pal.hex(if roll & 2 == 0 { BLACK } else { RUST });
        let (p, q, tip) = if k < 10 {
            let z = s.base + 6.0 + (TORN_HIGH - 6.0) * t;
            ((u - TORN, z), (u - TORN, z + 10.0), (u - TORN + reach, z + 5.0))
        } else if k < 20 {
            let z = s.base + 6.0 + (TORN_HIGH - 6.0) * t;
            ((u + TORN, z), (u + TORN, z + 10.0), (u + TORN - reach, z + 3.0))
        } else {
            let a = u - TORN + 2.0 * TORN * t;
            ((a, s.base + TORN_HIGH), (a + 7.5, s.base + TORN_HIGH), (a + 3.0, s.base + TORN_HIGH - reach))
        };
        tri_pts(b, fr.at(p.0, edge, p.1), fr.at(q.0, edge, q.1), fr.at(tip.0, edge + bend, tip.1), fr.at(u, f - 60.0, floor), col);
    }
    // the hatch's own frame in the hole, over the plain house's
    b.mat = MAT_CONCRETE;
    let iron = pal.hex(0x4a3226);
    for (u0, u1) in [(u - 30.0, u - 20.4), (u + 20.4, u + 30.0)] {
        fr.cuboid(b, u0, u1, f + 0.5, f + 8.0, floor - 2.0, floor + 79.0, iron); // (its back is behind the rusty plate, off the wall and the step)
    }
    fr.cuboid(b, u - 20.4, u + 20.4, f + 0.5, f + 8.0, floor + 69.4, floor + 79.0, iron);
    // one great plate that was peeled back leans in the sand
    b.mat = MAT_CONCRETE;
    quad_pts(b, fr.at(u + TORN + 2.0, edge + 1.0, s.base + 40.0), fr.at(u + TORN + 2.0, edge + 1.0, s.base - 20.0), fr.at(u + TORN + 30.0, edge + 34.0, s.base - 30.0), fr.at(u + TORN + 40.0, edge + 20.0, s.base + 18.0), fr.at(u, f - 60.0, floor), pal.hex(RUST));
}

pub(crate) fn exterior(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    midships(b, fr, pal, s, near);
    ends(b, fr, pal, s, near);
    foredeck(b, fr, pal, s, near);
    top_hamper(b, fr, pal, s, near);
    tear(b, fr, pal, s);
    if near {
        anchor(b, fr, pal, s);
        wear(b, fr, pal, s);
    }
    b.mat = MAT_PLAIN;
}

// Her bow and stern beyond the house, the funnel and the masts.
pub fn collision(s: &HouseSpec, obs: &mut Vec<Obstacle>) {
    if !is(s.civic) {
        return;
    }
    let mut add = |a: f64, hu: f64, hv: f64, z0: f64, top: f64, over: bool| {
        let mut o = Obstacle::new(KIND_STAND);
        let (x, y) = to_world(s, a, 0.0);
        o.x = x;
        o.y = y;
        o.ux = -s.fy;
        o.uy = s.fx;
        o.hu = hu;
        o.hv = hv;
        o.z0 = z0;
        o.top = top;
        o.rooftop = over;
        (o.lot_x, o.lot_y) = (s.lcx, s.lcy);
        obs.push(o);
    };
    // (a box for each stretch of the outline, as wide as it is in its middle)
    for (a0, a1, half) in [(64.0, 300.0, 163.5), (300.0, 400.0, 154.0), (400.0, 480.0, 134.0), (480.0, 545.0, 103.0), (545.0, 592.0, 64.0), (592.0, 620.0, 24.0), (-420.0, -384.0, 163.5), (-464.0, -420.0, 157.0), (-500.0, -464.0, 137.0), (-520.0, -500.0, 92.0)] {
        add((a0 + a1) * 0.5, (a1 - a0) * 0.5, half, s.base - 100.0, s.base + sheer((a0 + a1) * 0.5) + BULWARK, false);
    }
    let a = s.shift - s.w * 0.5;
    add(a + 110.0, 46.0, 46.0, s.top(), s.top() + 138.0, true);
    add(285.0, 10.0, 10.0, s.base + sheer(280.0), s.base + sheer(280.0) + 294.0, true);
    add(s.shift + s.w * 0.5 - 60.0, 10.0, 46.0, s.top(), s.top() + 136.0, true);
}

pub fn room_colour(pal: &Pal, room: u8) -> Option<Color> {
    if room == HOLD {
        Some(pal.hex(0x7a5540))
    } else if room == CABIN {
        Some(pal.hex(0x8fa08a))
    } else if room == WHEELHOUSE {
        Some(pal.hex(0xc2b291))
    } else {
        None
    }
}

// The best of the port: what the crew saved and never came back for.
pub fn supplies(room: u8) -> Option<(u32, u32, &'static [ItemId])> {
    if room == HOLD {
        Some((2, 3, &[item::MEDKIT, item::MRE, item::BEANS, item::SOUP, item::AMMO_9, item::SHELLS, item::AMMO_308]))
    } else if room == CABIN {
        Some((1, 3, &[item::SOUP, item::CHOCOLATE, item::BANDAGE, item::CLOTH, item::AMMO_9, item::MEDKIT]))
    } else if room == WHEELHOUSE {
        Some((1, 2, &[item::MEDKIT, item::AMMO_9, item::SHELLS, item::BATTERIES]))
    } else {
        None
    }
}
