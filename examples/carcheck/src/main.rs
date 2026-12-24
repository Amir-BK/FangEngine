// carcheck - the cars, headless. Three uses:
//   carcheck golden     the car model's boxes and a scripted 20 s drive with nothing in the way, as the bits of the f64s, for
//                       tools/golden/cars.mjs to compare with the original JavaScript;
//   carcheck            drives the real game (worldlib::game::Game with cars) by input records: the parked cars of the chunks round the
//                       spawn stand clear of everything, the figure walks to one, F gets in, it drives along the street, into a house,
//                       into a parked car and at a lake, F gets out, and the car is still there after the player has been far away;
//   carcheck streets    a tool, not a check: where the parked cars round the spawn are (grid and organic towns), for taking pictures;
//   carcheck route N [S]  a tool: the input script (for bridge/snapshot.mjs, mouse and keys only) that walks the real binaries from the
//                       spawn to the nearest parked car (of style S), gets in and drives N frames along its street (N = 0: stops short
//                       of the car).
// The word `look` among the arguments runs the check, or the route, with the richer look on (towns have fences, lamps and gardens).
// Every number is printed as an integer, a fixed-point text built by hand or the hex of its bits, so the text is the same from every
// build; tools/check-cars.sh compares them. Exit status 1 if anything fails.

use fang::host::{Input, KEY_DOWN, KEY_F, KEY_FIRE, KEY_LEFT, KEY_RESTART, KEY_RIGHT, KEY_UP};
use fang::math::{atan2, PI, TWO_PI};
use worldgen::terrain::{Cache, Ctx};
use worldlib::cardrive::{self, blocked, step_free, step_tuned, world_point, CarState, Tune, HALF_LENGTH, HALF_WIDTH};
use worldlib::carmodel::{car_parts, PICKUP, POLICE, SEDAN, STYLES};
use worldlib::cars::{tune_of, Car, Cars};
use worldlib::character::Boom;
use worldlib::chunk::WATER_Y;
use worldlib::game::{Game, HudText, SEEDS};
use worldlib::obstacle::{Obstacle, KIND_BOX, KIND_CAR};
use worldlib::parkedcars::{parked_cars, Parked, CAR_GAP, MAX_PER_CHUNK, STATION_N};
use worldlib::town;
use worldlib::world::World;

const DT: f32 = 1.0 / 60.0;
const AREA: i32 = 6; // the parked cars of the chunks this far round the spawn are checked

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
    let ip = n / s;
    let fp = n % s;
    let mut out = String::new();
    if neg && n != 0 {
        out.push('-');
    }
    out.push_str(&ip.to_string());
    if d > 0 {
        out.push('.');
        let f = fp.to_string();
        for _ in f.len()..(d as usize) {
            out.push('0');
        }
        out.push_str(&f);
    }
    out
}

fn bits(v: f64) -> String {
    format!("{}", v.to_bits())
}

// ---------------------------------------------------------------- golden

// The scripted drive's throttle and steering at step i (60 a second); tools/golden/cars.mjs has the same table.
fn script(i: usize) -> (f64, f64) {
    let s = i / 60;
    if s < 3 {
        (1.0, 0.0)
    } else if s < 5 {
        (1.0, 1.0)
    } else if s < 7 {
        (1.0, -1.0)
    } else if s < 8 {
        (0.0, 0.5)
    } else if s < 11 {
        (-1.0, 0.0)
    } else if s < 13 {
        (-1.0, 1.0)
    } else if s < 15 {
        (1.0, -1.0)
    } else if s < 17 {
        (0.5, 0.0)
    } else if s < 19 {
        (0.0, -1.0)
    } else {
        (-0.3, 1.0)
    }
}

fn golden() {
    for style in 0..STYLES {
        let parts = car_parts(style as u8);
        println!("style {} {}", style, parts.len());
        for p in parts.iter() {
            let mut line = format!("b {} {} {}", p.role, p.part, if p.wheel { 1 } else { 0 });
            for k in 0..3 {
                line.push(' ');
                line.push_str(&bits(p.size[k]));
            }
            for k in 0..3 {
                line.push(' ');
                line.push_str(&bits(p.at[k]));
            }
            println!("{}", line);
        }
    }
    let mut car = CarState::at(100.5, -200.25, 0.3);
    for i in 0..1200 {
        let (t, s) = script(i);
        car = step_free(&car, t, s, 1.0 / 60.0);
        println!("d {} {} {} {} {}", bits(car.x), bits(car.y), bits(car.angle), bits(car.speed), bits(car.steer));
    }
}

// ---------------------------------------------------------------- parked cars

// The parked cars of the chunks within AREA of the spawn, worked out with a cache of its own, in row or reverse order.
fn parked_area(seed: &str, organic: bool, reverse: bool, out: &mut Vec<Parked>, per_chunk_most: &mut usize) {
    let s = worldgen::hash::Seed::new(seed);
    let mut cache = Cache::new();
    cache.towns.organic = organic;
    cache.air.on = true;
    let side = 2 * AREA + 1;
    let mut lists: Vec<Vec<Parked>> = Vec::new();
    for _i in 0..(side * side) {
        lists.push(Vec::new());
    }
    for n in 0..(side * side) {
        let k = if reverse { side * side - 1 - n } else { n };
        let ctx = Ctx::new(&s, &mut cache, k % side - AREA, k / side - AREA);
        parked_cars(&ctx, &mut lists[k as usize]);
    }
    out.clear();
    for l in lists.iter() {
        if l.len() > *per_chunk_most {
            *per_chunk_most = l.len();
        }
        for p in l.iter() {
            out.push(*p);
        }
    }
}

fn mix(h: u64, v: u64) -> u64 {
    (h ^ v).wrapping_mul(1099511628211)
}

fn parked_hash(list: &[Parked]) -> u64 {
    let mut h = 1469598103934665603u64;
    for p in list.iter() {
        h = mix(h, p.x.to_bits());
        h = mix(h, p.y.to_bits());
        h = mix(h, p.angle.to_bits());
        h = mix(h, (p.style as u64) * 16 + p.paint as u64);
    }
    h
}

fn new_game(organic: bool, rich: bool) -> Game {
    let mut g = Game::with_options(8, true, true, false);
    g.world.radius = 8;
    if rich {
        g.world.set_rich(true);
    }
    g.enable_cars();
    if organic {
        g.start_organic();
    }
    g
}

fn input(keys: u64) -> Input {
    Input { keys: keys, dt: DT, buttons: 0, dx: 0, dy: 0, wheel: 0 }
}

fn step(g: &mut Game, keys: u64) {
    g.update(&input(keys));
}

// Holds nothing until every car the game keeps round the camera is there.
fn settle(g: &mut Game) {
    for _i in 0..200 {
        step(g, 0);
    }
}

