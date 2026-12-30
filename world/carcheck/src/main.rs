// carcheck - the cars, headless. Three uses:
//   carcheck golden     the car model's boxes and a scripted 20 s drive with nothing in the way, as the bits of the f64s, for
//                       tools/golden/cars.mjs to compare with the original JavaScript;
//   carcheck            drives the real game (worldlib::game::Game with cars) by input records: the parked cars of the chunks round the
//                       spawn stand clear of everything, the figure walks to one, F gets in, it drives along the street, into a house,
//                       into a parked car and at a lake, F gets out, and the car is still there after the player has been far away; at a
//                       petrol station (towns with their public buildings) it drives from the street under the canopy past the pumps
//                       and back out, and into a pump; in a shared world, what the keepers draw of the server's records, and what is heard of
//                       one's own and the others' vehicles, and of the aircraft and jumpers (sky.rs);
//   carcheck streets    a tool, not a check: where the parked cars round the spawn are (grid and organic towns), for taking pictures;
//   carcheck route N [S]  a tool: the input script (for bridge/snapshot.mjs, mouse and keys only) that walks the real binaries from the
//                       spawn to the nearest parked car (of style S), gets in and drives N frames along its street (N = 0: stops short
//                       of the car).
// The word `look` among the arguments runs the check, or the route, with the richer look on (towns have fences, lamps and gardens).
// Every number is printed as an integer, a fixed-point text built by hand or the hex of its bits, so the text is the same from every
// build; tools/check-cars.sh compares them. Exit status 1 if anything fails.

mod boats;
mod sky;
mod faraway;
mod home;

