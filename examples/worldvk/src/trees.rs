// worldvk::trees - the distant forest (FANG_VK_TREES=1, with FANG_VK_FAR=1): stand-in trees beyond the chunks, one small shape drawn as
// instances (fangvk's draw_trees) on top of the far terrain. worldlib's farforest decides where the trees stand (a pure function of the seed,
// the tile and the far map); this file keeps the tiles: which are built, which are on the GPU, which are drawn.
//
// The tiles are 8 x 8 chunks. They live in a fixed square array that wraps (a tile has the slot its coordinates give modulo the width), so
// there is no hash table and the order of everything is a function of the camera's path. Each frame the tiles whose middle is within the radius
// (FANG_VK_TREES_KM, default 12, at most 16) of the camera and that are not wholly under real trees are wanted, each for the thinning band its
// distance gives; the wanted ones that are missing or were built for another band are built nearest first, a fixed number a frame
// (FANG_VK_TREES_RATE, default 2; a count and not a clock, so that a run is the same on every build; while the host fills the view before a
// measured run it is 60). A tile that is no longer wanted is released. A tile does not depend on which far map it was read from (a texel is
// the same in every map that holds it), so baking a new map does not touch it; a new seed (or the relief switch) drops them all.
//
// A tile reads airfields (and organic towns' plans) that cost milliseconds each the first time, several to a tile. Building does not do that
// work: a wanted tile whose things are not cached yet waits (`ready`, with worldlib's tile_ready), and at most one step of an airfield's
// placement (worldgen::airfield) or one town plan is made a frame, among the three kinds and only in a frame in which the chunk streaming
// took no such step ahead of need; other wanted tiles are built meanwhile. So a stand-in can appear some frames later, never different.
// While the host fills the view nothing waits.
//
// No double trees and no hole: every chunk of the view has its own trees (detailed, or the far variant's, which are the stand-in's shape
// where the real tree will be: scatter.rs), so tree.vert leaves out a stand-in whose chunk is in the square of chunks that are built right
// now (the view's square once streaming has caught up; smaller while it has not, so ground whose chunk is still missing keeps its
// stand-ins), by the number `ring` that draw_trees passes; whole tiles that are covered are not built at all. (Houses and roads go chunk
// by chunk instead: below.)
//
// The same code keeps the distant houses and the airfields' hangars (kind 1: worldlib's farhouses decides where they stand; the shape is a box with a gable roof, drawn by
// the same pipeline in tree.vert's house mode). They have no thinning bands (a house is drawn at its size at any distance), and every chunk of
// the view square has its real houses, detailed or not. A stand-in is left out exactly while the chunk that draws its real house is drawn
// (farhouses names that chunk; a house can reach into the next one, so a ring cannot say it): the tile keeps its records and uploads again,
// without those, whenever the set of its chunks in the draw list changes. So there is never both and never neither, and no such tile is
// dropped for being covered. The number `ring` then only tells tree.vert how far the depth pull of a house may reach: its square is the
// view's, and in the disc's place is the built square (for the stand-ins of chunks of the view that are still missing).
//
// And the distant roads (kind 2: worldlib's farroads decides where the flat strips of road, runway and apron lie; the shape is a flat quad,
// drawn in tree.vert's road mode). Every chunk of the view square draws its own roads, and a strip is cut so that it lies in one chunk (the
// one its middle is in): it is left out by that chunk, as the houses are. The kind has two radii: the tiles of the whole forest's radius are
// built, but those beyond FANG_VK_ROADS_KM (default 6, at most the forest's) get only the airfields' surfaces (their "band" is 1, 0 within).
// FANG_VK_ROADS=0 leaves the kind out (main.rs), and with it the airfield clearance the forest keeps.

use std::time::Instant;

use fang::color::Color;
use fang::math::{cos, sin, Vec3, PI};
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{TreeInstance, Vertex};
use worldlib::farforest::{band_for, build_tile, tile_is_covered, tile_ready, TreeInst, SPAN_GU, TILE_CHUNKS, TILE_GU};
use worldlib::farhouses;
use worldlib::farroads;
use worldlib::farmap::Layer;
use worldlib::game::Game;

