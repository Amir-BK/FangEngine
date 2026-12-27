// worldvk::housemesh - the real buildings beyond the chunk view: for each chunk with buildings within FANG_VK_HOUSE_KM of the camera
// (default 3 km, 0: none, at most 6) one mesh of its closed houses, made by the code that makes the chunk's (worldlib's farbuildings.rs),
// so that a building keeps its model all the way out; only beyond that do the stand-in boxes take over (trees.rs, kind 1). As landmarks.rs
// does it for the sites' towers, a piece is drawn exactly while its chunk is not, with the distant things' depth.
//
// Which chunks have buildings the stand-ins' tiles say (each record names the chunk that draws the real one). A piece is held from the time
// it is made until its chunk is KEEP times the radius away, the chunks of the view included: the piece is there when one of them leaves it.
// While one is held, TreeField::meshed says so and the tile leaves that chunk's boxes out: never both, never neither. The missing pieces are
// made nearest first, those of chunks that are not drawn before the others, a count a frame and not a clock (all at once while the host fills
// the view), and only when the lake shapes and town plans they read are in the caches. A piece whose chunk an edit has touched, or whose
// houses' front doors have been left otherwise, is made again and drawn as it was until then; another world drops them all.

use std::time::Instant;

use fang::math::Vec3;
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_batch, TreeInstance, Vertex, VERTEX_BYTES};
use worldlib::doors::Doors;
use worldlib::farbuildings;
use worldlib::farforest::{lakes_ready, tile_ready, TILE_CHUNKS};
use worldlib::farhouses::PLAN_MARGIN;
use worldlib::farmap::Layer;
use worldlib::game::Game;
use worldlib::town::{house_centre, HouseSpec};

use crate::trees::{chunk_drawn, TreeField};
use crate::{fail, micros, FarView};

const DEFAULT_KM: f64 = 3.0;
const MAX_KM: f64 = 6.0;
const KEEP: f64 = 1.1; // a piece is let go beyond so many times the radius
const PIECES: usize = 2; // the most pieces made in a frame,
const BUILDINGS: usize = 6; // and no more once they hold so many buildings
const MAX_WAIT: usize = 16; // the most chunks passed over in a frame because their inputs are not cached
const SCAN_STEP: f64 = 1000.0; // game units the camera moves before the wanted chunks are looked at again

struct Piece {
    cx: i32,
    cy: i32,
    mesh: Option<MeshId>,   // none: the chunk turned out to have no building
    record: Option<MeshId>, // its floor and how far the far ground is above that (tree.vert's landmark mode)
    mid: Vec3,              // its middle from its chunk's corner, renderer units
    radius: f32,
    stale: bool,
    lots: Vec<(f64, f64)>, // its buildings' lots, which name them (doors.rs)
    doors: u64,            // those of them that show an open front door (open_doors)
    tris: u32,
}

pub struct HouseMeshes {
    radius: f64, // game units, 0: off
    w: i32,      // the array's width in chunks
    at: Vec<Option<Piece>>, // by the chunk's coordinates modulo the width
    held: Vec<usize>,       // the slots that are taken
    cands: Vec<(f64, i32, i32)>, // chunks to make a piece for, the next one last
    listed: Vec<(i32, i32)>,
    scanned: bool,
    scan_at: (f64, f64, i32, i32, u64), // the camera, its chunk and the tiles built, when the wanted chunks were listed
    world: (u32, bool, bool),           // World::epoch, houses and doors.worked
    edits: u32,                         // World::edits_stamp the pieces have seen
    doors: u64,                         // open_doors of every record
    verts: Vec<Vertex>,
    // counters (reported at exit)
    built: u64,
    pieces: u64, // with a mesh, now
    tris: u64,   // in them
    most_tris: u64,
    most_pieces: u64,
    frames: u64,
    drawn: u64,     // this frame
    drawn_sum: u64,
    drawn_most: u64,
    started: Instant,
    sum_us: u64,
    worst_us: u64, // the worst frame after the first second and not while the host fills the view
    over2: u64,    // frames after the first second with more than 2 ms
}

fn radius_km() -> f64 {
    let mut km = if crate::offline::on() { MAX_KM } else { DEFAULT_KM };
    if let Ok(v) = std::env::var("FANG_VK_HOUSE_KM") {
        match v.trim().parse::<f64>() {
            Ok(n) => km = n.max(0.0).min(MAX_KM),
            Err(_) => eprintln!("worldvk: ignoring FANG_VK_HOUSE_KM={} (want kilometres)", v),
        }
    }
    km
}

