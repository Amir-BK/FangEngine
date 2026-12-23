// worldgen::island - island mode (off when `Seed::island == 0`; else the island radius in game units).
//
// A large survival island centred on (0, 0) surrounded by beaches, shallow surf and endless ocean, and up to ISLETS small ones round it:
// the large ones have a village with an airfield and a military base, the middle ones a base, the small ones nothing but nature.
// The coastline starts as a smooth closed curve whose radius varies with four deterministic harmonics derived from the seed hash. Noise of
// four sizes, 6 km to 250 m, moves it in and out (`ripple`): bays, headlands, coves. A slower noise gives each stretch its character
// (`character`): cliffs where it is low (`cliff_height`, part of the mountain layer), a beach in the middle, and where it is high a
// sand bar with a shallow lagoon behind it (`lagoon`). far.frag computes the same shore; keep the two alike. Signed distance to the shoreline (`coast_dist`) is positive on land and negative
// at sea; `sea_depth` has the opposite sign to match `water::depth`.
//
// Pure functions in the Rattle/rustc dialect (no libm trig methods: uses water::sin64 and organic_rng::js_atan2).

use crate::hash::{hash2, Seed};
use crate::noise::{smooth, vnoise2};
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

const RIPPLE_WAVE: [f64; 4] = [210000.0, 85000.0, 30000.0, 8500.0]; // of the main island's bays and coves
const RIPPLE_MAIN: [f64; 4] = [75000.0, 32000.0, 10000.0, 2200.0]; // of a main island of 9 km or more
const RIPPLE_ISLET_WAVE: [f64; 4] = [1.0, 45000.0, 14000.0, 4200.0];
const RIPPLE_ISLET: [f64; 4] = [0.0, 8000.0, 3500.0, 900.0]; // of an islet that reaches 45000
const RIPPLE_SALT: i32 = 60;
const CHARACTER_WAVE: f64 = 70000.0;
const LAGOON_AT: f64 = 0.2; // the character from which a lagoon opens, and how much more it takes to be whole
const LAGOON_RAMP: f64 = 0.3;
const LAGOON_BAR: f64 = 6500.0; // from the sea to the middle of the lagoon
const LAGOON_HALF: f64 = 3600.0;
const LAGOON_SHALLOW: f64 = 0.3; // its depth against the open sea's: one can wade across
const OPEN_SEA: f64 = 360000.0; // no islet reaches farther than this from the main island's circle
const CLIFF_AT: f64 = -0.15; // the character below which cliffs rise
const CLIFF_RAMP: f64 = 0.2;
pub const CLIFF_REACH: f64 = 9000.0; // behind the edge the ground comes down again over this distance

// 0 at 0 and below, 1 at 1 and above.
fn step01(t: f64) -> f64 {
    smooth(t.max(0.0).min(1.0))
}

// Noise in -1..1. The seed moves the lattice by whole cells, so that the shader can do the same.
fn wave(sh: u32, x: f64, y: f64, len: f64, salt: i32) -> f64 {
    2.0 * vnoise2(x / len + ((sh % 997) as f64), y / len + ((sh % 991) as f64), salt) - 1.0
}

// How large the main island's bays are, against those of a large one.
pub fn main_scale(radius: u32) -> f64 {
    (land_radius(radius) / 300000.0).min(1.0)
}

// The same with its gradient: [value, d/dx, d/dy].
fn wave_d(sh: u32, x: f64, y: f64, len: f64, salt: i32) -> [f64; 3] {
    let gx = x / len + ((sh % 997) as f64);
    let gy = y / len + ((sh % 991) as f64);
    let fx = gx.floor();
    let fy = gy.floor();
    let i = fx as i32;
    let j = fy as i32;
    let tx = gx - fx;
    let ty = gy - fy;
    let u = smooth(tx);
    let v = smooth(ty);
    let a = hash2(i, j, salt);
    let b = hash2(i + 1, j, salt);
    let c = hash2(i, j + 1, salt);
    let d = hash2(i + 1, j + 1, salt);
    let n = (a + (b - a) * u) * (1.0 - v) + (c + (d - c) * u) * v;
    let du = 6.0 * tx * (1.0 - tx) * ((b - a) * (1.0 - v) + (d - c) * v);
    let dv = 6.0 * ty * (1.0 - ty) * ((c + (d - c) * u) - (a + (b - a) * u));
    [2.0 * n - 1.0, 2.0 * du / len, 2.0 * dv / len]
}

