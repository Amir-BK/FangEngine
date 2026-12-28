// hedge - how a hedge of the towns looks (townprops.rs says where one stands): a clipped but living one. Its body is drawn into the
// chunk; near the camera small leaves stand on it (groundcover.rs has their shapes, plant.vert draws them), as sprays do on a crown.
// A hedge is laid in runs that know nothing of each other, so its height, its bulges and its colour are functions of the place in the
// world: two runs that meet have the same outline there. What stops people is the plain box of townprops.rs.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::MAT_FOLIAGE;
use fang::color::Color;
use fang::math::{atan2, Vec3};
use worldgen::hash::{hash2, roll};
use worldgen::noise::vnoise2;

use crate::chunk::{surf, Chunk, NODES};
use crate::foliage;
use crate::gfx::Pal;
use crate::groundcover::{turn_of, Plant, HEDGE_SIDE, HEDGE_TOP};
use crate::obstacle::{Obstacle, KIND_FENCE};
use crate::shapes::{jit, pt, quad_pts};

pub const HIGH: f64 = 34.0;
pub const WIDE: f64 = 18.0;
pub const DEEP: f64 = 12.0; // its obstacle reaches this far into the ground
const PART: f64 = 20.0; // the body has a cross-section about every so far
const RINGS: usize = 4; // the points of a cross-section on one side: foot, belly, shoulder, edge of the top
const LEAF: f64 = 8.0; // the size of a cluster of leaves
const ROWS: [f64; 3] = [0.38, 0.66, 0.92]; // how high on a side the clusters hang, of its height

// Is this the obstacle of a hedge? As high as no fence is, and thick.
pub fn is_hedge(o: &Obstacle) -> bool {
    o.kind == KIND_FENCE && o.prop && (o.top - o.z0 - HIGH - DEEP).abs() < 0.5 && (o.hv - 0.5 * WIDE).abs() < 0.5
}

// One run: its middle (local to the chunk, whose corner is (ox, oy)), its direction and half its length.
pub struct Run {
    pub x: f64,
    pub y: f64,
    pub ox: f64,
    pub oy: f64,
    pub ux: f64,
    pub uy: f64,
    pub half: f64,
}

impl Run {
    fn spot(&self, a: f64, c: f64) -> (f64, f64) {
        (self.x + self.ux * a - self.uy * c, self.y + self.uy * a + self.ux * c)
    }

    // The outline at `a` along the run on the side `sg` (-1 or 1): how far from the middle line and how high each point is.
    fn outline(&self, hn: &[f32; 121], a: f64, sg: f64) -> [[f64; 2]; RINGS] {
        let (lx, ly) = self.spot(a, 0.0);
        let (wx, wy) = (self.ox + lx, self.oy + ly);
        let g = surf(hn, lx, ly);
        let top = HIGH + 5.0 * (vnoise2(wx / 75.0, wy / 75.0, 391) - 0.5) + 2.4 * (vnoise2(wx / 19.0, wy / 19.0, 392) - 0.5);
        // (each side bulges in its own way: read a little way off on that side)
        let (sx, sy) = (wx - self.uy * sg * 40.0, wy + self.ux * sg * 40.0);
        let mut out = [[0.0; 2]; RINGS];
        for k in 0..RINGS {
            let bulge = 2.6 * (vnoise2(sx / 23.0, sy / 23.0, 393 + (k as i32)) - 0.5);
            out[k] = [[7.6, 8.8, 8.2, 5.0][k] + bulge, g + [-3.0, 0.40 * top, 0.84 * top, top][k]];
        }
        out
    }

    // Hedges run from a yellowish to a deep green, all of one garden much the same.
    fn colour(&self, pal: &Pal, a: f64) -> Color {
        let (lx, ly) = self.spot(a, 0.0);
        let t = vnoise2((self.ox + lx) / 700.0, (self.oy + ly) / 700.0, 398);
        foliage::mixed(pal.hex(0x688655), pal.hex(0x8a9e60), (1.6 * t - 0.3).max(0.0).min(1.0))
    }

    // How many parts the body has.
    fn parts(&self) -> usize {
        ((2.0 * self.half / PART).round() as usize).max(1)
    }

