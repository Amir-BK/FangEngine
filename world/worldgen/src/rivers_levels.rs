// worldgen::rivers_levels - rivers.js, second part: the centreline of a piece, the water levels, the lakes (at tree ends and on rivers),
// the stream out of the spawn lake and the brook into it. See rivers.rs.
//
// A level reads the bare land only (the potential and the two waves), never a graded field: a reach stands CUT below the lowest land it
// has passed and never rises downstream.

use crate::organic_rng::{js_cos, js_hypot, js_round, js_sin};
use crate::rivers::{
    ck, class_of_chain, max2, min2, near_spawn, rk, Join, Node, Rivers, BROOK, CHAIN_CAP, CUT, HOLLOW, MEANDER, OMT, PTS, REGION, SAMPLES, SPAWN_REACH, STREAM, WAVE_AMP,
};
use crate::rivers_ground::SpawnLake;
use crate::roads::region_of;

const PI: f64 = 3.141592653589793;

pub const LAKE_RADIUS: [f64; 4] = [400.0, 900.0, 1800.0, 3000.0]; // pond, small, lake, great
pub const GREAT_MAX: f64 = 3800.0;
pub const END_PULL: f64 = 0.3;
pub const LAKE_CUT: f64 = 5.0;
pub const LAKE_ROAD_KEEP: f64 = 420.0;
pub const LAKE_SPAWN_KEEP: f64 = 850.0;
pub const LAKE_RAMP: f64 = 0.12;
pub const LAKE_RAMP_CELLS: usize = 3;
pub const DATA_REACH: i32 = 3;
const HOLLOW_RING: f64 = 2000.0;
const RIVER_LAKE_R: [f64; 5] = [0.0, 0.0, 900.0, 1400.0, 1800.0]; // by class
const RIVER_LAKE_CHANCE: f64 = 0.75;
pub const SPAWN_WATER: f64 = 3000.0;
const SPRING_MIN: f64 = 2400.0;

pub fn lake_kind_name(k: u8) -> &'static str {
    if k == 0 {
        "pond"
    } else if k == 1 {
        "small"
    } else if k == 2 {
        "lake"
    } else {
        "great"
    }
}

// The centreline of a whole reach, cell by cell, and the bare land along it.
pub struct Profile {
    pub pts: Vec<[f64; PTS]>,
    pub bares: Vec<[f64; 13]>,
    pub min: f64,
}

// The lake at a tree end.
#[derive(Clone, Copy)]
pub struct EndLake {
    pub x: f64,
    pub y: f64,
    pub rx: i32,
    pub ry: i32,
    pub kind: u8,
    pub r: f64,
    pub shore: f64,
    pub chain: i32,
    pub wanted: u8,
    pub inflows: i32,
    pub node_x: f64,
    pub node_y: f64,
}

// A lake on a river.
#[derive(Clone, Copy)]
pub struct RiverLake {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub shore: f64,
    pub level: f64,
    pub depth: f64,
    pub cls: u8,
    pub reach: (i32, i32),
    pub cell: usize,
    pub region: (i32, i32),
}

#[derive(Clone)]
pub struct SpawnStream {
    pub cells: Vec<(i32, i32)>,
    pub after: Option<(i32, i32)>,
    pub at: usize,
    pub to: (i32, i32),
    pub to_sea: bool,
    pub first: usize,
    pub lake: Option<SpawnLake>,
    pub x: f64,
    pub y: f64,
    pub gap: f64,
    pub near: f64,
}

// The brook near the spawn: into the spawn lake (`lake`), or to a node below it (`to`).
#[derive(Clone)]
pub struct SpawnBrook {
    pub cells: Vec<(i32, i32)>,
    pub after: Option<(i32, i32)>,
    pub at: usize,
    pub to: Option<(i32, i32)>,
    pub to_sea: bool,
    pub floor: f64,
    pub lake: Option<SpawnLake>,
    pub x: f64,
    pub y: f64,
    pub near: f64,
}

#[derive(Clone, Copy)]
struct Src {
    i: i32,
    j: i32,
    p: f64,
    gap: f64,
}

// FNV-1a over the decimal digits of v.
fn hash_digits(mut h: u32, v: i64) -> u32 {
    let mut u = if v < 0 { -v } else { v };
    if v < 0 {
        h = (h ^ 45).wrapping_mul(16777619);
    }
    let mut d = [0u8; 20];
    let mut n = 0usize;
    loop {
        d[n] = 48 + (u % 10) as u8;
        n += 1;
        u = u / 10;
        if u == 0 {
            break;
        }
    }
    while n > 0 {
        n -= 1;
        h = (h ^ (d[n] as u32)).wrapping_mul(16777619);
    }
    h
}

// +v.toFixed(1) of a positive v: the nearest tenth of the exact value of the double, halves up.
fn tenth(v: f64) -> f64 {
    let a = 8.0 * v;
    let b = 2.0 * v;
    let hi = a + b;
    let lo = b - (hi - a); // 10 v = hi + lo exactly
    let mut n = hi.floor();
    let mut frac = hi - n;
    if frac == 0.0 && lo < 0.0 {
        n -= 1.0;
        frac = 1.0;
    }
    if (frac - 0.5) + lo >= 0.0 {
        n += 1.0;
    }
    n / 10.0
}

// The points of one piece.
pub fn point_x(p: &[f64; PTS], q: usize) -> f64 {
    p[2 * q]
}
pub fn point_y(p: &[f64; PTS], q: usize) -> f64 {
    p[2 * q + 1]
}

impl Rivers {
    // ---- the centreline of one piece: the cell, the cell before and the cell after, and nothing else ----

