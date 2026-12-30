// What a car does to the trees and the street lamps it runs into, and to a log that lies about: torn off, thrown, and at rest again soon. And the
// one condition that a car has, whatever harms it.

use fang::host::{BUTTON_LEFT, KEY_UP};
use survival::needs::Needs;
use survival::{breaking, crash, item, timber};
use worldlib::cardrive::{self, world_point, CarState};
use worldlib::carmodel;
use worldlib::character::Boom;
use worldlib::game::Game;
use worldlib::hedge::is_hedge;
use worldlib::logs::Log;
use worldlib::obstacle::{Obstacle, KIND_TRUNK};
use worldlib::survive::EventKind;

use crate::breaking::arm;
use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

const KMH: f64 = cardrive::KMH_PER_SPEED;

fn quiet(g: &mut Game, keys: u64) {
    let s = survival_mut(g);
    s.needs = Needs::new();
    s.dead = false;
    s.foes.list.clear();
    frame(g, &input(keys, 0));
}

fn wait(g: &mut Game, frames: u32) {
    for _n in 0..frames {
        quiet(g, 0);
    }
}

// Things of this kind that a car can knock down, with a heading from which the way to them, and on behind them, is free.
fn targets(g: &Game, lamp: bool, most: usize) -> Vec<(Obstacle, f64)> {
    reachable(g, most, 1.0, |o| if lamp { cardrive::is_lamp(o) } else { o.kind == KIND_TRUNK && cardrive::is_heavy(o) })
}

// `room`: how much of the way has to be free, 1 all of it. What gives way itself is no hindrance to a shorter one.
fn reachable<F: Fn(&Obstacle) -> bool>(g: &Game, most: usize, room: f64, right: F) -> Vec<(Obstacle, f64)> {
    let mut out: Vec<(Obstacle, f64)> = Vec::new();
    let mut near = Vec::new();
    for slot in g.world.slots.iter() {
        for o in slot.obs.iter() {
            let o: &Obstacle = o;
            if !slot.live || !right(o) || out.len() >= most || !g.world.all_there(o.x, o.y) {
                continue;
            }
            for k in 0..8 {
                let a = k as f64 * 0.785398;
                let free = (0..12).all(|n| {
                    let d = (-520.0 + 100.0 * n as f64) * room;
                    let p = world_point(&CarState::at(o.x, o.y, a), d, 0.0);
                    g.world.obstacles_near(p.0, p.1, if room < 1.0 { 42.0 } else { 70.0 }, &mut near);
                    near.iter().all(|q| q.rooftop || (q.x == o.x && q.y == o.y) || (room < 1.0 && (cardrive::is_sign(q) || is_hedge(q)) && (q.x - o.x).hypot(q.y - o.y) < 250.0)) && g.world.footing(p.0, p.1) > g.world.water(p.0, p.1) && (g.world.footing(p.0, p.1) - o.z0).abs() < 60.0
                });
                if free {
                    out.push((*o, a));
                    break;
                }
            }
        }
    }
    out
}

fn drive_at(g: &mut Game, o: &Obstacle, angle: f64, aside: f64, speed: f64) {
    drive_from(g, o, angle, (-300.0, aside), speed);
}

fn drive_from(g: &mut Game, o: &Obstacle, angle: f64, from: (f64, f64), speed: f64) {
    let p = world_point(&CarState::at(o.x, o.y, angle), from.0, from.1);
    let d = &mut g.cars;
    if let Some(cars) = d.as_mut() {
        cars.put_driven(&g.world, p.0, p.1, angle, carmodel::SEDAN, 0);
        if let Some(d) = cars.driven.as_mut() {
            d.state.speed = speed;
        }
    }
}

fn car(g: &Game) -> (CarState, f64) {
    let d = g.cars.as_ref().and_then(|c| c.driven).expect("a car");
    (d.state, d.cond.whole)
}

fn parts<'a>(g: &'a Game, o: &Obstacle) -> Vec<&'a Log> {
    g.world.logs.list.iter().filter(|l| l.x == o.x && l.y == o.y).collect()
}

