// worldgen::zones - biomes.js: zone candidates per 8x8-chunk region (forest 65%, lake 20%, open field), the forest score field,
// zone of a chunk (forest / plain / lake), desert dunes. A lake is shaped by the water-field (water.rs) and cached with its
// 80-unit cover rectangles (LakeCache).

use crate::biome::{biome_weights, DESERT, SWAMP, TEMPERATE};
use crate::hash::{mix, Seed};
use crate::noise::lattice_noise;
use crate::relief::{range_near, LAKE_MARGIN};
use crate::rng::MixRng;
use crate::roads::{lattice_of, lot_at, organic_radius, TownCache, OMT_F, TOWN_REGION, WN};
use crate::water::{cover_rects, depth, make_field, Field, FIT, SHORE_INSET};

pub const CHUNK: i32 = 1000;
pub const CHUNK_F: f64 = 1000.0;
pub const REGION: f64 = 8000.0;
pub const SPAWN_KEEP: f64 = 850.0; // spawn clearing 450 + margin 400
pub const FOREST_REACH: f64 = 0.66;
pub const FOREST_THRESHOLD: f64 = 0.43;
pub const WARP: f64 = 1800.0;
pub const EDGE_NOISE: f64 = 1.7;

pub const ZONE_PLAIN: i32 = 0;
pub const ZONE_FOREST: i32 = 1;
pub const ZONE_LAKE: i32 = 2;

pub const CAND_NONE: i32 = 0;
pub const CAND_FOREST: i32 = 1;
pub const CAND_LAKE: i32 = 2;

#[derive(Clone, Copy)]
pub struct Candidate {
    pub kind: i32,
    pub x: f64,
    pub y: f64,
    pub r: f64,
}

// candidate(seed, rx, ry) of biomes.js (without the forced spawn lake and forest).
pub fn candidate(seed: &Seed, rx: i32, ry: i32) -> Candidate {
    let mut r = MixRng::region(seed, rx, ry, 0x2077);
    let roll = r.next();
    let x = (rx as f64) * REGION + REGION / 2.0 + (r.next() - 0.5) * 2000.0;
    let y = (ry as f64) * REGION + REGION / 2.0 + (r.next() - 0.5) * 2000.0;
    let radius = 1500.0 + r.next() * 1500.0;
    let forest_r = 3000.0 + r.next() * 2000.0;
    if roll < 0.65 {
        return Candidate { kind: CAND_FOREST, x: x, y: y, r: forest_r };
    }
    let mut lake_top = 0.85;
    if roll < 0.85 && roll >= 0.75 {
        // an oasis is rarer: the region is a desert with probability equal to its weight
        let mut d = MixRng::region(seed, rx, ry, 0xde5e);
        let w = biome_weights(seed, (rx as f64) * REGION + REGION / 2.0, (ry as f64) * REGION + REGION / 2.0);
        if d.next() < w.desert {
            lake_top = 0.75;
        }
    }
    if roll < lake_top {
        return Candidate { kind: CAND_LAKE, x: x, y: y, r: radius };
    }
    Candidate { kind: CAND_NONE, x: x, y: y, r: 0.0 }
}

#[derive(Clone, Copy)]
pub struct Lake {
    pub x: f64,
    pub y: f64,
    pub r: f64,
}

// The dry ground kept between a lake's water and the 960-unit cell of a road or of a building lot.
pub const DRY_BANK: f64 = 240.0;
const SLIDE: f64 = 500.0; // the grid of the other places tried for a lake

// The lake of a region, or none. First as the game rolls it (rolledLake: shrunk 1, .8, .65 until it clears the spawn area and the towns),
// but clear of the roads and the lots too. Where no size fits there it slides: to the nearest place that does, its disc inside its region
// (so nobody has to look for lakes farther off than before), the largest size first.
pub fn lake_for_region(seed: &Seed, rx: i32, ry: i32) -> Option<Lake> {
    let c = candidate(seed, rx, ry);
    if c.kind != CAND_LAKE {
        return None;
    }
    place_lake(seed, &mut TownCache::new(), &c, rx, ry)
}

// The same for a caller that places many: the cache keeps the roads that neighbouring regions share.
pub fn lake_with(seed: &Seed, towns: &mut TownCache, rx: i32, ry: i32) -> Option<Lake> {
    let c = candidate(seed, rx, ry);
    if c.kind != CAND_LAKE {
        return None;
    }
    place_lake(seed, towns, &c, rx, ry)
}

