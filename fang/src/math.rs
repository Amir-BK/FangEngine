// fang::math - scalar trig, Vec3, Quat, Mat4.
//
// Mat4 convention (same as three.js / OpenGL):
//   * column-major: element (row r, column c) is m[c * 4 + r]
//   * column vectors: p' = M * p, so `a.mul(&b)` applies b first, then a
//   * right-handed world, camera looks down -Z, +Y up
//   * clip space z in [-w, w] (OpenGL), visible when -w <= x,y,z <= w
//   * translation lives in m[12], m[13], m[14]

use std::ops::{Add, Mul, Neg, Sub};

pub const PI: f32 = 3.14159265358979;
pub const TWO_PI: f32 = 6.28318530717959;
pub const HALF_PI: f32 = 1.57079632679490;

// sin via range reduction to [-pi/2, pi/2] and an odd polynomial (error ~1e-6).
pub fn sin(x: f32) -> f32 {
    let k = (x / TWO_PI + 0.5).floor();
    let mut r = x - k * TWO_PI;
    if r > HALF_PI {
        r = PI - r;
    } else if r < -HALF_PI {
        r = -PI - r;
    }
    let r2 = r * r;
    let p = 1.0
        + r2 * (-1.0 / 6.0
            + r2 * (1.0 / 120.0
                + r2 * (-1.0 / 5040.0 + r2 * (1.0 / 362880.0 + r2 * (-1.0 / 39916800.0)))));
    r * p
}

pub fn cos(x: f32) -> f32 {
    sin(x + HALF_PI)
}

pub fn tan(x: f32) -> f32 {
    let c = cos(x);
    if c.abs() < 1.0e-12 {
        if c < 0.0 {
            return -1.0e12;
        }
        return 1.0e12;
    }
    sin(x) / c
}

// atan for any x, error ~1e-5.
pub fn atan(x: f32) -> f32 {
    let neg = x < 0.0;
    let mut a = x.abs();
    let inv = a > 1.0;
    if inv {
        a = 1.0 / a;
    }
    // reduce further: atan(a) = pi/6 + atan((a*sqrt3-1)/(sqrt3+a)) for a > tan(pi/12)
    let mut offset = 0.0;
    if a > 0.2679492 {
        a = (a * 1.7320508 - 1.0) / (1.7320508 + a);
        offset = PI / 6.0;
    }
    let a2 = a * a;
    let mut r = a * (1.0 + a2 * (-1.0 / 3.0 + a2 * (1.0 / 5.0 + a2 * (-1.0 / 7.0 + a2 * (1.0 / 9.0)))));
    r = r + offset;
    if inv {
        r = HALF_PI - r;
    }
    if neg {
        return -r;
    }
    r
}

pub fn atan2(y: f32, x: f32) -> f32 {
    if x == 0.0 {
        if y > 0.0 {
            return HALF_PI;
        }
        if y < 0.0 {
            return -HALF_PI;
        }
        return 0.0;
    }
    let a = atan(y / x);
    if x > 0.0 {
        return a;
    }
    if y >= 0.0 {
        return a + PI;
    }
    a - PI
}

pub fn clamp(v: f32, lo: f32, hi: f32) -> f32 {
    v.max(lo).min(hi)
}

// 2 to the power x, relative error ~2e-7; x is held inside -126 to 127. Our own, like sin, so that every compiler gives the same bits.
pub fn exp2(x: f32) -> f32 {
    let x = clamp(x, -126.0, 127.0);
    let whole = x.floor();
    let y = (x - whole - 0.5) * 0.69314718;
    let p = 1.0 + y * (1.0 + y * (0.5 + y * (1.0 / 6.0 + y * (1.0 / 24.0 + y * (1.0 / 120.0 + y * (1.0 / 720.0))))));
    f32::from_bits(((whole as i32 + 127) as u32) << 23) * 1.41421356 * p
}

// The base-2 logarithm; -127 for 0, a negative number or a denormal one.
pub fn log2(x: f32) -> f32 {
    if !(x >= 1.17549435e-38) {
        return -127.0;
    }
    let bits = x.to_bits();
    let mut e = (((bits >> 23) & 255) as i32 - 127) as f32;
    let mut m = f32::from_bits((bits & 0x007f_ffff) | 0x3f80_0000);
    if m > 1.41421356 {
        m *= 0.5;
        e += 1.0;
    }
    let t = (m - 1.0) / (m + 1.0);
    let t2 = t * t;
    e + 2.88539008 * t * (1.0 + t2 * (1.0 / 3.0 + t2 * (1.0 / 5.0 + t2 * (1.0 / 7.0 + t2 * (1.0 / 9.0)))))
}

