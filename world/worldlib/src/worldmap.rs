// worldmap - what the map on M shows (worldvk's map.rs draws it): the ground, the lakes, the roads, the houses, the runways and the
// towns with their names, in world coordinates. Everything comes from the functions the world itself is made of (the road lattice, the
// organic towns' plans, the lakes' shapes, the airfields' places), so what is on the map is where the map says. No drawing in here.
//
// A Sheet covers half as much again as the view it was made for, each way, so the view can move on it for a while. Baker makes one in
// steps: a call of `step` does a bounded amount of work, counted and not timed, so that opening the map does not hold up a frame and a
// scripted run gets the same map every time. The runways come last, at the pace AirCache places them.
//
// No part of a view is ever empty: a new sheet has a rough ground over the whole of it from its first step on. The last finished sheet of
// every zoom is kept, and while there is nothing to do for the view the ones to the next zooms are made, so that they are there when wanted.
//
// The houses are those the edit file leaves and places. The seed's are all kept and the removed ones marked, so that a map that is open
// while houses change (Sheet::follow) is right again without being made anew.
//
// How much is on it depends on the zoom (ZOOMS, metres from the middle to the edge): houses to 2 km, streets to 4 km, beyond that the
// country roads only; lakes in their true shape to 2 km, as discs beyond; neither lakes (two pixels) nor runways at the widest.

use fang::color::Color;
use worldgen::airbase;
use worldgen::airfield::{Airfield, HALF_LEN, HALF_WID};
use worldgen::biome::biome_weights;
use worldgen::edits::{self, Edits};
use worldgen::hash::Seed;
use worldgen::island::{coast_dist, on_land, BEACH, SURF};
use worldgen::islerivers::IsleRivers;
use worldgen::isleroads::{surface, IsleRoads};
use worldgen::places::{Spot, PARK_FROM};
use worldgen::organic::half_of;
use worldgen::relief;
use worldgen::roads::{connector, hub, is_large, lattice_of, lot_at, organic_radius, region_of, town_at, Lattice, Town, TownCache, KIND_STREET, LOT_SLOPE, OMT_F, ROAD_HW, TOWN_REGION, VILLAGE, WN};
use worldgen::upland::gentle;
use worldgen::townname::town_name;
use worldgen::clearings::open;
use worldgen::zones::{candidate, forest_score, lake_with, LakeCache, Lobes, CAND_LAKE, FOREST_THRESHOLD, REGION};

use crate::landmarks::named;
use crate::town::{grid_spec_of, house_gone, organic_spec_of, placed_spec, HouseSpec};
use crate::world::World;

pub const METRE: f64 = 1.0 / 0.03; // game units
pub const ZOOMS: [f64; 5] = [750.0, 2000.0, 4000.0, 8000.0, 16000.0]; // metres from the middle of the view to its edge
pub const HOUSES_TO: usize = 1; // the widest zoom with houses, and with the lakes' true shapes
const STREETS_TO: usize = 2;
const RUNWAYS_TO: usize = 3; // and lakes
pub const GRID: i32 = 72; // cells of the ground across a view
const MARGIN: f64 = 1.5; // the sheet's half width, of the view's
const SPAN: f64 = (TOWN_REGION as f64) * OMT_F; // a town region
const DISC: f64 = 0.6; // a far lake is drawn as a disc of this much of its bounding circle

// Work of one call of `step`.
const GROUND_ROWS: i32 = 12;
pub const ROUGH: i32 = 5; // cells of the ground to one of the rough ground, which is made at once: some 530 corners, less than half of what GROUND_ROWS are
const WINDOWS: i32 = 24; // of the road lattice
const REGIONS: i32 = 24; // town regions: a name, two country roads
const LAKE_REGIONS: i32 = 1500; // looked at ...
const LAKES: i32 = 24; // ... of which at most this many placed
const SHAPES: i32 = 1; // ... or shaped (2 to 4 ms)

pub const ROAD_COUNTRY: u8 = 0;
pub const ROAD_STREET: u8 = 1;
pub const ROAD_RUNWAY: u8 = 2;
pub const BUILDING: u8 = 3;
pub const COAST: u8 = 4;
pub const STREAM: u8 = 5;
pub const ROAD_MAJOR: u8 = 6; // a highway, a gravel road, a dirt track (organic::OPiece::road)
pub const ROAD_GRAVEL: u8 = 7;
pub const ROAD_TRACK: u8 = 8;
pub const FENCE: u8 = 9; // of an airfield's compound

// A straight strip from (x0, y0) to (x1, y1), `hw` to each side.
#[derive(Clone, Copy)]
pub struct Strip {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub hw: f64,
    pub kind: u8,
}

pub struct House {
    pub body: Strip, // from the back to the front
    lot: [f64; 2],   // the middle of its lot
    grid: bool,      // a lot of the lattice: it gives way to an airfield
    spec: HouseSpec, // what a removal is asked about (town.rs house_gone)
    pub gone: bool,  // a removal took it (Sheet::follow)
}

