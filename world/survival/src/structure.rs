// structure - the pure rules of player building with world blueprints (docs/design/player-building.md, tier 0): what a house is made
// fast with, stage by stage: what each stage costs, how long it takes, how far it is heard and what it bears. No world, no drawing, no
// clock. Where the pieces are, and who builds and breaks them, is worldlib's survive_fortify.rs. Ours, not ZombieGame's.

use crate::breaking;
use crate::building;
use crate::item::{self, ItemId};

pub const PLANKS: u8 = 0; // boards across a window: one to four
pub const PLATE: u8 = 1; // or a sheet of scrap metal over it
pub const PATCH: u8 = 2; // over a hole in a wall, or where a door was: nailers, planks, a sheet of metal
pub const BAR: u8 = 3; // behind a shut door: a beam in brackets, then plated
pub const KINDS: u8 = 4;

pub const MAX_PARTS: usize = 3;
pub const REACH: f64 = 62.0; // game units from the face of the wall, as at a window one climbs out of
pub const SIDE: f64 = 14.0; // so far beside the opening one still gets hold of it
pub const LEAVES: f64 = 30.0; // who works at a piece may step this much farther off before it stops
pub const MOST: usize = 600; // pieces in a world
pub const TICK: f64 = 0.55; // seconds from one hammer blow to the next, as in crafting
pub const TAKE_DOWN: f64 = 0.9; // seconds to take a stage down again
pub const TAKE_HEARD: f64 = 160.0;

#[derive(Clone, Copy, PartialEq)]
pub struct Part {
    pub item: ItemId,
    pub count: u16,
}

// One stage of a piece.
#[derive(Clone, Copy)]
pub struct Stage {
    pub name: &'static str,
    pub parts: [Part; MAX_PARTS], // (a count of 0: none)
    pub hp: f64,                  // what it adds, in the blows of a walker (door::blow)
    pub seconds: f64,
    pub noise: f64,
    pub stuff: u8, // breaking::*
}

pub(crate) fn stage_of(name: &'static str, wood: u16, nails: u16, scrap: u16, tape: u16, hp: f64, seconds: f64, noise: f64) -> Stage {
    let mut parts = [Part { item: item::WOOD, count: 0 }; MAX_PARTS];
    let mut n = 0;
    for (id, count) in [(item::WOOD, wood), (item::SCRAP, scrap), (item::NAILS, nails), (item::TAPE, tape)] {
        if count > 0 && n < MAX_PARTS {
            parts[n] = Part { item: id, count: count };
            n += 1;
        }
    }
    Stage { name: name, parts: parts, hp: hp, seconds: seconds, noise: noise, stuff: if scrap > 0 { breaking::PLATE } else { breaking::PLANKS } }
}

pub fn stages(kind: u8) -> u8 {
    match kind {
        PLANKS => 4,
        PLATE => 1,
        PATCH => 3,
        _ => 2,
    }
}

// Stage `n` of a kind, the first is 0.
pub fn stage(kind: u8, n: u8) -> Stage {
    match (kind, n) {
        (PLANKS, _) => stage_of("window plank", 1, 2, 0, 0, 4.0, 1.2, 210.0),
        (PLATE, _) => stage_of("window plate", 0, 2, 1, 1, 24.0, 2.4, 280.0),
        (PATCH, 0) => stage_of("nailers", 1, 2, 0, 0, 7.0, 1.2, 240.0),
        (PATCH, 1) => stage_of("wall planks", 1, 2, 0, 0, 7.0, 1.4, 240.0),
        (PATCH, _) => stage_of("wall plate", 0, 2, 2, 0, 18.0, 2.4, 300.0),
        (_, 0) => stage_of("door bar", 1, 2, 0, 0, 15.0, 1.8, 220.0),
        _ => stage_of("bar plate", 0, 0, 1, 0, 12.0, 1.4, 220.0),
    }
}

// What a piece is called in the list of the bag window.
pub fn name(kind: u8) -> &'static str {
    match kind {
        PLANKS => "Window planks",
        PLATE => "Window plate",
        PATCH => "Wall patch",
        _ => "Door bar",
    }
}

pub fn key(kind: u8) -> &'static str {
    match kind {
        PLANKS => "planks",
        PLATE => "plate",
        PATCH => "patch",
        _ => "bar",
    }
}

pub fn find(what: &str) -> Option<u8> {
    for k in 0..KINDS {
        if key(k) == what {
            return Some(k);
        }
    }
    None
}

// What the first `count` stages bear together.
pub fn strength(kind: u8, count: u8) -> f64 {
    let mut sum = 0.0;
    for n in 0..count.min(stages(kind)) {
        sum += stage(kind, n).hp;
    }
    sum
}

// How many stages still stand of a piece that bears `hp`: the last one put up is the first to go.
pub fn standing(kind: u8, hp: f64) -> u8 {
    let mut n = 0;
    while n < stages(kind) && strength(kind, n) < hp - 1.0e-6 {
        n += 1;
    }
    n
}

// Does it stop all that is seen through the opening, or only what a board covers?
pub fn blocks_sight(kind: u8, count: u8) -> bool {
    match kind {
        PLANKS => count >= 3,
        PLATE => count >= 1,
        PATCH => count >= 2,
        _ => false,
    }
}

// Which quarter of a window's height the plank put up as number `n` (from 0) covers, from the bottom: the third closes what was open
// between the first two, and all but the lowest quarter is shut then.
pub fn plank_at(n: u8) -> u8 {
    match n % 4 {
        0 => 3,
        1 => 1,
        2 => 2,
        _ => 0,
    }
}

// Is the next stage begun of itself while the key is held on? A board after a board, and the planks on the nailers; metal is asked for.
pub fn goes_on(kind: u8, count: u8) -> bool {
    match kind {
        PLANKS => count > 0 && count < 4,
        PATCH => count == 1,
        _ => false,
    }
}

// The outermost stage: what a blow meets, and how much stronger it is than a fence of that stuff (building.rs has the same measure).
pub fn face(kind: u8, count: u8) -> (u8, f64) {
    let s = stage(kind, if count > 0 { count - 1 } else { 0 });
    let hp = strength(kind, count);
    if s.stuff == breaking::PLATE { (s.stuff, hp / building::def(building::METAL).hp) } else { (s.stuff, hp / building::def(building::WOOD).hp) }
}

// How many of part `k` are still to come.
pub fn missing(s: &Stage, filled: &[u16; MAX_PARTS], k: usize) -> u16 {
    if s.parts[k].count > filled[k] { s.parts[k].count - filled[k] } else { 0 }
}

pub fn all_fed(s: &Stage, filled: &[u16; MAX_PARTS]) -> bool {
    (0..MAX_PARTS).all(|k| missing(s, filled, k) == 0)
}

// The part an item goes to, if any of it is still to come.
pub fn part_for(s: &Stage, filled: &[u16; MAX_PARTS], id: ItemId) -> Option<usize> {
    for k in 0..MAX_PARTS {
        if s.parts[k].item == id && missing(s, filled, k) > 0 {
            return Some(k);
        }
    }
    None
}

// Has this much of its last stage's strength left it whole enough to give back what it cost?
pub fn whole_enough(kind: u8, count: u8, hp: f64) -> bool {
    count > 0 && hp - strength(kind, count - 1) > stage(kind, count - 1).hp * building::WHOLE
}
