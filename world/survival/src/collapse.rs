// collapse - the rules of a house that gives way (docs/design/destruction.md, "Houses"): what holds it up, when it groans and when it comes down, whom that
// hits, how much is left of what was in it, and how much of it lies there afterwards. Pure: which house, and where its rubble lies, is worldlib's ruins.rs;
// who notices is survive_collapse.rs. Lengths are game units (3 cm), times seconds.

use crate::breaking;

// How a house stands.
pub const FIRM: u8 = 0;
pub const GROANS: u8 = 1;
pub const GIVES_WAY: u8 = 2;

// What holds it up are the outer walls of its ground floor, in columns of 40 units: a column holds while nothing of it is broken out.
const GROANS_UNDER: f64 = 0.6; // of those columns still hold,
const FALLS_UNDER: f64 = 0.4; // and it comes down when it is less than this,
const OPEN_SIDES: usize = 2; // or when so many of its sides have none left

pub const CRACKS: f64 = 4.0; // it cracks so long before it falls: time to get out of any room on the ground floor and off the last yards before the wall
pub const TAKES: f64 = 1.6; // until all of it is down
pub const MOST: usize = 60; // heaps of rubble in a world; the farthest from the player goes for one more
pub const GROAN_AGAIN: f64 = 2.0; // seconds before a house that loses another piece is heard to groan again

pub const GROAN_HEARD: f64 = 500.0;
pub const FALL_HEARD: f64 = 2400.0;

pub const INSIDE: f64 = 80.0; // health a person loses who is in it when it gives way; every zombie in it is dead
pub const BESIDE: f64 = 20.0; // and a person outside,
pub const NEAR: f64 = 60.0; // no farther than this from its walls, when it is down

pub const OVER_RUBBLE: f64 = 0.6; // of one's speed

pub const LOOT_LEFT: f64 = 0.34; // of what was in its furniture lies in the rubble
pub const BUILT_LEFT: f64 = 0.5; // and of the materials of what the player had built in it and on it

// The trees that lie on it weigh on it: their blows (timber::blow), by this share of what all its outer walls bear when whole.
pub const LOAD_SHARE: f64 = 0.2;

// How a house stands: for each of its four sides how many columns hold, and how many of them can break at all. `load`: what lies on it, as that
// share; it is asked of its columns as so many of them more. (With all of them whole it does not groan.)
pub fn state(sides: &[(u16, u16); 4], load: f64) -> u8 {
    let mut hold = 0.0;
    let mut all = 0.0;
    let mut open = 0;
    for k in 0..4 {
        let (h, n) = sides[k];
        hold += h as f64;
        all += n as f64;
        if n > 0 && h == 0 {
            open += 1;
        }
    }
    if all <= 0.0 {
        FIRM
    } else if open >= OPEN_SIDES || hold < (FALLS_UNDER + load) * all {
        GIVES_WAY
    } else if hold < (GROANS_UNDER + load).min(1.0) * all {
        GROANS
    } else {
        FIRM
    }
}

// How high the rubble lies in the middle of a house that was `high` (its walls, and half of its roof).
pub fn heap(high: f64) -> f64 {
    (16.0 + 0.14 * high).min(96.0)
}

// What stays standing at each corner, by what the walls are made of: how far along both of them, and how high above the floor, least and most of each. The last
// number is how often a piece in the middle of a wall stays too.
pub fn stubs(stuff: u8) -> ([f64; 2], [f64; 2], f64) {
    match stuff {
        breaking::SIDING => ([34.0, 70.0], [26.0, 42.0], 0.25),
        breaking::BRICK | breaking::CONCRETE => ([50.0, 110.0], [32.0, 52.0], 0.6),
        _ => ([40.0, 90.0], [30.0, 46.0], 0.45),
    }
}
