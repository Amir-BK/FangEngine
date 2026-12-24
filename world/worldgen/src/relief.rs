// worldgen::relief - the mountain layer (off unless `Seed::relief` is set, FANG_RELIEF=1 in the binaries).
//
// Everything else in this world is small: a lake every 18 km on average, a town (or a crossroads) every 1.15 km with roads to its
// neighbours, so no point is farther than about 600 m from a road. Mountains that go to 0 at water and at roads at a gentle slope
// would stay under 100 m. So the layer is made of ranges and the settlements keep out of them, the way roads already keep off the
// sea west of LAND_MIN_X (roads::hub_on_land): with the switch on, no town, no connector road, no lake and no airfield is placed
// within a margin of a range, and the height is exactly 0 outside the ranges' footprints.
//
// Where a range is. A long-wave value noise (wavelength LONG, about 10 km) is bent by a slow warp (so that its contours meander instead of
// running in smooth loops) and g = 2 n - 1 is 0 on a contour: the crest line of a range. phi = |g| / |grad g| (with a floor under the
// gradient, so that the flat tops and hollows of the noise are not taken for ranges) is about the distance to the crest line in game
// units. The footprint is phi < rc, with rc the local half-width: a slower noise (SLOW) opens and closes it, so that a range is a broad
// massif here, a narrow ridge there and has gaps (rc = 0: no range at all) between; rc is also 0 within the spawn's clear zone and grows to
// RC_MAX over SPAWN_R1 beyond it. `field` is that (phi, rc); the height and the distance to the footprint both come from it, so they
// cannot disagree.
//
// How high it is. q = 1 - phi / rc is 0 at the foot and 1 on the crest line. The height is
//   Hs * q^1.75 * (DMIN + (1 - DMIN) * ridges)
//   Hs: HMAX (a slow noise lowers it to AMP_LO of it) times (rc / RC_MAX)^0.75: a wide range is tall, a narrow one low, and the
//       height does not outrun the flank's slope;
//   q^1.75: a ridge line at the crest (the |g| gives it a crease) falling in concave flanks, steep high up and flattening into a long
//       foot that leaves the ground with zero slope;
//   ridges: four octaves of (1 - |2 n - 1|)^2, each rotated against the last (a bilinear value noise has creases along its grid) and
//       each weighted by the one before it, so that the flanks carry spurs and side valleys, and the valleys stay smooth while the
//       ridges get the detail; the weights 0.56, 0.24, 0.07 and 0.02 fall faster than the wavelengths (110, 42, 19 and 9 thousand
//       units), or the finest octave would set the slope; the sum is bent by r (1.7 - 0.7 r), which fills the lows a little. The
//       finest octave has a wavelength of 9000 units, 90 mesh nodes and 4.5 texels of the far map. The layer reaches about 1,000 m
//       (1,300 m at most) and its flanks are 20 to 30% steep on the median, 100% at the 99th percentile, 250% at the worst place
//       (reliefcheck shape).
// Pure function of the seed and the point.
//
// How far it is. `range_dist_at` is the excess phi - rc over the size of its gradient (first order, taken on the same field: the distance to
// the footprint where its edge is straight); inside the spawn's zone it is the distance to the zone's edge, SPAWN_R0 + SPAWN_CLEAR from the
// spawn. A place is near a range if that is less than the margin of what is placed there. tools/check-relief.sh looks for the footprint
// around every settlement by direct sampling (24 rays of 100 units' step) and fails if one is where the height is above 0 or closer than 600
// units.

use crate::island;
use crate::noise::{clamp01, smooth, vnoise_t, vnoise_t_d};
use crate::hash::Seed;

