// civiccheck - the public buildings of the survival world (worldgen::civic, worldgen::outposts; worldlib::civic, worldlib::outposts).
// On the first seed it finds every kind, in the grid and in the organic towns and out in the country, plans and furnishes it, builds its
// chunk, and asks for a front door, a flight to every storey and supplies; then how rare the country sites are on four seeds.
// The shop and the diner (worldlib::premises) are also laid out on lots of every size: no piece in a wall, a doorway or before a window,
// every room and every piece that holds things can be got to from the front door, and there is an aisle of 60 to each inner door. The
// open house's windows and outer doors must be where the plan, which the closed house is drawn from, has them.
use worldgen::civic::{DINER, SHOP};
use worldgen::furnish::{floor_geo, rect, FloorGeo, Piece, Rect};
use worldgen::hash::Seed;
use worldgen::houseplan::{HousePlan, OPEN_INNER, OPEN_WINDOW};
use worldgen::island::{coast_dist, islet, BEACH, DEFAULT_RADIUS, ISLETS, ISLET_AIR, ISLET_BASE, ISLET_NONE};
use worldgen::colour::Look;
use worldgen::terrain::{Ctx, Cache};
use worldgen::outposts::{site, Site, BASE, MEMORIAL, WATCH, WATER};
use worldlib::chunk;
use worldlib::game::SEEDS;
use worldlib::gfx::Pal;
use worldlib::doors::Doors;
use worldlib::housewalk::{fits, HouseWalk, PlanSlot};
use worldlib::outposts;
use worldlib::premises;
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
    let (mut least, mut most) = (1000, 0);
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
        least = least.min(n);
        most = most.max(n);
        if n > 0 {
            some += 1;
        }
    }
    println!("kind {} supplies: {} of 200 have some, {} things in all, {} to {} in one", civic, some, all, least, most);
    let fits = if civic == SHOP { least >= 3 && most <= 6 } else if civic == DINER { least >= 2 && most <= 4 } else { true };
    some > 100 && fits
}

// The walls of a storey less their doorways.
fn solid(geo: &FloorGeo) -> Vec<Rect> {
    let mut out = Vec::new();
    for w in geo.walls.iter() {
        let mut parts = vec![if w.along_x { (w.r.x0, w.r.x1) } else { (w.r.y0, w.r.y1) }];
        for h in geo.holes.iter() {
            let across = if w.along_x { h.t0 < w.r.y1 && h.t1 > w.r.y0 } else { h.t0 < w.r.x1 && h.t1 > w.r.x0 };
            if !h.door || h.along_x != w.along_x || !across {
                continue;
            }
            let mut left = Vec::new();
            for p in parts.iter() {
                if h.lo > p.0 {
                    left.push((p.0, p.1.min(h.lo)));
                }
                if h.hi < p.1 {
                    left.push((p.0.max(h.hi), p.1));
                }
            }
            parts = left;
        }
        for p in parts.iter() {
            out.push(if w.along_x { rect(p.0, w.r.y0, p.1, w.r.y1) } else { rect(w.r.x0, p.0, w.r.x1, p.1) });
        }
    }
    out
}

fn away(r: &Rect, x: f64, y: f64) -> f64 {
    let dx = x - x.max(r.x0).min(r.x1);
    let dy = y - y.max(r.y0).min(r.y1);
    (dx * dx + dy * dy).sqrt()
}

const STEP: f64 = 3.0;

