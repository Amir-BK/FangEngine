// civiccheck - the public buildings of the survival world (worldgen::civic, worldgen::outposts; worldlib::civic, worldlib::outposts).
// On the first seed it finds every kind, in the grid and in the organic towns and out in the country, plans and furnishes it, builds its
// chunk, and asks for a front door, a flight to every storey and supplies; then how rare the country sites are on four seeds.
use worldgen::hash::Seed;
use worldgen::island::{coast_dist, islet, BEACH, DEFAULT_RADIUS, ISLETS, ISLET_AIR, ISLET_BASE, ISLET_NONE};
use worldgen::colour::Look;
use worldgen::terrain::{Ctx, Cache};
use worldgen::outposts::{site, Site, BASE, MEMORIAL, WATCH, WATER};
use worldlib::chunk;
use worldlib::game::SEEDS;
use worldlib::gfx::Pal;
use worldlib::doors::Doors;
use worldlib::housewalk::{fits, PlanSlot};
use worldlib::outposts;
use worldlib::survive_loot::room_things;
use worldlib::town::{openable_lots, HouseSpec};

// What the far view draws of a site (outposts::pieces) must be in the site's own chunks, vertex for vertex, and be there at all.
fn afar(seed: &Seed, cache: &mut Cache, s: &Site) -> bool {
    let pal = Pal::new();
    let mut all = 0;
    let mut lost = 0;
    let mut top = 0.0f32;
    let list = outposts::pieces(*s, &pal);
    for p in list.iter() {
        let c = chunk::build(seed, cache, &Look::new(), &pal, p.cx, p.cy, false);
        let mut own: Vec<(u32, u32, u32)> = c.land.positions.iter().map(|v| (v.x.to_bits(), v.y.to_bits(), v.z.to_bits())).collect();
        own.sort();
        for v in p.batch.positions.iter() {
            all += 1;
            top = top.max(v.y);
            if own.binary_search(&(v.x.to_bits(), v.y.to_bits(), v.z.to_bits())).is_err() {
                lost += 1;
            }
        }
    }
    println!("  from afar: {} chunks, {} vertices, {} not the chunks' own, {:.0} units high", list.len(), all, lost, top * 100.0 - s.z as f32);
    lost == 0 && (all > 0 || s.kind == WATCH)
}

