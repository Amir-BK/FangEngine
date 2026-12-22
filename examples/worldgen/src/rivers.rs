// worldgen::rivers - the river network of the game (public/rivers.js, HYD-3 to HYD-8b of ZombieGame/roadmap/hydrology.md): the second
// pass, WATER_GAME, "on paper". Pure functions of the seed; nothing in our world reads it yet (docs/design/rivers.md says how it could).
//
//   nodes       one per 8,000-unit region, jittered by up to 3,000, snapped to the 960 road lattice; a node in a town that is not a
//               river town is lost; a node on a road cell moves to the nearest free cell of its region; a node in the sea is the sea
//   graph       a node links to its 4 orthogonal neighbours and, in each square of four nodes, to one diagonal
//   potential   drain(x, y): a long noise, 0..400, times a ramp that falls to 0 over the 30,000 before the coast
//   flow        a node flows to its lowest linked neighbour that is lower and reachable by a path no conflict rule refuses
//   size        the class from the longest chain of reaches upstream (looked up 8 nodes back), and from what joins on the way
//   path        one cheapest-path search per downstream node over a box of 37 x 37 cells
//   centreline  per cell, from (cell, cell before, cell after): a quadratic B-spline with a seeded meander
//   levels      from the bare land (the potential and two waves), never rising downstream
//   lakes       at tree ends, and in hollows of the two waves along a reach; a stream out of the spawn lake and a brook into it
//
// This file holds the nodes, the graph, the paths, flows and reaches; rivers_levels.rs the levels and lakes; rivers_query.rs the
// finished pieces of a region and the point queries river_at and river_near. rivers_ground.rs is what the network reads of the world,
// coast.rs and opensimplex.rs the two fields under it.
//
// Every operation on a number is the same IEEE operation in the same order as the JavaScript; hypot, sin, cos and round are the V8
// ones (organic_rng.rs). tools/check-rivers.sh compares the two, value by value. Not ported: the first pass (WATER), which only the
// original's tests use; the measures; the warm-up in pieces (warmJob, see docs/design/rivers.md). Everything a Rivers works out is
// kept for as long as it lives: there is no bound on the memory yet.

use crate::coast::Coast;
use crate::hash::{mix, Seed};
use crate::keymap::{KeyFloats, KeyMap};
use crate::opensimplex::Simplex;
use crate::organic_rng::{js_hypot, js_round};
use crate::rivers_ground::{Ground, SpawnLake};
use crate::rivers_levels::{EndLake, Profile, RiverLake, SpawnBrook, SpawnStream};
use crate::rivers_query::RegionData;
use crate::roads::region_of;

pub const OMT: f64 = 960.0;
pub const REGION: f64 = 8000.0;

// Water classes, in their order of size.
pub const DRY: u8 = 0;
pub const BROOK: u8 = 1;
pub const STREAM: u8 = 2;
pub const RIVER: u8 = 3;
pub const WIDE: u8 = 4;

pub const WIDTH: [f64; 5] = [0.0, 50.0, 100.0, 280.0, 520.0];
pub const MEANDER: [f64; 5] = [300.0, 300.0, 300.0, 220.0, 100.0];
pub const VALLEY_HALF: [f64; 5] = [150.0, 250.0, 400.0, 900.0, 1200.0]; // river_at answers within this of the centreline
pub const CUT: [f64; 5] = [15.0, 20.0, 30.0, 60.0, 60.0]; // a reach's level stands this far below the bare land
pub const RIVER_MARGIN: [f64; 5] = [0.0, f64::INFINITY, f64::INFINITY, 50.0, 40.0]; // shallow margin inside each edge
pub const CROSS_DRY: f64 = 330.0; // on a road cell (the causeway) there is no water within this of the road's centreline

pub const DRAIN_MAX: f64 = 400.0;
pub const COAST_RAMP: f64 = 30000.0;
pub const NODE_JITTER: f64 = 3000.0;
pub const CHAIN_CAP: i32 = 8;
pub const SAMPLES: usize = 12;
pub const PTS: usize = 26; // 13 points, x and y
pub const SPAWN_RIVER_KEEP: f64 = 1700.0;
pub const COST_WAVELENGTH: f64 = 5000.0;
pub const BOX: i32 = 18;
pub const PATH_REGIONS: i32 = 2;
pub const FLOW_PERIOD: f64 = 1920.0;

// WATER_GAME
pub const CHAIN_FOR_STREAM: i32 = 1;
pub const WAVELENGTH: f64 = 120000.0;
pub const BEND: f64 = 3.0;
pub const BROOK_SHARE: f64 = 0.5;
pub const WAVE_AMP: [f64; 2] = [105.0, 26.0];
pub const WAVE_LENGTH: [f64; 2] = [14000.0, 4200.0];
pub const WAVE_SALT: [u32; 2] = [21, 22];
pub const HOLLOW: f64 = 0.17;
pub const WIDE_CHAIN: i32 = 6;
pub const TOWN_COST: [f64; 2] = [1.5, 8.0];
pub const RIVER_TOWNS: f64 = 0.5;
pub const CLIMB: f64 = 1.0;

pub const SPAWN_CHAIN: i32 = 1;
pub const SPAWN_REACH: i32 = 3;

const BW: i32 = 2 * BOX + 1;
const SQ2: f64 = 1.4142135623730951;
const N8X: [i32; 8] = [1, -1, 0, 0, 1, 1, -1, -1];
const N8Y: [i32; 8] = [0, 0, 1, -1, 1, -1, 1, -1];

pub fn class_name(c: u8) -> &'static str {
    if c == BROOK {
        "brook"
    } else if c == STREAM {
        "stream"
    } else if c == RIVER {
        "river"
    } else if c == WIDE {
        "wide"
    } else {
        "dry"
    }
}