fn place_lake(seed: &Seed, towns: &mut TownCache, c: &Candidate, rx: i32, ry: i32) -> Option<Lake> {
    if seed.island > 0 {
        if seed.rivers && seed.relief {
            return None; // its lakes lie where the rain gathers (basins.rs)
        }
        if crate::island::main_dist(seed.sh, seed.island, c.x, c.y) < 0.0 {
            return None; // the small islands have no lakes
        }
        let rm = (rx as f64) * REGION + REGION * 0.5;
        let ry_m = (ry as f64) * REGION + REGION * 0.5;
        if !crate::island::on_land(seed, c.x, c.y, c.r * 0.65 + crate::island::BEACH + 2500.0)
            && !crate::island::on_land(seed, rm, ry_m, crate::island::BEACH)
        {
            return None;
        }
    }
    // the mountain layer: no lake at the foot of a massif (its height is 0 only outside the footprints)
    if range_near(seed, c.x, c.y, c.r + 710.0 + LAKE_MARGIN) {
        return None;
    }
    let taken = if seed.rolled { Vec::new() } else { taken_cells(seed, towns, rx, ry) };
    let shrinks = [1.0, 0.8, 0.65];
    for s in 0..3 {
        let r = c.r * shrinks[s];
        if r < 1500.0 {
            break;
        }
        let dry = seed.island == 0 || crate::island::on_land(seed, c.x, c.y, r + crate::island::BEACH + 2500.0);
        if dry && crate::upland::is_floor(seed, c.x, c.y, r + 1500.0) && off_cells(&taken, c.x, c.y, r) && off_spawn(c.x, c.y, r) && off_towns(seed, towns, c.x, c.y, r) {
            return Some(Lake { x: c.x, y: c.y, r: r });
        }
    }
    if seed.rolled {
        return None;
    }
    let mx = (rx as f64) * REGION + REGION / 2.0;
    let my = (ry as f64) * REGION + REGION / 2.0;
    for s in 0..3 {
        let r = c.r * shrinks[s];
        if r < 1500.0 {
            break;
        }
        let room = REGION / 2.0 - r;
        let n = (room / SLIDE).floor() as i32;
        let mut best = 1.0e18;
        let mut found = Lake { x: 0.0, y: 0.0, r: r };
        for j in -n..(n + 1) {
            for i in -n..(n + 1) {
                let x = mx + (i as f64) * SLIDE;
                let y = my + (j as f64) * SLIDE;
                let d = (x - c.x) * (x - c.x) + (y - c.y) * (y - c.y);
                let dry = seed.island == 0 || crate::island::on_land(seed, x, y, r + crate::island::BEACH + 2500.0);
                if dry && d < best && off_cells(&taken, x, y, r) && off_spawn(x, y, r) && off_towns(seed, towns, x, y, r) && !range_near(seed, x, y, r + 710.0 + LAKE_MARGIN) && crate::upland::is_floor(seed, x, y, r + 1500.0) {
                    best = d;
                    found.x = x;
                    found.y = y;
                }
            }
        }
        if best < 1.0e17 {
            return Some(found);
        }
    }
    None
}

fn off_spawn(x: f64, y: f64, r: f64) -> bool {
    (x * x + y * y).sqrt() > r + SPAWN_KEEP
}

// The centres of the lattice cells round a region that hold a road or a building lot. The lattice is that of grid towns: it has every
// cell an organic town's world has too (the town itself is off_towns' to keep clear), so a world has the same lakes with either.
fn taken_cells(seed: &Seed, towns: &mut TownCache, rx: i32, ry: i32) -> Vec<[f64; 2]> {
    // the window's middle cell over the region's middle: 6 cells to each side of it reach 1700 beyond the region
    let x0 = (((rx as f64) + 0.5) * REGION / OMT_F + 0.5).floor() as i32 - WN / 2;
    let y0 = (((ry as f64) + 0.5) * REGION / OMT_F + 0.5).floor() as i32 - WN / 2;
    let lat = lattice_of(seed, towns, false, x0, y0);
    let mut out: Vec<[f64; 2]> = Vec::new();
    for j in 1..(WN - 1) {
        for i in 1..(WN - 1) {
            if lat.at(x0 + i, y0 + j) != 0 || lot_at(seed, &lat, x0 + i, y0 + j).ok {
                out.push([((x0 + i) as f64) * OMT_F, ((y0 + j) as f64) * OMT_F]);
            }
        }
    }
    out
}

