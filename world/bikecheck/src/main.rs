// bikecheck - the bicycles, headless (docs/design/vehicles.md, V2): where they stand (the same from any order of loading, the shares and
// places of the design, none in a doorway, a road, water, a parked car or anything built, and the world's stamp untouched), every number of
// its table by the step itself, the same ride at 30, 60 and 144 frames a second to the bit, coming off, getting on and off, a walker at a
// standing bicycle and what survival makes of a rider. Every number is printed as an integer or a fixed-point text built by hand, so the
// text is the same from every build; tools/check-bikes.sh compares them. Exit status 1 if anything fails.

use fang::math::Vec3;
use fang::host::{Input, BUTTON_LEFT, BUTTON_RIGHT, KEY_DOWN, KEY_E, KEY_F, KEY_I, KEY_LEFT, KEY_RESTART, KEY_RIGHT, KEY_THRUST, KEY_UP, KEY_Z};
use survival::bag::Stack;
use survival::senses::Mind;
use survival::{foe, item, weapon};
use worldgen::civic;
use worldgen::organic_rng::{js_atan2, js_cos, js_sin};
use worldgen::terrain::{Cache, Ctx};
use worldlib::bikemodel::{self, bike_mesh, bone_rest, KINDS};
use worldlib::bikes::{self, bikes_in, ride_step, standing_bikes, Bike, BikeState, Bikes, Placed, U};
use worldlib::cardrive::{hits_box, CarState};
use worldlib::character::{Boom, RUN_SPEED, SIGHT_UP, SPRINT_SPEED};
use worldlib::game::{Game, SEEDS};
use worldlib::obstacle::{Obstacle, KIND_BIKE, KIND_BOX, KIND_CAR, KIND_TRUNK};
use worldlib::parkedcars::{parked_cars, Parked};
use worldlib::survive::{EventKind, Survival};
use worldlib::survive_loot::Ground;
use worldlib::town::{self, HouseSpec};
use worldlib::walker::{self, Press};
use worldlib::world::World;

const AREA: i32 = 5; // the bicycles of the chunks this far round the spawn are checked
const WHERE: i32 = 32; // and this far round the start their places are summed up as one number
const DT: f64 = 1.0 / 30.0;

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

// a fixed-point decimal text of v with d digits
fn fx(v: f64, d: u32) -> String {
    let mut scale = 1.0f64;
    for _ in 0..d {
        scale = scale * 10.0;
    }
    let neg = v < 0.0;
    let a = if neg { -v } else { v };
    let n = (a * scale + 0.5) as u64;
    let s = scale as u64;
    let mut out = String::new();
    if neg && n != 0 {
        out.push('-');
    }
    out.push_str(&(n / s).to_string());
    if d > 0 {
        out.push('.');
        let f = (n % s).to_string();
        for _ in f.len()..(d as usize) {
            out.push('0');
        }
        out.push_str(&f);
    }
    out
}

fn chunk_of(v: f64) -> i32 {
    (v / 1000.0).floor() as i32
}

// ---------------------------------------------------------------- where they stand

fn same(a: &Placed, b: &Placed) -> bool {
    a.x == b.x && a.y == b.y && a.angle == b.angle && a.kind == b.kind && a.paint == b.paint && a.n == b.n
}

// The first chunk, going out from the spawn, with houses of a village round it.
fn village(organic: bool) -> (i32, i32) {
    let mut w = World::with_max(SEEDS[0], 2);
    w.set_organic(organic);
    let mut cache = Cache::new();
    cache.towns.organic = w.cache.towns.organic;
    cache.air.on = w.cache.air.on;
    for ring in 2..40 {
        for dy in -ring..ring + 1 {
            for dx in -ring..ring + 1 {
                if (dx as i32).abs() != ring && (dy as i32).abs() != ring || dx % 3 != 0 || dy % 3 != 0 {
                    continue;
                }
                let ctx = Ctx::new(&w.seed, &mut cache, dx, dy);
                let mut n = 0;
                for k in 0..ctx.nlots {
                    n += (!ctx.lots[k].town && ctx.lots[k].civic == 0) as usize;
                }
                for k in 0..ctx.olots.len() {
                    let o = ctx.olots[k];
                    n += (o.civic == 0 && (o.tx == worldgen::isleroads::FARM || worldgen::roads::town_at(&w.seed, o.tx, o.ty).class != worldgen::roads::TOWN)) as usize;
                }
                if n >= 6 {
                    return (dx, dy);
                }
            }
        }
    }
    (0, 0)
}

fn check_placed(rep: &mut Report, seed_idx: usize, organic: bool, civic_on: bool, mid: (i32, i32), island: bool) {
    let tag = format!("p.{}{}{}{}", if organic { "organic" } else { "grid" }, seed_idx, if civic_on { "c" } else { "" }, if island { "i" } else if mid != (0, 0) { "v" } else { "" });
    let mut w = World::with_max(SEEDS[seed_idx], AREA + 2);
    w.seed.civic = civic_on;
    w.set_organic(organic);
    w.set_rich(true);
    if island {
        // as survival has it: the sea round it, its rivers and its roads
        w.set_relief(true);
        w.set_island(worldgen::island::DEFAULT_RADIUS);
        w.set_sea(true);
        w.set_roads(true);
    }
    w.radius = AREA + 2;
    let stamp = walker::stamp(&mut w);
    let rules = walker::rules(&w);
    w.stream(mid.0, mid.1, AREA + 1, 0);
    // forwards with one cache, backwards with another
    let mut forward: Vec<Placed> = Vec::new();
    let mut back: Vec<Placed> = Vec::new();
    let mut some: Vec<Placed> = Vec::new();
    let mut cache = Cache::new();
    cache.towns.organic = w.cache.towns.organic;
    cache.air.on = w.cache.air.on;
    cache.ready_isle(&w.seed); // (a laid island: its rivers and roads are in the cache)
    let mut most = 0;
    for cy in mid.1 - AREA..mid.1 + AREA {
        for cx in mid.0 - AREA..mid.0 + AREA {
            standing_bikes(&w.seed, &mut w.cache, cx, cy, &mut some);
            most = most.max(some.len());
            forward.extend_from_slice(&some);
        }
    }
    for cy in (mid.1 - AREA..mid.1 + AREA).rev() {
        for cx in (mid.0 - AREA..mid.0 + AREA).rev() {
            standing_bikes(&w.seed, &mut cache, cx, cy, &mut some);
            for k in (0..some.len()).rev() {
                back.push(some[k]);
            }
        }
    }
    back.reverse();
    let equal = forward.len() == back.len() && (0..forward.len()).all(|i| same(&forward[i], &back[i]));
    rep.check(&tag, equal && forward.len() > 0 && most <= bikes::MAX_PER_CHUNK, "the same bicycles in either order of loading", &format!("{} of them, at most {} in a chunk", forward.len(), most));
    // the houses of the area, and against each bicycle what it must not be in
    let mut houses: Vec<(HouseSpec, bool)> = Vec::new();
    let mut cars: Vec<Parked> = Vec::new();
    let mut list: Vec<Parked> = Vec::new();
    for cy in mid.1 - AREA - 1..mid.1 + AREA + 1 {
        for cx in mid.0 - AREA - 1..mid.0 + AREA + 1 {
            let ctx = Ctx::new(&w.seed, &mut w.cache, cx, cy);
            parked_cars(&ctx, &mut list);
            cars.extend_from_slice(&list);
            if cx < mid.0 - AREA || cx >= mid.0 + AREA || cy < mid.1 - AREA || cy >= mid.1 + AREA {
                continue;
            }
            for k in 0..ctx.nlots {
                let s = town::grid_spec_of(&w.seed, &ctx.lots[k], ctx.lot_h[k]);
                if chunk_of(s.lcx) == cx && chunk_of(s.lcy) == cy {
                    houses.push((s, bikes::grid_lot_in_town(&w.seed, &ctx.lots[k])));
                }
            }
            for k in 0..ctx.olots.len() {
                let o = ctx.olots[k];
                let s = town::organic_spec_of(&w.seed, &o);
                if chunk_of(s.lcx) == cx && chunk_of(s.lcy) == cy {
                    let in_town = o.tx != worldgen::isleroads::FARM && worldgen::roads::town_at(&w.seed, o.tx, o.ty).class == worldgen::roads::TOWN;
                    houses.push((s, in_town));
                }
            }
        }
    }
    let (mut door, mut road, mut water, mut car, mut away) = (0, 0, 0, 0, 0);
    for p in forward.iter() {
        let (c, s) = ((p.angle as f32).cos() as f64, (p.angle as f32).sin() as f64);
        for t in [-1.0, 0.0, 1.0] {
            let (x, y) = (p.x + c * bikes::HALF_LENGTH * t, p.y + s * bikes::HALF_LENGTH * t);
            if w.base(x, y).1 > 0.0 {
                road += 1;
            }
            if w.water_over(x, y) > 0.0 {
                water += 1;
            }
        }
        if cars.iter().any(|q| hits_box(&CarState::at(q.x, q.y, q.angle), p.x, p.y, c, s, bikes::HALF_LENGTH, bikes::HALF_WIDTH)) {
            car += 1;
        }
        // its house: it stands before the front, and not in front of the door
        match houses.iter().find(|h| h.0.lcx == p.house.0 && h.0.lcy == p.house.1) {
            Some(h) => {
                let a = (p.x - h.0.lcx) * -h.0.fy + (p.y - h.0.lcy) * h.0.fx;
                let b = (p.x - h.0.lcx) * h.0.fx + (p.y - h.0.lcy) * h.0.fy;
                if (a - h.0.door()).abs() - bikes::HALF_LENGTH < if h.0.civic == 0 { 45.0 } else { 75.0 } {
                    door += 1;
                }
                if b - h.0.front_b > 20.0 || b < h.0.front_b {
                    away += 1;
                }
            }
            None => {
                // (a house over the edge of the area)
            }
        }
    }
    rep.check(&tag, door == 0 && away == 0, "against the front of its house, not in the doorway", &format!("{} in a doorway, {} away from the wall", door, away));
    rep.check(&tag, road == 0 && water == 0 && car == 0, "none on a road, in water or where a car is parked", &format!("{} on a road, {} in water, {} in a car", road, water, car));
    // the public buildings
    let (mut public, mut public_bikes, mut most_public) = (0, 0, 0);
    for h in houses.iter() {
        if h.0.civic == civic::SCHOOL || h.0.civic == civic::POLICE || h.0.civic == civic::TERMINAL {
            // (the bicycles stand at its front, and are listed for the area alone)
            let (hx, hy) = (((h.0.lcx + h.0.fx * h.0.front_b) / 1000.0).floor() as i32, ((h.0.lcy + h.0.fy * h.0.front_b) / 1000.0).floor() as i32);
            if hx < mid.0 - AREA || hx >= mid.0 + AREA || hy < mid.1 - AREA || hy >= mid.1 + AREA {
                continue;
            }
            let here = forward.iter().filter(|p| p.house == (h.0.lcx, h.0.lcy)).count();
            public += 1;
            public_bikes += here;
            most_public = most_public.max(here);
        }
    }
    if civic_on {
        rep.check(&tag, public > 0 && public_bikes >= 2 * public && most_public <= 4, "2 to 4 at a school and a police station", &format!("{} such buildings, {} bicycles, at most {}", public, public_bikes, most_public));
    let after = (walker::stamp(&mut w), walker::rules(&w));
    rep.check(&tag, after == (stamp, rules), "the world's stamp and rules are what they were", &format!("{} {}", after.0, after.1));
    }
    // kept: nothing built is where one stands, and the world is what it was
    // (the stamp has been to the landing and back)
    w.stream(mid.0, mid.1, AREA + 1, 0);
    let mut kept = Bikes::new();
    for _i in 0..300 {
        kept.stream(&mut w, mid.0, mid.1);
    }
    let mut stands: Vec<Bike> = Vec::new();
    let mut obs: Vec<Obstacle> = Vec::new();
    let (mut held, mut fouled, mut seeded) = (0, 0, 0);
    for cy in mid.1 - AREA..mid.1 + AREA {
        for cx in mid.0 - AREA..mid.0 + AREA {
            kept.standing(cx, cy, &mut stands);
            seeded += forward.iter().filter(|p| chunk_of(p.x) == cx && chunk_of(p.y) == cy).count();
            for b in stands.iter() {
                held += 1;
                w.obstacles_near(b.x, b.y, 120.0, &mut obs);
                if obs.iter().any(|o| o.kind != KIND_BIKE && o.kind != KIND_CAR && !o.rooftop && o.blocks_at(b.z + 6.0) && bikes::overlaps(o, b.x, b.y, b.angle)) {
                    fouled += 1;
                }
            }
        }
    }
    rep.check(&tag, fouled == 0 && held * 10 >= seeded * 7, "the keeper stands them where nothing is built", &format!("{} of {} kept, {} fouled", held, seeded, fouled));
}

