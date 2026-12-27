// logfly - a trunk or a lamp's post that something fast has struck (docs/design/destruction.md, "Struck by a car"): torn off its foot it is a
// rod that flies, turns over, strikes the ground and roofs, may break in two there, and slides until it rests. From then on it is a log like any
// other (logs.rs). A car that runs into a loose one sends it off again. The numbers are survival::timber.

use fang::math::{atan2, cos, sin};
use survival::timber;
use worldgen::hash::mixed;

use crate::logs::{self, Lie, Log, Off};
use crate::obstacle::Obstacle;
use crate::world::World;

const STEP: f64 = 1.0 / 120.0; // seconds the rod goes in one go
const TOUCH: [f64; 5] = [-1.0, -0.5, 0.0, 0.5, 1.0]; // where along its half it can touch what is under it
const WALL: f64 = 45.0; // what is this much higher than the trunk's lower side stands in its way like a wall
const AGAIN: f64 = 0.35; // seconds after a crash until the next is one of its own
const SALT: i32 = 8161;

// How it moves: its middle, the way from its butt to its top (a unit vector), the speed of the middle, and its turning, radians a second.
#[derive(Clone, Copy)]
pub struct Flight {
    pub c: [f64; 3],
    pub d: [f64; 3],
    pub v: [f64; 3],
    pub w: [f64; 3],
    pub rests: f64, // seconds it has hardly moved
    pub since: f64, // and since it last struck something hard
    pub hit: bool,  // it has just done so, and nobody has heard of it yet (survive_timber.rs)
    pub first: bool, // it has not struck anything yet
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn plus(a: [f64; 3], b: [f64; 3], by: f64) -> [f64; 3] {
    [a[0] + b[0] * by, a[1] + b[1] * by, a[2] + b[2] * by]
}

fn unit(a: [f64; 3]) -> [f64; 3] {
    let long = dot(a, a).sqrt().max(1.0e-9);
    [a[0] / long, a[1] / long, a[2] / long]
}

impl Flight {
    // An impulse over the mass of the rod, `jm`, at `r` from its middle. `i`: its moment of inertia over its mass.
    fn pushed(&mut self, r: [f64; 3], jm: [f64; 3], i: f64) {
        self.v = plus(self.v, jm, 1.0);
        let t = cross(r, jm);
        // (a rod does not turn about itself)
        let along = dot(t, self.d);
        self.w = plus(self.w, plus(t, self.d, -along), 1.0 / i);
    }

    // The speed of the point at `r` from its middle.
    fn speed_at(&self, r: [f64; 3]) -> [f64; 3] {
        plus(self.v, cross(self.w, r), 1.0)
    }
}

// How hard it is to move the point at `r` along `n`: the inverse of its share of the mass.
fn yields(r: [f64; 3], n: [f64; 3], i: f64) -> f64 {
    let t = cross(r, n);
    1.0 + dot(t, t) / i
}

impl Log {
    // Half the length of what there is of it, and its moment of inertia over its mass.
    fn half(&self) -> (f64, f64) {
        let a = ((self.top() - self.low()) * 0.5).max(10.0);
        (a, a * a / 3.0)
    }

    // The line it is on in flight.
    pub(crate) fn line_of(&self, f: &Flight) -> Lie {
        let out = (f.d[0] * f.d[0] + f.d[1] * f.d[1]).sqrt();
        let (ux, uy) = if out > 1.0e-4 { (f.d[0] / out, f.d[1] / out) } else { (self.ux, self.uy) };
        let m = self.middle();
        Lie { x: f.c[0] - ux * out * m, y: f.c[1] - uy * out * m, z: f.c[2] - f.d[2] * m, ux: ux, uy: uy, out: out, up: f.d[2] }
    }

    // The same as Log::stance() has it: the lower rim of its lower end, the way it points and how far it leans.
    pub(crate) fn stance_of(&self, f: &Flight) -> ([f64; 3], (f64, f64), f64) {
        let lie = self.line_of(f);
        let (p, r) = (lie.point(self.low()), self.thick(self.low()));
        let rim = [p[0] + lie.ux * lie.up * r, p[1] + lie.uy * lie.up * r, p[2] - lie.out * r];
        (rim, (lie.ux, lie.uy), atan2(lie.out as f32, lie.up as f32) as f64)
    }

