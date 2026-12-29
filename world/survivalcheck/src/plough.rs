// plough - an aeroplane that flies into a house (worldlib's survive_plough.rs) goes in and through it, goes up there, sets it alight and leaves a wreck.
use fang::host::KEY_F;
use survival::breaking;
use survival::needs::Needs;
use worldlib::breakwall::outer_stuff;
use worldlib::game::Game;
use worldlib::housewalk::to_world;
use worldlib::survive::EventKind;
use worldlib::town::HouseSpec;

use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

struct Came {
    gone: usize,    // pieces of its walls,
    first: usize,   // of them before it went up
    roofs: usize,
    went: f64,      // metres after it struck
    ups: u32,       // how often it went up
    lies: bool,
    inside: bool,   // where it went up
    burns: bool,    // the house, ten seconds later
    down: bool,     // it has come down by then
    slowest: f64,   // milliseconds of a step
}

fn gone(g: &Game, s: &HouseSpec) -> usize {
    g.world.doors.holes.iter().filter(|h| h.left <= 0.0 && h.lot_x == s.lcx && h.lot_y == s.lcy).count()
}

// A house of the town with walls of this stuff and so many storeys, its rooms open, and room before its front.
fn house(g: &mut Game, stuff: u8, storeys: i32) -> Option<HouseSpec> {
    let mut near = Vec::new();
    let town = g.towns_near().first().map_or((0.0, 0.0), |t| (t.1, t.2));
    for ring in 0..5 {
        for k in 0..(ring * 8).max(1) {
            let a = k as f64 / (ring * 8).max(1) as f64 * 6.2831853;
            g.teleport(town.0 + 1500.0 * ring as f64 * a.cos(), town.1 + 1500.0 * ring as f64 * a.sin(), 0.0);
            for _n in 0..150 {
                alive(g);
                frame(g, &input(0, 0));
            }
            for h in g.world.slots.iter().filter(|c| c.live).flat_map(|c| c.open.iter()) {
                let s = h.spec;
                if s.civic != 0 || s.storeys as i32 != storeys || outer_stuff(&s) != Some(stuff) || (h.cx - g.ch.x).abs() + (h.cy - g.ch.y).abs() < 500.0 {
                    continue;
                }
                let clear = (0..8).all(|n| {
                    let p = to_world(&s, s.shift, s.front_b + 50.0 * n as f64);
                    g.world.obstacles_near(p.0, p.1, 330.0, &mut near);
near.iter().all(|o| {
                        let (dx, dy) = (p.0 - o.x, p.1 - o.y);
                        let along = (dx * o.ux + dy * o.uy).abs() - o.hu;
                        let across = (dy * o.ux - dx * o.uy).abs() - if o.is_box() { o.hv } else { o.hu };
                        o.top - o.z0 < 70.0 || (if o.house { along.max(across) > 320.0 } else { along.max(across) > 40.0 }) || worldlib::housechange::over(&s, o.x, o.y, 60.0)
                    })
                });
                if clear {
                    return Some(s);
                }
            }
        }
    }
    None
}

fn alive(g: &mut Game) {
    let s = survival_mut(g);
    s.needs = Needs::new();
    s.dead = false;
    s.newcomer = false;
    s.blasts.dazed = 0.0;
    s.foes.list.clear();
}

// It comes at the front of the house, `up` metres over the ground.
fn dive(g: &mut Game, s: &HouseSpec, rotor: bool, up: f64, speed: f64) -> Came {
    let (x, y) = to_world(s, s.shift, s.front_b);
    let heading = (-s.fx).atan2(s.fy).to_degrees();
    let _ = g.dive_word(&format!("{}{} {} {} {} {} 13", if rotor { "heli " } else { "" }, x, y, heading, up, speed));
    let mut c = Came { gone: 0, first: 0, roofs: 0, went: 0.0, ups: 0, lies: false, inside: false, burns: false, down: false, slowest: 0.0 };
    for _n in 0..720 {
        alive(g);
        // (whoever stands there is out of its way)
        let t = std::time::Instant::now();
        frame(g, &input(0, 0));
        c.slowest = c.slowest.max(t.elapsed().as_secs_f64() * 1000.0);
        let up = seen(g, EventKind::Explodes);
        if up > 0 && c.ups == 0 {
            c.first = gone(g, s);
            if let Some(f) = &g.flight {
                let p = f.craft_at(rotor);
                c.inside = worldlib::housechange::over(s, p.0, p.1, 100.0);
            }
        }
        c.ups += up;
        c.gone = c.gone.max(gone(g, s));
        c.roofs = c.roofs.max(g.world.doors.roofs.iter().filter(|r| r.is_of(s)).count());
        c.burns = c.burns || survival(g).blaze.houses.iter().any(|h| h.spec.lcx == s.lcx && h.spec.lcy == s.lcy);
    }
    if let Some(p) = g.flight.as_ref().and_then(|f| f.ploughs[rotor as usize]) {
        c.went = p.went;
        c.lies = p.lies;
    }
    c.down = g.world.ruins.list.iter().any(|r| r.spec.lcx == s.lcx && r.spec.lcy == s.lcy);
    c
}

