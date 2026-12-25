// fit - what a gun is like with what is fitted to it, and how parts go on and come off (docs/design/arms.md, "What is fitted"). Everything that
// shoots, loads, aims or listens asks for these numbers (`Tuned`) and never for a part by its name. Pure, like weapon. A move is made on copies
// of what is fitted, the bag and the loaded rounds, which take their place only when every step has gone through: a "no" changes nothing and
// nothing is made or lost. Owner: the fight slice.

use crate::bag::{self, Bag, Cell, Entry, Stack, HANDS};
use crate::ballistics;
use crate::item::{self, ItemId};
use crate::weapon;

// The places of a gun, as they are numbered and drawn.
pub const MUZZLE: usize = 0;
pub const SIGHT: usize = 1;
pub const RAIL: usize = 2;
pub const MAGAZINE: usize = 3;
pub const SLOTS: usize = 4;
pub const SLOT_WORDS: [&str; SLOTS] = ["muzzle", "sight", "rail", "magazine"];

// The rounds that are loaded, for every kind of gun.
pub type Loaded = [u16; weapon::COUNT];

// What a part's place is; None: it is no part.
pub fn slot_of(what: ItemId) -> Option<usize> {
    if what == item::SUPPRESSOR || what == item::MUFFLER {
        Some(MUZZLE)
    } else if what == item::RED_DOT || what == item::SCOPE {
        Some(SIGHT)
    } else if what == item::FOREGRIP || what == item::BIPOD {
        Some(RAIL)
    } else if what == item::BIG_MAGAZINE {
        Some(MAGAZINE)
    } else {
        None
    }
}

// The parts a gun takes, a bit each, in the order of the parts' ids.
const SUP: u8 = 1;
const MUF: u8 = 2;
const DOT: u8 = 4;
const SCO: u8 = 8;
const GRIP: u8 = 16;
const BI: u8 = 32;
const BIG: u8 = 64;

// The design's table, a row for every kind in the order of the ids, so that a new kind of weapon has to be given its row.
const TAKES: [u8; weapon::COUNT] = [
    0,                                       // fists
    0,                                       // bat
    0,                                       // knife
    0,                                       // hatchet
    SUP | MUF | DOT | BIG,                   // pistol
    DOT,                                     // shotgun
    SUP | BI,                                // hunting rifle (it has its scope)
    SUP | SCO | BI,                          // Mosin
    DOT | BI,                                // Garand
    0,                                       // Winchester
    SUP | MUF | DOT | GRIP | BIG,            // submachine gun
    0,                                       // nail bat
    0,                                       // spear
    SUP | MUF | DOT | SCO | GRIP | BI | BIG, // AK-47
    SUP | MUF | DOT | SCO | GRIP | BI | BIG, // service rifle
    0,                                       // revolver
    0,                                       // sawn-off
    DOT | SCO,                               // crossbow
    0,                                       // machete
    0,                                       // fire axe
    0,                                       // crowbar
    0,                                       // sledgehammer
];

fn takes(w: u8) -> u8 {
    if (w as usize) < weapon::COUNT { TAKES[w as usize] } else { 0 }
}

// Does the part go on a gun of this kind?
pub fn fits(w: u8, part: ItemId) -> bool {
    slot_of(part).is_some() && takes(w) & (1u8 << (part - item::SUPPRESSOR)) != 0
}

// Has a gun of this kind this place at all?
pub fn has(w: u8, slot: usize) -> bool {
    let places: [u8; SLOTS] = [SUP | MUF, DOT | SCO, GRIP | BI, BIG];
    slot < SLOTS && takes(w) & places[slot] != 0
}

pub fn takes_parts(w: u8) -> bool {
    takes(w) != 0
}

// The first part that goes into a place of a gun: what an empty one is shown by.
pub fn usual(w: u8, slot: usize) -> Option<ItemId> {
    for part in item::SUPPRESSOR..item::BIG_MAGAZINE + 1 {
        if slot_of(part) == Some(slot) && fits(w, part) {
            return Some(part);
        }
    }
    None
}

// What is on each kind of gun. A part that is fitted is in no bag.
#[derive(Clone, Copy, PartialEq)]
pub struct Fitted {
    parts: [[Option<ItemId>; SLOTS]; weapon::COUNT],
}

impl Fitted {
    pub fn new() -> Fitted {
        Fitted { parts: [[None; SLOTS]; weapon::COUNT] }
    }

    // What is on a kind of gun, by its places.
    pub fn on(&self, w: u8) -> [Option<ItemId>; SLOTS] {
        if (w as usize) < weapon::COUNT { self.parts[w as usize] } else { [None; SLOTS] }
    }

    // Is nothing on any gun?
    pub fn is_empty(&self) -> bool {
        for w in 0..weapon::COUNT {
            for k in 0..SLOTS {
                if self.parts[w][k].is_some() {
                    return false;
                }
            }
        }
        true
    }
}