use crate::{env_number, fail, micros, FarView};

const DEFAULT_KM: f64 = 12.0;
const DEFAULT_ROADS_KM: f64 = 6.0; // the radius of the ordinary roads (the airfields' surfaces go as far as the forest)
const MAX_KM: f64 = 16.0;
const DEFAULT_RATE: usize = 2; // tiles built in a frame
const FILL_RATE: usize = 60; // while the host fills the view
const MAX_WAIT: usize = 32; // the most tiles a kind passes over in a frame because their inputs are not cached
const SIDES: usize = 5; // the cones' sides
const NO_DISC: i32 = 32767; // the ring has no disc (tree.vert: a disc that holds every chunk of the square)
const RING_SHIFT: f32 = 32768.0; // tree.vert's ring number: square half-width * RING_SHIFT + the disc's squared radius

#[derive(Clone, Copy)]
struct Tile {
    tx: i32,
    ty: i32,
    band: i32,
    live: bool,
    mesh: Option<MeshId>,
    count: u32, // stand-ins built
    shown: u32, // of those, in the mesh
    drawn: u64, // houses and roads: the tile's chunks that were drawn when the mesh was uploaded (drawn_chunks)
}

pub struct TreeField {
    kind: usize, // 0 trees, 1 houses, 2 road strips
    organic: bool,
    pub radius: f64, // game units
    roads_radius: f64, // game units: kind 2 builds the ordinary roads of the tiles within this, the airfields only beyond
    pub clear_air: bool, // kind 0: leave the spots near an airfield's surfaces free, as the chunks do (on; a tile waits for its airfields)
    reach: i32,      // tiles from the camera's tile that the array has to hold each way
    w: i32,          // the array's width in tiles
    tiles: Vec<Tile>,
    sh: u32,
    relief: bool,
    seeded: bool,
    rate: usize,
    timing: bool,
    scratch: Vec<TreeInst>,
    kept: Vec<Vec<TreeInst>>, // houses and roads: each slot's records, and the chunk (of the tile) that draws each one's real thing
    owners: Vec<Vec<u8>>,
    scratch_owners: Vec<u8>,
    inst: Vec<TreeInstance>,
    cands: Vec<(f64, usize, i32, i32, i32)>,
    // counters (reported at exit; and every 120 frames with FANG_VK_TIMING=1)
    frames: u64,
    started: Instant, // for the statistics only (the first second is left out of the worst frame)
    pub built_tiles: u64,
    pub built_trees: u64,
    pub drawn_trees: u64, // this frame
    pub live_trees: u64,
    live_tiles: u64,
    build_us: u64, // this frame
    sum_us: u64,
    worst_us: u64,
    worst_late_us: u64, // the worst frame after the first second (and not while the host fills the view)
    over8: u64,         // frames after the first second with more than 8 ms of building
    sum_drawn: u64,
    max_drawn: u64,
    window_us: u64,
    window_frames: u64,
    window_worst: u64,
    made: u64,          // airfield steps and town plans made so that this kind's tiles could be built (not in the building times)
    worst_made_us: u64, // the longest of them
}

fn wrap(a: i32, w: i32) -> i32 {
    ((a % w) + w) % w
}

// The radius of the forest in kilometres: FANG_VK_TREES_KM (default 12, 0.5 to 16).
pub fn radius_km() -> f64 {
    let mut km = DEFAULT_KM;
    if let Ok(v) = std::env::var("FANG_VK_TREES_KM") {
        match v.trim().parse::<f64>() {
            Ok(n) => km = n.max(0.5).min(MAX_KM),
            Err(_) => eprintln!("worldvk: ignoring FANG_VK_TREES_KM={} (want kilometres)", v),
        }
    }
    km
}

// The radius of the ordinary roads in kilometres: FANG_VK_ROADS_KM (default 6, 0.5 to the forest's radius).
pub fn roads_km() -> f64 {
    let top = radius_km();
    let mut km = DEFAULT_ROADS_KM.min(top);
    if let Ok(v) = std::env::var("FANG_VK_ROADS_KM") {
        match v.trim().parse::<f64>() {
            Ok(n) => km = n.max(0.5).min(top),
            Err(_) => eprintln!("worldvk: ignoring FANG_VK_ROADS_KM={} (want kilometres)", v),
        }
    }
    km
}

