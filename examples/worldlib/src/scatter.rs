// scatter - trees (pine, leafy, autumn; swamp cypress; desert saguaro) and rocks, placed on a 200-unit tile grid with integer
// hashes: every tile may hold one thing. Kept off roads, lot pads and water.

use fang::batch::Batch;
use fang::color::Color;
use worldgen::biome::{DESERT, SWAMP};
use worldgen::hash::roll;
use worldgen::terrain::{pad_distance, Ctx};
use worldgen::trees::{tree_style, AUTUMN, LEAFY_BLOBS, PINE};
use worldgen::zones::{spot_biome, zone_for_chunk, Lobes, ZONE_FOREST};

use crate::chunk::{surf, WATER_Y};
use crate::gfx::Pal;
use crate::shapes::{blob, cone, prism};

fn scaled_blob(i: usize, k: f64) -> [f64; 5] {
    [LEAFY_BLOBS[i][0] * k, LEAFY_BLOBS[i][1] * k, LEAFY_BLOBS[i][2] * k, LEAFY_BLOBS[i][3] * k, LEAFY_BLOBS[i][4]]
}

fn tinted(c: Color, t: f64) -> Color {
    c.scaled(t as f32)
}

pub fn add_scatter(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], cx: i32, cy: i32) {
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
            let x = ((gx as f64) + 0.15 + 0.7 * roll(gx, gy, 22)) * 200.0;
            let y = ((gy as f64) + 0.15 + 0.7 * roll(gx, gy, 23)) * 200.0;
            let bi = spot_biome(&ctx.seed, x, y);
            let mut tree_p = if forest { 0.5 } else { 0.2 };
            let mut rock_p = 0.05;
            let mut cactus_p = 0.0;
            if bi == DESERT {
                tree_p = 0.0;
                cactus_p = 0.07;
                rock_p = 0.09;
            } else if bi == SWAMP {
                tree_p = if forest { 0.4 } else { 0.28 };
                rock_p = 0.02;
            }
            let is_tree = rt < tree_p;
            let is_cactus = !is_tree && rt < tree_p + cactus_p;
            let is_rock = !is_tree && !is_cactus && rt > 1.0 - rock_p;
            if !is_tree && !is_cactus && !is_rock {
                continue;
            }
            if ctx.road_near(x, y) < 250.0 {
                continue;
            }
            let mut on_pad = false;
            for k in 0..ctx.npads {
                if pad_distance(&ctx.pads[k], x, y) < 1.0 {
                    on_pad = true;
                }
            }
            if on_pad {
                continue;
            }
            let lx = x - ox;
            let ly = y - oy;
            let h = surf(hn, lx, ly);
            if h < WATER_Y + 5.0 {
                continue;
            }
            let seed_h = roll(gx, gy, 24);
            if is_tree {
                let ts = tree_style(x, y, hs);
                let swamp = bi == SWAMP;
                let trunk_col = if swamp { pal.cypress_trunk } else { pal.trunk };
                let th = if swamp { ts.height * 1.15 } else { ts.height };
                prism(b, lx, ly, h - 4.0, ts.trunk_r, ts.trunk_h * 1.15 + 4.0, 4, false, trunk_col);
                if ts.kind == PINE && !swamp {
                    for i in 0..3 {
                        let c = tinted(pal.canopy[i], ts.tint);
                        cone(b, lx, ly, h + ts.layer_z[i], ts.layer_r[i], ts.layer_h * 1.1, 6, c);
                    }
                } else {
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
                    }
                }
            } else if is_cactus {
                let ch = 70.0 + 70.0 * seed_h;
                prism(b, lx, ly, h - 3.0, 9.0, ch, 5, true, pal.saguaro);
                prism(b, lx + 16.0, ly + 4.0, h + ch * 0.35, 5.5, ch * 0.4, 4, true, pal.saguaro);
            } else {
                let r = 18.0 + 40.0 * seed_h;
                let sq = 0.65 + 0.3 * roll(gx, gy, 25);
                let shade = 0.85 + 0.25 * roll(gx, gy, 26);
                blob(b, lx, ly, h + r * 0.1, r, r * sq, r * (0.8 + 0.3 * roll(gx, gy, 27)), 6, (gx * 13 + gy * 7) as u32, tinted(pal.rock, shade));
            }
        }
    }
}
