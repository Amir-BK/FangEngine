// worldgen::terrain - terrain-height.js, the legacy value-noise height field: altitude + hills + features at 100-unit
// nodes (hill-free margins round roads, lot pads and lakes), interpolated bilinearly, with lot pads (flat building
// terraces and 80-unit banks) on top. Everything is a pure function of the seed and the point; `Ctx` caches what one
// 1000-unit chunk needs (neighbour zones, road lattice, lots, the 11 x 11 relief nodes) so that every point of the chunk,
// and of its borders, gets the same value from either of two neighbouring chunks.
// Not ported: the coast/sea, the pads of gas stations, bases, labs, camps and big buildings, swamp pools, and the averaging of
// overlapping lot pads.

use crate::hash::Seed;
use crate::noise::{exp, smooth, soft_min, vnoise_t};
use crate::roads::{build_lattice, floor_div, lot_at, Lattice, Lot, TownCache, OMT, WN};
use crate::water::{deepness, depth};
use crate::zones::{dune_at_chunk, lakes_depth, lakes_near, regional_at_chunk, LakeCache, Lakes, Lobes, CHUNK, CHUNK_F};

pub const NODE: f64 = 100.0;
pub const STOREY: f64 = 90.0;
pub const MAX_HEIGHT: f64 = 270.0; // 3 storeys
pub const ALTITUDE_MAX_HEIGHT: f64 = 360.0; // 4 storeys
pub const BANK: f64 = 80.0;
pub const TOUCH_BANK: f64 = 20.0;
pub const HILL_CAP: f64 = 0.10;
pub const ALTITUDE_REACH: f64 = 8000.0;
pub const FLAT_ROAD: f64 = 60.0;
pub const FLAT_WATER: f64 = 100.0;
pub const HILL_AMP: f64 = 240.0;
pub const RIDGE_AMP: f64 = 55.0;
pub const FEATURE_AMP: f64 = 8.0;
pub const SPAWN_FLAT: f64 = 2500.0;
pub const SPAWN_RAMP: f64 = 9000.0;
pub const DUNE_AMP: f64 = 5.0;
pub const DUNE_WAVELENGTH: f64 = 300.0;
pub const HILL_WAVELENGTH: f64 = 12000.0;
pub const REACH: f64 = 3000.0;
pub const GUARD: f64 = 141.4213562373095;
pub const HEIGHT_SCALE: f64 = 630.0; // MAX_HEIGHT + ALTITUDE_MAX_HEIGHT: heightScale() of the legacy field
pub const MAXPAD: usize = 192;

pub fn spawn_mask(x: f64, y: f64) -> f64 {
    let t = ((x * x + y * y).sqrt() - SPAWN_FLAT) / SPAWN_RAMP;
    let c = if t < 0.0 {
        0.0
    } else if t > 1.0 {
        1.0
    } else {
        t
    };
    smooth(c)
}

