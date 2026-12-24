// worldgen::biome - macro-biome.js: temperate / desert / swamp weights (spawn-forced temperate, domain-warped value noise,
// blended bilinearly between 500-unit cells). The western coast and the sea are NOT ported.
// An island (island.rs) has no desert: it is too small for one beside a swamp, and sand means its coast. What would be desert is temperate
// there; the swamps stay where they are.

use crate::hash::Seed;
use crate::noise::{clamp01, smooth, vnoise_b};

pub const WAVELENGTH: f64 = 95000.0;
pub const SPAWN_KEEP: f64 = 38000.0;
pub const SPAWN_FADE: f64 = 19000.0;
pub const CELL: f64 = 500.0;
pub const BAND: f64 = 0.07;
pub const DESERT_T: f64 = 0.6;
pub const SWAMP_T: f64 = 0.55;

pub const TEMPERATE: i32 = 0;
pub const DESERT: i32 = 1;
pub const SWAMP: i32 = 2;

#[derive(Clone, Copy)]
pub struct Weights {
    pub temperate: f64,
    pub desert: f64,
    pub swamp: f64,
}

// fieldWeights(seed, sh, x, y) of macro-biome.js, and no desert on an island.
pub fn field_weights(seed: &Seed, x: f64, y: f64) -> Weights {
    let sh = seed.sh;
    let wx = x + (vnoise_b(sh, 3, x, y, 40000.0) - 0.5) * 30000.0;
    let wy = y + (vnoise_b(sh, 4, x, y, 40000.0) - 0.5) * 30000.0;
    let sd = smooth(clamp01((vnoise_b(sh, 1, wx, wy, WAVELENGTH) - DESERT_T) / BAND + 0.5));
    let ss = smooth(clamp01((vnoise_b(sh, 2, wx, wy, WAVELENGTH) - SWAMP_T) / BAND + 0.5)) * (1.0 - sd);
    let d = (x * x + y * y).sqrt();
    let keep = if d <= SPAWN_KEEP { 0.0 } else { smooth(clamp01((d - SPAWN_KEEP) / SPAWN_FADE)) };
    let desert = if seed.island > 0 { 0.0 } else { sd * keep };
    let swamp = ss * keep;
    Weights { temperate: 1.0 - desert - swamp, desert: desert, swamp: swamp }
}

// biomeAt(seed, x, y).weights: the cell-centre weights blended bilinearly.
pub fn biome_weights(seed: &Seed, x: f64, y: f64) -> Weights {
    let gx = x / CELL - 0.5;
    let gy = y / CELL - 0.5;
    let fi = gx.floor();
    let fj = gy.floor();
    let u = gx - fi;
    let v = gy - fj;
    let a = field_weights(seed, (fi + 0.5) * CELL, (fj + 0.5) * CELL);
    let b = field_weights(seed, (fi + 1.5) * CELL, (fj + 0.5) * CELL);
    let c = field_weights(seed, (fi + 0.5) * CELL, (fj + 1.5) * CELL);
    let d = field_weights(seed, (fi + 1.5) * CELL, (fj + 1.5) * CELL);
    Weights {
        temperate: (a.temperate * (1.0 - u) + b.temperate * u) * (1.0 - v) + (c.temperate * (1.0 - u) + d.temperate * u) * v,
        desert: (a.desert * (1.0 - u) + b.desert * u) * (1.0 - v) + (c.desert * (1.0 - u) + d.desert * u) * v,
        swamp: (a.swamp * (1.0 - u) + b.swamp * u) * (1.0 - v) + (c.swamp * (1.0 - u) + d.swamp * u) * v,
    }
}

// The dominant biome of a weight set (the `biome` field of biomeAt).
pub fn dominant(w: Weights) -> i32 {
    if w.desert > w.temperate && w.desert >= w.swamp {
        return DESERT;
    }
    if w.swamp > w.temperate {
        return SWAMP;
    }
    TEMPERATE
}

pub fn biome_at(seed: &Seed, x: f64, y: f64) -> i32 {
    dominant(biome_weights(seed, x, y))
}

pub fn biome_name(b: i32) -> &'static str {
    if b == DESERT {
        return "DESERT";
    }
    if b == SWAMP {
        return "SWAMP";
    }
    "TEMPERATE"
}
