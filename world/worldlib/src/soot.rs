// soot - what a fire leaves on a house that still stands. The parts of it that have burnt (doors.rs, Burnt) are black inside, walls, floors,
// ceilings and furniture, fading towards the parts that have not; outside black plumes stand over the holes and burst windows and their walls are
// grimy, the roof over them black. A small face is darkened as a whole. A large one is cut into pieces, coarse ones but over a hole, and their
// corners get colours of their own (Batch::corner_colors), so that the soot fades without an edge and a house's chunk stays about as large as it
// was. Without a burnt part nothing is touched: not one triangle, not one colour. Ours, not ZombieGame's.

use fang::batch::{Batch, GRAIN_NONE};
use crate::mats::{MAT_CONCRETE, MAT_INDOOR, MAT_LIT, MAT_PLASTER, MAT_ROOM_CEILING, MAT_ROOM_FLOOR, MAT_ROOM_WALL, MAT_WOOD};
use fang::color::Color;
use fang::math::Vec3;
use survival::blaze;
use worldgen::hash::{hash2, mixed};

use crate::breakwall::halves;
use crate::doors::Doors;
use crate::housewalk::{Cut, GROUND_UP};
use crate::town::{Frame, HouseSpec};

const SMALL: f32 = 40.0;   // game units: a face no larger is darkened as a whole
const COARSE: f32 = 65.0;  // the pieces of a larger one, half a part of the house
const FINE: f32 = 26.0;    // and where a plume stands on it
const THIN: f32 = 16.0;    // one that is no wider (a rafter, a skirting board) is not cut at all
const PLUME: f64 = 130.0;  // so far up the wall one goes over its hole,
const BESIDE: f64 = 34.0;  // and so far past the hole's sides

// The colour of soot.
const BLACK: Color = Color { r: 21, g: 18, b: 16 };
const PLASTER: Color = Color { r: 160, g: 154, b: 134 };

// Which way a face looks.
#[derive(Clone, Copy, PartialEq)]
enum Face {
    Within,
    Roof,
    Wall(usize), // the outer walls as Cut::side has them: the back, the front, the low end, the high end
}

struct Sooty {
    a0: f64,
    f0: f64,
    a1: f64,
    f1: f64,
    w: f64, // of one part
    d: f64,
    along: usize,
    deep: usize,
    storeys: usize,
    floors: Vec<f64>,  // the height of each storey's floor, and of the one that would be over the top
    top: f64,          // of the walls
    burnt: Vec<bool>,  // by storey, row and column
    storey: Vec<bool>, // has anything on it burnt?
    holes: [Vec<Cut>; 4], // of the outer walls of its burnt parts, by their side
}

// A number from 0 to 1 that varies smoothly over the plane, about one rise and fall a unit.
fn noise(u: f64, v: f64, salt: i32) -> f64 {
    let (i, j) = (u.floor(), v.floor());
    let (x, y) = (u - i, v - j);
    let (x, y) = (x * x * (3.0 - 2.0 * x), y * y * (3.0 - 2.0 * y));
    let low = mixed(i, j, salt) * (1.0 - x) + mixed(i + 1.0, j, salt) * x;
    let high = mixed(i, j + 1.0, salt) * (1.0 - x) + mixed(i + 1.0, j + 1.0, salt) * x;
    low * (1.0 - y) + high * y
}

fn smooth(from: f64, to: f64, v: f64) -> f64 {
    let s = ((v - from) / (to - from)).max(0.0).min(1.0);
    s * s * (3.0 - 2.0 * s)
}

// How far v is outside from..to.
fn outside(v: f64, from: f64, to: f64) -> f64 {
    (from - v).max(v - to).max(0.0)
}

