// paving - every spot of an organic street or an asphalt road has one surface (the richer look). The pieces of a road run through to the middle
// of a junction, and a disc lies there too. Laid over each other they would share a plane, and the depth test would pick another of them from
// every place one stands. So the shapes are gathered first, and then each is laid without what a higher one covers.
//
// Which one is higher must not depend on the chunk that asks, as two chunks draw one junction: it goes by the kind of shape and then by where
// in the world it lies, never by its number in the chunk's lists.

use fang::batch::Batch;
use fang::color::Color;

use crate::town::road_slope;

// What a shape is, the higher over the lower.
pub const PIECE: u8 = 1; // a street or a country road
pub const HIGHWAY: u8 = 2; // it lies on the roads that join it
pub const PATCH_UNDER: u8 = 0; // the disc or wedge of a node outside the towns: the roads that go on cover it
pub const PATCH_OVER: u8 = 3; // the disc or wedge of a junction in a town

const SPECK: f64 = 0.01; // square units: less than this is rounding

#[derive(Clone, Copy)]
pub struct Rank {
    pub class: u8,
    pub at: [f64; 4], // where it lies in the world: a piece's two ends, a node's place
}

impl Rank {
    pub fn over(&self, o: &Rank) -> bool {
        if self.class != o.class {
            return self.class > o.class;
        }
        for k in 0..4 {
            if self.at[k] != o.at[k] {
                return self.at[k] > o.at[k];
            }
        }
        false
    }
}

struct Shape {
    layer: usize,
    rank: Rank,
    poly: Vec<(f64, f64)>, // convex, chunk-local
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

pub struct Paving {
    pub gathering: bool,
    shapes: Vec<Shape>,
    next: usize, // the shapes are laid in the order they were gathered in
}

fn area2(p: &Vec<(f64, f64)>) -> f64 {
    let mut a = 0.0;
    for k in 0..p.len() {
        let q = p[(k + 1) % p.len()];
        a += p[k].0 * q.1 - q.0 * p[k].1;
    }
    a
}

// The part of convex `p` where a * x + b * y + c >= 0.
fn half(p: &Vec<(f64, f64)>, a: f64, b: f64, c: f64) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    let n = p.len();
    for k in 0..n {
        let (v, w) = (p[k], p[(k + 1) % n]);
        let dv = a * v.0 + b * v.1 + c;
        let dw = a * w.0 + b * w.1 + c;
        if dv >= 0.0 {
            out.push(v);
        }
        if (dv > 0.0 && dw < 0.0) || (dv < 0.0 && dw > 0.0) {
            let t = dv / (dv - dw);
            out.push((v.0 + (w.0 - v.0) * t, v.1 + (w.1 - v.1) * t));
        }
    }
    out
}

fn solid(p: &Vec<(f64, f64)>) -> bool {
    p.len() >= 3 && area2(p).abs() * 0.5 > SPECK
}

// Convex `p` without convex `cut`, as convex parts added to `out`.
pub fn without(p: &Vec<(f64, f64)>, cut: &Vec<(f64, f64)>, out: &mut Vec<Vec<(f64, f64)>>) {
    let turn = if area2(cut) > 0.0 { 1.0 } else { -1.0 };
    let mut rest = p.clone();
    let mut parts: Vec<Vec<(f64, f64)>> = Vec::new();
    for k in 0..cut.len() {
        let (v, w) = (cut[k], cut[(k + 1) % cut.len()]);
        // inside the cut is where this is above 0
        let (a, b) = (-(w.1 - v.1) * turn, (w.0 - v.0) * turn);
        let c = -(a * v.0 + b * v.1);
        if a * a + b * b < 1.0e-12 {
            continue;
        }
        let part = half(&rest, -a, -b, -c);
        if solid(&part) {
            parts.push(part);
        }
        rest = half(&rest, a, b, c);
        if !solid(&rest) {
            // nothing of it lies under the cut: whole, not in the parts it was taken apart to
            out.push(p.clone());
            return;
        }
    }
    for part in parts {
        out.push(part);
    }
}

impl Paving {
    pub fn new() -> Paving {
        Paving { gathering: true, shapes: Vec::new(), next: 0 }
    }

    // All shapes are known: the same calls again now lay them.
    pub fn gathered(&mut self) {
        self.gathering = false;
        self.next = 0;
    }

    // One shape of a layer (0 the pavement, 1 the asphalt), level `lift` above the mesh.
    pub fn lay(&mut self, b: &mut Batch, hn: &[f32; 121], layer: usize, rank: Rank, poly: &Vec<(f64, f64)>, lift: f64, col: Color) {
        if self.gathering {
            let mut s = Shape { layer: layer, rank: rank, poly: poly.clone(), x0: 1.0e9, y0: 1.0e9, x1: -1.0e9, y1: -1.0e9 };
            for k in 0..poly.len() {
                s.x0 = s.x0.min(poly[k].0);
                s.x1 = s.x1.max(poly[k].0);
                s.y0 = s.y0.min(poly[k].1);
                s.y1 = s.y1.max(poly[k].1);
            }
            self.shapes.push(s);
            return;
        }
        let me = self.next;
        self.next += 1;
        let mut parts: Vec<Vec<(f64, f64)>> = vec![poly.clone()];
        for k in 0..self.shapes.len() {
            let (s, m) = (&self.shapes[k], &self.shapes[me]);
            if k == me || s.layer != layer || !s.rank.over(&rank) || s.x0 >= m.x1 || s.x1 <= m.x0 || s.y0 >= m.y1 || s.y1 <= m.y0 || !solid(&s.poly) {
                continue;
            }
            let mut left: Vec<Vec<(f64, f64)>> = Vec::new();
            for q in 0..parts.len() {
                without(&parts[q], &s.poly, &mut left);
            }
            parts = left;
        }
        let mut none: Vec<u8> = Vec::new();
        for q in 0..parts.len() {
            road_slope(b, hn, &mut none, &parts[q], lift, 0.0, 0.0, 0.0, 0.0, col, false);
        }
    }
}