pub fn tanh(x: f32) -> f32 {
    if x > 9.0 {
        return 1.0;
    }
    if x < -9.0 {
        return -1.0;
    }
    let e = exp2(x * 2.88539008);
    (e - 1.0) / (e + 1.0)
}

// ---------------------------------------------------------------- Vec3

#[derive(Clone, Copy)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 0.0 };

    pub fn new(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3 { x: x, y: y, z: z }
    }
    pub fn dot(self, o: Vec3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: Vec3) -> Vec3 {
        Vec3 {
            x: self.y * o.z - self.z * o.y,
            y: self.z * o.x - self.x * o.z,
            z: self.x * o.y - self.y * o.x,
        }
    }
    pub fn length_sq(self) -> f32 {
        self.dot(self)
    }
    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }
    // Zero-safe: returns ZERO for (near) zero vectors.
    pub fn normalized(self) -> Vec3 {
        let l = self.length();
        if l < 1.0e-20 {
            return Vec3::ZERO;
        }
        self * (1.0 / l)
    }
    pub fn lerp(self, o: Vec3, t: f32) -> Vec3 {
        Vec3 {
            x: self.x + (o.x - self.x) * t,
            y: self.y + (o.y - self.y) * t,
            z: self.z + (o.z - self.z) * t,
        }
    }
}

impl Add for Vec3 {
    type Output = Vec3;
    fn add(self, o: Vec3) -> Vec3 {
        Vec3 { x: self.x + o.x, y: self.y + o.y, z: self.z + o.z }
    }
}
impl Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, o: Vec3) -> Vec3 {
        Vec3 { x: self.x - o.x, y: self.y - o.y, z: self.z - o.z }
    }
}
impl Mul<f32> for Vec3 {
    type Output = Vec3;
    fn mul(self, s: f32) -> Vec3 {
        Vec3 { x: self.x * s, y: self.y * s, z: self.z * s }
    }
}
impl Neg for Vec3 {
    type Output = Vec3;
    fn neg(self) -> Vec3 {
        Vec3 { x: -self.x, y: -self.y, z: -self.z }
    }
}

// ---------------------------------------------------------------- Quat

#[derive(Clone, Copy)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Quat {
    pub const IDENTITY: Quat = Quat { x: 0.0, y: 0.0, z: 0.0, w: 1.0 };

    pub fn new(x: f32, y: f32, z: f32, w: f32) -> Quat {
        Quat { x: x, y: y, z: z, w: w }
    }
    pub fn from_axis_angle(axis: Vec3, radians: f32) -> Quat {
        let a = axis.normalized();
        let h = radians * 0.5;
        let s = sin(h);
        Quat { x: a.x * s, y: a.y * s, z: a.z * s, w: cos(h) }
    }
    // Hamilton product: self.mul(o) applies o first, then self.
    pub fn mul(self, o: Quat) -> Quat {
        Quat {
            x: self.w * o.x + self.x * o.w + self.y * o.z - self.z * o.y,
            y: self.w * o.y - self.x * o.z + self.y * o.w + self.z * o.x,
            z: self.w * o.z + self.x * o.y - self.y * o.x + self.z * o.w,
            w: self.w * o.w - self.x * o.x - self.y * o.y - self.z * o.z,
        }
    }
    pub fn conjugate(self) -> Quat {
        Quat { x: -self.x, y: -self.y, z: -self.z, w: self.w }
    }
    pub fn normalized(self) -> Quat {
        let l = (self.x * self.x + self.y * self.y + self.z * self.z + self.w * self.w).sqrt();
        if l < 1.0e-20 {
            return Quat::IDENTITY;
        }
        let i = 1.0 / l;
        Quat { x: self.x * i, y: self.y * i, z: self.z * i, w: self.w * i }
    }
    pub fn rotate(self, v: Vec3) -> Vec3 {
        let q = Vec3::new(self.x, self.y, self.z);
        let t = q.cross(v) * 2.0;
        v + t * self.w + q.cross(t)
    }
    pub fn dot(self, o: Quat) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z + self.w * o.w
    }
    // Normalised linear interpolation along the shorter arc (t = 0 gives self, 1 gives o). Cheap, and indistinguishable
    // from slerp for the small steps between animation frames.
    pub fn nlerp(self, o: Quat, t: f32) -> Quat {
        let s = if self.dot(o) < 0.0 { -t } else { t };
        let k = 1.0 - t;
        Quat { x: self.x * k + o.x * s, y: self.y * k + o.y * s, z: self.z * k + o.z * s, w: self.w * k + o.w * s }.normalized()
    }
    // Spherical interpolation along the shorter arc; falls back to nlerp for nearly parallel quaternions.
    pub fn slerp(self, o: Quat, t: f32) -> Quat {
        let mut c = self.dot(o);
        let mut b = o;
        if c < 0.0 {
            c = -c;
            b = Quat { x: -o.x, y: -o.y, z: -o.z, w: -o.w };
        }
        if c > 0.9995 {
            return self.nlerp(b, t);
        }
        let s = (1.0 - c * c).sqrt();
        let omega = atan2(s, c);
        let wa = sin((1.0 - t) * omega) / s;
        let wb = sin(t * omega) / s;
        Quat { x: self.x * wa + b.x * wb, y: self.y * wa + b.y * wb, z: self.z * wa + b.z * wb, w: self.w * wa + b.w * wb }
    }
}