// Where every bicycle of many chunks stands, as one number: a change that only makes the list cheaper must leave it as it is.
fn check_where(rep: &mut Report, seed_idx: usize, organic: bool, civic_on: bool, island: bool) {
    let mut w = World::with_max(SEEDS[seed_idx], 2);
    w.seed.civic = civic_on;
    w.set_organic(organic);
    w.set_rich(true);
    if island {
        w.set_relief(true); // (without it there are no rivers and no roads of its own)
        w.set_island(worldgen::island::DEFAULT_RADIUS);
        w.set_sea(true);
        w.set_roads(true);
    }
    if island {
        rep.check("w.laid", w.seed.laid(), "the island of the next line has its rivers and roads", "");
    }
    let mut some: Vec<Placed> = Vec::new();
    let mut hash = 0xcbf29ce484222325u64;
    let mut n = 0;
    for cy in -WHERE..WHERE {
        for cx in -WHERE..WHERE {
            standing_bikes(&w.seed, &mut w.cache, cx, cy, &mut some);
            n += some.len();
            for p in some.iter() {
                let parts = [cx as u64, cy as u64, p.x.to_bits(), p.y.to_bits(), p.angle.to_bits(), p.lean.to_bits() as u64, p.kind as u64, p.paint as u64, p.n as u64];
                for i in 0..parts.len() {
                    hash = (hash ^ parts[i]).wrapping_mul(0x100000001b3);
                }
            }
        }
    }
    let tag = format!("w.{}{}{}{}", if organic { "organic" } else { "grid" }, seed_idx, if civic_on { "c" } else { "" }, if island { "i" } else { "" });
    rep.check(&tag, n > 0, "where they stand, as one number", &format!("{} bicycles in {} chunks, {}", n, 4 * WHERE * WHERE, hash));
}

fn check_shares(rep: &mut Report, organic: bool) {
    let mut w = World::with_max(SEEDS[0], 2);
    w.set_organic(organic);
    let mut n = [0usize; 2];
    let mut with = [0usize; 2];
    let mut some: Vec<Placed> = Vec::new();
    let mut r = 0;
    // ring after ring of chunks until there are a few hundred houses of each kind
    while (n[0] < 100 || n[1] < 300) && r < 40 {
        for cy in -r - 1..r + 1 {
            for cx in -r - 1..r + 1 {
                if cx != -r - 1 && cx != r && cy != -r - 1 && cy != r {
                    continue;
                }
                let ctx = Ctx::new(&w.seed, &mut w.cache, cx, cy);
                let mut houses: Vec<((f64, f64), bool)> = Vec::new();
                for k in 0..ctx.nlots {
                    let s = town::grid_spec_of(&w.seed, &ctx.lots[k], ctx.lot_h[k]);
                    if s.civic == 0 && chunk_of(s.lcx) == cx && chunk_of(s.lcy) == cy {
                        houses.push(((s.lcx, s.lcy), bikes::grid_lot_in_town(&w.seed, &ctx.lots[k])));
                    }
                }
                for k in 0..ctx.olots.len() {
                    let o = ctx.olots[k];
                    let s = town::organic_spec_of(&w.seed, &o);
                    if s.civic == 0 && chunk_of(s.lcx) == cx && chunk_of(s.lcy) == cy {
                        let in_town = o.tx != worldgen::isleroads::FARM && worldgen::roads::town_at(&w.seed, o.tx, o.ty).class == worldgen::roads::TOWN;
                        houses.push(((s.lcx, s.lcy), in_town));
                    }
                }
                // (a house's bicycle may stand over the border, in the next chunk)
                let mut near: Vec<Placed> = Vec::new();
                if houses.len() > 0 {
                    for dy in -1..2 {
                        for dx in -1..2 {
                            standing_bikes(&w.seed, &mut w.cache, cx + dx, cy + dy, &mut some);
                            near.extend_from_slice(&some);
                        }
                    }
                }
                for h in houses.iter() {
                    let k = h.1 as usize;
                    n[k] += 1;
                    with[k] += near.iter().any(|p| p.house == h.0) as usize;
                }
            }
        }
        r += 1;
    }
    let share = |k: usize| if n[k] > 0 { with[k] as f64 / n[k] as f64 } else { 0.0 };
    let tag = if organic { "q.organic" } else { "q.grid" };
    rep.check(tag, n[1] >= 300 && share(1) > 0.10 && share(1) < 0.17, "about 1 house in 7 in towns", &format!("{} of {} ({})", with[1], n[1], fx(share(1), 3)));
    rep.check(tag, n[0] >= 50 && share(0) > 0.17 && share(0) < 0.31, "about 1 in 4 in villages and at farms", &format!("{} of {} ({})", with[0], n[0], fx(share(0), 3)));
}