    // The flight is over: it lies as it is.
    pub fn rested(mut self) -> Log {
        if let Some(f) = self.flight {
            let (rim, way, lean) = self.stance_of(&f);
            self.ux = way.0;
            self.uy = way.1;
            self.off = Off::none();
            self.off.at = rim;
            self.rest = lean.max(0.05).min(2.8);
            self.flight = None;
            self = self.landed();
        }
        self
    }

    // It is struck at `h` along it by something that goes the way `way` (a unit vector) at `speed`.
    fn struck(&mut self, h: f64, way: [f64; 3], speed: f64) {
        let lie = self.now();
        let d = unit([lie.ux * lie.out, lie.uy * lie.out, lie.up]);
        let mut f = match self.flight {
            Some(f) => f,
            None => Flight { c: lie.point(self.middle()), d: d, v: [0.0; 3], w: [0.0; 3], rests: 0.0, since: AGAIN, hit: false, first: true },
        };
        let (a, i) = self.half();
        let along = (h - self.middle()).max(-a).min(a);
        let r = [f.d[0] * along, f.d[1] * along, f.d[2] * along];
        let gets = speed - dot(f.speed_at(r), way);
        if gets > 0.0 {
            let jm = gets / yields(r, way, i);
            f.pushed(r, [way[0] * jm, way[1] * jm, way[2] * jm], i);
        }
        f.rests = 0.0;
        self.flight = Some(f);
        self.told = logs::HEARD;
    }
}

impl World {
    // A car that went the way (hx, hy) at `speed` has struck the tree or the lamp `o`, `aside` of its middle (to its right; -1 to 1): what stood there
    // is torn off its foot and flies. False: it stands (fell_tree).
    pub fn knock_down(&mut self, o: &Obstacle, way: (f64, f64), aside: f64, speed: f64, near: (f64, f64)) -> bool {
        if !self.fell_tree(o, way, timber::STUMP.0, near) {
            return false;
        }
        // (fell_tree has put it last, or last but for the ones that went for it)
        let i = match self.logs.list.iter().position(|l| l.part == 0 && l.x == o.x && l.y == o.y) {
            Some(i) => i,
            None => return true,
        };
        self.tear_off(i);
        let n = self.logs.list.len() - 1;
        // it goes off to the side on which the car met it
        let turn = aside * timber::GLANCES + (mixed(o.x, o.y, SALT) - 0.5) * 0.12;
        let (s, c) = (sin(turn as f32) as f64, cos(turn as f32) as f64);
        let l = &mut self.logs.list[n];
        // (a tall one is not lifted: its foot is knocked from under it, and it goes over)
        let tall = ((l.top() - l.low()) / timber::LONG).max(1.0);
        let to = unit([way.0 * c - way.1 * s, way.0 * s + way.1 * c, timber::LIFTS / (tall * tall)]);
        l.struck(l.low() + timber::BUMPER, to, speed * timber::THROWS);
        if let Some(f) = l.flight.as_mut() {
            // (no two go over alike)
            let q = (mixed(o.x, o.y, SALT + 1) - 0.5) * 0.7 + aside * 0.35;
            f.w = plus([f.w[0] * tall.min(1.8), f.w[1] * tall.min(1.8), f.w[2] * tall.min(1.8)], [way.0, way.1, 0.0], q);
        }
        true
    }

    // All that there is of log `i`, on its stump, comes off it: a part of its own, the last of the list.
    fn tear_off(&mut self, i: usize) {
        let l = self.logs.list[i];
        let mut b = l.as_it_lies();
        let (rim, way, lean) = b.stance();
        let (ux, uy) = way;
        b.part = self.free_part(&l);
        b.off = Off::none();
        b.off.at = rim;
        b.ux = ux;
        b.uy = uy;
        b.rest = lean.max(0.05);
        b.snaps = 0;
        b = b.landed();
        let a = &mut self.logs.list[i];
        a.gone = ((1u32 << (a.n as u32)) - 1) as u16;
        a.snaps = 0;
        *a = a.landed();
        self.logs.list.push(b);
        self.logs.touch();
    }

