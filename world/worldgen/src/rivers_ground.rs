// worldgen::rivers_ground - what the river network reads of the world, cell by cell, as rivers.js reads it from town-roads.js,
// civic.js and biomes.js: the road cells of the lattice, the town footprints, the civic reservations and the lake at the spawn.
// Exactly the original's world: grid towns (not organic), no mountain layer, no airfields. Where our world differs
// (FANG_ORGANIC, FANG_RELIEF) the difference is for the design (docs/design/rivers.md), not for this port.

use crate::civicplan::{civic_plan, CivicPlan, Grid, CONN_CELL, STREET_CELL};
use crate::hash::Seed;
use crate::keymap::KeyMap;
use crate::roads::{build_town, connector, hub, iabs, region_of, town_at, Town, TownGrid, TOWN_REGION};

const OMT: f64 = 960.0;
const SIDE: i32 = 40; // TOWN_REGION
const ROAD_BIT: u8 = 1;
const REMOVED_BIT: u8 = 2;
const RESERVED_BIT: u8 = 4;

// The lake the game guarantees beside the spawn (spawnZonesFor(seed).lake of biomes.js).
#[derive(Clone, Copy)]
pub struct SpawnLake {
    pub rx: i32,
    pub ry: i32,
    pub x: f64,
    pub y: f64,
    pub r: f64,
}

// Sets a bit on cell (i, j) in the 40 x 40 of region (tx, ty), if it is one of them.
fn mark(m: &mut Vec<u8>, tx: i32, ty: i32, i: i32, j: i32, bit: u8) {
    let x = i - low(tx);
    let y = j - low(ty);
    if x >= 0 && y >= 0 && x < SIDE && y < SIDE {
        m[(y * SIDE + x) as usize] |= bit;
    }
}

pub struct Ground {
    pub seed: Seed,
    town_at_key: KeyMap,
    towns: Vec<Town>,
    road_at: KeyMap,
    roads: Vec<Vec<u8>>, // per town region, 40 x 40: ROAD_BIT
    civic_at: KeyMap,
    civic: Vec<Vec<u8>>, // per town region, 40 x 40: REMOVED_BIT, RESERVED_BIT
}

fn key2(a: i32, b: i32) -> u64 {
    (((a + 32768) as u64) << 16) | ((b + 32768) as u64)
}

// The first lattice cell of town region t.
fn low(t: i32) -> i32 {
    t * TOWN_REGION - TOWN_REGION / 2
}

impl Ground {
    pub fn new(seed: &Seed) -> Ground {
        let mut s = *seed;
        s.relief = false;
        Ground { seed: s, town_at_key: KeyMap::new(), towns: Vec::new(), road_at: KeyMap::new(), roads: Vec::new(), civic_at: KeyMap::new(), civic: Vec::new() }
    }

    pub fn town(&mut self, tx: i32, ty: i32) -> Town {
        let key = key2(tx, ty);
        if let Some(i) = self.town_at_key.get(key) {
            return self.towns[i as usize];
        }
        let t = town_at(&self.seed, tx, ty);
        self.town_at_key.set(key, self.towns.len() as u32);
        self.towns.push(t);
        t
    }

    // inTownFootprint(seed, x, y)
    pub fn in_footprint(&mut self, i: i32, j: i32) -> bool {
        let t = self.town(region_of(i), region_of(j));
        if !t.ok {
            return false;
        }
        let dx = iabs(i - t.cx);
        let dy = iabs(j - t.cy);
        ((if dx > dy { dx } else { dy }) as f64) <= (t.size as f64) + 2.5
    }