// The far plane the camera needs for the trees (renderer units): one plane for the chunks, the trees and the far ground.
pub fn far_plane() -> f32 {
    (radius_km() * 1000.0 / 3.0) as f32 + 30.0
}

impl TreeField {
    pub fn new(gpu: &mut Gpu, game: &Game, kind: usize) -> TreeField {
        let km = radius_km();
        let mut rate = DEFAULT_RATE;
        if let Some(n) = env_number("FANG_VK_TREES_RATE") {
            rate = (n.max(1) as usize).min(4000);
        }
        let timing = match std::env::var("FANG_VK_TIMING") {
            Ok(v) => v == "1",
            Err(_) => false,
        };
        let shape = if kind == 0 {
            tree_shape(game)
        } else if kind == 1 {
            house_shape(game)
        } else {
            road_shape()
        };
        if let Err(e) = gpu.trees_shape(kind, &shape) {
            fail("trees_shape", e);
        }
        let radius = km * 1000.0 / 0.03;
        let rkm = roads_km();
        let reach = (radius / TILE_GU).ceil() as i32 + 1;
        let w = 2 * reach + 3;
        let blank = Tile { tx: 0, ty: 0, band: -1, live: false, mesh: None, count: 0, shown: 0, drawn: 0 };
        let name = if kind == 0 {
            "trees"
        } else if kind == 1 {
            "houses"
        } else {
            "roads"
        };
        eprintln!("worldvk: distant {}: stand-ins out to {} km in tiles of {} chunks ({} triangles each, {} bytes an instance), {} built a frame", name, km, TILE_CHUNKS, shape.len() / 3, fangvk::mesh::TREE_INSTANCE_BYTES, rate);
        if kind == 2 {
            eprintln!("worldvk: distant roads: streets and country roads out to {} km, runways, aprons and tracks to {} km", rkm, km);
        }
        TreeField {
            kind: kind,
            organic: false,
            radius: radius,
            roads_radius: rkm * 1000.0 / 0.03,
            clear_air: true,
            reach: reach,
            w: w,
            tiles: vec![blank; (w * w) as usize],
            sh: 0,
            relief: false,
            seeded: false,
            rate: rate,
            timing: timing,
            scratch: Vec::new(),
            kept: vec![Vec::new(); (w * w) as usize],
            owners: vec![Vec::new(); (w * w) as usize],
            scratch_owners: Vec::new(),
            inst: Vec::new(),
            cands: Vec::new(),
            frames: 0,
            started: Instant::now(),
            built_tiles: 0,
            built_trees: 0,
            drawn_trees: 0,
            live_trees: 0,
            live_tiles: 0,
            build_us: 0,
            sum_us: 0,
            worst_us: 0,
            worst_late_us: 0,
            over8: 0,
            sum_drawn: 0,
            max_drawn: 0,
            window_us: 0,
            window_frames: 0,
            window_worst: 0,
            made: 0,
            worst_made_us: 0,
        }
    }

    fn release(&mut self, gpu: &mut Gpu, slot: usize) {
        if let Some(m) = self.tiles[slot].mesh {
            gpu.release_mesh(m);
        }
        if self.tiles[slot].live {
            self.live_trees -= self.tiles[slot].count as u64;
            self.live_tiles -= 1;
        }
        self.tiles[slot] = Tile { tx: 0, ty: 0, band: -1, live: false, mesh: None, count: 0, shown: 0, drawn: 0 };
    }

