// world - the ring of streamed chunks around the camera. A chunk lives in the slot (cx mod W, cy mod W); the nearest missing
// one is generated, at most a few per frame, so crossing into new country costs about the same every frame.

use worldgen::hash::Seed;
use worldgen::colour::Look;
use worldgen::roads::{floor_div, town_at, Town, OMT_F, TOWN_REGION};
use worldgen::terrain::Cache;

use crate::chunk::{build, surf, Chunk, LIFT_N};
use crate::gfx::Pal;

pub const R_MIN: i32 = 2;
pub const R_DEFAULT: i32 = 6;
pub const R_MAX: i32 = 14; // the most chunks loaded on each side of the camera chunk
pub const W: i32 = 29; // 2 * R_MAX + 1

pub struct World {
    pub seed: Seed,
    pub seed_idx: usize,
    pub live: u32,
    cache: Cache,
    look: Look,
    pub pal: Pal,
    pub slots: Vec<Chunk>,
    pub radius: i32, // view distance: chunks streamed and drawn on each side of the camera chunk
    pub organic: bool, // organic towns (worldgen::organic) instead of grid towns
}

pub fn slot_of(cx: i32, cy: i32) -> usize {
    let a = ((cx % W) + W) % W;
    let b = ((cy % W) + W) % W;
    (b * W + a) as usize
}

impl World {
    pub fn new(names: &str) -> World {
        let mut slots: Vec<Chunk> = Vec::new();
        for _i in 0..(W * W) {
            slots.push(Chunk::empty());
        }
        World { seed: Seed::new(names), seed_idx: 0, live: 0, cache: Cache::new(), look: Look::new(), pal: Pal::new(), slots: slots, radius: R_DEFAULT, organic: false }
    }

    // Starts over with another seed: every chunk is dropped.
    pub fn set_seed(&mut self, name: &str, idx: usize) {
        self.seed = Seed::new(name);
        self.seed_idx = idx;
        self.cache = Cache::new();
        self.cache.towns.organic = self.organic;
        for i in 0..self.slots.len() {
            self.slots[i] = Chunk::empty();
        }
        self.live = 0;
    }

    // Switches between grid and organic towns, in place: the seed stays, every chunk is dropped and generated again as the camera
    // needs it (the plans of the organic towns are kept: they do not depend on the option).
    pub fn set_organic(&mut self, on: bool) {
        self.organic = on;
        self.cache.towns.organic = on;
        for i in 0..self.slots.len() {
            self.slots[i] = Chunk::empty();
        }
        self.live = 0;
    }

    // Makes the plan of the nearest organic town around the camera that has none yet (one per call: a plan takes a few
    // milliseconds, so they are spread over frames instead of landing in the frame of the first chunk that needs one).
    pub fn prefetch_organic(&mut self, ccx: i32, ccy: i32) {
        if !self.organic {
            return;
        }
        let reach = ((self.radius + 1) as f64) * 1000.0 + 9000.0;
        let px = ((ccx as f64) + 0.5) * 1000.0;
        let py = ((ccy as f64) + 0.5) * 1000.0;
        let span = (TOWN_REGION as f64) * OMT_F;
        let rx = (px / span + 0.5).floor() as i32;
        let ry = (py / span + 0.5).floor() as i32;
        let mut best = 1.0e18;
        let mut found = false;
        let mut bt = Town::none(0, 0);
        for dy in -1..2 {
            for dx in -1..2 {
                let t = town_at(&self.seed, rx + dx, ry + dy);
                if !t.ok || self.cache.org.is_cached(&self.seed, t.tx, t.ty) {
                    continue;
                }
                let ex = (t.cx as f64) * OMT_F - px;
                let ey = (t.cy as f64) * OMT_F - py;
                let d = ex * ex + ey * ey;
                if d < best && d < reach * reach {
                    best = d;
                    bt = t;
                    found = true;
                }
            }
        }
        if found {
            self.cache.org.slot(&self.seed, &mut self.cache.lakes, &bt);
        }
    }

    pub fn has(&self, cx: i32, cy: i32) -> bool {
        let s = &self.slots[slot_of(cx, cy)];
        s.live && s.cx == cx && s.cy == cy
    }

