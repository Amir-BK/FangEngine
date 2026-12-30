// worldgen::islerivers - the rivers of an island (Seed::island with Seed::relief and Seed::rivers), from its own ground.
//
// The network of rivers.rs is the game's, for an endless land whose ground is made to fit it. An island has its ground, its lakes and a sea
// all round, so its rivers come from those (docs/design/rolling-land.md). basins.rs finds over a grid of CELL where the lakes are, every cell's way
// to the sea and the rain along those ways. Where enough comes together a river runs, from lake to lake: its way over the grid becomes a smooth course
// (corners cut, a sideways swing), its width grows with the rain, and its level is taken from the land under that course and at its banks.
// Towns, airfields, sites and the start are kept dry. The whole island is worked out once (terrain::Cache::ready_isle).

use crate::airfield::Airfield;
use crate::basins::{land, Basin, Basins, Pool};
use crate::hash::{mix, Seed};
use crate::island;
use crate::noise::{smooth, vnoise_t};
use crate::outposts;
use crate::roads::{organic_radius, town_at, OMT_F, TOWN_REGION, VILLAGE};
use crate::terrain::{altitude_at, Cache};
use crate::water::sin64;
use crate::zones::{lake_with, REGION};

pub const CELL: f64 = 1000.0;
pub const SPAWN_DRY: f64 = 9000.0;
pub const TOWN_DRY: f64 = 900.0; // beyond the town's circle
pub const WORKS_DRY: f64 = 300.0; // beyond an airfield's pads and a site's square
pub const DRY_CELL: f64 = 700.0; // a cell this near to dry ground carries no way: a step between two others cannot cut across it
pub const LAKE: u8 = 4;

pub const SOURCE: u32 = 900; // cells of rain where a stream begins: 0.8 km2
pub const TRIB_SOURCE: u32 = 240; // smaller feeder brooks and dendritic tributaries (0.22 km2)
pub const CUT: f64 = 25.0; // the water below the land it starts on
pub const DEEPEST: f64 = 330.0; // 10 m: a way that would have to be cut deeper carries no river, and one begins beyond it
pub const LEVEE: f64 = 60.0; // where the land beside a river is lower than its water it is raised, by so much at most
pub const STEEPEST: f64 = 0.35; // gives way to DEEPEST where the land falls faster: rapids
pub const WATER: f64 = -1.5; // the level of the sea (worldlib's WATER_Y)
pub const VALLEY: f64 = 1200.0; // how far beyond its water's edge a river can matter
const SOURCE_HALF: f64 = 24.0;
const TAPER: f64 = 0.15; // how much the half width may grow per unit of length below a source
const STEP: f64 = 320.0; // the longest segment a course is laid out with
const JITTER: f64 = 250.0; // a way's points move off the middles of their cells by so much
const STRAIGHT: f64 = 2600.0;
const FADE: f64 = 600.0; // the swing dies out this near a junction, a lake or a mouth
pub const NONE: u32 = 0xffff_ffff;
const TAU: f64 = 6.283185307179586;

// Ground that stays dry: all that is within `r` of a rectangle (half sides hx along the unit axis (ax, ay), hy across; 0 x 0: a circle).
#[derive(Clone, Copy)]
pub struct Dry {
    pub x: f64,
    pub y: f64,
    pub ax: f64,
    pub ay: f64,
    pub hx: f64,
    pub hy: f64,
    pub r: f64,
}

impl Dry {
    fn circle(x: f64, y: f64, r: f64) -> Dry {
        Dry { x: x, y: y, ax: 1.0, ay: 0.0, hx: 0.0, hy: 0.0, r: r }
    }

    // The nearest point of the rectangle.
    fn nearest(&self, px: f64, py: f64) -> (f64, f64) {
        let ex = px - self.x;
        let ey = py - self.y;
        let u = (ex * self.ax + ey * self.ay).max(-self.hx).min(self.hx);
        let v = (ey * self.ax - ex * self.ay).max(-self.hy).min(self.hy);
        (self.x + self.ax * u - self.ay * v, self.y + self.ay * u + self.ax * v)
    }

    // How far (px, py) is outside the dry ground (below 0: in it).
    pub fn distance(&self, px: f64, py: f64) -> f64 {
        let c = self.nearest(px, py);
        ((px - c.0) * (px - c.0) + (py - c.1) * (py - c.1)).sqrt() - self.r
    }
}

pub struct Grid {
    pub n: usize, // cells along a side; the middle of cell (n / 2, n / 2) is (0, 0)
    pub h: Vec<f32>,
    pub flag: Vec<u8>,
    pub down: Vec<u32>, // the cell it drains to; itself at the sea
    pub rain: Vec<u32>, // the cells that drain through it, itself too
    pub order: Vec<u32>, // the land from the sea inward
}

impl Grid {
    pub fn at(&self, k: usize) -> (f64, f64) {
        let m = (self.n / 2) as f64;
        (((k % self.n) as f64 - m) * CELL, ((k / self.n) as f64 - m) * CELL)
    }

    // The cells (i0, j0, i1, j1, the last two included) that cover the square of half side w round (x, y).
    pub fn cover(&self, x: f64, y: f64, w: f64) -> (usize, usize, usize, usize) {
        let m = (self.n / 2) as f64;
        let last = (self.n - 1) as f64;
        let i0 = ((x - w) / CELL + m).floor().max(0.0).min(last) as usize;
        let j0 = ((y - w) / CELL + m).floor().max(0.0).min(last) as usize;
        let i1 = ((x + w) / CELL + m).ceil().max(0.0).min(last) as usize;
        let j1 = ((y + w) / CELL + m).ceil().max(0.0).min(last) as usize;
        (i0, j0, i1, j1)
    }
}

// The distance from (x, y) to the water of the nearest lake, for the land's height ([x, y, radius] each).
pub fn lake_distance(lakes: &Vec<[f64; 3]>, x: f64, y: f64) -> f64 {
    let mut best = 1.0e9f64;
    for i in 0..lakes.len() {
        let l = lakes[i];
        let dx = x - l[0];
        let dy = y - l[1];
        if dx.abs() - l[2] < best && dy.abs() - l[2] < best {
            best = best.min(((dx * dx + dy * dy).sqrt() - l[2]).max(0.0));
        }
    }
    best
}

pub fn height_at(seed: &Seed, x: f64, y: f64, lake_d: f64) -> f64 {
    let d = island::main_dist(seed.sh, seed.island, x, y);
    if d <= 0.0 {
        -1.0
    } else {
        altitude_at(seed, x, y, d.min(lake_d)) + crate::relief::height(seed, x, y)
    }
}

// Is (x, y) where a lake's water stands, as far as the rivers are concerned?
pub fn in_lake(lakes: &Vec<[f64; 3]>, x: f64, y: f64) -> bool {
    for i in 0..lakes.len() {
        let l = lakes[i];
        let r = l[2].max(0.75 * CELL);
        if (x - l[0]) * (x - l[0]) + (y - l[1]) * (y - l[1]) < r * r {
            return true;
        }
    }
    false
}

// The open cells, the lowest first (a binary heap).
pub struct Heap {
    pub v: Vec<(f32, u32)>,
}

impl Heap {
    pub fn push(&mut self, p: f32, k: u32) {
        let mut i = self.v.len();
        self.v.push((p, k));
        while i > 0 {
            let up = (i - 1) / 2;
            if self.v[up].0 <= self.v[i].0 {
                break;
            }
            self.v.swap(up, i);
            i = up;
        }
    }

    pub fn pop(&mut self) -> Option<(f32, u32)> {
        let n = self.v.len();
        if n == 0 {
            return None;
        }
        self.v.swap(0, n - 1);
        let top = self.v.pop();
        let n = n - 1;
        let mut i = 0;
        loop {
            let mut c = 2 * i + 1;
            if c >= n {
                break;
            }
            if c + 1 < n && self.v[c + 1].0 < self.v[c].0 {
                c += 1;
            }
            if self.v[i].0 <= self.v[c].0 {
                break;
            }
            self.v.swap(i, c);
            i = c;
        }
        top
    }
}

// The lakes of the island without its rivers (`seed.rivers` off): the middle and the radius of the water that the land falls to.
pub fn island_lakes(seed: &Seed, cache: &mut Cache) -> Vec<[f64; 3]> {
    let mut lakes: Vec<[f64; 3]> = Vec::new();
    let q = ((seed.island as f64) / REGION).ceil() as i32;
    for ry in -q..q {
        for rx in -q..q {
            if let Some(l) = lake_with(seed, &mut cache.towns, rx, ry) {
                lakes.push([l.x, l.y, l.r * 0.6]);
            }
        }
    }
    lakes
}

