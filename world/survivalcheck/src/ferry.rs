// ferry - the ferry to the largest islet (docs/design/landmarks.md, "The ferry") on two seeds: where she lies, walking aboard, the wheel from
// the ramp and the walkway, and a crossing each way with no more than a driver's keys, to walk off up the far ramp.

use fang::host::{Input, KEY_DOWN, KEY_F, KEY_LEFT, KEY_RIGHT, KEY_UP};
use fang::math::{atan2, PI};
use worldgen::organic_rng::js_atan2;
use worldgen::places::{Spot, FERRY, FERRY_ISLE, FISHERS, PORT};
use worldlib::boatmodel::{hull, FERRY as BOAT_FERRY};
use worldlib::boats::{self, grounding, hull_point, AT_FERRY, AT_QUAY, FERRY_BERTH_A, FERRY_BERTH_O, FERRY_SPEED};
use worldlib::game::{Game, SEEDS};
use worldlib::obstacle::{Obstacle, KIND_BOAT};
use worldlib::parkedcars::CAR_GAP;

use crate::harness::{frame, survival_mut, Check};

const STEP: f32 = 0.14; // a long frame: a crossing is eight minutes (the water's own steps stay 0.02)

fn keys(k: u64, dt: f32) -> Input {
    let mut i = Input::idle(dt);
    i.keys = k;
    i
}

fn tick(g: &mut Game, k: u64) {
    survival_mut(g).foes.list.clear();
    frame(g, &keys(k, 0.05));
}

fn put(g: &mut Game, p: (f64, f64)) -> bool {
    let went = g.teleport(p.0, p.1, -PI / 2.0);
    tick(g, 0);
    tick(g, 0);
    went
}

fn left(g: &Game, p: (f64, f64)) -> f64 {
    ((p.0 - g.ch.x) * (p.0 - g.ch.x) + (p.1 - g.ch.y) * (p.1 - g.ch.y)).sqrt()
}

// Walks towards a place for at most so many frames; whether one swam on the way.
fn walk(g: &mut Game, p: (f64, f64), most: i32) -> bool {
    let mut swam = false;
    for _ in 0..most {
        let (dx, dy) = (p.0 - g.ch.x, p.1 - g.ch.y);
        if dx * dx + dy * dy < 14.0 * 14.0 {
            break;
        }
        g.boom.yaw = atan2(-(dx as f32), -(dy as f32));
        tick(g, KEY_UP);
        swam = swam || g.ch.swimming;
    }
    swam
}

fn ferry_pose(g: &Game) -> Option<(f64, f64, f64)> {
    let b = g.boats.as_ref()?;
    if let Some(d) = &b.driven {
        if d.kind == BOAT_FERRY {
            return Some((d.state.x, d.state.y, d.state.angle));
        }
    }
    b.lying().iter().find(|b| b.kind == BOAT_FERRY).map(|b| (b.x, b.y, b.angle))
}

// A voyage with the wheel and the throttle only: through the points in turn, then on to the last until she stops against it. The seconds it
// took, and the fastest she went.
fn sail(g: &mut Game, way: &[(f64, f64)], limit: f64) -> (f64, f64, bool) {
    let mut at = 0;
    let (mut t, mut fastest, mut still) = (0.0f64, 0.0f64, 0.0f64);
    while t < limit {
        let fleet = match g.boats.as_mut() {
            Some(f) => f,
            None => return (t, fastest, false),
        };
        let s = match &fleet.driven {
            Some(d) => d.state,
            None => return (t, fastest, false),
        };
        let to = way[at];
        let d = ((to.0 - s.x) * (to.0 - s.x) + (to.1 - s.y) * (to.1 - s.y)).sqrt();
        let last = at + 1 == way.len();
        if !last && d < 900.0 {
            at += 1;
            continue;
        }
        fastest = fastest.max(s.speed());
        still = if last && d < 1000.0 && s.speed() < 3.0 { still + STEP as f64 } else { 0.0 };
        if still > 3.0 {
            return (t, fastest, true);
        }
        let mut turn = js_atan2(to.1 - s.y, to.0 - s.x) - s.angle;
        while turn > 3.141592653589793 {
            turn -= 6.283185307179586;
        }
        while turn < -3.141592653589793 {
            turn += 6.283185307179586;
        }
        // hard over only when far off the line; a wide turn is begun slowly
        let mut k = 0;
        if turn > 0.06 {
            k |= KEY_RIGHT;
        } else if turn < -0.06 {
            k |= KEY_LEFT;
        }
        // ease her in: the last stretch at a walking pace
        let most = if last { (d * 0.12).max(30.0).min(FERRY_SPEED) } else { FERRY_SPEED };
        if s.speed() < most {
            k |= KEY_UP;
        }
        fleet.step(&mut g.world, &keys(k, STEP), 0.0, t);
        t += STEP as f64;
    }
    (t, fastest, false)
}

