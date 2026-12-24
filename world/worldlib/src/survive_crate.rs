// survive_crate - supply crates: something to go for by day, and at night for the brave: a flare burns on each (worldvk daylight.rs). One comes down under a balloon some way off, the screen says how far it is
// and on which side, its landing is heard by the zombies round it, and a few stand guard. In it is a gun and what goes with it
// (survival::loot crate_contents). While one lies unopened no other comes; the next lies farther off. Ours, not ZombieGame's.

use fang::batch::Batch;
use fang::color::Color;
use fang::math::{atan2, cos, sin, Vec3, PI, TWO_PI};
use fang::rng::Rng;
use worldgen::terrain::altitude_at;
use survival::foe;
use survival::loot::BIG_CRATE;
use survival::night;
use survival::senses::Mind;

use crate::shapes::{prism, pt, quad_pts};
use crate::character::Character;
use crate::survive::{EventKind, Step, Survival};
use crate::survive_loot::slab;
use crate::world::World;

const FIRST_WAIT: f64 = 10.0; // seconds of a life before the first,
const AGAIN: f64 = 60.0; // and after one was opened until the next
const LAST_HOUR: f64 = 18.0; // none sets out later in the day,
const DARK_FROM: f64 = 21.5; // but for these hours of the night: its flare is seen from far, and by more than the player
const DARK_UNTIL: f64 = 3.0;
const HEARD_DARK: f64 = 1500.0; // how far its landing is heard then
const NEAR: f64 = 1200.0; // the first comes down this far from the player, game units,
const FARTHER: f64 = 500.0; // each after it so much farther,
const FARTHER_MOST: u32 = 5; // so many times at most,
const SPREAD: f64 = 400.0; // or up to this much more
const AHEAD: f32 = 0.6; // radians to either side of where the player looks
const SOLID: f64 = 34.0; // nobody comes nearer to its middle
const ROOM: f64 = 44.0; // it needs a free circle of this radius
const LEVEL: f64 = 12.0; // the ground under it may rise by so much
const HIGH: f64 = 900.0; // it appears this high up
const FALL: f64 = 120.0; // and comes down this fast, units a second
const HEARD: f64 = 600.0; // how far its landing is heard
const LOST: f64 = 9000.0; // one this far behind is forgotten
const GUARDS: usize = 2; // of the first; one more with each
const GUARDS_MOST: usize = 6;
const GUARD_NEAR: f64 = 160.0; // they stand this far from it,
const GUARD_SPREAD: f64 = 320.0; // or up to this much farther
const GUARD_WIDER: f64 = 4.0; // times that when no place is found
const GUARD_TRIES: u32 = 400; // steps in which a place out of sight is looked for
const STRING: f64 = 330.0; // from the crate up to its balloon
const BALLOON: f64 = 62.0; // its radius

#[derive(Clone, Copy)]
pub struct Crate {
    pub n: u32, // the first of a life is 0
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub high: f64, // above the ground still
    pub turn: f32,
    pub open: bool, // somebody has been at it: its balloon is gone
    pub guards: usize, // still to come
    tries: u32,
}

pub struct Drops {
    pub lying: Option<Crate>,
    pub answer: Option<Crate>, // the radio tower's (survive_signal.rs): a big one, far off, that waits
    pub called: bool, // send the next one whatever the hour is (console)
    pub wait: f64,
    pub count: u32,
    rng: Rng,
}

impl Drops {
    pub fn new(seed: u32) -> Drops {
        Drops { lying: None, answer: None, called: false, wait: FIRST_WAIT, count: 0, rng: Rng::new(seed | 1) }
    }
}

impl Survival {
    pub fn crate_step(&mut self, s: &Step, world: &World) {
        if !self.director.on || !self.mode.crates || self.dead {
            return;
        }
        let mut c = match self.drops.lying {
            Some(c) => c,
            None => {
                self.crate_waits(s.dt, world);
                return;
            }
        };
        if c.open {
            self.crate_waits(s.dt, world);
            return;
        }
        if c.guards > 0 && c.tries < GUARD_TRIES {
            c.tries += 1;
            let angle = self.drops.rng.next_f32() * TWO_PI;
            // in the open nowhere near is out of sight: then they come from farther off, to what they hear there
            let wide = if c.tries > GUARD_TRIES / 2 { GUARD_WIDER } else { 1.0 };
            let far = GUARD_NEAR + GUARD_SPREAD * wide * (self.drops.rng.next_f32() as f64);
            let x = c.x + (cos(angle) as f64) * far;
            let y = c.y + (sin(angle) as f64) * far;
            if self.arrival_ok(world, &s.aim, x, y, foe::def(foe::WALKER).radius) {
                let kind = if c.n > 0 && c.guards == 1 { foe::SOLDIER } else { foe::WALKER };
                let yaw = atan2((x - c.x) as f32, (y - c.y) as f32); // facing the crate
                self.foes.spawn(kind, x, y, world.footing(x, y), yaw, Mind::Wander, false);
                if wide > 1.0 {
                    self.foes.noise(c.x, c.y, c.z, far + 50.0);
                }
                c.guards -= 1;
            }
        }
        if c.high > 0.0 {
            c.high -= FALL * s.dt;
            if c.high <= 0.0 {
                c.high = 0.0;
                let heard = if self.crates_by_night() { HEARD_DARK } else { HEARD };
                self.foes.noise(c.x, c.y, c.z, heard);
                self.event(EventKind::CrateLanded, c.x, c.y, c.z, 0.0);
            }
        }
        if self.crate_searched(c.n) {
            c.open = true;
            self.drops.wait = AGAIN;
        }
        let gone = (c.x - self.player.x).abs().max((c.y - self.player.y).abs()) > LOST;
        self.drops.lying = if gone { None } else { Some(c) };
    }