    // A quadratic B-spline whose control points are the cell centres: from the midpoint with the cell before to the midpoint with the cell
    // after (the cell centre at an open end). The meander is 0 in value and slope at both ends.
    pub fn piece_geometry(&self, i: i32, j: i32, prev: Option<(i32, i32)>, next: Option<(i32, i32)>, cls: u8, taper: f64) -> [f64; PTS] {
        let cx = (i as f64) * OMT;
        let cy = (j as f64) * OMT;
        let s = match prev {
            Some(p) => (((p.0 + i) as f64) * OMT / 2.0, ((p.1 + j) as f64) * OMT / 2.0),
            None => (cx, cy),
        };
        let e = match next {
            Some(p) => (((p.0 + i) as f64) * OMT / 2.0, ((p.1 + j) as f64) * OMT / 2.0),
            None => (cx, cy),
        };
        let ctl = if prev.is_none() || next.is_none() { ((s.0 + e.0) / 2.0, (s.1 + e.1) / 2.0) } else { (cx, cy) };
        let mut h: u32 = 2166136261;
        h = hash_digits(h, match prev {
            Some(p) => ck(p.0, p.1) as i64,
            None => -1,
        });
        h = (h ^ 62).wrapping_mul(16777619);
        let tk = hash_digits(h, match next {
            Some(p) => ck(p.0, p.1) as i64,
            None => -1,
        });
        let amp = MEANDER[cls as usize] * taper;
        let a1 = self.rnd(41, ck(i, j) as u32, tk) * 2.0 - 1.0;
        let a2 = self.rnd(42, ck(i, j) as u32, tk) * 2.0 - 1.0;
        let mut base = [(0.0f64, 0.0f64); 13];
        for k in 0..(SAMPLES + 1) {
            let t = (k as f64) / (SAMPLES as f64);
            let u = 1.0 - t;
            base[k] = (u * u * s.0 + 2.0 * u * t * ctl.0 + t * t * e.0, u * u * s.1 + 2.0 * u * t * ctl.1 + t * t * e.1);
        }
        let mut pts = [0.0f64; PTS];
        for k in 0..(SAMPLES + 1) {
            let t = (k as f64) / (SAMPLES as f64);
            let p = base[k];
            let q0 = base[if k == 0 { 0 } else { k - 1 }];
            let q1 = base[if k == SAMPLES { SAMPLES } else { k + 1 }];
            let mut tx = q1.0 - q0.0;
            let mut ty = q1.1 - q0.1;
            let mut len = js_hypot(tx, ty);
            if len == 0.0 {
                len = 1.0;
            }
            tx /= len;
            ty /= len;
            let sn = js_sin(PI * t);
            let s2 = sn * sn;
            let off = amp * max2(-1.0, min2(1.0, a1 * s2 + 0.6 * a2 * js_sin(2.0 * PI * t) * s2));
            pts[2 * k] = p.0 - ty * off;
            pts[2 * k + 1] = p.1 + tx * off;
        }
        pts
    }

    // 0 on a road cell, a half beside one.
    pub fn taper_of(&mut self, i: i32, j: i32, prev: Option<(i32, i32)>, next: Option<(i32, i32)>) -> f64 {
        if self.ground.is_road(i, j) {
            return 0.0;
        }
        let before = match prev {
            Some(p) => self.ground.is_road(p.0, p.1),
            None => false,
        };
        if before {
            return 0.5;
        }
        let after = match next {
            Some(p) => self.ground.is_road(p.0, p.1),
            None => false,
        };
        if after { 0.5 } else { 1.0 }
    }

    // ---- levels ----

    // The centreline of a whole reach and the bare land at each of its points.
    pub fn profile(&mut self, rx: i32, ry: i32) -> Option<usize> {
        let key = rk(rx, ry);
        if let Some(v) = self.profile_at.get(key) {
            return if v == 0 { None } else { Some(v as usize - 1) };
        }
        let r = self.reach(rx, ry);
        let cells = self.reaches[r].cells.clone();
        let after = self.reaches[r].after;
        if cells.len() == 0 {
            self.profile_at.set(key, 0);
            return None;
        }
        let cls_at = self.reaches[r].cls_at.clone();
        let last = cells.len() - 1;
        let mut out = Profile { pts: Vec::new(), bares: Vec::new(), min: f64::INFINITY };
        for k in 0..cells.len() {
            let (i, j) = cells[k];
            let prev = if k == 0 { None } else { Some(cells[k - 1]) };
            let next = if k == last { after } else { Some(cells[k + 1]) };
            let taper = self.taper_of(i, j, prev, next);
            let p = self.piece_geometry(i, j, prev, next, cls_at[k], taper);
            let mut b = [0.0f64; 13];
            for q in 0..(SAMPLES + 1) {
                b[q] = self.bare(p[2 * q], p[2 * q + 1]);
                if b[q] < out.min {
                    out.min = b[q];
                }
            }
            out.pts.push(p);
            out.bares.push(b);
        }
        self.profiles.push(out);
        self.profile_at.set(key, self.profiles.len() as u32);
        Some(self.profiles.len() - 1)
    }

    // The lowest bare land along a reach, cheaply: at each cell's middle and at the midpoint with the next cell.
    pub fn reach_min(&mut self, rx: i32, ry: i32) -> f64 {
        let key = rk(rx, ry);
        if let Some(v) = self.min_memo.get(key) {
            return v;
        }
        let r = self.reach(rx, ry);
        let c = self.reaches[r].cells.clone();
        let after = self.reaches[r].after;
        let mut m = f64::INFINITY;
        for k in 0..c.len() {
            let (i, j) = c[k];
            let prev = if k == 0 { None } else { Some(c[k - 1]) };
            let next = if k + 1 < c.len() { Some(c[k + 1]) } else { after };
            let s = match prev {
                Some(p) => (((p.0 + i) as f64) / 2.0, ((p.1 + j) as f64) / 2.0),
                None => (i as f64, j as f64),
            };
            let e = match next {
                Some(p) => (((p.0 + i) as f64) / 2.0, ((p.1 + j) as f64) / 2.0),
                None => (i as f64, j as f64),
            };
            m = min2(m, self.bare(((s.0 + 2.0 * (i as f64) + e.0) / 4.0) * OMT, ((s.1 + 2.0 * (j as f64) + e.1) / 4.0) * OMT));
            if next.is_some() {
                m = min2(m, self.bare(e.0 * OMT, e.1 * OMT));
            }
        }
        self.min_memo.set(key, m);
        m
    }

    // The class whose cut a node takes: its outflow's, or at a tree end the class its inflows would give a reach.
    fn node_cls(&mut self, rx: i32, ry: i32) -> u8 {
        let r = self.reach(rx, ry);
        if self.reaches[r].cells.len() > 0 { self.reaches[r].cls } else { class_of_chain(self.reaches[r].chain) }
    }

    pub fn inflows_of(&mut self, rx: i32, ry: i32) -> Vec<(i32, i32)> {
        let links = self.links(rx, ry);
        let mut out: Vec<(i32, i32)> = Vec::new();
        for q in 0..links.len() {
            let (x, y) = links[q];
            if let Some(u) = self.flow(x, y) {
                if u.rx == rx && u.ry == ry {
                    out.push((x, y));
                }
            }
        }
        out
    }

