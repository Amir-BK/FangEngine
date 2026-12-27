// blast - checks of what goes up (worldlib survive_blast.rs, survival blast.rs): the hand that throws or lays it, the way it flies, its fuse. (What a blast does
// comes with the rules' slice.)

use fang::host::{BUTTON_LEFT, BUTTON_RIGHT, KEY_G};
use survival::blast;
use survival::item;
use worldlib::game::Game;
use worldlib::survive::EventKind;

use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

// A quiet game with nobody near and nothing in the bag, on open ground.
fn quiet() -> Game {
    let mut g = new_game();
    survival_mut(&mut g).director.on = false;
    for _n in 0..30 {
        frame(&mut g, &input(0, 0));
    }
    survival_mut(&mut g).foes.list.clear();
    survival_mut(&mut g).foes.nobody = true;
    survival_mut(&mut g).bag.clear();
    g
}

fn rules(c: &mut Check) {
    let mut ok = true;
    for k in 0..blast::KINDS as u8 {
        let b = blast::def(k);
        let (mut was, mut wall) = (1.0e9, 1.0e9);
        for d in 0..700 {
            let (h, w) = (blast::harm(&b, d as f64), blast::rounds(&b, d as f64));
            ok = ok && h <= was + 1.0e-9 && w <= wall + 1.0e-9 && h >= 0.0 && w >= 0.0;
            was = h;
            wall = w;
        }
        ok = ok && (blast::harm(&b, b.kills) - 100.0).abs() < 1.0e-6 && blast::harm(&b, b.hurts) == 0.0 && blast::rounds(&b, b.reach) == 0.0 && blast::named(b.name) == Some(k);
    }
    c.line(ok, "every kind takes less the farther off, 100 where it kills and nothing where it no longer hurts");
    let has = [true, false, true, false, false];
    let next = blast::chosen(item::FIRE_BOTTLE, &has, 1) == Some(item::PIPE_BOMB) && blast::chosen(item::PIPE_BOMB, &has, 1) == Some(item::FIRE_BOTTLE);
    let back = blast::chosen(item::FIRE_BOTTLE, &has, -1) == Some(item::PIPE_BOMB) && blast::chosen(item::GRENADE, &has, 0) == Some(item::PIPE_BOMB);
    c.line(next && back && blast::chosen(item::GRENADE, &[false; 5], 0).is_none(), "the wheel goes round what is there, and what has run out makes room for the next");
}

