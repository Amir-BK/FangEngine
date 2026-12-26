// logwalk - a felled tree that lies, as something in the way (logs.rs has where it lies): a hump in the ground that one clambers over, slowly, where it is
// low; a wall where it is higher than one climbs and too low to walk under; boxes for cars, boats, aircraft and the falling; and a trunk that stops sight
// and shots. One that is still on its way down is in nobody's way, and the lengths that are gone are gaps for all of it. The logs are asked from here
// only: none of it is among a chunk's obstacles. With none felled every question is answered at once; with many, only those about the place are looked
// at, found by the squares of the ground they are in.
//
// As in logs.rs, `h` is a distance along a log from the cut. Heights and lengths are game units.

use fang::math::{cos, sin};
use survival::timber;

use crate::housewalk::STEP_UP;
use crate::logs::{Log, Logs};
use crate::obstacle::{Obstacle, KIND_LOG};
use crate::world::World;

const BESIDE: f64 = 14.0; // the hump reaches this far beyond the trunk's side
const STUMP_BESIDE: f64 = 14.0;
const BOUGHS: f64 = 0.8; // of the crown's radius, the boughs that slow
const PIECE: f64 = 20.0; // of a log, asked at a time whether it stops a body
const BOX: f64 = 40.0; // the longest of the boxes a log is to vehicles
const THIN: f64 = 2.5; // a car drives through what is thinner than this
const OVERHEAD: f64 = 50.0; // and under what begins this high above the ground
const SIGHT_PIECE: f64 = 80.0; // a line is tried against cylinders this long
const TALL: f64 = 2.0; // how far above CLIMBED a figure's feet may be and still count as on the ground or on a log

const SQUARE: f64 = 512.0; // logs are found by the squares of this side that they are near,
const BINS: usize = 256;
const MARGIN: f64 = 300.0; // within this; who asks about more looks at all of them
const MOST_SQUARES: i32 = 12; // a longer line than these looks at all of them

pub(crate) struct Squares {
    bins: Vec<Vec<u16>>, // which are about the squares that share a number
    count: usize,        // of how many logs they were made
}

impl Squares {
    pub(crate) fn none() -> Squares {
        Squares { bins: Vec::new(), count: 0 }
    }
}

fn square(x: f64) -> i32 {
    (x / SQUARE).floor() as i32
}

fn bin_of(cx: i32, cy: i32) -> usize {
    ((cx.wrapping_mul(73856093) ^ cy.wrapping_mul(19349663)) as u32 as usize) % BINS
}

// A log that lies, as numbers that are quick to ask.
#[derive(Clone, Copy)]
struct Lie {
    x: f64,  // where the trunk's middle line is at the cut, seen from above,
    y: f64,
    z: f64,  // and how high
    ux: f64,
    uy: f64,
    out: f64, // game units in plan for each along it
    up: f64,  // and upwards
}

impl Lie {
    fn of(l: &Log) -> Lie {
        let a = l.rest as f32;
        let (s, c) = (sin(a) as f64, cos(a) as f64);
        let off = l.r - l.r * c;
        Lie { x: l.x + l.ux * off, y: l.y + l.uy * off, z: l.z + l.cut + l.r * s, ux: l.ux, uy: l.uy, out: s, up: c }
    }

    fn point(&self, h: f64) -> [f64; 3] {
        [self.x + self.ux * h * self.out, self.y + self.uy * h * self.out, self.z + h * self.up]
    }

    // Seen from above: how far along the log (x, y) is, in h, and how far to the side of its middle line.
    fn along(&self, x: f64, y: f64) -> (f64, f64) {
        let (dx, dy) = (x - self.x, y - self.y);
        ((dx * self.ux + dy * self.uy) / self.out.max(1.0e-6), (dy * self.ux - dx * self.uy).abs())
    }

    // The place of the stretch h0..h1 that is nearest to (x, y) in plan: its h and how far (x, y) is from it.
    fn nearest(&self, x: f64, y: f64, h0: f64, h1: f64) -> (f64, f64) {
        let h = self.along(x, y).0.max(h0).min(h1);
        let p = self.point(h);
        let (dx, dy) = (x - p[0], y - p[1]);
        (h, (dx * dx + dy * dy).sqrt())
    }
}

// Is all of the log farther than `aside` from (x, y), seen from above? However it leans, its middle line lies between its foot and its whole length
// beyond. (Asked of every log: no trigonometry.)
fn far(l: &Log, x: f64, y: f64, aside: f64) -> bool {
    let (dx, dy) = (x - l.x, y - l.y);
    let t = (dx * l.ux + dy * l.uy).max(0.0).min(l.high + 2.0 * l.r);
    let (ex, ey) = (dx - l.ux * t, dy - l.uy * t);
    ex * ex + ey * ey > aside * aside
}

