// boatmodel - the boats as they are drawn (docs/design/water.md, "Boats"): a clinker-built rowing boat of 4 m and an open motor boat
// of 5.5 m, each in four paints, near and far, as SkinMeshes built in the manner of carbody.rs.
//
// Built in boat units, which are game units (x forward, +y to starboard, z up); z = 0 is the still waterline and x = 0 the middle of
// the boat. A triangle is wound by the way it has to face. The rowing boat's bones are the hull and the two oars; the motor boat's are
// the hull, the outboard, its propeller and the steering wheel. A bone's vertices are given about its pivot (`bone_rest`).
//
// The water is drawn after the boat and does not know of it. So the floor of a boat lies above the still waterline, by more than the
// swell can stand off a plane over the length of the hull (about 2 units for the rowing boat, 4 for the motor boat), and whoever
// draws a boat that leans or trims lifts it by as much as an edge of the floor would dip (boats.rs, `Pose`).

use fang::batch::{MAT_CARGLASS, MAT_CARPAINT, MAT_ENAMEL, MAT_PLAIN};
use fang::color::Color;
use fang::math::{cos, sin, Mat4, Vec3, TWO_PI};
use fang::skin::SkinMesh;

pub const ROW: u8 = 0;
pub const MOTOR: u8 = 1;
pub const KINDS: usize = 2;
pub const PAINTS: usize = 4;

pub const ROW_BONES: usize = 3;
pub const MOTOR_BONES: usize = 4;

// The measures of a hull, which boats.rs also floats, collides and seats people by.
#[derive(Clone, Copy)]
pub struct Hull {
    pub stern: f32,   // x of the transom
    pub bow: f32,     // x of the stem
    pub half: f32,    // half the beam at the widest
    pub draught: f32, // how far the keel is under the water
    pub sheer: f32,   // the gunwale amidships, above the water
    pub sheer_bow: f32,
    pub sheer_stern: f32,
    pub floor: f32,   // the floor boards, above the water
}

pub fn hull(kind: u8) -> Hull {
    if kind == MOTOR {
        Hull { stern: -88.0, bow: 96.0, half: 34.0, draught: 14.0, sheer: 21.0, sheer_bow: 29.0, sheer_stern: 21.0, floor: 6.0 }
    } else {
        Hull { stern: -64.0, bow: 70.0, half: 23.0, draught: 8.0, sheer: 15.0, sheer_bow: 22.0, sheer_stern: 18.0, floor: 4.0 }
    }
}

// Where the oars turn (x, the half width, z), and the propeller under the outboard's pivot.
const ROWLOCK_X: f32 = -16.0;
const ROWLOCK_Z: f32 = 19.0;
const OUTBOARD_X: f32 = -93.0;
const OUTBOARD_Z: f32 = 22.0;
const PROP_X: f32 = -5.0; // from the outboard's pivot
const PROP_Z: f32 = -39.0;
const WHEEL_X: f32 = 24.0;
const WHEEL_Y: f32 = 13.0;
const WHEEL_Z: f32 = 27.0;
const WHEEL_R: f32 = 6.5;
// The seats of the motor boat, forward of amidships by this: near enough the wheel to hold it.
const HELM_X: f32 = 10.0;
// Where on an oar the hand is, inboard of the rowlock.
const GRIP: f32 = 19.0;

// Where somebody sits: (x, y, height of the seat) and whether he looks aft, as a rower does.
pub fn seat(kind: u8) -> ([f32; 3], bool) {
    if kind == MOTOR {
        ([HELM_X - 1.0, WHEEL_Y, 18.0], false)
    } else {
        ([-4.0, 0.0, 10.5], true)
    }
}

fn smooth01(t: f32) -> f32 {
    let u = t.max(0.0).min(1.0);
    u * u * (3.0 - 2.0 * u)
}

fn along(h: &Hull, x: f32) -> f32 {
    ((x - h.stern) / (h.bow - h.stern)).max(0.0).min(1.0)
}

// Half the beam at the gunwale at x.
pub fn beam_at(kind: u8, x: f32) -> f32 {
    let h = hull(kind);
    let u = along(&h, x);
    let (stern, widest) = if kind == MOTOR { (0.88, 0.38) } else { (0.56, 0.46) };
    if u < widest {
        return h.half * (stern + (1.0 - stern) * smooth01(u / widest));
    }
    let t = (u - widest) / (1.0 - widest);
    h.half * (1.0 - t * t * (0.45 + 0.55 * t))
}

// What closes the hull just under the gunwale, as triangles in the boat's space (renderer units): a wave that stands higher than the
// floor must not be seen inside (Boats::lids).
pub fn lid(kind: u8) -> Vec<Vec3> {
    const PARTS: usize = 10;
    let h = hull(kind);
    let y = (h.sheer - 2.0) * 0.01;
    let mut out: Vec<Vec3> = Vec::new();
    for i in 0..PARTS {
        let mut c = [Vec3::ZERO; 4];
        for k in 0..2 {
            let x = h.stern + (h.bow - h.stern) * ((i + k) as f32) / (PARTS as f32);
            let z = (0.95 * beam_at(kind, x)).max(0.0) * 0.01;
            c[k] = Vec3::new(x * 0.01, y, -z);
            c[2 + k] = Vec3::new(x * 0.01, y, z);
        }
        for k in [0, 1, 2, 2, 1, 3] {
            out.push(c[k]);
        }
    }
    out
}

