// farmap - the height map and the colour map behind the distant terrain (the far pass of fangvk, worldvk's FANG_VK_FAR=1).
//
// Two square maps of N x N texels, TEXEL game units a texel, centred on the camera and aligned to whole texels in world space (so a
// point of the world has the same height and colour in every map that covers it, and re-centring the map moves nothing). Heights and
// colours are pure functions of the seed and the point (no `Ctx`, which costs a few milliseconds a chunk):
//   height: the long-wave altitude and the hill layer of the legacy field (the hills' regional factor guessed from the biome and the
//           forest share), plus the mountain layer when it is on; a shallow basin round every lake, below zero at its water;
//   colour: the middle grass tone with a slow patchwork of lush and dry, the three biome grounds blended by weight, then
//           relief_colour and mountain_colour by height and slope exactly as chunk.rs does, as 8-bit sRGB (what the vertices
//           hold); the alpha byte is the share of forest, which the shader tints in with distance (from the edge of the chunk view,
//           where the ground between the trees is the bare ground colour).
// A bake takes a few rows a call (`FarBaker::step`), so the host spreads it over frames by count: no clock in here. No drawing.
//
// Water. A lake is at most a few texels across, so a height that says only "wet" or "dry" at a texel's centre loses the small ones and
// draws the rest as blocks. The heights round a lake are therefore LAKE_BASIN * (q - BASIN_SHORE) with q = (d^2 - R^2) / TEXEL^2, d the
// distance to the lake's centre and R the radius of its water (the least q where two lakes are near). The bilinear value of a quadratic
// lies above it by exactly u(1-u) + v(1-v) texels^2 (u, v the place in the cell), which far.frag takes off: the shore it draws is the
// disc itself, however small and wherever it lies among the texels. No extra channel on the GPU; dry land is never below zero. The map
// keeps q beside the heights for `Layer::ground_at`, which has to know the water as the pass draws it.

use worldgen::biome::{field_weights, Weights};
use worldgen::colour::{mix3, mountain_colour, relief_colour, Look, Rgb};
use worldgen::hash::Seed;
use worldgen::noise::{clamp01, smooth, soft_min, vnoise2};
use worldgen::relief;
use worldgen::terrain::{altitude_with, hills_raw, spawn_mask, GUARD, HEIGHT_SCALE, HILL_CAP, REACH};
use worldgen::zones::{forest_score, lake_for_region, Lobes, REGION};

use crate::chunk::WATER_Y;
use crate::gfx::Pal;

pub const N: usize = 2048; // texels a side
pub const TEXEL: f64 = 2000.0; // game units a texel (60 m)
pub const HSPAN: f64 = 65535.0; // heights are stored as (h + HZERO) / HSPAN in 16 bits (one game unit a step: tops at 1,960 m)
pub const HZERO: f64 = 32.0;
pub const LAKE_SHARE: f64 = 0.75; // the disc the altitude falls off to, of the radius lake_for_region gives
pub const LAKE_WATER: f64 = 0.65; // the radius of the water, of the same: the disc closest in area to the chunks' irregular lake
pub const LAKE_BASIN: f64 = 12.0; // game units of height a texel^2 of q (see the top; far.frag has this and BASIN_SHORE)
pub const BASIN_SHORE: f64 = 0.75; // q at height zero; above 0.5, the most the shader takes off, so that dry land stays dry
const BASIN_KEEP: f64 = 4.8; // up to this q the height is the basin itself (every corner of a cell that a shore crosses is below it)
const BASIN_END: f64 = 8.0; // from this q it is the land's own, blended between
const SHORE_KEEP: f64 = 0.25; // q up to which `ground_at` calls a point shore (about 10 m out from the water)
const Q_ZERO: f64 = 2.0; // q is kept as (q + Q_ZERO) * Q_STEPS in a byte
const Q_STEPS: f64 = 32.0;

