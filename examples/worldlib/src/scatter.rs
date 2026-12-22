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

use fang::batch::Batch;
use fang::color::Color;
use worldgen::biome::{DESERT, SWAMP};
use worldgen::hash::roll;
use worldgen::noise::smooth;
use worldgen::terrain::Ctx;
use worldgen::trees::{tree_style, AUTUMN, LEAFY_BLOBS, PINE};
use worldgen::zones::{spot_biome, zone_for_chunk, Lobes, ZONE_FOREST};

use crate::chunk::{surf, WATER_Y};
use crate::gfx::Pal;
use crate::obstacle::{Obstacle, KIND_ROCK, KIND_TRUNK};
use crate::shapes::{blob, cone, prism};

fn scaled_blob(i: usize, k: f64) -> [f64; 5] {
    [LEAFY_BLOBS[i][0] * k, LEAFY_BLOBS[i][1] * k, LEAFY_BLOBS[i][2] * k, LEAFY_BLOBS[i][3] * k, LEAFY_BLOBS[i][4]]
}

fn tinted(c: Color, t: f64) -> Color {
    c.scaled(t as f32)
}

pub const AIR_CLEAR: f64 = 500.0; // no tree or rock this close (15 m) to a runway, an apron or a track (the distant forest keeps it too: farforest.rs)

pub const ROAD_CLEAR: f64 = 250.0; // nothing closer than this to a road's centre line (the distance as Ctx::road_near gives it)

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

// The share of the spots that hold a saguaro (the desert's, which has no trees): a cell's roll 21 is below this.
pub fn cactus_chance(bi: i32) -> f64 {
    if bi == DESERT {
        return 0.07;
    }
    0.0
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
    cone(b, lx, ly, h + 0.12 * height, radius * 0.9, 0.60 * height, 5, col.scaled(214.0 / 255.0));
    cone(b, lx, ly, h + 0.45 * height, radius * 0.6, 0.52 * height, 5, col);
}

// A broadleaf tree of the far variant: a double pyramid of five sides (from 0.30 of the height to the top, widest at 0.62) on a trunk.
fn far_broadleaf(b: &mut Batch, lx: f64, ly: f64, h: f64, height: f64, radius: f64, col: Color, trunk_r: f64, trunk_col: Color) {
    prism(b, lx, ly, h - 4.0, trunk_r, 0.38 * height + 4.0, 3, false, trunk_col);
    cone(b, lx, ly, h + 0.62 * height, radius * 1.1, 0.38 * height, 5, col);
    cone(b, lx, ly, h + 0.62 * height, radius * 1.1, -0.32 * height, 5, col);
}

