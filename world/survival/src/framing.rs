// framing - the pure rules of what a house of one's own is built from (docs/design/player-building.md, tier 1A): floor tiles on stilts, walls
// of studs, planks and metal, doorways with a door in them, window walls that boards or a sheet of metal go on, stairs, and roofs. A floor
// that lies on walls is the next storey, and a flat roof until there is one. Stage by stage as
// in structure.rs: what each costs, how long it takes, how far it is heard and what it bears; and the shape of each. No world, no
// drawing, no clock. Where the pieces are is worldlib's blocks.rs, among the cubes, and who builds them survive_raise.rs.
//
// A piece that stands is one of the kinds of building.rs there: `code` makes one number of what it is and how many of its stages stand.
// Ours, not ZombieGame's.

use crate::breaking;
use crate::building::KindDef;
use crate::door;
use crate::item;
use crate::structure::{self, Stage};

pub const FLOOR: u8 = 0;
pub const WALL: u8 = 1; // studs, planks on them, metal on those
pub const DOORWAY: u8 = 2; // the frame, the door, and the bars behind it
pub const WINDOW: u8 = 3; // the wall with a hole in it, and boards over that: one to four
pub const PLATED: u8 = 4; // the same with a sheet of metal over the hole
pub const FLIGHT: u8 = 5; // half the stairs of a storey: one tile of them
pub const ROOF: u8 = 6; // a panel of a pitched roof, and metal on it
pub const KINDS: u8 = 7;
// Those that are put somewhere, as they are listed; a plated window is made of a window.
const LIST: [u8; 6] = [FLOOR, WALL, DOORWAY, WINDOW, FLIGHT, ROOF];
pub const PLACED: u8 = 6;

const FIRST: u8 = 16; // the numbers under this are the cubes' (building.rs)
const STAGES: u8 = 8;

pub const HIGH: f64 = 90.0; // a wall: 2.7 m
pub const THIN: f64 = 2.0; // half as thick as it is: 12 cm
pub const DECK: f64 = 6.0; // a floor, from its underside to where one stands
pub const POST: f64 = 3.0; // half as wide as the post at the end of a wall
pub const DOOR_HIGH: f64 = 74.0; // the hole of a doorway
pub const DOOR_HALF: f64 = 17.0;
pub const SILL: f64 = 38.0; // the hole of a window
pub const HEAD: f64 = 76.0;
pub const WINDOW_HALF: f64 = 14.0;

pub const STOREY: f64 = HIGH + DECK; // from one floor to the next
pub const RISE: f64 = STOREY * 0.5; // of a flight: two of them go up a storey
pub const TREADS: usize = 8; // the steps of one
pub const PITCH: f64 = 24.0; // a roof is so much higher for each tile in from its edge,
pub const RIDGE: u8 = 3; // but for no more than so many
pub const SPREAD: u8 = 2; // a floor or a roof reaches no more than so many tiles from one that lies on a wall
pub const STOREYS: u8 = 3; // over the first floor

pub const RAISED: f64 = 5.0; // the first tile of a floor is so much higher than the ground under it
pub const REACH: f64 = 62.0; // from whom to the piece he works at
pub const SECONDS_SWING: f64 = 0.35; // a door on its way

// What `turn` of a doorway says: the door is open, and the side it swings to, or that the bars are on (the side the axis v points to).
pub const OPEN: u8 = 1;
pub const FAR_SIDE: u8 = 2;
// Over those two, while it is barred: how far the door itself is worn, as its bars go before it and it is no better for having had them.
const WORN: u8 = 4;
const WORN_STEPS: f64 = 63.0;

// A door that bears `hp`, with its frame, as those bits,
pub fn worn_bits(hp: f64) -> u8 {
    let whole = strength(DOORWAY, HUNG);
    let steps = (((whole - hp) / whole).max(0.0) * WORN_STEPS - 1.0e-6).ceil().max(0.0).min(WORN_STEPS) as u8;
    steps * WORN
}

// and what is missing of it.
pub fn worn_by(turn: u8) -> f64 {
    ((turn / WORN) as f64) * strength(DOORWAY, HUNG) / WORN_STEPS
}

