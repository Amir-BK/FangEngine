// worldgen::relief - the mountain layer (off unless `Seed::relief` is set, FANG_RELIEF=1 in the binaries).
//
// Everything else in this world is small: a lake every 18 km on average, a town (or a crossroads) every 1.15 km with roads to its
// neighbours, so no point is farther than about 600 m from a road. Mountains that go to 0 at water and at roads at a gentle slope
// would stay under 100 m. So the layer is made of ranges and the settlements keep out of them, the way roads already keep off the
// sea west of LAND_MIN_X (roads::hub_on_land): with the switch on, no town, no connector road, no lake and no airfield is placed
// within a margin of a range, and the height is exactly 0 outside the ranges' footprints.
//
// The ranges are the bands round the n = 1/2 contour of a long-wave value noise (wavelength LONG, about 9 km): f = |2 n - 1| is 0 on
// the crest line and the footprint is f < BAND (shrinking to nothing round the spawn). The height is
//   HMAX * amp * smooth(1 - f / BAND) * (FLOOR + (1 - FLOOR) * crest),
// amp: a slower noise, so the range rises and falls along its length; crest: two octaves of 1 - (2 n - 1)^2, so the flanks carry
// sub-ridges and side valleys, not one smooth slope. The foot starts with a zero slope. f has a Lipschitz bound, so `range_dist` can say
// how far a point is from the nearest footprint (at least) without looking around: that is what keeps the settlements out.
// Pure function of the seed and the point.

use crate::noise::{smooth, soft_min, vnoise_t};
use crate::hash::Seed;

pub const LONG: f64 = 330000.0; // wavelength of the noise that places the ranges
pub const BAND: f64 = 0.09; // footprint: |2 n - 1| below this
pub const HMAX: f64 = 13000.0; // crest height of the tallest range, game units (390 m)
pub const SLOPE: f64 = 0.30; // the steepest the smooth flank of a range is meant to be
pub const SLOW: f64 = 130000.0; // wavelength of the noise that raises and lowers a range along its length
pub const WAVE_A: f64 = 52000.0; // the crest octaves
pub const WAVE_B: f64 = 20000.0;
pub const WAVE_C: f64 = 9500.0; // fine ridges and gullies on the flanks, a tenth of the height
pub const FINE: f64 = 0.08;
pub const FLOOR: f64 = 0.32; // the share of the height that every point of the footprint has
pub const SPAWN_R0: f64 = 90000.0; // no range within this distance of the spawn, and they grow to full width at R0 + R1
pub const SPAWN_R1: f64 = 130000.0;
pub const TOWN_MARGIN: f64 = 11000.0; // no town centre this close to a footprint
pub const ROAD_MARGIN: f64 = 3000.0; // no connector road this close
pub const LAKE_MARGIN: f64 = 1700.0; // no lake (its radius plus this) this close
pub const AIR_MARGIN: f64 = 14000.0; // no airfield centre this close
// |grad f| <= 2 * sqrt(2) * 1.5 / LONG (the bilinear blend of smoothed corner values in [0, 1)), and the footprint's own shrinking near the
// spawn adds BAND * 1.5 / SPAWN_R1
const LIPSCHITZ: f64 = 2.0 * 1.4142135623730951 * 1.5 / LONG + BAND * 1.5 / SPAWN_R1;

// 0 within SPAWN_R0 of the spawn, 1 beyond SPAWN_R0 + SPAWN_R1.
fn spawn_ramp(x: f64, y: f64) -> f64 {
    let t = ((x * x + y * y).sqrt() - SPAWN_R0) / SPAWN_R1;
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    smooth(t)
}

// How far inside the footprint's threshold a point is: positive outside, negative inside (|2 n - 1| minus the local band width).
fn excess(sh: u32, x: f64, y: f64) -> f64 {
    let f = (2.0 * vnoise_t(sh, 0x7e1f, x, y, LONG) - 1.0).abs();
    f - BAND * spawn_ramp(x, y)
}

// The height the layer adds at a point (0 outside the footprints).
pub fn height_at(sh: u32, x: f64, y: f64) -> f64 {
    let s = spawn_ramp(x, y);
    if s <= 0.0 {
        return 0.0;
    }
    let f = (2.0 * vnoise_t(sh, 0x7e1f, x, y, LONG) - 1.0).abs();
    let w = BAND * s;
    if f >= w {
        return 0.0;
    }
    let env = smooth(1.0 - f / w);
    // how far the foot is from the crest here (to first order): the height is kept under what a slope of SLOPE can climb in that distance,
    // so a band that the noise squeezes into a narrow ridge does not become a wall
    let gx = (vnoise_t(sh, 0x7e1f, x + 200.0, y, LONG) - vnoise_t(sh, 0x7e1f, x - 200.0, y, LONG)) / 400.0;
    let gy = (vnoise_t(sh, 0x7e1f, x, y + 200.0, LONG) - vnoise_t(sh, 0x7e1f, x, y - 200.0, LONG)) / 400.0;
    let grad = 2.0 * (gx * gx + gy * gy).sqrt();
    let reach = w / grad.max(1.0e-9);
    let amp = 0.45 + 0.55 * vnoise_t(sh, 0x7e20, x, y, SLOW);
    let a = 2.0 * vnoise_t(sh, 0x7e21, x, y, WAVE_A) - 1.0;
    let b = 2.0 * vnoise_t(sh, 0x7e22, x, y, WAVE_B) - 1.0;
    let crest = 0.72 * (1.0 - a * a) + 0.28 * (1.0 - b * b);
    let hl = soft_min(HMAX * amp, SLOPE * reach / 1.5);
    let c = 2.0 * vnoise_t(sh, 0x7e23, x, y, WAVE_C) - 1.0;
    let fine = (1.0 - c.abs()) - 0.55;
    hl * env * (FLOOR + (1.0 - FLOOR) * crest + FINE * fine)
}

// A lower bound for the distance from a point to the nearest footprint (0 inside one).
pub fn range_dist_at(sh: u32, x: f64, y: f64) -> f64 {
    let e = excess(sh, x, y);
    if e <= 0.0 {
        return 0.0;
    }
    e / LIPSCHITZ
}

pub fn height(seed: &Seed, x: f64, y: f64) -> f64 {
    height_at(seed.sh, x, y)
}

// True when a point is closer than `margin` to a footprint (always false with the switch off).
pub fn range_near(seed: &Seed, x: f64, y: f64, margin: f64) -> bool {
    seed.relief && range_dist_at(seed.sh, x, y) < margin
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
        if range_dist_at(seed.sh, x0 + (x1 - x0) * f, y0 + (y1 - y0) * f) < margin {
            return true;
        }
    }
    false
}
