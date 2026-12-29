// worldgen::signs - what stands beside an island's roads to say where they go (isleroads.rs, Seed::laid): a sign before every gate of a
// town, a signpost at every junction of three or more roads, warnings before the compounds, and posts every kilometre of highway.
//
// All of it is listed once, when the roads are laid, and kept by tile, so that a chunk finds its signs without a search. Where a sign
// stands is decided here, meshes and lettering are worldlib's (roadsigns.rs, townsign.rs), which share the sizes below. A sign stands off
// every road, out of the water, off the lots, runways and compounds and clear of the signs before it. Signposts are placed first, then
// warnings, town signs and kilometre posts.
//
// What a signpost says: each of its plates is for one road out of the junction, and names what lies nearest along that road without
// coming back through the junction: a town, or a landmark's gate if one comes first. A highway's plate also names the large town that way
// (roads::with_large), or without one the nearest town of the first class, if the first line is not one. Distances are by road, to the gate. A town joins its own gates, in a straight line.

use crate::airfield::Airfield;
use crate::hash::Seed;
use crate::island::coast_dist;
use crate::islerivers::{Heap, IsleRivers};
use crate::isleroads::{field_goal, site_goal, surface, IsleRoads};
use crate::organic::{band_of, half_of, rect_seg, rects_overlap, rpad_distance, OPiece};
use crate::organic_streets::HIGHWAY;
use crate::outposts::{BASE, LAB, MEMORIAL, NUCLEAR, PRISON};
use crate::places::{FERRY, FERRY_ISLE, FISHERS, PORT, TOWER};
use crate::roads::{is_large, organic_radius, town_at, TOWN};
use crate::townname::town_name;
use crate::water::{cos64, sin64};

pub const GATE: u8 = 0; // before a town, facing who arrives
pub const POST: u8 = 1; // the signpost of a junction
pub const WARN: u8 = 2; // before a compound's gate; `num` is the site's kind
pub const KM: u8 = 3; // `num` is the kilometre

// What a plate names: a town, or a landmark (a site's kind, outposts.rs).
pub const TO_TOWN: u8 = 0;
pub const TO_AIRFIELD: u8 = 1;

pub const KILOMETRE: f64 = 33_333.333; // units
pub const PLATES: usize = 8; // a junction has no more ways out
pub const PLATE_FOOT: f64 = 78.0; // the lowest plate of a signpost, above the ground: cars pass under
pub const PLATE_GAP: f64 = 3.0;
pub const LINE_H: f64 = 24.0; // a plate of one line, and each further line
pub const MORE_H: f64 = 20.0;
pub const TIP: f64 = 16.0; // the arrow's point
pub const CELL_H: f64 = 14.0; // the letters' height
pub const WARN_HW: f64 = 62.0; // half the warning plate
pub const KM_HW: f64 = 13.0;
pub const POST_R: f64 = 3.0; // a signpost's post: the plates begin at its side

const STREET_END: f64 = 265.0; // so far from a town's gate no street of the town reaches (its widest, with the pavement)
const CLEARING: f64 = 250.0; // from a road's middle: no tree grows nearer (scatter.rs's ROAD_CLEAR)
// How far before its gate a warning may stand, the best first: about 300.
const WARN_AT: [f64; 9] = [300.0, 270.0, 330.0, 240.0, 360.0, 220.0, 380.0, 200.0, 400.0];
// And a town's sign: farther out too, past a junction that lies 420 before the gate.
const GATE_AT: [f64; 14] = [300.0, 270.0, 330.0, 240.0, 360.0, 220.0, 380.0, 200.0, 400.0, 520.0, 580.0, 640.0, 700.0, 760.0];
const NONE: u32 = 0xffff_ffff;
const TILE: f64 = 4000.0;

#[derive(Clone, Copy)]
pub struct Place {
    pub to: u8,
    pub tx: i32, // the town's region, or the site's tile
    pub ty: i32,
    pub dist: f64,
}

#[derive(Clone, Copy)]
pub struct Plate {
    pub dx: f64, // the way it points
    pub dy: f64,
    pub first: Place,
    pub more: bool, // a second line: the next town of the first class, on a highway
    pub second: Place,
    pub len: f64, // of the arrow, its point with it (plate_length: kept, as a town's name takes a while to make)
}

