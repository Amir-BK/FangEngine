// Cars that run into things: from which speed each goes through which wall, where it is then, and what it leaves alone.

use fang::host::KEY_UP;
use survival::breaking;
use survival::crash;
use survival::needs::Needs;
use worldlib::cardrive::{self, world_point, CarState};
use worldlib::carmodel;
use worldlib::game::Game;
use worldlib::housewalk::{to_local, to_world, HouseWalk};
use worldlib::survive::EventKind;
use worldlib::town::HouseSpec;

use crate::harness::{frame, input, new_game, seen, survival_mut, Check};

const WALLS: [(u8, &str); 4] = [(breaking::PARTITION, "between rooms"), (breaking::SIDING, "siding"), (breaking::RENDER, "render"), (breaking::BRICK, "brick")];
const STYLES: [(u8, &str); 7] = [(carmodel::SEDAN, "sedan"), (carmodel::PICKUP, "pickup"), (carmodel::POLICE, "police"), (carmodel::SPORTS, "sports"), (carmodel::SUV, "suv"), (carmodel::TRUCK, "truck"), (carmodel::AMBULANCE, "ambulance")];
const KMH: f64 = cardrive::KMH_PER_SPEED;

// A frame with nobody about, and a player who neither tires nor starves.
fn quiet(g: &mut Game, keys: u64) {
    survival_mut(g).needs = Needs::new();
    frame(g, &input(keys, 0));
}

fn wait(g: &mut Game, frames: u32) {
    for _n in 0..frames {
        quiet(g, 0);
    }
}

fn game() -> Game {
    let mut g = new_game();
    survival_mut(&mut g).foes.nobody = true;
    survival_mut(&mut g).newcomer = false;
    wait(&mut g, 60);
    survival_mut(&mut g).foes.list.clear();
    g
}

// A way into a wall: a car's front at `at` going `angle` meets it. `spec`: the house. `back`: how far behind `at` the way is free.
#[derive(Clone, Copy)]
struct Spot {
    spec: HouseSpec,
    at: (f64, f64),
    angle: f64,
}

fn walk_of<'a>(g: &'a Game, s: &HouseSpec) -> Option<&'a HouseWalk> {
    for slot in g.world.slots.iter() {
        for h in slot.open.iter() {
            if slot.live && h.spec.lcx == s.lcx && h.spec.lcy == s.lcy {
                return Some(h);
            }
        }
    }
    None
}

fn homes(g: &Game) -> Vec<HouseSpec> {
    let mut out = Vec::new();
    for slot in g.world.slots.iter() {
        for h in slot.open.iter() {
            if slot.live && h.spec.civic == 0 {
                out.push(h.spec);
            }
        }
    }
    out
}

// What the front of a car at `spot` meets right before it: the strongest thing, and whether a piece of `what` is among it.
fn meets(g: &Game, spot: &Spot, what: u8) -> bool {
    let h = match walk_of(g, &spot.spec) {
        Some(h) => h,
        None => return false,
    };
    let floor = h.floor_z(0);
    let car = CarState::at(spot.at.0, spot.at.1, spot.angle);
    let mut found = 0;
    for side in [-47.0, -23.0, 0.0, 23.0, 47.0] {
        for z in [floor + 14.5, floor + 47.5] {
            let (p, q) = (world_point(&car, 0.0, side), world_point(&car, 12.0, side));
            let (p, q) = ([p.0, p.1, z], [q.0, q.1, z]);
            if g.world.door_met(p, q).is_some() || g.world.furniture_met(p, q).is_some() {
                return false;
            }
            if let Some(m) = g.world.wall_met(p, q, true) {
                if m.stuff == what {
                    found += 1;
                } else if m.stuff != breaking::WINDOW {
                    return false;
                }
            }
        }
    }
    found >= 6
}

// Is the ground before a car at `spot` free for `far`, and as high as the house's floor allows?
fn run_up(g: &Game, spot: &Spot, far: f64) -> bool {
    let h = match walk_of(g, &spot.spec) {
        Some(h) => h,
        None => return false,
    };
    let floor = h.floor_z(0);
    let car = CarState::at(spot.at.0, spot.at.1, spot.angle);
    let mut near = Vec::new();
    let mut d = 20.0;
    while d <= far + 180.0 {
        let at = world_point(&car, -d, 0.0);
        let back = CarState::at(at.0, at.1, spot.angle);
        if d > 96.0 && cardrive::blocked(&back, &g.world, None, &mut near) {
            return false;
        }
        let z = g.world.footing(at.0, at.1);
        if floor - z > 30.0 || z > floor + 4.0 {
            return false;
        }
        d += 24.0;
    }
    true
}