impl Sooty {
    fn new(s: &HouseSpec, doors: &Doors) -> Option<Sooty> {
        if doors.burnt.iter().all(|b| b.lot_x != s.lcx || b.lot_y != s.lcy) {
            return None;
        }
        // (the parts as survive_blaze.rs has them)
        let along = (s.w / blaze::ROOM).round().max(1.0).min(200.0);
        let deep = (s.d / blaze::ROOM).round().max(1.0).min(200.0);
        let storeys = s.storeys.max(1) as usize;
        let mut floors: Vec<f64> = Vec::new();
        for k in 0..storeys + 1 {
            floors.push(s.level(k as i32) + GROUND_UP);
        }
        let (a0, f0) = (s.shift - s.w * 0.5, s.front_b - s.d);
        let parts = storeys * (deep as usize) * (along as usize);
        let mut out = Sooty { a0: a0, f0: f0, a1: a0 + s.w, f1: s.front_b, w: s.w / along, d: s.d / deep, along: along as usize, deep: deep as usize, storeys: storeys, floors: floors, top: s.top(), burnt: vec![false; parts], storey: vec![false; storeys], holes: [Vec::new(), Vec::new(), Vec::new(), Vec::new()] };
        for b in doors.burnt.iter() {
            let (k, i, j) = (b.floor as usize, b.i as usize, b.j as usize);
            if b.lot_x == s.lcx && b.lot_y == s.lcy && k < out.storeys && i < out.along && j < out.deep {
                out.burnt[(k * out.deep + j) * out.along + i] = true;
                out.storey[k] = true;
            }
        }
        for &(_k, idx) in doors.holes_for(s.lcx, s.lcy) {
            let h = &doors.holes[idx];
            let c = h.cut;
            if h.left > 0.0 || c.side < 0 || c.side > 3 {
                continue;
            }
            let (u, v) = ((c.lo + c.hi) * 0.5, (c.t0 + c.t1) * 0.5);
            let (a, f) = if c.along_i { (u, v) } else { (v, u) };
            let (i, j) = (out.column(a), out.row(f));
            if out.is_burnt(c.floor, i, j) {
                out.holes[c.side as usize].push(c);
            }
        }
        Some(out)
    }

    fn column(&self, a: f64) -> usize {
        (((a - self.a0) / self.w).max(0.0) as usize).min(self.along - 1)
    }

    fn row(&self, f: f64) -> usize {
        (((f - self.f0) / self.d).max(0.0) as usize).min(self.deep - 1)
    }

    fn storey_at(&self, z: f64) -> usize {
        let mut k = 0;
        while k + 1 < self.storeys && z >= self.floors[k + 1] - 3.0 {
            k += 1;
        }
        k
    }

    fn is_burnt(&self, k: usize, i: usize, j: usize) -> bool {
        k < self.storeys && self.burnt[(k * self.deep + j) * self.along + i]
    }

    // Of the parts about this box on storey `k`: has any burnt, and have all?
    fn about(&self, k: usize, lo: [f32; 3], hi: [f32; 3]) -> (bool, bool) {
        if !self.storey[k] {
            return (false, false);
        }
        let (i0, i1) = (self.column(lo[0] as f64 - self.w * 0.5), self.column(hi[0] as f64 + self.w * 0.5));
        let (j0, j1) = (self.row(lo[1] as f64 - self.d * 0.5), self.row(hi[1] as f64 + self.d * 0.5));
        let (mut any, mut all) = (false, true);
        for j in j0..j1 + 1 {
            for i in i0..i1 + 1 {
                let burnt = self.is_burnt(k, i, j);
                any = any || burnt;
                all = all && burnt;
            }
        }
        (any, all)
    }

    // How much of what is about (a, f) on storey k has burnt, 0 to 1: 1 in the middle of a part that has, a half between it and one that has not.
    fn share(&self, k: usize, a: f64, f: f64) -> f64 {
        if !self.storey[k] {
            return 0.0;
        }
        let x = ((a - self.a0) / self.w - 0.5).max(0.0).min((self.along - 1) as f64);
        let y = ((f - self.f0) / self.d - 0.5).max(0.0).min((self.deep - 1) as f64);
        let (i, j) = (x as usize, y as usize);
        let (i1, j1) = ((i + 1).min(self.along - 1), (j + 1).min(self.deep - 1));
        let (p, q) = (x - i as f64, y - j as f64);
        let of = |i: usize, j: usize| if self.is_burnt(k, i, j) { 1.0 } else { 0.0 };
        (of(i, j) * (1.0 - p) + of(i1, j) * p) * (1.0 - q) + (of(i, j1) * (1.0 - p) + of(i1, j1) * p) * q
    }

    // Which way the face looks whose middle this is.
    fn face(&self, mat: u8, mid: [f64; 3]) -> Face {
        if mat & MAT_INDOOR != 0 {
            return Face::Within;
        }
        if mid[2] >= self.top - 0.5 {
            return Face::Roof;
        }
        let out = [self.f0 - mid[1], mid[1] - self.f1, self.a0 - mid[0], mid[0] - self.a1];
        let mut best = 0;
        for n in 1..4 {
            if out[n] > out[best] {
                best = n;
            }
        }
        if out[best] >= -1.5 {
            Face::Wall(best)
        } else {
            Face::Within
        }
    }