#[derive(Clone, Copy)]
pub struct Sign {
    pub kind: u8,
    pub x: f64,
    pub y: f64,
    pub dx: f64, // the way of who reads its front (signposts: none)
    pub dy: f64,
    pub tx: i32, // GATE: the town
    pub ty: i32,
    pub num: u32,
    pub half: f64, // half the plate of a sign with one (not a signpost)
    pub jx: f64, // POST: the junction it belongs to
    pub jy: f64,
    pub n: usize,
    pub plates: [Plate; PLATES],
}

// A junction or a gate that has no sign, and why.
pub const NO_ROOM: u8 = 0;
pub const NOTHING_TO_NAME: u8 = 1;
pub const NO_ROAD: u8 = 2;

#[derive(Clone, Copy)]
pub struct Skipped {
    pub kind: u8,
    pub x: f64,
    pub y: f64,
    pub why: u8,
}

#[derive(Clone)]
pub struct Signs {
    pub sh: u32,
    pub island: u32,
    pub list: Vec<Sign>,
    pub skipped: Vec<Skipped>,
    n: i64, // tiles each way
    start: Vec<u32>,
    items: Vec<u32>,
}

// The words for a landmark, in townname's letters (cyrillic.rs draws them).
pub fn words(to: u8) -> &'static [u8] {
    if to == NUCLEAR {
        return &[3, 32, 20];
    }
    if to == LAB {
        return &[14, 3, 4, 17, 19, 3, 21, 17, 19, 11, 34];
    }
    if to == PRISON {
        return &[21, 33, 19, 31, 15, 3];
    }
    if to == BASE {
        return &[5, 17, 8, 16, 16, 3, 34, 1, 26, 3, 20, 21, 31];
    }
    if to == MEMORIAL {
        return &[15, 8, 15, 17, 19, 11, 3, 14];
    }
    if to == TOWER {
        return &[19, 3, 7, 11, 17];
    }
    if to == PORT {
        return &[18, 17, 19, 21];
    }
    if to == FISHERS {
        return &[18, 19, 11, 26, 3, 14];
    }
    if to == FERRY || to == FERRY_ISLE {
        return &[18, 3, 19, 17, 15];
    }
    &[3, 32, 19, 17, 7, 19, 17, 15] // an airfield
}

// Figures, from 35 on in cyrillic.rs; then the point.
pub const DIGIT: u8 = 35;
pub const POINT: u8 = 45;

pub fn number(v: u32, out: &mut [u8; 8]) -> usize {
    let mut n = 1;
    let mut q = v / 10;
    while q > 0 && n < 8 {
        n += 1;
        q /= 10;
    }
    let mut r = v;
    for i in 0..n {
        out[n - 1 - i] = DIGIT + (r % 10) as u8;
        r /= 10;
    }
    n
}

// A distance as a plate says it: whole kilometres, tenths below one.
pub fn distance(d: f64, out: &mut [u8; 8]) -> usize {
    let tenths = ((d / KILOMETRE * 10.0 + 0.5).floor() as u32).max(1);
    if tenths < 10 {
        out[0] = DIGIT;
        out[1] = POINT;
        out[2] = DIGIT + tenths as u8;
        return 3;
    }
    number((d / KILOMETRE + 0.5).floor() as u32, out)
}

// The width of `n` letters of height `h` (cyrillic::add_text).
pub fn text_width(n: usize, h: f64) -> f64 {
    (n as f64) * 0.75 * h - 0.19 * h
}

// The width of a town's entrance sign (townsign.rs).
pub fn town_width(letters: usize) -> f64 {
    (20.0 + (letters as f64) * 11.2).max(78.0).min(156.0)
}

fn line_width(seed: &Seed, p: &Place) -> f64 {
    let letters = if p.to == TO_TOWN { town_name(seed, p.tx, p.ty).len } else { words(p.to).len() };
    let mut d = [0u8; 8];
    let m = distance(p.dist, &mut d);
    text_width(letters, CELL_H) + text_width(m, CELL_H) + 30.0
}

// The length of an arrow plate, its point with it.
pub fn plate_length(seed: &Seed, p: &Plate) -> f64 {
    let mut w = line_width(seed, &p.first);
    if p.more {
        w = w.max(line_width(seed, &p.second));
    }
    w.max(80.0).min(200.0) + TIP
}

pub fn plate_height(p: &Plate) -> f64 {
    if p.more { LINE_H + MORE_H } else { LINE_H }
}

