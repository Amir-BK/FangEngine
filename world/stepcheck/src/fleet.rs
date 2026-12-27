// The vehicles of a shared world (worldlib's fleet.rs, docs/design/vehicles.md, V4a), in both kinds of world: the same parked cars, the same
// obstacle lists whatever was made first and whatever records were put, the stamp as without them, a figure against one that stands and
// through one that rolls, rides from getting in to getting out, and the two requests that come from a line or a save (`seeded`, `clear`).
// The records are made here as a server would make them.

use std::time::Instant;

use worldgen::isleroads::towns_of;
use worldgen::roads::OMT_F;
use worldgen::terrain::Ctx;
use worldlib::bikes;
use worldlib::ride::MORE;
use worldlib::cardrive::{world_point, CarState};
use worldlib::carmodel::ALL_STYLES;
use worldlib::cars;
use worldlib::character::{Character, BODY_RADIUS};
use worldlib::fingerprint::Mix;
use worldlib::fleet::{self, Home, Ride, Stand, BIKE, CAR, GONE, HELICOPTER, LIES_LEFT, PLANE, ROLLS, SPECIAL_N, STANDS, WRECK};
use worldlib::game::SEEDS;
use worldlib::fleetair;
use worldlib::flight::{self, GU};
use worldlib::obstacle::{Obstacle, KIND_BIKE, KIND_BOAT, KIND_CAR, KIND_PLANE};
use worldlib::parkedcars::{parked_cars, Parked};
use worldlib::walker::{self, Feet, Press};
use worldlib::world::World;

use crate::{boats, fences, Check, Dice, VIEW};

pub(crate) fn many() -> World {
    let mut w = World::for_many(SEEDS[walker::SEED], VIEW);
    w.pictures = false;
    walker::dress(&mut w);
    w
}

pub(crate) fn ring() -> World {
    let mut w = World::with_max(SEEDS[walker::SEED], VIEW);
    w.radius = VIEW;
    walker::dress(&mut w);
    w
}

pub(crate) fn settle(w: &mut World, c: [i32; 2]) {
    if w.seed.island == 0 {
        return;
    }
    w.set_eyes(&[c]); // (nothing to a world for one eye: `settle` sets its own)
    w.settle(c[0], c[1], walker::NEAR);
}

