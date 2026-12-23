// survive_director - keeps the game from going quiet. It counts the seconds in which nobody is after the player; when there have been
// enough of them, a band of zombies comes from out of sight, having caught the scent, and the screen says from which side. The first
// one is a single walker and comes soon; they grow with the bands before, the days and the kills. A band can be shaken off like
// anyone who has lost sight of the player: it is no pack. A driver gets larger ones, from between the houses ahead. Its dice are its
// own. Ours, not ZombieGame's.

use fang::math::{cos, sin, atan2, TWO_PI};
use fang::rng::Rng;
use survival::foe::{self, FoeKind};
use survival::senses::Mind;
use survival::weapon;

use crate::survive::{EventKind, Step, Survival};
use crate::world::World;

const FIRST_WAIT: f64 = 20.0; // seconds of calm before the first band
const WAIT: f64 = 24.0; // and before the others, or up to WAIT_SPREAD more
const WAIT_SPREAD: f64 = 20.0;
const NIGHT_WAIT: f64 = 1.6; // times that at night, which has its pack
const INDOOR_CALM: f64 = 0.6; // a second indoors counts for less
const AFTER: f64 = 1000.0; // game units: one that is after the player this near ends the calm
const FROM: f64 = 850.0; // a band appears this far off,
const SPREAD: f64 = 300.0; // or up to this much farther
const ARC: f64 = 0.35; // radians to either side of its direction, and as much more for every second without a place
const MOST: usize = 7; // in one band,
const MOST_AT_NIGHT: usize = 3; // which has its pack
const CAR_WAIT: f64 = 0.5; // times the wait, for a driver
const CAR_AFTER: f64 = 400.0; // who is on wheels has got away from those farther off
const CAR_FROM: f64 = 1400.0; // a driver's band stands this far ahead,
const CAR_SPREAD: f64 = 800.0; // or up to this much farther
const CAR_BAND: usize = 6; // this large, and growing,
const CAR_MOST: usize = 14; // up to this
const TRIES: usize = 6; // places looked at in a step
const RETRY: f64 = 0.4; // seconds until the next look when none was good
const TURN_AFTER: f64 = 3.0; // seconds without a place after which it tries another side, or sets off with those that have come
const GIVE_UP: f64 = 20.0;

pub struct Director {
    pub on: bool,
    pub calm: f64,
    pub wait: f64,
    pub bands: u32,       // that have come
    pub coming: usize,    // of the next one, still to be placed
    came: usize,          // and placed
    at: (f64, f64),       // where the last of them stands
    angle: f64,
    since: f64,
    turned: f64,
    pause: f64,
    rng: Rng,
}

impl Director {
    pub fn new(seed: u32) -> Director {
        Director { on: true, calm: 0.0, wait: FIRST_WAIT, bands: 0, coming: 0, came: 0, at: (0.0, 0.0), angle: 0.0, since: 0.0, turned: 0.0, pause: 0.0, rng: Rng::new(seed | 1) }
    }
}

impl Survival {
    pub fn director_step(&mut self, s: &Step, world: &World) {
        let driving = match s.cars {
            Some(c) => c.driving(),
            None => false,
        };
        if !self.director.on || self.dead || !(self.player.on_foot || driving) {
            return;
        }
        if self.director.coming > 0 {
            self.band_arrives(s, world, driving);
            return;
        }
        let near = if driving { CAR_AFTER } else { AFTER };
        let mut hunted = false;
        for i in 0..self.foes.list.len() {
            let z = &self.foes.list[i];
            let after = z.mind == Mind::Chase || z.mind == Mind::Hunt;
            if after && z.alive() && (z.x - self.player.x).abs() < near && (z.y - self.player.y).abs() < near {
                hunted = true;
                break;
            }
        }
        if hunted {
            self.director.calm = 0.0;
            return;
        }
        self.director.calm += if self.player.indoors { s.dt * INDOOR_CALM } else { s.dt };
        if self.director.calm < self.director.wait * if driving { CAR_WAIT } else { 1.0 } {
            return;
        }
        self.director.coming = self.band_size(driving);
        self.director.came = 0;
        self.director.since = 0.0;
        self.director.turned = 0.0;
        self.director.pause = 0.0;
        self.director.angle = self.band_side(s, driving);
    }

