// worldvk::trees - the distant forest (FANG_VK_TREES=1, with FANG_VK_FAR=1): stand-in trees beyond the chunks, one small shape drawn as
// instances (fangvk's draw_trees) on top of the far terrain. worldlib's farforest decides where the trees stand (a pure function of the seed,
// the tile and the far map); this file keeps the tiles: which are built, which are on the GPU, which are drawn.
//
// The tiles are 8 x 8 chunks. They live in a fixed square array that wraps (a tile has the slot its coordinates give modulo the width), so
// there is no hash table and the order of everything is a function of the camera's path. Each frame the tiles whose middle is within the radius
// (FANG_VK_TREES_KM, default 4, at most 8) of the camera and that are not wholly under real trees are wanted, each for the thinning band its
// distance gives; the wanted ones that are missing or were built for another band are built nearest first, a fixed number a frame
// (FANG_VK_TREES_RATE, default 2; a count and not a clock, so that a run is the same on every build; while the host fills the view before a
// measured run it is 60). A tile that is no longer wanted is released. A tile does not depend on which far map it was read from (a texel is
// the same in every map that holds it), so baking a new map does not touch it; a new seed (or the relief switch) drops them all.
//
// No double trees: tree.vert leaves out a stand-in whose chunk has real trees (the chunk view's square, within the detail radius), by the
// number `ring` that draw_trees passes; whole tiles that are covered are not built at all.

use std::time::Instant;

use fang::color::Color;
use fang::math::{cos, sin, Vec3, PI};
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{TreeInstance, Vertex};
use worldlib::farforest::{band_for, build_tile, tile_is_covered, TreeInst, SPAN_GU, TILE_CHUNKS, TILE_GU};
use worldlib::farmap::Layer;
use worldlib::game::Game;

use crate::{env_number, fail, micros, FarView};

const DEFAULT_KM: f64 = 4.0;
const MAX_KM: f64 = 8.0;
const DEFAULT_RATE: usize = 2; // tiles built in a frame
const FILL_RATE: usize = 60; // while the host fills the view
const SIDES: usize = 5; // the cones' sides
const RING_SHIFT: f32 = 32768.0; // tree.vert's ring number: square half-width * RING_SHIFT + the disc's squared radius

#[derive(Clone, Copy)]
struct Tile {
    tx: i32,
    ty: i32,
    band: i32,
    live: bool,
    mesh: Option<MeshId>,
    count: u32,
}

pub struct TreeField {
    pub radius: f64, // game units
    reach: i32,      // tiles from the camera's tile that the array has to hold each way
    w: i32,          // the array's width in tiles
    tiles: Vec<Tile>,
    sh: u32,
    relief: bool,
    seeded: bool,
    rate: usize,
    timing: bool,
    scratch: Vec<TreeInst>,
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
}

fn wrap(a: i32, w: i32) -> i32 {
    ((a % w) + w) % w
}

// The radius of the forest in kilometres: FANG_VK_TREES_KM (default 4, 0.5 to 8).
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

// The far plane the camera needs for the trees (renderer units): one plane for the chunks, the trees and the far ground.
pub fn far_plane() -> f32 {
    (radius_km() * 1000.0 / 3.0) as f32 + 30.0
}

impl TreeField {
    pub fn new(gpu: &mut Gpu, game: &Game) -> TreeField {
        let km = radius_km();
        let mut rate = DEFAULT_RATE;
        if let Some(n) = env_number("FANG_VK_TREES_RATE") {
            rate = (n.max(1) as usize).min(4000);
        }
        let timing = match std::env::var("FANG_VK_TIMING") {
            Ok(v) => v == "1",
            Err(_) => false,
        };
        let shape = tree_shape(game);
        if let Err(e) = gpu.trees_shape(&shape) {
            fail("trees_shape", e);
        }
        let radius = km * 1000.0 / 0.03;
        let reach = (radius / TILE_GU).ceil() as i32 + 1;
        let w = 2 * reach + 3;
        let blank = Tile { tx: 0, ty: 0, band: -1, live: false, mesh: None, count: 0 };
        eprintln!("worldvk: distant trees: stand-ins out to {} km in tiles of {} chunks ({} triangles each, {} bytes an instance), {} built a frame", km, TILE_CHUNKS, shape.len() / 3, fangvk::mesh::TREE_INSTANCE_BYTES, rate);
        TreeField {
            radius: radius,
            reach: reach,
            w: w,
            tiles: vec![blank; (w * w) as usize],
            sh: 0,
            relief: false,
            seeded: false,
            rate: rate,
            timing: timing,
            scratch: Vec::new(),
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
        self.tiles[slot] = Tile { tx: 0, ty: 0, band: -1, live: false, mesh: None, count: 0 };
    }

    // Between frames, before begin_frame: drops what is out of range, builds the nearest wanted tiles (a count a frame). `layer` is the far
    // map in use; `fill` is true while the host is filling the view.
    pub fn update(&mut self, gpu: &mut Gpu, game: &Game, layer: &Layer, fill: bool) {
        let t0 = Instant::now();
        self.frames += 1;
        let seed = game.world.seed;
        if !self.seeded || seed.sh != self.sh || seed.relief != self.relief {
            for s in 0..self.tiles.len() {
                self.release(gpu, s);
            }
            self.sh = seed.sh;
            self.relief = seed.relief;
            self.seeded = true;
        }
        let (px, py) = FarView::camera_xy(game);
        let ctx = (px / TILE_GU).floor() as i32;
        let cty = (py / TILE_GU).floor() as i32;
        let rad = game.world.radius;
        let d2 = (game.world.detail * game.world.detail).min(32767);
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
                let wanted = dist - half_diag < self.radius && !tile_is_covered(tx, ty, game.ccx, game.ccy, rad, d2);
                if !wanted {
                    if t.live && t.tx == tx && t.ty == ty {
                        self.release(gpu, s);
                    }
                    continue;
                }
                let band = band_for(dist);
                if t.live && t.tx == tx && t.ty == ty && t.band == band {
                    continue;
                }
                self.cands.push((dist, s, tx, ty, band));
            }
        }
        let n = if fill { FILL_RATE.max(self.rate) } else { self.rate };
        for _k in 0..n {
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
            self.build(gpu, game, layer, c.1, c.2, c.3, c.4);
        }
        let us = micros(t0);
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
                "worldvk: trees: update {} us a frame (the worst {}), {} tiles live, {} stand-ins live, {} built so far ({} tiles), {} drawn last frame",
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

