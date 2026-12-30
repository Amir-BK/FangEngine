// camp - the pure rules of what is crafted to stand in the world (docs/design/player-building.md, tier 2): how large each thing is, what
// it bears, what it gives back when it is taken apart, how a rain barrel fills, and what a storage crate holds. How each is made is
// craft.rs's; where they stand, and who uses and breaks them, is worldlib's survive_craft.rs and survive_camp.rs. Ours, not ZombieGame's.

use crate::breaking;
use crate::building;
use crate::craft::{self, Output, MAX_PARTS, PROP_BARREL, PROP_CAMPFIRE, PROP_CRATE, PROP_SNARE, PROP_SPIKES, PROP_WORKBENCH, PROP_WORK_LIGHT};
use crate::item::{self, ItemId};

// A crate has the room of the largest pack, and takes what that takes: the rules of the bag know it as one.
pub const CRATE_AS: ItemId = item::TACTICAL_PACK;

pub const BARREL_HOLDS: f64 = 10.0; // drinks
pub const DRINK: f64 = 20.0; // water one of them gives, of needs::MAX: half a bottle
pub const BOTTLE: f64 = 2.0; // drinks that go into a bottle, or into half a canteen: what one gives (40) is two of these
pub const FILL_SECONDS: f64 = 50.0; // of full rain for one
pub const TAKE_APART: f64 = 1.8; // seconds
pub const TAKE_HEARD: f64 = 160.0;
pub const LURE: f64 = 1200.0; // a fire is seen from this far by night (as a noise is heard): 36 m,
pub const LURE_EVERY: f64 = 20.0; // and somebody looks that way once in so many seconds
const BURNT_IN: f64 = 60.0; // seconds of light after which the batteries are not given back

// Half its length, half its width and its height, of one that bodies do not go through. A fire, a lamp and spikes are walked into.
pub fn solid(kind: u8) -> Option<(f64, f64, f64)> {
    match kind {
        PROP_BARREL => Some((11.0, 11.0, 34.0)),
        PROP_CRATE => Some((20.0, 13.0, 24.0)),
        PROP_WORKBENCH => Some((27.0, 13.0, 26.0)),
        _ => None,
    }
}

// What it bears, in the blows of a walker (door::blow); of spikes, what they bear of those who walk into them.
pub fn bears(kind: u8) -> f64 {
    match kind {
        PROP_SPIKES => craft::SPIKE_HP,
        PROP_SNARE => 4.0,
        PROP_BARREL => 8.0,
        PROP_CRATE => 14.0,
        PROP_WORKBENCH => 16.0,
        _ => 10.0,
    }
}

// What it is made of (breaking::*), and how much stronger it is than one piece of that.
pub fn stuff(kind: u8) -> (u8, f64) {
    match kind {
        PROP_CRATE => (breaking::JOINERY, 1.0),
        PROP_WORKBENCH => (breaking::JOINERY, 1.2),
        PROP_WORK_LIGHT => (breaking::PLATE, 1.0),
        PROP_BARREL => (breaking::PLANKS, 2.0),
        PROP_SNARE => (breaking::PLANKS, 0.5),
        _ => (breaking::PLANKS, 1.0),
    }
}

pub fn word(kind: u8) -> &'static str {
    match kind {
        PROP_CAMPFIRE => "the campfire",
        PROP_WORK_LIGHT => "the work light",
        PROP_SPIKES => "the spikes",
        PROP_BARREL => "the rain barrel",
        PROP_CRATE => "the crate",
        PROP_SNARE => "the snare",
        _ => "the workbench",
    }
}

// Is E for something at it?
pub fn used(kind: u8) -> bool {
    kind == PROP_CAMPFIRE || kind == PROP_WORK_LIGHT || kind == PROP_BARREL || kind == PROP_CRATE || kind == PROP_SNARE
}

// How much more there is in a barrel after `dt` seconds of rain this hard (0 to 1).
pub fn rained(water: f64, rain: f64, dt: f64) -> f64 {
    (water + rain.max(0.0).min(1.0) * dt / FILL_SECONDS).min(BARREL_HOLDS)
}

// The recipe that makes it.
pub fn recipe_of(kind: u8) -> Option<u8> {
    for i in 0..craft::ALL {
        if craft::def(i as u8).out == Output::Prop(kind) {
            return Some(i as u8);
        }
    }
    None
}

// What it gives when it is taken apart: all that went into it, if more than half of what it bears is left, else what breaking it leaves.
// `age`: how long it has burnt. What is burnt or used up does not come back: the cloth and a piece of the wood of a fire (one that has
// burnt down by half: two pieces, as one more brings it up again), and batteries that have given light for a while.
pub fn gives(kind: u8, hp: f64, age: f64) -> [(ItemId, u16); MAX_PARTS] {
    let mut out = [(item::WOOD, 0); MAX_PARTS];
    if kind == PROP_CAMPFIRE {
        out[0].1 = if age <= craft::CAMPFIRE_SECONDS * 0.5 { 2 } else if age < craft::CAMPFIRE_SECONDS { 1 } else { 0 };
        return out;
    }
    if kind == PROP_SNARE && hp <= bears(kind) * building::WHOLE {
        out[0] = (item::WOOD, 1);
        return out;
    }
    if hp <= bears(kind) * building::WHOLE {
        let (what, _size) = stuff(kind);
        let left = breaking::remains(what, 1.0);
        out[0] = left[0];
        out[1] = left[1];
        return out;
    }
    if let Some(id) = recipe_of(kind) {
        let r = craft::def(id);
        for k in 0..r.part_count {
            out[k] = (r.parts[k].item, r.parts[k].count);
            if r.parts[k].item == item::BATTERIES && age > BURNT_IN {
                out[k].1 = 0;
            }
        }
    }
    out
}