pub fn run(c: &mut Check) {
    for (rotor, stuff, storeys, up, speed, name) in [(false, breaking::SIDING, 2, 2.2, 42.0, "a wooden house"), (false, breaking::BRICK, 2, 2.2, 42.0, "one of brick"), (false, breaking::RENDER, 1, 2.2, 42.0, "a rendered bungalow"), (false, breaking::SIDING, 2, 6.5, 42.0, "the upper storey of a wooden one"), (false, breaking::SIDING, 1, 5.0, 42.0, "a bungalow's roof"), (true, breaking::SIDING, 2, 2.2, 32.0, "a wooden house")] {
        let mut g = new_game();
        survival_mut(&mut g).director.on = false;
        let s = match house(&mut g, stuff, storeys) {
            Some(s) => s,
            None => {
                c.line(false, &format!("{} stands there", name));
                continue;
            }
        };
        let d = dive(&mut g, &s, rotor, up, speed);
        c.line(
            d.ups == 1 && d.inside && d.lies && d.first >= 3 && d.gone >= if rotor { 10 } else { 30 } && d.went > 3.0 && d.went < 60.0,
            &format!("{} at {:.0} km/h tears {} pieces out of {} and {} holes into its roof, goes {:.0} m on and goes up there, once: then {} are gone", if rotor { "a helicopter" } else { "an aeroplane" }, speed * 3.6, d.first, name, d.roofs, d.went, d.gone),
        );
        println!("      (it burns: {}; down in 12 s: {}; inside when it goes up: {}, lies still: {}; the slowest step {:.1} ms)", d.burns, d.down, d.inside, d.lies, d.slowest);
    }
    aboard(c);
    far_off(c);
}

// The player who sits in it: it goes in with them, and they do not come out of it. In a new life there is an aeroplane again.
fn aboard(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).director.on = false;
    let s = match house(&mut g, breaking::SIDING, 2) {
        Some(s) => s,
        None => return c.line(false, "a house stands there"),
    };
    let there = g.select_aircraft(false);
    frame(&mut g, &input(0, 0));
    frame(&mut g, &input(KEY_F, 0));
    let there = there && g.aboard();
    let (x, y) = to_world(&s, s.shift, s.front_b);
    let heading = (-s.fx).atan2(s.fy).to_degrees();
    // (the town is loaded on the way there)
    let _ = g.dive_word(&format!("{} {} {} 200 45 20", x, y, heading));
    for _n in 0..90 {
        frame(&mut g, &input(0, 0));
    }
    let _ = g.dive_word(&format!("{} {} {} 2.2 42 13", x, y, heading));
    let (mut ups, mut died) = (0, false);
    for _n in 0..400 {
        frame(&mut g, &input(0, 0));
        ups += seen(&g, EventKind::Explodes);
        died = died || survival(&g).dead;
    }
    c.line(there && ups == 1 && died && gone(&g, &s) >= 30, &format!("with the player aboard it tears {} pieces out of the house, goes up {} time and they die in it", gone(&g, &s), ups));
}

// A house so far from the player that its rooms are not there: it stops at the wall, and goes up there.
fn far_off(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).director.on = false;
    let s = match house(&mut g, breaking::BRICK, 2) {
        Some(s) => s,
        None => return c.line(false, "a house stands there"),
    };
    let (x, y) = to_world(&s, s.shift, s.front_b);
    let open = |g: &Game| g.world.slots.iter().filter(|c| c.live).flat_map(|c| c.open.iter()).any(|h| h.spec.lcx == s.lcx && h.spec.lcy == s.lcy);
    g.teleport(x + 6500.0, y, 0.0);
    for _n in 0..240 {
        alive(&mut g);
        frame(&mut g, &input(0, 0));
    }
    let shut = !open(&g);
    let _ = g.dive_word(&format!("{} {} {} 2.2 42 13", x, y, (-s.fx).atan2(s.fy).to_degrees()));
    let mut ups = 0;
    for _n in 0..400 {
        alive(&mut g);
        frame(&mut g, &input(0, 0));
        ups += seen(&g, EventKind::Explodes);
    }
    let deep = g.flight.as_ref().map_or(1.0e9, |f| {
        let p = f.craft_at(false);
        ((p.0 - x) * s.fx + (p.1 - y) * s.fy) * -1.0
    });
    c.line(shut && ups == 1 && deep < 60.0, &format!("a house far from the player, whose rooms are not there, stops it at its wall ({:.0} units behind it), and it goes up there, once", deep));
}