// The footprint and the meshes.
fn check_shapes(rep: &mut Report) {
    let trunk = |x: f64, y: f64| {
        let mut o = Obstacle::new(KIND_TRUNK);
        o.x = x;
        o.y = y;
        o.hu = 8.0;
        bikes::overlaps(&o, 0.0, 0.0, 0.0)
    };
    let side = bikes::HALF_WIDTH + 8.0;
    let end = bikes::HALF_LENGTH + 8.0;
    let ok = !trunk(0.0, side + 0.5) && !trunk(0.0, -side - 0.5) && trunk(0.0, side - 0.5) && !trunk(end + 0.5, 0.0) && trunk(end - 0.5, 0.0);
    rep.check("t.shape", ok && bikes::HALF_LENGTH * 2.0 == 1.75 * U && bikes::HALF_WIDTH * 2.0 == 0.5 * U, "a footprint of 1.75 by 0.5 m, which goes between two trunks just wider", "");
    let mut far = 0;
    let (mut length, mut wheel) = (0.0f64, 0.0f64);
    for k in 0..KINDS {
        far = far.max(bike_mesh(k as u8, 0, true).colors.len());
        let m = bike_mesh(k as u8, 0, false);
        let (mut lo, mut hi) = (0.0f64, 0.0f64);
        for i in 0..m.positions.len() {
            let b = m.bones[i] as usize;
            // (renderer units of 3 m)
            let x = (m.positions[i].x + bone_rest(b).x) as f64 * 3.0;
            lo = lo.min(x);
            hi = hi.max(x);
            if b == 1 {
                let p = m.positions[i];
                wheel = wheel.max(2.0 * 3.0 * ((p.x * p.x + p.y * p.y) as f64).sqrt());
            }
        }
        length = length.max(hi - lo);
    }
    rep.check("t.mesh", far < 150 && far > 0 && length > 1.7 && length < 1.85 && wheel > 0.66 && wheel < 0.7, "about 1.75 m long, wheels of 0.68 m, far off under 150 triangles", &format!("{} m long, wheels {} m, {} triangles far", fx(length, 2), fx(wheel, 2), far));
}

// ---------------------------------------------------------------- the step, by the table

const RUN: f64 = 2800.0; // 84 m

// A straight way of `length` over ground of one kind with a grade in [lo, hi] all along, no water: (x, y, angle, grade).
fn find_way(w: &World, mx: f64, my: f64, factor: f64, lo: f64, hi: f64, length: f64) -> Option<(f64, f64, f64, f64)> {
    let ways = [(0.0, 1.0, 0.0), (1.5707963267948966, 0.0, 1.0), (3.141592653589793, -1.0, 0.0), (-1.5707963267948966, 0.0, -1.0)];
    for iy in 0..160 {
        for ix in 0..160 {
            let x = mx - 4000.0 + (ix as f64) * 50.0;
            let y = my - 4000.0 + (iy as f64) * 48.0;
            if bikes::ground_factor(w, x, y) != factor {
                continue;
            }
            for way in ways.iter() {
                let n = (length / 20.0) as i32;
                let mut ok = true;
                for k in 0..n {
                    let at = (k as f64) * 20.0;
                    let (px, py) = (x + way.1 * at, y + way.2 * at);
                    if (px - mx).abs() > 4800.0 || (py - my).abs() > 4800.0 {
                        ok = false;
                        break;
                    }
                    let g = (w.footing(px + way.1 * 20.0, py + way.2 * 20.0) - w.footing(px, py)) / 20.0;
                    if g < lo || g > hi || bikes::ground_factor(w, px, py) != factor || w.water_over(px, py) > 0.0 {
                        ok = false;
                        break;
                    }
                }
                if ok {
                    let g = (w.footing(x + way.1 * length, y + way.2 * length) - w.footing(x, y)) / length;
                    return Some((x, y, way.0, g));
                }
            }
        }
    }
    None
}

fn press(ahead: i32, aside: i32, hard: bool) -> Press {
    Press { ahead: (128 + ahead * 127) as u8, aside: (128 + aside * 127) as u8, held: if hard { walker::SPRINT } else { 0 }, yaw: 0, pitch: 0 }
}

// `n` steps with what is pressed; the last coming off, if any.
fn steps(w: &World, s: &mut BikeState, p: Press, n: usize) -> Option<f64> {
    let mut near: Vec<Obstacle> = Vec::new();
    let mut off = None;
    for _i in 0..n {
        let (next, came) = ride_step(s, &p, w, None, &mut near);
        *s = next;
        if came.is_some() {
            off = came;
        }
    }
    off
}

fn ride_from(w: &World, at: (f64, f64, f64, f64), speed: f64) -> BikeState {
    let mut s = BikeState::at(w, at.0, at.1, at.2);
    s.speed = speed * U;
    s
}

fn far(a: &BikeState, b: &BikeState) -> f64 {
    ((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)).sqrt() / U
}

fn table_world(island: u32) -> World {
    let mut w = World::with_max(SEEDS[0], 7);
    if island > 0 {
        w.set_island(island);
        w.set_sea(true);
    }
    w.set_relief(true);
    w.set_organic(false);
    w.radius = 7;
    w.stream(0, 0, 5, 0);
    w
}

