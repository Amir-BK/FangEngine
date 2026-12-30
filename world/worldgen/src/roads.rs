// worldgen::roads - town-roads.js: the 960-unit street lattice. Towns (townAt), their streets (a layout of
// our own, not the original's), country connectors between town hubs, and building lots beside roads (buildingLots).
// Not ported: civic plans (town hall, playgrounds), organic WFC towns, highways, the island seed.

use crate::biome::{biome_at, biome_weights, DESERT, SWAMP};
use crate::hash::{js_round, Seed};
use crate::relief::{range_near, run_near, ROAD_MARGIN, TOWN_MARGIN};
use crate::rng::MixRng;

pub const OMT: i32 = 960;
pub const OMT_F: f64 = 960.0;
pub const TOWN_REGION: i32 = 40;
pub const MARGIN: i32 = 3;
// A road: two lanes and a pavement on each side. A car is 90 wide (2.7 m), so a lane of 130 (3.9 m) leaves it 40 to spare. (The
// original's road is 240 over all, its lanes 95.) What stands beside a road is placed from these, and organic streets scale with them.
pub const ROAD_HW: f64 = 130.0; // half the asphalt: one lane
pub const KERB_W: f64 = 25.0; // the pavement
pub const ROAD_HALF: f64 = ROAD_HW + KERB_W;
pub const SETBACK: f64 = ROAD_HALF - 120.0; // how much farther back than the original's a grid house stands
pub const LOT: f64 = 960.0;
pub const LAND_MIN_X: f64 = -108000.0;
pub const FOOTPRINT_EXTRA: f64 = 2.5;
pub const GW: i32 = 35; // street grid of one town region: lo = t*40 - 17 ..= hi = t*40 + 17

pub const HAMLET: i32 = 0;
pub const VILLAGE: i32 = 1;
pub const TOWN: i32 = 2;

pub fn left(d: i32) -> i32 {
    (d + 3) % 4
}
pub fn right(d: i32) -> i32 {
    (d + 1) % 4
}
pub fn dir_x(d: i32) -> i32 {
    if d == 1 {
        return 1;
    }
    if d == 3 {
        return -1;
    }
    0
}
pub fn dir_y(d: i32) -> i32 {
    if d == 0 {
        return -1;
    }
    if d == 2 {
        return 1;
    }
    0
}

// Region (in town regions) of a lattice cell coordinate.
pub fn floor_div(a: i32, b: i32) -> i32 {
    let q = a / b;
    if a % b != 0 && ((a < 0) != (b < 0)) {
        return q - 1;
    }
    q
}

pub fn region_of(i: i32) -> i32 {
    floor_div(i + TOWN_REGION / 2, TOWN_REGION)
}

#[derive(Clone, Copy, PartialEq)]
pub struct Town {
    pub ok: bool,
    pub tx: i32,
    pub ty: i32,
    pub cx: i32,
    pub cy: i32,
    pub size: i32,
    pub class: i32,
    pub r: f64, // the circle of its streets if it is organic (organic_radius)
}

impl Town {
    pub fn none(tx: i32, ty: i32) -> Town {
        Town { ok: false, tx: tx, ty: ty, cx: 0, cy: 0, size: 0, class: 0, r: circle(0, 0, false) }
    }
}

// townAt(seed, tx, ty) of town-roads.js (grid towns, no organic mode).
const TOWN_SLIDES: i32 = 16;
const TOWN_SLOPE: f64 = 0.07; // the steepest upland a town stands on
pub const LOT_SLOPE: f64 = 0.11; // and a lot

