// The vehicles that stand too far off for those that keep them (worldlib's afar.rs; docs/design/vehicles.md, "Seen from very far away"): every one
// that the world has within reach is in the list or is drawn near by, once; and one that was moved is seen where it was left.

use worldgen::island;
use worldgen::places;
use worldgen::terrain::Ctx;
use worldlib::afar::{self, Afar, BIKES_SEEN, CARS_SEEN, LARGE_SEEN};
use worldlib::bikes;
use worldlib::boatmodel::{FERRY, ROW};
use worldlib::boats::{self, AT_FERRY};
use worldlib::cars::Cars;
use worldlib::convoy::Rolling;
use worldlib::fleet::{Home, Stand, BIKE, BOAT, CAR, ROLLS, STANDS, WRECK};
use worldlib::fleetair::{HELICOPTER, PLANE};
use worldlib::flight;
use worldlib::game::Game;
use worldlib::parkedcars;

use super::{settle, Report};

const REACH: i32 = 101; // chunks: a little more than CARS_SEEN

fn chunk(v: f64) -> i32 {
    (v / 1000.0).floor() as i32
}

fn whole(a: &mut Afar, g: &mut Game) {
    a.update(g, true, &mut true);
    while !a.is_done() {
        a.update(g, false, &mut true);
    }
}

// Every car and bicycle that the seed has in reach: its kind, chunk and place.
fn seeds(g: &mut Game) -> Vec<(u8, i32, i32, f64, f64)> {
    let seed = g.world.seed;
    let mut out = Vec::new();
    let (mut cars, mut placed) = (Vec::new(), Vec::new());
    let (px, py) = (g.cam.x, g.cam.y);
    for cy in (chunk(py) - REACH)..(chunk(py) + REACH + 1) {
        for cx in (chunk(px) - REACH)..(chunk(px) + REACH + 1) {
            let ctx = Ctx::new(&seed, &mut g.world.cache, cx, cy);
            parkedcars::parked_cars(&ctx, &mut cars);
            out.extend(cars.iter().filter(|c| (c.x - px).hypot(c.y - py) < CARS_SEEN).map(|c| (CAR, cx, cy, c.x, c.y)));
            if (cx - chunk(px)).abs() <= 21 && (cy - chunk(py)).abs() <= 21 {
                bikes::standing_bikes(&seed, &mut g.world.cache, cx, cy, &mut placed);
                out.extend(placed.iter().filter(|c| (c.x - px).hypot(c.y - py) < BIKES_SEEN).map(|c| (BIKE, cx, cy, c.x, c.y)));
            }
        }
    }
    out
}

fn game() -> Game {
    let mut g = Game::with_options(8, true, true, true);
    g.world.radius = 8;
    g.set_island(island::DEFAULT_RADIUS);
    g.set_sea(true);
    g.set_roads(true);
    g.enable_cars();
    g.enable_bikes();
    // (in a town, so that some are near)
    if let Some(d) = Cars::nearest_door(&mut g.world, 0.0, 0.0, 60) {
        g.teleport(d.0, d.1, 0.0);
    }
    settle(&mut g);
    g
}

