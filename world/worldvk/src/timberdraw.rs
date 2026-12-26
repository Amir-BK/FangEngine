// timberdraw - how felled trees are drawn on the GPU (docs/design/destruction.md, "Trees"). A falling or lying tree is the shape it stood as,
// turned about its foot by grove.vert, so it is the same tree with the same leaves: groves.rs draws it with the standing ones. Here is what goes
// with that: where each one is this frame, the meshes made for one log alone (its stump, and the bark of a log with lengths missing), and as
// plain triangles the cut faces with their rings, the splinters, the notch of an axe and the boxes of a plain tree (worldlib's logdraw.rs).

use fang::batch::{Batch, MAT_PLAIN};
use fang::color::Color;
use fang::math::{atan2, cos, sin, Vec3, PI};
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_batch, Vertex};
use worldlib::eztree::{self, TreeMesh, Trunk, Vert, BARK_REACH, BIRCH};
use worldlib::game::Game;
use worldlib::grove::GroveTree;
use worldlib::logdraw;
use worldlib::logs::{Log, Notch};

use crate::groves::vertices;

const FAR: f32 = 100.0; // renderer units (about 300 m): beyond this from the camera no log is drawn
const NEAR: f32 = 16.0; // up to here a cut face has its rings, and a stump its splinters
const TWIGS: f32 = 8.0; // heights from the camera up to which the bark of a chopped log has every twig,
const BOUGHS: f32 = 22.0; // and then its larger branches
const BIRCH_LEAN: f32 = 0.15; // a birch leaning further than this has its marks laid on (grove.vert has the same)
const MARKED: f32 = 13.3; // and they are drawn this near (40 m)
const LIFT: f32 = 0.065; // game units they lie off the bark (2 mm)
const NEAR_BARK: f32 = 4.0; // heights from the camera up to which a whole log's bark has every twig (groves.rs has the same)

const WOOD: Color = Color { r: 206, g: 174, b: 126 };
const RING: Color = Color { r: 166, g: 128, b: 84 };
const HEART: Color = Color { r: 180, g: 138, b: 90 };
const EDGE: Color = Color { r: 108, g: 80, b: 52 };
const UNDER: Color = Color { r: 204, g: 168, b: 118 }; // the upper face of a notch
const CREASE: Color = Color { r: 84, g: 56, b: 34 };
const MARK: Color = Color { r: 68, g: 62, b: 54 };

// How one tree stands or lies this frame. `place` does what grove.vert does to a point of its shape.
#[derive(Clone, Copy)]
pub struct Pose {
    pub foot: Vec3,  // where the tree's own foot is (it moves as the tree falls), renderer units
    pub height: f32, // renderer units
    pub spread: f32,
    turned: (f32, f32), // cos and sin of its turn
    way: (f32, f32),    // the way it falls, x and z of the renderer
    lean: f32,
    drop: f32,         // how far its foot lies above the ground there
    slope: f32,        // of the ground along the way it falls
    pub form: [f32; 2], // the record's first two numbers for a felled one
    pub cut: u8,        // and the bytes (grove.vert): the cut's height, game units,
    pub widest: u8,     // the trunk's radius there,
    pub ground: u8,     // and the ground's slope
    pub plain: f32,     // 1 for a birch: its bark is drawn plain while it leans
}

impl Pose {
    // A standing tree with its foot at the point (x, y, z) of the world.
    fn stood(t: &GroveTree, x: f64, y: f64, z: f64, ox: f64, oy: f64) -> Pose {
        let a = (t.turn as f32) * (6.2831853 / 256.0);
        let foot = Vec3::new(((x - ox) * 0.01) as f32, (z * 0.01) as f32, ((y - oy) * 0.01) as f32);
        Pose { foot: foot, height: t.height * 0.01, spread: t.spread, turned: (cos(a), sin(a)), way: (1.0, 0.0), lean: 0.0, drop: 0.0, slope: 0.0, form: [0.0, 0.0], cut: 0, widest: 0, ground: 128, plain: 0.0 }
    }