    // How black a point of such a face is, 0 to 1. `k`: the storey its face is on.
    fn at(&self, face: Face, k: usize, p: [f64; 3]) -> f64 {
        match face {
            Face::Within => self.within(k, p, noise(p[0] / 61.0 + p[2] / 83.0, p[1] / 61.0 + p[2] / 47.0, 7901)),
            Face::Roof => self.over(p),
            Face::Wall(side) => self.wall(side, k, if side < 2 { p[0] } else { p[1] }, p[2]),
        }
    }

    // In its rooms: darker under the ceiling than on the floor.
    fn within(&self, k: usize, p: [f64; 3], n: f64) -> f64 {
        let share = self.share(k, p[0], p[1]);
        if share <= 0.0 {
            return 0.0;
        }
        let up = ((p[2] - self.floors[k]) / 100.0).max(0.0).min(1.0);
        smooth(0.12, 0.62, share) * (0.72 + 0.16 * up + 0.2 * (n - 0.5))
    }

    // On the roof and the gables: over what has burnt at the top.
    fn over(&self, p: [f64; 3]) -> f64 {
        let share = self.share(self.storeys - 1, p[0], p[1]);
        if share <= 0.0 {
            return 0.0;
        }
        let n = noise(p[0] / 61.0 + p[2] / 83.0, p[1] / 61.0 + p[2] / 47.0, 7901);
        smooth(0.25, 0.8, share) * (0.3 + 0.62 * n)
    }

    // On outer wall `side`, `u` along it: grime where there is a burnt part behind, the more the higher, and plumes over the holes.
    fn wall(&self, side: usize, k: usize, u: f64, z: f64) -> f64 {
        let (a, f) = match side {
            0 => (u, self.f0),
            1 => (u, self.f1),
            2 => (self.a0, u),
            _ => (self.a1, u),
        };
        let n = noise(u / 57.0 + side as f64 * 31.0, z / 43.0, 7902);
        let up = ((z - self.floors[k]) / 100.0).max(0.0).min(1.0);
        let mut most = smooth(0.2, 0.9, self.share(k, a, f)) * (0.05 + 0.34 * up * (0.45 + n));
        if k > 0 {
            // (and what rose from the part below, as dark as it is under that line)
            most = most.max(smooth(0.2, 0.9, self.share(k - 1, a, f)) * (1.0 - smooth(0.0, 0.7, up)) * (0.05 + 0.34 * (0.45 + n)));
        }
        for c in self.holes[side].iter() {
            let up = z - c.z1;
            if up >= PLUME || up < c.z0 - c.z1 - 8.0 || u < c.lo - BESIDE || u > c.hi + BESIDE {
                continue;
            }
            // beside the opening only a rim; over it the plume widens a little, sways and thins out
            let over = up.max(0.0);
            let half = (c.hi - c.lo) * 0.5;
            let off = (u - (c.lo + c.hi) * 0.5 - (n - 0.5) * over * 0.3).abs();
            let wide = half + if up < 0.0 { 3.0 } else { 8.0 + 0.1 * over };
            let across = 1.0 - smooth(wide * 0.55, wide + 14.0, off);
            let fades = 1.0 - smooth(10.0, PLUME - 4.0, over * (0.85 + 0.4 * n));
            most = most.max(0.97 * across * fades * smooth(c.z0 - c.z1 - 8.0, 0.0, up));
        }
        most.min(1.0)
    }

    // Does a plume stand on this box of that wall?
    fn plumed(&self, side: usize, lo: [f32; 3], hi: [f32; 3]) -> bool {
        let n = if side < 2 { 0 } else { 1 };
        self.holes[side].iter().any(|c| hi[n] as f64 > c.lo - BESIDE && (lo[n] as f64) < c.hi + BESIDE && hi[2] as f64 > c.z0 && (lo[2] as f64) < c.z1 + PLUME)
    }
}

fn darkened(c: Color, soot: f64) -> Color {
    if soot <= 0.01 {
        return c;
    }
    let s = (soot * 0.96).max(0.0).min(1.0) as f32;
    let one = |from: u8, to: u8| (from as f32 + (to as f32 - from as f32) * s + 0.5) as u8;
    Color { r: one(c.r, BLACK.r), g: one(c.g, BLACK.g), b: one(c.b, BLACK.b) }
}

