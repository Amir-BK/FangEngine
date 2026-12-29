// civicrooms - what each room of the police station, the school, the fire station, the power stations, the barracks, the prison, the
// laboratory and the lookout is for, and what stands in it: dormitories and cells, a counter, classrooms, engine bays, a control room.
// civic.rs has their plan (a stair hall and four rooms on a storey) and hands their furnishing on to here. What no piece of furniture can be
// (cell bars, a blackboard, a panel of dials, an arms rack) is built in, as lodge.rs has its fireplace.
//
// A room is laid out in its own frame, so that the two wings and the front and back of a building mirror one another: u runs from the end
// wall (with its one window) to the corridor wall (with the door), v from the windowless partition to the long wall with the three windows.
// `put` leaves out what would stand in a doorway, before a window or in another thing, so a layout counts on the room's real size.
// Everything but the colours goes by the building's place, not by the seed: the built-in things are made again from the building alone.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_INDOOR, MAT_PLASTER, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin};
use worldgen::civic::{FIRE, POLICE, POWER, SCHOOL};
use worldgen::furnish::{
    blocks, floor_geo, FloorGeo, Piece, Rect, rect, ARMCHAIR, BASIN, BED, BOOKSHELF, CHAIR, COAT_STAND, COFFEE_TABLE, COUNTER, DESK,
    DRESSER, FRIDGE, NIGHTSTAND, OF_SEED, OUTER_T, PLANT, RUG, SINK, SOFA, STOVE, TABLE, TABLE_LAMP, TOILET, TV, WARDROBE,
};
use worldgen::hash::mix;
use worldgen::houseplan::HousePlan;
use worldgen::outposts::{BASE, LAB, NUCLEAR, PRISON, WATCH};

use crate::gfx::Pal;
use crate::housewalk::{Block, HouseWalk, GROUND_UP};
use crate::roomuse;
use crate::shapes::{quad_pts, tri_pts};
use crate::spots::BuiltIn;
use crate::town::{Frame, HouseSpec};

// What a room is for.
const DORM: u8 = 0;
const MESS: u8 = 1;
const ARMOURY: u8 = 2; // the company's office and its arms store
const CELLS: u8 = 3;
const GUARDS: u8 = 4;
const DUTY: u8 = 5; // the police counter
const DETECTIVES: u8 = 6;
const EVIDENCE: u8 = 7;
const CHIEF: u8 = 8;
const NIGHT: u8 = 9;
const LOCKERS: u8 = 10;
const BRIEFING: u8 = 11;
const CLASS: u8 = 12;
const STAFF: u8 = 13;
const LIBRARY: u8 = 14;
const ENGINE: u8 = 15;
const WORKSHOP: u8 = 16;
const LOUNGE: u8 = 17;
const OFFICE: u8 = 18;
const CONTROL: u8 = 19;
const SWITCH: u8 = 20;
const BENCHES: u8 = 21; // a laboratory's
const STORE: u8 = 22; // a laboratory's specimens
const PARTS: u8 = 23; // a power station's spares

// Which way a thing faces in a room's frame.
const TO_WINDOWS: u8 = 0; // +v
const TO_DOOR: u8 = 1; // +u
const TO_PARTITION: u8 = 2; // -v
const TO_END: u8 = 3; // -u

const DOOR_CLEAR: f64 = 28.0; // nothing this near a doorway
const TALL: f64 = 27.0; // nothing higher than this before a window
const FRAME: f64 = 6.0; // a window's frame and sill, beside the hole
const BEFORE: f64 = 20.0; // how far into the room "before a window" reaches

const IRON: u32 = 0x3b4044;
const WALLING: u32 = 0x8e8d86;
const TIMBER: u32 = 0x7a5838;
const DARK_WOOD: u32 = 0x4a3524;
const SLATE: u32 = 0x233b31;
const CHALK: u32 = 0xd9d8cc;
const CORK: u32 = 0xa37c52;
const PAPER: u32 = 0xe8e4d2;
const GUNMETAL: u32 = 0x202224;
const OLIVE: u32 = 0x55603e;
const OLIVE_DARK: u32 = 0x3f4830;
const PANEL: u32 = 0x66746c;
const CREAM: u32 = 0xd8cfa8;
const RED: u32 = 0xb23a30;
const YELLOW: u32 = 0xd9b23c;

// What the richer look makes of a built-in box (`look`); the box stays as it is for all else.
const AS_IS: u8 = 0;
const NOTHING: u8 = 1; // part of something drawn as one
const HALL_BOARD: u8 = 2; // the notices in the stair hall
const CORK_BOARD: u8 = 3;
const CHALK_BOARD: u8 = 4;
const CHART: u8 = 5;
const CABINET: u8 = 6; // of the switch room
const CELL_WALL: u8 = 7;
const PRINT: u8 = 8;

// A built-in thing: a box in the plan's x and y, heights above its storey's floor.
#[derive(Clone, Copy)]
struct Fit {
    floor: usize,
    r: Rect,
    z0: f64,
    z1: f64,
    colour: u32,
    wood: bool,
    solid: bool, // stops a walker
    look: u8,
    out: f64, // of a board: which way along its thin side the room is
}

struct Room {
    floor: usize,
    room: usize,
    x0: f64, // where u = v = 0, and which way they run along x and y
    y0: f64,
    dx: f64,
    dy: f64,
    w: f64, // the room's size along u and v
    d: f64,
    door: f64, // where the corridor door begins and ends along v
    door_end: f64,
    doors: Vec<Rect>, // what is kept free: in the plan's x and y
    windows: Vec<Rect>,
    stairs: Vec<Rect>,
    pieces: Vec<Piece>,
    fits: Vec<Fit>,
}

pub fn is(civic: u8) -> bool {
    civic == POLICE || civic == SCHOOL || civic == FIRE || civic == POWER || civic == PRISON || civic == BASE || civic == LAB || civic == NUCLEAR || civic == WATCH
}

// What tells two buildings of a kind apart.
fn roll(s: &HouseSpec) -> u32 {
    mix(s.lcx.floor() as i32 as u32, s.lcy.floor() as i32 as u32)
}

// What room `room` (1 to 4) of a storey is for. In every other building the two wings change places.
fn role(s: &HouseSpec, floor: usize, room: usize) -> u8 {
    let up = floor > 0;
    // rear left, front left, rear right, front right
    let roles: [u8; 4] = if s.civic == POLICE {
        if up { [CHIEF, NIGHT, LOCKERS, BRIEFING] } else { [CELLS, DUTY, EVIDENCE, DETECTIVES] }
    } else if s.civic == SCHOOL {
        if up { [LIBRARY, CLASS, CLASS, CLASS] } else { [MESS, CLASS, STAFF, CLASS] }
    } else if s.civic == FIRE {
        if up { [DORM, LOUNGE, LOCKERS, OFFICE] } else { [MESS, ENGINE, WORKSHOP, ENGINE] }
    } else if s.civic == POWER {
        if up { [OFFICE, LOCKERS, PARTS, OFFICE] } else { [WORKSHOP, CONTROL, MESS, SWITCH] }
    } else if s.civic == NUCLEAR {
        if up { [OFFICE, LOCKERS, CONTROL, OFFICE] } else { [WORKSHOP, CONTROL, MESS, SWITCH] }
    } else if s.civic == PRISON {
        if up { [CELLS, CELLS, CELLS, CELLS] } else { [CELLS, CELLS, MESS, GUARDS] }
    } else if s.civic == LAB {
        if up { [BENCHES, BENCHES, STAFF, OFFICE] } else { [BENCHES, BENCHES, STORE, OFFICE] }
    } else {
        [DORM, DORM, MESS, ARMOURY]
    };
    let mut n = room - 1;
    if roll(s) % 2 == 1 {
        n = (n + 2) % 4;
    }
    roles[n]
}

// Where arms are stored: the barracks' company office with its arms store, the police's evidence room. Grenades are found there (survive_loot.rs).
pub fn arms_room(s: &HouseSpec, floor: usize, room: usize) -> bool {
    let what = if s.civic == BASE { ARMOURY } else if s.civic == POLICE { EVIDENCE } else { return false };
    room >= 1 && room <= 4 && role(s, floor, room) == what
}

// What a room is used for, as its furniture looks (roomuse.rs).
pub(crate) fn used_for(s: &HouseSpec, floor: usize, room: usize) -> u8 {
    if s.civic == WATCH || room < 1 || room > 4 {
        return roomuse::OFFICE;
    }
    match role(s, floor, room) {
        CLASS => roomuse::CLASS,
        MESS => roomuse::MESS,
        STAFF | LIBRARY => roomuse::STAFF,
        ENGINE | WORKSHOP | PARTS | SWITCH | EVIDENCE => roomuse::PARTS,
        BENCHES | STORE => roomuse::LAB,
        _ => roomuse::OFFICE,
    }
}

// A floor that was always bare concrete: the fire engines' bays and the switch room.
pub(crate) fn concrete_floor(s: &HouseSpec, floor: usize, room: usize) -> bool {
    if s.civic == WATCH || room < 1 || room > 4 {
        return false;
    }
    let what = role(s, floor, room);
    what == ENGINE || what == SWITCH
}

// A room's frame and what is kept free in it: `a` and `b` of the plan's openings say whose they are.
fn frame(geo: &FloorGeo, floor: usize, room: usize, x0: f64, y0: f64, dx: f64, dy: f64, w: f64, d: f64) -> Room {
    let mut r = Room { floor: floor, room: room, x0: x0, y0: y0, dx: dx, dy: dy, w: w, d: d, door: d, door_end: d, doors: Vec::new(), windows: Vec::new(), stairs: Vec::new(), pieces: Vec::new(), fits: Vec::new() };
    let me = room as i32;
    for n in 0..geo.holes.len() {
        let h = geo.holes[n];
        if h.a != me && h.b != me {
            continue;
        }
        if h.door {
            let g = DOOR_CLEAR;
            r.doors.push(if h.along_x { rect(h.lo - 2.0, h.t0 - g, h.hi + 2.0, h.t1 + g) } else { rect(h.t0 - g, h.lo - 2.0, h.t1 + g, h.hi + 2.0) });
            if !h.along_x {
                let (p, q) = ((h.lo - y0) * dy, (h.hi - y0) * dy);
                r.door = p.min(q);
                r.door_end = p.max(q);
            }
        } else {
            r.windows.push(if h.along_x { rect(h.lo - FRAME, h.t0 - BEFORE, h.hi + FRAME, h.t1 + BEFORE) } else { rect(h.t0 - BEFORE, h.lo - FRAME, h.t1 + BEFORE, h.hi + FRAME) });
        }
    }
    for n in 0..geo.stairs.len() {
        let q = geo.stairs[n];
        // (one in the hall may stand right against the wall: this side of it nothing is in the way)
        let (u, v) = (((q.r.x0 + q.r.x1) * 0.5 - x0) * dx, ((q.r.y0 + q.r.y1) * 0.5 - y0) * dy);
        if u < 0.0 || u > w || v < 0.0 || v > d {
            continue;
        }
        r.stairs.push(q.r.grown(4.0));
        r.stairs.push(q.foot);
        r.stairs.push(q.head);
    }
    r
}

