// treecheck - do the distant forest's stand-ins (worldlib::farforest) stand where the chunks' trees (worldlib::scatter) do? Headless, with
// rustc only: `bash tools/wsl.sh EXAMPLES=treecheck tools/build-rustc.sh`, then run build/treecheck-rustc in WSL (about a minute); `treecheck-rustc forest` for the branching trees, `treecheck-rustc island` for the game's island.
//
// Around a few places (a desert, a lake shore, open country, a country road, a grid town, the airfield, a mountain side, the flat at the start), with grid and with organic towns,
// relief on as in the flights, every chunk of 2 x 2 tiles is built as the game builds it and its trees and saguaros are compared, spot by spot (one to a 200-unit cell),
// with what build_tile says for band 0: `missing` = a tree of the chunk with no stand-in, `extra` = a stand-in where the chunk has no
// tree. Each mismatch is put down to the rule that decided it (`missing`: to the rule that the chunk's ground there comes close to).
// In the farther bands only `extra` counts (they thin the forest out), so their stand-ins must be trees of the chunks too; the bracket
// says by which rule they are not. Band 0 works out the chunks' own ground and should agree everywhere; the farther bands take water and
// the tree line from the far map. Airfields are kept clear as worldvk asks (`clear_air`). `print` is a hash of the chunks' own geometry
// and obstacles (both variants), to show that a change here or in farforest.rs leaves the chunks as they were.
// (With `forest`: a tree and its stand-in must also be alike in species, size and colour, and the species are counted. The trees that are drawn
// with their leaves beyond the chunks must be the chunks' own to the last number: `leafy`.)

use worldgen::biome::{field_weights, DESERT, SWAMP};
use worldgen::colour::Look;
use worldgen::hash::{roll, Seed};
use worldgen::relief;
use worldgen::roads::{connector, floor_div, hub, region_of, town_at, OMT};
use worldgen::terrain::Ctx;
use worldgen::zones::{lake_for_region, spot_biome, zone_for_chunk, Lobes, REGION, ZONE_FOREST};
use worldlib::chunk::{self, surf, WATER_Y};
use worldlib::farforest::{build_woods, FarTree, TreeInst, BANDS, SPAN_GU, TILE_GU};
use worldlib::farmap::FarBaker;
use worldlib::grove::GroveTree;
use worldlib::obstacle::KIND_TRUNK;
use worldlib::world::World;

const WHY: [&str; 8] = ["road", "pad", "airfield", "water", "forest-flag", "tree-line", "town-skip", "other"];

fn mix(h: u64, v: u64) -> u64 {
    (h ^ v).wrapping_mul(0x100000001b3)
}

fn print_of(c: &chunk::Chunk) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for p in c.land.positions.iter() {
        h = mix(mix(mix(h, p.x.to_bits() as u64), p.y.to_bits() as u64), p.z.to_bits() as u64);
    }
    for col in c.land.colors.iter() {
        h = mix(h, ((col.r as u64) << 16) | ((col.g as u64) << 8) | (col.b as u64));
    }
    for o in c.obs.iter() {
        h = mix(mix(mix(mix(h, o.kind as u64), o.x.to_bits()), o.y.to_bits()), o.crown_top.to_bits());
    }
    h
}

// The cells (gx, gy) of the stand-ins of a tile.
fn cells_of(list: &[TreeInst], tx: i32, ty: i32) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    for t in list.iter() {
        let x = (tx as f64) * TILE_GU + (t.x as f64) / 65535.0 * SPAN_GU;
        let y = (ty as f64) * TILE_GU + (t.z as f64) / 65535.0 * SPAN_GU;
        out.push(((x / 200.0).floor() as i32, (y / 200.0).floor() as i32));
    }
    out.sort();
    out
}

// The same cells with what a stand-in of a branching tree looks like: its species, its height in steps of 3 and its colour, as one number.
fn looks_of(list: &[TreeInst], tx: i32, ty: i32) -> Vec<(i32, i32, u64)> {
    let cells = list.iter().map(|t| {
        let x = (tx as f64) * TILE_GU + (t.x as f64) / 65535.0 * SPAN_GU;
        let y = (ty as f64) * TILE_GU + (t.z as f64) / 65535.0 * SPAN_GU;
        ((x / 200.0).floor() as i32, (y / 200.0).floor() as i32, looks(((t.w >> 10) & 7) as u8, t.size, [t.r, t.g, t.b]))
    });
    let mut out: Vec<(i32, i32, u64)> = cells.collect();
    out.sort();
    out
}

