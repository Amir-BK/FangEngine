// statuepark_reliefs - what is carved on the park's walls (statuepark.rs): the two walls beside the stair that were shot to pieces, each with a
// picture that climbs with it; the long wall by the pool, a stone banner over a procession; the banners on the gate. The people are the park's
// own figures (statuepark_figures.rs), their depth pressed flat and sunk into the wall. Forms of our own: nobody's sculpture is copied.

use crate::mats::{MAT_BRICK, MAT_CONCRETE, MAT_ROCK};
use fang::batch::Batch;
use fang::color::Color;
use fang::math::{sin, Vec3};
use worldgen::places::Park;

use crate::landmarks::Patch;
use crate::obstacle::{Obstacle, KIND_STAND};
use crate::shapes::{boulder, jit, quad_out, quad_pts, tri_pts};
use crate::statuepark::{close, holds, profile, v};
use crate::statuepark_figures::*;
use crate::statuepark_poses::{v as at, Rig, Spec};
use crate::statues::Cast;

const PROUD: f32 = 20.0; // the most a relief stands out of its wall, units; its wall stops people as far out

// ---------------------------------------------------------------- the relief

// A wall as the reliefs see it: the place in the plan so far along it (towards the viewer's right) and so far out of its face, and the height
// of its top there.
struct Wall<'a> {
    at: &'a dyn Fn(f64, f64) -> (f64, f64),
    top: &'a dyn Fn(f64) -> f64,
    back: f32, // nothing goes deeper than this into it
}

// A carving: where it stands on the wall, how large (units a cm), how much of its depth is left, and how far its middle is in front of the face (cm).
struct Set {
    s: f64,
    z: f64,
    k: f32,
    flat: f32,
    off: f32,
    holes: [f64; 3], // a shell hole through it: along, height, radius (none if 0)
    foot: f64, // under this height and the 30 over it the carving runs out into the wall (0: it does not)
}

fn set(s: f64, z: f64, k: f32) -> Set {
    Set { s: s, z: z, k: k, flat: 0.45, off: 1.0, holes: [0.0; 3], foot: 0.0 }
}

fn casting(col: Color) -> Cast {
    Cast { pose: crate::statues::WORKER, origin: Vec3::ZERO, front: at(0.0, 0.0, 1.0), scale: 0.01, base: col, shadow: col.scaled(0.5) }
}

// The carved thing `b` (its points in cm * 0.01: +x to the viewer's right, +y up, +z out) laid into the wall. What is wholly behind the face,
// over the wall's broken edge or in a shell hole is left out.
fn lay(p: &mut Patch, park: &Park, wall: &Wall, to: &Set, b: &Batch) {
    let mut spot: Vec<[f64; 3]> = Vec::new(); // along, height, out
    let mut over: Vec<bool> = Vec::new();
    for q in b.positions.iter() {
        let s = to.s + (q.x * 100.0 * to.k) as f64;
        let h = to.z + (q.y * 100.0 * to.k) as f64;
        let mut d = (to.off + q.z * 100.0 * to.flat) * to.k;
        if d > PROUD - 6.0 {
            d = (PROUD - 6.0) + (d - PROUD + 6.0) * 0.3;
        }
        let mut d = d.min(PROUD).max(-wall.back);
        if to.foot > 0.0 {
            d *= ((h - to.foot) / 30.0).max(0.0).min(1.0) as f32;
        }
        let top = (wall.top)(s) - 3.0;
        over.push(h > top);
        spot.push([s, h.min(top), d as f64]);
    }
    let mut ids = vec![u32::MAX; spot.len()];
    p.b.mat = MAT_CONCRETE;
    for t in 0..b.indices.len() / 3 {
        let i = [b.indices[t * 3] as usize, b.indices[t * 3 + 1] as usize, b.indices[t * 3 + 2] as usize];
        let (x, y, z) = (spot[i[0]], spot[i[1]], spot[i[2]]);
        let deep = x[2].max(y[2]).max(z[2]);
        if deep <= 1.8 || (over[i[0]] && over[i[1]] && over[i[2]]) {
            continue;
        }
        let facing = (y[0] - x[0]) * (z[1] - x[1]) - (y[1] - x[1]) * (z[0] - x[0]); // the normal's part out of the wall
        if facing < 0.0 {
            continue;
        }
        let (cs, ch) = ((x[0] + y[0] + z[0]) / 3.0, (x[1] + y[1] + z[1]) / 3.0);
        let [hs, hh, r] = to.holes;
        if r > 0.0 && (cs - hs) * (cs - hs) + (ch - hh) * (ch - hh) < r * r {
            continue;
        }
        for &n in i.iter() {
            if ids[n] == u32::MAX {
                let q = (wall.at)(spot[n][0], spot[n][2]);
                let w = v(p, park, q.0, q.1, spot[n][1]);
                ids[n] = p.b.add_vertex(w);
            }
        }
        // darker in the hollows
        let mean = ((x[2] + y[2] + z[2]) / 3.0) as f32;
        let col = b.colors[t].scaled(0.86 + 0.2 * (mean / 14.0).max(0.0).min(1.0));
        p.b.add_tri(ids[i[0]], ids[i[1]], ids[i[2]], col);
    }
    if r_of(to) > 0.0 {
        hole(p, park, wall, to.holes[0], to.holes[1], to.holes[2], 1.0);
    }
}

fn r_of(to: &Set) -> f64 {
    to.holes[2]
}

