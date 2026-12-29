// furnish - which piece of furniture stands where in a HousePlan (docs/design/look2.md, slice 5). Pure: a plan, the house's real size
// and a seed give a list of pieces; the meshes are worldlib's (furniture.rs).
//
// Units are game units in the house frame: origin at the plan's cell 0,0, x along i, y along j. A piece's turn says which way its front
// faces, in quarter turns: 0 +y (the front of the house), 1 +x, 2 -y, 3 -x. `hx` and `hy` are half sizes along x and y (already
// turned). Heights are above the floor of the piece's storey.
//
// The walls, doors, windows and stair are worked out as worldlib's walk-in houses build them (world/worldlib/src/housewalk.rs on
// branch `houses`): inner walls stand half a cell beyond the room rectangles, narrow doors are widened to 40 and pushed clear of
// crossing walls.
//
// Ideas of ZombieGame's furniture.js and ROOM_FURNITURE, not a port: backs to walls, a free space where a piece is used, and a
// walking test that a piece has to pass before it stays: no door may be cut off, and no floor either.
//
// A room is furnished by what is done in it (docs/design/look2.md, "Rooms with a purpose"): first its own group (a bed with its stands,
// a sofa before the tv, the kitchen's run), then, as long as much of the floor is empty, corners of other uses that suit it (`corners`).

use crate::hash::mix;
use crate::houseplan::{HousePlan, OPEN_WINDOW, ROOM_BATHROOM, ROOM_BEDROOM, ROOM_HALL, ROOM_KITCHEN, ROOM_LIVING};

pub const BED: u8 = 0;
pub const NIGHTSTAND: u8 = 1;
pub const TABLE_LAMP: u8 = 2;
pub const WARDROBE: u8 = 3;
pub const DRESSER: u8 = 4;
pub const DESK: u8 = 5;
pub const CHAIR: u8 = 6;
pub const BOOKSHELF: u8 = 7;
pub const SOFA: u8 = 8;
pub const ARMCHAIR: u8 = 9;
pub const COFFEE_TABLE: u8 = 10;
pub const TV: u8 = 11;
pub const RUG: u8 = 12;
pub const TABLE: u8 = 13;
pub const COUNTER: u8 = 14;
pub const STOVE: u8 = 15;
pub const FRIDGE: u8 = 16;
pub const SINK: u8 = 17;
pub const BATH: u8 = 18;
pub const TOILET: u8 = 19;
pub const BASIN: u8 = 20;
pub const FLOOR_LAMP: u8 = 21;
pub const PLANT: u8 = 22;
pub const PICTURE: u8 = 23;
pub const MIRROR: u8 = 24;
pub const SHOE_CABINET: u8 = 25;
pub const COAT_STAND: u8 = 26;
pub const KINDS: usize = 27;

pub const OUTER_T: f64 = 12.0; // wall thickness, as housewalk.rs
pub const INNER_T: f64 = 6.0;
pub const DOOR_MIN: f64 = 40.0;
pub const DOOR_ZONE: f64 = 45.0; // kept free on both sides of a door
pub const STAIR_ZONE: f64 = 45.0; // and at the foot and the head of a stair
pub const LOW: f64 = 26.0; // only what is lower than this stands under a window
pub const BODY: f64 = 14.0; // the walking test's radius
const BODY_TEST: f64 = 14.5; // a little more than asked, so that a finer test agrees
pub const WALL_GAP: f64 = 4.0; // a door's leaf may lie flat along the wall beside it
pub const HUNG_GAP: f64 = 0.5; // of a picture or a mirror
const WINDOW_DEPTH: f64 = 14.0;
const GRID: f64 = 4.0;
const FRAME: f64 = 6.0;      // what is taller than a sill keeps this far beside a window: its frame is on the wall there,
const SILL_OUT: f64 = 10.0;  // and what hangs keeps clear of the ends of its sill, and of a door's frame
const PASS: f64 = 17.0;      // half a way between furniture: more than a body, so that one does not have to squeeze through
const LOST: usize = 8;       // grid points of a room that its furniture may shut off in all: slits, not corners

#[derive(Clone, Copy)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

// Piece::state: what an edit file has to do with a piece (docs/design/edits.md, "Furniture").
pub const OF_SEED: u8 = 0;
pub const REMOVED: u8 = 1; // it keeps its place in the list: what a cupboard holds is rolled over the list
pub const PLACED: u8 = 2;  // the file's own

#[derive(Clone, Copy)]
pub struct Piece {
    pub kind: u8,
    pub floor: usize,
    pub room: usize,
    pub x: f64,
    pub y: f64,
    pub hx: f64,
    pub hy: f64,
    pub base: f64,     // the bottom above the floor (not 0 for what hangs on a wall or stands on another piece)
    pub height: f64,   // from `base`
    pub turn: u8,
    pub blocks: bool,  // does it stop a walker?
    pub house: u32,    // colour seed of the house: the same for all of its pieces
    pub tint: u32,     // colour seed of the piece
    pub state: u8,
}

// One wall of a storey (whole, its doors not cut).
#[derive(Clone, Copy)]
pub struct Wall {
    pub along_x: bool,
    pub r: Rect,
}

// A door or window: from lo to hi along its wall, which lies from t0 to t1 across.
#[derive(Clone, Copy)]
pub struct Hole {
    pub door: bool,
    pub along_x: bool,
    pub lo: f64,
    pub hi: f64,
    pub t0: f64,
    pub t1: f64,
    pub side: i32, // the face of the house it is in (0 back, 1 front, 2 low x, 3 high x), or -1 inside
    pub a: i32,    // the rooms on its two sides, or -1 outside
    pub b: i32,
}

// A flight seen from one storey: its footprint, and the floor in front of its foot and its head.
#[derive(Clone, Copy)]
pub struct StairGeo {
    pub r: Rect,
    pub foot: Rect,
    pub head: Rect,
    pub from_here: bool, // the flight starts on this storey (else it arrives here)
}

pub struct FloorGeo {
    pub walls: Vec<Wall>,
    pub holes: Vec<Hole>,
    pub stairs: Vec<StairGeo>,
}

pub fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Rect {
    Rect { x0: x0, y0: y0, x1: x1, y1: y1 }
}

impl Rect {
    pub fn hits(&self, o: &Rect) -> bool {
        self.x0 < o.x1 - 0.01 && o.x0 < self.x1 - 0.01 && self.y0 < o.y1 - 0.01 && o.y0 < self.y1 - 0.01
    }
    pub fn grown(&self, g: f64) -> Rect {
        rect(self.x0 - g, self.y0 - g, self.x1 + g, self.y1 + g)
    }
    pub fn has(&self, x: f64, y: f64) -> bool {
        x >= self.x0 && x <= self.x1 && y >= self.y0 && y <= self.y1
    }
    fn dist2(&self, x: f64, y: f64) -> f64 {
        let dx = x - x.max(self.x0).min(self.x1);
        let dy = y - y.max(self.y0).min(self.y1);
        dx * dx + dy * dy
    }
}

impl Piece {
    pub fn rect(&self) -> Rect {
        rect(self.x - self.hx, self.y - self.hy, self.x + self.hx, self.y + self.hy)
    }
    pub fn top(&self) -> f64 {
        self.base + self.height
    }
}

pub fn kind_name(k: u8) -> &'static str {
    const NAMES: [&str; KINDS] = [
        "bed", "nightstand", "table lamp", "wardrobe", "dresser", "desk", "chair", "bookshelf", "sofa", "armchair", "coffee table", "tv", "rug",
        "table", "counter", "stove", "fridge", "kitchen sink", "bath", "toilet", "basin", "floor lamp", "plant", "picture", "mirror", "shoe cabinet", "coat stand",
    ];
    NAMES[k as usize]
}

// The sizes the generator makes of each kind: wide (across the front), deep, high; the first row of a kind is its first choice. Those
// of this file and of worldlib's civic.rs and sites.rs. An edit file's `place` takes its limits and defaults from here
// (docs/design/edits.md, "Furniture"), and `editcheck` fails when a generated piece is outside them.
pub const SIZES: [(u8, f64, f64, f64); 101] = [
    (BED, 54.0, 70.0, 34.0), (BED, 46.0, 68.0, 34.0), (BED, 34.0, 64.0, 34.0), (BED, 30.0, 56.0, 34.0),
    (BED, 54.0, 70.0, 24.0), (BED, 46.0, 68.0, 24.0), (BED, 34.0, 64.0, 24.0), (BED, 30.0, 56.0, 24.0),
    (BED, 34.0, 68.0, 19.0),
    (NIGHTSTAND, 16.0, 15.0, 17.0),
    (TABLE_LAMP, 10.0, 10.0, 15.0),
    (WARDROBE, 52.0, 20.0, 62.0), (WARDROBE, 38.0, 20.0, 62.0), (WARDROBE, 28.0, 20.0, 62.0), (WARDROBE, 46.0, 22.0, 62.0),
    (WARDROBE, 44.0, 22.0, 60.0),
    (DRESSER, 40.0, 17.0, 25.0), (DRESSER, 44.0, 15.0, 25.0), (DRESSER, 34.0, 15.0, 25.0),
    (DESK, 40.0, 21.0, 25.0), (DESK, 80.0, 26.0, 26.0), (DESK, 68.0, 26.0, 26.0),
    (CHAIR, 15.0, 15.0, 30.0), (CHAIR, 15.0, 15.0, 25.0), (CHAIR, 16.0, 16.0, 31.0), (CHAIR, 20.0, 20.0, 33.0),
    (BOOKSHELF, 46.0, 12.0, 60.0), (BOOKSHELF, 30.0, 12.0, 60.0), (BOOKSHELF, 34.0, 12.0, 58.0),
    (BOOKSHELF, 46.0, 12.0, 44.0), (BOOKSHELF, 36.0, 12.0, 58.0), (BOOKSHELF, 30.0, 12.0, 44.0),
    (BOOKSHELF, 34.0, 12.0, 44.0), (BOOKSHELF, 48.0, 14.0, 55.0),
    (SOFA, 68.0, 30.0, 28.0), (SOFA, 54.0, 28.0, 28.0), (SOFA, 42.0, 26.0, 28.0), (SOFA, 68.0, 30.0, 25.0),
    (SOFA, 54.0, 28.0, 25.0), (SOFA, 42.0, 26.0, 25.0),
    (ARMCHAIR, 30.0, 28.0, 25.0), (ARMCHAIR, 30.0, 28.0, 28.0),
    (COFFEE_TABLE, 34.0, 20.0, 13.0),
    (TV, 40.0, 13.0, 36.0),
    (RUG, 100.0, 50.0, 1.0), (RUG, 92.0, 50.0, 1.0), (RUG, 80.0, 50.0, 1.0), (RUG, 76.0, 50.0, 1.0), (RUG, 78.0, 40.0, 1.0),
    (RUG, 70.0, 40.0, 1.0), (RUG, 58.0, 40.0, 1.0), (RUG, 54.0, 40.0, 1.0), (RUG, 44.0, 30.0, 1.0), (RUG, 106.0, 86.0, 1.0),
    (RUG, 82.0, 70.0, 1.0), (RUG, 90.0, 84.0, 1.0), (RUG, 66.0, 68.0, 1.0), (RUG, 74.0, 82.0, 1.0), (RUG, 50.0, 66.0, 1.0),
    (RUG, 98.0, 70.0, 1.0), (RUG, 84.0, 70.0, 1.0), (RUG, 72.0, 70.0, 1.0), (RUG, 68.0, 56.0, 1.0), (RUG, 54.0, 56.0, 1.0),
    (RUG, 42.0, 56.0, 1.0), (RUG, 48.0, 36.0, 1.0), (RUG, 32.0, 18.0, 1.0), (RUG, 22.0, 14.0, 1.0), (RUG, 28.0, 66.0, 1.0),
    (TABLE, 62.0, 34.0, 25.0), (TABLE, 46.0, 32.0, 25.0), (TABLE, 30.0, 30.0, 25.0), (TABLE, 44.0, 20.0, 24.0),
    (COUNTER, 24.0, 20.0, 30.0), (COUNTER, 22.0, 20.0, 30.0), (COUNTER, 30.0, 20.0, 30.0), (COUNTER, 14.0, 18.0, 30.0),
    (COUNTER, 24.0, 18.0, 25.0), (COUNTER, 80.0, 26.0, 26.0), (COUNTER, 68.0, 26.0, 27.0), (COUNTER, 120.0, 26.0, 27.0),
    (STOVE, 22.0, 20.0, 30.0),
    (FRIDGE, 22.0, 21.0, 58.0), (FRIDGE, 18.0, 19.0, 54.0),
    (SINK, 30.0, 20.0, 36.0),
    (BATH, 58.0, 28.0, 18.0), (BATH, 46.0, 25.0, 18.0),
    (TOILET, 17.0, 24.0, 25.0), (TOILET, 15.0, 21.0, 24.0),
    (BASIN, 24.0, 17.0, 28.0), (BASIN, 18.0, 13.0, 25.0),
    (FLOOR_LAMP, 14.0, 14.0, 52.0),
    (PLANT, 14.0, 14.0, 30.0), (PLANT, 15.0, 15.0, 34.0),
    (PICTURE, 28.0, 1.5, 17.0), (PICTURE, 22.0, 1.5, 17.0), (PICTURE, 34.0, 1.5, 17.0),
    (MIRROR, 24.0, 1.5, 20.0), (MIRROR, 18.0, 1.5, 20.0),
    (SHOE_CABINET, 32.0, 13.0, 19.0),
    (COAT_STAND, 12.0, 12.0, 54.0),
];