// Places where a car can be driven at a wall of this stuff: outer walls from outside, and walls between rooms from inside.
fn spots(g: &Game, spec: &HouseSpec, what: u8) -> Vec<Spot> {
    let mut out = Vec::new();
    let h = match walk_of(g, spec) {
        Some(h) => h,
        None => return out,
    };
    for w in h.walls.iter() {
        if w.floor != 0 {
            continue;
        }
        let (u0, u1, q0, q1) = if w.along_i { (w.b.a0, w.b.a1, w.b.f0, w.b.f1) } else { (w.b.f0, w.b.f1, w.b.a0, w.b.a1) };
        let outer = if w.along_i { w.b.f0 <= h.f0 + 0.01 || w.b.f1 >= h.f1 - 0.01 } else { w.b.a0 <= h.a0 + 0.01 || w.b.a1 >= h.a1 - 0.01 };
        if outer == (what == breaking::PARTITION) {
            continue;
        }
        let low = if w.along_i { w.b.f0 <= h.f0 + 0.01 } else { w.b.a0 <= h.a0 + 0.01 };
        let sides: &[f64] = if !outer { &[-1.0, 1.0] } else if low { &[-1.0] } else { &[1.0] };
        for side in sides.iter() {
            let face = if *side < 0.0 { q0 } else { q1 };
            let mut u = u0 + 50.0;
            while u <= u1 - 50.0 {
                let v = face + side * 2.0;
                let (a, f) = if w.along_i { (u, v) } else { (v, u) };
                let at = to_world(&h.spec, a, f);
                // towards the wall: against `side` along the axis the wall is thin in
                let (dx, dy) = if w.along_i { (h.spec.fx * -side, h.spec.fy * -side) } else { (h.spec.fy * side, h.spec.fx * -side) };
                let angle = fang::math::atan2(dy as f32, dx as f32) as f64;
                // (the car's front is half its length ahead of its middle)
                let spot = Spot { spec: *spec, at: at, angle: angle };
                if meets(g, &spot, what) {
                    out.push(spot);
                }
                u += 16.0;
            }
        }
    }
    out
}

// Puts the player before the house's front, and waits for its rooms.
fn before(g: &mut Game, s: &HouseSpec) {
    g.teleport(s.lcx + s.fx * (s.front_b + 150.0), s.lcy + s.fy * (s.front_b + 150.0), 0.0);
    wait(g, 30);
}

// A wall of this stuff to drive at, with a run of `far` before it (0: none needed), the player before its house.
fn find(g: &mut Game, what: u8, far: f64) -> Option<Spot> {
    let (hx, hy) = (g.ch.x, g.ch.y);
    let kind = if what == breaking::PARTITION { None } else { Some(what) };
    for n in 0..30 {
        if n > 0 {
            let (dx, dy) = (((n % 5) as f64 - 2.0) * 5000.0, ((n / 5) as f64 - 2.0) * 5000.0);
            g.teleport(hx + dx, hy + dy, 0.0);
            wait(g, 40);
        }
        let list: Vec<HouseSpec> = homes(g).into_iter().filter(|s| kind.map_or(true, |k| worldlib::ruins::stuff_of(s) == Some(k))).take(12).collect();
        for s in list {
            before(g, &s);
            let found = spots(g, &s, what).into_iter().find(|p| far <= 0.0 || run_up(g, p, far));
            if found.is_some() {
                return found;
            }
        }
    }
    None
}

// Every wall and piece whole again, and the house made so.
fn whole(g: &mut Game) {
    if let Some(c) = g.cars.as_mut() {
        c.driven = None;
    }
    g.world.reset_doors();
    wait(g, 2);
}

// The player in a car of this style, its front `gap` before the spot, at `speed`.
fn put(g: &mut Game, spot: &Spot, style: u8, gap: f64, speed: f64) {
    let car = CarState::at(spot.at.0, spot.at.1, spot.angle);
    let at = world_point(&car, -(cardrive::HALF_LENGTH + gap), 0.0);
    if let Some(cars) = g.cars.as_mut() {
        cars.put_driven(&g.world, at.0, at.1, spot.angle, style, 0);
        if let Some(d) = cars.driven.as_mut() {
            d.state.speed = speed;
        }
    }
}

fn speed_of(g: &Game) -> f64 {
    g.cars.as_ref().and_then(|c| c.driven).map_or(0.0, |d| d.state.speed)
}

fn holes(g: &Game) -> usize {
    g.world.doors.holes.iter().filter(|h| h.left <= 0.0).count()
}

