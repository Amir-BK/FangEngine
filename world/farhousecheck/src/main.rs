// farhousecheck - do the distant stand-in houses and hangars (worldlib::farhouses) stand where, and look as, the chunks' own (worldlib::town,
// worldlib::airfield) do? Headless, with rustc only: `bash tools/wsl.sh EXAMPLES=farhousecheck tools/build-rustc.sh`, then run
// build/farhousecheck-rustc in WSL (a few seconds).
//
// Around a few places (two grid towns, one of them by lakes, a hamlet in open country, the airfield), with grid and with organic towns,
// relief on as in the flights: the real boxes are the collision volumes of the far variant of 7 x 7 chunks, the colours are those of the
// house specs the chunks draw from, and the stand-ins are unpacked here as tree.vert's house mode unpacks them. Printed for each place are
// the counts (without a stand-in, stand-ins with no real house), the largest differences and the stand-ins whose chunk (the one build_tile
// names, which worldvk hides them with) does not draw their house: none may. A hangar's stand-in door is also compared with the one of the
// chunk's (detailed) mesh: its four corners must be there. An airfield's control tower is one box to walk into and one stand-in for each
// box it is drawn as (airfield::tower_boxes); each is compared as a house is.
//
// The towns are looked at a second time with the public buildings on (Seed::civic). One whose walls are of no record's height (a shop, a
// diner: worldgen::civic::LOT_KINDS and on) is two stand-ins there, a flat one from its floor and on it one that ends at the real top.
// Last, a farm of the island with its roads, for its barn.
// A petrol station's two are of its kiosk and canopy together: from the kiosk's back to the canopy's front, as wide and as high as the
// canopy, all of it from the two boxes the chunk has for them. A block of flats (worldlib::flats) is two, as its four storeys are of no
// record's height, in its own colour.
//
// Then the real meshes beyond the chunk view (worldlib::farbuildings, what worldvk's housemesh.rs draws): on the island with its roads and
// on the default continent, round towns, the airfield, a farm, a petrol station and blocks of flats, the far variant of every chunk is
// built and so are its buildings alone. Every triangle of those must be one of the chunk's (place, colour and material to the bit), every
// building the chunk owns must have triangles among them, and the chunk must have no triangle inside a building's walls, above its floor,
// that they lack. And the other way round, since a piece that is held hides every stand-in of its chunk: each stand-in that names a chunk
// of the square must have its eaves in that chunk's piece. All of it in both looks, with walk-in houses on and off.
//
// `farhousecheck places`, `farhousecheck meshes` and `farhousecheck survey` do one part each; they can run side by side.
//
// The last line is a survey of a few hundred airfields: how near the tower's walls come to the dirt tracks (their edge), the parked
// aircraft (wings of 9 m), the windsock's pole and the hangar.

use worldgen::airfield::{HALF_LEN, HALF_WID};
use worldgen::civic::{BARN, FLATS, FUEL};
use worldgen::colour::Look;
use worldgen::roads::{floor_div, region_of, town_at, OMT};
use worldgen::terrain::{Ctx, HOME_STOREY};
use worldlib::airfield::{tower_boxes, TOWER_RISE, TOWER_ROOF};
use worldlib::chunk;
use worldlib::doors::Doors;
use worldlib::farbuildings;
use worldlib::farforest::{TreeInst, TILE_GU};
use worldlib::farhouses::{build_tile, BIG_MIN, BIG_STEP, DIM_MIN, DIM_STEP, GAP_STEP, MARGIN_GU, POS_STEP, RISE_STEP};
use worldlib::farmap::FarBaker;
use worldlib::obstacle::{KIND_BOX, RIDGE_V};
use worldlib::town::{grid_spec_of, house_centre, openable_lots, organic_spec_of, HouseSpec};
use worldlib::world::World;

const SIDE: i32 = 7; // chunks a side of the square looked at
const HANGAR_HALF: f64 = 550.0; // a box this long is the hangar (no lot is wider than 800)

// A box with a gable roof: the middle, the ridge's direction, the sizes along and across it, the heights and the colours.
#[derive(Clone, Copy)]
struct Block {
    x: f64,
    y: f64,
    dx: f64,
    dy: f64,
    along: f64,
    across: f64,
    floor: f64,
    top: f64,
    rise: f64,
    wall: [u8; 3],
    roof: [u8; 3],
    gap: f64, // stand-ins only
    hangar: bool,
    level: i32, // a real box of a tower: which one, from the ground up (else -1)
    kind: u8,   // real boxes of houses: the lot's code
}

// A record as tree.vert's house mode reads it.
fn unpack(t: &TreeInst, ox: f64, oy: f64, roofs: &[[u8; 3]; 4]) -> Block {
    let (px, pz) = (t.x as u32, t.z as u32);
    let sb = (t.w & 255) as u32;
    let big = (sb >> 6) == 3;
    let dim = |c: u32| if big { BIG_MIN + BIG_STEP * c as f64 } else { DIM_MIN + DIM_STEP * c as f64 };
    let turn = ((t.w >> 8) as f64) * 6.283185307179586 / 256.0;
    let floor = t.y as f64;
    Block {
        x: ox - MARGIN_GU + (px >> 4) as f64 * POS_STEP,
        y: oy - MARGIN_GU + (pz >> 4) as f64 * POS_STEP,
        dx: turn.cos(),
        dy: -turn.sin(),
        along: dim(((sb >> 3) & 7) * 2 + ((pz >> 2) & 1)),
        across: dim((sb & 7) * 2 + ((pz >> 3) & 1)),
        floor: floor,
        top: floor + if big { 210.0 } else { ((sb >> 6) as f64 + 1.0) * if t.size & 63 == 0 { 90.0 } else { HOME_STOREY } + if t.size & 63 == 0 { 10.0 } else { 28.0 } },
        rise: ((t.size & 63) as f64).max(1.0) * RISE_STEP,
        wall: [t.r, t.g, t.b],
        roof: roofs[(t.size >> 6) as usize],
        gap: ((px & 15) | ((pz & 3) << 4)) as f64 * GAP_STEP,
        hangar: big,
        level: -1,
        kind: 0,
    }
}

