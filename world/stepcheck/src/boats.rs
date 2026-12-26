// The boats of a shared world (worldlib's fleetboat.rs, docs/design/vehicles.md, "Boats"), in both kinds of world: the same ones as in the game for one,
// solid and listed once, a sail from getting in to getting out with the same bits at every step, the places on board, and the ferry's deck.

use std::collections::HashSet;

use worldlib::boatmodel::{hull, FERRY, MOTOR, ROW};
use worldlib::boats::{hull_point, level_at, Boat, Boats};
use worldlib::character::Character;
use worldlib::fingerprint::Mix;
use worldlib::fleet::{self, Home, Ride, Stand, BOAT, GONE, ROLLS, STANDS};
use worldlib::fleetboat;
use worldlib::obstacle::{Obstacle, KIND_BOAT};
use worldlib::walker::{self, Feet, Press};
use worldlib::world::World;

use crate::fleet::{chunk_at, settle};
use crate::Check;

const STEPS: u32 = walker::STEPS as u32;

fn at_of(s: &Stand) -> (f64, f64, f64) {
    (f64::from_bits(s.x), f64::from_bits(s.y), f64::from_bits(s.angle))
}

// The boxes of boats in the lists of the chunks round one, and how often it is in what stands there.
fn found(w: &mut World, c: [i32; 2], id: u32, home: &Home) -> (usize, usize) {
    let (mut boxes, mut listed) = (0, 0);
    let mut list = Vec::new();
    for k in 0..9 {
        let (x, y) = (c[0] + k % 3 - 1, c[1] + k / 3 - 1);
        boxes += w.get(x, y).map_or(0, |i| w.slots[i].obs.iter().filter(|o| o.kind == KIND_BOAT).count());
        w.fleet_in(x, y, &mut list);
        listed += list.iter().filter(|s| s.id == id && s.stand.home == *home).count();
    }
    (boxes, listed)
}

fn put(a: &mut World, b: &mut World, id: u32, s: &Stand) -> bool {
    a.fleet_put(id, s) && b.fleet_put(id, s)
}

fn both(a: &mut World, b: &mut World, c: [i32; 2]) {
    settle(a, c);
    settle(b, c);
}

