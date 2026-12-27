// logs - the trees that have been felled (docs/design/destruction.md, "Trees"): on their way down, and what stays of them, a stump and a log with its
// crown. This file is where they are. A tree turns over the rim of its stump, on the side it falls to, until something stops it: the ground, a
// roof, a rock, a car, what the player built. There it may break ("Trees that break"): then each part is a log of its own. What it does to whom it falls
// on, and how it is chopped up, is survive_timber.rs; the numbers are survival::timber. With none felled every question is answered at once and nothing
// in the world is other than it was.
//
// A place along a log is `h`, its distance from the cut in game units: 0 at the stump, `high` at the top. A part that broke off counts from the cut too.

use fang::math::{atan2, cos, exp2, log2, sin};
use survival::timber;

use crate::collide;
use crate::game::Game;
use crate::grove::GroveTree;
use crate::logwalk::Squares;
use crate::obstacle::{Obstacle, KIND_CAR, KIND_ROCK, KIND_TRUNK};
use crate::skydive;
use crate::world::World;

const LEVEL: f64 = 1.6; // about how far a tree leans that lies on level ground, radians from upright
const STEEPEST: f64 = 2.2; // and at most, down a slope,
const HANGS: f64 = 2.8; // or a part that hangs from where it broke
const SETTLES: f64 = 0.6; // seconds it still stirs after it has come down
const JUMPS: f64 = 0.03; // and how far, radians
const TAPER: f64 = 0.85; // of its radius a trunk loses on the way to its top
// Log::told.
pub const FALLS: u8 = 0; // it has been cut through (or falls on), and nobody has heard of it yet
pub const HEARD: u8 = 1; // it is on its way down
pub const LANDED: u8 = 2; // it has come down, and what lay under it has been hit

const APART: f64 = 12.0; // game units between the places where what stops it is looked for
const HELD_UP: f64 = 0.12; // of the crown's radius its boughs hold the trunk off the ground, at most
const HELD_MOST: f64 = 14.0; // so far

// A felled tree, or one of the parts it has broken into. A part has the whole tree's measures (r to crown_r, n and tree) and, of the lengths, its own.
#[derive(Clone, Copy)]
pub struct Log {
    pub x: f64, // the foot the tree had, which says which tree it was (the removal in the edits has the same),
    pub y: f64,
    pub part: u8, // and which part of it: 0 the one on the stump, or all of it; then 1, 2, 3 as they broke off
    pub z: f64,   // the ground at the foot
    pub ux: f64,  // the way it falls, and lies: a unit vector
    pub uy: f64,
    pub r: f64,       // the trunk's radius near the foot
    pub cut: f64,     // how far above the ground it was cut through: the height of its stump
    pub high: f64,    // from there to its top
    pub crown: f64,   // from there to where its crown begins
    pub crown_r: f64, // the crown's radius
    pub rest: f64,    // how far it leans in the end, radians from upright
    pub takes: f64,   // seconds until then
    pub age: f64,     // seconds since it was cut through, or broke off
    pub told: u8,     // FALLS, HEARD or LANDED: what survive_timber.rs has made of it
    pub n: u8,        // the lengths the whole tree can be chopped into, the first at the stump:
    pub first: u8,    // this part has those from here
    pub end: u8,      // to before here
    pub gone: u16,    // but for those that have been taken, as bits
    pub snaps: u8,    // the length before which it breaks when it has come down; 0: it does not
    pub at: u8,       // the one that was struck last,
    pub left: f64,    // and what is left of its strength, 1 to 0
    pub off: Off,     // how a part that broke off comes to lie
    pub tree: Option<GroveTree>, // the branching tree it was; None: a plain one
}

// Of a part that broke off, the lower rim of its lower end, about which it turns: where that lies in the end, and how it gets there. (That of part 0 is the
// rim of the stump, and nothing here counts for it.)
#[derive(Clone, Copy)]
pub struct Off {
    pub at: [f64; 3],
    pub from: [f64; 3], // where it was when it broke off, less `at`,
    pub lean: f64,      // how far the part leant then, radians from upright,
    pub turn: f64,      // and how far it still had to turn, seen from above, until it lies along (ux, uy): radians from east to south
}