    pub fn get(&self, cx: i32, cy: i32) -> Option<usize> {
        let i = slot_of(cx, cy);
        let s = &self.slots[i];
        if s.live && s.cx == cx && s.cy == cy {
            return Some(i);
        }
        None
    }

    fn build_at(&mut self, cx: i32, cy: i32) {
        let ch = build(&self.seed, &mut self.cache, &self.look, &self.pal, cx, cy);
        let i = slot_of(cx, cy);
        if !self.slots[i].live {
            self.live += 1;
        }
        self.slots[i] = ch;
    }

    // Builds the lake shape of the nearest region around the camera that has none yet (one per call: a shape takes a few
    // milliseconds, so they are spread over frames instead of landing in the frame that needs them).
    pub fn prefetch_lakes(&mut self, ccx: i32, ccy: i32) {
        let rx = floor_div(ccx, 8);
        let ry = floor_div(ccy, 8);
        let mut best = 1 << 20;
        let mut bx = 0;
        let mut by = 0;
        for dy in -3..4 {
            for dx in -3..4 {
                let d = dx * dx + dy * dy;
                if d < best && !self.cache.lakes.is_cached(&self.seed, rx + dx, ry + dy) {
                    best = d;
                    bx = dx;
                    by = dy;
                }
            }
        }
        if best != (1 << 20) {
            self.cache.lakes.slot(&self.seed, rx + bx, ry + by);
        }
    }

    // Makes sure the 3 x 3 chunks around (ccx, ccy) exist (whatever it costs), then generates up to `budget` more, nearest
    // first, inside the loaded square. Returns how many were generated.
    pub fn stream(&mut self, ccx: i32, ccy: i32, near: i32, budget: i32) -> i32 {
        let mut built = 0;
        for dy in -near..(near + 1) {
            for dx in -near..(near + 1) {
                if !self.has(ccx + dx, ccy + dy) {
                    self.build_at(ccx + dx, ccy + dy);
                    built += 1;
                }
            }
        }
        let mut n = 0;
        while n < budget {
            let mut best = 1 << 20;
            let mut bx = 0;
            let mut by = 0;
            let rad = self.radius;
            for dy in -rad..(rad + 1) {
                for dx in -rad..(rad + 1) {
                    let d = dx * dx + dy * dy;
                    if d < best && !self.has(ccx + dx, ccy + dy) {
                        best = d;
                        bx = dx;
                        by = dy;
                    }
                }
            }
            if best == (1 << 20) {
                break;
            }
            self.build_at(ccx + bx, ccy + by);
            n += 1;
            built += 1;
        }
        built
    }

    // Height of the terrain mesh at a point, 0 where its chunk is not loaded.
    pub fn surface(&self, gx: f64, gy: f64) -> f64 {
        let cx = (gx / 1000.0).floor() as i32;
        let cy = (gy / 1000.0).floor() as i32;
        match self.get(cx, cy) {
            Some(i) => surf(&self.slots[i].hn, gx - (cx as f64) * 1000.0, gy - (cy as f64) * 1000.0),
            None => 0.0,
        }
    }

    // Height of what is drawn to stand on: the terrain mesh, or the road surface where there is one.
    pub fn footing(&self, gx: f64, gy: f64) -> f64 {
        let cx = (gx / 1000.0).floor() as i32;
        let cy = (gy / 1000.0).floor() as i32;
        match self.get(cx, cy) {
            Some(i) => {
                let c = &self.slots[i];
                let lx = gx - (cx as f64) * 1000.0;
                let ly = gy - (cy as f64) * 1000.0;
                let mut h = surf(&c.hn, lx, ly);
                if c.lift.len() == LIFT_N * LIFT_N {
                    let n = LIFT_N as f64;
                    let xi = ((lx * n / 1000.0) as usize).min(LIFT_N - 1);
                    let yi = ((ly * n / 1000.0) as usize).min(LIFT_N - 1);
                    h += c.lift[yi * LIFT_N + xi] as f64;
                }
                h
            }
            None => 0.0,
        }
    }
}
