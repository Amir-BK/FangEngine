// lighthouse - the light at the end of the port's mole (docs/design/landmarks.md, "The wreck and the light"), a house of wharf.rs: a
// square white tower of four storeys on battered corners, its red band faded, the door along the mole. A stair goes up one side and then
// the other to the lantern room, windows all round, with the great dead lens in the middle. Outside, a gallery with a rail at its foot,
// and over it all the old lantern, a red dome and a vane.
//
// Places are the plan's, in units: x along the front, y from the back wall to the front.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_GLASS, MAT_INDOOR, MAT_PLASTER, MAT_ROCK};
use fang::color::Color;
use survival::item::{self, ItemId};
use worldgen::civic::LIGHTHOUSE;
use worldgen::furnish::{Piece, CHAIR, COUNTER, DESK, WARDROBE};
use worldgen::houseplan::{FORM_ROUND_FLIP, FORM_STRAIGHT, HousePlan, OPEN_FRONT, OPEN_WINDOW};

use crate::civic::SERVICE;
use crate::gfx::Pal;
use crate::housewalk::{to_world, HouseWalk, GROUND_UP, OUTER_T};
use crate::obstacle::{Obstacle, KIND_BOX, KIND_STAND};
use crate::shapes::{boulder, cone, link, prism, quad_pts};
use crate::town::{Frame, HouseSpec};
use crate::wharf::{self, block, piece, Make};

// (kinds of rooms of its own: SERVICE + 80 to 84)
pub const STORE: u8 = SERVICE + 80; // oil and rope at the foot
pub const WATCHROOM: u8 = SERVICE + 81; // where the keeper sat out his nights
pub const SPARES: u8 = SERVICE + 82;
pub const LANTERN: u8 = SERVICE + 83;

const STOREY: f64 = 115.0;
const GALLERY: f64 = 34.0; // how far the gallery stands out from the walls
const RED: u32 = 0x9c4a3c;
const STONE: u32 = 0x8b877e;
const IRON: u32 = 0x35383a;

pub fn is(civic: u8) -> bool {
    civic == LIGHTHOUSE
}

pub fn spec(mut s: HouseSpec) -> HouseSpec {
    s.storeys = 4;
    s.pitched = false;
    s
}

pub fn storey(civic: u8) -> Option<f64> {
    if is(civic) { Some(STOREY) } else { None }
}

pub fn wall_colour(pal: &Pal, _s: &HouseSpec) -> Color {
    pal.hex(0xd6d2c4)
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
    let mid = s.w * 0.5;
    let mut floors = Vec::new();
    for k in 0..4 {
        let mut m = Make::new();
        m.room(STORE + k as u8, vec![[0.0, 0.0, w, h]]);
        // twice round a post in the corner at the back, and the last flight, beside the lens, straight and steep up the left wall
        if k < 2 {
            m.stair([7.0, 0.5, 14.5, 8.0], 0, FORM_ROUND_FLIP);
        } else if k == 2 {
            m.stair([1.0, 3.0, 4.0, 12.0], 0, FORM_STRAIGHT);
        }
        if k == 0 {
            m.hole(OPEN_FRONT, true, h, mid, 21.0, 0, -1);
            m.hole(OPEN_WINDOW, true, 0.0, mid, 16.0, 0, -1);
            m.hole(OPEN_WINDOW, false, w, mid, 16.0, 0, -1);
        } else if k == 1 {
            m.hole(OPEN_WINDOW, true, h, mid, 16.0, 0, -1);
            m.hole(OPEN_WINDOW, false, 0.0, mid, 16.0, 0, -1);
        } else if k == 2 {
            m.hole(OPEN_WINDOW, true, 0.0, mid, 16.0, 0, -1);
            m.hole(OPEN_WINDOW, false, w, mid, 16.0, 0, -1);
        } else {
            for u in [66.0, 174.0] {
                m.hole(OPEN_WINDOW, true, h, u, 40.0, 0, -1);
                m.hole(OPEN_WINDOW, true, 0.0, u, 40.0, 0, -1);
                m.hole(OPEN_WINDOW, false, 0.0, u, 40.0, 0, -1);
                m.hole(OPEN_WINDOW, false, w, u, 40.0, 0, -1);
            }
        }
        floors.push(m.f);
    }
    HousePlan { cw: cw, ch: ch, floors: floors }
}