impl Room {
    // A box of the room's u and v in the plan's x and y.
    fn area(&self, u0: f64, u1: f64, v0: f64, v1: f64) -> Rect {
        let (xa, xb) = (self.x0 + self.dx * u0, self.x0 + self.dx * u1);
        let (ya, yb) = (self.y0 + self.dy * v0, self.y0 + self.dy * v1);
        rect(xa.min(xb), ya.min(yb), xa.max(xb), ya.max(yb))
    }

    fn kept(&self, r: &Rect) -> bool {
        self.doors.iter().any(|q| q.hits(r)) || self.stairs.iter().any(|q| q.hits(r))
    }

    // A piece with its middle at (u, v), `wide` across its front and `deep` from back to front, if there is room for it.
    fn put(&mut self, kind: u8, u: f64, v: f64, face: u8, wide: f64, deep: f64, high: f64) -> bool {
        let (hu, hv) = if face % 2 == 0 { (wide * 0.5, deep * 0.5) } else { (deep * 0.5, wide * 0.5) };
        if u - hu < 0.4 || u + hu > self.w - 0.4 || v - hv < 0.4 || v + hv > self.d - 0.4 {
            return false;
        }
        let r = self.area(u - hu, u + hu, v - hv, v + hv);
        if self.kept(&r) {
            return false;
        }
        let mut height = high;
        if height > TALL && self.windows.iter().any(|q| q.hits(&r)) {
            if kind != CHAIR {
                return false;
            }
            height = 25.0; // (a low chair is made too)
        }
        let turn = if face % 2 == 0 {
            if (face == TO_WINDOWS) == (self.dy > 0.0) { 0 } else { 2 }
        } else if (face == TO_DOOR) == (self.dx > 0.0) {
            1
        } else {
            3
        };
        let (x, y) = (self.x0 + self.dx * u, self.y0 + self.dy * v);
        let (hx, hy) = (r.x1 - x, r.y1 - y);
        let p = Piece { kind: kind, floor: self.floor, room: self.room, x: x, y: y, hx: hx, hy: hy, base: 0.0, height: height, turn: turn, blocks: blocks(kind), house: 0, tint: 0, state: OF_SEED };
        let inner = p.rect().grown(-0.2);
        for n in 0..self.pieces.len() {
            let q = self.pieces[n];
            if (q.kind == RUG) != (kind == RUG) {
                continue;
            }
            let o = q.rect();
            if !inner.hits(&o) {
                continue;
            }
            let tucked = (kind == CHAIR && (q.kind == TABLE || q.kind == DESK)) || (q.kind == CHAIR && (kind == TABLE || kind == DESK));
            if !tucked || (inner.x1.min(o.x1) - inner.x0.max(o.x0)).min(inner.y1.min(o.y1) - inner.y0.max(o.y0)) > 7.0 {
                return false;
            }
        }
        if kind != RUG && self.fits.iter().any(|f| f.solid && f.r.hits(&r)) {
            return false;
        }
        self.pieces.push(p);
        true
    }

    // A stand by a bed's head with its lamp, as in a home. The lamp stands higher than a sill, so there is neither before a window.
    fn bedside(&mut self, u: f64, v: f64, face: u8) {
        let r = self.area(u - 8.0, u + 8.0, v - 8.0, v + 8.0);
        if self.windows.iter().any(|q| q.hits(&r)) || !self.put(NIGHTSTAND, u, v, face, 16.0, 15.0, 17.0) {
            return;
        }
        let mut lamp = self.pieces[self.pieces.len() - 1];
        lamp.kind = TABLE_LAMP;
        lamp.hx = 5.0;
        lamp.hy = 5.0;
        lamp.base = 17.0;
        lamp.height = 15.0;
        lamp.blocks = false;
        self.pieces.push(lamp);
    }

    // A built-in box. One that stops a walker is left out of a doorway.
    fn fit(&mut self, u0: f64, u1: f64, v0: f64, v1: f64, z0: f64, z1: f64, colour: u32, wood: bool, solid: bool) {
        let r = self.area(u0, u1, v0, v1);
        if solid && self.kept(&r) {
            return;
        }
        self.fits.push(Fit { floor: self.floor, r: r, z0: z0, z1: z1, colour: colour, wood: wood, solid: solid, look: AS_IS, out: 0.0 });
    }

    // Says of the boxes from `from` on that the richer look draws `look` for the first of them and nothing for the rest.
    fn looks(&mut self, from: usize, look: u8, out: f64) {
        for n in from..self.fits.len() {
            self.fits[n].look = if n == from { look } else { NOTHING };
            self.fits[n].out = out;
        }
    }

    // A framed print above low furniture. Try the centre of the partition first,
    // then move outwards past blackboards, shelving and door clearances.
    fn hang(&mut self, s: &HouseSpec) {
        let what = role(s, self.floor, self.room);
        if what == CELLS || what == STORE || what == PARTS || what == EVIDENCE || what == LOCKERS {
            return;
        }
        let seed = roll(s) % 120 + self.floor as u32 * 4 + self.room as u32;
        let design = match s.civic {
            SCHOOL => 12 + seed % 6,
            POLICE | PRISON => 18 + seed % 6,
            LAB => 27 + seed % 3,
            POWER | NUCLEAR => 24 + seed % 3,
            FIRE => 30 + seed % 3,
            BASE => 33 + seed % 3,
            _ => return,
        };
        if self.w < 52.0 {
            return;
        }
        let reach = self.w * 0.5 - 26.0;
        let steps = (reach / 8.0) as usize + 1;
        for i in 0..(2 * steps + 1) {
            let offset = ((i + 1) / 2) as f64 * reach / steps as f64;
            let mid = self.w * 0.5 + if i % 2 == 0 { offset } else { -offset };
            let area = self.area(mid - 26.0, mid + 26.0, 0.0, 19.0);
            if self.kept(&area) || self.windows.iter().any(|w| w.hits(&area))
                || self.pieces.iter().any(|p| p.top() > 38.0 && p.rect().hits(&area))
                || self.fits.iter().any(|f| f.z1 > 38.0 && f.z0 < 70.0 && f.r.hits(&area)) {
                continue;
            }
            let from = self.fits.len();
            self.fit(mid - 22.0, mid + 22.0, 0.3, 1.3, 40.0, 67.0, design, true, false);
            self.looks(from, PRINT, self.dy);
            break;
        }
    }

    // ---- things that several rooms have

    // A row of lockers along the partition, from u0 while they end before u1.
    fn lockers(&mut self, u0: f64, u1: f64, most: usize) {
        let mut u = u0;
        let mut n = 0;
        while u + 28.0 <= u1 && n < most {
            self.put(WARDROBE, u + 14.0, 10.6, TO_WINDOWS, 28.0, 20.0, 61.0);
            u += 29.0;
            n += 1;
        }
    }

    // Shelves of files along the partition.
    fn shelves(&mut self, u0: f64, u1: f64, most: usize) {
        let mut u = u0;
        let mut n = 0;
        while u + 46.0 <= u1 && n < most {
            self.put(BOOKSHELF, u + 23.0, 6.6, TO_WINDOWS, 46.0, 12.0, 60.0);
            u += 47.0;
            n += 1;
        }
    }

    // A desk whose sitter looks the way `looks`, with his chair.
    fn desk(&mut self, u: f64, v: f64, looks: u8, wide: f64) -> bool {
        let deep = if wide > 40.0 { 26.0 } else { 21.0 };
        // (the desk's front is the sitter's side)
        let front = (looks + 2) % 4;
        if !self.put(DESK, u, v, front, wide, deep, if wide > 40.0 { 26.0 } else { 25.0 }) {
            return false;
        }
        let off = deep * 0.5 + 3.5;
        let (cu, cv) = if looks == TO_WINDOWS { (u, v - off) } else if looks == TO_PARTITION { (u, v + off) } else if looks == TO_DOOR { (u - off, v) } else { (u + off, v) };
        self.put(CHAIR, cu, cv, looks, 15.0, 15.0, 30.0);
        true
    }

    // A table with a chair at either end.
    fn sit(&mut self, u: f64, v: f64, wide: f64, deep: f64) {
        if self.put(TABLE, u, v, TO_PARTITION, wide, deep, 25.0) {
            let off = wide * 0.5 + 8.0;
            self.put(CHAIR, u - off, v, TO_DOOR, 15.0, 15.0, 30.0);
            self.put(CHAIR, u + off, v, TO_END, 15.0, 15.0, 30.0);
        }
    }

    // Kitchen along the partition: fridge, cupboard, stove, sink and more cupboard.
    fn kitchen(&mut self) {
        let w = self.w;
        self.put(FRIDGE, 12.0, 11.1, TO_WINDOWS, 22.0, 21.0, 58.0);
        self.put(COUNTER, 39.0, 10.6, TO_WINDOWS, 30.0, 20.0, 27.0);
        self.put(STOVE, 66.0, 10.6, TO_WINDOWS, 22.0, 20.0, 30.0);
        self.put(SINK, 93.0, 10.6, TO_WINDOWS, 30.0, 20.0, 36.0);
        self.put(COUNTER, 143.0, 10.6, TO_WINDOWS, 68.0, 20.0, 27.0);
        if w >= 232.0 {
            self.put(COUNTER, 204.0, 10.6, TO_WINDOWS, 30.0, 20.0, 27.0);
        }
    }

