// statuepark_stairs - the five flights of the park (statuepark.rs) as a mason would lay them: every tread level from side to side, a landing half
// way, a paved floor at the top and at the foot, a balustrade at each side. The ground's mesh is far too coarse for that (a node every 3 m, and it
// lies askew to the park), so it is left out under them (`less_ground`) and what one stands on is worked out from the flight itself (`Way::level`,
// which World::base asks before the mesh).

use fang::batch::Batch;
use crate::mats::MAT_CONCRETE;
use fang::color::Color;
use fang::math::Vec3;
use worldgen::places::{Park, Spot, PARK_FROM};

use crate::landmarks::Patch;
use crate::obstacle::{Obstacle, KIND_STAND};
use crate::shapes::{jit, pt, tri_out, SCALE};
use crate::statuepark::{block, close, face, holds, profile, solid, v, PAVE, STAIR};
use crate::town::{clip_chunk, clip_plane, mark_poly};

pub const REACH: f64 = 142.0; // the floors at the two ends: beyond them the mesh is as level as the terrace (a cell's diagonal is 141)
const RISER: f64 = 5.4; // the most a step rises, 16 cm
const LANDING: f64 = 50.0; // how much longer the tread half way is
const RAIL: f64 = 36.0; // how thick the balustrade is
const HANDS: f64 = 38.0; // and how high over the steps
const FLOORS: [[f64; 2]; 5] = [[STAIR, 520.0], [520.0, 720.0], [720.0, 640.0], [640.0, STAIR], [STAIR, STAIR]]; // half the width of the floors above and below each flight

// One flight with its two floors, in the park's own frame.
#[derive(Clone, Copy)]
pub struct Way {
    pub at: Spot,
    pub k: usize,    // which flight, from the statue's down
    pub a: [f64; 2], // its first riser and its last
    pub z: [f64; 2], // the levels above and below it
    n: f64,          // how many risers
    run: f64,        // how deep a tread is
    long: f64,       // the landing's number among the treads
}

// Where flight k begins and ends along the axis: between two terraces, the uppermost between the statue's square and the first.
fn ends(park: &Park, k: usize) -> ([f64; 2], [f64; 2]) {
    let t = &park.terraces;
    if k == 0 {
        // (the mound's own slope: `profile`)
        ([PARK_FROM - 10.0, t[0].a0 + 190.0], [park.at.z, t[0].z])
    } else {
        ([t[k - 1].a1, t[k].a0], [t[k - 1].z, t[k].z])
    }
}

pub fn way(park: &Park, k: usize) -> Way {
    let (a, z) = ends(park, k);
    let n = ((z[0] - z[1]) / RISER).ceil().max(2.0);
    let long = (n * 0.5).floor();
    Way { at: park.at, k: k, a: a, z: z, n: n, run: (a[1] - a[0] - LANDING) / (n - 1.0), long: long }
}

// How far the paving of a terrace may come: up to the floor of the next flight.
pub fn floors(park: &Park, k: usize) -> [f64; 2] {
    let (a, _) = ends(park, k);
    [a[0] - REACH, a[1] + REACH]
}

impl Way {
    // Where riser i (from 1 to n) stands.
    fn edge(&self, i: f64) -> f64 {
        self.a[0] + (i - 1.0) * self.run + if i > self.long { LANDING } else { 0.0 }
    }

    fn rise(&self) -> f64 {
        (self.z[0] - self.z[1]) / self.n
    }

    // The tread below riser i.
    fn tread(&self, i: f64) -> f64 {
        self.z[0] - self.rise() * i + PAVE
    }

    // What one stands on at (a, o) of the park's frame: on the steps an even slope through the middle of every tread, for feet and wheels.
    pub fn level_at(&self, a: f64, o: f64) -> Option<f64> {
        let o = o.abs();
        if a < self.a[0] {
            return if a >= self.a[0] - REACH && o <= FLOORS[self.k][0] { Some(self.z[0] + PAVE) } else { None };
        }
        if a > self.a[1] {
            return if a <= self.a[1] + REACH && o <= FLOORS[self.k][1] { Some(self.z[1] + PAVE) } else { None };
        }
        if o > STAIR {
            return None;
        }
        // the riser above, and how far one is from it and from the next
        let s = a - self.a[0];
        let mut i = (s / self.run).floor() + 1.0;
        if i >= self.long {
            i = if s < (self.long - 1.0) * self.run + self.run + LANDING { self.long } else { ((s - LANDING) / self.run).floor() + 1.0 };
        }
        let i = i.min(self.n - 1.0);
        let (up, down) = (a - self.edge(i), self.edge(i + 1.0) - a);
        let r = self.rise();
        Some(self.tread(i) + (0.5 * r - r * up / self.run).max(0.0) - (0.5 * r - r * down / self.run).max(0.0))
    }

