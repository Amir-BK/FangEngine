// farmap - the height map and the colour map behind the distant terrain (the far pass of fangvk, worldvk's FANG_VK_FAR=1).
//
// Two square maps of N x N texels, TEXEL game units a texel, centred on the camera and aligned to whole texels in world space (so a
// point of the world has the same height and colour in every map that covers it, and re-centring the map moves nothing). Heights and
// colours are pure functions of the seed and the point (no `Ctx`, which costs a few milliseconds a chunk):
//   height: the long-wave altitude and the hill layer of the legacy field (the hills' regional factor guessed from the biome and the
//           forest share), plus the mountain layer when it is on; flat in the lakes, and the hills low beside them, roads and lots as the chunks have them (airfields only on the island with its own roads);
//   colour: the mean of the chunks' ground patches (`Means`, all of them smaller than a texel), the three biome grounds blended by
//           weight, then relief_colour and mountain_banded by height and slope exactly as chunk.rs does, as 8-bit sRGB (what the
//           vertices hold); the alpha byte is the share of forest, which the shader tints in beyond the stand-in trees. The variation
//           round the mean is the shader's (far.frag: the chunks' own patches near the join, a slow patchwork farther out).
// A bake takes a few rows a call (`FarBaker::step`), so the host spreads it over frames by count: no clock in here. No drawing.
//
// Water. A lake is one to three texels across and has two to four lobes, smaller than a texel, so no map at this spacing can hold its shape.
// The pass is given the lobes instead: a table of one record a region (a lake's water lies wholly inside its region), from which far.frag
// works out the distance to the shore at each pixel, and `Layer::ground_at` does the same from the same bytes. The shape is the chunks'
// water-field (worldgen::water) without its warp, which ripples the shore by some 9 m (15 m on the largest lakes): the lobes come from
// the same draws and the radius of the main one is estimated, because fitting it as make_field does takes about a millisecond a lake and
// a map has tens of thousands. The warp cannot be added back: its wavelengths are multiples of the fitted radius.

use worldgen::airfield::{Airfield, HALF_LEN};
use worldgen::biome::{field_weights, Weights};
use worldgen::colour::{cover_colour, far_snow_of, grass_colour, mix3, mountain_banded, pow24, relief_colour, Look, Rgb};
use worldgen::hash::Seed;
use worldgen::basins::Pool;
use worldgen::islerivers::{self, IsleRivers, Seg};
use worldgen::noise::{clamp01, smooth, soft_min, vnoise2};
use worldgen::relief;
use worldgen::rng::MixRng;
use worldgen::roads::{build_town, connector, hub, lot_at, region_of, town_at, Lattice, FOOTPRINT_EXTRA, GW, KIND_STREET, MARGIN, OMT_F, TownCache, TOWN_REGION, WN};
use worldgen::terrain::{Cache, altitude_at, has_hills, hills_raw, rect_distance, spawn_mask, BANK, FLAT_ROAD, FLAT_WATER, GUARD, height_scale, HILL_CAP, REACH, SHORE_RUN};
use worldgen::water::{cos64, sin64, SHORE_INSET};
use worldgen::zones::{forest_score, lake_with, Lake, Lobes, REGION};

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
const AIR_LEVEL: f64 = 0.75 * TEXEL; // how far beyond an airfield's pads the map is level (levelled)
const AIR_EASE: f64 = 1000.0; // and over what it eases into the land
const SHORE_KEEP: f64 = 330.0; // how far out from the water `ground_at` still calls a point shore (10 m)
// The lake table: LAKE_REGIONS x LAKE_REGIONS records of LAKE_BYTES, row j (world y) then column i, the first record the region that
// holds the map's corner. As a texture: RGBA8, 4 * LAKE_REGIONS wide (four texels a record) and LAKE_REGIONS high. A record:
//   0..4   the centre within the region, x and y, game units, 16 bits each, low byte first
//   4..6   the radius of the main lobe, likewise
//   6      the number of lobes (0: the region has no lake)
//   7..16  the other three lobes: centre x and y from the lake's centre as (b / 127.5 - 1) main radii, radius as b / 255 main radii
pub const LAKE_REGIONS: usize = 513; // N * TEXEL / REGION + 1 (far.frag has it too)
pub const LAKE_BYTES: usize = 16;

// The rolling land (Seed::rivers) has lakes of any shape and rivers. Its table is as large, but holds a field instead of the records: a byte for
// every FIELD_TEXEL of the island, FIELD x FIELD of them round the world's middle, wherever the map is: the distance to the nearest shore, 128 at it,
// one for FIELD_STEP units, less in the water. In a lake it goes by the depth, as the chunks' does (worldgen's Fresh::depth), because the two meet in the
// middle of lakes. The shader is told by a negative v[14].x.
pub const FIELD: usize = 4 * LAKE_REGIONS;
pub const FIELD_TEXEL: f64 = 328.0; // (far.frag has these too)
pub const FIELD_STEP: f64 = 8.0;
const FIELD_REACH: f64 = 1024.0; // what a byte can say
const NARROWEST: f64 = 165.0; // the half width of a river in it: a narrower one would show as dots
const CUTS: usize = 340; // texels of the height map across the island, for IsleWater::cuts

