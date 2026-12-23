// towncheck - the town dressing (worldlib's townprops.rs), headless: the props of the chunks round a few towns, both town types,
// checked against the roads, the paths and drives, the parked cars, the houses and the trees; a walk from the street to the door and
// into the back garden of every house of the town chunks; the same props whatever the order or the context they are worked out from.
//   towncheck           every check, a PASS or FAIL line each, "ALL PASS" last (exit status 1 if anything fails)
//   towncheck places    where the houses round the start are, for taking pictures
//   towncheck count     triangles and building time of the dressing, a chunk of the town areas

use fang::math::{atan2, cos, sin, PI};
use worldgen::hash::Seed;
use worldgen::terrain::{Cache, Ctx};
use worldlib::cardrive::{car_obstacle, hits_obstacle, CarState};
use worldlib::game::SEEDS;
use worldlib::obstacle::{Obstacle, KIND_FENCE, KIND_POLE, KIND_ROCK, KIND_TRUNK};
use worldlib::parkedcars::{parked_cars, Parked};
use worldlib::town::{grid_spec_of, house_centre, organic_spec_of, HouseSpec};
use worldlib::townprops::*;
use worldlib::world::World;

const BODY: f64 = 12.0;

struct Report {
    fails: u32,
}

impl Report {
    fn check(&mut self, id: &str, ok: bool, what: &str, detail: &str) {
        if !ok {
            self.fails += 1;
        }
        println!("{} {} {}: {}", if ok { "PASS" } else { "FAIL" }, id, what, detail);
    }
}

#[derive(Clone, Copy)]
struct Area {
    tag: &'static str,
    x: f64,
    y: f64,
    organic: bool,
    relief: bool,
}

const AREAS: [Area; 4] = [
    Area { tag: "grid", x: 0.0, y: 0.0, organic: false, relief: false },
    Area { tag: "organic", x: 0.0, y: 0.0, organic: true, relief: false },
    Area { tag: "grid-hills", x: 1613390.0, y: -274665.0, organic: false, relief: true },
    Area { tag: "organic-hills", x: 1613390.0, y: -274665.0, organic: true, relief: true },
];

const R: i32 = 4; // the chunks looked at: this many each side of the area's own

fn chunk_of(v: f64) -> i32 {
    (v / 1000.0).floor() as i32
}

fn seed_of(a: &Area) -> Seed {
    let mut s = Seed::new(SEEDS[0]);
    s.relief = a.relief;
    s.grown = a.organic; // as the game has them
    s
}

fn cache_of(a: &Area) -> Cache {
    let mut c = Cache::new();
    c.towns.organic = a.organic;
    c.air.on = true;
    c
}

fn world_of(a: &Area, rich: bool) -> World {
    let mut w = World::with_max(SEEDS[0], R + 3);
    if a.relief {
        w.set_relief(true);
    }
    w.set_organic(a.organic);
    w.set_rich(rich);
    w.radius = R + 3;
    w.stream(chunk_of(a.x), chunk_of(a.y), R + 2, 0);
    w
}

fn solid(k: u8) -> bool {
    k != PROP_PATH && k != PROP_DRIVE && k != PROP_SLAB && k != PROP_SOIL && k != PROP_WIRE && k != PROP_VEG && k != PROP_FLOWERS
}

// The obstacles the dressing adds to the loaded chunks of the area, each once.
fn prop_obstacles(w: &World, a: &Area, out: &mut Vec<Obstacle>) {
    out.clear();
    for dy in -R..(R + 1) {
        for dx in -R..(R + 1) {
            if let Some(i) = w.get(chunk_of(a.x) + dx, chunk_of(a.y) + dy) {
                for o in w.slots[i].obs.iter() {
                    // (the only other pole in the world is an airfield's windsock)
                    if o.kind == KIND_FENCE || o.kind == KIND_POLE {
                        out.push(*o);
                    }
                }
            }
        }
    }
}

fn mix(h: u64, v: u64) -> u64 {
    (h ^ v).wrapping_mul(1099511628211)
}

fn name(a: &Area, check: &str) -> String {
    format!("{}.{}", a.tag, check)
}

fn hash_props(list: &[Prop]) -> u64 {
    let mut h = 1469598103934665603u64;
    for p in list.iter() {
        h = mix(h, p.kind as u64);
        h = mix(h, p.x.to_bits());
        h = mix(h, p.y.to_bits());
        h = mix(h, p.ux.to_bits());
        h = mix(h, p.uy.to_bits());
        h = mix(h, p.len.to_bits());
        h = mix(h, p.wid.to_bits());
        h = mix(h, p.tint as u64);
        h = mix(h, p.seed as u64);
    }
    h
}