struct Went {
    down: bool,
    far: f64,   // game units from its foot to where the farthest part rests, along the car's way
    rose: f64,  // the highest that the middle of a part got above where it stood
    until: f64, // seconds until all rest
    parts: usize,
    crashes: u32,
    sound: bool, // every part ends on what is under it, neither in it nor above it
    before: f64,
    after: f64,
    lost: f64,
}

fn hit(g: &mut Game, o: &Obstacle, angle: f64, aside: f64, speed: f64) -> Went {
    drive_at(g, o, angle, aside, speed);
    let mut w = Went { down: false, far: 0.0, rose: 0.0, until: 0.0, parts: 0, crashes: 0, sound: true, before: 0.0, after: 0.0, lost: 0.0 };
    let whole = car(g).1;
    for n in 0..700 {
        let was = car(g).0.speed;
        quiet(g, if w.down { 0 } else { KEY_UP });
        w.crashes += seen(g, EventKind::TreeDown) + seen(g, EventKind::Breaks);
        if !w.down && !parts(g, o).is_empty() {
            w.down = true;
            w.before = was;
            w.after = car(g).0.speed;
            w.lost = whole - car(g).1;
        }
        if w.down {
            let list = parts(g, o);
            for l in list.iter().filter(|l| !l.is_stump()) {
                w.rose = w.rose.max(l.point(l.middle())[2] - o.z0 - (l.cut + l.middle()));
            }
            if list.iter().all(|l| l.still()) {
                w.until = n as f64 / 60.0;
                break;
            }
        }
    }
    let list: Vec<Log> = parts(g, o).iter().map(|l| **l).collect();
    let (hx, hy) = (world_point(&CarState::at(0.0, 0.0, angle), 1.0, 0.0).0, world_point(&CarState::at(0.0, 0.0, angle), 1.0, 0.0).1);
    let mut near = Vec::new();
    for l in list.iter().filter(|l| !l.is_stump()) {
        let m = l.point(l.middle());
        w.far = w.far.max((m[0] - o.x) * hx + (m[1] - o.y) * hy);
        w.parts += 1;
        let mut least = 1.0e9f64;
        for k in 0..9 {
            let p = l.point(l.low() + (l.top() - l.low()) * k as f64 / 8.0);
            least = least.min(p[2] - l.thick(l.middle()) - g.world.bears(p[0], p[1], 1.0e9, &mut near));
        }
        if least > 22.0 || least < -30.0 {
            w.sound = false;
            println!("    a part from {} to {} of the one at {:.0} {:.0} ends {:.0} above what is under it", l.first, l.end, l.x, l.y, least);
        }
    }
    if let Some(cars) = g.cars.as_mut() {
        cars.start_over();
    }
    wait(g, 2);
    w
}

fn thrown(c: &mut Check, g: &mut Game, lamp: bool) {
    let name = if lamp { "lamp" } else { "tree" };
    let list = targets(g, lamp, 12);
    c.line(list.len() >= 4, &format!("there are {}s to run into ({})", name, list.len()));
    for (k, (o, a)) in list.iter().enumerate() {
        let speed = [280.0, 420.0, 560.0, 600.0][k % 4];
        let aside = [0.0, 25.0, -25.0][k % 3];
        let w = hit(g, o, *a, aside, speed);
        let keeps = w.after / w.before.max(1.0);
        let text = format!("{} of {:.0} m, {:.0} thick, at {:.0} km/h: {:.1} m on, {} parts at rest after {:.1} s, {} crashes; the car keeps {:.0} % and loses {:.3}", name, (o.crown_top.max(o.top) - o.z0) * 0.03, o.hu, w.before * KMH, w.far * 0.03, w.parts, w.until, w.crashes, keeps * 100.0, w.lost);
        let fast = w.before >= timber::THROWS_FROM;
        c.line(w.down && w.sound && w.parts >= 1 && w.until > 0.0 && w.until < 11.0 && w.crashes >= 1 && w.lost > 0.0 && w.lost < 0.3 && keeps > 0.55 && keeps < 0.97 && (!fast || !lamp || w.far > 15.0), &text);
    }
}

