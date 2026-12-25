// survive_steady - what advanced ballistics asks of the shooter (docs/design/aiming.md, "The join"): the muzzle that wanders down the sights, the
// breath held with the sprint key, the distance the sights are set to (Z), and the climb of a shot. The numbers are survival::ballistics'; the
// camera moves by them (Boom::sway, Boom::kicked), and the shots follow the camera. Nothing here runs without Survival::ballistics. Owner: the
// fight slice.

use survival::ballistics::{self, Hold};
use survival::weapon;

use crate::character::Boom;
use crate::survive::Survival;

pub const UNSIGHTED: f64 = 0.010; // radians a shot may stray that is aimed over the shoulder and not down the sights
pub const BREATH_MOST: f64 = 4.0; // seconds
const BREATH_COST: f64 = 7.0; // stamina a second
const BREATH_IN: f64 = 0.35; // seconds until the hands are quiet, ...
const BREATH_OUT: f64 = 0.6; // ... and until they are not any more
const SETTLE: f64 = 0.45; // seconds from walking to standing

#[derive(Clone, Copy)]
pub struct Steady {
    pub breath: f64, // 0 breathing .. 1 held
    pub held: f64,   // seconds of breath used up; as many are needed to get them back
    pub gasps: bool, // it ran out: not again before the key is let go
    pub key: bool,   // the key has been held since the shooter stood: a step aside is no running then (survive_sights.rs)
    walk: f64,       // 0 standing .. 1 walking
}

fn towards(v: f64, to: f64, step: f64) -> f64 {
    if v < to { (v + step).min(to) } else { (v - step).max(to) }
}

impl Steady {
    pub fn new() -> Steady {
        Steady { breath: 0.0, held: 0.0, gasps: false, key: false, walk: 0.0 }
    }
}

impl Survival {
    // Once a step, after the sights: how far the muzzle has wandered off, for the camera of the next frame.
    pub(crate) fn steady_step(&mut self, key: bool, crouch: f64, boom: &mut Boom, dt: f64) {
        if !self.ballistics || (!self.sights.up && boom.sights <= 0.0) {
            if self.ballistics {
                self.steady.held = (self.steady.held - dt).max(0.0);
                self.steady.breath = 0.0;
                self.steady.key = false;
            }
            boom.sway = (0.0, 0.0);
            if !self.player.on_foot {
                boom.kick = [0.0; 2];
                boom.back = [0.0; 2];
            }
            return;
        }
        let moving = self.player.moving;
        let mut st = self.steady;
        st.key = key && self.sights.up && (st.key || !moving);
        let asked = st.key && !moving;
        if !asked {
            st.gasps = false;
        } else if st.held >= BREATH_MOST || !self.needs.can_sprint() {
            st.gasps = true;
        }
        let holds = asked && !st.gasps;
        if holds {
            st.held += dt;
            self.needs.spend(BREATH_COST * dt);
        } else {
            st.held = (st.held - dt).max(0.0);
        }
        st.breath = if holds { towards(st.breath, 1.0, dt / BREATH_IN) } else { towards(st.breath, 0.0, dt / BREATH_OUT) };
        st.walk = towards(st.walk, if moving { 1.0 } else { 0.0 }, dt / SETTLE);
        self.steady = st;
        let w = self.weapon();
        let mut hold = Hold { crouch: crouch, moving: false, stamina: self.needs.stamina, breath: st.breath, heavy: w != weapon::PISTOL && w != weapon::SMG && w != weapon::REVOLVER && w != weapon::SAWN_OFF };
        let still = ballistics::sway(self.seconds, hold);
        hold.moving = true;
        let walking = ballistics::sway(self.seconds, hold);
        // (the same waves, so that between the two there is only a size between theirs)
        let mix = |a: f64, b: f64| (a + (b - a) * st.walk) as f32;
        boom.sway = (mix(still.0, walking.0), mix(still.1, walking.1));
    }

    // Z: the sights of the gun in hand to their next distance.
    pub(crate) fn next_zero(&mut self) {
        let w = self.weapon();
        let n = ballistics::zeros(w).len() as u8;
        if self.ballistics && weapon::def(w).gun && n > 1 {
            self.fight.zero[w as usize] = (self.fight.zero[w as usize] + 1) % n;
        }
    }

    // A shot throws the muzzle up and a little to one side; `boom` brings most of it back.
    pub(crate) fn climb(&mut self, w: u8, boom: &mut Boom) {
        let up = ballistics::climb(w);
        let side = (self.fight.rng.next_f32() as f64 * 2.0 - 1.0) * 0.35;
        boom.kicked(up as f32, (up * side) as f32, (1.0 - ballistics::KEPT) as f32);
    }
}