// Does the chunk's mesh have the box's eaves: a vertex at the eaves' height at each of the four corners?
fn drawn_by(verts: &[fang::math::Vec3], chunk: (i32, i32), b: &Block) -> bool {
    let near = if b.hangar { 80.0 } else { 30.0 };
    let n = (b.dx * b.dx + b.dy * b.dy).sqrt();
    let (ax, ay) = (b.dx / n * b.along * 0.5, b.dy / n * b.along * 0.5);
    let (cx, cy) = (-b.dy / n * b.across * 0.5, b.dx / n * b.across * 0.5);
    [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)].iter().all(|s| {
        let x = b.x + s.0 * ax + s.1 * cx - chunk.0 as f64 * 1000.0;
        let y = b.y + s.0 * ay + s.1 * cy - chunk.1 as f64 * 1000.0;
        verts.iter().any(|v| (v.x as f64 * 100.0 - x).abs() < near && (v.z as f64 * 100.0 - y).abs() < near && (v.y as f64 * 100.0 - b.top).abs() < 30.0)
    })
}

// Is the hangar stand-in's door (house_shape in worldvk's trees.rs: 0.7 of the length, floor + 10 to floor + 160, 2 units in front of
// the +z wall) in the chunk's mesh?
fn door_drawn(verts: &[fang::math::Vec3], chunk: (i32, i32), b: &Block) -> bool {
    let n = (b.dx * b.dx + b.dy * b.dy).sqrt();
    let (ux, uy) = (b.dx / n, b.dy / n);
    [(1.0, 10.0), (1.0, 160.0), (-1.0, 10.0), (-1.0, 160.0)].iter().all(|s| {
        let a = s.0 * 0.35 * b.along;
        let c = b.across * 0.5 + 2.0;
        let x = b.x + ux * a - uy * c - chunk.0 as f64 * 1000.0;
        let y = b.y + uy * a + ux * c - chunk.1 as f64 * 1000.0;
        verts.iter().any(|v| (v.x as f64 * 100.0 - x).abs() < 20.0 && (v.z as f64 * 100.0 - y).abs() < 20.0 && (v.y as f64 * 100.0 - b.floor - s.1).abs() < 3.0)
    })
}

#[derive(Default)]
struct Worst {
    houses: u32,
    hangars: u32,
    towers: u32, // boxes of towers
    missing: u32,
    extra: u32,
    pos: f64,
    size: f64,
    turn: f64,
    floor: f64,
    top: f64,
    rise: f64,
    wall: u32,
    roof: u32,
    covered: u32, // eaves under the far map's ground (the depth pull is what shows them)
    gap: f64,
    gap_sum: f64,
    short: f64, // by how much the record's gap falls short of the ground's, at most (the shader adds 10 units and more)
}

fn colour_diff(a: [u8; 3], b: [u8; 3]) -> u32 {
    let mut d = 0;
    for k in 0..3 {
        d = d.max((a[k] as i32 - b[k] as i32).unsigned_abs());
    }
    d
}

// The distance from a point of the runway frame to the tower's walls (0 inside).
fn from_tower(t: &[f64; 4], u: f64, v: f64) -> f64 {
    let du = ((u - t[0]).abs() - t[2]).max(0.0);
    let dv = ((v - t[1]).abs() - t[3]).max(0.0);
    (du * du + dv * dv).sqrt()
}