impl Off {
    pub fn none() -> Off {
        Off { at: [0.0; 3], from: [0.0; 3], lean: 0.0, turn: 0.0 }
    }
}

// A log as a straight line, in numbers that are quick to ask: where h is 0 on the middle of its trunk, or on the line on which the rest of its lengths are.
#[derive(Clone, Copy)]
pub struct Lie {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub ux: f64, // the way it points, seen from above
    pub uy: f64,
    pub out: f64, // game units in plan for each along it
    pub up: f64,  // and upwards
}

impl Lie {
    pub fn point(&self, h: f64) -> [f64; 3] {
        [self.x + self.ux * h * self.out, self.y + self.uy * h * self.out, self.z + h * self.up]
    }
}

impl Log {
    // How far it leans now, radians from upright: slowly at first, and a little jump when it is down.
    pub fn lean(&self) -> f64 {
        if self.age >= self.takes {
            let t = (self.age - self.takes) / SETTLES;
            if t >= 1.0 {
                return self.rest;
            }
            return self.rest - JUMPS * (1.0 - t) * (1.0 - t) * (sin((t * 9.42) as f32).abs() as f64);
        }
        if self.part > 0 {
            let s = self.age / self.takes; // (it was on its way when it broke off)
            return self.off.lean + (self.rest - self.off.lean) * s * (0.4 + 0.6 * s);
        }
        let s = (self.age / timber::falls_in(self.high)).max(0.0);
        (LEVEL * s * s * s.sqrt()).min(self.rest)
    }

    pub fn lies(&self) -> bool {
        self.age >= self.takes
    }

    // Whether it has stopped stirring as well: from now on it is drawn the same in every frame.
    pub fn still(&self) -> bool {
        self.age >= self.takes + SETTLES
    }

    // The lower rim of its lower end, once it lies: what it turns about.
    pub fn rim(&self) -> [f64; 3] {
        if self.part == 0 {
            [self.x + self.ux * self.r, self.y + self.uy * self.r, self.z + self.cut]
        } else {
            self.off.at
        }
    }

    // The line it is on with that rim at `rim`, pointing the way `way` and leaning so far.
    pub fn line(&self, rim: [f64; 3], way: (f64, f64), lean: f64) -> Lie {
        let (s, c) = (sin(lean as f32) as f64, cos(lean as f32) as f64);
        let low = self.low();
        let r = self.thick(low);
        let back = low * s + r * c;
        Lie { x: rim[0] - way.0 * back, y: rim[1] - way.1 * back, z: rim[2] - low * c + r * s, ux: way.0, uy: way.1, out: s, up: c }
    }

    // How it is now: where that rim is, which way it points seen from above, and how far it leans,
    pub fn stance(&self) -> ([f64; 3], (f64, f64), f64) {
        let rim = self.rim();
        if self.part == 0 || self.age >= self.takes {
            return (rim, (self.ux, self.uy), self.lean());
        }
        let s = self.age / self.takes;
        let (left, high) = (1.0 - s, 1.0 - s * s);
        let turn = (-self.off.turn * left) as f32;
        let (sn, cs) = (sin(turn) as f64, cos(turn) as f64);
        let way = (self.ux * cs - self.uy * sn, self.ux * sn + self.uy * cs);
        let from = self.off.from;
        ([rim[0] + from[0] * left, rim[1] + from[1] * left, rim[2] + from[2] * high], way, self.lean())
    }

    // the line that makes,
    pub fn now(&self) -> Lie {
        let (rim, way, lean) = self.stance();
        self.line(rim, way, lean)
    }

    // and where it lies in the end.
    pub fn in_the_end(&self) -> Lie {
        self.line(self.rim(), (self.ux, self.uy), self.rest)
    }

    // The middle of the trunk at `h`. (At -cut, where the tree's foot has gone in the picture.)
    pub fn point(&self, h: f64) -> [f64; 3] {
        self.now().point(h)
    }

