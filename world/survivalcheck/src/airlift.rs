// airlift - Airlift (worldlib's airlift.rs): where the colonies are and that one can land at each; whole jobs flown with nothing but the keys (airpilot.rs), from the pad to another
// colony's yard, and one from a town; and what makes one fail: an empty tank, a crate let go too high, a wreck, the dead at the walls.
// TRACE=1 tells what goes on every ten seconds; DICE=n plays another run, with other jobs.

use fang::host::{KEY_FIRE, KEY_RESTART, KEY_THRUST, KEY_UP};
use survival::airlift::{self as rules, Kind};
use worldlib::airlift::Airlift;
use worldlib::airpilot::Pilot;
use worldlib::flight::GU;
use worldlib::game::Game;

use crate::harness::{input, Check};

const STEP: f32 = 1.0 / 30.0;

fn start() -> Game {
    let mut g = Game::with_options(16, true, true, true); // (480 m: the dead only walk where there is ground, and a siren falls 330 m off)
    g.world.radius = 15;
    g.world.set_detail(16);
    g.world.set_rich(true);
    g.enable_houses();
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.world.large = true;
    g.set_roads(true);
    g.enable_cars();
    let dice = std::env::var("DICE").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
    for _ in 0..dice + 1 {
        let _ = g.enable_airlift();
    }
    g
}

fn keys(g: &mut Game, frames: u32, keys: u64) {
    let mut i = input(keys, 0);
    i.dt = STEP;
    for _ in 0..frames {
        g.update(&i);
        g.update_horde(&i);
    }
}

fn air(g: &Game) -> &Airlift {
    g.airlift.as_ref().expect("a run")
}

fn stands(g: &Game) -> bool {
    g.flight.as_ref().map_or(false, |f| f.can_leave())
}

fn crashed(g: &Game) -> bool {
    g.flight.as_ref().map_or(true, |f| f.plane.crashed())
}

fn high(g: &Game) -> f64 {
    g.flight.as_ref().map_or(0.0, |f| f.plane.readouts().altitude_agl as f64)
}

// The pilot plays for at most so many seconds, until `done`. How long it took.
fn plays(g: &mut Game, most: f64, done: &dyn Fn(&Game) -> bool) -> f64 {
    let trace = std::env::var("TRACE").is_ok();
    if let Some(a) = g.airlift.as_mut() {
        a.pilot = Some(Pilot::new());
    }
    let mut n = 0;
    while (n as f64) * (STEP as f64) < most && !done(g) {
        keys(g, 1, 0);
        if trace && n % 300 == 0 {
            let a = air(g);
            let (x, y, z) = g.flight.as_ref().map_or((0.0, 0.0, 0.0), |f| f.pos_game());
            if let (Some(q), Some(w)) = (a.siege, g.swarm.as_ref()) {
                let c = a.colonies[q.0].at;
                let near = |r: f64| w.count(c[0] * GU, c[1] * GU, r * GU);
                println!("      siege {:?} half {:.0}, pressing {}, within 100 m {} 200 m {} 400 m {}, sirens {}, howling {:?} radius {} loaded {}", q, a.halves[q.0] / GU, w.pressing((0..q.0).filter(|k| a.halves[*k] > 0.0).count()), near(100.0), near(200.0), near(400.0), a.sirens, a.lures.iter().map(|l| (l.x / GU - c[0]).hypot(l.y / GU - c[1]) as i32).collect::<Vec<i32>>(), g.world.radius, (0..81).filter(|n| g.world.has((c[0] * GU / 1000.0).floor() as i32 + n % 9 - 4, (c[1] * GU / 1000.0).floor() as i32 + n / 9 - 4)).count());
            }
            println!("      {:4} s at {:.0} {:.0} {:.0} going {:.0} km/h, fuel {:.2}, here {:?}, job {:?}, hangs {}, done {}, spares {}, {} of the dead about \"{}\"", n / 30, x / GU, y / GU, z / GU, a.speed, a.fuel, a.here, a.job.map(|j| (j.kind as u8, j.to)), a.weight() > 0.0, a.done, a.spares, g.swarm.as_ref().map_or(0, |w| w.seen.len()), a.said);
        }
        n += 1;
    }
    if let Some(a) = g.airlift.as_mut() {
        a.pilot = None;
    }
    n as f64 * STEP as f64
}

fn full(g: &mut Game) {
    if let Some(a) = g.airlift.as_mut() {
        a.fuel = 1.0;
    }
}

