// What was left somewhere goes back to its place in the game for one (worldlib's homing.rs; docs/design/vehicles.md, "Back again, and never
// stranded"): a car, a bicycle, a boat and the aircraft, never where the player could see it; and on the large islet there is always a way off.

use worldgen::island::{self, ISLETS, ISLET_AIR};
use worldgen::places;
use worldlib::afar::Afar;
use worldlib::boatmodel::{FERRY, MOTOR};
use worldlib::boats::{self, AT_FERRY, AT_QUAY, MOORED};
use worldlib::cars::Cars;
use worldlib::fleet::BOAT;
use worldlib::flight::{self, GU};
use worldlib::game::Game;
use worldlib::homing::{AFTER, CLEAR, CLEAR_LARGE};

use super::{input, Report};

const FAR: f64 = 40000.0; // game units it is taken: 1.2 km

fn chunk(v: f64) -> i32 {
    (v / 1000.0).floor() as i32
}

fn gap(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0) * (a.0 - b.0) + (a.1 - b.1) * (a.1 - b.1)).sqrt()
}

// Somebody stands a while where neither place can be seen, or beside one of them.
struct Wait {
    from: (f64, f64),
    to: (f64, f64),
}

impl Wait {
    fn away(&self, clear: f64) -> (f64, f64) {
        (self.from.0 - clear - 100.0, self.from.1 - clear - 100.0)
    }
}

fn check_car(rep: &mut Report) {
    let mut g = Game::with_options(8, true, true, false);
    g.world.radius = 8;
    g.enable_cars();
    let door = match Cars::nearest_door(&mut g.world, 0.0, 0.0, 8) {
        Some(d) => d,
        None => return rep.check("h.car", false, "there is a parked car", "none"),
    };
    let (cx, cy) = (chunk(door.0), chunk(door.1));
    g.world.stream(cx, cy, 3, 0);
    let mut c = match g.cars.take() {
        Some(c) => c,
        None => return,
    };
    let see = |c: &mut Cars, g: &mut Game, cx: i32, cy: i32| {
        for _i in 0..300 {
            c.stream(&mut g.world, cx, cy);
        }
    };
    see(&mut c, &mut g, cx, cy);
    let at_door = [door.0, door.1, g.world.footing(door.0, door.1)];
    let (_, i, k) = match c.in_reach(&g.world, at_door) {
        Some(r) => r,
        None => return rep.check("h.car", false, "a parked car is in reach of its door", "not"),
    };
    let from = c.nearest(door.0, door.1).unwrap_or((0.0, 0.0));
    c.board(&mut g.world, i, k, 0.0, (door.0, door.1, 100.0));
    let empty = c.in_reach(&g.world, at_door).is_none();
    let to = (from.0 + FAR, from.1);
    if let Some(d) = c.driven.as_mut() {
        d.state.x = to.0;
        d.state.y = to.1;
    }
    c.abandon(&mut g.world);
    let w = Wait { from: from, to: to };
    let stands = |c: &mut Cars, g: &mut Game| {
        see(c, g, cx, cy);
        c.in_reach(&g.world, at_door).is_some()
    };
    let p = w.away(CLEAR);
    c.go_home(&mut g.world, AFTER as f32 - 1.0, p.0, p.1);
    let early = stands(&mut c, &mut g);
    c.go_home(&mut g.world, 2.0, w.from.0 + 0.5 * CLEAR, w.from.1);
    let watched = stands(&mut c, &mut g);
    c.go_home(&mut g.world, 2.0, w.to.0, w.to.1 + 0.5 * CLEAR);
    let watched = watched || stands(&mut c, &mut g);
    c.go_home(&mut g.world, 2.0, p.0, p.1);
    let back = stands(&mut c, &mut g);
    // and it can be taken again: a second one is not left behind
    let again = match c.in_reach(&g.world, at_door) {
        Some((_, i, k)) => {
            c.board(&mut g.world, i, k, 0.0, (door.0, door.1, 100.0));
            c.in_reach(&g.world, at_door).is_none()
        }
        None => false,
    };
    rep.check("h.car", empty && !early && !watched && back && again, "a car goes back half an hour after it was left, seen by nobody, and once", &format!("taken {}, early {}, watched {}, back {}, taken again {}", empty, early, watched, back, again));
}

