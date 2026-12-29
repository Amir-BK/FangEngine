// statuepark - the way up to the sword memorial (worldgen::places::Park): the gate, the avenue, the water, the ruined walls and the hall of the flame,
// on five terraces. The stairs between them are statuepark_stairs.rs's, the trees statuepark_trees.rs's. The statue is memorial.rs's; the hall and the mound statuepark_hall.rs, the figures statuepark_figures.rs.
// Everything is in the park's frame: a from the statue down to the gate, o to its left, z the height over the sea.

use fang::batch::MAT_PLAIN;
use crate::mats::{MAT_BARK, MAT_CONCRETE, MAT_FOLIAGE, MAT_ROCK, MAT_WATER};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::places::Park;

use crate::landmarks::Patch;
use crate::obstacle::{Obstacle, KIND_FENCE, KIND_POLE, KIND_STAND};
use crate::shapes::{jit, pt, quad_pts, tri_pts};
use crate::statuepark_stairs::floors;
use crate::town::{clip_chunk, mark_poly};

pub const STAIR: f64 = 300.0; // half the width of the stairs
const WAY: f64 = 200.0; // half the width of the paved way
pub const PAVE: f64 = 2.5; // paving lies so far over the ground: feet sink less than one sees
pub const POOL: [f64; 3] = [3770.0, 5170.0, 150.0]; // from, to, half as wide
pub const BASIN: [f64; 2] = [6180.0, 170.0]; // the square's round basin: where, its radius
pub const GATE_A: f64 = 8925.0;
pub const HALL_A: f64 = 2300.0; // the middle of the hall of the flame, on the axis

pub fn add(p: &mut Patch, park: &Park) {
    let (x, y) = park.at.at(4100.0, 0.0);
    if !p.near(x, y, 6200.0) {
        return;
    }
    paving(p, park);
    crate::statuepark_stairs::add(p, park);
    gate(p, park);
    avenue(p, park);
    square(p, park);
    ruins(p, park);
    pool(p, park);
    banner(p, park);
    poplars(p, park);
    crate::statuepark_figures::add(p, park);
    crate::statuepark_hall::add(p, park);
    p.b.mat = MAT_PLAIN;
}

// ---------------------------------------------------------------- the frame

// The height of the park's ground along the axis, as the terrain blends its terraces: what stands, stands on this; what lies, on the mesh.
pub fn profile(park: &Park, a: f64) -> f64 {
    let step = |a0: f64, z0: f64, a1: f64, z1: f64| {
        let t = ((a - a0) / (a1 - a0)).max(0.0).min(1.0);
        z0 + (z1 - z0) * t * t * (3.0 - 2.0 * t)
    };
    let t = &park.terraces;
    if a < t[0].a0 + 190.0 {
        return step(1140.0, park.at.z, t[0].a0 + 190.0, t[0].z);
    }
    for k in 0..4 {
        if a < t[k + 1].a0 {
            return step(t[k].a1, t[k].z, t[k + 1].a0, t[k + 1].z);
        }
    }
    t[4].z
}

pub fn holds(p: &Patch, park: &Park, a: f64, o: f64) -> bool {
    let (x, y) = park.at.at(a, o);
    p.holds(x, y)
}

// Is the chunk within `r` of a point of the frame?
pub fn close(p: &Patch, park: &Park, a: f64, o: f64, r: f64) -> bool {
    let (x, y) = park.at.at(a, o);
    p.near(x, y, r)
}

pub fn v(p: &Patch, park: &Park, a: f64, o: f64, z: f64) -> Vec3 {
    let (x, y) = park.at.at(a, o);
    pt(x - p.ox(), z, y - p.oy())
}

// Four corners (a, o, z) in cyclic order, seen from the side away from `inside`.
pub fn face(p: &mut Patch, park: &Park, c: [[f64; 3]; 4], inside: [f64; 3], col: Color) {
    let q = [v(p, park, c[0][0], c[0][1], c[0][2]), v(p, park, c[1][0], c[1][1], c[1][2]), v(p, park, c[2][0], c[2][1], c[2][2]), v(p, park, c[3][0], c[3][1], c[3][2])];
    let i = v(p, park, inside[0], inside[1], inside[2]);
    quad_pts(p.b, q[0], q[1], q[2], q[3], i, col);
}

// A flat plate on a wall that runs along the axis: corners (a, z) at o, seen from the side of `out` (1 or -1). For reliefs.
pub fn plate(p: &mut Patch, park: &Park, o: f64, out: f64, c: [[f64; 2]; 4], col: Color) {
    let mid = (c[0][0] + c[2][0]) * 0.5;
    face(p, park, [[c[0][0], o, c[0][1]], [c[1][0], o, c[1][1]], [c[2][0], o, c[2][1]], [c[3][0], o, c[3][1]]], [mid, o - out * 50.0, c[0][1]], col);
}

// A block along the frame, without its bottom, drawn by the chunk its middle is in.
pub fn block(p: &mut Patch, park: &Park, a0: f64, a1: f64, o0: f64, o1: f64, z0: f64, z1: f64, col: Color) {
    let (am, om, zm) = ((a0 + a1) * 0.5, (o0 + o1) * 0.5, (z0 + z1) * 0.5);
    if !holds(p, park, am, om) {
        return;
    }
    let mid = [am, om, zm];
    face(p, park, [[a0, o0, z1], [a1, o0, z1], [a1, o1, z1], [a0, o1, z1]], mid, col);
    for o in [o0, o1] {
        face(p, park, [[a0, o, z0], [a1, o, z0], [a1, o, z1], [a0, o, z1]], mid, col);
    }
    for a in [a0, a1] {
        face(p, park, [[a, o0, z0], [a, o1, z0], [a, o1, z1], [a, o0, z1]], mid, col);
    }
}