fn cars(g: &Game) -> &Cars {
    match &g.cars {
        Some(c) => c,
        None => {
            println!("FAIL the game has no cars");
            std::process::exit(2);
        }
    }
}

// The standing cars of the chunks within `r` of chunk (cx, cy).
fn standing(g: &Game, cx: i32, cy: i32, r: i32, out: &mut Vec<Car>) {
    out.clear();
    let mut some: Vec<Car> = Vec::new();
    for dy in -r..(r + 1) {
        for dx in -r..(r + 1) {
            cars(g).standing(cx + dx, cy + dy, &mut some);
            for c in some.iter() {
                out.push(*c);
            }
        }
    }
}

fn chunk_of(v: f64) -> i32 {
    (v / 1000.0).floor() as i32
}

// Does the footprint of a car overlap anything but cars and itself, or stand in water? (Obstacles and water of the loaded chunks.)
fn fouled(g: &Game, s: &CarState) -> bool {
    let mut obs: Vec<Obstacle> = Vec::new();
    g.world.obstacles_near(s.x, s.y, 101.0, &mut obs);
    for o in obs.iter() {
        if o.kind != KIND_CAR && Cars::overlaps(s, o) {
            return true;
        }
    }
    for i in 0..3 {
        for j in 0..3 {
            let p = world_point(s, ((i as f64) - 1.0) * HALF_LENGTH, ((j as f64) - 1.0) * HALF_WIDTH);
            if g.world.footing(p.0, p.1) < WATER_Y {
                return true;
            }
        }
    }
    false
}

fn check_parked(rep: &mut Report, seed_name: &str, seed_idx: usize, organic: bool, rich: bool) {
    let tag = if organic { "p.organic" } else { "p.grid" };
    let mut a: Vec<Parked> = Vec::new();
    let mut b: Vec<Parked> = Vec::new();
    let mut most = 0usize;
    parked_area(seed_name, organic, false, &mut a, &mut most);
    parked_area(seed_name, organic, true, &mut b, &mut most);
    let mut pickups = 0;
    for p in a.iter() {
        if p.style == PICKUP {
            pickups += 1;
        }
    }
    rep.check(tag, a.len() > 0 && parked_hash(&a) == parked_hash(&b), "parked cars are a function of seed and chunk", &format!("seed {}: {} cars ({} pickups) in {} x {} chunks, hash {} both orders", seed_idx, a.len(), pickups, 2 * AREA + 1, 2 * AREA + 1, parked_hash(&a)));
    let mut closest = 1.0e12f64;
    for i in 0..a.len() {
        for j in (i + 1)..a.len() {
            let dx = a[i].x - a[j].x;
            let dy = a[i].y - a[j].y;
            closest = closest.min((dx * dx + dy * dy).sqrt());
        }
    }
    rep.check(tag, closest >= CAR_GAP && most <= MAX_PER_CHUNK, "cars keep their distance", &format!("closest pair {} units, at most {} in a chunk", fx(closest, 1), most));
    // against the built world: every chunk of the area loaded
    let mut w = World::with_max(seed_name, AREA + 2);
    w.set_organic(organic);
    w.set_rich(rich);
    w.radius = AREA + 2;
    w.stream(0, 0, AREA + 1, 0);
    let mut obs: Vec<Obstacle> = Vec::new();
    let mut bad = 0;
    for p in a.iter() {
        let s = CarState::at(p.x, p.y, p.angle);
        if blocked(&s, &w, None, &mut obs) {
            bad += 1;
            println!("     blocked: x {} y {} chunk {} {}", fx(p.x, 0), fx(p.y, 0), chunk_of(p.x), chunk_of(p.y));
        }
    }
    rep.check(tag, bad == 0, "no parked car stands in a house, a tree, a rock or water", &format!("{} of {} fouled", bad, a.len()));
}

// ---------------------------------------------------------------- police cars

struct Station {
    x: f64, // the middle of the house
    y: f64,
    cars: Vec<Parked>,
}

const STATION_AREA: i32 = 24;

// The parked cars of the chunks round the spawn in a world with public buildings, and the police stations with their cars.
fn stations(seed: &str, organic: bool, civic: bool, cars: &mut Vec<Parked>, out: &mut Vec<Station>) {
    let mut s = worldgen::hash::Seed::new(seed);
    s.civic = civic;
    let mut cache = Cache::new();
    cache.towns.organic = organic;
    cache.air.on = true;
    cars.clear();
    out.clear();
    let mut some: Vec<Parked> = Vec::new();
    for cy in -STATION_AREA..STATION_AREA {
        for cx in -STATION_AREA..STATION_AREA {
            let ctx = Ctx::new(&s, &mut cache, cx, cy);
            parked_cars(&ctx, &mut some);
            for p in some.iter() {
                cars.push(*p);
            }
            let mut middles: Vec<(f64, f64)> = Vec::new();
            for k in 0..ctx.nlots {
                if ctx.lots[k].civic == worldgen::civic::POLICE {
                    middles.push(town::house_centre(&town::grid_spec_of(&s, &ctx.lots[k], 0.0)));
                }
            }
            for k in 0..ctx.olots.len() {
                if ctx.olots[k].civic == worldgen::civic::POLICE {
                    middles.push(town::house_centre(&town::organic_spec_of(&s, &ctx.olots[k])));
                }
            }
            for m in middles.iter() {
                // away from the edge of the area, where its cars may be outside
                if chunk_of(m.0) == cx && chunk_of(m.1) == cy && cx.abs() < STATION_AREA - 2 && cy.abs() < STATION_AREA - 2 {
                    out.push(Station { x: m.0, y: m.1, cars: Vec::new() });
                }
            }
        }
    }
    for k in 0..out.len() {
        for p in cars.iter() {
            let d = ((p.x - out[k].x) * (p.x - out[k].x) + (p.y - out[k].y) * (p.y - out[k].y)).sqrt();
            if p.n >= STATION_N && d < 1100.0 {
                out[k].cars.push(*p);
            }
        }
    }
}

