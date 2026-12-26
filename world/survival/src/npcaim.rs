// npcaim - how a scripted NPC lays its gun (docs/design/npcs.md, "Aim, in both kinds of ballistics"): what the true lay would be, with the drop, the lead and the
// wind where rounds fly, and by how much one of its skill is off it. Pure: from a View and dice of its own. Owner: the NPC slice.

use fang::math::{atan2, cos, exp2, sin, TWO_PI};
use fang::rng::Rng;

use crate::ballistics::{self, METRE};
use crate::npc::{Skill, GIRTH};
use crate::npcio::{wrap, Contact, View, LONG_AGO};
use crate::weapon;

// Where the gun should point now, as turns from where it points.
#[derive(Clone, Copy)]
pub struct Lay {
    pub turn: f32,   // to add to where it points in this step: radians to the left,
    pub tilt: f32,   // and up (a change too); together no more than the skill swings in a step
    pub chance: f32, // of a hit if it fired now, before this turn, 0..1, as it judges it itself (and more, the longer it has waited)
}

const KEPT: f64 = 1.5;       // seconds: one it laid on this short a while ago is still laid on
const HEAD_AGAIN: f64 = 3.0; // seconds until it makes up its mind anew about the head
const CHEST: f64 = 42.0;     // over the feet, times stature: where shots and a View's rise go from and to (worldlib's CHEST)
const HEAD_UP: f64 = weapon::FIGURE_HEIGHT - 0.5 * weapon::HEAD_BAND - CHEST; // from there to the middle of the head
const RANGE_LEARNT: f64 = 8.0; // seconds in which two thirds of a distance judged wrong are put right
const FORGETS: f64 = 10.0;   // and in which two thirds of what a miss taught fade
const TURNS: f64 = 110.0;    // units a second: a change of speed across this big is a change of direction,
const FULL_TURN: f64 = 500.0; // and one this big brings back this share of the first error:
const BACK: f64 = 0.5;
const PATIENT: f64 = 0.4;    // seconds past its pause it waits for a good shot before a worse one seems better,
const WEARS: f64 = 0.8;      // twice as good after so many more,
const MOST_AHEAD: f64 = 0.6;  // seconds: and as a time ahead of one who goes across
const MOST_TAUGHT: f64 = 0.2; // radians: what misses teach comes to no more
const GOOD_ENOUGH: f64 = 0.9; // this share of the best chance it could have is as good as it gets,
const MOST_WORN: f64 = 8.0;  // and never more than so many times
const WIND_TRIED: f64 = 100.0; // the crosswind a flight is followed in, to see what one of any strength does

// A flight worked out, so that it is not worked out again in every step: in still air but for a wind from the right.
#[derive(Clone, Copy)]
struct Flight {
    weapon: u8,
    zero: f64,   // metres the sights are set to,
    zeroed: f64, // and the elevation that gives
    far: f64,    // units: what the rest is for (0: nothing yet)
    lift: f64,   // the elevation that gets there
    time: f64,   // seconds it takes
    drift: f64,  // units to the left for each unit a second of wind to the left
}

impl Flight {
    fn none() -> Flight {
        Flight { weapon: 255, zero: -1.0, zeroed: 0.0, far: 0.0, lift: 0.0, time: 0.0, drift: 0.0 }
    }

    // For a gun, its sights and a distance; anew only for one that is off by more than 3 %.
    fn work(&mut self, w: u8, zero: f64, far: f64) {
        if w != self.weapon || zero != self.zero {
            self.weapon = w;
            self.zero = zero;
            self.zeroed = ballistics::lift(w, zero);
            self.far = 0.0;
        }
        if self.far > 0.0 && (far - self.far).abs() <= 0.03 * self.far {
            return;
        }
        self.far = far;
        self.lift = ballistics::lift(w, far / METRE);
        // (no rolls and no cone: it leaves exactly along the elevation, the sights set to nothing)
        let mut r = ballistics::fire(w, [0.0, 0.0, 0.0], 0.0, self.lift, 0.0, (0.0, 0.0), 0.0);
        let h = 1.0 / 60.0;
        loop {
            let (a, b) = ballistics::step(&mut r, h, [0.0, WIND_TRIED]);
            if b[0] >= far {
                let s = (far - a[0]) / (b[0] - a[0]);
                self.time = r.age - (1.0 - s) * h;
                self.drift = (a[1] + (b[1] - a[1]) * s) / WIND_TRIED;
                return;
            }
            if ballistics::spent(&r) {
                self.time = r.age;
                self.drift = r.at[1] / WIND_TRIED;
                return;
            }
        }
    }
}

