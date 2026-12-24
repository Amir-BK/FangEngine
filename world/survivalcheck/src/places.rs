// places - the places an island has one of (worldgen::places, docs/design/landmarks.md) as the player meets them: that all are there, and that one
// walks out on their quays and jetties dry, over deep water, while who is in the water beside them stays there.

use fang::batch::Batch;
use fang::host::{Input, KEY_THRUST, KEY_UP};
use fang::math::{atan2, PI};
use worldgen::organic::rpad_distance;
use worldgen::places::{Park, Places, Quay, FERRY, FERRY_ISLE, FISHERS, PARK, PORT};
use worldlib::boatmodel::MOTOR;
use worldlib::boats;
use worldlib::chunk::LIFT_N;
use worldlib::game::{Game, SEEDS};
use worldlib::landmarks;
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

// The height of what is drawn under or about the feet at a point: the highest face there that is not above the knee.
fn drawn(g: &Game, p: (f64, f64), feet: f64) -> f64 {
    let (cx, cy) = ((p.0 / 1000.0).floor() as i32, (p.1 / 1000.0).floor() as i32);
    let mut best = -1.0e9f64;
    if let Some(i) = g.world.get(cx, cy) {
        let b = &g.world.slots[i].land;
        let (x, y) = ((p.0 - (cx as f64) * 1000.0) * 0.01, (p.1 - (cy as f64) * 1000.0) * 0.01);
        for t in 0..b.indices.len() / 3 {
            let v = [b.positions[b.indices[t * 3] as usize], b.positions[b.indices[t * 3 + 1] as usize], b.positions[b.indices[t * 3 + 2] as usize]];
            let (x0, y0, x1, y1, x2, y2) = (v[0].x as f64, v[0].z as f64, v[1].x as f64, v[1].z as f64, v[2].x as f64, v[2].z as f64);
            let det = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2);
            if det.abs() < 1.0e-9 {
                continue;
            }
            let u = ((y1 - y2) * (x - x2) + (x2 - x1) * (y - y2)) / det;
            let w = ((y2 - y0) * (x - x2) + (x0 - x2) * (y - y2)) / det;
            if u < -0.001 || w < -0.001 || u + w > 1.001 {
                continue;
            }
            let h = (u * (v[0].y as f64) + w * (v[1].y as f64) + (1.0 - u - w) * (v[2].y as f64)) * 100.0;
            if h <= feet + 25.0 {
                best = best.max(h);
            }
        }
    }
    best
}

// Walks through places of the park's frame one after another, without jumping; how far short of each it ends at most.
fn way(g: &mut Game, p: &Park, to: &[(f64, f64)]) -> f64 {
    let mut worst: f64 = 0.0;
    for k in 0..to.len() {
        let q = p.at.at(to[k].0, to[k].1);
        run_to(g, q, 500);
        worst = worst.max(left(g, q));
        if worst > 60.0 {
            println!("      held at {:.0} short of a {:.0} o {:.0}", left(g, q), to[k].0, to[k].1);
            break;
        }
    }
    worst
}

