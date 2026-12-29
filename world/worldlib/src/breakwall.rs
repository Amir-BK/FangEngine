// breakwall - the walls of an open house broken piece by piece, and which of the world's things can be broken (rules: survival::breaking;
// who breaks them: survive_break.rs). Ours, not ZombieGame's.
//
// A wall is divided into columns about COLUMN wide, between its corners, doorways and the walls that meet it, which all stay; a column
// into rows, or under and over a window. A broken piece is a hole like a doorway's (housewalk.rs, Cut), kept by the house's lot in
// Doors::holes; HouseWalk::new cuts the holes into what stops walkers, sight and the camera, and interior.rs draws them.

use fang::batch::Batch;
use fang::math::Vec3;
use survival::breaking;
use worldgen::edits;
use worldgen::terrain::Ctx;

use crate::doors::Doors;
use crate::grove::GroveTree;
use crate::housewalk::{enter_box, to_local, to_world, Block, Cut, HouseWalk, OUTER_T, STEP_UP};
use crate::obstacle::{Obstacle, KIND_CAR, KIND_FENCE, KIND_LOG, KIND_POLE, KIND_ROCK, KIND_TRUNK};
use crate::sites;
use crate::town::{self, Frame};
use crate::world::World;

pub const COLUMN: f64 = 40.0; // about as wide as a doorway
const ROW: f64 = 33.0;
const SLIVER: f64 = 6.0; // a stretch of wall narrower than this is a post
const POST: f64 = 14.0; // a blow on a post this near a piece is one on the piece
pub(crate) const WAY_WIDE: f64 = 28.0; // a body gets through a hole this wide
const WAY_HIGH: f64 = 56.0; // and this high
const SPAN: f64 = 1000.0; // as world.rs: nothing of a house is farther than this from the chunk that draws it
const HANGS: f64 = 17.0; // what hangs on a wall stands out less than this
const MOST: usize = 4000; // broken pieces kept in a world

// A piece of a house's wall that was struck. `left`: of its strength, 1 at first; 0 and below: it is a hole.
#[derive(Clone, Copy)]
pub struct WallHole {
    pub lot_x: f64, // the house's lot, which names it
    pub lot_y: f64,
    pub cut: Cut,
    pub left: f64,
}

// What a blow or a bullet met in a house.
#[derive(Clone, Copy)]
pub struct WallHit {
    pub t: f64, // how far along the line
    pub slot: usize,
    pub house: usize,
    pub cut: Cut,
    pub stuff: u8,
}

pub(crate) fn same(a: &Cut, b: &Cut) -> bool {
    a.floor == b.floor && a.along_i == b.along_i && (a.lo - b.lo).abs() < 0.01 && (a.hi - b.hi).abs() < 0.01 && (a.t0 - b.t0).abs() < 0.01 && (a.z0 - b.z0).abs() < 0.01 && (a.z1 - b.z1).abs() < 0.01
}

// A length of an outer wall of the ground floor with neither a door nor a window in it, which a crowd may break through (survive_foes.rs): the
// columns it breaks in, one or two, each about as wide as a doorway.
#[derive(Clone, Copy)]
pub(crate) struct Length {
    pub cols: [Cut; 2],
    pub n: usize,
}

// Takes c0..c1 out of the stretches.
fn without(pieces: &mut Vec<(f64, f64)>, c0: f64, c1: f64) {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for k in 0..pieces.len() {
        let (lo, hi) = pieces[k];
        if c1 <= lo || c0 >= hi {
            out.push((lo, hi));
            continue;
        }
        if c0 - lo > 0.01 {
            out.push((lo, c0));
        }
        if hi - c1 > 0.01 {
            out.push((c1, hi));
        }
    }
    *pieces = out;
}

impl HouseWalk {
    // Along wall i: where it begins and ends; and its two faces.
    fn run_of(&self, i: usize) -> (f64, f64, f64, f64) {
        let b = self.walls[i].b;
        if self.walls[i].along_i { (b.a0, b.a1, b.f0, b.f1) } else { (b.f0, b.f1, b.a0, b.a1) }
    }

    // The face of the footprint wall i is in, as Cut::side has it.
    fn side_of(&self, i: usize) -> i32 {
        let w = self.walls[i];
        if w.along_i {
            if w.b.f0 <= self.f0 + 0.01 { 0 } else if w.b.f1 >= self.f1 - 0.01 { 1 } else { -1 }
        } else if w.b.a0 <= self.a0 + 0.01 {
            2
        } else if w.b.a1 >= self.a1 - 0.01 {
            3
        } else {
            -1
        }
    }

    // Is a hole in wall i?
    fn in_wall(&self, i: usize, c: &Cut) -> bool {
        let w = self.walls[i];
        let (_u0, _u1, q0, q1) = self.run_of(i);
        c.floor == w.floor && c.along_i == w.along_i && c.t1.min(q1) - c.t0.max(q0) > 0.5
    }

    // What wall i is made of; None: it cannot be broken. (The airfields' buildings are made by rules
    // of their own, sites.rs.)
    pub fn wall_stuff(&self, i: usize) -> Option<u8> {
        let outer = outer_stuff(&self.spec);
        if outer.is_some() && self.side_of(i) < 0 {
            return Some(breaking::PARTITION);
        }
        outer
    }