// A posed figure in the wall.
fn carved(p: &mut Patch, park: &Park, wall: &Wall, to: &Set, m: &Stone, col: Color) {
    let q = (wall.at)(to.s, 0.0);
    if !holds(p, park, q.0, q.1) {
        return;
    }
    let mut b = Batch::new();
    carve(&mut b, &casting(col), m);
    lay(p, park, wall, to, &b);
}

// Only the head and shoulders of a figure: what has a rest height over `low` cm of the head, the jacket and what is on the head.
fn bust(p: &mut Patch, park: &Park, wall: &Wall, to: &Set, rig: &Rig, kit: u32, low: i16, col: Color) {
    let q = (wall.at)(to.s, 0.0);
    if !holds(p, park, q.0, q.1) {
        return;
    }
    let cast = casting(col);
    let mut b = Batch::new();
    let worn = parts(kit);
    for (n, (points, faces)) in worn.iter().enumerate() {
        if n == 2 {
            continue; // the trousers
        }
        let drawn = |f: &[u16; 6]| points[f[0] as usize][3] != 31 && points[f[0] as usize][1] >= low * 100 && (0..4).all(|i| points[f[i] as usize][0].abs() < 3400);
        let place = |q: Vec3, bone: &str, other: &str, share: f32| rig.place(q, bone, other, share);
        let paint = |mat: u16, tone: u16, at: Vec3| weathered(&cast, mat, tone, at);
        cast.part_by(&mut b, points, faces, &drawn, &place, &paint);
    }
    if kit & HELMET != 0 {
        helmet(&mut b, &cast, rig, col.scaled(0.92));
    }
    if kit & SHAWL != 0 {
        shawl(&mut b, &cast, rig, col.scaled(0.92));
    }
    lay(p, park, wall, to, &b);
}

// A shell hole in a wall's face: a broken rim that stands up, the broken stone sloping down into its dark middle.
fn hole(p: &mut Patch, park: &Park, wall: &Wall, s: f64, z: f64, r: f64, lift: f64) {
    let q = (wall.at)(s, 0.0);
    if !holds(p, park, q.0, q.1) {
        return;
    }
    let pal = p.pal;
    let seed = (s as u32).wrapping_mul(7) ^ (z as u32);
    let rows = [(1.3, 0.2, pal.hex(0xc3baa8)), (0.9, 1.6 * lift, pal.hex(0x8f7565)), (0.55, 1.0 * lift, pal.hex(0x5f5048)), (0.0, 0.8 * lift, pal.hex(0x3a322d))];
    let was = p.b.mat;
    p.b.mat = MAT_ROCK;
    let ring = |p: &mut Patch, j: usize, i: usize| {
        let t = (i % 9) as f32 * 0.6981317;
        let k = r * rows[j].0 * (1.0 + 0.45 * jit(seed, (i % 9) as u32) + 0.2 * jit(seed ^ j as u32, (i % 9) as u32));
        let (a, o) = (wall.at)(s + k * (cos32(t)), rows[j].1);
        v(p, park, a, o, (z + k * (sin(t) as f64)).min((wall.top)(s + k * cos32(t)) - 2.0))
    };
    let (a, o) = (wall.at)(s, -40.0);
    let behind = v(p, park, a, o, z);
    for j in 1..rows.len() {
        for i in 0..9 {
            let (u, w) = (ring(p, j - 1, i), ring(p, j - 1, i + 1));
            let (x, y) = (ring(p, j, i), ring(p, j, i + 1));
            if j + 1 == rows.len() {
                tri_pts(p.b, u, w, x, behind, rows[j].2);
            } else {
                quad_pts(p.b, u, w, y, x, behind, rows[j].2);
            }
        }
    }
    p.b.mat = was;
}

fn cos32(t: f32) -> f64 {
    fang::math::cos(t) as f64
}

// Fallen stone and brick at a wall's foot.
fn rubble(p: &mut Patch, park: &Park, wall: &Wall, ground: &dyn Fn(f64) -> f64, s0: f64, s1: f64, n: u32, seed: u32) {
    let pal = p.pal;
    let cols = [pal.hex(0x9b9283), pal.hex(0x8d5f4c), pal.hex(0x7c7265)];
    p.b.mat = MAT_ROCK;
    for i in 0..n {
        let s = s0 + (s1 - s0) * (0.5 + 0.5 * jit(seed, i * 3));
        let (a, o) = (wall.at)(s, 7.0 + 9.0 * jit(seed, i * 3 + 1).abs());
        if !holds(p, park, a, o) {
            continue;
        }
        let r = 6.0 + 9.0 * jit(seed, i * 3 + 2).abs();
        let (x, y) = park.at.at(a, o);
        let (lx, ly) = (x - p.ox(), y - p.oy());
        boulder(p.b, lx, ly, ground(s) + r * 0.2, r, r, r * 0.6, seed * 100 + i, cols[(i % 3) as usize]);
    }
}

// What stops along a wall, from its back to as far out as its reliefs stand.
fn barrier(p: &mut Patch, park: &Park, wall: &Wall, s0: f64, s1: f64, thick: f64, z0: f64, top: f64) {
    let mid = (PROUD as f64 - thick) * 0.5;
    let (from, to) = ((wall.at)(s0, mid), (wall.at)(s1, mid));
    let (am, om) = ((from.0 + to.0) * 0.5, (from.1 + to.1) * 0.5);
    let (da, dobj) = (to.0 - from.0, to.1 - from.1);
    let long = (da * da + dobj * dobj).sqrt();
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
    f.hv = (PROUD as f64 + thick) * 0.5;
    f.z0 = z0;
    f.top = top;
    p.obs.push(f);
}