impl Logs {
    // The squares again, after a change of the list (Logs::touch). A log is about those that the box round its whole length, grown by MARGIN (or as far as its boughs reach), is in:
    // that does not ask how far it has fallen, or what is left of it.
    pub(crate) fn sort(&mut self) {
        self.squares.bins.clear();
        self.squares.count = self.list.len();
        if self.list.len() == 0 {
            return;
        }
        for _n in 0..BINS {
            self.squares.bins.push(Vec::new());
        }
        for i in 0..self.list.len() {
            let l = &self.list[i];
            let long = l.high + 2.0 * l.r;
            let (ex, ey) = (l.x + l.ux * long, l.y + l.uy * long);
            let margin = MARGIN.max(BOUGHS * l.crown_r);
            let (cx0, cx1) = (square(l.x.min(ex) - margin), square(l.x.max(ex) + margin));
            let (cy0, cy1) = (square(l.y.min(ey) - margin), square(l.y.max(ey) + margin));
            for cy in cy0..(cy1 + 1) {
                for cx in cx0..(cx1 + 1) {
                    let bin = &mut self.squares.bins[bin_of(cx, cy)];
                    if bin.last() != Some(&(i as u16)) {
                        bin.push(i as u16);
                    }
                }
            }
        }
    }

    // Are the squares of the list as it is? (A change of its length that was not followed by `touch` must cost time only.)
    fn sorted(&self) -> bool {
        self.squares.bins.len() > 0 && self.squares.count == self.list.len()
    }

    // Those that may be within `aside` of (x, y), by number. None: any of them may.
    fn about(&self, x: f64, y: f64, aside: f64) -> Option<&[u16]> {
        if !self.sorted() || aside > MARGIN {
            return None;
        }
        Some(&self.squares.bins[bin_of(square(x), square(y))])
    }
}

// The number of the k-th of those, and how many they are.
fn nth(some: Option<&[u16]>, k: usize) -> usize {
    some.map_or(k, |s| s[k] as usize)
}

fn many(some: Option<&[u16]>, all: usize) -> usize {
    some.map_or(all, |s| s.len())
}

// The stretches of the log that are there, as h from and to.
fn runs(l: &Log) -> ([(f64, f64); 8], usize) {
    let mut out = [(0.0, 0.0); 8];
    let mut n = 0;
    let mut open = false;
    for k in 0..l.n {
        if !l.has(k) {
            open = false;
            continue;
        }
        let (a, b) = l.ends(k);
        if open {
            out[n - 1].1 = b;
        } else if n < out.len() {
            out[n] = (a, b);
            n += 1;
            open = true;
        }
    }
    (out, n)
}

// What the trunk is at `h`: how high its lower and upper side are (in the world), and the ground under it.
fn section(world: &World, l: &Log, lie: &Lie, h: f64) -> (f64, f64, f64) {
    let p = lie.point(h);
    let t = l.thick(h);
    (p[2] - t, p[2] + t, world.footing(p[0], p[1]))
}

// Is it a wall there: higher than one climbs, and too low to walk under?
fn is_wall(under: f64, top: f64, ground: f64) -> bool {
    under - ground <= timber::DUCKED && top - ground > timber::CLIMBED
}

// The stretches of h0..h1, within from..to, that stop a body whose feet are at z. Somebody who is up on a roof, or on top of the log, is over them, and
// somebody far below is under them.
fn walls(world: &World, l: &Log, lie: &Lie, run: (f64, f64), from: f64, to: f64, z: f64, out: &mut Vec<(f64, f64)>) {
    out.clear();
    let pieces = ((run.1 - run.0) / PIECE).ceil().max(1.0);
    let step = (run.1 - run.0) / pieces;
    let first = ((from - run.0) / step).floor().max(0.0) as usize;
    let last = ((to - run.0) / step).ceil().max(0.0).min(pieces) as usize;
    let mut joined = false;
    for j in first..last {
        let a = run.0 + step * j as f64;
        let (under, top, ground) = section(world, l, lie, a + step * 0.5);
        if !(is_wall(under, top, ground) && under <= z + timber::DUCKED && z <= ground + timber::CLIMBED + TALL && z < top - 1.0) {
            joined = false;
            continue;
        }
        if joined {
            let n = out.len() - 1;
            out[n].1 = a + step;
        } else {
            out.push((a, a + step));
            joined = true;
        }
    }
}

