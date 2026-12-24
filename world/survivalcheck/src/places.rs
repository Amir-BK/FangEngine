// places - the places an island has one of (worldgen::places, docs/design/landmarks.md) as the player meets them: that all are there, and that one
// walks out on their quays and jetties dry, over deep water, while who is in the water beside them stays there.

use fang::host::{Input, KEY_THRUST, KEY_UP};
use fang::math::{atan2, PI};
use worldgen::organic::rpad_distance;
use worldgen::places::{Quay, Tower, FERRY, FERRY_ISLE, FISHERS, HALL, PORT};
use worldlib::boatmodel::MOTOR;
use worldlib::boats;
use worldlib::game::Game;
use worldlib::obstacle::{KIND_ROCK, KIND_TRUNK};
use worldlib::{tower, transmitter};

use crate::harness::{frame, set_all_doors, survival_mut, Check};

const STEP: f32 = 0.05;

fn keys(k: u64) -> Input {
    let mut i = Input::idle(STEP);
    i.keys = k;
    i
}

fn put(g: &mut Game, p: (f64, f64)) -> bool {
    let went = g.teleport(p.0, p.1, -PI / 2.0);
    survival_mut(g).foes.list.clear();
    frame(g, &keys(0));
    went
}

// Runs towards a place for at most so many frames, alone; what the water over the feet was at most on the way, and the least height.
fn run_to(g: &mut Game, p: (f64, f64), most: i32) -> (f64, f64) {
    let mut out = (-1.0e9f64, 1.0e9f64);
    for _ in 0..most {
        let (dx, dy) = (p.0 - g.ch.x, p.1 - g.ch.y);
        if dx * dx + dy * dy < 40.0 * 40.0 {
            break;
        }
        g.boom.yaw = atan2(-(dx as f32), -(dy as f32));
        survival_mut(g).foes.list.clear();
        frame(g, &keys(KEY_UP | KEY_THRUST));
        out.0 = out.0.max(g.world.water_over(g.ch.x, g.ch.y));
        out.1 = out.1.min(g.ch.z);
    }
    out
}

fn left(g: &Game, p: (f64, f64)) -> f64 {
    ((p.0 - g.ch.x) * (p.0 - g.ch.x) + (p.1 - g.ch.y) * (p.1 - g.ch.y)).sqrt()
}

// Out along floor `k` of a quay to its end, and what is beside it.
fn floor(c: &mut Check, g: &mut Game, q: &Quay, k: usize, name: &str) {
    let d = q.decks[k];
    let o = (d.o0 + d.o1) * 0.5;
    let (from, to) = (q.at.at(d.a0 - 60.0, o), q.at.at(d.a1 - 40.0, o));
    let went = put(g, from);
    let (wet, low) = run_to(g, to, 900);
    let short = left(g, to);
    c.line(went && short < 60.0 && wet <= 0.0 && low > q.at.z - 6.0, &format!("{}: out to the end of floor {}, dry, at {:.0} of {:.0} ({:.0} short)", name, k, low, q.at.z, short));
    // a zombie there is not pushed back to the beach
    let (mut x, mut y) = to;
    let mut scratch = Vec::new();
    let z = g.world.footing(x, y);
    g.world.collide_circle(&mut x, &mut y, 12.0, z, &mut scratch);
    c.line((x - to.0).abs() + (y - to.1).abs() < 0.01, &format!("{}: the sea holds nobody back on floor {}", name, k));
    // in the water beside it: one swims, does not get up on it, and a boat floats there and not on it
    let beside = q.at.at(d.a1 - 300.0, d.o1 + 260.0);
    let on = q.at.at(d.a1 - 300.0, o);
    if d.a1 > 1200.0 && !q.decks.iter().any(|e| d.a1 - 300.0 > e.a0 - 60.0 && d.a1 - 300.0 < e.a1 + 60.0 && d.o1 + 260.0 > e.o0 - 60.0 && d.o1 + 260.0 < e.o1 + 60.0) {
        let went = put(g, beside);
        let swims = g.ch.swimming;
        let (wet, _) = run_to(g, on, 200);
        c.line(went && swims && wet > 0.0 && g.ch.swimming && g.ch.z < 0.0, &format!("{}: from the water nobody gets up on floor {} (at {:.0})", name, k, g.ch.z));
        let float = |p: (f64, f64)| boats::grounding(&g.world, MOTOR, p.0, p.1, 0.0);
        c.line(float(beside) == 0.0 && float(on) > 0.0, &format!("{}: a boat floats beside floor {} and not on it", name, k));
    }
}

