// skilift - the ski lodge of an island and the cable car behind it, which has not run for years (docs/design/mountains.md): where they stand.
// One of each on an island that has its own roads (isleroads.rs asks for it last, so that no road, river, site or other lot moves), and only
// with Seed::civic. The lodge is a lot like a farm's or a barn's, after all of those, on the most level shoulder near the snow
// line from which a straight line climbs to a white summit. worldlib's lodge.rs and skilift.rs build them.
//
// The cable car: a valley station beside the lodge, a summit station, and towers between them. Two cabins hung on two tracks, one to each
// side of the line, and pulled each other up and down. One is stuck where it stopped; the other track is broken and its cabin lies under it.
// Everything here is a function of the seed, the same numbers for every chunk and for the view from afar.

use crate::airfield::Airfield;
use crate::basins::land;
use crate::hash::Seed;
use crate::islerivers::IsleRivers;
use crate::island::{main_dist, on_land, BEACH};
use crate::isleroads::IsleRoads;
use crate::organic::{band_of, rect_seg, OLot, OPiece};
use crate::outposts::Site;
use crate::relief;
use crate::roads::{organic_radius, Town, OMT_F};
use crate::terrain::LOT_OFF_RIVER;
use crate::water::{cos64, sin64};

pub const LODGE_W: f64 = 576.0; // steps of the distant houses' sizes (worldlib's farhouses.rs)
pub const LODGE_D: f64 = 640.0;
pub const TRACK: f64 = 95.0; // a track from the middle line
pub const ROPE: f64 = 620.0; // the tracks above the foot of a tower
pub const DOCK: f64 = 186.0; // and above a station's floor
pub const HANG: f64 = 172.0; // from a track down to a cabin's floor
pub const CABIN: (f64, f64, f64) = (75.0, 42.0, 88.0); // half its length and width, and its height
pub const STATION: (f64, f64) = (210.0, 190.0); // half a station along the line and across it

// A station or a tower: where the tracks are held up.
#[derive(Clone, Copy)]
pub struct Stand {
    pub x: f64,
    pub y: f64,
    pub z: f64, // the ground there (a station's: its floor)
    pub rope: f64, // the tracks' height
}

#[derive(Clone)]
pub struct Skilift {
    pub ux: f64, // up the line
    pub uy: f64,
    pub stands: Vec<Stand>, // the valley station, the towers, the summit station
    pub span: usize, // the cabins hang between stands[span] and the next
}

const BEHIND: f64 = 960.0; // from the middle of the lodge to that of the valley station
const LOW: f64 = 6600.0; // the lodge stands above the last trees and bushes (scatter.rs) and below most of the snow
const HIGH: f64 = 10800.0;
const WHITE: f64 = 10200.0; // the summit station is at least this high
const GAIN: f64 = 1900.0; // and this much above the lodge
const CLEAR: f64 = HANG + 90.0; // the least from the ground to a track
const LONGEST: f64 = 3400.0; // from tower to tower
const GRID: f64 = 1500.0;

impl Skilift {
    // The tracks' height at `t` (0 to 1) of the span after stand `k`: they hang down a little between the two.
    pub fn rope(&self, k: usize, t: f64) -> f64 {
        hang(&self.stands[k], &self.stands[k + 1], t)
    }

    // The pads under the two stations, as an organic lot's (organic::lot_pad): the ground is level there.
    pub fn pads(&self) -> [[f64; 9]; 2] {
        let (a, b) = (self.stands[0], self.stands[self.stands.len() - 1]);
        let of = |s: Stand| [s.x, s.y, self.ux, self.uy, STATION.0 + 110.0, STATION.1 + 110.0, s.z, 0.0, 0.0];
        [of(a), of(b)]
    }
}

fn hang(a: &Stand, b: &Stand, t: f64) -> f64 {
    let run = ((b.x - a.x) * (b.x - a.x) + (b.y - a.y) * (b.y - a.y)).sqrt();
    a.rope + (b.rope - a.rope) * t - 0.1 * run * t * (1.0 - t)
}

// How much the ground within `r` of (x, y) differs from it, at the most.
pub(crate) fn tilt(seed: &Seed, x: f64, y: f64, z: f64, r: f64) -> f64 {
    let mut most: f64 = 0.0;
    for c in 0..8 {
        let (a, b) = ([1.0, 0.7, 0.0, -0.7, -1.0, -0.7, 0.0, 0.7][c], [0.0, 0.7, 1.0, 0.7, 0.0, -0.7, -1.0, -0.7][c]);
        most = most.max((land(seed, x + r * a, y + r * b) - z).abs());
    }
    most
}