fn survey(world: &mut World) {
    let seed = world.seed;
    let mut air = Vec::new();
    world.cache.air.near(&seed, &mut world.cache.towns, &mut world.cache.lakes, 1100000.0, -800000.0, 2100000.0, 200000.0, &mut air);
    let mut worst = [1.0e9f64; 5]; // grid track, organic track, parked aircraft, pole, hangar
    let mut close = 0u32;
    let mut on = [0u32; 2]; // towers and hangars that touch another airfield's runway or apron (two strips may cross)
    let mut strip = [0u32; 2]; // of those, on the runway itself or within 10 m of it
    let mut none = 0u32;
    let mut moved = 0u32; // not at the first of its places
    let mut unlike = 0u32; // whose own chunk, a chunk beside it or whose tile puts it elsewhere than the whole list does
    let mut undrawn = 0u32; // moved, and not exactly one tower's boxes among its tile's stand-ins or no eaves in its chunk's mesh
    let look = Look::new();
    let mut baker = FarBaker::new();
    for af in air.iter() {
        let tw = match af.tower(&air) {
            Some(t) => t,
            None => {
                none += 1;
                continue;
            }
        };
        let away = tw != af.tower(&Vec::new()).expect("no place on its own");
        moved += away as u32;
        let c = af.world(tw[0], tw[1]);
        let (cx, cy) = ((c.0 / 1000.0).floor() as i32, (c.1 / 1000.0).floor() as i32);
        let mut same = true;
        for dy in -1..2 {
            for dx in -1..2 {
                same = same && af.tower(&Ctx::new(&seed, &mut world.cache, cx + dx, cy + dy).air) == Some(tw);
            }
        }
        let (tx, ty) = ((c.0 / TILE_GU).floor() as i32, (c.1 / TILE_GU).floor() as i32);
        let (x0, y0) = (tx as f64 * TILE_GU, ty as f64 * TILE_GU);
        let mut list = Vec::new();
        world.cache.air.near(&seed, &mut world.cache.towns, &mut world.cache.lakes, x0, y0, x0 + TILE_GU, y0 + TILE_GU, &mut list);
        same = same && af.tower(&list) == Some(tw);
        unlike += !same as u32;
        if away {
            baker.bake_now(&world.pal, &seed, c.0, c.1);
            let (mut out, mut owners) = (Vec::new(), Vec::new());
            build_tile(&seed, &mut world.cache, &baker.front, &world.pal, tx, ty, &mut out, &mut owners);
            let mesh = chunk::build(&seed, &mut world.cache, &look, &world.pal, cx, cy, false).land.positions.clone();
            let mut boxes = 0;
            for t in out.iter() {
                let u = unpack(t, x0, y0, &[[0; 3]; 4]);
                if (u.x - c.0).abs() < 10.0 && (u.y - c.1).abs() < 10.0 && drawn_by(&mesh, (cx, cy), &u) {
                    boxes += 1;
                }
            }
            undrawn += (boxes != tower_boxes(&world.pal).len()) as u32;
        }
        for other in air.iter() {
            if other.tx == af.tx && other.ty == af.ty {
                continue;
            }
            let boxes = [tw, af.hangar()];
            for k in 0..2 {
                let b = boxes[k];
                let mut d = 1.0e9f64;
                let mut e = 1.0e9f64;
                for i in 0..9 {
                    let p = af.world(b[0] + b[2] * ((i % 3) as f64 - 1.0), b[1] + b[3] * ((i / 3) as f64 - 1.0));
                    d = d.min(other.footprint_distance(p.0, p.1));
                    let (u, v) = other.local(p.0, p.1);
                    e = e.min((u.abs() - HALF_LEN).max(v.abs() - HALF_WID));
                }
                on[k] += (d <= 0.0) as u32;
                strip[k] += (e < 333.0) as u32;
                if k == 0 && e < 333.0 {
                    println!("  tower of town ({}, {}) at {:.0} from the runway of ({}, {})", af.tx, af.ty, e, other.tx, other.ty);
                }
            }
        }
        let mut near = 1.0e9f64;
        for m in 0..2 {
            if af.has_track[m] {
                let t = af.track[m];
                for i in 0..2001 {
                    let f = i as f64 / 2000.0;
                    let (u, v) = af.local(t[0] + (t[2] - t[0]) * f, t[1] + (t[3] - t[1]) * f);
                    let d = from_tower(&tw, u, v) - 60.0;
                    worst[m] = worst[m].min(d);
                    near = near.min(d);
                }
            }
        }
        if near < 100.0 {
            close += 1;
        }
        // the player's aeroplane, and the traffic's place 60 m nearer the runway's end (traffic.rs: SPOT_A, SPOT_W)
        let p = af.park_pos();
        let (pu, pv) = af.local(p.0, p.1);
        let end = if pu > 0.0 { 1.0 } else { -1.0 };
        let side = if pv > 0.0 { 1.0 } else { -1.0 };
        worst[2] = worst[2].min(from_tower(&tw, pu, pv) - 300.0).min(from_tower(&tw, end * 255.0 * HALF_LEN / 300.0, side * (HALF_WID + 700.0)) - 300.0);
        let q = af.pole_pos();
        let (qu, qv) = af.local(q.0, q.1);
        worst[3] = worst[3].min(from_tower(&tw, qu, qv));
        let h = af.hangar();
        worst[4] = worst[4].min(((h[0] - tw[0]).abs() - h[2] - tw[2]).max((h[1] - tw[1]).abs() - h[3] - tw[3]));
    }
    println!(
        "towers of {} airfields: the nearest in units: grid track {:.0}, organic track {:.0}, parked aircraft {:.0}, pole {:.0}, hangar {:.0}; {} with a track nearer than 100; on another airfield's surface {} towers and {} hangars, on or beside its runway {} and {}; {} towers moved for a neighbour ({} of them not the same near and far), {} placed differently by a chunk or a tile, {} airfields without",
        air.len(),
        worst[0],
        worst[1],
        worst[2],
        worst[3],
        worst[4],
        close,
        on[0],
        on[1],
        strip[0],
        strip[1],
        moved,
        undrawn,
        unlike,
        none
    );
}

// The middle of the nearest lot of `kind` (a petrol station, a block of flats) to the start.
fn station_near(world: &mut World, kind: u8) -> Option<(f64, f64)> {
    let seed = world.seed;
    for ring in 0..16i32 {
        for cy in -ring..ring + 1 {
            for cx in -ring..ring + 1 {
                if cx.abs().max(cy.abs()) != ring {
                    continue;
                }
                let ctx = Ctx::new(&seed, &mut world.cache, cx, cy);
                let mut lots = Vec::new();
                openable_lots(&ctx, cx, cy, &mut lots);
                for s in lots.iter() {
                    if s.civic == kind {
                        return Some((s.lcx, s.lcy));
                    }
                }
            }
        }
    }
    None
}

