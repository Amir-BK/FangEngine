// worldgen::airfield - one airfield for every town of size village or larger: a 600 m x 40 m grass runway at any heading, a small
// apron beside one end with a hangar, a control tower, a windsock, and a dirt track to the nearest road. It is a pure function of the seed and the
// town (placed once, cached in AirCache), and the same in grid and organic mode (only the track differs: it ends on the nearest road
// of the mode's own lattice).
//
// Frame: the runway's centre (cx, cy), unit axis (dx, dy) from threshold A (u = -HALF_LEN) to threshold B (u = +HALF_LEN) and the unit
// normal n = (-dy, dx) (v). World = (cx + dx u - dy v, cy + dy u + dx v). Game units: 1 m = 33.33 units.
//
// Placement: 24 tries (more for the spawn town, with relaxed rules and a note in `relaxed`), each a runway centre 1.5 to 3 town radii
// from the town centre, any heading, an apron side and end. A try must lie on land, clear of the town's own area and of every other
// town's, clear of lakes (2200 units round the strip), and the flattest (the height range of the long-wave altitude along the strip,
// at most 240 units = 7 m) wins after one more test: no road of the lattice within 2500 units of the strip or the apron (a lot sits
// beside a road, so none can land here, and no connector crosses the runway). The pad height is the middle of the range.
//
// Terrain: the runway and the apron are two flat pads of the same height (rotated rectangles, the format of organic::lot_pad, with a
// bank of BANK = 667 units, 20 m, like the 80-unit bank of a lot pad). Everything that reads the pads (relief nodes and the ground
// blend, terrain.rs) gets the airfields that can reach its chunk from AirCache::near: any pad whose rectangle is within GATHER of the
// chunk. The influence of a pad stops 3000 (REACH) + 667 (bank) + 141 (GUARD) = 3808 units from its rectangle, and a node of the chunk
// is inside the chunk square, so every chunk that a pad can touch gathers it and all of them see the same numbers.

use crate::hash::Seed;
use crate::relief::{range_near, AIR_MARGIN};
use crate::rng::MixRng;
use crate::roads::{floor_div, lattice_of, organic_radius, town_at, Town, TownCache, LAND_MIN_X, OMT, OMT_F, TOWN_REGION, VILLAGE, WN};
use crate::terrain::{altitude_at, rect_distance};
use crate::water::{cos64, sin64};
use crate::zones::{lake_with, Lake, LakeCache, REGION};

pub const HALF_LEN: f64 = 10000.0; // 600 m runway
pub const HALF_WID: f64 = 665.0; // 40 m wide
const CLIMB_LEN: f64 = 5500.0; // how far beyond its ends the slope of `headroom` goes, 165 m
pub const BANK: f64 = 667.0; // the blend into the surroundings, 20 m
const ROLL_BANK: f64 = 2.0; // on the rolling land so many times the spread under the strip: 1 : 4 where it is cut or filled most
const ROLL_RANGE: f64 = 660.0; // and the most a new place may spread there
const ROLL_KEEP: f64 = 1000.0; // the most for one that keeps the place it had
pub const PAD_MARGIN: f64 = 150.0; // the pad is this much larger than what is drawn on it
const LOW_WOODS: f64 = 13000.0; // how far round the runway no tree is above 17 m, 390 m: that is where aeroplanes turn in to land
pub const GATHER: f64 = 18000.0; // a chunk gathers an airfield whose pad or track is at most this far from the chunk square
pub const RT_CAP: f64 = 12000.0;
pub const MAX_REACH: f64 = 61000.0; // the farthest any part of an airfield (bank and track included) can be from its town's centre
// The towns kept. The distant stand-ins (worldlib's tile_ready) ask for every town within their radius, about a hundred at 12 km, and a
// cache that cannot hold them all places the same airfields again and again. A slot is under 200 bytes.
pub const AIR_SLOTS: usize = 256;
const TRIES: i32 = 24;
const SPAWN_TRIES: i32 = 64;
const TRACK_MAX: f64 = 14000.0; // the longest track
const TAU: f64 = 6.283185307179586;
const PI: f64 = 3.141592653589793;

// The apron (local frame u, v, half u, half v) and what is on it, relative to the runway.
const APRON_HU: f64 = 2400.0;
const APRON_HV: f64 = 1280.0;
const APRON_V0: f64 = 1220.0; // centre of the apron beyond the runway edge
const HANGAR_HU: f64 = 550.0;
const HANGAR_HV: f64 = 400.0;
const HANGAR_V0: f64 = 1900.0;
const PARK_V0: f64 = 700.0;
// The places a control tower can stand, best first: how far from the hangar's middle towards the middle of the runway, and how far beyond
// the runway's edge. All are on the apron's pad and behind the parked aircraft (which stand towards the runway's near end).
const TOWER_SPOTS: [[f64; 2]; 4] = [[1500.0, 1900.0], [2200.0, 2300.0], [-1500.0, 1900.0], [-2200.0, 2300.0]];
pub const TOWER_CLEAR: f64 = 600.0; // from the surfaces of other airfields
const TOWER_TRACK: f64 = 400.0; // from the middle of the own tracks to the tower's
const TOWER_HALF: f64 = 160.0;

#[derive(Clone, Copy)]
pub struct Airfield {
    pub ok: bool,
    pub sh: u32,
    pub island: u32,
    pub tx: i32, // the town's region
    pub ty: i32,
    pub relaxed: i32, // 0: placed by the plain rules; 1..3: the spawn town or an islet's village needed the rules relaxed (see compute)
    pub cx: f64,
    pub cy: f64,
    pub dx: f64,
    pub dy: f64,
    pub alt: f64,   // height of the pad
    pub side: f64,  // +1: the apron is on the left (+n) of the axis, -1 on the right
    pub end: f64,   // +1: the apron is at the B end, -1 at the A end
    pub range: f64, // the spread of the altitude under the strip before levelling
    pub bank: f64,  // how wide the blend into the surroundings is: BANK, more on the rolling land where much is cut or filled
    pub track: [[f64; 4]; 2], // the dirt track (from the apron to the nearest road), world coordinates, for grid and organic towns
    pub has_track: [bool; 2],
    pub fenced: bool, // a compound (airbase.rs): the airfields of an island with its own roads
    pub fence_out: [f64; 2], // how far beyond the runway's ends its fence stands (airbase.rs)
}

impl Airfield {
    pub fn none(sh: u32, tx: i32, ty: i32) -> Airfield {
        Airfield { ok: false, sh: sh, island: 0, tx: tx, ty: ty, relaxed: 0, cx: 0.0, cy: 0.0, dx: 1.0, dy: 0.0, alt: 0.0, side: 1.0, end: 1.0, range: 0.0, bank: BANK, track: [[0.0; 4]; 2], has_track: [false; 2], fenced: false, fence_out: [crate::airbase::END_OUT; 2] }
    }

