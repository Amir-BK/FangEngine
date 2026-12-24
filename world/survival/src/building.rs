// building - the rules of what the player builds: the kinds of block, what each costs and what it bears. Ours, not ZombieGame's. Pure:
// where the blocks are is worldlib's blocks.rs, and how they are placed survive_build.rs.

use crate::breaking;
use crate::item::{self, ItemId};

pub const WOOD: u8 = 0; // a block of planks
pub const STAIRS: u8 = 1; // a flight of four steps, one block high
pub const METAL: u8 = 2; // a block of sheet metal
pub const DOOR: u8 = 3; // a door in its frame, two blocks high
pub const WINDOW: u8 = 4; // a wooden block with an opening to look and shoot through
pub const KINDS: u8 = 5;

pub const SIDE: f64 = 40.0; // game units: 1.2 m each way, so that two on each other are higher than a zombie
pub const REACH: f64 = 130.0; // from the chest
pub const EVERY: f64 = 0.22; // seconds from one to the next with the button held
pub const HEARD: f64 = 160.0; // how far the placing is heard
pub const MOST: usize = 1500; // blocks in a world
pub const WHOLE: f64 = 0.5; // one that has more of its strength left than this gives back what it cost
pub const TRIES: f64 = 2.0; // seconds a zombie looks for a way round before it beats on what is in its way

#[derive(Clone, Copy)]
pub struct KindDef {
    pub name: &'static str,
    pub item: ItemId, // what it is made of,
    pub cost: u16,    // and how many of them
    pub stuff: u8,    // breaking::*, for blows of the player's
    pub size: f64,    // how much stronger it is than a fence of that stuff
    pub hp: f64,      // for the blows of zombies, as a door's (door::HP)
}

pub fn def(kind: u8) -> KindDef {
    match kind {
        STAIRS => KindDef { name: "wooden stairs", item: item::WOOD, cost: 1, stuff: breaking::PLANKS, size: 1.5, hp: 8.0 },
        METAL => KindDef { name: "metal block", item: item::SCRAP, cost: 2, stuff: breaking::PLATE, size: 1.0, hp: 32.0 },
        DOOR => KindDef { name: "wooden door", item: item::WOOD, cost: 2, stuff: breaking::PLANKS, size: 2.0, hp: 12.0 },
        WINDOW => KindDef { name: "window", item: item::WOOD, cost: 1, stuff: breaking::PLANKS, size: 1.5, hp: 8.0 },
        _ => KindDef { name: "wooden block", item: item::WOOD, cost: 1, stuff: breaking::PLANKS, size: 1.5, hp: 8.0 },
    }
}

// How high it is.
pub fn tall(kind: u8) -> f64 {
    if kind == DOOR { SIDE * 2.0 } else { SIDE }
}

// The kind after this one, or `by` before it.
pub fn next(kind: u8, by: i32) -> u8 {
    let n = KINDS as i32;
    (((kind as i32 + by) % n + n) % n) as u8
}
