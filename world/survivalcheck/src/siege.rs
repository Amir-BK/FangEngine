// A siege (survival::siege; worldlib's survive_foes.rs): the pure rules, a crowd round a house, what it breaks, and what a step costs.

use std::time::Instant;

use survival::breaking;
use survival::foe;
use survival::needs::Needs;
use survival::senses::Mind;
use survival::siege::{self, DOOR, HOLE, WALL, WINDOW};
use fang::host::BUTTON_LEFT;
use survival::item;
use survival::mode::{ARCADE, HARDCORE, ROYALE, ZOMBIE_ROYALE};
use survival::structure::{self, BAR, MAX_PARTS, PLATE};
use worldlib::game::Game;
use worldlib::housewalk::{to_local, to_world, Cut};
use worldlib::obstacle::{Obstacle, KIND_FENCE};
use worldlib::survive::EventKind;
use worldlib::survive_course;
use worldlib::survive_fortify::Fort;
use worldlib::town::HouseSpec;
use worldlib::world::World;

use crate::foes::{flat, spawn};
use crate::harness::{input, new_game, new_grid_game, seen, survival, survival_mut, take_in_hand, Check};

fn start() -> Game {
    let mut g = new_game();
    survival_mut(&mut g).foes.nobody = true;
    for _f in 0..240 {
        g.update(&input(0, 0));
        g.update_horde(&input(0, 0));
    }
    g
}

// What the ways in cost: a door, a barred one with a plated beam, a window with planks and plate, two pieces of siding and of render.
fn rules(c: &mut Check) {
    let way = |blows: f64, kind: u8| siege::price(0.0, blows, kind, 0);
    let wall = |stuff: u8, brute: bool| siege::wall_bears(stuff, brute).map(|b| way(2.0 * b, WALL));
    let prices = (way(6.0, DOOR), way(42.0, DOOR), way(40.0, WINDOW), wall(breaking::SIDING, false), wall(breaking::RENDER, false));
    c.line(prices == (600.0, 4200.0, 4700.0, Some(4800.0), Some(7200.0)), &format!("siege rules: a plain door costs {:.0}, barred with a plated beam {:.0}, a window with planks and plate {:.0}, through siding {:.0}, through render {:.0}", prices.0, prices.1, prices.2, prices.3.unwrap_or(0.0), prices.4.unwrap_or(0.0)));
    let brick = (wall(breaking::BRICK, false), wall(breaking::BRICK, true));
    let none = wall(breaking::CONCRETE, false).is_none() && wall(breaking::CONCRETE, true).is_none();
    c.line(brick == (None, Some(14400.0)) && none && siege::wall_bears(breaking::PLANKS, false) == Some(4.0) && siege::wall_bears(breaking::PARTITION, false) == Some(12.0), "siege rules: brick only for a brute, concrete for nobody, a fence bears 4 blows and a wall between rooms 12");
    let full = |kind: u8| siege::price(0.0, 0.0, kind, siege::room(kind));
    let one_more = |kind: u8| siege::price(0.0, 0.0, kind, siege::room(kind) + 1) - full(kind);
    let rooms = (siege::room(DOOR), siege::room(WINDOW), siege::room(HOLE), siege::room(WALL));
    c.line(rooms == (3, 1, 2, 4) && one_more(DOOR) == 400.0 && siege::price(0.0, 6.0, DOOR, 1) - way(6.0, DOOR) == 1.0, "siege rules: room for 3 at a door, 1 at a window, 2 at a hole, 4 at a wall; 400 for each who waits behind, 1 for each in the front row");
    c.line(siege::press(0) == 1.0 && (siege::press(3) - 1.45).abs() < 1.0e-9 && siege::press(9) == 2.0, "siege rules: the blows count 15 % more for each who pushes from behind, at most double");
}

// A house with rooms: where it is in the world.
#[derive(Clone, Copy)]
struct Home {
    slot: usize,
    k: usize,
}

fn walk(g: &mut Game, frames: u32) {
    for _f in 0..frames {
        g.update(&input(0, 0));
        g.update_horde(&input(0, 0));
        survival_mut(g).needs = Needs::new();
        survival_mut(g).dead = false;
    }
}

// The house with rooms whose footprint's middle is nearest (x, y), once the chunks there are loaded.
fn home(g: &mut Game, x: f64, y: f64) -> Option<Home> {
    g.teleport(x, y, 0.0);
    walk(g, 120);
    let mut near = 1.0e12;
    let mut found = None;
    for (i, slot) in g.world.slots.iter().enumerate() {
        for (k, h) in slot.open.iter().enumerate() {
            let d = flat(h.cx, h.cy, x, y);
            if d < near {
                near = d;
                found = Some(Home { slot: i, k: k });
            }
        }
    }
    found.filter(|_| near < 200.0)
}

// Puts the player on the ground floor of the house, free of its furniture, as near its middle as there is a spot.
fn stand_in(g: &mut Game, at: Home) {
    let h = &g.world.slots[at.slot].open[at.k];
    let (ma, mf, z) = ((h.a0 + h.a1) * 0.5, (h.f0 + h.f1) * 0.5, h.floor_z(0));
    let mut best = (1.0e12, ma, mf);
    for a in 1..16 {
        for f in 1..16 {
            let (ua, uf) = (h.a0 + (h.a1 - h.a0) * (a as f64) / 16.0, h.f0 + (h.f1 - h.f0) * (f as f64) / 16.0);
            let (x, y) = to_world(&h.spec, ua, uf);
            let (mut x1, mut y1) = (x, y);
            let d = flat(ua, uf, ma, mf);
            if d < best.0 && !g.world.push_houses(&mut x1, &mut y1, 20.0, z) && (g.world.stand(x, y, z) - z).abs() < 1.0 {
                best = (d, ua, uf);
            }
        }
    }
    let (x, y) = to_world(&h.spec, best.1, best.2);
    g.ch.place(x, y, 0.0);
    g.ch.z = z;
    survival_mut(g).foes.list.clear();
}

// A spot at `far` from (cx, cy), at angle `a` or the next one on where no house stands.
fn around((cx, cy): (f64, f64), world: &World, a: f32, far: f64) -> (f32, f64, f64) {
    let mut a = a;
    for _n in 0..40 {
        let (x, y) = (cx + (fang::math::cos(a) as f64) * far, cy + (fang::math::sin(a) as f64) * far);
        let taken = world.slots.iter().flat_map(|s| s.open.iter()).any(|h| {
            let (u, v) = to_local(&h.spec, x, y);
            u > h.a0 - 30.0 && u < h.a1 + 30.0 && v > h.f0 - 30.0 && v < h.f1 + 30.0
        });
        if !taken {
            return (a, x, y);
        }
        a += 0.1;
    }
    (a, cx + far, cy)
}

// `count` walkers that hunt the player, round the house at `far` from its middle.
fn ring(g: &mut Game, at: Home, count: u32, far: f64) {
    let (cx, cy) = (g.world.slots[at.slot].open[at.k].cx, g.world.slots[at.slot].open[at.k].cy);
    for n in 0..count {
        let (a, x, y) = around((cx, cy), &g.world, 6.283185 * (n as f32) / (count as f32) + 0.3, far);
        spawn(g, x, y, a, Mind::Hunt, true);
    }
}

// Every door of the house whole and shut again: for what is watched longer than a door lasts.
fn mend_doors(g: &mut Game, at: Home) {
    let full = g.world.doors.full;
    for d in g.world.slots[at.slot].open[at.k].doors.iter_mut() {
        d.hp = full;
        d.open = false;
    }
}

// The outer doors and the windows of the house shut for good: an iron plate over each window, and doors that no blow tells on.
fn shut_for_good(g: &mut Game, at: Home) {
    let h = &g.world.slots[at.slot].open[at.k];
    let (spec, windows): (HouseSpec, Vec<Cut>) = (h.spec, h.cuts.iter().filter(|q| !q.door && q.side >= 0 && q.floor == 0).copied().collect());
    for q in windows.iter() {
        fort(g, &spec, q, PLATE, 1, 1.0e6);
    }
    let h = &mut g.world.slots[at.slot].open[at.k];
    for d in h.doors.iter_mut().filter(|d| h.cuts[d.cut].side >= 0) {
        d.hp = 1.0e6;
        d.open = false;
    }
}