pub const LANDMARK: i32 = -1; // one of the places an island has one of (worldgen::places)
pub const CITY: i32 = 3; // a large town (worldgen::roads::with_large)

pub struct Place {
    pub x: f64,
    pub y: f64,
    pub class: i32, // roads::HAMLET, VILLAGE or TOWN, or CITY or LANDMARK
    pub name: String,
}

pub struct Sheet {
    pub zoom: usize,
    pub cx: f64, // its middle
    pub cy: f64,
    pub half: f64, // half its width, game units
    pub cell: f64, // the ground: (n + 1) x (n + 1) corners, `cell` apart, from (gx, gy) on, row by row
    pub gx: f64,
    pub gy: f64,
    pub n: i32,
    pub ground: Vec<Color>,
    pub rough: Vec<Color>, // the same with cells ROUGH times as wide, rough_n(n) + 1 corners a side: until the ground is whole
    stage: i32,
    at: i32, // within the stage
    shore: Vec<f64>, // on an island: how far each corner is from the shore, below 0 at sea
    pub water: Vec<[f64; 4]>, // rectangles x0, y0, x1, y1
    pub discs: Vec<[f64; 3]>, // x, y, radius
    pub streams: Vec<Strip>, // rivers
    pub roads: Vec<Strip>,
    pub houses: Vec<House>, // the seed's
    pub placed: Vec<Strip>, // those the edit file places
    pub places: Vec<Place>, // the largest first
    sh: u32, // the world it is of
    relief: bool,
    island: u32,
    rivers: bool,
    organic: bool,
    laid: bool,
    stamp: u32,    // World::edits_stamp as the houses were last marked
    marked: usize, // and how many of the seed's have been
}

impl Sheet {
    // Marks the seed's houses that are gone, those that came since the last time, and all of them after the edits changed; and then
    // lists the placed ones again.
    fn follow(&mut self, stamp: u32, edits: &Edits) {
        if self.stamp != stamp {
            self.stamp = stamp;
            self.marked = 0;
            self.placed.clear();
            if self.zoom <= HOUSES_TO {
                for p in edits.places.iter() {
                    if p.kind == edits::HOUSE {
                        self.placed.push(house(&placed_spec(p, 0.0), false).body);
                    }
                }
            }
        }
        // (the airfields take some away as they are found)
        for k in self.marked.min(self.houses.len())..self.houses.len() {
            let h = &mut self.houses[k];
            h.gone = house_gone(edits, &h.spec);
        }
        self.marked = self.houses.len();
    }

    // Is every corner of the ground there?
    pub fn whole(&self) -> bool {
        self.stage > GROUND
    }

    // How wide the cells are that it can be drawn with by now.
    fn grain(&self) -> f64 {
        if self.whole() { self.cell } else { self.cell * (ROUGH as f64) }
    }

    // Is the view of `half` round (x, y) on it?
    pub fn covers(&self, x: f64, y: f64, half: f64) -> bool {
        (x - self.cx).abs() + half <= self.half && (y - self.cy).abs() + half <= self.half
    }
    fn of_world(&self, w: &World) -> bool {
        self.sh == w.seed.sh && self.relief == w.seed.relief && self.island == w.seed.island && self.rivers == w.seed.rivers && self.organic == w.organic && self.laid == w.seed.laid()
    }
}

// The lakes and rivers of the rolling land that lie on the sheet: the lakes as rows of rectangles, wider rows the wider the view.
fn fresh_water(s: &mut Sheet, net: &IsleRivers) -> bool {
    let step = [1i32, 2, 4, 8, 16][s.zoom.min(4)]; // nodes of the ground, 100 units apart
    let (x0, y0, x1, y1) = (s.cx - s.half, s.cy - s.half, s.cx + s.half, s.cy + s.half);
    let at = |i: i32| (i as f64) * 100.0;
    for q in 0..net.pools.len() {
        let p = &net.pools[q];
        if at(p.i0) > x1 || at(p.j0) > y1 || at(p.i0 + p.w) < x0 || at(p.j0 + p.h) < y0 {
            continue;
        }
        let r = 0.5 * at(step);
        let mut j = p.j0;
        while j < p.j0 + p.h {
            let mut from = -1;
            let mut i = p.i0;
            while i < p.i0 + p.w + step {
                let wet = p.has(i, j);
                if wet && from == -1 {
                    from = i - p.i0;
                }
                if !wet && from != -1 {
                    s.water.push([at(p.i0 + from) - r, at(j) - r, at(i - step) + r, at(j) + r]);
                    from = -1;
                }
                i += step;
            }
            j += step;
        }
    }
    for k in 0..net.segs.len() {
        let g = &net.segs[k];
        if g.lake || g.a[0].min(g.b[0]) > x1 || g.a[1].min(g.b[1]) > y1 || g.a[0].max(g.b[0]) < x0 || g.a[1].max(g.b[1]) < y0 {
            continue;
        }
        s.streams.push(Strip { x0: g.a[0], y0: g.a[1], x1: g.b[0], y1: g.b[1], hw: 0.5 * (g.ha + g.hb), kind: STREAM });
    }
    true
}