// Astern from a ramp until there is room to turn.
fn back_out(g: &mut Game, from: &Spot) -> bool {
    let mut t = 0.0;
    while t < 60.0 {
        let fleet = match g.boats.as_mut() {
            Some(f) => f,
            None => return false,
        };
        fleet.step(&mut g.world, &keys(KEY_DOWN, STEP), 0.0, t);
        t += STEP as f64;
        if let Some(d) = &fleet.driven {
            if from.of(d.state.x, d.state.y).0 > 3000.0 {
                return true;
            }
        }
    }
    false
}

fn press_f(g: &mut Game) {
    tick(g, KEY_F);
    tick(g, 0);
}

// Aboard at the wheel already: out, across, F, down the far ramp's way and up it.
fn crossing(c: &mut Check, g: &mut Game, from: &Spot, to: &Spot, name: &str) {
    let out = back_out(g, from);
    // the far ramp is taken head on, on the side of it that leaves her clear of the walkway, as at her own berth
    let way = [from.at(5000.0, 0.0), to.at(5000.0, 40.0), to.at(2900.0, 40.0), to.at(900.0, 40.0)];
    let (secs, fastest, arrived) = sail(g, &way, 900.0);
    let p = ferry_pose(g).unwrap_or((0.0, 0.0, 0.0));
    let bow = hull_point(p.0, p.1, p.2, hull(BOAT_FERRY).bow as f64, 0.0);
    let (a, o) = to.of(bow.0, bow.1);
    let dry = grounding(&g.world, BOAT_FERRY, p.0, p.1, p.2);
    c.line(out && arrived && a < 1420.0 && a > 1250.0 && o.abs() < 200.0 && dry == 0.0, &format!("{}: across in {:.0} s at up to {:.0}, stopped with her bow at {:.0} {:.0} of the ramp", name, secs, fastest, a, o));
    c.line(fastest > 0.9 * FERRY_SPEED && fastest < 1.05 * FERRY_SPEED && secs > 280.0 && secs < 800.0, &format!("{}: a slow crossing, not a tedious one", name));
    press_f(g);
    let on = !g.boating() && !g.ch.swimming && g.ch.z > to.z - 4.0;
    c.line(on, &format!("{}: F lets one off, at {:.0} {:.0} of the landing, height {:.0}", name, to.of(g.ch.x, g.ch.y).0, to.of(g.ch.x, g.ch.y).1, g.ch.z));
    // off over the bow's ramp and up the landing
    let ahead = hull_point(p.0, p.1, p.2, 200.0, 20.0);
    let mut swam = walk(g, ahead, 300);
    swam = walk(g, to.at(1100.0, 80.0), 300) || swam;
    swam = walk(g, to.at(-200.0, 0.0), 900) || swam;
    c.line(!swam && left(g, to.at(-200.0, 0.0)) < 40.0 && g.ch.z > to.z - 4.0, &format!("{}: and walks up the ramp, dry ({:.0} short)", name, left(g, to.at(-200.0, 0.0))));
}

// At a landing: the two cars still wait, and a way 130 wide is free from the gate to the ramp's end.
fn landing(c: &mut Check, g: &mut Game, q: &Spot, name: &str) {
    put(g, q.at(-300.0, 60.0));
    for _ in 0..30 {
        tick(g, 0);
    }
    let mut waiting = 0;
    for (a, o) in [(-520.0, -118.0), (-250.0, -112.0)] {
        let w = q.at(a, o);
        if let Some(car) = g.cars.as_ref().and_then(|cars| cars.nearest(w.0, w.1)) {
            waiting += ((car.0 - w.0).abs() < 20.0 && (car.1 - w.1).abs() < 20.0) as i32;
        }
    }
    let mut blocked = 0;
    let mut near: Vec<Obstacle> = Vec::new();
    let mut a = -780.0;
    while a < 1260.0 {
        let w = q.at(a, 164.0);
        g.world.obstacles_near(w.0, w.1, 80.0, &mut near);
        for t in near.iter().filter(|t| t.kind != KIND_BOAT && t.top > q.z + 6.0 && t.z0 < q.z + 60.0) {
            let (mut x, mut y) = w;
            blocked += t.push_out(&mut x, &mut y, 65.0) as i32;
        }
        a += 40.0;
    }
    let mut crowding = 0;
    let mut list = Vec::new();
    for (a, o) in [(-520.0, -118.0), (-250.0, -112.0)] {
        let w = q.at(a, o);
        for k in 0..9 {
            let (cx, cy) = ((w.0 / 1000.0).floor() as i32 + k % 3 - 1, (w.1 / 1000.0).floor() as i32 + k / 3 - 1);
            if let Some(cars) = g.cars.as_ref() {
                cars.standing(cx, cy, &mut list);
            }
            for car in list.iter() {
                let d = ((car.state.x - w.0) * (car.state.x - w.0) + (car.state.y - w.1) * (car.state.y - w.1)).sqrt();
                crowding += (d > 20.0 && d < CAR_GAP) as i32;
            }
        }
    }
    c.line(waiting == 2 && blocked == 0 && crowding == 0, &format!("{}: {} cars wait, {} crowd them, the way to the ramp's end is free ({} in it)", name, waiting, crowding, blocked));
}

