// worldgen::isleroads - the roads of an island: one network for all of it, made once while the world loads, like its rivers (islerivers.rs).
//
// The lattice of roads.rs asks each window for its own roads, so a connector that meets a mountain or the sea is dropped whole and nobody
// can say what that cuts off. An island is small enough to be looked at as one thing. Everything else has its place already when this runs:
// towns, airfields, sites, lakes, rivers. The roads come last and go round it all, so nothing ever moves because of a road.
//
// Which towns are joined, the wandering cost of the land and the search are adapted from ZombieGame (public/road-routes.js,
// public/organic-highways.js at 7c9cf876; the owner's own code, MIT), modified: there each road is found on its own. Here a road that is
// there already is cheap to follow and the land beside one is dear, so later roads run along earlier ones and leave them at a junction.
//
// Steps: the cells of a grid (CELL) that a road may use and what they cost; the roads between towns, the greatest first; what is still cut
// off is joined by the cheapest way there is; tracks where the way by road is a long way round; a road to every airfield and site; what each
// road is, by who needs it (grade); then the cells' graph is drawn taut (relax), which makes the curves, and cut into pieces.
//
// What comes out is what an organic town's plan is made of (organic.rs): pieces, joints and lots, so everything that knows how to draw, walk
// or drive on a street of such a town knows these roads. `OPiece::road` says what a road is made of.
//
// A pure function of the seed: ties go to the lower cell, and only sqrt, floor and the noise of noise.rs are used.

use crate::airfield::Airfield;
use crate::basins::land;
use crate::hash::Seed;
use crate::island::{coast_dist, islet, main_dist, on_land, shore_on_ray, BEACH, ISLETS, ISLET_AIR};
use crate::islerivers::{Heap, IsleRivers};
use crate::noise::{smooth, vnoise_t};
use crate::rng::MixRng;
use crate::organic::{band_of, half_of, lot_pad, rect_seg, rects_overlap, rpad_distance, OLot, ONode, OPiece, GRAVEL, MAJOR, PAVED, TRACK};
use crate::organic_rng::js_atan2;
use crate::organic_streets::{COUNTRY, DIRT, HIGHWAY, RURAL};
use crate::outposts::{Site, BASE, LAB, MEMORIAL, NUCLEAR, PRISON};
use crate::water::{cos64, sin64};
use crate::places::{choose, choose_park, Park, Places};
use crate::roads::{organic_radius, town_at, Town, HAMLET, LOT_SLOPE, OMT_F, TOWN, TOWN_REGION};
use crate::terrain::{seg_dist, BANK, LOT_OFF_RIVER};

pub const CELL: f64 = 600.0;
const SHORE: f64 = 1900.0; // a road keeps this far from the sea
const LAKE_BANK: f64 = 450.0;
const RIVER_BANK: f64 = 120.0;
const FENCE: f64 = 700.0; // round an airfield's compound
const YARD: f64 = 330.0; // round a site's square
const TRIES: usize = 12; // for places a road can reach
const RING: f64 = 420.0; // beyond a town's circle: where its gates are looked for
const NEW_GATE: f32 = 5000.0; // what one more way into a town costs
const APART: f64 = 0.72; // the cosine between two gates of a town, at most
const FOLLOW: f32 = 0.35; // the cost of a road that is there
const BESIDE: f32 = 2.4; // and of the land beside one
const WATER: f32 = 14.0; // a cell of river: crossed where it is narrow, and square to it
const LUNE: f64 = 0.92; // under 1: a few more roads than the plain relative-neighbourhood graph, so there are loops
const TOO_FAR: f32 = 2.7; // a road this many times dearer than its length is not built for its own sake
const DETOUR: f32 = 2.3; // towns this much farther apart by road than they lie get a track of their own
const TRACK_TOWNS: f64 = 62_000.0; // if they are this near
const TRACKS: usize = 16;
const NO: f32 = 1.0e9;
const NONE: u32 = 0xffff_ffff;
const STEPS: [(i64, i64); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];

// Where a road comes into a town: a point on its circle and the way into town.
#[derive(Clone, Copy)]
pub struct Entry {
    pub tx: i32,
    pub ty: i32,
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub dy: f64,
    pub cls: i32,
}

// The end of a road at an airfield or a site: the gate, the way out of it, and how far the road goes on inside.
#[derive(Clone, Copy)]
pub struct Goal {
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub dy: f64,
    pub cls: i32,
    pub inn: f64,
}

#[derive(Clone)]
pub struct Road {
    pub cls: i32,
    pub pts: Vec<[f64; 2]>,
    pub a: u32, // the junctions at its ends (cells; the same number: the same junction)
    pub b: u32,
}

struct Place {
    town: Town,
    x: f64,
    y: f64,
    r: f64,
    gates: Vec<u32>,
}

#[derive(Clone)]
pub struct IsleRoads {
    // what it was made from
    pub sh: u32,
    pub island: u32,
    pub organic: bool,
    pub air: bool,
    pub roads: Vec<Road>,
    pub entries: Vec<Entry>,
    pub cut_off: Vec<[f64; 2]>, // towns no road could reach
    pub joined: usize,  // roads made only so that nothing is cut off
    pub fields: Vec<Airfield>, // each town's airfield, or none: only the ones the island keeps
    pub sites: Vec<(i32, i32, Site)>, // with their tiles
    // the roads as they lie on the ground, and the houses beside them
    pub pieces: Vec<OPiece>,
    pub nodes: Vec<ONode>,
    pub lots: Vec<OLot>,
    pub larges: u8,  // Seed::larges
    pub civic: bool, // Seed::civic: with barns among the lots, the ski lodge and the places' houses, and with what stands on the places
    pub lift: Option<crate::skilift::Skilift>, // the dead cable car behind the lodge
    pub power: Option<crate::power::Power>, // the pylons and poles of its grid (power.rs)
    pub places: Places, // the places there is one of (places.rs); their lots come after the lodge's
    piece_at: Shelf,
    node_at: Shelf,
    lot_at: Shelf,
}

// One piece of land with its roads found, but not drawn yet.
struct Laid<'a> {
    isle: Isle,
    net: Net<'a>,
    p: Vec<Place>,
    goals: Vec<Goal>,
    ends: Vec<(u32, usize)>, // the cell each goal's road begins in
    cut_off: Vec<[f64; 2]>,
    joined: usize,
}

// Things by the tile their middle is in, so that a chunk finds those near it.
#[derive(Clone)]
struct Shelf {
    n: i64, // tiles each way
    start: Vec<u32>,
    items: Vec<u32>,
}

const TILE: f64 = 4000.0;

impl Shelf {
    fn new(at: &Vec<[f64; 2]>) -> Shelf {
        let mut far: f64 = 0.0;
        for i in 0..at.len() {
            far = far.max(at[i][0].abs()).max(at[i][1].abs());
        }
        let mut s = Shelf { n: 2 * ((far / TILE).floor() as i64 + 1), start: Vec::new(), items: vec![0; at.len()] };
        s.start = vec![0; (s.n * s.n + 1) as usize];
        for i in 0..at.len() {
            let k = s.tile(at[i][0], at[i][1]);
            s.start[k + 1] += 1;
        }
        for k in 1..s.start.len() {
            s.start[k] += s.start[k - 1];
        }
        let mut next = s.start.clone();
        for i in 0..at.len() {
            let k = s.tile(at[i][0], at[i][1]);
            s.items[next[k] as usize] = i as u32;
            next[k] += 1;
        }
        s
    }

    fn row(&self, v: f64) -> i64 {
        ((v / TILE).floor() as i64 + self.n / 2).max(0).min(self.n - 1)
    }

    fn tile(&self, x: f64, y: f64) -> usize {
        (self.row(y) * self.n + self.row(x)) as usize
    }

    // Those whose middle may lie in the box.
    fn near(&self, x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<u32> {
        let mut out = Vec::new();
        for b in self.row(y0)..self.row(y1) + 1 {
            for a in self.row(x0)..self.row(x1) + 1 {
                let k = (b * self.n + a) as usize;
                for i in self.start[k]..self.start[k + 1] {
                    out.push(self.items[i as usize]);
                }
            }
        }
        out
    }
}

// A piece of land with roads of its own: the main island, or a small one with villages.
#[derive(Clone, Copy)]
struct Isle {
    main: bool,
    x: f64, // its middle and how far it reaches
    y: f64,
    far: f64,
}

// The main island first.
fn isles(seed: &Seed) -> Vec<Isle> {
    // as far as the land reaches: here and there beyond the island's nominal radius
    let mut far = seed.island as f64;
    for i in 0..96 {
        let a = (i as f64) * 0.06544984694978735;
        far = far.max(shore_on_ray(seed, cos64(a), sin64(a)));
    }
    let mut out = vec![Isle { main: true, x: 0.0, y: 0.0, far: far }];
    for i in 0..ISLETS {
        let e = islet(seed.sh, seed.island, i);
        if e.kind == ISLET_AIR {
            out.push(Isle { main: false, x: e.x, y: e.y, far: e.r + 4.0 * CELL });
        }
    }
    out
}

impl Isle {
    // How far inside its shore a point is.
    fn shore(&self, seed: &Seed, x: f64, y: f64) -> f64 {
        if self.main {
            return main_dist(seed.sh, seed.island, x, y);
        }
        if (x - self.x).abs().max((y - self.y).abs()) > self.far {
            return -1.0;
        }
        coast_dist(seed, x, y) // (the open sea round it is far wider than `far` goes)
    }
}

struct Net<'a> {
    seed: &'a Seed,
    isle: Isle,
    n: i64,
    from: [f64; 2], // the first cell's middle
    cost: Vec<f32>, // -1: not asked yet; NO and more: no road
    h: Vec<f32>,
    stamp: Vec<u8>, // 1: no road, 2: river
    links: Vec<u8>, // the steps with a road on them, a bit each
    cls: Vec<u8>,   // the greatest road at a cell
    beside: Vec<bool>,
    ring: Vec<u16>, // the town whose gates may be here, and one more
    g: Vec<f32>,
    back: Vec<u8>,
    seen: Vec<u32>,
    done: Vec<u32>,
    search: u32,
    heap: Heap,
}

fn rank(cls: i32) -> i32 {
    if cls == HIGHWAY {
        return 3;
    }
    if cls == COUNTRY {
        return 2;
    }
    if cls == RURAL {
        return 1;
    }
    0
}