    // Runway frame to world.
    pub fn world(&self, u: f64, v: f64) -> (f64, f64) {
        (self.cx + self.dx * u - self.dy * v, self.cy + self.dy * u + self.dx * v)
    }

    // World to the runway frame.
    pub fn local(&self, x: f64, y: f64) -> (f64, f64) {
        let ex = x - self.cx;
        let ey = y - self.cy;
        (ex * self.dx + ey * self.dy, -ex * self.dy + ey * self.dx)
    }

    // The apron as (u, v, half u, half v) in the runway frame.
    pub fn apron(&self) -> [f64; 4] {
        [self.end * (HALF_LEN - 3500.0), self.side * (HALF_WID + APRON_V0), APRON_HU, APRON_HV]
    }

    // The hangar's footprint as (u, v, half u, half v); its front (the big door) faces the runway.
    pub fn hangar(&self) -> [f64; 4] {
        [self.end * (HALF_LEN - 3500.0), self.side * (HALF_WID + HANGAR_V0), HANGAR_HU, HANGAR_HV]
    }

    // The control tower's footprint as (u, v, half u, half v), or None where no place for it is left. Two airfields can be so near each
    // other that their strips cross; the tower takes the first of its places that is TOWER_CLEAR from every other one's runway and apron,
    // else the farthest from them. `air` is a list from AirCache::near (it may hold this airfield). The places are at most 4500 units apart
    // and GATHER is 18000, so every chunk or tile within 1000 units of a place has all the airfields that count for it and gets one answer.
    pub fn tower(&self, air: &Vec<Airfield>) -> Option<[f64; 4]> {
        let mut best = TOWER_SPOTS[0];
        let mut far = 0.0;
        for k in 0..TOWER_SPOTS.len() {
            let s = TOWER_SPOTS[k];
            let c = self.world(self.end * (HALF_LEN - 3500.0 - s[0]), self.side * (HALF_WID + s[1]));
            if self.track_distance(false, c.0, c.1).min(self.track_distance(true, c.0, c.1)) < TOWER_TRACK {
                continue;
            }
            let mut d = TOWER_CLEAR;
            for i in 0..air.len() {
                if air[i].tx != self.tx || air[i].ty != self.ty {
                    d = d.min(air[i].footprint_distance(c.0, c.1) - TOWER_HALF * 1.5);
                }
            }
            if d > far {
                far = d;
                best = s;
            }
        }
        if far <= 0.0 {
            return None;
        }
        Some([self.end * (HALF_LEN - 3500.0 - best[0]), self.side * (HALF_WID + best[1]), TOWER_HALF, TOWER_HALF])
    }

    // Where the aeroplane is parked: the apron point, in front of the hangar, and the unit direction it faces (towards the runway).
    pub fn park_pos(&self) -> (f64, f64) {
        self.world(self.end * (HALF_LEN - 3500.0), self.side * (HALF_WID + PARK_V0))
    }
    pub fn park_dir(&self) -> (f64, f64) {
        (self.dy * self.side, -self.dx * self.side) // -side * n
    }

    // The windsock pole's foot (on the apron's edge by the runway).
    pub fn pole_pos(&self) -> (f64, f64) {
        self.world(self.end * (HALF_LEN - 3500.0) + 1800.0, self.side * (HALF_WID + 330.0))
    }

    // The two thresholds (the middle of each end of the runway) and the heading from A to B.
    pub fn threshold_a(&self) -> (f64, f64) {
        self.world(-HALF_LEN, 0.0)
    }
    pub fn threshold_b(&self) -> (f64, f64) {
        self.world(HALF_LEN, 0.0)
    }

    // The two flat pads, in the format of organic::lot_pad ([cx, cy, lx, ly, half along l, half across, height, bank, 0]).
    pub fn pads(&self) -> [[f64; 9]; 2] {
        let a = self.apron();
        let ac = self.world(a[0], a[1]);
        [
            [self.cx, self.cy, self.dx, self.dy, HALF_LEN + PAD_MARGIN, HALF_WID + PAD_MARGIN, self.alt, self.bank, 0.0],
            [ac.0, ac.1, self.dx, self.dy, a[2] + PAD_MARGIN, a[3] + PAD_MARGIN, self.alt, self.bank, 0.0],
        ]
    }

    // Distance from a point to the runway or the apron (0 on them).
    pub fn footprint_distance(&self, x: f64, y: f64) -> f64 {
        let (u, v) = self.local(x, y);
        let a = self.apron();
        let d0 = rect_distance(u, v, -HALF_LEN, -HALF_WID, HALF_LEN, HALF_WID);
        let d1 = rect_distance(u, v, a[0] - a[2], a[1] - a[3], a[0] + a[2], a[1] + a[3]);
        d0.min(d1)
    }

    // Distance from a point to the pad rectangles (the ones the terrain flattens).
    pub fn pad_distance(&self, x: f64, y: f64) -> f64 {
        let (u, v) = self.local(x, y);
        let a = self.apron();
        let d0 = rect_distance(u, v, -HALF_LEN - PAD_MARGIN, -HALF_WID - PAD_MARGIN, HALF_LEN + PAD_MARGIN, HALF_WID + PAD_MARGIN);
        let d1 = rect_distance(u, v, a[0] - a[2] - PAD_MARGIN, a[1] - a[3] - PAD_MARGIN, a[0] + a[2] + PAD_MARGIN, a[1] + a[3] + PAD_MARGIN);
        d0.min(d1)
    }

    // Distance to the nearest of the pads and the tracks of both modes: what decides whether a chunk takes the airfield into account.
    pub fn gather_distance(&self, x: f64, y: f64) -> f64 {
        self.pad_distance(x, y).min(self.track_distance(false, x, y)).min(self.track_distance(true, x, y))
    }

    // Distance from a point to the dirt track of the given mode (grid 0 or organic 1), 1e12 when there is none.
    pub fn track_distance(&self, organic: bool, x: f64, y: f64) -> f64 {
        let m = if organic { 1 } else { 0 };
        if !self.has_track[m] {
            return 1.0e12;
        }
        let t = self.track[m];
        seg_dist(x, y, t[0], t[1], t[2], t[3])
    }

    // How high something may stand at a point so as to be under the climb-out and the approach (game units; 1e9 off them): a slope from either
    // end of the runway, its floor widening. It ends inside GATHER, where an aeroplane is above anything but the tallest trees (`treetop`).
    pub fn headroom(&self, x: f64, y: f64) -> f64 {
        let (u, v) = self.local(x, y);
        let d = u.abs() - HALF_LEN;
        if d < 0.0 || d > CLIMB_LEN || v.abs() > HALF_WID + 500.0 + 0.12 * d {
            return 1.0e9;
        }
        60.0 + 0.065 * d
    }

