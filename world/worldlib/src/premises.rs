// premises - the shop, the diner and the petrol station (docs/design/buildings.md): public buildings of one storey on a town's lot, each
// with a plan, furniture and a shell of its own. Their codes are worldgen's (civic.rs). worldlib's civic.rs hands them on to here, so
// that the rest of the world asks one module about every public building.
//
// Places are the plan's, in units: x along the front from the end at `a` = shift - w/2, y from the back wall to the front. Each has a
// room behind the street and what is behind it: a shop its sales floor, store room and office; a diner its dining room, kitchen and
// lavatory; the station's kiosk its sales room and store room. Shop and diner are laid out by the lot's real width (512..800) and depth
// (360..620). The kiosk is small (340..420 by 200..240) and stands at the back of its lot; before it, on the rest of the lot, are the
// canopy over its pumps and the price board. Those are placed from the kiosk's front alone (`f` forward from it), near enough to stay
// on the lot's level pad.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_ENAMEL, MAT_INDOOR, MAT_LAMP, MAT_LIT, MAT_PLASTER, MAT_WOOD};
use fang::color::Color;
use worldgen::civic::{DINER, FUEL, SHOP};
use worldgen::furnish::{Piece, BASIN, BOOKSHELF, CHAIR, COUNTER, DESK, FRIDGE, OF_SEED, PLANT, SINK, SOFA, STOVE, TABLE, TOILET, WARDROBE};
use worldgen::hash::mix;
use worldgen::houseplan::{Floor, HousePlan, Opening, Room, Wall, OPEN_BACK, OPEN_FRONT, OPEN_INNER, OPEN_WINDOW};

use crate::civic::SERVICE;
use crate::doors::{BRASS, FRONT_HALF};
use crate::gfx::Pal;
use crate::housewalk::{to_world, HouseWalk, GROUND_UP, INNER_T, OUTER_T};
use crate::obstacle::{Obstacle, KIND_BOX, KIND_STAND};
use crate::stairlooks;
use crate::town::{rich_window, Frame, HouseSpec};

// The kinds of the rooms (worldgen::houseplan's numbering is the homes'; a public building's are SERVICE and on).
pub const SALES: u8 = SERVICE + SHOP;
pub const DINING: u8 = SERVICE + DINER;
pub const STOREROOM: u8 = SERVICE + 30;
pub const OFFICE: u8 = SERVICE + 31;
pub const KITCHEN: u8 = SERVICE + 32;
pub const LAVATORY: u8 = SERVICE + 33;
pub const KIOSK: u8 = SERVICE + FUEL;
pub const BACKROOM: u8 = SERVICE + 34;

// The station's forecourt. `f` is forward from the kiosk's front, heights are above the base.
pub const CANOPY_BACK: f64 = 50.0; // the canopy reaches from here to CANOPY_FRONT, over the island in its middle
pub const CANOPY_FRONT: f64 = 290.0;
pub const CANOPY_UNDER: f64 = 140.0; // the lowest of it: a walker and a car go under
pub const CANOPY_TOP: f64 = 160.0;
pub const ISLAND_F: f64 = 170.0;
pub const ISLAND_HALF: (f64, f64) = (110.0, 16.0); // along the front and across
pub const POST_A: f64 = 88.0; // the posts and the pumps, both on the island, as far to either side of the middle
pub const PUMP_A: f64 = 36.0;
pub const BOARD_F: f64 = 315.0; // the price board, beside the canopy by the street

const CW: i32 = 24; // the plan's cells, stretched over the lot
const CH: i32 = 16;
const WINDOW: (f64, f64) = (44.0, 82.0); // the sill and the top of an ordinary window above the base
const AWNING_HALF: f64 = 52.0;

pub fn is(civic: u8) -> bool {
    civic == SHOP || civic == DINER || civic == FUEL
}

pub fn spec(mut s: HouseSpec) -> HouseSpec {
    if s.civic == FUEL {
        // the kiosk keeps the footprint's back edge, and by the lot's size is a little wider and deeper
        let back = s.front_b - s.d;
        s.w = 340.0 + ((s.w - 520.0) / 280.0).max(0.0).min(1.0) * 80.0;
        s.d = 200.0 + ((s.d - 480.0) / 140.0).max(0.0).min(1.0) * 40.0;
        s.front_b = back + s.d;
    }
    s.storeys = 1;
    s.pitched = false;
    s.ridge_lat = false;
    s
}

pub fn wall_colour(pal: &Pal, s: &HouseSpec) -> Color {
    let tones: [u32; 4] = if s.civic == SHOP {
        [0xded3b4, 0xc3d1cc, 0xd9c08e, 0xcfd2d6]
    } else if s.civic == DINER {
        [0xdcb08a, 0xbfcda9, 0xd8c79c, 0xcc9f8c]
    } else {
        [0xd9d6c8, 0xc9d2d8, 0xd8cfae, 0xc7d0c0]
    };
    if pal.rich {
        return pal.hex(tones[s.wi & 3]).mix(pal.hex(0x9c978c), 0.42); // (long unpainted: greyer, no darker)
    }
    pal.hex(tones[s.wi & 3])
}