// The hump: from `ground` to `top` where the distance from the middle line is 0, and down to the ground at `wide`.
fn hump(ground: f64, top: f64, apart: f64, wide: f64) -> f64 {
    let s = apart / wide;
    ground + (top - ground).max(0.0) * (1.0 - s * s)
}

impl Logs {
    // The highest of the stumps and logs at (x, y) that somebody whose feet are at z stands on: the hump of one that is clambered over, the top of one that
    // one has come down onto. None: nothing of them is above the ground and the water there.
    pub fn surface(&self, world: &World, x: f64, y: f64, z: f64) -> Option<f64> {
        let mut best = -1.0e18f64;
        let mut ground = 0.0;
        let mut known = false;
        let some = self.about(x, y, MARGIN);
        for k in 0..many(some, self.list.len()) {
            let l = &self.list[nth(some, k)];
            if !l.lies() || far(l, x, y, l.r + BESIDE.max(STUMP_BESIDE)) {
                continue;
            }
            if !known {
                ground = world.footing(x, y);
                known = true;
            }
            let (dx, dy) = (x - l.x, y - l.y);
            let d = (dx * dx + dy * dy).sqrt();
            if d < l.r + STUMP_BESIDE {
                best = best.max(hump(ground, l.z + l.cut, d, l.r + STUMP_BESIDE));
            }
            let lie = Lie::of(l);
            let (list, n) = runs(l);
            for run in list[..n].iter() {
                let (h, apart) = lie.nearest(x, y, run.0, run.1);
                let wide = l.thick(h) + BESIDE;
                if apart >= wide {
                    continue;
                }
                let (under, top, below) = section(world, l, &lie, h);
                if under - below > timber::DUCKED {
                    continue;
                }
                if top - below <= timber::CLIMBED {
                    best = best.max(hump(ground, top, apart, wide));
                } else if apart < l.thick(h) && z + STEP_UP >= top {
                    best = best.max(top);
                }
            }
        }
        // (a log is clambered onto from as far below as one climbs, so that who comes at it fast does not go through it)
        if known && best <= z + timber::CLIMBED + TALL && best > ground.max(world.water(x, y)) + 0.5 {
            Some(best)
        } else {
            None
        }
    }

    // The share of one's speed at (x, y), feet at z: slow on a log, a little slow among its boughs, 1 elsewhere.
    pub fn pace(&self, world: &World, x: f64, y: f64, z: f64) -> f64 {
        let mut pace = 1.0f64;
        let mut ground = 0.0;
        let mut known = false;
        let some = self.about(x, y, MARGIN);
        for k in 0..many(some, self.list.len()) {
            let l = &self.list[nth(some, k)];
            if !l.lies() || far(l, x, y, (l.r + BESIDE).max(BOUGHS * l.crown_r)) {
                continue;
            }
            if !known {
                ground = world.footing(x, y);
                known = true;
            }
            let lie = Lie::of(l);
            let (list, n) = runs(l);
            for run in list[..n].iter() {
                let (h, apart) = lie.nearest(x, y, run.0, run.1);
                if apart < l.thick(h) + BESIDE {
                    let (under, top, below) = section(world, l, &lie, h);
                    if under - below <= timber::DUCKED && top - below <= timber::CLIMBED && z + STEP_UP >= ground && z <= top + STEP_UP {
                        return timber::OVER_LOG;
                    }
                }
                let (at, side) = lie.along(x, y);
                if at > l.crown.max(run.0) && at <= run.1 && side < BOUGHS * l.crown_r {
                    let p = lie.point(at);
                    if p[2] - world.footing(p[0], p[1]) <= timber::DUCKED + l.crown_r && z + STEP_UP >= ground && z <= p[2] + l.crown_r {
                        pace = pace.min(timber::IN_CROWN);
                    }
                }
            }
        }
        pace
    }