    // The trunk's radius at `h`.
    pub fn thick(&self, h: f64) -> f64 {
        self.r * (1.0 - TAPER * (h / self.high).max(0.0).min(1.0))
    }

    // Which length `h` is in.
    pub fn length_at(&self, h: f64) -> u8 {
        ((h / self.high * self.n as f64).max(0.0) as u8).min(self.n - 1)
    }

    // From where to where length `k` is.
    pub fn ends(&self, k: u8) -> (f64, f64) {
        let one = self.high / self.n as f64;
        (one * k as f64, one * (k as f64 + 1.0))
    }

    // Where this part begins,
    pub fn low(&self) -> f64 {
        self.ends(self.first).0
    }

    // where it ends,
    pub fn top(&self) -> f64 {
        self.ends(self.end - 1).1
    }

    // and its middle.
    pub fn middle(&self) -> f64 {
        (self.low() + self.top()) * 0.5
    }

    pub fn has(&self, k: u8) -> bool {
        k >= self.first && k < self.end && self.gone & (1 << k) == 0
    }

    // Is it all that there was of the tree when it was cut?
    pub fn whole(&self) -> bool {
        self.first == 0 && self.end == self.n
    }

    // Where (x, y) is beside it as it leans now, seen from above: how far along it, and how far from its middle line. None: before its butt or beyond its top.
    pub fn beside(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let lie = self.now();
        let (from, to) = (self.low() * lie.out, self.top() * lie.out);
        let (dx, dy) = (x - lie.x, y - lie.y);
        let t = dx * lie.ux + dy * lie.uy;
        if to - from < 1.0 || t < from || t > to {
            return None;
        }
        Some((t / lie.out, (dy * lie.ux - dx * lie.uy).abs()))
    }

    // The line on the ground, from (x, y) to (x, y), that all of it is over however far it leans, but for the trunk's thickness.
    pub(crate) fn span(&self) -> [f64; 4] {
        let long = self.top() - self.low() + 2.0 * self.r;
        if self.part == 0 {
            return [self.x, self.y, self.x + self.ux * long, self.y + self.uy * long];
        }
        let (a, back) = (self.off.at, 2.0 * self.r);
        [a[0] - self.ux * back, a[1] - self.uy * back, a[0] + self.ux * long, a[1] + self.uy * long]
    }

    // What it leant on has gone: it falls on from where it is, until it leans `rest`.
    pub fn falls_on(&mut self, rest: f64) {
        if self.part > 0 {
            let lean = self.lean();
            self.takes = timber::turns_in(rest - lean, self.top() - self.low());
            self.off.from = [0.0; 3];
            self.off.lean = lean;
            self.off.turn = 0.0;
            self.age = 0.0;
        } else {
            self.age = self.takes.min(self.age);
            self.takes = self.gets_to(rest);
        }
        self.rest = rest;
        self.told = FALLS;
    }

    // The same as it is when it has come down and stirs no more (one that is read back: keep.rs).
    pub(crate) fn landed(mut self) -> Log {
        self.takes = if self.part == 0 { self.gets_to(self.rest) } else { 0.0 };
        self.age = self.takes + SETTLES;
        self.told = LANDED;
        self
    }

    // Seconds until it leans so far (lean() the other way round).
    fn gets_to(&self, rest: f64) -> f64 {
        timber::falls_in(self.high) * (exp2(0.4 * log2((rest / LEVEL) as f32)) as f64)
    }

    // Nothing of its trunk is left: only the stump, if it is the part on it.
    pub fn is_stump(&self) -> bool {
        (self.first..self.end).all(|k| !self.has(k))
    }
}

pub struct Logs {
    pub list: Vec<Log>,
    pub stamp: u64, // another whenever one is felled, has settled, loses a length or goes: for who keeps something made of them
    pub(crate) squares: Squares, // which of them are about a place (logwalk.rs): made again by `touch`
}

impl Logs {
    pub fn none() -> Logs {
        Logs { list: Vec::new(), stamp: 0, squares: Squares::none() }
    }

    pub fn any(&self) -> bool {
        self.list.len() > 0
    }

    pub fn touch(&mut self) {
        self.stamp = self.stamp.wrapping_add(1);
        self.sort();
    }