fn check_stations(rep: &mut Report, seed_name: &str, seed_idx: usize, organic: bool) {
    let tag = if organic { "s.organic" } else { "s.grid" };
    let mut plain: Vec<Parked> = Vec::new();
    let mut all: Vec<Parked> = Vec::new();
    let mut none: Vec<Station> = Vec::new();
    let mut list: Vec<Station> = Vec::new();
    stations(seed_name, organic, false, &mut plain, &mut none);
    stations(seed_name, organic, true, &mut all, &mut list);
    let mut with = [0usize; 3];
    let mut held = 0;
    for st in list.iter() {
        with[st.cars.len().min(2)] += 1;
        held += st.cars.len();
    }
    let mut police = 0;
    let mut closest = 1.0e12f64;
    let mut others: Vec<Parked> = Vec::new();
    for i in 0..all.len() {
        if all[i].n < STATION_N {
            others.push(all[i]);
            continue;
        }
        police += 1;
        for j in 0..all.len() {
            if j != i {
                let dx = all[i].x - all[j].x;
                let dy = all[i].y - all[j].y;
                closest = closest.min((dx * dx + dy * dy).sqrt());
            }
        }
    }
    let mut same = plain.len() == others.len() && parked_hash(&plain) == parked_hash(&others);
    for p in plain.iter() {
        same = same && p.style != POLICE;
    }
    rep.check(tag, list.len() > 0 && with[0] * 10 <= list.len(), "a police station has police cars", &format!("seed {}: {} stations, {} without a car, {} with one, {} with two", seed_idx, list.len(), with[0], with[1], with[2]));
    rep.check(tag, police >= held && closest >= CAR_GAP, "and they keep their distance", &format!("{} police cars, the nearest other car {} units away", police, fx(closest, 1)));
    let mut facing = 0;
    for st in list.iter() {
        if st.cars.len() == 2 {
            for k in 0..2 {
                let (a, b) = (st.cars[k], st.cars[1 - k]);
                let nose = world_point(&CarState::at(a.x, a.y, a.angle), 1.0, 0.0);
                if (nose.0 - a.x) * (b.x - a.x) + (nose.1 - a.y) * (b.y - a.y) > 0.0 {
                    facing += 1;
                }
            }
        }
    }
    rep.check(tag, facing == 0, "neither of two has the other ahead of it", &format!("{} do", facing));
    rep.check(tag, same, "the other parked cars are the ones there were", &format!("{} cars", others.len()));
    // the built world round each of the first stations
    let mut bad = 0;
    let mut seen = 0;
    let mut obs: Vec<Obstacle> = Vec::new();
    for k in 0..list.len().min(4) {
        let mut w = World::with_max(seed_name, 4);
        w.seed.civic = true;
        w.set_organic(organic);
        w.set_rich(true);
        w.radius = 4;
        w.stream(chunk_of(list[k].x), chunk_of(list[k].y), 3, 0);
        for p in list[k].cars.iter() {
            seen += 1;
            if blocked(&CarState::at(p.x, p.y, p.angle), &w, None, &mut obs) {
                bad += 1;
                println!("     blocked: x {} y {}", fx(p.x, 0), fx(p.y, 0));
            }
        }
    }
    rep.check(tag, bad == 0 && seen > 0, "none stands in a house, a tree, a rock or water", &format!("{} of {} fouled", bad, seen));
}

// ---- sedan and pickup

// Seconds and units from `speed` to a stand, the brake down.
fn stopping(tune: &Tune, speed: f64) -> (f64, f64) {
    let mut c = CarState::at(0.0, 0.0, 0.0);
    c.speed = speed;
    let mut n = 0;
    while c.speed > 0.0 && n < 600 {
        c = step_tuned(&c, tune, -1.0, 0.0, 1.0 / 60.0);
        n += 1;
    }
    ((n as f64) / 60.0, c.x)
}

// The radius of the circle a car goes round at a steady `speed` with the wheel at full lock.
fn circle(tune: &Tune, speed: f64) -> f64 {
    let mut c = CarState::at(0.0, 0.0, 0.0);
    c.speed = speed;
    c.steer = 1.0;
    let n = step_tuned(&c, tune, 0.0, 1.0, 1.0 / 60.0);
    n.speed / ((n.angle - c.angle).abs() * 60.0)
}

fn check_tunes(rep: &mut Report, rich: bool) {
    let s = tune_of(SEDAN);
    let p = tune_of(PICKUP);
    // side by side from a stand, the pedals down
    let mut a = CarState::at(0.0, 0.0, 0.0);
    let mut b = a;
    let mut lead = [0.0f64; 6];
    for i in 0..360 {
        a = step_tuned(&a, s, 1.0, 0.0, 1.0 / 60.0);
        b = step_tuned(&b, p, 1.0, 0.0, 1.0 / 60.0);
        if i % 60 == 59 {
            lead[i / 60] = b.x - a.x;
        }
    }
    rep.check("t.race", lead[0] > 20.0 && lead[5] < -200.0 && a.speed == s.top && b.speed == p.top, "the pickup leaves the line first, the sedan is ahead in the end", &format!("tops {} and {} km/h; the pickup leads by {}, {}, {}, {}, {}, {} units after each second", fx(a.speed * 0.108, 1), fx(b.speed * 0.108, 1), fx(lead[0], 0), fx(lead[1], 0), fx(lead[2], 0), fx(lead[3], 0), fx(lead[4], 0), fx(lead[5], 0)));
    let bs = stopping(s, 500.0);
    let bp = stopping(p, 500.0);
    rep.check("t.brake", bp.1 > bs.1 * 1.1, "from the same speed the pickup needs longer to stop", &format!("from 54 km/h: sedan {} units, pickup {}", fx(bs.1, 0), fx(bp.1, 0)));
    let (s2, p2, s5, p5) = (circle(s, 200.0), circle(p, 200.0), circle(s, 500.0), circle(p, 500.0));
    rep.check("t.turn", p2 > s2 * 1.1 && p5 > s5 * 1.3 && p2 < 260.0, "it turns wider, the more so at speed, and still gets round in a street", &format!("radius at 22 km/h: sedan {}, pickup {}; at 54 km/h: {}, {}", fx(s2, 0), fx(p2, 0), fx(s5, 0), fx(p5, 0)));
    // what one touch of the wheel does: a quarter of a second at 40 km/h
    let mut a = CarState::at(0.0, 0.0, 0.0);
    a.speed = 370.0;
    let mut b = a;
    for _i in 0..15 {
        a = step_tuned(&a, s, 0.0, 1.0, 1.0 / 60.0);
        b = step_tuned(&b, p, 0.0, 1.0, 1.0 / 60.0);
    }
    rep.check("t.wheel", a.angle.abs() > b.angle.abs() * 1.4, "and answers the wheel later", &format!("a quarter of a second of wheel turns the sedan {} radians, the pickup {}", fx(a.angle.abs(), 3), fx(b.angle.abs(), 3)));
    // the original's car and the police car are what they were
    let o = &cardrive::ORIGINAL;
    let c = tune_of(POLICE);
    rep.check("t.police", c.accel == 560.0 && c.top == 830.0 && c.brake == o.brake && c.turn == o.turn && c.wheel == o.wheel && c.fade == o.fade, "the police car is as it was", "its own engine, the original's brakes and steering");
    // the game gives each its own, and slows to a stand with the handbrake as it should: a clear street, the same for both
    let mut g = new_game(false, rich);
    settle(&mut g);
    let mut all: Vec<Car> = Vec::new();
    standing(&g, 0, 0, 3, &mut all);
    let mut done = false;
    for i in 0..all.len() {
        // out in the middle of the car's street, the way it points
        let t = all[i].state;
        let side = world_point(&t, 0.0, 1.0);
        let (ux, uy) = (side.0 - t.x, side.1 - t.y);
        let off = if ux.abs() > 0.5 { ((t.x / 960.0 + 0.5).floor() * 960.0 - t.x) * ux } else { ((t.y / 960.0 + 0.5).floor() * 960.0 - t.y) * uy };
        let at = world_point(&t, 0.0, off);
        let mut top = [0.0f64; 2];
        let mut gone = [0.0f64; 2];
        let mut frames = [0u32; 2];
        for k in 0..2 {
            let world = &g.world;
            if let Some(c) = g.cars.as_mut() {
                c.put_driven(world, at.0, at.1, t.angle, if k == 0 { SEDAN } else { PICKUP }, 1);
            }
            if fouled(&g, &driven(&g)) {
                break;
            }
            for _f in 0..120 {
                step(&mut g, KEY_UP);
                top[k] = top[k].max(driven(&g).speed);
            }
            let from = driven(&g);
            while driven(&g).speed > 0.0 && frames[k] < 300 {
                step(&mut g, KEY_FIRE);
                frames[k] += 1;
            }
            let to = driven(&g);
            gone[k] = ((to.x - from.x) * (to.x - from.x) + (to.y - from.y) * (to.y - from.y)).sqrt();
        }
        if top[0] == s.top && top[1] == p.top {
            done = true;
            // the pedals are up while the handbrake holds, so the car coasts down as well
            let mut own = true;
            for k in 0..2 {
                let t = if k == 0 { s } else { p };
                let want = 60.0 * t.top / (t.brake + cardrive::COAST);
                own = own && (frames[k] as f64 - want).abs() < 2.0;
            }
            rep.check("t.game", own, "in the game each reaches its own top speed, and the handbrake is its own brake", &format!("sedan {} km/h, stands after {} frames and {} units; pickup {} km/h, {} frames and {} units", fx(top[0] * 0.108, 1), frames[0], fx(gone[0], 0), fx(top[1] * 0.108, 1), frames[1], fx(gone[1], 0)));
            break;
        }
    }
    if !done {
        rep.check("t.game", false, "in the game each reaches its own top speed", "no street clear for long enough");
    }
}

