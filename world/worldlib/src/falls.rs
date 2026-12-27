// falls - where a river of the rolling land comes down (worldgen::islerivers with Seed::flow; docs/design/flow.md): the ledge of rock a fall goes over
// and the water that falls from it, and the boulders in the white water below and in the rapids.
//
// The ground's nodes stand 100 apart, so the river's bed can only step down over a cell. It does so above the lip (UNDERCUT), and the ledge covers that: a
// wall of rock across the river with a top that runs back to the bed. One stands on it as on a road (Chunk::lift). The water's
// quads are cut along the lip (`split`), the upper level on one side and the lower on the other, and the sheet hangs between them.
// Everything is cut into columns, each made by the chunk its middle lies in, so that neighbours fit.

use fang::batch::Batch;
use crate::mats::MAT_ROCK;
use fang::color::Color;
use fang::math::Vec3;
use worldgen::hash::mix;
use worldgen::terrain::Ctx;

use crate::chunk::{surf, LIFT_N};
use crate::gfx::Pal;
use crate::obstacle::{Obstacle, KIND_FENCE};
use crate::shapes::{pt, quad_pts};

const COLUMN: f64 = 36.0;
const SHOULDER: f64 = 70.0; // the ledge goes on into the banks
const BACK: f64 = 175.0; // how far up the river its top reaches
const SKIN: f64 = 5.0; // of water on the lip
const FOOT: f64 = 115.0; // the rock goes down so far below the lower water: under the pool's bed
const ROWS: usize = 7; // of the falling sheet
const OVER: f64 = 60.0; // so far below the upper level the ledge stops nobody: who comes down the river goes over

// A fall, in the chunk's own x and y.
pub struct Brink {
    pub x: f64,
    pub y: f64,
    dx: f64, // downstream
    dy: f64,
    pub half: f64,
    pub from: f64, // the level above it
    pub to: f64,   // and below
    key: u32,
}

impl Brink {
    // How far (x, y) is past the lip, and how far to the side of the river's middle.
    pub fn along(&self, x: f64, y: f64) -> (f64, f64) {
        let (ex, ey) = (x - self.x, y - self.y);
        (ex * self.dx + ey * self.dy, ey * self.dx - ex * self.dy)
    }

    fn at(&self, along: f64, side: f64) -> (f64, f64) {
        (self.x + self.dx * along - self.dy * side, self.y + self.dy * along + self.dx * side)
    }

    fn chance(&self, i: i32, salt: u32) -> f64 {
        (mix(self.key ^ salt, i as u32) as f64) / 4294967296.0
    }

    fn columns(&self) -> i32 {
        ((self.half + SHOULDER) / COLUMN).ceil() as i32
    }

    // The lip at the edge of column i: how far it juts out, and its height.
    fn lip(&self, i: i32) -> (f64, f64) {
        let side = (i as f64) * COLUMN;
        let out = 4.0 + 20.0 * self.chance(i, 0x51);
        if side.abs() < self.half {
            (out, self.from - SKIN - 7.0 * self.chance(i, 0x52))
        } else {
            (out + 6.0, self.from + 8.0 + 26.0 * self.chance(i, 0x52))
        }
    }

    // The height of the ledge's top at a place, if it is there.
    pub fn top(&self, x: f64, y: f64) -> Option<f64> {
        let (a, s) = self.along(x, y);
        if a > 12.0 || a < -BACK || s.abs() > (self.columns() as f64) * COLUMN {
            return None;
        }
        let f = s / COLUMN;
        let i = f.floor() as i32;
        let (l, r) = (self.lip(i).1, self.lip(i + 1).1);
        let front = l + (r - l) * (f - (i as f64));
        Some(front + (self.back(s) - front) * (-a / BACK).max(0.0))
    }

    // Where the top meets the bed, or the bank, behind.
    fn back(&self, side: f64) -> f64 {
        if side.abs() < self.half { self.from - 47.0 } else { self.from - 4.0 }
    }

