// scatter - trees (pine, leafy, autumn; swamp cypress; desert saguaro) and rocks, placed on a 200-unit tile grid with integer
// hashes: every tile may hold one thing. Kept off roads, lot pads and water. The rules for where a tree stands (spot_of, tree_chance,
// may_stand, too_wet, steep_at, tree_line, and a saguaro's cactus_chance and cactus_height) are functions here that the distant
// forest's stand-ins use too (farforest.rs), so that the two cannot drift apart.
//
// A chunk of the far variant (`detail` false) gets the same trees and rocks in the same places, in fewer faces and without collision, so
// nothing appears or vanishes where the detailed chunks end; only the shape changes there, and by little: each shape has the silhouette and
// (under the world's shading) the mean colour of the detailed one. A pine is two flat cones (ten triangles, the shape of the distant
// forest's stand-in too: worldvk's trees.rs), a broadleaf tree or a swamp cypress a ten-sided double pyramid on a three-sided trunk
// (sixteen), a rock a four-sided pyramid.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_BARK, MAT_FOLIAGE, MAT_ROCK};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::biome::{DESERT, SWAMP};
use worldgen::clearings;
use worldgen::edits::{self, chunk_of, Place};
use worldgen::hash::{js_round, roll, Seed};
use worldgen::noise::{smooth, vnoise2};
use worldgen::roads::ROAD_HALF;
use worldgen::terrain::Ctx;
use worldgen::trees::{tree_style_of, TreeStyle, AUTUMN, LEAFY_BLOBS, PINE};
use worldgen::zones::{lakes_depth, spot_biome, zone_for_chunk, Lakes, Lobes, ZONE_FOREST};

use crate::chunk::{surf, WATER_Y};
use crate::foliage;
use crate::gfx::Pal;
use crate::grove::{self, Grove};
use crate::obstacle::{Obstacle, KIND_BOX, KIND_FENCE, KIND_POLE, KIND_ROCK, KIND_STAND, KIND_TRUNK};
use crate::shapes::{blob, boulder, cone, jit, link, prism, pt};

fn scaled_blob(i: usize, k: f64) -> [f64; 5] {
    [LEAFY_BLOBS[i][0] * k, LEAFY_BLOBS[i][1] * k, LEAFY_BLOBS[i][2] * k, LEAFY_BLOBS[i][3] * k, LEAFY_BLOBS[i][4]]
}

fn tinted(c: Color, t: f64) -> Color {
    c.scaled(t as f32)
}

pub const AIR_CLEAR: f64 = 500.0; // no tree or rock this close (15 m) to a runway, an apron or a track (the distant forest keeps it too: farforest.rs)

pub const ROAD_CLEAR: f64 = ROAD_HALF + 130.0; // nothing closer than this to a road's centre line (the distance as Ctx::road_near gives it)

// The one spot of the 200-unit cell (gx, gy), game units.
pub fn spot_of(gx: i32, gy: i32) -> (f64, f64) {
    (((gx as f64) + 0.15 + 0.7 * roll(gx, gy, 22)) * 200.0, ((gy as f64) + 0.15 + 0.7 * roll(gx, gy, 23)) * 200.0)
}

// The share of the spots that hold a tree, by the chunk's zone and the spot's biome: a cell's tree roll (roll 21) is below this.
pub fn tree_chance(forest: bool, bi: i32) -> f64 {
    if bi == DESERT {
        return 0.0;
    }
    if bi == SWAMP {
        return if forest { 0.4 } else { 0.28 };
    }
    if forest {
        return 0.5;
    }
    0.2
}

// Does a cell whose tree roll is `rt` hold a tree at its spot (x, y), where the share is `p` (tree_chance, grove::chance) before an island's
// clearings (clearings.rs)?
pub fn grows(seed: &Seed, forest: bool, rt: f64, p: f64, x: f64, y: f64) -> bool {
    rt < p && (seed.island == 0 || rt < p * clearings::trees(seed, forest, x, y))
}

// The share of the spots that hold a saguaro (the desert's, which has no trees): a cell's roll 21 is below this. They stand in loose
// groves some 50 m across with a few loners between, CACTUS_MOST in the middle of a grove and about 0.02 over a whole desert.
pub const CACTUS_MOST: f64 = 0.07;
const CACTUS_LONE: f64 = 0.003;
const GROVE: f64 = 1600.0;
pub fn cactus_chance(bi: i32, x: f64, y: f64) -> f64 {
    if bi != DESERT {
        return 0.0;
    }
    let grove = smooth(((vnoise2(x / GROVE, y / GROVE, 80) - 0.5) / 0.35).max(0.0).min(1.0));
    CACTUS_LONE + (CACTUS_MOST - CACTUS_LONE) * grove
}

// A saguaro's height, game units.
pub fn cactus_height(gx: i32, gy: i32) -> f64 {
    70.0 + 70.0 * roll(gx, gy, 24)
}

