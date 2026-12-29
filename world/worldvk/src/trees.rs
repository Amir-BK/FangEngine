// worldvk::trees - the distant forest (with the far ground, FANG_VK_FAR): stand-in trees beyond the chunks, one small shape drawn as
// instances (fangvk's draw_trees) on top of the far terrain. worldlib's farforest decides where the trees stand (a pure function of the seed,
// the tile and the far map); this file keeps the tiles: which are built, which are on the GPU, which are drawn.
//
// The tiles are 8 x 8 chunks. They live in a fixed square array that wraps (a tile has the slot its coordinates give modulo the width), so
// there is no hash table and the order of everything is a function of the camera's path. The tiles whose middle is within the radius
// (FANG_VK_TREES_KM, default 24, at most 32, for the forest; the houses and roads go to 12, or to what FANG_VK_TREES_KM says up to 16) of the
// camera and that are not wholly under real trees are wanted, each for the thinning band its distance gives; the wanted ones that are missing or
// were built for another band are built nearest first, a fixed number a frame (FANG_VK_TREES_RATE, default 2; a count and not a clock, so that a
// run is the same on every build; while the host fills the view before a measured run it is 60). A tile that is no longer wanted is released.
// What is wanted is looked at again only when the camera has moved SCAN_STEP or crossed a tile or chunk line, or the built square changed (a
// scan of every slot costs a good part of a millisecond at 24 km). A tile does not depend on which far map it was read from (a texel is the same
// in every map that holds it), so baking a new map does not touch it; a new seed (or the relief switch) drops them all. An edit of the
// world (World::touched) has the forest's and the houses' tiles it reaches built again in place: a removed house is left out of its
// tile, a placed one drawn, and the forest makes room for it or takes the room back. No edit changes a road.
//
// The forest's records are not drawn tile by tile: a draw call a tile cost more than the trees. The tiles of a GROUP x GROUP block share one
// buffer and one draw, their positions re-written into the block's own frame (tree.vert reads the trees' x and z across 320 units). A block
// is written again when one of its tiles changes, at most once a frame. A block whose nearest point is farther than FAR_MESH_KM is drawn with
// a lighter shape (three triangles for ten). Houses and roads keep a buffer and a draw per tile.
//
// A tile reads airfields, organic towns' plans and (a tree tile of band 0) lake shapes that cost milliseconds each the first time, several to a tile. Building does not do that
// work: a wanted tile whose things are not cached yet waits (`ready`, with worldlib's tile_ready), and at most one step of an airfield's
// placement (worldgen::airfield), one lake shape or one town plan is made a frame, among the three kinds and only in a frame in which the chunk streaming
// took no such step ahead of need; other wanted tiles are built meanwhile. So a stand-in can appear some frames later, never different.
// While the host fills the view nothing waits.
//
// No double trees and no hole: every chunk of the view has its own trees (detailed, or the far variant's, which are the stand-in's shape
// where the real tree will be: scatter.rs), so tree.vert leaves out a stand-in whose chunk is in the square of chunks that are built right
// now (the view's square once streaming has caught up; smaller while it has not, so ground whose chunk is still missing keeps its
// stand-ins), by the number `ring` that draw_trees passes; whole tiles that are covered are not built at all. With the branching trees
// (docs/design/forest.md) there is no such line: each tree and its stand-in give way to each other by distance (Edge below). (Houses and roads go chunk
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
// one its middle is in): it is left out by that chunk, as the houses are. The cells of a runway or an apron lie askew across the chunk
// lines; such a cell is left out only once every chunk it reaches into is drawn, so it overlaps the chunks' tarmac a little instead of
// leaving a gap to the ground between them. Their copies at the chunks' height (farroads::is_level) are only for the edge of the chunks: a
// tile has them while a chunk of it, or one beside it, is drawn (far off they would only make the runway darker). The kind has two radii: the tiles of the houses' radius are
// built, but those beyond 6 km (at most the houses') get only the airfields' surfaces (their "band" is 1, 0 within).

use std::time::Instant;

use fang::camera::Camera;
use fang::color::Color;
use fang::math::{cos, sin, tan, Vec3, PI};
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{GroveInstance, TreeInstance, Vertex};
use worldgen::outposts::{site, Site};
use worldlib::eztree::VARIANTS;
use worldlib::farforest::{band_for, build_woods, FarTree, lakes_ready, tile_is_covered, tile_is_within, tile_ready, TreeInst, PLAN_BAND, SPAN_GU, TILE_CHUNKS, TILE_GU, WOODS_BAND};
use worldlib::farhouses;
use worldlib::farroads;
use worldlib::farmap::Layer;
use worldlib::game::Game;

use crate::{env_number, fail, micros, FarView};

const DEFAULT_KM: f64 = 24.0; // the forest
const LAND_KM: f64 = 12.0; // the houses and roads (and see land_km)
const LAND_MAX_KM: f64 = 16.0;
const DEFAULT_ROADS_KM: f64 = 6.0; // the radius of the ordinary roads (the airfields' surfaces go as far as the forest)
const MAX_KM: f64 = 32.0;
const DEFAULT_RATE: usize = 2; // tiles built in a frame
const FILL_RATE: usize = 60; // while the host fills the view
const MAX_WAIT: usize = 32; // the most tiles a kind passes over in a frame because their inputs are not cached
const SIDES: usize = 5; // the cones' sides
const NO_DISC: i32 = 32767; // the ring has no disc (tree.vert: a disc that holds every chunk of the square)
const RING_SHIFT: f32 = 32768.0; // tree.vert's ring number: square half-width * RING_SHIFT + the disc's squared radius
const SCAN_STEP: f64 = 500.0; // game units the camera moves before the wanted tiles are looked at again (15 m)
const GROUP: i32 = 4; // the forest's tiles that share a buffer and a draw call: GROUP x GROUP (tree.vert's trees span GROUP * 80 units)
const GROUP_GU: f64 = (GROUP as f64) * TILE_GU;
const FAR_MESH_KM: f64 = 3.0; // a block whose nearest point is beyond this is drawn with the light shape
const SWAP: [f32; 2] = [880.0, 1120.0]; // and the branching trees' change to it one by one from here to here (tree_forest.glsl), renderer units
const LEAF_KM: f64 = 1.5; // so far the trees beyond the chunks have their leaves
const LEAF_MOST_KM: f64 = 9.0; // and magnified: so far the tiles list their trees (WOODS_BAND)
const LEAF_WIDE: f32 = 0.30; // the share of that over which they give way to the smooth shape

#[derive(Clone, Copy)]
struct Tile {
    tx: i32,
    ty: i32,
    band: i32,
    live: bool,
    mesh: Option<MeshId>, // houses and roads only (the forest's are in its block)
    count: u32, // stand-ins built
    shown: u32, // houses and roads: of those, in the mesh
    drawn: Drawn, // houses and roads: the tile's chunks that were drawn when the mesh was uploaded (drawn_chunks)
    lo: u16, // the lowest and highest ground of the stand-ins (game units)
    hi: u16,
}

