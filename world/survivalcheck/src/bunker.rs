// The bunker under the mountains and the hut over it (worldlib's bunker.rs, docs/design/bunker.md), on the survival game's island: the hill over
// it is a hill like any, the trap door is floor while it is shut, E opens it, one climbs down through it and up again, not through a shut one;
// every room can be walked to from the ladder; soldiers and others wait there; and one that is after somebody comes through the open trap door,
// both ways, and not through the shut one.
//   survivalcheck bunker

use fang::host::{KEY_E, KEY_UP};
use fang::math::atan2;
use survival::senses::Mind;
use worldlib::bunker::{self, Deep};
use worldlib::character::Boom;
use worldlib::doors::DoorAt;
use worldlib::game::Game;
use worldlib::housewalk::{to_local, to_world, HouseWalk, HATCH};
use worldlib::ladders::Hold;
use worldlib::survive_foes::GROUNDED;

use crate::doors::{prompt, quiet};
use crate::foes::find;
use crate::harness::{frame, input, set_all_doors, survival, survival_mut, Check};

const CELL: f64 = 8.0;

fn bring() -> Option<(Game, Deep)> {
    let mut g = Game::with_options(6, true, true, true);
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_roads(true);
    g.world.pal.rich = true; // as it is played: rooms are lit then
    g.enable_survival();
    survival_mut(&mut g).director.on = false;
    let d = g.world.deep?;
    Some((g, d))
}

fn house(g: &Game, buried: bool) -> Option<(usize, usize, &HouseWalk)> {
    for i in 0..g.world.slots.len() {
        for (k, h) in g.world.slots[i].open.iter().enumerate() {
            if h.well.is_some() && h.buried == buried {
                return Some((i, k, h));
            }
        }
    }
    None
}

fn hatch(g: &Game) -> Option<DoorAt> {
    let (i, k, h) = house(g, false)?;
    let n = h.doors.iter().position(|d| h.cuts[d.cut].side == HATCH)?;
    Some(DoorAt { slot: i, house: k, n: n })
}

fn put(g: &mut Game, x: f64, y: f64, z: f64, to: (f64, f64)) {
    let yaw = atan2((x - to.0) as f32, (y - to.1) as f32);
    g.ch.place(x, y, yaw);
    g.ch.z = z;
    g.boom = Boom::new(yaw);
}

// The floor that can be walked to from (x, y, z), over both storeys: the places, in the bunker's own frame, and which one each was reached from.
fn reached(h: &HouseWalk, x: f64, y: f64, z: f64) -> Vec<(f64, f64, f64, usize)> {
    let (nx, ny) = (((h.a1 - h.a0) / CELL) as usize, ((h.f1 - h.f0) / CELL) as usize);
    let at = |i: usize, j: usize| (h.a0 + (i as f64 + 0.5) * CELL, h.f0 + (j as f64 + 0.5) * CELL);
    let (a, f) = to_local(&h.spec, x, y);
    let mut been = vec![[false; 2]; nx * ny];
    let mut out: Vec<(f64, f64, f64, usize)> = vec![(a, f, z, 0)];
    let mut next = 0;
    while next < out.len() {
        let (i, j, z, me) = (((out[next].0 - h.a0) / CELL) as usize, ((out[next].1 - h.f0) / CELL) as usize, out[next].2, next);
        next += 1;
        for (di, dj) in [(0i32, 1i32), (1, 0), (0, -1), (-1, 0)] {
            let (p, q) = (i as i32 + di, j as i32 + dj);
            if p < 0 || q < 0 || p >= nx as i32 || q >= ny as i32 {
                continue;
            }
            let (p, q) = (p as usize, q as usize);
            let (a, f) = at(p, q);
            let (mut x, mut y) = to_world(&h.spec, a, f);
            let (x0, y0) = (x, y);
            let s = match h.surface(x, y, z) {
                Some(s) if (s.0 - z).abs() < 24.0 => s.0,
                _ => continue,
            };
            h.push(&mut x, &mut y, 12.0, s);
            if (x - x0).abs() + (y - y0).abs() > 6.0 {
                continue;
            }
            let k = if s > h.floor_z(1) - 52.0 { 1 } else { 0 };
            if !been[q * nx + p][k] {
                been[q * nx + p][k] = true;
                out.push((a, f, s, me));
            }
        }
    }
    out
}