// Does the water of a lake (make_field keeps it within this distance of the centre) stay DRY_BANK off every taken cell?
fn off_cells(taken: &Vec<[f64; 2]>, x: f64, y: f64, r: f64) -> bool {
    let keep = (r - SHORE_INSET) * FIT + DRY_BANK;
    for k in 0..taken.len() {
        let dx = ((x - taken[k][0]).abs() - OMT_F / 2.0).max(0.0);
        let dy = ((y - taken[k][1]).abs() - OMT_F / 2.0).max(0.0);
        if dx * dx + dy * dy < keep * keep {
            return false;
        }
    }
    true
}

// A lake keeps off the towns: false when its disc reaches into one's radius.
fn off_towns(seed: &Seed, towns: &mut TownCache, x: f64, y: f64, r: f64) -> bool {
    let span = (TOWN_REGION as f64) * OMT_F;
    let tx = (x / span + 0.5).floor() as i32;
    let ty = (y / span + 0.5).floor() as i32;
    for j in (ty - 1)..(ty + 2) {
        for i in (tx - 1)..(tx + 2) {
            let t = towns.town(seed, i, j);
            if t.ok {
                let dx = x - (t.cx as f64) * OMT_F;
                let dy = y - (t.cy as f64) * OMT_F;
                if (dx * dx + dy * dy).sqrt() < r + organic_radius(&t) {
                    return false;
                }
            }
        }
    }
    true
}

// A region's lake with its shape: the water-field and the rectangles of the cells that hold or touch water.
pub struct LakeShape {
    pub live: bool,
    pub sh: u32,
    pub island: u32,
    pub rx: i32,
    pub ry: i32,
    pub has: bool,
    pub lake: Lake,
    pub field: Field,
    pub rects: Vec<[f64; 4]>,
}

// Slots per side of the lake cache: a region lives in the slot (rx mod LAKE_SIDE, ry mod LAKE_SIDE), as World keeps its chunks, so
// any square of that many regions a side (7.7 km) is held at once. That must cover what a view asks for: World::prefetch_lakes
// keeps up to 23 regions a side (the largest view, 64 chunks). A cache smaller than the view's window builds the same shapes again
// and again, each a few milliseconds.
const LAKE_SIDE: i32 = 32;

// The shapes of the lakes seen lately (a shape costs a few milliseconds to build and never changes).
pub struct LakeCache {
    pub s: Vec<LakeShape>,
    at: Vec<LakeAt>, // the same slots
    side: i32,       // slots per side
    pub made: u32,   // shapes built so far (for who watches what the cache misses)
    towns: TownCache,
}

// Where a region's lake is, without its shape: a few microseconds to find.
#[derive(Clone, Copy)]
struct LakeAt {
    live: bool,
    sh: u32,
    island: u32,
    rx: i32,
    ry: i32,
    lake: Option<Lake>,
}

fn empty_shape() -> LakeShape {
    LakeShape { live: false, sh: 0, island: 0, rx: 0, ry: 0, has: false, lake: Lake { x: 0.0, y: 0.0, r: 0.0 }, field: Field::empty(), rects: Vec::new() }
}

impl LakeCache {
    pub fn new() -> LakeCache {
        LakeCache::of(LAKE_SIDE)
    }

    // With `side` slots a side, for who looks in more places than one camera does.
    pub fn of(side: i32) -> LakeCache {
        let mut s: Vec<LakeShape> = Vec::new();
        for _i in 0..(side * side) {
            s.push(empty_shape());
        }
        let none = LakeAt { live: false, sh: 0, island: 0, rx: 0, ry: 0, lake: None };
        LakeCache { s: s, at: vec![none; (side * side) as usize], side: side, made: 0, towns: TownCache::new() }
    }

    // The slot of region (rx, ry).
    fn index(&self, rx: i32, ry: i32) -> usize {
        let a = ((rx % self.side) + self.side) % self.side;
        let b = ((ry % self.side) + self.side) % self.side;
        (b * self.side + a) as usize
    }

    // The lake of region (rx, ry), if it has one: where it is and how large.
    fn lake_at(&mut self, seed: &Seed, rx: i32, ry: i32) -> Option<Lake> {
        let i = self.index(rx, ry);
        let e = self.at[i];
        if e.live && e.sh == seed.sh && e.island == seed.island && e.rx == rx && e.ry == ry {
            return e.lake;
        }
        let lake = lake_with(seed, &mut self.towns, rx, ry);
        self.at[i] = LakeAt { live: true, sh: seed.sh, island: seed.island, rx: rx, ry: ry, lake: lake };
        lake
    }