// The rectangles [x, y, ux, uy, hu, hv] a sign takes up: true, one that reaches the ground; false, a plate overhead.
pub fn footprint(s: &Sign, out: &mut Vec<([f64; 6], bool)>) {
    out.clear();
    if s.kind == POST {
        out.push(([s.x, s.y, 1.0, 0.0, 5.0, 5.0], true));
        for i in 0..s.n {
            let p = &s.plates[i];
            let half = p.len * 0.5;
            let c = half + POST_R;
            out.push(([s.x + p.dx * c, s.y + p.dy * c, p.dx, p.dy, half, 4.0], false));
        }
        return;
    }
    out.push(([s.x, s.y, -s.dy, s.dx, s.half, 6.0], true));
}

// ---------------------------------------------------------------- the roads as a graph

#[derive(Clone, Copy)]
struct Edge {
    u: u32,
    v: u32,
    len: f64,
    road: u32, // NONE: through a town, from gate to gate
}

// What a node is, if a road ends there.
#[derive(Clone, Copy)]
struct End {
    what: u8, // 0 a junction, 1 a town's gate, 2 a landmark's, 3 another end
    to: u8,
    tx: i32,
    ty: i32,
    class: i32,
}

struct Graph {
    at: Vec<[f64; 2]>,
    ends: Vec<End>,
    edges: Vec<Edge>,
    arms: Vec<Vec<u32>>, // the edges at each node
    dist: Vec<f64>,
    seen: Vec<u32>,
    search: u32,
    heap: Heap,
}

fn length(pts: &Vec<[f64; 2]>) -> f64 {
    let mut s = 0.0;
    for i in 1..pts.len() {
        let (dx, dy) = (pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]);
        s += (dx * dx + dy * dy).sqrt();
    }
    s
}

// The point `s` along a road from one of its ends, and the way there, away from that end.
fn along(pts: &Vec<[f64; 2]>, from_end: bool, s: f64) -> ([f64; 2], [f64; 2]) {
    let n = pts.len();
    let mut left = s;
    let mut i = 1;
    loop {
        let (a, b) = if from_end { (pts[n - i], pts[n - 1 - i]) } else { (pts[i - 1], pts[i]) };
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = (dx * dx + dy * dy).sqrt().max(1.0e-9);
        if left <= l || i == n - 1 {
            let t = left / l;
            return ([a[0] + dx * t, a[1] + dy * t], [dx / l, dy / l]);
        }
        left -= l;
        i += 1;
    }
}

impl Graph {
    fn new(seed: &Seed, net: &IsleRoads) -> Graph {
        let mut junctions = 0usize;
        for i in 0..net.roads.len() {
            let r = &net.roads[i];
            if r.a != NONE {
                junctions = junctions.max(r.a as usize + 1);
            }
            if r.b != NONE {
                junctions = junctions.max(r.b as usize + 1);
            }
        }
        let none = End { what: 0, to: 0, tx: 0, ty: 0, class: 0 };
        let mut g = Graph { at: vec![[0.0; 2]; junctions], ends: vec![none; junctions], edges: Vec::new(), arms: Vec::new(), dist: Vec::new(), seen: Vec::new(), search: 0, heap: Heap { v: Vec::new() } };
        for i in 0..net.roads.len() {
            let r = &net.roads[i];
            let n = r.pts.len();
            let mut two = [r.a, r.b];
            for e in 0..2 {
                let p = if e == 0 { r.pts[0] } else { r.pts[n - 1] };
                if two[e] == NONE {
                    two[e] = g.at.len() as u32;
                    g.at.push(p);
                    g.ends.push(end_at(seed, net, p));
                } else {
                    g.at[two[e] as usize] = p;
                }
            }
            g.edges.push(Edge { u: two[0], v: two[1], len: length(&r.pts), road: i as u32 });
        }
        // the streets of a town join its gates
        for a in junctions..g.at.len() {
            for b in a + 1..g.at.len() {
                let (p, q) = (g.ends[a], g.ends[b]);
                if p.what == 1 && q.what == 1 && p.tx == q.tx && p.ty == q.ty {
                    let (dx, dy) = (g.at[a][0] - g.at[b][0], g.at[a][1] - g.at[b][1]);
                    g.edges.push(Edge { u: a as u32, v: b as u32, len: (dx * dx + dy * dy).sqrt(), road: NONE });
                }
            }
        }
        for _i in 0..g.at.len() {
            g.arms.push(Vec::new());
        }
        for i in 0..g.edges.len() {
            let e = g.edges[i];
            g.arms[e.u as usize].push(i as u32);
            g.arms[e.v as usize].push(i as u32);
        }
        g.dist = vec![0.0; g.at.len()];
        g.seen = vec![0; g.at.len()];
        g
    }