    pub fn level(&self, x: f64, y: f64) -> Option<f64> {
        let (a, o) = self.at.of(x, y);
        self.level_at(a, o)
    }

    // The three rectangles without ground, their corners round in units of the chunk at (ox, oy).
    fn holes(&self, ox: f64, oy: f64) -> [[(f64, f64); 4]; 3] {
        let (a, w) = (self.a, FLOORS[self.k]);
        let r = |a0: f64, a1: f64, half: f64| {
            let c = |a: f64, o: f64| {
                let q = self.at.at(a, o);
                (q.0 - ox, q.1 - oy)
            };
            [c(a0, -half), c(a1, -half), c(a1, half), c(a0, half)]
        };
        [r(a[0] - REACH, a[0], w[0]), r(a[0], a[1], STAIR), r(a[1], a[1] + REACH, w[1])]
    }

    // The numbers that say where it is, for the world's stamp (walker.rs).
    pub fn numbers(&self) -> [f64; 8] {
        [self.at.x, self.at.y, self.a[0], self.a[1], self.z[0], self.z[1], self.n, self.run]
    }
}

// Those that the chunk at (ox, oy) has some of.
pub fn near(park: Option<&Park>, ox: f64, oy: f64) -> Vec<Way> {
    let mut out = Vec::new();
    let park = match park {
        Some(p) => p,
        None => return out,
    };
    for k in 0..5 {
        let w = way(park, k);
        let (x, y) = park.at.at((w.a[0] + w.a[1]) * 0.5, 0.0);
        if (x - ox - 500.0).abs().max((y - oy - 500.0).abs()) < 1400.0 && w.holes(ox, oy).iter().any(|h| clip_chunk(h).len() >= 3) {
            out.push(w);
        }
    }
    out
}

pub fn holes(ways: &Vec<Way>, ox: f64, oy: f64) -> Vec<[(f64, f64); 4]> {
    let mut out = Vec::new();
    for w in ways.iter() {
        out.extend(w.holes(ox, oy).iter());
    }
    out
}

pub fn level(ways: &Vec<Way>, x: f64, y: f64) -> Option<f64> {
    ways.iter().find_map(|w| w.level(x, y))
}