    pub fn is_cached(&self, seed: &Seed, rx: i32, ry: i32) -> bool {
        let e = &self.s[self.index(rx, ry)];
        e.live && e.sh == seed.sh && e.island == seed.island && e.rx == rx && e.ry == ry
    }

    // Index of the shape of region (rx, ry), built when it is not cached (`has` is false for a region without a lake).
    pub fn slot(&mut self, seed: &Seed, rx: i32, ry: i32) -> usize {
        let i = self.index(rx, ry);
        if self.is_cached(seed, rx, ry) {
            return i;
        }
        self.made = self.made.wrapping_add(1);
        let mut shape = empty_shape();
        shape.live = true;
        shape.sh = seed.sh;
        shape.island = seed.island;
        shape.rx = rx;
        shape.ry = ry;
        if let Some(l) = self.lake_at(seed, rx, ry) {
            let bayou = biome_weights(seed, l.x, l.y).swamp > 0.5;
            let mut rng = MixRng::region(seed, rx, ry, 0x1a4e);
            let salt = mix(seed.sh, mix(rx as u32, ry as u32));
            let f = make_field(&mut rng, salt, l.x, l.y, l.r, bayou);
            shape.rects = cover_rects(&f, l.x, l.y, l.r);
            shape.field = f;
            shape.lake = l;
            shape.has = true;
        }
        self.s[i] = shape;
        i
    }
}

pub const MAX_LAKES: usize = 25;

// The lakes that can matter to one chunk (those within the altitude falloff of 8000 units): their fields, and the
// rectangles of their cover for the distance to the water.
#[derive(Clone, Copy)]
pub struct Lakes {
    pub n: usize,
    pub f: [Field; 25],
}

impl Lakes {
    pub fn none() -> Lakes {
        Lakes { n: 0, f: [Field::empty(); 25] }
    }

    // Adds the lake of a region, shaped now if it is not cached.
    pub fn add(&mut self, seed: &Seed, cache: &mut LakeCache, region: (i32, i32), rects: &mut Vec<[f64; 4]>) {
        if self.n >= MAX_LAKES {
            return;
        }
        let s = cache.slot(seed, region.0, region.1);
        self.f[self.n] = cache.s[s].field;
        self.n += 1;
        for q in 0..cache.s[s].rects.len() {
            rects.push(cache.s[s].rects[q]);
        }
    }
}

pub fn lakes_near(seed: &Seed, cache: &mut LakeCache, cx: i32, cy: i32, rects: &mut Vec<[f64; 4]>) -> Lakes {
    let mut out = Lakes::none();
    let mut near: Vec<(i32, i32)> = Vec::new();
    regions_near(seed, cache, cx, cy, &mut near);
    for k in 0..near.len() {
        out.add(seed, cache, near[k], rects);
    }
    out
}

// The regions of the lakes near a chunk, without their shapes: for a caller that has not the time for all of them at once, and adds them to
// its own Lakes one by one (the cache may have lost the first when the last is there).
pub fn regions_near(seed: &Seed, cache: &mut LakeCache, cx: i32, cy: i32, out: &mut Vec<(i32, i32)>) {
    let rx = ((cx as f64) * CHUNK_F / REGION).floor() as i32;
    let ry = ((cy as f64) * CHUNK_F / REGION).floor() as i32;
    let mx = ((cx as f64) + 0.5) * CHUNK_F;
    let my = ((cy as f64) + 0.5) * CHUNK_F;
    for j in (ry - 2)..(ry + 3) {
        for i in (rx - 2)..(rx + 3) {
            let l = match cache.lake_at(seed, i, j) {
                Some(l) => l,
                None => continue,
            };
            let dx = mx - l.x;
            let dy = my - l.y;
            if (dx * dx + dy * dy).sqrt() - l.r - 710.0 > 8200.0 {
                continue; // (and its shape, which costs a few milliseconds, is not made for this)
            }
            out.push((i, j));
        }
    }
}

// The depth of the deepest lake at a point (positive in the water, about minus the distance to the shore outside), -1e9 none.
pub fn lakes_depth(lakes: &Lakes, x: f64, y: f64) -> f64 {
    let mut g = -1.0e9;
    for i in 0..lakes.n {
        let d = depth(&lakes.f[i], x, y);
        if d > g {
            g = d;
        }
    }
    g
}

// ---------------------------------------------------------------- forests