    // Between frames, before begin_frame: drops what is out of range, builds the nearest wanted tiles (a count a frame). `layer` is the far
    // map in use; `fill` is true while the host is filling the view; `may_make` is the frame's one airfield step or town plan (see the header).
    pub fn update(&mut self, gpu: &mut Gpu, game: &mut Game, layer: &Layer, fill: bool, may_make: &mut bool) {
        let t0 = Instant::now();
        self.frames += 1;
        let seed = game.world.seed;
        if !self.seeded || seed.sh != self.sh || seed.relief != self.relief || game.world.organic != self.organic {
            for s in 0..self.tiles.len() {
                self.release(gpu, s);
            }
            self.sh = seed.sh;
            self.relief = seed.relief;
            self.organic = game.world.organic;
            self.seeded = true;
        }
        let (px, py) = FarView::camera_xy(game);
        let ctx = (px / TILE_GU).floor() as i32;
        let cty = (py / TILE_GU).floor() as i32;
        let (rad, d2) = self.ring_of(game);
        let w = self.w;

        // out of the array's window: gone
        for s in 0..self.tiles.len() {
            if self.tiles[s].live && ((self.tiles[s].tx - ctx).abs() > self.reach || (self.tiles[s].ty - cty).abs() > self.reach) {
                self.release(gpu, s);
            }
        }
        // the wanted tiles that are missing or built for another band
        self.cands.clear();
        let half_diag = 0.7072 * TILE_GU;
        for dy in -self.reach..(self.reach + 1) {
            for dx in -self.reach..(self.reach + 1) {
                let tx = ctx + dx;
                let ty = cty + dy;
                let s = (wrap(ty, w) * w + wrap(tx, w)) as usize;
                let mx = ((tx as f64) + 0.5) * TILE_GU - px;
                let my = ((ty as f64) + 0.5) * TILE_GU - py;
                let dist = (mx * mx + my * my).sqrt();
                let t = self.tiles[s];
                let wanted = dist - half_diag < self.radius && (self.kind != 0 || !tile_is_covered(tx, ty, game.ccx, game.ccy, rad, d2));
                if !wanted {
                    if t.live && t.tx == tx && t.ty == ty {
                        self.release(gpu, s);
                    }
                    continue;
                }
                let band = if self.kind == 0 {
                    band_for(dist)
                } else if self.kind == 2 && dist >= self.roads_radius {
                    1 // beyond the ordinary roads' radius: the airfields' surfaces only
                } else {
                    0
                };
                if t.live && t.tx == tx && t.ty == ty && t.band == band {
                    continue;
                }
                self.cands.push((dist, s, tx, ty, band));
            }
        }
        let n = if fill { FILL_RATE.max(self.rate) } else { self.rate };
        let mut built = 0usize;
        let mut waited = 0usize;
        let mut made_us: u64 = 0;
        while built < n && waited < MAX_WAIT {
            if self.cands.is_empty() {
                break;
            }
            // the nearest (ties: the lower slot, so the order is a function of the camera's path)
            let mut best = 0usize;
            for i in 1..self.cands.len() {
                let a = self.cands[i];
                let b = self.cands[best];
                if a.0 < b.0 || (a.0 == b.0 && a.1 < b.1) {
                    best = i;
                }
            }
            let c = self.cands.swap_remove(best);
            if !fill {
                let had = *may_make;
                let t = Instant::now();
                let ready = self.ready(game, c.2, c.3, c.4, may_make);
                if had && !*may_make {
                    made_us = micros(t);
                    self.made += 1;
                    self.worst_made_us = self.worst_made_us.max(made_us);
                }
                if !ready {
                    waited += 1;
                    continue;
                }
            }
            self.build(gpu, game, layer, c.1, c.2, c.3, c.4);
            built += 1;
        }
        // houses and roads: the tiles of which a chunk has come into the draw list, or left it, since their upload (main.rs has uploaded
        // the chunks of this frame's list before this is called, and the list does not change until the next frame)
        if self.kind != 0 {
            for s in 0..self.tiles.len() {
                let t = self.tiles[s];
                if !t.live {
                    continue;
                }
                let drawn = drawn_chunks(game, t.tx, t.ty);
                if drawn != t.drawn {
                    self.place(gpu, s, drawn);
                }
            }
        }
        let us = micros(t0).saturating_sub(made_us);
        self.build_us = us;
        self.sum_us += us;
        self.window_us += us;
        self.window_frames += 1;
        if us > self.window_worst {
            self.window_worst = us;
        }
        if us > self.worst_us {
            self.worst_us = us;
        }
        if self.started.elapsed().as_millis() > 1000 && !fill {
            if us > self.worst_late_us {
                self.worst_late_us = us;
            }
            if us > 8000 {
                self.over8 += 1;
            }
        }
        if self.timing && self.window_frames >= 120 {
            eprintln!(
                "worldvk: {}: update {} us a frame (the worst {}), {} tiles live, {} stand-ins live, {} built so far ({} tiles), {} drawn last frame",
                self.name(),
                self.window_us / self.window_frames,
                self.window_worst,
                self.live_tiles,
                self.live_trees,
                self.built_trees,
                self.built_tiles,
                self.drawn_trees
            );
            self.window_us = 0;
            self.window_frames = 0;
            self.window_worst = 0;
        }
    }