    // The height of the water at a corner of a square's part (`split`): s is 0 above the lip and 1 below, h the ground there.
    pub fn corner(&self, s: usize, x: f64, y: f64, h: f64, wn: &[f32; 121]) -> f64 {
        let level = if s == 0 { self.from } else { self.to };
        if x == x.round() && y == y.round() && (x as i64) % 100 == 0 && (y as i64) % 100 == 0 {
            wn[(y as usize / 100) * 11 + x as usize / 100] as f64 // (a node: the height its other squares have)
        } else if self.along(x, y).1.abs() < self.half {
            level
        } else {
            level.min(h - 1.0)
        }
    }

    // Does the lip cut a square of the ground (its lower corner; 100 wide)?
    pub fn cuts(&self, x: f64, y: f64) -> bool {
        let (a, s) = self.along(x + 50.0, y + 50.0);
        a.abs() < 71.0 && s.abs() < self.half + SHOULDER + 30.0
    }
}

// The water's level at a place in the chunk that a fall cuts: the river's above the lip or below it, not a slope between the two.
pub fn level(falls: &Vec<Brink>, x: f64, y: f64) -> Option<f64> {
    for f in falls {
        if f.cuts((x / 100.0).floor() * 100.0, (y / 100.0).floor() * 100.0) {
            let (a, s) = f.along(x, y);
            if s.abs() < f.half + SHOULDER {
                return Some(if a < 0.0 { f.from } else { f.to });
            }
        }
    }
    None
}

// The falls that can reach into the chunk whose corner is (ox, oy).
pub fn near(ctx: &Ctx, ox: f64, oy: f64) -> Vec<Brink> {
    let mut out: Vec<Brink> = Vec::new();
    if !ctx.seed.flow {
        return out;
    }
    for k in 0..ctx.fresh.segs.len() {
        let g = &ctx.fresh.segs[k];
        if g.lip <= 0.0 {
            continue;
        }
        let (p, d) = g.brink();
        let half = g.brink_half();
        let (x, y) = (p[0] - ox, p[1] - oy);
        let reach = half + SHOULDER + 800.0; // (its white water too)
        if x < -reach || y < -reach || x > 1000.0 + reach || y > 1000.0 + reach {
            continue;
        }
        out.push(Brink { x: x, y: y, dx: d[0], dy: d[1], half: half, from: g.lc, to: g.ld, key: mix((g.a[0] as i64) as u32, (g.a[1] as i64) as u32) });
    }
    out
}

fn shade(c: Color, k: f64) -> Color {
    let f = |v: u8| ((v as f64) * k).max(0.0).min(255.0) as u8;
    Color::rgb(f(c.r), f(c.g), f(c.b))
}

fn inside(p: (f64, f64)) -> bool {
    p.0 >= 0.0 && p.1 >= 0.0 && p.0 < 1000.0 && p.1 < 1000.0
}

