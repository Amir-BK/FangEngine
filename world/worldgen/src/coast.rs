// worldgen::coast - coastDistance of macro-biome.js (HYD-2): the signed distance to the western shore, positive on land. The rest of
// our world has no sea; the river network reads this for its potential and its mouths, so it is ported for rivers.rs alone.
// The same operations in the same order as the JavaScript, so it agrees to the last bit. Not ported: the test world and island seeds.

use crate::hash::mix;
use crate::keymap::KeyMap;
use crate::noise::smooth;

pub const SHORE_X: f64 = -115000.0;
const BAY_L: f64 = 3000.0;
const BAY_D: f64 = 1400.0;
const BAY_ROUND: f64 = 1200.0;
const S1_A: f64 = 2400.0;
const S1_W: f64 = 9000.0;
pub const SHORE_REACH: f64 = 3900.0; // 500 + 300 + S1_A + BAY_D / 2
const NEAR: f64 = 5000.0;
const FAR: f64 = 8000.0;
const GRID: f64 = 50.0;
const SEG_BLOCK: f64 = 1000.0;
const TILE: f64 = 1000.0;
const NG: usize = 21; // TILE / GRID + 1
const CAP: f64 = 3000.0;
const CACHE_MAX: usize = 4000;

fn fdiv(a: u32) -> f64 {
    (a as f64) / 4294967296.0
}

fn int(v: f64) -> u32 {
    (v as i64) as u32
}

fn corner(key: u32, x: f64, y: f64) -> f64 {
    fdiv(mix(key, mix(int(x), int(y))))
}

fn vnoise_val(key: u32, x: f64, y: f64, wave: f64, wave_y: f64) -> f64 {
    let gx = x / wave;
    let gy = y / wave_y;
    let x0 = gx.floor();
    let y0 = gy.floor();
    let fx = smooth(gx - x0);
    let fy = smooth(gy - y0);
    let a = corner(key, x0, y0);
    let b = corner(key, x0 + 1.0, y0);
    let c = corner(key, x0, y0 + 1.0);
    let d = corner(key, x0 + 1.0, y0 + 1.0);
    a + (b - a) * fx + (c - a) * fy + (a - b - c + d) * fx * fy
}

// 1D value noise along y (the 2D noise at x = 0).
fn vnoise1_val(key: u32, y: f64, wave: f64) -> f64 {
    let gy = y / wave;
    let y0 = gy.floor();
    let a = corner(key, 0.0, y0);
    let c = corner(key, 0.0, y0 + 1.0);
    a + (c - a) * smooth(gy - y0)
}

fn bay_edge(key: u32, k: f64) -> f64 {
    k * BAY_L + (fdiv(mix(key, int(k))) - 0.5) * 0.5 * BAY_L
}

fn parabola_val(key: u32, k: f64, y: f64) -> f64 {
    let a = bay_edge(key, k);
    let len = bay_edge(key, k + 1.0) - a;
    let t = (y - a) / len;
    let depth = BAY_D * (0.35 + 0.65 * (mix(key ^ 0x5bd1e995, int(k)) as f64) / 4294967296.0);
    depth * 4.0 * t * (1.0 - t)
}

fn bay_val(key: u32, y: f64) -> f64 {
    let mut k = (y / BAY_L).floor();
    if y < bay_edge(key, k) {
        k -= 1.0;
    } else if y >= bay_edge(key, k + 1.0) {
        k += 1.0;
    }
    let a = bay_edge(key, k);
    let t = (y - a) / (bay_edge(key, k + 1.0) - a);
    let p = parabola_val(key, k, y);
    let q = parabola_val(key, if t < 0.5 { k - 1.0 } else { k + 1.0 }, y);
    let mut h = BAY_ROUND - (p - q).abs();
    if h < 0.0 {
        h = 0.0;
    }
    h = h / BAY_ROUND;
    p + h * h * BAY_ROUND / 4.0 - BAY_D / 2.0
}

fn field_value(sh: u32, x: f64, y: f64) -> f64 {
    let mut qx = x;
    let mut qy = y;
    for w in 0..2 {
        // COAST_WARPS: ax, wx, ay, wyx, wyy, salt
        let (ax, wx, ay, wyx, wyy, salt) = if w == 0 {
            (500.0, 6000.0, 1400.0, 3500.0, 12000.0, 11u32)
        } else {
            (300.0, 3000.0, 400.0, 1500.0, 5000.0, 21u32)
        };
        let px = ax * (2.0 * vnoise_val(mix(sh, salt), qx, qy, wx, wx) - 1.0);
        let py = ay * (2.0 * vnoise_val(mix(sh, salt + 1), qx, qy, wyx, wyy) - 1.0);
        qx += px;
        qy += py;
    }
    qx - SHORE_X - S1_A * (2.0 * vnoise1_val(mix(sh, 7), qy, S1_W) - 1.0) - bay_val(mix(sh, 8), qy)
}

