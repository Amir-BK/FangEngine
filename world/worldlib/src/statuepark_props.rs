// statuepark_props - what stands and lies in the park (statuepark.rs, statuepark_hall.rs), made to be looked at from a metre: closed
// solids whose corners are shared, so that nothing is open from behind or from below and a round post costs little.
// Cut stone is MAT_CONCRETE here: MAT_ROCK has the moss and the pits of a boulder.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_ENAMEL, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::places::Park;

use crate::landmarks::Patch;
use crate::shapes::jit;
use crate::statuepark::{holds, v};

pub const TAU: f32 = 6.2831855;

// Where a thing stands: its own u, w and h (game units) in the batch. u and w lie on the ground; which way, and even whether they make a
// right hand, is free, as the solids find their outside themselves. Above `bend` it leans over by so much of the height above it.
#[derive(Clone, Copy)]
pub struct Here {
    pub origin: Vec3,
    pub u: Vec3,
    pub w: Vec3,
    pub bend: f64,
    pub lean: [f64; 2],
}

impl Here {
    // At (a, o, z) of the park, u along (ua, uo) of its plan and w along (wa, wo).
    pub fn new(p: &Patch, park: &Park, a: f64, o: f64, z: f64, u: [f64; 2], w: [f64; 2]) -> Here {
        let origin = v(p, park, a, o, z);
        Here { origin: origin, u: v(p, park, a + u[0], o + u[1], z) - origin, w: v(p, park, a + w[0], o + w[1], z) - origin, bend: 0.0, lean: [0.0, 0.0] }
    }

    pub fn at(&self, u: f64, w: f64, h: f64) -> Vec3 {
        let over = (h - self.bend).max(0.0);
        let (u, w) = (u + self.lean[0] * over, w + self.lean[1] * over);
        self.origin + self.u * (u as f32) + self.w * (w as f32) + Vec3::new(0.0, (h * 0.01) as f32, 0.0)
    }

    // A ring of `sides` points round (u, w) at height h, `ru` and `rw` wide, the first turned by `turn` of a side.
    pub fn ring(&self, u: f64, w: f64, h: f64, ru: f64, rw: f64, sides: usize, turn: f32) -> Vec<Vec3> {
        let mut out = Vec::new();
        for k in 0..sides {
            let t = ((k as f32) + turn) * (TAU / (sides as f32));
            out.push(self.at(u + ru * (cos(t) as f64), w + rw * (sin(t) as f64), h));
        }
        out
    }

    // A block with all six faces.
    pub fn cuboid(&self, b: &mut Batch, u0: f64, u1: f64, w0: f64, w1: f64, h0: f64, h1: f64, col: Color) {
        let ring = |h: f64| vec![self.at(u0, w0, h), self.at(u1, w0, h), self.at(u1, w1, h), self.at(u0, w1, h)];
        loft(b, &vec![ring(h0), ring(h1)], true, col);
    }

    // A turned thing round the upright through (u, w): its outline as (radius, height) from the bottom up, closed at both ends.
    pub fn lathe(&self, b: &mut Batch, u: f64, w: f64, outline: &[(f64, f64)], sides: usize, col: Color) {
        let mut rings = Vec::new();
        for q in outline {
            rings.push(self.ring(u, w, q.1, q.0, q.0, sides, 0.5));
        }
        loft(b, &rings, true, col);
    }
}