// What stops at a box of the frame's own direction.
pub fn stop(p: &mut Patch, park: &Park, kind: u8, a0: f64, a1: f64, o0: f64, o1: f64, z0: f64, top: f64) {
    let (am, om) = ((a0 + a1) * 0.5, (o0 + o1) * 0.5);
    if !holds(p, park, am, om) {
        return;
    }
    let (x, y) = park.at.at(am, om);
    let mut f = Obstacle::new(kind);
    f.x = x;
    f.y = y;
    f.ux = park.at.ux;
    f.uy = park.at.uy;
    f.hu = (a1 - a0) * 0.5;
    f.hv = (o1 - o0) * 0.5;
    f.z0 = z0;
    f.top = top;
    p.obs.push(f);
}

pub fn solid(p: &mut Patch, park: &Park, a0: f64, a1: f64, o0: f64, o1: f64, z0: f64, z1: f64, col: Color) {
    block(p, park, a0, a1, o0, o1, z0, z1, col);
    stop(p, park, KIND_STAND, a0, a1, o0, o1, z0, z1);
}

pub fn round_stop(p: &mut Patch, park: &Park, a: f64, o: f64, r: f64, z0: f64, top: f64) {
    if holds(p, park, a, o) {
        let (x, y) = park.at.at(a, o);
        p.obs.push(Obstacle::circle(KIND_POLE, x, y, r, z0, top));
    }
}

// A wall between two points of the plan, `half` as thick as given on both sides, its top from z1[0] to z1[1]. Kept short (180 at most):
// what stops is only looked for so far outside its chunk.
pub fn wall(p: &mut Patch, park: &Park, from: [f64; 2], to: [f64; 2], half: f64, z0: f64, z1: [f64; 2], col: Color, stops: bool) {
    let (da, dobj) = (to[0] - from[0], to[1] - from[1]);
    let long = (da * da + dobj * dobj).sqrt();
    let (am, om) = ((from[0] + to[0]) * 0.5, (from[1] + to[1]) * 0.5);
    if long < 0.1 || !holds(p, park, am, om) {
        return;
    }
    let (na, no) = (-dobj / long * half, da / long * half);
    let c = |end: [f64; 2], s: f64, z: f64| [end[0] + na * s, end[1] + no * s, z];
    let mid = [am, om, (z0 + z1[0]) * 0.5];
    for s in [-1.0, 1.0] {
        face(p, park, [c(from, s, z0), c(to, s, z0), c(to, s, z1[1]), c(from, s, z1[0])], mid, col);
    }
    face(p, park, [c(from, -1.0, z1[0]), c(to, -1.0, z1[1]), c(to, 1.0, z1[1]), c(from, 1.0, z1[0])], mid, col);
    face(p, park, [c(from, -1.0, z0), c(from, 1.0, z0), c(from, 1.0, z1[0]), c(from, -1.0, z1[0])], mid, col);
    face(p, park, [c(to, -1.0, z0), c(to, 1.0, z0), c(to, 1.0, z1[1]), c(to, -1.0, z1[1])], mid, col);
    if stops {
        let (x, y) = park.at.at(am, om);
        let (ux, uy) = (park.at.ux, park.at.uy);
        let mut f = Obstacle::new(KIND_STAND);
        f.x = x;
        f.y = y;
        f.ux = (ux * da - uy * dobj) / long;
        f.uy = (uy * da + ux * dobj) / long;
        f.hu = long * 0.5;
        f.hv = half;
        f.z0 = z0;
        f.top = z1[0].max(z1[1]);
        p.obs.push(f);
    }
}

// Only what wall() would stop, for a wall that is drawn by other means.
fn wall_stop(p: &mut Patch, park: &Park, from: [f64; 2], to: [f64; 2], half: f64, z0: f64, top: f64) {
    let (da, dobj) = (to[0] - from[0], to[1] - from[1]);
    let long = (da * da + dobj * dobj).sqrt();
    let (am, om) = ((from[0] + to[0]) * 0.5, (from[1] + to[1]) * 0.5);
    if long < 0.1 || !holds(p, park, am, om) {
        return;
    }
    let (x, y) = park.at.at(am, om);
    let (ux, uy) = (park.at.ux, park.at.uy);
    let mut f = Obstacle::new(KIND_STAND);
    f.x = x;
    f.y = y;
    f.ux = (ux * da - uy * dobj) / long;
    f.uy = (uy * da + ux * dobj) / long;
    f.hu = long * 0.5;
    f.hv = half;
    f.z0 = z0;
    f.top = top;
    p.obs.push(f);
}

// The part of a convex polygon on the side a x + b y + c >= 0 of a line.
fn cut(p: &[(f64, f64)], a: f64, b: f64, c: f64) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for k in 0..p.len() {
        let (s, e) = (p[k], p[(k + 1) % p.len()]);
        let (ds, de) = (a * s.0 + b * s.1 + c, a * e.0 + b * e.1 + c);
        if ds >= 0.0 {
            out.push(s);
        }
        if (ds < 0.0 && de > 0.0) || (ds > 0.0 && de < 0.0) {
            let t = ds / (ds - de);
            out.push((s.0 + (e.0 - s.0) * t, s.1 + (e.1 - s.1) * t));
        }
    }
    out
}