// One triangle of the ground (three of the batch's vertices) without the holes. False: none of them touches it, and it is the caller's to draw.
pub fn less_ground(b: &mut Batch, holes: &Vec<[(f64, f64); 4]>, t: [u32; 3], col: Color) -> bool {
    let p = [b.positions[t[0] as usize], b.positions[t[1] as usize], b.positions[t[2] as usize]];
    let flat = |v: Vec3| (v.x as f64 / SCALE, v.z as f64 / SCALE);
    let (q0, q1, q2) = (flat(p[0]), flat(p[1]), flat(p[2]));
    let mut left: Vec<Vec<(f64, f64)>> = vec![vec![q0, q1, q2]];
    let mut met = false;
    for h in holes.iter() {
        let mid = ((h[0].0 + h[2].0) * 0.5, (h[0].1 + h[2].1) * 0.5);
        let mut sides = [[0.0f64; 3]; 4]; // each >= 0 on the hole's side
        for k in 0..4 {
            let (u, w) = (h[k], h[(k + 1) % 4]);
            let (mut a, mut c) = (w.1 - u.1, u.0 - w.0);
            if a * (mid.0 - u.0) + c * (mid.1 - u.1) < 0.0 {
                a = -a;
                c = -c;
            }
            sides[k] = [a, c, -(a * u.0 + c * u.1)];
        }
        let mut next: Vec<Vec<(f64, f64)>> = Vec::new();
        for piece in left.into_iter() {
            let mut inside = piece.clone();
            for s in sides.iter() {
                inside = clip_plane(&inside, s[0], s[1], s[2]);
            }
            if inside.len() < 3 {
                next.push(piece);
                continue;
            }
            met = true;
            let mut rest = piece;
            for s in sides.iter() {
                let out = clip_plane(&rest, -s[0], -s[1], -s[2]);
                if out.len() >= 3 {
                    next.push(out);
                }
                rest = clip_plane(&rest, s[0], s[1], s[2]);
            }
        }
        left = next;
    }
    if !met {
        return false;
    }
    let smooth = b.smooth_colors.len() == b.positions.len();
    let area = (q1.0 - q0.0) * (q2.1 - q0.1) - (q1.1 - q0.1) * (q2.0 - q0.0);
    for piece in left.iter() {
        let first = b.positions.len() as u32;
        for o in piece.iter() {
            let w1 = (((o.0 - q0.0) * (q2.1 - q0.1) - (o.1 - q0.1) * (q2.0 - q0.0)) / area) as f32;
            let w2 = (((q1.0 - q0.0) * (o.1 - q0.1) - (q1.1 - q0.1) * (o.0 - q0.0)) / area) as f32;
            let w0 = 1.0 - w1 - w2;
            b.add_vertex(p[0] * w0 + p[1] * w1 + p[2] * w2);
            if smooth {
                let c = [b.smooth_colors[t[0] as usize], b.smooth_colors[t[1] as usize], b.smooth_colors[t[2] as usize]];
                let n = [b.smooth_normals[t[0] as usize], b.smooth_normals[t[1] as usize], b.smooth_normals[t[2] as usize]];
                let mix = |x: u8, y: u8, z: u8| ((x as f32) * w0 + (y as f32) * w1 + (z as f32) * w2 + 0.5).max(0.0).min(255.0) as u8;
                b.smooth_colors.push(Color::rgb(mix(c[0].r, c[1].r, c[2].r), mix(c[0].g, c[1].g, c[2].g), mix(c[0].b, c[1].b, c[2].b)));
                b.smooth_normals.push((n[0] * w0 + n[1] * w1 + n[2] * w2).normalized());
            }
        }
        for i in 1..(piece.len() as u32 - 1) {
            b.add_tri(first, first + i, first + i + 1, col);
        }
    }
    true
}

// ---------------------------------------------------------------- what is drawn

// The part of a rectangle of the frame that is in the chunk, at the height that `z` gives for each corner's a.
fn sheet(p: &mut Patch, w: &Way, a: [f64; 2], o: [f64; 2], z: &dyn Fn(f64) -> f64, col: Color) {
    let (ox, oy) = (p.ox(), p.oy());
    let c = |a: f64, o: f64| {
        let q = w.at.at(a, o);
        (q.0 - ox, q.1 - oy)
    };
    let poly = clip_chunk(&[c(a[0], o[0]), c(a[1], o[0]), c(a[1], o[1]), c(a[0], o[1])]);
    if poly.len() < 3 {
        return;
    }
    let first = p.b.positions.len() as u32;
    for q in poly.iter() {
        p.b.add_vertex(pt(q.0, z(w.at.of(q.0 + ox, q.1 + oy).0), q.1));
    }
    let under = p.b.positions[first as usize] - Vec3::new(0.0, 5.0, 0.0);
    for k in 1..poly.len() as u32 - 1 {
        tri_out(p.b, first, first + k, first + k + 1, under, col);
    }
}

// The part of an upright face across the way, at `a` from o[0] to o[1], that is in the chunk; seen from below the stair.
fn upright(p: &mut Patch, park: &Park, a: f64, o: [f64; 2], z: [f64; 2], col: Color) {
    let (u, w) = (park.at.at(a, o[0]), park.at.at(a, o[1]));
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (from, to, low) in [(u.0, w.0, p.ox()), (u.1, w.1, p.oy())] {
        let d = to - from;
        if d.abs() < 1.0e-6 {
            if from < low || from >= low + 1000.0 {
                return;
            }
            continue;
        }
        let (s0, s1) = ((low - from) / d, (low + 1000.0 - from) / d);
        t0 = t0.max(s0.min(s1));
        t1 = t1.min(s0.max(s1));
    }
    if t1 - t0 < 1.0e-4 {
        return;
    }
    let (o0, o1) = (o[0] + (o[1] - o[0]) * t0, o[0] + (o[1] - o[0]) * t1);
    face(p, park, [[a, o0, z[0]], [a, o1, z[0]], [a, o1, z[1]], [a, o0, z[1]]], [a - 50.0, o0, z[0]], col);
}

