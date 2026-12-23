// worldgen::island - island mode (off when `Seed::island == 0`; else the island radius in game units).
//
// A large survival island centred on (0, 0) surrounded by beaches, shallow surf and endless ocean.
// The coastline is a smooth closed curve whose radius varies with four deterministic harmonics derived
// from the seed hash. Signed distance to the shoreline (`coast_dist`) is positive on land and negative
// at sea; `sea_depth` has the opposite sign to match `water::depth`.
//
// Pure functions in the Rattle/rustc dialect (no libm trig methods: uses water::sin64 and organic_rng::js_atan2).

use crate::hash::Seed;
use crate::organic_rng::js_atan2;
use crate::water::sin64;

pub const GU_PER_KM: f64 = 33333.333333333336;
pub const DEFAULT_KM: f64 = 6.0;
pub const DEFAULT_RADIUS: u32 = 200_000; // 6.0 km (~12 km across)
pub const MIN_RADIUS: u32 = 50_000; // 1.5 km
pub const MAX_RADIUS: u32 = 800_000; // 24.0 km
pub const BEACH: f64 = 1200.0; // ~36 m sandy coastal beach inland of the shoreline
pub const SURF: f64 = 1800.0; // ~54 m shallow surf outside the shoreline
pub const DEEP_STOP: f64 = 550.0; // ~16.5 m into the surf: walkers wade shallow water, stopped by deep sea
pub const WOBBLE: f64 = 0.22; // shoreline sits between (1 - WOBBLE) and 1 times land_radius
const TAU: f64 = 6.283185307179586;

// Clamps a requested island radius in kilometres to game units within [MIN_RADIUS, MAX_RADIUS].
pub fn radius_from_km(km: f64) -> u32 {
    let raw = km * GU_PER_KM + 0.5;
    if raw <= (MIN_RADIUS as f64) {
        return MIN_RADIUS;
    }
    if raw >= (MAX_RADIUS as f64) {
        return MAX_RADIUS;
    }
    raw as u32
}

// Four deterministic harmonic phases in [0, TAU) from the seed hash.
pub fn phases(sh: u32) -> [f64; 4] {
    let mut h = sh ^ 0x49534c44;
    let mut out = [0.0f64; 4];
    for i in 0..4 {
        h = (h ^ (h >> 15)).wrapping_mul(0x2c1b3c6d);
        h = (h ^ (h >> 13)).wrapping_mul(0x297a2d39);
        out[i] = (((h ^ (h >> 15)) as f64) / 4294967296.0) * TAU;
    }
    out
}

// Maximum land radius from (0, 0) to the shoreline (inside the surf margin).
pub fn land_radius(radius: u32) -> f64 {
    ((radius as f64) - SURF - 200.0).max(1000.0)
}

// Shoreline distance from (0, 0) in the direction of (x, y).
pub fn shore_radius(sh: u32, radius: u32, x: f64, y: f64) -> f64 {
    let a = js_atan2(y, x);
    let p = phases(sh);
    let v = 0.42 * sin64(2.0 * a + p[0])
        + 0.28 * sin64(3.0 * a + p[1])
        + 0.18 * sin64(5.0 * a + p[2])
        + 0.12 * sin64(8.0 * a + p[3]);
    land_radius(radius) * (1.0 - WOBBLE * (v + 1.0) * 0.5)
}

// Signed distance to the shoreline: positive on land, 0 at shoreline, negative at sea (1e12 when island mode is off).
pub fn coast_dist_raw(sh: u32, radius: u32, x: f64, y: f64) -> f64 {
    if radius == 0 {
        return 1.0e12;
    }
    shore_radius(sh, radius, x, y) - (x * x + y * y).sqrt()
}

pub fn coast_dist(seed: &Seed, x: f64, y: f64) -> f64 {
    coast_dist_raw(seed.sh, seed.island, x, y)
}

// Sea depth matching `water::depth`: positive in the sea, negative on land (-1e9 when island mode is off).
pub fn sea_depth(seed: &Seed, x: f64, y: f64) -> f64 {
    if seed.island == 0 {
        return -1.0e9;
    }
    -coast_dist(seed, x, y)
}

// Shallow-to-deep value matching `water_colour`'s `0.5 + deepness / 250.0` (shallow <= 100, deep >= 600).
pub fn sea_deepness(d: f64) -> f64 {
    (d - 350.0) * 0.5
}

// True if (x, y) is at least `margin` game units inland from the shoreline (always true when island mode is off).
pub fn on_land(seed: &Seed, x: f64, y: f64, margin: f64) -> bool {
    if seed.island == 0 {
        return true;
    }
    let lr = land_radius(seed.island);
    let r = (x * x + y * y).sqrt();
    if r <= lr * (1.0 - WOBBLE) - margin {
        return true;
    }
    if r > lr - margin {
        return false;
    }
    coast_dist(seed, x, y) >= margin
}

// True if every sample (every 1500 units) along segment (x0, y0)-(x1, y1) is at least `margin` inland.
pub fn run_on_land(seed: &Seed, x0: f64, y0: f64, x1: f64, y1: f64, margin: f64) -> bool {
    if seed.island == 0 {
        return true;
    }
    let len = ((x1 - x0) * (x1 - x0) + (y1 - y0) * (y1 - y0)).sqrt();
    let steps = ((len / 1500.0).ceil() as i32).max(1);
    for s in 0..(steps + 1) {
        let f = (s as f64) / (steps as f64);
        if !on_land(seed, x0 + (x1 - x0) * f, y0 + (y1 - y0) * f, margin) {
            return false;
        }
    }
    true
}
