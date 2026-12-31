// place_park - the statue's park as the player meets it (places.rs): its way up on foot, that feet stand on what is drawn, and its budget.

use fang::batch::Batch;
use fang::math::{cos, sin};
use worldgen::places::{Park, Places, PARK};
use worldlib::chunk::LIFT_N;
use worldlib::game::{Game, SEEDS};
use worldlib::landmarks::{self, Patch};
use worldlib::statuepark::BASIN;
use worldlib::statuepark_figures::{pair_spots, survey};
use worldlib::statuepark_reliefs::{banner, wall_spots};

use crate::harness::{frame, Check};
use crate::places::{keys, left, put, run_to};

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

// From the gate to the statue and back, what holds one out, and what it costs to draw.
pub fn park(c: &mut Check, g: &mut Game, places: &Places, p: &Park) {
    let t = &p.terraces;
    println!("      the statue at {:.1} {:.1}, {:.0} up, its park along {:.4} {:.4}; the terraces at {:.0} {:.0} {:.0} {:.0} {:.0}", p.at.x, p.at.y, p.at.z, p.at.ux, p.at.uy, t[0].z, t[1].z, t[2].z, t[3].z, t[4].z);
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
    figures(c);
    budget(c, g, places, p);
}

// The pairs' figures stand on their plinths: nothing of what should rest on the top is over or under it, nothing low reaches near the edge.
fn figures(c: &mut Check) {
    let all = survey();
    let (mut off, mut over, mut short, mut most): (f32, f32, f32, usize) = (0.0, -1.0e9, 0.0, 0);
    for (i, m) in all.iter().enumerate() {
        println!("      figure {:2} of pair {}: {} vertices, {:.1} off the top, {:.1} over the edge, {:.1} short", i, m.pair, m.vertices, m.off, m.over, m.short);
        off = off.max(m.off);
        over = over.max(m.over);
        short = short.max(m.short);
        most = most.max(m.vertices);
    }
    c.line(all.len() == 12 && off <= 1.0 && over <= 0.0 && short <= 1.0, "park: the pairs' figures stand on their plinths");
    c.line(most <= 2600, &format!("park: a figure of a pair takes at most 2600 vertices ({})", most));
}

// Vertices of the park by chunk, as near chunks draw it and as it is seen from afar.
fn budget(c: &mut Check, g: &mut Game, places: &Places, p: &Park) {
    let (mut most, mut all, mut others, mut sentry) = (0, 0, 0, 0);
    let mut largest = (0.0, 0.0);
    let (mut paired, mut over) = (0, false);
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
            // a pair is drawn by the chunk its middle is in: two figures cast from the survivors' meshes, up to 2,600 vertices each, on its plinth
            let pairs = pair_spots().iter().filter(|q| {
                let w = p.at.at(q[0], q[1]);
                (w.0 / 1000.0).floor() as i32 == cx && (w.1 / 1000.0).floor() as i32 == cy
            }).count();
            // what a chunk may hold with everything in it: 17,000 where the long wall's procession is (two rows cast from the same meshes),
            // 14,000 where another carved wall is, 10,000 elsewhere and 6,500 with the sentry; the pairs come on top
            let here = |q: &[f64; 2]| {
                let w = p.at.at(q[0], q[1]);
                (w.0 / 1000.0).floor() as i32 == cx && (w.1 / 1000.0).floor() as i32 == cy
            };
            let carved = wall_spots();
            let room = if carved.iter().any(|q| q[1] < -500.0 && here(q)) { 17000 } else if carved.iter().any(here) { 14000 } else if here(&[BASIN[0], 0.0]) { 6500 } else { 10000 };
            if b.positions.len() > pairs * 5300 + room {
                over = true;
                println!("      over: {} vertices at a {:.0} o {:.0} ({} pairs, room {})", b.positions.len(), a, o, pairs, room);
            }
            if pairs > 0 {
                paired = paired.max(b.positions.len());
            }
            let q = p.at.at(BASIN[0], 0.0);
            if (q.0 / 1000.0).floor() as i32 == cx && (q.1 / 1000.0).floor() as i32 == cy {
                // the sentry is cast from the survivors' own mesh (statues.rs): some 1,600 vertices, in this one chunk and only near
                sentry = b.positions.len();
            } else if !(a > 3000.0 && a < 6000.0 && o > -200.0 && o < 1300.0) {
                others = others.max(b.positions.len());
            }
            if pairs == 0 && b.positions.len() > most {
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
    println!("      park: {} vertices, {} at most in a chunk without a pair (its middle at a {:.0} o {:.0}), {} with pairs, {} away from the pairs and the sentry, {} with the sentry; from afar {}, {} at most", all, most, largest.0, largest.1, paired, others, sentry, far_all, far);
    c.line(!over && sentry > 0 && far <= 1800, "park: its chunks keep within their budget");
}

// Its carved walls bend, and each island lays them across the chunks' borders otherwise: every chunk of the park is made for many places and
// turns. (Of 27 rounds of the battle royale three ended as they began: a chunk took a band of the long wall for its own whose first half it
// had left to its neighbour.)
fn across(c: &mut Check, g: &Game, p: &Park) {
    let (mut made, mut least, mut most) = (0, usize::MAX, 0);
    let mut obs = Vec::new();
    let mut lifts = vec![0u8; LIFT_N * LIFT_N];
    for k in 0..200 {
        let mut q = p.clone();
        let turn = (k as f32) * 0.6180339;
        q.at.ux = cos(turn) as f64;
        q.at.uy = sin(turn) as f64;
        q.at.x += 137.0 * (k as f64);
        q.at.y += 61.0 * (k as f64);
        let (mx, my) = q.at.at(4470.0, -620.0);
        let mut faces = 0;
        for i in -3..4 {
            for j in -3..4 {
                let mut b = Batch::new();
                obs.clear();
                let (cx, cy) = ((mx / 1000.0).floor() as i32 + i, (my / 1000.0).floor() as i32 + j);
                let mut patch = Patch { b: &mut b, obs: &mut obs, lifts: &mut lifts, hn: None, pal: &g.world.pal, cx: cx, cy: cy, detail: true, far: false };
                banner(&mut patch, &q);
                faces += b.indices.len() / 3;
            }
        }
        made += 1;
        least = least.min(faces);
        most = most.max(faces);
    }
    c.line(made == 200 && least == most && least > 1000, &format!("park: its long wall is whole wherever it lies and however it is turned: {} to {} faces in {} places", least, most, made));
}

// The same way on another island's ground.
pub fn elsewhere(c: &mut Check) {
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
            park(c, &mut other, &places, p);
            across(c, &other, p);
        }
    }
}