// The ledges, and what stands on them stands on.
pub fn add_ledges(b: &mut Batch, falls: &Vec<Brink>, pal: &Pal, hn: &[f32; 121], lift: &mut Vec<u8>, obs: &mut Vec<Obstacle>, ox: f64, oy: f64) {
    let was = b.mat;
    b.mat = MAT_ROCK;
    for f in falls {
        let n = f.columns();
        for i in -n..n {
            let (s0, s1) = ((i as f64) * COLUMN, ((i + 1) as f64) * COLUMN);
            let mid = f.at(0.0, (s0 + s1) * 0.5);
            if !inside(mid) {
                continue;
            }
            // nobody gets up the face; who steps off the edge comes down past the wall's middle, and it moves them on
            let mut o = Obstacle::new(KIND_FENCE);
            let q = f.at(-4.0, (s0 + s1) * 0.5);
            o.x = q.0 + ox;
            o.y = q.1 + oy;
            o.ux = -f.dy;
            o.uy = f.dx;
            o.hu = COLUMN * 0.5 + 0.5;
            o.hv = 20.0;
            o.z0 = f.to - FOOT;
            o.top = f.from - OVER;
            obs.push(o);
            let ends = [(s0, f.lip(i), i), (s1, f.lip(i + 1), i + 1)];
            let foot = f.to - FOOT;
            let core = f.at(-60.0, (s0 + s1) * 0.5);
            let core = pt(core.0, foot, core.1);
            // down the face: the lip, two steps in the rock, the foot; and back over the top
            let mut line = [[Vec3::ZERO; 5]; 2];
            for e in 0..2 {
                let (s, (out, z), c) = ends[e];
                let h = z - f.to;
                let p = |a: f64, z: f64| {
                    let q = f.at(a, s);
                    pt(q.0, z, q.1)
                };
                line[e][0] = p(-BACK, f.back((s0 + s1) * 0.5));
                line[e][1] = p(out, z);
                line[e][2] = p(out - 3.0 + 8.0 * f.chance(c, 0x53), f.to + h * (0.55 + 0.2 * f.chance(c, 0x54)));
                line[e][3] = p(out + 6.0 + 14.0 * f.chance(c, 0x55), f.to + h * (0.2 + 0.2 * f.chance(c, 0x56)));
                line[e][4] = p(out + 16.0 + 14.0 * f.chance(c, 0x57), foot);
            }
            for r in 0..4 {
                let k = (if r == 0 { 0.86 } else { 1.0 }) + 0.22 * f.chance(i * 8 + r as i32, 0x58);
                quad_pts(b, line[0][r], line[1][r], line[1][r + 1], line[0][r + 1], core, shade(pal.rock, k));
            }
        }
        // the ends of the ledge, in the banks
        for e in 0..2 {
            let i = if e == 0 { -n } else { n };
            let s = (i as f64) * COLUMN;
            if !inside(f.at(0.0, s)) {
                continue;
            }
            let (out, z) = f.lip(i);
            let q = [f.at(-BACK, s), f.at(out, s), f.at(out + 20.0, s), f.at(-BACK, s)];
            let c = f.at(0.0, 0.0);
            quad_pts(b, pt(q[0].0, f.from - 4.0, q[0].1), pt(q[1].0, z, q[1].1), pt(q[2].0, f.to - FOOT, q[2].1), pt(q[3].0, f.to - FOOT, q[3].1), pt(c.0, f.to, c.1), shade(pal.rock, 1.0));
        }
        if lift.len() == LIFT_N * LIFT_N {
            let cell = 1000.0 / (LIFT_N as f64);
            let r = ((f.columns() as f64) * COLUMN).max(BACK) + BACK;
            let lo = |v: f64| (((v - r) / cell).floor().max(0.0).min(LIFT_N as f64)) as usize;
            let hi = |v: f64| (((v + r) / cell).ceil().max(0.0).min(LIFT_N as f64)) as usize;
            for j in lo(f.y)..hi(f.y) {
                for i in lo(f.x)..hi(f.x) {
                    let (x, y) = (((i as f64) + 0.5) * cell, ((j as f64) + 0.5) * cell);
                    if let Some(z) = f.top(x, y) {
                        let up = (z - surf(hn, x, y)).max(0.0).min(255.0) as u8;
                        let k = j * LIFT_N + i;
                        lift[k] = lift[k].max(up);
                    }
                }
            }
        }
    }
    b.mat = was;
}

// The height of the ledge at a place in the chunk, if there is one.
pub fn top(falls: &Vec<Brink>, x: f64, y: f64) -> Option<f64> {
    let mut z: Option<f64> = None;
    for f in falls {
        if let Some(t) = f.top(x, y) {
            z = Some(match z {
                Some(o) => t.max(o),
                None => t,
            });
        }
    }
    z
}

// The ground with the ledges on it, for the depth of the water over it.
pub fn bed(falls: &Vec<Brink>, x: f64, y: f64, h: f64) -> f64 {
    match top(falls, x, y) {
        Some(t) => t.max(h),
        None => h,
    }
}