    // Are the airfields and town plans that `build` will read for this tile cached? (If not, maybe works on one: a step of a missing
    // airfield here, a town plan in farforest::tile_ready, which would place a whole airfield in the frame if it found one missing.)
    fn ready(&self, game: &mut Game, tx: i32, ty: i32, band: i32, may_make: &mut bool) -> bool {
        let seed = game.world.seed;
        let (air, margin) = if self.kind == 0 {
            // band 0 reads the organic towns' plans within 1800 units (farforest.rs: TileGround)
            (self.clear_air, if band == 0 { 1800.0 } else { -1.0 })
        } else if self.kind == 1 {
            (true, farhouses::PLAN_MARGIN)
        } else {
            (true, if band == 0 { farroads::PLAN_MARGIN } else { -1.0 })
        };
        if air {
            let x0 = (tx as f64) * TILE_GU;
            let y0 = (ty as f64) * TILE_GU;
            let c = &mut game.world.cache;
            if let Some(t) = c.air.missing(&seed, x0, y0, x0 + TILE_GU, y0 + TILE_GU) {
                if *may_make {
                    c.air.step(&seed, &mut c.towns, &mut c.lakes, &t);
                    *may_make = false;
                }
                return false;
            }
        }
        tile_ready(&seed, &mut game.world.cache, tx, ty, air, margin, may_make)
    }

    fn build(&mut self, gpu: &mut Gpu, game: &mut Game, layer: &Layer, slot: usize, tx: i32, ty: i32, band: i32) {
        let seed = game.world.seed;
        if self.kind == 0 {
            build_tile(&seed, &mut game.world.cache, layer, &game.world.pal, tx, ty, band, game.world.organic, self.clear_air, &mut self.scratch);
        } else if self.kind == 1 {
            farhouses::build_tile(&seed, &mut game.world.cache, layer, &game.world.pal, tx, ty, &mut self.scratch, &mut self.scratch_owners);
        } else {
            farroads::build_tile(&seed, &mut game.world.cache, layer, &game.world.pal, tx, ty, band == 0, &mut self.scratch);
        }
        self.release(gpu, slot);
        self.built_tiles += 1;
        self.built_trees += self.scratch.len() as u64;
        self.tiles[slot] = Tile { tx: tx, ty: ty, band: band, live: true, mesh: None, count: self.scratch.len() as u32, shown: 0, drawn: 0 };
        self.live_trees += self.scratch.len() as u64;
        self.live_tiles += 1;
        let mut drawn = 0u64;
        if self.kind != 0 {
            if self.kind == 2 {
                // a strip's chunk is its middle's (farroads cuts it so), which the record has
                self.scratch_owners.clear();
                for t in self.scratch.iter() {
                    let i = ((t.x & 4095) as f64 * farroads::POS_STEP / 1000.0) as u8;
                    let j = ((t.z & 4095) as f64 * farroads::POS_STEP / 1000.0) as u8;
                    self.scratch_owners.push(j.min(7) * 8 + i.min(7));
                }
            }
            self.kept[slot] = self.scratch.clone();
            self.owners[slot] = self.scratch_owners.clone();
            drawn = drawn_chunks(game, tx, ty);
        }
        self.place(gpu, slot, drawn);
    }