// All the dry ground of the island: the start, the towns, the airfields' pads and the sites' squares. `seed.civic` has to be on.
// The sites go into `sites`, with their tiles.
pub fn dry_ground(seed: &Seed, cache: &mut Cache, sites: &mut Vec<(i32, i32, outposts::Site)>) -> Vec<Dry> {
    let mut dry: Vec<Dry> = Vec::new();
    dry.push(Dry::circle(0.0, 0.0, SPAWN_DRY));
    let span = (TOWN_REGION as f64) * OMT_F;
    let t = ((seed.island as f64) / span).ceil() as i32 + 1;
    for ty in -t..(t + 1) {
        for tx in -t..(t + 1) {
            let town = town_at(seed, tx, ty);
            if !town.ok {
                continue;
            }
            dry.push(Dry::circle((town.cx as f64) * OMT_F, (town.cy as f64) * OMT_F, organic_radius(&town) + TOWN_DRY));
            if cache.air.on && town.class >= VILLAGE {
                let af = cache.air.get(seed, &mut cache.towns, &mut cache.lakes, &town);
                if af.ok {
                    let pads = af.pads();
                    for i in 0..2 {
                        let p = pads[i];
                        dry.push(Dry { x: p[0], y: p[1], ax: p[2], ay: p[3], hx: p[4], hy: p[5], r: WORKS_DRY.max(if seed.rivers { p[7] } else { 0.0 }) });
                    }
                }
            }
        }
    }
    let q = ((seed.island as f64) / REGION).ceil() as i32 + 1;
    for ty in -q..q {
        for tx in -q..q {
            if let Some(s) = outposts::site(seed, cache, tx, ty) {
                sites.push((tx, ty, s));
                dry.push(Dry { x: s.x, y: s.y, ax: 1.0, ay: 0.0, hx: s.half, hy: s.half, r: WORKS_DRY });
            }
        }
    }
    dry
}

// ---------------------------------------------------------------- courses

// The half width of so much rain (in cells of 900 m2): brooks 38 to 60, streams 60 to 100, rivers 130 to 220 from 6 km2, wide ones 250 to 400 from 15,
// with a short ramp between the classes.
pub fn half_of(rain: u32) -> f64 {
    let km2 = (rain as f64) * 0.0009;
    let at = [[0.20, 38.0], [0.8, 60.0], [5.0, 100.0], [6.0, 130.0], [14.0, 220.0], [15.0, 250.0], [40.0, 400.0]];
    if km2 <= at[0][0] {
        return at[0][1];
    }
    for i in 1..7 {
        if km2 < at[i][0] {
            return at[i - 1][1] + (at[i][1] - at[i - 1][1]) * (km2 - at[i - 1][0]) / (at[i][0] - at[i - 1][0]);
        }
    }
    at[6][1]
}

// 0 a stream, 1 a river, 2 a wide one.
pub fn class_of(half: f64) -> u8 {
    if half < 115.0 {
        0
    } else if half < 235.0 {
        1
    } else {
        2
    }
}

fn length(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((b[0] - a[0]) * (b[0] - a[0]) + (b[1] - a[1]) * (b[1] - a[1])).sqrt()
}

