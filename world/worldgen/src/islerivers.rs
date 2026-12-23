// worldgen::islerivers - the rivers of an island (Seed::island with Seed::relief), from its own ground.
//
// The network of rivers.rs is the game's, for an endless land whose ground is made to fit it. An island has its ground, its lakes and a sea
// all round, so its rivers come from those: the land is flooded inward from the sea and the lakes over a grid of CELL (every cell learns
// which neighbour it drains to, over the lowest pass there is), the rain is added up along those ways, and where enough comes together a
// river runs. Towns, airfields, sites and the start are kept dry. The whole island is worked out once, when the world loads.

use crate::hash::Seed;
use crate::island;
use crate::noise::vnoise_t;
use crate::roads::{organic_radius, town_at, OMT_F, TOWN_REGION};
use crate::terrain::{altitude_at, Cache, ALTITUDE_REACH};
use crate::zones::{lake_with, REGION};

pub const CELL: f64 = 1000.0;
const SPAWN_DRY: f64 = 9000.0;
const TOWN_DRY: f64 = 900.0;
const DRY: u8 = 1; // no river here
const DONE: u8 = 2;
const LAKE: u8 = 4;

pub struct Grid {
    pub n: usize, // cells along a side; the middle of cell (n / 2, n / 2) is (0, 0)
    pub h: Vec<f32>,
    pub flag: Vec<u8>,
    pub down: Vec<u32>, // the cell it drains to; itself at the sea or a lake
    pub rain: Vec<u32>, // the cells that drain through it, itself too
    pub order: Vec<u32>, // the land from the sea inward
}

pub const SOURCE: u32 = 900; // cells of rain where a stream begins: 0.8 km2
const CUT: f32 = 25.0; // the water below the land it starts on
const DEEPEST: f32 = 330.0; // 10 m: a way that would have to be cut deeper carries no river, and one begins beyond it
const LOW: f32 = 60.0; // so much height makes a step twice as dear
const STEEPEST: f32 = 0.35;

// The water level of every river cell (1e9: no river there): it never rises downstream, stands below the land everywhere, and ends at the
// sea's. Where the way of a lake or of a low place leads through land too high, the river ends at the lake or is none.
pub fn levels(g: &Grid) -> Vec<f32> {
    let mut lev = vec![1.0e9f32; g.n * g.n];
    let mut stop = vec![false; g.n * g.n];
    for q in 0..g.order.len() {
        let k = g.order[g.order.len() - 1 - q] as usize;
        if g.rain[k] < SOURCE {
            continue;
        }
        let own = if g.flag[k] & LAKE != 0 { -1.5 } else { (g.h[k] - CUT).max(-1.5) };
        if g.h[k] - lev[k] > DEEPEST && g.flag[k] & LAKE == 0 {
            stop[k] = true;
            lev[k] = own;
        }
        lev[k] = lev[k].min(own);
        let d = g.down[k] as usize;
        lev[d] = lev[d].min(lev[k]);
    }
    for q in 0..g.order.len() {
        let k = g.order[q] as usize;
        let d = g.down[k] as usize;
        if g.rain[k] < SOURCE {
            lev[k] = 1.0e9;
        } else if stop[d] || (lev[d] > 1.0e8 && g.h[d] >= 0.0) {
            // nothing comes in here: up to the next lake there is no river
            if g.flag[k] & LAKE == 0 {
                lev[k] = 1.0e9;
            }
        } else {
            lev[k] = lev[k].min(lev[d].max(-1.5) + STEEPEST * (CELL as f32));
        }
    }
    lev
}

impl Grid {
    pub fn at(&self, k: usize) -> (f64, f64) {
        let m = (self.n / 2) as f64;
        (((k % self.n) as f64 - m) * CELL, ((k / self.n) as f64 - m) * CELL)
    }
}

// The open cells, the lowest first (a binary heap).
struct Heap {
    v: Vec<(f32, u32)>,
}

impl Heap {
    fn push(&mut self, p: f32, k: u32) {
        let mut i = self.v.len();
        self.v.push((p, k));
        while i > 0 {
            let up = (i - 1) / 2;
            if self.v[up].0 <= self.v[i].0 {
                break;
            }
            self.v.swap(up, i);
            i = up;
        }
    }

    fn pop(&mut self) -> Option<(f32, u32)> {
        let n = self.v.len();
        if n == 0 {
            return None;
        }
        self.v.swap(0, n - 1);
        let top = self.v.pop();
        let n = n - 1;
        let mut i = 0;
        loop {
            let mut c = 2 * i + 1;
            if c >= n {
                break;
            }
            if c + 1 < n && self.v[c + 1].0 < self.v[c].0 {
                c += 1;
            }
            if self.v[i].0 <= self.v[c].0 {
                break;
            }
            self.v.swap(i, c);
            i = c;
        }
        top
    }
}

fn mark(g: &mut Grid, x: f64, y: f64, r: f64, bit: u8) {
    let m = (g.n / 2) as f64;
    let i0 = ((x - r) / CELL + m).floor().max(0.0) as usize;
    let j0 = ((y - r) / CELL + m).floor().max(0.0) as usize;
    let i1 = (((x + r) / CELL + m).ceil().max(0.0) as usize).min(g.n - 1);
    let j1 = (((y + r) / CELL + m).ceil().max(0.0) as usize).min(g.n - 1);
    for j in j0..(j1 + 1) {
        for i in i0..(i1 + 1) {
            let (px, py) = g.at(j * g.n + i);
            if (px - x) * (px - x) + (py - y) * (py - y) < r * r {
                g.flag[j * g.n + i] |= bit;
            }
        }
    }
}