    // The tree `t` as the log `l` leans now. `slope`: of the ground along the way it falls; `widest`: of the trunk at the cut, tree heights.
    fn felled(l: &Log, t: &GroveTree, slope: f32, widest: f32, ox: f64, oy: f64) -> Pose {
        let mut p = Pose::stood(t, l.x, l.y, t.h as f64, ox, oy);
        // (the way and the lean as the record can tell them, so that what is made here lies where the shader's leaves do)
        let turn = atan2(l.uy as f32, l.ux as f32) * (4096.0 / (2.0 * PI));
        let code = ((turn + 4096.5) as u32 % 4096) as f32;
        p.form[1] = code + ((l.lean() as f32) / PI).max(0.0).min(0.999);
        p.lean = (p.form[1] - code) * PI;
        let dir = code * (6.2831853 / 4096.0);
        p.way = (cos(dir), sin(dir));
        p.ground = (slope * 100.0 + 128.5).max(0.0).min(255.0) as u8;
        p.slope = ((p.ground as f32) - 128.0) * 0.01;
        p.cut = (l.cut + 0.5) as u8;
        p.plain = if t.species as usize == BIRCH { 1.0 } else { 0.0 };
        p.widest = (widest / BARK_REACH * 255.0 + 0.5).min(255.0) as u8;
        // where the foot has gone: the tree turns over the rim of its stump
        let (s, c) = (sin(p.lean) as f64, cos(p.lean) as f64);
        let cut = p.cut as f64;
        let along = l.r - l.r * c - cut * s;
        let up = cut - cut * c + l.r * s;
        let (x, y) = (l.x + (p.way.0 as f64) * along, l.y + (p.way.1 as f64) * along);
        p.foot = Vec3::new(((x - ox) * 0.01) as f32, ((t.h as f64 + up) * 0.01) as f32, ((y - oy) * 0.01) as f32);
        // what leans on something is not pressed onto the ground
        let flat = 0.5 * PI - atan2(p.slope, 1.0);
        let drop = ((t.h as f64 + up - l.z - (p.slope as f64) * along) * 0.01) as f32;
        let part = if (l.rest as f32) < flat - 0.2 { 0.999 } else { (drop * 0.5 + 0.5).max(0.0).min(0.998) };
        p.form[0] = (t.turn as f32) + part;
        p.drop = (p.form[0] - (t.turn as f32) - 0.5) * 2.0;
        p
    }

    // A direction of the upright shape, turned and tilted.
    fn turn(&self, v: Vec3) -> Vec3 {
        let (c, s) = self.turned;
        Vec3::new(v.x * c + v.z * s, v.y, -v.x * s + v.z * c)
    }

    fn tilt(&self, v: Vec3) -> Vec3 {
        let (s, c) = (sin(self.lean), cos(self.lean));
        let q = v.x * self.way.0 + v.z * self.way.1;
        let side = v.z * self.way.0 - v.x * self.way.1;
        let along = q * c + v.y * s;
        Vec3::new(self.way.0 * along - self.way.1 * side, v.y * c - q * s, self.way.1 * along + self.way.0 * side)
    }

    // A point of the shape (tree heights, upright, its foot at 0), where it is in the renderer's space.
    pub fn place(&self, v: Vec3) -> Vec3 {
        let p = self.turn(Vec3::new(v.x * self.spread, v.y, v.z * self.spread)) * self.height;
        if self.lean <= 0.0 {
            return self.foot + p;
        }
        let mut t = self.tilt(p);
        let began = (self.lean * 10.0).min(1.0);
        let along = t.x * self.way.0 + t.z * self.way.1;
        let ground = self.slope * along - self.drop;
        if t.y < ground {
            t.y += (ground + (ground - t.y) * 0.12 - t.y) * began;
        }
        self.foot + t
    }

    // A direction of the shape, turned and tilted with it.
    pub fn point_to(&self, n: Vec3) -> Vec3 {
        let p = self.turn(n);
        if self.lean <= 0.0 { p } else { self.tilt(p) }
    }
}

// One felled tree of the branching kind, in view or near enough to throw a shadow.
pub struct Shown {
    pub pose: Pose,  // its log
    pub stand: Pose, // and its stump: as the tree stood
    pub tree: GroveTree,
    pub runs: Vec<(u8, u8)>, // from and to of each run of lengths that are there, in 250ths of the tree's height
    pub stump: Option<(MeshId, u32)>,
    pub bark: Option<(MeshId, u32)>, // a log with lengths missing has a bark of its own
    index: usize,                    // of it in world.logs,
    made: usize,                     // and of what is made for it
    level: usize,                    // of the bark its meshes are made of
}

// What is made for one log, kept from frame to frame.
struct Made {
    x: f64,
    y: f64,
    slope: f32,
    stump: Option<(usize, MeshId, u32)>,     // its level of bark, the mesh and its vertices
    bark: Option<(usize, u16, MeshId, u32)>, // the same, and the lengths that are gone
    faces: Option<(u64, Option<MeshId>)>,    // its cut faces, splinters and marks, as seen from the tree's foot, and what they were made for (asks)
}

pub struct Timber {
    pub shown: Vec<Shown>,
    made: Vec<Made>,
    pub shapes: Vec<(u8, u8, TreeMesh)>, // of the trees, by species and variant; without leaves
    notches: Option<MeshId>, // of the trees that stand
    key: (u64, i64, i64),    // and what they were made for
    verts: Vec<Vertex>,
    timing: bool, // FANG_VK_TIMING=1: says where each felled tree is, the first time it is drawn
}