pub const LONG: f64 = 330000.0; // wavelength of the noise that places the ranges
pub const WARP_WL: f64 = 140000.0; // the warp of that noise
pub const WARP_AMP: f64 = 34000.0;
pub const G0: f64 = 1.2e-6; // the floor under the gradient of g, per game unit (the noise's own is about 5e-6)
pub const RC_MAX: f64 = 80000.0; // the widest half-width of a footprint, game units (2.4 km)
pub const SLOW: f64 = 480000.0; // wavelength of the noise that widens and narrows a range
pub const W_LO: f64 = 0.38; // the footprint has no width where that noise is below this, and its full width above W_LO + W_SPAN
pub const W_SPAN: f64 = 0.36;
pub const HMAX: f64 = 50000.0; // the highest crest, game units (1,500 m)
pub const AMP_LO: f64 = 0.55; // the crest of a range is HMAX times this much plus the rest of it by a slow noise
pub const AMP_WL: f64 = 210000.0;
pub const DMIN: f64 = 0.12; // the share of the height a smooth flank (no ridges at all) has
pub const OCT1: f64 = 110000.0; // the ridge octaves, wavelengths in game units
pub const OCT2: f64 = 42000.0;
pub const OCT3: f64 = 19000.0;
pub const OCT4: f64 = 9000.0;
pub const SPAWN_R0: f64 = 90000.0; // nothing changes within this distance of the spawn (2.7 km): no range, and no settlement is dropped
pub const SPAWN_CLEAR: f64 = 150000.0; // the ranges start this far beyond it (7.2 km from the spawn: the scripted flights of tools/check-air.sh stay inside, and it is more than any margin) and grow to full width over SPAWN_R1
pub const SPAWN_R1: f64 = 130000.0;
pub const TOWN_MARGIN: f64 = 1200.0; // no town this close to a range, besides the reach of its own streets and lots (roads.rs)
pub const ROAD_MARGIN: f64 = 3000.0; // no connector road this close
pub const LAKE_MARGIN: f64 = 1700.0; // no lake (its radius plus this) this close
pub const AIR_MARGIN: f64 = 30000.0; // no airfield centre this close (0.9 km: the circuit is flown 80 m above the ground, 800 m beside the runway, and the foot of a range rises slowly)
pub const ISLAND_LONG: f64 = 160000.0; // island mountain layer: scaled to fit inside a survival island
pub const ISLAND_WARP_WL: f64 = 75000.0;
pub const ISLAND_WARP_AMP: f64 = 18000.0;
pub const ISLAND_RC_MAX: f64 = 42000.0;
pub const ISLAND_SLOW: f64 = 200000.0;
pub const ISLAND_W_LO: f64 = 0.25;
pub const ISLAND_HMAX: f64 = 22000.0; // ~660 m peaks on the island
pub const ISLAND_RIDGES: f64 = 2.2; // the ridge octaves are this much shorter than the continent's: its ranges are twice as wide
pub const ISLAND_AMP_WL: f64 = 110000.0;
pub const ISLAND_COAST_CLEAR: f64 = 12000.0; // ~360 m inland: mountain height is strictly 0 at coast and beaches
pub const ISLAND_COAST_RAMP: f64 = 42000.0;
pub const ISLAND_AIR_MARGIN: f64 = 14000.0;
const DH: f64 = 300.0; // the step of the numerical gradient of the excess
const GMIN: f64 = 0.5; // the estimate of the distance does not trust a gradient of the excess smaller than this

// The spawn's clear zone: 0 until SPAWN_R0 + SPAWN_CLEAR from the spawn, 1 beyond that plus SPAWN_R1.
fn spawn_ramp(x: f64, y: f64) -> f64 {
    let t = ((x * x + y * y).sqrt() - (SPAWN_R0 + SPAWN_CLEAR)) / SPAWN_R1;
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    smooth(t)
}

// The layout at a point: [phi, u, v], the distance to the crest line (about, game units) and the warped place where the other noises are
// read. Needs no more than the warp and the layout noise, so that the places that are surely outside every footprint are found at once.
fn layout(sh: u32, x: f64, y: f64) -> [f64; 3] {
    let na = vnoise_t_d(sh, 0x7e30, x, y, WARP_WL);
    let nb = vnoise_t_d(sh, 0x7e31, x + 41000.0, y - 17000.0, WARP_WL);
    let a2 = 2.0 * WARP_AMP;
    let u = x + WARP_AMP * (2.0 * na[0] - 1.0);
    let v = y + WARP_AMP * (2.0 * nb[0] - 1.0);
    let ng = vnoise_t_d(sh, 0x7e1f, u, v, LONG);
    // g = 2 n - 1 read at the warped place: the chain rule through the warp's Jacobian
    let gu = 2.0 * ng[1];
    let gv = 2.0 * ng[2];
    let gx = gu * (1.0 + a2 * na[1]) + gv * (a2 * nb[1]);
    let gy = gu * (a2 * na[2]) + gv * (1.0 + a2 * nb[2]);
    let g = 2.0 * ng[0] - 1.0;
    [g.abs() / (gx * gx + gy * gy + G0 * G0).sqrt(), u, v]
}

