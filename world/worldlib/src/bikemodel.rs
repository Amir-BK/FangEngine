// bikemodel - the bicycle of bikes.rs as a fang mesh: one frame, three kinds (a town bicycle with mudguards and a rack, one with a basket,
// a rusty old one) in six paints, wheels of 0.68 m, 1.76 m long. Everything is laid out in metres, x forward, y up from the ground, z to
// the right, and made in renderer units (100 game units of 3 m: a third). Bones move what moves: the wheels, the fork with the
// handlebar, the cranks and the pedals. The far mesh is the same bicycle in flat strips, under 150 triangles.

use fang::batch::MAT_PLAIN;
use crate::mats::MAT_ENAMEL;
use fang::color::Color;
use fang::math::{cos, sin, Mat4, Vec3, TWO_PI};
use fang::skin::SkinMesh;

pub const TOWN: u8 = 0;
pub const BASKET: u8 = 1;
pub const RUSTY: u8 = 2;
pub const KINDS: usize = 3;
pub const PAINTS: usize = 6;
pub const BONES: usize = 7;

const FRAME: usize = 0;
const REAR: usize = 1;
const FORK: usize = 2;
const FRONT: usize = 3;
const CRANKS: usize = 4;
const PEDAL_LEFT: usize = 5;
const PEDAL_RIGHT: usize = 6;

// where the parts are (metres), which the rider's pose goes by too
pub const WHEEL_R: f32 = 0.34;
pub const AXLE: f32 = 0.54; // the axles, fore and aft of the middle
pub const BB: (f32, f32) = (-0.1, 0.29); // the middle of the cranks' turn
pub const CRANK: f32 = 0.16;
pub const PEDAL_Z: f32 = 0.13;
pub const SADDLE: (f32, f32) = (-0.26, 0.93); // the middle of its top
pub const GRIP: (f32, f32, f32) = (0.29, 1.05, 0.25); // and to the side
const STEER: (f32, f32) = (0.38, 0.8); // on the steering axis
const HEAD_TOP: (f32, f32) = (0.36, 0.89);
const HEAD_FOOT: (f32, f32) = (0.40, 0.72);
const SEAT_TOP: (f32, f32) = (-0.235, 0.83);
const TUBE: f32 = 0.018;

const S: f32 = 1.0 / 3.0; // renderer units in a metre

fn at(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x * S, y * S, z * S)
}

// Where a bone's vertices are measured from, at rest (renderer units).
pub fn bone_rest(b: usize) -> Vec3 {
    match b {
        REAR => at(-AXLE, WHEEL_R, 0.0),
        FORK => at(STEER.0, STEER.1, 0.0),
        FRONT => at(AXLE, WHEEL_R, 0.0),
        CRANKS => at(BB.0, BB.1, 0.0),
        PEDAL_LEFT => at(BB.0 + CRANK, BB.1, -PEDAL_Z),
        PEDAL_RIGHT => at(BB.0 - CRANK, BB.1, PEDAL_Z),
        _ => Vec3::ZERO,
    }
}

// Where the pedals' middles are (metres: x, y) with the cranks turned by `crank`: the left one, and opposite it the right.
pub fn pedals(crank: f32) -> [(f32, f32); 2] {
    let (c, s) = (cos(crank), -sin(crank));
    [(BB.0 + CRANK * c, BB.1 + CRANK * s), (BB.0 - CRANK * c, BB.1 - CRANK * s)]
}

// The middle of a grip (metres: ahead, up, to the right) with the bars as `bones` has them: `side` -1 the left one, 1 the right.
pub fn grip(bones: &[Mat4], side: f32) -> (f32, f32, f32) {
    let p = bones[FORK].transform_point(at(GRIP.0, GRIP.1, GRIP.2 * side) - bone_rest(FORK));
    (p.x / S, p.y / S, p.z / S)
}