const GROUND: i32 = 0;
const ROADS: i32 = 1;
const PLANS: i32 = 2; // organic towns
const NAMES: i32 = 3;
const WATER: i32 = 4;
const RUNWAYS: i32 = 5;
const DONE: i32 = 6;

// Cells of the rough ground a side, for n of the ground.
pub fn rough_n(n: i32) -> i32 {
    (n + ROUGH - 1) / ROUGH
}

pub struct Baker {
    done: Vec<Option<Sheet>>, // the last finished one of every zoom (but for its runways)
    part: Vec<Option<Sheet>>, // and the one being made, or left when another zoom was wanted before it was finished
    making: usize, // the zoom that is being worked on, ZOOMS.len() if none is
    zoom: usize, // of the last step
    // its own, so that a wide map does not push what the chunks need out of the world's
    towns: TownCache,
    lakes: LakeCache,
    lobes: Lobes,
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn byte(v: f64) -> u8 {
    v.max(0.0).min(255.0) as u8
}

// The regions of `span` that reach into the sheet, `more` beyond it: the first, and how many a side.
fn regions(middle: f64, half: f64, span: f64, more: i32) -> (i32, i32) {
    let a = ((middle - half) / span).floor() as i32 - more;
    let b = ((middle + half) / span).floor() as i32 + more;
    (a, b - a + 1)
}

// How near an airfield, and how near an organic town's circle, the world leaves a lot of the lattice out (Ctx::new in terrain.rs).
const AIR_CLEAR: f64 = 1100.0;
const TOWN_CLEAR: f64 = 700.0;

// A house as a strip along its depth.
fn house(s: &HouseSpec, grid: bool) -> House {
    let ax = s.lcx - s.fy * s.shift;
    let ay = s.lcy + s.fx * s.shift;
    let back = s.front_b - s.d;
    let body = Strip { x0: ax + s.fx * back, y0: ay + s.fy * back, x1: ax + s.fx * s.front_b, y1: ay + s.fy * s.front_b, hw: s.w * 0.5, kind: BUILDING };
    House { body: body, lot: [s.lcx, s.lcy], grid: grid, spec: *s, gone: false }
}

impl Baker {
    pub fn new() -> Baker {
        Baker { done: vec![None, None, None, None, None], part: vec![None, None, None, None, None], making: ZOOMS.len(), zoom: 0, towns: TownCache::of(16, 16), lakes: LakeCache::new(), lobes: Lobes::new() }
    }

    // The finished sheet to draw for a view round (x, y) as wide as `zoom`'s, or somewhat wider or narrower: that zoom's; else a wider one the whole
    // view is on; else a nearer one.
    pub fn shown(&self, x: f64, y: f64, zoom: usize) -> Option<&Sheet> {
        if let Some(s) = &self.done[zoom] {
            if s.covers(x, y, 0.0) {
                return Some(s);
            }
        }
        if let Some(s) = self.wider(x, y, ZOOMS[zoom] * METRE, zoom + 1) {
            return Some(s);
        }
        for k in 0..zoom {
            if let Some(s) = &self.done[zoom - 1 - k] {
                if s.covers(x, y, 0.0) {
                    return Some(s);
                }
            }
        }
        None
    }

    // What to draw for a view `half` wide each way, the lowest first: `shown`'s sheet, and where that does not reach the edges of the view the
    // nearest finished one that does under it, or if there is none, of the others the one with the finest ground.
    pub fn layers(&self, x: f64, y: f64, half: f64, zoom: usize) -> Vec<&Sheet> {
        let mut out = Vec::new();
        let top = self.shown(x, y, zoom);
        if !top.map_or(false, |s| s.covers(x, y, half)) {
            let mut found = self.wider(x, y, half, 0);
            let unfinished = found.is_none();
            for z in 0..ZOOMS.len() {
                if let Some(s) = self.part[z].as_ref().filter(|s| s.covers(x, y, half)) {
                    // (a wide one with all of its ground is often finer than the rough ground of a nearer one)
                    if unfinished && found.map_or(true, |f| s.grain() < f.grain()) {
                        found = Some(s);
                    }
                }
            }
            if let Some(s) = found {
                out.push(s);
            }
        }
        if let Some(s) = top {
            out.push(s);
        }
        if out.is_empty() {
            // (nothing reaches all the edges: what there is for this zoom)
            if let Some(s) = &self.part[zoom] {
                out.push(s);
            }
        }
        out
    }

    fn wider(&self, x: f64, y: f64, half: f64, from: usize) -> Option<&Sheet> {
        for z in from..ZOOMS.len() {
            if let Some(s) = &self.done[z] {
                if s.covers(x, y, half) {
                    return Some(s);
                }
            }
        }
        None
    }

    // Is all of the last step's view there but the runways, and those too?
    pub fn on_show(&self) -> bool {
        self.done[self.zoom].is_some() && self.making != self.zoom
    }
    pub fn finished(&self) -> bool {
        self.on_show() && self.done[self.zoom].as_ref().map_or(false, |s| s.stage == DONE)
    }