pub(crate) fn chunk_at(x: f64, y: f64) -> [i32; 2] {
    [(x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32]
}

pub(crate) fn is_vehicle(o: &Obstacle) -> bool {
    o.kind == KIND_CAR || o.kind == KIND_BIKE || o.kind == KIND_PLANE || o.kind == KIND_BOAT
}

// The list of a chunk in one number; None: the chunk is not there.
pub(crate) fn list_of(w: &World, x: i32, y: i32) -> Option<u64> {
    let i = w.get(x, y)?;
    let mut m = Mix::new();
    m.word(w.slots[i].obs.len() as u64);
    for o in w.slots[i].obs.iter() {
        m.word(o.kind as u64);
        for v in [o.x, o.y, o.ux, o.uy, o.hu, o.hv, o.z0, o.top, o.rise] {
            m.long(v);
        }
    }
    Some(m.get())
}

// The vehicles of the 3 x 3 chunks round each place, settled: a number for each place, how many there are, and how many chunks have one
// that is not at the end of the list, cars before bicycles.
fn visit(w: &mut World, places: &[[i32; 2]], order: &[usize], out: &mut Vec<u64>, count: &mut u32, astray: &mut u32) {
    out.clear();
    out.resize(places.len(), 0);
    *count = 0;
    for k in order.iter() {
        let c = places[*k];
        settle(w, c);
        let mut m = Mix::new();
        for dy in -1..2 {
            for dx in -1..2 {
                m.word(list_of(w, c[0] + dx, c[1] + dy).unwrap_or(1));
                if let Some(i) = w.get(c[0] + dx, c[1] + dy) {
                    let mut last = 0;
                    for o in w.slots[i].obs.iter() {
                        let rank = if o.kind == KIND_CAR { 1 } else if o.kind == KIND_BIKE { 2 } else if o.kind == KIND_PLANE { 3 } else { 0 };
                        *astray += (rank < last) as u32;
                        last = rank;
                        *count += (is_vehicle(o) && o.kind != KIND_PLANE) as u32;
                    }
                }
            }
        }
        out[*k] = m.get();
    }
}

// Is there a box of that kind at the stand's place in the list of its chunk?
fn has_box(w: &World, s: &Stand) -> bool {
    if fleetair::is_aircraft(s.home.kind) {
        return circles(w, s) == 3;
    }
    let c = chunk_at(f64::from_bits(s.x), f64::from_bits(s.y));
    let kind = if s.home.kind == BIKE { KIND_BIKE } else { KIND_CAR };
    w.get(c[0], c[1]).map_or(false, |i| w.slots[i].obs.iter().any(|o| o.kind == kind && o.x.to_bits() == s.x && o.y.to_bits() == s.y))
}

// How many of an aircraft's three solid circles are in the lists of their chunks.
fn circles(w: &World, s: &Stand) -> usize {
    let (x, y, angle) = (f64::from_bits(s.x), f64::from_bits(s.y), f64::from_bits(s.angle));
    let body = fleetair::body_of(s.home.kind, x, y, angle, 0.0);
    body.iter().filter(|o| {
        let c = chunk_at(o.x, o.y);
        w.get(c[0], c[1]).map_or(false, |i| w.slots[i].obs.iter().any(|p| p.kind == KIND_PLANE && p.x.to_bits() == o.x.to_bits() && p.y.to_bits() == o.y.to_bits()))
    }).count()
}

// Every home a chunk may have, but for aircraft.
fn homes(cx: i32, cy: i32, out: &mut Vec<Home>) {
    out.clear();
    for n in 0..3u16 {
        out.push(Home { kind: CAR, cx: cx, cy: cy, n: n });
    }
    for n in 0..3u16 {
        out.push(Home { kind: CAR, cx: cx, cy: cy, n: SPECIAL_N + n });
    }
    for n in 0..2u16 {
        out.push(Home { kind: CAR, cx: cx, cy: cy, n: 2 * SPECIAL_N + n });
    }
    for n in 0..bikes::MAX_PER_CHUNK as u16 {
        out.push(Home { kind: BIKE, cx: cx, cy: cy, n: n });
    }
}

pub(crate) fn record(home: Home, how: u8, x: f64, y: f64, angle: f64) -> Stand {
    Stand { home: home, how: how, x: x.to_bits(), y: y.to_bits(), angle: angle.to_bits(), style: 0, look: 0, paint: 0, z: 0, pitch: 0, roll: 0 }
}

pub(crate) fn place(x: f64, y: f64, z: f64) -> Feet {
    let mut f = Feet::nowhere();
    f.x = x.to_bits();
    f.y = y.to_bits();
    f.z = z.to_bits();
    f
}

// The car or bicycle of a stand, and the town chunks' middles.
pub(crate) fn towns(w: &World, n: usize) -> Vec<[i32; 2]> {
    towns_of(&w.seed).iter().take(n).map(|q| [((q.cx as f64) * OMT_F / 1000.0).floor() as i32, ((q.cy as f64) * OMT_F / 1000.0).floor() as i32]).collect()
}

fn parked(check: &mut Check, a: &mut World, b: &mut World) {
    let (mut chunks, mut stand, mut other) = (0u32, 0u32, 0u32);
    let mut hash = Mix::new();
    let (mut one, mut two): (Vec<Parked>, Vec<Parked>) = (Vec::new(), Vec::new());
    for m in towns(a, 16).iter() {
        for k in 0..25 {
            let c = [m[0] + k % 5 - 2, m[1] + k / 5 - 2];
            let seed = a.seed;
            parked_cars(&Ctx::new(&seed, &mut a.cache, c[0], c[1]), &mut one);
            parked_cars(&Ctx::new(&seed, &mut b.cache, c[0], c[1]), &mut two);
            chunks += 1;
            stand += one.len() as u32;
            let same = one.len() == two.len() && one.iter().zip(two.iter()).all(|(p, q)| p.x.to_bits() == q.x.to_bits() && p.y.to_bits() == q.y.to_bits() && p.angle.to_bits() == q.angle.to_bits() && p.n == q.n && p.style == q.style && p.look == q.look && p.paint == q.paint);
            other += !same as u32;
            for p in one.iter() {
                for v in [p.x.to_bits(), p.y.to_bits(), p.angle.to_bits(), p.n as u64, p.style as u64, p.look as u64, p.paint as u64] {
                    hash.word(v);
                }
            }
        }
    }
    println!("      parked cars: {} in {} chunks, hash {:016x}", stand, chunks, hash.get());
    check.line(chunks >= 300 && stand >= 60 && other == 0, &format!("fleet: both kinds of world name the same parked cars with the same numbers ({} chunks apart)", other));
}

// The lists, whatever was made first and whatever records were put.
fn lists(check: &mut Check) {
    let (mut a, mut b, mut c) = (many(), ring(), many());
    let places = towns(&a, 10);
    let all = places.len();
    let forth: Vec<usize> = (0..all).collect();
    let back: Vec<usize> = (0..all).rev().collect();
    let mixed: Vec<usize> = (0..all).map(|k| (k * 7 + 3) % all).collect(); // (10 towns: each once)
    let (mut ha, mut hb, mut hc, mut seeds): (Vec<u64>, Vec<u64>, Vec<u64>, Vec<u64>) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut count, mut count2, mut astray) = (0u32, 0u32, 0u32);

    // switched on after chunks were made: `settled` says no until `settle` has put them in
    settle(&mut a, places[0]);
    a.set_fleet(true);
    let before = a.settled(places[0][0], places[0][1], walker::NEAR);
    settle(&mut a, places[0]);
    check.line(!before && a.settled(places[0][0], places[0][1], walker::NEAR), "fleet: a chunk without its vehicles is not settled, and settle puts them in");
    b.set_fleet(true);
    visit(&mut a, &places, &forth, &mut seeds, &mut count, &mut astray);
    visit(&mut b, &places, &back, &mut hb, &mut count2, &mut astray);
    let apart = (0..all).filter(|k| seeds[*k] != hb[*k]).count();
    let mut m = Mix::new();
    for h in seeds.iter() {
        m.word(*h);
    }
    println!("      lists: {} vehicles round {} towns, hash {:016x}", count, all, m.get());
    check.line(count >= 30 && all == 10 && count == count2 && apart == 0, &format!("fleet: both kinds of world have the same lists in either order ({} places apart)", apart));

    // `settled` is for who streams without asking `settle`, as a server does for who arrives
    let mut d = many();
    d.set_fleet(true);
    let p = places[2];
    let eyes = [p];
    let mut rounds = 0;
    while rounds < 100 && !d.settled(p[0], p[1], walker::NEAR) {
        d.set_eyes(&eyes);
        d.stream_many(-1, 1000);
        d.prefetch_house_many(100000);
        rounds += 1;
    }
    let mut same = d.settled(p[0], p[1], walker::NEAR);
    for dy in -1..2 {
        for dx in -1..2 {
            a.set_eyes(&eyes);
            a.settle(p[0], p[1], walker::NEAR);
            same = same && list_of(&d, p[0] + dx, p[1] + dy) == list_of(&a, p[0] + dx, p[1] + dy);
        }
    }
    check.line(same, "fleet: streaming alone settles the chunks round an eye, with the same vehicles");

    // the seed's vehicles round there, as `seeded` names them
    let mut found: Vec<Stand> = Vec::new();
    let (mut cars_out, mut bikes_out) = (0u32, 0u32);
    let mut list: Vec<Home> = Vec::new();
    for p in places.iter() {
        settle(&mut a, *p);
        for dy in -1..2 {
            for dx in -1..2 {
                homes(p[0] + dx, p[1] + dy, &mut list);
                for h in list.iter() {
                    if let Some(s) = fleet::seeded(&mut a, h) {
                        if has_box(&a, &s) {
                            found.push(s);
                        } else if h.kind == CAR {
                            cars_out += 1;
                        } else {
                            bikes_out += 1;
                        }
                    }
                }
            }
        }
    }
    println!("      the seed's there: {}; bicycles that something stands in: {}", found.len(), bikes_out);
    check.line(found.len() as u32 == count && cars_out == 0, &format!("fleet: every vehicle of the lists is one that `seeded` names, and every car it names is in them ({} of {}, {} cars not)", found.len(), count, cars_out));

    // records: some stay, some go to another chunk, some lie, some roll; and two of homes that are far away
    let mut records: Vec<(u32, Stand)> = Vec::new();
    let step = (found.len() / 36).max(1);
    for k in 0..36 {
        if k * step >= found.len() {
            break;
        }
        let s = found[k * step];
        let (x, y, angle) = (f64::from_bits(s.x), f64::from_bits(s.y), f64::from_bits(s.angle));
        let mut r = s;
        match k % 6 {
            0 => r = record(s.home, STANDS, x + 1000.0, y, angle + 1.0),
            1 => r = record(s.home, if s.home.kind == BIKE { LIES_LEFT } else { STANDS }, x + 30.0, y + 20.0, angle + 0.5),
            2 => r.how = ROLLS,
            3 => r = record(s.home, STANDS, x - 1200.0, y + 800.0, angle),
            _ => {} // as the seed has it: taken and put back
        }
        r.style = s.style;
        records.push(((k as u32 * 37) % 101 + 1, r));
    }
    for k in 0..2 {
        let p = places[k];
        records.push((200 - k as u32, record(Home { kind: CAR, cx: 900, cy: k as i32, n: 0 }, STANDS, (p[0] as f64) * 1000.0 + 500.0, (p[1] as f64) * 1000.0 + 500.0, 0.3)));
    }
    let n = records.len();
    c.set_fleet(true);
    for k in 0..n {
        a.fleet_put(records[k].0, &records[k].1); // into chunks that are there
        b.fleet_put(records[n - 1 - k].0, &records[n - 1 - k].1); // the other way round
        c.fleet_put(records[(k * 7) % n].0, &records[(k * 7) % n].1); // before any chunk is made
    }
    visit(&mut a, &places, &forth, &mut ha, &mut count2, &mut astray);
    visit(&mut b, &places, &mixed, &mut hb, &mut count2, &mut astray);
    visit(&mut c, &places, &back, &mut hc, &mut count2, &mut astray);
    let changed = (0..all).filter(|k| ha[*k] != seeds[*k]).count();
    let apart = (0..all).filter(|k| ha[*k] != hb[*k] || ha[*k] != hc[*k]).count();
    check.line(n >= 30 && changed >= 4 && apart == 0, &format!("fleet: after {} records the lists are the same whenever they were put ({} places changed, {} apart)", n, changed, apart));

    // some move again, some are taken away
    for k in 0..n {
        let (id, mut s) = records[k];
        if k % 3 == 0 {
            s.how = STANDS;
            s.x = (f64::from_bits(s.x) - 1000.0).to_bits();
            s.y = (f64::from_bits(s.y) + 1000.0).to_bits();
        } else if k % 3 == 1 {
            s.how = GONE;
        }
        records[k].1 = s;
        a.fleet_put(id, &s);
        settle(&mut b, places[k % all]);
        b.fleet_put(id, &s);
        c.fleet_put(id, &s);
    }
    visit(&mut a, &places, &mixed, &mut ha, &mut count2, &mut astray);
    visit(&mut b, &places, &forth, &mut hb, &mut count2, &mut astray);
    visit(&mut c, &places, &mixed, &mut hc, &mut count2, &mut astray);
    let apart = (0..all).filter(|k| ha[*k] != hb[*k] || ha[*k] != hc[*k]).count();
    check.line(apart == 0, &format!("fleet: and after they moved and were taken away again ({} places apart)", apart));

    for k in 0..n {
        for w in [&mut a, &mut b, &mut c] {
            w.fleet_put(records[k].0, &record(records[k].1.home, GONE, 0.0, 0.0, 0.0));
        }
    }
    let mut apart = 0;
    for (w, order) in [(&mut a, &back), (&mut b, &forth), (&mut c, &mixed)] {
        visit(w, &places, order, &mut ha, &mut count2, &mut astray);
        apart += (0..all).filter(|k| ha[*k] != seeds[*k]).count();
    }
    check.line(apart == 0, &format!("fleet: with every record gone the lists are the seed's again ({} apart)", apart));
    check.line(astray == 0, &format!("fleet: vehicles come last in a list, cars before bicycles before aircraft ({} out of place)", astray));
}

