// A car of a shared world against what is in its way (docs/design/vehicles.md, "The loose ends"), in both kinds of world: fences, posts and
// lamps that it goes through and that lie from then on (felled.rs), the car that is solid while somebody sits in it, the one that is wedged in
// and put on free ground, and who is pushed aside.

use std::time::Instant;

use worldlib::cardrive::{self, world_point, CarState, Way};
use worldlib::character::{Character, BODY_RADIUS};
use worldlib::felled::{Thing, MOST};
use worldlib::fingerprint::Mix;
use worldlib::fleet::{self, Home, Ride, CAR, GONE, HELD, ROLLS, STANDS};
use worldlib::obstacle::{Obstacle, KIND_CAR};
use worldlib::ride::Car;
use worldlib::walker::{self, Press};
use worldlib::world::World;

use crate::fleet::{chunk_at, is_vehicle, list_of, many, open_spot, place, record, ring, settle, towns};
use crate::rides::run_at;
use crate::{Check, Dice};

const HOME: Home = Home { kind: CAR, cx: 900, cy: 900, n: 0 };

fn hard() -> Press {
    Press { ahead: 255, aside: 128, held: 0, yaw: 0, pitch: 0 }
}

fn car_at(w: &World, x: f64, y: f64, angle: f64, speed: f64) -> Ride {
    let mut c = Car::at(w, x, y, angle, 1);
    c.state.speed = speed;
    Ride::Car(c.ride())
}

fn speed(r: &Ride) -> f64 {
    match r {
        Ride::Car(c) => f64::from_bits(c.speed),
        _ => 0.0,
    }
}

fn round(a: &mut World, b: &mut World, x: f64, y: f64) {
    settle(a, chunk_at(x, y));
    settle(b, chunk_at(x, y));
}

fn lists(w: &World, c: [i32; 2]) -> Vec<Option<u64>> {
    (0..9).map(|k| list_of(w, c[0] + k % 3 - 1, c[1] + k / 3 - 1)).collect()
}

// Drives at a thing from 800 units off, at `from` units a second. In `a` what is broken is felled after the step, as a server does; `b` is never told.
struct Drive {
    broke: Vec<Obstacle>,
    apart: u32,
    before: f64, // speed before the hit, and after it
    after: f64,
    past: bool, // it has gone on for a while after it, or come farther than where it stood
}

fn drive_at(a: &mut World, b: &mut World, at: (f64, f64, f64), o: &Obstacle, from: f64, hash: &mut Mix) -> Drive {
    let mut near: Vec<Obstacle> = Vec::new();
    let mut ra = car_at(a, at.0, at.1, at.2, from);
    let mut rb = ra;
    let mut d = Drive { broke: Vec::new(), apart: 0, before: 0.0, after: 0.0, past: false };
    let press = Press { ahead: if from > 0.0 { 255 } else { 150 }, ..hard() };
    let to = world_point(&CarState::at(at.0, at.1, at.2), 1.0, 0.0);
    let mut goal = (o.x - at.0) * (to.0 - at.0) + (o.y - at.1) * (to.1 - at.1);
    for _t in 0..90 {
        let c = ra.chunk();
        settle(a, c);
        settle(b, c);
        let was = speed(&ra);
        let (mut wa, mut wb) = (Way::new(None), Way::new(None));
        let one = fleet::step_on(a, &mut ra, Some(&press), &mut wa, &mut near);
        let two = fleet::step_on(b, &mut rb, Some(&press), &mut wb, &mut near);
        d.apart += (ra != rb || one != two || (d.broke.is_empty() && wa.broke.iter().map(Thing::of).ne(wb.broke.iter().map(Thing::of)))) as u32;
        let come = match &ra {
            Ride::Car(c) => (f64::from_bits(c.x) - at.0) * (to.0 - at.0) + (f64::from_bits(c.y) - at.1) * (to.1 - at.1),
            _ => 0.0,
        };
        d.past = d.past || come > goal;
        for t in wa.broke.iter() {
            if d.broke.is_empty() {
                goal = come + 40.0;
                d.before = was;
                d.after = speed(&ra);
            }
            a.fell(&Thing::of(t), true);
            d.broke.push(*t);
        }
        for v in ra.bytes().iter() {
            hash.word(*v as u64);
        }
    }
    d
}

