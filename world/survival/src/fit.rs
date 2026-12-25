// fit - what a gun is like with what is fitted to it (docs/design/arms.md, "What is fitted"). Everything that shoots, loads, aims or listens asks
// for these numbers and never for a part by its name. Pure, like weapon. Owner: the fight slice.

use crate::ballistics;
use crate::weapon;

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

// A gun as it is found, with nothing on it.
pub fn plain(w: u8) -> Tuned {
    let d = weapon::def(w);
    Tuned { noise: d.noise, flash: true, magazine: d.magazine, reload: d.reload, sway: 1.0, climb: ballistics::climb(w), bloom: 1.0, stray: 0.0, scope: w == weapon::RIFLE, dot: false }
}