// A block of GROUP x GROUP forest tiles drawn together.
#[derive(Clone, Copy)]
struct Group {
    gx: i32,
    gy: i32,
    mesh: Option<MeshId>,
    count: u32,
    cacti: bool, // has saguaros, which are there at any distance
    dirty: bool, // a tile of it changed: written again at the end of the frame's update
}

// A branching tree beyond the chunks: its record from the tile's corner, which of the shapes (eztree.rs) it has, and how early it goes.
#[derive(Clone, Copy)]
pub struct LeafTree {
    pub rec: GroveInstance,
    pub shape: u8,
    pub rank: f32,
}

pub struct TreeField {
    kind: usize, // 0 trees, 1 houses, 2 road strips
    organic: bool,
    laid: bool,
    edits: u32, // World::edits_stamp the tiles have seen
    pub radius: f64, // game units
    roads_radius: f64, // game units: kind 2 builds the ordinary roads of the tiles within this, the airfields only beyond
    pub sites: Vec<Site>, // kind 1: the outposts of the live tiles (landmarks.rs draws what stands in their yards)
    pub steeples: Vec<farhouses::Steeple>, // and the churches of the live tiles (their steeples, likewise)
    pub meshed: Meshed,   // kind 1: the chunks whose real buildings stand beyond the view (housemesh.rs): their boxes are left out
    pub clear_air: bool, // kind 0: leave the spots near an airfield's surfaces free, as the chunks do (on; a tile waits for its airfields)
    reach: i32,      // tiles from the camera's tile that the array has to hold each way
    w: i32,          // the array's width in tiles
    tiles: Vec<Tile>,
    woods: Vec<Vec<LeafTree>>, // the forest's: the trees themselves of the nearer tiles, by slot (groves.rs draws them)
    found: Vec<FarTree>,
    smooth_from: f32, // the smooth shapes of the branching trees begin here (renderer units, 0: anywhere)
    leaf_end: f32, // renderer units: how far they are drawn, 0 not at all
    leaf_now: f32, // and how far now: no farther than the nearest tile that has not listed them yet (follow_woods)
    recs: Vec<Vec<TreeInstance>>, // the forest's: a tile's records in its block's frame, by slot
    gw: i32,                      // the width of the array of blocks
    groups: Vec<Group>,
    dirty: Vec<usize>,            // the blocks to write again
    parts: [[u32; 2]; 3],         // the forest's shapes in one buffer: where the near one, the light one and that for measuring start, and their corners
    scanned: bool,                // the wanted tiles have been looked for since the last reset
    scan_x: f64,                  // where, and the tile, chunk and ring it was for
    scan_y: f64,
    scan_at: (i32, i32, i32, i32, i32, i32),
    inner: i32, // branching trees: no stand-in is seen nearer than this (steps of 5 renderer units), -1 for the plain trees' ring
    held: Vec<(f64, usize, i32, i32, i32)>, // wanted tiles that wait for their airfields or plans in this frame
    sh: u32,
    relief: bool,
    island: u32,
    seeded: bool,
    rate: usize,
    timing: bool,
    scratch: Vec<TreeInst>,
    kept: Vec<Vec<TreeInst>>, // houses and roads: each slot's records, and the chunk (of the tile) that draws each one's real thing
    owners: Vec<Vec<Reach>>,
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
    live_tiles: Vec<usize>,
    live_pos: Vec<usize>, // slot -> index in live_tiles, or usize::MAX if not live
    last_ring: (i32, i32),
    last_ring_at: (i32, i32, i32),
    last_ring_ok: bool,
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
    sum_draws: u64,     // draw calls
}

// What a distance counts for how finely a tree is drawn: 1, and less through a scope, which shows things as large as nearer ones are.
pub fn sight(game: &Game) -> f32 {
    if !game.survival.as_ref().map_or(false, |s| s.scope_shown()) {
        return 1.0;
    }
    (tan(game.fov() * 0.5) / tan(Camera::new().fov_y * 0.5)).min(1.0)
}

fn wrap(a: i32, w: i32) -> i32 {
    ((a % w) + w) % w
}

// The block a tile's coordinate is in.
fn block_of(a: i32) -> i32 {
    if a >= 0 {
        a / GROUP
    } else {
        -((-a + GROUP - 1) / GROUP)
    }
}

// The radius of the forest in kilometres: FANG_VK_TREES_KM (default 24, 0.5 to 32).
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

// The radius of the houses and of the airfields' surfaces in kilometres: 12, or FANG_VK_TREES_KM if that is set, at most 16 (they cost a
// draw call a tile, so a farther forest does not take them along).
fn land_km() -> f64 {
    let mut km = LAND_KM;
    if let Ok(v) = std::env::var("FANG_VK_TREES_KM") {
        if let Ok(n) = v.trim().parse::<f64>() {
            km = n.max(0.5).min(LAND_MAX_KM);
        }
    }
    km
}

// The radius of the ordinary roads in kilometres: 6, at most the radius of the houses.
pub fn roads_km() -> f64 {
    DEFAULT_ROADS_KM.min(land_km())
}

// The far plane the camera needs for the trees (renderer units): one plane for the chunks, the trees and the far ground.
pub fn far_plane() -> f32 {
    (radius_km() * 1000.0 / 3.0) as f32 + 30.0
}

