// crash - the rules of a car that runs into something (docs/design/destruction.md, "Collisions"): how hard the blow is, what gives way to
// it and what speed is left. Pure: what is in the way, and what comes of it, is worldlib's survive_crash.rs. Speeds are game units a
// second (a unit is 3 cm: 100 units a second are 10.8 km/h), strengths are rounds (breaking::bullets). Cars are named by their style
// (worldlib's carmodel.rs): 0 sedan, 1 pickup, 2 police, 3 sports, 4 suv, 5 truck, 6 ambulance.

use crate::breaking;
use crate::craft::{PROP_BARREL, PROP_CRATE, PROP_WORKBENCH};

// Slower than this nothing comes of running into a thing. The slowest at which any wall gives way: the thinnest (a partition) to the
// heaviest car (a truck), 25.6 km/h.
pub const FROM: f64 = 237.0;

const ONE_ROUND: f64 = 97.0; // the speed across a wall at which a common car's blow is one round

// What a car of this style weighs in a blow, against a common car.
pub fn weight(style: u8) -> f64 {
    match style {
        1 => 1.3, // pickup
        2 => 1.1, // police
        3 => 0.9, // sports
        4 => 1.3, // suv
        5 => 2.0, // truck
        6 => 1.6, // ambulance
        _ => 1.0,
    }
}

// The blow of a car of this style that meets something at `across` (the part of its speed going into it), in rounds.
pub fn blow(style: u8, across: f64) -> f64 {
    let v = across / ONE_ROUND;
    weight(style) * v * v
}

// What a whole one of this stuff takes to give way to a car, in rounds. None: a car does not get through it.
pub fn strength(stuff: u8) -> Option<f64> {
    match stuff {
        breaking::WINDOW => Some(6.0), // its frame
        breaking::DOOR => Some(12.0),
        breaking::PLANKS => Some(16.0), // boards and wooden cubes
        breaking::PLATE => Some(45.0),
        breaking::JOINERY => Some(12.0),
        breaking::APPLIANCE => Some(16.0),
        breaking::CLOTH | breaking::POTTERY | breaking::TRINKET => Some(8.0),
        _ => {
            let rounds = breaking::bullets(stuff);
            if rounds > 0.0 { Some(rounds) } else { None }
        }
    }
}

// The same of a whole crafted thing that a body does not go through (camp::solid).
pub fn crafted(kind: u8) -> Option<f64> {
    match kind {
        PROP_BARREL => Some(8.0),
        PROP_CRATE => Some(12.0),
        PROP_WORKBENCH => Some(16.0),
        _ => None,
    }
}

// How many rows of a wall's pieces the front of a car meets.
pub fn rows(style: u8) -> usize {
    if style == 5 || style == 6 { 3 } else { 2 }
}

// The part of its speed a car keeps that broke through, `taken` being the strength of the strongest piece over the blow (0 to 1).
pub fn keeps(taken: f64) -> f64 {
    (1.0 - taken).max(0.0).sqrt()
}
