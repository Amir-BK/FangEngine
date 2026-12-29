// worldgen::organic - organic towns for the world: instead of the lattice streets and the lots of the grid, a town gets a
// free-angle street layout (organic_streets.rs) grown from the roads that reach it, lots along the streets, and the
// pieces a mesher needs. Everything here is a pure function of the seed and the town, computed once per town and cached
// (OrganicCache), so that the many chunks a town spans all read the same plan.
//
// Gates: of the four connectors that end at a town's hub (to the next regions east and south, from the ones west and north)
// each is followed outward cell by cell from the hub. The first lattice cell at least `limit` (the town's radius,
// roads::organic_radius) from the centre is where the lattice road resumes (the lattice drops every connector cell closer
// than that, roads.rs); the gate is the point where the road crosses the circle, and a stub (grid style road) joins the two.
// A town without connectors gets the layout's own spokes.
//
// World coordinates throughout (game units). Street widths: the layout's `w` (340 for a side street) is scaled to the
// asphalt of a grid street (2 x ROAD_HW wide); the kerb band (shoulder) is 25 wider on each side.

use crate::hash::Seed;
use crate::organic_rng::Mulberry;
use crate::organic_streets::{Frontage, Gate, Growing, Layout, Pt, COUNTRY, HIGHWAY};
use crate::roads::{connector, dir_x, dir_y, hub, is_large, organic_radius, Town, KERB_W, OMT, OMT_F, ROAD_HW};
use crate::terrain::altitude_at;
use crate::zones::{lakes_depth, regions_near, LakeCache, Lakes, CHUNK_F};

pub const SHOULDER: f64 = KERB_W; // the kerb band beyond the asphalt, each side
pub const GATE_HW: f64 = ROAD_HW; // half the asphalt of the connector roads
pub const MAX_LOTS: usize = 1400;
// The plans kept. The distant houses and streets read every organic town within their radius (about 130 of them in a flight at 12 km);
// a plan is about 10 KB (25 KB at the most seen).
pub const TOWN_SLOTS: usize = 256;

// Half the asphalt width of a street whose layout width is `w`.
pub fn half_width(w: f64) -> f64 {
    w * (ROAD_HW / 340.0)
}

// What a piece of road is (OPiece::road, ONode::road): a town's street, with a pavement on each side; or outside the towns, the roads of
// isleroads.rs: a highway or a country road (asphalt), a gravel road, a dirt track.
pub const STREET: u8 = 0;
pub const MAJOR: u8 = 1;
pub const PAVED: u8 = 2;
pub const GRAVEL: u8 = 3;
pub const TRACK: u8 = 4;

// Half the width of what is driven on, for the roads outside the towns.
pub fn half_of(road: u8) -> f64 {
    [ROAD_HW, 160.0, ROAD_HW, 105.0, 80.0][road as usize]
}

// The band beside it: the pavement, or the shoulder. (With it a road must not be much wider to each side than terrain.rs's CAUSEWAY less the
// diagonal of a cell, or a bridge's deck sags at its edge.)
pub fn band_of(road: u8) -> f64 {
    [SHOULDER, 30.0, 30.0, 20.0, 10.0][road as usize]
}

// A straight piece of street, centre line (x1, y1)-(x2, y2), asphalt half width hw. The centre dashes run from d0 to d1
// along it (d1 <= d0: none).
#[derive(Clone, Copy)]
pub struct OPiece {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub hw: f64,
    pub d0: f64,
    pub d1: f64,
    pub road: u8,
    pub along: f64, // how far along its road it begins (outside the towns: what runs along a road carries on from piece to piece)
}

// Where pieces meet. kind 1: two pieces carry on (or a gate): a wedge fills the gap on the outside of the bend, between the
// ends of the pieces; (ax, ay) is the direction of travel arriving, (bx, by) leaving, with half widths hwa and hwb.
// kind 2: a junction or a dead end, filled by a disc of radius hw.
#[derive(Clone, Copy)]
pub struct ONode {
    pub x: f64,
    pub y: f64,
    pub kind: i32,
    pub hw: f64,
    pub ax: f64,
    pub ay: f64,
    pub bx: f64,
    pub by: f64,
    pub hwa: f64,
    pub hwb: f64,
    pub gate: bool,
    pub road: u8, // the greatest of its roads
}

// Where a connector (lattice road) meets the organic town: the road crosses the town's circle at (gx, gy), going on into
// town along (dx, dy); the lattice road resumes at cell (kx, ky), with the dropped lattice cell in direction `back` from it.
#[derive(Clone, Copy)]
pub struct OGate {
    pub gx: f64,
    pub gy: f64,
    pub dx: f64,
    pub dy: f64,
    pub kx: i32,
    pub ky: i32,
    pub back: i32,
}

// A lot: the frame of the house on it as the building generator uses it (origin (x, y), front direction (fx, fy) toward the
// street, lateral (-fy, fx); the house spans a in [shift - w / 2, shift + w / 2] and b in [front_b - d, front_b]), the pad
// height, and the pad rectangle (centre, half extents) the terrain is flattened to.
#[derive(Clone, Copy)]
pub struct OLot {
    pub civic: u8,
    pub through: bool,
    pub x: f64,
    pub y: f64,
    pub fx: f64,
    pub fy: f64,
    pub w: f64,
    pub d: f64,
    pub front_b: f64,
    pub shift: f64,
    pub alt: f64,
    pub idx: i32,
    pub tx: i32,
    pub ty: i32,
    pub px: f64,
    pub py: f64,
    pub phw: f64,
    pub phd: f64,
}

pub struct OrganicTown {
    pub live: bool,
    pub sh: u32,
    pub island: u32,
    pub tx: i32,
    pub ty: i32,
    pub laid: bool, // Seed::laid
    pub ok: bool,
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
    pub pieces: Vec<OPiece>,
    pub nodes: Vec<ONode>,
    pub gates: Vec<OGate>,
    pub lots: Vec<OLot>,
    pub stamp: u32,
}

