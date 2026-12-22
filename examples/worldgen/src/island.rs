// worldgen::island - island mode (off when `Seed::island == 0`; else the island radius in game units).
//
// A large survival island centred on (0, 0) surrounded by beaches, shallow surf and endless ocean, and up to ISLETS small ones round it:
// the large ones have a village with an airfield and a military base, the middle ones a base, the small ones nothing but nature.
// The coastline is a smooth closed curve whose radius varies with four deterministic harmonics derived
// from the seed hash. Signed distance to the shoreline (`coast_dist`) is positive on land and negative
// at sea; `sea_depth` has the opposite sign to match `water::depth`.
//
// Pure functions in the Rattle/rustc dialect (no libm trig methods: uses water::sin64 and organic_rng::js_atan2).

use crate::hash::Seed;
use crate::organic_rng::js_atan2;
use crate::water::sin64;

pub const GU_PER_KM: f64 = 33333.333333333336;
pub const DEFAULT_KM: f64 = 10.0;
pub const DEFAULT_RADIUS: u32 = 333_333; // 10.0 km (~18 km across, 245 km2 of land: between Chernarus and Altis)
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

// ---------------------------------------------------------------- the small islands

pub const ISLETS: usize = 6; // places for one, one in each sixth of the horizon
pub const ISLET_NONE: u8 = 0;
pub const ISLET_WILD: u8 = 1;
pub const ISLET_BASE: u8 = 2;
pub const ISLET_AIR: u8 = 3; // a village with an airfield, and a base
const ISLET_CHANCE: f64 = 0.6;
const ISLET_GAP: f64 = 14000.0; // the least water between an islet and the main island's outermost reach
const SITE_GRID: f64 = 8000.0; // zones::REGION: a base stands about the middle of such a tile
const TOWN_GRID: f64 = 38400.0; // roads::TOWN_REGION * OMT: a village can stand on a multiple of this
const RING: [[f64; 2]; 6] = [[1.0, 0.0], [0.5, 0.8660254037844386], [-0.5, 0.8660254037844386], [-1.0, 0.0], [-0.5, -0.8660254037844386], [0.5, -0.8660254037844386]];

#[derive(Clone, Copy)]
pub struct Islet {
    pub kind: u8,
    pub x: f64,
    pub y: f64,
    pub r: f64,          // the outermost reach of its shore
    pub wave: [f64; 4], // unit vectors: the phases of the shore's second and third harmonic
}

fn draw(h: &mut u32) -> f64 {
    *h = h.wrapping_add(0x9e3779b9);
    let mut v = *h;
    v = (v ^ (v >> 15)).wrapping_mul(0x2c1b3c6d);
    v = (v ^ (v >> 13)).wrapping_mul(0x297a2d39);
    ((v ^ (v >> 15)) as f64) / 4294967296.0
}

fn unit(h: &mut u32) -> [f64; 2] {
    let a = draw(h) * 2.0 - 1.0;
    let b = draw(h) * 2.0 - 1.0;
    let l = (a * a + b * b).sqrt();
    if l < 1.0e-6 {
        return [1.0, 0.0];
    }
    [a / l, b / l]
}

