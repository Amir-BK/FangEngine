// The two commands: `check FILE` says what each edit does, `things` lists what can be removed round a place.

use worldgen::edits::{self, chunk_of, Edits, Place};
use worldgen::organic_rng::{js_cos, js_sin};
use worldgen::outposts::NUCLEAR;
use worldlib::cardrive::{HALF_LENGTH, HALF_WIDTH};
use worldlib::chunk::{surf, LIFT_N, WATER_Y};
use worldlib::editfile;
use worldlib::world::World;

use crate::things::{self, Chunks};

const LOOK_ROUND: f64 = 1000.0; // how far a removal that takes nothing is helped to the nearest thing

fn switches(e_world: &str, organic: bool, relief: bool) {
    println!("world {} {}: richer look, cars, airfields, mountain layer {}", e_world, if organic { "organic" } else { "grid" }, if relief { "on" } else { "off" });
}

pub fn things(args: &[String], relief: bool) -> i32 {
    let idx = match editfile::seed_index(&args[0]) {
        Some(i) => i,
        None => {
            eprintln!("expected a seed of the game ({}), found '{}'", editfile::seed_names(), args[0]);
            return 2;
        }
    };
    if args[1] != "grid" && args[1] != "organic" {
        eprintln!("expected grid or organic, found '{}'", args[1]);
        return 2;
    }
    let mut v = [0.0f64; 3];
    for i in 0..3 {
        v[i] = match args[2 + i].parse::<f64>() {
            Ok(n) if n.is_finite() && n.abs() <= edits::MAX_PLACE => n,
            _ => {
                eprintln!("expected a number, found '{}'", args[2 + i]);
                return 2;
            }
        };
    }
    if v[2] < 0.0 || v[2] > edits::MAX_WITHIN {
        eprintln!("expected R from 0 to {}, found '{}'", edits::MAX_WITHIN, args[4]);
        return 2;
    }
    let organic = args[1] == "organic";
    switches(&args[0], organic, relief);
    let mut w = things::world_for(idx, organic, relief);
    let mut chunks = Chunks::new();
    let mut list = chunks.within(&mut w, edits::ALL, v[0], v[1], v[2]);
    let houses = things::houses_within(&mut w, v[0], v[1], v[2]);
    for i in 0..houses.len() {
        list.push(houses[i]);
    }
    things::sort_near(&mut list);
    for (d, t) in list.iter() {
        // a bush has no name of its own: only `all` takes it
        if t.kind != edits::BUSH {
            println!("thing kind={} x={} y={} away={}", edits::KINDS[t.kind as usize], t.x.round() as i64, t.y.round() as i64, d.round() as i64);
        }
    }
    0
}

// How far (x, y) is from the rectangle of a placed car, 0 on it.
fn from_car(car: &Place, x: f64, y: f64) -> f64 {
    let a = car.turn * (3.141592653589793 / 180.0);
    let (ux, uy) = (js_cos(a), js_sin(a));
    let dx = x - car.x;
    let dy = y - car.y;
    let along = ((dx * ux + dy * uy).abs() - HALF_LENGTH).max(0.0);
    let across = ((dy * ux - dx * uy).abs() - HALF_WIDTH).max(0.0);
    (along * along + across * across).sqrt()
}

// Do two placed things stand on each other? A car by its rectangle, anything else by the circle of its room.
fn overlap(p: &Place, q: &Place) -> bool {
    if p.kind == edits::CAR {
        return from_car(p, q.x, q.y) < room(q);
    }
    if q.kind == edits::CAR {
        return from_car(q, p.x, p.y) < room(p);
    }
    let dx = p.x - q.x;
    let dy = p.y - q.y;
    let need = room(p) + room(q);
    dx * dx + dy * dy < need * need
}

// How much room a placed thing takes (a car beside another: half its width).
fn room(p: &Place) -> f64 {
    match p.kind {
        edits::TREE => 12.0 * p.size,
        edits::ROCK => 35.0 * p.size,
        edits::CAR => HALF_WIDTH,
        edits::LAMP | edits::MAILBOX | edits::HYDRANT | edits::SIGN => 7.0,
        edits::BIN => 11.0,
        edits::BENCH => 20.0,
        edits::SHED => 55.0,
        edits::TABLE => 30.0,
        _ => 15.0,
    }
}