// The places a disc of radius `body` can get to from (x, y) in a house w by d.
fn reached(walls: &Vec<Rect>, pieces: &Vec<Piece>, w: f64, d: f64, body: f64, x: f64, y: f64) -> Vec<(f64, f64)> {
    let (nx, ny) = ((w / STEP) as usize + 1, (d / STEP) as usize + 1);
    let free = |i: usize, j: usize| {
        let (px, py) = (i as f64 * STEP, j as f64 * STEP);
        px > 0.0 && py > 0.0 && px < w && py < d && walls.iter().all(|r| away(r, px, py) >= body) && pieces.iter().all(|p| !p.blocks || away(&p.rect(), px, py) >= body)
    };
    let mut seen = vec![false; nx * ny];
    let mut todo = vec![((x / STEP).round() as usize, (y / STEP).round() as usize)];
    let mut out = Vec::new();
    while let Some((i, j)) = todo.pop() {
        if i >= nx || j >= ny || seen[j * nx + i] || !free(i, j) {
            continue;
        }
        seen[j * nx + i] = true;
        out.push((i as f64 * STEP, j as f64 * STEP));
        todo.push((i + 1, j));
        todo.push((i, j + 1));
        if i > 0 {
            todo.push((i - 1, j));
        }
        if j > 0 {
            todo.push((i, j - 1));
        }
    }
    out
}

// The open house's holes in its outer walls against the plan's openings, which worldlib::premises draws the closed house from.
fn holes(walk: &HouseWalk, plan: &HousePlan) -> String {
    let s = &walk.spec;
    let mut outer = 0;
    for o in plan.floors[0].openings.iter() {
        if o.kind == OPEN_INNER {
            continue;
        }
        outer += 1;
        let (start, scale) = if o.along_i { (s.shift - s.w * 0.5, s.w / plan.cw as f64) } else { (s.front_b - s.d, s.d / plan.ch as f64) };
        let (lo, hi) = (start + o.from * scale, start + o.to * scale);
        let street = o.along_i && o.at > 0.0;
        let (low, top) = if !street { (44.0, 82.0) } else if s.civic == SHOP { (40.0, 108.0) } else { (44.0, 102.0) };
        let found = walk.cuts.iter().any(|c| {
            if c.along_i != o.along_i || c.side < 0 {
                return false;
            }
            if o.kind == OPEN_WINDOW {
                !c.door && (c.lo - lo).abs() < 0.5 && (c.hi - hi).abs() < 0.5 && c.z0 == s.base + low && c.z1 == s.base + top
            } else {
                c.door && ((c.lo + c.hi) - (lo + hi)).abs() < 1.0
            }
        });
        if !found {
            return format!("no hole in the open house for the opening at {:.0} to {:.0}", lo, hi);
        }
    }
    let cut = walk.cuts.iter().filter(|c| c.side >= 0).count();
    if cut != outer {
        return format!("{} holes in the outer walls, {} openings", cut, outer);
    }
    String::new()
}

