// The loose ends of the shared cars through the server (docs/design/vehicles.md, "The loose ends"; tools/check-together.sh --only loose). Drivers who
// go ahead of the server as the game does (rides.rs), with a bad line. One goes through a fence, one leans on another and pushes it over, one is
// wedged in something solid and put on free ground, two sit in cars that are in each other and drive apart, a car that waits stops another car and
// a walker and drives off again, and a walker is pushed aside. One who stands far away comes when the fences lie, and hears them stand again when
// the others have gone (the server makes seconds of the two hours, --sooner). `loose-carry` puts the cars and who drives them into the save.

use std::collections::VecDeque;
use std::time::Instant;

use worldlib::cardrive::{self, CarState, Way};
use worldlib::character::BODY_RADIUS;
use worldlib::felled::Thing;
use worldlib::fleet::{self, Home, Stand, CAR, HELD, ROLLS, STANDS};
use worldlib::obstacle::{Obstacle, KIND_CAR};
use worldlib::ride::BRAKE;
use worldlib::walker::{self, Press};
use worldlib::world::World;

use crate::ladder::{end, players, put_in};
use crate::rides::{at_of, free, inside, keys, of, Rider, Run};
use crate::wheels::{record, write_records};
use crate::{horde, Check, Dice};

const A: usize = 0; // goes through a fence
const B: usize = 1; // in the one of the two cars that drives away
const C: usize = 2; // in the one that waits
const W: usize = 3; // walks
const F: usize = 4; // leans
const G: usize = 5; // wedged in
const E: usize = 6; // far away
const CARS: [usize; 5] = [A, B, C, F, G];
/// How far the one who only looks on is from everything, at least.
const AWAY: f64 = 8000.0;

fn hard() -> Press {
    keys(255, 128, 0, 0)
}

fn settle_at(world: &mut World, x: f64, y: f64, round: i32) {
    let (cx, cy) = ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
    let mut eyes = Vec::new();
    for dy in -round..round + 1 {
        for dx in -round..round + 1 {
            eyes.push([cx + dx, cy + dy]);
        }
    }
    world.set_eyes(&eyes);
    for e in eyes.iter() {
        world.settle(e[0], e[1], walker::NEAR);
    }
}

// A car of the seed's, moved to a place: its record stands there, and `spot` is where one gets in from.
struct Placed {
    home: Home,
    stand: Stand,
    spot: (f64, f64, f64),
}

fn moved_to(seed: &Stand, x: f64, y: f64, angle: f64) -> Stand {
    Stand { how: STANDS, x: x.to_bits(), y: y.to_bits(), angle: angle.to_bits(), ..*seed }
}

// From where one gets into a car that stands so: `side` of its two front doors first, else the other.
fn door(world: &mut World, stand: &Stand, side: u8) -> Option<(f64, f64, f64)> {
    let mut near: Vec<Obstacle> = Vec::new();
    let ride = fleet::starts(world, stand);
    for s in [side, 1 - side] {
        if let Some(f) = fleet::beside(world, &ride, s, true, &mut near) {
            if fleet::reaches(world, &f, &Stand { how: ROLLS, ..*stand }, &mut near) {
                let p = f.place();
                return Some((p[0], p[1], p[2]));
            }
        }
    }
    None
}

fn is_thing(o: &Obstacle) -> bool {
    cardrive::breaks(o) && o.is_box()
}

// The boxes of a fence or bench in the chunks round a place.
fn things_at(world: &World, x: f64, y: f64) -> Vec<Obstacle> {
    let mut out = Vec::new();
    let (cx, cy) = ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
    for dy in -1..2 {
        for dx in -1..2 {
            if let Some(i) = world.get(cx + dx, cy + dy) {
                out.extend(world.slots[i].obs.iter().filter(|o| is_thing(o)).copied());
            }
        }
    }
    out
}

