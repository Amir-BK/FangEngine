// farforest - trees beyond the chunks: where the stand-ins of the distant forest stand (worldvk's FANG_VK_FAR, drawn as instances of one
// small shape on top of the far terrain). No drawing and no Vulkan in here, and no clock: a tile's trees are a pure function of the seed, the
// tile, the thinning band it is built for and the far map it stands on.
//
// The world is cut into tiles of 8 x 8 chunks (240 m, 8,000 game units). A tile holds the same candidate spots the chunks' scatter has
// (scatter.rs: one spot to each 200-unit cell, the same hashes, so a stand-in is exactly where the real tree would be and the forest has
// no seam where the real trees end), decided by the same roll against the chunks' own probability (0.5 in a chunk of a forest zone and
// 0.2 elsewhere, by the same forest field at the chunk's middle; a swamp has 0.4 and 0.28, and a desert no trees but saguaros, in groves: scatter.rs cactus_chance), times the keep factor of the
// tile's distance band: the farther the tile, the thinner the forest and the bigger each stand-in, so that the crowns still cover about
// what they would and the number of trees stays in budget (with the branching trees the shader thins them and makes them bigger, one by one by a
// rank in the record: docs/design/forest.md; the band only leaves out what is never drawn). The tree line follows scatter.rs too (none above about 190 m, none on
// ground steeper than 40%, thinned in between, mountain layer only). A stand-in's height comes from the far map that is displayed
// (Layer::ground_at), so the trees stand on the surface the far pass marches, and beyond band 0 so do the slope and the nearness to a
// lake; a texel is the same in every map that holds it, so a tile does not change when the map is baked again (only when the seed does).
//
// Roads and lot pads are kept clear as the chunks keep them (scatter.rs: may_stand), in towns too: the tile gathers what a chunk's context
// (terrain.rs: Ctx) knows of them, the road centre lines (the lattice window; an organic town's streets and gate stubs) and the pads (the
// grid lots' rectangles, derived here as Ctx::new derives them; an organic town's from its cached plan), and asks the same questions of
// them. An organic town's plan costs many milliseconds to make, so only the bands up to PLAN_BAND ask for it (the distant houses make
// the same plans); in the farther bands no stand-in stands inside an organic town's circle, which needs no plan. Airfields are a function
// of the seed, cached in the world's cache, and placing one costs about 12 ms (more than a frame's share of tile building), so they are
// looked at only when the caller asks (`clear_air`, which worldvk does): then no lot beside them and no stand-in within scatter.rs's
// AIR_CLEAR of a runway, an apron or the airfield's track, as the chunks keep. Inside the chunk view no stand-in is drawn (every chunk
// has its own trees, the far variant's as this file's shape: scatter.rs).
//
// Water and the tree line depend on the ground itself: the chunks take away what stands on ground below WATER_Y + 5 (which is also the
// flat ground some metres round a lake) and thin by the height and steepness of their mesh. Band 0, the trees next to the chunks' own,
// works out that mesh under a spot where it can matter: the nodes as Ctx::relief_node has them (with the lakes' real shapes, from the
// world's cache), without the pads' terraces. It matters near a lake, on ground that is low, and where the mountain layer is high or
// steep. The farther bands take both from the far map (the lowest corner of the map cell; its height and slope), which is close, not
// exact.

use worldgen::airfield::Airfield;
use fang::color::Color;
use worldgen::biome::{biome_weights, field_weights, DESERT, SWAMP, TEMPERATE};
use worldgen::edits;
use worldgen::hash::{roll, Seed};
use worldgen::noise::{exp, smooth, soft_min};
use worldgen::organic::{lot_near, lot_pad, rpad_distance, town_gates, OGate};
use worldgen::relief;
use worldgen::roads::{build_lattice, dir_x, dir_y, floor_div, lot_at, organic_radius, region_of, town_at, Lattice, Lot, Town, TownCache, FOOTPRINT_EXTRA, OMT, OMT_F};
use worldgen::terrain::{Fresh, altitude_at, has_hills, hills_raw, pad_distance, rect_distance, spawn_mask, Cache, BANK, FLAT_ROAD, FLAT_WATER, GUARD, HILL_CAP, NODE, REACH, TOUCH_BANK};
use worldgen::trees::PINE;
use worldgen::water::{depth, Field};
use worldgen::zones::{chunk_biome, forest_chunk, lake_with, lakes_near, spot_biome, zone_factor, zone_for_chunk, Lobes, REGION, ZONE_FOREST, ZONE_LAKE, ZONE_PLAIN};

use crate::chunk::{surf, WATER_Y};
use crate::farmap::Layer;
use crate::gfx::Pal;
use crate::grove::{self, GroveTree};
use crate::scatter::{cactus_chance, cactus_height, CACTUS_MOST, far_colour, grows, may_stand, placed_cell, placed_tree, spot_of, steep_at, too_wet, tree_line, ROAD_CLEAR, STAND_IN_LIFT};

pub const TILE_CHUNKS: i32 = 8;
pub const TILE_GU: f64 = 8000.0; // a tile's side, game units
const CELLS: i32 = 40; // cells of 200 units across a tile
pub const SPAN_GU: f64 = 12800.0; // what the 16 bits of a stand-in's x and z cover (128 renderer units)
pub const BANDS: usize = 6;
pub const PLAN_BAND: i32 = 2; // the farthest band (4 km) that reads organic towns' plans: well within what the plan cache holds

// The thinning bands: the distance from the camera to the middle of the tile, in kilometres, up to which a band goes (the last one has no end).
const BAND_KM: [f64; 5] = [1.5, 2.5, 4.0, 6.0, 9.0];
// of the spots the chunks would put a tree on, the share that get a stand-in, and how much bigger the stand-in is
const BAND_KEEP: [f64; 6] = [1.0, 0.7, 0.5, 0.35, 0.25, 0.18];
const BAND_SCALE: [f64; 6] = [1.0, 1.18, 1.4, 1.65, 1.95, 2.3];
const GU_PER_KM: f64 = 33333.333333333336;
const ROAD_BIN: f64 = 700.0; // a road line is in a chunk's bin if it comes this close to the chunk (see road_near)
const ROAD_FAR: f64 = ROAD_CLEAR + 142.0; // from here on Ctx::road_near is above ROAD_CLEAR: it is at least the distance less a node cell's diagonal
const WET_BIN: f64 = 600.0; // a lake's cover is in a chunk's bin if it comes this close to the chunk: from farther out it leaves the ground dry
const LOW_H: f64 = 25.0; // the far map's height below which band 0 looks at the mesh for water even with no lake near
const HIGH_H: f64 = 2000.0; // the far map's height and slope above which band 0 looks at the mesh for the tree line (which begins
const STEEP: f64 = 0.07; // at 3000 and 0.15)
const NOT_YET: f32 = -1.0e9; // a mesh node not worked out
const RING: i32 = TILE_CHUNKS + 2; // chunk middles across a tile and the ring round it
// A saguaro's stand-in is the trees' two cones drawn thin: this radius gives them the outline, seen from the side, of the chunks' five-sided
// prism of radius 9.
const CACTUS_R: f64 = 17.5;
// The farthest band with saguaros (to 6 km): a 3 m plant grown 1.65 times is half a pixel tall at 720p there, and farther it cannot be seen.
const CACTUS_BAND: i32 = 3;