// The bones' matrices: the handlebar turned `steer` radians to the right, the wheels by `spin`, the cranks by `crank`.
pub fn bones(steer: f32, spin: f32, crank: f32) -> Vec<Mat4> {
    let wheel = Mat4::rotation_z(-spin);
    let fork = Mat4::translation(bone_rest(FORK)).mul(&Mat4::rotation_y(-steer));
    let p = pedals(crank);
    let mut out: Vec<Mat4> = Vec::new();
    out.push(Mat4::IDENTITY);
    out.push(Mat4::translation(bone_rest(REAR)).mul(&wheel));
    out.push(fork);
    out.push(fork.mul(&Mat4::translation(bone_rest(FRONT) - bone_rest(FORK))).mul(&wheel));
    out.push(Mat4::translation(bone_rest(CRANKS)).mul(&Mat4::rotation_z(-crank)));
    out.push(Mat4::translation(at(p[0].0, p[0].1, -PEDAL_Z)));
    out.push(Mat4::translation(at(p[1].0, p[1].1, PEDAL_Z)));
    out
}

struct Make {
    m: SkinMesh,
    far: bool,
}

impl Make {
    fn vertex(&mut self, bone: usize, p: Vec3) -> u32 {
        self.m.positions.push(p - bone_rest(bone));
        self.m.bones.push(bone as u32);
        (self.m.positions.len() - 1) as u32
    }

    // A triangle wound so that it faces away from the point `inside` (all in the frame's space).
    fn tri(&mut self, bone: usize, a: Vec3, b: Vec3, c: Vec3, inside: Vec3, col: Color) {
        let n = (b - a).cross(c - a);
        let mid = (a + b + c) * (1.0 / 3.0);
        let ia = self.vertex(bone, a);
        let ib = self.vertex(bone, b);
        let ic = self.vertex(bone, c);
        if n.dot(mid - inside) >= 0.0 {
            self.m.add_tri(ia, ib, ic, col);
        } else {
            self.m.add_tri(ia, ic, ib, col);
        }
    }

    fn quad(&mut self, bone: usize, a: Vec3, b: Vec3, c: Vec3, d: Vec3, inside: Vec3, col: Color) {
        self.tri(bone, a, b, c, inside, col);
        self.tri(bone, a, c, d, inside, col);
    }

    // A quad seen from both sides.
    fn flat(&mut self, bone: usize, a: Vec3, b: Vec3, c: Vec3, d: Vec3, col: Color) {
        let n = (b - a).cross(d - a).normalized() * 0.001;
        let mid = (a + b + c + d) * 0.25;
        self.quad(bone, a, b, c, d, mid - n, col);
        self.quad(bone, a, b, c, d, mid + n, col);
    }

    // A tube from a to b (metres), of radius r: near by four-sided, far off a flat strip.
    fn tube(&mut self, bone: usize, a: (f32, f32, f32), b: (f32, f32, f32), r: f32, col: Color) {
        let (p, q) = (at(a.0, a.1, a.2), at(b.0, b.1, b.2));
        let d = (q - p).normalized();
        let other = if d.z.abs() < 0.9 { Vec3::new(0.0, 0.0, 1.0) } else { Vec3::new(0.0, 1.0, 0.0) };
        let u = d.cross(other).normalized() * (r * S);
        let v = d.cross(u).normalized() * (r * S);
        if self.far {
            self.flat(bone, p - u, p + u, q + u, q - u, col);
            return;
        }
        let ring = [u, v, u * -1.0, v * -1.0];
        let mid = (p + q) * 0.5;
        for k in 0..4 {
            let (s0, s1) = (ring[k], ring[(k + 1) % 4]);
            self.quad(bone, p + s0, p + s1, q + s1, q + s0, mid, col);
        }
    }