    // Long tables running to the windows, two chairs to a side of each.
    fn long_tables(&mut self, u0: f64, u1: f64, v0: f64) {
        let fit = ((self.d - v0 - 1.0) / 62.5).floor().min(2.0);
        if fit < 1.0 || u1 - u0 < 57.0 {
            return;
        }
        // (a table and its chairs are 56 wide; 34 are left between two of them, and a way along the end wall)
        let cols = ((u1 - u0 + 10.0) / 90.0).floor().max(1.0).min(3.0);
        let start = u0 + ((u1 - u0 - cols * 90.0 + 34.0) * 0.5).floor().max(24.0);
        for c in 0..cols as usize {
            let u = start + 28.0 + (c as f64) * 90.0;
            for j in 0..fit as usize {
                let v = v0 + 31.0 + (j as f64) * 62.5;
                self.put(TABLE, u, v, TO_DOOR, 62.0, 34.0, 25.0);
                for e in [-15.0, 15.0] {
                    self.put(CHAIR, u - 20.5, v + e, TO_DOOR, 15.0, 15.0, 30.0);
                    self.put(CHAIR, u + 20.5, v + e, TO_END, 15.0, 15.0, 30.0);
                }
            }
        }
    }

    // A board on the partition, `half` to each side of u, with a frame and what is on it.
    fn board(&mut self, u: f64, half: f64, ground: u32, marks: u32, seed: u32) {
        self.fit(u - half - 2.0, u + half + 2.0, 0.3, 1.8, 24.0, 58.0, DARK_WOOD, true, false);
        self.fit(u - half, u + half, 1.0, 2.6, 26.0, 56.0, ground, false, false);
        let from = self.fits.len() - 1;
        let mut a = u - half + 6.0;
        let mut k = 0;
        while a + 16.0 < u + half {
            let n = mix(seed, k);
            let z = 30.0 + (n % 18) as f64;
            self.fit(a, a + 7.0 + (n % 8) as f64, 2.0, 3.4, z, z + 2.0 + (n % 3) as f64 * 2.0, marks, false, false);
            a += 19.0;
            k += 1;
        }
        let look = if ground == SLATE { CHALK_BOARD } else if ground == CORK { CORK_BOARD } else { CHART };
        let out = self.dy;
        self.looks(from, look, out);
    }

    // ---- the rooms

    // Two rows of single beds, heads to the partition and under the windows, a locker between one and the next.
    fn dorm(&mut self) {
        let (w, d) = (self.w, self.d);
        let two = d >= 152.0;
        let long = if two { ((d - 40.0) * 0.5).floor().min(66.0) } else { 66.0 };
        let mut u = 1.0;
        while u + 34.0 <= w - 1.0 {
            self.put(BED, u + 17.0, long * 0.5 + 0.5, TO_WINDOWS, 34.0, long, 19.0);
            self.put(WARDROBE, u + 51.0, 10.6, TO_WINDOWS, 28.0, 20.0, 61.0);
            // (the way in from the door goes past the end of the row under the windows)
            if two && u + 34.0 <= w - 36.0 {
                self.put(BED, u + 17.0, d - long * 0.5 - 0.5, TO_PARTITION, 34.0, long, 19.0);
                self.bedside(u + 43.0, d - 8.1, TO_PARTITION);
            }
            u += 68.0;
        }
        if !two {
            // footlockers under the windows
            let mut u = 18.0;
            while u + 17.0 <= w - 36.0 {
                self.put(DRESSER, u, d - 8.1, TO_PARTITION, 34.0, 15.0, 25.0);
                u += 68.0;
            }
        }
    }

    fn mess(&mut self) {
        let (w, d) = (self.w, self.d);
        self.kitchen();
        self.long_tables(2.0, w - 32.0, 56.0);
        if d >= 250.0 {
            self.put(PLANT, 10.0, 38.0, TO_WINDOWS, 15.0, 15.0, 34.0);
        }
    }

    // The arms racks behind a counter at the end wall, the company's desk and files by the door.
    fn armoury(&mut self) {
        let (w, d) = (self.w, self.d);
        let at = 72.0;
        // the counter across, open at the windows
        let long = (d - 42.0).min(120.0);
        self.put(COUNTER, at, long * 0.5 + 0.6, TO_DOOR, long, 20.0, 27.0);
        let more = d - 42.0 - long;
        if more >= 24.0 {
            let more = more.min(120.0);
            self.put(COUNTER, at, long + more * 0.5 + 1.2, TO_DOOR, more, 20.0, 27.0);
        }
        // rifles standing in a rack
        let end = at - 14.0;
        self.fit(3.0, end, 0.6, 2.6, 10.0, 50.0, DARK_WOOD, true, false);
        self.fit(3.0, end, 0.6, 13.0, 0.0, 10.0, TIMBER, true, true);
        self.fit(3.8, end - 0.8, 2.0, 9.0, 34.0, 36.0, TIMBER, true, false);
        let mut u = 7.0;
        while u + 3.0 < end {
            self.fit(u - 0.7, u + 3.1, 4.3, 8.3, 10.6, 22.0, TIMBER, true, false);
            self.fit(u, u + 2.4, 5.0, 7.6, 22.0, 46.0, GUNMETAL, false, false);
            u += 8.0;
        }
        // ammunition boxes under the end window
        let mut v = 22.0;
        let mut k = 0;
        while k < 4 && v + 22.0 < d - 4.0 {
            self.fit(1.0, 16.0, v, v + 22.0, 0.0, 12.0, OLIVE, false, true);
            self.fit(0.3, 16.7, v - 0.7, v + 22.7, 12.0, 14.0, OLIVE_DARK, false, false);
            if k % 2 == 0 {
                self.fit(2.0, 15.0, v + 1.5, v + 20.5, 14.0, 25.0, OLIVE, false, false);
            }
            v += 26.0;
            k += 1;
        }
        self.shelves(at + 14.0, w - 2.0, 3);
        // lockers along the corridor wall, up to the door
        let mut v = 16.0;
        while v + 28.0 <= self.door - 4.0 {
            self.put(WARDROBE, w - 10.6, v + 14.0, TO_END, 28.0, 20.0, 61.0);
            v += 29.0;
        }
        let u = (at + w) * 0.5 - 6.0;
        let v = (d - 40.0).max(72.0);
        if self.desk(u, v, TO_DOOR, if d >= 150.0 { 68.0 } else { 40.0 }) {
            self.put(CHAIR, u + 30.0, v, TO_END, 15.0, 15.0, 30.0);
        }
    }

    fn wall_look(&mut self) {
        if let Some(f) = self.fits.last_mut() {
            if f.colour == WALLING {
                f.look = CELL_WALL;
            }
        }
    }

    // Cells along the partition, each barred to the walkway with its gate slid open: a bed, a toilet and a basin.
    fn cells(&mut self) {
        let (w, d) = (self.w, self.d);
        // (they stand off the end wall, whose window their fronts would cross)
        let off = 22.0;
        let n = ((w - off) / 80.0).floor().max(2.0);
        let each = (w - off) / n;
        self.fit(off - 2.0, off + 2.0, 0.3, (self.door - 6.0).min(92.0).min(d - 48.0).max(70.0) + 2.0, 0.0, 68.0, WALLING, false, true);
        self.wall_look();
        let deep = (self.door - 6.0).min(92.0).min(d - 48.0).max(70.0);
        for k in 0..n as usize {
            let (u0, u1) = (off + k as f64 * each, off + (k + 1) as f64 * each);
            if k + 1 < n as usize {
                self.fit(u1 - 2.0, u1 + 2.0, 0.3, deep + 2.0, 0.0, 68.0, WALLING, false, true);
                self.wall_look();
            }
            self.put(BED, u0 + 20.0, 33.0, TO_WINDOWS, 34.0, 64.0, 19.0);
            self.put(TOILET, u0 + 47.0, 11.1, TO_WINDOWS, 15.0, 21.0, 24.0);
            self.put(BASIN, u0 + 66.0, 7.1, TO_WINDOWS, 18.0, 13.0, 25.0);
            // the front: a run of bars, the gap, a post
            let gap = u1 - 39.0;
            let mut a = u0 + 3.0;
            while a < gap - 4.0 {
                self.fit(a, a + 1.6, deep + 0.2, deep + 1.8, 0.0, 62.0, IRON, false, false);
                a += 7.0;
            }
            self.fit(u0 + 2.0, gap, deep, deep + 2.0, 0.0, 3.0, IRON, false, true);
            self.fit(u0 + 2.0, gap, deep, deep + 2.0, 30.0, 33.0, IRON, false, false);
            self.fit(u0 + 2.0, u1 - 2.0, deep, deep + 2.0, 62.0, 66.0, IRON, false, false);
            self.fit(u1 - 4.0, u1 - 2.0, deep, deep + 2.0, 0.0, 62.0, IRON, false, true);
            // the gate, slid behind the fixed bars
            let mut a = gap - 36.0;
            while a < gap - 1.0 {
                if a > u0 + 3.0 {
                    self.fit(a, a + 1.6, deep - 3.8, deep - 2.2, 2.0, 60.0, IRON, false, false);
                }
                a += 7.0;
            }
        }
        // the walkway: where it is wide, a table bolted down; else a bench under the windows
        if d - deep >= 108.0 {
            self.sit(w * 0.4, d - 26.0, 62.0, 34.0);
        } else {
            self.fit(22.0, (w - 70.0).min(120.0), d - 13.0, d - 3.0, 13.0, 16.0, TIMBER, true, false);
            self.fit(24.0, (w - 72.0).min(118.0), d - 11.0, d - 5.0, 0.0, 13.0, IRON, false, true);
        }
    }

    // The guards' own office: their lockers, the key board, the desk that watches the door.
    fn guards(&mut self) {
        let (w, d) = (self.w, self.d);
        self.lockers(2.0, w * 0.6, 4);
        let at = w * 0.6 + 26.0;
        self.board(at.min(w - 30.0), 24.0, CORK, YELLOW, 17);
        let v = (d * 0.55).floor();
        if self.desk(w * 0.42, v, TO_DOOR, 68.0) {
            self.put(CHAIR, w * 0.42 + 26.0, v, TO_END, 15.0, 15.0, 30.0);
        }
        self.put(SOFA, w * 0.42, d - 16.0, TO_PARTITION, 68.0, 30.0, 25.0);
        self.put(BOOKSHELF, w - 6.6, (self.door - 8.0) * 0.5, TO_END, 46.0, 12.0, 60.0);
        self.put(TV, 8.0, d * 0.3, TO_DOOR, 40.0, 13.0, 36.0);
    }