// May anything stand at a spot, as far as roads, lots and airfields go? `road` is the distance to the nearest road centre line, `on_pad`
// whether the spot is on a lot's pad or its bank, `air_clear` whether it is AIR_CLEAR away from every airfield's surfaces.
pub fn may_stand(road: f64, on_pad: bool, air_clear: bool) -> bool {
    road >= ROAD_CLEAR && !on_pad && air_clear
}

// The mountain layer's tree line: the share of the trees (and cacti) that stay at height `h` on ground of steepness `steep` (rise over
// run); a tree stays when its cell's roll 28 is below this. Above about 100 m fewer, none above 190 m; none on ground over 40%.
pub fn tree_line(h: f64, steep: f64) -> f64 {
    (1.0 - smooth(((h - 3000.0) / 3300.0).max(0.0).min(1.0))) * (1.0 - smooth(((steep - 0.15) / 0.25).max(0.0).min(1.0)))
}

// Is ground at height `h` (the mesh's: chunk::surf) too near the water for anything to stand on? The flat ground round a lake is as low.
pub fn too_wet(h: f64) -> bool {
    h < WATER_Y + 5.0
}

// The steepness of the mesh round a point of a chunk (local game units), for the tree line: rise over run across 80 units each way.
pub fn steep_at(hn: &[f32; 121], lx: f64, ly: f64) -> f64 {
    let sx = (surf(hn, lx + 40.0, ly) - surf(hn, lx - 40.0, ly)) / 80.0;
    let sy = (surf(hn, lx, ly + 40.0) - surf(hn, lx, ly - 40.0)) / 80.0;
    (sx * sx + sy * sy).sqrt()
}

// The colour `s` of the way from one palette entry to another, tinted.
fn mix_tinted(c0: Color, c1: Color, s: f64, t: f64) -> Color {
    let m = |a: u8, c: u8| ((((a as f64) + ((c as f64) - (a as f64)) * s) * t).max(0.0).min(255.0)) as u8;
    Color::rgb(m(c0.r, c1.r), m(c0.g, c1.g), m(c0.b, c1.b))
}

// How much brighter the distant stand-in of a broadleaf tree or a cypress has to be than the far variant's crown to look the same: its
// two cones catch less of the light than the double pyramid (1.056 by projecting both shapes, under the far pass's low sun, which is the
// one stand-ins are drawn with).
pub const STAND_IN_LIFT: f64 = 1.06;

// The crown's colour of a far-variant tree (farforest.rs takes it for the stand-ins too): the one that on the simple shape, lit, averages
// what the detailed tree's faces average. The pine's was fitted: the detailed one's three cones go from canopy[0] up to canopy[2].
pub fn far_colour(pal: &Pal, kind: i32, swamp: bool, tint: f64) -> Color {
    if swamp {
        mix_tinted(pal.cypress[0], pal.cypress[1], 0.5, tint)
    } else if kind == PINE {
        mix_tinted(pal.canopy[1], pal.canopy[2], 0.25, 1.045 * tint)
    } else if kind == AUTUMN {
        mix_tinted(pal.autumn[0], pal.autumn[1], 0.5, tint)
    } else {
        mix_tinted(pal.leaf[0], pal.leaf[1], 0.5, tint)
    }
}

// A pine of the far variant: the stand-in's two cones of five sides (tree.vert's shape, trees.rs: the lower one from 0.12 to 0.72 of the
// height and 0.9 of the crown radius wide, the upper one 0.6 as wide from 0.45 to 0.97, the lower one a little darker).
fn far_pine(b: &mut Batch, lx: f64, ly: f64, h: f64, height: f64, radius: f64, col: Color) {
    b.mat = MAT_FOLIAGE;
    cone(b, lx, ly, h + 0.12 * height, radius * 0.9, 0.60 * height, 5, col.scaled(214.0 / 255.0));
    cone(b, lx, ly, h + 0.45 * height, radius * 0.6, 0.52 * height, 5, col);
}

// A broadleaf tree of the far variant: a double pyramid of five sides (from 0.30 of the height to the top, widest at 0.62) on a trunk.
fn far_broadleaf(b: &mut Batch, lx: f64, ly: f64, h: f64, height: f64, radius: f64, col: Color, trunk_r: f64, trunk_col: Color) {
    b.mat = MAT_BARK;
    prism(b, lx, ly, h - 4.0, trunk_r, 0.38 * height + 4.0, 3, false, trunk_col);
    b.mat = MAT_FOLIAGE;
    cone(b, lx, ly, h + 0.62 * height, radius * 1.1, 0.38 * height, 5, col);
    cone(b, lx, ly, h + 0.62 * height, radius * 1.1, -0.32 * height, 5, col);
}