// A piece on the outer face of an opening, put straight into the book.
fn fort(g: &mut Game, spec: &HouseSpec, q: &Cut, kind: u8, stages: u8, hp: f64) {
    let low = q.side == 0 || q.side == 2;
    let (u, v) = ((q.lo + q.hi) * 0.5, if low { q.t0 } else { q.t1 });
    let at = if q.along_i { to_world(spec, u, v) } else { to_world(spec, v, u) };
    g.world.add_fort(Fort { id: 0, lot_x: spec.lcx, lot_y: spec.lcy, kind: kind, cut: *q, low: low, stage: stages, hp: hp, whole: hp, planned: false, filled: [0; MAX_PARTS], progress: 0.0, on: kind == BAR, x: at.0, y: at.1, z: (q.z0 + q.z1) * 0.5 });
}

// Is there a way through one of its walls, and does somebody stand in it?
fn holed(g: &Game, at: Home) -> (bool, bool) {
    let h = &g.world.slots[at.slot].open[at.k];
    let inside = survival(g).foes.list.iter().any(|z| z.alive() && h.indoors(z.x, z.y, z.z + 30.0));
    (!h.ways.is_empty(), inside)
}

// A house of the default island, at so far from the start, with its doors and windows shut for good and somebody in it.
fn kept(off: (f64, f64)) -> Option<(Game, Home)> {
    let mut g = start();
    let (sx, sy) = (g.ch.x, g.ch.y);
    let at = home(&mut g, sx + off.0, sy + off.1)?;
    stand_in(&mut g, at);
    shut_for_good(&mut g, at);
    Some((g, at))
}

// How long `count` zombies of a kind take to make a way through a wall, and to be in, within `seconds`. They come from all round (`arc` a whole
// turn) or from one side.
fn through(g: &mut Game, at: Home, count: u32, kind: foe::FoeKind, arc: f32, seconds: u32) -> (Option<f64>, Option<f64>) {
    let (cx, cy) = (g.world.slots[at.slot].open[at.k].cx, g.world.slots[at.slot].open[at.k].cy);
    for n in 0..count {
        let (a, x, y) = around((cx, cy), &g.world, arc * (n as f32) / (count as f32) + 0.3, 520.0);
        let z = g.world.footing(x, y);
        survival_mut(g).foes.spawn(kind, x, y, z, a, Mind::Hunt, true);
    }
    let (mut way, mut inside) = (None, None);
    for f in 0..seconds * 60 {
        walk(g, 1);
        let (w, i) = holed(g, at);
        if w && way.is_none() {
            way = Some(f as f64 / 60.0);
        }
        if i && inside.is_none() {
            inside = Some(f as f64 / 60.0);
            break;
        }
    }
    (way, inside)
}

fn when(t: Option<f64>) -> String {
    match t {
        Some(t) => format!("after {:.0} s", t),
        None => "never".to_string(),
    }
}

// Houses of the default island with rooms, from the start: of wood with six windows, rendered, of brick, and a public one of concrete.
const WOODEN: (f64, f64) = (487.0, -1658.0);
const RENDERED: (f64, f64) = (-569.0, -1791.0);
const BRICK: (f64, f64) = (439.0, 695.0);
const CONCRETE: (f64, f64) = (-559.0, -527.0);

fn walls(c: &mut Check) {
    let cases = [("a wooden house", WOODEN, 4, 0.6, "from one side", 45.0), ("a wooden house", WOODEN, 4, 6.283185, "from all round", 135.0), ("a wooden house", WOODEN, 12, 6.283185, "from all round", 60.0), ("a rendered one", RENDERED, 4, 0.6, "from one side", 70.0)];
    for (name, off, count, arc, from, most) in cases {
        let (way, inside) = kept(off).map_or((None, None), |(mut g, at)| through(&mut g, at, count, foe::WALKER, arc, 140));
        let ok = way.map_or(false, |t| t > 15.0 && t < most) && inside.is_some();
        c.line(ok, &format!("siege: {} with its doors and windows shut for good: {} walkers {} are through the wall {} and in {}", name, count, from, when(way), when(inside)));
    }
    if let Some((mut g, at)) = kept(BRICK) {
        let (way, inside) = through(&mut g, at, 4, foe::WALKER, 0.6, 150);
        let pieces = g.world.doors.holes.len();
        c.line(way.is_none() && inside.is_none() && pieces == 0, &format!("siege: a brick house: four walkers make a way through it {}, and have struck {} pieces of its walls", when(way), pieces));
    } else {
        c.line(false, "siege: there is a brick house");
    }
    if let Some((mut g, at)) = kept(BRICK) {
        let (way, inside) = through(&mut g, at, 1, foe::BRUTE, 0.6, 150);
        let ok = way.map_or(false, |t| t >= 60.0 && t <= 120.0);
        c.line(ok, &format!("siege: a brick house: a brute is through the wall {} and in {}", when(way), when(inside)));
    }
    if let Some((mut g, at)) = kept(CONCRETE) {
        let (way, _inside) = through(&mut g, at, 4, foe::BRUTE, 6.283185, 100);
        c.line(way.is_none() && g.world.doors.holes.is_empty(), &format!("siege: a house of concrete: four brutes make a way through it {}", when(way)));
    } else {
        c.line(false, "siege: there is a house of concrete");
    }
}

// A house of siding one length of whose wall has behind it a corner from which there is no way on: where that is from the start, which face, and
// how far along it.
const CUPBOARD: (f64, f64) = (-473.0, 7101.0);
const CUPBOARD_SIDE: u8 = 3;
const CUPBOARD_AT: f64 = 452.0;

fn cupboard(c: &mut Check) {
    let (mut g, at) = match kept(CUPBOARD) {
        Some(v) => v,
        None => return c.line(false, "siege: there is the house with a corner that leads nowhere"),
    };
    // they stand before that length, nearer to it than to any other
    for n in 0..6 {
        let h = &g.world.slots[at.slot].open[at.k];
        let (x, y) = to_world(&h.spec, h.a1 + 120.0 + 40.0 * ((n / 3) as f64), CUPBOARD_AT + 40.0 * ((n % 3) as f64 - 1.0));
        spawn(&mut g, x, y, 0.0, Mind::Hunt, true);
    }
    walk(&mut g, 5400);
    let there = g.world.doors.holes.iter().filter(|w| w.cut.side == CUPBOARD_SIDE as i32 && w.cut.lo - 20.0 < CUPBOARD_AT && w.cut.hi + 20.0 > CUPBOARD_AT).count();
    let elsewhere = g.world.doors.holes.len() - there;
    c.line(there == 0 && elsewhere > 0, &format!("siege: nobody breaks into a room from which there is no way on: {} pieces of the wall before it struck, {} of other walls", there, elsewhere));
}

// The ways in that are chosen now: each with how many chose it.
fn places(g: &Game) -> Vec<(u8, u8, i64, u32)> {
    let mut out: Vec<(u8, u8, i64, u32)> = Vec::new();
    for z in survival(g).foes.list.iter() {
        if !z.alive() || z.siege.way == siege::NONE {
            continue;
        }
        let at = z.siege.at.round() as i64;
        match out.iter_mut().find(|p| p.0 == z.siege.way && p.1 == z.siege.side && p.2 == at) {
            Some(p) => p.3 += 1,
            None => out.push((z.siege.way, z.siege.side, at, 1)),
        }
    }
    out
}

// The house of the grid town with two doors and six windows, rendered, one storey.
const TWO_DOORS: (f64, f64) = (-954.0, -2309.0);

fn grid() -> Option<(Game, Home)> {
    let mut g = new_grid_game();
    survival_mut(&mut g).foes.nobody = true;
    let (sx, sy) = (g.ch.x, g.ch.y);
    let at = home(&mut g, sx + TWO_DOORS.0, sy + TWO_DOORS.1)?;
    stand_in(&mut g, at);
    Some((g, at))
}

// The front door of the house: which of its doors.
fn front(g: &Game, at: Home) -> usize {
    let h = &g.world.slots[at.slot].open[at.k];
    h.doors.iter().position(|d| h.cuts[d.cut].front && h.cuts[d.cut].side >= 0).unwrap_or(0)
}