    fn open(&mut self, k: u32, d: f64) {
        let i = k as usize;
        if self.seen[i] == self.search && self.dist[i] <= d {
            return;
        }
        self.seen[i] = self.search;
        self.dist[i] = d;
        self.heap.push(d as f32, k);
    }

    fn begin(&mut self) {
        self.search += 1;
        self.heap.v.clear();
    }

    // The next node in order of distance; `blocked` is never gone through.
    fn next(&mut self, blocked: u32) -> Option<u32> {
        while let Some((d, k)) = self.heap.pop() {
            let i = k as usize;
            if d > self.dist[i] as f32 {
                continue;
            }
            for a in 0..self.arms[i].len() {
                let e = self.edges[self.arms[i][a] as usize];
                let to = if e.u == k { e.v } else { e.u };
                if to != blocked {
                    let more = self.dist[i] + e.len;
                    self.open(to, more);
                }
            }
            return Some(k);
        }
        None
    }
}

fn end_at(seed: &Seed, net: &IsleRoads, p: [f64; 2]) -> End {
    let near = |x: f64, y: f64| (x - p[0]).abs() + (y - p[1]).abs() < 2.0;
    for i in 0..net.entries.len() {
        let e = net.entries[i];
        if near(e.x, e.y) {
            return End { what: 1, to: TO_TOWN, tx: e.tx, ty: e.ty, class: town_at(seed, e.tx, e.ty).class };
        }
    }
    for i in 0..net.sites.len() {
        let (tx, ty, s) = net.sites[i];
        let q = net.places.gate_of(&s);
        if near(q.x - q.dx * q.inn, q.y - q.dy * q.inn) {
            let named = s.kind == NUCLEAR || s.kind == LAB || s.kind == PRISON || s.kind == BASE || s.kind == MEMORIAL;
            return End { what: if named { 2 } else { 3 }, to: s.kind, tx: tx, ty: ty, class: 0 };
        }
    }
    for i in 0..net.fields.len() {
        let f: Airfield = net.fields[i];
        if f.ok {
            let q = field_goal(&f);
            if near(q.x - q.dx * q.inn, q.y - q.dy * q.inn) {
                return End { what: 2, to: TO_AIRFIELD, tx: f.tx, ty: f.ty, class: 0 };
            }
        }
    }
    let to = net.places.ends_at(p[0], p[1]);
    if to != 0 {
        return End { what: 2, to: to, tx: 0, ty: 0, class: 0 };
    }
    End { what: 3, to: 0, tx: 0, ty: 0, class: 0 }
}

// ---------------------------------------------------------------- where there is room

struct Room<'a> {
    seed: &'a Seed,
    net: &'a IsleRoads,
    water: &'a IsleRivers,
    taken: Vec<[f64; 6]>,
    near: Vec<OPiece>,
    foot: Vec<([f64; 6], bool)>,
    pads: Vec<[f64; 9]>, // of places.rs
}

