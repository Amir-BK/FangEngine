// breaking - the rules of breaking what stands about: how many blows of which weapon a fence, a tree, a lamp or a piece of a house's wall
// bears, and what is left of it. Ours, not ZombieGame's. Pure: where the things are, and what is hit, is worldlib's breakwall.rs and
// survive_break.rs.

use crate::item::{self, ItemId};
use crate::weapon;

pub const LEAVES: u8 = 0; // a hedge, a shrub
pub const PLANKS: u8 = 1; // a fence, a bench
pub const POST: u8 = 2; // a mailbox, a bin, a sign, a hydrant, a washing line's posts
pub const TREE: u8 = 3;
pub const LAMP: u8 = 4;
pub const SHED: u8 = 5;
pub const WINDOW: u8 = 6; // its frame and bars
pub const PARTITION: u8 = 7; // a wall between rooms
pub const SIDING: u8 = 8; // the outer walls, by what they are made of
pub const RENDER: u8 = 9;
pub const BRICK: u8 = 10;
pub const PLATE: u8 = 11; // sheet metal, which only the player builds with (building.rs)
pub const JOINERY: u8 = 12; // furniture of wood
pub const CLOTH: u8 = 13; // a sofa, an armchair
pub const APPLIANCE: u8 = 14; // a fridge, a stove
pub const POTTERY: u8 = 15; // a bath, a basin
pub const TRINKET: u8 = 16; // lamps, pictures, plants, a television
pub const DOOR: u8 = 17;
pub const STONE: u8 = 18; // a rock
pub const CAR: u8 = 19;
pub const CONCRETE: u8 = 20; // the outer walls of public buildings
pub const MESH: u8 = 21; // chain-link with barbed wire over it: an airfield's fence
pub const STUFFS: usize = 22;

pub const KNOCK: f64 = 300.0; // how far a blow on something is heard, as one on a door,
pub const CRASH: f64 = 480.0; // and how far when it gives way

pub fn name(stuff: u8) -> &'static str {
    match stuff {
        LEAVES => "the bush",
        PLANKS => "the wood",
        POST => "the post",
        TREE => "the tree",
        LAMP => "the lamp",
        SHED => "the shed",
        WINDOW => "the window",
        BRICK => "the brick wall",
        PLATE => "the metal",
        JOINERY | CLOTH | APPLIANCE | POTTERY | TRINKET => "the furniture",
        DOOR => "the door",
        STONE => "the rock",
        CAR => "the car",
        CONCRETE => "the concrete wall",
        MESH => "the fence",
        _ => "the wall",
    }
}

// How many blows of weapon `w` it bears; 0: it takes no harm from them. An axe is for wood, a bat breaks plaster nearly as well, and
// fists get through a hedge or a fence at most, and in time through a wall between rooms.
pub fn blows(w: u8, stuff: u8) -> f64 {
    let row = row_of(w).unwrap_or([0.0; STUFFS]);
    row[stuff as usize % STUFFS]
}

// A weapon's line of that, if it has one (a gun has none).
pub fn row_of(w: u8) -> Option<[f64; STUFFS]> {
    Some(match w {
        weapon::BAT | weapon::NAIL_BAT => [3.0, 4.0, 5.0, 24.0, 12.0, 12.0, 1.0, 6.0, 10.0, 10.0, 20.0, 16.0, 5.0, 6.0, 10.0, 3.0, 1.0, 8.0, 0.0, 22.0, 24.0, 14.0],
        weapon::HATCHET => [2.0, 2.0, 4.0, 8.0, 14.0, 6.0, 1.0, 4.0, 5.0, 8.0, 16.0, 18.0, 4.0, 4.0, 12.0, 4.0, 1.0, 5.0, 16.0, 26.0, 20.0, 7.0],
        weapon::SPEAR => [2.0, 8.0, 0.0, 0.0, 0.0, 0.0, 1.0, 12.0, 0.0, 0.0, 0.0, 0.0, 12.0, 6.0, 0.0, 0.0, 1.0, 16.0, 0.0, 0.0, 0.0, 0.0],
        weapon::KNIFE => [2.0, 12.0, 0.0, 0.0, 0.0, 0.0, 1.0, 16.0, 0.0, 0.0, 0.0, 0.0, 14.0, 8.0, 0.0, 0.0, 1.0, 24.0, 0.0, 0.0, 0.0, 0.0],
        weapon::FISTS => [6.0, 10.0, 0.0, 0.0, 0.0, 0.0, 2.0, 20.0, 0.0, 0.0, 0.0, 0.0, 14.0, 0.0, 0.0, 0.0, 2.0, 24.0, 0.0, 0.0, 0.0, 0.0],
        // leaves, planks, post, tree, lamp, shed, window, partition, siding, render, brick, plate; joinery, cloth, appliance, pottery, trinket, door, stone, car, concrete, mesh
        weapon::MACHETE => [2.0, 5.0, 12.0, 24.0, 0.0, 20.0, 1.0, 12.0, 20.0, 0.0, 0.0, 0.0, 10.0, 3.0, 0.0, 0.0, 1.0, 14.0, 0.0, 0.0, 0.0, 10.0],
        weapon::FIRE_AXE => [1.0, 2.0, 3.0, 5.0, 10.0, 4.0, 1.0, 3.0, 4.0, 6.0, 11.0, 12.0, 3.0, 3.0, 8.0, 3.0, 1.0, 3.0, 11.0, 17.0, 14.0, 4.0],
        weapon::CROWBAR => [3.0, 1.0, 2.0, 16.0, 9.0, 3.0, 1.0, 5.0, 7.0, 8.0, 14.0, 12.0, 5.0, 7.0, 8.0, 3.0, 1.0, 3.0, 20.0, 18.0, 18.0, 6.0],
        weapon::SLEDGE => [3.0, 2.0, 3.0, 16.0, 6.0, 4.0, 1.0, 3.0, 4.0, 4.0, 9.0, 9.0, 3.0, 5.0, 5.0, 1.0, 1.0, 3.0, 7.0, 12.0, 10.0, 5.0],
        _ => return None,
    })
}