// Its engine alone, and then in the game: get into one before a station and drive off.
fn check_police(rep: &mut Report) {
    let mut tops = [0.0f64; 3];
    let mut after = [0.0f64; 3];
    for style in 0..STYLES {
        let mut c = CarState::at(0.0, 0.0, 0.0);
        for i in 0..600 {
            c = step_tuned(&c, tune_of(style as u8), 1.0, 0.0, 1.0 / 60.0);
            if i == 59 {
                after[style] = c.speed;
            }
        }
        tops[style] = c.speed;
    }
    let sedan = SEDAN as usize;
    let pickup = PICKUP as usize;
    let cop = POLICE as usize;
    let most = tune_of(SEDAN).top;
    rep.check("s.speed", tops[cop] > tops[sedan] * 1.25 && tops[sedan] > tops[pickup] && after[cop] > after[pickup] && after[pickup] > after[sedan], "the police car is faster than both others", &format!("sedan {}, pickup {}, police {} km/h; after a second {}, {}, {}", fx(tops[sedan] * 0.108, 1), fx(tops[pickup] * 0.108, 1), fx(tops[cop] * 0.108, 1), fx(after[sedan] * 0.108, 1), fx(after[pickup] * 0.108, 1), fx(after[cop] * 0.108, 1)));
    // the same bend at the same speed
    let mut a = CarState::at(0.0, 0.0, 0.0);
    a.speed = 400.0;
    let mut b = a;
    for _i in 0..60 {
        a = step_free(&a, 0.0, 1.0, 1.0 / 60.0);
        b = step_tuned(&b, tune_of(POLICE), 0.0, 1.0, 1.0 / 60.0);
    }
    rep.check("s.steer", a.angle == b.angle && a.speed == b.speed, "it steers as the original's car does", &format!("{} radians in a second", fx(a.angle, 3)));
    let mut all: Vec<Parked> = Vec::new();
    let mut list: Vec<Station> = Vec::new();
    stations(SEEDS[0], false, true, &mut all, &mut list);
    let mut pick: Option<Parked> = None;
    for st in list.iter() {
        for p in st.cars.iter() {
            if pick.is_none() {
                pick = Some(*p);
            }
        }
    }
    let p = match pick {
        Some(p) => p,
        None => {
            rep.check("s.game", false, "a police car to drive", "none");
            return;
        }
    };
    let mut g = new_game(false, true);
    g.world.seed.civic = true;
    g.enable_houses();
    let door = world_point(&CarState::at(p.x, p.y, p.angle), 20.0, 75.0);
    g.world.stream(chunk_of(door.0), chunk_of(door.1), 1, 0);
    g.ch.place(door.0, door.1, 0.0);
    g.ch.z = g.world.footing(door.0, door.1);
    settle(&mut g);
    let mut near: Vec<Car> = Vec::new();
    standing(&g, chunk_of(p.x), chunk_of(p.y), 1, &mut near);
    let mut there = 0;
    for c in near.iter() {
        if c.style == POLICE {
            there += 1;
            if fouled(&g, &c.state) {
                there = -100;
            }
        }
    }
    step(&mut g, KEY_F);
    step(&mut g, 0);
    let style = match &cars(&g).driven {
        Some(d) => d.style as i32,
        None => -1,
    };
    rep.check("s.in", there > 0 && style == POLICE as i32, "F gets into a police car at its station", &format!("at x {} y {}, {} there", fx(p.x, 0), fx(p.y, 0), there));
    if style < 0 {
        return;
    }
    // straight off, a little out into the lane
    let s0 = driven(&g);
    let ahead = world_point(&s0, 1.0, 0.0);
    let line = (s0.y / 960.0 + 0.5).floor() * 960.0;
    let line_x = (s0.x / 960.0 + 0.5).floor() * 960.0;
    let along_x = (ahead.0 - s0.x).abs() > 0.5;
    let mut top = 0.0f64;
    for _i in 0..90 {
        let s = driven(&g);
        let tx = if along_x { s.x + (ahead.0 - s0.x) * 220.0 } else { line_x };
        let ty = if along_x { line } else { s.y + (ahead.1 - s0.y) * 220.0 };
        step(&mut g, KEY_UP | steer_to(&s, tx, ty));
        top = top.max(driven(&g).speed);
    }
    rep.check("s.go", top > most * 1.1, "and it goes faster than another car can", &format!("{} km/h after a second and a half", fx(top * 0.108, 1)));
    // left somewhere, it is still a police car and the station does not get another one
    for _i in 0..120 {
        step(&mut g, KEY_FIRE);
    }
    step(&mut g, KEY_F);
    settle(&mut g);
    standing(&g, chunk_of(p.x), chunk_of(p.y), 2, &mut near);
    let mut now = 0;
    for c in near.iter() {
        if c.style == POLICE {
            now += 1;
        }
    }
    rep.check("s.left", !g.driving() && now == there, "left in the street it stays, and no new one takes its place", &format!("{} there", now));
}