// A beam along the way whose under side and top go evenly from one end to the other; all six faces.
fn beam(p: &mut Patch, park: &Park, a: [f64; 2], o: [f64; 2], low: [f64; 2], top: [f64; 2], col: Color) {
    let mid = [(a[0] + a[1]) * 0.5, (o[0] + o[1]) * 0.5, (low[0] + low[1] + top[0] + top[1]) * 0.25];
    if !holds(p, park, mid[0], mid[1]) {
        return;
    }
    for z in [low, top] {
        face(p, park, [[a[0], o[0], z[0]], [a[1], o[0], z[1]], [a[1], o[1], z[1]], [a[0], o[1], z[0]]], mid, col);
    }
    for q in o {
        face(p, park, [[a[0], q, low[0]], [a[1], q, low[1]], [a[1], q, top[1]], [a[0], q, top[0]]], mid, col);
    }
    for e in 0..2 {
        face(p, park, [[a[e], o[0], low[e]], [a[e], o[1], low[e]], [a[e], o[1], top[e]], [a[e], o[0], top[e]]], mid, col);
    }
}

// A pedestal at an end of a balustrade, its foot at z: a plinth, a die with a moulded cap, and on it a shallow stone bowl.
fn pedestal(p: &mut Patch, park: &Park, a: f64, o: f64, z: f64, stone: Color, cope: Color, bowl: bool) {
    p.b.mat = MAT_CONCRETE;
    block(p, park, a - 27.0, a + 27.0, o - 27.0, o + 27.0, z - 40.0, z + 9.0, stone.scaled(0.86));
    solid(p, park, a - 22.0, a + 22.0, o - 22.0, o + 22.0, z - 40.0, z + 48.0, stone);
    beam(p, park, [a - 25.0, a + 25.0], [o - 25.0, o + 25.0], [z + 48.0; 2], [z + 51.0; 2], cope.scaled(0.9));
    beam(p, park, [a - 29.0, a + 29.0], [o - 29.0, o + 29.0], [z + 51.0; 2], [z + 58.0; 2], cope);
    if !bowl || !p.detail || !holds(p, park, a, o) {
        return;
    }
    p.b.mat = MAT_CONCRETE;
    // (radius, height) up the outside, over the rim and down to the earth in it
    let ring = [(13.0, 0.0), (13.0, 3.0), (6.0, 7.0), (7.0, 11.0), (19.0, 18.0), (25.0, 27.0), (28.0, 29.0), (28.0, 32.0), (24.0, 32.0), (21.0, 26.0), (0.5, 27.0)];
    let c = |i: i32, r: (f64, f64)| {
        let t = (i % 12) as f32 * 0.5235988;
        v(p, park, a + r.0 * (fang::math::cos(t) as f64), o + r.0 * (fang::math::sin(t) as f64), z + 58.0 + r.1)
    };
    let mut quads: Vec<([Vec3; 4], Color)> = Vec::new();
    for k in 1..ring.len() {
        let col = if k == ring.len() - 1 { p.pal.hex(0x4d4a30) } else { cope.scaled(0.90 + 0.02 * k as f32) };
        for i in 0..12 {
            quads.push(([c(i, ring[k - 1]), c(i + 1, ring[k - 1]), c(i + 1, ring[k]), c(i, ring[k])], col));
        }
    }
    // the outline runs on without a turn back, so every quad has the same winding: that of the earth, which is seen from above
    let last = quads[quads.len() - 1].0;
    let up = (last[1] - last[0]).cross(last[2] - last[0]).y > 0.0;
    for (q, col) in quads {
        if up {
            p.b.add_tri_pts(q[0], q[1], q[2], col);
            p.b.add_tri_pts(q[0], q[2], q[3], col);
        } else {
            p.b.add_tri_pts(q[0], q[2], q[1], col);
            p.b.add_tri_pts(q[0], q[3], q[2], col);
        }
    }
}