// The surface through rings of as many points each, one after another; with `caps` its two ends are closed (by fans, so they have to be
// convex). Wound so that it faces out: whichever way round the rings were given, the room inside counts as positive.
pub fn loft(b: &mut Batch, rings: &Vec<Vec<Vec3>>, caps: bool, col: Color) {
    let n = rings[0].len();
    let base = b.positions.len() as u32;
    for r in rings.iter() {
        for q in r.iter() {
            b.add_vertex(*q);
        }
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
    if caps {
        for k in 1..n - 1 {
            tris.push([id(0, 0), id(0, k + 1), id(0, k)]);
            tris.push([id(last, 0), id(last, k), id(last, k + 1)]);
        }
    }
    emit(b, &tris, col);
}

// The triangles of a closed surface, turned over if they enclose less than nothing.
fn emit(b: &mut Batch, tris: &Vec<[u32; 3]>, col: Color) {
    let o = b.positions[tris[0][0] as usize];
    let mut room = 0.0f32;
    for t in tris.iter() {
        let (p, q, r) = (b.positions[t[0] as usize] - o, b.positions[t[1] as usize] - o, b.positions[t[2] as usize] - o);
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

// A round bar along a path, each point with its own radius; closed at both ends.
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

// A bar of one thickness through points of a thing's own (u, w, h).
pub fn bar(b: &mut Batch, here: &Here, points: &[[f64; 3]], r: f64, sides: usize, col: Color) {
    let mut path = Vec::new();
    let mut radius = Vec::new();
    for q in points {
        path.push(here.at(q[0], q[1], q[2]));
        radius.push(r);
    }
    tube(b, &path, &radius, sides, col);
}

// ---------------------------------------------------------------- the avenue

pub const WHOLE: u8 = 0;
pub const BENT: u8 = 1; // the post bent over along the walk
pub const BARE: u8 = 2; // the lantern is gone

// A cast-iron park lamp of the fifties, dead: a stepped base of eight sides, a fluted post with rings, two scrolls and a lantern of
// six panes under a roof with a knob. Its u runs along the walk.
pub fn lamp(p: &mut Patch, park: &Park, a: f64, o: f64, z: f64, state: u8, seed: u32) {
    if !holds(p, park, a, o) {
        return;
    }
    let pal = p.pal;
    let iron = pal.hex(0x333a36);
    let worn = pal.hex(0x46483f);
    let rust = pal.hex(0x5e4636);
    let glass = pal.hex(0x9aa39a);
    let mut here = Here::new(p, park, a, o, z, [1.0, 0.0], [0.0, 1.0]);
    if state == BENT {
        here.bend = 42.0;
        here.lean = [0.42, 0.05];
    }
    let b = &mut *p.b;
    b.mat = MAT_ENAMEL;
    here.lathe(b, 0.0, 0.0, &[(11.0, -3.0), (11.0, 4.0), (8.8, 5.5), (8.8, 9.0), (7.0, 11.0), (5.8, 27.0), (7.4, 28.5), (7.4, 31.0), (4.6, 34.0)], 8, iron);
    // the fluted post: a star of twelve points
    let mut rings = Vec::new();
    for (h, r) in [(33.0, 4.6), (48.0, 4.3), (76.0, 3.8), (113.0, 3.0)] {
        let mut ring = Vec::new();
        for k in 0..12 {
            let t = (k as f32) * (TAU / 12.0);
            let far = if k % 2 == 0 { r } else { r * 0.72 };
            ring.push(here.at(far * (cos(t) as f64), far * (sin(t) as f64), h));
        }
        rings.push(ring);
    }
    loft(b, &rings, true, iron);
    for (h, r) in [(46.0, 5.6), (111.0, 4.8)] {
        here.lathe(b, 0.0, 0.0, &[(r * 0.7, h - 2.5), (r, h), (r * 0.7, h + 2.5)], 6, worn);
    }
    if state == BARE {
        // the stump of the lantern's neck and a wire that hangs out of it
        here.lathe(b, 0.0, 0.0, &[(3.0, 113.0), (3.6, 117.0), (2.6, 118.0)], 8, rust);
        bar(b, &here, &[[0.0, 0.0, 117.0], [2.5, 1.0, 121.0], [6.0, 2.0, 118.0], [7.0, 2.5, 108.0], [6.0, 2.0, 101.0]], 0.5, 4, pal.hex(0x24201e));
        b.mat = MAT_PLAIN;
        return;
    }
    // two scrolls that carry the lantern
    for s in [-1.0, 1.0] {
        bar(b, &here, &[[s * 3.0, 0.0, 100.0], [s * 8.0, 0.0, 103.0], [s * 10.5, 0.0, 109.0], [s * 8.5, 0.0, 115.0], [s * 6.0, 0.0, 120.5]], 0.9, 4, iron);
    }
    // the tray, the rim over the panes and the roof with its knob
    here.lathe(b, 0.0, 0.0, &[(2.6, 112.5), (3.2, 116.0), (8.2, 119.0), (8.8, 121.0), (7.2, 122.5)], 6, iron);
    here.lathe(b, 0.0, 0.0, &[(10.6, 140.0), (12.2, 141.0), (12.2, 143.0), (10.4, 144.0)], 6, iron);
    here.lathe(b, 0.0, 0.0, &[(13.8, 143.5), (13.4, 145.0), (9.0, 149.0), (4.4, 154.0), (3.0, 154.8), (3.0, 156.6), (1.2, 157.4)], 6, worn);
    here.lathe(b, 0.0, 0.0, &[(1.0, 157.0), (2.5, 159.5), (2.3, 161.0), (0.5, 164.5)], 6, iron);
    // the panes between six bars, some of them broken or gone
    let low = here.ring(0.0, 0.0, 122.0, 7.4, 7.4, 6, 0.5);
    let high = here.ring(0.0, 0.0, 141.0, 10.8, 10.8, 6, 0.5);
    for k in 0..6 {
        tube(b, &[low[k], high[k]], &[0.8, 0.8], 4, iron);
        let j = (k + 1) % 6;
        let what = (k as u32 + seed) % 6;
        if what == 1 {
            continue;
        }
        // (just inside the bars, so that nothing lies in their faces)
        let mid = here.at(0.0, 0.0, 131.0);
        let pull = |q: Vec3| q + (mid - q) * 0.04;
        let (l0, l1, h0, h1) = (pull(low[k]), pull(low[j]), pull(high[k]), pull(high[j]));
        if what == 4 {
            // a shard left in the corner
            sheet(b, [l0, l1, l0 + (h0 - l0) * 0.65, l0 + (h0 - l0) * 0.65], glass);
        } else {
            sheet(b, [l0, l1, h1, h0], glass.scaled(1.0 - 0.07 * (what as f32 % 3.0)));
        }
    }
    b.mat = MAT_PLAIN;
}

// A park bench: two cast-iron sides with legs, arm and curved back, slats with gaps between them. u along the bench, w from its front to
// its back. A broken one has a slat down at one end, one hanging and one on the ground.
pub fn bench(p: &mut Patch, park: &Park, a: f64, o: f64, z: f64, s: f64, broken: bool) {
    if !holds(p, park, a, o) {
        return;
    }
    let pal = p.pal;
    let wood = [pal.hex(0x7a6248), pal.hex(0x6c563f), pal.hex(0x857059)];
    let iron = pal.hex(0x2f3532);
    let here = Here::new(p, park, a, o, z, [1.0, 0.0], [0.0, s]);
    let grain = fang::batch::grain_along(here.u.x, here.u.z);
    let b = &mut *p.b;
    b.mat = MAT_ENAMEL;
    for u in [-33.0, 33.0] {
        bar(b, &here, &[[u, -12.5, -2.0], [u, -9.0, 5.0], [u, -11.0, 14.0]], 2.0, 4, iron);
        bar(b, &here, &[[u, -11.5, 14.0], [u, 11.0, 14.0]], 1.8, 4, iron);
        bar(b, &here, &[[u, 16.0, -2.0], [u, 11.5, 8.0], [u, 12.0, 15.0], [u, 17.4, 36.0], [u, 20.5, 39.0]], 1.9, 4, iron);
        bar(b, &here, &[[u, -10.0, 14.0], [u, -13.0, 21.0], [u, -12.5, 25.0], [u, -9.0, 27.0], [u, 3.0, 26.0], [u, 13.6, 26.5]], 1.5, 4, iron);
    }
    bar(b, &here, &[[-33.0, 0.5, 6.0], [33.0, 0.5, 6.0]], 1.2, 4, iron);
    b.mat = MAT_WOOD;
    b.grain = grain;
    // a slat from one end to the other: (w, h) of its middle at each end, half its width and thickness, and how its width lies
    let slat = |b: &mut Batch, u0: f64, u1: f64, q0: [f64; 2], q1: [f64; 2], across: [f64; 2], col: Color| {
        let (dw, dh) = (across[0] * 2.3, across[1] * 2.3);
        let (nw, nh) = (-across[1] * 1.0, across[0] * 1.0);
        let end = |u: f64, q: [f64; 2]| {
            vec![here.at(u, q[0] - dw - nw, q[1] - dh - nh), here.at(u, q[0] + dw - nw, q[1] + dh - nh), here.at(u, q[0] + dw + nw, q[1] + dh + nh), here.at(u, q[0] - dw + nw, q[1] - dh + nh)]
        };
        loft(b, &vec![end(u0, q0), end(u1, q1)], true, col);
    };
    for i in 0..4 {
        let q = [-9.0 + 5.8 * (i as f64), 16.4];
        let col = wood[i % 3];
        if !broken || i == 2 {
            slat(b, -38.0, 38.0, q, q, [1.0, 0.0], col);
        } else if i == 0 {
            slat(b, -34.0, 37.0, [-13.0, 1.6], q, [1.0, 0.0], col);
        } else if i == 3 {
            slat(b, -38.0, -6.0, q, [q[0], 13.0], [1.0, 0.0], col);
        }
    }
    let lie = [0.28, 0.96]; // the back leans
    for i in 0..3 {
        let h = 24.0 + 5.8 * (i as f64);
        let q = [10.4 + (h - 24.0) * 0.29, h];
        let col = wood[(i + 1) % 3];
        if !broken || i == 2 {
            slat(b, -38.0, 38.0, q, q, lie, col);
        } else if i == 1 {
            slat(b, -36.0, 30.0, q, [2.0, 3.0], lie, col);
        }
    }
    if broken {
        slat(b, -26.0, 34.0, [-22.0, 1.4], [-30.0, 1.4], [0.98, 0.0], wood[1]);
    }
    b.grain = fang::batch::GRAIN_NONE;
    b.mat = MAT_PLAIN;
}

// ---------------------------------------------------------------- the gate

// A pylon of the gate, `da` to either side of a and from lo to hi across: ashlar in five courses with its joints sunk, a stepped foot
// and a cornice that is closed from below. No block stands further than `da` out, so what hangs before the faces along the axis
// (statuepark.rs) clears them.
pub fn pylon(p: &mut Patch, park: &Park, a: f64, da: f64, lo: f64, hi: f64, z: f64, seed: u32) {
    let (mid, half) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
    if !holds(p, park, a, mid) {
        return;
    }
    let pal = p.pal;
    let granite = pal.hex(0x857872);
    let joint = pal.hex(0x54483f);
    let dark = pal.hex(0x5e524e);
    let top = pal.hex(0x6b5f59);
    let here = Here::new(p, park, a, mid, z, [1.0, 0.0], [0.0, 1.0]);
    let b = &mut *p.b;
    b.mat = MAT_CONCRETE;
    here.cuboid(b, 2.0 - da, da - 2.0, 2.0 - half, half - 2.0, 20.0, 248.0, joint);
    // the blocks: each face's own u along it, out its outward side
    let (bottom, course) = (26.0, 43.8);
    for side in 0..4 {
        // (across the face, its two ends; how far out it lies)
        let (long, out) = if side < 2 { (half, da) } else { (da, half) };
        let sign = if side % 2 == 0 { 1.0 } else { -1.0 };
        let at = |t: f64, d: f64, h: f64| if side < 2 { here.at(sign * d, t, h) } else { here.at(t, sign * d, h) };
        for c in 0..5u32 {
            let (h0, h1) = (bottom + course * (c as f64), bottom + course * ((c + 1) as f64));
            // the joints along a course, staggered from course to course
            let shift = if (c + side as u32) % 2 == 0 { 0.0 } else { 0.22 };
            let mut cuts = vec![-long];
            if side < 2 {
                cuts.push(long * (-0.36 + shift));
                cuts.push(long * (0.30 + shift));
            } else if c % 2 == 0 {
                cuts.push(long * shift);
            }
            cuts.push(long);
            for i in 0..cuts.len() - 1 {
                let (t0, t1) = (cuts[i] + 0.7, cuts[i + 1] - 0.7);
                let tone = granite.scaled(1.0 + 0.09 * jit(seed, side as u32 * 40 + c * 5 + i as u32) as f32);
                let ring = |d: f64, e: f64| vec![at(t0 + e, d, h0 + 0.7 + e), at(t1 - e, d, h0 + 0.7 + e), at(t1 - e, d, h1 - 0.7 - e), at(t0 + e, d, h1 - 0.7 - e)];
                loft(b, &vec![ring(out - 2.6, 0.0), ring(out - 1.2, 0.0), ring(out, 1.3)], true, tone);
            }
        }
    }
    // the foot and the cornice, stepped and chamfered: (how far beyond the pylon, height)
    let around = |b: &mut Batch, outline: &[(f64, f64)], col: Color| {
        let mut rings = Vec::new();
        for q in outline {
            let (u, w) = (da + q.0, half + q.0);
            rings.push(vec![here.at(-u, -w, q.1), here.at(u, -w, q.1), here.at(u, w, q.1), here.at(-u, w, q.1)]);
        }
        loft(b, &rings, true, col);
    };
    around(b, &[(12.0, -10.0), (12.0, 17.0), (8.0, 21.0), (6.0, 21.5), (6.0, 25.0), (1.0, 28.0)], dark);
    around(b, &[(-1.0, 244.0), (4.0, 247.0), (4.0, 250.0), (10.0, 254.0), (10.0, 263.0), (7.0, 266.0)], dark);
    around(b, &[(1.0, 265.5), (1.0, 270.0), (-12.0, 274.0)], top);
    b.mat = MAT_PLAIN;
}

// ---------------------------------------------------------------- kerbs

// The outline of a coping and of the wall under it, as (across, height): across grows outwards from the water.
pub const COPING: [(f64, f64); 6] = [(-2.0, 17.0), (-2.0, 21.0), (1.0, 23.5), (15.0, 23.5), (19.0, 20.5), (19.0, 17.0)];
pub const UNDER: [(f64, f64); 4] = [(0.0, -4.0), (0.0, 17.4), (17.0, 17.4), (17.0, -4.0)];

// One stone of a kerb or of a low wall from `from` to `to` in the plan, each end with its own outward step (so that stones round a
// basin meet in a mitre): `outline` swept along it.
pub fn stone(p: &mut Patch, park: &Park, from: [f64; 2], to: [f64; 2], out0: [f64; 2], out1: [f64; 2], z: f64, outline: &[(f64, f64)], col: Color) {
    let (am, om) = ((from[0] + to[0]) * 0.5, (from[1] + to[1]) * 0.5);
    if !holds(p, park, am, om) {
        return;
    }
    let end = |q: [f64; 2], out: [f64; 2]| outline.iter().map(|c| v(p, park, q[0] + out[0] * c.0, q[1] + out[1] * c.0, z + c.1)).collect::<Vec<Vec3>>();
    let rings = vec![end(from, out0), end(to, out1)];
    p.b.mat = MAT_CONCRETE;
    loft(p.b, &rings, true, col);
}

// A dry nozzle: a turned foot of stone and a bronze pipe with its mouth.
pub fn nozzle(p: &mut Patch, park: &Park, a: f64, o: f64, z: f64) {
    if !holds(p, park, a, o) {
        return;
    }
    let pal = p.pal;
    let here = Here::new(p, park, a, o, z, [1.0, 0.0], [0.0, 1.0]);
    let b = &mut *p.b;
    b.mat = MAT_CONCRETE;
    here.lathe(b, 0.0, 0.0, &[(13.0, 0.0), (13.0, 12.0), (10.0, 15.0), (6.0, 17.0)], 8, pal.hex(0x8f897b));
    b.mat = MAT_ENAMEL;
    here.lathe(b, 0.0, 0.0, &[(3.2, 16.0), (2.6, 24.0), (4.2, 25.0), (4.6, 28.0), (2.8, 28.5), (2.2, 26.0)], 7, pal.hex(0x5e6a50));
    b.mat = MAT_PLAIN;
}

// Weed on the water: round leaves that float, or a tuft of blades that stands out of it.
pub fn weed(p: &mut Patch, park: &Park, a: f64, o: f64, z: f64, seed: u32) {
    if !holds(p, park, a, o) {
        return;
    }
    let pal = p.pal;
    let col = [pal.hex(0x5d7032), pal.hex(0x74823c), pal.hex(0x8a7c3e)][(seed % 3) as usize];
    let here = Here::new(p, park, a, o, z, [1.0, 0.0], [0.0, 1.0]);
    let b = &mut *p.b;
    b.mat = MAT_PLAIN;
    if seed % 5 < 3 {
        // a pad with a slit in it (a height for each colour)
        let r = 5.0 + 3.5 * jit(seed, 1).abs();
        let h = 0.6 + 0.5 * ((seed % 3) as f64);
        let turn = 3.0 * jit(seed, 2) as f32;
        let base = b.positions.len() as u32;
        b.add_vertex(here.at(0.0, 0.0, h));
        for i in 0..7 {
            let t = turn + (i as f32) * 0.92;
            b.add_vertex(here.at(r * (cos(t) as f64), r * (sin(t) as f64), h));
        }
        let under = here.at(0.0, 0.0, -50.0);
        for i in 1..7u32 {
            crate::shapes::tri_out(b, base, base + i, base + i + 1, under, col);
        }
    } else {
        for i in 0..5u32 {
            let t = ((i as f32) + (jit(seed, i + 3) as f32) * 0.5) * (TAU / 5.0);
            let (du, dw) = (cos(t) as f64, sin(t) as f64);
            let tall = 13.0 + 8.0 * jit(seed, i + 9).abs();
            let (l, r, tip) = (here.at(du * 2.0 - dw * 1.4, dw * 2.0 + du * 1.4, 0.0), here.at(du * 2.0 + dw * 1.4, dw * 2.0 - du * 1.4, 0.0), here.at(du * (tall * 0.55), dw * (tall * 0.55), tall));
            sheet(b, [l, r, tip, tip], col.scaled(if i % 2 == 0 { 1.0 } else { 0.85 }));
        }
    }
}