pub fn run(c: &mut Check) {
    let mut g = start();
    if g.airlift.is_none() {
        c.line(false, "a run begins");
        return;
    }
    let a = air(&g);
    println!("      {} colonies, {} towns, {} homes of the dead", a.colonies.len(), a.towns.len(), g.swarm.as_ref().map_or(0, |w| w.homes.len()));
    for (i, k) in a.colonies.iter().enumerate() {
        println!("      {}: at {:.1} {:.1} km, stores {:.2}, fuel {:.2}{}", k.name, k.at[0] / 1000.0, k.at[1] / 1000.0, k.stores, k.fuel, if a.halves[i] > 0.0 { ", walled" } else { "" });
    }
    c.line(a.colonies.len() >= 5 && a.colonies.iter().filter(|k| k.walled).count() >= 2, "there are five colonies or more, and two of them walled");
    c.line(g.aboard() && stands(&g), "one sits in the helicopter, on the ground");
    keys(&mut g, 2, 0);
    c.line(air(&g).here == Some(0) && air(&g).offers.len() >= 2, "home has two jobs or more to choose from");

    // every pad and dock is clear and level
    let mut bad = 0;
    for i in 0..air(&g).colonies.len() {
        let p = air(&g).pads[i];
        g.world.stream((p.x / 1000.0).floor() as i32, (p.y / 1000.0).floor() as i32, 2, 0);
        if let Some(a) = g.airlift.as_mut() {
            a.settle(&g.world);
        }
        let (p, d) = (air(&g).pads[i], air(&g).docks[i]);
        let good = p.known && d.known && (p.x - d.x).hypot(p.y - d.y) > 7.0 * GU;
        let mut near = Vec::new();
        g.world.obstacles_near(p.x, p.y, 6.0 * GU, &mut near);
        let free = near.iter().filter(|o| { let (mut x, mut y) = (p.x, p.y); o.push_out(&mut x, &mut y, 6.0 * GU) }).count() == 0;
        if !good || !free {
            bad += 1;
            println!("      {}: pad known {} dock known {} free {}", air(&g).colonies[i].name, p.known, d.known, free);
        }
    }
    c.line(bad == 0, "every colony has a clear pad, and a clear place for a crate beside it");

    // a job, with the keys: taken, hooked, brought, set down; then the pad, the tank and the next one
    let _ = g.airlift_take(Kind::Deliver);
    let to = air(&g).job.map_or(0, |j| j.to);
    let stores = air(&g).colonies[to].stores;
    let hooked = plays(&mut g, 90.0, &|g| air(g).weight() > 0.0);
    let brought = plays(&mut g, 400.0, &|g| air(g).done > 0 || crashed(g) || air(g).job.is_none());
    println!("      hooked after {:.0} s, set down after {:.0} more; fuel {:.2}, stores {:.2} to {:.2}, \"{}\"", hooked, brought, air(&g).fuel, stores, air(&g).colonies[to].stores, air(&g).said);
    c.line(air(&g).done == 1 && air(&g).colonies[to].stores > stores + 0.05, "a crate is hooked, flown and set down inside, and the stores there are fuller");
    let fuel = air(&g).fuel;
    c.line(fuel > 0.1 && fuel < 0.9, "that takes fuel, and not all of it");
    let _ = plays(&mut g, 120.0, &|g| air(g).landed || crashed(g));
    c.line(stands(&g) && air(&g).here == Some(to), "one lands on the pad there");
    keys(&mut g, 150, 0);
    c.line(air(&g).fuel > fuel + 0.1 && !air(&g).offers.is_empty(), "there one is given fuel, and other jobs");
    // from a town, with the dead about
    full(&mut g);
    c.line(g.airlift_take(Kind::Fetch), "something is to be fetched from a town");
    let done = air(&g).done;
    let t = plays(&mut g, 500.0, &|g| air(g).done > done || crashed(g) || air(g).job.is_none());
    println!("      fetched in {:.0} s, \"{}\"", t, air(&g).said);
    c.line(air(&g).done > done, "it is fetched");

    // a crate that falls from high up breaks
    let _ = plays(&mut g, 120.0, &|g| air(g).landed || crashed(g));
    let _ = g.airlift_take(Kind::Deliver);
    keys(&mut g, 2, 0);
    // let go where nobody fetches it: that is said, once, and the job goes on
    let _ = plays(&mut g, 90.0, &|g| air(g).weight() > 0.0);
    let done = air(&g).done;
    keys(&mut g, 1, KEY_FIRE);
    let mut told = 0;
    for _ in 0..90 {
        keys(&mut g, 1, 0);
        let new = air(&g).said.starts_with("Too far off");
        if new {
            told += 1;
            if told == 1 {
                println!("      \"{}\"", air(&g).said);
            }
            if let Some(a) = g.airlift.as_mut() {
                a.said.clear();
            }
        }
    }
    c.line(told == 1 && air(&g).job.is_some() && air(&g).done == done, "a crate set down too far off does not count, and one is told so once");
    if let Some(l) = g.airlift.as_mut().and_then(|a| a.load.as_mut()) {
        l.at[2] += 12.0;
        l.lies = false;
    }
    keys(&mut g, 90, 0);
    c.line(air(&g).job.is_none() && air(&g).load.is_none(), "a crate let go too high breaks, and the job is gone");

    full(&mut g);
    // the dead at the walls: they wear them down, and a siren draws them off
    c.line(g.airlift_take(Kind::Relieve), "a colony is besieged");
    let who = air(&g).job.map_or(0, |j| j.to);
    if let Some(a) = g.airlift.as_mut() {
        a.colonies[who].walls = 1.0; // (it may have begun a while ago)
    }
    let (walls, done) = (air(&g).colonies[who].walls, air(&g).done);
    let t = plays(&mut g, 400.0, &|g| air(g).done > done || crashed(g) || air(g).job.is_none());
    println!("      relieved after {:.0} s, walls {:.2} to {:.2}, \"{}\"", t, walls, air(&g).colonies[who].walls, air(&g).said);
    c.line(air(&g).colonies[who].walls < walls, "its walls are worn");
    if std::env::var("TRACE").is_ok() {
        let at = air(&g).colonies[who].at;
        for q in g.swarm.as_ref().map_or(Vec::new(), |w| w.seen.clone()).iter() {
            let (x, y) = (q.x - at[0] * GU, q.y - at[1] * GU);
            if x.hypot(y) < 100.0 * GU {
                println!("      left at {:.0} {:.0} pace {:.0}", x, y, q.pace);
            }
        }
    }
    c.line(air(&g).done > done && !air(&g).colonies[who].siege, "a siren draws the dead off, and the walls hold");

    // an empty tank: it comes down by itself, and softly enough; out of a hover, and out of full speed. Down in the wild it stays there, and the next helicopter flies
    for fast in [false, true] {
        if let Some(a) = g.airlift.as_mut() {
            a.over = true;
        }
        keys(&mut g, 1, KEY_RESTART);
        keys(&mut g, 600, KEY_THRUST);
        if fast {
            keys(&mut g, 300, KEY_THRUST | KEY_UP);
        }
        let (up, speed) = (high(&g), air(&g).speed);
        if let Some(a) = g.airlift.as_mut() {
            a.fuel = 0.0;
        }
        keys(&mut g, 90, KEY_THRUST | if fast { KEY_UP } else { 0 });
        let mut sinks = 0.0f32;
        for _ in 0..9000 {
            if stands(&g) || crashed(&g) {
                break;
            }
            sinks = sinks.max(g.flight.as_ref().map_or(0.0, |f| -f.plane.vel.y));
            keys(&mut g, 1, KEY_THRUST);
        }
        println!("      from {:.0} m at {:.0} km/h, sinking {:.1} m/s at most, crashed {}", up, speed, sinks, crashed(&g));
        if fast {
            c.line(up > 20.0 && speed > 60.0 && sinks < 5.0, "out of full speed too");
            keys(&mut g, 300, 0);
            c.line(air(&g).spares + 1 == rules::SPARES && air(&g).fuel > 0.9 && stands(&g), "and the next helicopter flies");
        } else {
            c.line(up > 20.0 && sinks < 5.0 && stands(&g), "with an empty tank one comes down, and lands");
        }
    }

    // a wreck: the next helicopter, until there is none
    let spares = air(&g).spares;
    for n in 0..spares + 1 {
        if let Some(f) = g.flight.as_mut() {
            f.plane.crash_into(flightlib::model::Crash::Obstacle);
        }
        keys(&mut g, 200, 0);
        if n == 0 {
            c.line(air(&g).spares + 1 == spares && !crashed(&g) && stands(&g), "after a wreck one sits in the next helicopter");
        }
    }
    c.line(air(&g).over, "and without another it is over");
    keys(&mut g, 1, KEY_RESTART);
    keys(&mut g, 2, 0);
    c.line(!air(&g).over && air(&g).spares == rules::SPARES && stands(&g), "Enter begins again");
}