// A log in the way does not stop a car for good: it is sent off.
fn shoved(c: &mut Check, g: &mut Game) {
    let list = targets(g, false, 14);
    let (o, a) = match list.iter().find(|(o, _)| parts(g, o).is_empty()) {
        Some(t) => *t,
        None => return c.line(false, "there is a tree to lay down"),
    };
    let (hx, hy) = world_point(&CarState::at(0.0, 0.0, a), 1.0, 0.0);
    g.world.fell_tree(&o, (-hy, hx), 20.0, (g.ch.x, g.ch.y));
    let last = g.world.logs.list.len() - 1;
    g.world.logs.list[last].snaps = 0;
    for _n in 0..400 {
        quiet(g, 0);
    }
    let was = g.world.logs.list[last].point(g.world.logs.list[last].middle());
    let target = Obstacle { x: was[0], y: was[1], ..o };
    drive_at(g, &target, a, 0.0, 400.0);
    let mut most = -1.0e9f64;
    for _n in 0..240 {
        quiet(g, KEY_UP);
        let p = car(g).0;
        most = most.max((p.x - was[0]) * hx + (p.y - was[1]) * hy);
    }
    let went = parts(g, &o).iter().filter(|l| !l.is_stump()).map(|l| (l.point(l.middle())[0] - was[0]) * hx + (l.point(l.middle())[1] - was[1]) * hy).fold(-1.0e9, f64::max);
    c.line(most > 60.0 && went > 20.0, &format!("a log across the way is sent {:.1} m on, and the car gets {:.1} m past where it lay", went * 0.03, most * 0.03));
    if let Some(cars) = g.cars.as_mut() {
        cars.start_over();
    }
    wait(g, 2);
}

// A blow by hand goes on where a crash has left off, and the screen says what the car has.
fn one_health(c: &mut Check, g: &mut Game) {
    let (x, y) = (g.ch.x + 300.0, g.ch.y);
    if let Some(cars) = g.cars.as_mut() {
        cars.put_driven(&g.world, x, y, 0.0, carmodel::SEDAN, 0);
        cars.abandon(&mut g.world);
    }
    wait(g, 2);
    if let Some(cars) = g.cars.as_mut() {
        cars.harm_at(&mut g.world, x, y, 0.5);
    }
    wait(g, 2);
    arm(g, item::BAT);
    let mut left = 1.0;
    let mut blows = 0;
    let mut told = true;
    for _n in 0..400 {
        let yaw = 0.0;
        g.ch.place(x + 0.0, y + cardrive::HALF_WIDTH + 22.0, yaw);
        g.boom = Boom::new(yaw);
        let s = survival_mut(g);
        s.needs = Needs::new();
        s.foes.list.clear();
        frame(g, &input(0, BUTTON_LEFT));
        match g.cars.as_ref().and_then(|c| c.whole_at(x, y)) {
            Some(now) => {
                if now < left - 1.0e-9 {
                    if left < 1.0 {
                        blows += 1;
                        let s = survival(g);
                        told = told && s.breaking.what == breaking::CAR && (s.breaking.left - now).abs() < 1.0e-6;
                    }
                    left = now;
                }
            }
            None => break,
        }
        if left < crash::SMOKES {
            break;
        }
    }
    c.line(blows >= 1 && left < crash::SMOKES && left > 0.0 && told, &format!("a bat goes on where a crash left off: from 0.50 to {:.2} in {} blows, it smokes, and the screen says so", left, blows));
}