// The ring of the trunk at height `y`: the points where the faces between two of its cross sections, halved as tube() halves them, pass it.
fn ring_at(trunk: &Trunk, y: f32) -> Vec<Vec3> {
    let mut out = Vec::new();
    let n = trunk.rings.len();
    if n < 2 {
        return out;
    }
    let mut i = 0;
    while i + 2 < n && trunk.rings[i + 1].p.y < y {
        i += 1;
    }
    let (p, q) = (trunk.rings[i], trunk.rings[i + 1]);
    let (pv, qv) = (p.d.cross(p.u), q.d.cross(q.u));
    let at = |k: usize, top: bool| -> Vec3 {
        let a = 2.0 * PI * ((k % trunk.sides) as f32) / (trunk.sides as f32);
        if top { q.p + (q.u * cos(a) + qv * sin(a)).normalized() * q.r } else { p.p + (p.u * cos(a) + pv * sin(a)).normalized() * p.r }
    };
    let cross = |a: Vec3, b: Vec3| -> Vec3 {
        let t = if (b.y - a.y).abs() < 1.0e-6 { 0.0 } else { ((y - a.y) / (b.y - a.y)).max(0.0).min(1.0) };
        let mut c = a.lerp(b, t);
        c.y = y;
        c
    };
    for k in 0..trunk.sides {
        out.push(cross(at(k, false), at(k, true)));
        out.push(cross(at(k, false), at(k + 1, true)));
    }
    out
}

fn middle(ring: &Vec<Vec3>) -> Vec3 {
    let mut sum = Vec3::ZERO;
    for p in ring.iter() {
        sum = sum + *p;
    }
    sum * (1.0 / (ring.len().max(1) as f32))
}

// One corner of a plain triangle.
fn corner(p: Vec3, n: Vec3, c: Color) -> Vertex {
    let mut v = Vertex::new(p, n, c);
    v.normal[3] = MAT_PLAIN as i8;
    v
}

// A triangle of one colour that faces the way `n`.
fn triangle(out: &mut Vec<Vertex>, a: Vec3, b: Vec3, c: Vec3, n: Vec3, col: Color) {
    let (b, c) = if (b - a).cross(c - a).dot(n) < 0.0 { (c, b) } else { (b, c) };
    out.push(corner(a, n, col));
    out.push(corner(b, n, col));
    out.push(corner(c, n, col));
}

// The cut through the trunk at height `y` of the shape, seen from above it (`up` 1) or from below (-1), with its rings if `near`.
fn face(out: &mut Vec<Vertex>, pose: &Pose, trunk: &Trunk, y: f32, up: f32, near: bool) {
    let unit = 0.01 / pose.height; // one game unit, in tree heights
    let ring = ring_at(trunk, y);
    if ring.is_empty() {
        return;
    }
    let mid = middle(&ring);
    let n = ring.len();
    // a little uneven, and never below the plane: each spoke stands out by its own amount
    let bumps: [f32; 5] = [0.0, 0.9, 0.35, 1.3, 0.6];
    let at = |k: usize, share: f32| -> Vec3 {
        let p = mid.lerp(ring[k % n], share);
        // (the rim lies in the plane, and the middle is one point, whichever spoke asks)
        let lift = 0.4 + if share > 0.99 { 0.0 } else if share < 0.01 { bumps[1] } else { bumps[(k % n + (share * 9.0) as usize) % 5] };
        pose.place(Vec3::new(p.x, y + up * lift * unit, p.z))
    };
    let normal = pose.point_to(Vec3::new(0.0, up, 0.0));
    let shares: [f32; 7] = [1.0, 0.90, 0.72, 0.60, 0.40, 0.30, 0.0];
    let cols: [Color; 6] = [EDGE, WOOD, RING, WOOD, RING, HEART];
    let plain_shares: [f32; 3] = [1.0, 0.88, 0.0];
    let plain_cols: [Color; 2] = [EDGE, WOOD];
    let bands = if near { 6 } else { 2 };
    for b in 0..bands {
        let (out_, in_) = if near { (shares[b], shares[b + 1]) } else { (plain_shares[b], plain_shares[b + 1]) };
        let col = if near { cols[b] } else { plain_cols[b] };
        for k in 0..n {
            triangle(out, at(k, out_), at(k + 1, out_), at(k + 1, in_), normal, col);
            if in_ > 0.0 {
                triangle(out, at(k, out_), at(k + 1, in_), at(k, in_), normal, col);
            }
        }
    }
}

// What stayed standing on the stump's rim where the last of the trunk broke, on the side it fell to.
fn splinters(out: &mut Vec<Vertex>, pose: &Pose, trunk: &Trunk, y: f32, way: (f32, f32)) {
    let unit = 0.01 / pose.height;
    let ring = ring_at(trunk, y);
    if ring.is_empty() {
        return;
    }
    let mid = middle(&ring);
    let n = ring.len();
    let tall: [f32; 4] = [4.5, 7.0, 3.0, 5.5];
    for k in 0..n {
        let (a, b) = (ring[k], ring[(k + 1) % n]);
        let out_ = pose.point_to((a + b) * 0.5 - mid);
        let far = (out_.x * out_.x + out_.z * out_.z).sqrt().max(1.0e-6);
        if (out_.x * way.0 + out_.z * way.1) / far < 0.55 {
            continue;
        }
        let in_a = mid.lerp(a, 0.90);
        let in_b = mid.lerp(b, 0.90);
        let mut tip = mid.lerp(a.lerp(b, 0.3), 0.86);
        tip.y = y + tall[k % 4] * unit;
        let (p, q, r) = (pose.place(in_a), pose.place(in_b), pose.place(tip));
        let normal = out_ * (1.0 / out_.length().max(1.0e-6));
        triangle(out, p, q, r, normal, WOOD);
        triangle(out, p, q, r, normal * -1.0, HEART);
    }
}