impl TreeField {
    pub fn new(gpu: &mut Gpu, game: &Game, kind: usize) -> TreeField {
        let km = if kind == 0 { radius_km() } else { land_km() };
        let mut rate = DEFAULT_RATE;
        if let Some(n) = env_number("FANG_VK_TREES_RATE") {
            rate = (n.max(1) as usize).min(4000);
        }
        let timing = match std::env::var("FANG_VK_TIMING") {
            Ok(v) => v == "1",
            Err(_) => false,
        };
        let mut parts = [[0u32; 2]; 3];
        let shape = if kind == 0 {
            let mut v: Vec<Vertex> = Vec::new();
            let shapes = if game.world.pal.forest { [forest_outline(&[0, 1, 2, 3], true, 0), forest_outline(&[0, 1, 3], false, 51), forest_solid()] } else { [tree_shape(), far_tree_shape(), Vec::new()] };
            for k in 0..shapes.len() {
                parts[k] = [v.len() as u32, shapes[k].len() as u32];
                v.extend_from_slice(&shapes[k]);
            }
            v
        } else if kind == 1 {
            house_shape(game)
        } else {
            road_shape()
        };
        if let Err(e) = gpu.trees_shape(kind, &shape) {
            fail("trees_shape", e);
        }
        let leaf_end = if kind == 0 && game.world.pal.forest { (LEAF_KM * 1000.0 / 3.0) as f32 } else { 0.0 };
        let radius = km * 1000.0 / 0.03;
        let rkm = roads_km();
        let reach = (radius / TILE_GU).ceil() as i32 + 1;
        let w = 2 * reach + 3;
        let blank = Tile { tx: 0, ty: 0, band: -1, live: false, mesh: None, count: 0, shown: 0, drawn: [0, 0], lo: 0, hi: 0 };
        let gw = w / GROUP + 3;
        let mut recs: Vec<Vec<TreeInstance>> = Vec::new();
        let mut groups: Vec<Group> = Vec::new();
        if kind == 0 {
            for _ in 0..(w * w) {
                recs.push(Vec::new());
            }
            for _ in 0..(gw * gw) {
                groups.push(Group { gx: 0, gy: 0, mesh: None, count: 0, cacti: false, dirty: false });
            }
        }
        let name = if kind == 0 {
            "trees"
        } else if kind == 1 {
            "houses"
        } else {
            "roads"
        };
        let tris = if kind == 0 { parts[0][1] as usize / 3 } else { shape.len() / 3 };
        eprintln!("worldvk: distant {}: stand-ins out to {} km in tiles of {} chunks ({} triangles each, {} bytes an instance), {} built a frame", name, km, TILE_CHUNKS, tris, fangvk::mesh::TREE_INSTANCE_BYTES, rate);
        if kind == 0 {
            eprintln!("worldvk: distant trees: a draw a block of {} x {} tiles, {} triangles a tree beyond {} km", GROUP, GROUP, parts[1][1] / 3, FAR_MESH_KM);
        }
        if kind == 2 {
            eprintln!("worldvk: distant roads: streets and country roads out to {} km, runways, aprons and tracks to {} km", rkm, km);
        }
        TreeField {
            kind: kind,
            organic: false,
            laid: false,
            edits: 0,
            radius: radius,
            roads_radius: rkm * 1000.0 / 0.03,
            sites: Vec::new(),
            steeples: Vec::new(),
            meshed: Meshed::new(),
            clear_air: true,
            reach: reach,
            w: w,
            tiles: vec![blank; (w * w) as usize],
            woods: vec![Vec::new(); if kind == 0 { (w * w) as usize } else { 0 }],
            found: Vec::new(),
            smooth_from: 0.0,
            leaf_end: leaf_end,
            leaf_now: 0.0,
            recs: recs,
            gw: gw,
            groups: groups,
            dirty: Vec::new(),
            parts: parts,
            scanned: false,
            scan_x: 0.0,
            scan_y: 0.0,
            scan_at: (0, 0, 0, 0, 0, 0),
            inner: -1,
            held: Vec::new(),
            sh: 0,
            relief: false,
            island: 0,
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
            live_tiles: Vec::new(),
            live_pos: vec![usize::MAX; (w * w) as usize],
            last_ring: (0, 0),
            last_ring_at: (0, 0, 0),
            last_ring_ok: false,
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
            sum_draws: 0,
        }
    }

    fn release(&mut self, gpu: &mut Gpu, slot: usize) {
        if let Some(m) = self.tiles[slot].mesh {
            gpu.release_mesh(m);
        }
        if self.tiles[slot].live {
            if self.kind == 1 {
                self.leave(self.tiles[slot].tx, self.tiles[slot].ty);
            }
            self.live_trees -= self.tiles[slot].count as u64;
            let pos = self.live_pos[slot];
            if let Some(last) = self.live_tiles.pop() {
                if pos < self.live_tiles.len() {
                    self.live_tiles[pos] = last;
                    self.live_pos[last] = pos;
                }
            }
            self.live_pos[slot] = usize::MAX;
            if self.kind == 0 && self.tiles[slot].count > 0 {
                self.recs[slot] = Vec::new();
                self.woods[slot] = Vec::new();
                let t = self.tiles[slot];
                self.mark(t.tx, t.ty);
            }
        }
        self.tiles[slot] = Tile { tx: 0, ty: 0, band: -1, live: false, mesh: None, count: 0, shown: 0, drawn: [0, 0], lo: 0, hi: 0 };
    }

    // Is a stand-in of chunk (cx, cy) still drawn as it was before the last edit there, its tile not built again (ruinmesh.rs)?
    pub fn still_as_before(&self, cx: i32, cy: i32) -> bool {
        let (tx, ty) = (cx.div_euclid(TILE_CHUNKS), cy.div_euclid(TILE_CHUNKS));
        let t = self.tiles[(wrap(ty, self.w) * self.w + wrap(tx, self.w)) as usize];
        t.live && t.tx == tx && t.ty == ty && t.band < 0 && !self.meshed.has(cx, cy)
    }

    // Forgets the site of tile (tx, ty), and its churches.
    fn leave(&mut self, tx: i32, ty: i32) {
        // (by the chunk that draws each, which is in the tile that listed it; its lot's line can be in the next one)
        self.steeples.retain(|s| !(s.cx.div_euclid(TILE_CHUNKS) == tx && s.cy.div_euclid(TILE_CHUNKS) == ty));
        let mut k = 0;
        while k < self.sites.len() {
            let s = self.sites[k];
            if (s.x / TILE_GU).floor() as i32 == tx && (s.y / TILE_GU).floor() as i32 == ty {
                self.sites.swap_remove(k);
            } else {
                k += 1;
            }
        }
    }

    // Kind 1: the chunks that draw the real things of the stand-ins of the live tiles within `reach` of (px, py), appended to `out` (a
    // chunk can be listed more than once).
    pub fn building_chunks(&self, px: f64, py: f64, reach: f64, out: &mut Vec<(i32, i32)>) {
        for k in 0..self.live_tiles.len() {
            let s = self.live_tiles[k];
            let t = self.tiles[s];
            let x = ((t.tx as f64) + 0.5) * TILE_GU - px;
            let y = ((t.ty as f64) + 0.5) * TILE_GU - py;
            if (x * x + y * y).sqrt() > reach + TILE_GU {
                continue;
            }
            for r in self.owners[s].iter() {
                out.push((t.tx * TILE_CHUNKS + r[0] as i32 - 1, t.ty * TILE_CHUNKS + r[2] as i32 - 1));
            }
        }
    }

    // The block of tile (tx, ty) is to be written again.
    fn mark(&mut self, tx: i32, ty: i32) {
        let gx = block_of(tx);
        let gy = block_of(ty);
        let g = (wrap(gy, self.gw) * self.gw + wrap(gx, self.gw)) as usize;
        self.groups[g].gx = gx;
        self.groups[g].gy = gy;
        if !self.groups[g].dirty {
            self.groups[g].dirty = true;
            self.dirty.push(g);
        }
    }