// Forest lobes round a region: the forest candidates of the 3 x 3 regions, [x, y, radius].
#[derive(Clone, Copy)]
pub struct Lobes {
    pub rx: i32,
    pub ry: i32,
    pub live: bool,
    pub n: usize,
    pub l: [[f64; 3]; 9],
}

impl Lobes {
    pub fn new() -> Lobes {
        Lobes { rx: 0, ry: 0, live: false, n: 0, l: [[0.0; 3]; 9] }
    }
    pub fn ensure(&mut self, seed: &Seed, rx: i32, ry: i32) {
        if self.live && self.rx == rx && self.ry == ry {
            return;
        }
        self.live = true;
        self.rx = rx;
        self.ry = ry;
        self.n = 0;
        for j in (ry - 1)..(ry + 2) {
            for i in (rx - 1)..(rx + 2) {
                let c = candidate(seed, i, j);
                if c.kind == CAND_FOREST {
                    self.l[self.n] = [c.x, c.y, c.r * FOREST_REACH];
                    self.n += 1;
                }
            }
        }
    }
}

fn bio_smooth(t: f64) -> f64 {
    let c = if t < 0.0 {
        0.0
    } else if t > 1.0 {
        1.0
    } else {
        t
    };
    c * c * (3.0 - 2.0 * c)
}

// forestScore(seed, sHash, x, y): above FOREST_THRESHOLD is forest. Organic-town clearings are not ported.
pub fn forest_score(seed: &Seed, lobes: &mut Lobes, x: f64, y: f64) -> f64 {
    let sh = seed.sh;
    let from_spawn = x * x + y * y;
    if from_spawn < 1200.0 * 1200.0 && from_spawn.sqrt() < SPAWN_KEEP - 150.0 + 400.0 * lattice_noise(sh ^ 0x73, x / 500.0, y / 500.0) {
        return 0.0;
    }
    lobes.ensure(seed, (x / REGION).floor() as i32, (y / REGION).floor() as i32);
    let wx = lattice_noise(sh ^ 0x51, x / 2600.0, y / 2600.0) - 0.5;
    let wy = lattice_noise(sh ^ 0x52, x / 2600.0, y / 2600.0) - 0.5;
    let mut wild = 0.0;
    for k in 0..lobes.n {
        let dx = x + wx * WARP - lobes.l[k][0];
        let dy = y + wy * WARP - lobes.l[k][1];
        let reach = lobes.l[k][2];
        let d2 = dx * dx + dy * dy;
        if d2 >= 2.56 * reach * reach {
            continue;
        }
        let d = d2.sqrt() / reach;
        wild += bio_smooth((1.6 - d) / 1.2);
    }
    let mut copse = (lattice_noise(sh ^ 0x71, x / 1700.0, y / 1700.0) - 0.74).max(0.0) * 3.0;
    if copse > 0.0 {
        copse = (copse + (lattice_noise(sh ^ 0x74, x / 320.0, y / 320.0) - 0.5) * 0.5).max(0.0);
    }
    let base = wild.min(1.0);
    if base == 0.0 {
        return copse;
    }
    let detail = 0.55 * lattice_noise(sh ^ 0x61, x / 3200.0, y / 3200.0) + 0.3 * lattice_noise(sh ^ 0x62, x / 950.0, y / 950.0) + 0.15 * lattice_noise(sh ^ 0x63, x / 320.0, y / 320.0);
    let rough = EDGE_NOISE * (base * 4.0).min(1.0);
    let mut score = base * 1.25 + (detail - 0.5) * rough + copse;
    if base > 0.6 {
        score -= 0.8 * bio_smooth((lattice_noise(sh ^ 0x72, x / 1400.0, y / 1400.0) - 0.76) / 0.08) * bio_smooth((base - 0.6) / 0.3);
    }
    score
}

// forestChunk: the chunk centre and at least two of the four points 300 off it are forest.
pub fn forest_chunk(seed: &Seed, lobes: &mut Lobes, x: f64, y: f64) -> bool {
    if forest_score(seed, lobes, x, y) <= FOREST_THRESHOLD {
        return false;
    }
    let mut n = 0;
    for k in 0..4 {
        let ox = if k & 1 != 0 { 300.0 } else { -300.0 };
        let oy = if k & 2 != 0 { 300.0 } else { -300.0 };
        if forest_score(seed, lobes, x + ox, y + oy) > FOREST_THRESHOLD {
            n += 1;
        }
    }
    n >= 2
}