    // Down they come where the answer says, far beyond the chunks: where exactly is seen to when one is there.
    pub fn drop_answer(&mut self, world: &World, x: f64, y: f64, night: u32) {
        let z = altitude_at(&world.seed, x, y, 1.0e9);
        let turn = (night as f32) * 2.4;
        self.drops.answer = Some(Crate { n: BIG_CRATE + night, x: x, y: y, z: z, high: HIGH, turn: turn, open: false, guards: 0, tries: 0 });
    }

    // Its fall, its place once its chunk is there (tries: 1 once it has it), and whether it has been opened.
    pub fn answer_crate_step(&mut self, world: &World, dt: f64) {
        let mut c = match self.drops.answer {
            Some(c) => c,
            None => return,
        };
        let near = ((c.x / 1000.0).floor() - (self.player.x / 1000.0).floor()).abs() <= 1.0 && ((c.y / 1000.0).floor() - (self.player.y / 1000.0).floor()).abs() <= 1.0;
        if c.tries == 0 && near && world.has((c.x / 1000.0).floor() as i32, (c.y / 1000.0).floor() as i32) {
            // the nearest free place, going out in a spiral
            for k in 0..240 {
                let r = 40.0 * (k as f64).sqrt();
                let a = (k as f32) * 2.4;
                let x = c.x + (cos(a) as f64) * r;
                let y = c.y + (sin(a) as f64) * r;
                if self.crate_fits(world, x, y) {
                    c.x = x;
                    c.y = y;
                    break;
                }
            }
            c.z = world.footing(c.x, c.y);
            c.tries = 1;
        }
        if c.high > 0.0 {
            c.high -= FALL * dt;
            if c.high <= 0.0 {
                c.high = 0.0;
                if c.tries > 0 {
                    self.foes.noise(c.x, c.y, c.z, HEARD);
                    self.event(EventKind::CrateLanded, c.x, c.y, c.z, 0.0);
                }
            }
        }
        if !c.open && self.crate_searched(c.n) {
            c.open = true;
            self.signal_crate_opened();
        }
        self.drops.answer = Some(c);
    }

    // The crate that the screen points to, and whether it is the big one: the radio tower's answer once that has been heard (the Morse says it
    // first), else the one that came down here.
    pub fn crate_ahead(&self) -> Option<(Crate, bool)> {
        if let Some(c) = self.drops.answer {
            if !c.open && self.signal.all_said() {
                return Some((c, true));
            }
        }
        match self.drops.lying {
            Some(c) if !c.open => Some((c, false)),
            _ => None,
        }
    }

    fn crates_by_night(&self) -> bool {
        self.clock.hour >= DARK_FROM || self.clock.hour < DARK_UNTIL
    }

    // Until the next one: it sets out by day, or in the middle of the night.
    fn crate_waits(&mut self, dt: f64, world: &World) {
        self.drops.wait -= dt;
        let by_day = self.clock.hour < LAST_HOUR && self.clock.hour >= night::NIGHT_UNTIL;
        if self.drops.called || self.drops.wait <= 0.0 && (by_day || self.crates_by_night()) {
            self.drops.called = !self.send_crate(world) && self.drops.called;
        }
    }

    // Is there none on its way or unopened?
    pub fn crate_free(&self) -> bool {
        match self.drops.lying {
            Some(c) => c.open,
            None => true,
        }
    }