fn spread(c: &mut Check, barred: bool) {
    let (mut g, at) = match grid() {
        Some(v) => v,
        None => return c.line(false, "siege: the grid town has its house with two doors"),
    };
    if barred {
        let h = &g.world.slots[at.slot].open[at.k];
        let (spec, cut) = (h.spec, h.cuts[h.doors[front(&g, at)].cut]);
        fort(&mut g, &spec, &cut, BAR, 2, structure::strength(BAR, 2));
    }
    ring(&mut g, at, 12, 520.0);
    let mut was: Vec<(u32, u8, u8, i64)> = Vec::new();
    let mut changes = 0;
    let mut zombie_frames = 0u32;
    let mut held = 0;
    for f in 0..3600 {
        walk(&mut g, 1);
        mend_doors(&mut g, at);
        for f in g.world.doors.forts.iter_mut() {
            f.hp = f.whole;
        }
        for z in survival(&g).foes.list.iter() {
            if z.siege.way == siege::NONE {
                continue;
            }
            zombie_frames += 1;
            let now = (z.siege.way, z.siege.side, z.siege.at.round() as i64);
            match was.iter_mut().find(|w| w.0 == z.id) {
                Some(w) => {
                    changes += ((w.1, w.2, w.3) != now) as u32;
                    w.1 = now.0;
                    w.2 = now.1;
                    w.3 = now.2;
                }
                None => was.push((z.id, now.0, now.1, now.2)),
            }
        }
        if f == 899 {
            let p = places(&g);
            held = p.len();
            println!("      twelve after 15 s: {:?} (way, face, along, how many); {} indoors", p, 12 - p.iter().map(|p| p.3).sum::<u32>());
        }
        if f % 600 == 599 {
            println!("      {} s: {:?}, {} changes", (f + 1) / 60, places(&g), changes);
        }
    }
    let rate = changes as f64 / (zombie_frames.max(1) as f64 / 3600.0);
    let how = if barred { "the front door barred" } else { "all shut" };
    c.line(held >= 3 && held <= 5 && rate < 0.1, &format!("siege: twelve walkers against a house with two doors and six windows, {}, are at {} places after 15 s; one changes its place {:.3} times a minute", how, held, rate));
}

// What `count` walkers that have only one door to go for take from it in 10 s, once they are all there.
fn at_one_door(count: u32) -> Option<f64> {
    let (mut g, at) = kept(BRICK)?;
    let n = front(&g, at);
    g.world.slots[at.slot].open[at.k].doors[n].hp = 200.0;
    ring(&mut g, at, count, 520.0);
    walk(&mut g, 1200);
    let before = g.world.slots[at.slot].open[at.k].doors[n].hp;
    walk(&mut g, 600);
    Some(before - g.world.slots[at.slot].open[at.k].doors[n].hp)
}

fn press(c: &mut Check) {
    let (few, many) = (at_one_door(3).unwrap_or(0.0), at_one_door(12).unwrap_or(0.0));
    let times = many / few.max(1.0e-6);
    c.line(times > 1.7 && times < 2.4, &format!("siege: at one door three walkers take {:.1} blows from it in 10 s, twelve take {:.1}: {:.2} times as much", few, many, times));
}

// One of two doors gives way with twelve walkers at the house.
fn breach(c: &mut Check) {
    let (mut g, at) = match grid() {
        Some(v) => v,
        None => return c.line(false, "siege: the grid town has its house with two doors"),
    };
    shut_for_good(&mut g, at);
    // (doors that take less than the walls, so that it is the doors they go for)
    for d in g.world.slots[at.slot].open[at.k].doors.iter_mut() {
        d.hp = 40.0;
    }
    ring(&mut g, at, 12, 520.0);
    let ids: Vec<u32> = survival(&g).foes.list.iter().map(|z| z.id).collect();
    walk(&mut g, 900);
    // the door at which most are
    let at_door = |g: &Game, n: usize| {
        let h = &g.world.slots[at.slot].open[at.k];
        let q = h.cuts[h.doors[n].cut];
        survival(g).foes.list.iter().filter(|z| z.siege.way == DOOR && z.siege.side as i32 == q.side && (z.siege.at - (q.lo + q.hi) * 0.5).abs() < 8.0).count()
    };
    let doors = g.world.slots[at.slot].open[at.k].doors.len();
    let n = (0..doors).max_by_key(|&n| at_door(&g, n)).unwrap_or(0);
    let before = at_door(&g, n);
    g.world.slots[at.slot].open[at.k].doors[n].hp = 1.0;
    let mut gave = 0;
    while g.world.slots[at.slot].open[at.k].doors[n].hp > 0.0 && gave < 600 {
        walk(&mut g, 1);
        gave += 1;
    }
    walk(&mut g, 180);
    // who is in the house, and who is outside still and bound for that door
    let count = |g: &Game| {
        let h = &g.world.slots[at.slot].open[at.k];
        let q = h.cuts[h.doors[n].cut];
        let (mut inside, mut bound) = (0, 0);
        // (only the twelve: who lives hereabouts may have turned up)
        for z in survival(g).foes.list.iter().filter(|z| ids.contains(&z.id)) {
            if h.indoors(z.x, z.y, z.z + 30.0) {
                inside += 1;
            } else if z.siege.way == DOOR && z.siege.side as i32 == q.side && (z.siege.at - (q.lo + q.hi) * 0.5).abs() < 8.0 {
                bound += 1;
            }
        }
        (inside, bound)
    };
    let (soon, bound) = count(&g);
    walk(&mut g, 420);
    let later = count(&g).0;
    c.line(gave < 600 && soon + bound == 12 && later >= 6, &format!("siege: a door gives way with {} of twelve at it: 3 s later {} are in and the other {} are bound for it; 10 s later {} are in", before, soon, bound, later));
}

// Two houses side by side: the walls and doors of the one that nobody is in are let be.
fn neighbours(c: &mut Check) {
    let (mut g, at) = match kept(WOODEN) {
        Some(v) => v,
        None => return c.line(false, "siege: there is a wooden house"),
    };
    let lot = |g: &Game| (g.world.slots[at.slot].open[at.k].spec.lcx, g.world.slots[at.slot].open[at.k].spec.lcy);
    let (lx, ly) = lot(&g);
    let (cx, cy) = (g.world.slots[at.slot].open[at.k].cx, g.world.slots[at.slot].open[at.k].cy);
    // they come from beyond the house next door
    for n in 0..8 {
        let (a, x, y) = around((cx, cy), &g.world, -0.4 + 0.1 * (n as f32), 1000.0);
        spawn(&mut g, x, y, a, Mind::Hunt, true);
    }
    let mut other = 0;
    for _f in 0..3600 {
        walk(&mut g, 1);
        other += survival(&g).foes.list.iter().filter(|z| z.siege.way != siege::NONE && !z.siege.same_house(lx, ly)).count();
    }
    let (mine, theirs) = (g.world.doors.holes.iter().filter(|w| w.lot_x == lx && w.lot_y == ly).count(), g.world.doors.holes.iter().filter(|w| w.lot_x != lx || w.lot_y != ly).count());
    c.line(other == 0 && mine > 0 && theirs == 0, &format!("siege: two houses side by side: {} pieces struck of the walls of the one with somebody in it, {} of the other's", mine, theirs));
}

// Who was in the house is out behind it.
fn out_the_back(c: &mut Check) {
    let (mut g, at) = match grid() {
        Some(v) => v,
        None => return c.line(false, "siege: the grid town has its house with two doors"),
    };
    shut_for_good(&mut g, at);
    ring(&mut g, at, 8, 520.0);
    walk(&mut g, 600);
    let held = survival(&g).foes.list.iter().filter(|z| z.siege.way != siege::NONE).count();
    let h = &g.world.slots[at.slot].open[at.k];
    let cut = h.cuts[h.doors[front(&g, at)].cut];
    // (the face opposite the front door's)
    let (ma, mf) = ((h.a0 + h.a1) * 0.5, (h.f0 + h.f1) * 0.5);
    let (u, v) = match cut.side {
        0 => (ma, h.f1 + 160.0),
        1 => (ma, h.f0 - 160.0),
        2 => (h.a1 + 160.0, mf),
        _ => (h.a0 - 160.0, mf),
    };
    let (x, y) = to_world(&h.spec, u, v);
    g.ch.place(x, y, 0.0);
    g.ch.z = g.world.footing(x, y);
    walk(&mut g, 900);
    let holding = survival(&g).foes.list.iter().filter(|z| z.siege.way != siege::NONE).count();
    let by = survival(&g).foes.list.iter().filter(|z| flat(z.x, z.y, x, y) < 100.0).count();
    c.line(held >= 6 && holding == 0 && by >= 6, &format!("siege: {} of eight are at ways into the house; 15 s after its man is out behind it {} still are, and {} stand by him", held, holding, by));
}