    // Once a frame while the map is open: a little of what the view round (x, y) needs, or if it has all of it, of what the other zooms do.
    pub fn step(&mut self, world: &mut World, x: f64, y: f64, zoom: usize) {
        self.zoom = zoom;
        for z in 0..ZOOMS.len() {
            if self.done[z].as_ref().map_or(false, |s| !s.of_world(world)) {
                self.done[z] = None;
            }
            if self.part[z].as_ref().map_or(false, |s| !s.of_world(world)) {
                self.part[z] = None;
            }
        }
        let ready = self.has(x, y, zoom);
        if ready && self.done[zoom].as_ref().map_or(false, |s| s.stage == RUNWAYS) {
            // it is on show by now, the runways are added to it as they are found
            self.making = ZOOMS.len();
            self.runways(zoom, world);
        } else {
            self.making = if ready { self.ahead(world, x, y, zoom) } else { zoom };
            if self.making < ZOOMS.len() {
                self.work(world, x, y);
            }
        }
        for z in 0..ZOOMS.len() {
            for s in [self.done[z].as_mut(), self.part[z].as_mut()] {
                if let Some(s) = s {
                    s.follow(world.edits_stamp, &world.cache.edits);
                }
            }
        }
    }

    // Is there a finished sheet for the whole view round (x, y)?
    fn has(&self, x: f64, y: f64, zoom: usize) -> bool {
        self.done[zoom].as_ref().map_or(false, |s| s.covers(x, y, ZOOMS[zoom] * METRE))
    }

    // The zoom to make a sheet for while the view needs nothing: the next wider, the next nearer, then the others that are wider. On the endless
    // continent only those without streets: the plans of its towns would push out of the world's caches what the chunks need.
    fn ahead(&self, world: &World, x: f64, y: f64, zoom: usize) -> usize {
        let least = if world.seed.laid() { 0 } else { STREETS_TO + 1 };
        let last = ZOOMS.len();
        let order = [zoom + 1, if zoom > 0 { zoom - 1 } else { last }, zoom + 2, zoom + 3, zoom + 4];
        for k in 0..order.len() {
            let z = order[k];
            if z >= least && z < last && !self.has(x, y, z) {
                return z;
            }
        }
        last
    }

    fn runways(&mut self, zoom: usize, world: &mut World) {
        if let Some(mut s) = self.done[zoom].take() {
            self.runway(&mut s, world);
            self.done[zoom] = Some(s);
        }
    }

    // A step of the sheet that is being made, which begins if there is none for the view round (x, y).
    fn work(&mut self, world: &mut World, x: f64, y: f64) {
        let z = self.making;
        let old = self.part[z].take().filter(|s| s.covers(x, y, ZOOMS[z] * METRE));
        let mut s = match old {
            Some(s) => s,
            None => self.begin(world, x, y, z),
        };
        let over = match s.stage {
            GROUND => self.ground(&mut s, &world.seed),
            ROADS => self.roads(&mut s, world),
            PLANS => self.plans(&mut s, world),
            NAMES => self.names(&mut s, &world.seed),
            _ => match world.cache.network(&world.seed) {
                Some(net) => fresh_water(&mut s, net),
                None => self.water(&mut s, &world.seed),
            },
        };
        if over {
            s.stage += 1;
            s.at = 0;
        }
        if s.stage == RUNWAYS {
            self.done[z] = Some(s);
            self.making = ZOOMS.len();
        } else {
            self.part[z] = Some(s);
        }
    }

    fn begin(&mut self, world: &World, x: f64, y: f64, zoom: usize) -> Sheet {
        let view = ZOOMS[zoom] * METRE;
        let half = view * MARGIN;
        let cell = 2.0 * view / (GRID as f64);
        // on whole cells of the world, so that a new sheet has the same colours in the same places
        let gx = ((x - half) / cell).floor() * cell;
        let gy = ((y - half) / cell).floor() * cell;
        let n = (2.0 * half / cell).ceil() as i32 + 1;
        let mut rough = Vec::new();
        let wide = cell * (ROUGH as f64);
        for j in 0..(rough_n(n) + 1) {
            for i in 0..(rough_n(n) + 1) {
                rough.push(self.colour(&world.seed, zoom, wide, gx + (i as f64) * wide, gy + (j as f64) * wide).0);
            }
        }
        Sheet {
            zoom: zoom,
            cx: x,
            cy: y,
            half: half,
            cell: cell,
            gx: gx,
            gy: gy,
            n: n,
            ground: Vec::new(),
            rough: rough,
            stage: GROUND,
            at: 0,
            shore: Vec::new(),
            water: Vec::new(),
            discs: Vec::new(),
            streams: Vec::new(),
            roads: Vec::new(),
            houses: Vec::new(),
            placed: Vec::new(),
            places: Vec::new(),
            stamp: world.edits_stamp.wrapping_sub(1),
            marked: 0,
            sh: world.seed.sh,
            relief: world.seed.relief,
            island: world.seed.island,
            rivers: world.seed.rivers,
            organic: world.organic,
            laid: world.seed.laid(),
        }
    }