pub struct Aimer {
    pub on: u32, // whom it is laid on (Contact::id); 0: nobody
    pub rng: Rng,
    what: u8,        // Contact::what of it: a zombie and a person may have the same number
    last: (u8, u32), // whom it was laid on last,
    last_t: f64,     // and when (View::time)
    wait: f64,       // seconds until the gun moves
    off: [f64; 2],   // what is left of the first error, radians: to the left, and up
    range: f64,      // the share by which it judges the distance wrong
    corr: [f64; 2],  // what its misses have taught it, radians,
    ahead: f64,      // and, in seconds, how much farther ahead of one who goes across,
    lesson: f64,     // and seconds until another can teach it something
    head: bool,      // this lay is for the head,
    head_t: f64,     // for so many seconds more
    aimed_up: f64,   // radians over the chest it means to hit
    trail: f64,      // the speed across as its hand follows it, `track` seconds behind
    seen_across: f64, // the speed across as it was, to tell a change of direction
    fall_age: f32,   // View::fall's, a step ago
    loaded: u16,     // rounds and cooldown a step ago, to tell a shot
    cooling: f32,
    waited: f64,     // seconds it has been ready to fire and has not
    phase: [f32; 4], // of its unsteadiness
    flight: Flight,
}

// What of a miss is more than the gun's own straying.
fn beyond(miss: f64, strays: f64) -> f64 {
    if miss > strays {
        miss - strays
    } else if miss < -strays {
        miss + strays
    } else {
        0.0
    }
}

// The share of a bell curve under `z` (near enough, by the logistic curve).
fn under(z: f64) -> f64 {
    1.0 / (1.0 + exp2((-2.456 * z) as f32) as f64)
}

// The chance that what strays by `s` round `at` ends up between `lo` and `hi`.
fn between(at: f64, lo: f64, hi: f64, s: f64) -> f64 {
    under((hi - at) / s) - under((lo - at) / s)
}

// A sine of the given period in seconds, smooth late in a long life.
fn wave(t: f64, period: f64, phase: f32) -> f64 {
    let turns = t / period;
    sin((turns - turns.floor()) as f32 * TWO_PI + phase) as f64
}

// What is left after `dt` of something that goes by two thirds every `seconds`.
fn thirds(dt: f64, seconds: f64) -> f64 {
    if seconds <= 0.0 { 0.0 } else { exp2((-1.585 * dt / seconds) as f32) as f64 }
}

impl Aimer {
    pub fn new(seed: u32) -> Aimer {
        let mut rng = Rng::new(seed | 1);
        let phase = [rng.next_f32() * TWO_PI, rng.next_f32() * TWO_PI, rng.next_f32() * TWO_PI, rng.next_f32() * TWO_PI];
        Aimer {
            on: 0, rng: rng, what: 0, last: (0, 0), last_t: -1.0e9, wait: 0.0, off: [0.0; 2], range: 0.0, corr: [0.0; 2], ahead: 0.0, lesson: 0.0,
            head: false, head_t: 0.0, aimed_up: 0.0, trail: 0.0, seen_across: 0.0, fall_age: LONG_AGO, loaded: 0, cooling: 0.0, waited: 0.0, phase: phase, flight: Flight::none(),
        }
    }

    // A push of up to `size` any way, at least two fifths of that.
    fn push(&mut self, size: f64) {
        let far = size * (0.4 + 0.6 * self.rng.next_f32() as f64);
        let way = self.rng.next_f32() * TWO_PI;
        self.off[0] += far * cos(way) as f64;
        self.off[1] += far * sin(way) as f64;
    }

    fn pick_head(&mut self, skill: &Skill) {
        self.head = (self.rng.next_f32() as f64) < skill.head;
        self.head_t = HEAD_AGAIN;
    }

    // Whom it is laid on from now: all over again, unless it is the one it has only just let go.
    fn take(&mut self, v: &View, c: &Contact, skill: &Skill) {
        self.on = c.id;
        self.what = c.what;
        self.fall_age = v.fall.age; // (a round that was on its way before says nothing about this one)
        self.loaded = v.arm.loaded;
        self.cooling = v.arm.wait;
        self.waited = 0.0;
        if self.last == (c.what, c.id) && v.time - self.last_t < KEPT {
            return;
        }
        self.wait = skill.reaction;
        self.off = [0.0; 2];
        self.push(skill.first);
        self.range = skill.range * (2.0 * self.rng.next_f32() as f64 - 1.0);
        self.corr = [0.0; 2];
        self.ahead = 0.0;
        self.lesson = 0.0;
        self.aimed_up = 0.0;
        self.trail = c.across as f64;
        self.seen_across = c.across as f64;
        self.pick_head(skill);
    }