    // Writes the changed blocks' buffers anew, each from its live tiles in row order.
    fn flush(&mut self, gpu: &mut Gpu) {
        for k in 0..self.dirty.len() {
            let g = self.dirty[k];
            let gr = self.groups[g];
            if let Some(m) = gr.mesh {
                gpu.release_mesh(m);
            }
            self.inst.clear();
            let mut lo: u16 = 65535;
            let mut hi: u16 = 0;
            for ty in (gr.gy * GROUP)..(gr.gy * GROUP + GROUP) {
                for tx in (gr.gx * GROUP)..(gr.gx * GROUP + GROUP) {
                    let s = (wrap(ty, self.w) * self.w + wrap(tx, self.w)) as usize;
                    let t = self.tiles[s];
                    if !t.live || t.tx != tx || t.ty != ty || t.count == 0 {
                        continue;
                    }
                    lo = lo.min(t.lo);
                    hi = hi.max(t.hi);
                    let r = &self.recs[s];
                    for i in 0..r.len() {
                        self.inst.push(r[i]);
                    }
                }
            }
            let mut mesh: Option<MeshId> = None;
            if !self.inst.is_empty() {
                // a sphere round the block's trees in the block's own frame (renderer units)
                let half = (GROUP_GU * 0.005) as f32;
                let rise = ((hi - lo) as f32) * 0.005;
                let center = Vec3::new(half, ((lo as f32) + (hi as f32)) * 0.005, half);
                let radius = (half * half * 2.0 + rise * rise).sqrt() + 8.5;
                match gpu.upload_trees(&self.inst, center, radius) {
                    Ok(m) => mesh = Some(m),
                    Err(e) => fail("upload_trees", e),
                }
            }
            self.groups[g] = Group { gx: gr.gx, gy: gr.gy, mesh: mesh, count: self.inst.len() as u32, cacti: self.inst.iter().any(|i| (i.pos[3] >> 10) & 7 == 7), dirty: false };
        }
        self.dirty.clear();
    }

