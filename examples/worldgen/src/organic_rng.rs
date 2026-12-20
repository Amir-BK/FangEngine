// Portions derived from FreeBSD's msun / fdlibm. Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
// Developed at SunPro, a Sun Microsystems, Inc. business. Permission to use, copy, modify, and distribute this
// software is freely granted, provided that this notice is preserved.
// worldgen::organic_rng - what organic_streets.rs needs from the JavaScript runtime, bit for bit:
//  * makeRng(seed, ...parts) of zone-loot.js (FNV-1a over the parts joined by '|', then a mulberry32 stream),
//  * Math.round (halves go up, exact for every double),
//  * Math.hypot as V8 computes it (scaled by the larger argument, Kahan sum), which is not sqrt(x*x + y*y),
//  * Math.sin / Math.cos / Math.atan2 as V8 computes them: the fdlibm routines (k_sin, k_cos, rem_pio2, s_atan, e_atan2).
//    A C library's sin/cos/atan2 differ from these in the last bit for about 3% of arguments, which is enough to make
//    a street layout diverge, so they are ported here instead of called.
// std only; every operation is a plain f64 / u32 one.

// FNV-1a over the bytes of an ASCII string.
fn fnv_bytes(s: &[u8], mut h: u32) -> u32 {
    for i in 0..s.len() {
        h = (h ^ (s[i] as u32)).wrapping_mul(16777619);
    }
    h
}

// mulberry32, the generator behind makeRng.
#[derive(Clone, Copy)]
pub struct Mulberry {
    pub a: u32,
}

impl Mulberry {
    pub fn next(&mut self) -> f64 {
        self.a = self.a.wrapping_add(0x6D2B79F5);
        let a = self.a;
        let mut t = (a ^ (a >> 15)).wrapping_mul(1 | a);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        ((t ^ (t >> 14)) as f64) / 4294967296.0
    }
}

// makeRng(seed, ...parts): the hash is taken of seed|part|part... (ASCII only).
pub fn make_rng(seed: &str, parts: &[&str]) -> Mulberry {
    let mut h: u32 = 2166136261;
    h = fnv_bytes(seed.as_bytes(), h);
    for i in 0..parts.len() {
        h = fnv_bytes(&[124u8], h);
        h = fnv_bytes(parts[i].as_bytes(), h);
    }
    Mulberry { a: h }
}

// Math.round: halves go up. x - floor(x) is exact, so unlike floor(x + 0.5) this is right for 0.49999999999999994 too.
// A result of zero keeps the sign of x, as in JS (-0.3 rounds to -0).
pub fn js_round(x: f64) -> f64 {
    let f = x.floor();
    let r = if x - f >= 0.5 { f + 1.0 } else { f };
    if r == 0.0 && x.is_sign_negative() {
        return -0.0;
    }
    r
}

// Math.hypot(x, y) of V8: the larger argument scales both, their squares are summed with Kahan compensation.
pub fn js_hypot(x: f64, y: f64) -> f64 {
    let ax = x.abs();
    let ay = y.abs();
    let mut max = 0.0;
    if ax > max {
        max = ax;
    }
    if ay > max {
        max = ay;
    }
    if max == 0.0 {
        return 0.0;
    }
    let n1 = ax / max;
    let summand1 = n1 * n1;
    let sum1 = 0.0 + summand1;
    let comp1 = (sum1 - 0.0) - summand1;
    let n2 = ay / max;
    let summand2 = n2 * n2 - comp1;
    let sum2 = sum1 + summand2;
    sum2.sqrt() * max
}

fn hi_word(x: f64) -> i32 {
    (x.to_bits() >> 32) as u32 as i32
}

fn lo_word(x: f64) -> u32 {
    x.to_bits() as u32
}

fn from_words(hi: u32, lo: u32) -> f64 {
    f64::from_bits(((hi as u64) << 32) | (lo as u64))
}