// The shore segments of the rows [by * SEG_BLOCK, (by + 1) * SEG_BLOCK).
struct Segs {
    s: Vec<f64>, // x1, y1, x2, y2, ...
    x0: f64,
    x1: f64,
}

fn cut(out: &mut Vec<f64>, xa: f64, ya: f64, fa: f64, xb: f64, yb: f64, fb: f64) {
    let t = fa / (fa - fb);
    out.push(xa + (xb - xa) * t);
    out.push(ya + (yb - ya) * t);
}

fn shore_segments(sh: u32, by: i32) -> Segs {
    let x0 = SHORE_X - SHORE_REACH - GRID;
    let nc = ((2.0 * SHORE_REACH + 2.0 * GRID) / GRID).ceil() as usize;
    let nr = (SEG_BLOCK / GRID) as usize;
    let y0 = (by as f64) * SEG_BLOCK;
    let mut f = vec![0.0f64; (nc + 1) * (nr + 1)];
    for j in 0..(nr + 1) {
        for i in 0..(nc + 1) {
            f[j * (nc + 1) + i] = field_value(sh, x0 + (i as f64) * GRID, y0 + (j as f64) * GRID);
        }
    }
    let mut out: Vec<f64> = Vec::new();
    let mut pts: Vec<f64> = Vec::new();
    for j in 0..nr {
        for i in 0..nc {
            let x = x0 + (i as f64) * GRID;
            let y = y0 + (j as f64) * GRID;
            let k = j * (nc + 1) + i;
            let a = f[k];
            let b = f[k + 1];
            let c = f[k + nc + 1];
            let d = f[k + nc + 2]; // corners (x, y), (x+G, y), (x, y+G), (x+G, y+G)
            pts.clear();
            if (a > 0.0) != (b > 0.0) {
                cut(&mut pts, x, y, a, x + GRID, y, b);
            }
            if (b > 0.0) != (d > 0.0) {
                cut(&mut pts, x + GRID, y, b, x + GRID, y + GRID, d);
            }
            if (d > 0.0) != (c > 0.0) {
                cut(&mut pts, x + GRID, y + GRID, d, x, y + GRID, c);
            }
            if (c > 0.0) != (a > 0.0) {
                cut(&mut pts, x, y + GRID, c, x, y, a);
            }
            if pts.len() == 4 {
                for q in 0..4 {
                    out.push(pts[q]);
                }
            } else if pts.len() == 8 {
                // a saddle: pair the cuts by the sign of the centre
                let centre = (a + b + c + d) / 4.0 > 0.0;
                let order: [usize; 8] = if centre == (a > 0.0) { [0, 1, 2, 3, 4, 5, 6, 7] } else { [0, 1, 6, 7, 2, 3, 4, 5] };
                for q in 0..8 {
                    out.push(pts[order[q]]);
                }
            }
        }
    }
    let mut lo = f64::INFINITY;
    let mut hi = -f64::INFINITY;
    let mut q = 0;
    while q < out.len() {
        if out[q] < lo {
            lo = out[q];
        }
        if out[q] > hi {
            hi = out[q];
        }
        q += 2;
    }
    Segs { s: out, x0: lo, x1: hi }
}

// The two caches of the shore. What they hold is a function of the seed alone, so emptying them changes nothing but the time.
pub struct Coast {
    sh: u32,
    seg_at: KeyMap,
    segs: Vec<Segs>,
    tile_at: KeyMap,
    tiles: Vec<Vec<f32>>,
}

fn key2(a: i32, b: i32) -> u64 {
    ((a as u32 as u64) << 32) | (b as u32 as u64)
}

impl Coast {
    pub fn new(sh: u32) -> Coast {
        Coast { sh: sh, seg_at: KeyMap::new(), segs: Vec::new(), tile_at: KeyMap::new(), tiles: Vec::new() }
    }

    fn block(&mut self, by: i32) -> usize {
        let key = key2(0, by);
        if let Some(i) = self.seg_at.get(key) {
            return i as usize;
        }
        if self.segs.len() >= CACHE_MAX {
            self.segs.clear();
            self.seg_at = KeyMap::new();
        }
        let s = shore_segments(self.sh, by);
        self.seg_at.set(key, self.segs.len() as u32);
        self.segs.push(s);
        self.segs.len() - 1
    }