// The pieces of a chunk-local polygon on the triangles of the ground's mesh (chunk.rs's surf), so that what is laid on them follows it
// exactly. Over level ground it stays in one piece.
fn on_mesh(p: &Patch, poly: Vec<(f64, f64)>) -> Vec<Vec<(f64, f64)>> {
    let hn = match p.hn {
        Some(h) => h,
        None => return vec![poly],
    };
    let cell = |v: f64| ((v / 100.0).floor() as i32).max(0).min(9);
    let (mut x0, mut x1, mut y0, mut y1) = (1000.0f64, 0.0f64, 1000.0f64, 0.0f64);
    for q in poly.iter() {
        x0 = x0.min(q.0);
        x1 = x1.max(q.0);
        y0 = y0.min(q.1);
        y1 = y1.max(q.1);
    }
    let (i0, i1, j0, j1) = (cell(x0), cell(x1 - 0.01), cell(y0), cell(y1 - 0.01));
    let (mut low, mut high) = (1.0e9f32, -1.0e9f32);
    for j in j0..j1 + 2 {
        for i in i0..i1 + 2 {
            let h = hn[(j * 11 + i) as usize];
            low = low.min(h);
            high = high.max(h);
        }
    }
    if high - low < 0.5 {
        return vec![poly];
    }
    let mut out = Vec::new();
    for j in j0..j1 + 1 {
        for i in i0..i1 + 1 {
            let (x, y) = (100.0 * (i as f64), 100.0 * (j as f64));
            let q = cut(&cut(&cut(&cut(&poly, 1.0, 0.0, -x), -1.0, 0.0, x + 100.0), 0.0, 1.0, -y), 0.0, -1.0, y + 100.0);
            if q.len() < 3 {
                continue;
            }
            for s in [1.0, -1.0] {
                let half = cut(&q, -s, -s, s * (x + y + 100.0));
                if half.len() >= 3 {
                    out.push(half);
                }
            }
        }
    }
    out
}

// The part of a convex shape of the frame (corners (a, o)) that is in the chunk, laid on the ground's mesh (from afar: on the profile), its
// height over that going from lift[0] where a is run[0] to lift[1] at run[1].
pub fn lay(p: &mut Patch, park: &Park, shape: &[(f64, f64)], run: [f64; 2], lift: [f64; 2], col: Color) {
    let (ox, oy) = (p.ox(), p.oy());
    let world: Vec<(f64, f64)> = shape.iter().map(|c| {
        let q = park.at.at(c.0, c.1);
        (q.0 - ox, q.1 - oy)
    }).collect();
    let poly = clip_chunk(&world);
    if poly.len() < 3 {
        return;
    }
    // marked as a surface: one stands on it, and no tuft grows through it
    if p.hn.is_some() {
        mark_poly(p.lifts, &poly, ((lift[0] + lift[1]) * 0.5).floor().max(1.0));
    }
    for piece in on_mesh(p, poly) {
        let mut pts: Vec<Vec3> = Vec::new();
        for q in piece.iter() {
            let (a, _o) = park.at.of(q.0 + ox, q.1 + oy);
            let under = if p.hn.is_some() { p.ground(q.0 + ox, q.1 + oy) } else { profile(park, a) };
            let t = ((a - run[0]) / (run[1] - run[0])).max(0.0).min(1.0);
            pts.push(pt(q.0, under + lift[0] + (lift[1] - lift[0]) * t, q.1));
        }
        for k in 1..pts.len() - 1 {
            tri_pts(p.b, pts[0], pts[k], pts[k + 1], pts[0] - Vec3::new(0.0, 5.0, 0.0), col);
        }
    }
}

pub fn drape(p: &mut Patch, park: &Park, a0: f64, a1: f64, o0: f64, o1: f64, lift: [f64; 2], col: Color) {
    lay(p, park, &[(a0, o0), (a1, o0), (a1, o1), (a0, o1)], [a0, a1], lift, col);
}

// Slabs of about `size` with joints between them, where the grass comes up.
pub fn pave(p: &mut Patch, park: &Park, a0: f64, a1: f64, o0: f64, o1: f64, size: f64, col: Color, seed: u32) {
    let size = if p.detail { size } else { size * 2.0 };
    let (na, no) = (((a1 - a0) / size).ceil().max(1.0) as i32, ((o1 - o0) / size).ceil().max(1.0) as i32);
    let (da, dobj) = ((a1 - a0) / (na as f64), (o1 - o0) / (no as f64));
    let joint = if p.detail { 1.6 } else { 0.0 };
    for i in 0..na {
        for j in 0..no {
            let (s0, t0) = (a0 + da * (i as f64), o0 + dobj * (j as f64));
            if !close(p, park, s0 + da * 0.5, t0 + dobj * 0.5, size) {
                continue;
            }
            let tone = col.scaled((1.0 + 0.09 * jit(seed, (i * 61 + j) as u32)) as f32);
            drape(p, park, s0 + joint, s0 + da - joint, t0 + joint, t0 + dobj - joint, [PAVE, PAVE], tone);
        }
    }
}

// ---------------------------------------------------------------- what lies