pub fn drain(seed: &Seed, cache: &mut Cache) -> Grid {
    let half = ((seed.island as f64) / CELL).ceil() as usize + 1;
    let n = 2 * half + 1;
    // the distance to the nearest lake: the land falls to 0 there, and the way of the water leads through it
    let mut near = vec![1.0e9f32; n * n];
    let mut lakes: Vec<[f64; 3]> = Vec::new();
    let q = ((seed.island as f64) / REGION).ceil() as i32;
    for ry in -q..q {
        for rx in -q..q {
            if let Some(l) = lake_with(seed, &mut cache.towns, rx, ry) {
                let r = l.r * 0.6;
                lakes.push([l.x, l.y, r]);
                let m = half as f64;
                let w = r + ALTITUDE_REACH;
                let i0 = ((l.x - w) / CELL + m).floor().max(0.0) as usize;
                let j0 = ((l.y - w) / CELL + m).floor().max(0.0) as usize;
                let i1 = (((l.x + w) / CELL + m).ceil().max(0.0) as usize).min(n - 1);
                let j1 = (((l.y + w) / CELL + m).ceil().max(0.0) as usize).min(n - 1);
                for j in j0..(j1 + 1) {
                    for i in i0..(i1 + 1) {
                        let (dx, dy) = ((i as f64 - m) * CELL - l.x, (j as f64 - m) * CELL - l.y);
                        let d = ((dx * dx + dy * dy).sqrt() - r).max(0.0) as f32;
                        if d < near[j * n + i] {
                            near[j * n + i] = d;
                        }
                    }
                }
            }
        }
    }
    let mut g = Grid { n: n, h: vec![0.0f32; n * n], flag: vec![0u8; n * n], down: vec![0u32; n * n], rain: vec![0u32; n * n], order: Vec::new() };
    for k in 0..(n * n) {
        let (x, y) = g.at(k);
        g.down[k] = k as u32;
        let d = island::main_dist(seed.sh, seed.island, x, y);
        g.h[k] = if d <= 0.0 { -1.0 } else { (altitude_at(seed, x, y, d.min(near[k] as f64)) + crate::relief::height(seed, x, y)) as f32 };
    }
    mark(&mut g, 0.0, 0.0, SPAWN_DRY, DRY);
    let span = (TOWN_REGION as f64) * OMT_F;
    let t = ((seed.island as f64) / span).ceil() as i32 + 1;
    for ty in -t..(t + 1) {
        for tx in -t..(t + 1) {
            let town = town_at(seed, tx, ty);
            if town.ok {
                mark(&mut g, (town.cx as f64) * OMT_F, (town.cy as f64) * OMT_F, organic_radius(&town) + TOWN_DRY, DRY);
            }
        }
    }
    for l in lakes.iter() {
        mark(&mut g, l[0], l[1], l[2].max(0.75 * CELL), LAKE);
    }
    let mut heap = Heap { v: Vec::new() };
    let mut fill = vec![1.0e30f32; n * n];
    let mut bend = vec![0.0f32; n * n];
    for k in 0..(n * n) {
        if g.h[k] < 0.0 {
            g.flag[k] |= DONE;
            fill[k] = 0.0;
            heap.push(0.0, k as u32);
        } else {
            let (x, y) = g.at(k);
            let w = (2.0 * vnoise_t(seed.sh, 0x7f31, x, y, 6500.0) - 1.0).abs() + 0.5 * (2.0 * vnoise_t(seed.sh, 0x7f32, x, y, 2600.0) - 1.0).abs();
            bend[k] = 2.0 * w as f32;
        }
    }
    let ni = n as i64;
    let round = [(1i64, 0i64), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)];
    loop {
        let (_, k) = match heap.pop() {
            Some(t) => t,
            None => break,
        };
        let ku = k as usize;
        if g.h[ku] >= 0.0 {
            if g.flag[ku] & DONE != 0 {
                continue; // an older, dearer way to it
            }
            g.flag[ku] |= DONE;
            g.order.push(k);
        }
        let (i, j) = ((ku % n) as i64, (ku / n) as i64);
        for s in 0..8 {
            let (a, b) = (i + round[s].0, j + round[s].1);
            if a < 0 || b < 0 || a >= ni || b >= ni {
                continue;
            }
            let o = (b * ni + a) as usize;
            if g.flag[o] & (DONE | DRY) != 0 {
                continue;
            }
            // the longer and the higher the way, the dearer; over a level it wanders with the noise
            let step = if s < 4 { 1.0 } else { 1.4142 };
            let low = g.h[o].max(0.0) / LOW;
            let cost = fill[ku] + step * (0.15 + bend[o] + low);
            if cost >= fill[o] {
                continue;
            }
            fill[o] = cost;
            g.down[o] = k;
            heap.push(cost, o as u32);
        }
    }
    for q in 0..g.order.len() {
        let k = g.order[g.order.len() - 1 - q] as usize;
        g.rain[k] += 1;
        let d = g.down[k] as usize;
        if d != k {
            let r = g.rain[k];
            g.rain[d] += r;
        }
    }
    g
}