    // A corner of the ground with cells as wide as `cell`, and how far it is from the shore. Muted greens and browns by biome, darker woods, bare
    // mountains lit from the north-west; the island's beach and the sea round it.
    fn colour(&mut self, seed: &Seed, zoom: usize, cell: f64, x: f64, y: f64) -> (Color, f64) {
        let soft = [0.12, 0.3, 0.6, 0.9, 1.2][zoom]; // how gradually woods begin: far off they would be a chequerboard
        // the share of land here: the cells the shore runs through are in between, the line on it is `coast`'s
        let shore = if seed.island > 0 { coast_dist(seed, x, y) } else { 1.0e12 };
        let land = (shore / cell + 0.5).max(0.0).min(1.0);
        let deep = (-shore / SURF).max(0.0).min(1.0);
        let sea = [mix(84.0, 40.0, deep), mix(136.0, 78.0, deep), mix(166.0, 114.0, deep)];
        if land <= 0.0 {
            return (Color::rgb(byte(sea[0]), byte(sea[1]), byte(sea[2])), shore);
        }
        let w = biome_weights(seed, x, y);
        let mut c = [
            w.temperate * 112.0 + w.swamp * 84.0 + w.desert * 158.0,
            w.temperate * 130.0 + w.swamp * 106.0 + w.desert * 140.0,
            w.temperate * 88.0 + w.swamp * 88.0 + w.desert * 102.0,
        ];
        // the woods have edges and copses finer than a cell: the share of four points round the corner
        let mut wood = 0.0;
        for k in 0..4 {
            let ex = if k & 1 != 0 { 0.3 } else { -0.3 } * cell;
            let ey = if k & 2 != 0 { 0.3 } else { -0.3 } * cell;
            wood += ((forest_score(seed, &mut self.lobes, x + ex, y + ey) - FOREST_THRESHOLD) / soft + 0.5).max(0.0).min(1.0) * 0.125 * (1.0 - open(seed, x + ex, y + ey));
        }
        c = [mix(c[0], 48.0, wood), mix(c[1], 80.0, wood), mix(c[2], 46.0, wood)];
        if seed.relief {
            let h = relief::height(seed, x, y);
            if h > 10.0 {
                let t = (h / 26000.0).min(1.0);
                c = [mix(c[0], 172.0, t), mix(c[1], 160.0, t), mix(c[2], 144.0, t)];
                let rise = (relief::height(seed, x + cell, y) + relief::height(seed, x, y + cell) - 2.0 * h) / cell;
                let light = (1.0 + 0.55 * rise).max(0.55).min(1.35);
                c = [c[0] * light, c[1] * light, c[2] * light];
            }
        }
        if shore < BEACH {
            let sand = (1.5 - 1.5 * shore.max(0.0) / BEACH).min(1.0) * (BEACH / cell).min(1.0);
            c = [mix(c[0], 206.0, sand), mix(c[1], 190.0, sand), mix(c[2], 142.0, sand)];
            c = [mix(sea[0], c[0], land), mix(sea[1], c[1], land), mix(sea[2], c[2], land)];
        }
        (Color::rgb(byte(c[0]), byte(c[1]), byte(c[2])), shore)
    }

    fn ground(&mut self, s: &mut Sheet, seed: &Seed) -> bool {
        for _k in 0..GROUND_ROWS {
            if s.at > s.n {
                break;
            }
            let y = s.gy + (s.at as f64) * s.cell;
            for i in 0..(s.n + 1) {
                let (c, shore) = self.colour(seed, s.zoom, s.cell, s.gx + (i as f64) * s.cell, y);
                s.ground.push(c);
                if seed.island > 0 {
                    s.shore.push(shore);
                }
            }
            s.at += 1;
        }
        if s.at > s.n && seed.island > 0 {
            coast(s);
        }
        s.at > s.n
    }

    // To STREETS_TO the lattice, window by window; beyond it nothing here (`names` lays the country roads). The windows are as far apart as
    // the cells inside their border are many, so that every lot and every segment is one window's.
    fn roads(&mut self, s: &mut Sheet, world: &mut World) -> bool {
        if let Some(net) = world.cache.laid(&world.seed) {
            lay_net(s, net, &world.seed);
            return true;
        }
        if s.zoom > STREETS_TO {
            return true;
        }
        let seed = &world.seed;
        let step = WN - 2;
        let (x0, nx) = regions(s.cx, s.half, OMT_F * (step as f64), 0);
        let (y0, ny) = regions(s.cy, s.half, OMT_F * (step as f64), 0);
        for _k in 0..WINDOWS {
            if s.at >= nx * ny {
                break;
            }
            let lat = lattice_of(seed, &mut self.towns, world.organic, (x0 + s.at % nx) * step - 1, (y0 + s.at / nx) * step - 1);
            s.at += 1;
            lay(&lat, &mut s.roads);
            if s.zoom > HOUSES_TO {
                continue;
            }
            for j in 1..(WN - 1) {
                for i in 1..(WN - 1) {
                    let l = lot_at(seed, &lat, lat.x0 + i, lat.y0 + j);
                    if l.ok && on_land(seed, (l.x as f64) * OMT_F, (l.y as f64) * OMT_F, BEACH + 600.0) && gentle(seed, (l.x as f64) * OMT_F, (l.y as f64) * OMT_F, 480.0, LOT_SLOPE) && !world.cache.river_at_lot(seed, (l.x as f64) * OMT_F, (l.y as f64) * OMT_F) && !(world.organic && self.in_town(seed, l.x, l.y)) {
                        if seed.civic && !world.organic && worldgen::civic::park(worldgen::civic::grid(seed, &mut world.cache.towns, &mut world.cache.districts, &l)) {
                            continue;
                        }
                        s.houses.push(house(&grid_spec_of(seed, &l, 0.0), true));
                    }
                }
            }
        }
        s.at >= nx * ny
    }