// A room's paper, paint and tiles do not outlive a fire: what it has reached is bare plaster, boards and concrete, and the soot fades over that. (Those
// finishes keep their kind in the lowest bits of their colour, and a shade of it would name another one: roompaint.rs.) Gives its colour now.
fn strip(b: &mut Batch, t: usize) -> Color {
    // (a room with somebody at home has MAT_LIT too: nightlights.rs)
    let (mat, more, col) = (b.mats[t] & !MAT_LIT, b.mats[t] & MAT_LIT, b.colors[t]);
    let (bare, left) = if mat == MAT_ROOM_WALL {
        (MAT_PLASTER, PLASTER) // (the colour was that of the tiles or the paint below, not of the wall over them)
    } else if mat == MAT_ROOM_CEILING {
        (MAT_PLASTER, col)
    } else if mat == MAT_ROOM_FLOOR {
        (if col.b & 3 < 2 { MAT_WOOD } else { MAT_CONCRETE }, col) // (boards and parquet; linoleum and tiles)
    } else {
        return col;
    };
    b.mats[t] = bare | MAT_INDOOR | more;
    b.grains[t] = GRAIN_NONE;
    b.colors[t] = left;
    left
}

// The shade between a triangle's corners: what does not blend draws it in that.
fn between(c: [Color; 3]) -> Color {
    let one = |x: u8, y: u8, z: u8| ((x as u32 + y as u32 + z as u32) / 3) as u8;
    Color { r: one(c[0].r, c[1].r, c[2].r), g: one(c[0].g, c[1].g, c[2].g), b: one(c[0].b, c[1].b, c[2].b) }
}

fn wide(p: [f32; 3]) -> [f64; 3] {
    [p[0] as f64, p[1] as f64, p[2] as f64]
}

// Cuts the polygons along the lines `from`, `from` + `step` ... of one axis, as far as they reach over a line.
fn sliced(pieces: Vec<Vec<Vec3>>, of: &dyn Fn(Vec3) -> f32, from: f32, step: f32) -> Vec<Vec<Vec3>> {
    let mut out: Vec<Vec<Vec3>> = Vec::new();
    for p in pieces {
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for q in p.iter() {
            let v = of(*q);
            lo = lo.min(v);
            hi = hi.max(v);
        }
        let mut rest = p;
        let mut v = from + (((lo - from) / step).floor() + 1.0) * step;
        while v < hi - 1.0 && rest.len() >= 3 {
            if v > lo + 1.0 {
                let (below, above) = halves(&rest, &|q| v - of(q));
                if below.len() >= 3 {
                    out.push(below);
                }
                rest = above;
            }
            v += step;
        }
        if rest.len() >= 3 {
            out.push(rest);
        }
    }
    out
}

