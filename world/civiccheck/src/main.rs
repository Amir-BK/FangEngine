// civiccheck - the public buildings of the survival world (worldgen::civic, worldgen::outposts; worldlib::civic, worldlib::outposts).
// On the first seed it finds every kind, in the grid and in the organic towns and out in the country, plans and furnishes it, builds its
// chunk, and asks for a front door, a flight to every storey and supplies; then how rare the country sites are on four seeds.
use survival::item;
// The shop, the diner and the petrol station's kiosk (worldlib::premises) are also laid out on lots of every size: no piece in a wall, a
// doorway or before a window, every room and every piece that holds things can be got to from the front door, and there is an aisle of
// 60 to each inner door. The open house's windows and outer doors must be where the plan, which the closed house is drawn from, has them.
// On four seeds every town's kinds are given out with and without the shops, the diner and the station: nothing that stood before moves,
// and each class of town gets what it should. And before every station found, nothing stands between the street and the pumps.
// The block of flats (worldlib::flats) is laid out on lots of every size too, storey by storey, and held against the houses of three
// storeys for what there is to find in it; on the four seeds only towns have any, one to three, and nothing else moves for them.
// The barns (worldlib::barn) are laid out on lots of their sizes, and on every seed's island each one beside a farmhouse is held against
// the world: level, on dry land, clear of roads, water and other lots, its door to be walked to from a road; and no farmhouse and no road
// sign moves for them.
// The church: church.rs lays it out on lots of every depth and walks it over, loft and belfry too; `kinds` gives the towns out with it
// last: each town and each village of size 5 and more that has a lot it fits on has one, no hamlet has, and nothing moves for it.
// The ski lodge and the cable car of every island: skilift.rs. The bunker under its mountains: bunker.rs. Its large towns: large.rs.
mod bunker;
mod church;
mod large;
mod places;
mod skilift;

use worldgen::civic::{blocks_of_flats, grid_sites, organic_sites, BARN, CHURCH, CHURCH_DEEP, CHURCH_IN, CHURCH_SIZE, CHURCH_WIDE, DINER, FIRE, FLATS, FLATS_DEEP, FLATS_WIDE, UNFLATTED, FUEL, FUEL_DEEP, FUEL_OUT, LODGE, OLDER, ORDER, PLAYGROUND, POLICE, POWER, SCHOOL, SHOP, SQUARE};
use worldgen::roads::{HAMLET, OMT_F, TOWN, VILLAGE};
use worldgen::furnish::{floor_geo, rect, FloorGeo, Piece, Rect};
use worldgen::hash::Seed;
use worldgen::organic::{band_of, rect_seg, rects_overlap};
use worldgen::houseplan::{HousePlan, OPEN_INNER, OPEN_WINDOW};
use worldgen::island::{coast_dist, islet, BEACH, DEFAULT_RADIUS, ISLETS, ISLET_AIR, ISLET_BASE, ISLET_NONE};
use worldgen::colour::Look;
use worldgen::terrain::{Ctx, Cache};
use worldgen::outposts::{site, Site, BASE, MEMORIAL, WATCH, WATER};
use worldlib::barn;
use worldlib::chunk;
use worldlib::game::SEEDS;
use worldlib::gfx::Pal;
use worldlib::doors::Doors;
use worldlib::flats;
use worldlib::housewalk::{fits, HouseWalk, PlanSlot};
use worldlib::outposts;
use worldlib::obstacle::KIND_STAND;
use worldlib::parkedcars::parked_cars;
use worldlib::premises;
use worldlib::townprops::{list_props, PROP_YARD};
use worldlib::survive_loot::things_in;
use worldlib::town::{openable_lots, organic_spec_of, HouseSpec};

const PLANS: usize = 6 + SEEDS.len(); // density to kinds, the church, and the farms of each seed
const PARTS: usize = PLANS + SEEDS.len() + 3; // the plans; the lodge and the places of each seed; the towns of the grid; the organic ones; the country's sites

// Houses with nothing broken in them.
fn unharmed(worked: bool) -> Doors {
    let mut doors = Doors::none();
    doors.worked = worked;
    doors
}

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