fn check_table(rep: &mut Report) {
    let mut w = table_world(0);
    w.collide = false;
    let flat = find_way(&w, 0.0, 0.0, 1.0, -0.004, 0.004, RUN);
    let grass = find_way(&w, 0.0, 0.0, bikes::ON_GRASS, -0.02, 0.02, 700.0);
    let mut hill = table_world(0);
    hill.collide = false;
    let mut up = None;
    for k in 0..12 {
        if k > 0 {
            // (hills are not at every spawn: farther out)
            let c = 9000.0 * (((k + 3) / 4) as f64);
            let way = [(c, 0.0), (0.0, c), (-c, 0.0), (0.0, -c)][((k - 1) % 4) as usize];
            hill.stream(chunk_of(way.0), chunk_of(way.1), 5, 0);
            up = find_way(&hill, way.0, way.1, bikes::ON_GRASS, 0.07, 0.14, 400.0);
        } else {
            up = find_way(&hill, 0.0, 0.0, bikes::ON_GRASS, 0.07, 0.14, 400.0);
        }
        if up.is_some() {
            break;
        }
    }
    match flat {
        None => rep.check("t.road", false, "a flat road", "none found"),
        Some(at) => {
            let mut s = ride_from(&w, at, 0.0);
            steps(&w, &mut s, press(1, 0, false), 36);
            let off = s.speed as f32;
            rep.check("t.start", off > RUN_SPEED, "1.2 s from a stand it is faster than one runs", &format!("{} m/s", fx(s.speed / U, 2)));
            steps(&w, &mut s, press(1, 0, false), 84);
            let cruise = s.speed / U;
            rep.check("t.cruise", cruise > 9.7 && cruise < 10.1, "cruise on a road 10 m/s", &format!("{} m/s", fx(cruise, 2)));
            let mut h = ride_from(&w, at, 10.0);
            steps(&w, &mut h, press(1, 0, true), 60);
            rep.check("t.hard", h.speed / U > 13.6 && h.speed / U < 14.1, "pedalling hard 14 m/s", &format!("{} m/s", fx(h.speed / U, 2)));
            let (easy, hard) = (bikes::CRUISE * bikes::ON_GRASS, bikes::HARD * bikes::ON_GRASS);
            rep.check("t.beats", easy > 1.3 * RUN_SPEED as f64 && hard > 1.15 * SPRINT_SPEED as f64 && bikes::HARD <= 480.0, "also on grass it beats a runner and a sprinter, and on a road no car is slower", &format!("{} and {} m/s on grass", fx(easy / U, 1), fx(hard / U, 1)));
            let from = ride_from(&w, at, 10.0);
            let mut c = from;
            let mut n = 0;
            while c.speed > 0.0 && n < 900 {
                steps(&w, &mut c, press(0, 0, false), 1);
                n += 1;
            }
            rep.check("t.coast", far(&from, &c) > 55.0 && far(&from, &c) < 85.0, "from 10 m/s it coasts about 70 m", &format!("{} m in {} s", fx(far(&from, &c), 1), fx((n as f64) * DT, 1)));
            let mut b = from;
            let mut n = 0;
            while b.speed > 0.0 && n < 900 {
                steps(&w, &mut b, press(-1, 0, false), 1);
                n += 1;
            }
            rep.check("t.brake", far(&from, &b) > 5.5 && far(&from, &b) < 7.5, "the brakes stop it in under 7 m", &format!("{} m in {} s", fx(far(&from, &b), 2), fx((n as f64) * DT, 2)));
            steps(&w, &mut b, press(-1, 0, false), 45);
            rep.check("t.back", b.speed / U < -0.9 && b.speed / U > -1.1, "and then it is walked back", &format!("{} m/s", fx(b.speed / U, 2)));
            // the circle, the wheels and the lean, with the handlebar over: held at a speed for a second and a half
            let (mut text, mut ok, mut wheels, mut leans) = (String::new(), true, 0.0f64, Vec::new());
            let (mut last, mut quickest) = (0.0f64, 0.0f64);
            for v in [1.5, 4.0, 4.8, 7.5, 10.0, 14.0, 19.0] {
                let mut t = ride_from(&w, at, v);
                let end = |t: &BikeState, way: f64| (t.x + js_cos(t.angle) * way * 0.54 * U, t.y + js_sin(t.angle) * way * 0.54 * U);
                let mut radius = 0.0;
                for k in 0..45 {
                    t.speed = v * U;
                    // (round and round on the spot, so that it stays on the road)
                    t.x = at.0;
                    t.y = at.1;
                    let (was, front, rear) = (t, end(&t, 1.0), end(&t, -1.0));
                    steps(&w, &mut t, press(0, 1, false), 1);
                    let (f, r) = (end(&t, 1.0), end(&t, -1.0));
                    let went = |a: (f64, f64), b: (f64, f64)| js_atan2(b.1 - a.1, b.0 - a.0);
                    let turn = |a: f64| a - 6.283185307179586 * ((a + 3.141592653589793) / 6.283185307179586).floor();
                    let middle = was.angle + turn(t.angle - was.angle) * 0.5;
                    let points = js_atan2(bikes::tan_wheel(t.steer, t.speed), 1.0);
                    // the front wheel goes where it points, and the rear one along the frame
                    wheels = wheels.max(turn(went(front, f) - middle - points).abs()).max(turn(went(rear, r) - middle).abs());
                    radius = t.speed * DT / turn(t.angle - was.angle) / U;
                    quickest = quickest.max(turn(t.angle - was.angle) / DT);
                    ok = ok && (v > 5.0 || t.lean == 0.0) && (k < 10 || radius > last);
                }
                last = radius;
                leans.push(t.lean * 57.29577951308232);
                text.push_str(&format!("{} m/s: {} m, {} deg; ", fx(v, 1), fx(radius, 2), fx(t.lean * 57.29577951308232, 1)));
            }
            rep.check("t.turn", ok && last > 30.0 && quickest < 2.2, "a tight circle when slow, growing with the speed", &format!("{}at the most {} rad/s", text, fx(quickest, 2)));
            rep.check("t.wheels", wheels < 0.02, "the front wheel goes where it points and the rear one follows the frame", &format!("{} rad off at the most", fx(wheels, 4)));
            rep.check("t.lean", leans[3] == 0.0 && leans[4] < 2.0 && leans[5] > 5.0 && leans[5] < 12.0 && leans[6] < 15.0, "as good as upright up to cruising, and a little lean only when it is pedalled hard", &text);
            // what is seen turn is the front wheel: more than the frame leans, at every speed, to the side that is steered to
            let mut seen = String::new();
            let mut shows = true;
            for (k, v) in [1.5, 4.0, 4.8, 7.5, 10.0, 14.0, 19.0].iter().enumerate() {
                let drawn = bikes::turned_by(1.0, v * U) as f64 * 57.29577951308232;
                shows = shows && drawn > 14.0 && drawn > leans[k] && bikes::turned_by(-1.0, v * U) == -bikes::turned_by(1.0, v * U) && bikes::turned_by(0.0, v * U) == 0.0;
                seen.push_str(&format!("{} m/s: {} deg; ", fx(*v, 1), fx(drawn, 1)));
            }
            rep.check("t.shown", shows, "one sees the front wheel turn, more than the frame leans", &seen);
        }
    }
    match grass {
        None => rep.check("t.grass", false, "flat grass", "none found"),
        Some(at) => {
            let mut s = ride_from(&w, at, 5.0);
            steps(&w, &mut s, press(1, 0, false), 60);
            let want = bikes::CRUISE / U * bikes::ON_GRASS / (1.0 + 6.666666666666667 * at.3.max(0.0));
            rep.check("t.grass", (s.speed / U - want).abs() < 0.5, "0.75 of the speed on grass", &format!("{} m/s", fx(s.speed / U, 2)));
        }
    }
    match up {
        None => rep.check("t.up", false, "a slope of about 1 in 10", "none found"),
        Some(at) => {
            let mut s = ride_from(&hill, at, 10.0 * 0.45);
            steps(&hill, &mut s, press(1, 0, false), 45);
            let of = s.speed / (bikes::CRUISE * bikes::ON_GRASS);
            // (0.6 at 1 in 10)
            let tenth = of * (1.0 + 6.666666666666667 * at.3) / (1.0 + 6.666666666666667 * 0.1);
            rep.check("t.up", tenth > 0.5 && tenth < 0.72, "up 1 in 10 about 0.6 of the speed", &format!("grade {}: {} of it, {} at 1 in 10", fx(at.3, 3), fx(of, 2), fx(tenth, 2)));
            let top = (at.0 + (at.2 as f32).cos() as f64 * 400.0, at.1 + (at.2 as f32).sin() as f64 * 400.0, at.2 + 3.141592653589793, -at.3);
            let mut d = ride_from(&hill, top, 0.0);
            steps(&hill, &mut d, press(0, 0, false), 60);
            rep.check("t.down", d.speed / U > 0.5, "downhill it rolls by itself", &format!("{} m/s after 2 s from a stand", fx(d.speed / U, 2)));
            let mut t = ride_from(&hill, top, 25.0);
            steps(&hill, &mut t, press(0, 0, false), 1);
            rep.check("t.top", t.speed <= bikes::TOP, "up to 19 m/s", &format!("{} m/s", fx(t.speed / U, 2)));
        }
    }
    // sand: along the sea of the smallest island, east of the middle
    let mut isle = table_world(worldgen::island::MIN_RADIUS);
    isle.collide = false;
    let mut shore = 0.0;
    let mut x = 100.0 * U;
    while x < 2000.0 * U && shore == 0.0 {
        if worldgen::island::sea_depth(&isle.seed, x, 0.0) > 0.0 {
            shore = x;
        }
        x += 20.0;
    }
    let mut found = None;
    for k in 0..150 {
        let x = shore - worldgen::island::BEACH + (k as f64) * 10.0;
        isle.stream(chunk_of(x), 0, 2, 0);
        if bikes::ground_factor(&isle, x, 0.0) == bikes::ON_SAND && isle.water_over(x, 0.0) < -3.0 && isle.water_over(x + 100.0, 0.0) < 0.0 {
            found = Some(x);
            break;
        }
    }
    match found {
        None => rep.check("t.sand", false, "a beach", "none found"),
        Some(x) => {
            let mut s = BikeState::at(&isle, x, 0.0, 0.0);
            s.speed = 3.9 * U;
            steps(&isle, &mut s, press(1, 0, false), 20);
            let half = 0.54 * U;
            let g = ((isle.footing(s.x + half, s.y) - isle.footing(s.x - half, s.y)) / (2.0 * half)).max(0.0);
            let want = bikes::CRUISE / U * bikes::ON_SAND / (1.0 + 6.666666666666667 * g);
            rep.check("t.sand", (s.speed / U - want).abs() < 0.4, "0.65 of the speed on sand", &format!("{} m/s up a grade of {}", fx(s.speed / U, 2), fx(g, 3)));
            // into the water: from a little way off it, down every line that leads there
            let mut wet = 0;
            let mut dry = 0;
            let mut text = String::new();
            let mut near: Vec<Obstacle> = Vec::new();
            for line in 0..24 {
                let y = (line as f64) * 130.0 - 1500.0;
                let mut edge = shore - 3.0 * worldgen::island::BEACH;
                isle.stream(chunk_of(edge), chunk_of(y), 2, 0);
                while edge < shore + worldgen::island::SURF && isle.water_over(edge, y) <= bikes::HAND {
                    edge += 5.0;
                    isle.stream(chunk_of(edge), chunk_of(y), 1, 0);
                }
                let from = edge - 200.0;
                isle.stream(chunk_of(from), chunk_of(y), 2, 0);
                if isle.water_over(from + bikes::HALF_LENGTH, y) > 0.0 || isle.water_over(edge, y) <= bikes::HAND {
                    continue;
                }
                let mut w = BikeState::at(&isle, from, y, 0.0);
                w.speed = 3.0 * U;
                let mut deepest = -1.0e9f64;
                for _i in 0..600 {
                    isle.stream(chunk_of(w.x), chunk_of(w.y), 1, 0);
                    w = ride_step(&w, &press(1, 0, false), &isle, None, &mut near).0;
                    deepest = deepest.max(isle.water_over(w.x + bikes::HALF_LENGTH, w.y));
                    if w.speed == 0.0 {
                        break;
                    }
                }
                // (only where the water is what stopped it: deeper a step ahead)
                if w.speed == 0.0 && isle.water_over(w.x + bikes::HALF_LENGTH + 12.0, w.y) > bikes::HAND {
                    if deepest > bikes::HAND {
                        dry += 1;
                    } else if deepest > 0.0 {
                        wet += 1;
                        if wet == 1 {
                            text = format!("front wheel in {} cm", fx(deepest * 3.0, 1));
                        }
                    }
                }
            }
            rep.check("t.water", wet > 0 && dry == 0, "it stops at water deeper than a hand", &format!("{} wheel wet and stopped, {} deeper, {}", wet, dry, text));
        }
    }
    // what it runs into: the side of a house
    let mut built = table_world(0);
    built.collide = true;
    let mut near: Vec<Obstacle> = Vec::new();
    built.obstacles_near(0.0, 0.0, 3000.0, &mut near);
    let mut seen = 0;
    let mut hits = [0usize; 2];
    let mut slow_off = 0;
    for o in near.clone().iter() {
        if o.kind != KIND_BOX || o.hu < 20.0 || o.hv < 40.0 || seen >= 6 {
            continue;
        }
        let back = o.hu + bikes::HALF_LENGTH + 25.0;
        let (x, y) = (o.x - o.ux * back, o.y - o.uy * back);
        let angle = (o.uy as f32).atan2(o.ux as f32) as f64;
        let start = BikeState::at(&built, x, y, angle);
        if (start.z - o.z0).abs() > 60.0 || bikes::overlaps(o, x, y, angle) {
            continue;
        }
        seen += 1;
        let mut s = start;
        s.speed = 10.0 * U;
        if steps(&built, &mut s, press(1, 0, false), 30).is_some() {
            hits[0] += 1;
        }
        let mut s = start;
        s.speed = 6.5 * U;
        if steps(&built, &mut s, press(0, 0, false), 45).is_some() {
            slow_off += 1;
        } else if s.speed == 0.0 {
            hits[1] += 1;
        }
    }
    rep.check("t.off", seen > 0 && hits[0] == seen, "into a wall faster than 8 m/s: off", &format!("{} of {}", hits[0], seen));
    rep.check("t.stop", slow_off == 0 && hits[1] > 0, "slower: it only stops", &format!("{} of {} stopped there, {} threw the rider", hits[1], seen, slow_off));
}