// ---------------------------------------------------------------- the drive

fn wrap(a: f32) -> f32 {
    a - TWO_PI * ((a + PI) / TWO_PI).floor()
}

// Left or right to bring the car's heading onto the point (tx, ty).
fn steer_to(s: &CarState, tx: f64, ty: f64) -> u64 {
    let e = wrap(atan2((ty - s.y) as f32, (tx - s.x) as f32) - s.angle as f32);
    if e > 0.04 {
        KEY_RIGHT
    } else if e < -0.04 {
        KEY_LEFT
    } else {
        0
    }
}

fn driven(g: &Game) -> CarState {
    match cars(g).driven {
        Some(d) => d.state,
        None => CarState::at(0.0, 0.0, 0.0),
    }
}

fn hud_has(g: &Game, what: &str) -> bool {
    let mut items: Vec<HudText> = Vec::new();
    g.hud_items(640, 360, 1, 0, &mut items);
    for i in items.iter() {
        if i.text == what {
            return true;
        }
    }
    false
}

// The nearest house to (x, y) among the loaded obstacles, within `reach`.
fn nearest_house(g: &Game, x: f64, y: f64, reach: f64) -> Option<Obstacle> {
    let mut obs: Vec<Obstacle> = Vec::new();
    g.world.obstacles_near(x, y, reach, &mut obs);
    let mut best: Option<Obstacle> = None;
    let mut bd = 1.0e18;
    for o in obs.iter() {
        if o.kind != KIND_BOX {
            continue;
        }
        let d = (o.x - x) * (o.x - x) + (o.y - y) * (o.y - y);
        if d < bd {
            bd = d;
            best = Some(*o);
        }
    }
    best
}

// Is anything but the driven car itself within `ahead` units ahead of it?
fn something_ahead(g: &Game, s: &CarState, ahead: f64) -> bool {
    let p = world_point(s, ahead, 0.0);
    let mut moved = *s;
    moved.x = p.0;
    moved.y = p.1;
    let mut obs: Vec<Obstacle> = Vec::new();
    blocked(&moved, &g.world, None, &mut obs)
}

