// bunker - a command post under the mountains, and the hut over its way in (docs/design/bunker.md): where they stand. One on an island that has
// its own roads, and only with Seed::civic. Only the hut is a lot, the last of all (isleroads.rs), so that nothing else moves for it. The
// bunker lies under ground that nobody has touched, and that is what hides it: no pad, no road, no name on the map. worldlib's bunker.rs
// makes both houses out of the hut's lot and the measures here.
//
// The hut stands on a level spot high up among the last trees, its back to a slope that goes on rising: the bunker is in there, far enough down
// that the lowest ground over it still covers it.

use crate::airfield::Airfield;
use crate::basins::land;
use crate::hash::Seed;
use crate::islerivers::IsleRivers;
use crate::isleroads::IsleRoads;
use crate::organic::OLot;
use crate::outposts::Site;
use crate::relief;
use crate::roads::Town;
use crate::skilift::{tilt, Taken};
use crate::water::{cos64, sin64};

pub const HUT_W: f64 = 192.0;
pub const HUT_D: f64 = 208.0;
pub const WIDE: f64 = 800.0; // the bunker's own size, both its storeys
pub const DEEP: f64 = 640.0;
// The middle of the shaft, in the hut and in the bunker: from the left end (seen from the back) and from the back wall.
pub const SHAFT_IN_HUT: [f64; 2] = [70.0, 62.0];
pub const SHAFT: [f64; 2] = [304.0, 604.0];
pub const WELL: f64 = 24.0; // half its width
pub const DOWN: f64 = 110.0; // from the hut's base to the top of the bunker's walls

const COVER: f64 = 34.0; // the least ground over that top
const LOW: f64 = 3600.0; // among the trees (worldlib's scatter.rs: few above 3300, none above 6300)
const HIGH: f64 = 6100.0;
const AMONG: f64 = 4700.0; // best about here: every other tree still stands
const GRID: f64 = 1000.0;
const LEVEL: f64 = 34.0; // the ground differs by no more than this about the hut
const LODGE_NEAR: f64 = 5000.0; // from the ski lodge at least
const PAD: f64 = 60.0; // level ground round the hut's walls

pub struct Found {
    pub score: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub fx: f64, // the way the hut's door looks
    pub fy: f64,
    pub cover: f64, // the least ground over the bunker
}

// The bunker's four corners from the middle of the hut: (a, f) in the hut's frame, `a` across its front and `f` out of its door.
pub fn under(lo: f64) -> [f64; 4] {
    let a = SHAFT_IN_HUT[0] - HUT_W * 0.5 - SHAFT[0];
    let f = SHAFT_IN_HUT[1] - HUT_D * 0.5 - SHAFT[1];
    [a - lo, a + WIDE + lo, f - lo, f + DEEP + lo]
}

// The spots worth a look, the best first: level enough, in the band, with a slope behind that is neither flat nor a wall. What stands on the
// island is not asked here (that takes longer, and most of these are free).
fn spots(seed: &Seed) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    let n = (crate::island::land_radius(seed.island) / GRID).ceil() as i32 * 3;
    for j in -n..n + 1 {
        for i in -n..n + 1 {
            let (x, y) = ((i as f64) * GRID / 3.0, (j as f64) * GRID / 3.0);
            if relief::height(seed, x, y) < 2400.0 {
                continue;
            }
            let z = land(seed, x, y);
            if z < LOW || z > HIGH {
                continue;
            }
            let t = tilt(seed, x, y, z, 150.0);
            if t > LEVEL {
                continue;
            }
            // the way the ground rises, in sixteenths of a turn
            let (gx, gy) = (land(seed, x + 700.0, y) - land(seed, x - 700.0, y), land(seed, x, y + 700.0) - land(seed, x, y - 700.0));
            let mut best = (-1.0e9, 0.0, 0.0);
            for d in 0..16 {
                let turn = (d as f64) * 0.39269908169872414;
                let (fx, fy) = (cos64(turn), sin64(turn));
                let down = -gx * fx - gy * fy;
                if down > best.0 {
                    best = (down, fx, fy);
                }
            }
            let (fx, fy) = (best.1, best.2);
            let back = land(seed, x - fx * 900.0, y - fy * 900.0) - z;
            let front = land(seed, x + fx * 500.0, y + fy * 500.0) - z;
            if back < 120.0 || back > 620.0 || front > 30.0 || front < -260.0 {
                continue;
            }
            // (level where it stands, a good slope behind it, and about where the trees get few)
            let score = -t / 20.0 + back.min(400.0) / 200.0 - (z - AMONG).abs() / 700.0;
            out.push(Found { score: score, x: x, y: y, z: z, fx: fx, fy: fy, cover: 0.0 });
        }
    }
    out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap());
    out
}

// The best place where nothing is in the way and the ground covers all of the bunker.
pub fn place(seed: &Seed, water: &IsleRivers, towns: &Vec<Town>, fields: &Vec<Airfield>, sites: &Vec<Site>, net: &IsleRoads) -> Option<Found> {
    let taken = Taken { seed: seed, water: water, towns: towns, fields: fields, sites: sites, net: net };
    for s in spots(seed) {
        if let Some(lift) = &net.lift {
            let l = lift.stands[0];
            if (l.x - s.x) * (l.x - s.x) + (l.y - s.y) * (l.y - s.y) < LODGE_NEAR * LODGE_NEAR {
                continue;
            }
        }
        let r = under(60.0);
        let mut least: f64 = 1.0e9;
        for j in 0..9 {
            for i in 0..11 {
                let a = r[0] + (r[1] - r[0]) * (i as f64) / 10.0;
                let f = r[2] + (r[3] - r[2]) * (j as f64) / 8.0;
                least = least.min(land(seed, s.x - s.fy * a + s.fx * f, s.y + s.fx * a + s.fy * f) - s.z + DOWN);
            }
        }
        if least >= COVER + 10.0 && taken.free(s.x, s.y, 900.0) {
            return Some(Found { cover: least, ..s });
        }
    }
    None
}

pub fn build(seed: &Seed, water: &IsleRivers, towns: &Vec<Town>, fields: &Vec<Airfield>, sites: &Vec<Site>, net: &IsleRoads) -> Option<OLot> {
    let f = place(seed, water, towns, fields, sites, net)?;
    Some(OLot { civic: crate::civic::BUNKER_SHED, through: false, x: f.x, y: f.y, fx: f.fx, fy: f.fy, w: HUT_W, d: HUT_D, front_b: HUT_D * 0.5, shift: 0.0, alt: f.z, idx: net.lots.len() as i32, tx: 0, ty: 0, px: f.x, py: f.y, phw: HUT_W * 0.5 + PAD, phd: HUT_D * 0.5 + PAD })
}