const PIECES: i32 = 9; // chunks a side of each square of the comparison of the far meshes

// A triangle as the GPU gets it: its corners (bit by bit), colour and material.
type Tri = ([u32; 9], [u8; 4]);

fn tris(b: &fang::batch::Batch) -> Vec<Tri> {
    (0..b.triangle_count())
        .map(|t| {
            let mut p = [0u32; 9];
            for k in 0..3 {
                let v = b.positions[b.indices[t * 3 + k] as usize];
                p[k * 3] = v.x.to_bits();
                p[k * 3 + 1] = v.y.to_bits();
                p[k * 3 + 2] = v.z.to_bits();
            }
            let c = b.colors[t];
            (p, [c.r, c.g, c.b, b.mats[t]])
        })
        .collect()
}

// Are all corners of triangle `t` within `margin` of the walls of `s`, a building of chunk `chunk`, and one of them above its floor?
fn within_walls(t: &Tri, chunk: (i32, i32), s: &HouseSpec, margin: f64) -> bool {
    let mut high = false;
    for k in 0..3 {
        let x = f32::from_bits(t.0[k * 3]) as f64 * 100.0 + chunk.0 as f64 * 1000.0 - s.lcx;
        let y = f32::from_bits(t.0[k * 3 + 2]) as f64 * 100.0 + chunk.1 as f64 * 1000.0 - s.lcy;
        let a = -x * s.fy + y * s.fx;
        let f = x * s.fx + y * s.fy;
        if (a - s.shift).abs() > s.w * 0.5 + margin || f > s.front_b + margin || f < s.front_b - s.d - margin {
            return false;
        }
        high = high || f32::from_bits(t.0[k * 3 + 1]) as f64 * 100.0 > s.base + 40.0;
    }
    high
}

// Is there anything of a mesh on the box's ground and up its height? For the shapes whose walls do not end in four corners there (the
// arched store, a lookout): no vertex of another building is within a lot's walls.
fn built_on(verts: &[fang::math::Vec3], chunk: (i32, i32), b: &Block) -> bool {
    let n = (b.dx * b.dx + b.dy * b.dy).sqrt();
    let (ux, uy) = (b.dx / n, b.dy / n);
    verts.iter().any(|v| {
        let x = v.x as f64 * 100.0 + chunk.0 as f64 * 1000.0 - b.x;
        let y = v.z as f64 * 100.0 + chunk.1 as f64 * 1000.0 - b.y;
        let high = v.y as f64 * 100.0 > b.floor + 0.5 * (b.top - b.floor);
        high && (x * ux + y * uy).abs() < b.along * 0.5 + 30.0 && (y * ux - x * uy).abs() < b.across * 0.5 + 30.0
    })
}