fn stamps(check: &mut Check, land: (f64, f64), stamp: u32, rules: u32) {
    for (name, mut w) in [("many", many()), ("one", ring())] {
        w.set_fleet(true);
        let s = record(Home { kind: CAR, cx: 900, cy: 900, n: 0 }, STANDS, land.0, land.1, 0.0);
        w.fleet_put(1, &s);
        let (got, rule) = (walker::stamp(&mut w), walker::rules(&w));
        check.line(has_box(&w, &s) && got == stamp && rule == rules, &format!("fleet: the stamp and the rules of the world for {} are the same with vehicles in it ({:08x}, {:08x})", name, got, rule));
    }
}

// Open ground near the landing: room for a vehicle and a walk up to it from the side.
pub(crate) fn open_spot(w: &mut World, other: &mut World, land: (f64, f64), dice: &mut Dice) -> Option<(f64, f64)> {
    let mut body = Character::new();
    let mut near: Vec<Obstacle> = Vec::new();
    for _k in 0..400 {
        let x = land.0 + (dice.below(8000) as f64) - 4000.0;
        let y = land.1 + (dice.below(8000) as f64) - 4000.0;
        settle(w, chunk_at(x, y));
        settle(other, chunk_at(x, y));
        if walker::arrive(w, &mut body, &place(x, y, 0.0), 0, &mut near).is_none() {
            continue;
        }
        w.obstacles_near(x, y, 260.0, &mut near);
        if near.is_empty() && !w.indoors(x, y, w.footing(x, y) + 1.0) {
            return Some((x, y));
        }
    }
    None
}

// A figure walks at a vehicle from 180 units to its side. Where it ends, as seen from the vehicle's middle towards where it came from.
fn walk_at(a: &mut World, b: &mut World, s: &Stand, apart: &mut u32, hash: &mut Mix) -> f64 {
    let (x, y, angle) = (f64::from_bits(s.x), f64::from_bits(s.y), f64::from_bits(s.angle));
    let from = world_point(&CarState::at(x, y, angle), 0.0, 180.0);
    let mut body = Character::new();
    let mut near: Vec<Obstacle> = Vec::new();
    let toward = worldgen::organic_rng::js_atan2(y - from.1, x - from.0);
    let press = Press { ahead: 255, aside: 128, held: 0, yaw: walker::turn_of(bikes::yaw_of(toward)), pitch: 16384 };
    settle(a, chunk_at(x, y));
    settle(b, chunk_at(x, y));
    body.place(from.0, from.1, bikes::yaw_of(toward));
    body.ground(a);
    body.ground(a);
    let (mut p, mut q) = (body.feet(), body.feet());
    let (ux, uy) = (from.0 - x, from.1 - y);
    for _t in 0..60 {
        settle(a, p.chunk());
        settle(b, p.chunk());
        walker::walk(a, &mut body, &mut p, &press, &mut near);
        walker::walk(b, &mut body, &mut q, &press, &mut near);
        *apart += (p != q) as u32;
        for v in [p.x, p.y, p.z] {
            hash.word(v);
        }
        // (no farther than past it: it would walk on out of the settled chunks)
        let at = p.place();
        if ((at[0] - x) * ux + (at[1] - y) * uy) / 180.0 < -90.0 {
            break;
        }
    }
    let at = p.place();
    ((at[0] - x) * ux + (at[1] - y) * uy) / 180.0
}