// What `FarBaker::step_budget` counts, in units of about a quarter of a microsecond (rustc -O on a desktop CPU): a texel's height,
// a texel's colour, what a colour texel on a mountain costs on top (relief::slope_at), and filling one more row of the lake table.
const COST_HEIGHT: usize = 2;
const COST_COLOUR: usize = 1;
const COST_MOUNTAIN: usize = 2;
const COST_LAKES: usize = 1300;
const SEGMENT: usize = 256; // texels of a row made between two looks at the budget

pub const KIND_R16: u32 = 0; // pack_height: R16_UNORM
pub const KIND_R32: u32 = 1; // R32_SFLOAT, the same 0..1 value
pub const KIND_RGBA8: u32 = 2; // high byte in red, low byte in green, alpha 255

// The width of a map in game units.
pub fn extent() -> f64 {
    (N as f64) * TEXEL
}

// What `Layer::ground_at` reports about a point.
#[derive(Clone, Copy)]
pub struct Ground {
    pub h: f64,
    pub slope: f64,
    pub low: f64,
    pub share: f64,
}

// One map: where it is, which world it is of, and its texels.
pub struct Layer {
    pub ox: f64, // the world position of the corner (the lowest x and y), game units, a multiple of TEXEL
    pub oy: f64,
    pub sh: u32, // the seed hash and relief switch it was baked for
    pub relief: bool,
    pub valid: bool,
    pub height: Vec<u16>, // N x N, row j (world y) then column i (world x)
    pub color: Vec<u8>,   // N x N x 4: sRGB red, green, blue, share of forest (0..255)
    pub shore: Vec<u8>,   // N x N: q of the nearest lake as a byte (255: none near); not uploaded
}

impl Layer {
    pub fn new() -> Layer {
        Layer { ox: 0.0, oy: 0.0, sh: 0, relief: false, valid: false, height: vec![0u16; N * N], color: vec![0u8; N * N * 4], shore: vec![255u8; N * N] }
    }

    // The highest texel, game units.
    pub fn highest(&self) -> f64 {
        let mut top = 0u16;
        for k in 0..(N * N) {
            if self.height[k] > top {
                top = self.height[k];
            }
        }
        (top as f64) * HSPAN / 65535.0 - HZERO
    }

    // The height of the map's surface at texel (i, j), game units (clamped to the map).
    pub fn texel_height(&self, i: i32, j: i32) -> f64 {
        let ii = (i.max(0) as usize).min(N - 1);
        let jj = (j.max(0) as usize).min(N - 1);
        (self.height[jj * N + ii] as f64) * HSPAN / 65535.0 - HZERO
    }

    // Bilinear height at a world point, as the sampler of the far shader reads it (texel centres at half texels).
    pub fn height_at(&self, x: f64, y: f64) -> f64 {
        let gx = (x - self.ox) / TEXEL - 0.5;
        let gy = (y - self.oy) / TEXEL - 0.5;
        let fi = gx.floor();
        let fj = gy.floor();
        let u = gx - fi;
        let v = gy - fj;
        let i = fi as i32;
        let j = fj as i32;
        (self.texel_height(i, j) * (1.0 - u) + self.texel_height(i + 1, j) * u) * (1.0 - v) + (self.texel_height(i, j + 1) * (1.0 - u) + self.texel_height(i + 1, j + 1) * u) * v
    }

    // Bilinear colour at a world point: 8-bit sRGB red, green, blue and forest share, 0..255 as floats.
    pub fn color_at(&self, x: f64, y: f64) -> [f64; 4] {
        let gx = (x - self.ox) / TEXEL - 0.5;
        let gy = (y - self.oy) / TEXEL - 0.5;
        let fi = gx.floor();
        let fj = gy.floor();
        let u = gx - fi;
        let v = gy - fj;
        let i = fi as i32;
        let j = fj as i32;
        let mut out = [0.0f64; 4];
        for c in 0..4 {
            let a = self.texel_channel(i, j, c);
            let b = self.texel_channel(i + 1, j, c);
            let d = self.texel_channel(i, j + 1, c);
            let e = self.texel_channel(i + 1, j + 1, c);
            out[c] = (a * (1.0 - u) + b * u) * (1.0 - v) + (d * (1.0 - u) + e * u) * v;
        }
        out
    }