fn houses(ctx: &Ctx, cx: i32, cy: i32, out: &mut Vec<HouseSpec>) {
    out.clear();
    for k in 0..ctx.nlots {
        let s = grid_spec_of(&ctx.seed, &ctx.lots[k], ctx.lot_h[k]);
        let c = house_centre(&s);
        if chunk_of(c.0) == cx && chunk_of(c.1) == cy {
            out.push(s);
        }
    }
    for k in 0..ctx.olots.len() {
        let s = organic_spec_of(&ctx.seed, &ctx.olots[k]);
        let c = house_centre(&s);
        if chunk_of(c.0) == cx && chunk_of(c.1) == cy {
            out.push(s);
        }
    }
}

fn at(s: &HouseSpec, a: f64, f: f64) -> (f64, f64) {
    (s.lcx - s.fy * a + s.fx * f, s.lcy + s.fx * a + s.fy * f)
}

// A point in the street before the door: straight out from it until it is on a road.
fn street_point(ctx: &Ctx, s: &HouseSpec) -> Option<(f64, f64)> {
    let mut f = s.front_b + 50.0;
    while f < s.front_b + 500.0 {
        let q = at(s, s.door(), f);
        for k in 0..ctx.lat.nseg {
            let g = ctx.lat.seg[k];
            if seg_dist(q.0, q.1, q.0, q.1, (g[0] * 960) as f64, (g[1] * 960) as f64, (g[2] * 960) as f64, (g[3] * 960) as f64) < 100.0 {
                return Some(q);
            }
        }
        for p in ctx.opieces.iter() {
            if seg_dist(q.0, q.1, q.0, q.1, p.x1, p.y1, p.x2, p.y2) < p.hw {
                return Some(q);
            }
        }
        f += 5.0;
    }
    None
}

// Is there a way for a walker from `from` to within a step of one of the `goals`, among the obstacles? A flood over a 6-unit grid.
fn walk(obs: &[Obstacle], from: (f64, f64), goals: &[(f64, f64)]) -> bool {
    const STEP: f64 = 6.0;
    const N: i32 = 300;
    let x0 = from.0 - STEP * (N as f64) * 0.5;
    let y0 = from.1 - STEP * (N as f64) * 0.5;
    // the cells a walker's middle may not be in
    let mut shut = vec![false; (N * N) as usize];
    for o in obs.iter() {
        let reach = o.reach() + BODY;
        let i0 = (((o.x - reach - x0) / STEP).floor() as i32).max(0);
        let i1 = (((o.x + reach - x0) / STEP).ceil() as i32).min(N - 1);
        let j0 = (((o.y - reach - y0) / STEP).floor() as i32).max(0);
        let j1 = (((o.y + reach - y0) / STEP).ceil() as i32).min(N - 1);
        for j in j0..j1 + 1 {
            for i in i0..i1 + 1 {
                let mut x = x0 + (i as f64) * STEP;
                let mut y = y0 + (j as f64) * STEP;
                if o.push_out(&mut x, &mut y, BODY) {
                    shut[(j * N + i) as usize] = true;
                }
            }
        }
    }
    let start = (N / 2) * N + N / 2;
    if shut[start as usize] {
        return false;
    }
    let mut seen = vec![false; (N * N) as usize];
    let mut queue: Vec<i32> = vec![start];
    seen[start as usize] = true;
    let mut head = 0;
    while head < queue.len() {
        let c = queue[head];
        head += 1;
        let i = c % N;
        let j = c / N;
        let x = x0 + (i as f64) * STEP;
        let y = y0 + (j as f64) * STEP;
        for g in goals.iter() {
            if (g.0 - x).abs() <= STEP && (g.1 - y).abs() <= STEP {
                return true;
            }
        }
        for d in 0..4 {
            let a = i + if d == 0 { 1 } else if d == 1 { -1 } else { 0 };
            let b = j + if d == 2 { 1 } else if d == 3 { -1 } else { 0 };
            if a < 0 || b < 0 || a >= N || b >= N {
                continue;
            }
            let k = b * N + a;
            if !seen[k as usize] && !shut[k as usize] {
                seen[k as usize] = true;
                queue.push(k);
            }
        }
    }
    false
}

