// worldgen::water - water-field.js: the shape of a lake as a smooth depth field (a smooth minimum of 2 to 4 discs seen through a
// domain warp) and the 80-unit cell grid the game keeps of it. `depth` is positive inside the lake (about the distance to the
// shore) and negative outside. Not ported: the river inflow bays (rivers are off on the legacy field).
// JavaScript's Math.hypot is sqrt(dx * dx + dy * dy) here, and Math.sin / Math.cos are series: results agree to ~1e-15.

use crate::hash::js_round;
use crate::rng::MixRng;

pub const SHORE_INSET: f64 = 200.0;
pub const FIT: f64 = 0.92;
pub const SHALLOW_MIN: f64 = 80.0;
pub const SHALLOW_RANGE: f64 = 220.0;
const COVE_AMP0: f64 = 20.0;
const COVE_AMP1: f64 = 0.12;
const COVE_WAVE0: f64 = 280.0;
const COVE_WAVE1: f64 = 0.08;
pub const GRID: f64 = 80.0;
const PI: f64 = 3.141592653589793;
const TAU: f64 = 6.283185307179586;

// sin(x) for |x| up to a few hundred: reduce to [-pi, pi], then the Taylor series (error ~1e-16).
pub fn sin64(x: f64) -> f64 {
    let k = (x / TAU + 0.5).floor();
    let r = x - k * TAU;
    let r2 = r * r;
    let mut term = r;
    let mut sum = r;
    for i in 1..16 {
        let n = (2 * i) as f64;
        term = -term * r2 / (n * (n + 1.0));
        sum += term;
    }
    sum
}

pub fn cos64(x: f64) -> f64 {
    sin64(x + 1.5707963267948966)
}

fn hypot(a: f64, b: f64) -> f64 {
    (a * a + b * b).sqrt()
}

// hash(a, b, s) of water-field.js, in [0, 1).
fn hash(a: i32, b: i32, s: u32) -> f64 {
    let mut h = (a as u32).wrapping_mul(0x9e3779b1) ^ (b as u32).wrapping_mul(0x85ebca6b) ^ s.wrapping_mul(0xc2b2ae35);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a2d39);
    ((h ^ (h >> 15)) as f64) / 4294967296.0
}

// vnoise(x, y, wave, s) of water-field.js (a third flavour: a + (b - a) * u with corner hashes of its own).
fn vnoise(x: f64, y: f64, wave: f64, s: u32) -> f64 {
    let fx = x / wave;
    let fy = y / wave;
    let ixf = fx.floor();
    let iyf = fy.floor();
    let mut u = fx - ixf;
    let mut v = fy - iyf;
    u = u * u * (3.0 - 2.0 * u);
    v = v * v * (3.0 - 2.0 * v);
    let ix = ixf as i32;
    let iy = iyf as i32;
    let a = hash(ix, iy, s);
    let b = hash(ix + 1, iy, s);
    let c = hash(ix, iy + 1, s);
    let d = hash(ix + 1, iy + 1, s);
    (a + (b - a) * u) + ((c + (d - c) * u) - (a + (b - a) * u)) * v
}

#[derive(Clone, Copy)]
pub struct Field {
    pub x: f64,
    pub y: f64,
    pub nd: usize,
    pub dx: [f64; 4],
    pub dy: [f64; 4],
    pub dr: [f64; 4],
    pub k: f64,
    pub wa: f64,
    pub ww: f64,
    pub ma: f64,
    pub mw: f64,
    pub salt: u32,
    pub bayou: bool,
    pub ox: f64,
    pub oy: f64,
}

impl Field {
    pub fn empty() -> Field {
        Field { x: 0.0, y: 0.0, nd: 0, dx: [0.0; 4], dy: [0.0; 4], dr: [0.0; 4], k: 1.0, wa: 0.0, ww: 1.0, ma: 0.0, mw: 1.0, salt: 0, bayou: false, ox: 0.0, oy: 0.0 }
    }
}

// lakeDepth(f, x, y): positive inside the lake.
pub fn depth(f: &Field, x: f64, y: f64) -> f64 {
    let wx = x + f.wa * (vnoise(x + f.ox, y, f.ww, f.salt) * 2.0 - 1.0) + f.ma * (vnoise(x + f.oy, y - f.ox, f.mw, f.salt.wrapping_add(6)) * 2.0 - 1.0) + 30.0 * (vnoise(x, y + f.oy, 250.0, f.salt.wrapping_add(1)) * 2.0 - 1.0);
    let wy = y + f.wa * (vnoise(x, y + f.oy, f.ww, f.salt.wrapping_add(2)) * 2.0 - 1.0) + f.ma * (vnoise(x - f.oy, y + f.ox, f.mw, f.salt.wrapping_add(7)) * 2.0 - 1.0) + 30.0 * (vnoise(x + f.ox, y, 250.0, f.salt.wrapping_add(3)) * 2.0 - 1.0);
    let mut s = hypot(wx - f.dx[0], wy - f.dy[0]) - f.dr[0];
    for i in 1..f.nd {
        let t = hypot(wx - f.dx[i], wy - f.dy[i]) - f.dr[i];
        let h = (f.k - (s - t).abs()).max(0.0) / f.k;
        s = s.min(t) - h * h * f.k * 0.25;
    }
    -s
}

// lakeDeepness(f, x, y, depth): positive is deep water, otherwise shallow.
pub fn deepness(f: &Field, x: f64, y: f64, d: f64) -> f64 {
    if f.bayou {
        let channel = (0.07 - (vnoise(x + 3200.0, y + 1360.0, 400.0, f.salt.wrapping_add(5)) - 0.5).abs()) * 1500.0;
        let centre = 150.0 - hypot(x - f.x, y - f.y);
        return (channel.min(d - 30.0)).max(centre.min(d));
    }
    d - (SHALLOW_MIN + SHALLOW_RANGE * vnoise(x, y, 600.0, f.salt.wrapping_add(4)))
}