    // What the far map says about the ground at a world point, from the one bilinear cell that holds it (so a caller that wants the height,
    // the slope, the lowest corner and the forest share pays for four texel reads, not four calls): `h` is `height_at`, `slope` the rise over
    // the run of that cell's surface at the point, `low` the lowest of the cell's four heights, `share` the share of forest (0..1,
    // bilinear). In a cell by a lake the heights are the basin's and not the land's (see the top), so there `low` tells of the water
    // instead: below WATER_Y where the pass draws water at the point, below WATER_Y + 5 within about 10 m of it, higher everywhere else;
    // and `h` is not below zero on dry ground, where the basin dips under it (a caller takes h < 0 for water). None where the cell is not
    // inside the map (a point within a texel of its edge).
    pub fn ground_at(&self, x: f64, y: f64) -> Option<Ground> {
        let gx = (x - self.ox) / TEXEL - 0.5;
        let gy = (y - self.oy) / TEXEL - 0.5;
        let fi = gx.floor();
        let fj = gy.floor();
        if fi < 0.0 || fj < 0.0 || fi + 1.0 > ((N - 1) as f64) || fj + 1.0 > ((N - 1) as f64) {
            return None;
        }
        let u = gx - fi;
        let v = gy - fj;
        let i = fi as usize;
        let j = fj as usize;
        let k00 = j * N + i;
        let k10 = k00 + 1;
        let k01 = k00 + N;
        let k11 = k01 + 1;
        let h00 = (self.height[k00] as f64) * HSPAN / 65535.0 - HZERO;
        let h10 = (self.height[k10] as f64) * HSPAN / 65535.0 - HZERO;
        let h01 = (self.height[k01] as f64) * HSPAN / 65535.0 - HZERO;
        let h11 = (self.height[k11] as f64) * HSPAN / 65535.0 - HZERO;
        let mut h = (h00 * (1.0 - u) + h10 * u) * (1.0 - v) + (h01 * (1.0 - u) + h11 * u) * v;
        let dx = ((h10 - h00) * (1.0 - v) + (h11 - h01) * v) / TEXEL;
        let dy = ((h01 - h00) * (1.0 - u) + (h11 - h10) * u) / TEXEL;
        let a00 = self.color[k00 * 4 + 3] as f64;
        let a10 = self.color[k10 * 4 + 3] as f64;
        let a01 = self.color[k01 * 4 + 3] as f64;
        let a11 = self.color[k11 * 4 + 3] as f64;
        let share = ((a00 * (1.0 - u) + a10 * u) * (1.0 - v) + (a01 * (1.0 - u) + a11 * u) * v) / 255.0;
        let mut low = h00.min(h10).min(h01).min(h11);
        let s00 = self.shore[k00];
        let s10 = self.shore[k10];
        let s01 = self.shore[k01];
        let s11 = self.shore[k11];
        if (s00.min(s10).min(s01).min(s11) as f64) / Q_STEPS - Q_ZERO < BASIN_KEEP {
            // the disc back from the four texels, as far.frag has it
            let q = (((s00 as f64) * (1.0 - u) + (s10 as f64) * u) * (1.0 - v) + ((s01 as f64) * (1.0 - u) + (s11 as f64) * u) * v) / Q_STEPS - Q_ZERO - u * (1.0 - u) - v * (1.0 - v);
            low = WATER_Y + q * (5.0 / SHORE_KEEP);
            if q >= 0.0 {
                h = h.max(0.0);
            }
        }
        Some(Ground { h: h, slope: (dx * dx + dy * dy).sqrt(), low: low, share: share })
    }

    fn texel_channel(&self, i: i32, j: i32, c: usize) -> f64 {
        let ii = (i.max(0) as usize).min(N - 1);
        let jj = (j.max(0) as usize).min(N - 1);
        let k = (jj * N + ii) * 4 + c.min(3);
        self.color[k] as f64
    }
}

