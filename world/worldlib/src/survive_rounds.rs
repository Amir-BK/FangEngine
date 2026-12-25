// survive_rounds - advanced ballistics in the game (docs/design/aiming.md): what a trigger pull sends off, and its rounds on their way through the
// world, step by step, until they meet somebody, something or the ground. The rules of flight are survival::ballistics. Nothing here runs without
// Survival::ballistics; then a shot is the pellet of survive_fight.rs, there at once. Owner: the fight slice.

use fang::math::{atan2, TWO_PI};
use survival::ballistics::{self, Round, METRE};
use survival::foe;
use survival::weapon;

use crate::lying;
use crate::onslaught::Tracer;
use crate::survive::{EventKind, Survival, CHEST};
use crate::world::World;

pub const WIND_FULL: f64 = 600.0; // units a second of a wind of strength 1: 18 m/s
const MOST: usize = 64; // rounds in the air: seven shells
const GROUND_STEP: f64 = 30.0; // between two looks for the ground along a way
const TRACER: f32 = 0.02; // seconds a step's way is seen: one frame, so that one sees it fly

#[derive(Clone, Copy)]
pub struct Flying {
    pub round: Round,
    from: [f64; 2],   // the shooter, when it was fired
    muzzle: [f64; 3], // where its first way is drawn from
    fresh: bool,      // it has not moved yet
}

impl Survival {
    // What gun `w` sends off from `at` along yaw and pitch, its sights set to `zero` metres: one round, or the pellets in their pattern.
    pub(crate) fn send_off(&mut self, w: u8, at: [f64; 3], yaw: f64, pitch: f64, zero: f64, muzzle: [f64; 3]) {
        let load = ballistics::load(w);
        for _k in 0..load.pellets {
            let rolls = (self.fight.rng.next_f32() as f64, self.fight.rng.next_f32() as f64);
            let round = ballistics::fire(w, at, yaw, pitch, zero, rolls, load.pattern);
            if self.fight.rounds.len() >= MOST {
                self.fight.rounds.remove(0);
            }
            self.fight.rounds.push(Flying { round: round, from: [self.player.x, self.player.y], muzzle: muzzle, fresh: true });
        }
    }