    pub fn clear(&mut self) {
        self.list.clear();
        self.touch();
    }

    // `dt` seconds go by.
    pub fn step(&mut self, dt: f64) {
        let mut still = false;
        for l in self.list.iter_mut() {
            let end = l.takes + SETTLES;
            if l.age < end {
                l.age = (l.age + dt).min(end);
                still = still || l.age >= end;
            }
        }
        if still {
            self.touch();
        }
    }

    // Puts one more there; if there are too many trees, the farthest from (x, y) goes with all its parts. (The numbers of the others change.)
    pub fn add(&mut self, l: Log, x: f64, y: f64) {
        self.list.push(l);
        while self.list.iter().filter(|l| l.part == 0).count() > timber::MOST {
            let mut far = -1.0;
            let mut at = 0;
            for i in 0..self.list.len() {
                let (dx, dy) = (self.list[i].x - x, self.list[i].y - y);
                if dx * dx + dy * dy > far {
                    far = dx * dx + dy * dy;
                    at = i;
                }
            }
            let (tx, ty) = (self.list[at].x, self.list[at].y);
            self.list.retain(|l| l.x != tx || l.y != ty);
        }
        self.touch();
    }
}

// A tree that stands and has been struck: where the notch in it is.
#[derive(Clone, Copy)]
pub struct Notch {
    pub x: f64, // the tree's foot
    pub y: f64,
    pub ux: f64, // the way of the blows: the notch is on the side they came from
    pub uy: f64,
    pub up: f64,   // how far above the ground it is
    pub r: f64,    // the trunk's radius
    pub left: f64, // of the tree's strength, 1 to 0
}

impl World {
    // The tree whose obstacle `o` is, is cut through `up` above the ground and falls the way (ux, uy). `near`: where the player is. False: it is no
    // tree, or the world takes no more changes (break_things), and it stands.
    pub fn fell_tree(&mut self, o: &Obstacle, way: (f64, f64), up: f64, near: (f64, f64)) -> bool {
        if o.kind != KIND_TRUNK {
            return false;
        }
        let tree = self.grown_at(o.x, o.y);
        let z = self.footing(o.x, o.y);
        let cut = up.max(timber::STUMP.0).min(timber::STUMP.1);
        let high = (o.crown_top.max(o.top) - z - cut).max(40.0);
        let one: Vec<(f64, f64, u8)> = [(o.x, o.y, o.kind)].to_vec();
        if !self.break_things(&one) {
            return false;
        }
        let n = timber::lengths(high);
        let crown = (o.crown_z0 - z - cut).max(0.0).min(high);
        let mut l = Log { x: o.x, y: o.y, part: 0, z: z, ux: way.0, uy: way.1, r: o.hu, cut: cut, high: high, crown: crown, crown_r: o.crown_r, rest: LEVEL, takes: 0.0, age: 0.0, told: FALLS, n: n, first: 0, end: n, gone: 0, snaps: 0, at: 0, left: 1.0, off: Off::none(), tree: tree };
        l.rest = self.stops_at(&l);
        l.takes = l.gets_to(l.rest);
        self.logs.add(l, near.0, near.1);
        true
    }

    // How far it can lean until its lower side meets something.
    pub fn stops_at(&self, l: &Log) -> f64 {
        self.strikes(l).0
    }