// Against one that stands and through one that rolls; and `clear`.
fn solid(check: &mut Check, a: &mut World, b: &mut World, spot: (f64, f64)) {
    let mut near: Vec<Obstacle> = Vec::new();
    let mut hash = Mix::new();
    let mut apart = 0;
    for (kind, name, half) in [(CAR, "car", 45.0), (BIKE, "bicycle", 8.0), (PLANE, "An-2", 45.0), (HELICOPTER, "helicopter", 38.0)] {
        let home = Home { kind: kind, cx: 900, cy: 900, n: 0 };
        let mut s = record(home, ROLLS, spot.0, spot.1, 1.2);
        a.fleet_put(9, &s);
        b.fleet_put(9, &s);
        let through = walk_at(a, b, &s, &mut apart, &mut hash);
        s.how = STANDS;
        a.fleet_put(9, &s);
        b.fleet_put(9, &s);
        let stopped = walk_at(a, b, &s, &mut apart, &mut hash);
        check.line(through < -40.0 && stopped > half, &format!("fleet: a figure walks into the {} that stands and no farther, and through the place of one that rolls ({:.0} and {:.0} units from its middle)", name, stopped, through));

        // a save from before there were vehicles has one inside
        let z = a.footing(spot.0, spot.1);
        let inside = place(spot.0 + 3.0, spot.1 + 2.0, z);
        let out = fleet::clear(a, &inside, &mut near);
        let out2 = fleet::clear(b, &inside, &mut near);
        let mut well = out == out2 && out.is_some();
        if let Some(f) = out {
            let p = f.place();
            let (mut x, mut y) = (p[0], p[1]);
            well = well && f.sound() && !a.collide_circle(&mut x, &mut y, BODY_RADIUS, p[2], &mut near) && fleet::clear(a, &f, &mut near).is_none();
            for v in [f.x, f.y, f.z] {
                hash.word(v);
            }
        }
        let far = place(spot.0 + 200.0, spot.1, z);
        check.line(well && fleet::clear(a, &far, &mut near).is_none(), &format!("fleet: a figure inside a standing {} is put beside it, and one that is not stays", name));

        // one comes to rest on a figure that stands still: the next step pushes it out
        let still = Press { ahead: 128, aside: 128, held: 0, yaw: 0, pitch: 16384 };
        let mut body = Character::new();
        body.place(spot.0 + 3.0, spot.1 + 2.0, 0.0);
        body.ground(a);
        let (mut p, mut q) = (body.feet(), body.feet());
        // (an aircraft's circles overlap, so out of one is into the next: a few steps)
        for _t in 0..if fleetair::is_aircraft(kind) { 10 } else { 1 } {
            walker::walk(a, &mut body, &mut p, &still, &mut near);
            walker::walk(b, &mut body, &mut q, &still, &mut near);
            apart += (p != q) as u32;
        }
        let at = p.place();
        let (mut x, mut y) = (at[0], at[1]);
        let off = (at[0] - spot.0).hypot(at[1] - spot.1);
        check.line(off > 3.0 + BODY_RADIUS && !a.collide_circle(&mut x, &mut y, BODY_RADIUS - if fleetair::is_aircraft(kind) { 1.0 } else { 0.001 }, at[2], &mut near), &format!("fleet: the {} that has come to rest on a figure that stands still pushes it out ({:.0} units from its middle)", name, off));
        for v in [p.x, p.y, p.z] {
            hash.word(v);
        }
    }
    let gone = record(Home { kind: CAR, cx: 900, cy: 900, n: 0 }, GONE, 0.0, 0.0, 0.0);
    a.fleet_put(9, &gone);
    b.fleet_put(9, &gone);
    println!("      against them: hash {:016x}", hash.get());
    check.line(apart == 0, &format!("fleet: and both kinds of world step the figure there the same ({} apart)", apart));
}

struct Met {
    steps: u32,
    apart: u32,
    bumps: u32,
    fell: u32,
    chunks: u32,
    restless: u32, // rides that had not come to rest after five seconds without anybody
    lain: u32,
    stood: u32,
    out: u32,      // places one could get out to,
    no_room: u32,  // and not
    inside: u32,   // of the first, those inside an obstacle
    unfit: u32,    // bytes that do not give the state back, places and seats that are none
}

// One ride: get in, `drive` steps with presses from the dice (none: straight ahead), then nobody, then the record and everybody out.
fn one_ride(a: &mut World, b: &mut World, s: &Stand, drive: u32, sprint: bool, mut dice: Option<&mut Dice>, met: &mut Met, hash: &mut Mix) {
    let mut near: Vec<Obstacle> = Vec::new();
    let mut ra = fleet::starts(a, s);
    let mut rb = fleet::starts(b, s);
    let mut rolling = *s;
    rolling.how = ROLLS;
    a.fleet_put(1, &rolling);
    b.fleet_put(1, &rolling);
    let mut press = Press { ahead: 255, aside: 128, held: if sprint { walker::SPRINT } else { 0 }, yaw: 0, pitch: 0 };
    let mut left = 30;
    let mut rested = false;
    let mut t = 0;
    while t < drive + 150 && !rested {
        t += 1;
        let c = ra.chunk();
        settle(a, c);
        settle(b, c);
        if let Some(dice) = dice.as_mut() {
            if left == 0 {
                left = 10 + dice.below(40);
                press.ahead = [255, 255, 255, 255, 190, 128, 0, 60][dice.below(8) as usize];
                press.aside = [128, 128, 128, 255, 0, 190, 70, 128][dice.below(8) as usize];
            }
            left -= 1;
        }
        let p = if t <= drive { Some(&press) } else { None };
        let went = fleet::step(a, &mut ra, p, &mut near);
        let went2 = fleet::step(b, &mut rb, p, &mut near);
        met.steps += 1;
        if ra != rb || went != went2 || fleet::rolls(&ra) != fleet::rolls(&rb) || fleet::chunks_soon(&ra) != fleet::chunks_soon(&rb) {
            met.apart += 1;
            rb = ra;
        }
        met.bumps += (went.bump > 0.0) as u32;
        met.fell += went.fell as u32;
        met.chunks += (ra.chunk() != c) as u32;
        met.unfit += (Ride::from_bytes(ra.kind(), &ra.bytes()) != Some(ra)) as u32;
        let r = fleet::rolls(&ra);
        for v in [r.x as u64, r.y as u64, r.z as u64, r.yaw as u64, r.pitch as u64, r.roll as u64, r.wheel as u64, r.speed as u64, went.bump.to_bits(), went.fell as u64, went.rests as u64] {
            hash.word(v);
        }
        for v in ra.bytes().iter() {
            hash.word(*v as u64);
        }
        if (went.fell || t > drive) && went.rests {
            rested = true;
        }
    }
    met.restless += !rested as u32;
    let looks = [s.style, s.look, s.paint];
    let st = fleet::stands(&ra, &s.home, looks);
    met.lain += (st.how != STANDS) as u32;
    met.stood += (st.how == STANDS) as u32;
    a.fleet_put(1, &st);
    b.fleet_put(1, &st);
    settle(a, ra.chunk());
    settle(b, ra.chunk());
    for seat in 0..fleet::places(ra.kind(), s.style) {
        let at = fleet::seat(a, &ra, seat);
        met.unfit += (!at.sound() || at != fleet::seat(b, &rb, seat)) as u32;
        let out = fleet::beside(a, &ra, seat, false, &mut near);
        if out != fleet::beside(b, &rb, seat, false, &mut near) {
            met.apart += 1;
        }
        match out {
            Some(f) => {
                met.out += 1;
                let p = f.place();
                let (mut x, mut y) = (p[0], p[1]);
                let pushed = a.collide_circle(&mut x, &mut y, BODY_RADIUS, p[2], &mut near);
                met.inside += (pushed || !f.sound()) as u32;
                // and from there one may get in again
                met.unfit += !fleet::reaches(a, &f, &st, &mut near) as u32;
                for v in [f.x, f.y, f.z, f.yaw as u64] {
                    hash.word(v);
                }
            }
            None => met.no_room += 1,
        }
    }
    a.fleet_put(1, &record(s.home, GONE, 0.0, 0.0, 0.0));
    b.fleet_put(1, &record(s.home, GONE, 0.0, 0.0, 0.0));
}

