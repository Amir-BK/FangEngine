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
// A pure function of the seed: ties go to the lower cell, and only sqrt, floor and the noise of noise.rs are used.

use crate::airfield::Airfield;
use crate::basins::land;
use crate::hash::Seed;
use crate::island::{main_dist, shore_on_ray};
use crate::islerivers::{Heap, IsleRivers};
use crate::noise::vnoise_t;
use crate::organic::rpad_distance;
use crate::organic_streets::{COUNTRY, DIRT, HIGHWAY, RURAL};
use crate::outposts::{Site, BASE, LAB, MEMORIAL, NUCLEAR, PRISON};
use crate::water::{cos64, sin64};
use crate::roads::{organic_radius, Town, HAMLET, OMT_F, TOWN};

pub const CELL: f64 = 600.0;
const SHORE: f64 = 1900.0; // a road keeps this far from the sea
const LAKE_BANK: f64 = 450.0;
const RIVER_BANK: f64 = 120.0;
const FENCE: f64 = 700.0; // round an airfield's pads
const YARD: f64 = 330.0; // round a site's square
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

// The end of a road at an airfield or a site: the gate, and the way out of it.
#[derive(Clone, Copy)]
pub struct Goal {
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub dy: f64,
    pub cls: i32,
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

pub struct IsleRoads {
    pub roads: Vec<Road>,
    pub entries: Vec<Entry>,
    pub cut_off: Vec<[f64; 2]>, // towns no road could reach
    pub joined: usize,  // roads made only so that nothing is cut off
}

struct Net<'a> {
    seed: &'a Seed,
    n: i64,
    from: f64, // the first cell's middle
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
    fn new(seed: &'a Seed) -> Net<'a> {
        // as far as the land reaches: here and there beyond the island's nominal radius
        let mut far = seed.island as f64;
        for i in 0..96 {
            let a = (i as f64) * 0.06544984694978735;
            far = far.max(shore_on_ray(seed, cos64(a), sin64(a)));
        }
        let q = (far / CELL).ceil() as i64 + 2;
        let n = 2 * q + 1;
        let k = (n * n) as usize;
        Net { seed: seed, n: n, from: -(q as f64) * CELL, cost: vec![-1.0; k], h: vec![0.0; k], stamp: vec![0; k], links: vec![0; k], cls: vec![0; k], beside: vec![false; k], ring: vec![0; k], g: vec![0.0; k], back: vec![0; k], seen: vec![0; k], done: vec![0; k], search: 0, heap: Heap { v: Vec::new() } }
    }

    fn at(&self, k: usize) -> (f64, f64) {
        (self.from + ((k as i64 % self.n) as f64) * CELL, self.from + ((k as i64 / self.n) as f64) * CELL)
    }

    fn cell(&self, x: f64, y: f64) -> usize {
        let a = (((x - self.from) / CELL + 0.5).floor() as i64).max(1).min(self.n - 2);
        let b = (((y - self.from) / CELL + 0.5).floor() as i64).max(1).min(self.n - 2);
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
        let c = if self.stamp[k] == 1 || main_dist(self.seed.sh, self.seed.island, x, y) < SHORE {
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
    let ranks = [(TOWN, 4u8), (TOWN - 1, 3u8)];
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
fn doors(net: &Net, p: &Place, id: usize) -> Vec<(u32, f32)> {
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
            if free {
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

// The way from a gate to the nearest road (or, `town`, to a town that is not joined to the start of the search).
fn to_road(net: &mut Net, k: usize) -> Option<Vec<u32>> {
    net.begin();
    net.open(k, 0.0, 255, 0.0);
    while let Some(c) = net.next() {
        if net.links[c] != 0 && c != k {
            return Some(net.path(c));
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

// A road's class by what it joins.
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
    Goal { x: s.x, y: s.y + s.half, dx: 0.0, dy: 1.0, cls: cls }
}

// An airfield's gate: beside the hangar, on the far side of the apron from the runway.
pub fn field_goal(a: &Airfield) -> Goal {
    let ap = a.apron();
    let side = if ap[1] > 0.0 { 1.0 } else { -1.0 };
    let v = ap[1] + side * (ap[3] + FENCE_OUT);
    let (x, y) = a.world(ap[0] - a.end * 1500.0, v);
    Goal { x: x, y: y, dx: -a.dy * side, dy: a.dx * side, cls: COUNTRY }
}

pub const FENCE_OUT: f64 = 260.0; // from the edge of the surfaces to the fence

impl IsleRoads {
    pub fn build(seed: &Seed, water: &IsleRivers, towns: &Vec<Town>, fields: &Vec<Airfield>, sites: &Vec<Site>) -> IsleRoads {
        let mut net = Net::new(seed);
        // what no road goes through
        let mut p: Vec<Place> = Vec::new();
        for i in 0..towns.len() {
            let t = towns[i];
            let x = (t.cx as f64) * OMT_F;
            let y = (t.cy as f64) * OMT_F;
            if main_dist(seed.sh, seed.island, x, y) > 0.0 {
                p.push(Place { town: t, x: x, y: y, r: organic_radius(&t), gates: Vec::new() });
            }
        }
        for q in 0..water.pools.len() {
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
            let s = water.segs[q];
            let l = ((s.b[0] - s.a[0]) * (s.b[0] - s.a[0]) + (s.b[1] - s.a[1]) * (s.b[1] - s.a[1])).sqrt();
            let n = (l / 200.0).ceil().max(1.0);
            for i in 0..(n as i32 + 1) {
                let t = (i as f64) / n;
                net.mark(s.a[0] + (s.b[0] - s.a[0]) * t, s.a[1] + (s.b[1] - s.a[1]) * t, (s.ha.max(s.hb) + RIVER_BANK).max(CELL * 0.72), 2);
            }
        }
        for k in 0..net.stamp.len() {
            let (x, y) = net.at(k);
            for i in 0..fields.len() {
                let f = &fields[i];
                if (f.cx - x).abs().max((f.cy - y).abs()) < 16000.0 {
                    let pads = f.pads();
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
                let s = doors(&net, &p[i], i);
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
                    let s = doors(&net, &p[r - 1], r - 1);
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
        // the airfields and the sites
        let mut goals: Vec<Goal> = Vec::new();
        for i in 0..fields.len() {
            goals.push(field_goal(&fields[i]));
        }
        for i in 0..sites.len() {
            goals.push(site_goal(&sites[i]));
        }
        goals.sort_by(|u, v| rank(v.cls).cmp(&rank(u.cls)));
        let mut ends: Vec<(u32, usize)> = Vec::new();
        for i in 0..goals.len() {
            let g = goals[i];
            if main_dist(seed.sh, seed.island, g.x, g.y) <= 0.0 {
                continue;
            }
            // the first free cell straight out of the gate
            let mut k = net.cell(g.x + g.dx * CELL, g.y + g.dy * CELL);
            for q in 0..5 {
                if net.price(k) < NO {
                    break;
                }
                k = net.cell(g.x + g.dx * CELL * (2.0 + 0.5 * q as f64), g.y + g.dy * CELL * (2.0 + 0.5 * q as f64));
            }
            if net.price(k) >= NO {
                continue;
            }
            if net.links[k] != 0 {
                ends.push((k as u32, i));
                continue;
            }
            if let Some(path) = to_road(&mut net, k) {
                net.lay(&path, g.cls);
                ends.push((k as u32, i));
            }
        }
        draw(&net, &p, &goals, &ends, cut_off, joined)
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
        }
    }
}

const RELAX: i32 = 26;
const SWING: f64 = 700.0;
const SWING_WAVE: f64 = 4200.0;

// Each point goes half way to the middle of its two neighbours, a junction's to that of the two that run straightest through it.
fn relax(net: &Net, cells: &Vec<u32>, arms: &Vec<Vec<u32>>, fixed: &Vec<bool>, pos: &mut Vec<[f64; 2]>, times: i32) {
    for _k in 0..times {
        let old = pos.clone();
        for i in 0..cells.len() {
            if fixed[i] || arms[i].len() < 2 {
                continue;
            }
            let mut best = 2.0;
            let mut m = old[i];
            for a in 0..arms[i].len() {
                for b in a + 1..arms[i].len() {
                    let u = old[arms[i][a] as usize];
                    let v = old[arms[i][b] as usize];
                    let (ux, uy) = (u[0] - old[i][0], u[1] - old[i][1]);
                    let (vx, vy) = (v[0] - old[i][0], v[1] - old[i][1]);
                    let l = ((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt().max(1.0);
                    let c = (ux * vx + uy * vy) / l;
                    if c < best {
                        best = c;
                        m = [(u[0] + v[0]) * 0.5, (u[1] + v[1]) * 0.5];
                    }
                }
            }
            let q = [(old[i][0] + m[0]) * 0.5, (old[i][1] + m[1]) * 0.5];
            if net.may_move(old[i], q) {
                pos[i] = q;
            }
        }
    }
}

// Swings the roads from side to side by a slow noise, junctions and all, so that there are no long straights; less and less towards what
// is fixed and where the land does not allow it.
fn swing(net: &Net, arms: &Vec<Vec<u32>>, fixed: &Vec<bool>, pos: &mut Vec<[f64; 2]>) {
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
        if net.may_move(pos[i], q) {
            pos[i] = q;
        }
    }
}

// The graph of the cells drawn taut and cut into roads.
fn draw(net: &Net, p: &Vec<Place>, goals: &Vec<Goal>, ends: &Vec<(u32, usize)>, cut_off: Vec<[f64; 2]>, joined: usize) -> IsleRoads {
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
        lead.push((c as u32, [g.x, g.y]));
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
    relax(net, &cells, &arms, &fixed, &mut pos, RELAX);
    swing(net, &arms, &fixed, &mut pos);
    relax(net, &cells, &arms, &fixed, &mut pos, 3);
    // the roads from junction to junction; one ends too where its class changes
    let stop = |i: usize| -> bool {
        if arms[i].len() != 2 || fixed[i] {
            return true;
        }
        let c = net.cls[cells[i] as usize];
        net.cls[cells[arms[i][0] as usize] as usize] < c && net.cls[cells[arms[i][1] as usize] as usize] == c || net.cls[cells[arms[i][1] as usize] as usize] < c && net.cls[cells[arms[i][0] as usize] as usize] == c
    };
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
            roads.push(Road { cls: class_of(c), pts: curve(&pts), a: i as u32, b: at as u32 });
        }
    }
    for i in 0..lead.len() {
        let c = lead[i].0 as usize;
        roads.push(Road { cls: class_of(net.cls[cells[c] as usize]), pts: vec![lead[i].1, pos[c]], a: NONE, b: c as u32 });
    }
    IsleRoads { roads: roads, entries: entries, cut_off: cut_off, joined: joined }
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

// A smooth line through the points (Catmull-Rom), in pieces of about PIECE.
fn curve(p: &Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    let n = p.len();
    let mut out = vec![p[0]];
    for i in 0..n - 1 {
        let a = p[if i == 0 { 0 } else { i - 1 }];
        let b = p[i];
        let c = p[i + 1];
        let d = p[if i + 2 < n { i + 2 } else { n - 1 }];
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

// Which airfields an island keeps: the one nearest to the start, those on the small islands, and of the others the ones farthest from any
// kept, as long as they are FIELD_GAP apart and there are not FIELDS of them.
pub const FIELDS: usize = 4;
const FIELD_GAP: f64 = 170_000.0; // 5.1 km

pub fn keep_fields(seed: &Seed, all: &Vec<Airfield>) -> Vec<Airfield> {
    let mut out: Vec<Airfield> = Vec::new();
    let mut rest: Vec<Airfield> = Vec::new();
    for i in 0..all.len() {
        if main_dist(seed.sh, seed.island, all[i].cx, all[i].cy) > 0.0 {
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
    for i in 0..all.len() {
        if main_dist(seed.sh, seed.island, all[i].cx, all[i].cy) <= 0.0 {
            out.push(all[i]);
        }
    }
    out
}