// An airfield's fence: a car opens it, and so does a hatchet; a slow car does not. It lies there then, and one walks over it.
fn wire(c: &mut Check, g: &mut Game) {
    if !g.teleport_airfield() {
        return c.line(false, "there is an airfield");
    }
    wait(g, 200);
    let mut near = Vec::new();
    let mut found: Vec<(Obstacle, f64)> = Vec::new();
    for slot in g.world.slots.iter() {
        for o in slot.obs.iter() {
            let o: &Obstacle = o;
            if !slot.live || !cardrive::is_mesh(o) || found.iter().any(|f| (f.0.x - o.x).abs() + (f.0.y - o.y).abs() < 600.0) {
                continue;
            }
            let a = fang::math::atan2(-o.ux as f32, o.uy as f32) as f64;
            for a in [a, a + 3.14159265] {
                let free = (0..9).all(|n| {
                    let p = world_point(&CarState::at(o.x, o.y, a), -420.0 + 85.0 * n as f64, 0.0);
                    g.world.obstacles_near(p.0, p.1, 60.0, &mut near);
                    near.iter().all(|q| q.rooftop || cardrive::is_mesh(q)) && (g.world.footing(p.0, p.1) - g.world.footing(o.x, o.y)).abs() < 30.0 && g.world.footing(p.0, p.1) > g.world.water(p.0, p.1)
                });
                if free && found.iter().all(|f| f.0.x != o.x) {
                    found.push((*o, a));
                }
            }
        }
    }
    if found.len() < 3 {
        return c.line(false, &format!("an airfield has a fence to run into ({} lengths)", found.len()));
    }
    let there = |g: &Game, o: &Obstacle| g.world.slots.iter().any(|s| s.live && s.obs.iter().any(|q| q.x == o.x && q.y == o.y && cardrive::is_mesh(q)));
    let mut past = [0.0; 2];
    let mut stands = [true; 2];
    let mut falls = 0;
    for (k, speed) in [200.0, 450.0].iter().enumerate() {
        let (o, a) = found[k];
        drive_at(g, &o, a, 0.0, *speed);
        for _n in 0..90 {
            if k == 0 {
                if let Some(d) = g.cars.as_mut().and_then(|c| c.driven.as_mut()) {
                    d.state.speed = d.state.speed.min(200.0);
                }
            }
            quiet(g, if k == 0 { 0 } else { KEY_UP });
            falls = falls.max(survival(g).debris.others().2);
        }
        let p = car(g).0;
        let (hx, hy) = world_point(&CarState::at(0.0, 0.0, a), 1.0, 0.0);
        past[k] = (p.x - o.x) * hx + (p.y - o.y) * hy;
        stands[k] = there(g, &o);
        if let Some(cars) = g.cars.as_mut() {
            cars.start_over();
        }
        wait(g, 2);
    }
    c.line(stands[0] && past[0] < 0.0 && !stands[1] && past[1] > 100.0, &format!("an airfield's fence stops a car at {:.0} km/h, and one at {:.0} is {:.0} m past it", 200.0 * KMH, 450.0 * KMH, past[1] * 0.03));
    // (which side: the radius of its removal says it, airbase.rs)
    let (o, a) = found[1];
    let (hx, hy) = world_point(&CarState::at(0.0, 0.0, a), 1.0, 0.0);
    let left = o.ux * hy - o.uy * hx > 0.0;
    let lies = g.world.lies_left(&o);
    c.line(falls == 1 && lies == Some(left), &format!("it swings down the way the car goes ({}), and lies there", if left { "left" } else { "right" }));
    let (o, a) = found[2];
    arm(g, item::HATCHET);
    let (hx, hy) = world_point(&CarState::at(0.0, 0.0, a), 1.0, 0.0);
    let yaw = fang::math::atan2(-(hx as f32), -(hy as f32));
    g.teleport(o.x - hx * 26.0, o.y - hy * 26.0, yaw);
    wait(g, 120);
    let was = there(g, &o);
    let mut blows = 0;
    for _n in 0..900 {
        g.ch.place(o.x - hx * 26.0, o.y - hy * 26.0, yaw);
        g.boom = Boom::new(yaw);
        let s = survival_mut(g);
        s.needs = Needs::new();
        s.foes.list.clear();
        frame(g, &input(0, BUTTON_LEFT));
        blows += seen(g, EventKind::Chop) + seen(g, EventKind::Breaks);
        if !there(g, &o) {
            break;
        }
    }
    let (mut x, mut y) = (o.x, o.y);
    let z = g.world.footing(o.x, o.y);
    let open = !g.world.collide_circle(&mut x, &mut y, 12.0, z, &mut near);
    c.line(was && !there(g, &o) && open && blows >= 5, &format!("a hatchet opens it with {} blows, and one walks through", blows));
}