// One stand-in as the GPU record wants it (fangvk's TreeInstance has the same twelve bytes): the position in the tile's corner frame as
// 16 bits across SPAN_GU, the height of the ground in game units, the turn and the shape of the crown (turn * 256 + shape), the colour
// and the height in steps of 3 game units.
#[derive(Clone, Copy)]
pub struct TreeInst {
    pub x: u16,
    pub z: u16,
    pub y: u16,
    pub w: u16,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub size: u8,
}

// The band for a tile whose middle is `dist` game units from the camera.
pub fn band_for(dist: f64) -> i32 {
    let km = dist / GU_PER_KM;
    let mut b = 0usize;
    while b < 5 && km >= BAND_KM[b] {
        b += 1;
    }
    b as i32
}

// The share of the chunks' spots that get a tree in a band, and the size factor.
pub fn band_keep(band: i32) -> f64 {
    BAND_KEEP[(band.max(0) as usize).min(BANDS - 1)]
}

pub fn band_scale(band: i32) -> f64 {
    BAND_SCALE[(band.max(0) as usize).min(BANDS - 1)]
}

// Does the circle of town `t`'s streets, widened by `margin`, reach the square of tile (tx, ty)? The organic towns whose plan a tile of
// houses or streets reads.
pub fn town_reaches(t: &Town, tx: i32, ty: i32, margin: f64) -> bool {
    let ox = (tx as f64) * TILE_GU;
    let oy = (ty as f64) * TILE_GU;
    let r = organic_radius(t) + margin;
    let tcx = (t.cx as f64) * OMT_F;
    let tcy = (t.cy as f64) * OMT_F;
    let ddx = (ox - tcx).max(tcx - (ox + TILE_GU)).max(0.0);
    let ddy = (oy - tcy).max(tcy - (oy + TILE_GU)).max(0.0);
    ddx * ddx + ddy * ddy < r * r
}

// Is what building tile (tx, ty) would otherwise have to make first (milliseconds each, once) in the world's caches already: the airfields
// of its square (with `air`), and, in a world of organic towns and with `plan_margin` not negative, the plans of the towns that reach it
// by that margin? If not, one of them is made (a plan: a step of it) when `may_make` is set (which this then clears) and the answer is false: the tile waits.
// A caller that asks before each tile with one `may_make` a frame therefore makes at most one a frame. It does not change what a tile
// holds, only when it can be built without the work.
pub fn tile_ready(seed: &Seed, cache: &mut Cache, tx: i32, ty: i32, air: bool, plan_margin: f64, may_make: &mut bool) -> bool {
    let ox = (tx as f64) * TILE_GU;
    let oy = (ty as f64) * TILE_GU;
    let x1 = ox + TILE_GU;
    let y1 = oy + TILE_GU;
    if air {
        if let Some(t) = cache.air.missing(seed, ox, oy, x1, y1) {
            if *may_make {
                cache.air.get(seed, &mut cache.towns, &mut cache.lakes, &t);
                *may_make = false;
            }
            return false;
        }
    }
    if plan_margin >= 0.0 && cache.towns.organic {
        let mut towns: Vec<Town> = Vec::new();
        towns_near(seed, ox, oy, x1, y1, &mut towns);
        for k in 0..towns.len() {
            let t = towns[k];
            if town_reaches(&t, tx, ty, plan_margin) && !cache.org.is_cached(seed, t.tx, t.ty) {
                if *may_make {
                    cache.org.step(seed, &mut cache.lakes, &t);
                    *may_make = false;
                }
                return false;
            }
        }
    }
    true
}

// The regions whose lake can matter to the ground of tile (tx, ty): the cover of its water may come within WET_BIN of the tile.
fn lake_regions(seed: &Seed, towns: &mut TownCache, tx: i32, ty: i32) -> Vec<(i32, i32)> {
    let ox = (tx as f64) * TILE_GU;
    let oy = (ty as f64) * TILE_GU;
    let x1 = ox + TILE_GU;
    let y1 = oy + TILE_GU;
    let mut out: Vec<(i32, i32)> = Vec::new();
    for ry in (((oy - WET_BIN) / REGION).floor() as i32)..(((y1 + WET_BIN) / REGION).floor() as i32 + 1) {
        for rx in (((ox - WET_BIN) / REGION).floor() as i32)..(((x1 + WET_BIN) / REGION).floor() as i32 + 1) {
            if let Some(l) = lake_with(seed, towns, rx, ry) {
                if rect_distance(l.x, l.y, ox, oy, x1, y1) < l.r + WET_BIN {
                    out.push((rx, ry));
                }
            }
        }
    }
    out
}

// tile_ready for the lake shapes that a tile of band 0 reads (a few milliseconds each, once; the chunks near the camera make the same).
pub fn lakes_ready(seed: &Seed, cache: &mut Cache, tx: i32, ty: i32, may_make: &mut bool) -> bool {
    let regions = lake_regions(seed, &mut cache.towns, tx, ty);
    for k in 0..regions.len() {
        let (rx, ry) = regions[k];
        if !cache.lakes.is_cached(seed, rx, ry) {
            if *may_make {
                cache.lakes.slot(seed, rx, ry);
                *may_make = false;
            }
            return false;
        }
    }
    true
}

// The stand-ins of tile (tx, ty) for a band, appended to `out` (which is cleared first).
pub fn build_tile(seed: &Seed, cache: &mut Cache, layer: &Layer, pal: &Pal, tx: i32, ty: i32, band: i32, organic: bool, clear_air: bool, out: &mut Vec<TreeInst>) {
    let mut woods: Vec<FarTree> = Vec::new();
    build_woods(seed, cache, layer, pal, tx, ty, band, organic, clear_air, out, &mut woods);
}

// A branching tree beyond the chunks as the chunk would list it (x and y from the tile's corner, on the far map's ground), and its rank
// (0 to 1: how early it goes with the distance). Only the tiles of the bands up to WOODS_BAND list them: to 9 km, which one sees through a scope as
// though it were little more than 1.
pub const WOODS_BAND: i32 = 4;

#[derive(Clone, Copy)]
pub struct FarTree {
    pub tree: GroveTree,
    pub rank: f32,
}

// build_tile, and into `woods` (cleared first) the branching trees themselves, which are drawn with their leaves some way beyond the chunks.
pub fn build_woods(seed: &Seed, cache: &mut Cache, layer: &Layer, pal: &Pal, tx: i32, ty: i32, band: i32, organic: bool, clear_air: bool, out: &mut Vec<TreeInst>, woods: &mut Vec<FarTree>) {
    out.clear();
    woods.clear();
    generated(seed, cache, layer, pal, tx, ty, band, organic, clear_air, out, woods);
    if cache.edits.places.len() > 0 {
        placed(seed, cache, layer, pal, tx, ty, band, out, woods);
    }
    if pal.forest {
        planted(seed, cache, pal, tx, ty, band, out, woods);
    }
}

