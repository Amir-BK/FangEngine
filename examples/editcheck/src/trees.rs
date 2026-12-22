// Trees, rocks, bushes and the distant stand-ins: each edit against the unedited chunk.

use worldgen::biome::field_weights;
use worldgen::colour::Look;
use worldgen::edits;
use worldlib::chunk::Chunk;
use worldlib::farforest::{build_tile, TreeInst, SPAN_GU, TILE_GU};
use worldlib::farmap::FarBaker;
use worldlib::groundcover;
use worldlib::obstacle::KIND_TRUNK;
use worldlib::world::World;

use crate::same::{self, differ, equal, Print};
use crate::things::{self, Chunks, Thing};
use crate::Tally;

// The first thing of `kind` near the start town that has no other of its kind within 30, away from its chunk's edges.
pub fn lone(chunks: &mut Chunks, w: &mut World, look: &Look, kind: u8) -> Option<Thing> {
    for ring in 0..13 {
        for dy in -ring..(ring + 1) {
            for dx in -ring..(ring + 1) {
                let (dx, dy): (i32, i32) = (dx, dy);
                if dx.abs() != ring && dy.abs() != ring {
                    continue;
                }
                let i = chunks.get(w, look, 1 + dx, -2 + dy);
                for k in 0..chunks.list[i].things.len() {
                    let t = chunks.list[i].things[k];
                    let lx = t.x - (chunks.list[i].cx as f64) * 1000.0;
                    let ly = t.y - (chunks.list[i].cy as f64) * 1000.0;
                    if t.kind == kind && lx > 60.0 && lx < 940.0 && ly > 60.0 && ly < 940.0 && chunks.within(w, look, kind, t.x, t.y, 30.0).len() == 1 {
                        return Some(t);
                    }
                }
            }
        }
    }
    None
}

pub fn line_of(word: &str, t: &Thing) -> String {
    format!("remove {} {} {}\n", word, t.x.round(), t.y.round())
}

// One tree or rock taken: its chunk loses that obstacle and some triangles and gains nothing, near and far.
fn taken(t: &mut Tally, w: &mut World, look: &Look, word: &str, thing: &Thing) {
    let (cx, cy) = (edits::chunk_of(thing.x), edits::chunk_of(thing.y));
    w.set_edits(edits::Edits::none());
    let near: Print = same::print(w, look, cx, cy, true);
    let far = same::print(w, look, cx, cy, false);
    same::edit(w, &line_of(word, thing));
    let near2 = same::print(w, look, cx, cy, true);
    let far2 = same::print(w, look, cx, cy, false);
    let (lost, new) = differ(&near.tris, &near2.tris);
    t.check(differ(&near.obs, &near2.obs) == (1, 0) && lost > 0 && new == 0, &format!("remove {}: the chunk loses one obstacle and {} triangles, gains nothing (no bush)", word, lost));
    t.check(near.props == near2.props && near.cars == near2.cars && near.keep == near2.keep && near.lamps == near2.lamps, &format!("remove {}: the dressing and the cars are the same", word));
    let (lost, new) = differ(&far.tris, &far2.tris);
    t.check(lost > 0 && new == 0 && far.obs == far2.obs, &format!("remove {}: the far variant loses it too ({} triangles)", word, lost));
}

// The places of the trunks of the 8 x 8 chunks of a tile, as built.
fn trunks(w: &mut World, look: &Look, tx: i32, ty: i32) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for cy in (ty * 8)..(ty * 8 + 8) {
        for cx in (tx * 8)..(tx * 8 + 8) {
            let c: Chunk = things::build(w, look, cx, cy, true);
            for o in c.obs.iter() {
                if o.kind == KIND_TRUNK && edits::chunk_of(o.x) == cx && edits::chunk_of(o.y) == cy {
                    out.push((o.x, o.y));
                }
            }
        }
    }
    out
}

fn stand_ins(w: &mut World, baker: &FarBaker, tx: i32, ty: i32, band: i32) -> Vec<(f64, f64, TreeInst)> {
    let seed = w.seed;
    let mut list = Vec::new();
    build_tile(&seed, &mut w.cache, &baker.front, &w.pal, tx, ty, band, w.organic, true, &mut list);
    let mut out = Vec::new();
    for i in 0..list.len() {
        let s = list[i];
        out.push(((tx as f64) * TILE_GU + (s.x as f64) / 65535.0 * SPAN_GU, (ty as f64) * TILE_GU + (s.z as f64) / 65535.0 * SPAN_GU, s));
    }
    out
}

