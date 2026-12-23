// worldgen::basins - the lakes of an island with `Seed::rivers`: where the rain gathers, not where dice put them.
//
// The land without its water (`terrain::altitude_at` with the coast's distance, and the mountains) is laid on a grid of CELL and flooded from
// the sea inward: every cell learns the level at which water in it would spill, the way it would leave by, and the rain that comes through it.
// A hollow holds a lake if enough rain reaches it. The lake stands a little under its spill, or as much lower as keeps it off the towns, the
// roads, the lots, the airfields, the sites and the start; its shore is the land's own contour at that level.
// A hollow that cannot fill to its spill (a bowl ringed by mountains, with towns in it) is drained at its lowest place instead, by a river cut
// through where it would have spilled, and what lies in it is looked at again (`drain`): so a wide bowl has many lakes, not one.
// The land and all that is built on it know nothing of these lakes, so nothing goes round in a circle.

use crate::hash::Seed;
use crate::island;
use crate::islerivers::{dry_ground, Grid, Heap, CELL};
use crate::roads::{lattice_of, lot_at, OMT_F, WN};
use crate::terrain::{altitude_at, Cache, ALTITUDE_REACH};

pub const NONE: u32 = 0xffff_ffff;
const UNDER: f32 = 20.0; // the water below its spill
const BESIDE: f32 = 30.0; // and below the lowest thing that has to stay dry
const LEAST_DEPTH: f32 = 40.0;
const LEAST_CELLS: usize = 4; // 3,600 m2
const LEAST_RAIN: u32 = 90; // cells: 0.08 km2
const ROUNDS: usize = 4;
const RAIN_SHARE: u32 = 5; // so many cells of land for a cell of water

#[derive(Clone, Copy)]
pub struct Basin {
    pub x: f64, // its lowest point
    pub y: f64,
    pub level: f64,
    pub deep: f64,
    pub cells: usize,
    pub rain: u32,
    pub lowered: bool, // for the sake of something dry
}

pub struct Basins {
    pub g: Grid, // `h` the land, `down` the way out, `rain` what comes through, `order` from the sea inward
    pub fill: Vec<f32>, // the level at which water spills there
    pub taken: Vec<bool>,
    pub road: Vec<bool>,
    pub lake: Vec<u32>, // the lake over a cell, or NONE
    pub list: Vec<Basin>,
    pub hollows: usize,
}

// The land as if there were no fresh water (-1 at sea).
pub fn land(seed: &Seed, x: f64, y: f64) -> f64 {
    let d = island::main_dist(seed.sh, seed.island, x, y);
    if d <= 0.0 {
        return -1.0;
    }
    altitude_at(seed, x, y, d.min(ALTITUDE_REACH)) + crate::relief::height(seed, x, y)
}

const ROUND: [(i64, i64); 8] = [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)];

fn beside(n: usize, k: usize, s: usize) -> usize {
    let a = (k % n) as i64 + ROUND[s].0;
    let b = (k / n) as i64 + ROUND[s].1;
    if a < 0 || b < 0 || a >= n as i64 || b >= n as i64 {
        return k;
    }
    (b * (n as i64) + a) as usize
}

impl Basins {
    pub fn build(seed: &Seed, organic: bool, air: bool) -> Basins {
        let mut s = *seed;
        s.civic = true;
        let mut cache = Cache::new();
        cache.towns.organic = organic;
        cache.air.on = air;
        let half = ((s.island as f64) / CELL).ceil() as usize + 1;
        let n = 2 * half + 1;
        let g = Grid { n: n, h: vec![0.0f32; n * n], flag: Vec::new(), down: vec![0u32; n * n], rain: vec![0u32; n * n], order: Vec::new() };
        let mut b = Basins { g: g, fill: vec![1.0e30f32; n * n], taken: vec![false; n * n], road: vec![false; n * n], lake: vec![NONE; n * n], list: Vec::new(), hollows: 0 };
        for k in 0..(n * n) {
            let (x, y) = b.g.at(k);
            b.g.h[k] = land(&s, x, y) as f32;
        }
        b.settle(&s, &mut cache);
        b.drain();
        b.lakes();
        b
    }