fn check_area(rep: &mut Report, a: &Area) {
    let seed = seed_of(a);
    let side = 2 * R + 1;
    let ccx = chunk_of(a.x);
    let ccy = chunk_of(a.y);

    // the lists: forward with one cache, backwards with another
    let mut lists: Vec<Vec<Prop>> = Vec::new();
    let mut cache = cache_of(a);
    let mut all: Vec<Prop> = Vec::new();
    for n in 0..(side * side) {
        let cx = ccx + n % side - R;
        let cy = ccy + n / side - R;
        let ctx = Ctx::new(&seed, &mut cache, cx, cy);
        let mut l: Vec<Prop> = Vec::new();
        list_props(&ctx, cx, cy, &mut l);
        all.extend_from_slice(&l);
        lists.push(l);
    }
    let mut back = cache_of(a);
    let mut differ = 0;
    for m in 0..(side * side) {
        let n = side * side - 1 - m;
        let cx = ccx + n % side - R;
        let cy = ccy + n / side - R;
        let ctx = Ctx::new(&seed, &mut back, cx, cy);
        let mut l: Vec<Prop> = Vec::new();
        list_props(&ctx, cx, cy, &mut l);
        if hash_props(&l) != hash_props(&lists[n as usize]) {
            differ += 1;
        }
    }
    let mut count = [0u32; PROP_KINDS];
    for p in all.iter() {
        count[p.kind as usize] += 1;
    }
    let mut kinds = String::new();
    for k in 0..PROP_KINDS {
        kinds.push_str(&format!(" {}", count[k]));
    }
    rep.check(&name(a, "order"), differ == 0 && all.len() > 0, "the same props in any order of chunks", &format!("{} props in {} chunks, {} chunks differ; by kind{}", all.len(), side * side, differ, kinds));
    // and from the context of a neighbouring chunk
    let mut foreign = 0;
    let mut tried = 0;
    for n in 0..(side * side) {
        let cx = ccx + n % side - R;
        let cy = ccy + n / side - R;
        let (ox, oy) = [(1, 0), (0, 1), (-1, -1), (-1, 0)][(n % 4) as usize];
        let ctx = Ctx::new(&seed, &mut cache, cx + ox, cy + oy);
        let mut l: Vec<Prop> = Vec::new();
        list_props(&ctx, cx, cy, &mut l);
        tried += 1;
        if hash_props(&l) != hash_props(&lists[n as usize]) {
            foreign += 1;
            if foreign <= 3 {
                println!("     chunk {} {}: {} props of its own, {} from the neighbour {} {}", cx, cy, lists[n as usize].len(), l.len(), ox, oy);
            }
        }
    }
    rep.check(&name(a, "window"), foreign == 0, "the same props from a neighbour's context", &format!("{} of {} chunks differ", foreign, tried));

    let w = world_of(a, true);
    let mut props: Vec<Obstacle> = Vec::new();
    prop_obstacles(&w, a, &mut props);

    // roads and junctions, from the list and the chunk's own roads
    let mut on_road = 0;
    let mut in_junction = 0;
    let mut on_airfield = 0;
    for n in 0..(side * side) {
        let cx = ccx + n % side - R;
        let cy = ccy + n / side - R;
        let ctx = Ctx::new(&seed, &mut cache, cx, cy);
        for p in lists[n as usize].iter() {
            if !solid(p.kind) {
                continue;
            }
            let h = if p.kind <= PROP_BOARD || p.kind == PROP_WASHING || p.kind == PROP_SHED { p.len * 0.5 } else { 0.0 };
            let thick = if p.kind <= PROP_BOARD { p.wid * 0.5 } else if p.kind == PROP_SHED { p.wid * 0.5 } else { 3.0 };
            let (x0, y0, x1, y1) = (p.x - p.ux * h, p.y - p.uy * h, p.x + p.ux * h, p.y + p.uy * h);
            let mut bad = false;
            for k in 0..ctx.lat.nseg {
                let g = ctx.lat.seg[k];
                if seg_dist(x0, y0, x1, y1, (g[0] * 960) as f64, (g[1] * 960) as f64, (g[2] * 960) as f64, (g[3] * 960) as f64) < LAT_CLEAR - 2.0 + thick {
                    bad = true;
                }
            }
            for q in ctx.opieces.iter() {
                if seg_dist(x0, y0, x1, y1, q.x1, q.y1, q.x2, q.y2) < q.hw + 25.0 + thick {
                    bad = true;
                }
            }
            if bad {
                on_road += 1;
                if on_road <= 3 {
                    println!("     on a road: kind {} at {:.0} {:.0}", p.kind, p.x, p.y);
                }
            }
            for q in ctx.onodes.iter() {
                if q.kind == 2 && seg_dist(q.x, q.y, q.x, q.y, x0, y0, x1, y1) < q.hw + 25.0 {
                    in_junction += 1;
                }
            }
            if !ctx.air_clear(p.x, p.y, 200.0) {
                on_airfield += 1;
            }
            let jx = (p.x / 960.0 + 0.5).floor() as i32;
            let jy = (p.y / 960.0 + 0.5).floor() as i32;
            if ctx.lat.at(jx, jy) != 0 && (p.x - (jx as f64) * 960.0).abs() < LAT_CLEAR - 2.0 && (p.y - (jy as f64) * 960.0).abs() < LAT_CLEAR - 2.0 {
                in_junction += 1;
            }
        }
    }
    rep.check(&name(a, "road"), on_road == 0 && in_junction == 0 && on_airfield == 0, "nothing solid on a road, a junction or an airfield", &format!("{} on a road, {} in a junction, {} on an airfield or its track", on_road, in_junction, on_airfield));

    // paths and drives: nothing solid stands on one (a chunk's strips against all the prop obstacles)
    let mut blocked = 0;
    let mut strips = 0;
    for p in all.iter() {
        if p.kind != PROP_PATH && p.kind != PROP_DRIVE {
            continue;
        }
        strips += 1;
        // the strip, a unit narrower, as a box; obstacles are sampled by their footprint against it
        let mut s = Obstacle::new(KIND_FENCE);
        s.x = p.x;
        s.y = p.y;
        s.ux = p.ux;
        s.uy = p.uy;
        s.hu = p.len * 0.5;
        s.hv = p.wid * 0.5 - 1.0;
        for o in props.iter() {
            let r = o.reach() + s.reach();
            if (o.x - s.x).abs() > r || (o.y - s.y).abs() > r {
                continue;
            }
            if overlap(&s, o) {
                blocked += 1;
                if blocked <= 3 {
                    println!("     kind {} hu {:.0} hv {:.0}, strip len {:.0} u {:.2} {:.2}", o.kind, o.hu, o.hv, p.len, p.ux, p.uy);
                    println!("     on a {}: an obstacle at {:.0} {:.0} (strip at {:.0} {:.0})", if p.kind == PROP_PATH { "door path" } else { "drive" }, o.x, o.y, p.x, p.y);
                }
            }
        }
    }
    rep.check(&name(a, "paths"), blocked == 0 && strips > 0, "door paths and drives are free", &format!("{} strips, {} things on them", strips, blocked));

    // parked cars: nothing overlaps one, nor lies where it drives to leave
    let mut cars: Vec<Parked> = Vec::new();
    for n in 0..(side * side) {
        let ctx = Ctx::new(&seed, &mut cache, ccx + n % side - R, ccy + n / side - R);
        let mut l: Vec<Parked> = Vec::new();
        parked_cars(&ctx, &mut l);
        cars.extend_from_slice(&l);
    }
    let mut hemmed = 0;
    for c in cars.iter() {
        for k in -3..4 {
            let s = CarState::at(c.x + (cos(c.angle as f32) as f64) * 50.0 * (k as f64), c.y + (sin(c.angle as f32) as f64) * 50.0 * (k as f64), c.angle);
            let mut hit = false;
            for o in props.iter() {
                if (o.x - s.x).abs() < 200.0 && (o.y - s.y).abs() < 200.0 && hits_obstacle(&s, o) {
                    hit = true;
                }
            }
            if hit {
                hemmed += 1;
                if hemmed <= 3 {
                    println!("     hemmed: car at {:.0} {:.0}, {} units along", c.x, c.y, 50 * k);
                }
                break;
            }
        }
    }
    rep.check(&name(a, "cars"), hemmed == 0 && cars.len() > 0, "every parked car is free to leave", &format!("{} parked cars, {} hemmed in", cars.len(), hemmed));

    // houses, trees, rocks
    let mut in_house = 0;
    let mut in_tree = 0;
    let mut scratch: Vec<Obstacle> = Vec::new();
    for o in props.iter() {
        w.obstacles_near(o.x, o.y, o.reach() + 2.0, &mut scratch);
        for t in scratch.iter() {
            if (t.kind == KIND_TRUNK || t.kind == KIND_ROCK) && overlap(o, t) {
                in_tree += 1;
                if in_tree <= 3 {
                    println!("     in a tree or rock at {:.0} {:.0}", o.x, o.y);
                }
            }
            if t.kind == worldlib::obstacle::KIND_BOX && overlap(t, o) {
                in_house += 1;
            }
        }
    }
    rep.check(&name(a, "solid"), in_house == 0 && in_tree == 0 && props.len() > 0, "nothing in a house, a tree or a rock", &format!("{} obstacles of the dressing, {} in houses, {} in trees or rocks", props.len(), in_house, in_tree));

    // the walk: every house of the chunks that have houses
    let mut chunks = 0;
    let mut doors = 0;
    let mut no_door = 0;
    let mut gardens = 0;
    let mut no_garden = 0;
    for n in 0..(side * side) {
        let cx = ccx + (n % side) - R;
        let cy = ccy + (n / side) - R;
        if (cx - ccx).abs() > R - 1 || (cy - ccy).abs() > R - 1 {
            continue;
        }
        let ctx = Ctx::new(&seed, &mut cache, cx, cy);
        let mut hs: Vec<HouseSpec> = Vec::new();
        houses(&ctx, cx, cy, &mut hs);
        if hs.len() == 0 {
            continue;
        }
        chunks += 1;
        for s in hs.iter() {
            let street = match street_point(&ctx, s) {
                Some(p) => p,
                None => continue,
            };
            let mut near: Vec<Obstacle> = Vec::new();
            w.obstacles_near(street.0, street.1, 1300.0, &mut near);
            for c in cars.iter() {
                if (c.x - street.0).abs() < 1300.0 && (c.y - street.1).abs() < 1300.0 {
                    near.push(car_obstacle(&CarState::at(c.x, c.y, c.angle), 0.0, 57.0));
                }
            }
            // anywhere on the street within a few steps along it (a parked car may stand right before the door)
            let mut out: Vec<(f64, f64)> = Vec::new();
            for k in -5..6 {
                out.push((street.0 - s.fy * 40.0 * (k as f64), street.1 + s.fx * 40.0 * (k as f64)));
            }
            doors += 1;
            let door = at(s, s.door(), s.front_b + 14.0);
            if !walk(&near, door, &out) {
                no_door += 1;
                if no_door <= 3 {
                    println!("     no way to the door at {:.0} {:.0} from {:.0} {:.0}", door.0, door.1, street.0, street.1);
                }
            }
            gardens += 1;
            let wall = s.front_b - s.d - 30.0;
            let goals = [at(s, s.shift, wall), at(s, s.shift - s.w * 0.3, wall), at(s, s.shift + s.w * 0.3, wall), at(s, s.shift, wall - 60.0)];
            let mut reached = false;
            for g in goals.iter() {
                if walk(&near, *g, &out) {
                    reached = true;
                    break;
                }
            }
            if !reached {
                no_garden += 1;
                if no_garden <= 3 {
                    println!("     no way behind the house at {:.0} {:.0}", goals[0].0, goals[0].1);
                }
            }
        }
    }
    rep.check(&name(a, "walk"), no_door == 0 && doors > 0 && chunks >= 12, "from the street to every door", &format!("{} doors in {} chunks, {} shut off", doors, chunks, no_door));
    rep.check(&name(a, "back"), no_garden == 0 && gardens > 0, "and on into the back garden", &format!("{} gardens, {} shut off", gardens, no_garden));

    // the look off: none of it
    let plain = world_of(a, false);
    let mut left: Vec<Obstacle> = Vec::new();
    prop_obstacles(&plain, a, &mut left);
    let mut fences = 0;
    for o in left.iter() {
        if o.kind == KIND_FENCE {
            fences += 1;
        }
    }
    rep.check(&name(a, "off"), fences == 0, "with the look off there is none of it", &format!("{} fences", fences));
}