// The colour of the fascia, the awning and the sign's board.
fn paint(civic: u8) -> u32 {
    if civic == SHOP {
        0x2f6b46
    } else if civic == DINER {
        0xa03c2c
    } else {
        0x2d5d8c
    }
}

// The foot of the band over the windows that carries the sign, above the base.
pub(crate) fn fascia(civic: u8) -> f64 {
    if civic == SHOP {
        114.0
    } else if civic == DINER {
        108.0
    } else {
        105.0
    }
}

// The sill and the top of a window above the base: those to the street are a shop's.
fn window(civic: u8, street: bool) -> (f64, f64) {
    if !street {
        WINDOW
    } else if civic == SHOP {
        (40.0, 108.0)
    } else if civic == DINER {
        (44.0, 102.0)
    } else {
        (40.0, 100.0)
    }
}

// The wall in front of the back rooms, as far from the back of the house, and the wall between the two of them, from x = 0.
fn layout(s: &HouseSpec) -> (f64, f64) {
    if s.civic == SHOP {
        ((s.d * 0.32).max(112.0).min(176.0), s.w * 0.62)
    } else if s.civic == FUEL {
        ((s.d * 0.37).max(74.0).min(90.0), s.w)
    } else {
        ((s.d * 0.34).max(118.0).min(180.0), s.w - (s.w * 0.3).max(176.0))
    }
}

// An opening of the wall along the front (`along`) or along an end, at `at` cells, round `mid` and `half` to each side, both in units.
fn opening(f: &mut Floor, s: &HouseSpec, kind: u8, along: bool, at: f64, mid: f64, half: f64, a: i32, b: i32) {
    let cell = if along { (CW as f64) / s.w } else { (CH as f64) / s.d };
    f.openings.push(Opening { kind: kind, along_i: along, at: at, from: (mid - half) * cell, to: (mid + half) * cell, a: a, b: b });
}

// The kiosk: the sales room on the street with a wide window at each side of its door, the store room behind it with the back door.
fn plan_kiosk(s: &HouseSpec) -> HousePlan {
    let (back, _split) = layout(s);
    let (cw, ch) = (CW as f64, CH as f64);
    let j = back * ch / s.d;
    let mut f = Floor { rooms: Vec::new(), walls: Vec::new(), openings: Vec::new(), stairs: Vec::new() };
    f.rooms.push(Room { kind: KIOSK, rects: vec![[0.0, j - 0.5, cw, ch]] });
    f.rooms.push(Room { kind: BACKROOM, rects: vec![[0.0, 0.0, cw, j - 0.5]] });
    f.walls.push(Wall { along_i: true, outer: false, at: j, from: 0.0, to: cw });
    let mid = s.w * 0.5;
    opening(&mut f, s, OPEN_FRONT, true, ch, mid, 21.0, 0, -1);
    opening(&mut f, s, OPEN_BACK, true, 0.0, s.w * 0.27, 21.0, 1, -1);
    opening(&mut f, s, OPEN_INNER, true, j, s.w * 0.76, 21.0, 1, 0);
    let (near, far) = (24.0, mid - 44.0);
    for u in [(near + far) * 0.5, s.w - (near + far) * 0.5] {
        opening(&mut f, s, OPEN_WINDOW, true, ch, u, (far - near) * 0.5, 0, -1);
    }
    HousePlan { cw: CW, ch: CH, floors: vec![f] }
}

pub fn plan(s: &HouseSpec) -> HousePlan {
    if s.civic == FUEL {
        return plan_kiosk(s);
    }
    let (back, split) = layout(s);
    let shop = s.civic == SHOP;
    let (cw, ch) = (CW as f64, CH as f64);
    let (i, j) = (split * cw / s.w, back * ch / s.d);
    let mut f = Floor { rooms: Vec::new(), walls: Vec::new(), openings: Vec::new(), stairs: Vec::new() };
    // the walls stand half a cell beyond the rectangles' edges
    f.rooms.push(Room { kind: if shop { SALES } else { DINING }, rects: vec![[0.0, j - 0.5, cw, ch]] });
    f.rooms.push(Room { kind: if shop { STOREROOM } else { KITCHEN }, rects: vec![[0.0, 0.0, i - 0.5, j - 0.5]] });
    f.rooms.push(Room { kind: if shop { OFFICE } else { LAVATORY }, rects: vec![[i - 0.5, 0.0, cw, j - 0.5]] });
    f.walls.push(Wall { along_i: true, outer: false, at: j, from: 0.0, to: cw });
    f.walls.push(Wall { along_i: false, outer: false, at: i, from: 0.0, to: j });
    let (mid, left, right) = (s.w * 0.5, split * 0.5, (split + s.w) * 0.5);
    opening(&mut f, s, OPEN_FRONT, true, ch, mid, 21.0, 0, -1);
    opening(&mut f, s, OPEN_BACK, true, 0.0, left, 21.0, 1, -1);
    opening(&mut f, s, OPEN_INNER, true, j, left, 21.0, 1, 0);
    opening(&mut f, s, OPEN_INNER, true, j, right, 21.0, 2, 0);
    // the windows to the street, from near a corner to beside the door
    let (near, far) = (32.0, mid - 60.0);
    for u in [(near + far) * 0.5, s.w - (near + far) * 0.5] {
        opening(&mut f, s, OPEN_WINDOW, true, ch, u, (far - near) * 0.5, 0, -1);
    }
    if shop {
        opening(&mut f, s, OPEN_WINDOW, false, cw, back * 0.5, 28.0, 2, -1);
    } else {
        for side in [0.0, cw] {
            opening(&mut f, s, OPEN_WINDOW, false, side, (back + s.d) * 0.5, 30.0, 0, -1);
        }
        opening(&mut f, s, OPEN_WINDOW, false, 0.0, back * 0.55, 24.0, 1, -1);
        opening(&mut f, s, OPEN_WINDOW, true, 0.0, split + 56.0, 18.0, 2, -1);
    }
    HousePlan { cw: CW, ch: CH, floors: vec![f] }
}