// A face of a wall's own: four places (along, out, height), seen from the side away from the fifth.
fn flat(p: &mut Patch, park: &Park, wall: &Wall, c: [[f64; 3]; 4], inside: [f64; 3], col: Color) {
    let spot = |p: &mut Patch, q: [f64; 3]| {
        let (a, o) = (wall.at)(q[0], q[1]);
        v(p, park, a, o, q[2])
    };
    let (q0, q1, q2, q3) = (spot(p, c[0]), spot(p, c[1]), spot(p, c[2]), spot(p, c[3]));
    let i = spot(p, inside);
    quad_pts(p.b, q0, q1, q2, q3, i, col);
}

// Bands along a wall: `column(i)` gives the places (along, out, height) across it at its i-th of `n` + 1 places, a band between each two of
// them, in its colour. Each band is seen from the side away from `inside` (out, and how far under the band's own height).
fn bands(p: &mut Patch, park: &Park, wall: &Wall, n: usize, column: &dyn Fn(usize) -> Vec<[f64; 3]>, inside: [f64; 2], colors: &[Color]) {
    let mut last: Vec<u32> = Vec::new();
    let mut before: Vec<[f64; 3]> = Vec::new();
    for i in 0..n + 1 {
        let c = column(i);
        let (here, next) = ((wall.at)(c[0][0], 0.0), (wall.at)(column(if i < n { i + 1 } else { i - 1 })[0][0], 0.0));
        // a chunk draws the pieces whose middle it has
        let mine = holds(p, park, (here.0 + next.0) * 0.5, (here.1 + next.1) * 0.5);
        let was = before.len() > 0 && {
            let q = (wall.at)((before[0][0] + c[0][0]) * 0.5, 0.0);
            holds(p, park, q.0, q.1)
        };
        let mut ids: Vec<u32> = Vec::new();
        if was || (mine && i < n) {
            for q in c.iter() {
                let (a, o) = (wall.at)(q[0], q[1]);
                let w = v(p, park, a, o, q[2]);
                ids.push(p.b.add_vertex(w));
            }
        }
        if was {
            for j in 1..c.len() {
                let (a, o) = (wall.at)((before[0][0] + c[0][0]) * 0.5, inside[0]);
                let behind = v(p, park, a, o, (c[j - 1][2] + c[j][2]) * 0.5 - inside[1]);
                quad_out(p.b, last[j - 1], ids[j - 1], ids[j], last[j], behind, colors[j - 1]);
            }
        }
        last = ids;
        before = c;
    }
}

// ---------------------------------------------------------------- the ruined walls

const LONG: f64 = 700.0;
const THICK: f64 = 48.0;
const SKIN: f64 = 5.0; // the dressed stone stands so far before the brick

// Where the top of a wall breaks (along, over the ground), and its windows (from, to along; sill, head over the ground at its middle).
const UP_TOP: [[f64; 2]; 11] = [[0.0, 90.0], [45.0, 150.0], [95.0, 258.0], [190.0, 232.0], [262.0, 288.0], [340.0, 240.0], [395.0, 292.0], [468.0, 262.0], [545.0, 285.0], [640.0, 205.0], [700.0, 95.0]];
const UP_WINDOWS: [[f64; 4]; 2] = [[20.0, 0.0, 0.0, 0.0], [566.0, 622.0, 112.0, 196.0]];
const HOLD_TOP: [[f64; 2]; 11] = [[0.0, 85.0], [60.0, 222.0], [128.0, 268.0], [205.0, 172.0], [250.0, 180.0], [300.0, 280.0], [395.0, 250.0], [470.0, 294.0], [545.0, 232.0], [620.0, 250.0], [700.0, 80.0]];
const HOLD_WINDOWS: [[f64; 4]; 2] = [[52.0, 108.0, 108.0, 186.0], [20.0, 0.0, 0.0, 0.0]];

fn broken_top(line: &[[f64; 2]; 11], seed: u32, s: f64) -> f64 {
    let s = s.max(0.0).min(LONG);
    let mut h = line[10][1];
    for i in 1..line.len() {
        if s <= line[i][0] {
            let t = (s - line[i - 1][0]) / (line[i][0] - line[i - 1][0]);
            h = line[i - 1][1] + (line[i][1] - line[i - 1][1]) * t;
            break;
        }
    }
    // teeth of broken brickwork
    let n = (s / 23.0) as u32;
    let t = s / 23.0 - n as f64;
    h + 13.0 * (jit(seed, n) * (1.0 - t) + jit(seed, n + 1) * t)
}