// A number for the front doors that stand open or broken and the holes in the roofs among those of `lots` (all of them if `lots` is none): it changes when one does.
fn open_doors(doors: &Doors, lots: Option<&Vec<(f64, f64)>>) -> u64 {
    let mut sum = 0u64;
    for r in doors.list.iter() {
        if !r.front || !(r.open || r.hp <= 0.0) {
            continue;
        }
        if lots.map_or(true, |l| l.iter().any(|p| p.0 == r.lot_x && p.1 == r.lot_y)) {
            sum = sum.wrapping_add((r.lot_x.to_bits() ^ r.lot_y.to_bits().rotate_left(17)) | 1);
        }
    }
    for r in doors.roofs.iter() {
        if lots.map_or(true, |l| l.iter().any(|p| p.0 == r.lot_x && p.1 == r.lot_y)) {
            sum = sum.wrapping_add((r.lot_x.to_bits() ^ r.a.to_bits().rotate_left(29) ^ r.f.to_bits().rotate_left(43) ^ r.lot_y.to_bits().rotate_left(9)) | 1);
        }
    }
    sum
}

// The floor of a piece and how far the far map's ground rises above its buildings' floors, both game units: tree.vert pulls the depth of
// the whole piece by the two, and no less than any house of it needs with the highest floor and the largest rise.
fn floor_and_rise(lots: &Vec<HouseSpec>, layer: &Layer) -> (u16, u16) {
    let (mut floor, mut rise) = (0.0f64, 0.0f64);
    for s in lots.iter() {
        let at = s.base - 10.0;
        floor = floor.max(at);
        let (x, y) = house_centre(s);
        if let Some(g) = layer.ground_at(x, y) {
            rise = rise.max(g.h - at);
        }
    }
    (floor.min(65535.0) as u16, rise.ceil().min(65535.0) as u16)
}

impl HouseMeshes {
    pub fn new() -> HouseMeshes {
        let radius = radius_km() * 1000.0 / 0.03;
        let w = 2 * ((radius * KEEP / 1000.0).ceil() as i32) + 5;
        let mut at: Vec<Option<Piece>> = Vec::new();
        if radius > 0.0 {
            for _ in 0..(w * w) {
                at.push(None);
            }
            eprintln!("worldvk: distant buildings: the chunks' own meshes out to {} km, at most {} chunks a frame", radius_km(), PIECES);
        }
        HouseMeshes { radius: radius, w: w, at: at, held: Vec::new(), cands: Vec::new(), listed: Vec::new(), scanned: false, scan_at: (0.0, 0.0, 0, 0, 0), world: (0, false, false), edits: 0, doors: 0, verts: Vec::new(), built: 0, pieces: 0, tris: 0, most_tris: 0, most_pieces: 0, frames: 0, drawn: 0, drawn_sum: 0, drawn_most: 0, started: Instant::now(), sum_us: 0, worst_us: 0, over2: 0 }
    }

    fn slot(&self, cx: i32, cy: i32) -> usize {
        (cy.rem_euclid(self.w) * self.w + cx.rem_euclid(self.w)) as usize
    }

    // Lets the piece of a slot go (it stays in `held` until the caller takes it out).
    fn release(&mut self, gpu: &mut Gpu, houses: &mut TreeField, slot: usize) {
        if let Some(p) = self.at[slot].take() {
            if let Some(m) = p.mesh {
                gpu.release_mesh(m);
                self.pieces -= 1;
                self.tris -= p.tris as u64;
                houses.meshed.set(p.cx, p.cy, false);
            }
            if let Some(r) = p.record {
                gpu.release_mesh(r);
            }
        }
    }

