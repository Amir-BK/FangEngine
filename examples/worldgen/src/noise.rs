// worldgen::noise - the three value-noise flavours of the game, each ported expression for expression
// (their blends differ in the last bits, so they are kept separate).

use crate::hash::{hash2, mix};

pub fn smooth(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

pub fn clamp01(t: f64) -> f64 {
    if t < 0.0 {
        return 0.0;
    }
    if t > 1.0 {
        return 1.0;
    }
    t
}

fn corner(k: u32, i: i32, j: i32) -> f64 {
    (mix(k, mix(i as u32, j as u32)) as f64) / 4294967296.0
}

// vnoise(sh, salt, x, y, wave) of terrain-height.js: bilinear as a*(1-fx) + b*fx. In [0, 1).
pub fn vnoise_t(sh: u32, salt: u32, x: f64, y: f64, wave: f64) -> f64 {
    let gx = x / wave;
    let gy = y / wave;
    let fx0 = gx.floor();
    let fy0 = gy.floor();
    let x0 = fx0 as i32;
    let y0 = fy0 as i32;
    let fx = smooth(gx - fx0);
    let fy = smooth(gy - fy0);
    let k = mix(sh, salt);
    let a = corner(k, x0, y0) * (1.0 - fx) + corner(k, x0 + 1, y0) * fx;
    let b = corner(k, x0, y0 + 1) * (1.0 - fx) + corner(k, x0 + 1, y0 + 1) * fx;
    a * (1.0 - fy) + b * fy
}

// vnoise_t with its gradient: [value, d/dx, d/dy] (the smoothstep blend differentiated by hand; the value is vnoise_t's).
pub fn vnoise_t_d(sh: u32, salt: u32, x: f64, y: f64, wave: f64) -> [f64; 3] {
    let gx = x / wave;
    let gy = y / wave;
    let fx0 = gx.floor();
    let fy0 = gy.floor();
    let x0 = fx0 as i32;
    let y0 = fy0 as i32;
    let tx = gx - fx0;
    let ty = gy - fy0;
    let fx = smooth(tx);
    let fy = smooth(ty);
    let k = mix(sh, salt);
    let a = corner(k, x0, y0);
    let b = corner(k, x0 + 1, y0);
    let c = corner(k, x0, y0 + 1);
    let d = corner(k, x0 + 1, y0 + 1);
    let ab = a * (1.0 - fx) + b * fx;
    let cd = c * (1.0 - fx) + d * fx;
    let dfx = 6.0 * tx * (1.0 - tx) / wave;
    let dfy = 6.0 * ty * (1.0 - ty) / wave;
    [ab * (1.0 - fy) + cd * fy, ((b - a) * (1.0 - fy) + (d - c) * fy) * dfx, (cd - ab) * dfy]
}

// vnoise(sh, salt, x, y, wave) of macro-biome.js: a + (b - a) * fx.
pub fn vnoise_b(sh: u32, salt: u32, x: f64, y: f64, wave: f64) -> f64 {
    let gx = x / wave;
    let gy = y / wave;
    let fx0 = gx.floor();
    let fy0 = gy.floor();
    let x0 = fx0 as i32;
    let y0 = fy0 as i32;
    let fx = smooth(gx - fx0);
    let fy = smooth(gy - fy0);
    let k = mix(sh, salt);
    let a = corner(k, x0, y0);
    let b = corner(k, x0 + 1, y0);
    let c = corner(k, x0, y0 + 1);
    let d = corner(k, x0 + 1, y0 + 1);
    (a + (b - a) * fx) + ((c + (d - c) * fx) - (a + (b - a) * fx)) * fy
}

// latticeNoise(salt, x, y) of biomes.js (the salt is already combined with the seed hash).
pub fn lattice_noise(salt: u32, x: f64, y: f64) -> f64 {
    let fx0 = x.floor();
    let fy0 = y.floor();
    let xi = fx0 as i32;
    let yi = fy0 as i32;
    let xf = x - fx0;
    let yf = y - fy0;
    let u = xf * xf * (3.0 - 2.0 * xf);
    let v = yf * yf * (3.0 - 2.0 * yf);
    let west = mix(salt, xi as u32);
    let east = mix(salt, (xi + 1) as u32);
    let a = (mix(west, yi as u32) as f64) / 4294967296.0;
    let b = (mix(east, yi as u32) as f64) / 4294967296.0;
    let c = (mix(west, (yi + 1) as u32) as f64) / 4294967296.0;
    let d = (mix(east, (yi + 1) as u32) as f64) / 4294967296.0;
    (a + (b - a) * u) + ((c + (d - c) * u) - (a + (b - a) * u)) * v
}

// vnoise(x, y, salt) of ground-colour.js, built on hash2. In [0, 1).
pub fn vnoise2(x: f64, y: f64, salt: i32) -> f64 {
    let fx0 = x.floor();
    let fy0 = y.floor();
    let xi = fx0 as i32;
    let yi = fy0 as i32;
    let xf = x - fx0;
    let yf = y - fy0;
    let u = xf * xf * (3.0 - 2.0 * xf);
    let v = yf * yf * (3.0 - 2.0 * yf);
    let a = hash2(xi, yi, salt);
    let b = hash2(xi + 1, yi, salt);
    let c = hash2(xi, yi + 1, salt);
    let d = hash2(xi + 1, yi + 1, salt);
    (a + (b - a) * u) + ((c + (d - c) * u) - (a + (b - a) * u)) * v
}

// e^x for the ditch of the height field (no libm in the dialect). Range reduction by ln 2, Taylor series; relative error ~1e-16.
pub fn exp(x: f64) -> f64 {
    if x < -700.0 {
        return 0.0;
    }
    if x > 700.0 {
        return 1.0e300;
    }
    let ln2 = 0.6931471805599453;
    let k = (x / ln2 + 0.5).floor();
    let r = x - k * ln2;
    // e^r, |r| <= ln2 / 2
    let mut term = 1.0;
    let mut sum = 1.0;
    for n in 1..18 {
        term = term * r / (n as f64);
        sum += term;
    }
    // times 2^k
    let mut p = sum;
    let mut kk = k as i32;
    while kk > 0 {
        p = p * 2.0;
        kk -= 1;
    }
    while kk < 0 {
        p = p * 0.5;
        kk += 1;
    }
    p
}

// The one-sided "positive smooth minimum" of terrain-height.js (raw capped by cap, slope-safe).
// JS: raw > 0 ? raw / (1 + (raw / max(cap, 1e-6)) ** 4) ** .25 : 0
pub fn soft_min(raw: f64, cap: f64) -> f64 {
    if raw > 0.0 {
        let q = raw / cap.max(1.0e-6);
        let q2 = q * q;
        let q4 = q2 * q2;
        return raw / (1.0 + q4).sqrt().sqrt();
    }
    0.0
}