// lakeState: 0 dry, 1 shallow, 2 deep.
pub fn state(f: &Field, x: f64, y: f64) -> u8 {
    let d = depth(f, x, y);
    if d <= 0.0 {
        return 0;
    }
    if deepness(f, x, y, d) > 0.0 {
        2
    } else {
        1
    }
}

fn build(lx: f64, ly: f64, unit: &[[f64; 3]; 4], nd: usize, rm: f64, salt: u32, bayou: bool, ox: f64, oy: f64) -> Field {
    let mut f = Field::empty();
    f.x = lx;
    f.y = ly;
    f.nd = nd;
    for i in 0..nd {
        f.dx[i] = lx + unit[i][0] * rm;
        f.dy[i] = ly + unit[i][1] * rm;
        f.dr[i] = unit[i][2] * rm;
    }
    f.k = 0.25 * rm;
    f.wa = 0.12 * rm;
    f.ww = 0.8 * rm;
    f.ma = COVE_AMP0 + COVE_AMP1 * rm;
    f.mw = COVE_WAVE0 + COVE_WAVE1 * rm;
    f.salt = salt;
    f.bayou = bayou;
    f.ox = ox;
    f.oy = oy;
    f
}

// How far out from the lake's centre the water reaches, scanned along 96 rays.
fn reach(f: &Field, lx: f64, ly: f64, lr: f64) -> f64 {
    let mut far = 0.0f64;
    for a in 0..96 {
        let ang = ((a as f64) * PI) / 48.0;
        let c = cos64(ang);
        let s = sin64(ang);
        let mut d = lr + 300.0;
        while d > far {
            if depth(f, lx + c * d, ly + s * d) > 0.0 {
                far = d;
                break;
            }
            d -= 25.0;
        }
    }
    far
}

// makeLakeField(rng, salt, lake, bayou): the lake (x, y, r) is the bounding circle.
pub fn make_field(rng: &mut MixRng, salt: u32, lx: f64, ly: f64, lr: f64, bayou: bool) -> Field {
    let count = 2 + ((rng.next() * 3.0).floor() as usize);
    let ox = rng.next() * 1000.0;
    let oy = rng.next() * 1000.0;
    let mut unit = [[0.0f64; 3]; 4];
    unit[0] = [0.0, 0.0, 1.0];
    let mut angle = rng.next() * TAU;
    for i in 1..count {
        angle += 1.2 + rng.next() * 2.4;
        let off = 0.5 + 0.4 * rng.next();
        let lrad = 0.45 + 0.25 * rng.next();
        unit[i] = [cos64(angle) * off, sin64(angle) * off, lrad];
    }
    let limit = (lr - SHORE_INSET) * FIT;
    let mut rm = limit / 1.9;
    let mut f = build(lx, ly, &unit, count, rm, salt, bayou, ox, oy);
    for _i in 0..3 {
        let r = reach(&f, lx, ly, lr).max(1.0);
        rm = rm * (limit / r);
        f = build(lx, ly, &unit, count, rm, salt, bayou, ox, oy);
    }
    for _i in 0..30 {
        if reach(&f, lx, ly, lr) > limit {
            rm = rm * 0.97;
            f = build(lx, ly, &unit, count, rm, salt, bayou, ox, oy);
        } else {
            break;
        }
    }
    f
}

// The row-run rectangles [x0, y0, x1, y1] of every 80-unit cell that holds or touches water (`allRects` of shapeLake).
pub fn cover_rects(f: &Field, lx: f64, ly: f64, lr: f64) -> Vec<[f64; 4]> {
    let r = (lr / GRID).floor() as i32;
    let n = 2 * r + 3;
    let mid = r + 1;
    let gx = js_round(lx / GRID) * GRID - (mid as f64) * GRID;
    let gy = js_round(ly / GRID) * GRID - (mid as f64) * GRID;
    let nu = n as usize;
    let mut cells = vec![0u8; nu * nu];
    for j in 0..nu {
        for i in 0..nu {
            cells[j * nu + i] = state(f, gx + ((i as f64) + 0.5) * GRID, gy + ((j as f64) + 0.5) * GRID);
        }
    }
    let mut out: Vec<[f64; 4]> = Vec::new();
    for j in 0..nu {
        let mut i = 0usize;
        while i < nu {
            if !covered(&cells, nu, i, j) {
                i += 1;
                continue;
            }
            let mut k = i;
            while k + 1 < nu && covered(&cells, nu, k + 1, j) {
                k += 1;
            }
            out.push([gx + (i as f64) * GRID, gy + (j as f64) * GRID, gx + ((k + 1) as f64) * GRID, gy + ((j + 1) as f64) * GRID]);
            i = k + 1;
        }
    }
    out
}

// Does cell (i, j) or one of its 8 neighbours hold water?
fn covered(cells: &Vec<u8>, n: usize, i: usize, j: usize) -> bool {
    let j0 = if j > 0 { j - 1 } else { 0 };
    let j1 = if j + 1 < n { j + 1 } else { n - 1 };
    let i0 = if i > 0 { i - 1 } else { 0 };
    let i1 = if i + 1 < n { i + 1 } else { n - 1 };
    for b in j0..(j1 + 1) {
        for a in i0..(i1 + 1) {
            if cells[b * n + a] != 0 {
                return true;
            }
        }
    }
    false
}
