// farhouses - houses beyond the chunks: where the stand-in houses of the distant town and the airfields' hangars stand (worldvk's
// FANG_VK_FAR, drawn as instances of one small shape, a box with a gable roof, by the same pipeline as the distant trees). No drawing
// and no Vulkan in here, and no clock: a tile's houses are a pure function of the seed, the tile, the towns option and the far map.
//
// The tiles are the forest's (8 x 8 chunks, farforest::TILE_GU). A tile holds the houses whose lot is in it, and they are the real ones:
// the grid's lots come from the same lattice window, the same lot rule and the same filters (not inside an organic town, not near an
// airfield) as a chunk's context (terrain.rs), the organic towns' from their cached plans, and each house is made by the same functions
// (town.rs: grid_spec_of, organic_spec_of) from the same draws as the one a chunk draws, so a stand-in is exactly where the real house will
// be, as wide, as deep, as many storeys, with the same wall and roof colours and at the same height. A house an edit file removed has
// none (town.rs: house_gone). A tile also holds the hangar (the
// big building airfield.rs draws, with its big door) of each airfield whose hangar's middle is in it, and likewise the control tower, as one
// record for each of its boxes (airfield::tower_boxes: houses without a pitched roof, on top of each other). What differs: a house has no plinth, door
// or window, a flat roof is a gable 6 units high, and the width and the depth are rounded to steps of 32 units.
//
// The floor is the real one: the lot's altitude, not the far map's ground, which keeps all the hills that the chunks flatten round lots,
// roads and airfields and so lies 100 to 200 units higher in a town. The organic lots have their altitude; a grid lot's is computed here
// with the lakes' discs, as the far map takes them (the chunks use the lakes' shapes, milliseconds each to build: beside a lake the two
// can differ). The record carries how far the far map's ground is above the floor, and tree.vert uses it to keep that ground from
// covering the house.
//
// The record (farforest::TreeInst, the same twelve bytes as a tree's; see tree.vert's house mode):
//  * x, z: the middle of the box in the tile's frame with its corner moved MARGIN_GU out (a house's middle can be that far from its lot's
//    middle, so that it does not leave the tile's span), in the upper 12 bits in steps of POS_STEP (so the shader's common reading of x
//    and z, which finds the ring, is within 3 units). The four bits below, x's: the low four bits of the gap (the far map's ground above
//    the floor, steps of GAP_STEP, rounded up); z's: the gap's upper two bits, then the low bit of the along code and of the across code.
//  * y: the floor (game units), 10 below the pad, as add_house and add_hangar have it.
//  * w: `turn * 256 + shape`, the turn the direction of the ridge in 256 steps; shape: the storeys - 1 (2 bits; 3 is a hangar), then
//    the upper three bits of the along code and of the across code (the sizes along and across the ridge). A hangar's turn is the one of the
//    two along its ridge that puts its door on the shape's +z wall (tree.vert), at (-dy, dx) of the ridge's direction (dx, dy).
//  * r, g, b: the walls' colour.
//  * size: the roof's colour (2 bits, an index into the palette's four), then the roof's rise in steps of RISE_STEP (6 bits); 0: a section of a
//    tower, with storeys of its own height (SECTION) and a flat roof.
// A record holds walls of 128, 228 or 328 (a house: that many storeys of 100 and 28) or of a section's height. A building of another
// height is two records that overlap: a flat one from its floor, and on it one that ends at the real top and has the roof.
// Beside the records build_tile gives, for each, the chunk that draws the real building (row * 8 + column within the tile): the one of
// the lot's middle for a grid lot, of the house's middle for an organic town's lot, a hangar and a tower, as add_buildings and add_airfields own
// them. worldvk leaves a stand-in out exactly while that chunk is drawn.
//
// A house's size is DIM_MIN + DIM_STEP * code; a hangar's BIG_MIN + BIG_STEP * code, and its walls are HANGAR_WALL + 10 high.