// Of 200 houses with this plan, how many hold anything, and how many things there are in all.
fn supplies(slot: &PlanSlot, civic: u8) -> bool {
    let mut some = 0;
    let mut all = 0;
    let mut out = Vec::new();
    for house in 0..200u32 {
        let mut n = 0;
        for floor in 0..slot.plan.floors.len() {
            for room in 0..slot.plan.floors[floor].rooms.len() {
                room_things(house * 7919 + 1, &slot.pieces, floor, room, slot.plan.floors[floor].rooms[room].kind, &mut out);
                n += out.len();
            }
        }
        all += n;
        if n > 0 {
            some += 1;
        }
    }
    println!("kind {} supplies: {} of 200 have some, {} things in all", civic, some, all);
    some > 100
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
        let mut near = [0; 17];
        let mut all = [0; 17];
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
        println!("{} sites nuclear, lab, prison, base, watch, water: within 3 km {:?}, 6 km {:?}", SEEDS[n], &near[5..11], &all[5..11]);
        // The same seed as the survival game's island: every site stands on dry land, and there are still some of them.
        seed.island = DEFAULT_RADIUS;
        let mut isle = [0; 17];
        let mut bases = [0; ISLETS]; // on each islet
        for j in -62..62 {
            for i in -62..62 {
                if let Some(s) = site(&seed, &mut cache, i, j) {
                    isle[s.kind as usize] += 1;
                    for k in 0..ISLETS {
                        let e = islet(seed.sh, seed.island, k);
                        if e.kind != ISLET_NONE && s.kind == BASE && ((s.x - e.x) * (s.x - e.x) + (s.y - e.y) * (s.y - e.y)).sqrt() < e.r {
                            bases[k] += 1;
                        }
                    }
                    for c in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                        if coast_dist(&seed, s.x + s.half * c.0, s.y + s.half * c.1) < BEACH {
                            println!("FAIL a site of kind {} at {} {} reaches the beach", s.kind, s.x, s.y);
                            ok = false;
                        }
                    }
                }
            }
        }
        println!("{} on the island: {:?}", SEEDS[n], &isle[5..11]);
        if all[MEMORIAL as usize] != 1 || isle[MEMORIAL as usize] != 1 || isle[5] != 1 || isle[9] < 3 {
            ok = false;
        }
        // The small islands: those made for a base have one, and those made for a village have it and its airfield.
        for k in 0..ISLETS {
            let e = islet(seed.sh, seed.island, k);
            if e.kind == ISLET_NONE {
                continue;
            }
            let mut field = false;
            let mut relaxed = 0;
            if e.kind == ISLET_AIR {
                let tx = (e.x / 38400.0).round() as i32;
                let ty = (e.y / 38400.0).round() as i32;
                let t = cache.towns.town(&seed, tx, ty);
                let af = cache.air.get(&seed, &mut cache.towns, &mut cache.lakes, &t);
                field = t.ok && af.ok;
                relaxed = af.relaxed;
            }
            println!("  islet {} kind {} at {} {} reach {}: bases {}, airfield {} (rules {})", k, e.kind, e.x, e.y, e.r, bases[k], field, relaxed);
            if (e.kind == ISLET_AIR && !field) || (e.kind >= ISLET_BASE && bases[k] == 0) {
                println!("FAIL the islet has not what it was made for");
                ok = false;
            }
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
    let mut ok = density();
    for organic in [false, true] {
        seed.grown = organic; // as the game has them
        let mut cache = Cache::new();
        cache.air.on = true;
        cache.towns.organic = organic;
        let mut counts = [0; 7];
        let mut signs = [0; 7];
        let mut water = [0; 4];
        for y in -13..14 {
            for x in -13..14 {
                let ctx = Ctx::new(&seed, &mut cache, x, y);
                let mut lots = Vec::new();
                openable_lots(&ctx, x, y, &mut lots);
                let mut props = Vec::new();
                worldlib::townprops::list_props(&ctx, x, y, &mut props);
                for p in props.iter() {
                    if p.kind == worldlib::townprops::PROP_PUMP || p.kind == worldlib::townprops::PROP_WELL {
                        let id = (p.kind - worldlib::townprops::PROP_PUMP) as usize * 2 + p.tint as usize;
                        if water[id] == 0 {
                            println!("water {} at {} {} height {} facing {} {}", id, p.x, p.y, ctx.ground(p.x, p.y), p.uy, -p.ux);
                        }
                        water[id] += 1;
                    }
                    if p.kind == worldlib::townprops::PROP_SIGN && p.tint >= 3 {
                        if signs[p.tint as usize] == 0 {
                            println!("sign {} at {} {} height {} facing {} {}", p.tint, p.x, p.y, ctx.ground(p.x, p.y), p.ux, p.uy);
                        }
                        signs[p.tint as usize] += 1;
                    }
                }
                let mut parks = Vec::new();
                worldlib::parks::lots(&ctx, &mut parks);
                for i in 0..parks.len() {
                    let s = parks[i];
                    let (px, py) = worldlib::town::house_centre(&s);
                    if (px / 1000.0).floor() as i32 != x || (py / 1000.0).floor() as i32 != y {
                        continue;
                    }
                    counts[if s.civic == worldgen::civic::SQUARE { 5 } else { 6 }] += 1;
                    println!("park {} centre {} {} height {} facing {} {}", s.civic, px, py, s.base, s.fx, s.fy);
                    let mut mesh = fang::batch::Batch::new();
                    let mut obs = Vec::new();
                    let mut keep = Vec::new();
                    worldlib::parks::add(&mut mesh, &ctx, &Pal::new(), &mut obs, &mut keep, x, y, true);
                    if mesh.triangle_count() < 100 || obs.len() < 5 || keep.is_empty() || !worldlib::town::house_gone(&ctx.edits, &s) {
                        ok = false;
                    }
                }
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
        println!("organic {} counts {:?} signs {:?}", organic, counts, signs);
        println!("pumps and wells {:?}", water);
        if water[0] + water[1] == 0 || water[2] + water[3] == 0 || (!organic && water.iter().any(|n| *n == 0)) {
            ok = false;
        }
        if (organic && signs[6] == 0) || (!organic && (signs[3] == 0 || signs[4] == 0 || signs[5] == 0)) {
            ok = false;
        }
        for k in 1..7 {
            if counts[k] != 1 {
                ok = false;
            }
        }
    }
    seed.grown = false;
    let mut cache = Cache::new();
    cache.air.on = true;
    let mut seen = [false; 11];
    for r in 0i32..80 {
        for j in -r..r+1 {
            for i in -r..r+1 {
                if i.abs().max(j.abs()) != r {
                    continue;
                }
                if let Some(s) = site(&seed, &mut cache, i, j) {
                    if s.kind == MEMORIAL {
                        println!("memorial {} {} {}", s.x, s.y, s.z);
                        let cx = (s.x/1000.0).floor() as i32;
                        let cy = (s.y/1000.0).floor() as i32;
                        let chunk = chunk::build(&seed, &mut cache, &Look::new(), &Pal::new(), cx, cy, false);
                        if !chunk.obs.iter().any(|o| o.top > s.z + 2700.0) {
                            ok = false;
                        }
                        ok = afar(&seed, &mut cache, &s) && ok;
                        continue;
                    }
                    if seen[s.kind as usize] {
                        continue;
                    }
                    seen[s.kind as usize] = true;
                    println!("site {} {} {} {}", s.kind, s.x, s.y, s.z);
                    ok = afar(&seed, &mut cache, &s) && ok;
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