    // Sends one down now, if a place is found; else it is tried again soon.
    pub fn send_crate(&mut self, world: &World) -> bool {
        self.drops.wait = 0.3;
        let ahead = atan2(-cos(self.gaze), -sin(self.gaze));
        for k in 0..8 {
            // before the player if there is room, so that it is seen coming down
            let roll = self.drops.rng.next_f32();
            let angle = if k < 6 { ahead + (roll * 2.0 - 1.0) * AHEAD } else { roll * TWO_PI };
            let far = NEAR + FARTHER * (self.drops.count.min(FARTHER_MOST) as f64) + SPREAD * (self.drops.rng.next_f32() as f64);
            let x = self.player.x + (cos(angle) as f64) * far;
            let y = self.player.y + (sin(angle) as f64) * far;
            if !self.crate_fits(world, x, y) {
                continue;
            }
            let n = self.drops.count;
            let turn = self.drops.rng.next_f32() * TWO_PI;
            self.drops.count += 1;
            let z = world.footing(x, y);
            self.drops.lying = Some(Crate { n: n, x: x, y: y, z: z, high: HIGH, turn: turn, open: false, guards: (GUARDS + n as usize).min(GUARDS_MOST), tries: 0 });
            self.event(EventKind::CrateComes, x, y, z, n as f64);
            return true;
        }
        false
    }

    // Nobody stands in a crate that is down.
    pub fn crate_solid(&mut self, ch: &mut Character) {
        for c in [self.drops.lying, self.drops.answer].into_iter().flatten() {
            for z in self.foes.list.iter_mut() {
                let (dx, dy) = (z.x - c.x, z.y - c.y);
                let d = (dx * dx + dy * dy).sqrt();
                if c.high <= 0.0 && z.alive() && d < SOLID && d > 0.01 && (z.z - c.z).abs() < 60.0 {
                    z.x = c.x + dx / d * SOLID;
                    z.y = c.y + dy / d * SOLID;
                }
            }
            let dx = ch.x - c.x;
            let dy = ch.y - c.y;
            let d = (dx * dx + dy * dy).sqrt();
            if c.high <= 0.0 && self.player.on_foot && d < SOLID && (ch.z - c.z).abs() < 60.0 {
                let (ux, uy) = if d > 0.01 { (dx / d, dy / d) } else { (1.0, 0.0) };
                ch.x = c.x + ux * SOLID;
                ch.y = c.y + uy * SOLID;
            }
        }
    }

    // Free, level and dry ground under the open sky.
    fn crate_fits(&mut self, world: &World, x: f64, y: f64) -> bool {
        if !world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
            return false;
        }
        let z = world.footing(x, y);
        if z < world.water(x, y) + 5.0 || world.indoors(x, y, z + 30.0) || world.inside_building(x, y, z + 10.0, &mut self.scratch) {
            return false;
        }
        for k in 0..4 {
            let a = (k as f32) * (TWO_PI / 4.0);
            if (world.footing(x + (cos(a) as f64) * ROOM, y + (sin(a) as f64) * ROOM) - z).abs() > LEVEL {
                return false;
            }
        }
        let (mut cx, mut cy) = (x, y);
        !world.collide_circle(&mut cx, &mut cy, ROOM, z, &mut self.scratch)
    }

    // The crate and the balloon that shows where it is.
    pub fn crate_props(&self, ox: f64, oy: f64, out: &mut Batch) {
        for c in [self.drops.lying, self.drops.answer].into_iter().flatten() {
            self.one_crate(c, ox, oy, out);
        }
    }

    fn one_crate(&self, c: Crate, ox: f64, oy: f64, out: &mut Batch) {
        let wood = Color::rgb(150, 112, 66);
        let dark = Color::rgb(92, 66, 40);
        let orange = Color::rgb(236, 104, 28);
        let pale = Color::rgb(238, 234, 222);
        let (x, y, z) = (c.x - ox, c.y - oy, c.z + c.high);
        slab(out, x, y, z, c.turn, 0.0, 46.0, 32.0, if c.open { 20.0 } else { 26.0 }, wood);
        slab(out, x, y, z + 1.0, c.turn, -15.0, 5.0, 33.6, if c.open { 19.4 } else { 25.8 }, dark);
        slab(out, x, y, z + 1.0, c.turn, 15.0, 5.0, 33.6, if c.open { 19.4 } else { 25.8 }, dark);
        if c.open {
            // the lid beside it
            slab(out, x, y, z, c.turn + 0.5, 46.0, 40.0, 30.0, 2.5, wood);
            return;
        }
        slab(out, x, y, z + 26.0, c.turn, 0.0, 47.0, 9.0, 1.2, orange);
        prism(out, x, y, z + 26.0, 0.9, STRING - BALLOON, 4, false, pale);
        let mid = z + 26.0 + STRING;
        let at = |i: usize, k: usize| -> Vec3 {
            let a = PI * (i as f32) / 7.0;
            let b = TWO_PI * (k as f32) / 10.0;
            let r = BALLOON * (sin(a) as f64);
            pt(x + (cos(b) as f64) * r, mid - BALLOON * 1.1 * (cos(a) as f64), y + (sin(b) as f64) * r)
        };
        let inside = pt(x, mid, y);
        for k in 0..10 {
            let col = if k % 2 == 0 { orange } else { pale };
            for i in 0..7 {
                quad_pts(out, at(i, k), at(i, k + 1), at(i + 1, k + 1), at(i + 1, k), inside, col);
            }
        }
    }
}