impl<'a> Room<'a> {
    // How much room `s` has beside the roads: the least distance to spare, or below 0 where it may not stand.
    fn spare(&mut self, s: &Sign) -> f64 {
        footprint(s, &mut self.foot);
        let mut spare: f64 = 1000.0;
        for q in 0..self.foot.len() {
            let (r, ground) = self.foot[q];
            let far = r[4] + r[5] + 500.0;
            self.near.clear();
            self.net.pieces_near(r[0], r[1], r[0], r[1], far, &mut self.near);
            for k in 0..self.near.len() {
                let p = self.near[k];
                let keep = p.hw + if ground { band_of(p.road) + 8.0 } else { 6.0 };
                spare = spare.min(rect_seg(r[0], r[1], r[2], r[3], r[4], r[5], p.x1, p.y1, p.x2, p.y2) - keep);
            }
            if spare < 0.0 {
                return -1.0;
            }
            if ground {
                for c in 0..3 {
                    let t = (c as f64 - 1.0) * r[4];
                    let (x, y) = (r[0] + r[2] * t, r[1] + r[3] * t);
                    if coast_dist(self.seed, x, y) < 300.0 || self.water.edge(x, y) < 420.0 || self.water.lake_at(x, y) != NONE || self.water.lake_at(x + 150.0, y) != NONE || self.water.lake_at(x - 150.0, y) != NONE || self.water.lake_at(x, y + 150.0) != NONE || self.water.lake_at(x, y - 150.0) != NONE {
                        return -1.0;
                    }
                }
                for k in 0..self.net.fields.len() {
                    let f = &self.net.fields[k];
                    if f.ok && f.footprint_distance(r[0], r[1]) < r[4] + 200.0 {
                        return -1.0;
                    }
                }
                for k in 0..self.net.sites.len() {
                    let c = self.net.sites[k].2;
                    if (c.x - r[0]).abs().max((c.y - r[1]).abs()) < c.half + r[4] + 20.0 {
                        return -1.0;
                    }
                }
                for p in self.pads.iter() {
                    if rpad_distance(p, r[0], r[1], 1.0) < r[4] + 20.0 {
                        return -1.0;
                    }
                }
            }
            // a town's streets begin at its gates
            for k in 0..self.net.entries.len() {
                let e = self.net.entries[k];
                if (e.x - r[0]).abs() < 600.0 && (e.y - r[1]).abs() < 600.0 && rect_seg(r[0], r[1], r[2], r[3], r[4], r[5], e.x, e.y, e.x, e.y) < STREET_END {
                    return -1.0;
                }
            }
            let wide = [r[0], r[1], r[2], r[3], r[4] + 14.0, r[5] + 14.0];
            for k in 0..self.net.lots.len() {
                let l = self.net.lots[k];
                if (l.px - r[0]).abs() < 900.0 && (l.py - r[1]).abs() < 900.0 && rects_overlap(&wide, &[l.px, l.py, -l.fy, l.fx, l.phw, l.phd]) {
                    return -1.0;
                }
            }
            for k in 0..self.taken.len() {
                let o = self.taken[k];
                if (o[0] - r[0]).abs() < 500.0 && (o[1] - r[1]).abs() < 500.0 && rects_overlap(&wide, &o) {
                    return -1.0;
                }
            }
        }
        spare
    }

    // How far a signpost's plates reach beyond the strip beside the roads where no tree grows.
    fn among_trees(&mut self, s: &Sign) -> f64 {
        footprint(s, &mut self.foot);
        let mut most: f64 = 0.0;
        for q in 1..self.foot.len() {
            let r = self.foot[q].0;
            for c in 0..2 {
                let t = c as f64 * r[4];
                let (x, y) = (r[0] + r[2] * t, r[1] + r[3] * t);
                self.near.clear();
                self.net.pieces_near(x, y, x, y, 900.0, &mut self.near);
                let mut d: f64 = 900.0;
                for k in 0..self.near.len() {
                    let p = self.near[k];
                    d = d.min(rect_seg(x, y, 1.0, 0.0, 0.0, 0.0, p.x1, p.y1, p.x2, p.y2));
                }
                most = most.max(d - CLEARING);
            }
        }
        most
    }

    fn take(&mut self, s: &Sign) {
        footprint(s, &mut self.foot);
        for q in 0..self.foot.len() {
            self.taken.push(self.foot[q].0);
        }
    }
}

fn blank(kind: u8) -> Sign {
    let none = Place { to: 0, tx: 0, ty: 0, dist: 0.0 };
    Sign { kind: kind, x: 0.0, y: 0.0, dx: 0.0, dy: 1.0, tx: 0, ty: 0, num: 0, half: 0.0, jx: 0.0, jy: 0.0, n: 0, plates: [Plate { dx: 1.0, dy: 0.0, first: none, more: false, second: none, len: 0.0 }; PLATES] }
}

// ---------------------------------------------------------------- the lists

impl Signs {
    pub fn lay(seed: &Seed, net: &IsleRoads, water: &IsleRivers) -> Signs {
        let mut g = Graph::new(seed, net);
        let mut room = Room { seed: seed, net: net, water: water, taken: Vec::new(), near: Vec::new(), foot: Vec::new(), pads: net.places.pads() };
        let mut out = Signs { sh: seed.sh, island: seed.island, list: Vec::new(), skipped: Vec::new(), n: 0, start: Vec::new(), items: Vec::new() };
        posts(&mut g, &mut room, &mut out);
        warnings(&mut room, &mut out);
        gates(&mut room, &mut out);
        kilometres(&mut g, &mut room, &mut out);
        out.index();
        out
    }

