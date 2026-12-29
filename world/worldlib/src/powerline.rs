// powerline - the grid as one sees and hits it (docs/design/power.md): lattice pylons, the gantry and the transformers of a yard, concrete
// poles and the transformer on the last of them before a village. worldgen's power.rs says where everything stands and where every wire is
// held; the wires themselves are drawn elsewhere (worldvk's wires.rs). Here are the insulators, whose lower ends are exactly where the wires
// start, and what hangs from them: jumpers, the busbars of a yard, a stub where a wire has parted.
//
// A pylon or a pole is drawn by the chunk its foot is in, everything in a yard by the chunk its own middle is in, and both stop walkers,
// cars, shots and aircraft in every chunk they reach into. From beyond the chunks (worldvk's landmarks.rs) it is the same shapes without
// what would only shimmer there.
//
// Places at a stand or in a yard are (a, o, h): a along the line, o to its left, h up.

use fang::batch::{Batch, MAT_PLAIN};
use fang::color::Color;
use fang::math::Vec3;
use worldgen::basins::land;
use worldgen::hash::{mix, Seed};
use worldgen::power::{Power, Stand, Yard, ANGLE, ARM, ARM_OUT, DOWN, GANTRY, GANTRY_HIGH, GANTRY_OUT, KIOSK, PIN, POLE, POLE_ARM, POLE_HIGH, POLE_OUT, PYLON, STRING, STRUT, TOP, UPPER, UPPER_OUT, WHOLE, YARD};

use crate::chunk::surf;
use crate::cyrillic;
use crate::gfx::Pal;
use crate::mats::{MAT_CONCRETE, MAT_DIRT, MAT_ENAMEL};
use crate::obstacle::{Obstacle, KIND_FENCE, KIND_STAND};
use crate::outposts::Piece;
use crate::shapes::{pt, quad_pts, tri_pts};
use crate::town::Frame;

// How much is drawn: from beyond the chunks, by a far chunk, by a near one.
const FAR: u8 = 0;
const CHUNKED: u8 = 1;
const NEAR: u8 = 2;

const STEEL: u32 = 0x8b8e87; // galvanised once
const STEEL_DARK: u32 = 0x6d716c;
const RUST: u32 = 0x7d4a30;
const RUST_DARK: u32 = 0x5f3b2a;
const CONCRETE: u32 = 0xa6a195;
const CONCRETE_OLD: u32 = 0x8f8a7e;
const GLASS: u32 = 0x5f8b80; // discs of green glass
const PORCELAIN: u32 = 0x6e3a27;
const PALE: u32 = 0xcfccc0;
const TANK: u32 = 0x66705f; // the transformers' grey green
const FIN: u32 = 0x58604f;
const OIL: u32 = 0x2b2721;
const GRAVEL: u32 = 0x8a847a;
const PLATE: u32 = 0xd8d0ad;
const INK: u32 = 0x8c2a20;
const CABLE: u32 = 0x35342f;
const STICKS: u32 = 0x5c4a32;

// НЕ ВЛЕЗАЙ / УБЬЕТ!
const WORD_1: [u8; 9] = [16, 8, 1, 5, 14, 8, 10, 3, 12];
const WORD_2: [u8; 6] = [22, 4, 31, 8, 21, 46];

fn hash(x: f64, y: f64, k: u32) -> u32 {
    mix(mix((x.floor() as i64) as u32, (y.floor() as i64) as u32), k)
}

// The way a fallen pylon or a broken pole lies: to one side of the line or the other, more or less askew. A unit vector.
pub fn fall(s: &Stand) -> (f64, f64) {
    let h = hash(s.x, s.y, 7);
    let side = if h & 1 == 0 { 1.0 } else { -1.0 };
    let skew = ((h >> 4) % 121) as f64 / 100.0 - 0.6;
    let (dx, dy) = (-s.uy * side + s.ux * skew, s.ux * side + s.uy * skew);
    let l = (dx * dx + dy * dy).sqrt().max(1.0e-6);
    (dx / l, dy / l)
}

// The unit vectors from stand `i` towards those it has a span to.
fn neighbours(p: &Power, i: usize) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for s in p.spans.iter() {
        let j = if s.a as usize == i { s.b } else if s.b as usize == i { s.a } else { continue };
        let (a, b) = (&p.stands[i], &p.stands[j as usize]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l = (dx * dx + dy * dy).sqrt().max(1.0);
        out.push((dx / l, dy / l));
    }
    out
}

// Where a stand or a yard is, how it is turned and how far it leans (as Stand::hold has it).
#[derive(Clone, Copy)]
struct Pose {
    x: f64,
    y: f64,
    z: f64,
    ux: f64,
    uy: f64,
    tip: f64,
    up: f64,
}

impl Pose {
    fn of(s: &Stand) -> Pose {
        Pose { x: s.x, y: s.y, z: s.z, ux: s.ux, uy: s.uy, tip: s.tip, up: (1.0 - s.tip * s.tip).sqrt() }
    }

    // [x, y, z] in the world
    fn world(&self, a: f64, o: f64, h: f64) -> [f64; 3] {
        let (vx, vy) = (-self.uy, self.ux);
        let (o, h) = (o * self.up + h * self.tip, h * self.up - o * self.tip);
        [self.x + vx * o + self.ux * a, self.y + vy * o + self.uy * a, self.z + h]
    }
}

// The measures of a lattice pylon.
#[derive(Clone, Copy)]
struct Lattice {
    base: f64,  // half its width at the foot
    waist: f64, // and where it is narrowest
    head: f64,  // the waist's height
    arm: f64,
    upper: f64,
    top: f64,
}

impl Lattice {
    fn of(s: &Stand) -> Lattice {
        let heavy = s.kind == ANGLE;
        let arm = ARM + s.tall;
        Lattice { base: if heavy { 122.0 } else { 94.0 } + s.tall * 0.08, waist: if heavy { 40.0 } else { 29.0 }, head: arm - 105.0, arm: arm, upper: arm + UPPER, top: arm + TOP }
    }

    // Half its width at a height.
    fn half(&self, h: f64) -> f64 {
        let part = |h0: f64, w0: f64, h1: f64, w1: f64| w0 + (w1 - w0) * ((h - h0) / (h1 - h0)).max(0.0).min(1.0);
        let slim = self.waist * 0.8;
        if h <= self.head {
            part(0.0, self.base, self.head, self.waist)
        } else if h <= self.upper {
            part(self.head, self.waist, self.upper, slim)
        } else {
            part(self.upper, slim, self.top, 3.0)
        }
    }
}

// What a chunk (or a piece of the view from afar) takes of all of it.
struct Ink<'a> {
    b: &'a mut Batch,
    obs: &'a mut Vec<Obstacle>,
    pal: &'a Pal,
    seed: &'a Seed,
    hn: Option<&'a [f32; 121]>,
    flat: Option<f64>, // a sample: level ground, and everything is this piece's
    cx: i32,
    cy: i32,
    level: u8,
}