    // What holds the house up (survival::collapse): for each side of its ground floor how many columns of the outer wall are whole, and how many there are.
    // (A window that is broken takes nothing from the wall round it.)
    pub fn held(&self, doors: &Doors) -> [(u16, u16); 4] {
        let mut out = [(0u16, 0u16); 4];
        let mut gone: Vec<Cut> = Vec::new();
        for &(_k, idx) in doors.holes_for(self.spec.lcx, self.spec.lcy) {
            let h = &doors.holes[idx];
            if h.left <= 0.0 && h.cut.floor == 0 && !self.cuts.iter().any(|c| !c.door && same(c, &h.cut)) {
                gone.push(h.cut);
            }
        }
        for i in 0..self.walls.len() {
            let side = self.side_of(i);
            if side < 0 || self.walls[i].floor > 0 || self.wall_stuff(i).is_none() {
                continue;
            }
            for (lo, hi, _window) in self.columns(i).iter() {
                let mid = (*lo + *hi) * 0.5;
                let whole = !gone.iter().any(|c| mid > c.lo && mid < c.hi && self.in_wall(i, c));
                let k = side as usize;
                out[k].0 += if whole { 1 } else { 0 };
                out[k].1 += 1;
            }
        }
        out
    }

    // The columns of wall i, each with its pieces as they break, from the top down (true: a window).
    pub(crate) fn wall_columns(&self, i: usize) -> Vec<Vec<(Cut, bool)>> {
        let (k, side) = (self.walls[i].floor, self.side_of(i));
        let mut out: Vec<Vec<(Cut, bool)>> = Vec::new();
        let (_u0, _u1, q0, q1) = self.run_of(i);
        let (floor, top) = (self.floor_z(k), self.ceil_z(k));
        for &(lo, hi, window) in self.columns(i) {
            let whole = Cut { floor: k, door: false, front: false, along_i: self.walls[i].along_i, lo: lo, hi: hi, t0: q0, t1: q1, z0: floor, z1: top, side: side };
            let mut pieces: Vec<(Cut, bool)> = Vec::new();
            match window {
                Some(n) => {
                    let win = self.cuts[n];
                    if top - win.z1 > 0.5 {
                        pieces.push((Cut { z0: win.z1, ..whole }, false));
                    }
                    pieces.push((win, true));
                    if win.z0 - floor > 0.5 {
                        pieces.push((Cut { z1: win.z0, ..whole }, false));
                    }
                }
                None => {
                    let rows = ((top - floor) / ROW).round().max(1.0);
                    for r in 0..(rows as usize) {
                        let at = rows - 1.0 - r as f64;
                        pieces.push((Cut { z0: floor + (top - floor) * at / rows, z1: floor + (top - floor) * (at + 1.0) / rows, ..whole }, false));
                    }
                }
            }
            out.push(pieces);
        }
        out
    }

    // The columns of the outer wall of this side (Cut::side) on storey k, along it, each with its pieces as they break, from the top down (true: a
    // window). For what is broken from above: a tree's blow (survive_timber.rs).
    pub(crate) fn outer_columns(&self, side: i32, k: usize) -> Vec<Vec<(Cut, bool)>> {
        let mut out: Vec<Vec<(Cut, bool)>> = Vec::new();
        for i in 0..self.walls.len() {
            if self.walls[i].floor != k || self.side_of(i) != side || self.wall_stuff(i).is_none() {
                continue;
            }
            out.extend(self.wall_columns(i));
        }
        // (one wall to a side, as a rule, and its columns in order but for those beside a window)
        out.sort_by(|a, b| a[0].0.lo.partial_cmp(&b[0].0.lo).unwrap_or(std::cmp::Ordering::Equal));
        out
    }

    // The lengths of the house's outer walls, each `long` wide at most.
    pub(crate) fn lengths(&self, long: f64, out: &mut Vec<Length>) {
        for i in 0..self.walls.len() {
            let side = self.side_of(i);
            if side < 0 || self.walls[i].floor > 0 || self.wall_stuff(i).is_none() {
                continue;
            }
            let (_u0, _u1, q0, q1) = self.run_of(i);
            let (floor, top) = (self.floor_z(0), self.ceil_z(0));
            let mut list: Vec<(f64, f64)> = self.columns(i).iter().filter(|c| c.2.is_none()).map(|c| (c.0, c.1)).collect();
            list.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            let along_i = self.walls[i].along_i;
            let column = |(lo, hi): (f64, f64)| Cut { floor: 0, door: false, front: false, along_i: along_i, lo: lo, hi: hi, t0: q0, t1: q1, z0: floor, z1: top, side: side };
            let mut k = 0;
            while k < list.len() {
                let a = list[k];
                // (two that stand side by side, if they are not too wide together)
                if k + 1 < list.len() && list[k + 1].0 - a.1 < 0.5 && list[k + 1].1 - a.0 <= long + COLUMN * 0.25 {
                    out.push(Length { cols: [column(a), column(list[k + 1])], n: 2 });
                    k += 2;
                } else {
                    out.push(Length { cols: [column(a), column(a)], n: 1 });
                    k += 1;
                }
            }
        }
    }

    // Piece number `row` from the floor of a column of a length, as piece_at has it.
    pub(crate) fn column_piece(&self, col: &Cut, row: usize) -> Cut {
        let (floor, top) = (col.z0, col.z1);
        let rows = ((top - floor) / ROW).round().max(1.0);
        let at = (row as f64).min(rows - 1.0);
        Cut { z0: floor + (top - floor) * at / rows, z1: floor + (top - floor) * (at + 1.0) / rows, ..*col }
    }