// What must not be near the lodge, a station or a tower.
pub(crate) struct Taken<'a> {
    pub seed: &'a Seed,
    pub water: &'a IsleRivers,
    pub towns: &'a Vec<Town>,
    pub fields: &'a Vec<Airfield>,
    pub sites: &'a Vec<Site>,
    pub net: &'a IsleRoads,
}

impl Taken<'_> {
    pub fn free(&self, x: f64, y: f64, r: f64) -> bool {
        if !on_land(self.seed, x, y, BEACH + 600.0) || main_dist(self.seed.sh, self.seed.island, x, y) <= 0.0 || self.water.edge(x, y) < LOT_OFF_RIVER {
            return false;
        }
        for k in 0..self.towns.len() {
            let t = &self.towns[k];
            let (dx, dy, far) = ((t.cx as f64) * OMT_F - x, (t.cy as f64) * OMT_F - y, organic_radius(t) + 1000.0 + r);
            if dx * dx + dy * dy < far * far {
                return false;
            }
        }
        for k in 0..self.fields.len() {
            if self.fields[k].footprint_distance(x, y) < 3000.0 + r || self.fields[k].headroom(x, y) < 1.0e6 {
                return false;
            }
        }
        for k in 0..self.sites.len() {
            let s = &self.sites[k];
            if (s.x - x).abs().max((s.y - y).abs()) < s.half + 900.0 + r {
                return false;
            }
        }
        for k in 0..self.net.lots.len() {
            let l = &self.net.lots[k];
            if (l.px - x).abs().max((l.py - y).abs()) < 1500.0 + r {
                return false;
            }
        }
        let mut near: Vec<OPiece> = Vec::new();
        self.net.pieces_near(x, y, x, y, 900.0 + r, &mut near);
        for k in 0..near.len() {
            let o = near[k];
            if rect_seg(x, y, 1.0, 0.0, r, r, o.x1, o.y1, o.x2, o.y2) < o.hw + band_of(o.road) + 90.0 {
                return false;
            }
        }
        true
    }
}

// The stands of a line from the valley station at (x, y) along (ux, uy) with the summit station `long` away, if the tracks clear the
// ground all the way with a handful of towers.
fn string(seed: &Seed, x: f64, y: f64, ux: f64, uy: f64, long: f64) -> Option<Vec<Stand>> {
    let ground = |a: f64| land(seed, x + ux * a, y + uy * a);
    let (z0, z1) = (ground(0.0), ground(long));
    let least = (long / LONGEST).ceil() as usize;
    for n in least.max(2)..8 {
        let mut stands = Vec::new();
        for k in 0..n + 1 {
            let a = long * (k as f64) / (n as f64);
            let z = if k == 0 { z0 } else if k == n { z1 } else { ground(a) };
            let up = if k == 0 || k == n { DOCK } else { ROPE };
            stands.push(Stand { x: x + ux * a, y: y + uy * a, z: z, rope: z + up });
        }
        let steps = (long / 100.0) as usize;
        let mut clear = true;
        for i in 0..steps {
            let a = long * (i as f64 + 0.5) / (steps as f64);
            let end = a.min(long - a);
            if end < 450.0 {
                continue; // (over the stations' own floors and before them, where the cabins come in low)
            }
            let k = ((a * (n as f64) / long) as usize).min(n - 1);
            let t = a * (n as f64) / long - k as f64;
            let need = if end < 1300.0 { CLEAR * (0.45 + 0.55 * (end - 450.0) / 850.0) } else { CLEAR };
            if hang(&stands[k], &stands[k + 1], t) - ground(a) < need {
                clear = false;
                break;
            }
        }
        if clear {
            return Some(stands);
        }
    }
    None
}

pub struct Found {
    pub score: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub tilt: f64,
    pub lift: Skilift,
}