// ---------------------------------------------------------------- the game

fn new_game() -> Game {
    let mut g = Game::with_options(8, true, true, false);
    g.world.radius = 8;
    g.enable_cars();
    g.enable_bikes();
    g
}

fn input(keys: u64, dt: f32) -> Input {
    Input { keys: keys, dt: dt, buttons: 0, dx: 0, dy: 0, wheel: 0 }
}

fn step(g: &mut Game, keys: u64) {
    g.update(&input(keys, 1.0 / 60.0));
    g.update_horde(&input(keys, 1.0 / 60.0));
}

fn hold(g: &mut Game, keys: u64, frames: usize) {
    for _i in 0..frames {
        step(g, keys);
    }
}

fn keeper(g: &Game) -> &Bikes {
    match &g.bikes {
        Some(b) => b,
        None => std::process::exit(2),
    }
}

// A bicycle of the seed's near the spawn, once the game keeps them all.
fn some_bike(g: &mut Game) -> Option<Bike> {
    hold(g, 0, 250);
    let mut list: Vec<Bike> = Vec::new();
    let (ccx, ccy) = (g.ccx, g.ccy);
    for ring in 0..6 {
        for dy in -ring..ring + 1 {
            for dx in -ring..ring + 1 {
                keeper(g).standing(ccx + dx, ccy + dy, &mut list);
                if list.len() > 0 {
                    return Some(list[0]);
                }
            }
        }
    }
    None
}

// The figure beside a bicycle, a step out from its left side or its right, facing it.
fn walk_to(g: &mut Game, b: &Bike, out: f64) -> bool {
    let (c, s) = ((b.angle as f32).cos() as f64, (b.angle as f32).sin() as f64);
    g.world.stream(chunk_of(b.x), chunk_of(b.y), 1, 0);
    let mut near: Vec<Obstacle> = Vec::new();
    for side in [-1.0, 1.0] {
        let (x, y) = (b.x - s * out * side, b.y + c * out * side);
        let (mut px, mut py) = (x, y);
        if g.world.collide_circle(&mut px, &mut py, 8.0, g.world.footing(x, y), &mut near) {
            continue;
        }
        let yaw = (-((b.x - x) as f32)).atan2(-((b.y - y) as f32));
        g.ch.place(x, y, yaw);
        g.ch.z = g.world.footing(x, y);
        g.boom = Boom::new(yaw);
        return true;
    }
    false
}

fn check_on_off(rep: &mut Report) {
    let mut g = new_game();
    let b = match some_bike(&mut g) {
        Some(b) => b,
        None => {
            rep.check("g.one", false, "a bicycle near the spawn", "none");
            return;
        }
    };
    // what the keeper keeps is what bikes_in says, chunk by chunk
    let (ccx, ccy) = (g.ccx, g.ccy);
    let (mut held, mut said, mut apart) = (0, 0, 0);
    let mut list: Vec<Bike> = Vec::new();
    let mut alone: Vec<Placed> = Vec::new();
    for dy in -5..6 {
        for dx in -5..6 {
            if !bikes_in(&mut g.world, ccx + dx, ccy + dy, &mut alone) {
                apart += 1;
                continue;
            }
            keeper(&g).standing(ccx + dx, ccy + dy, &mut list);
            held += list.len();
            said += alone.len();
            apart += (list.len() != alone.len() || list.iter().zip(alone.iter()).any(|(a, b)| a.x != b.x || a.y != b.y || a.angle != b.angle || a.kind != b.kind || a.paint != b.paint)) as usize;
        }
    }
    rep.check("g.same", held > 0 && apart == 0, "the game keeps what bikes_in answers", &format!("{} kept, {} answered, {} chunks apart", held, said, apart));
    // a walker stops at it
    walk_to(&mut g, &b, 80.0);
    let (x0, y0) = (g.ch.x, g.ch.y);
    hold(&mut g, KEY_UP, 150);
    let (c, s) = ((b.angle as f32).cos() as f64, (b.angle as f32).sin() as f64);
    let side = |x: f64, y: f64| (y - b.y) * c - (x - b.x) * s;
    let went = ((g.ch.x - x0) * (g.ch.x - x0) + (g.ch.y - y0) * (g.ch.y - y0)).sqrt();
    rep.check("g.wall", side(x0, y0) * side(g.ch.x, g.ch.y) > 0.0 && side(g.ch.x, g.ch.y).abs() >= bikes::HALF_WIDTH && went > 20.0, "walking into a standing one stops there", &format!("went {} units, {} from its middle line", fx(went, 0), fx(side(g.ch.x, g.ch.y).abs(), 1)));
    walk_to(&mut g, &b, 36.0);
    hold(&mut g, 0, 5);
    rep.check("g.reach", g.bike_in_reach().is_some(), "beside it F would ride", "");
    let count = |g: &Game| {
        let mut list: Vec<Bike> = Vec::new();
        keeper(g).standing(chunk_of(b.x), chunk_of(b.y), &mut list);
        list.len()
    };
    let before = count(&g);
    step(&mut g, KEY_F);
    step(&mut g, 0);
    rep.check("g.on", g.riding() && !g.driving() && g.ch.riding() && count(&g) == before - 1, "F gets on, and it no longer stands there", &format!("{} stood, {} now", before, count(&g)));
    for _i in 0..60 {
        let mut i = input(0, 1.0 / 60.0);
        i.dy = -60;
        g.update(&i);
    }
    rep.check("g.up", g.riding() && (g.cam.pitch - SIGHT_UP).abs() < 0.001 && g.cam.alt > g.ch.z, "in the saddle one looks up as far as on foot, over the ground", &format!("{}, {} up", fx(g.cam.pitch as f64, 2), fx(g.cam.alt - g.ch.z, 0)));
    hold(&mut g, KEY_UP, 90);
    let fast = match keeper(&g).ridden {
        Some(r) => r.state.speed / U,
        None => 0.0,
    };
    step(&mut g, KEY_F);
    step(&mut g, 0);
    rep.check("g.fast", g.riding() == (fast > 1.6), "no getting off above walking speed", &format!("at {} m/s", fx(fast, 1)));
    hold(&mut g, KEY_DOWN, 40);
    hold(&mut g, 0, 60);
    step(&mut g, KEY_F);
    step(&mut g, 0);
    let at = (g.ch.x, g.ch.y);
    rep.check("g.off", !g.riding() && !g.ch.riding() && g.char_mode, "F gets off a standing one", &format!("at x {} y {}", fx(at.0, 0), fx(at.1, 0)));
    let left = g.bike_in_reach().is_some();
    // far away and back: it is where it was left
    let here = (chunk_of(at.0), chunk_of(at.1));
    g.teleport(at.0 + 40000.0, at.1, 0.0);
    hold(&mut g, 0, 250);
    g.teleport(at.0, at.1, 0.0);
    hold(&mut g, 0, 300);
    let mut list: Vec<Bike> = Vec::new();
    let mut there = false;
    for dy in -1..2 {
        for dx in -1..2 {
            keeper(&g).standing(here.0 + dx, here.1 + dy, &mut list);
            there = there || list.iter().any(|q| (q.x - at.0).abs() < 60.0 && (q.y - at.1).abs() < 60.0 && !q.lies());
        }
    }
    rep.check("g.kept", left && there && count(&g) == before - 1 + if chunk_of(at.0) == chunk_of(b.x) && chunk_of(at.1) == chunk_of(b.y) { 1 } else { 0 }, "left there it stays, and no new one takes its place", "");
    let made = g.spawn_bike();
    hold(&mut g, 0, 2);
    rep.check("g.spawn", made && g.bike_in_reach().is_some(), "the console's bicycle stands beside the player", "");
}

// The same keys by the number of the step, at three rates of frames: the same place to the bit.
fn keys_at(n: u64) -> u64 {
    if n < 60 {
        KEY_UP
    } else if n < 120 {
        KEY_UP | KEY_RIGHT
    } else if n < 200 {
        KEY_UP | KEY_THRUST | KEY_LEFT
    } else if n < 260 {
        KEY_DOWN
    } else {
        KEY_UP | KEY_LEFT
    }
}