// The windows' heights in the open house (housewalk.rs, add_cuts, gives every house's the same).
pub fn reshape(h: &mut HouseWalk) {
    if !is(h.spec.civic) {
        return;
    }
    for n in 0..h.cuts.len() {
        if !h.cuts[n].door {
            let (sill, top) = window(h.spec.civic, h.cuts[n].side == 1);
            h.cuts[n].z0 = h.spec.base + sill;
            h.cuts[n].z1 = h.spec.base + top;
        }
    }
}

// The pieces of one room as they are added: by their width and depth as they face (`turn`, furnish::front_of).
struct Put<'a> {
    out: &'a mut Vec<Piece>,
    room: usize,
    seed: u32,
}

impl Put<'_> {
    fn add(&mut self, kind: u8, x: f64, y: f64, wide: f64, deep: f64, high: f64, turn: u8) {
        let (hx, hy) = if turn % 2 == 0 { (wide * 0.5, deep * 0.5) } else { (deep * 0.5, wide * 0.5) };
        let tint = mix(self.seed, self.out.len() as u32);
        self.out.push(Piece { kind: kind, floor: 0, room: self.room, x: x, y: y, hx: hx, hy: hy, base: 0.0, height: high, turn: turn, blocks: true, house: self.seed, tint: tint, state: OF_SEED });
    }

    // Shelves along an end wall or a gondola's side, from y0 to y1, their backs at x - 6.
    fn shelves(&mut self, x: f64, y0: f64, y1: f64, high: f64, turn: u8) {
        let long = if y1 - y0 >= 46.0 { 46.0 } else { 30.0 };
        let n = ((y1 - y0 + 1.0) / (long + 1.0)).floor().max(0.0) as i32;
        let start = (y0 + y1 - (n as f64) * (long + 1.0) + 1.0) * 0.5;
        for k in 0..n {
            self.add(BOOKSHELF, x, start + (k as f64) * (long + 1.0) + long * 0.5, long, 12.0, high, turn);
        }
    }
}

pub fn furnish(s: &HouseSpec, seed: u32, room: usize, out: &mut Vec<Piece>) {
    let mut p = Put { out: out, room: room, seed: seed };
    if s.civic == SHOP {
        furnish_shop(s, room, &mut p);
    } else if s.civic == DINER {
        furnish_diner(s, room, &mut p);
    } else {
        furnish_kiosk(s, room, &mut p);
    }
}

fn furnish_kiosk(s: &HouseSpec, room: usize, p: &mut Put) {
    let (back, _split) = layout(s);
    let (w, d) = (s.w, s.d);
    let face = OUTER_T + 6.5;
    if room == 0 {
        // the till across from the way in, its chair behind; shelves along both ends, and goods on a table under one window
        p.add(COUNTER, w * 0.5, back + INNER_T * 0.5 + 31.0, 80.0, 22.0, 27.0, 0);
        p.add(CHAIR, w * 0.5, back + INNER_T * 0.5 + 10.0, 15.0, 15.0, 30.0, 0);
        p.shelves(face, back + 8.0, d - 30.0, 60.0, 1);
        p.shelves(w - face, back + 8.0, d - 30.0, 60.0, 3);
        p.add(TABLE, w * 0.24, d - 38.0, 52.0, 26.0, 25.0, 0);
    } else {
        p.shelves(face, OUTER_T + 4.0, back - 7.0, 60.0, 1);
        p.shelves(w - face, OUTER_T + 4.0, back - 7.0, 60.0, 3);
        p.add(FRIDGE, w * 0.52, OUTER_T + 11.5, 22.0, 21.0, 58.0, 0);
    }
}