    // The counter across the room, open at the windows: the public and their chairs by the door, the officers' desks behind.
    fn duty(&mut self) {
        let (w, d) = (self.w, self.d);
        let at = w - 90.0;
        let long = d - 40.0;
        let parts = (long / 120.0).ceil();
        let each = long / parts;
        for k in 0..parts as usize {
            self.put(COUNTER, at, (k as f64 + 0.5) * each + 0.6, TO_DOOR, each - 0.6, 22.0, 27.0);
        }
        self.shelves(2.0, at - 12.0, 3);
        let u = at - 56.0;
        let mut v = 66.0;
        while v + 20.0 <= d - 16.0 {
            self.desk(u, v, TO_DOOR, 40.0);
            if u - 62.0 >= 22.0 {
                self.desk(u - 62.0, v, TO_DOOR, 40.0);
            }
            v += 76.0;
        }
        // waiting chairs, backs to the corridor wall on both sides of the door
        let mut v = 4.0;
        while v + 16.0 <= self.door - 4.0 {
            self.put(CHAIR, w - 8.6, v + 8.0, TO_END, 16.0, 16.0, 31.0);
            v += 19.0;
        }
        let mut v = self.door_end + 4.0;
        while v + 16.0 <= d - 1.0 {
            self.put(CHAIR, w - 8.6, v + 8.0, TO_END, 16.0, 16.0, 31.0);
            v += 19.0;
        }
        // notices over the public's side
        self.board((at + w) * 0.5 - 2.0, 30.0, CORK, PAPER, 5);
        self.put(PLANT, at + 20.0, d - 8.1, TO_PARTITION, 14.0, 14.0, 30.0);
    }

    // Pairs of desks facing each other, the files behind.
    fn detectives(&mut self) {
        let (w, d) = (self.w, self.d);
        self.shelves(2.0, w - 34.0, 4);
        let wide = if w >= 240.0 { 68.0 } else { 40.0 };
        let deep = if w >= 240.0 { 26.0 } else { 21.0 };
        let pair = 2.0 * deep + 22.0;
        let cols = ((w - 44.0 + 34.0) / (wide + 34.0)).floor().max(1.0);
        // (the last row leaves room behind its sitters)
        let rows = ((d - 44.0) / (pair + 34.0)).floor().max(1.0).min(2.0);
        let start = 8.0 + (w - 44.0 - cols * wide - (cols - 1.0) * 34.0).max(0.0) * 0.5;
        for c in 0..cols as usize {
            let u = start + wide * 0.5 + (c as f64) * (wide + 34.0);
            for j in 0..rows as usize {
                let v = 46.0 + (j as f64) * (pair + 34.0);
                self.desk(u, v + 11.0 + deep * 0.5, TO_WINDOWS, wide);
                self.desk(u, v + 11.6 + deep * 1.5, TO_PARTITION, wide);
            }
        }
        // a board of suspects
        let from = self.fits.len();
        self.fit(w - 2.0, w - 0.4, 24.0, (self.door - 8.0).min(90.0), 26.0, 52.0, CORK, true, false);
        let mut v = 30.0;
        let mut k = 0;
        while v + 10.0 < (self.door - 8.0).min(90.0) {
            self.fit(w - 3.4, w - 1.2, v, v + 8.0, 33.0 + (k % 3) as f64 * 3.0, 43.0 + (k % 3) as f64 * 3.0, PAPER, false, false);
            v += 13.0;
            k += 1;
        }
        let out = -self.dx;
        self.looks(from, CORK_BOARD, out);
    }

    // Lockers for what was taken in, shelves back to back with boxes of it, and a table to lay it out on.
    fn evidence(&mut self) {
        let (w, d) = (self.w, self.d);
        self.lockers(2.0, w - 2.0, 5);
        self.racks(44.0, w - 96.0);
        self.put(TABLE, w - 66.0, d - 30.0, TO_PARTITION, 62.0, 34.0, 25.0);
        self.put(CHAIR, w - 66.0, d - 53.5, TO_WINDOWS, 15.0, 15.0, 30.0);
    }

    // Rows of shelves back to back, running from the partition to the windows, their middles from u0 to u1.
    fn racks(&mut self, u0: f64, u1: f64) {
        let d = self.d;
        let mut u = u0;
        while u <= u1.max(u0) {
            let mut v = 56.0;
            while v + 46.0 <= d - 36.0 {
                self.put(BOOKSHELF, u - 6.3, v + 23.0, TO_END, 46.0, 12.0, 58.0);
                self.put(BOOKSHELF, u + 6.3, v + 23.0, TO_DOOR, 46.0, 12.0, 58.0);
                v += 46.5;
            }
            u += 62.0;
        }
    }

    // The chief: a big desk with its back to the end wall, two chairs before it, files, a corner to sit in.
    fn chief(&mut self) {
        let (w, d) = (self.w, self.d);
        let v = (d * 0.5).floor();
        self.put(RUG, 80.0, v, TO_DOOR, 98.0, 70.0, 1.0);
        self.put(DESK, 70.0, v, TO_END, if d >= 200.0 { 80.0 } else if d >= 170.0 { 68.0 } else { 40.0 }, 26.0, 26.0);
        self.put(CHAIR, 48.0, v, TO_DOOR, 20.0, 20.0, 33.0);
        self.put(CHAIR, 98.0, v - 20.0, TO_END, 16.0, 16.0, 31.0);
        self.put(CHAIR, 98.0, v + 20.0, TO_END, 16.0, 16.0, 31.0);
        self.shelves(2.0, w - 34.0, 3);
        if d >= 170.0 {
            self.put(SOFA, w - 72.0, d - 16.0, TO_PARTITION, 68.0, 30.0, 25.0);
            self.put(COFFEE_TABLE, w - 72.0, d - 47.0, TO_PARTITION, 34.0, 20.0, 13.0);
        }
        self.put(WARDROBE, w - 10.6, (self.door - 4.0) * 0.5, TO_END, 46.0, 20.0, 62.0);
        self.put(PLANT, 9.0, d - 9.0, TO_DOOR, 15.0, 15.0, 30.0);
    }

    // The night shift's room: two beds, their lockers, a table to sit up at.
    fn night(&mut self) {
        let (w, d) = (self.w, self.d);
        for u in [20.0, 92.0, 164.0] {
            if u + 17.0 > w - 64.0 {
                continue;
            }
            self.put(BED, u, 34.6, TO_WINDOWS, 34.0, 68.0, 19.0);
        }
        self.bedside(46.0, 8.1, TO_WINDOWS);
        self.lockers(w - 62.0, w - 2.0, 2);
        self.sit(w * 0.4, d - 30.0, 46.0, 32.0);
        self.put(ARMCHAIR, w - 40.0, d - 15.0, TO_PARTITION, 30.0, 28.0, 25.0);
        if d >= 220.0 {
            self.put(SOFA, w * 0.4 + 90.0, d - 16.0, TO_PARTITION, 68.0, 30.0, 25.0);
            self.put(COFFEE_TABLE, w * 0.4 + 90.0, d - 47.0, TO_PARTITION, 34.0, 20.0, 13.0);
        }
    }

    // Lockers along the partition with a bench before them, washbasins under the windows.
    fn changing(&mut self) {
        let (w, d) = (self.w, self.d);
        self.lockers(2.0, w - 2.0, 7);
        let mut u = 8.0;
        while u + 60.0 <= w - 34.0 {
            self.fit(u, u + 60.0, 52.0, 63.0, 12.0, 15.0, TIMBER, true, false);
            self.fit(u + 3.0, u + 57.0, 55.0, 60.0, 0.0, 12.0, IRON, false, true);
            u += 92.0;
        }
        let mut u = 26.0;
        while u + 12.0 <= w - 40.0 {
            self.put(BASIN, u, d - 7.1, TO_PARTITION, 18.0, 13.0, 25.0);
            u += 34.0;
        }
        // where there is room, a second double row of lockers in the middle
        if d >= 230.0 {
            let v = (d * 0.5 + 15.0).floor();
            let mut u = 28.0;
            while u + 28.0 <= w - 70.0 {
                self.put(WARDROBE, u + 14.0, v - 10.3, TO_PARTITION, 28.0, 20.0, 61.0);
                self.put(WARDROBE, u + 14.0, v + 10.3, TO_WINDOWS, 28.0, 20.0, 61.0);
                u += 29.0;
            }
        }
    }

    // Rows of chairs facing a board on the partition, a table before it for whoever speaks.
    fn briefing(&mut self) {
        let (w, d) = (self.w, self.d);
        let mid = ((w - 24.0) * 0.5).floor();
        self.board(mid, 46.0, PAPER, IRON, 23);
        self.put(TABLE, mid - 30.0, 30.0, TO_WINDOWS, 46.0, 32.0, 25.0);
        // (a wide aisle on the door's side)
        let each = ((w - mid - 67.0) / 21.0).floor().min(4.0).max(1.0);
        let mut v = 86.0;
        let mut row = 0;
        while row < 4 && v + 8.0 <= d - 1.0 {
            for i in 0..each as usize {
                let off = 24.0 + (i as f64) * 21.0;
                self.put(CHAIR, mid - off, v, TO_PARTITION, 16.0, 16.0, 31.0);
                self.put(CHAIR, mid + off, v, TO_PARTITION, 16.0, 16.0, 31.0);
            }
            v += 34.0;
            row += 1;
        }
        self.put(BOOKSHELF, w - 6.6, (self.door - 8.0) * 0.5, TO_END, 46.0, 12.0, 60.0);
    }

