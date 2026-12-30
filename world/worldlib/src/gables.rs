// gables - the shape of a pitched roof (docs/design/player-building.md, "Gables"): which panels are one roof; that one over a rectangle has its
// ridge run through to a gable at both short ends, a triangle of wall under the end of it; and what of a roof stops sight and shots. All
// others slope to every side, as storeys.rs works out from their outline.
//
// A panel remembers its place in a roof with gables in `turn`, which is saved with it: so a hole in the roof is a hole, and what is left
// round it stays as it is.

use survival::building::SIDE;
use survival::framing::{self, DECK, DOORWAY, PITCH, RIDGE, STOREY, STOREYS, THIN};

use crate::blocks::{Blocks, Built};

const HALF: f64 = SIDE * 0.5;
const WIDEST: i32 = 2 * RIDGE as i32 + 1; // tiles across the ridge: any wider and it would be flat on top

// `turn` of such a panel: that it is one, that its ridge runs along v (else u), how many tiles its lower and its upper side across the ridge
// are in from the eaves (two bits each), and whether a gable stands on its lower and on its upper end along the ridge.
const GABLED: u8 = 1;
const ALONG_V: u8 = 2;
const LOW: u8 = 4;
const HIGH: u8 = 16;
const FIRST: u8 = 64;
const LAST: u8 = 128;

// Which end of a panel, along its ridge, a gable stands on, and the like. `low` and `high` are heights.
#[derive(Clone, Copy)]
pub struct Gable {
    pub along_v: bool,
    pub low: f64,
    pub high: f64,
    pub first: bool,
    pub last: bool,
}

impl Gable {
    // Does the ridge run through the middle of the panel?
    pub fn peaks(&self) -> bool {
        self.low == self.high
    }

    // How high it is over the top of the panel, `w` across the ridge from the panel's middle.
    pub fn height(&self, w: f64) -> f64 {
        let w = w.max(-HALF).min(HALF);
        if self.peaks() { self.low + PITCH * (0.5 - w.abs() / SIDE) } else { self.low + (self.high - self.low) * (w + HALF) / SIDE }
    }
}

// A part of a panel that is a plane: where (a.0 * u + a.1 * v <= 0; all of it if that is 0), and its height over the foot of the panel.
#[derive(Clone, Copy)]
struct Plane {
    a: (f64, f64),
    h: f64,
    by_u: f64,
    by_v: f64,
}

// The part of the way from p to q that is on the inner side of planes: a * u + b * v + c * z <= d.
struct Clip {
    p: [f64; 3],
    q: [f64; 3],
    grow: f64,
    t0: f64,
    t1: f64,
}

impl Clip {
    fn by(&mut self, a: f64, b: f64, c: f64, d: f64) {
        let d = d + self.grow * (a * a + b * b + c * c).sqrt();
        let from = a * self.p[0] + b * self.p[1] + c * self.p[2] - d;
        let to = a * self.q[0] + b * self.q[1] + c * self.q[2] - d;
        let way = to - from;
        if way.abs() < 1.0e-9 {
            if from >= 0.0 {
                self.t0 = 2.0;
            }
        } else if way < 0.0 {
            self.t0 = self.t0.max(-from / way);
        } else {
            self.t1 = self.t1.min(-from / way);
        }
    }
}

impl Built {
    // Of a panel of a roof with gables.
    pub fn gable(&self) -> Option<Gable> {
        if !self.pitched() || self.turn & GABLED == 0 {
            return None;
        }
        let of = |by: u8| ((self.turn / by) & 3) as f64 * PITCH;
        Some(Gable { along_v: self.turn & ALONG_V != 0, low: of(LOW), high: of(HIGH), first: self.turn & FIRST != 0, last: self.turn & LAST != 0 })
    }

    // How high its corners are, as `hid` has it, if it is of such a roof.
    pub(crate) fn gable_corners(&self) -> Option<u8> {
        self.gable()?;
        let (low, high) = ((self.turn / LOW) & 3, (self.turn / HIGH) & 3);
        // (they go round: (-, -), (+, -), (+, +), (-, +))
        Some(if self.turn & ALONG_V != 0 { low | (high << 2) | (high << 4) | (low << 6) } else { low | (low << 2) | (high << 4) | (high << 6) })
    }

