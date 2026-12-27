// timberdraw - how felled trees are drawn on the GPU (docs/design/destruction.md, "Trees"). A falling or lying tree is the shape it stood as,
// turned about its foot by grove.vert, so it is the same tree with the same leaves: groves.rs draws it with the standing ones. Here is what goes
// with that: where each one is this frame, the meshes made for one log alone (its stump, and the bark of a log with lengths missing or of a part
// of a tree that broke), and as plain triangles the cut faces with their rings, the splinters, the torn ends where a trunk broke, the notch of an
// axe and the boxes of a plain tree (worldlib's logdraw.rs).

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
use worldlib::skydive;

use crate::groves::vertices;
use crate::trees::sight;

const FAR: f32 = 100.0; // renderer units (about 300 m): beyond this from the camera no log is drawn (through a scope: beyond what looks as far)
const NEAR: f32 = 16.0; // up to here a cut face has its rings, and a stump its splinters
const TWIGS: f32 = 8.0; // heights from the camera up to which the bark of a chopped log has every twig,
const BOUGHS: f32 = 22.0; // and then its larger branches
const BIRCH_LEAN: f32 = 0.15; // a birch leaning further than this has its marks laid on (grove.vert has the same)
const MARKED: f32 = 13.3; // and they are drawn this near (40 m)
const LIFT: f32 = 0.065; // game units they lie off the bark (2 mm)
const NEAR_BARK: f32 = 4.0; // heights from the camera up to which a whole log's bark has every twig (groves.rs has the same)
const COARSE_BARK: usize = 2; // the level of bark that is quick to make
const HANGS_DRAWN: f64 = 2.45; // a part that hangs more steeply is drawn so: the record's ground cannot be laid below one that points further down
const RESTS: f64 = 24.0; // game units from the lower side of a trunk down to what it lies on, boughs between them
const LONGEST: f32 = 40.0; // game units: the longest splinter where a trunk broke