    fn build(&mut self, gpu: &mut Gpu, game: &Game, layer: &Layer, slot: usize, tx: i32, ty: i32, band: i32) {
        let seed = game.world.seed;
        build_tile(&seed, layer, &game.world.pal, tx, ty, band, &mut self.scratch);
        self.release(gpu, slot);
        self.built_tiles += 1;
        self.built_trees += self.scratch.len() as u64;
        let mut mesh: Option<MeshId> = None;
        if !self.scratch.is_empty() {
            self.inst.clear();
            let mut lo: u16 = 65535;
            let mut hi: u16 = 0;
            for t in self.scratch.iter() {
                self.inst.push(TreeInstance { pos: [t.x, t.z, t.y, t.w], tint: [t.r, t.g, t.b, t.size] });
                lo = lo.min(t.y);
                hi = hi.max(t.y);
            }
            // a sphere round the tile's trees in the tile's own frame (renderer units): the square 80 across, the heights, a tree
            let half = (TILE_GU * 0.005) as f32;
            let rise = ((hi - lo) as f32) * 0.005;
            let center = Vec3::new(half, ((lo as f32) + (hi as f32)) * 0.005, half);
            let radius = (half * half * 2.0 + rise * rise).sqrt() + 8.5;
            match gpu.upload_trees(&self.inst, center, radius) {
                Ok(m) => mesh = Some(m),
                Err(e) => fail("upload_trees", e),
            }
        }
        self.tiles[slot] = Tile { tx: tx, ty: ty, band: band, live: true, mesh: mesh, count: self.scratch.len() as u32 };
        self.live_trees += self.scratch.len() as u64;
        self.live_tiles += 1;
    }

    // After the chunks are drawn: the tiles in view, one instanced draw each.
    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game) {
        let rad = game.world.radius;
        let d2 = (game.world.detail * game.world.detail).min(32767);
        let ring = (rad as f32) * RING_SHIFT + (d2 as f32);
        let mut drawn: u64 = 0;
        for s in 0..self.tiles.len() {
            let t = self.tiles[s];
            if !t.live {
                continue;
            }
            if let Some(m) = t.mesh {
                let off = Vec3::new((((t.tx as f64) * TILE_GU - game.ox) * 0.01) as f32, 0.0, (((t.ty as f64) * TILE_GU - game.oy) * 0.01) as f32);
                if gpu.draw_trees(m, off, ring) {
                    drawn += t.count as u64;
                }
            }
        }
        self.drawn_trees = drawn;
        self.sum_drawn += drawn;
        if drawn > self.max_drawn {
            self.max_drawn = drawn;
        }
    }

    pub fn report(&self) {
        let n = self.frames.max(1);
        eprintln!(
            "worldvk: distant trees: {} tiles built ({} stand-ins), {} tiles and {} stand-ins live at the end; building {} us a frame on average, the worst frame {} us ({} us after the first second, {} frames over 8 ms); drawn per frame (before the ring cull in the vertex shader): {} on average, {} at most (SPAN {} units)",
            self.built_tiles,
            self.built_trees,
            self.live_tiles,
            self.live_trees,
            self.sum_us / n,
            self.worst_us,
            self.worst_late_us,
            self.over8,
            self.sum_drawn / n,
            self.max_drawn,
            SPAN_GU * 0.01
        );
    }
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
