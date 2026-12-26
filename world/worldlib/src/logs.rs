// logs - the trees that have been felled (docs/design/destruction.md, "Trees"): on their way down, and what stays of them, a stump and a log with its
// crown. This file is where they are. A tree turns over the rim of its stump, on the side it falls to, until something stops it: the ground, a
// roof, a rock, a car, what the player built. What it does to whom it falls on, and how it is chopped up, is survive_timber.rs; the numbers are
// survival::timber. With none felled every question is answered at once and nothing in the world is other than it was.
//
// A place along a log is `h`, its distance from the cut in game units: 0 at the stump, `high` at the top.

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
const STEEPEST: f64 = 2.2; // and at most, down a slope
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

#[derive(Clone, Copy)]
pub struct Log {
    pub x: f64, // the foot the tree had, which says which tree it was (the removal in the edits has the same)
    pub y: f64,
    pub z: f64,  // the ground there
    pub ux: f64, // the way it falls: a unit vector
    pub uy: f64,
    pub r: f64,       // the trunk's radius near the foot
    pub cut: f64,     // how far above the ground it was cut through: the height of its stump
    pub high: f64,    // from there to its top
    pub crown: f64,   // from there to where its crown begins
    pub crown_r: f64, // the crown's radius
    pub rest: f64,    // how far it leans in the end, radians from upright
    pub takes: f64,   // seconds until then
    pub age: f64,     // seconds since it was cut through
    pub told: u8,     // FALLS, HEARD or LANDED: what survive_timber.rs has made of it
    pub n: u8,        // the lengths it can be chopped into, the first at the stump
    pub gone: u16,    // those that have been taken, as bits
    pub at: u8,       // the one that was struck last,
    pub left: f64,    // and what is left of its strength, 1 to 0
    pub tree: Option<GroveTree>, // the branching tree it was; None: a plain one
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