// The height texels as the bytes of a texture of the given kind (KIND_*), N x N texels, rows from the top (low y first).
pub fn pack_height(layer: &Layer, kind: u32, out: &mut Vec<u8>) {
    pack_height_rows(layer, kind, 0, N, out);
}

// The same for the rows j0 to j1 (not included) only.
pub fn pack_height_rows(layer: &Layer, kind: u32, j0: usize, j1: usize, out: &mut Vec<u8>) {
    out.clear();
    for k in (j0 * N)..(j1 * N) {
        let v = layer.height[k];
        if kind == KIND_R16 {
            out.push((v & 255) as u8);
            out.push((v >> 8) as u8);
        } else if kind == KIND_R32 {
            let b = ((v as f32) / 65535.0).to_bits();
            out.push((b & 255) as u8);
            out.push(((b >> 8) & 255) as u8);
            out.push(((b >> 16) & 255) as u8);
            out.push((b >> 24) as u8);
        } else {
            out.push((v >> 8) as u8);
            out.push((v & 255) as u8);
            out.push(0u8);
            out.push(255u8);
        }
    }
}

// The share of forest at a point, 0..1: forest_score is above FOREST_THRESHOLD (0.43) in a forest.
pub fn forest_share(seed: &Seed, lobes: &mut Lobes, x: f64, y: f64) -> f64 {
    let s = forest_score(seed, lobes, x, y);
    smooth(clamp01((s - 0.33) / 0.3))
}

// The height of the ground at a point, game units: terrain.rs's relief node without the pads, the ditches and the lakes' fade of
// the altitude, with the hills' regional factor (biome factor times the zone factor, forest 1 and plain 0.7) from the weights.
pub fn point_height(seed: &Seed, x: f64, y: f64, w: &Weights, forest: f64, water_d: f64) -> f64 {
    let sh = seed.sh;
    let mask = spawn_mask(x, y);
    let mut h = altitude_with(sh, x, y, water_d);
    let factor = (w.temperate + 0.6 * w.desert + 0.1 * w.swamp) * (0.7 + 0.3 * forest);
    let raw = hills_raw(sh, x, y, 0.0, factor);
    h += soft_min(raw, HILL_CAP * (REACH - GUARD)) * mask;
    if seed.relief {
        h += relief::height_at(sh, x, y);
    }
    h.max(0.0)
}

// The ground colour of a point before the relief tones (linear): the middle grass tone, patches of lush and dry on a 6 km scale (the
// small patches of the chunks average out), the biome grounds blended by weight.
pub fn base_colour(seed: &Seed, look: &Look, x: f64, y: f64, w: &Weights) -> Rgb {
    let o = (seed.sh % 997) as f64;
    let n = vnoise2(x / 6000.0 + 3.0 + o, y / 6000.0 - 5.0 - o * 0.37, 51);
    let mut c = mix3(look.tones[1], look.cover_soil, 0.12); // the chunks' patches of litter and bare soil, on average
    if n > 0.5 {
        c = mix3(c, look.cover_lush, (n - 0.5) * 0.7);
    } else {
        c = mix3(c, look.cover_dry, (0.5 - n) * 0.5);
    }
    let wd = w.desert;
    let ws = w.swamp;
    if wd > 0.0 || ws > 0.0 {
        let patch = vnoise2(x / 7000.0 + 3.0, y / 7000.0 - 7.0, 5);
        let sand = mix3(look.sand[1], look.ochre, (patch - 0.55).max(0.0) * 0.8);
        let olive = look.swamp[1];
        let wt = 1.0 - wd - ws;
        c = [c[0] * wt + sand[0] * wd + olive[0] * ws, c[1] * wt + sand[1] * wd + olive[1] * ws, c[2] * wt + sand[2] * wd + olive[2] * ws];
    }
    c
}

