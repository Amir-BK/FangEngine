// civiccheck - the public buildings of the survival world (worldgen::civic, worldgen::outposts; worldlib::civic, worldlib::outposts).
// On the first seed it finds every kind, in the grid and in the organic towns and out in the country, plans and furnishes it, builds its
// chunk, and asks for a front door, a flight to every storey and supplies; then how rare the country sites are on four seeds.
use survival::item;
use worldgen::hash::Seed;
use worldgen::island::{coast_dist, BEACH, DEFAULT_RADIUS};
use worldgen::colour::Look;
use worldgen::terrain::{Ctx, Cache};
use worldgen::outposts::{site, WATER};
use worldlib::chunk;
use worldlib::game::SEEDS;
use worldlib::gfx::Pal;
use worldlib::doors::Doors;
use worldlib::housewalk::{fits, PlanSlot};
use worldlib::survive_loot::room_things;
use worldlib::town::{openable_lots, HouseSpec};

// Of 200 houses with this plan, how many hold anything, and how many things there are in all; and of a police station or a base, how
// many hold a submachine gun: some, and not most.
fn supplies(slot: &PlanSlot, civic: u8) -> bool {
    let mut some = 0;
    let mut all = 0;
    let mut armed = 0;
    let mut out = Vec::new();
    for house in 0..200u32 {
        let mut n = 0;
        let mut smg = false;
        for floor in 0..slot.plan.floors.len() {
            for room in 0..slot.plan.floors[floor].rooms.len() {
                room_things(house * 7919 + 1, &slot.pieces, floor, room, slot.plan.floors[floor].rooms[room].kind, &mut out);
                n += out.len();
                for i in 0..out.len() {
                    smg = smg || out[i].stack.item == item::SMG;
                }
            }
        }
        all += n;
        if smg {
            armed += 1;
        }
        if n > 0 {
            some += 1;
        }
    }
    println!("kind {} supplies: {} of 200 have some, {} things in all, {} hold a submachine gun", civic, some, all, armed);
    let may = civic == worldgen::civic::POLICE || civic == worldgen::outposts::BASE;
    some > 100 && (if may { armed > 0 && armed < 120 } else { armed == 0 })
}

fn check(seed: &Seed, cache: &mut Cache, s: &HouseSpec, x: i32, y: i32) -> bool {
    let mut slot = PlanSlot::new(seed, s, x, y);
    while !slot.ready() {
        slot.furnish_next(seed, s);
    }
    if !fits(s, &slot.plan) || slot.pieces.is_empty() || !supplies(&slot, s.civic) {
        return false;
    }
    let mut pal = Pal::new();
    pal.rich = true;
    let mut doors = Doors::none();
    doors.worked = true;
    let mut plans = Vec::new();
    plans.push(slot);
    let mut others = Vec::new();
    openable_lots(&Ctx::new(seed, cache, x, y), x, y, &mut others);
    for i in 0..others.len() {
        let other = &others[i];
        if other.lcx != s.lcx || other.lcy != s.lcy {
            let mut extra = PlanSlot::new(seed, other, x, y);
            while !extra.ready() {
                extra.furnish_next(seed, other);
            }
            plans.push(extra);
        }
    }
    let c = chunk::build_with(seed, cache, &Look::new(), &pal, x, y, true, true, true, &plans, &doors);
    for i in 0..c.open.len() {
        let h = &c.open[i];
        if h.spec.lcx == s.lcx && h.spec.lcy == s.lcy {
            println!("kind {} lot {} {} base {} facing {} {} front {} width {} floors {} doors {}", s.civic, s.lcx, s.lcy, s.base, s.fx, s.fy, s.front_b, s.w, s.storeys, h.doors.len());
            return h.doors.iter().any(|d| h.cuts[d.cut].front) && h.stairs.len()+1 == h.storeys;
        }
    }
    false
}