// fdlibm __kernel_sin: sin(x + y) for |x| <= pi/4, y the tail of x (iy = 0 when y is zero).
fn kernel_sin(x: f64, y: f64, iy: i32) -> f64 {
    let s1 = -1.66666666666666324348e-01;
    let s2 = 8.33333333332248946124e-03;
    let s3 = -1.98412698298579493134e-04;
    let s4 = 2.75573137070700676789e-06;
    let s5 = -2.50507602534068634195e-08;
    let s6 = 1.58969099521155010221e-10;
    let ix = hi_word(x) & 0x7fffffff;
    if ix < 0x3e400000 && (x as i32) == 0 {
        return x;
    }
    let z = x * x;
    let v = z * x;
    let r = s2 + z * (s3 + z * (s4 + z * (s5 + z * s6)));
    if iy == 0 {
        x + v * (s1 + z * r)
    } else {
        x - ((z * (0.5 * y - v * r) - y) - v * s1)
    }
}

// fdlibm __kernel_cos: cos(x + y) for |x| <= pi/4.
fn kernel_cos(x: f64, y: f64) -> f64 {
    let c1 = 4.16666666666666019037e-02;
    let c2 = -1.38888888888741095749e-03;
    let c3 = 2.48015872894767294178e-05;
    let c4 = -2.75573143513906633035e-07;
    let c5 = 2.08757232129817482790e-09;
    let c6 = -1.13596475577881948265e-11;
    let ix = hi_word(x) & 0x7fffffff;
    if ix < 0x3e400000 && (x as i32) == 0 {
        return 1.0;
    }
    let z = x * x;
    let r = z * (c1 + z * (c2 + z * (c3 + z * (c4 + z * (c5 + z * c6)))));
    if ix < 0x3FD33333 {
        1.0 - (0.5 * z - (z * r - x * y))
    } else {
        let qx = if ix > 0x3fe90000 { 0.28125 } else { from_words((ix - 0x00200000) as u32, 0) };
        let hz = 0.5 * z - qx;
        let a = 1.0 - qx;
        a - (hz - (z * r - x * y))
    }
}

// High words of n * pi/2 for n = 1..=32 (fdlibm npio2_hw).
fn npio2_hw(n: i32) -> i32 {
    let t: [i32; 32] = [
        0x3FF921FB, 0x400921FB, 0x4012D97C, 0x401921FB, 0x401F6A7A, 0x4022D97C, 0x4025FDBB, 0x402921FB, 0x402C463A, 0x402F6A7A, 0x4031475C,
        0x4032D97C, 0x40346B9C, 0x4035FDBB, 0x40378FDB, 0x403921FB, 0x403AB41B, 0x403C463A, 0x403DD85A, 0x403F6A7A, 0x40407E4C, 0x404147AC,
        0x4042106C, 0x4042D97C, 0x4043A28C, 0x40446B9C, 0x404534AC, 0x4045FDBB, 0x4046C6CB, 0x40478FDB, 0x404858EB, 0x404921FB,
    ];
    t[(n - 1) as usize]
}