pub fn furnish(plan: &HousePlan, s: &HouseSpec, seed: u32, floor: usize, room: usize, out: &mut Vec<Piece>) {
    let kind = plan.floors[floor].rooms[room].kind;
    let d = s.d;
    if kind == STORE {
        piece(seed, floor, room, WARDROBE, OUTER_T + 11.0, 52.0, [38.0, 20.0, 62.0], 1, out);
        piece(seed, floor, room, COUNTER, OUTER_T + 13.0, 176.0, [66.0, 24.0, 27.0], 1, out);
    } else if kind == WATCHROOM {
        piece(seed, floor, room, DESK, 60.0, OUTER_T + 15.0, [56.0, 28.0, 26.0], 0, out);
        piece(seed, floor, room, CHAIR, 60.0, 54.0, [15.0, 15.0, 30.0], 2, out);
        piece(seed, floor, room, WARDROBE, 84.0, d - OUTER_T - 11.0, [38.0, 20.0, 62.0], 2, out);
    } else if kind == SPARES {
        piece(seed, floor, room, COUNTER, 166.0, d - OUTER_T - 13.0, [80.0, 24.0, 27.0], 2, out);
        piece(seed, floor, room, WARDROBE, 80.0, OUTER_T + 11.0, [38.0, 20.0, 62.0], 0, out);
    } else if kind == LANTERN {
        piece(seed, floor, room, COUNTER, 130.0, d - OUTER_T - 9.0, [48.0, 16.0, 20.0], 2, out);
    }
}

// Where the lens stands on the top floor.
const LENS: [f64; 4] = [98.0, 142.0, 98.0, 142.0];

pub fn fit(h: &mut HouseWalk) {
    if !is(h.spec.civic) {
        return;
    }
    let s = h.spec;
    let top = s.level(3) + GROUND_UP;
    h.pieces.push(block(&s, LENS[0], LENS[1], LENS[2], LENS[3], top, top + 76.0));
    // the drums of oil by the wall opposite the stair
    let floor = s.base + GROUND_UP;
    h.pieces.push(block(&s, 12.0, 54.0, 82.0, 118.0, floor, floor + 40.0));
}

pub(crate) fn inside(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    if !is(s.civic) {
        return;
    }
    let floor = s.base + GROUND_UP;
    let (a0, f0) = (s.shift - s.w * 0.5, s.front_b - s.d);
    let at = |x: f64, y: f64| (fr.x - fr.fy * (a0 + x) + fr.fx * (f0 + y), fr.y + fr.fx * (a0 + x) + fr.fy * (f0 + y));
    b.mat = MAT_PLAIN | MAT_INDOOR;
    for (x, y) in [(33.0, 92.0), (33.0, 109.0)] {
        let (u, v) = at(x, y);
        prism(b, u, v, floor, 8.5, 38.0, 10, true, pal.hex(0x3d5a4a));
    }
    // the lens: a pedestal, rings of dull glass in a brass cage, nothing alight
    let top = s.level(3) + GROUND_UP;
    let (u, v) = at(120.0, 120.0);
    let brass = pal.hex(0x8a6f36);
    prism(b, u, v, top, 20.0, 22.0, 8, true, pal.hex(IRON));
    for k in 0..6 {
        let z = top + 22.0 + 8.0 * (k as f64);
        let r = 17.0 + (if k == 2 || k == 3 { 5.0 } else if k == 1 || k == 4 { 3.0 } else { 0.0 });
        b.mat = MAT_GLASS | MAT_INDOOR;
        prism(b, u, v, z, r, 6.0, 10, true, pal.glass);
        b.mat = MAT_PLAIN | MAT_INDOOR;
        prism(b, u, v, z + 6.0, r - 2.0, 2.0, 10, true, brass);
    }
    prism(b, u, v, top + 70.0, 8.0, 6.0, 8, true, brass);
}

pub(crate) fn closed(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool, ajar: bool) {
    wharf::closed_as(b, fr, pal, s, &plan(s), 44.0, 38.0, near, ajar);
}

// The corners of the tower: the outward signs of each along the front and forward.
const CORNERS: [(f64, f64); 4] = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];

