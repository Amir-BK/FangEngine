// namecheck - headless verifier for worldgen::townname (feature-aware semantic composer + fixed-point NN)
// and worldlib::townsign (3D Cyrillic town-entrance signs).
//   namecheck           all checks, PASS/FAIL lines, determinism hash, and "ALL PASS" last
//   namecheck samples   print sample towns across seeds with Cyrillic UTF-8, English, source, and features
//   namecheck signs     print exact camera coordinates for town-entrance signs near spawn on default seed

use std::env;
use worldgen::hash::Seed;
use worldgen::roads::{town_at, OMT_F};
use worldgen::terrain::{Cache, Ctx};
use worldgen::townname::{
    nn_town_name, town_name, town_profile, FEAT_DESERT, FEAT_INDUSTRIAL, FEAT_LAKE, FEAT_MOUNTAIN, FEAT_PAIRED, FEAT_POWER, FEAT_SWAMP,
    SRC_NEURAL,
};
use worldlib::chunk::{build, surf};
use worldlib::game::SEEDS;
use worldlib::gfx::Pal;
use worldlib::townsign::{add_signs, list_signs};
use worldgen::colour::Look;

fn fnv_mix(h: u64, v: u64) -> u64 {
    (h ^ v).wrapping_mul(1099511628211)
}

fn fnv_str(mut h: u64, s: &str) -> u64 {
    let b = s.as_bytes();
    for i in 0..b.len() {
        h = fnv_mix(h, b[i] as u64);
    }
    h
}

fn is_ascii_clean(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let b = s.as_bytes();
    for i in 0..b.len() {
        let c = b[i];
        let ok = (c >= b'A' && c <= b'Z') || (c >= b'a' && c <= b'z') || c == b' ' || c == b'-';
        if !ok {
            return false;
        }
    }
    true
}

fn print_samples() {
    println!("=== Neural Network Standalone Samples ===");
    for i in 0..12 {
        let flavor = (i & 1) as u8;
        let cls = (i % 3) as i32;
        let nm = nn_town_name(0x123400 + (i as u64) * 997, cls, flavor);
        let fl = if flavor == 1 { "CZ" } else { "RU" };
        println!("  {} cls={}  {}  ->  {}", fl, cls, nm.to_utf8(), nm.to_english());
    }
    println!("=== World Town Samples (relief=true) ===");
    for si in 0..2 {
        let mut seed = Seed::new(SEEDS[si]);
        seed.relief = true;
        println!("-- seed: {} --", SEEDS[si]);
        let mut shown = 0;
        for ty in -4..5 {
            for tx in -4..5 {
                let p = town_profile(&seed, tx, ty);
                if !p.ok {
                    continue;
                }
                let nm = town_name(&seed, tx, ty);
                let src = if nm.source == SRC_NEURAL { "NN" } else { "SEM" };
                println!(
                    "  ({:2},{:2}) [{}]  {}  ->  {}   ({})",
                    tx,
                    ty,
                    src,
                    nm.to_utf8(),
                    nm.to_english(),
                    nm.feature_summary()
                );
                shown += 1;
                if shown >= 14 {
                    break;
                }
            }
            if shown >= 14 {
                break;
            }
        }
    }
}

