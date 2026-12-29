// power - the grid of an island (docs/design/power.md): pylons from the nuclear station to the towns, poles beside the roads to the villages.
// Where everything stands and where every wire hangs; worldlib's powerline.rs and worldvk's wires.rs draw from these numbers. Placed after
// everything else (isleroads.rs), so that nothing moves for it.

use crate::airfield::{Airfield, HALF_LEN};
use crate::basins::land;
use crate::hash::Seed;
use crate::islerivers::{shape, Heap, IsleRivers, VALLEY};
use crate::island::{land_radius, main_dist, on_land};
use crate::isleroads::IsleRoads;
use crate::organic::{band_of, half_of, rect_seg, OPiece};
use crate::outposts::{Site, NUCLEAR};
use crate::noise::smooth;
use crate::rng::MixRng;
use crate::roads::{organic_radius, Town, OMT_F, TOWN};
use crate::terrain::{seg_dist, DECK, NODE};
use crate::water::{cos64, sin64};

// What a stand is.
pub const PYLON: u8 = 0; // a lattice pylon the line goes straight past: its insulators hang
pub const ANGLE: u8 = 1; // a heavier one where the line turns or ends: they lie along the wires
pub const GANTRY: u8 = 2; // the low portal in a yard, where the line comes down to the transformers
pub const POLE: u8 = 3; // a concrete pole
pub const STRUT: u8 = 4; // one with a raking strut, where the poles turn or end
pub const KIOSK: u8 = 5; // the last pole before a village, with the transformer

// What the years did to it.
pub const WHOLE: u8 = 0;
pub const LEANS: u8 = 1; // a pole, `tip` out of the upright
pub const DOWN: u8 = 2; // a pylon that lies on its side, a pole broken off: it holds no wire

pub const ARM: f64 = 633.0; // a pylon's lower arms over its foot (Stand::tall more)
pub const ARM_OUT: f64 = 117.0; // and how far out they reach
pub const UPPER: f64 = 133.0; // the upper arm over the lower, on one side only
pub const UPPER_OUT: f64 = 90.0;
pub const TOP: f64 = 317.0; // the top, with the earth wire, over the lower arms
pub const STRING: f64 = 43.0; // a string of insulators
pub const GANTRY_HIGH: f64 = 270.0;
pub const GANTRY_OUT: f64 = 100.0; // between two of its wires
pub const POLE_HIGH: f64 = 283.0;
pub const POLE_ARM: f64 = 252.0; // a pole's cross-arm over its foot
pub const POLE_OUT: f64 = 30.0;
pub const PIN: f64 = 9.0; // an insulator on its pin
pub const SWATH: f64 = 420.0; // no tree so near the middle of a 110 kV line
pub const YARD: (f64, f64) = (430.0, 330.0); // half a transformer yard along its line and across it

#[derive(Clone, Copy)]
pub struct Stand {
    pub kind: u8,
    pub x: f64,
    pub y: f64,
    pub z: f64, // the ground there
    pub ux: f64, // along the line; where it turns, half way between the two
    pub uy: f64,
    pub tall: f64, // a pylon's extra height
    pub fate: u8,
    pub tip: f64, // LEANS: the sine of the angle, to the left of u when it is positive
    pub nest: bool, // a stork's
}

// The wires between two stands.
#[derive(Clone, Copy)]
pub struct Span {
    pub a: u32, // Power::stands
    pub b: u32,
    pub sag: f64, // in the middle
    pub parted: u8, // a bit for each wire that is not there any more
}

// A yard with transformers: at the station and at each large town. The line's gantry stands at `a` = YARD.0 - 60 in its frame.
#[derive(Clone, Copy)]
pub struct Yard {
    pub x: f64,
    pub y: f64,
    pub z: f64, // the highest ground in it
    pub ux: f64, // towards the first pylon
    pub uy: f64,
    pub low: f64, // the lowest ground in it
}

#[derive(Clone)]
pub struct Power {
    pub stands: Vec<Stand>,
    pub spans: Vec<Span>,
    pub yards: Vec<Yard>, // the station's first
    pub left_out: Vec<[f64; 2]>, // towns no line could reach
}

impl Stand {
    pub fn high_voltage(&self) -> bool {
        self.kind <= GANTRY
    }

    // How many wires it holds: 0 to 2 the phases, 3 the earth wire (not at a gantry).
    pub fn wires(&self) -> usize {
        if self.kind <= ANGLE { 4 } else { 3 }
    }

    // Where wire `w` is held, the insulator counted, on the side towards (dx, dy) (a unit vector; only where the strings lie along the wires does the
    // side matter). [x, y, z]
    pub fn hold(&self, w: usize, dx: f64, dy: f64) -> [f64; 3] {
        let (vx, vy) = (-self.uy, self.ux);
        let (out, high, along, drop) = match self.kind {
            PYLON | ANGLE => {
                let (out, high) = [(ARM_OUT, ARM), (-ARM_OUT, ARM), (UPPER_OUT, ARM + UPPER), (0.0, ARM + TOP)][w];
                let string = if w == 3 { 0.0 } else { STRING };
                if self.kind == PYLON { (out, high + self.tall, 0.0, string) } else { (out, high + self.tall, string, 0.0) }
            }
            GANTRY => ((w as f64 - 1.0) * GANTRY_OUT, GANTRY_HIGH, STRING, 0.0),
            _ => {
                let (out, high) = [(POLE_OUT, POLE_ARM), (-POLE_OUT, POLE_ARM), (0.0, POLE_HIGH)][w];
                (out, high, 0.0, -PIN)
            }
        };
        let up = (1.0 - self.tip * self.tip).sqrt();
        let (o, h) = (out * up + (high - drop) * self.tip, (high - drop) * up - out * self.tip);
        [self.x + vx * o + dx * along, self.y + vy * o + dy * along, self.z + h]
    }
}

impl Power {
    // The 110 kV spans whose swath reaches the box, as [ax, ay, bx, by]: whoever places trees gathers these for its chunk or tile and asks
    // `in_swath` of each tree.
    pub fn lanes(&self, x0: f64, y0: f64, x1: f64, y1: f64, out: &mut Vec<[f64; 4]>) {
        for s in self.spans.iter() {
            let (p, q) = (&self.stands[s.a as usize], &self.stands[s.b as usize]);
            if p.high_voltage() && q.high_voltage() && p.x.min(q.x) - SWATH <= x1 && p.x.max(q.x) + SWATH >= x0 && p.y.min(q.y) - SWATH <= y1 && p.y.max(q.y) + SWATH >= y0 {
                out.push([p.x, p.y, q.x, q.y]);
            }
        }
    }

    // The yards as rectangles of the terrain's kind ([x, y, ux, uy, half along, half across, height, 0, 0]): nothing grows in them.
    pub fn yard_pads(&self) -> Vec<[f64; 9]> {
        let mut out = Vec::new();
        for y in self.yards.iter() {
            out.push([y.x, y.y, y.ux, y.uy, YARD.0, YARD.1, y.z, 0.0, 0.0]);
        }
        out
    }

    // The two ends of a wire of a span. Both of a span's stands are WHOLE or LEANS, unless the bit in `parted` is set.
    pub fn ends(&self, s: &Span, w: usize) -> ([f64; 3], [f64; 3]) {
        let (p, q) = (&self.stands[s.a as usize], &self.stands[s.b as usize]);
        let (dx, dy) = (q.x - p.x, q.y - p.y);
        let l = (dx * dx + dy * dy).sqrt().max(1.0);
        let (dx, dy) = (dx / l, dy / l);
        // (a gantry's frame looks at the line; the far stand's left is the near one's only where both look the same way)
        let same = p.ux * q.ux + p.uy * q.uy >= 0.0;
        let other = if same || w > 1 && q.kind != GANTRY && p.kind != GANTRY { w } else if p.kind == GANTRY || q.kind == GANTRY { [2, 1, 0, 3][w] } else { 1 - w };
        (p.hold(w, dx, dy), q.hold(other, -dx, -dy))
    }

    // How many wires a span has.
    pub fn wires(&self, s: &Span) -> usize {
        self.stands[s.a as usize].wires().min(self.stands[s.b as usize].wires())
    }

    // A point of a wire, `t` from 0 to 1.
    pub fn at(&self, s: &Span, w: usize, t: f64) -> [f64; 3] {
        let (p, q) = self.ends(s, w);
        [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t - 4.0 * s.sag * t * (1.0 - t)]
    }
}

// Is (x, y) in the swath of one of these lines (Power::lanes)? No tree grows there, in the chunks near by and in the forest seen from afar.
pub fn in_swath(lanes: &[[f64; 4]], x: f64, y: f64) -> bool {
    lanes.iter().any(|l| seg_dist(x, y, l[0], l[1], l[2], l[3]) < SWATH)
}

// ---------------------------------------------------------------- the rules of the route

const NONE: u32 = 0xffff_ffff;
const SPAN_AIM: f64 = 6800.0; // between two pylons
const SPAN_LOW: f64 = 5000.0;
const SPAN_HIGH: f64 = 8300.0;
const SPAN_MOST: f64 = 9000.0;
const SPAN_LEAST: f64 = 1500.0;
const SAG: f64 = 150.0; // of a span of SAG_AT
const SAG_AT: f64 = 7000.0;
const GANTRY_SAG: f64 = 25.0;
const CLEAR_HIGH: f64 = 245.0; // the route's aim over the ground; 233 (7 m) is the least, and it is looked at only every few steps
const TALL_MOST: f64 = 300.0;
const SIDE: f64 = 130.0; // the outer wires from the middle of a line, and a little more

const POLE_APART: f64 = 450.0; // at least
const UNDER_TOWN: f64 = 60_000.0; // the cost of a way under a large town to another of its ways in
const POLE_STEP: f64 = 1700.0;
const POLE_FROM_EDGE: f64 = 230.0; // beyond the shoulder: farther than the road signs (signs.rs), whose plates reach some 215 out
const POLE_SPAN_MOST: f64 = 5500.0;
const POLE_SAG: f64 = 20.0; // of a span of POLE_STEP, and no more than POLE_SAG_MOST however long
const POLE_SAG_MOST: f64 = 60.0;
const POLE_CLEAR: f64 = 165.0; // the route's aim; 150 is the least
const POLE_CLEAR_ROAD: f64 = 200.0; // and 180 over what is driven on