pub fn class_of_chain(chain: i32) -> u8 {
    if chain < CHAIN_FOR_STREAM {
        DRY
    } else if chain == CHAIN_FOR_STREAM {
        STREAM
    } else if chain < WIDE_CHAIN {
        RIVER
    } else {
        WIDE
    }
}

// Math.max and Math.min of two numbers that are never NaN.
pub fn max2(a: f64, b: f64) -> f64 {
    if a > b { a } else { b }
}
pub fn min2(a: f64, b: f64) -> f64 {
    if a < b { a } else { b }
}

// The numeric key of a lattice cell and of a region (ck and rk of rivers.js).
pub fn ck(i: i32, j: i32) -> u64 {
    (((i as i64) + 32768) * 65536 + ((j as i64) + 32768)) as u64
}
pub fn rk(rx: i32, ry: i32) -> u64 {
    ck(rx, ry)
}

#[derive(Clone, Copy)]
pub struct Node {
    pub rx: i32,
    pub ry: i32,
    pub i: i32,
    pub j: i32,
    pub x: f64,
    pub y: f64,
    pub ramp: f64,
    pub p: f64, // the potential; -1 in the sea
    pub sea: bool,
    pub town: bool,
    pub road: bool,
    pub lost: bool,
    pub moved: bool,
}

// One cheapest-path tree, over the box round its root.
pub struct Tree {
    pub oi: i32,
    pub oj: i32,
    pub par: Vec<i32>,
    pub start: usize,
}

// The cells of a path (upstream first), and the set the conflict rules compare: the cells, and -1 - the key of a 2 x 2 block for every
// diagonal step.
pub struct Path {
    pub cells: Vec<(i32, i32)>,
    pub crossings: i32,
    pub set: Vec<i64>,
}

#[derive(Clone, Copy)]
pub struct Flow {
    pub rx: i32,
    pub ry: i32,
    pub path: usize,
}

#[derive(Clone)]
pub struct Join {
    pub cells: Vec<(i32, i32)>,
    pub after: Option<(i32, i32)>,
    pub at: usize,
    pub on_node: bool,
    pub block: bool,
}

#[derive(Clone, Copy)]
pub struct Arrival {
    pub spawn: bool,
    pub rx: i32,
    pub ry: i32,
    pub at: usize,
    pub chain: i32,
}

// What a tree end wants to be (endKind).
#[derive(Clone, Copy)]
pub struct End {
    pub x: f64,
    pub y: f64,
    pub kind: u8, // 0 pond, 1 small, 2 lake, 3 great
    pub radius: f64,
    pub inflows: i32,
    pub widest: u8,
    pub chain: i32,
}

// The reach of a region: the river that leaves its node. No cells: the node is lost, in the sea, or a tree end.
#[derive(Clone)]
pub struct Reach {
    pub rx: i32,
    pub ry: i32,
    pub node: Node,
    pub end: Option<End>,
    pub cells: Vec<(i32, i32)>,
    pub to: (i32, i32),
    pub to_sea: bool,
    pub after: Option<(i32, i32)>,
    pub join_at: usize,
    pub join_block: bool,
    pub join_on_node: bool,
    pub arrive: usize,
    pub arrivals: Vec<Arrival>,
    pub crossings: i32,
    pub chain: i32,
    pub cls: u8,
    pub cls_at: Vec<u8>,
    pub full_length: usize,
}

pub struct Rivers {
    pub ground: Ground,
    pub coast: Coast,
    pub sh: u32,
    pub drain_noise: Simplex,
    pub wave_noise: [Simplex; 2],
    pub cost_noise: Simplex,
    spawn_lake_known: bool,
    spawn_lake_value: Option<SpawnLake>,
    node_at: KeyMap,
    nodes: Vec<Node>,
    factors: KeyFloats,
    bare_cells: KeyFloats,
    town_fs: KeyFloats,
    tree_at: KeyMap,
    pub trees: Vec<Tree>,
    path_at: KeyMap, // 0: no path; else index + 1
    pub paths: Vec<Path>,
    lower_memo: KeyMap,
    flow_at: KeyMap,
    flows: Vec<Option<Flow>>,
    chain_memo: KeyMap,
    join_at: KeyMap,
    joins: Vec<Option<Join>>,
    reach_at: KeyMap,
    pub reaches: Vec<Reach>,
    // rivers_levels.rs
    pub profile_at: KeyMap,
    pub profiles: Vec<Profile>,
    pub min_memo: KeyFloats,
    pub own_memo: KeyFloats,
    pub level_memo: KeyFloats,
    pub reach_level_at: KeyMap,
    pub merge_at: KeyMap,
    pub base_at: KeyMap,
    pub levels: Vec<Vec<[f64; 13]>>,
    pub end_lake_at: KeyMap,
    pub end_lakes: Vec<Option<EndLake>>,
    pub hollow_memo: KeyFloats,
    pub river_lake_at: KeyMap,
    pub river_lakes: Vec<Option<RiverLake>>,
    pub lakes_in_at: KeyMap,
    pub lakes_in: Vec<Option<RiverLake>>,
    pub spawn_stream_state: u8, // 0 not asked, 1 being made, 2 known
    pub spawn_stream_value: Option<SpawnStream>,
    pub spawn_min_value: Option<f64>,
    pub spawn_levels_value: Vec<[f64; 13]>,
    pub spawn_lake_level_value: Option<f64>,
    pub brook_state: u8,
    pub brook_value: Option<SpawnBrook>,
    pub brook_levels_value: Vec<[f64; 13]>,
    // rivers_query.rs
    pub region_at: KeyMap,
    pub regions: Vec<RegionData>,
    pub arc_at: KeyMap,
    pub arcs: Vec<(Vec<f64>, Vec<f64>)>,
}