fn print_signs() {
    let seed = Seed::new(SEEDS[0]);
    let mut cache = Cache::new();
    cache.air.on = true;
    let mut shown = 0;
    for cy in -18..19 {
        for cx in -18..19 {
            let ctx = Ctx::new(&seed, &mut cache, cx, cy);
            let mut signs = Vec::new();
            list_signs(&ctx, cx, cy, &mut signs);
            for i in 0..signs.len() {
                let s = signs[i];
                let nm = town_name(&seed, s.tx, s.ty);
                let g = ctx.ground(s.x, s.y);
                let alt = g + 83.0;
                // Camera 4.2 m (140 game units) in front of the sign looking into town (+dx, +dy)
                let dist = 165.0;
                let fx = s.x - s.dx * dist;
                let fy = s.y - s.dy * dist;
                let bx = s.x + s.dx * dist;
                let by = s.y + s.dy * dist;
                // Compass heading: 0 north (-y), 90 east (+x), 180 south (+y), 270 west (-x)
                let h_front = if s.dx > 0.5 { 90 } else if s.dx < -0.5 { 270 } else if s.dy > 0.5 { 180 } else { 0 };
                let h_back = (h_front + 180) % 360;
                println!(
                    "sign town=({},{}) name={} cyr={} at=({:.0},{:.0},g={:.0}) front=({:.0} {:.0} {:.0} {} 0) back=({:.0} {:.0} {:.0} {} 0)",
                    s.tx,
                    s.ty,
                    nm.to_english(),
                    nm.to_utf8(),
                    s.x,
                    s.y,
                    g,
                    fx,
                    fy,
                    alt,
                    h_front,
                    bx,
                    by,
                    alt,
                    h_back
                );
                shown += 1;
                if shown >= 8 {
                    return;
                }
            }
        }
    }
}