pub fn add_scatter(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], obs: &mut Vec<Obstacle>, cx: i32, cy: i32, detail: bool) {
    let ox = (cx as f64) * 1000.0;
    let oy = (cy as f64) * 1000.0;
    let mut lobes = Lobes::new();
    let forest = zone_for_chunk(&ctx.seed, &ctx.lakes, &mut lobes, cx, cy) == ZONE_FOREST;
    let hs = if forest { 1.45 } else { 1.0 };
    for jj in 0..5 {
        for ii in 0..5 {
            let gx = cx * 5 + ii;
            let gy = cy * 5 + jj;
            let rt = roll(gx, gy, 21);
            let (x, y) = spot_of(gx, gy);
            let bi = spot_biome(&ctx.seed, x, y);
            let tree_p = tree_chance(forest, bi);
            let mut rock_p = 0.05;
            let cactus_p = cactus_chance(bi);
            if bi == DESERT {
                rock_p = 0.09;
            } else if bi == SWAMP {
                rock_p = 0.02;
            }
            let is_tree = rt < tree_p;
            let is_cactus = !is_tree && rt < tree_p + cactus_p;
            let is_rock = !is_tree && !is_cactus && rt > 1.0 - rock_p;
            if !is_tree && !is_cactus && !is_rock {
                continue;
            }
            if !may_stand(ctx.road_near(x, y), ctx.on_pad(x, y), ctx.air_clear(x, y, AIR_CLEAR)) {
                continue;
            }
            let lx = x - ox;
            let ly = y - oy;
            let h = surf(hn, lx, ly);
            if too_wet(h) {
                continue;
            }
            // the mountain layer's tree line
            if ctx.seed.relief && !is_rock {
                if roll(gx, gy, 28) >= tree_line(h, steep_at(hn, lx, ly)) {
                    continue;
                }
            }
            let seed_h = roll(gx, gy, 24);
            if !detail {
                if is_tree {
                    let ts = tree_style(x, y, hs);
                    let swamp = bi == SWAMP;
                    let th = if swamp { ts.height * 1.15 } else { ts.height };
                    let col = far_colour(pal, ts.kind, swamp, ts.tint);
                    if ts.kind == PINE && !swamp {
                        far_pine(b, lx, ly, h, th, (ts.canopy_r / ts.height).min(0.6) * th, col);
                    } else {
                        let trunk_col = if swamp { pal.cypress_trunk } else { pal.trunk };
                        far_broadleaf(b, lx, ly, h, th, 0.4 * th, col, ts.trunk_r, trunk_col);
                    }
                } else if is_cactus {
                    let ch = cactus_height(gx, gy);
                    prism(b, lx, ly, h - 3.0, 9.0, ch, 5, true, pal.saguaro);
                } else {
                    let r = 18.0 + 40.0 * seed_h;
                    let sq = 0.65 + 0.3 * roll(gx, gy, 25);
                    let shade = 0.85 + 0.25 * roll(gx, gy, 26);
                    cone(b, lx, ly, h, r * 1.15, r * (0.1 + sq), 4, tinted(pal.rock, shade));
                }
                continue;
            }
            if is_tree {
                let ts = tree_style(x, y, hs);
                let swamp = bi == SWAMP;
                let trunk_col = if swamp { pal.cypress_trunk } else { pal.trunk };
                let th = if swamp { ts.height * 1.15 } else { ts.height };
                prism(b, lx, ly, h - 4.0, ts.trunk_r, ts.trunk_h * 1.15 + 4.0, 4, false, trunk_col);
                let mut tree = Obstacle::circle(KIND_TRUNK, x, y, ts.trunk_r, h - 4.0, h + ts.trunk_h * 1.15);
                if ts.kind == PINE && !swamp {
                    for i in 0..3 {
                        let c = tinted(pal.canopy[i], ts.tint);
                        cone(b, lx, ly, h + ts.layer_z[i], ts.layer_r[i], ts.layer_h * 1.1, 6, c);
                    }
                    tree.crown_r = ts.layer_r[0];
                    tree.crown_z0 = h + ts.layer_z[0];
                    tree.crown_top = h + ts.layer_z[2] + ts.layer_h * 1.1;
                } else {
                    let mut reach: f64 = 0.0;
                    let mut lo: f64 = 1.0e9;
                    let mut hi: f64 = -1.0e9;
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
                        blob(b, lx + bl[0], ly + bl[1], h + bl[2] * k, bl[3] * k, bl[3] * k * 0.85, bl[3] * k, 5, (gx * 31 + gy * 17 + (i as i32)) as u32, tinted(base_col, ts.tint));
                        reach = reach.max((bl[0] * bl[0] + bl[1] * bl[1]).sqrt() + bl[3] * k);
                        lo = lo.min(bl[2] * k - bl[3] * k * 0.7);
                        hi = hi.max(bl[2] * k + bl[3] * k * 0.85);
                    }
                    tree.crown_r = reach;
                    tree.crown_z0 = h + lo;
                    tree.crown_top = h + hi;
                }
                obs.push(tree);
            } else if is_cactus {
                let ch = cactus_height(gx, gy);
                prism(b, lx, ly, h - 3.0, 9.0, ch, 5, true, pal.saguaro);
                prism(b, lx + 16.0, ly + 4.0, h + ch * 0.35, 5.5, ch * 0.4, 4, true, pal.saguaro);
                obs.push(Obstacle::circle(KIND_TRUNK, x, y, 9.0, h - 3.0, h + ch));
            } else {
                let r = 18.0 + 40.0 * seed_h;
                let sq = 0.65 + 0.3 * roll(gx, gy, 25);
                let shade = 0.85 + 0.25 * roll(gx, gy, 26);
                blob(b, lx, ly, h + r * 0.1, r, r * sq, r * (0.8 + 0.3 * roll(gx, gy, 27)), 6, (gx * 13 + gy * 7) as u32, tinted(pal.rock, shade));
                obs.push(Obstacle::circle(KIND_ROCK, x, y, r * 0.9, h, h + r * 0.1 + r * sq));
            }
        }
    }
}