impl Rivers {
    // The network of a seed. The mountain layer of the seed is ignored: the original has none.
    pub fn new(seed: &Seed) -> Rivers {
        let sh = seed.sh;
        let noise = |add: u32, wave: f64| -> Simplex { Simplex::new(sh.wrapping_add(add) as i32, 1.0 / wave) };
        Rivers {
            ground: Ground::new(seed),
            coast: Coast::new(sh),
            sh: sh,
            drain_noise: noise(77, WAVELENGTH),
            wave_noise: [noise(WAVE_SALT[0], WAVE_LENGTH[0]), noise(WAVE_SALT[1], WAVE_LENGTH[1])],
            cost_noise: noise(991, COST_WAVELENGTH),
            spawn_lake_known: false,
            spawn_lake_value: None,
            node_at: KeyMap::new(),
            nodes: Vec::new(),
            factors: KeyFloats::new(),
            bare_cells: KeyFloats::new(),
            town_fs: KeyFloats::new(),
            tree_at: KeyMap::new(),
            trees: Vec::new(),
            path_at: KeyMap::new(),
            paths: Vec::new(),
            lower_memo: KeyMap::new(),
            flow_at: KeyMap::new(),
            flows: Vec::new(),
            chain_memo: KeyMap::new(),
            join_at: KeyMap::new(),
            joins: Vec::new(),
            reach_at: KeyMap::new(),
            reaches: Vec::new(),
            profile_at: KeyMap::new(),
            profiles: Vec::new(),
            min_memo: KeyFloats::new(),
            own_memo: KeyFloats::new(),
            level_memo: KeyFloats::new(),
            reach_level_at: KeyMap::new(),
            merge_at: KeyMap::new(),
            base_at: KeyMap::new(),
            levels: Vec::new(),
            end_lake_at: KeyMap::new(),
            end_lakes: Vec::new(),
            hollow_memo: KeyFloats::new(),
            river_lake_at: KeyMap::new(),
            river_lakes: Vec::new(),
            lakes_in_at: KeyMap::new(),
            lakes_in: Vec::new(),
            spawn_stream_state: 0,
            spawn_stream_value: None,
            spawn_min_value: None,
            spawn_levels_value: Vec::new(),
            spawn_lake_level_value: None,
            brook_state: 0,
            brook_value: None,
            brook_levels_value: Vec::new(),
            region_at: KeyMap::new(),
            regions: Vec::new(),
            arc_at: KeyMap::new(),
            arcs: Vec::new(),
        }
    }

    // rnd(salt, a, b): a and b are taken as their low 32 bits.
    pub fn rnd(&self, salt: u32, a: u32, b: u32) -> f64 {
        (mix(mix(mix(self.sh, salt), a), b) as f64) / 4294967296.0
    }

    pub fn spawn_lake(&mut self) -> Option<SpawnLake> {
        if !self.spawn_lake_known {
            self.spawn_lake_value = self.ground.spawn_lake();
            self.spawn_lake_known = true;
        }
        self.spawn_lake_value
    }

    // ---- the fields ----

    pub fn drain(&self, x: f64, y: f64) -> f64 {
        DRAIN_MAX * (1.0 + self.drain_noise.noise(x, y)) / 2.0
    }

    pub fn waves(&self, x: f64, y: f64) -> f64 {
        WAVE_AMP[0] * (1.0 + self.wave_noise[0].noise(x, y)) + WAVE_AMP[1] * (1.0 + self.wave_noise[1].noise(x, y))
    }

    // The bare land in its parts: [potential times the coast ramp, envelope toward the sea, the two waves].
    pub fn bare_parts(&mut self, x: f64, y: f64) -> [f64; 3] {
        let c = self.coast.distance(x, y);
        let land = max2(0.0, c);
        let ramp = min2(1.0, land / COAST_RAMP);
        let t = min2(1.0, land / 8000.0);
        [self.drain(x, y) * ramp, t * t * (3.0 - 2.0 * t), self.waves(x, y)]
    }

    pub fn bare(&mut self, x: f64, y: f64) -> f64 {
        let b = self.bare_parts(x, y);
        b[0] + b[1] * b[2]
    }

    // ---- what a cell is ----

    // the spawn town never is a river town (its lots are the start's houses and loot)
    pub fn river_town(&self, tx: i32, ty: i32) -> bool {
        !(tx == 0 && ty == 0) && self.rnd(17, tx as u32, ty as u32) < RIVER_TOWNS
    }

    fn town_factor(&mut self, i: i32, j: i32) -> f64 {
        if !self.ground.in_footprint(i, j) {
            return 1.0;
        }
        if self.river_town(region_of(i), region_of(j)) { TOWN_COST[0] } else { TOWN_COST[1] }
    }

    pub fn spawn_kept(&self, i: i32, j: i32) -> bool {
        js_hypot((i as f64) * OMT, (j as f64) * OMT) < SPAWN_RIVER_KEEP
    }

    pub fn in_spawn_lake(&mut self, i: i32, j: i32) -> bool {
        match self.spawn_lake() {
            Some(l) => js_hypot((i as f64) * OMT - l.x, (j as f64) * OMT - l.y) < l.r + OMT / 2.0,
            None => false,
        }
    }

    // arms as a bitmask N1 E2 S4 W8; a road cell joins every road cell next to it
    fn arms(&mut self, i: i32, j: i32) -> i32 {
        let n = if self.ground.is_road(i, j - 1) { 1 } else { 0 };
        let e = if self.ground.is_road(i + 1, j) { 2 } else { 0 };
        let s = if self.ground.is_road(i, j + 1) { 4 } else { 0 };
        let w = if self.ground.is_road(i - 1, j) { 8 } else { 0 };
        n | e | s | w
    }

    // ---- nodes and the graph ----