fn roll(seed: &Seed, word: &str, x: f64, y: f64) -> MixRng {
    let mut key = seed.key();
    key.word(word);
    key.int(x.floor() as i64);
    key.int(y.floor() as i64);
    MixRng::from_key(&key)
}

// The unit vector from a to b, and how far it is.
fn way(a: [f64; 2], b: [f64; 2]) -> ([f64; 2], f64) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = (dx * dx + dy * dy).sqrt();
    if l < 1.0e-6 {
        return ([1.0, 0.0], 0.0);
    }
    ([dx / l, dy / l], l)
}

fn turned(u: [f64; 2], a: f64) -> [f64; 2] {
    let (c, s) = (cos64(a), sin64(a));
    [u[0] * c - u[1] * s, u[0] * s + u[1] * c]
}

// Half way between two directions (the first if they are opposite).
fn between(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let (x, y) = (a[0] + b[0], a[1] + b[1]);
    let l = (x * x + y * y).sqrt();
    if l < 0.2 {
        return a;
    }
    [x / l, y / l]
}

fn pylon_sag(l: f64) -> f64 {
    SAG * (l / SAG_AT) * (l / SAG_AT)
}

fn pole_sag(l: f64) -> f64 {
    (POLE_SAG * (l / POLE_STEP) * (l / POLE_STEP)).min(POLE_SAG_MOST)
}

// ---------------------------------------------------------------- what is in the way

const BIN: f64 = 6000.0;
const BANK_STEEP: f64 = 45.0; // the most the ground by a stand near a river rises or falls in 100

struct Ways<'a> {
    seed: &'a Seed,
    water: &'a IsleRivers,
    fields: &'a Vec<Airfield>,
    net: &'a IsleRoads,
    towns: Vec<[f64; 3]>,   // every town's middle and radius
    squares: Vec<[f64; 3]>, // the sites and places: middle and half the side, with their banks
    rects: Vec<[f64; 6]>,   // [x, y, ux, uy, hu, hv]: the lots, the places' ground, the squares and the ski lift
    bins: Vec<Vec<u32>>,    // of `rects`
    n: i64,                 // bins each way
    half: f64,
}