    // The same for a tree: past that slope a steeper one, and round the whole airfield 17 m; from 540 m away as tall as trees get, 30 m.
    pub fn treetop(&self, x: f64, y: f64) -> f64 {
        let (u, v) = self.local(x, y);
        let d = u.abs() - HALF_LEN;
        let side = (v.abs() - HALF_WID).max(0.0);
        let far = (d.max(0.0) * d.max(0.0) + side * side).sqrt() - LOW_WOODS;
        let round = if far > 5000.0 { 1.0e9 } else { 560.0 + 0.092 * far.max(0.0) };
        if d <= CLIMB_LEN || v.abs() > HALF_WID + 500.0 + 0.12 * d {
            return self.headroom(x, y).min(round);
        }
        (60.0 + 0.065 * CLIMB_LEN + 0.15 * (d - CLIMB_LEN)).min(round)
    }

    // How far the ground beyond its ends rises into the climb-out, game units (below 0: it stays under it).
    pub fn rise(&self, seed: &Seed) -> f64 {
        let mut most: f64 = -1.0e9;
        for e in [-1.0, 1.0] {
            let mut d = 200.0;
            while d < CLIMB_LEN {
                for k in 0..5 {
                    let v = ((k as f64) * 0.5 - 1.0) * (HALF_WID + 0.12 * d);
                    let (x, y) = self.world(e * (HALF_LEN + d), v);
                    // (the pad's bank eases into it)
                    let up = (altitude_at(seed, x, y, crate::island::coast_dist(seed, x, y).max(0.0)) - self.alt) * (d / self.bank).min(1.0);
                    most = most.max(up - self.headroom(x, y));
                }
                d += 265.0;
            }
        }
        most
    }

    // Is a point on the runway, the apron or the track, or within `clear` of them?
    pub fn clear_of(&self, organic: bool, x: f64, y: f64, clear: f64) -> bool {
        self.footprint_distance(x, y) > clear && self.track_distance(organic, x, y) > clear * 0.4 && (!self.fenced || crate::airbase::keeps_off(self, x, y, clear))
    }
}

fn seg_dist(x: f64, y: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let vx = bx - ax;
    let vy = by - ay;
    let l2 = vx * vx + vy * vy;
    let mut t = 0.0;
    if l2 != 0.0 {
        t = (((x - ax) * vx + (y - ay) * vy) / l2).min(1.0).max(0.0);
    }
    let ex = x - (ax + t * vx);
    let ey = y - (ay + t * vy);
    (ex * ex + ey * ey).sqrt()
}

// The nearest point of a segment to a point.
fn seg_point(x: f64, y: f64, ax: f64, ay: f64, bx: f64, by: f64) -> (f64, f64) {
    let vx = bx - ax;
    let vy = by - ay;
    let l2 = vx * vx + vy * vy;
    let mut t = 0.0;
    if l2 != 0.0 {
        t = (((x - ax) * vx + (y - ay) * vy) / l2).min(1.0).max(0.0);
    }
    (ax + t * vx, ay + t * vy)
}

// The reach of a town for the purposes of placement: what its streets and its organic circle can cover (capped; the lattice road test
// is what really keeps the strip off the streets).
pub fn town_reach(t: &Town) -> f64 {
    let grid = ((2 * t.size + 1) as f64) * OMT_F;
    organic_radius(t).max(grid).min(RT_CAP)
}

// ---------------------------------------------------------------- the cache

#[derive(Clone, Copy)]
struct Entry {
    live: bool,
    af: Airfield,
    stamp: u32,
}

// The airfields of the towns seen lately (an entry with ok false remembers that the town has none), the placement being made in steps,
// and the switch that turns airfields off altogether.
pub struct AirCache {
    pub on: bool,
    slots: Vec<Entry>,
    tick: u32,
    job: Job,
    pub fixed: Vec<Airfield>, // the rolling land's, kept for good: also what the island's network found for all towns (Cache::ready_isle)
    was_towns: Vec<TownCache>, // one of each once asked for: the towns and lakes of the island without its rivers (the caches do not know of
    was_lakes: Vec<LakeCache>, // `Seed::rivers`, so the two worlds may not share them)
    blocks: Vec<(u32, u32, usize, i32, i32, Vec<Airfield>)>, // near_block's answers: seed, island, how many are fixed, block
}

impl AirCache {
    pub fn new() -> AirCache {
        let mut slots: Vec<Entry> = Vec::new();
        for _i in 0..AIR_SLOTS {
            slots.push(Entry { live: false, af: Airfield::none(0, 0, 0), stamp: 0 });
        }
        AirCache { on: false, slots: slots, tick: 0, job: Job::new(0, &Town::none(0, 0)), fixed: Vec::new(), was_towns: Vec::new(), was_lakes: Vec::new(), blocks: Vec::new() }
    }

    // The rolling land's airfield of a town.
    fn rolled(&mut self, seed: &Seed, towns: &mut TownCache, lakes: &mut LakeCache, t: &Town) -> Airfield {
        for i in 0..self.fixed.len() {
            let a = &self.fixed[i];
            if a.sh == seed.sh && a.island == seed.island && a.tx == t.tx && a.ty == t.ty {
                return *a;
            }
        }
        let mut af = Airfield::none(seed.sh, t.tx, t.ty);
        if t.ok && t.class >= VILLAGE && !seed.laid() {
            let mut old = *seed;
            old.rivers = false;
            if self.was_lakes.len() == 0 {
                self.was_towns.push(TownCache::new());
                self.was_lakes.push(LakeCache::new());
            }
            self.was_towns[0].organic = towns.organic;
            af = compute(&old, &mut self.was_towns[0], &mut self.was_lakes[0], t);
            if af.ok {
                level(seed, &Vec::new(), &mut af);
                if af.range > ROLL_KEEP {
                    let new = compute(seed, towns, lakes, t);
                    if new.ok {
                        af = new;
                    }
                }
            }
        }
        af.island = seed.island;
        self.fixed.push(af);
        af
    }

    pub fn is_cached(&self, seed: &Seed, tx: i32, ty: i32) -> bool {
        if rolls(seed) {
            for i in 0..self.fixed.len() {
                let a = &self.fixed[i];
                if a.sh == seed.sh && a.island == seed.island && a.tx == tx && a.ty == ty {
                    return true;
                }
            }
            return false;
        }
        for i in 0..AIR_SLOTS {
            let e = &self.slots[i];
            if e.live && e.af.sh == seed.sh && e.af.island == seed.island && e.af.tx == tx && e.af.ty == ty {
                return true;
            }
        }
        false
    }