pub fn town_at(seed: &Seed, tx: i32, ty: i32) -> Town {
    for k in 0..(seed.larges as usize).min(seed.large.len()) {
        if (seed.large[k].0 as i32, seed.large[k].1 as i32) == (tx, ty) {
            return Town { ok: true, tx: tx, ty: ty, cx: tx * TOWN_REGION, cy: ty * TOWN_REGION, size: LARGE, class: TOWN, r: circle(TOWN, LARGE, seed.grown) };
        }
    }
    let mut k = seed.key();
    k.word("town");
    k.int(tx as i64);
    k.int(ty as i64);
    let mut r = MixRng::from_key(&k);
    let spawn = tx == 0 && ty == 0;
    if crate::island::village_at(seed, tx, ty) {
        return Town { ok: true, tx: tx, ty: ty, cx: tx * TOWN_REGION, cy: ty * TOWN_REGION, size: 4, class: VILLAGE, r: circle(VILLAGE, 4, seed.grown) };
    }
    let b = biome_at(seed, (tx * TOWN_REGION * OMT) as f64, (ty * TOWN_REGION * OMT) as f64);
    let mut chance = 0.85;
    let mut w_hamlet = 0.45;
    let mut w_village = 0.4;
    if b == DESERT {
        chance = 0.45;
        w_hamlet = 0.6;
        w_village = 0.35;
    } else if b == SWAMP {
        chance = 0.6;
        w_hamlet = 0.55;
        w_village = 0.4;
    }
    if !spawn && r.next() >= chance {
        return Town::none(tx, ty);
    }
    let roll = r.next();
    let mut class = TOWN;
    if !spawn {
        if roll < w_hamlet {
            class = HAMLET;
        } else if roll < w_hamlet + w_village {
            class = VILLAGE;
        }
    }
    let mut lo = 7;
    let mut hi = 9;
    if class == HAMLET {
        lo = 2;
        hi = 3;
    } else if class == VILLAGE {
        lo = 4;
        hi = 6;
    }
    let size = lo + (r.next() * ((hi - lo + 1) as f64)).floor() as i32;
    let room = TOWN_REGION / 2 - MARGIN - size - 1;
    let mut cx = 0;
    let mut cy = 0;
    if !spawn {
        cx = tx * TOWN_REGION + js_round((r.next() * 2.0 - 1.0) * (room as f64)) as i32;
        cy = ty * TOWN_REGION + js_round((r.next() * 2.0 - 1.0) * (room as f64)) as i32;
    }
    if seed.island == 0 {
        let west = (LAND_MIN_X / OMT_F).ceil() as i32 + size + FOOTPRINT_EXTRA.ceil() as i32;
        if cx < west {
            cx = west;
            if cx > tx * TOWN_REGION + room {
                return Town::none(tx, ty);
            }
        }
    } else if !spawn {
        let need = ((size as f64) + FOOTPRINT_EXTRA) * OMT_F + crate::island::BEACH + 1200.0;
        if !crate::island::on_land(seed, (cx as f64) * OMT_F, (cy as f64) * OMT_F, need) {
            return Town::none(tx, ty);
        }
    }
    // the uplands: a town on a steep place moves to a gentler one of its region, or is not built
    if seed.island > 0 && !spawn {
        let mut t = Town { ok: true, tx: tx, ty: ty, cx: cx, cy: cy, size: size, class: class, r: circle(class, size, false) };
        let need = ((size as f64) + FOOTPRINT_EXTRA) * OMT_F + crate::island::BEACH + 1200.0;
        let clear = ((size as f64) + FOOTPRINT_EXTRA) * OMT_F + TOWN_MARGIN;
        let reach = organic_radius(&t);
        for n in 0..TOWN_SLIDES {
            let x = (t.cx as f64) * OMT_F;
            let y = (t.cy as f64) * OMT_F;
            if crate::upland::gentle_plateau(seed, x, y, reach, TOWN_SLOPE) && crate::upland::gentle_plateau(seed, x, y, reach * 0.5, TOWN_SLOPE) {
                if n == 0 || (crate::island::on_land(seed, x, y, need) && !range_near(seed, x, y, clear)) {
                    cx = t.cx;
                    cy = t.cy;
                    t.ok = false; // found
                    break;
                }
            }
            t.cx = tx * TOWN_REGION + js_round((r.next() * 2.0 - 1.0) * (room as f64)) as i32;
            t.cy = ty * TOWN_REGION + js_round((r.next() * 2.0 - 1.0) * (room as f64)) as i32;
        }
        if t.ok {
            return Town::none(tx, ty);
        }
    }
    // the mountain layer: the town's streets and lots (they reach about size + FOOTPRINT_EXTRA lattice cells from its centre) stay clear of a range
    if !spawn && range_near(seed, (cx as f64) * OMT_F, (cy as f64) * OMT_F, ((size as f64) + FOOTPRINT_EXTRA) * OMT_F + TOWN_MARGIN) {
        return Town::none(tx, ty);
    }
    Town { ok: true, tx: tx, ty: ty, cx: cx, cy: cy, size: size, class: class, r: circle(class, size, seed.grown) }
}

// An island with roads of its own has one or two large towns, each in the middle of its region.
pub const LARGE: i32 = 15;
const LARGE_NEAR: f64 = 3.0; // regions from the start, at least,
const LARGE_APART: f64 = 6.0; // and from one to the other
const LARGE_OPEN: f64 = 4.0; // what ground that cannot be built on speaks against a place, times its share of the circle

pub fn is_large(t: &Town) -> bool {
    t.ok && t.size >= LARGE
}

// How much of the ground within `r` of (x, y) can be built on, 0 to 1: what a lot asks of its own place (organic.rs), at points of a grid.
fn open_share(seed: &Seed, x: f64, y: f64, r: f64) -> f64 {
    let (mut all, mut open) = (0, 0);
    for j in -5..6 {
        for i in -5..6 {
            let (u, v) = (i as f64 * r / 5.5, j as f64 * r / 5.5);
            if u * u + v * v > r * r {
                continue;
            }
            all += 1;
            if crate::island::on_land(seed, x + u, y + v, crate::island::BEACH + 600.0) && crate::upland::gentle(seed, x + u, y + v, 480.0, LOT_SLOPE) {
                open += 1;
            }
        }
    }
    open as f64 / all as f64
}