const WOOD: Color = Color { r: 206, g: 174, b: 126 };
const RING: Color = Color { r: 166, g: 128, b: 84 };
const HEART: Color = Color { r: 180, g: 138, b: 90 };
const PALE: Color = Color { r: 224, g: 196, b: 148 }; // wood that has just been torn open
const EDGE: Color = Color { r: 108, g: 80, b: 52 };
const UNDER: Color = Color { r: 204, g: 168, b: 118 }; // the upper face of a notch
const CREASE: Color = Color { r: 84, g: 56, b: 34 };
const MARK: Color = Color { r: 68, g: 62, b: 54 };
const CHAR: Color = Color { r: 36, g: 30, b: 26 }; // the bark of one that has burnt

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

    // The tree `t` as the log `l` leans now. `slope`: of the ground along the way it falls (of the part on the stump); `widest`: of the trunk at the
    // cut, tree heights; `under`: what a part that broke off is pressed onto.
    fn felled(l: &Log, t: &GroveTree, slope: f32, widest: f32, under: Option<Plane>, ox: f64, oy: f64) -> Pose {
        let mut p = Pose::stood(t, l.x, l.y, t.h as f64, ox, oy);
        let (rim, way, mut lean) = l.stance();
        if l.part > 0 {
            lean = lean.min(HANGS_DRAWN);
        }
        // (the way and the lean as the record can tell them, so that what is made here lies where the shader's leaves do)
        let turn = atan2(way.1 as f32, way.0 as f32) * (4096.0 / (2.0 * PI));
        let code = ((turn + 4096.5) as u32 % 4096) as f32;
        p.form[1] = code + ((lean as f32) / PI).max(0.0).min(0.999);
        p.lean = (p.form[1] - code) * PI;
        let dir = code * (6.2831853 / 4096.0);
        p.way = (cos(dir), sin(dir));
        p.cut = (l.cut + 0.5) as u8;
        p.plain = if t.species as usize == BIRCH { 1.0 } else { 0.0 };
        p.widest = (widest / BARK_REACH * 255.0 + 0.5).min(255.0) as u8;
        let (s, c) = (sin(p.lean) as f64, cos(p.lean) as f64);
        let cut = p.cut as f64;
        if l.part > 0 {
            p.place_part(l, t, under, (rim, way, lean), ox, oy);
            return p;
        }
        p.ground = (slope * 100.0 + 128.5).max(0.0).min(255.0) as u8;
        p.slope = ((p.ground as f32) - 128.0) * 0.01;
        // where the foot has gone: the tree turns over the rim of its stump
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

    // The foot and the pressing of a part that broke off: the foot is where the shape's lies on the part's line, which may be far from the part.
    fn place_part(&mut self, l: &Log, t: &GroveTree, under: Option<Plane>, stance: ([f64; 3], (f64, f64), f64), ox: f64, oy: f64) {
        let (rim, way, lean) = stance;
        // What rounding the way and the lean moves the part on the stump by is put into this one too, so that nothing jumps where they part.
        let moved = |w: (f64, f64), s: f64, c: f64, cut: f64| -> [f64; 3] {
            let along = l.r - l.r * c - cut * s;
            [w.0 * along, w.1 * along, cut - cut * c + l.r * s]
        };
        let exact = l.line(rim, way, lean).point(-l.cut);
        let drawn = moved((self.way.0 as f64, self.way.1 as f64), sin(self.lean) as f64, cos(self.lean) as f64, self.cut as f64);
        let meant = moved(way, sin(lean as f32) as f64, cos(lean as f32) as f64, l.cut);
        let x = exact[0] + drawn[0] - meant[0];
        let y = exact[1] + drawn[1] - meant[1];
        let z = exact[2] + drawn[2] - meant[2] + (t.h as f64 - l.z);
        self.foot = Vec3::new(((x - ox) * 0.01) as f32, (z * 0.01) as f32, ((y - oy) * 0.01) as f32);
        // How far the foot is above what the part is pressed onto. The record holds 1 either way: a part that is higher than that is in the air,
        // and it, like one that hangs or only leans on an edge, has the plane laid as far below it as the record can.
        let (mut ground, mut part) = (0u8, 0.998f32);
        if let Some(q) = under {
            let along = (x - q.x) * q.ux + (y - q.y) * q.uy;
            let above = ((z - q.z - q.slope * along) * 0.01) as f32;
            if above <= 0.996 {
                ground = ((q.slope as f32) * 100.0 + 128.5).max(0.0).min(255.0) as u8;
                part = (above * 0.5 + 0.5).max(0.0).min(0.998);
            }
        }
        self.ground = ground;
        self.slope = ((ground as f32) - 128.0) * 0.01;
        self.form[0] = (t.turn as f32) + part;
        self.drop = (self.form[0] - (t.turn as f32) - 0.5) * 2.0;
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

// What the lower side of a part that broke off lies on, as far as its boughs are laid flat on it: a plane that rises `slope` a unit of the way
// (ux, uy), at the height `z` above (x, y).
#[derive(Clone, Copy)]
struct Plane {
    x: f64,
    y: f64,
    ux: f64,
    uy: f64,
    z: f64,
    slope: f64,
}

// One felled tree of the branching kind, or one part of it, in view or near enough to throw a shadow.
pub struct Shown {
    pub pose: Pose,  // its log
    pub stand: Pose, // and its stump: as the tree stood (only of part 0)
    pub tree: GroveTree,
    pub runs: Vec<(u8, u8)>, // from and to of each run of lengths that are there, in 250ths of the tree's height
    pub stump: Option<(MeshId, u32)>,
    pub bark: Option<(MeshId, u32)>, // a log with lengths missing and a part of one that broke have a bark of their own,
    pub own: bool,                   // and never the whole tree's
    pub mid: Vec3,                   // the middle of what there is of it, renderer units,
    pub reach: f32,                  // and about that a ball that holds it
    index: usize,                    // of it in world.logs,
    made: usize,                     // and of what is made for it
    level: usize,                    // of the bark its meshes are made of
    skin: usize,                     // and the level its own bark has now, which its torn ends go by
}

// A log's bark with what is not there left out: its level, the lengths it has (of()), and the mesh with its vertices.
#[derive(Clone, Copy)]
struct Bark {
    level: usize,
    of: u64,
    mesh: MeshId,
    verts: u32,
}

// Which lengths of `l` there are, as a number: those that are gone, and where it begins and ends.
fn of(l: &Log) -> u64 {
    (l.gone as u64) | ((l.first as u64) << 16) | ((l.end as u64) << 24)
}

// What is made for one log, kept from frame to frame.
struct Made {
    x: f64,
    y: f64,
    part: u8,
    slope: f32,                          // of the ground along the way it falls (part 0)
    under: (u64, Option<Plane>),         // of a part that broke off: what it lies on, and where it was when that was looked for
    stump: Option<(usize, MeshId, u32)>, // its level of bark, the mesh and its vertices
    bark: Option<Bark>,
    ahead: Vec<Bark>,                    // of one that is going to break: its two halves, made while it comes down
    wood: (u64, Vec<Wood>),              // its torn ends, in the shape, and what they were made for
    faces: Option<(u64, Option<MeshId>)>, // its cut faces, splinters and marks, as seen from the tree's foot, and what they were made for (asks)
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

// The next of a run of numbers from 0 to 1.
fn chance(state: &mut u32) -> f32 {
    *state = state.wrapping_add(0x9e37_79b9);
    let mut h = *state;
    h = (h ^ (h >> 16)).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
    ((h ^ (h >> 16)) >> 8) as f32 / 16777216.0
}

// The point of the trunk at the height `y` of the shape, the way `angle` from its middle, `share` of the way out to the bark.
fn within(trunk: &Trunk, angle: f32, y: f32, share: f32) -> Vec3 {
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
        let t = (p.x * dir.1 - p.z * dir.0) / den;
        if along > 0.0 && t > -0.001 && t < 1.001 {
            far = far.max(along);
        }
    }
    Vec3::new(mid.x + dir.0 * far * share, y, mid.z + dir.1 * far * share)
}

// The point of the trunk's bark at the height `y` of the shape, the way `angle` from its middle, `lift` game units out of it.
fn skin(pose: &Pose, trunk: &Trunk, angle: f32, y: f32, lift: f32) -> Vec3 {
    let out_ = lift * 0.01 / (pose.height * pose.spread);
    pose.place(within(trunk, angle, y, 1.0) + Vec3::new(cos(angle) * out_, 0.0, sin(angle) * out_))
}

// An angle from 0 to a full turn.
fn turned_once(mut a: f32) -> f32 {
    while a >= 2.0 * PI {
        a -= 2.0 * PI;
    }
    while a < 0.0 {
        a += 2.0 * PI;
    }
    a
}

// Where a trunk broke ("Trees that break"), in place of the flat face of a cut: wood torn along the grain. Over the trunk's cross section it is one
// surface, drawn from the tree's foot and the boundary's number, and both parts end in it: where one has a long splinter the other has the hole for it.
struct Tear {
    at: f32,                     // the boundary's height in the shape
    round: Vec<(f32, f32, f32)>, // round the bark by angle: the angle, how far above `at` the wood goes there, and its share of the radius
    inner: Vec<(f32, f32)>,      // for each of those, how far above `at` on a ring inside, and on one further in
    middle: f32,                 // and in the middle
    low: f32,                    // the least of the heights round the bark,
    high: f32,                   // and the most
    long: f32,                   // the longest a splinter is, tree heights, as all the heights are
    seed: u32,
}

// The torn end at the height `at` of the shape, where the part is `run` long from there. `unit`: one game unit, in tree heights.
fn tear(trunk: &Trunk, at: f32, unit: f32, seed: u32, run: f32) -> Tear {
    let ring = ring_at(trunk, at);
    let mid = middle(&ring);
    let mut radius = 0.0;
    for p in ring.iter() {
        radius += (*p - mid).length();
    }
    radius /= ring.len().max(1) as f32;
    let long = (radius * 3.6).min(LONGEST * unit).min(run * 0.35).max(unit);
    let mut state = seed;
    // the side that tore last has the long splinters of the lower part, the other side those of the upper
    let last = chance(&mut state) * 2.0 * PI;
    let start = chance(&mut state) * 2.0 * PI;
    let mut drawn: Vec<(f32, f32, f32)> = Vec::new();
    const TEETH: usize = 10;
    let slot = 2.0 * PI / (TEETH as f32);
    for i in 0..TEETH {
        let up = if i % 2 == 0 { 1.0 } else { -1.0 };
        let centre = start + slot * ((i as f32) + 0.2 * (chance(&mut state) - 0.5));
        let wide = slot * (0.20 + 0.20 * chance(&mut state));
        let side = cos(centre - last) * up;
        let much = chance(&mut state);
        let tall = long * if side > 0.3 { 0.65 + 0.35 * much } else if side > -0.4 { 0.25 + 0.35 * much } else { 0.10 + 0.20 * much };
        let base = |state: &mut u32| -> f32 { long * 0.14 * (chance(state) * 2.0 - 1.0) };
        let first = base(&mut state);
        drawn.push((centre - wide, first, 1.0));
        drawn.push((centre + wide * (chance(&mut state) - 0.5), up * tall, 0.90 + 0.16 * chance(&mut state)));
        // some are split: a second point beside the first
        if chance(&mut state) < 0.6 {
            drawn.push((centre + wide * 0.55, up * tall * 0.30, 0.97));
            drawn.push((centre + wide * 0.75, up * tall * (0.55 + 0.25 * chance(&mut state)), 1.0));
        }
        drawn.push((centre + wide, base(&mut state), 1.0));
    }
    let mut round: Vec<(f32, f32, f32)> = Vec::new();
    for q in drawn.iter() {
        let a = turned_once(q.0);
        let mut i = 0;
        while i < round.len() && round[i].0 < a {
            i += 1;
        }
        round.insert(i, (a, q.1, q.2));
    }
    // and a point wherever the trunk has an edge, so that the bark under the rim meets the bark below it
    let mut edges: Vec<(f32, f32, f32)> = Vec::new();
    for p in ring.iter() {
        let a = turned_once(atan2(p.z - mid.z, p.x - mid.x));
        let n = round.len();
        let mut i = 0;
        while i < n && round[i].0 < a {
            i += 1;
        }
        let (before, after) = (round[(i + n - 1) % n], round[i % n]);
        let gap = turned_once(after.0 - before.0);
        let t = if gap < 1.0e-5 { 0.0 } else { (turned_once(a - before.0) / gap).max(0.0).min(1.0) };
        edges.push((a, before.1 + (after.1 - before.1) * t, before.2 + (after.2 - before.2) * t));
    }
    for q in edges.iter() {
        let mut i = 0;
        while i < round.len() && round[i].0 < q.0 {
            i += 1;
        }
        round.insert(i, *q);
    }
    // inside it is broken off in steps
    let mut inner: Vec<(f32, f32)> = Vec::new();
    let (mut one, mut two) = (0.0, 0.0);
    let mut left = 0;
    for q in round.iter() {
        if left == 0 {
            left = 2 + (chance(&mut state) * 4.0) as usize;
            one = long * 0.55 * (chance(&mut state) - 0.5);
            two = long * 0.50 * (chance(&mut state) - 0.5);
        }
        left -= 1;
        inner.push((q.1 * 0.35 + one, two));
    }
    let (mut low, mut high) = (0.0f32, 0.0f32);
    for q in round.iter() {
        low = low.min(q.1);
        high = high.max(q.1);
    }
    let middle_ = long * 0.30 * (chance(&mut state) - 0.5);
    Tear { at: at, round: round, inner: inner, middle: middle_, low: low, high: high, long: long, seed: state }
}

// One triangle of torn wood, its corners in the shape: a face of the broken surface, seen from above (`up` 1) or from below (-1), or (`up` 0) of a
// thin splinter, seen from both sides.
#[derive(Clone, Copy)]
struct Wood {
    a: Vec3,
    b: Vec3,
    c: Vec3,
    up: f32,
    col: Color,
}

// The torn wood `wood` as the tree is now.
fn lay(out: &mut Vec<Vertex>, pose: &Pose, wood: &[Wood]) {
    for w in wood.iter() {
        let (b, c) = if w.up != 0.0 && (w.b - w.a).cross(w.c - w.a).y * w.up < 0.0 { (w.c, w.b) } else { (w.b, w.c) };
        let (p, q, r) = (pose.place(w.a), pose.place(b), pose.place(c));
        let n = (q - p).cross(r - p);
        let length = n.length();
        if length < 1.0e-9 {
            continue;
        }
        let n = n * (1.0 / length);
        if w.up != 0.0 {
            out.push(corner(p, n, w.col));
            out.push(corner(q, n, w.col));
            out.push(corner(r, n, w.col));
        } else {
            triangle(out, p, q, r, n, w.col);
            triangle(out, p, q, r, n * -1.0, w.col);
        }
    }
}

// The torn wood of `t`: the end of the part below it (`up` 1) or of the one above (-1). Far off only its rim and a middle.
fn torn(out: &mut Vec<Wood>, trunk: &Trunk, t: &Tear, unit: f32, spread: f32, up: f32, near: bool) {
    let n = t.round.len();
    let at = |i: usize, share: f32, high: f32| -> Vec3 { within(trunk, t.round[i].0, t.at + high, share) };
    let centre = middle(&ring_at(trunk, t.at + t.middle));
    // the rim, the dark inner bark under it, and two rings inside; each corner is asked for by the two faces that share it, so it is worked out once
    let mut rim: Vec<Vec3> = Vec::new();
    let mut bark: Vec<Vec3> = Vec::new();
    let mut deep: Vec<(Vec3, Vec3)> = Vec::new();
    for i in 0..n {
        let (_, high, share) = t.round[i];
        let (outer, mid) = (at(i, share, high), middle(&ring_at(trunk, t.at + high)));
        rim.push(outer);
        bark.push(Vec3::new(mid.x + (outer.x - mid.x) * 0.86, outer.y, mid.z + (outer.z - mid.z) * 0.86));
        if near {
            deep.push((at(i, 0.58, t.inner[i].0), at(i, 0.28, t.inner[i].1)));
        }
    }
    // (the shade goes by the angle, in strips: the grain of one splinter)
    let shade = |i: usize, ring: u32| -> Color {
        let mut state = t.seed ^ (((i / 2) as u32).wrapping_mul(0x2545_f491)).wrapping_add(ring);
        let c = chance(&mut state);
        if ring == 2 {
            if c < 0.4 { RING } else if c < 0.75 { HEART } else { WOOD }
        } else if c < 0.45 {
            PALE
        } else if c < 0.85 {
            WOOD
        } else {
            HEART
        }
    };
    for i in 0..n {
        let j = (i + 1) % n;
        let (r0, r1) = (rim[i], rim[j]);
        let (e0, e1) = (bark[i], bark[j]);
        out.push(Wood { a: r0, b: r1, c: e1, up: up, col: EDGE });
        out.push(Wood { a: r0, b: e1, c: e0, up: up, col: EDGE });
        if !near {
            out.push(Wood { a: e0, b: e1, c: centre, up: up, col: shade(i, 0) });
            continue;
        }
        let ((a0, b0), (a1, b1)) = (deep[i], deep[j]);
        out.push(Wood { a: e0, b: e1, c: a1, up: up, col: shade(i, 0) });
        out.push(Wood { a: e0, b: a1, c: a0, up: up, col: shade(i, 0) });
        out.push(Wood { a: a0, b: a1, c: b1, up: up, col: shade(i, 1) });
        out.push(Wood { a: a0, b: b1, c: b0, up: up, col: shade(i, 1) });
        out.push(Wood { a: b0, b: b1, c: centre, up: up, col: shade(i, 2) });
    }
    if !near {
        return;
    }
    let mut state = t.seed ^ if up > 0.0 { 0x5bd1_e995 } else { 0x2774_6c33 };
    // fibres that stand out of the middle,
    for _ in 0..7 {
        let i = (chance(&mut state) * (n as f32)) as usize % n;
        let share = 0.25 + 0.55 * chance(&mut state);
        let base = if share < 0.45 { t.inner[i].1 } else { t.inner[i].0 } - up * 1.5 * unit;
        let angle = t.round[i].0;
        let a = within(trunk, angle, t.at + base, share);
        let across = Vec3::new(-sin(angle), 0.0, cos(angle)) * (1.3 * unit / spread);
        let tall = t.long * (0.30 + 0.45 * chance(&mut state));
        let out_ = Vec3::new(cos(angle), 0.0, sin(angle)) * (tall * 0.18 * (chance(&mut state) - 0.3));
        let col = if chance(&mut state) < 0.5 { PALE } else { WOOD };
        out.push(Wood { a: a - across, b: a + across, c: a + out_ + Vec3::new(0.0, up * tall, 0.0), up: 0.0, col: col });
    }
    // and a few that stick out sideways
    for _ in 0..3 {
        let i = (chance(&mut state) * (n as f32)) as usize % n;
        let angle = t.round[i].0;
        let high = t.at + t.round[i].1.min(t.round[(i + 1) % n].1) - up * 3.0 * unit;
        let a = within(trunk, angle - 0.16, high, 0.96);
        let b = within(trunk, angle + 0.16, high, 0.96);
        let skin_ = within(trunk, angle, high, 1.0);
        let out_ = (skin_ - middle(&ring_at(trunk, high))) * (0.35 + 0.45 * chance(&mut state));
        let tip = skin_ + out_ + Vec3::new(0.0, up * t.long * (0.35 + 0.35 * chance(&mut state)), 0.0);
        out.push(Wood { a: a, b: b, c: tip, up: 0.0, col: WOOD });
    }
}

// The bark between the flat level `flat`, where the shared mesh's was cut, and the ragged rim of a torn end, with the colour and the material that
// the trunk's bark has there.
fn collar(out: &mut Vec<Vert>, mesh: &TreeMesh, level: usize, t: &Tear, flat: f32) {
    let trunk = &mesh.trunk[level];
    let mut like: Option<Vert> = None;
    let mut best = 1.0e9f32;
    for v in mesh.bark[level][trunk.first..trunk.first + trunk.count].iter() {
        let d = (v.pos.y - t.at).abs();
        if d < best {
            best = d;
            like = Some(*v);
        }
    }
    let like = match like {
        Some(v) => v,
        None => return,
    };
    let n = t.round.len();
    let vert = |p: Vec3, angle: f32| -> Vert {
        // (no radius told: the shader leaves the corner where it is)
        Vert { pos: p, normal: Vec3::new(cos(angle), 0.0, sin(angle)), color: [like.color[0], like.color[1], like.color[2], 0], mat: like.mat }
    };
    for i in 0..n {
        let (q, r) = (t.round[i], t.round[(i + 1) % n]);
        let a = vert(within(trunk, q.0, flat, 1.0), q.0);
        let b = vert(within(trunk, r.0, flat, 1.0), r.0);
        let c = vert(within(trunk, r.0, t.at + r.1, r.2), r.0);
        let d = vert(within(trunk, q.0, t.at + q.1, q.2), q.0);
        for three in [[a, b, c], [a, c, d]] {
            let face = (three[1].pos - three[0].pos).cross(three[2].pos - three[0].pos);
            let flip = face.dot(three[0].normal + three[1].normal + three[2].normal) < 0.0;
            out.push(three[0]);
            out.push(three[if flip { 2 } else { 1 }]);
            out.push(three[if flip { 1 } else { 2 }]);
        }
    }
}

// The number that draws the break of the tree at (x, y) before its length `k`.
fn break_seed(x: f64, y: f64, k: u8) -> u32 {
    let bits = x.to_bits().wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ y.to_bits();
    (((bits >> 32) ^ bits) as u32) ^ (k as u32).wrapping_mul(0x6c07_8965).wrapping_add(0x1b87_3593)
}

// The torn ends of the run `r` of the lengths of `l`, of the shape whose finest trunk is `fine`: its lower one and its upper one, where it broke there.
fn torn_ends(l: &Log, t: &GroveTree, fine: &Trunk, cut: f32, r: (f64, f64)) -> (Option<Tear>, Option<Tear>) {
    let unit = 1.0 / t.height;
    let (low, high) = (cut + (r.0 as f32) * unit, cut + (r.1 as f32) * unit);
    let lower = if l.first > 0 && r.0 == l.low() { Some(tear(fine, low, unit, break_seed(l.x, l.y, l.first), high - low)) } else { None };
    let upper = if l.end < l.n && r.1 == l.top() { Some(tear(fine, high, unit, break_seed(l.x, l.y, l.end), high - low)) } else { None };
    (lower, upper)
}

// The bark of the lengths of `l` there are, in level `level`: cut flat where it was chopped, ragged where it broke.
fn bark_of(l: &Log, t: &GroveTree, mesh: &TreeMesh, level: usize, cut: f32) -> Vec<Vert> {
    let mut verts: Vec<Vert> = Vec::new();
    for r in runs(l).iter() {
        let (lower, upper) = torn_ends(l, t, &mesh.trunk[0], cut, *r);
        let low = match &lower {
            Some(q) => q.at + q.high,
            None => cut + (r.0 as f32) / t.height,
        };
        let high = match &upper {
            Some(q) => q.at + q.low,
            None => if r.1 >= l.high - 0.5 { 2.0 } else { cut + (r.1 as f32) / t.height },
        };
        slice(&mesh.bark[level], low, high, &mut verts);
        if let Some(q) = &lower {
            collar(&mut verts, mesh, level, q, low);
        }
        if let Some(q) = &upper {
            collar(&mut verts, mesh, level, q, high);
        }
    }
    verts
}

// What the part `l` that broke off lies on in the end: the ground, what else its own lower side lies along (a roof, what was built), or nothing:
// it hangs, or leans on an edge.
fn lies_on(game: &Game, l: &Log) -> Option<Plane> {
    let lie = l.in_the_end();
    if lie.out < 0.3 {
        return None;
    }
    let mut near = Vec::new();
    let (mut grounded, mut held, mut ends) = (0, 0, 0);
    let (mut s, mut g) = ([0.0f64; 5], [0.0f64; 5]);
    for k in 0..5 {
        let h = l.low() + (l.top() - l.low()) * (0.08 + 0.21 * (k as f64));
        let at = lie.point(h);
        let under = at[2] - l.thick(h) / lie.out;
        s[k] = h * lie.out;
        g[k] = game.world.footing(at[0], at[1]);
        if under - g[k] < RESTS {
            grounded += 1;
        }
        if under - skydive::floor(&game.world, at[0], at[1], at[2], &mut near).0 < RESTS {
            held += 1;
            ends |= if k < 2 { 1 } else if k > 2 { 2 } else { 0 };
        }
    }
    if grounded >= 3 {
        // the ground under it, as a straight line along it
        let (mut ms, mut mg) = (0.0, 0.0);
        for k in 0..5 {
            ms += s[k] * 0.2;
            mg += g[k] * 0.2;
        }
        let (mut over, mut under) = (0.0, 0.0);
        for k in 0..5 {
            over += (s[k] - ms) * (g[k] - mg);
            under += (s[k] - ms) * (s[k] - ms);
        }
        let slope = if under > 1.0 { (over / under).max(-1.2).min(1.2) } else { 0.0 };
        return Some(Plane { x: lie.x, y: lie.y, ux: lie.ux, uy: lie.uy, z: mg - slope * ms, slope: slope });
    }
    if held >= 3 && ends == 3 {
        let slope = (lie.up / lie.out).max(-1.27).min(1.27);
        return Some(Plane { x: lie.x, y: lie.y, ux: lie.ux, uy: lie.uy, z: lie.z - l.thick(l.low()) / lie.out, slope: slope });
    }
    None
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
        // the trees' pipelines take corners by their numbers (Gpu::upload_shape). Each has its own here: a log is drawn once a frame, so to look
        // for those that are the same would cost more than it saves
        let mut index: Vec<u32> = Vec::new();
        for k in 0..self.verts.len() {
            index.push(k as u32);
        }
        match gpu.upload_shape(&self.verts, &index) {
            Ok(m) => Some((m, self.verts.len() as u32)),
            Err(_) => None,
        }
    }

    fn release(gpu: &mut Gpu, m: Made) {
        if let Some((_, id, _)) = m.stump {
            gpu.release_mesh(id);
        }
        if let Some(b) = m.bark {
            gpu.release_mesh(b.mesh);
        }
        for b in m.ahead.iter() {
            gpu.release_mesh(b.mesh);
        }
        if let Some((_, Some(id))) = m.faces {
            gpu.release_mesh(id);
        }
    }

    // The bark of `l` in level `level`, made and on the card.
    fn bark_mesh(&mut self, gpu: &mut Gpu, l: &Log, t: &GroveTree, s: usize, level: usize, cut: f32) -> Option<Bark> {
        let verts = bark_of(l, t, &self.shapes[s].2, level, cut);
        match self.upload(gpu, &verts) {
            Some((mesh, n)) => Some(Bark { level: level, of: of(l), mesh: mesh, verts: n }),
            None => None,
        }
    }

    // One that was made ahead of the break for just these lengths of the tree at (x, y), if there is one.
    fn made_ahead(&mut self, x: f64, y: f64, of: u64) -> Option<Bark> {
        for m in self.made.iter_mut() {
            if m.x != x || m.y != y {
                continue;
            }
            for i in 0..m.ahead.len() {
                if m.ahead[i].of == of {
                    return Some(m.ahead.remove(i));
                }
            }
        }
        None
    }

    // The torn wood of the part shown as number `i`, with its splinters where it is near: made anew only when what that depends on changes. (Asked
    // only when its faces are made: asks() sees all of it.)
    fn tear_wood(&mut self, game: &Game, i: usize) {
        let shown = &self.shown[i];
        let l = game.world.logs.list[shown.index];
        if l.whole() {
            return;
        }
        let (k, t, level, pose) = (shown.made, shown.tree, shown.skin, shown.pose);
        let shape = match self.shapes.iter().find(|x| x.0 == t.species && x.1 == t.variant) {
            Some(x) => &x.2,
            None => return,
        };
        let unit = 1.0 / t.height;
        let cut = (pose.cut as f32) / t.height;
        let near = |y: f32| -> bool { (pose.place(Vec3::new(0.0, y, 0.0)) - game.cam_pos).length() < NEAR };
        let parts = runs(&l);
        let mut sum: u64 = 0xcbf2_9ce4_8422_2325;
        sum = (sum ^ of(&l)).wrapping_mul(0x0100_0000_01b3);
        sum = (sum ^ (level as u64)).wrapping_mul(0x0100_0000_01b3);
        for r in parts.iter() {
            let bits = if near(cut + (r.0 as f32) * unit) { 2 } else { 0 } + if near(cut + (r.1 as f32) * unit) { 1 } else { 0 };
            sum = (sum ^ bits).wrapping_mul(0x0100_0000_01b3);
        }
        if self.made[k].wood.0 == sum {
            return;
        }
        let mut wood = Vec::new();
        for r in parts.iter() {
            let (lower, upper) = torn_ends(&l, &t, &shape.trunk[0], cut, *r);
            if let Some(q) = &lower {
                torn(&mut wood, &shape.trunk[level], q, unit, t.spread, -1.0, near(cut + (r.0 as f32) * unit));
            }
            if let Some(q) = &upper {
                torn(&mut wood, &shape.trunk[level], q, unit, t.spread, 1.0, near(cut + (r.1 as f32) * unit));
            }
        }
        self.made[k].wood = (sum, wood);
    }

    // Where the felled trees are this frame, and the meshes that are needed for them: every stump at once, and at most one log's bark a frame,
    // but for a part of a broken tree that has none, which gets the coarse one at once.
    pub fn prepare(&mut self, gpu: &mut Gpu, game: &Game) {
        self.shown.clear();
        let logs = &game.world.logs.list;
        let mut i = 0;
        while i < self.made.len() {
            if logs.iter().any(|l| l.x == self.made[i].x && l.y == self.made[i].y && l.part == self.made[i].part) {
                i += 1;
                continue;
            }
            let m = self.made.remove(i);
            Timber::release(gpu, m);
        }
        if !game.world.logs.any() || !gpu.look_on() {
            return;
        }
        let eye = game.cam_pos;
        let sight = sight(game);
        let mut far_ones = 8; // so many that only the scope shows are made ready in a frame: raised towards a felled wood it would ask for all at once
        let mut may_make = true;
        for index in 0..game.world.logs.list.len() {
            let l = game.world.logs.list[index];
            let mut tree = match l.tree {
                Some(t) => t,
                None => continue,
            };
            if l.burnt {
                // black, and without its crown
                tree.thin = 0.0;
                tree.bark = CHAR;
            }
            let mid = l.point(if l.whole() { l.high * 0.5 } else { l.middle() });
            let off = Vec3::new(((mid[0] - game.ox) * 0.01) as f32, (mid[2] * 0.01) as f32, ((mid[1] - game.oy) * 0.01) as f32) - eye;
            if off.length() * sight > FAR {
                continue;
            }
            let k = match self.made.iter().position(|m| m.x == l.x && m.y == l.y && m.part == l.part) {
                Some(k) => k,
                None => {
                    if off.length() > FAR {
                        if far_ones == 0 {
                            continue;
                        }
                        far_ones -= 1;
                    }
                    let slope = slope_under(game, &l);
                    if self.timing {
                        eprintln!("worldvk: timber: kind {} at {:.0} {:.0}, ground {:.0}, slope {:.2}, lean {:.2}, {:.0} long, cut at {:.0}, part {} lengths {} to {} of {}", tree.species, l.x, l.y, l.z, slope, l.rest, l.high, l.cut, l.part, l.first, l.end, l.n);
                    }
                    self.made.push(Made { x: l.x, y: l.y, part: l.part, slope: slope, under: (0, None), stump: None, bark: None, ahead: Vec::new(), wood: (0, Vec::new()), faces: None });
                    self.made.len() - 1
                }
            };
            if l.part > 0 {
                let mut sum: u64 = 0xcbf2_9ce4_8422_2325;
                for v in [l.rest.to_bits(), l.ux.to_bits(), l.uy.to_bits(), l.off.at[0].to_bits(), l.off.at[1].to_bits(), l.off.at[2].to_bits(), of(&l)].iter() {
                    sum = (sum ^ *v).wrapping_mul(0x0100_0000_01b3);
                }
                if self.made[k].under.0 != sum {
                    self.made[k].under = (sum, lies_on(game, &l));
                }
            }
            let away = off.length() / (tree.height * 0.01);
            // (a whole log's bark is the shared shape's, which changes where a standing tree's does)
            let finest = if l.gone != 0 && l.whole() { TWIGS } else { NEAR_BARK };
            let level = if away < finest { 0 } else if away < BOUGHS { 1 } else { 2 };
            let s = self.shape(tree.species, tree.variant);
            // the trunk at the cut, and how far from the shape's middle it may be there (nothing of a part that broke off reaches down to it)
            let at_cut = if l.part == 0 { ring_at(&self.shapes[s].2.trunk[0], (l.cut as f32) / tree.height) } else { Vec::new() };
            let mut widest = 0.0f32;
            for p in at_cut.iter() {
                widest = widest.max((p.x * p.x + p.z * p.z).sqrt());
            }
            let pose = Pose::felled(&l, &tree, self.made[k].slope, widest, self.made[k].under.1, game.ox, game.oy);
            let stand = Pose::stood(&tree, l.x, l.y, tree.h as f64, game.ox, game.oy);
            let cut = (pose.cut as f32) / tree.height;
            let have = match self.made[k].stump {
                Some((was, _, _)) => was == level,
                None => false,
            };
            if !have && l.part == 0 {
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
            let own = (l.gone != 0 || !l.whole()) && !parts.is_empty();
            if own {
                let want = of(&l);
                if !self.made[k].bark.map_or(false, |m| m.of == want) {
                    if let Some(m) = self.made_ahead(l.x, l.y, want) {
                        if let Some(was) = self.made[k].bark.replace(m) {
                            gpu.release_mesh(was.mesh);
                        }
                    }
                }
                let have = self.made[k].bark;
                let there = have.map_or(false, |m| m.level == level && m.of == want);
                // (with the same ends it may stand for a few frames although a length has gone since; with others it shows what is not there)
                let serves = have.map_or(false, |m| m.of >> 16 == want >> 16);
                let at = if there { None } else if may_make { Some(level) } else if !l.whole() && !serves { Some(COARSE_BARK) } else { None };
                if let Some(at) = at {
                    may_make = may_make && at != level;
                    if let Some(m) = self.made[k].bark.take() {
                        gpu.release_mesh(m.mesh);
                    }
                    self.made[k].bark = self.bark_mesh(gpu, &l, &tree, s, at, cut);
                }
            }
            // of one that is going to break, the two halves while it comes down, one a frame
            if l.snaps > l.first && l.snaps < l.end {
                let (mut lower, mut upper) = (l, l);
                lower.end = l.snaps;
                upper.first = l.snaps;
                for half in [lower, upper].iter() {
                    if may_make && !runs(half).is_empty() && !self.made[k].ahead.iter().any(|m| m.of == of(half)) {
                        may_make = false;
                        if let Some(m) = self.bark_mesh(gpu, half, &tree, s, level, cut) {
                            self.made[k].ahead.push(m);
                        }
                    }
                }
            }
            let code = |h: f64| -> u8 { (((l.cut + h) / (tree.height as f64)) * 250.0 + 0.5).max(0.0).min(255.0) as u8 };
            let mut codes = Vec::new();
            for r in parts.iter() {
                codes.push((if r.0 < 0.5 { 0 } else { code(r.0) }, if r.1 >= l.high - 0.5 { 255 } else { code(r.1) }));
            }
            let stump = self.made[k].stump.map(|m| (m.1, m.2));
            let (bark, skin_) = match self.made[k].bark {
                Some(b) if own => (Some((b.mesh, b.verts)), b.level),
                _ => (None, level),
            };
            // (a whole log, chopped or not, is looked at as the tree that stood there; a part by its own lengths)
            let (mid, reach) = if l.whole() {
                (pose.place(Vec3::new(0.0, 0.5, 0.0)), 0.68 * pose.height)
            } else {
                let half = ((l.top() - l.low()) * 0.5 + l.crown_r) as f32 * 0.01;
                (pose.place(Vec3::new(0.0, cut + (l.middle() as f32) / tree.height, 0.0)), half.min(0.68 * pose.height))
            };
            let skin = if l.whole() { level } else { skin_ };
            self.shown.push(Shown { pose: pose, stand: stand, tree: tree, runs: codes, stump: stump, bark: bark, own: bark.is_some() || !l.whole(), mid: mid, reach: reach, index: index, made: k, level: level, skin: skin });
        }
        // (the halves of one that has broken have been taken by now)
        for m in self.made.iter_mut() {
            if m.ahead.is_empty() || game.world.logs.list.iter().any(|l| l.x == m.x && l.y == m.y && l.part == m.part && l.snaps > 0) {
                continue;
            }
            for b in m.ahead.iter() {
                gpu.release_mesh(b.mesh);
            }
            m.ahead.clear();
        }
    }

    // Whether the felled tree `s` is a birch that leans and is near enough for its marks.
    fn marked(game: &Game, s: &Shown) -> bool {
        let l = &game.world.logs.list[s.index];
        let heights: [f32; 3] = if l.whole() {
            [0.05, 0.25, 0.5]
        } else {
            let y = |h: f64| -> f32 { ((s.pose.cut as f64 + h) / (s.tree.height as f64)) as f32 };
            [y(l.low()), y(l.middle()), y(l.top())]
        };
        s.tree.species as usize == BIRCH && s.pose.lean > BIRCH_LEAN && heights.iter().any(|y| (s.pose.place(Vec3::new(0.0, *y, 0.0)) - game.cam_pos).length() < MARKED)
    }

    // Which of the stump and the cut ends of `s` are near enough to have rings and splinters (a bit each, as `ends` asks).
    fn close(game: &Game, s: &Shown) -> u64 {
        let l = game.world.logs.list[s.index];
        let cut = (s.pose.cut as f32) / s.tree.height;
        let near = |p: Vec3| -> u64 { if (p - game.cam_pos).length() < NEAR { 1 } else { 0 } };
        let mut bits = if l.part == 0 { near(s.stand.foot) } else { 0 };
        for r in runs(&l).iter() {
            bits = bits * 4 + near(s.pose.place(Vec3::new(0.0, cut + (r.0 as f32) / s.tree.height, 0.0))) * 2 + near(s.pose.place(Vec3::new(0.0, cut + (r.1 as f32) / s.tree.height, 0.0)));
        }
        bits
    }

    // What the cut faces, splinters and marks of `s` depend on once it lies still.
    fn asks(game: &Game, s: &Shown) -> u64 {
        let l = &game.world.logs.list[s.index];
        let mut sum: u64 = 0xcbf2_9ce4_8422_2325;
        let way = if l.part > 0 { [l.ux.to_bits(), l.uy.to_bits(), l.off.at[0].to_bits(), l.off.at[1].to_bits(), l.off.at[2].to_bits()] } else { [0; 5] };
        let seen = s.level as u64 * 2 + if Timber::marked(game, s) { 1 } else { 0 };
        for v in [l.rest.to_bits(), of(l), l.burnt as u64, seen, s.skin as u64, Timber::close(game, s), way[0], way[1], way[2], way[3], way[4]].iter() {
            sum = (sum ^ *v).wrapping_mul(0x0100_0000_01b3);
        }
        sum
    }

    // The cut faces, splinters and birch marks of the felled tree `s`, as plain triangles, seen from `origin`.
    fn ends(&self, out: &mut Vec<Vertex>, game: &Game, s: &Shown, origin: Vec3) {
        let l = game.world.logs.list[s.index];
        let first = out.len();
        let (mut pose, mut stand) = (s.pose, s.stand);
        pose.foot = pose.foot - origin;
        stand.foot = stand.foot - origin;
        let shape = match self.shapes.iter().find(|x| x.0 == s.tree.species && x.1 == s.tree.variant) {
            Some(x) => &x.2,
            None => return,
        };
        let trunk = &shape.trunk[s.skin];
        let eye = game.cam_pos;
        let cut = (s.pose.cut as f32) / s.tree.height;
        if l.part == 0 {
            let near = (s.stand.foot - eye).length() < NEAR;
            face(out, &stand, trunk, cut, 1.0, near);
            if near {
                splinters(out, &stand, trunk, cut, (l.ux as f32, l.uy as f32));
            }
        }
        let marked = Timber::marked(game, s);
        let bits = l.x.to_bits().wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ l.y.to_bits();
        let seed = ((bits >> 32) ^ bits) as u32;
        let close_to = |y: f32| -> bool { (s.pose.place(Vec3::new(0.0, y, 0.0)) - eye).length() < NEAR };
        for r in runs(&l).iter() {
            let low = cut + (r.0 as f32) / s.tree.height;
            let (lower, upper) = torn_ends(&l, &s.tree, &shape.trunk[0], cut, *r);
            if marked {
                let high = if r.1 < l.high - 0.5 { cut + (r.1 as f32) / s.tree.height } else { 1.0 };
                // (none on the torn wood)
                let from = lower.as_ref().map_or(low, |t| t.at + t.high);
                let to = upper.as_ref().map_or(high, |t| t.at + t.low);
                marks(out, &pose, trunk, seed, from, to);
            }
            if lower.is_none() {
                face(out, &pose, trunk, low, -1.0, close_to(low));
            }
            if r.1 < l.high - 0.5 {
                let high = cut + (r.1 as f32) / s.tree.height;
                if upper.is_none() {
                    face(out, &pose, trunk, high, 1.0, close_to(high));
                }
            }
        }
        if !l.whole() {
            lay(out, &pose, &self.made[s.made].wood.1);
        }
        if l.burnt {
            // the wood that shows is charred too
            for v in out[first..].iter_mut() {
                for k in 0..3 {
                    v.color[k] = v.color[k] / 4 + 4;
                }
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
                self.tear_wood(game, i);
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
                self.tear_wood(game, i);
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