// The meshes beyond the chunk view against the chunks' own (see the header). `places`: a name and a point to look round.
fn far_meshes(world: &mut World, name: &str, places: &[(&str, (f64, f64))]) {
    let seed = world.seed;
    let look = Look::new();
    let doors = Doors::none();
    let mut baker = FarBaker::new();
    let rgb = |c: fang::color::Color| [c.r, c.g, c.b];
    for place in places.iter() {
        let at = place.1;
        // (the far map is heights here: one bake a place serves both looks, and it is the slow part)
        baker.bake_now(&world.pal, &seed, at.0, at.1);
        for (rich, houses) in [(true, true), (true, false), (false, true), (false, false)] {
            world.set_rich(rich);
            let roofs = [rgb(world.pal.roofs[0]), rgb(world.pal.roofs[1]), rgb(world.pal.roofs[2]), rgb(world.pal.roofs[3])];
            let c0 = ((at.0 / 1000.0).floor() as i32 - PIECES / 2, (at.1 / 1000.0).floor() as i32 - PIECES / 2);
            let (mut chunks, mut buildings, mut triangles, mut without, mut foreign, mut lacking) = (0u32, 0u32, 0usize, 0u32, 0usize, 0usize);
            let mut meshes: Vec<((i32, i32), Vec<fang::math::Vec3>)> = Vec::new(); // each piece's vertices
            for cy in c0.1..(c0.1 + PIECES) {
                for cx in c0.0..(c0.0 + PIECES) {
                    let ch = chunk::build_with(&seed, &mut world.cache, &look, &world.pal, cx, cy, false, houses, false, &Vec::new(), &doors);
                    let far = farbuildings::of_chunk(&seed, &mut world.cache, &world.pal, cx, cy, houses, &doors);
                    meshes.push(((cx, cy), far.batch.positions.clone()));
                    let mut own = tris(&ch.land);
                    own.sort();
                    let mine = tris(&far.batch);
                    foreign += mine.iter().filter(|t| own.binary_search(t).is_err()).count();
                    if far.lots.is_empty() {
                        if !mine.is_empty() {
                            println!("FAIL chunk ({}, {}): {} triangles and no building", cx, cy, mine.len());
                        }
                        continue;
                    }
                    chunks += 1;
                    buildings += far.lots.len() as u32;
                    triangles += mine.len();
                    let mut have = mine.clone();
                    have.sort();
                    for s in far.lots.iter() {
                        if !mine.iter().any(|t| within_walls(t, (cx, cy), s, 60.0)) {
                            without += 1;
                            println!("  no triangles: chunk ({}, {}), a building of kind {} at ({:.0}, {:.0})", cx, cy, s.civic, s.lcx, s.lcy);
                        }
                        lacking += own.iter().filter(|t| within_walls(t, (cx, cy), s, -4.0) && have.binary_search(t).is_err()).count();
                    }
                }
            }
            // every stand-in that a piece of the square would hide
            let (mut stands, mut hidden) = (0u32, 0u32);
            let (x0, y0) = (c0.0 as f64 * 1000.0, c0.1 as f64 * 1000.0);
            let (x1, y1) = (x0 + PIECES as f64 * 1000.0, y0 + PIECES as f64 * 1000.0);
            for ty in ((y0 - MARGIN_GU) / TILE_GU).floor() as i32..=((y1 + MARGIN_GU) / TILE_GU).floor() as i32 {
                for tx in ((x0 - MARGIN_GU) / TILE_GU).floor() as i32..=((x1 + MARGIN_GU) / TILE_GU).floor() as i32 {
                    let (mut out, mut owners) = (Vec::new(), Vec::new());
                    build_tile(&seed, &mut world.cache, &baker.front, &world.pal, tx, ty, &mut out, &mut owners);
                    let all: Vec<Block> = out.iter().map(|t| unpack(t, tx as f64 * TILE_GU, ty as f64 * TILE_GU, &roofs)).collect();
                    for (k, u) in all.iter().enumerate() {
                        let owner = (tx * 8 + (owners[k] % 8) as i32, ty * 8 + (owners[k] / 8) as i32);
                        let m = match meshes.iter().find(|m| m.0 == owner) {
                            Some(m) => m,
                            None => continue,
                        };
                        stands += 1;
                        // (the flat lower one of a building of two: the one above it is looked for)
                        let under = !u.hangar && all.iter().any(|o| (o.x - u.x).abs() < 1.0 && (o.y - u.y).abs() < 1.0 && o.floor > u.floor && o.floor < u.top);
                        if !under && !drawn_by(&m.1, owner, u) && !built_on(&m.1, owner, u) {
                            hidden += 1;
                            println!("  a stand-in hidden without its building: chunk ({}, {}), at ({:.0}, {:.0})", owner.0, owner.1, u.x, u.y);
                        }
                    }
                }
            }
            let bad = foreign > 0 || without > 0 || lacking > 0 || hidden > 0 || buildings == 0;
            println!(
                "{}far meshes, {} {} ({}, walk-in {}): {} chunks with {} buildings, {} triangles; {} not the chunk's, {} buildings without any, {} of the chunk's inside walls that they lack, {} of {} stand-ins without a building",
                if bad { "FAIL " } else { "" },
                name,
                place.0,
                if rich { "look" } else { "plain" },
                if houses { "on" } else { "off" },
                chunks,
                buildings,
                triangles,
                foreign,
                without,
                lacking,
                hidden,
                stands
            );
        }
    }
}

fn main() {
    let name = worldlib::game::SEEDS[0];
    let part = std::env::args().nth(1).unwrap_or(String::new());
    if part.is_empty() || part == "places" {
        places(name);
    }
    if part.is_empty() || part == "meshes" {
        meshes(name);
    }
    if part.is_empty() || part == "survey" {
        let mut world = World::new(name);
        world.set_relief(true);
        world.set_organic(true);
        survey(&mut world);
    }
}

