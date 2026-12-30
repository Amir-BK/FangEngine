// roomcheck - do the rooms of every kind of building make sense to somebody who lives in them? furnishcheck asks whether the houses' pieces
// break a rule of the placer; this asks what a visitor sees, of the open house as worldlib builds it, homes and public buildings alike:
//   window  a piece that stands higher than the sill before a window, or one on the wall that laps over a window's frame or sill
//   door    a piece in a doorway, or within 26 of one
//   way     a piece in the straight way between two doors that face each other across a room
//   pocket  floor that a body could stand on in the empty room and still could, but that the furniture has shut off
//   use     a piece that cannot be got at where it is used: a bed at one of its long sides or its foot, a chair at any, others at their front
//   back    a piece for a wall (a wardrobe, a shelf, a stove) that shows its back to the room
//   wall    a piece that stands in a wall or a rail
//   loot    a thing of the survival game that lies inside something built in (cell walls, a hearth), over a few rolls
//   bare    a room with less than BARE of its floor under furniture (not one that is only gone through)
//   sill    a window whose sill is less than SILL over a floor, a gallery or a stair's landing at its foot, or that one of them crosses
//   roomcheck [SEEDS [NAME]]      one line for each kind of building, then ALL PASS or how many faults; SEEDS houses of each size (default 60)
//   roomcheck list [SEEDS [NAME]] every fault, with its place
// Build and run: bash tools/wsl.sh tools/check-rooms.sh
use worldgen::houseplan::ROOM_HALL;
use worldgen::furnish::*;
use worldgen::hash::Seed;
use worldgen::terrain::{Cache, Ctx};
use worldlib::doors::Doors;
use worldlib::housewalk::{piece_block, Block, HouseWalk, PlanSlot};
use worldlib::samples::{samples, Sample};

const BODY: f64 = 14.0;
const STEP: f64 = 4.0;
const POCKET: f64 = 784.0; // square units of standing room (places for a body's middle) that make a pocket: a body's own width squared
const REACH: f64 = 30.0;
const BARE: f64 = 0.045;
const SILL: f64 = 20.0; // 60 cm: a window's sill is 26 over its storey's floor
const NAMES: [&str; 10] = ["window", "door", "pocket", "use", "back", "bare", "wall", "loot", "way", "sill"];

struct Grid {
    a0: f64,
    f0: f64,
    nx: usize,
    ny: usize,
}

impl Grid {
    fn at(&self, n: usize) -> (f64, f64) {
        (self.a0 + ((n % self.nx) as f64 + 0.5) * STEP, self.f0 + ((n / self.nx) as f64 + 0.5) * STEP)
    }

    fn shut(&self, free: &mut Vec<bool>, b: &Block, r: f64) {
        let lo = |v: f64, o: f64| (((v - r - o) / STEP).floor() - 1.0).max(0.0) as usize;
        for j in lo(b.f0, self.f0)..self.ny {
            for i in lo(b.a0, self.a0)..self.nx {
                let (a, f) = self.at(j * self.nx + i);
                if a > b.a1 + r {
                    break;
                }
                if f > b.f1 + r {
                    return;
                }
                if away(b, a, f) < r {
                    free[j * self.nx + i] = false;
                }
            }
        }
    }

    // Marks what is reached from `todo` over free places.
    fn flood(&self, free: &Vec<bool>, mut todo: Vec<usize>) -> Vec<bool> {
        let mut seen = vec![false; free.len()];
        while let Some(n) = todo.pop() {
            if seen[n] || !free[n] {
                continue;
            }
            seen[n] = true;
            let i = n % self.nx;
            if i > 0 {
                todo.push(n - 1);
            }
            if i + 1 < self.nx {
                todo.push(n + 1);
            }
            if n >= self.nx {
                todo.push(n - self.nx);
            }
            if n + self.nx < free.len() {
                todo.push(n + self.nx);
            }
        }
        seen
    }
}

// Houses with nothing broken in them.
fn unharmed(worked: bool) -> Doors {
    let mut doors = Doors::none();
    doors.worked = worked;
    doors
}

fn away(b: &Block, a: f64, f: f64) -> f64 {
    let (x, y) = (a - a.max(b.a0).min(b.a1), f - f.max(b.f0).min(b.f1));
    (x * x + y * y).sqrt()
}