    // Makes (or makes again) the piece of chunk (cx, cy) and returns the number of its buildings.
    fn make(&mut self, gpu: &mut Gpu, game: &mut Game, houses: &mut TreeField, layer: &Layer, cx: i32, cy: i32) -> usize {
        let seed = game.world.seed;
        let far = farbuildings::of_chunk(&seed, &mut game.world.cache, &game.world.pal, cx, cy, game.world.houses, &game.world.doors);
        let s = self.slot(cx, cy);
        if self.at[s].is_some() {
            self.release(gpu, houses, s);
        } else {
            self.held.push(s);
        }
        self.verts.clear();
        push_batch(&far.batch, &mut self.verts);
        let lots: Vec<(f64, f64)> = far.lots.iter().map(|l| (l.lcx, l.lcy)).collect();
        let doors = open_doors(&game.world.doors, Some(&lots));
        let mut p = Piece { cx: cx, cy: cy, mesh: None, record: None, mid: Vec3::ZERO, radius: 0.0, stale: false, lots: lots, doors: doors, tris: (self.verts.len() / 3) as u32 };
        if !self.verts.is_empty() {
            let (floor, rise) = floor_and_rise(&far.lots, layer);
            let at = [TreeInstance { pos: [rise, 0, floor, 0], tint: [0, 0, 0, 0] }];
            match (gpu.upload_mesh(&self.verts), gpu.upload_trees(&at, Vec3::ZERO, 0.0)) {
                (Ok(m), Ok(r)) => {
                    let (mid, radius) = gpu.mesh_sphere(m);
                    p.mesh = Some(m);
                    p.record = Some(r);
                    p.mid = mid;
                    p.radius = radius;
                }
                (Err(e), _) => fail("cannot upload a distant building", e),
                (_, Err(e)) => fail("cannot upload a distant building", e),
            }
            self.pieces += 1;
            self.tris += p.tris as u64;
            houses.meshed.set(cx, cy, true);
        }
        self.at[s] = Some(p);
        self.built += 1;
        far.lots.len()
    }