// Drives through `o` and on. How many of its kind went, and the most leaves, signs, lengths of fence and planks that flew at once.
fn through(g: &mut Game, o: &Obstacle, a: f64, speed: f64) -> (u32, [usize; 4]) {
    drive_from(g, o, a, (-130.0, 0.0), speed);
    let mut most = [0; 4];
    let mut broke = 0;
    for _n in 0..36 {
        quiet(g, KEY_UP);
        broke += seen(g, EventKind::Smash);
        let d = &survival(g).debris;
        let n = d.others();
        for (m, now) in most.iter_mut().zip([n.0, n.1, n.2, d.count()]) {
            *m = (*m).max(now);
        }
    }
    if let Some(cars) = g.cars.as_mut() {
        cars.start_over();
    }
    wait(g, 2);
    (broke, most)
}

// Is the thing solid, in a list of the chunks? And does a chunk still draw it as a sign that stands?
fn standing(g: &Game, o: &Obstacle) -> bool {
    g.world.slots.iter().any(|s| s.live && s.obs.iter().any(|q| q.x == o.x && q.y == o.y && q.kind == o.kind))
}

// The wild bush at (x, y), if it stands.
fn bush_at(g: &Game, x: f64, y: f64) -> bool {
    g.world.slots.iter().any(|s| s.live && s.grove.under.iter().any(|t| s.cx as f64 * 1000.0 + t.x as f64 == x && s.cy as f64 * 1000.0 + t.y as f64 == y))
}

