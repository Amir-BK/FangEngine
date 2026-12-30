// Houses that give way: how many pieces and blows they bear, what does not count, the warning, and a world that takes no more changes.

use fang::host::{KEY_E, KEY_THRUST, KEY_UP};
use fang::math::atan2;
use survival::breaking;
use survival::bag::{Entry, INSIDE};
use survival::building;
use survival::collapse;
use survival::craft;
use survival::foe;
use survival::item::{self, ItemId};
use survival::needs::Needs;
use survival::timber;
use survival::npc::{Level, Nature, Role};
use survival::senses::Mind;
use survival::weapon;
use worldgen::edits;
use worldlib::blocks::{self, Built};
use worldlib::keep::ROUND;
use worldlib::survive_craft::CraftProp;
use worldlib::doors::DoorAt;
use worldlib::game::Game;
use worldlib::housewalk::{to_world, HouseWalk};
use worldlib::logs::{self, Log, Off};
use worldlib::ruins;
use worldlib::survive::{Blow, EventKind};
use worldlib::survive_harm::{By, Harmed};
use worldlib::survive_loot::Ground;
use worldlib::survive_npcs::Newcomer;
use worldlib::town::{house_centre, HouseSpec};

use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

const KINDS: [(u8, &str); 3] = [(breaking::SIDING, "wooden"), (breaking::RENDER, "rendered"), (breaking::BRICK, "brick")];

// A frame with nobody about who was not put there, and a player who neither tires nor starves.
fn quiet(g: &mut Game) {
    survival_mut(g).needs = Needs::new();
    frame(g, &input(0, 0));
}

fn wait(g: &mut Game, frames: u32) {
    for _n in 0..frames {
        quiet(g);
    }
}

pub(crate) fn game() -> Game {
    let mut g = new_game();
    survival_mut(&mut g).foes.nobody = true;
    survival_mut(&mut g).newcomer = false;
    wait(&mut g, 60);
    survival_mut(&mut g).foes.list.clear();
    g
}

// The open house of this lot, and its slot and number there.
fn walk_of(g: &Game, lot: (f64, f64)) -> Option<(usize, usize)> {
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let s = &g.world.slots[i].open[k].spec;
            if g.world.slots[i].live && s.lcx == lot.0 && s.lcy == lot.1 {
                return Some((i, k));
            }
        }
    }
    None
}

pub(crate) fn walk<'a>(g: &'a Game, lot: (f64, f64)) -> Option<&'a HouseWalk> {
    walk_of(g, lot).map(|(i, k)| &g.world.slots[i].open[k])
}

// The homes with rooms round here.
pub(crate) fn homes(g: &Game) -> Vec<HouseSpec> {
    let mut out = Vec::new();
    for i in 0..g.world.slots.len() {
        for h in g.world.slots[i].open.iter() {
            if g.world.slots[i].live && h.spec.civic == 0 {
                out.push(h.spec);
            }
        }
    }
    out
}

fn stuff(s: &HouseSpec) -> Option<u8> {
    worldlib::ruins::stuff_of(s)
}

// Puts the player before the house's front, and waits for its rooms.
pub(crate) fn before(g: &mut Game, s: &HouseSpec) {
    g.teleport(s.lcx + s.fx * (s.front_b + 150.0), s.lcy + s.fy * (s.front_b + 150.0), 0.0);
    wait(g, 30);
}

// A home of this stuff that is neither the smallest nor the largest, the player before it; `storeys` 0: of any number. None if none turns up.
pub(crate) fn typical(g: &mut Game, what: u8, storeys: i32) -> Option<HouseSpec> {
    search(g, what, storeys, homes)
}

// The same among the public buildings: only those are of concrete.
pub(crate) fn public(g: &mut Game, what: u8) -> Option<HouseSpec> {
    search(g, what, 0, |g| g.world.slots.iter().filter(|s| s.live).flat_map(|s| s.open.iter()).map(|h| h.spec).filter(|s| s.civic != 0).collect())
}

fn search(g: &mut Game, what: u8, storeys: i32, list_of: fn(&Game) -> Vec<HouseSpec>) -> Option<HouseSpec> {
    let (hx, hy) = (g.ch.x, g.ch.y);
    for n in 0..30 {
        if n > 0 {
            let (dx, dy) = (((n % 5) as f64 - 2.0) * 5000.0, ((n / 5) as f64 - 2.0) * 5000.0);
            g.teleport(hx + dx, hy + dy, 0.0);
            wait(g, 60);
        }
        let mut list: Vec<HouseSpec> = list_of(g).into_iter().filter(|s| stuff(s) == Some(what) && (storeys == 0 || s.storeys == storeys)).collect();
        if list.len() > 0 {
            list.sort_by(|a, b| (a.w * a.d).partial_cmp(&(b.w * b.d)).unwrap_or(std::cmp::Ordering::Equal));
            let s = list[list.len() / 2];
            before(g, &s);
            return Some(s);
        }
    }
    None
}

// A column of the ground floor's outer walls: a blow from `p` to `q` at height `z` meets it.
#[derive(Clone, Copy)]
pub(crate) struct Column {
    pub(crate) p: (f64, f64),
    pub(crate) q: (f64, f64),
    pub(crate) z: f64,
    pub(crate) side: i32,
}

pub(crate) fn columns(g: &Game, lot: (f64, f64)) -> Vec<Column> {
    let mut out: Vec<(Column, f64)> = Vec::new();
    let h = match walk(g, lot) {
        Some(h) => h,
        None => return Vec::new(),
    };
    let floor = h.floor_z(0);
    for w in h.walls.iter() {
        if w.floor != 0 {
            continue;
        }
        let side = if w.along_i {
            if w.b.f0 <= h.f0 + 0.01 { 0 } else if w.b.f1 >= h.f1 - 0.01 { 1 } else { continue }
        } else if w.b.a0 <= h.a0 + 0.01 {
            2
        } else if w.b.a1 >= h.a1 - 0.01 {
            3
        } else {
            continue
        };
        let (u0, u1, q0, q1) = if w.along_i { (w.b.a0, w.b.a1, w.b.f0, w.b.f1) } else { (w.b.f0, w.b.f1, w.b.a0, w.b.a1) };
        let mut u = u0 + 2.0;
        while u < u1 {
            for z in [floor + 40.0, floor + 12.0] {
                let at = |v: f64| if w.along_i { to_world(&h.spec, u, v) } else { to_world(&h.spec, v, u) };
                // from outside in
                let (from, to) = if side % 2 == 0 { (q0 - 8.0, q1 + 4.0) } else { (q1 + 8.0, q0 - 4.0) };
                let (p, q) = (at(from), at(to));
                if let Some(m) = g.world.wall_met([p.0, p.1, z], [q.0, q.1, z], true) {
                    if m.cut.floor == 0 && m.cut.side == side && m.stuff != breaking::WINDOW && !out.iter().any(|c| c.0.side == side && (c.1 - m.cut.lo).abs() < 0.01) {
                        out.push((Column { p: p, q: q, z: z, side: side }, m.cut.lo));
                        break;
                    }
                }
            }
            u += 6.0;
        }
    }
    out.iter().map(|c| c.0).collect()
}