// The ground's height at (x, y) if a bush can stand there: off the roads, pads, water, houses and fences.
fn clear_spot(ctx: &Ctx, hn: &[f32; 121], obs: &[Obstacle], keep: &[[f64; 6]], x: f64, y: f64, ox: f64, oy: f64) -> Option<f64> {
    if !may_stand(ctx.road_near(x, y), ctx.on_pad(x, y), ctx.air_clear(x, y, AIR_CLEAR)) {
        return None;
    }
    let lx = x - ox;
    let ly = y - oy;
    let h = surf(hn, lx, ly);
    // (by the seed's mesh, as below: a placed house's bank moves what is near it up or down and takes nothing)
    let by = if ctx.hpads.len() == 0 { h } else { surf(&ctx.seed_hn, lx, ly) };
    if by < WATER_Y + 5.0 || ctx.by_fresh_water(x, y) || (ctx.seed.relief && by > 3000.0) {
        return None;
    }
    if ctx.seed.island > 0 && worldgen::island::coast_dist(&ctx.seed, x, y) < worldgen::island::BEACH * 0.75 {
        return None;
    }
    for i in 0..obs.len() {
        let o = &obs[i];
        if o.kind == KIND_BOX || o.kind == KIND_FENCE || o.kind == KIND_POLE || o.kind == KIND_STAND {
            let gap = if o.kind == KIND_BOX { 45.0 } else { 24.0 };
            let dx = x - o.x;
            let dy = y - o.y;
            if (dx * o.ux + dy * o.uy).abs() < o.hu + gap && (dy * o.ux - dx * o.uy).abs() < o.hv + gap {
                return None;
            }
        }
    }
    if on_kept(keep, x, y, 24.0) {
        return None;
    }
    Some(h)
}

// Where the bush of cell (gx, gy) stands, if the cell has one: (x, y, ground height), game units.
pub fn bush_spot(ctx: &Ctx, hn: &[f32; 121], obs: &[Obstacle], keep: &[[f64; 6]], gx: i32, gy: i32, ox: f64, oy: f64, forest: bool) -> Option<(f64, f64, f64)> {
    let x = ((gx as f64) + 0.15 + 0.7 * roll(gx, gy, 52)) * 200.0;
    let y = ((gy as f64) + 0.15 + 0.7 * roll(gx, gy, 53)) * 200.0;
    let bi = spot_biome(&ctx.seed, x, y);
    let p = if bi == DESERT { 0.06 } else if forest { 0.26 } else if bi == SWAMP { 0.16 } else { 0.09 };
    // few in the open: a meadow is grass
    if roll(gx, gy, 51) >= p * (1.0 - 0.85 * clearings::open(&ctx.seed, x, y)) {
        return None;
    }
    clear_spot(ctx, hn, obs, keep, x, y, ox, oy).map(|h| (x, y, h))
}

// The odd bush of the richer look, in a cell that holds nothing else: more of them in a forest and a swamp. Nothing collides with one; a car flattens it (brush.rs).
fn add_bush(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], obs: &[Obstacle], keep: &[[f64; 6]], gx: i32, gy: i32, ox: f64, oy: f64, forest: bool, wood: &mut Grove) {
    let (x, y, h) = match bush_spot(ctx, hn, obs, keep, gx, gy, ox, oy, forest) {
        Some(s) => s,
        None => return,
    };
    if ctx.edits.gone(edits::BUSH, x, y) {
        return;
    }
    let lx = x - ox;
    let ly = y - oy;
    let bi = spot_biome(&ctx.seed, x, y);
    if pal.forest && bi != DESERT {
        wood.add_under(grove::lone_bush(pal, x, y, lx, ly, h - 1.0, gx, gy));
        return;
    }
    let col = if bi == DESERT {
        Color::rgb(148, 136, 92)
    } else if bi == SWAMP {
        pal.cypress[0]
    } else if roll(gx, gy, 54) < 0.5 {
        pal.leaf[0]
    } else {
        pal.canopy[1]
    };
    let size = 0.75 + 0.55 * roll(gx, gy, 55);
    foliage::bush(b, lx, ly, h - 1.0, size, 6.0 * roll(gx, gy, 56), tinted(col, 0.85 + 0.25 * roll(gx, gy, 57)), (gx.wrapping_mul(7).wrapping_add(gy.wrapping_mul(11))) as u32);
}

// Is (x, y) within `gap` of the ground the towns' dressing covers (Chunk::keep)?
pub fn on_kept(keep: &[[f64; 6]], x: f64, y: f64, gap: f64) -> bool {
    for i in 0..keep.len() {
        let k = keep[i];
        let dx = x - k[0];
        let dy = y - k[1];
        if (dx * k[2] + dy * k[3]).abs() < k[4] + gap && (dy * k[2] - dx * k[3]).abs() < k[5] + gap {
            return true;
        }
    }
    false
}

