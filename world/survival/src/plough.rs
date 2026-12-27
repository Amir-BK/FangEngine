// plough - the rules of an aircraft that flies into something (docs/design/destruction.md, "Aircraft"): it does not stop at the first wall, it goes on through
// what gives way to it, loses speed by all of it, and goes up where it comes to rest or a moment later. Pure: what stands in its way is worldlib's
// survive_plough.rs. Lengths are metres in the aircraft's own frame (x to starboard, y up, z backwards), speeds metres a second, blows in rounds
// (breaking::bullets), as a car's are (crash.rs).

use crate::breaking;

// A part of it that breaks things: a box, and how much of its whole weight is behind it.
#[derive(Clone, Copy)]
pub struct Hull {
    pub lo: [f64; 3],
    pub hi: [f64; 3],
    pub share: f64,
    pub wing: usize, // 0: the body, which stops when something holds it; 1 left, 2 right: a wing, which is torn off instead
}

const PLANE: [Hull; 5] = [
    Hull { lo: [-1.3, -1.4, -5.4], hi: [1.3, 1.4, 4.5], share: 1.0, wing: 0 },
    Hull { lo: [-9.0, 1.2, -2.2], hi: [-1.3, 2.1, 0.6], share: 0.045, wing: 1 },
    Hull { lo: [-7.0, -1.0, -1.7], hi: [-1.3, -0.1, 0.8], share: 0.045, wing: 1 },
    Hull { lo: [1.3, 1.2, -2.2], hi: [9.0, 2.1, 0.6], share: 0.045, wing: 2 },
    Hull { lo: [1.3, -1.0, -1.7], hi: [7.0, -0.1, 0.8], share: 0.045, wing: 2 },
];
const ROTORS: [Hull; 3] = [
    Hull { lo: [-1.1, -1.2, -2.8], hi: [1.1, 1.2, 2.4], share: 1.0, wing: 0 },
    Hull { lo: [-5.2, 1.6, -2.0], hi: [0.0, 2.3, 2.0], share: 0.05, wing: 1 },
    Hull { lo: [0.0, 1.6, -2.0], hi: [5.2, 2.3, 2.0], share: 0.05, wing: 2 },
];

pub fn hulls(rotor: bool) -> &'static [Hull] {
    if rotor { &ROTORS } else { &PLANE }
}

const ONE_ROUND: f64 = 2.91; // metres a second at which what weighs as much as a sedan gives a blow of one round

// So many sedans it weighs,
fn weight(rotor: bool) -> f64 {
    if rotor { 2.0 } else { 4.5 }
}

// and the blow of all of it at this speed.
pub fn blow(rotor: bool, speed: f64) -> f64 {
    let v = speed / ONE_ROUND;
    weight(rotor) * v * v
}

const TAKES: f64 = 0.8; // of what a thing bears, that breaking it takes from the blow that is left

// Its speed after it has broken what bears so many rounds together.
pub fn after(rotor: bool, speed: f64, bears: f64) -> f64 {
    let left = (blow(rotor, speed) - TAKES * bears).max(0.0);
    ONE_ROUND * (left / weight(rotor)).sqrt()
}

// What a piece of a wall bears of it. A door, a window and what else a car knocks down count for next to nothing.
pub fn bears(stuff: u8) -> f64 {
    let n = breaking::bullets(stuff);
    if n > 0.0 { n } else { 4.0 }
}

pub const WING_BEARS: f64 = 260.0; // a wing has broken so much before it is torn off,
pub const LEAST: f64 = 9.0; // slower than this into something it only stops, as before: somebody has rolled against a wall
pub const GRAVITY: f64 = 9.81;
pub const SLIDES: f64 = 7.0; // what it loses in a second on the ground,
pub const INDOORS: f64 = 55.0; // and among furniture, ceilings and rubble
pub const STOPS: f64 = 1.2; // at this speed it lies
pub const BELLY: [f64; 2] = [1.1, 0.95]; // its middle over what it lies on, its gear gone: an aeroplane's, a helicopter's

pub const GOES_UP: [f64; 2] = [6.0, 4.0]; // so many metres after its body went into a wall, or where it stops before that; after so many seconds in any case
pub const FALLS: f64 = 12.0; // so fast down on to the ground, and it goes up there
pub const POOL_LASTS: f64 = 4.0; // its fuel burns so many times as long as a thrown bottle's