use crate::mats::MAT_BRICK;
use fang::color::Color;
use worldgen::airbase;
use worldgen::airfield::Airfield;
use worldgen::edits;
use worldgen::hash::Seed;
use worldgen::organic::OLot;
use worldgen::organic_rng::js_atan2;
use worldgen::roads::{build_lattice, floor_div, lot_at, TownCache, OMT, OMT_F, WN};
use worldgen::terrain::{altitude_at, house_level, Cache, HOME_STOREY};
use worldgen::zones::{lake_with, Lake, REGION};

use crate::airfield::{tower_boxes, TOWER_RISE, TOWER_ROOF};
use crate::farforest::{in_town, town_reaches, towns_near, TreeInst, SPAN_GU, TILE_GU};
use crate::farmap::{Layer, LAKE_SHARE};
use crate::gfx::Pal;
use crate::premises;
use crate::town::{far_rise, grid_spec_of, house_centre, house_gone, organic_spec_of, placed_spec, wall_material, HouseSpec};

pub const MARGIN_GU: f64 = 1000.0; // how far outside its tile's corner the record's frame starts
pub const POS_STEP: f64 = SPAN_GU / 4096.0; // a step of x and z
pub const DIM_MIN: f64 = 320.0; // the smallest width or depth of a house (an organic lot's can be that shallow)
pub const DIM_STEP: f64 = 32.0; // 4 bits: up to 800, the widest a lot can be
pub const BIG_MIN: f64 = 500.0; // the same for a hangar
pub const BIG_STEP: f64 = 100.0;
pub const RISE_STEP: f64 = 6.0;
pub const GAP_STEP: f64 = 8.0;
pub const PLAN_MARGIN: f64 = 800.0; // an organic town's plan is read by the tiles its circle, widened by this, reaches
const SECTION: f64 = 90.0; // a record of no rise is a section of a tower: storeys of this, 10 below them and a flat roof (tree.vert)
const HANGAR_WALL: f64 = 200.0; // airfield.rs's numbers (private there; world/farhousecheck compares them with the chunk's hangar)
const HANGAR_RISE: f64 = 120.0;
const HANGAR_PAINT: usize = 1; // its walls' and its roof's place in the palette

// A church whose lot is in a tile: its steeple is too slim for a box, and is drawn from afar as the landmarks are (worldvk's
// landmarks.rs), out while the chunk that draws the church is, (cx, cy).
#[derive(Clone, Copy)]
pub struct Steeple {
    pub spec: HouseSpec,
    pub cx: i32,
    pub cy: i32,
}

fn steeple_of(spec: &HouseSpec, x: f64, y: f64) -> Steeple {
    Steeple { spec: *spec, cx: (x / 1000.0).floor() as i32, cy: (y / 1000.0).floor() as i32 }
}

// A box with a gable roof, as a record holds one.
#[derive(Clone, Copy)]
struct Block {
    x: f64, // the middle of the footprint
    y: f64,
    dx: f64, // the ridge's direction
    dy: f64,
    along: u32, // the size codes, 0 to 15, along the ridge and across it
    across: u32,
    storeys: u32, // 0 to 2: that many storeys and one; 3: a hangar
    section: bool, // of a tower: lower storeys, no GROUND_UP, and always a flat roof
    rise: f64,
    floor: f64,
    ground: f64, // the far map's height there
    wall: [u8; 3],
    roof: usize,
}

fn code(v: f64, min: f64, step: f64) -> u32 {
    (((v - min) / step + 0.5).floor().max(0.0).min(15.0)) as u32
}

// The chunk of the tile at corner (ox, oy) that (x, y), a point inside the tile, is in: row * 8 + column.
fn chunk_in_tile(x: f64, y: f64, ox: f64, oy: f64) -> u8 {
    let i = (((x - ox) / 1000.0).floor() as i32).max(0).min(7);
    let j = (((y - oy) / 1000.0).floor() as i32).max(0).min(7);
    (j * 8 + i) as u8
}