fn check_bike(rep: &mut Report) {
    let mut g = Game::with_options(8, true, true, false);
    g.world.radius = 8;
    g.enable_cars();
    g.enable_bikes();
    let mut found = None;
    let mut all = Vec::new();
    'look: for ring in 0..12i32 {
        for cy in -ring..(ring + 1) {
            for cx in -ring..(ring + 1) {
                if cx.abs().max(cy.abs()) == ring {
                    g.world.stream(cx, cy, 3, 0);
                    worldlib::bikes::bikes_in(&mut g.world, cx, cy, &mut all);
                    if let Some(p) = all.first() {
                        found = Some((p.x, p.y));
                        break 'look;
                    }
                }
            }
        }
    }
    let (from, mut b) = match (found, g.bikes.take()) {
        (Some(f), Some(b)) => (f, b),
        _ => return rep.check("h.bike", false, "there is a bicycle", "none"),
    };
    let (cx, cy) = (chunk(from.0), chunk(from.1));
    for _i in 0..300 {
        b.stream(&mut g.world, cx, cy);
    }
    let feet = [from.0, from.1, g.world.footing(from.0, from.1)];
    let (_, i, k) = match b.in_reach(&g.world, feet) {
        Some(r) => r,
        None => return rep.check("h.bike", false, "a bicycle is in reach", "not"),
    };
    b.board(&mut g.world, i, k, 0.0, (from.0, from.1, 100.0));
    let empty = b.in_reach(&g.world, feet).is_none();
    let to = (from.0 + FAR, from.1);
    if let Some(r) = b.ridden.as_mut() {
        r.state.x = to.0;
        r.state.y = to.1;
    }
    b.abandon(&mut g.world, true);
    let p = Wait { from: from, to: to }.away(CLEAR);
    b.go_home(&mut g.world, AFTER as f32 - 1.0, p.0, p.1);
    let early = b.in_reach(&g.world, feet).is_some();
    b.go_home(&mut g.world, 2.0, from.0, from.1);
    let watched = b.in_reach(&g.world, feet).is_some();
    b.go_home(&mut g.world, 2.0, p.0, p.1);
    let back = b.in_reach(&g.world, feet).is_some();
    rep.check("h.bike", empty && !early && !watched && back, "so does a bicycle", &format!("taken {}, early {}, watched {}, back {}", empty, early, watched, back));
}

fn island() -> Game {
    let mut g = Game::with_options(8, true, true, false);
    g.world.radius = 3;
    g.set_island(island::DEFAULT_RADIUS);
    g
}

