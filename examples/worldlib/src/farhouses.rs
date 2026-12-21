// farhouses - houses beyond the chunks: where the stand-in houses of the distant town stand (worldvk's FANG_VK_TREES=1, drawn as instances of
// one small shape, a box with a gable roof, by the same pipeline as the distant trees). No drawing and no Vulkan in here, and no clock: a
// tile's houses are a pure function of the seed, the tile, the towns option and the far map.
//
// The tiles are the forest's (8 x 8 chunks, farforest::TILE_GU). A tile holds the houses whose lot is in it, and they are the real ones:
// the grid's lots come from the same lattice window, the same lot rule and the same filters (not inside an organic town, not near an
// airfield) as a chunk's context (terrain.rs), the organic towns' from their cached plans, and each house is made by the same functions
// (town.rs: grid_spec_of, organic_spec_of) from the same draws as the one a chunk draws, so a stand-in is exactly where the real house will
// be, as wide, as deep, as many storeys, with the same roof colour. What differs: the walls are one colour (the four near-whites' mean),
// the roof is a gable along the house's own ridge direction (a flat roof is a gable 6 units high), there is no plinth, door or windows,
// and the width and the depth are rounded to steps of 75 units (300 to 825).
//
// The record (farforest::TreeInst, the same twelve bytes as a tree's; see tree.vert's house mode): x and z in the tile's frame with its
// corner moved 1,000 units out (a house's middle can be that far from its lot's middle, so that it does not leave the tile's span), y the
// floor's height (game units), `turn * 256 + shape` with the turn the direction of the ridge in 256 steps and the shape byte
// storeys-1 (2 bits), width code (3 bits), depth code (3 bits) along and across the ridge, and the roof colour and the roof's rise in
// steps of 3 units. The wall height is the storeys' (90 units each) and the floor's 10 units below the pad, as add_house has it.
//
// The height of the floor is the far map's at the lot's middle for a grid house (the chunks use the altitude function, which needs the
// lakes; a texel of the map is 60 m wide) and the lot's own altitude for an organic one.

use worldgen::airfield::Airfield;
use worldgen::hash::Seed;
use worldgen::organic::OLot;
use worldgen::organic_rng::js_atan2;
use worldgen::roads::{build_lattice, floor_div, lot_at, organic_radius, OMT, OMT_F, WN};
use worldgen::terrain::Cache;

use crate::farforest::{in_town, towns_near, TreeInst, SPAN_GU, TILE_GU};
use crate::farmap::Layer;
use crate::gfx::Pal;
use crate::town::{far_rise, grid_spec_of, house_centre, organic_spec_of, HouseSpec};

pub const MARGIN_GU: f64 = 1000.0; // how far outside its tile's corner the record's frame starts
pub const DIM_MIN: f64 = 300.0; // the smallest width or depth the 3 bits hold
pub const DIM_STEP: f64 = 75.0;

fn dim_code(v: f64) -> u32 {
    (((v - DIM_MIN) / DIM_STEP + 0.5).floor().max(0.0).min(7.0)) as u32
}

// One house as a record: `floor` is the height of the floor's pad, `ox`, `oy` the tile's corner.
fn record(s: &HouseSpec, floor: f64, ox: f64, oy: f64, roof: [u8; 3]) -> TreeInst {
    let (cx, cy) = house_centre(s);
    // the ridge runs along the lot's lateral axis (-fy, fx) for a lateral ridge or a flat roof, else along the front (fx, fy)
    let along_lateral = s.ridge_lat || !s.pitched;
    let (dx, dy, along, across) = if along_lateral { (-s.fy, s.fx, s.w, s.d) } else { (s.fx, s.fy, s.d, s.w) };
    // the shape's x axis is (cos t, -sin t) in game coordinates (tree.vert): t = atan2(-dy, dx)
    let t = js_atan2(-dy, dx);
    let mut turn = (t / 6.283185307179586 * 256.0 + 0.5).floor() as i32;
    turn = ((turn % 256) + 256) % 256;
    let shape = ((s.storeys - 1).max(0).min(2) as u32) * 64 + dim_code(along) * 8 + dim_code(across);
    let lx = (cx - (ox - MARGIN_GU)) / SPAN_GU * 65535.0 + 0.5;
    let lz = (cy - (oy - MARGIN_GU)) / SPAN_GU * 65535.0 + 0.5;
    TreeInst {
        x: lx.max(0.0).min(65535.0) as u16,
        z: lz.max(0.0).min(65535.0) as u16,
        y: (floor - 10.0 + 0.5).max(0.0).min(65535.0) as u16,
        w: ((turn as u32) * 256 + shape) as u16,
        r: roof[0],
        g: roof[1],
        b: roof[2],
        size: (far_rise(s) / 3.0 + 0.5).max(1.0).min(255.0) as u8,
    }
}