// The seed with its large towns chosen: of the regions that have room for one (on land, gentle, away from the mountains), one by a draw of its
// own, and one far enough from that.
pub fn with_large(seed: &Seed) -> Seed {
    let mut s = *seed;
    s.larges = 0;
    if s.island == 0 {
        return s;
    }
    let reach = ((s.island as f64) / ((TOWN_REGION as f64) * OMT_F)).ceil() as i32 + 1;
    let far = ((LARGE as f64) + FOOTPRINT_EXTRA) * OMT_F;
    let r = circle(TOWN, LARGE, true);
    // the regions that have room, and what speaks for each: a draw, ground without slopes above all, and a little that it is near
    let mut sites: Vec<(i32, i32, f64)> = Vec::new();
    for ty in -reach..(reach + 1) {
        for tx in -reach..(reach + 1) {
            let away = ((tx * tx + ty * ty) as f64).sqrt();
            let (x, y) = (((tx * TOWN_REGION) as f64) * OMT_F, ((ty * TOWN_REGION) as f64) * OMT_F);
            if away < LARGE_NEAR || crate::island::village_at(&s, tx, ty) || !crate::island::on_land(&s, x, y, far + crate::island::BEACH + 1200.0) || range_near(&s, x, y, far + TOWN_MARGIN) {
                continue;
            }
            if !crate::upland::gentle_plateau(&s, x, y, r, TOWN_SLOPE) || !crate::upland::gentle_plateau(&s, x, y, r * 0.5, TOWN_SLOPE) {
                continue;
            }
            let mut key = s.key();
            key.word("large");
            key.int(tx as i64);
            key.int(ty as i64);
            sites.push((tx, ty, MixRng::from_key(&key).next() - 0.25 * away / (reach as f64) - LARGE_OPEN * (1.0 - open_share(&s, x, y, r))));
        }
    }
    for k in 0..s.large.len() {
        let mut best: Option<(i32, i32, f64)> = None;
        for at in sites.iter() {
            let (dx, dy) = (at.0 - s.large[0].0 as i32, at.1 - s.large[0].1 as i32);
            if k > 0 && ((dx * dx + dy * dy) as f64).sqrt() < LARGE_APART {
                continue;
            }
            if best.map_or(true, |b| at.2 > b.2) {
                best = Some(*at);
            }
        }
        match best {
            Some(at) => {
                s.large[k] = (at.0 as i16, at.1 as i16);
                s.larges = k as u8 + 1;
            }
            None => break,
        }
    }
    s
}

// Is this place, of a lot of town (tx, ty), in the centre of a large town?
pub fn in_centre(seed: &Seed, tx: i32, ty: i32, x: f64, y: f64) -> bool {
    for k in 0..seed.larges as usize {
        if seed.large[k].0 as i32 == tx && seed.large[k].1 as i32 == ty {
            let (dx, dy) = (x - ((tx * TOWN_REGION) as f64) * OMT_F, y - ((ty * TOWN_REGION) as f64) * OMT_F);
            return (dx * dx + dy * dy).sqrt() < crate::civic::CENTRE * circle(TOWN, LARGE, true);
        }
    }
    false
}

// Street radius used by lakes' offTowns (organicRadiusOf).
pub fn organic_radius(t: &Town) -> f64 {
    t.r
}

// The original's circle holds a quarter of the houses that the lattice's town of the class has. `grown` (Seed::grown): as far as that town's
// streets go, which gives about as many.
fn circle(class: i32, size: i32, grown: bool) -> f64 {
    if grown {
        return ((size as f64) + GROWN_EXTRA) * OMT_F;
    }
    if class == HAMLET {
        return 1950.0;
    }
    if class == VILLAGE {
        return 3050.0;
    }
    4450.0
}
const GROWN_EXTRA: f64 = 0.5;

// ---------------------------------------------------------------- streets of one town

#[derive(Clone, Copy)]
pub struct TownGrid {
    pub tx: i32,
    pub ty: i32,
    pub sh: u32,
    pub live: bool,
    pub cells: [u8; 1225],
}

impl TownGrid {
    pub fn empty() -> TownGrid {
        TownGrid { tx: 0, ty: 0, sh: 0, live: false, cells: [0u8; 1225] }
    }
    fn lo_x(&self) -> i32 {
        self.tx * TOWN_REGION - TOWN_REGION / 2 + MARGIN
    }
    fn lo_y(&self) -> i32 {
        self.ty * TOWN_REGION - TOWN_REGION / 2 + MARGIN
    }
    pub fn has(&self, x: i32, y: i32) -> bool {
        let gx = x - self.lo_x();
        let gy = y - self.lo_y();
        if gx < 0 || gy < 0 || gx >= GW || gy >= GW {
            return false;
        }
        self.cells[(gy * GW + gx) as usize] != 0
    }
    fn add(&mut self, x: i32, y: i32) {
        let gx = x - self.lo_x();
        let gy = y - self.lo_y();
        if gx >= 0 && gy >= 0 && gx < GW && gy < GW {
            self.cells[(gy * GW + gx) as usize] = 1;
        }
    }
}

// The plan of a town: streets that run north and streets that run east, three or four cells apart, so that every block has a row of lots on
// each side, and which pieces of them there are. Two main streets cross in the middle, where the country roads arrive. From there the
// streets spread from crossing to crossing in a drawn order until every crossing is reached, so a town is always in one piece; some of the
// blocks left open are closed, and some streets run on past the last crossing.
// Nobody walks these streets on the game's island, but its lakes and rivers keep clear of them: with another number water lies elsewhere. This one was chosen
// of ten because on the first seed's island there is a gentle way out of the pool below every waterfall (survivalcheck swim, flow).
const DRAW: i64 = 6;
const LINES: usize = 7; // streets of one direction at most: the main one and three on each side
const WIDE_BLOCK: f64 = 0.2; // of the blocks: four cells and not three
const FILLED: f64 = 0.8; // of the pieces that are not needed to reach a crossing: built all the same
const RUNS_ON: f64 = 0.8; // of the streets: past their last crossing, towards the edge of the town

