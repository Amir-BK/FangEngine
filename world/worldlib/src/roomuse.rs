// roomuse - what a room is used for, as far as the look of its furniture goes (docs/design/bleak.md): an oilcloth is for a home, books for a
// home and a library, a public building's cupboards are steel lockers. Read off the building and the room when a mesh is made: a Piece says
// nothing of it, so what is saved, sent and laid out is as before. Only the richer look asks.

use worldgen::civic::{BARN, DINER, FUEL, LODGE, SHOP};
use worldgen::furnish::{Piece, BOOKSHELF, COUNTER, TABLE, WARDROBE};

use crate::civicrooms;
use crate::portside;
use crate::sheds;
use crate::sites;
use crate::terminal;
use crate::town::HouseSpec;
use crate::transmitter;

pub const HOME: u8 = 0; // oilcloth, books, wooden wardrobes
pub const DINER_ROOM: u8 = 1; // oilcloth
pub const STAFF: u8 = 2; // books still: a library, a teachers' room
pub const CLASS: u8 = 3; // school desks
pub const MESS: u8 = 4; // bare tables with a plate left
pub const OFFICE: u8 = 5; // files and binders
pub const SALES: u8 = 6; // a shop's goods, what is left of them
pub const STORE: u8 = 7; // crates, sacks, rope
pub const PARTS: u8 = 8; // boxes and spares
pub const LAB: u8 = 9; // jars and bottles
pub const BARN_STORE: u8 = 10; // as STORE, with its old wooden cupboard
pub const VESTRY: u8 = 11; // a church's cupboards, of dark wood

// Books on the shelves?
pub fn books(at: u8) -> bool {
    at == HOME || at == DINER_ROOM || at == STAFF
}

// Cupboards of steel?
pub fn lockers(at: u8) -> bool {
    at != HOME && at != DINER_ROOM && at != BARN_STORE && at != VESTRY
}

// The use of the room that the piece `p` of building `s` stands in; HOME for what looks the same everywhere.
pub fn of(s: &HouseSpec, p: &Piece) -> u8 {
    let civic = s.civic;
    if civic == 0 || worldgen::civic::flats(civic) || civic == LODGE || !(p.kind == TABLE || p.kind == BOOKSHELF || p.kind == WARDROBE || p.kind == COUNTER) {
        HOME
    } else if civicrooms::is(civic) {
        civicrooms::used_for(s, p.floor, p.room)
    } else if civic == SHOP {
        if p.room == 0 { SALES } else if p.room == 1 { STORE } else { OFFICE }
    } else if civic == FUEL {
        if p.room == 0 { SALES } else { STORE }
    } else if civic == DINER {
        DINER_ROOM
    } else if civic == BARN {
        BARN_STORE
    } else if crate::church::is(civic) {
        VESTRY
    } else if portside::is(civic) {
        portside_use(s, p)
    } else if terminal::is(civic) {
        if p.room == 3 { SALES } else { OFFICE }
    } else if transmitter::is(civic) {
        let kind = kind_of(&transmitter::plan(s), p);
        if kind == transmitter::STORE { STORE } else if kind == transmitter::OPERATOR { OFFICE } else { PARTS }
    } else if sheds::is(civic) || civic == sites::HANGAR || civic == sites::SHED {
        PARTS
    } else if civic == sites::STORE {
        STORE
    } else if civic == sites::CONTROL || civic == sites::GATEHOUSE {
        OFFICE
    } else {
        HOME // whatever else there is looks as it did
    }
}

fn kind_of(plan: &worldgen::houseplan::HousePlan, p: &Piece) -> u8 {
    if p.floor < plan.floors.len() && p.room < plan.floors[p.floor].rooms.len() { plan.floors[p.floor].rooms[p.room].kind } else { 0 }
}

fn portside_use(s: &HouseSpec, p: &Piece) -> u8 {
    if s.civic == worldgen::civic::LIGHT_KEEPER {
        return HOME;
    }
    if s.civic == worldgen::civic::WAREHOUSE {
        // (the foreman's office stands on the gallery)
        return if p.base > 0.0 { OFFICE } else { STORE };
    }
    if s.civic == worldgen::civic::FISH_HALL {
        return STORE;
    }
    OFFICE
}