    // The same, and how far along it that is.
    pub fn strikes(&self, l: &Log) -> (f64, f64) {
        let rim = l.rim();
        let low = l.low();
        let held = (l.crown_r * HELD_UP).min(HELD_MOST);
        // (only as far as there is still a trunk)
        let mut end = low;
        for k in 0..l.n {
            if l.has(k) {
                end = l.ends(k).1;
            }
        }
        let reach = if l.part == 0 { end.min(l.high * 0.96) } else { end } - low; // (the thin top of a whole tree gives way)
        let mut near: Vec<Obstacle> = Vec::new();
        let mut rest = if l.part == 0 { STEEPEST } else { HANGS };
        let mut at = end;
        let mut d = APART;
        while d < reach {
            let (x, y) = (rim[0] + l.ux * d, rim[1] + l.uy * d);
            let mut top = skydive::floor(self, x, y, 1.0e9, &mut near).0;
            for o in near.iter() {
                let (mut px, mut py) = (x, y);
                if (o.kind == KIND_ROCK || o.kind == KIND_CAR) && o.push_out(&mut px, &mut py, 0.5) {
                    top = top.max(o.top);
                }
            }
            let up = top - rim[2] + if low + d > l.crown { held } else { 0.0 };
            if d * d + up * up < reach * reach {
                // (its lower side rises towards the top, as it gets thinner)
                let lean = atan2(d as f32, up as f32) as f64 + l.r * TAPER / l.high;
                if lean < rest {
                    rest = lean;
                    at = low + (d * d + up * up).sqrt();
                }
            }
            d += APART;
        }
        (rest.max(0.05), at)
    }

    // `dt` seconds go by for the felled trees. What has come down breaks where it is to.
    pub fn logs_step(&mut self, dt: f64) {
        if !self.logs.any() {
            return;
        }
        self.logs.step(dt);
        for i in 0..self.logs.list.len() {
            let l = self.logs.list[i];
            if l.snaps > 0 && l.lies() {
                self.break_log(i, l.snaps);
            }
        }
    }

    // Log number `i`, which lies, breaks before its length `k`: what is beyond is a part of its own from now on, the last of the list, and on its way
    // down from there. False: it stays whole.
    pub fn break_log(&mut self, i: usize, k: u8) -> bool {
        self.logs.list[i].snaps = 0;
        let l = self.logs.list[i];
        let parts = self.logs.list.iter().filter(|q| q.x == l.x && q.y == l.y).count();
        if k <= l.first || k >= l.end || parts >= timber::PARTS {
            return false;
        }
        let mut b = l;
        b.part = parts as u8;
        b.first = k;
        self.logs.list[i].end = k;
        // (it turns about the lower side of the trunk where it broke)
        let lie = l.in_the_end();
        let (p, r) = (lie.point(b.low()), l.thick(b.low()));
        b.off = Off { at: [p[0] + l.ux * lie.up * r, p[1] + l.uy * lie.up * r, p[2] - lie.out * r], from: [0.0; 3], lean: l.rest, turn: 0.0 };
        b.rest = self.stops_at(&b);
        b.takes = timber::turns_in(b.rest - l.rest, b.top() - b.low());
        b.age = 0.0;
        b.told = HEARD;
        b.at = k;
        b.left = 1.0;
        self.logs.list.push(b);
        self.logs.touch();
        true
    }

    // The nearest tree to (x, y) within `far` that can be felled.
    pub fn tree_near(&self, x: f64, y: f64, far: f64) -> Option<Obstacle> {
        let mut near: Vec<Obstacle> = Vec::new();
        self.obstacles_near(x, y, far, &mut near);
        let mut best = far * far;
        let mut found = None;
        for o in near.iter() {
            let d = (o.x - x) * (o.x - x) + (o.y - y) * (o.y - y);
            if o.kind == KIND_TRUNK && d < best {
                best = d;
                found = Some(*o);
            }
        }
        found
    }

    // The first tree met from `eye` the way `dir`, at most `far` away. (One some way off is thinner than one can aim: each counts as a little thicker.)
    pub fn tree_met(&self, eye: [f64; 3], dir: [f64; 3], far: f64) -> Option<Obstacle> {
        let mut near: Vec<Obstacle> = Vec::new();
        self.obstacles_near(eye[0] + dir[0] * far * 0.5, eye[1] + dir[1] * far * 0.5, far * 0.5, &mut near);
        let mut best = 1.0;
        let mut met = None;
        for o in near.iter() {
            if o.kind != KIND_TRUNK {
                continue;
            }
            let mut wide = *o;
            wide.hu = o.hu + 12.0;
            wide.top = o.top.max(o.crown_top);
            let t = collide::sight_enter(&wide, eye, [dir[0] * far, dir[1] * far, dir[2] * far], false);
            if t < best {
                best = t;
                met = Some(*o);
            }
        }
        met
    }
}