    // Is a cell of the lattice in the circle of its region's town (organic towns)?
    fn in_town(&mut self, seed: &Seed, x: i32, y: i32) -> bool {
        let t = self.towns.town(seed, region_of(x), region_of(y));
        if !t.ok {
            return false;
        }
        let dx = ((x - t.cx) as f64) * OMT_F;
        let dy = ((y - t.cy) as f64) * OMT_F;
        let r = organic_radius(&t) + TOWN_CLEAR;
        dx * dx + dy * dy < r * r
    }

    // The streets and houses of the organic towns, a town a call, or three steps of a plan that is not there yet.
    fn plans(&mut self, s: &mut Sheet, world: &mut World) -> bool {
        if !world.organic || s.zoom > STREETS_TO {
            return true;
        }
        let (x0, nx) = regions(s.cx + SPAN * 0.5, s.half, SPAN, 0);
        let (y0, ny) = regions(s.cy + SPAN * 0.5, s.half, SPAN, 0);
        while s.at < nx * ny {
            let t = self.towns.town(&world.seed, x0 + s.at % nx, y0 + s.at / nx);
            if t.ok {
                for _k in 0..3 {
                    if !world.cache.org.is_cached(&world.seed, t.tx, t.ty) {
                        world.cache.org.step(&world.seed, &mut world.cache.lakes, &t);
                    }
                }
                if !world.cache.org.is_cached(&world.seed, t.tx, t.ty) {
                    return false;
                }
            }
            s.at += 1;
            if !t.ok {
                continue;
            }
            let i = world.cache.org.slot(&world.seed, &mut world.cache.lakes, &t);
            let plan = &world.cache.org.slots[i];
            for k in 0..plan.pieces.len() {
                let p = plan.pieces[k];
                s.roads.push(Strip { x0: p.x1, y0: p.y1, x1: p.x2, y1: p.y2, hw: p.hw, kind: ROAD_STREET });
            }
            for k in 0..plan.gates.len() {
                let g = plan.gates[k];
                s.roads.push(Strip { x0: g.gx, y0: g.gy, x1: (g.kx as f64) * OMT_F, y1: (g.ky as f64) * OMT_F, hw: ROAD_HW, kind: ROAD_COUNTRY });
            }
            if s.zoom <= HOUSES_TO {
                for k in 0..plan.lots.len() {
                    if world.seed.civic && worldgen::civic::park(plan.lots[k].civic) {
                        continue;
                    }
                    s.houses.push(house(&organic_spec_of(&world.seed, &plan.lots[k]), false));
                }
            }
            break;
        }
        s.at >= nx * ny
    }

    // The towns, and where the lattice is not on the sheet the country roads from hub to hub.
    fn names(&mut self, s: &mut Sheet, seed: &Seed) -> bool {
        // a region's town is within it, and its roads go to the next hubs east and south: a region more on the near sides
        let (x0, nx) = regions(s.cx + SPAN * 0.5, s.half, SPAN, 1);
        let (y0, ny) = regions(s.cy + SPAN * 0.5, s.half, SPAN, 1);
        for _k in 0..REGIONS {
            if s.at >= nx * ny {
                break;
            }
            let tx = x0 + s.at % nx;
            let ty = y0 + s.at / nx;
            s.at += 1;
            let t = self.towns.town(seed, tx, ty);
            if t.ok {
                let class = if is_large(&t) { CITY } else { t.class };
                let p = Place { x: (t.cx as f64) * OMT_F, y: (t.cy as f64) * OMT_F, class: class, name: town_name(seed, tx, ty).to_english() };
                let mut k = s.places.len();
                while k > 0 && s.places[k - 1].class < class {
                    k -= 1;
                }
                s.places.insert(k, p);
            }
            if s.zoom > STREETS_TO && !seed.laid() {
                let a = hub(seed, tx, ty);
                for way in 0..2 {
                    let b = if way == 0 { hub(seed, tx + 1, ty) } else { hub(seed, tx, ty + 1) };
                    let runs = connector(seed, a.0, a.1, b.0, b.1, way == 0);
                    for q in 0..runs.n {
                        let r = runs.r[q];
                        if r[0] != r[2] || r[1] != r[3] {
                            s.roads.push(Strip { x0: (r[0] as f64) * OMT_F, y0: (r[1] as f64) * OMT_F, x1: (r[2] as f64) * OMT_F, y1: (r[3] as f64) * OMT_F, hw: ROAD_HW, kind: ROAD_COUNTRY });
                        }
                    }
                }
            }
        }
        s.at >= nx * ny
    }