    pub fn node(&mut self, rx: i32, ry: i32) -> Node {
        let key = rk(rx, ry);
        if let Some(at) = self.node_at.get(key) {
            return self.nodes[at as usize];
        }
        let mut i = js_round((((rx as f64) + 0.5) * REGION + (self.rnd(11, rx as u32, ry as u32) - 0.5) * 2.0 * NODE_JITTER) / OMT) as i32;
        let mut j = js_round((((ry as f64) + 0.5) * REGION + (self.rnd(12, rx as u32, ry as u32) - 0.5) * 2.0 * NODE_JITTER) / OMT) as i32;
        let mut x = (i as f64) * OMT;
        let mut y = (j as f64) * OMT;
        let mut coast = self.coast.distance(x, y);
        let mut sea = coast < 0.0;
        // rivers may run through towns, so a node in a river town stands where it is; a node on a road cell or in the spawn keep moves to the
        // free lattice cell of its region (one cell in from the region's edge) nearest where it stood
        let mut town = !sea && self.ground.in_footprint(i, j) && !self.river_town(region_of(i), region_of(j));
        let mut road = !sea && !town && (self.ground.is_road(i, j) || self.spawn_kept(i, j) || self.in_spawn_lake(i, j) || self.ground.is_civic(i, j));
        let mut moved = false;
        if !town && road {
            let ci = i;
            let cj = j;
            let i0 = ((rx as f64) * REGION / OMT).ceil() as i32 + 1;
            let i1 = ((((rx + 1) as f64) * REGION - 1.0) / OMT).floor() as i32 - 1;
            let j0 = ((ry as f64) * REGION / OMT).ceil() as i32 + 1;
            let j1 = ((((ry + 1) as f64) * REGION - 1.0) / OMT).floor() as i32 - 1;
            let mut best: Option<(i32, i32, i32)> = None; // d, i, j
            for b in i0..(i1 + 1) {
                for c in j0..(j1 + 1) {
                    let d = (b - ci) * (b - ci) + (c - cj) * (c - cj);
                    if let Some((bd, bi, bj)) = best {
                        if d > bd || (d == bd && (b > bi || (b == bi && c > bj))) {
                            continue;
                        }
                    }
                    if self.ground.is_road(b, c) || self.spawn_kept(b, c) || self.in_spawn_lake(b, c) || self.ground.is_civic(b, c) || self.coast.distance((b as f64) * OMT, (c as f64) * OMT) < 0.0 {
                        continue;
                    }
                    best = Some((d, b, c));
                }
            }
            if let Some((_, bi, bj)) = best {
                i = bi;
                j = bj;
                x = (i as f64) * OMT;
                y = (j as f64) * OMT;
                coast = self.coast.distance(x, y);
                sea = false;
                town = false;
                road = false;
                moved = true;
            }
        }
        let ramp = min2(1.0, max2(0.0, coast) / COAST_RAMP);
        let p = if sea { -1.0 } else { self.drain(x, y) * ramp };
        let n = Node { rx: rx, ry: ry, i: i, j: j, x: x, y: y, ramp: ramp, p: p, sea: sea, town: town, road: road, lost: town || road, moved: moved };
        self.node_at.set(key, self.nodes.len() as u32);
        self.nodes.push(n);
        n
    }

    // The square whose top-left corner region is (sx, sy) has one diagonal: 0 joins (sx,sy)-(sx+1,sy+1), 1 joins (sx+1,sy)-(sx,sy+1).
    fn diag_of(&self, sx: i32, sy: i32) -> u32 {
        mix(mix(self.sh, 15), mix(sx as u32, sy as u32)) & 1
    }

    // Every region whose node is linked to that of (rx, ry).
    pub fn links(&self, rx: i32, ry: i32) -> Vec<(i32, i32)> {
        let mut out: Vec<(i32, i32)> = vec![(rx + 1, ry), (rx - 1, ry), (rx, ry + 1), (rx, ry - 1)];
        for a in 0..2 {
            let dx = 2 * a - 1;
            for b in 0..2 {
                let dy = 2 * b - 1;
                let sx = if dx < 0 { rx + dx } else { rx };
                let sy = if dy < 0 { ry + dy } else { ry };
                if self.diag_of(sx, sy) == (if dx == dy { 0 } else { 1 }) {
                    out.push((rx + dx, ry + dy));
                }
            }
        }
        out
    }

    // ---- paths: one cheapest-path tree per downstream node ----

    // The land the climb cost compares (the potential and the two waves, without the fall toward the sea), per lattice cell.
    fn bare_cell(&mut self, i: i32, j: i32) -> f64 {
        let k = ck(i, j);
        if let Some(v) = self.bare_cells.get(k) {
            return v;
        }
        let x = (i as f64) * OMT;
        let y = (j as f64) * OMT;
        let v = self.drain(x, y) + self.waves(x, y);
        self.bare_cells.set(k, v);
        v
    }

    fn cell_town_factor(&mut self, i: i32, j: i32) -> f64 {
        let k = ck(i, j);
        if let Some(v) = self.town_fs.get(k) {
            return v;
        }
        let v = self.town_factor(i, j);
        self.town_fs.set(k, v);
        v
    }

    fn factor(&mut self, i: i32, j: i32) -> f64 {
        let k = ck(i, j);
        if let Some(v) = self.factors.get(k) {
            return v;
        }
        let v = 1.0 + BEND * (1.0 + self.cost_noise.noise((i as f64) * OMT, (j as f64) * OMT)) / 2.0;
        self.factors.set(k, v);
        v
    }

    // S(q) of the search: what the cell is (0 free, 1 road, 2 kept out) and its cost factor, on first touch.
    fn touch(&mut self, s: &mut Search, q: usize) -> u8 {
        let v = s.st[q];
        if v != 255 {
            return v;
        }
        let i = s.oi + (q as i32 % BW);
        let j = s.oj + (q as i32 / BW);
        let far = (((i as f64) * OMT / REGION).floor() as i32 - s.rx).abs() > PATH_REGIONS || (((j as f64) * OMT / REGION).floor() as i32 - s.ry).abs() > PATH_REGIONS;
        let v = if far || self.spawn_kept(i, j) || self.ground.is_civic(i, j) || (!s.extra && self.in_spawn_lake(i, j)) {
            2
        } else if self.ground.is_road(i, j) {
            1
        } else {
            0
        };
        s.st[q] = v;
        let f = self.factor(i, j);
        let town = self.cell_town_factor(i, j);
        let bare = self.bare_cell(i, j);
        s.fac[q] = f * (town * (1.0 + CLIMB * max2(0.0, bare - s.root_bare) / 100.0));
        v
    }