struct Plan {
    g: TownGrid,
    r: MixRng,
    across: [i32; LINES], // from the middle, the lowest first: where the streets that run north are ...
    along: [i32; LINES],  // ... and those that run east
    na: usize,
    nl: usize,
    reached: [[bool; LINES]; LINES], // the crossing of along[j] and across[i]: reached[j][i]
}

// Where the streets of one direction lie: the main one at 0, the others on both sides of it as far as the town goes.
fn lines(r: &mut MixRng, size: i32, out: &mut [i32; LINES]) -> usize {
    let mut n = 0usize;
    let mut west = [0i32; LINES];
    let mut at = 0;
    loop {
        at -= if r.next() < WIDE_BLOCK { 4 } else { 3 };
        if at < -size || n == LINES / 2 {
            break;
        }
        west[n] = at;
        n += 1;
    }
    for i in 0..n {
        out[i] = west[n - 1 - i];
    }
    out[n] = 0;
    n += 1;
    let mut east = 0usize;
    at = 0;
    loop {
        at += if r.next() < WIDE_BLOCK { 4 } else { 3 };
        if at > size || east == LINES / 2 {
            break;
        }
        out[n] = at;
        n += 1;
        east += 1;
    }
    n
}

// How far a street `off` cells from the middle runs to each side in a round town of this size.
fn half_length(size: i32, off: i32) -> i32 {
    let s = (size as f64) + 0.5;
    let q = s * s - (off * off) as f64;
    if q <= 0.0 {
        return 0;
    }
    q.sqrt().floor() as i32
}

impl Plan {
    // Is there a crossing of along[j] and across[i] in the town?
    fn inside(&self, size: i32, i: usize, j: usize) -> bool {
        iabs(self.across[i]) <= half_length(size, self.along[j])
    }
    // The street between two places of the plan on one line, both ends with it.
    fn pave(&mut self, t: &Town, x0: i32, y0: i32, x1: i32, y1: i32) {
        for y in y0.min(y1)..(y0.max(y1) + 1) {
            for x in x0.min(x1)..(x0.max(x1) + 1) {
                self.g.add(t.cx + x, t.cy + y);
            }
        }
    }
    // The pieces between two neighbouring crossings, all of them or those from a crossing that is reached to one that is not: [i, j, 1 if it runs east, else 0].
    fn pieces(&self, size: i32, frontier: bool, out: &mut [[usize; 3]; 84]) -> usize {
        let mut n = 0usize;
        for j in 0..self.nl {
            for i in 0..self.na {
                if !self.inside(size, i, j) {
                    continue;
                }
                for e in 0..2 {
                    let (k, l) = if e == 1 { (i + 1, j) } else { (i, j + 1) };
                    if k >= self.na || l >= self.nl || !self.inside(size, k, l) {
                        continue;
                    }
                    if !frontier || self.reached[j][i] != self.reached[l][k] {
                        out[n] = [i, j, e];
                        n += 1;
                    }
                }
            }
        }
        n
    }
    fn lay(&mut self, t: &Town, p: [usize; 3]) {
        let (i, j) = (p[0], p[1]);
        let (k, l) = if p[2] == 1 { (i + 1, j) } else { (i, j + 1) };
        self.pave(t, self.across[i], self.along[j], self.across[k], self.along[l]);
        self.reached[j][i] = true;
        self.reached[l][k] = true;
    }
}

// The street cells of the town's region.
pub fn build_town(seed: &Seed, t: &Town) -> TownGrid {
    let mut k = seed.key();
    k.word("streets");
    k.int(DRAW);
    k.int(t.tx as i64);
    k.int(t.ty as i64);
    let mut g = TownGrid::empty();
    g.tx = t.tx;
    g.ty = t.ty;
    g.sh = seed.sh;
    g.live = true;
    let mut p = Plan { g: g, r: MixRng::from_key(&k), across: [0; LINES], along: [0; LINES], na: 0, nl: 0, reached: [[false; LINES]; LINES] };
    p.na = lines(&mut p.r, t.size, &mut p.across);
    p.nl = lines(&mut p.r, t.size, &mut p.along);
    // the main streets, from edge to edge
    p.pave(t, -t.size, 0, t.size, 0);
    p.pave(t, 0, -t.size, 0, t.size);
    for j in 0..p.nl {
        for i in 0..p.na {
            p.reached[j][i] = p.across[i] == 0 || p.along[j] == 0;
        }
    }
    // out to every crossing
    let mut some = [[0usize; 3]; 84];
    loop {
        let n = p.pieces(t.size, true, &mut some);
        if n == 0 {
            break;
        }
        let q = (p.r.next() * (n as f64)).floor() as usize;
        p.lay(t, some[q]);
    }
    // some of what is left (drawn for every piece: one that is there already stays as it is)
    let n = p.pieces(t.size, false, &mut some);
    for q in 0..n {
        if p.r.next() < FILLED {
            p.lay(t, some[q]);
        }
    }
    // past the last crossings
    for way in 0..2 {
        let m = if way == 0 { p.nl } else { p.na };
        for a in 0..m {
            let off = if way == 0 { p.along[a] } else { p.across[a] };
            let far = half_length(t.size, off);
            for side in 0..2 {
                let s = if side == 0 { -1 } else { 1 };
                // the last crossing on that side
                let mut last = 0;
                let nb = if way == 0 { p.na } else { p.nl };
                for b in 0..nb {
                    let c = if way == 0 { p.across[b] } else { p.along[b] };
                    if iabs(c) <= far && c * s > last * s {
                        last = c;
                    }
                }
                if p.r.next() >= RUNS_ON || off == 0 {
                    continue;
                }
                if way == 0 {
                    p.pave(t, last, off, s * far, off);
                } else {
                    p.pave(t, off, last, off, s * far);
                }
            }
        }
    }
    p.g
}