    // Between frames, before begin_frame: drops what is out of range, builds the nearest wanted tiles (a count a frame). `layer` is the far
    // map in use; `fill` is true while the host is filling the view; `may_make` is the frame's one airfield step or town plan (see the header).
    pub fn update(&mut self, gpu: &mut Gpu, game: &mut Game, layer: &Layer, edge: Option<Edge>, fill: bool, may_make: &mut bool) {
        let t0 = Instant::now();
        self.frames += 1;
        let seed = game.world.seed;
        if !self.seeded || seed.sh != self.sh || seed.relief != self.relief || seed.island != self.island || seed.laid() != self.laid || game.world.organic != self.organic {
            while !self.live_tiles.is_empty() {
                let s = self.live_tiles[self.live_tiles.len() - 1];
                self.release(gpu, s);
            }
            self.sh = seed.sh;
            self.relief = seed.relief;
            self.island = seed.island;
            self.organic = game.world.organic;
            self.laid = seed.laid();
            self.edits = game.world.edits_stamp;
            self.seeded = true;
            self.scanned = false;
        } else if self.kind != 2 && game.world.edits_stamp != self.edits {
            // a touched tile counts as one built for no band: the next scan lists it, and it is drawn as it is until it is built
            for k in 0..self.live_tiles.len() {
                let s = self.live_tiles[k];
                let x = (self.tiles[s].tx as f64) * TILE_GU;
                let y = (self.tiles[s].ty as f64) * TILE_GU;
                if game.world.touched(self.edits, [x, y, x + TILE_GU, y + TILE_GU]) {
                    self.tiles[s].band = -1;
                    self.scanned = false;
                }
            }
            self.edits = game.world.edits_stamp;
        }
        let (px, py) = FarView::camera_xy(game);
        let ctx = (px / TILE_GU).floor() as i32;
        let cty = (py / TILE_GU).floor() as i32;
        let (rad, d2) = self.ring_of(game);
        self.last_ring = (rad, d2);
        self.last_ring_at = (game.ccx, game.ccy, game.world.radius);
        self.last_ring_ok = true;
        if let Some(e) = edge {
            let far = self.leaf_edge(&e);
            gpu.trees_edge(far.end, far.wide, e.shift);
            self.smooth_from = far.end - far.wide - e.shift.abs();
        }
        // up to where no stand-in of the branching trees is seen, in steps
        self.inner = match edge {
            Some(e) => ((((e.end - e.wide) / 5.0).floor() - 1.0) as i32).max(0),
            None => -1,
        };
        let at = (ctx, cty, game.ccx, game.ccy, rad, if self.inner >= 0 { self.inner } else { d2 });
        let (at_ctx, at_cty, at_ccx, at_ccy, at_rad, at_d2) = self.scan_at;
        if !self.scanned
            || at_ctx != ctx
            || at_cty != cty
            || at_ccx != game.ccx
            || at_ccy != game.ccy
            || at_rad != rad
            || at_d2 != at.5
            || (px - self.scan_x).abs() > SCAN_STEP
            || (py - self.scan_y).abs() > SCAN_STEP
        {
            self.scan(gpu, game, px, py, ctx, cty, rad, d2);
            self.scanned = true;
            self.scan_x = px;
            self.scan_y = py;
            self.scan_at = at;
        }
        let n = if crate::offline::on() { usize::MAX } else if fill { FILL_RATE.max(self.rate) } else { self.rate };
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
                    self.held.push(c);
                    continue;
                }
            }
            self.build(gpu, game, layer, c.1, c.2, c.3, c.4);
            built += 1;
        }
        for k in 0..self.held.len() {
            self.cands.push(self.held[k]);
        }
        self.held.clear();
        self.flush(gpu);
        // houses and roads: the tiles of which a chunk has come into the draw list, or left it, since their upload (main.rs has uploaded
        // the chunks of this frame's list before this is called, and the list does not change until the next frame)
        if self.kind != 0 {
            for k in 0..self.live_tiles.len() {
                let s = self.live_tiles[k];
                let t = self.tiles[s];
                if t.count == 0 {
                    continue;
                }
                let drawn = drawn_chunks(game, &self.meshed, t.tx, t.ty);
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
                self.live_tiles.len(),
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

    // Releases what is out of range or wanted no longer, and lists the wanted tiles that are missing or built for another band (`cands`).
    fn scan(&mut self, gpu: &mut Gpu, game: &Game, px: f64, py: f64, ctx: i32, cty: i32, rad: i32, d2: i32) {
        let w = self.w;
        // out of the array's window: gone
        let mut k = 0;
        while k < self.live_tiles.len() {
            let s = self.live_tiles[k];
            if (self.tiles[s].tx - ctx).abs() > self.reach || (self.tiles[s].ty - cty).abs() > self.reach {
                self.release(gpu, s);
            } else {
                k += 1;
            }
        }
        // the wanted tiles that are missing or built for another band
        self.cands.clear();
        let half_diag = 0.7072 * TILE_GU;
        let max_r = self.radius + half_diag;
        let max_r_safe = max_r * 1.000001;
        let max_r_sq = max_r_safe * max_r_safe;
        for dy in -self.reach..(self.reach + 1) {
            let ty = cty + dy;
            let wy = wrap(ty, w) * w;
            let my = ((ty as f64) + 0.5) * TILE_GU - py;
            let my_sq = my * my;
            for dx in -self.reach..(self.reach + 1) {
                let tx = ctx + dx;
                let s = (wy + wrap(tx, w)) as usize;
                let mx = ((tx as f64) + 0.5) * TILE_GU - px;
                let dist_sq = mx * mx + my_sq;
                if dist_sq > max_r_sq {
                    let t = self.tiles[s];
                    if t.live && t.tx == tx && t.ty == ty {
                        self.release(gpu, s);
                    }
                    continue;
                }
                let dist = dist_sq.sqrt();
                let t = self.tiles[s];
                let covered = if self.kind != 0 {
                    false
                } else if self.inner >= 0 {
                    tile_is_within(tx, ty, px, py, (self.inner as f64) * 500.0 - SCAN_STEP)
                } else {
                    tile_is_covered(tx, ty, game.ccx, game.ccy, rad, d2)
                };
                let wanted = dist - half_diag < self.radius && !covered;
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
    }

    // Are the airfields, lake shapes and town plans that `build` will read for this tile cached? (If not, maybe works on one: a step of a
    // missing airfield here, a lake shape in farforest::lakes_ready, a town plan in farforest::tile_ready, which would place a whole
    // airfield in the frame if it found one missing.)
    fn ready(&self, game: &mut Game, tx: i32, ty: i32, band: i32, may_make: &mut bool) -> bool {
        let seed = game.world.seed;
        let (air, margin) = if self.kind == 0 {
            // the near bands read the organic towns' plans within 1800 units (farforest.rs: TileGround)
            (self.clear_air, if band <= PLAN_BAND { 1800.0 } else { -1.0 })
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
        if self.kind == 0 && band == 0 && !lakes_ready(&seed, &mut game.world.cache, tx, ty, may_make) {
            return false;
        }
        tile_ready(&seed, &mut game.world.cache, tx, ty, air, margin, may_make)
    }

    fn build(&mut self, gpu: &mut Gpu, game: &mut Game, layer: &Layer, slot: usize, tx: i32, ty: i32, band: i32) {
        let seed = game.world.seed;
        if self.kind == 0 {
            build_woods(&seed, &mut game.world.cache, layer, &game.world.pal, tx, ty, band, game.world.organic, self.clear_air, &mut self.scratch, &mut self.found);
        } else if self.kind == 1 {
            self.leave(tx, ty);
            if let Some(s) = site(&seed, &mut game.world.cache, tx, ty) {
                self.sites.push(s);
            }
            farhouses::build_tile_and_steeples(&seed, &mut game.world.cache, layer, &game.world.pal, tx, ty, &mut self.scratch, &mut self.scratch_owners, &mut self.steeples);
        } else {
            farroads::build_tile(&seed, &mut game.world.cache, layer, &game.world.pal, tx, ty, band == 0, &mut self.scratch);
        }
        self.release(gpu, slot);
        self.built_tiles += 1;
        self.built_trees += self.scratch.len() as u64;
        let mut lo: u16 = 65535;
        let mut hi: u16 = 0;
        for t in self.scratch.iter() {
            lo = lo.min(t.y);
            hi = hi.max(t.y);
        }
        self.tiles[slot] = Tile { tx: tx, ty: ty, band: band, live: true, mesh: None, count: self.scratch.len() as u32, shown: 0, drawn: [0, 0], lo: lo, hi: hi };
        self.live_trees += self.scratch.len() as u64;
        self.live_pos[slot] = self.live_tiles.len();
        self.live_tiles.push(slot);
        if self.kind != 0 {
            let mut reaches: Vec<Reach> = Vec::new();
            if self.kind == 2 {
                for t in self.scratch.iter() {
                    reaches.push(strip_reach(t));
                }
            } else {
                for o in self.scratch_owners.iter() {
                    let i = o % 8 + 1;
                    let j = o / 8 + 1;
                    reaches.push([i, i, j, j]);
                }
            }
            self.kept[slot] = self.scratch.clone();
            self.owners[slot] = reaches;
            let drawn = drawn_chunks(game, &self.meshed, tx, ty);
            self.place(gpu, slot, drawn);
        } else if !self.scratch.is_empty() {
            // into the block's frame: x and z across GROUP_GU from the block's corner (about half a game unit a step)
            let ax = ((tx - block_of(tx) * GROUP) as f64) * TILE_GU;
            let ay = ((ty - block_of(ty) * GROUP) as f64) * TILE_GU;
            let step = SPAN_GU / 65535.0;
            let mut r: Vec<TreeInstance> = Vec::new();
            for t in self.scratch.iter() {
                let x = (ax + (t.x as f64) * step) / GROUP_GU * 65535.0 + 0.5;
                let z = (ay + (t.z as f64) * step) / GROUP_GU * 65535.0 + 0.5;
                r.push(TreeInstance { pos: [x.min(65535.0) as u16, z.min(65535.0) as u16, t.y, t.w], tint: [t.r, t.g, t.b, t.size] });
            }
            self.recs[slot] = r;
            if self.leaf_end > 0.0 {
                let mut list: Vec<LeafTree> = Vec::new();
                for f in self.found.iter() {
                    let t = &f.tree;
                    let a = (t.turn as f32) * (6.2831853 / 256.0);
                    let rec = GroveInstance {
                        foot: [t.x * 0.01, t.h * 0.01, t.y * 0.01, t.height * 0.01],
                        form: [cos(a), sin(a), t.spread, t.thin],
                        leaf: [t.leaf.r, t.leaf.g, t.leaf.b, 255],
                        bark: [t.bark.r, t.bark.g, t.bark.b, 255],
                    };
                    list.push(LeafTree { rec: rec, shape: t.species * (VARIANTS as u8) + t.variant, rank: f.rank });
                }
                self.woods[slot] = list;
            }
            self.mark(tx, ty);
        }
    }

    // Houses and roads: uploads a slot's kept stand-ins but those whose chunks are all in `drawn`.
    fn place(&mut self, gpu: &mut Gpu, slot: usize, drawn: Drawn) {
        if let Some(m) = self.tiles[slot].mesh {
            gpu.release_mesh(m);
        }
        self.inst.clear();
        let mut lo: u16 = 65535;
        let mut hi: u16 = 0;
        for k in 0..self.kept[slot].len() {
            if all_drawn(&drawn, &self.owners[slot][k]) || (drawn == [0, 0] && self.kind == 2 && farroads::is_level(&self.kept[slot], k)) {
                continue;
            }
            let t = self.kept[slot][k];
            self.inst.push(TreeInstance { pos: [t.x, t.z, t.y, t.w], tint: [t.r, t.g, t.b, t.size] });
            lo = lo.min(t.y);
            hi = hi.max(t.y);
        }
        let mut mesh: Option<MeshId> = None;
        if !self.inst.is_empty() {
            // a sphere round the tile's stand-ins in the tile's own frame (renderer units): the square 80 across, the heights, a house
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

    // Where the trees with leaves beyond the chunks give way to the smooth shapes: beyond the chunks' own edge `e`, or that edge itself.
    pub fn leaf_edge(&self, e: &Edge) -> Edge {
        if self.leaf_now <= e.end {
            return *e;
        }
        Edge { end: self.leaf_now, wide: (LEAF_WIDE * self.leaf_now).min(self.leaf_now - e.end + e.wide), spare: e.spare, shift: e.shift }
    }

    // How far the leaves reach in the next frame, `dt` seconds of the game after the last (as Edge::follow): a tile that was built for a farther
    // band and waits to be built again has only the smooth shapes, so they are drawn from there on, at once; back out it goes slowly,
    // but for a scope, with which it is another view from one moment to the next.
    pub fn follow_woods(&mut self, game: &Game, dt: f32, fill: bool) {
        if self.leaf_end <= 0.0 {
            return;
        }
        let side = (TILE_GU * 0.01) as f32;
        let (px, py) = FarView::camera_xy(game);
        let (tx, ty) = ((px / TILE_GU).floor() as i32, (py / TILE_GU).floor() as i32);
        let (x, y) = (((px - (tx as f64) * TILE_GU) * 0.01) as f32, ((py - (ty as f64) * TILE_GU) * 0.01) as f32);
        let gap = |k: i32, v: f32| ((k as f32) * side - v).max(v - (k as f32) * side - side).max(0.0);
        let sight = sight(game);
        let mut free = (self.leaf_end / sight).min((LEAF_MOST_KM * 1000.0 / 3.0) as f32);
        let reach = (free / side).ceil() as i32;
        for j in -reach..(reach + 1) {
            for i in -reach..(reach + 1) {
                let t = self.tiles[(wrap(ty + j, self.w) * self.w + wrap(tx + i, self.w)) as usize];
                if t.live && t.tx == tx + i && t.ty == ty + j && t.band > WOODS_BAND {
                    let (a, b) = (gap(i, x), gap(j, y));
                    free = free.min((a * a + b * b).sqrt());
                }
            }
        }
        if fill || free <= self.leaf_now || sight < 1.0 {
            self.leaf_now = free;
        } else {
            self.leaf_now = free.min(self.leaf_now + dt.min(0.1) * EDGE_RISE.max(2.4 * (free - self.leaf_now)));
        }
    }

    // The trees with leaves of tile (tx, ty), its corner's place in the renderer's space, and the lowest and highest foot there.
    pub fn wood(&self, game: &Game, tx: i32, ty: i32) -> Option<(&Vec<LeafTree>, Vec3, f32, f32)> {
        let s = (wrap(ty, self.w) * self.w + wrap(tx, self.w)) as usize;
        let t = self.tiles[s];
        if !t.live || t.tx != tx || t.ty != ty || self.woods[s].is_empty() {
            return None;
        }
        let at = Vec3::new((((tx as f64) * TILE_GU - game.ox) * 0.01) as f32, 0.0, (((ty as f64) * TILE_GU - game.oy) * 0.01) as f32);
        Some((&self.woods[s], at, (t.lo as f32) * 0.01, (t.hi as f32) * 0.01))
    }

    // After the chunks are drawn: the forest's blocks in view, or the tiles of the other kinds, one instanced draw each.
    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game) {
        let ring = self.ring_number(game);
        let mut drawn: u64 = 0;
        let side = (GROUP_GU * 0.01) as f32;
        let tall = game.world.pal.forest;
        let far = (FAR_MESH_KM * 1000.0 / 3.0) as f32; // renderer units (3 m each)
        for g in 0..self.groups.len() {
            let gr = self.groups[g];
            if let Some(m) = gr.mesh {
                let off = Vec3::new((((gr.gx as f64) * GROUP_GU - game.ox) * 0.01) as f32, 0.0, (((gr.gy as f64) * GROUP_GU - game.oy) * 0.01) as f32);
                let dx = (off.x - game.cam_pos.x).max(game.cam_pos.x - off.x - side).max(0.0);
                let dz = (off.z - game.cam_pos.z).max(game.cam_pos.z - off.z - side).max(0.0);
                let near = dx * dx + dz * dz;
                let mut shapes = [near <= far * far, near > far * far]; // the near one, the light one
                if tall && gpu.look_on() {
                    // both where the trees change from the one to the other, and neither where all of them still have leaves
                    let ex = (off.x - game.cam_pos.x).abs().max((off.x + side - game.cam_pos.x).abs());
                    let ez = (off.z - game.cam_pos.z).abs().max((off.z + side - game.cam_pos.z).abs());
                    let end = ex * ex + ez * ez;
                    if !gr.cacti && self.smooth_from > 0.0 && end < self.smooth_from * self.smooth_from {
                        continue;
                    }
                    shapes = [near < SWAP[1] * SWAP[1], end > SWAP[0] * SWAP[0]];
                }
                for light in 0..2 {
                    if !shapes[light] {
                        continue;
                    }
                    let part = self.parts[if tall && !gpu.look_on() { 2 } else { light }];
                    if gpu.draw_trees_part(self.kind, m, off, ring, part[0], part[1]) {
                        drawn += gr.count as u64;
                        self.sum_draws += 1;
                    }
                }
            }
        }
        if self.kind != 0 {
            // the forest has no buffer a tile
            for k in 0..self.live_tiles.len() {
                let s = self.live_tiles[k];
                let t = self.tiles[s];
                if let Some(m) = t.mesh {
                    let back = if self.kind == 1 { farhouses::MARGIN_GU } else { 0.0 };
                    let off = Vec3::new((((t.tx as f64) * TILE_GU - back - game.ox) * 0.01) as f32, 0.0, (((t.ty as f64) * TILE_GU - back - game.oy) * 0.01) as f32);
                    if gpu.draw_trees(self.kind, m, off, ring) {
                        drawn += t.shown as u64;
                        self.sum_draws += 1;
                    }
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

    // ring_of as one number, as tree.vert takes it.
    pub fn ring_number(&self, game: &Game) -> f32 {
        let (rad, d2) = if self.last_ring_ok && self.last_ring_at == (game.ccx, game.ccy, game.world.radius) {
            self.last_ring
        } else {
            self.ring_of(game)
        };
        (rad as f32) * RING_SHIFT + (d2 as f32)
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
            "worldvk: distant {}: {} tiles built ({} stand-ins), {} tiles and {} stand-ins live at the end; building {} us a frame on average, the worst frame {} us ({} us after the first second, {} frames over 8 ms); airfield steps and town plans made first: {} (the longest {} us, not in the building times); drawn per frame (before the ring cull in the vertex shader): {} on average, {} at most (SPAN {} units); {} draw calls a frame",
            self.name(),
            self.built_tiles,
            self.built_trees,
            self.live_tiles.len(),
            self.live_trees,
            self.sum_us / n,
            self.worst_us,
            self.worst_late_us,
            self.over8,
            self.made,
            self.worst_made_us,
            self.sum_drawn / n,
            self.max_drawn,
            if self.kind == 0 { GROUP_GU * 0.01 } else { SPAN_GU * 0.01 },
            self.sum_draws / n
        );
    }
}

// The chunks of a tile and the ring of chunks round it, a bit each: SIDE x SIDE of them, 64 to a word.
type Drawn = [u64; 2];
const SIDE: i32 = TILE_CHUNKS + 2;

// The chunks a stand-in reaches into, by their place in that square: first and last column, first and last row.
type Reach = [u8; 4];

fn all_drawn(drawn: &Drawn, r: &Reach) -> bool {
    for j in r[2]..(r[3] + 1) {
        for i in r[0]..(r[1] + 1) {
            let k = (j as usize) * (SIDE as usize) + (i as usize);
            if (drawn[k / 64] >> (k % 64)) & 1 == 0 {
                return false;
            }
        }
    }
    true
}

// A strip's chunk is its middle's (farroads cuts it so); a cell of a runway or an apron (the top bit of the half length) has all it touches.
fn strip_reach(t: &TreeInst) -> Reach {
    let x = (t.x & 4095) as f64 * farroads::POS_STEP;
    let y = (t.z & 4095) as f64 * farroads::POS_STEP;
    let mut ex = 0.0f64;
    let mut ey = 0.0f64;
    if t.w & 128 != 0 {
        let turn = ((t.w >> 8) as f32) * (2.0 * PI / 256.0);
        let c = cos(turn).abs() as f64;
        let s = sin(turn).abs() as f64;
        let hl = (t.w & 127) as f64 * farroads::DIM_STEP;
        let hw = ((t.x >> 12) + (t.z >> 12) * 16) as f64 * farroads::DIM_STEP;
        ex = c * hl + s * hw;
        ey = s * hl + c * hw;
    }
    let place = |v: f64| ((v / 1000.0).floor() + 1.0).max(0.0).min((SIDE - 1) as f64) as u8;
    [place(x - ex), place(x + ex), place(y - ey), place(y + ey)]
}

// The chunks whose real buildings are drawn beyond the view (housemesh.rs keeps it; empty for the other kinds and with that off): a
// square of `w` x `w` slots that wraps, round the camera's chunk.
pub struct Meshed {
    w: i32,
    at: Vec<Option<(i32, i32)>>,
    mid: (i32, i32),
    n: usize,
}

impl Meshed {
    fn new() -> Meshed {
        Meshed { w: 0, at: Vec::new(), mid: (0, 0), n: 0 }
    }

    // Slots for chunks up to w / 2 from the camera's, which is (cx, cy) now.
    pub fn make_room(&mut self, w: i32, cx: i32, cy: i32) {
        if self.w != w {
            self.w = w;
            self.at = vec![None; (w * w) as usize];
            self.n = 0;
        }
        self.mid = (cx, cy);
    }

    pub fn set(&mut self, cx: i32, cy: i32, on: bool) {
        let k = (cy.rem_euclid(self.w) * self.w + cx.rem_euclid(self.w)) as usize;
        if self.at[k] == Some((cx, cy)) {
            self.n -= 1;
            self.at[k] = None;
        }
        if on {
            self.n += 1;
            self.at[k] = Some((cx, cy));
        }
    }

    pub fn has(&self, cx: i32, cy: i32) -> bool {
        self.n > 0 && self.at[(cy.rem_euclid(self.w) * self.w + cx.rem_euclid(self.w)) as usize] == Some((cx, cy))
    }

    // Can it have any of the `side` x `side` chunks from (x0, y0)?
    fn near(&self, x0: i32, y0: i32, side: i32) -> bool {
        let half = self.w / 2 + 1;
        self.n > 0 && x0 <= self.mid.0 + half && x0 + side > self.mid.0 - half && y0 <= self.mid.1 + half && y0 + side > self.mid.1 - half
    }
}

// Which chunks of tile (tx, ty) and the ring round it have their real things on screen: those in this frame's draw list (the loaded ones
// of the view's square, as main.rs draws them) and those of `meshed`.
fn drawn_chunks(game: &Game, meshed: &Meshed, tx: i32, ty: i32) -> Drawn {
    let rad = game.world.radius;
    let x0 = tx * TILE_CHUNKS - 1;
    let y0 = ty * TILE_CHUNKS - 1;
    let mut bits: Drawn = [0, 0];
    let outside = x0 > game.ccx + rad || x0 + SIDE <= game.ccx - rad || y0 > game.ccy + rad || y0 + SIDE <= game.ccy - rad;
    if outside && !meshed.near(x0, y0, SIDE) {
        return bits;
    }
    for j in 0..SIDE {
        for i in 0..SIDE {
            let cx = x0 + i;
            let cy = y0 + j;
            if chunk_drawn(game, cx, cy) || meshed.has(cx, cy) {
                let k = (j * SIDE + i) as usize;
                bits[k / 64] |= 1u64 << (k % 64);
            }
        }
    }
    bits
}

// Is chunk (cx, cy) in this frame's draw list?
pub fn chunk_drawn(game: &Game, cx: i32, cy: i32) -> bool {
    let rad = game.world.radius;
    (cx - game.ccx).abs() <= rad && (cy - game.ccy).abs() <= rad && game.world.has(cx, cy)
}

// The half-width (in chunks) of the largest square round the camera's chunk in which every chunk is built: the view's radius when nothing
// is missing, less while the streaming is behind (-1: not even the camera's own chunk).
fn built_square(game: &Game) -> i32 {
    let rad = game.world.radius;
    for d in 0..(rad + 1) {
        if d == 0 {
            if !game.world.has(game.ccx, game.ccy) {
                return -1;
            }
            continue;
        }
        for i in -d..(d + 1) {
            if !game.world.has(game.ccx + i, game.ccy - d) || !game.world.has(game.ccx + i, game.ccy + d) {
                return d - 1;
            }
        }
        for j in (-d + 1)..d {
            if !game.world.has(game.ccx - d, game.ccy + j) || !game.world.has(game.ccx + d, game.ccy + j) {
                return d - 1;
            }
        }
    }
    rad
}

// Where the forest's real trees end (docs/design/forest.md): `end` from the camera along the ground, in renderer units, with the last ring
// of `wide` in which they give way to the stand-ins. All of it lies over chunks that are built, so a chunk comes and goes unseen: `end`
// is the way to the nearest missing one. It falls with that at once, and rises only slowly when a late chunk has come.
#[derive(Clone, Copy)]
pub struct Edge {
    pub end: f32,
    pub wide: f32,
    spare: f32, // so much less of `end` while measuring, room for the shift
    pub shift: f32, // 0, or FANG_VK_FOREST_SHIFT: distances are taken from so many units north of the camera, to see what they alone change
}

const EDGE_SHARE: f32 = 0.22; // the ring's width as a share of `end`
const EDGE_WIDEST: f32 = 46.0;
const EDGE_RISE: f32 = 18.0; // units a second, at the least

impl Edge {
    pub fn new() -> Edge {
        let (shift, spare) = match std::env::var("FANG_VK_FOREST_SHIFT") {
            Ok(v) => (v.trim().parse::<f32>().unwrap_or(0.0).max(-20.0).min(20.0), 20.0),
            Err(_) => (0.0, 0.0),
        };
        Edge { end: 0.0, wide: 1.0, spare: spare, shift: shift }
    }

    // The next frame's, `dt` seconds of the game after the last: nothing for a frame that is drawn again, as a report's picture is (a replay has
    // to come to the same). `fill`: the host builds the whole view at once.
    pub fn follow(&mut self, game: &Game, dt: f32, fill: bool) {
        let rad = game.world.radius;
        let (x, z) = (game.cam_pos.x, game.cam_pos.z);
        let gap = |lo: f32, v: f32| (lo - v).max(v - lo - 10.0).max(0.0);
        let mut free = (rad as f32) * 10.0 - self.spare;
        for dy in -rad..(rad + 1) {
            for dx in -rad..(rad + 1) {
                if !game.world.has(game.ccx + dx, game.ccy + dy) {
                    let (a, b) = (gap((dx * 10) as f32, x), gap((dy * 10) as f32, z));
                    free = free.min((a * a + b * b).sqrt());
                }
            }
        }
        if fill || free <= self.end {
            self.end = free;
        } else {
            self.end = free.min(self.end + dt.min(0.1) * EDGE_RISE.max(2.4 * (free - self.end)));
        }
        self.wide = (EDGE_SHARE * self.end).min(EDGE_WIDEST).max(1.0);
    }
}

// The one shape every stand-in is drawn as, in the units tree.vert expects: crown radius 1 across and height 1 up, the foot at 0. Two
// flat cones (a pine's layers, as scatter.rs's far_pine) of five sides, shaded grey so that the instance's colour tints it, the lower one
// a little darker: ten triangles with their own face normals. Winding is made to face outwards by the faces' own normals.
fn tree_shape() -> Vec<Vertex> {
    let mut v: Vec<Vertex> = Vec::new();
    cone(&mut v, 0.12, 0.9, 0.72, Color::rgb(214, 214, 214));
    cone(&mut v, 0.45, 0.6, 0.97, Color::rgb(255, 255, 255));
    v
}

// The shape of the trees of the far blocks: one cone of three sides, three triangles, as wide and tall on the whole as the two (the area of
// its outline seen from the side is theirs). Its normals are not the faces' own: they lean as far up as the two cones' do on average, so
// that a far tree is lit as a near one, and its grey is the mean of theirs.
fn far_tree_shape() -> Vec<Vertex> {
    let mut v: Vec<Vertex> = Vec::new();
    let col = [230u8, 230, 230, 255];
    let apex = Vec3::new(0.0, 1.0, 0.0);
    let r = 1.05f32;
    for i in 0..3 {
        let a0 = 2.0 * PI * (i as f32) / 3.0;
        let a1 = 2.0 * PI * ((i + 1) as f32) / 3.0;
        let mid = (a0 + a1) * 0.5;
        let b0 = Vec3::new(r * cos(a0), -0.03, r * sin(a0));
        let b1 = Vec3::new(r * cos(a1), -0.03, r * sin(a1));
        face(&mut v, [apex, b0, b1], Vec3::new(cos(mid), 1.1, sin(mid)), col);
    }
    v
}

// The branching trees' stand-in (Pal::forest): an outline that tree_forest.glsl turns to the camera and gives its size. A left and a right corner on each
// of the `rings` (their numbers in the outlines there), closed by a top, and with `trunk` a strip from the ground into the crown. A corner has its ring
// in the red, its side in the normal's x and a trunk in the blue; `tag` is the alpha, by which the shader tells the light shape from the near one.
fn forest_outline(rings: &[usize], trunk: bool, tag: u8) -> Vec<Vertex> {
    let mut v: Vec<Vertex> = Vec::new();
    let at = |ring: usize, side: i8, wood: u8| Vertex { pos: [0.0, 0.0, 0.0], normal: [side * 127, 0, 0, 0], color: [ring as u8, 0, wood, tag] };
    for k in 0..rings.len() {
        let r = rings[k];
        if k + 1 == rings.len() {
            v.extend_from_slice(&[at(r, -1, 0), at(r, 1, 0), at(4, 0, 0)]);
        } else {
            let q = rings[k + 1];
            v.extend_from_slice(&[at(r, -1, 0), at(r, 1, 0), at(q, 1, 0), at(r, -1, 0), at(q, 1, 0), at(q, -1, 0)]);
        }
    }
    if trunk {
        v.extend_from_slice(&[at(0, -1, 255), at(0, 1, 255), at(1, 1, 255), at(0, -1, 255), at(1, 1, 255), at(1, -1, 255)]);
    }
    v
}

// The same tree as a solid, a round crown on a trunk, for a frame that measures distances (FANG_VK_RANGE): the plain shader draws that one, and turns
// nothing to the camera.
fn forest_solid() -> Vec<Vertex> {
    let mut v: Vec<Vertex> = Vec::new();
    let high = [0.30f32, 0.50, 0.75, 0.92, 1.0];
    let wide = [0.6f32, 1.0, 0.9, 0.5, 0.0];
    let at = |ring: usize, i: usize| {
        let a = 2.0 * PI * (((i % SIDES) as f32) + 0.5 * ((ring % 2) as f32)) / (SIDES as f32);
        Vertex { pos: [wide[ring] * cos(a), high[ring], wide[ring] * sin(a)], normal: [snorm(cos(a)), 0, snorm(sin(a)), 0], color: [0; 4] }
    };
    for r in 0..4 {
        for i in 0..SIDES {
            // odd rings are turned by half a step: which corner of the one lies between two of the other
            let (up, down) = if r % 2 == 0 { (i, i + 1) } else { (i + 1, i) };
            outward(&mut v, at(r, i), at(r, i + 1), at(r + 1, up));
            if r < 3 {
                outward(&mut v, at(r + 1, i), at(r + 1, i + 1), at(r, down));
            }
        }
    }
    let foot = |ring: usize, i: usize| {
        let a = 2.0 * PI * ((i % 3) as f32) / 3.0;
        Vertex { pos: [0.05 * cos(a), 0.3 * (ring as f32), 0.05 * sin(a)], normal: [snorm(cos(a)), 0, snorm(sin(a)), 0], color: [0; 4] }
    };
    for i in 0..3 {
        outward(&mut v, foot(0, i), foot(0, i + 1), foot(1, i));
        outward(&mut v, foot(1, i), foot(1, i + 1), foot(0, i + 1));
    }
    v
}

// A triangle wound to face away from the shape's axis.
fn outward(v: &mut Vec<Vertex>, a: Vertex, b: Vertex, c: Vertex) {
    let p = |q: &Vertex| Vec3::new(q.pos[0], q.pos[1], q.pos[2]);
    let n = (p(&b) - p(&a)).cross(p(&c) - p(&a));
    let mid = p(&a) + p(&b) + p(&c) - Vec3::new(0.0, 1.5, 0.0);
    v.push(a);
    if n.dot(mid) < 0.0 {
        v.push(c);
        v.push(b);
    } else {
        v.push(b);
        v.push(c);
    }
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
// colours them), the two slopes four times, once in each roof colour of the palette (alpha = its index: the house mode keeps the
// record's), and a hangar's big door on the +z wall (alpha 4: a house's is left out), where airfield.rs has it: 0.7 of the width, from
// 10 to 160 of the wall's 210 units. Twenty-eight triangles, a house's twelve of them drawn for nothing, each wound so that its own
// normal faces outwards.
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
    let c = game.world.pal.door;
    let door = [c.r, c.g, c.b, 4u8];
    let (y0, y1) = (10.0f32 / 210.0, 160.0f32 / 210.0);
    face(&mut v, [p(-0.7, y0, 1.0), p(0.7, y0, 1.0), p(0.7, y1, 1.0)], p(0.0, 0.0, 1.0), door);
    face(&mut v, [p(-0.7, y0, 1.0), p(0.7, y1, 1.0), p(-0.7, y1, 1.0)], p(0.0, 0.0, 1.0), door);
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
