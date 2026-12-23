// plantcheck - the plants of the richer look (worldlib's groundcover.rs and foliage.rs), headless, with rustc only:
// `bash tools/wsl.sh EXAMPLES=plantcheck tools/build-rustc.sh`, then run build/plantcheck-rustc in WSL (a few seconds).
//
// In squares of chunks around open country, woods, two towns, the airfield, a desert, a swamp and a mountain side, with grid and with
// organic towns: what stops a walker is the same with the look on and off; no plant stands on a road, a kerb, a runway's paving or
// against a house, nor on a path, a drive or a bed; only reeds stand in water; no plant of the ground is taller than a knee (reeds and bushes aside); the same chunk gives the
// same plants twice; a chunk of the plain look gives none. Prints one line per place, the longest it took to place one chunk's plants
// (the program does that for two chunks a frame at most) and PASS or FAIL.

use worldlib::chunk::{surf, LIFT_N, WATER_Y};
use worldlib::groundcover::{self, Plant, FIRST_CROWN, KINDS, REED, SHRUB, TURF};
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

fn world(organic: bool, rich: bool) -> World {
    let mut w = World::with_max("dead-signal", 6);
    w.set_relief(true);
    w.set_organic(organic);
    w.set_rich(rich);
    w
}

fn same_obstacle(a: &Obstacle, b: &Obstacle) -> bool {
    a.kind == b.kind && a.ridge == b.ridge && a.x == b.x && a.y == b.y && a.hu == b.hu && a.hv == b.hv && a.z0 == b.z0 && a.top == b.top && a.rise == b.rise && a.crown_r == b.crown_r && a.crown_z0 == b.crown_z0 && a.crown_top == b.crown_top
}

fn same_plant(a: &Plant, b: &Plant) -> bool {
    a.kind == b.kind && a.turn == b.turn && a.rank == b.rank && a.size == b.size && a.x == b.x && a.y == b.y && a.h == b.h && a.col.r == b.col.r && a.col.g == b.col.g && a.col.b == b.col.b
}

fn main() {
    let mut bad = 0u32;
    let mut slowest = 0u128; // microseconds, one chunk's ground and crowns
    let mut spent = 0u128;
    let mut chunks = 0u128;
    for k in 0..KINDS {
        let t = groundcover::template(k);
        if t.triangle_count() == 0 || t.smooth_colors.len() != t.positions.len() || t.smooth_normals.len() != t.positions.len() {
            println!("shape {} is not whole", k);
            bad += 1;
        }
    }
    for organic in [false, true] {
        for place in PLACES.iter() {
            let mut rich = world(organic, true);
            let mut plain = world(organic, false);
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
                    if a.obs.len() < b.obs.len() {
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
                        if kind >= FIRST_CROWN || (kind != REED && kind != SHRUB && p.size > 17) || (kind == TURF && p.size > 14) || p.size > 42 {
                            wrong[4] += 1;
                        }
                    }
                    list.clear();
                    let start = std::time::Instant::now();
                    groundcover::crowns(&rich.seed, &rich.pal, a, &mut list);
                    took += start.elapsed().as_micros();
                    slowest = slowest.max(took);
                    spent += took;
                    chunks += 1;
                    leaves += list.len();
                    for p in list.iter() {
                        if (p.kind as usize) < FIRST_CROWN {
                            wrong[4] += 1;
                        }
                    }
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
    println!("placing a chunk's plants: {} us on average, {} us at the worst, over {} chunks", spent / chunks, slowest, chunks);
    if bad == 0 {
        println!("PASS plantcheck");
    } else {
        println!("FAIL plantcheck: {}", bad);
        std::process::exit(1);
    }
}