    // Once a step while the gun is up: `c` is whom it is to hit.
    pub fn step(&mut self, v: &View, c: &Contact, skill: &Skill) -> Lay {
        if self.on != c.id || self.what != c.what {
            self.take(v, c, skill);
        }
        self.last = (c.what, c.id);
        self.last_t = v.time;
        let dt = v.dt as f64;
        let seen = c.age <= 0.0;
        let far = (c.distance as f64).max(1.0);
        let stature = c.stature as f64;
        let across = if seen { c.across as f64 } else { 0.0 };
        let towards = if seen { c.towards as f64 } else { 0.0 };
        let reacting = self.wait > 1.0e-6;
        // ---- a shot gone, and what came of the last one
        if v.arm.loaded < self.loaded || v.arm.wait > self.cooling + 0.01 {
            self.waited = 0.0;
        }
        self.loaded = v.arm.loaded;
        self.cooling = v.arm.wait;
        let new_fall = v.fall.age < self.fall_age;
        self.fall_age = v.fall.age;
        self.head_t -= dt;
        if self.head_t <= 0.0 || (new_fall && v.fall.hit) {
            self.pick_head(skill);
        }
        // ---- time puts right what was wrong, once the gun is moving
        if !reacting {
            let settles = thirds(dt, skill.settle);
            self.off = [self.off[0] * settles, self.off[1] * settles];
            self.range *= thirds(dt, RANGE_LEARNT);
        }
        let forgets = thirds(dt, FORGETS);
        self.corr = [self.corr[0] * forgets, self.corr[1] * forgets];
        self.ahead *= forgets;
        // one who turns about throws it off again, and what was learnt about his way is no good any more
        let change = (across - self.seen_across).abs();
        if seen && !reacting && change > TURNS {
            // (the gun goes on the old way: it is left behind)
            let back = skill.first * BACK * (change / FULL_TURN).min(1.0) * (0.4 + 0.6 * self.rng.next_f32() as f64);
            self.off[0] -= if across > self.seen_across { back } else { -back };
            self.seen_across = across;
            self.corr[0] = 0.0;
        } else {
            self.seen_across += (across - self.seen_across) * dt.min(1.0);
        }
        self.trail += (across - self.trail) * if skill.track > dt { dt / skill.track } else { 1.0 };
        // ---- the true lay, as far as it can tell: the chest, or the head (also of one of whom only that is in sight)
        self.aimed_up = if self.head || (seen && c.open < 0.5) { HEAD_UP * stature / far } else { 0.0 };
        let mut yaw = c.bearing as f64;
        let mut pitch = c.rise as f64 + self.aimed_up;
        if v.air.flying {
            let judged = far * (1.0 + self.range);
            let there = judged - towards * self.flight.time * skill.lead;
            self.flight.work(v.arm.weapon, v.air.zero as f64, there.max(1.0));
            let t = self.flight.time;
            let lead = atan2((across * t) as f32, (judged - towards * t).max(1.0) as f32) as f64;
            let drift = v.air.across as f64 * self.flight.drift / judged;
            yaw += skill.lead * lead - skill.windage * drift;
            pitch += self.flight.lift - self.flight.zeroed;
        }
        // ---- a miss it has seen: some of it comes out, but for what the gun strays by anyway (it meant to go by so much over the chest). One lesson for
        // each flight: a round that left before the last one was taken in says nothing new.
        self.lesson -= dt;
        if new_fall && !v.fall.hit && !reacting && self.lesson <= 0.0 {
            let strays = self.strays(v, v.arm.cone as f64);
            // (of one who goes across it learns how much longer to hold ahead, which turns about with him)
            let aside = beyond(v.fall.aside as f64, strays);
            if across.abs() > TURNS {
                self.ahead = (self.ahead - skill.correct * aside * far / across).max(-0.1).min(MOST_AHEAD);
            } else {
                self.corr[0] -= skill.correct * aside;
            }
            self.corr[1] -= skill.correct * beyond(v.fall.over as f64 - self.aimed_up, strays);
            self.corr = [self.corr[0].max(-MOST_TAUGHT).min(MOST_TAUGHT), self.corr[1].max(-MOST_TAUGHT).min(MOST_TAUGHT)];
            self.lesson = if v.air.flying { self.flight.time + 0.1 } else { 0.0 };
        }
        yaw += self.corr[0] + self.ahead * across / far;
        pitch += self.corr[1];
        // ---- and how far off that one of this skill is
        let tired = 1.0 - (v.me.stamina as f64).max(0.0).min(100.0) / 100.0;
        let mut shaky = skill.steady * (1.0 + v.me.speed as f64 / 100.0) * (1.0 + 1.2 * tired);
        if (v.struck as f64) < 2.0 {
            shaky *= 3.0 - v.struck as f64;
        }
        if v.me.sneaking {
            shaky *= 0.7;
        }
        let behind = -self.trail * skill.track / far;
        let wander_yaw = shaky * (0.7 * wave(v.time, 2.3, self.phase[0]) + 0.4 * wave(v.time, 0.9, self.phase[1]));
        let wander_pitch = shaky * (0.7 * wave(v.time, 1.9, self.phase[2]) + 0.4 * wave(v.time, 1.1, self.phase[3]));
        let turn = wrap((yaw + behind + self.off[0] + wander_yaw) as f32) as f64;
        let tilt = pitch + self.off[1] + wander_pitch - v.me.pitch as f64;
        // ---- still taking it in
        if reacting {
            self.wait -= dt;
            return Lay { turn: 0.0, tilt: 0.0, chance: 0.0 };
        }
        // ---- the chance: it takes the gun to be where it wants it but for what it still has to turn, and knows roughly how unsteady it is
        let settled = 0.7 * shaky + 0.3 * behind.abs();
        let unsure = settled + 0.5 * (self.off[0] * self.off[0] + self.off[1] * self.off[1]).sqrt();
        let mut chance = self.chance(v, far, stature, [-turn, self.aimed_up - tilt], v.arm.cone as f64, unsure);
        // there is no use in waiting for better than it can ever have: settled, on the mark and with the gun still
        let best = self.chance(v, far, stature, [0.0, self.aimed_up], 0.0, settled);
        chance *= (skill.patience / (GOOD_ENOUGH * best).max(1.0e-3)).max(1.0).min(MOST_WORN);
        if !seen {
            chance *= exp2(-2.0 * c.age) as f64;
        }
        // one who waits long for a good shot makes do with a worse one
        if v.arm.wait <= 0.0 && v.arm.reload <= 0.0 && v.arm.loaded > 0 {
            self.waited += dt;
        }
        let worn = 1.0 + (self.waited - skill.pause - PATIENT).max(0.0) / WEARS;
        chance = (chance * worn.min(MOST_WORN)).min(1.0);
        // (rounds that are there at once end after so many metres)
        if !v.air.flying && far > weapon::flight(v.arm.weapon) {
            chance = 0.0;
        }
        // ---- no faster than it swings
        let most = skill.swing * dt;
        let length = (turn * turn + tilt * tilt).sqrt();
        let share = if length > most { most / length } else { 1.0 };
        Lay { turn: (turn * share) as f32, tilt: (tilt * share) as f32, chance: chance as f32 }
    }