// The bushes of the richer look, after the towns' dressing so that they keep off it: `empty` lists the cells add_scatter left empty.
pub fn add_bushes(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], obs: &[Obstacle], keep: &[[f64; 6]], empty: &[(i32, i32)], cx: i32, cy: i32, forest: bool, wood: &mut Grove) {
    for i in 0..empty.len() {
        add_bush(b, ctx, pal, hn, obs, keep, empty[i].0, empty[i].1, (cx as f64) * 1000.0, (cy as f64) * 1000.0, forest, wood);
    }
    b.mat = MAT_PLAIN;
}

// The undergrowth of a wood, in thickets with open floor between them, and here and there a fallen trunk. Nothing collides with either; a car flattens the plants (brush.rs).
pub fn add_undergrowth(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], obs: &[Obstacle], keep: &[[f64; 6]], cx: i32, cy: i32, wood: &mut Grove) {
    let ox = (cx as f64) * 1000.0;
    let oy = (cy as f64) * 1000.0;
    for jj in 0..8 {
        for ii in 0..8 {
            let gx = cx * 8 + ii;
            let gy = cy * 8 + jj;
            let x = ((gx as f64) + 0.1 + 0.8 * roll(gx, gy, 121)) * 125.0;
            let y = ((gy as f64) + 0.1 + 0.8 * roll(gx, gy, 122)) * 125.0;
            let thick = smooth(((vnoise2(x / 640.0, y / 640.0, 95) - 0.44) / 0.24).max(0.0).min(1.0));
            if roll(gx, gy, 120) >= 0.03 + 0.34 * thick * (1.0 - 0.3 * grove::high_wood(x, y)) {
                continue;
            }
            if roll(gx, gy, 123) < clearings::open(&ctx.seed, x, y) {
                continue;
            }
            let bi = spot_biome(&ctx.seed, x, y);
            if bi == DESERT || !clear_of_trunks(obs, x, y, x, y, 28.0) {
                continue;
            }
            if let Some(h) = clear_spot(ctx, hn, obs, keep, x, y, ox, oy) {
                wood.add_under(grove::undergrowth(pal, bi == SWAMP, x, y, x - ox, y - oy, h - 1.0, gx, gy));
            }
        }
    }
    for n in 0..3 {
        let q = 125 + n * 9;
        if roll(cx, cy, q) >= 0.34 {
            continue;
        }
        let long = 230.0 + 420.0 * roll(cx, cy, q + 1);
        let a = (6.2831853 * roll(cx, cy, q + 2)) as f32;
        let (ux, uy) = (cos(a) as f64, sin(a) as f64);
        // both ends in the chunk, whose ground is all that is known here
        let (sx, sy) = (long * ux.abs() * 0.5 + 20.0, long * uy.abs() * 0.5 + 20.0);
        let mx = ox + sx + (1000.0 - 2.0 * sx) * roll(cx, cy, q + 3);
        let my = oy + sy + (1000.0 - 2.0 * sy) * roll(cx, cy, q + 4);
        let (x0, y0) = (mx - ux * long * 0.5, my - uy * long * 0.5);
        let (x1, y1) = (mx + ux * long * 0.5, my + uy * long * 0.5);
        if spot_biome(&ctx.seed, mx, my) == DESERT || clearings::open(&ctx.seed, mx, my) > 0.2 || !clear_of_trunks(obs, x0, y0, x1, y1, 20.0) {
            continue;
        }
        let ends = (clear_spot(ctx, hn, obs, keep, x0, y0, ox, oy), clear_spot(ctx, hn, obs, keep, mx, my, ox, oy), clear_spot(ctx, hn, obs, keep, x1, y1, ox, oy));
        if let (Some(h0), Some(hm), Some(h1)) = ends {
            let r = 7.0 + 5.0 * roll(cx, cy, q + 5);
            // it lies on the highest of the three
            let up = (hm - (h0 + h1) * 0.5).max(0.0) + r * 0.7;
            let p = pt(x0 - ox, h0 + up, y0 - oy);
            let e = pt(x1 - ox, h1 + up - r * 0.3, y1 - oy);
            let col = foliage::mixed(Color::rgb(112, 100, 84), Color::rgb(92, 104, 62), 0.65 * roll(cx, cy, q + 6));
            b.mat = MAT_BARK;
            link(b, p, e, r as f32, (r * 0.45) as f32, col);
            for k in 0..7 {
                let t = 0.30 + 0.09 * (k as f32) + 0.05 * (roll(cx + k, cy, q + 7) as f32);
                let at = p.lerp(e, t);
                let side = if k % 2 == 0 { 1.0 } else { -1.0 };
                let rise = 0.15 + 0.9 * (roll(cx, cy + k, q + 7) as f32);
                let l = (0.35 + 0.55 * (roll(cx + k, cy + k, q + 8) as f32)) * (1.2 - t);
                let d = Vec3::new(-(uy as f32) * side + 0.5 * (ux as f32), rise, (ux as f32) * side + 0.5 * (uy as f32)).normalized();
                link(b, at, at + d * l, 1.6, 0.5, col);
            }
        }
    }
    b.mat = MAT_PLAIN;
}

