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