    // The airfield of a town (ok false if it has none), placed when it is not cached: all at once, or the rest of it when `step` has begun it.
    pub fn get(&mut self, seed: &Seed, towns: &mut TownCache, lakes: &mut LakeCache, t: &Town) -> Airfield {
        if rolls(seed) {
            return self.rolled(seed, towns, lakes, t);
        }
        for i in 0..AIR_SLOTS {
            let e = self.slots[i];
            if e.live && e.af.sh == seed.sh && e.af.island == seed.island && e.af.tx == t.tx && e.af.ty == t.ty {
                self.tick = self.tick.wrapping_add(1);
                self.slots[i].stamp = self.tick;
                return e.af;
            }
        }
        if self.job.live && self.job.sh == seed.sh && self.job.island == seed.island && self.job.town.tx == t.tx && self.job.town.ty == t.ty {
            self.work(seed, towns, lakes, ALL);
            return self.job.af;
        }
        let mut af = if t.ok && t.class >= VILLAGE { compute(seed, towns, lakes, t) } else { Airfield::none(seed.sh, t.tx, t.ty) };
        af.island = seed.island;
        self.put(af);
        af
    }

    // One step of a placement (about 3 ms at most), for a caller that found town `t` missing. A placement that has been begun goes on
    // first, whatever its town, so that callers that ask for different towns never restart each other's.
    pub fn step(&mut self, seed: &Seed, towns: &mut TownCache, lakes: &mut LakeCache, t: &Town) {
        if !(self.job.live && self.job.sh == seed.sh && self.job.island == seed.island) {
            if self.is_cached(seed, t.tx, t.ty) {
                return;
            }
            if rolls(seed) {
                self.get(seed, towns, lakes, t);
                return;
            }
            if !(t.ok && t.class >= VILLAGE) {
                let mut af = Airfield::none(seed.sh, t.tx, t.ty);
                af.island = seed.island;
                self.put(af);
                return;
            }
            self.job = Job::new(seed.sh, t);
            self.job.island = seed.island;
            self.job.live = true;
        }
        self.work(seed, towns, lakes, STEP_POINTS);
    }

    // Goes on with the pending placement for `points`, and keeps the airfield when that finishes it.
    fn work(&mut self, seed: &Seed, towns: &mut TownCache, lakes: &mut LakeCache, points: u32) {
        let mut b = Budget { spent: 0, max: points };
        if advance(&mut self.job, seed, towns, lakes, &mut b) {
            self.job.live = false;
            let af = self.job.af;
            self.put(af);
        }
    }

    fn put(&mut self, af: Airfield) {
        let mut victim = 0usize;
        for i in 0..AIR_SLOTS {
            if !self.slots[i].live {
                victim = i;
                break;
            }
            if self.slots[i].stamp < self.slots[victim].stamp {
                victim = i;
            }
        }
        self.tick = self.tick.wrapping_add(1);
        self.slots[victim] = Entry { live: true, af: af, stamp: self.tick };
    }

    // The towns whose airfield could be within `reach` of a point (a cheap test by region, then the town itself): calls `f` style
    // through a vector of towns.
    fn towns_within(&self, seed: &Seed, px: f64, py: f64, reach: f64, out: &mut Vec<Town>) {
        let span = (TOWN_REGION as f64) * OMT_F;
        let rx = (px / span + 0.5).floor() as i32;
        let ry = (py / span + 0.5).floor() as i32;
        let n = ((reach + MAX_REACH + 14400.0) / span).ceil() as i32 + 1;
        for j in (ry - n)..(ry + n + 1) {
            for i in (rx - n)..(rx + n + 1) {
                let bx = (((i as f64) * span - px).abs() - 14400.0).max(0.0);
                let by = (((j as f64) * span - py).abs() - 14400.0).max(0.0);
                if (bx * bx + by * by).sqrt() > MAX_REACH + reach {
                    continue;
                }
                let t = town_at(seed, i, j);
                if !t.ok || t.class < VILLAGE {
                    continue;
                }
                let ex = (t.cx as f64) * OMT_F - px;
                let ey = (t.cy as f64) * OMT_F - py;
                if (ex * ex + ey * ey).sqrt() > MAX_REACH + reach {
                    continue;
                }
                out.push(t);
            }
        }
    }

    // Every airfield whose pad can reach the chunk square [x0, x1] x [y0, y1] (within GATHER of it): placed first if need be. The
    // towns are looked up by region, so a chunk far from any town costs a few hashes.
    pub fn near(&mut self, seed: &Seed, towns: &mut TownCache, lakes: &mut LakeCache, x0: f64, y0: f64, x1: f64, y1: f64, out: &mut Vec<Airfield>) {
        if !self.on {
            return;
        }
        let mut ts: Vec<Town> = Vec::new();
        let (mx, my, reach) = self.towns_of_square(seed, x0, y0, x1, y1, &mut ts);
        for k in 0..ts.len() {
            let af = self.get(seed, towns, lakes, &ts[k]);
            if af.ok && af.gather_distance(mx, my) <= reach {
                out.push(af);
            }
        }
    }

    // `near` for the whole block of 8 x 8 chunks that holds chunk (cx, cy), remembered: for who asks chunk after chunk and can take an airfield or
    // two more than the chunk's own (terrain.rs, lots_round).
    pub fn near_block(&mut self, seed: &Seed, towns: &mut TownCache, lakes: &mut LakeCache, cx: i32, cy: i32) -> Vec<Airfield> {
        let (bx, by) = (cx >> 3, cy >> 3);
        let key = (seed.sh, seed.island, self.fixed.len(), bx, by);
        for b in self.blocks.iter() {
            if (b.0, b.1, b.2, b.3, b.4) == key {
                return b.5.clone();
            }
        }
        let mut out: Vec<Airfield> = Vec::new();
        let (x0, y0) = ((bx as f64) * 8000.0, (by as f64) * 8000.0);
        self.near(seed, towns, lakes, x0, y0, x0 + 8000.0, y0 + 8000.0, &mut out);
        if self.blocks.len() >= 16 {
            self.blocks.remove(0);
        }
        self.blocks.push((key.0, key.1, key.2, key.3, key.4, out.clone()));
        out
    }

    // The towns `near` asks about for a square (appended to `ts`), the square's middle and the distance it gathers within.
    fn towns_of_square(&self, seed: &Seed, x0: f64, y0: f64, x1: f64, y1: f64, ts: &mut Vec<Town>) -> (f64, f64, f64) {
        let mx = (x0 + x1) * 0.5;
        let my = (y0 + y1) * 0.5;
        let half = ((x1 - x0) * 0.5 + (y1 - y0) * 0.5) * 0.7072; // the chunk's half diagonal, a little over
        self.towns_within(seed, mx, my, GATHER + half, ts);
        (mx, my, GATHER + half)
    }