fn check_rates(rep: &mut Report) {
    let mut ends: Vec<[u64; 6]> = Vec::new();
    let mut text = String::new();
    for rate in [30, 60, 144] {
        let mut g = new_game();
        let b = match some_bike(&mut g) {
            Some(b) => b,
            None => {
                rep.check("g.rates", false, "a bicycle near the spawn", "none");
                return;
            }
        };
        walk_to(&mut g, &b, 36.0);
        hold(&mut g, 0, 5);
        step(&mut g, KEY_F);
        // (no walls: the ride is the whole script)
        g.world.collide = false;
        let start = keeper(&g).steps;
        let dt = 1.0 / (rate as f32);
        let mut frames = 0;
        while g.riding() && keeper(&g).steps - start < 360 && frames < 3000 {
            let k = keys_at(keeper(&g).steps - start);
            g.update(&input(k, dt));
            frames += 1;
        }
        let s = match keeper(&g).ridden {
            Some(r) => r.state,
            None => BikeState::at(&g.world, g.ch.x, g.ch.y, 0.0),
        };
        ends.push([s.x.to_bits(), s.y.to_bits(), s.z.to_bits(), s.angle.to_bits(), s.speed.to_bits(), keeper(&g).steps - start]);
        text.push_str(&format!("{} fps: {} frames, x {} y {}, {} steps; ", rate, frames, fx(s.x, 2), fx(s.y, 2), keeper(&g).steps - start));
    }
    rep.check("g.rates", ends[0] == ends[1] && ends[1] == ends[2] && ends[0][5] == 360, "a ride at 30, 60 and 144 frames a second ends in the same place to the bit", &text);
}

fn check_survival(rep: &mut Report) {
    let mut g = new_game();
    g.enable_survival();
    // (a flat bit of the world to ride in, without walls to meet and without zombies)
    g.world.collide = false;
    let at = (g.ch.x, g.ch.y);
    let put = |g: &mut Game| {
        if let Some(b) = g.bikes.as_mut() {
            b.put_ridden(&g.world, at.0, at.1, 0.0, 0, 0);
        }
    };
    hold(&mut g, 0, 30);
    put(&mut g);
    let read = |g: &Game| match &g.survival {
        Some(s) => (s.needs.stamina, s.needs.health, s.heard),
        None => (0.0, 0.0, 0.0),
    };
    hold(&mut g, KEY_UP, 240);
    let cruising = read(&g);
    hold(&mut g, KEY_UP | KEY_THRUST, 240);
    let hard = read(&g);
    rep.check("s.breath", g.riding() && cruising.0 > 99.0 && hard.0 < cruising.0 - 30.0, "pedalling hard costs breath, cruising none", &format!("breath {} then {}", fx(cruising.0, 0), fx(hard.0, 0)));
    rep.check("s.heard", cruising.2 > 0.0 && (hard.2 - cruising.2 * 5.0).abs() < 1.0, "cruising is heard a fifth as far as pedalling hard", &format!("{} and {} units", fx(cruising.2, 0), fx(hard.2, 0)));
    // into a wall
    g.world.collide = true;
    let mut near: Vec<Obstacle> = Vec::new();
    g.world.obstacles_near(g.ch.x, g.ch.y, 2500.0, &mut near);
    let mut done = 0; // walls ridden into: the first at 10 m/s, the second at 14
    for o in near.clone().iter() {
        if done == 2 || o.kind != KIND_BOX || o.hu < 20.0 || o.hv < 40.0 {
            continue;
        }
        let back = o.hu + bikes::HALF_LENGTH + 25.0;
        let (x, y) = (o.x - o.ux * back, o.y - o.uy * back);
        let angle = (o.uy as f32).atan2(o.ux as f32) as f64;
        g.world.stream(chunk_of(x), chunk_of(y), 1, 0);
        if let Some(b) = g.bikes.as_mut() {
            b.put_ridden(&g.world, x, y, angle, 0, 0);
            if let Some(r) = b.ridden.as_mut() {
                r.state.speed = if done == 0 { 10.0 * U } else { 14.0 * U };
            }
        }
        let health = read(&g).1;
        hold(&mut g, if done == 0 { KEY_UP } else { KEY_UP | KEY_THRUST }, 30);
        if !g.riding() {
            done += 1;
            let lost = health - read(&g).1;
            let mut list: Vec<Bike> = Vec::new();
            let mut lies = false;
            for dy in -1..2 {
                for dx in -1..2 {
                    keeper(&g).standing(chunk_of(x) + dx, chunk_of(y) + dy, &mut list);
                    lies = lies || list.iter().any(|q| q.lies());
                }
            }
            let want = if done == 1 { 4.0 } else { 10.0 };
            rep.check("s.off", lost > want - 0.1 && lost < want + 0.1 && lies && g.char_mode, "coming off costs 4 of health, 10 above 9 m/s, and the bicycle lies there", &format!("{} lost", fx(lost, 1)));
        }
    }
    if done < 2 {
        rep.check("s.off", false, "coming off costs health", "no wall to ride into");
    }
}

// ---------------------------------------------------------------- what survival makes of a rider

// Survival on a flat bit of the world, without walls, without zombies and without a director, the rider standing at (x, y) heading `angle`.
fn rider_game(at: Option<(f64, f64, f64)>) -> Game {
    let mut g = new_game();
    g.enable_survival();
    g.world.collide = false;
    if let Some(s) = g.survival.as_mut() {
        s.director.on = false;
    }
    hold(&mut g, 0, 30);
    if let Some(s) = g.survival.as_mut() {
        s.foes.list.clear();
    }
    let (x, y, angle) = at.unwrap_or((g.ch.x, g.ch.y, 0.0));
    g.world.stream(chunk_of(x), chunk_of(y), 2, 0);
    if let Some(b) = g.bikes.as_mut() {
        b.put_ridden(&g.world, x, y, angle, 0, 0);
    }
    hold(&mut g, 0, 5);
    g
}

fn surv(g: &Game) -> &Survival {
    match &g.survival {
        Some(s) => s,
        None => std::process::exit(2),
    }
}

fn surv_mut(g: &mut Game) -> &mut Survival {
    match &mut g.survival {
        Some(s) => s,
        None => std::process::exit(2),
    }
}

// A zombie of a kind, `back` units behind the rider and after him.
fn chaser(g: &mut Game, kind: foe::FoeKind, back: f64) -> u32 {
    let (x, y, z, angle) = match keeper(g).ridden {
        Some(r) => (r.state.x, r.state.y, r.state.z, r.state.angle),
        None => std::process::exit(2),
    };
    let s = surv_mut(g);
    s.foes.list.clear();
    s.foes.fast = true; // the quicker of the two sets of speeds
    s.foes.spawn(kind, x - (angle as f32).cos() as f64 * back, y - (angle as f32).sin() as f64 * back, z, angle as f32, Mind::Hunt, true)
}

// How far the zombie `id` is from the rider, and where it is.
fn from_rider(g: &Game, id: u32) -> (f64, f64, f64) {
    for z in surv(g).foes.list.iter() {
        if z.id == id {
            return (((z.x - g.ch.x) * (z.x - g.ch.x) + (z.y - g.ch.y) * (z.y - g.ch.y)).sqrt(), z.x, z.y);
        }
    }
    (-1.0, 0.0, 0.0)
}

// A thing on the ground a step ahead of the rider.
fn lay_down(g: &mut Game) {
    let (x, y) = (g.ch.x, g.ch.y);
    let angle = match keeper(g).ridden {
        Some(r) => r.state.angle as f32,
        None => 0.0,
    };
    let (px, py) = (x + angle.cos() as f64 * 30.0, y + angle.sin() as f64 * 30.0);
    let z = g.world.footing(px, py);
    let s = surv_mut(g);
    s.loot.ground.clear();
    s.loot.ground.push(Ground { id: 900000, x: px, y: py, z: z, stack: Stack { item: item::BANDAGE, count: 1 }, cargo: Vec::new() });
}

fn set_speed(g: &mut Game, speed: f64) {
    if let Some(b) = g.bikes.as_mut() {
        if let Some(r) = b.ridden.as_mut() {
            r.state.speed = speed;
        }
    }
}

