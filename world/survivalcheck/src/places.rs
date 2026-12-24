// places - the places an island has one of (worldgen::places, docs/design/landmarks.md) as the player meets them: that all are there, and that one
// walks out on their quays and jetties dry, over deep water, while who is in the water beside them stays there.

use fang::batch::Batch;
use fang::host::{Input, KEY_THRUST, KEY_UP};
use fang::math::{atan2, PI};
use worldgen::organic::rpad_distance;
use worldgen::places::{Quay, FERRY, FERRY_ISLE, FISHERS, PORT};
use worldlib::boatmodel::MOTOR;
use worldlib::boats;
use worldlib::chunk::LIFT_N;
use worldlib::gfx::Pal;
use worldlib::landmarks;
use worldlib::game::Game;
use worldlib::obstacle::{KIND_ROCK, KIND_TRUNK};

use crate::harness::{frame, survival_mut, Check};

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

// Walks from where one stands through places of a frame, one after another; how short of the last it stopped.
fn walk(g: &mut Game, q: &Quay, way: &[(f64, f64)]) -> f64 {
    let mut short = 0.0;
    for w in way {
        let p = q.at.at(w.0, w.1);
        for _ in 0..400 {
            if left(g, p) < 14.0 {
                break;
            }
            let (dx, dy) = (p.0 - g.ch.x, p.1 - g.ch.y);
            g.boom.yaw = atan2(-(dx as f32), -(dy as f32));
            survival_mut(g).foes.list.clear();
            frame(g, &keys(KEY_UP));
        }
        short = left(g, p);
    }
    short
}

// The port: a lorry's way from the road to the end of the pier, the stack up to the warehouse's roof, its sliding door and its gallery.
fn port(c: &mut Check, g: &mut Game, q: &Quay) {
    // what the port's own things cost: by chunk, near with everything and from afar
    if let Some(n) = g.world.cache.laid(&g.world.seed) {
        let places = n.places.clone();
        let mut pal = Pal::new();
        pal.rich = true;
        let (mut near, mut far) = (0, 0);
        let hn = [q.at.z as f32; 121];
        let (mx, my) = ((q.at.x / 1000.0).floor() as i32, (q.at.y / 1000.0).floor() as i32);
        for cy in my - 6..my + 7 {
            for cx in mx - 6..mx + 7 {
                let mut b = Batch::new();
                let (mut obs, mut lifts) = (Vec::new(), vec![0u8; LIFT_N * LIFT_N]);
                landmarks::add(&mut b, &mut obs, &mut lifts, &hn, &places, &pal, cx, cy, true);
                near = near.max(b.positions.len());
            }
        }
        for s in landmarks::stands(&places).iter().filter(|s| s.kind == PORT) {
            for p in landmarks::pieces(&places, s, &pal) {
                far = far.max(p.batch.positions.len());
            }
        }
        c.line(near > 500 && near <= 4000 && far > 100 && far <= 1500, &format!("port: {} vertices in its dearest chunk near, {} from afar", near, far));
    }
    let way: [(f64, f64); 8] = [(-2300.0, 0.0), (-700.0, 0.0), (250.0, 0.0), (250.0, -1200.0), (250.0, -60.0), (250.0, 620.0), (250.0, 1625.0), (3350.0, 1625.0)];
    let mut scratch = Vec::new();
    let mut held = 0;
    for n in 0..way.len() - 1 {
        let (u, v) = (way[n], way[n + 1]);
        let steps = (((v.0 - u.0) * (v.0 - u.0) + (v.1 - u.1) * (v.1 - u.1)).sqrt() / 20.0).ceil() as i32;
        for k in 0..steps + 1 {
            let t = k as f64 / steps as f64;
            let p = q.at.at(u.0 + (v.0 - u.0) * t, u.1 + (v.1 - u.1) * t);
            g.world.stream((p.0 / 1000.0).floor() as i32, (p.1 / 1000.0).floor() as i32, 1, 0);
            let (mut x, mut y) = p;
            let z = g.world.footing(x, y);
            g.world.collide_solid(&mut x, &mut y, 45.0, z, &mut scratch);
            if (x - p.0).abs() + (y - p.1).abs() > 0.01 {
                if held == 0 {
                    let at = q.at.of(p.0, p.1);
                    println!("      held at a {:.0} o {:.0}", at.0, at.1);
                }
                held += 1;
            }
        }
    }
    c.line(held == 0, &format!("port: a car's way from the road under the crane to the pier's end is free ({} places held)", held));
    // what is left free for the ship's side and the light: from the quay over the beach, and out along the mole
    for (from, to, what) in [((-520.0, 1800.0), (-520.0, 2090.0), "to the ship's side"), ((-450.0, -2350.0), (1600.0, -2350.0), "out along the mole")] {
        let went = put(g, q.at.at(from.0, from.1));
        for _ in 0..30 {
            frame(g, &keys(0));
        }
        let short = walk(g, q, &[to]);
        c.line(went && short < 40.0, &format!("port: the way {} is free ({:.0} short)", what, short));
    }
    let went = put(g, q.at.at(-720.0, -1525.0));
    for _ in 0..30 {
        frame(g, &keys(0));
    }
    let short = walk(g, q, &[(-870.0, -1525.0), (-905.0, -1525.0), (-950.0, -1525.0), (-990.0, -1525.0), (-1030.0, -1525.0), (-1030.0, -1440.0), (-1030.0, -1360.0), (-1000.0, -1200.0)]);
    let roof = q.at.z + 194.0;
    c.line(went && short < 40.0 && (g.ch.z - roof).abs() < 2.0, &format!("port: up the containers to the warehouse's roof, at {:.0} of {:.0} ({:.0} short)", g.ch.z, roof, short));
    let went = put(g, q.at.at(-640.0, -1100.0));
    for _ in 0..30 {
        frame(g, &keys(0));
    }
    let short = walk(g, q, &[(-800.0, -1100.0), (-1150.0, -1100.0), (-1150.0, -990.0), (-1235.0, -950.0)]);
    c.line(went && short < 40.0 && (g.ch.z - q.at.z - 18.0).abs() < 2.0, &format!("port: in through the warehouse's sliding door, at {:.0} ({:.0} short)", g.ch.z, short));
    let short = walk(g, q, &[(-1235.0, -700.0), (-1000.0, -700.0)]);
    c.line(short < 40.0 && (g.ch.z - q.at.z - 118.0).abs() < 2.0, &format!("port: up the stair and along the gallery, at {:.0} of {:.0} ({:.0} short)", g.ch.z, q.at.z + 118.0, short));
}

pub fn run(c: &mut Check) {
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
    if let Some(q) = places.quay(PORT) {
        port(c, &mut g, q);
    }
    for (kind, name) in [(PORT, "port"), (FISHERS, "fishermen"), (FERRY, "ferry"), (FERRY_ISLE, "ferry across")] {
        if let Some(q) = places.quay(kind) {
            for k in 0..q.decks.len() {
                if q.decks[k].a0 < 0.0 {
                    floor(c, &mut g, q, k, name);
                }
            }
        }
    }
}