// The first choice of a kind: wide, deep, high.
pub fn first_size(kind: u8) -> [f64; 3] {
    for n in 0..SIZES.len() {
        if SIZES[n].0 == kind {
            return [SIZES[n].1, SIZES[n].2, SIZES[n].3];
        }
    }
    [0.0, 0.0, 0.0]
}

// The smallest and the largest of a kind: of wide (0), deep (1) or high (2).
pub fn size_limits(kind: u8, which: usize) -> (f64, f64) {
    let (mut lo, mut hi) = (1.0e9f64, 0.0f64);
    for n in 0..SIZES.len() {
        let s = SIZES[n];
        if s.0 == kind {
            let v = if which == 0 { s.1 } else if which == 1 { s.2 } else { s.3 };
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    (lo, hi)
}

// The kinds that can stand or hang above the floor, and where the file's stand if it says nothing.
pub fn may_rise(kind: u8) -> bool {
    kind == TABLE_LAMP || kind == PICTURE || kind == MIRROR
}

pub fn first_up(kind: u8) -> f64 {
    if kind == TABLE_LAMP {
        17.0
    } else if kind == PICTURE {
        40.0
    } else if kind == MIRROR {
        34.0
    } else {
        0.0
    }
}

// Does a piece of the kind stop a walker?
pub fn blocks(kind: u8) -> bool {
    kind != RUG && kind != PICTURE && kind != MIRROR && kind != TABLE_LAMP
}

// The colour seed of a house of the planner's, and of a piece in it, by its house's seed, storey, room and kind.
pub fn house_colour(seed: u32) -> u32 {
    mix(seed, 0x4655524e)
}

fn room_tint(seed: u32, k: usize, r: usize) -> u32 {
    mix(mix(seed, k as u32 + 1), (r as u32).wrapping_add(7))
}

pub fn piece_tint(seed: u32, k: usize, r: usize, kind: u8) -> u32 {
    mix(room_tint(seed, k, r), (kind as u32).wrapping_add(1000))
}

// Does `q` stand on `p` (a table lamp on its nightstand)? What hangs on a wall does not.
pub fn stands_on(q: &Piece, p: &Piece) -> bool {
    q.floor == p.floor && q.base > 0.0 && q.kind != PICTURE && q.kind != MIRROR && (q.base - p.top()).abs() < 0.5 && p.rect().has(q.x, q.y)
}

// The way a turn faces.
pub fn front_of(turn: u8) -> (f64, f64) {
    if turn == 0 {
        (0.0, 1.0)
    } else if turn == 1 {
        (1.0, 0.0)
    } else if turn == 2 {
        (0.0, -1.0)
    } else {
        (-1.0, 0.0)
    }
}

// The walls, holes and stairs of storey k of a house `w` wide and `d` deep.
pub fn floor_geo(plan: &HousePlan, w: f64, d: f64, k: usize) -> FloorGeo {
    let cell_x = w / (plan.cw as f64);
    let cell_y = d / (plan.ch as f64);
    let floor = &plan.floors[k];
    let mut walls: Vec<Wall> = Vec::new();
    walls.push(Wall { along_x: true, r: rect(0.0, 0.0, w, OUTER_T) });
    walls.push(Wall { along_x: true, r: rect(0.0, d - OUTER_T, w, d) });
    walls.push(Wall { along_x: false, r: rect(0.0, OUTER_T, OUTER_T, d - OUTER_T) });
    walls.push(Wall { along_x: false, r: rect(w - OUTER_T, OUTER_T, w, d - OUTER_T) });
    let ht = INNER_T * 0.5;
    for n in 0..floor.walls.len() {
        let q = floor.walls[n];
        let end = if q.along_i { plan.ch } else { plan.cw } as f64;
        if q.outer || q.at <= 0.01 || q.at >= end - 0.01 {
            continue;
        }
        if q.along_i {
            let y = q.at * cell_y;
            let lo = (q.from * cell_x - ht).max(OUTER_T);
            let hi = (q.to * cell_x + ht).min(w - OUTER_T);
            walls.push(Wall { along_x: true, r: rect(lo, y - ht, hi, y + ht) });
        } else {
            let x = q.at * cell_x;
            let lo = (q.from * cell_y - ht).max(OUTER_T);
            let hi = (q.to * cell_y + ht).min(d - OUTER_T);
            walls.push(Wall { along_x: false, r: rect(x - ht, lo, x + ht, hi) });
        }
    }
    let mut holes: Vec<Hole> = Vec::new();
    for n in 0..floor.openings.len() {
        let o = floor.openings[n];
        let end = if o.along_i { plan.ch } else { plan.cw } as f64;
        let mut side = -1;
        if o.at <= 0.01 {
            side = if o.along_i { 0 } else { 2 };
        } else if o.at >= end - 0.01 {
            side = if o.along_i { 1 } else { 3 };
        }
        // an outer door upstairs would be a drop: a window there
        let door = o.kind != OPEN_WINDOW && (side < 0 || k == 0);
        let line = if o.along_i { o.at * cell_y } else { o.at * cell_x };
        let (t0, t1) = if side == 0 || side == 2 {
            (line, line + OUTER_T)
        } else if side == 1 || side == 3 {
            (line - OUTER_T, line)
        } else {
            (line - ht, line + ht)
        };
        let along = if o.along_i { cell_x } else { cell_y };
        let mut lo = o.from * along;
        let mut hi = o.to * along;
        let mid = (lo + hi) * 0.5;
        if door && hi - lo < DOOR_MIN {
            lo = mid - DOOR_MIN * 0.5;
            hi = mid + DOOR_MIN * 0.5;
        }
        // between the faces of the crossing walls on either side
        let mut left = OUTER_T;
        let mut right = if o.along_i { w - OUTER_T } else { d - OUTER_T };
        for i in 0..walls.len() {
            let c = walls[i];
            if c.along_x == o.along_i {
                continue;
            }
            let (u0, u1, v0, v1) = if o.along_i { (c.r.x0, c.r.x1, c.r.y0, c.r.y1) } else { (c.r.y0, c.r.y1, c.r.x0, c.r.x1) };
            if v1 < t0 - 0.01 || v0 > t1 + 0.01 {
                continue;
            }
            let u = (u0 + u1) * 0.5;
            if u < mid {
                left = left.max(u1);
            } else {
                right = right.min(u0);
            }
        }
        if lo < left {
            hi += left - lo;
            lo = left;
        }
        if hi > right {
            lo -= hi - right;
            hi = right;
        }
        lo = lo.max(left);
        if hi - lo < 4.0 {
            continue;
        }
        holes.push(Hole { door: door, along_x: o.along_i, lo: lo, hi: hi, t0: t0, t1: t1, side: side, a: o.a, b: o.b });
    }
    let mut stairs: Vec<StairGeo> = Vec::new();
    for from in 0..plan.floors.len() {
        if from != k && from + 1 != k {
            continue;
        }
        for n in 0..plan.floors[from].stairs.len() {
            let s = plan.floors[from].stairs[n];
            let r = rect(s.rect[0] * cell_x, s.rect[1] * cell_y, s.rect[2] * cell_x, s.rect[3] * cell_y);
            let back = rect(r.x0, r.y0 - STAIR_ZONE, r.x1, r.y0);
            let front = rect(r.x0, r.y1, r.x1, r.y1 + STAIR_ZONE);
            let low = rect(r.x0 - STAIR_ZONE, r.y0, r.x0, r.y1);
            let high = rect(r.x1, r.y0, r.x1 + STAIR_ZONE, r.y1);
            // `up` is the way one climbs: the foot is at the other end
            let (foot, head) = if s.up == 0 {
                (front, back)
            } else if s.up == 1 {
                (low, high)
            } else if s.up == 2 {
                (back, front)
            } else {
                (high, low)
            };
            let head = if s.comes_back() { foot } else { head };
            stairs.push(StairGeo { r: r, foot: foot, head: head, from_here: from == k });
        }
    }
    FloorGeo { walls: walls, holes: holes, stairs: stairs }
}

// The free space a door asks for, on both sides of it.
pub fn door_zone(h: &Hole) -> Rect {
    if h.along_x {
        rect(h.lo - 2.0, h.t0 - DOOR_ZONE, h.hi + 2.0, h.t1 + DOOR_ZONE)
    } else {
        rect(h.t0 - DOOR_ZONE, h.lo - 2.0, h.t1 + DOOR_ZONE, h.hi + 2.0)
    }
}

// The floor under a window: the strip along its wall inside the house.
pub fn window_zone(h: &Hole) -> Rect {
    let (v0, v1) = (h.t0 - WINDOW_DEPTH, h.t1 + WINDOW_DEPTH);
    if h.along_x {
        rect(h.lo, v0, h.hi, v1)
    } else {
        rect(v0, h.lo, v1, h.hi)
    }
}

// A zone of a window or door made wider by `g` along its wall, and a little deeper: a cupboard on the next wall is not to stand into it.
fn beside_hole(z: &Rect, h: &Hole, g: f64) -> Rect {
    if h.along_x {
        rect(z.x0 - g, z.y0 - 7.0, z.x1 + g, z.y1 + 7.0)
    } else {
        rect(z.x0 - 7.0, z.y0 - g, z.x1 + 7.0, z.y1 + g)
    }
}

// The room of a point. The wall between two rooms stands half a cell beyond the boundary of their rectangles (houseplanner.rs), so the
// cells that say whose a point is are shifted by that half.
pub fn room_at(grid: &Vec<i32>, plan: &HousePlan, w: f64, d: f64, x: f64, y: f64) -> i32 {
    let i = ((x * (plan.cw as f64) / w - 0.5).floor() as i32).max(0).min(plan.cw - 1);
    let j = ((y * (plan.ch as f64) / d - 0.5).floor() as i32).max(0).min(plan.ch - 1);
    grid[(j * plan.cw + i) as usize]
}

// The room index of every cell of a storey.
pub fn cell_rooms(plan: &HousePlan, k: usize) -> Vec<i32> {
    let mut grid: Vec<i32> = vec![-1; (plan.cw * plan.ch) as usize];
    let rooms = &plan.floors[k].rooms;
    for r in 0..rooms.len() {
        for q in 0..rooms[r].rects.len() {
            let c = rooms[r].rects[q];
            for j in (c[1] as i32)..(c[3] as i32) {
                for i in (c[0] as i32)..(c[2] as i32) {
                    if i >= 0 && j >= 0 && i < plan.cw && j < plan.ch {
                        grid[(j * plan.cw + i) as usize] = r as i32;
                    }
                }
            }
        }
    }
    grid
}

// A face of a wall that one can put a back against.
#[derive(Clone, Copy)]
struct Face {
    turn: u8, // the way a piece against it faces
    at: f64,  // the face
    lo: f64,
    hi: f64,
}

// One room while it is being furnished.
struct Room {
    index: usize,
    floor: usize,
    kind: u8,
    bounds: Rect,
    area: f64,
    nx: usize,
    ny: usize,
    base: Vec<bool>,           // free for a body in the empty room
    ways: Vec<bool>,           // and to be got to from its doors and stairs
    open: Vec<bool>,           // and with the pieces placed so far
    goals: Vec<Vec<usize>>,    // grid points by door and stair: any one of a list will do
    group: Vec<usize>,         // for each goal, the first goal the empty room connects it with (a room may be in two parts)
    faces: Vec<Face>,
    pieces: Vec<Piece>,
    keep: Vec<Rect>,           // where the pieces placed so far are used
    near: (f64, f64),          // what LIKE_NEAR is near to
    seed: u32,
    draws: u32,
    house: u32,
}

impl Room {
    fn random(&mut self) -> f64 {
        self.draws = self.draws.wrapping_add(1);
        (mix(self.seed, self.draws) >> 8) as f64 / 16777216.0
    }

    fn point(&self, i: usize, j: usize) -> (f64, f64) {
        (self.bounds.x0 + (i as f64 + 0.5) * GRID, self.bounds.y0 + (j as f64 + 0.5) * GRID)
    }

    // The grid points within a rectangle.
    fn points_in(&self, r: &Rect, open: &Vec<bool>) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        let i0 = (((r.x0 - self.bounds.x0) / GRID).floor().max(0.0)) as usize;
        let j0 = (((r.y0 - self.bounds.y0) / GRID).floor().max(0.0)) as usize;
        for j in j0..self.ny {
            for i in i0..self.nx {
                let (x, y) = self.point(i, j);
                if x > r.x1 {
                    break;
                }
                if y <= r.y1 && r.has(x, y) && open[j * self.nx + i] {
                    out.push(j * self.nx + i);
                }
            }
        }
        out
    }

    // The points reached from the list `start`.
    fn flood(&self, open: &Vec<bool>, start: &Vec<usize>) -> Vec<bool> {
        let mut seen: Vec<bool> = vec![false; open.len()];
        let mut queue: Vec<usize> = Vec::new();
        for n in 0..start.len() {
            if open[start[n]] {
                seen[start[n]] = true;
                queue.push(start[n]);
            }
        }
        let mut head = 0;
        while head < queue.len() {
            let p = queue[head];
            head += 1;
            let i = p % self.nx;
            if i > 0 && open[p - 1] && !seen[p - 1] {
                seen[p - 1] = true;
                queue.push(p - 1);
            }
            if i + 1 < self.nx && open[p + 1] && !seen[p + 1] {
                seen[p + 1] = true;
                queue.push(p + 1);
            }
            if p >= self.nx && open[p - self.nx] && !seen[p - self.nx] {
                seen[p - self.nx] = true;
                queue.push(p - self.nx);
            }
            if p + self.nx < open.len() && open[p + self.nx] && !seen[p + self.nx] {
                seen[p + self.nx] = true;
                queue.push(p + self.nx);
            }
        }
        seen
    }

    // The open grid points that `p` takes from a body.
    fn covered(&self, p: &Piece) -> Vec<usize> {
        let r = p.rect();
        let near = self.points_in(&r.grown(PASS), &self.open);
        let mut out: Vec<usize> = Vec::new();
        for m in 0..near.len() {
            let (x, y) = self.point(near[m] % self.nx, near[m] / self.nx);
            if r.dist2(x, y) < PASS * PASS {
                out.push(near[m]);
            }
        }
        out
    }

    // Puts a piece into the room for good.
    fn place(&mut self, p: Piece) {
        if p.blocks {
            let gone = self.covered(&p);
            for m in 0..gone.len() {
                self.open[gone[m]] = false;
            }
        }
        self.pieces.push(p);
    }

    // Works `open` out again, after pieces were taken away.
    fn reopen(&mut self) {
        self.open = self.base.clone();
        for n in 0..self.pieces.len() {
            let p = self.pieces[n];
            if p.blocks {
                let gone = self.covered(&p);
                for m in 0..gone.len() {
                    self.open[gone[m]] = false;
                }
            }
        }
    }

    // Can one get from a door to some place in `r`?
    fn reached(&self, r: &Rect) -> bool {
        for first in 0..self.goals.len() {
            if self.group[first] == first {
                let seen = self.flood(&self.open, &self.goals[first]);
                if self.points_in(r, &seen).len() > 0 {
                    return true;
                }
            }
        }
        self.goals.len() == 0
    }

    // With `p` added: does every door still reach every other one and the stair, can one still get to where pieces are used and to all of
    // the open floor, and to one of the places in `either`, if there are any?
    fn walkable(&self, p: &Piece, zone: Option<Rect>, either: &Vec<Rect>) -> bool {
        if !p.blocks {
            return true;
        }
        let mut open = self.open.clone();
        let gone = self.covered(p);
        for m in 0..gone.len() {
            open[gone[m]] = false;
        }
        // every part of the room still in one piece, and everything in use reached from some door
        let mut used: Vec<bool> = vec![false; open.len()];
        for first in 0..self.goals.len() {
            if self.group[first] != first {
                continue;
            }
            let seen = self.flood(&open, &self.goals[first]);
            for g in first..self.goals.len() {
                if self.group[g] == first && !any_of(&seen, &self.goals[g]) {
                    return false;
                }
            }
            for n in 0..seen.len() {
                if seen[n] {
                    used[n] = true;
                }
            }
        }
        if self.goals.len() == 0 {
            return true;
        }
        let mut lost = 0;
        for n in 0..open.len() {
            if open[n] && self.ways[n] && !used[n] {
                lost += 1;
            }
        }
        if lost > LOST {
            return false;
        }
        let mut got = either.len() == 0;
        for n in 0..either.len() {
            got = got || self.points_in(&either[n], &used).len() > 0;
        }
        if !got {
            return false;
        }
        for n in 0..self.keep.len() + 1 {
            let z = if n < self.keep.len() {
                self.keep[n]
            } else {
                match zone {
                    Some(z) => z,
                    None => continue,
                }
            };
            if self.points_in(&z.grown(8.0), &used).len() == 0 {
                return false;
            }
        }
        true
    }
}

fn any_of(seen: &Vec<bool>, list: &Vec<usize>) -> bool {
    for n in 0..list.len() {
        if seen[list[n]] {
            return true;
        }
    }
    false
}

// What all rooms of a storey share.
struct Storey {
    geo: FloorGeo,
    cells: Vec<i32>,
    w: f64,
    d: f64,
}

// A piece of `wide` across its front and `deep` from back to front.
fn piece(room: &Room, kind: u8, x: f64, y: f64, turn: u8, wide: f64, deep: f64, height: f64) -> Piece {
    let (hx, hy) = if turn % 2 == 0 { (wide * 0.5, deep * 0.5) } else { (deep * 0.5, wide * 0.5) };
    Piece {
        kind: kind,
        floor: room.floor,
        room: room.index,
        x: x,
        y: y,
        hx: hx,
        hy: hy,
        base: 0.0,
        height: height,
        turn: turn,
        blocks: blocks(kind),
        house: room.house,
        tint: mix(room.seed, (kind as u32).wrapping_add(1000)),
        state: OF_SEED,
    }
}

// The strip of floor in front of a piece, `depth` deep.
fn front_zone(p: &Piece, depth: f64) -> Rect {
    let r = p.rect();
    if p.turn == 0 {
        rect(r.x0, r.y1, r.x1, r.y1 + depth)
    } else if p.turn == 1 {
        rect(r.x1, r.y0, r.x1 + depth, r.y1)
    } else if p.turn == 2 {
        rect(r.x0, r.y0 - depth, r.x1, r.y0)
    } else {
        rect(r.x0 - depth, r.y0, r.x0, r.y1)
    }
}

impl Storey {
    // Is the rectangle free of walls (and of the doors, stairs and, if `tall`, windows)?
    fn open_rect(&self, r: &Rect, gap: f64, tall: bool) -> bool {
        for i in 0..self.geo.walls.len() {
            if self.geo.walls[i].r.grown(gap).hits(r) {
                return false;
            }
        }
        for i in 0..self.geo.holes.len() {
            let h = &self.geo.holes[i];
            if h.door && door_zone(h).hits(r) {
                return false;
            }
            if !h.door && tall && window_zone(h).hits(r) {
                return false;
            }
        }
        for i in 0..self.geo.stairs.len() {
            let s = &self.geo.stairs[i];
            if s.r.grown(4.0).hits(r) || s.foot.hits(r) || s.head.hits(r) {
                return false;
            }
        }
        true
    }

    // May the piece stand there, the walking test aside? `zone`: where it is used, which must be free too.
    fn fits(&self, plan: &HousePlan, room: &Room, p: &Piece, zone: Option<Rect>) -> bool {
        let r = p.rect();
        // the middle and the corners, all in this room: a wall of the plan may stop a little short of the one it meets
        let at: [(f64, f64); 5] = [(p.x, p.y), (r.x0 + 0.5, r.y0 + 0.5), (r.x1 - 0.5, r.y0 + 0.5), (r.x1 - 0.5, r.y1 - 0.5), (r.x0 + 0.5, r.y1 - 0.5)];
        for i in 0..5 {
            if room_at(&self.cells, plan, self.w, self.d, at[i].0, at[i].1) != room.index as i32 {
                return false;
            }
        }
        // the outer faces of the outer walls look at nothing: the clamped cells of room_at would call that a room
        if r.x0 < OUTER_T || r.y0 < OUTER_T || r.x1 > self.w - OUTER_T || r.y1 > self.d - OUTER_T {
            return false;
        }
        let hung = p.kind == PICTURE || p.kind == MIRROR;
        if !self.open_rect(&r, if hung { 0.0 } else { WALL_GAP }, p.top() >= LOW) {
            return false;
        }
        // (a lamp may be beside a window)
        for i in 0..self.geo.holes.len() {
            let h = &self.geo.holes[i];
            if !h.door && p.top() >= LOW && p.kind != TABLE_LAMP && beside_hole(&window_zone(h), h, FRAME).hits(&r) {
                return false;
            }
        }
        if hung {
            for i in 0..self.geo.holes.len() {
                let h = &self.geo.holes[i];
                if beside_hole(&window_zone(h), h, SILL_OUT).hits(&r) {
                    return false;
                }
            }
        }
        for i in 0..room.pieces.len() {
            let q = &room.pieces[i];
            // a rug lies under what stands on it, but not under another rug
            if (p.kind == RUG) != (q.kind == RUG) {
                continue;
            }
            // nor is a lamp in the stand that it is on
            if stands_on(p, q) {
                continue;
            }
            // (what stands against a wall hides a picture behind it, though it does not touch it)
            let near = if hung != (q.kind == PICTURE || q.kind == MIRROR) { WALL_GAP } else { 0.0 };
            if q.rect().grown(near).hits(&r) && p.base < q.top() + 0.4 && q.base < p.top() + 0.4 {
                return false;
            }
        }
        if p.kind == PICTURE {
            for i in 0..room.pieces.len() {
                let q = &room.pieces[i];
                if q.kind == PICTURE && (q.x - p.x).abs() + (q.y - p.y).abs() < 90.0 {
                    return false;
                }
            }
        }
        if p.blocks {
            for i in 0..room.keep.len() {
                if room.keep[i].hits(&r) {
                    return false;
                }
            }
        }
        if let Some(z) = zone {
            if room_at(&self.cells, plan, self.w, self.d, (z.x0 + z.x1) * 0.5, (z.y0 + z.y1) * 0.5) != room.index as i32 {
                return false;
            }
            for i in 0..self.geo.walls.len() {
                if self.geo.walls[i].r.hits(&z) {
                    return false;
                }
            }
            for i in 0..self.geo.stairs.len() {
                if self.geo.stairs[i].r.hits(&z) {
                    return false;
                }
            }
            for i in 0..room.pieces.len() {
                let q = &room.pieces[i];
                if q.blocks && q.rect().hits(&z) {
                    return false;
                }
            }
        }
        true
    }

    // Is there wall behind all of a piece's back?
    fn backed(&self, p: &Piece) -> bool {
        for k in 0..2 {
            let s = if k == 0 { -0.45 } else { 0.45 };
            let (x, y) = beside(p, width_of(p) * s, -depth_of(p) * 0.5 - WALL_GAP - 2.0);
            let mut wall = false;
            for i in 0..self.geo.walls.len() {
                wall = wall || self.geo.walls[i].r.has(x, y);
            }
            if !wall {
                return false;
            }
        }
        true
    }

    // How far one can see ahead of a piece's front before a wall.
    fn ahead(&self, p: &Piece) -> f64 {
        let (dx, dy) = front_of(p.turn);
        let mut s = if p.turn % 2 == 0 { p.hy } else { p.hx };
        let start = s;
        while s < 500.0 {
            let (x, y) = (p.x + dx * s, p.y + dy * s);
            for i in 0..self.geo.walls.len() {
                if self.geo.walls[i].r.has(x, y) {
                    return s - start;
                }
            }
            s += 6.0;
        }
        s - start
    }

    // The distance to the nearest door's middle.
    fn from_doors(&self, x: f64, y: f64) -> f64 {
        let mut best = 400.0f64;
        for i in 0..self.geo.holes.len() {
            let h = &self.geo.holes[i];
            if h.door {
                let u = (h.lo + h.hi) * 0.5;
                let v = (h.t0 + h.t1) * 0.5;
                let (hx, hy) = if h.along_x { (u, v) } else { (v, u) };
                let dist = ((x - hx) * (x - hx) + (y - hy) * (y - hy)).sqrt();
                best = best.min(dist);
            }
        }
        best
    }

    // How many of the two ends of a piece touch something (a corner, a neighbour): tidy rooms have no odd slits.
    fn snug(&self, room: &Room, p: &Piece) -> f64 {
        let (dx, dy) = front_of(p.turn);
        let (sx, sy) = (dy.abs(), dx.abs());
        let half = p.hx * sx + p.hy * sy;
        let mut n = 0.0;
        for k in 0..2 {
            let s = if k == 0 { -1.0 } else { 1.0 };
            let x = p.x + sx * s * (half + 7.0);
            let y = p.y + sy * s * (half + 7.0);
            let mut hit = false;
            for i in 0..self.geo.walls.len() {
                if self.geo.walls[i].r.has(x, y) {
                    hit = true;
                }
            }
            for i in 0..room.pieces.len() {
                let q = &room.pieces[i];
                if q.blocks && q.rect().has(x, y) {
                    hit = true;
                }
            }
            if hit {
                n += 1.0;
            }
        }
        n
    }
}

// The places against the walls for a piece `wide` by `deep`: centre and turn.
fn wall_spots(room: &Room, wide: f64, deep: f64, gap: f64) -> Vec<(f64, f64, u8)> {
    let mut out: Vec<(f64, f64, u8)> = Vec::new();
    for n in 0..room.faces.len() {
        let f = room.faces[n];
        let (dx, dy) = front_of(f.turn);
        let lo = f.lo + wide * 0.5 + 0.2;
        let hi = f.hi - wide * 0.5 - 0.2;
        if hi < lo {
            continue;
        }
        let count = ((hi - lo) / 5.0).floor() as i32 + 2;
        for k in 0..count {
            // from both ends inwards, so that a corner is met exactly
            let u = if k % 2 == 0 { lo + (k / 2) as f64 * 10.0 } else { hi - (k / 2) as f64 * 10.0 };
            let u = u.max(lo).min(hi);
            let v = f.at + (dx + dy) * (gap + deep * 0.5 + 0.05);
            if f.turn % 2 == 0 {
                out.push((u, v, f.turn));
            } else {
                out.push((v, u, f.turn));
            }
        }
    }
    out
}

// Keeps the best of the candidates that also pass the walking test, and adds it to the room. `zone`: depth of the free strip in front.
fn take(room: &mut Room, list: &mut Vec<(f64, Piece)>, zone: f64) -> Option<Piece> {
    let none: Vec<Rect> = Vec::new();
    for _tries in 0..16 {
        if list.len() == 0 {
            return None;
        }
        let mut best = 0;
        for i in 1..list.len() {
            if list[i].0 > list[best].0 {
                best = i;
            }
        }
        let p = list[best].1;
        let z = if zone > 0.0 { Some(front_zone(&p, zone)) } else { None };
        if room.walkable(&p, z, &none) {
            room.place(p);
            if let Some(z) = z {
                room.keep.push(z);
            }
            return Some(p);
        }
        // drop it and its near neighbours, which would fail alike
        let mut rest: Vec<(f64, Piece)> = Vec::new();
        for i in 0..list.len() {
            let q = list[i].1;
            if q.turn != p.turn || (q.x - p.x).abs() + (q.y - p.y).abs() > 9.0 {
                rest.push(list[i]);
            }
        }
        *list = rest;
    }
    None
}

const LIKE_CORNER: u8 = 0; // wardrobes, shelves, fridges, lamps: in a corner or beside a neighbour
const LIKE_QUIET: u8 = 1; // beds, sofas: far from the doors, much room ahead, away from corners
const LIKE_WINDOW: u8 = 2; // desks: under a window
const LIKE_FAR: u8 = 3; // toilets, baths: far from the door, in a corner
const LIKE_NEAR: u8 = 4; // what belongs to something: as close to Room::near as it goes
const LIKE_ROW: u8 = 5; // shelves side by side: where the wall is free for more of them

// The best place against a wall.
fn against_wall(st: &Storey, plan: &HousePlan, room: &mut Room, kind: u8, wide: f64, deep: f64, height: f64, like: u8, zone: f64) -> Option<Piece> {
    let gap = if kind == PICTURE || kind == MIRROR { HUNG_GAP } else { WALL_GAP };
    let spots = wall_spots(room, wide, deep, gap);
    let mut list: Vec<(f64, Piece)> = Vec::new();
    for n in 0..spots.len() {
        let (x, y, turn) = spots[n];
        let p = piece(room, kind, x, y, turn, wide, deep, height);
        let z = if zone > 0.0 { Some(front_zone(&p, zone)) } else { None };
        if !st.fits(plan, room, &p, z) {
            continue;
        }
        let mut score = room.random() * 12.0;
        if kind == ARMCHAIR {
            // one to read in, away from the others
            for i in 0..room.pieces.len() {
                let q = &room.pieces[i];
                if (q.kind == ARMCHAIR || q.kind == SOFA) && q.rect().grown(60.0).hits(&p.rect()) {
                    score -= 50.0;
                }
            }
        }
        if like == LIKE_CORNER {
            score += st.snug(room, &p) * 30.0;
        } else if like == LIKE_QUIET {
            score += st.from_doors(x, y) * 0.15 + st.ahead(&p).min(170.0) * 0.5 - st.snug(room, &p) * 8.0;
        } else if like == LIKE_WINDOW {
            let back = front_zone(&p, -6.0);
            for i in 0..st.geo.holes.len() {
                if !st.geo.holes[i].door && window_zone(&st.geo.holes[i]).hits(&back) {
                    score += 40.0;
                }
            }
            score += st.snug(room, &p) * 10.0;
        } else if like == LIKE_NEAR {
            score += st.snug(room, &p) * 12.0 - ((x - room.near.0) * (x - room.near.0) + (y - room.near.1) * (y - room.near.1)).sqrt();
        } else if like == LIKE_ROW {
            score += st.snug(room, &p) * 20.0;
            for k in 0..2 {
                let s = if k == 0 { -1.0 } else { 1.0 };
                for m in 1..3 {
                    let (ax, ay) = beside(&p, s * (m as f64) * (wide + 0.6), 0.0);
                    let next = piece(room, kind, ax, ay, turn, wide, deep, height);
                    if !st.backed(&next) || !st.fits(plan, room, &next, None) {
                        break;
                    }
                    score += 14.0;
                }
            }
        } else {
            score += st.from_doors(x, y) * 0.2 + st.snug(room, &p) * 20.0;
        }
        list.push((score, p));
    }
    take(room, &mut list, zone)
}

// A piece at a given spot, if it may stand there.
fn put(st: &Storey, plan: &HousePlan, room: &mut Room, p: Piece) -> bool {
    if !st.fits(plan, room, &p, None) || !room.walkable(&p, None, &Vec::new()) {
        return false;
    }
    room.place(p);
    true
}

// A point beside `p`: `side` along its width (to the piece's own right is positive), `fwd` out of its front.
fn beside(p: &Piece, side: f64, fwd: f64) -> (f64, f64) {
    let (fx, fy) = front_of(p.turn);
    (p.x + fy * side + fx * fwd, p.y - fx * side + fy * fwd)
}

fn width_of(p: &Piece) -> f64 {
    if p.turn % 2 == 0 {
        p.hx * 2.0
    } else {
        p.hy * 2.0
    }
}

fn depth_of(p: &Piece) -> f64 {
    if p.turn % 2 == 0 {
        p.hy * 2.0
    } else {
        p.hx * 2.0
    }
}

// A rug under or before something: the largest of the sizes that lies clear.
fn rug(st: &Storey, plan: &HousePlan, room: &mut Room, x: f64, y: f64, turn: u8, sizes: &[(f64, f64)]) {
    for n in 0..sizes.len() {
        let p = piece(room, RUG, x, y, turn, sizes[n].0, sizes[n].1, 1.0);
        if put(st, plan, room, p) {
            return;
        }
    }
}

// How a room was before a group was tried in it: a group that does not come to anything goes again.
fn undo(room: &mut Room, pieces: usize, keep: usize) {
    while room.pieces.len() > pieces {
        room.pieces.pop();
    }
    while room.keep.len() > keep {
        room.keep.pop();
    }
    room.reopen();
}

// A piece at a given spot with the strip before it (or behind it, for a chair: to pull it out) free for good.
fn put_used(st: &Storey, plan: &HousePlan, room: &mut Room, p: Piece, zone: Rect) -> bool {
    if !st.fits(plan, room, &p, Some(zone)) || !room.walkable(&p, Some(zone), &Vec::new()) {
        return false;
    }
    room.place(p);
    room.keep.push(zone);
    true
}

// The strip behind a chair, where one stands who pulls it out.
fn behind(p: &Piece) -> Rect {
    let mut q = *p;
    q.turn = (p.turn + 2) % 4;
    front_zone(&q, 20.0)
}

// A picture on a wall, over the piece `under` if there is one and the wall is free.
fn picture(st: &Storey, plan: &HousePlan, room: &mut Room, under: Option<Piece>) {
    let wide = 22.0 + room.random() * 12.0;
    // (a sofa may stand out on the floor)
    let behind = match under {
        Some(u) => st.backed(&u),
        None => false,
    };
    if let (Some(u), true) = (under, behind) {
        let (x, y) = beside(&u, 0.0, -depth_of(&u) * 0.5 - WALL_GAP + 1.3);
        let mut p = piece(room, PICTURE, x, y, u.turn, wide, 1.5, 17.0);
        p.base = 40.0;
        if put(st, plan, room, p) {
            return;
        }
    }
    let spots = wall_spots(room, wide, 1.5, HUNG_GAP);
    let mut list: Vec<(f64, Piece)> = Vec::new();
    for n in 0..spots.len() {
        let (x, y, turn) = spots[n];
        let mut p = piece(room, PICTURE, x, y, turn, wide, 1.5, 17.0);
        p.base = 36.0;
        // with some bare wall on both sides: not in a corner, nor squeezed in beside a cupboard or a window
        let mut wider = piece(room, PICTURE, x, y, turn, wide + 24.0, 1.5, 17.0);
        wider.base = 36.0;
        if st.fits(plan, room, &wider, None) {
            let score = room.random() * 100.0;
            list.push((score, p));
        }
    }
    take(room, &mut list, 0.0);
}

// A mirror over a low piece.
fn mirror(st: &Storey, plan: &HousePlan, room: &mut Room, under: &Piece) {
    let (x, y) = beside(under, 0.0, -depth_of(under) * 0.5 - WALL_GAP + 1.3);
    let mut m = piece(room, MIRROR, x, y, under.turn, width_of(under).min(24.0), 1.5, 20.0);
    m.base = 34.0;
    put(st, plan, room, m);
}

// Against a wall, as near as it goes to (x, y).
fn near_wall(st: &Storey, plan: &HousePlan, room: &mut Room, kind: u8, wide: f64, deep: f64, height: f64, x: f64, y: f64, zone: f64) -> Option<Piece> {
    room.near = (x, y);
    against_wall(st, plan, room, kind, wide, deep, height, LIKE_NEAR, zone)
}

// Up to `count` of the same side by side along one wall. Returns the first.
fn row(st: &Storey, plan: &HousePlan, room: &mut Room, kind: u8, wide: f64, deep: f64, height: f64, count: usize) -> Option<Piece> {
    let first = match against_wall(st, plan, room, kind, wide, deep, height, LIKE_ROW, 26.0) {
        Some(p) => p,
        None => return None,
    };
    let mut n = 1;
    for side in 0..2 {
        let s = if side == 0 { -1.0 } else { 1.0 };
        let mut k = 1;
        while n < count {
            let (x, y) = beside(&first, s * (k as f64) * (wide + 0.6), 0.0);
            let p = piece(room, kind, x, y, first.turn, wide, deep, height);
            if !st.backed(&p) || !put_used(st, plan, room, p, front_zone(&p, 26.0)) {
                break;
            }
            n += 1;
            k += 1;
        }
    }
    Some(first)
}

// What a room with floor to spare gets besides its own group: each a corner for one use.
const NOOK: u8 = 0;    // an armchair with a lamp and a small table
const LIBRARY: u8 = 1; // shelves side by side
const STUDY: u8 = 2;   // a desk with its chair, and shelves by it
const PAIR: u8 = 3;    // two armchairs with a table between them, by a window if there is one
const GAMES: u8 = 4;   // a table with chairs
const CHEST: u8 = 5;   // a chest of drawers with a mirror
const GREEN: u8 = 6;   // a plant and a picture
const ROBES: u8 = 7;   // wardrobes side by side

fn corner(st: &Storey, plan: &HousePlan, room: &mut Room, what: u8) -> bool {
    if what == NOOK {
        let a = match against_wall(st, plan, room, ARMCHAIR, 30.0, 28.0, 25.0, LIKE_CORNER, 24.0) {
            Some(a) => a,
            None => return false,
        };
        let first = if room.random() < 0.5 { -1.0 } else { 1.0 };
        let (x, y) = beside(&a, first * 25.0, -5.0);
        let p = piece(room, FLOOR_LAMP, x, y, a.turn, 14.0, 14.0, 52.0);
        let lit = put(st, plan, room, p);
        let (x, y) = beside(&a, -first * 25.0, -5.0);
        if lit {
            let p = piece(room, NIGHTSTAND, x, y, a.turn, 16.0, 15.0, 17.0);
            if put(st, plan, room, p) {
                let mut l = piece(room, TABLE_LAMP, x, y, a.turn, 10.0, 10.0, 15.0);
                l.base = 17.0;
                put(st, plan, room, l);
            }
        } else {
            let p = piece(room, FLOOR_LAMP, x, y, a.turn, 14.0, 14.0, 52.0);
            put(st, plan, room, p);
        }
        near_wall(st, plan, room, BOOKSHELF, 34.0, 12.0, 58.0, a.x, a.y, 24.0);
        return true;
    }
    if what == LIBRARY {
        return row(st, plan, room, BOOKSHELF, 40.0, 12.0, 60.0, 3).is_some();
    }
    if what == STUDY {
        return desk(st, plan, room);
    }
    if what == PAIR {
        return pair(st, plan, room);
    }
    if what == GAMES {
        return dining(st, plan, room, 1);
    }
    if what == CHEST {
        if let Some(d) = against_wall(st, plan, room, DRESSER, 42.0, 17.0, 25.0, LIKE_QUIET, 24.0) {
            mirror(st, plan, room, &d);
            return true;
        }
        return false;
    }
    if what == ROBES {
        return row(st, plan, room, WARDROBE, 38.0, 20.0, 62.0, 2).is_some();
    }
    let green = against_wall(st, plan, room, PLANT, 15.0, 15.0, 34.0, LIKE_CORNER, 0.0).is_some();
    picture(st, plan, room, None);
    green
}

// One more use for every so much floor beyond `from`, in the order of the list, over again if it has to be.
fn corners(st: &Storey, plan: &HousePlan, room: &mut Room, from: f64, list: &[u8]) {
    let want = ((room.area - from) / 15000.0).ceil().max(0.0).min(7.0) as i32;
    let mut done = 0;
    for n in 0..list.len() * 2 {
        if done >= want {
            return;
        }
        if corner(st, plan, room, list[n % list.len()]) {
            done += 1;
        }
    }
}

// The places on open floor for something `wide` by `deep` and 25 high, with a score that grows with the room round it.
fn floor_spots(st: &Storey, plan: &HousePlan, room: &mut Room, wide: f64, deep: f64) -> Vec<(f64, Piece)> {
    let mut list: Vec<(f64, Piece)> = Vec::new();
    let mut y = room.bounds.y0 + 8.0;
    while y < room.bounds.y1 {
        let mut x = room.bounds.x0 + 8.0;
        while x < room.bounds.x1 {
            for turn in 0..2 {
                let p = piece(room, TABLE, x, y, turn as u8, wide, deep, 25.0);
                if st.fits(plan, room, &p, None) {
                    let mut score = room.random() * 20.0;
                    if st.open_rect(&p.rect().grown(30.0), 0.0, false) {
                        score += 30.0;
                    }
                    // and clear of what other groups there are
                    for i in 0..room.pieces.len() {
                        if room.pieces[i].blocks && room.pieces[i].rect().grown(34.0).hits(&p.rect()) {
                            score -= 25.0;
                        }
                    }
                    list.push((score, p));
                }
            }
            x += 10.0;
        }
        y += 10.0;
    }
    list
}

// Two armchairs that face each other over a low table.
fn pair(st: &Storey, plan: &HousePlan, room: &mut Room) -> bool {
    let mut list = floor_spots(st, plan, room, 100.0, 34.0);
    for n in 0..list.len() {
        let p = list[n].1;
        let mut near = 0.0f64;
        for i in 0..st.geo.holes.len() {
            let h = &st.geo.holes[i];
            if !h.door && window_zone(h).grown(50.0).hits(&p.rect()) {
                near = 40.0;
            }
        }
        list[n].0 += near + st.from_doors(p.x, p.y) * 0.1;
    }
    let (pieces, keep) = (room.pieces.len(), room.keep.len());
    let all = match take(room, &mut list, 0.0) {
        Some(p) => p,
        None => return false,
    };
    // (the whole of it was only tried for size)
    undo(room, pieces, keep);
    let t = piece(room, COFFEE_TABLE, all.x, all.y, all.turn, 34.0, 20.0, 13.0);
    let mut good = put(st, plan, room, t);
    for k in 0..2 {
        let s = if k == 0 { -1.0 } else { 1.0 };
        let (x, y) = beside(&t, s * 36.0, 0.0);
        let turn = if s < 0.0 { (t.turn + 1) % 4 } else { (t.turn + 3) % 4 };
        let a = piece(room, ARMCHAIR, x, y, turn, 30.0, 28.0, 25.0);
        good = good && put(st, plan, room, a);
    }
    if !good {
        undo(room, pieces, keep);
        return false;
    }
    rug(st, plan, room, t.x, t.y, t.turn, &[(106.0, 62.0), (100.0, 50.0), (60.0, 40.0)]);
    true
}

// A stand on each side of the bed's head where there is room, a lamp on one.
fn nightstands(st: &Storey, plan: &HousePlan, room: &mut Room, b: Piece) {
    let mut lamp = false;
    for k in 0..2 {
        let s = if k == 0 { -1.0 } else { 1.0 };
        let (x, y) = beside(&b, s * (width_of(&b) * 0.5 + 9.0), -depth_of(&b) * 0.5 + 8.0);
        let p = piece(room, NIGHTSTAND, x, y, b.turn, 16.0, 15.0, 17.0);
        if put(st, plan, room, p) && !lamp {
            let mut l = piece(room, TABLE_LAMP, x, y, b.turn, 10.0, 10.0, 15.0);
            l.base = 17.0;
            lamp = put(st, plan, room, l);
        }
    }
}

// The floor along a bed's two long sides, below the stands, where one gets in: those with nothing on them.
fn bedsides(st: &Storey, plan: &HousePlan, room: &Room, b: &Piece) -> Vec<Rect> {
    let mut out: Vec<Rect> = Vec::new();
    for k in 0..2 {
        let s = if k == 0 { -1.0 } else { 1.0 };
        let (x, y) = beside(b, s * (width_of(b) * 0.5 + 15.0), 7.0);
        let r = piece(room, RUG, x, y, b.turn, 29.0, depth_of(b) * 0.5, 1.0).rect();
        let mut free = room_at(&st.cells, plan, st.w, st.d, x, y) == room.index as i32;
        for i in 0..st.geo.walls.len() {
            free = free && !st.geo.walls[i].r.hits(&r);
        }
        for i in 0..st.geo.stairs.len() {
            free = free && !st.geo.stairs[i].r.hits(&r);
        }
        for i in 0..room.pieces.len() {
            free = free && !(room.pieces[i].blocks && room.pieces[i].rect().hits(&r));
        }
        if free {
            out.push(r);
        }
    }
    out
}

// The best of a list of beds that leaves the way to one of its long sides, which then stays free.
fn take_bed(st: &Storey, plan: &HousePlan, room: &mut Room, list: &mut Vec<(f64, Piece)>) -> Option<Piece> {
    for _tries in 0..16 {
        if list.len() == 0 {
            return None;
        }
        let mut best = 0;
        for i in 1..list.len() {
            if list[i].0 > list[best].0 {
                best = i;
            }
        }
        let p = list[best].1;
        let sides = bedsides(st, plan, room, &p);
        if sides.len() > 0 && room.walkable(&p, None, &sides) {
            room.place(p);
            for n in 0..sides.len() {
                // (both, if both can be got to)
                if room.reached(&sides[n]) {
                    room.keep.push(sides[n]);
                }
            }
            return Some(p);
        }
        let mut rest: Vec<(f64, Piece)> = Vec::new();
        for i in 0..list.len() {
            let q = list[i].1;
            if q.turn != p.turn || (q.x - p.x).abs() + (q.y - p.y).abs() > 9.0 {
                rest.push(list[i]);
            }
        }
        *list = rest;
    }
    None
}

// A bed, from size `first` of the list down; beside `twin`, if there is one, and the same way round.
fn place_bed(st: &Storey, plan: &HousePlan, room: &mut Room, first: usize, twin: Option<Piece>) -> Option<Piece> {
    // head against a wall, largest first; one long side has to stay free to get in by
    let beds: [(f64, f64); 4] = [(54.0, 70.0), (46.0, 68.0), (34.0, 64.0), (30.0, 56.0)];
    let mut bed: Option<Piece> = None;
    for n in first..beds.len() {
        let (wide, long) = beds[n];
        let spots = wall_spots(room, wide, long, WALL_GAP);
        let mut list: Vec<(f64, Piece)> = Vec::new();
        for m in 0..spots.len() {
            let (x, y, turn) = spots[m];
            let mut p = piece(room, BED, x, y, turn, wide, long, 34.0);
            if !st.fits(plan, room, &p, None) {
                p.height = 24.0; // a low headboard goes under a window
                if !st.fits(plan, room, &p, None) {
                    continue;
                }
            }
            let sides = bedsides(st, plan, room, &p).len() as f64;
            if sides == 0.0 {
                continue;
            }
            let mut score = sides * 45.0 + p.height + st.from_doors(x, y) * 0.2 + st.ahead(&p).min(120.0) * 0.3 + room.random() * 12.0;
            if let Some(t) = twin {
                // (across the other's foot it would look dropped there)
                if turn != t.turn && t.rect().grown(44.0).hits(&p.rect()) {
                    continue;
                }
                score -= (x - t.x).abs() + (y - t.y).abs();
                if turn == t.turn {
                    score += 60.0;
                }
            }
            list.push((score, p));
        }
        bed = take_bed(st, plan, room, &mut list);
        if bed.is_some() {
            break;
        }
    }
    if bed.is_none() && twin.is_none() {
        // no room to head it against a wall: along one
        let spots = wall_spots(room, 56.0, 30.0, WALL_GAP);
        let mut list: Vec<(f64, Piece)> = Vec::new();
        for m in 0..spots.len() {
            let (x, y, turn) = spots[m];
            let p = piece(room, BED, x, y, (turn + 1) % 4, 30.0, 56.0, 24.0);
            if st.fits(plan, room, &p, None) {
                let score = st.from_doors(x, y) * 0.2 + st.snug(room, &p) * 20.0;
                list.push((score, p));
            }
        }
        bed = take_bed(st, plan, room, &mut list);
    }
    bed
}

fn bedroom(st: &Storey, plan: &HousePlan, room: &mut Room) {
    // children share a room now and then: two single beds side by side
    let shared = room.area > 30000.0 && room.random() < 0.3;
    let bed = place_bed(st, plan, room, if room.area < 26000.0 || shared { 2 } else { 0 }, None);
    if let Some(b) = bed {
        nightstands(st, plan, room, b);
        if shared {
            if let Some(second) = place_bed(st, plan, room, 2, bed) {
                nightstands(st, plan, room, second);
            }
        }
    }
    // the clothes together: the wardrobe, and the drawers by it with a mirror over them
    let robes: [f64; 3] = [52.0, 38.0, 28.0];
    let mut robe: Option<Piece> = None;
    for n in 0..robes.len() {
        robe = against_wall(st, plan, room, WARDROBE, robes[n], 20.0, 62.0, LIKE_CORNER, 26.0);
        if robe.is_some() {
            break;
        }
    }
    if room.area > 26000.0 {
        if let Some(r) = robe {
            if let Some(d) = near_wall(st, plan, room, DRESSER, 40.0, 17.0, 25.0, r.x, r.y, 24.0) {
                mirror(st, plan, room, &d);
            }
        }
    }
    if room.area > 20000.0 {
        desk(st, plan, room);
    }
    if let Some(b) = bed {
        let (x, y) = beside(&b, 0.0, depth_of(&b) * 0.3);
        rug(st, plan, room, x, y, b.turn, &[(width_of(&b) + 46.0, 50.0), (width_of(&b) + 24.0, 40.0), (44.0, 30.0)]);
        picture(st, plan, room, Some(b));
    }
    corners(st, plan, room, 36000.0, &[NOOK, GREEN, ROBES, PAIR, LIBRARY, CHEST]);
    picture(st, plan, room, None);
}

// A desk with its chair, under a window if one is free, and shelves by it. Returns whether it stands.
fn desk(st: &Storey, plan: &HousePlan, room: &mut Room) -> bool {
    let (pieces, keep) = (room.pieces.len(), room.keep.len());
    // the chair is part of the desk's need for room: its strip has to be free before the desk stands
    let d = match against_wall(st, plan, room, DESK, 40.0, 21.0, 25.0, LIKE_WINDOW, 36.0) {
        Some(d) => d,
        None => return false,
    };
    room.keep.pop();
    let (x, y) = beside(&d, 0.0, depth_of(&d) * 0.5 + 8.5);
    let c = piece(room, CHAIR, x, y, (d.turn + 2) % 4, 15.0, 15.0, 30.0);
    let low = piece(room, CHAIR, x, y, (d.turn + 2) % 4, 15.0, 15.0, 25.0);
    if !put_used(st, plan, room, c, behind(&c)) && !put_used(st, plan, room, low, behind(&low)) {
        undo(room, pieces, keep);
        return false;
    }
    if room.area > 30000.0 {
        near_wall(st, plan, room, BOOKSHELF, 36.0, 12.0, 58.0, d.x, d.y, 24.0);
    }
    true
}

// A table with chairs on open floor, from size `first` of the list down. Returns whether it stands.
fn dining(st: &Storey, plan: &HousePlan, room: &mut Room, first: usize) -> bool {
    let tables: [(f64, f64, i32); 3] = [(62.0, 34.0, 6), (46.0, 32.0, 4), (30.0, 30.0, 2)];
    for n in first..tables.len() {
        let (wide, deep, seats) = tables[n];
        // room for the chairs on both sides, and to pull them out
        let mut list = floor_spots(st, plan, room, wide + 2.0, deep + if n < 2 { 66.0 } else { 36.0 });
        for m in 0..list.len() {
            let p = list[m].1;
            let cx = (room.bounds.x0 + room.bounds.x1) * 0.5;
            let cy = (room.bounds.y0 + room.bounds.y1) * 0.5;
            list[m].0 -= ((p.x - cx).abs() + (p.y - cy).abs()) * 0.1;
            list[m].1 = piece(room, TABLE, p.x, p.y, p.turn, wide, deep, 25.0);
        }
        let (pieces, keep) = (room.pieces.len(), room.keep.len());
        if let Some(t) = take(room, &mut list, 0.0) {
            let mut seated = 0;
            let long = width_of(&t);
            let across = depth_of(&t);
            let per_side = if seats == 6 { 2 } else { 1 };
            for side in 0..2 {
                let s = if side == 0 { -1.0 } else { 1.0 };
                for k in 0..per_side {
                    let u = if per_side == 2 { (k as f64 - 0.5) * long * 0.5 } else { 0.0 };
                    let (x, y) = beside(&t, u, s * (across * 0.5 + 8.5));
                    let turn = if s < 0.0 { t.turn } else { (t.turn + 2) % 4 };
                    let c = piece(room, CHAIR, x, y, turn, 15.0, 15.0, 30.0);
                    if seated < seats && put_used(st, plan, room, c, behind(&c)) {
                        seated += 1;
                    }
                }
            }
            for side in 0..2 {
                let s = if side == 0 { -1.0 } else { 1.0 };
                let (x, y) = beside(&t, s * (long * 0.5 + 8.5), 0.0);
                let turn = if s < 0.0 { (t.turn + 1) % 4 } else { (t.turn + 3) % 4 };
                let c = piece(room, CHAIR, x, y, turn, 15.0, 15.0, 30.0);
                if seated < seats && put_used(st, plan, room, c, behind(&c)) {
                    seated += 1;
                }
            }
            if seated >= 2 && (n == 2 || seated * 2 > seats) {
                rug(st, plan, room, t.x, t.y, t.turn, &[(long + 44.0, across + 52.0), (long + 20.0, across + 36.0)]);
                return true;
            }
            // a table too few can sit at goes again, with its chairs
            undo(room, pieces, keep);
        }
    }
    false
}

// The sideboard for the plates of the table that was placed last, with a picture over it.
fn sideboard(st: &Storey, plan: &HousePlan, room: &mut Room) {
    let mut at: Option<(f64, f64)> = None;
    for n in 0..room.pieces.len() {
        if room.pieces[n].kind == TABLE {
            at = Some((room.pieces[n].x, room.pieces[n].y));
        }
    }
    if let Some((x, y)) = at {
        if let Some(d) = near_wall(st, plan, room, DRESSER, 44.0, 16.0, 25.0, x, y, 24.0) {
            picture(st, plan, room, Some(d));
        }
    }
}

const SOFAS: [(f64, f64); 3] = [(68.0, 30.0), (54.0, 28.0), (42.0, 26.0)];

// A tv and the sofa that looks at it, close enough to watch: across the room with its back to the wall, or in a deep room out on the
// floor with a way behind it.
fn sofa_and_tv(st: &Storey, plan: &HousePlan, room: &mut Room) -> Option<Piece> {
    for n in 0..SOFAS.len() {
        let (wide, deep) = SOFAS[n];
        let spots = wall_spots(room, 40.0, 13.0, WALL_GAP);
        let mut list: Vec<(f64, Piece, Piece)> = Vec::new();
        for m in 0..spots.len() {
            let (x, y, turn) = spots[m];
            let tv = piece(room, TV, x, y, turn, 40.0, 13.0, 36.0);
            if !st.fits(plan, room, &tv, Some(front_zone(&tv, 40.0))) {
                continue;
            }
            let most = st.ahead(&tv) - deep - WALL_GAP - 1.0;
            for k in 0..2 {
                let far = if k == 0 { most } else { 82.0 + room.random() * 16.0 };
                if (k == 0 && (far < 60.0 || far > 165.0)) || (k == 1 && most - far < 36.0) {
                    continue;
                }
                let (sx, sy) = beside(&tv, 0.0, 6.5 + far + deep * 0.5);
                let mut p = piece(room, SOFA, sx, sy, (turn + 2) % 4, wide, deep, 28.0);
                let z = front_zone(&p, 10.0);
                if !st.fits(plan, room, &p, Some(z)) {
                    p.height = 25.0; // a low back goes under a window
                    if !st.fits(plan, room, &p, Some(z)) {
                        continue;
                    }
                }
                let score = st.from_doors(sx, sy) * 0.15 + st.from_doors(x, y) * 0.1 - (far - 95.0).abs() * 0.3 + room.random() * 25.0 + if k == 0 { 20.0 } else { 0.0 };
                list.push((score, tv, p));
            }
        }
        for _tries in 0..14 {
            if list.len() == 0 {
                break;
            }
            let mut best = 0;
            for i in 1..list.len() {
                if list[i].0 > list[best].0 {
                    best = i;
                }
            }
            let (tv, p) = (list[best].1, list[best].2);
            let (pieces, keep) = (room.pieces.len(), room.keep.len());
            if put(st, plan, room, tv) && put_used(st, plan, room, p, front_zone(&p, 10.0)) {
                return Some(p);
            }
            undo(room, pieces, keep);
            let mut rest: Vec<(f64, Piece, Piece)> = Vec::new();
            for i in 0..list.len() {
                let q = list[i].2;
                if q.turn != p.turn || (q.x - p.x).abs() + (q.y - p.y).abs() > 14.0 {
                    rest.push(list[i]);
                }
            }
            list = rest;
        }
    }
    None
}

// A sofa against a wall in a room that has no place for a tv across from one.
fn lone_sofa(st: &Storey, plan: &HousePlan, room: &mut Room) -> Option<Piece> {
    for n in 0..SOFAS.len() {
        let (wide, deep) = SOFAS[n];
        for low in 0..2 {
            let height = if low == 0 { 28.0 } else { 25.0 };
            let s = against_wall(st, plan, room, SOFA, wide, deep, height, LIKE_QUIET, 24.0);
            if s.is_some() {
                // (the strip was for the test: the coffee table comes there)
                room.keep.pop();
                return s;
            }
        }
    }
    None
}

// A sofa with what it looks at: tv, coffee table, rug, armchairs, lamp.
fn seating(st: &Storey, plan: &HousePlan, room: &mut Room) -> Option<Piece> {
    let mut sofa = sofa_and_tv(st, plan, room);
    if sofa.is_none() {
        sofa = lone_sofa(st, plan, room);
    }
    let s = match sofa {
        Some(s) => s,
        None => return None,
    };
    let front = depth_of(&s) * 0.5;
    let offs: [f64; 5] = [0.0, -12.0, 12.0, -24.0, 24.0];
    let mut table: Option<Piece> = None;
    for n in 0..offs.len() {
        let (x, y) = beside(&s, offs[n], front + 12.0 + 10.0);
        let p = piece(room, COFFEE_TABLE, x, y, s.turn, 34.0, 20.0, 13.0);
        // the strip kept free before the sofa ends where the table begins
        if put(st, plan, room, p) {
            table = Some(p);
            break;
        }
    }
    if let Some(t) = table {
        rug(st, plan, room, t.x, t.y, s.turn, &[(width_of(&s) + 30.0, 70.0), (width_of(&s), 56.0), (48.0, 36.0)]);
        // an armchair at an end of the table, turned to it; at both in a large room
        let first = if room.random() < 0.5 { -1.0 } else { 1.0 };
        for k in 0..2 {
            let side = if k == 0 { first } else { -first };
            let (x, y) = beside(&t, side * (width_of(&t) * 0.5 + 24.0), 4.0);
            let turn = if side < 0.0 { (s.turn + 1) % 4 } else { (s.turn + 3) % 4 };
            let p = piece(room, ARMCHAIR, x, y, turn, 30.0, 28.0, 25.0);
            if put(st, plan, room, p) && room.area < 55000.0 {
                break;
            }
        }
        // nothing comes between the table and the tv
        room.keep.push(front_zone(&t, 30.0));
        if !room.reached(&front_zone(&t, 30.0)) {
            room.keep.pop();
        }
    }
    let first = if room.random() < 0.5 { -1.0 } else { 1.0 };
    for k in 0..2 {
        let side = if k == 0 { first } else { -first };
        let (x, y) = beside(&s, side * (width_of(&s) * 0.5 + 9.0), -depth_of(&s) * 0.5 + 8.0);
        let p = piece(room, FLOOR_LAMP, x, y, s.turn, 14.0, 14.0, 52.0);
        if put(st, plan, room, p) {
            break;
        }
    }
    picture(st, plan, room, Some(s));
    Some(s)
}

fn living(st: &Storey, plan: &HousePlan, room: &mut Room) {
    let sofa = seating(st, plan, room);
    if sofa.is_none() {
        against_wall(st, plan, room, ARMCHAIR, 30.0, 28.0, 25.0, LIKE_CORNER, 10.0);
    }
    if room.area > 45000.0 && dining(st, plan, room, 0) {
        sideboard(st, plan, room);
    }
    if room.area > 32000.0 {
        row(st, plan, room, BOOKSHELF, 40.0, 12.0, 60.0, 2);
    } else {
        against_wall(st, plan, room, BOOKSHELF, 30.0, 12.0, 60.0, LIKE_CORNER, 24.0);
    }
    corners(st, plan, room, 38000.0, &[NOOK, GREEN, STUDY, PAIR, LIBRARY, CHEST]);
    if room.random() < 0.75 {
        against_wall(st, plan, room, PLANT, 14.0, 14.0, 30.0, LIKE_CORNER, 0.0);
    }
    picture(st, plan, room, None);
    if room.area > 45000.0 {
        picture(st, plan, room, None);
    }
}

// The next piece of a kitchen's run: beside the last one if it goes there.
fn run_piece(st: &Storey, plan: &HousePlan, room: &mut Room, kind: u8, wide: f64, deep: f64, height: f64, last: Option<Piece>) -> Option<Piece> {
    // (a fridge at the end of a run that turns the corner still opens)
    let zone = if kind == FRIDGE { 36.0 } else { 24.0 };
    let mut spots = wall_spots(room, wide, deep, WALL_GAP);
    if let Some(l) = last {
        for k in 0..2 {
            let s = if k == 0 { -1.0 } else { 1.0 };
            let (x, y) = beside(&l, s * ((width_of(&l) + wide) * 0.5 + 0.5), (deep - depth_of(&l)) * 0.5);
            spots.push((x, y, l.turn));
        }
    }
    let mut list: Vec<(f64, Piece)> = Vec::new();
    for n in 0..spots.len() {
        let (x, y, turn) = spots[n];
        let p = piece(room, kind, x, y, turn, wide, deep, height);
        if !st.fits(plan, room, &p, Some(front_zone(&p, zone))) {
            continue;
        }
        let score = match last {
            Some(l) => {
                let same = if turn == l.turn { 30.0 } else { 0.0 };
                same - ((x - l.x) * (x - l.x) + (y - l.y) * (y - l.y)).sqrt()
            }
            None => {
                // start where the run has room to go on
                let mut more = 0.0f64;
                for side in 0..2 {
                    let mut run = 0.0;
                    for k in 1..6 {
                        let s = if side == 0 { -1.0 } else { 1.0 };
                        let (nx, ny) = beside(&p, s * (k as f64) * 27.0, (20.0 - deep) * 0.5);
                        let next = piece(room, COUNTER, nx, ny, turn, 24.0, 20.0, 30.0);
                        if !st.fits(plan, room, &next, None) {
                            break;
                        }
                        run += 1.0;
                    }
                    // one side counts: the fridge belongs at an end of the run
                    more = more.max(run);
                }
                st.snug(room, &p) * 50.0 + more * 18.0 + st.from_doors(x, y) * 0.1 + room.random() * 20.0
            }
        };
        list.push((score, p));
    }
    take(room, &mut list, zone)
}

// Two worktops on the floor before the kitchen's run, a passage away from its piece `l`.
fn island(st: &Storey, plan: &HousePlan, room: &mut Room, l: &Piece) {
    let (pieces, keep) = (room.pieces.len(), room.keep.len());
    let offs: [f64; 5] = [0.0, -30.0, 30.0, -60.0, 60.0];
    for n in 0..offs.len() {
        let mut stands = true;
        for k in 0..2 {
            let s = if k == 0 { -1.0 } else { 1.0 };
            let (x, y) = beside(l, offs[n] + s * 17.3, depth_of(l) * 0.5 + 52.0);
            let p = piece(room, COUNTER, x, y, (l.turn + 2) % 4, 34.0, 20.0, 30.0);
            stands = stands && put(st, plan, room, p);
        }
        let mut seats = 0;
        for k in 0..2 {
            let s = if k == 0 { -1.0 } else { 1.0 };
            let (x, y) = beside(l, offs[n] + s * 17.3, depth_of(l) * 0.5 + 71.0);
            let c = piece(room, CHAIR, x, y, (l.turn + 2) % 4, 15.0, 15.0, 30.0);
            if stands && put_used(st, plan, room, c, behind(&c)) {
                seats += 1;
            }
        }
        if stands && seats > 0 {
            return;
        }
        undo(room, pieces, keep);
    }
}

fn kitchen(st: &Storey, plan: &HousePlan, room: &mut Room) {
    let mut last: Option<Piece> = run_piece(st, plan, room, FRIDGE, 22.0, 21.0, 58.0, None);
    if last.is_none() {
        last = run_piece(st, plan, room, FRIDGE, 18.0, 19.0, 54.0, None);
    }
    // fridge, worktop, sink, worktop, stove, worktop: what does not go is narrowed or left out
    let run: [(u8, f64); 5] = [(COUNTER, 24.0), (SINK, 30.0), (COUNTER, 22.0), (STOVE, 22.0), (COUNTER, 30.0)];
    let mut counters = 0;
    for n in 0..run.len() {
        let (kind, wide) = run[n];
        let mut p = run_piece(st, plan, room, kind, wide, 20.0, if kind == SINK { 36.0 } else { 30.0 }, last);
        if p.is_none() && kind == COUNTER {
            p = run_piece(st, plan, room, kind, 14.0, 18.0, 30.0, last);
        }
        if p.is_some() {
            last = p;
            if kind == COUNTER {
                counters += 1;
            }
        }
    }
    // windows all round: a low worktop goes under them
    if counters == 0 {
        run_piece(st, plan, room, COUNTER, 24.0, 18.0, 25.0, last);
    }
    // a large kitchen has an island to work at before its run, with stools on the far side
    if room.area > 48000.0 {
        if let Some(l) = last {
            island(st, plan, room, &l);
        }
    }
    if dining(st, plan, room, 0) && room.area > 26000.0 {
        sideboard(st, plan, room);
    }
    // the larder: shelves at the end of the run
    if room.area > 30000.0 {
        if let Some(l) = last {
            near_wall(st, plan, room, BOOKSHELF, 34.0, 14.0, 60.0, l.x, l.y, 24.0);
        }
    }
    corners(st, plan, room, 60000.0, &[LIBRARY, GREEN, CHEST, GAMES, GREEN, NOOK]);
    if room.random() < 0.75 {
        against_wall(st, plan, room, PLANT, 14.0, 14.0, 30.0, LIKE_CORNER, 0.0);
    }
    picture(st, plan, room, None);
}

const LONG_BATH: f64 = 11000.0; // square units

fn bathroom(st: &Storey, plan: &HousePlan, room: &mut Room) {
    if against_wall(st, plan, room, TOILET, 17.0, 24.0, 25.0, LIKE_FAR, 16.0).is_none() {
        against_wall(st, plan, room, TOILET, 15.0, 21.0, 24.0, LIKE_FAR, 8.0);
    }
    let baths: [(f64, f64); 2] = [(58.0, 28.0), (46.0, 25.0)];
    for n in 0..baths.len() {
        if let Some(b) = against_wall(st, plan, room, BATH, baths[n].0, baths[n].1, 18.0, LIKE_FAR, 16.0) {
            let (x, y) = beside(&b, 0.0, depth_of(&b) * 0.5 + 10.0);
            rug(st, plan, room, x, y, b.turn, &[(32.0, 18.0), (22.0, 14.0)]);
            break;
        }
    }
    let mut basin = against_wall(st, plan, room, BASIN, 24.0, 17.0, 28.0, LIKE_CORNER, 16.0);
    if basin.is_none() {
        basin = against_wall(st, plan, room, BASIN, 18.0, 13.0, 25.0, LIKE_CORNER, 12.0);
    }
    if let Some(b) = basin {
        mirror(st, plan, room, &b);
        // a second one beside it where a family washes, and the towels
        if room.area > 24000.0 {
            for k in 0..2 {
                let s = if k == 0 { -1.0 } else { 1.0 };
                let (x, y) = beside(&b, s * (width_of(&b) + 8.0), 0.0);
                let two = piece(room, BASIN, x, y, b.turn, width_of(&b), depth_of(&b), b.height);
                if put_used(st, plan, room, two, front_zone(&two, 16.0)) {
                    mirror(st, plan, room, &two);
                    break;
                }
            }
        }
        if room.area > 16000.0 {
            near_wall(st, plan, room, DRESSER, 34.0, 15.0, 25.0, b.x, b.y, 20.0);
        }
    }
    if room.area > 30000.0 {
        against_wall(st, plan, room, BOOKSHELF, 30.0, 12.0, 44.0, LIKE_CORNER, 20.0);
        against_wall(st, plan, room, PLANT, 14.0, 14.0, 30.0, LIKE_CORNER, 0.0);
    }
}

// The hall: what one takes off on coming in stands by the front door, and one upstairs or a large one is a room to sit in too.
fn hall(st: &Storey, plan: &HousePlan, room: &mut Room) {
    // the front door, or the head of the stair
    let mut at = ((room.bounds.x0 + room.bounds.x1) * 0.5, (room.bounds.y0 + room.bounds.y1) * 0.5);
    let mut turn = if room.bounds.x1 - room.bounds.x0 > room.bounds.y1 - room.bounds.y0 { 1 } else { 0 };
    for n in 0..st.geo.stairs.len() {
        let s = &st.geo.stairs[n];
        if !s.from_here {
            at = ((s.head.x0 + s.head.x1) * 0.5, (s.head.y0 + s.head.y1) * 0.5);
        }
    }
    let mut front = false;
    for n in 0..st.geo.holes.len() {
        let h = &st.geo.holes[n];
        if !h.door || h.side < 0 || (h.a != room.index as i32 && h.b != room.index as i32) || (front && h.side != 1) {
            continue;
        }
        let u = (h.lo + h.hi) * 0.5;
        let v = if h.side == 0 || h.side == 2 { h.t1 } else { h.t0 };
        at = if h.along_x { (u, v) } else { (v, u) };
        turn = if h.along_x { 0 } else { 1 };
        front = true;
    }
    if front {
        let shoes = near_wall(st, plan, room, SHOE_CABINET, 32.0, 13.0, 19.0, at.0, at.1, 20.0);
        near_wall(st, plan, room, COAT_STAND, 12.0, 12.0, 54.0, at.0, at.1, 0.0);
        if let Some(s) = shoes {
            mirror(st, plan, room, &s);
        }
    }
    // a runner on the way in
    let mut list: Vec<(f64, Piece)> = Vec::new();
    let mut y = room.bounds.y0 + 8.0;
    while y < room.bounds.y1 {
        let mut x = room.bounds.x0 + 8.0;
        while x < room.bounds.x1 {
            let p = piece(room, RUG, x, y, turn, 28.0, 66.0, 1.0);
            if st.fits(plan, room, &p, None) {
                list.push((-(x - at.0).abs() - (y - at.1).abs(), p));
            }
            x += 4.0;
        }
        y += 4.0;
    }
    take(room, &mut list, 0.0);
    if room.area > 24000.0 {
        if let Some(d) = against_wall(st, plan, room, DRESSER, 44.0, 15.0, 25.0, LIKE_QUIET, 24.0) {
            picture(st, plan, room, Some(d));
        }
    }
    if front {
        corners(st, plan, room, 24000.0, &[GREEN, PAIR, LIBRARY, NOOK, ROBES, GREEN, STUDY]);
    } else {
        corners(st, plan, room, 14000.0, &[LIBRARY, PAIR, GREEN, NOOK, STUDY, ROBES, GREEN]);
    }
    against_wall(st, plan, room, PLANT, 14.0, 14.0, 30.0, LIKE_CORNER, 0.0);
    picture(st, plan, room, None);
}

// The room as it is before anything stands in it: where a body can be, and the points it must be able to get between.
fn new_room(st: &Storey, plan: &HousePlan, floor: usize, index: usize, seed: u32, house: u32) -> Room {
    let cell_x = st.w / (plan.cw as f64);
    let cell_y = st.d / (plan.ch as f64);
    let info = &plan.floors[floor].rooms[index];
    let mut bounds = rect(st.w, st.d, 0.0, 0.0);
    let mut area = 0.0;
    for q in 0..info.rects.len() {
        let c = info.rects[q];
        bounds.x0 = bounds.x0.min(c[0] * cell_x);
        bounds.y0 = bounds.y0.min(c[1] * cell_y);
        bounds.x1 = bounds.x1.max((c[2] + 0.5) * cell_x).min(st.w);
        bounds.y1 = bounds.y1.max((c[3] + 0.5) * cell_y).min(st.d);
        area += (c[2] - c[0]) * cell_x * (c[3] - c[1]) * cell_y;
    }
    let nx = ((bounds.x1 - bounds.x0) / GRID).ceil() as usize;
    let ny = ((bounds.y1 - bounds.y0) / GRID).ceil() as usize;
    let mut room = Room {
        index: index,
        floor: floor,
        kind: info.kind,
        bounds: bounds,
        area: area,
        nx: nx,
        ny: ny,
        base: vec![false; nx * ny],
        ways: vec![false; nx * ny],
        open: Vec::new(),
        goals: Vec::new(),
        group: Vec::new(),
        faces: Vec::new(),
        pieces: Vec::new(),
        keep: Vec::new(),
        near: (0.0, 0.0),
        seed: room_tint(seed, floor, index),
        draws: 0,
        house: house,
    };
    for j in 0..ny {
        for i in 0..nx {
            let (x, y) = room.point(i, j);
            let mut free = room_at(&st.cells, plan, st.w, st.d, x, y) == index as i32;
            for n in 0..st.geo.walls.len() {
                if free && st.geo.walls[n].r.dist2(x, y) < BODY_TEST * BODY_TEST {
                    free = false;
                }
            }
            for n in 0..st.geo.stairs.len() {
                if free && st.geo.stairs[n].r.dist2(x, y) < BODY_TEST * BODY_TEST {
                    free = false;
                }
            }
            room.base[j * nx + i] = free;
        }
    }
    room.open = room.base.clone();
    for n in 0..st.geo.holes.len() {
        let h = st.geo.holes[n];
        if !h.door || (h.a != index as i32 && h.b != index as i32) {
            continue;
        }
        // 20 in from either face of the wall: the side that is this room's
        let u = (h.lo + h.hi) * 0.5;
        for k in 0..2 {
            let v = if k == 0 { h.t0 - 18.0 } else { h.t1 + 18.0 };
            let (x, y) = if h.along_x { (u, v) } else { (v, u) };
            // beyond an outer door is outside, though room_at would clamp it back into the room
            if x > 0.0 && y > 0.0 && x < st.w && y < st.d && room_at(&st.cells, plan, st.w, st.d, x, y) == index as i32 {
                // anywhere across the door's width will do: a wall's end may stand beside its middle
                let across = if h.along_x { rect(h.lo, y - 4.0, h.hi, y + 4.0) } else { rect(x - 4.0, h.lo, x + 4.0, h.hi) };
                let points = room.points_in(&across, &room.base);
                room.goals.push(points);
            }
        }
    }
    for n in 0..st.geo.stairs.len() {
        let s = st.geo.stairs[n];
        let z = if s.from_here { s.foot } else { s.head };
        let points = room.points_in(&z, &room.base);
        if points.len() > 0 {
            room.goals.push(points);
        }
    }
    room.group = vec![room.goals.len(); room.goals.len()];
    for first in 0..room.goals.len() {
        if room.group[first] < room.goals.len() || room.goals[first].len() == 0 {
            continue;
        }
        let seen = room.flood(&room.base, &room.goals[first]);
        for n in 0..seen.len() {
            room.ways[n] = room.ways[n] || seen[n];
        }
        for g in first..room.goals.len() {
            if any_of(&seen, &room.goals[g]) {
                room.group[g] = first;
            }
        }
    }
    // the faces of walls that look into the room
    for n in 0..st.geo.walls.len() {
        let w = st.geo.walls[n];
        for k in 0..2 {
            let turn: u8 = if w.along_x { if k == 0 { 0 } else { 2 } } else if k == 0 { 1 } else { 3 };
            let at = if turn == 0 {
                w.r.y1
            } else if turn == 2 {
                w.r.y0
            } else if turn == 1 {
                w.r.x1
            } else {
                w.r.x0
            };
            let (lo, hi) = if w.along_x { (w.r.x0, w.r.x1) } else { (w.r.y0, w.r.y1) };
            let (dx, dy) = front_of(turn);
            let mut touches = false;
            let mut u = lo + 4.0;
            while u < hi {
                let v = at + (dx + dy) * 6.0;
                let (x, y) = if w.along_x { (u, v) } else { (v, u) };
                if room_at(&st.cells, plan, st.w, st.d, x, y) == index as i32 {
                    touches = true;
                }
                u += 8.0;
            }
            if touches {
                room.faces.push(Face { turn: turn, at: at, lo: lo, hi: hi });
            }
        }
    }
    room
}

// The furniture of a house `width` wide and `depth` deep (units) to this plan. The same arguments give the same list.
pub fn furnish(plan: &HousePlan, width: f64, depth: f64, seed: u32) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    for k in 0..plan.floors.len() {
        for r in 0..plan.floors[k].rooms.len() {
            furnish_room(plan, width, depth, seed, k, r, &mut out);
        }
    }
    out
}

