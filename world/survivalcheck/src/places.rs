// places - the places an island has one of (worldgen::places, docs/design/landmarks.md) as the player meets them: that all are there, and that one
// walks out on their quays and jetties dry, over deep water, while who is in the water beside them stays there. The wreck, the lighthouse and
// the fishermen's sheds are walked into through every outer doorway, what stands out of doors stops people, and the wreck's hold is not empty.

use fang::host::{Input, KEY_THRUST, KEY_UP};
use fang::math::{atan2, PI};
use worldgen::organic::rpad_distance;
use worldgen::places::{Quay, FERRY, FERRY_ISLE, FISHERS, PORT};
use worldlib::boatmodel::MOTOR;
use worldgen::civic;
use worldlib::boats;
use worldlib::game::Game;
use worldlib::housewalk::{self, HouseWalk};
use worldlib::obstacle::{KIND_ROCK, KIND_TRUNK};
use worldlib::survive_haunt::Haunt;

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

// The houses of a kind that have their rooms now.
fn houses(g: &Game, civic: u8) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            if g.world.slots[i].open[k].spec.civic == civic {
                out.push((i, k));
            }
        }
    }
    out
}

// The outer doorways of a house's ground floor: a place 45 before each, and one 55 in from it.
fn doorways(h: &HouseWalk) -> Vec<((f64, f64), (f64, f64))> {
    let s = h.spec;
    let mut out = Vec::new();
    for cut in h.cuts.iter().filter(|c| c.door && c.floor == 0) {
        let (u, v) = ((cut.lo + cut.hi) * 0.5, (cut.t0 + cut.t1) * 0.5);
        let (a, f) = if cut.along_i { (u, v) } else { (v, u) };
        let (mid, edge) = if cut.along_i { ((s.front_b - s.d * 0.5, s.d * 0.5), f) } else { ((s.shift, s.w * 0.5), a) };
        if (edge - mid.0).abs() < mid.1 - 24.0 {
            continue; // an inner door
        }
        let out_way = if edge > mid.0 { 1.0 } else { -1.0 };
        let (da, df) = if cut.along_i { (0.0, out_way) } else { (out_way, 0.0) };
        out.push((housewalk::to_world(&s, a + da * 45.0, f + df * 45.0), housewalk::to_world(&s, a - da * 55.0, f - df * 55.0)));
    }
    out
}

fn enter(c: &mut Check, g: &mut Game, civic: u8, near: (f64, f64), count: usize, name: &str) {
    put(g, near);
    for _ in 0..60 {
        frame(g, &keys(0));
    }
    let found = houses(g, civic);
    c.line(found.len() == count, &format!("{}: {} of {} with rooms", name, found.len(), count));
    for (i, k) in found {
        set_all_doors(g, true);
        let ways = doorways(&g.world.slots[i].open[k]);
        let base = g.world.slots[i].open[k].spec.base;
        let mut through = 0;
        for (from, to) in ways.iter() {
            g.ch.place(from.0, from.1, 0.0);
            g.ch.z = base + housewalk::GROUND_UP;
            frame(g, &keys(0));
            run_to(g, *to, 120);
            if left(g, *to) < 45.0 && g.world.indoors(g.ch.x, g.ch.y, g.ch.z + 30.0) {
                through += 1;
            }
        }
        let want = if civic == civic::BOATSHED { 2 } else { 1 };
        c.line(ways.len() == want && through == want, &format!("{}: in at {} of {} doorways", name, through, ways.len()));
    }
}

// Something out of doors: whoever stands in its middle is put out of it.
fn solid(c: &mut Check, g: &mut Game, p: (f64, f64), name: &str) {
    put(g, p);
    let (mut x, mut y) = p;
    let mut scratch = Vec::new();
    let z = g.world.footing(x, y);
    g.world.collide_circle(&mut x, &mut y, 12.0, z, &mut scratch);
    c.line((x - p.0).abs() + (y - p.1).abs() > 2.0, &format!("{} stops people", name));
}

fn built(c: &mut Check, g: &mut Game, port: &Quay, village: &Quay) {
    g.world.set_rich(true);
    g.enable_houses();
    let wreck = port.at.at(-520.0, 1900.0);
    enter(c, g, civic::FREIGHTER, wreck, 1, "the wreck");
    enter(c, g, civic::LIGHTHOUSE, port.at.at(3450.0, 60.0), 1, "the lighthouse");
    enter(c, g, civic::SMOKEHOUSE, village.at.at(-1300.0, -550.0), 1, "the smokehouse");
    enter(c, g, civic::BOATSHED, village.at.at(-640.0, 750.0), 2, "the boat sheds");
    for (a, o, name) in [(-950.0, -760.0, "a fish rack"), (-1520.0, 425.0, "a line of nets"), (-1120.0, -720.0, "a barrel"), (-720.0, -300.0, "a turned boat"), (1825.0, 0.0, "the lamp post on the jetty's end")] {
        solid(c, g, village.at.at(a, o), name);
    }
    // the hull reaches past the lot at both ends, and is as hard there
    solid(c, g, port.at.at(-30.0, 2270.0), "the wreck's bow, past its lot,");
    solid(c, g, port.at.at(-1010.0, 2270.0), "the wreck's stern, past its lot,");
    // in the hold, a while: somebody is there, though this is not the first house of the life
    // (and with dice whose first throw, above survive_haunt's 0.6, would leave another house empty)
    let mut seed = 1u32;
    while fang::rng::Rng::new(seed).next_f32() < 0.6 {
        seed += 2;
    }
    survival_mut(g).haunt = Haunt::new(seed);
    survival_mut(g).haunt.count = 1;
    put(g, wreck);
    for _ in 0..60 {
        frame(g, &keys(0));
    }
    let hold = houses(g, civic::FREIGHTER);
    c.line(hold.len() == 1, "the wreck: there again when one comes back");
    for (i, k) in hold {
        set_all_doors(g, true);
        let ways = doorways(&g.world.slots[i].open[k]);
        let base = g.world.slots[i].open[k].spec.base;
        if let Some((_, to)) = ways.first() {
            survival_mut(g).foes.list.clear();
            g.ch.place(to.0, to.1, 0.0);
            g.ch.z = base + housewalk::GROUND_UP;
            for _ in 0..200 {
                frame(g, &keys(0));
            }
            let h = &g.world.slots[i].open[k];
            let waits = crate::harness::survival(g).foes.list.iter().any(|z| z.alive() && h.indoors(z.x, z.y, z.z + 30.0));
            c.line(waits, "the wreck: something waits in it");
        }
    }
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
    for (kind, name) in [(PORT, "port"), (FISHERS, "fishermen"), (FERRY, "ferry"), (FERRY_ISLE, "ferry across")] {
        if let Some(q) = places.quay(kind) {
            for k in 0..q.decks.len() {
                if q.decks[k].a0 < 0.0 {
                    floor(c, &mut g, q, k, name);
                }
            }
        }
    }
    if let (Some(port), Some(village)) = (places.quay(PORT), places.quay(FISHERS)) {
        built(c, &mut g, port, village);
    }
}
