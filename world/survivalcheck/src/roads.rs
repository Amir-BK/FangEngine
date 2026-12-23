// roads - plays the island's own roads (FANG_ROADS=1): the start, a car on both lanes of every road round it (nothing stands in the way, nothing is under
// water), a drive along the longest of each kind, chunk borders that fit, some seconds of survival, and the switch off again.

use worldgen::isleroads::surface;
use worldgen::organic::{half_of, TRACK};
use worldgen::terrain::seg_dist;
use worldgen::water::{cos64, sin64};
use worldlib::cardrive::{blocked, drive, ground_pose, CarState};
use worldlib::chunk::NODES;
use worldlib::game::Game;
use worldlib::obstacle::Obstacle;

use crate::harness::{frame, input, new_game, Check, DT};

const NAMES: [&str; 5] = ["street", "highway", "country road", "gravel road", "dirt track"];
const AROUND: f64 = 60_000.0; // 1.8 km

fn heading(a: [f64; 2], b: [f64; 2]) -> f64 {
    worldgen::organic_rng::js_atan2(b[1] - a[1], b[0] - a[0])
}

fn stream(g: &mut Game, x: f64, y: f64, near: i32) {
    g.world.stream((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, near, 0);
}

// A car stood on either lane, every 5 m or so, of the roads within `around` of (sx, sy): how many places of each kind, and how many where something is
// in its way.
fn stand(g: &mut Game, roads: &Vec<(u8, Vec<[f64; 2]>)>, sx: f64, sy: f64, around: f64) -> ([usize; 5], [usize; 5]) {
    let mut scratch: Vec<Obstacle> = Vec::new();
    let mut gates: Vec<[f64; 2]> = Vec::new();
    for f in g.world.cache.air.fixed.iter() {
        if f.ok {
            let q = worldgen::isleroads::field_goal(f);
            gates.push([q.x, q.y]);
        }
    }
    let mut stood = [0usize; 5];
    let mut stuck = [0usize; 5];
    let mut said = 0;
    for r in roads.iter() {
        let kind = r.0 as usize;
        for i in 1..r.1.len() {
            let (a, b) = (r.1[i - 1], r.1[i]);
            let l = ((b[0] - a[0]) * (b[0] - a[0]) + (b[1] - a[1]) * (b[1] - a[1])).sqrt();
            if (a[0] - sx).abs().max((a[1] - sy).abs()) > around || l < 1.0 {
                continue;
            }
            let (ux, uy) = ((b[0] - a[0]) / l, (b[1] - a[1]) / l);
            let lane = if r.0 == TRACK { 12.0 } else { (half_of(r.0) - 45.0).min(65.0) }; // (a track has room for one)
            for q in 0..2 {
                for side in 0..2 {
                    let t = l * (0.25 + 0.5 * (q as f64));
                    let o = if side == 0 { lane } else { -lane };
                    let (x, y) = (a[0] + ux * t - uy * o, a[1] + uy * t + ux * o);
                    // (at an airfield's gate one steers between two blocks, down the middle: tools/check-airbase.sh drives that)
                    if gates.iter().any(|q| ((q[0] - x) * (q[0] - x) + (q[1] - y) * (q[1] - y)).sqrt() < 450.0) {
                        continue;
                    }
                    stream(g, x, y, 1);
                    stood[kind] += 1;
                    if blocked(&CarState::at(x, y, heading(a, b)), &g.world, None, &mut scratch) {
                        stuck[kind] += 1;
                        if said < 12 {
                            said += 1;
                            let car = CarState::at(x, y, heading(a, b));
                            match scratch.iter().find(|o| worldlib::cardrive::hits_obstacle(&car, o)) {
                                Some(o) => println!("      in the way on a {} at {:.0} {:.0}: a thing of kind {} at {:.0} {:.0}, {:.0} x {:.0}, along {:.2} {:.2}", NAMES[kind], x, y, o.kind, o.x, o.y, 2.0 * o.hu, 2.0 * o.hv, o.ux, o.uy),
                                None => println!("      in the way on a {} at {:.0} {:.0}: water {:.0}, road {:.0}", NAMES[kind], x, y, g.world.water(x, y), g.world.footing(x, y)),
                            }
                        }
                    }
                }
            }
        }
    }
    (stood, stuck)
}

// `roads-all SEED`: every road of an island; true if that was asked for.
pub fn all_asked(c: &mut Check) -> bool {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 || args[1] != "roads-all" {
        return false;
    }
    let mut g = Game::with_options(3, true, true, true);
    let k = worldlib::game::SEEDS.iter().position(|s| *s == args[2]).unwrap_or(0);
    g.world.set_seed(&args[2], k);
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_roads(true);
    g.enable_houses();
    let roads = roads_of(&g);
    let (stood, stuck) = stand(&mut g, &roads, 0.0, 0.0, 1.0e9);
    for k in 1..5 {
        c.line(stood[k] > 0 && stuck[k] == 0, &format!("{}: a car on either lane of every {}: {} places, {} blocked", args[2], NAMES[k], stood[k], stuck[k]));
    }
    true
}

fn roads_of(g: &Game) -> Vec<(u8, Vec<[f64; 2]>)> {
    match g.world.cache.roads.as_ref() {
        Some(net) => net.roads.iter().map(|r| (surface(r.cls), r.pts.clone())).collect(),
        None => Vec::new(),
    }
}

pub fn run(c: &mut Check) {
    let mut g = Game::with_options(6, true, true, true);
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_roads(true);
    g.enable_survival();
    frame(&mut g, &input(0, 0));
    let roads = roads_of(&g);
    c.line(roads.len() > 100, &format!("the island has its roads: {}", roads.len()));
    let mut scratch: Vec<Obstacle> = Vec::new();
    let (sx, sy) = (g.ch.x, g.ch.y);
    let mut near = 1.0e9f64;
    for r in roads.iter() {
        for p in r.1.iter() {
            near = near.min(((p[0] - sx) * (p[0] - sx) + (p[1] - sy) * (p[1] - sy)).sqrt());
        }
    }
    let mut found = 0;
    for q in 0..8 {
        let a = (q as f64) * 0.785;
        if g.world.airfield_near(250_000.0 * cos64(a), 250_000.0 * sin64(a)).is_some() {
            found += 1;
        }
    }
    c.line(found == 8 && g.world.airfield_near(sx, sy).is_some(), "an airfield is found from everywhere on the island");
    // (the start is in a town: its streets count)
    for t in g.world.cache.org.slots.iter() {
        if t.live && t.ok && t.tx == 0 && t.ty == 0 {
            for p in t.pieces.iter() {
                near = near.min(seg_dist(sx, sy, p.x1, p.y1, p.x2, p.y2));
            }
        }
    }
    c.line(near < 1500.0 && !g.ch.wading, &format!("the player starts {:.0} m from a road or street, on dry land", near * 0.03));

    let (stood, stuck) = stand(&mut g, &roads, sx, sy, AROUND);
    for k in 1..5 {
        c.line(stood[k] > 0 && stuck[k] == 0, &format!("a car on either lane of the {}s round the start: {} places, {} blocked", NAMES[k], stood[k], stuck[k]));
    }

    // a drive along the longest road of each kind near the start, steered at a point ahead
    for k in 1..5 {
        let mut best = 0;
        let mut long = 0;
        for i in 0..roads.len() {
            let p = roads[i].1[0];
            if roads[i].0 as usize == k && roads[i].1.len() > long && (p[0] - sx).abs().max((p[1] - sy).abs()) < 3.0 * AROUND {
                long = roads[i].1.len();
                best = i;
            }
        }
        let p = &roads[best].1;
        let mut car = CarState::at(p[0][0], p[0][1], heading(p[0], p[1]));
        stream(&mut g, car.x, car.y, 2);
        let mut at = 1;
        let mut off = 0.0f64;
        let mut jump = 0.0f64;
        let mut last = ground_pose(&g.world, &car, 40.0, 20.0).0;
        let mut frames = 0;
        let mut still = 0;
        let end = (p.len() - 2).min(120);
        while at < end && frames < 9000 && still < 120 {
            while at < end && ((p[at][0] - car.x) * (p[at][0] - car.x) + (p[at][1] - car.y) * (p[at][1] - car.y)).sqrt() < 260.0 {
                at += 1;
            }
            let mut d = heading([car.x, car.y], p[at]) - car.angle;
            while d > 3.141592653589793 {
                d -= 6.283185307179586;
            }
            while d < -3.141592653589793 {
                d += 6.283185307179586;
            }
            let fast = car.speed > 420.0;
            car = drive(&car, if fast { 0.0 } else { 0.7 }, (-d * 2.5).max(-1.0).min(1.0), false, DT, &g.world, None, &mut scratch);
            let z = ground_pose(&g.world, &car, 40.0, 20.0).0;
            jump = jump.max((z - last).abs());
            last = z;
            let mut away = 1.0e9f64;
            for w in at.max(4) - 3..at + 1 {
                away = away.min(worldgen::terrain::seg_dist(car.x, car.y, p[w - 1][0], p[w - 1][1], p[w][0], p[w][1]));
            }
            off = off.max(away);
            still = if car.speed.abs() < 5.0 { still + 1 } else { 0 };
            if frames % 20 == 0 {
                stream(&mut g, car.x, car.y, 2);
            }
            frames += 1;
        }
        let name = NAMES[k];
        c.line(at >= end && off < half_of(k as u8) + 60.0 && jump < 14.0, &format!("a car drives {} pieces of a {} in {} frames, at most {:.0} from its middle, at most {:.1} up or down in one", at, name, frames, off, jump));
    }

    // what two chunks hold of their border is the same
    stream(&mut g, sx, sy, 5);
    let mut same = true;
    let mut n = 0;
    let (cx, cy) = ((sx / 1000.0).floor() as i32, (sy / 1000.0).floor() as i32);
    for j in -5..5 {
        for i in -5..5 {
            if let (Some(a), Some(b), Some(d)) = (g.world.get(cx + i, cy + j), g.world.get(cx + i + 1, cy + j), g.world.get(cx + i, cy + j + 1)) {
                for q in 0..NODES {
                    let (s, t, u) = (&g.world.slots[a], &g.world.slots[b], &g.world.slots[d]);
                    same = same && s.hn[q * NODES + NODES - 1] == t.hn[q * NODES] && s.rn[q * NODES + NODES - 1] == t.rn[q * NODES] && s.hn[(NODES - 1) * NODES + q] == u.hn[q] && s.rn[(NODES - 1) * NODES + q] == u.rn[q];
                }
                n += 1;
            }
        }
    }
    c.line(same && n > 60, &format!("the borders of {} chunks fit, ground and road", n));

    let mut most = 0;
    for _i in 0..900 {
        frame(&mut g, &input(0, 0));
        if let Some(s) = &g.survival {
            most = most.max(s.foes.list.iter().filter(|z| z.alive()).count());
        }
    }
    c.line(most > 0, &format!("15 s of survival at the start: up to {} zombies", most));

    g.world.set_organic(false);
    c.line(g.world.organic, "the towns stay as the roads need them");
    g.set_roads(false);
    c.line(g.world.cache.laid(&g.world.seed).is_none(), "with the switch off the roads are gone");
    let mut flat = new_game();
    flat.set_island(0);
    flat.set_roads(true);
    c.line(!flat.world.seed.laid() && flat.world.cache.roads.is_none(), "and without an island the switch does nothing");
}