// Is the line from (x0, y0) to (x1, y1) farther than `gap` from every trunk and rock?
fn clear_of_trunks(obs: &[Obstacle], x0: f64, y0: f64, x1: f64, y1: f64, gap: f64) -> bool {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let long = (dx * dx + dy * dy).max(1.0);
    for i in 0..obs.len() {
        let o = &obs[i];
        if o.kind == KIND_TRUNK || o.kind == KIND_ROCK {
            let t = (((o.x - x0) * dx + (o.y - y0) * dy) / long).max(0.0).min(1.0);
            let (ex, ey) = (x0 + dx * t - o.x, y0 + dy * t - o.y);
            if (ex * ex + ey * ey).sqrt() < o.hu + gap {
                return false;
            }
        }
    }
    true
}

// The two numbers the shape of a placed thing is hashed from, as a generated one's is from its cell: its place to the nearest unit,
// kept small.
pub fn placed_cell(x: f64, y: f64) -> (i32, i32) {
    (((js_round(x) as i64) % 100003) as i32, ((js_round(y) as i64) % 100003) as i32)
}

// A placed tree (not a cactus): the shape the hash of its place gives, in the kind the file asks for, `size` times as big. Returns
// the style, whether it is a cypress, its height as drawn and the two numbers of placed_cell. `height_scale` is its chunk's (a forest
// is taller).
pub fn placed_tree(variant: u8, x: f64, y: f64, height_scale: f64, size: f64) -> (TreeStyle, bool, f64, i32, i32) {
    let swamp = variant == edits::TREE_CYPRESS;
    let kind = if swamp { edits::TREE_LEAFY as i32 } else { variant as i32 };
    let mut ts = tree_style_of(x, y, height_scale, kind);
    ts.height *= size;
    ts.trunk_h *= size;
    ts.trunk_r *= size;
    ts.canopy_r *= size;
    ts.layer_h *= size;
    for i in 0..3 {
        ts.layer_r[i] *= size;
        ts.layer_z[i] *= size;
    }
    for i in 0..4 {
        for k in 0..4 {
            ts.blobs[i][k] *= size;
        }
    }
    let th = if swamp { ts.height * 1.15 } else { ts.height };
    let (gx, gy) = placed_cell(x, y);
    (ts, swamp, th, gx, gy)
}

// One tree with its foot at (x, y), (lx, ly) in the chunk, on ground of height h: with its trunk for the walkers (`detail`), or the far
// variant. `swamp`: a cypress; `kind`: its species as a branching tree (grove.rs); `th`: its height as drawn; (gx, gy): what its shape is hashed from.
fn draw_tree(b: &mut Batch, pal: &Pal, obs: &mut Vec<Obstacle>, wood: &mut Grove, lx: f64, ly: f64, h: f64, x: f64, y: f64, ts: &TreeStyle, swamp: bool, kind: usize, th: f64, gx: i32, gy: i32, detail: bool) {
    if pal.forest {
        let t = grove::tree(pal, ts, kind, th, lx, ly, h, gx, gy);
        if detail {
            obs.push(grove::obstacle(&t, x, y));
        }
        wood.add(t);
        return;
    }
    if !detail {
        let col = far_colour(pal, ts.kind, swamp, ts.tint);
        if ts.kind == PINE && !swamp {
            far_pine(b, lx, ly, h, th, (ts.canopy_r / ts.height).min(0.6) * th, col);
        } else {
            let trunk_col = if swamp { pal.cypress_trunk } else { pal.trunk };
            far_broadleaf(b, lx, ly, h, th, 0.4 * th, col, ts.trunk_r, trunk_col);
        }
        return;
    }
    let trunk_col = if swamp { pal.cypress_trunk } else { pal.trunk };
    // the richer look draws the same tree with more shape (foliage.rs); its envelope and obstacle are the plain tree's
    if !pal.rich {
        b.mat = MAT_BARK;
        prism(b, lx, ly, h - 4.0, ts.trunk_r, ts.trunk_h * 1.15 + 4.0, 4, false, trunk_col);
        b.mat = MAT_FOLIAGE;
    }
    let mut tree = Obstacle::circle(KIND_TRUNK, x, y, ts.trunk_r, h - 4.0, h + ts.trunk_h * 1.15);
    if ts.kind == PINE && !swamp {
        if pal.rich {
            foliage::pine(b, pal, lx, ly, h, ts, gx, gy);
        } else {
            for i in 0..3 {
                let c = tinted(pal.canopy[i], ts.tint);
                cone(b, lx, ly, h + ts.layer_z[i], ts.layer_r[i], ts.layer_h * 1.1, 6, c);
            }
        }
        tree.crown_r = ts.layer_r[0];
        tree.crown_z0 = h + ts.layer_z[0];
        tree.crown_top = h + ts.layer_z[2] + ts.layer_h * 1.1;
    } else {
        let mut reach: f64 = 0.0;
        let mut lo: f64 = 1.0e9;
        let mut hi: f64 = -1.0e9;
        let mut blobs = [[0.0f64; 5]; 4];
        for i in 0..4 {
            let bl = if ts.kind == PINE { scaled_blob(i, th / 116.0) } else { ts.blobs[i] };
            let tone = if bl[4] > 0.5 { 1 } else { 0 };
            let base_col = if swamp {
                pal.cypress[tone]
            } else if ts.kind == AUTUMN {
                pal.autumn[tone]
            } else {
                pal.leaf[tone]
            };
            let k = th / ts.height;
            blobs[i] = bl;
            if !pal.rich {
                blob(b, lx + bl[0], ly + bl[1], h + bl[2] * k, bl[3] * k, bl[3] * k * 0.85, bl[3] * k, 5, (gx * 31 + gy * 17 + (i as i32)) as u32, tinted(base_col, ts.tint));
            }
            reach = reach.max((bl[0] * bl[0] + bl[1] * bl[1]).sqrt() + bl[3] * k);
            lo = lo.min(bl[2] * k - bl[3] * k * 0.7);
            hi = hi.max(bl[2] * k + bl[3] * k * 0.85);
        }
        if pal.rich {
            foliage::broadleaf(b, pal, lx, ly, h, ts, &blobs, swamp, th, gx, gy);
        }
        tree.crown_r = reach;
        tree.crown_z0 = h + lo;
        tree.crown_top = h + hi;
    }
    obs.push(tree);
}

