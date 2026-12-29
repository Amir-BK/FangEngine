// solids - closed shapes for the things one looks at from a metre away: boards with a thickness, round tubes, turned posts, lofts through
// rings. Corners are shared, nothing is open from behind, and every shape finds its outside itself, so it does not matter which way round
// it was described. (The props of the statue park began it; docs/design/props.md has the rules.)

use fang::batch::{grain_along, Batch};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};

use crate::shapes::pt;

pub const TAU: f32 = 6.2831855;

// Where a thing stands: its own u, w and h (game units) in the batch. u and w lie on the ground, or lean with it.
#[derive(Clone, Copy)]
pub struct Here {
    pub origin: Vec3,
    pub u: Vec3,
    pub w: Vec3,
    pub up: Vec3,
}

impl Here {
    // On the ground at (x, y), height g: u along (ux, uy), w a quarter turn on from it.
    pub fn new(x: f64, y: f64, g: f64, ux: f64, uy: f64) -> Here {
        let origin = pt(x, g, y);
        Here { origin: origin, u: pt(x + ux, g, y + uy) - origin, w: pt(x - uy, g, y + ux) - origin, up: Vec3::new(0.0, 0.01, 0.0) }
    }

    pub fn at(&self, u: f64, w: f64, h: f64) -> Vec3 {
        self.origin + self.u * (u as f32) + self.w * (w as f32) + self.up * (h as f32)
    }

    // The same frame moved to (u, w, h) of this one and turned by `turn` radians.
    pub fn moved(&self, u: f64, w: f64, h: f64, turn: f64) -> Here {
        let (c, s) = (cos(turn as f32), sin(turn as f32));
        Here { origin: self.at(u, w, h), u: self.u * c + self.w * s, w: self.w * c - self.u * s, up: self.up }
    }

    // Tipped over about its w: by `by` (the sine of the angle) towards +u.
    pub fn tipped(&self, by: f64) -> Here {
        let s = by as f32;
        let c = (1.0 - s * s).max(0.0).sqrt();
        Here { origin: self.origin, u: self.u * c - self.up * s, w: self.w, up: self.up * c + self.u * s }
    }

    // The grain of wood that runs along u.
    pub fn grain(&self) -> u8 {
        grain_along(self.u.x, self.u.z)
    }

    // A ring of `sides` points round (u, w) at height h, `ru` and `rw` wide.
    pub fn ring(&self, u: f64, w: f64, h: f64, ru: f64, rw: f64, sides: usize) -> Vec<Vec3> {
        let mut out = Vec::new();
        for k in 0..sides {
            let t = ((k as f32) + 0.5) * (TAU / (sides as f32));
            out.push(self.at(u + ru * (cos(t) as f64), w + rw * (sin(t) as f64), h));
        }
        out
    }

    // A block with all six faces.
    pub fn block(&self, b: &mut Batch, u0: f64, u1: f64, w0: f64, w1: f64, h0: f64, h1: f64, col: Color) {
        let ring = |h: f64| vec![self.at(u0, w0, h), self.at(u1, w0, h), self.at(u1, w1, h), self.at(u0, w1, h)];
        loft(b, &vec![ring(h0), ring(h1)], true, col);
    }

    // One that stands in the ground: without its bottom.
    pub fn stump(&self, b: &mut Batch, u0: f64, u1: f64, w0: f64, w1: f64, h0: f64, h1: f64, col: Color) {
        let ring = |h: f64| vec![self.at(u0, w0, h), self.at(u1, w0, h), self.at(u1, w1, h), self.at(u0, w1, h)];
        shell(b, &vec![ring(h0), ring(h1)], false, true, col);
    }

    // A turned thing round the upright through (u, w): its outline as (radius, height) from the bottom up. Closed at the top, open below.
    pub fn lathe(&self, b: &mut Batch, u: f64, w: f64, outline: &[(f64, f64)], sides: usize, col: Color) {
        let mut rings = Vec::new();
        for q in outline {
            rings.push(self.ring(u, w, q.1, q.0, q.0, sides));
        }
        shell(b, &rings, false, true, col);
    }

    // A flat patch in the upright plane w = `w`, seen from the side `out` (1 or -1) of it.
    pub fn plate(&self, b: &mut Batch, u0: f64, u1: f64, w: f64, h0: f64, h1: f64, out: f64, col: Color) {
        face(b, [self.at(u0, w, h0), self.at(u1, w, h0), self.at(u1, w, h1), self.at(u0, w, h1)], self.at(u0, w - out, h0), col);
    }

    // A bar of one thickness through points (u, w, h).
    pub fn bar(&self, b: &mut Batch, points: &[[f64; 3]], r: f64, sides: usize, col: Color) {
        let mut path = Vec::new();
        let mut radius = Vec::new();
        for q in points {
            path.push(self.at(q[0], q[1], q[2]));
            radius.push(r);
        }
        tube(b, &path, &radius, sides, col);
    }