// The islet in place `i`, if there is one (kind ISLET_NONE: none). No trigonometry: this is asked for every point at sea.
pub fn islet(sh: u32, radius: u32, i: usize) -> Islet {
    let mut h = sh ^ 0x49534c54 ^ ((i as u32) + 1).wrapping_mul(0x85ebca6b);
    let mut e = Islet { kind: ISLET_NONE, x: 0.0, y: 0.0, r: 0.0, wave: [1.0, 0.0, 1.0, 0.0] };
    let sure = (sh % 6) as usize == i; // every world has one large islet
    if radius == 0 || (draw(&mut h) >= ISLET_CHANCE && !sure) {
        return e;
    }
    let lr = land_radius(radius);
    let roll = draw(&mut h);
    let size = draw(&mut h);
    let most = lr * 0.35; // a small main island has smaller ones round it
    let mut grid = 0.0;
    if (roll < 0.4 || sure) && most >= 38000.0 {
        e.kind = ISLET_AIR;
        e.r = 33000.0 + 5000.0 * size;
        grid = TOWN_GRID;
    } else if (roll < 0.75 || sure) && most >= 14000.0 {
        e.kind = ISLET_BASE;
        e.r = 10000.0 + 4000.0 * size;
        grid = SITE_GRID;
    } else {
        e.kind = ISLET_WILD;
        e.r = 5000.0 + 5000.0 * size;
    }
    let side = (draw(&mut h) - 0.5) * 0.6;
    let mut ux = RING[i][0] - side * RING[i][1];
    let mut uy = RING[i][1] + side * RING[i][0];
    let l = (ux * ux + uy * uy).sqrt();
    ux /= l;
    uy /= l;
    // rounding to the grid can bring it nearer by 0.71 of a cell
    let d = lr + ISLET_GAP + e.r + grid * 0.71 + 25000.0 * draw(&mut h);
    e.x = ux * d;
    e.y = uy * d;
    if e.kind == ISLET_AIR {
        e.x = (e.x / grid).round() * grid;
        e.y = (e.y / grid).round() * grid;
    } else if e.kind == ISLET_BASE {
        e.x = ((e.x / grid).floor() + 0.5) * grid;
        e.y = ((e.y / grid).floor() + 0.5) * grid;
    }
    let a = unit(&mut h);
    let b = unit(&mut h);
    e.wave = [a[0], a[1], b[0], b[1]];
    e
}

// Signed distance to the islet's shoreline, or `best` if that is more.
fn islet_dist(e: &Islet, x: f64, y: f64, best: f64) -> f64 {
    let dx = x - e.x;
    let dy = y - e.y;
    let d = (dx * dx + dy * dy).sqrt();
    if e.r - d <= best {
        return best;
    }
    let mut ux = 1.0;
    let mut uy = 0.0;
    if d > 1.0 {
        ux = dx / d;
        uy = dy / d;
    }
    let v = 0.6 * ((ux * ux - uy * uy) * e.wave[0] + 2.0 * ux * uy * e.wave[1])
        + 0.4 * (ux * (4.0 * ux * ux - 3.0) * e.wave[2] + uy * (3.0 - 4.0 * uy * uy) * e.wave[3]);
    (e.r * (1.0 - WOBBLE * (v + 1.0) * 0.5) - d).max(best)
}

// The main island's shoreline alone.
pub fn main_dist(sh: u32, radius: u32, x: f64, y: f64) -> f64 {
    shore_radius(sh, radius, x, y) - (x * x + y * y).sqrt()
}

// Signed distance to the nearest shoreline: positive on land, 0 at shoreline, negative at sea (1e12 when island mode is off).
pub fn coast_dist_raw(sh: u32, radius: u32, x: f64, y: f64) -> f64 {
    if radius == 0 {
        return 1.0e12;
    }
    let mut best = main_dist(sh, radius, x, y);
    if best >= 0.0 {
        return best;
    }
    for i in 0..ISLETS {
        let e = islet(sh, radius, i);
        if e.kind != ISLET_NONE {
            best = islet_dist(&e, x, y, best);
        }
    }
    best
}

// The middle of the island whose shore is nearest.
pub fn nearest_middle(seed: &Seed, x: f64, y: f64) -> (f64, f64) {
    let mut best = main_dist(seed.sh, seed.island, x, y);
    let mut at = (0.0, 0.0);
    for i in 0..ISLETS {
        let e = islet(seed.sh, seed.island, i);
        if e.kind != ISLET_NONE {
            let d = islet_dist(&e, x, y, best);
            if d > best {
                best = d;
                at = (e.x, e.y);
            }
        }
    }
    at
}

// Whether the town region (tx, ty) holds an islet's village.
pub fn village_at(seed: &Seed, tx: i32, ty: i32) -> bool {
    if seed.island == 0 {
        return false;
    }
    for i in 0..ISLETS {
        let e = islet(seed.sh, seed.island, i);
        if e.kind == ISLET_AIR && (e.x / TOWN_GRID).round() as i32 == tx && (e.y / TOWN_GRID).round() as i32 == ty {
            return true;
        }
    }
    false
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