// Breaks what the line from p to q meets as a car would, if `counts` says it is what was meant. (No step passes.)
fn break_at(g: &mut Game, p: [f64; 3], q: [f64; 3], counts: &dyn Fn(i32, usize) -> bool) -> bool {
    let m = match g.world.wall_met(p, q, true) {
        Some(m) => m,
        None => return false,
    };
    if m.stuff == breaking::WINDOW || g.world.wall_gone(&m) || !counts(m.cut.side, m.cut.floor) {
        return false;
    }
    let mut s = g.survival.take();
    let gave = s.as_mut().map_or(false, |s| s.harm(&mut g.world, Harmed::Wall(m, (1.0, 0.0)), 1.0, By::Car));
    g.survival = s;
    gave
}

// Breaks the piece of that column and lets a step pass. False: there was nothing to break.
pub(crate) fn knock(g: &mut Game, c: &Column) -> bool {
    let gave = break_at(g, [c.p.0, c.p.1, c.z], [c.q.0, c.q.1, c.z], &|_side, _floor| true);
    quiet(g);
    gave
}

// The columns with the four sides taking turns.
pub(crate) fn round_about(list: &Vec<Column>) -> Vec<Column> {
    let mut by: [Vec<Column>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    for c in list.iter() {
        by[c.side as usize].push(*c);
    }
    let mut out = Vec::new();
    for n in 0..list.len() {
        for side in [0, 2, 1, 3] {
            if n < by[side].len() {
                out.push(by[side][n]);
            }
        }
    }
    out
}

fn whole_again(g: &mut Game) {
    g.world.mend_walls();
    g.world.ruins.cracks.clear();
    wait(g, 5);
}

// How many columns until it groans and until it cracks, broken in this order. (0: never)
fn bears(g: &mut Game, order: &Vec<Column>) -> (u32, u32) {
    let (mut groans, mut cracks) = (0, 0);
    let mut n = 0;
    for c in order.iter() {
        if !knock(g, c) {
            continue;
        }
        n += 1;
        if seen(g, EventKind::HouseGroans) > 0 && groans == 0 {
            groans = n;
        }
        if seen(g, EventKind::HouseCracks) > 0 {
            cracks = n;
            break;
        }
        // (so that the next is heard as well)
        wait(g, 1);
    }
    (groans, cracks)
}

fn blows(n: u32, what: u8, w: u8) -> u32 {
    n * (breaking::blows(w, what) - 1.0e-6).ceil() as u32
}

fn thresholds(c: &mut Check, g: &mut Game) {
    for (what, name) in KINDS {
        let s = match typical(g, what, 0) {
            Some(s) => s,
            None => {
                c.line(false, &format!("there is a {} home", name));
                continue;
            }
        };
        let lot = (s.lcx, s.lcy);
        let list = columns(g, lot);
        let held = walk(g, lot).map(|h| h.held(&g.world.doors)).unwrap_or([(0, 0); 4]);
        let all: u32 = held.iter().map(|h| h.1 as u32).sum();
        let order = round_about(&list);
        let (groans, cracks) = bears(g, &order);
        let said = g.world.ruins.cracks.len();
        whole_again(g);
        // under 60 % of them hold when it groans first, under 40 % (or two sides have none) when it cracks
        let ok = list.len() as u32 == all && groans > 0 && cracks > groans && said == 1 && ((all - groans) as f64) < 0.6 * all as f64 && ((all - groans + 1) as f64) >= 0.6 * all as f64;
        println!("      {} home of {:.1} x {:.1} m, {} storeys, sides of {} {} {} {} columns", name, s.w * 0.03, s.d * 0.03, s.storeys, held[0].1, held[1].1, held[2].1, held[3].1);
        c.line(ok, &format!("a {} house groans when {} of its {} columns are out and comes down at {}: {} and {} blows of a hatchet, {} and {} of a sledge", name, groans, all, cracks,
            blows(groans, what, weapon::HATCHET), blows(cracks, what, weapon::HATCHET), blows(groans, what, weapon::SLEDGE), blows(cracks, what, weapon::SLEDGE)));
    }
}

// The pieces of inner walls and upper storeys hold nothing up; two whole sides open bring it down.
fn what_counts(c: &mut Check, g: &mut Game) {
    let s = match typical(g, breaking::SIDING, 2).or_else(|| typical(g, breaking::RENDER, 2)) {
        Some(s) => s,
        None => return c.line(false, "there is a home of two storeys"),
    };
    let lot = (s.lcx, s.lcy);
    let mut targets: Vec<([f64; 3], [f64; 3])> = Vec::new();
    if let Some(h) = walk(g, lot) {
        for w in h.walls.iter() {
            let inner = w.floor == 0 && if w.along_i { w.b.f0 > h.f0 + 0.01 && w.b.f1 < h.f1 - 0.01 } else { w.b.a0 > h.a0 + 0.01 && w.b.a1 < h.a1 - 0.01 };
            if !inner && w.floor == 0 {
                continue;
            }
            let (u0, u1, q0, q1) = if w.along_i { (w.b.a0, w.b.a1, w.b.f0, w.b.f1) } else { (w.b.f0, w.b.f1, w.b.a0, w.b.a1) };
            let mut u = u0 + 3.0;
            while u < u1 {
                let at = |v: f64| if w.along_i { to_world(&h.spec, u, v) } else { to_world(&h.spec, v, u) };
                let (p, q) = (at(q0 - 2.0), at(q1 + 2.0));
                let z = h.floor_z(w.floor) + 40.0;
                targets.push(([p.0, p.1, z], [q.0, q.1, z]));
                u += 25.0;
            }
        }
    }
    let (mut inner, mut heard) = (0, 0);
    for (p, q) in targets {
        if break_at(g, p, q, &|side, floor| floor > 0 || side < 0) {
            inner += 1;
            quiet(g);
            heard += seen(g, EventKind::HouseGroans) + seen(g, EventKind::HouseCracks);
        }
    }
    c.line(inner > 8 && heard == 0 && g.world.ruins.cracks.is_empty(), &format!("{} pieces of inner walls and of the upper storey go, and the house neither groans nor cracks", inner));
    whole_again(g);

    // the two sides with the fewest columns, so that most of them still hold
    let list = columns(g, lot);
    let mut count = [0usize; 4];
    for col in list.iter() {
        count[col.side as usize] += 1;
    }
    let mut order = [0usize, 1, 2, 3];
    order.sort_by(|a, b| count[*a].cmp(&count[*b]));
    let two: Vec<Column> = list.iter().filter(|col| col.side as usize == order[0] || col.side as usize == order[1]).copied().collect();
    let mut cracked = 0;
    let mut n = 0;
    for col in two.iter() {
        n += if knock(g, col) { 1 } else { 0 };
        cracked += seen(g, EventKind::HouseCracks);
    }
    let share = 1.0 - n as f64 / list.len() as f64;
    c.line(cracked == 1 && share >= 0.4, &format!("with two whole sides open it comes down, though {:.0} % of its columns hold ({} of {} are out)", share * 100.0, n, list.len()));
    whole_again(g);
}

// The warning lasts so long, and the first groan is told once.
fn warning(c: &mut Check, g: &mut Game) {
    let s = match typical(g, breaking::SIDING, 0).or_else(|| typical(g, breaking::RENDER, 0)) {
        Some(s) => s,
        None => return c.line(false, "there is a home"),
    };
    let order = round_about(&columns(g, (s.lcx, s.lcy)));
    let (mut groans, mut firsts, mut frames) = (0, 0, 0);
    let mut cracked = false;
    for col in order.iter() {
        if !knock(g, col) {
            continue;
        }
        groans += seen(g, EventKind::HouseGroans);
        firsts += if survival(g).collapse.first.is_some() { 1 } else { 0 };
        if seen(g, EventKind::HouseCracks) > 0 {
            cracked = true;
            break;
        }
        // (a house is not heard to groan again within 2 s)
        wait(g, 130);
    }
    while cracked && frames < 600 && g.world.ruins.list.is_empty() {
        quiet(g);
        frames += 1;
    }
    let secs = frames as f64 / 60.0;
    c.line(cracked && groans > 1 && firsts == 1 && (secs - collapse::CRACKS).abs() < 0.1, &format!("it groans {} times, the first of them for the screen, and gives way {:.2} s after it cracks", groans, secs));
}

// A world with as many changes as it takes: the house stands on, and groans.
fn no_change_left(c: &mut Check, g: &mut Game) {
    let s = match typical(g, breaking::SIDING, 0).or_else(|| typical(g, breaking::RENDER, 0)) {
        Some(s) => s,
        None => return c.line(false, "there is a home"),
    };
    let mut e = edits::Edits::none();
    for i in 0..g.world.seed.len {
        e.world.push(g.world.seed.name[i] as char);
    }
    e.organic = g.world.organic;
    for n in 0..edits::MAX_EDITS {
        e.removals.push(edits::Removal { kind: edits::TREE, x: 3.0e8 + n as f64, y: 3.0e8, r: 1.0, line: 0 });
    }
    g.world.change_edits(e);
    wait(g, 60);
    before(g, &s);
    let order = round_about(&columns(g, (s.lcx, s.lcy)));
    let (mut groans, mut cracks) = (0, 0);
    for col in order.iter() {
        if knock(g, col) {
            groans += seen(g, EventKind::HouseGroans);
            cracks += seen(g, EventKind::HouseCracks);
        }
        wait(g, 130);
    }
    wait(g, 240);
    c.line(cracks == 0 && groans > 1 && g.world.ruins.list.is_empty() && walk(g, (s.lcx, s.lcy)).is_some() && !g.world.may_raze(&s), &format!("in a world that takes no more changes a house with all its {} columns out stands on and groans ({} times)", order.len(), groans));
}

// A point of the house: `u`, `v` of the way across and through its footprint (0 to 1), and `out` units before its front.
fn point(s: &HouseSpec, u: f64, v: f64, out: f64) -> (f64, f64) {
    to_world(s, s.shift + (u - 0.5) * s.w, s.front_b - (1.0 - v) * s.d + out)
}

// The player stands there with its feet at z, unhurt. `roof`: perched there, as after a jump from the air.
fn stand_at(g: &mut Game, at: (f64, f64), z: f64, roof: bool) {
    g.teleport(at.0, at.1, 0.0);
    g.ch.z = z;
    g.ch.perched = roof;
    quiet(g);
}

// The house cracks and comes down, and lies; no need is filled on the way, so that what it costs shows.
fn bring_down(g: &mut Game, s: &HouseSpec) -> bool {
    if !g.world.crack(s, 0.05) {
        return false;
    }
    for _n in 0..600 {
        frame(g, &input(0, 0));
        if g.world.ruins.list.iter().any(|r| r.spec.lcx == s.lcx && r.spec.lcy == s.lcy && r.told == ruins::LANDED) {
            return true;
        }
    }
    false
}

// The house stands again, as after `undo` in the console.
fn raise(g: &mut Game) {
    g.world.change_edits(edits::Edits::none());
    g.ch.perched = false;
    wait(g, 20);
}

// Does the figure stand on what is there now, not in it?
fn on_top(g: &Game) -> bool {
    g.world.ruins.top(g.ch.x, g.ch.y).map_or(true, |top| g.ch.z > top - 2.0)
}

// Walks towards `to` until it is out of the house's footprint. False: it does not get there.
fn walks_off(g: &mut Game, s: &HouseSpec) -> bool {
    let (dx, dy) = (g.ch.x - (s.lcx + s.fx * (s.front_b - s.d * 0.5)), g.ch.y - (s.lcy + s.fy * (s.front_b - s.d * 0.5)));
    // (by the nearest side)
    let to = worldlib::housechange::beside(s, g.ch.x, g.ch.y, 40.0);
    let (ex, ey) = if dx == 0.0 && dy == 0.0 { (s.fx, s.fy) } else { (to.0 - g.ch.x, to.1 - g.ch.y) };
    g.boom.yaw = atan2(-(ex as f32), -(ey as f32));
    for _n in 0..900 {
        survival_mut(g).needs = Needs::new();
        frame(g, &input(KEY_UP, 0));
        if !worldlib::housechange::over(s, g.ch.x, g.ch.y, 0.0) {
            return true;
        }
    }
    false
}

fn a_home(g: &mut Game, storeys: i32) -> Option<HouseSpec> {
    typical(g, breaking::SIDING, storeys).or_else(|| typical(g, breaking::RENDER, storeys)).or_else(|| typical(g, breaking::BRICK, storeys))
}

// What it costs the player to be in it, on it or by it.
fn the_player(c: &mut Check, g: &mut Game) {
    let s = match a_home(g, 2) {
        Some(s) => s,
        None => return c.line(false, "there is a home of two storeys"),
    };
    let (ground, upstairs) = match walk(g, (s.lcx, s.lcy)) {
        Some(h) => (h.floor_z(0), h.floor_z(1)),
        None => return c.line(false, "it has rooms"),
    };
    let mid = point(&s, 0.5, 0.5, 0.0);
    let places = [("in it", mid, ground, false, collapse::INSIDE), ("upstairs", mid, upstairs, false, collapse::INSIDE), ("on its roof", mid, s.top() + 80.0, true, collapse::INSIDE * 0.5),
        ("50 units before it", point(&s, 0.5, 1.0, 50.0), ground, false, collapse::BESIDE), ("70 units before it", point(&s, 0.5, 1.0, 70.0), ground, false, 0.0)];
    let mut told = String::new();
    let mut ok = true;
    for (name, at, z, roof, cost) in places {
        stand_at(g, at, z, roof);
        survival_mut(g).needs = Needs::new();
        let from = (g.ch.x, g.ch.y, g.ch.z);
        let had = survival(g).needs.health;
        let down = bring_down(g, &s);
        wait_on(g, 60);
        let lost = had - survival(g).needs.health;
        ok = ok && down && (lost - cost).abs() < 1.0 && on_top(g) && survival(g).needs.bleeding == 0 && (cost == 0.0 || survival(g).blow == Blow::House);
        told = format!("{}{}{} {:.0} (from {:.0} to {:.0} over the floor)", told, if told.is_empty() { "" } else { ", " }, name, lost, from.2 - ground, g.ch.z - ground);
        survival_mut(g).needs = Needs::new();
        raise(g);
    }
    c.line(ok, &format!("whom it falls on loses health, falls onto the rubble and pays nothing more: {}", told));

    // twelve places in it, on both floors: nobody is left below the rubble or unable to walk off it
    let (mut good, mut bad) = (0, String::new());
    for n in 0..12 {
        let (u, v) = (0.2 + 0.2 * (n % 4) as f64, 0.25 + 0.25 * (n / 4) as f64);
        stand_at(g, point(&s, u, v, 0.0), if n % 3 == 2 { upstairs } else { ground }, false);
        survival_mut(g).needs = Needs::new();
        let down = bring_down(g, &s);
        wait_on(g, 60);
        let up = on_top(g);
        let off = walks_off(g, &s);
        if down && up && off {
            good += 1;
        } else {
            bad = format!("{} (place {}: down {}, on top {}, off {})", bad, n, down, up, off);
        }
        survival_mut(g).needs = Needs::new();
        raise(g);
    }
    c.line(good == 12, &format!("from 12 places in it one stands on the rubble and walks off it: {}{}", good, bad));
}

fn wait_on(g: &mut Game, frames: u32) {
    for _n in 0..frames {
        frame(g, &input(0, 0));
    }
}

// The zombies and the people in it, and by it.
fn others(c: &mut Check, g: &mut Game) {
    let s = match a_home(g, 0) {
        Some(s) => s,
        None => return c.line(false, "there is a home"),
    };
    let floor = walk(g, (s.lcx, s.lcy)).map(|h| h.floor_z(0)).unwrap_or(s.base);
    stand_at(g, point(&s, 0.5, 1.0, 600.0), floor, false);
    let mut ids = Vec::new();
    for n in 0..11 {
        let at = point(&s, 0.2 + 0.2 * (n % 4) as f64, 0.25 + 0.25 * (n / 4) as f64, 0.0);
        let kind = if n == 10 { foe::BRUTE } else { foe::WALKER };
        ids.push(survival_mut(g).foes.spawn(kind, at.0, at.1, floor, 0.0, Mind::Idle, false));
    }
    let by = point(&s, 0.3, 1.0, 45.0);
    let z = g.world.footing(by.0, by.1);
    let near = survival_mut(g).foes.spawn(foe::WALKER, by.0, by.1, z, 0.0, Mind::Idle, false);
    let at = point(&s, 0.5, 0.5, 0.0);
    let who = Newcomer { role: Role::Fighter, nature: Nature::Friendly, level: Level::Veteran, band: 0, number: 0, at: [at.0, at.1, floor], indoors: true, yaw: 0.0, kit: false };
    let npc = match g.survival.as_mut() {
        Some(sv) => sv.npc_spawn(&g.world, who),
        None => 0,
    };
    let kills = survival(g).kills;
    let down = bring_down(g, &s);
    let sv = survival(g);
    let left = sv.foes.list.iter().filter(|z| ids.contains(&z.id)).count();
    let hurt = sv.foes.list.iter().find(|z| z.id == near).map(|z| (z.alive(), foe::def(foe::WALKER).hp - z.hp));
    let killed = sv.kills - kills;
    let man = sv.npcs.at(npc).map(|i| (sv.npcs.list[i].dead, sv.npcs.list[i].needs.health, sv.npcs.list[i].within));
    let tenth = foe::def(foe::WALKER).hp * 0.1;
    c.line(down && left == 0 && killed == 11, &format!("ten walkers and a brute in it are dead and gone: {} left, {} kills", left, killed));
    c.line(hurt.map_or(false, |h| h.0 && (h.1 - tenth).abs() < 0.001), &format!("one that stood 45 units before it loses a tenth of a walker's health: {:?}", hurt));
    c.line(man.map_or(false, |m| !m.0 && (m.1 - (100.0 - collapse::INSIDE)).abs() < 1.0 && !m.2), &format!("a person in it is hurt as the player is, and is in no house after: {:?}", man));
}

// The stacks that lie where the house stood: how many, how many of them are of each of `what`, and how many are not up on the rubble and clear of the stubs.
fn in_rubble(g: &Game, s: &HouseSpec, what: [ItemId; 2]) -> (usize, [u32; 2], usize) {
    let (mut stacks, mut units, mut low) = (0, [0, 0], 0);
    let r = match g.world.ruins.list.iter().find(|r| r.spec.lcx == s.lcx && r.spec.lcy == s.lcy) {
        Some(r) => r,
        None => return (0, units, 0),
    };
    for t in survival(g).loot.ground.iter() {
        if !worldlib::housechange::over(s, t.x, t.y, 0.0) {
            continue;
        }
        stacks += 1;
        for n in 0..2 {
            units[n] += if t.stack.item == what[n] { t.stack.count as u32 } else { 0 };
        }
        let (a, f) = worldlib::housewalk::to_local(s, t.x, t.y);
        let stub = r.stubs().iter().any(|b| a > b.a0 && a < b.a1 && f > b.f0 && f < b.f1);
        if r.top(t.x, t.y, 1.0).map_or(true, |top| (t.z - top).abs() > 1.0) || stub {
            low += 1;
        }
    }
    (stacks, units, low)
}

// Goes to each stack that lies where the house stood and presses E. Returns how many were picked up.
fn takes_all(g: &mut Game, s: &HouseSpec) -> usize {
    let lie: Vec<(u32, f64, f64, f64)> = survival(g).loot.ground.iter().filter(|t| worldlib::housechange::over(s, t.x, t.y, 0.0)).map(|t| (t.id, t.x, t.y, t.z)).collect();
    let mut taken = 0;
    for (id, x, y, z) in lie {
        g.teleport(x - 20.0, y, 0.0);
        g.ch.z = z;
        g.boom.yaw = atan2(-1.0, 0.0);
        g.ch.yaw = g.boom.yaw;
        survival_mut(g).needs = Needs::new();
        wait_on(g, 10);
        for _n in 0..4 {
            frame(g, &input(KEY_E, 0));
            wait_on(g, 20);
            if !survival(g).loot.ground.iter().any(|t| t.id == id) {
                taken += 1;
                break;
            }
            // (or a neighbour of it was nearer: the next press takes the next)
        }
    }
    taken
}

// What is left in the rubble: of what was in the house, and of what was built there.
fn what_is_left(c: &mut Check, g: &mut Game) {
    let s = match a_home(g, 0) {
        Some(s) => s,
        None => return c.line(false, "there is a home"),
    };
    let lay = point(&s, 0.5, 1.0, 300.0);
    let z = g.world.footing(lay.0, lay.1);
    stand_at(g, lay, z, false);
    wait(g, 120);
    let had = survival(g).things_in(&s).map_or(0, |t| t.len());
    let floor = walk(g, (s.lcx, s.lcy)).map(|h| h.floor_z(0)).unwrap_or(s.base);
    let what = [item::SCRAP, item::WOOD];
    let down = bring_down(g, &s);
    let (stacks, units, low) = in_rubble(g, &s, what);
    let most = (had as f64 * collapse::LOOT_LEFT).ceil() as usize;
    c.line(down && had > 0 && stacks > 0 && stacks <= most.min(16) && low == 0, &format!("of {} things in its furniture {} stacks lie in the rubble, on it and clear of the stubs ({} are not)", had, stacks, low));
    let taken = takes_all(g, &s);
    c.line(taken == stacks, &format!("standing on the rubble one takes them up with E: {} of {}", taken, stacks));
    raise(g);
    survival_mut(g).loot.ground.retain(|t| !worldlib::housechange::over(&s, t.x, t.y, 0.0));

    // the same house, with 12 metal cubes, a campfire and a blueprint in it
    wait(g, 120);
    let mid = point(&s, 0.5, 0.5, 0.0);
    for n in 0..12 {
        let p = point(&s, 0.3 + 0.1 * (n % 4) as f64, 0.35 + 0.15 * (n / 4) as f64, 0.0);
        let b = Built { kind: building::METAL, x: p.0, y: p.1, ux: s.fx, uy: s.fy, z: floor, foot: floor, turn: blocks::EAST, over: false, left: 1.0, hid: 0 };
        if !g.world.blocks.add(b) {
            println!("      cube {} finds no room", n);
        }
    }
    let cubes = g.world.blocks.list.len() as u32;
    survival_mut(g).craft.props.push(CraftProp { id: 9001, kind: craft::PROP_CAMPFIRE, x: mid.0, y: mid.1, z: floor, yaw: 0.0, age: 0.0, hp: 1.0, on: false });
    let down = bring_down(g, &s);
    let (with, more, low) = in_rubble(g, &s, what);
    let (scrap, wood) = (more[0] - units[0], more[1] - units[1]);
    // a metal cube costs 2 scrap, a campfire 3 wood and 1 cloth
    let gone = g.world.blocks.list.is_empty() && survival(g).craft.props.is_empty();
    c.line(down && gone && scrap == cubes && wood == 1 && low == 0 && with > stacks, &format!("{} metal cubes and a campfire in it are gone, and half of what they cost lies there as well: {} scrap and {} wood", cubes, scrap, wood));
    raise(g);
}

// A crate that stands in it: what is in it lies on the rubble, all of it, as when a crate is broken.
fn a_crate_in_it(c: &mut Check, g: &mut Game) {
    let s = match a_home(g, 0) {
        Some(s) => s,
        None => return c.line(false, "there is a home"),
    };
    let lay = point(&s, 0.5, 1.0, 300.0);
    let z = g.world.footing(lay.0, lay.1);
    stand_at(g, lay, z, false);
    wait(g, 120);
    let floor = walk(g, (s.lcx, s.lcy)).map(|h| h.floor_z(0)).unwrap_or(s.base);
    let mid = point(&s, 0.5, 0.5, 0.0);
    let p = CraftProp { id: 9002, kind: craft::PROP_CRATE, x: mid.0, y: mid.1, z: floor, yaw: 0.0, age: 0.0, hp: 1.0, on: false };
    let mut store = worldlib::survive_camp::store_for(&p);
    for n in 0..4 {
        store.g.cargo.push(Entry { item: item::NAILS, count: 11 + n, place: INSIDE, x: n as u8, y: 0, turned: false });
    }
    let sv = survival_mut(g);
    sv.craft.props.push(p);
    sv.camp.put(9002, store);
    let nails = |g: &Game| -> (usize, u32, usize) {
        let there: Vec<&Ground> = survival(g).loot.ground.iter().filter(|t| t.stack.item == item::NAILS && worldlib::housechange::over(&s, t.x, t.y, 0.0)).collect();
        let on_top = there.iter().filter(|t| g.world.ruins.list.iter().any(|r| r.top(t.x, t.y, 1.0).map_or(false, |top| (t.z - top).abs() < 0.5))).count();
        (there.len(), there.iter().map(|t| t.stack.count as u32).sum(), on_top)
    };
    let before = nails(g);
    let down = bring_down(g, &s);
    let after = nails(g);
    let gone = survival(g).camp.stores.is_empty() && survival(g).craft.props.is_empty();
    let ok = down && gone && after.1 >= before.1 + 11 + 12 + 13 + 14 && after.2 == after.0;
    c.line(ok, &format!("a crate with 50 nails in it is gone, and {} nails lie on the rubble in {} heaps (what is over was the house's own)", after.1 - before.1, after.0 - before.0));
    raise(g);
    survival_mut(g).loot.ground.retain(|t| !worldlib::housechange::over(&s, t.x, t.y, 0.0));
}

// A trunk that leaned on the house comes down onto its rubble, and only when the house lies.
fn a_log_on_it(c: &mut Check, g: &mut Game) {
    let s = match a_home(g, 0) {
        Some(s) => s,
        None => return c.line(false, "there is a home"),
    };
    let at = point(&s, 0.5, 1.0, 170.0);
    let z = g.world.footing(at.0, at.1);
    let high = 420.0;
    let mut l = Log { post: 0, flight: None, part: 0, first: 0, end: timber::lengths(high), snaps: 0, off: Off::none(), x: at.0, y: at.1, z: z, ux: -s.fx, uy: -s.fy, r: 12.0, cut: 8.0, high: high, crown: high * 0.55, crown_r: 60.0, rest: 0.0, takes: 0.1, age: 100.0, told: logs::LANDED, n: timber::lengths(high), gone: 0, at: 0, left: 1.0, tree: None, burnt: false };
    l.rest = g.world.stops_at(&l);
    let before = l.rest;
    g.world.logs.add(l, at.0, at.1);
    let far = point(&s, 0.5, 1.0, 700.0);
    let fz = g.world.footing(far.0, far.1);
    stand_at(g, far, fz, false);
    wait(g, 30);
    let held = g.world.logs.list[0].rest;
    let mut early = !g.world.crack(&s, 0.05);
    let mut down = false;
    for _n in 0..600 {
        frame(g, &input(0, 0));
        let lies = g.world.ruins.list.iter().any(|r| r.lies());
        down = down || lies;
        early = early || (!lies && g.world.logs.list[0].rest != held);
    }
    let l = g.world.logs.list[0];
    // how close it comes to what is under it, along the part that is over the footprint
    let mut gap = 1.0e9;
    for k in 0..41 {
        let h = l.high * k as f64 / 40.0;
        let p = l.point(h);
        if worldlib::housechange::over(&s, p[0], p[1], 0.0) {
            gap = f64::min(gap, p[2] - l.thick(h) - g.world.footing(p[0], p[1]));
        }
    }
    let ok = down && !early && held == before && l.rest > before + 0.1 && l.lies() && gap.abs() < 8.0;
    c.line(ok, &format!("a log that leaned on it waits for the house to lie and comes down onto the rubble: it leant {:.2} and lies at {:.2} radians, {:.0} units over the rubble", before, l.rest, gap));
}

// Homes that can come down, nearest first from where the player stands, no two on one lot.
fn some_homes(g: &mut Game, far: f64, n: usize) -> Vec<HouseSpec> {
    let (x, y) = (g.ch.x, g.ch.y);
    let mut out: Vec<HouseSpec> = Vec::new();
    for h in worldlib::things::house_specs_near(&mut g.world, x, y, far) {
        let s = h.0;
        if s.civic == 0 && stuff(&s).is_some() && !out.iter().any(|o| o.lcx == s.lcx && o.lcy == s.lcy) {
            out.push(s);
        }
    }
    out.sort_by(|a, b| ((a.lcx - x).powi(2) + (a.lcy - y).powi(2)).partial_cmp(&((b.lcx - x).powi(2) + (b.lcy - y).powi(2))).unwrap_or(std::cmp::Ordering::Equal));
    out.truncate(n);
    out
}

fn has_ruin(g: &Game, s: &HouseSpec) -> bool {
    g.world.ruins.list.iter().any(|r| r.spec.lcx == s.lcx && r.spec.lcy == s.lcy)
}

// What is kept by something built, a new life, and a round that begins.
fn kept_and_given_back(c: &mut Check, g: &mut Game) {
    let s = match a_home(g, 0) {
        Some(s) => s,
        None => return c.line(false, "there is a home"),
    };
    let z = g.world.footing(g.ch.x, g.ch.y);
    let others = some_homes(g, 9000.0, 60);
    // one farther off than anything built keeps
    let far = others.iter().find(|o| (o.lcx - s.lcx).powi(2) + (o.lcy - s.lcy).powi(2) > (3.0 * ROUND) * (3.0 * ROUND)).copied();
    let cube = point(&s, 0.5, 1.0, 220.0);
    let cz = g.world.footing(cube.0, cube.1);
    let b = Built { kind: building::WOOD, x: cube.0, y: cube.1, ux: s.fx, uy: s.fy, z: cz, foot: cz, turn: blocks::EAST, over: false, left: 1.0, hid: 0 };
    let built = g.world.blocks.add(b);
    let away = point(&s, 0.5, 1.0, 400.0);
    stand_at(g, away, z, false);
    let (clean, before) = (g.fingerprint(), g.world.ruins.list.len());
    let down = bring_down(g, &s);
    let marked = g.fingerprint() != clean;
    let text = g.kept();
    let lines = text.lines().filter(|l| l.starts_with("ruin ")).count();
    let mut again = game();
    let _ = again.take_kept(&text);
    wait(&mut again, 30);
    let same = again.kept() == text && has_ruin(&again, &s) && again.world.ruins.list.iter().all(|r| r.lies());
    c.line(built && before == 0 && down && marked && lines == 1 && same, &format!("a house that came down by something built is kept ({} line) and read again as it was", lines));

    let far = match far {
        Some(f) => f,
        None => return c.line(false, "there is a home far off"),
    };
    let gone = g.world.raze(&far, (g.ch.x, g.ch.y));
    let two = g.world.ruins.list.len();
    g.world.renew();
    wait(g, 30);
    let back = g.world.house_near(far.lcx, far.lcy, 900.0).is_some();
    let ok = gone && two == 2 && has_ruin(g, &s) && !has_ruin(g, &far) && back && g.world.edits.removals.iter().filter(|m| m.kind == edits::HOUSE).count() == 1;
    c.line(ok, &format!("in a new life the house far from anything built stands again, and the one by it lies as it did ({} and then {} ruins)", two, g.world.ruins.list.len()));
    // as before a round of battle royale
    g.world.raise_ruins(true);
    wait(g, 30);
    let left = g.world.edits.removals.iter().filter(|m| m.kind == edits::HOUSE).count();
    c.line(left == 0 && g.world.ruins.list.is_empty(), &format!("before a round all of them stand again ({} removals left)", left));
}

// As many ruins as a world keeps, and what comes down at all.
fn many_and_public(c: &mut Check, g: &mut Game) {
    let list = some_homes(g, 30000.0, collapse::MOST + 1);
    let mut down = 0;
    for s in list.iter() {
        down += if g.world.raze(s, (g.ch.x, g.ch.y)) { 1 } else { 0 };
    }
    c.line(down == collapse::MOST + 1 && g.world.ruins.list.len() == collapse::MOST, &format!("of {} houses razed {} leave ruins", down, g.world.ruins.list.len()));
    // the public buildings that stand somewhere about are razed; a kind of which none is there is asked of a home's spec instead
    let about = worldlib::things::house_specs_near(&mut g.world, g.ch.x, g.ch.y, 30000.0);
    let comes = [("shop", worldgen::civic::SHOP), ("barn", worldgen::civic::BARN), ("block of flats", worldgen::civic::FLATS), ("power station", worldgen::civic::POWER)];
    let (mut real, mut asked) = (Vec::new(), Vec::new());
    let mut ok = true;
    let mut spec = list[0];
    let mut can = |civic: u8| {
        spec.civic = civic;
        stuff(&spec).is_some()
    };
    for (name, civic) in comes {
        match about.iter().find(|h| h.0.civic == civic).map(|h| h.0) {
            Some(b) => {
                let razed = g.world.raze(&b, (b.lcx, b.lcy)) && g.world.ruins.list.iter().any(|r| r.spec.lcx == b.lcx && r.spec.lcy == b.lcy);
                ok = ok && stuff(&b).is_some() && razed;
                real.push(name);
            }
            None => {
                ok = ok && can(civic);
                asked.push(name);
            }
        }
    }
    let outposts = (0..worldgen::civic::LOT_KINDS).filter(|k| worldgen::civic::fixed(*k)).collect::<Vec<u8>>();
    let none = outposts.iter().all(|k| !can(*k)) && !can(worldgen::civic::LIGHTHOUSE) && !can(worldgen::civic::FREIGHTER);
    c.line(ok && none, &format!("public buildings come down ({:?} razed here; {:?} only asked of); the lighthouse, the ship and the {} kinds of outposts and airfields never do", real, asked, outposts.len()));
}

// A place to stand, clear of walls and furniture, as far back as there is one in the part of the ground floor that begins `from` across.
fn free_at_back(g: &mut Game, s: &HouseSpec, floor: f64, from: f64) -> (f64, f64) {
    let mut near = Vec::new();
    for row in 0..12 {
        for k in 0..5 {
            let at = point(s, from + 0.08 + 0.06 * k as f64, 0.1 + 0.07 * row as f64, 0.0);
            let (mut x, mut y) = at;
            g.world.collide_circle(&mut x, &mut y, 16.0, floor, &mut near);
            if (x - at.0).abs() < 0.001 && (y - at.1).abs() < 0.001 {
                return at;
            }
        }
    }
    point(s, 0.5, 0.5, 0.0)
}

// People do not stay: from the back of the largest home round here one is out and away before it gives way.
fn they_run(c: &mut Check, g: &mut Game) {
    let list = some_homes(g, 6000.0, 40);
    let s = match list.iter().max_by(|a, b| (a.w * a.d).partial_cmp(&(b.w * b.d)).unwrap_or(std::cmp::Ordering::Equal)) {
        Some(s) => *s,
        None => return c.line(false, "there is a home"),
    };
    let street = point(&s, 0.5, 1.0, 700.0);
    let z = g.world.footing(street.0, street.1);
    before(g, &s);
    stand_at(g, street, z, false);
    wait(g, 60);
    let floor = walk(g, (s.lcx, s.lcy)).map(|h| h.floor_z(0)).unwrap_or(s.base);
    let sv = survival_mut(g);
    sv.npcs.on = true;
    sv.npcs.ghost = true;
    sv.npcs.comes.on = false;
    let mut ids = Vec::new();
    // the two back corners, and one in the yard beside it
    let backs = [free_at_back(g, &s, floor, 0.0), free_at_back(g, &s, floor, 0.6)];
    let yard = point(&s, 0.5, 1.0, 60.0);
    for (number, (at, indoors)) in [(backs[0], true), (backs[1], true), (yard, false)].into_iter().enumerate() {
        let z = if indoors { floor } else { g.world.footing(at.0, at.1) };
        // (of one band, so that they do not fall out with each other where they meet)
        let who = Newcomer { role: Role::Fighter, nature: Nature::Friendly, level: Level::Veteran, band: 9, number: number as u8, at: [at.0, at.1, z], indoors: indoors, yaw: 0.0, kit: false };
        ids.push(match g.survival.as_mut() {
            Some(sv) => sv.npc_spawn(&g.world, who),
            None => 0,
        });
    }
    wait(g, 2);
    let cracks = g.world.crack(&s, collapse::CRACKS);
    let mut frames = 0;
    let mut out_at = [0u32; 3];
    while frames < 600 && g.world.ruins.list.is_empty() {
        quiet(g);
        frames += 1;
        let sv = survival(g);
        for n in 0..3 {
            if out_at[n] == 0 && sv.npcs.at(ids[n]).map_or(false, |i| {
                let p = sv.npcs.list[i].place();
                !worldlib::housechange::over(&s, p[0], p[1], 0.0)
            }) {
                out_at[n] = frames;
            }
        }
    }
    // until it lies: by then nothing that flies from it reaches them
    for _n in 0..300 {
        quiet(g);
        if g.world.ruins.list.iter().any(|r| r.told == ruins::LANDED) {
            break;
        }
    }
    let sv = survival(g);
    let mut who: Vec<(f64, f64)> = Vec::new();
    for id in ids.iter() {
        if let Some(i) = sv.npcs.at(*id) {
            let n = &sv.npcs.list[i];
            let p = n.place();
            // (how far out of its walls)
            let mut off = 0.0;
            while !worldlib::housechange::over(&s, p[0], p[1], off) && off < 1000.0 {
                off += 5.0;
            }
            who.push((n.needs.health, off));
        }
    }
    let out = out_at.iter().take(2).all(|f| *f > 0 && (*f as f64) < collapse::CRACKS * 60.0);
    let ok = cracks && out && who.len() == 3 && who.iter().all(|w| w.0 > 99.0 && w.1 >= 150.0);
    c.line(ok, &format!("from the back of a home of {:.1} x {:.1} m they are out after {:.1} and {:.1} s of its {:.0}; when it lies all three are unhurt, {:.0}, {:.0} and {:.0} units from its walls",
        s.w * 0.03, s.d * 0.03, out_at[0] as f64 / 60.0, out_at[1] as f64 / 60.0, collapse::CRACKS, who.first().map_or(0.0, |w| w.1), who.get(1).map_or(0.0, |w| w.1), who.get(2).map_or(0.0, |w| w.1)));
}

// The player's figure gets out in time from the back of a large home, through its doors as they are (E opens them): along the way that one takes.
fn the_figure_gets_out(c: &mut Check, g: &mut Game) {
    let list = some_homes(g, 6000.0, 40);
    let s = match list.iter().max_by(|a, b| (a.w * a.d).partial_cmp(&(b.w * b.d)).unwrap_or(std::cmp::Ordering::Equal)) {
        Some(s) => *s,
        None => return c.line(false, "there is a home"),
    };
    let street = point(&s, 0.5, 1.0, 700.0);
    let z = g.world.footing(street.0, street.1);
    before(g, &s);
    stand_at(g, street, z, false);
    wait(g, 60);
    let floor = walk(g, (s.lcx, s.lcy)).map(|h| h.floor_z(0)).unwrap_or(s.base);
    let mut told = String::new();
    let mut ok = true;
    for from in [0.0, 0.6] {
        let start = free_at_back(g, &s, floor, from);
        // the way: that of an NPC that runs from it, with time to spare
        crate::harness::set_all_doors(g, true);
        wait(g, 90);
        let sv = survival_mut(g);
        sv.npcs.on = true;
        sv.npcs.ghost = true;
        sv.npcs.comes.on = false;
        let who = Newcomer { role: Role::Fighter, nature: Nature::Friendly, level: Level::Veteran, band: 0, number: 0, at: [start.0, start.1, floor], indoors: true, yaw: 0.0, kit: false };
        let id = match g.survival.as_mut() {
            Some(sv) => sv.npc_spawn(&g.world, who),
            None => 0,
        };
        wait(g, 2);
        let _ = g.world.crack(&s, 60.0);
        let mut way: Vec<(f64, f64)> = Vec::new();
        for _n in 0..600 {
            quiet(g);
            let p = match survival(g).npcs.at(id) {
                Some(i) => survival(g).npcs.list[i].place(),
                None => break,
            };
            way.push((p[0], p[1]));
            if !worldlib::housechange::over(&s, p[0], p[1], 40.0) {
                break;
            }
        }
        g.world.ruins.cracks.clear();
        survival_mut(g).npcs.list.clear();
        crate::harness::set_all_doors(g, false);
        wait(g, 90);
        stand_at(g, start, floor, false);
        // (to the unit: a teleport puts one out of doors)
        (g.ch.x, g.ch.y, g.ch.z) = (start.0, start.1, floor);
        wait(g, 10);
        let cracks = g.world.crack(&s, collapse::CRACKS);
        let (mut next, mut still, mut doors, mut out_at) = (0, 0, 0, 0u32);
        let mut frames = 0;
        while frames < 600 && g.world.ruins.list.is_empty() && out_at == 0 {
            while next + 1 < way.len() && (way[next].0 - g.ch.x).powi(2) + (way[next].1 - g.ch.y).powi(2) < 30.0 * 30.0 {
                next += 1;
            }
            if let Some(to) = way.get(next) {
                g.boom.yaw = atan2(-((to.0 - g.ch.x) as f32), -((to.1 - g.ch.y) as f32));
            }
            let was = (g.ch.x, g.ch.y);
            survival_mut(g).needs = Needs::new();
            let press = if still >= 3 { KEY_E } else { 0 };
            frame(g, &input(KEY_UP | KEY_THRUST | press, 0));
            doors += seen(g, EventKind::Door);
            frames += 1;
            still = if press != 0 || (g.ch.x - was.0).abs() + (g.ch.y - was.1).abs() > 1.0 { 0 } else { still + 1 };
            if !worldlib::housechange::over(&s, g.ch.x, g.ch.y, 0.0) {
                out_at = frames;
            }
        }
        ok = ok && cracks && out_at > 0 && (out_at as f64) < collapse::CRACKS * 60.0;
        told = format!("{}{}{:.1} s ({} doors)", told, if told.is_empty() { "" } else { " and " }, out_at as f64 / 60.0, doors);
        g.world.ruins.cracks.clear();
        wait(g, 30);
    }
    c.line(ok, &format!("the player's figure gets out from the back corners of the ground floor of a home of {:.1} x {:.1} m in {} of its {:.0} s", s.w * 0.03, s.d * 0.03, told, collapse::CRACKS));
}

// A tree that falls on a house breaks its pieces, and they do not bring it down.
fn a_tree_on_it(c: &mut Check, g: &mut Game) {
    let s = match typical(g, breaking::SIDING, 1).or_else(|| typical(g, breaking::RENDER, 1)).or_else(|| a_home(g, 0)) {
        Some(s) => s,
        None => return c.line(false, "there is a home"),
    };
    let far = point(&s, 0.5, 1.0, 700.0);
    let fz = g.world.footing(far.0, far.1);
    stand_at(g, far, fz, false);
    wait(g, 30);
    let (mut groans, mut cracks, mut broke, mut trees) = (0, 0, 0, 0);
    // one after another from before it, until one has broken something
    for (u, out) in [(0.5, 170.0), (0.3, 120.0), (0.7, 220.0), (0.2, 80.0)] {
        let at = point(&s, u, 1.0, out);
        let z = g.world.footing(at.0, at.1);
        let high = 520.0;
        let mut l = Log { post: 0, flight: None, part: 0, first: 0, end: timber::lengths(high), snaps: 0, off: Off::none(), x: at.0, y: at.1, z: z, ux: -s.fx, uy: -s.fy, r: 16.0, cut: 8.0, high: high, crown: high * 0.55, crown_r: 60.0, rest: 0.0, takes: 0.5, age: 0.0, told: logs::FALLS, n: timber::lengths(high), gone: 0, at: 0, left: 1.0, tree: None, burnt: false };
        l.rest = g.world.stops_at(&l);
        g.world.logs.add(l, at.0, at.1);
        trees += 1;
        for _n in 0..150 {
            quiet(g);
            groans += seen(g, EventKind::HouseGroans);
            cracks += seen(g, EventKind::HouseCracks);
        }
        broke = g.world.doors.holes.iter().filter(|h| h.lot_x == s.lcx && h.lot_y == s.lcy && h.left <= 0.0).count();
        if broke > 0 {
            break;
        }
    }
    c.line(broke > 0 && cracks == 0 && g.world.ruins.list.is_empty() && g.world.ruins.cracks.is_empty(), &format!("{} falling tree(s) break {} pieces of its walls and it stands (it groans {} times)", trees, broke, groans));
}

// The least of the mean times of a step over ten batches of thirty, with 120 zombies where `at` is, in seconds.
fn step_time(g: &mut Game, at: (f64, f64)) -> f64 {
    let s = survival_mut(g);
    s.foes.list.clear();
    for n in 0..120 {
        let (x, y) = (at.0 + 90.0 * (n % 12) as f64 - 500.0, at.1 + 90.0 * (n / 12) as f64 - 450.0);
        let z = g.world.footing(x, y);
        let _ = survival_mut(g).foes.spawn(foe::WALKER, x, y, z, 0.0, Mind::Wander, false);
    }
    wait(g, 30);
    let mut least = 1.0e9;
    for _batch in 0..10 {
        let from = std::time::Instant::now();
        wait(g, 30);
        least = f64::min(least, from.elapsed().as_secs_f64() / 30.0);
    }
    least
}

// What is kept under a house's name goes at once when it comes down: its doors, the broken pieces of its walls, what lay in its furniture. Its name and its
// middle may be in two chunks.
fn nothing_kept(c: &mut Check, g: &mut Game) {
    let chunk = |x: f64| (x / 1000.0).floor();
    let (mut asked, mut apart, mut stay) = (0, 0, 0);
    let (px, py) = (g.ch.x, g.ch.y);
    for (n, (x, y)) in crate::harness::STREETS.iter().enumerate() {
        if asked >= 3 && apart >= 1 {
            break;
        }
        if n > 0 {
            g.teleport(px + x, py + y, 0.0);
            wait(g, 200);
        }
        let list = homes(g);
        for s in list.iter() {
            let (x, y) = house_centre(s);
            let split = chunk(x) != chunk(s.lcx) || chunk(y) != chunk(s.lcy);
            if (!split && asked - apart >= 3) || (split && apart >= 6) {
                continue;
            }
            let (i, k) = match walk_of(g, (s.lcx, s.lcy)) {
                Some(v) => v,
                None => continue,
            };
            g.world.set_door(DoorAt { slot: i, house: k, n: 0 }, true);
            let cols = columns(g, (s.lcx, s.lcy));
            if cols.is_empty() || !knock(g, &cols[0]) {
                continue;
            }
            let name = (s.lcx.floor(), s.lcy.floor());
            let kept = |g: &Game| {
                let d = &g.world.doors;
                let things = survival(g).loot.shelves.houses.iter().filter(|h| (h.hx as f64, h.hy as f64) == name).count();
                d.list.iter().filter(|r| r.lot_x == s.lcx && r.lot_y == s.lcy).count() + d.holes.iter().filter(|r| r.lot_x == s.lcx && r.lot_y == s.lcy).count() + things
            };
            let before = kept(g);
            if before < 2 || !g.world.raze(s, (g.ch.x, g.ch.y)) {
                continue;
            }
            let doors = g.world.doors.list.iter().any(|r| r.lot_x == s.lcx && r.lot_y == s.lcy) || g.world.doors.holes.iter().any(|r| r.lot_x == s.lcx && r.lot_y == s.lcy);
            quiet(g);
            stay += if doors || kept(g) > 0 { 1 } else { 0 };
            asked += 1;
            apart += if split { 1 } else { 0 };
        }
    }
    c.line(asked >= 3 && apart >= 1 && stay == 0, &format!("{} of {} houses that came down leave something under their name ({} have their name and their middle in two chunks)", stay, asked, apart));
}

fn cost(c: &mut Check, g: &mut Game) {
    let list = some_homes(g, 3000.0, 3);
    if list.len() < 3 {
        return c.line(false, "there are three homes");
    }
    let at = (list[0].lcx, list[0].lcy);
    let street = point(&list[0], 0.5, 1.0, 900.0);
    let z = g.world.footing(street.0, street.1);
    stand_at(g, street, z, false);
    wait(g, 60);
    let whole = step_time(g, at);
    let down = list.iter().filter(|s| g.world.raze(s, (g.ch.x, g.ch.y))).count();
    wait(g, 200);
    let ruins = step_time(g, at);
    c.line(down == 3, &format!("{} houses come down for that", down));
    c.time(ruins - whole < 0.0001, &format!("a step with three ruins and 120 zombies takes {:.3} ms, one with the houses standing {:.3} ms", ruins * 1000.0, whole * 1000.0));
}

pub fn run(c: &mut Check) {
    let mut g = game();
    thresholds(c, &mut g);
    let mut g = game();
    what_counts(c, &mut g);
    let mut g = game();
    warning(c, &mut g);
    let mut g = game();
    no_change_left(c, &mut g);
    let mut g = game();
    the_player(c, &mut g);
    let mut g = game();
    others(c, &mut g);
    let mut g = game();
    what_is_left(c, &mut g);
    a_crate_in_it(c, &mut g);
    let mut g = game();
    a_log_on_it(c, &mut g);
    let mut g = game();
    kept_and_given_back(c, &mut g);
    let mut g = game();
    many_and_public(c, &mut g);
    let mut g = game();
    they_run(c, &mut g);
    let mut g = game();
    the_figure_gets_out(c, &mut g);
    let mut g = game();
    a_tree_on_it(c, &mut g);
    let mut g = game();
    nothing_kept(c, &mut g);
    let mut g = game();
    cost(c, &mut g);
}
