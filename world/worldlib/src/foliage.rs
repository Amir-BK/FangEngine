// foliage - the trees and bushes of the richer look (Pal::rich), for the chunks that are built with everything. A tree stands where the
// plain one stands and fills the same envelope (height, crown width, colour), so the obstacles and the far trees' stand-ins still fit:
// a tapered trunk with roots, a broadleaf crown of several irregular clumps, a pine of five drooping tiers. The clumps and tiers are
// functions of the tree alone, so that the sprays of leaves near the camera (groundcover.rs) sit on the crown that was drawn.

use fang::batch::Batch;
use crate::mats::{MAT_BARK, MAT_FOLIAGE};
use fang::color::Color;
use fang::math::{cos, sin};
use worldgen::hash::roll;
use worldgen::trees::{TreeStyle, AUTUMN, PINE};

use crate::gfx::Pal;
use crate::shapes::{jit, pt, tri_pts};

pub const CLUMPS: usize = 7; // of a broadleaf crown: the four of the plain tree and three small ones that break its outline
pub const TIERS: usize = 5; // of a pine

const TAU: f64 = 6.283185307179586;

// One clump of a crown: its middle (from the tree's foot), its radius and colour.
#[derive(Clone, Copy)]
pub struct Clump {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub r: f64,
    pub col: Color,
}

// One tier of a pine: the height of its skirt and of its point (from the tree's foot), its radius and colour.
#[derive(Clone, Copy)]
pub struct Tier {
    pub z: f64,
    pub top: f64,
    pub r: f64,
    pub col: Color,
}

fn between(p: u8, q: u8, t: f64) -> u8 {
    ((p as f64) * (1.0 - t) + (q as f64) * t).max(0.0).min(255.0) as u8
}

pub fn mixed(a: Color, b: Color, t: f64) -> Color {
    Color::rgb(between(a.r, b.r, t), between(a.g, b.g, t), between(a.b, b.b, t))
}

fn shaded(c: Color, t: f64) -> Color {
    c.scaled(t as f32)
}

fn scaled_channel(v: u8, f: f64) -> u8 {
    ((v as f64) * f).max(0.0).min(255.0) as u8
}

// Each tree a little warmer or cooler than the palette, so that a wood is not one flat green.
pub fn hued(c: Color, gx: i32, gy: i32) -> Color {
    let k = 2.0 * roll(gx, gy, 45) - 1.0;
    Color::rgb(scaled_channel(c.r, 1.0 + 0.10 * k), scaled_channel(c.g, 1.0 + 0.01 * k), scaled_channel(c.b, 1.0 - 0.09 * k))
}

// How far the top of a tree of height `height` stands off its foot: a little lean, well inside what the obstacle allows.
pub fn lean(gx: i32, gy: i32, height: f64) -> (f64, f64) {
    ((roll(gx, gy, 41) - 0.5) * 0.05 * height, (roll(gx, gy, 42) - 0.5) * 0.05 * height)
}

// The colour of a broadleaf crown's tone (0 or 1).
fn tone_colour(pal: &Pal, ts: &TreeStyle, swamp: bool, tone: usize) -> Color {
    if swamp {
        pal.cypress[tone]
    } else if ts.kind == AUTUMN {
        pal.autumn[tone]
    } else {
        pal.leaf[tone]
    }
}

// The clumps of the broadleaf (or cypress) crown of the tree in cell (gx, gy), `th` high.
pub fn crown(pal: &Pal, ts: &TreeStyle, blobs: &[[f64; 5]; 4], swamp: bool, th: f64, gx: i32, gy: i32, out: &mut [Clump; CLUMPS]) {
    let k = th / ts.height;
    let (lx, ly) = lean(gx, gy, th);
    for i in 0..4 {
        let bl = blobs[i];
        let tone = if bl[4] > 0.5 { 1 } else { 0 };
        let z = bl[2] * k;
        out[i] = Clump { x: bl[0] + lx * z / th, y: bl[1] + ly * z / th, z: z, r: bl[3] * k, col: hued(tone_colour(pal, ts, swamp, tone).scaled(ts.tint as f32), gx, gy) };
    }
    for j in 0..3 {
        let of = out[j + 1];
        let a = TAU * roll(gx, gy, 46 + (j as i32));
        let up = roll(gx, gy, 49 + (j as i32)) - 0.25;
        out[4 + j] = Clump {
            x: of.x + (cos(a as f32) as f64) * of.r * 0.72,
            y: of.y + (sin(a as f32) as f64) * of.r * 0.72,
            z: of.z + of.r * 0.8 * up,
            r: of.r * 0.46,
            col: shaded(of.col, 1.07),
        };
    }
}