// A fence with a clear run to it: the car goes through it with the pedal down, and runs into nothing until it stands again.
fn through(world: &mut World, mids: &[(f64, f64)], seed: &Stand) -> Option<(Stand, (f64, f64, f64), Thing)> {
    let mut near: Vec<Obstacle> = Vec::new();
    for town in mids.iter().take(12) {
        settle_at(world, town.0, town.1, 3);
        for o in things_at(world, town.0, town.1).iter().take(40) {
            for k in 0..16 {
                let angle = k as f64 * 0.39269908169872414;
                let (dx, dy) = (angle.cos(), angle.sin());
                let (x, y) = (o.x - dx * 260.0, o.y - dy * 260.0);
                let clear = (0..9).map(|n| 260.0 - n as f64 * 20.0).filter(|back| *back > o.reach() + 100.0).all(|back| !cardrive::blocked(&CarState::at(o.x - dx * back, o.y - dy * back, angle), world, None, &mut near));
                if !clear {
                    continue;
                }
                let stand = moved_to(seed, x, y, angle);
                let spot = match door(world, &stand, 0) {
                    Some(s) => s,
                    None => continue,
                };
                let mut ride = fleet::starts(world, &stand);
                let (mut broke, mut bumped) = (false, false);
                for t in 0..120 {
                    let c = ride.chunk();
                    world.settle(c[0], c[1], walker::NEAR);
                    let press = if t < 40 { hard() } else { keys(128, 128, BRAKE, 0) };
                    let mut way = Way::new(None);
                    let went = fleet::step_on(world, &mut ride, Some(&press), &mut way, &mut near);
                    broke = broke || way.broke.iter().any(|b| Thing::of(b) == Thing::of(o));
                    bumped = bumped || went.bump > 0.0;
                }
                let (ex, ey, speed) = of(&ride);
                if broke && !bumped && speed == 0.0 && (ex - x).hypot(ey - y) > 300.0 {
                    return Some((stand, spot, Thing::of(o)));
                }
            }
        }
    }
    None
}

// A car with its nose all but on a fence: it cannot get going, leans, and pushes it over.
fn leaning(world: &mut World, mids: &[(f64, f64)], seed: &Stand, not: (f64, f64)) -> Option<(Stand, (f64, f64, f64), Thing)> {
    let mut near: Vec<Obstacle> = Vec::new();
    for town in mids.iter().take(12) {
        settle_at(world, town.0, town.1, 3);
        for o in things_at(world, town.0, town.1).iter().take(60) {
            if (o.x - not.0).hypot(o.y - not.1) < 600.0 {
                continue;
            }
            for k in 0..16 {
                let angle = k as f64 * 0.39269908169872414;
                let (dx, dy) = (angle.cos(), angle.sin());
                // (from far off towards it, until it is in it)
                let mut back = 200.0;
                while back > 30.0 && !cardrive::hits_obstacle(&CarState::at(o.x - dx * back, o.y - dy * back, angle), o) {
                    back -= 1.0;
                }
                let (x, y) = (o.x - dx * (back + 4.0), o.y - dy * (back + 4.0));
                if back <= 30.0 || cardrive::blocked(&CarState::at(x, y, angle), world, None, &mut near) {
                    continue;
                }
                let stand = moved_to(seed, x, y, angle);
                let spot = match door(world, &stand, 0) {
                    Some(s) => s,
                    None => continue,
                };
                let mut ride = fleet::starts(world, &stand);
                let mut vain = 0;
                for _ in 0..60 {
                    let was = ride;
                    fleet::step_on(world, &mut ride, Some(&hard()), &mut Way::new(None), &mut near);
                    vain = if fleet::stayed(&was, &ride) { vain + 1 } else { 0 };
                    if vain == fleet::LEANS {
                        break;
                    }
                }
                if vain == fleet::LEANS && fleet::leans_on(world, &ride, true, &mut near).iter().any(|b| Thing::of(b) == Thing::of(o)) {
                    return Some((stand, spot, Thing::of(o)));
                }
            }
        }
    }
    None
}