fn rides(check: &mut Check, a: &mut World, b: &mut World, spot: (f64, f64)) {
    let mut dice = Dice { s: 20261229 };
    let mut near: Vec<Obstacle> = Vec::new();
    let places = towns(a, 30);
    for (kind, name) in [(CAR, "cars"), (BIKE, "bicycles")] {
        let mut met = Met { steps: 0, apart: 0, bumps: 0, fell: 0, chunks: 0, restless: 0, lain: 0, stood: 0, out: 0, no_room: 0, inside: 0, unfit: 0 };
        let mut hash = Mix::new();
        let mut ridden = 0;
        let mut list: Vec<Home> = Vec::new();
        for p in places.iter() {
            if ridden == 12 {
                break;
            }
            settle(a, *p);
            settle(b, *p);
            let mut found = None;
            for k in 0..9 {
                homes(p[0] + k % 3 - 1, p[1] + k / 3 - 1, &mut list);
                for h in list.iter() {
                    if h.kind == kind && found.is_none() {
                        found = fleet::seeded(a, h).filter(|s| has_box(a, s));
                    }
                }
            }
            let s: Stand = match found {
                Some(s) => s,
                None => continue,
            };
            // somebody at the driver's door, or beside the bicycle
            let (x, y, angle) = (f64::from_bits(s.x), f64::from_bits(s.y), f64::from_bits(s.angle));
            let by = world_point(&CarState::at(x, y, angle), if kind == CAR { 20.0 } else { 0.0 }, if kind == CAR { 70.0 } else { 25.0 });
            let by = place(by.0, by.1, a.footing(by.0, by.1));
            let far = place(x + 300.0, y, by.place()[2]);
            met.unfit += (!fleet::reaches(a, &by, &s, &mut near) || !fleet::reaches(b, &by, &s, &mut near) || fleet::reaches(a, &far, &s, &mut near)) as u32;
            one_ride(a, b, &s, 300, ridden % 2 == 0, Some(&mut dice), &mut met, &mut hash);
            ridden += 1;
        }
        // on open ground: pedalled or driven hard and then left alone
        let home = Home { kind: kind, cx: 900, cy: 900, n: 0 };
        for k in 0..4 {
            let s = record(home, STANDS, spot.0, spot.1, k as f64 * 1.5);
            settle(a, chunk_at(spot.0, spot.1));
            settle(b, chunk_at(spot.0, spot.1));
            // (straight ahead: let go when fast, a bicycle goes over)
            one_ride(a, b, &s, if k < 2 { 30 } else { 75 }, true, None, &mut met, &mut hash);
            ridden += 1;
        }
        println!("      {}: {} rides, {} steps, {} bumps, {} thrown off, {} chunk borders, left standing {} and lying {}, places out {} and none {}, hash {:016x}", name, ridden, met.steps, met.bumps, met.fell, met.chunks, met.stood, met.lain, met.out, met.no_room, hash.get());
        check.line(ridden >= 12 && met.apart == 0, &format!("fleet, {}: both kinds of world step, seat and set down the same ({} apart)", name, met.apart));
        check.line(met.unfit == 0, &format!("fleet, {}: the bytes give the state back, the seats are places, and one reaches what one got out of ({} not so)", name, met.unfit));
        check.line(met.restless == 0, &format!("fleet, {}: with nobody on it, it comes to rest within five seconds ({} did not)", name, met.restless));
        check.line(met.out >= ridden && met.inside == 0, &format!("fleet, {}: who gets out stands in nothing ({} of {} places)", name, met.inside, met.out));
        if kind == CAR {
            check.line(met.bumps >= 5 && met.chunks >= 3, "fleet, cars: and they ran into things and went somewhere");
        } else {
            check.line(met.fell >= 1 && met.lain >= 3 && met.stood >= 1, "fleet, bicycles: and riders came off, and some lie and some stand");
        }
    }
    // too fast to get out
    let s = record(Home { kind: CAR, cx: 900, cy: 900, n: 0 }, ROLLS, spot.0, spot.1, 0.0);
    a.fleet_put(1, &s);
    settle(a, chunk_at(spot.0, spot.1));
    let mut r = fleet::starts(a, &s);
    let press = Press { ahead: 255, aside: 128, held: 0, yaw: 0, pitch: 0 };
    for _t in 0..30 {
        fleet::step(a, &mut r, Some(&press), &mut near);
    }
    let fast = fleet::beside(a, &r, 0, false, &mut near).is_none() && !r.slow() && fleet::rolls(&r).speed > 32768 + (8.0 * cars::EXIT_SPEED) as u16;
    // (one that has to, gets out all the same)
    let forced = match fleet::beside(a, &r, 0, true, &mut near) {
        Some(f) => {
            let p = f.place();
            let (mut x, mut y) = (p[0], p[1]);
            f.sound() && !a.collide_circle(&mut x, &mut y, BODY_RADIUS, p[2], &mut near)
        }
        None => false,
    };
    for _t in 0..45 {
        fleet::step(a, &mut r, None, &mut near);
    }
    check.line(fast && r.slow() && fleet::beside(a, &r, 0, false, &mut near).is_some(), "fleet: nobody gets out of a car that goes fast, and does once it stands");
    check.line(forced, "fleet: and one who has to get out of it does so beside it, in nothing");
    a.fleet_put(1, &record(s.home, GONE, 0.0, 0.0, 0.0));
    round_about(check, a, b);
    reset(check, a);
}