// The poplars of the statue's park (statuepark_trees.rs), as the chunks list them.
fn planted(seed: &Seed, cache: &mut Cache, pal: &Pal, tx: i32, ty: i32, band: i32, out: &mut Vec<TreeInst>, woods: &mut Vec<FarTree>) {
    let (ox, oy) = ((tx as f64) * TILE_GU, (ty as f64) * TILE_GU);
    let trees = match cache.laid(seed) {
        Some(net) if net.civic => match &net.places.park {
            Some(park) => crate::statuepark_trees::all(park),
            None => return,
        },
        _ => return,
    };
    for t in trees.iter() {
        if t.x < ox || t.x >= ox + TILE_GU || t.y < oy || t.y >= oy + TILE_GU || cache.edits.gone(edits::TREE, t.x, t.y) {
            continue;
        }
        let tree = crate::statuepark_trees::grown(pal, t, t.x - ox, t.y - oy, t.z);
        // (a planted row stays as long as anything does: a low rank)
        let rank = 0.05;
        out.push(tall_stand_in(t.x, t.y, ox, oy, t.z, t.high, tree.spread as f64, tree.species as usize, rank, tree.leaf, (tree.turn as f64) / 256.0));
        if band <= WOODS_BAND {
            woods.push(FarTree { tree: tree, rank: rank as f32 });
        }
    }
}

// The stand-in of a tree with its foot at (x, y), on the far map's ground of height `ground`: `height` as drawn, the crown's radius as a
// share of it, the colour, and the roll that turns it.
fn stand_in(x: f64, y: f64, ox: f64, oy: f64, ground: f64, height: f64, ratio: f64, col: Color, turn_roll: f64) -> TreeInst {
    let lx = (x - ox) / SPAN_GU * 65535.0 + 0.5;
    let lz = (y - oy) / SPAN_GU * 65535.0 + 0.5;
    let turn = (turn_roll * 256.0) as u32;
    let shape = ((ratio / 0.6).min(1.0) * 255.0 + 0.5) as u32;
    TreeInst {
        x: lx.max(0.0).min(65535.0) as u16,
        z: lz.max(0.0).min(65535.0) as u16,
        y: (ground + 0.5).max(0.0).min(65535.0) as u16,
        w: (turn.min(255) * 256 + shape.min(255)) as u16,
        r: col.r,
        g: col.g,
        b: col.b,
        size: (height / 3.0 + 0.5).max(1.0).min(255.0) as u8,
    }
}

// The stand-in of a branching tree (grove.rs), `th` high as drawn. tree.vert has the outlines of the species and thins the forest out itself,
// tree by tree as the distance grows and the others wider for it, so a record is the same whatever band its tile was built for; a band only
// leaves out the trees that are gone at every distance it is for. `rank` (0 to 1) says how early the tree goes. The fourth number, from
// the top: turn 3 bits, species 3 (CACTUS: a saguaro), the rank's low 2, how wide it is for its species 4 (0.80 to 1.25), the rank's high 4.
fn tall_stand_in(x: f64, y: f64, ox: f64, oy: f64, ground: f64, th: f64, spread: f64, kind: usize, rank: f64, col: Color, turn_roll: f64) -> TreeInst {
    let mut t = stand_in(x, y, ox, oy, ground, th, 0.0, col, 0.0);
    t.size = (th / TALL_STEP + 0.5).max(1.0).min(255.0) as u8;
    let turn = ((turn_roll * 8.0) as u16).min(7);
    let wide = ((spread - 0.80) / 0.03 + 0.5).max(0.0).min(15.0) as u16;
    let early = ((rank * 64.0) as u16).min(63);
    t.w = (turn << 13) | ((kind as u16) << 10) | ((early & 3) << 8) | (wide << 4) | (early >> 2);
    t
}

pub const TALL_STEP: f64 = grove::TALLEST / 255.0; // of the height in the record of a branching tree (tree_forest.glsl), a plain one's is 3
const CACTUS: usize = 7; // the species number of a saguaro among them

// The stand-in of a saguaro `height` high, `scale` times that in its band (branching trees around it: tree.vert does that).
fn cactus_stand_in(pal: &Pal, x: f64, y: f64, ox: f64, oy: f64, ground: f64, height: f64, scale: f64, ratio: f64, rank: f64, turn_roll: f64) -> TreeInst {
    if pal.forest {
        return tall_stand_in(x, y, ox, oy, ground, height, 1.0, CACTUS, rank, pal.saguaro, turn_roll);
    }
    stand_in(x, y, ox, oy, ground, height * scale, ratio, pal.saguaro, turn_roll)
}

// The trees an edit file places in the tile (by their own place alone), thinned and enlarged by the band as the others are, by a hash of
// their place; band 0 holds all.
fn placed(seed: &Seed, cache: &mut Cache, layer: &Layer, pal: &Pal, tx: i32, ty: i32, band: i32, out: &mut Vec<TreeInst>, woods: &mut Vec<FarTree>) {
    let keep_b = band_keep(band);
    let scale = band_scale(band);
    let ox = (tx as f64) * TILE_GU;
    let oy = (ty as f64) * TILE_GU;
    let mut lobes = Lobes::new();
    for k in 0..cache.edits.places.len() {
        let p = cache.edits.places[k];
        if p.kind != edits::TREE || p.x < ox || p.x >= ox + TILE_GU || p.y < oy || p.y >= oy + TILE_GU {
            continue;
        }
        let cactus = p.variant == edits::TREE_CACTUS;
        let (gx, gy) = placed_cell(p.x, p.y);
        if (cactus && band > CACTUS_BAND) || roll(gx, gy, 63) >= keep_b {
            continue;
        }
        let g = match layer.ground_at(p.x, p.y) {
            Some(g) => g,
            None => continue,
        };
        if cactus {
            let ch = cactus_height(gx, gy) * p.size;
            out.push(cactus_stand_in(pal, p.x, p.y, ox, oy, g.h, ch, scale, CACTUS_R * p.size / ch, roll(gx, gy, 63), roll(gx, gy, 29)));
            continue;
        }
        // a forest's trees are taller: the chunk's own rule in band 0, by the far map's water beyond
        let cx = edits::chunk_of(p.x);
        let cy = edits::chunk_of(p.y);
        let mx = ((cx as f64) + 0.5) * 1000.0;
        let my = ((cy as f64) + 0.5) * 1000.0;
        let forest = if band == 0 {
            let mut water: Vec<[f64; 4]> = Vec::new();
            let lakes = lakes_near(seed, &mut cache.lakes, cx, cy, &mut water);
            zone_for_chunk(seed, &lakes, &mut lobes, cx, cy) == ZONE_FOREST
        } else {
            let lake = match layer.ground_at(mx, my) {
                Some(g) => g.low < WATER_Y,
                None => false,
            };
            !lake && forest_chunk(seed, &mut lobes, mx, my)
        };
        let hs = if forest { 1.45 } else { 1.0 };
        let (ts, swamp, _, _, _) = placed_tree(p.variant, p.x, p.y, hs, p.size);
        let kind = grove::placed_species(p.variant, p.x, p.y);
        let ts = grove::raised(pal, ts, p.x, p.y, hs, kind);
        let th = if swamp { ts.height * 1.15 } else { ts.height };
        let pine = ts.kind == PINE && !swamp;
        let ratio = if pine { ts.canopy_r / ts.height } else { 0.4 };
        let lift = if pine { 1.0 } else { STAND_IN_LIFT };
        let col = far_colour(pal, ts.kind, swamp, ts.tint * lift);
        if pal.forest {
            let col = grove::crown_colour(pal, &ts, kind, gx, gy);
            out.push(tall_stand_in(p.x, p.y, ox, oy, g.h, th, grove::spread_of(&ts), kind, roll(gx, gy, 63), col, roll(gx, gy, 29)));
            if band <= WOODS_BAND {
                woods.push(FarTree { tree: grove::tree_with(pal, &ts, kind, th, p.x - ox, p.y - oy, g.h, gx, gy, col), rank: roll(gx, gy, 63) as f32 });
            }
        } else {
            out.push(stand_in(p.x, p.y, ox, oy, g.h, th * scale, ratio, col, roll(gx, gy, 29)));
        }
    }
}

