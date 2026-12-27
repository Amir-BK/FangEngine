// plantcheck - the plants of the richer look (worldlib's groundcover.rs and foliage.rs), headless, with rustc only:
// `bash tools/wsl.sh EXAMPLES=plantcheck tools/build-rustc.sh`, then run build/plantcheck-rustc in WSL (a few seconds).
//
// In squares of chunks around open country, woods, two towns, the airfield, a desert, a swamp and a mountain side, with grid and with
// organic towns: what stops a walker is the same with the look on and off; no plant stands on a road, a kerb, a runway's paving or
// against a house, nor on a path, a drive or a bed; only reeds stand in water; no plant of the ground is taller than a knee (reeds and bushes aside); the same chunk gives the
// same plants twice; a chunk of the plain look gives none; the leaves of the hedges (hedge.rs) are on hedges. With the word `forest` the trees are the tall ones: then the obstacles are other ones (not compared), ferns may be
// hip high, and the undergrowth (bushes, young trees) must stand on dry open ground too, off roads, houses and paths. Prints one line per place, the longest it took to place one chunk's plants
// (the program does that for two chunks a frame at most) and PASS or FAIL.

use worldlib::chunk::{surf, Chunk, LIFT_N, WATER_Y};
use worldlib::groundcover::{self, Plant, FIRST_CROWN, KINDS, FERN, HEDGE_SIDE, REED, SHRUB, TURF};
use worldlib::hedge;
use worldlib::obstacle::{Obstacle, KIND_BOX, KIND_FENCE, KIND_POLE};
use worldlib::scatter::on_kept;
use worldlib::world::World;

const PLACES: [(&str, f64, f64); 9] = [
    ("start town", 0.0, 0.0),
    ("meadow", -4500.0, 12500.0),
    ("wood", -6000.0, 11500.0),
    ("street", 1613390.0, -274665.0),
    ("town from the air", 1627130.0, -262805.0),
    ("airfield", 1595953.0, -212432.0),
    ("desert", 31668.0, 47394.0),
    ("swamp", 57000.0, 0.0),
    ("mountain", 1898630.0, -262805.0),
];
const SPAN: i32 = 3; // chunks each way from a place

fn world(organic: bool, rich: bool, forest: bool) -> World {
    let mut w = World::with_max("dead-signal", 6);
    w.set_relief(true);
    w.set_organic(organic);
    w.set_rich(rich);
    w.set_forest(forest);
    w
}

fn same_obstacle(a: &Obstacle, b: &Obstacle) -> bool {
    a.kind == b.kind && a.ridge == b.ridge && a.x == b.x && a.y == b.y && a.hu == b.hu && a.hv == b.hv && a.z0 == b.z0 && a.top == b.top && a.rise == b.rise && a.crown_r == b.crown_r && a.crown_z0 == b.crown_z0 && a.crown_top == b.crown_top
}

fn same_plant(a: &Plant, b: &Plant) -> bool {
    a.kind == b.kind && a.turn == b.turn && a.rank == b.rank && a.size == b.size && a.x == b.x && a.y == b.y && a.h == b.h && a.col.r == b.col.r && a.col.g == b.col.g && a.col.b == b.col.b
}