// A bicycle that something big stands round: there is no room beside it, and its rider is put farther off.
fn round_about(check: &mut Check, a: &mut World, b: &mut World) {
    let mut near: Vec<Obstacle> = Vec::new();
    let (mut tried, mut far, mut wrong) = (0u32, 0u32, 0u32);
    let mut hash = Mix::new();
    for c in towns(a, 6).iter() {
        settle(a, *c);
        settle(b, *c);
        let boxes: Vec<(f64, f64)> = match a.get(c[0], c[1]) {
            Some(i) => a.slots[i].obs.iter().filter(|o| !is_vehicle(o) && o.hu > 40.0 && o.hv > 40.0 && o.hu < 160.0 && o.hv < 160.0).map(|o| (o.x, o.y)).collect(),
            None => Vec::new(),
        };
        for p in boxes.iter().take(6) {
            let s = record(Home { kind: BIKE, cx: 900, cy: 900, n: 0 }, STANDS, p.0, p.1, 0.5);
            settle(a, chunk_at(p.0, p.1));
            settle(b, chunk_at(p.0, p.1));
            let (ra, rb) = (fleet::starts(a, &s), fleet::starts(b, &s));
            let out = fleet::beside(a, &ra, 0, false, &mut near);
            wrong += (out != fleet::beside(b, &rb, 0, false, &mut near)) as u32;
            tried += 1;
            if let Some(f) = out {
                let q = f.place();
                if (q[0] - p.0).hypot(q[1] - p.1) > 46.0 {
                    far += 1;
                    let (mut x, mut y) = (q[0], q[1]);
                    wrong += a.collide_circle(&mut x, &mut y, BODY_RADIUS, q[2], &mut near) as u32;
                }
                hash.word(f.x);
                hash.word(f.y);
            }
        }
    }
    println!("      walled in: {} bicycles, {} riders put round about, hash {:016x}", tried, far, hash.get());
    check.line(far >= 1 && wrong == 0, &format!("fleet, bicycles: with no room beside one, its rider is put round about, the same in both worlds ({} not so)", wrong));
}

// What a client does when it joins: every record forgotten, and the lists as the seed has them.
fn reset(check: &mut Check, a: &mut World) {
    let p = towns(a, 1)[0];
    settle(a, p);
    let before = list_of(a, p[0], p[1]);
    let s = record(Home { kind: CAR, cx: 900, cy: 900, n: 0 }, STANDS, (p[0] as f64) * 1000.0 + 500.0, (p[1] as f64) * 1000.0 + 500.0, 0.0);
    a.fleet_put(1, &s);
    a.fleet_put(7, &record(Home { kind: BIKE, cx: 900, cy: 900, n: 1 }, STANDS, (p[0] as f64) * 1000.0 + 300.0, (p[1] as f64) * 1000.0 + 300.0, 0.0));
    settle(a, p);
    let with = list_of(a, p[0], p[1]);
    a.reset_fleet();
    settle(a, p);
    check.line(with != before && list_of(a, p[0], p[1]) == before, "fleet: with every record forgotten the lists are as before them");
}