    // The columns wall i breaks in: cached after HouseWalk::new finishes adding walls and cuts.
    pub(crate) fn build_columns(&mut self) {
        self.cols.clear();
        for i in 0..self.walls.len() {
            let c = self.compute_columns(i);
            self.cols.push(c);
        }
    }

    fn columns(&self, i: usize) -> &[(f64, f64, Option<usize>)] {
        &self.cols[i]
    }

    fn compute_columns(&self, i: usize) -> Vec<(f64, f64, Option<usize>)> {
        let w = self.walls[i];
        let (mut u0, mut u1, q0, q1) = self.run_of(i);
        if w.along_i && self.side_of(i) >= 0 {
            u0 += OUTER_T;
            u1 -= OUTER_T;
        }
        let mut parts: Vec<(f64, f64)> = Vec::new();
        parts.push((u0, u1));
        for n in 0..self.walls.len() {
            let v = self.walls[n];
            if v.floor != w.floor || v.along_i == w.along_i {
                continue;
            }
            let (p0, p1, r0, r1) = if w.along_i { (v.b.a0, v.b.a1, v.b.f0, v.b.f1) } else { (v.b.f0, v.b.f1, v.b.a0, v.b.a1) };
            if r1.min(q1) - r0.max(q0) > 0.5 {
                without(&mut parts, p0, p1);
            }
        }
        let mut out: Vec<(f64, f64, Option<usize>)> = Vec::new();
        for n in 0..self.cuts.len() {
            let c = self.cuts[n];
            if self.in_wall(i, &c) {
                without(&mut parts, c.lo, c.hi);
                if !c.door {
                    split(c.lo, c.hi, Some(n), &mut out);
                }
            }
        }
        for k in 0..parts.len() {
            split(parts[k].0, parts[k].1, None, &mut out);
        }
        out
    }

    // Every piece the walls break in (as piece_at has them), with what it is made of, windows among them.
    pub(crate) fn each_piece(&self, out: &mut Vec<(Cut, u8)>) {
        for i in 0..self.walls.len() {
            let stuff = match self.wall_stuff(i) {
                Some(k) => k,
                None => continue,
            };
            let w = self.walls[i];
            let (_u0, _u1, q0, q1) = self.run_of(i);
            let (z0, z1) = (self.floor_z(w.floor), self.ceil_z(w.floor));
            let rows = ((z1 - z0) / ROW).round().max(1.0);
            let side = self.side_of(i);
            let mut last = self.cuts.len(); // the window of the column before
            for (lo, hi, window) in self.columns(i).iter() {
                let c = Cut { floor: w.floor, door: false, front: false, along_i: w.along_i, lo: *lo, hi: *hi, t0: q0, t1: q1, z0: z0, z1: z1, side: side };
                match window {
                    Some(n) => {
                        let win = self.cuts[*n];
                        if *n != last {
                            last = *n;
                            out.push((win, breaking::WINDOW));
                        }
                        out.push((Cut { z1: win.z0, ..c }, stuff));
                        out.push((Cut { z0: win.z1, ..c }, stuff));
                    }
                    None => {
                        for k in 0..(rows as i32) {
                            out.push((Cut { z0: z0 + (z1 - z0) * k as f64 / rows, z1: z0 + (z1 - z0) * (k as f64 + 1.0) / rows, ..c }, stuff));
                        }
                    }
                }
            }
        }
    }

    // The piece of wall i at `u` along it and the height z, and whether it is the window itself.
    fn piece_at(&self, i: usize, u: f64, z: f64) -> Option<(Cut, bool)> {
        let w = self.walls[i];
        let (_u0, _u1, q0, q1) = self.run_of(i);
        let floor = self.floor_z(w.floor);
        let top = self.ceil_z(w.floor);
        let z = z.max(floor + 0.1).min(top - 0.1);
        let list = self.columns(i);
        // beside a corner or a doorway, whose post stays: the column next to it
        let mut pick = list.len();
        let mut near = POST;
        for (k, &(lo, hi, _window)) in list.iter().enumerate() {
            let d = (lo - u).max(u - hi).max(0.0);
            if d < near {
                near = d;
                pick = k;
            }
        }
        if pick < list.len() {
            let (lo, hi, window) = list[pick];
            let mut c = Cut { floor: w.floor, door: false, front: false, along_i: w.along_i, lo: lo, hi: hi, t0: q0, t1: q1, z0: floor, z1: top, side: self.side_of(i) };
            if let Some(n) = window {
                let win = self.cuts[n];
                if z >= win.z0 && z <= win.z1 {
                    return Some((win, true));
                }
                if z < win.z0 {
                    c.z1 = win.z0;
                } else {
                    c.z0 = win.z1;
                }
                return Some((c, false));
            }
            let rows = ((top - floor) / ROW).round().max(1.0);
            let at = ((z - floor) / (top - floor) * rows).floor().min(rows - 1.0);
            c.z0 = floor + (top - floor) * at / rows;
            c.z1 = floor + (top - floor) * (at + 1.0) / rows;
            return Some((c, false));
        }
        None
    }