// `ox`, `oy` the tile's corner.
fn record(b: &Block, ox: f64, oy: f64) -> TreeInst {
    // the shape's x axis is (cos t, -sin t) in game coordinates (tree.vert): t = atan2(-dy, dx)
    let t = js_atan2(-b.dy, b.dx);
    let mut turn = (t / 6.283185307179586 * 256.0 + 0.5).floor() as i32;
    turn = ((turn % 256) + 256) % 256;
    let shape = b.storeys * 64 + (b.along >> 1) * 8 + (b.across >> 1);
    let lx = (b.x - (ox - MARGIN_GU)) / POS_STEP + 0.5;
    let lz = (b.y - (oy - MARGIN_GU)) / POS_STEP + 0.5;
    let floor = (b.floor + 0.5).floor().max(0.0).min(65535.0);
    let gap = ((b.ground - floor) / GAP_STEP).ceil().max(0.0).min(63.0) as u32;
    let rise = if b.section { 0 } else { (b.rise / RISE_STEP + 0.5).floor().max(1.0).min(63.0) as u32 };
    TreeInst {
        x: (lx.max(0.0).min(4095.0) as u32 * 16 + (gap & 15)) as u16,
        z: (lz.max(0.0).min(4095.0) as u32 * 16 + (gap >> 4) + (b.along & 1) * 4 + (b.across & 1) * 8) as u16,
        y: floor as u16,
        w: ((turn as u32) * 256 + shape) as u16,
        r: b.wall[0],
        g: b.wall[1],
        b: b.wall[2],
        size: ((b.roof as u32) * 64 + rise) as u8,
    }
}

// The record or the two records of one house, and the chunk that draws it.
fn push(mut b: Block, height: f64, ox: f64, oy: f64, chunk: u8, out: &mut Vec<TreeInst>, owners: &mut Vec<u8>) {
    let wall = height + 10.0; // the records' walls start 10 below the pad
    let whole = (b.storeys + 1) as f64 * HOME_STOREY + 28.0;
    if !b.section && (wall - whole).abs() > 0.5 {
        let rise = b.rise;
        b.rise = 6.0;
        out.push(record(&b, ox, oy));
        owners.push(chunk);
        if wall > 2.0 * whole {
            // (seven storeys take a third box, in the middle)
            let mut c = b;
            c.floor += (wall - whole) * 0.5;
            c.ground += (wall - whole) * 0.5;
            out.push(record(&c, ox, oy));
            owners.push(chunk);
        }
        b.rise = rise;
        b.floor += wall - whole;
        b.ground += wall - whole; // as a tower's boxes: the gap is the lowest one's (tree.vert's depth pull)
    }
    out.push(record(&b, ox, oy));
    owners.push(chunk);
}

// One house: `ground` the far map's height at its middle.
fn house(s: &HouseSpec, ground: f64, pal: &Pal) -> Block {
    // a petrol station's kiosk and canopy are one stand-in: as wide as the canopy, from the kiosk's back to the canopy's front
    let mut stand = *s;
    if s.civic == worldgen::civic::FUEL {
        stand.w = 2.0 * premises::canopy_half(s);
        stand.d = s.d + premises::CANOPY_FRONT;
        stand.front_b = s.front_b + premises::CANOPY_FRONT;
    }
    let s = &stand;
    let (cx, cy) = house_centre(s);
    // the ridge runs along the lot's lateral axis (-fy, fx) for a lateral ridge or a flat roof, else along the front (fx, fy)
    let along_lateral = s.ridge_lat || !s.pitched;
    let (dx, dy, along, across) = if along_lateral { (-s.fy, s.fx, s.w, s.d) } else { (s.fx, s.fy, s.d, s.w) };
    let mut c = crate::civic::wall_colour(pal, s);
    if pal.rich && wall_material(s) == MAT_BRICK {
        // (one that is looked after keeps the bricks' own colour)
        let own = crate::upkeep::own(pal, s.lcx, s.lcy);
        let up = 1.0 - crate::upkeep::wear(own.as_ref().unwrap_or(pal)) as f32;
        c = Color::rgb(c.scaled(0.741 + 0.25 * up).r, c.scaled(0.713 + 0.14 * up).g, c.scaled(0.692 + 0.10 * up).b); // look.frag's bricks seen from afar (far_brick), as rooms.glsl has aged them
    }
    Block { x: cx, y: cy, dx: dx, dy: dy, along: code(along, DIM_MIN, DIM_STEP), across: code(across, DIM_MIN, DIM_STEP), storeys: (s.storeys - 1).max(0).min(2) as u32, section: s.civic == worldgen::outposts::WATCH, rise: far_rise(s), floor: s.base - 10.0, ground: ground, wall: [c.r, c.g, c.b], roof: s.ri }
}

