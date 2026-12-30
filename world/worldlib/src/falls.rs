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
const SHEET_COL: f64 = 14.0; // finer horizontal subdivision for undulating multi-jet waterfall sheets
const SHOULDER: f64 = 42.0; // compact shoulder that tapers smoothly into the banks
const BACK: f64 = 175.0; // how far up the river its top reaches
const SKIN: f64 = 5.0; // of water on the lip
const FOOT: f64 = 115.0; // the rock goes down so far below the lower water: under the pool's bed
const ROWS: usize = 12; // of the falling sheet (lip curl, ballistic plunge, impact collar, submerged toe)
const OVER: f64 = 60.0; // so far below the upper level the ledge stops nobody: who comes down the river goes over

// A fall, in the chunk's own x and y.
pub struct Brink {
    pub x: f64,
    pub y: f64,
    pub dx: f64, // downstream
    pub dy: f64,
    pub half: f64,
    pub from: f64, // the level above it
    pub to: f64,   // and below
    pub key: u32,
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
        let out = 4.0 + 18.0 * self.chance(i, 0x51);
        if side.abs() < self.half {
            let chute = if (i & 1) == 0 { 0.0 } else { 3.5 };
            (out + chute * 0.4, self.from - SKIN - (9.0 + chute) * self.chance(i, 0x52))
        } else {
            // Stay near water level so rock shoulders tuck into the bank instead of jutting above the grass.
            let t = ((side.abs() - self.half) / SHOULDER).min(1.0);
            (out - 4.0 * t, self.from - SKIN + 3.0 * (1.0 - t) - 10.0 * t)
        }
    }

    // Linearly interpolated lip outset at lateral offset `side`, so finer sheet columns stay flush with the rock lip.
    fn lip_out(&self, side: f64) -> f64 {
        let f = side / COLUMN;
        let i = f.floor() as i32;
        let t = f - (i as f64);
        let a = self.lip(i).0;
        let b = self.lip(i + 1).0;
        a + (b - a) * t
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
            // down the face: the lip, a recessed undercut wet rock alcove behind the sheet, the foot; and back over the top
            let mut line = [[Vec3::ZERO; 5]; 2];
            for e in 0..2 {
                let (s, (out, mut z), c) = ends[e];
                // Outside the water channel, hug the actual terrain so rock never forms dam-like wing walls.
                if s.abs() > f.half {
                    let q0 = f.at(out, s);
                    let g = surf(hn, q0.0.max(0.0).min(999.9), q0.1.max(0.0).min(999.9));
                    let blend = ((s.abs() - f.half) / SHOULDER).min(1.0);
                    z = z.min(g + 2.0 * (1.0 - blend) - 6.0 * blend);
                }
                let h = (z - f.to).max(4.0);
                let p = |a: f64, z: f64| {
                    let q = f.at(a, s);
                    pt(q.0, z, q.1)
                };
                let mut z_back = f.back((s0 + s1) * 0.5);
                if s.abs() > f.half {
                    let qb = f.at(-BACK, s);
                    let gb = surf(hn, qb.0.max(0.0).min(999.9), qb.1.max(0.0).min(999.9));
                    z_back = z_back.min(gb - 2.0);
                }
                line[e][0] = p(-BACK, z_back);
                line[e][1] = p(out, z);
                line[e][2] = p(out - 12.0 + 6.0 * f.chance(c, 0x53), f.to + h * (0.58 + 0.16 * f.chance(c, 0x54)));
                line[e][3] = p(out - 6.0 + 8.0 * f.chance(c, 0x55), f.to + h * (0.22 + 0.16 * f.chance(c, 0x56)));
                line[e][4] = p(out + 10.0 + 10.0 * f.chance(c, 0x57), foot);
            }
            let wet_wall = ((s0 + s1) * 0.5).abs() < f.half + 24.0;
            for r in 0..4 {
                let base = if r == 0 {
                    if wet_wall { 0.68 } else { 0.86 }
                } else if r == 1 && wet_wall {
                    0.40
                } else if wet_wall {
                    0.46
                } else {
                    0.86
                };
                let k = base + (if wet_wall { 0.12 } else { 0.20 }) * f.chance(i * 8 + r as i32, 0x58);
                quad_pts(b, line[0][r], line[1][r], line[1][r + 1], line[0][r + 1], core, shade(pal.rock, k));
            }
        }
        // the ends of the ledge, tucked cleanly under the banks
        for e in 0..2 {
            let i = if e == 0 { -n } else { n };
            let s = (i as f64) * COLUMN;
            if !inside(f.at(0.0, s)) {
                continue;
            }
            let (out, z) = f.lip(i);
            let q = [f.at(-BACK, s), f.at(out, s), f.at(out + 16.0, s), f.at(-BACK, s)];
            let g0 = surf(hn, q[0].0.max(0.0).min(999.9), q[0].1.max(0.0).min(999.9)) - 6.0;
            let g1 = surf(hn, q[1].0.max(0.0).min(999.9), q[1].1.max(0.0).min(999.9)) - 6.0;
            let c = f.at(0.0, 0.0);
            quad_pts(b, pt(q[0].0, (f.from - 4.0).min(g0), q[0].1), pt(q[1].0, z.min(g1), q[1].1), pt(q[2].0, f.to - FOOT, q[2].1), pt(q[3].0, f.to - FOOT, q[3].1), pt(c.0, f.to, c.1), shade(pal.rock, 0.72));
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

// The falling sheets: undulating multi-jet ballistic arcs with a lip roll-over curl, outer spray veil on taller falls, and boiling plunge-pool apron.
// `put` makes a corner of the water at (x, y), at a height, so white (0 to 1), and gives its number.
pub fn add_sheets<F: FnMut(&mut Batch, f64, f64, f64, f64) -> u32>(sea: &mut Batch, falls: &Vec<Brink>, colour: Color, mut put: F) {
    const VEIL_ROWS: usize = 6;
    for f in falls {
        let n = (f.half / SHEET_COL).ceil() as i32;
        let phase = (f.key % 97) as f64;
        let high = (f.from - f.to).max(0.0);
        for i in -n..n {
            let mid = f.at(0.0, ((i as f64) + 0.5) * SHEET_COL);
            if !inside(mid) {
                continue;
            }
            let mut rows = [[0u32; ROWS]; 2];
            for e in 0..2 {
                let c = i + e as i32;
                let s = ((c as f64) * SHEET_COL).max(-f.half).min(f.half);
                let frac = (s.abs() / f.half.max(1.0)).min(1.0);
                let edge = (1.0 - frac * frac * frac * frac).max(0.0);
                let wave = 0.5 + 0.5 * ((c as f64) * 1.15 + phase).sin();
                let jet = 0.52 + 0.48 * wave * (0.55 + 0.9 * f.chance(c, 0x59));
                let out = f.lip_out(s) + 4.0;
                let throw = (22.0 + 0.28 * high) * (0.65 + 0.50 * jet) * (0.55 + 0.45 * edge);
                for r in 0..ROWS {
                    let (a, z, white) = if r == 0 {
                        (-6.0, f.from, 0.12 + 0.16 * edge)
                    } else if r == 1 {
                        (out * 0.55, f.from - 0.8, 0.38 + 0.20 * jet * edge)
                    } else if r == ROWS - 2 {
                        (out + throw + 4.5 * (0.6 + 0.4 * jet), f.to + 1.0, 0.98 * (0.65 + 0.35 * edge))
                    } else if r == ROWS - 1 {
                        // Dive straight beneath the pool surface so no angular apron flap crosses the horizontal water.
                        (out + throw + 7.5 * (0.6 + 0.4 * jet), f.to - 4.0, 0.88 * edge)
                    } else {
                        let t = ((r - 2) as f64) / ((ROWS - 4) as f64);
                        let arch = t.powf(0.84);
                        let drop = 0.12 * t + 0.88 * t * t;
                        let w = (0.40 + 0.58 * t) * (0.80 + 0.20 * jet) * (0.55 + 0.45 * edge);
                        (out + throw * arch, f.from - 1.5 - (high + 0.5) * drop, w)
                    };
                    let q = f.at(a, s);
                    rows[e][r] = put(sea, q.0, q.1, z, white);
                }
            }
            let back = f.at(-200.0, ((i as f64) + 0.5) * SHEET_COL);
            let back = pt(back.0, f.to - 100.0, back.1);
            for r in 0..(ROWS - 1) {
                crate::shapes::quad_out(sea, rows[0][r], rows[1][r], rows[1][r + 1], rows[0][r + 1], back, colour);
            }
            // Secondary outer spray veil on taller falls for layered 3D curtain volume.
            if high > 85.0 {
                let mut veil = [[0u32; VEIL_ROWS]; 2];
                for e in 0..2 {
                    let c = i + e as i32;
                    let s = ((c as f64) * SHEET_COL).max(-f.half * 0.94).min(f.half * 0.94);
                    let frac = (s.abs() / f.half.max(1.0)).min(1.0);
                    let edge = (1.0 - frac * frac).max(0.0);
                    let wave = 0.5 + 0.5 * ((c as f64) * 1.15 + phase).sin();
                    let jet = 0.52 + 0.48 * wave * (0.55 + 0.9 * f.chance(c, 0x59));
                    let out = f.lip_out(s) + 4.0;
                    let throw = (22.0 + 0.28 * high) * (0.65 + 0.50 * jet) * (0.55 + 0.45 * edge);
                    for r in 0..VEIL_ROWS {
                        let t = (r as f64) / ((VEIL_ROWS - 1) as f64);
                        let lift = 7.0 + 11.0 * t;
                        let arch = t.powf(0.80);
                        let drop = 0.08 + 0.92 * t * t;
                        let a = out + throw * arch + lift * (0.6 + 0.4 * jet);
                        let z = (f.from - 3.0 - (high + 2.0) * drop).max(f.to - 2.0);
                        let w = (0.55 + 0.40 * t) * (0.65 + 0.35 * edge);
                        let q = f.at(a, s);
                        veil[e][r] = put(sea, q.0, q.1, z, w);
                    }
                }
                for r in 0..(VEIL_ROWS - 1) {
                    crate::shapes::quad_out(sea, veil[0][r], veil[1][r], veil[1][r + 1], veil[0][r + 1], back, colour);
                }
            }
        }
    }
}

// The rocks tucked beside the cliff cheeks, upper lip corners, and plunge-pool exit of a fall: (x, y, radius, a number of its own).
pub fn bank_rocks(falls: &Vec<Brink>) -> Vec<(f64, f64, f64, i32)> {
    let mut out = Vec::new();
    for f in falls {
        for i in 0..10 {
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let high = ((f.from - f.to) / 130.0).min(1.0);
            let (a, s, r) = if i < 2 {
                // Anchor one embedded boulder on each upper lip corner to mask the coarse river quad edge.
                (-10.0 + 10.0 * f.chance(i, 0x61), side * (f.half + 8.0 + 8.0 * f.chance(i, 0x62)), (26.0 + 10.0 * f.chance(i, 0x63)) * (0.85 + 0.20 * high))
            } else if i < 6 {
                let row = ((i - 2) / 2) as f64;
                let r = (20.0 + 18.0 * f.chance(i, 0x63)) * (0.80 + 0.25 * high);
                (8.0 + 24.0 * row + 12.0 * f.chance(i, 0x61), side * (f.half + 0.25 * r + 6.0 * f.chance(i, 0x62)), r)
            } else {
                // Flanking mossy gorge boulders framing the plunge pool exit without blocking swimmers.
                let row = ((i - 6) / 2) as f64;
                let r = (22.0 + 20.0 * f.chance(i, 0x64)) * (0.80 + 0.25 * high);
                (40.0 + 46.0 * row + 30.0 * f.chance(i, 0x65), side * (f.half + 0.35 * r + 14.0 + 16.0 * f.chance(i, 0x66)), r)
            };
            let q = f.at(a, s);
            if inside(q) {
                out.push((q.0, q.1, r, i + ((f.key & 0xffff) as i32)));
            }
        }
    }
    out
}

const POOL: f64 = 240.0; // how far down the river the pool under a fall is (islerivers.rs, PLUNGE_LONG)

// May a boulder stand at a place in the chunk: not on a ledge, nor in the pool below it (in a narrow brook one would fill it, and hold a swimmer
// whom the current presses against it)?
pub fn clear(falls: &Vec<Brink>, x: f64, y: f64) -> bool {
    for f in falls {
        let (a, s) = f.along(x, y);
        if a > -BACK - 40.0 && a < POOL && s.abs() < f.half + SHOULDER + 40.0 {
            return false;
        }
    }
    true
}