    // Lets go of what is out of range and lists the missing and the stale pieces.
    fn scan(&mut self, gpu: &mut Gpu, game: &Game, houses: &mut TreeField, px: f64, py: f64) {
        let far = |cx: i32, cy: i32| {
            let (x, y) = ((cx as f64) * 1000.0 + 500.0 - px, (cy as f64) * 1000.0 + 500.0 - py);
            (x * x + y * y).sqrt()
        };
        let mut k = 0;
        while k < self.held.len() {
            let s = self.held[k];
            let gone = self.at[s].as_ref().map_or(true, |p| far(p.cx, p.cy) > self.radius * KEEP);
            if gone {
                self.release(gpu, houses, s);
                self.held.swap_remove(k);
            } else {
                k += 1;
            }
        }
        self.listed.clear();
        houses.building_chunks(px, py, self.radius, &mut self.listed);
        self.listed.sort();
        self.listed.dedup();
        self.cands.clear();
        for c in self.listed.iter() {
            let d = far(c.0, c.1);
            if d > self.radius {
                continue;
            }
            match &self.at[self.slot(c.0, c.1)] {
                Some(p) if p.cx == c.0 && p.cy == c.1 => continue,
                _ => {}
            }
            // of the chunks that are drawn (their pieces wait for them to leave the view) the outermost first, and after the others
            let key = if chunk_drawn(game, c.0, c.1) { self.radius * 2.0 - d } else { d };
            self.cands.push((key, c.0, c.1));
        }
        for s in self.held.iter() {
            if let Some(p) = &self.at[*s] {
                if p.stale {
                    self.cands.push((-1.0, p.cx, p.cy));
                }
            }
        }
        self.cands.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)).then(b.2.cmp(&a.2)));
    }

    // Between frames, before the houses' tiles are updated (they leave out the boxes of the pieces held). `fill`: the host is filling the
    // view; `may_make`: the frame's one lake shape or town plan (trees.rs).
    pub fn update(&mut self, gpu: &mut Gpu, game: &mut Game, houses: &mut TreeField, layer: &Layer, fill: bool, may_make: &mut bool) {
        if self.radius <= 0.0 {
            return;
        }
        let t0 = Instant::now();
        self.frames += 1;
        let world = (game.world.epoch, game.world.houses, game.world.doors.worked);
        if world != self.world {
            for k in 0..self.held.len() {
                let s = self.held[k];
                self.release(gpu, houses, s);
            }
            self.held.clear();
            self.world = world;
            self.edits = game.world.edits_stamp;
            self.scanned = false;
        }
        houses.meshed.make_room(self.w, game.ccx, game.ccy);
        let doors = open_doors(&game.world.doors, None);
        if game.world.edits_stamp != self.edits || doors != self.doors {
            for k in 0..self.held.len() {
                if let Some(p) = self.at[self.held[k]].as_mut() {
                    // (a house is within 1500 units of its lot's centre: town.rs, HOUSE_REACH)
                    let (x, y) = ((p.cx as f64) * 1000.0, (p.cy as f64) * 1000.0);
                    let edited = game.world.edits_stamp != self.edits && game.world.touched(self.edits, [x - 1500.0, y - 1500.0, x + 2500.0, y + 2500.0]);
                    if edited || open_doors(&game.world.doors, Some(&p.lots)) != p.doors {
                        p.stale = true;
                    }
                }
            }
            self.edits = game.world.edits_stamp;
            self.doors = doors;
            self.scanned = false;
        }
        let (px, py) = FarView::camera_xy(game);
        let at = (px, py, game.ccx, game.ccy, houses.built_tiles);
        let s = self.scan_at;
        if !self.scanned || s.2 != at.2 || s.3 != at.3 || s.4 != at.4 || (px - s.0).abs() > SCAN_STEP || (py - s.1).abs() > SCAN_STEP {
            self.scan(gpu, game, houses, px, py);
            self.scanned = true;
            self.scan_at = at;
        }
        let seed = game.world.seed;
        let (mut made, mut buildings) = (0usize, 0usize);
        let mut held: Vec<(f64, i32, i32)> = Vec::new();
        while fill || (made < PIECES && buildings < BUILDINGS && held.len() < MAX_WAIT) {
            let c = match self.cands.pop() {
                Some(c) => c,
                None => break,
            };
            if !fill {
                let (tx, ty) = (c.1.div_euclid(TILE_CHUNKS), c.2.div_euclid(TILE_CHUNKS));
                let cache = &mut game.world.cache;
                if !tile_ready(&seed, cache, tx, ty, true, PLAN_MARGIN, may_make) || !lakes_ready(&seed, cache, tx, ty, may_make) {
                    held.push(c);
                    continue;
                }
            }
            buildings += self.make(gpu, game, houses, layer, c.1, c.2);
            made += 1;
        }
        while let Some(c) = held.pop() {
            self.cands.push(c);
        }
        self.most_tris = self.most_tris.max(self.tris);
        self.most_pieces = self.most_pieces.max(self.pieces);
        let us = micros(t0);
        self.sum_us += us;
        if self.started.elapsed().as_millis() > 1000 && !fill {
            self.worst_us = self.worst_us.max(us);
            self.over2 += (us > 2000) as u64;
        }
    }

    // Does the piece of chunk (cx, cy) that is drawn while the chunk is not have the building of `lot` in it (ruinmesh.rs)?
    pub fn holds(&self, cx: i32, cy: i32, lot: (f64, f64)) -> bool {
        if self.radius <= 0.0 {
            return false;
        }
        match &self.at[self.slot(cx, cy)] {
            Some(p) => p.cx == cx && p.cy == cy && p.mesh.is_some() && p.lots.iter().any(|l| *l == lot),
            None => false,
        }
    }

    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game, ring: f32) {
        self.drawn = 0;
        for s in self.held.iter() {
            let p = match &self.at[*s] {
                Some(p) => p,
                None => continue,
            };
            let (m, r) = match (p.mesh, p.record) {
                (Some(m), Some(r)) => (m, r),
                _ => continue,
            };
            if chunk_drawn(game, p.cx, p.cy) {
                continue;
            }
            let off = Vec3::new((((p.cx as f64) * 1000.0 - game.ox) * 0.01) as f32, 0.0, (((p.cy as f64) * 1000.0 - game.oy) * 0.01) as f32);
            if gpu.draw_landmark(m, r, off, ring) {
                self.drawn += 1;
            }
        }
        self.drawn_sum += self.drawn;
        self.drawn_most = self.drawn_most.max(self.drawn);
    }

    pub fn report(&self) {
        if self.radius <= 0.0 || self.frames == 0 {
            return;
        }
        eprintln!(
            "worldvk: distant buildings: {} pieces made, {} held at the end (at most {}), {} triangles in them (at most {}, {:.1} MB); drawn a frame mean {} at most {}; update mean {} us, worst {} us, {} frames over 2 ms",
            self.built,
            self.pieces,
            self.most_pieces,
            self.tris,
            self.most_tris,
            (self.most_tris * 3 * VERTEX_BYTES as u64) as f64 / 1.0e6,
            self.drawn_sum / self.frames,
            self.drawn_most,
            self.sum_us / self.frames,
            self.worst_us,
            self.over2
        );
    }
}