    // Is wall i open at `u` along it and the height z: a doorway, or a hole? Windows count when `glass` is false.
    pub(crate) fn open_at(&self, i: usize, u: f64, z: f64, glass: bool) -> bool {
        for n in 0..self.cuts.len() {
            let c = &self.cuts[n];
            if u >= c.lo && u <= c.hi && z >= c.z0 && z <= c.z1 && (c.door || !glass) && self.in_wall(i, c) {
                return true;
            }
        }
        for n in 0..self.holes.len() {
            let c = &self.holes[n];
            if u >= c.lo && u <= c.hi && z >= c.z0 && z <= c.z1 && self.in_wall(i, c) {
                return true;
            }
        }
        false
    }

    // Does a line that enters wall i at `ta` of the way from p to q (house frame) and leaves it at `tb` go through its holes, broken ones
    // among them?
    pub(crate) fn through_holes(&self, i: usize, p: [f64; 3], q: [f64; 3], ta: f64, tb: f64) -> bool {
        let k = if self.walls[i].along_i { 0 } else { 1 };
        for t in [ta, (ta + tb) * 0.5, tb] {
            if !self.open_at(i, p[k] + (q[k] - p[k]) * t, p[2] + (q[2] - p[2]) * t, false) {
                return false;
            }
        }
        true
    }

    // The first piece of a wall that the line from p to q (world: x, y, height) meets, how far along, and what it is made of. A wall it
    // meets that cannot be broken ends it. `glass`: a window is met too, not looked through.
    pub fn piece_met(&self, p: [f64; 3], q: [f64; 3], glass: bool) -> Option<(f64, Cut, u8)> {
        let (pa, pf) = to_local(&self.spec, p[0], p[1]);
        let (qa, qf) = to_local(&self.spec, q[0], q[1]);
        let from = [pa, pf, p[2]];
        let to = [qa, qf, q[2]];
        let mut best = 1.0f64;
        let mut met = None;
        for i in 0..self.walls.len() {
            let ta = enter_box(from, to, &self.walls[i].b, 0.0);
            if ta >= best {
                continue;
            }
            let tb = (1.0 - enter_box(to, from, &self.walls[i].b, 0.0)).max(ta);
            let k = if self.walls[i].along_i { 0 } else { 1 };
            for s in 0..3 {
                let t = ta + (tb - ta) * (s as f64) * 0.5;
                let u = from[k] + (to[k] - from[k]) * t;
                let z = from[2] + (to[2] - from[2]) * t;
                if self.open_at(i, u, z, glass) {
                    continue;
                }
                best = ta;
                met = match (self.piece_at(i, u, z), self.wall_stuff(i)) {
                    (Some((c, window)), Some(stuff)) => Some((ta, c, if window { breaking::WINDOW } else { stuff })),
                    _ => None,
                };
                break;
            }
        }
        met
    }

    // Is this window gone, with the wall round it?
    pub fn window_gone(&self, c: &Cut) -> bool {
        self.holes.iter().any(|h| same(h, c))
    }

    // The pieces of this house that are broken.
    pub(crate) fn add_holes(&mut self, doors: &Doors) {
        for &(_k, idx) in doors.holes_for(self.spec.lcx, self.spec.lcy) {
            let h = &doors.holes[idx];
            if h.left <= 0.0 {
                self.holes.push(h.cut);
            }
        }
    }

    // The stretches along wall i that have broken pieces, each with what of its height is open, from the bottom up.
    pub(crate) fn hollows(&self, i: usize) -> Vec<(f64, f64, Vec<(f64, f64)>)> {
        let mut edges: Vec<f64> = Vec::new();
        for n in 0..self.holes.len() {
            if self.in_wall(i, &self.holes[n]) {
                for v in [self.holes[n].lo, self.holes[n].hi] {
                    if !edges.iter().any(|e| (e - v).abs() < 0.01) {
                        edges.push(v);
                    }
                }
            }
        }
        // (few: put in order one by one)
        for a in 1..edges.len() {
            let mut k = a;
            while k > 0 && edges[k - 1] > edges[k] {
                edges.swap(k - 1, k);
                k -= 1;
            }
        }
        let mut out: Vec<(f64, f64, Vec<(f64, f64)>)> = Vec::new();
        for k in 1..edges.len() {
            let mid = (edges[k - 1] + edges[k]) * 0.5;
            let mut open: Vec<(f64, f64)> = Vec::new();
            for n in 0..self.holes.len() {
                let c = self.holes[n];
                if mid > c.lo && mid < c.hi && self.in_wall(i, &c) {
                    join(&mut open, c.z0, c.z1);
                }
            }
            if open.len() > 0 {
                out.push((edges[k - 1], edges[k], open));
            }
        }
        out
    }

    // What the broken pieces leave of a stretch of wall i, for add_solid: boxes over and under them.
    pub(crate) fn add_hollow(&mut self, i: usize, lo: f64, hi: f64, open: &Vec<(f64, f64)>) {
        let w = self.walls[i];
        let mut left: Vec<(f64, f64)> = Vec::new();
        left.push((w.b.z0, w.b.z1));
        for k in 0..open.len() {
            without(&mut left, open[k].0, open[k].1);
        }
        for k in 0..left.len() {
            let (z0, z1) = left[k];
            self.solid.push(if w.along_i { Block::new(lo, hi, w.b.f0, w.b.f1, z0, z1) } else { Block::new(w.b.a0, w.b.a1, lo, hi, z0, z1) });
        }
    }

