// worldgen::terrain - terrain-height.js, the legacy value-noise height field: altitude + hills + features at 100-unit
// nodes (hill-free margins round roads, lot pads and lakes), interpolated bilinearly, with lot pads (flat building
// terraces and 80-unit banks) on top. Everything is a pure function of the seed and the point; `Ctx` caches what one
// 1000-unit chunk needs (neighbour zones, road lattice, lots, the 11 x 11 relief nodes) so that every point of the chunk,
// and of its borders, gets the same value from either of two neighbouring chunks.
// Not ported: the coast/sea, the pads of gas stations, bases, labs, camps and big buildings, swamp pools, and the averaging of
// overlapping lot pads.

use crate::airfield::{AirCache, Airfield};
use crate::edits::{self, Edits};
use crate::hash::Seed;
use crate::known::Share;
use crate::noise::{exp, smooth, soft_min, vnoise_t};
use crate::relief::height;
use crate::organic::{lot_near, lot_pad, rpad_distance, OGate, ONode, OLot, OPiece, OrganicCache};
use crate::roads::{build_lattice, floor_div, lot_at, organic_radius, region_of, town_at, Lattice, Lot, TownCache, OMT, OMT_F, ROAD_HALF, WN};
use crate::water::{deepness, depth};
use crate::zones::{dune_at_chunk, lakes_depth, lakes_near, regional_at_chunk, LakeCache, Lakes, Lobes, CHUNK, CHUNK_F};

pub const NODE: f64 = 100.0;
pub const STOREY: f64 = 90.0; // of the towers, from floor to floor
pub const HOME_STOREY: f64 = 100.0; // of every other building (worldlib's sites.rs, `storey`, says which)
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

// The base of the ground at a point: the altitude, and on an island the uplands. Everything that stands on the ground asks here.
pub fn altitude_at(seed: &Seed, x: f64, y: f64, water_d: f64) -> f64 {
    altitude_with(seed.sh, x, y, water_d) + crate::upland::height(seed, x, y)
}

// The highest the ground's tones reckon with (colour::relief_colour): more on an island, whose uplands would all have the tone of a summit.
pub fn height_scale(seed: &Seed) -> f64 {
    if seed.island > 0 && seed.relief {
        return HEIGHT_SCALE + crate::upland::HIGHEST;
    }
    HEIGHT_SCALE
}

// The hill layer of reliefNode before the cap: clamp(hills + features + dunes, 0, MAX_HEIGHT) * regional factor.
pub fn hills_raw(sh: u32, x: f64, y: f64, dune: f64, factor: f64) -> f64 {
    let ridge = 1.0 - (2.0 * vnoise_t(sh, 104, x, y, 3000.0) - 1.0).abs();
    let hills = HILL_AMP * vnoise_t(sh, 101, x, y, HILL_WAVELENGTH) + RIDGE_AMP * ridge;
    let features = FEATURE_AMP * (2.0 * vnoise_t(sh, 105, x, y, 800.0) - 1.0);
    let dunes = DUNE_AMP * dune * vnoise_t(sh, 103, x, y, DUNE_WAVELENGTH);
    (hills + features + dunes).min(MAX_HEIGHT).max(0.0) * factor
}