// The same for room r of storey k alone, added to `out`: a room a frame is what a game can spare (a house takes several milliseconds).
pub fn furnish_room(plan: &HousePlan, width: f64, depth: f64, seed: u32, k: usize, r: usize, out: &mut Vec<Piece>) {
    furnish_round(plan, width, depth, seed, k, r, &Vec::new(), false, out);
}

// Between two doors of a room that face each other the straight way stays free: nobody walks round a table to the door before him.
fn facing(st: &Storey, plan: &HousePlan, room: &mut Room) {
    let list = &st.geo.holes;
    for i in 0..list.len() {
        for j in i + 1..list.len() {
            let (p, q) = (&list[i], &list[j]);
            let (lo, hi) = (p.lo.max(q.lo), p.hi.min(q.hi));
            if !p.door || !q.door || p.along_x != q.along_x || hi - lo < 2.0 * BODY {
                continue;
            }
            let (from, to) = if p.t1 < q.t0 { (p.t1, q.t0) } else { (q.t1, p.t0) };
            let mid = (lo + hi) * 0.5;
            let way = |a: f64, e: f64| if p.along_x { rect(mid - BODY, a, mid + BODY, e) } else { rect(a, mid - BODY, e, mid + BODY) };
            let all = way(from + 1.0, to - 1.0);
            if to - from < 30.0 || st.geo.walls.iter().any(|w| w.r.hits(&all)) {
                continue;
            }
            let c = way((from + to) * 0.5, (from + to) * 0.5);
            if room_at(&st.cells, plan, st.w, st.d, (c.x0 + c.x1) * 0.5, (c.y0 + c.y1) * 0.5) == room.index as i32 {
                room.keep.push(all);
            }
        }
    }
}