// ---------------------------------------------------------------- Mat4

#[derive(Clone, Copy)]
pub struct Mat4 {
    pub m: [f32; 16],
}

impl Mat4 {
    pub const IDENTITY: Mat4 = Mat4 {
        m: [
            1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ],
    };

    // self * o (o is applied first).
    pub fn mul(&self, o: &Mat4) -> Mat4 {
        let mut r = [0.0f32; 16];
        for c in 0..4 {
            for row in 0..4 {
                let mut s = 0.0;
                for k in 0..4 {
                    s += self.m[k * 4 + row] * o.m[c * 4 + k];
                }
                r[c * 4 + row] = s;
            }
        }
        Mat4 { m: r }
    }

    pub fn translation(t: Vec3) -> Mat4 {
        let mut r = Mat4::IDENTITY;
        r.m[12] = t.x;
        r.m[13] = t.y;
        r.m[14] = t.z;
        r
    }
    pub fn scaling(s: f32) -> Mat4 {
        let mut r = Mat4::IDENTITY;
        r.m[0] = s;
        r.m[5] = s;
        r.m[10] = s;
        r
    }
    pub fn rotation_x(a: f32) -> Mat4 {
        let c = cos(a);
        let s = sin(a);
        let mut r = Mat4::IDENTITY;
        r.m[5] = c;
        r.m[6] = s;
        r.m[9] = -s;
        r.m[10] = c;
        r
    }
    pub fn rotation_y(a: f32) -> Mat4 {
        let c = cos(a);
        let s = sin(a);
        let mut r = Mat4::IDENTITY;
        r.m[0] = c;
        r.m[2] = -s;
        r.m[8] = s;
        r.m[10] = c;
        r
    }
    pub fn rotation_z(a: f32) -> Mat4 {
        let c = cos(a);
        let s = sin(a);
        let mut r = Mat4::IDENTITY;
        r.m[0] = c;
        r.m[1] = s;
        r.m[4] = -s;
        r.m[5] = c;
        r
    }
    pub fn from_quat(q: Quat) -> Mat4 {
        let x2 = q.x + q.x;
        let y2 = q.y + q.y;
        let z2 = q.z + q.z;
        let xx = q.x * x2;
        let xy = q.x * y2;
        let xz = q.x * z2;
        let yy = q.y * y2;
        let yz = q.y * z2;
        let zz = q.z * z2;
        let wx = q.w * x2;
        let wy = q.w * y2;
        let wz = q.w * z2;
        let mut r = Mat4::IDENTITY;
        r.m[0] = 1.0 - (yy + zz);
        r.m[1] = xy + wz;
        r.m[2] = xz - wy;
        r.m[4] = xy - wz;
        r.m[5] = 1.0 - (xx + zz);
        r.m[6] = yz + wx;
        r.m[8] = xz + wy;
        r.m[9] = yz - wx;
        r.m[10] = 1.0 - (xx + yy);
        r
    }
    // translation * rotation * uniform scale
    pub fn trs(pos: Vec3, q: Quat, scale: f32) -> Mat4 {
        let mut r = Mat4::from_quat(q);
        for i in 0..3 {
            r.m[i] = r.m[i] * scale;
            r.m[4 + i] = r.m[4 + i] * scale;
            r.m[8 + i] = r.m[8 + i] * scale;
        }
        r.m[12] = pos.x;
        r.m[13] = pos.y;
        r.m[14] = pos.z;
        r
    }
    pub fn perspective(fov_y: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
        let f = 1.0 / tan(fov_y * 0.5);
        let mut r = Mat4 { m: [0.0; 16] };
        r.m[0] = f / aspect;
        r.m[5] = f;
        r.m[10] = (far + near) / (near - far);
        r.m[11] = -1.0;
        r.m[14] = 2.0 * far * near / (near - far);
        r
    }
    // View matrix looking from eye toward target.
    pub fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Mat4 {
        let mut z = (eye - target).normalized();
        if z.length_sq() < 0.5 {
            z = Vec3::new(0.0, 0.0, 1.0);
        }
        let mut x = up.cross(z).normalized();
        if x.length_sq() < 0.5 {
            x = Vec3::new(1.0, 0.0, 0.0);
        }
        let y = z.cross(x);
        let mut r = Mat4::IDENTITY;
        r.m[0] = x.x;
        r.m[4] = x.y;
        r.m[8] = x.z;
        r.m[12] = -x.dot(eye);
        r.m[1] = y.x;
        r.m[5] = y.y;
        r.m[9] = y.z;
        r.m[13] = -y.dot(eye);
        r.m[2] = z.x;
        r.m[6] = z.y;
        r.m[10] = z.z;
        r.m[14] = -z.dot(eye);
        r
    }
    // Inverse of a rigid transform (rotation + translation only, no scale): transposed rotation, rotated negated translation.
    pub fn inverse_rigid(&self) -> Mat4 {
        let m = &self.m;
        let mut r = Mat4::IDENTITY;
        r.m[0] = m[0];
        r.m[1] = m[4];
        r.m[2] = m[8];
        r.m[4] = m[1];
        r.m[5] = m[5];
        r.m[6] = m[9];
        r.m[8] = m[2];
        r.m[9] = m[6];
        r.m[10] = m[10];
        r.m[12] = -(m[0] * m[12] + m[1] * m[13] + m[2] * m[14]);
        r.m[13] = -(m[4] * m[12] + m[5] * m[13] + m[6] * m[14]);
        r.m[14] = -(m[8] * m[12] + m[9] * m[13] + m[10] * m[14]);
        r
    }
    // Affine point transform (w = 1, result w ignored).
    pub fn transform_point(&self, p: Vec3) -> Vec3 {
        let m = &self.m;
        Vec3 {
            x: m[0] * p.x + m[4] * p.y + m[8] * p.z + m[12],
            y: m[1] * p.x + m[5] * p.y + m[9] * p.z + m[13],
            z: m[2] * p.x + m[6] * p.y + m[10] * p.z + m[14],
        }
    }
    // Direction transform (w = 0, ignores translation).
    pub fn transform_dir(&self, d: Vec3) -> Vec3 {
        let m = &self.m;
        Vec3 {
            x: m[0] * d.x + m[4] * d.y + m[8] * d.z,
            y: m[1] * d.x + m[5] * d.y + m[9] * d.z,
            z: m[2] * d.x + m[6] * d.y + m[10] * d.z,
        }
    }
    // Full homogeneous transform of a point (w = 1): returns [x, y, z, w].
    pub fn transform_point4(&self, p: Vec3) -> [f32; 4] {
        let m = &self.m;
        [
            m[0] * p.x + m[4] * p.y + m[8] * p.z + m[12],
            m[1] * p.x + m[5] * p.y + m[9] * p.z + m[13],
            m[2] * p.x + m[6] * p.y + m[10] * p.z + m[14],
            m[3] * p.x + m[7] * p.y + m[11] * p.z + m[15],
        ]
    }
}