// Does the hill layer lie at (x, y)? Not on the main island of a seed with rivers: its rolling land (upland.rs) does that work, and its lakes
// and rivers are laid on the land they know, `altitude_at` and `relief::height`. Every copy of the ground's formula asks this.
pub fn has_hills(seed: &Seed, x: f64, y: f64) -> bool {
    !(seed.rivers && seed.relief && seed.island > 0 && crate::island::main_dist(seed.sh, seed.island, x, y) > 0.0)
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
pub fn seg_dist(x: f64, y: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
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

// The ground of a house an edit file places (docs/design/edits.md, "Houses"): level under it and HOUSE_ROUND round it, running out
// into the land over HOUSE_BANK. It leaves the roads alone: none of it nearer than HOUSE_ROAD to a road's edge, all of it
// HOUSE_ROAD_RISE farther out.
pub const HOUSE_ROUND: f64 = 60.0;
pub const LOT_OFF_RIVER: f64 = 900.0; // from the middle of a lot to the water
pub const NO_WATER: f64 = -1.0e9;
pub(crate) const CAUSEWAY: f64 = 330.0; // a road's middle to where a river may begin to dig, and how far until it digs fully
pub(crate) const CAUSEWAY_SIDE: f64 = 200.0;
pub(crate) const ABUTMENT: f64 = 60.0; // from the water's edge to where the ground carries the road again
pub const DECK: f64 = 45.0; // a bridge's road over the water, at least
pub const SHORE_RUN: f64 = 6.0; // so far from the shore for each unit of depth, for the look of the water and its banks
const SEA: f64 = -1.5; // worldlib's WATER_Y
pub const HOUSE_BANK: f64 = 160.0;
const HOUSE_ROAD: f64 = 40.0;
const HOUSE_ROAD_RISE: f64 = 100.0;

// A context keeps the edits this far round its chunk: the neighbour it may be asked about (1000), and the far end of a wire that
// starts in that neighbour (480 more).
const EDIT_REACH: f64 = 1500.0;
// Extra margin around a chunk for `rpad_local` (covers `slope` probes and slight out-of-chunk queries).
const RPAD_LOCAL_MARGIN: f64 = 100.0;

// What the generators keep between chunks: the town grids and the lake shapes.
pub struct Cache {
    pub sites: Vec<crate::outposts::Entry>,
    pub sites_kept: usize, // how many of `sites` are held
    pub given: Vec<crate::outposts::Given>, // the sites an island has for certain
    pub districts: Vec<crate::civic::District>,
    pub towns: TownCache,
    pub lakes: LakeCache,
    pub org: OrganicCache,
    pub air: AirCache, // the airfields (airfield.rs); off until `air.on` is set
    pub edits: Edits,  // the edits that hold in the current world (edits.rs); empty when there are none
    // the levels of placed houses, found so far: [x, y, 1 with the public buildings, level]. Whoever changes what the ground is made
    // of (edits, seed, layout, airfields) empties it (world.rs).
    pub levels: Vec<[f64; 4]>,
    pub isle: Option<crate::islerivers::IsleRivers>, // the rivers of an island (islerivers.rs), once `ready_isle` has made them
    pub roads: Option<crate::isleroads::IsleRoads>,  // and its roads (isleroads.rs)
    pub signs: Option<crate::signs::Signs>,          // and what stands beside them (signs.rs)
    pub falling: Vec<(f64, f64)>, // lengths of an airfield's fence that are taken away but still on their way down: no chunk draws them yet
}

impl Cache {
    pub fn new() -> Cache {
        Cache { sites: Vec::new(), sites_kept: 256, given: Vec::new(), districts: Vec::new(), towns: TownCache::new(), lakes: LakeCache::new(), org: OrganicCache::new(), air: AirCache::new(), edits: Edits::none(), levels: Vec::new(), isle: None, roads: None, signs: None, falling: Vec::new() }
    }

    // Lets it find what other worlds of the program have worked out, and them what it does (known.rs).
    pub fn share(&mut self, known: &Option<Share>) {
        self.air.known = known.clone();
    }

    // The island's network if it is there and of this world.
    pub fn network(&self, seed: &Seed) -> Option<&crate::islerivers::IsleRivers> {
        if let Some(r) = &self.isle {
            if seed.rivers && seed.relief && r.sh == seed.sh && r.island == seed.island {
                return Some(r);
            }
        }
        None
    }

    // The island's roads if they are there and of this world.
    pub fn laid(&self, seed: &Seed) -> Option<&crate::isleroads::IsleRoads> {
        if let Some(r) = &self.roads {
            if seed.laid() && r.sh == seed.sh && r.island == seed.island && r.larges == seed.larges && r.civic == seed.civic {
                return Some(r);
            }
        }
        None
    }

    // Is there no room for a lot at (x, y), because of a river? Every list of the lattice's lots asks this.
    pub fn river_at_lot(&self, seed: &Seed, x: f64, y: f64) -> bool {
        match self.network(seed) {
            Some(r) => r.edge(x, y) < LOT_OFF_RIVER,
            None => false,
        }
    }

    // Makes the island's rivers and roads, if the seed has them and they are not there yet: a second or two, so hosts ask while the world loads.
    pub fn ready_isle(&mut self, seed: &Seed) {
        if !(seed.rivers && seed.island > 0 && seed.relief) {
            return;
        }
        let mut have = false;
        if let Some(r) = &self.isle {
            have = r.sh == seed.sh && r.island == seed.island && r.organic == self.towns.organic && r.air == self.air.on && r.grown == seed.grown && r.larges == seed.larges && r.flow == seed.flow;
        }
        if !have {
            let (organic, air) = (self.towns.organic, self.air.on);
            let known = self.air.known.clone();
            self.isle = None;
            if let Some(k) = &known {
                self.isle = k.lock().ok().and_then(|k| k.rivers(seed, organic, air));
            }
            if self.isle.is_none() {
                let r = crate::islerivers::IsleRivers::build(seed, organic, air);
                if let Some(k) = &known {
                    if let Ok(mut k) = k.lock() {
                        k.keep_rivers(seed, organic, air, &r);
                    }
                }
                self.isle = Some(r);
            }
            self.roads = None; // laid round other rivers
        }
        if let Some(r) = &self.isle {
            self.air.fixed = r.fields.clone();
        }
        if !seed.laid() {
            return;
        }
        have = false;
        if let Some(r) = &self.roads {
            have = r.sh == seed.sh && r.island == seed.island && r.organic == self.towns.organic && r.air == self.air.on && r.larges == seed.larges && r.civic == seed.civic;
        }
        if let Some(r) = &self.isle {
            if !have {
                self.org = OrganicCache::new();
                self.signs = None;
                self.roads = None;
                if let Some(k) = &self.air.known {
                    if let Some((roads, signs)) = k.lock().ok().and_then(|k| k.roads(seed, self.towns.organic, self.air.on)) {
                        self.roads = Some(roads);
                        self.signs = Some(signs);
                    }
                }
                if self.roads.is_none() {
                    self.roads = Some(crate::isleroads::IsleRoads::lay(seed, r));
                }
            }
        }
        if let Some(r) = &self.roads {
            self.air.fixed = r.fields.clone();
            for i in 0..self.air.fixed.len() {
                self.air.fixed[i].fenced = self.air.fixed[i].ok; // their compounds (airbase.rs)
            }
            self.org.entries = r.entries.clone();
            let mut listed = false;
            if let Some(s) = &self.signs {
                listed = s.sh == seed.sh && s.island == seed.island;
            }
            if let Some(w) = &self.isle {
                if !listed {
                    let signs = crate::signs::Signs::lay(seed, r, w);
                    if let Some(k) = &self.air.known {
                        if let Ok(mut k) = k.lock() {
                            k.keep_roads(seed, self.towns.organic, self.air.on, r, &signs);
                        }
                    }
                    self.signs = Some(signs);
                }
            }
        }
        // the plans of its towns: a large one takes over ten milliseconds, too long for a frame
        let towns = crate::isleroads::towns_of(seed);
        for i in 0..towns.len() {
            self.org.slot(seed, &mut self.lakes, &towns[i]);
        }
        // (the ground is as the fence will find it only now)
        for i in 0..self.air.fixed.len() {
            if self.air.fixed[i].fenced {
                self.air.fixed[i].fence_out = crate::airbase::fit_ends(seed, self, i);
            }
        }
    }
}

pub struct Ctx {
    pub site: Option<crate::outposts::Site>,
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
    // organic towns (organic.rs), when the option is on: what lies within reach of this chunk
    pub otowns: Vec<[f64; 3]>,  // centre and radius of every organic town within 10 km of the chunk
    pub opieces: Vec<OPiece>,   // street pieces within 3.5 km of the chunk (the height field needs that far)
    pub signs: Vec<crate::signs::Sign>, // the road signs that stand in this chunk (signs.rs)
    pub onodes: Vec<ONode>,     // the joints of the pieces near the chunk
    pub ostubs: Vec<OGate>,     // gates of the towns near the chunk
    pub olots: Vec<OLot>,       // lots whose pad can reach the chunk
    pub rpads: Vec<[f64; 9]>,   // their pads (rotated rectangles, see organic::lot_pad)
    rpad_aabb: Vec<[f64; 4]>,   // world-space AABBs [x0, y0, x1, y1] of rpads (exact conservative bounds)
    rpad_local: Vec<usize>,     // indices into rpads whose expanded AABB overlaps the chunk + LOCAL_MARGIN
    // airfields (airfield.rs): those whose pads can reach this chunk, and their pads (rotated rectangles with a bank of their own in [7])
    pub air: Vec<Airfield>,
    pub apads: Vec<[f64; 9]>,
    pub yards: Vec<[f64; 9]>, // the levelled ground of places.rs, among the apads too
    pub lanes: Vec<[f64; 5]>, // the power lines whose swath reaches this chunk (power.rs): no tree grows in it
    pub fresh: Fresh, // the rolling land's lakes and rivers (Seed::rivers)
    pub organic: bool, // the towns are organic (the track of an airfield differs)
    pub edits: Edits,  // those that can matter to this chunk and its neighbours
    pub hpads: Vec<[f64; 9]>, // the pads of its placed houses, in the order of edits.places: [x, y, ax, ay, hw, hd, level, 0, 0]
    pub seed_hn: [f32; 121],  // with such pads: the chunk's mesh as it would be without them, for what is judged by the ground's height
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

// The level a house placed with its middle at (x, y) stands on: the seed's ground there, by the context of the middle's own chunk
// without any placed house, so that every chunk that asks gets the same number. Kept in the cache.
pub fn house_level(seed: &Seed, cache: &mut Cache, x: f64, y: f64) -> f64 {
    if let Some(v) = kept_level(seed, cache, x, y) {
        return v;
    }
    let c = Ctx::bare(seed, cache, chunk_of(x), chunk_of(y), true);
    let v = c.seed_ground(x, y);
    cache.levels.push([x, y, if seed.civic { 1.0 } else { 0.0 }, v]);
    v
}

fn kept_level(seed: &Seed, cache: &Cache, x: f64, y: f64) -> Option<f64> {
    let civic = if seed.civic { 1.0 } else { 0.0 };
    for i in 0..cache.levels.len() {
        let l = cache.levels[i];
        if l[0] == x && l[1] == y && l[2] == civic {
            return Some(l[3]);
        }
    }
    None
}

// The lakes and rivers of the rolling land (islerivers.rs) in one chunk: the rivers whose valley can reach it, and at every node the level of the
// lake or river over it or beside it (NO_WATER: neither), whether it is meant to be under water, and whether that is a lake's.
pub struct Fresh {
    pub none: bool, // there is no water in or near the chunk
    runs: bool,     // Seed::flow
    cx: i32,
    cy: i32,
    pub segs: Vec<crate::islerivers::Seg>,
    pub level: [f64; 121],
    pub under: [bool; 121],
    lake: [bool; 121],
    pub deck: [f64; 121], // how far a road on a bridge stands over the ground at a node (0: no bridge)
}

impl Fresh {
    pub fn empty(cx: i32, cy: i32) -> Fresh {
        Fresh { none: true, runs: false, cx: cx, cy: cy, segs: Vec::new(), level: [NO_WATER; 121], under: [false; 121], lake: [false; 121], deck: [0.0; 121] }
    }

    // What the island's network has for chunk (cx, cy). The nodes at rivers follow with `dig`.
    pub fn of(net: &crate::islerivers::IsleRivers, cx: i32, cy: i32) -> Fresh {
        let mut f = Fresh::empty(cx, cy);
        f.runs = net.flow;
        let mut near: Vec<u32> = Vec::new();
        net.near(cx, cy, crate::islerivers::VALLEY, &mut near);
        for k in 0..near.len() {
            let g = net.segs[near[k] as usize];
            if !g.lake {
                f.segs.push(g);
                f.none = false;
            }
        }
        let (i0, j0) = (cx * 10, cy * 10);
        for q in 0..net.pools.len() {
            let p = &net.pools[q];
            if p.i0 > i0 + 11 || p.j0 > j0 + 11 || p.i0 + p.w < i0 || p.j0 + p.h < j0 {
                continue;
            }
            f.none = false;
            for b in 0..11 {
                for a in 0..11 {
                    let (i, j) = (i0 + a, j0 + b);
                    let k = (b * 11 + a) as usize;
                    if p.has(i, j) {
                        f.lake[k] = true;
                        f.under[k] = true;
                        f.level[k] = p.level;
                        continue;
                    }
                    let mut beside = false;
                    for e in -1..2 {
                        for d in -1..2 {
                            beside = beside || p.has(i + d, j + e);
                        }
                    }
                    if beside && !f.lake[k] {
                        f.level[k] = f.level[k].max(p.level);
                    }
                }
            }
        }
        f
    }

    // The land's height `h` at node (a, b) of the chunk with the rivers in it, `reach` from the middle of the nearest road; notes the water's level
    // there and how high a bridge stands (so it is to be asked once a node).
    pub fn dig(&mut self, seed: &Seed, a: usize, b: usize, h: f64, reach: f64) -> f64 {
        if self.segs.len() == 0 {
            return h;
        }
        let k = b * 11 + a;
        let x = ((self.cx * 10 + (a as i32)) as f64) * NODE;
        let y = ((self.cy * 10 + (b as i32)) as f64) * NODE;
        // (no bank is raised in a lake nor at the sea)
        let open = self.lake[k] || crate::island::main_dist(seed.sh, seed.island, x, y) < 150.0;
        let (g, level, edge) = crate::islerivers::shape(&self.segs, x, y, h, open, self.runs);
        if level > NO_WATER && !self.lake[k] {
            self.level[k] = if edge <= 0.0 { level } else { self.level[k].max(level) };
            self.under[k] = edge <= 0.0;
        }
        let road = smooth(((reach - CAUSEWAY) / CAUSEWAY_SIDE).max(0.0).min(1.0));
        let mut v = h + (g - h) * road;
        if reach < CAUSEWAY && level > NO_WATER && !self.lake[k] {
            v = v.max(level + DECK); // where the land is lower the road is raised over the water
        }
        if edge < ABUTMENT {
            // the river runs through; a road goes over on a bridge
            if reach < CAUSEWAY {
                self.deck[k] = (v - g).max(0.0);
            }
            return g;
        }
        v
    }

    // The water's surface at node k of the chunk, whose ground stands at `h`: the lake's or river's, and where the node is meant to be dry just under
    // the ground, so that the surface meets it; the sea's everywhere else.
    pub fn water_node(&self, k: usize, h: f64) -> f64 {
        let l = self.level[k];
        if l <= NO_WATER {
            return SEA;
        }
        if self.under[k] && h < l {
            return l;
        }
        l.min(h - 1.0)
    }

    // The ground at a node just outside the chunk, by a river: its bed, banks and valley are known there. `h`: what the land would be. None: no river near.
    pub fn beyond(&self, x: f64, y: f64, h: f64) -> Option<f64> {
        let (g, _, edge) = crate::islerivers::shape(&self.segs, x, y, h, false, self.runs);
        if edge < 500.0 { Some(g) } else { None }
    }

    // How the water at (x, y) runs (Seed::flow).
    pub fn flow(&self, x: f64, y: f64) -> crate::islerivers::Flow {
        crate::islerivers::flow(&self.segs, x, y)
    }

    // How deep (x, y), whose ground stands at `h`, lies under the lakes and rivers, as if their shores were all as steep: units from the shore,
    // below 0 on land. None: none is near.
    pub fn depth(&self, x: f64, y: f64, h: f64) -> Option<f64> {
        let a = clampi((x / NODE).floor() as i32 - self.cx * 10, 0, 9);
        let b = clampi((y / NODE).floor() as i32 - self.cy * 10, 0, 9);
        let k = (b * 11 + a) as usize;
        let four = [k, k + 1, k + 11, k + 12];
        let mut level = NO_WATER;
        let mut wet = false;
        for q in 0..4 {
            level = level.max(self.level[four[q]]);
            wet = wet || self.under[four[q]];
        }
        if level <= NO_WATER {
            return None;
        }
        let d = ((level - h) * SHORE_RUN).max(-1000.0).min(1000.0);
        Some(if wet { d } else { d.min(-20.0) })
    }

    // Is (x, y) in that water, or so near to it that nothing grows there?
    pub fn bars(&self, x: f64, y: f64, h: f64) -> bool {
        match self.depth(x, y, h) {
            Some(d) => d > -45.0,
            None => false,
        }
    }
}

// The house lots that a context of chunk (cx, cy) holds, or more of them: none is left out for a river, the sea, a town's circle or an airfield,
// and none of the dear parts of a context is made (the ground's nodes, the roads' pieces). For who has to know whether a chunk is worth a
// context (worldlib's bikes.rs). Not among them: the compounds of outposts.rs and the barracks of airfields, public buildings of their own kinds that
// no one asking this wants (a world with barracks, an island with its own roads, always has public buildings: World::set_roads).
pub fn lots_round(seed: &Seed, cache: &mut Cache, cx: i32, cy: i32, lots: &mut Vec<Lot>, olots: &mut Vec<OLot>) {
    let x0 = (cx as f64) * CHUNK_F;
    let y0 = (cy as f64) * CHUNK_F;
    let x1 = x0 + CHUNK_F;
    let y1 = y0 + CHUNK_F;
    let ix0 = floor_div(cx * CHUNK - 4000, OMT);
    let iy0 = floor_div(cy * CHUNK - 4000, OMT);
    let lat = build_lattice(seed, &mut cache.towns, ix0 - 1, iy0 - 1);
    for j in 0..(WN - 2) {
        for i in 0..(WN - 2) {
            let mut l = lot_at(seed, &lat, ix0 + i, iy0 + j);
            if l.ok {
                l.civic = crate::civic::grid(seed, &mut cache.towns, &mut cache.districts, &l);
                lots.push(l);
            }
        }
    }
    // (the organic towns, as add_organic takes their lots)
    if cache.towns.organic {
        let rxa = region_of(floor_div(x0 as i32 - 10500, OMT));
        let rxb = region_of(floor_div(x1 as i32 + 10500, OMT));
        let rya = region_of(floor_div(y0 as i32 - 10500, OMT));
        let ryb = region_of(floor_div(y1 as i32 + 10500, OMT));
        for ry in rya..(ryb + 1) {
            for rx in rxa..(rxb + 1) {
                let t = town_at(seed, rx, ry);
                if !t.ok {
                    continue;
                }
                let tcx = (t.cx as f64) * OMT_F;
                let tcy = (t.cy as f64) * OMT_F;
                let ddx = (x0 - tcx).max(tcx - x1).max(0.0);
                let ddy = (y0 - tcy).max(tcy - y1).max(0.0);
                if (ddx * ddx + ddy * ddy).sqrt() >= organic_radius(&t) + 3700.0 {
                    continue;
                }
                let si = cache.org.slot(seed, &mut cache.lakes, &t);
                let plan = &cache.org.slots[si];
                for k in 0..plan.lots.len() {
                    if lot_near(&plan.lots[k], x0, y0, x1, y1, 4100.0) {
                        olots.push(plan.lots[k]);
                    }
                }
            }
        }
    }
    if let Some(net) = cache.laid(seed) {
        for k in 0..net.lots.len() {
            if lot_near(&net.lots[k], x0, y0, x1, y1, 4100.0) {
                olots.push(net.lots[k]);
            }
        }
    }
}

impl Ctx {
    pub fn new(seed: &Seed, cache: &mut Cache, cx: i32, cy: i32) -> Ctx {
        let mut c = Ctx::bare(seed, cache, cx, cy, true);
        if c.edits.places.len() > 0 {
            c.add_houses(seed, cache);
        }
        c
    }

    // The context without its ground: the lots, roads, water and edits, and not the heights of the nodes (nor the pads of placed houses, which only
    // shape them). For who asks where things are and not how high the ground is (worldlib's bikes.rs): nothing that reads `nodes`, `road_nodes` or `ground`
    // may get one, and `depth` only where there are no rivers of a network, which this sees to.
    pub fn plan(seed: &Seed, cache: &mut Cache, cx: i32, cy: i32) -> Ctx {
        let c = Ctx::bare(seed, cache, cx, cy, false);
        // (the water of a river is told from the ground's height, so a chunk that has any gets the whole context)
        if !c.fresh.none {
            return Ctx::new(seed, cache, cx, cy);
        }
        c
    }

    // The pads of the placed houses among the context's edits.
    fn add_houses(&mut self, seed: &Seed, cache: &mut Cache) {
        for k in 0..self.edits.places.len() {
            let p = self.edits.places[k];
            if p.kind != edits::HOUSE {
                continue;
            }
            // (a middle in this chunk: this context is the one house_level would build)
            if chunk_of(p.x) == self.cx && chunk_of(p.y) == self.cy && kept_level(seed, cache, p.x, p.y).is_none() {
                cache.levels.push([p.x, p.y, if seed.civic { 1.0 } else { 0.0 }, self.seed_ground(p.x, p.y)]);
            }
            let level = house_level(seed, cache, p.x, p.y);
            let (w, d) = p.dimensions();
            self.hpads.push([p.x, p.y, -p.fy, p.fx, w * 0.5 + HOUSE_ROUND, d * 0.5 + HOUSE_ROUND, level, 0.0, 0.0]);
        }
        if self.hpads.len() > 0 {
            for j in 0..11 {
                for i in 0..11 {
                    let x = (self.cx as f64) * CHUNK_F + (i as f64) * NODE;
                    let y = (self.cy as f64) * CHUNK_F + (j as f64) * NODE;
                    self.seed_hn[j * 11 + i] = (self.seed_ground(x, y) + self.bed(x, y)) as f32;
                }
            }
        }
    }

    // The context without the pads of placed houses.
    fn bare(seed: &Seed, cache: &mut Cache, cx: i32, cy: i32, relief: bool) -> Ctx {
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
            site: None,
            seed: *seed,
            cx: cx,
            cy: cy,
            lakes: lakes,
            water: water,
            regional: regional,
            dune: dune,
            lat: lat,
            lots: [Lot { civic: 0, ok: false, x: 0, y: 0, front: 0, town: false }; 169],
            lot_h: [0.0f64; 169],
            nlots: 0,
            pads: [[0.0f64; 9]; 192],
            npads: 0,
            nodes: [0.0f64; 121],
            road_nodes: [0.0f64; 121],
            otowns: Vec::new(),
            opieces: Vec::new(),
            signs: Vec::new(),
            onodes: Vec::new(),
            ostubs: Vec::new(),
            olots: Vec::new(),
            rpads: Vec::new(),
            rpad_aabb: Vec::new(),
            rpad_local: Vec::new(),
            air: Vec::new(),
            apads: Vec::new(),
            yards: Vec::new(),
            lanes: Vec::new(),
            fresh: Fresh::empty(cx, cy),
            organic: cache.towns.organic,
            edits: cache.edits.near((cx as f64) * CHUNK_F - EDIT_REACH, (cy as f64) * CHUNK_F - EDIT_REACH, (cx as f64) * CHUNK_F + CHUNK_F + EDIT_REACH, (cy as f64) * CHUNK_F + CHUNK_F + EDIT_REACH),
            hpads: Vec::new(),
            seed_hn: [0.0f32; 121],
        };
        if let Some(net) = cache.network(seed) {
            c.fresh = Fresh::of(net, cx, cy);
        }
        if cache.towns.organic {
            c.add_organic(seed, cache, cx, cy);
        }
        if let Some(net) = cache.laid(seed) {
            c.add_laid(net);
            if let Some(s) = &cache.signs {
                s.in_chunk(cx, cy, &mut c.signs);
            }
        }
        c.build_rpad_index();
        if cache.air.on {
            let x0 = (cx as f64) * CHUNK_F;
            let y0 = (cy as f64) * CHUNK_F;
            cache.air.near(seed, &mut cache.towns, &mut cache.lakes, x0, y0, x0 + CHUNK_F, y0 + CHUNK_F, &mut c.air);
            for k in 0..c.air.len() {
                let p = c.air[k].pads();
                c.apads.push(p[0]);
                c.apads.push(p[1]);
                if c.air[k].fenced {
                    if let Some(l) = crate::airbase::barracks_lot(&c.air[k], &c.air) {
                        if lot_near(&l, x0, y0, x0 + CHUNK_F, y0 + CHUNK_F, 4100.0) {
                            c.olots.push(l); // on the apron's pad: no pad of its own
                        }
                    }
                }
            }
        }
        if seed.civic {
            let tx = floor_div(cx, 8);
            let ty = floor_div(cy, 8);
            // Neighbouring pads can lower the hill cap across the tile edge.
            for j in ty - 1..ty + 2 {
                for i in tx - 1..tx + 2 {
                    if let Some(s) = crate::outposts::site(seed, cache, i, j) {
                        let dx = (s.x - (cx as f64 + 0.5) * CHUNK_F).abs();
                        let dy = (s.y - (cy as f64 + 0.5) * CHUNK_F).abs();
                        if dx.max(dy) < s.half + REACH + 1100.0 {
                            c.apads.push([s.x, s.y, 1.0, 0.0, s.half, s.half, s.z, 460.0, 0.0]);
                        }
                        if i == tx && j == ty {
                            c.site = Some(s);
                            s.buildings(&mut c.olots);
                        }
                    }
                }
            }
        }
        // lots of the 13 x 13 interior cells
        for j in 0..(WN - 2) {
            for i in 0..(WN - 2) {
                let mut l = lot_at(seed, &c.lat, ix0 + i, iy0 + j);
                let lx = (l.x * OMT) as f64;
                let ly = (l.y * OMT) as f64;
                if l.ok && c.nlots < 169 && (seed.island == 0 || (crate::island::on_land(seed, lx, ly, crate::island::BEACH + 600.0) && crate::upland::gentle(seed, lx, ly, 480.0, crate::roads::LOT_SLOPE))) && !c.in_organic(lx, ly) && c.air_clear(lx, ly, 1100.0) && !cache.river_at_lot(seed, lx, ly) {
                    l.civic = crate::civic::grid(seed, &mut cache.towns, &mut cache.districts, &l);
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
        // relief nodes of the chunk and its far border (not for `plan`)
        if !relief {
            return c;
        }
        for j in 0..11 {
            for i in 0..11 {
                let gi = cx * 10 + (i as i32);
                let gj = cy * 10 + (j as i32);
                let rr = c.road_reach((gi as f64) * NODE, (gj as f64) * NODE);
                let v = c.relief_node_with_reach(gi, gj, rr);
                c.nodes[j * 11 + i] = v;
                if !c.fresh.none {
                    c.nodes[j * 11 + i] = c.fresh.dig(seed, i, j, v, rr);
                }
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
        if self.seed.island > 0 {
            let cd = crate::island::coast_dist(&self.seed, x, y);
            if cd <= 0.0 {
                return 0.0;
            }
            if cd < d {
                d = cd;
            }
        }
        d
    }

    // Depth of the deepest lake at a point (positive in the water, about minus the distance to the shore outside), -1e9 none.
    pub fn depth(&self, x: f64, y: f64) -> f64 {
        let g = self.laid_depth(x, y);
        match self.fresh_depth(x, y) {
            Some(d) => g.max(d),
            None => g,
        }
    }

    // The same of the sea and the lakes of zones.rs, whose beds `bed` digs.
    fn laid_depth(&self, x: f64, y: f64) -> f64 {
        let mut g = lakes_depth(&self.lakes, x, y);
        if self.seed.island > 0 {
            g = g.max(crate::island::sea_depth(&self.seed, x, y));
        }
        g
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
        if self.seed.island > 0 {
            let sd = crate::island::sea_depth(&self.seed, x, y);
            if sd > bd {
                best = crate::island::sea_deepness(sd);
                bd = sd;
            }
        }
        if let Some(d) = self.fresh_depth(x, y) {
            if d > bd {
                best = d - 125.0;
            }
        }
        best
    }

    // legacyAltitude(seed, x, y)
    pub fn altitude(&self, x: f64, y: f64) -> f64 {
        altitude_at(&self.seed, x, y, self.water_dist(x, y))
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
        for k in 0..self.opieces.len() {
            let p = self.opieces[k];
            let d = seg_dist(x, y, p.x1, p.y1, p.x2, p.y2);
            if d < best {
                best = d;
            }
        }
        for k in 0..self.ostubs.len() {
            let g = self.ostubs[k];
            let d = seg_dist(x, y, g.gx, g.gy, (g.kx as f64) * OMT_F, (g.ky as f64) * OMT_F);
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

    // The water's surface at node k of the chunk, whose ground stands at `h` (Fresh::water_node).
    pub fn water_node(&self, k: usize, h: f64) -> f64 {
        self.fresh.water_node(k, h)
    }

    // Is (x, y) in a lake or river of the rolling land, or so near to one that nothing grows there?
    pub fn by_fresh_water(&self, x: f64, y: f64) -> bool {
        !self.fresh.none && self.fresh.bars(x, y, self.ground(x, y))
    }

    fn fresh_depth(&self, x: f64, y: f64) -> Option<f64> {
        if self.fresh.none {
            return None;
        }
        self.fresh.depth(x, y, self.ground(x, y))
    }

    // reliefNode(seed, i, j): altitude + capped hills - ditch at the 100-unit node (i, j).
    pub fn relief_node(&self, i: i32, j: i32) -> f64 {
        let reach = self.road_reach((i as f64) * NODE, (j as f64) * NODE);
        self.relief_node_with_reach(i, j, reach)
    }

    fn relief_node_with_reach(&self, i: i32, j: i32, reach: f64) -> f64 {
        let x = (i as f64) * NODE;
        let y = (j as f64) * NODE;
        let sh = self.seed.sh;
        let road_d = if reach >= 1.0e11 { 1.0e12 } else { (reach - 120.0).max(0.0) - FLAT_ROAD };
        let mut d = REACH.min(road_d);
        if d > GUARD {
            for k in 0..self.npads {
                let r = self.pads[k];
                d = d.min(rect_distance(x, y, r[0], r[1], r[2], r[3]) - BANK);
            }
            for k in 0..self.rpads.len() {
                if d <= GUARD {
                    break;
                }
                let a = self.rpad_aabb[k];
                let gap = d + BANK + 1.0e-6;
                if x < a[0] - gap || x > a[2] + gap || y < a[1] - gap || y > a[3] + gap {
                    continue;
                }
                d = d.min(rpad_distance(&self.rpads[k], x, y, 1.0) - BANK);
            }
            for k in 0..self.apads.len() {
                if d <= GUARD {
                    break;
                }
                d = d.min(rpad_distance(&self.apads[k], x, y, 1.0) - self.apads[k][7]);
            }
        }
        let wd = self.water_dist(x, y);
        d = d.min(wd - FLAT_WATER);
        d = (d - GUARD).max(0.0);
        let mut alt = altitude_at(&self.seed, x, y, wd);
        if self.seed.relief {
            alt += height(&self.seed, x, y);
        }
        if d == 0.0 {
            return alt;
        }
        let factor = self.regional_at(x, y);
        let dune = self.bilinear(&self.dune, x, y);
        let raw = if has_hills(&self.seed, x, y) { hills_raw(sh, x, y, dune, factor) } else { 0.0 };
        let h = soft_min(raw, HILL_CAP * d) * spawn_mask(x, y);
        let q = (road_d - GUARD - 160.0) / 100.0;
        let ditch = 8.0 * exp(-(q * q)) * (d / 100.0).min(1.0) * factor;
        (alt + h - ditch).max(0.0)
    }

    // The relief node (i, j): the chunk's own are kept, one just outside is worked out again, so that the normals and slopes on the
    // border see the neighbour's ground and not a copy of the edge.
    pub fn node(&self, i: i32, j: i32) -> f64 {
        let a = i - self.cx * 10;
        let b = j - self.cy * 10;
        if a < 0 || a > 10 || b < 0 || b > 10 {
            return self.relief_node(i, j);
        }
        self.nodes[(b * 11 + a) as usize]
    }

    // legacyFree: the nodes interpolated bilinearly.
    pub fn free(&self, x: f64, y: f64) -> f64 {
        let fi = (x / NODE).floor();
        let fj = (y / NODE).floor();
        let i = fi as i32;
        let j = fj as i32;
        let u = x / NODE - fi;
        let v = y / NODE - fj;
        // a node that weighs nothing is not asked for: outside the chunk it would be worked out for nothing
        let n10 = if u == 0.0 { 0.0 } else { self.node(i + 1, j) };
        let n01 = if v == 0.0 { 0.0 } else { self.node(i, j + 1) };
        let n11 = if u == 0.0 || v == 0.0 { 0.0 } else { self.node(i + 1, j + 1) };
        (self.node(i, j) * (1.0 - u) + n10 * u) * (1.0 - v) + (n01 * (1.0 - u) + n11 * u) * v
    }

    // The ground: the seed's, and where a placed house brings its own, that.
    pub fn ground(&self, x: f64, y: f64) -> f64 {
        let (g, pads) = self.lot_ground(x, y);
        if self.hpads.len() == 0 {
            return g;
        }
        self.house_ground(x, y, g, pads)
    }

    // The ground without the placed houses. At a house's middle it is the level that house gets (house_level, which keeps it), so one
    // context can say it for any place of its chunk.
    pub fn seed_ground(&self, x: f64, y: f64) -> f64 {
        self.lot_ground(x, y).0
    }

    // Blends the pads of the placed houses into the seed's ground `g`, where `pads` is the weight the seed's own pads have there: they
    // and the roads keep what is theirs. Each house's own level wins under it where the banks of two meet.
    fn house_ground(&self, x: f64, y: f64, g: f64, pads: f64) -> f64 {
        let mut cover = 0.0;
        let mut sum = 0.0;
        let mut weighted = 0.0;
        for k in 0..self.hpads.len() {
            let d = rpad_distance(&self.hpads[k], x, y, HOUSE_BANK);
            if d >= 1.0 {
                continue;
            }
            let w = 1.0 - smooth(d);
            let q = w / (1.0 - w + 1.0e-12);
            cover += w;
            sum += q;
            weighted += q * self.hpads[k][6];
        }
        if cover == 0.0 || sum == 0.0 {
            return g;
        }
        let level = weighted / sum;
        let road = ((self.road_near(x, y) - ROAD_HALF - HOUSE_ROAD) / HOUSE_ROAD_RISE).max(0.0).min(1.0);
        let s = (1.0 - pads.min(1.0)) * cover.min(1.0) * road;
        if s >= 1.0 {
            return level;
        }
        g + s * (level - self.free(x, y))
    }

    // legacyGround: the free field with the lot pads blended in (pads weigh 1 on the pad and 0 at the end of their bank), and the sum
    // of their weights.
    fn lot_ground(&self, x: f64, y: f64) -> (f64, f64) {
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
        let cx0 = (self.cx as f64) * CHUNK_F;
        let cy0 = (self.cy as f64) * CHUNK_F;
        let gap = BANK + 1.0e-6;
        if x >= cx0 - RPAD_LOCAL_MARGIN && x <= cx0 + CHUNK_F + RPAD_LOCAL_MARGIN && y >= cy0 - RPAD_LOCAL_MARGIN && y <= cy0 + CHUNK_F + RPAD_LOCAL_MARGIN {
            for m in 0..self.rpad_local.len() {
                let k = self.rpad_local[m];
                let a = self.rpad_aabb[k];
                if x < a[0] - gap || x > a[2] + gap || y < a[1] - gap || y > a[3] + gap {
                    continue;
                }
                let d = rpad_distance(&self.rpads[k], x, y, BANK);
                if d >= 1.0 {
                    continue;
                }
                let w = 1.0 - smooth(d);
                sum += w;
                weighted += w * self.rpads[k][6];
            }
        } else {
            for k in 0..self.rpads.len() {
                let a = self.rpad_aabb[k];
                if x < a[0] - gap || x > a[2] + gap || y < a[1] - gap || y > a[3] + gap {
                    continue;
                }
                let d = rpad_distance(&self.rpads[k], x, y, BANK);
                if d >= 1.0 {
                    continue;
                }
                let w = 1.0 - smooth(d);
                sum += w;
                weighted += w * self.rpads[k][6];
            }
        }
        for k in 0..self.apads.len() {
            let d = rpad_distance(&self.apads[k], x, y, self.apads[k][7]);
            if d >= 1.0 {
                continue;
            }
            let w = 1.0 - smooth(d);
            sum += w;
            weighted += w * self.apads[k][6];
        }
        if sum == 0.0 {
            return (free, 0.0);
        }
        if sum >= 1.0 {
            return (weighted / sum, sum);
        }
        (weighted + (1.0 - sum) * free, sum)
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
        let d = self.laid_depth(x, y);
        if d <= 0.0 {
            return 0.0;
        }
        if self.seed.sea && self.seed.island > 0 {
            let s = crate::island::sea_depth(&self.seed, x, y);
            if s >= d {
                return -crate::island::sea_floor(s);
            }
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
    // Distance to the nearest road centre line, interpolated from the nodes (1e4 when far). It holds right up to the chunk's far border, so two
    // chunks agree at the nodes they share: the ground's colour and a house's bank depend on it. Beyond the chunk: as at its border.
    pub fn road_near(&self, x: f64, y: f64) -> f64 {
        let a = clampi((x / NODE).floor() as i32 - self.cx * 10, 0, 9);
        let b = clampi((y / NODE).floor() as i32 - self.cy * 10, 0, 9);
        let u = (x / NODE - ((self.cx * 10 + a) as f64)).max(0.0).min(1.0);
        let v = (y / NODE - ((self.cy * 10 + b) as f64)).max(0.0).min(1.0);
        let at = (b * 11 + a) as usize;
        let n = &self.road_nodes;
        (n[at] * (1.0 - u) + n[at + 1] * u) * (1.0 - v) + (n[at + 11] * (1.0 - u) + n[at + 12] * u) * v
    }
}

impl Ctx {
    // Is (x, y) inside (or within a lot's reach of) the circle of an organic town? Lattice lots there give way to the town's own.
    pub fn in_organic(&self, x: f64, y: f64) -> bool {
        for i in 0..self.otowns.len() {
            let t = self.otowns[i];
            let dx = x - t[0];
            let dy = y - t[1];
            let r = t[2] + 700.0;
            if dx * dx + dy * dy < r * r {
                return true;
            }
        }
        false
    }

    // The organic towns near this chunk (the option is on): their plans are made (once) and what the chunk needs of them is
    // copied: the street pieces and lots that can matter to the height field, which reads 3 km beyond the chunk.
    fn add_organic(&mut self, seed: &Seed, cache: &mut Cache, cx: i32, cy: i32) {
        let x0 = (cx as f64) * CHUNK_F;
        let y0 = (cy as f64) * CHUNK_F;
        let x1 = x0 + CHUNK_F;
        let y1 = y0 + CHUNK_F;
        let rxa = region_of(floor_div(x0 as i32 - 10500, OMT));
        let rxb = region_of(floor_div(x1 as i32 + 10500, OMT));
        let rya = region_of(floor_div(y0 as i32 - 10500, OMT));
        let ryb = region_of(floor_div(y1 as i32 + 10500, OMT));
        for ry in rya..(ryb + 1) {
            for rx in rxa..(rxb + 1) {
                let t = town_at(seed, rx, ry);
                if !t.ok {
                    continue;
                }
                let tcx = (t.cx as f64) * OMT_F;
                let tcy = (t.cy as f64) * OMT_F;
                let r = organic_radius(&t);
                let ddx = (x0 - tcx).max(tcx - x1).max(0.0);
                let ddy = (y0 - tcy).max(tcy - y1).max(0.0);
                let dist = (ddx * ddx + ddy * ddy).sqrt();
                if dist >= r + 10500.0 {
                    continue;
                }
                self.otowns.push([tcx, tcy, r]);
                if dist >= r + 3700.0 {
                    continue;
                }
                let si = cache.org.slot(seed, &mut cache.lakes, &t);
                let plan = &cache.org.slots[si];
                for k in 0..plan.pieces.len() {
                    let p = plan.pieces[k];
                    let m = p.hw + 3500.0;
                    if p.x1.min(p.x2) - m > x1 || p.x1.max(p.x2) + m < x0 || p.y1.min(p.y2) - m > y1 || p.y1.max(p.y2) + m < y0 {
                        continue;
                    }
                    self.opieces.push(p);
                }
                for k in 0..plan.nodes.len() {
                    let n = plan.nodes[k];
                    let m = n.hw + 200.0;
                    if n.x + m < x0 || n.x - m > x1 || n.y + m < y0 || n.y - m > y1 {
                        continue;
                    }
                    self.onodes.push(n);
                }
                for k in 0..plan.gates.len() {
                    self.ostubs.push(plan.gates[k]);
                }
                for k in 0..plan.lots.len() {
                    let l = plan.lots[k];
                    if lot_near(&l, x0, y0, x1, y1, 4100.0) {
                        self.olots.push(l);
                        self.rpads.push(lot_pad(&l));
                    }
                }
            }
        }
    }

    // The roads of isleroads.rs that can matter to the height field, as `add_organic` takes the streets, their joints, and the lots beside them.
    fn add_laid(&mut self, net: &crate::isleroads::IsleRoads) {
        let x0 = (self.cx as f64) * CHUNK_F;
        let y0 = (self.cy as f64) * CHUNK_F;
        let x1 = x0 + CHUNK_F;
        let y1 = y0 + CHUNK_F;
        net.pieces_near(x0, y0, x1, y1, 3500.0, &mut self.opieces);
        net.nodes_near(x0, y0, x1, y1, 200.0, &mut self.onodes);
        let mut near_lots: Vec<OLot> = Vec::new();
        net.lots_near(x0, y0, x1, y1, 4100.0, &mut near_lots);
        for k in 0..near_lots.len() {
            let l = near_lots[k];
            self.olots.push(l);
            self.rpads.push(lot_pad(&l));
        }
        if let Some(lift) = &net.lift {
            for p in lift.pads() {
                if (p[0] - x0 - 500.0).abs().max((p[1] - y0 - 500.0).abs()) < 2000.0 {
                    self.rpads.push(p);
                }
            }
        }
        for p in net.standing() {
            if rpad_distance(&p, x0 + 500.0, y0 + 500.0, 1.0) < p[7] + 2000.0 {
                self.apads.push(p);
                self.yards.push(p);
            }
        }
        if let Some(p) = net.cleared() {
            if rpad_distance(&p, x0 + 500.0, y0 + 500.0, 1.0) < 2000.0 {
                self.yards.push(p); // (no ground is levelled for it: only nothing grows)
            }
        }
        if let Some(power) = &net.power {
            power.lanes(x0, y0, x1, y1, &mut self.lanes);
            for p in power.yard_pads() {
                if rpad_distance(&p, x0 + 500.0, y0 + 500.0, 1.0) < 2000.0 {
                    self.yards.push(p); // (nor for a transformer yard)
                }
            }
        }
    }

    // Is (x, y) under a power line, where the trees were felled for it?
    pub fn in_swath(&self, x: f64, y: f64) -> bool {
        crate::power::in_swath(&self.lanes, x, y)
    }

    // Precomputes world-space AABBs for `rpads` and collects the indices of pads near the chunk.
    fn build_rpad_index(&mut self) {
        self.rpad_aabb.clear();
        self.rpad_local.clear();
        let x0 = (self.cx as f64) * CHUNK_F - RPAD_LOCAL_MARGIN - BANK - 1.0;
        let y0 = (self.cy as f64) * CHUNK_F - RPAD_LOCAL_MARGIN - BANK - 1.0;
        let x1 = (self.cx as f64) * CHUNK_F + CHUNK_F + RPAD_LOCAL_MARGIN + BANK + 1.0;
        let y1 = (self.cy as f64) * CHUNK_F + CHUNK_F + RPAD_LOCAL_MARGIN + BANK + 1.0;
        for k in 0..self.rpads.len() {
            let r = self.rpads[k];
            let hx = r[4] * r[2].abs() + r[5] * r[3].abs();
            let hy = r[4] * r[3].abs() + r[5] * r[2].abs();
            let a = [r[0] - hx, r[1] - hy, r[0] + hx, r[1] + hy];
            self.rpad_aabb.push(a);
            if a[2] >= x0 && a[0] <= x1 && a[3] >= y0 && a[1] <= y1 {
                self.rpad_local.push(k);
            }
        }
    }

    // Is (x, y) farther than `clear` from every runway, apron and airfield track near this chunk? (No lot, tree or rock there.)
    pub fn air_clear(&self, x: f64, y: f64, clear: f64) -> bool {
        for k in 0..self.air.len() {
            if !self.air[k].clear_of(self.organic, x, y, clear) {
                return false;
            }
        }
        true
    }

    // Is (x, y) on a lot pad of the grid or an organic one (for what must stay off the houses)?
    pub fn on_pad(&self, x: f64, y: f64) -> bool {
        if let Some(s) = self.site {
            if (x - s.x).abs().max((y - s.y).abs()) < s.half + 80.0 {
                return true;
            }
        }
        for k in 0..self.npads {
            if pad_distance(&self.pads[k], x, y) < 1.0 {
                return true;
            }
        }
        let cx0 = (self.cx as f64) * CHUNK_F;
        let cy0 = (self.cy as f64) * CHUNK_F;
        let gap = BANK + 1.0e-6;
        if x >= cx0 - RPAD_LOCAL_MARGIN && x <= cx0 + CHUNK_F + RPAD_LOCAL_MARGIN && y >= cy0 - RPAD_LOCAL_MARGIN && y <= cy0 + CHUNK_F + RPAD_LOCAL_MARGIN {
            for m in 0..self.rpad_local.len() {
                let k = self.rpad_local[m];
                let a = self.rpad_aabb[k];
                if x < a[0] - gap || x > a[2] + gap || y < a[1] - gap || y > a[3] + gap {
                    continue;
                }
                if rpad_distance(&self.rpads[k], x, y, BANK) < 1.0 {
                    return true;
                }
            }
        } else {
            for k in 0..self.rpads.len() {
                let a = self.rpad_aabb[k];
                if x < a[0] - gap || x > a[2] + gap || y < a[1] - gap || y > a[3] + gap {
                    continue;
                }
                if rpad_distance(&self.rpads[k], x, y, BANK) < 1.0 {
                    return true;
                }
            }
        }
        for k in 0..self.yards.len() {
            if rpad_distance(&self.yards[k], x, y, BANK) < 1.0 {
                return true;
            }
        }
        false
    }
}
