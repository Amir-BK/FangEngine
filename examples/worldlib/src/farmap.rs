// farmap - the height map and the colour map behind the distant terrain (the far pass of fangvk, worldvk's FANG_VK_FAR=1).
//
// Two square maps of N x N texels, TEXEL game units a texel, centred on the camera and aligned to whole texels in world space (so a
// point of the world has the same height and colour in every map that covers it, and re-centring the map moves nothing). Heights and
// colours are pure functions of the seed and the point (no `Ctx`, which costs a few milliseconds a chunk):
//   height: the long-wave altitude and the hill layer of the legacy field (the hills' regional factor guessed from the biome and the
//           forest share), plus the mountain layer when it is on; flat in the lakes, and the hills low beside them as the chunks have them;
//   colour: the middle grass tone with a slow patchwork of lush and dry, the three biome grounds blended by weight, then
//           relief_colour and mountain_colour by height and slope exactly as chunk.rs does, as 8-bit sRGB (what the vertices
//           hold); the alpha byte is the share of forest, which the shader tints in with distance (from the edge of the chunk view,
//           where the ground between the trees is the bare ground colour).
// A bake takes a few rows a call (`FarBaker::step`), so the host spreads it over frames by count: no clock in here. No drawing.
//
// Water. A lake is one to three texels across and has two to four lobes, smaller than a texel, so no map at this spacing can hold its shape.
// The pass is given the lobes instead: a table of one record a region (a lake's water lies wholly inside its region), from which far.frag
// works out the distance to the shore at each pixel, and `Layer::ground_at` does the same from the same bytes. The shape is the chunks'
// water-field (worldgen::water) without its warp, which ripples the shore by some 9 m (15 m on the largest lakes): the lobes come from
// the same draws and the radius of the main one is estimated, because fitting it as make_field does takes about a millisecond a lake and
// a map has tens of thousands. The warp cannot be added back: its wavelengths are multiples of the fitted radius.

use worldgen::biome::{field_weights, Weights};
use worldgen::colour::{mix3, mountain_colour, relief_colour, Look, Rgb};
use worldgen::hash::Seed;
use worldgen::noise::{clamp01, smooth, soft_min, vnoise2};
use worldgen::relief;
use worldgen::rng::MixRng;
use worldgen::terrain::{altitude_with, hills_raw, spawn_mask, FLAT_WATER, GUARD, HEIGHT_SCALE, HILL_CAP, REACH};
use worldgen::water::{cos64, sin64, SHORE_INSET};
use worldgen::zones::{forest_score, lake_for_region, Lake, Lobes, REGION};

use crate::chunk::WATER_Y;
use crate::gfx::Pal;

pub const N: usize = 2048; // texels a side
pub const TEXEL: f64 = 2000.0; // game units a texel (60 m)
pub const HSPAN: f64 = 65535.0; // heights are stored as (h + HZERO) / HSPAN in 16 bits (one game unit a step: tops at 1,960 m)
pub const HZERO: f64 = 32.0;
pub const LAKE_SHARE: f64 = 0.75; // the disc the altitude falls off to, of the radius lake_for_region gives
const LAKE_FIT: f64 = 0.92; // worldgen::water's FIT: the share of the room inside a lake's radius that its water may reach
// The radius of the main lobe, of the radius that would put the farthest lobe at that reach: make_field fits it with the warp on, which
// leaves it this much smaller on average (over 500 lakes, 4% spread).
const LAKE_RM: f64 = 0.943;
const LAKE_COVER: f64 = 80.0; // the chunks' water cover (80-unit cells, a ring of them round the water) reaches about this far past the shore
const LAKE_GATE: f64 = 3200.0; // a lake whose water is surely farther than this from a texel is not looked at (its hills are full there)
const SHORE_KEEP: f64 = 330.0; // how far out from the water `ground_at` still calls a point shore (10 m)
// The lake table: LAKE_REGIONS x LAKE_REGIONS records of LAKE_BYTES, row j (world y) then column i, the first record the region that
// holds the map's corner. As a texture: RGBA8, 4 * LAKE_REGIONS wide (four texels a record) and LAKE_REGIONS high. A record:
//   0..4   the centre within the region, x and y, game units, 16 bits each, low byte first
//   4..6   the radius of the main lobe, likewise
//   6      the number of lobes (0: the region has no lake)
//   7..16  the other three lobes: centre x and y from the lake's centre as (b / 127.5 - 1) main radii, radius as b / 255 main radii
pub const LAKE_REGIONS: usize = 513; // N * TEXEL / REGION + 1 (far.frag has it too)
pub const LAKE_BYTES: usize = 16;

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
    pub lakes: Vec<u8>,   // the lake table (LAKE_REGIONS)
}