// The same with places that nothing may stand in: ways through the room that its doors do not tell of. `linen`: a long bathroom also has a cupboard and
// a shelf (those of the deep blocks of a large town would stand bare).
pub fn furnish_round(plan: &HousePlan, width: f64, depth: f64, seed: u32, k: usize, r: usize, ways: &Vec<Rect>, linen: bool, out: &mut Vec<Piece>) {
    let house = house_colour(seed);
    let st = Storey { geo: floor_geo(plan, width, depth, k), cells: cell_rooms(plan, k), w: width, d: depth };
    let mut room = new_room(&st, plan, k, r, seed, house);
    for n in 0..ways.len() {
        room.keep.push(ways[n]);
    }
    facing(&st, plan, &mut room);
    if room.kind == ROOM_BEDROOM {
        bedroom(&st, plan, &mut room);
    } else if room.kind == ROOM_LIVING {
        living(&st, plan, &mut room);
    } else if room.kind == ROOM_KITCHEN {
        kitchen(&st, plan, &mut room);
    } else if room.kind == ROOM_BATHROOM {
        bathroom(&st, plan, &mut room);
        if linen && room.area > LONG_BATH {
            against_wall(&st, plan, &mut room, DRESSER, 34.0, 15.0, 25.0, LIKE_CORNER, 20.0);
            against_wall(&st, plan, &mut room, BOOKSHELF, 30.0, 12.0, 44.0, LIKE_CORNER, 20.0);
        }
    } else if room.kind == ROOM_HALL {
        hall(&st, plan, &mut room);
    }
    for n in 0..room.pieces.len() {
        out.push(room.pieces[n]);
    }
}