// The half-width of the footprint at a warped place (0: none).
fn half_width(sh: u32, s: f64, u: f64, v: f64) -> f64 {
    RC_MAX * s * smooth(clamp01((vnoise_t(sh, 0x7e20, u, v, SLOW) - W_LO) / W_SPAN))
}

// [phi, rc] at a point, for the distance estimate: phi - rc is positive outside the footprints. Where the width noise is under W_LO (no range
// at all) rc goes on below 0 as a straight line, so that the excess keeps growing there instead of being phi alone, which is small near
// every crest line, footprint or none.
fn field(sh: u32, x: f64, y: f64) -> [f64; 2] {
    let s = spawn_ramp(x, y);
    if s <= 0.0 {
        return [1.0e9, 0.0];
    }
    let l = layout(sh, x, y);
    let t = (vnoise_t(sh, 0x7e20, l[1], l[2], SLOW) - W_LO) / W_SPAN;
    if t < 0.0 {
        return [l[0], RC_MAX * s * t];
    }
    [l[0], RC_MAX * s * smooth(clamp01(t))]
}

fn ridge(n: f64) -> f64 {
    let r = 1.0 - (2.0 * n - 1.0).abs();
    r * r
}

// The ridges of the flanks, 0 to 1: octave k is a ridge noise weighted by the octave before it.
fn ridges(sh: u32, x: f64, y: f64) -> f64 {
    let r1 = ridge(vnoise_t(sh, 0x7e40, x, y, OCT1));
    let r2 = ridge(vnoise_t(sh, 0x7e41, 0.8 * x + 0.6 * y, 0.8 * y - 0.6 * x, OCT2)) * (0.25 + 0.75 * r1);
    let r3 = ridge(vnoise_t(sh, 0x7e42, 0.28 * x + 0.96 * y, 0.28 * y - 0.96 * x, OCT3)) * (0.25 + 0.75 * r2);
    let r4 = ridge(vnoise_t(sh, 0x7e43, 0.6 * y - 0.8 * x, -0.6 * x - 0.8 * y, OCT4)) * (0.25 + 0.75 * r3);
    let r = 0.56 * r1 + 0.24 * r2 + 0.07 * r3 + 0.02 * r4;
    r * (1.7 - 0.7 * r)
}

// The height the layer adds at a point (0 outside the footprints).
pub fn height_at(sh: u32, x: f64, y: f64) -> f64 {
    shape_at(sh, x, y)[0]
}

// The height and the numbers it is made of: [height, phi, rc, q, ridges] (for reliefcheck).
pub fn shape_at(sh: u32, x: f64, y: f64) -> [f64; 5] {
    let s = spawn_ramp(x, y);
    if s <= 0.0 {
        return [0.0, 0.0, 0.0, 0.0, 0.0];
    }
    let l = layout(sh, x, y);
    if l[0] >= RC_MAX * s {
        return [0.0, l[0], 0.0, 0.0, 0.0];
    }
    let rc = half_width(sh, s, l[1], l[2]);
    if l[0] >= rc {
        return [0.0, l[0], rc, 0.0, 0.0];
    }
    let q = 1.0 - l[0] / rc;
    let sq = q.sqrt();
    let amp = AMP_LO + (1.0 - AMP_LO) * vnoise_t(sh, 0x7e21, l[1], l[2], AMP_WL);
    let r = ridges(sh, l[1], l[2]);
    let rr = (rc / RC_MAX).sqrt();
    [HMAX * amp * rr * rr.sqrt() * q * sq * sq.sqrt() * (DMIN + (1.0 - DMIN) * r), l[0], rc, q, r]
}

// The slope of the layer at a point as the colours see it, a ratio over a fixed 200-unit baseline (not the mesh's own triangle, which
// shifts with the grid: the chunks and the far map must agree), or -1 where the layer is 0 (there the ground's own slope is used).
pub fn slope_at(sh: u32, x: f64, y: f64) -> f64 {
    if height_at(sh, x, y) <= 0.0 {
        return -1.0;
    }
    let gx = (height_at(sh, x + 100.0, y) - height_at(sh, x - 100.0, y)) / 200.0;
    let gy = (height_at(sh, x, y + 100.0) - height_at(sh, x, y - 100.0)) / 200.0;
    (gx * gx + gy * gy).sqrt()
}