// Who beats on a door calls who stands about.
fn called(c: &mut Check) {
    let (mut g, at) = match kept(BRICK) {
        Some(v) => v,
        None => return c.line(false, "siege: there is a brick house"),
    };
    let h = &g.world.slots[at.slot].open[at.k];
    let q = h.cuts[h.doors[front(&g, at)].cut];
    let mid = (q.lo + q.hi) * 0.5;
    let (u, v) = if q.along_i { (mid, if q.side == 0 { q.t0 } else { q.t1 }) } else { (if q.side == 2 { q.t0 } else { q.t1 }, mid) };
    let door = to_world(&h.spec, u, v);
    let out = flat(door.0, door.1, h.cx, h.cy).max(1.0);
    let way = (((door.0 - h.cx) / out) as f32, ((door.1 - h.cy) / out) as f32);
    let ang = fang::math::atan2(way.1, way.0);
    let (a, x, y) = around(door, &g.world, ang, 160.0);
    spawn(&mut g, x, y, a, Mind::Hunt, true);
    let mut ids = [0u32; 2];
    for (n, far) in [(0, 500.0), (1, 760.0)] {
        let (_a, x, y) = around(door, &g.world, ang + 0.2, far);
        let z = g.world.footing(x, y);
        ids[n] = survival_mut(&mut g).foes.spawn(foe::WALKER, x, y, z, 0.0, Mind::Idle, false);
    }
    let mut near = [1.0e9f64; 2];
    let mut roused = [None; 2];
    for f in 0..1500 {
        walk(&mut g, 1);
        for z in survival(&g).foes.list.iter() {
            if let Some(n) = ids.iter().position(|&id| id == z.id) {
                near[n] = near[n].min(flat(z.x, z.y, door.0, door.1));
                if roused[n].is_none() && z.mind != Mind::Idle && z.mind != Mind::Wander {
                    roused[n] = Some(f as f64 / 60.0);
                }
            }
        }
    }
    c.line(roused[0].is_some() && near[0] < 250.0 && roused[1].is_none(), &format!("siege: a walker beats on a door: one that stood 500 units off is roused {} and comes to {:.0} units; one 760 units off {}", when(roused[0]), near[0], if roused[1].is_none() { "hears nothing" } else { "is roused too" }));
}

// Hardcore: whoever they were after is gone, and it is quiet.
fn goes_away(c: &mut Check) {
    let mut g = Game::with_options(6, true, true, false);
    g.mode = HARDCORE;
    g.enable_survival();
    survival_mut(&mut g).director.on = false;
    survival_mut(&mut g).foes.nobody = true;
    walk(&mut g, 240);
    let (sx, sy) = (g.ch.x, g.ch.y);
    let at = match home(&mut g, sx + WOODEN.0, sy + WOODEN.1) {
        Some(at) => at,
        None => return c.line(false, "siege: there is a wooden house"),
    };
    stand_in(&mut g, at);
    shut_for_good(&mut g, at);
    let (cx, cy) = (g.world.slots[at.slot].open[at.k].cx, g.world.slots[at.slot].open[at.k].cy);
    for n in 0..8 {
        let (a, x, y) = around((cx, cy), &g.world, 0.8 * (n as f32), 420.0);
        spawn(&mut g, x, y, a, Mind::Hunt, false);
    }
    walk(&mut g, 600);
    let held = survival(&g).foes.list.iter().filter(|z| z.siege.way != siege::NONE).count();
    g.teleport(cx + 3000.0, cy, 0.0);
    walk(&mut g, 2400);
    let after = survival(&g).foes.list.iter().filter(|z| z.mind == Mind::Chase || z.mind == Mind::Hunt || z.siege.way != siege::NONE).count();
    c.line(held >= 6 && after == 0, &format!("siege: hardcore: {} of eight are at ways into the house; 40 s after its man is gone {} are still after him", held, after));
}

// The same played twice.
fn twice(c: &mut Check) {
    let run = || {
        kept(WOODEN).map(|(mut g, at)| {
            ring(&mut g, at, 12, 520.0);
            walk(&mut g, 2700);
            (g.fingerprint(), g.world.doors.holes.len())
        })
    };
    let (a, b) = (run(), run());
    c.line(a.is_some() && a.map(|v| v.1 > 0).unwrap_or(false) && a.map(|v| v.0) == b.map(|v| v.0), "siege: twelve walkers through a wooden wall, played twice, leave the same fingerprint");
}

// The middle of a run of fence (or hedge) at least 240 long to either side, with nothing else about the spots before and behind it: where it is
// and which way it runs.
fn long_run(g: &Game, hedge: bool) -> Option<(f64, f64, f64, f64)> {
    let mut all = Vec::new();
    for s in g.world.slots.iter().filter(|s| s.live) {
        all.extend(s.obs.iter().copied());
    }
    let fence = |o: &Obstacle| o.kind == KIND_FENCE && worldlib::carbox::breaks(o) && worldlib::hedge::is_hedge(o) == hedge && o.hu > 30.0;
    for o in all.iter().filter(|o| fence(o)) {
        let mut covered = 0;
        let mut free = true;
        for t in all.iter() {
            let (dx, dy) = (t.x - o.x, t.y - o.y);
            let (along, across) = (dx * o.ux + dy * o.uy, -dx * o.uy + dy * o.ux);
            if fence(t) && across.abs() < 3.0 && (t.ux * o.ux + t.uy * o.uy).abs() > 0.999 && along.abs() < 260.0 {
                covered += (2.0 * t.hu) as i32;
            } else if along.abs() < 90.0 + t.hu.max(t.hv) && across.abs() < 130.0 + t.hu.max(t.hv) {
                free = false;
                break;
            }
        }
        if free && covered >= 470 && (g.world.footing(o.x - o.uy * 150.0, o.y + o.ux * 150.0) - g.world.footing(o.x + o.uy * 150.0, o.y - o.ux * 150.0)).abs() < 30.0 {
            return Some((o.x, o.y, o.ux, o.uy));
        }
    }
    None
}

// Three walkers before a garden fence, or a hedge, and the player behind it: they try to get round it, then they are through.
fn fences(c: &mut Check, hedge: bool) {
    let what = if hedge { "hedge" } else { "fence" };
    let mut g = new_game();
    g.world.set_rich(true); // the towns have no fences without it
    survival_mut(&mut g).foes.nobody = true;
    walk(&mut g, 240);
    let (x, y, ux, uy) = match long_run(&g, hedge) {
        Some(v) => v,
        None => return c.line(false, &format!("siege: there is a long run of {}", what)),
    };
    g.ch.place(x - uy * 110.0, y + ux * 110.0, 0.0);
    survival_mut(&mut g).foes.list.clear();
    for n in 0..3 {
        let along = 40.0 * (n as f64 - 1.0);
        spawn(&mut g, x + uy * 100.0 + ux * along, y - ux * 100.0 + uy * along, 0.0, Mind::Hunt, false);
    }
    let before = g.world.changes_left();
    let (mut down, mut there) = (None, None);
    for f in 0..40 * 60 {
        walk(&mut g, 1);
        let t = f as f64 / 60.0;
        if down.is_none() && g.world.changes_left() < before {
            down = Some(t);
        }
        if there.is_none() && survival(&g).foes.list.iter().any(|z| z.alive() && flat(z.x, z.y, g.ch.x, g.ch.y) < 60.0) {
            there = Some(t);
        }
    }
    let used = before - g.world.changes_left();
    let ok = down.map_or(false, |t| t > 3.0 && t < 20.0) && there.map_or(false, |t| t < 30.0) && used <= 4;
    c.line(ok, &format!("siege: three walkers before a {}, the player behind it: the first length is down {}, one is at the player {}; {} changes of the world in 40 s", what, when(down), when(there), used));
}