    // A box from `l` to `h` (metres), all six faces.
    fn solid(&mut self, bone: usize, l: (f32, f32, f32), h: (f32, f32, f32), col: Color) {
        let c = |k: usize| at(if k & 1 != 0 { h.0 } else { l.0 }, if k & 2 != 0 { h.1 } else { l.1 }, if k & 4 != 0 { h.2 } else { l.2 });
        let inside = (c(0) + c(7)) * 0.5;
        for f in [[2, 3, 7, 6], [0, 1, 5, 4], [0, 1, 3, 2], [4, 5, 7, 6], [0, 4, 6, 2], [1, 5, 7, 3]] {
            self.quad(bone, c(f[0]), c(f[1]), c(f[2]), c(f[3]), inside, col);
        }
    }

    // A flat ring about the z axis through (cx, cy), at z, from radius r0 to r1, in n pieces.
    fn ring(&mut self, bone: usize, cx: f32, cy: f32, z: f32, r0: f32, r1: f32, n: usize, col: Color, out: f32) {
        for k in 0..n {
            let a0 = (k as f32) * (TWO_PI / (n as f32));
            let a1 = ((k + 1) as f32) * (TWO_PI / (n as f32));
            let p = |r: f32, a: f32| at(cx + r * cos(a), cy + r * sin(a), z);
            let (a, b, c, d) = (p(r0, a0), p(r1, a0), p(r1, a1), p(r0, a1));
            let inside = (a + c) * 0.5 - Vec3::new(0.0, 0.0, out * 0.001);
            self.quad(bone, a, b, c, d, inside, col);
        }
    }

    // The outside of a wheel or a strip of a mudguard: a band at radius r from angle a0 to a1, `half` to each side.
    fn band(&mut self, bone: usize, cx: f32, cy: f32, r: f32, half: f32, a0: f32, a1: f32, n: usize, col: Color, both: bool) {
        let step = (a1 - a0) / (n as f32);
        for k in 0..n {
            let b0 = a0 + (k as f32) * step;
            let b1 = b0 + step;
            let p = |a: f32, z: f32| at(cx + r * cos(a), cy + r * sin(a), z);
            let (a, b, c, d) = (p(b0, -half), p(b1, -half), p(b1, half), p(b0, half));
            if both {
                self.flat(bone, a, b, c, d, col);
            } else {
                self.quad(bone, a, b, c, d, at(cx, cy, 0.0), col);
            }
        }
    }

    fn wheel(&mut self, bone: usize, cx: f32, tyre: Color, rim: Color) {
        let cy = WHEEL_R;
        if self.far {
            // (tyre and rim as one band, in a colour between them: what the near wheel averages to)
            let worn = Color::rgb(46, 46, 50);
            for side in [-1.0, 1.0] {
                self.ring(bone, cx, cy, 0.018 * side, 0.283, WHEEL_R, 8, worn, side);
            }
            // three thin crossed strips for the spokes, so that a wheel far off is not a bare ring
            for k in 0..3 {
                let a = (k as f32) * (TWO_PI / 6.0);
                let (c, s) = (cos(a), sin(a));
                let w = 0.006;
                let p = |r: f32, side: f32| at(cx + r * c - side * w * s, cy + r * s + side * w * c, 0.0);
                self.flat(bone, p(-0.275, -1.0), p(-0.275, 1.0), p(0.275, 1.0), p(0.275, -1.0), rim);
            }
            return;
        }
        const N: usize = 24;
        for side in [-1.0, 1.0] {
            self.ring(bone, cx, cy, 0.022 * side, 0.306, 0.328, N, tyre, side);
            self.ring(bone, cx, cy, 0.017 * side, 0.328, WHEEL_R, N, tyre, side);
            self.ring(bone, cx, cy, 0.016 * side, 0.282, 0.306, N, rim, side);
        }
        self.band(bone, cx, cy, WHEEL_R, 0.017, 0.0, TWO_PI, N, tyre, false);
        // slender spokes from the hub's two sides in turn
        for k in 0..12 {
            let a = (k as f32) * (TWO_PI / 12.0);
            let z = if k % 2 == 0 { 0.025 } else { -0.025 };
            let (c, s) = (cos(a), sin(a));
            let w = 0.003;
            let p = |r: f32, side: f32, z: f32| at(cx + r * c - side * w * s, cy + r * s + side * w * c, z);
            self.flat(bone, p(0.02, -1.0, z), p(0.02, 1.0, z), p(0.285, 1.0, 0.0), p(0.285, -1.0, 0.0), rim);
        }
        self.tube(bone, (cx, cy, -0.05), (cx, cy, 0.05), 0.020, rim);
    }
}

