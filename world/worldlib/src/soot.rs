// soot - what a fire leaves on a house that still stands. The parts of it that have burnt (doors.rs, Burnt) are black inside, walls, floors,
// ceilings and furniture, darkest in the middle with an uneven edge; outside their walls are grimy and black tongues stand over the holes and
// burst windows. A house's triangles are cut into small pieces where that shows and each is darkened for itself. Without a burnt part nothing
// is touched: not one triangle, not one colour. Ours, not ZombieGame's.

use fang::batch::Batch;
use fang::color::Color;
use fang::math::Vec3;
use survival::blaze;
use worldgen::hash::mixed;

use crate::breakwall::halves;
use crate::doors::Doors;
use crate::housewalk::{Cut, GROUND_UP};
use crate::town::{Frame, HouseSpec};

const PIECE: f32 = 16.0;  // game units: the size of the pieces a darkened face is cut into
const REACH: f32 = 80.0;  // so far past a burnt part its soot goes, at the most
const TONGUE: f32 = 130.0; // and so far up the wall over a hole

// The colour of soot.
const BLACK: Color = Color { r: 21, g: 18, b: 16 };

struct Sooty {
    a0: f64,
    f0: f64,
    w: f64, // of one part
    d: f64,
    along: i32,
    deep: i32,
    storeys: i32,
    floors: Vec<f64>,           // the height of each storey's floor, and of the one that would be over the top
    top: f64,                   // of the walls
    burnt: Vec<(i32, i32, i32)>, // floor, i, j
    holes: Vec<Cut>,            // of the outer walls of its burnt parts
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
        let burnt: Vec<(i32, i32, i32)> = doors.burnt.iter().filter(|b| b.lot_x == s.lcx && b.lot_y == s.lcy).map(|b| (b.floor as i32, b.i as i32, b.j as i32)).collect();
        if burnt.is_empty() {
            return None;
        }
        // (the parts as survive_blaze.rs has them)
        let along = (s.w / blaze::ROOM).round().max(1.0).min(200.0);
        let deep = (s.d / blaze::ROOM).round().max(1.0).min(200.0);
        let mut floors: Vec<f64> = Vec::new();
        for k in 0..s.storeys + 1 {
            floors.push(s.level(k) + GROUND_UP);
        }
        let mut out = Sooty { a0: s.shift - s.w * 0.5, f0: s.front_b - s.d, w: s.w / along, d: s.d / deep, along: along as i32, deep: deep as i32, storeys: s.storeys, floors: floors, top: s.top(), burnt: burnt, holes: Vec::new() };
        for h in doors.holes.iter() {
            let c = h.cut;
            if h.left > 0.0 || c.side < 0 || h.lot_x != s.lcx || h.lot_y != s.lcy {
                continue;
            }
            let (u, v) = ((c.lo + c.hi) * 0.5, (c.t0 + c.t1) * 0.5);
            let (a, f) = if c.along_i { (u, v) } else { (v, u) };
            let (i, j) = out.cell(a, f);
            if out.burnt.contains(&(c.floor as i32, i, j)) {
                out.holes.push(c);
            }
        }
        Some(out)
    }

    fn cell(&self, a: f64, f: f64) -> (i32, i32) {
        let i = ((a - self.a0) / self.w).floor().max(0.0).min((self.along - 1) as f64);
        let j = ((f - self.f0) / self.d).floor().max(0.0).min((self.deep - 1) as f64);
        (i as i32, j as i32)
    }

    // May there be soot in this box of the house's frame?
    fn near(&self, lo: [f32; 3], hi: [f32; 3]) -> bool {
        self.burnt.iter().any(|&(k, i, j)| {
            let (a, f) = ((self.a0 + self.w * i as f64) as f32, (self.f0 + self.d * j as f64) as f32);
            let z = self.floors[k.max(0).min(self.storeys) as usize] as f32;
            let z1 = if k + 1 >= self.storeys { f32::MAX } else { self.floors[(k + 1) as usize] as f32 + TONGUE };
            hi[0] > a - REACH && lo[0] < a + self.w as f32 + REACH && hi[1] > f - REACH && lo[1] < f + self.d as f32 + REACH && hi[2] > z - 8.0 && lo[2] < z1
        })
    }

    // How black a point is, 0 to 1.
    fn at(&self, a: f64, f: f64, z: f64) -> f64 {
        let (a1, f1) = (self.a0 + self.w * self.along as f64, self.f0 + self.d * self.deep as f64);
        let n = noise(a / 61.0 + z / 83.0, f / 61.0 + z / 47.0, 7901);
        let fine = noise(a / 33.0 - z / 49.0, f / 33.0 + z / 39.0, 7902);
        // on the roof and the gables: over what has burnt at the top
        if z >= self.top - 0.5 {
            let mut most = 0.0;
            for &(k, i, j) in self.burnt.iter() {
                if k + 1 >= self.storeys {
                    let (ca, cf) = (self.a0 + self.w * i as f64, self.f0 + self.d * j as f64);
                    let (da, df) = (outside(a.max(self.a0).min(a1), ca, ca + self.w), outside(f.max(self.f0).min(f1), cf, cf + self.d));
                    let far = (da * da + df * df).sqrt() + (n - 0.5) * 80.0;
                    let soot = (1.0 - smooth(-10.0, 55.0, far)) * (0.35 + 0.5 * n + 0.2 * (fine - 0.5));
                    most = soot.max(most);
                }
            }
            return most;
        }
        let mut k = 0;
        while k + 1 < self.storeys && z >= self.floors[(k + 1) as usize] - 3.0 {
            k += 1;
        }
        // the face of the house it is on, if it is outside
        let side = if f >= f1 - 1.5 {
            1
        } else if f <= self.f0 + 1.5 {
            0
        } else if a <= self.a0 + 1.5 {
            2
        } else if a >= a1 - 1.5 {
            3
        } else {
            -1
        };
        if side < 0 {
            // within: all of the part, and past its edge by more or less
            let high = (0.8 + 0.25 * (z - self.floors[k as usize]) / 100.0).max(0.8).min(1.05);
            let mut most = 0.0;
            for &(bk, i, j) in self.burnt.iter() {
                if bk != k {
                    continue;
                }
                let (ca, cf) = (self.a0 + self.w * i as f64, self.f0 + self.d * j as f64);
                let (da, df) = (outside(a, ca, ca + self.w), outside(f, cf, cf + self.d));
                let far = (da * da + df * df).sqrt() + (n - 0.5) * 70.0;
                let middle = 1.0 - ((a - ca - self.w * 0.5).abs() / (self.w * 0.5)).max((f - cf - self.d * 0.5).abs() / (self.d * 0.5)).min(1.0);
                let soot = (1.0 - smooth(-12.0, 40.0, far)) * (0.68 + 0.2 * middle + 0.3 * (fine - 0.5)) * high;
                most = soot.max(most);
            }
            return most.max(0.0).min(1.0);
        }
        // outside: grime over the part, darker the higher,
        let u = if side < 2 { a } else { f };
        let up_it = ((z - self.floors[k as usize]) / 100.0).max(0.0).min(1.0);
        let mut most: f64 = 0.0;
        for &(bk, i, j) in self.burnt.iter() {
            let on = match side {
                0 => j == 0,
                1 => j + 1 == self.deep,
                2 => i == 0,
                _ => i + 1 == self.along,
            };
            if !on || (bk != k && bk != k - 1) {
                continue;
            }
            let (from, wide) = if side < 2 { (self.a0 + self.w * i as f64, self.w) } else { (self.f0 + self.d * j as f64, self.d) };
            // (a tongue of its own on each face of a part, as where there is a window it is not known of)
            let mid = from + wide * (0.3 + 0.4 * mixed(from, side as f64 * 7.0 + bk as f64, 7903));
            if bk == k {
                let far = outside(u, from, from + wide) + (n - 0.5) * 50.0;
                let patch = (1.0 - smooth(4.0, 40.0, (u - mid).abs() + (n - 0.5) * 60.0 - (up_it - 0.5) * 30.0)) * smooth(0.35, 0.8, up_it) * 0.55;
                let grime = (1.0 - smooth(-8.0, 30.0, far)) * (0.08 + 0.28 * up_it * n + 0.1 * (fine - 0.5));
                most = most.max(grime).max(patch);
            } else {
                // what rose from the part below
                let patch = (1.0 - smooth(4.0, 34.0, (u - mid).abs() + (n - 0.5) * 60.0)) * (1.0 - smooth(0.0, 0.55, up_it)) * 0.45;
                most = most.max(patch);
            }
        }
        // and black tongues over the holes
        for c in self.holes.iter() {
            if c.side != side {
                continue;
            }
            let up = z - c.z1;
            if up < -(c.z1 - c.z0) - 6.0 || up >= TONGUE as f64 {
                continue;
            }
            let half = (c.hi - c.lo) * 0.5;
            // (beside the opening only a rim; over it the tongue sways and narrows)
            let over = up.max(0.0);
            let du = (u - (c.lo + c.hi) * 0.5 - (n - 0.5) * over * 0.35).abs();
            let reach = half * (1.2 - over / 260.0) + 22.0 * (fine - 0.5) + if up < 0.0 { 2.0 } else { 9.0 };
            let across = 1.0 - smooth(reach * 0.45, reach + 6.0, du);
            let fades = 1.0 - smooth(20.0, TONGUE as f64, over * (1.0 + (n - 0.5) * 0.7));
            let low = smooth(-(c.z1 - c.z0) - 6.0, 0.0, up);
            most = most.max(0.97 * across * fades * low);
        }
        most.min(1.0)
    }
}