// The stand-ins of the seed's own trees, less those an edit file removes.
fn generated(seed: &Seed, cache: &mut Cache, layer: &Layer, pal: &Pal, tx: i32, ty: i32, band: i32, organic: bool, clear_air: bool, out: &mut Vec<TreeInst>, woods: &mut Vec<FarTree>) {
    let keep_b = band_keep(band);
    let scale = band_scale(band);
    let ox = (tx as f64) * TILE_GU;
    let oy = (ty as f64) * TILE_GU;

    // the biome of the whole tile when the middle and the corners agree (the weights change over kilometres), else one spot at a time
    let mut all_t = true;
    let mut all_d = true;
    let mut all_s = true;
    for k in 0..5 {
        let px = ox + if k == 1 || k == 3 { TILE_GU } else if k == 4 { TILE_GU * 0.5 } else { 0.0 };
        let py = oy + if k == 2 || k == 3 { TILE_GU } else if k == 4 { TILE_GU * 0.5 } else { 0.0 };
        let w = field_weights(seed, px, py);
        if w.temperate < 1.0 {
            all_t = false;
        }
        if w.desert < 1.0 {
            all_d = false;
        }
        if w.swamp < 1.0 {
            all_s = false;
        }
    }
    let mut tile_biome = -1;
    if all_t {
        tile_biome = TEMPERATE;
    } else if all_d {
        tile_biome = DESERT;
    } else if all_s {
        tile_biome = SWAMP;
    }
    let cacti = band <= CACTUS_BAND;
    if tile_biome == DESERT && !cacti {
        return;
    }
    // no spot of the tile has a probability above this
    let most = if tile_biome == DESERT { CACTUS_MOST } else if pal.forest { grove::DENSEST } else { 0.5 };

    // the airfields near the tile (only with `clear_air`), and the roads and pads
    let mut air: Vec<Airfield> = Vec::new();
    if clear_air {
        cache.air.near(seed, &mut cache.towns, &mut cache.lakes, ox, oy, ox + TILE_GU, oy + TILE_GU, &mut air);
    }
    let mut ground = TileGround::new(seed, cache, &air, organic, band <= PLAN_BAND, ox, oy);
    let near = band == 0; // water and the tree line by the chunk's own mesh
    if near {
        ground.add_lakes(seed, cache, tx, ty);
    }

    // the chunks' own rule, chunk by chunk (scatter.rs): forest or not by the forest field at the chunk's middle, never over a lake
    let mut lobes = Lobes::new();
    let mut forest = [false; 64];
    for cj in 0..TILE_CHUNKS {
        for ci in 0..TILE_CHUNKS {
            let mx = ox + ((ci as f64) + 0.5) * 1000.0;
            let my = oy + ((cj as f64) + 0.5) * 1000.0;
            let lake = if near {
                ground.lake_depth(mx, my) > 0.0
            } else {
                match layer.ground_at(mx, my) {
                    Some(g) => g.low < WATER_Y,
                    None => false,
                }
            };
            forest[(cj * TILE_CHUNKS + ci) as usize] = !lake && forest_chunk(seed, &mut lobes, mx, my);
        }
    }
    if near {
        ground.add_regional(seed, &mut lobes, &forest);
        if let Some(net) = cache.network(seed) {
            for cj in 0..TILE_CHUNKS {
                for ci in 0..TILE_CHUNKS {
                    ground.fresh.push(Fresh::of(net, tx * TILE_CHUNKS + ci, ty * TILE_CHUNKS + cj));
                }
            }
        }
    }

    let site = worldgen::outposts::site(seed, cache, tx, ty);
    let gone = cache.edits.near(ox, oy, ox + TILE_GU, oy + TILE_GU);
    for jj in 0..CELLS {
        for ii in 0..CELLS {
            let gx = tx * CELLS + ii;
            let gy = ty * CELLS + jj;
            let rt = roll(gx, gy, 21);
            if rt >= most * keep_b {
                continue;
            }
            let (x, y) = spot_of(gx, gy);
            if let Some(s) = site {
                if (x - s.x).abs().max((y - s.y).abs()) < s.half + 80.0 {
                    continue;
                }
            }
            if seed.island > 0 && worldgen::island::coast_dist(seed, x, y) < worldgen::island::BEACH * 0.75 {
                continue;
            }
            if in_town(&ground.closed, true, x, y, 0.0) {
                continue;
            }
            let g = match layer.ground_at(x, y) {
                Some(g) => g,
                None => continue,
            };
            let mut bi = tile_biome;
            if bi < 0 {
                bi = spot_biome(seed, x, y);
            }
            if bi == DESERT && !cacti {
                continue;
            }
            let chunk = ((jj / 5) * TILE_CHUNKS + ii / 5) as usize;
            let in_forest = forest[chunk];
            // a tree, or in the desert a saguaro (one of the two is 0)
            let p = grove::chance(pal, in_forest, bi, x, y) + cactus_chance(bi, x, y);
            if rt >= p * keep_b {
                continue;
            }
            // (its rank below stays rt / p, the whole share: the bands and tree.vert thin by that)
            if bi != DESERT && !grows(seed, in_forest, rt, p, x, y) {
                continue;
            }
            // off the roads and the pads, and (with `clear_air`, as the chunks keep) away from a runway, an apron and the airfield's track
            let air_clear = clear_of_all(&air, organic, x, y, grove::air_room(pal)); // true with no airfields gathered
            if !may_stand(ground.road_near(chunk, x, y), ground.on_pad(chunk, x, y), air_clear) {
                continue;
            }
            if bi != DESERT && worldgen::power::in_swath(&ground.swath, x, y) {
                continue;
            }
            // water and the mountain layer's tree line, as scatter.rs: by the chunk's mesh in band 0, by the far map beyond
            if near {
                let high = seed.relief && (g.h > HIGH_H || g.slope > STEEP);
                if high || g.h < LOW_H || (seed.island > 0 && g.low < WATER_Y + 20.0) || !ground.water[chunk].is_empty() || (ground.fresh.len() > 0 && !ground.fresh[chunk].none) {
                    let cox = ox + ((ii / 5) as f64) * 1000.0;
                    let coy = oy + ((jj / 5) as f64) * 1000.0;
                    let lx = x - cox;
                    let ly = y - coy;
                    let h = ground.mesh_height(seed, chunk, cox, coy, lx, ly);
                    if too_wet(h) || (ground.fresh.len() > 0 && !ground.fresh[chunk].none && ground.fresh[chunk].bars(x, y, h)) {
                        continue;
                    }
                    if seed.relief {
                        let steep = ground.mesh_steep(seed, chunk, cox, coy, lx, ly);
                        if roll(gx, gy, 28) >= tree_line(h, steep) {
                            continue;
                        }
                    }
                }
            } else {
                if too_wet(g.low) {
                    continue;
                }
                if seed.relief {
                    if roll(gx, gy, 28) >= tree_line(g.h, g.slope) {
                        continue;
                    }
                }
            }
            let hs = if in_forest { 1.45 } else { 1.0 };
            // (beyond band 0 no lake is gathered: an alder on a shore is another tree there, too far off to tell)
            let kind = if pal.forest { grove::species(seed, in_forest, bi, ground.lake_depth(x, y), x, y) } else { 0 };
            let ts = grove::lowered(pal, grove::style(pal, x, y, hs, kind), &air, x, y);
            let swamp = bi == SWAMP;
            let mut height = ts.height * scale;
            if swamp {
                height = height * 1.15;
            }
            let mut ratio = if ts.kind == PINE && !swamp { ts.canopy_r / ts.height } else { 0.4 };
            let lift = if ts.kind == PINE && !swamp { 1.0 } else { STAND_IN_LIFT };
            let col = far_colour(pal, ts.kind, swamp, ts.tint * lift);
            if bi == DESERT {
                let ch = cactus_height(gx, gy);
                height = ch;
                ratio = CACTUS_R / ch;
            }
            if gone.gone(edits::TREE, x, y) {
                continue;
            }
            if bi == DESERT {
                out.push(cactus_stand_in(pal, x, y, ox, oy, g.h, height, scale, ratio, rt / p, roll(gx, gy, 29)));
                continue;
            }
            if pal.forest {
                let col = grove::crown_colour(pal, &ts, kind, gx, gy);
                out.push(tall_stand_in(x, y, ox, oy, g.h, height / scale, grove::spread_of(&ts), kind, rt / p, col, roll(gx, gy, 29)));
                if band <= WOODS_BAND {
                    woods.push(FarTree { tree: grove::tree_with(pal, &ts, kind, height / scale, x - ox, y - oy, g.h, gx, gy, col), rank: (rt / p) as f32 });
                }
                continue;
            }
            out.push(stand_in(x, y, ox, oy, g.h, height, ratio, col, roll(gx, gy, 29)));
        }
    }
}