    // A blackboard on the partition, the teacher before it, the pupils' tables all facing it.
    fn classroom(&mut self) {
        let (w, d) = (self.w, self.d);
        let mid = ((w - 20.0) * 0.5).floor();
        self.board(mid, (w * 0.28).floor().min(70.0), SLATE, CHALK, 31);
        self.desk(mid - 30.0, 27.0, TO_WINDOWS, 40.0);
        // (an aisle at the end wall, a wider one on the door's side, and between the columns; narrower tables in a narrow room)
        let tight = w - 66.0 < 116.0;
        let wide = if tight { 40.0 } else { 42.0 };
        let least = if tight { 30.0 } else { 32.0 };
        let cols = ((w - 66.0 + least) / (wide + least)).floor().max(1.0).min(4.0);
        let between = if cols > 1.0 { ((w - 66.0 - cols * wide) / (cols - 1.0)).floor().min(40.0).max(least) } else { 0.0 };
        let start = 30.0 + (w - 66.0 - cols * wide - (cols - 1.0) * between).max(0.0) * 0.5;
        // (room to walk between the teacher's desk and the first of them)
        let pitch = if d < 170.0 { 42.0 } else { 46.0 };
        let mut v = 70.0;
        let mut row = 0;
        while row < 4 && v + 31.0 <= d - 0.5 {
            for c in 0..cols as usize {
                let u = start + wide * 0.5 + (c as f64) * (wide + between);
                self.put(TABLE, u, v + 10.0, TO_PARTITION, wide, 20.0, 24.0);
                for e in [-9.5, 9.5] {
                    self.put(CHAIR, u + e, v + 23.5, TO_PARTITION, 15.0, 15.0, 25.0);
                }
            }
            v += pitch;
            row += 1;
        }
        self.put(BOOKSHELF, w - 24.0, 6.6, TO_WINDOWS, 46.0, 12.0, 60.0);
        self.put(PLANT, 9.0, 10.0, TO_DOOR, 14.0, 14.0, 30.0);
    }

    // The teachers': a kitchen corner, one table for all of them, a sofa.
    fn staff(&mut self) {
        let (w, d) = (self.w, self.d);
        self.put(FRIDGE, 12.0, 11.1, TO_WINDOWS, 22.0, 21.0, 58.0);
        self.put(SINK, 39.0, 10.6, TO_WINDOWS, 30.0, 20.0, 36.0);
        self.put(COUNTER, 70.0, 10.6, TO_WINDOWS, 30.0, 20.0, 27.0);
        self.shelves(90.0, w - 2.0, 3);
        let u = (w * 0.45).floor();
        let v = (d * 0.5).floor() + 4.0;
        self.put(TABLE, u - 23.3, v, TO_WINDOWS, 46.0, 32.0, 25.0);
        self.put(TABLE, u + 23.3, v, TO_WINDOWS, 46.0, 32.0, 25.0);
        for e in [-23.0, 23.0] {
            self.put(CHAIR, u + e, v - 19.5, TO_WINDOWS, 15.0, 15.0, 30.0);
            self.put(CHAIR, u + e, v + 19.5, TO_PARTITION, 15.0, 15.0, 30.0);
        }
        if d >= 190.0 {
            self.put(SOFA, u, d - 16.0, TO_PARTITION, 68.0, 30.0, 25.0);
            self.put(ARMCHAIR, u - 62.0, d - 15.0, TO_PARTITION, 30.0, 28.0, 25.0);
        }
        self.put(BOOKSHELF, w - 6.6, (self.door - 8.0) * 0.5, TO_END, 46.0, 12.0, 60.0);
        self.put(COAT_STAND, w - 9.0, d - 9.0, TO_END, 12.0, 12.0, 54.0);
    }

    // Shelves along the partition and in rows, and tables to read at.
    fn library(&mut self) {
        let (w, d) = (self.w, self.d);
        self.shelves(2.0, w - 2.0, 6);
        self.racks(44.0, w - 143.0);
        let u = w - 68.0;
        let mut v = 56.0;
        let mut n = 0;
        while n < 2 && v + 62.0 <= d - 1.0 {
            self.put(TABLE, u, v + 31.0, TO_DOOR, 62.0, 34.0, 25.0);
            for e in [-15.0, 15.0] {
                self.put(CHAIR, u - 20.5, v + 31.0 + e, TO_DOOR, 15.0, 15.0, 30.0);
                self.put(CHAIR, u + 20.5, v + 31.0 + e, TO_END, 15.0, 15.0, 30.0);
            }
            v += 90.0;
            n += 1;
        }
    }

    // An engine's bay behind the shutters: the middle stays clear, the gear and a bench along the walls.
    fn engine(&mut self) {
        let (w, d) = (self.w, self.d);
        self.lockers(2.0, w - 32.0, 7);
        let long = (self.door - 34.0).min(80.0);
        if long >= 30.0 {
            self.put(COUNTER, w - 13.6, 28.0 + long * 0.5, TO_END, long, 26.0, 27.0);
        }
        // where the wheels go
        for u in [(w * 0.24).floor(), (w * 0.66).floor()] {
            self.fit(u, u + 4.0, 44.0, d - 6.0, 0.0, 0.8, YELLOW, false, false);
        }
        // hose on a reel by the end wall
        let v = (d * 0.62).floor();
        self.fit(1.0, 9.0, v, v + 30.0, 0.0, 9.0, IRON, false, true);
        for k in 0..3 {
            let g = k as f64 * 4.5;
            self.fit(1.7 + g * 0.2, 8.3 - g * 0.2, v + 2.0 + g, v + 28.0 - g, 9.0 + g, 13.5 + g, if k % 2 == 0 { RED } else { 0x8a2b24 }, false, false);
        }
    }

    // Benches under a board of tools, a bench in the middle, shelves of parts.
    fn workshop(&mut self) {
        let (w, d) = (self.w, self.d);
        let mut u = 2.0;
        let mut n = 0;
        while n < 3 && u + 80.0 <= w - 2.0 {
            self.put(COUNTER, u + 40.0, 13.6, TO_WINDOWS, 80.0, 26.0, 27.0);
            self.fit(u + 6.0, u + 74.0, 0.3, 1.9, 33.0, 57.0, CORK, true, false);
            for k in 0..6 {
                let t = mix(41, (n * 7 + k) as u32);
                let a = u + 10.0 + k as f64 * 10.5;
                self.fit(a, a + 2.6 + (t % 3) as f64, 1.2, 3.2, 37.0 + (t % 5) as f64, 47.0 + (t % 8) as f64, IRON, false, false);
            }
            u += 82.0;
            n += 1;
        }
        self.put(TABLE, w * 0.4, (d * 0.5 + 16.0).floor(), TO_WINDOWS, 62.0, 34.0, 25.0);
        self.put(CHAIR, w * 0.4, (d * 0.5 + 39.5).floor(), TO_PARTITION, 15.0, 15.0, 25.0);
        // (a second one where a way is left past it: a shallow room would be cut off from the door)
        if w >= 230.0 && d >= 170.0 {
            self.put(TABLE, w * 0.4 + 98.0, (d * 0.5 + 16.0).floor(), TO_WINDOWS, 62.0, 34.0, 25.0);
        }
        let mut v = 30.0;
        while v + 46.0 <= self.door - 2.0 {
            self.put(BOOKSHELF, w - 6.6, v + 23.0, TO_END, 46.0, 12.0, 60.0);
            v += 47.0;
        }
        // timber and crates under the windows
        self.fit(20.0, 90.0, d - 12.0, d - 2.0, 0.0, 9.0, TIMBER, true, true);
        self.fit(24.0, 84.0, d - 11.0, d - 3.0, 9.0, 14.0, 0x9a7850, true, false);
        self.put(DRESSER, w - 70.0, d - 8.1, TO_PARTITION, 34.0, 15.0, 25.0);
    }

    // Television, sofa and armchairs round a low table; a table for cards by the windows.
    fn lounge(&mut self) {
        let (w, d) = (self.w, self.d);
        let u = (w * 0.38).floor();
        self.put(TV, u, 7.1, TO_WINDOWS, 40.0, 13.0, 36.0);
        self.put(RUG, u, 62.0, TO_WINDOWS, 92.0, 50.0, 1.0);
        self.put(COFFEE_TABLE, u, 58.0, TO_WINDOWS, 34.0, 20.0, 13.0);
        self.put(SOFA, u, (d - 50.0).min(100.0), TO_PARTITION, 68.0, 30.0, 28.0);
        // (one armchair, at the end wall's side: the other side is the way in)
        if u >= 96.0 {
            self.put(ARMCHAIR, 16.0, 56.0, TO_DOOR, 30.0, 28.0, 25.0);
        }
        self.shelves(w - 56.0, w - 2.0, 1);
        self.sit(w - 72.0, d - 30.0, 46.0, 32.0);
        self.put(PLANT, 9.0, 10.0, TO_DOOR, 15.0, 15.0, 34.0);
    }

    // Desks under the windows, files along the partition.
    fn office(&mut self) {
        let (w, d) = (self.w, self.d);
        self.shelves(2.0, w - 34.0, 3);
        let wide = if w >= 230.0 { 68.0 } else { 40.0 };
        let mut u = 6.0 + wide * 0.5;
        while u + wide * 0.5 <= w - 32.0 {
            self.desk(u, d - 14.0, TO_WINDOWS, wide);
            u += wide + 14.0;
        }
        if d >= 200.0 {
            let mut u = 18.0 + wide * 0.5;
            while u + wide * 0.5 <= w - 36.0 {
                self.desk(u, (d * 0.38).floor() + 6.0, TO_WINDOWS, wide);
                u += wide + 34.0;
            }
        }
        self.put(DRESSER, w - 8.1, (self.door - 4.0) * 0.5, TO_END, 44.0, 15.0, 25.0);
        self.put(PLANT, 9.0, d * 0.4, TO_DOOR, 14.0, 14.0, 30.0);
    }

