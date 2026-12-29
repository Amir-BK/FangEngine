// Cars that run into things: from which speed each goes through which wall, where it is then, and what it leaves alone.

use std::time::Instant;

use fang::host::{BUTTON_LEFT, KEY_DOWN, KEY_F, KEY_UP};
use survival::mode::HARDCORE;
use survival::breaking;
use survival::crash;
use survival::needs::Needs;
use survival::{building, foe, framing, item};
use worldlib::blocks::{self, Built};
use worldlib::cardrive::{self, world_point, CarState};
use worldlib::carmodel;
use worldlib::cars::Cars;
use worldlib::character::Boom;
use worldlib::game::Game;
use worldlib::housewalk::{to_local, to_world, HouseWalk};
use worldlib::obstacle::{Obstacle, KIND_FENCE};
use worldlib::survive::EventKind;
use worldlib::crashing;
use survival::senses::Mind;
use worldlib::town::HouseSpec;

use crate::breaking::arm;
use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

const WALLS: [(u8, &str); 4] = [(breaking::PARTITION, "between rooms"), (breaking::SIDING, "siding"), (breaking::RENDER, "render"), (breaking::BRICK, "brick")];
const STYLES: [(u8, &str); 7] = [(carmodel::SEDAN, "sedan"), (carmodel::PICKUP, "pickup"), (carmodel::POLICE, "police"), (carmodel::SPORTS, "sports"), (carmodel::SUV, "suv"), (carmodel::TRUCK, "truck"), (carmodel::AMBULANCE, "ambulance")];
const KMH: f64 = cardrive::KMH_PER_SPEED;

// A frame with nobody about, and a player who neither tires nor starves.
fn quiet(g: &mut Game, keys: u64) {
    revive(g);
    frame(g, &input(keys, 0));
}