// Distance from (x, y) to the axis-aligned rectangle [x0, y0, x1, y1] (0 inside).
pub fn rect_distance(x: f64, y: f64, x0: f64, y0: f64, x1: f64, y1: f64) -> f64 {
    let dx = (x0 - x).max(x - x1).max(0.0);
    let dy = (y0 - y).max(y - y1).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

// legacyAltitude minus the lakes: the long-wave base surface times the spawn mask. `d` is the distance to the nearest water.
pub fn altitude_raw(sh: u32, x: f64, y: f64) -> f64 {
    ALTITUDE_MAX_HEIGHT * (0.62 * vnoise_t(sh, 201, x, y, 16000.0) + 0.38 * vnoise_t(sh, 202, x, y, 7000.0))
}

pub fn altitude_with(sh: u32, x: f64, y: f64, water_d: f64) -> f64 {
    let raw = altitude_raw(sh, x, y);
    if water_d <= 0.0 {
        return 0.0;
    }
    spawn_mask(x, y) * (if water_d >= ALTITUDE_REACH { raw } else { raw * smooth(water_d / ALTITUDE_REACH) })
}

// The hill layer of reliefNode before the cap: clamp(hills + features + dunes, 0, MAX_HEIGHT) * regional factor.
pub fn hills_raw(sh: u32, x: f64, y: f64, dune: f64, factor: f64) -> f64 {
    let ridge = 1.0 - (2.0 * vnoise_t(sh, 104, x, y, 3000.0) - 1.0).abs();
    let hills = HILL_AMP * vnoise_t(sh, 101, x, y, HILL_WAVELENGTH) + RIDGE_AMP * ridge;
    let features = FEATURE_AMP * (2.0 * vnoise_t(sh, 105, x, y, 800.0) - 1.0);
    let dunes = DUNE_AMP * dune * vnoise_t(sh, 103, x, y, DUNE_WAVELENGTH);
    (hills + features + dunes).min(MAX_HEIGHT).max(0.0) * factor
}

// Normalised distance outside a pad rect: 0 on the pad, 1 at the end of its bank.
pub fn pad_distance(r: &[f64; 9], x: f64, y: f64) -> f64 {
    let dx = if x < r[0] {
        (r[0] - x) / r[5]
    } else if x > r[2] {
        (x - r[2]) / r[7]
    } else {
        0.0
    };
    let dy = if y < r[1] {
        (r[1] - y) / r[6]
    } else if y > r[3] {
        (y - r[3]) / r[8]
    } else {
        0.0
    };
    (dx * dx + dy * dy).sqrt()
}

// Distance from a point to the segment (ax, ay)-(bx, by).
fn seg_dist(x: f64, y: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let vx = bx - ax;
    let vy = by - ay;
    let l2 = vx * vx + vy * vy;
    let mut t = 0.0;
    if l2 != 0.0 {
        t = (((x - ax) * vx + (y - ay) * vy) / l2).min(1.0).max(0.0);
    }
    let dx = x - (ax + t * vx);
    let dy = y - (ay + t * vy);
    (dx * dx + dy * dy).sqrt()
}

// What the generators keep between chunks: the town grids and the lake shapes.
pub struct Cache {
    pub towns: TownCache,
    pub lakes: LakeCache,
}

impl Cache {
    pub fn new() -> Cache {
        Cache { towns: TownCache::new(), lakes: LakeCache::new() }
    }
}

pub struct Ctx {
    pub seed: Seed,
    pub cx: i32,
    pub cy: i32,
    pub lakes: Lakes,
    pub water: Vec<[f64; 4]>, // cover rectangles of the lakes that matter (water_dist)
    pub regional: [f64; 9],
    pub dune: [f64; 9],
    pub lat: Lattice,
    pub lots: [Lot; 169],
    pub lot_h: [f64; 169], // pad height of each lot (the altitude at its centre)
    pub nlots: usize,
    pub pads: [[f64; 9]; 192],
    pub npads: usize,
    pub nodes: [f64; 121],
    pub road_nodes: [f64; 121], // distance to the nearest road centre line at each node (1e4 when far)
}

pub fn clampi(v: i32, lo: i32, hi: i32) -> i32 {
    if v < lo {
        return lo;
    }
    if v > hi {
        return hi;
    }
    v
}

fn sgn(v: i32) -> i32 {
    if v > 0 {
        return 1;
    }
    if v < 0 {
        return -1;
    }
    0
}

impl Ctx {
    pub fn new(seed: &Seed, cache: &mut Cache, cx: i32, cy: i32) -> Ctx {
        let mut water: Vec<[f64; 4]> = Vec::new();
        let lakes = lakes_near(seed, &mut cache.lakes, cx, cy, &mut water);
        let mut lobes = Lobes::new();
        let mut regional = [0.0f64; 9];
        let mut dune = [0.0f64; 9];
        for j in 0..3 {
            for i in 0..3 {
                regional[j * 3 + i] = regional_at_chunk(seed, &lakes, &mut lobes, cx - 1 + (i as i32), cy - 1 + (j as i32));
                dune[j * 3 + i] = dune_at_chunk(seed, &lakes, &mut lobes, cx - 1 + (i as i32), cy - 1 + (j as i32));
            }
        }
        let ix0 = floor_div(cx * CHUNK - 4000, OMT);
        let iy0 = floor_div(cy * CHUNK - 4000, OMT);
        let lat = build_lattice(seed, &mut cache.towns, ix0 - 1, iy0 - 1);
        let mut c = Ctx {
            seed: *seed,
            cx: cx,
            cy: cy,
            lakes: lakes,
            water: water,
            regional: regional,
            dune: dune,
            lat: lat,
            lots: [Lot { ok: false, x: 0, y: 0, front: 0, town: false }; 169],
            lot_h: [0.0f64; 169],
            nlots: 0,
            pads: [[0.0f64; 9]; 192],
            npads: 0,
            nodes: [0.0f64; 121],
            road_nodes: [0.0f64; 121],
        };
        // lots of the 13 x 13 interior cells
        for j in 0..(WN - 2) {
            for i in 0..(WN - 2) {
                let l = lot_at(seed, &c.lat, ix0 + i, iy0 + j);
                if l.ok && c.nlots < 169 {
                    c.lots[c.nlots] = l;
                    c.nlots += 1;
                }
            }
        }
        // pad rects (legacyLotPadRect)
        for k in 0..c.nlots {
            let lot = c.lots[k];
            let lx = (lot.x * OMT) as f64;
            let ly = (lot.y * OMT) as f64;
            let alt = c.altitude(lx, ly);
            c.lot_h[k] = alt;
            // sides: left (-1,0), top (0,-1), right (1,0), bottom (0,1): [extension, bank]
            let mut ext = [0.0f64; 4];
            let mut bank = [0.0f64; 4];
            for s in 0..4 {
                let dx = if s == 0 { -1 } else if s == 2 { 1 } else { 0 };
                let dy = if s == 1 { -1 } else if s == 3 { 1 } else { 0 };
                let mut touches = false;
                for m in 0..c.nlots {
                    let o = c.lots[m];
                    if o.x == lot.x && o.y == lot.y {
                        continue;
                    }
                    if sgn(o.x - lot.x) == dx && sgn(o.y - lot.y) == dy {
                        let ox = ((o.x - lot.x) * OMT) as f64;
                        let oy = ((o.y - lot.y) * OMT) as f64;
                        let ax = ox.abs() - 480.0 - 480.0;
                        let ay = oy.abs() - 480.0 - 480.0;
                        let hit = if dx != 0 { ax < 1.0 && ay < -1.0 } else { ay < 1.0 && ax < -1.0 };
                        if hit {
                            touches = true;
                        }
                    }
                }
                if touches {
                    ext[s] = -TOUCH_BANK;
                    bank[s] = TOUCH_BANK;
                } else {
                    // houses reach this far toward their road (FRONT N, E, S, W)
                    let fdx = if lot.front == 1 { 1 } else if lot.front == 3 { -1 } else { 0 };
                    let fdy = if lot.front == 0 { -1 } else if lot.front == 2 { 1 } else { 0 };
                    ext[s] = if fdx == dx && fdy == dy { (960.0 - 120.0 - 120.0 - 480.0f64).max(0.0) } else { 0.0 };
                    bank[s] = BANK;
                }
            }
            if c.npads < 192 {
                c.pads[c.npads] = [lx - 480.0 - ext[0], ly - 480.0 - ext[1], lx + 480.0 + ext[2], ly + 480.0 + ext[3], alt, bank[0], bank[1], bank[2], bank[3]];
                c.npads += 1;
            }
        }
        // relief nodes of the chunk and its far border
        for j in 0..11 {
            for i in 0..11 {
                let v = c.relief_node(cx * 10 + (i as i32), cy * 10 + (j as i32));
                c.nodes[j * 11 + i] = v;
                let rr = c.road_reach(((cx * 10 + (i as i32)) as f64) * NODE, ((cy * 10 + (j as i32)) as f64) * NODE);
                c.road_nodes[j * 11 + i] = if rr > 1.0e4 { 1.0e4 } else { rr };
            }
        }
        c
    }

    // Distance to the nearest lake cover rectangle (0 inside), 1e12 when none: rectDistance of terrain-height.js.
    pub fn water_dist(&self, x: f64, y: f64) -> f64 {
        let mut d = 1.0e12;
        for i in 0..self.water.len() {
            let r = self.water[i];
            let dx = (r[0] - x).max(x - r[2]).max(0.0);
            let dy = (r[1] - y).max(y - r[3]).max(0.0);
            let e = (dx * dx + dy * dy).sqrt();
            if e < d {
                d = e;
                if d == 0.0 {
                    return 0.0;
                }
            }
        }
        d
    }

    // Depth of the deepest lake at a point (positive in the water, about minus the distance to the shore outside), -1e9 none.
    pub fn depth(&self, x: f64, y: f64) -> f64 {
        lakes_depth(&self.lakes, x, y)
    }

    // How deep (positive) or shallow (negative) the water is at a point inside a lake, for the water colour.
    pub fn deepness(&self, x: f64, y: f64) -> f64 {
        let mut best = -1.0e9;
        let mut bd = -1.0e9;
        for i in 0..self.lakes.n {
            let d = depth(&self.lakes.f[i], x, y);
            if d > bd {
                bd = d;
                best = deepness(&self.lakes.f[i], x, y, d);
            }
        }
        best
    }

    // legacyAltitude(seed, x, y)
    pub fn altitude(&self, x: f64, y: f64) -> f64 {
        altitude_with(self.seed.sh, x, y, self.water_dist(x, y))
    }

    // Distance to the nearest road centre line within the window, 1e12 when none.
    pub fn road_reach(&self, x: f64, y: f64) -> f64 {
        let mut best = 1.0e12;
        for k in 0..self.lat.nseg {
            let s = self.lat.seg[k];
            let d = seg_dist(x, y, (s[0] * OMT) as f64, (s[1] * OMT) as f64, (s[2] * OMT) as f64, (s[3] * OMT) as f64);
            if d < best {
                best = d;
            }
        }
        best
    }

    fn regional_at(&self, x: f64, y: f64) -> f64 {
        self.bilinear(&self.regional, x, y)
    }

    fn bilinear(&self, v: &[f64; 9], x: f64, y: f64) -> f64 {
        let gx = x / CHUNK_F - 0.5;
        let gy = y / CHUNK_F - 0.5;
        let fi = gx.floor();
        let fj = gy.floor();
        let fx = gx - fi;
        let fy = gy - fj;
        let i = clampi(fi as i32 - (self.cx - 1), 0, 1) as usize;
        let j = clampi(fj as i32 - (self.cy - 1), 0, 1) as usize;
        (v[j * 3 + i] * (1.0 - fx) + v[j * 3 + i + 1] * fx) * (1.0 - fy) + (v[(j + 1) * 3 + i] * (1.0 - fx) + v[(j + 1) * 3 + i + 1] * fx) * fy
    }

    // reliefNode(seed, i, j): altitude + capped hills - ditch at the 100-unit node (i, j).
    pub fn relief_node(&self, i: i32, j: i32) -> f64 {
        let x = (i as f64) * NODE;
        let y = (j as f64) * NODE;
        let sh = self.seed.sh;
        let reach = self.road_reach(x, y);
        let road_d = if reach >= 1.0e11 { 1.0e12 } else { (reach - 120.0).max(0.0) - FLAT_ROAD };
        let mut d = REACH.min(road_d);
        for k in 0..self.npads {
            let r = self.pads[k];
            d = d.min(rect_distance(x, y, r[0], r[1], r[2], r[3]) - BANK);
        }
        let wd = self.water_dist(x, y);
        d = d.min(wd - FLAT_WATER);
        d = (d - GUARD).max(0.0);
        let alt = altitude_with(sh, x, y, wd);
        if d == 0.0 {
            return alt;
        }
        let factor = self.regional_at(x, y);
        let dune = self.bilinear(&self.dune, x, y);
        let raw = hills_raw(sh, x, y, dune, factor);
        let h = soft_min(raw, HILL_CAP * d) * spawn_mask(x, y);
        let q = (road_d - GUARD - 160.0) / 100.0;
        let ditch = 8.0 * exp(-(q * q)) * (d / 100.0).min(1.0) * factor;
        (alt + h - ditch).max(0.0)
    }

    pub fn node(&self, i: i32, j: i32) -> f64 {
        let a = clampi(i - self.cx * 10, 0, 10) as usize;
        let b = clampi(j - self.cy * 10, 0, 10) as usize;
        self.nodes[b * 11 + a]
    }

    // legacyFree: the nodes interpolated bilinearly.
    pub fn free(&self, x: f64, y: f64) -> f64 {
        let fi = (x / NODE).floor();
        let fj = (y / NODE).floor();
        let i = fi as i32;
        let j = fj as i32;
        let u = x / NODE - fi;
        let v = y / NODE - fj;
        (self.node(i, j) * (1.0 - u) + self.node(i + 1, j) * u) * (1.0 - v) + (self.node(i, j + 1) * (1.0 - u) + self.node(i + 1, j + 1) * u) * v
    }

    // legacyGround: the free field with the lot pads blended in (pads weigh 1 on the pad and 0 at the end of their bank).
    pub fn ground(&self, x: f64, y: f64) -> f64 {
        let free = self.free(x, y);
        let mut sum = 0.0;
        let mut weighted = 0.0;
        for k in 0..self.npads {
            let d = pad_distance(&self.pads[k], x, y);
            if d >= 1.0 {
                continue;
            }
            let w = 1.0 - smooth(d);
            sum += w;
            weighted += w * self.pads[k][4];
        }
        if sum == 0.0 {
            return free;
        }
        if sum >= 1.0 {
            return weighted / sum;
        }
        weighted + (1.0 - sum) * free
    }

    // slopeAt(): the gradient magnitude of the ground over +-10 units.
    pub fn slope(&self, x: f64, y: f64) -> f64 {
        let gx = (self.ground(x + 10.0, y) - self.ground(x - 10.0, y)) / 20.0;
        let gy = (self.ground(x, y + 10.0) - self.ground(x, y - 10.0)) / 20.0;
        (gx * gx + gy * gy).sqrt()
    }

    // Lake bed (this port only; the game has its own water-field): the ground is 0 in a basin, this digs it from the shore
    // (a step of about 5 units, so the water plane at -1.5 meets the shore) down to about 35 units in the middle.
    pub fn bed(&self, x: f64, y: f64) -> f64 {
        let d = self.depth(x, y);
        if d <= 0.0 {
            return 0.0;
        }
        -(5.0 * smooth((d / 60.0).min(1.0)) + 30.0 * smooth((d / 700.0).min(1.0)))
    }
}

pub fn chunk_of(v: f64) -> i32 {
    (v / CHUNK_F).floor() as i32
}

// groundHeight(seed, x, y) for any point (builds the context of its chunk: slow, meant for checks and the camera).
pub fn ground_height(seed: &Seed, cache: &mut Cache, x: f64, y: f64) -> f64 {
    let c = Ctx::new(seed, cache, chunk_of(x), chunk_of(y));
    c.ground(x, y)
}


impl Ctx {
    // Distance to the nearest road centre line, interpolated from the nodes (for colouring; 1e4 when far).
    pub fn road_near(&self, x: f64, y: f64) -> f64 {
        let fi = (x / NODE).floor();
        let fj = (y / NODE).floor();
        let i = fi as i32;
        let j = fj as i32;
        let u = x / NODE - fi;
        let v = y / NODE - fj;
        let a = clampi(i - self.cx * 10, 0, 9) as usize;
        let b = clampi(j - self.cy * 10, 0, 9) as usize;
        let n = &self.road_nodes;
        (n[b * 11 + a] * (1.0 - u) + n[b * 11 + a + 1] * u) * (1.0 - v) + (n[(b + 1) * 11 + a] * (1.0 - u) + n[(b + 1) * 11 + a + 1] * u) * v
    }
}