// Wild bushes go flat before a car, for little of its speed and nothing of its condition, and stay so; a car that creeps parts them; a grenade flattens those round it.
fn bushes(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).foes.nobody = true;
    survival_mut(&mut g).newcomer = false;
    g.world.set_rich(true);
    g.world.set_forest(true);
    wait(&mut g, 200);
    let mut found: Vec<(Obstacle, f64)> = Vec::new();
    let mut near = Vec::new();
    for s in g.world.slots.iter().filter(|s| s.live && s.detail) {
        for t in s.grove.under.iter() {
            let (x, y) = (s.cx as f64 * 1000.0 + t.x as f64, s.cy as f64 * 1000.0 + t.y as f64);
            let z = g.world.footing(x, y);
            for k in 0..8 {
                let a = k as f64 * 0.785398;
                let free = (0..9).all(|n| {
                    let p = world_point(&CarState::at(x, y, a), -360.0 + 60.0 * n as f64, 0.0);
                    g.world.obstacles_near(p.0, p.1, 60.0, &mut near);
                    near.is_empty() && g.world.all_there(p.0, p.1) && (g.world.footing(p.0, p.1) - z).abs() < 60.0 && z > g.world.water(p.0, p.1)
                });
                if free && found.iter().all(|f| (f.0.x - x).hypot(f.0.y - y) > 400.0) {
                    found.push((Obstacle::circle(KIND_TRUNK, x, y, 1.0, z, z + t.height as f64), a));
                    break;
                }
            }
        }
    }
    println!("      {} wild bushes with a free way to them", found.len());
    if found.len() < 3 {
        return c.line(false, "there are wild bushes to drive over");
    }
    let (o, a) = found[0];
    // (put down upon it: a car that hardly moves)
    drive_from(&mut g, &o, a, (0.0, 0.0), 30.0);
    quiet(&mut g, 0);
    let slow = bush_at(&g, o.x, o.y);
    drive_from(&mut g, &o, a, (-250.0, 0.0), 500.0);
    let whole = car(&g).1;
    let (mut most, mut heard, mut before, mut after) = (0, 0, 0.0, 0.0);
    for _n in 0..30 {
        let was = car(&g).0.speed;
        quiet(&mut g, KEY_UP);
        heard += seen(&g, EventKind::Smash);
        most = most.max(survival(&g).debris.others().0);
        if before == 0.0 && !bush_at(&g, o.x, o.y) {
            before = was;
            after = car(&g).0.speed;
        }
    }
    c.line(slow && before > 0.0 && heard > 0 && most > 20, &format!("a car that creeps parts a wild bush; at speed it bursts into {} leaves and is gone", most));
    c.line(after > before * 0.85 && after < before && car(&g).1 == whole, &format!("the car goes on at {:.0} of {:.0} km/h, unharmed", after * KMH, before * KMH));
    if let Some(cars) = g.cars.as_mut() {
        cars.start_over();
    }
    let (hx, hy) = (g.ch.x, g.ch.y);
    g.teleport(o.x + 60000.0, o.y, 0.0);
    let mut away = false;
    for _n in 0..400 {
        quiet(&mut g, 0);
        away = g.world.get((o.x / 1000.0).floor() as i32, (o.y / 1000.0).floor() as i32).is_none();
        if away {
            break;
        }
    }
    g.teleport(hx, hy, 0.0);
    wait(&mut g, 200);
    let back = away && g.world.all_there(o.x, o.y) && !bush_at(&g, o.x, o.y);
    // (and when its chunk is made again where it is, as after an edit)
    let i = g.world.get((o.x / 1000.0).floor() as i32, (o.y / 1000.0).floor() as i32);
    if let Some(i) = i {
        g.world.slots[i].stale = true;
        for _n in 0..100 {
            quiet(&mut g, 0);
            if !g.world.slots[i].stale {
                break;
            }
        }
    }
    let again = i.map_or(false, |i| !g.world.slots[i].stale) && !bush_at(&g, o.x, o.y);
    c.line(back && again, "who comes back later finds it still gone, and so does who is there when the ground is made again");
    // (another one, which has undergrowth round it only when one is there)
    let other = found[1].0;
    g.teleport(other.x + 300.0, other.y, 0.0);
    wait(&mut g, 200);
    let stands = bush_at(&g, other.x, other.y);
    let s = &mut g;
    let z = s.world.footing(other.x, other.y);
    let edits = s.world.edits.removals.len();
    if let Some(v) = s.survival.as_mut() {
        v.blast(&mut s.world, survival::blast::GRENADE, [other.x + 40.0, other.y, z + 5.0], 0);
    }
    c.line(stands && !bush_at(s, other.x, other.y) && s.world.edits.removals.len() == edits, "another one stands until a grenade goes off beside it, and no edit is spent on it");
    // the low shrubs of a wood's edge, which are ground cover
    let mut low = Vec::new();
    let mut spot = None;
    for i in 0..s.world.slots.len() {
        let ch = &s.world.slots[i];
        if ch.live && ch.detail && spot.is_none() {
            worldlib::groundcover::shrubs(&s.world.seed, &s.world.pal, ch, s.world.organic, [100.0, 100.0, 900.0, 900.0], 20, &mut low);
            spot = low.first().map(|p| (ch.cx as f64 * 1000.0 + p.x, ch.cy as f64 * 1000.0 + p.y, low.len()));
        }
    }
    match spot {
        Some((x, y, n)) => {
            let next = CarState { speed: 300.0, ..CarState::at(x, y, 0.0) };
            let t = std::time::Instant::now();
            let went = s.world.car_flattens(&next).iter().filter(|b| b.x == x && b.y == y && b.grown.is_none()).count();
            let took = t.elapsed().as_secs_f64() * 1000.0;
            let again = s.world.car_flattens(&next).iter().filter(|b| b.x == x && b.y == y).count();
            c.line(went == 1 && again == 0, &format!("one of the {} low shrubs of a chunk goes flat too, once ({:.3} ms)", n, took));
        }
        None => c.line(false, "there are low shrubs"),
    }
}

