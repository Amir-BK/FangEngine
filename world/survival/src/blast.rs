// blast - the rules of what goes up (docs/design/destruction.md, "Explosives"): each kind's numbers, what it does to who stands there and to a wall at a distance,
// how a thing leaves the hand, and which one G takes. Pure: whom and what it meets is worldlib's survive_blast.rs. Lengths are game units (3 cm), times seconds,
// health is a person's 100, and walls are measured in the damage of rounds (breaking::bullets).

use crate::breaking;
use crate::item::{self, ItemId};

pub const GRENADE: u8 = 0;
pub const PIPE_BOMB: u8 = 1;
pub const CHARGE: u8 = 2;
pub const GAS: u8 = 3; // a gas bottle
pub const FUEL: u8 = 4; // a petrol pump, a tank of fuel, a car that burns
pub const CRASH: u8 = 5; // an aircraft that comes down
pub const KINDS: usize = 6;

#[derive(Clone, Copy)]
pub struct Blast {
    pub name: &'static str, // the console's word
    pub middle: f64, // what it takes from who stands on it,
    pub kills: f64,  // 100 as far as here,
    pub hurts: f64,  // and nothing from here on
    pub rounds: f64, // what it takes from a wall that it touches,
    pub reach: f64,  // and nothing from here on
    pub heard: f64,  // by zombies
    pub fuse: f64,   // seconds from the hand until it goes up (0: it has none, and goes up when it is hit)
    pub burns: f64,  // how wide the petrol lies that burns after it (0: none)
}

pub fn def(kind: u8) -> Blast {
    match kind {
        GRENADE => Blast { name: "grenade", middle: 160.0, kills: 100.0, hurts: 333.0, rounds: 40.0, reach: 70.0, heard: 3000.0, fuse: 4.0, burns: 0.0 },
        PIPE_BOMB => Blast { name: "pipe", middle: 200.0, kills: 150.0, hurts: 400.0, rounds: 60.0, reach: 100.0, heard: 3300.0, fuse: 6.0, burns: 0.0 },
        CHARGE => Blast { name: "charge", middle: 500.0, kills: 233.0, hurts: 600.0, rounds: 150.0, reach: 150.0, heard: 6000.0, fuse: 10.0, burns: 0.0 },
        GAS => Blast { name: "gas", middle: 220.0, kills: 167.0, hurts: 433.0, rounds: 70.0, reach: 120.0, heard: 3700.0, fuse: 0.0, burns: 60.0 },
        FUEL => Blast { name: "fuel", middle: 160.0, kills: 120.0, hurts: 333.0, rounds: 50.0, reach: 90.0, heard: 3000.0, fuse: 0.0, burns: 110.0 },
        _ => Blast { name: "crash", middle: 500.0, kills: 233.0, hurts: 600.0, rounds: 150.0, reach: 150.0, heard: 6000.0, fuse: 0.0, burns: 140.0 },
    }
}

pub fn named(word: &str) -> Option<u8> {
    for k in 0..KINDS as u8 {
        if def(k).name == word {
            return Some(k);
        }
    }
    None
}

pub const COVERED: f64 = 0.1; // of what it would take: who has a wall between,
pub const LYING: f64 = 0.5; // and who lies on the ground
pub const ZOMBIE: f64 = 0.021; // a zombie's hp for each of a person's 100 (a walker has 2.1)
pub const DAZED: f64 = 3.0; // seconds that everything sounds dull to who stood near and lives
pub const CHAIN: [f64; 2] = [0.15, 0.5]; // seconds until another that stands where this one kills goes up too, least and most

// What it takes from somebody so far from it, in the open.
pub fn harm(b: &Blast, d: f64) -> f64 {
    if d >= b.hurts {
        0.0
    } else if d <= b.kills {
        b.middle + (100.0 - b.middle) * (d.max(0.0) / b.kills)
    } else {
        let k = (b.hurts - d) / (b.hurts - b.kills);
        100.0 * k * k
    }
}

// And from what stands there, in rounds.
pub fn rounds(b: &Blast, d: f64) -> f64 {
    if d >= b.reach {
        0.0
    } else {
        let k = d.max(0.0) / b.reach;
        b.rounds * (1.0 - k * k)
    }
}

// How far round it a sheet of so many rounds' strength breaks that is `d` off at the nearest: a roof over it or under it. 0: it holds.
pub fn opens(b: &Blast, d: f64, bears: f64) -> f64 {
    let far = b.reach * b.reach * (1.0 - bears / b.rounds).max(0.0);
    (far - d * d).max(0.0).sqrt()
}