fn keel_at(kind: u8, x: f32) -> f32 {
    let h = hull(kind);
    let u = along(&h, x);
    let fore = ((u - 0.68) / 0.32).max(0.0);
    let aft = ((0.22 - u) / 0.22).max(0.0);
    let rise = if kind == MOTOR { 0.0 } else { 2.5 };
    -h.draught + fore * fore * fore * (h.draught + h.sheer_bow * 0.55) + aft * aft * rise
}

fn sheer_at(kind: u8, x: f32) -> f32 {
    let h = hull(kind);
    let u = along(&h, x);
    let fore = ((u - 0.45) / 0.55).max(0.0);
    let aft = ((0.45 - u) / 0.45).max(0.0);
    h.sheer + fore * fore * (h.sheer_bow - h.sheer) + aft * aft * (h.sheer_stern - h.sheer)
}

// A point of the outside of the section at x: v = 0 at the keel, 1 at the gunwale: (half width, height). The rowing boat's bilge is
// round, the motor boat's has a chine.
fn skin_point(kind: u8, x: f32, v: f32) -> (f32, f32) {
    let b = beam_at(kind, x);
    let k = keel_at(kind, x);
    let s = sheer_at(kind, x);
    if kind == MOTOR {
        if v < 0.4 {
            let t = v / 0.4;
            return (b * 0.88 * t, k + (s - k) * 0.24 * t);
        }
        let t = (v - 0.4) / 0.6;
        return (b * (0.88 + 0.12 * t), k + (s - k) * (0.24 + 0.76 * t));
    }
    let w = 1.0 - v;
    (b * (1.0 - w * w * w * 0.35 - w * w * 0.65), k + (s - k) * v * v)
}

// The same of the inside.
fn inner_point(kind: u8, x: f32, v: f32) -> (f32, f32) {
    let p = skin_point(kind, x, v);
    ((p.0 - 1.8).max(0.0), p.1 + 1.6 * (1.0 - v))
}

// The half width inside at height z (0 where the keel is higher).
fn inner_at(kind: u8, x: f32, z: f32) -> f32 {
    let mut lo = 0.0f32;
    let mut hi = 1.0f32;
    if inner_point(kind, x, 0.0).1 >= z {
        return 0.0;
    }
    for _i in 0..14 {
        let m = (lo + hi) * 0.5;
        if inner_point(kind, x, m).1 < z {
            lo = m;
        } else {
            hi = m;
        }
    }
    inner_point(kind, x, hi).0
}

// ---------------------------------------------------------------- the builder

type P = [f32; 3];

fn p(x: f32, y: f32, z: f32) -> P {
    [x, y, z]
}

fn fang_pos(a: P) -> Vec3 {
    Vec3::new(a[0] * 0.01, a[2] * 0.01, a[1] * 0.01)
}

struct Build {
    m: SkinMesh,
    bone: usize,
}

impl Build {
    fn vertex(&mut self, v: Vec3) -> u32 {
        let l = v.length();
        if l > self.m.radius {
            self.m.radius = l;
        }
        self.m.positions.push(v);
        self.m.bones.push(self.bone as u32);
        (self.m.positions.len() - 1) as u32
    }

    fn tri(&mut self, a: P, b: P, c: P, out: P, col: Color) {
        let va = fang_pos(a);
        let vb = fang_pos(b);
        let vc = fang_pos(c);
        let n = (vb - va).cross(vc - va);
        if n.length_sq() < 1.0e-10 {
            return;
        }
        let ia = self.vertex(va);
        let ib = self.vertex(vb);
        let ic = self.vertex(vc);
        if n.dot(fang_pos(out)) >= 0.0 {
            self.m.add_tri(ia, ib, ic, col);
        } else {
            self.m.add_tri(ia, ic, ib, col);
        }
    }

    // a, b, c, d in order round the face
    fn quad(&mut self, a: P, b: P, c: P, d: P, out: P, col: Color) {
        self.tri(a, b, c, out, col);
        self.tri(a, c, d, out, col);
    }

    fn cube(&mut self, x0: f32, x1: f32, y0: f32, y1: f32, z0: f32, z1: f32, col: Color) {
        self.quad(p(x0, y0, z1), p(x1, y0, z1), p(x1, y1, z1), p(x0, y1, z1), p(0.0, 0.0, 1.0), col);
        self.quad(p(x0, y0, z0), p(x1, y0, z0), p(x1, y1, z0), p(x0, y1, z0), p(0.0, 0.0, -1.0), col);
        self.quad(p(x0, y0, z0), p(x1, y0, z0), p(x1, y0, z1), p(x0, y0, z1), p(0.0, -1.0, 0.0), col);
        self.quad(p(x0, y1, z0), p(x1, y1, z0), p(x1, y1, z1), p(x0, y1, z1), p(0.0, 1.0, 0.0), col);
        self.quad(p(x0, y0, z0), p(x0, y1, z0), p(x0, y1, z1), p(x0, y0, z1), p(-1.0, 0.0, 0.0), col);
        self.quad(p(x1, y0, z0), p(x1, y1, z0), p(x1, y1, z1), p(x1, y0, z1), p(1.0, 0.0, 0.0), col);
    }

