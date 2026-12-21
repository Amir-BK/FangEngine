// farforest - trees beyond the chunks: where the stand-ins of the distant forest stand (worldvk's FANG_VK_TREES=1, drawn as instances of one
// small shape on top of the far terrain). No drawing and no Vulkan in here, and no clock: a tile's trees are a pure function of the seed, the
// tile, the thinning band it is built for and the far map it stands on.
//
// The world is cut into tiles of 8 x 8 chunks (240 m, 8,000 game units). A tile holds the same candidate spots the chunks' scatter has
// (scatter.rs: one spot to each 200-unit cell, the same hashes, so a stand-in is exactly where the real tree would be and the forest has
// no seam where the real trees end), decided by the same roll against the chunks' own probability (0.5 in a chunk of a forest zone and
// 0.2 elsewhere, by the same forest field at the chunk's middle; a desert has none and a swamp 0.4 and 0.28), times the keep factor of the
// tile's distance band: the farther the tile, the thinner the forest and the bigger each stand-in, so that the crowns still cover about
// what they would and the number of trees stays in budget. The tree line follows scatter.rs too (none above about 190 m, none on
// ground steeper than 40%, thinned in between, mountain layer only). Height, slope, forest share and nearness to a lake come from the
// far map that is displayed (Layer::ground_at), so the trees stand on the surface the far pass marches; a texel is the same in every map
// that holds it, so a tile does not change when the map is baked again (only when the seed does).
//
// Not known here, and so not avoided: roads and pads (their footprints need the chunk context; the strips farroads.rs draws on the far
// ground are not kept clear of trees either). Airfields are known (a function of the seed, cached in the world's cache; placing one
// costs milliseconds once): when the caller asks (`clear_air`: the distant roads are on) no stand-in stands within scatter.rs's AIR_CLEAR of
// a runway, an apron or the airfield's track, as the chunks keep, so none stands on the strips farroads.rs draws there; with it off the tile
// is a function of the seed, the tile, the band and the map alone. Inside the chunk view no stand-in is drawn (every chunk has its own
// trees, the far variant's as this file's shape: scatter.rs). Towns are known (a town is a function of its region): no stand-in stands
// inside a town's footprint (the grid's square of streets and lots, an organic town's circle), where the houses' own stand-ins
// (farhouses.rs) are.

use worldgen::airfield::Airfield;
use worldgen::biome::{field_weights, DESERT, SWAMP, TEMPERATE};
use worldgen::hash::{roll, Seed};
use worldgen::noise::smooth;
use worldgen::roads::{floor_div, organic_radius, region_of, town_at, Town, FOOTPRINT_EXTRA, OMT, OMT_F};
use worldgen::terrain::Cache;
use worldgen::trees::{tree_style, AUTUMN, PINE};
use worldgen::zones::{forest_chunk, spot_biome, Lobes};

use crate::chunk::WATER_Y;
use crate::farmap::Layer;
use crate::gfx::Pal;
use crate::scatter::AIR_CLEAR;

pub const TILE_CHUNKS: i32 = 8;
pub const TILE_GU: f64 = 8000.0; // a tile's side, game units
const CELLS: i32 = 40; // cells of 200 units across a tile
pub const SPAN_GU: f64 = 12800.0; // what the 16 bits of a stand-in's x and z cover (128 renderer units)
pub const BANDS: usize = 6;

// The thinning bands: the distance from the camera to the middle of the tile, in kilometres, up to which a band goes (the last one has no end).
const BAND_KM: [f64; 5] = [1.5, 2.5, 4.0, 6.0, 9.0];
// of the spots the chunks would put a tree on, the share that get a stand-in, and how much bigger the stand-in is
const BAND_KEEP: [f64; 6] = [1.0, 0.7, 0.5, 0.35, 0.25, 0.18];
const BAND_SCALE: [f64; 6] = [1.0, 1.18, 1.4, 1.65, 1.95, 2.3];
const GU_PER_KM: f64 = 33333.333333333336;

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
// by that margin? If not, one of them is made when `may_make` is set (which this then clears) and the answer is false: the tile waits.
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
                    cache.org.slot(seed, &mut cache.lakes, &t);
                    *may_make = false;
                }
                return false;
            }
        }
    }
    true
}