// How much damage of bullets it bears (weapon::WeaponDef::damage each); 0: they do it no harm.
pub fn bullets(stuff: u8) -> f64 {
    match stuff {
        TREE => 30.0,
        PARTITION => 12.0,
        SIDING => 16.0,
        RENDER => 18.0,
        BRICK => 45.0,
        CONCRETE => 60.0,
        _ => 0.0,
    }
}

// The part of its strength that one blow takes, and one bullet. `size`: how much stronger it is than one of its kind (a thick tree).
pub fn blow(w: u8, stuff: u8, size: f64) -> f64 {
    let n = blows(w, stuff);
    if n <= 0.0 { 0.0 } else { 1.0 / (n * size) }
}

pub fn bullet(w: u8, stuff: u8, size: f64) -> f64 {
    worn(weapon::def(w).damage, stuff, size)
}

// The same of a bullet that does this much damage where it hits (one that has flown: ballistics::damage).
pub fn worn(damage: f64, stuff: u8, size: f64) -> f64 {
    let n = bullets(stuff);
    if n <= 0.0 { 0.0 } else { damage / (n * size) }
}

// Of a tree whose trunk has this radius.
pub fn tree_size(radius: f64) -> f64 {
    (radius / 9.0).max(0.6).min(2.5)
}

// Does it ring when it is struck?
pub fn is_metal(stuff: u8) -> bool {
    stuff == LAMP || stuff == POST || stuff == PLATE || stuff == APPLIANCE || stuff == CAR || stuff == MESH
}

// Of a rock of this radius.
pub fn rock_size(radius: f64) -> f64 {
    (radius / 30.0).max(0.5).min(2.5)
}

// What can be picked up where it stood: up to two kinds of thing, and how many (0: none).
pub fn remains(stuff: u8, size: f64) -> [(ItemId, u16); 2] {
    let none = (item::WOOD, 0);
    match stuff {
        PLANKS => [(item::WOOD, 1), none],
        POST | PLATE | MESH => [(item::SCRAP, 1), none],
        TREE => [(item::WOOD, (3.0 * size + 0.5).floor().max(2.0) as u16), none],
        LAMP => [(item::SCRAP, 2), none],
        SHED => [(item::WOOD, 4), (item::NAILS, 6)],
        PARTITION => [(item::WOOD, 1), none],
        SIDING | RENDER => [(item::WOOD, 1), (item::NAILS, 2)],
        JOINERY => [(item::WOOD, if size < 1.0 { 1 } else { 2 }), if size < 1.0 { none } else { (item::NAILS, 2) }],
        CLOTH => [(item::CLOTH, 2), (item::WOOD, 1)],
        APPLIANCE => [(item::SCRAP, 3), none],
        CAR => [(item::SCRAP, if size < 1.0 { 4 } else { 8 }), (item::CLOTH, if size < 1.0 { 1 } else { 2 })], // (of a burnt shell half)
        CONCRETE => [(item::SCRAP, 1), none],
        DOOR => [(item::WOOD, 2), (item::NAILS, 2)],
        _ => [none, none],
    }
}