// The baker: a map being made in `back` while `front` is the one in use. Rows are made a few at a time (`step`) or in pieces of rows
// by a cost budget (`step_budget`): heights one row ahead of the colours, which need the neighbouring rows for the slope.
pub struct FarBaker {
    pub front: Layer,
    pub back: Layer,
    pub active: bool,
    pub h_rows: usize, // rows of `back` with their heights
    pub c_rows: usize, // rows of `back` with their colours
    h_cols: usize,     // texels of row h_rows made by step_budget so far, and of row c_rows
    c_cols: usize,
    seed: Seed,
    look: Look,
    lobes: Lobes,
    lake_ry: i32,
    lake_rx0: i32,
    lake_nreg: usize,
    lakes: Vec<[f64; 3]>, // the lake of each region round the current row of regions, 3 rows: x, y, radius as rolled (0: none)
}

impl FarBaker {
    pub fn new() -> FarBaker {
        FarBaker {
            front: Layer::new(),
            back: Layer::new(),
            active: false,
            h_rows: 0,
            c_rows: 0,
            h_cols: 0,
            c_cols: 0,
            seed: Seed::new("far"),
            look: Look::new(),
            lobes: Lobes::new(),
            lake_ry: 0,
            lake_rx0: 0,
            lake_nreg: 0,
            lakes: Vec::new(),
        }
    }

    // The world position of the corner of the map centred (as near as whole texels allow) on a point.
    pub fn corner_for(c: f64) -> f64 {
        ((c / TEXEL).floor() - ((N / 2) as f64)) * TEXEL
    }

    // Starts a bake for a seed, centred on a world point (game units). Throws away one in progress.
    pub fn start(&mut self, seed: &Seed, cam_x: f64, cam_y: f64) {
        self.seed = *seed;
        self.back.ox = FarBaker::corner_for(cam_x);
        self.back.oy = FarBaker::corner_for(cam_y);
        self.back.sh = seed.sh;
        self.back.relief = seed.relief;
        self.back.valid = false;
        self.active = true;
        self.h_rows = 0;
        self.c_rows = 0;
        self.h_cols = 0;
        self.c_cols = 0;
        self.lake_ry = 0x7fffffff;
        self.lobes = Lobes::new();
    }

    // Makes up to `rows` more rows; true when the map is complete (call `swap` then).
    pub fn step(&mut self, pal: &Pal, rows: usize) -> bool {
        if !self.active {
            return false;
        }
        let hend = (self.h_rows + rows).min(N);
        while self.h_rows < hend {
            let j = self.h_rows;
            self.height_row(j, 0, N);
            self.h_rows += 1;
        }
        // a colour row needs the heights of the row after it (unless it is the last)
        let cend = if self.h_rows >= N { N } else { self.h_rows.max(1) - 1 };
        while self.c_rows < cend {
            let j = self.c_rows;
            self.colour_row(pal, j, 0, N);
            self.c_rows += 1;
        }
        if self.c_rows >= N {
            self.back.valid = true;
            return true;
        }
        false
    }

    // Makes about `budget` cost units (see COST_HEIGHT) more of the map, in pieces of a row, so that a step costs about the same
    // wherever it falls; true when the map is complete. The map is the same whatever the budgets. Not to be mixed with `step` within
    // one bake.
    pub fn step_budget(&mut self, pal: &Pal, budget: usize) -> bool {
        if !self.active {
            return false;
        }
        let mut spent = 0usize;
        while spent < budget && self.c_rows < N {
            // a colour row needs the heights of the row after it (unless it is the last)
            let cend = if self.h_rows >= N { N } else { self.h_rows.max(1) - 1 };
            if self.c_rows < cend {
                let j = self.c_rows;
                let i0 = self.c_cols;
                let i1 = (i0 + SEGMENT).min(N);
                let mountain = self.colour_row(pal, j, i0, i1);
                spent += (i1 - i0) * COST_COLOUR + mountain * COST_MOUNTAIN;
                self.c_cols = i1;
                if i1 >= N {
                    self.c_cols = 0;
                    self.c_rows += 1;
                }
            } else {
                let j = self.h_rows;
                let i0 = self.h_cols;
                let i1 = (i0 + SEGMENT).min(N);
                if i0 == 0 {
                    let y = self.back.oy + ((j as f64) + 0.5) * TEXEL;
                    if (y / REGION).floor() as i32 != self.lake_ry {
                        // the first row of a bake fills all three rows of the table, later ones slide it by one
                        spent += if j == 0 { 3 * COST_LAKES } else { COST_LAKES };
                    }
                }
                self.height_row(j, i0, i1);
                spent += (i1 - i0) * COST_HEIGHT;
                self.h_cols = i1;
                if i1 >= N {
                    self.h_cols = 0;
                    self.h_rows += 1;
                }
            }
        }
        if self.c_rows >= N {
            self.back.valid = true;
            return true;
        }
        false
    }