fn check_rider(rep: &mut Report) {
    // a zombie gets at one who stands
    let mut g = rider_game(None);
    chaser(&mut g, foe::WALKER, 150.0);
    let health = surv(&g).needs.health;
    hold(&mut g, 0, 420);
    let lost = health - surv(&g).needs.health;
    rep.check("s.bitten", g.riding() && lost > 1.0, "a zombie reaches and hurts a rider who stands", &format!("{} of health lost", fx(lost, 0)));

    // one who rides leaves it behind: the walker, and on a road the feral
    let road = {
        let mut w = table_world(0);
        w.collide = false;
        find_way(&w, 0.0, 0.0, 1.0, -0.02, 0.02, RUN)
    };
    match road {
        None => rep.check("s.away", false, "a road to ride along", "none found"),
        Some(at) => {
            for (kind, name) in [(foe::WALKER, "walker"), (foe::FERAL, "feral")] {
                let mut g = rider_game(Some((at.0, at.1, at.2)));
                set_speed(&mut g, bikes::CRUISE);
                let id = chaser(&mut g, kind, 150.0);
                let (first, x0, y0) = from_rider(&g, id);
                hold(&mut g, KEY_UP, 240);
                let (last, x1, y1) = from_rider(&g, id);
                let ran = ((x1 - x0) * (x1 - x0) + (y1 - y0) * (y1 - y0)).sqrt();
                rep.check("s.away", g.riding() && ran > 100.0 && last > first + 100.0, "a rider at cruising speed on a road leaves it behind", &format!("{}: {} units behind, then {}, having run {}", name, fx(first, 0), fx(last, 0), fx(ran, 0)));
            }
        }
    }

    // E and the bag: standing yes, rolling no
    let mut g = rider_game(None);
    step(&mut g, KEY_I);
    step(&mut g, 0);
    let opened = surv(&g).bag_open;
    set_speed(&mut g, bikes::CRUISE);
    hold(&mut g, KEY_UP, 3);
    let shut = !surv(&g).bag_open;
    step(&mut g, KEY_UP | KEY_I);
    step(&mut g, KEY_UP);
    rep.check("s.bag", opened && shut && !surv(&g).bag_open, "the bag opens standing, shuts when rolling off and does not open rolling", &format!("open {}, shut {}, rolling open {}", opened, shut, surv(&g).bag_open));
    let mut g = rider_game(None);
    lay_down(&mut g);
    hold(&mut g, 0, 3);
    let prompt = surv(&g).use_prompt().is_some();
    step(&mut g, KEY_E);
    hold(&mut g, 0, 3);
    let taken = surv(&g).loot.ground.len() == 0;
    set_speed(&mut g, bikes::CRUISE);
    hold(&mut g, KEY_UP, 3);
    lay_down(&mut g);
    step(&mut g, KEY_UP | KEY_E);
    step(&mut g, KEY_UP);
    rep.check("s.take", prompt && taken && surv(&g).loot.ground.len() == 1 && surv(&g).use_prompt().is_none(), "E takes what lies there standing, with its prompt, and not rolling", &format!("prompt {}, taken {}, left rolling {}", prompt, taken, surv(&g).loot.ground.len()));

    // nothing is aimed, shot or struck from the saddle
    let mut done = String::new();
    let mut ok = true;
    for speed in [None, Some(0.0), Some(bikes::CRUISE)] {
        for weapon_name in ["pistol", "bat"] {
            let mut g = rider_game(None);
            let s = surv_mut(&mut g);
            s.bag.clear();
            s.command("give", &format!("{} 1", weapon_name));
            s.fight.loaded[weapon::PISTOL as usize] = weapon::def(weapon::PISTOL).magazine;
            hold(&mut g, 0, 60);
            match speed {
                Some(v) => set_speed(&mut g, v),
                None => {
                    step(&mut g, KEY_F); // off it: on foot the same buttons do shoot and strike
                    hold(&mut g, 0, 90);
                }
            }
            let held = surv(&g).weapon() != weapon::FISTS;
            let swings = surv(&g).fight.swings;
            let mut shots = 0;
            let mut aimed = false;
            for f in 0..120 {
                let mut i = input(0, DT as f32);
                i.dt = 1.0 / 60.0;
                i.buttons = if f % 30 < 15 { BUTTON_LEFT | BUTTON_RIGHT } else { 0 };
                g.update(&i);
                g.update_horde(&i);
                shots += surv(&g).events.iter().filter(|e| e.kind == EventKind::Shot).count();
                aimed = aimed || surv(&g).player.aiming || surv(&g).sights.up;
            }
            let struck = surv(&g).fight.swings - swings;
            let rang = speed.map_or(true, |_| keeper(&g).rings > 0); // the same left button rings the bell
            ok = ok && held && rang && if speed.is_none() { shots + struck as usize > 0 } else { g.riding() && shots == 0 && struck == 0 && !aimed };
            let how = match speed {
                Some(v) => format!("at {} m/s", fx(v / U, 1)),
                None => "on foot".to_string(),
            };
            done.push_str(&format!("{} {}: held {}, {} shots, {} blows, aimed {}; ", weapon_name, how, held, shots, struck, aimed));
        }
    }
    rep.check("s.unarmed", ok, "the left button rings the bell; no shot, blow or aim while riding", &done);

    // thrown: down for a moment, then on one's feet; dead: the bicycle lies, and the next life walks
    let mut g = rider_game(None);
    set_speed(&mut g, bikes::FALLS_HARD + U);
    g.world.collide = true;
    let mut near: Vec<Obstacle> = Vec::new();
    g.world.obstacles_near(g.ch.x, g.ch.y, 2500.0, &mut near);
    let mut fell = false;
    for o in near.clone().iter() {
        if fell || o.kind != KIND_BOX || o.hu < 20.0 || o.hv < 40.0 {
            continue;
        }
        let back = o.hu + bikes::HALF_LENGTH + 25.0;
        let (x, y) = (o.x - o.ux * back, o.y - o.uy * back);
        g.world.stream(chunk_of(x), chunk_of(y), 1, 0);
        if let Some(b) = g.bikes.as_mut() {
            b.put_ridden(&g.world, x, y, (o.uy as f32).atan2(o.ux as f32) as f64, 0, 0);
        }
        set_speed(&mut g, 11.0 * U);
        for _f in 0..30 {
            if !fell {
                step(&mut g, KEY_UP);
                fell = !g.riding();
            }
        }
    }
    g.world.collide = false;
    let from = (g.ch.x, g.ch.y);
    let went = |g: &Game| ((g.ch.x - from.0) * (g.ch.x - from.0) + (g.ch.y - from.1) * (g.ch.y - from.1)).sqrt();
    hold(&mut g, KEY_DOWN, 40); // 0.67 of the 0.8 s
    let down = went(&g);
    hold(&mut g, KEY_DOWN, 60);
    rep.check("s.down", fell && down < 1.0 && went(&g) > 20.0, "one thrown off cannot walk while down, and can after it", &format!("{} units in 0.67 s, then {}", fx(down, 1), fx(went(&g), 0)));

    let mut g = rider_game(None);
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    surv_mut(&mut g).hurt_player(10000.0, x + 30.0, y, z, false);
    hold(&mut g, 0, 5);
    let mut list: Vec<Bike> = Vec::new();
    let mut lies = false;
    for dy in -1..2 {
        for dx in -1..2 {
            keeper(&g).standing(chunk_of(x) + dx, chunk_of(y) + dy, &mut list);
            lies = lies || list.iter().any(|q| q.lies());
        }
    }
    let dead = surv(&g).dead;
    let off = !g.riding() && !g.ch.riding();
    hold(&mut g, 0, 120);
    step(&mut g, KEY_RESTART);
    hold(&mut g, 0, 120);
    let at = (g.ch.x, g.ch.y);
    hold(&mut g, KEY_UP, 60);
    let walked = ((g.ch.x - at.0) * (g.ch.x - at.0) + (g.ch.y - at.1) * (g.ch.y - at.1)).sqrt();
    rep.check("s.dead", dead && off && lies && !surv(&g).dead && !g.riding() && !g.ch.riding() && g.char_mode && walked > 20.0, "dying on a bicycle leaves it lying, and the next life starts on foot", &format!("dead {}, off {}, lies {}, then walked {}", dead, off, lies, fx(walked, 0)));
}

// ---------------------------------------------------------------- the bell, the hands and getting up

fn click(g: &mut Game, buttons: u8, frames: usize) {
    for _i in 0..frames {
        let mut i = input(0, 1.0 / 60.0);
        i.buttons = buttons;
        g.update(&i);
        g.update_horde(&i);
    }
}

// A walker standing `back` units behind the rider, turned away: whether the bell (or silence) sends it looking.
fn hears_bell(back: f64, rings: bool) -> (bool, f64, u32) {
    let mut g = rider_game(None);
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    let s = surv_mut(&mut g);
    s.foes.list.clear();
    let id = s.foes.spawn(foe::WALKER, x - back, y, z, 3.14159, Mind::Idle, false);
    click(&mut g, 0, 2);
    click(&mut g, if rings { BUTTON_LEFT } else { 0 }, 1);
    let heard = surv(&g).heard;
    click(&mut g, 0, 40);
    let looks = surv(&g).foes.list.iter().any(|z| z.id == id && z.mind != Mind::Idle && z.mind != Mind::Wander);
    (looks, heard, keeper(&g).rings)
}

fn check_bell(rep: &mut Report) {
    let mut g = rider_game(None);
    click(&mut g, BUTTON_LEFT, 120);
    let held = keeper(&g).rings;
    click(&mut g, 0, 5);
    click(&mut g, BUTTON_LEFT, 3);
    let again = keeper(&g).rings;
    click(&mut g, 0, 3);
    click(&mut g, BUTTON_LEFT, 3); // too soon
    let soon = keeper(&g).rings;
    click(&mut g, 0, 30);
    set_speed(&mut g, bikes::CRUISE);
    click(&mut g, BUTTON_LEFT, 3);
    let rolling = keeper(&g).rings;
    rep.check("s.bell", held == 1 && again == 2 && soon == 2 && rolling == 3, "the bell rings on a press, not while held, no oftener than 0.4 s, standing and rolling", &format!("{} {} {} {}", held, again, soon, rolling));
    let mut g = rider_game(None);
    step(&mut g, KEY_I);
    step(&mut g, 0);
    click(&mut g, BUTTON_LEFT, 3);
    let bag = keeper(&g).rings;
    step(&mut g, KEY_I);
    click(&mut g, 0, 30);
    g.pointer.console = true;
    click(&mut g, BUTTON_LEFT, 3);
    let console = keeper(&g).rings;
    g.pointer.console = false;
    click(&mut g, 0, 30);
    step(&mut g, KEY_F);
    click(&mut g, 0, 30);
    click(&mut g, BUTTON_LEFT, 3);
    rep.check("s.quiet", bag == 0 && console == 0 && keeper(&g).rings == 0 && !g.riding(), "not with the bag or the console open, and not on foot", &format!("{} {} {}", bag, console, keeper(&g).rings));
    let near = hears_bell(220.0, true);
    let near_silent = hears_bell(220.0, false);
    let far = hears_bell(450.0, true);
    rep.check("s.ding", near.0 && !near_silent.0 && !far.0 && near.2 == 1 && near.1 == 330.0 && far.1 == 330.0, "the bell is heard as far as a zombie's cry, 330 units: one within turns to it, one beyond does not", &format!("at 220 {}, the same without the bell {}, at 450 {}, told {}", near.0, near_silent.0, far.0, fx(near.1, 0)));
}

