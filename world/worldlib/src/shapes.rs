// shapes - small low-poly solids added to a fang Batch. Coordinates are game units local to the chunk: x and y on the ground,
// h up; SCALE turns them into fang units (Fang X = game x, Fang Y = height, Fang Z = game y).

use fang::batch::{grain_along, Batch, GRAIN_NONE};
use crate::mats::{MAT_CONCRETE, MAT_INDOOR, MAT_LIT, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::hash::hash_int;

pub const SCALE: f64 = 0.01;

pub fn pt(x: f64, h: f64, y: f64) -> Vec3 {
    Vec3::new((x * SCALE) as f32, (h * SCALE) as f32, (y * SCALE) as f32)
}

// A triangle wound so that it faces away from the point `inside`.
pub fn tri_out(b: &mut Batch, a: u32, c: u32, d: u32, inside: Vec3, col: Color) {
    let pa = b.positions[a as usize];
    let pb = b.positions[c as usize];
    let pc = b.positions[d as usize];
    let n = (pb - pa).cross(pc - pa);
    let mid = (pa + pb + pc) * (1.0 / 3.0);
    if n.dot(mid - inside) >= 0.0 {
        b.add_tri(a, c, d, col);
    } else {
        b.add_tri(a, d, c, col);
    }
}

// A quad (corners in cyclic order) as two triangles, both facing away from `inside`.
pub fn quad_out(b: &mut Batch, a: u32, c: u32, d: u32, e: u32, inside: Vec3, col: Color) {
    tri_out(b, a, c, d, inside, col);
    tri_out(b, a, d, e, inside, col);
}

// The grain of a level quad of boards or indoor tiles: along its longer side, so that they follow the thing they are on however it is turned.
fn grain_of(b: &Batch, p0: Vec3, p1: Vec3, p2: Vec3) -> u8 {
    let mat = b.mat & !MAT_LIT;
    if b.grain != GRAIN_NONE || (mat & !MAT_INDOOR != MAT_WOOD && mat != MAT_CONCRETE | MAT_INDOOR) {
        return b.grain;
    }
    let u = p1 - p0;
    let v = p2 - p1;
    if u.y.abs() > 0.02 * (u.x.abs() + u.z.abs()) || v.y.abs() > 0.02 * (v.x.abs() + v.z.abs()) {
        return GRAIN_NONE;
    }
    // (a square one: along its first side, whatever rounding says)
    let along = if v.length() > u.length() * 1.01 { v } else { u };
    grain_along(along.x, along.z)
}

// A quad from four points.
pub fn quad_pts(b: &mut Batch, p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, inside: Vec3, col: Color) {
    let a = b.add_vertex(p0);
    let c = b.add_vertex(p1);
    let d = b.add_vertex(p2);
    let e = b.add_vertex(p3);
    let was = b.grain;
    b.grain = grain_of(b, p0, p1, p2);
    quad_out(b, a, c, d, e, inside, col);
    b.grain = was;
}

pub fn tri_pts(b: &mut Batch, p0: Vec3, p1: Vec3, p2: Vec3, inside: Vec3, col: Color) {
    let a = b.add_vertex(p0);
    let c = b.add_vertex(p1);
    let d = b.add_vertex(p2);
    tri_out(b, a, c, d, inside, col);
}

// jitter in [-1, 1) from a seed and an index
pub fn jit(seed: u32, k: u32) -> f64 {
    ((hash_int(seed as i32, k as i32) >> 8) as f64) / 8388608.0 - 1.0
}

fn angle(k: usize, sides: usize) -> f32 {
    (k as f32) * (6.2831855 / (sides as f32))
}

// A cone with its base at height `base` (no base face).
pub fn cone(b: &mut Batch, x: f64, y: f64, base: f64, r: f64, h: f64, sides: usize, col: Color) {
    let apex = b.add_vertex(pt(x, base + h, y));
    let ring0 = b.positions.len() as u32;
    for k in 0..sides {
        let a = angle(k, sides);
        b.add_vertex(pt(x + r * (cos(a) as f64), base, y + r * (sin(a) as f64)));
    }
    let inside = pt(x, base + h * 0.3, y);
    for k in 0..sides {
        let k1 = (k + 1) % sides;
        tri_out(b, ring0 + (k as u32), ring0 + (k1 as u32), apex, inside, col);
    }
}

// An upright prism; a top cap when `cap` is set (the bottom is never seen).
pub fn prism(b: &mut Batch, x: f64, y: f64, base: f64, r: f64, h: f64, sides: usize, cap: bool, col: Color) {
    let ring0 = b.positions.len() as u32;
    for k in 0..sides {
        let a = angle(k, sides);
        b.add_vertex(pt(x + r * (cos(a) as f64), base, y + r * (sin(a) as f64)));
    }
    for k in 0..sides {
        let a = angle(k, sides);
        b.add_vertex(pt(x + r * (cos(a) as f64), base + h, y + r * (sin(a) as f64)));
    }
    let inside = pt(x, base + h * 0.5, y);
    let n = sides as u32;
    for k in 0..sides {
        let k0 = k as u32;
        let k1 = ((k + 1) % sides) as u32;
        quad_out(b, ring0 + k0, ring0 + k1, ring0 + n + k1, ring0 + n + k0, inside, col);
    }
    if cap {
        let c = b.add_vertex(pt(x, base + h, y));
        for k in 0..sides {
            let k1 = (k + 1) % sides;
            tri_out(b, ring0 + n + (k as u32), ring0 + n + (k1 as u32), c, inside, col);
        }
    }
}

// A boulder for the richer look, in the same place and height as `blob` of these measures: a lump cut flat on several sides, as stone
// breaks, and a little of it under the ground. Nine columns and four rings of corners, each on the innermost of the cuts.
pub fn boulder(b: &mut Batch, x: f64, y: f64, h: f64, rx: f64, ry: f64, rz: f64, seed: u32, col: Color) {
    const COLS: usize = 9;
    const RINGS: usize = 4;
    const CUTS: usize = 9;
    // the cuts: a direction (unit, z up) and how far from the middle
    let mut cuts = [[0.0f64; 4]; CUTS];
    for i in 0..CUTS {
        let k = i as u32;
        let a = ((i as f32) + 0.4 * (jit(seed, k) as f32)) * (6.2831855 / 7.0) + (seed % 63) as f32 * 0.1;
        // seven round the side, leaning in towards the top; two over the top
        let up = if i < 7 { 0.22 + 0.30 * jit(seed ^ 5, k) } else { 0.93 + 0.05 * jit(seed ^ 5, k) };
        let out = (1.0 - up * up).max(0.0).sqrt();
        let far = if i < 7 { 0.80 + 0.13 * jit(seed ^ 9, k) } else { 0.82 + 0.10 * jit(seed ^ 9, k) };
        cuts[i] = [(cos(a) as f64) * out, (sin(a) as f64) * out, up, far];
    }
    let place = |cu: f64, su: f64, up: f64, wide: f64, k: u32| -> Vec3 {
        let (dx, dy) = (cu * wide, su * wide);
        let mut far = 1.0 + 0.05 * jit(seed ^ 21, k);
        for c in cuts.iter() {
            let d = dx * c[0] + dy * c[1] + up * c[2];
            if d > 0.05 {
                far = far.min(c[3] / d);
            }
        }
        pt(x + rx * far * dx, h + ry * far * up, y + rz * far * dy)
    };
    let heights: [(f64, f64); RINGS] = [(-0.42, 0.907), (0.10, 0.995), (0.52, 0.854), (0.84, 0.543)]; // sine and cosine of the ring's height
    let ring0 = b.positions.len() as u32;
    for r in 0..RINGS {
        for k in 0..COLS {
            let a = angle(k, COLS) + 0.35 * (r as f32);
            let v = place(cos(a) as f64, sin(a) as f64, heights[r].0, heights[r].1, (r * COLS + k) as u32);
            b.add_vertex(v);
        }
    }
    let top = b.add_vertex(place(1.0, 0.0, 1.0, 0.0, 99));
    let inside = pt(x, h, y);
    let n = COLS as u32;
    for k in 0..n {
        let k1 = (k + 1) % n;
        for r in 0..(RINGS as u32) - 1 {
            let lo = ring0 + r * n;
            tri_out(b, lo + k, lo + k1, lo + n + k, inside, col);
            tri_out(b, lo + k1, lo + n + k1, lo + n + k, inside, col);
        }
        let last = ring0 + ((RINGS as u32) - 1) * n;
        tri_out(b, last + k, last + k1, top, inside, col);
    }
}

// A rounded lump (two poles and a ring of `sides` points, radii jittered) centred at height `h`.
pub fn blob(b: &mut Batch, x: f64, y: f64, h: f64, rx: f64, ry: f64, rz: f64, sides: usize, seed: u32, col: Color) {
    let top = b.add_vertex(pt(x, h + ry, y));
    let bot = b.add_vertex(pt(x, h - ry * 0.8, y));
    let ring0 = b.positions.len() as u32;
    for k in 0..sides {
        let a = angle(k, sides);
        let j = 1.0 + 0.18 * jit(seed, k as u32);
        let jh = 0.18 * ry * jit(seed ^ 77, k as u32);
        b.add_vertex(pt(x + rx * j * (cos(a) as f64), h + jh, y + rz * j * (sin(a) as f64)));
    }
    let inside = pt(x, h, y);
    for k in 0..sides {
        let k1 = (k + 1) % sides;
        tri_out(b, ring0 + (k as u32), ring0 + (k1 as u32), top, inside, col);
        tri_out(b, ring0 + (k as u32), ring0 + (k1 as u32), bot, inside, col);
    }
}

// A small local frame for moving figures and loose objects. Lengths in game units, points in renderer space.
#[derive(Clone, Copy)]
pub struct Local {
    pub origin: Vec3,
    pub front: Vec3,
    pub up: Vec3,
    pub side: Vec3,
}

impl Local {
    pub fn new(x: f64, y: f64, z: f64, yaw: f32) -> Local {
        Local { origin: pt(x, z, y), front: Vec3::new(cos(yaw), 0.0, sin(yaw)), up: Vec3::new(0.0, 1.0, 0.0), side: Vec3::new(-sin(yaw), 0.0, cos(yaw)) }
    }

    pub fn at(&self, x: f32, h: f32, z: f32) -> Vec3 {
        self.origin + (self.front * x + self.up * h + self.side * z) * 0.01
    }

    pub fn tilt(&self, origin: Vec3, pitch: f32) -> Local {
        Local { origin: origin, front: self.front * cos(pitch) + self.up * sin(pitch), up: self.up * cos(pitch) - self.front * sin(pitch), side: self.side }
    }

    // Six-sided oval with tapered ends and a broad middle.
    pub fn oval(&self, b: &mut Batch, p: Vec3, length: f32, height: f32, width: f32, col: Color) {
        let axis = self.front * (0.01 * length);
        let start = b.add_vertex(p - axis);
        let end = b.add_vertex(p + axis);
        for i in 0..6 {
            let a = angle(i, 6);
            let q = p + (self.up * (height * cos(a)) + self.side * (width * sin(a))) * 0.01;
            b.add_vertex(q - axis * 0.51);
            b.add_vertex(q + axis * 0.51);
        }
        for i in 0..6u32 {
            let l = end + 1 + 2 * i;
            let r = end + 1 + 2 * ((i + 1) % 6);
            tri_out(b, start, l, r, p, col);
            quad_out(b, l, l + 1, r + 1, r, p, col);
            tri_out(b, end, l + 1, r + 1, p, col);
        }
    }
}

// Tapered, capped link between two joints. Radii are in game units.
// A flat disc of radius r round c, in the plane of the unit vectors u and v, seen from the side away from `behind`.
pub fn disc(b: &mut Batch, c: Vec3, u: Vec3, v: Vec3, behind: Vec3, r: f32, col: Color) {
    let at = |k: usize| c + (u * cos(angle(k % 16, 16)) + v * sin(angle(k % 16, 16))) * (r * 0.01);
    for k in 0..16 {
        tri_pts(b, c, at(k), at(k + 1), behind, col);
    }
}

pub fn link(b: &mut Batch, p: Vec3, q: Vec3, r: f32, tip: f32, col: Color) {
    let d = (q - p).normalized();
    let axis = if d.y.abs() < 0.9 { Vec3::new(0.0, 1.0, 0.0) } else { Vec3::new(1.0, 0.0, 0.0) };
    let u = d.cross(axis).normalized();
    let v = d.cross(u);
    let base = b.positions.len() as u32;
    for i in 0..5 {
        let a = angle(i, 5);
        let w = (u * cos(a) + v * sin(a)) * 0.01;
        b.add_vertex(p + w * r);
        b.add_vertex(q + w * tip);
    }
    let mid = (p + q) * 0.5;
    for i in 0..5u32 {
        let l = base + 2 * i;
        let h = base + 2 * ((i + 1) % 5);
        quad_out(b, l, h, h + 1, l + 1, mid, col);
        if i > 0 && i < 4 {
            tri_out(b, base, l, h, mid, col);
            tri_out(b, base + 1, l + 1, h + 1, mid, col);
        }
    }
}

// A box along a trunk or a post from `h0` to `h1`, `w` to either side of its middle (`q` to the side, `p` before). `at(h, p, q)`: a place on it.
pub(crate) fn beam(out: &mut Batch, at: &dyn Fn(f64, f64, f64) -> Vec3, h0: f64, h1: f64, w: f64, q: f64, p: f64, col: Color) {
    let inside = at((h0 + h1) * 0.5, p, q);
    let c = |k: usize, h: f64| -> Vec3 {
        let (a, b) = [(-w, -w), (w, -w), (w, w), (-w, w)][k % 4];
        at(h, p + a, q + b)
    };
    for k in 0..4 {
        quad_pts(out, c(k, h0), c(k + 1, h0), c(k + 1, h1), c(k, h1), inside, col);
    }
    quad_pts(out, c(0, h1), c(1, h1), c(2, h1), c(3, h1), inside, col);
    quad_pts(out, c(0, h0), c(1, h0), c(2, h0), c(3, h0), inside, col);
}