// The figure walks by keys from where it is to the place nearest to (x, y) of the plan on storey k. How far from it he ends, or None if he was somewhere on
// the way where the world has no floor of the bunker's under him.
fn walk_to(g: &mut Game, x: f64, y: f64, k: usize) -> Option<f64> {
    let (mut way, h) = {
        let b = house(g, true)?.2;
        let floors = reached(b, g.ch.x, g.ch.y, g.ch.z);
        let far = |p: &(f64, f64, f64, usize)| (p.0 - b.a0 - x).hypot(p.1 - b.f0 - y) + 10.0 * (p.2 - b.floor_z(k)).abs();
        let mut at = 0;
        for i in 0..floors.len() {
            if far(&floors[i]) < far(&floors[at]) {
                at = i;
            }
        }
        let mut way = Vec::new();
        while at != 0 {
            way.push((floors[at].0, floors[at].1));
            at = floors[at].3;
        }
        (way, b.spec)
    };
    let end = *way.first()?;
    for _n in 0..3000 {
        let (a, f) = to_local(&h, g.ch.x, g.ch.y);
        while way.last().map_or(false, |p| (p.0 - a).hypot(p.1 - f) < 14.0) {
            way.pop();
        }
        let p = match way.last() {
            Some(p) => to_world(&h, p.0, p.1),
            None => break,
        };
        g.boom = Boom::new(atan2((g.ch.x - p.0) as f32, (g.ch.y - p.1) as f32));
        quiet(g, KEY_UP, 1);
        let b = house(g, true)?.2;
        let floor = b.surface(g.ch.x, g.ch.y, g.ch.z)?;
        if (floor.0 - g.ch.z).abs() > 12.0 || (g.world.stand(g.ch.x, g.ch.y, g.ch.z) - floor.0).abs() > 0.01 || !g.world.under(g.cam.x, g.cam.y, g.cam.alt) {
            return None;
        }
    }
    let (a, f) = to_local(&h, g.ch.x, g.ch.y);
    Some((a - end.0).hypot(f - end.1))
}

// Holds the forward key until `done`, at most so many frames; the highest the camera was over the feet, and the largest leap of the feet.
fn climb(g: &mut Game, frames: u32, done: &dyn Fn(&Game) -> bool) -> (bool, f64, f64) {
    let (mut high, mut leap) = (-1.0e9f64, 0.0f64);
    for _n in 0..frames {
        let z = g.ch.z;
        survival_mut(g).foes.list.clear();
        frame(g, &input(KEY_UP, 0));
        leap = leap.max((g.ch.z - z).abs());
        high = high.max(g.cam.alt - g.ch.z);
        if done(g) {
            return (true, high, leap);
        }
    }
    (false, high, leap)
}

