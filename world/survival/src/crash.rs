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
        // (furniture stands loose: it is shoved aside as much as broken)
        breaking::JOINERY => Some(6.0),
        breaking::APPLIANCE => Some(9.0),
        breaking::CLOTH | breaking::POTTERY | breaking::TRINKET => Some(4.0),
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

// What running into things has cost a car at one of its ends, from which that end shows it:
pub const BENT: f64 = 0.08; // dented, one of its lamps broken (a common car that stopped dead from 31 km/h),
pub const CRUMPLED: f64 = 0.3; // crumpled, and both (from 61, or two wooden walls)

// What is left of a car, 1 to 0, and from which its looks and its engine change.
pub const DENTED: f64 = 0.6; // scratched and dusty (one that was shot, and has run into nothing),
pub const SMOKES: f64 = 0.4; // smoke from the bonnet, and less of its engine,
pub const SMOULDERS: f64 = 0.2; // black smoke, and less again; at nothing the engine is dead

pub const BURNS: f64 = 20.0; // seconds a car burns once its engine is dead; a black shell after that
pub const CATCHES: f64 = 3.0; // seconds of burning before it harms who stays in it,
pub const SCORCHES: f64 = 4.0; // and then so much of their health (of 100) a second
pub const GOES_UP: f64 = 5.0; // and after so many its tank goes up, where the mode has that (Mode::tanks)

pub const STREET: f64 = 0.012; // of its condition a car loses for each fence, post or tree it goes through,
pub const WALKER: f64 = 0.01; // each walker it runs into
pub const BRUTE: f64 = 0.04; // and each brute
pub const SHOT: f64 = 60.0; // the damage of shots (ballistics::damage) that a whole car takes

const COSTS: f64 = 9.45e-7; // of its condition a common car loses for each unit of speed squared it loses in a collision
const DRIVER_FROM: f64 = 32.0; // km/h lost at once from which the driver is harmed,
const DRIVER_COSTS: f64 = 0.0242; // and by so much of 100 health for each km/h over it, squared

// How much of a collision a car of this style shrugs off, against a common car.
pub fn stout(style: u8) -> f64 {
    match style {
        1 => 1.3, // pickup
        3 => 0.8, // sports
        4 => 1.3, // suv
        5 => 1.8, // truck
        6 => 1.4, // ambulance
        _ => 1.0,
    }
}

// The condition a car of this style loses that goes from the speed `before` to `after` in a collision.
pub fn loss(style: u8, before: f64, after: f64) -> f64 {
    COSTS * (before * before - after * after).max(0.0) / stout(style)
}

// The share of its top speed and pull that a car of this condition still has.
pub fn power(whole: f64) -> f64 {
    if whole < SMOULDERS {
        0.6
    } else if whole < SMOKES {
        0.85
    } else {
        1.0
    }
}

// How a car of this condition is: 0 whole, 1 dented, 2 smoking, 3 smoking black, 4 its engine dead.
pub fn stage(whole: f64) -> u8 {
    if whole <= 0.0 {
        4
    } else if whole < SMOULDERS {
        3
    } else if whole < SMOKES {
        2
    } else if whole < DENTED {
        1
    } else {
        0
    }
}

// The health (of 100) a driver loses who loses `lost` km/h at once.
pub fn driver(lost: f64) -> f64 {
    let over = (lost - DRIVER_FROM).max(0.0);
    DRIVER_COSTS * over * over
}