// Does a car of this style at `speed` go through the wall at the spot?
fn goes(g: &mut Game, spot: &Spot, style: u8, speed: f64) -> bool {
    put(g, spot, style, 1.0, speed);
    quiet(g, 0);
    // (a weak window may give way in a wall that holds: then the wall itself is only worn)
    let went = holes(g) > 0 && g.world.doors.holes.iter().all(|h| h.left <= 0.0) && speed_of(g) > 0.0;
    whole(g);
    went
}

// The slowest speed, in km/h, from which it does; None: not even at twice any car's top speed.
fn threshold(g: &mut Game, spot: &Spot, style: u8) -> Option<f64> {
    let (mut lo, mut hi) = (200.0, 1100.0);
    if !goes(g, spot, style, hi) {
        return None;
    }
    while hi - lo > 1.0 {
        let mid = (lo + hi) * 0.5;
        if goes(g, spot, style, mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    Some(hi * KMH)
}

fn table(c: &mut Check, g: &mut Game) {
    let mut found: Vec<(u8, Spot)> = Vec::new();
    let home = (g.ch.x, g.ch.y);
    let mut rows: Vec<Vec<String>> = STYLES.iter().map(|_s| Vec::new()).collect();
    let mut worst = 0.0f64;
    for (what, _name) in WALLS {
        g.teleport(home.0, home.1, 0.0);
        wait(g, 30);
        let spot = match find(g, what, 0.0) {
            Some(s) => s,
            None => {
                c.line(false, &format!("there is a wall of stuff {} to drive at", what));
                for r in rows.iter_mut() {
                    r.push("-".to_string());
                }
                continue;
            }
        };
        found.push((what, spot));
        for (n, (style, _car)) in STYLES.iter().enumerate() {
            let got = threshold(g, &spot, *style);
            // what the rule says: the blow of the car's weight at this speed is the wall's strength
            let rule = (97.0 * (breaking::bullets(what) / crash::weight(*style)).sqrt()).max(crash::FROM) * KMH;
            worst = worst.max(got.map_or(100.0, |v| (v - rule).abs()));
            let top = cardrive::vehicle_spec(*style).max_speed * KMH;
            rows[n].push(match got {
                Some(v) => format!("{:.1}{}", v, if v > top { " (over its top speed)" } else { "" }),
                None => "-".to_string(),
            });
        }
    }
    let heads: Vec<&str> = WALLS.iter().map(|w| w.1).collect();
    println!("      km/h from which a car goes through: {}", heads.join(", "));
    for (n, (_style, car)) in STYLES.iter().enumerate() {
        println!("      {:<9} {}", car, rows[n].join("  "));
    }
    c.line(worst < 0.3 && found.len() == 4, &format!("each car goes through each wall from the speed its weight says, {:.2} km/h off at most", worst));
}

// The car's middle in the house's frame: is it within the footprint?
fn inside(g: &Game, spec: &HouseSpec) -> Option<(bool, f64, f64)> {
    let h = walk_of(g, spec)?;
    let d = g.cars.as_ref()?.driven?;
    let (a, f) = to_local(spec, d.state.x, d.state.y);
    Some((a > h.a0 && a < h.a1 && f > h.f0 && f < h.f1, d.z, h.floor_z(0)))
}

fn through(c: &mut Check, g: &mut Game) {
    let spot = match find(g, breaking::SIDING, 150.0) {
        Some(s) => s,
        None => return c.line(false, "there is a wooden wall with a run up to it"),
    };
    put(g, &spot, carmodel::SEDAN, 100.0, 600.0);
    let mut crashes = 0;
    let mut breaks = 0;
    let mut first = 0.0;
    for n in 0..120 {
        quiet(g, if n < 30 { KEY_UP } else { 0 });
        crashes += seen(g, EventKind::Crash);
        breaks += seen(g, EventKind::Breaks);
        if first == 0.0 && holes(g) > 0 {
            first = speed_of(g);
        }
    }
    let gone = holes(g);
    let (within, z, floor) = inside(g, &spot.spec).unwrap_or((false, 0.0, 1.0));
    c.line(gone >= 4 && crashes >= 1 && breaks >= 4, &format!("a sedan at {:.0} km/h bursts a wooden wall: {} pieces gone, {} crashes heard, {:.0} km/h left", 600.0 * KMH, gone, crashes, first * KMH));
    c.line(within && (z - floor).abs() < 1.5, &format!("it stands in the room after, {:.1} over the floor", z - floor));
    let cars = g.cars.as_ref().map_or(false, |c| c.driving());
    let before = g.cars.as_ref().and_then(|c| c.driven).map(|d| (d.state.x, d.state.y));
    for _n in 0..150 {
        quiet(g, fang::host::KEY_DOWN);
    }
    let after = g.cars.as_ref().and_then(|c| c.driven).map(|d| (d.state.x, d.state.y));
    let out = inside(g, &spot.spec).map_or(false, |i| !i.0);
    let went = match (before, after) {
        (Some(a), Some(b)) => ((a.0 - b.0) * (a.0 - b.0) + (a.1 - b.1) * (a.1 - b.1)).sqrt(),
        _ => 0.0,
    };
    c.line(cars && out && went > 100.0, &format!("and backs out of the hole again, {:.0} units", went));
    whole(g);
    // F in the room: the figure stands on the floor beside it, and the car stays
    put(g, &spot, carmodel::SEDAN, 100.0, 600.0);
    for n in 0..150 {
        quiet(g, if n < 30 { KEY_UP } else { 0 });
    }
    let (within, _z, floor) = inside(g, &spot.spec).unwrap_or((false, 0.0, 1.0));
    frame(g, &input(fang::host::KEY_F, 0));
    wait(g, 30);
    let left = g.cars.as_ref().map_or(false, |c| !c.driving());
    let on = (g.ch.z - floor).abs();
    c.line(within && left && on < 30.0, &format!("left in the room with F, the player stands {:.1} from the floor's height", on));
    whole(g);
}

fn slower(c: &mut Check, g: &mut Game) {
    let spot = match find(g, breaking::BRICK, 150.0) {
        Some(s) => s,
        None => return c.line(false, "there is a brick wall with a run up to it"),
    };
    put(g, &spot, carmodel::SEDAN, 6.0, 600.0);
    wait(g, 30);
    let worn: Vec<f64> = g.world.doors.holes.iter().filter(|h| h.left > 0.0).map(|h| h.left).collect();
    let least = worn.iter().fold(1.0f64, |a, b| a.min(*b));
    let out = inside(g, &spot.spec).map_or(false, |i| !i.0);
    c.line(holes(g) == 0 && worn.len() >= 2 && out, &format!("a sedan at its top speed is held by brick: {} pieces worn, to {:.2}, and it stops outside", worn.len(), least));
    put(g, &spot, carmodel::SEDAN, 6.0, 600.0);
    wait(g, 30);
    c.line(holes(g) >= 2, &format!("the second run at the same place goes through: {} pieces gone", holes(g)));
    whole(g);
    // nothing at all at 25 km/h
    let speed = 25.0 / KMH;
    put(g, &spot, carmodel::TRUCK, 2.0, speed);
    wait(g, 30);
    c.line(g.world.doors.holes.is_empty(), "a truck at 25 km/h does nothing to it");
    whole(g);
}

fn aslant(c: &mut Check, g: &mut Game) {
    let spot = match find(g, breaking::SIDING, 0.0) {
        Some(s) => s,
        None => return c.line(false, "there is a wooden wall"),
    };
    let mut most = 0;
    for turn in [1.0, -1.0] {
        // ten degrees to the wall, the corner at the spot
        let angle = spot.angle + turn * (80.0f64).to_radians();
        let into = CarState::at(spot.at.0, spot.at.1, spot.angle);
        let start = world_point(&into, -48.0, 0.0);
        let car = CarState::at(start.0, start.1, angle);
        let at = world_point(&car, -cardrive::HALF_LENGTH, 0.0);
        if let Some(cars) = g.cars.as_mut() {
            cars.put_driven(&g.world, at.0, at.1, angle, carmodel::SEDAN, 0);
            if let Some(d) = cars.driven.as_mut() {
                d.state.speed = 600.0;
            }
        }
        wait(g, 40);
        most = most.max(holes(g));
        whole(g);
    }
    c.line(most == 0, "scraping along a wooden wall at 10 degrees breaks nothing");
}

// The same drive in two new games ends the same.
fn same(c: &mut Check) {
    let mut prints = Vec::new();
    let mut gone = 0;
    for _n in 0..2 {
        let mut g = game();
        if let Some(spot) = find(&mut g, breaking::SIDING, 150.0) {
            put(&mut g, &spot, carmodel::SEDAN, 100.0, 600.0);
            for n in 0..90 {
                quiet(&mut g, if n < 30 { KEY_UP } else { 0 });
            }
            gone = holes(&g);
        }
        prints.push(g.fingerprint());
    }
    c.line(gone > 0 && prints[0] == prints[1], "the same run twice gives the same world, hole for hole");
}

pub fn run(c: &mut Check) {
    let mut g = game();
    table(c, &mut g);
    through(c, &mut g);
    slower(c, &mut g);
    aslant(c, &mut g);
    same(c);
}
