// survive_night - the nights: the warning at dusk, the pack that comes for the player, dawn, the score. Rules: survival::night.
// Owner: the night slice. This version: the whole pack at once at nightfall, from all round.

use fang::math::{cos, sin, PI};
use fang::rng::Rng;
use survival::foe;
use survival::night;
use survival::senses::Mind;

use crate::character::Boom;
use crate::character::Character;
use crate::world::World;
use crate::clock::Turn;
use crate::survive::{EventKind, Step, Survival};

pub struct Night {
    pub nights: u32, // nights that have fallen
    pub lived: u32,  // and been lived through
    warned: bool,    // of the night to come
    pub rng: Rng,
}

impl Night {
    pub fn new(seed: u32) -> Night {
        Night { nights: 0, lived: 0, warned: false, rng: Rng::new(seed | 1) }
    }
}

impl Survival {
    pub fn night_step(&mut self, _s: &Step, world: &mut World, _ch: &mut Character, _boom: &mut Boom, turn: Turn) {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        if !self.night.warned && self.clock.hour >= night::WARNING_AT && self.clock.hour < night::NIGHT_FROM {
            self.night.warned = true;
            let next = (self.night.nights + 1) as f64;
            self.event(EventKind::NightWarning, px, py, pz, next);
        }
        if turn == Turn::Night {
            self.night.nights += 1;
            self.event(EventKind::NightFalls, px, py, pz, self.night.nights as f64);
            let mut came = 0;
            let size = night::pack_size(self.night.nights);
            for _n in 0..size {
                let kind = night::pack_kind(self.night.nights, self.night.rng.next_f32() as f64);
                let angle = self.night.rng.next_f32() * 2.0 * PI;
                let far = night::PACK_FROM + night::PACK_SPREAD * (self.night.rng.next_f32() as f64);
                let x = px + (cos(angle) as f64) * far;
                let y = py + (sin(angle) as f64) * far;
                // only onto ground that is loaded
                if self.foes.awake() < foe::AWAKE_CAP && world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
                    let z = world.footing(x, y);
                    self.foes.spawn(kind, x, y, z, 0.0, Mind::Hunt, true);
                    came += 1;
                }
            }
            self.event(EventKind::Pack, px, py, pz, came as f64);
        }
        if turn == Turn::Dawn && self.night.nights > 0 {
            self.night.lived += 1;
            self.night.warned = false;
            let lived = self.night.lived as f64;
            self.event(EventKind::Dawn, px, py, pz, lived);
        }
    }
}