fn side(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

// Do the segments cross inside both? (Ones that share an end meet there; that is not a crossing.)
pub fn crosses(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    if (a[0] == c[0] && a[1] == c[1]) || (a[0] == d[0] && a[1] == d[1]) || (b[0] == c[0] && b[1] == c[1]) || (b[0] == d[0] && b[1] == d[1]) {
        return false;
    }
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

// Moves a point out of the dry ground until water of half width `half` round it stays outside.
fn push_out(dry: &Vec<Dry>, p: [f64; 2], half: f64) -> [f64; 2] {
    let need = half + 10.0;
    let mut q = p;
    for _pass in 0..4 {
        let mut moved = false;
        for i in 0..dry.len() {
            let s = dry[i];
            if (q[0] - s.x).abs() > s.hx + s.hy + s.r + need || (q[1] - s.y).abs() > s.hx + s.hy + s.r + need {
                continue;
            }
            let d = s.distance(q[0], q[1]);
            if d >= need {
                continue;
            }
            let c = s.nearest(q[0], q[1]);
            let mut ex = q[0] - c.0;
            let mut ey = q[1] - c.1;
            let mut l = (ex * ex + ey * ey).sqrt();
            let gap = s.r + need;
            if l < 1.0 {
                // inside the rectangle itself: away from its middle, past its corner
                ex = q[0] - s.x;
                ey = q[1] - s.y;
                l = (ex * ex + ey * ey).sqrt();
                if l < 1.0 {
                    ex = 1.0;
                    ey = 0.0;
                    l = 1.0;
                }
                let out = s.hx + s.hy + gap;
                q = [s.x + ex / l * out, s.y + ey / l * out];
            } else {
                q = [c.0 + ex / l * gap, c.1 + ey / l * gap];
            }
            moved = true;
        }
        if !moved {
            break;
        }
    }
    q
}

fn clear_of_dry(dry: &Vec<Dry>, p: [f64; 2], half: f64) -> bool {
    for i in 0..dry.len() {
        let s = dry[i];
        if (p[0] - s.x).abs() > s.hx + s.hy + s.r + half || (p[1] - s.y).abs() > s.hx + s.hy + s.r + half {
            continue;
        }
        if s.distance(p[0], p[1]) < half {
            return false;
        }
    }
    true
}

// One round of corner cutting; the ends stay.
fn cut_corners(p: &Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    if p.len() < 3 {
        return p.clone();
    }
    let mut out: Vec<[f64; 2]> = Vec::new();
    out.push(p[0]);
    for i in 0..(p.len() - 1) {
        let a = p[i];
        let b = p[i + 1];
        if i > 0 {
            out.push([a[0] * 0.75 + b[0] * 0.25, a[1] * 0.75 + b[1] * 0.25]);
        }
        if i + 2 < p.len() {
            out.push([a[0] * 0.25 + b[0] * 0.75, a[1] * 0.25 + b[1] * 0.75]);
        }
    }
    out.push(p[p.len() - 1]);
    out
}

// The points of a line at even steps of at most STEP, both ends included.
fn resample(p: &Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    let mut total = 0.0;
    for i in 1..p.len() {
        total += length(p[i - 1], p[i]);
    }
    let n = (total / STEP).ceil().max(1.0) as usize;
    let mut out: Vec<[f64; 2]> = Vec::new();
    out.push(p[0]);
    let mut i = 1;
    let mut before = 0.0;
    for k in 1..n {
        let at = total * (k as f64) / (n as f64);
        while i + 1 < p.len() && before + length(p[i - 1], p[i]) < at {
            before += length(p[i - 1], p[i]);
            i += 1;
        }
        let l = length(p[i - 1], p[i]);
        let t = if l > 0.0 { ((at - before) / l).max(0.0).min(1.0) } else { 0.0 };
        out.push([p[i - 1][0] + (p[i][0] - p[i - 1][0]) * t, p[i - 1][1] + (p[i][1] - p[i - 1][1]) * t]);
    }
    out.push(p[p.len() - 1]);
    out
}

// A sideways swing along the line, growing with the width and dying out at both ends.
fn swing(sh: u32, p: &Vec<[f64; 2]>, half: f64, scale: f64) -> Vec<[f64; 2]> {
    let mut along: Vec<f64> = Vec::new();
    along.push(0.0);
    for i in 1..p.len() {
        let l = along[i - 1] + length(p[i - 1], p[i]);
        along.push(l);
    }
    let total = along[p.len() - 1];
    let mut out = p.clone();
    for i in 1..(p.len().max(2) - 1) {
        let dx = p[i + 1][0] - p[i - 1][0];
        let dy = p[i + 1][1] - p[i - 1][1];
        let l = (dx * dx + dy * dy).sqrt();
        if l < 1.0 {
            continue;
        }
        let near = (along[i].min(total - along[i]) / FADE).max(0.0).min(1.0);
        let fade = near * near * (3.0 - 2.0 * near);
        let w = (2.0 * vnoise_t(sh, 0x7f41, p[i][0], p[i][1], 1300.0) - 1.0) + 0.5 * (2.0 * vnoise_t(sh, 0x7f42, p[i][0], p[i][1], 600.0) - 1.0);
        // and regular bends, their places shifted by noise: noise alone leaves long stretches straight
        let bends = sin64(along[i] * (TAU / 2100.0) + 3.0 * vnoise_t(sh, 0x7f43, p[i][0], p[i][1], 2600.0));
        let off = (w * (110.0 + 0.5 * half) + bends * (190.0 + 0.3 * half)) * fade * scale;
        out[i] = [p[i][0] - dy / l * off, p[i][1] + dx / l * off];
    }
    out
}

// An organic asymmetric wander for feeder tributaries: multi-scale noise without regular sine bends, fading cleanly at both ends.
fn trib_swing(sh: u32, p: &Vec<[f64; 2]>, half: f64, scale: f64) -> Vec<[f64; 2]> {
    let mut along: Vec<f64> = Vec::new();
    along.push(0.0);
    for i in 1..p.len() {
        let l = along[i - 1] + length(p[i - 1], p[i]);
        along.push(l);
    }
    let total = along[p.len() - 1];
    let mut out = p.clone();
    for i in 1..(p.len().max(2) - 1) {
        let dx = p[i + 1][0] - p[i - 1][0];
        let dy = p[i + 1][1] - p[i - 1][1];
        let l = (dx * dx + dy * dy).sqrt();
        if l < 1.0 {
            continue;
        }
        let near = (along[i].min(total - along[i]) / FADE).max(0.0).min(1.0);
        let fade = near * near * (3.0 - 2.0 * near);
        let w1 = 2.0 * vnoise_t(sh, 0x7f44, p[i][0], p[i][1], 1600.0) - 1.0;
        let w2 = 2.0 * vnoise_t(sh, 0x7f45, p[i][0], p[i][1], 750.0) - 1.0;
        let w3 = 2.0 * vnoise_t(sh, 0x7f46, p[i][0], p[i][1], 360.0) - 1.0;
        let bend = sin64(along[i] * (TAU / 1850.0) + 4.2 * vnoise_t(sh, 0x7f47, p[i][0], p[i][1], 2200.0));
        let off = (w1 * (150.0 + 0.6 * half) + w2 * (105.0 + 0.4 * half) + w3 * 48.0 + bend * (140.0 + 0.3 * half)) * fade * scale;
        out[i] = [p[i][0] - dy / l * off, p[i][1] + dx / l * off];
    }
    out
}

// The middle of a cell moved off the grid, a function of the cell alone.
fn jittered(sh: u32, g: &Grid, k: usize, scale: f64) -> [f64; 2] {
    let p = g.at(k);
    let a = mix(sh ^ 0x7f51, k as u32);
    let b = mix(sh ^ 0x7f52, k as u32);
    [p.0 + ((a as f64) / 4294967296.0 * 2.0 - 1.0) * JITTER * scale, p.1 + ((b as f64) / 4294967296.0 * 2.0 - 1.0) * JITTER * scale]
}

// The points of all courses and where each leads (downstream).
struct Tree {
    p: Vec<[f64; 2]>,
    down: Vec<u32>,
    rain: Vec<u32>,
    lake: Vec<u32>, // the lake the point is in, or NONE
    sea: Vec<bool>,
    blocked: Vec<bool>, // no course could be laid here
    trib: Vec<bool>,    // added in pass 2 (feeder tributary): must never alter main-stem levels
}

impl Tree {
    fn add(&mut self, p: [f64; 2], rain: u32, lake: u32, sea: bool, trib: bool) -> u32 {
        self.p.push(p);
        self.down.push(NONE);
        self.rain.push(rain);
        self.lake.push(lake);
        self.sea.push(sea);
        self.blocked.push(false);
        self.trib.push(trib);
        (self.p.len() - 1) as u32
    }
}

// Is the line free: out of the dry ground with its water, and across nothing laid before nor itself? `cells` indexes the laid points of
// the tree (each the start of a segment) by the grid's cells.
fn line_free(g: &Grid, t: &Tree, cells: &Vec<Vec<u32>>, dry: &Vec<Dry>, pts: &Vec<[f64; 2]>, halves: &Vec<f64>) -> bool {
    for i in 0..(pts.len() - 1) {
        let a = pts[i];
        let b = pts[i + 1];
        let h = halves[i].max(halves[i + 1]);
        let pieces = (length(a, b) / 100.0).ceil().max(1.0) as usize;
        for q in 0..(pieces + 1) {
            let f = (q as f64) / (pieces as f64);
            if !clear_of_dry(dry, [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f], h) {
                return false;
            }
        }
        for j in 0..i {
            if crosses(a, b, pts[j], pts[j + 1]) {
                return false;
            }
        }
        let c = g.cover((a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5, length(a, b) * 0.5 + CELL);
        for cy in c.1..(c.3 + 1) {
            for cx in c.0..(c.2 + 1) {
                let list = &cells[cy * g.n + cx];
                for q in 0..list.len() {
                    let v = list[q] as usize;
                    if crosses(a, b, t.p[v], t.p[t.down[v] as usize]) {
                        return false;
                    }
                }
            }
        }
    }
    true
}

// Does the line run straight for longer than STRAIGHT, no point of it 50 off the chord?
fn too_straight(p: &Vec<[f64; 2]>) -> bool {
    for i in 0..p.len() {
        let mut run = 0.0;
        for j in (i + 1)..p.len() {
            run += length(p[j - 1], p[j]);
            let l = length(p[i], p[j]).max(1.0);
            let mut straight = true;
            for k in (i + 1)..j {
                straight = straight && side(p[i], p[j], p[k]).abs() <= 50.0 * l;
            }
            if !straight {
                break;
            }
            if run > STRAIGHT {
                return true;
            }
        }
    }
    false
}

// The courses: the grid's ways from sources and junctions to junctions, lakes and the sea become smooth lines, the largest first. One that
// meets another or itself is tried again with less wander, or swung to the other side; one that still cannot be laid carries no river.
fn courses(seed: &Seed, b: &Basins, dry: &Vec<Dry>) -> Tree {
    let g = &b.g;
    let cells_n = g.n * g.n;
    let mut ups = vec![0u8; cells_n]; // river cells that drain into each
    for q in 0..g.order.len() {
        let k = g.order[q] as usize;
        if g.rain[k] >= SOURCE {
            let d = g.down[k] as usize;
            ups[d] = ups[d].saturating_add(1);
        }
    }
    let mut starts: Vec<u64> = Vec::new(); // (rain from the top, cell)
    for q in 0..g.order.len() {
        let k = g.order[q] as usize;
        // through a lake no course is laid: one begins at the last cell of it
        let within = g.flag[k] & LAKE != 0 && g.flag[g.down[k] as usize] & LAKE != 0;
        if g.rain[k] >= SOURCE && !within && (ups[k] != 1 || g.flag[k] & LAKE != 0) {
            starts.push((((0xffff_ffffu32 - g.rain[k]) as u64) << 32) | (k as u64));
        }
    }
    starts.sort();
    let mut t = Tree { p: Vec::new(), down: Vec::new(), rain: Vec::new(), lake: Vec::new(), sea: Vec::new(), blocked: Vec::new(), trib: Vec::new() };
    let mut node = vec![NONE; cells_n]; // the tree's point at a start, a junction or a lake cell
    let mut cell_node = vec![NONE; cells_n]; // maps any grid cell along a laid reach to its nearest tree vertex for pass 2 tributaries
    let mut cells: Vec<Vec<u32>> = Vec::new();
    for _k in 0..cells_n {
        cells.push(Vec::new());
    }
    for q in 0..starts.len() {
        let first = (starts[q] & 0xffff_ffff) as usize;
        // the way: the cells down to the next junction, lake or sea
        let mut way: Vec<usize> = Vec::new();
        way.push(first);
        let mut k = g.down[first] as usize;
        loop {
            way.push(k);
            if g.h[k] < 0.0 || g.flag[k] & LAKE != 0 || ups[k] != 1 {
                break;
            }
            k = g.down[k] as usize;
        }
        let last = way[way.len() - 1];
        let to_sea = g.h[last] < 0.0;
        let top = g.rain[first];
        let bottom = g.rain[way[way.len() - 2]];
        let half = half_of(bottom);
        let mut ends = [[0.0f64; 2]; 2];
        for e in 0..2 {
            let c = if e == 0 { first } else { last };
            ends[e] = if node[c] != NONE {
                t.p[node[c] as usize]
            } else if g.flag[c] & LAKE != 0 || g.h[c] < 0.0 {
                let p = g.at(c);
                [p.0, p.1]
            } else {
                push_out(dry, jittered(seed.sh, g, c, 1.0), half_of(g.rain[c]))
            };
        }
        let mut pts: Vec<[f64; 2]> = Vec::new();
        let mut free = false;
        let mut sea = false;
        for go in 0..7 {
            // all of the wander, less of it, the same to the other side, none: (of the way's points, of the swing)
            let tries = [[1.0, 1.0], [0.5, 0.5], [1.0, -1.0], [0.5, -0.5], [1.0, 0.3], [0.7, -0.3], [0.0, 0.0]];
            let (off_grid, sway) = (tries[go][0], tries[go][1]);
            let mut line: Vec<[f64; 2]> = Vec::new();
            line.push(ends[0]);
            for i in 1..(way.len() - 1) {
                line.push(jittered(seed.sh, g, way[i], off_grid));
            }
            line.push(ends[1]);
            for _r in 0..3 {
                line = cut_corners(&line);
            }
            let line = resample(&swing(seed.sh, &resample(&line), half, sway));
            pts = Vec::new();
            let mut halves: Vec<f64> = Vec::new();
            sea = false;
            for i in 0..line.len() {
                let f = (i as f64) / ((line.len() - 1) as f64);
                let mut p = line[i];
                let rain = top + (((bottom - top) as f64) * f) as u32;
                let mut h = half_of(rain);
                if i + 1 == line.len() && !to_sea {
                    h = half_of(g.rain[last]);
                }
                if i > 0 && i + 1 < line.len() {
                    p = push_out(dry, p, h);
                }
                pts.push(p);
                halves.push(h);
                // a mouth is where the line first reaches the sea
                if island::main_dist(seed.sh, seed.island, p[0], p[1]) <= 0.0 {
                    sea = true;
                    break;
                }
            }
            if pts.len() < 2 {
                break;
            }
            if go < 6 && too_straight(&pts) {
                continue;
            }
            if line_free(g, &t, &cells, dry, &pts, &halves) {
                free = true;
                break;
            }
        }
        if pts.len() < 2 {
            continue;
        }
        let n = pts.len();
        let mut at = NONE;
        let mut added: Vec<u32> = Vec::new();
        for i in 0..n {
            let f = (i as f64) / ((n - 1) as f64);
            let c = if i == 0 { first } else { last };
            let end = i == 0 || (i == n - 1 && !sea);
            let v = if end && node[c] != NONE {
                node[c]
            } else {
                let lake = if end && g.flag[c] & LAKE != 0 { b.lake[c] } else { b.lake_at(pts[i][0], pts[i][1]) };
                let rain = if i == n - 1 && !sea { g.rain[last] } else { top + (((bottom - top) as f64) * f) as u32 };
                let v = t.add(pts[i], rain, lake, sea && i == n - 1, false);
                if end {
                    node[c] = v;
                }
                v
            };
            added.push(v);
            if free {
                let cc = g.cover(pts[i][0], pts[i][1], 0.0);
                let ck = cc.1 * g.n + cc.0;
                if cell_node[ck] == NONE {
                    cell_node[ck] = v;
                }
            }
            if at != NONE {
                t.down[at as usize] = v;
                let a = t.p[at as usize];
                let c = g.cover((a[0] + pts[i][0]) * 0.5, (a[1] + pts[i][1]) * 0.5, 0.0);
                if free {
                    cells[c.1 * g.n + c.0].push(at);
                } else {
                    t.blocked[at as usize] = true;
                }
            }
            at = v;
        }
        if free {
            for wi in 0..way.len() {
                let c = way[wi];
                if cell_node[c] != NONE {
                    continue;
                }
                let cp = g.at(c);
                let mut best = added[0];
                let mut bd = 1.0e30f64;
                for vi in 0..added.len() {
                    let vp = t.p[added[vi] as usize];
                    let d = (vp[0] - cp.0) * (vp[0] - cp.0) + (vp[1] - cp.1) * (vp[1] - cp.1);
                    if d < bd {
                        bd = d;
                        best = added[vi];
                    }
                }
                cell_node[c] = best;
            }
        }
    }
    // Pass 2: dendritic feeder tributaries and smaller brooks joining main stems or each other.
    let mut trib_ups = vec![0u8; cells_n];
    for q in 0..g.order.len() {
        let k = g.order[q] as usize;
        if g.rain[k] >= TRIB_SOURCE && cell_node[k] == NONE {
            let d = g.down[k] as usize;
            trib_ups[d] = trib_ups[d].saturating_add(1);
        }
    }
    let mut trib_starts: Vec<u64> = Vec::new();
    for q in 0..g.order.len() {
        let k = g.order[q] as usize;
        let within = g.flag[k] & LAKE != 0 && g.flag[g.down[k] as usize] & LAKE != 0;
        if g.rain[k] >= TRIB_SOURCE && g.rain[k] < SOURCE && cell_node[k] == NONE && !within && (trib_ups[k] != 1 || g.flag[k] & LAKE != 0) {
            trib_starts.push((((0xffff_ffffu32 - g.rain[k]) as u64) << 32) | (k as u64));
        }
    }
    trib_starts.sort();
    for q in 0..trib_starts.len() {
        let first = (trib_starts[q] & 0xffff_ffff) as usize;
        if cell_node[first] != NONE {
            continue;
        }
        let mut way: Vec<usize> = Vec::new();
        way.push(first);
        let mut k = g.down[first] as usize;
        loop {
            way.push(k);
            if cell_node[k] != NONE || g.h[k] < 0.0 || g.flag[k] & LAKE != 0 || trib_ups[k] != 1 {
                break;
            }
            if way.len() > 256 {
                break;
            }
            k = g.down[k] as usize;
        }
        if way.len() < 3 {
            continue;
        }
        let last = way[way.len() - 1];
        let to_sea = g.h[last] < 0.0;
        let top = g.rain[first];
        let bottom = g.rain[way[way.len() - 2]];
        let half = half_of(bottom);
        let mut ends = [[0.0f64; 2]; 2];
        for e in 0..2 {
            let c = if e == 0 { first } else { last };
            ends[e] = if cell_node[c] != NONE {
                t.p[cell_node[c] as usize]
            } else if node[c] != NONE {
                t.p[node[c] as usize]
            } else if g.flag[c] & LAKE != 0 || g.h[c] < 0.0 {
                let p = g.at(c);
                [p.0, p.1]
            } else {
                push_out(dry, jittered(seed.sh, g, c, 1.0), half_of(g.rain[c]))
            };
        }
        let mut pts: Vec<[f64; 2]> = Vec::new();
        let mut free = false;
        let mut sea = false;
        for go in 0..7 {
            let tries = [[1.0, 1.0], [0.5, 0.5], [1.0, -1.0], [0.5, -0.5], [1.0, 0.3], [0.7, -0.3], [0.0, 0.0]];
            let (off_grid, sway) = (tries[go][0], tries[go][1]);
            let mut line: Vec<[f64; 2]> = Vec::new();
            line.push(ends[0]);
            for i in 1..(way.len() - 1) {
                line.push(jittered(seed.sh, g, way[i], off_grid));
            }
            line.push(ends[1]);
            for _r in 0..3 {
                line = cut_corners(&line);
            }
            let line = resample(&trib_swing(seed.sh, &resample(&line), half, sway));
            pts = Vec::new();
            let mut halves: Vec<f64> = Vec::new();
            sea = false;
            for i in 0..line.len() {
                let f = (i as f64) / ((line.len() - 1) as f64);
                let mut p = line[i];
                let rain = top + (((bottom - top) as f64) * f) as u32;
                let mut h = half_of(rain);
                if i + 1 == line.len() && !to_sea {
                    h = half_of(g.rain[last]);
                }
                if i > 0 && i + 1 < line.len() {
                    p = push_out(dry, p, h);
                }
                pts.push(p);
                halves.push(h);
                if island::main_dist(seed.sh, seed.island, p[0], p[1]) <= 0.0 {
                    sea = true;
                    break;
                }
            }
            if pts.len() < 2 {
                break;
            }
            if too_straight(&pts) {
                continue;
            }
            if line_free(g, &t, &cells, dry, &pts, &halves) {
                free = true;
                break;
            }
        }
        if !free || pts.len() < 2 {
            continue;
        }
        let end_node = if !sea {
            if cell_node[last] != NONE {
                cell_node[last]
            } else {
                node[last]
            }
        } else {
            NONE
        };
        let start_node = node[first];
        let n = pts.len();
        let mut at = NONE;
        let mut added: Vec<u32> = Vec::new();
        for i in 0..n {
            let f = (i as f64) / ((n - 1) as f64);
            let c = if i == 0 { first } else { last };
            let end = i == 0 || (i == n - 1 && !sea);
            let v = if i == 0 && start_node != NONE {
                start_node
            } else if i == n - 1 && !sea && end_node != NONE {
                end_node
            } else {
                let lake = if end && g.flag[c] & LAKE != 0 { b.lake[c] } else { b.lake_at(pts[i][0], pts[i][1]) };
                let rain = if i == n - 1 && !sea { g.rain[last] } else { top + (((bottom - top) as f64) * f) as u32 };
                let v = t.add(pts[i], rain, lake, sea && i == n - 1, true);
                if end {
                    node[c] = v;
                }
                v
            };
            added.push(v);
            if at != NONE && at != v {
                t.down[at as usize] = v;
                let a = t.p[at as usize];
                let c = g.cover((a[0] + pts[i][0]) * 0.5, (a[1] + pts[i][1]) * 0.5, 0.0);
                cells[c.1 * g.n + c.0].push(at);
            }
            at = v;
        }
        for i in 0..n {
            let cc = g.cover(pts[i][0], pts[i][1], 0.0);
            let ck = cc.1 * g.n + cc.0;
            if cell_node[ck] == NONE {
                cell_node[ck] = added[i];
            }
        }
        for wi in 0..way.len() {
            let c = way[wi];
            if cell_node[c] != NONE {
                continue;
            }
            let cp = g.at(c);
            let mut best = added[0];
            let mut bd = 1.0e30f64;
            for vi in 0..added.len() {
                let vp = t.p[added[vi] as usize];
                let d = (vp[0] - cp.0) * (vp[0] - cp.0) + (vp[1] - cp.1) * (vp[1] - cp.1);
                if d < bd {
                    bd = d;
                    best = added[vi];
                }
            }
            cell_node[c] = best;
        }
    }
    t
}

// ---------------------------------------------------------------- levels and widths

// One piece of a course: from a to b downstream, with the half width and the water's level at both ends.
#[derive(Clone, Copy)]
pub struct Seg {
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub ha: f64,
    pub hb: f64,
    pub la: f64,
    pub lb: f64,
    pub lip: f64, // where between a and b the water falls (0 to 1; 0: nowhere) ...
    pub lc: f64,  // ... from this level
    pub ld: f64,  // ... to this one
    pub down: u32,  // the segment that goes on from b; NONE at the sea or a lake
    pub lake: bool, // the whole piece lies in a lake
}

impl Seg {
    // The water's level `t` of the way from a to b.
    pub fn level(&self, t: f64) -> f64 {
        if self.lip <= 0.0 {
            self.la + (self.lb - self.la) * t
        } else if t < self.lip {
            self.la + (self.lc - self.la) * (t / self.lip)
        } else {
            self.ld + (self.lb - self.ld) * ((t - self.lip) / (1.0 - self.lip))
        }
    }

    pub fn long(&self) -> f64 {
        length(self.a, self.b).max(1.0)
    }

    // The middle of the fall's lip, and the unit vector downstream.
    pub fn brink(&self) -> ([f64; 2], [f64; 2]) {
        let l = self.long();
        ([self.a[0] + (self.b[0] - self.a[0]) * self.lip, self.a[1] + (self.b[1] - self.a[1]) * self.lip], [(self.b[0] - self.a[0]) / l, (self.b[1] - self.a[1]) / l])
    }

    // Half the width of the bed at the fall.
    pub fn brink_half(&self) -> f64 {
        (self.ha + (self.hb - self.ha) * self.lip).max(NARROWEST)
    }
}

// What `at` finds.
#[derive(Clone, Copy)]
pub struct Hit {
    pub dist: f64, // to the centreline
    pub half: f64,
    pub level: f64,
    pub seg: u32,
}

// The points from the sources downward: every point after all that lead to it.
fn downward(down: &Vec<u32>) -> Vec<u32> {
    let n = down.len();
    let mut waits = vec![0u32; n];
    for v in 0..n {
        if down[v] != NONE {
            waits[down[v] as usize] += 1;
        }
    }
    let mut order: Vec<u32> = Vec::new();
    for v in 0..n {
        if waits[v] == 0 {
            order.push(v as u32);
        }
    }
    let mut i = 0;
    while i < order.len() {
        let d = down[order[i] as usize];
        if d != NONE {
            waits[d as usize] -= 1;
            if waits[d as usize] == 0 {
                order.push(d);
            }
        }
        i += 1;
    }
    order
}

// The segments of the tree. A lake keeps its level. A river's never rises downstream and is never lower than the next lake's (or the sea's);
// between those it stands at least CUT under the land at the middle and no higher than the land across the whole width, and no more than DEEPEST
// under the middle. Where the next lake holds it above the land beside it, that is raised, by LEVEE at most (`terrain`). Where none of that can
// be, there is no river up to the next lake.
fn segments(seed: &Seed, t: &Tree, b: &Basins) -> Vec<Seg> {
    let n = t.p.len();
    // the lowest land under each point's water, taken across the line at it and halfway to its neighbours
    let mut low = vec![1.0e9f64; n];
    let mut top = vec![0.0f64; n]; // the land at the point itself
    for v in 0..n {
        let p = t.p[v];
        top[v] = land(seed, p[0], p[1]);
        low[v] = low[v].min(top[v]);
    }
    for v in 0..n {
        if t.down[v] == NONE {
            continue;
        }
        let d = t.down[v] as usize;
        let a = t.p[v];
        let c = t.p[d];
        let l = length(a, c).max(1.0);
        let (nx, ny) = (-(c[1] - a[1]) / l, (c[0] - a[0]) / l);
        let h = half_of(t.rain[d]);
        for s in 0..3 {
            let f = (s as f64) * 0.5;
            let (mx, my) = (a[0] + (c[0] - a[0]) * f, a[1] + (c[1] - a[1]) * f);
            let mut m = 1.0e9f64;
            for o in 0..9 {
                let off = ((o as f64) - 4.0) * 0.25 * h;
                m = m.min(land(seed, mx + nx * off, my + ny * off));
            }
            if s < 2 {
                low[v] = low[v].min(m);
            }
            if s > 0 {
                low[d] = low[d].min(m);
            }
        }
    }
    let order = downward(&t.down);
    let mut blocked = t.blocked.clone();
    // the level of the next lake or the sea below each point: no water above it stands lower
    let mut least = vec![WATER; n];
    let mut own = vec![0.0f64; n];
    for q in 0..n {
        let v = order[n - 1 - q] as usize;
        let below = if t.down[v] != NONE { least[t.down[v] as usize] } else { WATER };
        if t.lake[v] != NONE {
            own[v] = b.pools[t.lake[v] as usize].level;
            if own[v] < below {
                blocked[v] = true; // it cannot run up to the next one
            }
            least[v] = own[v];
            continue;
        }
        least[v] = below;
        own[v] = if t.sea[v] { WATER } else { (low[v] - CUT).max(below) };
        if !t.sea[v] && (top[v] - own[v] > DEEPEST || own[v] - low[v] > LEVEE) {
            blocked[v] = true;
        }
    }
    let mut lev = own.clone();
    let mut stop = vec![false; n];
    for q in 0..n {
        let v = order[q] as usize;
        let still = t.lake[v] != NONE || t.sea[v];
        if still {
            lev[v] = own[v];
        } else if top[v] - lev[v] > DEEPEST {
            stop[v] = true; // what comes from above runs too low for this land
            lev[v] = own[v];
        }
        if t.down[v] != NONE && !blocked[v] {
            let d = t.down[v] as usize;
            if t.trib[v] && !t.trib[d] {
                if lev[v] < lev[d] {
                    blocked[v] = true;
                }
            } else {
                lev[d] = lev[d].min(lev[v]).max(least[d]);
            }
        }
    }
    let mut kept = vec![false; n];
    let mut link = vec![false; n];
    for q in 0..n {
        let v = order[n - 1 - q] as usize;
        if t.sea[v] {
            kept[v] = true;
            continue;
        }
        let d = t.down[v];
        if d != NONE && !blocked[v] && kept[d as usize] && !stop[d as usize] {
            let d = d as usize;
            if t.lake[v] == NONE {
                let mut l = lev[v].min(lev[d] + STEEPEST * length(t.p[v], t.p[d]));
                if top[v] - l > DEEPEST {
                    l = lev[v].min(top[v] - DEEPEST);
                }
                lev[v] = l.max(lev[d]);
            }
            kept[v] = true;
            link[v] = true;
        } else if t.lake[v] != NONE {
            kept[v] = true; // the river ends here, in the lake
        }
    }
    if seed.flow {
        steps(seed, t, &order, &link, &top, &mut lev);
    }
    // the widths: the rain's, but growing from a source
    let mut run = vec![0.0f64; n];
    let mut half = vec![0.0f64; n];
    for q in 0..n {
        let v = order[q] as usize;
        half[v] = half[v].max(half_of(t.rain[v]).min(SOURCE_HALF + TAPER * run[v]));
        if link[v] {
            let d = t.down[v] as usize;
            run[d] = run[d].max(run[v] + length(t.p[v], t.p[d]));
            half[d] = half[d].max(half[v]);
        }
    }
    let mut from = vec![NONE; n]; // the segment that starts at each point
    let mut segs: Vec<Seg> = Vec::new();
    for v in 0..n {
        if link[v] {
            let d = t.down[v] as usize;
            from[v] = segs.len() as u32;
            segs.push(Seg { a: t.p[v], b: t.p[d], ha: half[v], hb: half[d], la: lev[v], lb: lev[d], lip: 0.0, lc: 0.0, ld: 0.0, down: d as u32, lake: t.lake[v] != NONE && t.lake[v] == t.lake[d] });
        }
    }
    for i in 0..segs.len() {
        segs[i].down = from[segs[i].down as usize];
    }
    if seed.flow {
        brinks(seed, b, &mut segs);
    }
    segs
}

// ---------------------------------------------------------------- falls (Seed::flow)

const LOOK_AHEAD: usize = 8; // a fall gathers what the water comes down over so many pieces at most,
const FALL_SLOPE: f64 = 0.04; // where that is so steep on average
const FALL_LEAST: f64 = 70.0; // 2 m: a fall is at least so high (it rolls for up to FALL_MORE more),
const FALL_MORE: f64 = 130.0;
const FALL_SHARE: f64 = 0.9; // has so much of what its piece comes down (the rest is the slope of the water above and below it),
pub const FALL_MOST: f64 = 290.0; // and is never higher than 8.7 m: what is left is a chute above it
const FALL_CHANCE: f64 = 0.7; // elsewhere the slope stays as it is: rapids

// Gathers the water's way down a slope into steps: at some points the level falls at once to what it would be some pieces on, and is flat until
// there. No level rises by it, so no water stands higher over the land than before, and none is cut deeper than DEEPEST.
fn steps(seed: &Seed, t: &Tree, order: &Vec<u32>, link: &Vec<bool>, top: &Vec<f64>, lev: &mut Vec<f64>) {
    let mut flat = vec![false; order.len()]; // in the pool below a fall
    for q in 0..order.len() {
        let v = order[q] as usize;
        if !link[v] || flat[v] || t.lake[v] != NONE {
            continue;
        }
        let want = FALL_LEAST + FALL_MORE * (mix(seed.sh ^ 0x7f61, v as u32) as f64) / 4294967296.0;
        if (mix(seed.sh ^ 0x7f62, v as u32) as f64) / 4294967296.0 >= FALL_CHANCE {
            continue;
        }
        let mut way: Vec<usize> = Vec::new();
        let mut run = 0.0;
        let mut at = v;
        for _k in 0..LOOK_AHEAD {
            let d = t.down[at] as usize;
            run += length(t.p[at], t.p[d]);
            let fall = lev[v] - lev[d];
            if fall * FALL_SHARE >= want {
                let mut holds = fall / run >= FALL_SLOPE;
                for i in 0..way.len() {
                    holds = holds && top[way[i]] - lev[d] <= DEEPEST;
                }
                if holds {
                    for i in 0..way.len() {
                        lev[way[i]] = lev[d];
                        flat[way[i]] = true;
                    }
                }
                break;
            }
            if !link[d] || t.lake[d] != NONE || t.sea[d] || (t.trib[v] && !t.trib[d]) {
                break;
            }
            way.push(d);
            at = d;
        }
    }
}

// Where the pieces that come down far enough have their falls: across the river, in a stretch straight enough that the line from bank to bank is
// nearest to this piece, off the lakes, and where the banks can hold the water above it. A piece without such a place stays a slope.
fn brinks(seed: &Seed, b: &Basins, segs: &mut Vec<Seg>) {
    for k in 0..segs.len() {
        let g = segs[k];
        let down = g.la - g.lb;
        let l = g.long();
        if g.lake || down * FALL_SHARE < FALL_LEAST || l < 150.0 {
            continue;
        }
        let high = (down * FALL_SHARE).min(FALL_MOST);
        let rest = down - high;
        for go in 0..4 {
            let mut s = g;
            s.lip = [0.4, 0.5, 0.3, 0.6][go];
            s.ld = g.lb + 0.3 * rest;
            s.lc = s.ld + high;
            let (p, dir) = s.brink();
            let half = s.brink_half();
            let mut good = true;
            for e in 0..5 {
                let off = ((e as f64) - 2.0) * 0.5 * (half + 40.0);
                let (x, y) = (p[0] - dir[1] * off, p[1] + dir[0] * off);
                let far = ((e as f64) - 2.0) * 0.5 * (half + RAISED + 50.0); // (where the bank is raised, and in a lake it is not)
                let (fx, fy) = (p[0] - dir[1] * far, p[1] + dir[0] * far);
                good = good && b.lake_at(fx, fy) == NONE && island::main_dist(seed.sh, seed.island, fx, fy) > 300.0;
                good = good && s.lc <= land(seed, x, y) + LEVEE;
                for j in 0..segs.len() {
                    let o = &segs[j];
                    if !good || j == k || (o.a[0] - x).abs() > 1400.0 || (o.a[1] - y).abs() > 1400.0 {
                        continue;
                    }
                    let (d2, f) = to_segment(x, y, o.a, o.b);
                    good = d2.sqrt() - (o.ha + (o.hb - o.ha) * f).max(NARROWEST) > off.abs() - half;
                }
            }
            if good {
                segs[k] = s;
                break;
            }
        }
    }
}

// How the water runs at a place: which way and how fast (units a second), and how white it is (0 to 1).
#[derive(Clone, Copy)]
pub struct Flow {
    pub x: f64,
    pub y: f64,
    pub white: f64,
}

pub const FASTEST: f64 = 130.0; // 3.9 m/s
const SLOWEST: f64 = 22.0; // what a level reach of a stream does; a wide river twice that

// The flow at (x, y), a function of the place alone: `near` has every piece within VALLEY, in the network's order. Slower at the banks, none in a lake.
pub fn flow(near: &Vec<Seg>, x: f64, y: f64) -> Flow {
    let mut sum = [0.0f64; 5];
    let mut sum_mag = 0.0f64;
    let mut foam = 0.0f64;
    for k in 0..near.len() {
        let g = &near[k];
        let (d2, t) = to_segment(x, y, g.a, g.b);
        let half = (g.ha + (g.hb - g.ha) * t).max(NARROWEST);
        let q2 = d2 / (half * half);
        if g.lip > 0.0 {
            let (p, dir) = g.brink();
            let along = (x - p[0]) * dir[0] + (y - p[1]) * dir[1];
            let aside = ((y - p[1]) * dir[0] - (x - p[0]) * dir[1]).abs() / (g.brink_half() + 40.0);
            if aside < 1.0 && along < 700.0 && along > -90.0 {
                let high = ((g.lc - g.ld) / 120.0).min(1.0);
                let far = if along < 0.0 { 0.12 * (1.0 + along / 90.0) } else { (1.0 - along / 700.0) * (1.0 - along / 700.0) };
                foam = foam.max(high * far * smooth(((1.0 - aside) * 4.0).min(1.0)));
            }
        }
        if q2 >= 1.44 {
            continue;
        }
        let l = g.long();
        let slope = if g.lip > 0.0 { 0.03 } else { (g.la - g.lb) / l };
        // the nearer pieces count for more, and so the way bends evenly from one to the next
        let fade = 1.0 - q2 / 1.44;
        let w = fade * fade / ((0.05 + q2) * (0.05 + q2));
        let fast = (SLOWEST * (1.0 + (half / 300.0).min(1.0)) + 330.0 * slope.max(0.0).sqrt()).min(FASTEST) * (1.0 - 0.6 * q2.min(1.0)) * fade.min(0.3) / 0.3;
        sum[0] += w * fast * (g.b[0] - g.a[0]) / l;
        sum[1] += w * fast * (g.b[1] - g.a[1]) / l;
        sum_mag += w * fast;
        let soft = fade * fade / (0.35 + q2);
        sum[2] += soft * smooth(((slope - 0.035) / 0.13).max(0.0).min(1.0));
        sum[3] += w;
        sum[4] += soft;
    }
    if sum[3] <= 0.0 {
        return Flow { x: 0.0, y: 0.0, white: 0.0 };
    }
    let vec_len = (sum[0] * sum[0] + sum[1] * sum[1]).sqrt();
    let shear = if sum_mag > 1.0e-6 { (1.0 - vec_len / sum_mag).max(0.0) } else { 0.0 };
    foam = foam.max((0.35 * shear).min(0.45) * smooth((sum[3] / 10.0).min(1.0)));
    Flow { x: sum[0] / sum[3], y: sum[1] / sum[3], white: (sum[2] / sum[4]).max(foam).min(1.0) }
}

// ---------------------------------------------------------------- the ground at a river

const UNDERCUT: f64 = 110.0; // the bed steps down so far above the lip of a fall: past the next node, so that no ground stands in front of its ledge (falls.rs)
const PLUNGE: f64 = 65.0; // how much deeper the pool under a high fall is,
const PLUNGE_LONG: f64 = 240.0; // and how far down the river

pub const NARROWEST: f64 = 75.0; // the half width of the bed on the ground's nodes, 100 apart: less would leave gaps in a slanting one
const BANK_TOP: f64 = 15.0; // the bank over the water
const SHELF: f64 = 60.0; // and how far it is level
const VALLEY_SIDE: f64 = 0.5; // the slope from there up to the land
const RAISED: f64 = 150.0; // so far from the water's edge the land is never lower than the bank: past the next node, a slanting step too

// What the rivers `near` make of the ground at a node: the land `h` with their beds, banks and valleys, the level of the water over or beside the
// node (-1e9: none near) and how far the node is from the water's edge, 0 or less in a bed (1e9: no river near). `lake`: the node is under a lake's water, where a river raises no bank.
pub fn shape(near: &Vec<Seg>, x: f64, y: f64, h: f64, lake: bool, flow: bool) -> (f64, f64, f64) {
    let mut cap = 1.0e9f64;
    let mut floor = -1.0e9f64;
    let mut bed = 1.0e9f64;
    let mut level = -1.0e9f64;
    let mut edge = 1.0e9f64;
    let bank_var = if flow {
        (vnoise_t(0x4b71, 0x19, x, y, 650.0) - 0.5) * 4.0 + (vnoise_t(0x4b72, 0x23, x, y, 240.0) - 0.5) * 2.0
    } else {
        0.0
    };
    let thalweg_n = if flow {
        vnoise_t(0x4b71, 0x19, x, y, 650.0) - 0.5
    } else {
        0.0
    };
    for k in 0..near.len() {
        let g = &near[k];
        let (d2, t) = to_segment(x, y, g.a, g.b);
        let raw_half = g.ha + (g.hb - g.ha) * t;
        let half = raw_half.max(NARROWEST);
        let e = d2.sqrt() - half;
        if e > VALLEY {
            continue;
        }
        let narrow_t = ((raw_half - 38.0) / 32.0).max(0.0).min(1.0);
        let wide_t = ((raw_half - 220.0) / 180.0).max(0.0).min(1.0);
        let l = g.level(t);
        if e <= 0.0 {
            let edge_cut = 5.0 + 7.0 * narrow_t;
            let mid_extra = 14.0 + 19.0 * narrow_t + 11.0 * wide_t;
            let mut eff = -e / (0.8 * half);
            if flow && g.lip <= 0.0 {
                let gl = g.long();
                let (nx, ny) = (-(g.b[1] - g.a[1]) / gl, (g.b[0] - g.a[0]) / gl);
                let mx = g.a[0] + (g.b[0] - g.a[0]) * t;
                let my = g.a[1] + (g.b[1] - g.a[1]) * t;
                let lat = ((x - mx) * nx + (y - my) * ny) / half;
                // Gentle thalweg meander: deeper on the outer cut bank, shallower gravel bar opposite.
                let shift = thalweg_n * 0.45 * narrow_t;
                let edge_fade = ((-e / half) * 3.0).max(0.0).min(1.0);
                let shifted = (1.0 - (lat - shift).abs()).max(0.0) / 0.8;
                eff = eff + (shifted - eff) * 0.55 * edge_fade;
            }
            let deep = smooth(eff.max(0.0).min(1.0));
            let mut low = l - edge_cut - mid_extra * deep;
            if g.lip > 0.0 {
                let past = (t - g.lip) * g.long(); // the lip
                if past > -UNDERCUT && past < PLUNGE_LONG {
                    let pool = PLUNGE * ((g.lc - g.ld) / 120.0).min(1.0) * smooth(1.0 - past.max(0.0) / PLUNGE_LONG);
                    low = g.level(t.max(g.lip)) - 12.0 - (33.0 + pool) * deep;
                }
            }
            bed = bed.min(low);
        } else {
            let bank_top = (BANK_TOP - 3.0 * (1.0 - narrow_t) + bank_var).max(8.0).min(17.0);
            let shelf = SHELF * (0.55 + 0.45 * narrow_t);
            let mut side = l;
            if g.lip > 0.0 {
                // away from the water the step evens out, or it would run up the whole side of the valley
                side = l + (g.la + (g.lb - g.la) * t - l) * smooth(((e - shelf) / 300.0).max(0.0).min(1.0));
            }
            cap = cap.min(side + bank_top + (e - shelf).max(0.0) * VALLEY_SIDE);
            if e <= RAISED && !flow {
                floor = floor.max(l + BANK_TOP - 3.0);
            }
        }
        if e < edge {
            edge = e;
            if e <= RAISED {
                level = l;
            }
        }
    }
    if edge <= 0.0 {
        return (h.min(bed), level, edge);
    }
    if flow && edge <= RAISED {
        // The bank is no lower than any water beside it. A piece's say in that dwindles with how much farther than the nearest one it is: were it
        // heard in full up to a distance and then not at all, the bank of a river that comes down would drop there in a crease.
        for k in 0..near.len() {
            let g = &near[k];
            let (d2, t) = to_segment(x, y, g.a, g.b);
            let e = d2.sqrt() - (g.ha + (g.hb - g.ha) * t).max(NARROWEST);
            if e <= RAISED + 150.0 {
                floor = floor.max(g.level(t) + BANK_TOP - 3.0 - (e - edge));
            }
        }
    }
    let mut g = h.min(cap);
    if !lake {
        g = g.max(floor);
    }
    (g, level, edge)
}

// ---------------------------------------------------------------- the network

#[derive(Clone)]
pub struct IsleRivers {
    // what it was made from
    pub sh: u32,
    pub island: u32,
    pub organic: bool,
    pub air: bool,
    pub grown: bool, // Seed::grown: how large its towns are
    pub larges: u8,  // Seed::larges: how many of them are larger still
    pub flow: bool,  // Seed::flow
    pub segs: Vec<Seg>,
    pub lakes: Vec<Basin>,
    pub pools: Vec<Pool>, // the same lakes on the ground's nodes
    pub fields: Vec<Airfield>, // the airfields it was laid round (Cache::ready_isle)
    pub sites: Vec<(i32, i32, outposts::Site)>, // and the sites, with their tiles
    pub dry: Vec<Dry>,
    q: i32,           // the index covers the chunks -q .. q - 1 each way
    start: Vec<u32>,  // where each chunk's list begins in `items`
    items: Vec<u32>,  // the segments whose water or valley can touch the chunk
}

// The squared distance from a point to a segment, and how far along it the nearest point lies (0 to 1).
fn to_segment(x: f64, y: f64, a: [f64; 2], b: [f64; 2]) -> (f64, f64) {
    let vx = b[0] - a[0];
    let vy = b[1] - a[1];
    let l2 = vx * vx + vy * vy;
    let mut t = 0.0;
    if l2 != 0.0 {
        t = (((x - a[0]) * vx + (y - a[1]) * vy) / l2).max(0.0).min(1.0);
    }
    let ex = x - (a[0] + t * vx);
    let ey = y - (a[1] + t * vy);
    (ex * ex + ey * ey, t)
}

impl IsleRivers {
    // The network of an island (seed.island and seed.relief on), with organic towns and airfields or without. The sites count whether the
    // seed has its public buildings on or not, so that the rivers are the same in every mode of the game.
    pub fn build(seed: &Seed, organic: bool, air: bool) -> IsleRivers {
        let mut s = *seed;
        s.civic = true;
        s.roads = false; // they come after it
        let mut cache = Cache::new(); // its own: nothing of the world's caches changes
        cache.towns.organic = organic;
        cache.air.on = air;
        let mut sites = Vec::new();
        let dry = dry_ground(&s, &mut cache, &mut sites);
        let b = Basins::on(&s, &mut cache, &dry);
        let tree = courses(&s, &b, &dry);
        let segs = segments(&s, &tree, &b);
        let mut net = IsleRivers { sh: s.sh, island: s.island, organic: organic, air: air, grown: s.grown, larges: s.larges, flow: s.flow, segs: segs, lakes: b.list, pools: b.pools, fields: cache.air.fixed.clone(), sites: sites, dry: dry, q: (s.island as f64 / CELL).ceil() as i32 + 4, start: Vec::new(), items: Vec::new() };
        net.index();
        net
    }

    // The land's height the levels were taken from (the sea: -1).
    pub fn land(&self, seed: &Seed, x: f64, y: f64) -> f64 {
        land(seed, x, y)
    }

    // The lake at the node nearest to (x, y), or NONE.
    pub fn lake_at(&self, x: f64, y: f64) -> u32 {
        let i = (x / 100.0 + 0.5).floor() as i32;
        let j = (y / 100.0 + 0.5).floor() as i32;
        for q in 0..self.pools.len() {
            if self.pools[q].has(i, j) {
                return q as u32;
            }
        }
        NONE
    }

    // The chunks (i0, j0, i1, j1, the last two included) that a segment's water or valley can touch.
    fn chunks_of(&self, s: &Seg) -> (i32, i32, i32, i32) {
        let w = s.ha.max(s.hb).max(NARROWEST) + VALLEY;
        let lo = -self.q;
        let hi = self.q - 1;
        let i0 = (((s.a[0].min(s.b[0]) - w) / CELL).floor() as i32).max(lo).min(hi);
        let j0 = (((s.a[1].min(s.b[1]) - w) / CELL).floor() as i32).max(lo).min(hi);
        let i1 = (((s.a[0].max(s.b[0]) + w) / CELL).floor() as i32).max(lo).min(hi);
        let j1 = (((s.a[1].max(s.b[1]) + w) / CELL).floor() as i32).max(lo).min(hi);
        (i0, j0, i1, j1)
    }

    fn slot(&self, cx: i32, cy: i32) -> usize {
        ((cy + self.q) * 2 * self.q + cx + self.q) as usize
    }

    fn index(&mut self) {
        let cells = (4 * self.q * self.q) as usize;
        let mut count = vec![0u32; cells + 1];
        for k in 0..self.segs.len() {
            let c = self.chunks_of(&self.segs[k]);
            for j in c.1..(c.3 + 1) {
                for i in c.0..(c.2 + 1) {
                    let s = self.slot(i, j);
                    count[s + 1] += 1;
                }
            }
        }
        for i in 1..(cells + 1) {
            count[i] += count[i - 1];
        }
        let mut next = count.clone();
        let mut items = vec![0u32; count[cells] as usize];
        for k in 0..self.segs.len() {
            let c = self.chunks_of(&self.segs[k]);
            for j in c.1..(c.3 + 1) {
                for i in c.0..(c.2 + 1) {
                    let s = self.slot(i, j);
                    items[next[s] as usize] = k as u32;
                    next[s] += 1;
                }
            }
        }
        self.start = count;
        self.items = items;
    }

    // How far (x, y) is from the water of the nearest river (at most VALLEY).
    pub fn edge(&self, x: f64, y: f64) -> f64 {
        match self.at(x, y) {
            Some(h) => h.dist - h.half,
            None => VALLEY,
        }
    }

    // Puts into `out`, in ascending order, every segment whose water comes within `reach` of the chunk (cx, cy).
    pub fn near(&self, cx: i32, cy: i32, reach: f64, out: &mut Vec<u32>) {
        out.clear();
        let more = ((reach - VALLEY).max(0.0) / CELL).ceil() as i32;
        let (x0, y0) = ((cx as f64) * CELL, (cy as f64) * CELL);
        let (x1, y1) = (x0 + CELL, y0 + CELL);
        for j in (cy - more).max(-self.q)..(cy + more + 1).min(self.q) {
            for i in (cx - more).max(-self.q)..(cx + more + 1).min(self.q) {
                let s = self.slot(i, j);
                for k in self.start[s]..self.start[s + 1] {
                    let g = &self.segs[self.items[k as usize] as usize];
                    let w = g.ha.max(g.hb).max(NARROWEST) + reach;
                    // the square grown by w: a little more than is within w of the square at its corners
                    if g.a[0].max(g.b[0]) >= x0 - w && g.a[0].min(g.b[0]) <= x1 + w && g.a[1].max(g.b[1]) >= y0 - w && g.a[1].min(g.b[1]) <= y1 + w {
                        out.push(self.items[k as usize]);
                    }
                }
            }
        }
        if more > 0 {
            out.sort();
            out.dedup();
        }
    }

    // Zero-allocation river flow query using the single spatial index cell covering (x, y).
    pub fn flow_at(&self, x: f64, y: f64) -> Flow {
        let cx = (x / CELL).floor() as i32;
        let cy = (y / CELL).floor() as i32;
        if cx < -self.q || cy < -self.q || cx >= self.q || cy >= self.q {
            return Flow { x: 0.0, y: 0.0, white: 0.0 };
        }
        let s = self.slot(cx, cy);
        let mut sum = [0.0f64; 5];
        let mut sum_mag = 0.0f64;
        let mut foam = 0.0f64;
        for k in self.start[s]..self.start[s + 1] {
            let g = &self.segs[self.items[k as usize] as usize];
            if g.lake {
                continue;
            }
            let (d2, t) = to_segment(x, y, g.a, g.b);
            let half = (g.ha + (g.hb - g.ha) * t).max(NARROWEST);
            let q2 = d2 / (half * half);
            if g.lip > 0.0 {
                let (p, dir) = g.brink();
                let along = (x - p[0]) * dir[0] + (y - p[1]) * dir[1];
                let aside = ((y - p[1]) * dir[0] - (x - p[0]) * dir[1]).abs() / (g.brink_half() + 40.0);
                if aside < 1.0 && along < 700.0 && along > -90.0 {
                    let high = ((g.lc - g.ld) / 120.0).min(1.0);
                    let far = if along < 0.0 { 0.12 * (1.0 + along / 90.0) } else { (1.0 - along / 700.0) * (1.0 - along / 700.0) };
                    foam = foam.max(high * far * smooth(((1.0 - aside) * 4.0).min(1.0)));
                }
            }
            if q2 >= 1.44 {
                continue;
            }
            let l = g.long();
            let slope = if g.lip > 0.0 { 0.03 } else { (g.la - g.lb) / l };
            let fade = 1.0 - q2 / 1.44;
            let w = fade * fade / ((0.05 + q2) * (0.05 + q2));
            let fast = (SLOWEST * (1.0 + (half / 300.0).min(1.0)) + 330.0 * slope.max(0.0).sqrt()).min(FASTEST) * (1.0 - 0.6 * q2.min(1.0)) * fade.min(0.3) / 0.3;
            sum[0] += w * fast * (g.b[0] - g.a[0]) / l;
            sum[1] += w * fast * (g.b[1] - g.a[1]) / l;
            sum_mag += w * fast;
            let soft = fade * fade / (0.35 + q2);
            sum[2] += soft * smooth(((slope - 0.035) / 0.13).max(0.0).min(1.0));
            sum[3] += w;
            sum[4] += soft;
        }
        if sum[3] <= 0.0 {
            return Flow { x: 0.0, y: 0.0, white: 0.0 };
        }
        let vec_len = (sum[0] * sum[0] + sum[1] * sum[1]).sqrt();
        let shear = if sum_mag > 1.0e-6 { (1.0 - vec_len / sum_mag).max(0.0) } else { 0.0 };
        foam = foam.max((0.35 * shear).min(0.45) * smooth((sum[3] / 10.0).min(1.0)));
        Flow { x: sum[0] / sum[3], y: sum[1] / sum[3], white: (sum[2] / sum[4]).max(foam).min(1.0) }
    }

    // The river at a point: of those within VALLEY of it, the one whose water's edge is nearest.
    pub fn at(&self, x: f64, y: f64) -> Option<Hit> {
        let cx = (x / CELL).floor() as i32;
        let cy = (y / CELL).floor() as i32;
        if cx < -self.q || cy < -self.q || cx >= self.q || cy >= self.q {
            return None;
        }
        let s = self.slot(cx, cy);
        let mut best = VALLEY;
        let mut hit: Option<Hit> = None;
        for k in self.start[s]..self.start[s + 1] {
            let n = self.items[k as usize];
            let g = &self.segs[n as usize];
            let (d2, t) = to_segment(x, y, g.a, g.b);
            let half = g.ha + (g.hb - g.ha) * t;
            let dist = d2.sqrt();
            if dist - half <= best {
                best = dist - half;
                hit = Some(Hit { dist: dist, half: half, level: g.level(t), seg: n });
            }
        }
        hit
    }
}