fn paving(p: &mut Patch, park: &Park) {
    let pal = p.pal;
    let slab = pal.hex(0xaaa598);
    let red = pal.hex(0x90776a);
    let dark = pal.hex(0x827e74);
    p.b.mat = MAT_CONCRETE;
    // Between the flights, each of which lays a floor of its own at its top and its foot.
    let f = [floors(park, 0), floors(park, 1), floors(park, 2), floors(park, 3), floors(park, 4)];
    pave(p, park, f[4][1], 8875.0, -WAY, WAY, 200.0, slab, 1);
    pave(p, park, f[3][1], f[4][0], -WAY, WAY, 200.0, slab, 2);
    // the gate's court and the bays for three cars
    pave(p, park, 8400.0, 8760.0, 480.0, 900.0, 140.0, dark, 3);
    pave(p, park, 8470.0, 8700.0, WAY, 480.0, 140.0, slab, 4);
    // the square
    pave(p, park, f[2][1], f[3][0], -640.0, 640.0, 160.0, red, 5);
    // round the pool, the pairs' walk and the banner's
    pave(p, park, f[1][1], POOL[0] - 20.0, -720.0, 720.0, 180.0, slab, 6);
    pave(p, park, POOL[1] + 20.0, f[2][0], -720.0, 720.0, 180.0, slab, 7);
    for s in [-1.0f64, 1.0] {
        pave(p, park, POOL[0] - 20.0, POOL[1] + 20.0, (s * 175.0).min(s * 430.0), (s * 175.0).max(s * 430.0), 180.0, slab, 8);
        pave(p, park, POOL[0] - 20.0, POOL[1] + 20.0, (s * 430.0).min(s * 720.0), (s * 430.0).max(s * 720.0), 240.0, dark, 9);
    }
    // before the hall and round it
    pave(p, park, f[0][1], f[1][0], -520.0, 520.0, 170.0, red, 10);
}

// ---------------------------------------------------------------- the gate

// Folds of a banner on a face that looks along the axis (at a, seen from `out`): slanted bands from the pole.
fn banner_relief(p: &mut Patch, park: &Park, a: f64, out: f64, o: f64, z: f64, side: f64, col: Color, pole: Color) {
    let q = |p: &mut Patch, c: [[f64; 2]; 4], col: Color, depth: f64| {
        let at = a + out * depth;
        face(p, park, [[at, o + side * c[0][0], z + c[0][1]], [at, o + side * c[1][0], z + c[1][1]], [at, o + side * c[2][0], z + c[2][1]], [at, o + side * c[3][0], z + c[3][1]]], [a - out * 30.0, o, z], col);
    };
    q(p, [[-72.0, 20.0], [-64.0, 20.0], [-64.0, 238.0], [-72.0, 238.0]], pole, 4.0);
    for k in 0..4 {
        let h = 225.0 - 42.0 * (k as f64);
        let droop = 16.0 * (k as f64);
        q(p, [[-64.0, h - 30.0], [10.0, h - 44.0 - droop * 0.5], [10.0, h - 14.0 - droop * 0.5], [-64.0, h]], col, 2.0 + (k % 2) as f64);
        q(p, [[10.0, h - 44.0 - droop * 0.5], [76.0, h - 66.0 - droop], [76.0, h - 38.0 - droop], [10.0, h - 14.0 - droop * 0.5]], col.scaled(0.82), 3.0 - (k % 2) as f64);
    }
}

fn gate(p: &mut Patch, park: &Park) {
    if !close(p, park, GATE_A, 0.0, 1700.0) {
        return;
    }
    let pal = p.pal;
    let granite = pal.hex(0x857872);
    let dark = pal.hex(0x5e524e);
    let pale = pal.hex(0xbdb6a8);
    let z = park.terraces[4].z;
    for s in [-1.0f64, 1.0] {
        p.b.mat = MAT_CONCRETE;
        let (lo, hi) = ((s * 270.0).min(s * 470.0), (s * 270.0).max(s * 470.0));
        if p.detail {
            stop(p, park, KIND_STAND, GATE_A - 45.0, GATE_A + 45.0, lo, hi, z - 10.0, z + 245.0);
            crate::statuepark_props::pylon(p, park, GATE_A, 45.0, lo, hi, z, if s > 0.0 { 41 } else { 43 });
        } else {
            solid(p, park, GATE_A - 45.0, GATE_A + 45.0, lo, hi, z - 10.0, z + 245.0, granite);
            block(p, park, GATE_A - 57.0, GATE_A + 57.0, lo - 12.0, hi + 12.0, z - 10.0, z + 26.0, dark);
            block(p, park, GATE_A - 53.0, GATE_A + 53.0, lo - 8.0, hi + 8.0, z + 245.5, z + 267.0, dark);
        }
        p.b.mat = MAT_CONCRETE;
        for (a, out) in [(GATE_A + 45.0, 1.0), (GATE_A - 45.0, -1.0)] {
            let om = (lo + hi) * 0.5;
            if p.detail && holds(p, park, GATE_A, om) {
                banner_relief(p, park, a, out, om, z + 8.0, -s, pale, dark);
            }
        }
        // the low wall to the park's side
        p.b.mat = MAT_CONCRETE;
        let n = 7;
        for i in 0..n {
            let (u, w) = (482.0 + (1500.0 - 482.0) * (i as f64) / (n as f64), 482.0 + (1500.0 - 482.0) * ((i + 1) as f64) / (n as f64));
            wall(p, park, [GATE_A, s * u], [GATE_A, s * w], 16.0, z - 30.0, [z + 46.0, z + 46.0], granite, true);
            if p.detail {
                // the coping, stone by stone
                let q = [(-20.0, 45.5), (-20.0, 50.0), (-15.0, 53.5), (15.0, 53.5), (20.0, 50.0), (20.0, 45.5)];
                crate::statuepark_props::stone(p, park, [GATE_A, s * u + s * 0.8], [GATE_A, s * w - s * 0.8], [1.0, 0.0], [1.0, 0.0], z, &q, dark);
            } else {
                block(p, park, GATE_A - 19.0, GATE_A + 19.0, (s * u).min(s * w), (s * u).max(s * w), z + 46.5, z + 53.0, dark);
            }
        }
    }
    // the lines of the three bays
    if p.detail {
        p.b.mat = MAT_CONCRETE;
        for k in 0..4 {
            let o = 500.0 + 128.0 * (k as f64);
            drape(p, park, 8420.0, 8660.0, o, o + 6.0, [PAVE + 1.0, PAVE + 1.0], pale);
        }
    }
}

