// A siege (survival::siege; worldlib's survive_foes.rs): the pure rules, a crowd round a house, what it breaks, and what a step costs.

use std::time::Instant;

use survival::breaking;
use survival::needs::Needs;
use survival::senses::Mind;
use survival::siege::{self, DOOR, HOLE, WALL, WINDOW};
use worldlib::game::Game;
use worldlib::housewalk::to_world;

use crate::foes::{flat, spawn};
use crate::harness::{input, new_game, survival_mut, Check};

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
    cost(c);
}