    // The body. `closed`: the line stops at the end of this run (its start always has a face: nothing says whether another joins it).
    pub fn draw(&self, b: &mut Batch, pal: &Pal, hn: &[f32; 121], closed: bool) {
        b.mat = MAT_FOLIAGE;
        let n = self.parts();
        let step = 2.0 * self.half / (n as f64);
        let put = |a: f64, c: f64, h: f64| -> Vec3 {
            let (x, y) = self.spot(a, c);
            pt(x, h, y)
        };
        let shade = [0.70f32, 0.84, 0.94]; // dark at the foot; the leaves on it are lighter
        let mut l0 = self.outline(hn, -self.half, -1.0);
        let mut r0 = self.outline(hn, -self.half, 1.0);
        for i in 0..(n + 1) {
            let a0 = -self.half + (i as f64) * step;
            let col = self.colour(pal, a0).scaled(0.90);
            let seed = hash_of(self.ox + self.x + self.ux * a0, self.oy + self.y + self.uy * a0);
            if i == 0 || (i == n && closed) {
                let inside = put(if i == 0 { a0 + 10.0 } else { a0 - 10.0 }, 0.0, 0.5 * (l0[0][1] + l0[3][1]));
                for k in 0..(RINGS - 1) {
                    quad_pts(b, put(a0, -l0[k][0], l0[k][1]), put(a0, r0[k][0], r0[k][1]), put(a0, r0[k + 1][0], r0[k + 1][1]), put(a0, -l0[k + 1][0], l0[k + 1][1]), inside, col.scaled(shade[k]));
                }
            }
            if i == n {
                break;
            }
            let a1 = a0 + step;
            let l1 = self.outline(hn, a1, -1.0);
            let r1 = self.outline(hn, a1, 1.0);
            let inside = put(a0 + 0.5 * step, 0.0, 0.5 * (l0[0][1] + l0[3][1]));
            for s in 0..2 {
                let (sg, p, q) = if s == 0 { (-1.0, &l0, &l1) } else { (1.0, &r0, &r1) };
                for k in 0..(RINGS - 1) {
                    let tone = shade[k] + 0.06 * (jit(seed, (s * 8 + k) as u32) as f32);
                    quad_pts(b, put(a0, sg * p[k][0], p[k][1]), put(a1, sg * q[k][0], q[k][1]), put(a1, sg * q[k + 1][0], q[k + 1][1]), put(a0, sg * p[k + 1][0], p[k + 1][1]), inside, col.scaled(tone));
                }
            }
            let e = RINGS - 1;
            quad_pts(b, put(a0, -l0[e][0], l0[e][1]), put(a1, -l1[e][0], l1[e][1]), put(a1, r1[e][0], r1[e][1]), put(a0, r0[e][0], r0[e][1]), inside, col.scaled((1.04 + 0.06 * jit(seed, 20)) as f32));
            l0 = l1;
            r0 = r1;
        }
        b.mat = MAT_PLAIN;
    }