    fn index(&mut self) {
        let mut far: f64 = 0.0;
        for i in 0..self.list.len() {
            far = far.max(self.list[i].x.abs()).max(self.list[i].y.abs());
        }
        self.n = 2 * ((far / TILE).floor() as i64 + 1);
        self.start = vec![0; (self.n * self.n + 1) as usize];
        self.items = vec![0; self.list.len()];
        for i in 0..self.list.len() {
            let k = self.tile(self.list[i].x, self.list[i].y);
            self.start[k + 1] += 1;
        }
        for k in 1..self.start.len() {
            self.start[k] += self.start[k - 1];
        }
        let mut next = self.start.clone();
        for i in 0..self.list.len() {
            let k = self.tile(self.list[i].x, self.list[i].y);
            self.items[next[k] as usize] = i as u32;
            next[k] += 1;
        }
    }

    fn row(&self, v: f64) -> i64 {
        ((v / TILE).floor() as i64 + self.n / 2).max(0).min(self.n - 1)
    }

    fn tile(&self, x: f64, y: f64) -> usize {
        (self.row(y) * self.n + self.row(x)) as usize
    }

    // Adds the signs that stand in chunk (cx, cy).
    pub fn in_chunk(&self, cx: i32, cy: i32, out: &mut Vec<Sign>) {
        let (x0, y0) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
        let k = self.tile(x0 + 500.0, y0 + 500.0);
        for i in self.start[k]..self.start[k + 1] {
            let s = self.list[self.items[i as usize] as usize];
            if s.x >= x0 && s.x < x0 + 1000.0 && s.y >= y0 && s.y < y0 + 1000.0 {
                out.push(s);
            }
        }
    }
}

fn posts(g: &mut Graph, room: &mut Room, out: &mut Signs) {
    let seed = room.seed;
    let net = room.net;
    let mut direct: Vec<f64> = Vec::new();
    for j in 0..g.at.len() {
        if g.ends[j].what != 0 {
            continue;
        }
        let mut ways = 0;
        for a in 0..g.arms[j].len() {
            let e = g.edges[g.arms[j][a] as usize];
            ways += if e.u == e.v { 2 } else { 1 };
        }
        // (a loop lies twice in its node's list)
        let mut loops = 0;
        for a in 0..g.arms[j].len() {
            let e = g.edges[g.arms[j][a] as usize];
            loops += if e.u == e.v { 1 } else { 0 };
        }
        ways -= loops;
        if ways < 3 {
            continue;
        }
        let at = g.at[j];
        // how far everything is by the shortest way from here
        g.begin();
        g.open(j as u32, 0.0);
        while let Some(_) = g.next(NONE) {}
        direct.clear();
        for k in 0..g.at.len() {
            direct.push(if g.seen[k] == g.search { g.dist[k] } else { 1.0e12 });
        }
        let mut s = blank(POST);
        s.jx = at[0];
        s.jy = at[1];
        for a in 0..g.arms[j].len() {
            let e = g.edges[g.arms[j][a] as usize];
            if e.u == e.v || s.n >= PLATES {
                continue;
            }
            let road = &net.roads[e.road as usize];
            let from_end = e.u as usize != j;
            let to = if from_end { e.u } else { e.v };
            let highway = road.cls == HIGHWAY;
            let mut town: Option<Place> = None;
            let mut great: Option<Place> = None;
            let mut city: Option<Place> = None; // a large town
            let mut mark: Option<Place> = None;
            g.begin();
            g.open(to, e.len);
            while let Some(k) = g.next(j as u32) {
                let end = g.ends[k as usize];
                let p = Place { to: end.to, tx: end.tx, ty: end.ty, dist: g.dist[k as usize] };
                if end.what == 1 {
                    if town.is_none() {
                        town = Some(p);
                    }
                    // (the second line names a town only along a fair way to it)
                    if end.class == TOWN && p.dist < direct[k as usize] * 1.25 + 0.5 * KILOMETRE {
                        great = great.or(Some(p));
                        if city.is_none() && is_large(&town_at(seed, end.tx, end.ty)) {
                            city = Some(p);
                        }
                    }
                } else if end.what == 2 && mark.is_none() {
                    mark = Some(p);
                }
                // nothing more is wanted
                if town.is_some() && (!highway || great.is_some() && (city.is_some() || seed.larges == 0)) {
                    break;
                }
            }
            let first = match (town, mark) {
                (Some(t), Some(m)) => Some(if m.dist < t.dist { m } else { t }),
                (Some(t), None) => Some(t),
                (None, m) => m,
            };
            let first = match first {
                Some(p) => p,
                None => continue,
            };
            let (q, _) = along(&road.pts, from_end, e.len.min(400.0));
            let (dx, dy) = (q[0] - at[0], q[1] - at[1]);
            let l = (dx * dx + dy * dy).sqrt().max(1.0e-9);
            let mut plate = Plate { dx: dx / l, dy: dy / l, first: first, more: false, second: first, len: 0.0 };
            if highway {
                if let Some(t) = city.or(great) {
                    let same = first.to == TO_TOWN && first.tx == t.tx && first.ty == t.ty;
                    if !same && (city.is_some() || !(first.to == TO_TOWN && town_at(seed, first.tx, first.ty).class == TOWN)) {
                        plate.more = true;
                        plate.second = t;
                    }
                }
            }
            plate.len = plate_length(seed, &plate);
            s.plates[s.n] = plate;
            s.n += 1;
        }
        if s.n == 0 {
            out.skipped.push(Skipped { kind: POST, x: at[0], y: at[1], why: NOTHING_TO_NAME });
            continue;
        }
        // the place with room whose plates stand least among the trees, the nearer the junction the better
        let mut found = false;
        let mut best = 1.0e12;
        let mut spot = [0.0; 2];
        let mut r = 170.0;
        while r < 1100.0 {
            for k in 0..48 {
                let a = (k as f64) * 0.1308996938995747;
                s.x = at[0] + r * cos64(a);
                s.y = at[1] + r * sin64(a);
                let v = room.spare(&s).min(60.0);
                if v >= 0.0 {
                    let cost = 4.0 * room.among_trees(&s) + r - v;
                    if cost < best {
                        best = cost;
                        spot = [s.x, s.y];
                        found = true;
                    }
                }
            }
            // (a ring farther out costs more than it can gain)
            if found && r - 60.0 > best {
                break;
            }
            r += 40.0;
        }
        s.x = spot[0];
        s.y = spot[1];
        if !found {
            out.skipped.push(Skipped { kind: POST, x: at[0], y: at[1], why: NO_ROOM });
            continue;
        }
        room.take(&s);
        out.list.push(s);
    }
}