// How many sites of each kind there are within 3 km and within 6 km of the start. The big ones have to stay rare, and the towers and
// bases have to be there to be found.
fn density() -> bool {
    let mut ok = true;
    for n in 0..SEEDS.len().min(4) {
        let mut seed = Seed::new(SEEDS[n]);
        seed.civic = true;
        seed.relief = true;
        let mut cache = Cache::new();
        cache.air.on = true;
        let mut near = [0; 11];
        let mut all = [0; 11];
        for j in -25..25 {
            for i in -25..25 {
                if let Some(s) = site(&seed, &mut cache, i, j) {
                    let d = (s.x * s.x + s.y * s.y).sqrt();
                    if d < 100000.0 {
                        near[s.kind as usize] += 1;
                    }
                    if d < 200000.0 {
                        all[s.kind as usize] += 1;
                    }
                }
            }
        }
        println!("{} sites nuclear, lab, prison, base, watch, water: within 3 km {:?}, 6 km {:?}", SEEDS[n], &near[5..], &all[5..]);
        // The same seed as the survival game's island: every site stands on dry land, and there are still some of them.
        seed.island = DEFAULT_RADIUS;
        let mut isle = [0; 11];
        for j in -25..25 {
            for i in -25..25 {
                if let Some(s) = site(&seed, &mut cache, i, j) {
                    isle[s.kind as usize] += 1;
                    for c in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                        if coast_dist(&seed, s.x + s.half * c.0, s.y + s.half * c.1) < BEACH {
                            println!("FAIL a site of kind {} at {} {} reaches the beach", s.kind, s.x, s.y);
                            ok = false;
                        }
                    }
                }
            }
        }
        println!("{} on the island: {:?}", SEEDS[n], &isle[5..]);
        if isle[5] != 1 || isle[9] < 3 {
            ok = false;
        }
        if all[5] > 3 || all[8] < 2 || all[8] > 20 || all[9] < 5 || all[10] < 3 {
            ok = false;
        }
    }
    ok
}

fn main() {
    let mut seed = Seed::new(SEEDS[0]);
    seed.civic = true;
    seed.relief = true;
    let mut cache = Cache::new();
    cache.air.on = true;
    let mut ok = density();
    for organic in [false, true] {
        cache.towns.organic = organic;
        let mut counts = [0; 5];
        for y in -13..14 {
            for x in -13..14 {
                let ctx = Ctx::new(&seed, &mut cache, x, y);
                let mut lots = Vec::new();
                openable_lots(&ctx, x, y, &mut lots);
                for i in 0..lots.len() {
                    let k = lots[i].civic as usize;
                    if k > 0 && k < 5 {
                        counts[k] += 1;
                        if !check(&seed, &mut cache, &lots[i], x, y) {
                            ok = false;
                        }
                    }
                }
            }
        }
        println!("organic {} counts {:?}", organic, counts);
        for k in 1..5 {
            if counts[k] != 1 {
                ok = false;
            }
        }
    }
    cache.towns.organic = false;
    let mut seen = [false; 11];
    for r in 0i32..80 {
        for j in -r..r+1 {
            for i in -r..r+1 {
                if i.abs().max(j.abs()) != r {
                    continue;
                }
                if let Some(s) = site(&seed, &mut cache, i, j) {
                    if seen[s.kind as usize] {
                        continue;
                    }
                    seen[s.kind as usize] = true;
                    println!("site {} {} {} {}", s.kind, s.x, s.y, s.z);
                    let mut blocks = Vec::new();
                    s.buildings(&mut blocks);
                    if blocks.is_empty() && s.kind != WATER {
                        ok = false;
                    }
                    for k in 0..blocks.len() {
                        let l = blocks[k];
                        let x = (l.x/1000.0).floor() as i32;
                        let y = (l.y/1000.0).floor() as i32;
                        let ctx = Ctx::new(&seed, &mut cache, x, y);
                        let mut lots = Vec::new();
                        openable_lots(&ctx, x, y, &mut lots);
                        let mut found = false;
                        for n in 0..lots.len() {
                            if lots[n].lcx == l.x && lots[n].lcy == l.y {
                                found = check(&seed, &mut cache, &lots[n], x, y);
                            }
                        }
                        if !found {
                            ok = false;
                        }
                    }
                }
            }
        }
        if seen[5..].iter().all(|v| *v) {
            break;
        }
    }
    if !ok || !seen[5..].iter().all(|v| *v) {
        println!("FAIL civic buildings");
        std::process::exit(1);
    }
    println!("ALL PASS");
}