fn meet(b: &Block, a0: f64, a1: f64, f0: f64, f1: f64) -> bool {
    b.a0 < a1 - 0.3 && a0 < b.a1 - 0.3 && b.f0 < f1 - 0.3 && f0 < b.f1 - 0.3
}

// The strip `deep` before side `turn` of a block.
fn before(b: &Block, turn: u8, deep: f64) -> (f64, f64, f64, f64) {
    match turn % 4 {
        0 => (b.a0, b.a1, b.f1, b.f1 + deep),
        1 => (b.a1, b.a1 + deep, b.f0, b.f1),
        2 => (b.a0, b.a1, b.f0 - deep, b.f0),
        _ => (b.a0 - deep, b.a0, b.f0, b.f1),
    }
}

// Is a place on that side of a block, and not beside or behind it?
fn beyond(b: &Block, turn: u8, a: f64, f: f64) -> bool {
    match turn % 4 {
        0 => f > b.f1,
        1 => a > b.a1,
        2 => f < b.f0,
        _ => a < b.a0,
    }
}

struct Fault {
    what: usize,
    text: String,
}

// The windows that are too low for somebody who stands before them, whatever he stands on: the storey's own floor, one put in between
// (a gallery, a step), or a flight of stairs.
fn low_sills(h: &HouseWalk, out: &mut Vec<Fault>) {
    for c in h.cuts.iter() {
        if c.door || c.side < 0 {
            continue;
        }
        let back = c.side == 0 || c.side == 2; // the house is on the larger side of this wall
        let mut worst: Option<(f64, &str)> = None;
        for deep in [6.0, 18.0] {
            let v = if back { c.t1 + deep } else { c.t0 - deep };
            for n in 0..9 {
                let u = c.lo + (c.hi - c.lo) * (n as f64 + 0.5) / 9.0;
                let (a, f) = if c.along_i { (u, v) } else { (v, u) };
                let mut stand = |z: f64, on: &'static str| {
                    if z > c.z0 - SILL && z < c.z1 && worst.map(|w| z > w.0).unwrap_or(true) {
                        worst = Some((z, on));
                    }
                };
                stand(h.floor_z(c.floor), "floor");
                for b in h.floors.iter() {
                    if a > b.a0 && a < b.a1 && f > b.f0 && f < b.f1 {
                        stand(b.z1, "floor");
                    }
                }
                for q in h.stairs.iter() {
                    if let Some(z) = q.surface(a, f, c.z1) {
                        stand(z, if q.half() && (z - (q.b.z0 + q.b.z1) * 0.5).abs() < 0.5 { "landing" } else { "stairs" });
                    }
                }
            }
        }
        if let Some((z, on)) = worst {
            let mid = (c.lo + c.hi) * 0.5 - if c.along_i { h.a0 } else { h.f0 };
            out.push(Fault { what: 9, text: format!("floor {} side {} at {:.0}: its sill {:.0} over the {}", c.floor, c.side, mid, c.z0 - z, on) });
        }
    }
}