    fn seg_distance(&mut self, x: f64, y: f64) -> f64 {
        let mut best2 = CAP * CAP;
        let from = ((y - CAP) / SEG_BLOCK).floor() as i32;
        let to = ((y + CAP) / SEG_BLOCK).floor() as i32;
        for by in from..(to + 1) {
            let i = self.block(by);
            let blk = &self.segs[i];
            let n = blk.s.len();
            if n == 0 {
                continue;
            }
            let top = (by as f64) * SEG_BLOCK;
            let bottom = ((by + 1) as f64) * SEG_BLOCK;
            let ey = if y < top { top - y } else if y > bottom { y - bottom } else { 0.0 };
            let ex = if x < blk.x0 { blk.x0 - x } else if x > blk.x1 { x - blk.x1 } else { 0.0 };
            if ex * ex + ey * ey >= best2 {
                continue;
            }
            let mut q = 0;
            while q < n {
                let ax = blk.s[q];
                let ay = blk.s[q + 1];
                let dx = blk.s[q + 2] - ax;
                let dy = blk.s[q + 3] - ay;
                let l2 = dx * dx + dy * dy;
                let mut t = if l2 > 0.0 { ((x - ax) * dx + (y - ay) * dy) / l2 } else { 0.0 };
                t = if t < 0.0 { 0.0 } else if t > 1.0 { 1.0 } else { t };
                let ux = ax + t * dx - x;
                let uy = ay + t * dy - y;
                let dd = ux * ux + uy * uy;
                if dd < best2 {
                    best2 = dd;
                }
                q += 4;
            }
        }
        best2.sqrt()
    }

    // The signed distance grid of tile (tx, ty), capped at CAP (a Float32Array in the original).
    fn tile(&mut self, tx: i32, ty: i32) -> usize {
        let key = key2(tx, ty);
        if let Some(i) = self.tile_at.get(key) {
            return i as usize;
        }
        if self.tiles.len() >= CACHE_MAX {
            self.tiles.clear();
            self.tile_at = KeyMap::new();
        }
        let mut g = vec![0.0f32; NG * NG];
        for j in 0..NG {
            for i in 0..NG {
                let x = (tx as f64) * TILE + (i as f64) * GRID;
                let y = (ty as f64) * TILE + (j as f64) * GRID;
                let sign = if field_value(self.sh, x, y) > 0.0 { 1.0 } else { -1.0 };
                let v = if x > SHORE_X + SHORE_REACH + CAP || x < SHORE_X - SHORE_REACH - CAP { sign * CAP } else { sign * self.seg_distance(x, y) };
                g[j * NG + i] = v as f32;
            }
        }
        self.tile_at.set(key, self.tiles.len() as u32);
        self.tiles.push(g);
        self.tiles.len() - 1
    }

    fn grid_distance(&mut self, x: f64, y: f64) -> f64 {
        let tx = (x / TILE).floor();
        let ty = (y / TILE).floor();
        let t = self.tile(tx as i32, ty as i32);
        let g = &self.tiles[t];
        let gx = (x - tx * TILE) / GRID;
        let gy = (y - ty * TILE) / GRID;
        let mut i = gx.floor() as usize;
        let mut j = gy.floor() as usize;
        if i > NG - 2 {
            i = NG - 2;
        }
        if j > NG - 2 {
            j = NG - 2;
        }
        let u = gx - (i as f64);
        let v = gy - (j as f64);
        let k = j * NG + i;
        ((g[k] as f64) * (1.0 - u) + (g[k + 1] as f64) * u) * (1.0 - v) + ((g[k + NG] as f64) * (1.0 - u) + (g[k + NG + 1] as f64) * u) * v
    }

    // Signed distance to the shoreline: positive on land (east), negative in the water.
    pub fn distance(&mut self, x: f64, y: f64) -> f64 {
        let c = x - SHORE_X - S1_A * (2.0 * vnoise1_val(mix(self.sh, 7), y, S1_W) - 1.0);
        let ac = if c < 0.0 { -c } else { c };
        if ac >= FAR {
            return c;
        }
        let mut d = self.grid_distance(x, y);
        if ac > NEAR {
            let t = smooth((ac - NEAR) / (FAR - NEAR));
            d += (c - d) * t;
        }
        let low = x - SHORE_X - SHORE_REACH;
        if d < low {
            d = low;
        }
        let high = x - SHORE_X + SHORE_REACH;
        if d > high {
            d = high;
        }
        d
    }
}
