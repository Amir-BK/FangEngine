// deer - a red deer cut in flat planes, to stand beside the planar people: a hind, or a stag with antlers and a mane. One skin runs from
// the rump over the neck to the muzzle, and a leg is one from inside the trunk to the pastern, so that no joint shows a seam. Measures
// are centimetres of a middling hind: x towards the muzzle, y up from the ground, z to the side.
//
// The legs are solved from the hooves: a hoof that carries stands still on the ground while the body goes over it (animal::pace says how
// far a step goes). In a hind leg the thigh and the cannon stay parallel, as the sinews of a real one hold them.

use fang::batch::Batch;
use fang::color::Color;
use fang::math::{cos, sin, Vec3, TWO_PI};

use crate::shapes::{jit, link, quad_pts, tri_pts, Local};
use crate::wildlife::Animal;

const CM: f32 = 1.0 / 3.0; // of a game unit

const COAT: Color = Color { r: 146, g: 115, b: 87 };
const BACK: Color = Color { r: 116, g: 91, b: 70 };
const FLANK: Color = Color { r: 157, g: 128, b: 99 };
const BELLY: Color = Color { r: 178, g: 152, b: 122 };
const PATCH: Color = Color { r: 192, g: 166, b: 130 }; // the rump
const MANE: Color = Color { r: 108, g: 87, b: 70 };
const SHANK: Color = Color { r: 126, g: 104, b: 85 };
const FACE: Color = Color { r: 136, g: 112, b: 90 };
const CHIN: Color = Color { r: 182, g: 164, b: 142 };
const DARK: Color = Color { r: 34, g: 28, b: 26 };
const HOOF: Color = Color { r: 46, g: 40, b: 36 };
const EAR: Color = Color { r: 176, g: 150, b: 128 };
const HORN: Color = Color { r: 132, g: 111, b: 87 };
const TIP: Color = Color { r: 196, g: 180, b: 152 };

// How far a stride goes, in centimetres, walking and at full speed, and for what part of it a hoof stands.
pub const WALK: f32 = 112.0;
pub const RUN: f32 = 290.0;
const WALK_STANDS: f32 = 0.6;
const RUN_STANDS: f32 = 0.26;

// How large this one is beside the middling hind.
pub fn scale(a: &Animal) -> f32 {
    a.size * (if a.stag { 1.1 } else { 1.0 })
}

// 0 at a walk, 1 at full speed.
pub fn gallop(speed: f32) -> f32 {
    ease((speed - 45.0) / 110.0)
}