// The towns whose footprint can reach the rectangle (x0, y0)-(x1, y1) (game units), appended to `out` (which is cleared first). A town's
// streets and lots stay within 5,200 units of its centre (the largest, an organic town of 4,450 and its lots), and its centre is in its
// region (40 x 40 lattice cells), so the regions of the rectangle widened by that are enough.
pub fn towns_near(seed: &Seed, x0: f64, y0: f64, x1: f64, y1: f64, out: &mut Vec<Town>) {
    out.clear();
    let m = 5200.0;
    let rx0 = region_of(floor_div((x0 - m).floor() as i32, OMT));
    let rx1 = region_of(floor_div((x1 + m).floor() as i32, OMT));
    let ry0 = region_of(floor_div((y0 - m).floor() as i32, OMT));
    let ry1 = region_of(floor_div((y1 + m).floor() as i32, OMT));
    for ry in ry0..(ry1 + 1) {
        for rx in rx0..(rx1 + 1) {
            let t = town_at(seed, rx, ry);
            if t.ok {
                out.push(t);
            }
        }
    }
}

// Is the point inside a town's footprint (widened by `extra` game units)? Grid towns: the square of lattice cells their streets cover, plus
// the lots beside them (FOOTPRINT_EXTRA and one cell); organic towns: the circle of their streets and a lot's depth beyond. `organic` is
// the world's option (the lattice has no streets inside an organic town's circle).
pub fn in_town(towns: &[Town], organic: bool, x: f64, y: f64, extra: f64) -> bool {
    for k in 0..towns.len() {
        let t = towns[k];
        if organic {
            let dx = x - (t.cx as f64) * OMT_F;
            let dy = y - (t.cy as f64) * OMT_F;
            let r = organic_radius(&t) + 500.0 + extra;
            if dx * dx + dy * dy < r * r {
                return true;
            }
        } else {
            let dx = (x / OMT_F - (t.cx as f64)).abs();
            let dy = (y / OMT_F - (t.cy as f64)).abs();
            let r = (t.size as f64) + FOOTPRINT_EXTRA + 1.0 + extra / OMT_F;
            if dx < r && dy < r {
                return true;
            }
        }
    }
    false
}

fn clear_of_all(air: &Vec<Airfield>, organic: bool, x: f64, y: f64, clear: f64) -> bool {
    for a in 0..air.len() {
        if !air[a].clear_of(organic, x, y, clear) {
            return false;
        }
    }
    true
}

// Distance from a point to the segment (terrain.rs: seg_dist, the same operations, so the same value).
fn seg_dist(x: f64, y: f64, s: &[f64; 4]) -> f64 {
    let vx = s[2] - s[0];
    let vy = s[3] - s[1];
    let l2 = vx * vx + vy * vy;
    let mut t = 0.0;
    if l2 != 0.0 {
        t = (((x - s[0]) * vx + (y - s[1]) * vy) / l2).min(1.0).max(0.0);
    }
    let dx = x - (s[0] + t * vx);
    let dy = y - (s[1] + t * vy);
    (dx * dx + dy * dy).sqrt()
}

// The distance to the nearest of the lines, at most 1e4 (terrain.rs: road_reach and the road nodes' cap).
fn reach_of(lines: &Vec<[f64; 4]>, x: f64, y: f64) -> f64 {
    let mut best = 1.0e4;
    for k in 0..lines.len() {
        let d = seg_dist(x, y, &lines[k]);
        if d < best {
            best = d;
        }
    }
    best
}

// What a tile knows of the roads and the lot pads of its chunks, sorted by chunk (the index of `forest` in build_tile), so that a spot
// looks only at what can matter to it. It answers Ctx::road_near and Ctx::on_pad (terrain.rs) as the spot's own chunk would.
struct TileGround {
    ox: f64,
    oy: f64,
    roads: Vec<Vec<[f64; 4]>>, // centre lines
    pads: Vec<Vec<[f64; 9]>>,  // the grid's lot pads: rectangles along the axes (terrain.rs)
    rpads: Vec<Vec<[f64; 9]>>, // an organic town's: rotated rectangles (organic.rs)
    bare: Vec<[f64; 9]>, // where nothing grows though no ground is levelled (IsleRoads::cleared, a transformer yard)
    swath: Vec<[f64; 5]>, // the power lines whose swath reaches the tile (power.rs): no tree grows in it
    closed: Vec<Town>,         // organic towns whose plan was not asked for: nothing stands inside their circle
    // band 0 only (add_lakes): the lakes near the tile, the rectangles of their water's cover, and the mesh nodes worked out so far
    lakes: Vec<Field>,
    water: Vec<Vec<[f64; 4]>>,
    hn: Vec<[f32; 121]>, // empty until a node is asked for
    fresh: Vec<Fresh>,   // the rolling land's water in each chunk (empty without it)
    regional: Vec<f64>,  // the hills' regional factor at the middles of the tile's chunks and one ring round them (RING across)
    dune: Vec<f64>,      // and 1 where those chunks have dunes (zones::dune_at_chunk)
}