// The masonry: dressed stone below, the brick bare along the broken top, a thickness that shows, and windows with nothing behind.
fn masonry(p: &mut Patch, park: &Park, wall: &Wall, ground: &dyn Fn(f64) -> f64, windows: &[[f64; 4]; 2], seed: u32) {
    let pal = p.pal;
    let stone = pal.hex(0xbab19f);
    let brick = pal.hex(0x986a55);
    let core = pal.hex(0x766255);
    let step = if p.detail { 23.0 } else { 140.0 };
    // the columns' edges: regular ones, and those of the windows
    let mut cuts: Vec<f64> = Vec::new();
    let mut s = 0.0;
    while s < LONG - 1.0 {
        cuts.push(s);
        s += step;
    }
    cuts.push(LONG);
    if p.detail {
        for w in windows.iter().filter(|w| w[3] > 0.0) {
            cuts.retain(|c| (c - w[0]).abs() > 8.0 && (c - w[1]).abs() > 8.0);
            cuts.push(w[0]);
            cuts.push(w[1]);
        }
        cuts.sort_by(|a, b| if a < b { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater });
    }
    let top = |s: f64| (wall.top)(s);
    let skin = |s: f64| (top(s) - 26.0 - 16.0 * jit(seed ^ 11, (s / 23.0) as u32).abs()).max(ground(s) + 30.0);
    for i in 1..cuts.len() {
        let (u, w) = (cuts[i - 1], cuts[i]);
        let m = (u + w) * 0.5;
        let q = (wall.at)(m, 0.0);
        if !holds(p, park, q.0, q.1) {
            continue;
        }
        let (g0, g1) = (ground(u) - 30.0, ground(w) - 30.0);
        let (t0, t1) = (top(u), top(w));
        let back = -THICK;
        let mut open: Option<(f64, f64)> = None;
        if p.detail {
            for win in windows.iter().filter(|w| w[3] > 0.0) {
                if m > win[0] && m < win[1] {
                    let g = ground((win[0] + win[1]) * 0.5);
                    open = Some((g + win[2], g + win[3]));
                }
            }
        }
        p.b.mat = MAT_ROCK;
        let inside = [m, -THICK * 0.5, g0];
        if !p.detail {
            flat(p, park, wall, [[u, 0.0, g0], [w, 0.0, g1], [w, 0.0, t1], [u, 0.0, t0]], inside, stone);
        } else {
            let (k0, k1) = (skin(u), skin(w));
            p.b.mat = MAT_CONCRETE;
            // the dressed stone in two shades of courses, the brick above it
            if let Some((sill, head)) = open {
                flat(p, park, wall, [[u, 0.0, g0], [w, 0.0, g1], [w, 0.0, sill], [u, 0.0, sill]], inside, stone);
                flat(p, park, wall, [[u, 0.0, head], [w, 0.0, head], [w, 0.0, k1], [u, 0.0, k0]], [m, -THICK * 0.5, head + 5.0], stone);
            } else {
                flat(p, park, wall, [[u, 0.0, g0], [w, 0.0, g1], [w, 0.0, k1], [u, 0.0, k0]], inside, stone.scaled((1.0 + 0.04 * jit(seed, i as u32)) as f32));
            }
            flat(p, park, wall, [[u, 0.0, k0], [w, 0.0, k1], [w, -SKIN, k1], [u, -SKIN, k0]], [m, -SKIN, k0 - 40.0], core);
            p.b.mat = MAT_BRICK;
            flat(p, park, wall, [[u, -SKIN, k0], [w, -SKIN, k1], [w, -SKIN, t1], [u, -SKIN, t0]], [m, -THICK * 0.5, k0], brick);
        }
        // the back and the broken top
        let face = if p.detail { -SKIN } else { 0.0 };
        p.b.mat = MAT_ROCK;
        flat(p, park, wall, [[u, face, t0], [w, face, t1], [w, back, t1 - 4.0], [u, back, t0 - 4.0]], inside, core);
        p.b.mat = MAT_BRICK;
        if let Some((sill, head)) = open {
            flat(p, park, wall, [[u, back, g0], [w, back, g1], [w, back, sill], [u, back, sill]], inside, brick.scaled(0.9));
            flat(p, park, wall, [[u, back, head], [w, back, head], [w, back, t1 - 4.0], [u, back, t0 - 4.0]], [m, -THICK * 0.5, head + 5.0], brick.scaled(0.9));
            flat(p, park, wall, [[u, 0.0, sill], [w, 0.0, sill], [w, back, sill], [u, back, sill]], [m, -THICK * 0.5, sill - 20.0], core);
            flat(p, park, wall, [[u, 0.0, head], [w, 0.0, head], [w, back, head], [u, back, head]], [m, -THICK * 0.5, head + 20.0], core);
        } else {
            flat(p, park, wall, [[u, back, g0], [w, back, g1], [w, back, t1 - 4.0], [u, back, t0 - 4.0]], inside, brick.scaled(0.9));
        }
        // the windows' sides
        if p.detail {
            for win in windows.iter().filter(|w| w[3] > 0.0) {
                let g = ground((win[0] + win[1]) * 0.5);
                for (edge, from) in [(win[0], win[0] - 20.0), (win[1], win[1] + 20.0)] {
                    if (edge - u).abs() < 0.5 && edge == win[0] || (edge - w).abs() < 0.5 && edge == win[1] {
                        continue;
                    }
                    if (edge - w).abs() < 0.5 && edge == win[0] || (edge - u).abs() < 0.5 && edge == win[1] {
                        flat(p, park, wall, [[edge, 0.0, g + win[2]], [edge, back, g + win[2]], [edge, back, g + win[3]], [edge, 0.0, g + win[3]]], [from, -THICK * 0.5, g + win[2]], core);
                    }
                }
            }
        }
    }
    // the ends
    p.b.mat = MAT_BRICK;
    for (s, inward) in [(0.0, 30.0), (LONG, LONG - 30.0)] {
        let q = (wall.at)(s, 0.0);
        if holds(p, park, q.0, q.1) {
            flat(p, park, wall, [[s, 0.0, ground(s) - 30.0], [s, -THICK, ground(s) - 30.0], [s, -THICK, top(s) - 4.0], [s, 0.0, top(s)]], [inward, -THICK * 0.5, ground(s)], brick);
        }
    }
    let mut s = 0.0;
    while s < LONG - 1.0 {
        let w = (s + 175.0).min(LONG);
        let high = top(s).max(top(s + 87.0)).max(top(w));
        barrier(p, park, wall, s, w, THICK, ground(s).min(ground(w)) - 30.0, high);
        s += 175.0;
    }
}

// ---- the poses of the walls