    // A town whose airfield `near` would have to place for the square (None: all are cached, or airfields are off), for a caller that
    // places them one at a time (`get`) before it asks for the square.
    pub fn missing(&self, seed: &Seed, x0: f64, y0: f64, x1: f64, y1: f64) -> Option<Town> {
        if !self.on {
            return None;
        }
        let mut ts: Vec<Town> = Vec::new();
        self.towns_of_square(seed, x0, y0, x1, y1, &mut ts);
        for k in 0..ts.len() {
            if !self.is_cached(seed, ts[k].tx, ts[k].ty) {
                return Some(ts[k]);
            }
        }
        None
    }

    // Takes one step (see `step`) towards an airfield that is missing: the one already begun, else the nearest among the towns whose
    // airfield could be within `reach` of the point. True if it did.
    pub fn prefetch(&mut self, seed: &Seed, towns: &mut TownCache, lakes: &mut LakeCache, px: f64, py: f64, reach: f64) -> bool {
        if !self.on {
            return false;
        }
        if self.job.live && self.job.sh == seed.sh && self.job.island == seed.island {
            let t = self.job.town;
            self.step(seed, towns, lakes, &t);
            return true;
        }
        let mut ts: Vec<Town> = Vec::new();
        self.towns_within(seed, px, py, reach, &mut ts);
        let mut best: f64 = 1.0e18;
        let mut bi = ts.len();
        for k in 0..ts.len() {
            if self.is_cached(seed, ts[k].tx, ts[k].ty) {
                continue;
            }
            let ex = (ts[k].cx as f64) * OMT_F - px;
            let ey = (ts[k].cy as f64) * OMT_F - py;
            let d = ex * ex + ey * ey;
            if d < best {
                best = d;
                bi = k;
            }
        }
        if bi == ts.len() {
            return false;
        }
        let t = ts[bi];
        self.step(seed, towns, lakes, &t);
        true
    }

    // The nearest airfield to a point among those of the towns within `reach` (placing the ones that are missing). An island with its own roads
    // has a few, all of them in `fixed`: there it is the nearest of all.
    pub fn nearest(&mut self, seed: &Seed, towns: &mut TownCache, lakes: &mut LakeCache, px: f64, py: f64, reach: f64) -> Option<Airfield> {
        if !self.on {
            return None;
        }
        let mut best: f64 = 1.0e18;
        let mut found: Option<Airfield> = None;
        if seed.laid() {
            for k in 0..self.fixed.len() {
                let af = self.fixed[k];
                let d = (af.cx - px) * (af.cx - px) + (af.cy - py) * (af.cy - py);
                if af.ok && d < best {
                    best = d;
                    found = Some(af);
                }
            }
            return found;
        }
        let mut ts: Vec<Town> = Vec::new();
        self.towns_within(seed, px, py, reach, &mut ts);
        for k in 0..ts.len() {
            let af = self.get(seed, towns, lakes, &ts[k]);
            if !af.ok {
                continue;
            }
            let ex = af.cx - px;
            let ey = af.cy - py;
            let d = ex * ex + ey * ey;
            if d < best {
                best = d;
                found = Some(af);
            }
        }
        found
    }
}

// ---------------------------------------------------------------- placement

// A placement costs several milliseconds (most of it lake shapes that are not cached yet, about 1.3 ms each and up to 3, and the
// lattice windows of the road tests, about 0.1 ms each), so it can be made in steps: `Job` holds where it has got to and `advance` goes
// on from there until the step's points are spent. A point is one try that gets as far as the lakes, or one lattice window; a lake shape
// that is not cached is built only near the start of a step and ends it. Run to the end in one call (`get`) or in steps (`step`) it is the
// same code and the same airfield: a step only cuts between whole pieces of work, and never counts on the lake cache having kept a shape.
const STEP_POINTS: u32 = 12;
const LAKE_ROOM: u32 = 2; // the most a step may have spent when it starts to build a lake shape
const ALL: u32 = 1000000000; // no limit: run to the end

struct Budget {
    spent: u32,
    max: u32,
}

impl Budget {
    fn out(&self) -> bool {
        self.spent >= self.max
    }

    // May a lake shape that is not cached be built now? (In a step it is then the last costly thing.)
    fn lake(&mut self) -> bool {
        if self.max == ALL {
            return true;
        }
        if self.spent > LAKE_ROOM {
            return false;
        }
        self.spent = self.max;
        true
    }
}

// What a piece of the work answers.
const MORE: i32 = 0; // the points are spent: ask again
const YES: i32 = 1;
const NO: i32 = 2;

// The lattice road segments (world coordinates) of the windows that cover a box, for grid or organic towns, gathered a window at a time.
struct Scan {
    live: bool, // begun
    ix0: i32,
    ix1: i32,
    iy1: i32,
    wx: i32, // the next window
    wy: i32,
    segs: Vec<[f64; 4]>,
}

impl Scan {
    fn new() -> Scan {
        Scan { live: false, ix0: 0, ix1: 0, iy1: 0, wx: 0, wy: 0, segs: Vec::new() }
    }

    fn begin(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.live = true;
        self.ix0 = floor_div(x0 as i32, OMT) - 1;
        self.ix1 = floor_div(x1 as i32, OMT) + 1;
        self.iy1 = floor_div(y1 as i32, OMT) + 1;
        self.wx = self.ix0;
        self.wy = floor_div(y0 as i32, OMT) - 1;
        self.segs = Vec::new();
    }

    // Gathers windows until the points are spent; true once all are in.
    fn gather(&mut self, seed: &Seed, towns: &mut TownCache, organic: bool, b: &mut Budget) -> bool {
        let saved = towns.organic; // put back before returning: chunks are built between steps
        towns.organic = organic;
        while self.wy <= self.iy1 && !b.out() {
            b.spent += 1;
            let lat = lattice_of(seed, towns, organic, self.wx, self.wy);
            for k in 0..lat.nseg {
                let s = lat.seg[k];
                self.segs.push([(s[0] as f64) * OMT_F, (s[1] as f64) * OMT_F, (s[2] as f64) * OMT_F, (s[3] as f64) * OMT_F]);
            }
            self.wx += WN - 2;
            if self.wx > self.ix1 {
                self.wx = self.ix0;
                self.wy += WN - 2;
            }
        }
        towns.organic = saved;
        self.wy > self.iy1
    }
}

// The distance from the segment (given in the runway frame) to an axis-aligned rectangle of that frame, to within a few units
// (sampled every 120 units).
fn seg_rect_distance(u1: f64, v1: f64, u2: f64, v2: f64, r: &[f64; 4]) -> f64 {
    let steps = (((u2 - u1).abs() + (v2 - v1).abs()) / 120.0).ceil().max(1.0) as i32;
    let mut best: f64 = 1.0e12;
    for s in 0..(steps + 1) {
        let f = (s as f64) / (steps as f64);
        let u = u1 + (u2 - u1) * f;
        let v = v1 + (v2 - v1) * f;
        let d = rect_distance(u, v, r[0] - r[2], r[1] - r[3], r[0] + r[2], r[1] + r[3]);
        if d < best {
            best = d;
        }
    }
    best
}