// The point of the trunk's bark at the height `y` of the shape, the way `angle` from its middle, `lift` game units out of it.
fn skin(pose: &Pose, trunk: &Trunk, angle: f32, y: f32, lift: f32) -> Vec3 {
    let ring = ring_at(trunk, y);
    let mid = middle(&ring);
    let dir = (cos(angle), sin(angle));
    let mut far = 0.0f32;
    for k in 0..ring.len() {
        let (p, q) = (ring[k] - mid, ring[(k + 1) % ring.len()] - mid);
        let (ex, ez) = (q.x - p.x, q.z - p.z);
        let den = dir.0 * ez - dir.1 * ex;
        if den.abs() < 1.0e-9 {
            continue;
        }
        let along = (p.x * ez - p.z * ex) / den;
        let share = (p.x * dir.1 - p.z * dir.0) / den;
        if along > 0.0 && share > -0.001 && share < 1.001 {
            far = far.max(along);
        }
    }
    let out_ = far + lift * 0.01 / (pose.height * pose.spread);
    pose.place(Vec3::new(mid.x + dir.0 * out_, y, mid.z + dir.1 * out_))
}

// The next of a run of numbers from 0 to 1.
fn chance(state: &mut u32) -> f32 {
    *state = state.wrapping_add(0x9e37_79b9);
    let mut h = *state;
    h = (h ^ (h >> 16)).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
    ((h ^ (h >> 16)) >> 8) as f32 / 16777216.0
}

// One of a birch's marks, at the height `y` of the shape and about the angle `turn`: a thin lens `wide` radians round, `thick` game units
// along the trunk at its middle and pointed at the ends. Its corners are on the trunk's own faces, `LIFT` off the bark, and there is one
// wherever a face ends, so that nothing floats over an edge or cuts into one.
fn mark(out: &mut Vec<Vertex>, pose: &Pose, trunk: &Trunk, turn: f32, y: f32, wide: f32, thick: f32) {
    let unit = 0.01 / pose.height;
    let ring = ring_at(trunk, y);
    if ring.is_empty() {
        return;
    }
    let mid = middle(&ring);
    let half = wide * 0.5;
    let mut at: Vec<f32> = vec![-half, half];
    for p in ring.iter() {
        let mut a = atan2(p.z - mid.z, p.x - mid.x) - turn;
        while a > PI {
            a -= 2.0 * PI;
        }
        while a < -PI {
            a += 2.0 * PI;
        }
        if a > -half + 0.03 && a < half - 0.03 {
            let mut i = 0;
            while i < at.len() && at[i] < a {
                i += 1;
            }
            at.insert(i, a);
        }
    }
    // (a trunk near its top is too thin to have them)
    if (ring[0] - mid).length() < 2.5 * unit {
        return;
    }
    // half its width along the trunk at the angle `a`: full for most of the way, and nothing at the ends
    let thin = |a: f32| -> f32 {
        let s = (a / half) * (a / half);
        0.5 * thick * unit * ((1.0 - s) * (1.0 + 0.5 * s)).max(0.0)
    };
    for i in 0..(at.len() - 1) {
        let (a0, a1) = (at[i], at[i + 1]);
        let p = skin(pose, trunk, turn + a0, y - thin(a0), LIFT);
        let q = skin(pose, trunk, turn + a1, y - thin(a1), LIFT);
        let r = skin(pose, trunk, turn + a1, y + thin(a1), LIFT);
        let t = skin(pose, trunk, turn + a0, y + thin(a0), LIFT);
        let way = turn + (a0 + a1) * 0.5;
        let n = pose.point_to(Vec3::new(cos(way), 0.0, sin(way))).normalized();
        triangle(out, p, q, r, n, MARK);
        triangle(out, p, r, t, n, MARK);
    }
}

// The dark marks round a birch's trunk between the heights `low` and `high` of its shape, as a standing one has them: a few at about one
// height, then 20 to 40 cm with hardly any. Of the tree's own `seed`, so the same on every frame.
fn marks(out: &mut Vec<Vertex>, pose: &Pose, trunk: &Trunk, seed: u32, low: f32, high: f32) {
    let unit = 0.01 / pose.height;
    let mut state = seed;
    let mut y = 4.0f32; // game units up the shape
    while y * unit < 0.74 {
        let many = 2 + (chance(&mut state) * 3.0) as usize;
        let gap = 6.5 + 5.0 * chance(&mut state);
        let lone = chance(&mut state) < 0.6;
        let first = chance(&mut state) * 2.0 * PI;
        for k in 0..(many + if lone { 1 } else { 0 }) {
            let stray = chance(&mut state);
            let turn = first + 2.4 * (k as f32) + 0.6 * stray;
            let up = if k < many { y + 2.4 * (chance(&mut state) - 0.5) } else { y + gap * (0.3 + 0.4 * chance(&mut state)) };
            let wide = 0.7 + 0.52 * chance(&mut state);
            let thick = 1.0 + 0.4 * chance(&mut state);
            let at = up * unit;
            if at - thick * unit > low && at + thick * unit < high {
                mark(out, pose, trunk, turn, at, wide, thick);
            }
        }
        y += gap;
    }
}