// The island of a seed in survival, and the frames of its two landings.
fn open(c: &mut Check, idx: usize) -> Option<(Game, Spot, Spot)> {
    let mut g = Game::with_options(6, true, true, true);
    g.world.set_seed(SEEDS[idx], idx);
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_sea(true);
    g.set_roads(true);
    g.enable_survival();
    g.enable_cars();
    survival_mut(&mut g).director.on = false;
    tick(&mut g, 0);
    let name = SEEDS[idx];
    let places = match g.world.cache.laid(&g.world.seed) {
        Some(n) => n.places.clone(),
        None => {
            c.line(false, "the island has places");
            return None;
        }
    };
    match (places.quay(FERRY), places.quay(FERRY_ISLE)) {
        (Some(a), Some(b)) => Some((g, a.at, b.at)),
        _ => {
            c.line(false, &format!("{}: there are two landings", name));
            None
        }
    }
}

fn seed(c: &mut Check, idx: usize) {
    let (mut g, q, far) = match open(c, idx) {
        Some(o) => o,
        None => return,
    };
    let name = SEEDS[idx];
    landing(c, &mut g, &far, name);
    landing(c, &mut g, &q, name);
    // she lies at her berth, afloat and clear of everything
    let went = put(&mut g, q.at(700.0, 0.0));
    for _ in 0..30 {
        tick(&mut g, 0);
    }
    let lies = ferry_pose(&g);
    let p = lies.unwrap_or((0.0, 0.0, 0.0));
    let bow = hull_point(p.0, p.1, p.2, hull(BOAT_FERRY).bow as f64, 0.0);
    let (a, o) = q.of(bow.0, bow.1);
    let berths = g.boats.as_ref().map(|b| b.berths.iter().filter(|b| b.what == AT_FERRY).count()).unwrap_or(0);
    c.line(went && lies.is_some() && berths == 1 && (a - FERRY_BERTH_A).abs() < 2.0 && (o - FERRY_BERTH_O).abs() < 2.0, &format!("{}: one ferry, her bow at {:.0} {:.0} of the main island's ramp", name, a, o));
    let mut near: Vec<Obstacle> = Vec::new();
    g.world.obstacles_near(p.0, p.1, 420.0, &mut near);
    let mut touching = 0;
    for t in near.iter().filter(|t| t.kind != KIND_BOAT && t.top > -(hull(BOAT_FERRY).draught as f64)) {
        let (mut x, mut y) = (t.x, t.y);
        let mut hit = false;
        for b in boats::boxes(&g.boats.as_ref().map(|b| b.lying()).unwrap_or(Vec::new()).into_iter().find(|b| b.kind == BOAT_FERRY).unwrap()).iter().take(1) {
            hit = hit || b.push_out(&mut x, &mut y, t.hv.min(t.hu));
        }
        touching += hit as i32;
    }
    c.line(grounding(&g.world, BOAT_FERRY, p.0, p.1, p.2) == 0.0 && touching == 0, &format!("{}: afloat there, nothing in her hull ({} things)", name, touching));
    // aboard on foot: from the ramp over her ramp on to the deck, into the wheelhouse by its door, and not over the rails
    let went = put(&mut g, q.at(1100.0, 180.0));
    let mid = hull_point(p.0, p.1, p.2, 150.0, 40.0);
    let swam = walk(&mut g, mid, 300);
    c.line(went && !swam && left(&g, mid) < 20.0 && (g.ch.z - hull(BOAT_FERRY).floor as f64).abs() < 3.0, &format!("{}: from the ramp on to her deck, at {:.0}", name, g.ch.z));
    let door = hull_point(p.0, p.1, p.2, 0.0, -20.0);
    let inside = hull_point(p.0, p.1, p.2, 0.0, -70.0);
    walk(&mut g, door, 200);
    walk(&mut g, inside, 100);
    c.line(left(&g, inside) < 16.0, &format!("{}: into the wheelhouse by its door ({:.0} short)", name, left(&g, inside)));
    walk(&mut g, door, 100);
    let over = hull_point(p.0, p.1, p.2, 160.0, 260.0);
    let back = hull_point(p.0, p.1, p.2, 160.0, 40.0);
    walk(&mut g, back, 200);
    let swam = walk(&mut g, over, 200);
    c.line(!swam && left(&g, over) > 140.0, &format!("{}: her rails hold one aboard ({:.0} short of the water beside)", name, left(&g, over)));
    // the wheel from the walkway and from the ramp
    let went = put(&mut g, q.at(1600.0, 430.0));
    let from_walk = g.boat_prompt();
    let went2 = put(&mut g, q.at(1270.0, 180.0));
    let from_ramp = g.boat_prompt();
    c.line(went && went2 && from_walk == Some("TAKE THE WHEEL") && from_ramp == Some("TAKE THE WHEEL"), &format!("{}: F TAKE THE WHEEL from the walkway and from the ramp ({:?}, {:?})", name, from_walk, from_ramp));
    press_f(&mut g);
    c.line(g.boating() && g.character_visible() && !g.ch.swimming, &format!("{}: F, and one is at the wheel", name));
    press_f(&mut g);
    let ashore = !g.boating() && !g.ch.swimming && g.ch.z > q.z - 4.0;
    c.line(ashore, &format!("{}: F again, and one is off at {:.0} {:.0}, height {:.0}", name, q.of(g.ch.x, g.ch.y).0, q.of(g.ch.x, g.ch.y).1, g.ch.z));
    press_f(&mut g);
    crossing(c, &mut g, &q, &far, &format!("{}: to the islet", name));
    // and home again, from where she was left
    press_f_at_wheel(&mut g);
    if g.boating() {
        crossing(c, &mut g, &far, &q, &format!("{}: home again", name));
    } else {
        c.line(false, &format!("{}: one gets back to the wheel from the ramp", name));
    }
}