fn cost(c: &mut Check) {
    let mut g = start();
    let (px, py) = (g.ch.x, g.ch.y);
    let mut at: Option<(f64, f64, f64, f64, f64)> = None;
    let mut near = 1.0e12;
    for slot in g.world.slots.iter() {
        for h in slot.open.iter() {
            let d = flat(h.cx, h.cy, px, py);
            if h.spec.civic == 0 && d < near {
                near = d;
                let (x, y) = to_world(&h.spec, (h.a0 + h.a1) * 0.5, (h.f0 + h.f1) * 0.5);
                at = Some((x, y, h.floor_z(0), h.cx, h.cy));
            }
        }
    }
    let (x, y, z, cx, cy) = match at {
        Some(v) => v,
        None => return c.line(false, "siege: there is a house near the start"),
    };
    g.ch.place(x, y, 0.0);
    g.ch.z = z;
    survival_mut(&mut g).foes.list.clear();
    for n in 0..120u32 {
        let a = 6.283185 * (n as f32) / 30.0;
        let d = 420.0 + 60.0 * ((n / 30) as f64);
        spawn(&mut g, cx + (fang::math::cos(a) as f64) * d, cy + (fang::math::sin(a) as f64) * d, a, Mind::Hunt, true);
    }
    let (mut total, mut worst) = (0.0f64, 0.0f64);
    let frames = 1800;
    for _f in 0..frames {
        let i = input(0, 0);
        g.update(&i);
        let t = Instant::now();
        g.update_horde(&i);
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        total += ms;
        worst = worst.max(ms);
        survival_mut(&mut g).needs = Needs::new();
        survival_mut(&mut g).dead = false;
    }
    println!("      120 round one house, {} steps: mean {:.3} ms, worst {:.3} ms", frames, total / frames as f64, worst);
    c.time(total / (frames as f64) < 1.0, "with 120 round one house the whole survival step is under 1 ms on average");
}

// ---- the course of a siege: the rules alone --------------------------------------------------------------------------------

// Nothing is going on: they are on their way, and the player is at home.
fn still() -> siege::Seen {
    siege::Seen { home: true, noticed: false, loud: false, there: false, came: 14, down: 0, began: 0, fallen: 0, dawn: false }
}

// Steps of a tenth of a second until the course turns, at most for `most` seconds: what it turned to, and after how long.
fn turns(k: &mut siege::Course, seen: &siege::Seen, most: f64) -> (Option<siege::Turn>, f64) {
    let mut t = 0.0;
    while t < most - 1.0e-6 {
        t += 0.1;
        if let Some(turn) = k.step(0.1, seen) {
            return (Some(turn), t);
        }
    }
    (None, t)
}

// The course as far as the assault that is the `wave`-th.
fn storming(wave: u32) -> siege::Course {
    let mut k = siege::Course::new();
    let quiet = still();
    turns(&mut k, &quiet, 100.0);
    turns(&mut k, &quiet, 100.0);
    for _n in 1..wave {
        let beaten = siege::Seen { began: 10, fallen: 4, ..still() };
        turns(&mut k, &beaten, 1.0);
        turns(&mut k, &quiet, 100.0);
    }
    k
}

fn near(t: f64, to: f64) -> bool {
    (t - to).abs() < 0.15
}

fn course_rules(c: &mut Check) {
    use survival::siege::{End, Turn};
    let quiet = still();
    let mut k = siege::Course::new();
    let gather = turns(&mut k, &quiet, 200.0);
    let test = turns(&mut k, &quiet, 200.0);
    let on = turns(&mut k, &siege::Seen { began: 14, fallen: 5, ..quiet }, 100.0);
    let first = k.waves;
    let beaten = turns(&mut k, &siege::Seen { began: 14, fallen: 6, ..quiet }, 1.0);
    let lull = k.left();
    let second = turns(&mut k, &quiet, 200.0);
    let ok = gather.0 == Some(Turn::Testing) && near(gather.1, 90.0) && test.0 == Some(Turn::Assault) && near(test.1, 30.0) && on.0.is_none() && first == 1 && beaten.0 == Some(Turn::Lull) && near(lull, 45.0) && second.0 == Some(Turn::Assault) && near(second.1, 45.0) && k.waves == 2;
    c.line(ok, &format!("siege course: gathering for {:.0} s at the most, testing {:.0} s, an assault until 4 of its 10 are down, a lull of {:.0} s, the next assault", gather.1, test.1, second.1));
    let mut k = siege::Course::new();
    let all = turns(&mut k, &siege::Seen { there: true, ..quiet }, 10.0);
    let mut j = siege::Course::new();
    let shot = turns(&mut j, &siege::Seen { loud: true, ..quiet }, 10.0);
    c.line(all.0 == Some(Turn::Testing) && all.1 < 0.2 && shot.0 == Some(Turn::Testing) && shot.1 < 0.2, "siege course: the gathering is over when all are there, and at once at a shot or when the player is seen");
    let third = turns(&mut storming(3), &siege::Seen { began: 10, fallen: 4, ..quiet }, 1.0).0;
    let broken = turns(&mut storming(1), &siege::Seen { came: 10, down: 7, began: 10, fallen: 2, ..quiet }, 1.0).0;
    let not_yet = turns(&mut storming(1), &siege::Seen { came: 10, down: 6, began: 10, fallen: 2, ..quiet }, 1.0).0;
    let dawn = turns(&mut siege::Course::new(), &siege::Seen { dawn: true, ..quiet }, 1.0).0;
    let gone = siege::Seen { home: false, ..quiet };
    let lost = turns(&mut siege::Course::new(), &gone, 200.0);
    let mut k = siege::Course::new();
    let seen = turns(&mut k, &siege::Seen { noticed: true, ..gone }, 200.0);
    let ends = third == Some(Turn::Over(End::Spent)) && broken == Some(Turn::Over(End::Broken)) && not_yet.is_none() && dawn == Some(Turn::Over(End::Dawn)) && lost.0 == Some(Turn::Over(End::Lost)) && near(lost.1, 90.0) && seen.0 == Some(Turn::Over(End::Left)) && near(seen.1, 60.0);
    c.line(ends, &format!("siege course: it ends after the third assault, with 7 of 10 down, at dawn, {:.0} s after the player slipped away unseen, and {:.0} s after he ran and was seen", lost.1, seen.1));
    // out of the house and seen: the course stands still, and goes on where it was when he is back
    let mut k = storming(1);
    turns(&mut k, &siege::Seen { began: 10, fallen: 4, ..quiet }, 1.0);
    turns(&mut k, &quiet, 10.0);
    let before = k.left();
    let away = turns(&mut k, &siege::Seen { noticed: true, ..gone }, 50.0);
    let after = turns(&mut k, &quiet, 0.1);
    let held = k.left();
    c.line(away.0.is_none() && after.0.is_none() && (before - held - 0.1).abs() < 0.05 && !k.followed, &format!("siege course: out and seen for 50 s and back, the lull has {:.0} s to go as before", held));
    let set = (siege::places(6), siege::places(12), siege::places(40), siege::LEAST);
    c.line(set == (2, 3, 4, 6), "siege course: an assault goes for 2 to 4 ways by how many are up, and fewer than 6 bring no siege");
}

// ---- a whole siege ---------------------------------------------------------------------------------------------------------

// The grid town's house with somebody in it, and `n` called to a siege of it. The director brings nobody of its own.
fn besieged(n: u32) -> Option<(Game, Home)> {
    let (mut g, at) = grid()?;
    go(&mut g, 1);
    let s = survival_mut(&mut g);
    s.director.on = false;
    s.drops.wait = 1.0e9;
    s.stalk.wait = 1.0e9;
    s.command("siege", &n.to_string());
    for _f in 0..5 {
        go(&mut g, 1);
    }
    survival(&g).course.is_some().then_some((g, at))
}

// So many frames, the player kept alive and fed, and nothing said to the house.
fn go(g: &mut Game, frames: u32) {
    for _f in 0..frames {
        g.update(&input(0, 0));
        g.update_horde(&input(0, 0));
        let s = survival_mut(g);
        if s.needs.health < 30.0 {
            s.needs.health = 80.0;
        }
        s.needs.food = 80.0;
        s.needs.water = 80.0;
        s.needs.bleeding = 0;
    }
}

fn phase(g: &Game) -> Option<u8> {
    survival(g).course.as_ref().map(|c| c.rules.phase)
}