fn park(c: &mut Check, g: &mut Game, places: &Places, p: &Park) {
    // from the gate to the statue's square and back, on the paths, round the water and through the hall
    let up = [(8300.0, 0.0), (7500.0, 0.0), (6700.0, 0.0), (6420.0, 0.0), (6300.0, 260.0), (6000.0, 260.0), (5750.0, 0.0), (5450.0, 0.0), (5300.0, 320.0), (3650.0, 320.0), (3450.0, 0.0), (2900.0, 0.0), (2520.0, 0.0), (2420.0, 100.0), (2200.0, 100.0), (2080.0, 0.0), (1850.0, 0.0), (1400.0, 0.0), (950.0, 0.0)];
    let went = put(g, p.at.at(9100.0, 0.0));
    let short = way(g, p, &up);
    c.line(went && short < 60.0 && (g.ch.z - p.at.z).abs() < 12.0, "park: one walks from the gate to the statue's foot, through the hall, without jumping");
    let down: Vec<(f64, f64)> = up.iter().rev().cloned().collect();
    let short = way(g, p, &down);
    c.line(short < 60.0 && (g.ch.z - p.terraces[4].z).abs() < 12.0, "park: and down again");
    // the flights beside the middle too
    let went = put(g, p.at.at(8350.0, 270.0));
    let short = way(g, p, &[(7780.0, 270.0), (7700.0, 190.0), (7000.0, 190.0), (6930.0, 270.0), (6420.0, 270.0)]);
    c.line(went && short < 60.0, "park: the stairs are free near their sides");
    // what the feet stand on is what is drawn
    let mut off: f64 = 0.0;
    let mut where_ = (0.0, 0.0);
    let mut a = 1200.0;
    while a < 8800.0 {
        for o in [-190.0, 0.0, 205.0] {
            if (a > 3700.0 && a < 5250.0 && o == 0.0) || (a > 1950.0 && a < 2700.0) || (a > 5950.0 && a < 6400.0) {
                continue; // the water, the hall and the basin
            }
            let q = p.at.at(a, o);
            g.world.stream((q.0 / 1000.0).floor() as i32, (q.1 / 1000.0).floor() as i32, 1, 0);
            let feet = g.world.footing(q.0, q.1);
            let d = (drawn(g, q, feet) - feet).abs();
            if d > off {
                off = d;
                where_ = (a, o);
            }
        }
        a += 37.0;
    }
    if off > 6.5 {
        println!("      farthest at a {:.0} o {:.0}", where_.0, where_.1);
    }
    c.line(off <= 6.5, &format!("park: feet are no more than 6 units from what is drawn under them (at most {:.0})", off.ceil()));
    // water and walls hold people out
    for (name, from, to, least) in [("the long pool", (4400.0, 320.0), (4400.0, 0.0), 150.0), ("the hall's wall", (2300.0, 520.0), (2300.0, 0.0), 310.0)] {
        let went = put(g, p.at.at(from.0, from.1));
        run_to(g, p.at.at(to.0, to.1), 300);
        let (_a, o) = p.at.of(g.ch.x, g.ch.y);
        c.line(went && o.abs() >= least, &format!("park: {} keeps one out", name));
    }
    // the statue looks down the park: the circle round its sword's point is where the turn puts it
    let (ux, uy) = (p.at.ux, p.at.uy);
    let tip = (p.at.x - 517.0 * uy + 100.0 * ux, p.at.y + 517.0 * ux + 100.0 * uy);
    g.world.stream((tip.0 / 1000.0).floor() as i32, (tip.1 / 1000.0).floor() as i32, 1, 0);
    let mut obs = Vec::new();
    g.world.obstacles_near(tip.0, tip.1, 80.0, &mut obs);
    c.line(obs.iter().any(|o| (o.x - tip.0).abs() + (o.y - tip.1).abs() < 1.0 && (o.hu - 65.0).abs() < 0.1), "park: the statue looks down it, sword and all");
    budget(c, g, places, p);
}

// Vertices of the park by chunk, as near chunks draw it and as it is seen from afar.
fn budget(c: &mut Check, g: &mut Game, places: &Places, p: &Park) {
    let (mut most, mut all, mut others) = (0, 0, 0);
    let mut largest = (0.0, 0.0);
    let (x, y) = p.at.at(4500.0, 0.0);
    let (mx, my) = ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
    for cy in my - 7..my + 8 {
        for cx in mx - 7..mx + 8 {
            let mut hn = [0.0f32; 121];
            g.world.stream(cx, cy, 0, 0);
            if let Some(i) = g.world.get(cx, cy) {
                hn = g.world.slots[i].hn;
            }
            let mut b = Batch::new();
            let mut obs = Vec::new();
            let mut lifts = vec![0u8; LIFT_N * LIFT_N];
            landmarks::add(&mut b, &mut obs, &mut lifts, &hn, places, &g.world.pal, cx, cy, true);
            let (a, o) = p.at.of((cx as f64) * 1000.0 + 500.0, (cy as f64) * 1000.0 + 500.0);
            // (a chunk the pairs can be in may take 6,000 more)
            if !(a > 3000.0 && a < 6000.0 && o > -200.0 && o < 1300.0) {
                others = others.max(b.positions.len());
            }
            if b.positions.len() > most {
                most = b.positions.len();
                largest = (a, o);
            }
            all += b.positions.len();
        }
    }
    let (mut far, mut far_all) = (0, 0);
    for s in landmarks::stands(places).iter().filter(|s| s.kind == PARK) {
        for piece in landmarks::pieces(places, s, &g.world.pal) {
            far = far.max(piece.batch.positions.len());
            far_all += piece.batch.positions.len();
        }
    }
    println!("      park: {} vertices, {} at most in a chunk (its middle at a {:.0} o {:.0}), {} away from the pairs; from afar {}, {} at most", all, most, largest.0, largest.1, others, far_all, far);
    c.line(most <= 10000 && others <= 4400 && far <= 1600, "park: its chunks keep within their budget");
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
    if let Some(p) = &places.park {
        park(c, &mut g, &places, p);
    }
    // the same way on another island's ground
    let mut other = Game::with_options(6, true, true, true);
    other.set_island(worldgen::island::DEFAULT_RADIUS);
    other.set_sea(true);
    other.set_roads(true);
    other.world.set_seed(SEEDS[1], 1);
    other.enable_survival();
    frame(&mut other, &keys(0));
    let found = other.world.cache.laid(&other.world.seed).map(|n| n.places.clone());
    if let Some(places) = found {
        if let Some(p) = &places.park {
            println!("      {}: the statue at {:.0} {:.0}, its park along {:.3} {:.3}", SEEDS[1], p.at.x, p.at.y, p.at.ux, p.at.uy);
            park(c, &mut other, &places, p);
        }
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