// The notch of an axe: a lens of bare wood just outside the bark on the side the blows came from, its two faces meeting in a crease,
// wider, taller and darker inside the deeper it goes.
fn notch(out: &mut Vec<Vertex>, pose: &Pose, trunk: &Trunk, n: &Notch) {
    let unit = 0.01 / pose.height;
    let y = (n.up as f32) * unit;
    let ring = ring_at(trunk, y);
    if ring.is_empty() {
        return;
    }
    let deep = (1.0 - n.left as f32).max(0.05).min(1.0) * 0.9; // of the radius
    // the half of the trunk's round that shows the wood at this depth
    let reach = 1.0 - deep;
    let half = atan2((1.0 - reach * reach).max(0.0).sqrt(), reach);
    let radius = (n.r as f32) * unit;
    let tall = radius * (0.35 + 1.1 * deep); // of the upper and the lower face together
    // where the blows came from, in the shape's own frame
    let (c, s) = pose.turned;
    let (fx, fz) = (-(n.ux as f32), -(n.uy as f32));
    let toward = atan2(fx * s + fz * c, fx * c - fz * s);
    // a point of the bark at the angle `a` from there, `dy` above the middle of the notch, `lift` game units out of it
    let at_bark = |a: f32, dy: f32, lift: f32| -> Vec3 { skin(pose, trunk, toward + a, y + dy, lift) };
    let normal = |a: f32, up: f32| -> Vec3 { pose.point_to(Vec3::new(cos(toward + a), up, sin(toward + a))).normalized() };
    const STEPS: usize = 8;
    // the heights (shares of `tall`) of the lower rim, the crease and the upper rim at the middle of the lens
    for i in 0..STEPS {
        let a0 = half * (2.0 * (i as f32) / (STEPS as f32) - 1.0);
        let a1 = half * (2.0 * ((i + 1) as f32) / (STEPS as f32) - 1.0);
        let open = |a: f32| -> f32 {
            let s = (a / half) * (a / half);
            ((1.0 - s) * (1.0 + 0.6 * s)).max(0.0)
        };
        let (o0, o1) = (open(a0), open(a1));
        // from the bottom: a rim, the lower face, the crease, the upper face, a rim
        let at: [f32; 6] = [-0.42, -0.34, -0.03, 0.04, 0.50, 0.60];
        let cols: [Color; 5] = [EDGE, WOOD, CREASE, UNDER, EDGE];
        let ups: [f32; 5] = [0.3, 0.9, 0.0, -0.15, -0.1];
        for b in 0..5 {
            let lift = if b == 0 || b == 4 { 0.5 } else { 0.8 };
            let p = at_bark(a0, tall * at[b] * o0, lift);
            let q = at_bark(a1, tall * at[b] * o1, lift);
            let r = at_bark(a1, tall * at[b + 1] * o1, lift);
            let t = at_bark(a0, tall * at[b + 1] * o0, lift);
            let n = normal((a0 + a1) * 0.5, ups[b]);
            let flat = normal((a0 + a1) * 0.5, 0.0);
            let (first, second) = if (q - p).cross(r - p).dot(flat) >= 0.0 { ((q, r), (r, t)) } else { ((r, q), (t, r)) };
            out.push(corner(p, n, cols[b]));
            out.push(corner(first.0, n, cols[b]));
            out.push(corner(first.1, n, cols[b]));
            out.push(corner(p, n, cols[b]));
            out.push(corner(second.0, n, cols[b]));
            out.push(corner(second.1, n, cols[b]));
        }
    }
}

// The corner a share `t` of the way from a to b.
fn between(a: &Vert, b: &Vert, t: f32) -> Vert {
    let mix = |p: u8, q: u8| -> u8 { ((p as f32) + ((q as f32) - (p as f32)) * t + 0.5) as u8 };
    let c = [mix(a.color[0], b.color[0]), mix(a.color[1], b.color[1]), mix(a.color[2], b.color[2]), mix(a.color[3], b.color[3])];
    Vert { pos: a.pos.lerp(b.pos, t), normal: a.normal.lerp(b.normal, t), color: c, mat: a.mat }
}

// Of a polygon the part above the level `y`, or with `below` the part under it.
fn clipped(poly: &Vec<Vert>, y: f32, below: bool) -> Vec<Vert> {
    let mut out = Vec::new();
    let sign = if below { -1.0 } else { 1.0 };
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let (da, db) = ((a.pos.y - y) * sign, (b.pos.y - y) * sign);
        if da >= 0.0 {
            out.push(a);
        }
        if (da >= 0.0) != (db >= 0.0) {
            out.push(between(&a, &b, da / (da - db)));
        }
    }
    out
}