fn furnish_shop(s: &HouseSpec, room: usize, p: &mut Put) {
    let (back, split) = layout(s);
    let (w, d) = (s.w, s.d);
    let face = OUTER_T + 6.5; // of a shelf against an end wall
    if room == 0 {
        // shelves along both ends, and gondolas with an aisle of 60 or more between, the middle one from the door to the back
        p.shelves(face, back + 8.0, d - 20.0, 60.0, 1);
        p.shelves(w - face, back + 8.0, d - 20.0, 60.0, 3);
        let span = w * 0.5 - 40.0 - (face + 6.0); // from the wall's shelves to the middle aisle
        let n = (span / 84.0).floor().max(0.0).min(3.0) as i32;
        let aisle = (span - (n as f64) * 24.0) / (n.max(1) as f64);
        for g in 0..n {
            let x = w * 0.5 - 52.0 - (g as f64) * (24.0 + aisle);
            for side in [x, w - x] {
                p.shelves(side - 6.0, back + 68.0, d - 108.0, 44.0, 3);
                p.shelves(side + 6.0, back + 68.0, d - 108.0, 44.0, 1);
            }
        }
        // the till beside the way in, across from the door (its front to the door, as the way in), with its chair behind it; goods on a
        // table under the other window. It stands clear of the windows (the front ones reach from the corners to beside the door).
        let till = w * 0.5 + 100.0;
        p.add(COUNTER, till, d - 60.0, 68.0, 26.0, 27.0, 0);
        p.add(CHAIR, till, d - 86.0, 15.0, 15.0, 30.0, 0);
        p.add(TABLE, w * 0.25, d - 46.0, 62.0, 34.0, 25.0, 0);
    } else if room == 1 {
        p.shelves(face, OUTER_T + 4.0, back - 7.0, 60.0, 1);
        p.shelves(split - INNER_T * 0.5 - 6.5, OUTER_T + 4.0, back - 7.0, 60.0, 3);
        p.add(FRIDGE, 44.0, OUTER_T + 11.5, 22.0, 21.0, 58.0, 0);
        if big_lot(s) {
            // a store room on a big lot: a packing table in the middle, clear of the back door and the shelves
            p.add(TABLE, split * 0.5 + 60.0, back * 0.5, 62.0, 34.0, 25.0, 0);
        }
    } else {
        let mid = (split + w) * 0.5;
        p.add(DESK, mid, OUTER_T + 11.5, 40.0, 21.0, 25.0, 0);
        p.add(CHAIR, mid, OUTER_T + 33.0, 15.0, 15.0, 30.0, 2);
        p.add(WARDROBE, split + INNER_T * 0.5 + 11.0, OUTER_T + 30.0, 38.0, 20.0, 62.0, 1);
        if big_lot(s) {
            // and a shelf along the back wall, short of the side window
            p.add(BOOKSHELF, w - 40.0, OUTER_T + 6.0, 46.0, 12.0, 60.0, 0);
        }
    }
}

// A lot of 160 000 square units or more: the back rooms and the lavatory of a shop or a diner are furnished more.
fn big_lot(s: &HouseSpec) -> bool {
    s.w * s.d >= 160000.0
}

fn furnish_diner(s: &HouseSpec, room: usize, p: &mut Put) {
    let (back, split) = layout(s);
    let (w, d) = (s.w, s.d);
    if room == 0 {
        // the counter across the way in, room to serve behind it, two stools before its left half (the way to the lavatory is past the right)
        let counter = back + INNER_T * 0.5 + 73.0;
        p.add(COUNTER, w * 0.5, counter, 120.0, 26.0, 27.0, 0);
        // tables on both sides of the middle aisle, each with a chair at either side; a set is 62 wide, with 60 or more between two
        let (x0, x1) = (27.0, w * 0.5 - 45.0); // chairs clear of the side windows
        let cols = ((x1 - x0 + 60.0) / 122.0).floor().max(1.0).min(3.0) as i32;
        let (y0, y1) = (counter + 96.0, d - 30.0); // an aisle of 60 along the counter
        let rows = (((y1 - y0 - 30.0) / 90.0).floor() as i32 + 1).max(1).min(3);
        for r in 0..rows {
            let y = if rows == 1 { ((y0 + y1) * 0.5).min(d - 35.0) } else { y0 + 15.0 + (r as f64) * (y1 - y0 - 30.0) / ((rows - 1) as f64) };
            for c in 0..cols {
                let x = if cols == 1 { (x0 + x1) * 0.5 } else { x0 + 31.0 + (c as f64) * (x1 - x0 - 62.0) / ((cols - 1) as f64) };
                for u in [x, w - x] {
                    p.add(TABLE, u, y, 30.0, 30.0, 25.0, 0);
                    p.add(CHAIR, u - 23.0, y, 15.0, 15.0, 30.0, 1);
                    p.add(CHAIR, u + 23.0, y, 15.0, 15.0, 30.0, 3);
                }
            }
        }
        // where the lot is deep enough for them (a town's are): stools, and a plant in each front corner
        if d >= 360.0 {
            for u in [-40.0, -12.0] {
                p.add(CHAIR, w * 0.5 + u, counter + 21.0, 15.0, 15.0, 25.0, 2);
            }
            for u in [OUTER_T + 12.0, w - OUTER_T - 12.0] {
                p.add(PLANT, u, d - OUTER_T - 12.0, 14.0, 14.0, 30.0, 0);
            }
        }
        if big_lot(s) {
            // a sofa bench along the back wall, beyond the counter's end and clear of the doors in it
            p.add(SOFA, w * 0.5 + 100.0, back + 21.0, 68.0, 30.0, 28.0, 0);
        }
    } else if room == 1 {
        // along the back wall on both sides of the back door, and a table by the wall of the lavatory
        let y = OUTER_T + 11.5;
        p.add(FRIDGE, OUTER_T + 13.0, y, 22.0, 21.0, 58.0, 0);
        p.add(STOVE, OUTER_T + 39.0, y, 22.0, 20.0, 30.0, 0);
        p.add(COUNTER, OUTER_T + 66.0, y, 24.0, 20.0, 30.0, 0);
        p.add(SINK, split * 0.5 + 45.0, y, 30.0, 20.0, 36.0, 0);
        p.add(COUNTER, split * 0.5 + 79.0, y, 30.0, 20.0, 30.0, 0);
        p.add(TABLE, split - INNER_T * 0.5 - 11.0, back * 0.5 + 8.0, 44.0, 20.0, 24.0, 3);
        if big_lot(s) {
            // a worktable in the kitchen, beside the way from its back door to the counter
            p.add(TABLE, split * 0.5 - 66.0, back * 0.5, 62.0, 34.0, 25.0, 0);
        }
    } else {
        p.add(TOILET, w - OUTER_T - 24.0, OUTER_T + 13.0, 17.0, 24.0, 25.0, 0);
        p.add(BASIN, w - OUTER_T - 9.5, back * 0.55, 24.0, 17.0, 28.0, 3);
        if big_lot(s) {
            // a second toilet and basin, and no mirror
            p.add(TOILET, w - OUTER_T - 58.0, OUTER_T + 13.0, 17.0, 24.0, 25.0, 0);
            p.add(BASIN, w - OUTER_T - 9.5, back * 0.8, 24.0, 17.0, 28.0, 3);
            if s.w >= 620.0 {
                // and a cabinet for the paper, on the back wall between the window and the toilets (the second toilet stands at w - 70, 9 to each side)
                p.add(COUNTER, split + 94.0, OUTER_T + 10.0, 24.0, 20.0, 30.0, 0);
            }
        }
    }
}