fn through(check: &mut Check, a: &mut World, b: &mut World) {
    let mut hash = Mix::new();
    let kinds: [(&str, fn(&Obstacle) -> bool, f64); 3] = [("fence or bench", |o| cardrive::breaks(o) && o.is_box(), 300.0), ("post", |o| cardrive::breaks(o) && !o.is_box(), 300.0), ("street lamp", cardrive::is_lamp, 500.0)];
    for (name, want, from) in kinds {
        let (x, y, angle, o) = match run_at(a, &want) {
            Some(r) => r,
            None => {
                check.line(false, &format!("fences: a {} with a clear way to it", name));
                continue;
            }
        };
        round(a, b, o.x, o.y);
        let c = chunk_at(o.x, o.y);
        let before = lists(a, c);
        let alike = before == lists(b, c);
        let d = drive_at(a, b, (x, y, angle), &o, from, &mut hash);
        let hit = d.broke.iter().any(|t| Thing::of(t) == Thing::of(&o));
        check.line(hit && d.past && d.after < d.before * 0.9 && d.after > d.before * 0.4, &format!("fences: a car goes through a {}, and is slower for it ({:.0} units a second, then {:.0})", name, d.before, d.after));
        check.line(d.apart == 0, &format!("fences: and goes on the same whether the world has been told that it lies or not ({} steps apart)", d.apart));

        // the lists: without it, the same whenever it was told, and as before when it stands again
        round(a, b, o.x, o.y);
        let lies: Vec<Thing> = a.felled().to_vec();
        for t in lies.iter() {
            b.fell(t, true);
        }
        let now = lists(a, c);
        let gone = match a.get(c[0], c[1]) {
            Some(i) => !a.slots[i].obs.iter().any(|p| Thing::of(p) == Thing::of(&o)),
            None => false,
        };
        let same = now == lists(b, c);
        check.line(alike && gone && same && now != before, &format!("fences: the {} is out of the lists, the same in both worlds", name));
        for t in lies.iter() {
            a.fell(t, false);
        }
        b.reset_felled();
        check.line(lists(a, c) == before && lists(b, c) == before && a.felled().is_empty(), "fences: and stands in its old place in them again");

        // too slow: it stops, leans, and only then
        let near_by = world_point(&CarState::at(x, y, angle), 800.0 - o.reach() - 130.0, 0.0);
        let d = drive_at(a, b, (near_by.0, near_by.1, angle), &o, 0.0, &mut hash);
        check.line(d.broke.is_empty() && d.apart == 0 && !d.past, &format!("fences: a car that creeps stops at the {}", name));
    }
    println!("      through fences: hash {:016x}", hash.get());
}

// Bicycles of the seed stand where they stood, whatever lies round them when their chunk is made; the list is full at MOST.
fn seeds(check: &mut Check) {
    let mut w = many();
    w.set_fleet(true);
    let (mut same, mut alike, mut down, mut full) = (true, true, 0usize, 0usize);
    for p in towns(&w, 2).iter() {
        settle(&mut w, *p);
        let vehicles = |w: &World| -> Vec<(u8, u64, u64)> {
            match w.get(p[0], p[1]) {
                Some(i) => w.slots[i].obs.iter().filter(|o| is_vehicle(o)).map(|o| (o.kind, o.x.to_bits(), o.y.to_bits())).collect(),
                None => Vec::new(),
            }
        };
        let had = vehicles(&w);
        let mut all: Vec<Thing> = Vec::new();
        for k in 0..9 {
            if let Some(i) = w.get(p[0] + k % 3 - 1, p[1] + k / 3 - 1) {
                all.extend(w.slots[i].obs.iter().filter(|o| cardrive::can_give(o)).map(Thing::of));
            }
        }
        let mut v = many();
        v.set_fleet(true);
        for t in all.iter() {
            down += v.fell(t, true) as usize;
        }
        full = full.max(v.felled().len());
        settle(&mut v, *p);
        same = same && vehicles(&v) == had;
        // and the lists are those of the world that had stood and then fell, the last first
        let stood = lists(&w, *p);
        for t in all.iter().rev() {
            w.fell(t, true);
        }
        alike = alike && lists(&v, *p) == lists(&w, *p) && lists(&w, *p) != stood;
        w.reset_felled();
        v.reset_felled();
        alike = alike && lists(&w, *p) == stood && lists(&v, *p) == stood;
    }
    check.line(same && down > 100 && full <= MOST, &format!("fences: the seed's cars and bicycles stand the same with everything down round them ({} things, {} at most in one world)", down, full));
    check.line(alike, "fences: the lists are the same whether they fell before the chunks were made or after, in whatever order, and the seed's when all stands again");
}

