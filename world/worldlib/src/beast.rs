// beast - what the animals are drawn with (deer.rs, fox.rs, rabbit.rs): a skin of flat planes laid over rings, legs solved from the feet,
// and the way a foot goes. An animal is described in the plane through its middle, in centimetres of a middling one: x towards the
// muzzle, y up from the ground; z goes to the side.

use fang::batch::Batch;
use fang::color::Color;
use fang::math::{cos, sin, Vec3, TWO_PI};

use crate::shapes::{jit, quad_pts, tri_pts, Local};

pub const CM: f32 = 1.0 / 3.0; // of a game unit

pub fn ease(t: f32) -> f32 {
    let t = t.max(0.0).min(1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn blend(a: Color, b: Color, t: f32) -> Color {
    let c = |p: u8, q: u8| mix(p as f32, q as f32, t) as u8;
    Color::rgb(c(a.r, b.r), c(a.g, b.g), c(a.b, b.b))
}

pub type P2 = [f32; 2];

// A place in the plane through the middle of the animal, and which way it is turned there.
#[derive(Clone, Copy)]
pub struct Turned {
    pub x: f32,
    pub y: f32,
    pub c: f32,
    pub s: f32,
}

impl Turned {
    pub fn new(p: P2, angle: f32) -> Turned {
        Turned { x: p[0], y: p[1], c: cos(angle), s: sin(angle) }
    }

    pub fn at(&self, u: f32, v: f32) -> P2 {
        [self.x + self.c * u - self.s * v, self.y + self.s * u + self.c * v]
    }
}

pub const AROUND: usize = 10;
// Half the outline of a section, from the top of it to the bottom: how far out and how high, in parts of its width and height.
const OUTLINE: [P2; 6] = [[0.0, 1.0], [0.46, 0.95], [0.88, 0.73], [1.0, 0.43], [0.68, 0.10], [0.0, 0.0]];

pub type Ring = [Vec3; AROUND];

pub struct Body<'a> {
    pub b: &'a mut Batch,
    pub f: Local,
    pub k: f32, // game units to a centimetre of it
    pub seed: u32,
}

impl<'a> Body<'a> {
    pub fn at(&self, p: P2, z: f32) -> Vec3 {
        self.f.at(p[0] * self.k, p[1] * self.k, z * self.k)
    }

    // No two planes of a coat are quite the same.
    pub fn tone(&self, c: Color, n: u32) -> Color {
        let t = 1.0 + 0.05 * jit(self.seed, n) as f32;
        let v = |x: u8| (x as f32 * t).max(0.0).min(255.0) as u8;
        Color::rgb(v(c.r), v(c.g), v(c.b))
    }

    pub fn ring(&self, t: &Turned, along: f32, top: f32, bottom: f32, wide: f32) -> Ring {
        let mut r = [Vec3::ZERO; AROUND];
        for i in 0..AROUND {
            let (o, side) = if i < 6 { (OUTLINE[i], 1.0) } else { (OUTLINE[AROUND - i], -1.0) };
            r[i] = self.at(t.at(along, mix(bottom, top, o[1])), side * wide * o[0]);
        }
        r
    }

    // The same, set aside: for a tail that sways.
    pub fn ring_beside(&self, t: &Turned, top: f32, bottom: f32, wide: f32, out: f32) -> Ring {
        let mut r = self.ring(t, 0.0, top, bottom, wide);
        for p in r.iter_mut() {
            *p = *p + self.f.side * (0.01 * self.k * out);
        }
        r
    }

    pub fn strip(&mut self, p: &Ring, q: &Ring, n: u32, cols: &[Color; 5]) {
        let inside = (middle(p) + middle(q)) * 0.5;
        for i in 0..AROUND {
            let j = (i + 1) % AROUND;
            let row = if i < 5 { i } else { 9 - i };
            let col = self.tone(cols[row], n * 16 + i as u32);
            quad_pts(self.b, p[i], p[j], q[j], q[i], inside, col);
        }
    }

    pub fn cap(&mut self, p: &Ring, inside: Vec3, cols: &[Color; 5]) {
        let m = middle(p);
        for i in 0..AROUND {
            let row = if i < 5 { i } else { 9 - i };
            tri_pts(self.b, m, p[i], p[(i + 1) % AROUND], inside, cols[row]);
        }
    }

    // A leg's skin through `joints` (a place, half its depth fore and aft, half its width, how far out it is), six-sided.
    pub fn limb(&mut self, joints: &[([f32; 2], f32, f32, f32)], side: f32, n: u32, coat: &Leg) {
        let last = joints.len() - 1;
        let mut old = [Vec3::ZERO; 6];
        let mut from = Vec3::ZERO;
        for i in 0..joints.len() {
            let (p, deep, wide, out) = joints[i];
            let a = joints[if i == 0 { 0 } else { i - 1 }].0;
            let c = joints[(i + 1).min(last)].0;
            let long = ((c[0] - a[0]) * (c[0] - a[0]) + (c[1] - a[1]) * (c[1] - a[1])).sqrt().max(0.01);
            let fore = [-(c[1] - a[1]) / long, (c[0] - a[0]) / long]; // across the bone, forwards
            let mut now = [Vec3::ZERO; 6];
            for j in 0..6 {
                let u = [1.0f32, 0.5, -0.5, -1.0, -0.5, 0.5][j] * deep;
                let v = [0.0f32, 1.0, 1.0, 0.0, -1.0, -1.0][j] * wide;
                now[j] = self.at([p[0] + fore[0] * u, p[1] + fore[1] * u], side * out + v);
            }
            let here = self.at(p, side * out);
            if i > 0 {
                let col = blend(coat.high, coat.low, ease((i as f32 - coat.from) / coat.over));
                for j in 0..6 {
                    let l = (j + 1) % 6;
                    let c = self.tone(col, n * 64 + (i * 6 + j) as u32);
                    quad_pts(self.b, old[j], old[l], now[l], now[j], (from + here) * 0.5, c);
                }
            }
            old = now;
            from = here;
        }
    }

    // The two toes under a pastern; `t` is the foot's place at the fetlock.
    pub fn toes(&mut self, t: &Turned, out: f32, col: Color) {
        for s in [-1.0f32, 1.0] {
            let near = out + s * 0.35;
            let far = out + s * 3.1;
            let mid = out + s * 1.7;
            let inside = self.at(t.at(5.5, -8.5), mid);
            let top = [self.at(t.at(6.6, -5.6), near), self.at(t.at(6.0, -5.8), far - s * 0.5), self.at(t.at(1.4, -6.2), far - s * 0.6), self.at(t.at(1.4, -6.2), near)];
            let sole = [self.at(t.at(11.4, -10.9), near + s * 0.3), self.at(t.at(9.0, -10.9), far), self.at(t.at(1.6, -10.9), far), self.at(t.at(1.6, -10.9), near)];
            for i in 0..4 {
                let j = (i + 1) % 4;
                quad_pts(self.b, top[i], top[j], sole[j], sole[i], inside, col);
            }
            quad_pts(self.b, top[0], top[1], top[2], top[3], inside, col);
            quad_pts(self.b, sole[0], sole[1], sole[2], sole[3], inside, col);
        }
    }

    // A paw on the ground `deep` under `t`: from its heel to its toes, and half its width.
    pub fn paw(&mut self, t: &Turned, out: f32, heel: f32, toe: f32, deep: f32, wide: f32, col: Color) {
        let inside = self.at(t.at((heel + toe) * 0.5, -deep * 0.6), out);
        let long = toe - heel;
        let line = [t.at(heel, -deep), t.at(heel + 0.06 * long, -deep * 0.25), t.at(heel + 0.62 * long, -deep * 0.2), t.at(toe - 0.06 * long, -deep * 0.55), t.at(toe, -deep)];
        let broad = [0.75f32, 0.7, 0.9, 0.8, 0.75];
        let mut near = [Vec3::ZERO; 5];
        let mut far = [Vec3::ZERO; 5];
        for i in 0..5 {
            near[i] = self.at(line[i], out - wide * broad[i]);
            far[i] = self.at(line[i], out + wide * broad[i]);
        }
        for i in 0..5 {
            let j = (i + 1) % 5;
            quad_pts(self.b, near[i], near[j], far[j], far[i], inside, col);
        }
        for r in [near, far] {
            quad_pts(self.b, r[0], r[1], r[2], r[3], inside, col);
            tri_pts(self.b, r[0], r[3], r[4], inside, col);
        }
    }

    // An eye: four corners round a middle that stands out a little (along the head, up, out).
    pub fn eye(&mut self, head: &Turned, s: f32, corners: &[[f32; 3]; 4], peak: [f32; 3], col: Color) {
        let at = |m: &Body, p: [f32; 3]| m.at(head.at(p[0], p[1]), s * p[2]);
        let inside = self.at(head.at(peak[0], 0.0), 0.0);
        let top = at(self, peak);
        for i in 0..4 {
            let (p, q) = (at(self, corners[i]), at(self, corners[(i + 1) % 4]));
            tri_pts(self.b, p, q, top, inside, col);
        }
    }

    // An ear: a leaf folded along its middle, turned `back` from upright, its open side forwards and out.
    pub fn ear(&mut self, head: &Turned, s: f32, e: &Ear, back: f32) {
        let (c, d) = (cos(back), sin(back));
        let [x, y, z] = e.root;
        // up along it, then across it (towards its fore edge) and into the cup
        let place = |m: &Body, t: f32, across: f32, deep: f32| {
            let (u, v) = (x - e.long * t * d * 0.8 + 0.78 * across * c - 0.6 * deep * c, y + e.long * t * c * e.up + 0.78 * across * d - 0.6 * deep * d);
            m.at(head.at(u, v), s * (z + e.long * t * e.out + 0.55 * across - 0.45 * deep))
        };
        let (w, r) = (e.wide, e.base);
        let edge = [place(self, 0.0, -r, 0.0), place(self, 0.0, r, 0.0), place(self, e.broad, w, 0.0), place(self, 1.0, 0.0, 0.0), place(self, e.broad, -w, 0.0)];
        let deep = place(self, e.broad * 0.9, 0.0, 0.55 * w);
        let front = place(self, e.broad, 0.0, -30.0);
        let behind = place(self, e.broad, 0.0, 30.0);
        let shell = (behind - front).normalized() * (0.02 * w * self.k);
        for i in 0..5 {
            let (p, q) = (edge[i], edge[(i + 1) % 5]);
            tri_pts(self.b, p, q, deep, behind, e.inner);
            tri_pts(self.b, p + shell, q + shell, deep + shell, front, e.outer);
        }
    }
}

// The colours of a leg: `low` from joint `from` on, after `over` more.
pub struct Leg {
    pub high: Color,
    pub low: Color,
    pub from: f32,
    pub over: f32,
}

// Where an ear grows from the head (along, up, out), its length, half its width where it is broadest and at the root, how far up that is, how it leans.
pub struct Ear {
    pub root: [f32; 3],
    pub long: f32,
    pub wide: f32,
    pub base: f32,
    pub broad: f32,
    pub up: f32,
    pub out: f32,
    pub inner: Color,
    pub outer: Color,
}

pub fn middle(r: &Ring) -> Vec3 {
    let mut m = Vec3::ZERO;
    for p in r.iter() {
        m = m + *p;
    }
    m * (1.0 / AROUND as f32)
}

// The joint between two bones of lengths `a` and `b` that reach from `p` to `q`, bent forwards; `q` comes nearer when it is out of reach.
pub fn joint(p: P2, q: &mut P2, a: f32, b: f32) -> P2 {
    let (mut dx, mut dy) = (q[0] - p[0], q[1] - p[1]);
    let mut d = (dx * dx + dy * dy).sqrt().max(0.01);
    let most = (a + b) * 0.995;
    if d > most {
        dx *= most / d;
        dy *= most / d;
        d = most;
        *q = [p[0] + dx, p[1] + dy];
    }
    let c = ((a * a + d * d - b * b) / (2.0 * a * d)).max(-1.0).min(1.0);
    let s = (1.0 - c * c).max(0.0).sqrt();
    let (ux, uy) = (dx / d, dy / d);
    [p[0] + a * (ux * c - uy * s), p[1] + a * (ux * s + uy * c)]
}

// The knee and the hock of a hind leg between `hip` and `foot`: the thigh and the cannon stay parallel.
pub fn hind(hip: P2, foot: &mut P2, thigh: f32, shin: f32, cannon: f32) -> (P2, P2) {
    let j = joint(hip, foot, thigh + cannon, shin);
    let knee = between(hip, j, thigh / (thigh + cannon));
    (knee, [foot[0] - (j[0] - knee[0]), foot[1] - (j[1] - knee[1])])
}

pub fn between(a: P2, b: P2, t: f32) -> P2 {
    [mix(a[0], b[0], t), mix(a[1], b[1], t)]
}

// How an animal goes: how far a stride takes it (centimetres), for what part of the stride a foot stands and how high it is lifted, each
// at a walk and at full speed; and the speeds (game units a second) between which the one turns into the other.
pub struct Gait {
    pub long: [f32; 2],
    pub stands: [f32; 2],
    pub lift: [f32; 2],
    pub speeds: [f32; 2],
}

impl Gait {
    // 0 at a walk, 1 at full speed.
    pub fn run(&self, speed: f32) -> f32 {
        ease((speed - self.speeds[0]) / (self.speeds[1] - self.speeds[0]))
    }

    pub fn stride(&self, speed: f32) -> f32 {
        mix(self.long[0], self.long[1], self.run(speed))
    }

    // A foot at `turn` strides.
    pub fn foot(&self, turn: f32, speed: f32) -> Step {
        let run = self.run(speed);
        let p = turn - turn.floor();
        let stands = mix(self.stands[0], self.stands[1], run);
        let reach = self.stride(speed) * stands;
        if p < stands {
            let q = p / stands;
            return Step { ahead: reach * (0.5 - q), high: 0.0, tips: -LEAVES * ease((q - 0.75) * 4.0), hangs: 0.0 };
        }
        let q = (p - stands) / (1.0 - stands);
        let up = sin(q * TWO_PI * 0.5);
        let hangs = -mix(0.9, 1.5, run) * up * (1.0 - 0.6 * q);
        Step { ahead: reach * (ease(q) - 0.5), high: up * mix(self.lift[0], self.lift[1], run), tips: -LEAVES * (1.0 - ease(q * 3.0)), hangs: hangs }
    }
}

// Where a foot is: before or behind its place under the body, how high, how far it has rolled over its toe as it leaves the ground, and
// how far it hangs besides while it is in the air.
pub struct Step {
    pub ahead: f32,
    pub high: f32,
    pub tips: f32,
    pub hangs: f32,
}

// How far a joint goes when the foot under it rolls by `angle` over its toe, which is at `toe` from the joint.
pub fn rolled(toe: P2, angle: f32) -> P2 {
    let (c, s) = (cos(angle), sin(angle));
    [toe[0] - (c * toe[0] - s * toe[1]), toe[1] - (s * toe[0] + c * toe[1])]
}

const LEAVES: f32 = 0.35; // how far a foot has tipped when it leaves the ground
