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
use crate::survive_npchands::{beside, Aimed, Shooter, Struck};
use crate::survive_npcs::PLAYER;
use crate::world::World;

pub const WIND_FULL: f64 = 600.0; // units a second of a wind of strength 1: 18 m/s
const MOST: usize = 64; // rounds in the air: seven shells
const MOST_OTHERS: usize = 128; // and of all who are no players: theirs never take the place of the player's
const GROUND_STEP: f64 = 30.0; // between two looks for the ground along a way
const JOIN: f64 = 1300.0; // units until a round that left the muzzle is drawn on the line it flies along, or as far as what was aimed at, if that is nearer
const TRACER: f32 = 0.02; // seconds a step's way is seen: one frame, so that one sees it fly

#[derive(Clone, Copy)]
pub struct Flying {
    pub round: Round,
    by: Shooter,      // whose it is, and where that one stood when it was fired
    aside: [f64; 3],  // from where it started to the gun's muzzle: it is drawn so far beside its line at first,
    joins: f64,       // and on it after so many units
    gone: f64,        // units it has come
    fresh: bool,      // it has not moved yet
    mark: Option<Aimed>, // an NPC's: whom it was meant for, until it has seen where it went
}

impl Flying {
    // Where it is drawn when it is at `p`.
    fn seen(&self, p: [f64; 3]) -> [f64; 3] {
        let left = (1.0 - self.gone / self.joins).max(0.0);
        [p[0] + self.aside[0] * left, p[1] + self.aside[1] * left, p[2] + self.aside[2] * left]
    }
}

impl Survival {
    // What gun `w` sends off from `at` along yaw and pitch, its sights set to `zero` metres: one round, or the pellets in their pattern. They are seen
    // to leave the `muzzle`; `far`: how far off is what was aimed at.
    pub(crate) fn send_off(&mut self, w: u8, at: [f64; 3], yaw: f64, pitch: f64, zero: f64, muzzle: [f64; 3], far: f64) {
        let load = ballistics::load(w);
        for _k in 0..load.pellets {
            let rolls = (self.fight.rng.next_f32() as f64, self.fight.rng.next_f32() as f64);
            let round = ballistics::fire(w, at, yaw, pitch, zero, rolls, load.pattern);
            let by = self.player_shooter();
            self.fly(round, by, muzzle, far, None);
        }
    }