// What the closed house and the open one both have: the flat roof with its parapet, the band over the windows with the sign on it, and
// an awning over the door.
pub(crate) fn exterior(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    if pal.rich {
        crate::oldtrade::front(b, fr, pal, s, near);
        if s.civic == FUEL {
            forecourt(b, fr, pal, s, near);
        }
        return;
    }
    let accent = pal.hex(paint(s.civic));
    let cream = pal.hex(0xe8dfc4);
    let wall = wall_colour(pal, s);
    let a = s.shift;
    let f = s.front_b;
    let w = s.w * 0.5;
    let roof = s.top();
    b.mat = MAT_CONCRETE;
    fr.cuboid(b, a - w, a + w, f - s.d, f, roof, roof + 4.0, pal.roofs[s.ri]);
    let (out, t, high) = (5.0, 8.0, 18.0);
    for edge in [[a - w - out, a + w + out, f - t, f + out], [a - w - out, a + w + out, f - s.d - out, f - s.d + t], [a - w - out, a - w + t, f - s.d + t, f - t], [a + w - t, a + w + out, f - s.d + t, f - t]] {
        fr.cuboid(b, edge[0], edge[1], edge[2], edge[3], roof - 1.0, roof + high, wall);
        fr.cuboid(b, edge[0] - 2.0, edge[1] + 2.0, edge[2] - 2.0, edge[3] + 2.0, roof + high, roof + high + 3.0, pal.trim);
    }
    b.mat = MAT_PLAIN;
    let low = s.base + fascia(s.civic);
    fr.cuboid(b, a - w - 1.0, a + w + 1.0, f - 1.0, f + 4.0, low, low + 31.0, accent);
    // striped, over the step: the camera stops under it as under a house's porch (housewalk.rs, add_steps). The kiosk has the canopy.
    let z = s.base + GROUND_UP + 82.0;
    let stripes = if s.civic == FUEL { 0 } else { 7 };
    for k in 0..stripes {
        let u0 = a - AWNING_HALF + (k as f64) * AWNING_HALF * 2.0 / 7.0;
        let u1 = u0 + AWNING_HALF * 2.0 / 7.0;
        let col = if k % 2 == 0 { accent } else { cream };
        fr.cuboid(b, u0, u1, f - 1.0, f + 44.0, z, z + 5.0, col);
        fr.cuboid(b, u0, u1, f + 42.0, f + 44.5, z - 6.0, z, col);
    }
    if near {
        crate::civic::sign(b, fr, pal, s, paint(s.civic));
    }
    if s.civic == FUEL {
        forecourt(b, fr, pal, s, near);
    }
}

// Half the canopy's width: it stands out past the kiosk on both sides.
pub fn canopy_half(s: &HouseSpec) -> f64 {
    s.w * 0.5 + 20.0
}

// Where the price board stands, across the front: beside the canopy, clear of the paving.
pub fn board_a(s: &HouseSpec) -> f64 {
    s.shift - canopy_half(s) - 26.0
}