// Well again, whatever the last crash did.
fn revive(g: &mut Game) {
    let s = survival_mut(g);
    s.needs = Needs::new();
    s.dead = false;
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

// ---------------------------------------------------------------- what the car is left like

fn cars_of(g: &mut Game) -> &mut Cars {
    g.cars.as_mut().expect("cars")
}

// What is left of the driven car.
fn whole_of(g: &Game) -> f64 {
    g.cars.as_ref().and_then(|c| c.driven).map_or(-1.0, |d| d.cond.whole)
}

fn set_driven(g: &mut Game, part: f64) {
    if let Some(d) = cars_of(g).driven.as_mut() {
        d.cond.whole = part;
        d.cond.dead = if part <= 0.0 { 0.0 } else { -1.0 };
    }
}

// The car facing away from the house at the spot, on the free ground there, at `speed`.
fn away(g: &mut Game, spot: &Spot, style: u8, speed: f64) {
    let turned = Spot { spec: spot.spec, at: spot.at, angle: spot.angle + std::f64::consts::PI };
    let into = CarState::at(spot.at.0, spot.at.1, spot.angle);
    let start = world_point(&into, -100.0, 0.0);
    let at = Spot { spec: turned.spec, at: world_point(&CarState::at(start.0, start.1, turned.angle), cardrive::HALF_LENGTH + 1.0, 0.0), angle: turned.angle };
    put(g, &at, style, 1.0, speed);
}

fn costs(c: &mut Check, g: &mut Game, spot: &Spot) {
    let mut said = Vec::new();
    let mut lives = Vec::new();
    let mut sound = true;
    let mut all = true;
    for (style, name) in STYLES {
        let top = cardrive::vehicle_spec(style).max_speed;
        let mut left = 1.0;
        let mut runs = 0;
        let mut dies = 0;
        while left > 0.0 && runs < 60 {
            whole(g);
            put(g, spot, style, 1.0, top);
            set_driven(g, left);
            quiet(g, 0);
            dies += seen(g, EventKind::CarDies);
            let wall = left - whole_of(g);
            for _n in 0..29 {
                quiet(g, 0);
                dies += seen(g, EventKind::CarDies);
            }
            runs += 1;
            if runs == 1 {
                said.push(format!("{} {:.2} ({:.2})", name, wall, 1.0 - whole_of(g)));
                // the rule: the wall takes what its strength is to the car's weight, whatever the speed
                let rule = 9.45e-7 * 9409.0 * breaking::bullets(breaking::SIDING) / crash::weight(style) / crash::stout(style);
                sound &= (wall - rule).abs() < 0.005;
            }
            left = whole_of(g);
        }
        all &= dies == 1 && left == 0.0;
        lives.push(format!("{} {}", name, runs));
    }
    c.line(sound, &format!("a run into siding at top speed costs for the wall (with what is met in the room behind it): {}", said.join(", ")));
    c.line(all, &format!("and the engine is dead after so many such runs, once: {}", lives.join(", ")));
    whole(g);
}

fn stages(c: &mut Check, g: &mut Game, spot: &Spot) {
    let style = carmodel::SEDAN;
    let top = cardrive::vehicle_spec(style).max_speed;
    let mut said = Vec::new();
    let mut right = true;
    for (part, power) in [(1.0, 1.0), (0.5, 1.0), (0.3, 0.85), (0.1, 0.6)] {
        // from just under its cap it gets to the cap and no further
        away(g, spot, style, top * power - 30.0);
        set_driven(g, part);
        for _n in 0..10 {
            quiet(g, KEY_UP);
        }
        let fast = speed_of(g);
        away(g, spot, style, 0.0);
        set_driven(g, part);
        for _n in 0..20 {
            quiet(g, KEY_UP);
        }
        said.push(format!("{:.1} left: {:.1} km/h, {:.1} after 20 frames from a stand", part, fast * KMH, speed_of(g) * KMH));
        right &= (fast - top * power).abs() < 1.0;
        whole(g);
    }
    c.line(right, &format!("less is left of its engine the more a car has taken: {}", said.join("; ")));
    away(g, spot, style, 300.0);
    set_driven(g, 0.0);
    for _n in 0..200 {
        quiet(g, KEY_UP);
    }
    let rolled = speed_of(g);
    away(g, spot, style, 0.0);
    set_driven(g, 0.0);
    for _n in 0..30 {
        quiet(g, KEY_UP);
    }
    c.line(rolled.abs() < 1.0 && speed_of(g).abs() < 1.0, "with its engine dead it rolls to a stand and the throttle does nothing");
    whole(g);
}

// The driven one is drawn whatever it has been through, in the richer look too, where each look has a mesh that must have been made.
fn drawn(c: &mut Check, g: &mut Game, spot: &Spot) {
    g.world.set_rich(true);
    let mut sizes = Vec::new();
    for (part, dead) in [(0.5, -1.0), (0.0, crash::BURNS + 1.0)] {
        away(g, spot, carmodel::SEDAN, 0.0);
        set_driven(g, part);
        if let Some(d) = cars_of(g).driven.as_mut() {
            d.cond.dead = dead;
        }
        wait(g, 2);
        let cars = cars_of(g);
        sizes.push(cars.driven_view(0.0, 0.0).map_or(0, |v| cars.mesh(v.mesh).colors.len()));
    }
    c.line(sizes.iter().all(|n| *n > 100), &format!("a dented car and a burnt one are drawn: {} and {} triangles", sizes[0], sizes[1]));
    g.world.set_rich(false);
    whole(g);
}

// Burning with the driver in it, the shell after, and what an axe gets of it: in the hardcore game, where nothing goes up (the arcade one: blast.rs).
fn burns(c: &mut Check, g: &mut Game, spot: &Spot) {
    let was = survival(g).mode;
    survival_mut(g).mode = HARDCORE;
    burns_out(c, g, spot);
    survival_mut(g).mode = was;
}

fn burns_out(c: &mut Check, g: &mut Game, spot: &Spot) {
    away(g, spot, carmodel::SEDAN, 0.0);
    set_driven(g, 0.0);
    revive(g);
    let health = survival(g).needs.health;
    let mut told = 0;
    let mut at = [0.0f64; 3];
    for n in 1..601 {
        frame(g, &input(0, 0));
        told += seen(g, EventKind::CarBurns);
        if n == 170 {
            at[0] = health - survival(g).needs.health;
        }
        if n == 600 {
            at[1] = health - survival(g).needs.health;
        }
    }
    c.line(told == 1 && at[0] < 0.1 && at[1] > 26.0 && at[1] < 30.0, &format!("who stays in a burning car is told once, loses nothing in three seconds ({:.1}) and {:.0} of health by ten", at[0], at[1]));
    frame(g, &input(KEY_F, 0));
    wait(g, 30);
    let out = !cars_of(g).driving();
    c.line(out, "and can get out");
    // twenty seconds after the engine died
    wait(g, 700);
    let shell = { let (px, py) = (g.ch.x, g.ch.y); cars_of(g).harmed(px, py, 1000.0).first().copied() };
    let (x, y) = shell.map_or((0.0, 0.0), |h| (h.x, h.y));
    let found = g.cars.as_ref().and_then(|c| c.in_reach(&g.world, [x, y, g.world.footing(x, y)]));
    let burnt = found.map_or(false, |(_d, i, k)| g.cars.as_ref().map_or(false, |c| c.condition_of(i, k).shell()));
    if let Some((_d, i, k)) = found {
        let yaw = g.boom.yaw;
        let cam = (g.cam.x, g.cam.y, g.cam.alt);
        if let Some(cars) = g.cars.as_mut() {
            cars.board(&mut g.world, i, k, yaw, cam);
        }
    }
    c.line(shell.map_or(false, |h| h.dead >= crash::BURNS) && burnt && !cars_of(g).driving(), "after that it is a black shell that nobody drives");
    // and what an axe gets of it, beside what it gets of a whole one
    let mut got = Vec::new();
    for round in 0..2 {
        if round == 1 {
            whole(g);
            away(g, spot, carmodel::SEDAN, 0.0);
            frame(g, &input(KEY_F, 0));
            wait(g, 30);
        }
        let car = stands(g, x, y);
        got.push(chopped(g, car));
    }
    c.line(got[0].0 == 4 && got[0].1 == 1 && got[1].0 == 8 && got[1].1 == 2, &format!("an axe gets {} scrap and {} cloth of the shell, {} and {} of a whole car", got[0].0, got[0].1, got[1].0, got[1].1));
    whole(g);
}

// The standing car at (x, y): where it is and its heading.
fn stands(g: &Game, x: f64, y: f64) -> Option<(f64, f64, f64)> {
    let mut list = Vec::new();
    g.cars.as_ref()?.standing((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, &mut list);
    list.iter().find(|c| (c.state.x - x).abs() < 0.1 && (c.state.y - y).abs() < 0.1).map(|c| (c.state.x, c.state.y, c.state.angle))
}

fn chopped(g: &mut Game, car: Option<(f64, f64, f64)>) -> (u32, u32) {
    let (x, y, angle) = match car {
        Some(c) => c,
        None => return (0, 0),
    };
    survival_mut(g).loot.ground.clear();
    arm(g, item::FIRE_AXE);
    // at its side, looking at it
    let at = world_point(&CarState::at(x, y, angle), 0.0, cardrive::HALF_WIDTH + 30.0);
    let yaw = fang::math::atan2(-((x - at.0) as f32), -((y - at.1) as f32));
    g.ch.place(at.0, at.1, yaw);
    g.boom = Boom::new(yaw);
    wait(g, 70);
    let mut broke = 0;
    for _n in 0..1200 {
        survival_mut(g).needs = Needs::new();
        frame(g, &input(0, BUTTON_LEFT));
        broke += seen(g, EventKind::Breaks);
        if broke > 0 {
            break;
        }
    }
    wait(g, 60);
    let of = |id: item::ItemId| survival(g).loot.ground.iter().filter(|t| t.stack.item == id).map(|t| t.stack.count as u32).sum::<u32>();
    (of(item::SCRAP), of(item::CLOTH))
}

// A car one got out of keeps what it has taken; so does a parked one that something ran into, until it goes home.
fn kept(c: &mut Check, g: &mut Game, spot: &Spot) {
    away(g, spot, carmodel::SEDAN, 0.0);
    set_driven(g, 0.45);
    frame(g, &input(KEY_F, 0));
    wait(g, 30);
    let (px, py) = (g.ch.x, g.ch.y);
    let left = cars_of(g).harmed(px, py, 1000.0).first().map_or(-1.0, |h| h.whole);
    frame(g, &input(KEY_F, 0));
    wait(g, 2);
    c.line((left - 0.45).abs() < 1.0e-9 && (whole_of(g) - 0.45).abs() < 1.0e-9, &format!("left and boarded again it is as it was ({:.2})", whole_of(g)));
    whole(g);
    // a parked one, run into at 40 km/h
    let mut list = Vec::new();
    let (cx, cy) = ((g.ch.x / 1000.0).floor() as i32, (g.ch.y / 1000.0).floor() as i32);
    let mut parked = None;
    let mut near = Vec::new();
    for dy in -2..3 {
        for dx in -2..3 {
            g.cars.as_ref().map(|c| c.standing(cx + dx, cy + dy, &mut list));
            for car in list.iter() {
                // broadside, with room to come at it
                let at = world_point(&car.state, 0.0, cardrive::HALF_WIDTH + cardrive::HALF_LENGTH + 6.0);
                let from = CarState::at(at.0, at.1, car.state.angle - std::f64::consts::FRAC_PI_2);
                if parked.is_none() && !cardrive::blocked(&from, &g.world, None, &mut near) {
                    parked = Some((car.state, from));
                }
            }
        }
    }
    let (theirs, from) = match parked {
        Some(p) => p,
        None => return c.line(false, "there is a parked car to run into"),
    };
    let speed = 40.0 / KMH;
    if let Some(cars) = g.cars.as_mut() {
        cars.put_driven(&g.world, from.x, from.y, from.angle, carmodel::SEDAN, 0);
    }
    if let Some(d) = cars_of(g).driven.as_mut() {
        d.state.speed = speed;
    }
    wait(g, 10);
    let mine = 1.0 - whole_of(g);
    let other = cars_of(g).harmed(theirs.x, theirs.y, 5.0).first().map_or(0.0, |h| 1.0 - h.whole);
    let their = list.iter().find(|p| (p.state.x - theirs.x).abs() < 0.1 && (p.state.y - theirs.y).abs() < 0.1).map(|p| p.style);
    g.cars.as_ref().map(|c| c.standing((theirs.x / 1000.0).floor() as i32, (theirs.y / 1000.0).floor() as i32, &mut list));
    let style = list.iter().find(|p| (p.state.x - theirs.x).abs() < 0.1 && (p.state.y - theirs.y).abs() < 0.1).map(|p| p.style).or(their).unwrap_or(0);
    c.line(mine > 0.08 && mine < 0.2 && (mine - other * crash::stout(style)).abs() < 0.005, &format!("a parked car that is run into at 40 km/h takes {:.3} (stout {}), the sedan that did it {:.3}", other, crash::stout(style), mine));
    cars_of(g).driven = None;
    let far = (theirs.x + 20000.0, theirs.y);
    if let Some(cars) = g.cars.as_mut() {
        cars.go_home(&mut g.world, 1801.0, far.0, far.1);
    }
    let back = cars_of(g).harmed(theirs.x, theirs.y, 5.0).is_empty();
    let there = stands(g, theirs.x, theirs.y).is_some();
    c.line(back && there, "half an hour later, with nobody near, it stands whole where it was parked");
    // and so does one that has burnt out there
    if let Some(cars) = g.cars.as_mut() {
        cars.set_whole(&mut g.world, theirs.x, theirs.y, 0.0, crash::BURNS + 1.0);
    }
    let shell = cars_of(g).harmed(theirs.x, theirs.y, 5.0).first().map_or(false, |h| h.whole <= 0.0 && h.dead >= crash::BURNS);
    if let Some(cars) = g.cars.as_mut() {
        cars.go_home(&mut g.world, 1801.0, far.0, far.1);
    }
    let gone = cars_of(g).harmed(theirs.x, theirs.y, 5.0).is_empty();
    c.line(shell && gone && stands(g, theirs.x, theirs.y).is_some(), "half an hour after it burnt out the shell is gone and the car stands there again");
    whole(g);
}

// Rounds harm a car that stands also before the player has driven one.
fn undriven(c: &mut Check, g: &mut Game) {
    let (x, y) = (g.ch.x + 400.0, g.ch.y);
    if let Some(cars) = g.cars.as_mut() {
        cars.put_driven(&g.world, x, y, 0.0, carmodel::SEDAN, 0);
        cars.abandon(&mut g.world);
    }
    frame(g, &input(0, 0));
    if let Some(cars) = g.cars.as_mut() {
        cars.harm_at(&mut g.world, x, y, 0.3);
    }
    let left = cars_of(g).harmed(x, y, 5.0).first().map_or(1.0, |h| h.whole);
    c.line((left - 0.7).abs() < 0.01, "a car that stands takes harm from rounds, also before the player has driven one");
    cars_of(g).start_over();
    whole(g);
}

// Rounds harm a car that stands: a pistol's by its damage.
fn shot(c: &mut Check, g: &mut Game, spot: &Spot) {
    away(g, spot, carmodel::SEDAN, 0.0);
    frame(g, &input(KEY_F, 0));
    wait(g, 30);
    let (px, py) = (g.ch.x, g.ch.y);
    let car = cars_of(g).nearest(px, py).and_then(|(x, y)| stands(g, x, y));
    let (x, y, angle) = match car {
        Some(c) => c,
        None => return c.line(false, "there is a car to shoot at"),
    };
    arm(g, item::PISTOL);
    let at = world_point(&CarState::at(x, y, angle), 0.0, cardrive::HALF_WIDTH + 90.0);
    let yaw = fang::math::atan2(-((x - at.0) as f32), -((y - at.1) as f32));
    g.ch.place(at.0, at.1, yaw);
    g.boom = Boom::new(yaw);
    wait(g, 30);
    for _n in 0..3 {
        frame(g, &input(0, BUTTON_LEFT));
        wait(g, 30);
    }
    let lost = 1.0 - cars_of(g).harmed(x, y, 5.0).first().map_or(1.0, |h| h.whole);
    c.line(lost > 0.01 && lost < 0.1, &format!("three presses of the trigger on a pistol take {:.3} of a car", lost));
    whole(g);
}

// The driver's health after stopping dead against a parked car's side.
fn driver(c: &mut Check, g: &mut Game, spot: &Spot) {
    let mut said = Vec::new();
    let mut right = true;
    for kmh in [25.0, 40.0, 52.0, 70.0, 84.0] {
        // another car across the way, on the free ground
        away(g, spot, carmodel::SEDAN, 0.0);
        let mine = cars_of(g).driven.map(|d| d.state).expect("a car");
        let across = world_point(&mine, cardrive::HALF_LENGTH + cardrive::HALF_WIDTH + 4.0, 0.0);
        if let Some(cars) = g.cars.as_mut() {
            cars.put_driven(&g.world, across.0, across.1, mine.angle + std::f64::consts::FRAC_PI_2, carmodel::SEDAN, 1);
        }
        frame(g, &input(KEY_F, 0));
        wait(g, 30);
        away(g, spot, carmodel::SEDAN, kmh / KMH);
        revive(g);
        let health = survival(g).needs.health;
        for _n in 0..10 {
            frame(g, &input(0, 0));
        }
        let lost = health - survival(g).needs.health;
        said.push(format!("{:.0} km/h: {:.1}", kmh, lost));
        right &= (lost - crash::driver(kmh)).abs() < 1.5;
        cars_of(g).driven = None;
        cars_of(g).start_over();
        wait(g, 30);
    }
    c.line(right, &format!("the driver who stops dead loses of 100 health {}", said.join(", ")));
    whole(g);
}

// A wall of blocks before a car at top speed: does it get past it?
fn past_blocks(g: &mut Game, spot: &Spot, kind: u8) -> (bool, usize) {
    away(g, spot, carmodel::SEDAN, cardrive::vehicle_spec(carmodel::SEDAN).max_speed);
    let car = cars_of(g).driven.map(|d| d.state).expect("a car");
    for k in -2..3 {
        for up in 0..if framing::is(kind) { 1 } else { 2 } {
            let at = world_point(&car, cardrive::HALF_LENGTH + 40.0, (k as f64) * building::SIDE);
            let z = g.world.footing(at.0, at.1) + (up as f64) * building::SIDE;
            // (a wall stands across its way)
            let (ux, uy) = if framing::is(kind) { (-(car.angle as f32).sin() as f64, (car.angle as f32).cos() as f64) } else { (1.0, 0.0) };
            let b = Built { kind: kind, x: at.0, y: at.1, ux: ux, uy: uy, z: z, foot: z, turn: if framing::is(kind) { 0 } else { blocks::EAST }, over: blocks::Blocks::is_over(z, g.world.footing(at.0, at.1)), left: 1.0, hid: 0 };
            g.world.blocks.add(b);
        }
    }
    let built = g.world.blocks.list.len();
    wait(g, 40);
    let along = cars_of(g).driven.map_or(0.0, |d| ((d.state.x - car.x) * (car.angle as f32).cos() as f64) + ((d.state.y - car.y) * (car.angle as f32).sin() as f64));
    let gone = built - g.world.blocks.list.len();
    g.world.blocks.clear();
    whole(g);
    (along > cardrive::HALF_LENGTH + 60.0, gone)
}

// Two walls side by side that a car meets in one step, and on the one that it breaks first a roof three tiles long: all of that comes down with
// it, so the other wall has another number by then.
fn porch(c: &mut Check, g: &mut Game, spot: &Spot) {
    away(g, spot, carmodel::SEDAN, cardrive::vehicle_spec(carmodel::SEDAN).max_speed);
    let car = cars_of(g).driven.map(|d| d.state).expect("a car");
    let (ux, uy) = (-(car.angle as f32).sin() as f64, (car.angle as f32).cos() as f64);
    let front = cardrive::HALF_LENGTH + 40.0;
    let o = world_point(&car, front, 0.0);
    let z = g.world.footing(o.0, o.1);
    let mut list: Vec<(u8, f64, f64, f64)> = Vec::new();
    for k in 0..3 {
        list.push((framing::code(framing::FLOOR, 1), front + 20.0 + 40.0 * (k as f64), -20.0, z + framing::HIGH));
    }
    list.push((framing::code(framing::WALL, 1), front, 20.0, z));
    list.push((framing::code(framing::WALL, 1), front, -20.0, z));
    for (kind, a, b, z) in list {
        let at = world_point(&car, a, b);
        let _ = g.world.blocks.add(Built { kind: kind, x: at.0, y: at.1, ux: ux, uy: uy, z: z, foot: z, turn: 0, over: blocks::Blocks::is_over(z, g.world.footing(at.0, at.1)), left: 1.0, hid: 0 });
    }
    let (built, loose) = (g.world.blocks.list.len(), g.world.unborne().len());
    wait(g, 40);
    let left = g.world.blocks.list.len();
    g.world.blocks.clear();
    whole(g);
    c.line(built == 5 && loose == 0 && left == 0, &format!("a car through two built walls at once, with a roof on one of them: of {} pieces {} are left", built, left));
}

fn bases(c: &mut Check, g: &mut Game, spot: &Spot) {
    let wood = past_blocks(g, spot, building::WOOD);
    let plate = past_blocks(g, spot, building::METAL);
    c.line(wood.0 && wood.1 >= 2 && !plate.0 && plate.1 == 0, &format!("a sedan at top speed goes through a wall of wooden cubes ({} gone, past it: {}) and not through one of plate ({} gone, past it: {})", wood.1, wood.0, plate.1, plate.0));
    // walls of a house of one's own, on the ground: one row of them
    let studs = past_blocks(g, spot, framing::code(framing::WALL, 1));
    let planks = past_blocks(g, spot, framing::code(framing::WALL, 2));
    let metal = past_blocks(g, spot, framing::code(framing::WALL, 3));
    porch(c, g, spot);
    c.line(studs.0 && studs.1 >= 1 && planks.0 && planks.1 >= 1 && !metal.0 && metal.1 == 0, &format!("and through built walls of studs ({} gone) and planks ({} gone), not through metal ({} gone, past it: {})", studs.1, planks.1, metal.1, metal.0));
}

fn zombies(c: &mut Check, g: &mut Game, spot: &Spot) {
    away(g, spot, carmodel::SEDAN, 600.0);
    let car = cars_of(g).driven.map(|d| d.state).expect("a car");
    survival_mut(g).foes.list.clear();
    for k in 0..10 {
        let at = world_point(&car, cardrive::HALF_LENGTH + 20.0 + 30.0 * ((k / 2) as f64), if k % 2 == 0 { -18.0 } else { 18.0 });
        let z = g.world.stand(at.0, at.1, g.ch.z);
        survival_mut(g).foes.spawn(foe::WALKER, at.0, at.1, z, 0.0, Mind::Idle, false);
    }
    for n in 0..90 {
        quiet(g, if n < 80 { KEY_UP } else { KEY_DOWN });
    }
    let lost = 1.0 - whole_of(g);
    c.line(lost > 0.079 && lost < 0.101, &format!("ten walkers cost the car {:.2}", lost));
    survival_mut(g).foes.list.clear();
    whole(g);
    // the last of its condition may go to a zombie: that is told like any other death of the engine
    away(g, spot, carmodel::SEDAN, 600.0);
    set_driven(g, 0.005);
    let car = cars_of(g).driven.map(|d| d.state).expect("a car");
    let at = world_point(&car, cardrive::HALF_LENGTH + 20.0, 0.0);
    let z = g.world.stand(at.0, at.1, g.ch.z);
    survival_mut(g).foes.spawn(foe::WALKER, at.0, at.1, z, 0.0, Mind::Idle, false);
    let mut told = 0;
    for _n in 0..30 {
        quiet(g, KEY_UP);
        told += seen(g, EventKind::CarDies);
    }
    c.line(told == 1 && whole_of(g) == 0.0, &format!("a walker that takes the last of it is told as the engine's death, once ({})", told));
    survival_mut(g).foes.list.clear();
    whole(g);
}

// How long a fence piece is, and so what 30 m of fence cost.
fn fences(c: &mut Check, g: &mut Game) {
    g.world.set_rich(true); // the towns have no fences without it
    wait(g, 200);
    let mut long = Vec::new();
    for slot in g.world.slots.iter() {
        for o in slot.obs.iter() {
            let o: &Obstacle = o;
            if slot.live && o.kind == KIND_FENCE && cardrive::breaks(o) {
                long.push(2.0 * o.hu);
            }
        }
    }
    let mean = long.iter().sum::<f64>() / (long.len().max(1) as f64);
    let cost = (1000.0 / mean).ceil() * crash::STREET;
    // (each piece costs crash::STREET, so what 30 m cost is how long the pieces are)
    c.line(long.len() > 20 && cost <= 0.2, &format!("30 m of fence cost {:.2} ({} fence pieces about, {:.0} units long on average)", cost, long.len(), mean));
}

// Where there is no survival, and in a shared world, no wall breaks and no car is harmed.
fn elsewhere(c: &mut Check, g: &mut Game, spot: &Spot) {
    whole(g);
    cars_of(g).shared = true;
    put(g, spot, carmodel::SEDAN, 1.0, 600.0);
    wait(g, 30);
    let shared = g.world.doors.holes.is_empty() && whole_of(g) == 1.0;
    cars_of(g).shared = false;
    whole(g);
    let mut bare = Game::with_options(6, true, true, false);
    bare.enable_cars();
    for _n in 0..60 {
        frame(&mut bare, &input(0, 0));
    }
    bare.teleport(spot.spec.lcx + spot.spec.fx * (spot.spec.front_b + 150.0), spot.spec.lcy + spot.spec.fy * (spot.spec.front_b + 150.0), 0.0);
    for _n in 0..60 {
        frame(&mut bare, &input(0, 0));
    }
    put(&mut bare, spot, carmodel::SEDAN, 1.0, 600.0);
    for _n in 0..30 {
        frame(&mut bare, &input(0, 0));
    }
    c.line(shared && bare.world.doors.holes.is_empty() && whole_of(&bare) == 1.0, "in a shared world, and in one without survival, no wall breaks and no car is harmed");
}

// What the look ahead costs: with no house near, and in the step that goes through a wall.
fn cost(c: &mut Check, g: &mut Game, spot: &Spot) {
    let car = |at: (f64, f64)| {
        let mut s = CarState::at(at.0, at.1, spot.angle);
        s.speed = 600.0;
        s
    };
    let into = CarState::at(spot.at.0, spot.at.1, spot.angle);
    let near = car(world_point(&into, -cardrive::HALF_LENGTH - 1.0, 0.0));
    let far = car(world_point(&into, -2000.0, 0.0));
    let z = walk_of(g, &spot.spec).map_or(0.0, |h| h.floor_z(0) - 18.0);
    let mut out = Vec::new();
    let mut times = [0.0f64; 2];
    for (n, at) in [far, near].iter().enumerate() {
        let start = Instant::now();
        for _k in 0..200 {
            out.clear();
            let _ = crashing::burst(&mut g.world, at, carmodel::SEDAN, z, 0.0, &Vec::new(), &mut out);
        }
        times[n] = start.elapsed().as_secs_f64() * 1000.0 / 200.0;
    }
    whole(g);
    // (the walls give way only the first time: the others look through the hole)
    c.time(times[1] < 0.1, &format!("the look ahead takes {:.4} ms away from houses and {:.4} ms at a wall", times[0], times[1]));
}

pub fn run(c: &mut Check) {
    let mut g = game();
    undriven(c, &mut g);
    table(c, &mut g);
    through(c, &mut g);
    slower(c, &mut g);
    aslant(c, &mut g);
    same(c);
    let mut g = game();
    let spot = match find(&mut g, breaking::SIDING, 260.0) {
        Some(s) => s,
        None => return c.line(false, "there is a wooden wall with a long run up to it"),
    };
    costs(c, &mut g, &spot);
    stages(c, &mut g, &spot);
    drawn(c, &mut g, &spot);
    burns(c, &mut g, &spot);
    kept(c, &mut g, &spot);
    shot(c, &mut g, &spot);
    driver(c, &mut g, &spot);
    bases(c, &mut g, &spot);
    zombies(c, &mut g, &spot);
    fences(c, &mut g);
    cost(c, &mut g, &spot);
    elsewhere(c, &mut g, &spot);
}