// The triangles of `from` between the levels `low` and `high`, onto `out`.
fn slice(from: &[Vert], low: f32, high: f32, out: &mut Vec<Vert>) {
    for k in 0..(from.len() / 3) {
        let t = &from[k * 3..k * 3 + 3];
        let (a, b) = (t[0].pos.y.min(t[1].pos.y).min(t[2].pos.y), t[0].pos.y.max(t[1].pos.y).max(t[2].pos.y));
        if b <= low || a >= high {
            continue;
        }
        if a >= low && b <= high {
            out.push(t[0]);
            out.push(t[1]);
            out.push(t[2]);
            continue;
        }
        let poly: Vec<Vert> = vec![t[0], t[1], t[2]];
        let part = clipped(&clipped(&poly, low, false), high, true);
        for i in 2..part.len() {
            out.push(part[0]);
            out.push(part[i - 1]);
            out.push(part[i]);
        }
    }
}

// The runs of lengths that are there, as distances along the log from the cut.
fn runs(l: &Log) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for k in 0..l.n {
        if !l.has(k) {
            continue;
        }
        let (a, b) = l.ends(k);
        if k > 0 && l.has(k - 1) {
            let last = out.len() - 1;
            out[last].1 = b;
        } else {
            out.push((a, b));
        }
    }
    out
}

// The ground's rise a unit of the way along the way it falls, from the ground under where it will lie.
fn slope_under(game: &Game, l: &Log) -> f32 {
    let mut sum = 0.0;
    for k in 1..5 {
        let d = l.high * 0.22 * (k as f64);
        sum += (game.world.footing(l.x + l.ux * d, l.y + l.uy * d) - l.z) / d;
    }
    (sum * 0.25).max(-1.2).min(1.2) as f32
}

impl Timber {
    pub fn new() -> Timber {
        let timing = match std::env::var("FANG_VK_TIMING") {
            Ok(v) => v == "1",
            Err(_) => false,
        };
        Timber { shown: Vec::new(), made: Vec::new(), shapes: Vec::new(), notches: None, key: (0, 0, 0), verts: Vec::new(), timing: timing }
    }

    fn shape(&mut self, species: u8, variant: u8) -> usize {
        for i in 0..self.shapes.len() {
            if self.shapes[i].0 == species && self.shapes[i].1 == variant {
                return i;
            }
        }
        self.shapes.push((species, variant, eztree::tree(species as usize, variant as usize)));
        self.shapes.len() - 1
    }

    fn upload(&mut self, gpu: &mut Gpu, verts: &Vec<Vert>) -> Option<(MeshId, u32)> {
        if verts.is_empty() {
            return None;
        }
        vertices(verts, &mut self.verts);
        match gpu.upload_mesh(&self.verts) {
            Ok(m) => Some((m, self.verts.len() as u32)),
            Err(_) => None,
        }
    }