// A man who runs or walks to the viewer's right or left (turn), leaning; `stride` how far his feet are apart.
fn runner(lean: f32, stride: f32, lift: f32) -> (Spec, Rig) {
    let pelvis = [0.0, 82.5, 0.0];
    let chest = [0.0, 82.5 + 46.0 * (1.0 - lean * lean * 0.5), 46.0 * lean];
    let him = bare(pelvis, chest, 0.0, 0.0, 0.0);
    let spec = Spec {
        pelvis: pelvis, chest: chest, hips_turn: 0.0, chest_turn: 0.0, look: [0.0, -0.05, 0.0],
        legs: [foot(9.0, stride, 0.0, 0.0), foot(-9.0, -stride * 0.8, 0.0, lift)],
        arms: [hangs(1.0, 20.0), hangs(-1.0, -12.0)],
    };
    (spec, him)
}

// Charging, the rifle held across before him.
fn charger() -> Stone {
    let (mut spec, him) = runner(0.34, 38.0, 0.9);
    let low = at(-6.0, 86.0, 8.0);
    let dir = at(0.28, 0.45, 1.0).normalized();
    let hold = |d: f32| {
        let q = low + dir * d;
        [q.x, q.y, q.z]
    };
    spec.arms = [
        grip([52.0, 90.0, 20.0], hold(46.0), [-1.0, 0.0, 0.2], [dir.x, dir.y, dir.z]),
        grip([-50.0, 92.0, -30.0], hold(16.0), [0.8, -0.5, 0.2], [dir.x, dir.y, dir.z]),
    ];
    spec.look = [0.35, -0.2, 0.0];
    let mut m = stone(spec, him.pos.x, 0.0, 0.0, 1.0, HELMET | BELT, 0.0);
    m.holds = RIFLE;
    m.shaft = hold(-12.0);
    m.top = hold(100.0);
    m
}

// Struck: thrown back, an arm flung up, the knees giving way.
fn falling() -> Stone {
    let spec = Spec {
        pelvis: [0.0, 62.0, 2.0], chest: [6.0, 101.0, -22.0], hips_turn: 0.0, chest_turn: 0.2, look: [0.3, -0.7, 0.3],
        legs: [foot(12.0, 34.0, 0.1, 0.0), foot(-12.0, -6.0, -0.2, 0.9)],
        arms: [open([60.0, 110.0, -30.0], [45.0, 148.0, -25.0], [0.4, 0.9, 0.0], [0.0, 0.0, -1.0], 0.5), open([-60.0, 80.0, -30.0], [-42.0, 62.0, -28.0], [-0.5, -0.8, 0.0], [0.0, 0.0, -1.0], 0.8)],
    };
    stone(spec, 0.0, 0.0, 0.0, 1.0, BARE_HEAD | BELT, 0.0)
}

// One who stands higher and reaches down, and one who reaches up to his hand.
fn puller() -> Stone {
    let spec = Spec {
        pelvis: [0.0, 62.0, -6.0], chest: [0.0, 100.0, 20.0], hips_turn: 0.0, chest_turn: 0.1, look: [0.1, 0.5, 0.0],
        legs: [foot(11.0, 24.0, 0.0, 0.0), foot(-11.0, -26.0, -0.3, 0.7)],
        arms: [open([44.0, 90.0, 0.0], [20.0, 66.0, 50.0], [0.0, -0.8, 0.7], [1.0, 0.0, 0.2], 0.9), open([-50.0, 90.0, -40.0], [-30.0, 90.0, -16.0], [0.2, -0.2, 1.0], [0.0, 1.0, 0.0], 1.6)],
    };
    stone(spec, 0.0, 0.0, 0.0, 1.0, HELMET | BELT, 0.0)
}

fn pulled() -> Stone {
    let spec = Spec {
        pelvis: [0.0, 56.0, -4.0], chest: [0.0, 100.0, 8.0], hips_turn: 0.0, chest_turn: -0.1, look: [0.0, -0.45, 0.0],
        legs: [foot(10.0, 22.0, 0.0, 0.0), foot(-12.0, -32.0, -0.2, 1.0)],
        arms: [open([40.0, 130.0, -10.0], [19.0, 140.0, 40.0], [0.0, 0.5, 1.0], [1.0, 0.0, 0.0], 1.0), open([-45.0, 80.0, -20.0], [-30.0, 58.0, 8.0], [0.0, -1.0, 0.2], [-1.0, 0.0, 0.0], 0.6)],
    };
    stone(spec, 0.0, 0.0, 0.0, 1.0, CAP, 0.0)
}

// Her hands raised high before her, her face lifted after them.
fn mourning() -> Stone {
    let spec = Spec {
        pelvis: [0.0, 82.0, -2.0], chest: [0.0, 128.0, -8.0], hips_turn: 0.0, chest_turn: 0.0, look: [0.1, -0.5, 0.0],
        legs: [foot(9.0, 18.0, 0.1, 0.0), foot(-10.0, -2.0, -0.1, 0.0)],
        arms: [open([55.0, 130.0, 10.0], [14.0, 172.0, 24.0], [0.0, 0.8, 0.6], [0.0, 0.5, -1.0], 0.25), open([-55.0, 130.0, 10.0], [-18.0, 158.0, 34.0], [0.0, 0.7, 0.7], [0.0, 0.5, -1.0], 0.25)],
    };
    stone(spec, 0.0, 0.0, 0.0, 1.0, WOMAN | SHAWL, 9.0)
}