// The station's forecourt, the same in the near and the far variant of a chunk but for what is too small to see from there. The paving
// under it is the towns' (townprops.rs).
fn forecourt(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let (a, f, z) = (s.shift, s.front_b, s.base);
    let rich = pal.rich;
    let blue = if rich { crate::oldtrade::accent(pal, FUEL) } else { pal.hex(paint(FUEL)) };
    let cream = pal.hex(if rich { 0xaca590 } else { 0xe8dfc4 });
    let steel = pal.hex(if rich { 0xa49c8e } else { 0xc9ccc9 });
    let was = b.grain;
    // (in the richer look the paint is on rusty iron)
    let (painted, iron) = if rich { (MAT_CONCRETE, MAT_CONCRETE) } else { (MAT_ENAMEL, MAT_ENAMEL) };
    let foot = if rich { crate::roompaint::foot_byte(z - 40.0) } else { was };
    let black = pal.hex(0x25272a);
    b.mat = MAT_CONCRETE;
    // a far chunk has no paving of the towns: one slab stands for it, so that the forecourt does not turn to grass at a distance
    if !near {
        let half = canopy_half(s);
        fr.cuboid(b, a - half, a + half, f, f + BOARD_F, z - 10.0, z + 1.6, pal.hex(0x9d9a94));
    }
    fr.cuboid(b, a - ISLAND_HALF.0, a + ISLAND_HALF.0, f + ISLAND_F - ISLAND_HALF.1, f + ISLAND_F + ISLAND_HALF.1, z - 10.0, z + 5.0, pal.kerb);
    b.mat = iron;
    b.grain = foot;
    for side in [-1.0, 1.0] {
        let u = a + side * POST_A;
        fr.cuboid(b, u - 5.0, u + 5.0, f + ISLAND_F - 5.0, f + ISLAND_F + 5.0, z - 30.0, z + CANOPY_UNDER + 8.0, steel);
    }
    // two boxy pumps, a red one and a yellow one, each with a head, a dial on both faces and a hose on its outer side
    for side in [-1.0, 1.0] {
        let u = a + side * PUMP_A;
        let body = pal.hex(match (side < 0.0, rich) {
            (true, false) => 0xb83b2a,
            (false, false) => 0xd39a27,
            (true, true) => 0x945a4c,
            (false, true) => 0xa89060,
        });
        b.mat = iron;
        b.grain = foot;
        fr.cuboid(b, u - 11.0, u + 11.0, f + ISLAND_F - 8.0, f + ISLAND_F + 8.0, z + 5.0, z + 58.0, body);
        fr.cuboid(b, u - 13.0, u + 13.0, f + ISLAND_F - 10.0, f + ISLAND_F + 10.0, z + 58.0, z + 68.0, cream);
        for face in [-1.0, 1.0] {
            let v = f + ISLAND_F + face * 8.0;
            fr.cuboid(b, u - 8.0, u + 8.0, v - 0.8, v + 0.8, z + 38.0, z + 54.0, cream);
            if near {
                let w = f + ISLAND_F + face * 9.4;
                fr.cuboid(b, u - 0.8, u + 0.8, w - 0.6, w + 0.6, z + 45.0, z + 52.0, black);
                fr.cuboid(b, u - 6.0, u + 6.0, w - 0.6, w + 0.6, z + 30.0, z + 34.0, black);
            }
        }
        b.grain = was;
        if near {
            // out from the head, down, and back to the nozzle in its holder
            let (e, o) = (u + side * 11.0, u + side * 17.0);
            b.mat = MAT_PLAIN;
            fr.cuboid(b, e.min(o), e.max(o), f + ISLAND_F - 1.5, f + ISLAND_F + 1.5, z + 50.0, z + 53.0, black);
            fr.cuboid(b, o - 1.5, o + 1.5, f + ISLAND_F - 1.5, f + ISLAND_F + 1.5, z + 14.0, z + 53.0, black);
            fr.cuboid(b, e.min(o), e.max(o), f + ISLAND_F - 1.5, f + ISLAND_F + 1.5, z + 14.0, z + 17.0, black);
            fr.cuboid(b, e - 1.0, e + 3.0, f + ISLAND_F - 4.0, f + ISLAND_F + 4.0, z + 30.0, z + 38.0, steel);
        }
    }
    // the canopy: a pale ceiling, the roof on it and a blue band with a cream line round both
    let (half, back, front) = (canopy_half(s), f + CANOPY_BACK, f + CANOPY_FRONT);
    let t = 6.0;
    // (its underside takes a room's even light: by the sky's it would have the colour of the ground)
    b.mat = MAT_PLASTER | MAT_INDOOR;
    fr.cuboid(b, a - half + t, a + half - t, back + t, front - t, z + CANOPY_UNDER + 6.0, z + CANOPY_TOP - 6.0, pal.hex(0xb4b1a6));
    b.mat = MAT_CONCRETE;
    fr.cuboid(b, a - half + t, a + half - t, back + t, front - t, z + CANOPY_TOP - 6.0, z + CANOPY_TOP - 3.0, pal.roofs[s.ri]);
    b.mat = painted;
    b.grain = if rich { crate::roompaint::foot_byte(z + CANOPY_UNDER - 90.0) } else { was };
    let edges = [[a - half, a + half, front - t, front], [a - half, a + half, back, back + t], [a - half, a - half + t, back + t, front - t], [a + half - t, a + half, back + t, front - t]];
    for n in if rich { 1 } else { 0 }..4 {
        let edge = edges[n];
        fr.cuboid(b, edge[0], edge[1], edge[2], edge[3], z + CANOPY_UNDER, z + CANOPY_TOP, blue);
    }
    let lines = [[a - half - 0.8, a + half + 0.8, front, front + 0.8], [a - half - 0.8, a + half + 0.8, back - 0.8, back], [a - half - 0.8, a - half, back, front], [a + half, a + half + 0.8, back, front]];
    for n in if rich { 1 } else { 0 }..4 {
        let edge = lines[n];
        fr.cuboid(b, edge[0], edge[1], edge[2], edge[3], z + CANOPY_UNDER + 7.0, z + CANOPY_UNDER + 11.0, cream);
    }
    if rich {
        // the front of the band in pieces, one of them gone down to its beam
        let each = half / 2.0;
        let gone = (crate::roompaint::chance(s, 0, 7.0, 7510) * 4.0) as i32 % 4;
        for k in 0..4 {
            let (u, v) = (a - half + each * k as f64, a - half + each * (k + 1) as f64 - 0.8);
            if k == gone && crate::upkeep::left(pal) {
                b.mat = MAT_PLAIN;
                fr.cuboid(b, u, v + 0.8, front - 4.0, front - 2.0, z + CANOPY_UNDER + 6.0, z + CANOPY_UNDER + 9.0, pal.hex(0x4e463d));
                continue;
            }
            b.mat = painted;
            fr.cuboid(b, u, v, front - t, front, z + CANOPY_UNDER, z + CANOPY_TOP, blue.scaled(if k % 2 == 0 { 1.0 } else { 0.9 }));
            fr.cuboid(b, u, v, front, front + 0.8, z + CANOPY_UNDER + 7.0, z + CANOPY_UNDER + 11.0, cream);
        }
    }
    b.grain = was;
    if near {
        // the lamps under it, over the lanes
        b.mat = MAT_LAMP | MAT_LIT;
        for side in [-1.0, 1.0] {
            for row in [-1.0, 1.0] {
                let (u, v) = (a + side * half * 0.5, f + ISLAND_F + row * 64.0);
                fr.cuboid(b, u - 22.0, u + 22.0, v - 7.0, v + 7.0, z + CANOPY_UNDER + 4.0, z + CANOPY_UNDER + 6.0, pal.hex(0xfff3cc));
            }
        }
    }
    // the price board on its pole, the station's letters on both faces and two rows of prices under them
    let (u, v) = (board_a(s), f + BOARD_F);
    b.mat = iron;
    b.grain = foot;
    fr.cuboid(b, u - 3.0, u + 3.0, v - 3.0, v + 3.0, z - 30.0, z + 96.0, steel);
    b.mat = painted;
    fr.cuboid(b, u - 24.0, u + 24.0, v - 4.0, v + 4.0, z + 96.0, z + 142.0, blue);
    b.grain = was;
    b.mat = MAT_PLAIN;
    for row in [101.0, 110.0] {
        fr.cuboid(b, u - 17.0, u + 17.0, v - 4.8, v + 4.8, z + row, z + row + 5.0, cream);
    }
    if near {
        for dir in [-1.0, 1.0] {
            crate::civic::letters(b, fr, &crate::civic::FUEL_WORD, u, v + 4.0 * dir, z + 116.0, 3.4, dir, crate::civic::ivory(pal));
        }
    }
    b.grain = was;
}