// Piece::room of one whose middle is in a wall, on the stairs or outside the walls (only a placed piece can be).
pub const NO_ROOM: usize = usize::MAX;

// The room of storey k that a piece with its middle at (x, y) belongs to, or NO_ROOM. `planned`: the planner made the house; a public
// building's plan has rooms by halves of cells, which the walls' half a cell is looked up in (Floor::room_at). `over`: how far this
// storey's walls stand out (the control tower's cab).
pub fn room_of(plan: &HousePlan, w: f64, d: f64, over: f64, planned: bool, k: usize, x: f64, y: f64) -> usize {
    if x < OUTER_T - over || y < OUTER_T - over || x > w + over - OUTER_T || y > d + over - OUTER_T {
        return NO_ROOM;
    }
    let geo = floor_geo(plan, w, d, k);
    // (the first four are the footprint's, which stand farther out under a cab)
    for n in 4..geo.walls.len() {
        if geo.walls[n].r.has(x, y) {
            return NO_ROOM;
        }
    }
    for n in 0..geo.stairs.len() {
        if geo.stairs[n].r.has(x, y) {
            return NO_ROOM;
        }
    }
    let r = if planned {
        room_at(&cell_rooms(plan, k), plan, w, d, x, y)
    } else {
        plan.floors[k].room_at(x * (plan.cw as f64) / w, y * (plan.ch as f64) / d, plan.cw, plan.ch)
    };
    if r < 0 {
        NO_ROOM
    } else {
        r as usize
    }
}