fn look(ctx: &Ctx, seed: &Seed, bounds: &Vec<worldlib::spots::Bounds>, s: &Sample) -> (Vec<Fault>, usize, f64, f64) {
    let spec = s.spec;
    let mut slot = PlanSlot::new(seed, &spec, 0, 0);
    while !slot.ready() {
        slot.furnish_next(seed, &spec);
    }
    let doors = unharmed(true);
    let mut h = HouseWalk::new(ctx, &spec, &slot.plan, spec.base, true, &doors);
    worldlib::samples::fit(&mut h);
    let fitted = h.pieces.clone();
    let mut out: Vec<Fault> = Vec::new();
    low_sills(&h, &mut out);
    let mut things = Vec::new();
    for roll in 0..12 {
        worldlib::survive_loot::lay_house(worldgen::hash::mix(roll, 7), &h, &slot.plan, &slot.pieces, bounds, &mut things);
        for t in things.iter() {
            let (a, f) = worldlib::housewalk::to_local(&spec, t.x, t.y);
            if fitted.iter().any(|b| t.z > b.z0 - 0.5 && t.z < b.z1 - 1.0 && meet(b, a - 1.0, a + 1.0, f - 1.0, f + 1.0)) {
                out.push(Fault { what: 7, text: format!("{} at {:.0} {:.0}", worldlib::survive_loot::word(t.stack.item), a - h.a0, f - h.f0) });
            }
        }
    }
    let (mut rooms, mut floor_area, mut under) = (0, 0.0, 0.0);
    for k in 0..h.storeys {
        let z = h.floor_z(k);
        let (a0, a1, f0, f1) = h.foot(k);
        let g = Grid { a0: a0, f0: f0, nx: ((a1 - a0) / STEP).ceil() as usize, ny: ((f1 - f0) / STEP).ceil() as usize };
        let mut empty = vec![true; g.nx * g.ny];
        for b in h.solid.iter().chain(fitted.iter()) {
            if b.z0 < z + 50.0 && b.z1 > z + 8.0 {
                g.shut(&mut empty, b, BODY);
            }
        }
        for fl in h.stairs.iter() {
            if fl.floor == k || fl.floor + 1 == k {
                g.shut(&mut empty, &fl.b, BODY);
            }
        }
        let here: Vec<(usize, Piece, Block)> = (0..slot.pieces.len()).filter(|n| slot.pieces[*n].floor == k).map(|n| (n, slot.pieces[n], piece_block(&spec, &slot.pieces[n]))).collect();
        let raised = |p: &Piece| p.base > 40.0; // on a gallery
        let mut free = empty.clone();
        for (_, p, b) in here.iter() {
            if p.blocks && !raised(p) {
                g.shut(&mut free, b, BODY);
            }
        }
        // from every doorway and stair, as one comes in
        let mut from = Vec::new();
        for n in 0..empty.len() {
            let (a, f) = g.at(n);
            let door = h.cuts.iter().any(|c| c.floor == k && c.door && {
                let (u, v) = if c.along_i { (a, f) } else { (f, a) };
                u > c.lo && u < c.hi && v > c.t0 - 20.0 && v < c.t1 + 20.0
            });
            let stair = h.stairs.iter().any(|q| (q.floor == k || q.floor + 1 == k) && away(&q.b, a, f) < BODY + 6.0);
            if (door || stair) && empty[n] {
                from.push(n);
            }
        }
        let could = g.flood(&empty, from.clone());
        let can = g.flood(&free, from.clone());
        // to use a thing one pulls out the chair that stands at it, and steps past a coffee table
        let mut pulled = empty.clone();
        for (_, p, b) in here.iter() {
            if p.blocks && !raised(p) && p.kind != CHAIR && p.kind != COFFEE_TABLE {
                g.shut(&mut pulled, b, BODY);
            }
        }
        let near = g.flood(&pulled, from);
        let name = |p: &Piece| format!("{} floor {} room {} at {:.0} {:.0} turn {}", kind_name(p.kind), k, p.room, p.x, p.y, p.turn);
        // pockets: patches of what could be reached, is still free, and is not reached
        let mut left: Vec<bool> = (0..free.len()).map(|n| could[n] && free[n] && !can[n]).collect();
        for n in 0..left.len() {
            if left[n] {
                let patch = g.flood(&left, vec![n]);
                let count = patch.iter().filter(|x| **x).count();
                for m in 0..left.len() {
                    left[m] = left[m] && !patch[m];
                }
                if count as f64 * STEP * STEP >= POCKET {
                    let (a, f) = g.at(n);
                    out.push(Fault { what: 2, text: format!("floor {}: {:.0} square units shut off round {:.0} {:.0}", k, count as f64 * STEP * STEP, a - a0, f - f0) });
                }
            }
        }
        for (i, c) in h.cuts.iter().enumerate() {
            for e in h.cuts.iter().skip(i + 1) {
                let (lo, hi) = (c.lo.max(e.lo), c.hi.min(e.hi));
                if !c.door || !e.door || c.floor != k || e.floor != k || c.along_i != e.along_i || hi - lo < 2.0 * BODY {
                    continue;
                }
                let (from, to) = if c.t1 < e.t0 { (c.t1, e.t0) } else { (e.t1, c.t0) };
                let mid = (lo + hi) * 0.5;
                let (x0, x1, y0, y1) = if c.along_i { (mid - BODY, mid + BODY, from + 1.0, to - 1.0) } else { (from + 1.0, to - 1.0, mid - BODY, mid + BODY) };
                // (one room: no wall between them)
                if to - from < 30.0 || h.solid.iter().any(|w| w.z0 < z + 30.0 && w.z1 > z + 8.0 && meet(w, x0, x1, y0, y1)) {
                    continue;
                }
                for (_, p, b) in here.iter() {
                    if p.blocks && !raised(p) && b.z0 < z + 40.0 && meet(b, x0, x1, y0, y1) {
                        out.push(Fault { what: 8, text: name(p) });
                    }
                }
            }
        }
        for (_, p, b) in here.iter() {
            let hung = p.kind == PICTURE || p.kind == MIRROR;
            if !raised(p) && h.solid.iter().chain(h.rails.iter().map(|r| &r.b)).any(|w| w.z0 < b.z1 - 1.0 && w.z1 > b.z0 + 1.0 && meet(w, b.a0 + 0.5, b.a1 - 0.5, b.f0 + 0.5, b.f1 - 0.5)) {
                out.push(Fault { what: 6, text: name(p) });
            }
            for c in h.cuts.iter() {
                if c.floor != k || p.kind == RUG || raised(p) {
                    continue;
                }
                if c.door {
                    let d = 26.0;
                    let (x0, x1, y0, y1) = if c.along_i { (c.lo, c.hi, c.t0 - d, c.t1 + d) } else { (c.t0 - d, c.t1 + d, c.lo, c.hi) };
                    if p.blocks && b.z0 < c.z1 && meet(b, x0, x1, y0, y1) {
                        out.push(Fault { what: 1, text: name(p) });
                    }
                    continue;
                }
                // the frame and the sill lie round the hole; what stands is before a window when it is over the sill and near the wall
                let (m, d) = if hung { (8.0, 6.0) } else { (0.0, 20.0) };
                let (x0, x1, y0, y1) = if c.along_i { (c.lo - m, c.hi + m, c.t0 - d, c.t1 + d) } else { (c.t0 - d, c.t1 + d, c.lo - m, c.hi + m) };
                if b.z1 > c.z0 + 3.0 && b.z0 < c.z1 && meet(b, x0, x1, y0, y1) && !(p.kind == CHAIR || p.kind == TABLE_LAMP) {
                    out.push(Fault { what: 0, text: name(p) });
                }
            }
            if hung || p.kind == RUG || p.kind == TABLE_LAMP || p.kind == FLOOR_LAMP || p.kind == PLANT || p.kind == COAT_STAND || p.kind == NIGHTSTAND || p.kind == COFFEE_TABLE || raised(p) {
                continue;
            }
            // where it is used from
            let sides: &[u8] = match p.kind {
                BED => &[1, 3, 0],
                TABLE | CHAIR | ARMCHAIR => &[0, 1, 2, 3],
                COUNTER | DESK => &[0, 2],
                _ => &[0],
            };
            let ok = sides.iter().any(|q| {
                // (somewhere before that side, an arm's length off)
                let (x0, x1, y0, y1) = before(b, (p.turn + q) % 4, REACH);
                (0..near.len()).any(|n| near[n] && { let (a, f) = g.at(n); a > x0 - BODY && a < x1 + BODY && f > y0 - BODY && f < y1 + BODY && beyond(b, (p.turn + q) % 4, a, f) && away(b, a, f) < REACH })
            });
            if !ok {
                out.push(Fault { what: 3, text: name(p) });
            }
            // (a rack of a store stands free; a shelf is shallower)
            let walled = !(p.kind == BOOKSHELF && p.hx.min(p.hy) > 10.0) && [WARDROBE, BOOKSHELF, FRIDGE, STOVE, SINK, TV, DRESSER, BASIN, TOILET, SHOE_CABINET].contains(&p.kind);
            if walled {
                let (x0, x1, y0, y1) = before(b, p.turn + 2, 8.0);
                let mid = Block::new(x0, x1, y0, y1, z + 5.0, z + 20.0);
                let backed = h.solid.iter().any(|w| w.z0 < z + 20.0 && w.z1 > z + 8.0 && meet(w, mid.a0, mid.a1, mid.f0, mid.f1))
                    || here.iter().any(|(_, q, w)| q.blocks && q.room == p.room && q.kind == p.kind && !(q.x == p.x && q.y == p.y) && meet(w, mid.a0, mid.a1, mid.f0, mid.f1));
                if !backed {
                    out.push(Fault { what: 4, text: name(p) });
                }
            }
        }
        for r in 0..slot.plan.floors[k].rooms.len() {
            let room = &slot.plan.floors[k].rooms[r];
            let (cx, cy) = (spec.w / slot.plan.cw as f64, spec.d / slot.plan.ch as f64);
            let area: f64 = room.rects.iter().map(|q| (q[2] - q[0]) * cx * (q[3] - q[1]) * cy).sum();
            let used: f64 = here.iter().filter(|(_, p, _)| p.room == r && p.blocks).map(|(_, p, _)| p.hx * p.hy * 4.0).sum();
            let place = |b: &Block| slot.plan.floors[k].room_at(((b.a0 + b.a1) * 0.5 - h.a0) / cx, ((b.f0 + b.f1) * 0.5 - h.f0) / cy, slot.plan.cw, slot.plan.ch) == r as i32;
            let used = used + fitted.iter().filter(|b| (b.z0 - z).abs() < 6.0 && b.z1 > z + 8.0 && place(b)).map(|b| (b.a1 - b.a0) * (b.f1 - b.f0)).sum::<f64>();
            rooms += 1;
            floor_area += area;
            under += used;
            // (a stair hall, a landing and a storey of a tower are to go through)
            let through = worldlib::samples::passage(room.kind) || h.stairs.iter().any(|q| q.floor == k || q.floor + 1 == k) && slot.plan.floors[k].rooms.len() == 1;
            // (and a home's hall needs its floor)
            let least = if room.kind == ROOM_HALL { BARE * 0.7 } else { BARE };
            if area > 12000.0 && used < area * least && !through {
                out.push(Fault { what: 5, text: format!("floor {} room {} (kind {}): {:.1} percent of {:.0} square units", k, r, room.kind, used / area * 100.0, area) });
            }
        }
    }
    (out, rooms, floor_area, under)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let list = args.first().map(|a| a == "list").unwrap_or(false);
    let rest: Vec<&String> = args.iter().skip(if list { 1 } else { 0 }).collect();
    let seeds: u32 = rest.first().map(|a| a.parse().expect("a number of seeds")).unwrap_or(60);
    let only = rest.get(1).map(|a| a.as_str());
    let seed = Seed::new("dda");
    let mut cache = Cache::new();
    let ctx = Ctx::new(&seed, &mut cache, 0, 0);
    let (_, bounds) = worldlib::survive_loot::item_meshes();
    let all = samples(seeds);
    let mut names: Vec<&str> = Vec::new();
    for s in all.iter() {
        if !names.contains(&s.name) && only.map(|o| o == s.name).unwrap_or(true) {
            names.push(s.name);
        }
    }
    println!("{:<16} {:>6} {:>6}  {}  {:>7}", "building", "houses", "rooms", NAMES.map(|n| format!("{:>7}", n)).join(""), "filled");
    let mut bad = 0;
    // each kind by itself, side by side
    let done: Vec<(String, String, usize)> = std::thread::scope(|sc| {
        let hands: Vec<_> = names.iter().map(|name| {
            let (all, seed, ctx, bounds) = (&all, &seed, &ctx, &bounds);
            sc.spawn(move || {
                let mut count = [0usize; 10];
                let (mut houses, mut rooms, mut area, mut under) = (0, 0, 0.0, 0.0);
                let mut said = String::new();
                for s in all.iter().filter(|s| s.name == *name) {
                    let (faults, r, a, u) = look(ctx, seed, bounds, s);
                    houses += 1;
                    rooms += r;
                    area += a;
                    under += u;
                    for f in faults {
                        count[f.what] += 1;
                        said.push_str(&format!("  {} {} ({:.0} by {:.0}, lot {:.0}): {}: {}\n", name, houses, s.spec.w, s.spec.d, s.spec.lcx, NAMES[f.what], f.text));
                    }
                }
                let line = format!("{:<16} {:>6} {:>6}  {}  {:>6.1}%", name, houses, rooms, count.map(|n| format!("{:>7}", n)).join(""), under / area * 100.0);
                (line, said, count.iter().sum::<usize>())
            })
        }).collect();
        hands.into_iter().map(|h| h.join().expect("a part")).collect()
    });
    for (line, said, n) in done {
        println!("{}", line);
        if list {
            print!("{}", said);
        }
        bad += n;
    }
    if bad == 0 {
        println!("ALL PASS");
    } else {
        println!("{} faults", bad);
        std::process::exit(1);
    }
}