// The chunks of the tile that the box (x0, y0)-(x1, y1) touches: first and last column and row, empty when it misses the tile.
fn chunks_of(ox: f64, oy: f64, x0: f64, y0: f64, x1: f64, y1: f64) -> [i32; 4] {
    let i0 = ((x0 - ox) / 1000.0).floor().max(0.0) as i32;
    let j0 = ((y0 - oy) / 1000.0).floor().max(0.0) as i32;
    let i1 = ((x1 - ox) / 1000.0).floor().min((TILE_CHUNKS - 1) as f64) as i32;
    let j1 = ((y1 - oy) / 1000.0).floor().min((TILE_CHUNKS - 1) as f64) as i32;
    [i0, j0, i1, j1]
}

impl TileGround {
    // `plans`: take the streets and lots of organic towns from their plans (else only their gate stubs, and the town goes in `closed`).
    fn new(seed: &Seed, cache: &mut Cache, air: &Vec<Airfield>, organic: bool, plans: bool, ox: f64, oy: f64) -> TileGround {
        let mut g = TileGround { ox: ox, oy: oy, roads: Vec::new(), pads: Vec::new(), rpads: Vec::new(), bare: Vec::new(), swath: Vec::new(), closed: Vec::new(), lakes: Vec::new(), water: Vec::new(), hn: Vec::new(), fresh: Vec::new(), regional: Vec::new(), dune: Vec::new() };
        for _k in 0..(TILE_CHUNKS * TILE_CHUNKS) {
            g.roads.push(Vec::new());
            g.pads.push(Vec::new());
            g.rpads.push(Vec::new());
            g.water.push(Vec::new());
        }
        let x1 = ox + TILE_GU;
        let y1 = oy + TILE_GU;
        let mut towns: Vec<Town> = Vec::new();
        if organic {
            towns_near(seed, ox - 2000.0, oy - 2000.0, x1 + 2000.0, y1 + 2000.0, &mut towns);
        }
        // the lattice from two cells before the tile's corner: every lot whose pad can reach the tile, and its neighbours, are inside it
        let ix0 = floor_div(ox as i32, OMT);
        let iy0 = floor_div(oy as i32, OMT);
        let lat = build_lattice(seed, &mut cache.towns, ix0 - 2, iy0 - 2);
        for k in 0..lat.nseg {
            let s = lat.seg[k];
            g.add_road([(s[0] * OMT) as f64, (s[1] * OMT) as f64, (s[2] * OMT) as f64, (s[3] * OMT) as f64]);
        }
        if lat.nseg > 0 {
            g.add_grid_pads(seed, &lat, air, &towns, organic, ix0 - 1, iy0 - 1);
        }
        // an organic town's streets, gate stubs and pads (the lattice has neither streets nor lots inside its circle)
        for k in 0..towns.len() {
            let t = towns[k];
            let tcx = (t.cx as f64) * OMT_F;
            let tcy = (t.cy as f64) * OMT_F;
            let ddx = (ox - tcx).max(tcx - x1).max(0.0);
            let ddy = (oy - tcy).max(tcy - y1).max(0.0);
            let r = organic_radius(&t) + 1800.0;
            if ddx * ddx + ddy * ddy >= r * r {
                continue;
            }
            if !plans && seed.laid() {
                g.closed.push(t);
                continue;
            }
            if !plans {
                // the stubs that join the lattice's roads to the town need no plan
                let gates = town_gates(seed, &t, organic_radius(&t));
                for m in 0..gates.len() {
                    g.add_stub(&gates[m]);
                }
                g.closed.push(t);
                continue;
            }
            let si = cache.org.slot(seed, &mut cache.lakes, &t);
            let plan = &cache.org.slots[si];
            for m in 0..plan.pieces.len() {
                let p = plan.pieces[m];
                g.add_road([p.x1, p.y1, p.x2, p.y2]);
            }
            for m in 0..plan.gates.len() {
                g.add_stub(&plan.gates[m]);
            }
            for m in 0..plan.lots.len() {
                g.add_pad(lot_pad(&plan.lots[m]));
            }
        }
        // the roads between them, and the houses there, of an island that has its own (isleroads.rs)
        if let Some(net) = cache.laid(seed) {
            let mut pieces = Vec::new();
            net.pieces_near(ox, oy, x1, y1, 1000.0, &mut pieces);
            for m in 0..pieces.len() {
                let p = pieces[m];
                g.add_road([p.x1, p.y1, p.x2, p.y2]);
            }
            for m in 0..net.lots.len() {
                if lot_near(&net.lots[m], ox, oy, x1, y1, 1000.0) {
                    g.add_pad(lot_pad(&net.lots[m]));
                }
            }
            if let Some(lift) = &net.lift {
                for p in lift.pads() {
                    if p[0] > ox - 1000.0 && p[0] < x1 + 1000.0 && p[1] > oy - 1000.0 && p[1] < y1 + 1000.0 {
                        g.add_pad(p);
                    }
                }
            }
            if let Some(p) = net.cleared() {
                let far = p[4] + p[5] + 1000.0;
                if p[0] > ox - far && p[0] < x1 + far && p[1] > oy - far && p[1] < y1 + far {
                    g.bare.push(p);
                }
            }
            if let Some(power) = &net.power {
                power.lanes(ox, oy, x1, y1, &mut g.swath);
                for p in power.yard_pads() {
                    if p[0] > ox - 1500.0 && p[0] < x1 + 1500.0 && p[1] > oy - 1500.0 && p[1] < y1 + 1500.0 {
                        g.bare.push(p);
                    }
                }
            }
            for p in net.standing() {
                let far = p[4] + p[5] + 1000.0;
                if p[0] > ox - far && p[0] < x1 + far && p[1] > oy - far && p[1] < y1 + far {
                    g.add_pad(p);
                }
            }
        }
        g
    }

    fn add_pad(&mut self, p: [f64; 9]) {
        let h = (p[4] * p[4] + p[5] * p[5]).sqrt() + BANK;
        let c = chunks_of(self.ox, self.oy, p[0] - h, p[1] - h, p[0] + h, p[1] + h);
        for j in c[1]..(c[3] + 1) {
            for i in c[0]..(c[2] + 1) {
                self.rpads[(j * TILE_CHUNKS + i) as usize].push(p);
            }
        }
    }

    // The lakes near the tile (lake_regions), as terrain.rs has them for its chunks (zones::lakes_near).
    fn add_lakes(&mut self, seed: &Seed, cache: &mut Cache, tx: i32, ty: i32) {
        let regions = lake_regions(seed, &mut cache.towns, tx, ty);
        for n in 0..regions.len() {
            let (rx, ry) = regions[n];
            let si = cache.lakes.slot(seed, rx, ry);
            let shape = &cache.lakes.s[si];
            self.lakes.push(shape.field);
            for k in 0..shape.rects.len() {
                let r = shape.rects[k];
                let c = chunks_of(self.ox, self.oy, r[0] - WET_BIN, r[1] - WET_BIN, r[2] + WET_BIN, r[3] + WET_BIN);
                for j in c[1]..(c[3] + 1) {
                    for i in c[0]..(c[2] + 1) {
                        self.water[(j * TILE_CHUNKS + i) as usize].push(r);
                    }
                }
            }
        }
    }