pub fn check(rep: &mut Report) {
    let mut g = game();
    let mut a = Afar::new();
    whole(&mut a, &mut g);
    let all = seeds(&mut g);
    let count = |a: &Afar, x: f64, y: f64| a.list.iter().filter(|f| f.at[0] == x && f.at[1] == y).count();
    let (mut near, mut wrong) = (0, 0);
    for s in all.iter() {
        let drawn = if s.0 == CAR { g.cars.as_ref().map_or(false, |c| c.draws(s.1, s.2, g.ccx, g.ccy, g.world.radius)) } else { g.bikes.as_ref().map_or(false, |b| b.draws(s.1, s.2, g.ccx, g.ccy, g.world.radius)) };
        near += drawn as usize;
        wrong += (count(&a, s.3, s.4) + drawn as usize != 1) as usize;
    }
    let small = a.list.iter().filter(|f| f.kind == CAR || f.kind == BIKE).count();
    let cars = all.iter().filter(|s| s.0 == CAR).count();
    rep.check("f.all", wrong == 0 && small + near == all.len() && cars > 50 && all.len() > cars, "every car within 3 km and every bicycle within 600 m is near or in the list, once", &format!("{} cars, {} bicycles, {} of them near, {} listed, {} wrong", cars, all.len() - cars, near, small, wrong));

    // the question that spares most chunks a context leaves none out, elsewhere either: round the airfields with a compound and the ferry's landings
    let mut cars_there = Vec::new();
    let mut asked = 0;
    let mut missed = 0;
    let seed = g.world.seed;
    let mut round: Vec<(f64, f64)> = g.world.cache.air.fixed.iter().filter(|a| a.fenced).map(|a| (a.cx, a.cy)).take(2).collect();
    if let Some(net) = g.world.cache.laid(&seed) {
        round.extend(net.places.quays.iter().filter(|q| q.kind == places::FERRY || q.kind == places::FERRY_ISLE).map(|q| (q.at.x, q.at.y)));
    }
    for r in round.iter() {
        let (tx, ty) = (chunk(r.0).div_euclid(8), chunk(r.1).div_euclid(8));
        for k in 0..9 {
            let (x, y) = ((tx - 1 + k % 3) * 8, (ty - 1 + k / 3) * 8);
            let may = parkedcars::may_park(&seed, &mut g.world.cache, false, x, y);
            for i in 0..64 {
                let ctx = Ctx::new(&seed, &mut g.world.cache, x + i % 8, y + i / 8);
                parkedcars::parked_cars(&ctx, &mut cars_there);
                asked += cars_there.len();
                missed += (cars_there.len() > 0 && may >> i & 1 == 0) as usize;
            }
        }
    }
    rep.check("f.may", missed == 0 && asked > 5 && round.len() >= 3, "no car is left out round the airfields with a compound and the landings", &format!("{} places, {} cars, {} chunks missed", round.len(), asked, missed));

    // the heights are the ground's that the chunks have
    let mut off = 0.0f64;
    let mut known = 0;
    for f in a.list.iter().filter(|f| f.kind == CAR) {
        if g.world.has(chunk(f.at[0]), chunk(f.at[1])) {
            off = off.max((g.world.footing(f.at[0], f.at[1]) - f.at[2]).abs());
            known += 1;
        }
    }
    println!("     {} listed cars on chunks that are there, at most {:.1} units off their ground", known, off);

    // one is driven far away and left
    let from = all.iter().find(|s| s.0 == CAR && count(&a, s.3, s.4) == 1).map(|s| (s.3, s.4));
    if let (Some(p), Some(mut c)) = (from, g.cars.take()) {
        let to = (p.0 + 7000.0, p.1 + 300.0);
        g.world.stream(chunk(p.0), chunk(p.1), 3, 0);
        for _i in 0..300 {
            c.stream(&mut g.world, chunk(p.0), chunk(p.1));
        }
        let found = c.in_reach(&g.world, [p.0, p.1, g.world.footing(p.0, p.1)]);
        if let Some((_, i, k)) = found {
            c.board(&mut g.world, i, k, 0.0, (p.0, p.1, 100.0));
        }
        if let Some(d) = c.driven.as_mut() {
            d.state.x = to.0;
            d.state.y = to.1;
        }
        whole_with(&mut a, &mut g, &mut c);
        let on_the_way = (count(&a, p.0, p.1), count(&a, to.0, to.1));
        c.abandon(&mut g.world);
        whole_with(&mut a, &mut g, &mut c);
        let after = (count(&a, p.0, p.1), count(&a, to.0, to.1));
        rep.check("f.moved", found.is_some() && on_the_way == (0, 0) && after == (0, 1), "a car that was driven away is seen where it was left, and not where it was", &format!("found {}, driven {:?}, left {:?}", found.is_some(), on_the_way, after));
    } else {
        rep.check("f.moved", false, "there is a car to drive away", "none");
    }
}