    // One more in the air: the player's or an NPC's.
    pub(crate) fn fly(&mut self, round: Round, by: Shooter, muzzle: [f64; 3], far: f64, mark: Option<Aimed>) {
        let mine = by.by == PLAYER;
        let mut flying = 0;
        let mut oldest = 0;
        for k in (0..self.fight.rounds.len()).rev() {
            if (self.fight.rounds[k].by.by == PLAYER) == mine {
                flying += 1;
                oldest = k;
            }
        }
        if flying >= if mine { MOST } else { MOST_OTHERS } {
            self.fight.rounds.remove(oldest);
        }
        let aside = [muzzle[0] - round.at[0], muzzle[1] - round.at[1], muzzle[2] - round.at[2]];
        self.fight.rounds.push(Flying { round: round, by: by, aside: aside, joins: far.min(JOIN).max(1.0), gone: 0.0, fresh: true, mark: mark });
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
            if world.in_earth(a[0] + d[0] * s, a[1] + d[1] * s, a[2] + d[2] * s) {
                t = s;
                stopped = true;
                ground = true;
                break;
            }
        }
        let hit = match self.pressed_against(f, d, world) {
            Some(i) => Some((i, weapon::ZONE_BODY, 0.0)),
            None => self.on_way(world, f.by.by, a, b, t),
        };
        let end = match hit {
            Some((_, _, s)) => s,
            None => t,
        };
        if self.wildlife.is_on() && long > 1.0e-6 {
            let dir = [d[0] / long, d[1] / long, d[2] / long];
            if let Some((ai, at_d, head)) = self.wildlife.ray_hit(a, dir, long * end) {
                let to_a = [a[0] + dir[0] * at_d, a[1] + dir[1] * at_d, a[2] + dir[2] * at_d];
                let full = ballistics::damage(&f.round);
                let damage = if head { full * 1.8 } else { full };
                self.hurt_animal(ai, damage, to_a);
                self.fight.mark(to_a, true);
                if f.round.weapon == weapon::CROSSBOW {
                    self.bolt_of(world, to_a, &f.by);
                }
                return true;
            }
        }
        let to = [a[0] + d[0] * end, a[1] + d[1] * end, a[2] + d[2] * end];
        // seen from the muzzle on, and by and by on its true line; what it meets it is seen to meet
        let seen = f.seen(a);
        f.gone += long * end;
        let till = if hit.is_some() || stopped { to } else { f.seen(to) };
        // a bolt draws no streak
        if f.round.weapon != weapon::CROSSBOW {
            self.fight.tracers.push(Tracer { ax: seen[0], ay: seen[1], az: seen[2] as f32, bx: till[0], by: till[1], bz: till[2] as f32, ttl: TRACER });
        }
        let met = hit.map(|h| h.0);
        self.npc_passed(a, to, &f.by, met);
        self.round_past(world, a, to, ballistics::damage(&f.round), f.by.by);
        self.round_told(f, a, to, met, met.is_some() || stopped);
        if let Some((Struck::Person(who), zone, _)) = hit {
            let w = f.round.weapon;
            let o = self.person_place(who);
            self.person_hit(who, ballistics::damage(&f.round), zone == weapon::ZONE_HEAD, to, &f.by);
            self.fight.mark(to, true);
            if w == weapon::CROSSBOW {
                self.bolt_of(world, [o[0], o[1], o[2] + 8.0], &f.by);
            }
            return true;
        }
        if let Some((Struck::Zombie(i), zone, _)) = hit {
            let w = f.round.weapon;
            let z = self.foes.list[i];
            let head = zone == weapon::ZONE_HEAD;
            let full = ballistics::damage(&f.round);
            // a head shot counts two and a half times and no vest helps against it
            let damage = if head { full * weapon::HEADSHOT_MULT } else { full };
            let push = if z.kind == foe::BRUTE { weapon::KNOCK_BRUTE } else { weapon::def(w).push };
            if self.hurt_zombie_by(world, i, damage, !head, f.by.from[0], f.by.from[1], weapon::def(w).stagger, push, f.by.by) && head && f.by.by == PLAYER {
                self.event(EventKind::Headshot, z.x, z.y, z.z, z.kind as f64);
            }
            self.fight.mark(to, true);
            if w == weapon::CROSSBOW {
                self.bolt_of(world, [z.x, z.y, z.z + 8.0], &f.by);
            }
            return true;
        }
        if stopped {
            self.fight.mark(to, false);
            if ground && f.round.weapon == weapon::CROSSBOW {
                self.bolt_of(world, to, &f.by);
            }
            if !ground && long > 0.0 && f.by.by == PLAYER {
                // a wall or a tree wears by what force it has left (only the player's rounds do that)
                self.chip_by(world, to, [d[0] / long, d[1] / long, d[2] / long], ballistics::damage(&f.round));
            }
        }
        stopped
    }

    // An NPC's round: once it is as far as its mark, or ends before that, its shooter sees where it went.
    fn round_told(&mut self, f: &mut Flying, a: [f64; 3], to: [f64; 3], met: Option<Struck>, ends: bool) {
        let m = match f.mark {
            Some(m) => m,
            None => return,
        };
        let from = [f.by.from[0], f.by.from[1], f.by.chest];
        let at = self.mark_now(&m);
        let flat = |p: [f64; 3]| ((p[0] - from[0]) * (p[0] - from[0]) + (p[1] - from[1]) * (p[1] - from[1])).sqrt();
        let hit = met.map_or(false, |s| self.is_mark(&m, s));
        let (far, near, end) = (flat(at), flat(a), flat(to));
        if !hit && !ends && end < far {
            return; // (not there yet)
        }
        // where it was as it got as far as the mark
        let s = if end > far && end > near { ((far - near) / (end - near)).max(0.0) } else { 1.0 };
        let p = [a[0] + (to[0] - a[0]) * s, a[1] + (to[1] - a[1]) * s, a[2] + (to[2] - a[2]) * s];
        let (aside, over) = beside(from, at, p);
        self.npc_saw_fall(f.by.by, hit, aside, over);
        f.mark = None;
    }

    // The first zombie or person on the way from a to b of a round of `by`, no farther along it than `t`: which, where and at what share.
    fn on_way(&self, world: &World, by: u32, a: [f64; 3], b: [f64; 3], t: f64) -> Option<(Struck, u8, f64)> {
        let mut targets: Vec<weapon::Target> = Vec::new();
        let mut index: Vec<usize> = Vec::new();
        for i in 0..self.foes.list.len() {
            let z = &self.foes.list[i];
            let kind = foe::def(z.kind);
            if z.alive() && weapon::segment_distance(z.x, z.y, a[0], a[1], b[0], b[1]) <= kind.radius + weapon::HIT_SLACK && !world.blocks.shields(a, b, z.x, z.y) {
                targets.push(weapon::Target { x: z.x, y: z.y, z: z.z, radius: kind.radius, scale: kind.scale });
                index.push(i);
            }
        }
        let mut people: Vec<weapon::Target> = Vec::new();
        let mut who: Vec<u32> = Vec::new();
        self.npc_targets(by, &mut people, &mut who);
        let mut them: Vec<u32> = Vec::new();
        for k in 0..people.len() {
            let o = people[k];
            if weapon::segment_distance(o.x, o.y, a[0], a[1], b[0], b[1]) <= o.radius + weapon::HIT_SLACK && !world.blocks.shields(a, b, o.x, o.y) {
                targets.push(o);
                them.push(who[k]);
            }
        }
        match ballistics::met(&targets, a, b) {
            Some((k, zone, s)) if s <= t => Some((if k < index.len() { Struck::Zombie(index[k]) } else { Struck::Person(them[k - index.len()]) }, zone, s)),
            _ => None,
        }
    }

    // A round starts abreast of the figure, to its right: one that is pressed against the shooter, in front and with no wall between, gets it all
    // the same, as without ballistics.
    fn pressed_against(&mut self, f: &Flying, d: [f64; 3], world: &World) -> Option<Struck> {
        let flat = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if !f.fresh || flat < 1.0e-6 {
            return None;
        }
        let (ux, uy) = (d[0] / flat, d[1] / flat);
        let from = f.by.from;
        let (feet, up) = if f.by.by == PLAYER { (self.player.z, self.player.lowered(self.player.z + CHEST, lying::CHEST_UP)) } else { (from[2], f.by.chest) };
        let chest = [from[0], from[1], up];
        let mut near = 1.0e9;
        let mut which = None;
        for i in 0..self.foes.list.len() {
            let z = self.foes.list[i];
            let kind = foe::def(z.kind);
            let (dx, dy) = (z.x - from[0], z.y - from[1]);
            let far = dx * dx + dy * dy;
            if !z.alive() || far >= near || (z.z - feet).abs() > 40.0 || !weapon::point_blank(dx, dy, ux, uy, kind.radius) {
                continue;
            }
            if world.sight_blocked(chest, [z.x, z.y, z.z + CHEST * kind.scale], &mut self.scratch).is_none() {
                near = far;
                which = Some(Struck::Zombie(i));
            }
        }
        let mut people: Vec<weapon::Target> = Vec::new();
        let mut who: Vec<u32> = Vec::new();
        self.npc_targets(f.by.by, &mut people, &mut who);
        for k in 0..people.len() {
            let o = people[k];
            let (dx, dy) = (o.x - from[0], o.y - from[1]);
            let far = dx * dx + dy * dy;
            if far >= near || (o.z - feet).abs() > 40.0 || !weapon::point_blank(dx, dy, ux, uy, o.radius) {
                continue;
            }
            if world.sight_blocked(chest, [o.x, o.y, o.z + CHEST * o.scale], &mut self.scratch).is_none() {
                near = far;
                which = Some(Struck::Person(who[k]));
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
        self.send_off(w, from, yaw, pitch, zero, muzzle, if picked { flat } else { JOIN });
    }
}

// The wind as rounds feel it, units a second, from the weather's: where it blows to and how hard, with the gust of the moment.
pub fn wind_of(dir: f64, blow: f64) -> [f64; 2] {
    let turns = dir / (TWO_PI as f64);
    let a = ((turns - turns.floor()) as f32) * TWO_PI;
    [fang::math::cos(a) as f64 * blow * WIND_FULL, fang::math::sin(a) as f64 * blow * WIND_FULL]
}