// The arms of a saguaro `ch` high: none on a young one, else up to three by the hash of its cell.
fn cactus_arms(gx: i32, gy: i32, ch: f64) -> i32 {
    let r = roll(gx, gy, 81);
    if ch < 90.0 || r < 0.2 {
        0
    } else if r < 0.6 {
        1
    } else if r < 0.88 {
        2
    } else {
        3
    }
}

// A saguaro `ch` high and `s` times as thick as a generated one; the hash of (gx, gy) shapes its arms.
fn draw_cactus(b: &mut Batch, pal: &Pal, obs: &mut Vec<Obstacle>, lx: f64, ly: f64, h: f64, x: f64, y: f64, ch: f64, s: f64, gx: i32, gy: i32, detail: bool) {
    prism(b, lx, ly, h - 3.0, 9.0 * s, ch, 5, true, pal.saguaro);
    if detail {
        let turn = 6.283 * roll(gx, gy, 82);
        for k in 0..cactus_arms(gx, gy, ch) {
            // round the trunk by a third of a turn and a bit, each from its own height; a short stub joins it to the trunk
            let a = (turn + (k as f64) * (1.9 + 0.5 * roll(gx, gy, 83))) as f32;
            let (dx, dy) = ((cos(a) as f64) * s, (sin(a) as f64) * s);
            let from = h + ch * (0.25 + 0.2 * roll(gx, gy, 84 + k));
            let long = ch * (0.2 + 0.2 * roll(gx, gy, 87 + k));
            prism(b, lx + 10.0 * dx, ly + 10.0 * dy, from, 4.5 * s, 9.0 * s, 4, true, pal.saguaro);
            prism(b, lx + 16.5 * dx, ly + 16.5 * dy, from, 5.5 * s, long, 4, true, pal.saguaro);
        }
        obs.push(Obstacle::circle(KIND_TRUNK, x, y, 9.0 * s, h - 3.0, h + ch));
    }
}

// A rock of radius r.
fn draw_rock(b: &mut Batch, pal: &Pal, hn: &[f32; 121], obs: &mut Vec<Obstacle>, lx: f64, ly: f64, h: f64, x: f64, y: f64, r: f64, gx: i32, gy: i32, detail: bool) {
    let sq = 0.65 + 0.3 * roll(gx, gy, 25);
    let shade = 0.85 + 0.25 * roll(gx, gy, 26);
    b.mat = MAT_ROCK;
    if !detail {
        cone(b, lx, ly, h, r * 1.15, r * (0.1 + sq), 4, tinted(pal.rock, shade));
        return;
    }
    let rz = r * (0.8 + 0.3 * roll(gx, gy, 27));
    let seed = (gx * 13 + gy * 7) as u32;
    if pal.rich {
        boulder(b, lx, ly, h + r * 0.1, r, r * sq, rz, seed, tinted(pal.rock, shade * 0.86));
        // a piece or two that broke off it: too small to stop anybody
        for k in 0..2u32 {
            let s = r * (0.17 + 0.09 * jit(seed ^ 41, k));
            let a = (jit(seed ^ 43, k) * 3.14159) as f32;
            let (px, py) = (lx + (cos(a) as f64) * (r + s), ly + (sin(a) as f64) * (rz + s));
            let ph = surf(hn, px, py);
            boulder(b, px, py, ph + s * 0.1, s, s * 0.7, s * 0.8, seed.wrapping_add(7 + k), tinted(pal.rock, shade * 0.80));
        }
    } else {
        blob(b, lx, ly, h + r * 0.1, r, r * sq, rz, 6, seed, tinted(pal.rock, shade));
    }
    obs.push(Obstacle::circle(KIND_ROCK, x, y, r * 0.9, h, h + r * 0.1 + r * sq));
}