    // The holes somebody can walk through, as doorways without a door: whole columns side by side make one. In an outer wall only on the
    // ground floor, and where the ground outside is no more than a step below.
    pub(crate) fn add_ways(&mut self, ctx: &Ctx) {
        if self.holes.is_empty() {
            return;
        }
        for i in 0..self.walls.len() {
            let w = self.walls[i];
            let side = self.side_of(i);
            if side >= 0 && w.floor > 0 {
                continue;
            }
            let (_u0, _u1, q0, q1) = self.run_of(i);
            let floor = self.floor_z(w.floor);
            let list = self.hollows(i);
            let mut run: Option<Cut> = None;
            for k in 0..list.len() + 1 {
                let mut high = 0.0;
                if k < list.len() {
                    for n in 0..list[k].2.len() {
                        let (z0, z1) = list[k].2[n];
                        if z0 <= floor + 0.01 {
                            high = z1 - floor;
                        }
                    }
                }
                let goes = high >= WAY_HIGH;
                if goes {
                    let (lo, hi) = (list[k].0, list[k].1);
                    match &mut run {
                        Some(c) if (c.hi - lo).abs() < 0.02 => {
                            c.hi = hi;
                            c.z1 = c.z1.min(floor + high);
                            continue;
                        }
                        _ => {}
                    }
                    self.add_way(ctx, run);
                    run = Some(Cut { floor: w.floor, door: true, front: false, along_i: w.along_i, lo: lo, hi: hi, t0: q0, t1: q1, z0: floor, z1: floor + high, side: side });
                } else {
                    self.add_way(ctx, run);
                    run = None;
                }
            }
        }
    }

    fn add_way(&mut self, ctx: &Ctx, run: Option<Cut>) {
        let c = match run {
            Some(c) => c,
            None => return,
        };
        if c.hi - c.lo < WAY_WIDE {
            return;
        }
        if c.side >= 0 {
            let v = if c.side == 0 || c.side == 2 { c.t0 - 16.0 } else { c.t1 + 16.0 };
            let mid = (c.lo + c.hi) * 0.5;
            let (x, y) = if c.along_i { to_world(&self.spec, mid, v) } else { to_world(&self.spec, v, mid) };
            if self.floor_z(0) - ctx.ground(x, y) > STEP_UP - 1.0 {
                return;
            }
        }
        self.ways.push(c);
    }
}

// What hangs on the outside of a public building (civic.rs, exterior: bands, signs, gates) has the broken pieces' holes too: they are cut
// out of the triangles of `b` from number `first` on that lie along a wall.
pub(crate) fn cut_out(b: &mut Batch, first: usize, fr: &Frame, holes: &Vec<Cut>) {
    if holes.is_empty() {
        return;
    }
    let o = fr.at(0.0, 0.0, 0.0);
    // (a triangle's corners are in the renderer's units)
    let unit = fr.at(0.0, 0.0, 1.0).y - o.y;
    let ea = (fr.at(1.0, 0.0, 0.0) - o) * (1.0 / (unit * unit));
    let ef = (fr.at(0.0, 1.0, 0.0) - o) * (1.0 / (unit * unit));
    let up = |p: Vec3| (p.y - o.y) / unit;
    let mut faces: [Option<(f64, f64)>; 4] = [None; 4];
    for n in 0..holes.len() {
        if holes[n].side >= 0 {
            faces[holes[n].side as usize % 4] = Some((holes[n].t0, holes[n].t1));
        }
    }
    let count = b.colors.len();
    let indices: Vec<u32> = b.indices[first * 3..].to_vec();
    let colors = b.colors[first..].to_vec();
    let mats = b.mats[first..].to_vec();
    let grains = b.grains[first..].to_vec();
    b.indices.truncate(first * 3);
    b.colors.truncate(first);
    b.mats.truncate(first);
    b.grains.truncate(first);
    b.normals.truncate(first);
    let (mat, grain) = (b.mat, b.grain);
    for t in 0..(count - first) {
        b.mat = mats[t];
        b.grain = grains[t];
        let (i0, i1, i2) = (indices[t * 3], indices[t * 3 + 1], indices[t * 3 + 2]);
        let corners = [b.positions[i0 as usize], b.positions[i1 as usize], b.positions[i2 as usize]];
        let mut parts: Vec<Vec<Vec3>> = Vec::new();
        parts.push(corners.to_vec());
        let mut cut = false;
        // which of the four faces it is at: most are at none
        let mut beside = [false; 4];
        for side in 0..4 {
            if let Some((v0, v1)) = faces[side] {
                let out = if side < 2 { ef } else { ea };
                let near = side == 0 || side == 2;
                beside[side] = true;
                for k in 0..3 {
                    let v = (corners[k] - o).dot(out) as f64;
                    let d = if near { v0 - v } else { v - v1 };
                    beside[side] = beside[side] && d > -OUTER_T - 2.0 && d < HANGS;
                }
            }
        }
        for n in 0..holes.len() {
            let c = &holes[n];
            if c.side < 0 || !beside[c.side as usize % 4] {
                continue;
            }
            let along = if c.along_i { ea } else { ef };
            let u = |p: Vec3| (p - o).dot(along);
            let (lo, hi, z0, z1) = (c.lo as f32, c.hi as f32, c.z0 as f32, c.z1 as f32);
            let clear = |a: f32, b: f32, c: f32, lo: f32, hi: f32| a.max(b).max(c) <= lo + 0.02 || a.min(b).min(c) >= hi - 0.02;
            if clear(u(corners[0]), u(corners[1]), u(corners[2]), lo, hi) || clear(up(corners[0]), up(corners[1]), up(corners[2]), z0, z1) {
                continue;
            }
            cut = true;
            let mut rest: Vec<Vec<Vec3>> = Vec::new();
            for k in 0..parts.len() {
                if apart(&parts[k], lo, hi, &u) || apart(&parts[k], z0, z1, &up) {
                    rest.push(parts[k].clone());
                    continue;
                }
                // what is to the one side of the hole, to the other, under it and over it
                let (left, p) = halves(&parts[k], &|q| lo - u(q));
                let (right, p) = halves(&p, &|q| u(q) - hi);
                let (under, p) = halves(&p, &|q| z0 - up(q));
                let (over, _p) = halves(&p, &|q| up(q) - z1);
                for part in [left, right, under, over] {
                    if part.len() >= 3 {
                        rest.push(part);
                    }
                }
            }
            parts = rest;
        }
        if !cut {
            b.add_tri(i0, i1, i2, colors[t]);
            continue;
        }
        for k in 0..parts.len() {
            for n in 2..parts[k].len() {
                b.add_tri_pts(parts[k][0], parts[k][n - 1], parts[k][n], colors[t]);
            }
        }
    }
    b.mat = mat;
    b.grain = grain;
}