// A square of the water's grid (its lower corner) cut along the lip: the part above it and the part below, corners in cyclic order.
pub fn split(f: &Brink, x: f64, y: f64) -> [Vec<(f64, f64)>; 2] {
    let c = [(x, y), (x + 100.0, y), (x + 100.0, y + 100.0), (x, y + 100.0)];
    let mut out = [Vec::new(), Vec::new()];
    for k in 0..4 {
        let (p, q) = (c[k], c[(k + 1) & 3]);
        let (a, b) = (f.along(p.0, p.1).0, f.along(q.0, q.1).0);
        out[if a < 0.0 { 0 } else { 1 }].push(p);
        if (a < 0.0) != (b < 0.0) {
            let t = a / (a - b);
            let m = (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
            out[0].push(m);
            out[1].push(m);
        }
    }
    out
}

// The falling sheets: `put` makes a corner of the water at (x, y), at a height, so white (0 to 1), and gives its number.
pub fn add_sheets<F: FnMut(&mut Batch, f64, f64, f64, f64) -> u32>(sea: &mut Batch, falls: &Vec<Brink>, colour: Color, mut put: F) {
    for f in falls {
        let n = (f.half / COLUMN).ceil() as i32;
        for i in -n..n {
            let mid = f.at(0.0, ((i as f64) + 0.5) * COLUMN);
            if !inside(mid) {
                continue;
            }
            let high = f.from - f.to;
            let mut rows = [[0u32; ROWS]; 2];
            for e in 0..2 {
                let c = i + e as i32;
                let s = ((c as f64) * COLUMN).max(-f.half).min(f.half);
                let out = f.lip(c).0 + 3.0;
                let throw = 12.0 + 0.16 * high * (0.7 + 0.6 * f.chance(c, 0x59));
                for r in 0..ROWS {
                    let (a, z) = if r == 0 {
                        (0.0, f.from)
                    } else {
                        let t = ((r - 1) as f64) / ((ROWS - 2) as f64);
                        (out + throw * t, f.from - 1.0 - (high + 9.0) * t * t)
                    };
                    let q = f.at(a, s);
                    let white = if r == 0 { 0.12 } else { 0.35 + 0.65 * ((r - 1) as f64) / ((ROWS - 2) as f64) };
                    rows[e][r] = put(sea, q.0, q.1, z, white);
                }
            }
            let back = f.at(-200.0, ((i as f64) + 0.5) * COLUMN);
            let back = pt(back.0, f.to - 100.0, back.1);
            for r in 0..(ROWS - 1) {
                crate::shapes::quad_out(sea, rows[0][r], rows[1][r], rows[1][r + 1], rows[0][r + 1], back, colour);
            }
        }
    }
}

// The rocks that lie in the banks on both sides of a fall, where the ground's coarse step would show: (x, y, radius, a number of its own) in the
// chunk's own x and y, those in the chunk only.
pub fn bank_rocks(falls: &Vec<Brink>) -> Vec<(f64, f64, f64, i32)> {
    let mut out = Vec::new();
    for f in falls {
        for i in 0..8 {
            // (four a side, beside the ledge: farther down they would wall in the pool)
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let a = -45.0 + 34.0 * ((i / 2) as f64) + 26.0 * f.chance(i, 0x61);
            let high = ((f.from - f.to) / 130.0).min(1.0);
            let r = (30.0 + 42.0 * f.chance(i, 0x63)) * (0.75 + 0.35 * high);
            let s = side * (f.half + 0.7 * r + 45.0 * f.chance(i, 0x62));
            let q = f.at(a, s);
            if inside(q) {
                out.push((q.0, q.1, r, i + ((f.key & 0xffff) as i32)));
            }
        }
    }
    out
}

// May a boulder stand at a place in the chunk: not on a ledge nor right in front of it?
pub fn clear(falls: &Vec<Brink>, x: f64, y: f64) -> bool {
    for f in falls {
        let (a, s) = f.along(x, y);
        if a > -BACK - 40.0 && a < 95.0 && s.abs() < f.half + SHOULDER + 40.0 {
            return false;
        }
    }
    true
}