// The stand-ins round a few places against the houses there.
fn places(name: &str) {
    let mut world = World::new(name);
    world.set_relief(true);
    world.set_organic(false); // first
    let seed = world.seed;
    let look = Look::new();
    let mut baker = FarBaker::new();
    baker.bake_now(&world.pal, &seed, 1627000.0, -250000.0);
    let rgb = |c: fang::color::Color| [c.r, c.g, c.b];

    // the towns in front of check-pop's town-low and lakes-low views, and the hamlet nearest the country place
    let start = (1627130.0f64, -262805.0f64);
    let rx = region_of(floor_div(start.0 as i32, OMT));
    let ry = region_of(floor_div(start.1 as i32, OMT));
    let ahead = [(1610800.0f64, -271100.0f64), (1655400.0, -281200.0), start];
    let mut found = [(start, 1.0e18); 3];
    for dy in -4..5 {
        for dx in -4..5 {
            let t = town_at(&seed, rx + dx, ry + dy);
            if !t.ok {
                continue;
            }
            let p = ((t.cx * OMT) as f64, (t.cy * OMT) as f64);
            for k in 0..3 {
                let d = (p.0 - ahead[k].0) * (p.0 - ahead[k].0) + (p.1 - ahead[k].1) * (p.1 - ahead[k].1);
                if (t.class == 0) == (k == 2) && d < found[k].1 {
                    found[k] = (p, d);
                }
            }
        }
    }
    // the hangar of the airfield that check-pop's airfield views look at
    let mut air = Vec::new();
    world.cache.air.near(&seed, &mut world.cache.towns, &mut world.cache.lakes, 1591000.0, -217000.0, 1601000.0, -207000.0, &mut air);
    let hangar = air
        .iter()
        .map(|af| {
            let h = af.hangar();
            af.world(h[0], h[1])
        })
        .min_by_key(|p| ((p.0 - 1595953.0).powi(2) + (p.1 + 212432.0).powi(2)) as u64)
        .expect("no airfield at 1595953,-212432");
    let places = [("town", found[0].0), ("lake town", found[1].0), ("hamlet", found[2].0), ("airfield", hangar)];

    for (civic, organic, farm) in [(false, false, false), (false, true, false), (true, false, false), (true, true, false), (true, true, true)] {
        if farm {
            world = World::new(name);
            world.set_relief(true);
            world.set_island(worldgen::island::DEFAULT_RADIUS);
            world.set_roads(true);
        }
        world.seed.civic = civic;
        if !farm {
            world.set_organic(organic);
        }
        let seed = world.seed;
        // (the hamlet and the airfield have no public buildings; the town the game starts in has a diner as well as shops. Its pads are at
        // height 0, and no record's floor goes below that: every house there, of any kind, is 10 out at the floor and most at the eaves)
        let mut list = if civic { vec![places[0], places[1], ("start", (0.0, 0.0))] } else { places.to_vec() };
        if farm {
            world.cache.ready_isle(&seed);
            list.clear();
            match world.cache.laid(&seed).and_then(|net| net.lots.iter().find(|l| l.civic == BARN)) {
                Some(l) => list.push(("farm", (l.x, l.y))),
                None => println!("FAIL no barn on the island"),
            }
        } else if civic {
            // and round the nearest petrol station to the start
            match station_near(&mut world, FUEL) {
                Some(at) => list.push(("station", at)),
                None => println!("FAIL no petrol station near the start"),
            }
            match station_near(&mut world, FLATS) {
                Some(at) => list.push(("flats", at)),
                None => println!("FAIL no block of flats near the start"),
            }
        }
        let mut stations_seen = 0;
        let mut blocks_seen = 0;
        let mut barns_seen = 0;
        if !civic && !organic {
            list.push(("airfield in the richer look", hangar)); // (its tower has other boxes)
        }
        for place in list.iter() {
            let at = place.1;
            let rich = place.0.ends_with("look");
            if world.pal.rich != rich {
                world.set_rich(rich);
            }
            let roofs = [rgb(world.pal.roofs[0]), rgb(world.pal.roofs[1]), rgb(world.pal.roofs[2]), rgb(world.pal.roofs[3])];
            baker.bake_now(&world.pal, &seed, at.0, at.1);
            let c0 = ((at.0 / 1000.0).floor() as i32 - SIDE / 2, (at.1 / 1000.0).floor() as i32 - SIDE / 2);
            let (x0, y0) = (c0.0 as f64 * 1000.0, c0.1 as f64 * 1000.0);
            let (x1, y1) = (x0 + SIDE as f64 * 1000.0, y0 + SIDE as f64 * 1000.0);
            let within = |x: f64, y: f64| x >= x0 && x < x1 && y >= y0 && y < y1;

            // the real boxes whose middle is in the square, each from the chunk its middle is in
            let mut w = Worst::default();
            let mut real: Vec<Block> = Vec::new();
            let mut meshes = Vec::new(); // each chunk's vertices (renderer units, from its corner)
            let mut stations = 0u32;
            for cy in c0.1..(c0.1 + SIDE) {
                for cx in c0.0..(c0.0 + SIDE) {
                    let ch = chunk::build(&seed, &mut world.cache, &look, &world.pal, cx, cy, false);
                    meshes.push(((cx, cy), ch.land.positions.clone()));
                    let ctx = Ctx::new(&seed, &mut world.cache, cx, cy);
                    let mut specs = Vec::new();
                    for k in 0..ctx.nlots {
                        specs.push(grid_spec_of(&seed, &ctx.lots[k], ctx.lot_h[k]));
                    }
                    for l in ctx.olots.iter() {
                        specs.push(organic_spec_of(&seed, l));
                    }
                    for o in ch.obs.iter() {
                        if o.kind != KIND_BOX || o.rooftop || (o.x / 1000.0).floor() as i32 != cx || (o.y / 1000.0).floor() as i32 != cy {
                            continue;
                        }
                        let hangar = o.hu == HANGAR_HALF;
                        if !hangar && !o.house {
                            let boxes = tower_boxes(&world.pal);
                            for k in 0..boxes.len() {
                                let (q, c) = boxes[k];
                                real.push(Block { x: o.x, y: o.y, dx: o.ux, dy: o.uy, along: 2.0 * q[2], across: 2.0 * q[2], floor: o.z0 + q[0], top: o.z0 + q[0] + q[1], rise: TOWER_RISE, wall: rgb(c), roof: roofs[TOWER_ROOF], gap: 0.0, hangar: false, level: k as i32, kind: 0 });
                                w.towers += 1;
                            }
                            continue;
                        }
                        let mut wall = rgb(world.pal.walls[1]);
                        let mut roof = roofs[1];
                        if !hangar {
                            for s in specs.iter() {
                                let (sx, sy) = house_centre(s);
                                if (sx - o.x).abs() < 1.0 && (sy - o.y).abs() < 1.0 {
                                    wall = rgb(if worldlib::premises::is(s.civic) { worldlib::premises::wall_colour(&world.pal, s) } else if worldlib::flats::is(s.civic) { worldlib::flats::wall_colour(&world.pal, s) } else if worldlib::barn::is(s.civic) { worldlib::barn::wall_colour(&world.pal, s) } else { world.pal.walls[s.wi] });
                                    roof = roofs[s.ri];
                                }
                            }
                        }
                        let v = o.ridge == RIDGE_V;
                        let (dx, dy, along, across) = if v { (-o.uy, o.ux, 2.0 * o.hv, 2.0 * o.hu) } else { (o.ux, o.uy, 2.0 * o.hu, 2.0 * o.hv) };
                        let mut block = Block { x: o.x, y: o.y, dx: dx, dy: dy, along: along, across: across, floor: o.z0, top: o.top, rise: o.rise, wall: wall, roof: roof, gap: 0.0, hangar: hangar, level: -1, kind: o.civic };
                        if o.house && o.civic == FUEL {
                            // forward from the kiosk, on the same line: its canopy, the box overhead
                            let (fx, fy) = (o.uy, -o.ux);
                            let canopy = ch.obs.iter().find(|c| {
                                let (ex, ey) = (c.x - o.x, c.y - o.y);
                                c.kind == KIND_BOX && c.rooftop && !c.house && (ex * o.ux + ey * o.uy).abs() < 1.0 && ex * fx + ey * fy > 0.0 && ex * fx + ey * fy < 500.0
                            });
                            if let Some(c) = canopy {
                                let ahead = (c.x - o.x) * fx + (c.y - o.y) * fy;
                                let (back, front) = (-o.hv, ahead + c.hv);
                                block.x += fx * (back + front) * 0.5;
                                block.y += fy * (back + front) * 0.5;
                                block.along = 2.0 * o.hu.max(c.hu);
                                block.across = front - back;
                                block.top = c.top;
                                stations += 1;
                            }
                        }
                        real.push(block);
                    }
                }
            }
            // the stand-ins of every tile that can hold one of them
            let mut stand: Vec<Block> = Vec::new();
            let mut elsewhere = 0u32;
            let mut looked = 0u32;
            let mut doors = 0u32; // hangar stand-ins whose door is where the chunk's is
            for ty in ((y0 - MARGIN_GU) / TILE_GU).floor() as i32..=((y1 + MARGIN_GU) / TILE_GU).floor() as i32 {
                for tx in ((x0 - MARGIN_GU) / TILE_GU).floor() as i32..=((x1 + MARGIN_GU) / TILE_GU).floor() as i32 {
                    let mut out = Vec::new();
                    let mut owners = Vec::new();
                    build_tile(&seed, &mut world.cache, &baker.front, &world.pal, tx, ty, &mut out, &mut owners);
                    for (k, t) in out.iter().enumerate() {
                        let u = unpack(t, tx as f64 * TILE_GU, ty as f64 * TILE_GU, &roofs);
                        let owner = (tx * 8 + (owners[k] % 8) as i32, ty * 8 + (owners[k] / 8) as i32);
                        if u.hangar && meshes.iter().any(|m| m.0 == owner) {
                            let full = chunk::build(&seed, &mut world.cache, &look, &world.pal, owner.0, owner.1, true);
                            if door_drawn(&full.land.positions, owner, &u) {
                                doors += 1;
                            }
                        }
                        let inside = out.iter().any(|o| {
                            let o = unpack(o, tx as f64 * TILE_GU, ty as f64 * TILE_GU, &roofs);
                            !u.hangar && (o.x - u.x).abs() < 1.0 && (o.y - u.y).abs() < 1.0 && o.floor > u.floor && o.floor < u.top
                        });
                        if let Some(m) = meshes.iter().find(|m| m.0 == owner) {
                            looked += 1;
                            if !inside && !drawn_by(&m.1, owner, &u) {
                                elsewhere += 1;
                            }
                        }
                        stand.push(u);
                    }
                }
            }
            let mut used = vec![false; stand.len()];
            let (mut two, mut flat, mut eaves) = ([0u32; 5], 0.0f64, 0.0f64); // shops, diners, stations, blocks of flats and barns
            for r in real.iter() {
                let mut best = stand.len();
                let mut bd = 100.0;
                for k in 0..stand.len() {
                    let d = ((stand[k].x - r.x) * (stand[k].x - r.x) + (stand[k].y - r.y) * (stand[k].y - r.y)).sqrt();
                    if !used[k] && stand[k].hangar == r.hangar && (stand[k].floor - r.floor).abs() < 80.0 && d < bd {
                        bd = d;
                        best = k;
                    }
                }
                if best == stand.len() {
                    w.missing += 1;
                    continue;
                }
                used[best] = true;
                let mut u = stand[best];
                // a building of no record's height: the one above the flat one, which ends at its real top
                if r.kind >= worldgen::civic::LOT_KINDS {
                    two[if r.kind == worldgen::civic::DINER { 1 } else if r.kind == FUEL { 2 } else if r.kind == FLATS { 3 } else if r.kind == BARN { 4 } else { 0 }] += 1;
                    let mut upper = stand.len();
                    for k in 0..stand.len() {
                        if !used[k] && (stand[k].x - u.x).abs() < 1.0 && (stand[k].y - u.y).abs() < 1.0 && stand[k].floor > u.floor && stand[k].floor < u.top {
                            upper = k;
                        }
                    }
                    if upper == stand.len() {
                        w.missing += 1;
                    } else {
                        used[upper] = true;
                        flat = flat.max(u.rise);
                        u = Block { floor: u.floor, gap: u.gap, ..stand[upper] };
                        w.wall = w.wall.max(colour_diff(stand[best].wall, r.wall));
                    }
                }
                if r.hangar {
                    w.hangars += 1;
                } else if r.level < 0 {
                    w.houses += 1;
                }
                w.pos = w.pos.max(bd);
                w.size = w.size.max((u.along - r.along).abs()).max((u.across - r.across).abs());
                // the angle between the two ridge lines (a box turned half a turn is the same box)
                w.turn = w.turn.max((u.dx * r.dx + u.dy * r.dy).abs().min(1.0).acos().to_degrees());
                w.floor = w.floor.max((u.floor - r.floor).abs());
                w.top = w.top.max((u.top - r.top).abs());
                if r.kind >= worldgen::civic::LOT_KINDS {
                    eaves = eaves.max((u.top - r.top).abs());
                }
                w.rise = w.rise.max((u.rise - r.rise).abs());
                w.wall = w.wall.max(colour_diff(u.wall, r.wall));
                w.roof = w.roof.max(colour_diff(u.roof, r.roof));
                if r.level > 0 {
                    continue; // its gap is the lowest box's (farhouses.rs)
                }
                if let Some(g) = baker.front.ground_at(r.x, r.y) {
                    let over = g.h - r.floor;
                    w.gap = w.gap.max(over);
                    if r.level < 0 {
                        w.gap_sum += over;
                    }
                    if g.h > r.top {
                        w.covered += 1;
                    }
                    w.short = w.short.max(over - u.gap);
                }
            }
            for k in 0..stand.len() {
                if !used[k] && within(stand[k].x, stand[k].y) {
                    w.extra += 1;
                }
            }
            println!(
                "{}{} {} ({:.0}, {:.0}): {} houses, {} hangars, {} boxes of towers, {} without a stand-in, {} stand-ins too many, {} of {} not drawn by their chunk, {} hangar doors in place; worst: position {:.0} units, width/depth {:.0}, turn {:.1} deg, floor {:.0}, eaves {:.0}, rise {:.0}, wall {}/255, roof {}/255; far ground over the floor: mean {:.0}, worst {:.0} units (the record short of it by {:.1} at most), over the eaves at {}",
                if organic { "organic" } else { "grid" },
                if civic { " civic" } else { "" },
                place.0,
                at.0,
                at.1,
                w.houses,
                w.hangars,
                w.towers,
                w.missing,
                w.extra,
                elsewhere,
                looked,
                doors,
                w.pos,
                w.size,
                w.turn,
                w.floor,
                w.top,
                w.rise,
                w.wall,
                w.roof,
                w.gap_sum / (w.houses + w.hangars).max(1) as f64,
                w.gap,
                w.short,
                w.covered
            );
            if civic {
                println!("  {} shops, {} diners, {} petrol stations, {} blocks of flats and {} barns of them two stand-ins, their eaves within {:.0}, the lower one's roof {:.0} high", two[0], two[1], two[2], two[3], two[4], eaves, flat);
                barns_seen += two[4];
                stations_seen += stations;
                blocks_seen += two[3];
                if stations != two[2] {
                    println!("FAIL {} stations with their canopies, {} of them compared", stations, two[2]);
                }
            }
        }
        if farm && barns_seen == 0 {
            println!("FAIL no barn was compared");
        }
        if civic && !farm && blocks_seen == 0 {
            println!("FAIL no block of flats was compared");
        }
        if civic && !farm && stations_seen == 0 {
            println!("FAIL no petrol station was compared");
        }
    }
}