impl OrganicTown {
    pub fn empty() -> OrganicTown {
        OrganicTown { live: false, sh: 0, island: 0, tx: 0, ty: 0, laid: false, ok: false, cx: 0.0, cy: 0.0, r: 0.0, pieces: Vec::new(), nodes: Vec::new(), gates: Vec::new(), lots: Vec::new(), stamp: 0 }
    }
}

pub struct OrganicCache {
    pub slots: Vec<OrganicTown>,
    pub tick: u32,
    pub entries: Vec<crate::isleroads::Entry>, // where the roads of isleroads.rs come into the towns (Cache::ready_isle)
    job: Option<Job>, // a plan that is being made (`step`)
}

impl OrganicCache {
    pub fn new() -> OrganicCache {
        let mut slots: Vec<OrganicTown> = Vec::new();
        for _i in 0..TOWN_SLOTS {
            slots.push(OrganicTown::empty());
        }
        OrganicCache { slots: slots, tick: 0, entries: Vec::new(), job: None }
    }

    pub fn is_cached(&self, seed: &Seed, tx: i32, ty: i32) -> bool {
        for i in 0..TOWN_SLOTS {
            let s = &self.slots[i];
            if s.live && s.sh == seed.sh && s.island == seed.island && s.laid == seed.laid() && s.tx == tx && s.ty == ty {
                return true;
            }
        }
        false
    }

    // Index of the plan of the town of region (tx, ty), made when it is not cached.
    pub fn slot(&mut self, seed: &Seed, lakes: &mut LakeCache, t: &Town) -> usize {
        for i in 0..TOWN_SLOTS {
            let s = &self.slots[i];
            if s.live && s.sh == seed.sh && s.island == seed.island && s.laid == seed.laid() && s.tx == t.tx && s.ty == t.ty {
                self.tick = self.tick.wrapping_add(1);
                self.slots[i].stamp = self.tick;
                return i;
            }
        }
        // (one that was begun is finished)
        let mut job = match self.job.take() {
            Some(j) if j.is_for(seed, t.tx, t.ty) => j,
            other => {
                self.job = other;
                Job::new(seed, t, &self.entries)
            }
        };
        while !job.step(seed, lakes) {}
        self.put(job.plan)
    }

    // One step of a plan (some 3 ms), for a caller that found that of town `t` missing: a large town takes 5 to 15 ms, too long for
    // a frame. One that has been begun goes on first, whatever its town, so that callers that ask for different towns never put each other's off.
    pub fn step(&mut self, seed: &Seed, lakes: &mut LakeCache, t: &Town) {
        let mut job = match self.job.take() {
            Some(j) if j.is_for(seed, j.t.tx, j.t.ty) && !self.is_cached(seed, j.t.tx, j.t.ty) => j,
            _ => {
                if self.is_cached(seed, t.tx, t.ty) {
                    return;
                }
                Job::new(seed, t, &self.entries)
            }
        };
        if job.step(seed, lakes) {
            self.put(job.plan);
        } else {
            self.job = Some(job);
        }
    }

    fn put(&mut self, mut plan: OrganicTown) -> usize {
        let mut victim = 0usize;
        for i in 0..TOWN_SLOTS {
            if !self.slots[i].live {
                victim = i;
                break;
            }
            if self.slots[i].stamp < self.slots[victim].stamp {
                victim = i;
            }
        }
        self.tick = self.tick.wrapping_add(1);
        plan.stamp = self.tick;
        self.slots[victim] = plan;
        victim
    }
}

// ---------------------------------------------------------------- small geometry

fn point_seg(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let vx = bx - ax;
    let vy = by - ay;
    let l2 = vx * vx + vy * vy;
    let mut t = 0.0;
    if l2 > 0.0 {
        t = (((px - ax) * vx + (py - ay) * vy) / l2).min(1.0).max(0.0);
    }
    let dx = px - (ax + t * vx);
    let dy = py - (ay + t * vy);
    (dx * dx + dy * dy).sqrt()
}

fn ccw(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64) -> f64 {
    (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
}

// Distance between two segments (0 if they cross).
pub fn seg_seg(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64, dx: f64, dy: f64) -> f64 {
    let d1 = ccw(ax, ay, bx, by, cx, cy);
    let d2 = ccw(ax, ay, bx, by, dx, dy);
    let d3 = ccw(cx, cy, dx, dy, ax, ay);
    let d4 = ccw(cx, cy, dx, dy, bx, by);
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0)) && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0)) {
        return 0.0;
    }
    let mut m = point_seg(ax, ay, cx, cy, dx, dy);
    m = m.min(point_seg(bx, by, cx, cy, dx, dy));
    m = m.min(point_seg(cx, cy, ax, ay, bx, by));
    m = m.min(point_seg(dx, dy, ax, ay, bx, by));
    m
}