fn held(check: &mut Check, a: &mut World, b: &mut World, spot: (f64, f64)) {
    let mut near: Vec<Obstacle> = Vec::new();
    round(a, b, spot.0, spot.1);
    let clear = |w: &World, near: &mut Vec<Obstacle>, k: i32| {
        let angle = k as f64 * 0.7;
        let at = CarState::at(spot.0, spot.1, angle);
        (0..12).all(|n| {
            let p = world_point(&at, n as f64 * 40.0, 0.0);
            !cardrive::blocked(&CarState::at(p.0, p.1, angle), w, None, near)
        })
    };
    let angle = match (0..9).find(|k| clear(a, &mut near, *k)) {
        Some(k) => k as f64 * 0.7,
        None => {
            check.line(false, "held: open ground to drive off on");
            return;
        }
    };
    let mut s = record(HOME, HELD, spot.0, spot.1, angle);
    let put = a.fleet_put(5, &s) && b.fleet_put(5, &s);
    let bad = record(Home { kind: fleet::BIKE, ..HOME }, HELD, spot.0, spot.1, angle);
    let mut standing = Vec::new();
    let c = chunk_at(spot.0, spot.1);
    a.fleet_in(c[0], c[1], &mut standing);
    let boxes = |w: &World| match w.get(c[0], c[1]) {
        Some(i) => w.slots[i].obs.iter().filter(|o| o.kind == KIND_CAR && o.x == spot.0 && o.y == spot.1).count(),
        None => 0,
    };
    check.line(put && !a.fleet_put(6, &bad) && boxes(a) == 1 && boxes(b) == 1 && !standing.iter().any(|t| t.id == 5), "held: a car that waits with somebody in it is solid, once, and not among those that stand to be drawn");
    // out of it, and in again, or somebody else: its own box is in nobody's way
    let sits = car_at(a, spot.0, spot.1, angle, 0.0);
    let mut doors = 0;
    for place in 0..4 {
        let out = fleet::beside(a, &sits, place, false, &mut near);
        if out != fleet::beside(b, &sits, place, false, &mut near) {
            continue;
        }
        if let Some(f) = out {
            let [x, y, _] = f.place();
            let (mut px, mut py) = (x, y);
            let stuck = a.collide_circle(&mut px, &mut py, BODY_RADIUS, a.footing(x, y), &mut near);
            doors += (!stuck && (x - spot.0).hypot(y - spot.1) < 100.0 && fleet::reaches(a, &f, &s, &mut near) && fleet::reaches(b, &f, &s, &mut near)) as u32;
        }
    }
    check.line(doors == 4, &format!("held: who gets out of it stands beside its doors, in nothing, and can get in there ({} of 4 places)", doors));
    let own = a.fleet_own(5);
    let (mut ra, mut rb) = (car_at(a, spot.0, spot.1, angle, 0.0), car_at(b, spot.0, spot.1, angle, 0.0));
    let (mut stuck, mut free) = (ra, ra);
    let mut apart = 0;
    for _t in 0..40 {
        fleet::step_on(a, &mut ra, Some(&hard()), &mut Way::new(own), &mut near);
        fleet::step_on(b, &mut rb, Some(&hard()), &mut Way::new(b.fleet_own(5)), &mut near);
        fleet::step_on(a, &mut stuck, Some(&hard()), &mut Way::new(None), &mut near);
        apart += (ra != rb) as u32;
    }
    // another runs into it
    let from = world_point(&CarState::at(spot.0, spot.1, angle), 400.0, 0.0);
    let mut other = car_at(a, from.0, from.1, angle + 3.141592653589793, 0.0);
    let mut bump = 0.0f64;
    for _t in 0..45 {
        bump = bump.max(fleet::step_on(a, &mut other, Some(&hard()), &mut Way::new(None), &mut near).bump);
    }
    let by = world_point(&CarState::at(spot.0, spot.1, angle), 0.0, 60.0);
    let far = world_point(&CarState::at(spot.0, spot.1, angle), 0.0, 100.0);
    let (q, beside, off) = (car_at(a, spot.0, spot.1, angle, 0.0), car_at(a, by.0, by.1, angle, 0.0), car_at(a, far.0, far.1, angle, 0.0));
    check.line(fleet::meets(&q, &beside) && !fleet::meets(&q, &off), "held: whether two cars are in each other");
    s.how = ROLLS;
    a.fleet_put(5, &s);
    b.fleet_put(5, &s);
    for _t in 0..40 {
        fleet::step_on(a, &mut free, Some(&hard()), &mut Way::new(None), &mut near);
    }
    let moved = |r: &Ride| match r {
        Ride::Car(c) => (f64::from_bits(c.x) - spot.0).hypot(f64::from_bits(c.y) - spot.1),
        _ => 0.0,
    };
    check.line(own.is_some() && a.fleet_own(5).is_none() && apart == 0 && ra == free && moved(&ra) > 100.0, &format!("held: it drives off as if its box were not there, {:.0} units ({} apart)", moved(&ra), apart));
    check.line(moved(&stuck) < 1.0 && bump > 50.0 && moved(&other) > 150.0, &format!("held: and to another car it is a car that stands ({:.0} units a second, stopped {:.0} away)", bump, moved(&other)));
    a.fleet_put(5, &record(HOME, GONE, 0.0, 0.0, 0.0));
    b.fleet_put(5, &record(HOME, GONE, 0.0, 0.0, 0.0));
}