    // Uploads a slot's stand-ins: the trees' all of `scratch`, of houses and roads the kept ones whose chunk is not in `drawn`.
    fn place(&mut self, gpu: &mut Gpu, slot: usize, drawn: u64) {
        if let Some(m) = self.tiles[slot].mesh {
            gpu.release_mesh(m);
        }
        let by_chunk = self.kind != 0;
        let n = if by_chunk { self.kept[slot].len() } else { self.scratch.len() };
        self.inst.clear();
        let mut lo: u16 = 65535;
        let mut hi: u16 = 0;
        for k in 0..n {
            if by_chunk && (drawn >> self.owners[slot][k]) & 1 != 0 {
                continue;
            }
            let t = if by_chunk { self.kept[slot][k] } else { self.scratch[k] };
            self.inst.push(TreeInstance { pos: [t.x, t.z, t.y, t.w], tint: [t.r, t.g, t.b, t.size] });
            lo = lo.min(t.y);
            hi = hi.max(t.y);
        }
        let mut mesh: Option<MeshId> = None;
        if !self.inst.is_empty() {
            // a sphere round the tile's trees in the tile's own frame (renderer units): the square 80 across, the heights, a tree
            // (a house's frame starts MARGIN_GU out from the tile's corner, and a house or hangar is at most 12 units tall and 7 from its middle; a road
            // strip is at most 10 units from its middle, which is in the tile, and lifted a little more)
            let half = (TILE_GU * 0.005) as f32;
            let shift = if self.kind == 1 { (farhouses::MARGIN_GU * 0.01) as f32 } else { 0.0 };
            let slack = if self.kind == 2 { 11.0 } else { 8.5 };
            let rise = ((hi - lo) as f32) * 0.005;
            let center = Vec3::new(half + shift, ((lo as f32) + (hi as f32)) * 0.005, half + shift);
            let radius = (half * half * 2.0 + rise * rise).sqrt() + slack + shift;
            match gpu.upload_trees(&self.inst, center, radius) {
                Ok(m) => mesh = Some(m),
                Err(e) => fail("upload_trees", e),
            }
        }
        self.tiles[slot].mesh = mesh;
        self.tiles[slot].shown = self.inst.len() as u32;
        self.tiles[slot].drawn = drawn;
    }

    // After the chunks are drawn: the tiles in view, one instanced draw each.
    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game) {
        let (rad, d2) = self.ring_of(game);
        let ring = (rad as f32) * RING_SHIFT + (d2 as f32);
        let mut drawn: u64 = 0;
        for s in 0..self.tiles.len() {
            let t = self.tiles[s];
            if !t.live {
                continue;
            }
            if let Some(m) = t.mesh {
                let back = if self.kind == 1 { farhouses::MARGIN_GU } else { 0.0 };
                let off = Vec3::new((((t.tx as f64) * TILE_GU - back - game.ox) * 0.01) as f32, 0.0, (((t.ty as f64) * TILE_GU - back - game.oy) * 0.01) as f32);
                if gpu.draw_trees(self.kind, m, off, ring) {
                    drawn += t.shown as u64;
                }
            }
        }
        self.drawn_trees = drawn;
        self.sum_drawn += drawn;
        if drawn > self.max_drawn {
            self.max_drawn = drawn;
        }
    }

    fn name(&self) -> &'static str {
        if self.kind == 0 {
            "trees"
        } else if self.kind == 1 {
            "houses"
        } else {
            "roads"
        }
    }

    // The ring of the kind: the half-width in chunks of the square whose stand-ins are left out, and the squared radius of the disc
    // (none: see the header). Houses and roads leave nothing out in the shader: theirs is the view's square, the one the far pass is given,
    // and for the houses in the disc's place the built square's half-width (see the header).
    fn ring_of(&self, game: &Game) -> (i32, i32) {
        if self.kind == 0 {
            (built_square(game).max(0), NO_DISC)
        } else if self.kind == 1 {
            (game.world.radius, built_square(game).max(0))
        } else {
            (game.world.radius, 0)
        }
    }

    pub fn report(&self) {
        let n = self.frames.max(1);
        eprintln!(
            "worldvk: distant {}: {} tiles built ({} stand-ins), {} tiles and {} stand-ins live at the end; building {} us a frame on average, the worst frame {} us ({} us after the first second, {} frames over 8 ms); airfield steps and town plans made first: {} (the longest {} us, not in the building times); drawn per frame (before the ring cull in the vertex shader): {} on average, {} at most (SPAN {} units)",
            self.name(),
            self.built_tiles,
            self.built_trees,
            self.live_tiles,
            self.live_trees,
            self.sum_us / n,
            self.worst_us,
            self.worst_late_us,
            self.over8,
            self.made,
            self.worst_made_us,
            self.sum_drawn / n,
            self.max_drawn,
            SPAN_GU * 0.01
        );
    }
}