// The road that ends at (x, y).
fn road_to(net: &IsleRoads, x: f64, y: f64) -> Option<usize> {
    for i in 0..net.roads.len() {
        let p = net.roads[i].pts[0];
        if net.roads[i].a == NONE && (p[0] - x).abs() + (p[1] - y).abs() < 2.0 {
            return Some(i);
        }
    }
    None
}

// The way out from the gate at the start of road `i`: that road, then the one that goes on most nearly straight from its far end.
fn way_out(net: &IsleRoads, i: usize) -> Vec<[f64; 2]> {
    let road = &net.roads[i];
    let n = road.pts.len();
    let mut out: Vec<[f64; 2]> = Vec::new();
    for k in 0..n {
        out.push(road.pts[k]);
    }
    let (_, u) = along(&road.pts, true, 0.0); // back along it from its far end
    let mut best = 0.5; // (turned by more than 60 degrees it is another way)
    let mut next: Option<(usize, bool)> = None;
    for k in 0..net.roads.len() {
        let r = &net.roads[k];
        for from_end in [false, true] {
            let k_end = if from_end { r.b } else { r.a };
            if k == i || k_end != road.b {
                continue;
            }
            let (_, v) = along(&r.pts, from_end, 0.0);
            let straight = -(u[0] * v[0] + u[1] * v[1]);
            if straight > best {
                best = straight;
                next = Some((k, from_end));
            }
        }
    }
    if let Some((k, from_end)) = next {
        let r = &net.roads[k];
        let m = r.pts.len();
        for q in 1..m {
            out.push(if from_end { r.pts[m - 1 - q] } else { r.pts[q] });
        }
    }
    out
}

// Puts `s` on the right-hand shoulder of who drives to the gate at the start of road `i`, about APPROACH before it, at the nearest of `steps`
// that has room.
fn before_gate(room: &mut Room, s: &mut Sign, i: usize, half: f64, steps: &[f64]) -> bool {
    let net = room.net;
    let road = &net.roads[i];
    let kind = surface(road.cls);
    let pts = way_out(net, i);
    let long = length(&pts);
    for k in 0..steps.len() {
        if steps[k] > long + 0.5 {
            continue;
        }
        for wide in 0..6 {
            let (p, u) = along(&pts, false, steps[k]);
            let off = half_of(kind) + band_of(kind) + half + 12.0 + 45.0 * wide as f64;
            s.dx = -u[0];
            s.dy = -u[1];
            s.x = p[0] - s.dy * off;
            s.y = p[1] + s.dx * off;
            if room.spare(s) >= 0.0 {
                return true;
            }
        }
    }
    false
}