    // The first number that no part of this tree has.
    fn free_part(&self, l: &Log) -> u8 {
        let mut k = 1;
        while self.logs.list.iter().any(|q| q.x == l.x && q.y == l.y && q.part == k) {
            k += 1;
        }
        k
    }

    // The loose log number `i` is struck near (x, y) by a car that goes the way (hx, hy) at `speed`, and is sent off. The share of the mass of a common
    // car that it is; None: it is too heavy for that, or has too many parts.
    pub fn shove_log(&mut self, i: usize, at: (f64, f64), way: (f64, f64), speed: f64) -> Option<f64> {
        let l = *self.logs.list.get(i)?;
        if l.r >= timber::SHOVED || !l.lies() || l.is_stump() {
            return None;
        }
        let mut i = i;
        if l.part == 0 {
            if self.logs.list.iter().filter(|q| q.x == l.x && q.y == l.y).count() >= timber::PARTS {
                return None;
            }
            self.tear_off(i);
            i = self.logs.list.len() - 1;
        }
        let l = &mut self.logs.list[i];
        *l = l.as_it_lies();
        let lie = l.now();
        let h = ((at.0 - lie.x) * lie.ux + (at.1 - lie.y) * lie.uy) / lie.out.max(0.1);
        l.struck(h.max(l.low()).min(l.top()), unit([way.0, way.1, timber::SCOOPS]), speed);
        let share = (l.top() - l.low()) / l.high;
        let mass = l.mass() * share;
        self.logs.touch();
        Some(mass)
    }

    // `dt` seconds go by for those in flight.
    pub(crate) fn logs_fly(&mut self, dt: f64) {
        let mut near: Vec<Obstacle> = Vec::new();
        let mut i = 0;
        while i < self.logs.list.len() {
            if self.logs.list[i].flight.is_none() {
                i += 1;
                continue;
            }
            let steps = (dt / STEP).ceil().max(1.0).min(12.0);
            for _n in 0..(steps as usize) {
                self.fly(i, dt / steps, &mut near);
                if self.logs.list[i].flight.is_none() {
                    self.logs.touch();
                    break;
                }
            }
            i += 1;
        }
    }