// ---------------------------------------------------------------- the avenue

// Benches and lamps that no longer light, between the trees (statuepark_props.rs); one bench is broken, one lamp bent, one without
// its lantern.
fn avenue(p: &mut Patch, park: &Park) {
    if !p.detail {
        return;
    }
    let z = park.terraces[3].z;
    for k in 0..5 {
        let a = 7030.0 + 160.0 * (k as f64);
        for s in [-1.0f64, 1.0] {
            if !close(p, park, a, s * 240.0, 200.0) {
                continue;
            }
            // the bench, its back to the trees
            let broken = k == 3 && s > 0.0;
            crate::statuepark_props::bench(p, park, a, s * 244.0, z, s, broken);
            if !broken {
                stop(p, park, KIND_FENCE, a - 38.0, a + 38.0, (s * 232.0).min(s * 261.0), (s * 232.0).max(s * 261.0), z - 5.0, z + 34.0);
            }
            // the lamp
            let la = a + 80.0;
            let state = if k == 1 && s > 0.0 {
                crate::statuepark_props::BENT
            } else if k == 3 && s < 0.0 {
                crate::statuepark_props::BARE
            } else {
                crate::statuepark_props::WHOLE
            };
            crate::statuepark_props::lamp(p, park, la, s * 228.0, z, state, (k * 2 + if s > 0.0 { 1 } else { 0 }) as u32);
            stop(p, park, KIND_STAND, la - 4.0, la + 4.0, s * 228.0 - 4.0, s * 228.0 + 4.0, z - 3.0, z + 150.0);
        }
    }
}

// ---------------------------------------------------------------- the square

// A round basin, dry but for what the rain left, and the rock out of which the man grows (statuepark_figures.rs).
fn square(p: &mut Patch, park: &Park) {
    let (a, r) = (BASIN[0], BASIN[1]);
    if !close(p, park, a, 0.0, 400.0) {
        return;
    }
    let pal = p.pal;
    let stone = pal.hex(0xa9a294);
    let z = park.terraces[2].z;
    for i in 0..16 {
        let way = |t: f32| [cos(t) as f64, sin(t) as f64];
        let at = |k: i32| {
            let q = way((k as f32) * 0.3926991);
            [a + r * q[0], r * q[1]]
        };
        if !p.detail {
            p.b.mat = MAT_CONCRETE;
            wall(p, park, at(i), at(i + 1), 14.0, z - 4.0, [z + 24.0, z + 24.0], stone, true);
            continue;
        }
        wall_stop(p, park, at(i), at(i + 1), 14.0, z - 4.0, z + 24.0);
        // the wall and its coping, mitred, a joint between two stones of the coping
        let (from, to) = (i as f32 * 0.3926991, (i + 1) as f32 * 0.3926991);
        let at_angle = |t: f32| [a + (r - 14.0) * way(t)[0], (r - 14.0) * way(t)[1]];
        let under = [(2.0, -4.0), (2.0, 17.4), (26.0, 17.4), (26.0, -4.0)];
        let top = [(-2.0, 17.0), (-2.0, 21.0), (2.0, 24.5), (25.0, 24.5), (30.0, 20.5), (30.0, 17.0)];
        crate::statuepark_props::stone(p, park, at_angle(from), at_angle(to), way(from), way(to), z, &under, stone.scaled(0.8));
        crate::statuepark_props::stone(p, park, at_angle(from + 0.006), at_angle(to - 0.006), way(from + 0.006), way(to - 0.006), z, &top, stone.scaled(1.0 + 0.05 * jit(52, i as u32) as f32));
    }
    water(p, park, a - r * 0.69, a + r * 0.69, -r * 0.69, r * 0.69, z + 9.0);
    if p.detail {
        // dry nozzles round the rock
        for k in 0..4 {
            let t = (k as f32) * 1.5707964 + 0.7853982;
            crate::statuepark_props::nozzle(p, park, a + r * 0.6 * (cos(t) as f64), r * 0.6 * (sin(t) as f64), z);
        }
    }
}

// ---------------------------------------------------------------- the ruined walls

