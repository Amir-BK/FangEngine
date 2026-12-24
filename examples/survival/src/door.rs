// door - the rules of doors: how far one works a door, what a door bears, and how a zombie pressed against a shut one beats on it.
// Ported from ZombieGame's structure-attack.js, damage-stage.js (GENERATED_DOOR_HP), door-reach.js, senses.js (HUNT.keepRange) and
// sim/loop.js (the thud). Pure: where the doors are, and who touches one, is worldlib's doors.rs and survive_doors.rs.

use crate::foe::{self, FoeKind};

pub const HP: f64 = 6.0;
// ours: B bars a shut door with what stands about. It bears this much more, and is barred once: what has been beaten off it is gone.
pub const BARS: f64 = 9.0;
pub const BAR_SECONDS: f64 = 2.0;
// ours: while its bars hold, B nails a struck door up again; there are boards for this many times.
pub const MEND: f64 = 4.0;
pub const MENDS: u8 = 3;
pub const REACH: f64 = 70.0; // from the player to the door's middle
pub const BASH_DELAY: f64 = 1.0; // pressed against a door this long, a zombie begins to beat on it
pub const BASH_GRACE: f64 = 0.4; // out of touch for less than this does not count
pub const BASH_TOUCH: f64 = 6.0; // this near counts as touching,
pub const BASH_AHEAD: f64 = 0.5; // if the door is ahead: the cosine of 60 degrees
pub const KEEP_RANGE: f64 = 600.0; // a hunt does not run out while its zombie beats on a door with the player this near
pub const THUD: f64 = 300.0; // how far a blow on a door is heard

// How a zombie is getting on with the door before it.
#[derive(Clone, Copy)]
pub struct Bash {
    pub pressed: f64, // seconds in touch with it
    pub loose: f64,   // seconds out of touch since
    pub next: f64,    // the time of its next blow
}

impl Bash {
    pub fn none() -> Bash {
        Bash { pressed: 0.0, loose: 0.0, next: 0.0 }
    }

    pub fn beating(&self) -> bool {
        self.pressed >= BASH_DELAY - 1.0e-9
    }
}

// The damage of one blow, and the seconds from one to the next.
pub fn blow(kind: FoeKind) -> (f64, f64) {
    if kind == foe::FERAL {
        (1.0, 3.0)
    } else if kind == foe::BRUTE {
        (3.0, 2.0)
    } else {
        (1.0, 2.0)
    }
}

// One step of a zombie that is (`touching`) or is not pressed against a shut door, at the time `now`: the damage it does.
pub fn bash(b: &mut Bash, touching: bool, kind: FoeKind, now: f64, dt: f64) -> f64 {
    if !touching {
        b.loose += dt;
        if b.loose >= BASH_GRACE {
            b.pressed = 0.0;
        }
        return 0.0;
    }
    b.loose = 0.0;
    b.pressed += dt;
    if !b.beating() || now < b.next {
        return 0.0;
    }
    let (damage, every) = blow(kind);
    b.next = now + every;
    damage
}