    fn fly(&mut self, n: usize, dt: f64, near: &mut Vec<Obstacle>) {
        let l = self.logs.list[n];
        let mut f = match l.flight {
            Some(f) => f,
            None => return,
        };
        let (a, i) = l.half();
        f.since += dt;
        f.v[2] -= timber::GRAVITY * dt;
        f.c = plus(f.c, f.v, dt);
        f.d = unit(plus(f.d, cross(f.w, f.d), dt));
        f.w = plus(f.w, f.d, -dot(f.w, f.d));
        let (mut deepest, mut hard, mut wall, mut touches) = (0.0f64, 0.0f64, false, false);
        for t in TOUCH.iter() {
            let h = l.middle() + a * t;
            let thick = l.thick(h) + logs::held_at(&l, h);
            let r = [f.d[0] * a * t, f.d[1] * a * t, f.d[2] * a * t - thick * (1.0 - f.d[2] * f.d[2]).max(0.0).sqrt()];
            let p = plus(f.c, r, 1.0);
            let deep = self.bears(p[0], p[1], 1.0e9, near) - p[2];
            if deep <= 0.0 {
                continue;
            }
            if deep > WALL {
                wall = true;
                continue;
            }
            touches = true;
            deepest = deepest.max(deep);
            let v = f.speed_at(r);
            if v[2] < 0.0 {
                hard = hard.max(-v[2]);
                let e = if -v[2] > timber::BOUNCES_FROM { timber::BOUNCES } else { 0.0 };
                let up = -v[2] * (1.0 + e) / yields(r, [0.0, 0.0, 1.0], i);
                f.pushed(r, [0.0, 0.0, up], i);
                // it drags along the ground
                let v = f.speed_at(r);
                let slides = (v[0] * v[0] + v[1] * v[1]).sqrt();
                if slides > 1.0e-6 {
                    let back = [-v[0] / slides, -v[1] / slides, 0.0];
                    let drag = (slides / yields(r, back, i)).min(up * timber::DRAGS);
                    f.pushed(r, [back[0] * drag, back[1] * drag, 0.0], i);
                }
            }
        }
        if wall {
            // it bounces off a wall and drops down before it
            let flat = (f.v[0] * f.v[0] + f.v[1] * f.v[1]).sqrt();
            hard = hard.max(flat);
            f.c[0] -= f.v[0] * dt * 2.0;
            f.c[1] -= f.v[1] * dt * 2.0;
            f.v[0] *= -timber::BOUNCES;
            f.v[1] *= -timber::BOUNCES;
            f.w = [f.w[0] * 0.6, f.w[1] * 0.6, f.w[2] * 0.6];
        }
        if touches {
            f.c[2] += deepest * 0.4;
            let less = (1.0 - 1.6 * dt).max(0.0);
            f.v = [f.v[0] * less, f.v[1] * less, f.v[2]];
            f.w = [f.w[0] * less, f.w[1] * less, f.w[2] * less];
        }
        if hard > timber::CRASHES && f.since >= AGAIN {
            f.since = 0.0;
            f.hit = true;
            if f.first {
                f.first = false;
                self.logs.list[n].flight = Some(f);
                self.snaps_in_flight(n, hard);
                return;
            }
        }
        let calm = dot(f.v, f.v) < timber::CALM * timber::CALM && dot(f.w, f.w) * a * a < timber::CALM * timber::CALM;
        f.rests = if calm && (touches || wall) { f.rests + dt } else { 0.0 };
        self.logs.list[n].age += dt;
        self.logs.list[n].flight = Some(f);
        // (whatever holds it, there is an end to it)
        if f.rests > timber::RESTS_FOR || self.logs.list[n].age > timber::FLIES_MOST {
            self.logs.list[n] = self.logs.list[n].rested();
        }
    }

    // Log `n` has struck something for the first time, so hard. It may break in two there, and both halves fly on.
    fn snaps_in_flight(&mut self, n: usize, hard: f64) {
        let l = self.logs.list[n];
        let f = match l.flight {
            Some(f) => f,
            None => return,
        };
        let long = l.top() - l.low();
        let parts = self.logs.list.iter().filter(|q| q.x == l.x && q.y == l.y).count();
        if l.post != 0 || parts >= timber::PARTS || mixed(l.x, l.y, SALT + 2) > timber::snaps(long, hard) {
            return;
        }
        let place = l.low() + long * timber::cracks_at(mixed(l.x, l.y, SALT + 3));
        let k = match timber::boundary(l.high, l.n, l.first, l.end, l.gone, place, 0.0) {
            Some((k, _)) => k,
            None => return,
        };
        let (mut a, mut b) = (l, l);
        a.end = k;
        b.first = k;
        b.part = self.free_part(&l);
        b.at = k;
        b.left = 1.0;
        a.at = a.first;
        a.left = 1.0;
        b.told = logs::SNAPS;
        // the halves go on as they went, and kick up where they part
        let kick = timber::KICKS * (hard / 300.0).min(1.5);
        let side = unit(cross(f.d, [0.0, 0.0, 1.0]));
        for (q, way) in [(&mut a, 1.0), (&mut b, -1.0)] {
            let along = q.middle() - l.middle();
            let r = [f.d[0] * along, f.d[1] * along, f.d[2] * along];
            let mut g = f;
            g.c = plus(f.c, r, 1.0);
            g.v = f.speed_at(r);
            g.v[2] = g.v[2].abs() * 0.3 + kick * 40.0;
            g.w = plus(f.w, side, kick * way);
            g.hit = f.hit && way > 0.0;
            q.flight = Some(g);
        }
        self.logs.list[n] = a;
        self.logs.list.push(b);
        self.logs.touch();
    }
}