// Frames until the siege is in `want` (None: over): the seconds that took, at most `most`.
fn to_phase(g: &mut Game, want: Option<u8>, most: u32) -> Option<f64> {
    for f in 0..most * 60 {
        if phase(g) == want {
            return Some(f as f64 / 60.0);
        }
        go(g, 1);
    }
    None
}

// `n` of the siege's members fall.
fn slay(g: &mut Game, n: usize) {
    let ids: Vec<u32> = survival(g).course.as_ref().map_or(Vec::new(), |c| c.members.iter().take(n).map(|m| m.id).collect());
    for z in survival_mut(g).foes.list.iter_mut() {
        if ids.contains(&z.id) {
            z.hp = 0.0;
            z.down = 0.0;
        }
    }
}

fn up(g: &Game) -> usize {
    survival(g).course.as_ref().map_or(0, |c| c.members.len())
}

// How far (x, y) is off the walls of the house.
fn off_walls(g: &Game, at: Home, x: f64, y: f64) -> f64 {
    let h = &g.world.slots[at.slot].open[at.k];
    let (u, v) = to_local(&h.spec, x, y);
    let a = (h.a0 - u).max(u - h.a1).max(0.0);
    let f = (h.f0 - v).max(v - h.f1).max(0.0);
    (a * a + f * f).sqrt()
}

// Members that stand indoors.
fn indoors(g: &Game, at: Home) -> usize {
    let h = &g.world.slots[at.slot].open[at.k];
    survival(g).course.as_ref().map_or(0, |c| survival(g).foes.list.iter().filter(|z| z.alive() && c.member(z.id).is_some() && h.indoors(z.x, z.y, z.z + 30.0)).count())
}

// The gathering, the testing, the first assault and the lull after it.
fn course(c: &mut Check) {
    let (mut g, at) = match besieged(14) {
        Some(v) => v,
        None => return c.line(false, "siege course: 14 are called to the grid town's house"),
    };
    let mut groans = 0;
    let mut gathered = None;
    for f in 0..90 * 60 {
        go(&mut g, 1);
        groans += seen(&g, EventKind::SiegeGroan);
        if phase(&g) != Some(siege::GATHERING) {
            gathered = Some(f as f64 / 60.0);
            break;
        }
    }
    let posts: Vec<(f64, f64, u32)> = survival(&g).course.as_ref().map_or(Vec::new(), |s| s.members.iter().map(|m| (m.post.0, m.post.1, m.id)).collect());
    let off: Vec<f64> = posts.iter().map(|p| off_walls(&g, at, p.0, p.1)).collect();
    let (near, far) = off.iter().fold((1.0e9f64, 0.0f64), |a, &d| (a.0.min(d), a.1.max(d)));
    let mut lit = 0;
    for p in posts.iter() {
        let s = g.survival.as_mut().unwrap();
        lit += s.course_lit(&g.world, p.0, p.1) as usize;
    }
    let there = posts.iter().filter(|p| survival(&g).foes.list.iter().any(|z| z.id == p.2 && flat(z.x, z.y, p.0, p.1) < 60.0)).count();
    let line = survival(&g).siege_line().unwrap_or_default();
    println!("      14 gathered {}: {} of {} at their places, {:.0} to {:.0} units off the walls, {} groans; then: {}", when(gathered), there, posts.len(), near, far, groans, line);
    c.line(gathered.map_or(false, |t| t > 3.0 && t < 60.0) && there >= 12 && groans >= 3, &format!("siege course: {} of 14 stand at their places when the gathering ends {}, and groan meanwhile", there, when(gathered)));
    c.line(posts.len() == 14 && near >= siege::GATHER_FROM - 1.0 && far <= siege::GATHER_TO + 1.0 && lit == 0, &format!("siege course: their places are {:.0} to {:.0} units off the house, none in the light of a lamp or a fire", near, far));
    // testing: one after another, each to another place
    let mut testers: Vec<u32> = Vec::new();
    let mut beaten: Vec<(u8, u8, i64)> = Vec::new();
    let mut most = 0;
    let mut tested = None;
    for f in 0..40 * 60 {
        go(&mut g, 1);
        let s = survival(&g).course.as_ref();
        let out: Vec<u32> = s.map_or(Vec::new(), |s| s.members.iter().filter(|m| m.order == survive_course::TRY).map(|m| m.id).collect());
        most = most.max(out.len());
        for z in survival(&g).foes.list.iter().filter(|z| out.contains(&z.id)) {
            if !testers.contains(&z.id) {
                testers.push(z.id);
            }
            let p = (z.siege.way, z.siege.side, z.siege.at.round() as i64);
            if z.bash.beating() && !beaten.contains(&p) {
                beaten.push(p);
            }
        }
        if phase(&g) != Some(siege::TESTING) {
            tested = Some(f as f64 / 60.0);
            break;
        }
    }
    println!("      testing over {}: {} went up, at most {} at once, beating on {:?}", when(tested), testers.len(), most, beaten);
    c.line(tested.map_or(false, |t| (t - siege::TEST_FOR).abs() < 0.2) && testers.len() >= 4 && testers.len() <= 5 && most <= 3 && beaten.len() >= 3, &format!("siege course: testing is over {}: {} have gone up one after another and beaten on {} places", when(tested), testers.len(), beaten.len()));
    // the assault
    go(&mut g, 900);
    let ways: Vec<(u8, u8, i64)> = {
        let mut out: Vec<(u8, u8, i64)> = Vec::new();
        let s = survival(&g).course.as_ref();
        for z in survival(&g).foes.list.iter().filter(|z| z.alive() && z.siege.way != siege::NONE && s.map_or(false, |s| s.member(z.id).is_some())) {
            let p = (z.siege.way, z.siege.side, z.siege.at.round() as i64);
            if !out.contains(&p) {
                out.push(p);
            }
        }
        out
    };
    let storming = survival(&g).course.as_ref().map_or(0, |s| s.members.iter().filter(|m| m.order == survive_course::STORM).count());
    let picked = survival(&g).course.as_ref().map_or(0, |s| s.storm.len());
    let close = survival(&g).foes.list.iter().filter(|z| z.alive() && off_walls(&g, at, z.x, z.y) < 120.0).count();
    println!("      15 s into the assault: {} storm, {} are within 120 of the walls, {} indoors, {} ways picked, at {:?}", storming, close, indoors(&g, at), picked, ways);
    c.line(storming == up(&g) && picked == 3 && ways.len() <= 4 && close >= 8, &format!("siege course: all {} assault, at the {} ways picked ({} are gone for)", storming, picked, ways.len()));
    // 4 of 10 of those who began it fall: the lull
    let began = up(&g);
    slay(&mut g, (began * 4 + 9) / 10 - 1);
    go(&mut g, 2);
    let still_on = phase(&g) == Some(siege::ASSAULT);
    slay(&mut g, 1);
    go(&mut g, 2);
    let lull = phase(&g) == Some(siege::LULL);
    let inside = indoors(&g, at);
    go(&mut g, 8 * 60 - 2);
    let after = indoors(&g, at);
    let line = survival(&g).siege_line().unwrap_or_default();
    c.line(still_on && lull, &format!("siege course: the assault of {} goes on with {} down, and is over with {}", began, (began * 4 + 9) / 10 - 1, (began * 4 + 9) / 10));
    c.line(after == 0, &format!("siege course: in the lull they fall back: {} were in the house, 8 s later {} are ({})", inside, after, line));
    let next = to_phase(&mut g, Some(siege::ASSAULT), 60);
    c.line(next.map_or(false, |t| (t - (siege::LULL_FOR - 8.0)).abs() < 0.3) && survival(&g).course.as_ref().map_or(0, |s| s.rules.waves) == 2, "siege course: after 45 s of lull they assault again");
}

// The house shut for good, and broken into: in a lull those who got in go out again, through the windows too.
fn lull_out(c: &mut Check) {
    let (mut g, at) = match besieged(12) {
        Some(v) => v,
        None => return c.line(false, "siege course: 12 are called"),
    };
    to_phase(&mut g, Some(siege::ASSAULT), 130);
    let mut most = 0;
    for _f in 0..60 * 60 {
        go(&mut g, 1);
        most = indoors(&g, at);
        if most >= 4 {
            break;
        }
    }
    let n = up(&g);
    slay_outside(&mut g, at, (n * 4 + 9) / 10);
    go(&mut g, 2);
    let lull = phase(&g) == Some(siege::LULL);
    let inside = indoors(&g, at);
    // (all but one go the way they came, or by a door near them; that one may have to beat a shut door down first)
    go(&mut g, 8 * 60);
    let after = indoors(&g, at);
    let mut out = None;
    for f in 0..12 * 60 {
        if indoors(&g, at) == 0 {
            out = Some(8.0 + f as f64 / 60.0);
            break;
        }
        go(&mut g, 1);
    }
    c.line(most >= 3 && lull && after <= 1 && out.is_some(), &format!("siege course: {} of them are in the house, its doors shut, when the lull begins; 8 s later {}, and the last is out {}", inside, after, when(out)));
}