    fn planes(&self) -> ([Plane; 2], usize) {
        if let Some(g) = self.gable() {
            let on = |sign: f64, h: f64, by: f64| -> Plane {
                if g.along_v { Plane { a: (sign, 0.0), h: h, by_u: by, by_v: 0.0 } } else { Plane { a: (0.0, sign), h: h, by_u: 0.0, by_v: by } }
            };
            let mid = DECK + g.height(0.0);
            if g.peaks() {
                let by = PITCH / SIDE;
                return ([on(1.0, mid, by), on(-1.0, mid, -by)], 2);
            }
            let all = on(0.0, mid, (g.high - g.low) / SIDE);
            return ([all, all], 1);
        }
        let c = [self.corner(0), self.corner(1), self.corner(2), self.corner(3)];
        // (each half by its three corners; the fold goes through the middle)
        let on = |a: (f64, f64), mid: f64, du: f64, dv: f64| Plane { a: a, h: DECK + mid, by_u: du / SIDE, by_v: dv / SIDE };
        if self.folds() {
            let mid = (c[0] + c[2]) * 0.5;
            ([on((-1.0, 1.0), mid, c[1] - c[0], c[2] - c[1]), on((1.0, -1.0), mid, c[2] - c[3], c[3] - c[0])], 2)
        } else {
            let mid = (c[1] + c[3]) * 0.5;
            ([on((1.0, 1.0), mid, c[1] - c[0], c[3] - c[0]), on((-1.0, -1.0), mid, c[2] - c[3], c[2] - c[1])], 2)
        }
    }

    // The point of a panel of a pitched roof, or of the gable under it, that is nearest to p, `out` from its faces (survive_blast.rs).
    pub fn near_roof(&self, p: [f64; 3], out: f64) -> [f64; 3] {
        let (u, v) = self.local(p[0], p[1]);
        let (u, v) = (u.max(-HALF - out).min(HALF + out), v.max(-HALF - out).min(HALF + out));
        let high = self.height(u, v);
        let under = self.gable().map_or(false, |g| {
            let a = if g.along_v { v } else { u };
            (g.first && a <= -HALF) || (g.last && a >= HALF)
        });
        let (x, y) = self.world(u, v);
        [x, y, p[2].max(if under { self.z } else { high - DECK } - out).min(high + out)]
    }

    // Where the line from p to q, in its own frame, is first in a panel of a pitched roof or in the gable under it, grown by `grow`; 2 if it is not.
    pub(crate) fn enter_roof(&self, p: [f64; 3], q: [f64; 3], grow: f64) -> f64 {
        let highest = self.top() + PITCH * (RIDGE as f64 + 0.5) + grow;
        if p[2].min(q[2]) > highest || p[2].max(q[2]) < self.z - grow {
            return 2.0;
        }
        let mut best = 2.0f64;
        let (planes, count) = self.planes();
        let gable = self.gable();
        for part in planes.iter().take(count) {
            // (0: the panel; 1 and 2: what stands under its ends)
            for what in 0..3 {
                let (mut u, mut v) = ((-HALF, HALF), (-HALF, HALF));
                if what > 0 {
                    let g = match &gable {
                        Some(g) if (what == 1 && g.first) || (what == 2 && g.last) => g,
                        _ => continue,
                    };
                    let end = if what == 1 { (-HALF, -HALF + THIN) } else { (HALF - THIN, HALF) };
                    if g.along_v {
                        v = end;
                    } else {
                        u = end;
                    }
                }
                let mut c = Clip { p: p, q: q, grow: grow, t0: 0.0, t1: 1.0 };
                c.by(1.0, 0.0, 0.0, u.1);
                c.by(-1.0, 0.0, 0.0, -u.0);
                c.by(0.0, 1.0, 0.0, v.1);
                c.by(0.0, -1.0, 0.0, -v.0);
                if part.a != (0.0, 0.0) {
                    c.by(part.a.0, part.a.1, 0.0, 0.0);
                }
                c.by(-part.by_u, -part.by_v, 1.0, self.z + part.h);
                if what == 0 {
                    c.by(part.by_u, part.by_v, -1.0, DECK - self.z - part.h);
                } else {
                    c.by(0.0, 0.0, -1.0, -self.z);
                }
                if c.t0 < c.t1 {
                    best = best.min(c.t0);
                }
            }
        }
        best
    }
}