    // The tree rooted at the cell (bi, bj) of region (rx, ry)'s node (or, for the spawn brook, the lake's cell). `extra` (the spawn stream and
    // brook): one more cell the search must settle; that tree is not kept for the node, and the spawn lake does not keep it out.
    pub fn tree(&mut self, bi: i32, bj: i32, rx: i32, ry: i32, extra: Option<(i32, i32)>) -> usize {
        let key = rk(rx, ry);
        if extra.is_none() {
            if let Some(t) = self.tree_at.get(key) {
                return t as usize;
            }
        }
        let oi = bi - BOX;
        let oj = bj - BOX;
        let n = (BW * BW) as usize;
        let mut dist = vec![f64::INFINITY; n];
        let mut par = vec![-1i32; n];
        let root_bare = self.bare_cell(bi, bj);
        let mut s = Search { oi: oi, oj: oj, rx: rx, ry: ry, extra: extra.is_some(), root_bare: root_bare, st: vec![255u8; n], fac: vec![0.0f64; n] };
        let start = (BOX * BW + BOX) as usize;
        let mut heap = Heap::new(n * 8);
        dist[start] = 0.0;
        heap.push(0.0, start as i32);
        self.touch(&mut s, start);
        s.st[start] = 0;
        // the search stops once every linked node of the root is settled: only those paths are ever asked for
        let mut want = vec![false; n];
        let mut wanted = 0usize;
        let links = self.links(rx, ry);
        for q in 0..links.len() {
            let o = self.node(links[q].0, links[q].1);
            if !o.lost && o.i - oi >= 0 && o.i - oi < BW && o.j - oj >= 0 && o.j - oj < BW {
                let q = ((o.j - oj) * BW + (o.i - oi)) as usize;
                if !want[q] {
                    want[q] = true;
                    wanted += 1;
                }
            }
        }
        if let Some((ei, ej)) = extra {
            let ex = ei - oi;
            let ey = ej - oj;
            if ex >= 0 && ex < BW && ey >= 0 && ey < BW {
                let q = (ey * BW + ex) as usize;
                if !want[q] {
                    want[q] = true;
                    wanted += 1;
                }
            }
        }
        while heap.n > 0 && wanted > 0 {
            let (d, u) = heap.pop();
            let u = u as usize;
            if d > dist[u] {
                continue;
            }
            if want[u] {
                want[u] = false;
                wanted -= 1;
            }
            let ux = u as i32 % BW;
            let uy = u as i32 / BW;
            for k in 0..8 {
                let dx = N8X[k];
                let dy = N8Y[k];
                let vx = ux + dx;
                let vy = uy + dy;
                if vx < 0 || vy < 0 || vx >= BW || vy >= BW {
                    continue;
                }
                let v = (vy * BW + vx) as usize;
                let sv = self.touch(&mut s, v);
                if sv == 0 {
                    // a diagonal step may not cut a road or town corner
                    if dx != 0 && dy != 0 && (self.touch(&mut s, (uy * BW + vx) as usize) != 0 || self.touch(&mut s, (vy * BW + ux) as usize) != 0) {
                        continue;
                    }
                    let nd = d + (if dx != 0 && dy != 0 { SQ2 } else { 1.0 }) * (s.fac[u] + s.fac[v]) / 2.0;
                    if nd < dist[v] {
                        dist[v] = nd;
                        par[v] = u as i32;
                        heap.push(nd, v as i32);
                    }
                } else if sv == 1 && !(dx != 0 && dy != 0) {
                    // a road cell: one straight line through it, square to a plain straight run
                    let wx = vx + dx;
                    let wy = vy + dy;
                    if wx < 0 || wy < 0 || wx >= BW || wy >= BW {
                        continue;
                    }
                    let w = (wy * BW + wx) as usize;
                    if self.touch(&mut s, w) != 0 {
                        continue;
                    }
                    if self.arms(oi + vx, oj + vy) != (if dx != 0 { 5 } else { 10 }) {
                        continue;
                    }
                    let nd = d + 2.0 * (s.fac[u] + s.fac[v] + s.fac[w]) / 3.0;
                    if nd < dist[w] {
                        dist[w] = nd;
                        par[w] = u as i32;
                        heap.push(nd, w as i32);
                    }
                }
            }
        }
        let t = self.trees.len();
        self.trees.push(Tree { oi: oi, oj: oj, par: par, start: start });
        if extra.is_none() {
            self.tree_at.set(key, t as u32);
        }
        t
    }

    // The cells of the cheapest path from the cell (ai, aj) to the root of tree t (in order a ... root), with the road cells crossed.
    pub fn path_from(&mut self, ai: i32, aj: i32, t: usize) -> Option<usize> {
        let tree = &self.trees[t];
        let ax = ai - tree.oi;
        let ay = aj - tree.oj;
        if ax < 0 || ay < 0 || ax >= BW || ay >= BW {
            return None;
        }
        let mut cur = (ay * BW + ax) as usize;
        if cur != tree.start && tree.par[cur] < 0 {
            return None;
        }
        let mut cells = vec![(ai, aj)];
        let mut crossings = 0;
        while cur != tree.start {
            let nx = tree.par[cur] as usize;
            let cx = cur as i32 % BW;
            let cy = cur as i32 / BW;
            let px = nx as i32 % BW;
            let py = nx as i32 / BW;
            if (px - cx).abs() == 2 || (py - cy).abs() == 2 {
                cells.push((tree.oi + (cx + px) / 2, tree.oj + (cy + py) / 2));
                crossings += 1;
            }
            cells.push((tree.oi + px, tree.oj + py));
            cur = nx;
        }
        let mut set: Vec<i64> = Vec::new();
        for k in 0..cells.len() {
            set.push(ck(cells[k].0, cells[k].1) as i64);
        }
        for k in 1..cells.len() {
            // a diagonal step also owns the 2 x 2 block it crosses (two diagonals of one block cross)
            let (i0, j0) = cells[k - 1];
            let (i1, j1) = cells[k];
            if i0 != i1 && j0 != j1 {
                set.push(block_key(i0, j0, i1, j1));
            }
        }
        self.paths.push(Path { cells: cells, crossings: crossings, set: set });
        Some(self.paths.len() - 1)
    }