impl<'a> Net<'a> {
    fn new(seed: &'a Seed, isle: Isle) -> Net<'a> {
        let q = (isle.far / CELL).ceil() as i64 + 2;
        let n = 2 * q + 1;
        let k = (n * n) as usize;
        Net { seed: seed, isle: isle, n: n, from: [isle.x - (q as f64) * CELL, isle.y - (q as f64) * CELL], cost: vec![-1.0; k], h: vec![0.0; k], stamp: vec![0; k], links: vec![0; k], cls: vec![0; k], beside: vec![false; k], ring: vec![0; k], g: vec![0.0; k], back: vec![0; k], seen: vec![0; k], done: vec![0; k], search: 0, heap: Heap { v: Vec::new() } }
    }

    fn at(&self, k: usize) -> (f64, f64) {
        (self.from[0] + ((k as i64 % self.n) as f64) * CELL, self.from[1] + ((k as i64 / self.n) as f64) * CELL)
    }

    fn cell(&self, x: f64, y: f64) -> usize {
        let a = (((x - self.from[0]) / CELL + 0.5).floor() as i64).max(1).min(self.n - 2);
        let b = (((y - self.from[1]) / CELL + 0.5).floor() as i64).max(1).min(self.n - 2);
        (b * self.n + a) as usize
    }

    // May a road's point go from `a` to `b`? Not onto ground no road may use, nor onto much dearer ground (a river).
    fn may_move(&self, a: [f64; 2], b: [f64; 2]) -> bool {
        let from = self.cost[self.cell(a[0], a[1])];
        let to = self.cost[self.cell(b[0], b[1])];
        to >= 0.0 && to < NO && (to <= from + 1.0 || from >= WATER)
    }

    fn step(&self, k: usize, d: usize) -> usize {
        (k as i64 + STEPS[d].1 * self.n + STEPS[d].0) as usize
    }

    fn inside(&self, k: usize) -> bool {
        let a = k as i64 % self.n;
        let b = k as i64 / self.n;
        a > 0 && b > 0 && a < self.n - 1 && b < self.n - 1
    }

    // Marks the cells within `reach` of a point.
    fn mark(&mut self, x: f64, y: f64, reach: f64, v: u8) {
        let m = (reach / CELL).ceil() as i64;
        let c = self.cell(x, y) as i64;
        for b in -m..m + 1 {
            for a in -m..m + 1 {
                let k = c + b * self.n + a;
                if k < 0 || k >= self.n * self.n {
                    continue;
                }
                let p = self.at(k as usize);
                if (p.0 - x) * (p.0 - x) + (p.1 - y) * (p.1 - y) <= reach * reach && self.stamp[k as usize] != 1 {
                    self.stamp[k as usize] = v;
                }
            }
        }
    }

    // What it costs to go through a cell, for a unit of its length.
    fn price(&mut self, k: usize) -> f32 {
        if self.cost[k] >= 0.0 {
            return self.cost[k];
        }
        let (x, y) = self.at(k);
        let c = if self.stamp[k] == 1 || self.isle.shore(self.seed, x, y) < SHORE {
            NO
        } else {
            self.h[k] = land(self.seed, x, y) as f32;
            let w = vnoise_t(self.seed.sh, 0x7f51, x, y, 9000.0);
            let r = vnoise_t(self.seed.sh, 0x7f52, x, y, 3400.0);
            let high = crate::relief::height(self.seed, x, y);
            let mut c = 1.0 + 1.3 * w + 3.2 * (w - 0.55).max(0.0) + 1.1 * r + high / 300.0;
            if self.stamp[k] == 2 {
                c += WATER as f64;
            }
            c as f32
        };
        self.cost[k] = c;
        c
    }

    // The price of one step, for a road that may follow what is there.
    fn way(&mut self, k: usize, d: usize) -> f32 {
        let to = self.step(k, d);
        let l = if d % 2 == 1 { 1.41421356 } else { 1.0 } * CELL as f32;
        if self.links[k] & (1 << d) != 0 {
            return l * FOLLOW;
        }
        if d % 2 == 1 {
            // the other diagonal of the same square is a road: that would be a crossing without a junction
            let side = self.step(k, d - 1);
            if self.links[side] & (1 << ((d + 2) % 8)) != 0 {
                return NO;
            }
        }
        let p = self.price(to);
        if p >= NO || self.price(k) >= NO {
            return NO;
        }
        let mut c = (p + self.cost[k]) * 0.5;
        if self.beside[to] && self.beside[k] {
            c *= BESIDE;
        }
        let up = (self.h[to] - self.h[k]).abs() / l;
        c += up * up * 500.0; // 4.5 %: 1, 10 %: 5
        if up > 0.13 {
            c += (up - 0.13) * 900.0;
        }
        l * c
    }

    fn open(&mut self, k: usize, g: f32, back: u8, guess: f32) {
        if self.seen[k] == self.search && self.g[k] <= g {
            return;
        }
        self.seen[k] = self.search;
        self.g[k] = g;
        self.back[k] = back;
        self.heap.push(g + guess, k as u32);
    }

    fn begin(&mut self) {
        self.search += 1;
        self.heap.v.clear();
    }

    // The next cell with its final cost.
    fn next(&mut self) -> Option<usize> {
        while let Some((_, k)) = self.heap.pop() {
            let k = k as usize;
            if self.done[k] != self.search {
                self.done[k] = self.search;
                return Some(k);
            }
        }
        None
    }

    // The cells from where the search began to `k`.
    fn path(&self, k: usize) -> Vec<u32> {
        let mut out = vec![k as u32];
        let mut c = k;
        while self.back[c] != 255 {
            c = self.step(c, (self.back[c] as usize + 4) % 8);
            out.push(c as u32);
        }
        out.reverse();
        out
    }

    // Puts a road on the steps of a path.
    fn lay(&mut self, path: &Vec<u32>, cls: i32) {
        let c = rank(cls) as u8 + 1;
        for i in 0..path.len() {
            let k = path[i] as usize;
            self.cls[k] = self.cls[k].max(c);
            for d in 0..8 {
                let to = self.step(k, d);
                if i + 1 < path.len() && to == path[i + 1] as usize {
                    self.links[k] |= 1 << d;
                    self.links[to] |= 1 << ((d + 4) % 8);
                }
            }
            for b in -2i64..3 {
                for a in -2i64..3 {
                    let q = (k as i64 + b * self.n + a) as usize;
                    if q < self.beside.len() {
                        self.beside[q] = true;
                    }
                }
            }
        }
    }
}

// How far everything is by road from the towns and cells given: the length in `net.g` for the cells `net.done` in this search, and the cell each
// was reached from. A town joins its own gates. Stops at the first cell of a gate for which `last` says so and answers it.
fn travel(net: &mut Net, p: &Vec<Place>, from: &Vec<u32>, came: &mut Vec<u32>, last: &dyn Fn(usize) -> bool) -> Option<usize> {
    net.begin();
    for i in 0..from.len() {
        net.open(from[i] as usize, 0.0, 255, 0.0);
        came[from[i] as usize] = NONE;
    }
    while let Some(k) = net.next() {
        let g = net.g[k];
        let r = net.ring[k] as usize;
        if r > 0 && p[r - 1].gates.contains(&(k as u32)) {
            if last(r - 1) {
                return Some(k);
            }
            for q in 0..p[r - 1].gates.len() {
                let to = p[r - 1].gates[q] as usize;
                let more = g + p[r - 1].r as f32 * 2.0;
                if net.seen[to] != net.search || net.g[to] > more {
                    net.open(to, more, 255, 0.0);
                    came[to] = k as u32;
                }
            }
        }
        for d in 0..8 {
            if net.links[k] & (1 << d) != 0 {
                let to = net.step(k, d);
                let more = g + if d % 2 == 1 { 1.41421356 } else { 1.0 } * CELL as f32;
                if net.seen[to] != net.search || net.g[to] > more {
                    net.open(to, more, 255, 0.0);
                    came[to] = k as u32;
                }
            }
        }
    }
    None
}

// What each road is, by who needs it: the towns' own network, each joined to it by the shortest way along the roads, is highway; what joins
// the villages to that is country road; the rest stays what it was laid as.
fn grade(net: &mut Net, p: &Vec<Place>) {
    let mut came = vec![NONE; net.links.len()];
    let mut from: Vec<u32> = p[0].gates.clone();
    let mut have = vec![false; p.len()];
    have[0] = true;
    let ranks = [(TOWN, if net.isle.main { 4u8 } else { 3u8 }), (TOWN - 1, 3u8)]; // (a small island has no highway)
    for q in 0..2 {
        let (class, mark) = ranks[q];
        for _i in 0..p.len() {
            let found = {
                let have = &have;
                travel(net, p, &from, &mut came, &|t| !have[t] && p[t].town.class == class)
            };
            let k = match found {
                Some(k) => k,
                None => break,
            };
            have[net.ring[k] as usize - 1] = true;
            for g in 0..p[net.ring[k] as usize - 1].gates.len() {
                from.push(p[net.ring[k] as usize - 1].gates[g]);
            }
            let mut c = k;
            while c != NONE as usize {
                net.cls[c] = net.cls[c].max(mark);
                from.push(c as u32);
                let r = net.ring[c] as usize;
                if r > 0 {
                    have[r - 1] = have[r - 1] || p[r - 1].gates.contains(&(c as u32));
                }
                c = came[c] as usize;
            }
        }
    }
}

// Whether two towns get a road: no third lies clearly between them.
fn neighbours(p: &Vec<Place>, a: usize, b: usize) -> bool {
    let far = |i: usize, j: usize| ((p[i].x - p[j].x) * (p[i].x - p[j].x) + (p[i].y - p[j].y) * (p[i].y - p[j].y)).sqrt();
    let d = far(a, b) * LUNE;
    for c in 0..p.len() {
        if c != a && c != b && far(a, c) < d && far(b, c) < d {
            return false;
        }
    }
    true
}

fn root(set: &mut Vec<usize>, i: usize) -> usize {
    let mut k = i;
    while set[k] != k {
        set[k] = set[set[k]];
        k = set[k];
    }
    k
}

// The cells where a road may come into a town, with what it costs to do so there.
// The strip between a town's circle and its gate at cell k: the road comes in there. `close`: no later road may pass through it; else answers
// whether none does yet.
fn strip(net: &mut Net, p: &Place, k: usize, close: bool) -> bool {
    let q = net.at(k);
    let (ux, uy, l) = way([p.x, p.y], [q.0, q.1]);
    let a = [p.x + ux * p.r.min(l), p.y + uy * p.r.min(l)];
    for y in -2i64..3 {
        for x in -2i64..3 {
            let c = k as i64 + y * net.n + x;
            if c == k as i64 || c < 0 || c >= net.n * net.n {
                continue;
            }
            let c = c as usize;
            let o = net.at(c);
            // (a step between two cells farther from it than this does not cross it)
            if seg_dist(o.0, o.1, a[0], a[1], q.0, q.1) > CELL * 0.71 {
                continue;
            }
            if net.links[c] == 0 {
                if close {
                    net.cost[c] = NO;
                }
            } else if !close && (o.0 - p.x) * ux + (o.1 - p.y) * uy < l - CELL * 0.4 {
                return false;
            }
        }
    }
    true
}

fn doors(net: &mut Net, p: &Place, id: usize) -> Vec<(u32, f32)> {
    let mut out = Vec::new();
    let c = net.cell(p.x, p.y) as i64;
    let m = ((p.r + RING) / CELL).ceil() as i64 + 1;
    for b in -m..m + 1 {
        for a in -m..m + 1 {
            let k = (c + b * net.n + a) as usize;
            if k >= net.ring.len() || net.ring[k] as usize != id + 1 {
                continue;
            }
            if p.gates.contains(&(k as u32)) {
                out.push((k as u32, 0.0));
                continue;
            }
            let q = net.at(k);
            let l = ((q.0 - p.x) * (q.0 - p.x) + (q.1 - p.y) * (q.1 - p.y)).sqrt();
            let mut free = true;
            for g in 0..p.gates.len() {
                let o = net.at(p.gates[g] as usize);
                let ol = ((o.0 - p.x) * (o.0 - p.x) + (o.1 - p.y) * (o.1 - p.y)).sqrt();
                if ((q.0 - p.x) * (o.0 - p.x) + (q.1 - p.y) * (o.1 - p.y)) / (l * ol) > APART {
                    free = false;
                }
            }
            if free && strip(net, p, k, false) {
                out.push((k as u32, if p.gates.len() == 0 { 0.0 } else { NEW_GATE }));
            }
        }
    }
    out
}

// The way from one town to another: its cells and what it costs, or none.
fn between(net: &mut Net, p: &Vec<Place>, a: usize, b: usize, limit: f32) -> Option<(Vec<u32>, f32)> {
    let start = doors(net, &p[a], a);
    let end = doors(net, &p[b], b);
    net.begin();
    let guess = |net: &Net, k: usize| -> f32 {
        let q = net.at(k);
        ((((q.0 - p[b].x) * (q.0 - p[b].x) + (q.1 - p[b].y) * (q.1 - p[b].y)).sqrt() - p[b].r - 2.0 * RING).max(0.0) * 1.1) as f32
    };
    for i in 0..start.len() {
        let k = start[i].0 as usize;
        if net.price(k) < NO {
            let e = guess(net, k);
            net.open(k, start[i].1, 255, e);
        }
    }
    let mut best = limit;
    let mut last = NONE;
    while let Some(k) = net.next() {
        let g = net.g[k];
        if g >= best {
            break;
        }
        if net.ring[k] as usize == b + 1 {
            for i in 0..end.len() {
                if end[i].0 as usize == k && g + end[i].1 < best {
                    best = g + end[i].1;
                    last = k as u32;
                }
            }
        }
        if !net.inside(k) {
            continue;
        }
        for d in 0..8 {
            let w = net.way(k, d);
            if w < NO {
                let to = net.step(k, d);
                let e = guess(net, to);
                net.open(to, g + w, d as u8, e);
            }
        }
    }
    if last == NONE {
        return None;
    }
    let path = net.path(last as usize);
    Some((path, best))
}

// The way from a gate to the nearest road, or to the only town of a small island, which has none yet.
fn to_road(net: &mut Net, p: &mut Vec<Place>, k: usize) -> Option<Vec<u32>> {
    net.begin();
    net.open(k, 0.0, 255, 0.0);
    while let Some(c) = net.next() {
        if net.links[c] != 0 && c != k {
            return Some(net.path(c));
        }
        // the only town of a small island has no road yet: it gets its first
        let r = net.ring[c] as usize;
        if r > 0 && c != k && p[r - 1].gates.len() == 0 {
            p[r - 1].gates.push(c as u32);
            let path = net.path(c);
            strip(net, &p[r - 1], c, true);
            return Some(path);
        }
        if !net.inside(c) {
            continue;
        }
        for d in 0..8 {
            let w = net.way(c, d);
            if w < NO {
                let g = net.g[c];
                let to = net.step(c, d);
                net.open(to, g + w, d as u8, 0.0);
            }
        }
    }
    None
}

// A road's class by what it joins: which are laid first.
fn class_between(a: &Town, b: &Town) -> i32 {
    let hi = a.class.max(b.class);
    let lo = a.class.min(b.class);
    if hi == TOWN && lo > HAMLET {
        return HIGHWAY;
    }
    if lo > HAMLET || hi == TOWN {
        return COUNTRY;
    }
    RURAL
}

// Where a site's gate is, and what road leads to it. The compounds open to the south (worldlib's outposts.rs), and all else faces there.
pub fn site_goal(s: &Site) -> Goal {
    let cls = if s.kind == NUCLEAR || s.kind == MEMORIAL {
        COUNTRY
    } else if s.kind == BASE || s.kind == PRISON || s.kind == LAB {
        RURAL
    } else {
        DIRT
    };
    // (a memorial has no yard with a lane: the road goes on to its plaza)
    Goal { x: s.x, y: s.y + s.half, dx: 0.0, dy: 1.0, cls: cls, inn: if s.kind == MEMORIAL { s.half - 790.0 } else { 0.0 } }
}

// An airfield's gate: beside the hangar, on the far side of the apron from the runway.
pub fn field_goal(a: &Airfield) -> Goal {
    let ap = a.apron();
    let side = if ap[1] > 0.0 { 1.0 } else { -1.0 };
    let v = ap[1] + side * (ap[3] + FENCE_OUT);
    let (x, y) = a.world(ap[0] - a.end * 1500.0, v);
    Goal { x: x, y: y, dx: -a.dy * side, dy: a.dx * side, cls: COUNTRY, inn: FENCE_OUT + 20.0 }
}

pub const FENCE_OUT: f64 = 260.0; // from the edge of the surfaces to the fence

// The towns of the island, the start's first.
pub fn towns_of(seed: &Seed) -> Vec<Town> {
    let mut out = vec![town_at(seed, 0, 0)];
    let t = ((seed.island as f64) / ((TOWN_REGION as f64) * OMT_F)).ceil() as i32 + 1;
    for ty in -t..t + 1 {
        for tx in -t..t + 1 {
            let w = town_at(seed, tx, ty);
            if w.ok && (tx != 0 || ty != 0) {
                out.push(w);
            }
        }
    }
    // the small islands' lie farther out
    let grid = (TOWN_REGION as f64) * OMT_F;
    for i in 0..ISLETS {
        let e = islet(seed.sh, seed.island, i);
        if e.kind != ISLET_AIR {
            continue;
        }
        let (mx, my) = ((e.x / grid).round() as i32, (e.y / grid).round() as i32);
        for ty in my - 2..my + 3 {
            for tx in mx - 2..mx + 3 {
                let w = town_at(seed, tx, ty);
                if w.ok && (tx.abs() > t || ty.abs() > t) {
                    out.push(w);
                }
            }
        }
    }
    out
}

impl IsleRoads {
    // The roads of the island whose rivers are `water` (Seed::laid).
    pub fn lay(seed: &Seed, water: &IsleRivers) -> IsleRoads {
        let mut all: Vec<Airfield> = Vec::new();
        for i in 0..water.fields.len() {
            if water.fields[i].ok {
                all.push(water.fields[i]);
            }
        }
        let mut kept = keep_fields(seed, &all);
        for i in 0..kept.len() {
            kept[i].has_track = [false; 2]; // a road comes to the gate
        }
        let mut sites: Vec<Site> = Vec::new();
        for i in 0..water.sites.len() {
            sites.push(water.sites[i].2);
        }
        let towns = towns_of(seed);
        let mut net = IsleRoads::build(seed, water, &towns, &kept, &sites);
        net.organic = water.organic;
        net.air = water.air;
        net.sites = water.sites.clone();
        for i in 0..net.sites.len() {
            net.sites[i].2.z = net.places.level_of(&net.sites[i].2);
        }
        for i in 0..water.fields.len() {
            let f = water.fields[i];
            let mut a = Airfield::none(f.sh, f.tx, f.ty);
            a.island = f.island;
            for k in 0..kept.len() {
                if kept[k].tx == f.tx && kept[k].ty == f.ty {
                    a = kept[k];
                }
            }
            net.fields.push(a);
        }
        net
    }