impl<'a> Ways<'a> {
    fn new(seed: &'a Seed, water: &'a IsleRivers, towns: &Vec<Town>, fields: &'a Vec<Airfield>, sites: &Vec<Site>, net: &'a IsleRoads) -> Ways<'a> {
        let half = land_radius(seed.island) + 60_000.0;
        let n = (2.0 * half / BIN).ceil() as i64;
        let mut bins = Vec::new();
        for _ in 0..n * n {
            bins.push(Vec::new());
        }
        let mut w = Ways { seed: seed, water: water, fields: fields, net: net, towns: Vec::new(), squares: Vec::new(), rects: Vec::new(), bins: bins, n: n, half: half };
        for t in towns.iter() {
            w.towns.push([(t.cx as f64) * OMT_F, (t.cy as f64) * OMT_F, organic_radius(t)]);
        }
        for i in 0..net.lots.len() {
            let l = &net.lots[i];
            w.add([l.px, l.py, -l.fy, l.fx, l.phw, l.phd]);
        }
        for i in 0..sites.len() {
            let s = &sites[i];
            let half = s.half + 460.0; // its bank (terrain.rs)
            w.squares.push([s.x, s.y, half]);
            w.add([s.x, s.y, 1.0, 0.0, half, half]);
        }
        let mut pads = net.places.pads();
        pads.extend(net.places.decks().iter());
        if let Some(p) = net.places.cleared() {
            pads.push(p);
        }
        for p in pads.iter() {
            w.add([p[0], p[1], p[2], p[3], p[4] + p[7], p[5] + p[7]]);
        }
        if let Some(lift) = &net.lift {
            let (a, b) = (lift.stands[0], lift.stands[lift.stands.len() - 1]);
            let (u, l) = way([a.x, a.y], [b.x, b.y]);
            w.add([(a.x + b.x) * 0.5, (a.y + b.y) * 0.5, u[0], u[1], l * 0.5 + 500.0, 500.0]);
        }
        w
    }

    fn bin(&self, v: f64) -> i64 {
        (((v + self.half) / BIN).floor() as i64).max(0).min(self.n - 1)
    }

    fn add(&mut self, r: [f64; 6]) {
        let hx = r[4] * r[2].abs() + r[5] * r[3].abs();
        let hy = r[4] * r[3].abs() + r[5] * r[2].abs();
        let k = self.rects.len() as u32;
        self.rects.push(r);
        for j in self.bin(r[1] - hy)..self.bin(r[1] + hy) + 1 {
            for i in self.bin(r[0] - hx)..self.bin(r[0] + hx) + 1 {
                self.bins[(j * self.n + i) as usize].push(k);
            }
        }
    }

    // Does the segment a-b come within `m` of one of the rectangles?
    fn rect_near(&self, a: [f64; 2], b: [f64; 2], m: f64) -> bool {
        // (a long one in parts, so that only the bins along it are looked at)
        let parts = (way(a, b).1 / BIN).ceil().max(1.0) as i32;
        for q in 0..parts {
            let (t0, t1) = ((q as f64) / (parts as f64), ((q + 1) as f64) / (parts as f64));
            let p = [a[0] + (b[0] - a[0]) * t0, a[1] + (b[1] - a[1]) * t0];
            let e = [a[0] + (b[0] - a[0]) * t1, a[1] + (b[1] - a[1]) * t1];
            for j in self.bin(p[1].min(e[1]) - m)..self.bin(p[1].max(e[1]) + m) + 1 {
                for i in self.bin(p[0].min(e[0]) - m)..self.bin(p[0].max(e[0]) + m) + 1 {
                    for &k in self.bins[(j * self.n + i) as usize].iter() {
                        let r = &self.rects[k as usize];
                        if rect_seg(r[0], r[1], r[2], r[3], r[4], r[5], p[0], p[1], e[0], e[1]) <= m {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    // Does it come within `m` of a town's circle?
    fn town_near(&self, a: [f64; 2], b: [f64; 2], m: f64) -> bool {
        for t in self.towns.iter() {
            let r = t[2] + m;
            if t[0] + r < a[0].min(b[0]) || t[0] - r > a[0].max(b[0]) || t[1] + r < a[1].min(b[1]) || t[1] - r > a[1].max(b[1]) {
                continue;
            }
            if seg_dist(t[0], t[1], a[0], a[1], b[0], b[1]) < r {
                return true;
            }
        }
        false
    }

    // Does it cross an airfield or its approaches (or a strip `SIDE` to each side of it)?
    fn air_near(&self, a: [f64; 2], b: [f64; 2]) -> bool {
        for f in self.fields.iter() {
            if !f.ok || seg_dist(f.cx, f.cy, a[0], a[1], b[0], b[1]) > HALF_LEN + 9000.0 {
                continue;
            }
            let (u, l) = way(a, b);
            let n = (l / 200.0).ceil().max(1.0) as i32;
            for k in 0..n + 1 {
                let s = l * (k as f64) / (n as f64);
                for side in [-SIDE, 0.0, SIDE] {
                    let (x, y) = (a[0] + u[0] * s - u[1] * side, a[1] + u[1] * s + u[0] * side);
                    if f.headroom(x, y) < 1.0e6 || f.footprint_distance(x, y) < 600.0 {
                        return true;
                    }
                }
            }
        }
        false
    }

    // No water along a to b too wide for one span to cross?
    fn spannable(&self, a: [f64; 2], b: [f64; 2]) -> bool {
        let (u, l) = way(a, b);
        let n = (l / 400.0).ceil().max(1.0) as i32;
        let mut run = 0.0;
        for k in 0..n + 1 {
            let s = l * (k as f64) / (n as f64);
            run = if self.wet(a[0] + u[0] * s, a[1] + u[1] * s, 200.0) { run + l / (n as f64) } else { 0.0 };
            if run > SPAN_HIGH - 800.0 {
                return false;
            }
        }
        true
    }

    // May wires run from a to b, `m` from every lot and `town` from every town?
    fn wire_free(&self, a: [f64; 2], b: [f64; 2], m: f64, town: f64) -> bool {
        !self.town_near(a, b, town) && !self.rect_near(a, b, m) && !self.air_near(a, b)
    }

    // Is there water (sea, lake, river) within `m`?
    fn wet(&self, x: f64, y: f64, m: f64) -> bool {
        if main_dist(self.seed.sh, self.seed.island, x, y) <= 0.0 || !on_land(self.seed, x, y, m + 250.0) || self.water.edge(x, y) < m + 60.0 {
            return true;
        }
        self.water.lake_at(x, y) != NONE || self.water.lake_at(x + m, y) != NONE || self.water.lake_at(x - m, y) != NONE || self.water.lake_at(x, y + m) != NONE || self.water.lake_at(x, y - m) != NONE
    }

    // How far the nearest road's shoulder is (negative on a road; 1e9 when none is near).
    fn road_gap(&self, x: f64, y: f64) -> f64 {
        let mut near: Vec<OPiece> = Vec::new();
        self.net.pieces_near(x, y, x, y, 1500.0, &mut near);
        gap_to(&near, x, y)
    }

    // May a stand go there, nothing within `r` of it and no town within `town`?
    fn stand_free(&self, x: f64, y: f64, r: f64, town: f64) -> bool {
        let p = [x, y];
        if self.wet(x, y, r) || self.rect_near(p, p, r) || self.town_near(p, p, town) || self.road_gap(x, y) < r {
            return false;
        }
        for f in self.fields.iter() {
            if f.ok && (f.headroom(x, y) < 1.0e6 || f.footprint_distance(x, y) < 800.0 + r) {
                return false;
            }
        }
        !self.steep(x, y)
    }

    // The ground as the terrain makes it (terrain.rs): the land, and by a river its bed, banks and valley, which the roads stay out of; there
    // it is worked out on the same nodes, 100 apart, and drawn between them as the terrain's mesh is.
    fn z(&self, x: f64, y: f64) -> f64 {
        if self.water.edge(x, y) >= VALLEY {
            return land(self.seed, x, y);
        }
        let mut ids: Vec<u32> = Vec::new();
        self.water.near((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, VALLEY, &mut ids);
        let mut segs = Vec::new();
        for &k in ids.iter() {
            if !self.water.segs[k as usize].lake {
                segs.push(self.water.segs[k as usize]);
            }
        }
        if segs.is_empty() {
            return land(self.seed, x, y);
        }
        let mut near: Vec<OPiece> = Vec::new();
        self.net.pieces_near(x, y, x, y, 700.0, &mut near);
        let node = |i: f64, j: f64| {
            let (px, py) = (i * NODE, j * NODE);
            let h = land(self.seed, px, py);
            let (dug, level, edge) = shape(&segs, px, py, h, false, self.water.flow);
            if edge < 60.0 {
                return dug;
            }
            let mut road: f64 = 1.0e9;
            for p in near.iter() {
                road = road.min(seg_dist(px, py, p.x1, p.y1, p.x2, p.y2));
            }
            let v = h + (dug - h) * smooth(((road - 330.0) / 200.0).max(0.0).min(1.0));
            if road < 330.0 && level > -1.0e9 {
                return v.max(level + DECK);
            }
            v
        };
        let (i, j) = ((x / NODE).floor(), (y / NODE).floor());
        let (u, v) = (x / NODE - i, y / NODE - j);
        (node(i, j) * (1.0 - u) + node(i + 1.0, j) * u) * (1.0 - v) + (node(i, j + 1.0) * (1.0 - u) + node(i + 1.0, j + 1.0) * u) * v
    }

    // Does a wire that is `h` high over (x, y) leave less than `least` under it? (The land first: the terrain's ground is that or lower,
    // but for a road's bank at a bridge.)
    fn low(&self, x: f64, y: f64, h: f64, least: f64) -> bool {
        h - land(self.seed, x, y) < least && h - self.z(x, y) < least
    }

    // A stand is not put on a steep bank.
    fn steep(&self, x: f64, y: f64) -> bool {
        if self.water.edge(x, y) >= VALLEY {
            return false;
        }
        let z = self.z(x, y);
        [(100.0, 0.0), (-100.0, 0.0), (0.0, 100.0), (0.0, -100.0)].iter().any(|d| (self.z(x + d.0, y + d.1) - z).abs() > BANK_STEEP)
    }
}

fn gap_to(near: &Vec<OPiece>, x: f64, y: f64) -> f64 {
    let mut best: f64 = 1.0e9;
    for p in near.iter() {
        best = best.min(seg_dist(x, y, p.x1, p.y1, p.x2, p.y2) - p.hw - band_of(p.road));
    }
    best
}

// ---------------------------------------------------------------- the yards

const YARD_ROUND: f64 = 560.0; // round a yard's middle: its corners and a little more
const YARD_LEVEL: f64 = 54.0; // the ground in it differs by less than this (60 is the most)
const BEHIND_GANTRY: f64 = YARD.0 - 60.0;

// How good a place (x, y) is for a yard (smaller is better), if it is one at all.
fn yard_spot(ways: &Ways, taken: &Vec<Yard>, x: f64, y: f64) -> Option<f64> {
    let z = ways.z(x, y);
    let (mut low, mut high) = (z, z);
    for k in 0..16 {
        let a = (k as f64) * 0.39269908169872414;
        let r = if k % 2 == 0 { YARD_ROUND } else { YARD_ROUND * 0.55 };
        let h = ways.z(x + r * cos64(a), y + r * sin64(a));
        low = low.min(h);
        high = high.max(h);
        if high - low > YARD_LEVEL {
            return None;
        }
    }
    for o in taken.iter() {
        if (o.x - x).abs() + (o.y - y).abs() < 4000.0 {
            return None;
        }
    }
    if !ways.stand_free(x, y, YARD_ROUND + 80.0, 200.0) {
        return None;
    }
    Some((high - low) * 20.0)
}

// The yard's record with its line looking along `u`: the highest and the lowest ground in it.
fn yard_of(ways: &Ways, c: [f64; 2], u: [f64; 2]) -> Yard {
    let (mut low, mut high) = (1.0e9f64, -1.0e9f64);
    for j in 0..7 {
        for i in 0..9 {
            let a = YARD.0 * ((i as f64) / 4.0 - 1.0);
            let o = YARD.1 * ((j as f64) / 3.0 - 1.0);
            let h = ways.z(c[0] + u[0] * a - u[1] * o, c[1] + u[1] * a + u[0] * o);
            low = low.min(h);
            high = high.max(h);
        }
    }
    Yard { x: c[0], y: c[1], z: high, ux: u[0], uy: u[1], low: low }
}

// Where the pylon outside a yard stands, and the way the yard looks: from the yard at `c`, about along `u`. The wires from the low gantry must
// clear the ground on their way up to it.
fn outside(ways: &Ways, c: [f64; 2], u: [f64; 2]) -> Option<([f64; 2], [f64; 2])> {
    for turn in [0.0, 0.25, -0.25, 0.5, -0.5, 0.85, -0.85, 1.3, -1.3] {
        let v = turned(u, turn);
        let g = [c[0] + v[0] * BEHIND_GANTRY, c[1] + v[1] * BEHIND_GANTRY];
        for d in [1500.0, 1250.0, 1800.0, 2200.0, 2700.0] {
            let p = [c[0] + v[0] * d, c[1] + v[1] * d];
            if !ways.stand_free(p[0], p[1], 200.0, 200.0) || !ways.wire_free(g, p, 200.0, 100.0) {
                continue;
            }
            let (from, to) = (ways.z(g[0], g[1]) + GANTRY_HIGH, ways.z(p[0], p[1]) + ARM);
            let mut clear = true;
            for k in 0..25 {
                let t = (k as f64) / 24.0;
                let h = from + (to - from) * t - 4.0 * GANTRY_SAG * t * (1.0 - t);
                clear = clear && h - ways.z(g[0] + (p[0] - g[0]) * t, g[1] + (p[1] - g[1]) * t) >= CLEAR_HIGH;
            }
            if clear {
                return Some((p, v));
            }
        }
    }
    None
}

// A yard near `near`, outside town `t` (its middle and radius).
fn town_yard(ways: &Ways, taken: &Vec<Yard>, t: [f64; 3], near: [f64; 2]) -> Option<[f64; 2]> {
    let mut best: Option<(f64, [f64; 2])> = None;
    for ring in 0..8 {
        let r = 600.0 * (ring as f64);
        if let Some(b) = best {
            if b.0 < r {
                break;
            }
        }
        for k in 0..(if ring == 0 { 1 } else { 16 }) {
            let a = (k as f64) * 0.39269908169872414;
            let p = [near[0] + r * cos64(a), near[1] + r * sin64(a)];
            let d = way([t[0], t[1]], p).1;
            if d < t[2] + 800.0 || d > t[2] + 6000.0 {
                continue;
            }
            if let Some(q) = yard_spot(ways, taken, p[0], p[1]) {
                let score = r + q;
                if best.map_or(true, |b| score < b.0) {
                    best = Some((score, p));
                }
            }
        }
    }
    best.map(|b| b.1)
}

// The yard of the station: outside its square, on the side towards the first town.
fn station_yard(ways: &Ways, s: &Site, towards: [f64; 2]) -> Option<([f64; 2], [f64; 2], [f64; 2])> {
    let at = [s.x, s.y];
    let (to, _) = way(at, towards);
    let mut found: Vec<(f64, [f64; 2])> = Vec::new();
    for ring in 0..24 {
        let r = s.half + 1300.0 + 450.0 * (ring as f64);
        for k in 0..32 {
            let a = (k as f64) * 0.19634954084936207;
            let p = [s.x + r * cos64(a), s.y + r * sin64(a)];
            let toward = cos64(a) * to[0] + sin64(a) * to[1];
            if let Some(q) = yard_spot(ways, &Vec::new(), p[0], p[1]) {
                found.push((r + q + 4000.0 * (1.0 - toward), p));
            }
        }
        if found.len() >= 12 {
            break;
        }
    }
    found.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    for f in found.iter() {
        let c = f.1;
        if let Some((p, u)) = outside(ways, c, way(c, towards).0) {
            return Some((c, p, u));
        }
    }
    None
}

// ---------------------------------------------------------------- the search for the 110 kV lines

const CELL: f64 = 2000.0;

#[derive(Clone, Copy)]
struct Cell {
    state: u8, // 0 not looked at, 1 wires may cross it, 2 they may not
    near: bool, // something is near: a step from it is looked at closely
    wet: bool,
    z: f64,
    weight: f64, // what a unit of line costs here
}

struct Grid {
    n: i64,
    half: f64,
    cells: Vec<Cell>,
}

impl Grid {
    fn new(half: f64) -> Grid {
        let n = (2.0 * half / CELL).ceil() as i64;
        let empty = Cell { state: 0, near: false, wet: false, z: 0.0, weight: 1.0 };
        let mut cells = Vec::new();
        for _ in 0..n * n {
            cells.push(empty);
        }
        Grid { n: n, half: half, cells: cells }
    }

    fn middle(&self, k: usize) -> [f64; 2] {
        let (i, j) = ((k as i64) % self.n, (k as i64) / self.n);
        [-self.half + ((i as f64) + 0.5) * CELL, -self.half + ((j as f64) + 0.5) * CELL]
    }

    fn of(&self, p: [f64; 2]) -> usize {
        let i = (((p[0] + self.half) / CELL).floor() as i64).max(0).min(self.n - 1);
        let j = (((p[1] + self.half) / CELL).floor() as i64).max(0).min(self.n - 1);
        (j * self.n + i) as usize
    }

    fn cell(&mut self, ways: &Ways, k: usize) -> Cell {
        if self.cells[k].state != 0 {
            return self.cells[k];
        }
        let p = self.middle(k);
        let mut c = Cell { state: 2, near: true, wet: true, z: 0.0, weight: 8.0 };
        if main_dist(ways.seed.sh, ways.seed.island, p[0], p[1]) > 0.0 {
            c.z = land(ways.seed, p[0], p[1]);
            c.wet = ways.wet(p[0], p[1], 100.0);
            // high ground is dear, and water
            c.weight = 1.0 + (c.z - 2500.0).max(0.0) / 1800.0 + if c.wet { 2.0 } else { 0.0 };
            c.state = if ways.wire_free(p, p, 400.0, 500.0) { 1 } else { 2 };
            let m = CELL * 1.5;
            let mut near = ways.rect_near(p, p, m) || ways.town_near(p, p, m + 500.0);
            for f in ways.fields.iter() {
                near = near || f.ok && way(p, [f.cx, f.cy]).1 < HALF_LEN + 9000.0;
            }
            c.near = near;
        }
        self.cells[k] = c;
        c
    }

    // What a straight line costs, and the longest stretch of water under it.
    fn straight(&mut self, ways: &Ways, a: [f64; 2], b: [f64; 2]) -> (f64, f64) {
        let l = way(a, b).1;
        let n = (l / 1000.0).ceil().max(1.0) as i32;
        let mut cost = 0.0;
        let (mut wet, mut most) = (0.0, 0.0f64);
        let mut last = 0.0;
        for k in 0..n + 1 {
            let t = (k as f64) / (n as f64);
            let c = self.cell(ways, self.of([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]));
            if k > 0 {
                cost += l / (n as f64) * c.weight + 6.0 * (c.z - last).abs();
            }
            last = c.z;
            wet = if c.wet { wet + l / (n as f64) } else { 0.0 };
            most = most.max(wet);
        }
        (cost, most)
    }
}

// How a line may leave a stand that is there already: within the cone about `u` whose cosine is `least`, either way along it if `both`.
#[derive(Clone, Copy)]
struct Source {
    stand: u32,
    at: [f64; 2],
    u: [f64; 2],
    least: f64,
    both: bool,
}

impl Source {
    fn may(&self, to: [f64; 2]) -> bool {
        let (d, l) = way(self.at, to);
        let c = d[0] * self.u[0] + d[1] * self.u[1];
        l < 1.0 || if self.both { c.abs() >= self.least } else { c >= self.least }
    }
}

struct Search {
    dist: Vec<f32>,
    from: Vec<u32>,
    source: Vec<u32>, // the source a cell is reached from
    sources: Vec<Source>,
    heap: Heap,
}

impl Search {
    fn new(grid: &Grid) -> Search {
        let n = grid.cells.len();
        let mut s = Search { dist: Vec::new(), from: Vec::new(), source: Vec::new(), sources: Vec::new(), heap: Heap { v: Vec::new() } };
        for _ in 0..n {
            s.dist.push(1.0e30);
            s.from.push(NONE);
            s.source.push(NONE);
        }
        s
    }

    // Lines may go on from here, at `extra` more than from the station.
    fn add(&mut self, grid: &Grid, s: Source, extra: f64) {
        let k = grid.of(s.at);
        if self.dist[k] > extra as f32 {
            self.dist[k] = extra as f32;
            self.from[k] = NONE;
            self.source[k] = self.sources.len() as u32;
            self.sources.push(s);
            self.heap.push(extra as f32, k as u32);
        }
    }

    // The next cell, the cheapest first, with its neighbours looked at.
    fn next(&mut self, ways: &Ways, grid: &mut Grid) -> Option<usize> {
        loop {
            let (d, k) = self.heap.pop()?;
            let k = k as usize;
            if d > self.dist[k] {
                continue;
            }
            let c = grid.cell(ways, k);
            let at = grid.middle(k);
            let s = self.sources[self.source[k] as usize];
            let start = self.from[k] == NONE;
            let (i, j) = ((k as i64) % grid.n, (k as i64) / grid.n);
            for q in 0..8 {
                let (di, dj) = ([1i64, 1, 0, -1, -1, -1, 0, 1][q], [0i64, 1, 1, 1, 0, -1, -1, -1][q]);
                let (a, b) = (i + di, j + dj);
                if a < 0 || b < 0 || a >= grid.n || b >= grid.n {
                    continue;
                }
                let m = (b * grid.n + a) as usize;
                let e = grid.cell(ways, m);
                let to = grid.middle(m);
                if e.state != 1 || start && !s.may(to) {
                    continue;
                }
                let step = if q % 2 == 0 { CELL } else { CELL * 1.4142135623730951 };
                let cost = step * (c.weight + e.weight) * 0.5 + 6.0 * (c.z - e.z).abs();
                let next = d + cost as f32;
                if next < self.dist[m] {
                    if (c.near || e.near) && !ways.wire_free(if start { s.at } else { at }, to, 300.0, 400.0) {
                        continue;
                    }
                    self.dist[m] = next;
                    self.from[m] = k as u32;
                    self.source[m] = self.source[k];
                    self.heap.push(next, m as u32);
                }
            }
            return Some(k);
        }
    }

    // The way to a cell: the source, and the middles of the cells.
    fn path(&self, grid: &Grid, mut k: usize) -> (Source, Vec<[f64; 2]>) {
        let s = self.sources[self.source[k] as usize];
        let mut pts = Vec::new();
        while self.from[k] != NONE {
            pts.push(grid.middle(k));
            k = self.from[k] as usize;
        }
        pts.push(s.at);
        pts.reverse();
        (s, pts)
    }
}

// May the line go straight from point i of the path to point j, at no more than `dearer` times what the path costs?
fn sees(ways: &Ways, grid: &mut Grid, s: &Source, pts: &Vec<[f64; 2]>, costs: &Vec<f64>, i: usize, j: usize, dearer: f64) -> bool {
    let (a, b) = (pts[i], pts[j]);
    if i == 0 && !s.may(b) {
        return false;
    }
    let (cost, wet) = grid.straight(ways, a, b);
    cost <= (costs[j] - costs[i]) * dearer + 500.0 && wet <= 7000.0 && ways.wire_free(a, b, 300.0, 400.0) && ways.spannable(a, b)
}

// The path drawn taut: few turns.
fn taut(ways: &Ways, grid: &mut Grid, s: &Source, pts: &Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    let mut costs = vec![0.0f64];
    for k in 1..pts.len() {
        let c = costs[k - 1] + grid.straight(ways, pts[k - 1], pts[k]).0;
        costs.push(c);
    }
    let mut keep = vec![0usize];
    let mut i = 0;
    while i + 1 < pts.len() {
        let mut j = pts.len() - 1;
        while j > i + 1 && !sees(ways, grid, s, pts, &costs, i, j, 1.12) {
            let back = ((j - i) / 10).max(1);
            j -= back;
        }
        keep.push(j);
        i = j;
    }
    // a turn that hardly saves anything goes, and legs too short for a span
    let mut k = 1;
    while k + 1 < keep.len() {
        let (a, b, c) = (keep[k - 1], keep[k], keep[k + 1]);
        let short = way(pts[a], pts[b]).1 < 4000.0 || way(pts[b], pts[c]).1 < 4000.0;
        if sees(ways, grid, s, pts, &costs, a, c, if short { 1.45 } else { 1.2 }) {
            keep.remove(k);
        } else {
            k += 1;
        }
    }
    let mut out = Vec::new();
    for &k in keep.iter() {
        out.push(pts[k]);
    }
    out
}

// Where the pylons of a straight leg from a to b go: distances along it, without the ends, with the extra height each span needs.
fn leg(ways: &Ways, a: [f64; 2], b: [f64; 2]) -> Option<Vec<(f64, f64)>> {
    let (u, l) = way(a, b);
    let n = (l / 100.0).ceil().max(1.0) as usize;
    let step = l / (n as f64);
    // the ground along it: under the middle, and the highest under any wire
    let mut base = Vec::new();
    let mut high = Vec::new();
    for k in 0..n + 1 {
        let s = step * (k as f64);
        let p = [a[0] + u[0] * s, a[1] + u[1] * s];
        let z = land(ways.seed, p[0], p[1]);
        base.push(if k % 2 == 0 || k == n { ways.z(p[0], p[1]) } else { z });
        high.push(z.max(land(ways.seed, p[0] - u[1] * SIDE, p[1] + u[0] * SIDE)).max(land(ways.seed, p[0] + u[1] * SIDE, p[1] - u[0] * SIDE)));
    }
    let mut may = vec![false; n + 1];
    for k in (2..n).step_by(2) {
        let s = step * (k as f64);
        may[k] = ways.stand_free(a[0] + u[0] * s, a[1] + u[1] * s, 200.0, 300.0);
    }
    may[0] = true;
    may[n] = true;
    let mut cost = vec![1.0e30f64; n + 1];
    let mut from = vec![0usize; n + 1];
    let mut tall = vec![0.0f64; n + 1]; // of the span that ends there
    cost[0] = 0.0;
    for j in 1..n + 1 {
        if !may[j] {
            continue;
        }
        let mut i = j;
        while i > 0 {
            i -= 1;
            let d = step * ((j - i) as f64);
            if d > SPAN_MOST {
                break;
            }
            // (a leg shorter than a span is one span)
            if !may[i] || cost[i] > 1.0e29 || d < SPAN_LEAST && !(i == 0 && j == n) {
                continue;
            }
            let (from_h, to_h) = (base[i] + ARM - STRING, base[j] + ARM - STRING);
            let sag = pylon_sag(d);
            let mut need: f64 = 0.0;
            for k in i + 1..j {
                let t = ((k - i) as f64) / ((j - i) as f64);
                need = need.max(high[k] + CLEAR_HIGH - (from_h + (to_h - from_h) * t - 4.0 * sag * t * (1.0 - t)));
            }
            let need = (need / 10.0).ceil() * 10.0;
            if need > TALL_MOST {
                continue;
            }
            let off = (d - SPAN_AIM) / 3000.0;
            let c = cost[i] + 1.0 + off * off + need / 200.0 + if d < SPAN_LOW || d > SPAN_HIGH { 4.0 } else { 0.0 };
            if c < cost[j] {
                cost[j] = c;
                from[j] = i;
                tall[j] = need;
            }
        }
    }
    if cost[n] > 1.0e29 {
        return None;
    }
    let mut out = Vec::new();
    let mut j = n;
    while j > 0 {
        out.push((step * (j as f64), tall[j]));
        j = from[j];
    }
    out.reverse();
    Some(out) // (the last is the leg's end)
}

fn stand(ways: &Ways, kind: u8, p: [f64; 2], u: [f64; 2]) -> Stand {
    Stand { kind: kind, x: p[0], y: p[1], z: ways.z(p[0], p[1]), ux: u[0], uy: u[1], tall: 0.0, fate: WHOLE, tip: 0.0, nest: false }
}

// Puts a yard's records in: the yard, its gantry, and the pylon outside at `p`. The index of that pylon.
fn put_yard(ways: &Ways, out: &mut Power, c: [f64; 2], p: [f64; 2], u: [f64; 2]) -> u32 {
    out.yards.push(yard_of(ways, c, u));
    let g = [c[0] + u[0] * BEHIND_GANTRY, c[1] + u[1] * BEHIND_GANTRY];
    out.stands.push(stand(ways, GANTRY, g, u));
    out.stands.push(stand(ways, ANGLE, p, u));
    let a = out.stands.len() as u32 - 1;
    out.spans.push(Span { a: a - 1, b: a, sag: GANTRY_SAG, parted: 0 });
    a
}

// Builds the line along the path to a yard at `c`, if it can be: the pylons are added and lines may go on from them.
fn line(ways: &Ways, grid: &mut Grid, search: &mut Search, out: &mut Power, src: Source, mut pts: Vec<[f64; 2]>, c: [f64; 2]) -> bool {
    pts.push(c);
    let mut way_points = taut(ways, grid, &src, &pts);
    // the last turns too near the yard would fold the line back
    while way_points.len() > 2 && way(way_points[way_points.len() - 2], c).1 < 4500.0 && (way_points.len() > 3 || src.may(c)) && ways.wire_free(way_points[way_points.len() - 3], c, 300.0, 200.0) && ways.spannable(way_points[way_points.len() - 3], c) {
        way_points.remove(way_points.len() - 2);
    }
    let mut k = 1;
    while k + 1 < way_points.len() {
        let (before, after) = (way_points[k - 1], way_points[k + 1]);
        let near = way(before, way_points[k]).1.min(way(way_points[k], after).1);
        if near < 3000.0 && (k > 1 || src.may(after)) && ways.wire_free(before, after, 250.0, 200.0) && ways.spannable(before, after) {
            way_points.remove(k);
        } else {
            k += 1;
        }
    }
    let n = way_points.len();
    let (end, u) = match outside(ways, c, way(c, way_points[n - 2]).0) {
        Some(o) => o,
        None => return false,
    };
    way_points[n - 1] = end;
    // a turn needs a place to stand
    for k in 1..n - 1 {
        let w = way_points[k];
        let (before, after) = (way_points[k - 1], way_points[k + 1]);
        let fits = |p: [f64; 2]| way(before, p).1 >= 1200.0 && way(p, after).1 >= 1200.0 && ways.stand_free(p[0], p[1], 200.0, 300.0) && ways.wire_free(before, p, 250.0, 200.0) && ways.wire_free(p, after, 250.0, 200.0) && (k > 1 || src.may(p));
        let mut found = if fits(w) { Some(w) } else { None };
        let mut ring = 1;
        while found.is_none() && ring < 9 {
            for q in 0..16 {
                let a = (q as f64) * 0.39269908169872414;
                let p = [w[0] + 350.0 * (ring as f64) * cos64(a), w[1] + 350.0 * (ring as f64) * sin64(a)];
                if found.is_none() && fits(p) {
                    found = Some(p);
                }
            }
            ring += 1;
        }
        way_points[k] = match found {
            Some(p) => p,
            None => return false,
        };
    }
    let mut legs: Vec<Vec<(f64, f64)>> = Vec::new();
    for k in 0..n - 1 {
        if !ways.wire_free(way_points[k], way_points[k + 1], 200.0, 100.0) {
            return false;
        }
        match leg(ways, way_points[k], way_points[k + 1]) {
            Some(l) => legs.push(l),
            None => return false,
        }
    }
    // from here on it stands
    let gantry = out.stands.len() as u32;
    let u_yard = u;
    out.yards.push(yard_of(ways, c, u_yard));
    let g = [c[0] + u[0] * BEHIND_GANTRY, c[1] + u[1] * BEHIND_GANTRY];
    out.stands.push(stand(ways, GANTRY, g, u_yard));
    let mut last = src.stand;
    let first = way(way_points[0], way_points[1]).0;
    // the stand the line leaves becomes one that holds it at a turn
    {
        let s = &mut out.stands[src.stand as usize];
        if s.kind == PYLON {
            s.kind = ANGLE;
            let along = if first[0] * s.ux + first[1] * s.uy >= 0.0 { first } else { [-first[0], -first[1]] };
            let h = between([s.ux, s.uy], along);
            (s.ux, s.uy) = (h[0], h[1]);
        }
    }
    for k in 0..n - 1 {
        let (a, b) = (way_points[k], way_points[k + 1]);
        let (d, _) = way(a, b);
        let mut at = 0.0;
        for (m, &(s, tall)) in legs[k].iter().enumerate() {
            let is_end = m + 1 == legs[k].len();
            let mut st = if !is_end {
                stand(ways, PYLON, [a[0] + d[0] * s, a[1] + d[1] * s], d)
            } else if k + 2 == n {
                stand(ways, ANGLE, b, u_yard)
            } else {
                let next = way(b, way_points[k + 2]).0;
                let turn = d[0] * next[0] + d[1] * next[1];
                stand(ways, if turn > 0.9986 { PYLON } else { ANGLE }, b, between(d, next))
            };
            st.tall = tall;
            out.stands.push(st);
            let now = out.stands.len() as u32 - 1;
            let held = &mut out.stands[last as usize];
            if held.kind != GANTRY {
                held.tall = held.tall.max(tall);
            }
            out.spans.push(Span { a: last, b: now, sag: pylon_sag(s - at), parted: 0 });
            at = s;
            last = now;
        }
    }
    out.spans.push(Span { a: gantry, b: last, sag: GANTRY_SAG, parted: 0 });
    // lines may branch off any of these (not so sharply that the wires would go through the pylon)
    for k in gantry + 1..out.stands.len() as u32 {
        let s = out.stands[k as usize];
        if k == last {
            search.add(grid, Source { stand: k, at: [s.x, s.y], u: [s.ux, s.uy], least: -0.5, both: false }, 0.0);
        } else {
            search.add(grid, Source { stand: k, at: [s.x, s.y], u: [s.ux, s.uy], least: 0.6, both: true }, 4000.0);
        }
    }
    true
}

const TRIES: usize = 40; // places a town's line is tried at

// The tree of 110 kV lines from the station: always the town that is cheapest to join next.
fn high_lines(ways: &Ways, towns: &Vec<Town>, station: &Site, out: &mut Power) {
    // the towns to reach: the large ones of the main island
    let mut goals: Vec<[f64; 3]> = Vec::new();
    for t in towns.iter() {
        let p = [(t.cx as f64) * OMT_F, (t.cy as f64) * OMT_F, organic_radius(t)];
        if t.class == TOWN && main_dist(ways.seed.sh, ways.seed.island, p[0], p[1]) > 0.0 {
            goals.push(p);
        }
    }
    let mut first = [0.0, 0.0];
    let mut near = 1.0e30;
    for t in goals.iter() {
        let l = way([station.x, station.y], [t[0], t[1]]).1;
        if l < near {
            near = l;
            first = [t[0], t[1]];
        }
    }
    if goals.is_empty() {
        return;
    }
    let (c, p, u) = match station_yard(ways, station, first) {
        Some(y) => y,
        None => return,
    };
    let start = put_yard(ways, out, c, p, u);
    let mut grid = Grid::new(land_radius(ways.seed.island));
    let mut search = Search::new(&grid);
    search.add(&grid, Source { stand: start, at: p, u: u, least: -0.5, both: false }, 0.0);
    // the cells round each town where its line may arrive
    let mut goal_of = vec![NONE; grid.cells.len()];
    for (g, t) in goals.iter().enumerate() {
        let r = t[2] + 4000.0;
        let n = (r / CELL).ceil() as i32 + 1;
        for j in -n..n + 1 {
            for i in -n..n + 1 {
                let k = grid.of([t[0] + (i as f64) * CELL, t[1] + (j as f64) * CELL]);
                let d = way([t[0], t[1]], grid.middle(k)).1;
                if d > t[2] + 900.0 && d < r && goal_of[k] == NONE {
                    goal_of[k] = g as u32;
                }
            }
        }
    }
    let mut joined = vec![false; goals.len()];
    let mut tried: Vec<Vec<[f64; 2]>> = Vec::new();
    for _ in 0..goals.len() {
        tried.push(Vec::new());
    }
    let mut left = goals.len();
    while left > 0 {
        let k = match search.next(ways, &mut grid) {
            Some(k) => k,
            None => break,
        };
        let g = goal_of[k];
        if g == NONE || joined[g as usize] || tried[g as usize].len() >= TRIES {
            continue;
        }
        let g = g as usize;
        let at = grid.middle(k);
        if tried[g].iter().any(|p| way(*p, at).1 < 2500.0) {
            continue;
        }
        tried[g].push(at);
        let c = match town_yard(ways, &out.yards, goals[g], at) {
            Some(c) => c,
            None => continue,
        };
        let (src, pts) = search.path(&grid, k);
        if line(ways, &mut grid, &mut search, out, src, pts, c) {
            joined[g] = true;
            left -= 1;
        }
    }
    for (g, t) in goals.iter().enumerate() {
        if !joined[g] {
            out.left_out.push([t[0], t[1]]);
        }
    }
}

// ---------------------------------------------------------------- the 10 kV lines, along the roads

struct Way {
    to: u32,
    long: f64,
    road: u8,
}

// The roads as a graph of their points.
struct Lanes {
    at: Vec<[f64; 2]>,
    ways: Vec<Vec<Way>>,
    town: Vec<u32>,          // the town whose way in a point is
    gates: Vec<Vec<u32>>,    // and the points of each town
}

impl Lanes {
    fn new(ways: &Ways, towns: &Vec<Town>) -> Lanes {
        let net = ways.net;
        let mut g = Lanes { at: Vec::new(), ways: Vec::new(), town: Vec::new(), gates: Vec::new() };
        for _ in 0..towns.len() {
            g.gates.push(Vec::new());
        }
        let mut junction: Vec<u32> = Vec::new();
        for r in net.roads.iter() {
            let n = r.pts.len();
            let mut last = NONE;
            for k in 0..n {
                let p = r.pts[k];
                let id = if k == 0 { r.a } else if k + 1 == n { r.b } else { NONE };
                let end = k == 0 || k + 1 == n;
                let v = if end && id != NONE {
                    while junction.len() <= id as usize {
                        junction.push(NONE);
                    }
                    if junction[id as usize] == NONE {
                        junction[id as usize] = g.point(p);
                    }
                    junction[id as usize]
                } else {
                    let v = g.point(p);
                    // a road that ends at a town's way in
                    if end {
                        for e in net.entries.iter() {
                            if (e.x - p[0]).abs() + (e.y - p[1]).abs() < 2.0 {
                                for t in 0..towns.len() {
                                    if towns[t].tx == e.tx && towns[t].ty == e.ty {
                                        g.town[v as usize] = t as u32;
                                        g.gates[t].push(v);
                                        break;
                                    }
                                }
                                break;
                            }
                        }
                    }
                    v
                };
                if last != NONE && g.open(ways, g.at[last as usize], g.at[v as usize]) {
                    let long = way(g.at[last as usize], g.at[v as usize]).1;
                    let road = crate::isleroads::surface(r.cls);
                    g.ways[last as usize].push(Way { to: v, long: long, road: road });
                    g.ways[v as usize].push(Way { to: last, long: long, road: road });
                }
                last = v;
            }
        }
        g
    }

    fn point(&mut self, p: [f64; 2]) -> u32 {
        self.at.push(p);
        self.ways.push(Vec::new());
        self.town.push(NONE);
        self.at.len() as u32 - 1
    }

    // May poles go along this bit of road? Not into a town, a site's square or under an approach.
    fn open(&self, ways: &Ways, a: [f64; 2], b: [f64; 2]) -> bool {
        let m = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        for s in ways.squares.iter() {
            if (s[0] - m[0]).abs().max((s[1] - m[1]).abs()) < s[2] - 200.0 {
                return false;
            }
        }
        !ways.town_near(m, m, -250.0) && !ways.air_near(a, b)
    }

    // The bit of road between these two is no way for poles after all.
    fn close(&mut self, a: u32, b: u32) {
        for (p, q) in [(a, b), (b, a)] {
            let list = &mut self.ways[p as usize];
            let mut k = 0;
            while k < list.len() {
                if list[k].to == q {
                    list.remove(k);
                } else {
                    k += 1;
                }
            }
        }
    }
}

// The way from the yards to every point: how it is reached and from where (`under`: the point before; `below`: not along a road, but
// underground through a town, from one way in to another).
struct Tree {
    dist: Vec<f64>,
    under: Vec<u32>,
    below: Vec<bool>,
    road: Vec<u8>,
}

// `starts`: points a yard's line reaches, with the cost and the yard.
fn tree(g: &Lanes, starts: &Vec<(u32, f64, u32)>, towns: &Vec<Town>, supplied: &Vec<bool>) -> Tree {
    let n = g.at.len();
    let mut t = Tree { dist: vec![1.0e30; n], under: vec![NONE; n], below: vec![false; n], road: vec![0; n] };
    let mut heap = Heap { v: Vec::new() };
    let mut passed = vec![false; towns.len()];
    for &(v, cost, _) in starts.iter() {
        if cost < t.dist[v as usize] {
            t.dist[v as usize] = cost;
            heap.push(cost as f32, v);
        }
    }
    while let Some((d, v)) = heap.pop() {
        let v = v as usize;
        if d > t.dist[v] as f32 {
            continue;
        }
        let town = g.town[v];
        if town != NONE && !passed[town as usize] {
            passed[town as usize] = true;
            // (a large town has its yard: another way out of it only when there is no other way round)
            let extra = if supplied[town as usize] { UNDER_TOWN } else { 3000.0 };
            for &e in g.gates[town as usize].iter() {
                let next = t.dist[v] + extra;
                if e as usize != v && next < t.dist[e as usize] {
                    t.dist[e as usize] = next;
                    t.under[e as usize] = v as u32;
                    t.below[e as usize] = true;
                    heap.push(next as f32, e);
                }
            }
        }
        for w in g.ways[v].iter() {
            let next = t.dist[v] + w.long;
            let u = w.to as usize;
            if next < t.dist[u] {
                t.dist[u] = next;
                t.under[u] = v as u32;
                t.below[u] = false;
                t.road[u] = w.road;
                heap.push(next as f32, w.to);
            }
        }
    }
    t
}

struct Poles<'a, 'b> {
    ways: &'a Ways<'b>,
    out: Power,
    high: usize,  // the stands and spans of the 110 kV lines come first
    spans: usize,
}

impl<'a, 'b> Poles<'a, 'b> {
    // May a pole stand at p?
    fn free(&self, p: [f64; 2]) -> bool {
        let ways = self.ways;
        if ways.wet(p[0], p[1], 40.0) || ways.rect_near(p, p, 90.0) || ways.town_near(p, p, 70.0) || ways.road_gap(p[0], p[1]) < 150.0 {
            return false;
        }
        for f in ways.fields.iter() {
            if f.ok && (f.headroom(p[0], p[1]) < 1.0e6 || f.footprint_distance(p[0], p[1]) < 500.0) {
                return false;
            }
        }
        for y in self.out.yards.iter() {
            let (dx, dy) = (p[0] - y.x, p[1] - y.y);
            if (dx * y.ux + dy * y.uy).abs() < YARD.0 + 90.0 && (dy * y.ux - dx * y.uy).abs() < YARD.1 + 90.0 {
                return false;
            }
        }
        if ways.steep(p[0], p[1]) {
            return false;
        }
        // off the other poles
        for k in self.high..self.out.stands.len() {
            let s = &self.out.stands[k];
            if (s.x - p[0]).abs() < POLE_APART && (s.y - p[1]).abs() < POLE_APART {
                return false;
            }
        }
        // off the pylons, and from under their wires where those are low
        for k in 0..self.high {
            let s = &self.out.stands[k];
            if (s.x - p[0]).abs() < 350.0 && (s.y - p[1]).abs() < 350.0 {
                return false;
            }
        }
        for k in 0..self.spans {
            let s = &self.out.spans[k];
            let (a, b) = (&self.out.stands[s.a as usize], &self.out.stands[s.b as usize]);
            if seg_dist(p[0], p[1], a.x, a.y, b.x, b.y) < 250.0 {
                let (u, l) = way([a.x, a.y], [b.x, b.y]);
                let t = (((p[0] - a.x) * u[0] + (p[1] - a.y) * u[1]) / l.max(1.0)).max(0.0).min(1.0);
                if self.out.at(s, 0, t)[2] - ways.z(p[0], p[1]) < POLE_HIGH + 130.0 {
                    return false;
                }
            }
        }
        true
    }

    // May wires run from a pole at a to one at b?
    fn clear(&self, a: [f64; 2], b: [f64; 2]) -> bool {
        let ways = self.ways;
        let l = way(a, b).1;
        if l > POLE_SPAN_MOST || !ways.wire_free(a, b, 70.0, 45.0) {
            return false;
        }
        let (from, to) = (ways.z(a[0], a[1]) + POLE_ARM + PIN, ways.z(b[0], b[1]) + POLE_ARM + PIN);
        let sag = pole_sag(l);
        // well under the high-voltage wires where the two cross (a gantry's are too low for that anywhere)
        for k in 0..self.spans {
            let s = &self.out.spans[k];
            let (p, q) = (&self.out.stands[s.a as usize], &self.out.stands[s.b as usize]);
            let (c, d) = ([p.x, p.y], [q.x, q.y]);
            if crossing(a, b, c, d) {
                let den = (b[0] - a[0]) * (d[1] - c[1]) - (b[1] - a[1]) * (d[0] - c[0]);
                let t = ((c[0] - a[0]) * (d[1] - c[1]) - (c[1] - a[1]) * (d[0] - c[0])) / den;
                let v = ((c[0] - a[0]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[0] - a[0])) / den;
                if self.out.at(s, 0, v)[2] - (from + (to - from) * t - 4.0 * sag * t * (1.0 - t) + POLE_HIGH - POLE_ARM) < 120.0 {
                    return false;
                }
            }
        }
        let mut near: Vec<OPiece> = Vec::new();
        ways.net.pieces_near(a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1]), 100.0, &mut near);
        let n = (l / 100.0).ceil().max(2.0) as i32;
        for k in 1..n {
            let t = (k as f64) / (n as f64);
            let (x, y) = (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t);
            let h = from + (to - from) * t - 4.0 * sag * t * (1.0 - t);
            // (on a road the ground itself: at a bridge it is banked up)
            let low = if gap_to(&near, x, y) < 60.0 { h - ways.z(x, y) < POLE_CLEAR_ROAD } else { ways.low(x, y, h, POLE_CLEAR) };
            if low {
                return false;
            }
        }
        true
    }

    // A place for a pole beside the point `p` of a road that goes along `u`, `off` from its middle, on `side` if it can be: (where, side).
    fn beside(&self, p: [f64; 2], u: [f64; 2], off: f64, side: f64) -> Option<([f64; 2], f64)> {
        for extra in [0.0, 150.0, 350.0] {
            for s in [side, -side] {
                let q = [p[0] - u[1] * s * (off + extra), p[1] + u[0] * s * (off + extra)];
                if self.free(q) {
                    return Some((q, s));
                }
            }
        }
        None
    }

    // A place for the pole at a point of the road where the line ends or branches: before it on the way (`u`) if it can be, else anywhere
    // round it.
    fn corner(&self, p: [f64; 2], u: [f64; 2], off: f64, side: f64) -> Option<([f64; 2], f64)> {
        for back in [150.0, 450.0, 800.0, 1200.0, 1700.0] {
            if let Some(q) = self.beside([p[0] - u[0] * back, p[1] - u[1] * back], u, off, side) {
                return Some(q);
            }
        }
        for more in [0.0, 200.0, 450.0, 800.0, 1300.0] {
            for k in 0..16 {
                let a = (k as f64) * 0.39269908169872414;
                let q = [p[0] + (off + more) * cos64(a), p[1] + (off + more) * sin64(a)];
                if self.free(q) {
                    return Some((q, side));
                }
            }
        }
        None
    }

    // The first pole of a line that comes up out of the ground at the way into a town `v`, beside the road that goes on to `after`.
    fn surface(&mut self, g: &Lanes, after: &Vec<u32>, v: usize, side: f64) -> Option<(u32, f64)> {
        let at = g.at[v];
        let u = match after.first() {
            Some(&c) => way(at, g.at[c as usize]).0,
            None => return None,
        };
        let off = half_of(crate::organic::PAVED) + POLE_FROM_EDGE;
        let (q, side) = self.corner([at[0] + u[0] * 500.0, at[1] + u[1] * 500.0], u, off, side)?;
        Some((self.put(STRUT, q, u), side))
    }

    fn put(&mut self, kind: u8, p: [f64; 2], u: [f64; 2]) -> u32 {
        self.out.stands.push(stand(self.ways, kind, p, u));
        self.out.stands.len() as u32 - 1
    }

    fn join(&mut self, a: u32, b: u32) {
        let (p, q) = (&self.out.stands[a as usize], &self.out.stands[b as usize]);
        let l = way([p.x, p.y], [q.x, q.y]).1;
        self.out.spans.push(Span { a: a, b: b, sag: pole_sag(l), parted: 0 });
    }

    // Poles from the one at `from` (there already) beside the road `line` to a place `end`. Err: how far along the road it failed.
    fn fill(&mut self, from: u32, line: &Vec<[f64; 2]>, roads: &Vec<u8>, end: [f64; 2], mut side: f64) -> Result<(Vec<[f64; 2]>, f64), f64> {
        let mut along = vec![0.0f64];
        for k in 1..line.len() {
            let l = along[k - 1] + way(line[k - 1], line[k]).1;
            along.push(l);
        }
        let long = along[line.len() - 1];
        let mut s = 0.0;
        let mut last = [self.out.stands[from as usize].x, self.out.stands[from as usize].y];
        let mut out: Vec<[f64; 2]> = Vec::new();
        loop {
            let straight = way(last, end).1;
            if straight <= 2300.0 && long - s <= 2600.0 && self.clear(last, end) {
                return Ok((out, side));
            }
            let mut found = false;
            for step in [1700.0, 1450.0, 1950.0, 1200.0, 2200.0, 950.0, 2500.0, 700.0, 2900.0, 450.0, 3400.0, 4100.0, 4800.0, 5400.0] {
                let to = s + step;
                if to > long - POLE_APART {
                    continue;
                }
                let mut k = 1;
                while k + 1 < line.len() && along[k] < to {
                    k += 1;
                }
                let (u, l) = way(line[k - 1], line[k]);
                let t = (to - along[k - 1]).max(0.0).min(l);
                let p = [line[k - 1][0] + u[0] * t, line[k - 1][1] + u[1] * t];
                let off = half_of(roads[k - 1]) + band_of(roads[k - 1]) + POLE_FROM_EDGE;
                if let Some((q, w)) = self.beside(p, u, off, side) {
                    if way(q, end).1 >= POLE_APART && way(q, last).1 >= POLE_APART && self.clear(last, q) {
                        out.push(q);
                        last = q;
                        side = w;
                        s = to;
                        found = true;
                        break;
                    }
                }
            }
            if !found {
                if self.clear(last, end) {
                    return Ok((out, side));
                }
                return Err(s);
            }
        }
    }
}

fn crossing(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let s = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    s(a, b, c) * s(a, b, d) < 0.0 && s(c, d, a) * s(c, d, b) < 0.0
}

// The poles for the tree `t` to the villages `wanted`. Err: a bit of road that no poles could follow, or (NONE, v): a start at point v that no
// line can begin at.
fn string(poles: &mut Poles, g: &Lanes, t: &Tree, starts: &Vec<(u32, f64, u32)>, wanted: &Vec<u32>, side0: f64) -> Result<(), (u32, u32)> {
    let n = g.at.len();
    // the points that lie on the way to a village
    let mut used = vec![false; n];
    let mut is_end = vec![false; n];
    for &v in wanted.iter() {
        is_end[v as usize] = true;
        let mut k = v;
        while k != NONE && !used[k as usize] {
            used[k as usize] = true;
            k = t.under[k as usize];
        }
    }
    let mut after: Vec<Vec<u32>> = Vec::new();
    for _ in 0..n {
        after.push(Vec::new());
    }
    for v in 0..n {
        if used[v] && t.under[v] != NONE {
            after[t.under[v] as usize].push(v as u32);
        }
    }
    // to do: (point, the pole there, the side of the road)
    let mut todo: Vec<(u32, u32, f64)> = Vec::new();
    // where a yard's lines begin
    for v in 0..n {
        if !used[v] || t.under[v] != NONE {
            continue;
        }
        let mut yard = NONE;
        let mut below = false;
        for s in starts.iter() {
            if s.0 as usize == v && s.1 == t.dist[v] {
                if s.2 == NONE {
                    below = true;
                } else {
                    yard = s.2;
                }
            }
        }
        if yard == NONE {
            if below {
                match poles.surface(g, &after[v], v, side0) {
                    Some((k, side)) => todo.push((v as u32, k, side)),
                    None if !after[v].is_empty() => return Err((NONE, v as u32)),
                    None => {}
                }
            }
            continue;
        }
        let y = poles.out.yards[yard as usize];
        let at = g.at[v];
        let (u, far) = way([y.x, y.y], at);
        let first = [y.x + u[0] * 750.0, y.y + u[1] * 750.0];
        let lead = match poles.corner(first, u, 0.0, 1.0) {
            Some(q) => q.0,
            None => return Err((NONE, v as u32)),
        };
        let start = poles.put(STRUT, lead, u);
        // across country to the road, then on from a pole beside it
        let off = if g.ways[v].is_empty() { 500.0 } else { half_of(g.ways[v][0].road) + band_of(g.ways[v][0].road) + POLE_FROM_EDGE };
        let end = if far < 1500.0 { Some((lead, side0)) } else { poles.corner(at, u, off, side0) };
        let (end, side) = match end {
            Some(e) => e,
            None => return Err((NONE, v as u32)),
        };
        if far < 1500.0 {
            todo.push((v as u32, start, side));
            continue;
        }
        let line = vec![lead, end];
        let roads = vec![crate::organic::TRACK];
        match poles.fill(start, &line, &roads, end, side) {
            Ok((list, _)) => {
                let mut last = start;
                for q in list {
                    let k = poles.put(POLE, q, way(lead, end).0);
                    poles.join(last, k);
                    last = k;
                }
                let k = poles.put(if is_end[v] { KIOSK } else { STRUT }, end, way(lead, end).0);
                poles.join(last, k);
                todo.push((v as u32, k, side));
            }
            Err(_) => return Err((NONE, v as u32)),
        }
    }
    let mut head = 0;
    while head < todo.len() {
        let (from, pole, side) = todo[head];
        head += 1;
        for &first in after[from as usize].iter() {
            let mut v = first;
            if t.below[v as usize] {
                // under a town: the line comes up again at another way in
                if let Some((k, w)) = poles.surface(g, &after[v as usize], v as usize, side) {
                    todo.push((v, k, w));
                }
                continue;
            }
            // on to where it branches, ends or goes underground
            let mut line = vec![g.at[from as usize], g.at[v as usize]];
            let mut points = vec![from, v];
            let mut roads = vec![t.road[v as usize]];
            while !is_end[v as usize] && after[v as usize].len() == 1 && !t.below[after[v as usize][0] as usize] {
                v = after[v as usize][0];
                line.push(g.at[v as usize]);
                points.push(v);
                roads.push(t.road[v as usize]);
            }
            let (u, l) = way(line[line.len() - 2], line[line.len() - 1]);
            let off = half_of(t.road[v as usize]) + band_of(t.road[v as usize]) + POLE_FROM_EDGE;
            let here = [poles.out.stands[pole as usize].x, poles.out.stands[pole as usize].y];
            // a branch point right after the last: the same pole serves
            if !is_end[v as usize] && l < 600.0 && line.len() == 2 {
                todo.push((v, pole, side));
                continue;
            }
            let (end, w) = match poles.corner(g.at[v as usize], u, off, side) {
                Some(e) => e,
                None => return Err((points[points.len() - 2], v)),
            };
            if way(here, end).1 < 500.0 && !is_end[v as usize] {
                todo.push((v, pole, side));
                continue;
            }
            match poles.fill(pole, &line, &roads, end, side) {
                Ok((list, _)) => {
                    let mut last = pole;
                    for q in list {
                        let k = poles.put(POLE, q, u);
                        poles.join(last, k);
                        last = k;
                    }
                    let k = poles.put(if is_end[v as usize] { KIOSK } else { STRUT }, end, u);
                    poles.join(last, k);
                    todo.push((v, k, w));
                }
                Err(s) => {
                    let mut k = 1;
                    let mut run = 0.0;
                    while k + 1 < line.len() && run + way(line[k - 1], line[k]).1 < s + 900.0 {
                        run += way(line[k - 1], line[k]).1;
                        k += 1;
                    }
                    return Err((points[k - 1], points[k]));
                }
            }
        }
    }
    Ok(())
}

// Each pole looks along its wires, half way where they turn; one where they turn sharply has a strut.
fn face_poles(out: &mut Power, from: usize) {
    let n = out.stands.len();
    let mut first: Vec<[f64; 2]> = vec![[0.0, 0.0]; n]; // the way in
    let mut onward: Vec<[f64; 2]> = vec![[0.0, 0.0]; n];
    let mut held = vec![0u32; n];
    for s in out.spans.iter() {
        let (a, b) = (s.a as usize, s.b as usize);
        if a < from {
            continue;
        }
        let u = way([out.stands[a].x, out.stands[a].y], [out.stands[b].x, out.stands[b].y]).0;
        first[b] = u;
        onward[a] = u;
        held[a] += 1;
        held[b] += 1;
    }
    for k in from..n {
        let (a, b) = (first[k], onward[k]);
        let none = |v: [f64; 2]| v[0] == 0.0 && v[1] == 0.0;
        let u = if none(a) && none(b) {
            continue;
        } else if none(a) {
            b
        } else if none(b) {
            a
        } else {
            between(a, b)
        };
        let st = &mut out.stands[k];
        (st.ux, st.uy) = (u[0], u[1]);
        if st.kind == POLE && held[k] == 2 && a[0] * b[0] + a[1] * b[1] < 0.82 {
            st.kind = STRUT;
        }
    }
}

fn low_lines(ways: &Ways, towns: &Vec<Town>, out: Power) -> Power {
    let mut g = Lanes::new(ways, towns);
    // which towns have their yard, and where a yard's line can get to a road
    let mut supplied = vec![false; towns.len()];
    let mut villages: Vec<usize> = Vec::new();
    for k in 0..towns.len() {
        let t = &towns[k];
        let p = [(t.cx as f64) * OMT_F, (t.cy as f64) * OMT_F];
        if main_dist(ways.seed.sh, ways.seed.island, p[0], p[1]) <= 0.0 {
            continue;
        }
        if t.class == TOWN {
            let mut left = false;
            for l in out.left_out.iter() {
                left = left || *l == p;
            }
            supplied[k] = !left && !out.yards.is_empty();
        } else {
            villages.push(k);
        }
    }
    let mut starts: Vec<(u32, f64, u32)> = Vec::new();
    for (n, y) in out.yards.iter().enumerate() {
        let c = [y.x, y.y];
        let mut near: Vec<(f64, u32)> = Vec::new();
        for v in 0..g.at.len() {
            let d = way(c, g.at[v]).1;
            if d < 16_000.0 && !g.ways[v].is_empty() {
                near.push((d, v as u32));
            }
        }
        near.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.cmp(&b.1)));
        // a few of the nearest, not all on one stretch of road
        let mut taken: Vec<[f64; 2]> = Vec::new();
        for &(d, v) in near.iter() {
            let at = g.at[v as usize];
            if taken.len() >= 6 {
                break;
            }
            if taken.iter().any(|p| way(*p, at).1 < 3000.0) {
                continue;
            }
            let u = way(c, at).0;
            let from = [c[0] + u[0] * 800.0, c[1] + u[1] * 800.0];
            if ways.wire_free(from, at, 100.0, 0.0) {
                starts.push((v, d * 1.5 + 500.0, n as u32));
                taken.push(at);
            }
        }
    }
    for k in 0..towns.len() {
        if supplied[k] {
            for &e in g.gates[k].iter() {
                starts.push((e, UNDER_TOWN, NONE)); // underground from its yard, when no road from there comes this way
            }
        }
    }
    let side0 = if roll(ways.seed, "power-side", 0.0, 0.0).next() < 0.5 { 1.0 } else { -1.0 };
    let (high, spans) = (out.stands.len(), out.spans.len());
    let mut poles = Poles { ways: ways, out: out, high: high, spans: spans };
    // (a bit of road where no poles get along is shut, or a start that does not work given up, and the way found again)
    for _ in 0..60 {
        poles.out.stands.truncate(high);
        poles.out.spans.truncate(spans);
        let t = tree(&g, &starts, towns, &supplied);
        let mut wanted: Vec<u32> = Vec::new();
        for &k in villages.iter() {
            let mut best = NONE;
            for &e in g.gates[k].iter() {
                // (a way in that the line comes to by road, not from the other side of the village)
                if t.dist[e as usize] < 1.0e29 && !t.below[e as usize] && (best == NONE || t.dist[e as usize] < t.dist[best as usize]) {
                    best = e;
                }
            }
            if best != NONE {
                wanted.push(best);
            }
        }
        match string(&mut poles, &g, &t, &starts, &wanted, side0) {
            Ok(()) => break,
            Err((NONE, v)) => {
                let mut k = 0;
                while k < starts.len() {
                    if starts[k].0 == v {
                        starts.remove(k);
                    } else {
                        k += 1;
                    }
                }
            }
            Err((a, b)) => g.close(a, b),
        }
    }
    face_poles(&mut poles.out, high);
    poles.out
}

// ---------------------------------------------------------------- what the years did

fn years(ways: &Ways, out: &mut Power) {
    let seed = ways.seed;
    // one pylon of the island lies on its side, well clear of roads, houses and water
    let mut falls: Option<(f64, usize)> = None;
    for k in 0..out.stands.len() {
        let s = out.stands[k];
        if s.kind != PYLON {
            continue;
        }
        let p = [s.x, s.y];
        if ways.road_gap(s.x, s.y) < 1300.0 || ways.rect_near(p, p, 1300.0) || ways.wet(s.x, s.y, 1000.0) || ways.town_near(p, p, 1300.0) {
            continue;
        }
        let r = roll(seed, "power-fall", s.x, s.y).next();
        if falls.map_or(true, |f| r < f.0) {
            falls = Some((r, k));
        }
    }
    if let Some((_, k)) = falls {
        out.stands[k].fate = DOWN;
    }
    // poles that lean or are broken off
    for k in 0..out.stands.len() {
        let s = out.stands[k];
        if s.kind != POLE {
            continue;
        }
        let mut rng = roll(seed, "power-pole", s.x, s.y);
        let r = rng.next();
        let tip = (0.07 + 0.09 * rng.next()) * if rng.next() < 0.5 { -1.0 } else { 1.0 };
        if r < 1.0 / 40.0 {
            out.stands[k].fate = DOWN;
        } else if r < 1.0 / 40.0 + 1.0 / 12.0 {
            out.stands[k].fate = LEANS;
            out.stands[k].tip = tip;
        }
    }
    for k in 0..out.spans.len() {
        let s = out.spans[k];
        let (a, b) = (out.stands[s.a as usize], out.stands[s.b as usize]);
        let all = (1u8 << a.wires().min(b.wires())) - 1;
        if a.fate == DOWN || b.fate == DOWN {
            out.spans[k].parted = all;
        } else if a.high_voltage() && a.kind != GANTRY && b.kind != GANTRY {
            let mut rng = roll(seed, "power-part", a.x + b.x, a.y + b.y);
            if rng.next() < 1.0 / 12.0 {
                out.spans[k].parted = 1 << ((rng.next() * 3.0) as u8);
            }
        }
    }
    // a stork's nest on a pole near some villages
    for k in 0..out.stands.len() {
        let s = out.stands[k];
        if s.kind != KIOSK {
            continue;
        }
        let mut rng = roll(seed, "power-stork", s.x, s.y);
        if rng.next() >= 0.35 {
            continue;
        }
        let mut best: Option<(f64, usize)> = None;
        for m in 0..out.stands.len() {
            let p = &out.stands[m];
            if p.kind == POLE && p.fate == WHOLE && (p.x - s.x).abs() < 6000.0 && (p.y - s.y).abs() < 6000.0 {
                let r = roll(seed, "power-nest", p.x, p.y).next();
                if best.map_or(true, |b| r < b.0) {
                    best = Some((r, m));
                }
            }
        }
        if let Some((_, m)) = best {
            out.stands[m].nest = true;
        }
    }
}

// The wires as they hang now, against the ground: a pylon goes up where they are low, a leaning pole that brings them low stands straight.
// (The wires of upright poles were looked at when they were strung.)
fn last_look(ways: &Ways, out: &mut Power) {
    for _ in 0..3 {
        let mut moved = false;
        for k in 0..out.spans.len() {
            let s = out.spans[k];
            let (a, b) = (s.a as usize, s.b as usize);
            let high = out.stands[a].high_voltage();
            if !high && out.stands[a].fate != LEANS && out.stands[b].fate != LEANS {
                continue;
            }
            let l = way([out.stands[a].x, out.stands[a].y], [out.stands[b].x, out.stands[b].y]).1;
            let n = (l / 90.0).ceil().max(2.0) as i32;
            let mut low: f64 = 1.0e9;
            let mut near: Vec<OPiece> = Vec::new();
            if !high {
                let (p, q) = (out.stands[a], out.stands[b]);
                ways.net.pieces_near(p.x.min(q.x), p.y.min(q.y), p.x.max(q.x), p.y.max(q.y), 200.0, &mut near);
            }
            for w in 0..out.wires(&s) {
                if s.parted & (1 << w) != 0 {
                    continue;
                }
                for i in 0..n + 1 {
                    let p = out.at(&s, w, (i as f64) / (n as f64));
                    let mut h = p[2] - land(ways.seed, p[0], p[1]);
                    // (over a road as if 30 lower, and on the ground itself: it must be higher there)
                    let road = !high && gap_to(&near, p[0], p[1]) < 60.0;
                    if road {
                        h = p[2] - ways.z(p[0], p[1]) - 30.0;
                    } else if h < if high { 240.0 } else { 160.0 } {
                        h = p[2] - ways.z(p[0], p[1]);
                    }
                    low = low.min(h);
                }
            }
            if high && low < 238.0 {
                let up = ((238.0 - low) * 1.3 / 10.0).ceil() * 10.0;
                for e in [a, b] {
                    if out.stands[e].kind <= ANGLE && out.stands[e].tall < TALL_MOST {
                        out.stands[e].tall = (out.stands[e].tall + up).min(TALL_MOST);
                        moved = true;
                    }
                }
            } else if !high && low < 155.0 {
                for e in [a, b] {
                    if out.stands[e].fate == LEANS {
                        out.stands[e].fate = WHOLE;
                        out.stands[e].tip = 0.0;
                        moved = true;
                    }
                }
            }
        }
        if !moved {
            break;
        }
    }
}

// `sites` with the places' squares among them; `fields`: the airfields the island keeps.
pub fn build(seed: &Seed, water: &IsleRivers, towns: &Vec<Town>, fields: &Vec<Airfield>, sites: &Vec<Site>, net: &IsleRoads) -> Option<Power> {
    let station = sites.iter().find(|s| s.kind == NUCLEAR)?;
    if main_dist(seed.sh, seed.island, station.x, station.y) <= 0.0 {
        return None;
    }
    let ways = Ways::new(seed, water, towns, fields, sites, net);
    let mut out = Power { stands: Vec::new(), spans: Vec::new(), yards: Vec::new(), left_out: Vec::new() };
    high_lines(&ways, towns, station, &mut out);
    if out.yards.is_empty() {
        return None;
    }
    let mut out = low_lines(&ways, towns, out);
    years(&ways, &mut out);
    last_look(&ways, &mut out);
    Some(out)
}