// The stand-in houses of tile (tx, ty), appended to `out` (cleared first). `cache` is the world's (the town grids, the organic plans
// and the airfields are cached there; building some of them takes a few milliseconds, once).
pub fn build_tile(seed: &Seed, cache: &mut Cache, layer: &Layer, pal: &Pal, tx: i32, ty: i32, out: &mut Vec<TreeInst>) {
    out.clear();
    let ox = (tx as f64) * TILE_GU;
    let oy = (ty as f64) * TILE_GU;
    let x1 = ox + TILE_GU;
    let y1 = oy + TILE_GU;
    let organic = cache.towns.organic;
    let mut towns = Vec::new();
    towns_near(seed, ox, oy, x1, y1, &mut towns);

    // the lattice's lots (country roads have them too) whose lot middle is in the tile
    let mut airfields: Vec<Airfield> = Vec::new();
    cache.air.near(seed, &mut cache.towns, &mut cache.lakes, ox, oy, x1, y1, &mut airfields);
    let ix0 = floor_div(ox as i32, OMT);
    let iy0 = floor_div(oy as i32, OMT);
    let lat = build_lattice(seed, &mut cache.towns, ix0 - 1, iy0 - 1);
    let n = (TILE_GU / OMT_F).ceil() as i32 + 1;
    for j in 0..n.min(WN - 2) {
        for i in 0..n.min(WN - 2) {
            let lot = lot_at(seed, &lat, ix0 + i, iy0 + j);
            if !lot.ok {
                continue;
            }
            let lcx = (lot.x * OMT) as f64;
            let lcy = (lot.y * OMT) as f64;
            if lcx < ox || lcx >= x1 || lcy < oy || lcy >= y1 {
                continue;
            }
            if organic && in_town(&towns, true, lcx, lcy, 200.0) {
                continue; // the organic town's own lots stand there (terrain.rs: in_organic, the circle and 700)
            }
            let mut clear = true;
            for k in 0..airfields.len() {
                if !airfields[k].clear_of(organic, lcx, lcy, 1100.0) {
                    clear = false;
                    break;
                }
            }
            if !clear {
                continue;
            }
            let g = match layer.ground_at(lcx, lcy) {
                Some(g) => g,
                None => continue,
            };
            let spec = grid_spec_of(seed, &lot, g.h);
            out.push(record(&spec, g.h, ox, oy, roof_of(pal, &spec)));
        }
    }

    // the organic towns' lots whose house's middle is in the tile (as add_buildings owns them)
    if organic {
        for k in 0..towns.len() {
            let t = towns[k];
            let r = organic_radius(&t);
            let tcx = (t.cx as f64) * OMT_F;
            let tcy = (t.cy as f64) * OMT_F;
            let ddx = (ox - tcx).max(tcx - x1).max(0.0);
            let ddy = (oy - tcy).max(tcy - y1).max(0.0);
            if ddx * ddx + ddy * ddy >= (r + 800.0) * (r + 800.0) {
                continue;
            }
            let si = cache.org.slot(seed, &mut cache.lakes, &t);
            let plan = &cache.org.slots[si];
            for m in 0..plan.lots.len() {
                let lot: OLot = plan.lots[m];
                if lot.px < ox || lot.px >= x1 || lot.py < oy || lot.py >= y1 {
                    continue;
                }
                let spec = organic_spec_of(seed, &lot);
                out.push(record(&spec, lot.alt, ox, oy, roof_of(pal, &spec)));
            }
        }
    }
}

fn roof_of(pal: &Pal, s: &HouseSpec) -> [u8; 3] {
    let c = pal.roofs[s.ri];
    [c.r, c.g, c.b]
}
