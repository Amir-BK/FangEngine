// testmap - the Test Map (worldlib's testmap.rs): every item, car, bicycle, boat and aircraft is there, can be reached, and is there again in the life
// after a death; nobody lives on the island and nobody comes, by day or by night, but who is called.

use fang::host::{KEY_RESTART, KEY_UP};
use fang::math::atan2;
use survival::item::{self, ItemId};
use survival::mode::ARCADE;
use worldgen::island;
use worldlib::bikemodel;
use worldlib::bikes::Bike;
use worldlib::boatmodel;
use worldlib::carbody::BODY_AMBULANCE;
use worldlib::cars::Car;
use worldlib::game::Game;
use worldlib::testmap::{self, CARS};

use crate::harness::{input, survival, survival_mut, Check};

// As worldvk starts it.
fn start() -> (Game, usize) {
    let mut g = Game::with_options(8, true, true, true);
    g.set_island(island::radius_from_km(testmap::KM));
    g.world.set_rich(true);
    g.enable_houses();
    g.enable_cars();
    g.set_sea(true);
    g.set_roads(true);
    g.mode = ARCADE;
    g.arms_on = true;
    g.newcomers = true;
    let begun = g.begin_test_map();
    g.enable_survival();
    g.enable_bikes();
    let missing = g.lay_test_map();
    (g, if begun { missing } else { usize::MAX })
}

fn run_on(g: &mut Game, frames: u32, keys: u64, dt: f32) {
    let mut i = input(keys, 0);
    i.dt = dt;
    for _ in 0..frames {
        g.update(&i);
        g.update_horde(&i);
    }
}

// What is wrong with the yard as it stands (empty: nothing).
fn wrong(g: &Game) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let yard = match g.yard {
        Some(y) => y,
        None => return vec!["no yard".to_string()],
    };
    let near = |x: f64, y: f64| -> bool { (x - yard.x).abs() < 2000.0 && (y - yard.y).abs() < 2000.0 };
    let ground = &survival(g).loot.ground;
    for id in 0..item::COUNT {
        let n = ground.iter().filter(|t| t.stack.item == id as ItemId && t.stack.count == item::def(id as ItemId).stack && near(t.x, t.y)).count();
        if n != 1 {
            out.push(format!("{} of {}", n, item::def(id as ItemId).name));
        }
    }
    for i in 0..ground.len() {
        for k in 0..i {
            if (ground[i].x - ground[k].x).abs() < 40.0 && (ground[i].y - ground[k].y).abs() < 40.0 {
                out.push(format!("{} on {}", item::def(ground[i].stack.item).name, item::def(ground[k].stack.item).name));
            }
        }
    }
    let (ccx, ccy) = ((yard.x / 1000.0).floor() as i32, (yard.y / 1000.0).floor() as i32);
    let mut cars: Vec<Car> = Vec::new();
    let mut bikes: Vec<Bike> = Vec::new();
    for cy in (ccy - 3)..(ccy + 4) {
        for cx in (ccx - 3)..(ccx + 4) {
            let (mut c, mut b): (Vec<Car>, Vec<Bike>) = (Vec::new(), Vec::new());
            if let Some(all) = &g.cars {
                all.standing(cx, cy, &mut c);
            }
            if let Some(all) = &g.bikes {
                all.standing(cx, cy, &mut b);
            }
            cars.append(&mut c);
            bikes.append(&mut b);
        }
    }
    // (every shape there is, so that a new one is missed here)
    for look in 0..(BODY_AMBULANCE + 1) {
        let style = CARS.iter().find(|c| c.1 == look).map(|c| c.0);
        let n = cars.iter().filter(|c| c.look == look && Some(c.style) == style && near(c.state.x, c.state.y)).count();
        if n != 1 {
            out.push(format!("{} of car {}", n, look));
        }
    }
    for kind in 0..bikemodel::KINDS {
        if bikes.iter().filter(|b| b.kind as usize == kind && near(b.x, b.y)).count() != 1 {
            out.push(format!("no bicycle {}", kind));
        }
    }
    let far = 30000.0; // 940 m: the ferry needs deep water before her, and the nearest is on the other shore
    let boats = g.boats.as_ref().map(|b| b.lying()).unwrap_or(Vec::new());
    for kind in 0..boatmodel::KINDS {
        if !boats.iter().any(|b| b.kind as usize == kind && ((b.x - yard.x) * (b.x - yard.x) + (b.y - yard.y) * (b.y - yard.y)).sqrt() < far) {
            out.push(format!("no boat {}", kind));
        }
    }
    match &g.flight {
        Some(f) if f.placed && !f.crashed() && !f.aboard && f.home.map_or(false, |h| h.cx == yard.field.cx && h.cy == yard.field.cy) => {}
        _ => out.push("no aircraft".to_string()),
    }
    out
}

// Takes each boat out for a while: how many get away from where they lie.
fn sail(g: &mut Game) -> usize {
    let mut away = 0;
    for kind in 0..boatmodel::KINDS {
        let boat = match g.boats.as_ref().and_then(|b| b.lying().into_iter().find(|b| b.kind as usize == kind)) {
            Some(b) => b,
            None => continue,
        };
        g.world.stream((boat.x / 1000.0).floor() as i32, (boat.y / 1000.0).floor() as i32, 2, 0);
        let cam = (g.cam.x, g.cam.y, g.cam.alt);
        if let Some(b) = g.boats.as_mut() {
            if let Some((_, i)) = b.in_reach(boat.x, boat.y) {
                b.board(&mut g.world, i, 0.0, cam);
            }
        }
        run_on(g, 600, fang::host::KEY_DOWN, 1.0 / 30.0);
        if let Some(d) = g.boats.as_ref().and_then(|b| b.driven) {
            let far = ((d.state.x - boat.x) * (d.state.x - boat.x) + (d.state.y - boat.y) * (d.state.y - boat.y)).sqrt();
            if d.kind as usize == kind && far > 200.0 {
                away += 1;
            }
        }
        if let Some(b) = g.boats.as_mut() {
            b.abandon(&mut g.world);
        }
    }
    away
}