    // Where the felled trees are this frame, and the meshes that are needed for them: every stump at once, at most one chopped log's bark.
    pub fn prepare(&mut self, gpu: &mut Gpu, game: &Game) {
        self.shown.clear();
        let logs = &game.world.logs.list;
        let mut i = 0;
        while i < self.made.len() {
            if logs.iter().any(|l| l.x == self.made[i].x && l.y == self.made[i].y) {
                i += 1;
                continue;
            }
            let m = self.made.remove(i);
            if let Some((_, id, _)) = m.stump {
                gpu.release_mesh(id);
            }
            if let Some((_, _, id, _)) = m.bark {
                gpu.release_mesh(id);
            }
            if let Some((_, Some(id))) = m.faces {
                gpu.release_mesh(id);
            }
        }
        if !game.world.logs.any() || !gpu.look_on() {
            return;
        }
        let eye = game.cam_pos;
        let mut may_make = true;
        for index in 0..game.world.logs.list.len() {
            let l = game.world.logs.list[index];
            let tree = match l.tree {
                Some(t) => t,
                None => continue,
            };
            let mid = l.point(l.high * 0.5);
            let off = Vec3::new(((mid[0] - game.ox) * 0.01) as f32, (mid[2] * 0.01) as f32, ((mid[1] - game.oy) * 0.01) as f32) - eye;
            if off.length() > FAR {
                continue;
            }
            let k = match self.made.iter().position(|m| m.x == l.x && m.y == l.y) {
                Some(k) => k,
                None => {
                    let slope = slope_under(game, &l);
                    if self.timing {
                        eprintln!("worldvk: timber: kind {} at {:.0} {:.0}, ground {:.0}, slope {:.2}, lean {:.2}, {:.0} long, cut at {:.0}", tree.species, l.x, l.y, l.z, slope, l.rest, l.high, l.cut);
                    }
                    self.made.push(Made { x: l.x, y: l.y, slope: slope, stump: None, bark: None, faces: None });
                    self.made.len() - 1
                }
            };
            let away = off.length() / (tree.height * 0.01);
            // (a whole log's bark is the shared shape's, which changes where a standing tree's does)
            let finest = if l.gone != 0 { TWIGS } else { NEAR_BARK };
            let level = if away < finest { 0 } else if away < BOUGHS { 1 } else { 2 };
            let s = self.shape(tree.species, tree.variant);
            // the trunk at the cut, and how far from the shape's middle it may be there
            let at_cut = ring_at(&self.shapes[s].2.trunk[0], (l.cut as f32) / tree.height);
            let mut widest = 0.0f32;
            for p in at_cut.iter() {
                widest = widest.max((p.x * p.x + p.z * p.z).sqrt());
            }
            let pose = Pose::felled(&l, &tree, self.made[k].slope, widest, game.ox, game.oy);
            let stand = Pose::stood(&tree, l.x, l.y, tree.h as f64, game.ox, game.oy);
            let cut = (pose.cut as f32) / tree.height;
            let have = match self.made[k].stump {
                Some((was, _, _)) => was == level,
                None => false,
            };
            if !have {
                if let Some((_, id, _)) = self.made[k].stump.take() {
                    gpu.release_mesh(id);
                }
                let mut verts: Vec<Vert> = Vec::new();
                let shape = &self.shapes[s].2;
                let trunk = &shape.trunk[level];
                slice(&shape.bark[level][trunk.first..trunk.first + trunk.count], -1.0, cut, &mut verts);
                if let Some((id, n)) = self.upload(gpu, &verts) {
                    self.made[k].stump = Some((level, id, n));
                }
            }
            let parts = runs(&l);
            let there = match self.made[k].bark {
                Some((was, gone, _, _)) => was == level && gone == l.gone,
                None => false,
            };
            if l.gone != 0 && !parts.is_empty() && !there && may_make {
                may_make = false;
                if let Some((_, _, id, _)) = self.made[k].bark.take() {
                    gpu.release_mesh(id);
                }
                let mut verts: Vec<Vert> = Vec::new();
                for r in parts.iter() {
                    let low = cut + (r.0 as f32) / tree.height;
                    let high = if r.1 >= l.high - 0.5 { 2.0 } else { cut + (r.1 as f32) / tree.height };
                    slice(&self.shapes[s].2.bark[level], low, high, &mut verts);
                }
                if let Some((id, n)) = self.upload(gpu, &verts) {
                    self.made[k].bark = Some((level, l.gone, id, n));
                }
            }
            let code = |h: f64| -> u8 { (((l.cut + h) / (tree.height as f64)) * 250.0 + 0.5).max(0.0).min(255.0) as u8 };
            let mut codes = Vec::new();
            for r in parts.iter() {
                codes.push((if r.0 < 0.5 { 0 } else { code(r.0) }, if r.1 >= l.high - 0.5 { 255 } else { code(r.1) }));
            }
            let stump = self.made[k].stump.map(|m| (m.1, m.2));
            let bark = match self.made[k].bark {
                Some((_, _, id, n)) if l.gone != 0 => Some((id, n)),
                _ => None,
            };
            self.shown.push(Shown { pose: pose, stand: stand, tree: tree, runs: codes, stump: stump, bark: bark, index: index, made: k, level: level });
        }
    }

    // Whether the felled tree `s` is a birch that leans and is near enough for its marks.
    fn marked(game: &Game, s: &Shown) -> bool {
        s.tree.species as usize == BIRCH && s.pose.lean > BIRCH_LEAN && [0.05f32, 0.25, 0.5].iter().any(|y| (s.pose.place(Vec3::new(0.0, *y, 0.0)) - game.cam_pos).length() < MARKED)
    }

    // Which of the stump and the cut ends of `s` are near enough to have rings and splinters (a bit each, as `ends` asks).
    fn close(game: &Game, s: &Shown) -> u64 {
        let l = game.world.logs.list[s.index];
        let cut = (s.pose.cut as f32) / s.tree.height;
        let near = |p: Vec3| -> u64 { if (p - game.cam_pos).length() < NEAR { 1 } else { 0 } };
        let mut bits = near(s.stand.foot);
        for r in runs(&l).iter() {
            bits = bits * 4 + near(s.pose.place(Vec3::new(0.0, cut + (r.0 as f32) / s.tree.height, 0.0))) * 2 + near(s.pose.place(Vec3::new(0.0, cut + (r.1 as f32) / s.tree.height, 0.0)));
        }
        bits
    }

    // What the cut faces, splinters and marks of `s` depend on once it lies still.
    fn asks(game: &Game, s: &Shown) -> u64 {
        let l = &game.world.logs.list[s.index];
        let mut sum: u64 = 0xcbf2_9ce4_8422_2325;
        for v in [l.rest.to_bits(), l.gone as u64, s.level as u64 * 2 + if Timber::marked(game, s) { 1 } else { 0 }, Timber::close(game, s)].iter() {
            sum = (sum ^ *v).wrapping_mul(0x0100_0000_01b3);
        }
        sum
    }