// Back down the far ramp to where her wheel is in reach, and F.
fn press_f_at_wheel(g: &mut Game) {
    let p = match ferry_pose(g) {
        Some(p) => p,
        None => return,
    };
    let near = hull_point(p.0, p.1, p.2, 260.0, 20.0);
    walk(g, near, 900);
    press_f(g);
}

// The boats made fast at the port's pier and at the fishermen's jetty: afloat, clear of it, and one gets in from it and back on to it.
fn moored(c: &mut Check, g: &mut Game, name: &str) {
    let quays: Vec<(u8, Spot, f64, f64)> = match g.world.cache.laid(&g.world.seed) {
        Some(n) => n.places.quays.iter().filter(|q| q.kind == PORT || q.kind == FISHERS).map(|q| (q.kind, q.at, if q.kind == PORT { 2320.0 } else { 1250.0 }, if q.kind == PORT { 1480.0 } else { -40.0 })).collect(),
        None => Vec::new(),
    };
    for (kind, at, a, o) in quays {
        let what = if kind == PORT { "the port's pier" } else { "the jetty" };
        let went = put(g, at.at(a, o));
        for _ in 0..30 {
            tick(g, 0);
        }
        let (mut lie, mut well) = (0, 0);
        if let Some(b) = &g.boats {
            for (i, boat) in b.berthed() {
                if b.berths[i].what == AT_QUAY && at.of(boat.x, boat.y).0.abs() < 4000.0 && at.of(boat.x, boat.y).1.abs() < 4000.0 {
                    lie += 1;
                    well += (grounding(&g.world, boat.kind, boat.x, boat.y, boat.angle) == 0.0) as i32;
                }
            }
        }
        let prompt = g.boat_prompt();
        press_f(g);
        let in_it = g.boating();
        for _ in 0..40 {
            tick(g, KEY_UP);
        }
        let gone = g.boats.as_ref().and_then(|b| b.driven.as_ref().map(|d| at.of(d.state.x, d.state.y).0 - a)).unwrap_or(0.0);
        for _ in 0..200 {
            tick(g, 0);
        }
        press_f(g);
        let dry = !g.boating() && !g.ch.swimming && g.ch.z > at.z - 4.0;
        c.line(went && lie == (if kind == PORT { 1 } else { 2 }) && well == lie && prompt == Some("DRIVE BOAT") && in_it && gone > 60.0 && dry, &format!("{}: {} boats made fast at {}, {} afloat; F from it ({:?}), {:.0} along it, and back on it (dry: {})", name, lie, what, well, prompt, gone, dry));
    }
}

pub fn run(c: &mut Check) {
    for idx in 0..2 {
        seed(c, idx);
    }
    for idx in 0..SEEDS.len() {
        if let Some((mut g, _, _)) = open(c, idx) {
            moored(c, &mut g, SEEDS[idx]);
        }
    }
    // the landings alone on the other seeds
    for idx in 2..SEEDS.len() {
        if let Some((mut g, q, far)) = open(c, idx) {
            landing(c, &mut g, &q, SEEDS[idx]);
            landing(c, &mut g, &far, SEEDS[idx]);
        }
    }
}