    // roadCells(seed, tx, ty, tx, ty) as three sets over one rectangle: all the cells (with their kind), the streets of the town of
    // region (tx, ty) alone, and the connector cells.
    fn road_window(&mut self, tx: i32, ty: i32) -> (Grid, Grid, Grid) {
        let x0 = low(tx - 1) - 2;
        let y0 = low(ty - 1) - 2;
        let n = 4 * SIDE + 4;
        let mut cells = Grid::new(x0, y0, n, n);
        let mut own = Grid::new(x0, y0, n, n);
        let mut conn = Grid::new(x0, y0, n, n);
        for y in (ty - 1)..(ty + 2) {
            for x in (tx - 1)..(tx + 2) {
                let t = self.town(x, y);
                if !t.ok {
                    continue;
                }
                let g: TownGrid = build_town(&self.seed, &t);
                for j in low(y)..(low(y) + SIDE) {
                    for i in low(x)..(low(x) + SIDE) {
                        if g.has(i, j) {
                            cells.set(i, j, STREET_CELL);
                            if x == tx && y == ty {
                                own.set(i, j, STREET_CELL);
                            }
                        }
                    }
                }
            }
        }
        for y in (ty - 1)..(ty + 2) {
            for x in (tx - 1)..(tx + 2) {
                let a = hub(&self.seed, x, y);
                let e = hub(&self.seed, x + 1, y);
                let s = hub(&self.seed, x, y + 1);
                for pass in 0..2 {
                    let runs = if pass == 0 { connector(&self.seed, a.0, a.1, e.0, e.1, true) } else { connector(&self.seed, a.0, a.1, s.0, s.1, false) };
                    for r in 0..runs.n {
                        let rr = runs.r[r];
                        let sx = if rr[2] > rr[0] { 1 } else if rr[2] < rr[0] { -1 } else { 0 };
                        let sy = if rr[3] > rr[1] { 1 } else if rr[3] < rr[1] { -1 } else { 0 };
                        let mut i = rr[0];
                        let mut j = rr[1];
                        loop {
                            conn.set(i, j, CONN_CELL);
                            if !cells.has(i, j) {
                                let kind = if self.in_footprint(i, j) { STREET_CELL } else { CONN_CELL };
                                cells.set(i, j, kind);
                            }
                            if i == rr[2] && j == rr[3] {
                                break;
                            }
                            i += sx;
                            j += sy;
                        }
                    }
                }
            }
        }
        (cells, own, conn)
    }

    fn road_region(&mut self, tx: i32, ty: i32) -> usize {
        let key = key2(tx, ty);
        if let Some(i) = self.road_at.get(key) {
            return i as usize;
        }
        let (cells, _, _) = self.road_window(tx, ty);
        let mut m = vec![0u8; (SIDE * SIDE) as usize];
        for j in 0..SIDE {
            for i in 0..SIDE {
                if cells.has(low(tx) + i, low(ty) + j) {
                    m[(j * SIDE + i) as usize] = ROAD_BIT;
                }
            }
        }
        self.road_at.set(key, self.roads.len() as u32);
        self.roads.push(m);
        self.roads.len() - 1
    }

    pub fn civic_of(&mut self, tx: i32, ty: i32) -> CivicPlan {
        let t = self.town(tx, ty);
        if !t.ok {
            return CivicPlan { removed: Vec::new(), lots: Vec::new() };
        }
        let (mut cells, mut own, conn) = self.road_window(tx, ty);
        civic_plan(&self.seed, &t, &mut cells, &mut own, &conn)
    }

    fn civic_region(&mut self, tx: i32, ty: i32) -> usize {
        let key = key2(tx, ty);
        if let Some(i) = self.civic_at.get(key) {
            return i as usize;
        }
        let plan = self.civic_of(tx, ty);
        let mut m = vec![0u8; (SIDE * SIDE) as usize];
        for q in 0..plan.removed.len() {
            let (i, j) = plan.removed[q];
            mark(&mut m, tx, ty, i, j, REMOVED_BIT | RESERVED_BIT);
        }
        for q in 0..plan.lots.len() {
            let l = plan.lots[q];
            let ex = if l.wide_x { 1 } else { 0 };
            let ey = if l.wide_y { 1 } else { 0 };
            for i in (l.i - ex)..(l.i + ex + 1) {
                for j in (l.j - ey)..(l.j + ey + 1) {
                    mark(&mut m, tx, ty, i, j, RESERVED_BIT);
                }
            }
        }
        self.civic_at.set(key, self.civic.len() as u32);
        self.civic.push(m);
        self.civic.len() - 1
    }

    fn civic_bit(&mut self, i: i32, j: i32, bit: u8) -> bool {
        let tx = region_of(i);
        let ty = region_of(j);
        let m = self.civic_region(tx, ty);
        self.civic[m][((j - low(ty)) * SIDE + (i - low(tx))) as usize] & bit != 0
    }