// Lakes (centre and radius) of the regions near a box, with the radius the shape can reach.
fn lakes_around(seed: &Seed, towns: &mut TownCache, x0: f64, y0: f64, x1: f64, y1: f64, out: &mut Vec<(i32, i32, Lake)>) {
    let i0 = ((x0 - 17000.0) / REGION).floor() as i32;
    let i1 = ((x1 + 17000.0) / REGION).floor() as i32;
    let j0 = ((y0 - 17000.0) / REGION).floor() as i32;
    let j1 = ((y1 + 17000.0) / REGION).floor() as i32;
    for j in j0..(j1 + 1) {
        for i in i0..(i1 + 1) {
            if let Some(l) = lake_with(seed, towns, i, j) {
                out.push((i, j, l));
            }
        }
    }
}

// Does any of the points come within `clear` of the water of the lakes (their cover rectangles)? A lake far from every point is not
// even built. `next` is the lake to go on with (0 to begin): the answer is MORE when the step has no room to build it.
fn water_conflict(seed: &Seed, lakes: &mut LakeCache, around: &Vec<(i32, i32, Lake)>, pts: &Vec<(f64, f64)>, clear: f64, next: &mut usize, b: &mut Budget) -> i32 {
    while *next < around.len() {
        let k = *next;
        let l = around[k].2;
        let mut near = false;
        for p in 0..pts.len() {
            let ex = pts[p].0 - l.x;
            let ey = pts[p].1 - l.y;
            if (ex * ex + ey * ey).sqrt() < l.r * 1.6 + clear + 400.0 {
                near = true;
                break;
            }
        }
        if near {
            if !lakes.is_cached(seed, around[k].0, around[k].1) && !b.lake() {
                return MORE;
            }
            let s = lakes.slot(seed, around[k].0, around[k].1);
            if lakes.s[s].has {
                for q in 0..lakes.s[s].rects.len() {
                    let r = lakes.s[s].rects[q];
                    for p in 0..pts.len() {
                        if rect_distance(pts[p].0, pts[p].1, r[0], r[1], r[2], r[3]) < clear {
                            *next = 0;
                            return YES;
                        }
                    }
                }
            }
        }
        *next += 1;
    }
    *next = 0;
    NO
}

// A candidate before the road test.
#[derive(Clone, Copy)]
struct Cand {
    af: Airfield,
}

struct Rules {
    max_range: f64,
    road_margin: f64,
    d_lo: f64,
    d_hi: f64,
    tries: i32,
}

fn rules(pass: i32) -> Rules {
    match pass {
        0 => Rules { max_range: 240.0, road_margin: 2500.0, d_lo: 1.5, d_hi: 3.0, tries: TRIES },
        1 => Rules { max_range: 700.0, road_margin: 2500.0, d_lo: 1.5, d_hi: 3.0, tries: SPAWN_TRIES },
        2 => Rules { max_range: 1000.0, road_margin: 1500.0, d_lo: 1.5, d_hi: 3.0, tries: SPAWN_TRIES },
        _ => Rules { max_range: 1600.0, road_margin: 1200.0, d_lo: 1.2, d_hi: 4.0, tries: SPAWN_TRIES },
    }
}

// Where a placement has got to: `search`'s variables, between steps.
struct Job {
    live: bool, // AirCache's pending one is in use
    sh: u32,
    island: u32,
    town: Town,
    pass: i32, // the set of rules in use
    next: i32, // the next try
    cands: Vec<Cand>,
    done: Vec<bool>, // the candidates the road test has taken
    testing: bool,   // the road test of candidate `road` is under way
    road: usize,
    found: bool,      // `af` has passed it, and its tracks are being made
    mode: usize,      // the track being made: grid 0, organic 1
    scan: Scan,       // the lattice windows being gathered
    tried: Vec<bool>, // the road segments the track has given up on
    n: i32,           // and how many
    lake: usize,      // where the water test under way goes on
    af: Airfield,     // the result
}

impl Job {
    fn new(sh: u32, t: &Town) -> Job {
        Job { live: false, sh: sh, island: 0, town: *t, pass: 0, next: 0, cands: Vec::new(), done: Vec::new(), testing: false, road: 0, found: false, mode: 0, scan: Scan::new(), tried: Vec::new(), n: 0, lake: 0, af: Airfield::none(sh, t.tx, t.ty) }
    }
}

// On the rolling land an airfield stays where it is without that and its lakes, so that nobody's airfield moves; where the ground there is now
// too uneven for a strip the town looks for another place. A town without one gets none.
fn rolls(seed: &Seed) -> bool {
    seed.rivers && seed.relief && seed.island > 0
}

// The height of the pad, half way between the highest and the lowest ground under the strip and the apron, and what that takes.
fn level(seed: &Seed, around: &Vec<(i32, i32, Lake)>, af: &mut Airfield) {
    let ap = af.apron();
    let mut lo: f64 = 1.0e12;
    let mut hi: f64 = -1.0e12;
    let mut su = -HALF_LEN;
    while su <= HALF_LEN + 0.5 {
        for sv in 0..3 {
            let p = af.world(su, ((sv as f64) - 1.0) * HALF_WID);
            let alt = alt_at(seed, around, p.0, p.1);
            lo = lo.min(alt);
            hi = hi.max(alt);
        }
        su += 1000.0;
    }
    for q in 0..5 {
        let p = af.world(ap[0] + ((q as f64) - 2.0) * 1000.0, ap[1] + af.side * (APRON_HV * 0.9));
        let alt = alt_at(seed, around, p.0, p.1);
        lo = lo.min(alt);
        hi = hi.max(alt);
    }
    af.range = hi - lo;
    af.alt = (hi + lo) * 0.5;
    if seed.rivers {
        af.bank = BANK.max(af.range * ROLL_BANK);
    }
}

fn compute(seed: &Seed, towns: &mut TownCache, lakes: &mut LakeCache, t: &Town) -> Airfield {
    let mut job = Job::new(seed.sh, t);
    job.island = seed.island;
    let mut b = Budget { spent: 0, max: ALL };
    advance(&mut job, seed, towns, lakes, &mut b);
    job.af
}

// Goes on with a placement until the points are spent (false) or it is done (true: `job.af` is the town's airfield).
fn advance(job: &mut Job, seed: &Seed, towns: &mut TownCache, lakes: &mut LakeCache, b: &mut Budget) -> bool {
    let spawn = job.town.tx == 0 && job.town.ty == 0;
    let passes = if spawn || crate::island::village_at(seed, job.town.tx, job.town.ty) { 4 } else { 1 };
    while job.pass < passes {
        let r = rules(job.pass);
        let got = search(job, seed, towns, lakes, &r, b);
        if got == MORE {
            return false;
        }
        if got == YES {
            job.af.relaxed = job.pass;
            return true;
        }
        job.pass += 1;
        job.next = 0;
        job.cands = Vec::new();
        job.done = Vec::new();
    }
    job.af = Airfield::none(seed.sh, job.town.tx, job.town.ty);
    job.af.island = seed.island;
    true
}