    // How far a round of this gun may go from where it points, radians, with the hands holding it in `cone`.
    fn strays(&self, v: &View, cone: f64) -> f64 {
        if !v.air.flying {
            return cone;
        }
        let load = ballistics::load(v.arm.weapon);
        cone + load.scatter + load.pattern
    }

    // The chance of a hit with the gun `at` from the chest (radians to the left, and up), on one `far` off and so high, when it strays by `unsure` and the cone.
    fn chance(&self, v: &View, far: f64, stature: f64, at: [f64; 2], hands: f64, unsure: f64) -> f64 {
        let w = v.arm.weapon;
        let cone = self.strays(v, hands);
        let mut pellets = 1;
        let mut fanned = false;
        if v.air.flying {
            pellets = ballistics::load(w).pellets;
        } else if weapon::def(w).pellets > 1 {
            pellets = weapon::def(w).pellets;
            fanned = true;
        }
        // (what is spread evenly over a disc of radius r strays by about 0.6 r each way)
        let s = (unsure * unsure + 0.36 * cone * cone).sqrt().max(1.0e-5);
        let half = (GIRTH + weapon::HIT_SLACK) / far;
        let high = between(at[1], -CHEST * stature / far, (weapon::FIGURE_HEIGHT - CHEST) * stature / far, s);
        if fanned {
            // a fan goes side by side: what one misses another may take
            let mut any = 0.0;
            for k in 0..pellets {
                any += between(at[0] + weapon::pellet_offset(w, k), -half, half, s);
            }
            return any.min(1.0) * high;
        }
        // (the pellets of a shell are not each thrown by itself: they count for a little over half as many)
        let one = between(at[0], -half, half, s) * high;
        let mut miss = 1.0;
        for _k in 0..(1 + pellets / 2) {
            miss *= 1.0 - one;
        }
        1.0 - miss
    }

    // The gun is down, or there is nobody to lay it on.
    pub fn drop(&mut self) {
        self.on = 0;
        self.what = 0;
    }
}