// The hangar of an airfield, its ridge along the runway.
fn hangar(af: &Airfield, layer: &Layer, pal: &Pal) -> Block {
    let h = af.hangar();
    let (x, y) = af.world(h[0], h[1]);
    let floor = af.alt - 10.0;
    let ground = match layer.ground_at(x, y) {
        Some(g) => g.h,
        None => floor,
    };
    let c = pal.walls[HANGAR_PAINT];
    // the door is in the wall that faces the runway, at -side of the hangar (airfield.rs): the ridge is taken in the direction for which
    // that is the shape's +z
    Block { x: x, y: y, dx: -af.side * af.dx, dy: -af.side * af.dy, along: code(2.0 * h[2], BIG_MIN, BIG_STEP), across: code(2.0 * h[3], BIG_MIN, BIG_STEP), storeys: 3, section: false, rise: HANGAR_RISE, floor: floor, ground: ground, wall: [c.r, c.g, c.b], roof: HANGAR_PAINT }
}

// The boxes of an airfield's control tower. All of them say the far ground is as far above their floor as it is above the lowest one's:
// tree.vert's depth pull is then never less for a box than for the one under it, whose roof would show through it otherwise.
fn tower(af: &Airfield, air: &Vec<Airfield>, layer: &Layer, pal: &Pal, out: &mut Vec<Block>) {
    let t = match af.tower(air) {
        Some(t) => t,
        None => return,
    };
    let (x, y) = af.world(t[0], t[1]);
    let floor = af.alt - 10.0;
    let gap = match layer.ground_at(x, y) {
        Some(g) => g.h - floor,
        None => 0.0,
    };
    let boxes = tower_boxes(pal);
    for k in 0..boxes.len() {
        let (q, c) = boxes[k];
        let size = code(2.0 * q[2], DIM_MIN, DIM_STEP);
        let storeys = ((q[1] - 10.0) / SECTION + 0.5) as u32 - 1;
        out.push(Block { x: x, y: y, dx: af.dx, dy: af.dy, along: size, across: size, storeys: storeys, section: true, rise: TOWER_RISE, floor: floor + q[0], ground: floor + q[0] + gap, wall: [c.r, c.g, c.b], roof: TOWER_ROOF });
    }
}

// The huts of an airfield's compound (airbase.rs): the gatehouse and the arched store.
fn huts(af: &Airfield, air: &Vec<Airfield>, layer: &Layer, pal: &Pal, out: &mut Vec<Block>) {
    let mut specs = Vec::new();
    crate::airbase::huts(air, af, &mut specs);
    for k in 0..specs.len() {
        let s = specs[k];
        let ground = match layer.ground_at(s.lcx, s.lcy) {
            Some(g) => g.h,
            None => s.base - 10.0,
        };
        let mut b = house(&s, ground, pal);
        if s.civic == crate::sites::STORE {
            b.rise = crate::sites::ARCH_RISE;
        }
        out.push(b);
    }
}

// The lakes whose discs can lower the altitude in tile (tx, ty) (a tile is a region wide, so the regions round it are all that count).
fn lakes_round(seed: &Seed, towns: &mut TownCache, tx: i32, ty: i32) -> Vec<Lake> {
    let rx = ((tx as f64) * TILE_GU / REGION).floor() as i32;
    let ry = ((ty as f64) * TILE_GU / REGION).floor() as i32;
    let mut out = Vec::new();
    for j in (ry - 1)..(ry + 2) {
        for i in (rx - 1)..(rx + 2) {
            if let Some(l) = lake_with(seed, towns, i, j) {
                out.push(l);
            }
        }
    }
    out
}