// The distance `d` to a smooth shore about (mx, my), moved by the noise near it. Far from the shore the noise fades out; it is always less
// than `d` there, so it makes no land in the open sea and no water inland. Where the noise is steep a step brings one nearer to the shore
// than its length: the result is divided by the slope (near the shore, where it matters), so that a beach is as wide in a cove as on a straight coast.
fn ripple(sh: u32, x: f64, y: f64, mx: f64, my: f64, d: f64, len: &[f64; 4], amp: &[f64; 4], scale: f64) -> f64 {
    let most = (amp[0] + amp[1] + amp[2] + amp[3]) * scale;
    let fade = step01((most * 1.9 - d.abs()) / (most * 0.85));
    if fade <= 0.0 {
        return d;
    }
    let l = ((x - mx) * (x - mx) + (y - my) * (y - my)).sqrt().max(1.0);
    let k = scale * fade;
    let mut s = d;
    let mut gx = (mx - x) / l;
    let mut gy = (my - y) / l;
    for i in 0..4 {
        // the small coves only where the large ones have brought the shore near: most of the island needs one or two sizes, not four
        let k = if i < 2 { k } else { k * step01((60000.0 * scale - s.abs()) / (25000.0 * scale)) };
        if amp[i] > 0.0 && k > 0.0 {
            let w = wave_d(sh, x, y, len[i], RIPPLE_SALT + (i as i32));
            s += amp[i] * k * w[0];
            gx += amp[i] * k * w[1];
            gy += amp[i] * k * w[2];
        }
    }
    let steep = (gx * gx + gy * gy).sqrt().max(1.0);
    s / (1.0 + (steep - 1.0) * (1.0 - step01((s.abs() - 9000.0) / 30000.0)))
}

// What the coast is like about here, -1 to 1: cliffs, beach, lagoons.
fn character(sh: u32, x: f64, y: f64) -> f64 {
    wave(sh, x, y, CHARACTER_WAVE, 64)
}

// Opens a lagoon behind the shore at distance `d`, with inlets through the bar.
fn lagoon(sh: u32, x: f64, y: f64, d: f64) -> f64 {
    if d <= 0.0 {
        return d;
    }
    let k = step01((character(sh, x, y) - LAGOON_AT) / LAGOON_RAMP);
    if k <= 0.0 {
        return d;
    }
    let wide = 1600.0 * wave(sh, x, y, 20000.0, 65);
    let mid = LAGOON_BAR + wide;
    let half = -LAGOON_BAR - 1600.0 + (LAGOON_BAR + 1600.0 + LAGOON_HALF + wide) * k;
    let inlet = ((0.45 - wave(sh, x, y, 9000.0, 66)) * 4000.0 + (1.0 - k) * 16000.0).max(d - mid);
    let w = ((d - mid).abs() - half).min(inlet);
    if w < 0.0 {
        return w * LAGOON_SHALLOW;
    }
    // Behind the lagoon the distance to the sea takes over again, or it would jump where the stretch begins and the hills with it. (Not in
    // far.frag: no lagoon reaches this far, and it looks at the shore only.)
    d.min(w + (d - 14000.0).max(0.0) * 1.2)
}