use fang::host::{Input, KEY_ALT, KEY_DOWN, KEY_F, KEY_FIRE, KEY_LEFT, KEY_RESTART, KEY_RIGHT, KEY_UP};
use fang::math::{atan2, PI, TWO_PI};
use worldgen::civic::FUEL;
use worldgen::roads::OMT_F;
use worldgen::terrain::{Cache, Ctx};
use worldlib::bikes::{BikeState, Saddle};
use worldlib::cardrive::{blocked, step_free, step_free_spec, vehicle_spec, world_point, CarState, HALF_LENGTH, HALF_WIDTH};
use worldlib::carmodel::{car_mesh, car_parts, style_name, ALL_STYLES, AMBULANCE, PICKUP, POLICE, SEDAN, SPORTS, STYLES, SUV, TRUCK};
use worldlib::cars::{Car, Cars};
use worldlib::character::{Boom, SIGHT_UP};
use worldlib::chunk::WATER_Y;
use worldlib::convoy::Rolling;
use worldlib::fleet::{Home, Stand, Standing, BIKE, CAR, ROLLS, STANDS};
use worldlib::game::{Game, HudText, SEEDS};
use worldlib::obstacle::{Obstacle, KIND_BOX, KIND_CAR};
use worldlib::parkedcars::{parked_cars, Parked, CAR_GAP, MAX_PER_CHUNK, STATION_N};
use worldlib::premises;
use worldlib::sounding::{self, Emitter};
use worldlib::survive_sounds::{Once, Told};
use worldlib::town::{self, openable_lots, HouseSpec};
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
    let mut s = worldgen::hash::Seed::new(seed);
    s.grown = organic; // as the game has them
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
    if !organic {
        g.start_grid_towns();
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
    // (a public building may stand where a house stood, and change which cars fit before it)
    let there = |a: &Vec<Parked>, p: &Parked| a.iter().any(|q| q.x == p.x && q.y == p.y && q.style == p.style);
    let new = others.iter().filter(|p| !there(&plain, p)).count();
    let gone = plain.iter().filter(|p| !there(&others, p)).count();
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
    rep.check(tag, new + gone <= 2, "the other parked cars are the ones there were", &format!("{} cars, {} new, {} gone", others.len(), new, gone));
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

// Get into one before a station and drive off.
fn check_police(rep: &mut Report) {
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
    rep.check("s.go", top > vehicle_spec(SEDAN).max_speed * 1.1, "and it goes faster than another car can", &format!("{} km/h after a second and a half", fx(top * 0.108, 1)));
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
    let spec = vehicle_spec(style);
    rep.check("d.street", run > 600.0 && top > spec.max_speed * 0.6 && top <= spec.max_speed + 1.0e-6 && kmh, "it drives along the street", &format!("{} units in {} frames, top speed {} ({} km/h)", fx(run, 0), 160, fx(top, 0), fx(top * 0.108, 0)));
    step(&mut g, KEY_F);
    step(&mut g, KEY_UP);
    rep.check("d.fast", g.driving() && driven(&g).speed > 80.0, "F does nothing at speed", &format!("speed {}", fx(driven(&g).speed, 0)));
    // the handbrake
    let mut n = 0;
    while driven(&g).speed > 0.0 && n < 300 {
        step(&mut g, KEY_FIRE);
        n += 1;
    }
    rep.check("d.hand", driven(&g).speed == 0.0 && n < 60, "the handbrake stops it", &format!("{} frames", n));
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
                if before > 50.0 && now <= 0.0 {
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
            rep.check("d.house", clear && hit && !fouled(&g, &s) && off > 0.0 && off < HALF_LENGTH + 10.0 && s.speed.abs() < 20.0, "a house stops it", &format!("hit at {} units a second, the middle {} units from the wall", fx(before, 0), fx(off, 1)));
        }
        None => {
            rep.check("d.house", false, "a house stops it", "no house within reach");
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

fn check_vehicles(rep: &mut Report) {
    // 1. All 7 vehicle styles build non-empty finite meshes (both carmodel and carbody near/far).
    let mut all_ok = true;
    let mut total_tris = 0usize;
    for s in 0..ALL_STYLES {
        let m = car_mesh(s as u8, (s % 8) as u8);
        let look = worldlib::carbody::look_for_style(s as u8);
        let bm = worldlib::carbody::car_mesh(look, (s % 8) as u8, false);
        let bf = worldlib::carbody::car_mesh(look, (s % 8) as u8, true);
        if m.indices.len() == 0 || bm.indices.len() == 0 || bf.indices.len() == 0 {
            all_ok = false;
        }
        for p in m.positions.iter() {
            if !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite() {
                all_ok = false;
            }
        }
        for p in bm.positions.iter() {
            if !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite() {
                all_ok = false;
            }
        }
        for p in bf.positions.iter() {
            if !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite() {
                all_ok = false;
            }
        }
        total_tris += bm.colors.len();
    }
    rep.check("v.mesh", all_ok, "all 7 vehicle styles build valid finite meshes", &format!("{} styles, {} near carbody tris", ALL_STYLES, total_tris));

    // Parked variants also include the estate, hatchback and van. Exercise both
    // detail levels and the burn pass, with all four wheels on their own bones.
    let mut complete = true;
    let mut built = 0;
    for body in 0..=worldlib::carbody::BODY_AMBULANCE {
        for wear in [0, worldlib::carbody::WORN] {
            for far in [false, true] {
                for paint in [2, worldlib::carbody::BURNT] {
                    let m = worldlib::carbody::car_mesh(body + wear, paint, far);
                    let mut mask = 0u32;
                    for i in 0..m.positions.len() {
                        if m.bones[i] < 5 {
                            mask |= 1u32 << m.bones[i];
                        } else {
                            complete = false;
                        }
                        complete = complete && m.positions[i].length_sq().is_finite();
                    }
                    complete = complete && mask == 31 && m.indices.len() == m.colors.len() * 3 && m.colors.len() == m.mats.len();
                    built += 1;
                }
            }
        }
    }
    rep.check("v.variants", complete, "body and wheel bones on every variant", &format!("{} meshes", built));

    // 2. All 7 vehicle styles appear among parked cars across the default seeds.
    let mut counts = [0u32; ALL_STYLES];
    for i in 0..SEEDS.len() {
        let mut a: Vec<Parked> = Vec::new();
        let mut most = 0usize;
        parked_area(SEEDS[i], false, false, &mut a, &mut most);
        for p in a.iter() {
            if (p.style as usize) < ALL_STYLES {
                counts[p.style as usize] += 1;
            }
        }
    }
    let mut missing = 0u32;
    let mut summary = String::new();
    for s in 0..ALL_STYLES {
        if counts[s] == 0 {
            missing += 1;
        }
        if s > 0 {
            summary.push(' ');
        }
        summary.push_str(&format!("{}={}", style_name(s as u8), counts[s]));
    }
    rep.check("v.spawn", missing == 0, "all 7 vehicle styles spawn at kerbs", &summary);

    // 3. Per-style handling differentiates top speed in expected order.
    let order = [TRUCK, SUV, SEDAN, AMBULANCE, POLICE, SPORTS];
    let mut tops = [0.0f64; 6];
    for idx in 0..order.len() {
        let sp = vehicle_spec(order[idx]);
        let mut c = CarState::at(0.0, 0.0, 0.0);
        for _step in 0..300 {
            c = step_free_spec(&c, &sp, 1.0, 0.0, 1.0 / 60.0);
        }
        tops[idx] = c.speed;
    }
    let mut ordered = true;
    for idx in 1..order.len() {
        if !(tops[idx] > tops[idx - 1]) {
            ordered = false;
        }
    }
    rep.check("v.speed", ordered, "vehicle top speeds scale TRUCK < SUV < SEDAN < AMBULANCE < POLICE < SPORTS", &format!("{} {} {} {} {} {}", fx(tops[0], 0), fx(tops[1], 0), fx(tops[2], 0), fx(tops[3], 0), fx(tops[4], 0), fx(tops[5], 0)));
}

// Freelook (Alt held) at the wheel. A standing car: a plain look stays where the mouse left it, a freelook goes back when Alt is let
// go. A driven one: looking around with Alt changes nothing in how it drives.
fn freelook_run(rich: bool, drive: u64, alt: u64, hold: bool) -> (f32, f32, CarState) {
    let mut g = new_game(false, rich);
    settle(&mut g);
    let mut all: Vec<Car> = Vec::new();
    standing(&g, 0, 0, 3, &mut all);
    let t = all[0].state;
    let world = &g.world;
    if let Some(c) = g.cars.as_mut() {
        c.put_driven(world, t.x, t.y, t.angle, SEDAN, 1);
    }
    for _k in 0..30 {
        let mut i = input(drive | alt);
        i.dx = if hold { 30 } else { 0 };
        g.update(&i);
    }
    let during = cars(&g).cam_yaw;
    for _k in 0..90 {
        step(&mut g, drive);
    }
    (during, cars(&g).cam_yaw, driven(&g))
}

fn check_freelook(rep: &mut Report, rich: bool) {
    let still = freelook_run(rich, 0, 0, false);
    let plain = freelook_run(rich, 0, 0, true);
    let free = freelook_run(rich, 0, KEY_ALT, true);
    let turned = |a: f32, b: f32| ((a - b + 3.0 * PI) % TWO_PI - PI).abs();
    rep.check("f.look", turned(free.0, still.0) > 0.5 && turned(free.1, still.1) < 0.02 && turned(plain.1, still.1) > 0.5, "freelook goes back when Alt is let go, a plain look stays", &format!("{} then {}, plain {}", fx(turned(free.0, still.0) as f64, 2), fx(turned(free.1, still.1) as f64, 2), fx(turned(plain.1, still.1) as f64, 2)));
    let a = freelook_run(rich, KEY_UP | KEY_LEFT, 0, false).2;
    let b = freelook_run(rich, KEY_UP | KEY_LEFT, KEY_ALT, true).2;
    let same = a.x.to_bits() == b.x.to_bits() && a.y.to_bits() == b.y.to_bits() && a.angle.to_bits() == b.angle.to_bits();
    rep.check("f.drive", same, "and the car drives the same while its driver looks around", &format!("{} {} and {} {}", fx(a.x, 1), fx(a.y, 1), fx(b.x, 1), fx(b.y, 1)));
}

// The mouse pushed far up at the wheel of a standing car, then left alone: the view's pitch and the camera's height over the car's
// ground at the end of the push, and the pitch later.
fn look_up_run(rich: bool, alt: u64) -> (f32, f64, f32) {
    let mut g = new_game(false, rich);
    settle(&mut g);
    let mut all: Vec<Car> = Vec::new();
    standing(&g, 0, 0, 3, &mut all);
    let t = all[0].state;
    let world = &g.world;
    if let Some(c) = g.cars.as_mut() {
        c.put_driven(world, t.x, t.y, t.angle, SEDAN, 1);
    }
    for _k in 0..60 {
        let mut i = input(alt);
        i.dy = -60;
        g.update(&i);
    }
    let z = cars(&g).driven.map_or(0.0, |d| d.z);
    let (up, over) = (g.cam.pitch, g.cam.alt - z);
    for _k in 0..90 {
        step(&mut g, 0);
    }
    (up, over, g.cam.pitch)
}

fn check_look_up(rep: &mut Report, rich: bool) {
    let plain = look_up_run(rich, 0);
    let free = look_up_run(rich, KEY_ALT);
    let high = |a: f32| (a - SIGHT_UP).abs() < 0.001;
    rep.check("f.up", high(plain.0) && high(free.0) && plain.1 > 0.0 && high(plain.2) && free.2 < 0.0, "at the wheel one looks up as far as on foot, over the ground, and with Alt it goes back", &format!("{} then {}, with Alt {} then {}, the camera {} up", fx(plain.0 as f64, 2), fx(plain.2 as f64, 2), fx(free.0 as f64, 2), fx(free.2 as f64, 2), fx(plain.1, 0)));
}

// The first petrol station's lot of the chunks round the spawn.
fn find_station(g: &Game) -> Option<HouseSpec> {
    let mut cache = Cache::new();
    cache.air.on = true;
    cache.towns.organic = g.world.organic;
    let seed = g.world.seed;
    for ring in 0..16i32 {
        for cy in -ring..ring + 1 {
            for cx in -ring..ring + 1 {
                if cx.abs().max(cy.abs()) != ring {
                    continue;
                }
                let ctx = Ctx::new(&seed, &mut cache, cx, cy);
                let mut lots = Vec::new();
                openable_lots(&ctx, cx, cy, &mut lots);
                for i in 0..lots.len() {
                    if lots[i].civic == FUEL {
                        return Some(lots[i]);
                    }
                }
            }
        }
    }
    None
}

// How far before the kiosk's front the middle of the street runs.
fn street_of(g: &Game, s: &HouseSpec) -> f64 {
    if !g.world.organic {
        return OMT_F - s.front_b;
    }
    let mut cache = Cache::new();
    cache.air.on = true;
    cache.towns.organic = true;
    let ctx = Ctx::new(&g.world.seed, &mut cache, chunk_of(s.lcx), chunk_of(s.lcy));
    let mut f = 300.0;
    while f < 900.0 {
        let (x, y) = (s.lcx - s.fy * s.shift + s.fx * (s.front_b + f), s.lcy + s.fx * s.shift + s.fy * (s.front_b + f));
        let on = ctx.opieces.iter().any(|p| {
            let (dx, dy) = (p.x2 - p.x1, p.y2 - p.y1);
            let t = (((x - p.x1) * dx + (y - p.y1) * dy) / (dx * dx + dy * dy).max(1.0)).max(0.0).min(1.0);
            let (ex, ey) = (x - p.x1 - dx * t, y - p.y1 - dy * t);
            ex * ex + ey * ey < 400.0
        });
        if on {
            break;
        }
        f += 10.0;
    }
    f
}

fn check_station(rep: &mut Report, organic: bool, rich: bool) {
    let name = if organic { "organic" } else { "grid" };
    let mut g = new_game(organic, rich);
    g.world.seed.civic = true;
    g.enable_houses();
    let s = match find_station(&g) {
        Some(s) => s,
        None => {
            rep.check("s.found", false, "a petrol station is found", name);
            return;
        }
    };
    let (lx, ly) = (-s.fy, s.fx);
    // places of the forecourt: `a` across from its middle, `f` forward from the kiosk's front
    let at = |a: f64, f: f64| (s.lcx + lx * (s.shift + a) + s.fx * (s.front_b + f), s.lcy + ly * (s.shift + a) + s.fy * (s.front_b + f));
    let local = |x: f64, y: f64| (lx * (x - s.lcx) + ly * (y - s.lcy) - s.shift, s.fx * (x - s.lcx) + s.fy * (y - s.lcy) - s.front_b);
    let street = street_of(&g, &s);
    let mid = at(0.0, 250.0);
    g.put_camera(mid.0, mid.1, 900.0, 0.0, -10.0);
    g.char_mode = true;
    settle(&mut g);
    // in from the street on one side, along the pumps, and out on the other
    let half = premises::canopy_half(&s);
    let e = half - 50.0; // where it comes in, and how far to the other side it goes out
    let way = [(e, 380.0), (e - 30.0, 305.0), (e - 100.0, 266.0), (100.0 - e, 266.0), (30.0 - e, 305.0), (-e, 380.0), (-e, street)];
    let from = at(half - 50.0, street);
    let heading = atan2(-s.fy as f32, -s.fx as f32) as f64;
    {
        let world = &g.world;
        if let Some(c) = g.cars.as_mut() {
            c.put_driven(world, from.0, from.1, heading, SEDAN, 1);
        }
    }
    let mut next = 0;
    let (mut frames, mut slow, mut under, mut close) = (0, 0, 0, 0);
    while next < way.len() && frames < 1500 {
        let c = driven(&g);
        let t = at(way[next].0, way[next].1);
        let d = ((t.0 - c.x) * (t.0 - c.x) + (t.1 - c.y) * (t.1 - c.y)).sqrt();
        if d < 40.0 {
            next += 1;
            continue;
        }
        let mut keys = steer_to(&c, t.0, t.1);
        if c.speed < 90.0 {
            keys |= KEY_UP;
        }
        step(&mut g, keys);
        frames += 1;
        let after = driven(&g);
        // (once under way, a car that stands has run into something)
        slow += (frames > 60 && after.speed.abs() < 5.0) as u32;
        let (a, f) = local(after.x, after.y);
        under += (f > premises::CANOPY_BACK && f < premises::CANOPY_FRONT && a.abs() < half) as u32;
        close += (a.abs() < premises::PUMP_A && f < 300.0) as u32;
    }
    let (a, f) = local(driven(&g).x, driven(&g).y);
    rep.check("s.through", next == way.len() && slow == 0 && under > 20 && close > 5, &format!("a car drives from the street past the pumps and out ({})", name), &format!("{} frames, {} under the canopy, {} beside the pumps, stood {}, at {} {}", frames, under, close, slow, fx(a, 0), fx(f, 0)));
    // and straight at a pump
    let from = at(premises::PUMP_A, street.min(520.0));
    {
        let world = &g.world;
        if let Some(c) = g.cars.as_mut() {
            c.put_driven(world, from.0, from.1, heading, SEDAN, 1);
        }
    }
    let mut before = 0.0;
    for _k in 0..200 {
        step(&mut g, KEY_UP);
        let v = driven(&g).speed;
        if v <= 0.0 && before > 0.0 {
            break;
        }
        before = v;
    }
    let (_a, f) = local(driven(&g).x, driven(&g).y);
    let gap = f - HALF_LENGTH - (premises::ISLAND_F + 10.0);
    rep.check("s.pump", before > 50.0 && gap >= -0.5 && gap < 12.0, &format!("a pump stops the car ({})", name), &format!("hit at {}, its front {} from the pump", fx(before, 0), fx(gap, 1)));
}

fn rolling(id: u32, kind: u8, x: f64, y: f64) -> Rolling {
    Rolling { id: id, kind: kind, looks: [0, 0, 1], x: x, y: y, z: 0.0, angle: 0.0, pitch: 0.0, roll: 0.0, steer: 0.0, speed: 300.0, slows: false, seats: Vec::new() }
}

// Is record `id` among the standing ones the car keeper draws, and at x?
fn parked_at(g: &Game, id: u32, x: f64) -> bool {
    let mut list: Vec<(u32, f64, f64)> = Vec::new();
    if let Some(c) = &g.cars {
        c.standing_records((g.cam.x / 1000.0).floor() as i32, (g.cam.y / 1000.0).floor() as i32, g.world.radius, &mut list);
    }
    list.iter().any(|r| r.0 == id && r.1 == x)
}

fn stream_cars(g: &mut Game) {
    let (ccx, ccy) = ((g.cam.x / 1000.0).floor() as i32, (g.cam.y / 1000.0).floor() as i32);
    if let Some(c) = g.cars.as_mut() {
        c.stream(&mut g.world, ccx, ccy);
    }
}

fn of_patch(list: &Vec<Emitter>, patch: &str, key: u32) -> usize {
    list.iter().filter(|e| e.patch == patch && e.key == key).count()
}

fn rung(once: &Once, preset: &str) -> usize {
    once.rings.iter().filter(|r| r.preset == preset).count()
}

// A shared world (docs/design/vehicles.md, "Piece two"): what stands is what the server's records say, and one that is driven off is gone
// with the next frame's streaming; one's own car and bicycle and the others' are heard, and what the server says is heard once.
fn check_shared(rep: &mut Report) {
    let mut g = Game::with_options(8, true, true, false);
    g.world.radius = 3;
    g.enable_shared();
    g.world.reset_fleet();
    g.world.set_fleet(true);
    let (x, y) = (g.cam.x, g.cam.y);
    let stand = |how: u8, x: f64| Stand { home: Home { kind: CAR, cx: 3000, cy: 3000, n: 0 }, how: how, x: x.to_bits(), y: y.to_bits(), angle: 0.0f64.to_bits(), style: 0, look: 0, paint: 1, z: 0, pitch: 0, roll: 0 };
    for _i in 0..60 {
        stream_cars(&mut g);
    }
    let taken = g.world.fleet_put(5, &stand(STANDS, x + 500.0));
    stream_cars(&mut g);
    let there = parked_at(&g, 5, x + 500.0);
    g.world.fleet_put(5, &stand(ROLLS, x + 500.0));
    stream_cars(&mut g);
    let gone = !parked_at(&g, 5, x + 500.0);
    g.world.fleet_put(5, &stand(STANDS, x - 700.0));
    stream_cars(&mut g);
    let moved = parked_at(&g, 5, x - 700.0);
    rep.check("s.records", taken && there && gone && moved, "what stands is what the records say, at once", &format!("taken {}, there {}, gone when it rolls {}, left elsewhere {}", taken, there, gone, moved));

    // the seed's own, in a town that netwalk's drivers start from: chunk by chunk what fleet_in says, and nothing else
    let (tx, ty) = (-125300.0f64, -198290.0f64);
    g.cam.x = tx;
    g.cam.y = ty;
    g.world.stream(chunk_of(tx), chunk_of(ty), 3, 0);
    for _i in 0..60 {
        stream_cars(&mut g);
    }
    let (mut said, mut drawn, mut same) = (0, 0, true);
    for dy in -2..3 {
        for dx in -2..3 {
            // (the keeper fills the chunks within the world's radius less one)
            let (cx, cy) = (chunk_of(tx) + dx, chunk_of(ty) + dy);
            let mut list: Vec<Standing> = Vec::new();
            g.world.fleet_in(cx, cy, &mut list);
            let mut some: Vec<Car> = Vec::new();
            cars(&g).standing(cx, cy, &mut some);
            let want: Vec<(u64, u64)> = list.iter().filter(|s| s.stand.home.kind == CAR).map(|s| (s.stand.x, s.stand.y)).collect();
            said += want.len();
            drawn += some.len();
            same = same && want.len() == some.len() && some.iter().all(|c| want.contains(&(c.state.x.to_bits(), c.state.y.to_bits())));
        }
    }
    rep.check("s.seed", said > 0 && same, "the parked cars of the seed stand as the server has them", &format!("{} said, {} drawn", said, drawn));
    g.cam.x = x;
    g.cam.y = y;
    g.world.stream(chunk_of(x), chunk_of(y), 3, 0);
    for _i in 0..60 {
        stream_cars(&mut g);
    }

    // one's own, as the server has it
    let mut once = Once::new();
    let mut out: Vec<Emitter> = Vec::new();
    let own = rolling(5, CAR, x + 200.0, y);
    let eye = (x, y, 200.0, 0.0f32);
    for _i in 0..2 {
        if let Some(c) = g.cars.as_mut() {
            c.show(&g.world, Some(&own), 0.6, 500.0, eye, &input(0), 1.0);
        }
        sounding::sounds(&g, &mut once, DT, &mut out);
    }
    let (motor, tyres, hit) = (of_patch(&out, "motor", 1), of_patch(&out, "tyres", 2), rung(&once, "hit_car"));
    rep.check("s.own", motor == 1 && tyres == 1 && hit == 1, "one's own car is heard, and its running into something once", &format!("engine {}, tyres {}, crashes {}", motor, tyres, hit));

    // the others': the nearest three, not one's own, and no kind that is no car and no bicycle
    if let Some(led) = g.led.as_mut() {
        led.convoy.rolling.push(rolling(5, CAR, x + 200.0, y));
        led.convoy.rolling.push(rolling(9, 2, x + 250.0, y));
        for k in 0..4 {
            led.convoy.rolling.push(rolling(20 + k, CAR, x + 900.0 + 300.0 * (k as f64), y));
        }
    }
    if let (Some(led), Some(c)) = (g.led.as_ref(), g.cars.as_mut()) {
        c.others(&g.world, &led.convoy, DT);
    }
    sounding::sounds(&g, &mut once, DT, &mut out);
    let mut heard: Vec<u32> = Vec::new();
    for e in out.iter().filter(|e| e.patch == "motor" && e.key >= 0x4000_0000) {
        heard.push((e.key & 0x0fff_ffff) >> 1);
    }
    let fast = out.iter().any(|e| e.patch == "motor" && e.key >= 0x4000_0000 && e.inputs.iter().any(|i| i.0 == "rpm" && i.1 > 600.0));
    rep.check("s.others", heard.len() == 3 && heard[0] == 20 && heard[1] == 21 && heard[2] == 22 && fast, "the nearest three of the others are heard", &format!("records {:?}, turning {}", heard, fast));

    // the bicycle ridden, its bell and its fall; one of the others'; and what the server says is heard once
    let mut now = BikeState::at(&g.world, x + 100.0, y, 0.0);
    now.speed = 150.0;
    now.pedals = true;
    let saddle = Saddle { id: 8, was: now, now: now, part: 0.5, kind: 0, paint: 0 };
    if let Some(c) = g.cars.as_mut() {
        c.show(&g.world, None, 0.0, 0.0, eye, &input(0), 1.0);
    }
    if let Some(b) = g.bikes.as_mut() {
        b.show(&g.world, Some(&saddle), eye, &input(0), 1.0);
        b.bell(true, true, DT);
        b.spill();
    }
    if let Some(led) = g.led.as_mut() {
        led.convoy.rolling.clear();
        led.convoy.rolling.push(rolling(30, BIKE, x + 600.0, y));
    }
    once = Once::new();
    sounding::sounds(&g, &mut once, DT, &mut out);
    let (mine, theirs) = (of_patch(&out, "bicycle", 14), of_patch(&out, "bicycle", 0x4000_0000 | (30 << 1)));
    let (bell, fall) = (rung(&once, "bell"), rung(&once, "clatter"));
    rep.check("s.bike", mine == 1 && theirs == 1 && bell == 1 && fall == 1, "one's own bicycle is heard, with its bell and its fall, and another's", &format!("own {}, another's {}, bell {}, fall {}", mine, theirs, bell, fall));
    once = Once::new();
    once.told(&g, Told::Bell, [x + 400.0, y, 0.0]);
    once.told(&g, Told::Fall, [x + 400.0, y, 0.0]);
    once.told(&g, Told::Crash, [x + 400.0, y, 0.0]);
    let (bell, fall, hit) = (rung(&once, "bell"), rung(&once, "clatter"), rung(&once, "hit_car"));
    rep.check("s.told", bell == 1 && fall == 1 && hit == 1, "what the server says is heard once", &format!("bell {}, fall {}, crash {}", bell, fall, hit));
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
    if args.len() > 1 && args[1] == "sizes" {
        home::sizes();
        faraway::cost();
        return;
    }
    if args.len() > 1 && args[1] == "home" {
        let mut rep = Report { fails: 0 };
        home::check(&mut rep);
        faraway::check(&mut rep);
        faraway::check_shared(&mut rep);
        faraway::check_under_way(&mut rep);
        std::process::exit((rep.fails > 0) as i32);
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
        check_shared(&mut rep);
        sky::check(&mut rep);
        boats::check(&mut rep);
        home::check(&mut rep);
        faraway::check(&mut rep);
        faraway::check_shared(&mut rep);
        faraway::check_under_way(&mut rep);
    }
    if !rich {
        check_camera(&mut rep);
    }
    check_drive(&mut rep, rich);
    check_crashes(&mut rep, rich);
    check_freelook(&mut rep, rich);
    check_look_up(&mut rep, rich);
    check_vehicles(&mut rep);
    check_station(&mut rep, false, rich);
    check_station(&mut rep, true, rich);
    if rep.fails == 0 {
        println!("ALL PASS");
    } else {
        println!("{} FAILED", rep.fails);
        std::process::exit(1);
    }
}