    // The site of a tile (outposts::site).
    pub fn site(&self, tx: i32, ty: i32) -> Option<Site> {
        for i in 0..self.sites.len() {
            if self.sites[i].0 == tx && self.sites[i].1 == ty {
                return Some(self.sites[i].2);
            }
        }
        None
    }

    // Adds the pieces whose surface comes within `reach` of the box.
    pub fn pieces_near(&self, x0: f64, y0: f64, x1: f64, y1: f64, reach: f64, out: &mut Vec<OPiece>) {
        let m = reach + 600.0;
        let near = self.piece_at.near(x0 - m, y0 - m, x1 + m, y1 + m);
        for i in 0..near.len() {
            let p = self.pieces[near[i] as usize];
            let m = p.hw + reach;
            if p.x1.min(p.x2) - m > x1 || p.x1.max(p.x2) + m < x0 || p.y1.min(p.y2) - m > y1 || p.y1.max(p.y2) + m < y0 {
                continue;
            }
            out.push(p);
        }
    }

    // And the joints.
    pub fn nodes_near(&self, x0: f64, y0: f64, x1: f64, y1: f64, reach: f64, out: &mut Vec<ONode>) {
        let m = reach + 200.0;
        let near = self.node_at.near(x0 - m, y0 - m, x1 + m, y1 + m);
        for i in 0..near.len() {
            let n = self.nodes[near[i] as usize];
            let m = n.hw + reach;
            if n.x + m < x0 || n.x - m > x1 || n.y + m < y0 || n.y - m > y1 {
                continue;
            }
            out.push(n);
        }
    }

    // The levelled ground of the places, where they stand.
    pub fn standing(&self) -> Vec<[f64; 9]> {
        if self.civic {
            self.places.pads()
        } else {
            Vec::new()
        }
    }

    // (and the planted park: places.rs's `cleared`)
    pub fn cleared(&self) -> Option<[f64; 9]> {
        if self.civic {
            self.places.cleared()
        } else {
            None
        }
    }

    // Adds the lots whose pad box can come within `reach` of [x0, y0, x1, y1], in ascending index order.
    pub fn lots_near(&self, x0: f64, y0: f64, x1: f64, y1: f64, reach: f64, out: &mut Vec<OLot>) {
        let m = reach + 1.0;
        let mut near = self.lot_at.near(x0 - m, y0 - m, x1 + m, y1 + m);
        near.sort();
        for i in 0..near.len() {
            let l = self.lots[near[i] as usize];
            if crate::organic::lot_near(&l, x0, y0, x1, y1, reach) {
                out.push(l);
            }
        }
    }

    pub fn build(seed: &Seed, water: &IsleRivers, towns: &Vec<Town>, fields: &Vec<Airfield>, sites: &Vec<Site>) -> IsleRoads {
        let all = isles(seed);
        let mut park = None;
        let mut laid: Vec<Laid> = Vec::new();
        for i in 0..all.len() {
            laid.push(IsleRoads::net_of(seed, all[i], water, towns, fields, sites, &mut park));
        }
        // (chosen with and without Seed::civic, as the sites are, so that every road and farm is the same; what stands there comes with it)
        let mut places = Places::none();
        let mut roads: Vec<[f64; 2]> = Vec::new();
        for i in 0..laid.len() {
            laid[i].cells(&mut roads);
        }
        // (a gate no road can come to, on a narrow headland: its place is looked for again elsewhere)
        let mut shut: Vec<[f64; 2]> = Vec::new();
        for _ in 0..TRIES {
            places = choose(seed, water, towns, fields, sites, &roads, &park, &shut);
            let before = shut.len();
            for g in places.goals().iter() {
                for i in 0..laid.len() {
                    if laid[i].holds(seed, g) && !laid[i].open_to(g) {
                        shut.push([g.x, g.y]);
                    }
                }
            }
            if shut.len() == before {
                break;
            }
        }
        for i in 0..laid.len() {
            laid[i].reach(seed, &places);
        }
        let mut out = laid[0].drawn(seed);
        for i in 1..all.len() {
            let more = laid[i].drawn(seed);
            // the junctions of each piece of land are numbered from 0
            let mut from: u32 = 0;
            for k in 0..out.roads.len() {
                let r = &out.roads[k];
                from = from.max(if r.a == NONE { 0 } else { r.a + 1 }).max(if r.b == NONE { 0 } else { r.b + 1 });
            }
            for k in 0..more.roads.len() {
                let mut r = more.roads[k].clone();
                r.a = if r.a == NONE { NONE } else { r.a + from };
                r.b = if r.b == NONE { NONE } else { r.b + from };
                out.roads.push(r);
            }
            for k in 0..more.entries.len() {
                out.entries.push(more.entries[k]);
            }
            for k in 0..more.cut_off.len() {
                out.cut_off.push(more.cut_off[k]);
            }
            out.joined += more.joined;
        }
        let (pieces, nodes) = cut(&out.roads);
        let mut middles: Vec<[f64; 2]> = Vec::new();
        for i in 0..pieces.len() {
            middles.push([(pieces[i].x1 + pieces[i].x2) * 0.5, (pieces[i].y1 + pieces[i].y2) * 0.5]);
        }
        out.piece_at = Shelf::new(&middles);
        middles.clear();
        for i in 0..nodes.len() {
            middles.push([nodes[i].x, nodes[i].y]);
        }
        out.node_at = Shelf::new(&middles);
        out.pieces = pieces;
        out.nodes = nodes;
        let mut sites = sites.clone();
        sites.extend(places.squares()); // (what keeps off a site keeps off these)
        let sites = &sites;
        out.lots = farms(seed, water, towns, fields, sites, &out);
        if seed.civic {
            barns(seed, water, towns, fields, sites, &mut out);
            if let Some((lodge, lift)) = crate::skilift::build(seed, water, towns, fields, sites, &out) {
                out.lots.push(lodge);
                out.lift = Some(lift);
            }
            for mut l in places.lots() {
                l.idx = out.lots.len() as i32;
                out.lots.push(l);
            }
            // (the last of all, so that nothing else moves for it)
            if let Some(hut) = crate::bunker::build(seed, water, towns, fields, sites, &out) {
                out.lots.push(hut);
            }
        }
        let mut lot_middles: Vec<[f64; 2]> = Vec::new();
        for i in 0..out.lots.len() {
            lot_middles.push([out.lots[i].px, out.lots[i].py]);
        }
        out.lot_at = Shelf::new(&lot_middles);
        out.places = places;
        if seed.civic {
            // (when all else stands, so that nothing moves for it)
            out.power = crate::power::build(seed, water, towns, fields, sites, &out);
        }
        out
    }