// zoneForChunk (grid towns): lake over lake water at the chunk centre, forest where the forest field says so, else plain.
pub fn zone_for_chunk(seed: &Seed, lakes: &Lakes, lobes: &mut Lobes, cx: i32, cy: i32) -> i32 {
    let x = ((cx as f64) + 0.5) * CHUNK_F;
    let y = ((cy as f64) + 0.5) * CHUNK_F;
    if lakes_depth(lakes, x, y) > 0.0 {
        return ZONE_LAKE;
    }
    if forest_chunk(seed, lobes, x, y) {
        return ZONE_FOREST;
    }
    ZONE_PLAIN
}

pub fn zone_name(z: i32) -> &'static str {
    if z == ZONE_FOREST {
        return "FOREST";
    }
    if z == ZONE_LAKE {
        return "LAKE";
    }
    "PLAIN"
}

// chunkBiome(seed, cx, cy): desert / swamp / temperate picked per chunk with probability equal to its weight at the centre.
pub fn chunk_biome(seed: &Seed, cx: i32, cy: i32) -> i32 {
    let w = biome_weights(seed, ((cx as f64) + 0.5) * CHUNK_F, ((cy as f64) + 0.5) * CHUNK_F);
    let roll = MixRng::region(seed, cx, cy, 0xb10e).next();
    if roll < w.desert {
        return DESERT;
    }
    if roll < w.desert + w.swamp {
        return SWAMP;
    }
    TEMPERATE
}

pub fn zone_factor(z: i32) -> f64 {
    if z == ZONE_FOREST {
        return 1.0;
    }
    if z == ZONE_PLAIN {
        return 0.7;
    }
    0.4
}

// regionalAtChunk(seed, cx, cy): biome factor x zone factor of the relief amplitude.
pub fn regional_at_chunk(seed: &Seed, lakes: &Lakes, lobes: &mut Lobes, cx: i32, cy: i32) -> f64 {
    let w = biome_weights(seed, ((cx as f64) + 0.5) * CHUNK_F, ((cy as f64) + 0.5) * CHUNK_F);
    let biome = w.temperate * 1.0 + w.desert * 0.6 + w.swamp * 0.1;
    biome * zone_factor(zone_for_chunk(seed, lakes, lobes, cx, cy))
}

// duneAtChunk: 1 in the forest chunks of a desert ('dunes'), else 0.
pub fn dune_at_chunk(seed: &Seed, lakes: &Lakes, lobes: &mut Lobes, cx: i32, cy: i32) -> f64 {
    if chunk_biome(seed, cx, cy) == DESERT && zone_for_chunk(seed, lakes, lobes, cx, cy) == ZONE_FOREST {
        return 1.0;
    }
    0.0
}


// spotBiome(seed, x, y): the biome of one spot for props, picked by the weights against a clumpy noise roll (about 700 units per
// patch, plus a little per-spot jitter), so a border band shows patches that thin out instead of chunk squares.
pub fn spot_biome(seed: &Seed, x: f64, y: f64) -> i32 {
    let w = biome_weights(seed, x, y);
    if w.temperate >= 1.0 {
        return TEMPERATE;
    }
    if w.desert >= 1.0 {
        return DESERT;
    }
    if w.swamp >= 1.0 {
        return SWAMP;
    }
    let salt = seed.sh ^ 0x5b07;
    let fu = x / 700.0;
    let fv = y / 700.0;
    let fiu = fu.floor();
    let fiv = fv.floor();
    let su = fu - fiu;
    let sv = fv - fiv;
    let tu = su * su * (3.0 - 2.0 * su);
    let tv = sv * sv * (3.0 - 2.0 * sv);
    let iu = fiu as i32;
    let iv = fiv as i32;
    let n = (lat(salt, iu, iv) * (1.0 - tu) + lat(salt, iu + 1, iv) * tu) * (1.0 - tv) + (lat(salt, iu, iv + 1) * (1.0 - tu) + lat(salt, iu + 1, iv + 1) * tu) * tv;
    let jitter = lat(salt, (x / 37.0).floor() as i32 + 7919, (y / 37.0).floor() as i32 - 104729) - 0.5;
    let roll = ((n - 0.5) * 1.7 + 0.5 + jitter * 0.3).max(0.0).min(0.999);
    if roll < w.desert {
        return DESERT;
    }
    if roll < w.desert + w.swamp {
        return SWAMP;
    }
    TEMPERATE
}

fn lat(salt: u32, a: i32, b: i32) -> f64 {
    (mix(mix(salt, a as u32), b as u32) as f64) / 4294967296.0
}