    // Pushes a walker (a disc of radius r at (x, y), feet at z) out of the parts that are a wall to it. True if it moved.
    pub fn push(&self, world: &World, x: &mut f64, y: &mut f64, r: f64, z: f64) -> bool {
        let mut moved = false;
        let mut list_of: Vec<(f64, f64)> = Vec::new();
        let some = self.about(*x, *y, MARGIN);
        for k in 0..many(some, self.list.len()) {
            let l = &self.list[nth(some, k)];
            if !l.lies() || far(l, *x, *y, l.r + r) {
                continue;
            }
            let lie = Lie::of(l);
            let (list, n) = runs(l);
            for run in list[..n].iter() {
                let (h, apart) = lie.nearest(*x, *y, run.0, run.1);
                // (nothing of this stretch is as wide as the trunk's foot)
                if apart >= l.r + r {
                    continue;
                }
                let reach = (l.r + r) / lie.out.max(1.0e-6) + PIECE;
                walls(world, l, &lie, *run, h - reach, h + reach, z, &mut list_of);
                for wall in list_of.iter() {
                    let (at, d) = lie.nearest(*x, *y, wall.0, wall.1);
                    let need = l.thick(at) + r;
                    if d >= need {
                        continue;
                    }
                    let p = lie.point(at);
                    if d > 1.0e-6 {
                        *x = p[0] + (*x - p[0]) / d * need;
                        *y = p[1] + (*y - p[1]) / d * need;
                    } else {
                        *x = p[0] - lie.uy * need;
                        *y = p[1] + lie.ux * need;
                    }
                    moved = true;
                }
            }
        }
        moved
    }

    // The walls of the logs for who looks for a way, as boxes: those that reach within `room` of (x, y) and stop a body whose feet are at z.
    pub fn ways(&self, world: &World, x: f64, y: f64, room: f64, z: f64, out: &mut Vec<Obstacle>) {
        let mut list_of: Vec<(f64, f64)> = Vec::new();
        let some = self.about(x, y, room + 150.0);
        for k in 0..many(some, self.list.len()) {
            let i = nth(some, k);
            let l = &self.list[i];
            if !l.lies() || far(l, x, y, room + 2.0 * (l.r + BOX)) {
                continue;
            }
            let lie = Lie::of(l);
            let (list, n) = runs(l);
            for run in list[..n].iter() {
                walls(world, l, &lie, *run, run.0, run.1, z, &mut list_of);
                for wall in list_of.iter() {
                    let (under, _, _) = section(world, l, &lie, wall.0);
                    let (_, top, _) = section(world, l, &lie, wall.1);
                    out.push(piece(&lie, i, wall.0, wall.1, l.thick(wall.0), under, top));
                }
            }
        }
    }

    // What the logs are to vehicles, the falling and whatever else asks for obstacles (World::obstacles_near): the boxes within r of (x, y).
    pub fn obstacles(&self, world: &World, x: f64, y: f64, r: f64, out: &mut Vec<Obstacle>) {
        let some = self.about(x, y, r + 150.0);
        for k in 0..many(some, self.list.len()) {
            let i = nth(some, k);
            let l = &self.list[i];
            if !l.lies() || far(l, x, y, r + 2.0 * (l.r + BOX)) {
                continue;
            }
            let lie = Lie::of(l);
            let abreast = lie.along(x, y).0;
            let (list, n) = runs(l);
            for run in list[..n].iter() {
                let pieces = ((run.1 - run.0) / BOX).ceil().max(1.0);
                let step = (run.1 - run.0) / pieces;
                for j in 0..(pieces as usize) {
                    let a = run.0 + step * j as f64;
                    let radius = l.thick(a + step * 0.5);
                    // (thin at the top, or too far along from here)
                    if radius < THIN || ((a + step * 0.5 - abreast) * lie.out).abs() > r + 2.0 * (l.r + BOX) {
                        continue;
                    }
                    let higher = lie.point(if lie.up >= 0.0 { a + step } else { a })[2];
                    let mut o = piece(&lie, i, a, a + step, radius, higher - radius, higher + radius);
                    let (dx, dy) = (o.x - x, o.y - y);
                    let reach = o.reach() + r;
                    if dx * dx + dy * dy > reach * reach {
                        continue;
                    }
                    o.rooftop = o.z0 - world.footing(o.x, o.y) > OVERHEAD;
                    out.push(o);
                }
            }
        }
    }

    // Where the line from a to b (x, y, height) first meets a trunk, as a fraction of the way; 2 if it meets none. Leaves hide nobody.
    pub fn enter(&self, a: [f64; 3], b: [f64; 3]) -> f64 {
        let mut best = 2.0f64;
        let (cx0, cx1) = (square(a[0].min(b[0])), square(a[0].max(b[0])));
        let (cy0, cy1) = (square(a[1].min(b[1])), square(a[1].max(b[1])));
        let (wide, deep) = (cx1 - cx0 + 1, cy1 - cy0 + 1);
        if !self.sorted() || wide > MOST_SQUARES || deep > MOST_SQUARES || wide * deep > MOST_SQUARES {
            for l in self.list.iter() {
                best = best.min(met(l, a, b));
            }
            return best;
        }
        // (those of the squares round the line, each once)
        let mut seen = [0u64; 2];
        for cy in cy0..(cy1 + 1) {
            for cx in cx0..(cx1 + 1) {
                for &i in self.squares.bins[bin_of(cx, cy)].iter() {
                    let (word, bit) = ((i / 64) as usize, 1u64 << ((i % 64) as u32));
                    if word < seen.len() {
                        if seen[word] & bit != 0 {
                            continue;
                        }
                        seen[word] |= bit;
                    }
                    best = best.min(met(&self.list[i as usize], a, b));
                }
            }
        }
        best
    }
}