    // A wall of dials on the partition, the console desks before it.
    fn control(&mut self) {
        let (w, d) = (self.w, self.d);
        self.fit(8.0, w - 10.0, 0.3, 9.0, 0.0, 58.0, PANEL, false, true);
        let mut u = 14.0;
        let mut k = 0;
        while u + 26.0 <= w - 14.0 {
            let n = mix(53, k);
            self.fit(u, u + 22.0, 8.4, 9.8, 34.0, 52.0, IRON, false, false);
            self.fit(u + 3.0, u + 19.0, 9.0, 10.6, 37.0, 49.0, CREAM, false, false);
            self.fit(u + 10.0, u + 12.0, 10.0, 11.4, 39.0 + (n % 5) as f64, 46.0, GUNMETAL, false, false);
            for i in 0..3 {
                let lamp = if (n >> i) % 2 == 0 { RED } else { YELLOW };
                self.fit(u + 3.0 + i as f64 * 7.0, u + 6.0 + i as f64 * 7.0, 8.4, 10.0, 23.0, 27.0, lamp, false, false);
            }
            u += 28.0;
            k += 1;
        }
        let wide = if w >= 210.0 { 68.0 } else { 40.0 };
        let cols = ((w - 50.0 + 10.0) / (wide + 14.0)).floor().max(1.0);
        for c in 0..cols as usize {
            self.desk(12.0 + wide * 0.5 + (c as f64) * (wide + 14.0), 54.0, TO_PARTITION, wide);
        }
        if d >= 200.0 {
            self.desk((w * 0.4).floor(), d - 52.0, TO_PARTITION, 68.0);
        }
        self.put(BOOKSHELF, w - 6.6, (self.door + 6.0) * 0.5, TO_END, 46.0, 12.0, 60.0);
        self.put(WARDROBE, 11.0, d - 30.0, TO_DOOR, 28.0, 20.0, 61.0);
    }

    // Rows of steel cabinets with their lamps, more along the partition.
    fn switchroom(&mut self) {
        let (w, d) = (self.w, self.d);
        self.lockers(2.0, w - 2.0, 6);
        let mut u = 44.0;
        while u <= w - 66.0 {
            let mut v = 58.0;
            let mut k = 0;
            while v + 34.0 <= d - 30.0 {
                let from = self.fits.len();
                self.fit(u - 12.0, u + 12.0, v, v + 34.0, 0.0, 60.0, PANEL, false, true);
                for side in [-12.0, 12.0] {
                    // a dark door with its lamps on both faces
                    self.fit(u + side - 0.8, u + side + 0.8, v + 4.0, v + 30.0, 8.0, 46.0, OLIVE_DARK, false, false);
                    let lamp = if (k + u as i32) % 3 == 0 { RED } else { YELLOW };
                    self.fit(u + side - 1.6, u + side + 1.6, v + 8.0, v + 12.0, 50.0, 54.0, lamp, false, false);
                }
                // (a cabinet in a doorway is left out, its doors are not: those stay as they were)
                if from < self.fits.len() && self.fits[from].colour == PANEL {
                    self.looks(from, CABINET, 0.0);
                }
                v += 36.0;
                k += 1;
            }
            u += 64.0;
        }
        self.put(DESK, w - 56.0, d - 14.0, TO_PARTITION, 40.0, 21.0, 25.0);
    }

    // Long benches side by side as islands, sinks and fridges along the partition.
    fn benches(&mut self) {
        let (w, d) = (self.w, self.d);
        self.put(FRIDGE, 12.0, 11.1, TO_WINDOWS, 22.0, 21.0, 58.0);
        self.put(SINK, 39.0, 10.6, TO_WINDOWS, 30.0, 20.0, 36.0);
        self.put(COUNTER, 90.0, 10.6, TO_WINDOWS, 68.0, 20.0, 27.0);
        self.put(SINK, 141.0, 10.6, TO_WINDOWS, 30.0, 20.0, 36.0);
        if w >= 200.0 {
            self.put(FRIDGE, 170.0, 11.1, TO_WINDOWS, 22.0, 21.0, 58.0);
        }
        let long = (d - 90.0).min(120.0);
        if long >= 40.0 {
            let mut u = 46.0;
            let mut n = 0;
            while u + 14.0 <= w - 40.0 {
                let v = 58.0 + long * 0.5;
                self.put(COUNTER, u, v, TO_DOOR, long, 26.0, 26.0);
                self.put(CHAIR, u + 22.0, v + if n % 2 == 0 { long * 0.25 } else { -long * 0.25 }, TO_END, 15.0, 15.0, 25.0);
                u += 72.0;
                n += 1;
            }
        }
        self.board(w - 38.0, 26.0, PAPER, IRON, 67);
    }

    // The specimens: cold cabinets along the partition, shelves in rows, a table to log them at.
    fn store(&mut self) {
        let (w, d) = (self.w, self.d);
        let mut u = 2.0;
        let mut n = 0;
        while n < 5 && u + 22.0 <= w - 2.0 {
            self.put(FRIDGE, u + 11.0, 11.1, TO_WINDOWS, 22.0, 21.0, 58.0);
            u += 23.0;
            n += 1;
        }
        self.shelves(u + 4.0, w - 2.0, 3);
        self.racks(44.0, w - 110.0);
        self.desk(w - 62.0, d - 14.0, TO_WINDOWS, 40.0);
    }

    // Spares in steel cupboards and on shelves, the heavy ones on the floor, the storeman's desk.
    fn parts(&mut self) {
        let (w, d) = (self.w, self.d);
        self.lockers(2.0, w * 0.5, 4);
        self.shelves(w * 0.5 + 2.0, w - 2.0, 3);
        self.racks(66.0, w - 110.0);
        self.desk(w - 62.0, d - 14.0, TO_WINDOWS, 40.0);
        // coils of cable and a motor under the end window
        let v = (d * 0.3).floor();
        self.fit(1.0, 17.0, v, v + 16.0, 0.0, 15.0, IRON, false, true);
        self.fit(2.0, 16.0, v + 1.0, v + 15.0, 15.0, 19.0, RED, false, false);
        self.fit(1.0, 19.0, v + 24.0, v + 52.0, 0.0, 12.0, OLIVE, false, true);
        self.fit(4.0, 16.0, v + 28.0, v + 48.0, 12.0, 22.0, OLIVE_DARK, false, false);
    }

    // The hall: by the doors only what leaves the way through free.
    fn hall(&mut self, s: &HouseSpec) {
        let (w, d) = (self.w, self.d);
        // (u = 0 is the side of the stair; the way from front to back goes past it on the other)
        let mid = (d * 0.5).floor();
        let n = if s.civic == PRISON { 2 } else { 4 };
        for k in 0..n {
            self.put(CHAIR, w - 8.6, mid + (k as f64 - (n - 1) as f64 * 0.5) * 19.0, TO_END, 16.0, 16.0, 31.0);
        }
        // a board of notices over them
        let from = self.fits.len();
        self.fit(w - 2.0, w - 0.4, mid - 32.0, mid + 32.0, 34.0, 54.0, CORK, true, false);
        for k in 0..4 {
            let v = mid - 28.0 + k as f64 * 15.0;
            self.fit(w - 3.4, w - 1.2, v, v + 10.0, 38.0 + (k % 2) as f64 * 2.0, 50.0, PAPER, false, false);
        }
        self.looks(from, HALL_BOARD, -1.0);
        if self.floor == 0 {
            self.put(COAT_STAND, 8.0, d - 8.0, TO_PARTITION, 12.0, 12.0, 54.0);
            self.put(PLANT, w - 8.6, d - 9.0, TO_PARTITION, 15.0, 15.0, 34.0);
        } else {
            self.put(PLANT, w - 8.6, d - 9.0, TO_PARTITION, 15.0, 15.0, 30.0);
            self.put(PLANT, 8.0, 8.0, TO_DOOR, 14.0, 14.0, 30.0);
        }
    }

    // The lookout's top: a desk to look out from, a camp bed, a chest.
    fn watch(&mut self) {
        let (w, d) = (self.w, self.d);
        let v = (d * 0.42).floor();
        self.desk(11.1, v, TO_END, 40.0);
        self.put(BED, 29.0, d - 15.6, TO_DOOR, 30.0, 56.0, 19.0);
        self.put(DRESSER, w - 30.0, 8.1, TO_WINDOWS, 34.0, 15.0, 25.0);
    }

    fn lay(&mut self, what: u8) {
        if what == DORM {
            self.dorm();
        } else if what == MESS {
            self.mess();
        } else if what == ARMOURY {
            self.armoury();
        } else if what == CELLS {
            self.cells();
        } else if what == GUARDS {
            self.guards();
        } else if what == DUTY {
            self.duty();
        } else if what == DETECTIVES {
            self.detectives();
        } else if what == EVIDENCE {
            self.evidence();
        } else if what == CHIEF {
            self.chief();
        } else if what == NIGHT {
            self.night();
        } else if what == LOCKERS {
            self.changing();
        } else if what == BRIEFING {
            self.briefing();
        } else if what == CLASS {
            self.classroom();
        } else if what == STAFF {
            self.staff();
        } else if what == LIBRARY {
            self.library();
        } else if what == ENGINE {
            self.engine();
        } else if what == WORKSHOP {
            self.workshop();
        } else if what == LOUNGE {
            self.lounge();
        } else if what == OFFICE {
            self.office();
        } else if what == CONTROL {
            self.control();
        } else if what == SWITCH {
            self.switchroom();
        } else if what == BENCHES {
            self.benches();
        } else if what == PARTS {
            self.parts();
        } else {
            self.store();
        }
    }
}

// Room `room` of storey `floor`, furnished.
fn laid(s: &HouseSpec, plan: &HousePlan, geo: &FloorGeo, floor: usize, room: usize) -> Room {
    let cx = s.w / plan.cw as f64;
    let half = s.d * 0.5;
    if s.civic == WATCH {
        let mut r = frame(geo, floor, room, OUTER_T, OUTER_T, 1.0, 1.0, s.w - 2.0 * OUTER_T, s.d - 2.0 * OUTER_T);
        if floor + 1 == s.storeys as usize {
            r.watch();
        }
        return r;
    }
    if room == 0 {
        let mut r = frame(geo, floor, room, 9.0 * cx + 3.0, OUTER_T, 1.0, 1.0, 6.0 * cx - 6.0, s.d - 2.0 * OUTER_T);
        r.hall(s);
        return r;
    }
    let left = room <= 2;
    let rear = room % 2 == 1;
    let (x0, dx) = if left { (OUTER_T, 1.0) } else { (s.w - OUTER_T, -1.0) };
    let (y0, dy) = if rear { (half - 3.0, -1.0) } else { (half + 3.0, 1.0) };
    let mut r = frame(geo, floor, room, x0, y0, dx, dy, 9.0 * cx - 3.0 - OUTER_T, half - 3.0 - OUTER_T);
    r.lay(role(s, floor, room));
    r
}