// Distance from (0, 0) of the smooth curve the shoreline is made from, in the direction of (x, y).
fn shore_radius(sh: u32, radius: u32, x: f64, y: f64) -> f64 {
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
const ISLET_GAP: f64 = 14000.0; // water between an islet and the main island's headlands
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
    if (roll < 0.4 || sure) && most >= 52000.0 {
        e.kind = ISLET_AIR;
        e.r = 47000.0 + 5000.0 * size;
        grid = TOWN_GRID;
    } else if (roll < 0.75 || sure) && most >= 18000.0 {
        e.kind = ISLET_BASE;
        e.r = 13000.0 + 5000.0 * size;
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
    let d = lr + 60000.0 * main_scale(radius) + ISLET_GAP + e.r + grid * 0.71 + 15000.0 * draw(&mut h);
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
fn islet_dist(sh: u32, e: &Islet, x: f64, y: f64, best: f64) -> f64 {
    let dx = x - e.x;
    let dy = y - e.y;
    let d = (dx * dx + dy * dy).sqrt();
    let scale = e.r / 45000.0;
    if (e.r + 12400.0 * scale - d).max((e.r + 12400.0 * scale - d) * 0.25) <= best {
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
    ripple(sh, x, y, e.x, e.y, e.r * (1.0 - WOBBLE * (v + 1.0) * 0.5) - d, &RIPPLE_ISLET_WAVE, &RIPPLE_ISLET, scale).max(best)
}

// The main island's shoreline alone.
pub fn main_dist(sh: u32, radius: u32, x: f64, y: f64) -> f64 {
    let d = shore_radius(sh, radius, x, y) - (x * x + y * y).sqrt();
    lagoon(sh, x, y, ripple(sh, x, y, 0.0, 0.0, d, &RIPPLE_WAVE, &RIPPLE_MAIN, main_scale(radius)))
}

// How far out the main island's outermost shore is in the direction (ux, uy), a unit vector.
pub fn shore_on_ray(seed: &Seed, ux: f64, uy: f64) -> f64 {
    let mut r = land_radius(seed.island) + 120000.0 * main_scale(seed.island);
    while r > 0.0 && main_dist(seed.sh, seed.island, ux * r, uy * r) < 0.0 {
        r -= 100.0;
    }
    r
}

// How much of a cliff the coast about (x, y) is, 0 to 1, and the distance to the shore: the main island by its character, the small wild
// islets always (they are rocks in the sea), the others never (their bases and runways need the room).
// `main`: main_dist there, if the caller has it.
fn cliff_at(seed: &Seed, x: f64, y: f64, main: Option<f64>) -> (f64, f64) {
    // the quick answers first: well inland, or on a stretch without cliffs and not as far out as the islets
    let r = (x * x + y * y).sqrt();
    let scale = main_scale(seed.island);
    let lr = land_radius(seed.island);
    if r < lr * (1.0 - WOBBLE) - 120000.0 * scale - 14000.0 - CLIFF_REACH * 3.0 || r > lr + OPEN_SEA {
        return (0.0, 1.0e9);
    }
    if r < lr && character(seed.sh, x, y) >= CLIFF_AT {
        return (0.0, 1.0e9);
    }
    let d = match main {
        Some(m) => m,
        None => main_dist(seed.sh, seed.island, x, y),
    };
    if d > 0.0 {
        if d >= CLIFF_REACH {
            return (0.0, d);
        }
        return (step01((CLIFF_AT - character(seed.sh, x, y)) / CLIFF_RAMP), d);
    }
    for i in 0..ISLETS {
        let e = islet(seed.sh, seed.island, i);
        if e.kind == ISLET_WILD {
            let l = islet_dist(seed.sh, &e, x, y, 0.0);
            if l > 0.0 {
                return (1.0, l);
            }
        }
    }
    (0.0, 0.0)
}

pub fn cliff_share(seed: &Seed, x: f64, y: f64) -> f64 {
    if seed.island == 0 || !seed.relief {
        return 0.0;
    }
    cliff_at(seed, x, y, None).0
}

// The height the cliffs add to the ground: up 27 to 60 m within a few metres of the shore, and gently down again inland.
pub fn cliff_height(seed: &Seed, x: f64, y: f64, main: Option<f64>) -> f64 {
    let (k, d) = cliff_at(seed, x, y, main);
    if k <= 0.0 {
        return 0.0;
    }
    // buttresses and gullies move the edge; a ledge, now wide and now gone, parts the lower face from the upper
    let e = d + 330.0 * wave(seed.sh, x, y, 1700.0, 67) + 90.0 * wave(seed.sh, x, y, 520.0, 70);
    let ledge = 260.0 + 420.0 * wave(seed.sh, x, y, 2600.0, 71);
    let low = 0.55 + 0.2 * wave(seed.sh, x, y, 3700.0, 72);
    let up = low * step01((e.min(d + 150.0) - 90.0) / 260.0) + (1.0 - low) * step01((e - 330.0 - ledge.max(0.0)) / 280.0);
    let down = 1.0 - step01((d - 1500.0) / (CLIFF_REACH - 1500.0));
    let tall = 1500.0 + 500.0 * wave(seed.sh, x, y, 16000.0, 68) + 120.0 * wave(seed.sh, x, y, 1100.0, 69);
    tall * k * up * down
}

// About how far (x, y) is from ground that the cliffs raise (0: on it).
pub fn cliff_dist(seed: &Seed, x: f64, y: f64) -> f64 {
    let d = main_dist(seed.sh, seed.island, x, y);
    if d <= -CLIFF_REACH {
        return 1.0e9; // an islet: only the wild ones have cliffs, and nothing is built there
    }
    ((character(seed.sh, x, y) - CLIFF_AT) * 40000.0).max(d - CLIFF_REACH).max(0.0)
}

// The direction in which the land rises out of the sea, a unit vector.
pub fn inland(seed: &Seed, x: f64, y: f64) -> (f64, f64) {
    let gx = coast_dist(seed, x + 60.0, y) - coast_dist(seed, x - 60.0, y);
    let gy = coast_dist(seed, x, y + 60.0) - coast_dist(seed, x, y - 60.0);
    let l = (gx * gx + gy * gy).sqrt();
    if l < 1.0e-6 {
        return (1.0, 0.0);
    }
    (gx / l, gy / l)
}

// Signed distance to the nearest shoreline: positive on land, 0 at shoreline, negative at sea (1e12 when island mode is off).
pub fn coast_dist_raw(sh: u32, radius: u32, x: f64, y: f64) -> f64 {
    if radius == 0 {
        return 1.0e12;
    }
    // the open sea beyond every islet (nearly all of the far map): no more than that it is deep and far from land
    let r = (x * x + y * y).sqrt();
    let lr = land_radius(radius);
    if r > lr + OPEN_SEA {
        return lr - r;
    }
    let mut best = main_dist(sh, radius, x, y);
    if best >= 0.0 {
        return best;
    }
    for i in 0..ISLETS {
        let e = islet(sh, radius, i);
        if e.kind != ISLET_NONE {
            best = islet_dist(sh, &e, x, y, best);
        }
    }
    best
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

// How deep the floor of the deep sea (Seed::sea) lies `d` units from the shore: to the chest 15 m out, 4 m deep at 60 m, 12 m from 210 m on.
pub fn sea_floor(d: f64) -> f64 {
    5.0 * smooth((d / 60.0).max(0.0).min(1.0)) + 60.0 * smooth((d / 900.0).max(0.0).min(1.0)) + 335.0 * smooth((d / 7000.0).max(0.0).min(1.0))
}

// How far (x, y) is outside the sea that can be sailed, which holds every islet and some water behind it; 0 or less inside.
pub fn sea_end(seed: &Seed, x: f64, y: f64) -> f64 {
    let k = main_scale(seed.island);
    (x * x + y * y).sqrt() - (land_radius(seed.island) + 120000.0 * k + ISLET_GAP + 104000.0 + 0.71 * TOWN_GRID + 45000.0)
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
    if r <= lr * (1.0 - WOBBLE) - 120000.0 * main_scale(seed.island) - 14000.0 - margin * 3.0 {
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