// What is wrong with where a placing stands.
fn trouble(w: &mut World, chunks: &mut Chunks, e: &Edits, p: &Place) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let cx = chunk_of(p.x);
    let cy = chunk_of(p.y);
    let i = chunks.get(w, cx, cy);
    let c = &chunks.list[i];
    let lx = p.x - (cx as f64) * 1000.0;
    let ly = p.y - (cy as f64) * 1000.0;
    let cell = |v: f64| ((v * (LIFT_N as f64) / 1000.0) as usize).min(LIFT_N - 1);
    if c.lift.len() == LIFT_N * LIFT_N && c.lift[cell(ly) * LIFT_N + cell(lx)] > 0 {
        out.push(String::from("on a road"));
    }
    if surf(&c.hn, lx, ly) < WATER_Y {
        out.push(String::from("in water"));
    }
    for o in c.houses.iter() {
        // (not in a house the file takes away, nor in what stood on its roof)
        if o.rooftop || (o.house && o.civic < NUCLEAR && e.gone(edits::HOUSE, o.x, o.y)) {
            continue;
        }
        let dx = p.x - o.x;
        let dy = p.y - o.y;
        if (dx * o.ux + dy * o.uy).abs() <= o.hu && (dy * o.ux - dx * o.uy).abs() <= o.hv {
            out.push(String::from("in a house"));
            break;
        }
    }
    for q in e.places.iter() {
        if q.line < p.line && overlap(p, q) {
            out.push(format!("on the thing of line {}", q.line));
            break;
        }
    }
    out
}

// 0: no error and no warning; 1: warnings; 2: the file cannot be used.
pub fn check(path: &str, relief: bool) -> i32 {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            println!("{}: cannot read the file: {}", path, e);
            return 2;
        }
    };
    let e = match editfile::parse(&text) {
        Ok(e) => e,
        Err(errors) => {
            for m in errors.iter() {
                println!("{}", m);
            }
            println!("{} errors", errors.len());
            return 2;
        }
    };
    let idx = match editfile::seed_index(&e.world) {
        Some(i) => i,
        None => return 2,
    };
    switches(&e.world, e.organic, relief);
    let mut w = things::world_for(idx, e.organic, relief);
    let mut chunks = Chunks::new();
    let mut warnings = 0;
    let mut n = 0u32;
    for raw in text.lines() {
        n += 1;
        let code = match raw.find('#') {
            Some(i) => &raw[..i],
            None => raw,
        };
        let code = code.trim();
        for r in e.removals.iter() {
            if r.line != n {
                continue;
            }
            let house = r.kind == edits::HOUSE;
            let taken = if house { things::houses_within(&mut w, r.x, r.y, r.r) } else { chunks.within(&mut w, r.kind, r.x, r.y, r.r) };
            if taken.len() > 0 {
                println!("line {}: {}: takes {}", n, code, taken.len());
                continue;
            }
            warnings += 1;
            let what = if r.kind == edits::ALL { "thing" } else { edits::KINDS[r.kind as usize] };
            if house && things::outpost_within(&mut w, r.x, r.y, r.r) {
                println!("line {}: warning: {}: an outpost's building is there, which stays", n, code);
                continue;
            }
            let far = r.r.max(LOOK_ROUND);
            let mut near = if house { things::houses_within(&mut w, r.x, r.y, far) } else { chunks.within(&mut w, r.kind, r.x, r.y, far) };
            things::sort_near(&mut near);
            if near.len() > 0 {
                let (d, t) = near[0];
                println!("line {}: warning: {}: nothing there; the nearest {} is at {} {}, {} away", n, code, what, t.x.round() as i64, t.y.round() as i64, d.round() as i64);
            } else {
                println!("line {}: warning: {}: nothing there, and no {} within {}", n, code, what, r.r.max(LOOK_ROUND));
            }
        }
        for p in e.places.iter() {
            if p.line != n {
                continue;
            }
            let bad = trouble(&mut w, &mut chunks, &e, p);
            if bad.len() == 0 {
                println!("line {}: {}: ok", n, code);
            }
            for m in bad.iter() {
                warnings += 1;
                println!("line {}: warning: {}: {}", n, code, m);
            }
        }
    }
    println!("{} removals, {} placings, {} warnings", e.removals.len(), e.places.len(), warnings);
    if warnings > 0 {
        1
    } else {
        0
    }
}