// A car in the middle of something that does not give way.
fn wedged(world: &mut World, mids: &[(f64, f64)], seed: &Stand) -> Option<(Stand, (f64, f64, f64))> {
    let mut near: Vec<Obstacle> = Vec::new();
    for town in mids.iter().take(12) {
        settle_at(world, town.0, town.1, 2);
        let (cx, cy) = ((town.0 / 1000.0).floor() as i32, (town.1 / 1000.0).floor() as i32);
        let list: Vec<Obstacle> = match world.get(cx, cy) {
            Some(i) => world.slots[i].obs.iter().filter(|o| !cardrive::can_give(o) && !o.rooftop && o.hu < 120.0 && o.kind != KIND_CAR).take(12).copied().collect(),
            None => continue,
        };
        for o in list.iter() {
            let stand = moved_to(seed, o.x, o.y, 0.4);
            let spot = match door(world, &stand, 0) {
                Some(s) => s,
                None => continue,
            };
            let ride = fleet::starts(world, &stand);
            let mut tried = ride;
            fleet::step(world, &mut tried, Some(&hard()), &mut near);
            if fleet::stayed(&ride, &tried) && fleet::works_free(world, &ride, true, None, &mut near).is_some() {
                return Some((stand, spot));
            }
        }
    }
    None
}

// Open ground, eastwards: room for two cars to drive about, and to walk on the side of -y.
fn open(world: &mut World, mids: &[(f64, f64)]) -> Option<(f64, f64)> {
    let mut near: Vec<Obstacle> = Vec::new();
    for town in mids.iter().take(12) {
        for ring in 4..30 {
            for k in 0..12 {
                let a = k as f64 * 0.5235987755982988;
                let p = (town.0 + a.cos() * ring as f64 * 100.0, town.1 + a.sin() * ring as f64 * 100.0);
                settle_at(world, p.0 + 200.0, p.1, 1);
                let drives = (0..33).all(|n| [0.0, 30.0].iter().all(|side| !cardrive::blocked(&CarState::at(p.0 - 200.0 + n as f64 * 25.0, p.1 + side, 0.0), world, None, &mut near)));
                let z = world.footing(p.0, p.1);
                let level = [-200.0, 200.0, 400.0, 600.0].iter().all(|d| (world.footing(p.0 + d, p.1) - z).abs() < 40.0);
                if drives && level && free(world, (p.0, p.1 - 200.0), (p.0, p.1 - 70.0), &mut near) && free(world, (p.0, p.1 - 200.0), (p.0 + 250.0, p.1 - 70.0), &mut near) && free(world, (p.0 + 250.0, p.1 - 70.0), (p.0 + 250.0, p.1 + 10.0), &mut near) {
                    return Some(p);
                }
            }
        }
    }
    None
}

// A spot to stand on that is far from all of these.
fn far_off(world: &mut World, mids: &[(f64, f64)], from: &[(f64, f64)]) -> Option<(f64, f64, f64)> {
    let mut near: Vec<Obstacle> = Vec::new();
    let landing = walker::landing(world);
    for town in [landing].iter().chain(mids.iter()) {
        if from.iter().any(|f| (town.0 - f.0).hypot(town.1 - f.1) < AWAY) {
            continue;
        }
        settle_at(world, town.0, town.1, 1);
        for ring in 0..10 {
            for k in 0..8 {
                let a = k as f64 * 0.7853981633974483;
                let p = (town.0 + a.cos() * ring as f64 * 60.0, town.1 + a.sin() * ring as f64 * 60.0);
                if free(world, p, (p.0 + 30.0, p.1), &mut near) {
                    return Some((p.0, p.1, world.footing(p.0, p.1)));
                }
            }
        }
    }
    None
}

fn thing_line(t: &Thing) -> String {
    format!("{} {} {}", t.kind, t.x, t.y)
}

fn thing_in(line: &str) -> Thing {
    let w: Vec<u64> = line.split(' ').map(|n| n.parse().unwrap()).collect();
    Thing { kind: w[0] as u8, x: w[1], y: w[2] }
}