    // Finds the roads of one piece of land. `park`: the memorial's, chosen on the main island on the way.
    fn net_of<'a>(seed: &'a Seed, isle: Isle, water: &IsleRivers, towns: &Vec<Town>, fields: &Vec<Airfield>, sites: &Vec<Site>, park: &mut Option<Park>) -> Laid<'a> {
        let mut net = Net::new(seed, isle);
        // what no road goes through
        let mut p: Vec<Place> = Vec::new();
        for i in 0..towns.len() {
            let t = towns[i];
            let x = (t.cx as f64) * OMT_F;
            let y = (t.cy as f64) * OMT_F;
            if isle.shore(seed, x, y) > 0.0 {
                p.push(Place { town: t, x: x, y: y, r: organic_radius(&t), gates: Vec::new() });
            }
        }
        if p.len() == 0 {
            return Laid { isle: isle, net: net, p: p, goals: Vec::new(), ends: Vec::new(), cut_off: Vec::new(), joined: 0 };
        }
        for q in 0..water.pools.len() {
            if !isle.main {
                break; // the small islands have no lakes and no rivers
            }
            let l = &water.pools[q];
            for b in 0..l.h {
                for a in 0..l.w {
                    let shore = a == 0 || b == 0 || a + 1 == l.w || b + 1 == l.h || !(l.has(l.i0 + a - 1, l.j0 + b) && l.has(l.i0 + a + 1, l.j0 + b) && l.has(l.i0 + a, l.j0 + b - 1) && l.has(l.i0 + a, l.j0 + b + 1));
                    if l.has(l.i0 + a, l.j0 + b) && (shore || (a % 4 == 0 && b % 4 == 0)) {
                        net.mark(((l.i0 + a) as f64) * 100.0, ((l.j0 + b) as f64) * 100.0, LAKE_BANK, 1);
                    }
                }
            }
        }
        for q in 0..water.segs.len() {
            if !isle.main {
                break;
            }
            let s = water.segs[q];
            let l = ((s.b[0] - s.a[0]) * (s.b[0] - s.a[0]) + (s.b[1] - s.a[1]) * (s.b[1] - s.a[1])).sqrt();
            let n = (l / 200.0).ceil().max(1.0);
            for i in 0..(n as i32 + 1) {
                let t = (i as f64) / n;
                net.mark(s.a[0] + (s.b[0] - s.a[0]) * t, s.a[1] + (s.b[1] - s.a[1]) * t, (s.ha.max(s.hb) + RIVER_BANK).max(CELL * 0.72), 2);
            }
            if s.lip > 0.0 {
                // no bridge over a fall
                let (p, _) = s.brink();
                net.mark(p[0], p[1], (s.brink_half() + RIVER_BANK).max(CELL * 0.72), 1);
            }
        }
        for k in 0..net.stamp.len() {
            let (x, y) = net.at(k);
            for i in 0..fields.len() {
                let f = &fields[i];
                if (f.cx - x).abs().max((f.cy - y).abs()) < 16000.0 {
                    let mut pads = f.pads();
                    pads[0][4] += crate::airbase::END_OUT; // (its fence goes round the runway's ends too)
                    if rpad_distance(&pads[0], x, y, 1.0).min(rpad_distance(&pads[1], x, y, 1.0)) < FENCE {
                        net.stamp[k] = 1;
                    }
                }
            }
            for i in 0..sites.len() {
                if (sites[i].x - x).abs().max((sites[i].y - y).abs()) < sites[i].half + YARD {
                    net.stamp[k] = 1;
                }
            }
        }
        for i in 0..p.len() {
            let c = net.cell(p[i].x, p[i].y) as i64;
            let m = ((p[i].r + RING + CELL) / CELL).ceil() as i64 + 1;
            for b in -m..m + 1 {
                for a in -m..m + 1 {
                    let k = c + b * net.n + a;
                    if k < 0 || k >= net.n * net.n {
                        continue;
                    }
                    let q = net.at(k as usize);
                    let d = ((q.0 - p[i].x) * (q.0 - p[i].x) + (q.1 - p[i].y) * (q.1 - p[i].y)).sqrt();
                    if d < p[i].r + RING - CELL * 0.5 {
                        net.stamp[k as usize] = 1;
                    } else if d < p[i].r + RING + CELL * 0.6 && net.stamp[k as usize] == 0 {
                        net.ring[k as usize] = (i + 1) as u16;
                    }
                }
            }
        }
        // the roads between towns: the greatest first, then the shortest
        let mut pairs: Vec<(i32, f64, usize, usize)> = Vec::new();
        for a in 0..p.len() {
            for b in a + 1..p.len() {
                if neighbours(&p, a, b) {
                    let d = ((p[a].x - p[b].x) * (p[a].x - p[b].x) + (p[a].y - p[b].y) * (p[a].y - p[b].y)).sqrt();
                    pairs.push((class_between(&p[a].town, &p[b].town), d, a, b));
                }
            }
        }
        pairs.sort_by(|u, v| rank(v.0).cmp(&rank(u.0)).then(u.1.partial_cmp(&v.1).unwrap()).then(u.2.cmp(&v.2)).then(u.3.cmp(&v.3)));
        let mut set: Vec<usize> = (0..p.len()).collect();
        for i in 0..pairs.len() {
            let (_, d, a, b) = pairs[i];
            // (one round a range of mountains comes later, if it turns out to be needed)
            if let Some((path, _)) = between(&mut net, &p, a, b, (d as f32) * TOO_FAR * 1.9) {
                join(&mut net, &mut p, &path, a, b, RURAL);
                let (ra, rb) = (root(&mut set, a), root(&mut set, b));
                set[ra] = rb;
            }
        }
        // whatever is still cut off from the start: the cheapest pair of towns across, until there is none
        let mut joined = 0;
        loop {
            let mut found: Option<(Vec<u32>, usize, usize)> = None;
            let home = root(&mut set, 0);
            net.begin();
            let mut any = false;
            for i in 0..p.len() {
                if root(&mut set, i) != home {
                    any = true;
                    continue;
                }
                let s = doors(&mut net, &p[i], i);
                for q in 0..s.len() {
                    if net.price(s[q].0 as usize) < NO {
                        net.open(s[q].0 as usize, s[q].1, 255, 0.0);
                    }
                }
            }
            if !any {
                break;
            }
            while let Some(k) = net.next() {
                let r = net.ring[k] as usize;
                if r > 0 && root(&mut set, r - 1) != home {
                    let mut ok = false;
                    let s = doors(&mut net, &p[r - 1], r - 1);
                    for q in 0..s.len() {
                        ok = ok || s[q].0 as usize == k;
                    }
                    if ok {
                        let path = net.path(k);
                        let a = net.ring[path[0] as usize] as usize - 1;
                        found = Some((path, a, r - 1));
                        break;
                    }
                }
                if !net.inside(k) {
                    continue;
                }
                for d in 0..8 {
                    let w = net.way(k, d);
                    if w < NO {
                        let g = net.g[k];
                        let to = net.step(k, d);
                        net.open(to, g + w, d as u8, 0.0);
                    }
                }
            }
            match found {
                Some((path, a, b)) => {
                    join(&mut net, &mut p, &path, a, b, RURAL);
                    let rb = root(&mut set, b);
                    set[rb] = home;
                    joined += 1;
                }
                None => break,
            }
        }
        let home = root(&mut set, 0);
        let mut cut_off = Vec::new();
        for i in 0..p.len() {
            if root(&mut set, i) != home {
                cut_off.push([p[i].x, p[i].y]);
            }
        }
        grade(&mut net, &p);
        tracks(&mut net, &mut p);
        let mut out = Laid { isle: isle, net: net, p: p, goals: Vec::new(), ends: Vec::new(), cut_off: cut_off, joined: joined };
        // the airfields and the sites
        let mut goals: Vec<Goal> = Vec::new();
        for i in 0..fields.len() {
            goals.push(field_goal(&fields[i]));
        }
        let mut places = Places::none();
        if isle.main {
            let mut roads: Vec<[f64; 2]> = Vec::new();
            out.cells(&mut roads);
            *park = choose_park(seed, water, towns, fields, sites, &roads);
            places.park = park.clone();
            out.keep_off(&places);
        }
        for i in 0..sites.len() {
            goals.push(places.gate_of(&sites[i]));
        }
        goals.sort_by(|u, v| rank(v.cls).cmp(&rank(u.cls)));
        out.join_all(seed, &goals);
        out
    }
}