pub fn run(c: &mut Check) {
    let (mut g, d) = match bring() {
        Some(b) => b,
        None => return c.line(false, "the island has a bunker"),
    };
    let start = d.before();
    g.teleport(start.0, start.1, start.2);
    for _n in 0..60 {
        quiet(&mut g, 0, 10);
        if house(&g, true).is_some() {
            break;
        }
    }
    let (h, hut) = match (house(&g, true), house(&g, false)) {
        (Some(b), Some(h)) => (b.2.spec, h.2.spec),
        _ => return c.line(false, "the hut and the bunker have their rooms"),
    };
    let (kind, there) = (g.ch.x - start.0, g.world.footing(start.0, start.1));
    c.line(kind.abs() < 1.0 && (g.ch.z - there).abs() < 1.0, "one arrives before the hut, on the ground; it and the bunker have their rooms");

    let broken = |s: &worldlib::town::HouseSpec| (worldlib::breakwall::outer_stuff(s).is_some(), worldlib::ruins::stuff_of(s).is_some());
    c.line(broken(&hut) == (true, false) && broken(&h) == (false, false), "the hut's walls break, but it never comes down on who is below; the bunker's do not even break");

    // ---- the hill over it
    let (mut off, mut least, mut deep) = (0.0f64, 1.0e9f64, 0);
    for i in 0..41 {
        for j in 0..33 {
            let (x, y) = to_world(&h, -400.0 + 20.0 * i as f64, -320.0 + 20.0 * j as f64);
            let (a, f) = to_local(&hut, x, y);
            if (a - hut.shift).abs() < hut.w * 0.5 + 40.0 && f < hut.front_b + 90.0 && f > hut.front_b - hut.d - 40.0 {
                continue;
            }
            let ground = g.world.footing(x, y);
            off = off.max((g.world.stand(x, y, ground) - ground).abs());
            least = least.min(ground - h.top());
            deep += g.world.under(x, y, ground) as u32;
        }
    }
    c.line(off < 0.01 && deep == 0 && least > 30.0, &format!("the hill over it is stood on as any ({:.0} of earth over it at the least)", least));
    let (from, to) = (to_world(&h, -380.0, -300.0), to_world(&h, 380.0, -40.0));
    let z = g.world.footing(from.0, from.1);
    put(&mut g, from.0, from.1, z, to);
    let (_, high, _) = climb(&mut g, 200, &|_| false);
    let off = (g.ch.z - g.world.footing(g.ch.x, g.ch.y)).abs();
    let went = (g.ch.x - from.0).hypot(g.ch.y - from.1);
    c.line(off < 8.0 && went > 300.0 && high < 140.0, &format!("and walked over: {:.0} units, {:.1} off the ground, the camera {:.0} up at the most", went, off, high));

    // ---- the trap door
    let at = match hatch(&g) {
        Some(at) => at,
        None => return c.line(false, "the hut has a trap door"),
    };
    let hold: Hold = house(&g, false).unwrap().2.hold(0);
    let floor = hold.deck;
    let mid = hold.at(0.0, 7.0);
    let front = hold.at(0.0, -34.0);
    c.line(hold.shut && (g.world.stand(mid.0, mid.1, floor) - floor).abs() < 0.01 && !g.world.under(mid.0, mid.1, floor), "it is shut at first, and floor");
    let mut near = Vec::new();
    let seen = |g: &Game, near: &mut Vec<_>| g.world.sight_blocked([mid.0, mid.1, floor + 50.0], [mid.0, mid.1, hold.foot + 40.0], near).is_none();
    let blind = !seen(&g, &mut near);
    put(&mut g, front.0, front.1, floor, mid);
    quiet(&mut g, 0, 20);
    let words = prompt(&g);
    quiet(&mut g, KEY_E, 2);
    quiet(&mut g, 0, 60);
    c.line(blind && words == "Open trap door" && g.world.hatch_open() && seen(&g, &mut near), &format!("from beside it E opens it (\"{}\"), and one sees down the shaft", words));
    c.line((g.ch.z - floor).abs() < 0.5 && !g.ch.climbing, "nobody falls in by standing beside it");

    // ---- down and up
    let (down, high, leap) = climb(&mut g, 900, &|g| !g.ch.climbing && (g.ch.z - hold.foot).abs() < 1.0);
    let (a, f) = to_local(&h, g.ch.x, g.ch.y);
    quiet(&mut g, 0, 30);
    let indoors = survival(&g).player.indoors;
    c.line(down && indoors && leap < 5.0 && high < 120.0, &format!("one climbs down to the room at the foot ({:.0} {:.0}, {:.1} in a frame at the most; the camera {:.0} over the feet)", a, f, leap, high));
    // (round, and away from the ladder and back to it)
    let back = hold.at(0.0, 60.0);
    put(&mut g, back.0, back.1, hold.foot, (hold.x, hold.y));
    let half = floor - 92.0;
    let (rises, _, _) = climb(&mut g, 400, &|g| g.ch.climbing && g.ch.z > half);
    quiet(&mut g, 0, 5);
    let words = prompt(&g);
    quiet(&mut g, KEY_E, 2);
    quiet(&mut g, 0, 40);
    let shut = !g.world.hatch_open();
    let (_, _, _) = climb(&mut g, 240, &|_| false);
    let stopped = g.ch.climbing && g.ch.z < floor - 50.0;
    c.line(rises && words == "Close trap door" && shut && stopped, &format!("on the ladder E shuts it over one's head (\"{}\"), and then one gets no higher than {:.0} under it", words, floor - g.ch.z));
    quiet(&mut g, KEY_E, 2);
    quiet(&mut g, 0, 40);
    let (up, _, leap) = climb(&mut g, 600, &|g| !g.ch.climbing);
    c.line(up && g.world.hatch_open() && (g.ch.z - floor).abs() < 0.5 && leap < 5.0, &format!("E opens it again, and one comes out on the hut's floor, {:.0} off", g.ch.z - floor));

    // ---- the rooms
    set_all_doors(&mut g, true);
    let b = house(&g, true).unwrap().2;
    let floors = reached(b, back.0, back.1, hold.foot);
    let plan = bunker::plan(&h);
    let mut told = String::new();
    let mut bad = 0;
    for (k, fl) in plan.floors.iter().enumerate() {
        for r in fl.rooms.iter() {
            let mut n = 0;
            for p in floors.iter() {
                let (i, j) = ((p.0 - b.a0) / h.w * plan.cw as f64, (p.1 - b.f0) / h.d * plan.ch as f64);
                n += ((p.2 - b.floor_z(k)).abs() < 1.0 && r.rects.iter().any(|q| i > q[0] && i < q[2] && j > q[1] && j < q[3])) as u32;
            }
            told.push_str(&format!(" {}", n));
            bad += (n < 20) as u32;
        }
    }
    c.line(bad == 0, &format!("every room of both storeys can be walked to from the ladder (places in each:{})", told));

    // ---- the same on foot, into the corners, which are in other chunks than the hut, and against the walls there
    put(&mut g, back.0, back.1, hold.foot, (hold.x, hold.y));
    let mut told = String::new();
    let mut fine = true;
    for (what, x, y, k, wall) in [("the officer's", 320.0, 150.0, 1, (320.0, -200.0)), ("the map table", 40.0, 230.0, 0, (-200.0, 230.0)), ("the pumps", 740.0, 420.0, 0, (1000.0, 420.0)), ("the washroom", 740.0, 540.0, 1, (740.0, 900.0))] {
        let came = walk_to(&mut g, x, y, k);
        let c = ((g.ch.x / 1000.0).floor() as i32, (g.ch.y / 1000.0).floor() as i32);
        let to = {
            let b = house(&g, true).unwrap().2;
            to_world(&h, b.a0 + wall.0, b.f0 + wall.1)
        };
        g.boom = Boom::new(atan2((g.ch.x - to.0) as f32, (g.ch.y - to.1) as f32));
        quiet(&mut g, KEY_UP, 150);
        let b = house(&g, true).unwrap().2;
        let (a, f) = to_local(&h, g.ch.x, g.ch.y);
        let kept = a > b.a0 + 12.0 && a < b.a1 - 12.0 && f > b.f0 + 12.0 && f < b.f1 - 12.0 && (g.ch.z - b.floor_z(k)).abs() < 1.0;
        fine = fine && came.map_or(false, |d| d < 20.0) && kept;
        told.push_str(&format!("; {} {} in chunk {} {}, {}", what, came.map_or(String::from("not reached"), |d| format!("{:.0} off", d)), c.0, c.1, if kept { "kept in" } else { "through the wall" }));
    }
    c.line(fine, &format!("the figure walks there by its keys{}", told));

    // ---- what lies there
    let (mut things, mut out) = (0, 0);
    for s in survival(&g).loot.shelves.houses.iter().filter(|s| s.lot() == (h.lcx.to_bits(), h.lcy.to_bits())) {
        things += s.things.len();
        out += s.things.iter().filter(|t| !g.world.under(t.x, t.y, t.z + 1.0)).count();
    }
    c.line(things > 20 && out == 0, &format!("{} things lie in it, {} of them not in its rooms", things, out));

    // ---- who is there
    let slot = at.slot;
    let mut list = Vec::new();
    worldlib::survive_foes::plan(&g.world, g.world.slots[slot].cx, g.world.slots[slot].cy, 0.0, 0.0, false, 0, false, &mut list);
    let (mut n, mut lost) = (0, 0);
    for z in list.iter_mut().filter(|z| z.lot_x == h.lcx && z.lot_y == h.lcy) {
        n += 1;
        lost += !(worldlib::survive_foes::come_home(&g.world, z) && g.world.under(z.x, z.y, z.z + 1.0)) as u32;
    }
    c.line(n == survival::foe::IN_BUNKER.len() && lost == 0, &format!("{} wait in it, {} of them not in its rooms", n, lost));
    // whoever lives on the hill has a number of his own (a server's salts: other people each time)
    let (mut twice, mut above) = (0, 0);
    for salt in 1..401 {
        list.clear();
        worldlib::survive_foes::plan(&g.world, g.world.slots[slot].cx, g.world.slots[slot].cy, 0.0, 0.0, false, salt, false, &mut list);
        above += list.len().saturating_sub(survival::foe::IN_BUNKER.len());
        for a in 0..list.len() {
            twice += list[..a].iter().any(|z| z.id == list[a].id) as u32;
        }
    }
    c.line(above > 0 && twice == 0, &format!("of {} on the hill over it, {} have the number of one below", above, twice));

    // ---- one that is after somebody: down, up, and not through a shut one
    let desk = to_world(&h, -30.0, 230.0);
    let table = {
        let b = house(&g, true).unwrap().2;
        (to_world(&h, b.a0 + 40.0, b.f0 + 230.0), b.floor_z(0))
    };
    let ways = [("through the bunker to the map table", back, hold.foot, table.0, table.1, true), ("down to who is below", hold.at(30.0, -70.0), floor, desk, hold.foot, true), ("up to who is in the hut", back, hold.foot, hold.at(30.0, -70.0), floor, true), ("not up through the shut one", back, hold.foot, hold.at(30.0, -70.0), floor, false)];
    for (what, from, z0, who, z1, open) in ways {
        g.world.set_door(at, open);
        put(&mut g, who.0, who.1, z1, (hold.x, hold.y));
        survival_mut(&mut g).foes.list.clear();
        let id = survival_mut(&mut g).foes.spawn(survival::foe::WALKER, from.0, from.1, z0, 0.0, Mind::Hunt, true);
        let mut n = 0;
        while n < if open { 3000 } else { 1500 } {
            let s = survival_mut(&mut g);
            s.needs = survival::needs::Needs::new();
            s.foes.list.retain(|z| z.id == id);
            for z in s.foes.list.iter_mut() {
                z.hunt = 30.0;
            }
            put(&mut g, who.0, who.1, z1, (hold.x, hold.y));
            frame(&mut g, &input(0, 0));
            n += 1;
            if find(&g, id).map_or(false, |z| (z.z - z1).abs() < 2.0 && z.rung == GROUNDED && (z.x - who.0).hypot(z.y - who.1) < 90.0) {
                break;
            }
        }
        let z = find(&g, id);
        let came = z.map_or(false, |z| (z.z - z1).abs() < 2.0 && (!open || (z.x - who.0).hypot(z.y - who.1) < 90.0));
        c.line(z.is_some() && came == open, &format!("a hunter comes {} ({:.1} s, at {:.0} of {:.0})", what, n as f64 / 60.0, z.map_or(0.0, |z| z.z - z0), z1 - z0));
    }
}