fn warnings(room: &mut Room, out: &mut Signs) {
    let net = room.net;
    for i in 0..net.sites.len() {
        let c = net.sites[i].2;
        if !(c.kind == NUCLEAR || c.kind == LAB || c.kind == PRISON || c.kind == BASE) {
            continue;
        }
        let q = site_goal(&c);
        let road = match road_to(net, q.x, q.y) {
            Some(r) => r,
            None => {
                out.skipped.push(Skipped { kind: WARN, x: q.x, y: q.y, why: NO_ROAD });
                continue;
            }
        };
        let mut s = blank(WARN);
        s.num = c.kind as u32;
        s.half = WARN_HW;
        s.jx = q.x;
        s.jy = q.y;
        let half = s.half;
        if before_gate(room, &mut s, road, half, &WARN_AT) {
            room.take(&s);
            out.list.push(s);
        } else {
            out.skipped.push(Skipped { kind: WARN, x: q.x, y: q.y, why: NO_ROOM });
        }
    }
}

fn gates(room: &mut Room, out: &mut Signs) {
    let net = room.net;
    for i in 0..net.entries.len() {
        let e = net.entries[i];
        let name = town_name(room.seed, e.tx, e.ty);
        if name.len == 0 || !town_at(room.seed, e.tx, e.ty).ok || organic_radius(&town_at(room.seed, e.tx, e.ty)) <= 0.0 {
            continue;
        }
        let road = match road_to(net, e.x, e.y) {
            Some(r) => r,
            None => {
                out.skipped.push(Skipped { kind: GATE, x: e.x, y: e.y, why: NO_ROAD });
                continue;
            }
        };
        let mut s = blank(GATE);
        s.tx = e.tx;
        s.ty = e.ty;
        s.half = town_width(name.len) * 0.5;
        s.jx = e.x;
        s.jy = e.y;
        let half = s.half;
        if before_gate(room, &mut s, road, half, &GATE_AT) {
            room.take(&s);
            out.list.push(s);
        } else {
            out.skipped.push(Skipped { kind: GATE, x: e.x, y: e.y, why: NO_ROOM });
        }
    }
}

// Kilometre posts along the highways: the distance by road from the start town, on the right of who drives away from it.
fn kilometres(g: &mut Graph, room: &mut Room, out: &mut Signs) {
    let net = room.net;
    let start = town_at(room.seed, 0, 0);
    g.begin();
    for k in 0..g.at.len() {
        if g.ends[k].what == 1 && g.ends[k].tx == start.tx && g.ends[k].ty == start.ty {
            g.open(k as u32, 0.0);
        }
    }
    while let Some(_) = g.next(NONE) {}
    for i in 0..g.edges.len() {
        let e = g.edges[i];
        if e.road == NONE || net.roads[e.road as usize].cls != HIGHWAY || g.seen[e.u as usize] != g.search || g.seen[e.v as usize] != g.search {
            continue;
        }
        let road = &net.roads[e.road as usize];
        let kind = surface(road.cls);
        let (da, db) = (g.dist[e.u as usize], g.dist[e.v as usize]);
        // the way from the start comes from either end, up to here
        let turn = ((db + e.len - da) * 0.5).max(0.0).min(e.len);
        for from_end in [false, true] {
            let d0 = if from_end { db } else { da };
            let reach = if from_end { e.len - turn } else { turn };
            let mut km = (d0 / KILOMETRE).floor() + 1.0;
            while km * KILOMETRE - d0 < reach {
                let at = km * KILOMETRE - d0;
                let mut s = blank(KM);
                s.num = km as u32;
                s.half = KM_HW;
                let mut found = false;
                for k in 0..7 {
                    let shift = [0.0, 90.0, -90.0, 180.0, -180.0, 320.0, -320.0][k];
                    let (p, u) = along(&road.pts, from_end, (at + shift).max(0.0).min(e.len));
                    let off = half_of(kind) + band_of(kind) + KM_HW + 12.0;
                    // its plate faces along the road; `dx, dy` is the way of who drives away from the start
                    s.dx = u[0];
                    s.dy = u[1];
                    s.x = p[0] - u[1] * off;
                    s.y = p[1] + u[0] * off;
                    if room.spare(&s) >= 0.0 {
                        found = true;
                        break;
                    }
                }
                if found {
                    room.take(&s);
                    out.list.push(s);
                }
                km += 1.0;
            }
        }
    }
}