// The altitude of a grid lot (its pad's height: Ctx::altitude, with the lakes' discs for their shapes).
fn lot_alt(seed: &Seed, lakes: &Vec<Lake>, x: f64, y: f64) -> f64 {
    let mut d = 1.0e12f64;
    for k in 0..lakes.len() {
        let l = lakes[k];
        d = d.min(((x - l.x) * (x - l.x) + (y - l.y) * (y - l.y)).sqrt() - l.r * LAKE_SHARE);
    }
    if seed.island > 0 {
        let cd = worldgen::island::coast_dist(seed, x, y).max(0.0);
        if cd < d {
            d = cd;
        }
    }
    altitude_at(seed, x, y, d)
}

// The stand-in of the house on an oriented lot, unless an edit has taken it away.
fn add_lot(seed: &Seed, edits: &edits::Edits, layer: &Layer, pal: &Pal, lot: &OLot, ox: f64, oy: f64, out: &mut Vec<TreeInst>, owners: &mut Vec<u8>, steeples: &mut Vec<Steeple>) {
    let spec = organic_spec_of(seed, lot);
    // (the hut over the bunker is among trees, and not to be made out from farther away than the chunks)
    if house_gone(edits, &spec) || lot.civic == worldgen::civic::BUNKER_SHED {
        return;
    }
    let (cx, cy) = house_centre(&spec);
    let ground = match layer.ground_at(cx, cy) {
        Some(g) => g.h,
        None => lot.alt,
    };
    push(house(&spec, ground, pal), premises::far_height(&spec), ox, oy, chunk_in_tile(lot.px, lot.py, ox, oy), out, owners);
    if crate::church::is(spec.civic) {
        steeples.push(steeple_of(&spec, lot.px, lot.py));
    }
}

// The stand-in houses, hangars and towers of tile (tx, ty), appended to `out`, and the chunk of each to `owners` (both cleared first). `cache` is the world's (the town grids, the organic
// plans and the airfields are cached there; building some of them takes a few milliseconds, once).
pub fn build_tile(seed: &Seed, cache: &mut Cache, layer: &Layer, pal: &Pal, tx: i32, ty: i32, out: &mut Vec<TreeInst>, owners: &mut Vec<u8>) {
    build_tile_and_steeples(seed, cache, layer, pal, tx, ty, out, owners, &mut Vec::new());
}