    pub fn path(&mut self, a: &Node, b: &Node) -> Option<usize> {
        let key = (rk(a.rx, a.ry) << 32) | rk(b.rx, b.ry);
        if let Some(v) = self.path_at.get(key) {
            return if v == 0 { None } else { Some(v as usize - 1) };
        }
        let t = self.tree(b.i, b.j, b.rx, b.ry, None);
        let out = self.path_from(a.i, a.j, t);
        self.path_at.set(key, match out {
            Some(p) => p as u32 + 1,
            None => 0,
        });
        out
    }

    // ---- flow and chain ----

    fn shares_cell(&self, p: usize, q: usize) -> bool {
        let a = &self.paths[p].set;
        let b = &self.paths[q].set;
        let (s, l) = if a.len() < b.len() { (a, b) } else { (b, a) };
        for k in 0..s.len() {
            if l.contains(&s[k]) {
                return true;
            }
        }
        false
    }

    // A reach may not run over the candidate path of an unrelated pair of nodes (no node in common) with a lower key.
    fn clashes_lower(&mut self, a: &Node, b: &Node, out: usize) -> bool {
        let key = (rk(a.rx, a.ry) << 32) | rk(b.rx, b.ry);
        if let Some(v) = self.lower_memo.get(key) {
            return v != 0;
        }
        let mut v = false;
        let mut seen = KeyMap::new();
        for c in 0..2 {
            let cn = if c == 0 { *a } else { *b };
            for dy in -1..2 {
                for dx in -1..2 {
                    if v {
                        continue;
                    }
                    let u = self.node(cn.rx + dx, cn.ry + dy);
                    if u.lost {
                        continue;
                    }
                    let links = self.links(u.rx, u.ry);
                    for q in 0..links.len() {
                        let w = self.node(links[q].0, links[q].1);
                        if w.lost {
                            continue;
                        }
                        let (hi, lo) = if u.p > w.p { (u, w) } else { (w, u) };
                        if !(hi.p > lo.p) || hi.sea {
                            continue;
                        }
                        let h = rk(hi.rx, hi.ry);
                        let l = rk(lo.rx, lo.ry);
                        let ek = (h << 32) | l;
                        if seen.has(ek) {
                            continue;
                        }
                        seen.set(ek, 1);
                        let ak = rk(a.rx, a.ry);
                        let bk = rk(b.rx, b.ry);
                        let less = if h != ak { h < ak } else { l < bk };
                        if h == ak || h == bk || l == ak || l == bk || !less {
                            continue;
                        }
                        if let Some(p) = self.path(&hi, &lo) {
                            if self.shares_cell(p, out) {
                                v = true;
                                break;
                            }
                        }
                    }
                }
            }
        }
        self.lower_memo.set(key, if v { 1 } else { 0 });
        v
    }

    pub fn flow(&mut self, rx: i32, ry: i32) -> Option<Flow> {
        let key = rk(rx, ry);
        if let Some(at) = self.flow_at.get(key) {
            return self.flows[at as usize];
        }
        let a = self.node(rx, ry);
        let mut best: Option<Flow> = None;
        if !a.sea && !a.lost {
            let links = self.links(rx, ry);
            let mut cand: Vec<Node> = Vec::new();
            for q in 0..links.len() {
                let b = self.node(links[q].0, links[q].1);
                if b.p < a.p && !b.lost {
                    let mut at = cand.len();
                    cand.push(b);
                    while at > 0 && node_before(&b, &cand[at - 1]) {
                        cand[at] = cand[at - 1];
                        at -= 1;
                    }
                    cand[at] = b;
                }
            }
            for q in 0..cand.len() {
                let b = cand[q];
                let p = match self.path(&a, &b) {
                    Some(p) => p,
                    None => continue,
                };
                if self.clashes_lower(&a, &b, p) {
                    continue;
                }
                best = Some(Flow { rx: b.rx, ry: b.ry, path: p });
                break;
            }
        }
        self.flow_at.set(key, self.flows.len() as u32);
        self.flows.push(best);
        best
    }

    pub fn chain(&mut self, rx: i32, ry: i32, depth: i32) -> i32 {
        let key = rk(rx, ry) * 16 + depth as u64;
        if let Some(v) = self.chain_memo.get(key) {
            return v as i32;
        }
        let mut best = 0;
        if depth > 0 {
            let links = self.links(rx, ry);
            for q in 0..links.len() {
                let (x, y) = links[q];
                if let Some(u) = self.flow(x, y) {
                    if u.rx == rx && u.ry == ry {
                        let c = 1 + self.chain(x, y, depth - 1);
                        if c > best {
                            best = c;
                        }
                    }
                }
            }
        }
        if depth > 0 && near_spawn(rx, ry) {
            let flows_here = match self.spawn_stream() {
                Some(s) => s.to == (rx, ry),
                None => false,
            };
            if flows_here && 1 + SPAWN_CHAIN > best {
                best = 1 + SPAWN_CHAIN;
            }
        }
        self.chain_memo.set(key, best as u32);
        best
    }

    // ---- joins ----