fn ruins(p: &mut Patch, park: &Park) {
    let (from, to) = (5360.0, 6060.0);
    if !close(p, park, (from + to) * 0.5, 0.0, 900.0) {
        return;
    }
    let pal = p.pal;
    let brick = pal.hex(0x9a8c7c);
    let core = pal.hex(0x71625a);
    let cut = pal.hex(0xc4baa6);
    let hole = pal.hex(0x3b332e);
    let n = 10;
    let d = (to - from) / (n as f64);
    for s in [-1.0f64, 1.0] {
        let seed = if s > 0.0 { 31 } else { 32 };
        for i in 0..n {
            let (a0, a1) = (from + d * (i as f64), from + d * ((i + 1) as f64));
            let am = (a0 + a1) * 0.5;
            let om = s * 372.0;
            if !holds(p, park, am, om) {
                continue;
            }
            let (u, w) = (profile(park, a0), profile(park, a1));
            // broken along the top, lower at its ends
            let ends = if i == 0 || i == n - 1 { 70.0 } else { 0.0 };
            let h = 165.0 - ends + 34.0 * jit(seed, i as u32) - if i == 4 && s > 0.0 { 80.0 } else { 0.0 };
            let h1 = h + 26.0 * jit(seed ^ 7, i as u32);
            p.b.mat = MAT_ROCK;
            wall(p, park, [a0, om], [a1, om], 24.0, u.min(w) - 30.0, [u + h, w + h1], brick, true);
            // the foot
            block(p, park, a0 + 0.6, a1 - 0.6, om - 30.0, om + 30.0, u.min(w) - 30.0, u.min(w) + 14.0, core);
            if !p.detail {
                continue;
            }
            // stumps on top
            if i % 3 != 1 {
                block(p, park, a0 + 8.0, a0 + 30.0, om - 18.0, om + 18.0, u + h - 16.0, u + h + 20.0 + 10.0 * jit(seed, 40 + i as u32), core);
            }
            // reliefs on the face to the stair
            let o = om - s * 26.0;
            let z = (u + w) * 0.5;
            p.b.mat = MAT_CONCRETE;
            let kind = (i + if s > 0.0 { 1 } else { 0 }) % 3;
            let bar = |p: &mut Patch, c: [[f64; 2]; 4], col: Color, deep: f64| {
                plate(p, park, o - s * deep, -s, [[am + c[0][0], z + c[0][1]], [am + c[1][0], z + c[1][1]], [am + c[2][0], z + c[2][1]], [am + c[3][0], z + c[3][1]]], col);
            };
            if ends > 0.0 {
                bar(p, [[-6.0, 40.0], [10.0, 32.0], [14.0, 50.0], [-2.0, 56.0]], hole, 0.0);
            } else if kind == 0 {
                // a face: the head, the brow, the nose, the eyes and the mouth
                bar(p, [[-20.0, 62.0], [20.0, 62.0], [24.0, 116.0], [-24.0, 116.0]], cut, 1.0);
                bar(p, [[-27.0, 108.0], [27.0, 108.0], [20.0, 128.0], [-20.0, 128.0]], cut.scaled(0.8), 2.5);
                bar(p, [[-5.0, 82.0], [5.0, 82.0], [3.0, 106.0], [-3.0, 106.0]], cut.scaled(1.12), 4.0);
                for e in [-12.0, 12.0] {
                    bar(p, [[e - 6.0, 98.0], [e + 6.0, 98.0], [e + 6.0, 103.0], [e - 6.0, 103.0]], hole, 4.0);
                }
                bar(p, [[-10.0, 71.0], [10.0, 71.0], [9.0, 76.0], [-9.0, 76.0]], hole, 3.0);
            } else if kind == 1 {
                // a hand held up
                bar(p, [[-17.0, 40.0], [15.0, 40.0], [20.0, 90.0], [-22.0, 90.0]], cut, 1.0);
                for f in 0..4 {
                    let e = -22.0 + 11.0 * (f as f64);
                    let t = if f == 1 || f == 2 { 132.0 } else { 122.0 };
                    bar(p, [[e, 90.0], [e + 8.0, 90.0], [e + 9.0, t], [e + 1.0, t]], cut, 2.0);
                }
                bar(p, [[18.0, 56.0], [34.0, 84.0], [27.0, 90.0], [14.0, 72.0]], cut.scaled(0.88), 3.0);
            } else {
                // rifles on shoulders, one behind another
                for k in 0..3 {
                    let e = -26.0 + 19.0 * (k as f64);
                    let deep = 1.5 + (k as f64);
                    bar(p, [[e - 14.0, 56.0], [e - 8.0, 54.0], [e + 20.0, 142.0], [e + 16.0, 144.0]], cut, deep);
                    bar(p, [[e - 18.0, 38.0], [e - 4.0, 42.0], [e - 7.0, 62.0], [e - 16.0, 60.0]], cut.scaled(0.8), deep + 0.6);
                    bar(p, [[e - 8.0, 32.0], [e + 8.0, 32.0], [e + 5.0, 52.0], [e - 5.0, 52.0]], cut.scaled(0.92), 0.8);
                }
            }
            // shell holes
            for k in 0..2 {
                let (ca, cz) = (26.0 * jit(seed ^ 3, (i * 2 + k) as u32), 20.0 + 14.0 * jit(seed ^ 5, (i * 2 + k) as u32));
                let r = 6.0 + 2.5 * jit(seed ^ 9, (i * 2 + k) as u32);
                bar(p, [[ca - r, cz], [ca, cz - r * 0.8], [ca + r, cz + 1.0], [ca - 1.0, cz + r]], hole, 5.0);
            }
        }
    }
}

// ---------------------------------------------------------------- the water