    // From any side; from ahead for a driver.
    fn band_side(&mut self, s: &Step, driving: bool) -> f64 {
        let any = (self.director.rng.next_f32() * TWO_PI) as f64;
        if driving { atan2(s.aim.look[1] as f32, s.aim.look[0] as f32) as f64 } else { any }
    }

    // One walker first; then more with every band, with a gun or a club in hand, and with the days.
    fn band_size(&self, driving: bool) -> usize {
        if driving {
            return (CAR_BAND + self.director.bands as usize + (self.kills / 5) as usize).min(CAR_MOST);
        }
        if self.director.bands == 0 {
            return 1;
        }
        let armed = if self.weapon() != weapon::FISTS { 1 } else { 0 };
        let grown = (self.director.bands / 2) as usize + (self.kills / 10) as usize + self.night.lived as usize;
        (2 + armed + grown).min(if self.clock.is_night() { MOST_AT_NIGHT } else { MOST })
    }

    fn band_kind(&mut self) -> FoeKind {
        let roll = self.director.rng.next_f32() as f64;
        let ferals = if self.director.bands == 0 { 0.0 } else { (0.15 + 0.05 * (self.director.bands as f64)).min(0.4) };
        if roll < ferals {
            foe::FERAL
        } else {
            foe::WALKER
        }
    }

    fn band_arrives(&mut self, s: &Step, world: &World, driving: bool) {
        self.director.since += s.dt;
        self.director.turned += s.dt;
        self.director.pause -= s.dt;
        if self.director.pause > 0.0 {
            return;
        }
        if self.director.turned > TURN_AFTER && self.director.came == 0 {
            self.director.angle = self.band_side(s, driving);
            self.director.turned = 0.0;
        }
        let mut found = false;
        for _try in 0..TRIES {
            let turn = (self.director.rng.next_f32() as f64 * 2.0 - 1.0) * ARC * (1.0 + self.director.turned);
            let roll = self.director.rng.next_f32() as f64;
            let far = if driving { CAR_FROM + CAR_SPREAD * roll } else { FROM + SPREAD * roll };
            let angle = (self.director.angle + turn) as f32;
            let x = self.player.x + (cos(angle) as f64) * far;
            let y = self.player.y + (sin(angle) as f64) * far;
            if self.foes.awake() >= foe::AWAKE_CAP || !self.arrival_ok(world, &s.aim, x, y, foe::def(foe::WALKER).radius) {
                continue;
            }
            let kind = self.band_kind();
            let z = world.footing(x, y);
            let yaw = atan2((x - self.player.x) as f32, (y - self.player.y) as f32); // facing the player
            self.foes.spawn(kind, x, y, z, yaw, Mind::Hunt, false);
            self.director.at = (x, y);
            self.director.coming -= 1;
            self.director.came += 1;
            self.director.turned = 0.0;
            found = true;
            break;
        }
        if !found {
            self.director.pause = RETRY;
        }
        if self.director.since > GIVE_UP || (self.director.came > 0 && self.director.turned > TURN_AFTER) {
            self.director.coming = 0;
        }
        if self.director.coming == 0 {
            let far = if self.clock.is_night() { NIGHT_WAIT } else { 1.0 };
            self.director.wait = (WAIT + WAIT_SPREAD * (self.director.rng.next_f32() as f64)) * far;
            self.director.calm = 0.0;
            if self.director.came > 0 {
                self.director.bands += 1;
                let (x, y) = self.director.at;
                let z = world.footing(x, y);
                let n = self.director.came as f64;
                self.event(EventKind::Band, x, y, z, n);
            }
        }
    }
}
