// boatmodel - the boats as they are drawn (docs/design/water.md, "Boats"): a clinker-built rowing boat of 4 m and an open motor boat
// of 5.5 m, each in four paints, near and far, as SkinMeshes built in the manner of carbody.rs, and the ferry of 18 m
// (docs/design/landmarks.md, "The ferry"), of which there is one.
//
// Built in boat units, which are game units (x forward, +y to starboard, z up); z = 0 is the still waterline and x = 0 the middle of
// the boat. A triangle is wound by the way it has to face. The rowing boat's bones are the hull and the two oars; the motor boat's are
// the hull, the outboard, its propeller and the steering wheel. A bone's vertices are given about its pivot (`bone_rest`).
//
// The water is drawn after the boat and does not know of it. So the floor of a boat lies above the still waterline, by more than the
// swell can stand off a plane over the length of the hull (about 2 units for the rowing boat, 4 for the motor boat), and whoever
// draws a boat that leans or trims lifts it by as much as an edge of the floor would dip (boats.rs, `Pose`).

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CARGLASS, MAT_CARPAINT, MAT_ENAMEL};
use fang::color::Color;
use fang::math::{cos, sin, Mat4, Vec3, TWO_PI};
use fang::skin::SkinMesh;

use crate::cyrillic;

pub const ROW: u8 = 0;
pub const MOTOR: u8 = 1;
pub const FERRY: u8 = 2;
pub const KINDS: usize = 3;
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
    if kind == FERRY {
        Hull { stern: -300.0, bow: 300.0, half: 107.0, draught: 30.0, sheer: 38.0, sheer_bow: 38.0, sheer_stern: 38.0, floor: 38.0 }
    } else if kind == MOTOR {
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
    if kind == FERRY {
        ([FERRY_SEAT[0], FERRY_SEAT[1], hull(FERRY).floor + FERRY_SEAT[2]], false)
    } else if kind == MOTOR {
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
    if kind == FERRY {
        return ferry_beam(x);
    }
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
    if kind == FERRY {
        return Vec::new(); // her deck stands over any wave
    }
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
    let oak = Color::rgb(118, 86, 56);
    let pine = Color::rgb(138, 108, 72);
    if kind == ROW {
        // weathered oiled wood, off-white with faded navy, pine green with muted cream, oxide red with off-white
        let (side, top, mat) = match paint {
            0 => (Color::rgb(122, 82, 48), Color::rgb(96, 62, 36), MAT_PLAIN),
            1 => (Color::rgb(196, 198, 190), Color::rgb(46, 68, 98), MAT_ENAMEL),
            2 => (Color::rgb(48, 76, 62), Color::rgb(186, 176, 146), MAT_ENAMEL),
            _ => (Color::rgb(128, 56, 44), Color::rgb(196, 194, 184), MAT_ENAMEL),
        };
        let bottom = if paint == 0 { Color::rgb(72, 48, 32) } else { Color::rgb(54, 38, 34) };
        return Paint { bottom: bottom, side: side, top: top, inside: Color::rgb(114, 92, 66), wood: oak, floor: pine, mat: mat };
    }
    // weathered fiberglass off-white/slate, maritime burgundy, faded navy, weathered olive-ochre
    let (side, top) = match paint {
        0 => (Color::rgb(204, 204, 196), Color::rgb(44, 68, 102)),
        1 => (Color::rgb(126, 44, 42), Color::rgb(202, 200, 192)),
        2 => (Color::rgb(40, 52, 74), Color::rgb(190, 192, 188)),
        _ => (Color::rgb(162, 146, 108), Color::rgb(46, 50, 56)),
    };
    Paint { bottom: Color::rgb(44, 48, 54), side: side, top: top, inside: Color::rgb(164, 166, 162), wood: oak, floor: Color::rgb(104, 108, 110), mat: MAT_CARPAINT }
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
    let mot_near: [f32; 8] = [0.0, 0.34, 0.42, 0.56, 0.70, 0.82, 0.91, 1.0];
    let mot_far: [f32; 4] = [0.0, 0.4, 0.82, 1.0];
    let mut cuts: Vec<f32> = Vec::new();
    if far {
        for i in 0..4 {
            cuts.push(if kind == ROW { row_far[i] } else { mot_far[i] });
        }
    } else if kind == ROW {
        for i in 0..7 {
            cuts.push(row_near[i]);
        }
    } else {
        for i in 0..8 {
            cuts.push(mot_near[i]);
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
                    // (not where the two sides have drawn together: there it would lie in the plane of the other side's outside)
                    let q = [p(x0, s * e0.0, e0.1), p(x1, s * e1.0, e1.1), p(x1, s * f1.0, f1.1), p(x0, s * f0.0, f0.1)];
                    if e0.0 + e1.0 + f1.0 > 0.0 {
                        b.tri(q[0], q[1], q[2], p(0.0, -s, 0.6), inner);
                    }
                    if e0.0 + f1.0 + f0.0 > 0.0 {
                        b.tri(q[0], q[2], q[3], p(0.0, -s, 0.6), inner);
                    }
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
    let cap = if kind == ROW { c.wood } else { Color::rgb(126, 130, 136) };
    let rub = if kind == ROW { shade(c.wood, 0.72) } else { Color::rgb(34, 36, 40) };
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

// One oar about its pivot, lying out to the side s (-1 port, 1 starboard): the handle inboard, sculpted tapered paddle blade outboard.
fn oar(b: &mut Build, s: f32, c: &Paint, far: bool) {
    b.m.mat = MAT_PLAIN;
    let shaft = Color::rgb(154, 122, 80);
    b.bar(p(0.0, s * -18.0, 0.0), p(0.0, s * 46.0, 0.0), 1.05, shaft);
    if !far {
        b.bar(p(0.0, s * -23.0, 0.0), p(0.0, s * -15.0, 0.0), 1.35, Color::rgb(78, 54, 36));
        b.bar(p(0.0, s * -2.5, 0.0), p(0.0, s * 2.5, 0.0), 1.45, Color::rgb(78, 54, 36));
    }
    // tapered paddle-shaped blade (wider rounded tip)
    let tip = if c.mat == MAT_ENAMEL { c.top } else { shaft };
    let y0 = s * 43.0;
    let y1 = s * 56.0;
    let y2 = s * 61.5;
    for side_x in [-0.55f32, 0.55] {
        b.quad(p(side_x, y0, -2.1), p(side_x, y1, -4.1), p(side_x, y1, 4.1), p(side_x, y0, 2.1), p(side_x, 0.0, 0.0), shaft);
        b.quad(p(side_x, y1, -4.1), p(side_x, y2, -3.2), p(side_x, y2, 3.2), p(side_x, y1, 4.1), p(side_x, 0.0, 0.0), tip);
    }
    b.quad(p(-0.55, y0, 2.1), p(0.55, y0, 2.1), p(0.55, y1, 4.1), p(-0.55, y1, 4.1), p(0.0, 0.0, 1.0), shaft);
    b.quad(p(-0.55, y0, -2.1), p(0.55, y0, -2.1), p(0.55, y1, -4.1), p(-0.55, y1, -4.1), p(0.0, 0.0, -1.0), shaft);
    b.quad(p(-0.55, y1, 4.1), p(0.55, y1, 4.1), p(0.55, y2, 3.2), p(-0.55, y2, 3.2), p(0.0, 0.0, 1.0), tip);
    b.quad(p(-0.55, y1, -4.1), p(0.55, y1, -4.1), p(0.55, y2, -3.2), p(-0.55, y2, -3.2), p(0.0, 0.0, -1.0), tip);
    b.quad(p(-0.55, y2, -3.2), p(0.55, y2, -3.2), p(0.55, y2, 3.2), p(-0.55, y2, 3.2), p(0.0, s, 0.0), tip);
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
    // 5-pane curved wrap-around marine windscreen in slim dark anodized aluminum frame
    let ys: [f32; 6] = [-30.0, -23.0, -11.0, 11.0, 23.0, 30.0];
    let xb: [f32; 6] = [26.0, 35.5, 43.0, 43.0, 35.5, 26.0];
    let yt: [f32; 6] = [-27.5, -21.0, -10.0, 10.0, 21.0, 27.5];
    let xt: [f32; 6] = [19.5, 28.5, 35.5, 35.5, 28.5, 19.5];
    for i in 0..5 {
        let za = zt + 4.4 - 0.1 * ys[i].abs();
        let zd = zt + 4.4 - 0.1 * ys[i + 1].abs();
        let a = p(xb[i], ys[i], za);
        let d = p(xb[i + 1], ys[i + 1], zd);
        let at = p(xt[i], yt[i], za + 12.6);
        let dt = p(xt[i + 1], yt[i + 1], zd + 12.6);
        b.m.mat = MAT_CARGLASS;
        let glass = Color::rgb(48, 62, 72);
        b.quad(a, d, dt, at, p(1.0, 0.0, 0.4), glass);
        b.quad(a, d, dt, at, p(-1.0, 0.0, -0.4), glass);
        b.m.mat = MAT_ENAMEL;
        let frame = Color::rgb(58, 62, 68);
        b.bar(at, dt, 0.65, frame);
        if !far {
            b.bar(a, d, 0.65, frame);
            b.bar(a, at, 0.65, frame);
            if i == 4 {
                b.bar(d, dt, 0.65, frame);
            }
        }
    }
    // the console under the wheel, dark dash panel, recessed gauges & side throttle lever
    b.m.mat = MAT_CARPAINT;
    b.cube(29.0, back, WHEEL_Y - 9.0, WHEEL_Y + 9.0, h.floor, 27.0, c.side);
    b.m.mat = MAT_PLAIN;
    b.cube(28.0, 29.2, WHEEL_Y - 8.2, WHEEL_Y + 8.2, 22.8, 26.2, Color::rgb(30, 32, 36));
    if !far {
        for dy in [-4.5f32, 4.5] {
            b.cube(27.5, 28.0, WHEEL_Y + dy - 1.8, WHEEL_Y + dy + 1.8, 23.4, 25.6, Color::rgb(82, 86, 92));
            b.cube(27.2, 27.5, WHEEL_Y + dy - 1.2, WHEEL_Y + dy + 1.2, 23.8, 25.2, Color::rgb(24, 26, 30));
        }
        // throttle lever beside the wheel
        b.m.mat = MAT_ENAMEL;
        b.bar(p(29.0, WHEEL_Y + 9.6, 23.0), p(25.5, WHEEL_Y + 9.6, 29.0), 0.55, Color::rgb(138, 142, 148));
        b.m.mat = MAT_PLAIN;
        b.cube(24.3, 26.7, WHEEL_Y + 8.8, WHEEL_Y + 10.6, 28.4, 30.2, Color::rgb(28, 30, 34));
    }
    // the helm seat and passenger seat: slim tubular pedestals, weathered marine vinyl cushions, contoured tapered reclined shells
    let vinyl = Color::rgb(138, 132, 120);
    let shell = Color::rgb(64, 68, 74);
    let post = Color::rgb(68, 72, 78);
    for side in 0..2 {
        let y = if side == 0 { -WHEEL_Y } else { WHEEL_Y };
        b.m.mat = MAT_PLAIN;
        b.cube(HELM_X - 4.2, HELM_X + 3.2, y - 4.2, y + 4.2, h.floor, h.floor + 1.0, post);
        b.m.mat = MAT_ENAMEL;
        b.bar(p(HELM_X - 0.5, y, h.floor + 1.0), p(HELM_X - 0.5, y, 14.2), 1.6, post);
        // seat pan base & weathered marine vinyl cushion (top stays at z = 18.0 for seat anchor)
        b.m.mat = MAT_PLAIN;
        b.cube(HELM_X - 7.8, HELM_X + 5.8, y - 7.8, y + 7.8, 13.8, 15.2, shell);
        b.cube(HELM_X - 7.2, HELM_X + 6.0, y - 7.5, y + 7.5, 15.2, 18.0, vinyl);
        // tapered reclined backrest: vinyl front face + weathered dark slate molded rear shell
        let (x0, x1) = (HELM_X - 6.6, HELM_X - 10.8);
        let (z0, z1) = (16.5, 31.8);
        let (yl0, yr0) = (y - 7.4, y + 7.4);
        let (yl1, yr1) = (y - 6.2, y + 6.2);
        let th = 2.4;
        // cushion front
        b.quad(p(x0, yl0, z0), p(x0, yr0, z0), p(x1, yr1, z1), p(x1, yl1, z1), p(1.0, 0.0, 0.3), shade(vinyl, 0.94));
        // molded rear shell
        b.quad(p(x0 - th, yl0, z0), p(x0 - th, yr0, z0), p(x1 - th, yr1, z1), p(x1 - th, yl1, z1), p(-1.0, 0.0, -0.3), shell);
        b.quad(p(x1, yl1, z1), p(x1, yr1, z1), p(x1 - th, yr1, z1), p(x1 - th, yl1, z1), p(0.0, 0.0, 1.0), shell);
        b.quad(p(x0, yl0, z0), p(x1, yl1, z1), p(x1 - th, yl1, z1), p(x0 - th, yl0, z0), p(0.0, -1.0, 0.0), shell);
        b.quad(p(x0, yr0, z0), p(x1, yr1, z1), p(x1 - th, yr1, z1), p(x0 - th, yr0, z0), p(0.0, 1.0, 0.0), shell);
    }
    // the stern bench with backrest bolster and the motor's mounting board (trimmed narrower to show the sculpted outboard cleanly)
    b.m.mat = MAT_PLAIN;
    let bench = inner_at(kind, -72.0, 14.0);
    b.cube(-82.0, -68.0, -bench, bench, h.floor, 14.0, c.inside);
    b.cube(-81.0, -69.0, -bench + 2.0, bench - 2.0, 14.0, 17.0, vinyl);
    b.cube(-84.0, -80.5, -bench + 4.0, bench - 4.0, 17.0, 23.0, vinyl);
    b.cube(h.stern - 2.6, h.stern, -7.2, 7.2, 11.0, OUTBOARD_Z, Color::rgb(52, 54, 60));
    if far {
        return;
    }
    // stainless bow pulpit rail, bow navigation light housing & stern anchor light pole
    b.m.mat = MAT_ENAMEL;
    let metal = Color::rgb(156, 160, 166);
    for side in [-1.0f32, 1.0] {
        let z0 = sheer_at(kind, 46.0) + 1.8;
        let z1 = sheer_at(kind, 72.0) + 2.0;
        let z2 = sheer_at(kind, 89.0) + 2.4;
        let p0 = p(46.0, side * 26.5, z0 + 7.2);
        let p1 = p(72.0, side * 14.5, z1 + 7.6);
        let p2 = p(89.0, side * 3.5, z2 + 8.0);
        b.bar(p(46.0, side * 26.5, z0), p0, 0.45, metal);
        b.bar(p(72.0, side * 14.5, z1), p1, 0.45, metal);
        b.bar(p0, p1, 0.45, metal);
        b.bar(p1, p2, 0.45, metal);
    }
    b.bar(p(89.0, -3.5, sheer_at(kind, 89.0) + 10.4), p(89.0, 3.5, sheer_at(kind, 89.0) + 10.4), 0.45, metal);
    // stern white anchor/navigation light pole
    b.bar(p(-82.5, 22.0, sheer_at(kind, -82.5) + 1.0), p(-82.5, 22.0, sheer_at(kind, -82.5) + 15.0), 0.42, metal);
    b.cube(-83.6, -81.4, 20.9, 23.1, sheer_at(kind, -82.5) + 15.0, sheer_at(kind, -82.5) + 17.0, Color::rgb(220, 220, 206));
    // bow port/starboard nav lights
    let zn_nav = sheer_at(kind, 79.0) + 2.2;
    b.cube(77.5, 80.5, -9.0, -6.5, zn_nav, zn_nav + 2.0, Color::rgb(176, 38, 36));
    b.cube(77.5, 80.5, 6.5, 9.0, zn_nav, zn_nav + 2.0, Color::rgb(42, 138, 68));
    // a fuel tank, a coil of line on the foredeck and a cleat
    b.cube(-64.0, -54.0, -22.0, -9.0, h.floor, h.floor + 8.0, Color::rgb(136, 44, 38));
    b.cube(-61.0, -58.0, -17.0, -14.0, h.floor + 8.0, h.floor + 10.0, Color::rgb(30, 32, 36));
    let zn = sheer_at(kind, 74.0) + 2.6;
    b.m.mat = MAT_ENAMEL;
    b.bar(p(72.0, 0.0, zn), p(78.0, 0.0, zn + 0.4), 0.8, Color::rgb(156, 160, 166));
    b.m.mat = MAT_PLAIN;
    for i in 0..8 {
        let a = TWO_PI * (i as f32) / 8.0;
        let d = TWO_PI * ((i + 1) as f32) / 8.0;
        let z = sheer_at(kind, 60.0) + 4.0;
        b.bar(p(60.0 + 6.0 * cos(a), 6.0 * sin(a), z), p(60.0 + 6.0 * cos(d), 6.0 * sin(d), z), 0.9, Color::rgb(152, 138, 104));
    }
}

fn oct_ring(x0: f32, x1: f32, hy: f32, ch: f32, z: f32) -> [P; 8] {
    [
        p(x0 + ch, -hy, z),
        p(x1 - ch, -hy, z),
        p(x1, -hy + ch, z),
        p(x1, hy - ch, z),
        p(x1 - ch, hy, z),
        p(x0 + ch, hy, z),
        p(x0, hy - ch, z),
        p(x0, -hy + ch, z),
    ]
}

fn loft_ring(b: &mut Build, a: &[P; 8], c: &[P; 8], col: Color) {
    for i in 0..8 {
        let j = (i + 1) % 8;
        let o = p((a[i][0] + a[j][0]) * 0.5 - (-1.0), (a[i][1] + a[j][1]) * 0.5, 0.0);
        b.quad(a[i], a[j], c[j], c[i], o, col);
    }
}

fn cap_ring(b: &mut Build, r: &[P; 8], cx: f32, dir_z: f32, col: Color) {
    let mid = p(cx, 0.0, r[0][2]);
    let o = p(0.0, 0.0, dir_z);
    for i in 0..8 {
        let j = (i + 1) % 8;
        b.tri(mid, r[i], r[j], o, col);
    }
}

// Sculpted outboard motor about its pivot on the transom: tapered chamfered cowling, rear intake louver, tapered leg, cavitation plate & bullet gearcase.
fn outboard(b: &mut Build, c: &Paint, far: bool) {
    let cowl = Color::rgb(32, 34, 38);
    let pan = Color::rgb(46, 50, 56);
    let leg = Color::rgb(54, 58, 64);
    let accent = shade(c.top, 0.85);
    let r0 = oct_ring(-6.6, 4.8, 4.6, 1.4, 3.5);
    let r1 = oct_ring(-8.6, 6.8, 6.3, 1.8, 6.6);
    let r2 = oct_ring(-8.6, 6.6, 6.2, 1.8, 9.6);
    let r3 = oct_ring(-8.4, 6.2, 6.0, 1.8, 11.4);
    let r4 = oct_ring(-8.0, 5.8, 5.6, 1.8, 14.2);
    let r5 = oct_ring(-6.8, 4.0, 4.3, 1.4, 17.4);
    let r6 = oct_ring(-5.4, 2.8, 3.0, 1.0, 18.6);
    b.m.mat = MAT_PLAIN;
    cap_ring(b, &r0, -0.9, -1.0, pan);
    loft_ring(b, &r0, &r1, pan);
    b.m.mat = MAT_CARPAINT;
    loft_ring(b, &r1, &r2, cowl);
    loft_ring(b, &r2, &r3, accent);
    loft_ring(b, &r3, &r4, cowl);
    loft_ring(b, &r4, &r5, cowl);
    loft_ring(b, &r5, &r6, cowl);
    cap_ring(b, &r6, -1.3, 1.0, cowl);
    // recessed rear intake vent louver on the cowling
    if !far {
        b.m.mat = MAT_PLAIN;
        b.quad(p(-8.35, -3.2, 14.0), p(-8.35, 3.2, 14.0), p(-7.7, 3.0, 16.0), p(-7.7, -3.0, 16.0), p(-1.0, 0.0, 0.2), Color::rgb(18, 20, 22));
    }
    // tapered hydrodynamic midsection leg
    b.m.mat = MAT_PLAIN;
    let m_top = [p(-6.2, -2.5, 3.5), p(2.0, -2.5, 3.5), p(2.0, 2.5, 3.5), p(-6.2, 2.5, 3.5)];
    let m_bot = [p(-5.8, -1.6, -34.0), p(0.6, -1.6, -34.0), p(0.6, 1.6, -34.0), p(-5.8, 1.6, -34.0)];
    for i in 0..4 {
        let j = (i + 1) % 4;
        let o = p((m_top[i][0] + m_top[j][0]) * 0.5 + 2.0, (m_top[i][1] + m_top[j][1]) * 0.5, 0.0);
        b.quad(m_top[i], m_top[j], m_bot[j], m_bot[i], o, leg);
    }
    // streamlined bullet lower gearcase torpedo (rear meets prop hub at x = -5.0, z = -39.0)
    let g0 = oct_ring(-6.8, 2.4, 2.3, 0.9, -41.5);
    let g1 = oct_ring(-6.6, 3.6, 2.6, 1.0, -39.0);
    let g2 = oct_ring(-6.4, 2.6, 2.2, 0.9, -35.0);
    cap_ring(b, &g0, -2.2, -1.0, leg);
    loft_ring(b, &g0, &g1, leg);
    loft_ring(b, &g1, &g2, leg);
    cap_ring(b, &g2, -1.9, 1.0, leg);
    if !far {
        // anti-cavitation plate, swept skeg fin and twin transom clamps
        b.cube(-10.0, 1.6, -4.8, 4.8, -30.5, -29.5, leg);
        b.quad(p(-4.8, -0.5, -41.4), p(1.4, -0.5, -41.4), p(-0.6, -0.5, -47.8), p(-4.4, -0.5, -47.8), p(0.0, -1.0, 0.0), leg);
        b.quad(p(-4.8, 0.5, -41.4), p(1.4, 0.5, -41.4), p(-0.6, 0.5, -47.8), p(-4.4, 0.5, -47.8), p(0.0, 1.0, 0.0), leg);
        for side in [-1.0f32, 1.0] {
            let cy = side * 2.6;
            b.cube(1.6, 6.0, cy - 0.9, cy + 0.9, -5.5, 3.2, Color::rgb(30, 32, 36));
        }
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
    if kind == FERRY {
        return ferry_mesh(far); // one ferry, one coat of paint
    }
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
    if kind == FERRY {
        let [x, y, z] = FERRY_WHEEL;
        out.push(pivot(x, y, hull(FERRY).floor + z).mul(&Mat4::rotation_x(-m.steer * 2.0)));
        return out;
    }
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

// The middle of the steering wheel, in the model's space. None: a boat with oars.
pub fn hub(kind: u8) -> Option<Vec3> {
    let still = Moving { sweep: 0.0, dip: 0.0, steer: 0.0, spin: 0.0, shipped: false };
    let bone = if kind == FERRY { 1 } else if kind == MOTOR { 3 } else { return None };
    Some(bones(kind, &still)[bone].transform_point(fang_pos(p(0.0, 0.0, 0.0))))
}

// Where the hands of the one in the boat are, the left and the right, in the model's space: on the handles of the oars as `m` has them
// (a rower looks aft, so his left hand holds the starboard oar) or on the rim of the wheel.
pub fn grips(kind: u8, m: &Moving) -> (Vec3, Vec3) {
    let b = bones(kind, m);
    if kind == FERRY {
        let l = b[1].transform_point(fang_pos(p(-1.0, -FERRY_WHEEL_R * 0.87, FERRY_WHEEL_R * 0.4)));
        let r = b[1].transform_point(fang_pos(p(-1.0, FERRY_WHEEL_R * 0.87, FERRY_WHEEL_R * 0.4)));
        return (l, r);
    }
    if kind == MOTOR {
        let l = b[3].transform_point(fang_pos(p(-0.8, -WHEEL_R * 0.87, WHEEL_R * 0.4)));
        let r = b[3].transform_point(fang_pos(p(-0.8, WHEEL_R * 0.87, WHEEL_R * 0.4)));
        return (l, r);
    }
    (b[2].transform_point(fang_pos(p(0.0, -GRIP, 0.0))), b[1].transform_point(fang_pos(p(0.0, GRIP, 0.0))))
}

// ---------------------------------------------------------------- the ferry

// Her measures, which boats.rs also stops people by: how far the ramp at each end reaches beyond the hull, where the rails stand beside the
// middle and how high, how high the wheelhouse is, and where on the deck one stands who has left the wheel.
pub const FLAP: f32 = 30.0;
pub const RAIL_Y: f32 = 104.0;
pub const RAIL_HIGH: f32 = 30.0;
pub const HOUSE_HIGH: f32 = 84.0;
pub const DOOR_STEP: f32 = -8.0;

const HOUSE: [f32; 4] = [-56.0, 56.0, -104.0, -40.0]; // the wheelhouse on the port side: x0, x1, y0, y1
const HOUSE_DOOR: f32 = 20.0; // half as wide as the doorway in its side to the deck
const FERRY_SEAT: [f32; 3] = [6.0, -74.0, 14.0]; // the helm's stool, its top over the deck
const FERRY_WHEEL: [f32; 3] = [21.0, -74.0, 23.0]; // and the wheel before it
const FERRY_WHEEL_R: f32 = 8.0;

// What is solid on her deck within the rails, for collision: the wheelhouse's walls and the console in it (x0, x1, y0, y1).
pub fn wheelhouse_walls() -> [[f32; 4]; 6] {
    let [x0, x1, y0, y1] = HOUSE;
    [[x0, x0 + 4.0, y0, y1], [x1 - 4.0, x1, y0, y1], [x0 + 4.0, x1 - 4.0, y0, y0 + 4.0], [x0 + 4.0, -HOUSE_DOOR, y1 - 4.0, y1], [HOUSE_DOOR, x1 - 4.0, y1 - 4.0, y1], [32.0, x1 - 4.0, -90.0, -58.0]]
}

// Half her beam at x: a barge, a little narrower at the ends.
fn ferry_beam(x: f32) -> f32 {
    let h = hull(FERRY);
    h.half - (x.abs() - 250.0).max(0.0) * 0.22
}

const FERRY_WHITE: (u8, u8, u8) = (196, 192, 178);
const FERRY_BLUE: (u8, u8, u8) = (58, 86, 104);
const FERRY_RUST: (u8, u8, u8) = (112, 82, 62);

fn rgb(c: (u8, u8, u8)) -> Color {
    Color::rgb(c.0, c.1, c.2)
}

// The hull from its bottom to the deck's edge: bands of paint round both sides and both raked ends.
fn ferry_hull(b: &mut Build) {
    let h = hull(FERRY);
    let deck = h.floor;
    // the bands: from z0 to z1, their colour
    let bands: [(f32, f32, (u8, u8, u8)); 5] = [(-h.draught, 3.0, (104, 48, 38)), (3.0, 9.0, (30, 32, 36)), (9.0, 22.0, FERRY_BLUE), (22.0, 32.0, FERRY_BLUE), (32.0, deck, FERRY_WHITE)];
    // the ends are raked: the hull is shorter at the bottom
    let rake = |z: f32| 26.0 * ((9.0 - z) / (9.0 + h.draught)).max(0.0);
    let xs: [f32; 4] = [-250.0, -84.0, 84.0, 250.0];
    for (k, &(z0, z1, col)) in bands.iter().enumerate() {
        let c = shade(rgb(col), if k % 2 == 0 { 1.0 } else { 0.93 });
        b.m.mat = MAT_PLAIN;
        for side in 0..2 {
            let s = if side == 0 { -1.0 } else { 1.0 };
            for i in 0..3 {
                b.quad(p(xs[i], s * h.half, z0), p(xs[i + 1], s * h.half, z0), p(xs[i + 1], s * h.half, z1), p(xs[i], s * h.half, z1), p(0.0, s, 0.0), c);
            }
            for e in 0..2 {
                let d = if e == 0 { -1.0 } else { 1.0 };
                let end = |z: f32| d * (h.bow - rake(z));
                b.quad(p(d * 250.0, s * h.half, z0), p(end(z0), s * ferry_beam(h.bow), z0), p(end(z1), s * ferry_beam(h.bow), z1), p(d * 250.0, s * h.half, z1), p(d * 0.2, s, 0.0), c);
            }
        }
        for e in 0..2 {
            let d = if e == 0 { -1.0 } else { 1.0 };
            let (a0, a1, w) = (d * (h.bow - rake(z0)), d * (h.bow - rake(z1)), ferry_beam(h.bow));
            b.quad(p(a0, -w, z0), p(a0, w, z0), p(a1, w, z1), p(a1, -w, z1), p(d, 0.0, -0.2), shade(c, 0.9));
        }
    }
    let low = -h.draught;
    let (w, x) = (ferry_beam(h.bow), h.bow - rake(low));
    let under = rgb((70, 34, 28));
    b.quad(p(-250.0, -h.half, low), p(250.0, -h.half, low), p(250.0, h.half, low), p(-250.0, h.half, low), p(0.0, 0.0, -1.0), under);
    for e in 0..2 {
        let d = if e == 0 { -1.0 } else { 1.0 };
        b.quad(p(d * 250.0, -h.half, low), p(d * x, -w, low), p(d * x, w, low), p(d * 250.0, h.half, low), p(0.0, 0.0, -1.0), under);
    }
}

// The deck in plates of worn steel, the way for a car marked on it, and a short level ramp at each end.
fn ferry_deck(b: &mut Build, far: bool) {
    let h = hull(FERRY);
    let z = h.floor;
    let steel = rgb((112, 108, 100));
    b.m.mat = MAT_PLAIN;
    let cuts: [f32; 10] = [-300.0, -250.0, -188.0, -126.0, -63.0, 0.0, 63.0, 126.0, 250.0, 300.0];
    let across = if far { 1 } else { 4 };
    for i in 0..9 {
        let (x0, x1) = (cuts[i], cuts[i + 1]);
        let (w0, w1) = (ferry_beam(x0), ferry_beam(x1));
        for k in 0..across {
            let v0 = -1.0 + 2.0 * (k as f32) / (across as f32);
            let v1 = -1.0 + 2.0 * ((k + 1) as f32) / (across as f32);
            let tone = [1.0, 0.9, 0.95, 0.86, 0.98][(i * 3 + k * 2) % 5];
            b.quad(p(x0, v0 * w0, z), p(x1, v0 * w1, z), p(x1, v1 * w1, z), p(x0, v1 * w0, z), p(0.0, 0.0, 1.0), shade(steel, tone));
        }
    }
    // the ramps, let down level: a plate with a rusty lip and ribs for the wheels
    for e in 0..2 {
        let d = if e == 0 { -1.0 } else { 1.0 };
        let (x0, x1) = (d * h.bow, d * (h.bow + FLAP));
        b.cube(x0.min(x1), x0.max(x1), -96.0, 96.0, z - 5.0, z - 0.6, shade(steel, 0.8));
        if far {
            continue;
        }
        let lip = d * (h.bow + FLAP - 6.0);
        b.quad(p(lip, -96.0, z), p(x1, -96.0, z), p(x1, 96.0, z), p(lip, 96.0, z), p(0.0, 0.0, 1.0), rgb(FERRY_RUST));
        for k in 0..3 {
            let x = d * (h.bow + 5.0 + 7.0 * (k as f32));
            b.quad(p(x, -92.0, z), p(x + 2.0, -92.0, z), p(x + 2.0, 92.0, z), p(x, 92.0, z), p(0.0, 0.0, 1.0), shade(steel, 1.15));
        }
        // the hinges and the chains' posts
        for s in [-100.0f32, 100.0] {
            b.cube(d * h.bow - 7.0, d * h.bow + 1.0, s - 4.0, s + 4.0, z, z + 9.0, rgb((60, 56, 52)));
        }
    }
    if far {
        return;
    }
    // rust where water stands, and the faded lines of the lane
    let patches: [[f32; 4]; 7] = [[-240.0, -196.0, 30.0, 74.0], [-150.0, -104.0, -92.0, -70.0], [-90.0, -66.0, 52.0, 98.0], [96.0, 150.0, -96.0, -50.0], [160.0, 184.0, 22.0, 46.0], [214.0, 262.0, 62.0, 90.0], [-286.0, -262.0, -60.0, -18.0]];
    for (k, q) in patches.iter().enumerate() {
        let col = shade(rgb(FERRY_RUST), 0.85 + 0.06 * (k % 3) as f32);
        b.quad(p(q[0], q[2], z + 0.6), p(q[1], q[2] + 6.0, z + 0.6), p(q[1] - 8.0, q[3], z + 0.6), p(q[0] + 5.0, q[3] - 7.0, z + 0.6), p(0.0, 0.0, 1.0), col);
    }
    for y in [-30.0f32, 88.0] {
        for k in 0..9 {
            let x = -268.0 + 62.0 * (k as f32);
            b.quad(p(x, y - 2.0, z + 1.2), p(x + 40.0, y - 2.0, z + 1.2), p(x + 40.0, y + 2.0, z + 1.2), p(x, y + 2.0, z + 1.2), p(0.0, 0.0, 1.0), rgb((186, 160, 84)));
        }
    }
}

// The rubbing strake, the rails, the tyres hung over the sides, rust run down from the scuppers and the bollards at the corners.
fn ferry_sides(b: &mut Build, far: bool) {
    let h = hull(FERRY);
    let z = h.floor;
    let black = rgb((34, 34, 36));
    let rail = rgb((170, 166, 152));
    for side in 0..2 {
        let s = if side == 0 { -1.0 } else { 1.0 };
        b.m.mat = MAT_PLAIN;
        b.cube(-286.0, 286.0, s * h.half - 2.5, s * h.half + 2.5, 26.0, 32.0, black);
        let y = s * RAIL_Y;
        // (the wheelhouse stands where the port rail would)
        let runs: [(f32, f32); 2] = if side == 0 { [(-262.0, HOUSE[0]), (HOUSE[1], 262.0)] } else { [(-262.0, 0.0), (0.0, 262.0)] };
        for &(x0, x1) in runs.iter() {
            for up in [15.0f32, RAIL_HIGH] {
                if far && up < 20.0 {
                    continue;
                }
                b.bar(p(x0, y, z + up), p(x1, y, z + up), 1.3, rail);
            }
            let n = ((x1 - x0) / if far { 130.0 } else { 52.0 }).ceil() as i32;
            for i in 0..(n + 1) {
                let x = x0 + (x1 - x0) * (i as f32) / (n as f32);
                b.bar(p(x, y, z), p(x, y, z + RAIL_HIGH), 1.5, shade(rail, if i % 3 == 1 { 0.6 } else { 0.92 }));
            }
        }
        if far {
            continue;
        }
        for x in [-190.0f32, -20.0, 150.0, 232.0] {
            b.quad(p(x, s * (h.half + 0.7), z - 1.0), p(x + 7.0, s * (h.half + 0.7), z - 1.0), p(x + 4.0, s * (h.half + 0.7), 8.0), p(x + 2.0, s * (h.half + 0.7), 12.0), p(0.0, s, 0.0), rgb(FERRY_RUST));
        }
        for q in [[-240.0f32, -216.0, 10.0, 19.0], [-70.0, -30.0, 9.0, 14.0], [60.0, 74.0, 16.0, 25.0], [180.0, 214.0, 9.0, 17.0]] {
            b.quad(p(q[0], s * (h.half + 0.6), q[2]), p(q[1], s * (h.half + 0.6), q[2]), p(q[1] - 5.0, s * (h.half + 0.6), q[3]), p(q[0] + 8.0, s * (h.half + 0.6), q[3]), p(0.0, s, 0.0), shade(rgb(FERRY_RUST), 0.8));
        }
        for x in [-232.0f32, -150.0, 118.0, 222.0] {
            ferry_ring(b, p(x, s * (h.half + 4.0), 18.0), [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 10.0, 3.5, black, black);
            b.bar(p(x, s * (h.half + 3.0), 28.0), p(x, s * (h.half + 1.0), z - 1.0), 0.6, black);
        }
        for x in [-276.0f32, 276.0] {
            b.cube(x - 5.0, x + 5.0, s * 92.0 - 4.0, s * 92.0 + 4.0, z, z + 8.0, black);
        }
    }
}

// A ring of eight round `c` in the plane of u and v, its colours in turn: a tyre or a lifebuoy.
fn ferry_ring(b: &mut Build, c: P, u: P, v: P, r: f32, thick: f32, a: Color, d: Color) {
    let at = |k: usize| {
        let t = TWO_PI * (k as f32) / 8.0;
        p(c[0] + (u[0] * cos(t) + v[0] * sin(t)) * r, c[1] + (u[1] * cos(t) + v[1] * sin(t)) * r, c[2] + (u[2] * cos(t) + v[2] * sin(t)) * r)
    };
    for k in 0..8 {
        b.bar(at(k), at(k + 1), thick, if (k / 2) % 2 == 0 { a } else { d });
    }
}

// The wheelhouse: a box of painted steel with windows all round, a doorway to the deck, a roof with the funnel, a mast and a raft.
fn ferry_house(b: &mut Build, far: bool) {
    let z = hull(FERRY).floor;
    let [x0, x1, y0, y1] = HOUSE;
    let white = rgb(FERRY_WHITE);
    let blue = rgb(FERRY_BLUE);
    b.m.mat = MAT_PLAIN;
    for (k, w) in wheelhouse_walls().iter().take(5).enumerate() {
        let c = shade(white, [0.95, 1.0, 0.9, 1.0, 1.0][k]);
        b.cube(w[0], w[1], w[2], w[3], z, z + 32.0, c);
        b.cube(w[0], w[1], w[2], w[3], z + 66.0, z + HOUSE_HIGH - 4.0, c);
    }
    // the posts between the windows, and the doorway's head
    for x in [x0 + 2.0, -HOUSE_DOOR - 2.0, HOUSE_DOOR + 2.0, x1 - 2.0] {
        b.cube(x - 2.0, x + 2.0, y1 - 4.0, y1, z + 32.0, z + 66.0, white);
    }
    for x in [x0 + 2.0, -18.0, 18.0, x1 - 2.0] {
        b.cube(x - 2.0, x + 2.0, y0, y0 + 4.0, z + 32.0, z + 66.0, white);
    }
    for x in [x0 + 2.0, x1 - 2.0] {
        b.cube(x - 2.0, x + 2.0, -74.0, -70.0, z + 32.0, z + 66.0, white);
    }
    b.cube(-HOUSE_DOOR, HOUSE_DOOR, y1 - 4.0, y1, z + 66.0, z + HOUSE_HIGH - 4.0, white);
    // the roof, with a lip
    b.cube(x0 - 6.0, x1 + 6.0, y0 - 2.0, y1 + 6.0, z + HOUSE_HIGH - 4.0, z + HOUSE_HIGH, blue);
    // the funnel aft on it, black at the top, a red band
    let top = z + HOUSE_HIGH;
    b.cube(x0 + 4.0, x0 + 28.0, -86.0, -62.0, top, top + 36.0, shade(white, 0.85));
    b.cube(x0 + 3.0, x0 + 29.0, -87.0, -61.0, top + 20.0, top + 28.0, rgb((150, 46, 38)));
    b.cube(x0 + 5.0, x0 + 27.0, -85.0, -63.0, top + 36.0, top + 44.0, rgb((30, 30, 32)));
    // the mast with its dead lamp
    b.bar(p(24.0, -72.0, top), p(24.0, -72.0, top + 70.0), 1.8, rgb((80, 78, 74)));
    b.bar(p(24.0, -88.0, top + 52.0), p(24.0, -56.0, top + 52.0), 1.2, rgb((80, 78, 74)));
    b.cube(21.0, 27.0, -75.0, -69.0, top + 70.0, top + 77.0, rgb((150, 140, 110)));
    if far {
        return;
    }
    // glass in the front, the back and outboard (the deck side is open, its panes long gone)
    b.m.mat = MAT_CARGLASS;
    let glass = rgb((138, 172, 186));
    for x in [x0 + 2.0, x1 - 2.0] {
        let d = if x < 0.0 { -1.0 } else { 1.0 };
        for (a, c) in [(y0 + 4.0, -74.0), (-70.0, y1 - 4.0)] {
            b.quad(p(x, a, z + 32.0), p(x, c, z + 32.0), p(x, c, z + 66.0), p(x, a, z + 66.0), p(d, 0.0, 0.0), glass);
            b.quad(p(x, a, z + 32.0), p(x, c, z + 32.0), p(x, c, z + 66.0), p(x, a, z + 66.0), p(-d, 0.0, 0.0), glass);
        }
    }
    // the console, the stool
    b.m.mat = MAT_PLAIN;
    b.cube(32.0, x1 - 4.0, -90.0, -58.0, z, z + 22.0, shade(blue, 0.8));
    b.cube(33.0, 42.0, -86.0, -62.0, z + 22.0, z + 25.0, rgb((34, 36, 40)));
    for y in [-82.0f32, -74.0, -66.0] {
        b.cube(36.0, 39.0, y - 2.0, y + 2.0, z + 25.0, z + 26.5, rgb((168, 156, 118)));
    }
    let [sx, sy, sz] = FERRY_SEAT;
    b.cube(sx - 3.0, sx + 3.0, sy - 3.0, sy + 3.0, z, z + sz - 3.0, rgb((86, 88, 92)));
    b.cube(sx - 8.0, sx + 7.0, sy - 9.0, sy + 9.0, z + sz - 3.0, z + sz, rgb((126, 92, 60)));
    // lifebuoys on its side to the deck, a life raft in its barrel and the horn on the roof
    let red = rgb((182, 64, 44));
    for x in [-38.0f32, 38.0] {
        ferry_ring(b, p(x, y1 + 2.5, z + 22.0), [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 9.0, 2.6, red, white);
    }
    b.cube(-16.0, 8.0, -58.0, -44.0, top, top + 12.0, shade(white, 1.05));
    b.cube(-13.0, -10.0, -59.0, -43.0, top, top + 13.0, rgb((60, 60, 64)));
    b.cube(2.0, 5.0, -59.0, -43.0, top, top + 13.0, rgb((60, 60, 64)));
    b.cube(40.0, 52.0, -54.0, -48.0, top + 4.0, top + 9.0, rgb((150, 140, 110)));
}

// Her name, on both sides of the hull and over the wheelhouse's door: П А Р О М - 2 (cyrillic.rs's letters).
fn ferry_name(b: &mut Build) {
    let h = hull(FERRY);
    let ids: [u8; 7] = [18, 3, 19, 17, 15, 2, 37];
    let white = rgb((226, 222, 208));
    let mut t = Batch::new();
    let out = (h.half + 1.0) * 0.01;
    // on a side: to the right of who looks at it
    cyrillic::add_text(&mut t, Vec3::new(-0.2, 0.165, -out), Vec3::new(-1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, -1.0), &ids, 1.6, 0.16, 0.014, white);
    cyrillic::add_text(&mut t, Vec3::new(-0.2, 0.165, out), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0), &ids, 1.6, 0.16, 0.014, white);
    let over = (h.floor + 73.0) * 0.01;
    cyrillic::add_text(&mut t, Vec3::new(0.0, over, (HOUSE[3] + 1.0) * 0.01), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0), &ids, 0.8, 0.09, 0.008, rgb((44, 60, 80)));
    b.m.mat = MAT_PLAIN;
    for i in 0..t.colors.len() {
        let a = b.vertex(t.positions[t.indices[i * 3] as usize]);
        let c = b.vertex(t.positions[t.indices[i * 3 + 1] as usize]);
        let d = b.vertex(t.positions[t.indices[i * 3 + 2] as usize]);
        b.m.add_tri(a, c, d, t.colors[i]);
    }
}

// Her wheel about its hub, facing aft.
fn ferry_wheel(b: &mut Build, far: bool) {
    b.m.mat = MAT_PLAIN;
    let col = Color::rgb(112, 74, 44);
    let n = if far { 6 } else { 12 };
    for i in 0..n {
        let a = TWO_PI * (i as f32) / (n as f32);
        let d = TWO_PI * ((i + 1) as f32) / (n as f32);
        b.bar(p(0.0, FERRY_WHEEL_R * cos(a), FERRY_WHEEL_R * sin(a)), p(0.0, FERRY_WHEEL_R * cos(d), FERRY_WHEEL_R * sin(d)), 0.9, col);
    }
    if far {
        return;
    }
    for i in 0..6 {
        let a = TWO_PI * (i as f32) / 6.0;
        b.bar(p(0.0, 0.0, 0.0), p(0.0, 10.5 * cos(a), 10.5 * sin(a)), 0.6, col);
    }
    b.bar(p(0.0, 0.0, 0.0), p(11.0, 0.0, 0.0), 1.0, Color::rgb(60, 62, 66));
}

fn ferry_mesh(far: bool) -> SkinMesh {
    let h = hull(FERRY);
    let mut b = Build { m: SkinMesh::new(), bone: 0 };
    ferry_hull(&mut b);
    ferry_deck(&mut b, far);
    ferry_sides(&mut b, far);
    ferry_house(&mut b, far);
    if !far {
        ferry_name(&mut b);
    }
    b.bone = 1;
    ferry_wheel(&mut b, far);
    let r = (h.bow + FLAP + 10.0) * 0.01;
    if r > b.m.radius {
        b.m.radius = r;
    }
    b.m
}