// The same in a world shared with others: what stands where the seed has it, and what the server has a record of, each once.
pub fn check_shared(rep: &mut Report) {
    let mut g = Game::with_options(8, true, true, false);
    g.world.radius = 3;
    g.enable_shared();
    g.enable_cars();
    g.world.reset_fleet();
    g.world.set_fleet(true);
    let af = match g.world.airfield_near(g.cam.x, g.cam.y) {
        Some(a) => a,
        None => return rep.check("f.shared", false, "there is an airfield", "none"),
    };
    let (plane, rotor) = (flight::spot(&af, false), flight::spot(&af, true));
    (g.cam.x, g.cam.y) = (plane.0 + 50000.0, plane.1);
    (g.ccx, g.ccy) = (chunk(g.cam.x), chunk(g.cam.y));
    let mut a = Afar::new();
    whole(&mut a, &mut g);
    for _i in 0..60 {
        a.update(&mut g, false, &mut true);
    }
    let kinds = |a: &Afar, kind: u8, at: (f64, f64)| a.list.iter().filter(|f| f.kind == kind && (f.at[0] - at.0).hypot(f.at[1] - at.1) < 60.0).count();
    let two = (kinds(&a, PLANE, plane), kinds(&a, HELICOPTER, rotor));
    let car = a.list.iter().find(|f| f.kind == CAR).map(|f| (f.at[0], f.at[1]));
    // the server says that the An-2 stands elsewhere, that one of the cars does, that one is driven, and that a helicopter lies broken
    let put = |g: &mut Game, id: u32, kind: u8, home: (f64, f64), n: u16, how: u8, at: (f64, f64)| {
        let s = Stand { home: Home { kind: kind, cx: chunk(home.0), cy: chunk(home.1), n: n }, how: how, x: at.0.to_bits(), y: at.1.to_bits(), angle: 0.5f64.to_bits(), style: 0, look: 0, paint: 0, z: (500.0 * 256.0 + 2147483648.0) as u32, pitch: 0, roll: 0 };
        g.world.fleet_put(id, &s);
    };
    let spot = |k: f64| (plane.0 + 9000.0, plane.1 + 1500.0 * k);
    put(&mut g, 1, PLANE, plane, 0, STANDS, spot(1.0));
    put(&mut g, 2, HELICOPTER, (9.0e6, 9.0e6), 0, WRECK, spot(2.0));
    put(&mut g, 4, CAR, (9.0e6, 9.0e6), 0, STANDS, spot(4.0));
    let mut home_n = 99;
    if let Some(c) = car {
        // (which number the seed's has is not in the list: the one whose record empties the place)
        for n in 0..12 {
            put(&mut g, 3, CAR, c, n, ROLLS, spot(3.0));
            a.update(&mut g, false, &mut true);
            if kinds(&a, CAR, c) == 0 {
                home_n = n;
                break;
            }
        }
    }
    for _i in 0..5 {
        a.update(&mut g, false, &mut true);
    }
    let after = [kinds(&a, PLANE, plane), kinds(&a, HELICOPTER, rotor), kinds(&a, PLANE, spot(1.0)), kinds(&a, HELICOPTER, spot(2.0)), kinds(&a, CAR, spot(3.0)), kinds(&a, CAR, spot(4.0))];
    let ok = two == (1, 1) && home_n < 99 && after == [0, 1, 1, 1, 0, 1];
    rep.check("f.shared", ok, "in a shared world the airfields' aircraft and what the server has a record of are seen from far off, once, and what is driven is not taken for standing", &format!("field {:?}, car {}, then {:?}", two, home_n, after));
    // the ferry at her landing, from 5 km out at sea, until the server says that she lies elsewhere
    let dock = match boats::survey(&g.world, (0.0, 0.0)).iter().find(|t| t.what == AT_FERRY).map(|t| (t.x, t.y)) {
        Some(d) => d,
        None => return rep.check("f.ferry", false, "there is a ferry's landing", "none"),
    };
    (g.cam.x, g.cam.y) = (dock.0 + 160000.0, dock.1);
    (g.ccx, g.ccy) = (chunk(g.cam.x), chunk(g.cam.y));
    let look = |a: &mut Afar, g: &mut Game| {
        for _i in 0..200 {
            a.update(g, false, &mut true);
        }
        a.list.iter().filter(|f| f.kind == BOAT && f.looks[0] == FERRY).map(|f| (f.at[0], f.at[1])).collect::<Vec<(f64, f64)>>()
    };
    let there = look(&mut a, &mut g);
    let at = there.first().copied().unwrap_or(dock);
    let mut moved = Stand { home: Home { kind: BOAT, cx: chunk(at.0), cy: chunk(at.1), n: 0 }, how: STANDS, x: (at.0 + 9000.0).to_bits(), y: at.1.to_bits(), angle: 0.5f64.to_bits(), style: FERRY, look: 0, paint: 0, z: 0, pitch: 0, roll: 0 };
    g.world.fleet_put(9, &moved);
    let then = look(&mut a, &mut g);
    moved.how = ROLLS;
    g.world.fleet_put(9, &moved);
    let sails = look(&mut a, &mut g);
    rep.check("f.ferry", there.len() == 1 && then.len() == 1 && then[0].0 == at.0 + 9000.0 && sails.len() == 0, "so is the ferry, from 5 km, at her landing and where she was left", &format!("{:?}, then {:?}, under way {:?}", there, then, sails));
}