// Kills `n` members, those outside first.
fn slay_outside(g: &mut Game, at: Home, n: usize) {
    let h = &g.world.slots[at.slot].open[at.k];
    let mut out: Vec<(bool, u32)> = Vec::new();
    if let Some(c) = &survival(g).course {
        for z in survival(g).foes.list.iter().filter(|z| z.alive() && c.member(z.id).is_some()) {
            out.push((h.indoors(z.x, z.y, z.z + 30.0), z.id));
        }
    }
    out.sort();
    let ids: Vec<u32> = out.iter().take(n).map(|o| o.1).collect();
    for z in survival_mut(g).foes.list.iter_mut() {
        if ids.contains(&z.id) {
            z.hp = 0.0;
            z.down = 0.0;
        }
    }
}

// The five ends of one, and the thanks.
fn ends(c: &mut Check) {
    // broken: 7 of 10 down, without any of them in the house
    let broken = besieged(10).map(|(mut g, _at)| {
        go(&mut g, 600);
        survival_mut(&mut g).needs.health = 40.0;
        slay(&mut g, 6);
        go(&mut g, 2);
        let on = phase(&g).is_some();
        slay(&mut g, 1);
        let (mut over, mut horde, mut how, mut health) = (0, 0, 0.0, 0.0);
        for _f in 0..600 {
            g.update(&input(0, 0));
            g.update_horde(&input(0, 0));
            over += seen(&g, EventKind::SiegeOver);
            horde += seen(&g, EventKind::HordeBroken);
            for e in survival(&g).events.iter().filter(|e| e.kind == EventKind::SiegeOver) {
                how = e.amount;
                health = survival(&g).needs.health;
            }
        }
        (on && over == 1 && horde == 0 && how == 11.0 && phase(&g).is_none(), health)
    });
    let (ok, health) = broken.unwrap_or((false, 0.0));
    c.line(ok && (health - 90.0).abs() < 0.5, &format!("siege end, broken: with 7 of 10 down it is over, the thanks come once, and twice as good for a house none got into: health 40 to {:.0}", health));
    // the night's own horde waits until whoever held out has got their breath back
    let next = besieged(10).and_then(|(mut g, _at)| {
        let s = survival_mut(&mut g);
        s.set_clock(Some("23:00".to_string()), None);
        s.night.waiting = 0;
        s.director.horde_night = 1000;
        go(&mut g, 2400);
        survival_mut(&mut g).director.on = true;
        slay(&mut g, 7);
        for f in 0..200 * 60 {
            go(&mut g, 1);
            if seen(&g, EventKind::Horde) + seen(&g, EventKind::Band) > 0 {
                return Some(f as f64 / 60.0);
            }
            // (nobody else is about, so nothing but the rest keeps it)
            survival_mut(&mut g).foes.list.clear();
        }
        None
    });
    c.line(next.map_or(false, |t| t >= 45.0 && t < 75.0), &format!("siege end: nobody new is sent for 45 s after it ({:?} s)", next));
    // the third assault beaten off: more come while they are at it
    let spent = besieged(14).and_then(|(mut g, _at)| {
        let mut how = None;
        for wave in 1..4 {
            to_phase(&mut g, Some(siege::ASSAULT), 200)?;
            if wave > 1 {
                survival_mut(&mut g).command("siege", "10");
                go(&mut g, 120);
            }
            let began = survival(&g).course.as_ref().map(|s| s.members.len())?;
            let mut fallen = 0;
            // (those who were there when it began: the others do not count)
            while phase(&g) == Some(siege::ASSAULT) && fallen < began {
                slay(&mut g, 1);
                fallen += 1;
                for _f in 0..2 {
                    go(&mut g, 1);
                    for e in survival(&g).events.iter().filter(|e| e.kind == EventKind::SiegeOver) {
                        how = Some((e.amount % 10.0, wave));
                    }
                }
            }
        }
        how
    });
    c.line(spent == Some((0.0, 3)), &format!("siege end, spent: after the third assault it is over (told as, in which: {:?})", spent));
    // dawn
    let dawn = besieged(10).map(|(mut g, _at)| {
        survival_mut(&mut g).set_clock(Some("05:28".to_string()), None);
        let mut how = None;
        for _f in 0..120 * 60 {
            go(&mut g, 1);
            for e in survival(&g).events.iter().filter(|e| e.kind == EventKind::SiegeOver) {
                how = Some(e.amount % 10.0);
            }
            if how.is_some() {
                break;
            }
        }
        (how, survival(&g).clock.label())
    });
    c.line(dawn.as_ref().map_or(false, |d| d.0 == Some(2.0)), &format!("siege end, dawn: over at {:?}", dawn.map(|d| d.1)));
    // slipped away, and run and seen
    let lost = besieged(10).map(|(mut g, at)| {
        go(&mut g, 1200);
        // (far behind them all, standing still)
        let h = &g.world.slots[at.slot].open[at.k];
        let (mx, my) = (h.cx, h.cy);
        let mut spot = (mx + 2400.0, my);
        for k in 0..16 {
            let a = 6.283185 * (k as f32) / 16.0;
            let (x, y) = (mx + (fang::math::cos(a) as f64) * 2400.0, my + (fang::math::sin(a) as f64) * 2400.0);
            let z = g.world.footing(x, y);
            if z >= g.world.water(x, y) && survival(&g).foes.list.iter().all(|f| flat(f.x, f.y, x, y) > 1500.0) {
                spot = (x, y);
                break;
            }
        }
        g.ch.place(spot.0, spot.1, 0.0);
        g.ch.z = g.world.footing(spot.0, spot.1);
        end_after(&mut g, 120)
    });
    c.line(lost.map_or(false, |l| l.0 == Some(3.0) && (l.1 - siege::LOST_AFTER).abs() < 1.0), &format!("siege end, lost: a player who slipped away unseen is given up: {:?}", lost));
    let left = besieged(10).map(|(mut g, at)| {
        go(&mut g, 1200);
        let h = &g.world.slots[at.slot].open[at.k];
        let (x, y) = to_world(&h.spec, (h.a0 + h.a1) * 0.5, h.f0 - 120.0);
        g.ch.place(x, y, 0.0);
        g.ch.z = g.world.footing(x, y);
        // (one stands before him and sees him)
        if let Some(z) = survival_mut(&mut g).foes.list.iter_mut().find(|z| z.alive()) {
            z.x = x;
            z.y = y - 200.0;
        }
        go(&mut g, 120);
        let line = survival(&g).siege_line().unwrap_or_default();
        let hunting = survival(&g).course.as_ref().map_or(false, |s| s.rules.followed);
        (end_after(&mut g, 120), hunting, line)
    });
    c.line(left.as_ref().map_or(false, |l| l.0 .0 == Some(4.0) && (l.0 .1 + 2.0 - siege::AWAY_MOST).abs() < 1.0 && l.1), &format!("siege end, left: who goes out and is seen is hunted as ever ({:?}), and after 60 s it is over", left.map(|l| (l.0, l.2))));
    // back in within the minute: the same siege
    let back = besieged(10).map(|(mut g, at)| {
        to_phase(&mut g, Some(siege::TESTING), 100);
        go(&mut g, 300);
        let t = survival(&g).course.as_ref().map_or(0.0, |s| s.rules.t);
        let inside = (g.ch.x, g.ch.y, g.ch.z);
        let h = &g.world.slots[at.slot].open[at.k];
        let (x, y) = to_world(&h.spec, (h.a0 + h.a1) * 0.5, h.f0 - 40.0);
        g.ch.place(x, y, 0.0);
        g.ch.z = g.world.footing(x, y);
        if let Some(z) = survival_mut(&mut g).foes.list.iter_mut().find(|z| z.alive()) {
            z.x = x;
            z.y = y - 100.0;
        }
        go(&mut g, 40 * 60);
        g.ch.place(inside.0, inside.1, 0.0);
        g.ch.z = inside.2;
        go(&mut g, 1);
        (phase(&g) == Some(siege::TESTING), survival(&g).course.as_ref().map_or(0.0, |s| s.rules.t) - t)
    });
    c.line(back.map_or(false, |b| b.0 && b.1 < 2.0), &format!("siege course: back in after 40 s it is the same siege, where it was ({:?})", back.map(|b| (b.0, (b.1 * 10.0).round() / 10.0))));
    // a shot cuts the gathering short
    let shot = besieged(10).map(|(mut g, _at)| {
        let s = survival_mut(&mut g);
        s.command("give", "pistol");
        s.command("give", "ammo9 30");
        let _ = take_in_hand(s, item::PISTOL);
        go(&mut g, 60);
        let before = phase(&g);
        for _f in 0..240 {
            g.update(&input(0, BUTTON_LEFT));
            g.update_horde(&input(0, BUTTON_LEFT));
            if seen(&g, EventKind::Shot) > 0 {
                break;
            }
        }
        go(&mut g, 2);
        (before, phase(&g))
    });
    c.line(shot == Some((Some(siege::GATHERING), Some(siege::TESTING))), &format!("siege course: a shot cuts the gathering short ({:?})", shot));
}