// What of the forecourt stops: the canopy (only what is as high as it: the camera and aircraft; walkers and cars go under), the posts,
// the pumps, and the price board with its pole.
pub fn forecourt_collision(s: &HouseSpec, obs: &mut Vec<Obstacle>) {
    if s.civic != FUEL {
        return;
    }
    let mut add = |kind: u8, a: f64, f: f64, hu: f64, hv: f64, z0: f64, top: f64, over: bool| {
        let mut o = Obstacle::new(kind);
        let (x, y) = to_world(s, a, s.front_b + f);
        o.x = x;
        o.y = y;
        o.ux = -s.fy;
        o.uy = s.fx;
        o.hu = hu;
        o.hv = hv;
        o.z0 = s.base + z0;
        o.top = s.base + top;
        o.rooftop = over;
        (o.lot_x, o.lot_y) = (s.lcx, s.lcy); // (whose it is: the editor takes the canopy for its station)
        obs.push(o);
    };
    add(KIND_BOX, s.shift, (CANOPY_BACK + CANOPY_FRONT) * 0.5, canopy_half(s), (CANOPY_FRONT - CANOPY_BACK) * 0.5, CANOPY_UNDER, CANOPY_TOP, true);
    for side in [-1.0, 1.0] {
        add(KIND_STAND, s.shift + side * POST_A, ISLAND_F, 5.0, 5.0, -10.0, CANOPY_UNDER, false);
        add(KIND_STAND, s.shift + side * PUMP_A, ISLAND_F, 13.0, 10.0, -10.0, 68.0, false);
    }
    add(KIND_STAND, board_a(s), BOARD_F, 3.0, 3.0, -30.0, 96.0, false);
    add(KIND_STAND, board_a(s), BOARD_F, 24.0, 4.0, 96.0, 142.0, true);
}