    // A node's own bound: the bare land at the node less its cut; the lowest bare land along each inflow less that inflow's cut; at a tree
    // end, the bare land round the lake's shore less LAKE_CUT. The sea is 0.
    fn own_level(&mut self, rx: i32, ry: i32) -> f64 {
        let key = rk(rx, ry);
        if let Some(v) = self.own_memo.get(key) {
            return v;
        }
        let a = self.node(rx, ry);
        let mut v;
        if a.sea {
            v = 0.0;
        } else {
            let cls = self.node_cls(rx, ry);
            v = self.bare(a.x, a.y) - CUT[cls as usize];
            let inflows = self.inflows_of(rx, ry);
            for q in 0..inflows.len() {
                let (x, y) = inflows[q];
                let m = self.reach_min(x, y);
                if m < f64::INFINITY {
                    let r = self.reach(x, y);
                    v = min2(v, m - CUT[self.reaches[r].cls as usize]);
                }
            }
            // the stream out of the spawn lake counts as an inflow too
            if near_spawn(rx, ry) {
                let joins_here = match self.spawn_stream() {
                    Some(s) => s.to == (rx, ry) && s.at == 0,
                    None => false,
                };
                if joins_here {
                    v = min2(v, self.spawn_min() - CUT[STREAM as usize]);
                }
            }
            if let Some(lk) = self.lake_at(rx, ry) {
                for s in 0..16 {
                    let ang = (s as f64) * PI / 8.0;
                    v = min2(v, self.bare(lk.x + js_cos(ang) * lk.shore, lk.y + js_sin(ang) * lk.shore) - LAKE_CUT);
                }
            }
        }
        self.own_memo.set(key, v);
        v
    }

    // Level of a node: its own bound, never above the level of anything that flows into it (CHAIN_CAP nodes back), never below 0.
    pub fn level_to(&mut self, rx: i32, ry: i32, depth: i32) -> f64 {
        let key = rk(rx, ry) * 16 + depth as u64;
        if let Some(v) = self.level_memo.get(key) {
            return v;
        }
        let mut v = self.own_level(rx, ry);
        if depth > 0 {
            let inflows = self.inflows_of(rx, ry);
            for q in 0..inflows.len() {
                v = min2(v, self.level_to(inflows[q].0, inflows[q].1, depth - 1));
            }
        }
        v = if v > 0.0 { v } else { 0.0 };
        self.level_memo.set(key, v);
        v
    }

    pub fn level(&mut self, rx: i32, ry: i32) -> f64 {
        self.level_to(rx, ry, CHAIN_CAP)
    }

    // The level along a reach, per cell and sample. A reach with a lake on it comes down to the lake's level before the lake's circle.
    pub fn reach_levels(&mut self, rx: i32, ry: i32) -> Option<usize> {
        let key = rk(rx, ry);
        if let Some(v) = self.reach_level_at.get(key) {
            return if v == 0 { None } else { Some(v as usize - 1) };
        }
        let mut out = self.raw_levels(rx, ry);
        if let Some(at) = out {
            if let Some(l) = self.river_lake_of(rx, ry) {
                let kept = match self.river_lakes_in(l.region.0, l.region.1) {
                    Some(k) => k.reach == (rx, ry),
                    None => false,
                };
                if kept {
                    if let Some(pr) = self.profile(rx, ry) {
                        let mut lv = self.levels[at].clone();
                        for k in 0..lv.len() {
                            let away = if k > l.cell { k - l.cell } else { l.cell - k };
                            if away > LAKE_RAMP_CELLS {
                                continue;
                            }
                            let p = self.profiles[pr].pts[k];
                            for q in 0..(SAMPLES + 1) {
                                lv[k][q] = min2(lv[k][q], l.level + max2(0.0, js_hypot(p[2 * q] - l.x, p[2 * q + 1] - l.y) - l.r) * LAKE_RAMP);
                            }
                        }
                        self.levels.push(lv);
                        out = Some(self.levels.len() - 1);
                    }
                }
            }
        }
        self.reach_level_at.set(key, match out {
            Some(i) => i as u32 + 1,
            None => 0,
        });
        out
    }

    // Two inflows of one node that meet before it share their last cells: each comes down to the lower level by the first shared cell.
    pub fn raw_levels(&mut self, rx: i32, ry: i32) -> Option<usize> {
        let key = rk(rx, ry);
        if let Some(v) = self.merge_at.get(key) {
            return if v == 0 { None } else { Some(v as usize - 1) };
        }
        let mut out = self.base_levels(rx, ry);
        let r = self.reach(rx, ry);
        if let Some(at) = out {
            if !self.reaches[r].to_sea {
                let cells = self.reaches[r].cells.clone();
                let to = self.reaches[r].to;
                let mid = SAMPLES >> 1;
                let none = usize::MAX;
                let mut km = none;
                let mut lvm = f64::INFINITY;
                let arr = self.arrivals(to.0, to.1);
                for q in 0..arr.len() {
                    let v = arr[q];
                    if v.at != 0 || v.spawn || (v.rx == rx && v.ry == ry) {
                        continue;
                    }
                    let u = self.reach(v.rx, v.ry);
                    let ul = match self.base_levels(v.rx, v.ry) {
                        Some(l) => l,
                        None => continue,
                    };
                    let ucells = self.reaches[u].cells.clone();
                    for k in 0..(ucells.len() - 1) {
                        let mut m = none;
                        for c in 0..cells.len() {
                            if cells[c] == ucells[k] {
                                m = c;
                            }
                        }
                        if m != none && m < cells.len() - 1 {
                            if m < km {
                                km = m;
                            }
                            lvm = min2(lvm, min2(self.levels[ul][k][mid], self.levels[at][m][mid]));
                            break;
                        }
                    }
                }
                if km != none {
                    if let Some(pr) = self.profile(rx, ry) {
                        let mut capped = self.levels[at].clone();
                        let mut s = 0.0;
                        let mut px = self.profiles[pr].pts[km][2 * mid];
                        let mut py = self.profiles[pr].pts[km][2 * mid + 1];
                        let mut k = km as i64;
                        while k >= 0 {
                            let p = self.profiles[pr].pts[k as usize];
                            let mut q = if k as usize == km { mid as i64 } else { SAMPLES as i64 };
                            while q >= 0 {
                                let x = p[2 * q as usize];
                                let y = p[2 * q as usize + 1];
                                s += js_hypot(x - px, y - py);
                                px = x;
                                py = y;
                                capped[k as usize][q as usize] = min2(capped[k as usize][q as usize], lvm + s * LAKE_RAMP);
                                q -= 1;
                            }
                            k -= 1;
                        }
                        for k in km..capped.len() {
                            let from = if k == km { mid } else { 0 };
                            for q in from..(SAMPLES + 1) {
                                capped[k][q] = min2(capped[k][q], lvm);
                            }
                        }
                        self.levels.push(capped);
                        out = Some(self.levels.len() - 1);
                    }
                }
            }
        }
        self.merge_at.set(key, match out {
            Some(i) => i as u32 + 1,
            None => 0,
        });
        out
    }