    // A square bar from a to b, `r` from its middle to its faces.
    fn bar(&mut self, a: P, b: P, r: f32, col: Color) {
        let d = Vec3::new(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
        let up = if d.z.abs() < 0.9 * d.length() { Vec3::new(0.0, 0.0, 1.0) } else { Vec3::new(1.0, 0.0, 0.0) };
        let s = d.cross(up).normalized() * r;
        let t = d.cross(s).normalized() * r;
        let ring = [s + t, t - s, s * -1.0 - t, s - t];
        for i in 0..4 {
            let u = ring[i];
            let v = ring[(i + 1) % 4];
            let o = u + v;
            self.quad(p(a[0] + u.x, a[1] + u.y, a[2] + u.z), p(b[0] + u.x, b[1] + u.y, b[2] + u.z), p(b[0] + v.x, b[1] + v.y, b[2] + v.z), p(a[0] + v.x, a[1] + v.y, a[2] + v.z), p(o.x, o.y, o.z), col);
        }
        for e in 0..2 {
            let c = if e == 0 { a } else { b };
            let o = if e == 0 { p(-d.x, -d.y, -d.z) } else { p(d.x, d.y, d.z) };
            self.quad(p(c[0] + ring[0].x, c[1] + ring[0].y, c[2] + ring[0].z), p(c[0] + ring[1].x, c[1] + ring[1].y, c[2] + ring[1].z), p(c[0] + ring[2].x, c[1] + ring[2].y, c[2] + ring[2].z), p(c[0] + ring[3].x, c[1] + ring[3].y, c[2] + ring[3].z), o, col);
        }
    }
}

// The colours of one boat.
#[derive(Clone, Copy)]
struct Paint {
    bottom: Color, // the outside below the waterline
    side: Color,
    top: Color,    // the top strake, or the motor boat's stripe
    inside: Color,
    wood: Color,   // thwarts and rails
    floor: Color,
    mat: u8,
}

fn paints(kind: u8, paint: u8) -> Paint {
    let oak = Color::rgb(150, 104, 62);
    let pine = Color::rgb(176, 134, 86);
    if kind == ROW {
        // varnished wood, white with blue, green with cream, red-oxide with white
        let (side, top, mat) = match paint {
            0 => (Color::rgb(158, 98, 52), Color::rgb(128, 74, 38), MAT_PLAIN),
            1 => (Color::rgb(218, 220, 214), Color::rgb(46, 92, 150), MAT_ENAMEL),
            2 => (Color::rgb(52, 104, 78), Color::rgb(216, 204, 164), MAT_ENAMEL),
            _ => (Color::rgb(164, 66, 48), Color::rgb(220, 216, 204), MAT_ENAMEL),
        };
        let bottom = if paint == 0 { Color::rgb(92, 58, 36) } else { Color::rgb(70, 46, 40) };
        return Paint { bottom: bottom, side: side, top: top, inside: Color::rgb(142, 112, 78), wood: oak, floor: pine, mat: mat };
    }
    // white with a blue stripe, red, navy, sand yellow
    let (side, top) = match paint {
        0 => (Color::rgb(226, 230, 232), Color::rgb(36, 90, 164)),
        1 => (Color::rgb(182, 48, 42), Color::rgb(232, 232, 228)),
        2 => (Color::rgb(34, 52, 92), Color::rgb(222, 224, 226)),
        _ => (Color::rgb(222, 180, 62), Color::rgb(52, 56, 64)),
    };
    Paint { bottom: Color::rgb(58, 62, 70), side: side, top: top, inside: Color::rgb(198, 200, 196), wood: oak, floor: Color::rgb(128, 132, 134), mat: MAT_CARPAINT }
}

fn shade(c: Color, k: f32) -> Color {
    Color::rgb(((c.r as f32) * k).min(255.0) as u8, ((c.g as f32) * k).min(255.0) as u8, ((c.b as f32) * k).min(255.0) as u8)
}

// The stations of a hull from the stern to the stem.
fn stations(h: &Hull, far: bool) -> Vec<f32> {
    let n = if far { 7 } else { 16 };
    let mut out: Vec<f32> = Vec::new();
    for i in 0..(n + 1) {
        // closer together towards the stem, where the lines turn
        let u = (i as f32) / (n as f32);
        out.push(h.stern + (h.bow - h.stern) * u * (1.25 - 0.25 * u));
    }
    out
}

// ---------------------------------------------------------------- the parts of a hull

// The outside and the inside of both sides. `lap` moves each strake's lower edge out: the steps of a clinker-built boat.
fn shell(b: &mut Build, kind: u8, c: &Paint, far: bool) {
    let h = hull(kind);
    let xs = stations(&h, far);
    let row_near: [f32; 7] = [0.0, 0.34, 0.52, 0.66, 0.78, 0.89, 1.0];
    let row_far: [f32; 4] = [0.0, 0.52, 0.89, 1.0];
    let mot_near: [f32; 7] = [0.0, 0.4, 0.55, 0.7, 0.82, 0.91, 1.0];
    let mot_far: [f32; 4] = [0.0, 0.4, 0.82, 1.0];
    let mut cuts: Vec<f32> = Vec::new();
    if far {
        for i in 0..4 {
            cuts.push(if kind == ROW { row_far[i] } else { mot_far[i] });
        }
    } else {
        for i in 0..7 {
            cuts.push(if kind == ROW { row_near[i] } else { mot_near[i] });
        }
    }
    let lap = if kind == ROW && !far { 1.1 } else { 0.0 };
    for k in 0..(cuts.len() - 1) {
        let (v0, v1) = (cuts[k], cuts[k + 1]);
        let under = k == 0 || (k == 1 && kind == ROW);
        let topmost = k + 2 == cuts.len();
        let stripe = if kind == ROW { k + 1 == cuts.len() - 1 } else { k + 3 == cuts.len() || (far && topmost) };
        let col = if under { c.bottom } else if stripe { c.top } else { c.side };
        let col = shade(col, if k % 2 == 0 { 1.0 } else { 0.9 });
        let inner = shade(c.inside, if k % 2 == 0 { 1.0 } else { 0.9 });
        for side in 0..2 {
            let s = if side == 0 { -1.0 } else { 1.0 };
            for i in 0..(xs.len() - 1) {
                let (x0, x1) = (xs[i], xs[i + 1]);
                let (a0, a1) = (skin_point(kind, x0, v0), skin_point(kind, x1, v0));
                let (b0, b1) = (skin_point(kind, x0, v1), skin_point(kind, x1, v1));
                // a strake's lower edge stands out over the one below; none of it at the stem and the keel
                let l0 = if k == 0 { 0.0 } else { lap * (beam_at(kind, x0) / h.half).min(1.0) };
                let l1 = if k == 0 { 0.0 } else { lap * (beam_at(kind, x1) / h.half).min(1.0) };
                let down = if under { -1.0 } else { -0.25 };
                b.m.mat = if under && kind == ROW { MAT_PLAIN } else { c.mat };
                b.quad(p(x0, s * (a0.0 + l0), a0.1), p(x1, s * (a1.0 + l1), a1.1), p(x1, s * b1.0, b1.1), p(x0, s * b0.0, b0.1), p(0.0, s, down), col);
                if l0 + l1 > 0.0 {
                    b.quad(p(x0, s * (a0.0 + l0), a0.1), p(x1, s * (a1.0 + l1), a1.1), p(x1, s * a1.0, a1.1), p(x0, s * a0.0, a0.1), p(0.0, s * 0.2, -1.0), shade(col, 0.45));
                }
                let (e0, e1) = (inner_point(kind, x0, v0), inner_point(kind, x1, v0));
                let (f0, f1) = (inner_point(kind, x0, v1), inner_point(kind, x1, v1));
                // only what can be seen over the floor
                if f0.1 > h.floor - 0.5 || f1.1 > h.floor - 0.5 {
                    b.m.mat = MAT_PLAIN;
                    b.quad(p(x0, s * e0.0, e0.1), p(x1, s * e1.0, e1.1), p(x1, s * f1.0, f1.1), p(x0, s * f0.0, f0.1), p(0.0, -s, 0.6), inner);
                }
            }
        }
    }
}

// The transom: the flat stern, outside and inside.
fn transom(b: &mut Build, kind: u8, c: &Paint) {
    let h = hull(kind);
    let x = h.stern;
    let row: [f32; 7] = [0.0, 0.34, 0.52, 0.66, 0.78, 0.89, 1.0];
    let mot: [f32; 7] = [0.0, 0.4, 0.55, 0.7, 0.82, 0.91, 1.0];
    let vs = if kind == ROW { row } else { mot };
    let lap = if kind == ROW { 1.1 * (beam_at(kind, x) / h.half).min(1.0) } else { 0.0 };
    for i in 0..6 {
        let a = skin_point(kind, x, vs[i]);
        let d = skin_point(kind, x, vs[i + 1]);
        let col = if i < 2 { c.bottom } else if i == 5 { c.top } else { c.side };
        let low = if i == 0 { a.0 } else { a.0 + lap };
        b.m.mat = c.mat;
        b.quad(p(x, -low, a.1), p(x, low, a.1), p(x, d.0, d.1), p(x, -d.0, d.1), p(-1.0, 0.0, 0.0), col);
        let e = inner_point(kind, x, vs[i]);
        let f = inner_point(kind, x, vs[i + 1]);
        b.m.mat = MAT_PLAIN;
        b.quad(p(x + 2.2, -e.0, e.1), p(x + 2.2, e.0, e.1), p(x + 2.2, f.0, f.1), p(x + 2.2, -f.0, f.1), p(1.0, 0.0, 0.0), c.inside);
    }
    let top = skin_point(kind, x, 1.0);
    b.quad(p(x, -top.0, top.1), p(x, top.0, top.1), p(x + 2.2, top.0, top.1), p(x + 2.2, -top.0, top.1), p(0.0, 0.0, 1.0), c.wood);
}

// The rails along the gunwales, a rubbing strake under them, the stem and the keel.
fn rails(b: &mut Build, kind: u8, c: &Paint, far: bool) {
    let h = hull(kind);
    let xs = stations(&h, far);
    let cap = if kind == ROW { c.wood } else { Color::rgb(150, 154, 160) };
    let rub = if kind == ROW { shade(c.wood, 0.72) } else { Color::rgb(40, 42, 48) };
    for side in 0..2 {
        let s = if side == 0 { -1.0 } else { 1.0 };
        for i in 0..(xs.len() - 1) {
            let (x0, x1) = (xs[i], xs[i + 1]);
            let (o0, o1) = (skin_point(kind, x0, 1.0), skin_point(kind, x1, 1.0));
            let (y0, y1) = (o0.0 + 1.0, o1.0 + 1.0);
            let (n0, n1) = ((o0.0 - 2.6).max(0.0), (o1.0 - 2.6).max(0.0));
            let (z0, z1) = (o0.1 + 1.4, o1.1 + 1.4);
            b.m.mat = if kind == ROW { MAT_PLAIN } else { MAT_ENAMEL };
            b.quad(p(x0, s * y0, z0), p(x1, s * y1, z1), p(x1, s * n1, z1), p(x0, s * n0, z0), p(0.0, 0.0, 1.0), cap);
            b.quad(p(x0, s * y0, o0.1 - 1.4), p(x1, s * y1, o1.1 - 1.4), p(x1, s * y1, z1), p(x0, s * y0, z0), p(0.0, s, 0.0), rub);
            b.quad(p(x0, s * y0, o0.1 - 1.4), p(x1, s * y1, o1.1 - 1.4), p(x1, s * o1.0, o1.1 - 1.4), p(x0, s * o0.0, o0.1 - 1.4), p(0.0, 0.0, -1.0), rub);
            if !far {
                b.quad(p(x0, s * n0, o0.1 - 0.8), p(x1, s * n1, o1.1 - 0.8), p(x1, s * n1, z1), p(x0, s * n0, z0), p(0.0, -s, 0.0), shade(cap, 0.8));
            }
        }
    }
    b.m.mat = MAT_PLAIN;
    // the stem, from the forefoot up past the gunwale
    let fore = h.bow - (h.bow - h.stern) * 0.14;
    let mid = h.bow - (h.bow - h.stern) * 0.06;
    let r = if kind == ROW { 1.3 } else { 1.1 };
    let trim = if kind == ROW { c.wood } else { rub };
    b.bar(p(fore, 0.0, keel_at(kind, fore)), p(mid, 0.0, keel_at(kind, mid)), r, trim);
    b.bar(p(mid, 0.0, keel_at(kind, mid)), p(h.bow + 0.5, 0.0, sheer_at(kind, h.bow) + 2.6), r, trim);
    if kind == ROW && !far {
        b.bar(p(h.stern, 0.0, keel_at(kind, h.stern) - 0.8), p(fore, 0.0, keel_at(kind, fore) - 0.8), 1.0, shade(c.wood, 0.6));
    }
}

// The floor boards, as wide as the inside is at their height.
fn floor(b: &mut Build, kind: u8, c: &Paint, far: bool, front: f32) {
    let h = hull(kind);
    let xs = stations(&h, far);
    let boards = if far { 1 } else if kind == ROW { 5 } else { 6 };
    b.m.mat = MAT_PLAIN;
    for i in 0..(xs.len() - 1) {
        let x0 = xs[i].max(h.stern + 2.2);
        let x1 = xs[i + 1].min(front);
        if x1 <= x0 {
            continue;
        }
        let w0 = inner_at(kind, x0, h.floor);
        let w1 = inner_at(kind, x1, h.floor);
        for k in 0..boards {
            let a = -1.0 + 2.0 * (k as f32) / (boards as f32);
            let d = -1.0 + 2.0 * ((k + 1) as f32) / (boards as f32);
            let col = shade(c.floor, if k % 2 == 0 { 1.0 } else { 0.86 });
            b.quad(p(x0, a * w0, h.floor), p(x1, a * w1, h.floor), p(x1, d * w1, h.floor), p(x0, d * w0, h.floor), p(0.0, 0.0, 1.0), col);
        }
    }
}

// A plank across the boat from x0 to x1, its top at z, as wide as the inside is there.
fn thwart(b: &mut Build, kind: u8, x0: f32, x1: f32, z: f32, col: Color) {
    let w0 = inner_at(kind, x0, z) + 0.4;
    let w1 = inner_at(kind, x1, z) + 0.4;
    let low = z - 1.6;
    b.m.mat = MAT_PLAIN;
    b.quad(p(x0, -w0, z), p(x1, -w1, z), p(x1, w1, z), p(x0, w0, z), p(0.0, 0.0, 1.0), col);
    b.quad(p(x0, -w0, low), p(x0, w0, low), p(x0, w0, z), p(x0, -w0, z), p(-1.0, 0.0, 0.0), shade(col, 0.75));
    b.quad(p(x1, -w1, low), p(x1, w1, low), p(x1, w1, z), p(x1, -w1, z), p(1.0, 0.0, 0.0), shade(col, 0.75));
}

// ---------------------------------------------------------------- the rowing boat

fn row_fittings(b: &mut Build, c: &Paint, far: bool) {
    let h = hull(ROW);
    thwart(b, ROW, -58.0, -42.0, 10.0, c.wood); // the stern bench
    thwart(b, ROW, -10.0, 1.0, 10.5, c.wood); // where one rows
    thwart(b, ROW, 26.0, 34.0, 11.0, c.wood);
    thwart(b, ROW, 48.0, 55.0, 14.0, c.wood);
    b.m.mat = MAT_PLAIN;
    for side in 0..2 {
        let s = if side == 0 { -1.0 } else { 1.0 };
        // the rowlock: a block on the rail and two iron horns
        let y = beam_at(ROW, ROWLOCK_X) - 1.0;
        let z = sheer_at(ROW, ROWLOCK_X) + 1.4;
        b.cube(ROWLOCK_X - 4.0, ROWLOCK_X + 4.0, s * y - 1.5, s * y + 1.5, z, z + 1.6, shade(c.wood, 0.8));
        if far {
            continue;
        }
        let iron = Color::rgb(48, 50, 56);
        b.cube(ROWLOCK_X - 2.6, ROWLOCK_X - 1.2, s * y - 0.7, s * y + 0.7, z + 1.6, z + 5.0, iron);
        b.cube(ROWLOCK_X + 1.2, ROWLOCK_X + 2.6, s * y - 0.7, s * y + 0.7, z + 1.6, z + 5.0, iron);
        // the ribs, standing a little proud of the planking
        for r in 0..8 {
            let x = -52.0 + 14.0 * (r as f32);
            let col = shade(c.wood, 0.9);
            for i in 0..5 {
                let v0 = (i as f32) / 5.0;
                let v1 = ((i + 1) as f32) / 5.0;
                let a = inner_point(ROW, x, v0);
                let d = inner_point(ROW, x, v1);
                if d.1 <= h.floor {
                    continue;
                }
                let (ay, dy) = ((a.0 - 0.9).max(0.0), (d.0 - 0.9).max(0.0));
                b.quad(p(x - 1.2, s * ay, a.1 + 0.3), p(x + 1.2, s * ay, a.1 + 0.3), p(x + 1.2, s * dy, d.1), p(x - 1.2, s * dy, d.1), p(0.0, -s, 0.5), col);
            }
        }
    }
}

// One oar about its pivot, lying out to the side s (-1 port, 1 starboard): the handle inboard, the blade at the far end.
fn oar(b: &mut Build, s: f32, c: &Paint, far: bool) {
    b.m.mat = MAT_PLAIN;
    let shaft = Color::rgb(192, 152, 100);
    b.bar(p(0.0, s * -18.0, 0.0), p(0.0, s * 46.0, 0.0), 1.1, shaft);
    if !far {
        b.bar(p(0.0, s * -23.0, 0.0), p(0.0, s * -15.0, 0.0), 1.4, Color::rgb(92, 64, 42));
        b.bar(p(0.0, s * -2.5, 0.0), p(0.0, s * 2.5, 0.0), 1.5, Color::rgb(92, 64, 42));
    }
    // the blade stands on edge
    let tip = if c.mat == MAT_ENAMEL { c.top } else { shaft };
    b.cube(-0.5, 0.5, if s > 0.0 { 44.0 } else { -56.0 }, if s > 0.0 { 56.0 } else { -44.0 }, -3.6, 3.6, shaft);
    b.cube(-0.7, 0.7, if s > 0.0 { 56.0 } else { -61.0 }, if s > 0.0 { 61.0 } else { -56.0 }, -3.6, 3.6, tip);
}

// ---------------------------------------------------------------- the motor boat

fn motor_fittings(b: &mut Build, c: &Paint, far: bool) {
    let kind = MOTOR;
    let h = hull(kind);
    // the foredeck, a little crowned, with a bulkhead under its after edge
    let back = 40.0;
    let mut xs: Vec<f32> = Vec::new();
    for i in 0..7 {
        xs.push(back + (h.bow - back) * (i as f32) / 6.0);
    }
    for i in 0..6 {
        let (x0, x1) = (xs[i], xs[i + 1]);
        let (w0, w1) = ((beam_at(kind, x0) - 1.6).max(0.0), (beam_at(kind, x1) - 1.6).max(0.0));
        let (z0, z1) = (sheer_at(kind, x0) + 0.6, sheer_at(kind, x1) + 0.6);
        b.m.mat = MAT_CARPAINT;
        for side in 0..2 {
            let s = if side == 0 { -1.0 } else { 1.0 };
            b.quad(p(x0, s * w0, z0), p(x1, s * w1, z1), p(x1, 0.0, z1 + 3.0 * w1 / h.half), p(x0, 0.0, z0 + 3.0 * w0 / h.half), p(0.0, 0.0, 1.0), if i == 0 { c.top } else { c.side });
        }
    }
    b.m.mat = MAT_PLAIN;
    let w = inner_at(kind, back, h.floor);
    let wt = beam_at(kind, back) - 1.8;
    let zt = sheer_at(kind, back) + 0.6;
    b.quad(p(back, -w, h.floor), p(back, w, h.floor), p(back, wt, zt), p(back, -wt, zt), p(-1.0, 0.0, 0.0), c.inside);
    b.tri(p(back, -wt, zt), p(back, wt, zt), p(back, 0.0, zt + 2.8), p(-1.0, 0.0, 0.0), c.inside);
    // the windscreen: raked glass in a frame, three panes
    let ys: [f32; 4] = [-30.0, -13.0, 13.0, 30.0];
    let xb: [f32; 4] = [34.0, 44.0, 44.0, 34.0];
    for i in 0..3 {
        let (za, zd) = (zt + 4.4 - 0.1 * ys[i].abs(), zt + 4.4 - 0.1 * ys[i + 1].abs()); // on the crown of the deck
        let a = p(xb[i], ys[i], za);
        let d = p(xb[i + 1], ys[i + 1], zd);
        let at = p(xb[i] - 7.0, ys[i] * 0.9, za + 13.0);
        let dt = p(xb[i + 1] - 7.0, ys[i + 1] * 0.9, zd + 13.0);
        b.m.mat = MAT_CARGLASS;
        let glass = Color::rgb(150, 190, 214);
        b.quad(a, d, dt, at, p(1.0, 0.0, 0.4), glass);
        b.quad(a, d, dt, at, p(-1.0, 0.0, -0.4), glass);
        b.m.mat = MAT_ENAMEL;
        let frame = Color::rgb(196, 200, 208);
        b.bar(at, dt, 0.8, frame);
        if !far {
            b.bar(a, d, 0.8, frame);
            b.bar(a, at, 0.8, frame);
            if i == 2 {
                b.bar(d, dt, 0.8, frame);
            }
        }
    }
    // the console under the wheel
    b.m.mat = MAT_CARPAINT;
    b.cube(29.0, back, WHEEL_Y - 9.0, WHEEL_Y + 9.0, h.floor, 27.0, c.side);
    b.m.mat = MAT_PLAIN;
    b.cube(28.0, 29.2, WHEEL_Y - 8.0, WHEEL_Y + 8.0, 23.0, 26.0, Color::rgb(34, 36, 42));
    // the helm seat and the one beside it
    for side in 0..2 {
        let y = if side == 0 { -WHEEL_Y } else { WHEEL_Y };
        let leather = Color::rgb(206, 190, 160);
        b.cube(HELM_X - 4.0, HELM_X + 3.0, y - 3.0, y + 3.0, h.floor, 14.0, Color::rgb(96, 100, 108));
        b.cube(HELM_X - 8.0, HELM_X + 6.0, y - 8.0, y + 8.0, 14.0, 18.0, leather);
        b.cube(HELM_X - 11.0, HELM_X - 7.0, y - 8.0, y + 8.0, 17.0, 33.0, shade(leather, 0.94));
    }
    // the stern bench and the motor's board
    b.m.mat = MAT_PLAIN;
    let bench = inner_at(kind, -72.0, 14.0);
    b.cube(-82.0, -68.0, -bench, bench, h.floor, 14.0, c.inside);
    b.cube(-81.0, -69.0, -bench + 2.0, bench - 2.0, 14.0, 17.0, Color::rgb(206, 190, 160));
    b.cube(h.stern - 3.0, h.stern, -10.0, 10.0, 8.0, OUTBOARD_Z, Color::rgb(70, 72, 80));
    if far {
        return;
    }
    // a fuel tank, a coil of line on the foredeck and a cleat
    b.cube(-64.0, -54.0, -22.0, -9.0, h.floor, h.floor + 8.0, Color::rgb(186, 52, 40));
    b.cube(-61.0, -58.0, -17.0, -14.0, h.floor + 8.0, h.floor + 10.0, Color::rgb(34, 36, 42));
    let zn = sheer_at(kind, 74.0) + 2.6;
    b.m.mat = MAT_ENAMEL;
    b.bar(p(72.0, 0.0, zn), p(78.0, 0.0, zn + 0.4), 0.8, Color::rgb(210, 214, 222));
    b.m.mat = MAT_PLAIN;
    for i in 0..8 {
        let a = TWO_PI * (i as f32) / 8.0;
        let d = TWO_PI * ((i + 1) as f32) / 8.0;
        let z = sheer_at(kind, 60.0) + 4.0;
        b.bar(p(60.0 + 6.0 * cos(a), 6.0 * sin(a), z), p(60.0 + 6.0 * cos(d), 6.0 * sin(d), z), 0.9, Color::rgb(196, 176, 128));
    }
}

// The outboard about its pivot on the transom: the powerhead, the leg down into the water, the fin and the tiller's stub.
fn outboard(b: &mut Build, c: &Paint, far: bool) {
    let black = Color::rgb(34, 36, 44);
    b.m.mat = MAT_CARPAINT;
    b.cube(-9.0, 7.0, -7.0, 7.0, 4.0, 15.0, black);
    b.cube(-8.0, 5.0, -5.5, 5.5, 15.0, 18.0, black);
    b.cube(-9.2, 7.2, -7.2, 7.2, 9.0, 11.0, c.top);
    b.m.mat = MAT_PLAIN;
    let grey = Color::rgb(116, 120, 130);
    b.cube(-6.0, 0.0, -2.0, 2.0, -35.0, 4.0, grey);
    b.cube(-8.0, 3.0, -2.8, 2.8, -41.5, -35.0, grey);
    if !far {
        b.cube(-10.0, 1.0, -5.0, 5.0, -30.0, -28.8, grey); // the plate over the propeller
        b.cube(-4.0, 1.0, -0.5, 0.5, -48.0, -41.0, grey);
        b.cube(1.0, 6.0, -3.0, 3.0, -6.0, 3.0, black); // the clamp
    }
}

// A point of a propeller blade, twisted: `r` out along the direction (c, s) about the shaft, `w` across it.
fn blade(r: f32, w: f32, c: f32, s: f32) -> P {
    p(-3.0 + w * 0.35, r * c - w * s, r * s + w * c)
}

fn propeller(b: &mut Build, far: bool) {
    b.m.mat = MAT_ENAMEL;
    let bronze = Color::rgb(186, 160, 98);
    b.cube(-5.0, -1.0, -1.4, 1.4, -1.4, 1.4, bronze);
    if far {
        return;
    }
    for i in 0..3 {
        let a = TWO_PI * (i as f32) / 3.0;
        let (c, s) = (cos(a), sin(a));
        // a blade, twisted: its leading edge stands behind its trailing one
        let (p0, p1) = (blade(1.0, -1.5, c, s), blade(1.0, 1.5, c, s));
        let (p2, p3) = (blade(8.0, 3.2, c, s), blade(8.0, -3.2, c, s));
        b.quad(p0, p1, p2, p3, p(1.0, 0.0, 0.0), bronze);
        b.quad(p0, p1, p2, p3, p(-1.0, 0.0, 0.0), bronze);
    }
}

// The steering wheel about its hub, facing aft.
fn steering_wheel(b: &mut Build, far: bool) {
    b.m.mat = MAT_PLAIN;
    let col = Color::rgb(38, 34, 34);
    let n = if far { 6 } else { 12 };
    for i in 0..n {
        let a = TWO_PI * (i as f32) / (n as f32);
        let d = TWO_PI * ((i + 1) as f32) / (n as f32);
        b.bar(p(0.0, WHEEL_R * cos(a), WHEEL_R * sin(a)), p(0.0, WHEEL_R * cos(d), WHEEL_R * sin(d)), 0.8, col);
    }
    if far {
        return;
    }
    for i in 0..3 {
        let a = TWO_PI * (i as f32) / 3.0 + 0.5236;
        b.bar(p(0.0, 0.0, 0.0), p(0.0, 6.0 * cos(a), 6.0 * sin(a)), 0.5, Color::rgb(180, 184, 192));
    }
    b.bar(p(0.0, 0.0, 0.0), p(5.0, 0.0, 0.0), 0.8, col);
}

// ---------------------------------------------------------------- the whole boat

pub fn boat_mesh(kind: u8, paint: u8, far: bool) -> SkinMesh {
    let c = paints(kind, paint);
    let h = hull(kind);
    let mut b = Build { m: SkinMesh::new(), bone: 0 };
    shell(&mut b, kind, &c, far);
    transom(&mut b, kind, &c);
    rails(&mut b, kind, &c, far);
    floor(&mut b, kind, &c, far, if kind == MOTOR { 40.0 } else { h.bow });
    if kind == MOTOR {
        motor_fittings(&mut b, &c, far);
        b.bone = 1;
        outboard(&mut b, &c, far);
        b.bone = 2;
        propeller(&mut b, far);
        b.bone = 3;
        steering_wheel(&mut b, far);
    } else {
        row_fittings(&mut b, &c, far);
        b.bone = 1;
        oar(&mut b, -1.0, &c, far);
        b.bone = 2;
        oar(&mut b, 1.0, &c, far);
    }
    let r = ((h.bow - h.stern) * 0.5 + 10.0) * 0.01;
    if r > b.m.radius {
        b.m.radius = r;
    }
    b.m
}

// What moves on a boat.
#[derive(Clone, Copy)]
pub struct Moving {
    pub sweep: f32, // of the oars, radians: the blades forward of square when positive
    pub dip: f32,   // how far the blades are lowered, radians
    pub steer: f32, // of the outboard and the wheel, -1 to 1 (positive: turning to port)
    pub spin: f32,  // of the propeller, radians
    pub shipped: bool, // the oars are in, lying on the thwarts (sweep and dip do not count)
}

// Oars in, nothing turning.
pub fn at_rest() -> Moving {
    Moving { sweep: 0.0, dip: 0.0, steer: 0.0, spin: 0.0, shipped: true }
}

fn pivot(x: f32, y: f32, z: f32) -> Mat4 {
    Mat4::translation(fang_pos(p(x, y, z)))
}

// The matrix of every bone.
pub fn bones(kind: u8, m: &Moving) -> Vec<Mat4> {
    let mut out: Vec<Mat4> = Vec::new();
    out.push(Mat4::IDENTITY);
    if kind == MOTOR {
        let leg = pivot(OUTBOARD_X, 0.0, OUTBOARD_Z).mul(&Mat4::rotation_y(-m.steer * 0.55));
        let screw = leg.mul(&pivot(PROP_X, 0.0, PROP_Z)).mul(&Mat4::rotation_x(m.spin));
        out.push(leg);
        out.push(screw);
        out.push(pivot(WHEEL_X, WHEEL_Y, WHEEL_Z).mul(&Mat4::rotation_x(-m.steer * 2.0)));
        return out;
    }
    let y = beam_at(ROW, ROWLOCK_X) - 1.0;
    for side in 0..2 {
        let s = if side == 0 { -1.0 } else { 1.0 };
        if m.shipped {
            // along the boat, blades aft
            out.push(pivot(8.0 + 2.0 * s, s * 6.0, 12.2).mul(&Mat4::rotation_y(s * -1.5708)));
        } else {
            out.push(pivot(ROWLOCK_X, s * y, ROWLOCK_Z).mul(&Mat4::rotation_y(s * m.sweep)).mul(&Mat4::rotation_x(s * m.dip)));
        }
    }
    out
}

// Where the hands of the one in the boat are, the left and the right, in the model's space: on the handles of the oars as `m` has them
// (a rower looks aft, so his left hand holds the starboard oar) or on the rim of the wheel.
pub fn grips(kind: u8, m: &Moving) -> (Vec3, Vec3) {
    let b = bones(kind, m);
    if kind == MOTOR {
        let l = b[3].transform_point(fang_pos(p(-0.8, -WHEEL_R * 0.87, WHEEL_R * 0.4)));
        let r = b[3].transform_point(fang_pos(p(-0.8, WHEEL_R * 0.87, WHEEL_R * 0.4)));
        return (l, r);
    }
    (b[2].transform_point(fang_pos(p(0.0, -GRIP, 0.0))), b[1].transform_point(fang_pos(p(0.0, GRIP, 0.0))))
}