fn has(list: &[(f64, f64, TreeInst)], x: f64, y: f64) -> bool {
    for i in 0..list.len() {
        if (list[i].0 - x).abs() < 1.0 && (list[i].1 - y).abs() < 1.0 {
            return true;
        }
    }
    false
}

// Trunks without a stand-in and stand-ins without a trunk.
fn unmatched(trunks: &[(f64, f64)], list: &[(f64, f64, TreeInst)]) -> (usize, usize) {
    let mut bare = 0;
    for i in 0..trunks.len() {
        if !has(list, trunks[i].0, trunks[i].1) {
            bare += 1;
        }
    }
    let mut extra = 0;
    for i in 0..list.len() {
        let mut found = false;
        for k in 0..trunks.len() {
            if (list[i].0 - trunks[k].0).abs() < 1.0 && (list[i].1 - trunks[k].1).abs() < 1.0 {
                found = true;
                break;
            }
        }
        if !found {
            extra += 1;
        }
    }
    (bare, extra)
}

// A tile with edits: band 0's stand-ins are the chunks' trunks, and the farther bands lose the removed and hold placed ones.
fn tile(t: &mut Tally, w: &mut World, look: &Look, baker: &FarBaker, tx: i32, ty: i32, name: &str) {
    w.set_edits(edits::Edits::none());
    let before = trunks(w, look, tx, ty);
    let plain = stand_ins(w, baker, tx, ty, 0);
    t.check(before.len() > 8 && unmatched(&before, &plain) == (0, 0), &format!("{} tile, unedited: band 0 is the chunks' {} trunks", name, before.len()));
    // every 9th tree taken (up to 12), and 12 placed on a grid
    let mut lines = String::new();
    let mut gone: Vec<(f64, f64)> = Vec::new();
    let mut i = 0;
    while i < before.len() && gone.len() < 12 {
        lines.push_str(&format!("remove tree {} {}\n", before[i].0.round(), before[i].1.round()));
        gone.push(before[i]);
        i += 9;
    }
    let kinds = ["pine", "leafy", "autumn", "cypress"];
    let mut put: Vec<(f64, f64)> = Vec::new();
    for k in 0..12 {
        let x = (tx as f64) * TILE_GU + 700.0 + 1900.0 * ((k % 4) as f64) + 13.0;
        let y = (ty as f64) * TILE_GU + 900.0 + 2600.0 * ((k / 4) as f64) + 17.0;
        let kind = if k == 11 { "cactus" } else { kinds[k % 4] };
        lines.push_str(&format!("place tree {} {} {} size {}\n", kind, x, y, if k % 2 == 0 { "1.5" } else { "0.8" }));
        put.push((x, y));
    }
    same::edit(w, &lines);
    let after = trunks(w, look, tx, ty);
    let near = stand_ins(w, baker, tx, ty, 0);
    let mut all_put = true;
    for k in 0..put.len() {
        all_put = all_put && has(&near, put[k].0, put[k].1);
    }
    let mut none_gone = true;
    for k in 0..gone.len() {
        none_gone = none_gone && !has(&near, gone[k].0, gone[k].1);
    }
    t.check(unmatched(&after, &near) == (0, 0) && all_put && none_gone && near.len() + gone.len() == plain.len() + put.len(), &format!("{} tile, edited: band 0 is the chunks' {} trunks ({} removed, {} placed)", name, after.len(), gone.len(), put.len()));
    let mut held = 0;
    let mut removed_stay_out = true;
    let mut sized = true;
    for band in 1..5 {
        let far = stand_ins(w, baker, tx, ty, band);
        for k in 0..gone.len() {
            removed_stay_out = removed_stay_out && !has(&far, gone[k].0, gone[k].1);
        }
        for k in 0..put.len() {
            for i in 0..far.len() {
                if (far[i].0 - put[k].0).abs() < 1.0 && (far[i].1 - put[k].1).abs() < 1.0 {
                    held += 1;
                    for j in 0..near.len() {
                        if (near[j].0 - put[k].0).abs() < 1.0 && (near[j].1 - put[k].1).abs() < 1.0 {
                            sized = sized && far[i].2.size >= near[j].2.size;
                        }
                    }
                }
            }
        }
    }
    t.check(removed_stay_out && held > 0 && held < 4 * put.len() && sized, &format!("{} tile, bands 1 to 4: removed trees stay out, {} stand-ins of the placed ones, no smaller than near", name, held));
}