// A flat sheet of green water at z. In the richer look the water's shader takes its colour as data (chunk.rs's water_data): the depth,
// the distance from the shore and how deep a water it is. Shallow and near a shore is its green.
pub fn water(p: &mut Patch, park: &Park, a0: f64, a1: f64, o0: f64, o1: f64, z: f64) {
    let col = if p.pal.rich { Color::rgb(70, 56, 0) } else { p.pal.hex(0x3e5c4a) };
    let (ox, oy) = (p.ox(), p.oy());
    let at = |a: f64, o: f64| {
        let q = park.at.at(a, o);
        (q.0 - ox, q.1 - oy)
    };
    let poly = clip_chunk(&[at(a0, o0), at(a1, o0), at(a1, o1), at(a0, o1)]);
    p.b.mat = MAT_WATER;
    for k in 1..poly.len().max(2) - 1 {
        let q = [poly[0], poly[k], poly[k + 1]];
        tri_pts(p.b, pt(q[0].0, z, q[0].1), pt(q[1].0, z, q[1].1), pt(q[2].0, z, q[2].1), pt(q[0].0, z - 500.0, q[0].1), col);
    }
}

// The long pool: low, behind a kerb that keeps people out, the water not far under its top.
fn pool(p: &mut Patch, park: &Park) {
    let [from, to, half] = POOL;
    if !close(p, park, (from + to) * 0.5, 0.0, 1100.0) {
        return;
    }
    let pal = p.pal;
    let kerb = pal.hex(0xbcb6a6);
    let z = park.terraces[1].z;
    water(p, park, from, to, -half, half, z + 13.0);
    // weed that has spread from the kerb, and the nozzles of the jets that no longer play
    if p.detail {
        for i in 0..64u32 {
            let a = from + 20.0 + (to - from - 40.0) * (0.5 + 0.5 * jit(51, i));
            let o = (half - 14.0 - 46.0 * jit(52, i).abs() * jit(53, i).abs()) * if i % 2 == 0 { 1.0 } else { -1.0 };
            crate::statuepark_props::weed(p, park, a, o, z + 13.0, i);
        }
        for k in 0..6 {
            crate::statuepark_props::nozzle(p, park, from + (to - from) * ((k as f64) + 0.5) / 6.0, 0.0, z + 3.0);
        }
    }
    let n = 10;
    let d = (to - from) / (n as f64);
    for i in 0..n {
        let (a0, a1) = (from + d * (i as f64), from + d * ((i + 1) as f64));
        for s in [-1.0f64, 1.0] {
            let (o0, o1) = ((s * half).min(s * (half + 18.0)), (s * half).max(s * (half + 18.0)));
            if !p.detail {
                p.b.mat = MAT_CONCRETE;
                solid(p, park, a0, a1, o0, o1, z - 4.0, z + 23.0, kerb);
                continue;
            }
            stop(p, park, KIND_STAND, a0, a1, o0, o1, z - 4.0, z + 23.0);
            let tone = kerb.scaled(1.0 + 0.05 * jit(55, (i * 2) as u32 + if s > 0.0 { 1 } else { 0 }) as f32);
            // (the first and last stop short of the end pieces)
            let (c0, c1) = (a0 + if i == 0 { 2.2 } else { 0.0 }, a1 - if i == n - 1 { 2.2 } else { 0.0 });
            crate::statuepark_props::stone(p, park, [c0, s * half], [c1, s * half], [0.0, s], [0.0, s], z, &crate::statuepark_props::UNDER, kerb.scaled(0.8));
            crate::statuepark_props::stone(p, park, [c0 + 0.7, s * half], [c1 - 0.7, s * half], [0.0, s], [0.0, s], z, &crate::statuepark_props::COPING, tone);
        }
    }
    for (at, a0, a1, s) in [(from, from - 18.0, from, -1.0f64), (to, to, to + 18.0, 1.0)] {
        for k in 0..2 {
            let (o0, o1) = (-(half + 18.0) + (half + 18.0) * (k as f64), (half + 18.0) * (k as f64));
            if !p.detail {
                p.b.mat = MAT_CONCRETE;
                solid(p, park, a0, a1, o0, o1, z - 4.0, z + 23.0, kerb);
                continue;
            }
            stop(p, park, KIND_STAND, a0, a1, o0, o1, z - 4.0, z + 23.0);
            crate::statuepark_props::stone(p, park, [at, o0], [at, o1], [s, 0.0], [s, 0.0], z, &crate::statuepark_props::UNDER, kerb.scaled(0.8));
            crate::statuepark_props::stone(p, park, [at, o0 + 0.7], [at, o1 - 0.7], [s, 0.0], [s, 0.0], z, &crate::statuepark_props::COPING, kerb);
        }
    }
    p.b.mat = MAT_PLAIN;
}