fn check_drive(rep: &mut Report, rich: bool) {
    let mut g = new_game(false, rich);
    settle(&mut g);
    let mut all: Vec<Car> = Vec::new();
    standing(&g, 0, 0, 3, &mut all);
    // the nearest parked car to the spawn
    let mut pick = 0usize;
    let mut bd = 1.0e18f64;
    for i in 0..all.len() {
        let s = all[i].state;
        let d = s.x * s.x + s.y * s.y;
        if d < bd {
            bd = d;
            pick = i;
        }
    }
    rep.check("d.park", all.len() > 0, "parked cars round the spawn", &format!("{} within 3 chunks, the nearest {} units away", all.len(), fx(bd.sqrt(), 0)));
    if all.len() == 0 {
        return;
    }
    let car = all[pick].state;
    let style = all[pick].style;
    // walk to it: towards the driver's side of its middle
    let door = world_point(&car, 0.0, 75.0);
    let mut frames = 0;
    while g.car_in_reach().is_none() && frames < 1500 {
        let dx = (door.0 - g.ch.x) as f32;
        let dy = (door.1 - g.ch.y) as f32;
        g.boom.yaw = atan2(-dx, -dy);
        step(&mut g, KEY_UP);
        frames += 1;
    }
    rep.check("d.walk", g.car_in_reach().is_some() && hud_has(&g, "G AIRFIELD  F DRIVE"), "the figure walks to a car and the HUD offers it", &format!("after {} frames, {} units from the car", frames, fx(((g.ch.x - car.x) * (g.ch.x - car.x) + (g.ch.y - car.y) * (g.ch.y - car.y)).sqrt(), 0)));
    // walking on into it: the car stops the figure
    for _i in 0..60 {
        let dx = (car.x - g.ch.x) as f32;
        let dy = (car.y - g.ch.y) as f32;
        g.boom.yaw = atan2(-dx, -dy);
        step(&mut g, KEY_UP);
    }
    let mut px = g.ch.x;
    let mut py = g.ch.y;
    let mut obs: Vec<Obstacle> = Vec::new();
    g.world.obstacles_near(px, py, 20.0, &mut obs);
    let mut inside = false;
    for o in obs.iter() {
        if o.kind == KIND_CAR && o.push_out(&mut px, &mut py, 11.0) {
            inside = true;
        }
    }
    let gap = ((g.ch.x - car.x) * (g.ch.x - car.x) + (g.ch.y - car.y) * (g.ch.y - car.y)).sqrt();
    rep.check("d.solid", !inside && gap >= HALF_WIDTH + 11.0, "a parked car stops the figure", &format!("{} units from its middle", fx(gap, 1)));
    step(&mut g, KEY_F);
    step(&mut g, 0);
    let s0 = driven(&g);
    rep.check("d.in", g.driving() && !g.character_visible() && (s0.x - car.x).abs() < 1.0e-9 && (s0.y - car.y).abs() < 1.0e-9, "F gets in", &format!("style {}, the figure hidden", style));
    step(&mut g, KEY_F);
    step(&mut g, 0);
    rep.check("d.out0", !g.driving(), "F gets out of a car that stands", &format!("figure x {} y {}", fx(g.ch.x, 1), fx(g.ch.y, 1)));
    step(&mut g, KEY_F);
    step(&mut g, 0);
    rep.check("d.in2", g.driving(), "and F gets in again", "the same car");
    // along the street: the car was parked along it, so its heading is the street's. Keep to the side with no parked car ahead.
    let start = driven(&g);
    let hx = if start.angle.abs() < 0.1 { 1.0 } else if start.angle.abs() > 3.0 { -1.0 } else { 0.0 };
    let hy = if hx != 0.0 { 0.0 } else if start.angle > 0.0 { 1.0 } else { -1.0 };
    let line = if hx != 0.0 { (start.y / 960.0 + 0.5).floor() * 960.0 } else { (start.x / 960.0 + 0.5).floor() * 960.0 };
    let mut top = 0.0f64;
    let mut kmh = false;
    for _i in 0..160 {
        let s = driven(&g);
        standing(&g, chunk_of(s.x), chunk_of(s.y), 1, &mut all);
        let mut shift = 0.0;
        let mut near = 900.0;
        for c in all.iter() {
            let along = (c.state.x - s.x) * hx + (c.state.y - s.y) * hy;
            let across = if hx != 0.0 { c.state.y - line } else { c.state.x - line };
            if along > -200.0 && along < near && across.abs() < 150.0 {
                near = along;
                shift = if across > 0.0 { -40.0 } else { 40.0 };
            }
        }
        let tx = if hx != 0.0 { s.x + hx * 350.0 } else { line + shift };
        let ty = if hx != 0.0 { line + shift } else { s.y + hy * 350.0 };
        step(&mut g, KEY_UP | steer_to(&s, tx, ty));
        top = top.max(driven(&g).speed);
        kmh = kmh || hud_has(&g, "KM/H");
    }
    let s1 = driven(&g);
    let run = (s1.x - start.x) * hx + (s1.y - start.y) * hy;
    rep.check("d.street", run > 700.0 && top > 400.0 && top <= tune_of(style).top && kmh, "it drives along the street", &format!("{} units in {} frames, top speed {} ({} km/h)", fx(run, 0), 160, fx(top, 0), fx(top * 0.108, 0)));
    step(&mut g, KEY_F);
    step(&mut g, KEY_UP);
    rep.check("d.fast", g.driving() && driven(&g).speed > 80.0, "F does nothing at speed", &format!("speed {}", fx(driven(&g).speed, 0)));
    // the handbrake
    let mut n = 0;
    while driven(&g).speed > 0.0 && n < 300 {
        step(&mut g, KEY_FIRE);
        n += 1;
    }
    rep.check("d.hand", driven(&g).speed == 0.0 && n < 45, "the handbrake stops it", &format!("{} frames", n));
    // into a house: back up a little if need be, then steer at the nearest one until the car stops with the throttle open
    let s2 = driven(&g);
    let house = nearest_house(&g, s2.x, s2.y, 1500.0);
    match house {
        Some(h) => {
            // start in front of it, a street's width off its nearest face, heading for its middle
            let dx = s2.x - h.x;
            let dy = s2.y - h.y;
            let lu = dx * h.ux + dy * h.uy;
            let lv = -dx * h.uy + dy * h.ux;
            // the face towards the street: the one the car is farthest beyond
            let (nx, ny, depth) = if lu.abs() - h.hu > lv.abs() - h.hv {
                let k = if lu > 0.0 { 1.0 } else { -1.0 };
                (h.ux * k, h.uy * k, h.hu)
            } else {
                let k = if lv > 0.0 { 1.0 } else { -1.0 };
                (-h.uy * k, h.ux * k, h.hv)
            };
            let from_x = h.x + nx * (depth + 230.0);
            let from_y = h.y + ny * (depth + 230.0);
            let angle = atan2(-ny as f32, -nx as f32) as f64;
            let world = &g.world;
            if let Some(c) = g.cars.as_mut() {
                c.put_driven(world, from_x, from_y, angle, style, 0);
            }
            let clear = !fouled(&g, &driven(&g));
            let mut hit = false;
            let mut before = 0.0;
            for _i in 0..200 {
                let s = driven(&g);
                step(&mut g, KEY_UP | steer_to(&s, h.x, h.y));
                let now = driven(&g).speed;
                if before > 50.0 && now == 0.0 {
                    hit = true;
                    break;
                }
                before = now;
            }
            for _i in 0..30 {
                step(&mut g, KEY_UP);
            }
            let s = driven(&g);
            let lu2 = (s.x - h.x) * h.ux + (s.y - h.y) * h.uy;
            let lv2 = -(s.x - h.x) * h.uy + (s.y - h.y) * h.ux;
            let off = (lu2.abs() - h.hu).max(lv2.abs() - h.hv);
            rep.check("d.house", clear && hit && !fouled(&g, &s) && off > 0.0 && off < HALF_LENGTH + 10.0 && s.speed.abs() < 20.0, "a house stops it dead", &format!("hit at {} units a second, the middle {} units from the wall", fx(before, 0), fx(off, 1)));
        }
        None => {
            rep.check("d.house", false, "a house stops it dead", "no house within reach");
        }
    }
    // get out beside it
    let left = driven(&g);
    step(&mut g, KEY_F);
    step(&mut g, 0);
    let mut fx2 = g.ch.x;
    let mut fy2 = g.ch.y;
    g.world.obstacles_near(fx2, fy2, 20.0, &mut obs);
    let mut stuck = false;
    for o in obs.iter() {
        if o.push_out(&mut fx2, &mut fy2, 11.0) {
            stuck = true;
        }
    }
    let d = ((g.ch.x - left.x) * (g.ch.x - left.x) + (g.ch.y - left.y) * (g.ch.y - left.y)).sqrt();
    rep.check("d.out", !g.driving() && g.character_visible() && !stuck && d > HALF_WIDTH + 11.0 && d < 130.0, "F gets out beside it", &format!("{} units from its middle, in nothing", fx(d, 1)));
    // the car stands where it was left, also after the player has been far away (its chunk and its place in the ring are gone)
    let back_x = g.ch.x;
    let back_y = g.ch.y;
    g.put_camera(back_x + 40000.0, back_y + 30000.0, 900.0, 0.0, -10.0);
    settle(&mut g);
    g.put_camera(back_x, back_y, 900.0, 0.0, -10.0);
    g.char_mode = true;
    settle(&mut g);
    standing(&g, chunk_of(left.x), chunk_of(left.y), 0, &mut all);
    let mut same = 0;
    for c in all.iter() {
        if c.state.x.to_bits() == left.x.to_bits() && c.state.y.to_bits() == left.y.to_bits() {
            same += 1;
        }
    }
    standing(&g, chunk_of(car.x), chunk_of(car.y), 0, &mut all);
    let mut ghost = 0;
    for c in all.iter() {
        if c.state.x == car.x && c.state.y == car.y {
            ghost += 1;
        }
    }
    g.world.obstacles_near(left.x, left.y, 1.0, &mut obs);
    let mut boxes = 0;
    for o in obs.iter() {
        if o.kind == KIND_CAR && o.x == left.x && o.y == left.y {
            boxes += 1;
        }
    }
    rep.check("d.stays", same == 1 && boxes == 1 && ghost == 0, "the car stays where it was left", &format!("{} car there, {} collision box, {} at its old parking place", same, boxes, ghost));
    println!("     left at bits {} {} {}", bits(left.x), bits(left.y), bits(left.angle));
    // another seed, and back round to this one: the car is where it was
    for _i in 0..6 {
        step(&mut g, KEY_RESTART);
        step(&mut g, 0);
    }
    settle(&mut g);
    standing(&g, chunk_of(left.x), chunk_of(left.y), 0, &mut all);
    let mut again = 0;
    for c in all.iter() {
        if c.state.x.to_bits() == left.x.to_bits() {
            again += 1;
        }
    }
    rep.check("d.seed", again == 1, "and after the other seeds", &format!("{} car there", again));
}