impl Laid<'_> {
    // The middles of the cells a road goes through.
    fn cells(&self, out: &mut Vec<[f64; 2]>) {
        for k in 0..self.net.links.len() {
            if self.net.links[k] != 0 {
                let q = self.net.at(k);
                out.push([q.0, q.1]);
            }
        }
    }

    // No road goes through these places from now on. (They were chosen where none does.)
    fn keep_off(&mut self, places: &Places) {
        let pads = places.pads();
        for i in 0..pads.len() {
            let p = pads[i];
            let far = p[4] + p[5] + YARD;
            for k in 0..self.net.stamp.len() {
                let (x, y) = self.net.at(k);
                if (x - p[0]).abs().max((y - p[1]).abs()) < far && self.net.links[k] == 0 && rpad_distance(&p, x, y, 1.0) < YARD {
                    self.net.stamp[k] = 1;
                    self.net.cost[k] = NO;
                }
            }
        }
    }

    // Is this gate on this piece of land?
    fn holds(&self, seed: &Seed, g: &Goal) -> bool {
        self.p.len() > 0 && self.isle.shore(seed, g.x, g.y) > 0.0
    }

    // The first free cell straight out of a gate.
    fn before(&mut self, g: &Goal) -> usize {
        let mut k = self.net.cell(g.x + g.dx * CELL, g.y + g.dy * CELL);
        for q in 0..5 {
            if self.net.price(k) < NO {
                break;
            }
            k = self.net.cell(g.x + g.dx * CELL * (2.0 + 0.5 * q as f64), g.y + g.dy * CELL * (2.0 + 0.5 * q as f64));
        }
        k
    }

    // Could a road come to it?
    fn open_to(&mut self, g: &Goal) -> bool {
        let k = self.before(g);
        if self.net.price(k) >= NO {
            return false;
        }
        self.net.begin();
        self.net.open(k, 0.0, 255, 0.0);
        while let Some(c) = self.net.next() {
            if self.net.links[c] != 0 {
                return true;
            }
            if !self.net.inside(c) {
                continue;
            }
            for d in 0..8 {
                let w = self.net.way(c, d);
                if w < NO {
                    let (g, to) = (self.net.g[c], self.net.step(c, d));
                    self.net.open(to, g + w, d as u8, 0.0);
                }
            }
        }
        false
    }

    // A road to each of these gates, in their order.
    fn join_all(&mut self, seed: &Seed, goals: &Vec<Goal>) {
        for i in 0..goals.len() {
            let g = goals[i];
            let n = self.goals.len();
            self.goals.push(g);
            if !self.holds(seed, &g) {
                continue;
            }
            let k = self.before(&g);
            if self.net.price(k) >= NO {
                continue;
            }
            if self.net.links[k] != 0 {
                self.ends.push((k as u32, n));
                continue;
            }
            if let Some(path) = to_road(&mut self.net, &mut self.p, k) {
                self.net.lay(&path, g.cls);
                self.ends.push((k as u32, n));
            }
        }
    }

    // The roads to the places that were chosen when all others lay.
    fn reach(&mut self, seed: &Seed, places: &Places) {
        if self.p.len() > 0 {
            self.keep_off(places);
            self.join_all(seed, &places.goals());
        }
    }

    fn drawn(&mut self, seed: &Seed) -> IsleRoads {
        let none = Vec::new();
        let mut out = IsleRoads { sh: seed.sh, island: seed.island, organic: true, air: true, roads: Vec::new(), entries: Vec::new(), cut_off: self.cut_off.clone(), joined: self.joined, fields: Vec::new(), sites: Vec::new(), pieces: Vec::new(), nodes: Vec::new(), lots: Vec::new(), larges: seed.larges, civic: seed.civic, lift: None, power: None, places: Places::none(), piece_at: Shelf::new(&none), node_at: Shelf::new(&none), lot_at: Shelf::new(&none) };
        if self.p.len() > 0 {
            let (roads, entries) = draw(&mut self.net, &self.p, &self.goals, &self.ends);
            out.roads = roads;
            out.entries = entries;
        }
        out
    }
}

// What a road of a class is made of.
pub fn surface(cls: i32) -> u8 {
    if cls == HIGHWAY {
        return MAJOR;
    }
    if cls == COUNTRY {
        return PAVED;
    }
    if cls == RURAL {
        return GRAVEL;
    }
    TRACK
}

fn way(a: [f64; 2], b: [f64; 2]) -> (f64, f64, f64) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = (dx * dx + dy * dy).sqrt().max(1.0e-9);
    (dx / l, dy / l, l)
}

const CLEAR: f64 = 150.0; // the middle line stops this far before a junction's edge

// The roads as pieces and joints.
fn cut(roads: &Vec<Road>) -> (Vec<OPiece>, Vec<ONode>) {
    let mut pieces: Vec<OPiece> = Vec::new();
    let mut nodes: Vec<ONode> = Vec::new();
    // the ways out of each junction: direction and surface
    let mut arms: Vec<Vec<(f64, f64, u8)>> = Vec::new();
    let mut place: Vec<[f64; 2]> = Vec::new();
    for i in 0..roads.len() {
        let r = &roads[i];
        let n = r.pts.len();
        let ends = [(r.a, r.pts[0], r.pts[1]), (r.b, r.pts[n - 1], r.pts[n - 2])];
        for e in 0..2 {
            let (k, at, to) = ends[e];
            if k == NONE {
                continue;
            }
            while arms.len() <= k as usize {
                arms.push(Vec::new());
                place.push([0.0; 2]);
            }
            let (ux, uy, _) = way(at, to);
            arms[k as usize].push((ux, uy, surface(r.cls)));
            place[k as usize] = at;
        }
    }
    let mut open: Vec<bool> = Vec::new(); // a disc lies there
    for k in 0..arms.len() {
        let a = &arms[k];
        let mut top = TRACK;
        for i in 0..a.len() {
            top = top.min(a[i].2);
        }
        let mut disc = a.len() > 0;
        let mut n = ONode { x: place[k][0], y: place[k][1], kind: 2, hw: half_of(top), ax: 1.0, ay: 0.0, bx: 1.0, by: 0.0, hwa: 0.0, hwb: 0.0, gate: false, road: top };
        if a.len() == 2 && a[0].0 * a[1].0 + a[0].1 * a[1].1 < -0.2 {
            disc = false;
            n.kind = 1;
            n.ax = -a[0].0;
            n.ay = -a[0].1;
            n.bx = a[1].0;
            n.by = a[1].1;
            n.hwa = half_of(a[0].2);
            n.hwb = half_of(a[1].2);
        }
        if a.len() > 0 {
            nodes.push(n);
        }
        open.push(disc);
    }
    for i in 0..roads.len() {
        let r = &roads[i];
        let road = surface(r.cls);
        let hw = half_of(road);
        let n = r.pts.len();
        let mut total = 0.0;
        for k in 1..n {
            total += way(r.pts[k - 1], r.pts[k]).2;
        }
        let from = if r.a != NONE && open[r.a as usize] { CLEAR + hw } else { 0.0 };
        let to = total - if r.b != NONE && open[r.b as usize] { CLEAR + hw } else { 0.0 };
        let mut s = 0.0;
        for k in 1..n {
            let (a, b) = (r.pts[k - 1], r.pts[k]);
            let (ux, uy, l) = way(a, b);
            let mut p = OPiece { x1: a[0], y1: a[1], x2: b[0], y2: b[1], hw: hw, d0: 0.0, d1: 0.0, road: road, along: s };
            if road <= PAVED {
                p.d0 = (from - s).max(0.0);
                p.d1 = (to - s).min(l);
            }
            pieces.push(p);
            if k + 1 < n {
                let (vx, vy, _) = way(b, r.pts[k + 1]);
                nodes.push(ONode { x: b[0], y: b[1], kind: 1, hw: hw, ax: ux, ay: uy, bx: vx, by: vy, hwa: hw, hwb: hw, gate: false, road: road });
            }
            s += l;
        }
    }
    (pieces, nodes)
}

pub const FARM: i32 = 10_000; // OLot::tx of the houses along the roads
const FARM_STEP: f64 = 960.0;
const FARM_CHANCE: f64 = 0.055; // of a house on one side of the road, every FARM_STEP

// Single houses beside the country and gravel roads, set back behind a yard.
fn farms(seed: &Seed, water: &IsleRivers, towns: &Vec<Town>, fields: &Vec<Airfield>, sites: &Vec<Site>, net: &IsleRoads) -> Vec<OLot> {
    let mut lots: Vec<OLot> = Vec::new();
    let mut boxes: Vec<[f64; 6]> = Vec::new();
    let mut near: Vec<OPiece> = Vec::new();
    for i in 0..net.pieces.len() {
        let e = net.pieces[i];
        if e.road != PAVED && e.road != GRAVEL {
            continue;
        }
        let (ux, uy, l) = way([e.x1, e.y1], [e.x2, e.y2]);
        let next = (e.along / FARM_STEP).ceil() * FARM_STEP;
        if next >= e.along + l {
            continue;
        }
        let mut key = seed.key();
        key.word("farm");
        key.int(e.x1.floor() as i64);
        key.int(e.y1.floor() as i64);
        let mut rng = MixRng::from_key(&key);
        for q in 0..2 {
            let side = if q == 0 { 1.0 } else { -1.0 };
            let go = rng.next() < FARM_CHANCE;
            let w = 520.0 + rng.next() * 260.0;
            let d = 400.0 + rng.next() * 180.0;
            let back = 260.0 + rng.next() * 340.0;
            if !go {
                continue;
            }
            // the front looks at the road
            let (nx, ny) = (-uy * side, ux * side);
            let (fx, fy) = (-nx, -ny);
            let (lx, ly) = (-fy, fx);
            let reach = e.hw + band_of(e.road) + back + d * 0.5;
            let x = e.x1 + ux * (next - e.along) + nx * reach;
            let y = e.y1 + uy * (next - e.along) + ny * reach;
            let (hu, hv) = (w * 0.5, d * 0.5);
            if !on_land(seed, x, y, BEACH + 600.0) || main_dist(seed.sh, seed.island, x, y) <= 0.0 || water.edge(x, y) < LOT_OFF_RIVER {
                continue;
            }
            let alt = land(seed, x, y);
            let mut free = true;
            for c in 0..8 {
                let (a, b) = ([1.0, 1.0, 0.0, -1.0, -1.0, -1.0, 0.0, 1.0][c], [0.0, 1.0, 1.0, 1.0, 0.0, -1.0, -1.0, -1.0][c]);
                free = free && (land(seed, x + 480.0 * a, y + 480.0 * b) - alt).abs() < 480.0 * LOT_SLOPE && water.lake_at(x + 700.0 * a, y + 700.0 * b) == NONE;
            }
            for k in 0..towns.len() {
                let (dx, dy, r) = ((towns[k].cx as f64) * OMT_F - x, (towns[k].cy as f64) * OMT_F - y, organic_radius(&towns[k]) + 1400.0);
                free = free && dx * dx + dy * dy > r * r;
            }
            for k in 0..fields.len() {
                free = free && fields[k].footprint_distance(x, y) > 1500.0 && fields[k].headroom(x, y) > 900.0;
            }
            for k in 0..sites.len() {
                free = free && (sites[k].x - x).abs().max((sites[k].y - y).abs()) > sites[k].half + 1100.0;
            }
            near.clear();
            net.pieces_near(x, y, x, y, 900.0, &mut near);
            for k in 0..near.len() {
                let o = near[k];
                free = free && rect_seg(x, y, lx, ly, hu, hv, o.x1, o.y1, o.x2, o.y2) > o.hw + band_of(o.road) + 90.0;
            }
            let me = [x, y, lx, ly, hu + 90.0, hv + 90.0];
            for k in 0..boxes.len() {
                free = free && !((boxes[k][0] - x).abs() < 1200.0 && (boxes[k][1] - y).abs() < 1200.0 && rects_overlap(&me, &boxes[k]));
            }
            if !free {
                continue;
            }
            boxes.push(me);
            lots.push(OLot { civic: 0, through: false, x: x, y: y, fx: fx, fy: fy, w: w, d: d, front_b: d * 0.5, shift: 0.0, alt: alt, idx: lots.len() as i32, tx: FARM, ty: 0, px: x, py: y, phw: hu + 60.0, phd: hv + 60.0 });
        }
    }
    lots
}