// The long wall like a banner that is unrolled, on the pool's other side from the figures: it waves and rises, with what is cut into it.
fn banner(p: &mut Patch, park: &Park) {
    if !close(p, park, 4470.0, -620.0, 900.0) {
        return;
    }
    let pal = p.pal;
    let stone = pal.hex(0xb3a48f);
    let cut = pal.hex(0xcfc4ae);
    let dark = pal.hex(0x6c5f55);
    let z = park.terraces[1].z;
    let n = 18;
    let at = |i: i32| {
        let t = i as f32;
        let a = 3790.0 + 76.0 * (i as f64);
        let o = -610.0 - 46.0 * (sin(t * 0.62) as f64);
        let h = 150.0 + 40.0 * (sin(t * 0.45 + 1.0) as f64) + 3.0 * (i as f64);
        (a, o, h)
    };
    for i in 0..n {
        let (u, w) = (at(i), at(i + 1));
        if !holds(p, park, (u.0 + w.0) * 0.5, (u.1 + w.1) * 0.5) {
            continue;
        }
        p.b.mat = MAT_CONCRETE;
        wall(p, park, [u.0, u.1], [w.0, w.1], 17.0, z - 8.0, [z + u.2, z + w.2], stone, true);
        if !p.detail {
            continue;
        }
        // the rim of the cloth, and helmets and shoulders of those who go under it, on the face to the pool
        let q = |t: f64, h: f64, out: f64| [u.0 + (w.0 - u.0) * t, u.1 + (w.1 - u.1) * t + 18.0 + out, z + h];
        let inside = [(u.0 + w.0) * 0.5, u.1.min(w.1) - 60.0, z + 60.0];
        face(p, park, [q(0.0, u.2 - 24.0, 1.0), q(1.0, w.2 - 24.0, 1.0), q(1.0, w.2 - 4.0, 1.0), q(0.0, u.2 - 4.0, 1.0)], inside, dark);
        for k in 0..2 {
            let t = 0.25 + 0.5 * (k as f64);
            let h = 70.0 + 18.0 * jit(41, (i * 2 + k) as u32);
            face(p, park, [q(t - 0.22, 6.0, 1.5), q(t + 0.22, 6.0, 1.5), q(t + 0.16, h - 14.0, 1.5), q(t - 0.16, h - 14.0, 1.5)], inside, cut.scaled(0.86));
            face(p, park, [q(t - 0.1, h - 12.0, 3.0), q(t + 0.1, h - 12.0, 3.0), q(t + 0.07, h + 12.0, 3.0), q(t - 0.07, h + 12.0, 3.0)], inside, cut);
            face(p, park, [q(t - 0.14, h + 8.0, 4.0), q(t + 0.14, h + 8.0, 4.0), q(t + 0.05, h + 22.0, 4.0), q(t - 0.05, h + 22.0, 4.0)], inside, cut.scaled(0.74));
            face(p, park, [q(t + 0.08, 30.0, 5.0), q(t + 0.13, 30.0, 5.0), q(t + 0.3, h + 34.0, 5.0), q(t + 0.27, h + 36.0, 5.0)], inside, dark);
        }
    }
}

// ---------------------------------------------------------------- the trees

// A slim poplar without the richer look: the trunk and one tall body of leaves.
fn poplar(p: &mut Patch, park: &Park, a: f64, o: f64, z: f64, high: f64, seed: u32) {
    if !holds(p, park, a, o) {
        return;
    }
    let pal = p.pal;
    let wide = 44.0 + 6.0 * jit(seed, 2);
    let leaf = pal.hex(0x55672f).scaled((1.0 + 0.16 * jit(seed, 3)) as f32);
    let (x, y) = park.at.at(a, o);
    let (lx, ly) = (x - p.ox(), y - p.oy());
    p.b.mat = MAT_BARK;
    crate::shapes::prism(p.b, lx, ly, z - 6.0, 8.0, high * 0.22, 5, false, pal.hex(0x6a5a45));
    p.b.mat = MAT_FOLIAGE;
    if !p.detail {
        // in a far chunk and beyond them a spindle of eight faces
        let c = [pt(lx + wide, z + high * 0.45, ly), pt(lx, z + high * 0.45, ly + wide), pt(lx - wide, z + high * 0.45, ly), pt(lx, z + high * 0.45, ly - wide)];
        let (foot, tip, mid) = (pt(lx, z + high * 0.11, ly), pt(lx, z + high, ly), pt(lx, z + high * 0.5, ly));
        for i in 0..4 {
            tri_pts(p.b, c[i], c[(i + 1) % 4], foot, mid, leaf.scaled(0.75));
            tri_pts(p.b, c[i], c[(i + 1) % 4], tip, mid, leaf);
        }
        return;
    }
    let rings = [(0.2, 0.45), (0.4, 1.0), (0.72, 0.7)];
    let ring = |k: usize, i: usize| {
        let t = (i % 6) as f32 * 1.0471976 + 0.5 * (k as f32);
        let r = wide * rings[k].1 * (1.0 + 0.14 * jit(seed, (10 + k * 6 + i % 6) as u32));
        pt(lx + r * (cos(t) as f64), z + high * rings[k].0, ly + r * (sin(t) as f64))
    };
    let (foot, tip) = (pt(lx, z + high * 0.11, ly), pt(lx, z + high, ly));
    let mid = pt(lx, z + high * 0.5, ly);
    for i in 0..6 {
        tri_pts(p.b, ring(0, i), ring(0, i + 1), foot, mid, leaf.scaled(0.7));
        for k in 0..2 {
            quad_pts(p.b, ring(k, i), ring(k, i + 1), ring(k + 1, i + 1), ring(k + 1, i), mid, leaf.scaled(0.85 + 0.12 * (k as f32)));
        }
        tri_pts(p.b, ring(2, i), ring(2, i + 1), tip, mid, leaf.scaled(1.08));
    }
    // the trunk stops who walks, the leaves who flies (boxes and circles, not trunks: a place's ground has none of those)
    stop(p, park, KIND_STAND, a - 8.0, a + 8.0, o - 8.0, o + 8.0, z - 6.0, z + high * 0.2);
    let mut crown = Obstacle::circle(KIND_POLE, x, y, wide * 0.8, z + high * 0.2, z + high * 0.92);
    crown.rooftop = true;
    p.obs.push(crown);
}

fn poplars(p: &mut Patch, park: &Park) {
    if p.pal.forest {
        return; // (real ones: statuepark_trees.rs)
    }
    for t in crate::statuepark_trees::all(park).iter() {
        poplar(p, park, t.a, t.o, t.z, t.high * 0.8, t.seed);
    }
}