// Into a parked car from behind: stops dead, not into it. At a lake: never a wheel in the water.
fn check_crashes(rep: &mut Report, rich: bool) {
    let mut g = new_game(false, rich);
    settle(&mut g);
    let mut all: Vec<Car> = Vec::new();
    standing(&g, 0, 0, 3, &mut all);
    let mut tried = false;
    for i in 0..all.len() {
        let t = all[i].state;
        let back = world_point(&t, -450.0, 0.0);
        let world = &g.world;
        if let Some(c) = g.cars.as_mut() {
            c.put_driven(world, back.0, back.1, t.angle, SEDAN, 1);
        }
        if fouled(&g, &driven(&g)) || something_ahead(&g, &driven(&g), 100.0) || something_ahead(&g, &driven(&g), 200.0) {
            continue;
        }
        let mut before = 0.0;
        for _k in 0..150 {
            step(&mut g, KEY_UP);
            let v = driven(&g).speed;
            if before > 100.0 && v <= 0.0 {
                break;
            }
            before = v;
        }
        let s = driven(&g);
        let gap = ((s.x - t.x) * (s.x - t.x) + (s.y - t.y) * (s.y - t.y)).sqrt();
        rep.check("x.car", before > 100.0 && gap >= 2.0 * HALF_LENGTH && gap < 2.0 * HALF_LENGTH + 25.0, "a parked car stops it", &format!("hit at {}, {} units between the middles", fx(before, 0), fx(gap, 1)));
        // it is thrown back, and a corner that only just touches scrapes past
        let mut far = gap;
        for _k in 0..12 {
            step(&mut g, 0);
            let s = driven(&g);
            far = far.max(((s.x - t.x) * (s.x - t.x) + (s.y - t.y) * (s.y - t.y)).sqrt());
        }
        rep.check("x.thrown", far > gap + 4.0, "and it is thrown back from it", &format!("{} units", fx(far - gap, 1)));
        let aside = world_point(&t, -300.0, 2.0 * HALF_WIDTH - 8.0);
        let world = &g.world;
        if let Some(c) = g.cars.as_mut() {
            c.put_driven(world, aside.0, aside.1, t.angle, SEDAN, 1);
        }
        let mut slowest = 1.0e9f64;
        for k in 0..75 {
            step(&mut g, KEY_UP);
            if k > 20 {
                slowest = slowest.min(driven(&g).speed);
            }
        }
        rep.check("x.scrape", slowest > 60.0, "a corner that just touches a parked car scrapes past it", &format!("never slower than {}", fx(slowest, 0)));
        tried = true;
        break;
    }
    if !tried {
        rep.check("x.car", false, "a parked car stops it", "no parked car with a clear run up to it");
    }
    // a lake: walk outwards chunk by chunk until one has deep water at its middle, then drive at it from each side until one run ends at it
    let seed = g.world.seed;
    let mut cache = Cache::new();
    cache.air.on = true;
    let mut found = false;
    let mut wx = 0.0;
    let mut wy = 0.0;
    for ring in 2..60 {
        for dx in -ring..(ring + 1) {
            for side in 0..2 {
                if found {
                    continue;
                }
                let cx = dx;
                let cy = if side == 0 { -ring } else { ring };
                let ctx = Ctx::new(&seed, &mut cache, cx, cy);
                let x = (cx as f64) * 1000.0 + 500.0;
                let y = (cy as f64) * 1000.0 + 500.0;
                if ctx.depth(x, y) > 200.0 {
                    found = true;
                    wx = x;
                    wy = y;
                }
            }
        }
    }
    if !found {
        rep.check("x.lake", false, "it does not drive into a lake", "no lake found");
        return;
    }
    g.put_camera(wx, wy, 900.0, 0.0, -20.0);
    g.char_mode = true;
    settle(&mut g);
    let mut done = false;
    let mut wet = 0;
    for way in 0..8 {
        if done {
            break;
        }
        // from the middle of the lake outwards to the shore, then 500 units on, heading back
        let a = (way as f32) * (TWO_PI / 8.0);
        let ux = fang::math::cos(a) as f64;
        let uy = fang::math::sin(a) as f64;
        let mut r = 0.0;
        while r < 4000.0 && ctx_depth(&seed, &mut cache, wx + ux * r, wy + uy * r) > 0.0 {
            r += 20.0;
        }
        let sx = wx + ux * (r + 500.0);
        let sy = wy + uy * (r + 500.0);
        g.world.stream(chunk_of(sx), chunk_of(sy), 2, 0);
        let angle = atan2(-uy as f32, -ux as f32) as f64;
        let world = &g.world;
        if let Some(c) = g.cars.as_mut() {
            c.put_driven(world, sx, sy, angle, SEDAN, 2);
        }
        if fouled(&g, &driven(&g)) {
            continue;
        }
        for _k in 0..200 {
            step(&mut g, KEY_UP);
            let s = driven(&g);
            for i in 0..3 {
                for j in 0..3 {
                    let p = world_point(&s, ((i as f64) - 1.0) * HALF_LENGTH, ((j as f64) - 1.0) * HALF_WIDTH);
                    if g.world.footing(p.0, p.1) < WATER_Y {
                        wet += 1;
                    }
                }
            }
        }
        // the run counts when what stopped it is the water: a wheel would be in it a little further on
        let s = driven(&g);
        let nose = world_point(&s, HALF_LENGTH + 25.0, 0.0);
        let near_water = ctx_depth(&seed, &mut cache, nose.0, nose.1) > -10.0;
        if near_water {
            done = true;
            rep.check("x.lake", wet == 0 && s.speed.abs() < 20.0, "it does not drive into a lake", &format!("stopped at the shore of the lake at {} {}, way {}, no point of it wet", fx(wx, 0), fx(wy, 0), way));
        }
    }
    if !done {
        rep.check("x.lake", false, "it does not drive into a lake", &format!("no run reached the water ({} wet samples)", wet));
    }
    // back down the shore in reverse
    let s0 = driven(&g);
    for _k in 0..90 {
        step(&mut g, KEY_DOWN);
    }
    let s1 = driven(&g);
    let back = ((s1.x - s0.x) * (s1.x - s0.x) + (s1.y - s0.y) * (s1.y - s0.y)).sqrt();
    rep.check("x.back", back > 80.0, "and it reverses away", &format!("{} units", fx(back, 0)));
}

fn ctx_depth(seed: &worldgen::hash::Seed, cache: &mut Cache, x: f64, y: f64) -> f64 {
    let c = Ctx::new(seed, cache, chunk_of(x), chunk_of(y));
    c.depth(x, y)
}

// Where the parked cars round the spawn are.
fn streets() {
    for organic in 0..2 {
        let mut a: Vec<Parked> = Vec::new();
        let mut most = 0usize;
        parked_area("dead-signal", organic == 1, false, &mut a, &mut most);
        println!("{}: {} cars", if organic == 1 { "organic" } else { "grid" }, a.len());
        for p in a.iter() {
            println!("  x {} y {} heading {} style {} paint {}", fx(p.x, 0), fx(p.y, 0), fx(p.angle, 2), p.style, p.paint);
        }
    }
}