// Which of tile (tx, ty)'s 8 x 8 chunks are in this frame's draw list (bit row * 8 + column): the loaded ones of the view's square, as
// main.rs draws them.
fn drawn_chunks(game: &Game, tx: i32, ty: i32) -> u64 {
    let rad = game.world.radius;
    let x0 = tx * TILE_CHUNKS;
    let y0 = ty * TILE_CHUNKS;
    let mut bits = 0u64;
    if x0 > game.ccx + rad || x0 + TILE_CHUNKS <= game.ccx - rad || y0 > game.ccy + rad || y0 + TILE_CHUNKS <= game.ccy - rad {
        return bits;
    }
    for j in 0..TILE_CHUNKS {
        for i in 0..TILE_CHUNKS {
            let cx = x0 + i;
            let cy = y0 + j;
            if (cx - game.ccx).abs() <= rad && (cy - game.ccy).abs() <= rad && game.world.has(cx, cy) {
                bits |= 1u64 << (j * TILE_CHUNKS + i);
            }
        }
    }
    bits
}

// The half-width (in chunks) of the largest square round the camera's chunk in which every chunk is built: the view's radius when nothing
// is missing, less while the streaming is behind (-1: not even the camera's own chunk).
fn built_square(game: &Game) -> i32 {
    let rad = game.world.radius;
    let mut miss = rad + 1;
    for dy in -rad..(rad + 1) {
        for dx in -rad..(rad + 1) {
            let d = dx.abs().max(dy.abs());
            if d < miss && !game.world.has(game.ccx + dx, game.ccy + dy) {
                miss = d;
            }
        }
    }
    miss - 1
}

// The one shape every stand-in is drawn as, in the units tree.vert expects: crown radius 1 across and height 1 up, the foot at 0. Two
// flat cones (a pine's layers) of five sides, shaded grey so that the instance's colour tints it, the lower one a little darker:
// ten triangles with their own face normals. Winding is made to face outwards by the faces' own normals.
fn tree_shape(_game: &Game) -> Vec<Vertex> {
    let mut v: Vec<Vertex> = Vec::new();
    cone(&mut v, -0.03, 1.0, 0.62, Color::rgb(214, 214, 214));
    cone(&mut v, 0.40, 0.64, 1.0, Color::rgb(255, 255, 255));
    v
}

fn cone(out: &mut Vec<Vertex>, y0: f32, r: f32, y1: f32, col: Color) {
    let apex = Vec3::new(0.0, y1, 0.0);
    for i in 0..SIDES {
        let a0 = 2.0 * PI * (i as f32) / (SIDES as f32);
        let a1 = 2.0 * PI * ((i + 1) as f32) / (SIDES as f32);
        let b0 = Vec3::new(r * cos(a0), y0, r * sin(a0));
        let b1 = Vec3::new(r * cos(a1), y0, r * sin(a1));
        let mut n = (b0 - apex).cross(b1 - apex).normalized();
        let outward = Vec3::new(b0.x + b1.x, 0.0, b0.z + b1.z);
        let mut p1 = b0;
        let mut p2 = b1;
        if n.dot(outward) < 0.0 {
            n = Vec3::new(-n.x, -n.y, -n.z);
            p1 = b1;
            p2 = b0;
        }
        out.push(Vertex::new(apex, n, col));
        out.push(Vertex::new(p1, n, col));
        out.push(Vertex::new(p2, n, col));
    }
}