// Aircraft: from their spots, somebody in, off the ground, let go, down, and how they lie or stand then.
fn flights(check: &mut Check, a: &mut World, b: &mut World, land: (f64, f64)) {
    let _ = a.airfield_near(land.0, land.1);
    let fields = a.cache.air.fixed.clone();
    let mut near: Vec<Obstacle> = Vec::new();
    let mut hash = Mix::new();
    let (mut apart, mut unfit, mut once, mut steps, mut flew) = (0u32, 0u32, 0u32, 0u32, 0u32);
    let (mut jumps, mut wrecks, mut stood, mut out, mut restless, mut rides, mut entered) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    let (mut wound, mut jerks) = (0u32, 0u32); // left on the ground with the engine going: it ran down before it stood; and did not only slow down
    let ring5 = |w: &mut World, c: [i32; 2], id: u32, home: &Home| -> u32 {
        // how often the vehicles of the chunks round there have it
        let mut n = 0;
        for k in 0..9 {
            let mut list = Vec::new();
            w.fleet_in(c[0] + k % 3 - 1, c[1] + k / 3 - 1, &mut list);
            n += list.iter().filter(|s: &&fleet::Standing| s.id == id && s.stand.home == *home).count() as u32;
        }
        n
    };
    for af in fields.iter().filter(|af| af.ok) {
        for (kind, rotor) in [(PLANE, false), (HELICOPTER, true)] {
            let p = flight::spot(af, rotor);
            let c = chunk_at(p.0, p.1);
            settle(a, c);
            settle(b, c);
            let home = Home { kind: kind, cx: c[0], cy: c[1], n: 0 };
            let s = match fleet::seeded(a, &home) {
                Some(s) => s,
                None => {
                    unfit += 1;
                    continue;
                }
            };
            let seeds = s;
            apart += (fleet::seeded(b, &home) != Some(s)) as u32;
            once += (ring5(a, c, 0, &home) == 1 && ring5(b, c, 0, &home) == 1 && circles(a, &s) == 3 && circles(b, &s) == 3) as u32;
            for n in 0..3 {
                rides += 1;
                // (0: a little way and left; 1: longer, into what stands there; 2: from the end of the runway, as a record has it there)
                let mut s = s;
                if n == 2 {
                    let at = af.world(af.end * 9200.0, 0.0);
                    s.x = at.0.to_bits();
                    s.y = at.1.to_bits();
                    s.angle = worldgen::organic_rng::js_atan2(-af.end * af.dy, -af.end * af.dx).to_bits();
                }
                let c = chunk_at(f64::from_bits(s.x), f64::from_bits(s.y));
                a.fleet_put(1, &s);
                b.fleet_put(1, &s);
                settle(a, c);
                settle(b, c);
                // in from beside it, and its own solid out of the way
                let (mut ra, mut rb) = (fleet::starts(a, &s), fleet::starts(b, &s));
                if let Some(f) = fleet::beside(a, &ra, 0, false, &mut near) {
                    entered += (fleet::reaches(a, &f, &s, &mut near) && fleet::reaches(b, &f, &s, &mut near) && ra.slow() && !ra.flies()) as u32;
                }
                let rolling = Stand { how: ROLLS, ..s };
                a.fleet_put(1, &rolling);
                b.fleet_put(1, &rolling);
                settle(a, c);
                settle(b, c);
                unfit += (circles(a, &s) != 0 || circles(b, &s) != 0 || ring5(a, c, 0, &home) != 0) as u32;
                let up = if rotor { [2, 15, 22][n] } else { [4, 49, 54][n] };
                let (mut t, mut rests, mut air) = (0, false, false);
                let mut turns = 255u8;
                while !rests && t < 420 * walker::STEPS {
                    let c = ra.chunk();
                    settle(a, c);
                    settle(b, c);
                    let press = Press { ahead: if rotor && t > 11 * walker::STEPS || !rotor && n == 2 && t > 28 * walker::STEPS && t < 31 * walker::STEPS { if rotor { 255 } else { 40 } } else { 128 }, aside: 128, held: MORE, ..fleetair::still_flying() };
                    let p = if t < up * walker::STEPS { Some(&press) } else { None };
                    let (one, two) = (fleet::step(a, &mut ra, p, &mut near), fleet::step(b, &mut rb, p, &mut near));
                    if ra != rb || one != two || fleet::rolls(&ra) != fleet::rolls(&rb) || fleet::chunks_soon(&ra) != fleet::chunks_soon(&rb) {
                        apart += 1;
                        rb = ra;
                    }
                    if ra.flies() != air {
                        air = !air;
                        flew += air as u32;
                    }
                    unfit += (ra.flies() && ra.stays()) as u32;
                    if t % 90 == 0 && ra.flies() {
                        jumps += ra.jump().is_some() as u32;
                        unfit += fleet::beside(a, &ra, 1, false, &mut near).is_some() as u32;
                    }
                    if t % 30 == 0 {
                        unfit += (Ride::from_bytes(kind, &ra.bytes()) != Some(ra)) as u32;
                        for place in 0..fleet::places(kind, 0) {
                            unfit += !fleet::seat(a, &ra, place).sound() as u32;
                        }
                        let r = fleet::rolls(&ra);
                        for v in [r.x as u64, r.y as u64, r.z as u64, r.yaw as u64, r.pitch as u64, r.roll as u64, r.wheel as u64, r.speed as u64] {
                            hash.word(v);
                        }
                    }
                    if n == 0 && p.is_none() {
                        let now = fleet::rolls(&ra).wheel;
                        jerks += (now > turns || one.rests && now != 0) as u32;
                        turns = now;
                    }
                    rests = one.rests && p.is_none();
                    t += 1;
                    steps += 1;
                }
                restless += !rests as u32;
                wound += (n == 0 && t > (up + 2) * walker::STEPS) as u32;
                // down: it stands or it is a wreck, solid where it is, and in the list of one chunk
                let st = fleet::stands(&ra, &home, [0, 0, 0]);
                apart += (st != fleet::stands(&rb, &home, [0, 0, 0])) as u32;
                a.fleet_put(1, &st);
                b.fleet_put(1, &st);
                let c = ra.chunk();
                settle(a, c);
                settle(b, c);
                unfit += (circles(a, &st) != 3 || circles(b, &st) != 3 || ring5(a, c, 1, &home) != 1 || ring5(b, c, 1, &home) != 1) as u32;
                unfit += (ra.is_wreck() != (st.how == WRECK) || ra.stays() != (st.how == STANDS)) as u32;
                let up = fleet::beside(a, &ra, 0, true, &mut near);
                apart += (up != fleet::beside(b, &ra, 0, true, &mut near)) as u32;
                if let Some(f) = up {
                    out += 1;
                    unfit += (fleet::reaches(a, &f, &st, &mut near) != (st.how == STANDS)) as u32 * (!ra.is_wreck()) as u32;
                    unfit += (st.how == WRECK && fleet::reaches(a, &f, &st, &mut near)) as u32;
                }
                wrecks += (st.how == WRECK) as u32;
                stood += (st.how == STANDS) as u32;
                println!("      {} {}: {} steps, how {}, {:.0} m from its spot, hash {:016x}", if rotor { "helicopter" } else { "An-2" }, rides, t, st.how, (f64::from_bits(st.x) - p.0).hypot(f64::from_bits(st.y) - p.1) / GU, hash.get());
                let gone = Stand { how: GONE, ..s };
                let s = seeds;
                a.fleet_put(1, &gone);
                b.fleet_put(1, &gone);
                settle(a, chunk_at(p.0, p.1));
                settle(b, chunk_at(p.0, p.1));
                unfit += (circles(a, &s) != 3 || circles(b, &s) != 3 || ring5(a, chunk_at(p.0, p.1), 0, &home) != 1) as u32;
            }
        }
    }
    check.line(rides >= 8 && apart == 0, &format!("fleet, aircraft: both kinds of world fly, seat and set down the same ({} rides, {} steps, {} apart)", rides, steps, apart));
    check.line(once * 3 == rides && entered == rides, &format!("fleet, aircraft: each stands on its spot once and solid, and one gets in there ({} and {})", once, entered));
    check.line(flew * 2 >= rides && jumps >= 20, &format!("fleet, aircraft: they got off the ground {} times, and one can jump there ({} times)", flew, jumps));
    check.line(wound * 3 == rides && jerks == 0, &format!("fleet, aircraft: left with the engine going it runs down, slower and slower, and only then stands ({} of {}, {} not so)", wound, rides / 3, jerks));
    check.line(unfit == 0 && restless == 0, &format!("fleet, aircraft: solid and listed once wherever they come down, gone from the spot meanwhile and back when no record names them ({} not so, {} still going)", unfit, restless));
    check.line(wrecks >= 4 && stood >= 4 && out >= rides / 2, &format!("fleet, aircraft: some crash and some stand, and who was aboard is put beside them ({} wrecks, {} standing, {} out)", wrecks, stood, out));
}