    // Floods the land from the sea and from the drained places (cell, level).
    fn flood(&mut self, open: &Vec<(u32, f32)>) {
        let n = self.g.n;
        let mut heap = Heap { v: Vec::new() };
        let mut done = vec![false; n * n];
        self.g.order.clear();
        for k in 0..(n * n) {
            self.g.down[k] = k as u32;
            if self.g.h[k] < 0.0 {
                self.fill[k] = 0.0;
                done[k] = true;
                let mut shore = false;
                for q in 0..8 {
                    shore = shore || self.g.h[beside(n, k, q)] >= 0.0;
                }
                if shore {
                    heap.push(0.0, k as u32);
                }
            }
        }
        for q in 0..open.len() {
            let k = open[q].0 as usize;
            done[k] = true;
            self.fill[k] = self.g.h[k].max(open[q].1);
            heap.push(self.fill[k], open[q].0);
        }
        loop {
            let (f, k) = match heap.pop() {
                Some(t) => t,
                None => break,
            };
            let ku = k as usize;
            if self.g.h[ku] >= 0.0 {
                self.g.order.push(k);
            }
            for q in 0..8 {
                let o = beside(n, ku, q);
                if done[o] {
                    continue;
                }
                done[o] = true;
                self.fill[o] = self.g.h[o].max(f);
                self.g.down[o] = k;
                heap.push(self.fill[o], o as u32);
            }
        }
        // down the steepest way where the land falls; the flood's own way through hollows and flats
        for q in 0..self.g.order.len() {
            let k = self.g.order[q] as usize;
            if self.fill[k] <= self.g.h[k] && self.g.down[k] as usize != k {
                let mut best = 0.0f32;
                for s in 0..8 {
                    let o = beside(n, k, s);
                    let fall = (self.g.h[k] - self.fill[o]) / (if s < 4 { 1.0 } else { 1.4142 });
                    if fall > best {
                        best = fall;
                        self.g.down[k] = o as u32;
                    }
                }
            }
        }
    }

    // The hollow that holds `first`, all that fills to the same level: its cells, its lowest one, the level its water may stand at and
    // whether that is for the sake of something dry.
    fn hollow(&self, first: usize, seen: &mut Vec<bool>, cells: &mut Vec<u32>) -> (usize, f32, bool) {
        let n = self.g.n;
        let spill = self.fill[first];
        cells.clear();
        cells.push(first as u32);
        seen[first] = true;
        let mut at = 0;
        let mut low = first;
        let mut level = spill - UNDER;
        let mut lowered = false;
        while at < cells.len() {
            let k = cells[at] as usize;
            at += 1;
            if self.g.h[k] < self.g.h[low] {
                low = k;
            }
            if self.taken[k] && self.g.h[k] - BESIDE < level {
                level = self.g.h[k] - BESIDE;
                lowered = true;
            }
            for s in 0..8 {
                let o = beside(n, k, s);
                if !seen[o] && self.fill[o] == spill && self.g.h[o] < spill {
                    seen[o] = true;
                    cells.push(o as u32);
                }
            }
        }
        (low, level, lowered)
    }

    // The ways of the water and the rain along them.
    fn drain(&mut self) {
        let n = self.g.n;
        let mut open: Vec<(u32, f32)> = Vec::new();
        let mut cuts: Vec<Vec<u32>> = Vec::new(); // a round's: cell, the next one, for the ways out of the hollows drained in it
        for round in 0..ROUNDS {
            self.flood(&open);
            if round + 1 == ROUNDS {
                break;
            }
            let mut seen = vec![false; n * n];
            let mut cells: Vec<u32> = Vec::new();
            let mut cut: Vec<u32> = Vec::new();
            let mut more: Vec<(u32, f32)> = Vec::new();
            for q in 0..self.g.order.len() {
                let first = self.g.order[q] as usize;
                if seen[first] || self.fill[first] <= self.g.h[first] {
                    continue;
                }
                let (low, level, lowered) = self.hollow(first, &mut seen, &mut cells);
                if !lowered || self.g.down[low] as usize == low {
                    continue;
                }
                more.push((low as u32, level));
                let mut k = low;
                loop {
                    let d = self.g.down[k] as usize;
                    if d == k {
                        break;
                    }
                    cut.push(k as u32);
                    cut.push(d as u32);
                    k = d;
                }
            }
            cuts.push(cut);
            if more.len() == 0 {
                break;
            }
            for q in 0..more.len() {
                open.push(more[q]);
            }
        }
        // the ways out of the drained hollows, those of the first round over the later ones, which end at them
        for r in 0..cuts.len() {
            let c = &cuts[cuts.len() - 1 - r];
            for q in 0..(c.len() / 2) {
                self.g.down[c[2 * q] as usize] = c[2 * q + 1];
            }
        }
        // upstream first, by the number of ways that lead into a cell
        let mut into = vec![0u8; n * n];
        for k in 0..(n * n) {
            let d = self.g.down[k] as usize;
            if d != k {
                into[d] += 1;
            }
        }
        let mut order: Vec<u32> = Vec::new();
        for k in 0..(n * n) {
            if into[k] == 0 && self.g.h[k] >= 0.0 {
                order.push(k as u32);
            }
        }
        let mut at = 0;
        while at < order.len() {
            let k = order[at] as usize;
            at += 1;
            self.g.rain[k] += 1;
            let d = self.g.down[k] as usize;
            if d != k {
                let r = self.g.rain[k];
                self.g.rain[d] += r;
                into[d] -= 1;
                if into[d] == 0 && self.g.h[d] >= 0.0 {
                    order.push(d as u32);
                }
            }
        }
        order.reverse();
        self.g.order = order;
    }