// What is under way out there. A boat's oars and engine are told where a car has its nose and its lean.
pub fn check_under_way(rep: &mut Report) {
    let told = |kind: u8, style: u8| Rolling { id: 1, kind: kind, looks: [style, 0, 0], x: 5.0, y: 6.0, z: 70.0, angle: 0.5, pitch: 0.2, roll: -0.3, steer: 0.0, speed: 100.0, slows: false, seats: Vec::new() };
    let car = afar::under_way(&told(CAR, 0), -1.5);
    let row = afar::under_way(&told(BOAT, ROW), -1.5);
    let ok = (car.at[2], car.pitch, car.roll) == (70.0, 0.2, -0.3) && (row.at[2], row.pitch, row.roll) == (-1.5, 0.0, 0.0);
    let far = [afar::seen_from(&told(CAR, 0)), afar::seen_from(&told(BIKE, 0)), afar::seen_from(&told(BOAT, ROW)), afar::seen_from(&told(BOAT, FERRY))];
    rep.check("f.sails", ok && far == [CARS_SEEN, BIKES_SEEN, CARS_SEEN, LARGE_SEEN], "a car under way far off is tilted as told, a boat lies level on the water; the ferry is seen as far as at her landing", &format!("the boat {} {} {}, {:?}", row.at[2], row.pitch, row.roll, far));
}

// The same while the cars are out of the game.
fn whole_with(a: &mut Afar, g: &mut Game, c: &mut Cars) {
    g.cars = Some(std::mem::replace(c, Cars::new()));
    whole(a, g);
    if let Some(b) = g.cars.take() {
        *c = b;
    }
}

// What it costs, and where on the island the most can be seen (for pictures).
pub fn cost() {
    let mut g = game();
    let mut a = Afar::new();
    for pass in ["", " (what it reads is there)"] {
        a = Afar::new();
        let mut all: Vec<u128> = Vec::new();
        while !a.is_done() && all.len() < 100000 {
            let t = std::time::Instant::now();
            a.update(&mut g, false, &mut true);
            all.push(t.elapsed().as_micros());
        }
        all.sort();
        println!("worked out{} in {} frames, {} us each, half of them under {}, one in a hundred over {}, at most {}; {} listed in {} patches", pass, all.len(), all.iter().sum::<u128>() / all.len() as u128, all[all.len() / 2], all[all.len() * 99 / 100], all[all.len() - 1], a.list.len(), a.patches.len());
    }
    let t = std::time::Instant::now();
    for _i in 0..1000 {
        a.update(&mut g, false, &mut true);
    }
    println!("then {} us a frame", t.elapsed().as_micros() / 1000);
    let mut by: Vec<(usize, i32, i32)> = Vec::new();
    for f in a.list.iter().filter(|f| f.kind == CAR) {
        let k = ((f.at[0] / 8000.0).floor() as i32, (f.at[1] / 8000.0).floor() as i32);
        match by.iter_mut().find(|b| (b.1, b.2) == k) {
            Some(b) => b.0 += 1,
            None => by.push((1, k.0, k.1)),
        }
    }
    by.sort();
    println!("eye {:.0} {:.0}", g.cam.x, g.cam.y);
    for b in by.iter().rev().take(6) {
        println!("{} cars round {} {}", b.0, b.1 * 8000 + 4000, b.2 * 8000 + 4000);
    }
    for f in a.list.iter().filter(|f| f.kind != CAR && f.kind != BIKE) {
        println!("kind {} at {:.0} {:.0} {:.0}", f.kind, f.at[0], f.at[1], f.at[2]);
    }
}