pub fn run(check: &mut Check, a: &mut World, b: &mut World) {
    // the game for one's, every berth of the island
    let mut solo = Boats::new();
    solo.settle_all(b);
    let all: Vec<Boat> = solo.berthed().iter().map(|p| p.1).collect();
    let mut named: Vec<(Home, Stand)> = Vec::new();
    let (mut astray, mut other) = (0u32, 0u32);
    // (one world is asked from the first to the last, the other from the last to the first)
    let chunks: Vec<[i32; 2]> = all.iter().map(|b| chunk_at(b.x, b.y)).collect();
    for k in 0..chunks.len() {
        let c = chunks[chunks.len() - 1 - k];
        fleetboat::boats_in(b, c[0], c[1]);
    }
    let mut seen: HashSet<(i32, i32, u16)> = HashSet::new();
    for (k, t) in all.iter().enumerate() {
        let c = chunks[k];
        let mut hit = None;
        for n in 0..8u16 {
            let home = Home { kind: BOAT, cx: c[0], cy: c[1], n: n };
            let s = fleet::seeded(a, &home);
            other += (s != fleet::seeded(b, &home)) as u32;
            if let Some(s) = s {
                if s.x == t.x.to_bits() && s.y == t.y.to_bits() && s.angle == t.angle.to_bits() && s.style == t.kind && s.paint == t.paint {
                    hit = Some((home, s));
                }
            }
        }
        match hit {
            Some(h) => {
                astray += !seen.insert((c[0], c[1], h.0.n)) as u32;
                named.push(h);
            }
            None => astray += 1,
        }
    }
    let kinds: Vec<usize> = [ROW, MOTOR, FERRY].iter().map(|&k| named.iter().filter(|n| n.1.style == k).count()).collect();
    println!("      boats: {} rowing boats, {} motor boats, {} ferry", kinds[0], kinds[1], kinds[2]);
    check.line(kinds[0] > 20 && kinds[1] > 5 && kinds[2] == 1 && astray == 0, &format!("boats: a shared world has the boats of the game for one, each with a number of its own ({} of {} astray)", astray, all.len()));
    check.line(other == 0, &format!("boats: both kinds of world say the same of them, whichever was asked about first ({} not)", other));

    // some of each kind go out
    let mut some: Vec<(Home, Stand)> = Vec::new();
    for (kind, most) in [(ROW, 5), (MOTOR, 5), (FERRY, 1)] {
        let of: Vec<&(Home, Stand)> = named.iter().filter(|n| n.1.style == kind).collect();
        let step = (of.len() / most).max(1);
        some.extend(of.iter().step_by(step).take(most).map(|n| **n));
    }
    let mut near: Vec<Obstacle> = Vec::new();
    let mut body = Character::new();
    let mut hash = Mix::new();
    let (mut apart, mut steps, mut unfit, mut restless, mut lost, mut sinks) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    let (mut entered, mut out, mut went, mut swam, mut decks) = (0u32, 0u32, 0u32, 0u32, 0u32);
    for (k, (home, seeds)) in some.iter().enumerate() {
        let s = *seeds;
        let kind = s.style;
        let (x, y, angle) = at_of(&s);
        let c = chunk_at(x, y);
        both(a, b, c);
        let was = found(a, c, 0, home);
        unfit += (was.1 != 1 || was.0 == 0 || found(b, c, 0, home) != was) as u32;
        // somebody beside it gets in
        put(a, b, 1, &s);
        both(a, b, c);
        unfit += (found(a, c, 1, home).1 != 1 || found(a, c, 0, home).1 != 0 || found(a, c, 1, home).0 != was.0) as u32;
        let (mut ra, mut rb) = (fleet::starts(a, &s), fleet::starts(b, &s));
        // (40 units from her side, and not from 140)
        let by = |far: f64| {
            let p = hull_point(x, y, angle, 0.0, hull(kind).half as f64 + far);
            let mut f = Feet::nowhere();
            f.x = p.0.to_bits();
            f.y = p.1.to_bits();
            f
        };
        entered += (fleet::reaches(a, &by(40.0), &s, &mut near) && fleet::reaches(b, &by(40.0), &s, &mut near) && !fleet::reaches(a, &by(140.0), &s, &mut near)) as u32;
        let rolling = Stand { how: ROLLS, ..s };
        put(a, b, 1, &rolling);
        both(a, b, c);
        unfit += (found(a, c, 1, home).1 != 0 || found(a, c, 0, home).1 != 0 || found(a, c, 1, home).0 >= was.0 || found(b, c, 1, home).0 >= was.0) as u32;
        unfit += (kind == FERRY && (a.rafts.len() != 0 || b.rafts.len() != 0)) as u32;
        // out astern and about, then ahead, then nobody at the wheel
        let (back, turn, on) = if kind == FERRY { (18, 12, 14) } else { (10, 6, 12) };
        let (mut t, mut rests) = (0u32, false);
        while !rests && t < 240 * STEPS {
            let c = ra.chunk();
            both(a, b, c);
            let press = if t < back * STEPS {
                Press { ahead: 0, aside: 128, held: 0, yaw: 0, pitch: 16384 }
            } else if t < (back + turn) * STEPS {
                Press { ahead: 0, aside: if k % 2 == 0 { 255 } else { 0 }, held: 0, yaw: 0, pitch: 16384 }
            } else {
                Press { ahead: 255, aside: if t % 200 < 100 { 128 } else { 160 }, held: 0, yaw: 0, pitch: 16384 }
            };
            let p = if t < (back + turn + on) * STEPS { Some(&press) } else { None };
            let (one, two) = (fleet::step(a, &mut ra, p, &mut near), fleet::step(b, &mut rb, p, &mut near));
            if ra != rb || one != two || fleet::rolls(&ra) != fleet::rolls(&rb) || fleet::chunks_soon(&ra) != fleet::chunks_soon(&rb) {
                apart += 1;
                rb = ra;
            }
            if t % 30 == 0 {
                unfit += (Ride::from_bytes(BOAT, &ra.bytes()) != Some(ra) || ra.bytes().len() != 85 || ra.flies() || !ra.stays()) as u32;
                for place in 0..fleet::places(BOAT, kind) {
                    let (f, g) = (fleet::seat(a, &ra, place), fleet::seat(b, &ra, place));
                    apart += (f != g) as u32;
                    unfit += !f.sound() as u32;
                }
                let r = fleet::rolls(&ra);
                for v in [r.x as u64, r.y as u64, r.z as u64, r.yaw as u64, r.pitch as u64, r.roll as u64, r.wheel as u64, r.speed as u64] {
                    hash.word(v);
                }
            }
            rests = one.rests;
            t += 1;
            steps += 1;
        }
        restless += !rests as u32;
        let st = fleet::stands(&ra, home, [kind, 0, s.paint]);
        apart += (st != fleet::stands(&rb, home, [kind, 0, s.paint])) as u32;
        let (px, py, _) = at_of(&st);
        let far = (px - x).hypot(py - y);
        went += (far > if kind == ROW { 600.0 } else { 1200.0 }) as u32;
        // there it lies, solid, and the last one gets out: ashore, on the ferry's deck, or into the water
        unfit += (!put(a, b, 1, &st) || st.how != STANDS) as u32;
        let c = ra.chunk();
        both(a, b, c);
        let now = found(a, c, 1, home);
        unfit += (now.1 != 1 || now.0 == 0 || found(b, c, 1, home) != now) as u32;
        let up = fleet::beside(a, &ra, 0, false, &mut near);
        apart += (up != fleet::beside(b, &ra, 0, false, &mut near)) as u32;
        let mut how = "nowhere";
        if let Some(mut f) = up {
            out += 1;
            unfit += ((f.place()[0] - px).hypot(f.place()[1] - py) > hull(kind).bow as f64 + 160.0) as u32;
            let deck = level_at(a, FERRY, px, py, ra_angle(&ra)) + hull(FERRY).floor as f64;
            let on_deck = kind == FERRY && f.place()[2] == deck;
            decks += on_deck as u32;
            let first = f.place();
            for _ in 0..3 * STEPS {
                let still = Press { ahead: 128, aside: 128, held: 0, yaw: 0, pitch: 16384 };
                lost += !walker::walk(a, &mut body, &mut f, &still, &mut near) as u32;
            }
            let q = f.place();
            let swims = f.state & walker::SWIMS != 0;
            swam += swims as u32;
            // where he was put he stays, no lower and no higher than a swimmer's first steps take him
            lost += ((q[0] - first[0]).hypot(q[1] - first[1]) > 60.0 || (q[2] - first[2]).abs() > 12.0) as u32;
            sinks += (on_deck && q[2] != deck) as u32;
            how = if on_deck { "on deck" } else if swims { "swimming" } else { "ashore" };
            hash.word(f.x);
            hash.word(f.z);
        }
        println!("      {}: {} steps, {:.0} m from its berth, out {}, hash {:016x}", ["rowing boat", "motor boat", "ferry"][kind as usize], t, far * 0.03, how, hash.get());
        put(a, b, 1, &Stand { how: GONE, ..s });
        both(a, b, chunk_at(x, y));
        unfit += (found(a, chunk_at(x, y), 0, home) != was || found(b, chunk_at(x, y), 0, home) != was) as u32;
    }
    let n = some.len() as u32;
    check.line(n >= 9 && apart == 0, &format!("boats: both kinds of world sail, seat and set down the same ({} boats, {} steps, {} apart)", n, steps, apart));
    check.line(entered == n && went == n, &format!("boats: one gets in from beside each, and gets away ({} and {} of {})", entered, went, n));
    check.line(unfit == 0 && restless == 0, &format!("boats: solid and listed once wherever they lie, gone from the berth meanwhile and back when no record names them ({} not so, {} still going)", unfit, restless));
    check.line(out == n && lost == 0 && swam >= 1, &format!("boats: whoever gets out is put ashore, on the deck or in the water, and stays there ({} of {}, {} moved, {} swim)", out, n, lost, swam));
    check.line(decks == 1 && sinks == 0, &format!("boats: the last one out of the ferry stands on her deck ({}, {} sank)", decks, sinks));
    places(check);
}

fn ra_angle(r: &Ride) -> f64 {
    match r {
        Ride::Boat(b) => f64::from_bits(b.angle),
        _ => 0.0,
    }
}

// Every place is inside the hull, and no two are the same.
fn places(check: &mut Check) {
    let (mut outside, mut close) = (0u32, 1.0e9f64);
    for kind in [ROW, MOTOR, FERRY] {
        let h = hull(kind);
        let n = fleetboat::places(kind);
        let at: Vec<(f64, f64)> = (0..n).map(|p| {
            let (q, _, _) = fleetboat::place_of(kind, p);
            outside += (q[0] <= h.stern as f64 || q[0] >= h.bow as f64 || q[1].abs() >= h.half as f64) as u32;
            hull_point(0.0, 0.0, 0.0, q[0], q[1])
        }).collect();
        for i in 0..at.len() {
            for j in 0..i {
                close = close.min((at[i].0 - at[j].0).hypot(at[i].1 - at[j].1));
            }
        }
    }
    check.line(outside == 0 && close > 20.0, &format!("boats: every place is on board and its own ({} outside, {:.0} units apart at least)", outside, close));
}