// Homes as a line may name them: any numbers.
fn requests(check: &mut Check) {
    let (mut bare, mut used) = (many(), many());
    used.set_fleet(true);
    let places = towns(&used, 6);
    for p in places.iter() {
        settle(&mut used, *p);
    }
    let mut dice = Dice { s: 20261230 };
    let far = [i32::MIN, i32::MAX, -4001, 4001, -4000, 4000, 1000000000, -2147483];
    let (mut asked, mut named, mut wrong, mut outside) = (0u32, 0u32, 0u32, 0u32);
    let mut hash = Mix::new();
    for k in 0..1200u32 {
        let p = places[(k % 6) as usize];
        let coord = |dice: &mut Dice, near: i32| -> i32 {
            match dice.below(10) {
                0 => far[dice.below(8) as usize],
                1 => dice.next() as i32,
                _ => near + dice.below(3) as i32 - 1,
            }
        };
        let cx = coord(&mut dice, p[0]);
        let cy = coord(&mut dice, p[1]);
        let n = match dice.below(6) {
            0 => dice.next() as u16,
            1 => SPECIAL_N + dice.below(12) as u16,
            2 => 65535,
            _ => dice.below(3) as u16,
        };
        let kind = if dice.below(10) == 0 { dice.next() as u8 } else { dice.below(2) as u8 };
        let home = Home { kind: kind, cx: cx, cy: cy, n: n };
        let got = fleet::seeded(&mut bare, &home);
        asked += 1;
        wrong += (got != fleet::seeded(&mut used, &home)) as u32;
        if let Some(s) = got {
            named += 1;
            outside += (s.home != home || s.how != STANDS || !fleet::is_kind(kind) || cx.wrapping_sub(p[0]).unsigned_abs() > 2 || cy.wrapping_sub(p[1]).unsigned_abs() > 2) as u32;
            settle(&mut used, chunk_at(f64::from_bits(s.x), f64::from_bits(s.y)));
            // (a bicycle that something stands in is named and is in no list: `reaches` refuses it)
            let by = place(f64::from_bits(s.x), f64::from_bits(s.y), 0.0);
            let mut near: Vec<Obstacle> = Vec::new();
            outside += (fleet::reaches(&used, &by, &s, &mut near) != has_box(&used, &s) || (kind == CAR && !has_box(&used, &s))) as u32;
            for v in [s.x, s.y, s.angle, s.style as u64, s.look as u64, s.paint as u64] {
                hash.word(v);
            }
        }
    }
    println!("      seeded: {} asked, {} named, hash {:016x}", asked, named, hash.get());
    check.line(named >= 15 && wrong == 0, &format!("fleet: `seeded` answers the same whether the chunk is there or not ({} answers differ)", wrong));
    check.line(outside == 0 && bare.live == 0, &format!("fleet: and names only what stands there, and builds no chunk ({} wrong)", outside));
    // a record from a bad save: a car of a style that there is none of is not taken
    let p = places[0];
    let mut bad = record(Home { kind: CAR, cx: 900, cy: 900, n: 0 }, STANDS, (p[0] as f64) * 1000.0 + 500.0, (p[1] as f64) * 1000.0 + 500.0, 0.0);
    bad.style = ALL_STYLES as u8;
    settle(&mut used, p);
    used.fleet_put(2, &bad);
    check.line(!has_box(&used, &bad), "fleet: a car of a style that there is none of is not taken");
    // and bytes of any kind are no state
    let mut taken = 0;
    for k in 0..400u32 {
        let len = [0, 1, 64, 65, 66, 80, 81, 82, 186, 187, 200][(k % 11) as usize];
        let bytes: Vec<u8> = (0..len).map(|_| if k % 2 == 0 { 0xff } else { dice.next() as u8 }).collect();
        for kind in 0..7u8 {
            taken += Ride::from_bytes(kind, &bytes).map_or(0, |r| (r.bytes().len() != len) as u32);
        }
        taken += Ride::from_bytes(CAR, &bytes).is_some() as u32 * (len != 65) as u32 + Ride::from_bytes(BIKE, &bytes).is_some() as u32 * (len != 81) as u32 + Ride::from_bytes(PLANE, &bytes).is_some() as u32 * (len != 186) as u32;
    }
    check.line(taken == 0, "fleet: bytes of another length are no state");
}

// What `seeded` costs for homes a line might name: chunks all over the island, each new to the world, and then asked again.
fn times_seeded() {
    let mut w = many();
    let reach = (w.seed.island / 1000) as u32;
    let mut dice = Dice { s: 20261232 };
    let asked: Vec<Home> = (0..4000u32).map(|k| Home { kind: (k % 2) as u8, cx: dice.below(2 * reach) as i32 - reach as i32, cy: dice.below(2 * reach) as i32 - reach as i32, n: 0 }).collect();
    for round in ["new", "again"] {
        for kind in [CAR, BIKE] {
            let (mut sum, mut worst, mut n) = (0.0f64, 0.0f64, 0u32);
            for h in asked.iter().filter(|h| h.kind == kind) {
                let t = Instant::now();
                std::hint::black_box(fleet::seeded(&mut w, h).is_some());
                let s = t.elapsed().as_secs_f64();
                sum += s;
                worst = worst.max(s);
                n += 1;
            }
            eprintln!("fleet: seeded, {} {}: {} calls, {:.0} us each, the worst {:.0} us", if kind == CAR { "a car" } else { "a bicycle" }, round, n, sum * 1.0e6 / n as f64, worst * 1.0e6);
        }
    }
}

// What `settle` costs with vehicles: when nothing changed, and for chunks that get theirs.
pub fn times() {
    times_seeded();
    let mut w = many();
    let places = towns(&w, 12);
    let (mut build, mut dress, mut vehicles) = (0.0, 0.0, 0usize);
    for p in places.iter() {
        w.set_fleet(false);
        w.set_eyes(&[*p]);
        let t = Instant::now();
        w.settle(p[0], p[1], walker::NEAR);
        build += t.elapsed().as_secs_f64();
        w.set_fleet(true);
        let t = Instant::now();
        w.settle(p[0], p[1], walker::NEAR);
        dress += t.elapsed().as_secs_f64();
        for dy in -1..2 {
            for dx in -1..2 {
                if let Some(i) = w.get(p[0] + dx, p[1] + dy) {
                    vehicles += w.slots[i].obs.iter().filter(|o| is_vehicle(o)).count();
                }
            }
        }
    }
    eprintln!("fleet: round {} towns, {} vehicles: a chunk built in {:.0} us, its vehicles put in {:.0} us", places.len(), vehicles, build * 1.0e6 / (25.0 * places.len() as f64), dress * 1.0e6 / (9.0 * places.len() as f64));
    let p = places[0];
    w.set_eyes(&[p]);
    w.settle(p[0], p[1], walker::NEAR);
    for on in [false, true, false, true] {
        w.set_fleet(on);
        w.settle(p[0], p[1], walker::NEAR);
        let n = 200000;
        let t = Instant::now();
        for _k in 0..n {
            std::hint::black_box(w.settle(p[0], p[1], walker::NEAR));
        }
        eprintln!("fleet {}: settle with nothing to do {:.3} us", if on { "on " } else { "off" }, t.elapsed().as_secs_f64() * 1.0e6 / n as f64);
    }
}

pub fn run(check: &mut Check, land: (f64, f64), stamp: u32, rules: u32) {
    let (mut a, mut b) = (many(), ring());
    parked(check, &mut a, &mut b);
    lists(check);
    stamps(check, land, stamp, rules);
    a.set_fleet(true);
    b.set_fleet(true);
    let mut dice = Dice { s: 20261231 };
    match open_spot(&mut a, &mut b, land, &mut dice) {
        Some(spot) => {
            solid(check, &mut a, &mut b, spot);
            rides(check, &mut a, &mut b, spot);
            fences::run(check, &mut a, &mut b, spot);
        }
        None => check.line(false, "fleet: open ground near the landing"),
    }
    flights(check, &mut a, &mut b, land);
    boats::run(check, &mut a, &mut b);
    requests(check);
}
