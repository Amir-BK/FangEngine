// streetcheck - what the streets of the richer look (worldlib's street.rs) must keep:
//   lift    walkers and cars stand where they stood: the road heights are the same with the look on and off
//   data    every corner of a street, kerb or verge triangle carries the road's data (it is in the batch's smooth lists)
// over lattice and organic towns, hills, and a road out of town.
// Build: bash tools/wsl.sh EXAMPLES=streetcheck tools/build-rustc.sh, then build/streetcheck-rustc (in WSL).
use fang::batch::{MAT_KERB, MAT_STREET, MAT_VERGE};
use worldlib::game::SEEDS;
use worldlib::world::World;

const REACH: i32 = 4; // chunks each way from an area's middle

struct Seen {
    lift: Vec<u8>,
    streets: u32, // triangles of the three street materials
    bare: u32,    // of them, those with a corner outside the smooth lists
}

fn look_at(x: f64, y: f64, organic: bool, relief: bool, rich: bool) -> Seen {
    let mut w = World::with_max(SEEDS[0], REACH + 3);
    if relief {
        w.set_relief(true);
    }
    w.set_organic(organic);
    w.set_rich(rich);
    w.radius = REACH + 3;
    let cx = (x / 1000.0).floor() as i32;
    let cy = (y / 1000.0).floor() as i32;
    w.stream(cx, cy, REACH + 2, 0);
    let mut s = Seen { lift: Vec::new(), streets: 0, bare: 0 };
    for dy in -REACH..(REACH + 1) {
        for dx in -REACH..(REACH + 1) {
            let c = match w.get(cx + dx, cy + dy) {
                Some(i) => &w.slots[i],
                None => continue,
            };
            for &v in c.lift.iter() {
                s.lift.push(v);
            }
            let b = &c.land;
            let smooth = b.smooth_colors.len().min(b.smooth_normals.len());
            for t in 0..b.mats.len() {
                let m = b.mats[t];
                if m != MAT_STREET && m != MAT_KERB && m != MAT_VERGE {
                    continue;
                }
                s.streets += 1;
                for k in 0..3 {
                    if (b.indices[3 * t + k] as usize) >= smooth {
                        s.bare += 1;
                        break;
                    }
                }
            }
        }
    }
    s
}

fn main() {
    let names = ["lattice", "organic", "lattice-hills", "organic-hills", "out-of-town"];
    let areas: [(f64, f64, bool, bool); 5] = [(0.0, 0.0, false, false), (0.0, 0.0, true, false), (1613390.0, -274665.0, false, true), (1613390.0, -274665.0, true, true), (14000.0, 0.0, false, false)];
    let mut bad = 0;
    for i in 0..5 {
        let (x, y, organic, relief) = areas[i];
        let off = look_at(x, y, organic, relief, false);
        let on = look_at(x, y, organic, relief, true);
        let mut moved = 0;
        if off.lift.len() != on.lift.len() {
            moved = 1;
        } else {
            for k in 0..off.lift.len() {
                if off.lift[k] != on.lift[k] {
                    moved += 1;
                }
            }
        }
        let lift_ok = moved == 0;
        let data_ok = on.streets > 0 && on.bare == 0 && off.streets == 0;
        if !lift_ok {
            bad += 1;
        }
        if !data_ok {
            bad += 1;
        }
        println!("{} {}.lift road heights as with the look off: {} of {} cells differ", if lift_ok { "PASS" } else { "FAIL" }, names[i], moved, off.lift.len());
        println!("{} {}.data street corners carry their data: {} triangles, {} without; {} with the look off", if data_ok { "PASS" } else { "FAIL" }, names[i], on.streets, on.bare, off.streets);
    }
    if bad == 0 {
        println!("ALL PASS");
    } else {
        println!("{} FAILED", bad);
        std::process::exit(1);
    }
}
