// streetcheck - what the streets of the richer look (worldlib's street.rs) must keep:
//   lift    walkers and cars stand where they stood: the road heights are the same with the look on and off
//   data    every corner of a street, kerb or verge triangle carries the road's data (it is in the batch's smooth lists)
//   seam    two chunks give the ground nearly the same colour at the corners they share (beside a road it once changed in a straight line)
// over lattice and organic towns, hills, a road out of town, and an island town where a gravel road comes in.
// Build: bash tools/wsl.sh EXAMPLES=streetcheck tools/build-rustc.sh, then build/streetcheck-rustc (in WSL).
use worldlib::mats::{MAT_KERB, MAT_STREET, MAT_VERGE};
use fang::color::Color;
use worldlib::game::SEEDS;
use worldlib::world::World;

// How far apart (of 255) two chunks' colours of a shared corner may be. Not zero: a chunk's height field ends at its border, so smooth_ground takes a
// slope there for about half as steep, and the slope tints the ground: up to 7 in these areas. The fault this looks for made it 13 to 17.
const STEP: i32 = 8;
const REACH: i32 = 4; // chunks each way from an area's middle

struct Seen {
    lift: Vec<u8>,
    streets: u32, // triangles of the three street materials
    bare: u32,    // of them, those with a corner outside the smooth lists
    shared: u32,  // ground corners that two chunks share
    seams: u32,   // of them, those the two chunks colour differently
    step: i32,    // the largest such difference in a channel, of 255
}

// The ground colours of two chunks at the corner they share.
fn meet(s: &mut Seen, a: Color, b: Color) {
    s.shared += 1;
    let d = ((a.r as i32) - (b.r as i32)).abs().max(((a.g as i32) - (b.g as i32)).abs()).max(((a.b as i32) - (b.b as i32)).abs());
    if d > 0 {
        s.seams += 1;
    }
    s.step = s.step.max(d);
}

fn look_at(x: f64, y: f64, organic: bool, relief: bool, island: bool, rich: bool) -> Seen {
    let mut w = World::with_max(SEEDS[0], REACH + 3);
    if relief {
        w.set_relief(true);
    }
    if island {
        w.set_island(worldgen::island::DEFAULT_RADIUS);
        w.set_roads(true);
    }
    w.set_organic(organic);
    w.set_rich(rich);
    w.radius = REACH + 3;
    let cx = (x / 1000.0).floor() as i32;
    let cy = (y / 1000.0).floor() as i32;
    w.stream(cx, cy, REACH + 2, 0);
    let mut s = Seen { lift: Vec::new(), streets: 0, bare: 0, shared: 0, seams: 0, step: 0 };
    for dy in -REACH..(REACH + 1) {
        for dx in -REACH..(REACH + 1) {
            let c = match w.get(cx + dx, cy + dy) {
                Some(i) => &w.slots[i],
                None => continue,
            };
            for &v in c.lift.iter() {
                s.lift.push(v);
            }
            if rich {
                if let Some(e) = w.get(cx + dx + 1, cy + dy) {
                    let e = &w.slots[e];
                    for q in 0..11 {
                        meet(&mut s, c.gcol[q * 11 + 10], e.gcol[q * 11]);
                    }
                }
                if let Some(e) = w.get(cx + dx, cy + dy + 1) {
                    let e = &w.slots[e];
                    for q in 0..11 {
                        meet(&mut s, c.gcol[110 + q], e.gcol[q]);
                    }
                }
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
    let names = ["lattice", "organic", "lattice-hills", "organic-hills", "out-of-town", "island-gate"];
    let areas: [(f64, f64, bool, bool, bool); 6] = [
        (0.0, 0.0, false, false, false),
        (0.0, 0.0, true, false, false),
        (1613390.0, -274665.0, false, true, false),
        (1613390.0, -274665.0, true, true, false),
        (14000.0, 0.0, false, false, false),
        (-125704.0, -197844.0, true, true, true),
    ];
    let mut bad = 0;
    for i in 0..6 {
        let (x, y, organic, relief, island) = areas[i];
        let off = look_at(x, y, organic, relief, island, false);
        let on = look_at(x, y, organic, relief, island, true);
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
        let seam_ok = on.shared > 0 && on.step <= STEP;
        if !seam_ok {
            bad += 1;
        }
        if !lift_ok {
            bad += 1;
        }
        if !data_ok {
            bad += 1;
        }
        println!("{} {}.lift road heights as with the look off: {} of {} cells differ", if lift_ok { "PASS" } else { "FAIL" }, names[i], moved, off.lift.len());
        println!("{} {}.data street corners carry their data: {} triangles, {} without; {} with the look off", if data_ok { "PASS" } else { "FAIL" }, names[i], on.streets, on.bare, off.streets);
        println!("{} {}.seam neighbours colour the ground they share alike: {} corners, {} differ, by up to {} of 255", if seam_ok { "PASS" } else { "FAIL" }, names[i], on.shared, on.seams, on.step);
    }
    if bad == 0 {
        println!("ALL PASS");
    } else {
        println!("{} FAILED", bad);
        std::process::exit(1);
    }
}