// The water of the rolling land for the far map.
pub struct IsleWater {
    sh: u32,
    island: u32,
    field: Vec<u8>,
    cuts: Vec<[f32; 2]>, // CUTS x CUTS: the most and the least the ground may stand at a texel of the height map (a lake: its level)
}

impl IsleWater {
    pub fn of(net: &IsleRivers) -> IsleWater {
        let mut w = IsleWater { sh: net.sh, island: net.island, field: vec![255u8; FIELD * FIELD], cuts: vec![[1.0e9f32, -1.0e9f32]; CUTS * CUTS] };
        for q in 0..net.pools.len() {
            w.add_lake(&net.pools[q]);
        }
        for k in 0..net.segs.len() {
            if !net.segs[k].lake {
                w.add_river(&net.segs[k]);
            }
        }
        let mut near: Vec<u32> = Vec::new();
        let mut segs: Vec<Seg> = Vec::new();
        for j in 0..CUTS {
            for i in 0..CUTS {
                let x = ((i as f64) - (CUTS as f64) * 0.5 + 0.5) * TEXEL;
                let y = ((j as f64) - (CUTS as f64) * 0.5 + 0.5) * TEXEL;
                let lake = net.lake_at(x, y);
                if lake != islerivers::NONE {
                    let l = net.pools[lake as usize].level as f32;
                    w.cuts[j * CUTS + i] = [l, l];
                    continue;
                }
                net.near((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, islerivers::VALLEY, &mut near);
                if near.len() == 0 {
                    continue;
                }
                segs.clear();
                for k in 0..near.len() {
                    segs.push(net.segs[near[k] as usize]);
                }
                let (top, level, edge) = islerivers::shape(&segs, x, y, 1.0e9, false, net.flow);
                let (low, _, _) = islerivers::shape(&segs, x, y, -1.0e9, false, net.flow);
                w.cuts[j * CUTS + i] = if edge <= 0.0 { [level as f32, level as f32] } else { [top as f32, low as f32] };
            }
        }
        w
    }

    // The field's texels that the box (x0, y0)-(x1, y1) touches.
    fn texels(x0: f64, y0: f64, x1: f64, y1: f64) -> [usize; 4] {
        let at = |v: f64| (v / FIELD_TEXEL + (FIELD as f64) * 0.5).max(0.0).min((FIELD - 1) as f64) as usize;
        [at(x0), at(y0), at(x1), at(y1)]
    }

    fn lower(&mut self, i: usize, j: usize, d: f64) {
        let v = (128.0 + d / FIELD_STEP + 0.5).max(0.0).min(255.0) as u8;
        let k = j * FIELD + i;
        if v < self.field[k] {
            self.field[k] = v;
        }
    }

    // Both ways over the grid, w x h: every value at most its neighbours' and the way between them.
    fn spread(d: &mut Vec<f32>, w: usize, h: usize) {
        for j in 1..h {
            for i in 1..(w - 1) {
                let k = j * w + i;
                d[k] = d[k].min(d[k - 1] + 100.0).min(d[k - w] + 100.0).min(d[k - w - 1] + 141.4).min(d[k - w + 1] + 141.4);
            }
        }
        for r in 1..h {
            let j = h - 1 - r;
            for q in 1..(w - 1) {
                let i = w - 1 - q;
                let k = j * w + i;
                d[k] = d[k].min(d[k + 1] + 100.0).min(d[k + w] + 100.0).min(d[k + w + 1] + 141.4).min(d[k + w - 1] + 141.4);
            }
        }
    }

    fn add_lake(&mut self, p: &Pool) {
        let round = 12i32; // nodes round the lake's box: FIELD_REACH and more
        let w = (p.w + 2 * round) as usize;
        let h = (p.h + 2 * round) as usize;
        let mut out = vec![0.0f32; w * h]; // to the nearest node under water, and 50 more; in the water by the depth
        for j in 0..h {
            for i in 0..w {
                if !p.has(p.i0 - round + i as i32, p.j0 - round + j as i32) {
                    out[j * w + i] = 1.0e6;
                }
            }
        }
        IsleWater::spread(&mut out, w, h);
        for j in 0..(p.h as usize) {
            for i in 0..(p.w as usize) {
                let deep = p.wet[j * (p.w as usize) + i];
                if deep != 0 {
                    out[(j + round as usize) * w + i + round as usize] = 50.0 - (deep as f32) * (SHORE_RUN as f32);
                }
            }
        }
        let x0 = ((p.i0 - round) as f64) * 100.0;
        let y0 = ((p.j0 - round) as f64) * 100.0;
        let t = IsleWater::texels(x0, y0, x0 + (w as f64) * 100.0, y0 + (h as f64) * 100.0);
        for j in t[1]..(t[3] + 1) {
            for i in t[0]..(t[2] + 1) {
                let u = (((i as f64) + 0.5 - (FIELD as f64) * 0.5) * FIELD_TEXEL - x0) / 100.0;
                let v = (((j as f64) + 0.5 - (FIELD as f64) * 0.5) * FIELD_TEXEL - y0) / 100.0;
                if u < 0.0 || v < 0.0 || u >= (w - 1) as f64 || v >= (h - 1) as f64 {
                    continue;
                }
                let k = (v as usize) * w + (u as usize);
                let (fu, fv) = (u - u.floor(), v - v.floor());
                let d = |k: usize| (out[k] - 50.0) as f64;
                let s = (d(k) * (1.0 - fu) + d(k + 1) * fu) * (1.0 - fv) + (d(k + w) * (1.0 - fu) + d(k + w + 1) * fu) * fv;
                self.lower(i, j, s);
            }
        }
    }

    fn add_river(&mut self, g: &Seg) {
        let m = FIELD_REACH + g.ha.max(g.hb).max(NARROWEST);
        let t = IsleWater::texels(g.a[0].min(g.b[0]) - m, g.a[1].min(g.b[1]) - m, g.a[0].max(g.b[0]) + m, g.a[1].max(g.b[1]) + m);
        let (dx, dy) = (g.b[0] - g.a[0], g.b[1] - g.a[1]);
        let l2 = (dx * dx + dy * dy).max(1.0);
        for j in t[1]..(t[3] + 1) {
            for i in t[0]..(t[2] + 1) {
                let x = ((i as f64) + 0.5 - (FIELD as f64) * 0.5) * FIELD_TEXEL - g.a[0];
                let y = ((j as f64) + 0.5 - (FIELD as f64) * 0.5) * FIELD_TEXEL - g.a[1];
                let f = ((x * dx + y * dy) / l2).max(0.0).min(1.0);
                let d = ((x - dx * f) * (x - dx * f) + (y - dy * f) * (y - dy * f)).sqrt();
                self.lower(i, j, d - (g.ha + (g.hb - g.ha) * f).max(NARROWEST));
            }
        }
    }

    // The height `h` of the height map's texel with its middle at (x, y), with the water in it.
    fn height(&self, x: f64, y: f64, h: f64) -> f64 {
        let i = (x / TEXEL).floor() + (CUTS as f64) * 0.5;
        let j = (y / TEXEL).floor() + (CUTS as f64) * 0.5;
        if i < 0.0 || j < 0.0 || i >= CUTS as f64 || j >= CUTS as f64 {
            return h;
        }
        let c = self.cuts[(j as usize) * CUTS + (i as usize)];
        h.min(c[0] as f64).max(c[1] as f64)
    }
}

// The distance from (x, y) to the nearest shore by the field in a table, below 0 in the water; 1e6 off the island. As far.frag has it.
fn field_distance(t: &Vec<u8>, x: f64, y: f64) -> f64 {
    let u = x / FIELD_TEXEL + (FIELD as f64) * 0.5 - 0.5;
    let v = y / FIELD_TEXEL + (FIELD as f64) * 0.5 - 0.5;
    if u < 0.0 || v < 0.0 || u >= (FIELD - 1) as f64 || v >= (FIELD - 1) as f64 {
        return 1.0e6;
    }
    let k = (v as usize) * FIELD + (u as usize);
    let (fu, fv) = (u - u.floor(), v - v.floor());
    let d = |k: usize| ((t[k] as f64) - 128.0) * FIELD_STEP;
    (d(k) * (1.0 - fu) + d(k + 1) * fu) * (1.0 - fv) + (d(k + FIELD) * (1.0 - fu) + d(k + FIELD + 1) * fu) * fv
}

// The flat ground round roads and lots (FarBaker: the functions from towns_reach on)
const ROOM_FULL: u16 = 2859; // REACH - GUARD, rounded up: no road or lot near
const ROAD_KEEP: f64 = 120.0 + FLAT_ROAD + GUARD; // the hills have no room this close to a road's centre line
const PAD_KEEP: f64 = BANK + GUARD; // nor this close to a lot
const TOWNS_PER_ROW: usize = 8; // town regions stamped for every row of the map that a call of step asks for

// What `FarBaker::step_budget` counts, in units of about a quarter of a microsecond (rustc -O on a desktop CPU): a texel's height,
// a texel's colour, what a colour texel on a mountain costs on top (relief::slope_at), placing the lake of a region, and
// stamping the streets and lots of a town region.
const COST_HEIGHT: usize = 2;
const COST_COLOUR: usize = 1;
const COST_MOUNTAIN: usize = 2;
const COST_LAKE: usize = 7; // one region of it, on average
const LAKE_BATCH: usize = 64; // regions placed between two looks at the budget
const COST_TOWN: usize = 100; // the mean of a map's town regions; one with a town costs up to four times it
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
    pub island: u32,
    pub rivers: bool, // of the rolling land: `lakes` holds IsleWater's field
    pub valid: bool,
    pub height: Vec<u16>, // N x N, row j (world y) then column i (world x)
    pub color: Vec<u8>,   // N x N x 4: sRGB red, green, blue, share of forest (0..255)
    pub lakes: Vec<u8>,   // the lake table (LAKE_REGIONS)
}