// The floor at an end of a flight, laid in one row of slabs with the soil in its joints, and its edge where the lawn is beside it.
fn floor(p: &mut Patch, park: &Park, w: &Way, end: usize, slab: Color, size: f64) {
    let pal = p.pal;
    let (half, z) = (FLOORS[w.k][end], w.z[end]);
    let (a0, a1) = if end == 0 { (w.a[0] - REACH, w.a[0]) } else { (w.a[1], w.a[1] + REACH) };
    // (the statue's round paving lies over the uppermost: a little lower there)
    let z = if w.k == 0 && end == 0 { z - 0.8 } else { z };
    p.b.mat = MAT_CONCRETE;
    if !p.detail {
        sheet(p, w, [a0, a1], [-half, half], &|_| z + PAVE, slab);
    } else {
        sheet(p, w, [a0, a1], [-half, half], &|_| z + PAVE - 1.3, pal.hex(0x5b5c3c));
        let n = (2.0 * half / size).round().max(1.0) as i32;
        let d = 2.0 * half / (n as f64);
        for i in 0..n {
            let o = -half + d * (i as f64);
            let tone = slab.scaled((1.0 + 0.09 * jit(23 + w.k as u32 * 2 + end as u32, i as u32)) as f32);
            sheet(p, w, [a0 + 0.8, a1 - 0.8], [o + 0.8, o + d - 0.8], &|_| z + PAVE, tone);
        }
    }
    if !p.detail || w.k == 0 && end == 0 {
        return; // (the parapet is round the uppermost)
    }
    // kerbs: along both sides, and beside the stair where the bank begins
    let kerb = pal.hex(0x9d978a);
    p.b.mat = MAT_CONCRETE;
    let edge = if end == 0 { w.a[0] } else { w.a[1] };
    let inner = STAIR + if w.k == 2 { 24.0 } else { RAIL + 4.0 };
    for s in [-1.0f64, 1.0] {
        beam(p, park, [a0, a1], [s * (half + 5.0) - 5.0, s * (half + 5.0) + 5.0], [z - 32.0; 2], [z + 11.0; 2], kerb);
        if half > inner + 1.0 {
            let m = ((half - inner) / 150.0).ceil() as i32;
            for i in 0..m {
                let (u, q) = (inner + (half - inner) * (i as f64) / (m as f64), inner + (half - inner) * ((i + 1) as f64) / (m as f64));
                let across = if end == 0 { [edge, edge + 12.0] } else { [edge - 12.0, edge] }; // (the ruined walls end 10 before the slope)
                beam(p, park, across, [(s * u).min(s * q), (s * u).max(s * q)], [z - 32.0; 2], [z + 11.0; 2], kerb);
            }
        }
    }
}

// Marks the floors and the steps as a surface: no grass grows there.
fn mark(p: &mut Patch, w: &Way) {
    if p.hn.is_none() {
        return;
    }
    for h in w.holes(p.ox(), p.oy()).iter() {
        mark_poly(p.lifts, &clip_chunk(h), PAVE.floor().max(1.0));
    }
}