fn check_boats(rep: &mut Report) {
    let mut g = Game::with_options(8, true, true, false);
    g.world.radius = 3;
    g.enable_shared();
    let mut b = boats::Boats::new();
    let berths = boats::survey(&g.world, (0.0, 0.0));
    let at = |what: u8, of: u32| berths.iter().find(|t| t.what == what && t.of == of).map(|t| (t.x, t.y));
    let isle = MOORED.iter().position(|m| m.0 == places::FERRY_ISLE).unwrap_or(99);
    let (dock, jetty) = match (berths.iter().find(|t| t.what == AT_FERRY).map(|t| (t.x, t.y)), at(AT_QUAY, isle as u32)) {
        (Some(d), Some(j)) => (d, j),
        (d, j) => return rep.check("h.isle", false, "there is a ferry's landing and a place for a boat on the isle", &format!("{} {}", d.is_some(), j.is_some())),
    };
    // a boat at the isle's landing, in water, and the ferry seen from far off
    g.world.stream(chunk(jetty.0), chunk(jetty.1), 3, 0);
    for _i in 0..40 {
        b.stream(&mut g.world, chunk(jetty.0), chunk(jetty.1));
    }
    let there = b.lying().into_iter().find(|x| x.kind == MOTOR && gap((x.x, x.y), jetty) < 300.0);
    let afloat = there.map_or(0.0, |x| g.world.water(x.x, x.y) - g.world.footing(x.x, x.y));
    // from the pier one gets in
    let mut near = false;
    if let Some(x) = there {
        for k in 0..32 {
            let a = k as f64 * 0.19635;
            let (px, py) = (x.x + 90.0 * a.cos(), x.y + 90.0 * a.sin());
            near = near || (g.world.footing(px, py) > g.world.water(px, py) && b.in_reach(px, py).is_some());
        }
    }
    rep.check("h.isle", there.is_some() && afloat > 40.0 && near, "a motor boat lies made fast at the isle's landing, and one gets in from the pier", &format!("there {}, {:.0} units of water, from the pier {}", there.is_some(), afloat, near));
    let far = (chunk(dock.0) + 90, chunk(dock.1));
    g.world.stream(far.0, far.1, 3, 0);
    for _i in 0..40 {
        b.stream(&mut g.world, far.0, far.1);
    }
    let listed = b.lying().iter().any(|x| x.kind == FERRY);
    g.boats = Some(b);
    (g.cam.x, g.cam.y) = (far.0 as f64 * 1000.0, far.1 as f64 * 1000.0);
    (g.ccx, g.ccy) = far;
    let mut a = Afar::new();
    a.update(&mut g, false, &mut true);
    let seen = a.list.iter().filter(|f| f.kind == BOAT && f.looks[0] == FERRY && gap((f.at[0], f.at[1]), dock) < 2000.0).count() == 1;
    let mut b = match g.boats.take() {
        Some(b) => b,
        None => return,
    };
    rep.check("h.ferry", seen && listed, "the ferry lies at her landing for one who is 2.7 km off", &format!("drawn {}", seen));

    // taken to the isle and left there, she goes back
    g.world.stream(chunk(dock.0), chunk(dock.1), 3, 0);
    let home = match b.lying().into_iter().find(|x| x.kind == FERRY) {
        Some(f) => (f.x, f.y),
        None => return,
    };
    let i = match b.in_reach(home.0, home.1) {
        Some((_, i)) => i,
        None => return rep.check("h.boat", false, "the ferry is in reach", "not"),
    };
    b.board(&mut g.world, i, 0.0, (home.0, home.1, 300.0));
    if let Some(d) = b.driven.as_mut() {
        d.state.x = jetty.0;
        d.state.y = jetty.1;
    }
    b.abandon(&mut g.world);
    let is_home = |b: &boats::Boats| b.lying().iter().filter(|x| x.kind == FERRY).map(|x| gap((x.x, x.y), home) < 1.0).collect::<Vec<bool>>();
    let p = (home.0 + CLEAR_LARGE + 100.0, home.1 + CLEAR_LARGE + 100.0);
    b.go_home(&mut g.world, AFTER as f32 - 1.0, p.0, p.1);
    let early = is_home(&b);
    b.go_home(&mut g.world, 2.0, home.0 + 0.5 * CLEAR_LARGE, home.1);
    let watched = is_home(&b);
    b.go_home(&mut g.world, 2.0, p.0, p.1);
    let back = is_home(&b);
    rep.check("h.boat", early == vec![false] && watched == vec![false] && back == vec![true], "the ferry goes back to her landing in the same way, and there is one", &format!("home early {:?}, watched {:?}, then {:?}", early, watched, back));
}

fn wait(g: &mut Game, secs: f32, at: (f64, f64)) {
    let world = &mut g.world;
    if let Some(f) = g.flight.as_mut() {
        f.step_alone(world, secs, at.0, at.1);
    }
}

// Where the two aircraft are, [An-2, helicopter], game units.
fn aircraft(g: &Game) -> [(f64, f64); 2] {
    let mut out = [(0.0, 0.0); 2];
    if let Some(f) = &g.flight {
        for (rotor, p, o) in [(f.rotor, &f.plane, f.origin), (f.other.rotor, &f.other.plane, f.other.origin)] {
            out[rotor as usize] = ((o.0 + p.pos.x as f64) * GU, (o.1 + p.pos.z as f64) * GU);
        }
    }
    out
}