impl Layer {
    pub fn new() -> Layer {
        Layer { ox: 0.0, oy: 0.0, sh: 0, relief: false, valid: false, height: vec![0u16; N * N], color: vec![0u8; N * N * 4], lakes: vec![0u8; LAKE_REGIONS * LAKE_REGIONS * LAKE_BYTES] }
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
    // the slope, the water and the forest share pays for four texel reads, not four calls): `h` is `height_at`, `slope` the rise over the run
    // of that cell's surface at the point, `share` the share of forest (0..1, bilinear). `low` tells of the water: below WATER_Y where the
    // pass draws water at the point, below WATER_Y + 5 within about 10 m of it, higher everywhere else; where water is drawn `h` is WATER_Y
    // (a caller takes h < 0 for water). None where the cell is not inside the map (a point within a texel of its edge).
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
        // the water as far.frag has it
        let rx = ((x / REGION).floor() - (self.ox / REGION).floor()).max(0.0).min((LAKE_REGIONS - 1) as f64);
        let ry = ((y / REGION).floor() - (self.oy / REGION).floor()).max(0.0).min((LAKE_REGIONS - 1) as f64);
        let at = ((ry as usize) * LAKE_REGIONS + (rx as usize)) * LAKE_BYTES;
        let mut shore = 1.0e6;
        if at + LAKE_BYTES <= self.lakes.len() && self.lakes[at + 6] > 0 {
            let mut rec = [0u8; 16];
            for b in 0..LAKE_BYTES {
                rec[b] = self.lakes[at + b];
            }
            let l = decode_lake(&rec, (x / REGION).floor() * REGION, (y / REGION).floor() * REGION);
            shore = shore_distance(&l, x, y);
        }
        let low = WATER_Y + shore * (5.0 / SHORE_KEEP);
        if shore < 0.0 {
            h = WATER_Y;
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

// The height of the ground at a point, game units: terrain.rs's relief node without the pads and the ditches, with the hills' regional
// factor (biome factor times the zone factor, forest 1 and plain 0.7) from the weights. `water_d` is the distance the altitude fades
// over towards water, `hill_d` the room the hills have to build up in (REACH - GUARD away from water, less beside it, 0 at it).
pub fn point_height(seed: &Seed, x: f64, y: f64, w: &Weights, forest: f64, water_d: f64, hill_d: f64) -> f64 {
    let sh = seed.sh;
    let mask = spawn_mask(x, y);
    let mut h = altitude_with(sh, x, y, water_d);
    let factor = (w.temperate + 0.6 * w.desert + 0.1 * w.swamp) * (0.7 + 0.3 * forest);
    let raw = hills_raw(sh, x, y, 0.0, factor);
    h += soft_min(raw, HILL_CAP * hill_d) * mask;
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

// A lake as the far map draws it: the lobes of the chunks' water-field, without its warp, as its record in the lake table says.
#[derive(Clone, Copy)]
struct FarLake {
    x: f64, // the centre; n = 0: no lake
    y: f64,
    r: f64,  // about the radius lake_for_region gives (from the main lobe's, for the disc the altitude falls off to)
    rm: f64, // the radius of the main lobe
    out: f64, // no water of it is farther than this from (x, y)
    n: usize, // lobes
    lx: [f64; 4], // their centres (world) and radii
    ly: [f64; 4],
    lr: [f64; 4],
}

fn no_lake() -> FarLake {
    FarLake { x: 0.0, y: 0.0, r: 0.0, rm: 0.0, out: 0.0, n: 0, lx: [0.0; 4], ly: [0.0; 4], lr: [0.0; 4] }
}

fn byte_of(v: f64) -> u8 {
    (v + 0.5).max(0.0).min(255.0) as u8
}

// The record of a region's lake (all zeros: none): the draws of worldgen::water::make_field, in its order, from the generator
// LakeCache::slot gives it. A change there has to be followed here (reliefcheck lakes compares the two).
fn lake_record(seed: &Seed, rx: i32, ry: i32, l: &Lake) -> [u8; 16] {
    let mut rng = MixRng::region(seed, rx, ry, 0x1a4e);
    let n = 2 + ((rng.next() * 3.0).floor() as usize);
    rng.next(); // the offsets of the warp's noise
    rng.next();
    let mut rec = [0u8; 16];
    let mut reach = 1.0f64; // the farthest a lobe gets, in main radii
    let mut angle = rng.next() * 6.283185307179586;
    for i in 1..n {
        angle += 1.2 + rng.next() * 2.4;
        let off = 0.5 + 0.4 * rng.next();
        let lrad = 0.45 + 0.25 * rng.next();
        let at = 7 + (i - 1) * 3;
        rec[at] = byte_of((cos64(angle) * off + 1.0) * 127.5);
        rec[at + 1] = byte_of((sin64(angle) * off + 1.0) * 127.5);
        rec[at + 2] = byte_of(lrad * 255.0);
        reach = reach.max(off + lrad);
    }
    let wide = [l.x - (rx as f64) * REGION, l.y - (ry as f64) * REGION, (l.r - SHORE_INSET) * LAKE_FIT / reach * LAKE_RM];
    for k in 0..3 {
        let w = (wide[k] + 0.5).max(0.0).min(65535.0) as u32;
        rec[2 * k] = (w & 255) as u8;
        rec[2 * k + 1] = (w >> 8) as u8;
    }
    rec[6] = n as u8;
    rec
}

// The lake of a record, of the region whose corner is (gx, gy). `r` is left 0: the baker has it from lake_for_region.
fn decode_lake(rec: &[u8; 16], gx: f64, gy: f64) -> FarLake {
    let mut l = no_lake();
    l.n = (rec[6] as usize).min(4);
    if l.n == 0 {
        return l;
    }
    l.x = gx + ((rec[0] as f64) + 256.0 * (rec[1] as f64));
    l.y = gy + ((rec[2] as f64) + 256.0 * (rec[3] as f64));
    l.rm = (rec[4] as f64) + 256.0 * (rec[5] as f64);
    l.lx[0] = l.x;
    l.ly[0] = l.y;
    l.lr[0] = l.rm;
    let mut reach = 1.0f64;
    for i in 1..l.n {
        let k = 7 + (i - 1) * 3;
        let ux = (rec[k] as f64) / 127.5 - 1.0;
        let uy = (rec[k + 1] as f64) / 127.5 - 1.0;
        let ur = (rec[k + 2] as f64) / 255.0;
        l.lx[i] = l.x + ux * l.rm;
        l.ly[i] = l.y + uy * l.rm;
        l.lr[i] = ur * l.rm;
        reach = reach.max((ux * ux + uy * uy).sqrt() + ur);
    }
    l.out = l.rm * (reach + 0.0625); // (the smooth union adds a sixteenth at most)
    l
}

// The distance from (x, y) to the shore of a lake (negative inside): water::depth without the warp, the sign turned.
fn shore_distance(l: &FarLake, x: f64, y: f64) -> f64 {
    let k = 0.25 * l.rm;
    let mut s = ((x - l.lx[0]) * (x - l.lx[0]) + (y - l.ly[0]) * (y - l.ly[0])).sqrt() - l.lr[0];
    for i in 1..l.n {
        let t = ((x - l.lx[i]) * (x - l.lx[i]) + (y - l.ly[i]) * (y - l.ly[i])).sqrt() - l.lr[i];
        let h = (k - (s - t).abs()).max(0.0) / k;
        s = s.min(t) - h * h * k * 0.25;
    }
    s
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
    lakes: Vec<FarLake>, // the lake of each region round the current row of regions, 3 rows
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
                self.lakes.push(no_lake());
            }
        }
        for r in first..3 {
            for k in 0..nreg {
                let rx = self.lake_rx0 + (k as i32);
                let at = r * nreg + k;
                if at < self.lakes.len() {
                    let row = ry - 1 + (r as i32);
                    let mut rec = [0u8; 16];
                    let mut radius = 0.0;
                    if let Some(l) = lake_for_region(&self.seed, rx, row) {
                        rec = lake_record(&self.seed, rx, row, &l);
                        radius = l.r;
                    }
                    self.lakes[at] = decode_lake(&rec, (rx as f64) * REGION, (row as f64) * REGION);
                    self.lakes[at].r = radius;
                    // and into the map's own table
                    let ti = rx - ((self.back.ox / REGION).floor() as i32);
                    let tj = row - ((self.back.oy / REGION).floor() as i32);
                    if ti >= 0 && (ti as usize) < LAKE_REGIONS && tj >= 0 && (tj as usize) < LAKE_REGIONS {
                        let to = ((tj as usize) * LAKE_REGIONS + (ti as usize)) * LAKE_BYTES;
                        if to + LAKE_BYTES <= self.back.lakes.len() {
                            for b in 0..LAKE_BYTES {
                                self.back.lakes[to + b] = rec[b];
                            }
                        }
                    }
                }
            }
        }
        self.lake_ry = ry;
    }

    // About the lakes of the nine regions round (x, y): the distance to the nearest of the discs the altitude falls off to (negative
    // inside; 1e12 with no lake) at [0], and the distance to the nearest shore (negative in the water; 1e12: none within LAKE_GATE) at [1].
    fn lake_near(&self, x: f64, y: f64) -> [f64; 2] {
        let k0 = (x / REGION).floor() as i32 - self.lake_rx0;
        let mut disc = 1.0e12;
        let mut shore = 1.0e12;
        for r in 0..3usize {
            for dk in -1..2 {
                let k = k0 + dk;
                if k < 0 || (k as usize) >= self.lake_nreg {
                    continue;
                }
                let at = r * self.lake_nreg + (k as usize);
                if at >= self.lakes.len() || self.lakes[at].r <= 0.0 {
                    continue;
                }
                let dx = x - self.lakes[at].x;
                let dy = y - self.lakes[at].y;
                let dc = (dx * dx + dy * dy).sqrt();
                let d = dc - self.lakes[at].r * LAKE_SHARE;
                if d < disc {
                    disc = d;
                }
                if dc - self.lakes[at].out >= LAKE_GATE {
                    continue;
                }
                let s = shore_distance(&self.lakes[at], x, y);
                if s < shore {
                    shore = s;
                }
            }
        }
        [disc, shore]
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
            // flat in the water, and the hills held down beside it by the chunks' own rule (terrain.rs, relief_node)
            let water_d = if lk[1] <= 0.0 { 0.0 } else { lk[0] };
            let hill_d = (lk[1] - LAKE_COVER - FLAT_WATER - GUARD).max(0.0).min(REACH - GUARD);
            let h = point_height(&seed, x, y, &w, fo, water_d, hill_d);
            let s = ((h + HZERO) / HSPAN * 65535.0 + 0.5).max(0.0).min(65535.0);
            self.back.height[jj * N + i] = s as u16;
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
