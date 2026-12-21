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

// A straight flight from this floor to the next over the rectangle i0, j0, i1, j1. `up` is the way one climbs: 0 towards the back
// (-j), 1 towards +i, 2 towards the front (+j), 3 towards -i. The floor above is open over the whole rectangle.
#[derive(Clone, Copy)]
pub struct Stair {
    pub rect: [f64; 4],
    pub up: u8,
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
