// logs - the trees that have been felled (docs/design/destruction.md, "Trees"): on their way down, and what stays of them, a stump and a log with its
// crown. This file is where they are. A tree turns over the rim of its stump, on the side it falls to, until something stops it: the ground, a
// roof, a rock, a car, what the player built. There it may break ("Trees that break"): then each part is a log of its own. What it does to whom it falls
// on, and how it is chopped up, is survive_timber.rs; the numbers are survival::timber. With none felled every question is answered at once and nothing
// in the world is other than it was. Whether and where one breaks is settled when it is known where it will lie, and all chance in it is drawn from
// the place of its tree: it is the same for everybody and in every replay.
//
// A place along a log is `h`, its distance from the cut in game units: 0 at the stump, `high` at the top. A part that broke off counts from the cut too.

use fang::math::{atan2, cos, exp2, log2, sin};
use survival::breaking;
use survival::timber;
use worldgen::edits;
use worldgen::hash::mixed;

use crate::carbox::is_lamp;
use crate::collide;
use crate::floors;
use crate::grove::GroveTree;
use crate::housewalk::{to_local, STEP_UP};
use crate::logfly::Flight;
use crate::logwalk::Squares;
use crate::obstacle::{Obstacle, KIND_CAR, KIND_ROCK, KIND_TRUNK};
use crate::world::World;

const LEVEL: f64 = 1.6; // about how far a tree leans that lies on level ground, radians from upright
const STEEPEST: f64 = 2.2; // and at most, down a slope,
const HANGS: f64 = 2.8; // or a part that hangs from where it broke
const SETTLES: f64 = 0.6; // seconds it still stirs after it has come down
const JUMPS: f64 = 0.03; // and how far, radians
const BROKEN_JUMPS: f64 = 0.06; // one that something has broken off farther
const TAPER: f64 = 0.85; // of its radius a trunk loses on the way to its top
// Log::told.
pub const FALLS: u8 = 0; // it has been cut through (or falls on), and nobody has heard of it yet
pub const HEARD: u8 = 1; // it is on its way down
pub const LANDED: u8 = 2; // it has come down, and what lay under it has been hit
pub const SNAPS: u8 = 3; // it has just broken off, and nobody has heard the crack yet
pub const THROUGH: u8 = 4; // it falls on through what it has broken of a house: what it did there is done

pub const POST_R: f64 = 2.8; // the radius of a street lamp's post
const APART: f64 = 12.0; // game units between the places where what stops it is looked for
const HELD_UP: f64 = 0.12; // of the crown's radius its boughs hold the trunk off the ground, at most
const BLACK_STUMPS: usize = 300; // of burnt-out trees so many stumps are kept at most
const HELD_MOST: f64 = 14.0; // so far
const LOOK: f64 = 6.0; // game units between the places where the last one it rests on is looked for
const NO_TURN: f64 = 0.02; // radians: less than this is not seen to turn,
const CLEARLY: f64 = 0.05; // and something stands in a way that lets it lean this much less than straight on
const EASES: f64 = 0.1; // the part that stays goes this much farther while it settles; more than that it falls
const TOUCHES: f64 = 16.0; // the top of a part that stays leaning is this near the ground
const DRAWS: i32 = 7919; // the salts of the draws are from here on
const WHETHER: i32 = 0; // what is drawn: whether it breaks,
const WHERE: i32 = 1; // and where along itself,
const SLIDE: i32 = 2; // how far the farther part slides,
const YAW: i32 = 3; // and turns,
const SIDE_OF: i32 = 4; // to which side,
const STAYS: i32 = 5; // whether one that hangs stays,
const BEYOND: i32 = 6; // how far on one that comes off falls,
const ASKEW: i32 = 7; // and how far round
const DEGREE: f64 = 0.017453292519943295;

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
    pub burnt: bool, // it has burnt: black, without a crown, and it does not burn again
    pub post: i8,     // 0: a tree. Else a street lamp's post, its arm to the left (-1) or right (1) of the way it fell
    pub flight: Option<Flight>, // something fast has struck it, and it flies (logfly.rs)
}

// Of a part that broke off, the lower rim of its lower end, about which it turns: where that lies in the end, and how it gets there. (That of part 0 is the
// rim of the stump, and only `eases` counts for it.)
#[derive(Clone, Copy)]
pub struct Off {
    pub at: [f64; 3],
    pub from: [f64; 3], // where it was when it broke off, less `at`,
    pub lean: f64,      // how far the part leant then, radians from upright,
    pub turn: f64,      // and how far it still had to turn, seen from above, until it lies along (ux, uy): radians from east to south
    pub hop: f64,       // how high it hops on the way there, when it cracked where it lay; 0: it does not
    pub eases: f64,     // while it settles (of any part, the one on the stump too): the lean it leaves for `rest`; 0: it is there
    pub long: f64,      // the length it came down with, if it broke as it landed; 0: what it has
}