    // A reach arriving at node `to` that runs into the outflow of `to` joins that outflow at the first cell it shares with it, or, where its
    // diagonal step crosses the outflow's diagonal in a 2 x 2 block, at the outflow's cell beside its last cell. `at` is the join cell's index
    // in the outflow's path (0: no join, the reach arrives at the node).
    pub fn join_path(&mut self, q: &Vec<(i32, i32)>, to: &Node) -> Join {
        let nf = if to.sea { None } else { self.flow(to.rx, to.ry) };
        let nf = match nf {
            Some(f) => f,
            None => return Join { cells: q.clone(), after: None, at: 0, on_node: false, block: false },
        };
        let p = self.paths[nf.path].cells.clone();
        let p_set = self.paths[nf.path].set.clone();
        if let Some(x) = index_in(&p, q[0].0, q[0].1) {
            let after = self.after_in(&p, &nf, x);
            return Join { cells: vec![q[0]], after: after, at: x, on_node: true, block: false };
        }
        let mut k = 1;
        while k + 1 < q.len() {
            let (i0, j0) = q[k - 1];
            let (i1, j1) = q[k];
            if i0 != i1 && j0 != j1 && p_set.contains(&block_key(i0, j0, i1, j1)) {
                let a = match index_in(&p, i1, j0) {
                    Some(x) => x as i64,
                    None => -1,
                };
                let b = match index_in(&p, i0, j1) {
                    Some(x) => x as i64,
                    None => -1,
                };
                let x = if a > b { a } else { b };
                if x > 0 {
                    let x = x as usize;
                    let mut cells: Vec<(i32, i32)> = Vec::new();
                    for c in 0..k {
                        cells.push(q[c]);
                    }
                    cells.push(p[x]);
                    let after = self.after_in(&p, &nf, x);
                    return Join { cells: cells, after: after, at: x, on_node: false, block: true };
                }
            }
            if let Some(x) = index_in(&p, i1, j1) {
                let mut cells: Vec<(i32, i32)> = Vec::new();
                for c in 0..(k + 1) {
                    cells.push(q[c]);
                }
                let after = self.after_in(&p, &nf, x);
                return Join { cells: cells, after: after, at: x, on_node: false, block: false };
            }
            k += 1;
        }
        Join { cells: q.clone(), after: Some(p[1]), at: 0, on_node: false, block: false }
    }

    // The cell after cell x of the outflow `p` (flow f): on its path, or the second of the next one.
    fn after_in(&mut self, p: &Vec<(i32, i32)>, f: &Flow, x: usize) -> Option<(i32, i32)> {
        if x + 1 < p.len() {
            return Some(p[x + 1]);
        }
        match self.flow(f.rx, f.ry) {
            Some(n) => Some(self.paths[n.path].cells[1]),
            None => None,
        }
    }

    pub fn join_of(&mut self, rx: i32, ry: i32) -> Option<Join> {
        let key = rk(rx, ry);
        if let Some(at) = self.join_at.get(key) {
            return self.joins[at as usize].clone();
        }
        let v = match self.flow(rx, ry) {
            Some(f) => {
                let q = self.paths[f.path].cells.clone();
                let to = self.node(f.rx, f.ry);
                Some(self.join_path(&q, &to))
            }
            None => None,
        };
        self.join_at.set(key, self.joins.len() as u32);
        self.joins.push(v.clone());
        v
    }

    // The reaches arriving at (rx, ry), the spawn stream too.
    pub fn arrivals(&mut self, rx: i32, ry: i32) -> Vec<Arrival> {
        let mut out: Vec<Arrival> = Vec::new();
        let links = self.links(rx, ry);
        for q in 0..links.len() {
            let (x, y) = links[q];
            if let Some(u) = self.flow(x, y) {
                if u.rx == rx && u.ry == ry {
                    let at = match self.join_of(x, y) {
                        Some(j) => j.at,
                        None => 0,
                    };
                    let chain = self.chain(x, y, CHAIN_CAP - 1);
                    out.push(Arrival { spawn: false, rx: x, ry: y, at: at, chain: chain });
                }
            }
        }
        if near_spawn(rx, ry) {
            if let Some(s) = self.spawn_stream() {
                if s.to == (rx, ry) {
                    out.push(Arrival { spawn: true, rx: 0, ry: 0, at: s.at, chain: SPAWN_CHAIN });
                }
            }
        }
        out
    }

    // A tree end's lake is sized by what flows in: the wet reaches arriving at the node (the spawn stream counts as a stream).
    fn end_kind(&mut self, rx: i32, ry: i32, x: f64, y: f64, chain: i32) -> End {
        let mut n = 0;
        let mut widest = DRY;
        let arr = self.arrivals(rx, ry);
        for q in 0..arr.len() {
            let v = arr[q];
            if v.at != 0 {
                continue;
            }
            let c = if v.spawn {
                STREAM
            } else {
                let r = self.reach(v.rx, v.ry);
                self.reaches[r].cls
            };
            if c >= STREAM {
                n += 1;
                if c > widest {
                    widest = c;
                }
            }
        }
        let kind: u8 = if n == 0 { 0 } else if n == 1 && widest == STREAM { 1 } else if n <= 2 && widest != WIDE { 2 } else { 3 };
        let want = if kind == 3 && (n >= 4 || (widest == WIDE && n >= 3)) { crate::rivers_levels::GREAT_MAX } else { crate::rivers_levels::LAKE_RADIUS[kind as usize] };
        End { x: x, y: y, kind: kind, radius: want, inflows: n, widest: widest, chain: chain }
    }

    // ---- reach of a region: the river that leaves its node ----