    // The running minimum of (bare land - cut) from the upstream node's level, never below the downstream node's.
    fn base_levels(&mut self, rx: i32, ry: i32) -> Option<usize> {
        let key = rk(rx, ry);
        if let Some(v) = self.base_at.get(key) {
            return if v == 0 { None } else { Some(v as usize - 1) };
        }
        let r = self.reach(rx, ry);
        let mut out = None;
        if let Some(pr) = self.profile(rx, ry) {
            let to = self.reaches[r].to;
            let to_sea = self.reaches[r].to_sea;
            let join_at = self.reaches[r].join_at;
            let cls_at = self.reaches[r].cls_at.clone();
            let top = self.level(rx, ry);
            let n = self.profiles[pr].bares.len();
            let last = n - 1;
            let mut run = top;
            // a reach that joins its target's outflow comes down to that outflow's level at the join cell
            let floor = if join_at > 0 { min2(self.level(to.0, to.1), self.join_level(to.0, to.1, join_at)) } else { self.level(to.0, to.1) };
            let lk = if to_sea || join_at > 0 { None } else { self.lake_at(to.0, to.1) };
            // without a lake the reach still comes down to where it ends (the distance left along its own centreline)
            let mut rem = vec![[0.0f64; 13]; n];
            if lk.is_none() {
                let mut s = 0.0;
                let mut px = 0.0;
                let mut py = 0.0;
                let mut first = true;
                let mut k = last as i64;
                while k >= 0 {
                    let p = self.profiles[pr].pts[k as usize];
                    let mut q = SAMPLES as i64;
                    while q >= 0 {
                        let x = p[2 * q as usize];
                        let y = p[2 * q as usize + 1];
                        if !first {
                            s += js_hypot(x - px, y - py);
                        }
                        first = false;
                        px = x;
                        py = y;
                        rem[k as usize][q as usize] = s;
                        q -= 1;
                    }
                    k -= 1;
                }
            }
            let mut levels = vec![[0.0f64; 13]; n];
            for k in 0..n {
                let b = self.profiles[pr].bares[k];
                let p = self.profiles[pr].pts[k];
                let cut = CUT[cls_at[k] as usize];
                for q in 0..(SAMPLES + 1) {
                    run = min2(run, b[q] - cut);
                    if let Some(l) = lk {
                        run = min2(run, floor + max2(0.0, js_hypot(p[2 * q] - l.x, p[2 * q + 1] - l.y) - l.r) * LAKE_RAMP);
                    } else {
                        run = min2(run, floor + rem[k][q] * LAKE_RAMP);
                    }
                    // with a lake the ramp brings it down (to the floor inside the circle)
                    levels[k][q] = if k == last && !to_sea && lk.is_none() { floor } else { max2(floor, run) };
                }
            }
            self.levels.push(levels);
            out = Some(self.levels.len() - 1);
        }
        self.base_at.set(key, match out {
            Some(i) => i as u32 + 1,
            None => 0,
        });
        out
    }

    // The level of node b's outflow at its cell `at` (the middle sample), or b's level where its reach no longer draws that cell.
    fn join_level(&mut self, rx: i32, ry: i32, at: usize) -> f64 {
        if let Some(lv) = self.raw_levels(rx, ry) {
            if at < self.levels[lv].len() {
                return self.levels[lv][at][SAMPLES >> 1];
            }
        }
        self.level(rx, ry)
    }

    // ---- the lake at a tree end ----