// The meshes beyond the chunk view: round places of the island with its roads, then of the default continent.
fn meshes(name: &str) {
    // the town and the airfield that check-pop looks at
    let town = (1614720.0, -275520.0);
    let airfield = (1589222.0, -210554.0);
    for island in [true, false] {
        let mut world = World::new(name);
        world.set_relief(true);
        world.set_organic(true);
        if island {
            world.set_island(worldgen::island::DEFAULT_RADIUS);
            world.set_roads(true);
            let seed = world.seed;
            world.cache.ready_isle(&seed);
        }
        world.seed.civic = true;
        let seed = world.seed;
        let mut list: Vec<(&str, (f64, f64))> = vec![("start", (0.0, 0.0))];
        if island {
            if let Some(l) = world.cache.laid(&seed).and_then(|net| net.lots.iter().find(|l| l.civic == BARN)) {
                list.push(("farm", (l.x, l.y)));
            }
        } else {
            list.push(("town", town));
            list.push(("airfield", airfield));
        }
        let mut air = Vec::new();
        world.cache.air.near(&seed, &mut world.cache.towns, &mut world.cache.lakes, -60000.0, -60000.0, 60000.0, 60000.0, &mut air);
        // a site of the country's with buildings (worldgen's outposts)
        let mut lots = Vec::new();
        'search: for r in 0..60i32 {
            for ty in -r..r + 1 {
                for tx in -r..r + 1 {
                    if tx.abs().max(ty.abs()) != r {
                        continue;
                    }
                    if let Some(s) = worldgen::outposts::site(&seed, &mut world.cache, tx, ty) {
                        s.buildings(&mut lots);
                        if !lots.is_empty() {
                            break 'search;
                        }
                    }
                }
            }
        }
        match lots.first() {
            Some(l) => list.push(("site", (l.px, l.py))),
            None => println!("FAIL no site with buildings"),
        }
        if let Some(af) = air.iter().find(|af| af.fenced) {
            let h = af.hangar();
            list.push(("compound", af.world(h[0], h[1])));
        }
        for (what, kind) in [("station", FUEL), ("flats", FLATS)] {
            if let Some(at) = station_near(&mut world, kind) {
                list.push((what, at));
            }
        }
        far_meshes(&mut world, if island { "island" } else { "continent" }, &list);
    }
}