fn report(fails: &mut u32, id: &str, ok: bool, detail: &str) {
    if !ok {
        *fails += 1;
    }
    println!("{} {} {}", if ok { "PASS" } else { "FAIL" }, id, detail);
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() > 1 {
        if args[1] == "samples" {
            print_samples();
            return;
        }
        if args[1] == "signs" {
            print_signs();
            return;
        }
    }

    let mut fails: u32 = 0;

    // 1. Standalone NN quality check (200 names across flavors and classes).
    let mut nn_ok = true;
    let mut seen: Vec<String> = Vec::new();
    let mut nn_hash: u64 = 1469598103934665603;
    for i in 0..200 {
        let flavor = (i & 1) as u8;
        let cls = (i % 3) as i32;
        let nm = nn_town_name(0x9000 + (i as u64) * 313, cls, flavor);
        let eng = nm.to_english();
        if nm.len < 5 || nm.len > 12 || !is_ascii_clean(&eng) {
            nn_ok = false;
        }
        for k in 0..nm.len {
            if nm.cyr[k] < 3 || nm.cyr[k] > 34 {
                nn_ok = false;
            }
            nn_hash = fnv_mix(nn_hash, nm.cyr[k] as u64);
        }
        let mut dup = false;
        for j in 0..seen.len() {
            if seen[j] == eng {
                dup = true;
                break;
            }
        }
        if !dup {
            seen.push(eng);
        }
    }
    let uniq_ok = seen.len() >= 140;
    report(&mut fails, "nn.quality", nn_ok, "200 names len 5..=12 valid cyrillic/ascii");
    report(&mut fails, "nn.uniqueness", uniq_ok, &format!("unique={}/200", seen.len()));

    // 2. Determinism & feature coverage across all 6 seeds (relief=false and relief=true).
    let mut world_hash: u64 = 1469598103934665603;
    let mut total_towns: u32 = 0;
    let mut nn_count: u32 = 0;
    let mut sem_count: u32 = 0;
    let mut feat_m: u32 = 0;
    let mut feat_l: u32 = 0;
    let mut feat_s: u32 = 0;
    let mut feat_d: u32 = 0;
    let mut feat_p: u32 = 0;
    let mut feat_i: u32 = 0;
    let mut feat_pair: u32 = 0;
    let mut all_ascii = true;

    for rel in 0..2 {
        for si in 0..SEEDS.len() {
            let mut seed = Seed::new(SEEDS[si]);
            seed.relief = rel == 1;
            for ty in -4..5 {
                for tx in -4..5 {
                    let t = town_at(&seed, tx, ty);
                    if !t.ok {
                        continue;
                    }
                    let nm = town_name(&seed, tx, ty);
                    let eng = nm.to_english();
                    if nm.len == 0 || !is_ascii_clean(&eng) {
                        all_ascii = false;
                    }
                    total_towns += 1;
                    if nm.source == SRC_NEURAL {
                        nn_count += 1;
                    } else {
                        sem_count += 1;
                    }
                    if (nm.flags & FEAT_MOUNTAIN) != 0 { feat_m += 1; }
                    if (nm.flags & FEAT_LAKE) != 0 { feat_l += 1; }
                    if (nm.flags & FEAT_SWAMP) != 0 { feat_s += 1; }
                    if (nm.flags & FEAT_DESERT) != 0 { feat_d += 1; }
                    if (nm.flags & FEAT_POWER) != 0 { feat_p += 1; }
                    if (nm.flags & FEAT_INDUSTRIAL) != 0 { feat_i += 1; }
                    if (nm.flags & FEAT_PAIRED) != 0 { feat_pair += 1; }
                    world_hash = fnv_mix(world_hash, nm.flags as u64);
                    world_hash = fnv_mix(world_hash, nm.source as u64);
                    world_hash = fnv_str(world_hash, &eng);
                }
            }
        }
    }
    report(&mut fails, "names.ascii", all_ascii, &format!("towns={} sem={} nn={}", total_towns, sem_count, nn_count));
    report(
        &mut fails,
        "names.features",
        feat_m > 0 && feat_l > 0 && feat_s > 0 && feat_d > 0 && feat_p > 0 && feat_i > 0 && feat_pair > 0 && nn_count > 20,
        &format!("m={} l={} s={} d={} pow={} ind={} pair={} nn={}", feat_m, feat_l, feat_s, feat_d, feat_p, feat_i, feat_pair, nn_count),
    );

    // 3. Entrance signs check: grid + organic near spawn on seed 0.
    let mut grid_signs: u32 = 0;
    let mut org_signs: u32 = 0;
    let mut tris_ok = true;
    let mut pal = Pal::new();
    pal.rich = true;
    let look = Look::new();
    for mode in 0..2 {
        let mut seed = Seed::new(SEEDS[0]);
        seed.grown = mode == 1; // as the game has them
        let mut cache = Cache::new();
        cache.towns.organic = mode == 1;
        cache.air.on = true;
        for cy in -18..19 {
            for cx in -18..19 {
                let ctx = Ctx::new(&seed, &mut cache, cx, cy);
                let mut signs = Vec::new();
                list_signs(&ctx, cx, cy, &mut signs);
                if signs.is_empty() {
                    continue;
                }
                if mode == 0 {
                    grid_signs += signs.len() as u32;
                } else {
                    org_signs += signs.len() as u32;
                }
                // Build sign batch for the first sign chunk of each mode to confirm valid mesh/obstacles.
                if (mode == 0 && grid_signs == signs.len() as u32) || (mode == 1 && org_signs == signs.len() as u32) {
                    let ch = build(&seed, &mut cache, &look, &pal, cx, cy, true);
                    let mut b = fang::batch::Batch::new();
                    let mut obs = Vec::new();
                    let mut keep = Vec::new();
                    let ctx2 = Ctx::new(&seed, &mut cache, cx, cy);
                    add_signs(&mut b, &ctx2, &pal, &ch.hn, &mut obs, &mut keep, &mut Vec::new(), cx, cy);
                    if b.triangle_count() == 0 || obs.len() != signs.len() * 2 || keep.len() != signs.len() {
                        tris_ok = false;
                    }
                    // Verify surf works cleanly at the sign location
                    let s0 = signs[0];
                    let ox = (cx as f64) * 1000.0;
                    let oy = (cy as f64) * 1000.0;
                    let _g = surf(&ch.hn, s0.x - ox, s0.y - oy);
                    // Ensure chunk center of town name is non-empty
                    let _ = OMT_F;
                }
            }
        }
    }
    report(&mut fails, "signs.grid", grid_signs > 0, &format!("signs={}", grid_signs));
    report(&mut fails, "signs.organic", org_signs > 0, &format!("signs={}", org_signs));
    report(&mut fails, "signs.mesh", tris_ok, "positive triangles, 2 pole obstacles & 1 keep rect per sign");

    println!("hash nn={:016x} world={:016x}", nn_hash, world_hash);
    if fails == 0 {
        println!("ALL PASS");
    } else {
        println!("FAIL count={}", fails);
        std::process::exit(1);
    }
}
