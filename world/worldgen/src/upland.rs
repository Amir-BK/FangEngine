// worldgen::upland - the high ground of an island: rolling hills and plateaus of up to about 130 m, with valleys between them.
//
// The altitude of terrain.rs is 11 m at most and falls to 0 at every lake, since all water stands at height 0. The uplands come on top
// of it, and unlike the mountain layer (relief.rs) they go under everything: towns, roads, lots and sites stand on them. Where the
// ground rises it does so by 7% on the median and 30% at the 99th percentile; a road takes that, a town moves to a gentler place of its
// region (roads.rs) and a lot on a steeper one stays empty (`gentle`). They are exactly 0 on the valley floors, a third to a half of the
// land, and that is where the lakes are (zones.rs); an airfield wants level ground and no hill beside its circuit (airfield.rs). They are 0 round the spawn, on the beaches and on the small islands.
// A pure function of the seed and the point that knows nothing of water, so that all who ask get the same answer: ask for the ground's
// base through terrain::altitude_at, which adds it. Only with `Seed::island` and `Seed::relief`, like the cliffs.

use crate::hash::Seed;
use crate::island;
use crate::noise::{clamp01, smooth, vnoise_t};

pub const HIGHEST: f64 = 4500.0;
const WARP: f64 = 7000.0;
const WARP_WAVE: f64 = 48000.0;
const BROAD: f64 = 54000.0; // wavelengths, game units
const LESSER: f64 = 22000.0;
const FLOOR: f64 = 0.42; // the noise below which a valley floor is flat, and how much more makes a plateau
const RISE: f64 = 0.34;
const SPAWN_CLEAR: f64 = 30000.0;
const SPAWN_RAMP: f64 = 45000.0;
const COAST_CLEAR: f64 = 12000.0;
const COAST_RAMP: f64 = 60000.0;

// The rolling land (only with `Seed::rivers`, whose lakes stand at levels of their own): gentle rises and hollows under everything on the main
// island, the valley floors and the start too, which the uplands leave flat. Crest to crest some 500 m, 15 to 35 m from hollow to rise; the
// shortest wave is two texels of the far map long from low to high. Lower round the start, none on the beaches.
const ROLL: f64 = 1200.0;
const ROLL_WAVE: f64 = 9500.0; // from a low to a high
const ROLL_LESSER: f64 = 260.0;
const ROLL_LESSER_WAVE: f64 = 4300.0;
const ROLL_START: f64 = 0.7; // its share at the start
const ROLL_SHORE: f64 = 2600.0; // from the shore, and the ramp behind it
const ROLL_SHORE_RAMP: f64 = 15000.0;

fn roll(seed: &Seed, x: f64, y: f64) -> f64 {
    let shore = clamp01((island::main_dist(seed.sh, seed.island, x, y) - ROLL_SHORE) / ROLL_SHORE_RAMP);
    if shore <= 0.0 {
        return 0.0;
    }
    let sh = seed.sh;
    let u = x + 5000.0 * vnoise_t(sh, 0x7f11, x, y, 17000.0);
    let v = y + 5000.0 * vnoise_t(sh, 0x7f12, x, y, 17000.0);
    let n = ROLL * vnoise_t(sh, 0x7f13, u, v, ROLL_WAVE) + ROLL_LESSER * vnoise_t(sh, 0x7f14, 0.8 * x + 0.6 * y, 0.8 * y - 0.6 * x, ROLL_LESSER_WAVE);
    let wild = 0.5 + 0.7 * vnoise_t(sh, 0x7f15, x, y, 42000.0);
    let near = ROLL_START + (1.0 - ROLL_START) * smooth(clamp01(((x * x + y * y).sqrt() - 5000.0) / 12000.0));
    n * wild * near * smooth(shore)
}

// All the high ground at a point.
pub fn height(seed: &Seed, x: f64, y: f64) -> f64 {
    if seed.island == 0 || !seed.relief {
        return 0.0;
    }
    let h = plateau(seed, x, y);
    if seed.rivers {
        return h + roll(seed, x, y);
    }
    h
}

// The uplands without the rolling land.
pub fn plateau(seed: &Seed, x: f64, y: f64) -> f64 {
    if seed.island == 0 || !seed.relief {
        return 0.0;
    }
    let near = clamp01(((x * x + y * y).sqrt() - SPAWN_CLEAR) / SPAWN_RAMP);
    if near <= 0.0 {
        return 0.0;
    }
    let sh = seed.sh;
    let u = x + WARP * (2.0 * vnoise_t(sh, 0x7f01, x, y, WARP_WAVE) - 1.0);
    let v = y + WARP * (2.0 * vnoise_t(sh, 0x7f02, x, y, WARP_WAVE) - 1.0);
    let n = 0.76 * vnoise_t(sh, 0x7f03, u, v, BROAD) + 0.24 * vnoise_t(sh, 0x7f04, 0.8 * u + 0.6 * v, 0.8 * v - 0.6 * u, LESSER);
    if n <= FLOOR {
        return 0.0;
    }
    let shore = clamp01((island::main_dist(sh, seed.island, x, y) - COAST_CLEAR) / COAST_RAMP);
    if shore <= 0.0 {
        return 0.0;
    }
    let tall = 0.6 + 0.4 * vnoise_t(sh, 0x7f05, x, y, 95000.0);
    HIGHEST * tall * smooth(clamp01((n - FLOOR) / RISE)) * smooth(near) * smooth(shore)
}

// Does the high ground rise by no more than `most` (a ratio) across a place of radius `r`, and across each half of it? What is built looks for
// such ground: a town slides to it (roads.rs), a lot on a steeper place stays empty.
pub fn gentle(seed: &Seed, x: f64, y: f64, r: f64, most: f64) -> bool {
    if seed.island == 0 || !seed.relief {
        return true;
    }
    let step = most * r;
    let h = height(seed, x, y);
    let e = height(seed, x + r, y) - h;
    let w = height(seed, x - r, y) - h;
    if e.abs() > step || w.abs() > step {
        return false;
    }
    let s = height(seed, x, y + r) - h;
    let n = height(seed, x, y - r) - h;
    s.abs() <= step && n.abs() <= step
}

// The same of the uplands alone: a town looks for its place by them, so that the rolling land moves no town.
pub fn gentle_plateau(seed: &Seed, x: f64, y: f64, r: f64, most: f64) -> bool {
    let mut s = *seed;
    s.rivers = false;
    gentle(&s, x, y, r, most)
}

// Is the ground within `r` of (x, y) all valley floor?
pub fn is_floor(seed: &Seed, x: f64, y: f64, r: f64) -> bool {
    highest_round(seed, x, y, r) <= 0.0 && highest_round(seed, x, y, r * 0.75) <= 0.0 && highest_round(seed, x, y, r * 0.5) <= 0.0
}

// The highest upland (the rolling land not counted) at (x, y) and at eight points on the circle of radius `r` round it.
pub fn highest_round(seed: &Seed, x: f64, y: f64, r: f64) -> f64 {
    if seed.island == 0 || !seed.relief {
        return 0.0;
    }
    let q = r * 0.7071;
    let ring = [[r, 0.0], [q, q], [0.0, r], [-q, q], [-r, 0.0], [-q, -q], [0.0, -r], [q, -q]];
    let mut top = plateau(seed, x, y);
    for p in ring {
        top = top.max(plateau(seed, x + p[0], y + p[1]));
    }
    top
}
