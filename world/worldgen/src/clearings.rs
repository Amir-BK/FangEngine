// worldgen::clearings - open country on an island: meadows some hundred metres to a few kilometres wide, in the forest and out of it, with a ragged
// edge, and trees that stand in groups in the country between. Without it the island is one wood: a forest lobe is 240 m from the next, and
// what lies between them has a tree every 15 m, so an aeroplane finds no place to come down. (tools/check-open.sh measures that.)
//
// Only shares for the spots of scatter.rs (and what draws the same trees far off or on the map): the zones, and with them the ground's height,
// the roads and the towns, are as they were. Pure functions of the seed and the place, so that a chunk, the distant forest and the map agree.
// The endless world (no island) keeps the original game's trees.

use crate::hash::Seed;
use crate::noise::{smooth, vnoise2};
use crate::relief;

const WIDE: f64 = 34000.0; // 1 km
const MIDDLE: f64 = 13000.0;
const RAGGED: f64 = 1500.0;
const FROM: f64 = 0.49; // of the noise: less is wood, and OPEN_BAND more is meadow
const OPEN_BAND: f64 = 0.035;
const HIGH: f64 = 1500.0; // the mountain layer's height where the meadows end: the woods are on the slopes, the open country is below
const COPSE: f64 = 2600.0; // the groups of trees in some of the meadows
const GROUP: f64 = 3400.0; // and in the country that is neither

// Noise 0..1 whose lattice the seed moves by whole cells.
fn wave(sh: u32, x: f64, y: f64, len: f64, salt: i32) -> f64 {
    vnoise2(x / len + ((sh % 1013) as f64), y / len + ((sh % 1019) as f64), salt)
}

fn step01(t: f64) -> f64 {
    smooth(t.max(0.0).min(1.0))
}

// How open the country is at a point: 0 as the zones have it, 1 in a meadow.
pub fn open(seed: &Seed, x: f64, y: f64) -> f64 {
    if seed.island == 0 {
        return 0.0;
    }
    let sh = seed.sh;
    let broad = 0.68 * wave(sh, x, y, WIDE, 301) + 0.32 * wave(sh, x, y, MIDDLE, 302);
    if broad < FROM - 0.04 {
        return 0.0;
    }
    let low = if seed.relief { 1.0 - step01(relief::height(seed, x, y) / HIGH) } else { 1.0 };
    low * step01((broad + 0.07 * (wave(sh, x, y, RAGGED, 303) - 0.5) - FROM) / OPEN_BAND)
}

// The share that is left of the trees at a point, of a forest's chunk or of the country between the forests.
pub fn trees(seed: &Seed, forest: bool, x: f64, y: f64) -> f64 {
    if seed.island == 0 {
        return 1.0;
    }
    let sh = seed.sh;
    let o = open(seed, x, y);
    let wood = if forest { 1.0 } else { step01((wave(sh, x, y, GROUP, 304) - 0.36) / 0.2) };
    if o <= 0.0 {
        return wood;
    }
    // some of the meadows have copses, others nothing at all
    let park = step01((wave(sh, x, y, MIDDLE, 305) - 0.50) / 0.1);
    let copse = if park > 0.0 { park * step01((wave(sh, x, y, COPSE, 306) - 0.70) / 0.08) } else { 0.0 };
    wood * (1.0 - o) + copse * o
}

// The share that is left of the rocks: none in a meadow, where an aeroplane would run into them.
pub fn rocks(seed: &Seed, x: f64, y: f64) -> f64 {
    1.0 - open(seed, x, y)
}