fn looks(species: u8, size: u8, c: [u8; 3]) -> u64 {
    ((species as u64) << 32) | ((size as u64) << 24) | ((c[0] as u64) << 16) | ((c[1] as u64) << 8) | (c[2] as u64)
}

// Is `f`, a tree listed for tile (tx, ty), the chunk's tree `t`? Its ground may be some units off, as a stand-in's: the difference goes to `off`.
fn is_same(f: &FarTree, t: &GroveTree, tx: i32, ty: i32, cx: i32, cy: i32, off: &mut f32) -> bool {
    let a = &f.tree;
    let dx = (tx as f64) * TILE_GU + a.x as f64 - (cx as f64) * 1000.0 - t.x as f64;
    let dy = (ty as f64) * TILE_GU + a.y as f64 - (cy as f64) * 1000.0 - t.y as f64;
    *off = off.max((a.h - t.h).abs());
    dx.abs() < 0.01
        && dy.abs() < 0.01
        && a.height == t.height
        && a.spread == t.spread
        && (a.species, a.variant, a.turn) == (t.species, t.variant, t.turn)
        && (a.leaf.r, a.leaf.g, a.leaf.b) == (t.leaf.r, t.leaf.g, t.leaf.b)
        && (a.bark.r, a.bark.g, a.bark.b) == (t.bark.r, t.bark.g, t.bark.b)
}

fn counts(n: &[u32; 8]) -> String {
    let mut s = String::new();
    for k in 0..8 {
        if n[k] > 0 {
            s.push_str(&format!(" {} {}", WHY[k], n[k]));
        }
    }
    s
}