impl Game {
    // The console's word `fell`: the tree one looks at (from `eye` the way `dir`), or the nearest to X Y; it falls away from the eye, or to the compass
    // bearing after `turn`. For pictures: `notch P` only takes P hundredths of its strength (in survival); with `less K ...` it lies at once, without its
    // lengths K (from 0), and with `breaks K ...` it lies at once and is broken before them; with `snaps K` it breaks before K when it comes down (0: not
    // at all).
    pub fn fell_word(&mut self, arg: &str, eye: [f64; 3], dir: [f64; 3]) -> String {
        let usage = "fell, fell X Y, fell X Y turn DEGREES (notch PERCENT, less LENGTH ..., breaks LENGTH ..., snaps LENGTH)".to_string();
        let mut at: Vec<f64> = Vec::new();
        let mut turn: Vec<f64> = Vec::new();
        let mut notch: Vec<f64> = Vec::new();
        let mut less: Vec<f64> = Vec::new();
        let mut breaks: Vec<f64> = Vec::new();
        let mut snaps: Vec<f64> = Vec::new();
        let mut lies = false;
        let mut group = 0;
        for w in arg.split_whitespace() {
            match w {
                "turn" => group = 1,
                "notch" => group = 2,
                "less" => {
                    group = 3;
                    lies = true;
                }
                "breaks" => {
                    group = 4;
                    lies = true;
                }
                "snaps" => group = 5,
                _ => {
                    let v = match w.parse::<f64>() {
                        Ok(v) => v,
                        Err(_) => return usage,
                    };
                    match group {
                        0 => at.push(v),
                        1 => turn.push(v),
                        2 => notch.push(v),
                        3 => less.push(v),
                        4 => breaks.push(v),
                        _ => snaps.push(v),
                    }
                }
            }
        }
        if at.len() == 1 || at.len() > 2 || turn.len() > 1 || notch.len() > 1 || snaps.len() > 1 {
            return usage;
        }
        let tree = if at.len() == 2 { self.world.tree_near(at[0], at[1], 400.0) } else { self.world.tree_met(eye, dir, 3000.0) };
        let o = match tree {
            Some(o) => o,
            None => return "no tree there".to_string(),
        };
        let way = if turn.len() == 1 {
            let a = (turn[0] * 0.017453292519943295) as f32;
            (sin(a) as f64, -(cos(a) as f64))
        } else {
            let (dx, dy) = (o.x - eye[0], o.y - eye[1]);
            let far = (dx * dx + dy * dy).sqrt().max(1.0e-6);
            (dx / far, dy / far)
        };
        if notch.len() == 1 {
            return match self.survival.as_mut() {
                Some(s) => {
                    s.notch(&o, way, 20.0, 1.0 - (notch[0] * 0.01).max(0.0).min(0.99));
                    "it has a notch".to_string()
                }
                None => "only in survival".to_string(),
            };
        }
        if !self.world.fell_tree(&o, way, 20.0, (eye[0], eye[1])) {
            return "this world takes no more changes".to_string();
        }
        let last = self.world.logs.list.len() - 1;
        let l = &mut self.world.logs.list[last];
        let is_length = |k: f64| k >= 0.0 && k < l.n as f64;
        if snaps.len() == 1 && is_length(snaps[0]) {
            l.snaps = snaps[0] as u8;
        }
        if lies {
            for k in less.iter().filter(|k| is_length(**k)) {
                l.gone |= 1 << (*k as u16);
            }
            breaks.retain(|k| is_length(*k));
            l.snaps = 0;
            l.age = l.takes + SETTLES;
            l.told = LANDED;
            for k in breaks {
                let i = self.world.logs.list.len() - 1;
                if self.world.break_log(i, k as u8) {
                    let l = &mut self.world.logs.list[i + 1];
                    l.snaps = 0;
                    l.age = l.takes + SETTLES;
                    l.told = LANDED;
                }
            }
            self.world.logs.touch();
        }
        format!("a tree of {} m falls", ((o.crown_top.max(o.top) - o.z0) * 0.03).round() as i64)
    }
}