    fn water(&mut self, s: &mut Sheet, seed: &Seed) -> bool {
        if s.zoom > RUNWAYS_TO {
            return true;
        }
        let (x0, nx) = regions(s.cx, s.half, REGION, 0);
        let (y0, ny) = regions(s.cy, s.half, REGION, 0);
        let near = s.zoom <= HOUSES_TO;
        let mut left = if near { SHAPES } else { LAKES };
        for _k in 0..LAKE_REGIONS {
            if s.at >= nx * ny || left == 0 {
                break;
            }
            let rx = x0 + s.at % nx;
            let ry = y0 + s.at / nx;
            s.at += 1;
            if candidate(seed, rx, ry).kind != CAND_LAKE {
                continue;
            }
            left -= 1;
            if near {
                let i = self.lakes.slot(seed, rx, ry);
                let shape = &self.lakes.s[i];
                if shape.has {
                    for r in 0..shape.rects.len() {
                        s.water.push(shape.rects[r]);
                    }
                }
            } else if let Some(l) = lake_with(seed, &mut self.towns, rx, ry) {
                s.discs.push([l.x, l.y, l.r * DISC]);
            }
        }
        s.at >= nx * ny
    }

    // One town's airfield a call if its place is known, else a step towards it (about 3 ms: airfield.rs).
    fn runway(&mut self, s: &mut Sheet, world: &mut World) {
        let (x0, nx) = regions(s.cx + SPAN * 0.5, s.half, SPAN, 1);
        let (y0, ny) = regions(s.cy + SPAN * 0.5, s.half, SPAN, 1);
        if s.zoom > RUNWAYS_TO || !world.airfield {
            s.stage = DONE;
            return;
        }
        while s.at < nx * ny {
            let t: Town = town_at(&world.seed, x0 + s.at % nx, y0 + s.at / nx);
            if !t.ok || t.class < VILLAGE {
                s.at += 1;
                continue;
            }
            let c = &mut world.cache;
            if !c.air.is_cached(&world.seed, t.tx, t.ty) {
                c.air.step(&world.seed, &mut c.towns, &mut c.lakes, &t);
                return;
            }
            let af: Airfield = c.air.get(&world.seed, &mut c.towns, &mut c.lakes, &t);
            s.at += 1;
            if af.ok {
                let a = af.world(-HALF_LEN, 0.0);
                let b = af.world(HALF_LEN, 0.0);
                s.roads.push(Strip { x0: a.0, y0: a.1, x1: b.0, y1: b.1, hw: HALF_WID, kind: ROAD_RUNWAY });
                let organic = world.organic;
                s.houses.retain(|h| !h.grid || af.clear_of(organic, h.lot[0], h.lot[1], AIR_CLEAR));
                if af.fenced {
                    compound(s, &world.seed, &af, &world.cache.air.fixed);
                }
            }
        }
        s.stage = DONE;
    }
}

// An airfield's compound: its fence and its buildings.
fn compound(s: &mut Sheet, seed: &Seed, af: &Airfield, all: &Vec<Airfield>) {
    let mut sides = Vec::new();
    airbase::stretches(af, &mut sides);
    for i in 0..sides.len() {
        let r = sides[i];
        let p = airbase::at(af, r[0], r[1]);
        let q = airbase::at(af, r[2], r[3]);
        s.roads.push(Strip { x0: p.0, y0: p.1, x1: q.0, y1: q.1, hw: 0.0, kind: FENCE });
    }
    // (the island's airfields, so that two that run into each other show what stands)
    let mut air = Vec::new();
    for i in 0..all.len() {
        if all[i].ok {
            air.push(all[i]);
        }
    }
    let mut specs = Vec::new();
    crate::airbase::huts(&air, af, &mut specs);
    if let Some(l) = airbase::barracks_lot(af, &air) {
        specs.push(organic_spec_of(seed, &l));
    }
    for i in 0..specs.len() {
        s.houses.push(house(&specs[i], false));
    }
}

// The shore as a line, whatever its shape (bays, lagoons, islets): through every cell of the ground with land and sea at its corners, from
// where one side of the cell crosses it to where another does.
fn coast(s: &mut Sheet) {
    let wide = s.n + 1;
    for j in 0..s.n {
        for i in 0..s.n {
            // the corners in turn round the cell
            let round = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let mut from = (0.0, 0.0);
            let mut half = false; // a crossing waits for its other end
            for k in 0..4 {
                let a = round[k];
                let b = round[(k + 1) % 4];
                let da = s.shore[(a.1 * wide + a.0) as usize];
                let db = s.shore[(b.1 * wide + b.0) as usize];
                if (da > 0.0) == (db > 0.0) {
                    continue;
                }
                let t = da / (da - db);
                let x = s.gx + ((a.0 as f64) + ((b.0 - a.0) as f64) * t) * s.cell;
                let y = s.gy + ((a.1 as f64) + ((b.1 - a.1) as f64) * t) * s.cell;
                if half {
                    s.roads.push(Strip { x0: from.0, y0: from.1, x1: x, y1: y, hw: 0.0, kind: COAST });
                }
                half = !half;
                from = (x, y);
            }
        }
    }
    s.shore = Vec::new();
}

// The places an island has one of: their names, the floors over the water and the park's way.
fn landmarks(s: &mut Sheet, net: &IsleRoads) {
    for n in named(net) {
        if (n.x - s.cx).abs() < s.half && (n.y - s.cy).abs() < s.half {
            s.places.push(Place { x: n.x, y: n.y, class: LANDMARK, name: n.name.to_string() });
        }
    }
    let places = &net.places;
    let mut strip = |at: &Spot, a0: f64, a1: f64, o: f64, hw: f64| {
        let (p, q) = (at.at(a0, o), at.at(a1, o));
        s.roads.push(Strip { x0: p.0, y0: p.1, x1: q.0, y1: q.1, hw: hw, kind: ROAD_STREET });
    };
    if let Some(p) = &places.park {
        strip(&p.at, PARK_FROM, p.terraces[4].a1, 0.0, 150.0);
    }
    for q in places.quays.iter() {
        for d in q.decks.iter() {
            strip(&q.at, d.a0, d.a1, (d.o0 + d.o1) * 0.5, (d.o1 - d.o0) * 0.5);
        }
    }
}

// The roads of an island that has its own (isleroads.rs), the lesser under the greater, in fewer pieces the wider the view, and the houses
// along them.
fn lay_net(s: &mut Sheet, net: &IsleRoads, seed: &Seed) {
    let step = [1usize, 1, 2, 4, 6][s.zoom.min(4)];
    let (x0, y0, x1, y1) = (s.cx - s.half, s.cy - s.half, s.cx + s.half, s.cy + s.half);
    for turn in 0..4 {
        let road = 4 - turn as u8;
        let kind = [ROAD_STREET, ROAD_MAJOR, ROAD_COUNTRY, ROAD_GRAVEL, ROAD_TRACK][road as usize];
        for i in 0..net.roads.len() {
            let r = &net.roads[i];
            if surface(r.cls) != road {
                continue;
            }
            let last = r.pts.len() - 1;
            let mut k = 0;
            while k < last {
                let to = (k + step).min(last);
                let (a, b) = (r.pts[k], r.pts[to]);
                k = to;
                if a[0].max(b[0]) < x0 || a[0].min(b[0]) > x1 || a[1].max(b[1]) < y0 || a[1].min(b[1]) > y1 {
                    continue;
                }
                s.roads.push(Strip { x0: a[0], y0: a[1], x1: b[0], y1: b[1], hw: half_of(road), kind: kind });
            }
        }
    }
    if net.civic {
        landmarks(s, net);
    }
    if s.zoom <= HOUSES_TO {
        for i in 0..net.lots.len() {
            let l = &net.lots[i];
            // (nobody has put the hut over the bunker on a map)
            if l.px > x0 && l.px < x1 && l.py > y0 && l.py < y1 && l.civic != worldgen::civic::BUNKER_SHED {
                s.houses.push(house(&organic_spec_of(seed, l), false));
            }
        }
    }
}

// The segments that start in a window's inside as strips, those in one line joined.
fn lay(lat: &Lattice, out: &mut Vec<Strip>) {
    for along in 0..2 {
        for line in 1..(WN - 1) {
            let mut from = 0; // where the run began, 0: there is none
            let mut street = false;
            for k in 1..WN {
                let (x, y) = if along == 0 { (lat.x0 + k, lat.y0 + line) } else { (lat.x0 + line, lat.y0 + k) };
                let kind = lat.at(x, y);
                let on = kind != 0;
                // a run ends before a gap, at the window's edge and where a street becomes a country road
                if from > 0 && (!on || k == WN - 1 || (kind == KIND_STREET) != street) {
                    let to = if on { k } else { k - 1 };
                    if to > from {
                        let back = ((to - from) as f64) * OMT_F;
                        let ex = ((if on { x } else if along == 0 { x - 1 } else { x }) as f64) * OMT_F;
                        let ey = ((if on { y } else if along == 1 { y - 1 } else { y }) as f64) * OMT_F;
                        let (bx, by) = if along == 0 { (ex - back, ey) } else { (ex, ey - back) };
                        out.push(Strip { x0: bx, y0: by, x1: ex, y1: ey, hw: ROAD_HW, kind: if street { ROAD_STREET } else { ROAD_COUNTRY } });
                    }
                    from = 0;
                }
                if on && from == 0 {
                    from = k;
                    street = kind == KIND_STREET;
                }
            }
        }
    }
}
