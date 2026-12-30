// worldgen::basins - the lakes of an island with `Seed::rivers`: where the rain gathers, not where dice put them.
//
// The land without its water (`terrain::altitude_at` with the coast's distance, and the mountains) is laid on a grid of CELL and flooded from
// the sea inward: every cell learns the level at which water in it would spill, the way it would leave by, and the rain that comes through it.
// A hollow holds a lake if enough rain reaches it. The lake stands a little under its spill, or as much lower as keeps it off the towns, the
// roads, the lots, the airfields, the sites and the start; its shore is the land's own contour at that level.
// A hollow that cannot fill to its spill (a bowl ringed by mountains, with towns in it) is drained at its lowest place instead, by a river cut
// through where it would have spilled, and what lies in it is looked at again (`drain`): so a wide bowl has many lakes, not one.
// The land and all that is built on it know nothing of these lakes, so nothing goes round in a circle.
// The grid only says where a lake is. Its level and its shore come from the ground's own nodes (`pool`), 100 units apart: the water is filled in
// there from the lowest place until it would run out or touch something dry, so it cannot hang over a rim the grid did not see.
// Towns, airfields, sites and the start are walls to the ways of the water: it goes round them.

use crate::hash::Seed;
use crate::island;
use crate::islerivers::{dry_ground, Dry, Grid, Heap, CELL, DRY_CELL, LAKE};
use crate::noise::vnoise_t;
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
const WALL: f32 = 6000.0; // dry ground stands so much higher to the water's ways
const PER: i64 = 10; // nodes of the ground (NODE apart) along a cell
const NODE: f64 = 100.0;
const SURE: f32 = 150.0; // a node whose four cells lie so far under the level is not looked at
const CLIMB: f32 = 60.0; // a way out of a hollow: so much height to cut makes a step twice as dear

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

// A lake on the ground's nodes: `wet` has a byte for each node of the box from (i0, j0), w x h nodes: 0 dry, else how deep the water is there in
// units, 1 to 255 (over deep water it may say too little, but not less than SURE).
#[derive(Clone)]
pub struct Pool {
    pub level: f64,
    pub i0: i32,
    pub j0: i32,
    pub w: i32,
    pub h: i32,
    pub wet: Vec<u8>,
}

impl Pool {
    pub fn has(&self, i: i32, j: i32) -> bool {
        let (a, b) = (i - self.i0, j - self.j0);
        a >= 0 && b >= 0 && a < self.w && b < self.h && self.wet[(b * self.w + a) as usize] != 0
    }
}

pub struct Basins {
    pub g: Grid, // `h` the land, `down` the way out, `rain` what comes through, `order` from the sea inward
    pub land: Vec<f32>, // the land itself (`g.h` has the walls on it)
    pub wall: Vec<bool>, // dry ground no water goes through
    pub fill: Vec<f32>, // the level at which water spills there
    pub taken: Vec<bool>,
    pub road: Vec<bool>,
    pub lake: Vec<u32>, // the lake over a cell, or NONE
    pub list: Vec<Basin>,
    pub pools: Vec<Pool>, // the same lakes on the nodes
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

// How dear the ground is to a river's way, 0.25 and more: the noise makes it wander.
fn wander(seed: &Seed, x: f64, y: f64) -> f32 {
    let w = (2.0 * vnoise_t(seed.sh, 0x7f31, x, y, 6500.0) - 1.0).abs() + 0.5 * (2.0 * vnoise_t(seed.sh, 0x7f32, x, y, 2600.0) - 1.0).abs();
    (0.25 + 4.0 * w * w) as f32
}

impl Basins {
    pub fn build(seed: &Seed, organic: bool, air: bool) -> Basins {
        let mut s = *seed;
        s.civic = true;
        s.roads = false;
        let mut cache = Cache::new();
        cache.towns.organic = organic;
        cache.air.on = air;
        let dry = dry_ground(&s, &mut cache, &mut Vec::new());
        Basins::on(&s, &mut cache, &dry)
    }