// Is the ground from (ax, ay) to (bx, by) a walker's, where the pads lie (terrain.rs: a pad's level, blended over its BANK)?
fn gentle(seed: &Seed, pads: &[[f64; 9]; 2], ax: f64, ay: f64, bx: f64, by: f64) -> bool {
    let n = ((bx - ax).hypot(by - ay) / 20.0).ceil().max(1.0) as i32;
    let mut last = 0.0;
    for k in 0..n + 1 {
        let t = k as f64 / n as f64;
        let (x, y) = (ax + (bx - ax) * t, ay + (by - ay) * t);
        let (mut sum, mut weighted) = (0.0, 0.0);
        for p in pads.iter() {
            let d = rpad_distance(p, x, y, BANK);
            if d < 1.0 {
                let w = 1.0 - smooth(d);
                sum += w;
                weighted += w * p[6];
            }
        }
        let z = if sum >= 1.0 { weighted / sum } else { weighted + (1.0 - sum) * land(seed, x, y) };
        if k > 0 && (z - last).abs() > YARD_CLIMB {
            return false;
        }
        last = z;
    }
    true
}

// A barn beside about two farmhouses in three (docs/design/buildings.md; more are picked than that, since some have no room): a lot
// of its own with civic BARN, after all the houses, so that no house's number changes, and only with Seed::civic. It faces the road
// as its house does, beside it or beside and farther back, far enough to the side for the way from its door to the road to pass the
// house. Its place is as level as a farmhouse's, its level near its house's, and its pad covers the field beside it, away from
// the house, where one fits. OLot::ty says whose it is and where the field is: 4 * the house's number, plus 1 for a field towards the
// barn's +a (-fy, fx), 2 for one towards -a.
const BARN_CHANCE: f64 = 0.83;
const BARN_GAP: f64 = 180.0; // between the walls of house and barn
const BARN_STEP: f64 = 24.0; // the most a barn stands above or below its house
const BARN_SINK: f64 = 10.0; // the most its pad lies over or under its own ground
const YARD_CLIMB: f64 = 8.0; // the most the yard between their doors rises in 20 units
pub const YARD_GAP: f64 = 40.0; // from the barn's wall to its field's fence
pub const YARD_W: f64 = 340.0; // the field across; along f it is as deep as the barn and 40 more, behind

fn barns(seed: &Seed, water: &IsleRivers, towns: &Vec<Town>, fields: &Vec<Airfield>, sites: &Vec<Site>, net: &mut IsleRoads) {
    let houses = net.lots.len();
    let mut boxes: Vec<[f64; 6]> = Vec::new();
    for i in 0..houses {
        let l = net.lots[i];
        boxes.push([l.px, l.py, -l.fy, l.fx, l.phw, l.phd]);
    }
    let mut near: Vec<OPiece> = Vec::new();
    for i in 0..houses {
        let house = net.lots[i];
        let mut key = seed.key();
        key.word("barn");
        key.int(house.x.floor() as i64);
        key.int(house.y.floor() as i64);
        let mut rng = MixRng::from_key(&key);
        let go = rng.next() < BARN_CHANCE;
        let w = 420.0 + rng.next() * 140.0;
        let d = 340.0 + rng.next() * 120.0;
        let first = if rng.next() < 0.5 { 1.0 } else { -1.0 };
        if !go {
            continue;
        }
        let (fx, fy) = (house.fx, house.fy);
        let (lx, ly) = (-fy, fx);
        for t in 0..8 {
            let side = if t % 2 == 0 { first } else { -first };
            let back = [0.0, 180.0, 360.0, 540.0][t / 2];
            let out = house.w * 0.5 + BARN_GAP + w * 0.5 + if t / 2 > 1 { 60.0 } else { 0.0 };
            // its front in line with the house's, `back` behind it
            let ahead = house.d * 0.5 - d * 0.5 - back;
            let x = house.x + lx * side * out + fx * ahead;
            let y = house.y + ly * side * out + fy * ahead;
            if !on_land(seed, x, y, BEACH + 600.0) || main_dist(seed.sh, seed.island, x, y) <= 0.0 || water.edge(x, y) < LOT_OFF_RIVER {
                continue;
            }
            // itself as level as a farmhouse's place, and laid out near enough the house's level for one yard: a walker's climb between
            let own = land(seed, x, y);
            let alt = own.max(house.alt - BARN_STEP).min(house.alt + BARN_STEP);
            let mut free = (own - alt).abs() < BARN_SINK; // (more would leave a bank round it)
            for c in 0..8 {
                let (a, b) = ([1.0, 1.0, 0.0, -1.0, -1.0, -1.0, 0.0, 1.0][c], [0.0, 1.0, 1.0, 1.0, 0.0, -1.0, -1.0, -1.0][c]);
                let (sa, sb) = (a * (w * 0.5 + 80.0), b * (d * 0.5 + 80.0));
                free = free && (land(seed, x + lx * sa + fx * sb, y + ly * sa + fy * sb) - own).abs() < 45.0;
                free = free && (land(seed, x + 480.0 * a, y + 480.0 * b) - own).abs() < 480.0 * LOT_SLOPE && water.lake_at(x + 700.0 * a, y + 700.0 * b) == NONE;
            }
            for k in 0..towns.len() {
                let (dx, dy, r) = ((towns[k].cx as f64) * OMT_F - x, (towns[k].cy as f64) * OMT_F - y, organic_radius(&towns[k]) + 1400.0);
                free = free && dx * dx + dy * dy > r * r;
            }
            for k in 0..fields.len() {
                free = free && fields[k].footprint_distance(x, y) > 1500.0 && fields[k].headroom(x, y) > 900.0;
            }
            for k in 0..sites.len() {
                free = free && (sites[k].x - x).abs().max((sites[k].y - y).abs()) > sites[k].half + 1100.0;
            }
            if !free {
                continue;
            }
            near.clear();
            net.pieces_near(x, y, x, y, 2200.0, &mut near);
            // the pad clear of the roads and of every other lot, and the barn itself of its house
            let (hu, hv) = (w * 0.5, d * 0.5);
            let fits = |mx: f64, my: f64, phw: f64, phd: f64| -> bool {
                for k in 0..near.len() {
                    let o = near[k];
                    if rect_seg(mx, my, lx, ly, phw, phd, o.x1, o.y1, o.x2, o.y2) <= o.hw + band_of(o.road) + 120.0 {
                        return false;
                    }
                }
                let me = [mx, my, lx, ly, phw + 30.0, phd + 30.0];
                for k in 0..boxes.len() {
                    let o = boxes[k];
                    if k != i && (o[0] - x).abs() < 1700.0 && (o[1] - y).abs() < 1700.0 && rects_overlap(&me, &o) {
                        return false;
                    }
                }
                true
            };
            if !fits(x, y, hu + 60.0, hv + 60.0) || rects_overlap(&[x, y, lx, ly, hu + 60.0, hv + 60.0], &boxes[i]) {
                continue;
            }
            // the way out: from the door straight ahead to a road, past every lot
            let mut reach = 0.0;
            while reach < 1600.0 {
                let (qx, qy) = (x + fx * (hv + reach), y + fy * (hv + reach));
                if near.iter().any(|o| rect_seg(qx, qy, lx, ly, 0.0, 0.0, o.x1, o.y1, o.x2, o.y2) < o.hw + band_of(o.road)) {
                    break;
                }
                reach += 25.0;
            }
            let way = [x + fx * (hv + reach * 0.5), y + fy * (hv + reach * 0.5), lx, ly, 90.0, reach * 0.5];
            let mut open = reach < 1600.0;
            for k in 0..boxes.len() {
                open = open && !((boxes[k][0] - x).abs() < 2400.0 && (boxes[k][1] - y).abs() < 2400.0 && rects_overlap(&way, &boxes[k]));
            }
            // and no steep bank on it
            let mut last = alt;
            let mut along = 60.0;
            while open && along < reach {
                let z = land(seed, x + fx * (hv + along), y + fy * (hv + along));
                open = (z - last).abs() < 14.0;
                last = z;
                along += 40.0;
            }
            if !open {
                continue;
            }
            // the field, on the side away from the house: the pad then reaches that way only, for none to lie under the house
            let across = hu + YARD_GAP + YARD_W + 20.0;
            let wider = (across - hu - 60.0) * 0.5;
            let (mx, my) = (x + lx * side * wider, y + ly * side * wider);
            let mut field = fits(mx, my, hu + 60.0 + wider, hv + 60.0);
            for c in 0..6 {
                let a = side * (hu + YARD_GAP + YARD_W * [0.0, 0.5, 1.0, 0.0, 0.5, 1.0][c]);
                let b = if c < 3 { -hv - 40.0 } else { hv };
                let (qx, qy) = (x + lx * a + fx * b, y + ly * a + fy * b);
                field = field && (land(seed, qx, qy) - alt).abs() < 90.0 && water.edge(qx, qy) > 200.0 && water.lake_at(qx, qy) == NONE;
            }
            let (px, py, phw) = if field { (mx, my, hu + 60.0 + wider) } else { (x, y, hu + 60.0) };
            // and no steep bank on the way between the two doors, a step before both fronts, as the two pads make the ground
            let pads = [lot_pad(&house), [px, py, lx, ly, phw, hv + 60.0, alt, 0.0, 0.0]];
            let (ax, ay) = (house.x + fx * (house.d * 0.5 + 75.0), house.y + fy * (house.d * 0.5 + 75.0));
            let across = (x - ax) * lx + (y - ay) * ly;
            if !gentle(seed, &pads, ax, ay, ax + lx * across, ay + ly * across) {
                continue;
            }
            let code = if !field { 0 } else if side > 0.0 { 1 } else { 2 };
            boxes.push([px, py, lx, ly, phw, hv + 60.0]);
            net.lots.push(OLot { civic: crate::civic::BARN, through: false, x: x, y: y, fx: fx, fy: fy, w: w, d: d, front_b: hv, shift: 0.0, alt: alt, idx: net.lots.len() as i32, tx: FARM, ty: house.idx * 4 + code, px: px, py: py, phw: phw, phd: hv + 60.0 });
            break;
        }
    }
}

// How much farther than it lies town b is by road, after `travel` from a.
fn detour(net: &Net, p: &Vec<Place>, a: usize, b: usize) -> f32 {
    let mut by = NO;
    for g in 0..p[b].gates.len() {
        let k = p[b].gates[g] as usize;
        if net.done[k] == net.search {
            by = by.min(net.g[k]);
        }
    }
    by / between_middles(p, a, b) as f32
}

fn between_middles(p: &Vec<Place>, a: usize, b: usize) -> f64 {
    ((p[a].x - p[b].x) * (p[a].x - p[b].x) + (p[a].y - p[b].y) * (p[a].y - p[b].y)).sqrt()
}

// Dirt tracks between towns that lie near each other and are a long way apart by road, the worst first.
fn tracks(net: &mut Net, p: &mut Vec<Place>) {
    let mut came = vec![NONE; net.links.len()];
    let mut far: Vec<(f32, usize, usize)> = Vec::new();
    for a in 0..p.len() {
        travel(net, p, &p[a].gates, &mut came, &|_| false);
        for b in a + 1..p.len() {
            if between_middles(p, a, b) < TRACK_TOWNS {
                let r = detour(net, p, a, b);
                if r > DETOUR && r < 1000.0 {
                    far.push((r, a, b));
                }
            }
        }
    }
    far.sort_by(|u, v| v.0.partial_cmp(&u.0).unwrap().then(u.1.cmp(&v.1)).then(u.2.cmp(&v.2)));
    let mut made = 0;
    for i in 0..far.len() {
        if made == TRACKS {
            break;
        }
        let (_, a, b) = far[i];
        travel(net, p, &p[a].gates, &mut came, &|_| false);
        if detour(net, p, a, b) < DETOUR {
            continue; // an earlier track serves it
        }
        let most = between_middles(p, a, b) as f32 * TOO_FAR * 1.9;
        if let Some((path, _)) = between(net, p, a, b, most) {
            join(net, p, &path, a, b, DIRT);
            made += 1;
        }
    }
}