// How many rounds' damage breaks a thing of this stuff: what rounds take (breaking::bullets), and for what they do no harm a number of its own.
// 0: a blast leaves it as it is (rocks; a car has CAR).
pub fn strength(stuff: u8) -> f64 {
    let n = breaking::bullets(stuff);
    if n > 0.0 {
        return n;
    }
    match stuff {
        breaking::WINDOW | breaking::POTTERY | breaking::TRINKET => 4.0,
        breaking::LEAVES | breaking::CLOTH => 8.0,
        breaking::PLANKS | breaking::JOINERY => 16.0,
        breaking::DOOR => 24.0,
        breaking::APPLIANCE | breaking::MESH => 30.0,
        breaking::POST | breaking::LAMP => 45.0,
        breaking::PLATE | breaking::SHED => 60.0,
        _ => 0.0,
    }
}

// What a common car bears of a blast, in rounds (crash::stout: another one): a grenade beside it takes some 70 of 100, a pipe bomb all of it.
pub const CAR: f64 = 55.0;

// How dazed somebody is who lived through it, 0 to 1: the picture shakes and the ears ring by it.
pub fn dazes(b: &Blast, d: f64) -> f64 {
    (1.0 - (d - b.kills) / (b.hurts * 1.5 - b.kills)).max(0.0).min(1.0)
}

// ---- in the hand

pub const GRAVITY: f64 = 327.0;
pub const WAIT: f64 = 0.7; // seconds between two throws
pub const SHOWS: f64 = 0.15; // so long G is held before the picture shows where it will go: a tap throws at once
pub const LAYS: f64 = 85.0; // so far from the eye a thing is laid down or stuck on a wall

// How it leaves the hand.
#[derive(Clone, Copy)]
pub struct Throw {
    pub speed: f64,  // units a second; 0: it is laid down
    pub lift: f64,   // so much steeper than the cross-hair it goes
    pub bounce: f64, // of its speed towards what it strikes comes back
    pub slides: f64, // of its speed along it stays, at each blow
    pub rolls: f64,  // units a second it loses in a second on the ground
    pub half: f64,   // half as thick as it is
}

pub fn throw(what: ItemId) -> Throw {
    match what {
        // (thrown over the shoulder it rolls some 3 m on from where it strikes: farther, and nobody could aim with it)
        item::GRENADE => Throw { speed: 560.0, lift: 0.16, bounce: 0.32, slides: 0.42, rolls: 700.0, half: 2.2 },
        item::PIPE_BOMB => Throw { speed: 520.0, lift: 0.16, bounce: 0.22, slides: 0.38, rolls: 800.0, half: 1.6 },
        item::CHARGE => Throw { speed: 0.0, lift: 0.0, bounce: 0.0, slides: 0.0, rolls: 0.0, half: 2.4 },
        item::GAS_BOTTLE => Throw { speed: 0.0, lift: 0.0, bounce: 0.0, slides: 0.0, rolls: 0.0, half: 5.0 },
        // (it breaks on the first thing it meets: survive_fire.rs)
        _ => Throw { speed: 620.0, lift: 0.16, bounce: 0.0, slides: 0.0, rolls: 0.0, half: 1.3 },
    }
}

// What G throws or lays, in the order the wheel goes through it.
pub const ORDER: [ItemId; 5] = [item::FIRE_BOTTLE, item::GRENADE, item::PIPE_BOMB, item::CHARGE, item::GAS_BOTTLE];

// What goes up of it when its time has come; None: something else happens with it (a fire bottle burns, a gas bottle only stands there).
pub fn of_item(what: ItemId) -> Option<u8> {
    match what {
        item::GRENADE => Some(GRENADE),
        item::PIPE_BOMB => Some(PIPE_BOMB),
        item::CHARGE => Some(CHARGE),
        _ => None,
    }
}

// Which one it is after `turns` clicks of the wheel: `has[k]` says whether there is one of ORDER[k]. With none turned it stays the one chosen, as long as there is
// one of it. None: there is nothing.
pub fn chosen(now: ItemId, has: &[bool; 5], turns: i32) -> Option<ItemId> {
    let n = ORDER.len();
    let at = ORDER.iter().position(|i| *i == now).unwrap_or(0);
    if turns == 0 && has[at] {
        return Some(now);
    }
    let step = if turns < 0 { n - 1 } else { 1 };
    let mut k = at;
    for _i in 0..n {
        k = (k + step) % n;
        if has[k] {
            return Some(ORDER[k]);
        }
    }
    None
}