    // The distances in metres that the sights on gun `w` can be set to: its own, and through a fitted scope the hunting rifle's. (One on a
    // crossbow is marked for bolts.)
    pub fn distances(&self, w: u8) -> &'static [f64] {
        ballistics::zeros(if self.tuned(w).scope && w != weapon::CROSSBOW { weapon::RIFLE } else { w })
    }

    // The one they are set to.
    pub fn zero_of(&self, w: u8) -> f64 {
        let all = self.distances(w);
        all[(self.fight.zero[w as usize] as usize).min(all.len() - 1)]
    }

    // A step of every round in the air. Also when the player is dead or has got into something: they do not ask who fired them.
    pub(crate) fn rounds_step(&mut self, dt: f64, world: &mut World) {
        let mut k = 0;
        while k < self.fight.rounds.len() {
            let mut f = self.fight.rounds[k];
            let gone = self.round_step(&mut f, dt, world);
            if gone || ballistics::spent(&f.round) {
                self.fight.rounds.remove(k);
            } else {
                f.fresh = false;
                self.fight.rounds[k] = f;
                k += 1;
            }
        }
    }

    // One round's way of this step; true: it ended there.
    fn round_step(&mut self, f: &mut Flying, dt: f64, world: &mut World) -> bool {
        let (a, b) = ballistics::step(&mut f.round, dt, self.wind);
        if !world.has((b[0] / 1000.0).floor() as i32, (b[1] / 1000.0).floor() as i32) {
            return true; // out of the world there is
        }
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let mut t = world.sight_blocked(a, b, &mut self.scratch).unwrap_or(1.0);
        let mut stopped = t < 1.0;
        let mut ground = false;
        let long = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let steps = ((long * t / GROUND_STEP).ceil() as i32).max(1);
        for i in 1..(steps + 1) {
            let s = t * (i as f64) / (steps as f64);
            if a[2] + d[2] * s < world.footing(a[0] + d[0] * s, a[1] + d[1] * s) {
                t = s;
                stopped = true;
                ground = true;
                break;
            }
        }
        let hit = match self.pressed_against(f, d, world) {
            Some(i) => Some((i, weapon::ZONE_BODY, 0.0)),
            None => self.on_way(a, b, t),
        };
        let end = match hit {
            Some((_, _, s)) => s,
            None => t,
        };
        let to = [a[0] + d[0] * end, a[1] + d[1] * end, a[2] + d[2] * end];
        let seen = if f.fresh { f.muzzle } else { a };
        // a bolt draws no streak
        if f.round.weapon != weapon::CROSSBOW {
            self.fight.tracers.push(Tracer { ax: seen[0], ay: seen[1], az: seen[2] as f32, bx: to[0], by: to[1], bz: to[2] as f32, ttl: TRACER });
        }
        if let Some((i, zone, _)) = hit {
            let w = f.round.weapon;
            let z = self.foes.list[i];
            let head = zone == weapon::ZONE_HEAD;
            let full = ballistics::damage(&f.round);
            // a head shot counts two and a half times and no vest helps against it
            let damage = if head { full * weapon::HEADSHOT_MULT } else { full };
            let push = if z.kind == foe::BRUTE { weapon::KNOCK_BRUTE } else { weapon::def(w).push };
            if self.hurt_zombie(world, i, damage, !head, f.from[0], f.from[1], weapon::def(w).stagger, push) && head {
                self.event(EventKind::Headshot, z.x, z.y, z.z, z.kind as f64);
            }
            self.fight.mark(to, true);
            if w == weapon::CROSSBOW {
                self.bolt_back(world, [z.x, z.y, z.z + 8.0]);
            }
            return true;
        }
        if stopped {
            self.fight.mark(to, false);
            if ground && f.round.weapon == weapon::CROSSBOW {
                self.bolt_back(world, to);
            }
            if !ground && long > 0.0 {
                // a wall or a tree wears by what force it has left
                self.chip_by(world, to, [d[0] / long, d[1] / long, d[2] / long], ballistics::damage(&f.round));
            }
        }
        stopped
    }

    // The first zombie on the way from a to b, no farther along it than `t`: which, where and at what share.
    fn on_way(&self, a: [f64; 3], b: [f64; 3], t: f64) -> Option<(usize, u8, f64)> {
        let mut targets: Vec<weapon::Target> = Vec::new();
        let mut index: Vec<usize> = Vec::new();
        for i in 0..self.foes.list.len() {
            let z = &self.foes.list[i];
            let kind = foe::def(z.kind);
            if z.alive() && weapon::segment_distance(z.x, z.y, a[0], a[1], b[0], b[1]) <= kind.radius + weapon::HIT_SLACK {
                targets.push(weapon::Target { x: z.x, y: z.y, z: z.z, radius: kind.radius, scale: kind.scale });
                index.push(i);
            }
        }
        match ballistics::met(&targets, a, b) {
            Some((k, zone, s)) if s <= t => Some((index[k], zone, s)),
            _ => None,
        }
    }

    // A round starts abreast of the figure, to its right: one that is pressed against the shooter, in front and with no wall between, gets it all
    // the same, as without ballistics.
    fn pressed_against(&mut self, f: &Flying, d: [f64; 3], world: &World) -> Option<usize> {
        let flat = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if !f.fresh || flat < 1.0e-6 {
            return None;
        }
        let (ux, uy) = (d[0] / flat, d[1] / flat);
        let chest = [f.from[0], f.from[1], self.player.lowered(self.player.z + CHEST, lying::CHEST_UP)];
        let mut near = 1.0e9;
        let mut which = None;
        for i in 0..self.foes.list.len() {
            let z = self.foes.list[i];
            let kind = foe::def(z.kind);
            let (dx, dy) = (z.x - f.from[0], z.y - f.from[1]);
            let far = dx * dx + dy * dy;
            if !z.alive() || far >= near || (z.z - self.player.z).abs() > 40.0 || !weapon::point_blank(dx, dy, ux, uy, kind.radius) {
                continue;
            }
            if world.sight_blocked(chest, [z.x, z.y, z.z + CHEST * kind.scale], &mut self.scratch).is_none() {
                near = far;
                which = Some(i);
            }
        }
        which
    }

    // Out of a car window: at `to`, whom the car's own aim has picked, the sights as if set to just that distance. `off` is what the shaking car does.
    pub(crate) fn send_at(&mut self, w: u8, from: [f64; 3], d: [f64; 3], off: f64, picked: bool, muzzle: [f64; 3]) {
        let flat = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1.0);
        let yaw = atan2(d[1] as f32, d[0] as f32) as f64 + off;
        let pitch = atan2(d[2] as f32, flat as f32) as f64;
        let zero = if picked { (flat / METRE).max(1.0) } else { self.zero_of(w) };
        self.send_off(w, from, yaw, pitch, zero, muzzle);
    }
}

// The wind as rounds feel it, units a second, from the weather's: where it blows to and how hard, with the gust of the moment.
pub fn wind_of(dir: f64, blow: f64) -> [f64; 2] {
    let turns = dir / (TWO_PI as f64);
    let a = ((turns - turns.floor()) as f32) * TWO_PI;
    [fang::math::cos(a) as f64 * blow * WIND_FULL, fang::math::sin(a) as f64 * blow * WIND_FULL]
}