// The cars of the seed's near a town's middle, to be moved.
fn cars(world: &mut World, mid: (f64, f64)) -> Vec<(Home, Stand)> {
    settle_at(world, mid.0, mid.1, 3);
    let (cx, cy) = ((mid.0 / 1000.0).floor() as i32, (mid.1 / 1000.0).floor() as i32);
    let mut out = Vec::new();
    for dy in -3..4 {
        for dx in -3..4 {
            for n in 0..24u16 {
                let home = Home { kind: CAR, cx: cx + dx, cy: cy + dy, n: n };
                if let Some(stand) = fleet::seeded(world, &home) {
                    out.push((home, stand));
                }
            }
        }
    }
    out
}

// Puts the cars into the save, and the seven who have come beside them.
pub fn carry(mut world: World, save: &str, kept: &str) {
    let mut check = Check::new();
    let mids = horde::middles(&world);
    let mut seeds = Vec::new();
    for town in mids.iter() {
        if seeds.len() >= CARS.len() {
            break;
        }
        seeds.extend(cars(&mut world, *town));
    }
    let found = (|| {
        if seeds.len() < CARS.len() {
            return None;
        }
        let fence = through(&mut world, &mids, &seeds[0].1)?;
        let (fx, fy, _) = at_of(&fence.0);
        let lean = leaning(&mut world, &mids, &seeds[1].1, (fx, fy))?;
        let wedge = wedged(&mut world, &mids, &seeds[2].1)?;
        let p = open(&mut world, &mids)?;
        settle_at(&mut world, p.0, p.1, 2);
        // the two that are in each other: the one that waits, and the other 30 units to its +y side
        let waits = moved_to(&seeds[3].1, p.0, p.1, 0.0);
        let goes = moved_to(&seeds[4].1, p.0, p.1 + 30.0, 0.0);
        let by_waits = door(&mut world, &waits, 1)?;
        let by_goes = door(&mut world, &goes, 0)?;
        let walks = (p.0, p.1 - 200.0, world.footing(p.0, p.1 - 200.0));
        let (lx, ly, _) = at_of(&lean.0);
        let (wx, wy, _) = at_of(&wedge.0);
        let far = far_off(&mut world, &mids, &[(fx, fy), (lx, ly), (wx, wy), p])?;
        Some((fence, lean, wedge, (waits, by_waits), (goes, by_goes), walks, far))
    })();
    let (fence, lean, wedge, waits, goes, walks, far) = match found {
        Some(f) => f,
        None => {
            check.line(false, "a fence to go through, one to lean on, something to be wedged in and open ground are found near the towns");
            return end(&check);
        }
    };
    // (in the order of the players: A, B, C, F, G have a car)
    let placed = [
        Placed { home: seeds[0].0, stand: fence.0, spot: fence.1 },
        Placed { home: seeds[4].0, stand: goes.0, spot: goes.1 },
        Placed { home: seeds[3].0, stand: waits.0, spot: waits.1 },
        Placed { home: seeds[1].0, stand: lean.0, spot: lean.1 },
        Placed { home: seeds[2].0, stand: wedge.0, spot: wedge.1 },
    ];
    let spots = [placed[0].spot, placed[1].spot, placed[2].spot, walks, placed[3].spot, placed[4].spot, far];
    let moved = put_in(save, kept, &spots);
    let mut records = Vec::new();
    // (used in two minutes' time, so to say: the server starts before anybody is there, and makes seconds of two hours)
    let soon = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() + 120;
    for (id, p) in placed.iter().enumerate() {
        let ride = fleet::starts(&world, &p.stand).bytes();
        let (x, y, _) = at_of(&p.stand);
        record(&mut records, id as u32 + 1, &(p.home, p.stand, ride), [(x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32], 0);
        let end = records.len();
        records[end - 8..].copy_from_slice(&soon.to_le_bytes());
    }
    let wrote = write_records(save, placed.len() as u16, &records);
    let mut text = String::new();
    text.push_str(&format!("{}\n{}\n", thing_line(&fence.2), thing_line(&lean.2)));
    std::fs::write(format!("{}.loose", kept), text).unwrap();
    check.line(moved == spots.len() && wrote, &format!("{} players are put into the save, five of them beside a car of their own", moved));
    end(&check);
}

// What lies in a player's world, in an order.
fn lies(r: &Rider) -> Vec<(u8, u64, u64)> {
    let mut all: Vec<(u8, u64, u64)> = r.world.felled().iter().map(|t| (t.kind, t.x, t.y)).collect();
    all.sort();
    all
}

fn has(r: &Rider, t: &Thing) -> bool {
    r.world.felled().contains(t)
}

// How the record with that number is, as a player was last told.
fn how(r: &Rider, id: u32) -> Option<u8> {
    r.records.get(&id).map(|s| s.0.how)
}

fn car_at(r: &Rider) -> (f64, f64) {
    r.led.ride.map_or((0.0, 0.0), |ride| (of(&ride).0, of(&ride).1))
}

fn apart(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

// What a driver has been corrected from here on, besides where the server had let inputs go.
fn since(r: &Rider, was: (u32, u32)) -> u32 {
    (r.led.corrected - was.0).saturating_sub(r.let_go - was.1)
}

fn marks(r: &Rider) -> (u32, u32) {
    (r.led.corrected, r.let_go)
}

pub fn run(stamp: u32, url: &str, word: &str, kept: &str, delay: f64, jitter: f64) {
    let mut check = Check::new();
    let folk = players(kept);
    let text = std::fs::read_to_string(format!("{}.loose", kept)).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let (fence, lean) = (thing_in(lines[0]), thing_in(lines[1]));
    let riders: Vec<Rider> = folk.iter().enumerate().map(|(k, f)| Rider::new(&format!("E{}", k), f.0.clone(), stamp)).collect();
    let mut s = Run { riders: riders, dice: Dice { s: 11 }, from: Instant::now(), last: 0.0, delay: delay, jitter: jitter, url: url.to_string(), word: word.to_string(), stamp: stamp };
    let here = [A, B, C, W, F, G];
    for k in here {
        s.join(k);
    }
    let came = s.until(30.0, |s| here.iter().all(|&k| s.riders[k].led.placed));
    s.run(1.0);
    check.line(came, "six come back, five of them beside a car of their own, and one walks");
    if !came {
        return end(&check);
    }
    // each into its car, by the number of its record (they stand where the seed has none of them, so a home would not reach them)
    for (n, k) in CARS.iter().enumerate() {
        s.board(*k, n as u32 + 1, 0);
    }
    let in_all = s.until(8.0, |s| CARS.iter().all(|&k| s.riders[k].sits().0 != 0));
    check.line(in_all, "five get in, each into its own car");
    if !in_all {
        for k in CARS {
            println!("     {} sits in {}", k, s.riders[k].sits().0);
        }
        return end(&check);
    }
    let ids: Vec<u32> = (0..6).map(|k| s.riders[k].sits().0).collect();
    s.run(2.0);
    let met = match (s.riders[B].led.ride, s.riders[C].led.ride) {
        (Some(a), Some(b)) => fleet::meets(&a, &b),
        _ => false,
    };
    check.line(met && how(&s.riders[W], ids[B]) == Some(ROLLS) && how(&s.riders[W], ids[C]) == Some(ROLLS), "two that are in each other stay as cars that roll, however long they wait");

    // through a fence; another leans on one; a third is wedged in
    let was = marks(&s.riders[A]);
    s.riders[A].led.checked = 0;
    let thuds = s.riders[A].thuds;
    let from = [car_at(&s.riders[A]), car_at(&s.riders[F]), car_at(&s.riders[G])];
    for k in [A, F, G] {
        s.riders[k].press = hard();
    }
    s.run(1.4);
    s.riders[A].press = keys(128, 128, BRAKE, 0);
    s.run(2.4);
    for k in [F, G] {
        s.riders[k].press = keys(128, 128, BRAKE, 0);
    }
    s.run(1.5);
    let went = apart(car_at(&s.riders[A]), from[0]);
    check.line(went > 250.0 && has(&s.riders[A], &fence) && has(&s.riders[W], &fence), &format!("a car goes through a fence ({:.0} m), and it lies", went * 0.03));
    let ran_over = s.riders[A].thuds - thuds;
    let (wrong, checked) = (since(&s.riders[A], was), s.riders[A].led.checked);
    check.timed(checked > 40 && (wrong == 0 || ran_over > 0), &format!("and the drive needed no correction: {} of {} Rides and answers were others than the driver's own ({} zombies run over)", wrong, checked, ran_over));
    check.line(has(&s.riders[W], &lean) && apart(car_at(&s.riders[F]), from[1]) > 15.0, &format!("one that leans on a fence pushes it over, and gets on ({:.0} units)", apart(car_at(&s.riders[F]), from[1])));
    check.line(apart(car_at(&s.riders[G]), from[2]) > 30.0, &format!("one that is wedged in something solid is put on free ground ({:.0} units away)", apart(car_at(&s.riders[G]), from[2])));
    let list = lies(&s.riders[A]);
    let others: Vec<usize> = [B, C, W, F, G].into_iter().filter(|&k| lies(&s.riders[k]) != list).collect();
    check.line(!list.is_empty() && others.is_empty(), &format!("every player has the same list of what lies: {} of them ({:?} have another)", list.len(), others));
    // one who comes now is told
    s.join(E);
    let told = s.until(15.0, |s| s.riders[E].led.placed && lies(&s.riders[E]) == list);
    check.line(told, &format!("one who comes later is told all {} that lie (it has {})", list.len(), lies(&s.riders[E]).len()));

    // the two drive apart, and both wait
    let waits_at = car_at(&s.riders[C]);
    let start = car_at(&s.riders[B]);
    s.riders[B].press = keys(255, 128, 0, 0);
    s.run(1.3);
    s.riders[B].press = keys(128, 128, BRAKE, 0);
    let held = s.until(8.0, |s| how(&s.riders[W], ids[B]) == Some(HELD) && how(&s.riders[W], ids[C]) == Some(HELD));
    let gap = apart(car_at(&s.riders[B]), waits_at);
    check.line(held && apart(car_at(&s.riders[B]), start) > 80.0 && gap > 100.0, &format!("one drives out of the other, and then both wait and are solid ({:.0} units apart)", gap));

    // the waiting one stops the other car
    let was = marks(&s.riders[B]);
    s.riders[B].press = keys(0, 128, 0, 0);
    let mut into = false;
    // (it is let go as soon as it stands: held against the other it would be driving in vain, and after a second be put on free ground)
    let began = car_at(&s.riders[B]);
    let mut last = (began, s.now());
    let until = s.now() + 12.0;
    while s.now() < until && !(apart(car_at(&s.riders[B]), began) > 100.0 && s.now() > last.1 + 0.3) {
        s.frame();
        if apart(car_at(&s.riders[B]), last.0) > 1.0 {
            last = (car_at(&s.riders[B]), s.now());
        }
        into = into || matches!((s.riders[B].led.ride, s.riders[C].led.ride), (Some(a), Some(b)) if fleet::meets(&a, &b));
    }
    s.riders[B].press = keys(128, 128, BRAKE, 0);
    s.run(1.5);
    let left = apart(car_at(&s.riders[B]), waits_at);
    check.line(!into && left < gap - 20.0 && left < 2.0 * cardrive::HALF_LENGTH + 25.0 && car_at(&s.riders[C]) == waits_at, &format!("a car that backs into a waiting one stops short of it ({:.0} units from its middle), and the waiting one does not stir", left));
    let wrong = since(&s.riders[B], was);
    check.timed(wrong == 0 || s.riders[B].thuds > 0, &format!("and it went as far in its own game ({} others)", wrong));

    // and a walker
    let box_of = s.riders[W].box_of(ids[C]);
    check.line(box_of.is_some(), "the waiting car has a box in the walker's world");
    if let Some(o) = box_of {
        s.riders[W].way = VecDeque::from([(o.x, o.y)]);
        let (mut deepest, mut nearest) = (-1.0e9f64, 1.0e9f64);
        let until = s.now() + 6.0;
        while s.now() < until {
            s.frame();
            let p = s.riders[W].led.feet.place();
            deepest = deepest.max(inside(&o, p[0], p[1]));
            nearest = nearest.min((p[0] - o.x).hypot(p[1] - o.y));
        }
        s.riders[W].way.clear();
        s.riders[W].press = keys(128, 128, 0, 0);
        check.line(deepest < 0.5 - BODY_RADIUS * 0.5 && nearest < 80.0, &format!("a walker who walks at it stops at its side ({:.0} units from its middle, {:.1} into the box at most)", nearest, deepest));
    }
    // and drives off, as if nothing were there
    let was = marks(&s.riders[C]);
    let thuds = s.riders[C].thuds;
    s.riders[C].press = keys(0, 128, 0, 0);
    s.run(2.0);
    s.riders[C].press = keys(128, 128, BRAKE, 0);
    let rolls = s.until(3.0, |s| how(&s.riders[W], ids[C]) != Some(HELD));
    s.run(1.0);
    let off = apart(car_at(&s.riders[C]), waits_at);
    let wrong = since(&s.riders[C], was);
    check.line(off > 80.0, &format!("the waiting car drives off ({:.0} units)", off));
    check.timed(rolls && (wrong == 0 || s.riders[C].thuds > thuds), &format!("freely: it rolls again as the others are told, and {} of its Rides were others than its own", wrong));

    // a walker before a slow car is pushed aside
    let at = car_at(&s.riders[B]);
    let to = (at.0 + 150.0, at.1 + 10.0);
    let walked = s.walk_to(W, to, 25.0);
    s.run(1.0);
    let before = s.riders[W].led.feet.place();
    let stands = walked && (before[0] - to.0).hypot(before[1] - to.1) < 20.0;
    s.riders[B].press = keys(170, 128, 0, 0);
    let past = s.until(12.0, |s| car_at(&s.riders[B]).0 > before[0] + 70.0);
    s.riders[B].press = keys(128, 128, BRAKE, 0);
    s.run(1.5);
    let p = s.riders[W].led.feet.place();
    let pushed = (p[1] - before[1]).abs();
    let ride = s.riders[B].led.ride;
    let in_car = ride.and_then(|r| fleet::bumper(&r).and_then(|by| by.touches(p[0], p[1], p[2], 0.0))).is_some();
    let mut near: Vec<Obstacle> = Vec::new();
    let c = s.riders[W].led.feet.chunk();
    s.riders[W].world.settle(c[0], c[1], walker::NEAR);
    let (mut px, mut py) = (p[0], p[1]);
    let stuck = s.riders[W].world.collide_circle(&mut px, &mut py, BODY_RADIUS - 2.0, p[2], &mut near);
    let beside = apart(car_at(&s.riders[B]), (p[0], p[1])) > 45.0;
    check.line(stands && past && pushed > 15.0 && !in_car && !stuck && beside, &format!("a walker who stands before a slow car is pushed aside ({:.0} units), and stands in nothing", pushed));
    if !(stands && past) {
        println!("     the walker stood {} the car came {}", stands, past);
    }

    // the others go: the fences stand again, as the one far away hears
    for k in here {
        s.riders[k].cut();
        s.riders[k].away = true;
    }
    let again = s.until(45.0, |s| s.riders[E].world.felled().is_empty());
    check.line(again, &format!("with nobody near, what lay stands again ({} still lie for the one far away)", s.riders[E].world.felled().len()));
    for k in [A, B, C, W, E] {
        for f in s.riders[k].fixes.iter().take(3) {
            println!("     {}", f);
        }
    }
    end(&check);
}
