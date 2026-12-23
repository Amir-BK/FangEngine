// thrill - checks of what is ours to make a life exciting, beside the director (director.rs): somebody on duty in every police
// station, searches that seldom end with nothing, and what a kill gives back.

use fang::host::{KEY_E, KEY_Q};
use survival::foe;
use survival::item;
use survival::loot;
use survival::needs;
use survival::night;
use survival::senses::Mind;
use worldlib::character::Boom;
use worldlib::survive::EventKind;

use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

// A supply crate comes down by day, somebody stands guard, and E opens it: a gun and its rounds. Then the next is due, farther off.
fn supplies(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).director.on = true;
    survival_mut(&mut g).director.wait = 1.0e9;
    let mut came = 0;
    let mut landed = 0;
    let mut at = 0;
    for n in 0..1800 {
        survival_mut(&mut g).needs = needs::Needs::new();
        frame(&mut g, &input(0, 0));
        came += seen(&g, EventKind::CrateComes);
        landed += seen(&g, EventKind::CrateLanded);
        if landed > 0 && at == 0 {
            at = n;
        }
    }
    let k = match survival(&g).drops.lying {
        Some(k) => k,
        None => {
            c.line(false, "a supply crate comes down in the first half minute");
            return;
        }
    };
    let far = ((k.x - g.ch.x) * (k.x - g.ch.x) + (k.y - g.ch.y) * (k.y - g.ch.y)).sqrt();
    let mut near = 0;
    for z in &survival(&g).foes.list {
        if z.alive() && !z.resident && (z.x - k.x).abs() < 700.0 && (z.y - k.y).abs() < 700.0 {
            near += 1;
        }
    }
    println!("      a crate {:.0} units off, down after {} s, {} guards still to come, {} zombies by it", far, at / 60, k.guards, near);
    c.line(came == 1 && landed == 1 && far > 1150.0 && far < 1650.0 && k.guards == 0 && near >= 2, "a supply crate comes down in the first half minute, guarded");
    // beside it, with nobody about
    g.teleport(k.x, k.y + 45.0, 0.0);
    for _n in 0..200 {
        survival_mut(&mut g).foes.list.clear();
        survival_mut(&mut g).needs = needs::Needs::new();
        frame(&mut g, &input(0, 0));
    }
    g.ch.place(k.x, k.y + 45.0, 0.0);
    g.boom = Boom::new(0.0);
    survival_mut(&mut g).foes.list.clear();
    frame(&mut g, &input(0, 0));
    let words = survival(&g).use_prompt();
    for n in 0..170 {
        survival_mut(&mut g).foes.list.clear();
        frame(&mut g, &input(if n == 0 { KEY_E } else { 0 }, 0));
    }
    let open = match &survival(&g).loot.container {
        Some(w) => w.title == "supply crate" && w.items.iter().any(|t| t.item == item::SMG) && w.items.iter().any(|t| t.item == item::AMMO_9),
        None => false,
    };
    println!("      beside it: {:?}", words);
    c.line(words == Some("Search supply crate".to_string()) && open, "E opens it: a submachine gun and rounds");
    let s = survival(&g);
    c.line(s.drops.count == 1 && s.drops.lying.map(|k| k.open) == Some(true) && s.drops.wait > 30.0, "an open crate waits for the next");
    // by night none sets out
    let mut g = new_game();
    survival_mut(&mut g).director.on = true;
    survival_mut(&mut g).director.wait = 1.0e9;
    survival_mut(&mut g).clock.hour = 21.0;
    for _n in 0..1200 {
        survival_mut(&mut g).foes.list.clear();
        survival_mut(&mut g).needs = needs::Needs::new();
        frame(&mut g, &input(0, 0));
    }
    c.line(survival(&g).drops.count == 0, "none comes by night");
}

pub fn run(c: &mut Check) {
    // the station near the start, once its rooms are there
    let mut g = new_game();
    for _f in 0..240 {
        survival_mut(&mut g).needs = needs::Needs::new();
        frame(&mut g, &input(0, 0));
    }
    let mut stations = 0;
    let mut manned = 0;
    for i in 0..g.world.slots.len() {
        for h in &g.world.slots[i].open {
            if h.spec.civic != worldgen::civic::POLICE {
                continue;
            }
            stations += 1;
            let mut there = 0;
            for z in &survival(&g).foes.list {
                if z.resident && z.kind == foe::POLICE && z.lot_x == h.spec.lcx && z.lot_y == h.spec.lcy {
                    there += 1;
                    if !h.indoors(z.x, z.y, z.z + 30.0) {
                        there += 100; // it came out, or was put in the wrong place
                    }
                }
            }
            println!("      a police station: {} police zombie on its ground floor", there);
            if there == 1 {
                manned += 1;
            }
        }
    }
    c.line(stations > 0 && manned == stations, "somebody is on duty in the police station by the start");

    let mut none = 0;
    let mut bare = 0;
    for roll in 0..100 {
        if loot::left_over(false, roll).is_none() {
            none += 1;
        }
        if loot::left_over(true, roll).is_none() {
            bare += 1;
        }
    }
    c.line(none == 30 && bare == 0, "three empty cupboards in ten hold nothing after all, none in a police station");
    c.line(loot::left_over(true, 99) == Some(item::MEDKIT) && loot::in_pocket(39) == Some(item::CHOCOLATE) && loot::in_pocket(40).is_none(), "the ends of the tables");

    supplies(c);

    // Q puts the torch out and on again, once a press
    let mut g = new_game();
    let lit = survival(&g).torch;
    for _k in 0..5 {
        frame(&mut g, &input(KEY_Q, 0));
    }
    let out = !survival(&g).torch && seen(&g, EventKind::Torch) == 0;
    frame(&mut g, &input(0, 0));
    frame(&mut g, &input(KEY_Q, 0));
    c.line(lit && out && survival(&g).torch && seen(&g, EventKind::Torch) == 1, "Q puts the torch out, and on again");
    c.line(night::TORCH_SIGHT > night::NIGHT_SIGHT && night::TORCH_SIGHT < 1.0, "a torch is seen farther than the dark, not as far as by day");

    // a kill gives stamina back, a wound does not, and never above the full
    let mut g = new_game();
    survival_mut(&mut g).foes.list.clear();
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    survival_mut(&mut g).foes.spawn(foe::WALKER, x, y - 150.0, z, 0.0, Mind::Idle, false);
    survival_mut(&mut g).needs.stamina = 40.0;
    if let Some(s) = g.survival.as_mut() {
        s.hurt_zombie(&g.world, 0, 1.0, false, x, y, 0.1, 0.0);
    }
    let wounded = survival(&g).needs.stamina;
    if let Some(s) = g.survival.as_mut() {
        s.hurt_zombie(&g.world, 0, 5.0, false, x, y, 0.1, 0.0);
    }
    let after = survival(&g).needs.stamina;
    c.line(wounded == 40.0 && after == 40.0 + needs::KILL_STAMINA && survival(&g).kills == 1 && seen(&g, EventKind::Headshot) == 0, "a kill gives stamina back, a wound does not");
}