fn standing(look: [f32; 3]) -> Rig {
    let spec = Spec { pelvis: [0.0, 84.0, -2.0], chest: [0.0, 130.0, -2.0], hips_turn: 0.0, chest_turn: 0.0, look: look, legs: [foot(9.0, 12.0, 0.0, 0.0), foot(-9.0, 12.0, 0.0, 0.0)], arms: [hangs(1.0, 2.0), hangs(-1.0, 2.0)] };
    Rig::solve(spec, Vec3::ZERO, 0.0, 1.0)
}

// A head far larger than life, turned so much, that grows out of the broken stone.
fn great_head(p: &mut Patch, park: &Park, wall: &Wall, ground: &dyn Fn(f64) -> f64, s: f64, k: f32, look: [f32; 3], turn: f32, kit: u32, col: Color) {
    let mut rig = standing(look);
    rig.turn = turn;
    // the chin a little over the ground
    let mut to = set(s, ground(s) - (132.0 * k) as f64 + 22.0, k);
    to.flat = 0.62;
    to.off = 0.0;
    bust(p, park, wall, &to, &rig, kit, 136, col);
    rubble(p, park, wall, ground, s - 45.0, s + 45.0, 7, (s as u32) + 77);
}

fn on_wall(mut m: Stone, turn: f32) -> Stone {
    m.rig.pos = Vec3::ZERO;
    m.rig.turn = turn;
    m
}

// Both walls beside the stair. To the left of one who goes up (`o` over 0) they go up under fire; on the other side they hold out.
pub fn ruins(p: &mut Patch, park: &Park) {
    let (from, to) = (5360.0, 6060.0);
    if !close(p, park, (from + to) * 0.5, 0.0, 900.0) {
        return;
    }
    let pal = p.pal;
    let col = pal.hex(0xd4ccba);
    for side in [1.0f64, -1.0] {
        let up = side > 0.0;
        let face_o = side * (372.0 - THICK * 0.5);
        // along the wall towards the viewer's right
        let a_of = |s: f64| if up { to - s } else { from + s };
        let at_wall = |s: f64, d: f64| (a_of(s), face_o - side * d);
        let ground = |s: f64| profile(park, a_of(s));
        let line = if up { &UP_TOP } else { &HOLD_TOP };
        let seed = if up { 31 } else { 32 };
        let top = |s: f64| ground(s) + broken_top(line, seed, s);
        let wall = Wall { at: &at_wall, top: &top, back: THICK as f32 - 8.0 };
        masonry(p, park, &wall, &ground, if up { &UP_WINDOWS } else { &HOLD_WINDOWS }, seed);
        if !p.detail {
            continue;
        }
        let feet = |s: f64, lift: f64, k: f32| set(s, ground(s) + lift, k);
        if up {
            // one falls at the foot of the stair, a thrower, two who charge ahead, one who pulls another up
            carved(p, park, &wall, &feet(92.0, -4.0, 1.3), &on_wall(falling(), -0.2), col);
            let mut t = feet(212.0, -2.0, 1.3);
            t.holes = [242.0, ground(242.0) + 108.0, 24.0];
            carved(p, park, &wall, &t, &on_wall(thrower(0.0), 0.55), col);
            carved(p, park, &wall, &feet(345.0, 4.0, 1.38), &on_wall(charger(), 1.2), col);
            carved(p, park, &wall, &feet(465.0, 2.0, 1.18), &on_wall(pulled(), 1.25), col.scaled(0.95));
            carved(p, park, &wall, &feet(560.0, 44.0, 1.22), &on_wall(puller(), -1.1), col);
            rubble(p, park, &wall, &ground, 500.0, 580.0, 10, 5);
            hole(p, park, &wall, 415.0, ground(415.0) + 246.0, 20.0, 1.0);
            hole(p, park, &wall, 150.0, ground(150.0) + 196.0, 14.0, 1.0);
        } else {
            // a kneeling rifleman under the gap, the nurse and the wounded man, a woman at the wall, two great heads
            let (nurse, man) = helper_and_wounded();
            carved(p, park, &wall, &feet(215.0, 0.0, 1.25), &on_wall(rifleman(1.0, 0.0, 0.0, [0.3, -0.25, 0.0], HELMET | BELT), 1.0), col);
            // (the two stand as they stood on their plinth)
            let (np, mp) = (nurse.rig.pos, man.rig.pos);
            let (nt, mt) = (nurse.rig.turn, man.rig.turn);
            carved(p, park, &wall, &feet(325.0 + (mp.x * 1.28) as f64, 0.0, 1.28), &on_wall(man, mt), col);
            carved(p, park, &wall, &feet(325.0 + (np.x * 1.28) as f64, 0.0, 1.28), &on_wall(nurse, nt), col.scaled(0.95));
            carved(p, park, &wall, &feet(440.0, 0.0, 1.22), &on_wall(mourning(), -1.15), col);
            great_head(p, park, &wall, &ground, 528.0, 2.3, [0.15, -0.1, 0.05], 0.35, HELMET, col);
            great_head(p, park, &wall, &ground, 628.0, 1.85, [-0.3, 0.3, -0.1], -0.5, WOMAN | SHAWL, col.scaled(0.95));
            rubble(p, park, &wall, &ground, 150.0, 210.0, 5, 6);
            hole(p, park, &wall, 140.0, ground(140.0) + 140.0, 19.0, 1.0);
            hole(p, park, &wall, 408.0, ground(408.0) + 262.0, 15.0, 1.0);
        }
        rubble(p, park, &wall, &ground, 10.0, 80.0, 9, seed + 2);
        rubble(p, park, &wall, &ground, 640.0, 695.0, 7, seed + 3);
    }
}