// The one shape every distant house and hangar is drawn as, in the units tree.vert's house mode expects: x and z from -1 to 1 (half the
// width, half the depth), y 0 at the floor, 1 at the eaves and 2 at the ridge (along x). The walls and gables (alpha 255: the record's tint
// colours them), and the two slopes four times, once in each roof colour of the palette (alpha = its index: the house mode keeps the
// record's). Twenty-six triangles, ten of them drawn twice over for nothing, each wound so that its own normal faces outwards.
fn house_shape(game: &Game) -> Vec<Vertex> {
    let wall = [255u8, 255, 255, 255];
    let mut v: Vec<Vertex> = Vec::new();
    // front and back walls (z = 1, -1), then the sides (x = 1, -1) with their gables
    let p = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
    face(&mut v, [p(-1.0, 0.0, 1.0), p(1.0, 0.0, 1.0), p(1.0, 1.0, 1.0)], p(0.0, 0.0, 1.0), wall);
    face(&mut v, [p(-1.0, 0.0, 1.0), p(1.0, 1.0, 1.0), p(-1.0, 1.0, 1.0)], p(0.0, 0.0, 1.0), wall);
    face(&mut v, [p(-1.0, 0.0, -1.0), p(1.0, 0.0, -1.0), p(1.0, 1.0, -1.0)], p(0.0, 0.0, -1.0), wall);
    face(&mut v, [p(-1.0, 0.0, -1.0), p(1.0, 1.0, -1.0), p(-1.0, 1.0, -1.0)], p(0.0, 0.0, -1.0), wall);
    for s in [1.0f32, -1.0f32].iter() {
        let x = *s;
        face(&mut v, [p(x, 0.0, -1.0), p(x, 0.0, 1.0), p(x, 1.0, 1.0)], p(x, 0.0, 0.0), wall);
        face(&mut v, [p(x, 0.0, -1.0), p(x, 1.0, 1.0), p(x, 1.0, -1.0)], p(x, 0.0, 0.0), wall);
        face(&mut v, [p(x, 1.0, -1.0), p(x, 1.0, 1.0), p(x, 2.0, 0.0)], p(x, 0.0, 0.0), wall);
    }
    // the two slopes: normals (0, 1, +-1) in the unit shape
    for k in 0..4 {
        let c = game.world.pal.roofs[k];
        let roof = [c.r, c.g, c.b, k as u8];
        for s in [1.0f32, -1.0f32].iter() {
            let z = *s;
            face(&mut v, [p(-1.0, 1.0, z), p(1.0, 1.0, z), p(1.0, 2.0, 0.0)], p(0.0, 1.0, z), roof);
            face(&mut v, [p(-1.0, 1.0, z), p(1.0, 2.0, 0.0), p(-1.0, 2.0, 0.0)], p(0.0, 1.0, z), roof);
        }
    }
    v
}

// The one shape every road strip is drawn as, in the units tree.vert's road mode expects: a flat quad, x (along the strip) and z (across)
// from -1 to 1, y 0, facing up; two triangles. Its colour is the record's tint.
fn road_shape() -> Vec<Vertex> {
    let mut v: Vec<Vertex> = Vec::new();
    let p = |x: f32, z: f32| Vec3::new(x, 0.0, z);
    let up = Vec3::new(0.0, 1.0, 0.0);
    let col = [255u8, 255, 255, 255];
    face(&mut v, [p(-1.0, -1.0), p(1.0, -1.0), p(1.0, 1.0)], up, col);
    face(&mut v, [p(-1.0, -1.0), p(1.0, 1.0), p(-1.0, 1.0)], up, col);
    v
}

// One triangle with the normal `n` (the direction it faces, not necessarily unit), wound to agree with it.
fn face(out: &mut Vec<Vertex>, t: [Vec3; 3], n: Vec3, col: [u8; 4]) {
    let geo = (t[1] - t[0]).cross(t[2] - t[0]);
    let mut a = t[1];
    let mut b = t[2];
    if geo.dot(n) < 0.0 {
        a = t[2];
        b = t[1];
    }
    let nn = n.normalized();
    let mk = |p: Vec3| Vertex { pos: [p.x, p.y, p.z], normal: [snorm(nn.x), snorm(nn.y), snorm(nn.z), 0], color: col };
    out.push(mk(t[0]));
    out.push(mk(a));
    out.push(mk(b));
}

fn snorm(v: f32) -> i8 {
    let c = v.max(-1.0).min(1.0);
    (c * 127.0 + if c < 0.0 { -0.5 } else { 0.5 }) as i8
}