// A distance to the nearest footprint (0 inside one): the excess phi - rc over the size of its gradient, which is about 1 (phi is a distance)
// where the edge is straight.
pub fn range_dist_at(sh: u32, x: f64, y: f64) -> f64 {
    let r = (x * x + y * y).sqrt();
    let start = SPAWN_R0 + SPAWN_CLEAR;
    if r < start {
        return start - r;
    }
    let f0 = field(sh, x, y);
    let e = f0[0] - f0[1];
    if e <= 0.0 {
        return 0.0;
    }
    let fx = field(sh, x + DH, y);
    let fy = field(sh, x, y + DH);
    let dx = (fx[0] - fx[1] - e) / DH;
    let dy = (fy[0] - fy[1] - e) / DH;
    e / (dx * dx + dy * dy).sqrt().max(GMIN)
}

pub fn height(seed: &Seed, x: f64, y: f64) -> f64 {
    if seed.island == 0 {
        return height_at(seed.sh, x, y);
    }
    height_island(seed, x, y)
}

// Island mountain envelope: 0 inside the spawn clearing and near/beyond the coast, rising smoothly to 1 inland.
fn island_spawn_clear(seed: &Seed) -> (f64, f64) {
    let r_lim = island::land_radius(seed.island);
    let clear = (r_lim * 0.14).min(28000.0);
    let ramp = (r_lim * 0.18).min(38000.0);
    (clear, ramp)
}

// `cd`: island::main_dist there (there are no mountains on the islets).
fn island_envelope(seed: &Seed, x: f64, y: f64, cd: f64) -> f64 {
    let (clear, ramp) = island_spawn_clear(seed);
    let sp = smooth(clamp01(((x * x + y * y).sqrt() - clear) / ramp));
    if sp <= 0.0 {
        return 0.0;
    }
    let co = smooth(clamp01((cd - ISLAND_COAST_CLEAR) / ISLAND_COAST_RAMP));
    sp * co
}

fn layout_island(sh: u32, x: f64, y: f64) -> [f64; 3] {
    let na = vnoise_t_d(sh, 0x7e30, x, y, ISLAND_WARP_WL);
    let nb = vnoise_t_d(sh, 0x7e31, x + 21000.0, y - 9000.0, ISLAND_WARP_WL);
    let a2 = 2.0 * ISLAND_WARP_AMP;
    let u = x + ISLAND_WARP_AMP * (2.0 * na[0] - 1.0);
    let v = y + ISLAND_WARP_AMP * (2.0 * nb[0] - 1.0);
    let ng = vnoise_t_d(sh, 0x7e1f, u, v, ISLAND_LONG);
    let gu = 2.0 * ng[1];
    let gv = 2.0 * ng[2];
    let gx = gu * (1.0 + a2 * na[1]) + gv * (a2 * nb[1]);
    let gy = gu * (a2 * na[2]) + gv * (1.0 + a2 * nb[2]);
    let g = 2.0 * ng[0] - 1.0;
    [g.abs() / (gx * gx + gy * gy + G0 * G0).sqrt(), u, v]
}

fn field_island(seed: &Seed, x: f64, y: f64) -> [f64; 2] {
    let s = island_envelope(seed, x, y, island::main_dist(seed.sh, seed.island, x, y));
    if s <= 0.0 {
        return [1.0e9, 0.0];
    }
    let l = layout_island(seed.sh, x, y);
    let t = (vnoise_t(seed.sh, 0x7e20, l[1], l[2], ISLAND_SLOW) - ISLAND_W_LO) / W_SPAN;
    if t < 0.0 {
        return [l[0], ISLAND_RC_MAX * s * t];
    }
    [l[0], ISLAND_RC_MAX * s * smooth(clamp01(t))]
}

fn height_island(seed: &Seed, x: f64, y: f64) -> f64 {
    let l = layout_island(seed.sh, x, y);
    if l[0] >= ISLAND_RC_MAX {
        return island::cliff_height(seed, x, y, None); // no mountain can reach here, wherever the coast is
    }
    let cd = island::main_dist(seed.sh, seed.island, x, y);
    massif_island(seed, x, y, cd, l) + island::cliff_height(seed, x, y, Some(cd))
}