// What can be wrong with a piece where it stands, in the order of the design's list (docs/design/edits.md, "Checking").
pub const IN_WALL: u8 = 0;
pub const ON_STAIRS: u8 = 1;
pub const IN_PIECE: u8 = 2;
pub const IN_DOORWAY: u8 = 3;
pub const AT_WINDOW: u8 = 4; // before a window that it is too tall for
pub const IN_AIR: u8 = 5;    // a table lamp with nothing under it
pub const NO_WALL: u8 = 6;   // a picture or mirror with no wall behind it
pub const TOO_HIGH: u8 = 7;  // through the ceiling
pub const NO_WAY: u8 = 8;    // a door or the stairs can no longer be reached
pub const CEILING: f64 = crate::terrain::HOME_STOREY - 6.0; // above a storey's floor: worldlib's storey less its slab
const SLACK: f64 = 0.2;      // two things that only touch are not in each other: a line has its numbers to a tenth
const TUCKED: f64 = 7.5;     // a chair may stand this far under a table's or a desk's top

#[derive(Clone, Copy)]
pub struct Trouble {
    pub code: u8,
    pub other: usize, // IN_PIECE: the other one's place in the list
}

fn hung(kind: u8) -> bool {
    kind == PICTURE || kind == MIRROR
}

// Are two pieces of one storey in each other? A rug lies under what stands on it, but not under another rug.
fn overlap(p: &Piece, q: &Piece) -> bool {
    if (p.kind == RUG) != (q.kind == RUG) {
        return false;
    }
    let (a, b) = (p.rect().grown(-SLACK), q.rect());
    if !(a.hits(&b) && p.base < q.top() - 0.4 && q.base < p.top() - 0.4) {
        return false;
    }
    let chair = (p.kind == CHAIR && (q.kind == TABLE || q.kind == DESK)) || (q.kind == CHAIR && (p.kind == TABLE || p.kind == DESK));
    !chair || (a.x1.min(b.x1) - a.x0.max(b.x0)).min(a.y1.min(b.y1) - a.y0.max(b.y0)) > TUCKED
}