// The boulders of the rapids and below the falls (Seed::flow): in white water, the more the whiter, off ledges and roads.
pub fn add_boulders(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], wn: &[f32; 121], falls: &Vec<crate::falls::Brink>, obs: &mut Vec<Obstacle>, cx: i32, cy: i32, detail: bool) {
    let mat = b.mat;
    for (lx, ly, r, k) in crate::falls::bank_rocks(falls) {
        let (x, y) = ((cx as f64) * 1000.0 + lx, (cy as f64) * 1000.0 + ly);
        draw_rock(b, pal, hn, obs, lx, ly, surf(hn, lx, ly) - r * 0.22, x, y, r, k, k * 7 + 3, detail);
    }
    for j in 0..10 {
        for i in 0..10 {
            let (gx, gy) = (cx * 10 + i, cy * 10 + j);
            let (lx, ly) = (((i as f64) + 0.15 + 0.7 * roll(gx, gy, 131)) * 100.0, ((j as f64) + 0.15 + 0.7 * roll(gx, gy, 132)) * 100.0);
            let (x, y) = ((cx as f64) * 1000.0 + lx, (cy as f64) * 1000.0 + ly);
            let h = surf(hn, lx, ly);
            let deep = surf(wn, lx, ly) - h;
            if deep < 3.0 || !crate::falls::clear(falls, lx, ly) {
                continue;
            }
            let white = ctx.fresh.flow(x, y).white;
            if ctx.road_near(x, y) < ROAD_HALF + 170.0 {
                continue;
            }
            if deep >= 8.0 && white >= 0.12 && roll(gx, gy, 133) <= 0.06 + 0.30 * white {
                let r = 30.0 + 38.0 * roll(gx, gy, 134) * roll(gx, gy, 135);
                draw_rock(b, pal, hn, obs, lx, ly, h, x, y, r, gx, gy, detail);
            } else if deep < 38.0 && white >= 0.02 && roll(gx, gy, 133) <= 0.04 {
                // smaller mossy stream stones in gentle flowing reaches and shallow bars
                let r = 14.0 + 14.0 * roll(gx, gy, 134);
                draw_rock(b, pal, hn, obs, lx, ly, h - r * 0.18, x, y, r, gx, gy, detail);
            }
        }
    }
    b.mat = mat;
}

// How much taller than usual the trees of a chunk are: a forest's are.
pub fn height_scale(seed: &Seed, lakes: &Lakes, cx: i32, cy: i32) -> f64 {
    let mut lobes = Lobes::new();
    if zone_for_chunk(seed, lakes, &mut lobes, cx, cy) == ZONE_FOREST { 1.45 } else { 1.0 }
}

// A tree or a rock as a line of an edit file places it, in the chunk (cx, cy) it stands in, drawn as the generated ones are (the
// pointer's ghost is drawn by this too). `hs`: height_scale. The branching trees go into `wood` instead.
pub fn draw_placed(b: &mut Batch, pal: &Pal, hn: &[f32; 121], obs: &mut Vec<Obstacle>, p: &Place, cx: i32, cy: i32, detail: bool, hs: f64, wood: &mut Grove) {
    let lx = p.x - (cx as f64) * 1000.0;
    let ly = p.y - (cy as f64) * 1000.0;
    let h = surf(hn, lx, ly);
    let (gx, gy) = placed_cell(p.x, p.y);
    b.mat = MAT_PLAIN;
    if p.kind == edits::ROCK {
        draw_rock(b, pal, hn, obs, lx, ly, h, p.x, p.y, (18.0 + 40.0 * roll(gx, gy, 24)) * p.size, gx, gy, detail);
    } else if p.variant == edits::TREE_CACTUS {
        draw_cactus(b, pal, obs, lx, ly, h, p.x, p.y, cactus_height(gx, gy) * p.size, p.size, gx, gy, detail);
    } else {
        let (ts, swamp, _, gx, gy) = placed_tree(p.variant, p.x, p.y, hs, p.size);
        let kind = grove::placed_species(p.variant, p.x, p.y);
        let ts = grove::raised(pal, ts, p.x, p.y, hs, kind);
        let th = if swamp { ts.height * 1.15 } else { ts.height };
        draw_tree(b, pal, obs, wood, lx, ly, h, p.x, p.y, &ts, swamp, kind, th, gx, gy, detail);
        if detail {
            let n = obs.len();
            obs[n - 1].grown = 1 + p.variant;
            obs[n - 1].size = p.size;
        }
    }
}