    // A board from `p` to `q`, points (u, w, h) of its middle line: half its width along `across` (u, w, h), half its thickness `thick`.
    pub fn board(&self, b: &mut Batch, p: [f64; 3], q: [f64; 3], across: [f64; 3], thick: f64, col: Color) {
        let (a, c) = (self.at(p[0], p[1], p[2]), self.at(q[0], q[1], q[2]));
        let wide = self.at(across[0], across[1], across[2]) - self.origin;
        let out = (c - a).cross(wide).normalized() * ((thick * 0.01) as f32);
        let end = |m: Vec3| vec![m - wide - out, m + wide - out, m + wide + out, m - wide + out];
        loft(b, &vec![end(a), end(c)], true, col);
    }
}

// One face of four corners in cyclic order, seen from the side `inside` is not on.
pub fn face(b: &mut Batch, c: [Vec3; 4], inside: Vec3, col: Color) {
    crate::shapes::quad_pts(b, c[0], c[1], c[2], c[3], inside, col);
}

// The surface through rings of as many points each, one after another; with `caps` its two ends are closed (by fans, so they have to be
// convex).
pub fn loft(b: &mut Batch, rings: &Vec<Vec<Vec3>>, caps: bool, col: Color) {
    shell(b, rings, caps, caps, col);
}

// The same with its first and its last end closed or not.
pub fn shell(b: &mut Batch, rings: &Vec<Vec<Vec3>>, first: bool, end: bool, col: Color) {
    let n = rings[0].len();
    let base = b.positions.len() as u32;
    let mut mid = Vec3::ZERO; // of the first ring: what is measured from there makes nothing of an end left open
    for r in rings.iter() {
        for q in r.iter() {
            b.add_vertex(*q);
        }
    }
    for q in rings[0].iter() {
        mid = mid + *q * (1.0 / (n as f32));
    }
    let mut tris: Vec<[u32; 3]> = Vec::new();
    let id = |r: usize, k: usize| base + (r * n + k % n) as u32;
    for r in 0..rings.len() - 1 {
        for k in 0..n {
            tris.push([id(r, k), id(r, k + 1), id(r + 1, k + 1)]);
            tris.push([id(r, k), id(r + 1, k + 1), id(r + 1, k)]);
        }
    }
    let last = rings.len() - 1;
    for k in 1..n - 1 {
        if first {
            tris.push([id(0, 0), id(0, k + 1), id(0, k)]);
        }
        if end {
            tris.push([id(last, 0), id(last, k), id(last, k + 1)]);
        }
    }
    // turned over if it encloses less than nothing
    let mut room = 0.0f32;
    for t in tris.iter() {
        let (p, q, r) = (b.positions[t[0] as usize] - mid, b.positions[t[1] as usize] - mid, b.positions[t[2] as usize] - mid);
        room += p.dot(q.cross(r));
    }
    for t in tris.iter() {
        if room >= 0.0 {
            b.add_tri(t[0], t[1], t[2], col);
        } else {
            b.add_tri(t[0], t[2], t[1], col);
        }
    }
}

// A thing without thickness, seen from both sides: four corners in cyclic order (two alike for a triangle).
pub fn sheet(b: &mut Batch, c: [Vec3; 4], col: Color) {
    let base = b.positions.len() as u32;
    for q in c.iter() {
        b.add_vertex(*q);
    }
    for t in [[0, 1, 2], [0, 2, 3]] {
        b.add_tri(base + t[0], base + t[1], base + t[2], col);
        b.add_tri(base + t[0], base + t[2], base + t[1], col);
    }
}

// A round bar along a path, each point with its own radius (game units); closed at both ends.
pub fn tube(b: &mut Batch, path: &[Vec3], radius: &[f64], sides: usize, col: Color) {
    let mut rings = Vec::new();
    let mut side = Vec3::ZERO;
    for i in 0..path.len() {
        let d = (path[(i + 1).min(path.len() - 1)] - path[if i > 0 { i - 1 } else { 0 }]).normalized();
        // (carried along the path, so that the bar does not twist)
        let mut s = side - d * side.dot(d);
        if s.length_sq() < 1.0e-6 {
            let axis = if d.y.abs() < 0.9 { Vec3::new(0.0, 1.0, 0.0) } else { Vec3::new(1.0, 0.0, 0.0) };
            s = d.cross(axis);
        }
        side = s.normalized();
        let other = d.cross(side);
        let r = (radius[i] * 0.01) as f32;
        let mut ring = Vec::new();
        for k in 0..sides {
            let t = ((k as f32) + 0.5) * (TAU / (sides as f32));
            ring.push(path[i] + (side * cos(t) + other * sin(t)) * r);
        }
        rings.push(ring);
    }
    loft(b, &rings, true, col);
}