// The first point, ring by ring round the start, with nothing but desert across a tile.
fn desert(sh: u32) -> (f64, f64) {
    for ring in 1..600 {
        for k in 0..32 {
            let a = (k as f64) * 0.19634954084936207;
            let x = (ring as f64) * 8000.0 * worldgen::organic_rng::js_cos(a);
            let y = (ring as f64) * 8000.0 * worldgen::organic_rng::js_sin(a);
            let tx = (x / TILE_GU).floor();
            let ty = (y / TILE_GU).floor();
            let mut all = true;
            for c in 0..5 {
                let px = (tx + if c == 1 || c == 3 { 1.0 } else if c == 4 { 0.5 } else { 0.0 }) * TILE_GU;
                let py = (ty + if c == 2 || c == 3 { 1.0 } else if c == 4 { 0.5 } else { 0.0 }) * TILE_GU;
                all = all && field_weights(sh, px, py).desert >= 1.0;
            }
            if all {
                return ((tx + 0.5) * TILE_GU, (ty + 0.5) * TILE_GU);
            }
        }
    }
    (0.0, 0.0)
}

pub fn run(t: &mut Tally) {
    let look = Look::new();
    let mut w = things::world_for(0, false, false);
    let mut chunks = Chunks::new();
    let tree = lone(&mut chunks, &mut w, &look, edits::TREE);
    let rock = lone(&mut chunks, &mut w, &look, edits::ROCK);
    let bush = lone(&mut chunks, &mut w, &look, edits::BUSH);
    let (tree, rock, bush) = match (tree, rock, bush) {
        (Some(a), Some(b), Some(c)) => (a, b, c),
        _ => {
            t.check(false, "a lone tree, rock and bush near the start town");
            return;
        }
    };
    taken(t, &mut w, &look, "tree", &tree);
    taken(t, &mut w, &look, "rock", &rock);

    // a bush has no name: `all` takes it
    let (cx, cy) = (edits::chunk_of(bush.x), edits::chunk_of(bush.y));
    w.set_edits(edits::Edits::none());
    let a = same::print(&mut w, &look, cx, cy, true);
    same::edit(&mut w, &format!("remove all {} {}\n", bush.x.round(), bush.y.round()));
    let b = same::print(&mut w, &look, cx, cy, true);
    let (lost, new) = differ(&a.tris, &b.tris);
    t.check(lost > 0 && new == 0 && a.obs == b.obs && a.props == b.props, &format!("remove all takes a bush ({} triangles) and nothing else", lost));

    // placed trees and a rock: the chunk gains them and loses nothing
    let (cx, cy) = (edits::chunk_of(tree.x), edits::chunk_of(tree.y));
    let (ox, oy) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
    let mut lines = String::new();
    let kinds = ["pine", "leafy", "autumn", "cypress", "cactus"];
    for k in 0..5 {
        lines.push_str(&format!("place tree {} {} {} size 1.3\n", kinds[k], ox + 100.0 + 180.0 * (k as f64), oy + 510.0));
    }
    lines.push_str(&format!("place rock {} {}\n", ox + 510.0, oy + 300.0));
    w.set_edits(edits::Edits::none());
    let a = same::print(&mut w, &look, cx, cy, true);
    let af = same::print(&mut w, &look, cx, cy, false);
    same::edit(&mut w, &lines);
    let b = same::print(&mut w, &look, cx, cy, true);
    let bf = same::print(&mut w, &look, cx, cy, false);
    let (lost, new) = differ(&a.tris, &b.tris);
    t.check(differ(&a.obs, &b.obs) == (0, 6) && lost == 0 && new > 0 && a.props == b.props && a.cars == b.cars && a.keep == b.keep, &format!("five placed trees and a rock: six obstacles and {} triangles more, nothing less", new));
    let (lost, new) = differ(&af.tris, &bf.tris);
    t.check(lost == 0 && new > 0 && af.obs == bf.obs, &format!("the same in the far variant: {} triangles more, no obstacles", new));

    // their leaf sprays (the ground cover makes them from the trunk)
    w.set_edits(edits::Edits::none());
    let c0 = things::build(&mut w, &look, cx, cy, true);
    same::edit(&mut w, &lines);
    let c1 = things::build(&mut w, &look, cx, cy, true);
    let seed = w.seed;
    let mut s0 = Vec::new();
    let mut s1 = Vec::new();
    groundcover::crowns(&seed, &w.pal, &c0, &mut s0);
    groundcover::crowns(&seed, &w.pal, &c1, &mut s1);
    let mut inside = true;
    let mut around = [0u32; 4];
    for p in s1.iter() {
        for k in 0..4 {
            let (x, y) = (100.0 + 180.0 * (k as f64), 510.0);
            if (p.x - x).abs() < 80.0 && (p.y - y).abs() < 80.0 {
                around[k] += 1;
            }
        }
    }
    for o in c1.obs.iter() {
        if o.grown > 0 && o.crown_r > 0.0 {
            let mut near = 0;
            for p in s1.iter() {
                let dx = p.x - (o.x - ox);
                let dy = p.y - (o.y - oy);
                if (dx * dx + dy * dy).sqrt() < o.crown_r * 1.25 && (p.h as f64) > o.crown_z0 - 20.0 && (p.h as f64) < o.crown_top + 20.0 {
                    near += 1;
                }
            }
            inside = inside && near > 20;
        }
    }
    t.check(inside && s1.len() > s0.len() && around[0] > 0 && around[3] > 0, &format!("placed trees have their leaf sprays in their own crowns ({} more)", s1.len() - s0.len()));

    // the neighbour of a chunk with an edit at its edge is unchanged
    w.set_edits(edits::Edits::none());
    let n0 = same::print(&mut w, &look, cx + 1, cy, true);
    let h0 = same::print(&mut w, &look, cx, cy, true);
    same::edit(&mut w, &format!("place tree pine {} {}\nplace rock {} {} size 2\n", ox + 997.0, oy + 400.0, ox + 995.0, oy + 700.0));
    let n1 = same::print(&mut w, &look, cx + 1, cy, true);
    let h1 = same::print(&mut w, &look, cx, cy, true);
    t.check(equal(&n0, &n1) && differ(&h0.obs, &h1.obs) == (0, 2), "placings at a chunk's edge: that chunk gains them, the neighbour is unchanged");

    // other worlds: nothing; back: the edits again
    let edit = line_of("tree", &tree);
    w.set_edits(edits::Edits::none());
    let grid = same::print(&mut w, &look, cx, cy, true);
    w.set_organic(true);
    let org = same::print(&mut w, &look, cx, cy, true);
    w.set_organic(false);
    same::edit(&mut w, &edit);
    let edited = same::print(&mut w, &look, cx, cy, true);
    w.set_organic(true);
    let org2 = same::print(&mut w, &look, cx, cy, true);
    t.check(equal(&org, &org2) && w.cache.edits.is_empty(), "with organic towns a grid file does nothing");
    w.set_organic(false);
    let again = same::print(&mut w, &look, cx, cy, true);
    t.check(equal(&edited, &again) && !equal(&grid, &again), "back in the grid towns the edits are there again");
    w.set_seed(worldlib::game::SEEDS[1], 1);
    t.check(w.cache.edits.is_empty(), "another seed: no edits");
    w.set_seed(worldlib::game::SEEDS[0], 0);
    let back = same::print(&mut w, &look, cx, cy, true);
    t.check(equal(&edited, &back), "back on the file's seed they are there again");

    // the distant forest: the start town's tile, and a desert's (which has no forest of its own to loop over far out)
    let mut baker = FarBaker::new();
    let seed = w.seed;
    w.set_edits(edits::Edits::none());
    baker.bake_now(&w.pal, &seed, 4000.0, -4000.0);
    tile(t, &mut w, &look, &baker, 0, -1, "start town");
    let d = desert(seed.sh);
    let (tx, ty) = ((d.0 / TILE_GU).floor() as i32, (d.1 / TILE_GU).floor() as i32);
    baker.bake_now(&w.pal, &seed, d.0, d.1);
    tile(t, &mut w, &look, &baker, tx, ty, "desert");
}