    // The same for a caller that has the dry ground already (`seed.civic` on, and a cache of its own).
    pub fn on(seed: &Seed, cache: &mut Cache, dry: &Vec<Dry>) -> Basins {
        let half = ((seed.island as f64) / CELL).ceil() as usize + 1;
        let n = 2 * half + 1;
        let g = Grid { n: n, h: vec![0.0f32; n * n], flag: vec![0u8; n * n], down: vec![0u32; n * n], rain: vec![0u32; n * n], order: Vec::new() };
        let mut b = Basins { g: g, land: vec![0.0f32; n * n], wall: vec![false; n * n], fill: vec![1.0e30f32; n * n], taken: vec![false; n * n], road: vec![false; n * n], lake: vec![NONE; n * n], list: Vec::new(), pools: Vec::new(), hollows: 0 };
        for k in 0..(n * n) {
            let (x, y) = b.g.at(k);
            b.land[k] = land(seed, x, y) as f32;
        }
        b.settle(seed, cache, dry);
        for k in 0..(n * n) {
            b.g.h[k] = if b.wall[k] && b.land[k] >= 0.0 { b.land[k] + WALL } else { b.land[k] };
        }
        b.drain(seed);
        b.lakes(seed);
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
                if self.wall[o] && self.land[o] >= 0.0 && self.land[o] - BESIDE < level {
                    level = self.land[o] - BESIDE;
                    lowered = true;
                }
                if !seen[o] && self.fill[o] == spill && self.g.h[o] < spill {
                    seen[o] = true;
                    cells.push(o as u32);
                }
            }
        }
        (low, level, lowered)
    }

    // The cheapest way for a cut from the hollow's lowest cell `low`, its water at `level`, to a place from which the land falls to the sea below that
    // level: the cells of it, both ends too.
    fn way_out(&self, seed: &Seed, low: usize, level: f32, cost: &mut Vec<f32>, from: &mut Vec<u32>) -> Vec<u32> {
        let n = self.g.n;
        let mut heap = Heap { v: Vec::new() };
        let mut touched: Vec<u32> = Vec::new();
        cost[low] = 0.0;
        from[low] = low as u32;
        touched.push(low as u32);
        heap.push(0.0, low as u32);
        let mut end = NONE;
        loop {
            let (c, k) = match heap.pop() {
                Some(t) => t,
                None => break,
            };
            let ku = k as usize;
            if c > cost[ku] {
                continue;
            }
            if self.fill[ku] <= level && ku != low {
                end = k;
                break;
            }
            for s in 0..8 {
                let o = beside(n, ku, s);
                if o == ku || self.wall[o] {
                    continue;
                }
                let up = (self.g.h[o] - level).max(0.0) / CLIMB;
                let p = self.g.at(o);
                let to = c + (if s < 4 { 1.0 } else { 1.4142 }) * (0.3 + up * up) * wander(seed, p.0, p.1);
                if to < cost[o] {
                    if cost[o] >= 1.0e30 {
                        touched.push(o as u32);
                    }
                    cost[o] = to;
                    from[o] = k;
                    heap.push(to, o as u32);
                }
            }
        }
        let mut way: Vec<u32> = Vec::new();
        if end != NONE {
            let mut k = end;
            loop {
                way.push(k);
                if k as usize == low {
                    break;
                }
                k = from[k as usize];
            }
            way.reverse();
        }
        for q in 0..touched.len() {
            cost[touched[q] as usize] = 1.0e30;
        }
        way
    }

    // The ways of the water and the rain along them.
    fn drain(&mut self, seed: &Seed) {
        let n = self.g.n;
        let mut open: Vec<(u32, f32)> = Vec::new();
        let mut cuts: Vec<Vec<u32>> = Vec::new(); // a round's: cell, the next one, for the ways out of the hollows drained in it
        let mut cost = vec![1.0e30f32; n * n];
        let mut from = vec![0u32; n * n];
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
                let way = self.way_out(seed, low, level, &mut cost, &mut from);
                if way.len() < 2 {
                    continue;
                }
                more.push((low as u32, level));
                for w in 0..(way.len() - 1) {
                    cut.push(way[w]);
                    cut.push(way[w + 1]);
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
    fn settle(&mut self, seed: &Seed, cache: &mut Cache, dry: &Vec<Dry>) {
        let n = self.g.n;
        for q in 0..dry.len() {
            let d = dry[q];
            let c = self.g.cover(d.x, d.y, d.hx + d.hy + d.r + DRY_CELL);
            for j in c.1..(c.3 + 1) {
                for i in c.0..(c.2 + 1) {
                    let p = self.g.at(j * n + i);
                    let far = d.distance(p.0, p.1);
                    if far < 0.0 {
                        self.taken[j * n + i] = true;
                    }
                    if far < DRY_CELL {
                        self.wall[j * n + i] = true;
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
                // no water crosses the last piece of a road that ends: it would be a bridge to nowhere
                for s in 0..lat.nseg {
                    let s = lat.seg[s];
                    for e in 0..2 {
                        let (ex, ey) = (s[2 * e], s[2 * e + 1]);
                        if ex <= x0 || ey <= y0 || ex >= x0 + WN - 1 || ey >= y0 + WN - 1 {
                            continue; // another window's
                        }
                        let mut n = 0;
                        for r in 0..lat.nseg {
                            let r = lat.seg[r];
                            if (r[0] == ex && r[1] == ey) || (r[2] == ex && r[3] == ey) {
                                n += 1;
                            }
                        }
                        if n > 1 {
                            continue;
                        }
                        let half = OMT_F * 0.5;
                        let (mx, my) = (((s[0] + s[2]) as f64) * half, ((s[1] + s[3]) as f64) * half);
                        let d = Dry { x: mx, y: my, ax: 1.0, ay: 0.0, hx: half, hy: half, r: 0.0 };
                        let c = self.g.cover(mx, my, OMT_F + DRY_CELL);
                        for b in c.1..(c.3 + 1) {
                            for a in c.0..(c.2 + 1) {
                                let p = self.g.at(b * self.g.n + a);
                                if d.distance(p.0, p.1) < DRY_CELL {
                                    self.wall[b * self.g.n + a] = true;
                                }
                            }
                        }
                    }
                }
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

    fn lakes(&mut self, seed: &Seed) {
        let n = self.g.n;
        let mut seen = vec![false; n * n];
        let mut cells: Vec<u32> = Vec::new();
        let mut mark = vec![NONE; n * n]; // the hollow a cell is in or beside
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
            for k in 0..cells.len() {
                mark[cells[k] as usize] = first as u32;
                for s in 0..8 {
                    mark[beside(n, cells[k] as usize, s)] = first as u32;
                }
            }
            let (pool, nodes, deep) = match self.pool(seed, &cells, &mark, first as u32, low, level) {
                Some(p) => p,
                None => continue,
            };
            let water = nodes / ((PER * PER) as usize);
            if water < LEAST_CELLS || rain < RAIN_SHARE * (water as u32) {
                continue;
            }
            let id = self.list.len() as u32;
            for k in 0..cells.len() {
                let c = cells[k] as usize;
                let m = (n / 2) as i64;
                if pool.has((((c % n) as i64 - m) * PER) as i32, (((c / n) as i64 - m) * PER) as i32) {
                    self.lake[c] = id;
                    self.g.flag[c] |= LAKE;
                }
            }
            let p = self.g.at(low);
            self.list.push(Basin { x: p.0, y: p.1, level: pool.level, deep: deep as f64, cells: water, rain: rain, lowered: lowered });
            self.pools.push(pool);
        }
    }

    // Fills a hollow on the ground's nodes from its lowest cell `low`, to `level` at most: the lake, its nodes and its depth. The nodes are taken in
    // the order in which rising water would reach them; the first that lies outside the hollow is where it runs out, and the first on taken
    // ground is where it has to stop short.
    fn pool(&self, seed: &Seed, cells: &Vec<u32>, mark: &Vec<u32>, id: u32, low: usize, level: f32) -> Option<(Pool, usize, f32)> {
        let n = self.g.n;
        let (mut a0, mut b0, mut a1, mut b1) = (n, n, 0usize, 0usize);
        for q in 0..cells.len() {
            let c = cells[q] as usize;
            a0 = a0.min(c % n);
            a1 = a1.max(c % n);
            b0 = b0.min(c / n);
            b1 = b1.max(c / n);
        }
        a0 = a0.max(2) - 2;
        b0 = b0.max(2) - 2;
        a1 = (a1 + 2).min(n - 1);
        b1 = (b1 + 2).min(n - 1);
        let w = (a1 - a0) * (PER as usize) + 1;
        let h = (b1 - b0) * (PER as usize) + 1;
        let m = (n / 2) as i64;
        let i0 = (a0 as i64 - m) * PER;
        let j0 = (b0 as i64 - m) * PER;
        for go in 0..2 {
            let mut heap = Heap { v: Vec::new() };
            let mut seen = vec![0u8; w * h];
            let mut ground = vec![0.0f32; w * h]; // of the nodes seen
            let mut order: Vec<(f32, u32)> = Vec::new();
            let start = ((low / n) - b0) * (PER as usize) * w + ((low % n) - a0) * (PER as usize);
            let mut top = level;
            let mut bottom = self.land[low];
            seen[start] = 1;
            ground[start] = self.land[low];
            heap.push(self.land[low], start as u32);
            loop {
                let (f, k) = match heap.pop() {
                    Some(t) => t,
                    None => break,
                };
                if f >= top {
                    break;
                }
                let (i, j) = ((k as usize) % w, (k as usize) / w);
                // the cell nearest to the node
                let c = (b0 + (j + (PER / 2) as usize) / (PER as usize)).min(n - 1) * n + (a0 + (i + (PER / 2) as usize) / (PER as usize)).min(n - 1);
                if self.taken[c] || self.wall[c] {
                    top = f - BESIDE;
                    break;
                }
                if mark[c] != id || i == 0 || j == 0 || i + 1 == w || j + 1 == h {
                    top = f - UNDER;
                    break;
                }
                order.push((f, k));
                for s in 0..8 {
                    let a = (i as i64 + ROUND[s].0) as usize;
                    let b = (j as i64 + ROUND[s].1) as usize;
                    let o = b * w + a;
                    if seen[o] != 0 {
                        continue;
                    }
                    seen[o] = 1;
                    let c = (b0 + b / (PER as usize)).min(n - 2) * n + (a0 + a / (PER as usize)).min(n - 2);
                    let four = [c, c + 1, c + n, c + n + 1];
                    let mut sure = go == 0;
                    let mut high = -1.0f32;
                    for q in 0..4 {
                        sure = sure && !self.taken[four[q]] && !self.wall[four[q]] && mark[four[q]] == id;
                        high = high.max(self.land[four[q]]);
                    }
                    let g = if sure && high < level - SURE {
                        high
                    } else {
                        land(seed, ((i0 + a as i64) as f64) * NODE, ((j0 + b as i64) as f64) * NODE) as f32
                    };
                    if g < 0.0 {
                        continue; // the sea is outside of every hollow
                    }
                    bottom = bottom.min(g);
                    ground[o] = g;
                    heap.push(g.max(f), o as u32);
                }
            }
            if go == 0 && top < level - SURE + 10.0 {
                continue; // far lower than thought: again, with every node looked at
            }
            if top - bottom < LEAST_DEPTH {
                return None;
            }
            let mut wet = vec![0u8; w * h];
            let mut nodes = 0;
            for q in 0..order.len() {
                if order[q].0 < top {
                    let k = order[q].1 as usize;
                    wet[k] = (top - ground[k]).max(1.0).min(255.0) as u8;
                    nodes += 1;
                }
            }
            return Some((Pool { level: top as f64, i0: i0 as i32, j0: j0 as i32, w: w as i32, h: h as i32, wet: wet }, nodes, top - bottom));
        }
        None
    }

    // The lake at the node nearest to (x, y), if there is one.
    pub fn lake_at(&self, x: f64, y: f64) -> u32 {
        let i = (x / NODE + 0.5).floor() as i32;
        let j = (y / NODE + 0.5).floor() as i32;
        for q in 0..self.pools.len() {
            if self.pools[q].has(i, j) {
                return q as u32;
            }
        }
        NONE
    }
}