// A hedge bursts into leaves and nothing else, and is gone.
fn hedges(c: &mut Check, g: &mut Game) {
    // (one with nothing else but hedges in the way)
    let list = reachable(g, 12, 0.33, is_hedge);
    let mut got = None;
    for (o, a) in list {
        let (broke, most) = through(g, &o, a, 450.0);
        got = Some((o, broke, most));
        if most[3] == 0 {
            break;
        }
        wait(g, 600);
    }
    let (o, broke, most) = match got {
        Some(g) => g,
        None => return c.line(false, "there is a hedge to drive through"),
    };
    let left = survival(g).debris.others().0;
    wait(g, 700);
    c.line(broke >= 1 && !standing(g, &o) && most[0] >= 50 && most[3] == 0 && left > 0 && survival(g).debris.others().0 == 0, &format!("a car bursts a hedge into {} leaves and no planks, and they are gone after a while", most[0]));
}

// Strikes at `o` with a hatchet from four sides until it is gone. The most pieces and signs that flew, or None: it stands.
fn hew(g: &mut Game, o: &Obstacle) -> Option<(usize, usize)> {
    arm(g, item::HATCHET);
    let off = 18.0 + if o.is_box() { o.hv.min(o.hu) } else { o.hu };
    for (hx, hy) in [(o.uy, -o.ux), (-o.uy, o.ux), (o.ux, o.uy), (-o.ux, -o.uy)] {
        let yaw = fang::math::atan2(-(hx as f32), -(hy as f32));
        let (x, y) = (o.x - hx * off, o.y - hy * off);
        g.teleport(x, y, yaw);
        wait(g, 60);
        let (mut pieces, mut signs) = (0, 0);
        for _n in 0..400 {
            g.ch.place(x, y, yaw);
            g.boom = Boom::new(yaw);
            let s = survival_mut(g);
            s.needs = Needs::new();
            s.foes.list.clear();
            frame(g, &input(0, BUTTON_LEFT));
            pieces = pieces.max(survival(g).debris.count());
            signs = signs.max(survival(g).debris.others().1);
            if !standing(g, o) {
                return Some((pieces, signs));
            }
        }
    }
    None
}

// A garden table goes to pieces under a hatchet. (No car gets into a garden.)
fn tables(c: &mut Check, g: &mut Game) {
    let all: Vec<Obstacle> = g.world.slots.iter().filter(|s| s.live).flat_map(|s| s.obs.iter()).filter(|o| cardrive::is_table(o) && g.world.all_there(o.x, o.y)).copied().collect();
    let got = all.iter().take(3).any(|o| hew(g, o).map_or(false, |n| n.0 > 0));
    c.line(got, &format!("a hatchet breaks a garden table ({} in sight)", all.len()));
}

// The signs that stand about here, `what` they are, come off whole under a hatchet.
fn boards(c: &mut Check, g: &mut Game, what: &str, least: usize) {
    let mut all: Vec<Obstacle> = Vec::new();
    for o in g.world.slots.iter().filter(|s| s.live).flat_map(|s| s.obs.iter()) {
        if cardrive::is_sign(o) && g.world.sign_of(o).is_some() && !all.iter().any(|q| q.x == o.x && q.y == o.y) {
            all.push(*o);
        }
    }
    let kinds = [all.iter().filter(|o| !o.is_box()).count(), all.iter().filter(|o| o.is_box()).count()];
    // (one that is round and one that is a box, where there are both)
    let some: Vec<Obstacle> = [false, true].iter().filter_map(|b| all.iter().find(|o| o.is_box() == *b).copied()).collect();
    let mut told = String::new();
    let mut good = some.len() >= least;
    for o in some.iter() {
        let had = survival(g).debris.others().1;
        let got = hew(g, o);
        let fine = got.map_or(false, |n| n.1 > had);
        good = good && fine;
        told.push_str(if fine { " [off]" } else if got.is_some() { " [gone, but no sign flew]" } else { " [stands]" });
    }
    c.line(good, &format!("{} come off whole under a hatchet ({} posts, {} boards):{}", what, kinds[0], kinds[1], told));
}