// What the roads of one town region come from: its town, and the connectors from its hub to the next hubs east and south, before the
// mountains have their say (`ok`: 0 not asked yet, 1 the connector stands, 2 a massif is in its way).
#[derive(Clone, Copy)]
struct Region {
    live: bool,
    sh: u32,
    relief: bool,
    island: u32,
    town: Town,
    runs: [Runs; 2],
    ok: [u8; 2],
}

// The regions and town grids seen lately, so that neighbouring windows do not work them out again: region (tx, ty) lives in the slot
// (tx mod nx, ty mod ny).
pub struct TownCache {
    grids: Vec<TownGrid>,
    regions: Vec<Region>,
    nx: i32,
    ny: i32,
    pub made: u32, // regions and street grids worked out so far (for who watches what the cache misses)
    pub organic: bool, // organic towns instead of lattice ones (organic.rs): the lattice leaves their streets and the connector cells inside their radius out
}

impl TownCache {
    // Enough for a camera: a window asks for 3 x 3 regions at most.
    pub fn new() -> TownCache {
        TownCache::of(4, 4)
    }
    pub fn of(nx: i32, ny: i32) -> TownCache {
        let n = (nx * ny) as usize;
        let none = Region { live: false, sh: 0, relief: false, island: 0, town: Town::none(0, 0), runs: [Runs { n: 0, r: [[0i32; 4]; 3] }; 2], ok: [0u8; 2] };
        TownCache { grids: vec![TownGrid::empty(); n], regions: vec![none; n], nx: nx, ny: ny, made: 0, organic: false }
    }
    fn index(&self, tx: i32, ty: i32) -> usize {
        let a = ((tx % self.nx) + self.nx) % self.nx;
        let b = ((ty % self.ny) + self.ny) % self.ny;
        (b * self.nx + a) as usize
    }
    // The slot of region (tx, ty), with its town and its connectors made.
    fn region(&mut self, seed: &Seed, tx: i32, ty: i32) -> usize {
        let i = self.index(tx, ty);
        let r = &self.regions[i];
        if r.live && r.sh == seed.sh && r.relief == seed.relief && r.island == seed.island && r.town.tx == tx && r.town.ty == ty {
            return i;
        }
        self.made = self.made.wrapping_add(1);
        let town = town_at(seed, tx, ty);
        let a = hub(seed, tx, ty);
        let e = hub(seed, tx + 1, ty);
        let s = hub(seed, tx, ty + 1);
        let runs = [connector_raw(seed, a.0, a.1, e.0, e.1, true), connector_raw(seed, a.0, a.1, s.0, s.1, false)];
        self.regions[i] = Region { live: true, sh: seed.sh, relief: seed.relief, island: seed.island, town: town, runs: runs, ok: [0u8; 2] };
        self.grids[i].live = false;
        i
    }
    // town_at, from the cache.
    pub fn town(&mut self, seed: &Seed, tx: i32, ty: i32) -> Town {
        let i = self.region(seed, tx, ty);
        self.regions[i].town
    }
    // The connector of region (tx, ty) eastward (0) or southward (1) if it comes to the window from (x0, y0), else no runs.
    // (Whether a mountain is in its way takes far longer to say than whether it comes there at all.)
    fn runs_to(&mut self, seed: &Seed, tx: i32, ty: i32, way: usize, x0: i32, y0: i32) -> Runs {
        let none = Runs { n: 0, r: [[0i32; 4]; 3] };
        let i = self.region(seed, tx, ty);
        let raw = self.regions[i].runs[way];
        if self.regions[i].ok[way] == 2 || !runs_reach(&raw, x0, y0) {
            return none;
        }
        if self.regions[i].ok[way] == 0 {
            self.regions[i].ok[way] = if off_ranges(seed, raw).n == raw.n { 1 } else { 2 };
        }
        if self.regions[i].ok[way] == 1 {
            return raw;
        }
        none
    }
    // The slot of the street grid of region (tx, ty), built if it is not there (a region without a town gets an empty grid).
    fn slot(&mut self, seed: &Seed, tx: i32, ty: i32) -> usize {
        let i = self.region(seed, tx, ty);
        if self.grids[i].live {
            return i;
        }
        self.made = self.made.wrapping_add(1);
        let t = self.regions[i].town;
        if t.ok {
            self.grids[i] = build_town(seed, &t);
        } else {
            let mut g = TownGrid::empty();
            g.tx = tx;
            g.ty = ty;
            g.sh = seed.sh;
            g.live = true;
            self.grids[i] = g;
        }
        i
    }
}

// ---------------------------------------------------------------- hubs and connectors

