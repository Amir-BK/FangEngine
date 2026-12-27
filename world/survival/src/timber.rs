// timber - the rules of felling (docs/design/destruction.md, "Trees"): how long a tree takes to fall, whom it kills, into how many lengths its log is
// chopped, by how many blows, and what they are worth. How many blows fell it is breaking.rs. Pure: where it falls, and on whom, is worldlib's logs.rs and
// survive_timber.rs. Heights and radii are game units (3 cm).

use crate::breaking;

pub const MOST: usize = 120; // felled trees in a world; the farthest from the player goes for one more
pub const PARTS: usize = 4; // a tree breaks into no more
pub const STUMP: (f64, f64) = (14.0, 26.0); // a tree is cut through no lower and no higher than this
pub const CREAKS: f64 = 0.25; // with less than this left of its strength it creaks at every blow

pub const UNDER_TRUNK: f64 = 60.0; // health a person loses under the trunk of a falling tree
pub const UNDER_CROWN: f64 = 15.0; // and under its crown
pub const SHUT_IN: f64 = 20.0; // under the trunk in a car, a boat or an aircraft; the crown does nothing there
pub const BRUSHED: f64 = 0.1; // of a walker's full strength goes from a zombie under the crown,
pub const REELS: f64 = 1.0; // and so many seconds it reels
pub const BESIDE: f64 = 12.0; // half a body: so near the trunk's side one is under it
pub const BOUGHS: f64 = 0.8; // of the crown's radius, to the sides and up and down, that hits
pub const TALL: f64 = 60.0; // a figure; a zombie this by its scale,
pub const PRONE: f64 = 20.0; // and one that lies

pub const THINGS: usize = 6; // at most so many of the street's things go under one trunk, those nearest the stump
pub const PIECES: usize = 3; // and pieces of a house's wall
pub const CUBE_LOSES: f64 = 0.5; // of its full strength, a cube that holds it up
pub const BRICK_LOSES: f64 = 0.5; // and a piece of a brick wall it leans on; wood and render go, concrete stays

pub const ARMS: f64 = 62.0; // a blow reaches a trunk whose lower side is no higher above the feet
pub const HANGS: f64 = 40.0; // a length with its lower side so high above the ground hangs
pub const BRUTE_LOSES: f64 = 0.5; // of a brute's full strength; every other zombie under the trunk is dead

pub const OVER_LOG: f64 = 0.4; // of one's speed while one clambers over a log
pub const IN_CROWN: f64 = 0.6; // and among its boughs

pub const CLIMBED: f64 = 46.0; // the top of a log this high above the ground is clambered over; one that is higher stops a body
pub const DUCKED: f64 = 52.0; // and one whose lower side is this high up is walked under

const LENGTH: f64 = 110.0; // about so long is one of a log's lengths
const CHOPS: f64 = 0.25; // of the blows that a common tree bears, for one of them

// Seconds from the last blow until a tree of this height lies on level ground.
pub fn falls_in(high: f64) -> f64 {
    0.9 + high / 260.0
}

// And for a part of one that broke off, this long, until it has turned so far (radians) on from where it broke: it was on its way already.
pub fn turns_in(more: f64, long: f64) -> f64 {
    0.7 * (more.abs() * long / 245.0).sqrt()
}

// How many lengths a log this long is chopped into.
pub fn lengths(high: f64) -> u8 {
    (high / LENGTH + 0.5).floor().max(2.0).min(8.0) as u8
}

// The part of one length's strength that a blow of weapon `w` takes; 0: it does it no harm.
pub fn chop(w: u8) -> f64 {
    breaking::blow(w, breaking::TREE, 1.0) / CHOPS
}

// So many of a log's lengths have boughs that are worth a piece of wood besides.
pub fn boughs(radius: f64) -> u8 {
    1 + breaking::tree_size(radius).floor() as u8
}

// The pieces of wood in length `k` of `n`, on a trunk of this radius whose crown begins at the share `crown` of the log.
pub fn wood(k: u8, n: u8, radius: f64, crown: f64) -> u16 {
    let first = ((crown.max(0.0).min(1.0) * n as f64).floor() as u8).min(n.saturating_sub(boughs(radius)));
    if k >= first && k < first + boughs(radius) { 2 } else { 1 }
}