fn check_aircraft(rep: &mut Report) {
    let mut g = island();
    let mut isle = None;
    for i in 0..ISLETS {
        let e = island::islet(g.world.seed.sh, g.world.seed.island, i);
        if e.kind == ISLET_AIR {
            isle = Some(e);
        }
    }
    let e = match isle {
        Some(e) => e,
        None => return rep.check("h.fly", false, "there is a large islet", "none"),
    };
    let field = match g.world.airfield_near(e.x, e.y) {
        Some(a) => a,
        None => return rep.check("h.fly", false, "it has an airfield", "none"),
    };
    let spots = [flight::spot(&field, false), flight::spot(&field, true)];
    let at_isle = |g: &Game| {
        let a = aircraft(g);
        [gap(a[0], spots[0]) < GU, gap(a[1], spots[1]) < GU]
    };
    let shore = (e.x + e.r, e.y);
    // who comes over the sea and has never seen the airfield at home
    wait(&mut g, 1.1, shore);
    let first = at_isle(&g);
    rep.check("h.fly", first == [true, true], "who comes to the isle by boat finds both aircraft at its airfield", &format!("{:?}", first));

    // at home on the main land: they wait there, and are not fetched while one is far from the isle
    let mut g = island();
    g.teleport_airfield();
    for _i in 0..3 {
        g.update(&input(0));
    }
    let home = match g.flight.as_ref().and_then(|f| f.home) {
        Some(h) => [flight::spot(&h, false), flight::spot(&h, true)],
        None => return rep.check("h.back", false, "there is an airfield at home", "none"),
    };
    let at_home = |g: &Game| {
        let a = aircraft(g);
        [gap(a[0], home[0]) < GU, gap(a[1], home[1]) < GU]
    };
    let before = at_home(&g);
    let mid = (0.5 * (home[0].0 + e.x), 0.5 * (home[0].1 + e.y));
    wait(&mut g, 1.1, mid);
    let stay = at_home(&g);
    wait(&mut g, 1.1, shore);
    let over = at_isle(&g);
    // and with the player gone from there, home again
    wait(&mut g, 1.1, (home[0].0 + 2.0 * CLEAR_LARGE, home[0].1));
    let again = at_home(&g);
    rep.check("h.back", before == [true, true] && stay == [true, true] && over == [true, true] && again == [true, true], "those of the airfield at home go there too, and back when one has left", &format!("home {:?} {:?}, isle {:?}, home {:?}", before, stay, over, again));

    // flown to the isle and left there: it stays where it was left while one is about, the other one comes; half an hour later it is on its spot
    let left = (e.x, e.y);
    if let Some(f) = g.flight.as_mut() {
        if f.rotor {
            f.swap();
        }
        f.board();
        f.rebase_at(left.0, left.1);
        f.plane.pos.x = 0.0;
        f.plane.pos.z = 0.0;
        f.aboard = false;
        f.settled = true;
    }
    let was = aircraft(&g)[0];
    wait(&mut g, 1.1, (left.0 + 2000.0, left.1));
    let a = aircraft(&g);
    let kept = gap(a[0], was) < GU && at_isle(&g)[1];
    let p = (e.x + 3.0 * CLEAR_LARGE, e.y + 3.0 * CLEAR_LARGE);
    wait(&mut g, 10.0, p);
    let not_yet = gap(aircraft(&g)[0], was) < GU;
    wait(&mut g, AFTER as f32, p);
    let gone_home = at_home(&g);
    rep.check("h.left", kept && not_yet && gone_home == [true, true], "one that was flown somewhere stays there for half an hour, and then stands at home", &format!("stays {}, still {}, home {:?}", kept, not_yet, gone_home));
}

pub fn check(rep: &mut Report) {
    check_car(rep);
    check_bike(rep);
    check_boats(rep);
    check_aircraft(rep);
}

// How many triangles each kind has near and far (to choose what is drawn how far off).
pub fn sizes() {
    for look in 0..worldlib::carbody::LOOKS as u8 {
        println!("car {}: near {} far {}", look, worldlib::carbody::car_mesh(look, 0, false).colors.len(), worldlib::carbody::car_mesh(look, 0, true).colors.len());
    }
    for k in 0..worldlib::carmodel::ALL_STYLES as u8 {
        println!("plain car {}: {}", k, worldlib::carmodel::car_mesh(k, 0).colors.len());
    }
    for k in 0..3u8 {
        println!("boat {}: near {} far {}", k, worldlib::boatmodel::boat_mesh(k, 0, false).colors.len(), worldlib::boatmodel::boat_mesh(k, 0, true).colors.len());
    }
}