// A car in the middle of something solid: put on free ground, from which it goes on.
fn wedged(check: &mut Check, a: &mut World, b: &mut World) {
    let mut near: Vec<Obstacle> = Vec::new();
    let mut hash = Mix::new();
    let (mut tried, mut freed, mut wrong, mut goes) = (0, 0, 0, 0);
    for p in towns(a, 6).iter() {
        settle(a, *p);
        settle(b, *p);
        let at: Vec<(f64, f64)> = match a.get(p[0], p[1]) {
            Some(i) => a.slots[i].obs.iter().filter(|o| !cardrive::can_give(o) && !o.rooftop && o.hu < 120.0).take(4).map(|o| (o.x, o.y)).collect(),
            None => Vec::new(),
        };
        for q in at {
            tried += 1;
            let r = car_at(a, q.0, q.1, 0.4 * tried as f64, 0.0);
            let mut in_vain = r;
            fleet::step(a, &mut in_vain, Some(&hard()), &mut near);
            wrong += !fleet::stayed(&r, &in_vain) as u32;
            let one = fleet::works_free(a, &r, true, None, &mut near);
            wrong += (one != fleet::works_free(b, &r, true, None, &mut near)) as u32;
            if let Some(mut f) = one {
                freed += 1;
                let was = f;
                for v in f.bytes().iter() {
                    hash.word(*v as u64);
                }
                fleet::step(a, &mut f, Some(&hard()), &mut near);
                fleet::step(a, &mut f, Some(&hard()), &mut near);
                goes += !fleet::stayed(&was, &f) as u32;
            }
        }
    }
    println!("      wedged in: {} cars, {} put on free ground, {} drive on, hash {:016x}", tried, freed, goes, hash.get());
    check.line(tried >= 8 && wrong == 0 && freed * 4 >= tried * 3 && goes * 4 >= freed * 3, &format!("wedged in: a car in something solid is put on free ground, the same in both worlds ({} not so)", wrong));
    check.line(fleet::pushes(&hard()) == Some(true) && fleet::pushes(&Press { ahead: 0, ..hard() }) == Some(false) && fleet::pushes(&Press { ahead: 128, ..hard() }).is_none() && fleet::pushes(&Press { held: walker::FACE | worldlib::ride::BRAKE, ..hard() }).is_none(), "wedged in: which presses are driving in vain");
}