// Of 200 houses with this plan, how many hold anything, and how many things there are in all; and of a police station or a base, how
// many hold a submachine gun: some, and not most.
fn supplies(slot: &PlanSlot, civic: u8) -> bool {
    let mut some = 0;
    let mut all = 0;
    let mut armed = 0;
    let (mut least, mut most) = (1000, 0);
    let mut out = Vec::new();
    for house in 0..200u32 {
        let mut n = 0;
        let mut smg = false;
        for floor in 0..slot.plan.floors.len() {
            for room in 0..slot.plan.floors[floor].rooms.len() {
                things_in(civic, house * 7919 + 1, &slot.pieces, floor, room, slot.plan.floors[floor].rooms[room].kind, &mut out);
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
        least = least.min(n);
        most = most.max(n);
        if n > 0 {
            some += 1;
        }
    }
    println!("kind {} supplies: {} of 200 have some, {} things in all, {} to {} in one, {} hold a submachine gun", civic, some, all, least, most, armed);
    let may = civic == POLICE || civic == worldgen::outposts::BASE;
    let guns = if may { armed > 0 && armed < 120 } else { armed == 0 };
    // (with the one garment more that a room may have: survival::loot::garment)
    let fits = if civic == SHOP { least >= 3 && most <= 6 } else if civic == DINER || civic == FUEL || civic == BARN { least >= 2 && most <= 5 } else { true };
    some > 100 && fits && guns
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

// The open house's holes in its outer walls against the plan's openings, which worldlib draws the closed house from.
fn holes(walk: &HouseWalk, plan: &HousePlan) -> String {
    let s = &walk.spec;
    let mut outer = 0;
    for (k, o) in (0..plan.floors.len()).flat_map(|k| plan.floors[k].openings.iter().map(move |o| (k, *o))) {
        if o.kind == OPEN_INNER {
            continue;
        }
        outer += 1;
        let (start, scale) = if o.along_i { (s.shift - s.w * 0.5, s.w / plan.cw as f64) } else { (s.front_b - s.d, s.d / plan.ch as f64) };
        let (lo, hi) = (start + o.from * scale, start + o.to * scale);
        let street = o.along_i && o.at > 0.0 && !worldgen::civic::flats(s.civic) && s.civic != BARN;
        let up = s.level(k as i32) - s.base;
        let (low, top) = if !street { (up + 44.0, up + 82.0) } else if s.civic == SHOP { (40.0, 108.0) } else if s.civic == DINER { (44.0, 102.0) } else { (40.0, 100.0) };
        let found = walk.cuts.iter().any(|c| {
            if c.floor != k || c.along_i != o.along_i || c.side < 0 {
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

// The shop, the diner and the kiosk on lots of every size a town has, and a little beyond.
fn layouts(seed: &Seed) -> bool {
    let mut ok = true;
    let mut cache = Cache::new();
    let ctx = Ctx::new(seed, &mut cache, 0, 0);
    for civic in [SHOP, DINER, FUEL, BARN] {
        let (mut lots, mut bad, mut fewest, mut most) = (0, 0, 10000, 0);
        let wide: &[f64] = if civic == BARN { &[420.0, 440.0, 470.0, 500.0, 530.0, 560.0] } else { &[512.0, 560.0, 620.0, 680.0, 740.0, 800.0] };
        let deep: &[f64] = if civic == BARN { &[340.0, 360.0, 380.0, 400.0, 420.0, 440.0, 460.0] } else { &[320.0, 360.0, 400.0, 460.0, 520.0, 580.0, 620.0] };
        for &w in wide.iter() {
            for &d in deep.iter() {
                let mut s = HouseSpec { civic: civic, lcx: 0.0, lcy: 0.0, fx: 0.0, fy: 1.0, w: w, d: d, front_b: d * 0.5, shift: 0.0, storeys: 1, wi: 0, ri: 0, pitched: false, ridge_lat: false, base: 0.0, door_side: 0 };
                s = if civic == BARN { barn::spec(s) } else { premises::spec(s) };
                let mut slot = PlanSlot::new(seed, &s, 0, 0);
                while !slot.ready() {
                    slot.furnish_next(seed, &s);
                }
                lots += 1;
                let (lot_w, lot_d) = (w, d);
                let (w, d) = (s.w, s.d); // the kiosk is smaller than its lot
                let geo = floor_geo(&slot.plan, w, d, 0);
                let mut walls = solid(&geo);
                if civic == BARN {
                    // the bales and posts, in the plan's places
                    walls.extend(barn::standing(&s).iter().map(|q| rect(q.a0 + w * 0.5, q.f0 + d * 0.5, q.a1 + w * 0.5, q.f1 + d * 0.5)));
                }
                let walk = HouseWalk::new(&ctx, &s, &slot.plan, s.base, true, &unharmed(true));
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
                    if walls.iter().skip(solid(&geo).len()).any(|q| q.hits(&p.rect())) {
                        wrong = format!("piece {} of kind {} at {:.0} {:.0} is in the bales or a post", i, p.kind, p.x, p.y);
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
                        println!("  kind {} {} by {}: {}", civic, lot_w, lot_d, wrong);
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

// The block of flats on lots of every size a town has, in several of the forms its flats take: on every storey every room is got to
// from the stair's front landing, no piece is in a wall, a doorway or before a window, what holds things can be got at, and the closed
// block's windows are the open one's.
fn flat_layouts(seed: &Seed) -> bool {
    let mut cache = Cache::new();
    let ctx = Ctx::new(seed, &mut cache, 0, 0);
    let (mut lots, mut bad, mut fewest, mut most) = (0, 0, 10000, 0);
    for w in [512.0, 560.0, 620.0, 680.0, 740.0, 800.0] {
        for d in [360.0, 400.0, 460.0, 520.0, 580.0, 620.0] {
            for variant in 0..3 {
                let s = flats::spec(HouseSpec { civic: FLATS, lcx: variant as f64 * 960.0, lcy: 0.0, fx: 0.0, fy: 1.0, w: w, d: d, front_b: d * 0.5, shift: 0.0, storeys: 1, wi: 0, ri: 0, pitched: false, ridge_lat: false, base: 0.0, door_side: 0 });
                let mut slot = PlanSlot::new(seed, &s, 0, 0);
                while !slot.ready() {
                    slot.furnish_next(seed, &s);
                }
                lots += 1;
                fewest = fewest.min(slot.pieces.len());
                most = most.max(slot.pieces.len());
                let walk = HouseWalk::new(&ctx, &s, &slot.plan, s.base, true, &unharmed(true));
                let mut wrong = holes(&walk, &slot.plan);
                if !fits(&s, &slot.plan) || walk.stairs.len() != 3 || walk.stairs.iter().filter(|f| f.hung).count() != 2 {
                    wrong = format!("{} flights, or the plan does not fit", walk.stairs.len());
                }
                for k in 0..slot.plan.floors.len() {
                    let geo = floor_geo(&slot.plan, w, d, k);
                    let mut walls = solid(&geo);
                    walls.extend(geo.stairs.iter().map(|f| f.r));
                    let here: Vec<Piece> = slot.pieces.iter().filter(|p| p.floor == k).copied().collect();
                    for i in 0..slot.pieces.len() {
                        let p = slot.pieces[i];
                        if p.floor != k {
                            continue;
                        }
                        let said = slot.trouble(i, p);
                        if !said.is_empty() {
                            wrong = format!("storey {}: piece of kind {} at {:.0} {:.0}: trouble {}", k, p.kind, p.x, p.y, said[0].code);
                        }
                        for h in geo.holes.iter() {
                            let z = if h.along_x { rect(h.lo, h.t0 - 28.0, h.hi, h.t1 + 28.0) } else { rect(h.t0 - 28.0, h.lo, h.t1 + 28.0, h.hi) };
                            if h.door && z.hits(&p.rect()) {
                                wrong = format!("storey {}: piece of kind {} at {:.0} {:.0} is before a door", k, p.kind, p.x, p.y);
                            }
                        }
                    }
                    let walked = reached(&walls, &here, w, d, 14.0, w * 0.5, d - 42.0);
                    for r in 0..slot.plan.floors[k].rooms.len() {
                        if !walked.iter().any(|p| slot.plan.floors[k].room_at(p.0 * slot.plan.cw as f64 / w, p.1 * slot.plan.ch as f64 / d, slot.plan.cw, slot.plan.ch) == r as i32) {
                            wrong = format!("storey {}: room {} cannot be got to", k, r);
                        }
                    }
                    // and past the well to the back landing, where the flight from below ends
                    if !walked.iter().any(|p| (p.0 - w * 0.5).abs() < 30.0 && p.1 < 60.0) {
                        wrong = format!("storey {}: no way to the back landing", k);
                    }
                    // (as near as a hand goes: a nightstand is taken from across its bed)
                    for p in here.iter() {
                        if survival::loot::searchable(p.kind) && !walked.iter().any(|q| away(&p.rect(), q.0, q.1) < survival::loot::REACH - 8.0) {
                            wrong = format!("storey {}: piece of kind {} at {:.0} {:.0} cannot be got at", k, p.kind, p.x, p.y);
                        }
                    }
                }
                if !wrong.is_empty() {
                    if bad < 6 {
                        println!("  flats {} by {} form {}: {}", w, d, variant, wrong);
                    }
                    bad += 1;
                }
            }
        }
    }
    println!("flats laid out on {} lots, {} to {} pieces: {} wrong", lots, fewest, most, bad);
    bad == 0
}

// What there is to find, on the average: in a house of three storeys and in a block of flats.
fn loot(seed: &Seed) -> bool {
    let count = |slot: &PlanSlot, house: u32, civic: u8| {
        let mut n = 0;
        let mut out = Vec::new();
        for floor in 0..slot.plan.floors.len() {
            for room in 0..slot.plan.floors[floor].rooms.len() {
                things_in(civic, house, &slot.pieces, floor, room, slot.plan.floors[floor].rooms[room].kind, &mut out);
                n += out.len();
            }
        }
        n
    };
    let mut all = [0usize; 2];
    let houses = 120;
    for n in 0..houses {
        for civic in [0, FLATS] {
            let w = 520.0 + (n % 8) as f64 * 40.0;
            let d = 400.0 + (n % 7) as f64 * 36.0;
            let mut s = HouseSpec { civic: civic, lcx: n as f64 * 977.0, lcy: 0.0, fx: 0.0, fy: 1.0, w: w, d: d, front_b: d * 0.5, shift: 0.0, storeys: 3, wi: 0, ri: 0, pitched: false, ridge_lat: false, base: 0.0, door_side: 0 };
            if civic == FLATS {
                s = flats::spec(s);
            }
            let mut slot = PlanSlot::new(seed, &s, 0, 0);
            while !slot.ready() {
                slot.furnish_next(seed, &s);
            }
            for house in 0..4u32 {
                all[(civic == FLATS) as usize] += count(&slot, (n * 4) as u32 * 7919 + house * 104729 + 1, civic);
            }
        }
    }
    let (house, block) = (all[0] as f64 / (4 * houses) as f64, all[1] as f64 / (4 * houses) as f64);
    println!("supplies: {:.1} things in a house of three storeys on the average, {:.1} in a block of flats ({:.2} times)", house, block, block / house);
    block / house > 1.4 && block / house < 2.1
}

// Every town of four seeds, its lots given out as before the shops, the diner and the station came, and as now.
fn kinds() -> bool {
    let mut ok = true;
    for n in 0..SEEDS.len().min(4) {
        let mut seed = Seed::new(SEEDS[n]);
        seed.civic = true;
        seed.relief = true;
        let mut cache = Cache::new();
        cache.air.on = true;
        for organic in [false, true] {
            seed.grown = organic;
            cache.towns.organic = organic;
            let mut towns = [0; 3]; // by class
            let mut given = [0; 3]; // shops, diners, stations
            let (mut blocks, mut large, mut closest) = ([0; 4], 0, 1.0e9f64); // towns by how many blocks they have; blocks on large lots; the two nearest of one town
            // a grid town's station by its lot's place, an organic one's from the plan's own lot
            let mut stations: Vec<(f64, f64)> = Vec::new();
            let mut planned: Vec<HouseSpec> = Vec::new();
            let (mut old_kinds, mut moved, mut wrong, mut through, mut off_through) = (0, 0, 0, 0, 0);
            let mut churches = [0usize; 4]; // places that owe one, those that have one, near the middle, on a through street
            for ty in -4..5 {
                for tx in -4..5 {
                    let t = cache.towns.town(&seed, tx, ty);
                    if !t.ok {
                        continue;
                    }
                    let (old, unflatted, new) = if organic {
                        let i = cache.org.slot(&seed, &mut cache.lakes, &t);
                        let lots = &cache.org.slots[i].lots;
                        let new = organic_sites(&t, lots, &ORDER);
                        // (the plan's own lots say the same as a second giving out)
                        wrong += (0..lots.len()).filter(|k| lots[*k].civic != new[*k].kind).count();
                        planned.extend((0..lots.len()).filter(|k| new[*k].kind == FUEL).map(|k| organic_spec_of(&seed, &lots[k])));
                        (organic_sites(&t, lots, &ORDER[..OLDER]), organic_sites(&t, lots, &ORDER[..UNFLATTED]), new)
                    } else {
                        (grid_sites(&seed, &mut cache.towns, tx, ty, &ORDER[..OLDER]), grid_sites(&seed, &mut cache.towns, tx, ty, &ORDER[..UNFLATTED]), grid_sites(&seed, &mut cache.towns, tx, ty, &ORDER))
                    };
                    // the blocks: only in towns, as many as the size says where there are lots for them, and nothing else moves
                    let flats: Vec<usize> = (0..new.len()).filter(|k| new[*k].kind == FLATS).collect();
                    moved += (0..new.len()).filter(|k| unflatted[*k].kind != new[*k].kind && !(unflatted[*k].kind == 0 && (new[*k].kind == FLATS || new[*k].kind == CHURCH))).count() as i32;
                    let free = (0..new.len()).filter(|k| unflatted[*k].kind == 0 && unflatted[*k].d >= 360.0).count();
                    if flats.len() != blocks_of_flats(t.class, t.size).min(free) {
                        println!("FAIL kinds: town ({}, {}) class {} size {} has {} blocks of flats", tx, ty, t.class, t.size, flats.len());
                        ok = false;
                    }
                    if t.class == TOWN {
                        blocks[flats.len().min(3)] += 1;
                    }
                    for (n, k) in flats.iter().enumerate() {
                        large += (new[*k].w >= FLATS_WIDE && new[*k].d >= FLATS_DEEP) as i32;
                        for j in flats[n + 1..].iter() {
                            closest = closest.min(((new[*k].px - new[*j].px).powi(2) + (new[*k].py - new[*j].py).powi(2)).sqrt());
                        }
                    }
                    towns[t.class as usize] += 1;
                    let mut count = [0; 3];
                    let mut spare = 0;
                    let (mut eligible, mut on_through) = (0, false);
                    let mut station = None;
                    for k in 0..new.len() {
                        let (o, s) = (old[k], new[k]);
                        if [POLICE, SCHOOL, FIRE, POWER, SQUARE, PLAYGROUND].contains(&o.kind) {
                            old_kinds += 1;
                        }
                        if o.kind != s.kind && !(o.kind == 0 && (s.kind == SHOP || s.kind == DINER || s.kind == FUEL || s.kind == FLATS || s.kind == CHURCH)) {
                            moved += 1;
                        }
                        if o.kind == 0 && o.d >= 360.0 {
                            spare += 1;
                        }
                        if o.kind == 0 && (s.kind == 0 || s.kind == FUEL || s.kind == FLATS || s.kind == CHURCH) && s.d >= FUEL_DEEP && s.radius >= FUEL_OUT {
                            eligible += 1;
                            on_through = on_through || s.through;
                        }
                        if s.kind == SHOP {
                            count[0] += 1;
                        } else if s.kind == DINER {
                            count[1] += 1;
                        } else if s.kind == FUEL {
                            count[2] += 1;
                            station = Some(s);
                        }
                    }
                    // the church: one in every town and larger village that has a lot it fits on, on the best of them
                    let fit: Vec<usize> = (0..new.len()).filter(|k| (new[*k].kind == 0 || new[*k].kind == CHURCH) && new[*k].d >= CHURCH_DEEP && new[*k].w >= CHURCH_WIDE).collect();
                    let has: Vec<usize> = (0..new.len()).filter(|k| new[*k].kind == CHURCH).collect();
                    let owed = t.class == TOWN || (t.class == VILLAGE && t.size >= CHURCH_SIZE);
                    if has.len() != (owed && !fit.is_empty()) as usize || has.iter().any(|k| !fit.contains(k)) {
                        println!("FAIL kinds: town ({}, {}) class {} size {}: {} churches, {} lots fit", tx, ty, t.class, t.size, has.len(), fit.len());
                        ok = false;
                    }
                    if owed {
                        churches[0] += 1;
                        churches[1] += has.len();
                        if let Some(&k) = has.first() {
                            let s = new[k];
                            let near = fit.iter().any(|j| new[*j].radius <= CHURCH_IN);
                            if near && s.radius > CHURCH_IN {
                                println!("FAIL kinds: the church of town ({}, {}) is {:.2} out although a lot nearer fits", tx, ty, s.radius);
                                ok = false;
                            }
                            churches[2] += (s.radius <= CHURCH_IN) as usize;
                            churches[3] += s.through as usize;
                        }
                    }
                    let shops = if t.class == VILLAGE { spare.min(1) } else if t.class == TOWN { if spare >= 3 { 2 } else { spare.min(1) } } else { 0 };
                    let diners = (t.class == TOWN && spare >= 2) as i32;
                    let allowed = t.class == TOWN || (t.class == VILLAGE && t.size >= 6);
                    let fuel = (allowed && eligible > 0) as i32;
                    if count != [shops, diners, fuel] || (t.class == HAMLET && new.iter().any(|s| s.kind != 0)) {
                        println!("FAIL kinds: town ({}, {}) class {} size {}: shops, diners, stations {:?}, expected {} {} {}", tx, ty, t.class, t.size, count, shops, diners, fuel);
                        ok = false;
                    }
                    if let Some(s) = station {
                        if s.d < FUEL_DEEP || s.radius < FUEL_OUT || s.through != on_through {
                            println!("FAIL kinds: the station of town ({}, {}) is {} deep, {} out, through {} of {}", tx, ty, s.d, s.radius, s.through, on_through);
                            ok = false;
                        }
                        through += s.through as i32;
                        off_through += !s.through as i32;
                        if !organic {
                            stations.push((s.x as f64 * OMT_F, s.y as f64 * OMT_F));
                        }
                    }
                    for k in 0..3 {
                        given[k] += count[k];
                    }
                }
            }
            println!(
                "{} {} kinds: {} hamlets, {} villages, {} towns; {} shops, {} diners, {} stations ({} on a through street, {} not); {} older kinds, {} lots moved, {} unlike the plan's",
                SEEDS[n], if organic { "organic" } else { "grid" }, towns[0], towns[1], towns[2], given[0], given[1], given[2], through, off_through, old_kinds, moved, wrong
            );
            println!("     {} of {} towns and larger villages have a church; {} near the middle, {} on a through street", churches[1], churches[0], churches[2], churches[3]);
            if churches[1] == 0 {
                ok = false;
            }
            // the forecourt of every one of them, not only of the first that is found
            let mut clear = 0;
            for &(wx, wy) in stations.iter() {
                let mut lots = Vec::new();
                {
                    let (cx, cy) = ((wx / 1000.0).floor() as i32, (wy / 1000.0).floor() as i32);
                    let ctx = Ctx::new(&seed, &mut cache, cx, cy);
                    openable_lots(&ctx, cx, cy, &mut lots);
                }
                match lots.iter().find(|l| l.civic == FUEL && (l.lcx - wx).abs() < 1.0 && (l.lcy - wy).abs() < 1.0) {
                    Some(l) => clear += forecourt(&seed, &mut cache, l, false) as usize,
                    None => println!("FAIL kinds: no station's lot at {} {}", wx, wy),
                }
            }
            for l in planned.iter() {
                clear += forecourt(&seed, &mut cache, l, false) as usize;
            }
            println!("     towns with 0, 1, 2, 3 blocks of flats: {:?}; {} blocks on large lots; two of a town {:.0} apart or more", blocks, large, closest);
            if blocks[1] + blocks[2] + blocks[3] == 0 || closest < 900.0 {
                ok = false;
            }
            let all = stations.len() + planned.len();
            println!("     {} of {} forecourts clear and paved", clear, all);
            if moved > 0 || wrong > 0 || given[2] == 0 || old_kinds == 0 || clear != all {
                ok = false;
            }
        }
    }
    ok
}

// Before the station of lot `s` nothing stands between the street and the kiosk but its own posts, pumps and board; the pumps, the
// posts and the board stand on level ground at the floor's height; the paving reaches from the kiosk to the street, which lies `reach`
// or farther before the kiosk.
fn forecourt(seed: &Seed, cache: &mut Cache, s: &HouseSpec, say: bool) -> bool {
    let pal = Pal::new();
    let half = premises::canopy_half(s);
    let (lx, ly) = (-s.fy, s.fx);
    // the places of the forecourt's frame: across from its middle, forward from the kiosk's front
    let local = |x: f64, y: f64| {
        let (dx, dy) = (x - s.lcx, y - s.lcy);
        (lx * dx + ly * dy - s.shift, s.fx * dx + s.fy * dy - s.front_b)
    };
    let at = |a: f64, f: f64| (s.lcx + lx * (s.shift + a) + s.fx * (s.front_b + f), s.lcy + ly * (s.shift + a) + s.fy * (s.front_b + f));
    let grid = !seed.grown;
    let reach = if grid { 960.0 - 155.0 - s.front_b } else { 325.0 };
    let (mx, my) = at(0.0, 300.0);
    let (cx, cy) = ((mx / 1000.0).floor() as i32, (my / 1000.0).floor() as i32);
    let mut wrong = String::new();
    let mut paving = Vec::new();
    let mut own = (0, 0); // stands and canopies
    for y in cy - 1..cy + 2 {
        for x in cx - 1..cx + 2 {
            let c = chunk::build(seed, cache, &Look::new(), &pal, x, y, true);
            let ctx = Ctx::new(seed, cache, x, y);
            for o in c.obs.iter() {
                // the obstacle's reach across and forward in the forecourt's frame
                let (a, f) = local(o.x, o.y);
                let (mut ra, mut rf) = (o.hu, o.hu);
                if o.is_box() {
                    let across = (o.ux * lx + o.uy * ly).abs();
                    let along = (o.ux * s.fx + o.uy * s.fy).abs();
                    ra = o.hu * across + o.hv * along;
                    rf = o.hu * along + o.hv * across;
                }
                if a + ra <= -half - 52.0 || a - ra >= half || f + rf <= 2.0 || f - rf >= reach {
                    continue;
                }
                if o.kind == KIND_STAND {
                    own.0 += 1;
                } else if o.rooftop && o.z0 == s.base + premises::CANOPY_UNDER {
                    own.1 += 1;
                } else {
                    wrong = format!("an obstacle of kind {} at {:.0} across, {:.0} forward, {:.0} by {:.0}", o.kind, a, f, ra, rf);
                }
            }
            let mut props = Vec::new();
            worldlib::townprops::list_props(&ctx, x, y, &mut props);
            paving.extend(props.into_iter().filter(|p| p.kind == worldlib::townprops::PROP_DRIVE));
            let mut cars = Vec::new();
            parked_cars(&ctx, &mut cars);
            for car in cars.iter() {
                let (a, f) = local(car.x, car.y);
                if a > -half - 100.0 && a < half + 100.0 && f > 0.0 && f < reach + 130.0 {
                    wrong = format!("a parked car at {:.0} across, {:.0} forward", a, f);
                }
            }
            // the ground under the island, the posts and the board
            for p in [(-110.0, 170.0), (0.0, 170.0), (110.0, 170.0), (-88.0, 170.0), (88.0, 170.0), (premises::board_a(s) - s.shift, premises::BOARD_F)] {
                let q = at(p.0, p.1);
                if (q.0 / 1000.0).floor() as i32 == x && (q.1 / 1000.0).floor() as i32 == y {
                    let g = ctx.ground(q.0, q.1);
                    if (g - s.base).abs() > 3.0 {
                        wrong = format!("the ground at {:.0} across, {:.0} forward is {:.1} off the floor", p.0, p.1, g - s.base);
                    }
                }
            }
        }
    }
    let mut bare = 0;
    for i in 0..9 {
        for j in 0..9 {
            let a = -half + 4.0 + (2.0 * half - 8.0) * i as f64 / 8.0;
            let f = 4.0 + (reach - 8.0) * j as f64 / 8.0;
            let q = at(a, f);
            let paved = paving.iter().any(|p| {
                let (dx, dy) = (q.0 - p.x, q.1 - p.y);
                (dx * p.ux + dy * p.uy).abs() <= p.len * 0.5 + 0.5 && (dy * p.ux - dx * p.uy).abs() <= p.wid * 0.5 + 0.5
            });
            bare += !paved as i32;
        }
    }
    if bare > 0 {
        wrong = format!("{} of 81 places of the forecourt are not paved", bare);
    }
    if own.0 < 6 || own.1 < 1 {
        wrong = format!("{} stands and {} canopies in the chunks round it", own.0, own.1);
    }
    if say || !wrong.is_empty() {
        println!("{}station at {:.0} {:.0} facing {:.2} {:.2}: kiosk {:.0} by {:.0}, street {:.0} or more before it: {}", if wrong.is_empty() { "" } else { "FAIL " }, s.lcx, s.lcy, s.fx, s.fy, s.w, s.d, reach, if wrong.is_empty() { "clear and paved" } else { &wrong });
    }
    wrong.is_empty()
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

// The island of one seed: the barns beside its farmhouses, against the world itself.
fn farms(name: &str) -> bool {
    let mut ok = true;
    {
        let world = |civic: bool| {
            let mut s = Seed::new(name);
            s.relief = true;
            s.civic = civic;
            s.island = DEFAULT_RADIUS;
            s.rivers = true;
            s.roads = true;
            s.grown = true;
            let s = worldgen::roads::with_large(&s);
            let mut c = Cache::new();
            c.air.on = true;
            c.towns.organic = true;
            c.ready_isle(&s);
            (s, c)
        };
        let (plain, before) = world(false);
        let (seed, mut cache) = world(true);
        let old = before.laid(&plain).unwrap();
        let (lots, pieces, standing) = {
            let net = cache.laid(&seed).unwrap();
            (net.lots.clone(), net.pieces.clone(), net.places.lots().len())
        };
        let houses = old.lots.len();
        let mut wrong: Vec<String> = Vec::new();
        for i in 0..houses {
            let (a, b) = (old.lots[i], lots[i]);
            if a.x != b.x || a.y != b.y || a.fx != b.fx || a.fy != b.fy || a.w != b.w || a.d != b.d || a.alt != b.alt || a.idx != b.idx || a.civic != b.civic || a.phw != b.phw || a.phd != b.phd {
                wrong.push(format!("farmhouse {} is not what it was", i));
            }
        }
        {
            let (was, now) = (&before.signs.as_ref().unwrap().list, &cache.signs.as_ref().unwrap().list);
            let same = was.len() == now.len() && was.iter().zip(now.iter()).all(|(a, b)| a.kind == b.kind && a.x == b.x && a.y == b.y && a.dx == b.dx && a.dy == b.dy);
            if !same {
                wrong.push(format!("the road signs are not what they were: {} and {}", was.len(), now.len()));
            }
        }
        // (after the barns come the ski lodge's, skilift.rs, the places', places.rs, and the hut over the bunker, bunker.rs)
        let ends = lots.iter().position(|l| l.civic == LODGE).unwrap_or(lots.len());
        let standing = standing + 1;
        if ends + 1 + standing != lots.len() {
            wrong.push(format!("{} lots after the lodge, and {} on the places", lots.len() - ends - 1, standing));
        }
        let mut fields = 0;
        let mut levels: Vec<f64> = Vec::new();
        let mut steep = 0;
        let (mut yards, mut torn) = (0, 0); // the props of the chunks round four barns, and those a neighbour's context lists otherwise
        let mut cut: Vec<f64> = Vec::new(); // the pad over or under the ground it was laid on
        let mut banked = [0; 3]; // behind, and to either side
        let mut farthest: f64 = 0.0;
        for k in houses..ends {
            let l = lots[k];
            let say = |text: &str| format!("barn at {:.0} {:.0}: {}", l.x, l.y, text);
            if l.civic != BARN || l.tx != worldgen::isleroads::FARM || l.idx != k as i32 {
                wrong.push(say("not a barn's lot"));
                continue;
            }
            let house = lots[(l.ty / 4) as usize];
            if (l.alt - house.alt).abs() > 24.01 || l.fx != house.fx || l.fy != house.fy || (l.x - house.x).hypot(l.y - house.y) > 1500.0 {
                wrong.push(say("not by its farmhouse"));
            }
            farthest = farthest.max((l.x - house.x).hypot(l.y - house.y));
            let (lx, ly) = (-l.fy, l.fx);
            let at = |a: f64, f: f64| (l.x + lx * a + l.fx * f, l.y + ly * a + l.fy * f);
            let ctx = Ctx::new(&seed, &mut cache, (l.x / 1000.0).floor() as i32, (l.y / 1000.0).floor() as i32);
            let rivers = cache.isle.as_ref().unwrap();
            // level, dry and on land: the barn and a step around it
            for i in 0..5 {
                for j in 0..5 {
                    let (x, y) = at((i as f64 / 4.0 - 0.5) * (l.w + 40.0), (j as f64 / 4.0 - 0.5) * (l.d + 40.0));
                    if (ctx.ground(x, y) - l.alt).abs() > 0.5 {
                        wrong.push(say(&format!("the ground is {:.1} off its level", ctx.ground(x, y) - l.alt)));
                    }
                    if coast_dist(&seed, x, y) < BEACH || rivers.edge(x, y) < 300.0 || rivers.lake_at(x, y) != 0xffff_ffff {
                        wrong.push(say("in the sea or a water"));
                    }
                }
            }
            // clear of roads and lots
            let me = [l.x, l.y, lx, ly, l.w * 0.5 + 20.0, l.d * 0.5 + 20.0];
            if pieces.iter().any(|o| rect_seg(l.x, l.y, lx, ly, me[4], me[5], o.x1, o.y1, o.x2, o.y2) < o.hw + band_of(o.road) + 60.0) {
                wrong.push(say("on a road"));
            }
            for j in 0..lots.len() {
                let o = lots[j];
                if j != k && (o.x - l.x).abs() < 2000.0 && (o.y - l.y).abs() < 2000.0 && rects_overlap(&me, &[o.x, o.y, -o.fy, o.fx, o.w * 0.5, o.d * 0.5]) {
                    wrong.push(say("on another lot"));
                }
            }
            // the yard's props are the same from the chunk's own context and from a neighbour's
            if k < houses + 4 {
                let (cx, cy) = ((l.px / 1000.0).floor() as i32, (l.py / 1000.0).floor() as i32);
                for n in 0..9 {
                    let (x, y) = (cx + n % 3 - 1, cy + n / 3 - 1);
                    let mut own = Vec::new();
                    list_props(&Ctx::new(&seed, &mut cache, x, y), x, y, &mut own);
                    let (dx, dy) = [(1, 0), (0, 1), (-1, -1), (-1, 0)][(n % 4) as usize];
                    let mut other = Vec::new();
                    list_props(&Ctx::new(&seed, &mut cache, x + dx, y + dy), x, y, &mut other);
                    yards += own.iter().filter(|p| p.kind >= PROP_YARD).count();
                    let same = own.len() == other.len() && own.iter().zip(other.iter()).all(|(a, b)| a.kind == b.kind && a.x == b.x && a.y == b.y && a.ux == b.ux && a.uy == b.uy && a.len == b.len && a.wid == b.wid && a.tint == b.tint);
                    if !same {
                        torn += 1;
                    }
                }
            }
            // the way from the door to a road: past every lot, dry, and nowhere too steep for a walker
            let mut reach = 0.0;
            let mut last = l.alt;
            let mut got = false;
            while reach < 1700.0 && !got {
                let (x, y) = at(0.0, l.d * 0.5 + reach);
                got = pieces.iter().any(|o| rect_seg(x, y, lx, ly, 0.0, 0.0, o.x1, o.y1, o.x2, o.y2) < o.hw);
                let step = Ctx::new(&seed, &mut cache, (x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
                let z = step.ground(x, y);
                if (z - last).abs() > 9.0 {
                    wrong.push(say(&format!("the way out climbs {:.0} in a step of 20", z - last)));
                    break;
                }
                last = z;
                let rivers = cache.isle.as_ref().unwrap();
                if rivers.edge(x, y) < 100.0 || rivers.lake_at(x, y) != 0xffff_ffff {
                    wrong.push(say("the way out goes through water"));
                    break;
                }
                for j in 0..lots.len() {
                    let o = lots[j];
                    if j != k && (o.x - x).abs() < 1000.0 && (o.y - y).abs() < 1000.0 && rects_overlap(&[x, y, lx, ly, 55.0, 10.0], &[o.x, o.y, -o.fy, o.fx, o.w * 0.5, o.d * 0.5]) {
                        wrong.push(say("the way out goes through another lot"));
                    }
                }
                reach += 20.0;
            }
            if !got {
                wrong.push(say("no road before its door"));
            }
            if l.ty % 4 != 0 {
                fields += 1;
            }
            levels.push((l.alt - house.alt).abs());
            // round it: out from the back door and from both sides, past the pad's bank
            cut.push((worldgen::basins::land(&seed, l.x, l.y) - l.alt).abs());
            for (way, from) in [(0, (0.0, -l.d * 0.5)), (1, (l.w * 0.5, 0.0)), (2, (-l.w * 0.5, 0.0))] {
                let (ga, gf) = [(0.0, -1.0), (1.0, 0.0), (-1.0, 0.0)][way];
                let mut last = l.alt;
                for k in 0..13 {
                    let (x, y) = at(from.0 + ga * 20.0 * k as f64, from.1 + gf * 20.0 * k as f64);
                    let here = Ctx::new(&seed, &mut cache, (x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
                    let z = here.ground(x, y);
                    if (z - last).abs() > 9.0 {
                        banked[way] += 1;
                        break;
                    }
                    last = z;
                }
            }
            if (worldgen::basins::land(&seed, l.x, l.y) - l.alt).abs() > 10.01 {
                wrong.push(say("its pad is far off its ground"));
            }
            // the ground under its farmhouse is as without the barn
            for i in 0..5 {
                for j in 0..5 {
                    let (a, f) = ((i as f64 / 4.0 - 0.5) * (house.w + 40.0), (j as f64 / 4.0 - 0.5) * (house.d + 40.0));
                    let (x, y) = (house.x - house.fy * a + house.fx * f, house.y + house.fx * a + house.fy * f);
                    let here = Ctx::new(&seed, &mut cache, (x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
                    if (here.ground(x, y) - house.alt).abs() > 0.5 {
                        wrong.push(say(&format!("the ground under its farmhouse is {:.1} off", here.ground(x, y) - house.alt)));
                    }
                }
            }
            // the yard from before the house's door to before the barn's: nowhere too steep for a walker
            let dx = house.x - l.x;
            let dy = house.y - l.y;
            let (ha, hf) = (dx * lx + dy * ly, dx * l.fx + dy * l.fy + house.d * 0.5);
            let across = hf + 75.0;
            let n = (ha.abs() / 20.0).ceil() as i32;
            let mut last = None;
            let mut climbs = false;
            for k in 0..n + 1 {
                let (x, y) = at(ha * k as f64 / n as f64, across);
                let here = Ctx::new(&seed, &mut cache, (x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
                let z = here.ground(x, y);
                if let Some(q) = last {
                    climbs = climbs || (z - q as f64).abs() > 9.0;
                }
                last = Some(z);
            }
            if climbs {
                steep += 1;
                wrong.push(say("the yard between the two doors climbs"));
            }
        }
        // a barn as the game builds it, with its door and its supplies
        let mut built = 0;
        for k in houses..ends {
            if built >= 2 {
                break;
            }
            let l = lots[k];
            // (a lot belongs to the chunk of its pad's middle)
            let (x, y) = ((l.px / 1000.0).floor() as i32, (l.py / 1000.0).floor() as i32);
            let mut list = Vec::new();
            openable_lots(&Ctx::new(&seed, &mut cache, x, y), x, y, &mut list);
            match list.iter().find(|s| s.civic == BARN) {
                Some(s) => {
                    built += 1;
                    if !check(&seed, &mut cache, s, x, y) {
                        wrong.push(format!("barn at {:.0} {:.0}: not built as it should be", l.x, l.y));
                    }
                }
                None => wrong.push(format!("barn at {:.0} {:.0}: not among the openable lots", l.x, l.y)),
            }
        }
        let barns = ends - houses;
        levels.sort_by(|a, b| a.total_cmp(b));
        let of = |q: f64| levels.get(((levels.len() as f64 - 1.0) * q) as usize).copied().unwrap_or(0.0);
        println!("{}: {} farmhouses, {} barns ({:.0} %), {} with a field, the farthest {:.0} from its house: {} wrong", name, houses, barns, 100.0 * barns as f64 / houses as f64, fields, farthest, wrong.len());
        println!("  barn over or under its house: median {:.0}, nine in ten within {:.0}, at most {:.0}; {} yards climb", of(0.5), of(0.9), of(1.0), steep);
        cut.sort_by(|a, b| a.total_cmp(b));
        let of = |q: f64| cut.get(((cut.len() as f64 - 1.0) * q) as usize).copied().unwrap_or(0.0);
        println!("  pad over or under its own ground: median {:.0}, nine in ten within {:.0}, at most {:.0}; banks too steep behind {}, to the sides {} and {}", of(0.5), of(0.9), of(1.0), banked[0], banked[1], banked[2]);
        println!("  {} pieces of yard round four barns, {} chunks listed otherwise from a neighbour's context", yards, torn);
        if yards == 0 || torn > 0 {
            wrong.push("the yards' props differ between contexts, or there are none".to_string());
        }
        for w in wrong.iter().take(5) {
            println!("  {}", w);
        }
        ok = ok && wrong.is_empty() && barns * 3 > houses;
    }
    ok
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 2 && args[1] == "lodge" {
        println!("{}", if skilift::run(&args[2]) { "PASS" } else { "FAIL" });
        return;
    }
    // civiccheck large: only the large towns
    if args.len() > 1 && args[1] == "large" {
        let mut ok = true;
        for name in SEEDS.iter() {
            ok = large::run(name) && ok;
        }
        println!("{}", if ok { "PASS" } else { "FAIL" });
        return;
    }
    // civiccheck bunker [SEED]: only the bunker, on one seed or all of them
    if args.len() > 1 && args[1] == "bunker" {
        let mut ok = true;
        for name in SEEDS.iter() {
            if args.len() < 3 || args[2] == *name {
                ok = bunker::run(name) && ok;
            }
        }
        println!("{}", if ok { "PASS" } else { "FAIL" });
        return;
    }
    // civiccheck places [SEED]: only the houses of the places, on one seed (3 s) or all of them
    if args.len() > 1 && args[1] == "places" {
        let mut ok = true;
        for name in SEEDS.iter() {
            if args.len() < 3 || args[2] == *name {
                ok = places::run(name) && ok;
            }
        }
        println!("{}", if ok { "PASS" } else { "FAIL" });
        return;
    }
    // civiccheck part K: one of its PARTS alone, for tools/check-civic.sh, which runs them side by side and joins what they print; without a
    // number: how many there are
    let mut only = PARTS;
    if args.len() > 1 && args[1] == "part" {
        only = if args.len() > 2 { args[2].parse().unwrap_or(PARTS) } else { PARTS };
        if only >= PARTS {
            println!("{}", PARTS);
            return;
        }
    }
    let asked = |k: usize| only == PARTS || only == k;
    let mut seed = Seed::new(SEEDS[0]);
    seed.civic = true;
    seed.relief = true;
    let mut ok = true;
    for k in 0..PLANS {
        if asked(k) {
            ok = match k {
                0 => density(),
                1 => layouts(&seed),
                2 => flat_layouts(&seed),
                3 => loot(&seed),
                4 => kinds(),
                5 => church::layouts(&seed),
                _ => farms(SEEDS[k - 6]),
            } && ok;
        }
    }
    for k in 0..SEEDS.len() {
        if asked(PLANS + k) {
            ok = skilift::run(SEEDS[k]) && ok;
            ok = places::run(SEEDS[k]) && ok;
            ok = large::run(SEEDS[k]) && ok;
            ok = bunker::run(SEEDS[k]) && ok;
        }
    }
    for organic in [false, true] {
        if !asked(PARTS - 3 + organic as usize) {
            continue;
        }
        seed.grown = organic; // as the game has them
        let mut cache = Cache::new();
        cache.air.on = true;
        cache.towns.organic = organic;
        let mut counts = [0; 7];
        let mut premises_found = [0; 3]; // shops, diners and stations
        let mut signs = [0; 7];
        let mut flats_found = 0;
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
                    let mut beds = Vec::new();
                    worldlib::parks::add(&mut mesh, &ctx, &Pal::new(), &mut obs, &mut keep, &mut beds, x, y, true);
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
                        if lots[i].civic == FUEL && !forecourt(&seed, &mut cache, &lots[i], true) {
                            println!("FAIL the forecourt of the station at {} {}", lots[i].lcx, lots[i].lcy);
                            ok = false;
                        }
                    }
                    if lots[i].civic == FLATS {
                        flats_found += 1;
                        if !check(&seed, &mut cache, &lots[i], x, y) {
                            println!("FAIL the block of flats at {} {}", lots[i].lcx, lots[i].lcy);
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
        println!("organic {} shops {} diners {} stations {}", organic, premises_found[0], premises_found[1], premises_found[2]);
        println!("organic {} blocks of flats {}", organic, flats_found);
        if flats_found < 1 {
            println!("FAIL no block of flats");
            ok = false;
        }
        if premises_found.iter().any(|n| *n < 1) {
            println!("FAIL no shop, no diner or no station");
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
    if !asked(PARTS - 1) {
        if !ok {
            println!("FAIL civic buildings");
            std::process::exit(1);
        }
        println!("ALL PASS");
        return;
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