// The signs of the roads: a car takes them with it, whole. The chunks are made again after it, as when one comes back later.
fn signs(c: &mut Check, g: &mut Game) {
    let mut seen_posts = [0; 2]; // with one post, with two
    let mut all = true;
    let mut told = String::new();
    // (two of each kind there is, spread over the island)
    let list = g.world.cache.signs.as_ref().map(|s| s.list.clone()).unwrap_or(Vec::new());
    let mut places: Vec<(f64, f64)> = Vec::new();
    for kind in 0..8 {
        let same: Vec<(f64, f64)> = list.iter().filter(|s| s.kind == kind).map(|s| (s.x, s.y)).collect();
        if !same.is_empty() {
            places.push(same[same.len() / 3]);
            places.push(same[same.len() * 2 / 3]);
        }
    }
    for (x, y) in places {
        g.teleport(x + 60.0, y, 0.0);
        for _n in 0..200 {
            quiet(g, 0);
            if g.world.all_there(x, y) {
                break;
            }
        }
        let list = reachable(g, 3, 0.33, |o| cardrive::is_sign(o) && (o.x - x).hypot(o.y - y) < 700.0);
        for (o, a) in list {
            let posts = match g.world.sign_of(&o) {
                Some(s) => s.0.posts.len(),
                None => {
                    all = false;
                    told.push_str(&format!(" [{:.0} {:.0} is drawn by no chunk]", o.x, o.y));
                    continue;
                }
            };
            if seen_posts[posts - 1] >= 4 || !standing(g, &o) {
                continue;
            }
            seen_posts[posts - 1] += 1;
            let (broke, most) = through(g, &o, a, 450.0);
            let by = |s: &worldlib::chunk::Chunk| s.live && (o.x / 1000.0 - 0.5 - s.cx as f64).abs() < 1.0 && (o.y / 1000.0 - 0.5 - s.cy as f64).abs() < 1.0;
            for s in g.world.slots.iter_mut().filter(|s| by(s)) {
                s.stale = true;
            }
            for _n in 0..100 {
                if !g.world.slots.iter().any(|s| by(s) && s.stale) {
                    break;
                }
                quiet(g, 0);
            }
            let gone = !standing(g, &o) && g.world.sign_of(&o).map_or(true, |s| posts == 2 && s.0.parts[2] == (0, 0));
            let good = broke >= 1 && gone && most[1] >= 1;
            all = all && good;
            told.push_str(&format!(" [{} of {}: {}]", most[1], posts, if good { "gone" } else { "BAD" }));
        }
    }
    c.line(all && seen_posts[0] > 0 && seen_posts[1] > 0, &format!("a car knocks over road signs with one post and with two, and they stay down when the chunk is made again:{}", told));
}

pub fn run(c: &mut Check) {
    println!("knocks:");
    let mut g = new_game();
    survival_mut(&mut g).foes.nobody = true;
    survival_mut(&mut g).newcomer = false;
    g.world.set_rich(true);
    wait(&mut g, 200);
    one_health(c, &mut g);
    thrown(c, &mut g, true);
    thrown(c, &mut g, false);
    shoved(c, &mut g);
    hedges(c, &mut g);
    bushes(c);
    tables(c, &mut g);
    boards(c, &mut g, "street signs", 1);
    // (only the airfields of an island with its own roads have fences)
    let mut g = Game::with_options(6, true, true, true);
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_sea(true);
    g.set_roads(true);
    g.enable_cars();
    g.enable_survival();
    survival_mut(&mut g).foes.nobody = true;
    survival_mut(&mut g).newcomer = false;
    survival_mut(&mut g).director.on = false;
    wire(c, &mut g);
    let _ = g.teleport_airfield();
    wait(&mut g, 200);
    boards(c, &mut g, "the airfield's signs", 2);
    g.world.set_rich(true);
    signs(c, &mut g);
}