fn paint_of(kind: u8, paint: u8) -> Color {
    let c = match paint {
        0 => (116, 44, 42),
        1 => (48, 70, 98),
        2 => (46, 78, 60),
        3 => (40, 42, 46),
        4 => (154, 132, 82),
        _ => (176, 170, 154),
    };
    if kind == RUSTY {
        // what is left of the paint, gone brown
        return Color::rgb(((c.0 as u32 + 2 * 104) / 3) as u8, ((c.1 as u32 + 2 * 66) / 3) as u8, ((c.2 as u32 + 2 * 44) / 3) as u8);
    }
    Color::rgb(c.0 as u8, c.1 as u8, c.2 as u8)
}

// The mesh of a kind in a paint, near or far.
pub fn bike_mesh(kind: u8, paint: u8, far: bool) -> SkinMesh {
    let mut k = Make { m: SkinMesh::new(), far: far };
    let col = paint_of(kind, paint);
    let rusty = kind == RUSTY;
    let tyre = Color::rgb(26, 26, 28);
    let black = Color::rgb(36, 34, 34);
    let chrome = if rusty { Color::rgb(138, 104, 78) } else { Color::rgb(176, 180, 186) };
    let leather = if rusty { Color::rgb(96, 66, 44) } else { Color::rgb(52, 40, 34) };

    k.m.mat = MAT_PLAIN;
    k.wheel(REAR, -AXLE, tyre, chrome);
    k.wheel(FRONT, AXLE, tyre, chrome);

    k.m.mat = if rusty { MAT_PLAIN } else { MAT_ENAMEL };
    let p = |q: (f32, f32), z: f32| (q.0, q.1, z);
    let rear = (-AXLE, WHEEL_R);
    // the frame's two triangles
    k.tube(FRAME, p(BB, 0.0), p(SEAT_TOP, 0.0), TUBE, col);
    k.tube(FRAME, p(SEAT_TOP, 0.0), p((HEAD_TOP.0 - 0.005, HEAD_TOP.1 - 0.03), 0.0), TUBE, col);
    k.tube(FRAME, p(BB, 0.0), p((HEAD_FOOT.0 - 0.01, HEAD_FOOT.1 + 0.03), 0.0), TUBE * 1.2, col);
    k.tube(FRAME, p(HEAD_TOP, 0.0), p(HEAD_FOOT, 0.0), TUBE * 1.3, col);
    if far {
        k.tube(FRAME, p(BB, 0.0), p(rear, 0.0), TUBE * 0.8, col);
        k.tube(FRAME, p(SEAT_TOP, 0.0), p(rear, 0.0), TUBE * 0.8, col);
    } else {
        for z in [-0.055, 0.055] {
            k.tube(FRAME, p(BB, z * 0.5), p(rear, z), TUBE * 0.65, col);
            k.tube(FRAME, p(SEAT_TOP, z * 0.3), p(rear, z), TUBE * 0.6, col);
        }
    }
    // the fork
    if far {
        k.tube(FORK, p(HEAD_FOOT, 0.0), (AXLE, WHEEL_R, 0.0), TUBE, col);
    } else {
        for z in [-0.045, 0.045] {
            k.tube(FORK, p(HEAD_FOOT, z), (AXLE, WHEEL_R, z), TUBE * 0.7, col);
        }
        k.tube(FORK, p(HEAD_FOOT, -0.05), p(HEAD_FOOT, 0.05), TUBE, col);
    }

    k.m.mat = MAT_PLAIN;
    // the stem, the bar and its grips
    let bar = (GRIP.0 + 0.04, GRIP.1);
    k.tube(FORK, p(HEAD_TOP, 0.0), p(bar, 0.0), 0.016, chrome);
    if far {
        k.flat(FORK, at(bar.0 - 0.025, bar.1, -0.28), at(bar.0 + 0.025, bar.1, -0.28), at(bar.0 + 0.025, bar.1, 0.28), at(bar.0 - 0.025, bar.1, 0.28), black);
    } else {
        k.tube(FORK, p(bar, -0.17), p(bar, 0.17), 0.013, chrome);
        for z in [-1.0, 1.0] {
            k.tube(FORK, p(bar, 0.17 * z), (GRIP.0, GRIP.1, GRIP.2 * z), 0.013, chrome);
            k.tube(FORK, (GRIP.0 + 0.015, GRIP.1, (GRIP.2 - 0.03) * z), (GRIP.0 - 0.02, GRIP.1, (GRIP.2 + 0.035) * z), 0.02, black);
            // brake lever
            k.tube(FORK, (GRIP.0 + 0.03, GRIP.1 - 0.01, (GRIP.2 - 0.06) * z), (GRIP.0 + 0.06, GRIP.1 - 0.02, (GRIP.2 - 0.01) * z), 0.005, chrome);
        }
        // vintage round front headlamp mounted at the fork crown
        k.m.mat = MAT_ENAMEL;
        k.tube(FORK, (HEAD_FOOT.0 + 0.04, HEAD_FOOT.1 + 0.05, 0.0), (HEAD_FOOT.0 + 0.11, HEAD_FOOT.1 + 0.06, 0.0), 0.034, chrome);
        k.m.mat = MAT_PLAIN;
        k.tube(FORK, (HEAD_FOOT.0 + 0.105, HEAD_FOOT.1 + 0.06, 0.0), (HEAD_FOOT.0 + 0.12, HEAD_FOOT.1 + 0.06, 0.0), 0.030, Color::rgb(220, 214, 186));
    }
    // the saddle and its post
    if !far {
        k.tube(FRAME, p(SEAT_TOP, 0.0), p((SADDLE.0, SADDLE.1 - 0.04), 0.0), 0.012, chrome);
    }
    if far {
        k.flat(FRAME, at(SADDLE.0 - 0.12, SADDLE.1 - 0.04, 0.0), at(SADDLE.0 + 0.11, SADDLE.1 - 0.03, 0.0), at(SADDLE.0 + 0.11, SADDLE.1, 0.0), at(SADDLE.0 - 0.12, SADDLE.1, 0.0), leather);
    } else {
        // sculpted tapered saddle with twin metal rails beneath
        k.tube(FRAME, (SADDLE.0 - 0.08, SADDLE.1 - 0.045, -0.024), (SADDLE.0 + 0.07, SADDLE.1 - 0.032, -0.014), 0.005, chrome);
        k.tube(FRAME, (SADDLE.0 - 0.08, SADDLE.1 - 0.045, 0.024), (SADDLE.0 + 0.07, SADDLE.1 - 0.032, 0.014), 0.005, chrome);
        let y_b = SADDLE.1;
        let p_bl = at(SADDLE.0 - 0.11, y_b, -0.072);
        let p_br = at(SADDLE.0 - 0.11, y_b, 0.072);
        let p_ml = at(SADDLE.0 + 0.01, y_b - 0.006, -0.046);
        let p_mr = at(SADDLE.0 + 0.01, y_b - 0.006, 0.046);
        let p_fl = at(SADDLE.0 + 0.13, y_b - 0.004, -0.018);
        let p_fr = at(SADDLE.0 + 0.13, y_b - 0.004, 0.018);
        let d = Vec3::new(0.0, -0.026 * S, 0.0);
        let inside = at(SADDLE.0, y_b - 0.02, 0.0);
        k.quad(FRAME, p_bl, p_br, p_mr, p_ml, inside, leather);
        k.quad(FRAME, p_ml, p_mr, p_fr, p_fl, inside, leather);
        k.quad(FRAME, p_bl + d, p_br + d, p_br, p_bl, inside, leather);
        k.quad(FRAME, p_bl + d, p_ml + d, p_ml, p_bl, inside, leather);
        k.quad(FRAME, p_br + d, p_mr + d, p_mr, p_br, inside, leather);
        k.quad(FRAME, p_ml + d, p_fl + d, p_fl, p_ml, inside, leather);
        k.quad(FRAME, p_mr + d, p_fr + d, p_fr, p_mr, inside, leather);
        k.quad(FRAME, p_fl + d, p_fr + d, p_fr, p_fl, inside, leather);
    }
    // the cranks, the chain wheel and the chain, the pedals
    if !far {
        for side in [-1.0, 1.0] {
            k.ring(CRANKS, BB.0, BB.1, 0.045 + 0.004 * side, 0.055, 0.095, 12, chrome, side);
        }
        for a in [0.0, 1.0, 2.0, 3.0] {
            let w = a * (TWO_PI / 4.0) + 0.6;
            k.tube(CRANKS, (BB.0, BB.1, 0.045), (BB.0 + 0.06 * cos(w), BB.1 + 0.06 * sin(w), 0.045), 0.007, chrome);
        }
        k.tube(CRANKS, (BB.0, BB.1, -0.08), (BB.0, BB.1, 0.08), 0.018, chrome);
        k.tube(CRANKS, (BB.0, BB.1, -0.08), (BB.0 + CRANK, BB.1, -0.08), 0.012, black);
        k.tube(CRANKS, (BB.0, BB.1, 0.08), (BB.0 - CRANK, BB.1, 0.08), 0.012, black);
        k.tube(FRAME, (BB.0, BB.1 + 0.092, 0.045), (-AXLE, WHEEL_R + 0.04, 0.045), 0.006, black);
        k.tube(FRAME, (BB.0, BB.1 - 0.092, 0.045), (-AXLE, WHEEL_R - 0.04, 0.045), 0.006, black);
        for side in [-1.0, 1.0] {
            k.ring(FRAME, -AXLE, WHEEL_R, 0.045 + 0.003 * side, 0.015, 0.042, 8, black, side);
        }
        let z = PEDAL_Z;
        k.solid(PEDAL_LEFT, (BB.0 + CRANK - 0.045, BB.1 - 0.015, -z - 0.045), (BB.0 + CRANK + 0.045, BB.1 + 0.015, -z + 0.045), black);
        k.solid(PEDAL_RIGHT, (BB.0 - CRANK - 0.045, BB.1 - 0.015, z - 0.045), (BB.0 - CRANK + 0.045, BB.1 + 0.015, z + 0.045), black);
    }
    if kind == TOWN {
        // mudguards over both wheels and a rack behind the saddle
        k.m.mat = MAT_ENAMEL;
        let n = if far { 2 } else { 6 };
        k.band(FRAME, -AXLE, WHEEL_R, WHEEL_R + 0.035, 0.035, 0.45, 2.9, n, col, true);
        k.band(FORK, AXLE, WHEEL_R, WHEEL_R + 0.035, 0.035, 0.6, 2.3, n, col, true);
        if !far {
            k.m.mat = MAT_PLAIN;
            let top = 0.76;
            for z in [-0.075, 0.075] {
                k.tube(FRAME, (-0.72, top, z), (-0.34, top, z), 0.009, black);
                k.tube(FRAME, (-0.66, top, z), (-AXLE, WHEEL_R, z), 0.008, black);
            }
            for x in [-0.72, -0.6, -0.48, -0.34] {
                k.tube(FRAME, (x, top, -0.075), (x, top, 0.075), 0.008, black);
            }
            k.tube(FRAME, (-0.34, top, 0.0), p(SEAT_TOP, 0.0), 0.008, black);
            // red rear reflector on rack & slender chain guard
            k.solid(FRAME, (-0.74, top - 0.02, -0.026), (-0.72, top + 0.02, 0.026), Color::rgb(168, 32, 30));
            k.m.mat = MAT_ENAMEL;
            k.flat(FRAME, at(BB.0, BB.1 + 0.10, 0.058), at(-AXLE, WHEEL_R + 0.05, 0.058), at(-AXLE, WHEEL_R - 0.01, 0.058), at(BB.0, BB.1 + 0.01, 0.058), col);
        }
    }
    if kind == BASKET {
        // open slatted wire/wicker basket on twin fork stays
        k.m.mat = MAT_PLAIN;
        let wicker = Color::rgb(128, 96, 56);
        let dark = Color::rgb(72, 54, 34);
        let (x0, x1, y0, y1) = (0.43, 0.66, 0.80, 1.02);
        let c = |x: f32, y: f32, z: f32| at(x, y, z);
        let (b0, b1, t0, t1) = (0.11, 0.11, 0.165, 0.165);
        if far {
            k.flat(FORK, c(x0, y0, 0.0), c(x1, y0, 0.0), c(x1 + 0.02, y1, 0.0), c(x0 - 0.02, y1, 0.0), wicker);
            k.flat(FORK, c(x1, y0, -b1), c(x1, y0, b1), c(x1 + 0.02, y1, t1), c(x1 + 0.02, y1, -t1), wicker);
        } else {
            // solid dark tray floor
            k.flat(FORK, c(x0, y0, -b0), c(x1, y0, -b1), c(x1, y0, b1), c(x0, y0, b0), dark);
            // 4 corner posts
            for z in [-1.0f32, 1.0] {
                k.tube(FORK, (x0, y0, b0 * z), (x0 - 0.02, y1, t0 * z), 0.009, dark);
                k.tube(FORK, (x1, y0, b1 * z), (x1 + 0.02, y1, t1 * z), 0.009, dark);
            }
            // open horizontal weave slats (3 bands with gaps so you can see through)
            for s in [0.28f32, 0.60, 0.96] {
                let yy = y0 + (y1 - y0) * s;
                let xa = x0 - 0.02 * s;
                let xb = x1 + 0.02 * s;
                let zz = b0 + (t0 - b0) * s;
                let r = if s > 0.9 { 0.011 } else { 0.007 };
                let col_r = if s > 0.9 { dark } else { wicker };
                k.tube(FORK, (xa, yy, -zz), (xa, yy, zz), r, col_r);
                k.tube(FORK, (xb, yy, -zz), (xb, yy, zz), r, col_r);
                k.tube(FORK, (xa, yy, -zz), (xb, yy, -zz), r, col_r);
                k.tube(FORK, (xa, yy, zz), (xb, yy, zz), r, col_r);
            }
            // twin angled support struts down to the front axle & top mount bracket
            k.tube(FORK, (x0, y0, 0.0), p(HEAD_TOP, 0.0), 0.008, black);
            for z in [-1.0f32, 1.0] {
                k.tube(FORK, (x0 + 0.08, y0, b0 * 0.6 * z), (AXLE, WHEEL_R, 0.05 * z), 0.006, black);
            }
            // slender chain guard on basket bikes too
            k.m.mat = MAT_ENAMEL;
            k.flat(FRAME, at(BB.0, BB.1 + 0.10, 0.058), at(-AXLE, WHEEL_R + 0.05, 0.058), at(-AXLE, WHEEL_R - 0.01, 0.058), at(BB.0, BB.1 + 0.01, 0.058), col);
        }
    }
    if rusty && !far {
        // a mudguard that is left, behind
        k.band(FRAME, -AXLE, WHEEL_R, WHEEL_R + 0.035, 0.03, 1.2, 2.5, 3, col, true);
    }
    k.m
}