// What is left to a barred door and its frame, of `hp` with the bars, when those are off: never so little that the door falls with them.
pub fn unbarred(hp: f64, turn: u8) -> f64 {
    (hp.min(strength(DOORWAY, HUNG)) - worn_by(turn)).max(strength(DOORWAY, HUNG - 1) + 0.01)
}

pub fn code(kind: u8, stage: u8) -> u8 {
    FIRST + kind * STAGES + stage
}

pub fn is(code: u8) -> bool {
    code >= FIRST && kind_of(code) < KINDS && stage_of(code) > 0 && stage_of(code) <= stands(kind_of(code))
}

pub fn kind_of(code: u8) -> u8 {
    (code - FIRST) / STAGES
}

pub fn stage_of(code: u8) -> u8 {
    (code - FIRST) % STAGES
}

// How many stages are built of a kind,
pub fn stages(kind: u8) -> u8 {
    match kind {
        FLOOR | FLIGHT => 1,
        WALL => 3,
        DOORWAY | ROOF => 2,
        WINDOW => 5,
        _ => 2,
    }
}

// and how many can stand: a door's bars are one that costs nothing.
pub fn stands(kind: u8) -> u8 {
    if kind == DOORWAY { BARRED } else { stages(kind) }
}

pub const HUNG: u8 = 2; // the stage of a doorway with a door in it,
pub const BARRED: u8 = 3; // and with that barred

// How many pieces of a kind are planned at once: stairs are two, for a flight is half of them.
pub fn at_once(kind: u8) -> u16 {
    if kind == FLIGHT { 2 } else { 1 }
}

// Stage `n` of a kind, the first is 0.
pub fn stage(kind: u8, n: u8) -> Stage {
    let made = |name: &'static str, wood: u16, nails: u16, scrap: u16, tape: u16, hp: f64, seconds: f64, noise: f64| structure::stage_of(name, wood, nails, scrap, tape, hp, seconds, noise);
    match (kind, n) {
        (FLOOR, _) => made("floor", 3, 6, 0, 0, 20.0, 2.4, 230.0),
        (FLIGHT, _) => made("stairs", 2, 4, 0, 0, 12.0, 1.6, 240.0), // (half of 4 and 8, as it is half of them)
        (ROOF, 0) => made("roof", 3, 6, 0, 0, 16.0, 2.6, 240.0),
        (ROOF, _) => made("metal on the roof", 0, 2, 2, 0, 16.0, 2.6, 310.0),
        (WALL, 0) => made("wall frame", 2, 4, 0, 0, 10.0, 1.8, 220.0),
        (WALL, 1) => made("planks on the wall", 2, 4, 0, 0, 8.0, 1.8, 250.0),
        (WALL, _) => made("metal on the wall", 0, 2, 2, 1, 18.0, 2.6, 310.0),
        (DOORWAY, 0) => made("doorway", 2, 4, 0, 0, 12.0, 1.8, 230.0),
        (DOORWAY, 1) => {
            let mut s = made("door", 2, 4, 1, 0, 10.0, 2.4, 220.0);
            s.stuff = breaking::PLANKS; // (the scrap is its hinges)
            s
        }
        (DOORWAY, _) => made("bars", 0, 0, 0, 0, door::BARS, door::BAR_SECONDS, 0.0),
        (_, 0) => made("window wall", 2, 4, 0, 0, 12.0, 1.8, 230.0),
        (WINDOW, _) => structure::stage(structure::PLANKS, 0),
        _ => structure::stage(structure::PLATE, 0),
    }
}

// What the first `count` stages bear together.
pub fn strength(kind: u8, count: u8) -> f64 {
    let mut sum = 0.0;
    for n in 0..count {
        sum += stage(kind, n).hp;
    }
    sum
}

// How many of `count` stages still stand when all bear `hp` together: the last one put up is the first to go.
pub fn standing(kind: u8, count: u8, hp: f64) -> u8 {
    let mut n = 0;
    while n < count && strength(kind, n) < hp - 1.0e-6 {
        n += 1;
    }
    n
}