fn ease(t: f32) -> f32 {
    let t = t.max(0.0).min(1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn blend(a: Color, b: Color, t: f32) -> Color {
    let c = |p: u8, q: u8| mix(p as f32, q as f32, t) as u8;
    Color::rgb(c(a.r, b.r), c(a.g, b.g), c(a.b, b.b))
}

type P2 = [f32; 2];

// A place in the plane through the middle of the animal, and which way it is turned there.
#[derive(Clone, Copy)]
struct Turned {
    x: f32,
    y: f32,
    c: f32,
    s: f32,
}

impl Turned {
    fn new(p: P2, angle: f32) -> Turned {
        Turned { x: p[0], y: p[1], c: cos(angle), s: sin(angle) }
    }

    fn at(&self, u: f32, v: f32) -> P2 {
        [self.x + self.c * u - self.s * v, self.y + self.s * u + self.c * v]
    }
}

const AROUND: usize = 10;
// Half the outline of a section, from the top of it to the bottom: how far out and how high, in parts of its width and height.
const OUTLINE: [P2; 6] = [[0.0, 1.0], [0.46, 0.95], [0.88, 0.73], [1.0, 0.43], [0.68, 0.10], [0.0, 0.0]];

type Ring = [Vec3; AROUND];

struct Body<'a> {
    b: &'a mut Batch,
    f: Local,
    k: f32, // game units to a centimetre of it
    seed: u32,
}

impl<'a> Body<'a> {
    fn at(&self, p: P2, z: f32) -> Vec3 {
        self.f.at(p[0] * self.k, p[1] * self.k, z * self.k)
    }

    // No two planes of a coat are quite the same.
    fn tone(&self, c: Color, n: u32) -> Color {
        let t = 1.0 + 0.05 * jit(self.seed, n) as f32;
        let v = |x: u8| (x as f32 * t).max(0.0).min(255.0) as u8;
        Color::rgb(v(c.r), v(c.g), v(c.b))
    }

    fn ring(&self, t: &Turned, along: f32, top: f32, bottom: f32, wide: f32) -> Ring {
        let mut r = [Vec3::ZERO; AROUND];
        for i in 0..AROUND {
            let (o, side) = if i < 6 { (OUTLINE[i], 1.0) } else { (OUTLINE[AROUND - i], -1.0) };
            r[i] = self.at(t.at(along, mix(bottom, top, o[1])), side * wide * o[0]);
        }
        r
    }

    fn strip(&mut self, p: &Ring, q: &Ring, n: u32, cols: &[Color; 5]) {
        let inside = (middle(p) + middle(q)) * 0.5;
        for i in 0..AROUND {
            let j = (i + 1) % AROUND;
            let row = if i < 5 { i } else { 9 - i };
            let col = self.tone(cols[row], n * 16 + i as u32);
            quad_pts(self.b, p[i], p[j], q[j], q[i], inside, col);
        }
    }

    fn cap(&mut self, p: &Ring, inside: Vec3, cols: &[Color; 5]) {
        let m = middle(p);
        for i in 0..AROUND {
            let row = if i < 5 { i } else { 9 - i };
            tri_pts(self.b, m, p[i], p[(i + 1) % AROUND], inside, cols[row]);
        }
    }

    // A leg's skin through `joints` (a place, half its depth fore and aft, half its width, how far out it is), six-sided.
    fn limb(&mut self, joints: &[([f32; 2], f32, f32, f32)], side: f32, n: u32, high: Color, low: Color) {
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
                let col = blend(high, low, ease((i as f32 - 2.0) / 3.0));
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
    fn toes(&mut self, t: &Turned, out: f32) {
        for s in [-1.0f32, 1.0] {
            let near = out + s * 0.35;
            let far = out + s * 3.1;
            let mid = out + s * 1.7;
            let inside = self.at(t.at(5.5, -8.5), mid);
            let top = [self.at(t.at(6.6, -5.6), near), self.at(t.at(6.0, -5.8), far - s * 0.5), self.at(t.at(1.4, -6.2), far - s * 0.6), self.at(t.at(1.4, -6.2), near)];
            let sole = [self.at(t.at(11.4, -10.9), near + s * 0.3), self.at(t.at(9.0, -10.9), far), self.at(t.at(1.6, -10.9), far), self.at(t.at(1.6, -10.9), near)];
            for i in 0..4 {
                let j = (i + 1) % 4;
                quad_pts(self.b, top[i], top[j], sole[j], sole[i], inside, HOOF);
            }
            quad_pts(self.b, top[0], top[1], top[2], top[3], inside, HOOF);
            quad_pts(self.b, sole[0], sole[1], sole[2], sole[3], inside, HOOF);
        }
    }
}

fn middle(r: &Ring) -> Vec3 {
    let mut m = Vec3::ZERO;
    for p in r.iter() {
        m = m + *p;
    }
    m * (1.0 / AROUND as f32)
}

// The joint between two bones of lengths `a` and `b` that reach from `p` to `q`, bent forwards; `q` comes nearer when it is out of reach.
fn joint(p: P2, q: &mut P2, a: f32, b: f32) -> P2 {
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

fn between(a: P2, b: P2, t: f32) -> P2 {
    [mix(a[0], b[0], t), mix(a[1], b[1], t)]
}

// Where a hoof is in its stride: before or behind its place under the body, how high, and how far the toe hangs.
fn hoof(turn: f32, run: f32, long: f32) -> (f32, f32, f32) {
    let p = turn - turn.floor();
    let stands = mix(WALK_STANDS, RUN_STANDS, run);
    let reach = long * stands;
    if p < stands {
        let q = p / stands;
        return (reach * (0.5 - q), 0.0, -0.35 * ease((q - 0.75) * 4.0));
    }
    let q = (p - stands) / (1.0 - stands);
    let up = sin(q * TWO_PI * 0.5);
    (reach * (ease(q) - 0.5), up * mix(11.0, 27.0, run), -mix(0.9, 1.5, run) * up * (1.0 - 0.6 * q))
}

// The trunk from the tail to the withers: x, top, bottom, half the width.
const TRUNK: [[f32; 4]; 8] = [
    [-73.0, 93.0, 80.0, 4.5],
    [-68.0, 101.0, 70.0, 12.0],
    [-57.0, 107.0, 65.0, 17.5],
    [-42.0, 108.5, 65.0, 19.0],
    [-22.0, 105.5, 65.0, 18.0],
    [0.0, 104.0, 58.5, 20.0],
    [20.0, 105.0, 54.0, 19.5],
    [31.0, 107.5, 54.5, 17.5],
];
// The neck from the breast to the poll: how far from the last, half its height above and below the middle, half the width.
const NECK: [[f32; 4]; 5] = [[0.0, 24.5, 24.5, 14.5], [12.0, 18.5, 18.0, 10.5], [17.0, 12.0, 12.5, 7.8], [17.0, 9.5, 9.5, 6.4], [15.0, 8.0, 8.5, 5.8]];
// The head from the skull to the nose: along it, top, bottom, half the width.
const HEAD: [[f32; 4]; 6] = [[3.0, 7.0, -8.0, 5.9], [9.0, 7.4, -8.6, 6.6], [14.5, 5.2, -7.9, 5.1], [21.0, 2.8, -6.4, 3.6], [28.0, 1.9, -5.4, 3.3], [32.0, 0.6, -4.5, 2.5]];

pub fn draw(batch: &mut Batch, a: &Animal, f: Local) {
    let seed = (a.size * 40000.0) as u32;
    let mut m = Body { b: batch, f: f, k: CM * scale(a), seed: seed };
    let graze = ease(a.graze);
    let moving = (a.speed / 25.0).min(1.0);
    let run = gallop(a.speed);
    let turn = a.stride / TWO_PI;
    let breath = (1.0 - moving) * sin(a.idle) * 0.4;
    let bob = moving * mix(1.0 * cos(a.stride * 2.0), 5.0 * sin(a.stride + 1.2), run);
    let tip = moving * run * 0.09 * sin(a.stride - 0.4) - 0.03 * graze;
    let trunk = Turned::new([0.0, 90.0 + bob], tip);

    legs(&mut m, &trunk, graze, moving, run, turn);

    // the trunk
    let mut old = [Vec3::ZERO; AROUND];
    for (i, r) in TRUNK.iter().enumerate() {
        let deep = if i > 3 { breath } else { 0.0 };
        let ring = m.ring(&trunk, r[0], r[1] - 90.0, r[2] - 90.0 - deep, r[3] + deep);
        let mut cols = [BACK, COAT, FLANK, FLANK, BELLY];
        for (n, c) in cols.iter_mut().enumerate() {
            *c = blend(*c, PATCH, [1.0, [0.8, 1.0, 1.0, 1.0, 1.0][n], [0.0, 0.25, 0.5, 0.6, 0.6][n], 0.0][i.min(3)]);
        }
        if i == 0 {
            let inside = m.at(trunk.at(-60.0, 0.0), 0.0);
            m.cap(&ring, inside, &[PATCH; 5]);
        } else {
            m.strip(&old, &ring, i as u32, &cols);
        }
        old = ring;
    }

    // the neck goes on from it, bent more and more
    let alert = if a.alarm > 0.0 { 1.0 } else { 0.0 };
    let nod = moving * (1.0 - run) * 0.05 * sin(a.stride * 2.0);
    let up = mix(mix(0.86 + 0.16 * alert, 0.62, run) + nod, -1.2, graze);
    let base = mix(0.30, 0.10, graze);
    let (thick, wide) = if a.stag { (1.18, 1.32) } else { (1.0, 1.0) };
    let mut p = trunk.at(45.0, -7.0);
    let mut before = base;
    for (i, r) in NECK.iter().enumerate() {
        let after = mix(base, up, [0.45, 0.85, 1.0, 1.0, 1.0][i]) + tip;
        if i > 0 {
            p = [p[0] + r[0] * cos(before), p[1] + r[0] * sin(before)];
        }
        let t = Turned::new(p, if i == 0 { mix(base, after, 0.3) } else { (before + after) * 0.5 });
        // a stag's mane hangs from the throat in tufts
        let hangs = if a.stag && i > 0 { 3.0 + 2.5 * (i & 1) as f32 } else { 0.0 };
        let (thick, wide) = if i == 0 { (1.0, 1.0) } else if i == 1 { (1.0, 1.0 + 0.6 * (wide - 1.0)) } else { (thick, wide) };
        let ring = m.ring(&t, 0.0, r[1] * thick, -r[2] * thick - hangs, r[3] * wide);
        let dark = if a.stag { [0.25, 0.65, 1.0, 1.0, 1.0][i] } else { 0.0 };
        let mut cols = [BACK, COAT, COAT, FLANK, if i == 0 { FLANK } else { BELLY }];
        for c in cols.iter_mut() {
            *c = blend(*c, MANE, dark);
        }
        m.strip(&old, &ring, 10 + i as u32, &cols);
        old = ring;
        before = after;
    }

    // the head
    let look = mix(-0.40 - 0.12 * run, -1.42, graze) + 0.03 * sin(a.idle) + tip;
    let head = Turned::new(p, look);
    let half = Turned::new(p, mix(before, look, 0.55));
    let ring = m.ring(&half, 1.0, 8.2, -9.0, 6.0);
    m.strip(&old, &ring, 20, &[FACE, FACE, FACE, FLANK, if a.stag { MANE } else { CHIN }]);
    old = ring;
    for (i, r) in HEAD.iter().enumerate() {
        let ring = m.ring(&head, r[0], r[1], r[2], r[3]);
        let cols = match i {
            5 => [DARK, DARK, FACE, CHIN, CHIN],
            4 => [BACK, FACE, FACE, CHIN, CHIN],
            _ => [BACK, FACE, FACE, FLANK, CHIN],
        };
        m.strip(&old, &ring, 21 + i as u32, &cols);
        old = ring;
    }
    let inside = m.at(head.at(20.0, 0.0), 0.0);
    m.cap(&old, inside, &[DARK, DARK, DARK, CHIN, CHIN]);
    for s in [-1.0f32, 1.0] {
        features(&mut m, a, &head, s, alert);
        if a.stag {
            antler(&mut m, &head, s);
        }
    }

    // the tail
    let lift = if a.alarm > 0.0 { 0.9 } else { 0.0 };
    let root = trunk.at(-71.0, 1.0);
    let end = [root[0] - 7.0 - 8.0 * lift, root[1] - 15.0 + 17.0 * lift];
    let (r, e) = (m.at(root, 0.0), m.at(end, sin(a.idle * 2.0) * 1.0));
    link(m.b, r, e, 3.0 * m.k, 1.1 * m.k, BACK);
}

fn legs(m: &mut Body, trunk: &Turned, graze: f32, moving: f32, run: f32, turn: f32) {
    let long = mix(WALK, RUN, run);
    for k in 0..4 {
        let (side, hind) = (if k & 1 == 0 { -1.0f32 } else { 1.0 }, k < 2);
        // a walk sets down one hoof after another, hind before fore on each side; a gallop the hind ones together, then the fore ones
        let phase = turn + mix([0.0, 0.5, 0.75, 0.25][k], [0.0, 0.12, 0.5, 0.62][k], run);
        let (ahead, high, hang) = hoof(phase, run, long);
        // (standing, no two hooves are in line)
        let stood = [-3.0, 4.0, 2.5, -3.5][k] * (1.0 - moving) + if !hind { 6.0 * graze * side } else { 0.0 };
        let ahead = ahead * moving + stood;
        let mut foot = [(if hind { -53.0 } else { 33.0 }) + ahead, 11.0 + high * moving];
        let wanted = foot[1];
        let out = 8.0;
        let low;
        if hind {
            const THIGH: f32 = 25.5;
            const SHIN: f32 = 33.5;
            const CANNON: f32 = 31.0;
            let hip = trunk.at(-49.0, -2.0);
            let j = joint(hip, &mut foot, THIGH + CANNON, SHIN);
            let knee = between(hip, j, THIGH / (THIGH + CANNON));
            let hock = [foot[0] - (j[0] - knee[0]), foot[1] - (j[1] - knee[1])];
            low = Turned::new(foot, hang * moving + (foot[1] - wanted) * -0.03);
            let up = [hip[0] - 1.0, hip[1] + 9.0];
            let thigh = between(hip, knee, 0.5);
            let shin = between(knee, hock, 0.42);
            m.limb(&[(up, 13.0, 4.0, 9.0), (thigh, 16.0, 7.2, 11.5), (knee, 9.5, 6.0, 11.5), (shin, 6.8, 4.4, 10.0), (between(knee, hock, 0.85), 4.0, 2.7, 8.8),
                (hock, 4.6, 2.8, 8.4), (between(hock, foot, 0.25), 3.0, 2.3, 8.2), (between(hock, foot, 0.8), 2.4, 2.0, out), (foot, 3.0, 2.6, out), (low.at(4.2, -6.4), 2.9, 2.9, out)],
                side, 40 + k as u32, COAT, SHANK);
        } else {
            let shoulder = trunk.at(38.0, -14.0);
            // the elbow goes with the leg, a third of the way
            let swing = Turned::new(shoulder, (foot[0] - 33.0) * 0.016);
            let elbow = swing.at(-8.5, -12.5);
            let knee = joint(elbow, &mut foot, 28.6, 25.0);
            low = Turned::new(foot, hang * moving + (foot[1] - wanted) * -0.03);
            let up = trunk.at(33.0, 3.0);
            m.limb(&[(up, 11.0, 4.0, 8.0), (shoulder, 12.5, 6.2, 11.0), (elbow, 8.6, 5.2, 10.5), (between(elbow, knee, 0.35), 5.6, 4.0, 9.6), (between(elbow, knee, 0.82), 3.4, 2.9, 8.8),
                (knee, 3.7, 3.2, 8.5), (between(knee, foot, 0.25), 2.6, 2.4, 8.2), (between(knee, foot, 0.8), 2.3, 2.0, out), (foot, 3.0, 2.6, out), (low.at(4.2, -6.4), 2.9, 2.9, out)],
                side, 40 + k as u32, COAT, SHANK);
        }
        m.toes(&low, side * out);
    }
}

// An eye and an ear.
fn features(m: &mut Body, a: &Animal, head: &Turned, s: f32, alert: f32) {
    let inside = m.at(head.at(9.0, 0.0), 0.0);
    let e = [m.at(head.at(12.4, 1.5), s * 5.7), m.at(head.at(10.4, 3.7), s * 6.3), m.at(head.at(7.6, 2.9), s * 6.75), m.at(head.at(9.4, 0.9), s * 6.75)];
    let peak = m.at(head.at(10.0, 2.3), s * 7.25);
    for i in 0..4 {
        tri_pts(m.b, e[i], e[(i + 1) % 4], peak, inside, DARK);
    }
    // the ear turns back in flight and forwards to a sound; now and then one flicks
    let flick = (sin(a.idle * 3.0 + s) - 0.86).max(0.0) * 2.5 * (1.0 - alert);
    let back = mix(0.45, 0.05, alert) + flick + 0.9 * gallop(a.speed);
    let (c, d) = (cos(back), sin(back));
    let along = |t: f32| (head.at(1.5 - 21.0 * t * d * 0.8, 5.8 + 21.0 * t * c * 0.72), s * (4.4 + 21.0 * t * 0.62));
    let (root, tip) = (along(0.0), along(1.0));
    let mid = along(0.45);
    let wide = 5.4;
    let l = m.at([mid.0[0] + head.c * wide * 0.8, mid.0[1] + head.s * wide * 0.8], mid.1 + s * wide * 0.45);
    let r = m.at([mid.0[0] - head.c * wide * 0.7, mid.0[1] - head.s * wide * 0.7 + 1.0], mid.1 - s * wide * 0.7);
    let (root, tip) = (m.at(root.0, root.1), m.at(tip.0, tip.1));
    // the cup's bottom, behind the edges as one looks into it from ahead and from the side
    let deep = m.at(head.at(-1.8 - 21.0 * 0.4 * d * 0.8, 5.8 + 21.0 * 0.4 * c * 0.72), s * (4.4 + 21.0 * 0.4 * 0.62 - 1.6));
    let front = m.at(head.at(30.0, 12.0), s * 30.0);
    let behind = m.at(head.at(-30.0, 12.0), s * -4.0);
    let shell = (deep - front).normalized() * (0.004 * m.k);
    for (p, q) in [(root, l), (l, tip), (tip, r), (r, root)] {
        tri_pts(m.b, p, q, deep, behind, EAR);
        tri_pts(m.b, p + shell, q + shell, deep + shell, front, BACK);
    }
}

// One antler: a beam that bends out and in again, and its tines.
fn antler(m: &mut Body, head: &Turned, s: f32) {
    const BEAM: [[f32; 4]; 6] = [[0.5, 6.5, 3.0, 2.3], [-5.0, 15.0, 8.0, 2.0], [-13.0, 28.0, 18.0, 1.8], [-16.0, 44.0, 26.0, 1.6], [-12.0, 58.0, 27.0, 1.2], [-5.0, 70.0, 23.0, 0.25]];
    const TINES: [[[f32; 4]; 3]; 4] = [
        [[-2.0, 10.5, 5.2, 1.5], [8.0, 13.5, 9.0, 1.2], [17.0, 21.0, 10.0, 0.25]],
        [[-11.0, 25.0, 15.8, 1.4], [-1.0, 30.0, 23.0, 1.1], [6.0, 39.0, 25.0, 0.25]],
        [[-15.5, 46.0, 26.3, 1.3], [-22.0, 56.0, 31.0, 1.0], [-22.0, 67.0, 32.0, 0.25]],
        [[-12.5, 57.0, 27.0, 1.1], [-16.0, 66.0, 22.0, 0.8], [-15.0, 74.0, 18.0, 0.2]],
    ];
    let mut bones = |line: &[[f32; 4]]| {
        for i in 1..line.len() {
            let (p, q) = (line[i - 1], line[i]);
            let (u, v) = (m.at(head.at(p[0], p[1]), s * p[2]), m.at(head.at(q[0], q[1]), s * q[2]));
            let col = if i + 1 == line.len() { TIP } else { HORN };
            link(m.b, u, v, p[3] * m.k, q[3] * m.k, col);
        }
    };
    bones(&BEAM);
    for t in TINES.iter() {
        bones(t);
    }
}