// The tower's lamp: once in five seconds, two of them lit, never a sudden step, and dark by day. Flashing harms people, so this is checked.
fn lamp(c: &mut Check) {
    let (mut rises, mut lit, mut most, mut before) = (0, 0, 0.0f32, tower::lamp(23.0, 0.0, false));
    const FRAMES: usize = 60 * 60; // a minute
    for k in 1..(FRAMES + 1) {
        let v = tower::lamp(23.0, (k as f64) / 60.0, false);
        if before < 0.5 && v >= 0.5 {
            rises += 1;
        }
        if v >= 0.5 {
            lit += 1;
        }
        most = most.max((v - before).abs());
        before = v;
    }
    let second = (lit as f64) / 60.0;
    c.line(rises == 12 && (second - 24.0).abs() < 0.3 && most < 0.04, &format!("the tower's lamp: {} times a minute, lit {:.1} s of it, at most {:.3} of the way in a frame", rises, second, most));
    let mut day = 0.0f32;
    let mut steady = 1.0f32;
    for k in 0..300 {
        day = day.max(tower::lamp(12.0, (k as f64) / 60.0, false)).max(tower::lamp(12.0, (k as f64) / 60.0, true));
        steady = steady.min(tower::lamp(1.0, (k as f64) / 60.0, true));
    }
    c.line(day == 0.0 && steady == 1.0, "the lamp is dark by day, and steady by night at full power");
}

// Walks by way of some places of the tower's yard: how far short of the last it ends, and how high it got.
fn walk(g: &mut Game, t: &Tower, way: &[(f64, f64)]) -> (f64, f64) {
    let mut high = -1.0e9f64;
    for p in way.iter() {
        let q = t.at.at(p.0, p.1);
        for _ in 0..600 {
            if left(g, q) < 16.0 {
                break;
            }
            g.boom.yaw = atan2(-((q.0 - g.ch.x) as f32), -((q.1 - g.ch.y) as f32));
            survival_mut(g).foes.list.clear();
            frame(g, &keys(KEY_UP));
            high = high.max(g.ch.z);
        }
    }
    let last = way[way.len() - 1];
    (left(g, t.at.at(last.0, last.1)), high)
}

fn lattice(c: &mut Check, g: &mut Game, t: &Tower) {
    // in between the feet, on foot, and into the hut in the middle
    let went = put(g, t.at.at(870.0, 233.0));
    let (short, _) = walk(g, t, &[(220.0, 0.0), (20.0, 0.0)]);
    c.line(went && short < 40.0, &format!("tower: one walks in between its feet and into the hut ({:.0} short)", short));
    // what flies into the lattice hits it, at any height; in the middle of it there is air
    let mut missed = 0;
    let mut tried = 0;
    for h in [400.0, 1000.0, 1500.0, 2400.0, 3200.0, 3900.0, 4500.0, 4800.0, 4990.0] {
        for k in 0..16 {
            let a = (k as f32) * (PI / 8.0) + 0.07;
            let (u, v) = (worldgen::water::cos64(a as f64), worldgen::water::sin64(a as f64));
            let (from, to) = (t.at.at(1100.0 * u, 1100.0 * v), t.at.at(0.0, 0.0));
            tried += 1;
            let hit = g.world.obstacle_sweep([from.0, from.1, t.at.z + h], [to.0, to.1, t.at.z + h], 20.0);
            if hit.is_none() {
                missed += 1;
            }
        }
    }
    c.line(missed == 0, &format!("tower: an aeroplane hits it from every side at every height ({} of {} went through)", missed, tried));
    let mid = t.at.at(0.0, 0.0);
    let air = g.world.obstacle_sweep([mid.0, mid.1, t.at.z + 300.0], [mid.0, mid.1, t.at.z + 4600.0], 20.0);
    c.line(air.is_none(), "tower: up its middle there is only air");
}