// The shop and the diner on lots of every size a town has, and a little beyond.
fn layouts(seed: &Seed) -> bool {
    let mut ok = true;
    let mut cache = Cache::new();
    let ctx = Ctx::new(seed, &mut cache, 0, 0);
    for civic in [SHOP, DINER] {
        let (mut lots, mut bad, mut fewest, mut most) = (0, 0, 10000, 0);
        for w in [512.0, 560.0, 620.0, 680.0, 740.0, 800.0] {
            for d in [320.0, 360.0, 400.0, 460.0, 520.0, 580.0, 620.0] {
                let s = premises::spec(HouseSpec { civic: civic, lcx: 0.0, lcy: 0.0, fx: 0.0, fy: 1.0, w: w, d: d, front_b: d * 0.5, shift: 0.0, storeys: 1, wi: 0, ri: 0, pitched: false, ridge_lat: false, base: 0.0, door_side: 0 });
                let mut slot = PlanSlot::new(seed, &s, 0, 0);
                while !slot.ready() {
                    slot.furnish_next(seed, &s);
                }
                lots += 1;
                let geo = floor_geo(&slot.plan, w, d, 0);
                let walls = solid(&geo);
                let walk = HouseWalk::new(&ctx, &s, &slot.plan, s.base, true, &Doors { worked: true, full: 1.0, list: Vec::new() });
                let mut wrong = holes(&walk, &slot.plan);
                fewest = fewest.min(slot.pieces.len());
                most = most.max(slot.pieces.len());
                for i in 0..slot.pieces.len() {
                    let p = slot.pieces[i];
                    // (in another piece, or out of the house)
                    let said = slot.trouble(i, p);
                    if !said.is_empty() {
                        wrong = format!("piece {} of kind {} at {:.0} {:.0}: trouble {}", i, p.kind, p.x, p.y, said[0].code);
                    }
                    if geo.walls.iter().any(|q| q.r.hits(&p.rect())) {
                        wrong = format!("piece {} of kind {} at {:.0} {:.0} is in a wall", i, p.kind, p.x, p.y);
                    }
                    for h in geo.holes.iter() {
                        let near = if h.door { 28.0 } else { 14.0 };
                        let z = if h.along_x { rect(h.lo, h.t0 - near, h.hi, h.t1 + near) } else { rect(h.t0 - near, h.lo, h.t1 + near, h.hi) };
                        if (h.door || p.height >= 26.0) && z.hits(&p.rect()) {
                            wrong = format!("piece {} of kind {} at {:.0} {:.0} is before a {}", i, p.kind, p.x, p.y, if h.door { "door" } else { "window" });
                        }
                    }
                }
                let from = (w * 0.5, d - 42.0);
                let walked = reached(&walls, &slot.pieces, w, d, 14.0, from.0, from.1);
                for r in 0..slot.plan.floors[0].rooms.len() {
                    if !walked.iter().any(|p| slot.plan.floors[0].room_at(p.0 * slot.plan.cw as f64 / w, p.1 * slot.plan.ch as f64 / d, slot.plan.cw, slot.plan.ch) == r as i32) {
                        wrong = format!("room {} cannot be got to", r);
                    }
                }
                for i in 0..slot.pieces.len() {
                    let p = slot.pieces[i];
                    if survival::loot::searchable(p.kind) && !walked.iter().any(|q| away(&p.rect(), q.0, q.1) < 30.0) {
                        wrong = format!("piece {} of kind {} at {:.0} {:.0} cannot be got at", i, p.kind, p.x, p.y);
                    }
                }
                // an aisle of 60: from inside the front door to before each inner door, on the street side of it
                let wide = reached(&walls, &slot.pieces, w, d, 29.5, from.0, from.1);
                for h in geo.holes.iter() {
                    if h.door && h.side < 0 && !wide.iter().any(|q| (q.0 - (h.lo + h.hi) * 0.5).abs() < 12.0 && q.1 > h.t1 && q.1 < h.t1 + 36.0) {
                        wrong = format!("no aisle of 60 to the door at {:.0}", (h.lo + h.hi) * 0.5);
                    }
                }
                if !wrong.is_empty() {
                    if bad < 4 {
                        println!("  kind {} {} by {}: {}", civic, w, d, wrong);
                    }
                    bad += 1;
                }
            }
        }
        println!("kind {} laid out on {} lots, {} to {} pieces: {} wrong", civic, lots, fewest, most, bad);
        ok = ok && bad == 0;
    }
    ok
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
    ok = layouts(&seed) && ok;
    for organic in [false, true] {
        seed.grown = organic; // as the game has them
        let mut cache = Cache::new();
        cache.air.on = true;
        cache.towns.organic = organic;
        let mut counts = [0; 7];
        let mut premises_found = [0; 2]; // shops and diners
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
                    if premises::is(lots[i].civic) {
                        premises_found[(lots[i].civic - SHOP) as usize] += 1;
                        if !check(&seed, &mut cache, &lots[i], x, y) {
                            println!("FAIL kind {} at {} {}", k, lots[i].lcx, lots[i].lcy);
                            ok = false;
                        }
                    }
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
        println!("organic {} shops {} diners {}", organic, premises_found[0], premises_found[1]);
        if premises_found[0] < 1 || premises_found[1] < 1 {
            println!("FAIL no shop or no diner");
            ok = false;
        }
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