    // What is left of the bake in cost units, without the extras for mountains and the lake table (under a tenth more on the maps
    // measured).
    pub fn cost_left(&self) -> usize {
        ((N - self.h_rows) * N - self.h_cols) * COST_HEIGHT + ((N - self.c_rows) * N - self.c_cols) * COST_COLOUR
    }

    // The finished map becomes the one in use.
    pub fn swap(&mut self) {
        std::mem::swap(&mut self.front, &mut self.back);
        self.active = false;
        self.back.valid = false;
    }

    // The whole bake at once (start-up, a new seed, a teleport).
    pub fn bake_now(&mut self, pal: &Pal, seed: &Seed, cam_x: f64, cam_y: f64) {
        self.start(seed, cam_x, cam_y);
        while !self.step(pal, 64) {}
        self.swap();
    }

    // Is the map in use the right one for this seed, and is the point within `reach` game units of its centre (both axes)?
    pub fn covers(&self, seed: &Seed, x: f64, y: f64, reach: f64) -> bool {
        if !self.front.valid || self.front.sh != seed.sh || self.front.relief != seed.relief {
            return false;
        }
        let cx = self.front.ox + extent() * 0.5;
        let cy = self.front.oy + extent() * 0.5;
        (x - cx).abs() <= reach && (y - cy).abs() <= reach
    }

    // The lake discs of the three rows of regions round the one that holds world y (the altitude falls off to 0 within 8 km of water, a
    // region is 8 km wide, so the neighbours are all that count): table row r is region row ry - 1 + r, column k region lake_rx0 + k.
    fn ensure_lakes(&mut self, y: f64) {
        let ry = (y / REGION).floor() as i32;
        if ry == self.lake_ry {
            return;
        }
        let nreg = ((extent() / REGION).ceil() as usize) + 4;
        self.lake_rx0 = (self.back.ox / REGION).floor() as i32 - 1;
        self.lake_nreg = nreg;
        let mut first = 0usize;
        if ry - 1 == self.lake_ry && self.lakes.len() == 3 * nreg {
            // one region row on: the table slides
            for k in 0..(2 * nreg) {
                self.lakes[k] = self.lakes[k + nreg];
            }
            first = 2;
        } else {
            self.lakes.clear();
            for _k in 0..(3 * nreg) {
                self.lakes.push([0.0, 0.0, 0.0]);
            }
        }
        for r in first..3 {
            for k in 0..nreg {
                let rx = self.lake_rx0 + (k as i32);
                let at = r * nreg + k;
                if at < self.lakes.len() {
                    match lake_for_region(&self.seed, rx, ry - 1 + (r as i32)) {
                        Some(l) => self.lakes[at] = [l.x, l.y, l.r],
                        None => self.lakes[at] = [0.0, 0.0, 0.0],
                    }
                }
            }
        }
        self.lake_ry = ry;
    }