    // The clusters of leaves on it.
    fn leaves(&self, pal: &Pal, hn: &[f32; 121], out: &mut Vec<Plant>) {
        let n = ((2.0 * self.half / 11.0).round() as i32).max(1);
        let step = 2.0 * self.half / (n as f64);
        let reach = (self.half - 4.5).max(0.0); // none hangs in the air past an end
        let (gx, gy) = ((self.ox + self.x).round() as i32, (self.oy + self.y).round() as i32);
        // the cross-sections of the body, both sides; between them it is flat, and the leaves lie on that
        let parts = self.parts();
        let mut cuts: Vec<([[[f64; 2]; RINGS]; 2], Color)> = Vec::with_capacity(parts + 1);
        for i in 0..(parts + 1) {
            let a = 2.0 * self.half * (i as f64) / (parts as f64) - self.half;
            cuts.push(([self.outline(hn, a, -1.0), self.outline(hn, a, 1.0)], self.colour(pal, a)));
        }
        let part_of = |a: f64| -> (usize, f64) {
            let t = ((a / self.half + 1.0) * 0.5).max(0.0).min(1.0) * (parts as f64);
            let i = (t as usize).min(parts - 1);
            (i, t - (i as f64))
        };
        let outline = |a: f64, s: usize| -> [[f64; 2]; RINGS] {
            let (i, t) = part_of(a);
            let mut o = cuts[i].0[s];
            for k in 0..RINGS {
                for m in 0..2 {
                    o[k][m] += (cuts[i + 1].0[s][k][m] - o[k][m]) * t;
                }
            }
            o
        };
        let mut add = |kind: usize, a: f64, c: f64, h: f64, turn: u8, q: i32, bright: f64| {
            let (x, y) = self.spot(a, c);
            let salt = 401;
            let col = cuts[part_of(a).0].1.scaled((bright * (0.88 + 0.24 * roll(gx.wrapping_add(q), gy, salt))) as f32);
            let size = LEAF * (0.9 + 0.35 * roll(gx.wrapping_add(q), gy, salt + 1));
            out.push(Plant { kind: kind as u8, turn: turn, rank: (roll(gx.wrapping_add(q), gy, salt + 2) * 255.0) as u8, size: size as u8, x: x, y: y, h: h.max(0.0), col: col });
        };
        let mut q = 0;
        for s in 0..2 {
            let sg = if s == 0 { -1.0 } else { 1.0 };
            let turn = turn_of(atan2((self.ux * sg) as f32, (-self.uy * sg) as f32) as f64);
            for r in 0..ROWS.len() {
                for i in 0..n {
                    q += 1;
                    let a = -self.half + ((i as f64) + 0.5 * ((r % 2) as f64) + 0.5 * roll(gx.wrapping_add(q), gy, 404)) * step;
                    let a = a.max(-reach).min(reach);
                    let o = outline(a, s);
                    let foot = o[0][1] + 3.0;
                    let h = foot + (o[RINGS - 1][1] - foot) * (ROWS[r] + 0.08 * (roll(gx.wrapping_add(q), gy, 405) - 0.5));
                    // on the outline at the middle of the cluster, which hangs down from its place
                    let c = across(&o, h - 0.5 * LEAF);
                    let sway = (24.0 * (roll(gx.wrapping_add(q), gy, 406) - 0.5)) as i32;
                    add(HEDGE_SIDE, a, sg * c, h, turn.wrapping_add(sway as u8), q, 0.80 + 0.22 * ROWS[r]);
                }
            }
        }
        let along = turn_of(atan2(self.uy as f32, self.ux as f32) as f64);
        for i in 0..n {
            q += 1;
            let a = (-self.half + ((i as f64) + roll(gx.wrapping_add(q), gy, 404)) * step).max(-reach).min(reach);
            let c = 4.0 * (roll(gx.wrapping_add(q), gy, 405) - 0.5);
            let h = outline(a, 1)[RINGS - 1][1];
            add(HEDGE_TOP, a, c, h, if roll(gx.wrapping_add(q), gy, 406) < 0.5 { along } else { along.wrapping_add(128) }, q, 1.08);
        }
        // and on both its ends: where another run joins, they are inside that one
        for e in 0..2 {
            let sg = if e == 0 { -1.0 } else { 1.0 };
            let turn = turn_of(atan2((self.uy * sg) as f32, (self.ux * sg) as f32) as f64);
            let o = outline(sg * self.half, 1);
            let foot = o[0][1] + 3.0;
            for r in 0..ROWS.len() {
                for i in 0..2 {
                    q += 1;
                    add(HEDGE_SIDE, sg * self.half, (i as f64) * 4.0 - 2.0, foot + (o[RINGS - 1][1] - foot) * ROWS[r], turn, q, 0.80 + 0.22 * ROWS[r]);
                }
            }
        }
    }
}

fn hash_of(x: f64, y: f64) -> u32 {
    (hash2(x.round() as i32, y.round() as i32, 399) * 4.0e9) as u32
}

// How far from the middle line a side is at height h.
fn across(o: &[[f64; 2]; RINGS], h: f64) -> f64 {
    for k in 0..(RINGS - 1) {
        if h < o[k + 1][1] {
            let t = ((h - o[k][1]) / (o[k + 1][1] - o[k][1])).max(0.0);
            return o[k][0] + (o[k + 1][0] - o[k][0]) * t;
        }
    }
    o[RINGS - 1][0]
}

// The leaves on the hedges of a chunk built with everything, added to `out`. The hedges are read from what stops people there: one that
// was knocked down or cut has none.
pub fn leaves(pal: &Pal, ch: &Chunk, out: &mut Vec<Plant>) {
    if !ch.detail || ch.gcol.len() != NODES * NODES {
        return;
    }
    let ox = (ch.cx as f64) * 1000.0;
    let oy = (ch.cy as f64) * 1000.0;
    for o in ch.obs.iter() {
        if is_hedge(o) {
            Run { x: o.x - ox, y: o.y - oy, ox: ox, oy: oy, ux: o.ux, uy: o.uy, half: o.hu }.leaves(pal, &ch.hn, out);
        }
    }
}
