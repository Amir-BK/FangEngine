// fardetail - what the far height map (farmap.rs, a texel every 60 m) cannot hold of the mountains, for the ground just beyond the chunks.
//
// A mountain's crest is a crease: between two texels the far map draws a straight line below it, by up to 19 m on the island, whose ranges are
// finer than the continent's. When the chunks came, the summit grew. So this map holds the difference, relief::height minus the
// far map's own reading of it (bilinear between its texel centres), at a texel every 7.5 m round the camera, and far.frag adds it, less
// and less with the distance. It is a pure function of the seed and the place, and 0 wherever the mountain layer is: no road, town, lake or
// airfield is on that, so everything that stands on the far map's ground stays right.
//
// N x N texels, aligned to whole texels in world space. Moving on, a new map is made in a back buffer, some texels a frame (a budget, no
// clock: a run is a function of its input); what the map in use already has is copied.

use worldgen::hash::Seed;
use worldgen::relief;

use crate::farmap;

pub const N: usize = 1024;
pub const TEXEL: f64 = 250.0; // game units a texel (7.5 m)
pub const ZERO: f64 = 32768.0; // stored as difference + ZERO, one game unit a step
const RATIO: i64 = 8; // farmap::TEXEL / TEXEL
const BLOCKS: usize = N / 8 + 2; // the far map's texels along a side, with those round it
const COST_COPY: usize = 32; // so many copied texels cost as much as one made

pub fn extent() -> f64 {
    (N as f64) * TEXEL
}

pub struct Detail {
    pub ix: i64, // the corner in whole texels of the world, a multiple of RATIO
    pub iy: i64,
    pub valid: bool,
    pub delta: Vec<u16>, // N x N, row (world y) then column (world x)
    pub top: f64,        // the largest difference, game units
}

impl Detail {
    fn new() -> Detail {
        Detail { ix: 0, iy: 0, valid: false, delta: vec![ZERO as u16; N * N], top: 0.0 }
    }

    // How far a point is from the middle, game units, the larger axis.
    pub fn off_centre(&self, x: f64, y: f64) -> f64 {
        let half = extent() * 0.5;
        (x - ((self.ix as f64) * TEXEL + half)).abs().max((y - ((self.iy as f64) * TEXEL + half)).abs())
    }

    // The difference at a point, game units (the shader's reading: bilinear between texel centres, held at the edge).
    pub fn at(&self, x: f64, y: f64) -> f64 {
        let last = (N - 2) as f64;
        let gx = (x / TEXEL - (self.ix as f64) - 0.5).max(0.0).min(last + 0.999);
        let gy = (y / TEXEL - (self.iy as f64) - 0.5).max(0.0).min(last + 0.999);
        let i = gx.floor() as usize;
        let j = gy.floor() as usize;
        let u = gx - gx.floor();
        let v = gy - gy.floor();
        let k = j * N + i;
        let a = (self.delta[k] as f64) * (1.0 - u) + (self.delta[k + 1] as f64) * u;
        let b = (self.delta[k + N] as f64) * (1.0 - u) + (self.delta[k + N + 1] as f64) * u;
        a * (1.0 - v) + b * v - ZERO
    }
}

pub struct DetailBaker {
    pub front: Detail, // in use
    pub back: Detail,  // being made
    pub active: bool,
    seed: Seed,
    row: usize, // the next texel to make
    col: usize,
    coarse: Vec<f64>, // the mountain layer at the far map's texel centres round the row of blocks being made (two rows)
    coarse_row: i64,  // which row of blocks that is
}

impl DetailBaker {
    pub fn new() -> DetailBaker {
        DetailBaker { front: Detail::new(), back: Detail::new(), active: false, seed: Seed::new(""), row: 0, col: 0, coarse: vec![0.0f64; 2 * BLOCKS], coarse_row: i64::MIN }
    }

    fn same_world(&self, seed: &Seed) -> bool {
        self.seed.sh == seed.sh && self.seed.relief == seed.relief && self.seed.island == seed.island
    }

    // Is the map in use one of this world, with its middle within `reach` of the point?
    pub fn covers(&self, seed: &Seed, x: f64, y: f64, reach: f64) -> bool {
        self.front.valid && self.same_world(seed) && self.front.off_centre(x, y) <= reach
    }

    pub fn start(&mut self, seed: &Seed, x: f64, y: f64) {
        if !self.same_world(seed) {
            self.front.valid = false;
        }
        self.seed = *seed;
        let half = (N / 2) as i64;
        self.back.ix = ((x / farmap::TEXEL).floor() as i64) * RATIO - half;
        self.back.iy = ((y / farmap::TEXEL).floor() as i64) * RATIO - half;
        self.back.valid = false;
        self.back.top = 0.0;
        self.row = 0;
        self.col = 0;
        self.coarse_row = i64::MIN;
        self.active = true;
    }