fn main() {
    let forest = std::env::args().any(|a| a == "forest");
    let mut under = 0usize;
    let mut bad = 0u32;
    let mut slowest = 0u128; // microseconds, one chunk's ground and crowns
    let mut spent = 0u128;
    let mut chunks = 0u128;
    let mut hedges = 0usize; // runs of hedge, and the clusters of leaves on them
    let mut clipped = 0usize;
    let mut hedge_slowest = 0u128;
    let mut hedge_most = 0usize; // clusters in one chunk
    let mut knocked = 0usize; // hedges knocked down, one a place that has any
    for k in 0..KINDS {
        let near = groundcover::template(k);
        let most = near.triangle_count();
        for t in [Some(near), groundcover::far_template(k)].iter().flatten() {
            if t.triangle_count() == 0 || t.triangle_count() > most || t.smooth_colors.len() != t.positions.len() || t.smooth_normals.len() != t.positions.len() {
                println!("shape {} is not whole", k);
                bad += 1;
            }
        }
    }
    for organic in [false, true] {
        for place in PLACES.iter() {
            let mut rich = world(organic, true, forest);
            let mut plain = world(organic, false, false);
            let ccx = (place.1 / 1000.0).floor() as i32;
            let ccy = (place.2 / 1000.0).floor() as i32;
            rich.stream(ccx, ccy, SPAN, 0);
            plain.stream(ccx, ccy, SPAN, 0);
            let mut ground = 0usize;
            let mut leaves = 0usize;
            let mut most = 0usize;
            let mut wrong = [0u32; 7]; // obstacles, paving, house, water, height, repeat, dressing
            for dy in -SPAN..(SPAN + 1) {
                for dx in -SPAN..(SPAN + 1) {
                    let a = &rich.slots[rich.get(ccx + dx, ccy + dy).unwrap()];
                    let b = &plain.slots[plain.get(ccx + dx, ccy + dy).unwrap()];
                    // the look adds the towns' dressing (townprops.rs) after what both have
                    under += a.grove.under.len();
                    for t in a.grove.under.iter() {
                        let (tx, ty, th) = (t.x as f64, t.y as f64, t.h as f64);
                        let cell = 1000.0 / (LIFT_N as f64);
                        if a.lift[((ty / cell) as usize) * LIFT_N + ((tx / cell) as usize)] > 0 {
                            wrong[1] += 1;
                        }
                        let x = (a.cx as f64) * 1000.0 + tx;
                        let y = (a.cy as f64) * 1000.0 + ty;
                        for o in a.obs.iter() {
                            if o.kind == KIND_BOX && ((x - o.x) * o.ux + (y - o.y) * o.uy).abs() < o.hu && ((y - o.y) * o.ux - (x - o.x) * o.uy).abs() < o.hv {
                                wrong[2] += 1;
                            }
                        }
                        if on_kept(&a.keep, x, y, 0.0) {
                            wrong[6] += 1;
                        }
                        if surf(&a.hn, tx, ty) < WATER_Y - 1.0 {
                            wrong[3] += 1;
                        }
                        // (its foot is a little in the ground, and never above it)
                        let sunk = surf(&a.hn, tx, ty) - th;
                        if sunk < 0.0 || sunk > 30.0 || t.height < 30.0 || t.height > 210.0 {
                            wrong[4] += 1;
                        }
                    }
                    if forest {
                        // other trees, other trunks
                    } else if a.obs.len() < b.obs.len() {
                        wrong[0] += 1;
                    } else {
                        for i in 0..a.obs.len() {
                            if (i < b.obs.len() && !same_obstacle(&a.obs[i], &b.obs[i])) || (i >= b.obs.len() && a.obs[i].kind != KIND_FENCE && a.obs[i].kind != KIND_POLE) {
                                wrong[0] += 1;
                            }
                        }
                    }
                    let mut list: Vec<Plant> = Vec::new();
                    let mut again: Vec<Plant> = Vec::new();
                    groundcover::cover(&plain.seed, &plain.pal, b, organic, &mut list);
                    if !list.is_empty() {
                        wrong[5] += 1;
                    }
                    let start = std::time::Instant::now();
                    groundcover::cover(&rich.seed, &rich.pal, a, organic, &mut list);
                    let mut took = start.elapsed().as_micros();
                    groundcover::cover(&rich.seed, &rich.pal, a, organic, &mut again);
                    if list.len() != again.len() {
                        wrong[5] += 1;
                    } else {
                        for i in 0..list.len() {
                            if !same_plant(&list[i], &again[i]) {
                                wrong[5] += 1;
                            }
                        }
                    }
                    most = most.max(list.len());
                    ground += list.len();
                    for p in list.iter() {
                        let kind = p.kind as usize;
                        let cell = 1000.0 / (LIFT_N as f64);
                        if p.x >= 0.0 && p.x < 1000.0 && p.y >= 0.0 && p.y < 1000.0 && a.lift[((p.y / cell) as usize) * LIFT_N + ((p.x / cell) as usize)] > 0 {
                            wrong[1] += 1;
                        }
                        let x = (a.cx as f64) * 1000.0 + p.x;
                        let y = (a.cy as f64) * 1000.0 + p.y;
                        for o in a.obs.iter() {
                            // a second tuft of a lawn may come a little nearer a wall than the first, never into it
                            if o.kind == KIND_BOX && ((x - o.x) * o.ux + (y - o.y) * o.uy).abs() < o.hu && ((y - o.y) * o.ux - (x - o.x) * o.uy).abs() < o.hv {
                                wrong[2] += 1;
                            }
                        }
                        if on_kept(&a.keep, x, y, 0.0) {
                            wrong[6] += 1;
                        }
                        if surf(&a.hn, p.x, p.y) < WATER_Y - 1.0 && kind != REED {
                            wrong[3] += 1;
                        }
                        if kind >= FIRST_CROWN || (kind != REED && kind != SHRUB && p.size > if forest && kind == FERN { 31 } else { 17 }) || (kind == TURF && p.size > 14) || p.size > 42 {
                            wrong[4] += 1;
                        }
                    }
                    list.clear();
                    let start = std::time::Instant::now();
                    groundcover::crowns(&rich.seed, &rich.pal, a, &mut list);
                    took += start.elapsed().as_micros();
                    chunks += 1;
                    leaves += list.len();
                    for p in list.iter() {
                        if (p.kind as usize) < FIRST_CROWN {
                            wrong[4] += 1;
                        }
                    }
                    // the leaves of the hedges: each on one, none where there is no hedge, the same every time
                    list.clear();
                    let start = std::time::Instant::now();
                    hedge::leaves(&rich.pal, a, &mut list);
                    let trimmed = start.elapsed().as_micros();
                    hedge_slowest = hedge_slowest.max(trimmed);
                    took += trimmed;
                    slowest = slowest.max(took);
                    spent += took;
                    let mut again: Vec<Plant> = Vec::new();
                    hedge::leaves(&rich.pal, a, &mut again);
                    let mut stands: Vec<&Obstacle> = Vec::new();
                    for o in a.obs.iter() {
                        if hedge::is_hedge(o) {
                            stands.push(o);
                        }
                    }
                    hedges += stands.len();
                    clipped += list.len();
                    hedge_most = hedge_most.max(list.len());
                    if again.len() != list.len() || (list.is_empty() != stands.is_empty()) {
                        wrong[5] += 1;
                    }
                    for p in list.iter() {
                        let x = (a.cx as f64) * 1000.0 + p.x;
                        let y = (a.cy as f64) * 1000.0 + p.y;
                        let mut on = false;
                        for o in stands.iter() {
                            let along = ((x - o.x) * o.ux + (y - o.y) * o.uy).abs();
                            let off = ((y - o.y) * o.ux - (x - o.x) * o.uy).abs();
                            on = on || (along < o.hu + 0.5 && off < o.hv + 3.0);
                        }
                        let up = p.h - surf(&a.hn, p.x, p.y);
                        if !on || up < 4.0 || up > hedge::HIGH + 8.0 || (p.kind as usize) < HEDGE_SIDE {
                            wrong[0] += 1;
                        }
                    }
                }
            }
            // a hedge that is knocked down (a car in survival) loses its leaves when its chunk is made again, and no other does
            let mut hit: Option<(i32, i32, Obstacle)> = None;
            for dy in -SPAN..(SPAN + 1) {
                for dx in -SPAN..(SPAN + 1) {
                    for o in rich.slots[rich.get(ccx + dx, ccy + dy).unwrap()].obs.iter() {
                        if hit.is_none() && hedge::is_hedge(o) {
                            hit = Some((ccx + dx, ccy + dy, *o));
                        }
                    }
                }
            }
            if let Some((cx, cy, o)) = hit {
                let (mut was, mut now): (Vec<Plant>, Vec<Plant>) = (Vec::new(), Vec::new());
                let before = &rich.slots[rich.get(cx, cy).unwrap()];
                hedge::leaves(&rich.pal, before, &mut was);
                let made = before.made;
                let done = rich.break_things(&vec![(o.x, o.y, o.kind)]);
                rich.stream(ccx, ccy, SPAN, 0);
                let after = &rich.slots[rich.get(cx, cy).unwrap()];
                hedge::leaves(&rich.pal, after, &mut now);
                let mut alone = Vec::new();
                let mut only = Chunk::empty();
                only.cx = cx;
                only.cy = cy;
                only.detail = true;
                only.hn = after.hn;
                only.gcol = after.gcol.clone();
                only.obs.push(o);
                hedge::leaves(&rich.pal, &only, &mut alone);
                knocked += 1;
                if !done || after.made == made || alone.is_empty() || now.len() + alone.len() != was.len() {
                    println!("a hedge knocked down: {} clusters of leaves, then {}; it had {}", was.len(), now.len(), alone.len());
                    wrong[5] += 1;
                }
            }
            let total = wrong[0] + wrong[1] + wrong[2] + wrong[3] + wrong[4] + wrong[5] + wrong[6];
            bad += total;
            println!(
                "{} {}: {} plants on the ground (at most {} a chunk), {} sprays of leaves; wrong: obstacles {}, on paving {}, in a house {}, in water {}, height or kind {}, not repeatable {}, on a path or a bed {}",
                if organic { "organic" } else { "grid" },
                place.0,
                ground,
                most,
                leaves,
                wrong[0],
                wrong[1],
                wrong[2],
                wrong[3],
                wrong[4],
                wrong[5],
                wrong[6]
            );
        }
    }
    println!("hedges: {} runs, {} clusters of leaves on them, at most {} in one chunk, {} us at the worst; {} knocked down", hedges, clipped, hedge_most, hedge_slowest, knocked);
    if hedges == 0 || knocked == 0 {
        bad += 1;
    }
    if forest {
        println!("undergrowth: {} plants, {:.1} a chunk", under, (under as f64) / (chunks as f64));
        if under == 0 {
            bad += 1;
        }
    }
    println!("placing a chunk's plants: {} us on average, {} us at the worst, over {} chunks", spent / chunks, slowest, chunks);
    if bad == 0 {
        println!("PASS plantcheck");
    } else {
        println!("FAIL plantcheck: {}", bad);
        std::process::exit(1);
    }
}