// One pass under the rules `r`: the tries, then the road test from the flattest on, then the tracks of the winner (YES: `job.af`).
fn search(job: &mut Job, seed: &Seed, towns: &mut TownCache, lakes: &mut LakeCache, r: &Rules, b: &mut Budget) -> i32 {
    let t = job.town;
    let tcx = (t.cx as f64) * OMT_F;
    let tcy = (t.cy as f64) * OMT_F;
    let rt = town_reach(&t);
    // the other towns near enough to matter: (centre, reach)
    let mut others: Vec<[f64; 3]> = Vec::new();
    for j in (t.ty - 2)..(t.ty + 3) {
        for i in (t.tx - 2)..(t.tx + 3) {
            if i == t.tx && j == t.ty {
                continue;
            }
            let o = town_at(seed, i, j);
            if o.ok {
                others.push([(o.cx as f64) * OMT_F, (o.cy as f64) * OMT_F, town_reach(&o)]);
            }
        }
    }
    while job.next < r.tries {
        if b.out() || try_site(job, seed, towns, lakes, r, tcx, tcy, rt, &others, b) == MORE {
            return MORE;
        }
        job.next += 1;
    }
    // the flattest first; the first that passes the road test wins
    while job.done.len() < job.cands.len() {
        job.done.push(false);
    }
    while !job.found {
        if !job.testing {
            let mut bi = job.cands.len();
            let mut br: f64 = 1.0e18;
            for c in 0..job.cands.len() {
                if !job.done[c] && job.cands[c].af.range < br {
                    br = job.cands[c].af.range;
                    bi = c;
                }
            }
            if bi == job.cands.len() {
                return NO;
            }
            job.done[bi] = true;
            job.road = bi;
            job.testing = true;
            let af = job.cands[bi].af;
            let ap = af.apron();
            let m = r.road_margin + 400.0;
            let ex = HALF_LEN + m;
            let ey = ap[1].abs() + APRON_HV + m;
            let corners = [af.world(-ex, -ey), af.world(ex, -ey), af.world(ex, ey), af.world(-ex, ey)];
            let mut bx0: f64 = 1.0e12;
            let mut bx1: f64 = -1.0e12;
            let mut by0: f64 = 1.0e12;
            let mut by1: f64 = -1.0e12;
            for c in 0..4 {
                bx0 = bx0.min(corners[c].0);
                bx1 = bx1.max(corners[c].0);
                by0 = by0.min(corners[c].1);
                by1 = by1.max(corners[c].1);
            }
            job.scan.begin(bx0, by0, bx1, by1);
        }
        if !job.scan.gather(seed, towns, false, b) {
            return MORE;
        }
        job.testing = false;
        let af = job.cands[job.road].af;
        let ap = af.apron();
        let run = [0.0, 0.0, HALF_LEN, HALF_WID];
        let mut roads_clear = true;
        for s in 0..job.scan.segs.len() {
            let seg = job.scan.segs[s];
            let a = af.local(seg[0], seg[1]);
            let c = af.local(seg[2], seg[3]);
            if seg_rect_distance(a.0, a.1, c.0, c.1, &run) < r.road_margin || seg_rect_distance(a.0, a.1, c.0, c.1, &ap) < r.road_margin {
                roads_clear = false;
                break;
            }
        }
        if roads_clear {
            job.found = true;
            job.af = af;
            job.mode = 0;
            job.scan.live = false;
        }
    }
    // the track, for grid towns and for organic towns
    let af = job.af;
    let ap = af.apron();
    let far = af.world(ap[0], ap[1] + af.side * APRON_HV);
    while job.mode < 2 {
        if !job.scan.live {
            job.scan.begin(far.0 - 14500.0, far.1 - 14500.0, far.0 + 14500.0, far.1 + 14500.0);
            job.tried = Vec::new();
            job.n = 0;
        }
        if !job.scan.gather(seed, towns, job.mode == 1, b) || track_line(job, seed, towns, lakes, far, b) == MORE {
            return MORE;
        }
        job.mode += 1;
        job.scan.live = false;
    }
    YES
}