    // The mountain layer at the two rows of the far map's texel centres on either side of texel row `j` of the map being made.
    fn fill_coarse(&mut self, j: usize) {
        // the row of centres at or before the middle of texel j: (iy + j + 0.5) / 8 - 0.5
        let at = (self.back.iy + (j as i64) - 4).div_euclid(RATIO);
        if at == self.coarse_row {
            return;
        }
        let first = self.back.ix.div_euclid(RATIO) - 1;
        for r in 0..2usize {
            if r == 0 && at == self.coarse_row.saturating_add(1) {
                for i in 0..BLOCKS {
                    self.coarse[i] = self.coarse[BLOCKS + i];
                }
                continue;
            }
            let y = ((at + (r as i64)) as f64 + 0.5) * farmap::TEXEL;
            for i in 0..BLOCKS {
                let x = ((first + (i as i64)) as f64 + 0.5) * farmap::TEXEL;
                self.coarse[r * BLOCKS + i] = relief::height(&self.seed, x, y);
            }
        }
        self.coarse_row = at;
    }

    // Makes about `budget` texels more; true when the map is complete.
    pub fn step(&mut self, budget: usize) -> bool {
        if !self.active {
            return false;
        }
        let limit = budget.saturating_mul(COST_COPY);
        let mut spent = 0usize;
        while spent < limit && self.row < N {
            let j = self.row;
            if self.col == 0 {
                self.fill_coarse(j);
            }
            let wy = self.back.iy + (j as i64);
            let y = ((wy as f64) + 0.5) * TEXEL;
            let fj = wy - self.front.iy;
            let has_row = self.front.valid && fj >= 0 && fj < (N as i64);
            // where between the two rows of centres
            let v = ((wy - 4 - self.coarse_row * RATIO) as f64 + 0.5) / (RATIO as f64);
            let end = (self.col + 128).min(N);
            for i in self.col..end {
                let wx = self.back.ix + (i as i64);
                let fi = wx - self.front.ix;
                let s = if has_row && fi >= 0 && fi < (N as i64) {
                    spent += 1;
                    self.front.delta[(fj as usize) * N + (fi as usize)]
                } else {
                    spent += COST_COPY;
                    let gx = (i + 4) / 8; // the centre before it: BLOCKS counts from the one before the corner's
                    let u = (((i + 4) % 8) as f64 + 0.5) / (RATIO as f64);
                    let a = self.coarse[gx] * (1.0 - u) + self.coarse[gx + 1] * u;
                    let b = self.coarse[BLOCKS + gx] * (1.0 - u) + self.coarse[BLOCKS + gx + 1] * u;
                    let real = relief::height(&self.seed, ((wx as f64) + 0.5) * TEXEL, y);
                    (real - (a * (1.0 - v) + b * v) + ZERO + 0.5).max(0.0).min(65535.0) as u16
                };
                self.back.top = self.back.top.max((s as f64) - ZERO);
                self.back.delta[j * N + i] = s;
            }
            self.col = end;
            if end >= N {
                self.col = 0;
                self.row += 1;
            }
        }
        self.back.valid = self.row >= N;
        self.back.valid
    }

    // How many texels are still to be made (at most: some may only be copied).
    pub fn left(&self) -> usize {
        (N - self.row) * N - self.col
    }

    // The finished map becomes the one in use.
    pub fn swap(&mut self) {
        std::mem::swap(&mut self.front, &mut self.back);
        self.active = false;
        self.back.valid = false;
    }

    // The whole map at once.
    pub fn bake_now(&mut self, seed: &Seed, x: f64, y: f64) {
        self.start(seed, x, y);
        while !self.step(N * N) {}
        self.swap();
    }
}

// Rows j0 to j1 (not included) as the bytes of a texture of the far height map's kind (farmap::KIND_*).
pub fn pack_rows(d: &Detail, kind: u32, j0: usize, j1: usize, out: &mut Vec<u8>) {
    out.clear();
    for k in (j0 * N)..(j1 * N) {
        let h = d.delta[k];
        if kind == farmap::KIND_R16 {
            out.push((h & 255) as u8);
            out.push((h >> 8) as u8);
        } else if kind == farmap::KIND_R32 {
            let b = ((h as f32) / 65535.0).to_bits();
            out.push((b & 255) as u8);
            out.push(((b >> 8) & 255) as u8);
            out.push(((b >> 16) & 255) as u8);
            out.push((b >> 24) as u8);
        } else {
            out.push((h >> 8) as u8);
            out.push((h & 255) as u8);
            out.push(0);
            out.push(255);
        }
    }
}