fn massif_island(seed: &Seed, x: f64, y: f64, cd: f64, l: [f64; 3]) -> f64 {
    let s = island_envelope(seed, x, y, cd);
    if s <= 0.0 {
        return 0.0;
    }
    if l[0] >= ISLAND_RC_MAX * s {
        return 0.0;
    }
    let rc = ISLAND_RC_MAX * s * smooth(clamp01((vnoise_t(seed.sh, 0x7e20, l[1], l[2], ISLAND_SLOW) - ISLAND_W_LO) / W_SPAN));
    if l[0] >= rc {
        return 0.0;
    }
    let q = 1.0 - l[0] / rc;
    let sq = q.sqrt();
    let amp = AMP_LO + (1.0 - AMP_LO) * vnoise_t(seed.sh, 0x7e21, l[1], l[2], ISLAND_AMP_WL);
    let r = ridges(seed.sh, l[1] * ISLAND_RIDGES, l[2] * ISLAND_RIDGES);
    let rr = (rc / ISLAND_RC_MAX).sqrt();
    // Where a range is pinched to nearly nothing it was a wall of earth, 20 m high, 80 m wide and kilometres long. With the rolling land it
    // sinks into that instead: none of it under 250 m from side to side, all of it from 1,000 m.
    let wide = if seed.rivers { smooth(clamp01((rc / ISLAND_RC_MAX - 0.1) / 0.3)) } else { 1.0 };
    ISLAND_HMAX * wide * amp * rr * rr.sqrt() * q * sq * sq.sqrt() * (DMIN + (1.0 - DMIN) * r)
}

// Seed-aware slope of the mountain layer (delegates to slope_at when island mode is off).
pub fn slope(seed: &Seed, x: f64, y: f64) -> f64 {
    if seed.island == 0 {
        return slope_at(seed.sh, x, y);
    }
    if height_island(seed, x, y) <= 0.0 {
        return -1.0;
    }
    let gx = (height_island(seed, x + 100.0, y) - height_island(seed, x - 100.0, y)) / 200.0;
    let gy = (height_island(seed, x, y + 100.0) - height_island(seed, x, y - 100.0)) / 200.0;
    (gx * gx + gy * gy).sqrt()
}

// Seed-aware distance to the nearest mountain footprint (delegates to range_dist_at when island mode is off).
pub fn range_dist(seed: &Seed, x: f64, y: f64) -> f64 {
    if seed.island == 0 {
        return range_dist_at(seed.sh, x, y);
    }
    massif_dist_island(seed, x, y).min(island::cliff_dist(seed, x, y))
}

fn massif_dist_island(seed: &Seed, x: f64, y: f64) -> f64 {
    let (clear, _) = island_spawn_clear(seed);
    let r = (x * x + y * y).sqrt();
    if r < clear {
        return clear - r;
    }
    let cd = island::main_dist(seed.sh, seed.island, x, y);
    if cd <= ISLAND_COAST_CLEAR {
        return (ISLAND_COAST_CLEAR - cd) + 1000.0;
    }
    let f0 = field_island(seed, x, y);
    let e = f0[0] - f0[1];
    if e <= 0.0 {
        return 0.0;
    }
    let fx = field_island(seed, x + DH, y);
    let fy = field_island(seed, x, y + DH);
    let dx = (fx[0] - fx[1] - e) / DH;
    let dy = (fy[0] - fy[1] - e) / DH;
    e / (dx * dx + dy * dy).sqrt().max(GMIN)
}

// True when a point is closer than `margin` to a footprint (always false with the switch off).
pub fn range_near(seed: &Seed, x: f64, y: f64, margin: f64) -> bool {
    seed.relief && range_dist(seed, x, y) < margin
}

// True when a straight run (world units) comes closer than `margin` to a footprint (sampled every 1500 units).
pub fn run_near(seed: &Seed, x0: f64, y0: f64, x1: f64, y1: f64, margin: f64) -> bool {
    if !seed.relief {
        return false;
    }
    let len = ((x1 - x0) * (x1 - x0) + (y1 - y0) * (y1 - y0)).sqrt();
    let steps = ((len / 1500.0).ceil() as i32).max(1);
    for s in 0..(steps + 1) {
        let f = (s as f64) / (steps as f64);
        if range_dist(seed, x0 + (x1 - x0) * f, y0 + (y1 - y0) * f) < margin {
            return true;
        }
    }
    false
}