// Is all of a piece at one side of lo..hi, measured by `of`?
fn apart(p: &Vec<Vec3>, lo: f32, hi: f32, of: &dyn Fn(Vec3) -> f32) -> bool {
    let mut least = f32::MAX;
    let mut most = f32::MIN;
    for k in 0..p.len() {
        let v = of(p[k]);
        least = least.min(v);
        most = most.max(v);
    }
    most <= lo + 0.02 || least >= hi - 0.02
}

// A flat piece with straight edges cut in two: where `of` is above nothing, and where it is below.
pub(crate) fn halves(p: &Vec<Vec3>, of: &dyn Fn(Vec3) -> f32) -> (Vec<Vec3>, Vec<Vec3>) {
    let mut yes: Vec<Vec3> = Vec::new();
    let mut no: Vec<Vec3> = Vec::new();
    for k in 0..p.len() {
        let (a, b) = (p[k], p[(k + 1) % p.len()]);
        let (da, db) = (of(a), of(b));
        if da >= 0.0 {
            yes.push(a);
        }
        if da <= 0.0 {
            no.push(a);
        }
        if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
            let m = a + (b - a) * (da / (da - db));
            yes.push(m);
            no.push(m);
        }
    }
    (yes, no)
}

// What a house's outer walls are made of; None: they cannot be broken. (The airfields' buildings are made by rules of their own, sites.rs; a ship is steel,
// and a lighthouse thick masonry; the bunker has the hill behind its walls.)
pub fn outer_stuff(s: &town::HouseSpec) -> Option<u8> {
    if sites::of_sites(s.civic) || crate::ship::is(s.civic) || crate::lighthouse::is(s.civic) || s.civic == worldgen::civic::BUNKER {
        return None;
    }
    let mat = town::wall_material(s);
    if s.civic != 0 && !crate::premises::is(s.civic) && mat == crate::mats::MAT_PLASTER {
        return Some(breaking::CONCRETE);
    }
    Some(if mat == crate::mats::MAT_SIDING { breaking::SIDING } else if mat == crate::mats::MAT_BRICK { breaking::BRICK } else { breaking::RENDER })
}

// The stretch from lo to hi in columns.
fn split(lo: f64, hi: f64, window: Option<usize>, out: &mut Vec<(f64, f64, Option<usize>)>) {
    if hi - lo < SLIVER {
        return;
    }
    let n = ((hi - lo) / COLUMN).round().max(1.0);
    for k in 0..(n as i32) {
        out.push((lo + (hi - lo) * (k as f64) / n, lo + (hi - lo) * ((k + 1) as f64) / n, window));
    }
}

// Adds z0..z1 to heights in order from the bottom, joining what touches.
pub(crate) fn join(open: &mut Vec<(f64, f64)>, z0: f64, z1: f64) {
    let mut lo = z0;
    let mut hi = z1;
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut put = false;
    for k in 0..open.len() {
        let (p, q) = open[k];
        if q < lo - 0.02 {
            out.push((p, q));
        } else if p > hi + 0.02 {
            if !put {
                out.push((lo, hi));
                put = true;
            }
            out.push((p, q));
        } else {
            lo = lo.min(p);
            hi = hi.max(q);
        }
    }
    if !put {
        out.push((lo, hi));
    }
    *open = out;
}