// hub(seed, tx, ty): the town centre, or a crossroads where no town spawned.
pub fn hub(seed: &Seed, tx: i32, ty: i32) -> (i32, i32) {
    let t = town_at(seed, tx, ty);
    if t.ok {
        return (t.cx, t.cy);
    }
    let mut k = seed.key();
    k.word("hub");
    k.int(tx as i64);
    k.int(ty as i64);
    let mut r = MixRng::from_key(&k);
    let a = ((r.next() - 0.5) * 8.0).floor() as i32;
    let b = ((r.next() - 0.5) * 8.0).floor() as i32;
    (tx * TOWN_REGION + a, ty * TOWN_REGION + b)
}

pub fn hub_on_land(x: i32) -> bool {
    (x as f64) * OMT_F >= LAND_MIN_X
}

pub fn hub_land(seed: &Seed, x: i32, y: i32) -> bool {
    if seed.island == 0 {
        return hub_on_land(x);
    }
    crate::island::on_land(seed, (x as f64) * OMT_F, (y as f64) * OMT_F, crate::island::BEACH + 800.0)
}

// The straight runs of connector A -> B (axis-aligned, one bend or two): n runs of [x0, y0, x1, y1].
#[derive(Clone, Copy)]
pub struct Runs {
    pub n: usize,
    pub r: [[i32; 4]; 3],
}

pub fn connector_raw(seed: &Seed, ax: i32, ay: i32, bx: i32, by: i32, horizontal: bool) -> Runs {
    let mut out = Runs { n: 0, r: [[0i32; 4]; 3] };
    if !hub_land(seed, ax, ay) || !hub_land(seed, bx, by) {
        return out;
    }
    if biome_at(seed, (ax * OMT) as f64, (ay * OMT) as f64) == DESERT {
        if horizontal {
            out.r[0] = [ax, ay, bx, ay];
            out.r[1] = [bx, ay, bx, by];
        } else {
            out.r[0] = [ax, ay, ax, by];
            out.r[1] = [ax, by, bx, by];
        }
        out.n = 2;
        return out;
    }
    let mut k = seed.key();
    k.word("conn");
    k.int(ax as i64);
    k.int(ay as i64);
    k.int(bx as i64);
    k.int(by as i64);
    let mut r = MixRng::from_key(&k);
    if horizontal {
        let mx = ax + js_round(((bx - ax) as f64) * (0.3 + r.next() * 0.4)) as i32;
        out.r[0] = [ax, ay, mx, ay];
        out.r[1] = [mx, ay, mx, by];
        out.r[2] = [mx, by, bx, by];
    } else {
        let my = ay + js_round(((by - ay) as f64) * (0.3 + r.next() * 0.4)) as i32;
        out.r[0] = [ax, ay, ax, my];
        out.r[1] = [ax, my, bx, my];
        out.r[2] = [bx, my, bx, by];
    }
    out.n = 3;
    out
}

// The runs of connector A -> B. With the mountain layer on, a connector that comes within ROAD_MARGIN of a massif's foot is dropped
// (relief.rs: the road grid is dense enough that a road would otherwise have to climb every range; the hubs stay).
pub fn connector(seed: &Seed, ax: i32, ay: i32, bx: i32, by: i32, horizontal: bool) -> Runs {
    off_ranges(seed, connector_raw(seed, ax, ay, bx, by, horizontal))
}

// The runs, or none of them when one is too close to a massif.
fn off_ranges(seed: &Seed, out: Runs) -> Runs {
    if seed.island > 0 {
        for q in 0..out.n {
            let rr = out.r[q];
            if !crate::island::run_on_land(seed, (rr[0] as f64) * OMT_F, (rr[1] as f64) * OMT_F, (rr[2] as f64) * OMT_F, (rr[3] as f64) * OMT_F, crate::island::BEACH + 500.0) {
                return Runs { n: 0, r: [[0i32; 4]; 3] };
            }
        }
    }
    if seed.relief {
        for q in 0..out.n {
            let rr = out.r[q];
            if run_near(seed, (rr[0] as f64) * OMT_F, (rr[1] as f64) * OMT_F, (rr[2] as f64) * OMT_F, (rr[3] as f64) * OMT_F, ROAD_MARGIN) {
                return Runs { n: 0, r: [[0i32; 4]; 3] };
            }
        }
    }
    out
}