    // A road cell of the lattice; the street cells a civic plan removes are none.
    pub fn is_road(&mut self, i: i32, j: i32) -> bool {
        let tx = region_of(i);
        let ty = region_of(j);
        let m = self.road_region(tx, ty);
        if self.roads[m][((j - low(ty)) * SIDE + (i - low(tx))) as usize] == 0 {
            return false;
        }
        !(self.in_footprint(i, j) && self.civic_bit(i, j, REMOVED_BIT))
    }

    // A cell of a civic reservation, which no river crosses.
    pub fn is_civic(&mut self, i: i32, j: i32) -> bool {
        self.in_footprint(i, j) && self.civic_bit(i, j, RESERVED_BIT)
    }

    // spawnZonesFor(seed).lake: on a 250-unit grid over the four regions round the spawn, the disc nearest the spawn that keeps 420
    // from every road centreline. The roads are those of roadsForChunk: a segment counts in the chunk that holds its middle.
    pub fn spawn_lake(&mut self) -> Option<SpawnLake> {
        let (mut cells, _, _) = self.road_window(0, 0);
        let plan = self.civic_of(0, 0);
        for q in 0..plan.removed.len() {
            let (i, j) = plan.removed[q];
            cells.set(i, j, 0);
        }
        let mut segs: Vec<[f64; 4]> = Vec::new();
        for j in -16..17 {
            for i in -16..17 {
                if !cells.has(i, j) {
                    continue;
                }
                for d in 0..2 {
                    let dx = if d == 0 { 1 } else { 0 };
                    let dy = 1 - dx;
                    if cells.has(i + dx, j + dy) {
                        segs.push([(i as f64) * OMT, (j as f64) * OMT, ((i + dx) as f64) * OMT, ((j + dy) as f64) * OMT]);
                    }
                }
            }
        }
        let region = 8000.0;
        let mut lake: Option<SpawnLake> = None;
        let mut shore = 0.0;
        let spawn_regions = [(0, 0), (-1, 0), (0, -1), (-1, -1)];
        let radii = [1800.0, 1500.0, 1200.0, 1000.0];
        for s in 0..4 {
            let (rx, ry) = spawn_regions[s];
            for q in 0..4 {
                let r: f64 = radii[q];
                let mut gy = r;
                while gy <= region - r {
                    let mut gx = r;
                    while gx <= region - r {
                        let x = (rx as f64) * region + gx;
                        let y = (ry as f64) * region + gy;
                        let d = crate::organic_rng::js_hypot(x, y);
                        if !(d <= r + 3500.0 || (lake.is_some() && d - r >= shore)) {
                            let reach = r + 420.0;
                            if road_distance_over(&segs, x, y, reach) {
                                lake = Some(SpawnLake { rx: rx, ry: ry, x: x, y: y, r: r });
                                shore = d - r;
                            }
                        }
                        gx += 250.0;
                    }
                    gy += 250.0;
                }
            }
        }
        lake
    }
}

// distanceToRoad(roadsNear(x, y, reach), x, y) > reach
fn road_distance_over(segs: &Vec<[f64; 4]>, x: f64, y: f64, reach: f64) -> bool {
    let x0 = ((x - reach) / 1000.0).floor() * 1000.0;
    let x1 = (((x + reach) / 1000.0).floor() + 1.0) * 1000.0;
    let y0 = ((y - reach) / 1000.0).floor() * 1000.0;
    let y1 = (((y + reach) / 1000.0).floor() + 1.0) * 1000.0;
    let mut best = f64::INFINITY;
    for q in 0..segs.len() {
        let s = segs[q];
        let mx = (s[0] + s[2]) / 2.0;
        let my = (s[1] + s[3]) / 2.0;
        if !(x0 <= mx && mx < x1 && y0 <= my && my < y1) {
            continue;
        }
        let vx = s[2] - s[0];
        let vy = s[3] - s[1];
        let l2 = vx * vx + vy * vy;
        let mut t = if l2 == 0.0 { 0.0 } else { ((x - s[0]) * vx + (y - s[1]) * vy) / l2 };
        if t > 1.0 {
            t = 1.0;
        }
        if !(t > 0.0) {
            t = 0.0;
        }
        let dx = x - (s[0] + t * vx);
        let dy = y - (s[1] + t * vy);
        let d2 = dx * dx + dy * dy;
        if d2 < best {
            best = d2;
        }
    }
    best.sqrt() > reach
}
