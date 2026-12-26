// houseplan - the plan of a house one can walk into, as the planner makes it and as worldlib builds it (docs/design/houses.md).
//
// Units are cells. Cell column i runs along the front of the house, 0 to cw, in the direction of the house frame's `a` axis (town.rs,
// Frame); row j runs from the back wall, 0, to the front wall, ch. worldlib stretches the grid over the house's real width and depth.
// Walls run straight through; openings say where they are cut.

pub const ROOM_HALL: u8 = 0;
pub const ROOM_LIVING: u8 = 1;
pub const ROOM_KITCHEN: u8 = 2;
pub const ROOM_BEDROOM: u8 = 3;
pub const ROOM_BATHROOM: u8 = 4;

pub const OPEN_FRONT: u8 = 0; // the front door
pub const OPEN_BACK: u8 = 1; // a back door
pub const OPEN_INNER: u8 = 2; // a door between two rooms
pub const OPEN_WINDOW: u8 = 3;

// A straight wall along the line `at`: a row line (j = at, from i = from to i = to) when `along_i`, else a column line. An inner wall is
// centred on its line; an outer one has its outside face on it (at is 0, cw or ch) and grows inwards.
#[derive(Clone, Copy)]
pub struct Wall {
    pub along_i: bool,
    pub outer: bool,
    pub at: f64,
    pub from: f64,
    pub to: f64,
}

// A hole in the wall on the same line. A door reaches the floor; a window has a sill (its heights are worldlib's).
#[derive(Clone, Copy)]
pub struct Opening {
    pub kind: u8,
    pub along_i: bool,
    pub at: f64,
    pub from: f64,
    pub to: f64,
    pub a: i32, // the rooms on its two sides, or -1 for outside
    pub b: i32,
}

#[derive(Clone)]
pub struct Room {
    pub kind: u8,
    // i0, j0, i1, j1: rectangles that do not overlap and make up the room. The walls between rooms stand half a cell beyond their edges:
    // to ask whose a point is, look it up half a cell back (Floor::room_at).
    pub rects: Vec<[f64; 4]>,
}

// The forms of a stair (worldlib's stairs.rs has their shapes). The flipped one has its foot on the other side.
pub const FORM_STRAIGHT: u8 = 0;
pub const FORM_HALF: u8 = 1; // up to a landing and back: it arrives at the edge it left from
pub const FORM_HALF_FLIP: u8 = 2;
pub const FORM_ROUND: u8 = 3; // round a post, and also back to that edge
pub const FORM_ROUND_FLIP: u8 = 4;

// A stair from this floor to the next over the rectangle i0, j0, i1, j1. `up` is the way one climbs, at first: 0 towards the back
// (-j), 1 towards +i, 2 towards the front (+j), 3 towards -i. The floor above is open over the whole rectangle.
#[derive(Clone, Copy)]
pub struct Stair {
    pub rect: [f64; 4],
    pub up: u8,
    pub form: u8,
}

impl Stair {
    // Does it arrive at the edge it left from?
    pub fn comes_back(&self) -> bool {
        self.form != FORM_STRAIGHT
    }
}

#[derive(Clone)]
pub struct Floor {
    pub rooms: Vec<Room>,
    pub walls: Vec<Wall>,
    pub openings: Vec<Opening>,
    pub stairs: Vec<Stair>, // up from this floor
}

#[derive(Clone)]
pub struct HousePlan {
    pub cw: i32,
    pub ch: i32,
    pub floors: Vec<Floor>, // the ground floor first
}

impl Floor {
    // The room a point (in cells) is in, by the walls round it; cw and ch are the plan's. -1 if none.
    pub fn room_at(&self, i: f64, j: f64, cw: i32, ch: i32) -> i32 {
        let i = (i - 0.5).max(0.01).min(cw as f64 - 0.01);
        let j = (j - 0.5).max(0.01).min(ch as f64 - 0.01);
        for r in 0..self.rooms.len() {
            for q in 0..self.rooms[r].rects.len() {
                let x = self.rooms[r].rects[q];
                if i >= x[0] && i <= x[2] && j >= x[1] && j <= x[3] {
                    return r as i32;
                }
            }
        }
        -1
    }
}

impl HousePlan {
    // The same house the other way round: left and right change places.
    pub fn mirrored(&self) -> HousePlan {
        let mut p = self.clone();
        let cw = self.cw as f64;
        for k in 0..p.floors.len() {
            let f = &mut p.floors[k];
            for r in 0..f.rooms.len() {
                for q in 0..f.rooms[r].rects.len() {
                    // the walls stand half a cell beyond a rectangle's edges, but not at the ends of the house
                    let x = f.rooms[r].rects[q];
                    f.rooms[r].rects[q][0] = if x[2] >= cw { 0.0 } else { cw - x[2] - 1.0 };
                    f.rooms[r].rects[q][2] = if x[0] <= 0.0 { cw } else { cw - x[0] - 1.0 };
                }
            }
            for n in 0..f.walls.len() {
                let w = f.walls[n];
                if w.along_i {
                    f.walls[n].from = cw - w.to;
                    f.walls[n].to = cw - w.from;
                } else {
                    f.walls[n].at = cw - w.at;
                }
            }
            for n in 0..f.openings.len() {
                let o = f.openings[n];
                if o.along_i {
                    f.openings[n].from = cw - o.to;
                    f.openings[n].to = cw - o.from;
                } else {
                    f.openings[n].at = cw - o.at;
                    f.openings[n].a = o.b;
                    f.openings[n].b = o.a;
                }
            }
            for n in 0..f.stairs.len() {
                let s = f.stairs[n];
                f.stairs[n].rect[0] = cw - s.rect[2];
                f.stairs[n].rect[2] = cw - s.rect[0];
                f.stairs[n].up = if s.up == 1 {
                    3
                } else if s.up == 3 {
                    1
                } else {
                    s.up
                };
                f.stairs[n].form = match s.form {
                    FORM_HALF => FORM_HALF_FLIP,
                    FORM_HALF_FLIP => FORM_HALF,
                    FORM_ROUND => FORM_ROUND_FLIP,
                    FORM_ROUND_FLIP => FORM_ROUND,
                    form => form,
                };
            }
        }
        p
    }
}