// The stand-ins of tile (tx, ty) for a band, appended to `out` (which is cleared first).
pub fn build_tile(seed: &Seed, cache: &mut Cache, layer: &Layer, pal: &Pal, tx: i32, ty: i32, band: i32, organic: bool, clear_air: bool, out: &mut Vec<TreeInst>) {
    out.clear();
    let mut towns: Vec<Town> = Vec::new();
    towns_near(seed, (tx as f64) * TILE_GU, (ty as f64) * TILE_GU, ((tx + 1) as f64) * TILE_GU, ((ty + 1) as f64) * TILE_GU, &mut towns);
    // the airfields whose surfaces can be near the tile (a function of the seed, cached in the world's cache; none with `clear_air` false)
    let mut air: Vec<Airfield> = Vec::new();
    if clear_air {
        cache.air.near(seed, &mut cache.towns, &mut cache.lakes, (tx as f64) * TILE_GU, (ty as f64) * TILE_GU, ((tx + 1) as f64) * TILE_GU, ((ty + 1) as f64) * TILE_GU, &mut air);
    }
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
        let w = field_weights(seed.sh, px, py);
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
    if tile_biome == DESERT {
        return;
    }

    // the chunks' own rule, chunk by chunk (scatter.rs): forest or not by the forest field at the chunk's middle, never over a lake
    let mut lobes = Lobes::new();
    let mut forest = [false; 64];
    for cj in 0..TILE_CHUNKS {
        for ci in 0..TILE_CHUNKS {
            let mx = ox + ((ci as f64) + 0.5) * 1000.0;
            let my = oy + ((cj as f64) + 0.5) * 1000.0;
            let lake = match layer.ground_at(mx, my) {
                Some(g) => g.low < WATER_Y,
                None => false,
            };
            forest[(cj * TILE_CHUNKS + ci) as usize] = !lake && forest_chunk(seed, &mut lobes, mx, my);
        }
    }

    for jj in 0..CELLS {
        for ii in 0..CELLS {
            let gx = tx * CELLS + ii;
            let gy = ty * CELLS + jj;
            let rt = roll(gx, gy, 21);
            if rt >= 0.5 * keep_b {
                continue; // no spot has a probability above 0.5
            }
            let x = ((gx as f64) + 0.15 + 0.7 * roll(gx, gy, 22)) * 200.0;
            let y = ((gy as f64) + 0.15 + 0.7 * roll(gx, gy, 23)) * 200.0;
            if in_town(&towns, organic, x, y, 0.0) {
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
            if bi == DESERT {
                continue;
            }
            let in_forest = forest[((jj / 5) * TILE_CHUNKS + ii / 5) as usize];
            let mut tree_p = if in_forest { 0.5 } else { 0.2 };
            if bi == SWAMP {
                tree_p = if in_forest { 0.4 } else { 0.28 };
            }
            if rt >= tree_p * keep_b {
                continue;
            }
            // none near a runway, an apron or the airfield's track, as the chunks keep (scatter.rs: air_clear)
            let mut on_air = false;
            for a in 0..air.len() {
                if !air[a].clear_of(organic, x, y, AIR_CLEAR) {
                    on_air = true;
                    break;
                }
            }
            if on_air {
                continue;
            }
            // water: the lowest corner of the map cell (a lake texel is 1.5 units under zero) and the shore margin scatter.rs keeps
            if g.low < WATER_Y + 5.0 {
                continue;
            }
            // the mountain layer's tree line, as scatter.rs
            if seed.relief {
                let keep = (1.0 - smooth(((g.h - 3000.0) / 3300.0).max(0.0).min(1.0))) * (1.0 - smooth(((g.slope - 0.15) / 0.25).max(0.0).min(1.0)));
                if roll(gx, gy, 28) >= keep {
                    continue;
                }
            }
            let hs = if in_forest { 1.45 } else { 1.0 };
            let ts = tree_style(x, y, hs);
            let swamp = bi == SWAMP;
            let mut height = ts.height * scale;
            if swamp {
                height = height * 1.15;
            }
            let ratio = if ts.kind == PINE && !swamp { ts.canopy_r / ts.height } else { 0.4 };
            let base = if swamp {
                mean_colour(pal.cypress[0].r, pal.cypress[0].g, pal.cypress[0].b, pal.cypress[1].r, pal.cypress[1].g, pal.cypress[1].b)
            } else if ts.kind == PINE {
                [pal.canopy[1].r as f64, pal.canopy[1].g as f64, pal.canopy[1].b as f64]
            } else if ts.kind == AUTUMN {
                mean_colour(pal.autumn[0].r, pal.autumn[0].g, pal.autumn[0].b, pal.autumn[1].r, pal.autumn[1].g, pal.autumn[1].b)
            } else {
                mean_colour(pal.leaf[0].r, pal.leaf[0].g, pal.leaf[0].b, pal.leaf[1].r, pal.leaf[1].g, pal.leaf[1].b)
            };
            let lx = (x - ox) / SPAN_GU * 65535.0 + 0.5;
            let lz = (y - oy) / SPAN_GU * 65535.0 + 0.5;
            let turn = (roll(gx, gy, 29) * 256.0) as u32;
            let shape = ((ratio / 0.6).min(1.0) * 255.0 + 0.5) as u32;
            out.push(TreeInst {
                x: lx.max(0.0).min(65535.0) as u16,
                z: lz.max(0.0).min(65535.0) as u16,
                y: (g.h + 0.5).max(0.0).min(65535.0) as u16,
                w: (turn.min(255) * 256 + shape.min(255)) as u16,
                r: (base[0] * ts.tint).max(0.0).min(255.0) as u8,
                g: (base[1] * ts.tint).max(0.0).min(255.0) as u8,
                b: (base[2] * ts.tint).max(0.0).min(255.0) as u8,
                size: (height / 3.0 + 0.5).max(1.0).min(255.0) as u8,
            });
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

fn mean_colour(r0: u8, g0: u8, b0: u8, r1: u8, g1: u8, b1: u8) -> [f64; 3] {
    [((r0 as f64) + (r1 as f64)) * 0.5, ((g0 as f64) + (g1 as f64)) * 0.5, ((b0 as f64) + (b1 as f64)) * 0.5]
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
