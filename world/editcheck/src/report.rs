// The two commands: `check FILE` says what each edit does, `things` lists what can be removed round a place.

use worldgen::edits::{self, chunk_of, Edits, Place};
use worldgen::organic_rng::{js_cos, js_sin};
use worldgen::terrain::Ctx;
use worldlib::airfield;
use worldlib::cardrive::{HALF_LENGTH, HALF_WIDTH};
use worldlib::chunk::{surf, LIFT_N, WATER_Y};
use worldlib::editfile;
use worldlib::town::{self, HouseSpec};
use worldlib::world::World;

use crate::indoor;
use crate::things::{self, Chunks};

const LOOK_ROUND: f64 = 1000.0; // how far a removal that takes nothing is helped to the nearest thing
const SAMPLE: f64 = 32.0; // a placed house's footprint is looked at this finely
const UNEVEN: f64 = 60.0; // ground that differs by more under a placed house is warned of

fn switches(e_world: &str, organic: bool, relief: bool) {
    println!("world {} {}: richer look, cars, airfields, mountain layer {}", e_world, if organic { "organic" } else { "grid" }, if relief { "on" } else { "off" });
}

pub fn things(args: &[String], relief: bool, rooms: bool) -> i32 {
    let idx = match worldlib::seeds::seed_index(&args[0]) {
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
    if rooms {
        indoor::said_world();
        let mut w = indoor::world(idx, organic, relief, None);
        let mut lines = Vec::new();
        indoor::list(&mut w, v[0], v[1], v[2], &mut lines);
        for line in lines.iter() {
            println!("{}", line);
        }
        return 0;
    }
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

// A rectangle: its middle, the unit vector of its first side and half of each side.
#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    ux: f64,
    uy: f64,
    hu: f64,
    hv: f64,
}

fn footprint(p: &Place) -> Rect {
    let (w, d) = p.dimensions();
    Rect { x: p.x, y: p.y, ux: -p.fy, uy: p.fx, hu: w * 0.5, hv: d * 0.5 }
}

fn seeded(s: &HouseSpec) -> Rect {
    let (x, y) = town::house_centre(s);
    Rect { x: x, y: y, ux: -s.fy, uy: s.fx, hu: s.w * 0.5, hv: s.d * 0.5 }
}

// Do two rectangles cover common ground? They do not when along a side of one of them they are apart.
fn cross(a: &Rect, b: &Rect) -> bool {
    let axes = [[a.ux, a.uy], [-a.uy, a.ux], [b.ux, b.uy], [-b.uy, b.ux]];
    for i in 0..4 {
        let (nx, ny) = (axes[i][0], axes[i][1]);
        let half = |r: &Rect| r.hu * (r.ux * nx + r.uy * ny).abs() + r.hv * (r.ux * ny - r.uy * nx).abs();
        if ((b.x - a.x) * nx + (b.y - a.y) * ny).abs() >= half(a) + half(b) {
            return false;
        }
    }
    true
}

// How many generated things the placed house takes that the file's removals do not take already.
fn taken(w: &mut World, chunks: &mut Chunks, e: &Edits, p: &Place) -> usize {
    let mut removals = e.clone();
    removals.places.clear();
    let (width, depth) = p.dimensions();
    let list = chunks.within(w, edits::ALL, p.x, p.y, (width * width + depth * depth).sqrt() * 0.5 + edits::TAKEN_ROUND);
    let mut n = 0;
    for (_d, t) in list.iter() {
        if p.from_footprint(t.x, t.y) <= edits::TAKEN_ROUND && !removals.gone(t.kind, t.x, t.y) {
            n += 1;
        }
    }
    n
}

// What is wrong with where a placed house stands: by the seed's own world, which `w` is.
pub fn house_trouble(w: &mut World, chunks: &mut Chunks, e: &Edits, p: &Place) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let (width, depth) = p.dimensions();
    let (na, nf) = ((width / SAMPLE).ceil() as usize, (depth / SAMPLE).ceil() as usize);
    let (mut road, mut water) = (false, false);
    let (mut low, mut high) = (1.0e9f64, -1.0e9f64);
    for j in 0..(nf + 1) {
        for i in 0..(na + 1) {
            let a = width * ((i as f64) / (na as f64) - 0.5);
            let f = depth * ((j as f64) / (nf as f64) - 0.5);
            let x = p.x - p.fy * a + p.fx * f;
            let y = p.y + p.fx * a + p.fy * f;
            let cx = chunk_of(x);
            let cy = chunk_of(y);
            let k = chunks.get(w, cx, cy);
            let c = &chunks.list[k];
            let lx = x - (cx as f64) * 1000.0;
            let ly = y - (cy as f64) * 1000.0;
            let cell = |v: f64| ((v * (LIFT_N as f64) / 1000.0) as usize).min(LIFT_N - 1);
            road = road || (c.lift.len() == LIFT_N * LIFT_N && c.lift[cell(ly) * LIFT_N + cell(lx)] > 0);
            let g = surf(&c.hn, lx, ly);
            water = water || g < WATER_Y;
            low = low.min(g);
            high = high.max(g);
        }
    }
    if road {
        out.push(String::from("on a road"));
    }
    if water {
        out.push(String::from("in water"));
    }
    if high - low > UNEVEN {
        out.push(format!("on ground that differs by {} under it", (high - low).round()));
    }
    let here = footprint(p);
    let k = chunks.get(w, chunk_of(p.x), chunk_of(p.y));
    let (mut house, mut name) = (false, false);
    for o in chunks.list[k].houses.iter() {
        if o.rooftop || !o.house || (!worldgen::civic::fixed(o.civic) && e.gone(edits::HOUSE, o.x, o.y)) {
            continue;
        }
        house = house || cross(&here, &Rect { x: o.x, y: o.y, ux: o.ux, uy: o.uy, hu: o.hu, hv: o.hv });
        name = name || (o.lot_x == p.x && o.lot_y == p.y);
    }
    let mut posts = things::outpost_houses(w, p.x, p.y, 0.0);
    // and an airfield's hangar and control tower, which stay too and which the listed chunk does not name
    let seed = w.seed;
    for cy in -2..3 {
        for cx in -2..3 {
            let (cx, cy) = (chunk_of(p.x) + cx, chunk_of(p.y) + cy);
            let ctx = Ctx::new(&seed, &mut w.cache, cx, cy);
            airfield::add_lots(&ctx, cx, cy, &mut posts);
        }
    }
    for i in 0..posts.len() {
        house = house || cross(&here, &seeded(&posts[i]));
    }
    if house {
        out.push(String::from("on another house"));
    }
    if name {
        out.push(String::from("named as the house of the lot there is: move it a little"));
    }
    for q in e.places.iter() {
        if q.kind != edits::HOUSE || q.line >= p.line {
            continue;
        }
        if q.x == p.x && q.y == p.y {
            out.push(format!("at the same place as the house of line {}", q.line));
        } else if cross(&here, &footprint(q)) {
            out.push(format!("on the house of line {}", q.line));
        }
    }
    out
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
        if o.rooftop || (o.house && !worldgen::civic::fixed(o.civic) && e.gone(edits::HOUSE, o.x, o.y)) {
            continue;
        }
        let dx = p.x - o.x;
        let dy = p.y - o.y;
        if (dx * o.ux + dy * o.uy).abs() <= o.hu && (dy * o.ux - dx * o.uy).abs() <= o.hv {
            out.push(String::from("in a house"));
            break;
        }
    }
    let placed = e.places.iter().any(|q| q.kind == edits::HOUSE && q.from_footprint(p.x, p.y) <= 0.0);
    if placed && !out.iter().any(|m| m == "in a house") {
        out.push(String::from("in a house"));
    }
    for q in e.places.iter() {
        if q.kind != edits::HOUSE && q.line < p.line && overlap(p, q) {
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
    let idx = match worldlib::seeds::seed_index(&e.world) {
        Some(i) => i,
        None => return 2,
    };
    switches(&e.world, e.organic, relief);
    // the furniture lines' own world, made when the file has any
    let mut inside: Option<World> = None;
    if e.pieces_gone.len() > 0 || e.pieces_placed.len() > 0 {
        indoor::said_world();
        inside = Some(indoor::world(idx, e.organic, relief, Some(e.clone())));
    }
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
        for g in e.pieces_gone.iter() {
            if g.line != n {
                continue;
            }
            if let Some(inside) = &mut inside {
                let (warns, said) = indoor::check(inside, g);
                if warns {
                    warnings += 1;
                    println!("line {}: warning: {}: {}", n, code, said);
                } else {
                    println!("line {}: {}: {}", n, code, said);
                }
            }
        }
        for g in e.pieces_placed.iter() {
            if g.line != n {
                continue;
            }
            if let Some(inside) = &mut inside {
                let (warns, said) = indoor::check_placed(inside, &e, g);
                if warns {
                    warnings += 1;
                    println!("line {}: warning: {}: {}", n, code, said);
                } else {
                    println!("line {}: {}: {}", n, code, said);
                }
            }
        }
        for p in e.places.iter() {
            if p.line != n {
                continue;
            }
            let house = p.kind == edits::HOUSE;
            let bad = if house { house_trouble(&mut w, &mut chunks, &e, p) } else { trouble(&mut w, &mut chunks, &e, p) };
            if house {
                let k = taken(&mut w, &mut chunks, &e, p);
                let goes = if k == 0 { String::new() } else if k == 1 { String::from(", and 1 thing that stood there goes") } else { format!(", and {} things that stood there go", k) };
                println!("line {}: {}: adds 1{}", n, code, goes);
            } else if bad.len() == 0 {
                println!("line {}: {}: ok", n, code);
            }
            for m in bad.iter() {
                warnings += 1;
                println!("line {}: warning: {}: {}", n, code, m);
            }
        }
    }
    println!("{} removals, {} placings, {} warnings", e.removals.len() + e.pieces_gone.len(), e.places.len() + e.pieces_placed.len(), warnings);
    if warnings > 0 {
        1
    } else {
        0
    }
}