// The same, and the churches of the tile appended to `steeples`.
pub fn build_tile_and_steeples(seed: &Seed, cache: &mut Cache, layer: &Layer, pal: &Pal, tx: i32, ty: i32, out: &mut Vec<TreeInst>, owners: &mut Vec<u8>, steeples: &mut Vec<Steeple>) {
    out.clear();
    owners.clear();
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
    for k in 0..airfields.len() {
        let mut blocks: Vec<Block> = Vec::new();
        blocks.push(hangar(&airfields[k], layer, pal));
        tower(&airfields[k], &airfields, layer, pal, &mut blocks);
        if airfields[k].fenced {
            huts(&airfields[k], &airfields, layer, pal, &mut blocks);
        }
        for i in 0..blocks.len() {
            let block = &blocks[i];
            if block.x >= ox && block.x < x1 && block.y >= oy && block.y < y1 {
                out.push(record(block, ox, oy));
                owners.push(chunk_in_tile(block.x, block.y, ox, oy));
            }
        }
        if airfields[k].fenced {
            if let Some(l) = airbase::barracks_lot(&airfields[k], &airfields) {
                if l.px >= ox && l.px < x1 && l.py >= oy && l.py < y1 {
                    add_lot(seed, &cache.edits, layer, pal, &l, ox, oy, out, owners, steeples);
                }
            }
        }
    }
    let lakes = lakes_round(seed, &mut cache.towns, tx, ty);
    let ix0 = floor_div(ox as i32, OMT);
    let iy0 = floor_div(oy as i32, OMT);
    let lat = build_lattice(seed, &mut cache.towns, ix0 - 1, iy0 - 1);
    let n = (TILE_GU / OMT_F).ceil() as i32 + 1;
    for j in 0..n.min(WN - 2) {
        for i in 0..n.min(WN - 2) {
            let mut lot = lot_at(seed, &lat, ix0 + i, iy0 + j);
            if !lot.ok {
                continue;
            }
            let lcx = (lot.x * OMT) as f64;
            let lcy = (lot.y * OMT) as f64;
            if lcx < ox || lcx >= x1 || lcy < oy || lcy >= y1 {
                continue;
            }
            if seed.island > 0 && !(worldgen::island::on_land(seed, lcx, lcy, worldgen::island::BEACH + 600.0) && worldgen::upland::gentle(seed, lcx, lcy, 480.0, worldgen::roads::LOT_SLOPE)) {
                continue;
            }
            if cache.river_at_lot(seed, lcx, lcy) {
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
            lot.civic = worldgen::civic::grid(seed, &mut cache.towns, &mut cache.districts, &lot);
            let spec = grid_spec_of(seed, &lot, lot_alt(seed, &lakes, lcx, lcy));
            if house_gone(&cache.edits, &spec) {
                continue;
            }
            let (cx, cy) = house_centre(&spec);
            let g = match layer.ground_at(cx, cy) {
                Some(g) => g,
                None => continue,
            };
            push(house(&spec, g.h, pal), premises::far_height(&spec), ox, oy, chunk_in_tile(lcx, lcy, ox, oy), out, owners);
            if crate::church::is(spec.civic) {
                steeples.push(steeple_of(&spec, lcx, lcy));
            }
        }
    }

    if let Some(site) = worldgen::outposts::site(seed, cache, tx, ty) {
        let mut lots = Vec::new();
        site.buildings(&mut lots);
        for i in 0..lots.len() {
            let l = lots[i];
            let s = organic_spec_of(seed, &l);
            let g = match layer.ground_at(l.px, l.py) {
                Some(g) => g.h,
                None => l.alt,
            };
            let mut block = house(&s, g, pal);
            out.push(record(&block, ox, oy));
            owners.push(chunk_in_tile(l.px, l.py, ox, oy));
            if s.storeys > 3 {
                // a lookout's upper storeys, in a second box
                block.floor += 198.0; // three storeys whose top is the walls' (sites::height)
                block.ground += 198.0;
                block.storeys = 2;
                out.push(record(&block, ox, oy));
                owners.push(chunk_in_tile(l.px, l.py, ox, oy));
            }
        }
    }
    // the houses along the roads of an island that has its own (isleroads.rs)
    let mut lone: Vec<OLot> = Vec::new();
    if let Some(net) = cache.laid(seed) {
        for m in 0..net.lots.len() {
            let l = net.lots[m];
            if l.px >= ox && l.px < x1 && l.py >= oy && l.py < y1 {
                lone.push(l);
            }
        }
    }
    for m in 0..lone.len() {
        add_lot(seed, &cache.edits, layer, pal, &lone[m], ox, oy, out, owners, steeples);
    }
    // the organic towns' lots whose house's middle is in the tile (as add_buildings owns them)
    if organic {
        for k in 0..towns.len() {
            let t = towns[k];
            if !town_reaches(&t, tx, ty, PLAN_MARGIN) {
                continue;
            }
            let si = cache.org.slot(seed, &mut cache.lakes, &t);
            let plan = &cache.org.slots[si];
            for m in 0..plan.lots.len() {
                let lot: OLot = plan.lots[m];
                if lot.px < ox || lot.px >= x1 || lot.py < oy || lot.py >= y1 {
                    continue;
                }
                add_lot(seed, &cache.edits, layer, pal, &lot, ox, oy, out, owners, steeples);
            }
        }
    }
    // the houses an edit file places in the tile
    for k in 0..cache.edits.places.len() {
        let p = cache.edits.places[k];
        if p.kind != edits::HOUSE || p.x < ox || p.x >= x1 || p.y < oy || p.y >= y1 {
            continue;
        }
        let spec = placed_spec(&p, house_level(seed, cache, p.x, p.y));
        let ground = match layer.ground_at(p.x, p.y) {
            Some(g) => g.h,
            None => spec.base,
        };
        push(house(&spec, ground, pal), premises::far_height(&spec), ox, oy, chunk_in_tile(p.x, p.y, ox, oy), out, owners);
    }
}