// In at the hall's door to the main switch, and up its stair.
fn hall(c: &mut Check, g: &mut Game, t: &Tower) {
    // the plan's x and y (transmitter.rs) in the yard's frame
    let plan = |x: f64, y: f64| (HALL[0] - HALL[2] * 0.5 + x, HALL[1] + HALL[3] * 0.5 - y);
    let outside = plan(240.0, 560.0);
    let went = put(g, t.at.at(outside.0, outside.1));
    for _ in 0..90 {
        frame(g, &keys(0));
    }
    set_all_doors(g, true);
    let (short, _) = walk(g, t, &[plan(240.0, 470.0), plan(240.0, 380.0), plan(345.0, 300.0), plan(385.0, 80.0), plan(transmitter::SWITCH[0], 45.0)]);
    let sw = plan(transmitter::SWITCH[0], transmitter::SWITCH[1]);
    let away = left(g, t.at.at(sw.0, sw.1));
    let up = g.ch.z - t.at.z;
    c.line(went && short < 20.0 && away < 45.0 && up < 30.0, &format!("hall: in at the door and up to the switch ({:.0} short, {:.0} from it)", short, away));
    let (short, high) = walk(g, t, &[plan(385.0, 80.0), plan(345.0, 300.0), plan(200.0, 360.0), plan(42.0, 366.0), plan(42.0, 320.0), plan(42.0, 60.0), plan(160.0, 60.0), plan(200.0, 250.0)]);
    c.line(short < 30.0 && high - t.at.z > 150.0 && g.ch.z - t.at.z > 150.0, &format!("hall: up the stair to the operator's room ({:.0} short, {:.0} up)", short, g.ch.z - t.at.z));
}

pub fn run(c: &mut Check) {
    lamp(c);
    let mut g = Game::with_options(6, true, true, true);
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_sea(true);
    g.set_roads(true); // as the scripts start it
    g.enable_survival();
    frame(&mut g, &keys(0));
    let places = match g.world.cache.laid(&g.world.seed) {
        Some(n) => n.places.clone(),
        None => {
            c.line(false, "the island has roads, and places");
            return;
        }
    };
    // nothing grows on their ground
    let mut grown = 0;
    let mut looked = 0;
    for p in places.pads().iter() {
        g.world.stream((p[0] / 1000.0).floor() as i32, (p[1] / 1000.0).floor() as i32, 3, 0);
        for s in g.world.slots.iter().filter(|s| s.live) {
            for o in s.obs.iter().filter(|o| o.kind == KIND_TRUNK || o.kind == KIND_ROCK) {
                looked += 1;
                if rpad_distance(p, o.x, o.y, 1.0) < 1.0 {
                    grown += 1;
                    if grown < 4 {
                        println!("      a tree or rock at {:.0} {:.0} on the ground of a place", o.x, o.y);
                    }
                }
            }
        }
    }
    c.line(looked > 100 && grown == 0, &format!("no tree or rock stands on their ground: {} of {} near it", grown, looked));
    c.line(places.tower.is_some() && places.park.is_some() && places.quays.len() == 4 && places.crossing > 0.0, "the island has a radio tower, a park, a port, a jetty and a ferry's two landings");
    for (kind, name) in [(PORT, "port"), (FISHERS, "fishermen"), (FERRY, "ferry"), (FERRY_ISLE, "ferry across")] {
        if let Some(q) = places.quay(kind) {
            for k in 0..q.decks.len() {
                if q.decks[k].a0 < 0.0 {
                    floor(c, &mut g, q, k, name);
                }
            }
        }
    }
    if let Some(t) = &places.tower {
        lattice(c, &mut g, t);
        hall(c, &mut g, t);
    }
}