// Darkens what of the triangles from `first` on is on a burnt part of house s. `fr`: the house's frame in the batch.
pub(crate) fn add(b: &mut Batch, first: usize, fr: &Frame, s: &HouseSpec, doors: &Doors) {
    let sooty = match Sooty::new(s, doors) {
        Some(v) => v,
        None => return,
    };
    let o = fr.at(0.0, 0.0, 0.0);
    // (a triangle's corners are in the renderer's units)
    let unit = fr.at(0.0, 0.0, 1.0).y - o.y;
    let ea = (fr.at(1.0, 0.0, 0.0) - o) * (1.0 / (unit * unit));
    let ef = (fr.at(0.0, 1.0, 0.0) - o) * (1.0 / (unit * unit));
    let of = |p: Vec3| [(p - o).dot(ea), (p - o).dot(ef), (p.y - o.y) / unit];
    let (mat, grain) = (b.mat, b.grain);
    let count = b.colors.len();
    let mut more: Vec<(u32, [Color; 3])> = Vec::new(); // the corners of what is added
    for t in first..count {
        let corners = [b.positions[b.indices[t * 3] as usize], b.positions[b.indices[t * 3 + 1] as usize], b.positions[b.indices[t * 3 + 2] as usize]];
        let at = [of(corners[0]), of(corners[1]), of(corners[2])];
        let mut lo = [0.0f32; 3];
        let mut hi = [0.0f32; 3];
        let mut mid = [0.0f64; 3];
        for n in 0..3 {
            lo[n] = at[0][n].min(at[1][n]).min(at[2][n]);
            hi[n] = at[0][n].max(at[1][n]).max(at[2][n]);
            mid[n] = ((at[0][n] + at[1][n] + at[2][n]) / 3.0) as f64;
        }
        let k = sooty.storey_at(mid[2]);
        let face = sooty.face(b.mats[t], mid);
        let (any, all) = sooty.about(k, lo, hi);
        let col = if any && face == Face::Within { strip(b, t) } else { b.colors[t] };
        if hi[0] - lo[0] <= SMALL && hi[1] - lo[1] <= SMALL && hi[2] - lo[2] <= SMALL {
            if face == Face::Within {
                // (what stands in a room: of one shade with it, each face a little other)
                b.colors[t] = darkened(col, sooty.within(k, mid, hash2(t as i32, k as i32, 7903)));
            } else if sooty.at(face, k, mid) > 0.01 {
                let own = [darkened(col, sooty.at(face, k, wide(at[0]))), darkened(col, sooty.at(face, k, wide(at[1]))), darkened(col, sooty.at(face, k, wide(at[2])))];
                b.colors[t] = between(own);
                b.corner_colors.push((t as u32, own));
            }
            continue;
        }
        let below = k > 0 && face != Face::Within && sooty.about(k - 1, lo, hi).0;
        if !any && !below {
            continue;
        }
        let size = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
        let thin = (size[0] <= THIN) as u8 + (size[1] <= THIN) as u8 + (size[2] <= THIN) as u8 > 1;
        if thin || (all && face == Face::Within) {
            // (black from wall to wall: only a little less so towards the floor, and that a triangle shows by itself)
            let shade = |p: [f32; 3]| darkened(col, if face == Face::Within { sooty.within(k, wide(p), 0.5) } else { sooty.at(face, k, wide(p)) });
            let own = [shade(at[0]), shade(at[1]), shade(at[2])];
            b.colors[t] = between(own);
            b.corner_colors.push((t as u32, own));
            continue;
        }
        let plumed = match face {
            Face::Wall(side) => sooty.plumed(side, lo, hi),
            _ => false,
        };
        let mut pieces: Vec<Vec<Vec3>> = vec![corners.to_vec()];
        let from = [sooty.a0 as f32, sooty.f0 as f32, sooty.floors[k] as f32];
        for n in 0..3 {
            pieces = sliced(pieces, &|q| of(q)[n], from[n], COARSE);
            if plumed {
                // (finer, but only where the plume is)
                let side = match face {
                    Face::Wall(side) => side,
                    _ => 0,
                };
                let (mut fine, mut rest): (Vec<Vec<Vec3>>, Vec<Vec<Vec3>>) = (Vec::new(), Vec::new());
                for p in pieces {
                    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
                    for q in p.iter() {
                        let v = of(*q);
                        for m in 0..3 {
                            lo[m] = lo[m].min(v[m]);
                            hi[m] = hi[m].max(v[m]);
                        }
                    }
                    if sooty.plumed(side, lo, hi) {
                        fine.push(p);
                    } else {
                        rest.push(p);
                    }
                }
                pieces = sliced(fine, &|q| of(q)[n], from[n], FINE);
                pieces.append(&mut rest);
            }
        }
        (b.mat, b.grain) = (b.mats[t], b.grains[t]);
        let mut taken = false; // the triangle itself is its first piece
        for p in pieces.iter() {
            let mut shades: Vec<Color> = Vec::new();
            for q in p.iter() {
                shades.push(darkened(col, sooty.at(face, k, wide(of(*q)))));
            }
            for n in 2..p.len() {
                let own = [shades[0], shades[n - 1], shades[n]];
                let flat = between(own);
                if taken {
                    more.push((b.colors.len() as u32, own));
                    b.add_tri_pts(p[0], p[n - 1], p[n], flat);
                } else {
                    taken = true;
                    for (m, q) in [p[0], p[n - 1], p[n]].into_iter().enumerate() {
                        let v = b.add_vertex(q);
                        b.indices[t * 3 + m] = v;
                    }
                    b.colors[t] = flat;
                    b.corner_colors.push((t as u32, own));
                }
            }
        }
    }
    b.corner_colors.append(&mut more);
    b.mat = mat;
    b.grain = grain;
}