fn join(net: &mut Net, p: &mut Vec<Place>, path: &Vec<u32>, a: usize, b: usize, cls: i32) {
    net.lay(path, cls);
    let ends = [(path[0], a), (path[path.len() - 1], b)];
    for i in 0..2 {
        if !p[ends[i].1].gates.contains(&ends[i].0) {
            p[ends[i].1].gates.push(ends[i].0);
            strip(net, &p[ends[i].1], ends[i].0 as usize, true);
        }
    }
}

const RELAX: i32 = 26;
const SWING: f64 = 700.0;
const SWING_WAVE: f64 = 4200.0;

// The two arms of a point whose road runs through it: of the greatest class there, if two are of it, the pair that is straightest.
fn through(net: &Net, cells: &Vec<u32>, arms: &Vec<Vec<u32>>, pos: &Vec<[f64; 2]>, i: usize) -> Option<(usize, usize)> {
    let mut top = 0;
    let mut n = 0;
    for a in 0..arms[i].len() {
        let c = net.cls[cells[arms[i][a] as usize] as usize];
        if c > top {
            top = c;
            n = 0;
        }
        if c == top {
            n += 1;
        }
    }
    let mut best = 2.0;
    let mut pair = None;
    for a in 0..arms[i].len() {
        for b in a + 1..arms[i].len() {
            let (p, q) = (arms[i][a] as usize, arms[i][b] as usize);
            if n > 1 && (net.cls[cells[p] as usize] != top || net.cls[cells[q] as usize] != top) {
                continue;
            }
            let (ux, uy) = (pos[p][0] - pos[i][0], pos[p][1] - pos[i][1]);
            let (vx, vy) = (pos[q][0] - pos[i][0], pos[q][1] - pos[i][1]);
            let l = ((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt().max(1.0);
            let c = (ux * vx + uy * vy) / l;
            if c < best {
                best = c;
                pair = Some((p, q));
            }
        }
    }
    pair
}

// May a point go from a to b as far as the ways into gates go (`leads`: those near it)? Not closer than ROOM to one, or it would cross it.
fn past(leads: &Vec<([f64; 2], [f64; 2])>, a: [f64; 2], b: [f64; 2]) -> bool {
    for i in 0..leads.len() {
        let (p, q) = leads[i];
        let d = seg_dist(b[0], b[1], p[0], p[1], q[0], q[1]);
        if d < ROOM && d < seg_dist(a[0], a[1], p[0], p[1], q[0], q[1]) {
            return false;
        }
    }
    true
}

// Each point goes half way to the middle of its two neighbours, a junction's to that of the two whose road runs through it.
fn relax(net: &Net, cells: &Vec<u32>, arms: &Vec<Vec<u32>>, fixed: &Vec<bool>, leads: &Vec<Vec<([f64; 2], [f64; 2])>>, pos: &mut Vec<[f64; 2]>, times: i32) {
    for _k in 0..times {
        let old = pos.clone();
        for i in 0..cells.len() {
            if fixed[i] {
                continue;
            }
            let (u, v) = match through(net, cells, arms, &old, i) {
                Some((a, b)) => (old[a], old[b]),
                None => continue,
            };
            let m = [(u[0] + v[0]) * 0.5, (u[1] + v[1]) * 0.5];
            let q = [(old[i][0] + m[0]) * 0.5, (old[i][1] + m[1]) * 0.5];
            if net.may_move(old[i], q) && past(&leads[i], old[i], q) {
                pos[i] = q;
            }
        }
    }
}

// Swings the roads from side to side by a slow noise, junctions and all, so that there are no long straights; less and less towards what
// is fixed and where the land does not allow it.
fn swing(net: &Net, arms: &Vec<Vec<u32>>, fixed: &Vec<bool>, leads: &Vec<Vec<([f64; 2], [f64; 2])>>, pos: &mut Vec<[f64; 2]>) {
    let mut to: Vec<[f64; 2]> = Vec::new();
    let mut much: Vec<f64> = Vec::new();
    for i in 0..pos.len() {
        let (x, y) = (pos[i][0], pos[i][1]);
        let q = [SWING * (2.0 * vnoise_t(net.seed.sh, 0x7f53, x, y, SWING_WAVE) - 1.0), SWING * (2.0 * vnoise_t(net.seed.sh, 0x7f54, x, y, SWING_WAVE) - 1.0)];
        let ok = !fixed[i] && net.may_move(pos[i], [x + q[0], y + q[1]]);
        to.push(q);
        much.push(if ok { 1.0 } else { 0.0 });
    }
    for _k in 0..6 {
        for i in 0..pos.len() {
            for a in 0..arms[i].len() {
                much[i] = much[i].min(much[arms[i][a] as usize] + 0.18);
            }
        }
    }
    for i in 0..pos.len() {
        let q = [pos[i][0] + to[i][0] * much[i], pos[i][1] + to[i][1] * much[i]];
        if net.may_move(pos[i], q) && past(&leads[i], pos[i], q) {
            pos[i] = q;
        }
    }
}

const ROOM: f64 = 420.0; // from the bend before a gate to any other road

// A road that leaves a gate one way and is wanted another gets a proper bend there: from its first point an arc along `out`, the way out of
// the gate, then straight to one of its later points where it can go on without a corner. The widest arc the land has room for; none, and the
// road stays as it is. `near`: the other roads there; `joins`: the road ends on one of them, where it may come in at any angle.
fn approach(net: &Net, pts: &mut Vec<[f64; 2]>, out: [f64; 2], cls: i32, near: &Vec<([f64; 2], [f64; 2])>, joins: bool) -> bool {
    let n = pts.len();
    if n < 2 {
        return false;
    }
    let p0 = pts[0];
    let u = way(p0, pts[1]);
    if u.0 * out[0] + u.1 * out[1] > 0.92 {
        return false;
    }
    let wide = if cls == HIGHWAY { 1500.0 } else if cls == COUNTRY { 1200.0 } else if cls == RURAL { 950.0 } else { 700.0 };
    let shares = [1.0, 0.75, 0.55, 0.42, 0.33];
    for s in 0..shares.len() {
        let r = wide * shares[s];
        let mut best = 1.0e12;
        let mut line: Vec<[f64; 2]> = Vec::new();
        let mut upto = 0;
        for turn in 0..2 {
            let side = if turn == 0 { 1.0 } else { -1.0 };
            let c = [p0[0] - out[1] * side * r, p0[1] + out[0] * side * r];
            let from = js_atan2(p0[1] - c[1], p0[0] - c[0]);
            let mut gone = 0.0; // along the old road to its point j
            for j in 1..(if joins { n } else { n - 1 }).min(12) {
                gone += way(pts[j - 1], pts[j]).2;
                let t = pts[j];
                let v = way(c, t);
                if v.2 < r * 1.05 {
                    continue;
                }
                // where the straight line to t leaves the arc
                let far = (v.2 * v.2 - r * r).sqrt();
                let to = js_atan2(v.1, v.0) - side * js_atan2(far, r);
                let mut a = side * (to - from);
                while a < 0.0 {
                    a += 6.283185307179586;
                }
                while a >= 6.283185307179586 {
                    a -= 6.283185307179586;
                }
                if a > 4.4 {
                    continue;
                }
                let off = [c[0] + r * cos64(from + side * a), c[1] + r * sin64(from + side * a)];
                let l = way(off, t);
                if j + 1 < n {
                    let next = way(t, pts[j + 1]);
                    if l.2 > 1.0 && l.0 * next.0 + l.1 * next.1 < 0.86 {
                        continue;
                    }
                } else if l.2 < 300.0 {
                    continue;
                }
                let long = a * r + l.2 - gone;
                if long >= best {
                    continue;
                }
                let mut q: Vec<[f64; 2]> = vec![p0];
                let m = (a * r / 300.0).ceil().max(1.0) as i32;
                for k in 1..m + 1 {
                    let w = from + side * a * (k as f64) / (m as f64);
                    q.push([c[0] + r * cos64(w), c[1] + r * sin64(w)]);
                }
                if l.2 < 250.0 && q.len() > 2 {
                    q.pop(); // (no two points of a curve next to each other)
                }
                let m = (l.2 / 450.0).ceil().max(1.0) as i32;
                for k in 1..m {
                    let w = (k as f64) / (m as f64);
                    q.push([off[0] + (t[0] - off[0]) * w, off[1] + (t[1] - off[1]) * w]);
                }
                let mut ok = true;
                for k in 1..q.len() {
                    let cost = net.cost[net.cell(q[k][0], q[k][1])];
                    ok = ok && cost >= 0.0 && cost < WATER;
                    if j + 1 == n && way(q[k], t).2 < ROOM * 1.4 {
                        continue;
                    }
                    for e in 0..near.len() {
                        if !ok {
                            break;
                        }
                        // (a link is under 2000 long)
                        if (near[e].0[0] - q[k][0]).abs().max((near[e].0[1] - q[k][1]).abs()) > ROOM + 2000.0 {
                            continue;
                        }
                        ok = seg_dist(q[k][0], q[k][1], near[e].0[0], near[e].0[1], near[e].1[0], near[e].1[1]) > ROOM;
                    }
                    if !ok {
                        break;
                    }
                }
                if ok {
                    best = long;
                    line = q;
                    upto = j;
                }
            }
        }
        if upto > 0 {
            for k in upto..n {
                line.push(pts[k]);
            }
            *pts = line;
            return true;
        }
    }
    false
}

// The graph of the cells drawn taut and cut into roads.
fn draw(net: &mut Net, p: &Vec<Place>, goals: &Vec<Goal>, ends: &Vec<(u32, usize)>) -> (Vec<Road>, Vec<Entry>) {
    let mut id = vec![NONE; net.links.len()];
    let mut cells: Vec<u32> = Vec::new();
    for k in 0..net.links.len() {
        if net.links[k] != 0 {
            id[k] = cells.len() as u32;
            cells.push(k as u32);
        }
    }
    let mut pos: Vec<[f64; 2]> = Vec::new();
    let mut fixed = vec![false; cells.len()];
    for i in 0..cells.len() {
        let q = net.at(cells[i] as usize);
        pos.push([q.0, q.1]);
    }
    // a road's end: straight out of a town's gate, an airfield's or a site's
    let mut lead: Vec<(u32, [f64; 2])> = Vec::new();
    let mut entries: Vec<Entry> = Vec::new();
    for i in 0..p.len() {
        for g in 0..p[i].gates.len() {
            let c = id[p[i].gates[g] as usize] as usize;
            let (vx, vy) = (pos[c][0] - p[i].x, pos[c][1] - p[i].y);
            let l = (vx * vx + vy * vy).sqrt();
            let (ux, uy) = (vx / l, vy / l);
            pos[c] = [p[i].x + ux * (p[i].r + RING), p[i].y + uy * (p[i].r + RING)];
            fixed[c] = true;
            let e = [p[i].x + ux * p[i].r, p[i].y + uy * p[i].r];
            lead.push((c as u32, e));
            entries.push(Entry { tx: p[i].town.tx, ty: p[i].town.ty, x: e[0], y: e[1], dx: -ux, dy: -uy, cls: class_of(net.cls[p[i].gates[g] as usize]) });
        }
    }
    for i in 0..ends.len() {
        let g = goals[ends[i].1];
        let c = id[ends[i].0 as usize] as usize;
        let out = ((pos[c][0] - g.x) * g.dx + (pos[c][1] - g.y) * g.dy).max(CELL * 0.6);
        if !fixed[c] {
            pos[c] = [g.x + g.dx * out, g.y + g.dy * out];
            fixed[c] = true;
        }
        lead.push((c as u32, [g.x - g.dx * g.inn, g.y - g.dy * g.inn]));
    }
    let mut arms: Vec<Vec<u32>> = Vec::new();
    for i in 0..cells.len() {
        let mut a = Vec::new();
        for d in 0..8 {
            if net.links[cells[i] as usize] & (1 << d) != 0 {
                a.push(id[net.step(cells[i] as usize, d)]);
            }
        }
        arms.push(a);
    }
    // (what the ground is like round a gate: `approach` asks)
    for i in 0..cells.len() {
        if fixed[i] && arms[i].len() == 1 {
            for b in -5..6 {
                for a in -5..6 {
                    let k = cells[i] as i64 + b * net.n + a;
                    if k >= 0 && k < net.n * net.n {
                        net.price(k as usize);
                    }
                }
            }
        }
    }
    let net: &Net = net;
    // the ways into gates near each point (it moves some hundred units at most)
    let mut leads: Vec<Vec<([f64; 2], [f64; 2])>> = vec![Vec::new(); cells.len()];
    for l in 0..lead.len() {
        let c = lead[l].0 as usize;
        let (p, q) = (lead[l].1, pos[c]);
        let m = ((ROOM + 2600.0) / CELL) as i64;
        for b in -m..m + 1 {
            for a in -m..m + 1 {
                let k = cells[c] as i64 + b * net.n + a;
                if k >= 0 && k < net.n * net.n && id[k as usize] != NONE && id[k as usize] as usize != c {
                    leads[id[k as usize] as usize].push((p, q));
                }
            }
        }
    }
    relax(net, &cells, &arms, &fixed, &leads, &mut pos, RELAX);
    swing(net, &arms, &fixed, &leads, &mut pos);
    relax(net, &cells, &arms, &fixed, &leads, &mut pos, 3);
    // the roads from junction to junction; one ends too where its class changes
    let stop = |i: usize| -> bool {
        if arms[i].len() != 2 || fixed[i] {
            return true;
        }
        let c = net.cls[cells[i] as usize];
        net.cls[cells[arms[i][0] as usize] as usize] < c && net.cls[cells[arms[i][1] as usize] as usize] == c || net.cls[cells[arms[i][1] as usize] as usize] < c && net.cls[cells[arms[i][0] as usize] as usize] == c
    };
    // what lies beyond a road's end at point i when it goes on there as another road: they share a direction, so there is no corner
    let on = |i: usize, from: usize| -> Option<[f64; 2]> {
        if fixed[i] {
            // a gate: the greatest road there goes on into its lead
            for a in 0..arms[i].len() {
                if net.cls[cells[arms[i][a] as usize] as usize] > net.cls[cells[from] as usize] {
                    return None;
                }
            }
            for l in 0..lead.len() {
                if lead[l].0 as usize == i {
                    return Some(lead[l].1);
                }
            }
            return None;
        }
        match through(net, &cells, &arms, &pos, i) {
            Some((a, b)) if a == from => Some(pos[b]),
            Some((a, b)) if b == from => Some(pos[a]),
            _ => None,
        }
    };
    let out_of = |i: usize| -> Option<[f64; 2]> {
        if !fixed[i] || arms[i].len() != 1 {
            return None;
        }
        for l in 0..lead.len() {
            if lead[l].0 as usize == i {
                let w = way(lead[l].1, pos[i]);
                return Some([w.0, w.1]);
            }
        }
        None
    };
    let mut bends: Vec<([f64; 2], [f64; 2])> = Vec::new(); // the bends before gates so far
    let mut roads: Vec<Road> = Vec::new();
    for i in 0..cells.len() {
        if !stop(i) {
            continue;
        }
        for a in 0..arms[i].len() {
            let mut line = vec![i];
            let mut from = i;
            let mut at = arms[i][a] as usize;
            loop {
                line.push(at);
                if stop(at) {
                    break;
                }
                let to = if arms[at][0] as usize == from { arms[at][1] } else { arms[at][0] } as usize;
                from = at;
                at = to;
            }
            // from its lower end; a loop from its lower side
            if at < i || (at == i && line[1] > line[line.len() - 2]) {
                continue;
            }
            let mut c = net.cls[cells[line[0]] as usize].min(net.cls[cells[line[line.len() - 1]] as usize]);
            if line.len() > 2 {
                c = net.cls[cells[line[1]] as usize];
            }
            let mut pts: Vec<[f64; 2]> = Vec::new();
            for q in 0..line.len() {
                pts.push(pos[line[q]]);
            }
            let ends = (on(i, line[1]), on(at, line[line.len() - 2]));
            for e in 0..2 {
                let o = match out_of(if e == 0 { i } else { at }) {
                    Some(o) => o,
                    None => continue,
                };
                if e == 1 {
                    pts.reverse();
                    line.reverse();
                }
                // the other roads about: the links between cells that are not both of this one
                let x = pts[0];
                let mut near: Vec<([f64; 2], [f64; 2])> = Vec::new();
                for q in 0..cells.len() {
                    if (pos[q][0] - x[0]).abs().max((pos[q][1] - x[1]).abs()) > 6000.0 {
                        continue;
                    }
                    for b in 0..arms[q].len() {
                        let w = arms[q][b] as usize;
                        if w > q && !(line.contains(&q) && line.contains(&w)) {
                            near.push((pos[q], pos[w]));
                        }
                    }
                }
                for q in 0..lead.len() {
                    if lead[q].0 as usize != line[0] && (lead[q].1[0] - x[0]).abs().max((lead[q].1[1] - x[1]).abs()) < 6000.0 {
                        near.push((lead[q].1, pos[lead[q].0 as usize]));
                    }
                }
                for q in 0..bends.len() {
                    if (bends[q].0[0] - x[0]).abs().max((bends[q].0[1] - x[1]).abs()) < 6000.0 {
                        near.push(bends[q]);
                    }
                }
                let far = line[line.len() - 1];
                if approach(net, &mut pts, o, class_of(c), &near, arms[far].len() > 2 && !fixed[far]) {
                    for q in 1..pts.len().min(40) {
                        bends.push((pts[q - 1], pts[q]));
                    }
                }
                if e == 1 {
                    pts.reverse();
                    line.reverse();
                }
            }
            roads.push(Road { cls: class_of(c), pts: curve(&pts, ends.0, ends.1), a: i as u32, b: at as u32 });
        }
    }
    for i in 0..lead.len() {
        let c = lead[i].0 as usize;
        roads.push(Road { cls: class_of(net.cls[cells[c] as usize]), pts: curve(&vec![lead[i].1, pos[c]], None, None), a: NONE, b: c as u32 });
    }
    (roads, entries)
}

fn class_of(rank: u8) -> i32 {
    if rank == 4 {
        return HIGHWAY;
    }
    if rank == 3 {
        return COUNTRY;
    }
    if rank == 2 {
        return RURAL;
    }
    DIRT
}

pub const PIECE: f64 = 330.0;

// A smooth line through the points (Catmull-Rom), in pieces of about PIECE. `before`, `after`: the points beyond its ends, if it goes on.
fn curve(p: &Vec<[f64; 2]>, before: Option<[f64; 2]>, after: Option<[f64; 2]>) -> Vec<[f64; 2]> {
    let n = p.len();
    let mut out = vec![p[0]];
    for i in 0..n - 1 {
        let a = if i == 0 { before.unwrap_or(p[0]) } else { p[i - 1] };
        let b = p[i];
        let c = p[i + 1];
        let d = if i + 2 < n { p[i + 2] } else { after.unwrap_or(p[n - 1]) };
        let l = ((c[0] - b[0]) * (c[0] - b[0]) + (c[1] - b[1]) * (c[1] - b[1])).sqrt();
        let m = (l / PIECE).ceil().max(1.0) as i32;
        for k in 1..m + 1 {
            if k == m {
                out.push(c); // exactly: roads that meet share the point
                break;
            }
            let t = (k as f64) / (m as f64);
            let mut q = [0.0; 2];
            for e in 0..2 {
                q[e] = 0.5 * (2.0 * b[e] + (c[e] - a[e]) * t + (2.0 * a[e] - 5.0 * b[e] + 4.0 * c[e] - d[e]) * t * t + (3.0 * b[e] - a[e] - 3.0 * c[e] + d[e]) * t * t * t);
            }
            out.push(q);
        }
    }
    out
}

// Which airfields an island keeps, of those with no hill in the climb-out: the one nearest to the start, one on each small island, and of the others the ones farthest from any
// kept, as long as they are FIELD_GAP apart and there are not FIELDS of them.
pub const FIELDS: usize = 4;
const FIELD_GAP: f64 = 170_000.0; // 5.1 km

pub fn keep_fields(seed: &Seed, all: &Vec<Airfield>) -> Vec<Airfield> {
    let mut out: Vec<Airfield> = Vec::new();
    let mut rest: Vec<Airfield> = Vec::new();
    let mut rises: Vec<f64> = Vec::new();
    let mut least: f64 = 1.0e18;
    for i in 0..all.len() {
        rises.push(all[i].rise(seed));
        if main_dist(seed.sh, seed.island, all[i].cx, all[i].cy) > 0.0 {
            least = least.min(rises[i]);
        }
    }
    for i in 0..all.len() {
        // (where each has one, the one with the lowest)
        if main_dist(seed.sh, seed.island, all[i].cx, all[i].cy) > 0.0 && rises[i] <= least.max(0.0) {
            rest.push(all[i]);
        }
    }
    let mut from: Vec<[f64; 2]> = vec![[0.0, 0.0]];
    while rest.len() > 0 && out.len() < FIELDS {
        let mut best = 0;
        let mut far = -1.0e18;
        for i in 0..rest.len() {
            let mut d = 1.0e18;
            for k in 0..from.len() {
                let (x, y) = (rest[i].cx - from[k][0], rest[i].cy - from[k][1]);
                d = (x * x + y * y).sqrt().min(d);
            }
            if out.len() == 0 {
                d = -d; // the first is the nearest to the start
            }
            if d > far {
                far = d;
                best = i;
            }
        }
        if out.len() > 0 && far < FIELD_GAP {
            break;
        }
        if out.len() == 0 {
            from.clear();
        }
        from.push([rest[best].cx, rest[best].cy]);
        out.push(rest[best]);
        rest.remove(best);
    }
    // a small island keeps the one nearest to its middle
    let lands = isles(seed);
    for k in 1..lands.len() {
        let mut best = 1.0e18;
        let mut found = all.len();
        for i in 0..all.len() {
            let d = (all[i].cx - lands[k].x) * (all[i].cx - lands[k].x) + (all[i].cy - lands[k].y) * (all[i].cy - lands[k].y);
            if d < best && lands[k].shore(seed, all[i].cx, all[i].cy) > 0.0 {
                best = d;
                found = i;
            }
        }
        if found < all.len() {
            out.push(all[found]);
        }
    }
    out
}