pub fn tier(pal: &Pal, ts: &TreeStyle, i: usize, gx: i32, gy: i32) -> Tier {
    let t = (i as f64) / ((TIERS - 1) as f64);
    let z = ts.layer_z[0] + t * (ts.layer_z[2] - ts.layer_z[0]);
    let col = if t < 0.5 { mixed(pal.canopy[0], pal.canopy[1], 2.0 * t) } else { mixed(pal.canopy[1], pal.canopy[2], 2.0 * t - 1.0) };
    Tier { z: z, top: z + ts.layer_h * (0.75 + 0.35 * t), r: ts.layer_r[0] * (1.0 - 0.55 * t), col: hued(col.scaled(ts.tint as f32), gx, gy) }
}

// A colour for one face of a clump: the lower faces darker (they are inside the crown's shade), each a shade of its own.
fn face_colour(col: Color, level: f64, seed: u32, k: u32) -> Color {
    shaded(col, 0.94 + 0.19 * level + 0.07 * jit(seed ^ 0x51, k))
}

// An irregular clump: two rings of `sides` points, twisted against each other, between two poles (rings 2), or one ring (rings 1).
fn clump(b: &mut Batch, x: f64, y: f64, h: f64, r: f64, ry: f64, sides: usize, rings: usize, seed: u32, col: Color) {
    let top = pt(x, h + ry, y);
    let bot = pt(x, h - ry * 0.75, y);
    let inside = pt(x, h, y);
    let turn = jit(seed ^ 3, 1) * 3.14;
    let mut ring = [[top; 6]; 2];
    for q in 0..rings {
        let (zr, rr) = if rings == 1 { (0.0, 1.0) } else if q == 0 { (-0.30, 0.98) } else { (0.36, 0.86) };
        for s in 0..sides {
            let a = turn + TAU * ((s as f64) + 0.5 * (q as f64)) / (sides as f64);
            let n = (q * 8 + s) as u32;
            let j = 1.0 + 0.20 * jit(seed, n);
            let jh = 0.16 * ry * jit(seed ^ 77, n);
            ring[q][s] = pt(x + r * rr * j * (cos(a as f32) as f64), h + zr * ry + jh, y + r * rr * j * (sin(a as f32) as f64));
        }
    }
    let upper = rings - 1;
    for s in 0..sides {
        let s1 = (s + 1) % sides;
        tri_pts(b, ring[0][s], ring[0][s1], bot, inside, face_colour(col, -1.0, seed, s as u32));
        tri_pts(b, ring[upper][s], ring[upper][s1], top, inside, face_colour(col, 0.8, seed, (s + 8) as u32));
        if rings == 2 {
            tri_pts(b, ring[0][s], ring[0][s1], ring[1][s], inside, face_colour(col, -0.2, seed, (s + 16) as u32));
            tri_pts(b, ring[1][s], ring[1][s1], ring[0][s1], inside, face_colour(col, 0.2, seed, (s + 24) as u32));
        }
    }
}

