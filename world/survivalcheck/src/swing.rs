// A swing meets a wall (worldlib's survive_swing.rs): before a plain wall, nearer and nearer, each weapon is held and struck with. What the
// hands hold against everything else that is solid is poke.rs's.

use fang::host::BUTTON_LEFT;
use fang::math::PI;
use survival::{foe, framing, weapon};
use worldlib::game::Game;
use worldlib::strikes;
use worldlib::survive::EventKind;

use crate::cabin::{calm, field, hut, put};
use crate::fight::{self, arm, hold_still, zombie_hp};
use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

const ALL: [(u8, &str); 9] = [
    (weapon::KNIFE, "knife"),
    (weapon::HATCHET, "hatchet"),
    (weapon::MACHETE, "machete"),
    (weapon::CROWBAR, "crowbar"),
    (weapon::BAT, "bat"),
    (weapon::NAIL_BAT, "nail bat"),
    (weapon::FIRE_AXE, "fire axe"),
    (weapon::SLEDGE, "sledgehammer"),
    (weapon::SPEAR, "spear"),
];
const FACE: f64 = 62.0; // the outer face of the hut's wall, from its middle
const PLACES: u32 = 16;

// How far the end of what is in the hand is beyond the wall's face.
fn deep(g: &Game, w: u8, face: f64) -> f64 {
    match survival(g).fight.held {
        Some(h) => h.at[1] + (h.forward.normalized().z * strikes::long(w) * g.ch.units_per_metre()) as f64 - face,
        None => -1.0e9,
    }
}

// What one blow takes from a walker `far` ahead, and whether it was stopped.
fn blow_at_walker(g: &mut Game, w: u8, far: f64) -> (f64, bool) {
    survival_mut(g).foes.list.clear();
    arm(g, w);
    calm(g, 0, 0, 0.0, 30);
    fight::put(g, foe::WALKER, PI, far);
    let hp = zombie_hp(g);
    let mut caught = false;
    for i in 0..70 {
        hold_still(g);
        frame(g, &input(0, if i == 0 { BUTTON_LEFT } else { 0 }));
        caught = caught || survival(g).fight.swing.caught >= 0.0;
    }
    let left = zombie_hp(g);
    survival_mut(g).foes.list.clear();
    (hp - left, caught)
}

pub fn run(c: &mut Check) {
    let mut g = new_game();
    calm(&mut g, 0, 0, 0.0, 60);
    let (x, y) = match field(&g) {
        Some(p) => p,
        None => {
            c.line(false, "a field to build a hut on");
            return;
        }
    };
    let face = y - FACE;
    for (w, name) in ALL.iter() {
        put(&mut g, x, face - 60.0, 0.0, 1.0);
        arm(&mut g, *w);
        if survival(&g).weapon() != *w {
            c.line(false, &format!("{} in hand", name));
            continue;
        }
        let (mut rest, mut out, mut back) = (-1.0e9f64, -1.0e9f64, 0);
        let (mut flicker, mut stopped, mut silent, mut twice, mut slow) = (0.0f32, 0, 0, 0, 0);
        for k in 0..PLACES {
            let _ = hut(&mut g, x, y, 3, framing::HUNG, 0); // (whole again)
            put(&mut g, x, face - 12.5 - 4.0 * k as f64, 0.0, 1.0);
            calm(&mut g, 0, 0, 0.0, 40);
            let close = survival(&g).fight.close;
            for _i in 0..60 {
                calm(&mut g, 0, 0, 0.0, 1);
                rest = rest.max(deep(&g, *w, face));
                flicker = flicker.max((survival(&g).fight.close - close).abs());
            }
            let (mut caught, mut heard) = (false, 0);
            for i in 0..70 {
                calm(&mut g, 0, if i == 0 { BUTTON_LEFT } else { 0 }, 0.0, 1);
                caught = caught || survival(&g).fight.swing.caught >= 0.0;
                heard += seen(&g, EventKind::Chop) + seen(&g, EventKind::Breaks);
                out = out.max(deep(&g, *w, face));
            }
            back += (deep(&g, *w, face) < 1.0) as u32;
            stopped += caught as u32;
            silent += (caught && heard == 0) as u32;
            twice += (heard > 1) as u32;
            // and with half as many steps a second, where a blow lands and is stopped within the same one
            calm(&mut g, 0, 0, 0.0, 30);
            let mut heard = 0;
            for i in 0..35 {
                let s = survival_mut(&mut g);
                s.foes.list.clear();
                s.needs = survival::needs::Needs::new();
                g.boom.tilt = 0.0;
                let mut step = input(0, if i == 0 { BUTTON_LEFT } else { 0 });
                step.dt = 1.0 / 30.0;
                frame(&mut g, &step);
                heard += seen(&g, EventKind::Chop) + seen(&g, EventKind::Breaks);
            }
            slow += (heard > 1) as u32;
        }
        c.line(rest < 1.0 && flicker < 0.2, &format!("{}: at rest it stays out of the wall ({:.0} cm) and is still ({:.2})", name, rest * 3.0, flicker));
        // (as it lands it is quicker than it can be drawn in: that much for a step)
        c.line(out < 6.5 && back == PLACES, &format!("{}: struck with, it goes in by {:.0} cm at most and comes back out ({} of {})", name, out * 3.0, back, PLACES));
        c.line(stopped > 0 && stopped < PLACES, &format!("{}: a blow is stopped from {} of {} places, the nearest", name, stopped, PLACES));
        c.line(silent == 0 && twice == 0 && slow == 0, &format!("{}: a blow that is stopped is heard, and once ({} silent, {} twice, {} twice at 30 steps a second)", name, silent, twice, slow));
        // somebody between: hurt as much as in the open
        put(&mut g, x, face - 150.0, 0.0, 1.0);
        let (open, caught) = blow_at_walker(&mut g, *w, 24.0);
        put(&mut g, x, face - 45.0, 0.0, 1.0);
        let (there, _) = blow_at_walker(&mut g, *w, 24.0);
        c.line(open > 0.0 && there > 0.0 && !caught, &format!("{}: a zombie is hit in the open ({:.2}) and before the wall ({:.2})", name, open, there));
    }
}