// One try of a pass: a site from the seed, and into the candidates if it is on land, clear of towns and water, and flat enough.
fn try_site(job: &mut Job, seed: &Seed, towns: &mut TownCache, lakes: &mut LakeCache, r: &Rules, tcx: f64, tcy: f64, rt: f64, others: &Vec<[f64; 3]>, b: &mut Budget) -> i32 {
    let t = job.town;
    let i = job.next;
    let mut k = seed.key();
    k.word("airfield");
    k.int(t.tx as i64);
    k.int(t.ty as i64);
    k.int(i as i64);
    let mut g = MixRng::from_key(&k);
    let a = g.next() * TAU;
    let d = rt * (r.d_lo + (r.d_hi - r.d_lo) * g.next());
    let h = a + PI * 0.5 + (g.next() - 0.5) * 1.2 * PI;
    let side = if g.next() < 0.5 { 1.0 } else { -1.0 };
    let end = if g.next() < 0.5 { 1.0 } else { -1.0 };
    let mut af = Airfield::none(seed.sh, t.tx, t.ty);
    af.island = seed.island;
    af.ok = true;
    af.cx = tcx + d * cos64(a);
    af.cy = tcy + d * sin64(a);
    af.dx = cos64(h);
    af.dy = sin64(h);
    af.side = side;
    af.end = end;
    // on land: every corner of the strip and the apron
    let mut land = true;
    let ap = af.apron();
    let ex = HALF_LEN + 3000.0;
    let ey = ap[1].abs() + APRON_HV + 3000.0;
    let corners = [af.world(-ex, -ey), af.world(ex, -ey), af.world(ex, ey), af.world(-ex, ey)];
    let mut bx0: f64 = 1.0e12;
    let mut bx1: f64 = -1.0e12;
    let mut by0: f64 = 1.0e12;
    let mut by1: f64 = -1.0e12;
    for c in 0..4 {
        bx0 = bx0.min(corners[c].0);
        bx1 = bx1.max(corners[c].0);
        by0 = by0.min(corners[c].1);
        by1 = by1.max(corners[c].1);
        if seed.island == 0 {
            if corners[c].0 < LAND_MIN_X + 6000.0 {
                land = false;
            }
        } else if !crate::island::on_land(seed, corners[c].0, corners[c].1, crate::island::BEACH + 1800.0) {
            land = false;
        }
    }
    if seed.island > 0 && !crate::island::on_land(seed, af.cx, af.cy, crate::island::BEACH + 1800.0) {
        land = false;
    }
    if !land {
        return NO;
    }
    // the mountain layer: nowhere near a massif (the circuit is flown over flat ground)
    let air_margin = if seed.island > 0 { crate::relief::ISLAND_AIR_MARGIN } else { AIR_MARGIN };
    if range_near(seed, af.cx, af.cy, air_margin) {
        return NO;
    }
    // the uplands: level ground, and none beside the circuit much higher than the strip (asked early: most places in the hills end here)
    if seed.island > 0 && seed.relief {
        let up = crate::upland::plateau(seed, af.cx, af.cy);
        for e in 0..2 {
            let p = af.world(if e == 0 { HALF_LEN } else { -HALF_LEN }, 0.0);
            if (crate::upland::plateau(seed, p.0, p.1) - up).abs() > r.max_range {
                return NO;
            }
        }
        if crate::upland::highest_round(seed, af.cx, af.cy, 14000.0) > up + 1000.0 || crate::upland::highest_round(seed, af.cx, af.cy, 28000.0) > up + 1000.0 {
            return NO;
        }
    }
    // clear of the towns (their reach and 1500 more)
    let own = af.local(tcx, tcy);
    let mut clear = rect_distance(own.0, own.1, -HALF_LEN, -HALF_WID, HALF_LEN, HALF_WID) >= rt + 1500.0 && rect_distance(own.0, own.1, ap[0] - ap[2], ap[1] - ap[3], ap[0] + ap[2], ap[1] + ap[3]) >= rt + 1500.0;
    for o in 0..others.len() {
        if !clear {
            break;
        }
        let l = af.local(others[o][0], others[o][1]);
        if rect_distance(l.0, l.1, -HALF_LEN, -ap[1].abs() - APRON_HV, HALF_LEN, ap[1].abs() + APRON_HV) < others[o][2] + 1500.0 {
            clear = false;
        }
    }
    if !clear {
        return NO;
    }
    b.spent += 1;
    // the strip's sample points: along the axis every 500 units, and along the far edge of the apron
    let mut pts: Vec<(f64, f64)> = Vec::new();
    let mut u = -HALF_LEN;
    while u <= HALF_LEN + 0.5 {
        pts.push(af.world(u, 0.0));
        u += 500.0;
    }
    let far = ap[1] + af.side * APRON_HV;
    for q in 0..5 {
        pts.push(af.world(ap[0] + ((q as f64) - 2.0) * 1000.0, far));
    }
    // lakes: none near the strip; and the water's distance (a circle's worth) for the altitude
    let mut around: Vec<(i32, i32, Lake)> = Vec::new();
    lakes_around(seed, towns, bx0, by0, bx1, by1, &mut around);
    let wet = water_conflict(seed, lakes, &around, &pts, 2450.0, &mut job.lake, b);
    if wet != NO {
        return if wet == MORE { MORE } else { NO };
    }
    // the spread of the altitude under the strip and the apron
    level(seed, &around, &mut af);
    // (the rolling land is levelled for a strip: up to 10 m cut at one place and filled at another, behind a bank as much wider)
    if af.range > (if seed.rivers { r.max_range.max(ROLL_RANGE) } else { r.max_range }) {
        return NO;
    }
    job.cands.push(Cand { af: af });
    YES
}

// The track of mode `job.mode` from `far`, over the gathered road segments (MORE, or done, with or without a track).
fn track_line(job: &mut Job, seed: &Seed, towns: &mut TownCache, lakes: &mut LakeCache, far: (f64, f64), b: &mut Budget) -> i32 {
    let mut around: Vec<(i32, i32, Lake)> = Vec::new();
    lakes_around(seed, towns, far.0 - 15000.0, far.1 - 15000.0, far.0 + 15000.0, far.1 + 15000.0, &mut around);
    while job.tried.len() < job.scan.segs.len() {
        job.tried.push(false);
    }
    let mut af = job.af;
    // the nearest road points, nearest first; the first whose straight line from the apron clears the runway and the water
    while job.n < 6 {
        let mut bs = job.scan.segs.len();
        let mut bd: f64 = 1.0e18;
        for s in 0..job.scan.segs.len() {
            if job.tried[s] {
                continue;
            }
            let seg = job.scan.segs[s];
            let d = seg_dist(far.0, far.1, seg[0], seg[1], seg[2], seg[3]);
            if d < bd {
                bd = d;
                bs = s;
            }
        }
        if bs == job.scan.segs.len() || bd > TRACK_MAX {
            break;
        }
        let seg = job.scan.segs[bs];
        let q = seg_point(far.0, far.1, seg[0], seg[1], seg[2], seg[3]);
        let lf = af.local(far.0, far.1);
        let lq = af.local(q.0, q.1);
        if seg_rect_distance(lf.0, lf.1, lq.0, lq.1, &[0.0, 0.0, HALF_LEN + 700.0, HALF_WID + 700.0]) >= 1.0 {
            let steps = ((bd / 300.0).ceil() as i32).max(1);
            let mut tp: Vec<(f64, f64)> = Vec::new();
            for s in 0..(steps + 1) {
                let f = (s as f64) / (steps as f64);
                tp.push((far.0 + (q.0 - far.0) * f, far.1 + (q.1 - far.1) * f));
            }
            let mut dry_track = true;
            if seed.island > 0 {
                for p in 0..tp.len() {
                    if !crate::island::on_land(seed, tp[p].0, tp[p].1, crate::island::BEACH + 200.0) {
                        dry_track = false;
                        break;
                    }
                }
            }
            if dry_track {
                let wet = water_conflict(seed, lakes, &around, &tp, 400.0, &mut job.lake, b);
                if wet == MORE {
                    return MORE;
                }
                if wet == NO {
                    af.track[job.mode] = [far.0, far.1, q.0, q.1];
                    af.has_track[job.mode] = true;
                    job.af = af;
                    break;
                }
            }
        }
        job.tried[bs] = true;
        job.n += 1;
    }
    NO
}

// The long-wave altitude at a point with the water's effect (the nearest lake circle, 0.9 of its radius: a good enough stand-in for
// the cover rectangles for choosing a flat place).
fn alt_at(seed: &Seed, lakes: &Vec<(i32, i32, Lake)>, x: f64, y: f64) -> f64 {
    let mut wd: f64 = 1.0e12;
    for k in 0..lakes.len() {
        let l = lakes[k].2;
        let ex = x - l.x;
        let ey = y - l.y;
        let d = ((ex * ex + ey * ey).sqrt() - l.r * 0.9).max(0.0);
        if d < wd {
            wd = d;
        }
    }
    if seed.island > 0 {
        let cd = crate::island::coast_dist(seed, x, y).max(0.0);
        if cd < wd {
            wd = cd;
        }
    }
    altitude_at(seed, x, y, wd)
}