// A trunk that tapers towards its top and leans with the crown, with three roots running into the ground.
fn trunk(b: &mut Batch, lx: f64, ly: f64, h: f64, ts: &TreeStyle, col: Color, gx: i32, gy: i32) {
    b.mat = MAT_BARK;
    let r = ts.trunk_r;
    let top = ts.trunk_h * 1.15;
    let (nx, ny) = lean(gx, gy, ts.height);
    let tx = nx * top / ts.height;
    let ty = ny * top / ts.height;
    let turn = TAU * roll(gx, gy, 44);
    let inside = pt(lx, h + top * 0.3, ly);
    for k in 0..5 {
        let a0 = (turn + TAU * (k as f64) / 5.0) as f32;
        let a1 = (turn + TAU * ((k + 1) as f64) / 5.0) as f32;
        let (c0, s0, c1, s1) = (cos(a0) as f64, sin(a0) as f64, cos(a1) as f64, sin(a1) as f64);
        let p0 = pt(lx + r * 1.18 * c0, h - 4.0, ly + r * 1.18 * s0);
        let p1 = pt(lx + r * 1.18 * c1, h - 4.0, ly + r * 1.18 * s1);
        let p2 = pt(lx + tx + r * 0.68 * c1, h + top, ly + ty + r * 0.68 * s1);
        let p3 = pt(lx + tx + r * 0.68 * c0, h + top, ly + ty + r * 0.68 * s0);
        tri_pts(b, p0, p1, p2, inside, col);
        tri_pts(b, p0, p2, p3, inside, col);
    }
    for k in 0..3 {
        let a = turn + TAU * ((k as f64) + 0.25 * jit(gx as u32, (k as u32) ^ (gy as u32))) / 3.0;
        let (c, s) = (cos(a as f32) as f64, sin(a as f32) as f64);
        let tip = pt(lx + r * 2.6 * c, h - 2.5, ly + r * 2.6 * s);
        let up = pt(lx + r * 0.95 * c, h + r * 1.7, ly + r * 0.95 * s);
        let left = pt(lx + r * (0.8 * c - 0.75 * s), h - 3.0, ly + r * (0.8 * s + 0.75 * c));
        let right = pt(lx + r * (0.8 * c + 0.75 * s), h - 3.0, ly + r * (0.8 * s - 0.75 * c));
        let core = pt(lx, h - 2.0, ly);
        tri_pts(b, tip, left, up, core, col);
        tri_pts(b, tip, up, right, core, col);
    }
}

// A broadleaf (or cypress) tree with its foot at (lx, ly, h).
pub fn broadleaf(b: &mut Batch, pal: &Pal, lx: f64, ly: f64, h: f64, ts: &TreeStyle, blobs: &[[f64; 5]; 4], swamp: bool, th: f64, gx: i32, gy: i32) {
    trunk(b, lx, ly, h, ts, if swamp { pal.cypress_trunk } else { pal.trunk }, gx, gy);
    b.mat = MAT_FOLIAGE;
    let mut list = [Clump { x: 0.0, y: 0.0, z: 0.0, r: 0.0, col: Color::BLACK }; CLUMPS];
    crown(pal, ts, blobs, swamp, th, gx, gy, &mut list);
    let seed = (gx.wrapping_mul(31).wrapping_add(gy.wrapping_mul(17))) as u32;
    for i in 0..CLUMPS {
        let c = list[i];
        let (sides, rings) = if i == 0 { (6, 2) } else if i < 4 { (5, 2) } else { (5, 1) };
        clump(b, lx + c.x, ly + c.y, h + c.z, c.r, c.r * 0.85, sides, rings, seed.wrapping_add(i as u32), c.col);
    }
}