impl Off {
    pub fn none() -> Off {
        Off { at: [0.0; 3], from: [0.0; 3], lean: 0.0, turn: 0.0, hop: 0.0, eases: 0.0, long: 0.0 }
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
    // How far it leans now, radians from upright: slowly at first, and a little jump when it is down. (One that hops does that instead.)
    pub fn lean(&self) -> f64 {
        if self.age >= self.takes {
            let t = (self.age - self.takes) / SETTLES;
            if t >= 1.0 {
                return self.rest;
            }
            let from = if self.off.eases > 0.0 { self.rest + (self.off.eases - self.rest) * (1.0 - t) * (1.0 - t) } else { self.rest };
            let jumps = if self.off.hop > 0.0 { 0.0 } else if self.off.eases > 0.0 { BROKEN_JUMPS } else { JUMPS };
            return from - jumps * (1.0 - t) * (1.0 - t) * (sin((t * 9.42) as f32).abs() as f64);
        }
        if self.part > 0 {
            let s = self.age / self.takes; // (it was on its way when it broke off)
            return self.off.lean + (self.rest - self.off.lean) * s * (0.4 + 0.6 * s);
        }
        let s = (self.age / timber::falls_in(self.high)).max(0.0);
        (LEVEL * s * s * s.sqrt()).min(self.rest)
    }

    pub fn lies(&self) -> bool {
        self.flight.is_none() && self.age >= self.takes
    }

    // Whether it has stopped stirring as well: from now on it is drawn the same in every frame.
    pub fn still(&self) -> bool {
        self.flight.is_none() && self.age >= self.takes + SETTLES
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

    // The lean at which its lower side comes to lie on `top`, so far (`d`, in plan) from that rim.
    pub(crate) fn lean_onto(&self, d: f64, top: f64) -> f64 {
        atan2(d as f32, (top - self.rim()[2]) as f32) as f64 + self.r * TAPER / self.high
    }

    // What it is made of (survival::breaking).
    pub fn stuff(&self) -> u8 {
        if self.post != 0 { breaking::LAMP } else { breaking::TREE }
    }

    // How it is now: where that rim is, which way it points seen from above, and how far it leans,
    pub fn stance(&self) -> ([f64; 3], (f64, f64), f64) {
        if let Some(f) = &self.flight {
            return self.stance_of(f);
        }
        let rim = self.rim();
        let from = self.off.from;
        // (one that is in its place at once, cracked where it lay, is seen to get there while it settles: it hops, slides and turns)
        if self.part > 0 && self.takes <= 0.0 && self.age < SETTLES {
            let s = self.age / SETTLES;
            let left = (1.0 - s) * (1.0 - s);
            let up = from[2] * (1.0 - s * s) + self.off.hop * (sin((s * 3.141592653589793) as f32) as f64);
            return ([rim[0] + from[0] * left, rim[1] + from[1] * left, rim[2] + up], turned((self.ux, self.uy), -self.off.turn * left), self.lean());
        }
        if self.part == 0 || self.age >= self.takes {
            return (rim, (self.ux, self.uy), self.lean());
        }
        let s = self.age / self.takes;
        let (left, high) = (1.0 - s, 1.0 - s * s);
        let way = turned((self.ux, self.uy), -self.off.turn * left);
        ([rim[0] + from[0] * left, rim[1] + from[1] * left, rim[2] + from[2] * high], way, self.lean())
    }

    // the line that makes,
    pub fn now(&self) -> Lie {
        if let Some(f) = &self.flight {
            return self.line_of(f);
        }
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

    // What it weighs, against a common car.
    pub fn mass(&self) -> f64 {
        timber::mass(self.r, self.high)
    }

    // The edits' word for what stood there.
    pub fn removal(&self) -> u8 {
        if self.post != 0 { edits::LAMP } else { edits::TREE }
    }

    // The trunk's radius at `h`.
    pub fn thick(&self, h: f64) -> f64 {
        if self.post != 0 {
            return self.r;
        }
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

    // Where one that has come down is, for what hits and what is asked of it: of one that broke and is still seen to get to its place, that place.
    pub fn as_it_lies(&self) -> Log {
        let mut l = *self;
        if l.off.eases > 0.0 && l.lies() {
            l.age = l.takes + SETTLES;
        }
        l
    }

    // The same once it stirs no more.
    pub(crate) fn at_rest(&self) -> Log {
        let mut l = *self;
        l.age = l.takes + SETTLES;
        l
    }

    // What it leant on has gone: it falls on from where it is, until it leans `rest`.
    pub fn falls_on(&mut self, rest: f64) {
        self.off.long = 0.0;
        if self.part > 0 {
            let lean = self.lean();
            self.takes = timber::turns_in(rest - lean, self.top() - self.low());
            self.off.from = [0.0; 3];
            self.off.lean = lean;
            self.off.turn = 0.0;
            self.off.hop = 0.0;
            self.age = 0.0;
        } else {
            self.off.lean = self.lean(); // (how far it turns from here is what it strikes with)
            self.age = self.takes.min(self.age);
            self.takes = self.gets_to(rest);
        }
        self.off.eases = 0.0;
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

// A way seen from above, turned by so many radians from east to south.
fn turned(way: (f64, f64), by: f64) -> (f64, f64) {
    let (sn, cs) = (sin(by as f32) as f64, cos(by as f32) as f64);
    (way.0 * cs - way.1 * sn, way.0 * sn + way.1 * cs)
}

fn between(range: (f64, f64), share: f64) -> f64 {
    range.0 + (range.1 - range.0) * share
}

// How far the boughs hold the trunk of `l` off what is under it at `h`: in the crown. The lower end of a part that broke off lies where it lies,
// boughs or not, so there they hold it less the nearer to that end.
pub(crate) fn held_at(l: &Log, h: f64) -> f64 {
    if h <= l.crown {
        return 0.0;
    }
    let held = (l.crown_r * HELD_UP).min(HELD_MOST);
    if l.part == 0 { held } else { held * ((h - l.low()) / (l.top() - l.low())).max(0.0).min(1.0) }
}

// How far along it there is still a trunk.
fn trunk_end(l: &Log) -> f64 {
    let mut end = l.low();
    for k in 0..l.n {
        if l.has(k) {
            end = l.ends(k).1;
        }
    }
    end
}

// A draw from 0 to 1 for part `part` of the tree of `l`, which leant `rest`.
fn draw(l: &Log, part: u8, rest: f64, what: i32) -> f64 {
    mixed(l.x, l.y, DRAWS + (rest * 4096.0) as i32 * 32 + part as i32 * 8 + what)
}

// Did it turn or come down far enough on its way to break? It leant `lean`, its middle was at `middle`.
pub(crate) fn went_far(lean: f64, middle: [f64; 3], l: &Log) -> bool {
    (l.rest - lean).abs() >= timber::TURNED || middle[2] - l.in_the_end().point(l.middle())[2] >= timber::FELL
}

// The part that stays when its end has broken off comes down to `rest`, if that is farther than it was.
fn goes_on(a: &mut Log, rest: f64) {
    let was = a.rest;
    a.off.hop = 0.0;
    a.off.eases = was;
    if rest > was + EASES {
        a.off.eases = 0.0;
        a.rest = rest;
        if a.part == 0 {
            a.takes = a.gets_to(rest);
        } else {
            a.takes = timber::turns_in(rest - was, a.top() - a.low());
            a.off.from = [0.0; 3];
            a.off.lean = was;
            a.off.turn = 0.0;
            a.age = 0.0;
        }
    } else if rest > was {
        a.rest = rest; // (a little: it is there while it settles)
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
            if l.flight.is_none() && l.age < end {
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
        // (black stumps are counted by themselves: they never crowd out a tree that lies)
        self.bound(x, y, false, timber::MOST);
        self.bound(x, y, true, BLACK_STUMPS);
        self.touch();
    }

    // No more trees than `most`, of the black stumps or of all the others: the farthest from (x, y) goes first.
    fn bound(&mut self, x: f64, y: f64, black: bool, most: usize) {
        let of = |l: &Log| (l.burnt && l.is_stump()) == black;
        while self.list.iter().filter(|l| l.part == 0 && of(l)).count() > most {
            let mut far = -1.0;
            let mut at = 0;
            for i in 0..self.list.len() {
                let (dx, dy) = (self.list[i].x - x, self.list[i].y - y);
                if dx * dx + dy * dy > far && of(&self.list[i]) {
                    far = dx * dx + dy * dy;
                    at = i;
                }
            }
            let (tx, ty) = (self.list[at].x, self.list[at].y);
            self.list.retain(|l| l.x != tx || l.y != ty);
        }
    }

    // Of the black trees only the `lie` nearest to (x, y) keep their trunks: of the others a stump stays.
    fn stumps(&mut self, x: f64, y: f64, lie: usize) {
        let mut far: Vec<(f64, f64, f64)> = Vec::new(); // of those that lie: how far off, squared, and which tree
        for l in self.list.iter() {
            if l.burnt && !l.is_stump() && !far.iter().any(|f| f.1 == l.x && f.2 == l.y) {
                far.push(((l.x - x) * (l.x - x) + (l.y - y) * (l.y - y), l.x, l.y));
            }
        }
        if far.len() <= lie {
            return;
        }
        far.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        for f in far.iter().skip(lie) {
            self.list.retain(|l| l.x != f.1 || l.y != f.2 || l.part == 0);
            for l in self.list.iter_mut().filter(|l| l.x == f.1 && l.y == f.2) {
                for k in l.first..l.end {
                    l.gone |= 1 << k;
                }
                (l.told, l.takes, l.age) = (LANDED, 0.0, 0.0);
            }
        }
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
        let post = is_lamp(o);
        if o.kind != KIND_TRUNK && !post {
            return false;
        }
        let mut l = self.cut_through(o, way, up);
        if post {
            // (its arm hangs over the road, where who fells it mostly is)
            l.r = POST_R;
            l.crown = l.high;
            l.crown_r = 0.0;
            l.post = if (near.0 - o.x) * -way.1 + (near.1 - o.y) * way.0 >= 0.0 { 1 } else { -1 };
        }
        let one: Vec<(f64, f64, u8)> = [(o.x, o.y, o.kind)].to_vec();
        if !self.break_things(&one) {
            return false;
        }
        self.gives_way(&mut l);
        self.logs.add(l, near.0, near.1);
        true
    }

    // The tree of `o` as a log that begins to fall the way `way`, cut through `up` above the ground.
    fn cut_through(&mut self, o: &Obstacle, way: (f64, f64), up: f64) -> Log {
        let tree = self.grown_at(o.x, o.y);
        let z = self.footing(o.x, o.y);
        let cut = up.max(timber::STUMP.0).min(timber::STUMP.1);
        let high = (o.crown_top.max(o.top) - z - cut).max(40.0);
        let n = timber::lengths(high);
        let crown = (o.crown_z0 - z - cut).max(0.0).min(high);
        Log { x: o.x, y: o.y, part: 0, z: z, ux: way.0, uy: way.1, r: o.hu, cut: cut, high: high, crown: crown, crown_r: o.crown_r, rest: LEVEL, takes: 0.0, age: 0.0, told: FALLS, n: n, first: 0, end: n, gone: 0, snaps: 0, at: 0, left: 1.0, off: Off::none(), tree: tree, burnt: false, post: 0, flight: None }
    }

    // Where it will come to lie, and where it will break then.
    fn gives_way(&mut self, l: &mut Log) {
        l.rest = self.stops_at(l);
        l.takes = l.gets_to(l.rest);
        // (and into how many lengths, so that one of them ends where it will break)
        let (snaps, lengths) = if l.post != 0 { (0, l.n) } else { self.breaks_where(l, 1, true) };
        l.snaps = snaps;
        l.n = lengths;
        l.end = lengths;
    }

    // Trees that have burnt out give way together, in one change of the world, each the way given with it. Black logs without a crown come of those nearest
    // to `near`, and stumps of the others (Logs::stumps). Their obstacles are looked for only in the chunks by them: to search all that stands is dear.
    // False: the world takes no more changes, and they stand.
    pub(crate) fn fell_burnt(&mut self, trees: &Vec<(Obstacle, (f64, f64))>, near: (f64, f64), lie: usize) -> bool {
        if trees.len() > self.changes_left() {
            return false;
        }
        let mut logs: Vec<Log> = Vec::new();
        let mut e = self.own_edits();
        for (o, way) in trees.iter() {
            let up = o.top - self.footing(o.x, o.y);
            let mut l = self.cut_through(o, *way, up);
            (l.burnt, l.crown, l.crown_r) = (true, l.high, 0.0);
            logs.push(l);
            crate::world::unplace(&mut e, o.x, o.y);
            e.removals.push(edits::Removal { kind: edits::TREE, x: o.x, y: o.y, r: 1.5, line: 0 });
        }
        let chunk = |v: f64| (v / 1000.0).floor() as i32;
        for i in 0..self.slots.len() {
            let (live, cx, cy) = (self.slots[i].live, self.slots[i].cx, self.slots[i].cy);
            if live && trees.iter().any(|t| (chunk(t.0.x) - cx).abs() <= 1 && (chunk(t.0.y) - cy).abs() <= 1) {
                self.slots[i].obs.retain(|o| o.kind != KIND_TRUNK || !trees.iter().any(|t| (o.x - t.0.x).abs() < 0.01 && (o.y - t.0.y).abs() < 0.01));
            }
        }
        self.change_edits(e);
        // (the farthest are stumps at once, and nothing is asked about how they would fall)
        let far = |l: &Log| (l.x - near.0) * (l.x - near.0) + (l.y - near.1) * (l.y - near.1);
        logs.sort_by(|a, b| far(a).partial_cmp(&far(b)).unwrap_or(std::cmp::Ordering::Equal));
        for (n, mut l) in logs.into_iter().enumerate() {
            if n < lie {
                self.gives_way(&mut l);
            } else {
                for k in 0..l.n {
                    l.gone |= 1 << k;
                }
                l.told = LANDED;
            }
            self.logs.add(l, near.0, near.1);
        }
        self.logs.stumps(near.0, near.1, lie);
        self.logs.touch();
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
        let end = trunk_end(l);
        let reach = if l.part == 0 { end.min(l.high * 0.96) } else { end } - low; // (the thin top of a whole tree gives way)
        let mut near: Vec<Obstacle> = Vec::new();
        let mut rest = if l.part == 0 { STEEPEST } else { HANGS };
        let mut at = end;
        let mut d = APART;
        // a house holds it by the wall it comes to, if it is too short to get over, else by the edge of the roof there (one that its foot is in
        // does not)
        if let Some((d_w, roof)) = self.wall_ahead(rim, (l.ux, l.uy), reach, &mut near) {
            let up = (reach * reach - d_w * d_w).sqrt();
            let over = up >= roof - rim[2];
            let lean = atan2(d_w as f32, (if over { roof - rim[2] } else { up }) as f32) as f64 + if over { l.r * TAPER / l.high } else { 0.0 };
            if lean < rest {
                rest = lean;
                at = low + if over { (d_w * d_w + (roof - rim[2]) * (roof - rim[2])).sqrt() } else { reach };
            }
        }
        while d < reach {
            let top = self.bears(rim[0] + l.ux * d, rim[1] + l.uy * d, 1.0e9, &mut near);
            let up = top - rim[2] + held_at(l, low + d);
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

    // The first house's wall on the way (ux, uy) from `rim`, so far as `reach`: how far it is, just inside it, and how high the roof is there.
    fn wall_ahead(&self, rim: [f64; 3], way: (f64, f64), reach: f64, near: &mut Vec<Obstacle>) -> Option<(f64, f64)> {
        if !self.houses {
            return None;
        }
        let inside = |d: f64, near: &mut Vec<Obstacle>| {
            let (x, y) = (rim[0] + way.0 * d, rim[1] + way.1 * d);
            self.house_box(x, y, near).map(|o| match self.holed(&o, x, y) {
                Some(h) => {
                    let (a, f) = to_local(&h.spec, x, y);
                    self.rests_in(h, a, f)
                }
                None => o.roof_at(x, y),
            })
        };
        if inside(0.0, near).is_some() {
            return None;
        }
        let mut d = APART;
        while d < reach {
            if inside(d, near).is_some() {
                let (mut out, mut into) = (d - APART, d);
                for _n in 0..5 {
                    let mid = (out + into) * 0.5;
                    if inside(mid, near).is_some() { into = mid } else { out = mid }
                }
                return inside(into, near).map(|roof| (into, roof));
            }
            d += APART;
        }
        None
    }

    // The house whose box (x, y) is in.
    fn house_box(&self, x: f64, y: f64, near: &mut Vec<Obstacle>) -> Option<Obstacle> {
        self.obstacles_near(x, y, 1.0, near);
        near.iter().find(|o| {
            let (mut px, mut py) = (x, y);
            o.house && !o.rooftop && o.push_out(&mut px, &mut py, 0.0)
        }).copied()
    }

    // How high what a trunk would lie on is at (x, y), of what is no higher than about `z`: the ground or the water, a floor or a roof, a rock, a car,
    // what was built.
    pub fn bears(&self, x: f64, y: f64, z: f64, near: &mut Vec<Obstacle>) -> f64 {
        let mut top = floors::floor(self, x, y, z, near).0;
        // (a wall of a house of one's own is thinner than the way from one place asked after to the next)
        if let Some(h) = self.blocks.ledge(x, y, z, APART) {
            top = top.max(h);
        }
        for o in near.iter() {
            let (mut px, mut py) = (x, y);
            // (in a hole of a roof it is the walls that hold a trunk: roofs.rs)
            if let Some(h) = self.holed(o, x, y) {
                let (a, f) = to_local(&h.spec, x, y);
                let wall = self.rests_in(h, a, f);
                if wall <= z + STEP_UP {
                    top = top.max(wall);
                }
            }
            if (o.kind == KIND_ROCK || o.kind == KIND_CAR) && o.top <= z + STEP_UP && o.push_out(&mut px, &mut py, 0.5) {
                top = top.max(o.top);
            }
        }
        top
    }

    // How far the lower side of the trunk, lying on the line `lie`, is above what is under it at `h`. (Its boughs hold it off in the crown.)
    fn gap(&self, l: &Log, lie: &Lie, h: f64, near: &mut Vec<Obstacle>) -> f64 {
        let p = lie.point(h);
        p[2] - l.thick(h) - held_at(l, h) - self.bears(p[0], p[1], 1.0e9, near)
    }

    // Are the chunks round (x, y) there, and so all that would hold or stop a trunk there?
    pub fn all_there(&self, x: f64, y: f64) -> bool {
        self.all_about(x, y)
    }

    pub(crate) fn all_about(&self, x: f64, y: f64) -> bool {
        let (cx, cy) = ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
        for dy in -1..2 {
            for dx in -1..2 {
                if !self.has(cx + dx, cy + dy) {
                    return false;
                }
            }
        }
        true
    }

    // Lying where it will, the last place along `l` that it rests on, from the top down, and, if that is an edge with much of it in the air beyond,
    // the chance that it breaks there.
    pub fn rests_on(&self, l: &Log) -> (f64, Option<f64>) {
        let lie = l.in_the_end();
        let end = trunk_end(l);
        let mut near: Vec<Obstacle> = Vec::new();
        let mut h = if l.part == 0 { end.min(l.high * 0.96) } else { end };
        while h > l.low() + APART && self.gap(l, &lie, h, &mut near) > timber::RESTS {
            h -= LOOK;
        }
        if h <= l.low() + APART {
            return (h, None);
        }
        let top = self.gap(l, &lie, l.top(), &mut near);
        (h, timber::at_edge(l.top() - l.low(), l.top() - h, top))
    }

    // Settled once it is known where `l` will lie: the length before which it breaks when it has come down (0: it does not), and into how many
    // lengths the whole tree is chopped. `parts`: what there is of the tree. `free`: it is being cut, and that number may still be chosen.
    pub fn breaks_where(&self, l: &Log, parts: usize, free: bool) -> (u8, u8) {
        let not = (0, l.n);
        let long = l.top() - l.low();
        if parts >= timber::PARTS || long < 2.0 * timber::SHORTEST {
            return not;
        }
        let lie = l.in_the_end();
        let mut near: Vec<Obstacle> = Vec::new();
        let (h, edge) = self.rests_on(l);
        let whether = draw(l, l.part, l.rest, WHETHER);
        let (place, least) = match edge {
            Some(chance) => {
                if whether >= chance {
                    return not;
                }
                (h + timber::PAST, h + timber::PAST_LEAST)
            }
            None => {
                if whether >= timber::cracks(long) {
                    return not;
                }
                (l.low() + long * timber::cracks_at(draw(l, l.part, l.rest, WHERE)), 0.0)
            }
        };
        let (mut snaps, mut lengths) = (0, l.n);
        if free {
            let usual = timber::lengths(l.high) as i32;
            let mut best = 1.0e9;
            for n in (usual - 1).max(2)..((usual + 2).min(8) + 1) {
                if let Some((k, off)) = timber::boundary(l.high, n as u8, 0, n as u8, 0, place, least) {
                    let worse = off + timber::ANOTHER * ((n - usual).abs() as f64);
                    if worse < best {
                        best = worse;
                        snaps = k;
                        lengths = n as u8;
                    }
                }
            }
        } else if let Some((k, off)) = timber::boundary(l.high, l.n, l.first, l.end, l.gone, place, least) {
            if off <= timber::OFF_PLACE {
                snaps = k;
            }
        }
        // (only what is on the ground there cracks on it)
        if snaps == 0 || edge.is_none() && self.gap(l, &lie, l.high / lengths as f64 * snaps as f64, &mut near) > timber::DROP {
            return not;
        }
        (snaps, lengths)
    }

    // `dt` seconds go by for the felled trees. What has come down breaks where it is to.
    pub fn logs_step(&mut self, dt: f64) {
        if !self.logs.any() {
            return;
        }
        self.logs.step(dt);
        self.logs_fly(dt);
        for i in 0..self.logs.list.len() {
            if self.logs.list[i].snaps == 0 || !self.logs.list[i].lies() {
                continue;
            }
            let l = self.logs.list[i];
            // (one that was read back breaks without a sound, once what is about it is there)
            let quiet = l.told == LANDED;
            let mid = l.in_the_end().point(l.middle());
            if quiet && !self.all_about(mid[0], mid[1]) {
                continue;
            }
            if self.break_log(i, l.snaps) && quiet {
                let last = self.logs.list.len() - 1;
                self.lay_down(last);
            }
        }
    }

    // Is the lower end of the part `l`, lying, held: by what is under it, or by the part before it, which still ends there?
    pub fn held_up(&self, l: &Log, near: &mut Vec<Obstacle>) -> bool {
        let rim = l.off.at;
        let before = l.first > 0 && self.logs.list.iter().any(|q| {
            if q.x != l.x || q.y != l.y || q.end != l.first || !q.has(l.first - 1) {
                return false;
            }
            let lie = q.in_the_end();
            let (p, r) = (lie.point(q.top()), q.thick(q.top()));
            let d = [p[0] + q.ux * lie.up * r - rim[0], p[1] + q.uy * lie.up * r - rim[1], p[2] - lie.out * r - rim[2]];
            d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= timber::HOLDS * timber::HOLDS
        });
        // (the world is asked only if that does not hold it)
        before || self.bears(rim[0], rim[1], rim[2], near) >= rim[2] - timber::HOLDS
    }

    // Log number `i` is down, stirs no more and has been heard of.
    pub(crate) fn lay_down(&mut self, i: usize) {
        let l = &mut self.logs.list[i];
        l.age = l.takes + SETTLES;
        l.told = LANDED;
    }

    // Log number `i`, which lies, breaks before its length `k`: what is beyond is a part of its own from now on, the last of the list, and on its way
    // from there. False: it stays whole.
    pub fn break_log(&mut self, i: usize, k: u8) -> bool {
        self.logs.list[i].snaps = 0;
        let l = self.logs.list[i];
        // (one that breaks as it lands has struck with all its length: survive_timber.rs)
        let came = if l.told == LANDED { 0.0 } else if l.off.long > 0.0 { l.off.long } else { l.top() - l.low() };
        let mut parts = 0;
        let mut taken = 0u16;
        for q in self.logs.list.iter() {
            if q.x == l.x && q.y == l.y {
                parts += 1;
                taken |= 1 << (q.part as u16);
            }
        }
        if k <= l.first || k >= l.end || !l.has(k - 1) || !l.has(k) || parts >= timber::PARTS {
            return false;
        }
        // the part that stays: with less of it, it may come down farther
        let mut a = l;
        a.end = k;
        a.off.long = came;
        let rest = self.stops_at(&a);
        goes_on(&mut a, rest);
        // the other turns about the lower side of the trunk where the part that stays will have it
        // (the first number that no part of this tree has: one that was chopped up leaves its own free)
        let mut b = l;
        b.part = 1;
        while taken & (1 << (b.part as u16)) != 0 {
            b.part += 1;
        }
        b.first = k;
        let (lay, lie) = (l.in_the_end(), a.in_the_end());
        let rim = |lie: &Lie| {
            let (p, r) = (lie.point(b.low()), l.thick(b.low()));
            [p[0] + l.ux * lie.up * r, p[1] + l.uy * lie.up * r, p[2] - lie.out * r]
        };
        let (old, new) = (rim(&lay), rim(&lie));
        let middle = lay.point(b.middle());
        b.off = Off::none();
        b.off.at = new;
        b.age = 0.0;
        b.told = SNAPS;
        b.at = k;
        b.left = 1.0;
        if l.at >= k {
            // (what was struck goes with its length)
            b.at = l.at;
            b.left = l.left;
            a.at = a.first;
            a.left = 1.0;
        }
        // (it cracked on the ground if no edge held the trunk)
        let flat = self.rests_on(&l).1.is_none();
        self.moves(&mut b, a.rest, flat);
        // (it is seen to start from where the trunk lay)
        let at = b.off.at;
        b.off.from = [old[0] - at[0], old[1] - at[1], old[2] - at[2]];
        b.off.lean = l.rest;
        if b.takes <= 0.0 {
            b.off.eases = l.rest;
        }
        if went_far(l.rest, middle, &b) {
            b.snaps = self.breaks_where(&b, parts + 1, false).0;
        }
        self.logs.list[i] = a;
        self.logs.list.push(b);
        self.logs.touch();
        true
    }

    // Where the part `b` that has just broken off goes, from where its lower end is: b.off.at, leaning `lean`.
    fn moves(&self, b: &mut Log, lean: f64, flat: bool) {
        let rim = b.off.at;
        let mut near: Vec<Obstacle> = Vec::new();
        let near_on = self.bears(rim[0] + b.ux * 20.0, rim[1] + b.uy * 20.0, 1.0e9, &mut near);
        let far_on = self.bears(rim[0] + b.ux * 40.0, rim[1] + b.uy * 40.0, 1.0e9, &mut near);
        let drops = rim[2] - near_on.max(far_on) >= timber::DROP;
        if !drops && flat {
            let ground = self.footing(rim[0], rim[1]);
            if rim[2] - ground < timber::DROP && self.bears(rim[0], rim[1], rim[2], &mut near) <= ground + 4.0 {
                return self.cracked(b, lean);
            }
        }
        // (it turns on about its lower end, never back up)
        let rest = self.stops_at(b).max(lean);
        let stays = !drops || rest <= timber::TURNS_OVER || rest <= timber::HANGS_ON && draw(b, b.part, lean, STAYS) < timber::STAYS && {
            let lie = b.line(rim, (b.ux, b.uy), rest);
            self.gap(b, &lie, b.top(), &mut near) <= TOUCHES
        };
        if !stays {
            return self.comes_off(b, rim, lean);
        }
        b.rest = rest;
        b.takes = if rest - lean > NO_TURN { timber::turns_in(rest - lean, b.top() - b.low()) } else { 0.0 };
    }

    // It has cracked where it lay on the ground: it hops on a little way, turns askew and lies there. (On uneven ground, or with something in the
    // new way, it only hops.)
    fn cracked(&self, b: &mut Log, lean: f64) {
        let (rim, way) = (b.off.at, (b.ux, b.uy));
        let mut near: Vec<Obstacle> = Vec::new();
        let drawn = draw(b, b.part, lean, SLIDE);
        let slide = between(timber::SLIDES, drawn);
        let side = if draw(b, b.part, lean, SIDE_OF) < 0.5 { -1.0 } else { 1.0 };
        let turn = side * between(timber::YAWS, draw(b, b.part, lean, YAW)) * DEGREE;
        let here = [rim[0], rim[1], self.bears(rim[0], rim[1], rim[2], &mut near)];
        let (x, y) = (rim[0] + way.0 * slide, rim[1] + way.1 * slide);
        let there = [x, y, self.bears(x, y, rim[2], &mut near)];
        b.off.at = here;
        let straight = self.stops_at(b);
        let mut moved = *b;
        moved.off.at = there;
        let on = turned(way, turn);
        moved.ux = on.0;
        moved.uy = on.1;
        moved.off.turn = turn;
        let lies = self.stops_at(&moved);
        let goes = (there[2] - here[2]).abs() <= timber::UNEVEN && lies >= straight - CLEARLY;
        if goes {
            *b = moved;
        }
        b.rest = if goes { lies } else { straight };
        b.off.hop = between(timber::HOPS, drawn);
        b.takes = 0.0;
    }

    // The lower end of `b` is held by nothing: it falls from `rim`, where it leans `lean`, to what is a little way on, turning in the air.
    pub(crate) fn comes_off(&self, b: &mut Log, rim: [f64; 3], lean: f64) {
        let way = (b.ux, b.uy);
        let mut near: Vec<Obstacle> = Vec::new();
        let on = between(timber::FALLS_ON_BY, draw(b, b.part, lean, BEYOND));
        let (mut x, mut y) = (rim[0] + way.0 * on, rim[1] + way.1 * on);
        let mut z = self.bears(x, y, rim[2], &mut near).min(rim[2]);
        // (what comes off over a house stays up on its roof: it does not drop in through a hole)
        if !self.doors.roofs.is_empty() {
            let mut d = on;
            while d < on + b.high && self.house_box(x, y, &mut near).map_or(false, |o| self.holed(&o, x, y).is_some()) {
                d += APART;
                x = rim[0] + way.0 * d;
                y = rim[1] + way.1 * d;
            }
            if self.house_box(x, y, &mut near).is_some() {
                z = self.bears(x, y, 1.0e9, &mut near);
            } else if d > on {
                z = self.bears(x, y, rim[2], &mut near).min(rim[2]);
            }
        }
        b.off = Off::none();
        b.off.at = [x, y, z];
        b.off.from = [rim[0] - x, rim[1] - y, rim[2] - z];
        b.off.lean = lean;
        b.rest = self.stops_at(b);
        let turn = (draw(b, b.part, lean, ASKEW) * 2.0 - 1.0) * timber::ASKEW * DEGREE;
        let mut askew = *b;
        let other = turned(way, turn);
        askew.ux = other.0;
        askew.uy = other.1;
        let lies = self.stops_at(&askew);
        if lies >= b.rest - CLEARLY {
            *b = askew;
            b.rest = lies;
            b.off.turn = turn;
        }
        b.takes = (2.0 * (rim[2] - z).max(0.0) / timber::GRAVITY).sqrt();
        if b.takes <= 0.0 {
            b.off.eases = lean;
        }
        b.age = 0.0;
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
