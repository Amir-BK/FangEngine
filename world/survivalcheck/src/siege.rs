// A siege (survival::siege; worldlib's survive_foes.rs): the pure rules, a crowd round a house, what it breaks, and what a step costs.

use std::time::Instant;

use survival::breaking;
use survival::foe;
use survival::needs::Needs;
use survival::senses::Mind;
use survival::siege::{self, DOOR, HOLE, WALL, WINDOW};
use survival::structure::{BAR, MAX_PARTS, PLATE};
use worldlib::game::Game;
use worldlib::housewalk::{to_local, to_world, Cut};
use worldlib::survive_fortify::Fort;
use worldlib::town::HouseSpec;
use worldlib::world::World;

use crate::foes::{flat, spawn};
use crate::harness::{input, new_game, new_grid_game, survival, survival_mut, Check};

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

// The doors and the windows of the house shut for good: an iron plate over each window, and doors that no blow tells on.
fn shut_for_good(g: &mut Game, at: Home) {
    let h = &g.world.slots[at.slot].open[at.k];
    let (spec, windows): (HouseSpec, Vec<Cut>) = (h.spec, h.cuts.iter().filter(|q| !q.door && q.side >= 0 && q.floor == 0).copied().collect());
    for q in windows.iter() {
        fort(g, &spec, q, PLATE, 1, 1.0e6);
    }
    for d in g.world.slots[at.slot].open[at.k].doors.iter_mut() {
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

fn spread(c: &mut Check) {
    let (mut g, at) = match grid() {
        Some(v) => v,
        None => return c.line(false, "siege: the grid town has its house with two doors"),
    };
    ring(&mut g, at, 12, 520.0);
    let mut was: Vec<(u32, u8, u8, i64)> = Vec::new();
    let mut changes = 0;
    let mut zombie_frames = 0u32;
    let mut held = 0;
    for f in 0..3600 {
        walk(&mut g, 1);
        mend_doors(&mut g, at);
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
    c.line(held >= 3 && held <= 5 && rate < 0.1, &format!("siege: twelve walkers against a house with two doors and six windows, all shut, are at {} places after 15 s; one changes its place {:.3} times a minute", held, rate));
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
    c.line(total / (frames as f64) < 1.0, "with 120 round one house the whole survival step is under 1 ms on average");
}

pub fn run(c: &mut Check) {
    rules(c);
    spread(c);
    walls(c);
    cost(c);
}