// Distance from the rectangle (centre (cx, cy), unit axes (ux, uy) and (-uy, ux), half extents hu, hv) to the segment A-B.
pub fn rect_seg(cx: f64, cy: f64, ux: f64, uy: f64, hu: f64, hv: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let vx = -uy;
    let vy = ux;
    let a_u = (ax - cx) * ux + (ay - cy) * uy;
    let a_v = (ax - cx) * vx + (ay - cy) * vy;
    let b_u = (bx - cx) * ux + (by - cy) * uy;
    let b_v = (bx - cx) * vx + (by - cy) * vy;
    // Liang-Barsky: does any part of the segment lie inside?
    let du = b_u - a_u;
    let dv = b_v - a_v;
    let mut t0 = 0.0;
    let mut t1 = 1.0;
    let mut inside = true;
    for k in 0..4 {
        let (p, q) = if k == 0 {
            (-du, a_u + hu)
        } else if k == 1 {
            (du, hu - a_u)
        } else if k == 2 {
            (-dv, a_v + hv)
        } else {
            (dv, hv - a_v)
        };
        if p == 0.0 {
            if q < 0.0 {
                inside = false;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    inside = false;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    inside = false;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    if inside && t0 <= t1 {
        return 0.0;
    }
    // disjoint: the nearest approach is an end of the segment to the rectangle, or a corner to the segment
    let mut m = 1.0e18;
    for e in 0..2 {
        let (pu, pv) = if e == 0 { (a_u, a_v) } else { (b_u, b_v) };
        let ex = (pu.abs() - hu).max(0.0);
        let ey = (pv.abs() - hv).max(0.0);
        let d = (ex * ex + ey * ey).sqrt();
        if d < m {
            m = d;
        }
    }
    for k in 0..4 {
        let su = if k & 1 == 0 { hu } else { -hu };
        let sv = if k & 2 == 0 { hv } else { -hv };
        let d = point_seg(su, sv, a_u, a_v, b_u, b_v);
        if d < m {
            m = d;
        }
    }
    m
}

// Conservative axis-aligned bounding box [min_x, min_y, max_x, max_y] of an oriented rectangle [cx, cy, ux, uy, hu, hv].
fn rect_aabb(c: &[f64; 6]) -> [f64; 4] {
    let ux = c[2].abs();
    let uy = c[3].abs();
    let ex = c[4] * ux + c[5] * uy + 1.0e-9;
    let ey = c[4] * uy + c[5] * ux + 1.0e-9;
    [c[0] - ex, c[1] - ey, c[0] + ex, c[1] + ey]
}

fn rects_overlap_sat(c1: &[f64; 6], c2: &[f64; 6]) -> bool {
    // c = [cx, cy, ux, uy, hu, hv]
    let dx = c2[0] - c1[0];
    let dy = c2[1] - c1[1];
    for k in 0..4 {
        let (ax, ay) = if k == 0 {
            (c1[2], c1[3])
        } else if k == 1 {
            (-c1[3], c1[2])
        } else if k == 2 {
            (c2[2], c2[3])
        } else {
            (-c2[3], c2[2])
        };
        let dist = (dx * ax + dy * ay).abs();
        let r1 = c1[4] * (c1[2] * ax + c1[3] * ay).abs() + c1[5] * (-c1[3] * ax + c1[2] * ay).abs();
        let r2 = c2[4] * (c2[2] * ax + c2[3] * ay).abs() + c2[5] * (-c2[3] * ax + c2[2] * ay).abs();
        if dist > r1 + r2 {
            return false;
        }
    }
    true
}

// Do two rectangles (centre, unit axis, half extents) overlap (separating axis test)?
pub fn rects_overlap(c1: &[f64; 6], c2: &[f64; 6]) -> bool {
    let a1 = rect_aabb(c1);
    let a2 = rect_aabb(c2);
    if a1[2] < a2[0] || a1[0] > a2[2] || a1[3] < a2[1] || a1[1] > a2[3] {
        return false;
    }
    rects_overlap_sat(c1, c2)
}

// Distance from (x, y) to the nearest lake cover rectangle, 1e12 when none (Ctx::water_dist).
fn water_dist(rects: &Vec<[f64; 4]>, x: f64, y: f64) -> f64 {
    let mut d = 1.0e12;
    for i in 0..rects.len() {
        let r = rects[i];
        let dx = (r[0] - x).max(x - r[2]).max(0.0);
        let dy = (r[1] - y).max(y - r[3]).max(0.0);
        let e = (dx * dx + dy * dy).sqrt();
        if e < d {
            d = e;
            if d == 0.0 {
                return 0.0;
            }
        }
    }
    d
}

// ---------------------------------------------------------------- gates

fn sgn(v: i32) -> i32 {
    if v > 0 {
        return 1;
    }
    if v < 0 {
        return -1;
    }
    0
}

// The direction index (0 N, 1 E, 2 S, 3 W) of a lattice step.
fn dir_index(sx: i32, sy: i32) -> i32 {
    for d in 0..4 {
        if dir_x(d) == sx && dir_y(d) == sy {
            return d;
        }
    }
    0
}

// Follows the cells of one connector away from the town's hub (`rev`: the town is at the end of the connector) to the first one
// at least `limit` from the centre, and adds the gate there.
fn follow(runs: &crate::roads::Runs, rev: bool, t: &Town, limit: f64, out: &mut Vec<OGate>) {
    if runs.n == 0 {
        return;
    }
    let cxw = (t.cx as f64) * OMT_F;
    let cyw = (t.cy as f64) * OMT_F;
    let mut prev_x = t.cx;
    let mut prev_y = t.cy;
    let mut have = false;
    for ri in 0..runs.n {
        let k = if rev { runs.n - 1 - ri } else { ri };
        let r = runs.r[k];
        let (x0, y0, x1, y1) = if rev { (r[2], r[3], r[0], r[1]) } else { (r[0], r[1], r[2], r[3]) };
        let sx = sgn(x1 - x0);
        let sy = sgn(y1 - y0);
        let mut x = x0;
        let mut y = y0;
        loop {
            if !(have && x == prev_x && y == prev_y) {
                let dx = ((x - t.cx) as f64) * OMT_F;
                let dy = ((y - t.cy) as f64) * OMT_F;
                if dx * dx + dy * dy >= limit * limit {
                    if !have {
                        return;
                    }
                    // the crossing on the segment from the last cell inside (prev) to this one
                    let ux = sgn(x - prev_x);
                    let uy = sgn(y - prev_y);
                    if ux * ux + uy * uy != 1 {
                        return;
                    }
                    let wx = ((prev_x - t.cx) as f64) * OMT_F;
                    let wy = ((prev_y - t.cy) as f64) * OMT_F;
                    let wu = wx * (ux as f64) + wy * (uy as f64);
                    let disc = wu * wu - (wx * wx + wy * wy - limit * limit);
                    let s = -wu + disc.max(0.0).sqrt();
                    let gx = (cxw + wx + (ux as f64) * s + 0.5).floor();
                    let gy = (cyw + wy + (uy as f64) * s + 0.5).floor();
                    out.push(OGate { gx: gx, gy: gy, dx: -(ux as f64), dy: -(uy as f64), kx: x, ky: y, back: dir_index(-ux, -uy) });
                    return;
                }
                prev_x = x;
                prev_y = y;
                have = true;
            }
            if x == x1 && y == y1 {
                break;
            }
            x += sx;
            y += sy;
        }
    }
    // never left the circle (cannot happen with the hubs 12 cells apart)
}

// The gates of a town: its connectors cut at the radius.
pub fn town_gates(seed: &Seed, t: &Town, limit: f64) -> Vec<OGate> {
    let mut out: Vec<OGate> = Vec::new();
    let a = (t.cx, t.cy);
    let e = hub(seed, t.tx + 1, t.ty);
    let s = hub(seed, t.tx, t.ty + 1);
    let w = hub(seed, t.tx - 1, t.ty);
    let n = hub(seed, t.tx, t.ty - 1);
    let east = connector(seed, a.0, a.1, e.0, e.1, true);
    follow(&east, false, t, limit, &mut out);
    let south = connector(seed, a.0, a.1, s.0, s.1, false);
    follow(&south, false, t, limit, &mut out);
    let west = connector(seed, w.0, w.1, a.0, a.1, true);
    follow(&west, true, t, limit, &mut out);
    let north = connector(seed, n.0, n.1, a.0, a.1, false);
    follow(&north, true, t, limit, &mut out);
    out
}

// ---------------------------------------------------------------- the plan of a town

fn unit(x: f64, y: f64) -> (f64, f64) {
    let l = (x * x + y * y).sqrt();
    if l < 1.0e-9 {
        return (1.0, 0.0);
    }
    (x / l, y / l)
}

struct Fr {
    cum: Vec<f64>,
}

// The point of a polyline at distance s along it, and the unit tangent there.
fn polyline_at(pts: &Vec<Pt>, fr: &Fr, s: f64) -> (f64, f64, f64, f64) {
    let n = pts.len();
    let mut k = 0usize;
    while k + 2 < n && fr.cum[k + 1] < s {
        k += 1;
    }
    let a = pts[k];
    let b = pts[k + 1];
    let seg = fr.cum[k + 1] - fr.cum[k];
    let mut t = 0.0;
    if seg > 0.0 {
        t = ((s - fr.cum[k]) / seg).min(1.0).max(0.0);
    }
    let (tx, ty) = unit(b.x - a.x, b.y - a.y);
    (a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, tx, ty)
}

// A plan that is being made. A step does a bounded amount of work, counted and not timed, and the steps are the same whoever asks for them:
// a plan never depends on how it came about.
struct Job {
    t: Town,
    plan: OrganicTown, // in local coordinates until it is done
    stage: i32,
    gl: Vec<Gate>,
    begun: Mulberry, // the streets'
    streets: Option<Growing>,
    more: i32, // layouts to try yet
    near: Vec<(i32, i32)>, // the regions of the lakes round the town
    lakes: Lakes,          // those lakes, for the lots: a copy, as others use the cache between two steps
    rects: Vec<[f64; 4]>,
    frontages: Vec<Frontage>,
    at: usize, // the next of them, or of `near`
    piece_aabbs: Vec<[f64; 4]>, // conservative padded AABBs of plan.pieces for Place::fits
    boxes: Vec<[f64; 6]>, // Place::boxes
    box_aabbs: Vec<[f64; 4]>, // Place::box_aabbs
    rng: Mulberry,        // the lots'
}

const GATES: i32 = 0;
const STREETS: i32 = 1;
const LAKES: i32 = 2;
const LOTS: i32 = 3;
const STEP: i32 = 2500; // what a step costs, about, in microseconds; its last turn may be a road or a lake that takes 5 ms

fn streets_of(rng: Mulberry, gl: &Vec<Gate>, limit: f64) -> Growing {
    let none: Vec<Pt> = Vec::new();
    Growing::new(rng, gl, limit, limit * 0.92, 4, false, &none)
}

impl Job {
    // (`entries`: for a seed with `laid`, the ends of the roads that reach the towns.)
    fn new(seed: &Seed, t: &Town, entries: &Vec<crate::isleroads::Entry>) -> Job {
        let limit = organic_radius(t);
        let cxw = (t.cx as f64) * OMT_F;
        let cyw = (t.cy as f64) * OMT_F;
        let mut gates: Vec<OGate> = Vec::new();
        let mut gl: Vec<Gate> = Vec::new();
        if seed.laid() {
            for i in 0..entries.len() {
                let e = entries[i];
                if e.tx == t.tx && e.ty == t.ty {
                    gates.push(OGate { gx: e.x, gy: e.y, dx: e.dx, dy: e.dy, kx: 0, ky: 0, back: 0 });
                    gl.push(Gate::new(e.x - cxw, e.y - cyw, e.dx, e.dy, if e.cls == HIGHWAY { HIGHWAY } else { COUNTRY }));
                }
            }
        } else {
            gates = town_gates(seed, t, limit);
            for i in 0..gates.len() {
                let g = gates[i];
                gl.push(Gate::new(g.gx - cxw, g.gy - cyw, g.dx, g.dy, COUNTRY));
            }
        }
        let mut key = seed.key();
        key.word("organic");
        key.int(t.tx as i64);
        key.int(t.ty as i64);
        let streets = Mulberry { a: key.hash() };
        let mut key = seed.key();
        key.word("olots");
        key.int(t.tx as i64);
        key.int(t.ty as i64);
        let plan = OrganicTown { live: true, sh: seed.sh, island: seed.island, tx: t.tx, ty: t.ty, laid: seed.laid(), ok: true, cx: cxw, cy: cyw, r: limit, pieces: Vec::new(), nodes: Vec::new(), gates: gates, lots: Vec::new(), stamp: 0 };
        // (now and then a hamlet with one road to it is left without a street: another draw)
        Job { t: *t, plan: plan, stage: GATES, gl: gl, begun: streets, streets: None, more: if seed.laid() { 8 } else { 0 }, near: Vec::new(), lakes: Lakes::none(), rects: Vec::new(), frontages: Vec::new(), at: 0, piece_aabbs: Vec::new(), boxes: Vec::new(), box_aabbs: Vec::new(), rng: Mulberry { a: key.hash() } }
    }

    fn is_for(&self, seed: &Seed, tx: i32, ty: i32) -> bool {
        let p = &self.plan;
        p.sh == seed.sh && p.island == seed.island && p.laid == seed.laid() && p.tx == tx && p.ty == ty
    }

    // What the next turn costs, about, in microseconds.
    fn cost(&self, seed: &Seed, lc: &LakeCache) -> i32 {
        if self.stage == LAKES {
            // (one to shape is a step)
            if self.at < self.near.len() && !lc.is_cached(seed, self.near[self.at].0, self.near[self.at].1) { STEP } else { 20 }
        } else if self.stage == LOTS {
            300
        } else {
            match &self.streets {
                Some(g) => g.cost(),
                None => 120,
            }
        }
    }

    // As many turns as are a step, one at least; true when the plan is done.
    fn step(&mut self, seed: &Seed, lc: &mut LakeCache) -> bool {
        let mut spent = 0;
        while spent == 0 || spent + self.cost(seed, lc) <= STEP {
            spent += self.cost(seed, lc);
            if self.turn(seed, lc) {
                return true;
            }
        }
        false
    }

    fn turn(&mut self, seed: &Seed, lc: &mut LakeCache) -> bool {
        if self.stage == GATES {
            self.streets = Some(streets_of(self.begun, &self.gl, self.plan.r));
            self.stage = STREETS;
            return false;
        }
        if self.stage == STREETS {
            let mut g = match self.streets.take() {
                Some(g) => g,
                None => return true,
            };
            if !g.step() {
                self.streets = Some(g);
                return false;
            }
            self.begun = g.rng();
            let lay = g.layout();
            if self.more > 0 && !reaches_all(&lay, &self.gl) {
                self.more -= 1;
                self.stage = GATES;
            } else {
                self.pave(seed, lay);
                regions_near(seed, lc, (self.plan.cx / CHUNK_F).floor() as i32, (self.plan.cy / CHUNK_F).floor() as i32, &mut self.near);
                self.stage = LAKES;
            }
            return false;
        }
        if self.stage == LAKES {
            if self.at < self.near.len() {
                self.lakes.add(seed, lc, self.near[self.at], &mut self.rects);
                self.at += 1;
            } else {
                self.at = 0;
                self.stage = LOTS;
            }
            return false;
        }
        let limit = self.plan.r;
        let mut pl = Place { pieces: &self.plan.pieces, piece_aabbs: &self.piece_aabbs, lakes: &self.lakes, rects: &self.rects, boxes: std::mem::replace(&mut self.boxes, Vec::new()), box_aabbs: std::mem::replace(&mut self.box_aabbs, Vec::new()), inner: limit - 150.0, cxw: self.plan.cx, cyw: self.plan.cy };
        let mut tries = 0;
        while self.at < self.frontages.len() && tries < 300 {
            tries += place_lots(seed, &self.t, &self.frontages[self.at], &mut pl, &mut self.rng, &mut self.plan.lots);
            self.at += 1;
        }
        self.boxes = pl.boxes;
        self.box_aabbs = pl.box_aabbs;
        if self.at < self.frontages.len() {
            return false;
        }
        crate::civic::organic(&self.t, &mut self.plan.lots);
        self.to_world();
        true
    }

    // The pieces of the streets, their junctions and lane marks.
    fn pave(&mut self, seed: &Seed, lay: Layout) {
        // local coordinates first
        let mut pieces: Vec<OPiece> = Vec::new();
        for i in 0..lay.approaches.len() {
            let s = &lay.approaches[i];
            pieces.push(OPiece { x1: s.x1, y1: s.y1, x2: s.x2, y2: s.y2, hw: half_width(s.w), d0: 0.0, d1: 0.0, road: STREET, along: 0.0 });
        }
        for i in 0..lay.segments.len() {
            let s = &lay.segments[i];
            pieces.push(OPiece { x1: s.x1, y1: s.y1, x2: s.x2, y2: s.y2, hw: half_width(s.w), d0: 0.0, d1: 0.0, road: STREET, along: 0.0 });
        }
        let (nodes, node_of) = make_nodes(&pieces, &self.plan.gates, self.plan.cx, self.plan.cy);
        make_dashes(&mut pieces, &nodes, &node_of);
        if seed.laid() {
            self.plan.gates.clear(); // the roads reach the gates themselves: no stub
        }
        let mut piece_aabbs: Vec<[f64; 4]> = Vec::new();
        for i in 0..pieces.len() {
            let p = pieces[i];
            let pad = p.hw + SHOULDER + 50.0 + 1.0e-9;
            piece_aabbs.push([p.x1.min(p.x2) - pad, p.y1.min(p.y2) - pad, p.x1.max(p.x2) + pad, p.y1.max(p.y2) + pad]);
        }
        self.plan.pieces = pieces;
        self.piece_aabbs = piece_aabbs;
        self.plan.nodes = nodes;
        self.frontages = lay.frontages;
    }

    fn to_world(&mut self) {
        let (cxw, cyw) = (self.plan.cx, self.plan.cy);
        for p in self.plan.pieces.iter_mut() {
            p.x1 += cxw;
            p.y1 += cyw;
            p.x2 += cxw;
            p.y2 += cyw;
        }
        for n in self.plan.nodes.iter_mut() {
            n.x += cxw;
            n.y += cyw;
        }
    }
}

// Does a street begin at every gate?
fn reaches_all(lay: &Layout, gates: &Vec<Gate>) -> bool {
    for i in 0..gates.len() {
        let g = &gates[i];
        let at = |x: f64, y: f64| (x - g.x).abs() + (y - g.y).abs() < 1.0;
        let mut any = false;
        for k in 0..lay.approaches.len() {
            let s = &lay.approaches[k];
            any = any || at(s.x1, s.y1) || at(s.x2, s.y2);
        }
        for k in 0..lay.segments.len() {
            let s = &lay.segments[k];
            any = any || at(s.x1, s.y1) || at(s.x2, s.y2);
        }
        if !any {
            return false;
        }
    }
    true
}

// The nodes where pieces meet, and for every piece the node at each end (-1: none).
fn make_nodes(pieces: &Vec<OPiece>, gates: &Vec<OGate>, cxw: f64, cyw: f64) -> (Vec<ONode>, Vec<[i32; 2]>) {
    let mut pos: Vec<(f64, f64)> = Vec::new();
    let mut arms: Vec<Vec<(usize, i32)>> = Vec::new();
    let mut node_of: Vec<[i32; 2]> = Vec::new();
    for i in 0..pieces.len() {
        let p = pieces[i];
        let mut at = [-1i32; 2];
        for e in 0..2 {
            let (x, y) = if e == 0 { (p.x1, p.y1) } else { (p.x2, p.y2) };
            let mut found: i32 = -1;
            for k in 0..pos.len() {
                let dx = pos[k].0 - x;
                if dx.abs() >= 1.0 {
                    continue;
                }
                let dy = pos[k].1 - y;
                if dy.abs() >= 1.0 {
                    continue;
                }
                if dx * dx + dy * dy < 1.0 {
                    found = k as i32;
                    break;
                }
            }
            if found < 0 {
                pos.push((x, y));
                arms.push(Vec::new());
                found = (pos.len() - 1) as i32;
            }
            arms[found as usize].push((i, e as i32));
            at[e] = found;
        }
        node_of.push(at);
    }
    let mut nodes: Vec<ONode> = Vec::new();
    for k in 0..pos.len() {
        let deg = arms[k].len();
        let mut n = ONode { x: pos[k].0, y: pos[k].1, kind: 2, hw: 0.0, ax: 1.0, ay: 0.0, bx: 1.0, by: 0.0, hwa: 0.0, hwb: 0.0, gate: false, road: STREET };
        let mut hwmax = 0.0;
        for q in 0..deg {
            let hw = pieces[arms[k][q].0].hw;
            if hw > hwmax {
                hwmax = hw;
            }
        }
        n.hw = hwmax;
        // the direction pointing away from the node along an arm
        let mut gate: i32 = -1;
        for g in 0..gates.len() {
            let dx = gates[g].gx - cxw - pos[k].0;
            let dy = gates[g].gy - cyw - pos[k].1;
            if dx * dx + dy * dy < 4.0 {
                gate = g as i32;
            }
        }
        if deg == 2 {
            let (i0, e0) = arms[k][0];
            let (i1, e1) = arms[k][1];
            let p0 = pieces[i0];
            let p1 = pieces[i1];
            let u0 = if e0 == 0 { unit(p0.x2 - p0.x1, p0.y2 - p0.y1) } else { unit(p0.x1 - p0.x2, p0.y1 - p0.y2) };
            let u1 = if e1 == 0 { unit(p1.x2 - p1.x1, p1.y2 - p1.y1) } else { unit(p1.x1 - p1.x2, p1.y1 - p1.y2) };
            n.kind = 1;
            n.ax = -u0.0;
            n.ay = -u0.1;
            n.bx = u1.0;
            n.by = u1.1;
            n.hwa = p0.hw;
            n.hwb = p1.hw;
        } else if deg == 1 && gate >= 0 {
            let (i0, e0) = arms[k][0];
            let p0 = pieces[i0];
            let u0 = if e0 == 0 { unit(p0.x2 - p0.x1, p0.y2 - p0.y1) } else { unit(p0.x1 - p0.x2, p0.y1 - p0.y2) };
            n.kind = 1;
            n.ax = gates[gate as usize].dx;
            n.ay = gates[gate as usize].dy;
            n.bx = u0.0;
            n.by = u0.1;
            n.hwa = GATE_HW;
            n.hwb = p0.hw;
            n.gate = true;
        }
        nodes.push(n);
    }
    (nodes, node_of)
}

// Centre dashes: on a piece, between the ends that are far enough (150 beyond the widest street there) from a junction or a
// street end, and only where no other street's asphalt comes near.
fn make_dashes(pieces: &mut Vec<OPiece>, nodes: &Vec<ONode>, node_of: &Vec<[i32; 2]>) {
    let n = pieces.len();
    let mut clear = [0.0f64; 2];
    let mut lens: Vec<f64> = Vec::new();
    let mut aabbs: Vec<[f64; 4]> = Vec::new();
    let mut cand: Vec<[f64; 2]> = Vec::new();
    for i in 0..n {
        let p = pieces[i];
        let len = ((p.x2 - p.x1) * (p.x2 - p.x1) + (p.y2 - p.y1) * (p.y2 - p.y1)).sqrt();
        lens.push(len);
        let pad = p.hw + 12.0 + 1.0e-9;
        aabbs.push([p.x1.min(p.x2) - pad, p.y1.min(p.y2) - pad, p.x1.max(p.x2) + pad, p.y1.max(p.y2) + pad]);
        for e in 0..2 {
            let nd = nodes[node_of[i][e] as usize];
            // a node where the street just carries on (not a gate) needs no clearance
            clear[e] = if nd.kind == 1 && !nd.gate { 0.0 } else { 150.0 + nd.hw };
        }
        cand.push([clear[0], len - clear[1]]);
    }
    for i in 0..n {
        let p = pieces[i];
        let len = lens[i];
        let d0 = cand[i][0];
        let d1 = cand[i][1];
        if d1 - d0 < 100.0 || len < 1.0 {
            continue;
        }
        let ux = (p.x2 - p.x1) / len;
        let uy = (p.y2 - p.y1) / len;
        let ax = p.x1 + ux * d0;
        let ay = p.y1 + uy * d0;
        let bx = p.x1 + ux * d1;
        let by = p.y1 + uy * d1;
        let aminx = ax.min(bx);
        let amaxx = ax.max(bx);
        let aminy = ay.min(by);
        let amaxy = ay.max(by);
        let n0 = node_of[i][0];
        let n1 = node_of[i][1];
        let nd0 = nodes[n0 as usize];
        let nd1 = nodes[n1 as usize];
        let same0 = nd0.kind == 1 && !nd0.gate;
        let same1 = nd1.kind == 1 && !nd1.gate;
        let mut clean = true;
        for j in 0..n {
            if j == i {
                continue;
            }
            let qa = aabbs[j];
            if qa[0] > amaxx || qa[2] < aminx || qa[1] > amaxy || qa[3] < aminy {
                continue;
            }
            // a piece that carries the same street on at a bend of this one is no obstacle
            if (same0 && (node_of[j][0] == n0 || node_of[j][1] == n0)) || (same1 && (node_of[j][0] == n1 || node_of[j][1] == n1)) {
                continue;
            }
            let q = pieces[j];
            if seg_seg(ax, ay, bx, by, q.x1, q.y1, q.x2, q.y2) < q.hw + 12.0 {
                clean = false;
                break;
            }
        }
        if clean {
            pieces[i].d0 = d0;
            pieces[i].d1 = d1;
        }
    }
}

// ---------------------------------------------------------------- lots

// What a candidate lot has to clear: the town's circle, water, every street and the lots placed before.
struct Place<'a> {
    pieces: &'a Vec<OPiece>,
    piece_aabbs: &'a Vec<[f64; 4]>,
    lakes: &'a Lakes,
    rects: &'a Vec<[f64; 4]>,
    boxes: Vec<[f64; 6]>, // local rect of every lot placed, grown by 30
    box_aabbs: Vec<[f64; 4]>, // conservative AABBs of `boxes`
    inner: f64,
    cxw: f64,
    cyw: f64,
}

impl<'a> Place<'a> {
    // Can a house of half extents hu (along (lx, ly)) and hv (across) stand centred at (rcx, rcy)?
    fn fits(&self, rcx: f64, rcy: f64, lx: f64, ly: f64, fx: f64, fy: f64, hu: f64, hv: f64) -> bool {
        // inside the town's circle, with room to spare
        for k in 0..4 {
            let su = if k & 1 == 0 { hu } else { -hu };
            let sv = if k & 2 == 0 { hv } else { -hv };
            let qx = rcx + lx * su + fx * sv;
            let qy = rcy + ly * su + fy * sv;
            if qx * qx + qy * qy > self.inner * self.inner {
                return false;
            }
        }
        // water
        if self.lakes.n > 0 {
            for k in 0..5 {
                let su = if k & 1 == 0 { hu } else { -hu };
                let sv = if k & 2 == 0 { hv } else { -hv };
                let (qx, qy) = if k == 4 { (rcx, rcy) } else { (rcx + lx * su + fx * sv, rcy + ly * su + fy * sv) };
                if lakes_depth(self.lakes, qx + self.cxw, qy + self.cyw) > -150.0 {
                    return false;
                }
            }
        }
        // clear of every street (the own street keeps its setback)
        let la = rect_aabb(&[rcx, rcy, lx, ly, hu, hv]);
        for pi in 0..self.pieces.len() {
            let pa = self.piece_aabbs[pi];
            if pa[0] > la[2] || pa[2] < la[0] || pa[1] > la[3] || pa[3] < la[1] {
                continue;
            }
            let p = self.pieces[pi];
            if rect_seg(rcx, rcy, lx, ly, hu, hv, p.x1, p.y1, p.x2, p.y2) < p.hw + SHOULDER + 50.0 {
                return false;
            }
        }
        // clear of the lots already placed
        let me = [rcx, rcy, lx, ly, hu + 30.0, hv + 30.0];
        let ma = rect_aabb(&me);
        for bi in 0..self.boxes.len() {
            let ba = self.box_aabbs[bi];
            if ba[2] < ma[0] || ba[0] > ma[2] || ba[3] < ma[1] || ba[1] > ma[3] {
                continue;
            }
            let o = self.boxes[bi];
            if rects_overlap_sat(&me, &o) {
                return false;
            }
        }
        true
    }
}

// The lots along one side of a run of street, after those that are there already; how many places were tried.
fn place_lots(seed: &Seed, t: &Town, f: &Frontage, pl: &mut Place, rng: &mut Mulberry, lots: &mut Vec<OLot>) -> i32 {
    if f.pts.len() < 2 {
        return 0;
    }
    let mut fr = Fr { cum: Vec::new() };
    fr.cum.push(0.0);
    for k in 1..f.pts.len() {
        let dx = f.pts[k].x - f.pts[k - 1].x;
        let dy = f.pts[k].y - f.pts[k - 1].y;
        let last = fr.cum[k - 1];
        fr.cum.push(last + (dx * dx + dy * dy).sqrt());
    }
    let total = fr.cum[f.pts.len() - 1];
    let edge = half_width(f.w) + SHOULDER;
    let side = if f.side < 0 { 1.0 } else { -1.0 };
    let mut s = 40.0;
    let mut tries = 0;
    while s < total - 200.0 {
        if lots.len() >= MAX_LOTS {
            break;
        }
        let mut w = 520.0 + rng.next() * 280.0;
        let mut d0 = 400.0 + rng.next() * 220.0;
        let front_b = 690.0 - rng.next() * 40.0;
        let mut shift = (rng.next() - 0.5) * 80.0;
        let mut setback = 90.0 + rng.next() * 30.0;
        let mut gap = 60.0 + rng.next() * 80.0;
        if is_large(t) {
            // in the centre of a large town the lots are narrow and stand close, right behind the pavement
            let at = polyline_at(&f.pts, &fr, (s + w * 0.5).min(total));
            if (at.0 * at.0 + at.1 * at.1).sqrt() < organic_radius(t) * crate::civic::CENTRE {
                w = 520.0 + (w - 520.0) * 0.6;
                d0 = 400.0 + (d0 - 400.0) * 0.5;
                shift = 0.0;
                setback = 52.0 + (setback - 90.0) * 0.2;
                gap = 62.0 + (gap - 60.0) * 0.2;
            }
        }
        let sc = s + w * 0.5;
        if sc + w * 0.5 > total - 40.0 {
            break;
        }
        let (px, py, tx, ty) = polyline_at(&f.pts, &fr, sc);
        let nx = -ty * side;
        let ny = tx * side;
        // front direction (toward the street) and lateral
        let fx = -nx;
        let fy = -ny;
        let lx = -fy;
        let ly = fx;
        let reach = edge + setback + front_b;
        let ox = px + nx * reach;
        let oy = py + ny * reach;
        let hu = w * 0.5;
        // the depth comes down to 320 when the block is too shallow for the one asked for
        let mut placed = false;
        for attempt in 0..3 {
            let d = if attempt == 0 { d0 } else if attempt == 1 { (d0 * 0.75).max(330.0) } else { 320.0 };
            let mid_b = front_b - d * 0.5;
            let rcx = ox + lx * shift + fx * mid_b;
            let rcy = oy + ly * shift + fy * mid_b;
            let hv = d * 0.5;
            tries += 1;
            if pl.fits(rcx, rcy, lx, ly, fx, fy, hu, hv) {
                let wx = rcx + pl.cxw;
                let wy = rcy + pl.cyw;
                if seed.island > 0 && !(crate::island::on_land(seed, wx, wy, crate::island::BEACH + 600.0) && crate::upland::gentle(seed, wx, wy, 480.0, crate::roads::LOT_SLOPE)) {
                    continue;
                }
                let mut wd = water_dist(pl.rects, wx, wy);
                if seed.island > 0 {
                    let cd = crate::island::coast_dist(seed, wx, wy).max(0.0);
                    if cd < wd {
                        wd = cd;
                    }
                }
                let alt = altitude_at(seed, wx, wy, wd);
                let idx = lots.len() as i32;
                lots.push(OLot { civic: 0, through: f.cls <= crate::organic_streets::MAIN, x: ox + pl.cxw, y: oy + pl.cyw, fx: fx, fy: fy, w: w, d: d, front_b: front_b, shift: shift, alt: alt, idx: idx, tx: t.tx, ty: t.ty, px: wx, py: wy, phw: hu + 60.0, phd: hv + 60.0 });
                let b = [rcx, rcy, lx, ly, hu + 30.0, hv + 30.0];
                pl.box_aabbs.push(rect_aabb(&b));
                pl.boxes.push(b);
                placed = true;
                break;
            }
        }
        if placed {
            s += w + gap;
        } else {
            s += 120.0;
        }
    }
    tries
}

// Normalised distance of (x, y) outside a pad (centre (px, py), unit lateral (lx, ly), front (fx, fy) = lateral turned back, half
// extents hw, hd, bank `bank`): 0 on the pad, 1 at the end of the bank (pad_distance of terrain.rs for a rotated rectangle).
pub fn rpad_distance(r: &[f64; 9], x: f64, y: f64, bank: f64) -> f64 {
    let dx = x - r[0];
    let dy = y - r[1];
    let u = (dx * r[2] + dy * r[3]).abs();
    let v = (dx * (-r[3]) + dy * r[2]).abs();
    let eu = ((u - r[4]).max(0.0)) / bank;
    let ev = ((v - r[5]).max(0.0)) / bank;
    (eu * eu + ev * ev).sqrt()
}

// The pad rectangle of a lot as the terrain keeps it: [cx, cy, lx, ly, hw, hd, alt, 0, 0].
pub fn lot_pad(l: &OLot) -> [f64; 9] {
    let lx = -l.fy;
    let ly = l.fx;
    [l.px, l.py, lx, ly, l.phw, l.phd, l.alt, 0.0, 0.0]
}

// Is the lot rectangle of this town near the box [x0, y0, x1, y1] (within `reach`)?
pub fn lot_near(l: &OLot, x0: f64, y0: f64, x1: f64, y1: f64, reach: f64) -> bool {
    let dx = (x0 - l.px).max(l.px - x1).max(0.0);
    let dy = (y0 - l.py).max(l.py - y1).max(0.0);
    dx * dx + dy * dy <= reach * reach
}

pub fn unit_cell() -> i32 {
    OMT
}