// What a blow or a car meets.
pub fn def(code: u8) -> KindDef {
    let (kind, count) = (kind_of(code), stage_of(code));
    let last = stage(kind, count - 1);
    let hp = strength(kind, count);
    // (the same measure as a cube's: structure::face)
    let size = if last.stuff == breaking::PLATE { hp / 32.0 } else { hp / 8.0 };
    KindDef { name: name(kind), item: item::WOOD, cost: 0, stuff: last.stuff, size: size, hp: hp }
}

// What a bullet meets there: planks nailed to studs are as a town house's siding; None: it does no harm.
pub fn shot(code: u8) -> Option<u8> {
    let (kind, count) = (kind_of(code), stage_of(code));
    if stage(kind, count - 1).stuff == breaking::PLATE || kind == FLOOR || kind == ROOF { None } else { Some(breaking::SIDING) }
}

pub fn name(kind: u8) -> &'static str {
    match kind {
        FLOOR => "Floor",
        WALL => "Wall",
        DOORWAY => "Doorway",
        WINDOW => "Window wall",
        FLIGHT => "Stairs",
        ROOF => "Pitched roof",
        _ => "Plated window",
    }
}

pub fn key(kind: u8) -> &'static str {
    match kind {
        FLOOR => "floor",
        WALL => "wall",
        DOORWAY => "doorway",
        WINDOW => "window",
        FLIGHT => "stairs",
        ROOF => "roof",
        _ => "plated",
    }
}

pub fn find(what: &str) -> Option<u8> {
    LIST.iter().copied().find(|k| key(*k) == what)
}

// What the screen calls it when it is struck.
pub fn told_name(code: u8) -> &'static str {
    match (kind_of(code), stage_of(code)) {
        (FLOOR, _) => "the floor",
        (WALL, 1) => "the wall frame",
        (WALL, 2) => "the plank wall",
        (WALL, _) => "the metal wall",
        (DOORWAY, 1) => "the doorway",
        (DOORWAY, 2) => "the door",
        (DOORWAY, _) => "the barred door",
        (WINDOW, 1) => "the window wall",
        (WINDOW, _) => "the boards",
        (FLIGHT, _) => "the stairs",
        (ROOF, _) => "the roof",
        _ => "the window plate",
    }
}

// The kind after this one among those that are placed, or `by` before it.
pub fn next(kind: u8, by: i32) -> u8 {
    let n = PLACED as i32;
    let at = LIST.iter().position(|k| *k == kind).unwrap_or(0) as i32;
    LIST[(((at + by) % n + n) % n) as usize]
}

// The kind in a row of the list.
pub fn placed(row: u8) -> u8 {
    LIST[(row % PLACED) as usize]
}

// Does it stand upright on the edge of a tile?
pub fn upright(kind: u8) -> bool {
    kind == WALL || kind == DOORWAY || kind == WINDOW || kind == PLATED
}

// Does it lie over what is under it, and keep the rain off?
pub fn covers(kind: u8) -> bool {
    kind == FLOOR || kind == ROOF
}

// Is it shut in by this, for who is in a room? Studs let the wind through; a hole for a door or a window does not count.
pub fn closes(code: u8) -> bool {
    let kind = kind_of(code);
    upright(kind) && (kind != WALL || stage_of(code) >= 2)
}

// Is the next stage begun of itself while the key is held on? Planks on the studs, and a board after a board, and the door in its frame; metal is asked for.
pub fn goes_on(kind: u8, count: u8) -> bool {
    match kind {
        WALL | DOORWAY => count == 1,
        WINDOW => count > 1 && count < 5,
        _ => false,
    }
}

// Has this much of its last stage's strength left it whole enough to give back what it cost? `left`: of all it bears, 0 to 1.
pub fn whole_enough(kind: u8, count: u8, left: f64) -> bool {
    let hp = left * strength(kind, count);
    count > 0 && hp - strength(kind, count - 1) > stage(kind, count - 1).hp * crate::building::WHOLE
}

// ---- shapes: boxes along the wall, across it, and up from its foot

#[derive(Clone, Copy)]
pub struct Solid {
    pub u: (f64, f64),
    pub v: (f64, f64),
    pub z: (f64, f64),
}