// The same for one log.
fn met(l: &Log, a: [f64; 3], b: [f64; 3]) -> f64 {
    let mut best = 2.0f64;
    if !l.lies() || passes(l, a, b) {
        return best;
    }
    let lie = Lie::of(l);
    let (list, n) = runs(l);
    for run in list[..n].iter() {
        let pieces = ((run.1 - run.0) / SIGHT_PIECE).ceil().max(1.0);
        let step = (run.1 - run.0) / pieces;
        for j in 0..(pieces as usize) {
            let h = run.0 + step * j as f64;
            best = best.min(cylinder(a, b, lie.point(h), lie.point(h + step), l.thick(h + step * 0.5)));
        }
    }
    best
}

// Does the line from a to b pass the log by, seen from above? (The box round it, then the two ends on one side of the line.)
fn passes(l: &Log, a: [f64; 3], b: [f64; 3]) -> bool {
    let long = l.high + 2.0 * l.r;
    let (ex, ey) = (l.x + l.ux * long, l.y + l.uy * long);
    let r = l.r;
    if a[0].max(b[0]) < l.x.min(ex) - r || a[0].min(b[0]) > l.x.max(ex) + r || a[1].max(b[1]) < l.y.min(ey) - r || a[1].min(b[1]) > l.y.max(ey) + r {
        return true;
    }
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let one = dx * (l.y - a[1]) - dy * (l.x - a[0]);
    let two = dx * (ey - a[1]) - dy * (ex - a[0]);
    // (each is the distance from the line times its length)
    one * two > 0.0 && one.abs().min(two.abs()) * one.abs().min(two.abs()) > r * r * (dx * dx + dy * dy)
}

// A box round the stretch from h0 to h1 of log number i.
fn piece(lie: &Lie, i: usize, h0: f64, h1: f64, radius: f64, z0: f64, top: f64) -> Obstacle {
    let mid = lie.point((h0 + h1) * 0.5);
    let mut o = Obstacle::new(KIND_LOG);
    o.x = mid[0];
    o.y = mid[1];
    o.ux = lie.ux;
    o.uy = lie.uy;
    o.hu = ((h1 - h0) * lie.out * 0.5).max(radius);
    o.hv = radius;
    o.z0 = z0;
    o.top = top;
    o.own_cx = i as i32; // (which log: cardrive.rs)
    o
}

// Where the line from a to b first is inside the cylinder of radius r from p to q, as a fraction of the way; 2 if never.
fn cylinder(a: [f64; 3], b: [f64; 3], p: [f64; 3], q: [f64; 3], r: f64) -> f64 {
    let dot = |u: [f64; 3], v: [f64; 3]| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    let w = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
    let long = dot(w, w).sqrt();
    if long < 1.0e-6 {
        return 2.0;
    }
    let w = [w[0] / long, w[1] / long, w[2] / long];
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let from = [a[0] - p[0], a[1] - p[1], a[2] - p[2]];
    let (s0, ds) = (dot(from, w), dot(d, w));
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    // between the two ends
    if ds.abs() < 1.0e-9 {
        if s0 < 0.0 || s0 > long {
            return 2.0;
        }
    } else {
        let (u, v) = (-s0 / ds, (long - s0) / ds);
        t0 = t0.max(u.min(v));
        t1 = t1.min(u.max(v));
    }
    // and within r of the middle line
    let m = [from[0] - w[0] * s0, from[1] - w[1] * s0, from[2] - w[2] * s0];
    let n = [d[0] - w[0] * ds, d[1] - w[1] * ds, d[2] - w[2] * ds];
    let (qa, qb, qc) = (dot(n, n), dot(m, n), dot(m, m) - r * r);
    if qa < 1.0e-12 {
        return if qc <= 0.0 && t0 < t1 { t0 } else { 2.0 };
    }
    let disc = qb * qb - qa * qc;
    if disc <= 0.0 {
        return 2.0;
    }
    let root = disc.sqrt();
    t0 = t0.max((-qb - root) / qa);
    t1 = t1.min((-qb + root) / qa);
    if t0 < t1 {
        t0
    } else {
        2.0
    }
}