    // The cut faces, splinters and birch marks of the felled tree `s`, as plain triangles, seen from `origin`.
    fn ends(&self, out: &mut Vec<Vertex>, game: &Game, s: &Shown, origin: Vec3) {
        let l = game.world.logs.list[s.index];
        let (mut pose, mut stand) = (s.pose, s.stand);
        pose.foot = pose.foot - origin;
        stand.foot = stand.foot - origin;
        let trunk = match self.shapes.iter().find(|x| x.0 == s.tree.species && x.1 == s.tree.variant) {
            Some(x) => &x.2.trunk[s.level],
            None => return,
        };
        let eye = game.cam_pos;
        let cut = (s.pose.cut as f32) / s.tree.height;
        let near = (s.stand.foot - eye).length() < NEAR;
        face(out, &stand, trunk, cut, 1.0, near);
        if near {
            splinters(out, &stand, trunk, cut, (l.ux as f32, l.uy as f32));
        }
        let marked = Timber::marked(game, s);
        let bits = l.x.to_bits().wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ l.y.to_bits();
        let seed = ((bits >> 32) ^ bits) as u32;
        for r in runs(&l).iter() {
            let low = cut + (r.0 as f32) / s.tree.height;
            if marked {
                let high = if r.1 < l.high - 0.5 { cut + (r.1 as f32) / s.tree.height } else { 1.0 };
                marks(out, &pose, trunk, seed, low, high);
            }
            let near = (s.pose.place(Vec3::new(0.0, low, 0.0)) - eye).length() < NEAR;
            face(out, &pose, trunk, low, -1.0, near);
            if r.1 < l.high - 0.5 {
                let high = cut + (r.1 as f32) / s.tree.height;
                let near = (s.pose.place(Vec3::new(0.0, high, 0.0)) - eye).length() < NEAR;
                face(out, &pose, trunk, high, 1.0, near);
            }
        }
    }

    // What is drawn as plain triangles: the notches in trees that stand (kept while there is no blow more), each felled tree's cut faces, splinters
    // and marks (kept once it lies still), and the trees of the plain look.
    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game) {
        let notches = match &game.survival {
            Some(s) => s.notches(),
            None => Vec::new(),
        };
        let mut sum: u64 = 0xcbf2_9ce4_8422_2325;
        for n in notches.iter() {
            for v in [n.x.to_bits(), n.y.to_bits(), n.left.to_bits()].iter() {
                sum = (sum ^ *v).wrapping_mul(0x0100_0000_01b3);
            }
        }
        let key = (sum, game.ccx as i64, game.ccy as i64);
        if notches.is_empty() || self.key != key {
            if let Some(m) = self.notches.take() {
                gpu.release_mesh(m);
            }
        }
        if !game.world.logs.any() && notches.is_empty() {
            return;
        }
        if self.notches.is_none() && !notches.is_empty() {
            let mut out: Vec<Vertex> = Vec::new();
            for n in notches.iter() {
                if game.world.logs.list.iter().any(|l| l.x == n.x && l.y == n.y) {
                    continue;
                }
                let (dx, dy) = (n.x - game.cam.x, n.y - game.cam.y);
                if dx * dx + dy * dy > (FAR as f64 * 100.0) * (FAR as f64 * 100.0) {
                    continue;
                }
                if let Some(t) = game.world.grown_at(n.x, n.y) {
                    let s = self.shape(t.species, t.variant);
                    let pose = Pose::stood(&t, n.x, n.y, t.h as f64, game.ox, game.oy);
                    notch(&mut out, &pose, &self.shapes[s].2.trunk[0], n);
                }
            }
            if !out.is_empty() {
                if let Ok(m) = gpu.upload_mesh(&out) {
                    self.notches = Some(m);
                    self.key = key;
                }
            }
        }
        if let Some(m) = self.notches {
            gpu.draw_mesh(m, Vec3::ZERO);
        }
        let mut moving: Vec<Vertex> = Vec::new();
        for i in 0..self.shown.len() {
            let l = game.world.logs.list[self.shown[i].index];
            if !l.still() {
                self.ends(&mut moving, game, &self.shown[i], Vec3::ZERO);
                continue;
            }
            let k = self.shown[i].made;
            let origin = Vec3::new(((l.x - game.ox) * 0.01) as f32, 0.0, ((l.y - game.oy) * 0.01) as f32);
            let asks = Timber::asks(game, &self.shown[i]);
            let have = match self.made[k].faces {
                Some((was, _)) => was == asks,
                None => false,
            };
            if !have {
                if let Some((_, Some(id))) = self.made[k].faces.take() {
                    gpu.release_mesh(id);
                }
                let mut out: Vec<Vertex> = Vec::new();
                self.ends(&mut out, game, &self.shown[i], origin);
                let mesh = if out.is_empty() { None } else { gpu.upload_mesh(&out).ok() };
                self.made[k].faces = Some((asks, mesh));
            }
            if let Some((_, Some(id))) = self.made[k].faces {
                gpu.draw_mesh(id, origin);
            }
        }
        let mut plain = Batch::new();
        game.world.draw_logs(game.cam.x, game.cam.y, game.ox, game.oy, &mut plain);
        for n in notches.iter() {
            if game.world.grown_at(n.x, n.y).is_none() {
                logdraw::notch(n, game.world.footing(n.x, n.y), game.ox, game.oy, &mut plain);
            }
        }
        if plain.triangle_count() > 0 {
            push_batch(&plain, &mut moving);
        }
        if !moving.is_empty() {
            gpu.draw_dynamic(&moving);
        }
    }
}