// A pine with its foot at (lx, ly, h): tiers whose skirts end in drooping points, darker underneath.
pub fn pine(b: &mut Batch, pal: &Pal, lx: f64, ly: f64, h: f64, ts: &TreeStyle, gx: i32, gy: i32) {
    trunk(b, lx, ly, h, ts, pal.trunk, gx, gy);
    b.mat = MAT_FOLIAGE;
    let (nx, ny) = lean(gx, gy, ts.height);
    let seed = (gx.wrapping_mul(29).wrapping_add(gy.wrapping_mul(13))) as u32;
    let turn = TAU * roll(gx, gy, 43);
    for i in 0..TIERS {
        let t = tier(pal, ts, i, gx, gy);
        let cx = lx + nx * t.z / ts.height;
        let cy = ly + ny * t.z / ts.height;
        let apex = pt(lx + nx * t.top / ts.height, h + t.top, ly + ny * t.top / ts.height);
        let under = pt(cx, h + t.z + ts.layer_h * 0.24, cy);
        let core = pt(cx, h + t.z + ts.layer_h * 0.12, cy);
        let mut rim = [apex; 10];
        for k in 0..10 {
            let a = turn + TAU * ((k as f64) / 10.0 + 0.137 * (i as f64));
            let outer = k % 2 == 0;
            let j = jit(seed.wrapping_add(i as u32), k as u32);
            let r = if outer { t.r * (1.07 + 0.11 * j) } else { t.r * 0.70 };
            let z = if outer { t.z - ts.layer_h * (0.07 + 0.05 * j) } else { t.z + ts.layer_h * 0.10 };
            rim[k] = pt(cx + r * (cos(a as f32) as f64), h + z, cy + r * (sin(a as f32) as f64));
        }
        for k in 0..10 {
            let k1 = (k + 1) % 10;
            let shade = 0.94 + 0.09 * jit(seed ^ 0x77, (i * 16 + k) as u32);
            tri_pts(b, rim[k], rim[k1], apex, core, shaded(t.col, shade));
            // the underside faces down: away from a point above it
            tri_pts(b, rim[k], rim[k1], under, apex, shaded(t.col, 0.62));
        }
    }
}

// A bush of three lumps (ZombieGame's BUSH_BLOBS), `s` times their size, turned by `turn` (radians).
pub fn bush(b: &mut Batch, lx: f64, ly: f64, h: f64, s: f64, turn: f64, col: Color, seed: u32) {
    b.mat = MAT_FOLIAGE;
    let blobs: [[f64; 3]; 3] = [[0.0, 0.0, 15.0], [14.0, 5.0, 11.0], [-11.0, 8.0, 10.0]];
    let (c, q) = (cos(turn as f32) as f64, sin(turn as f32) as f64);
    for i in 0..3 {
        let bx = (blobs[i][0] * c - blobs[i][1] * q) * s;
        let by = (blobs[i][0] * q + blobs[i][1] * c) * s;
        let r = blobs[i][2] * s;
        let rings = if i == 0 { 2 } else { 1 };
        clump(b, lx + bx, ly + by, h + r * 0.55, r * 0.74, r * 0.82, 5, rings, seed.wrapping_add(i as u32), shaded(col, 0.88 + 0.08 * (i as f64)));
        // leaves all over the lump, standing out of it: they make the bush's outline
        let mid = pt(lx + bx, h + r * 0.4, ly + by);
        for k in 0..16 {
            let n = (i * 32 + k) as u32;
            let a = turn + TAU * ((k as f64) * 0.618 + 0.2 * jit(seed, n));
            let up = -0.1 + 1.1 * ((k as f64) + 0.5) / 16.0;
            let flat = (1.0 - (up * up).min(0.9)).sqrt();
            let (u, v) = (cos(a as f32) as f64, sin(a as f32) as f64);
            let out = r * flat * 0.70;
            let z = h + r * (0.55 + 0.63 * up);
            let p0 = pt(lx + bx + out * u + 0.30 * r * v, z - 0.06 * r, ly + by + out * v - 0.30 * r * u);
            let p1 = pt(lx + bx + out * u - 0.30 * r * v, z + 0.06 * r, ly + by + out * v + 0.30 * r * u);
            let tip = pt(lx + bx + r * 1.14 * flat * u, h + r * (0.62 + 0.95 * up), ly + by + r * 1.14 * flat * v);
            tri_pts(b, p0, p1, tip, mid, shaded(col, 1.02 + 0.22 * up + 0.12 * jit(seed ^ 5, n)));
        }
    }
}

// Is this tree style drawn as a pine (the swamp's pines are cypresses, drawn as broadleaf crowns)?
pub fn is_pine(ts: &TreeStyle, swamp: bool) -> bool {
    ts.kind == PINE && !swamp
}