// The ground a car needs to get from the street to the pumps, as a box (its middle, half its width along the front, half its depth):
// no car is parked there (parkedcars.rs).
pub fn approach(s: &HouseSpec) -> (f64, f64, f64, f64) {
    let (x, y) = to_world(s, s.shift, s.front_b + 360.0);
    (x, y, canopy_half(s) + 56.0, 360.0)
}

// From the base to the top of what is seen from afar (farhouses.rs): the station's is its canopy.
pub fn far_height(s: &HouseSpec) -> f64 {
    if s.civic == FUEL {
        CANOPY_TOP
    } else {
        crate::sites::height(s)
    }
}

// A door of a closed house whose open one has its door at `u`: the front one or the back one, with its frame and the step before it.
pub(crate) fn closed_door(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, kind: u8, u: f64, near: bool, ajar: bool) {
    let sill = s.base + GROUND_UP;
    let (f, way) = if kind == OPEN_BACK { (s.front_b - s.d, -1.0) } else { (s.front_b, 1.0) };
    let dim = ajar && kind == OPEN_FRONT;
    let hw = FRONT_HALF - 1.0;
    let top = s.base + 17.0 + s.door_h();
    b.mat = if dim { MAT_PLAIN } else { MAT_WOOD };
    fr.cuboid(b, u - hw, u + hw, f - 3.0, f + 3.0, sill + 0.5, top, if dim { pal.hex(0x252524) } else { pal.door });
    b.mat = MAT_PLAIN;
    for q in [u - hw - 6.0, u + hw] {
        fr.cuboid(b, q, q + 6.0, f - 1.0, f + 6.0 * way, sill, top + 6.0, pal.trim);
    }
    fr.cuboid(b, u - hw, u + hw, f - 1.0, f + 6.0 * way, top, top + 6.0, pal.trim);
    if near {
        if !dim {
            fr.cuboid(b, u + hw - 7.0, u + hw - 4.0, f + 2.0 * way, f + 5.0 * way, sill + 32.0, sill + 36.0, pal.hex(BRASS));
        }
        b.mat = MAT_CONCRETE;
        stairlooks::doorstep(b, fr, u - FRONT_HALF - 17.0, u + FRONT_HALF + 17.0, f, f + 30.0 * way, s.base - 12.0, sill, pal.kerb);
        stairlooks::doorstep(b, fr, u - FRONT_HALF - 17.0, u + FRONT_HALF + 17.0, f + 28.5 * way, f + 46.0 * way, s.base - 12.0, s.base + 9.0, pal.kerb);
    }
}

// The walls' doors and windows of the closed house, where the open one has its holes.
pub(crate) fn closed(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool, ajar: bool) {
    let p = plan(s);
    let holes = &p.floors[0].openings;
    for n in 0..holes.len() {
        let o = holes[n];
        if o.kind == OPEN_INNER {
            continue;
        }
        let (side, start, scale) = if o.along_i {
            (if o.at == 0.0 { 1 } else { 0 }, s.shift - s.w * 0.5, s.w / p.cw as f64)
        } else {
            (if o.at == 0.0 { 3 } else { 2 }, s.front_b - s.d, s.d / p.ch as f64)
        };
        let u = start + (o.from + o.to) * scale * 0.5;
        if o.kind == OPEN_WINDOW {
            let (low, top) = window(s.civic, side == 0);
            let hw = (o.to - o.from) * scale * 0.5;
            rich_window(b, fr, pal, s, side, u, s.base + low, hw, top - low, near);
            if near && side == 0 {
                // the bars of the open house's frame (interior.rs): one for every 42 units
                let panes = ((hw * 2.0 / 42.0 + 0.5) as i32).max(2);
                for k in 1..panes {
                    let q = u - hw + hw * 2.0 * (k as f64) / (panes as f64);
                    fr.cuboid(b, q - 1.5, q + 1.5, s.front_b - 1.0, s.front_b + 3.0, s.base + low, s.base + top, pal.trim);
                }
            }
            continue;
        }
        closed_door(b, fr, pal, s, o.kind, u, near, ajar);
    }
    b.mat = MAT_PLAIN;
}

// The paint of a room's walls, and whether its floor is tiled.
pub fn room_colour(pal: &Pal, room: u8) -> Option<Color> {
    let hex = match room {
        SALES => 0xd8e0cc,
        STOREROOM => 0xbcb8ac,
        OFFICE => 0xb6c2cc,
        KIOSK => 0xd5ddd2,
        BACKROOM => 0xb9b4a4,
        DINING => 0xe2c9a0,
        KITCHEN => 0xe8e2c8,
        LAVATORY => 0x9cc7bd,
        _ => return None,
    };
    Some(pal.hex(hex))
}

pub fn tiled(room: u8) -> bool {
    room == SALES || room == KITCHEN || room == LAVATORY || room == KIOSK
}