pub(crate) fn exterior(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let (a0, a1) = (s.shift - s.w * 0.5, s.shift + s.w * 0.5);
    let (f0, f1) = (s.front_b - s.d, s.front_b);
    let (am, fm) = (s.shift, (f0 + f1) * 0.5);
    let top = s.top();
    let iron = pal.hex(IRON);
    let stone = pal.hex(STONE);
    let ring = |b: &mut Batch, out: f64, z0: f64, z1: f64, col: Color| {
        fr.cuboid(b, a0 - out, a1 + out, f1 - 0.5, f1 + out, z0, z1, col);
        fr.cuboid(b, a0 - out, a1 + out, f0 - out, f0 + 0.5, z0, z1, col);
        fr.cuboid(b, a0 - out, a0 + 0.5, f0 + 0.5, f1 - 0.5, z0, z1, col);
        fr.cuboid(b, a1 - 0.5, a1 + out, f0 + 0.5, f1 - 0.5, z0, z1, col);
    };
    // the red band between the windows, and a course of stone under it
    b.mat = MAT_PLASTER;
    ring(b, 1.5, s.level(1) + 90.0, s.level(2) + 38.0, pal.hex(RED));
    b.mat = MAT_CONCRETE;
    ring(b, 5.0, s.level(1) + 2.0, s.level(1) + 12.0, stone);
    // the battered corners, wide at the foot
    b.mat = MAT_ROCK;
    for (sa, sf) in CORNERS {
        let (ca, cf) = (am + sa * s.w * 0.5, fm + sf * s.d * 0.5);
        let (z0, z1) = (s.base - 40.0, s.level(3));
        let p = |u: f64, v: f64, z: f64| fr.at(ca + sa * u, cf + sf * v, z);
        let inside = fr.at(ca - sa * 2.0, cf - sf * 2.0, (z0 + z1) * 0.5);
        let low = [p(-10.0, -10.0, z0), p(22.0, -10.0, z0), p(22.0, 22.0, z0), p(-10.0, 22.0, z0)];
        let high = [p(-7.0, -7.0, z1), p(4.0, -7.0, z1), p(4.0, 4.0, z1), p(-7.0, 4.0, z1)];
        for i in 0..4 {
            let j = (i + 1) % 4;
            quad_pts(b, low[i], low[j], high[j], high[i], inside, pal.hex(0xbdb8aa));
        }
        quad_pts(b, high[0], high[1], high[2], high[3], inside, stone);
    }
    // the gallery under the lantern room
    let g = s.level(3) + GROUND_UP - 2.0;
    b.mat = MAT_CONCRETE;
    ring(b, GALLERY, g - 7.0, g + 1.0, stone);
    // the cornice over the walls and the roof
    ring(b, 14.0, top - 4.0, top + 8.0, stone);
    fr.cuboid(b, a0 + 0.5, a1 - 0.5, f0 + 0.5, f1 - 0.5, top, top + 8.0, stone);
    // the lantern, its lamp long dead: a drum, panes between mullions, the dome, a ball and a vane
    let (x, y) = (fr.x - fr.fy * am + fr.fx * fm, fr.y + fr.fx * am + fr.fy * fm);
    b.mat = MAT_PLAIN;
    prism(b, x, y, top + 8.0, 78.0, 18.0, 8, true, iron);
    b.mat = MAT_GLASS;
    prism(b, x, y, top + 26.0, 64.0, 66.0, 8, false, pal.glass);
    b.mat = MAT_PLAIN;
    prism(b, x, y, top + 92.0, 76.0, 9.0, 8, true, iron);
    cone(b, x, y, top + 101.0, 78.0, 62.0, 8, pal.hex(0x8a3324));
    boulder(b, x, y, top + 166.0, 13.0, 13.0, 13.0, 3, pal.hex(0x5c3420));
    link(b, fr.at(am, fm, top + 170.0), fr.at(am, fm, top + 220.0), 3.0, 1.5, iron);
    link(b, fr.at(am - 26.0, fm, top + 206.0), fr.at(am + 30.0, fm, top + 206.0), 2.0, 2.0, iron);
    quad_pts(b, fr.at(am - 30.0, fm, top + 198.0), fr.at(am - 12.0, fm, top + 206.0), fr.at(am - 30.0, fm, top + 214.0), fr.at(am - 36.0, fm, top + 206.0), fr.at(am, fm + 20.0, top + 206.0), iron);
    for k in 0..8 {
        let t = (k as f64) * 0.7853981633974483;
        let (u, v) = (worldgen::water::cos64(t) * 64.5, worldgen::water::sin64(t) * 64.5);
        let p = crate::shapes::pt(x + u, top + 26.0, y + v);
        let q = crate::shapes::pt(x + u, top + 92.0, y + v);
        link(b, p, q, 3.0, 3.0, iron);
    }
    if !near {
        return;
    }
    // the gallery's rail and the brackets that carry it
    b.mat = MAT_PLAIN;
    let (r0, r1, q0, q1) = (a0 - GALLERY + 3.0, a1 + GALLERY - 3.0, f0 - GALLERY + 3.0, f1 + GALLERY - 3.0);
    for z in [g + 17.0, g + 32.0] {
        link(b, fr.at(r0, q0, z), fr.at(r1, q0, z), 1.4, 1.4, iron);
        link(b, fr.at(r1, q0, z), fr.at(r1, q1, z), 1.4, 1.4, iron);
        link(b, fr.at(r1, q1, z), fr.at(r0, q1, z), 1.4, 1.4, iron);
        link(b, fr.at(r0, q1, z), fr.at(r0, q0, z), 1.4, 1.4, iron);
    }
    for k in 0..6 {
        let t = (k as f64) / 6.0;
        for (u, v) in [(r0 + (r1 - r0) * t, q0), (r1, q0 + (q1 - q0) * t), (r1 - (r1 - r0) * t, q1), (r0, q1 - (q1 - q0) * t)] {
            link(b, fr.at(u, v, g), fr.at(u, v, g + 33.0), 1.5, 1.5, iron);
        }
    }
    for u in [a0 + 36.0, am, a1 - 36.0] {
        link(b, fr.at(u, f1 + 1.0, g - 36.0), fr.at(u, f1 + GALLERY - 4.0, g - 7.0), 3.0, 3.0, stone);
        link(b, fr.at(u, f0 - 1.0, g - 36.0), fr.at(u, f0 - GALLERY + 4.0, g - 7.0), 3.0, 3.0, stone);
    }
    for v in [f0 + 36.0, fm, f1 - 36.0] {
        link(b, fr.at(a1 + 1.0, v, g - 36.0), fr.at(a1 + GALLERY - 4.0, v, g - 7.0), 3.0, 3.0, stone);
        link(b, fr.at(a0 - 1.0, v, g - 36.0), fr.at(a0 - GALLERY + 4.0, v, g - 7.0), 3.0, 3.0, stone);
    }
    // damp has crept down from the gallery
    b.mat = MAT_PLASTER;
    let grime = pal.hex(0xb9b4a6);
    for (k, u) in [(0, a0 + 30.0), (1, a0 + 82.0), (2, a1 - 58.0)] {
        let long = 22.0 + 10.0 * (k as f64);
        crate::shapes::tri_pts(b, fr.at(u - 4.0, f1 + 0.8, g - 8.0), fr.at(u + 4.0, f1 + 0.8, g - 8.0), fr.at(u, f1 + 0.8, g - 8.0 - long), fr.at(u, f1 - 20.0, g), grime);
    }
}