    // The distance from (x, y) to the nearest of the discs the altitude falls off to (negative inside; 1e12 with no lake in the nine
    // regions round it) at [0], and the least q = (d^2 - R^2) / TEXEL^2 of their water discs (see the top) at [1].
    fn lake_near(&self, x: f64, y: f64) -> [f64; 2] {
        let k0 = (x / REGION).floor() as i32 - self.lake_rx0;
        let mut best = 1.0e12;
        let mut low = 1.0e12;
        for r in 0..3usize {
            for dk in -1..2 {
                let k = k0 + dk;
                if k < 0 || (k as usize) >= self.lake_nreg {
                    continue;
                }
                let at = r * self.lake_nreg + (k as usize);
                if at >= self.lakes.len() {
                    continue;
                }
                let l = self.lakes[at];
                if l[2] <= 0.0 {
                    continue;
                }
                let dx = x - l[0];
                let dy = y - l[1];
                let d = (dx * dx + dy * dy).sqrt() - l[2] * LAKE_SHARE;
                if d < best {
                    best = d;
                }
                let rw = l[2] * LAKE_WATER;
                let q = (dx * dx + dy * dy - rw * rw) / (TEXEL * TEXEL);
                if q < low {
                    low = q;
                }
            }
        }
        [best, low]
    }

    // The texels i0 to i1 (not included) of row j.
    fn height_row(&mut self, j: usize, i0: usize, i1: usize) {
        let jj = j.min(N - 1);
        let y = self.back.oy + ((jj as f64) + 0.5) * TEXEL;
        self.ensure_lakes(y);
        let seed = self.seed;
        for i in i0..i1 {
            let x = self.back.ox + ((i as f64) + 0.5) * TEXEL;
            let w = field_weights(seed.sh, x, y);
            let fo = forest_share(&seed, &mut self.lobes, x, y);
            let lk = self.lake_near(x, y);
            let mut h = point_height(&seed, x, y, &w, fo, lk[0]);
            if lk[1] < BASIN_END {
                let basin = LAKE_BASIN * (lk[1] - BASIN_SHORE);
                let land = smooth(clamp01((lk[1] - BASIN_KEEP) / (BASIN_END - BASIN_KEEP)));
                h = basin + (h - basin) * land;
            }
            let s = ((h + HZERO) / HSPAN * 65535.0 + 0.5).max(0.0).min(65535.0);
            self.back.height[jj * N + i] = s as u16;
            self.back.shore[jj * N + i] = ((lk[1] + Q_ZERO) * Q_STEPS + 0.5).max(0.0).min(255.0) as u8;
            self.back.color[(jj * N + i) * 4 + 3] = (fo * 255.0 + 0.5) as u8;
        }
    }

    // The texels i0 to i1 (not included) of row j; how many of them are on a mountain.
    fn colour_row(&mut self, pal: &Pal, j: usize, i0: usize, i1: usize) -> usize {
        let jj = j.min(N - 1);
        let y = self.back.oy + ((jj as f64) + 0.5) * TEXEL;
        let seed = self.seed;
        let mut mountain = 0usize;
        for i in i0..i1 {
            let x = self.back.ox + ((i as f64) + 0.5) * TEXEL;
            let ii = i as i32;
            let jv = jj as i32;
            let h = self.back.texel_height(ii, jv).max(0.0);
            let gx = (self.back.texel_height(ii + 1, jv) - self.back.texel_height(ii - 1, jv)) / (2.0 * TEXEL);
            let gy = (self.back.texel_height(ii, jv + 1) - self.back.texel_height(ii, jv - 1)) / (2.0 * TEXEL);
            let mut slope = (gx * gx + gy * gy).sqrt();
            let mut mount = -1.0;
            if seed.relief {
                mount = relief::slope_at(seed.sh, x, y);
                if mount >= 0.0 {
                    slope = mount;
                    mountain += 1;
                }
            }
            let w = field_weights(seed.sh, x, y);
            let c0 = base_colour(&seed, &self.look, x, y, &w);
            let mut c = relief_colour(c0, h, slope, &self.look, HEIGHT_SCALE);
            if mount >= 0.0 {
                c = mountain_colour(c, h, mount, vnoise2(x / 800.0, y / 800.0, 41), 0.5, &self.look);
            }
            let col = pal.c(c);
            let k = (jj * N + i) * 4;
            self.back.color[k] = col.r;
            self.back.color[k + 1] = col.g;
            self.back.color[k + 2] = col.b;
        }
        mountain
    }
}