    // zones::regional_at_chunk and dune_at_chunk for the tile's chunks (whose forest or not `forest` says) and the ring round them, which the mesh blends.
    fn add_regional(&mut self, seed: &Seed, lobes: &mut Lobes, forest: &[bool; 64]) {
        for j in 0..RING {
            for i in 0..RING {
                let ci = i - 1;
                let cj = j - 1;
                let mx = self.ox + ((ci as f64) + 0.5) * 1000.0;
                let my = self.oy + ((cj as f64) + 0.5) * 1000.0;
                let zone = if self.lake_depth(mx, my) > 0.0 {
                    ZONE_LAKE
                } else if ci >= 0 && ci < TILE_CHUNKS && cj >= 0 && cj < TILE_CHUNKS {
                    if forest[(cj * TILE_CHUNKS + ci) as usize] { ZONE_FOREST } else { ZONE_PLAIN }
                } else if forest_chunk(seed, lobes, mx, my) {
                    ZONE_FOREST
                } else {
                    ZONE_PLAIN
                };
                let w = biome_weights(seed, mx, my);
                self.regional.push((w.temperate + 0.6 * w.desert + 0.1 * w.swamp) * zone_factor(zone));
                self.dune.push(if zone == ZONE_FOREST && chunk_biome(seed, floor_div(mx as i32, 1000), floor_div(my as i32, 1000)) == DESERT { 1.0 } else { 0.0 });
            }
        }
    }

    // Ctx::bilinear for a point of the tile: `v` (regional or dune) between the chunk middles.
    fn between_chunks(&self, v: &Vec<f64>, x: f64, y: f64) -> f64 {
        let gx = (x - self.ox) / 1000.0 + 0.5; // in ring cells: cell 0 is the middle of the chunk before the tile
        let gy = (y - self.oy) / 1000.0 + 0.5;
        let i = gx.floor().max(0.0).min((RING - 2) as f64);
        let j = gy.floor().max(0.0).min((RING - 2) as f64);
        let fx = gx - i;
        let fy = gy - j;
        let k = (j as usize) * (RING as usize) + (i as usize);
        (v[k] * (1.0 - fx) + v[k + 1] * fx) * (1.0 - fy) + (v[k + RING as usize] * (1.0 - fx) + v[k + RING as usize + 1] * fx) * fy
    }

    // Ctx::depth: positive in a lake.
    fn lake_depth(&self, x: f64, y: f64) -> f64 {
        let mut best = -1.0e9;
        for k in 0..self.lakes.len() {
            let d = depth(&self.lakes[k], x, y);
            if d > best {
                best = d;
            }
        }
        best
    }

    // The height of the chunk's mesh at a node of chunk `chunk` (world position): Ctx::relief_node with its roads, pads and lakes as far
    // as they are gathered here, plus Ctx::bed. Left out are the pads' terraces, the airfields'
    // pads, and the roads and pads outside the chunk's bins, which relief_node reads out to REACH to hold the hills down. That is a unit
    // or two of height on the flat round the start, where it can put a tree on the other side of too_wet.
    fn node_height(&self, seed: &Seed, chunk: usize, x: f64, y: f64) -> f64 {
        let sh = seed.sh;
        let mut wd = 1.0e12;
        let water = &self.water[chunk];
        for k in 0..water.len() {
            let r = water[k];
            wd = rect_distance(x, y, r[0], r[1], r[2], r[3]).min(wd);
        }
        if seed.island > 0 {
            let cd = worldgen::island::coast_dist(seed, x, y);
            wd = if cd <= 0.0 { 0.0 } else { wd.min(cd) };
        }
        let reach = reach_of(&self.roads[chunk], x, y);
        let road_d = if reach >= 1.0e4 { 1.0e12 } else { (reach - 120.0).max(0.0) - FLAT_ROAD };
        let mut d = REACH.min(road_d);
        let pads = &self.pads[chunk];
        for k in 0..pads.len() {
            let r = pads[k];
            d = d.min(rect_distance(x, y, r[0], r[1], r[2], r[3]) - BANK);
        }
        let rpads = &self.rpads[chunk];
        for k in 0..rpads.len() {
            d = d.min(rpad_distance(&rpads[k], x, y, 1.0) - BANK);
        }
        d = d.min(wd - FLAT_WATER);
        d = (d - GUARD).max(0.0);
        let mut h = altitude_at(seed, x, y, wd);
        if seed.relief {
            h += relief::height(seed, x, y);
        }
        if d > 0.0 {
            let factor = self.between_chunks(&self.regional, x, y);
            let dune = self.between_chunks(&self.dune, x, y);
            let raw = if has_hills(seed, x, y) { hills_raw(sh, x, y, dune, factor) } else { 0.0 };
            let hills = soft_min(raw, HILL_CAP * d) * spawn_mask(x, y);
            let q = (road_d - GUARD - 160.0) / 100.0;
            let ditch = 8.0 * exp(-(q * q)) * (d / 100.0).min(1.0) * factor;
            h = (h + hills - ditch).max(0.0);
        }
        let mut dp = if water.is_empty() { -1.0 } else { self.lake_depth(x, y) };
        if seed.island > 0 {
            dp = dp.max(worldgen::island::sea_depth(seed, x, y));
        }
        if dp > 0.0 {
            h -= 5.0 * smooth((dp / 60.0).min(1.0)) + 30.0 * smooth((dp / 700.0).min(1.0));
        }
        h
    }

    // Works out the nodes that chunk::surf reads at (lx, ly) of chunk `chunk`, whose corner is (cox, coy).
    fn need_nodes(&mut self, seed: &Seed, chunk: usize, cox: f64, coy: f64, lx: f64, ly: f64) {
        if self.hn.is_empty() {
            for _k in 0..(TILE_CHUNKS * TILE_CHUNKS) {
                self.hn.push([NOT_YET; 121]);
            }
        }
        let i = (lx / NODE).floor().max(0.0).min(9.0) as usize;
        let j = (ly / NODE).floor().max(0.0).min(9.0) as usize;
        for b in j..(j + 2) {
            for a in i..(i + 2) {
                if self.hn[chunk][b * 11 + a] == NOT_YET {
                    let (x, y) = (cox + (a as f64) * NODE, coy + (b as f64) * NODE);
                    let mut v = self.node_height(seed, chunk, x, y);
                    if self.fresh.len() > 0 && !self.fresh[chunk].none {
                        let reach = reach_of(&self.roads[chunk], x, y);
                        v = self.fresh[chunk].dig(seed, a, b, v, reach);
                    }
                    self.hn[chunk][b * 11 + a] = v as f32;
                }
            }
        }
    }

    fn mesh_height(&mut self, seed: &Seed, chunk: usize, cox: f64, coy: f64, lx: f64, ly: f64) -> f64 {
        self.need_nodes(seed, chunk, cox, coy, lx, ly);
        surf(&self.hn[chunk], lx, ly)
    }

    // scatter::steep_at on the mesh (the four points it reads, 40 units each way).
    fn mesh_steep(&mut self, seed: &Seed, chunk: usize, cox: f64, coy: f64, lx: f64, ly: f64) -> f64 {
        self.need_nodes(seed, chunk, cox, coy, lx + 40.0, ly);
        self.need_nodes(seed, chunk, cox, coy, lx - 40.0, ly);
        self.need_nodes(seed, chunk, cox, coy, lx, ly + 40.0);
        self.need_nodes(seed, chunk, cox, coy, lx, ly - 40.0);
        steep_at(&self.hn[chunk], lx, ly)
    }