// The walking test of one room: does every door still reach every other one and the stairs, with `open` the points a body can be at?
fn reaches(room: &Room, open: &Vec<bool>) -> bool {
    for first in 0..room.goals.len() {
        if room.group[first] != first {
            continue;
        }
        let seen = room.flood(open, &room.goals[first]);
        for g in first..room.goals.len() {
            if room.group[g] == first && !any_of(&seen, &room.goals[g]) {
                return false;
            }
        }
    }
    true
}

// Takes from `open` what `q` takes from a body. (BODY, not the placer's BODY_TEST: what the placer let pass must pass here.)
fn close(room: &Room, open: &mut Vec<bool>, q: &Piece) {
    let r = q.rect();
    let near = room.points_in(&r.grown(BODY), open);
    for m in 0..near.len() {
        let (x, y) = room.point(near[m] % room.nx, near[m] / room.nx);
        if r.dist2(x, y) < BODY * BODY {
            open[near[m]] = false;
        }
    }
}

// Does `p` shut a way: in one of the rooms it reaches into, a door or the stairs that could be got to without it, or could not even
// if it were alone there?
fn cuts_off(st: &Storey, plan: &HousePlan, k: usize, pieces: &Vec<Piece>, me: usize, p: &Piece) -> bool {
    let (cell_x, cell_y) = (st.w / (plan.cw as f64), st.d / (plan.ch as f64));
    let reach = p.rect().grown(BODY);
    for r in 0..plan.floors[k].rooms.len() {
        let rects = &plan.floors[k].rooms[r].rects;
        let mut near = false;
        for n in 0..rects.len() {
            let c = rects[n];
            near = near || rect(c[0] * cell_x, c[1] * cell_y, (c[2] + 1.0) * cell_x, (c[3] + 1.0) * cell_y).hits(&reach);
        }
        if !near {
            continue;
        }
        let room = new_room(st, plan, k, r, 0, 0);
        let mut open = room.base.clone();
        for n in 0..pieces.len() {
            let q = pieces[n];
            if n != me && q.floor == k && q.blocks && q.state != REMOVED {
                close(&room, &mut open, &q);
            }
        }
        let mut with = open.clone();
        close(&room, &mut with, p);
        if reaches(&room, &with) {
            continue;
        }
        let mut alone = room.base.clone();
        close(&room, &mut alone, p);
        if reaches(&room, &open) || !reaches(&room, &alone) {
            return true;
        }
    }
    false
}