fn darkened(c: Color, soot: f64) -> Color {
    let s = (soot * 0.96).max(0.0).min(1.0) as f32;
    let one = |from: u8, to: u8| (from as f32 + (to as f32 - from as f32) * s + 0.5) as u8;
    Color { r: one(c.r, BLACK.r), g: one(c.g, BLACK.g), b: one(c.b, BLACK.b) }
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
    let count = b.colors.len();
    let indices: Vec<u32> = b.indices[first * 3..].to_vec();
    let colors = b.colors[first..].to_vec();
    let mats = b.mats[first..].to_vec();
    let grains = b.grains[first..].to_vec();
    b.indices.truncate(first * 3);
    b.colors.truncate(first);
    b.mats.truncate(first);
    b.grains.truncate(first);
    b.normals.truncate(first);
    let (mat, grain) = (b.mat, b.grain);
    for t in 0..(count - first) {
        b.mat = mats[t];
        b.grain = grains[t];
        let (i0, i1, i2) = (indices[t * 3], indices[t * 3 + 1], indices[t * 3 + 2]);
        let corners = [b.positions[i0 as usize], b.positions[i1 as usize], b.positions[i2 as usize]];
        let at = [of(corners[0]), of(corners[1]), of(corners[2])];
        let mut lo = [0.0f32; 3];
        let mut hi = [0.0f32; 3];
        for k in 0..3 {
            lo[k] = at[0][k].min(at[1][k]).min(at[2][k]);
            hi[k] = at[0][k].max(at[1][k]).max(at[2][k]);
        }
        if !sooty.near(lo, hi) {
            b.add_tri(i0, i1, i2, colors[t]);
            continue;
        }
        // cut along a grid of the house's frame, one way after the other
        let mut pieces: Vec<Vec<Vec3>> = Vec::new();
        pieces.push(corners.to_vec());
        let mut cut = false;
        for axis in 0..3 {
            if hi[axis] - lo[axis] <= PIECE * 1.25 {
                continue;
            }
            cut = true;
            let mut next: Vec<Vec<Vec3>> = Vec::new();
            for p in pieces.iter() {
                let mut rest = p.clone();
                let mut v = ((lo[axis] / PIECE).floor() + 1.0) * PIECE;
                while v < hi[axis] - 1.0 && rest.len() >= 3 {
                    let (below, above) = halves(&rest, &|q| v - of(q)[axis]);
                    if below.len() >= 3 {
                        next.push(below);
                    }
                    rest = above;
                    v += PIECE;
                }
                if rest.len() >= 3 {
                    next.push(rest);
                }
            }
            pieces = next;
        }
        if !cut {
            let mid = [(at[0][0] + at[1][0] + at[2][0]) / 3.0, (at[0][1] + at[1][1] + at[2][1]) / 3.0, (at[0][2] + at[1][2] + at[2][2]) / 3.0];
            let soot = sooty.at(mid[0] as f64, mid[1] as f64, mid[2] as f64);
            b.add_tri(i0, i1, i2, if soot > 0.02 { darkened(colors[t], soot) } else { colors[t] });
            continue;
        }
        // (one colour a piece: by the triangle, the thin boards of a wall showed it as teeth)
        for p in pieces.iter() {
            let mut mid = [0.0f32; 3];
            for q in p.iter() {
                let v = of(*q);
                for k in 0..3 {
                    mid[k] += v[k] / p.len() as f32;
                }
            }
            let soot = sooty.at(mid[0] as f64, mid[1] as f64, mid[2] as f64);
            let col = if soot > 0.02 { darkened(colors[t], soot) } else { colors[t] };
            for n in 2..p.len() {
                b.add_tri_pts(p[0], p[n - 1], p[n], col);
            }
        }
    }
    b.mat = mat;
    b.grain = grain;
}