// ---------------------------------------------------------------- the long wall by the pool

const FROM: f64 = 3790.0;
const RUN: f64 = 1368.0;

fn banner_o(s: f64) -> f64 {
    -610.0 - 46.0 * (sin((s / 76.0) as f32 * 0.62) as f64)
}

fn banner_high(s: f64) -> f64 {
    let t = (s / 76.0) as f32;
    202.0 + 26.0 * (sin(t * 0.45 + 1.0) as f64) + 2.4 * (t as f64)
}

// The banner's hem and folds along the top: at so far along, how far down its lower edge hangs and how far its folds stand out.
fn fold(s: f64) -> (f64, f64) {
    let f = sin((s * 0.058) as f32 + 1.3 * sin((s * 0.017) as f32)) as f64;
    (35.0 + 8.0 * (sin((s * 0.021) as f32) as f64) + 4.0 * f, 8.0 + 6.0 * f)
}

// One who walks with the others: what is on his head, and what he carries. `n` sets how he steps.
fn walker(n: u32) -> Stone {
    let stride = if n % 2 == 0 { 30.0 } else { 20.0 };
    let (mut spec, him) = runner(0.1 + 0.05 * (n % 3) as f32, stride, 0.6);
    spec.look = [0.12 * ((n % 3) as f32 - 1.0), 0.18 * ((n % 4) as f32 - 1.0), 0.0];
    let kind = n % 9;
    if kind == 6 {
        return on_wall(mother(0.0), -1.2);
    }
    let armed = kind == 0 || kind == 1 || kind == 3 || kind == 5 || kind == 8;
    let (low, dir) = (at(16.0, 100.0, 24.0), at(0.08, 0.55, -0.72).normalized());
    let along = |d: f32| {
        let q = low + dir * d;
        [q.x, q.y, q.z]
    };
    if armed {
        spec.arms = [grip([48.0, 92.0, -6.0], along(12.0), [-1.0, 0.0, 0.3], [dir.x, dir.y, dir.z]), hangs(-1.0, 24.0 - stride)];
    }
    if kind == 4 {
        // the flag, held before him in both hands
        let (low, dir) = (at(4.0, 96.0, 28.0), at(0.0, 1.0, -0.06).normalized());
        let up = |h: f32| {
            let q = low + dir * h;
            [q.x, q.y, q.z]
        };
        spec.arms = [grip([48.0, 96.0, 6.0], up(8.0), [-1.0, 0.0, 0.2], [dir.x, dir.y, dir.z]), grip([-50.0, 110.0, 0.0], up(34.0), [1.0, 0.0, 0.3], [dir.x, dir.y, dir.z])];
        let mut m = stone(spec, him.pos.x, 0.0, -1.2, 1.0, HELMET | SHORN, 0.0);
        m.holds = FLAG;
        m.shaft = up(-50.0);
        m.top = up(112.0);
        return m;
    }
    let kit = if kind == 2 { BARE_HEAD | BEARD } else if kind == 7 { CAP } else { HELMET };
    let mut m = stone(spec, him.pos.x, 0.0, -1.25, if kind == 2 { 0.96 } else { 1.0 }, kit | SHORN, if kind == 2 { 40.0 } else { 0.0 });
    if armed {
        m.holds = RIFLE;
        m.shaft = along(-16.0);
        m.top = along(92.0);
    }
    m
}