impl Layer {
    pub fn new() -> Layer {
        Layer { ox: 0.0, oy: 0.0, sh: 0, relief: false, island: 0, rivers: false, valid: false, height: vec![0u16; N * N], color: vec![0u8; N * N * 4], lakes: vec![0u8; LAKE_REGIONS * LAKE_REGIONS * LAKE_BYTES] }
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
        if self.rivers {
            shore = field_distance(&self.lakes, x, y);
        } else if at + LAKE_BYTES <= self.lakes.len() && self.lakes[at + 6] > 0 {
            let mut rec = [0u8; 16];
            for b in 0..LAKE_BYTES {
                rec[b] = self.lakes[at + b];
            }
            let l = decode_lake(&rec, (x / REGION).floor() * REGION, (y / REGION).floor() * REGION);
            shore = shore_distance(&l, x, y);
        }
        if self.island > 0 {
            let cd = worldgen::island::coast_dist_raw(self.sh, self.island, x, y);
            if cd < shore {
                shore = cd;
            }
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
    let mut h = altitude_at(seed, x, y, water_d);
    let factor = (w.temperate + 0.6 * w.desert + 0.1 * w.swamp) * (0.7 + 0.3 * forest);
    let raw = if has_hills(seed, x, y) { hills_raw(sh, x, y, 0.0, factor) } else { 0.0 };
    h += soft_min(raw, HILL_CAP * hill_d) * mask;
    if seed.relief {
        h += relief::height(seed, x, y);
    }
    h.max(0.0)
}

// The mean colour of each biome ground over the patches of the chunks (all of them smaller than a texel), as the screen averages them: the
// mean of the 8-bit sRGB vertex colours, turned back to linear so that the relief tones apply as they do in chunk.rs. `grass` is the
// temperate mean as sRGB 0..1 (far.frag lays the patches' variation round it near the join).
#[derive(Clone, Copy)]
pub struct Means {
    pub temperate: Rgb,
    pub sand: Rgb,
    pub swamp: Rgb,
    pub grass: [f32; 3],
    pub made: bool,
}

const MEAN_SIDE: usize = 64; // MEAN_SIDE x MEAN_SIDE points, MEAN_STEP units apart, of a world of its own (not the map's: every map the same)
const MEAN_STEP: f64 = 997.0;

pub fn ground_means(pal: &Pal, look: &Look) -> Means {
    let seed = Seed::new("far");
    let mut sum = [[0.0f64; 3]; 3];
    for j in 0..MEAN_SIDE {
        for i in 0..MEAN_SIDE {
            let x = (i as f64) * MEAN_STEP;
            let y = (j as f64) * MEAN_STEP;
            let patch = vnoise2(x / 500.0 + 3.0, y / 500.0 - 7.0, 5);
            let c = [
                pal.c(cover_colour(&seed, x, y, grass_colour(&seed, x, y, &look.tones), look)),
                pal.c(mix3(grass_colour(&seed, x, y, &look.sand), look.ochre, (patch - 0.55).max(0.0) * 1.6)),
                pal.c(grass_colour(&seed, x, y, &look.swamp)),
            ];
            for k in 0..3 {
                sum[k][0] += c[k].r as f64;
                sum[k][1] += c[k].g as f64;
                sum[k][2] += c[k].b as f64;
            }
        }
    }
    let mut enc = [[0.0f64; 3]; 3]; // sRGB 0..1
    let mut lin = [[0.0f64; 3]; 3];
    for k in 0..3 {
        for n in 0..3 {
            enc[k][n] = sum[k][n] / ((MEAN_SIDE * MEAN_SIDE) as f64) / 255.0;
            lin[k][n] = pow24((enc[k][n] + 0.055) / 1.055); // (every ground colour is above the curve's linear foot)
        }
    }
    Means { temperate: lin[0], sand: lin[1], swamp: lin[2], grass: [enc[0][0] as f32, enc[0][1] as f32, enc[0][2] as f32], made: true }
}

// The ground colour of a point before the relief tones (linear): the biome grounds' means blended by weight, as land_colour blends them.
fn base_colour(m: &Means, w: &Weights) -> Rgb {
    let wd = w.desert;
    let ws = w.swamp;
    let c = m.temperate;
    if wd <= 0.0 && ws <= 0.0 {
        return c;
    }
    let wt = 1.0 - wd - ws;
    [c[0] * wt + m.sand[0] * wd + m.swamp[0] * ws, c[1] * wt + m.sand[1] * wd + m.swamp[1] * ws, c[2] * wt + m.sand[2] * wd + m.swamp[2] * ws]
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

// The town region that holds world coordinate c (either axis).
fn region_at(c: f64) -> i32 {
    region_of((c / OMT_F).floor() as i32)
}

// A lattice window with one street cell, west of its middle: what lot_at is asked about a cell that is beside a street.
fn street_window() -> Lattice {
    let mut l = Lattice::empty();
    l.kind[WN as usize] = KIND_STREET;
    l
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
    pub means: Means, // made at the first step
    lobes: Lobes,
    lake_ry: i32,
    lake_rx0: i32,
    lake_nreg: usize,
    lakes: Vec<FarLake>, // the lake of each region round the current row of regions, 3 rows
    towns: TownCache, // the roads the lakes keep off: wide enough to serve every row of lakes along a row of towns
    placed: Vec<Option<Lake>>, // lakes placed ahead of the row that needs them (place_lakes): whole rows from placed_ry on
    placed_ry: i32,
    room: Vec<u16>, // N x N: how far the hills at a texel are from the nearest road or lot, game units (ROOM_FULL: free)
    water: Option<IsleWater>, // the rolling land's (set_water)
    beside: Lattice, // a window with one street cell, west of its middle: what lot_at is asked about a cell beside a street
    town_rx0: i32, // the town regions that reach the map: the first, how many a row and in all, and how many are stamped
    town_ry0: i32,
    town_cols: usize,
    town_count: usize,
    town_next: usize,
    fields: Vec<Airfield>, // the airfields of the island with its own roads (set_water)
    islet_roads: Vec<[f64; 4]>, // the pieces of the island's roads that run where there are hills to hold down, as boxes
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
            means: Means { temperate: [0.0; 3], sand: [0.0; 3], swamp: [0.0; 3], grass: [0.0; 3], made: false },
            lobes: Lobes::new(),
            lake_ry: 0,
            lake_rx0: 0,
            lake_nreg: 0,
            lakes: Vec::new(),
            towns: TownCache::of(128, 4),
            placed: Vec::new(),
            placed_ry: 0,
            room: vec![ROOM_FULL; N * N],
            water: None,
            beside: street_window(),
            town_rx0: 0,
            town_ry0: 0,
            town_cols: 1,
            town_count: 0,
            town_next: 0,
            fields: Vec::new(),
            islet_roads: Vec::new(),
        }
    }

    // The world position of the corner of the map centred (as near as whole texels allow) on a point.
    pub fn corner_for(c: f64) -> f64 {
        ((c / TEXEL).floor() - ((N / 2) as f64)) * TEXEL
    }

    // The lakes and rivers of the rolling land, if the seed has them: to be called before a bake, with the world's cache.
    pub fn set_water(&mut self, seed: &Seed, cache: &Cache) {
        self.islet_roads.clear();
        self.fields.clear();
        if let Some(net) = cache.laid(seed) {
            for i in 0..net.fields.len() {
                if net.fields[i].ok {
                    self.fields.push(net.fields[i]);
                }
            }
            for i in 0..net.pieces.len() {
                let p = net.pieces[i];
                if has_hills(seed, p.x1, p.y1) {
                    self.islet_roads.push([p.x1.min(p.x2), p.y1.min(p.y2), p.x1.max(p.x2), p.y1.max(p.y2)]);
                }
            }
        }
        match cache.network(seed) {
            Some(net) => {
                if let Some(w) = &self.water {
                    if w.sh == net.sh && w.island == net.island {
                        return;
                    }
                }
                self.water = Some(IsleWater::of(net));
            }
            None => self.water = None,
        }
    }

    // Starts a bake for a seed, centred on a world point (game units). Throws away one in progress.
    pub fn start(&mut self, seed: &Seed, cam_x: f64, cam_y: f64) {
        self.seed = *seed;
        self.back.ox = FarBaker::corner_for(cam_x);
        self.back.oy = FarBaker::corner_for(cam_y);
        self.back.sh = seed.sh;
        self.back.relief = seed.relief;
        self.back.island = seed.island;
        self.back.valid = false;
        // (a table that held the field is wiped: a region without a lake is left as it is)
        if self.back.rivers {
            for k in 0..self.back.lakes.len() {
                self.back.lakes[k] = 0;
            }
        }
        self.back.rivers = false;
        if let Some(w) = &self.water {
            if seed.rivers && w.sh == seed.sh && w.island == seed.island {
                self.back.rivers = true;
                self.back.lakes.copy_from_slice(&w.field);
            }
        }
        self.active = true;
        // a bake thrown away half way leaves stamps in the rows it did not reach (the rows made have been cleared one by one)
        if self.town_next > 0 && self.h_rows < N {
            for k in 0..self.room.len() {
                self.room[k] = ROOM_FULL;
            }
        }
        self.h_rows = 0;
        self.c_rows = 0;
        self.h_cols = 0;
        self.c_cols = 0;
        self.lake_ry = 0x7fffffff;
        self.placed.clear();
        self.lake_nreg = ((extent() / REGION).ceil() as usize) + 4;
        self.lake_rx0 = (self.back.ox / REGION).floor() as i32 - 1;
        self.lobes = Lobes::new();
        // the town regions that reach the map: those under it and one more on every side
        self.town_rx0 = region_at(self.back.ox) - 1;
        self.town_ry0 = region_at(self.back.oy) - 1;
        self.town_cols = (region_at(self.back.ox + extent()) + 2 - self.town_rx0).max(1) as usize;
        self.town_count = self.town_cols * ((region_at(self.back.oy + extent()) + 2 - self.town_ry0).max(1) as usize);
        self.town_next = 0;
    }

    // Makes up to `rows` more rows; true when the map is complete (call `swap` then).
    pub fn step(&mut self, pal: &Pal, rows: usize) -> bool {
        if !self.active {
            return false;
        }
        if !self.means.made {
            self.means = ground_means(pal, &self.look);
        }
        // the town regions first, ahead of the rows: a row waits until those round it are in (the first calls of a bake make no row)
        self.stamp_towns(rows.min(N) * TOWNS_PER_ROW);
        let hend = (self.h_rows + rows).min(N);
        while self.h_rows < hend && self.towns_reach(self.h_rows) {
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
        if !self.means.made {
            self.means = ground_means(pal, &self.look);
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
            } else if self.h_cols == 0 && !self.towns_reach(self.h_rows) {
                // the town regions round the next row come first
                self.stamp_towns(1);
                spent += COST_TOWN;
            } else {
                let j = self.h_rows;
                let i0 = self.h_cols;
                let i1 = (i0 + SEGMENT).min(N);
                if i0 == 0 {
                    // the lakes of the rows of regions it brings in come first
                    let n = self.place_lakes(self.back.oy + ((j as f64) + 0.5) * TEXEL);
                    if n > 0 {
                        spent += n * COST_LAKE;
                        continue;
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

    // What is left of the bake in cost units, without the extras for mountains (under a tenth more on the maps measured).
    pub fn cost_left(&self) -> usize {
        ((N - self.h_rows) * N - self.h_cols) * COST_HEIGHT + ((N - self.c_rows) * N - self.c_cols) * COST_COLOUR
            + (self.town_count - self.town_next) * COST_TOWN + (N - self.h_rows) * self.lake_nreg / ((REGION / TEXEL) as usize) * COST_LAKE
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
        if !self.front.valid || self.front.sh != seed.sh || self.front.relief != seed.relief || self.front.island != seed.island || self.front.rivers != (seed.rivers && self.water.is_some()) {
            return false;
        }
        let cx = self.front.ox + extent() * 0.5;
        let cy = self.front.oy + extent() * 0.5;
        (x - cx).abs() <= reach && (y - cy).abs() <= reach
    }

    // ---- The flat ground of the settlements. The chunks hold the hills down round roads and lots (terrain.rs, relief_node: the hills'
    // room is the distance to the nearest road less its margin, or to the nearest lot pad less its bank), which puts a town's floor
    // metres below the free hills. So does the map: before a row of heights is made, the town regions round it have stamped the room
    // they leave into `room`. The roads are the grid's (every town's streets and the country connectors); the lots are the chunks' own rolls (lot_at) for
    // every cell beside a street and beside a connector inside a town (countryside lots, one cell in twenty beside a road, are left
    // out). The airfields are levelled on the island with its own roads, which has them all placed (`levelled`). Not flattened: those of
    // other worlds (placing one takes about 12 ms) and the free-angle streets of organic towns (the baker does not
    // know of that switch: the ground is flattened along the grid streets the town would have had).

    // Has every town region that reaches row j of the map been stamped? (Its own row of regions and one on each side.)
    fn towns_reach(&self, j: usize) -> bool {
        let y = self.back.oy + ((j as f64) + 0.5) * TEXEL;
        let rows = (region_of((y / OMT_F).floor() as i32) + 1 - self.town_ry0 + 1).max(0) as usize;
        self.town_next >= (rows * self.town_cols).min(self.town_count)
    }

    // Stamps up to `count` more town regions, row by row from the lowest y.
    fn stamp_towns(&mut self, count: usize) {
        let end = (self.town_next + count).min(self.town_count);
        while self.town_next < end {
            let tx = self.town_rx0 + ((self.town_next % self.town_cols) as i32);
            let ty = self.town_ry0 + ((self.town_next / self.town_cols) as i32);
            self.stamp_town(tx, ty);
            self.stamp_connectors(tx, ty);
            self.town_next += 1;
        }
    }

    // The streets of the town of region (tx, ty), and the lots beside them.
    fn stamp_town(&mut self, tx: i32, ty: i32) {
        let t = town_at(&self.seed, tx, ty);
        if !t.ok {
            return;
        }
        let g = build_town(&self.seed, &t);
        let lo_x = tx * TOWN_REGION - TOWN_REGION / 2 + MARGIN;
        let lo_y = ty * TOWN_REGION - TOWN_REGION / 2 + MARGIN;
        for y in (lo_y - 1)..(lo_y + GW + 1) {
            for x in (lo_x - 1)..(lo_x + GW + 1) {
                if g.has(x, y) {
                    let cx = (x as f64) * OMT_F;
                    let cy = (y as f64) * OMT_F;
                    if g.has(x + 1, y) {
                        self.stamp(cx, cy, cx + OMT_F, cy, ROAD_KEEP);
                    }
                    if g.has(x, y + 1) {
                        self.stamp(cx, cy, cx, cy + OMT_F, ROAD_KEEP);
                    }
                } else if g.has(x - 1, y) || g.has(x + 1, y) || g.has(x, y - 1) || g.has(x, y + 1) {
                    self.stamp_lot(x, y);
                }
            }
        }
    }

    // The lot of the cell (x, y), which is beside a street, if the chunks' rule puts a house there (lot_at's roll).
    fn stamp_lot(&mut self, x: i32, y: i32) {
        self.beside.x0 = x - 1;
        self.beside.y0 = y - 1;
        if lot_at(&self.seed, &self.beside, x, y).ok {
            let cx = (x as f64) * OMT_F;
            let cy = (y as f64) * OMT_F;
            let half = 0.5 * OMT_F;
            self.stamp(cx - half, cy - half, cx + half, cy + half, PAD_KEEP);
        }
    }

    // The connectors from region (tx, ty)'s hub to the next one east and south, with the lots beside them inside the two towns.
    fn stamp_connectors(&mut self, tx: i32, ty: i32) {
        if self.seed.laid() {
            // its roads run where there are no hills to hold down (terrain::has_hills), but for the small islands' (set_water)
            for i in 0..self.islet_roads.len() {
                let r = self.islet_roads[i];
                if region_of((r[0] / OMT_F).floor() as i32) == tx && region_of((r[1] / OMT_F).floor() as i32) == ty {
                    self.stamp(r[0], r[1], r[2], r[3], ROAD_KEEP);
                }
            }
            return;
        }
        let a = hub(&self.seed, tx, ty);
        for pass in 0..2 {
            let (nx, ny) = if pass == 0 { (tx + 1, ty) } else { (tx, ty + 1) };
            let e = hub(&self.seed, nx, ny);
            let runs = connector(&self.seed, a.0, a.1, e.0, e.1, pass == 0);
            if runs.n == 0 {
                continue;
            }
            let towns = [town_at(&self.seed, tx, ty), town_at(&self.seed, nx, ny)];
            for q in 0..runs.n.min(3) {
                let r = runs.r[q];
                let x0 = r[0].min(r[2]);
                let y0 = r[1].min(r[3]);
                let x1 = r[0].max(r[2]);
                let y1 = r[1].max(r[3]);
                self.stamp((x0 as f64) * OMT_F, (y0 as f64) * OMT_F, (x1 as f64) * OMT_F, (y1 as f64) * OMT_F, ROAD_KEEP);
                for k in 0..2 {
                    let t = towns[k];
                    if !t.ok {
                        continue;
                    }
                    // inside the town's footprint the run is a street: the lots on both sides of it
                    let f = t.size + (FOOTPRINT_EXTRA as i32);
                    let flat = y0 == y1;
                    for y in y0.max(t.cy - f)..(y1.min(t.cy + f) + 1) {
                        for x in x0.max(t.cx - f)..(x1.min(t.cx + f) + 1) {
                            let (sx, sy) = if flat { (0, 1) } else { (1, 0) };
                            self.stamp_lot(x - sx, y - sy);
                            self.stamp_lot(x + sx, y + sy);
                        }
                    }
                }
            }
        }
    }

    // Lowers the room of the texels (of the rows not yet made) near the rectangle [x0, y0, x1, y1] (a road: a flat one) to their
    // distance from it less `keep`.
    fn stamp(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, keep: f64) {
        let reach = keep + (ROOM_FULL as f64);
        let ox = self.back.ox;
        let oy = self.back.oy;
        let last = (N - 1) as f64;
        let ia = ((x0 - reach - ox) / TEXEL - 0.5).ceil().max(0.0);
        let ib = ((x1 + reach - ox) / TEXEL - 0.5).floor().min(last);
        let ja = ((y0 - reach - oy) / TEXEL - 0.5).ceil().max(self.h_rows as f64);
        let jb = ((y1 + reach - oy) / TEXEL - 0.5).floor().min(last);
        if ia > ib || ja > jb {
            return;
        }
        for j in (ja as usize)..((jb as usize) + 1) {
            let y = oy + ((j as f64) + 0.5) * TEXEL;
            for i in (ia as usize)..((ib as usize) + 1) {
                let x = ox + ((i as f64) + 0.5) * TEXEL;
                let d = (rect_distance(x, y, x0, y0, x1, y1) - keep).max(0.0);
                let k = j * N + i;
                if k < self.room.len() && d < (self.room[k] as f64) {
                    self.room[k] = d as u16;
                }
            }
        }
    }

    // Places the next lakes, LAKE_BATCH at most, of the rows of regions that ensure_lakes(y) will add to its table: all three before the
    // first row of a bake, later the one it slides on to. Returns how many; 0 when it has them all.
    fn place_lakes(&mut self, y: f64) -> usize {
        let ry = (y / REGION).floor() as i32;
        if ry == self.lake_ry {
            return 0;
        }
        let first = if ry - 1 == self.lake_ry { ry + 1 } else { ry - 1 };
        if self.placed_ry != first {
            self.placed.clear();
            self.placed_ry = first;
        }
        let from = self.placed.len();
        let to = (from + LAKE_BATCH).min(((ry + 2 - first) as usize) * self.lake_nreg);
        for k in from..to {
            let rx = self.lake_rx0 + ((k % self.lake_nreg) as i32);
            let l = lake_with(&self.seed, &mut self.towns, rx, first + ((k / self.lake_nreg) as i32));
            self.placed.push(l);
        }
        to - from
    }

    // The lake discs of the three rows of regions round the one that holds world y (the altitude falls off to 0 within 8 km of water, a
    // region is 8 km wide, so the neighbours are all that count): table row r is region row ry - 1 + r, column k region lake_rx0 + k.
    fn ensure_lakes(&mut self, y: f64) {
        let ry = (y / REGION).floor() as i32;
        if ry == self.lake_ry {
            return;
        }
        while self.place_lakes(y) > 0 {}
        let nreg = self.lake_nreg;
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
                    let ahead = (row - self.placed_ry).max(0) as usize * nreg + k;
                    if let Some(l) = self.placed[ahead] {
                        rec = lake_record(&self.seed, rx, row, &l);
                        radius = l.r;
                    }
                    self.lakes[at] = decode_lake(&rec, (rx as f64) * REGION, (row as f64) * REGION);
                    self.lakes[at].r = radius;
                    // and into the map's own table
                    let ti = rx - ((self.back.ox / REGION).floor() as i32);
                    let tj = row - ((self.back.oy / REGION).floor() as i32);
                    if !self.back.rivers && ti >= 0 && (ti as usize) < LAKE_REGIONS && tj >= 0 && (tj as usize) < LAKE_REGIONS {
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

    // The height h of a texel at (x, y), levelled where it is an airfield's: all the texels a pad's ground is interpolated from have the
    // pad's height, or the far ground would stand over the runway where the chunks end; from there on it eases into the land.
    fn levelled(&self, x: f64, y: f64, h: f64) -> f64 {
        for k in 0..self.fields.len() {
            let af = &self.fields[k];
            let near = HALF_LEN + AIR_LEVEL + AIR_EASE + 3000.0; // (the apron is less than 3000 beside the runway)
            if (x - af.cx).abs() > near || (y - af.cy).abs() > near {
                continue;
            }
            let d = af.pad_distance(x, y) - AIR_LEVEL;
            if d < AIR_EASE {
                return af.alt + (h - af.alt) * smooth(clamp01(d / AIR_EASE));
            }
        }
        h
    }

    // The texels i0 to i1 (not included) of row j.
    fn height_row(&mut self, j: usize, i0: usize, i1: usize) {
        let jj = j.min(N - 1);
        let y = self.back.oy + ((jj as f64) + 0.5) * TEXEL;
        self.ensure_lakes(y);
        let seed = self.seed;
        for i in i0..i1 {
            let x = self.back.ox + ((i as f64) + 0.5) * TEXEL;
            let mut cd = 1.0e12;
            if seed.island > 0 {
                cd = worldgen::island::coast_dist(&seed, x, y);
                if cd <= 0.0 {
                    self.room[jj * N + i] = ROOM_FULL;
                    self.back.height[jj * N + i] = (HZERO / HSPAN * 65535.0 + 0.5) as u16;
                    self.back.color[(jj * N + i) * 4 + 3] = 0;
                    continue;
                }
            }
            let w = field_weights(&seed, x, y);
            let mut fo = forest_share(&seed, &mut self.lobes, x, y);
            let lk = self.lake_near(x, y);
            // flat in the water, and the hills held down beside it by the chunks' own rule (terrain.rs, relief_node)
            let mut water_d = if lk[1] <= 0.0 { 0.0 } else { lk[0] };
            let mut hill_d = (lk[1] - LAKE_COVER - FLAT_WATER - GUARD).max(0.0).min(REACH - GUARD);
            if seed.island > 0 {
                if cd < water_d {
                    water_d = cd;
                }
                let coast_hill = (cd - FLAT_WATER - GUARD).max(0.0);
                if coast_hill < hill_d {
                    hill_d = coast_hill;
                }
                if cd < worldgen::island::BEACH {
                    fo *= smooth(((cd - worldgen::island::BEACH * 0.5) / (worldgen::island::BEACH * 0.5)).max(0.0).min(1.0));
                }
            }
            // and beside roads and lots (the stamps of the town regions; the row's room is free again for the next bake)
            let hill_d = hill_d.min(self.room[jj * N + i] as f64);
            self.room[jj * N + i] = ROOM_FULL;
            let mut h = point_height(&seed, x, y, &w, fo, water_d, hill_d);
            h = self.levelled(x, y, h);
            if self.back.rivers {
                if let Some(w) = &self.water {
                    h = w.height(x, y, h);
                }
            }
            let s = ((h + HZERO) / HSPAN * 65535.0 + 0.5).max(0.0).min(65535.0);
            self.back.height[jj * N + i] = s as u16;
            // (the clearings have no trees to tint for, but their ground is as high as the forest's)
            fo *= 1.0 - worldgen::clearings::open(&seed, x, y);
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
            let mut cd = 1.0e12;
            if seed.island > 0 {
                cd = worldgen::island::coast_dist(&seed, x, y);
                if cd < -4.0 * TEXEL {
                    // the sea has the shader's colour: sand is enough here, for the blend at the shore
                    let col = pal.c(mix3(self.look.beach[0], self.look.beach[2], 0.5));
                    let k = (jj * N + i) * 4;
                    self.back.color[k] = col.r;
                    self.back.color[k + 1] = col.g;
                    self.back.color[k + 2] = col.b;
                    continue;
                }
            }
            let ii = i as i32;
            let jv = jj as i32;
            let h = self.back.texel_height(ii, jv).max(0.0);
            let gx = (self.back.texel_height(ii + 1, jv) - self.back.texel_height(ii - 1, jv)) / (2.0 * TEXEL);
            let gy = (self.back.texel_height(ii, jv + 1) - self.back.texel_height(ii, jv - 1)) / (2.0 * TEXEL);
            let mut slope = (gx * gx + gy * gy).sqrt();
            let mut mount = -1.0;
            if seed.relief {
                mount = relief::slope(&seed, x, y);
                if mount >= 0.0 {
                    slope = mount;
                    mountain += 1;
                }
            }
            let w = field_weights(&seed, x, y);
            let mut c0 = base_colour(&self.means, &w);
            if pal.forest {
                let wood = (self.back.color[(jj * N + i) * 4 + 3] as f64) / 255.0;
                c0 = crate::grove::floor(&self.look, x, y, c0, wood * (1.0 - ((h - 4500.0) / 2000.0).max(0.0).min(1.0)), false);
            }
            let mut c = relief_colour(c0, h, slope, &self.look, height_scale(&seed));
            if mount >= 0.0 {
                c = mountain_banded(c, h, mount, vnoise2(x / 800.0, y / 800.0, 41), 0.5, 0.5, &self.look, &far_snow_of(&seed));
            }
            if seed.island > 0 {
                if cd < worldgen::island::BEACH {
                    let bt = 1.0 - smooth(((cd - worldgen::island::BEACH * 0.3) / (worldgen::island::BEACH * 0.7)).max(0.0).min(1.0));
                    let bt = bt * (1.0 - worldgen::island::cliff_share(&seed, x, y));
                    c = mix3(c, mix3(self.look.beach[0], self.look.beach[2], 0.5), bt);
                }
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