pub const MOST_SOLIDS: usize = 9;

#[derive(Clone, Copy)]
pub struct Solids {
    pub list: [Solid; MOST_SOLIDS],
    pub count: usize,
}

impl Solids {
    fn none() -> Solids {
        Solids { list: [Solid { u: (0.0, 0.0), v: (0.0, 0.0), z: (0.0, 0.0) }; MOST_SOLIDS], count: 0 }
    }

    fn push(&mut self, u: (f64, f64), v: (f64, f64), z: (f64, f64)) {
        if self.count < MOST_SOLIDS {
            self.list[self.count] = Solid { u: u, v: v, z: z };
            self.count += 1;
        }
    }
}

const SIDE: f64 = crate::building::SIDE;
const HALF: f64 = SIDE * 0.5;
const ACROSS: (f64, f64) = (-THIN, THIN);

pub fn tall(kind: u8) -> f64 {
    match kind {
        FLOOR | ROOF => DECK,
        FLIGHT => RISE,
        _ => HIGH,
    }
}

// Half of what it takes up across.
pub fn half_across(kind: u8) -> f64 {
    if upright(kind) { THIN } else { HALF }
}

// What stops bodies. `open`: the door is.
pub fn bodies(code: u8, open: bool) -> Solids {
    let mut s = Solids::none();
    match kind_of(code) {
        FLOOR | ROOF => s.push((-HALF, HALF), (-HALF, HALF), (0.0, DECK)),
        // (the steps of one that goes up the way the axis u points: which way it does is for blocks.rs)
        FLIGHT => {
            for k in 0..TREADS {
                let part = (k as f64) / (TREADS as f64);
                s.push((-HALF + SIDE * part, HALF), (-HALF, HALF), (0.0, RISE * (part + 1.0 / (TREADS as f64))));
            }
        }
        DOORWAY => {
            s.push((-HALF, -DOOR_HALF), ACROSS, (0.0, HIGH));
            s.push((DOOR_HALF, HALF), ACROSS, (0.0, HIGH));
            s.push((-DOOR_HALF, DOOR_HALF), ACROSS, (DOOR_HIGH, HIGH));
            if stage_of(code) >= HUNG && !open {
                s.push((-DOOR_HALF, DOOR_HALF), ACROSS, (0.0, DOOR_HIGH));
            }
        }
        _ => s.push((-HALF, HALF), ACROSS, (0.0, HIGH)),
    }
    s
}

// The hole of a window wall, which stops nothing but the camera: it does not stay out there looking in.
pub fn hole(code: u8) -> Option<Solid> {
    let kind = kind_of(code);
    if kind == WINDOW || kind == PLATED {
        Some(Solid { u: (-WINDOW_HALF, WINDOW_HALF), v: ACROSS, z: (SILL, HEAD) })
    } else {
        None
    }
}

// What stops sight and bullets: not the studs, nor what is open.
pub fn blinds(code: u8, open: bool) -> Solids {
    let (kind, count) = (kind_of(code), stage_of(code));
    if !upright(kind) || kind == DOORWAY || (kind == WALL && count >= 2) {
        return bodies(code, open);
    }
    let mut s = Solids::none();
    if kind == WALL {
        return s;
    }
    s.push((-HALF, HALF), ACROSS, (0.0, SILL));
    s.push((-HALF, HALF), ACROSS, (HEAD, HIGH));
    s.push((-HALF, -WINDOW_HALF), ACROSS, (SILL, HEAD));
    s.push((WINDOW_HALF, HALF), ACROSS, (SILL, HEAD));
    let over = (-WINDOW_HALF, WINDOW_HALF);
    if kind == PLATED {
        if count > 1 {
            s.push(over, ACROSS, (SILL, HEAD));
        }
    } else if structure::blocks_sight(structure::PLANKS, count - 1) {
        s.push(over, ACROSS, (SILL, HEAD));
    } else {
        for n in 1..count {
            let quarter = (HEAD - SILL) * 0.25;
            let z = SILL + quarter * (structure::plank_at(n - 1) as f64);
            s.push(over, ACROSS, (z, z + quarter));
        }
    }
    s
}