pub fn add(p: &mut Patch, park: &Park) {
    let pal = p.pal;
    let top = pal.hex(0xb4afa2);
    let riser = pal.hex(0xa8a396);
    let stone = pal.hex(0x8d7f74);
    let cope = pal.hex(0xb3a99a);
    let (slab, red) = (pal.hex(0xaaa598), pal.hex(0x90776a));
    // the paving of the terraces goes on over the floors: colour and size, above and below each flight
    let paved = [[(red, 150.0), (red, 170.0)], [(red, 170.0), (slab, 180.0)], [(slab, 180.0), (red, 160.0)], [(red, 160.0), (slab, 200.0)], [(slab, 200.0), (slab, 200.0)]];
    for k in 0..5 {
        let w = way(park, k);
        if !close(p, park, (w.a[0] + w.a[1]) * 0.5, 0.0, 900.0) {
            continue;
        }
        mark(p, &w);
        for end in 0..2 {
            floor(p, park, &w, end, paved[k][end].0, paved[k][end].1);
        }
        p.b.mat = MAT_CONCRETE;
        if !p.detail {
            // from afar one slope in a few pieces; beyond the chunks it stays over the ground, whose slope is rounder
            let m = 6;
            for i in 0..m {
                let e = |i: i32| w.a[0] + (w.a[1] - w.a[0]) * (i as f64) / (m as f64);
                let (a0, a1) = (e(i), e(i + 1));
                let bare = p.hn.is_none();
                let z = |a: f64| {
                    let z = w.level_at(a, 0.0).unwrap_or(w.z[0]);
                    if bare { z.max(profile(park, a) + PAVE) } else { z }
                };
                let (z0, z1) = (z(a0 + 0.001), z(a1 - 0.001));
                sheet(p, &w, [a0, a1], [-STAIR, STAIR], &|a| z0 + (z1 - z0) * (a - a0) / (a1 - a0), top.mix(riser, 0.35));
            }
        } else {
            let n = w.n as i32;
            for i in 1..n + 1 {
                let f = i as f64;
                upright(p, park, w.edge(f), [-STAIR, STAIR], [w.tread(f), w.tread(f - 1.0)], riser);
                if i == n {
                    break;
                }
                // three or four slabs to a tread, their joints never over one another
                let cuts: [f64; 5] = if i % 2 == 0 { [-STAIR, -170.0, 10.0, 160.0, STAIR] } else { [-STAIR, -90.0, 90.0, STAIR, STAIR] };
                for c in 0..4 {
                    if cuts[c + 1] - cuts[c] > 1.0 {
                        let tone = top.scaled((1.0 + 0.07 * jit(21 + k as u32, (i * 4 + c as i32) as u32)) as f32);
                        sheet(p, &w, [w.edge(f), w.edge(f + 1.0)], [cuts[c], cuts[c + 1]], &|_| w.tread(f), tone);
                    }
                }
            }
        }
        // the balustrades; the ruined walls line the flight from the square to the pool, which has a kerb only
        let low_one = k == 2;
        let m = ((w.a[1] - w.a[0]) / 170.0).ceil() as i32;
        let line = |a: f64| w.z[0] + (w.z[1] - w.z[0]) * (a - w.a[0]) / (w.a[1] - w.a[0]) + PAVE;
        let (thick, high) = if low_one { (24.0, 13.0) } else { (RAIL, HANDS) };
        for s in [-1.0f64, 1.0] {
            p.b.mat = MAT_CONCRETE;
            for i in 0..m {
                let a = [w.a[0] + (w.a[1] - w.a[0]) * (i as f64) / (m as f64), w.a[0] + (w.a[1] - w.a[0]) * ((i + 1) as f64) / (m as f64)];
                let o = [(s * STAIR).min(s * (STAIR + thick)), (s * STAIR).max(s * (STAIR + thick))];
                let (z0, z1) = (line(a[0]), line(a[1]));
                let low = [z0.min(profile(park, a[0])) - 40.0, z1.min(profile(park, a[1])) - 40.0];
                beam(p, park, a, o, low, [z0 + high, z1 + high], if low_one { cope.scaled(0.85) } else { stone });
                if !low_one {
                    beam(p, park, a, [o[0] - 3.0, o[1] + 3.0], [z0 + high, z1 + high], [z0 + high + 7.0, z1 + high + 7.0], cope);
                }
                stops(p, park, a, o, low[1], z0 + high);
            }
            if !low_one {
                let o = s * (STAIR + RAIL * 0.5);
                pedestal(p, park, w.a[0] - 4.0, o, w.z[0], stone, cope, k != 0);
                pedestal(p, park, w.a[1] + 4.0, o, w.z[1], stone, cope, true);
            }
        }
    }
}

fn stops(p: &mut Patch, park: &Park, a: [f64; 2], o: [f64; 2], low: f64, top: f64) {
    let (am, om) = ((a[0] + a[1]) * 0.5, (o[0] + o[1]) * 0.5);
    if !holds(p, park, am, om) {
        return;
    }
    let (x, y) = park.at.at(am, om);
    let mut f = Obstacle::new(KIND_STAND);
    f.x = x;
    f.y = y;
    f.ux = park.at.ux;
    f.uy = park.at.uy;
    f.hu = (a[1] - a[0]) * 0.5;
    f.hv = (o[1] - o[0]) * 0.5;
    f.z0 = low;
    f.top = top;
    p.obs.push(f);
}