pub fn run(c: &mut Check) {
    let (mut g, missing) = start();
    c.line(missing == 0, &format!("the test map has a place for everything ({} without)", missing));
    let at = g.at();
    let yard_ok = g.yard.map_or(false, |y| (y.x - at.0).abs() < 1.0 && (y.y - at.1).abs() < 1.0);
    c.line(yard_ok, "the player begins in its yard");
    run_on(&mut g, 60, 0, 1.0 / 30.0);
    let w = wrong(&g);
    c.line(w.is_empty(), &format!("every item, car, bicycle, boat and aircraft is there once{}", w.iter().map(|s| format!(", {}", s)).collect::<String>()));

    // to the boats, each from the yard, where the ground round them is not loaded
    let yard_at = g.start_place();
    let mut small = g.teleport_boat();
    // (it leads to the beach near her: on through the shallows, straight to her)
    let at = g.at();
    let row = g.boats.as_ref().unwrap().lying().into_iter().find(|b| (b.x - at.0).abs() < 700.0 && (b.y - at.1).abs() < 700.0);
    if let Some(b) = row {
        small = small && g.teleport(at.0, at.1, atan2((at.0 - b.x) as f32, (at.1 - b.y) as f32));
    }
    let mut steps = 0;
    while small && steps < 300 && g.boat_in_reach().is_none() {
        run_on(&mut g, 1, KEY_UP, 1.0 / 30.0);
        steps += 1;
    }
    small = small && g.boat_in_reach().map_or(false, |b| g.boats.as_ref().unwrap().kind_of(b.1) != boatmodel::FERRY);
    let _ = g.teleport(yard_at.0, yard_at.1, 0.0);
    run_on(&mut g, 30, 0, 1.0 / 30.0);
    let large = g.teleport_ferry() && g.boat_in_reach().map_or(false, |b| g.boats.as_ref().unwrap().kind_of(b.1) == boatmodel::FERRY);
    let _ = g.teleport(yard_at.0, yard_at.1, 0.0);
    run_on(&mut g, 30, 0, 1.0 / 30.0);
    c.line(small && large, &format!("tp boat leads to the beach by a boat, a short wade from it, and tp boat ferry to within reach of her ({} {})", small, large));

    // out of the yard at the wheel
    let car = g.cars.as_ref().and_then(|c| c.nearest(g.ch.x, g.ch.y)).unwrap_or((0.0, 0.0));
    let _ = g.teleport(car.0, car.1, 0.0);
    run_on(&mut g, 1, 0, 1.0 / 30.0);
    run_on(&mut g, 1, fang::host::KEY_F, 1.0 / 30.0);
    let from = g.cars.as_ref().and_then(|c| c.driven).map(|d| (d.state.x, d.state.y));
    run_on(&mut g, 60, KEY_UP, 1.0 / 30.0);
    let to = g.cars.as_ref().and_then(|c| c.driven).map(|d| (d.state.x, d.state.y));
    let gone = match (from, to) {
        (Some(a), Some(b)) => ((a.0 - b.0) * (a.0 - b.0) + (a.1 - b.1) * (a.1 - b.1)).sqrt(),
        _ => 0.0,
    };
    c.line(gone > 300.0, "one gets into a car with F and drives it out of the row");

    // (out of the car: its keys are the boats' too)
    let _ = g.teleport(0.0, 0.0, 0.0);
    c.line(sail(&mut g) == boatmodel::KINDS, "each boat puts to sea");

    // in the town over a night: nobody
    let _ = g.teleport(0.0, 0.0, 0.0);
    let mut seen = 0;
    survival_mut(&mut g).set_clock(Some("18:00".to_string()), Some("4".to_string()));
    for _ in 0..240 {
        run_on(&mut g, 10, 0, 0.1);
        let s = survival_mut(&mut g);
        s.needs = survival::needs::Needs::new();
        seen += s.foes.list.len();
    }
    let lived = survival(&g).night.lived;
    c.line(seen == 0 && lived == 1, &format!("nobody in the town, by day or over a night ({} seen, {} nights)", seen, lived));
    let said = survival_mut(&mut g).command("horde", "").unwrap_or(String::new());
    let (x, y) = (g.ch.x, g.ch.y);
    c.line(said.starts_with("not on the test map"), "a horde does not come when called");

    // some do for `zombies`, and a death gives all of it back
    if let Some(s) = g.survival.as_mut() {
        s.foes_hunters(&g.world, x, y, 0.0, 6);
        s.loot.ground.clear();
        s.dead = true;
        s.dead_for = 60.0;
    }
    let called = survival(&g).foes.list.len();
    run_on(&mut g, 1, 0, 1.0 / 30.0);
    run_on(&mut g, 1, KEY_RESTART, 1.0 / 30.0);
    run_on(&mut g, 60, 0, 1.0 / 30.0);
    let at = g.at();
    let back = g.yard.map_or(false, |y| (y.x - at.0).abs() < 1.0 && (y.y - at.1).abs() < 1.0);
    let w = wrong(&g);
    c.line(called == 6 && !survival(&g).dead && back && survival(&g).foes.list.is_empty() && w.is_empty(), &format!("after a death the player is in the yard, and all is there again{}", w.iter().map(|s| format!(", {}", s)).collect::<String>()));
}