// The best places, the best first (the lift's check prints them; the island takes the first).
pub fn places(seed: &Seed, water: &IsleRivers, towns: &Vec<Town>, fields: &Vec<Airfield>, sites: &Vec<Site>, net: &IsleRoads) -> Vec<Found> {
    let taken = Taken { seed: seed, water: water, towns: towns, fields: fields, sites: sites, net: net };
    let mut spots: Vec<[f64; 5]> = Vec::new();
    let n = (crate::island::land_radius(seed.island) / GRID).ceil() as i32;
    for j in -n..n + 1 {
        for i in -n..n + 1 {
            let (x, y) = ((i as f64) * GRID, (j as f64) * GRID);
            if relief::height(seed, x, y) < 3000.0 {
                continue;
            }
            // the most level place about there
            let mut best = [1.0e9, 0.0, 0.0, 0.0, 0.0];
            for q in 0..9 {
                let (px, py) = (x + ((q % 3) as f64 - 1.0) * 500.0, y + ((q / 3) as f64 - 1.0) * 500.0);
                let z = land(seed, px, py);
                if z < LOW || z > HIGH {
                    continue;
                }
                let t = tilt(seed, px, py, z, 520.0);
                if t < best[0] {
                    best = [t, px, py, z, 0.0];
                }
            }
            if best[0] < 420.0 * 0.32 {
                spots.push(best);
            }
        }
    }
    spots.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap());
    let mut out: Vec<Found> = Vec::new();
    for k in 0..spots.len().min(400) {
        let [t, x, y, z, _] = spots[k];
        if !taken.free(x, y, 500.0) {
            continue;
        }
        for d in 0..32 {
            let turn = (d as f64) * 0.19634954084936207;
            let (ux, uy) = (cos64(turn), sin64(turn));
            let (sx, sy) = (x + ux * BEHIND, y + uy * BEHIND);
            let sz = land(seed, sx, sy);
            // (a walker goes from the lodge's back door to the station)
            if (sz - z).abs() > 90.0 || tilt(seed, sx, sy, sz, 260.0) > 110.0 {
                continue;
            }
            for l in 0..15 {
                let long = 4500.0 + (l as f64) * 600.0;
                let (ex, ey) = (sx + ux * long, sy + uy * long);
                let ez = land(seed, ex, ey);
                if ez < WHITE || ez - z < GAIN {
                    continue;
                }
                let crest = tilt(seed, ex, ey, ez, 260.0);
                if crest > 120.0 {
                    continue;
                }
                // level places near the snow and a long way up; the summit rather a summit
                let score = (z - LOW) / 1400.0 + (ez - z).min(5000.0) / 1000.0 + long / 6000.0 - t / 45.0 - crest / 80.0 - (sz - z).abs() / 150.0;
                if out.len() > 0 && score <= out[out.len() - 1].score && out.len() >= 5 {
                    continue;
                }
                let stands = match string(seed, sx, sy, ux, uy, long) {
                    Some(s) => s,
                    None => continue,
                };
                let mut free = true;
                for s in stands.iter() {
                    free = free && taken.free(s.x, s.y, 260.0);
                }
                if !free {
                    continue;
                }
                let span = (stands.len() - 1) / 2;
                let found = Found { score: score, x: x, y: y, z: z, tilt: t, lift: Skilift { ux: ux, uy: uy, stands: stands, span: span } };
                let mut at = out.len();
                while at > 0 && out[at - 1].score < found.score {
                    at -= 1;
                }
                out.insert(at, found);
                out.truncate(5);
            }
        }
    }
    out
}

// The lodge's lot, its front away from the line, and the lift. Its pad goes 230 out before the front: a terrace, where no boulder stands
// before the door.
pub fn build(seed: &Seed, water: &IsleRivers, towns: &Vec<Town>, fields: &Vec<Airfield>, sites: &Vec<Site>, net: &IsleRoads) -> Option<(OLot, Skilift)> {
    let mut all = places(seed, water, towns, fields, sites, net);
    if all.is_empty() {
        return None;
    }
    let f = all.swap_remove(0);
    let (w, d) = (LODGE_W, LODGE_D);
    let lot = OLot { civic: crate::civic::LODGE, through: false, x: f.x, y: f.y, fx: -f.lift.ux, fy: -f.lift.uy, w: w, d: d, front_b: d * 0.5, shift: 0.0, alt: f.z, idx: net.lots.len() as i32, tx: 0, ty: 0, px: f.x - f.lift.ux * 70.0, py: f.y - f.lift.uy * 70.0, phw: w * 0.5 + 70.0, phd: d * 0.5 + 160.0 };
    Some((lot, f.lift))
}