#[derive(Clone, Copy)]
pub struct Tuned {
    pub noise: f64,    // how far a shot is heard, as WeaponDef::noise
    pub flash: bool,   // there is one at the muzzle
    pub magazine: u16, // rounds it holds
    pub reload: f64,   // seconds
    pub sway: f64,     // times ballistics::sway
    pub climb: f64,    // radians, as ballistics::climb
    pub bloom: f64,    // times weapon::BLOOM_STEP: how fast a burst spreads
    pub stray: f64,    // radians more that a shot may stray
    pub scope: bool,   // its sights are a scope,
    pub dot: bool,     // or a red dot (neither: its own irons)
}

// A gun as it is found, with nothing on it. (A crossbow has no flash, and the service rifle's burst spreads more slowly, as in the original.)
pub fn plain(w: u8) -> Tuned {
    let d = weapon::def(w);
    Tuned { noise: d.noise, flash: w != weapon::CROSSBOW, magazine: d.magazine, reload: d.reload, sway: 1.0, climb: ballistics::climb(w), bloom: if w == weapon::CARBINE { 0.7 } else { 1.0 }, stray: 0.0, scope: w == weapon::RIFLE, dot: false }
}

// A suppressor takes less off a rifle's noise than off a pistol's.
fn rifle(w: u8) -> bool {
    w == weapon::RIFLE || w == weapon::MOSIN || w == weapon::GARAND || w == weapon::AK || w == weapon::CARBINE
}

// The gun with these parts on it, the shooter lying or not. With nothing on it: `plain`, to the last bit.
pub fn tuned(w: u8, on: [Option<ItemId>; SLOTS], lying: bool) -> Tuned {
    let mut t = plain(w);
    if let Some(p) = on[MUZZLE] {
        t.flash = false;
        if p == item::SUPPRESSOR {
            t.noise *= if rifle(w) { 0.5 } else { 0.35 };
        } else {
            t.noise *= 0.6;
            t.stray += 0.004;
        }
    }
    if let Some(p) = on[SIGHT] {
        if p == item::RED_DOT {
            t.dot = true;
            t.sway *= 0.8;
        } else {
            t.scope = true;
        }
    }
    if let Some(p) = on[RAIL] {
        if p == item::FOREGRIP {
            t.climb *= 0.7;
            t.bloom *= 0.7;
            t.sway *= 0.9;
        } else if lying {
            t.sway *= 0.35;
            t.climb *= 0.4;
        }
    }
    if on[MAGAZINE].is_some() {
        t.magazine += t.magazine / 2;
        t.reload *= 1.15;
    }
    t
}

// How much a reload puts into a magazine that holds `magazine`, with `loaded` in it and `reserve` rounds in the bag. (With more loaded than it
// holds: nothing.)
pub fn reload_amount(magazine: u16, loaded: u16, reserve: u32) -> u16 {
    let room = if loaded < magazine { (magazine - loaded) as u32 } else { 0 };
    room.min(reserve) as u16
}

// weapon::bloom_after_shot for a gun whose burst spreads `factor` times as fast.
pub fn bloom_after(bloom: f64, factor: f64) -> f64 {
    (bloom + weapon::BLOOM_STEP * factor).min(weapon::BLOOM_MAX)
}

// What the screen says of a part that does not go on the gun in the hands, a line for every kind.
const NO_FIT: [&str; weapon::COUNT] = [
    "That does not fit fists",
    "That does not fit the bat",
    "That does not fit the knife",
    "That does not fit the hatchet",
    "That does not fit the pistol",
    "That does not fit the shotgun",
    "That does not fit the hunting rifle",
    "That does not fit the Mosin-Nagant",
    "That does not fit the M1 Garand",
    "That does not fit the Winchester",
    "That does not fit the submachine gun",
    "That does not fit the nail bat",
    "That does not fit the spear",
    "That does not fit the AK-47",
    "That does not fit the service rifle",
    "That does not fit the revolver",
    "That does not fit the sawn-off",
    "That does not fit the crossbow",
    "That does not fit the machete",
    "That does not fit the fire axe",
    "That does not fit the crowbar",
    "That does not fit the sledgehammer",
];

pub fn no_fit_words(w: u8) -> &'static str {
    NO_FIT[(w as usize).min(weapon::COUNT - 1)]
}

// ---- moves ----------------------------------------------------------------------------------------------------------