// Who stands in the way of a car that comes slowly is beside it when it has come, and not in a wall.
fn aside(check: &mut Check, a: &mut World, b: &mut World, spot: (f64, f64)) {
    let mut near: Vec<Obstacle> = Vec::new();
    let mut hash = Mix::new();
    round(a, b, spot.0, spot.1);
    let z = a.footing(spot.0, spot.1);
    let (mut inside, mut apart, mut far, mut n) = (0, 0, 0.0f64, 0);
    let mut body = Character::new();
    for v in [60.0, 90.0] {
        for off in [-50.0, -20.0, 0.5, 30.0] {
            let start = CarState::at(spot.0, spot.1, 0.0);
            let man = world_point(&start, 150.0, off);
            let mut f = place(man.0, man.1, a.footing(man.0, man.1));
            for t in 0..70 {
                let at = world_point(&start, t as f64 * v / 30.0, 0.0);
                let r = car_at(a, at.0, at.1, 0.0, v);
                let by = match fleet::bumper(&r) {
                    Some(by) => by,
                    None => continue,
                };
                let one = fleet::pushed(a, &mut body, &f, &by, &mut near);
                apart += (one != fleet::pushed(b, &mut body, &f, &by, &mut near)) as u32;
                if let Some(g) = one {
                    f = g;
                }
                let p = f.place();
                // (it takes a few steps to be out of its way, from its middle line the most)
                if let Some(side) = by.touches(p[0], p[1], p[2], 0.0) {
                    far = far.max(45.0 - side.abs());
                    inside += (by.touches(p[0], p[1], p[2], -45.0).is_some()) as u32;
                }
            }
            n += 1;
            for v in [f.x, f.y, f.z] {
                hash.word(v);
            }
        }
    }
    println!("      in its way: {} people, at most {:.0} units into the car, hash {:016x}", n, far, hash.get());
    check.line(apart == 0 && inside == 0, &format!("in its way: a car pushes who stands before it aside, and nobody comes to its middle ({} steps there, {} apart)", inside, apart));
    let r = car_at(a, spot.0, spot.1, 0.0, 99.0);
    let q = car_at(a, spot.0, spot.1, 0.0, -120.0);
    let stands = car_at(a, spot.0, spot.1, 0.0, 0.0);
    let (r, q) = (fleet::bumper(&r), fleet::bumper(&q));
    check.line(fleet::bumper(&stands).is_none() && r.map_or(false, |r| !r.knocks()) && q.map_or(false, |q| q.knocks() && q.touches(spot.0, spot.1, z + 100.0, BODY_RADIUS).is_none() && q.touches(spot.0 + 97.0, spot.1, z, BODY_RADIUS).is_some()), "in its way: a car that stands touches nobody, one at 3 m/s knocks a zombie down, and nothing overhead is in its way");
}

pub fn run(check: &mut Check, a: &mut World, b: &mut World, spot: (f64, f64)) {
    let t = Instant::now();
    let mut took = Vec::new();
    through(check, a, b);
    took.push(t.elapsed().as_secs_f64());
    seeds(check);
    took.push(t.elapsed().as_secs_f64());
    held(check, a, b, spot);
    wedged(check, a, b);
    took.push(t.elapsed().as_secs_f64());
    aside(check, a, b, spot);
    took.push(t.elapsed().as_secs_f64());
    eprintln!("fences: took {:.1?} s", took);
    let s = record(HOME, STANDS, spot.0, spot.1, 0.0);
    check.line(!s.in_use() && a.felled().is_empty() && b.felled().is_empty(), "fences: and all stands again");
}

pub fn alone(check: &mut Check, land: (f64, f64)) {
    let (mut a, mut b) = (many(), ring());
    a.set_fleet(true);
    b.set_fleet(true);
    match open_spot(&mut a, &mut b, land, &mut Dice { s: 20261231 }) {
        Some(spot) => run(check, &mut a, &mut b, spot),
        None => check.line(false, "fences: open ground near the landing"),
    }
}
