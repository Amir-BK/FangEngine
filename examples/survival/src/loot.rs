// loot - what is found where: the containers of a house by room and kind, and what a dead zombie carries. From ZombieGame's
// public/loot-table.js, loot-rules.js and containers.js (the tables here are written to the same numbers). The same seed gives the
// same content. Owner: the loot slice.

use fang::rng::Rng;

use crate::bag::Stack;
use crate::item;

pub const SEARCH_SECONDS: f64 = 2.5;
pub const BODY_SECONDS: f64 = 1.5;
pub const REACH: f64 = 50.0; // to a cupboard or a thing on the ground
pub const BODY_REACH: f64 = 70.0;

// The pieces of furniture that hold things, by worldgen::furnish's numbering of kinds.
pub const NIGHTSTAND: u8 = 1;
pub const WARDROBE: u8 = 3;
pub const DRESSER: u8 = 4;
pub const DESK: u8 = 5;
pub const BOOKSHELF: u8 = 7;
pub const COUNTER: u8 = 14;
pub const FRIDGE: u8 = 16;
pub const SHOE_CABINET: u8 = 25;

pub fn searchable(piece: u8) -> bool {
    piece == NIGHTSTAND || piece == WARDROBE || piece == DRESSER || piece == DESK || piece == BOOKSHELF || piece == COUNTER || piece == FRIDGE || piece == SHOE_CABINET
}

pub fn container_name(piece: u8) -> &'static str {
    match piece {
        NIGHTSTAND => "nightstand",
        WARDROBE => "wardrobe",
        DRESSER => "dresser",
        DESK => "desk",
        BOOKSHELF => "bookshelf",
        COUNTER => "counter",
        FRIDGE => "fridge",
        SHOE_CABINET => "shoe cabinet",
        _ => "cupboard",
    }
}

fn push(out: &mut Vec<Stack>, what: item::ItemId, count: u16) {
    out.push(Stack { item: what, count: count });
}

// What one container holds: `seed` is the container's own (from the world's seed and where it stands), `room` worldgen's
// houseplan room kind. The stub knows one table.
pub fn contents(seed: u32, piece: u8, _room: u8, out: &mut Vec<Stack>) {
    out.clear();
    let mut rng = Rng::new(seed | 1);
    if piece == FRIDGE || piece == COUNTER {
        push(out, item::BEANS, 1);
        if rng.next_f32() < 0.5 {
            push(out, item::WATER, 1);
        }
    } else if rng.next_f32() < 0.3 {
        push(out, item::BANDAGE, 1);
    }
}

// What a dead zombie of a kind carries.
pub fn body_contents(seed: u32, _kind: u8, out: &mut Vec<Stack>) {
    out.clear();
    let mut rng = Rng::new(seed | 1);
    if rng.next_f32() < 0.25 {
        push(out, item::AMMO_9, 3);
    }
}