// Frames until the siege is over: how it was told, and the seconds.
fn end_after(g: &mut Game, most: u32) -> (Option<f64>, f64) {
    for f in 0..most * 60 {
        go(g, 1);
        for e in survival(g).events.iter().filter(|e| e.kind == EventKind::SiegeOver) {
            return (Some(e.amount % 10.0), (f + 1) as f64 / 60.0);
        }
    }
    (None, most as f64)
}

// The night's pulses make one siege; the modes without sieges have none; a script twice gives the same.
fn nights(c: &mut Check) {
    let one = grid().map(|(mut g, _at)| {
        let s = survival_mut(&mut g);
        s.director.on = false;
        s.drops.wait = 1.0e9;
        s.set_clock(Some("23:00".to_string()), None);
        s.night.nights = 1;
        go(&mut g, 2);
        let (mut begun, mut most, mut pulses) = (0, 0, 0);
        for f in 0..3000 {
            if f == 0 || f == 900 || f == 1800 {
                // a pulse of seven falls due
                survival_mut(&mut g).night.waiting = 7;
                survival_mut(&mut g).night.pulses = 3;
                pulses += 1;
            }
            g.update(&input(0, 0));
            g.update_horde(&input(0, 0));
            begun += seen(&g, EventKind::SiegeBegins);
            most = most.max(up(&g));
            survival_mut(&mut g).needs.health = 80.0;
        }
        (pulses, begun, most)
    });
    c.line(one.map_or(false, |o| o.1 == 1 && o.2 >= 19), &format!("siege course: the pulses of a night make one siege ({:?}: pulses, sieges begun, most in it)", one));
    let small = grid().map(|(mut g, _at)| {
        let s = survival_mut(&mut g);
        s.director.on = false;
        s.set_clock(Some("23:00".to_string()), None);
        go(&mut g, 2);
        // (the night's first pulse, of two, has come: three more make five of it)
        survival_mut(&mut g).night.waiting = 3;
        survival_mut(&mut g).night.pulses = 3;
        let mut came = 0.0;
        for _f in 0..600 {
            go(&mut g, 1);
            for e in survival(&g).events.iter().filter(|e| e.kind == EventKind::Pack) {
                came = e.amount;
            }
        }
        (came, phase(&g).is_none())
    });
    c.line(small == Some((5.0, true)), &format!("siege course: a pulse of five brings none ({:?})", small));
    let modes = [HARDCORE, ROYALE, ZOMBIE_ROYALE];
    let mut said = Vec::new();
    for m in modes {
        said.push(grid().map(|(mut g, _at)| {
            survival_mut(&mut g).set_mode(m);
            let said = survival_mut(&mut g).command("siege", "10").unwrap_or_default();
            go(&mut g, 30);
            (phase(&g).is_none() && !m.sieges, said)
        }));
    }
    c.line(ARCADE.sieges && said.iter().all(|s| s.as_ref().map_or(false, |s| s.0 && s.1.starts_with("not"))), "siege course: none in hardcore, battle royale or zombie royale");
    let play = || {
        besieged(12).map(|(mut g, _at)| {
            go(&mut g, 60 * 60);
            let n = up(&g);
            slay(&mut g, n / 2);
            go(&mut g, 30 * 60);
            (g.fingerprint(), phase(&g))
        })
    };
    let (a, b) = (play(), play());
    c.line(a.is_some() && a == b, "siege course: the same script gives the same, to the fingerprint");
}

// The console's end, and what the director does meanwhile.
fn meanwhile(c: &mut Check) {
    let end = besieged(10).map(|(mut g, _at)| {
        go(&mut g, 300);
        let n = up(&g);
        let said = survival_mut(&mut g).command("siege", "end").unwrap_or_default();
        go(&mut g, 2);
        let after = survival(&g).foes.list.iter().filter(|z| z.alive() && z.mind == Mind::Investigate).count();
        (n, after, phase(&g), said)
    });
    c.line(end.as_ref().map_or(false, |e| e.0 == 10 && e.1 >= 8 && e.2.is_none()), &format!("siege end, by the console: {:?} (up before, going away after, phase)", end.map(|e| (e.0, e.1, e.2))));
    let bands = besieged(10).map(|(mut g, _at)| {
        survival_mut(&mut g).director.on = true;
        let mut came = 0;
        for _f in 0..150 * 60 {
            if phase(&g).is_none() {
                break;
            }
            go(&mut g, 1);
            came += seen(&g, EventKind::Band) + seen(&g, EventKind::Horde);
        }
        (came, phase(&g).is_some())
    });
    c.line(bands == Some((0, true)), &format!("siege course: the director sends nobody while one is on ({:?} in 150 s)", bands));
}

// The house comes down under a siege, its man just out of it.
fn comes_down(c: &mut Check) {
    let fell = besieged(10).map(|(mut g, at)| {
        go(&mut g, 600);
        let h = &g.world.slots[at.slot].open[at.k];
        let spec = h.spec;
        let (x, y) = to_world(&spec, (h.a0 + h.a1) * 0.5, h.f0 - 500.0);
        g.ch.place(x, y, 0.0);
        g.ch.z = g.world.footing(x, y);
        let down = g.world.raze(&spec, (x, y));
        let end = end_after(&mut g, 200);
        (down, end.0, phase(&g).is_none())
    });
    c.line(fell.map_or(false, |f| f.0 && f.1.map_or(false, |how| how == 3.0 || how == 4.0) && f.2), &format!("siege course: the house comes down with its man out of it: the siege ends as one he left ({:?})", fell));
}

fn course_cost(c: &mut Check) {
    let (mut g, _at) = match besieged(40) {
        Some(v) => v,
        None => return c.line(false, "siege course: 40 are called"),
    };
    let (mut total, mut worst, mut over) = (0.0f64, 0.0f64, 0);
    let frames = 7200;
    for _f in 0..frames {
        let i = input(0, 0);
        g.update(&i);
        let t = Instant::now();
        g.update_horde(&i);
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        total += ms;
        worst = worst.max(ms);
        over += (ms > 3.0) as u32;
        survival_mut(&mut g).needs = Needs::new();
        survival_mut(&mut g).dead = false;
    }
    println!("      40 besiege one house, {} steps, {} still up: mean {:.3} ms, worst {:.3} ms, {} over 3 ms", frames, up(&g), total / frames as f64, worst, over);
    c.time(total / (frames as f64) < 1.0, "siege course: with 40 besieging a house the whole survival step is under 1 ms on average");
}

pub fn run(c: &mut Check) {
    rules(c);
    course_rules(c);
    course(c);
    lull_out(c);
    ends(c);
    nights(c);
    meanwhile(c);
    comes_down(c);
    course_cost(c);
    spread(c, false);
    spread(c, true);
    press(c);
    walls(c);
    breach(c);
    cupboard(c);
    neighbours(c);
    out_the_back(c);
    called(c);
    goes_away(c);
    fences(c, false);
    fences(c, true);
    twice(c);
    cost(c);
}