// Both hands against the grips as the bicycle's mesh has them, in mm.
fn hands_off(g: &mut Game) -> f64 {
    let (ox, oy) = (g.ox, g.oy);
    let mut worst = 0.0f64;
    for side in [-1.0f32, 1.0] {
        let view = match keeper(g).ridden_view(ox, oy) {
            Some(v) => v,
            None => return 99999.0,
        };
        let local = Vec3::new(bikemodel::GRIP.0, bikemodel::GRIP.1, bikemodel::GRIP.2 * side) * (1.0 / 3.0) - bone_rest(2);
        let grip = view.model.transform_point(view.bones[2].transform_point(local));
        let hand = g.ch.hand_grip(side, ox, oy);
        worst = worst.max(((hand - grip).length() * 3.0 * 1000.0) as f64);
    }
    worst
}

fn check_hands(rep: &mut Report) {
    let mut worst = 0.0f64;
    let mut text = String::new();
    for (name, keys, speed) in [("standing", 0, 0.0), ("cruising", KEY_UP, bikes::CRUISE), ("hard", KEY_UP | KEY_THRUST, bikes::HARD), ("standing left", KEY_LEFT, 0.0), ("standing right", KEY_RIGHT, 0.0), ("walking pace left", KEY_UP | KEY_LEFT, U), ("walking pace right", KEY_UP | KEY_RIGHT, U), ("fast left", KEY_UP | KEY_LEFT, bikes::CRUISE)] {
        let mut g = rider_game(None);
        set_speed(&mut g, speed);
        hold(&mut g, keys, 40);
        let off = hands_off(&mut g);
        let turn = keeper(&g).pedals().map_or(0.0, |p| p.turned);
        worst = worst.max(off);
        text.push_str(&format!("{}: {} mm with the bars at {}; ", name, fx(off, 0), fx(turn as f64, 2)));
    }
    rep.check("g.hands", worst < 30.0, "both hands within 3 cm of the grips, straight and turned", &text);
}

fn check_rising(rep: &mut Report) {
    let mut g = rider_game(None);
    g.world.collide = true;
    let mut near: Vec<Obstacle> = Vec::new();
    g.world.obstacles_near(g.ch.x, g.ch.y, 2500.0, &mut near);
    let mut fell = false;
    for o in near.clone().iter() {
        if fell || o.kind != KIND_BOX || o.hu < 20.0 || o.hv < 40.0 {
            continue;
        }
        let back = o.hu + bikes::HALF_LENGTH + 25.0;
        let (x, y) = (o.x - o.ux * back, o.y - o.uy * back);
        g.world.stream(chunk_of(x), chunk_of(y), 1, 0);
        if let Some(b) = g.bikes.as_mut() {
            b.put_ridden(&g.world, x, y, (o.uy as f32).atan2(o.ux as f32) as f64, 0, 0);
        }
        set_speed(&mut g, 11.0 * U);
        for _f in 0..30 {
            if !fell {
                step(&mut g, KEY_UP);
                fell = !g.riding();
            }
        }
    }
    let at = (g.ch.x, g.ch.y, g.ch.z);
    let start = g.ch.rising();
    let mut head: Vec<f64> = Vec::new();
    let mut stayed = true;
    let mut frames = 0;
    while g.ch.rising().is_some() && frames < 120 {
        // every key that moves or turns, and the mouse
        let mut i = input(KEY_UP | KEY_LEFT | KEY_THRUST, 1.0 / 60.0);
        i.dx = 40;
        i.buttons = BUTTON_RIGHT;
        g.update(&i);
        g.update_horde(&i);
        if g.ch.rising().is_some() {
            stayed = stayed && g.ch.x == at.0 && g.ch.y == at.1 && g.ch.z == at.2;
            let (ox, oy) = (g.ox, g.oy);
            let h = g.ch.bone_point(5, Vec3::ZERO, ox, oy);
            head.push((h.y as f64) * 100.0 - g.ch.z);
        }
        frames += 1;
    }
    let low = head.iter().fold(9999.0f64, |a, &b| a.min(b));
    let last = if head.len() > 0 { head[head.len() - 1] } else { 0.0 };
    let t = (frames as f64) / 60.0;
    rep.check("s.rise", fell && start == Some(0.0) && stayed && t > 0.7 && t < 0.9 && low < 20.0 && last > 35.0, "coming off, the figure goes down and gets up again, and its place does not change for any key", &format!("{} s, stayed {}, the head {} units up at the lowest and {} at the end", fx(t, 1), stayed, fx(low, 0), fx(last, 0)));
    // Z (docs/design/arms.md) does nothing until one is up again, then it lies down; and who gets on a bicycle lying is up at once
    let mut g = rider_game(None);
    g.arms_on = true;
    hold(&mut g, 0, 2);
    if let Some(b) = g.bikes.as_mut() {
        b.spill();
        b.abandon(&mut g.world, true);
    }
    step(&mut g, 0);
    let getting_up = g.ch.rising().is_some();
    hold(&mut g, KEY_Z, 10);
    let refused = g.ch.rising().is_some() && !surv(&g).lying && g.ch.prone == 0.0;
    hold(&mut g, 0, 60);
    hold(&mut g, KEY_Z, 2);
    hold(&mut g, 0, 120);
    let lies = surv(&g).player.lying;
    step(&mut g, KEY_F);
    step(&mut g, 0);
    let on = g.riding() && !surv(&g).player.lying && g.ch.prone == 0.0;
    rep.check("s.lie", getting_up && refused && lies && on, "Z waits until one is up again after coming off; and one who lies gets on to a bicycle at once", &format!("getting up {}, stays so with Z {}, lies a moment later {}, on the bicycle {}", getting_up, refused, lies, on));
    // with a car in reach: F takes nothing until one is up again, and then the nearest, which is the bicycle that lies there
    let mut g = rider_game(None);
    g.enable_cars();
    hold(&mut g, 0, 30);
    let (x, y) = (g.ch.x, g.ch.y);
    if let Some(c) = g.cars.as_mut() {
        c.put_driven(&g.world, x, y - 90.0, 0.0, 0, 0);
        c.abandon(&mut g.world);
    }
    if let Some(b) = g.bikes.as_mut() {
        b.spill();
        b.abandon(&mut g.world, true);
    }
    step(&mut g, 0);
    let near = g.car_in_reach().is_some();
    step(&mut g, KEY_F);
    let early = g.driving();
    hold(&mut g, 0, 60);
    step(&mut g, KEY_F);
    rep.check("s.seat", near && !early && g.riding() && g.ch.rising().is_none(), "who has come off gets into and on to nothing until up again", &format!("a car in reach {}, in it at once {}, on the bicycle a second later {}", near, early, g.riding()));
    // a fall that kills: the usual death
    let mut g = rider_game(None);
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    surv_mut(&mut g).hurt_player(10000.0, x + 30.0, y, z, false);
    hold(&mut g, 0, 3);
    rep.check("s.kill", surv(&g).dead && g.ch.rising().is_none(), "one who dies does not get up", "");
}

fn main() {
    let mut rep = Report { fails: 0 };
    // (`bikecheck ride`: only how they are ridden, not where they stand)
    let ride = std::env::args().nth(1).map_or(false, |a| a == "ride");
    if !ride {
        check_stands(&mut rep);
    }
    check_shapes(&mut rep);
    check_table(&mut rep);
    check_on_off(&mut rep);
    check_rates(&mut rep);
    check_survival(&mut rep);
    check_rider(&mut rep);
    check_bell(&mut rep);
    check_hands(&mut rep);
    check_rising(&mut rep);
    if rep.fails == 0 {
        println!("ALL PASS");
    } else {
        println!("{} FAILED", rep.fails);
        std::process::exit(1);
    }
}

fn check_stands(rep: &mut Report) {
    for i in 0..SEEDS.len().min(3) {
        check_placed(rep, i, false, false, (0, 0), false);
        check_placed(rep, i, true, false, (0, 0), false);
    }
    check_placed(rep, 0, false, true, (0, 0), false);
    check_placed(rep, 0, true, false, village(true), false);
    check_placed(rep, 0, true, true, (0, 0), true);
    check_placed(rep, 0, true, true, (0, 0), false);
    for i in 0..SEEDS.len().min(3) {
        check_where(rep, i, false, false, false);
        check_where(rep, i, true, false, false);
    }
    check_where(rep, 0, true, true, false);
    check_where(rep, 0, true, true, true);
    check_shares(rep, false);
    check_shares(rep, true);
}