// Do two footprints overlap? (Points of the smaller, pushed out of the larger.)
fn overlap(a: &Obstacle, b: &Obstacle) -> bool {
    let (big, small) = if a.hu * a.hv >= b.hu * b.hv { (a, b) } else { (b, a) };
    if small.is_box() {
        let n = ((small.hu / 4.0).ceil() as i32).max(1);
        let m = ((small.hv / 4.0).ceil() as i32).max(1);
        for i in -n..n + 1 {
            for j in -m..m + 1 {
                let lu = small.hu * (i as f64) / (n as f64);
                let lv = small.hv * (j as f64) / (m as f64);
                let mut x = small.x + small.ux * lu - small.uy * lv;
                let mut y = small.y + small.uy * lu + small.ux * lv;
                if big.push_out(&mut x, &mut y, 0.01) {
                    return true;
                }
            }
        }
        return false;
    }
    let mut x = small.x;
    let mut y = small.y;
    big.push_out(&mut x, &mut y, small.hu)
}

fn places() {
    for a in AREAS.iter() {
        let seed = seed_of(a);
        let mut cache = cache_of(a);
        let w = world_of(a, true);
        let ctx = Ctx::new(&seed, &mut cache, chunk_of(a.x), chunk_of(a.y));
        println!("{}: ground at its middle {:.0}", a.tag, w.surface(a.x, a.y));
        let mut poles = 0;
        let mut l: Vec<Prop> = Vec::new();
        for dy in -2..3 {
            for dx in -2..3 {
                list_props(&ctx, chunk_of(a.x) + dx, chunk_of(a.y) + dy, &mut l);
                for p in l.iter() {
                    if p.kind == PROP_POLE && poles < 8 {
                        poles += 1;
                        println!("  pole at {:.0} {:.0} along {:.0} {:.0}", p.x, p.y, p.ux, p.uy);
                    }
                }
            }
        }
        let mut n = 0;
        for k in 0..ctx.nlots + ctx.olots.len() {
            let s = if k < ctx.nlots { grid_spec_of(&ctx.seed, &ctx.lots[k], ctx.lot_h[k]) } else { organic_spec_of(&ctx.seed, &ctx.olots[k - ctx.nlots]) };
            let c = house_centre(&s);
            if (c.0 - a.x).abs() + (c.1 - a.y).abs() < 2600.0 && n < 12 {
                n += 1;
                // the compass heading of its front (0 north, 90 east)
                let h = (atan2(s.fx as f32, -s.fy as f32) * 180.0 / PI + 360.0) % 360.0;
                println!("  house at {:.0} {:.0} floor {:.0} faces {:.0} (origin {:.0} {:.0} front_b {:.0} w {:.0} d {:.0} shift {:.0})", c.0, c.1, s.base, h, s.lcx, s.lcy, s.front_b, s.w, s.d, s.shift);
            }
        }
    }
}