// What is wrong with piece `p` where it stands in a house `w` by `d` to this plan. `pieces`: the house's list after the edits, `me`
// the place of `p` in it (a number past the end for one that is not in it); a removed piece is in nobody's way. `planned` and `over`
// as for room_of: what the planner did not make (a public building, a tower, a hangar) is only looked at for the footprint, the stairs
// and the other pieces. Well under a millisecond, so that a label may ask every frame.
pub fn trouble(plan: &HousePlan, w: f64, d: f64, over: f64, planned: bool, pieces: &Vec<Piece>, me: usize, p: Piece) -> Vec<Trouble> {
    let mut out: Vec<Trouble> = Vec::new();
    let k = p.floor;
    let st = Storey { geo: floor_geo(plan, w, d, k), cells: cell_rooms(plan, k), w: w, d: d };
    let r = p.rect().grown(-SLACK);
    let (mut doorway, mut window) = (false, false);
    for n in 0..st.geo.holes.len() {
        if !planned {
            break;
        }
        let h = &st.geo.holes[n];
        if h.door {
            // the gap itself, and a body's half on either side
            let z = if h.along_x { rect(h.lo, h.t0 - BODY, h.hi, h.t1 + BODY) } else { rect(h.t0 - BODY, h.lo, h.t1 + BODY, h.hi) };
            doorway = doorway || (p.kind != RUG && z.hits(&r));
        } else {
            window = window || (p.top() >= LOW && window_zone(h).hits(&r));
        }
    }
    // (a doorway is a gap in a wall: one of the two is said)
    let outside = r.x0 < OUTER_T - over || r.y0 < OUTER_T - over || r.x1 > w + over - OUTER_T || r.y1 > d + over - OUTER_T;
    let mut walled = outside;
    for n in 0..st.geo.walls.len() {
        walled = walled || (planned && st.geo.walls[n].r.hits(&r));
    }
    if walled && !doorway {
        out.push(Trouble { code: IN_WALL, other: 0 });
    }
    let mut stairs = false;
    for n in 0..st.geo.stairs.len() {
        stairs = stairs || st.geo.stairs[n].r.hits(&r);
    }
    if stairs {
        out.push(Trouble { code: ON_STAIRS, other: 0 });
    }
    for n in 0..pieces.len() {
        let q = pieces[n];
        if n == me || q.floor != k || q.state == REMOVED {
            continue;
        }
        if overlap(&p, &q) {
            out.push(Trouble { code: IN_PIECE, other: n });
            break;
        }
    }
    if doorway {
        out.push(Trouble { code: IN_DOORWAY, other: 0 });
    }
    if window {
        out.push(Trouble { code: AT_WINDOW, other: 0 });
    }
    let mut under = false;
    for n in 0..pieces.len() {
        under = under || (n != me && pieces[n].state != REMOVED && stands_on(&p, &pieces[n]));
    }
    if p.kind == TABLE_LAMP && p.base > 0.5 && !under {
        out.push(Trouble { code: IN_AIR, other: 0 });
    }
    if planned && hung(p.kind) {
        // just behind its back, across its width
        let (fx, fy) = front_of(p.turn);
        let (half_w, half_d) = if p.turn % 2 == 0 { (p.hx, p.hy) } else { (p.hy, p.hx) };
        let mut backed = true;
        for side in [-1.0, 0.0, 1.0] {
            let u = side * (half_w - 3.0);
            let (x, y) = (p.x - fx * (half_d + 2.0) + fy * u, p.y - fy * (half_d + 2.0) - fx * u);
            let mut hit = false;
            for n in 0..st.geo.walls.len() {
                hit = hit || st.geo.walls[n].r.has(x, y);
            }
            backed = backed && hit;
        }
        if !backed {
            out.push(Trouble { code: NO_WALL, other: 0 });
        }
    }
    if planned && p.top() > CEILING + SLACK {
        out.push(Trouble { code: TOO_HIGH, other: 0 });
    }
    if planned && p.blocks && cuts_off(&st, plan, k, pieces, me, &p) {
        out.push(Trouble { code: NO_WAY, other: 0 });
    }
    out
}