// The long wall like a banner that is unrolled, on the pool's other side from the figures: it waves and rises, its hem and folds carved along
// its top, and under it they walk towards the statue.
pub fn banner(p: &mut Patch, park: &Park) {
    if !close(p, park, 4470.0, -620.0, 900.0) {
        return;
    }
    let pal = p.pal;
    let stone = pal.hex(0xb3a995);
    let cloth = pal.hex(0xbcb29e);
    let carving = pal.hex(0xc6bca7);
    let z = park.terraces[1].z;
    let half = 17.0;
    let at_wall = |s: f64, d: f64| {
        let slope = (banner_o(s + 4.0) - banner_o(s - 4.0)) / 8.0;
        let long = (1.0 + slope * slope).sqrt();
        (FROM + s - slope / long * (half + d), banner_o(s) + (half + d) / long)
    };
    let top = |s: f64| z + banner_high(s);
    let wall = Wall { at: &at_wall, top: &top, back: 2.0 * half as f32 - 6.0 };
    let n: usize = if p.detail { 60 } else { 9 };
    let along = |i: usize| RUN / n as f64 * i as f64;
    let back = -2.0 * half;
    p.b.mat = MAT_CONCRETE;
    // the face, its top and its back
    bands(p, park, &wall, n, &|i| { let u = along(i); vec![[u, 0.0, z - 8.0], [u, 0.0, top(u)]] }, [-half, 0.0], &[stone]);
    bands(p, park, &wall, n, &|i| { let u = along(i); vec![[u, 0.0, top(u)], [u, back, top(u)]] }, [-half, 30.0], &[cloth]);
    let coarse: usize = if p.detail { 30 } else { 9 };
    bands(p, park, &wall, coarse, &|i| { let u = RUN / coarse as f64 * i as f64; vec![[u, back, z - 8.0], [u, back, top(u)]] }, [-half, 0.0], &[stone]);
    if p.detail {
        // a step at the foot
        bands(p, park, &wall, n, &|i| { let u = along(i); vec![[u, 9.0, z - 8.0], [u, 9.0, z + 7.0], [u, 0.0, z + 9.0]] }, [-half, 0.0], &[stone.scaled(0.9), stone]);
        // the hem: a roll along the top, the cloth hanging from it in folds, its edge turned back to the wall
        let row = |i: usize| {
            let s = along(i);
            let (down, out) = fold(s);
            let t = top(s);
            vec![[s, 0.3, t + 0.5], [s, 9.0, t - 6.0], [s, 2.0 + out * 0.3, t - 13.0], [s, out, t - down * 0.68], [s, out * 1.15 + 1.0, t - down], [s, 0.3, t - down - 3.0]]
        };
        bands(p, park, &wall, n, &row, [-30.0, 0.0], &[cloth.scaled(1.05), cloth.scaled(0.95), cloth, cloth.scaled(1.02), cloth.scaled(0.75)]);
    }
    for (s, inward) in [(0.0, 30.0), (RUN, RUN - 30.0)] {
        let q = at_wall(s, -half);
        if holds(p, park, q.0, q.1) {
            flat(p, park, &wall, [[s, 0.0, z - 8.0], [s, back, z - 8.0], [s, back, top(s)], [s, 0.0, top(s)]], [inward, -half, z], stone);
        }
    }
    let mut s = 0.0;
    while s < RUN - 1.0 {
        let w = s + RUN / 12.0;
        barrier(p, park, &wall, s, w, 2.0 * half, z - 8.0, top(s).max(top(w)));
        s = w;
    }
    if !p.detail {
        return;
    }
    // the front row, in higher relief, and behind their shoulders heads and shoulders of others, shallower
    for i in 0..9u32 {
        let s = 92.0 + 148.0 * i as f64 + 10.0 * jit(61, i);
        let k = 0.9 + 0.03 * jit(62, i) as f32;
        carved(p, park, &wall, &set(s, z + 5.0, k), &walker(i), carving);
    }
    for i in 0..9u32 {
        let s = 92.0 + 148.0 * i as f64 + 10.0 * jit(61, i) + 25.0 + 3.0 * jit(63, i);
        if s > RUN - 40.0 || i % 3 == 2 {
            continue;
        }
        let mut to = set(s, z + 12.0 + 4.0 * jit(64, i), 0.9);
        to.flat = 0.2;
        to.off = 2.0;
        let mut rig = standing([0.1 * jit(65, i) as f32, 0.15 * jit(66, i) as f32, 0.0]);
        rig.turn = -1.0 - 0.25 * jit(67, i) as f32;
        bust(p, park, &wall, &to, &rig, if i % 4 == 2 { WOMAN | SHAWL } else if i % 4 == 0 { CAP | SHORN } else { HELMET | SHORN }, 110, carving.scaled(0.87));
    }
}

// ---------------------------------------------------------------- the gate

// On a face of a gate's pylon that looks along the axis (at a, towards `out`): a banner in folds on its pole, and under it two bowed heads.
pub fn gate(p: &mut Patch, park: &Park, a: f64, out: f64, o: f64, z: f64) {
    if !holds(p, park, a, o) {
        return;
    }
    let pal = p.pal;
    let linen = pal.hex(0xb9b09c);
    // towards the viewer's right
    let at_wall = |s: f64, d: f64| (a + out * d, o - out * s);
    let top = |_s: f64| z + 240.0;
    let wall = Wall { at: &at_wall, top: &top, back: 8.0 };
    let cast = casting(linen);
    let mirror = if o * out > 0.0 { 1.0f64 } else { -1.0 };
    // the cloth, in the carved thing's own frame: the pole at the pylon's outer edge
    let mut b = Batch::new();
    let side = mirror as f32;
    let (n, m) = (13, 6);
    let (mut grid, mut back) = (Vec::new(), Vec::new());
    for j in 0..m {
        let h = j as f32 / (m - 1) as f32;
        for i in 0..n {
            let u = i as f32 / (n - 1) as f32;
            let wave = sin(u * 9.0 + h * 2.0) * (3.0 + 9.0 * u);
            let y = 112.0 + h * 66.0 - u * u * (26.0 + 14.0 * (1.0 - h)) - u * 6.0;
            grid.push(at(side * (-58.0 + 122.0 * u), y + sin(u * 7.0) * 3.0, 11.0 + wave));
            back.push(at(0.0, 0.0, -9.0));
        }
    }
    cloth(&mut b, &cast, &grid, n, &back, linen, linen);
    rod(&mut b, &cast, &[at(side * -61.0, 20.0, 9.0), at(side * -61.0, 182.0, 9.0)], &[2.6, 2.4], &[2.6, 2.4], at(1.0, 0.0, 0.0), 6, pal.hex(0x6f665a));
    rod(&mut b, &cast, &[at(side * -61.0, 182.0, 9.0), at(side * -61.0, 196.0, 9.0)], &[4.5, 0.3], &[2.0, 0.3], at(1.0, 0.0, 0.0), 4, pal.hex(0x6f665a));
    let mut to = set(0.0, z + 8.0, 1.2);
    to.flat = 0.75;
    to.off = 0.0;
    p.b.mat = MAT_CONCRETE;
    lay(p, park, &wall, &to, &b);
    for (s, look, turn, kit, k) in [(-30.0, [0.2, 0.55, 0.0], 0.45, HELMET, 1.2f32), (36.0, [-0.2, 0.5, 0.1], -0.4, BARE_HEAD, 1.1)] {
        let mut to = set(s * mirror, z + 30.0 - (116.0 * k) as f64 + 14.0, k);
        to.flat = 0.5;
        to.off = 3.0;
        to.foot = z + 30.0;
        let mut rig = standing(look);
        rig.turn = turn * side;
        bust(p, park, &wall, &to, &rig, kit, 116, pal.hex(0xc2b9a6));
    }
}