// G: a tap, held, put back, the wheel; the way that is shown is the way it goes; four seconds.
fn thrown(c: &mut Check) {
    let mut g = quiet();
    survival_mut(&mut g).bag.add(item::GRENADE, 3);
    survival_mut(&mut g).bag.add(item::FIRE_BOTTLE, 1);
    g.cam.pitch = 0.1;
    // held: the way it will go; the wheel; the right button
    for _n in 0..20 {
        frame(&mut g, &input(KEY_G, 0));
    }
    let bottle = survival(&g).blasts.chosen == item::FIRE_BOTTLE && survival(&g).blasts.arc.len() > 5;
    let mut i = input(KEY_G, 0);
    i.wheel = 1;
    frame(&mut g, &i);
    let hand = survival(&g).weapon();
    for _n in 0..3 {
        frame(&mut g, &input(KEY_G, 0));
    }
    c.line(bottle && survival(&g).blasts.chosen == item::GRENADE && survival(&g).weapon() == hand, "held, G shows where it will go, and the wheel takes the next kind and leaves the hands alone");
    frame(&mut g, &input(KEY_G, BUTTON_RIGHT));
    let mut none = 0;
    for n in 0..20 {
        frame(&mut g, &input(if n < 10 { KEY_G } else { 0 }, if n < 10 { BUTTON_LEFT } else { 0 }));
        none += seen(&g, EventKind::Throws) + seen(&g, EventKind::Swing);
    }
    c.line(none == 0 && survival(&g).bag.count(item::GRENADE) == 3 && survival(&g).blasts.arc.is_empty(), "the right button puts it back, and until G is let go the buttons do nothing else");
    // let go
    for _n in 0..20 {
        frame(&mut g, &input(KEY_G, 0));
    }
    let arc = survival(&g).blasts.arc.clone();
    frame(&mut g, &input(0, 0));
    let flew = seen(&g, EventKind::Throws) == 1 && survival(&g).blasts.lit.len() == 1 && survival(&g).bag.count(item::GRENADE) == 2;
    let (mut off, mut struck, mut first, mut up) = (0.0f64, 0, None, 0);
    let mut frames = 1;
    let mut lies = [0.0; 3];
    for _n in 0..400 {
        frame(&mut g, &input(0, 0));
        frames += 1;
        up += seen(&g, EventKind::Explodes);
        if seen(&g, EventKind::Bounces) > 0 {
            struck += 1;
            if first.is_none() {
                first = survival(&g).events.iter().find(|e| e.kind == EventKind::Bounces).map(|e| [e.x, e.y, e.z]);
            }
        }
        if let Some(l) = survival(&g).blasts.lit.first() {
            lies = l.at;
            if first.is_none() {
                // no farther from the way that was shown than it goes in a step of it
                let d = arc.iter().map(|p| ((p[0] - l.at[0]).powi(2) + (p[1] - l.at[1]).powi(2) + (p[2] - l.at[2]).powi(2)).sqrt()).fold(1.0e9, f64::min);
                off = off.max(d);
            }
        }
        if up > 0 {
            break;
        }
    }
    let (last, met) = (arc[arc.len() - 1], first.unwrap_or([0.0; 3]));
    let apart = ((last[0] - met[0]).powi(2) + (last[1] - met[1]).powi(2)).sqrt();
    let far = ((met[0] - g.ch.x).powi(2) + (met[1] - g.ch.y).powi(2)).sqrt();
    println!("      off the way shown {:.1}, it strikes {:.0} away and {:.1} from where that ends, {} blows, comes to lie {:.0} away", off, far, apart, struck, ((lies[0] - g.ch.x).powi(2) + (lies[1] - g.ch.y).powi(2)).sqrt());
    c.line(flew && off < 14.0 && apart < 20.0, "let go, the grenade goes the way that was shown");
    let low = g.world.stand(lies[0], lies[1], lies[2]);
    let rolled = ((lies[0] - g.ch.x).powi(2) + (lies[1] - g.ch.y).powi(2)).sqrt() - far;
    c.line(struck >= 2 && (lies[2] - low).abs() < 3.0 && rolled > 30.0 && rolled < 330.0, &format!("it bounces, rolls {:.1} m on and lies on the ground", rolled * 0.03));
    c.line(up == 1 && (frames as f64 / 60.0 - 4.0).abs() < 0.05, &format!("and goes up {:.2} s after it left the hand", frames as f64 / 60.0));
    let made = survival(&g).blasts.lit.is_empty() && survival(&g).blasts.booms.len() == 1;
    for _n in 0..900 {
        frame(&mut g, &input(0, 0));
    }
    c.line(made && survival(&g).blasts.booms.is_empty(), "what is kept for the picture goes after a while");
}

// What is laid: a charge, that then burns down; a gas bottle, that is a thing on the ground.
fn laid(c: &mut Check) {
    let mut g = quiet();
    survival_mut(&mut g).bag.add(item::CHARGE, 1);
    survival_mut(&mut g).bag.add(item::GAS_BOTTLE, 1);
    g.cam.pitch = -0.7;
    for _n in 0..20 {
        frame(&mut g, &input(KEY_G, 0));
    }
    let shown = survival(&g).blasts.lays;
    frame(&mut g, &input(0, 0));
    let l = survival(&g).blasts.lit.first().copied();
    let ok = match (shown, l) {
        (Some(p), Some(l)) => {
            let low = g.world.stand(l.at[0], l.at[1], l.at[2]);
            (p.at[0] - l.at[0]).abs() < 1.0 && (p.at[1] - l.at[1]).abs() < 1.0 && l.at[2] - low < 4.0 && (l.at[0] - g.ch.x).hypot(l.at[1] - g.ch.y) < 95.0
        }
        _ => false,
    };
    c.line(ok && seen(&g, EventKind::Lays) == 1 && survival(&g).bag.count(item::CHARGE) == 0, "a charge is laid where the picture showed it, within reach");
    let mut beeps = 0;
    let mut secs = 0.0;
    for n in 0..700 {
        frame(&mut g, &input(0, 0));
        beeps += seen(&g, EventKind::Beeps);
        if seen(&g, EventKind::Explodes) > 0 && secs == 0.0 {
            secs = (n + 1) as f64 / 60.0;
        }
    }
    c.line((secs - 10.0).abs() < 0.05 && beeps >= 15, &format!("it is heard {} times while it burns down, and goes up after {:.2} s", beeps, secs));
    let before = survival(&g).loot.ground.len();
    for _n in 0..20 {
        frame(&mut g, &input(KEY_G, 0));
    }
    frame(&mut g, &input(0, 0));
    let there = survival(&g).loot.ground.iter().filter(|t| t.stack.item == item::GAS_BOTTLE).count();
    let s = survival(&g);
    c.line(there == 1 && s.loot.ground.len() == before + 1 && s.blasts.lit.is_empty() && s.bag.count(item::GAS_BOTTLE) == 0, "a gas bottle stands there as a thing that can be taken up again");
}

pub fn run(c: &mut Check) {
    rules(c);
    thrown(c);
    laid(c);
}