// The panels that are one roof, by their tiles (a, b) in a frame that does not depend on which of them it was found by.
struct Roof {
    x: f64,
    y: f64,
    z: f64,
    ax: (f64, f64),
    cells: Vec<(i32, i32, usize)>,
}

impl Roof {
    fn local(&self, x: f64, y: f64) -> (f64, f64) {
        let (dx, dy) = (x - self.x, y - self.y);
        ((dx * self.ax.0 + dy * self.ax.1) / SIDE, (-dx * self.ax.1 + dy * self.ax.0) / SIDE)
    }
}

// The tiles from the first to the last, both ways.
fn reach(cells: &Vec<(i32, i32, usize)>) -> [i32; 4] {
    let mut r = [i32::MAX, i32::MIN, i32::MAX, i32::MIN];
    for c in cells.iter() {
        r = [r[0].min(c.0), r[1].max(c.0), r[2].min(c.1), r[3].max(c.1)];
    }
    r
}

// `turn` of the panel `p` on the tile (a, b) of a roof over the tiles of `r`, whose ridge runs along a (or b).
fn place(p: &Built, roof: &Roof, cell: (i32, i32), r: &[i32; 4], along_a: bool) -> u8 {
    let (at, from, to) = if along_a { (cell.0, r[0], r[1]) } else { (cell.1, r[2], r[3]) };
    let (n, wide) = if along_a { (cell.1 - r[2], r[3] - r[2] + 1) } else { (cell.0 - r[0], r[1] - r[0] + 1) };
    let mut ends = (at == from, at == to);
    let mut sides = (n.min(wide - n) as u8, (n + 1).min(wide - n - 1) as u8);
    // in the panel's own frame: which of its axes the ridge runs along, and which way each points
    let ridge = if along_a { roof.ax } else { (-roof.ax.1, roof.ax.0) };
    let across = if along_a { (-roof.ax.1, roof.ax.0) } else { roof.ax };
    let (u, v) = ((p.ux, p.uy), (-p.uy, p.ux));
    let dot = |a: (f64, f64), b: (f64, f64)| a.0 * b.0 + a.1 * b.1;
    let along_v = dot(v, ridge).abs() > 0.5;
    let (own, other) = if along_v { (v, u) } else { (u, v) };
    if dot(own, ridge) < 0.0 {
        ends = (ends.1, ends.0);
    }
    if dot(other, across) < 0.0 {
        sides = (sides.1, sides.0);
    }
    GABLED | if along_v { ALONG_V } else { 0 } | sides.0 * LOW | sides.1 * HIGH | if ends.0 { FIRST } else { 0 } | if ends.1 { LAST } else { 0 }
}

impl Blocks {
    // Gives every pitched roof its shape. Is any another now?
    pub(crate) fn crown(&mut self) -> bool {
        let mut seen = vec![false; self.list.len()];
        let mut changed = false;
        for i in 0..self.list.len() {
            if !seen[i] && self.list[i].pitched() {
                let roof = self.roof_of(i, &mut seen);
                for (k, turn) in self.shapes(&roof) {
                    changed = changed || self.list[k].turn != turn;
                    self.list[k].turn = turn;
                }
            }
        }
        changed
    }