// fdlibm __ieee754_rem_pio2 for |x| up to 2^19 * pi/2 (about 823,000): returns n and the remainder as y0 + y1.
// Larger arguments, which a street layout never produces, fall back to the same reduction without its extra rounds.
fn rem_pio2(x: f64) -> (i32, f64, f64) {
    let invpio2 = 6.36619772367581382433e-01;
    let pio2_1 = 1.57079632673412561417e+00;
    let pio2_1t = 6.07710050650619224932e-11;
    let pio2_2 = 6.07710050630396597660e-11;
    let pio2_2t = 2.02226624879595063154e-21;
    let pio2_3 = 2.02226624871116645580e-21;
    let pio2_3t = 8.47842766036889956997e-32;
    let hx = hi_word(x);
    let ix = hx & 0x7fffffff;
    if ix <= 0x3fe921fb {
        return (0, x, 0.0);
    }
    if ix < 0x4002d97c {
        if hx > 0 {
            let mut z = x - pio2_1;
            if ix != 0x3ff921fb {
                let y0 = z - pio2_1t;
                let y1 = (z - y0) - pio2_1t;
                return (1, y0, y1);
            }
            z = z - pio2_2;
            let y0 = z - pio2_2t;
            let y1 = (z - y0) - pio2_2t;
            return (1, y0, y1);
        }
        let mut z = x + pio2_1;
        if ix != 0x3ff921fb {
            let y0 = z + pio2_1t;
            let y1 = (z - y0) + pio2_1t;
            return (-1, y0, y1);
        }
        z = z + pio2_2;
        let y0 = z + pio2_2t;
        let y1 = (z - y0) + pio2_2t;
        return (-1, y0, y1);
    }
    let t = x.abs();
    let n = (t * invpio2 + 0.5) as i32;
    let fnn = n as f64;
    let mut r = t - fnn * pio2_1;
    let mut w = fnn * pio2_1t;
    let mut y0;
    if n < 32 && ix != npio2_hw(n) {
        y0 = r - w;
    } else {
        let j = ix >> 20;
        y0 = r - w;
        let mut i = j - ((hi_word(y0) >> 20) & 0x7ff);
        if i > 16 {
            let t2 = r;
            w = fnn * pio2_2;
            r = t2 - w;
            w = fnn * pio2_2t - ((t2 - r) - w);
            y0 = r - w;
            i = j - ((hi_word(y0) >> 20) & 0x7ff);
            if i > 49 {
                let t3 = r;
                w = fnn * pio2_3;
                r = t3 - w;
                w = fnn * pio2_3t - ((t3 - r) - w);
                y0 = r - w;
            }
        }
    }
    let y1 = (r - y0) - w;
    if hx < 0 {
        (0 - n, 0.0 - y0, 0.0 - y1)
    } else {
        (n, y0, y1)
    }
}

// Math.sin of V8 (fdlibm s_sin.c).
pub fn js_sin(x: f64) -> f64 {
    let ix = hi_word(x) & 0x7fffffff;
    if ix <= 0x3fe921fb {
        return kernel_sin(x, 0.0, 0);
    }
    if ix >= 0x7ff00000 {
        return x - x;
    }
    let (n, y0, y1) = rem_pio2(x);
    let q = n & 3;
    if q == 0 {
        kernel_sin(y0, y1, 1)
    } else if q == 1 {
        kernel_cos(y0, y1)
    } else if q == 2 {
        0.0 - kernel_sin(y0, y1, 1)
    } else {
        0.0 - kernel_cos(y0, y1)
    }
}

// Math.cos of V8 (fdlibm s_cos.c).
pub fn js_cos(x: f64) -> f64 {
    let ix = hi_word(x) & 0x7fffffff;
    if ix <= 0x3fe921fb {
        return kernel_cos(x, 0.0);
    }
    if ix >= 0x7ff00000 {
        return x - x;
    }
    let (n, y0, y1) = rem_pio2(x);
    let q = n & 3;
    if q == 0 {
        kernel_cos(y0, y1)
    } else if q == 1 {
        0.0 - kernel_sin(y0, y1, 1)
    } else if q == 2 {
        0.0 - kernel_cos(y0, y1)
    } else {
        kernel_sin(y0, y1, 1)
    }
}