// What one of the world's things is made of, and how much stronger it is than others of its kind. None: it is not to be broken (a
// village's pump and well, a power pole, whatever no edit takes away).
pub fn stuff_of(o: &Obstacle) -> Option<(u8, f64)> {
    let high = o.top - o.z0;
    if o.kind == KIND_LOG {
        return None; // (a felled tree is chopped up by its lengths: survive_break.rs)
    }
    if o.kind == KIND_ROCK {
        return Some((breaking::STONE, breaking::rock_size(o.hu)));
    }
    if o.kind == KIND_CAR {
        return Some((breaking::CAR, 1.0));
    }
    if o.kind == KIND_TRUNK {
        return Some((breaking::TREE, breaking::tree_size(o.hu)));
    }
    if !o.prop {
        return None;
    }
    if crate::carbox::is_sign(o) {
        return Some((breaking::POST, 1.0));
    }
    if crate::carbox::is_table(o) {
        return Some((breaking::PLANKS, 1.0));
    }
    if crate::carbox::is_lamp(o) {
        return Some((breaking::LAMP, 1.0));
    }
    if crate::carbox::is_mesh(o) {
        return Some((breaking::MESH, 1.0));
    }
    if crate::carbox::is_heavy(o) {
        return Some((breaking::SHED, 1.0));
    }
    if !crate::carbox::breaks(o) {
        return None;
    }
    if o.kind == KIND_FENCE {
        return Some((if crate::hedge::is_hedge(o) { breaking::LEAVES } else { breaking::PLANKS }, 1.0));
    }
    Some((if (high - 35.0).abs() < 0.5 { breaking::LEAVES } else { breaking::POST }, 1.0))
}

// The removals that can take this thing out of the picture: which of them it is its obstacle does not say.
pub(crate) fn removals_of(o: &Obstacle) -> &'static [u8] {
    if o.kind == KIND_TRUNK {
        &[edits::TREE]
    } else if o.kind == KIND_ROCK {
        &[edits::ROCK]
    } else if crate::carbox::is_sign(o) {
        &[edits::SIGN]
    } else if crate::carbox::is_table(o) {
        &[edits::TABLE]
    } else if crate::carbox::is_lamp(o) {
        &[edits::LAMP]
    } else if crate::carbox::is_mesh(o) {
        &[edits::FENCE]
    } else if crate::carbox::is_heavy(o) {
        &[edits::SHED]
    } else if o.kind == KIND_POLE {
        &[edits::MAILBOX, edits::BIN, edits::SIGN, edits::SHRUB, edits::HYDRANT, edits::WASHING]
    } else {
        &[edits::FENCE, edits::HEDGE, edits::BENCH]
    }
}

impl World {
    // The first piece of a house's wall that the line from a to b meets.
    pub fn wall_met(&self, a: [f64; 3], b: [f64; 3], glass: bool) -> Option<WallHit> {
        if !self.houses {
            return None;
        }
        let x0 = ((a[0].min(b[0]) - SPAN) / 1000.0).floor() as i32;
        let x1 = ((a[0].max(b[0]) + SPAN) / 1000.0).floor() as i32;
        let y0 = ((a[1].min(b[1]) - SPAN) / 1000.0).floor() as i32;
        let y1 = ((a[1].max(b[1]) + SPAN) / 1000.0).floor() as i32;
        let len = (b[0] - a[0]).abs() + (b[1] - a[1]).abs();
        let mut best: Option<WallHit> = None;
        for cy in y0..(y1 + 1) {
            for cx in x0..(x1 + 1) {
                let i = match self.get(cx, cy) {
                    Some(i) => i,
                    None => continue,
                };
                for k in 0..self.slots[i].open.len() {
                    let h = &self.slots[i].open[k];
                    if (h.cx - a[0]).abs() > h.reach + len || (h.cy - a[1]).abs() > h.reach + len {
                        continue;
                    }
                    if let Some((t, cut, stuff)) = h.piece_met(a, b, glass) {
                        if best.map(|m| t < m.t).unwrap_or(true) {
                            best = Some(WallHit { t: t, slot: i, house: k, cut: cut, stuff: stuff });
                        }
                    }
                }
            }
        }
        best
    }

    // Is there a hole now, where this piece was, that one can walk through: from a step above the floor to over one's head? (The piece of
    // a ground floor; one of an upper floor is no way anyhow.)
    pub fn way_through(&self, slot: usize, house: usize, c: &Cut) -> bool {
        const HEAD: f64 = 58.0;
        let h = &self.slots[slot].open[house];
        let floor = h.floor_z(c.floor);
        let mut top = floor + crate::housewalk::STEP_UP;
        for _n in 0..4 {
            for &(_k, idx) in self.doors.holes_for(h.spec.lcx, h.spec.lcy) {
                let w = &self.doors.holes[idx];
                let q = &w.cut;
                let same = w.left <= 0.0 && q.along_i == c.along_i && (q.t0 - c.t0).abs() < 1.0;
                if same && q.lo.max(c.lo) + 24.0 < q.hi.min(c.hi) && q.z0 <= top + 0.5 && q.z1 > top {
                    top = q.z1;
                }
            }
        }
        top >= floor + HEAD
    }

    // What is left of a piece of a wall of house `h`: 1 whole, 0 a hole.
    pub(crate) fn piece_left(&self, h: &HouseWalk, c: &Cut) -> f64 {
        for &(_k, idx) in self.doors.holes_for(h.spec.lcx, h.spec.lcy) {
            let w = &self.doors.holes[idx];
            if same(&w.cut, c) {
                return w.left.max(0.0);
            }
        }
        1.0
    }

    // Is the piece of wall that was met a hole by now? (The house is made again with it only in the next frame: until then a second pellet of
    // the same shot still meets it.)
    pub fn wall_gone(&self, m: &WallHit) -> bool {
        let s = &self.slots[m.slot].open[m.house].spec;
        self.doors.holes_for(s.lcx, s.lcy).iter().any(|&(_k, idx)| {
            let h = &self.doors.holes[idx];
            h.left <= 0.0 && same(&h.cut, &m.cut)
        })
    }