    // The middle of the trunk at `h`. (At -cut, where the tree's foot has gone in the picture.)
    pub fn point(&self, h: f64) -> [f64; 3] {
        let a = self.lean() as f32;
        let (s, c) = (sin(a) as f64, cos(a) as f64);
        let along = self.r + h * s - self.r * c;
        [self.x + self.ux * along, self.y + self.uy * along, self.z + self.cut + h * c + self.r * s]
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

    pub fn has(&self, k: u8) -> bool {
        k < self.n && self.gone & (1 << k) == 0
    }

    // Where (x, y) is beside it as it leans now, seen from above: how far along it, and how far from its middle line. None: before its butt or beyond its top.
    pub fn beside(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let (a, b) = (self.point(0.0), self.point(self.high));
        let long = (b[0] - a[0]) * self.ux + (b[1] - a[1]) * self.uy;
        let (dx, dy) = (x - a[0], y - a[1]);
        let t = dx * self.ux + dy * self.uy;
        if long < 1.0 || t < 0.0 || t > long {
            return None;
        }
        Some((t / long * self.high, (dy * self.ux - dx * self.uy).abs()))
    }

    // What it leant on has gone: it falls on from where it is, until it leans `rest`.
    pub fn falls_on(&mut self, rest: f64) {
        self.age = self.takes.min(self.age);
        self.rest = rest;
        self.takes = self.gets_to(rest);
        self.told = FALLS;
    }

    // The same as it is when it has come down and stirs no more (one that is read back: keep.rs).
    pub(crate) fn landed(mut self) -> Log {
        self.takes = self.gets_to(self.rest);
        self.age = self.takes + SETTLES;
        self.told = LANDED;
        self
    }

    // Seconds until it leans so far (lean() the other way round).
    fn gets_to(&self, rest: f64) -> f64 {
        timber::falls_in(self.high) * (exp2(0.4 * log2((rest / LEVEL) as f32)) as f64)
    }

    // Nothing but the stump is left of it.
    pub fn is_stump(&self) -> bool {
        (0..self.n).all(|k| !self.has(k))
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

    // Puts one more there; if there are too many, the farthest from (x, y) goes.
    pub fn add(&mut self, l: Log, x: f64, y: f64) {
        self.list.push(l);
        while self.list.len() > timber::MOST {
            let mut far = -1.0;
            let mut at = 0;
            for i in 0..self.list.len() {
                let (dx, dy) = (self.list[i].x - x, self.list[i].y - y);
                if dx * dx + dy * dy > far {
                    far = dx * dx + dy * dy;
                    at = i;
                }
            }
            self.list.remove(at);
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
        let mut l = Log { x: o.x, y: o.y, z: z, ux: way.0, uy: way.1, r: o.hu, cut: cut, high: high, crown: (o.crown_z0 - z - cut).max(0.0).min(high), crown_r: o.crown_r, rest: LEVEL, takes: 0.0, age: 0.0, told: FALLS, n: timber::lengths(high), gone: 0, at: 0, left: 1.0, tree: tree };
        l.rest = self.stops_at(&l);
        l.takes = l.gets_to(l.rest);
        self.logs.add(l, near.0, near.1);
        true
    }

    // How far it can lean until its lower side meets something.
    pub fn stops_at(&self, l: &Log) -> f64 {
        let (x0, y0, z0) = (l.x + l.ux * l.r, l.y + l.uy * l.r, l.z + l.cut);
        let held = (l.crown_r * HELD_UP).min(HELD_MOST);
        // (only as far as there is still a trunk)
        let mut end = 0.0;
        for k in 0..l.n {
            if l.has(k) {
                end = l.ends(k).1;
            }
        }
        let reach = end.min(l.high * 0.96);
        let mut near: Vec<Obstacle> = Vec::new();
        let mut rest = STEEPEST;
        let mut d = APART;
        while d < reach {
            let (x, y) = (x0 + l.ux * d, y0 + l.uy * d);
            let mut top = skydive::floor(self, x, y, 1.0e9, &mut near).0;
            for o in near.iter() {
                let (mut px, mut py) = (x, y);
                if (o.kind == KIND_ROCK || o.kind == KIND_CAR) && o.push_out(&mut px, &mut py, 0.5) {
                    top = top.max(o.top);
                }
            }
            let up = top - z0 + if d > l.crown { held } else { 0.0 };
            if d * d + up * up < reach * reach {
                // (its lower side rises towards the top, as it gets thinner)
                rest = rest.min(atan2(d as f32, up as f32) as f64 + l.r * TAPER / l.high);
            }
            d += APART;
        }
        rest.max(0.05)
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
    // bearing after `turn`. For pictures: `notch P` only takes P hundredths of its strength (in survival), and with `less K ...` it lies at once,
    // without its lengths K (from 0).
    pub fn fell_word(&mut self, arg: &str, eye: [f64; 3], dir: [f64; 3]) -> String {
        let usage = "fell, fell X Y, fell X Y turn DEGREES (notch PERCENT, less LENGTH ...)".to_string();
        let mut at: Vec<f64> = Vec::new();
        let mut turn: Vec<f64> = Vec::new();
        let mut notch: Vec<f64> = Vec::new();
        let mut less: Vec<f64> = Vec::new();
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
                _ => {
                    let v = match w.parse::<f64>() {
                        Ok(v) => v,
                        Err(_) => return usage,
                    };
                    match group {
                        0 => at.push(v),
                        1 => turn.push(v),
                        2 => notch.push(v),
                        _ => less.push(v),
                    }
                }
            }
        }
        if at.len() == 1 || at.len() > 2 || turn.len() > 1 || notch.len() > 1 {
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
        if lies {
            let last = self.world.logs.list.len() - 1;
            let l = &mut self.world.logs.list[last];
            l.age = l.takes + SETTLES;
            l.told = LANDED;
            for k in less.iter() {
                if *k >= 0.0 && *k < l.n as f64 {
                    l.gone |= 1 << (*k as u16);
                }
            }
            self.world.logs.touch();
        }
        format!("a tree of {} m falls", ((o.crown_top.max(o.top) - o.z0) * 0.03).round() as i64)
    }
}