fn count() {
    for a in AREAS.iter() {
        let rich = world_of(a, true);
        let mut extra = 0u64;
        let mut most = 0u32;
        let mut base = 0u64;
        let mut n = 0u64;
        let mut micros = 0u64;
        let mut slowest = 0u64;
        for dy in -R..(R + 1) {
            for dx in -R..(R + 1) {
                let cx = chunk_of(a.x) + dx;
                let cy = chunk_of(a.y) + dy;
                let j = match rich.get(cx, cy) {
                    Some(j) => j,
                    None => continue,
                };
                // the dressing alone, built again into a batch of its own
                let mut cache = cache_of(a);
                let seed = seed_of(a);
                let ctx = Ctx::new(&seed, &mut cache, cx, cy);
                let mut b = fang::batch::Batch::new();
                let mut obs: Vec<Obstacle> = Vec::new();
                let start = std::time::Instant::now();
                add_props(&mut b, &ctx, &rich.pal, &rich.slots[j].hn, &mut obs, &mut Vec::new(), cx, cy, true);
                let took = start.elapsed().as_micros() as u64;
                micros += took;
                slowest = slowest.max(took);
                let t = b.triangle_count() as u32;
                extra += t as u64;
                most = most.max(t);
                base += (rich.slots[j].tris - t) as u64;
                n += 1;
            }
        }
        println!("{}: {} chunks, dressing {} triangles a chunk on average, {} at most; the rest of a rich chunk {} on average; {} us a chunk to work out and build, {} at most", a.tag, n, extra / n, most, base / n, micros / n, slowest);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "places" {
        places();
        return;
    }
    if args.len() > 1 && args[1] == "count" {
        count();
        return;
    }
    let mut rep = Report { fails: 0 };
    for a in AREAS.iter() {
        check_area(&mut rep, a);
    }
    if rep.fails == 0 {
        println!("ALL PASS");
    } else {
        println!("{} FAILED", rep.fails);
        std::process::exit(1);
    }
}