// One frame of the route: played, and added to the script (equal frames are one segment).
fn play(g: &mut Game, keys: u64, dx: i32, script: &mut Vec<(u32, u64, i32)>) {
    g.update(&Input { keys: keys, dt: 0.016, buttons: 0, dx: dx, dy: 0, wheel: 0 });
    let n = script.len();
    if n > 0 && script[n - 1].1 == keys && script[n - 1].2 == dx {
        script[n - 1].0 += 1;
    } else {
        script.push((1, keys, dx));
    }
}

fn route(drive: u32, style: Option<u8>, rich: bool) {
    let mut g = Game::with_options(worldlib::world::R_MAX, true, true, false);
    if rich {
        g.world.set_rich(true);
    }
    g.enable_cars();
    let mut script: Vec<(u32, u64, i32)> = Vec::new();
    for _i in 0..200 {
        play(&mut g, 0, 0, &mut script);
    }
    let mut all: Vec<Car> = Vec::new();
    standing(&g, 0, 0, 3, &mut all);
    let mut pick = 0usize;
    let mut bd = 1.0e18f64;
    for i in 0..all.len() {
        let s = all[i].state;
        let d = s.x * s.x + s.y * s.y;
        let wanted = match style {
            Some(w) => all[i].style == w,
            None => true,
        };
        if wanted && d < bd {
            bd = d;
            pick = i;
        }
    }
    if all.len() == 0 {
        println!("[]");
        return;
    }
    let car = all[pick].state;
    let door = world_point(&car, 0.0, 75.0);
    let mut frames = 0;
    while frames < 1500 {
        let dx = (door.0 - g.ch.x) as f32;
        let dy = (door.1 - g.ch.y) as f32;
        if drive == 0 && dx * dx + dy * dy < 250.0 * 250.0 {
            break;
        }
        if g.car_in_reach().is_some() {
            break;
        }
        let turn = wrap(atan2(-dx, -dy) - g.boom.yaw);
        let px = (-turn / g.mouse_sens) as i32;
        play(&mut g, KEY_UP, px, &mut script);
        frames += 1;
    }
    if drive > 0 {
        play(&mut g, KEY_F, 0, &mut script);
        play(&mut g, 0, 0, &mut script);
        let hx = if car.angle.abs() < 0.1 { 1.0 } else if car.angle.abs() > 3.0 { -1.0 } else { 0.0 };
        let hy = if hx != 0.0 { 0.0 } else if car.angle > 0.0 { 1.0 } else { -1.0 };
        let line = if hx != 0.0 { (car.y / 960.0 + 0.5).floor() * 960.0 } else { (car.x / 960.0 + 0.5).floor() * 960.0 };
        for _i in 0..drive {
            let s = driven(&g);
            let tx = if hx != 0.0 { s.x + hx * 350.0 } else { line };
            let ty = if hx != 0.0 { line } else { s.y + hy * 350.0 };
            play(&mut g, KEY_UP | steer_to(&s, tx, ty), 0, &mut script);
        }
    }
    let mut out = String::from("[");
    for i in 0..script.len() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!("[{},{},{},0]", script[i].0, script[i].1, script[i].2));
    }
    out.push(']');
    println!("{}", out);
}

// The camera of a figure beside a parked car, all the way round, level, from above and aiming, is never in the car.
fn check_camera(rep: &mut Report) {
    let mut g = new_game(false, false);
    let mut spots = 0;
    let mut inside = 0;
    let mut near = 0;
    let mut looks = 0;
    let mut obs: Vec<Obstacle> = Vec::new();
    if g.teleport_car() {
        step(&mut g, 0);
        g.world.obstacles_near(g.ch.x, g.ch.y, 200.0, &mut obs);
        let mut car = Obstacle::new(KIND_BOX);
        for o in obs.iter() {
            if o.kind == KIND_CAR {
                car = *o;
            }
        }
        if car.kind == KIND_CAR {
            for side in 0..4 {
                let (u, v) = [(0.0, car.hv + 14.0), (0.0, -car.hv - 14.0), (car.hu + 14.0, 0.0), (-car.hu - 14.0, 0.0)][side];
                spots += 1;
                g.ch.x = car.x + car.ux * u - car.uy * v;
                g.ch.y = car.y + car.uy * u + car.ux * v;
                g.ch.z = g.world.footing(g.ch.x, g.ch.y);
                for zoom in 0..2 {
                    for tilt in 0..3 {
                        let mut boom = Boom::new(0.0);
                        boom.shoulder = true;
                        boom.look(0.0, [0.0, 0.3, -0.35][tilt]);
                        boom.zoom = zoom as f32;
                        for k in 0..720 {
                            boom.yaw = PI * (k as f32) / 180.0;
                            let view = boom.update(&g.world, &g.ch, 0.0, zoom == 1, 1.0 / 60.0, false, &mut obs);
                            looks += 1;
                            if car.sphere_hit(view.x, view.y, view.alt, 9.0).is_some() {
                                inside += 1;
                            }
                            if car.sphere_hit(view.x, view.y, view.alt, 60.0).is_some() {
                                near += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    rep.check("v.camera", spots == 4 && inside == 0 && near > 100, "the camera beside a parked car is never in it", &format!("{} of {} views in the car, {} near it", inside, looks, near));
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut rich = false;
    for i in 1..args.len() {
        if args[i] == "look" {
            rich = true;
        }
    }
    if args.len() > 1 && args[1] == "golden" {
        golden();
        return;
    }
    if args.len() > 1 && args[1] == "streets" {
        streets();
        return;
    }
    if args.len() > 2 && args[1] == "route" {
        let style = if args.len() > 3 && args[3] != "look" { Some(args[3].parse::<u8>().unwrap_or(0)) } else { None };
        route(args[2].parse::<u32>().unwrap_or(0), style, rich);
        return;
    }
    let mut rep = Report { fails: 0 };
    for i in 0..SEEDS.len() {
        check_parked(&mut rep, SEEDS[i], i, false, rich);
        check_parked(&mut rep, SEEDS[i], i, true, rich);
    }
    if !rich {
        for i in 0..SEEDS.len().min(3) {
            check_stations(&mut rep, SEEDS[i], i, false);
            check_stations(&mut rep, SEEDS[i], i, true);
        }
        check_police(&mut rep);
        check_tunes(&mut rep, rich);
    }
    if !rich {
        check_camera(&mut rep);
    }
    check_drive(&mut rep, rich);
    check_crashes(&mut rep, rich);
    if rep.fails == 0 {
        println!("ALL PASS");
    } else {
        println!("{} FAILED", rep.fails);
        std::process::exit(1);
    }
}