// Where a part that comes off goes.
#[derive(Clone, Copy)]
pub enum Dest {
    Room,             // wherever there is room in the bag
    Cell(Cell, bool), // that cell, turned or not
    Ground,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Done {
    Nothing,             // there is no such move; nothing has changed
    NoFit,               // the part does not go on this gun; nothing has changed
    NoRoom,              // there is no room for what would come off; nothing has changed
    Yes(Option<ItemId>), // done; a part that now has to be laid on the ground
}

// Puts up to `n` of an item into the bag, but not into the hands, which are no room here; answers how many did not go in.
fn stow(list: &mut Vec<Entry>, what: ItemId, n: u16) -> u16 {
    let held = bag::index_in(list, Cell::on(HANDS)).is_some();
    let mut left = n;
    while left > 0 {
        let mut with = list.clone();
        if bag::add(&mut with, what, 1) == 0 || (!held && bag::index_in(&with, Cell::on(HANDS)).is_some()) {
            break;
        }
        *list = with;
        left -= 1;
    }
    left
}

// The part in `from` of the bag goes onto the gun of kind `w`; what was in its place comes into the bag.
pub fn put_on(fitted: &mut Fitted, bag: &mut Bag, w: u8, from: Cell) -> Done {
    let e = match bag.get(from) {
        Some(e) => e,
        None => return Done::Nothing,
    };
    let slot = match slot_of(e.item) {
        Some(s) => s,
        None => return Done::Nothing,
    };
    if !fits(w, e.item) {
        return Done::NoFit;
    }
    let old = fitted.on(w)[slot];
    if old == Some(e.item) {
        return Done::Nothing;
    }
    let mut with = bag.copy();
    let _ = with.take(from, 1);
    if let Some(p) = old {
        // (into the cell the new one has left, if it goes there)
        let mut back: Vec<Entry> = Vec::new();
        back.push(bag::loose(p, 1));
        if (from.place == HANDS || !bag::transfer(&mut back, Cell::on(HANDS), 1, &mut with.list, from, false)) && stow(&mut with.list, p, 1) > 0 {
            return Done::NoRoom;
        }
    }
    *bag = with;
    fitted.parts[w as usize][slot] = Some(e.item);
    Done::Yes(None)
}

// What is in `slot` of the gun of kind `w` comes off, to `to`. With the extended magazine come the rounds that the short one does not hold,
// into the bag: without room for them it stays on.
pub fn take_off(fitted: &mut Fitted, bag: &mut Bag, loaded: &mut Loaded, w: u8, slot: usize, to: Dest) -> Done {
    if (w as usize) >= weapon::COUNT || slot >= SLOTS {
        return Done::Nothing;
    }
    let part = match fitted.parts[w as usize][slot] {
        Some(p) => p,
        None => return Done::Nothing,
    };
    let mut with = bag.copy();
    let mut fall = None;
    match to {
        Dest::Room => {
            if stow(&mut with.list, part, 1) > 0 {
                return Done::NoRoom;
            }
        }
        Dest::Cell(cell, turned) => {
            let mut off: Vec<Entry> = Vec::new();
            off.push(bag::loose(part, 1));
            // (the hands are where the gun is)
            if cell.place == HANDS || !bag::transfer(&mut off, Cell::on(HANDS), 1, &mut with.list, cell, turned) {
                return Done::NoRoom;
            }
        }
        Dest::Ground => fall = Some(part),
    }
    let mut rounds = loaded[w as usize];
    if slot == MAGAZINE {
        let def = weapon::def(w);
        if rounds > def.magazine {
            if stow(&mut with.list, def.ammo, rounds - def.magazine) > 0 {
                return Done::NoRoom;
            }
            rounds = def.magazine;
        }
    }
    *bag = with;
    loaded[w as usize] = rounds;
    fitted.parts[w as usize][slot] = None;
    Done::Yes(fall)
}

// Is there a gun of this kind in the bag?
fn carried(bag: &Bag, w: u8) -> bool {
    for i in 0..bag.list.len() {
        if item::def(bag.list[i].item).weapon == w {
            return true;
        }
    }
    false
}

// The parts of a kind of gun of which none is in the bag any more come into the bag, and so do the rounds that are loaded beyond what the gun
// holds without them. What has no room is put into `left`, to lie at the player's feet.
pub fn let_go(fitted: &mut Fitted, bag: &mut Bag, loaded: &mut Loaded, left: &mut Vec<Stack>) {
    for w in 0..weapon::COUNT {
        let on = fitted.parts[w];
        if (on[0].is_none() && on[1].is_none() && on[2].is_none() && on[3].is_none()) || carried(bag, w as u8) {
            continue;
        }
        for k in 0..SLOTS {
            if let Some(p) = on[k] {
                if stow(&mut bag.list, p, 1) > 0 {
                    left.push(Stack { item: p, count: 1 });
                }
                fitted.parts[w][k] = None;
            }
        }
        let def = weapon::def(w as u8);
        if on[MAGAZINE].is_some() && loaded[w] > def.magazine {
            let over = stow(&mut bag.list, def.ammo, loaded[w] - def.magazine);
            if over > 0 {
                left.push(Stack { item: def.ammo, count: over });
            }
            loaded[w] = def.magazine;
        }
    }
}
