// A siege (survival::siege; worldlib's survive_foes.rs): the pure rules, a crowd round a house, what it breaks, and what a step costs.

use std::time::Instant;

use survival::breaking;
use survival::needs::Needs;
use survival::senses::Mind;
use survival::siege::{self, DOOR, HOLE, WALL, WINDOW};
use worldlib::game::Game;
use worldlib::housewalk::to_world;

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

// `count` walkers that hunt the player, round the house at `far` from its middle.
fn ring(g: &mut Game, at: Home, count: u32, far: f64) {
    let (cx, cy) = (g.world.slots[at.slot].open[at.k].cx, g.world.slots[at.slot].open[at.k].cy);
    for n in 0..count {
        let a = 6.283185 * (n as f32) / (count as f32) + 0.3;
        spawn(g, cx + (fang::math::cos(a) as f64) * far, cy + (fang::math::sin(a) as f64) * far, a, Mind::Hunt, true);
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
    cost(c);
}