// Does any of the runs come into the window from (x0, y0), or within a cell of it?
fn runs_reach(runs: &Runs, x0: i32, y0: i32) -> bool {
    for q in 0..runs.n {
        let r = runs.r[q];
        if r[0].max(r[2]) >= x0 - 1 && r[0].min(r[2]) <= x0 + WN && r[1].max(r[3]) >= y0 - 1 && r[1].min(r[3]) <= y0 + WN {
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------- the lattice window

pub const KIND_NONE: u8 = 0;
pub const KIND_STREET: u8 = 1;
pub const KIND_CONN: u8 = 2;

pub const WN: i32 = 15; // cells per side of a window (13 usable + a border of 1 for lot fronts)
pub const MAXSEG: usize = 450;

// Road kinds of the WN x WN lattice cells from (x0, y0), and the road segments between adjacent road cells.
#[derive(Clone, Copy)]
pub struct Lattice {
    pub x0: i32,
    pub y0: i32,
    pub kind: [u8; 225],
    pub nseg: usize,
    pub seg: [[i32; 4]; 450],
    pub nvirt: usize,
    pub virt: [[i32; 3]; 16], // organic towns: [x, y, d]: the cell (x, y) is a road end whose road goes on in direction d (to a cell the lattice dropped)
}

impl Lattice {
    pub fn empty() -> Lattice {
        Lattice { x0: 0, y0: 0, kind: [0u8; 225], nseg: 0, seg: [[0i32; 4]; 450], nvirt: 0, virt: [[0i32; 3]; 16] }
    }
    // Kind of cell (x, y), 0 outside the window.
    pub fn at(&self, x: i32, y: i32) -> u8 {
        let gx = x - self.x0;
        let gy = y - self.y0;
        if gx < 0 || gy < 0 || gx >= WN || gy >= WN {
            return 0;
        }
        self.kind[(gy * WN + gx) as usize]
    }
    fn add_virt(&mut self, x: i32, y: i32, d: i32) {
        for i in 0..self.nvirt {
            if self.virt[i][0] == x && self.virt[i][1] == y && self.virt[i][2] == d {
                return;
            }
        }
        if self.nvirt < 16 {
            self.virt[self.nvirt] = [x, y, d];
            self.nvirt += 1;
        }
    }
    // Is there a road end at (x, y) whose road goes on, in direction d, into a dropped cell?
    pub fn virt_at(&self, x: i32, y: i32, d: i32) -> bool {
        for i in 0..self.nvirt {
            if self.virt[i][0] == x && self.virt[i][1] == y && self.virt[i][2] == d {
                return true;
            }
        }
        false
    }
    fn set_conn(&mut self, x: i32, y: i32, k: u8) {
        let gx = x - self.x0;
        let gy = y - self.y0;
        if gx < 0 || gy < 0 || gx >= WN || gy >= WN {
            return;
        }
        let i = (gy * WN + gx) as usize;
        if self.kind[i] == 0 {
            self.kind[i] = k;
        }
    }
}

pub fn iabs(v: i32) -> i32 {
    if v < 0 {
        return -v;
    }
    v
}

fn sign(v: i32) -> i32 {
    if v > 0 {
        return 1;
    }
    if v < 0 {
        return -1;
    }
    0
}

// Builds the window whose lower-left cell is (x0, y0): the roads that are there. An island with a network of its own (isleroads.rs) has none
// of the lattice's; what was placed by them before it was laid asks `lattice_of`.
pub fn build_lattice(seed: &Seed, cache: &mut TownCache, x0: i32, y0: i32) -> Lattice {
    if seed.laid() {
        let mut none = Lattice::empty();
        none.x0 = x0;
        none.y0 = y0;
        return none;
    }
    let organic = cache.organic;
    lattice_of(seed, cache, organic, x0, y0)
}

// build_lattice with grid towns or with organic ones, whatever the cache's world has.
pub fn lattice_of(seed: &Seed, cache: &mut TownCache, organic: bool, x0: i32, y0: i32) -> Lattice {
    let mut lat = Lattice::empty();
    lat.x0 = x0;
    lat.y0 = y0;
    // street cells: the town grids of the (at most 2 x 2) regions the window touches
    let rx0 = region_of(x0);
    let rx1 = region_of(x0 + WN - 1);
    let ry0 = region_of(y0);
    let ry1 = region_of(y0 + WN - 1);
    for ry in ry0..(ry1 + 1) {
        for rx in rx0..(rx1 + 1) {
            // an organic town has no lattice streets
            if organic || !cache.town(seed, rx, ry).ok {
                continue;
            }
            let s = cache.slot(seed, rx, ry);
            for gy in 0..WN {
                for gx in 0..WN {
                    let x = x0 + gx;
                    let y = y0 + gy;
                    if region_of(x) == rx && region_of(y) == ry && cache.grids[s].has(x, y) {
                        lat.kind[(gy * WN + gx) as usize] = KIND_STREET;
                    }
                }
            }
        }
    }
    let mut towns = [Town::none(0, 0); 4];
    for ry in ry0..(ry1 + 1) {
        for rx in rx0..(rx1 + 1) {
            towns[((ry - ry0) * 2 + (rx - rx0)) as usize] = cache.town(seed, rx, ry);
        }
    }
    // connectors of every region pair that can reach the window (hubs lie inside their regions)
    for ty in (ry0 - 1)..(ry1 + 1) {
        for tx in (rx0 - 1)..(rx1 + 1) {
            for pass in 0..2 {
                let runs = cache.runs_to(seed, tx, ty, pass, x0, y0);
                for ri in 0..runs.n {
                    let rr = runs.r[ri];
                    let sx = sign(rr[2] - rr[0]);
                    let sy = sign(rr[3] - rr[1]);
                    let mut x = rr[0];
                    let mut y = rr[1];
                    let mut px = x;
                    let mut py = y;
                    loop {
                        mark_conn(&towns, rx0, ry0, organic, &mut lat, x, y);
                        if organic && (x != px || y != py) {
                            // a road end at the edge of an organic town: the cell on the other side is dropped
                            let a = org_inside(&towns, rx0, ry0, px, py);
                            let b = org_inside(&towns, rx0, ry0, x, y);
                            if a && !b {
                                lat.add_virt(x, y, dir_of(px - x, py - y));
                            } else if b && !a {
                                lat.add_virt(px, py, dir_of(x - px, y - py));
                            }
                        }
                        px = x;
                        py = y;
                        if x == rr[2] && y == rr[3] {
                            break;
                        }
                        x += sx;
                        y += sy;
                    }
                }
            }
        }
    }
    // segments between adjacent road cells
    for gy in 0..WN {
        for gx in 0..WN {
            if lat.kind[(gy * WN + gx) as usize] == 0 {
                continue;
            }
            if gx + 1 < WN && lat.kind[(gy * WN + gx + 1) as usize] != 0 && lat.nseg < MAXSEG {
                lat.seg[lat.nseg] = [x0 + gx, y0 + gy, x0 + gx + 1, y0 + gy];
                lat.nseg += 1;
            }
            if gy + 1 < WN && lat.kind[((gy + 1) * WN + gx) as usize] != 0 && lat.nseg < MAXSEG {
                lat.seg[lat.nseg] = [x0 + gx, y0 + gy, x0 + gx, y0 + gy + 1];
                lat.nseg += 1;
            }
        }
    }
    lat
}

// A connector cell is a street inside its region's town footprint, else a country road (roadCells in town-roads.js).
// Is the lattice cell (x, y) within the radius of an organic town (whose region it is in)? Such cells carry no lattice road.
fn org_inside(towns: &[Town; 4], rx0: i32, ry0: i32, x: i32, y: i32) -> bool {
    let tr = region_of(x) - rx0;
    let tc = region_of(y) - ry0;
    if tr < 0 || tr >= 2 || tc < 0 || tc >= 2 {
        return false;
    }
    let t = towns[(tc * 2 + tr) as usize];
    if !t.ok {
        return false;
    }
    let dx = ((x - t.cx) as f64) * OMT_F;
    let dy = ((y - t.cy) as f64) * OMT_F;
    let r = organic_radius(&t);
    dx * dx + dy * dy < r * r
}

// The direction index (0 N, 1 E, 2 S, 3 W) of a lattice step.
fn dir_of(sx: i32, sy: i32) -> i32 {
    for d in 0..4 {
        if dir_x(d) == sx && dir_y(d) == sy {
            return d;
        }
    }
    0
}

fn mark_conn(towns: &[Town; 4], rx0: i32, ry0: i32, organic: bool, lat: &mut Lattice, x: i32, y: i32) {
    let gx = x - lat.x0;
    let gy = y - lat.y0;
    if gx < 0 || gy < 0 || gx >= WN || gy >= WN {
        return;
    }
    if lat.kind[(gy * WN + gx) as usize] != 0 {
        return;
    }
    let tr = region_of(x) - rx0;
    let tc = region_of(y) - ry0;
    let mut k = KIND_CONN;
    let mut t = Town::none(0, 0);
    if tr >= 0 && tr < 2 && tc >= 0 && tc < 2 {
        t = towns[(tc * 2 + tr) as usize];
    }
    if t.ok {
        let dx = iabs(x - t.cx);
        let dy = iabs(y - t.cy);
        let m = if dx > dy { dx } else { dy };
        if organic {
            // the road ends at the town's circle (the stub and the gate come from organic.rs); outside it is a country road
            if org_inside(towns, rx0, ry0, x, y) {
                return;
            }
        } else if (m as f64) <= (t.size as f64) + FOOTPRINT_EXTRA {
            k = KIND_STREET;
        }
    }
    lat.set_conn(x, y, k);
}

// ---------------------------------------------------------------- lots

pub const COUNTRY_LOT_CHANCE: f64 = 0.05;
pub const DESERT_LOT_CHANCE: f64 = 0.025;

// A building lot: lattice cell (x, y), front direction (0 N, 1 E, 2 S, 3 W), town lot or rural.
#[derive(Clone, Copy)]
pub struct Lot {
    pub civic: u8,
    pub ok: bool,
    pub x: i32,
    pub y: i32,
    pub front: i32,
    pub town: bool,
}

// The lot of lattice cell (lx, ly) (buildingLots): a non-road cell beside a road, kept with a seeded roll.
pub fn lot_at(seed: &Seed, lat: &Lattice, lx: i32, ly: i32) -> Lot {
    let none = Lot { civic: 0, ok: false, x: lx, y: ly, front: 0, town: false };
    if lat.at(lx, ly) != 0 {
        return none;
    }
    let mut fronts = [0i32; 4];
    let mut nf = 0usize;
    let mut town = false;
    for e in 0..4 {
        let k = lat.at(lx + dir_x(e), ly + dir_y(e));
        if k != 0 {
            fronts[nf] = e;
            nf += 1;
            if k == KIND_STREET {
                town = true;
            }
        }
    }
    if nf == 0 {
        return none;
    }
    let mut key = seed.key();
    key.word("lot");
    key.int(lx as i64);
    key.int(ly as i64);
    let mut r = MixRng::from_key(&key);
    let chance = if town {
        0.75
    } else {
        COUNTRY_LOT_CHANCE + (DESERT_LOT_CHANCE - COUNTRY_LOT_CHANCE) * biome_weights(seed, (lx * OMT) as f64, (ly * OMT) as f64).desert
    };
    if r.next() >= chance {
        return none;
    }
    let pick = (r.next() * (nf as f64)).floor() as usize;
    Lot { civic: 0, ok: true, x: lx, y: ly, front: fronts[pick], town: town }
}
