// shapes - small low-poly solids added to a fang Batch. Coordinates are game units local to the chunk: x and y on the ground,
// h up; SCALE turns them into fang units (Fang X = game x, Fang Y = height, Fang Z = game y).

use fang::batch::Batch;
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

// A quad from four points.
pub fn quad_pts(b: &mut Batch, p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, inside: Vec3, col: Color) {
    let a = b.add_vertex(p0);
    let c = b.add_vertex(p1);
    let d = b.add_vertex(p2);
    let e = b.add_vertex(p3);
    quad_out(b, a, c, d, e, inside, col);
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