    pub fn reach(&mut self, rx: i32, ry: i32) -> usize {
        let key = rk(rx, ry);
        if let Some(at) = self.reach_at.get(key) {
            return at as usize;
        }
        let a = self.node(rx, ry);
        let f = self.flow(rx, ry);
        let c = self.chain(rx, ry, CHAIN_CAP);
        let mut out = Reach {
            rx: rx,
            ry: ry,
            node: a,
            end: None,
            cells: Vec::new(),
            to: (0, 0),
            to_sea: false,
            after: None,
            join_at: 0,
            join_block: false,
            join_on_node: false,
            arrive: 0,
            arrivals: Vec::new(),
            crossings: 0,
            chain: 0,
            cls: DRY,
            cls_at: Vec::new(),
            full_length: 0,
        };
        if !a.sea && !a.lost {
            out.chain = c;
            match f {
                None => {
                    out.end = Some(self.end_kind(rx, ry, a.x, a.y, c));
                }
                Some(f) => {
                    let j = match self.join_of(rx, ry) {
                        Some(j) => j,
                        None => Join { cells: Vec::new(), after: None, at: 0, on_node: false, block: false },
                    };
                    let arr = self.arrivals(rx, ry);
                    out.cls_at = classes_of(j.cells.len(), &arr, c);
                    out.cls = out.cls_at[out.cls_at.len() - 1];
                    for q in 0..arr.len() {
                        if arr[q].at == 0 {
                            out.arrive += 1;
                        }
                    }
                    for q in 0..j.cells.len() {
                        if self.ground.is_road(j.cells[q].0, j.cells[q].1) {
                            out.crossings += 1;
                        }
                    }
                    out.to = (f.rx, f.ry);
                    out.to_sea = self.node(f.rx, f.ry).sea;
                    out.cells = j.cells;
                    out.after = j.after;
                    out.join_at = j.at;
                    out.join_block = j.block;
                    out.join_on_node = j.on_node;
                    out.arrivals = arr;
                    out.full_length = self.paths[f.path].cells.len();
                }
            }
        }
        self.reach_at.set(key, self.reaches.len() as u32);
        self.reaches.push(out);
        self.reaches.len() - 1
    }
}

// Class per cell of a reach: what has arrived by that cell (inflows at the node, joined inflows from their join cell on); a reach with
// nothing flowing in is a dry valley whose lower share is a brook; the head of a reach whose only inflows join further down is a brook.
fn classes_of(n: usize, arr: &Vec<Arrival>, c: i32) -> Vec<u8> {
    let mut out = vec![DRY; n];
    let mut first_wet = (((n - 1) as f64) * (1.0 - BROOK_SHARE) + 0.5).floor() as usize;
    if first_wet > n - 1 {
        first_wet = n - 1;
    }
    for k in 0..n {
        let mut ch = 0;
        for q in 0..arr.len() {
            if arr[q].at <= k && 1 + arr[q].chain > ch {
                ch = 1 + arr[q].chain;
            }
        }
        out[k] = if ch > 0 {
            class_of_chain(ch)
        } else if c > 0 {
            BROOK
        } else if k >= first_wet {
            BROOK
        } else {
            DRY
        };
    }
    out
}

pub fn near_spawn(rx: i32, ry: i32) -> bool {
    max2(((rx as f64) + 0.5).abs(), ((ry as f64) + 0.5).abs()) <= (SPAWN_REACH + 1) as f64
}

// The marker of the 2 x 2 block a diagonal step crosses.
pub fn block_key(i0: i32, j0: i32, i1: i32, j1: i32) -> i64 {
    -1 - (ck(if i0 < i1 { i0 } else { i1 }, if j0 < j1 { j0 } else { j1 }) as i64)
}

// The index of the cell in the path (the last, if it were there twice).
fn index_in(p: &Vec<(i32, i32)>, i: i32, j: i32) -> Option<usize> {
    let mut k = p.len();
    while k > 0 {
        k -= 1;
        if p[k].0 == i && p[k].1 == j {
            return Some(k);
        }
    }
    None
}

fn node_before(a: &Node, b: &Node) -> bool {
    if a.p != b.p {
        return a.p < b.p;
    }
    if a.rx != b.rx {
        return a.rx < b.rx;
    }
    a.ry < b.ry
}

// The state of one search.
struct Search {
    oi: i32,
    oj: i32,
    rx: i32,
    ry: i32,
    extra: bool,
    root_bare: f64,
    st: Vec<u8>,
    fac: Vec<f64>,
}

// Binary heap of (cost, cell index), ties by index so the tree does not depend on insertion order.
struct Heap {
    hd: Vec<f64>,
    hv: Vec<i32>,
    n: usize,
}

impl Heap {
    fn new(cap: usize) -> Heap {
        Heap { hd: vec![0.0; cap], hv: vec![0; cap], n: 0 }
    }
    fn push(&mut self, d: f64, v: i32) {
        let mut c = self.n;
        self.n += 1;
        while c > 0 {
            let p = (c - 1) >> 1;
            let pd = self.hd[p];
            let pv = self.hv[p];
            if !(d < pd || (d == pd && v < pv)) {
                break;
            }
            self.hd[c] = pd;
            self.hv[c] = pv;
            c = p;
        }
        self.hd[c] = d;
        self.hv[c] = v;
    }
    fn pop(&mut self) -> (f64, i32) {
        let out = (self.hd[0], self.hv[0]);
        self.n -= 1;
        let n = self.n;
        if n > 0 {
            let d = self.hd[n];
            let v = self.hv[n];
            let mut c = 0;
            loop {
                let l = (c << 1) + 1;
                if l >= n {
                    break;
                }
                let r = l + 1;
                let mut m = l;
                let mut md = self.hd[l];
                let mut mv = self.hv[l];
                if r < n {
                    let rd = self.hd[r];
                    let rv = self.hv[r];
                    if rd < md || (rd == md && rv < mv) {
                        m = r;
                        md = rd;
                        mv = rv;
                    }
                }
                if d < md || (d == md && v < mv) {
                    break;
                }
                self.hd[c] = md;
                self.hv[c] = mv;
                c = m;
            }
            self.hd[c] = d;
            self.hv[c] = v;
        }
        out
    }
}