// The trees and rocks an edit file places in this chunk. No rule keeps them off anything.
fn add_placed(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], obs: &mut Vec<Obstacle>, cx: i32, cy: i32, detail: bool, hs: f64, wood: &mut Grove) {
    let mat = b.mat;
    for k in 0..ctx.edits.places.len() {
        let p: Place = ctx.edits.places[k];
        if (p.kind != edits::TREE && p.kind != edits::ROCK) || chunk_of(p.x) != cx || chunk_of(p.y) != cy {
            continue;
        }
        draw_placed(b, pal, hn, obs, &p, cx, cy, detail, hs, wood);
    }
    b.mat = mat;
}

pub fn add_scatter(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], obs: &mut Vec<Obstacle>, cx: i32, cy: i32, detail: bool, empty: &mut Vec<(i32, i32)>, wood: &mut Grove) {
    let ox = (cx as f64) * 1000.0;
    let oy = (cy as f64) * 1000.0;
    let hs = height_scale(&ctx.seed, &ctx.lakes, cx, cy);
    let forest = hs > 1.0;
    for jj in 0..5 {
        for ii in 0..5 {
            let gx = cx * 5 + ii;
            let gy = cy * 5 + jj;
            let rt = roll(gx, gy, 21);
            let (x, y) = spot_of(gx, gy);
            let bi = spot_biome(&ctx.seed, x, y);
            let tree_p = grove::chance(pal, forest, bi, x, y);
            let mut rock_p = 0.05;
            let cactus_p = cactus_chance(bi, x, y);
            if bi == DESERT {
                rock_p = 0.09;
            } else if bi == SWAMP {
                rock_p = 0.02;
            }
            let is_tree = grows(&ctx.seed, forest, rt, tree_p, x, y);
            let is_cactus = !is_tree && cactus_p > 0.0 && rt < tree_p + cactus_p;
            let is_rock = !is_tree && !is_cactus && rt > 1.0 - rock_p && rt > 1.0 - rock_p * clearings::rocks(&ctx.seed, x, y);
            // (no tree under a power line, but a bush may grow where one would stand)
            let felled = is_tree && ctx.in_swath(x, y);
            if felled || !is_tree && !is_cactus && !is_rock {
                if detail && pal.rich {
                    empty.push((gx, gy));
                }
                continue;
            }
            if !may_stand(ctx.road_near(x, y), ctx.on_pad(x, y), ctx.air_clear(x, y, grove::air_room(pal))) {
                continue;
            }
            let lx = x - ox;
            let ly = y - oy;
            let h = surf(hn, lx, ly);
            // whether a thing stands there is judged by the seed's mesh, so that a placed house's bank moves what is near it up or down
            // and takes nothing (the distant trees are judged by the seed's ground too)
            let by = if ctx.hpads.len() == 0 { h } else { surf(&ctx.seed_hn, lx, ly) };
            if too_wet(by) || ctx.by_fresh_water(x, y) {
                continue;
            }
            if ctx.seed.island > 0 && !is_rock && worldgen::island::coast_dist(&ctx.seed, x, y) < worldgen::island::BEACH * 0.75 {
                continue;
            }
            // the mountain layer's tree line
            if ctx.seed.relief && !is_rock {
                if roll(gx, gy, 28) >= tree_line(by, steep_at(if ctx.hpads.len() == 0 { hn } else { &ctx.seed_hn }, lx, ly)) {
                    continue;
                }
            }
            // an edit file's removals: last, so that a cell emptied by one holds nothing else either (no bush)
            if ctx.edits.gone(if is_rock { edits::ROCK } else { edits::TREE }, x, y) {
                continue;
            }
            b.mat = MAT_PLAIN;
            if is_tree {
                let kind = if pal.forest { grove::species(&ctx.seed, forest, bi, lakes_depth(&ctx.lakes, x, y), x, y) } else { 0 };
                let ts = grove::lowered(pal, grove::style(pal, x, y, hs, kind), &ctx.air, x, y);
                let swamp = bi == SWAMP;
                let th = if swamp { ts.height * 1.15 } else { ts.height };
                draw_tree(b, pal, obs, wood, lx, ly, h, x, y, &ts, swamp, kind, th, gx, gy, detail);
            } else if is_cactus {
                draw_cactus(b, pal, obs, lx, ly, h, x, y, cactus_height(gx, gy), 1.0, gx, gy, detail);
            } else {
                draw_rock(b, pal, hn, obs, lx, ly, h, x, y, 18.0 + 40.0 * roll(gx, gy, 24), gx, gy, detail);
            }
        }
    }
    if ctx.edits.places.len() > 0 {
        add_placed(b, ctx, pal, hn, obs, cx, cy, detail, hs, wood);
    }
}