impl Ink<'_> {
    fn ox(&self) -> f64 {
        (self.cx as f64) * 1000.0
    }

    fn oy(&self) -> f64 {
        (self.cy as f64) * 1000.0
    }

    fn mine(&self, x: f64, y: f64) -> bool {
        self.flat.is_some() || (x / 1000.0).floor() as i32 == self.cx && (y / 1000.0).floor() as i32 == self.cy
    }

    fn ground(&self, x: f64, y: f64) -> f64 {
        if let Some(z) = self.flat {
            return z;
        }
        match self.hn {
            Some(h) if self.mine(x, y) => surf(h, x - self.ox(), y - self.oy()),
            _ => land(self.seed, x, y),
        }
    }

    fn v(&self, w: [f64; 3]) -> Vec3 {
        pt(w[0] - self.ox(), w[2], w[1] - self.oy())
    }

    fn hex(&self, c: u32) -> Color {
        self.pal.hex(c)
    }

    // An obstacle, if it reaches into the chunk.
    fn push(&mut self, o: Obstacle) {
        let r = o.reach();
        let (ox, oy) = (self.ox(), self.oy());
        if self.level != FAR && (self.flat.is_some() || o.x + r >= ox && o.x - r <= ox + 1000.0 && o.y + r >= oy && o.y - r <= oy + 1000.0) {
            self.obs.push(o);
        }
    }

    // A box: `half` along (ux, uy), `wide` across it, from z0 to top. `over`: one walks and drives under it.
    fn solid(&mut self, kind: u8, x: f64, y: f64, ux: f64, uy: f64, half: f64, wide: f64, z0: f64, top: f64, over: bool) {
        let mut o = Obstacle::new(kind);
        o.x = x;
        o.y = y;
        o.ux = ux;
        o.uy = uy;
        o.hu = half;
        o.hv = wide;
        o.z0 = z0;
        o.top = top;
        o.rooftop = over;
        self.push(o);
    }

    // A rod of `sides` flat sides from p to q, `r0` and `r1` thick (game units, to the corners), its ends open.
    fn tube(&mut self, p: Vec3, q: Vec3, r0: f64, r1: f64, sides: usize, col: Color) {
        let along = q - p;
        if along.length() < 0.001 {
            return;
        }
        let d = along.normalized();
        let axis = if d.y.abs() < 0.9 { Vec3::new(0.0, 1.0, 0.0) } else { Vec3::new(1.0, 0.0, 0.0) };
        let u = d.cross(axis).normalized();
        let v = d.cross(u);
        let round = |k: usize| {
            let (c, s): (f32, f32) = if sides == 3 {
                [(1.0, 0.0), (-0.5, 0.866), (-0.5, -0.866)][k % 3]
            } else if sides == 4 {
                [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)][k % 4]
            } else {
                [(1.0, 0.0), (0.5, 0.866), (-0.5, 0.866), (-1.0, 0.0), (-0.5, -0.866), (0.5, -0.866)][k % 6]
            };
            u * c + v * s
        };
        let mid = (p + q) * 0.5;
        let (w0, w1) = ((r0 * 0.01) as f32, (r1 * 0.01) as f32);
        for k in 0..sides {
            let (m, n) = (round(k), round(k + 1));
            quad_pts(self.b, p + m * w0, p + n * w0, q + n * w1, q + m * w1, mid, col);
        }
    }

    fn rod(&mut self, p: Vec3, q: Vec3, r: f64, col: Color) {
        self.tube(p, q, r, r, 3, col);
    }

    // A short round thing with both ends closed (a disc of an insulator, a bushing), from p to q.
    fn knob(&mut self, p: Vec3, q: Vec3, r0: f64, r1: f64, sides: usize, col: Color) {
        self.tube(p, q, r0, r1, sides, col);
        let d = (q - p).normalized();
        let axis = if d.y.abs() < 0.9 { Vec3::new(0.0, 1.0, 0.0) } else { Vec3::new(1.0, 0.0, 0.0) };
        let u = d.cross(axis).normalized();
        let v = d.cross(u);
        for (c, r, inside) in [(p, r0, q), (q, r1, p)] {
            let at = |k: usize| {
                let (cs, sn): (f32, f32) = if sides == 4 {
                    [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)][k % 4]
                } else {
                    [(1.0, 0.0), (0.5, 0.866), (-0.5, 0.866), (-1.0, 0.0), (-0.5, -0.866), (0.5, -0.866)][k % 6]
                };
                c + (u * cs + v * sn) * ((r * 0.01) as f32)
            };
            for k in 1..sides - 1 {
                tri_pts(self.b, at(0), at(k), at(k + 1), inside, col);
            }
        }
    }

    // A box in a pose's own places.
    fn brick(&mut self, p: &Pose, a0: f64, a1: f64, o0: f64, o1: f64, h0: f64, h1: f64, col: Color) {
        let v = |ink: &Ink, a, o, h| ink.v(p.world(a, o, h));
        let q = [v(self, a0, o0, h0), v(self, a1, o0, h0), v(self, a1, o1, h0), v(self, a0, o1, h0), v(self, a0, o0, h1), v(self, a1, o0, h1), v(self, a1, o1, h1), v(self, a0, o1, h1)];
        let inside = v(self, (a0 + a1) * 0.5, (o0 + o1) * 0.5, (h0 + h1) * 0.5);
        quad_pts(self.b, q[4], q[5], q[6], q[7], inside, col);
        quad_pts(self.b, q[0], q[1], q[2], q[3], inside, col);
        for i in 0..4 {
            let j = (i + 1) % 4;
            quad_pts(self.b, q[i], q[j], q[j + 4], q[i + 4], inside, col);
        }
    }

    // A string of glass discs from the steel at `p` to where the wire starts at `q`.
    fn string(&mut self, p: Vec3, q: Vec3) {
        if self.level == FAR {
            return;
        }
        let glass = self.hex(GLASS);
        if self.level == CHUNKED {
            self.b.mat = MAT_ENAMEL;
            self.rod(p, q, 4.5, glass);
            return;
        }
        let d = q - p;
        let iron = self.hex(STEEL_DARK);
        self.b.mat = MAT_PLAIN;
        self.rod(p, q, 1.2, iron);
        self.b.mat = MAT_ENAMEL;
        for k in 0..5 {
            let t = 0.13 + 0.17 * k as f32;
            self.knob(p + d * t, p + d * (t + 0.1), 7.5, 4.0, 6, glass);
        }
        self.knob(p + d * 0.96, q, 2.6, 2.6, 4, iron);
        self.b.mat = MAT_PLAIN;
    }

    // A pin insulator: its pin from the steel at h, its top where the wire lies, PIN higher.
    fn pin(&mut self, p: &Pose, o: f64) {
        self.pin_at(p, o, POLE_ARM);
    }

    fn pin_at(&mut self, p: &Pose, o: f64, h: f64) {
        if self.level == FAR {
            return;
        }
        let (iron, pale) = (self.hex(STEEL_DARK), self.hex(if hash(p.x, p.y, o as u32) % 4 == 0 { PORCELAIN } else { PALE }));
        let (a, b, c) = (self.v(p.world(0.0, o, h)), self.v(p.world(0.0, o, h + 3.0)), self.v(p.world(0.0, o, h + PIN)));
        self.b.mat = MAT_PLAIN;
        self.rod(a, b, 1.3, iron);
        self.b.mat = MAT_ENAMEL;
        self.knob(b, c, 4.2, 2.2, if self.level == NEAR { 6 } else { 4 }, pale);
        self.b.mat = MAT_PLAIN;
    }

    // The warning plate, on a face that looks along (nx, ny); its middle at [x, y, z].
    fn plate(&mut self, at: [f64; 3], nx: f64, ny: f64) {
        if self.level != NEAR {
            return;
        }
        let fr = Frame { x: at[0] - self.ox(), y: at[1] - self.oy(), fx: nx, fy: ny };
        let z = at[2];
        let (plate, ink, rust) = (self.hex(PLATE), self.hex(INK), self.hex(RUST));
        self.b.mat = MAT_ENAMEL;
        fr.cuboid(self.b, -24.0, 24.0, -1.0, 1.0, z - 15.0, z + 15.0, plate);
        fr.cuboid(self.b, -24.0, -17.0, 1.0, 1.5, z - 15.0, z - 11.0, rust);
        self.b.mat = MAT_PLAIN;
        let normal = Vec3::new(nx as f32, 0.0, ny as f32);
        let right = Vec3::new(ny as f32, 0.0, -nx as f32);
        let up = Vec3::new(0.0, 1.0, 0.0);
        let upper = fr.at(0.0, 1.8, z + 5.5);
        let lower = fr.at(0.0, 1.8, z - 6.0);
        cyrillic::add_text(self.b, upper, right, up, normal, &WORD_1, 0.43, 0.085, 0.0075, ink);
        cyrillic::add_text(self.b, lower, right, up, normal, &WORD_2, 0.43, 0.105, 0.009, ink);
    }

    // ------------------------------------------------------------ the pylon

    // A place on a pylon, standing or lying: (a, o, h) of its own.
    fn on(&self, p: &Pose, s: &Stand, m: &Lattice, a: f64, o: f64, h: f64) -> Vec3 {
        if s.fate != DOWN {
            return self.v(p.world(a, o, h));
        }
        // on its side beside its feet, crushed: twisted more the higher up, buckled in the middle, its upper part bent askew
        let (dx, dy) = fall(s);
        let way = if hash(s.x, s.y, 9) & 1 == 0 { 1.0 } else { -1.0 };
        let t = (h / m.top).max(0.0).min(1.0);
        let (c, n) = (1.0 - 0.7 * t, (0.25 + 0.75 * t) * way);
        let l = (c * c + n * n).sqrt();
        let (c, n) = (c / l, n / l);
        let q = a * c + o * n;
        let r = o * c - a * n;
        let (kink, along) = Ink::wreck(m, h);
        let (x, y) = (s.x + dx * along - dy * (r + kink), s.y + dy * along + dx * (r + kink));
        let buckle = 52.0 * (1.0 - (h - m.head * 0.62).abs() / 190.0).max(0.0);
        let z = self.ground(x, y) + ((m.half(h) - q) * 0.72).max(-4.0) + buckle + 4.0;
        self.v([x, y, z])
    }

    // How far a fallen pylon's height h lies from its foot, and how far that is bent aside.
    fn wreck(m: &Lattice, h: f64) -> (f64, f64) {
        ((h - m.head * 0.62).max(0.0) * 0.36, m.base + h * 0.95)
    }

    fn member(&self, k: u32, s: &Stand) -> Color {
        if s.fate == DOWN {
            // (crushed together, members of two colours would lie in one plane and flicker)
            return self.pal.hex(STEEL_DARK);
        }
        let h = hash(s.x, s.y, 100 + k) % 16;
        let c = if h == 0 { RUST } else if h == 1 { RUST_DARK } else if h < 5 { STEEL_DARK } else { STEEL };
        self.pal.hex(c)
    }

    fn pylon(&mut self, s: &Stand, holds: &Vec<(f64, f64)>) {
        let m = Lattice::of(s);
        let p = Pose::of(s);
        self.pylon_stops(s, &m);
        if !self.mine(s.x, s.y) {
            return;
        }
        let down = s.fate == DOWN;
        let heavy = s.kind == ANGLE;
        let level = self.level;
        let thick = if level == FAR { 8.0 } else if level == CHUNKED { 6.0 } else { 5.6 } * if heavy { 1.2 } else { 1.0 };
        let corner = [(1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0)];
        // the feet: a block of concrete under each leg, on its own ground
        self.b.mat = MAT_CONCRETE;
        for k in 0..4 {
            let (sa, so) = corner[k];
            let c = p.world(sa * m.base, so * m.base, 0.0);
            let g = self.ground(c[0], c[1]);
            let foot = Pose { x: c[0], y: c[1], z: 0.0, ux: s.ux, uy: s.uy, tip: 0.0, up: 1.0 };
            if level != FAR {
                let col = self.hex(CONCRETE_OLD);
                self.brick(&foot, -15.0, 15.0, -15.0, 15.0, g.min(s.z) - 25.0, (g + 12.0).max(s.z + 8.0), col);
                if down {
                    // what is left of the legs, torn
                    let col = self.hex(RUST_DARK);
                    let from = self.v([c[0], c[1], (g + 12.0).max(s.z + 8.0)]);
                    let (dx, dy) = fall(s);
                    let to = self.v([c[0] + dx * 28.0, c[1] + dy * 28.0, (g + 34.0).max(s.z + 30.0) + (k as f64) * 6.0]);
                    self.b.mat = MAT_PLAIN;
                    self.rod(from, to, 5.0, col);
                    self.b.mat = MAT_CONCRETE;
                }
            }
        }
        self.b.mat = MAT_PLAIN;
        // the levels its panels lie between: closer together towards the top
        let mut levels: Vec<f64> = Vec::new();
        for f in [0.0, 0.3, 0.52, 0.71, 0.87, 1.0] {
            levels.push(m.head * f);
        }
        for h in [m.arm, m.arm + 66.0, m.upper, m.upper + 94.0, m.top] {
            levels.push(h);
        }
        if level == FAR {
            levels = vec![0.0, m.head * 0.36, m.head * 0.7, m.head, m.arm, m.upper, m.top];
        }
        let waist_at = if level == FAR { 3 } else { 5 };
        let n = levels.len() - 1;
        for i in 0..n {
            let (h0, h1) = (levels[i], levels[i + 1]);
            let (w0, w1) = (m.half(h0), m.half(h1));
            let thin = thick * (1.0 - 0.35 * (h0 / m.top));
            for k in 0..4 {
                let (sa, so) = corner[k];
                let (ta, to) = corner[(k + 1) % 4];
                // the leg, rusty from the foot up
                let col = if i == 0 && k % 2 == 0 { self.hex(RUST_DARK) } else { self.member(k as u32 * 40 + i as u32, s) };
                let (from, end) = (self.on(&p, s, &m, sa * w0, so * w0, h0), self.on(&p, s, &m, sa * w1, so * w1, h1));
                self.tube(from, end, thin, thin, if level == FAR { 3 } else { 4 }, col);
                let brace = if level == FAR { 4.2 } else if level == CHUNKED { 3.0 } else { 2.5 };
                let col = self.member(k as u32 * 40 + i as u32 + 11, s);
                if i == 0 {
                    // the lowest panel is left open in the middle, to walk through: two knees up to the middle of the ring above
                    let mid = self.on(&p, s, &m, (sa + ta) * 0.5 * w1, (so + to) * 0.5 * w1, h1);
                    let low = h1 * 0.4;
                    let w = m.half(low);
                    let (x, y) = (self.on(&p, s, &m, sa * w, so * w, low), self.on(&p, s, &m, ta * w, to * w, low));
                    self.rod(x, mid, brace, col);
                    self.rod(y, mid, brace * 0.86, col);
                } else {
                    let (x, y) = (self.on(&p, s, &m, sa * w0, so * w0, h0), self.on(&p, s, &m, ta * w1, to * w1, h1));
                    self.rod(x, y, brace, col);
                    let (x, y) = (self.on(&p, s, &m, ta * w0, to * w0, h0), self.on(&p, s, &m, sa * w1, so * w1, h1));
                    self.rod(x, y, brace * 0.86, col);
                }
                if level == NEAR && i + 1 < n || level != NEAR && (i == 0 || i + 1 == waist_at) {
                    let col = self.member(k as u32 * 40 + i as u32 + 23, s);
                    let (x, y) = (self.on(&p, s, &m, sa * w1, so * w1, h1), self.on(&p, s, &m, ta * w1, to * w1, h1));
                    self.rod(x, y, brace * 1.12, col);
                }
            }
        }
        // the arms: two below, one above on one side
        let arms = [(ARM_OUT, m.arm), (-ARM_OUT, m.arm), (UPPER_OUT, m.upper)];
        for (k, (out, h)) in arms.iter().enumerate() {
            let (out, h) = (*out, *h);
            let side = if out > 0.0 { 1.0 } else { -1.0 };
            let (w, wt) = (m.half(h), m.half(h + 55.0));
            let end = if heavy { 9.0 } else { 3.0 };
            let chord = if level == FAR { 6.0 } else { 3.6 };
            for sa in [-1.0, 1.0] {
                let col = self.member(200 + k as u32 * 7 + if sa > 0.0 { 1 } else { 0 }, s);
                let tip = self.on(&p, s, &m, sa * end, out, h);
                let low = self.on(&p, s, &m, sa * w, side * w, h);
                let high = self.on(&p, s, &m, sa * wt, side * wt, h + 55.0);
                self.rod(low, tip, chord, col);
                if level != FAR {
                    self.rod(high, tip, chord * 0.7, col);
                }
                if level == NEAR {
                    let mid = out * 0.5 + side * w * 0.5;
                    let (a, o) = (sa * (w + end) * 0.5, mid);
                    let under = self.on(&p, s, &m, a, o, h);
                    let over = self.on(&p, s, &m, sa * (wt + end) * 0.5, mid, h + 27.5);
                    self.rod(under, over, 1.8, col);
                    self.rod(low, over, 1.7, col);
                }
            }
            if level != FAR {
                let col = self.member(230 + k as u32, s);
                let (x, y) = (self.on(&p, s, &m, -end - 2.0, out, h), self.on(&p, s, &m, end + 2.0, out, h));
                self.rod(x, y, 3.2, col);
            }
        }
        // the earth wire's clamp on the peak
        if level != FAR && !down {
            let col = self.hex(STEEL_DARK);
            let (x, y) = (self.on(&p, s, &m, 0.0, 0.0, m.top - 12.0), self.on(&p, s, &m, 0.0, 0.0, m.top));
            self.tube(x, y, 3.4, 2.0, 4, col);
        }
        if level != FAR {
            if heavy && !down {
                self.strain(s, &m, &p, holds);
            } else {
                for (out, h) in arms {
                    let top = self.on(&p, s, &m, 0.0, out, h);
                    let low = self.on(&p, s, &m, 0.0, out, h - STRING);
                    self.string(top, low);
                }
            }
        }
        // the plates, on the two faces the line runs through, below the knees
        if !down {
            for way in [-1.0, 1.0] {
                let h = 74.0;
                let w = m.half(h);
                let at = p.world(way * (w + 7.0), way * (w - 26.0), h);
                self.plate(at, way * s.ux, way * s.uy);
                if level == NEAR {
                    let col = self.hex(STEEL_DARK);
                    let (x, y) = (self.on(&p, s, &m, way * (w + 4.0), way * w, h), self.on(&p, s, &m, way * (w + 4.0), way * (w - 30.0), h));
                    self.rod(x, y, 2.0, col);
                }
            }
        }
    }

    // Where the line turns or ends: a string along each wire, and under the arm a loop that takes the current from one to the other.
    fn strain(&mut self, s: &Stand, m: &Lattice, p: &Pose, holds: &Vec<(f64, f64)>) {
        for w in 0..3usize {
            let (out, h) = [(ARM_OUT, m.arm), (-ARM_OUT, m.arm), (UPPER_OUT, m.upper)][w];
            let tip = self.on(p, s, m, 0.0, out, h);
            for (dx, dy) in holds.iter() {
                let end = self.v(s.hold(w, *dx, *dy));
                self.string(tip, end);
            }
            if holds.len() > 1 && self.level == NEAR {
                let col = self.hex(CABLE);
                let (a, b) = (self.v(s.hold(w, holds[0].0, holds[0].1)), self.v(s.hold(w, holds[1].0, holds[1].1)));
                let mut last = a;
                for i in 1..9 {
                    let t = i as f32 / 8.0;
                    let next = a + (b - a) * t - Vec3::new(0.0, 0.46 * 4.0 * t * (1.0 - t), 0.0);
                    self.rod(last, next, 1.6, col);
                    last = next;
                }
            }
        }
    }

    fn pylon_stops(&mut self, s: &Stand, m: &Lattice) {
        let p = Pose::of(s);
        if s.fate == DOWN {
            // the wreck: boxes along it
            let (dx, dy) = fall(s);
            let mut h = 0.0;
            while h < m.top - 40.0 {
                let mid = h + 80.0;
                let (kink, along) = Ink::wreck(m, mid);
                let (x, y) = (s.x + dx * along - dy * kink, s.y + dy * along + dx * kink);
                let z = self.ground(x, y);
                let wide = m.half(mid);
                self.solid(KIND_STAND, x, y, dx, dy, 82.0, wide + 6.0, z - 20.0, z + (wide * 1.3).max(40.0), false);
                h += 160.0;
            }
            for k in 0..4 {
                let (sa, so) = [(1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0)][k];
                let c = p.world(sa * m.base, so * m.base, 0.0);
                self.solid(KIND_STAND, c[0], c[1], s.ux, s.uy, 15.0, 15.0, s.z - 40.0, s.z + 20.0, false);
            }
            return;
        }
        // the four legs, one by one, so that one walks between them
        for k in 0..4 {
            let (sa, so) = [(1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0)][k];
            for (h0, h1) in [(-30.0, 70.0), (70.0, 150.0), (150.0, 270.0)] {
                let (w0, w1): (f64, f64) = (m.half(h0), m.half(h1));
                let w = (w0 + w1) * 0.5;
                let c = p.world(sa * w, so * w, 0.0);
                let half = if h0 < 0.0 { 15.0 } else { 7.0 + (w0 - w1).abs() * 0.5 };
                self.solid(KIND_STAND, c[0], c[1], s.ux, s.uy, half, half, s.z + h0, s.z + h1, h0 > 0.0);
            }
        }
        // the body and the arms stop aircraft
        for (h0, h1) in [(270.0, m.head * 0.7), (m.head * 0.7, m.head), (m.head, m.upper), (m.upper, m.top)] {
            let w = (m.half(h0) + m.half(h1)) * 0.5;
            self.solid(KIND_FENCE, s.x, s.y, s.ux, s.uy, w, w, s.z + h0, s.z + h1, true);
        }
        self.solid(KIND_FENCE, s.x, s.y, s.ux, s.uy, 8.0, ARM_OUT, s.z + m.arm - 8.0, s.z + m.arm + 30.0, true);
        let c = p.world(0.0, UPPER_OUT * 0.5, 0.0);
        self.solid(KIND_FENCE, c[0], c[1], s.ux, s.uy, 8.0, UPPER_OUT * 0.5, s.z + m.upper - 8.0, s.z + m.upper + 30.0, true);
    }

    // ------------------------------------------------------------ the poles

    // A tapered square column with its corners cut, from h0 to h1 of the pose's own, `r0` and `r1` half its width.
    fn column(&mut self, p: &Pose, h0: f64, h1: f64, r0: f64, r1: f64, col: Color, cap: bool) {
        const CUT: [(f64, f64); 8] = [(1.0, 0.6), (0.6, 1.0), (-0.6, 1.0), (-1.0, 0.6), (-1.0, -0.6), (-0.6, -1.0), (0.6, -1.0), (1.0, -0.6)];
        const SQUARE: [(f64, f64); 4] = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
        let ring: &[(f64, f64)] = if self.level == FAR { &SQUARE } else { &CUT };
        let inside = self.v(p.world(0.0, 0.0, (h0 + h1) * 0.5));
        let n = ring.len();
        for k in 0..n {
            let (a, b) = (ring[k], ring[(k + 1) % n]);
            let q = [self.v(p.world(a.0 * r0, a.1 * r0, h0)), self.v(p.world(b.0 * r0, b.1 * r0, h0)), self.v(p.world(b.0 * r1, b.1 * r1, h1)), self.v(p.world(a.0 * r1, a.1 * r1, h1))];
            quad_pts(self.b, q[0], q[1], q[2], q[3], inside, col);
        }
        if cap {
            let c = self.v(p.world(0.0, 0.0, h1));
            for k in 0..n {
                let (a, b) = (ring[k], ring[(k + 1) % n]);
                let (x, y) = (self.v(p.world(a.0 * r1, a.1 * r1, h1)), self.v(p.world(b.0 * r1, b.1 * r1, h1)));
                tri_pts(self.b, c, x, y, inside, col);
            }
        }
    }

    fn pole(&mut self, s: &Stand, holds: &Vec<(f64, f64)>) {
        let p = Pose::of(s);
        let broken = s.fate == DOWN;
        // it stops people, cars and shots: in slices where it leans
        let high = if broken { 95.0 } else { POLE_HIGH };
        let slices = if s.fate == WHOLE || broken { 1 } else { 4 };
        for k in 0..slices {
            let (h0, h1) = (high * k as f64 / slices as f64, high * (k + 1) as f64 / slices as f64);
            let c = p.world(0.0, 0.0, (h0 + h1) * 0.5);
            let half = 8.0 + (s.tip * (h1 - h0)).abs() * 0.5;
            self.solid(KIND_STAND, c[0], c[1], s.ux, s.uy, 8.0, half, if k == 0 { s.z - 30.0 } else { s.z + h0 }, s.z + h1 * p.up, k > 0);
        }
        let near = self.level == NEAR;
        if s.kind == STRUT && !broken {
            self.strut(s, &p, holds);
        }
        if s.kind == KIOSK && !broken {
            self.kiosk_stops(s);
        }
        if !self.mine(s.x, s.y) {
            return;
        }
        if s.kind == KIOSK && !broken {
            self.kiosk(s, &p);
        }
        let h = hash(s.x, s.y, 3);
        let body = self.hex(if h % 3 == 0 { CONCRETE_OLD } else { CONCRETE });
        let foot = self.hex(0x7c786c);
        self.b.mat = MAT_CONCRETE;
        let low = self.ground(s.x, s.y).min(s.z) - s.z - 30.0;
        if self.level == FAR {
            if broken {
                self.column(&p, low, high, 9.5, 8.5, body, true);
            } else {
                self.column(&p, low, POLE_HIGH, 9.5, 7.5, body, true);
                let iron = self.hex(RUST_DARK);
                self.brick(&p, -5.0, 5.0, -38.0, 38.0, POLE_ARM - 9.0, POLE_ARM + 3.0, iron);
            }
            self.b.mat = MAT_PLAIN;
            return;
        }
        let at = |h: f64| 8.6 - 3.1 * (h / POLE_HIGH).max(0.0);
        self.column(&p, low, 34.0, at(0.0), at(34.0), foot, false);
        self.column(&p, 34.0, high, at(34.0), at(high), body, !broken);
        self.b.mat = MAT_PLAIN;
        if broken {
            self.broken(s, &p, at(high));
            return;
        }
        let iron = self.hex(if h % 5 < 2 { RUST } else { STEEL_DARK });
        // the cross-arm, through the pole, and its braces
        self.b.mat = MAT_ENAMEL;
        self.brick(&p, -3.2, 3.2, -37.0, 37.0, POLE_ARM - 5.0, POLE_ARM, iron);
        self.b.mat = MAT_PLAIN;
        if near {
            for side in [-1.0, 1.0] {
                let (x, y) = (self.v(p.world(0.0, side * 24.0, POLE_ARM - 4.0)), self.v(p.world(0.0, side * 4.0, POLE_ARM - 30.0)));
                self.rod(x, y, 1.8, iron);
            }
            // rust has run down from the arm (not on the last pole: there the transformer hangs before it)
            let stain = self.hex(0x8a6a50);
            // (proud of the face, which tapers: nearer to it the two would flicker)
            let low = POLE_ARM - 62.0 - (h % 30) as f64;
            let w = at(low) + 1.3;
            if s.kind != KIOSK {
                self.brick(&p, w - 1.6, w, -2.0, 2.0, low, POLE_ARM - 6.0, stain);
            }
        }
        self.pin(&p, -POLE_OUT);
        self.pin(&p, POLE_OUT);
        self.pin_at(&p, 0.0, POLE_HIGH);
        if s.nest {
            self.nest(s, &p);
        }
    }

    fn strut(&mut self, s: &Stand, p: &Pose, holds: &Vec<(f64, f64)>) {
        let (mut dx, mut dy) = (0.0, 0.0);
        for h in holds.iter() {
            dx += h.0;
            dy += h.1;
        }
        let mut l = (dx * dx + dy * dy).sqrt();
        if l < 0.2 {
            dx = -s.uy;
            dy = s.ux;
            l = 1.0;
        }
        let (dx, dy) = (dx / l, dy / l);
        let (x, y) = (s.x + dx * 108.0, s.y + dy * 108.0);
        let z = self.ground(x, y);
        for (t0, t1, over) in [(0.0, 0.3, false), (0.3, 0.6, true)] {
            let mid = (t0 + t1) * 0.5;
            let (mx, my) = (x + (s.x - x) * mid, y + (s.y - y) * mid);
            self.solid(KIND_STAND, mx, my, dx, dy, 17.0, 6.0, z + (s.z + 205.0 - z) * t0 - if over { 0.0 } else { 20.0 }, z + (s.z + 205.0 - z) * t1, over);
        }
        if !self.mine(s.x, s.y) {
            return;
        }
        self.b.mat = MAT_CONCRETE;
        let col = self.hex(CONCRETE_OLD);
        let from = self.v([x, y, z - 20.0]);
        let to = self.v(p.world(0.0, 0.0, 205.0));
        self.tube(from, to, 7.0, 6.0, 4, col);
        self.b.mat = MAT_PLAIN;
    }

    // Snapped a third of the way up: the reinforcing bars stand out of the stump, and the top lies beside it with its arm.
    fn broken(&mut self, s: &Stand, p: &Pose, r: f64) {
        let (dx, dy) = fall(s);
        let (ex, ey) = (-dy, dx);
        let rust = self.hex(RUST_DARK);
        for k in 0..4 {
            let (a, o) = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)][k];
            let from = p.world(a * r * 0.5, o * r * 0.5, 92.0);
            let kink = [from[0] + dx * (4.0 + 5.0 * k as f64), from[1] + dy * (4.0 + 5.0 * k as f64), from[2] + 17.0 + 3.0 * k as f64];
            let end = [kink[0] + dx * 12.0 + ex * o * 5.0, kink[1] + dy * 12.0 + ey * o * 5.0, kink[2] - 5.0];
            let (x, y, z) = (self.v(from), self.v(kink), self.v(end));
            self.rod(x, y, 1.0, rust);
            self.rod(y, z, 1.0, rust);
        }
        // the top, from just beyond the stump out to where the pole's own would reach
        let lie = |ink: &Ink, along: f64, side: f64, up: f64| {
            let (x, y) = (s.x + dx * along + ex * side, s.y + dy * along + ey * side);
            [x, y, ink.ground(x, y) + up]
        };
        let (from, to) = (lie(self, 20.0, 6.0, 11.0), lie(self, 205.0, -12.0, 8.0));
        let (x, y) = (self.v(from), self.v(to));
        let col = self.hex(CONCRETE);
        self.b.mat = MAT_CONCRETE;
        self.knob(x, y, 7.6, 5.6, 6, col);
        self.b.mat = MAT_PLAIN;
        let iron = self.hex(RUST);
        let (low, high) = (lie(self, 172.0, -44.0, 2.0), lie(self, 172.0, 24.0, 34.0));
        let (x, y) = (self.v(low), self.v(high));
        self.tube(x, y, 3.6, 3.6, 4, iron);
        let pale = self.hex(PALE);
        self.b.mat = MAT_ENAMEL;
        for t in [0.08, 0.92] {
            let at = x + (y - x) * t;
            self.knob(at, at + (x - y).normalized() * 0.02 + Vec3::new(0.0, 0.07, 0.0), 4.0, 2.2, 6, pale);
        }
        self.b.mat = MAT_PLAIN;
        // a length of wire still on it, in loops over the ground
        if self.level == NEAR {
            let col = self.hex(CABLE);
            let mut last = y;
            for i in 1..8 {
                let k = i as f64;
                let next = self.v(lie(self, 172.0 + 22.0 * k, 24.0 + 26.0 * k - 3.0 * k * k, if i == 1 { 8.0 } else { 2.5 }));
                self.rod(last, next, 1.2, col);
                last = next;
            }
        }
    }

    fn nest(&mut self, s: &Stand, p: &Pose) {
        let sticks = self.hex(STICKS);
        let straw = self.hex(0x6b5c40);
        let (x, y) = (self.v(p.world(0.0, 0.0, POLE_HIGH + 2.0)), self.v(p.world(0.0, 0.0, POLE_HIGH + 13.0)));
        self.tube(x, y, 17.0, 28.0, 6, sticks);
        let c = y - Vec3::new(0.0, 0.015, 0.0);
        let rim = |k: usize| {
            let (cs, sn) = [(1.0, 0.0), (0.5, 0.866), (-0.5, 0.866), (-1.0, 0.0), (-0.5, -0.866), (0.5, -0.866)][k % 6];
            self.v(p.world(cs * 27.0, sn * 27.0, POLE_HIGH + 13.0))
        };
        let ring = [rim(0), rim(1), rim(2), rim(3), rim(4), rim(5)];
        for k in 0..6 {
            tri_pts(self.b, c, ring[k], ring[(k + 1) % 6], x, straw);
        }
        if self.level != NEAR {
            return;
        }
        for k in 0..30u32 {
            let h = hash(s.x, s.y, 300 + k);
            let a = (k as f32) * 0.209 + (h % 100) as f32 * 0.004;
            let b = a + 1.3 + ((h >> 8) % 100) as f32 * 0.008;
            let (r0, r1) = (24.0 + ((h >> 16) % 14) as f64, 22.0 + ((h >> 20) % 18) as f64);
            let (z0, z1) = (POLE_HIGH + 4.0 + ((h >> 4) % 12) as f64, POLE_HIGH + 8.0 + ((h >> 12) % 12) as f64);
            let from = self.v(p.world(r0 * fang::math::cos(a) as f64, r0 * fang::math::sin(a) as f64, z0));
            let to = self.v(p.world(r1 * fang::math::cos(b) as f64, r1 * fang::math::sin(b) as f64, z1));
            self.rod(from, to, 1.0, if h & 1 == 0 { sticks } else { straw });
        }
    }

    // ------------------------------------------------------------ the transformer on the last pole

    fn cabinet_of(&self, s: &Stand) -> Pose {
        let (x, y) = (s.x - s.ux * 32.0, s.y - s.uy * 32.0);
        Pose { x: x, y: y, z: self.ground(x, y), ux: s.ux, uy: s.uy, tip: 0.0, up: 1.0 }
    }

    fn kiosk_stops(&mut self, s: &Stand) {
        let c = self.cabinet_of(s);
        self.solid(KIND_STAND, c.x, c.y, s.ux, s.uy, 12.0, 21.0, c.z - 20.0, c.z + 62.0, false);
        let (x, y) = (s.x + s.ux * 24.0, s.y + s.uy * 24.0);
        self.solid(KIND_STAND, x, y, s.ux, s.uy, 17.0, 24.0, s.z + 134.0, s.z + 196.0, true);
    }

    fn kiosk(&mut self, s: &Stand, p: &Pose) {
        let near = self.level == NEAR;
        let (tank, fin, iron) = (self.hex(TANK), self.hex(FIN), self.hex(RUST_DARK));
        self.b.mat = MAT_ENAMEL;
        if self.level == FAR {
            self.brick(p, 9.0, 40.0, -19.0, 19.0, 140.0, 190.0, tank);
            self.b.mat = MAT_PLAIN;
            return;
        }
        // the shelf it stands on
        for o in [-13.0, 13.0] {
            self.brick(p, -9.0, 44.0, o - 2.5, o + 2.5, 134.0, 140.0, iron);
            let (x, y) = (self.v(p.world(40.0, o, 136.0)), self.v(p.world(6.0, o, 96.0)));
            self.rod(x, y, 2.6, iron);
        }
        self.brick(p, 10.0, 39.0, -18.0, 18.0, 140.0, 182.0, tank);
        self.brick(p, 8.0, 41.0, -20.0, 20.0, 182.0, 186.0, fin);
        if near {
            for k in 0..4 {
                let a = 13.0 + 6.5 * k as f64;
                self.brick(p, a, a + 2.5, -25.0, -18.0, 146.0, 176.0, fin);
                self.brick(p, a, a + 2.5, 18.0, 25.0, 146.0, 176.0, fin);
            }
            let stain = self.hex(OIL);
            self.brick(p, 39.0, 39.6, -9.0, -1.0, 141.0, 168.0, stain);
        }
        // three brown bushings, and over them the fuses on an arm of their own
        let brown = self.hex(PORCELAIN);
        for (k, o) in [-12.0, 0.0, 12.0].iter().enumerate() {
            let (x, y) = (self.v(p.world(25.0, *o, 186.0)), self.v(p.world(25.0, *o, 199.0)));
            self.knob(x, y, 4.2, 2.6, if near { 6 } else { 4 }, brown);
            if near {
                let (u, v) = (self.v(p.world(12.0, o * 2.1, 214.0)), self.v(p.world(21.0, o * 2.1, 232.0)));
                if !(s.fate != WHOLE && k == 2) {
                    self.knob(u, v, 3.0, 3.0, 6, brown);
                }
                // from the line down to the fuse, and from the fuse to the bushing
                let wire = self.hex(CABLE);
                let top = if k == 1 { p.world(0.0, 0.0, POLE_HIGH + PIN) } else { p.world(0.0, (k as f64 - 1.0) * POLE_OUT, POLE_ARM + PIN) };
                let knee = self.v(p.world(19.0, o * 2.4, 243.0));
                let top = self.v(top);
                self.rod(top, knee, 1.1, wire);
                self.rod(knee, v, 1.1, wire);
                self.rod(u, y, 1.1, wire);
            }
        }
        self.brick(p, 9.0, 14.0, -30.0, 30.0, 208.0, 213.0, iron);
        self.brick(p, -3.0, 9.0, -2.0, 2.0, 208.0, 213.0, iron);
        // the cables down to the cabinet at the pole's foot
        let c = self.cabinet_of(s);
        let cable = self.hex(CABLE);
        let way = [p.world(14.0, -5.0, 141.0), p.world(-10.0, -5.0, 132.0), p.world(-10.5, -5.0, 88.0), [c.x + s.ux * 2.0 + s.uy * 5.0, c.y + s.uy * 2.0 - s.ux * 5.0, c.z + 58.0]];
        for k in 0..3 {
            let (x, y) = (self.v(way[k]), self.v(way[k + 1]));
            self.rod(x, y, 2.4, cable);
        }
        self.cabinet(&c, 10.0, 20.0, 58.0, 2);
        self.plate(c.world(-12.6, 0.0, 34.0), -s.ux, -s.uy);
    }

    // A steel cabinet on a plinth: half its depth along a and its width, its height; rusted as `k` says.
    fn cabinet(&mut self, c: &Pose, deep: f64, wide: f64, high: f64, k: u32) {
        let (body, edge, rust, block) = (self.hex(if k % 2 == 0 { 0x767d70 } else { 0x80786a }), self.hex(FIN), self.hex(RUST), self.hex(CONCRETE_OLD));
        self.b.mat = MAT_CONCRETE;
        self.brick(c, -deep - 4.0, deep + 4.0, -wide - 4.0, wide + 4.0, -24.0, 8.0, block);
        self.b.mat = MAT_ENAMEL;
        self.brick(c, -deep, deep, -wide, wide, 8.0, high, body);
        self.brick(c, -deep - 3.0, deep + 3.0, -wide - 3.0, wide + 3.0, high, high + 4.0, edge);
        if self.level == NEAR {
            // the doors, their handles, and rust along the foot
            self.brick(c, -deep - 0.8, -deep, -0.8, 0.8, 10.0, high - 2.0, edge);
            self.brick(c, -deep - 2.0, -deep, 3.0, 6.0, high * 0.55, high * 0.55 + 9.0, edge);
            self.brick(c, -deep - 0.6, -deep, -wide + 2.0, -wide * 0.2, 8.5, 17.0, rust);
            self.brick(c, deep, deep + 0.6, -wide + 6.0, wide - 9.0, 8.5, 21.0, rust);
        }
        self.b.mat = MAT_PLAIN;
    }

    // ------------------------------------------------------------ the gantry

    fn gantry(&mut self, s: &Stand, holds: &Vec<(f64, f64)>) {
        let p = Pose::of(s);
        const POST: f64 = 152.0;
        for side in [-1.0, 1.0] {
            let c = p.world(0.0, side * POST, 0.0);
            self.solid(KIND_STAND, c[0], c[1], s.ux, s.uy, 14.0, 14.0, s.z - 40.0, s.z + 285.0, false);
        }
        self.solid(KIND_FENCE, s.x, s.y, s.ux, s.uy, 14.0, POST + 14.0, s.z + 256.0, s.z + 284.0, true);
        if !self.mine(s.x, s.y) {
            return;
        }
        let level = self.level;
        let chord = if level == FAR { 6.5 } else { 3.4 };
        let beam = GANTRY_HIGH;
        // (its members cross in one plane here and there: all of one colour, or they would flicker)
        for side in [-1.0, 1.0] {
            let c = p.world(0.0, side * POST, 0.0);
            let low = self.ground(c[0], c[1]).min(s.z) - s.z;
            if level != FAR {
                let col = self.hex(CONCRETE_OLD);
                self.b.mat = MAT_CONCRETE;
                self.brick(&p, -19.0, 19.0, side * POST - 19.0, side * POST + 19.0, low - 30.0, 9.0, col);
                self.b.mat = MAT_PLAIN;
            }
            let at = |ink: &Ink, a: f64, o: f64, h: f64| ink.v(p.world(a, side * POST + o, h));
            let corner = [(1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0)];
            for k in 0..4 {
                let (a, o) = corner[k];
                let col = self.hex(STEEL_DARK);
                let (x, y) = (at(self, a * 11.0, o * 11.0, low), at(self, a * 9.0, o * 9.0, beam + 16.0));
                self.rod(x, y, chord, col);
            }
            if level != FAR {
                let steps = if level == NEAR { 6 } else { 3 };
                for i in 0..steps {
                    let (h0, h1) = (beam * i as f64 / steps as f64, beam * (i + 1) as f64 / steps as f64);
                    for k in 0..4 {
                        let (a, o) = corner[k];
                        let (b, q) = corner[(k + 1) % 4];
                        let col = self.hex(STEEL_DARK);
                        let (x, y) = (at(self, a * 10.0, o * 10.0, h0), at(self, b * 10.0, q * 10.0, h1));
                        if i % 2 == 0 {
                            self.rod(x, y, 1.9, col);
                        } else {
                            let (x, y) = (at(self, b * 10.0, q * 10.0, h0), at(self, a * 10.0, o * 10.0, h1));
                            self.rod(x, y, 1.6, col);
                        }
                    }
                }
                // a lightning rod
                let col = self.hex(STEEL_DARK);
                let (x, y) = (at(self, 0.0, 0.0, beam + 16.0), at(self, 0.0, 0.0, beam + 92.0));
                self.tube(x, y, 3.0, 1.0, 4, col);
            }
        }
        // the beam
        let ends = POST + 14.0;
        // (just outside the posts, which narrow from 11 to 9: through them the two would flicker)
        for (a, h) in [(13.0, -8.0), (-13.0, -8.0), (13.0, 8.0), (-13.0, 8.0)] {
            let col = self.hex(STEEL_DARK);
            let (x, y) = (self.v(p.world(a, -ends, beam + h)), self.v(p.world(a, ends, beam + h)));
            self.rod(x, y, chord * 1.18, col);
        }
        if level == FAR {
            return;
        }
        let n = if level == NEAR { 8 } else { 4 };
        for i in 0..n {
            let (o0, o1) = (-ends + 2.0 * ends * i as f64 / n as f64, -ends + 2.0 * ends * (i + 1) as f64 / n as f64);
            let col = self.hex(STEEL_DARK);
            for a in [-13.0, 13.0] {
                let (h0, h1) = if i % 2 == 0 { (-8.0, 8.0) } else { (8.0, -8.0) };
                let (x, y) = (self.v(p.world(a, o0, beam + h0)), self.v(p.world(a, o1, beam + h1)));
                self.rod(x, y, 2.25, col);
            }
        }
        // the three strings, out to where the line's wires start
        for w in 0..3 {
            let o = (w as f64 - 1.0) * GANTRY_OUT;
            let col = self.hex(STEEL_DARK);
            self.brick(&p, -10.0, 10.0, o - 3.0, o + 3.0, beam - 3.0, beam + 3.0, col);
            for (dx, dy) in holds.iter() {
                let (x, y) = (self.v(p.world(0.0, o, beam)), self.v(s.hold(w, *dx, *dy)));
                self.string(x, y);
            }
        }
    }

    // A stub of wire at a stand's end of a wire that has parted.
    fn stubs(&mut self, power: &Power, i: usize) {
        if self.level != NEAR || !self.mine(power.stands[i].x, power.stands[i].y) {
            return;
        }
        for span in power.spans.iter() {
            if span.parted == 0 || (span.a as usize != i && span.b as usize != i) {
                continue;
            }
            for w in 0..power.wires(span) {
                if span.parted & (1u8 << w) == 0 {
                    continue;
                }
                let (p, q) = power.ends(span, w);
                let (from, to) = if span.a as usize == i { (p, q) } else { (q, p) };
                let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
                let l = (dx * dx + dy * dy).sqrt().max(1.0);
                let (dx, dy) = (dx / l, dy / l);
                let col = self.hex(CABLE);
                let knee = [from[0] + dx * 14.0, from[1] + dy * 14.0, from[2] - 22.0];
                let end = [knee[0] + dx * 3.0, knee[1] + dy * 3.0, knee[2] - 34.0 - 7.0 * w as f64];
                let (a, b, c) = (self.v(from), self.v(knee), self.v(end));
                self.rod(a, b, 1.2, col);
                self.rod(b, c, 1.2, col);
            }
        }
    }

    fn stand(&mut self, s: &Stand, holds: &Vec<(f64, f64)>) {
        self.b.mat = MAT_PLAIN;
        if s.kind == PYLON || s.kind == ANGLE {
            self.pylon(s, holds);
        } else if s.kind == GANTRY {
            self.gantry(s, holds);
        } else if s.kind == POLE || s.kind == STRUT || s.kind == KIOSK {
            self.pole(s, holds);
        }
        self.b.mat = MAT_PLAIN;
    }

    // ------------------------------------------------------------ the yard

    // A pose in the yard at (a, o), standing on its own ground.
    fn spot(&self, y: &Yard, a: f64, o: f64) -> Pose {
        let p = Pose { x: y.x, y: y.y, z: y.z, ux: y.ux, uy: y.uy, tip: 0.0, up: 1.0 };
        let w = p.world(a, o, 0.0);
        Pose { x: w[0], y: w[1], z: self.ground(w[0], w[1]), ux: y.ux, uy: y.uy, tip: 0.0, up: 1.0 }
    }

    // A transformer: its tank on a plinth, radiators along both sides, the drum of spare oil over it, three tall bushings.
    fn transformer(&mut self, y: &Yard, side: f64) {
        let c = self.spot(y, TRAFO_A, side * TRAFO_O);
        self.solid(KIND_STAND, c.x, c.y, y.ux, y.uy, 66.0, 58.0, y.low - 40.0, c.z + 118.0, false);
        if !self.mine(c.x, c.y) {
            return;
        }
        let near = self.level == NEAR;
        let k = hash(c.x, c.y, 5);
        let (tank, fin, rust, block) = (self.hex(TANK), self.hex(FIN), self.hex(RUST), self.hex(CONCRETE_OLD));
        self.b.mat = MAT_CONCRETE;
        self.brick(&c, -66.0, 66.0, -48.0, 48.0, y.low - 40.0 - c.z, 14.0, block);
        self.b.mat = MAT_ENAMEL;
        self.brick(&c, -54.0, 54.0, -30.0, 30.0, 14.0, 104.0, tank);
        self.brick(&c, -58.0, 58.0, -34.0, 34.0, 104.0, 111.0, fin);
        // radiators: thin plates side by side, between two pipes
        for o in [-1.0, 1.0] {
            let n = if near { 11 } else if self.level == CHUNKED { 5 } else { 0 };
            for i in 0..n {
                let a = -46.0 + 92.0 * i as f64 / (n - 1) as f64;
                self.brick(&c, a - 1.8, a + 1.8, o * 36.0, o * 54.0, 26.0, 92.0, if (k >> i) & 7 == 0 { rust } else { fin });
            }
            if n > 0 {
                for h in [32.0, 86.0] {
                    let (p, q) = (self.v(c.world(-50.0, o * 45.0, h)), self.v(c.world(50.0, o * 45.0, h)));
                    self.rod(p, q, 3.4, tank);
                    for a in [-50.0, 50.0] {
                        let (p, q) = (self.v(c.world(a, o * 45.0, h)), self.v(c.world(a, o * 28.0, h)));
                        self.rod(p, q, 3.4, tank);
                    }
                }
            } else {
                self.brick(&c, -46.0, 46.0, o * 36.0, o * 54.0, 26.0, 92.0, fin);
            }
        }
        // the conservator, on two brackets over the lid, and its pipe
        let drum = self.hex(0x72796a);
        for a in [-44.0, -20.0] {
            self.brick(&c, a - 2.0, a + 2.0, 20.0, 26.0, 111.0, 134.0, fin);
        }
        let (p, q) = (self.v(c.world(-62.0, 23.0, 144.0)), self.v(c.world(-2.0, 23.0, 144.0)));
        self.knob(p, q, 14.0, 14.0, 6, drum);
        let (p, q) = (self.v(c.world(-8.0, 23.0, 134.0)), self.v(c.world(10.0, 8.0, 111.0)));
        self.rod(p, q, 2.8, drum);
        // the bushings: brown porcelain in ribs, a cap of metal
        let (brown, cap) = (self.hex(PORCELAIN), self.hex(STEEL));
        for i in 0..3 {
            let a = BUSHINGS * (i as f64 - 1.0);
            let col = if (k >> (i * 3)) % 5 == 0 { self.hex(PALE) } else { brown };
            let (p, q) = (self.v(c.world(a, -10.0, 111.0)), self.v(c.world(a, -10.0, BUSHING_TOP - 8.0)));
            self.tube(p, q, 5.0, 3.2, 6, col);
            if near {
                for r in 0..5 {
                    let h = 116.0 + 8.0 * r as f64;
                    let (p, q) = (self.v(c.world(a, -10.0, h)), self.v(c.world(a, -10.0, h + 3.5)));
                    self.knob(p, q, 9.0 - r as f64 * 0.7, 5.5, 6, col);
                }
            }
            let (p, q) = (self.v(c.world(a, -10.0, BUSHING_TOP - 8.0)), self.v(c.world(a, -10.0, BUSHING_TOP)));
            self.knob(p, q, 4.6, 3.0, 6, cap);
        }
        if near {
            // rust from the lid and along the foot, oil down one side, the plate
            let oil = self.hex(OIL);
            for i in 0..4u32 {
                let a = -46.0 + ((k >> (i * 5)) % 88) as f64;
                let way = if i % 2 == 0 { 1.0 } else { -1.0 };
                self.brick(&c, a, a + 4.0 + (i as f64), way * 30.0, way * (30.5 + 0.1 * i as f64), 64.0 - 9.0 * i as f64, 103.0, if i == 0 { oil } else { rust });
            }
            self.brick(&c, 54.0, 54.6, -30.0, 30.0, 14.0, 24.0, rust);
            self.plate(c.world(56.0, 0.0, 66.0), y.ux, y.uy);
        }
        self.b.mat = MAT_PLAIN;
    }

    // A post insulator that holds a busbar at `top`: a steel column on a block, porcelain over it.
    fn post(&mut self, y: &Yard, a: f64, o: f64, top: f64) {
        let c = self.spot(y, a, o);
        self.solid(KIND_STAND, c.x, c.y, y.ux, y.uy, 9.0, 9.0, c.z - 30.0, top, false);
        if !self.mine(c.x, c.y) || self.level == FAR {
            return;
        }
        let (block, iron, brown) = (self.hex(CONCRETE_OLD), self.hex(STEEL_DARK), self.hex(PORCELAIN));
        self.b.mat = MAT_CONCRETE;
        self.brick(&c, -10.0, 10.0, -10.0, 10.0, -30.0, 12.0, block);
        self.b.mat = MAT_ENAMEL;
        let h = top - c.z;
        let (p, q) = (self.v(c.world(0.0, 0.0, 12.0)), self.v(c.world(0.0, 0.0, h - 46.0)));
        self.tube(p, q, 6.0, 5.0, 4, iron);
        let (p, q) = (self.v(c.world(0.0, 0.0, h - 46.0)), self.v(c.world(0.0, 0.0, h - 3.0)));
        self.tube(p, q, 3.6, 3.0, 6, brown);
        if self.level == NEAR {
            for r in 0..5 {
                let z = h - 42.0 + 8.0 * r as f64;
                let (p, q) = (self.v(c.world(0.0, 0.0, z)), self.v(c.world(0.0, 0.0, z + 3.5)));
                self.knob(p, q, 8.0, 5.0, 6, brown);
            }
        }
        self.b.mat = MAT_PLAIN;
    }

    // A conductor of the yard from one point to another, hanging `sag` in the middle.
    fn lead(&mut self, p: [f64; 3], q: [f64; 3], sag: f64) {
        if !self.mine((p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5) || self.level == FAR {
            return;
        }
        let col = self.hex(0x4a4b46);
        let n = if self.level == NEAR { 6 } else { 2 };
        let mut last = self.v(p);
        for i in 1..n + 1 {
            let t = i as f64 / n as f64;
            let next = self.v([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t - 4.0 * sag * t * (1.0 - t)]);
            self.rod(last, next, 1.7, col);
            last = next;
        }
    }

    // The busbars: three tubes across the yard, from them up to the gantry and down to the transformers.
    fn busbars(&mut self, y: &Yard, gantry: Option<&Stand>) {
        let high = y.z + BUS_HIGH;
        let flat = Pose { x: y.x, y: y.y, z: 0.0, ux: y.ux, uy: y.uy, tip: 0.0, up: 1.0 };
        for w in 0..3 {
            let a = BUS_A + BUS_GAP * w as f64;
            for o in [-BUS_OUT, 0.0, BUS_OUT] {
                self.post(y, a, o, high);
            }
            // (in two lengths, so that each is drawn by a chunk it is near)
            for (o0, o1) in [(-BUS_OUT - 16.0, 0.0), (0.0, BUS_OUT + 16.0)] {
                let (p, q) = (flat.world(a, o0, high), flat.world(a, o1, high));
                if self.mine((p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5) && self.level != FAR {
                    let col = self.hex(0x9a9a8e);
                    let (p, q) = (self.v(p), self.v(q));
                    self.b.mat = MAT_ENAMEL;
                    self.tube(p, q, 3.2, 3.2, 4, col);
                    self.b.mat = MAT_PLAIN;
                }
            }
            let o = (w as f64 - 1.0) * GANTRY_OUT;
            if let Some(g) = gantry {
                let from = Pose::of(g).world(-9.0, o, GANTRY_HIGH - 8.0);
                self.lead(from, flat.world(a, o + 9.0, high), 14.0);
            }
        }
        for side in [-1.0, 1.0] {
            let c = self.spot(y, TRAFO_A, side * TRAFO_O);
            for i in 0..3 {
                let top = c.world(BUSHINGS * (i as f64 - 1.0), -10.0, BUSHING_TOP);
                self.lead(flat.world(BUS_A + BUS_GAP * i as f64, side * TRAFO_O - 10.0 + 17.0 * (i as f64 - 1.0), high), top, 8.0);
            }
        }
    }

    // Gravel under the transformers, black where their oil has run. In squares of the world's own, each the ground's shape.
    fn gravel(&mut self, y: &Yard) {
        if self.level == FAR {
            return;
        }
        const CELL: f64 = 40.0;
        let reach = 560.0;
        let (x0, x1) = (((y.x - reach) / CELL).floor() as i32, ((y.x + reach) / CELL).floor() as i32);
        let (y0, y1) = (((y.y - reach) / CELL).floor() as i32, ((y.y + reach) / CELL).floor() as i32);
        self.b.mat = MAT_DIRT;
        for j in y0..y1 + 1 {
            for i in x0..x1 + 1 {
                let (mx, my) = ((i as f64 + 0.5) * CELL, (j as f64 + 0.5) * CELL);
                let (a, o) = ((mx - y.x) * y.ux + (my - y.y) * y.uy, -(mx - y.x) * y.uy + (my - y.y) * y.ux);
                // all over the yard, ragged where it runs under the fence
                let ragged = (hash(mx, my, 21) % 36) as f64;
                if !self.mine(mx, my) || a.abs() > YARD.0 - 34.0 + ragged || o.abs() > YARD.1 - 34.0 + ragged {
                    continue;
                }
                let col = self.hex([GRAVEL, 0x87817a, 0x8d877b, 0x86806f][(hash(mx, my, 22) % 4) as usize]);
                let p = |ink: &Ink, di: f64, dj: f64| {
                    let (x, y) = ((i as f64 + di) * CELL, (j as f64 + dj) * CELL);
                    // (the square's far edge is taken a hair inside, where it is still this chunk's ground)
                    let (gx, gy) = (x - di * 0.01, y - dj * 0.01);
                    ink.v([x, y, ink.ground(gx, gy) + 2.0])
                };
                let (p0, p1, p2, p3) = (p(self, 0.0, 0.0), p(self, 1.0, 0.0), p(self, 1.0, 1.0), p(self, 0.0, 1.0));
                let below = (p0 + p2) * 0.5 - Vec3::new(0.0, 1.0, 0.0);
                quad_pts(self.b, p0, p1, p2, p3, below, col);
            }
        }
        // the oil
        self.b.mat = MAT_PLAIN;
        for (n, side) in [(0u32, -1.0), (1, 1.0)] {
            for spot in 0..3u32 {
                let h = hash(y.x + side * 91.0, y.y, 30 + spot);
                let c = self.spot(y, TRAFO_A + (h % 130) as f64 - 65.0, side * TRAFO_O + side * (((h >> 9) % 70) as f64 - 14.0));
                if !self.mine(c.x, c.y) {
                    continue;
                }
                let col = self.hex(if spot == 0 { 0x3d382f } else { 0x5c564b });
                let up = 4.6 + 0.9 * spot as f64 + 0.3 * n as f64;
                let rim = |ink: &Ink, k: u32| {
                    let r = (18.0 + (hash(c.x, c.y, k % 9) % 50) as f64) * if spot == 0 { 1.25 } else { 0.6 };
                    let angle = (k % 9) as f32 * 0.698;
                    let (x, y) = (c.x + r * fang::math::cos(angle) as f64, c.y + r * fang::math::sin(angle) as f64);
                    ink.v([x, y, ink.ground(x, y) + up])
                };
                let mid = self.v([c.x, c.y, c.z + up]);
                for k in 0..9 {
                    let (p, q) = (rim(self, k), rim(self, k + 1));
                    tri_pts(self.b, mid, p, q, mid - Vec3::new(0.0, 1.0, 0.0), col);
                }
            }
        }
    }

    // One panel of chain-link between two concrete posts, from p to q of the yard (a, o). `bent`: its wire and posts pushed down, outwards.
    fn panel(&mut self, y: &Yard, p: (f64, f64), q: (f64, f64), out: (f64, f64), bent: bool) {
        let (s, e) = (self.spot(y, p.0, p.1), self.spot(y, q.0, q.1));
        let (mx, my) = ((s.x + e.x) * 0.5, (s.y + e.y) * 0.5);
        let (dx, dy) = (e.x - s.x, e.y - s.y);
        let l = (dx * dx + dy * dy).sqrt().max(1.0);
        if !bent {
            self.solid(KIND_FENCE, mx, my, dx / l, dy / l, l * 0.5 + 2.0, 4.0, s.z.min(e.z) - 20.0, s.z.max(e.z) + 84.0, false);
        }
        let owns = self.mine(mx, my);
        if !owns || self.level == FAR {
            return;
        }
        let (steel, barb, post) = (self.hex(0x737a73), self.hex(0x55483e), self.hex(CONCRETE_OLD));
        let (nx, ny) = (out.0 * y.ux - out.1 * y.uy, out.0 * y.uy + out.1 * y.ux);
        // t along it, h up the whole fence, so far outwards as a bent one has gone over
        let at = |ink: &Ink, t: f64, h: f64| {
            let sag = if bent { 1.0 - (2.0 * t - 1.0) * (2.0 * t - 1.0) } else { 0.0 };
            let low = 1.0 - 0.78 * sag;
            let lean = h * 0.85 * sag;
            ink.v([s.x + dx * t + nx * lean, s.y + dy * t + ny * lean, s.z + (e.z - s.z) * t + h * low])
        };
        self.b.mat = MAT_CONCRETE;
        for c in [s, e] {
            self.brick(&c, -4.5, 4.5, -4.5, 4.5, -24.0, 82.0, post);
        }
        self.b.mat = MAT_PLAIN;
        let near = self.level == NEAR;
        let cuts = if bent { 4 } else { 1 };
        for h in [7.0, 40.0, 70.0] {
            for i in 0..cuts {
                let (x, z) = (at(self, i as f64 / cuts as f64, h), at(self, (i + 1) as f64 / cuts as f64, h));
                self.rod(x, z, 1.1, steel);
            }
        }
        for h in [78.0, 84.0] {
            for i in 0..cuts {
                let (x, z) = (at(self, i as f64 / cuts as f64, h), at(self, (i + 1) as f64 / cuts as f64, h));
                self.rod(x, z, 0.6, barb);
            }
        }
        if !near {
            return;
        }
        let n = 12;
        for i in 0..n {
            let (t0, t1) = (i as f64 / n as f64, (i + 1) as f64 / n as f64);
            let mid = (t0 + t1) * 0.5;
            // (two halves of each: the diamonds)
            for (h0, h1) in [(7.0, 38.5), (38.5, 70.0)] {
                let (a, b) = (at(self, t0, h0), at(self, mid, h1));
                let c = at(self, t1, h0);
                self.rod(a, b, 0.45, steel);
                self.rod(c, b, 0.45, steel);
            }
        }
    }

    fn fence(&mut self, y: &Yard) {
        let (l, w) = YARD;
        const GATE: f64 = 70.0;
        let h = hash(y.x, y.y, 40);
        // each run: from, to, outwards
        let runs: [((f64, f64), (f64, f64), (f64, f64)); 5] = [
            ((-l, -w), (l, -w), (0.0, -1.0)),
            ((l, -w), (l, w), (1.0, 0.0)),
            ((l, w), (-l, w), (0.0, 1.0)),
            ((-l, w), (-l, GATE), (-1.0, 0.0)),
            ((-l, -GATE), (-l, -w), (-1.0, 0.0)),
        ];
        for (r, (p, q, out)) in runs.iter().enumerate() {
            let long = (q.0 - p.0).abs() + (q.1 - p.1).abs();
            let n = (long / 108.0).round().max(1.0) as usize;
            for k in 0..n {
                let at = |k: usize| (p.0 + (q.0 - p.0) * k as f64 / n as f64, p.1 + (q.1 - p.1) * k as f64 / n as f64);
                let bent = r == 2 && k == 1 + (h as usize % (n - 2).max(1));
                self.panel(y, at(k), at(k + 1), *out, bent);
                if k == n / 2 && !bent && r < 3 || r == 3 && k + 1 == n {
                    let mid = self.spot(y, (at(k).0 + at(k + 1).0) * 0.5 + out.0 * 4.0, (at(k).1 + at(k + 1).1) * 0.5 + out.1 * 4.0);
                    if self.mine(mid.x, mid.y) {
                        self.plate(mid.world(0.0, 0.0, 50.0), out.0 * y.ux - out.1 * y.uy, out.0 * y.uy + out.1 * y.ux);
                    }
                }
            }
        }
        // the gate: two posts, one leaf standing open into the yard, the other gone
        let (s, e) = (self.spot(y, -l, -GATE), self.spot(y, -l + 122.0, -GATE - 24.0));
        self.solid(KIND_FENCE, (s.x + e.x) * 0.5, (s.y + e.y) * 0.5, y.ux, y.uy, 64.0, 5.0, s.z.min(e.z) - 20.0, s.z + 80.0, false);
        for side in [-1.0, 1.0] {
            let c = self.spot(y, -l, side * GATE);
            self.solid(KIND_STAND, c.x, c.y, y.ux, y.uy, 7.0, 7.0, c.z - 20.0, c.z + 96.0, false);
            if self.mine(c.x, c.y) && self.level != FAR {
                let iron = self.hex(RUST_DARK);
                self.b.mat = MAT_ENAMEL;
                self.brick(&c, -6.0, 6.0, -6.0, 6.0, -24.0, 98.0, iron);
                self.b.mat = MAT_PLAIN;
            }
        }
        if self.mine(s.x, s.y) && self.level != FAR {
            let iron = self.hex(0x6b4a38);
            let at = |ink: &Ink, t: f64, h: f64| ink.v([s.x + (e.x - s.x) * t, s.y + (e.y - s.y) * t, s.z + (e.z - s.z) * t + h - 7.0 * t]);
            for h in [16.0, 76.0] {
                let (p, q) = (at(self, 0.06, h), at(self, 1.0, h));
                self.rod(p, q, 3.0, iron);
            }
            for t in [0.06, 0.37, 0.68, 1.0] {
                let (p, q) = (at(self, t, 14.0), at(self, t, 78.0));
                self.rod(p, q, 2.6, iron);
            }
            if self.level == NEAR {
                for k in 0..3 {
                    let t = 0.06 + 0.31 * k as f64;
                    let (p, q) = (at(self, t, 18.0), at(self, t + 0.31, 74.0));
                    self.rod(p, q, 1.2, iron);
                    let (p, q) = (at(self, t, 74.0), at(self, t + 0.31, 18.0));
                    self.rod(p, q, 1.0, iron);
                }
            }
        }
    }

    fn yard(&mut self, y: &Yard, gantry: Option<&Stand>) {
        self.gravel(y);
        for side in [-1.0, 1.0] {
            self.transformer(y, side);
        }
        self.busbars(y, gantry);
        for (k, (a, o)) in [(-236.0, -130.0), (-236.0, -20.0), (-250.0, 176.0)].iter().enumerate() {
            let c = self.spot(y, *a, *o);
            let (deep, wide, high) = if k == 2 { (22.0, 46.0, 88.0) } else { (17.0, 34.0, 76.0) };
            self.solid(KIND_STAND, c.x, c.y, y.ux, y.uy, deep + 3.0, wide + 3.0, c.z - 30.0, c.z + high + 4.0, false);
            if self.mine(c.x, c.y) {
                self.cabinet(&c, deep, wide, high, k as u32);
                if k == 1 {
                    self.plate(c.world(-deep - 2.0, 0.0, 46.0), -y.ux, -y.uy);
                }
            }
        }
        self.fence(y);
        self.b.mat = MAT_PLAIN;
    }
}

const TRAFO_A: f64 = 30.0; // the transformers' middles, along the yard and to either side
const TRAFO_O: f64 = 138.0;
const BUSHINGS: f64 = 36.0; // from one of a transformer's bushings to the next
const BUSHING_TOP: f64 = 164.0;
const BUS_A: f64 = 172.0; // the first busbar, and from one to the next
const BUS_GAP: f64 = 42.0;
const BUS_OUT: f64 = 224.0;
const BUS_HIGH: f64 = 212.0;

// The gantry that stands in a yard.
fn gantry_of(p: &Power, y: &Yard) -> Option<usize> {
    p.stands.iter().position(|s| s.kind == GANTRY && (s.x - y.x).abs() < YARD.0 && (s.y - y.y).abs() < YARD.0)
}

// How far from its foot a stand can reach.
fn reach(s: &Stand) -> f64 {
    if s.kind <= ANGLE {
        if s.fate == DOWN { ARM + TOP + s.tall } else { 160.0 }
    } else if s.kind == GANTRY {
        200.0
    } else {
        300.0
    }
}

fn near(cx: i32, cy: i32, x: f64, y: f64, r: f64) -> bool {
    (x - (cx as f64) * 1000.0 - 500.0).abs().max((y - (cy as f64) * 1000.0 - 500.0).abs()) < 500.0 + r
}

pub fn add(b: &mut Batch, obs: &mut Vec<Obstacle>, keep: &mut Vec<[f64; 6]>, hn: &[f32; 121], seed: &Seed, power: &Power, pal: &Pal, cx: i32, cy: i32, detail: bool) {
    let mut ink = Ink { b: b, obs: obs, pal: pal, seed: seed, hn: Some(hn), flat: None, cx: cx, cy: cy, level: if detail { NEAR } else { CHUNKED } };
    for y in power.yards.iter() {
        if !near(cx, cy, y.x, y.y, 600.0) {
            continue;
        }
        let gantry = gantry_of(power, y).map(|i| &power.stands[i]);
        ink.yard(y, gantry);
        // nothing grows among the transformers
        keep.push([y.x, y.y, y.ux, y.uy, YARD.0 + 30.0, YARD.1 + 30.0]);
    }
    for (i, s) in power.stands.iter().enumerate() {
        if !near(cx, cy, s.x, s.y, reach(s)) {
            continue;
        }
        let holds = if s.kind == PYLON || s.kind == POLE { Vec::new() } else { neighbours(power, i) };
        ink.stand(s, &holds);
        ink.stubs(power, i);
    }
    ink.b.mat = MAT_PLAIN;
}

// Stands whose feet are in chunk (cx, cy), as they are seen from beyond the chunks, from the chunk's corner.
pub fn far_stands(seed: &Seed, power: &Power, list: &[u32], pal: &Pal, cx: i32, cy: i32) -> Batch {
    let mut b = Batch::new();
    let mut obs: Vec<Obstacle> = Vec::new();
    let mut ink = Ink { b: &mut b, obs: &mut obs, pal: pal, seed: seed, hn: None, flat: None, cx: cx, cy: cy, level: FAR };
    for i in list.iter() {
        ink.stand(&power.stands[*i as usize], &Vec::new());
    }
    b
}

// A yard with its gantry from beyond the chunks, a piece for each chunk.
pub fn far_yard(seed: &Seed, power: &Power, yard: usize, pal: &Pal) -> Vec<Piece> {
    let y = &power.yards[yard];
    let gantry = gantry_of(power, y).map(|i| &power.stands[i]);
    let at = |v: f64| (v / 1000.0).floor() as i32;
    let mut out: Vec<Piece> = Vec::new();
    let mut obs: Vec<Obstacle> = Vec::new();
    for cy in at(y.y - 600.0)..at(y.y + 600.0) + 1 {
        for cx in at(y.x - 600.0)..at(y.x + 600.0) + 1 {
            let mut b = Batch::new();
            {
                let mut ink = Ink { b: &mut b, obs: &mut obs, pal: pal, seed: seed, hn: None, flat: None, cx: cx, cy: cy, level: FAR };
                ink.yard(y, gantry);
                if let Some(s) = gantry {
                    ink.stand(s, &Vec::new());
                }
            }
            if b.positions.len() > 0 {
                out.push(Piece { cx: cx, cy: cy, batch: b });
            }
        }
    }
    out
}

// Every kind of stand, every fate and a yard, made by hand on level ground of height `z`, all in one batch from chunk (0, 0): for planecheck
// and for looking at what an island's own grid may not have. `level`: 0 from afar, 1 a far chunk, 2 a near one.
pub fn sample(seed: &Seed, pal: &Pal, z: f64, level: u8) -> Batch {
    let mut b = Batch::new();
    let mut obs: Vec<Obstacle> = Vec::new();
    let stand = |kind: u8, x: f64, y: f64, fate: u8| Stand { kind: kind, x: x, y: y, z: z, ux: 1.0, uy: 0.0, tall: 0.0, fate: fate, tip: if fate == worldgen::power::LEANS { 0.14 } else { 0.0 }, nest: kind == POLE && fate == WHOLE };
    let holds = vec![(1.0, 0.0), (-0.8, 0.6)];
    {
        let mut ink = Ink { b: &mut b, obs: &mut obs, pal: pal, seed: seed, hn: None, flat: Some(z), cx: 0, cy: 0, level: level };
        for (k, kind) in [PYLON, ANGLE].iter().enumerate() {
            ink.stand(&stand(*kind, 1500.0 * k as f64, 0.0, WHOLE), &holds);
            ink.stand(&stand(*kind, 1500.0 * k as f64, 2000.0, DOWN), &holds);
        }
        for (k, kind) in [POLE, STRUT, KIOSK].iter().enumerate() {
            for (j, fate) in [WHOLE, worldgen::power::LEANS, DOWN].iter().enumerate() {
                ink.stand(&stand(*kind, 3000.0 + 700.0 * k as f64, 700.0 * j as f64, *fate), &holds);
            }
        }
        let y = Yard { x: 0.0, y: 5000.0, z: z, ux: 1.0, uy: 0.0, low: z };
        let g = Stand { kind: GANTRY, x: YARD.0 - 60.0, y: 5000.0, z: z, ux: 1.0, uy: 0.0, tall: 0.0, fate: WHOLE, tip: 0.0, nest: false };
        ink.yard(&y, Some(&g));
        ink.stand(&g, &vec![(1.0, 0.0)]);
    }
    b
}