    // Marks what has to stay dry.
    fn settle(&mut self, seed: &Seed, cache: &mut Cache) {
        let n = self.g.n;
        let dry = dry_ground(seed, cache);
        for q in 0..dry.len() {
            let d = dry[q];
            let c = self.g.cover(d.x, d.y, d.hx + d.hy + d.r);
            for j in c.1..(c.3 + 1) {
                for i in c.0..(c.2 + 1) {
                    let p = self.g.at(j * n + i);
                    if d.distance(p.0, p.1) < 0.0 {
                        self.taken[j * n + i] = true;
                    }
                }
            }
        }
        let inner = WN - 2;
        let q = ((seed.island as f64) / OMT_F / (inner as f64)).ceil() as i32 + 1;
        for wy in -q..q {
            for wx in -q..q {
                let x0 = wx * inner - 1;
                let y0 = wy * inner - 1;
                let lat = lattice_of(seed, &mut cache.towns, false, x0, y0);
                for j in 1..(WN - 1) {
                    for i in 1..(WN - 1) {
                        let street = lat.at(x0 + i, y0 + j) != 0;
                        if !street && !lot_at(seed, &lat, x0 + i, y0 + j).ok {
                            continue;
                        }
                        let c = self.g.cover(((x0 + i) as f64) * OMT_F, ((y0 + j) as f64) * OMT_F, 600.0);
                        for b in c.1..(c.3 + 1) {
                            for a in c.0..(c.2 + 1) {
                                self.taken[b * n + a] = true;
                                self.road[b * n + a] = self.road[b * n + a] || street;
                            }
                        }
                    }
                }
            }
        }
    }

    fn lakes(&mut self) {
        let n = self.g.n;
        let mut seen = vec![false; n * n];
        let mut cells: Vec<u32> = Vec::new();
        let mut wet = vec![NONE; n * n]; // the hollow that last looked at the cell
        for q in 0..self.g.order.len() {
            let first = self.g.order[q] as usize;
            if seen[first] || self.fill[first] <= self.g.h[first] {
                continue;
            }
            self.hollows += 1;
            let (low, level, lowered) = self.hollow(first, &mut seen, &mut cells);
            let mut rain = 0u32;
            for k in 0..cells.len() {
                rain = rain.max(self.g.rain[cells[k] as usize]);
            }
            if level - self.g.h[low] < LEAST_DEPTH || rain < LEAST_RAIN {
                continue;
            }
            let id = self.list.len() as u32;
            let mut water: Vec<u32> = Vec::new();
            water.push(low as u32);
            wet[low] = first as u32;
            let mut at = 0;
            while at < water.len() {
                let k = water[at] as usize;
                at += 1;
                for s in 0..8 {
                    let o = beside(n, k, s);
                    if wet[o] != first as u32 && self.g.h[o] < level && self.g.h[o] >= 0.0 {
                        wet[o] = first as u32;
                        water.push(o as u32);
                    }
                }
            }
            if water.len() < LEAST_CELLS || rain < RAIN_SHARE * (water.len() as u32) {
                continue;
            }
            for k in 0..water.len() {
                self.lake[water[k] as usize] = id;
            }
            let p = self.g.at(low);
            self.list.push(Basin { x: p.0, y: p.1, level: level as f64, deep: (level - self.g.h[low]) as f64, cells: water.len(), rain: rain, lowered: lowered });
        }
    }

    // The level of the lake that has water at (x, y), if one does: `h` is the land there.
    pub fn water_at(&self, x: f64, y: f64, h: f64) -> Option<f64> {
        let c = self.g.cover(x, y, 0.0);
        for j in c.1..(c.3 + 1) {
            for i in c.0..(c.2 + 1) {
                let id = self.lake[j * self.g.n + i];
                if id != NONE && h < self.list[id as usize].level {
                    return Some(self.list[id as usize].level);
                }
            }
        }
        None
    }
}