// The corners, the gallery over everybody's heads and the lantern, which aeroplanes meet.
pub fn collision(s: &HouseSpec, obs: &mut Vec<Obstacle>) {
    if !is(s.civic) {
        return;
    }
    let mut add = |kind: u8, a: f64, f: f64, half: (f64, f64), z0: f64, top: f64, over: bool| {
        let mut o = Obstacle::new(kind);
        let (x, y) = to_world(s, a, f);
        o.x = x;
        o.y = y;
        o.ux = -s.fy;
        o.uy = s.fx;
        o.hu = half.0;
        o.hv = half.1;
        o.z0 = z0;
        o.top = top;
        o.rooftop = over;
        (o.lot_x, o.lot_y) = (s.lcx, s.lcy);
        obs.push(o);
    };
    let fm = s.front_b - s.d * 0.5;
    for (sa, sf) in CORNERS {
        add(KIND_STAND, s.shift + sa * (s.w * 0.5 + 8.0), fm + sf * (s.d * 0.5 + 8.0), (12.0, 12.0), s.base - 40.0, s.level(2), false);
    }
    let g = s.level(3) + GROUND_UP - 2.0;
    // the gallery goes round the lantern room: a side at a time, or it would put out who stands in there
    let (half, out) = ((GALLERY - 4.0) * 0.5, s.w * 0.5 + 4.0 + (GALLERY - 4.0) * 0.5);
    let long = s.w * 0.5 + GALLERY;
    for side in [-1.0, 1.0] {
        add(KIND_BOX, s.shift + side * out, fm, (half, long), g - 7.0, g + 33.0, true);
        add(KIND_BOX, s.shift, fm + side * out, (long, half), g - 7.0, g + 33.0, true);
    }
    add(KIND_BOX, s.shift, fm, (78.0, 78.0), s.top(), s.top() + 165.0, true);
}

pub fn room_colour(pal: &Pal, room: u8) -> Option<Color> {
    if room >= STORE && room <= LANTERN {
        Some(pal.hex(if room == LANTERN { 0xbfc4bb } else { 0xc9c2ae }))
    } else {
        None
    }
}

pub fn supplies(room: u8) -> Option<(u32, u32, &'static [ItemId])> {
    if room == STORE {
        Some((1, 2, &[item::TAPE, item::TWINE, item::BATTERIES, item::SCRAP, item::FIRE_BOTTLE]))
    } else if room == WATCHROOM {
        Some((1, 2, &[item::WATER, item::CRACKERS, item::BANDAGE, item::BATTERIES, item::AMMO_9]))
    } else if room == SPARES || room == LANTERN {
        Some((1, 1, &[item::SCRAP, item::CLOTH, item::BATTERIES, item::NAILS]))
    } else {
        None
    }
}
