// swarm - the dead as Airlift sees them (worldlib's swarm.rs): the same every time, never in a house, a lake or a colony's wall, drawn by a noise, pressing a wall with one behind
// it, going home after it, and walking off when their home wants them no more.

use worldlib::game::Game;
use worldlib::obstacle::{Obstacle, KIND_BOX};
use worldlib::swarm::{Home, Noise, Swarm, Wall};

use crate::harness::{input, Check};

const STEP: f32 = 1.0 / 30.0;
const HALF: f64 = 260.0; // of the colony's wall

// A game with the figure in the town nearest the start, its ground loaded, and a swarm about it with a wall in the middle.
fn start() -> (Game, f64, f64) {
    let mut g = Game::with_options(8, true, true, true);
    g.world.set_detail(16);
    g.enable_houses();
    let town = g.towns_near()[0];
    g.teleport(town.1, town.2, 0.0);
    for _ in 0..600 {
        g.update(&input(0, 0));
    }
    let homes = vec![Home { x: town.1, y: town.2, r: 3000.0, many: 1500 }, Home { x: town.1 + 1500.0, y: town.2 - 1200.0, r: 900.0, many: 300 }];
    g.swarm = Some(Swarm::new(7, homes, vec![Wall { x: town.1, y: town.2, half: HALF }]));
    (g, town.1, town.2)
}

fn go(g: &mut Game, seconds: f32) {
    let mut i = input(0, 0);
    i.dt = STEP;
    for _ in 0..((seconds / STEP) as u32) {
        g.update_horde(&i);
    }
}

fn swarm(g: &Game) -> &Swarm {
    match &g.swarm {
        Some(s) => s,
        None => std::process::exit(3),
    }
}

// How many stand in a house, in water (over the ankles) or inside the wall: (house, water, wall).
fn astray(g: &Game) -> (u32, u32, u32) {
    let mut near: Vec<Obstacle> = Vec::new();
    let mut n = (0, 0, 0);
    let w = swarm(g);
    for s in w.seen.iter() {
        g.world.obstacles_near(s.x, s.y, 1.0, &mut near);
        for o in near.iter() {
            let (mut x, mut y) = (s.x, s.y);
            if o.kind == KIND_BOX && !o.rooftop && o.push_out(&mut x, &mut y, 0.0) {
                n.0 += 1;
                break;
            }
        }
        if g.world.water_over(s.x, s.y) > 8.0 {
            n.1 += 1;
        }
        for wall in w.walls.iter() {
            if (s.x - wall.x).abs() < wall.half && (s.y - wall.y).abs() < wall.half {
                n.2 += 1;
            }
        }
    }
    n
}

// The places of all, as one number.
fn places(g: &Game) -> u64 {
    let mut h = 0u64;
    for s in swarm(g).seen.iter() {
        h = h.wrapping_mul(0x100000001b3) ^ s.x.to_bits() ^ s.y.to_bits().rotate_left(29);
    }
    h
}

pub fn run(c: &mut Check) {
    let (mut g, x, y) = start();
    let t = std::time::Instant::now();
    go(&mut g, 10.0);
    let each = t.elapsed().as_micros() as u64 / 300;
    c.time(each < 2000, &format!("a step of {} of them: {} us, about {} ms", swarm(&g).seen.len(), each, each / 1000));
    let alive = swarm(&g).seen.len();
    c.line(alive > 1200, &format!("they live about their homes: {} of 1800", alive));
    {
        let (mut again, _x, _y) = start();
        go(&mut again, 10.0);
        c.line(places(&again) == places(&g) && swarm(&again).seen.len() == alive, "the same seed, the same places after ten seconds");
    }
    let a = astray(&g);
    c.line(a == (0, 0, 0), &format!("nobody in a house, the water or the wall: {} {} {}", a.0, a.1, a.2));
    let (near, pressing) = (swarm(&g).count(x, y, 600.0), swarm(&g).pressing(0));
    g.noises.push(Noise { x: x, y: y, reach: 8000.0, loud: 1.0 });
    go(&mut g, 70.0);
    let (drawn, pushed) = (swarm(&g).count(x, y, 600.0), swarm(&g).pressing(0));
    c.line(drawn > near * 3, &format!("a noise draws them: {} near it, then {}", near, drawn));
    c.line(pushed > pressing * 3 + 20, &format!("with it behind a wall they press against that: {}, then {}", pressing, pushed));
    let a = astray(&g);
    c.line(a == (0, 0, 0), &format!("and still nobody in a house, the water or the wall: {} {} {}", a.0, a.1, a.2));
    g.noises.clear();
    go(&mut g, 150.0);
    let after = swarm(&g).count(x, y, 600.0);
    c.line(after * 2 < drawn, &format!("they go home when it stops: {} near it", after));
    let before = swarm(&g).seen.len();
    if let Some(w) = g.swarm.as_mut() {
        w.homes[1].many = 0;
        w.homes.push(Home { x: x - 1500.0, y: y, r: 700.0, many: 200 });
    }
    go(&mut g, 1.0);
    let leaving = swarm(&g).seen.len();
    c.line(leaving > before, &format!("a home put down while it goes on fills, and a given-up one's walk off: {}, then {}", before, leaving));
    go(&mut g, 50.0);
    let left = swarm(&g).seen.len();
    c.line(left + 200 < leaving, &format!("after a while those are gone: {}", left));
}