// The furniture of one room, for civic.rs.
pub(crate) fn furnish(s: &HouseSpec, seed: u32, floor: usize, room: usize, out: &mut Vec<Piece>) {
    let plan = crate::civic::plan(s);
    let geo = floor_geo(&plan, s.w, s.d, floor);
    let r = laid(s, &plan, &geo, floor, room);
    for n in 0..r.pieces.len() {
        let mut p = r.pieces[n];
        p.house = seed;
        p.tint = mix(seed, out.len() as u32);
        out.push(p);
    }
}

// All that is built into a building, with the floor each stands on.
fn built(s: &HouseSpec, art: bool) -> Vec<(Fit, Block)> {
    let mut out: Vec<(Fit, Block)> = Vec::new();
    let plan = crate::civic::plan(s);
    let (a, f) = (s.shift - s.w * 0.5, s.front_b - s.d);
    for k in 0..plan.floors.len() {
        let geo = floor_geo(&plan, s.w, s.d, k);
        let z = s.level(k as i32) + GROUND_UP;
        for n in 0..plan.floors[k].rooms.len() {
            let mut r = laid(s, &plan, &geo, k, n);
            if art && n > 0 && n <= 4 && s.civic != WATCH {
                r.hang(s);
            }
            for i in 0..r.fits.len() {
                let q = r.fits[i];
                out.push((q, Block::new(a + q.r.x0, a + q.r.x1, f + q.r.y0, f + q.r.y1, z + q.z0, z + q.z1)));
            }
        }
    }
    out
}

// Where nothing can lie: all that is built in, but for the paint on a floor (survive_loot.rs); of the lodge, the barns and the ship too.
pub(crate) fn in_the_way(s: &HouseSpec) -> Vec<BuiltIn> {
    let mut out = Vec::new();
    if is(s.civic) {
        for (q, _) in built(s, false) {
            if q.z1 > 1.0 {
                out.push(BuiltIn { floor: q.floor, r: q.r, z0: q.z0, z1: q.z1 });
            }
        }
        return out;
    }
    let mut blocks: Vec<Block> = Vec::new();
    if crate::lodge::is(s.civic) {
        blocks.extend(crate::lodge::standing(s));
    } else if crate::barn::is(s.civic) {
        blocks.extend(crate::barn::standing(s));
    } else if crate::ship::is(s.civic) {
        blocks.extend(crate::ship::standing(s));
    } else if crate::bunker::is(s.civic) {
        blocks.extend(crate::bunker::kept_clear(s));
    }
    let (a, f) = (s.shift - s.w * 0.5, s.front_b - s.d);
    for b in blocks {
        let floor = s.storey_at(b.z0 - GROUND_UP + 2.0);
        let z = s.level(floor as i32) + GROUND_UP;
        out.push(BuiltIn { floor: floor, r: rect(b.a0 - a, b.f0 - f, b.a1 - a, b.f1 - f), z0: b.z0 - z, z1: b.z1 - z });
    }
    out
}

pub fn fit(h: &mut HouseWalk) {
    if !is(h.spec.civic) {
        return;
    }
    let s = h.spec;
    let list = built(&s, false);
    for n in 0..list.len() {
        if list[n].0.solid {
            h.pieces.push(list[n].1);
        }
    }
}

pub(crate) fn inside(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    if !is(s.civic) {
        return;
    }
    let list = built(s, pal.rich);
    for n in 0..list.len() {
        let (q, k) = list[n];
        b.mat = if q.wood { MAT_WOOD | MAT_INDOOR } else if q.colour == WALLING { MAT_CONCRETE | MAT_INDOOR } else { MAT_PLAIN | MAT_INDOOR };
        if !pal.rich {
            fr.cuboid(b, k.a0, k.a1, k.f0, k.f1, k.z0, k.z1, pal.hex(q.colour));
        } else if q.look == PRINT {
            fr.cuboid(b, k.a0, k.a1, k.f0, k.f1, k.z0, k.z1, pal.hex(DARK_WOOD));
            b.mat = MAT_PLAIN | MAT_INDOOR;
            let front = if q.out > 0.0 { k.f1 } else { k.f0 };
            let at = |a, z, d| fr.at(a, front + q.out * d, z);
            let (x, y, z) = (k.a0 + 1.5, k.a1 - 1.5, k.z0 + 1.5);
            crate::wallart::print(b, pal, q.colour, at(x, z, 0.1), at(y, z, 0.1), at(x, k.z1 - 1.5, 0.1), at(x, z, 1.1));
        } else if q.look == HALL_BOARD || q.look == CORK_BOARD || q.look == CHALK_BOARD || q.look == CHART {
            board_face(b, fr, pal, s, &q, &k);
        } else if q.look == CABINET {
            cabinet(b, fr, pal, &k, n as u32);
        } else if q.look == CELL_WALL {
            // two paints, as the state's walls have, and no tiles
            b.mat = MAT_PLASTER | MAT_INDOOR;
            fr.cuboid(b, k.a0, k.a1, k.f0, k.f1, k.z0, k.z0 + 40.0, pal.hex(0x6b7563));
            fr.cuboid(b, k.a0, k.a1, k.f0, k.f1, k.z0 + 40.0, k.z1, pal.hex(0xa39f8e));
            if crate::upkeep::left(pal) {
                marks(b, fr, pal, &k, n as u32);
            }
        } else if q.look == AS_IS {
            fr.cuboid(b, k.a0, k.a1, k.f0, k.f1, k.z0, k.z1, worn(pal, q.colour));
        }
    }
}

// The built-in colours after forty years: nothing white, nothing bright.
fn worn(pal: &Pal, colour: u32) -> Color {
    pal.hex(if colour == CORK { 0x6e5c43 } else if colour == PAPER { 0xaaa189 } else if colour == CREAM { 0x9f987a } else if colour == RED {
        0x6b3329
    } else if colour == YELLOW {
        0x8a7738
    } else if colour == IRON {
        0x3a3936
    } else if colour == TIMBER {
        0x665039
    } else if colour == PANEL {
        0x596159
    } else {
        colour
    })
}

// The face of a board: a flat thing on a wall, in its own measures of length along the wall, height, and lift out of it.
struct Face<'a> {
    b: &'a mut Batch,
    fr: &'a Frame,
    along_a: bool, // the wall runs along the house's a
    at: f64,       // the board's face
    out: f64,
}

impl Face<'_> {
    fn p(&self, u: f64, z: f64, lift: f64) -> fang::math::Vec3 {
        let d = self.at + self.out * lift;
        if self.along_a { self.fr.at(u, d, z) } else { self.fr.at(d, u, z) }
    }

    fn quad(&mut self, q: [(f64, f64); 4], lift: f64, col: Color) {
        let inside = self.p((q[0].0 + q[2].0) * 0.5, (q[0].1 + q[2].1) * 0.5, lift - 5.0);
        let (a, c, d, e) = (self.p(q[0].0, q[0].1, lift), self.p(q[1].0, q[1].1, lift), self.p(q[2].0, q[2].1, lift), self.p(q[3].0, q[3].1, lift));
        quad_pts(self.b, a, c, d, e, inside, col);
    }

    fn rect(&mut self, u0: f64, u1: f64, z0: f64, z1: f64, lift: f64, col: Color) {
        self.quad([(u0, z0), (u1, z0), (u1, z1), (u0, z1)], lift, col);
    }

    // A sheet about (u, z), half as wide and high as given, turned a little: returns where a point of it lies.
    fn sheet(&mut self, u: f64, z: f64, hw: f64, hh: f64, turn: f32, lift: f64, col: Color) {
        let (ca, sa) = (cos(turn) as f64, sin(turn) as f64);
        let at = |x: f64, y: f64| (u + x * ca - y * sa, z + x * sa + y * ca);
        self.quad([at(-hw, -hh), at(hw, -hh), at(hw, hh), at(-hw, hh)], lift, col);
    }

    // What is left of one that was pulled off.
    fn scrap(&mut self, u: f64, z: f64, w: f64, h: f64, lift: f64, col: Color) {
        let inside = self.p(u + w * 0.3, z - h * 0.3, lift - 5.0);
        let (a, c, d) = (self.p(u, z, lift), self.p(u + w, z, lift), self.p(u, z - h, lift));
        tri_pts(self.b, a, c, d, inside, col);
    }
}