    fn add_road(&mut self, s: [f64; 4]) {
        let c = chunks_of(self.ox, self.oy, s[0].min(s[2]) - ROAD_BIN, s[1].min(s[3]) - ROAD_BIN, s[0].max(s[2]) + ROAD_BIN, s[1].max(s[3]) + ROAD_BIN);
        for j in c[1]..(c[3] + 1) {
            for i in c[0]..(c[2] + 1) {
                self.roads[(j * TILE_CHUNKS + i) as usize].push(s);
            }
        }
    }

    // The road between a town's gate and the lattice cell where the country road resumes.
    fn add_stub(&mut self, q: &OGate) {
        self.add_road([q.gx, q.gy, (q.kx as f64) * OMT_F, (q.ky as f64) * OMT_F]);
    }

    // The pads of the grid lots round the tile, as Ctx::new makes them (terrain.rs): a lot is left out inside an organic town or near an
    // airfield; its pad is 960 across, reaches 240 further toward its road, and toward a neighbouring lot stops short with a narrow bank.
    // `bx`, `by`: the lattice cell of the first of the 13 x 13 lots looked at (the tile's cells and one more round).
    fn add_grid_pads(&mut self, seed: &Seed, lat: &Lattice, air: &Vec<Airfield>, towns: &Vec<Town>, organic: bool, bx: i32, by: i32) {
        let none = Lot { civic: 0, ok: false, x: 0, y: 0, front: 0, town: false };
        let mut lots = [none; 169];
        for j in 0..13 {
            for i in 0..13 {
                let l = lot_at(seed, lat, bx + i, by + j);
                if !l.ok {
                    continue;
                }
                let lx = (l.x * OMT) as f64;
                let ly = (l.y * OMT) as f64;
                if (organic && in_town(towns, true, lx, ly, 200.0)) || !clear_of_all(air, organic, lx, ly, 1100.0) {
                    continue;
                }
                lots[(j * 13 + i) as usize] = l;
            }
        }
        for j in 1..12 {
            for i in 1..12 {
                let lot = lots[(j * 13 + i) as usize];
                if !lot.ok {
                    continue;
                }
                let lx = (lot.x * OMT) as f64;
                let ly = (lot.y * OMT) as f64;
                // sides: left, top, right, bottom: [extension, bank]
                let mut ext = [0.0f64; 4];
                let mut bank = [0.0f64; 4];
                for s in 0..4 {
                    let dx = if s == 0 { -1 } else if s == 2 { 1 } else { 0 };
                    let dy = if s == 1 { -1 } else if s == 3 { 1 } else { 0 };
                    if lots[((j + dy) * 13 + i + dx) as usize].ok {
                        ext[s] = -TOUCH_BANK;
                        bank[s] = TOUCH_BANK;
                    } else {
                        ext[s] = if dir_x(lot.front) == dx && dir_y(lot.front) == dy { 240.0 } else { 0.0 };
                        bank[s] = BANK;
                    }
                }
                let p = [lx - 480.0 - ext[0], ly - 480.0 - ext[1], lx + 480.0 + ext[2], ly + 480.0 + ext[3], 0.0, bank[0], bank[1], bank[2], bank[3]];
                let c = chunks_of(self.ox, self.oy, p[0] - p[5], p[1] - p[6], p[2] + p[7], p[3] + p[8]);
                for cj in c[1]..(c[3] + 1) {
                    for ci in c[0]..(c[2] + 1) {
                        self.pads[(cj * TILE_CHUNKS + ci) as usize].push(p);
                    }
                }
            }
        }
    }

    // Ctx::road_near for a spot of chunk `chunk`: the distance to the nearest road line at the four 100-unit nodes round the spot, blended.
    // Far from every road (ROAD_FAR) the blend cannot come near ROAD_CLEAR and 1e4 is returned without it. The chunk's bin holds every line
    // within ROAD_BIN of the chunk, more than the nodes of a spot nearer than ROAD_FAR can be nearest to.
    fn road_near(&self, chunk: usize, x: f64, y: f64) -> f64 {
        let lines = &self.roads[chunk];
        if reach_of(lines, x, y) >= ROAD_FAR {
            return 1.0e4;
        }
        let fi = (x / NODE).floor();
        let fj = (y / NODE).floor();
        let u = x / NODE - fi;
        let v = y / NODE - fj;
        let x0 = fi * NODE;
        let y0 = fj * NODE;
        let x1 = (fi + 1.0) * NODE;
        let y1 = (fj + 1.0) * NODE;
        (reach_of(lines, x0, y0) * (1.0 - u) + reach_of(lines, x1, y0) * u) * (1.0 - v) + (reach_of(lines, x0, y1) * (1.0 - u) + reach_of(lines, x1, y1) * u) * v
    }

    // Ctx::on_pad for a spot of chunk `chunk`.
    fn on_pad(&self, chunk: usize, x: f64, y: f64) -> bool {
        let pads = &self.pads[chunk];
        for k in 0..pads.len() {
            if pad_distance(&pads[k], x, y) < 1.0 {
                return true;
            }
        }
        if self.bare.iter().any(|p| rpad_distance(p, x, y, BANK) < 1.0) {
            return true;
        }
        let rpads = &self.rpads[chunk];
        for k in 0..rpads.len() {
            if rpad_distance(&rpads[k], x, y, BANK) < 1.0 {
                return true;
            }
        }
        false
    }
}

// Does a tile hold nothing that would not be left out as a real tree's twin: is every chunk of it (the extreme ones, which is enough for
// a region that is the meeting of a square and a disc) inside the square of half-width `rad` chunks round the camera's chunk and within
// sqrt(d2) chunks of it? `ccx`, `ccy` are the camera's chunk. (The vertex shader leaves a stand-in out exactly when its own chunk is.)
pub fn tile_is_covered(tx: i32, ty: i32, ccx: i32, ccy: i32, rad: i32, d2: i32) -> bool {
    let lo_x = tx * TILE_CHUNKS - ccx;
    let hi_x = lo_x + TILE_CHUNKS - 1;
    let lo_y = ty * TILE_CHUNKS - ccy;
    let hi_y = lo_y + TILE_CHUNKS - 1;
    for k in 0..4 {
        let dx = if k % 2 == 0 { lo_x } else { hi_x };
        let dy = if k < 2 { lo_y } else { hi_y };
        if dx.abs() > rad || dy.abs() > rad || dx * dx + dy * dy > d2 {
            return false;
        }
    }
    true
}

// The same for the branching trees, whose stand-ins fade in with the distance (worldvk's trees.rs): does nothing of the tile lie `from` game
// units or more from the camera at (px, py)?
pub fn tile_is_within(tx: i32, ty: i32, px: f64, py: f64, from: f64) -> bool {
    let x = (((tx as f64) + 0.5) * TILE_GU - px).abs() + 0.5 * TILE_GU;
    let y = (((ty as f64) + 0.5) * TILE_GU - py).abs() + 0.5 * TILE_GU;
    x * x + y * y < from * from
}