    // Takes `part` of its strength off the piece of wall that was met. Answers what is left of it, 1 to 0; at 0 it is a hole, and the
    // house is made again with it in this frame or the next. A window goes with the first piece that breaks under or over it.
    pub fn hurt_wall(&mut self, m: &WallHit, part: f64) -> f64 {
        let s = self.slots[m.slot].open[m.house].spec;
        let mut at = None;
        for &(_k, idx) in self.doors.holes_for(s.lcx, s.lcy) {
            if same(&self.doors.holes[idx].cut, &m.cut) {
                at = Some(idx);
                break;
            }
        }
        let n = match at {
            Some(n) => n,
            None => {
                if self.doors.holes.len() >= MOST {
                    return 1.0;
                }
                self.doors.push_hole(WallHole { lot_x: s.lcx, lot_y: s.lcy, cut: m.cut, left: 1.0 })
            }
        };
        let left = self.doors.holes[n].left - part;
        // (so many tenths are a whole, whatever the rounding)
        self.doors.holes[n].left = if left < 1.0e-6 { 0.0 } else { left };
        if self.doors.holes[n].left > 0.0 {
            return left;
        }
        let mut windows: Vec<Cut> = Vec::new();
        {
            let h = &self.slots[m.slot].open[m.house];
            for k in 0..h.cuts.len() {
                let c = h.cuts[k];
                let over = c.hi.min(m.cut.hi) - c.lo.max(m.cut.lo) > 0.5 && c.t1.min(m.cut.t1) - c.t0.max(m.cut.t0) > 0.5;
                if !c.door && c.floor == m.cut.floor && c.along_i == m.cut.along_i && over && !same(&c, &m.cut) {
                    windows.push(c);
                }
            }
        }
        for k in 0..windows.len() {
            let c = windows[k];
            self.doors.retain_holes(|h| h.lot_x != s.lcx || h.lot_y != s.lcy || !same(&h.cut, &c));
            self.doors.push_hole(WallHole { lot_x: s.lcx, lot_y: s.lcy, cut: c, left: 0.0 });
        }
        self.slots[m.slot].stale = true;
        0.0
    }

    // Every wall and roof whole again (a new life).
    pub fn mend_walls(&mut self) {
        for i in 0..self.slots.len() {
            if !self.slots[i].live {
                continue;
            }
            let mut any = false;
            for n in 0..self.doors.holes.len() {
                let h = &self.doors.holes[n];
                // (a closed house shows its holes too, and may be drawn by the chunk next to its lot's)
                let near = (((h.lot_x / 1000.0).floor() as i32) - self.slots[i].cx).abs() <= 1 && (((h.lot_y / 1000.0).floor() as i32) - self.slots[i].cy).abs() <= 1;
                any = any || (h.left <= 0.0 && near);
            }
            for h in self.doors.roofs.iter() {
                any = any || ((h.lot_x / 1000.0).floor() as i32 - self.slots[i].cx).abs() <= 1 && ((h.lot_y / 1000.0).floor() as i32 - self.slots[i].cy).abs() <= 1;
            }
            if any {
                self.slots[i].stale = true;
            }
        }
        self.doors.clear_holes();
        self.doors.roofs.clear();
    }

    // The branching tree whose foot is at (x, y).
    pub fn grown_at(&self, x: f64, y: f64) -> Option<GroveTree> {
        for i in 0..self.slots.len() {
            let s = &self.slots[i];
            let (lx, ly) = (x - (s.cx as f64) * 1000.0, y - (s.cy as f64) * 1000.0);
            if !s.live || lx < -1.0 || ly < -1.0 || lx > 1001.0 || ly > 1001.0 {
                continue;
            }
            for t in s.grove.trees.iter() {
                if (t.x as f64 - lx).abs() < 0.5 && (t.y as f64 - ly).abs() < 0.5 {
                    return Some(*t);
                }
            }
        }
        None
    }

    // The first thing on the way from a to b that can be broken, how far along it is, and what it is made of. Its height does not
    // count, as long as somebody who stands there reaches it: one strikes down at a low fence.
    pub fn thing_met(&self, a: [f64; 3], b: [f64; 3], feet: f64, scratch: &mut Vec<Obstacle>) -> Option<(f64, Obstacle, u8, f64)> {
        let len = ((b[0] - a[0]) * (b[0] - a[0]) + (b[1] - a[1]) * (b[1] - a[1])).sqrt();
        self.obstacles_near((a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5, len * 0.5 + 2.0, scratch);
        let mut best = None;
        let mut near = 1.0;
        for k in 0..scratch.len() {
            let o = scratch[k];
            let (stuff, size) = match stuff_of(&o) {
                Some(s) => s,
                None => continue,
            };
            if o.top < feet + 4.0 || o.z0 > feet + 60.0 {
                continue;
            }
            // flat, and a post a little thicker than it is
            let mut q = o;
            q.z0 = -1.0e6;
            q.top = 1.0e6;
            q.rise = 0.0;
            if !o.is_box() {
                q.hu = o.hu + 5.0;
            }
            let t = crate::collide::sight_enter(&q, a, [b[0] - a[0], b[1] - a[1], 0.0], false);
            // (what one stands in, a shed, is not in front of one)
            if t > 0.0 && t < near {
                near = t;
                best = Some((t, o, stuff, size));
            }
        }
        best
    }
}