fn main() {
    let name = worldlib::game::SEEDS[0]; // the game's first seed
    let mut world = World::new(name);
    world.set_relief(true);
    world.set_organic(false); // first
    // with the word `forest`: the tall branching trees of the richer look (worldlib's grove.rs) in place of the plain ones
    if std::env::args().any(|a| a == "forest") {
        world.set_rich(true);
        world.set_forest(true);
    }
    // with the word `island`: the game's island (walker::dress), whose clearings (worldgen's clearings.rs) the endless world has not
    let island = std::env::args().any(|a| a == "island");
    if island {
        worldlib::walker::dress(&mut world);
        world.set_houses(false);
    }
    let seed = world.seed;
    let look = Look::new();
    let mut baker = FarBaker::new();

    // the grid town nearest the country place
    let country = (1627130.0f64, -262805.0f64);
    let rx = region_of(floor_div(country.0 as i32, OMT));
    let ry = region_of(floor_div(country.1 as i32, OMT));
    let mut town = country;
    let mut best = 1.0e18;
    for dy in -2..3 {
        for dx in -2..3 {
            let t = town_at(&seed, rx + dx, ry + dy);
            if !t.ok {
                continue;
            }
            let x = (t.cx as f64) * 960.0;
            let y = (t.cy as f64) * 960.0;
            let d = (x - country.0) * (x - country.0) + (y - country.1) * (y - country.1);
            if d < best {
                best = d;
                town = (x, y);
            }
        }
    }
    // the middle of the first run of a connector between two hubs near the country place, away from both ends' towns
    let mut road = country;
    'hubs: for dy in 0..4 {
        for dx in 0..4 {
            let a = hub(&seed, rx + dx, ry + dy);
            let b = hub(&seed, rx + dx + 1, ry + dy);
            let runs = connector(&seed, a.0, a.1, b.0, b.1, true);
            if runs.n == 3 {
                road = (((runs.r[1][0] + runs.r[1][2]) as f64) * 480.0, ((runs.r[1][1] + runs.r[1][3]) as f64) * 480.0);
                break 'hubs;
            }
        }
    }
    // the first ground at the height of the tree line's lower part, going east
    let mut mountain = country;
    for k in 0..4000 {
        let x = country.0 + (k as f64) * 500.0;
        let h = relief::height_at(seed.sh, x, country.1);
        if h > 3500.0 && h < 5500.0 {
            mountain = (x, country.1);
            break;
        }
    }
    // the east shore of the first lake at or east of the country place's region
    let mut lake = country;
    let lrx = (country.0 / REGION).floor() as i32;
    let lry = (country.1 / REGION).floor() as i32;
    for k in 0..40 {
        if let Some(l) = lake_for_region(&seed, lrx + k, lry) {
            lake = (l.x + 0.7 * l.r, l.y);
            break;
        }
    }
    // the nearest desert: the first point, ring by ring round the country place, with nothing but desert across a tile and a half
    let mut desert = country;
    'rings: for ring in 1..400 {
        for k in 0..32 {
            let a = (k as f64) * 0.19634954084936207;
            let x = country.0 + (ring as f64) * 8000.0 * a.cos();
            let y = country.1 + (ring as f64) * 8000.0 * a.sin();
            let mut all = true;
            for c in 0..5 {
                let px = x + if c == 1 { 12000.0 } else if c == 2 { -12000.0 } else { 0.0 };
                let py = y + if c == 3 { 12000.0 } else if c == 4 { -12000.0 } else { 0.0 };
                all = all && field_weights(&seed, px, py).desert >= 1.0;
            }
            if all {
                desert = (x.round(), y.round());
                break 'rings;
            }
        }
    }
    let mut places = vec![
        ("desert", desert.0, desert.1),
        ("lake", lake.0, lake.1),
        ("country", country.0, country.1),
        ("road", road.0, road.1),
        ("town", town.0, town.1),
        ("airfield", 1595953.0, -212432.0),
        ("mountain", mountain.0, mountain.1),
        ("spawn", 3000.0, 2000.0), // the flat ground round the start: low without a lake
    ];

    if island {
        places = vec![("meadow", 65200.0, 70500.0), ("wood's edge", 60000.0, 40000.0), ("hillside", -90000.0, 60000.0), ("lowland", 0.0, -60000.0)];
        if let Some(park) = world.cache.laid(&seed).and_then(|n| n.places.park.as_ref()) {
            let (x, y) = park.at.at(5000.0, 0.0);
            places.push(("statue's park", x, y)); // (its trees are planted: statuepark_trees.rs)
        }
    }
    for organic in [false, true] {
        if island && !organic {
            continue; // its towns are organic
        }
        world.set_organic(organic);
        let seed = world.seed;
        for place in places.iter() {
            baker.bake_now(&world.pal, &seed, place.1, place.2);
            let tx0 = ((place.1 - TILE_GU * 0.5) / TILE_GU).floor() as i32;
            let ty0 = ((place.2 - TILE_GU * 0.5) / TILE_GU).floor() as i32;
            let mut print: u64 = 0;
            let mut real = 0u32;
            let mut stand = 0u32;
            let mut missing = [0u32; 8];
            let mut extra = [0u32; 8];
            let mut far_why = [0u32; 8];
            let mut far_extra = [0u32; BANDS];
            let mut far_n = [0u32; BANDS];
            let mut unlike = 0u32; // branching trees whose stand-in is of another species, size or colour
            let mut kinds = [0u32; 8]; // ... and how many there are of each species, in a wood and in the open
            let mut open = [0u32; 8];
            let mut leafy = [0u32; 4]; // the chunks' trees; those of band 0's list that are not the same, that are not there, and band 1's not the same
            let mut off = 0.0f32;
            for ty in ty0..(ty0 + 2) {
                for tx in tx0..(tx0 + 2) {
                    let mut lists: Vec<Vec<(i32, i32)>> = Vec::new();
                    let mut seen: Vec<(i32, i32, u64)> = Vec::new();
                    let mut woods: [Vec<FarTree>; 2] = [Vec::new(), Vec::new()];
                    for band in 0..BANDS {
                        let mut out = Vec::new();
                        let mut list = Vec::new();
                        build_woods(&seed, &mut world.cache, &baker.front, &world.pal, tx, ty, band as i32, organic, true, &mut out, &mut list); // as worldvk
                        if band < 2 {
                            woods[band] = list;
                        }
                        lists.push(cells_of(&out, tx, ty));
                        if band == 0 {
                            seen = looks_of(&out, tx, ty);
                        }
                    }
                    let mut all: Vec<(i32, i32)> = Vec::new();
                    for cy in (ty * 8)..(ty * 8 + 8) {
                        for cx in (tx * 8)..(tx * 8 + 8) {
                            let c = chunk::build(&seed, &mut world.cache, &look, &world.pal, cx, cy, true);
                            let f = chunk::build(&seed, &mut world.cache, &look, &world.pal, cx, cy, false);
                            print = mix(mix(print, print_of(&c)), print_of(&f));
                            let mut trees: Vec<(i32, i32)> = Vec::new();
                            for o in c.obs.iter() {
                                if o.kind == KIND_TRUNK { // trees and saguaros
                                    trees.push(((o.x / 200.0).floor() as i32, (o.y / 200.0).floor() as i32));
                                }
                            }
                            for t in c.grove.trees.iter() {
                                let gx = (((cx as f64) * 1000.0 + t.x as f64) / 200.0).floor() as i32;
                                let gy = (((cy as f64) * 1000.0 + t.y as f64) / 200.0).floor() as i32;
                                leafy[0] += 1;
                                let near = |f: &&FarTree| ((tx as f64) * TILE_GU + f.tree.x as f64 - (cx as f64) * 1000.0 - t.x as f64).abs() < 1.0 && ((ty as f64) * TILE_GU + f.tree.y as f64 - (cy as f64) * 1000.0 - t.y as f64).abs() < 1.0;
                                match woods[0].iter().find(near) {
                                    Some(f) => leafy[1] += !is_same(f, t, tx, ty, cx, cy, &mut off) as u32,
                                    None => leafy[2] += 1,
                                }
                                if let Some(f) = woods[1].iter().find(near) {
                                    let mut o = 0.0;
                                    leafy[3] += !is_same(f, t, tx, ty, cx, cy, &mut o) as u32;
                                }
                                let own = looks(t.species, ((t.height as f64) / worldlib::farforest::TALL_STEP + 0.5) as u8, [t.leaf.r, t.leaf.g, t.leaf.b]);
                                let n = seen.partition_point(|s| (s.0, s.1) < (gx, gy));
                                if n < seen.len() && (seen[n].0, seen[n].1) == (gx, gy) && seen[n].2 != own {
                                    unlike += 1;
                                }
                                if c.forest { kinds[t.species as usize & 7] += 1 } else { open[t.species as usize & 7] += 1 }
                            }
                            real += trees.len() as u32;
                            all.extend(trees.iter());
                            let ctx = Ctx::new(&seed, &mut world.cache, cx, cy);
                            let mut lobes = Lobes::new();
                            let forest = zone_for_chunk(&seed, &ctx.lakes, &mut lobes, cx, cy) == ZONE_FOREST;
                            for jj in 0..5 {
                                for ii in 0..5 {
                                    let gx = cx * 5 + ii;
                                    let gy = cy * 5 + jj;
                                    let has = trees.contains(&(gx, gy));
                                    let far = lists[0].binary_search(&(gx, gy)).is_ok();
                                    if far {
                                        stand += 1;
                                    }
                                    if has == far {
                                        continue;
                                    }
                                    let (x, y) = spot(gx, gy);
                                    let rolled = rolls(&seed, forest, gx, gy);
                                    let wet = surf(&c.hn, x - (cx as f64) * 1000.0, y - (cy as f64) * 1000.0) < WATER_Y + 5.0;
                                    if far {
                                        extra[why_extra(&ctx, x, y, wet, rolled)] += 1;
                                    } else {
                                        // a chunk tree with no stand-in: by what the chunk's own ground says is close to taking it away
                                        let lx = x - (cx as f64) * 1000.0;
                                        let ly = y - (cy as f64) * 1000.0;
                                        let sx = (surf(&c.hn, lx + 40.0, ly) - surf(&c.hn, lx - 40.0, ly)) / 80.0;
                                        let sy = (surf(&c.hn, lx, ly + 40.0) - surf(&c.hn, lx, ly - 40.0)) / 80.0;
                                        let h = surf(&c.hn, lx, ly);
                                        let mut towns = Vec::new();
                                        worldlib::farforest::towns_near(&seed, x, y, x, y, &mut towns);
                                        let why = if organic && worldlib::farforest::in_town(&towns, organic, x, y, 0.0) {
                                            6
                                        } else if h < WATER_Y + 10.0 {
                                            3
                                        } else if seed.relief && (h > 2500.0 || sx * sx + sy * sy > 0.01) {
                                            5
                                        } else {
                                            4
                                        };
                                        missing[why] += 1;
                                    }
                                }
                            }
                        }
                    }
                    all.sort();
                    for band in 1..BANDS {
                        far_n[band] += lists[band].len() as u32;
                        for cell in lists[band].iter() {
                            if all.binary_search(cell).is_err() {
                                far_extra[band] += 1;
                                let (gx, gy) = *cell;
                                let cx = floor_div(gx, 5);
                                let cy = floor_div(gy, 5);
                                let c = chunk::build(&seed, &mut world.cache, &look, &world.pal, cx, cy, true);
                                let ctx = Ctx::new(&seed, &mut world.cache, cx, cy);
                                let mut lobes = Lobes::new();
                                let forest = zone_for_chunk(&seed, &ctx.lakes, &mut lobes, cx, cy) == ZONE_FOREST;
                                let (x, y) = spot(gx, gy);
                                let wet = surf(&c.hn, x - (cx as f64) * 1000.0, y - (cy as f64) * 1000.0) < WATER_Y + 5.0;
                                far_why[why_extra(&ctx, x, y, wet, rolls(&seed, forest, gx, gy))] += 1;
                            }
                        }
                    }
                }
            }
            let sum_m: u32 = missing.iter().sum();
            let sum_e: u32 = extra.iter().sum();
            println!(
                "{} {} ({}, {}): chunk trees {}, band 0 stand-ins {}, missing {} [{}], extra {} [{}], print {:016x}",
                if organic { "organic" } else { "grid" },
                place.0,
                place.1,
                place.2,
                real,
                stand,
                sum_m,
                counts(&missing).trim(),
                sum_e,
                counts(&extra).trim(),
                print
            );
            let mut line = String::from("    farther bands, stand-ins that are no chunk tree:");
            for band in 1..BANDS {
                line.push_str(&format!(" band {} {}/{}", band, far_extra[band], far_n[band]));
            }
            println!("{} [{}]", line, counts(&far_why).trim());
            if world.pal.forest {
                println!("    leafy beyond the chunks: of {} trees {} differ and {} are missing (within 1.5 km), {} differ (to 2.5 km); ground at most {:.1} units off", leafy[0], leafy[1], leafy[2], leafy[3], off);
                println!("    unlike their stand-in {}; pine, oak, spruce, birch, alder, aspen, timber: in a wood {:?}, in the open {:?}", unlike, &kinds[..7], &open[..7]);
            }
        }
    }
}

