// thrill - checks of what is ours to make a life exciting, beside the director (director.rs): somebody on duty in every police
// station, searches that seldom end with nothing, and what a kill gives back.

use fang::host::KEY_Q;
use survival::foe;
use survival::item;
use survival::loot;
use survival::needs;
use survival::night;
use survival::senses::Mind;
use worldlib::survive::EventKind;

use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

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