    // No road centreline within reach of (x, y).
    fn road_clear(&mut self, x: f64, y: f64, reach: f64) -> bool {
        let n = (reach / OMT).ceil() as i32 + 1;
        let ci = js_round(x / OMT) as i32;
        let cj = js_round(y / OMT) as i32;
        for j in (cj - n)..(cj + n + 1) {
            for i in (ci - n)..(ci + n + 1) {
                if !self.ground.is_road(i, j) {
                    continue;
                }
                if js_hypot((i as f64) * OMT - x, (j as f64) * OMT - y) < reach {
                    return false;
                }
                for d in 0..2 {
                    let di = if d == 0 { 1 } else { 0 };
                    let dj = 1 - di;
                    if self.ground.is_road(i + di, j + dj) {
                        let ax = (i as f64) * OMT;
                        let ay = (j as f64) * OMT;
                        let bx = ax + (di as f64) * OMT;
                        let by = ay + (dj as f64) * OMT;
                        let t = max2(0.0, min2(1.0, ((x - ax) * (bx - ax) + (y - ay) * (by - ay)) / (OMT * OMT)));
                        if js_hypot(ax + t * (bx - ax) - x, ay + t * (by - ay) - y) < reach {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }

    fn town_clear(&mut self, x: f64, y: f64, reach: f64) -> bool {
        let n = (reach / OMT).ceil() as i32 + 1;
        let ci = js_round(x / OMT) as i32;
        let cj = js_round(y / OMT) as i32;
        for j in (cj - n)..(cj + n + 1) {
            for i in (ci - n)..(ci + n + 1) {
                if js_hypot(max2(0.0, ((i as f64) * OMT - x).abs() - OMT / 2.0), max2(0.0, ((j as f64) * OMT - y).abs() - OMT / 2.0)) < reach && self.ground.in_footprint(i, j) {
                    return false;
                }
            }
        }
        true
    }

    pub fn lake_at(&mut self, rx: i32, ry: i32) -> Option<EndLake> {
        let key = rk(rx, ry);
        if let Some(at) = self.end_lake_at.get(key) {
            return self.end_lakes[at as usize];
        }
        let r = self.reach(rx, ry);
        let a: Node = self.reaches[r].node;
        let chain = self.reaches[r].chain;
        let mut out: Option<EndLake> = None;
        if let Some(end) = self.reaches[r].end {
            // the centre may move toward the region's centre (or 8 compass ways) by up to END_PULL of the radius, so a large lake fits; in a
            // river town a tree-end lake may stand in the footprint
            let cx0 = ((rx as f64) + 0.5) * REGION;
            let cy0 = ((ry as f64) + 0.5) * REGION;
            let to_c = js_hypot(cx0 - a.x, cy0 - a.y);
            let want = end.radius;
            let top = end.kind as usize;
            let mut rad = want;
            while rad >= 300.0 && out.is_none() {
                for dir in -1..8 {
                    let d = END_PULL * rad;
                    let ux = if dir < 0 { if to_c != 0.0 { (cx0 - a.x) / to_c } else { 0.0 } } else { js_cos((dir as f64) * PI / 4.0) };
                    let uy = if dir < 0 { if to_c != 0.0 { (cy0 - a.y) / to_c } else { 0.0 } } else { js_sin((dir as f64) * PI / 4.0) };
                    let step = if dir < 0 { min2(d, to_c) } else { d };
                    let x = a.x + ux * step;
                    let y = a.y + uy * step;
                    let edge = min2(min2(x - (rx as f64) * REGION, ((rx + 1) as f64) * REGION - x), min2(y - (ry as f64) * REGION, ((ry + 1) as f64) * REGION - y));
                    if edge < rad {
                        continue;
                    }
                    let fits = js_hypot(x, y) > rad + LAKE_SPAWN_KEEP
                        && self.road_clear(x, y, rad + LAKE_ROAD_KEEP)
                        && (self.town_clear(x, y, rad) || (self.ground.in_footprint(a.i, a.j) && self.river_town(region_of(a.i), region_of(a.j))));
                    if !fits {
                        continue;
                    }
                    let mut k = top;
                    while k > 0 && rad < LAKE_RADIUS[k] * 0.75 {
                        k -= 1;
                    }
                    out = Some(EndLake {
                        x: x,
                        y: y,
                        rx: rx,
                        ry: ry,
                        kind: k as u8,
                        r: rad,
                        shore: max2(60.0, (rad - 200.0) * 0.92),
                        chain: chain,
                        wanted: end.kind,
                        inflows: end.inflows,
                        node_x: a.x,
                        node_y: a.y,
                    });
                    break;
                }
                rad = if rad > 300.0 && rad * 0.9 < 300.0 { 300.0 } else { rad * 0.9 };
            }
        }
        self.end_lake_at.set(key, self.end_lakes.len() as u32);
        self.end_lakes.push(out);
        out
    }

    // ---- the stream out of the spawn lake ----

    pub fn spawn_stream(&mut self) -> Option<SpawnStream> {
        if self.spawn_stream_state != 0 {
            return self.spawn_stream_value.clone();
        }
        self.spawn_stream_state = 1; // being made: asked again meanwhile, there is none yet
        let out = self.make_spawn_stream();
        self.spawn_stream_state = 2;
        self.spawn_stream_value = out;
        self.spawn_stream_value.clone()
    }

    fn make_spawn_stream(&mut self) -> Option<SpawnStream> {
        let lake = self.spawn_lake();
        let (cx, cy, r0) = match lake {
            Some(l) => (l.x, l.y, l.r * 0.8),
            None => (0.0, 0.0, 450.0),
        };
        let ci = js_round(cx / OMT) as i32;
        let cj = js_round(cy / OMT) as i32;
        let n = (r0 / OMT).ceil() as i32 + 16;
        let mut srcs: Vec<Src> = Vec::new();
        for j in (cj - n)..(cj + n + 1) {
            for i in (ci - n)..(ci + n + 1) {
                let x = (i as f64) * OMT;
                let y = (j as f64) * OMT;
                let gap = max2(0.0, js_hypot(x - cx, y - cy) - r0);
                if gap <= 16.0 * OMT && !self.ground.is_road(i, j) && !self.spawn_kept(i, j) && !self.ground.is_civic(i, j) {
                    let p = self.drain(x, y) * min2(1.0, max2(0.0, self.coast.distance(x, y)) / crate::rivers::COAST_RAMP);
                    srcs.push(Src { i: i, j: j, p: p, gap: gap });
                }
            }
        }
        let mut near = f64::INFINITY;
        for q in 0..srcs.len() {
            near = min2(near, srcs[q].gap);
        }
        if srcs.len() == 0 {
            near = 0.0;
        }
        let mut near_ones: Vec<Src> = Vec::new();
        for q in 0..srcs.len() {
            let s = srcs[q];
            if s.gap <= near + OMT {
                let mut at = near_ones.len();
                near_ones.push(s);
                while at > 0 && (s.p < near_ones[at - 1].p || (s.p == near_ones[at - 1].p && (s.i < near_ones[at - 1].i || (s.i == near_ones[at - 1].i && s.j < near_ones[at - 1].j)))) {
                    near_ones[at] = near_ones[at - 1];
                    at -= 1;
                }
                near_ones[at] = s;
            }
        }
        // the lake's own centre cell first, so the stream leaves from the shore
        if lake.is_some() {
            let mut c0 = 0;
            for q in 0..near_ones.len() {
                if near_ones[q].i == ci && near_ones[q].j == cj {
                    c0 = q;
                    break;
                }
            }
            if c0 > 0 {
                let s = near_ones[c0];
                let mut at = c0;
                while at > 0 {
                    near_ones[at] = near_ones[at - 1];
                    at -= 1;
                }
                near_ones[0] = s;
            }
        }
        // of the lower live nodes within 3 regions with a legal path, the stream goes to the one whose path passes nearest the spawn
        // clearing, when that passes within SPAWN_WATER of the origin; else to the nearest
        let mut best: Option<SpawnStream> = None;
        let tries = if near_ones.len() < 6 { near_ones.len() } else { 6 };
        for q in 0..tries {
            let s = near_ones[q];
            let sx = (s.i as f64) * OMT;
            let sy = (s.j as f64) * OMT;
            let cand = self.lower_nodes(sx, sy, s.p);
            for c in 0..cand.len() {
                let b = cand[c];
                let t = self.tree(b.i, b.j, b.rx, b.ry, Some((s.i, s.j)));
                let pth = match self.path_from(s.i, s.j, t) {
                    Some(p) => p,
                    None => continue,
                };
                let cells = self.paths[pth].cells.clone();
                let mut first = 0usize;
                if let Some(l) = lake {
                    while first + 2 < cells.len() && js_hypot((cells[first + 1].0 as f64) * OMT - l.x, (cells[first + 1].1 as f64) * OMT - l.y) < l.r * 0.6 {
                        first += 1;
                    }
                }
                let j: Join = self.join_path(&cells, &b);
                let mut close = f64::INFINITY;
                for k in first..j.cells.len() {
                    close = min2(close, js_hypot((j.cells[k].0 as f64) * OMT, (j.cells[k].1 as f64) * OMT));
                }
                let at_first = if first < j.cells.len() - 1 { first } else { j.cells.len() - 1 };
                let v = SpawnStream { cells: j.cells, after: j.after, at: j.at, to: (b.rx, b.ry), to_sea: b.sea, first: at_first, lake: lake, x: sx, y: sy, gap: js_round(s.gap), near: close };
                let better = match &best {
                    None => true,
                    Some(o) => close <= SPAWN_WATER && (o.near > SPAWN_WATER || close < o.near),
                };
                if better {
                    best = Some(v);
                }
            }
            if best.is_some() {
                break;
            }
        }
        best
    }

    // The live nodes of the regions within SPAWN_REACH of the spawn that lie lower than p, the nearest to (sx, sy) first.
    fn lower_nodes(&mut self, sx: f64, sy: f64, p: f64) -> Vec<Node> {
        let mut cand: Vec<Node> = Vec::new();
        for ry in -SPAWN_REACH..SPAWN_REACH {
            for rx in -SPAWN_REACH..SPAWN_REACH {
                let b = self.node(rx, ry);
                if !b.lost && !b.sea && b.p < p {
                    push_nearest(&mut cand, b, sx, sy);
                }
            }
        }
        cand
    }

    // The lowest bare land along the drawn spawn stream.
    pub fn spawn_min(&mut self) -> f64 {
        if let Some(v) = self.spawn_min_value {
            return v;
        }
        let mut m = f64::INFINITY;
        if let Some(s) = self.spawn_stream() {
            for k in s.first..s.cells.len() {
                let (i, j) = s.cells[k];
                let nx = if k + 1 < s.cells.len() { Some(s.cells[k + 1]) } else { s.after };
                m = min2(m, self.bare((i as f64) * OMT, (j as f64) * OMT));
                if let Some(n) = nx {
                    m = min2(m, self.bare(((i + n.0) as f64) * OMT / 2.0, ((j + n.1) as f64) * OMT / 2.0));
                }
            }
        }
        self.spawn_min_value = Some(m);
        m
    }

    // Levels of the stream per cell and sample, from the spawn lake's level (or the spring) down to where it joins.
    pub fn spawn_levels(&mut self) -> bool {
        if self.spawn_levels_value.len() > 0 {
            return true;
        }
        let s = match self.spawn_stream() {
            Some(s) => s,
            None => return false,
        };
        let mut run = if s.lake.is_some() { self.spawn_lake_level() } else { f64::INFINITY };
        let floor = if s.at > 0 { min2(self.level(s.to.0, s.to.1), self.join_level(s.to.0, s.to.1, s.at)) } else { self.level(s.to.0, s.to.1) };
        let last = s.cells.len() - 1;
        let mut out: Vec<[f64; 13]> = Vec::new();
        for k in 0..s.cells.len() {
            let (i, j) = s.cells[k];
            let prev = if k == 0 { None } else { Some(s.cells[k - 1]) };
            let next = if k == last { s.after } else { Some(s.cells[k + 1]) };
            let pts = self.piece_geometry(i, j, prev, next, STREAM, 1.0);
            let mut lv = [0.0f64; 13];
            for q in 0..(SAMPLES + 1) {
                run = min2(run, self.bare(pts[2 * q], pts[2 * q + 1]) - CUT[STREAM as usize]);
                lv[q] = max2(floor, run);
            }
            out.push(lv);
        }
        self.spawn_levels_value = out;
        true
    }

    // The spawn lake's level: LAKE_CUT below the lowest bare land on 32 points of its shore.
    pub fn spawn_lake_level(&mut self) -> f64 {
        if let Some(v) = self.spawn_lake_level_value {
            return v;
        }
        let l = match self.spawn_lake() {
            Some(l) => l,
            None => return 0.0,
        };
        let shore = max2(60.0, (l.r - 200.0) * 0.92);
        let mut v = f64::INFINITY;
        for s in 0..32 {
            let a = (s as f64) * PI / 16.0;
            v = min2(v, self.bare(l.x + js_cos(a) * shore, l.y + js_sin(a) * shore));
        }
        let d = v - LAKE_CUT;
        let out = if d > 0.0 { d } else { 0.0 };
        self.spawn_lake_level_value = Some(out);
        out
    }

    // ---- the brook near the spawn: where the stream out of the spawn lake passes no nearer than SPAWN_WATER ----

    pub fn spawn_brook(&mut self) -> Option<SpawnBrook> {
        if self.brook_state != 0 {
            return self.brook_value.clone();
        }
        self.brook_state = 1;
        let out = self.make_spawn_brook();
        self.brook_state = 2;
        self.brook_value = out;
        self.brook_value.clone()
    }

    // The lowest bare land at the cells 0 ..< count, those within the circle of `skip` left out.
    fn low_on(&mut self, cells: &Vec<(i32, i32)>, count: usize, skip: Option<SpawnLake>) -> f64 {
        let mut low = f64::INFINITY;
        for k in 0..count {
            let x = (cells[k].0 as f64) * OMT;
            let y = (cells[k].1 as f64) * OMT;
            let inside = match skip {
                Some(l) => js_hypot(x - l.x, y - l.y) <= l.r,
                None => false,
            };
            if !inside {
                low = min2(low, self.bare(x, y));
            }
        }
        low
    }

    fn make_spawn_brook(&mut self) -> Option<SpawnBrook> {
        let stream = self.spawn_stream();
        let lake = match self.spawn_lake() {
            Some(l) => l,
            None => return None,
        };
        if let Some(s) = &stream {
            if s.near <= SPAWN_WATER {
                return None;
            }
        }
        let root_i = js_round(lake.x / OMT) as i32;
        let root_j = js_round(lake.y / OMT) as i32;
        let root_rx = ((root_i as f64) * OMT / REGION).floor() as i32;
        let root_ry = ((root_j as f64) * OMT / REGION).floor() as i32;
        let n = (SPAWN_WATER / OMT).ceil() as i32;
        let mut srcs: Vec<Src> = Vec::new();
        for j in -n..(n + 1) {
            for i in -n..(n + 1) {
                let x = (i as f64) * OMT;
                let y = (j as f64) * OMT;
                let d = js_hypot(x, y);
                if d > SPAWN_WATER || d < SPRING_MIN || self.spawn_kept(i, j) || self.ground.is_road(i, j) || self.ground.is_civic(i, j) {
                    continue;
                }
                srcs.push(Src { i: i, j: j, p: js_hypot(x - lake.x, y - lake.y), gap: 0.0 });
            }
        }
        sort_srcs(&mut srcs);
        let floor = self.spawn_lake_level();
        // never above its banks: outside the lake's circle the land along it stands the brook's cut above the level it ends at
        let tries = if srcs.len() < 24 { srcs.len() } else { 24 };
        for q in 0..tries {
            let src = srcs[q];
            let t = self.tree(root_i, root_j, root_rx, root_ry, Some((src.i, src.j)));
            let pth = match self.path_from(src.i, src.j, t) {
                Some(p) => p,
                None => continue,
            };
            let cells = self.paths[pth].cells.clone();
            let mut last = cells.len() - 1; // stop at the first cell well inside the lake
            for k in 1..cells.len() {
                if js_hypot((cells[k].0 as f64) * OMT - lake.x, (cells[k].1 as f64) * OMT - lake.y) < lake.r * 0.6 {
                    last = k;
                    break;
                }
            }
            if self.low_on(&cells, last + 1, Some(lake)) < floor + CUT[BROOK as usize] {
                continue;
            }
            let mut kept: Vec<(i32, i32)> = Vec::new();
            for k in 0..(last + 1) {
                kept.push(cells[k]);
            }
            let x = (src.i as f64) * OMT;
            let y = (src.j as f64) * OMT;
            let b = SpawnBrook { cells: kept, after: None, at: 0, to: None, to_sea: false, floor: 0.0, lake: Some(lake), x: x, y: y, near: js_hypot(x, y) };
            if !self.brook_banked(&b) {
                continue;
            }
            return Some(b);
        }
        // the land round the spawn lies lower than the lake: the brook runs from the spring nearest the origin to the nearest lower live node
        for q in 0..srcs.len() {
            srcs[q].p = js_hypot(srcs[q].i as f64, srcs[q].j as f64);
        }
        sort_srcs(&mut srcs);
        let tries = if srcs.len() < 6 { srcs.len() } else { 6 };
        for q in 0..tries {
            let src = srcs[q];
            let sx = (src.i as f64) * OMT;
            let sy = (src.j as f64) * OMT;
            let top = self.bare(sx, sy) - CUT[BROOK as usize];
            let mut cand: Vec<Node> = Vec::new();
            for ry in -SPAWN_REACH..SPAWN_REACH {
                for rx in -SPAWN_REACH..SPAWN_REACH {
                    let b = self.node(rx, ry);
                    if !b.lost && !b.sea && self.level(rx, ry) < top {
                        push_nearest(&mut cand, b, sx, sy);
                    }
                }
            }
            let most = if cand.len() < 6 { cand.len() } else { 6 };
            for c in 0..most {
                let b = cand[c];
                let t = self.tree(b.i, b.j, b.rx, b.ry, Some((src.i, src.j)));
                let pth = match self.path_from(src.i, src.j, t) {
                    Some(p) => p,
                    None => continue,
                };
                let cells = self.paths[pth].cells.clone();
                let j = self.join_path(&cells, &b);
                let to = if j.at > 0 { min2(self.level(b.rx, b.ry), self.join_level(b.rx, b.ry, j.at)) } else { self.level(b.rx, b.ry) };
                let count = if j.cells.len() < 1 { 0 } else { j.cells.len() - 1 };
                if self.low_on(&j.cells, count, None) < self.level(b.rx, b.ry) + CUT[BROOK as usize] {
                    continue;
                }
                let v = SpawnBrook { cells: j.cells, after: j.after, at: j.at, to: Some((b.rx, b.ry)), to_sea: b.sea, floor: to, lake: None, x: sx, y: sy, near: js_hypot(sx, sy) };
                if !self.brook_banked(&v) {
                    continue;
                }
                return Some(v);
            }
        }
        None
    }

    // Every sample outside the lake's circle (and before the node cell it ends in) stands at least the brook's cut below the bare land.
    fn brook_banked(&mut self, b: &SpawnBrook) -> bool {
        let lv = self.brook_levels_of(b);
        let last = b.cells.len() - 1;
        for k in 0..b.cells.len() {
            if b.lake.is_none() && k == last {
                continue;
            }
            let prev = if k == 0 { None } else { Some(b.cells[k - 1]) };
            let next = if k < last { Some(b.cells[k + 1]) } else { b.after };
            let pts = self.piece_geometry(b.cells[k].0, b.cells[k].1, prev, next, BROOK, 1.0);
            for q in 0..(SAMPLES + 1) {
                let outside = match b.lake {
                    Some(l) => js_hypot(pts[2 * q] - l.x, pts[2 * q + 1] - l.y) > l.r,
                    None => true,
                };
                if outside && lv[k][q] > self.bare(pts[2 * q], pts[2 * q + 1]) - CUT[BROOK as usize] + 1e-6 {
                    return false;
                }
            }
        }
        true
    }

    pub fn spawn_brook_levels(&mut self) -> bool {
        if self.brook_levels_value.len() > 0 {
            return true;
        }
        let b = match self.spawn_brook() {
            Some(b) => b,
            None => return false,
        };
        self.brook_levels_value = self.brook_levels_of(&b);
        true
    }

    fn brook_levels_of(&mut self, b: &SpawnBrook) -> Vec<[f64; 13]> {
        let floor = if b.lake.is_some() { self.spawn_lake_level() } else { b.floor };
        let last = b.cells.len() - 1;
        let mut run = f64::INFINITY;
        let mut out: Vec<[f64; 13]> = Vec::new();
        for k in 0..b.cells.len() {
            let (i, j) = b.cells[k];
            let prev = if k == 0 { None } else { Some(b.cells[k - 1]) };
            let next = if k < last { Some(b.cells[k + 1]) } else { b.after };
            let pts = self.piece_geometry(i, j, prev, next, BROOK, 1.0);
            let mut lv = [0.0f64; 13];
            for q in 0..(SAMPLES + 1) {
                run = min2(run, self.bare(pts[2 * q], pts[2 * q + 1]) - CUT[BROOK as usize]);
                if let Some(l) = b.lake {
                    run = min2(run, floor + max2(0.0, js_hypot(pts[2 * q] - l.x, pts[2 * q + 1] - l.y) - l.r) * LAKE_RAMP);
                }
                lv[q] = if k == last && b.lake.is_none() { floor } else { max2(floor, run) };
            }
            out.push(lv);
        }
        out
    }

    // ---- lakes on rivers ----

    fn short_waves(&mut self, x: f64, y: f64) -> f64 {
        let b = self.bare_parts(x, y);
        b[1] * b[2]
    }

    // How far the short waves' mean on the ring round cell k's middle stands above their value there.
    fn hollow_depth(&mut self, rx: i32, ry: i32, k: usize, x: f64, y: f64) -> f64 {
        let key = rk(rx, ry) * 1024 + k as u64;
        if let Some(v) = self.hollow_memo.get(key) {
            return v;
        }
        let w0 = self.short_waves(x, y);
        let mut ring = 0.0;
        for s in 0..12 {
            let a = (s as f64) * PI / 6.0;
            ring += self.short_waves(x + js_cos(a) * HOLLOW_RING, y + js_sin(a) * HOLLOW_RING) / 12.0;
        }
        self.hollow_memo.set(key, ring - w0);
        ring - w0
    }

    // The lake the reach of (rx, ry) would hold.
    pub fn river_lake_of(&mut self, rx: i32, ry: i32) -> Option<RiverLake> {
        let key = rk(rx, ry);
        if let Some(at) = self.river_lake_at.get(key) {
            return self.river_lakes[at as usize];
        }
        let out = self.make_river_lake(rx, ry);
        self.river_lake_at.set(key, self.river_lakes.len() as u32);
        self.river_lakes.push(out);
        out
    }

    fn make_river_lake(&mut self, rx: i32, ry: i32) -> Option<RiverLake> {
        let r = self.reach(rx, ry);
        let n = self.reaches[r].cells.len();
        if n <= 2 {
            return None;
        }
        let pr = match self.profile(rx, ry) {
            Some(p) => p,
            None => return None,
        };
        let cells = self.reaches[r].cells.clone();
        let cls_at = self.reaches[r].cls_at.clone();
        let arrivals = self.reaches[r].arrivals.clone();
        let node = self.reaches[r].node;
        let to = self.reaches[r].to;
        let thr = HOLLOW * (WAVE_AMP[0] + WAVE_AMP[1]);
        // (depth, k, x, y): the deepest hollow first
        let mut cands: Vec<(f64, usize, f64, f64)> = Vec::new();
        for k in 1..(n - 1) {
            let cls = cls_at[k];
            if cls < STREAM {
                continue;
            }
            // a lake keeps 300 from both nodes and LAKE_RAMP_CELLS + 1 cells from where any reach joins this one
            let mut near_join = false;
            for q in 0..arrivals.len() {
                let a = arrivals[q].at;
                if a > 0 && (if a > k { a - k } else { k - a }) <= LAKE_RAMP_CELLS {
                    near_join = true;
                }
            }
            if k < 2 || k + 3 > n || near_join {
                continue;
            }
            if self.ground.is_road(cells[k - 1].0, cells[k - 1].1) || self.ground.is_road(cells[k].0, cells[k].1) || self.ground.is_road(cells[k + 1].0, cells[k + 1].1) {
                continue;
            }
            let x = self.profiles[pr].pts[k][12];
            let y = self.profiles[pr].pts[k][13];
            let depth = self.hollow_depth(rx, ry, k, x, y);
            if depth >= thr {
                let mut at = cands.len();
                cands.push((depth, k, x, y));
                while at > 0 && depth > cands[at - 1].0 {
                    cands[at] = cands[at - 1];
                    at -= 1;
                }
                cands[at] = (depth, k, x, y);
            }
        }
        if cands.len() == 0 {
            return None;
        }
        let lvs = match self.raw_levels(rx, ry) {
            Some(l) => l,
            None => return None,
        };
        let to_node = self.node(to.0, to.1);
        for c in 0..cands.len() {
            let (depth, k, x, y) = cands[c];
            let cls = cls_at[k];
            let cx = (x / REGION).floor();
            let cy = (y / REGION).floor();
            let edge = min2(min2(x - cx * REGION, (cx + 1.0) * REGION - x), min2(y - cy * REGION, (cy + 1.0) * REGION - y));
            // sized by the hollow (0.7 of the class's radius at the threshold, up to 1.4 at twice its depth) and a seeded 0.85 to 1.15
            let size = min2(1.4, 0.7 + 0.7 * (depth / thr - 1.0)) * (0.85 + 0.3 * self.rnd(43, rk(rx, ry) as u32, k as u32));
            let mut rad = min2(RIVER_LAKE_R[cls as usize] * size, edge);
            while rad >= 500.0 {
                let kept_off = js_hypot(x, y) <= rad + LAKE_SPAWN_KEEP || !self.road_clear(x, y, rad + LAKE_ROAD_KEEP) || !self.town_clear(x, y, rad);
                // both nodes stay outside it
                if !kept_off && !(js_hypot(node.x - x, node.y - y) < rad + 300.0 || js_hypot(to_node.x - x, to_node.y - y) < rad + 300.0) {
                    let mut lvl = f64::INFINITY;
                    for p in 0..self.profiles[pr].pts.len() {
                        let pts = self.profiles[pr].pts[p];
                        for q in 0..(SAMPLES + 1) {
                            if js_hypot(pts[2 * q] - x, pts[2 * q + 1] - y) <= rad {
                                lvl = min2(lvl, self.levels[lvs][p][q]);
                            }
                        }
                    }
                    let shore = max2(60.0, (rad - 200.0) * 0.92);
                    let mut low = f64::INFINITY;
                    for s in 0..16 {
                        let a = (s as f64) * PI / 8.0;
                        low = min2(low, self.bare(x + js_cos(a) * shore, y + js_sin(a) * shore));
                    }
                    if low >= lvl + LAKE_CUT {
                        return Some(RiverLake { x: x, y: y, r: rad, shore: shore, level: lvl, depth: tenth(depth), cls: cls, reach: (rx, ry), cell: k, region: (cx as i32, cy as i32) });
                    }
                }
                rad = if rad > 500.0 && rad * 0.8 < 500.0 { 500.0 } else { rad * 0.8 };
            }
        }
        None
    }

    // The lake on a river kept in region (rx, ry): at most one.
    pub fn river_lakes_in(&mut self, rx: i32, ry: i32) -> Option<RiverLake> {
        let key = rk(rx, ry);
        if let Some(at) = self.lakes_in_at.get(key) {
            return self.lakes_in[at as usize];
        }
        let mut cands: Vec<RiverLake> = Vec::new();
        for qy in (ry - DATA_REACH)..(ry + DATA_REACH + 1) {
            for qx in (rx - DATA_REACH)..(rx + DATA_REACH + 1) {
                if let Some(l) = self.river_lake_of(qx, qy) {
                    if l.region == (rx, ry) {
                        let mut at = cands.len();
                        cands.push(l);
                        while at > 0 && (l.depth > cands[at - 1].depth || (l.depth == cands[at - 1].depth && rk(l.reach.0, l.reach.1) < rk(cands[at - 1].reach.0, cands[at - 1].reach.1))) {
                            cands[at] = cands[at - 1];
                            at -= 1;
                        }
                        cands[at] = l;
                    }
                }
            }
        }
        let end = self.lake_at(rx, ry);
        let spawn = self.spawn_lake();
        // one lake per region; a region with a tree-end lake or the spawn lake has none on its rivers; a region's hollow holds one with a
        // seeded chance, so they come unevenly spaced
        let mut none = end.is_some() || self.rnd(44, rx as u32, ry as u32) >= RIVER_LAKE_CHANCE;
        if let Some(s) = spawn {
            if s.rx == rx && s.ry == ry {
                none = true;
            }
        }
        let mut kept: Option<RiverLake> = None;
        if !none {
            for q in 0..cands.len() {
                let l = cands[q];
                if let Some(s) = spawn {
                    if js_hypot(s.x - l.x, s.y - l.y) < s.r + l.r + 200.0 {
                        continue;
                    }
                }
                kept = Some(l);
                break;
            }
        }
        self.lakes_in_at.set(key, self.lakes_in.len() as u32);
        self.lakes_in.push(kept);
        kept
    }
}

// Keeps `cand` in the order of the distance to (sx, sy), then region.
fn push_nearest(cand: &mut Vec<Node>, b: Node, sx: f64, sy: f64) {
    let d = js_hypot(b.x - sx, b.y - sy);
    let mut at = cand.len();
    cand.push(b);
    while at > 0 {
        let o = cand[at - 1];
        let e = js_hypot(o.x - sx, o.y - sy);
        if !(d < e || (d == e && (b.rx < o.rx || (b.rx == o.rx && b.ry < o.ry)))) {
            break;
        }
        cand[at] = o;
        at -= 1;
    }
    cand[at] = b;
}

// By p, then i, then j.
fn sort_srcs(v: &mut Vec<Src>) {
    for n in 1..v.len() {
        let s = v[n];
        let mut at = n;
        while at > 0 && (s.p < v[at - 1].p || (s.p == v[at - 1].p && (s.i < v[at - 1].i || (s.i == v[at - 1].i && s.j < v[at - 1].j)))) {
            v[at] = v[at - 1];
            at -= 1;
        }
        v[at] = s;
    }
}