// fdlibm atan.
fn atan(x0: f64) -> f64 {
    let atanhi = [4.63647609000806093515e-01, 7.85398163397448278999e-01, 9.82793723247329054082e-01, 1.57079632679489655800e+00];
    let atanlo = [2.26987774529616870924e-17, 3.06161699786838301793e-17, 1.39033110312309984516e-17, 6.12323399573676603587e-17];
    let at = [
        3.33333333333329318027e-01,
        -1.99999999998764832476e-01,
        1.42857142725034663711e-01,
        -1.11111104054623557880e-01,
        9.09088713343650656196e-02,
        -7.69187620504482999495e-02,
        6.66107313738753120669e-02,
        -5.83357013379057348645e-02,
        4.97687799461593236017e-02,
        -3.65315727442169155270e-02,
        1.62858201153657823623e-02,
    ];
    let mut x = x0;
    let hx = hi_word(x);
    let ix = hx & 0x7fffffff;
    let id: i32;
    if ix >= 0x44100000 {
        if x.is_nan() {
            return x + x;
        }
        if hx > 0 {
            return atanhi[3] + atanlo[3];
        }
        return 0.0 - atanhi[3] - atanlo[3];
    }
    if ix < 0x3fdc0000 {
        if ix < 0x3e200000 {
            return x;
        }
        id = -1;
    } else {
        x = x.abs();
        if ix < 0x3ff30000 {
            if ix < 0x3fe60000 {
                id = 0;
                x = (2.0 * x - 1.0) / (2.0 + x);
            } else {
                id = 1;
                x = (x - 1.0) / (x + 1.0);
            }
        } else if ix < 0x40038000 {
            id = 2;
            x = (x - 1.5) / (1.0 + 1.5 * x);
        } else {
            id = 3;
            x = -1.0 / x;
        }
    }
    let z = x * x;
    let w = z * z;
    let s1 = z * (at[0] + w * (at[2] + w * (at[4] + w * (at[6] + w * (at[8] + w * at[10])))));
    let s2 = w * (at[1] + w * (at[3] + w * (at[5] + w * (at[7] + w * at[9]))));
    if id < 0 {
        return x - x * (s1 + s2);
    }
    let k = id as usize;
    let z2 = atanhi[k] - ((x * (s1 + s2) - atanlo[k]) - x);
    if hx < 0 {
        0.0 - z2
    } else {
        z2
    }
}

// Math.atan2 of V8 (fdlibm e_atan2.c).
pub fn js_atan2(y: f64, x: f64) -> f64 {
    let tiny = 1.0e-300;
    let pi_o_4 = 7.8539816339744827900E-01;
    let pi_o_2 = 1.5707963267948965580E+00;
    let pi = 3.1415926535897931160E+00;
    let pi_lo = 1.2246467991473531772E-16;
    let hx = hi_word(x);
    let lx = lo_word(x);
    let ix = hx & 0x7fffffff;
    let hy = hi_word(y);
    let ly = lo_word(y);
    let iy = hy & 0x7fffffff;
    if x.is_nan() || y.is_nan() {
        return x + y;
    }
    if hx == 0x3ff00000 && lx == 0 {
        return atan(y);
    }
    let mut m = ((hy >> 31) & 1) | ((hx >> 30) & 2);
    if (iy as u32 | ly) == 0 {
        if m == 0 || m == 1 {
            return y;
        }
        if m == 2 {
            return pi + tiny;
        }
        return 0.0 - pi - tiny;
    }
    if (ix as u32 | lx) == 0 {
        return if hy < 0 { 0.0 - pi_o_2 - tiny } else { pi_o_2 + tiny };
    }
    if ix == 0x7ff00000 {
        if iy == 0x7ff00000 {
            if m == 0 {
                return pi_o_4 + tiny;
            }
            if m == 1 {
                return 0.0 - pi_o_4 - tiny;
            }
            if m == 2 {
                return 3.0 * pi_o_4 + tiny;
            }
            return 0.0 - 3.0 * pi_o_4 - tiny;
        }
        if m == 0 {
            return 0.0;
        }
        if m == 1 {
            return -0.0;
        }
        if m == 2 {
            return pi + tiny;
        }
        return 0.0 - pi - tiny;
    }
    if iy == 0x7ff00000 {
        return if hy < 0 { 0.0 - pi_o_2 - tiny } else { pi_o_2 + tiny };
    }
    let k = (iy - ix) >> 20;
    let z: f64;
    if k > 60 {
        z = pi_o_2 + 0.5 * pi_lo;
        m = m & 1;
    } else if hx < 0 && k < -60 {
        z = 0.0;
    } else {
        z = atan((y / x).abs());
    }
    if m == 0 {
        z
    } else if m == 1 {
        0.0 - z
    } else if m == 2 {
        pi - (z - pi_lo)
    } else {
        (z - pi_lo) - pi
    }
}