// The one spot of a 200-unit cell (scatter.rs).
fn spot(gx: i32, gy: i32) -> (f64, f64) {
    (((gx as f64) + 0.15 + 0.7 * roll(gx, gy, 22)) * 200.0, ((gy as f64) + 0.15 + 0.7 * roll(gx, gy, 23)) * 200.0)
}

// Does the cell's roll put a tree on the spot, before anything takes it away?
fn rolls(seed: &Seed, forest: bool, gx: i32, gy: i32) -> bool {
    let (x, y) = spot(gx, gy);
    let bi = spot_biome(seed, x, y);
    let swamp = bi == SWAMP;
    let chance = if bi == DESERT { worldlib::scatter::cactus_chance(bi, x, y) } else if forest { if swamp { 0.4 } else { 0.5 } } else if swamp { 0.28 } else { 0.2 };
    worldlib::scatter::grows(seed, forest, roll(gx, gy, 21), chance, x, y)
}

// The rule by which the chunk has no tree where a stand-in is.
fn why_extra(ctx: &Ctx, x: f64, y: f64, wet: bool, rolled: bool) -> usize {
    if ctx.road_near(x, y) < 250.0 {
        0
    } else if ctx.on_pad(x, y) {
        1
    } else if !ctx.air_clear(x, y, 500.0) {
        2
    } else if wet {
        3
    } else if !rolled {
        4
    } else {
        5
    }
}