    // All that is of one roof with panel `i`.
    fn roof_of(&self, i: usize, seen: &mut Vec<bool>) -> Roof {
        let b = self.list[i];
        // (of the four ways along its sides the one that is most to the east)
        let mut ax = (b.ux, b.uy);
        for w in [(-b.uy, b.ux), (-b.ux, -b.uy), (b.uy, -b.ux)] {
            if w.0 + w.1 * 1.0e-3 > ax.0 + ax.1 * 1.0e-3 + 1.0e-6 {
                ax = w;
            }
        }
        let mut roof = Roof { x: b.x, y: b.y, z: b.z, ax: ax, cells: vec![(0, 0, i)] };
        seen[i] = true;
        let mut n = 0;
        while n < roof.cells.len() {
            let (a, c, _) = roof.cells[n];
            n += 1;
            for (da, dc) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                let (ta, tc) = ((a + da) as f64 * SIDE, (c + dc) as f64 * SIDE);
                let (x, y) = (roof.x + ax.0 * ta - ax.1 * tc, roof.y + ax.1 * ta + ax.0 * tc);
                for k in self.pick(x, x, y, y) {
                    let o = &self.list[k];
                    if !seen[k] && o.pitched() && (o.x - x).abs() < 1.0 && (o.y - y).abs() < 1.0 && (o.z - roof.z).abs() < 1.0 {
                        seen[k] = true;
                        roof.cells.push((a + da, c + dc, k));
                    }
                }
            }
        }
        roof
    }

    // What `turn` of each of its panels is to be; those not named stay as they are.
    fn shapes(&self, roof: &Roof) -> Vec<(usize, u8)> {
        let of = |r: &[i32; 4], along_a: bool| -> Vec<(usize, u8)> { roof.cells.iter().map(|c| (c.2, place(&self.list[c.2], roof, (c.0, c.1), r, along_a))).collect() };
        let old: Vec<(i32, i32, usize)> = roof.cells.iter().filter(|c| self.list[c.2].gable().is_some()).copied().collect();
        if old.len() == roof.cells.len() {
            // nothing new: at the most something is gone
            return Vec::new();
        }
        if old.len() > 0 {
            // what is new fills a hole in it
            let r = reach(&old);
            let first = &self.list[old[0].2];
            let along_a = (if first.turn & ALONG_V != 0 { -first.uy * roof.ax.0 + first.ux * roof.ax.1 } else { first.ux * roof.ax.0 + first.uy * roof.ax.1 }).abs() > 0.5;
            let wide = if along_a { r[3] - r[2] + 1 } else { r[1] - r[0] + 1 };
            if wide <= WIDEST && reach(&roof.cells) == r && old.iter().all(|c| self.list[c.2].turn == place(&self.list[c.2], roof, (c.0, c.1), &r, along_a)) {
                return of(&r, along_a);
            }
        }
        let r = reach(&roof.cells);
        let (a, b) = (r[1] - r[0] + 1, r[3] - r[2] + 1);
        if a.min(b) > WIDEST || a as usize * b as usize != roof.cells.len() {
            return roof.cells.iter().map(|c| (c.2, 0)).collect();
        }
        of(&r, if a == b { self.looks_along(roof, &r) } else { a > b })
    }

    // Over a square the gables look the way its door does: along a? (With none, or with one to both ways, along a too.)
    fn looks_along(&self, roof: &Roof, r: &[i32; 4]) -> bool {
        let (mut one, mut other) = (false, false);
        for b in self.list.iter().filter(|b| b.framed() && framing::kind_of(b.kind) == DOORWAY) {
            let (u, v) = roof.local(b.x, b.y);
            let (lo, hi) = ((r[0] as f64 - 0.5, r[2] as f64 - 0.5), (r[1] as f64 + 0.5, r[3] as f64 + 0.5));
            let within = u > lo.0 - 0.1 && u < hi.0 + 0.1 && v > lo.1 - 0.1 && v < hi.1 + 0.1;
            if !within || b.z > roof.z || b.z < roof.z - STOREY * (STOREYS as f64 + 1.0) - DECK {
                continue;
            }
            one = one || (u - lo.0).abs() < 0.1 || (u - hi.0).abs() < 0.1;
            other = other || (v - lo.1).abs() < 0.1 || (v - hi.1).abs() < 0.1;
        }
        one || !other
    }
}