// What a board shows: by the building, the storey and what kind of board it is.
fn board_face(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, q: &Fit, k: &Block) {
    let along_a = (k.a1 - k.a0) > (k.f1 - k.f0);
    let (lo, hi) = if along_a { (k.a0, k.a1) } else { (k.f0, k.f1) };
    let at = if along_a { if q.out > 0.0 { k.f1 } else { k.f0 } } else if q.out > 0.0 { k.a1 } else { k.a0 };
    let (z0, z1) = (k.z0, k.z1);
    let (mid, z, long) = ((lo + hi) * 0.5, (z0 + z1) * 0.5, hi - lo);
    let (paper, dim, ink) = (pal.hex(0xaaa189), pal.hex(0x958b70), pal.hex(0x3d3a34));
    let seed = mix(roll(s), q.floor as u32 * 16 + q.look as u32);
    b.mat = MAT_PLAIN | MAT_INDOOR;
    // the ground, in its box
    let ground = if q.look == CHALK_BOARD { 0x2b3830 } else if q.look == CHART { 0x989079 } else { 0x6e5c43 };
    fr.cuboid(b, k.a0, k.a1, k.f0, k.f1, k.z0, k.z1, pal.hex(ground));
    let mut f = Face { b: b, fr: fr, along_a: along_a, at: at, out: q.out };
    if q.look == CHALK_BOARD {
        // wiped badly, half a lesson left, chalk on the ledge
        let smear = pal.hex(0x435048);
        f.quad([(lo + long * 0.08, z0 + 6.0), (lo + long * 0.46, z0 + 3.0), (lo + long * 0.52, z1 - 9.0), (lo + long * 0.14, z1 - 4.0)], 0.12, smear);
        let chalk = pal.hex(0x9a9c92);
        for i in 0..5 {
            let n = mix(seed, i);
            let u = lo + long * 0.5 + (n % 9) as f64;
            let h = z1 - 5.0 - i as f64 * 4.6;
            f.rect(u, u + long * 0.14 + (n % 7) as f64 * 2.0, h, h + 0.7, 0.24, chalk);
            if n % 3 != 0 {
                let e = u + long * 0.14 + (n % 7) as f64 * 2.0 + 2.5;
                f.rect(e, e + 3.0 + (n % 5) as f64, h, h + 0.7, 0.24, chalk);
            }
        }
        f.rect(lo + 2.0, hi - 2.0, z0 - 1.2, z0 + 0.4, 1.0, pal.hex(0x5b4a36));
        f.rect(mid + 6.0, mid + 10.0, z0 + 0.4, z0 + 1.4, 1.12, chalk);
        return;
    }
    if q.look == CHART {
        for i in 0..6 {
            let h = z0 + 4.0 + i as f64 * 4.4;
            f.rect(lo + 4.0, hi - 4.0 - (mix(seed, i) % 20) as f64, h, h + 0.5, 0.12, ink);
        }
        f.rect(lo + long * 0.33, lo + long * 0.33 + 0.6, z0 + 3.0, z1 - 3.0, 0.24, ink);
        if crate::upkeep::left(pal) {
            f.scrap(lo, z1, long * 0.14, 8.0, 0.36, pal.hex(0x6e5c43));
        }
        return;
    }
    // notices: 0 a plan of the house, 1 wanted men, 2 what to do in a fire, 3 half torn down, 4 nothing left but the pins
    let what = if q.look == CORK_BOARD {
        if s.civic == POLICE { 1 } else { 3 }
    } else {
        let pair: [u32; 2] = if s.civic == POLICE { [1, 0] } else if s.civic == SCHOOL { [3, 2] } else if s.civic == FIRE { [2, 0] } else if s.civic == POWER { [0, 4] } else if s.civic == NUCLEAR { [2, 3] } else if s.civic == PRISON { [2, 4] } else if s.civic == LAB { [4, 3] } else { [2, 3] };
        pair[(q.floor + roll(s) as usize % 2) % 2]
    };
    // (in a house in order somebody sees to it)
    let what = if pal.upkeep == crate::upkeep::KEPT && what >= 3 { 2 } else { what };
    let turn = |i: u32| ((mix(seed, i) % 9) as f32 - 4.0) * 0.022;
    let u = |t: f64| lo + long * t;
    if what == 0 {
        f.sheet(u(0.4), z, 13.0, 7.5, turn(1), 0.12, paper);
        for (du, dz, w, h) in [(-10.0, -5.0, 20.0, 0.6), (-10.0, 4.4, 20.0, 0.6), (-10.0, -5.0, 0.6, 10.0), (9.4, -5.0, 0.6, 10.0), (-2.0, -5.0, 0.6, 6.0), (-10.0, 0.6, 14.0, 0.6)] {
            f.rect(u(0.4) + du, u(0.4) + du + w, z + dz, z + dz + h, 0.24, ink);
        }
        f.rect(u(0.4) + 4.0, u(0.4) + 6.0, z - 2.0, z, 0.36, pal.hex(0x6b3329));
        f.sheet(u(0.82), z - 2.0, 4.0, 5.5, turn(2), 0.12, dim);
    } else if what == 1 {
        for i in 0..2 {
            let c = u(0.24 + 0.34 * i as f64);
            let h = z - 1.0 + (mix(seed, 5 + i) % 3) as f64;
            f.sheet(c, h, 6.0, 8.0, turn(3 + i), 0.12, if i == 0 { paper } else { dim });
            f.rect(c - 2.6, c + 2.6, h - 0.5, h + 5.5, 0.24, pal.hex(0x57534a));
            f.rect(c - 4.2, c + 4.2, h - 3.4, h - 2.4, 0.24, ink);
            f.rect(c - 4.2, c + 2.0, h - 5.6, h - 4.8, 0.24, ink);
        }
        f.scrap(u(0.78), z1 - 3.0, 8.0, 7.0, 0.12, dim);
    } else if what == 2 {
        f.sheet(u(0.62), z, 8.0, 9.0, turn(6), 0.12, paper);
        f.rect(u(0.62) - 6.5, u(0.62) + 6.5, z + 4.0, z + 7.0, 0.24, pal.hex(0x6b3329));
        for i in 0..4 {
            let h = z + 1.6 - i as f64 * 2.4;
            f.rect(u(0.62) - 5.5, u(0.62) + 5.5 - (mix(seed, 8 + i) % 5) as f64, h, h + 0.7, 0.24, ink);
        }
        f.sheet(u(0.2), z - 3.0, 5.0, 4.0, turn(7) * 2.0, 0.12, dim);
    } else if what == 3 {
        f.sheet(u(0.2), z + 1.0, 5.5, 7.0, turn(9), 0.12, dim);
        f.quad([(u(0.44), z + 7.0), (u(0.44) + 12.0, z + 7.5), (u(0.44) + 11.0, z + 2.0), (u(0.44) + 1.0, z - 4.0)], 0.12, paper);
        f.scrap(u(0.74), z + 6.0, 7.0, 6.0, 0.24, paper);
        // one that hangs by a pin
        f.sheet(u(0.7), z0 + 3.0, 4.0, 5.5, 0.55, 0.36, paper);
        f.rect(u(0.2) - 4.0, u(0.2) + 3.0, z + 2.0, z + 2.7, 0.24, ink);
    } else {
        for i in 0..6 {
            let c = u(0.1 + 0.16 * i as f64) + (mix(seed, 11 + i) % 5) as f64;
            let h = z0 + 4.0 + (mix(seed, 17 + i) % 11) as f64;
            f.rect(c, c + 1.0, h, h + 1.0, 0.12, ink);
            if i % 3 == 0 {
                f.scrap(c - 0.5, h + 1.2, 4.0, 3.0, 0.24, paper);
            }
        }
    }
}

// What those who sat in a cell left on its walls: damp from the floor, a stain, days counted off in fives.
fn marks(b: &mut Batch, fr: &Frame, pal: &Pal, k: &Block, n: u32) {
    let long = k.f1 - k.f0;
    let (at, out) = if n % 2 == 0 { (k.a0, -1.0) } else { (k.a1, 1.0) };
    let seed = mix(n, 40);
    let mut face = Face { b: b, fr: fr, along_a: false, at: at, out: out };
    face.b.mat = MAT_PLASTER | MAT_INDOOR;
    // (the damp stands higher in one place than in another)
    let u = k.f0 + long * (0.1 + (seed % 5) as f64 * 0.1);
    face.quad([(u, k.z0), (u + long * 0.32, k.z0), (u + long * 0.2, k.z0 + 15.0), (u + long * 0.06, k.z0 + 9.0)], 0.12, pal.hex(0x4a5244));
    let v = k.f0 + long * (0.3 + (seed % 7) as f64 * 0.06);
    face.quad([(v, k.z0 + 52.0), (v + 9.0, k.z0 + 49.0), (v + 13.0, k.z0 + 57.0), (v + 4.0, k.z0 + 61.0)], 0.12, pal.hex(0x928a72));
    face.b.mat = MAT_PLAIN | MAT_INDOOR;
    let ink = pal.hex(0x46443c);
    let w = k.f0 + long * 0.15 + ((seed >> 4) % 9) as f64;
    for i in 0..(5 + (seed >> 8) % 4) {
        let c = w + i as f64 * 2.2 + (i / 5) as f64 * 2.0;
        face.rect(c, c + 0.6, k.z0 + 44.0, k.z0 + 48.0, 0.36, ink);
    }
}

// A transformer's cabinet: a grey case on a foot, a door with louvres and a warning plate on either long face, porcelain on top; all
// within its box.
fn cabinet(b: &mut Batch, fr: &Frame, pal: &Pal, k: &Block, n: u32) {
    let steel = pal.hex(if n % 2 == 0 { 0x59645c } else { 0x666a65 });
    b.mat = MAT_PLAIN | MAT_INDOOR;
    fr.cuboid(b, k.a0 + 1.0, k.a1 - 1.0, k.f0 + 1.0, k.f1 - 1.0, k.z0, k.z0 + 4.0, pal.hex(0x2e302c));
    let lid = k.z1 - 6.0;
    fr.cuboid(b, k.a0 + 0.6, k.a1 - 0.6, k.f0, k.f1, k.z0 + 4.0, lid, steel);
    let mid = (k.f0 + k.f1) * 0.5;
    // the porcelain the cables leave by
    fr.cuboid(b, (k.a0 + k.a1) * 0.5 - 2.0, (k.a0 + k.a1) * 0.5 + 2.0, mid - 8.0, mid + 8.0, lid, k.z1, pal.hex(0x8b8674));
    for side in 0..2 {
        let (at, out) = if side == 0 { (k.a0 + 0.6, -1.0) } else { (k.a1 - 0.6, 1.0) };
        let mut face = Face { b: &mut *b, fr: fr, along_a: false, at: at, out: out };
        let dark = pal.hex(0x262925);
        face.rect(k.f0 + 3.0, k.f1 - 3.0, k.z0 + 7.0, lid - 3.0, 0.15, steel.scaled(0.84));
        face.rect(mid - 0.3, mid + 0.3, k.z0 + 7.0, lid - 3.0, 0.3, dark);
        for i in 0..4 {
            let z = k.z0 + 11.0 + i as f64 * 3.0;
            face.rect(k.f0 + 6.0, mid - 3.0, z, z + 1.2, 0.3, dark);
        }
        // the plate, and rust coming up from the foot
        let inside = face.p(mid + 8.5, lid - 12.0, -5.0);
        let (p, q, r) = (face.p(mid + 4.0, lid - 16.0, 0.3), face.p(mid + 13.0, lid - 16.0, 0.3), face.p(mid + 8.5, lid - 8.0, 0.3));
        tri_pts(face.b, p, q, r, inside, pal.hex(0x9a8233));
        face.rect(mid + 8.0, mid + 9.0, lid - 14.0, lid - 11.0, 0.45, dark);
        if crate::upkeep::left(pal) {
            face.scrap(k.f0 + 3.0, k.z0 + 12.0, 9.0, 8.0, 0.45, pal.hex(0x6e4a30));
        }
    }
}
