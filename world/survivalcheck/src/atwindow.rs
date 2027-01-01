// Guns at a window (worldlib's survive_room.rs): whoever stands at the sill, wherever along it, and sees a zombie outside shoots it, with a long
// gun too, though the gun held out would touch the frame or the wall beside it. And where a gun is refused the trigger shoves whoever is close.

use fang::host::{BUTTON_LEFT, BUTTON_RIGHT};
use survival::senses::Mind;
use survival::{foe, framing, weapon};
use worldlib::game::Game;
use worldlib::survive::EventKind;

use crate::cabin::{calm, field, hut, put};
use crate::fight::{aim_at, arm, hold_still, zombie_hp};
use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

const GUNS: [(u8, &str); 4] = [(weapon::PISTOL, "pistol"), (weapon::SMG, "smg"), (weapon::SHOTGUN, "shotgun"), (weapon::MOSIN, "mosin")];
const WALL: f64 = 62.0; // the outer face of the hut's wall, from its middle

fn walker(g: &mut Game, x: f64, y: f64) {
    let z = g.world.footing(x, y);
    let s = survival_mut(g);
    s.foes.list.clear();
    s.foes.spawn(foe::WALKER, x, y, z, 0.0, Mind::Idle, false);
}

// One click, aimed. Whether the round left, and what it took from the walker.
fn click(g: &mut Game, w: u8) -> (bool, f64) {
    let had = survival(g).fight.loaded[w as usize];
    let hp = zombie_hp(g);
    survival_mut(g).fight.cooldown = 0.0;
    for i in 0..4 {
        hold_still(g);
        frame(g, &input(0, BUTTON_RIGHT | if i == 0 { BUTTON_LEFT } else { 0 }));
    }
    (survival(g).fight.loaded[w as usize] < had, hp - zombie_hp(g))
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
    let _ = hut(&mut g, x, y, 3, framing::HUNG, 0);
    for (w, name) in GUNS.iter() {
        let (mut free, mut shot, mut hurt, mut upright) = (0, 0, 0, 0);
        for out in [12.0, 30.0, 90.0] {
            for a in 0..4 {
                for b in 0..7 {
                    for side in [-0.35, 0.0, 0.35] {
                        put(&mut g, x - 52.0 + 14.0 + 6.0 * a as f64, y + (b as f64 - 3.0) * 8.0, -1.0, 0.0);
                        arm(&mut g, *w);
                        walker(&mut g, x - WALL - out, y + side * out);
                        aim_at(&mut g, 45.0, BUTTON_RIGHT);
                        let z = survival(&g).foes.list[0];
                        let t = [z.x, z.y, z.z + 45.0];
                        let mut scratch = Vec::new();
                        // (seen by the camera, else nobody would shoot; and nothing between it and the shoulders)
                        let clear = [[g.cam.x, g.cam.y, g.cam.alt], [g.ch.x, g.ch.y, g.ch.z + 46.0]].iter().all(|p| g.world.sight_blocked(*p, t, &mut scratch).is_none());
                        if !clear {
                            continue;
                        }
                        free += 1;
                        upright += (survival(&g).fight.close > 0.5) as u32;
                        let (left, took) = click(&mut g, *w);
                        shot += left as u32;
                        hurt += (took > 0.0) as u32;
                    }
                }
            }
        }
        c.line(free > 40 && shot == free, &format!("{}: at the window it shoots from {} of {} places where one sees a zombie and nothing is between (held upright before at {})", name, shot, free, upright));
        c.line(hurt * 20 >= free * 19, &format!("{}: and hits it from {} of them", name, hurt));
    }
    // before the wall, no way out for the round: whoever is beside one is shoved, the round stays in the gun; with nobody there it only says so
    for (w, name) in GUNS[2..].iter() {
        let face = y - WALL;
        put(&mut g, x, face - 13.0, 0.0, 1.0);
        arm(&mut g, *w);
        let mut told = [(false, 0, false); 2];
        for k in 0..2 {
            calm(&mut g, 0, BUTTON_RIGHT, 0.0, 40);
            if k == 1 {
                let (px, py) = (g.ch.x, g.ch.y);
                walker(&mut g, px + 34.0, py - 4.0);
            }
            let had = survival(&g).fight.loaded[*w as usize];
            survival_mut(&mut g).shove_wait = 0.0;
            frame(&mut g, &input(0, BUTTON_RIGHT | BUTTON_LEFT));
            let down = survival(&g).foes.list.iter().any(|z| z.knock > 0.0);
            told[k] = (survival(&g).fight.loaded[*w as usize] == had && survival(&g).fight.room.told > 0.0, seen(&g, EventKind::Shove), down);
        }
        c.line(told[0] == (true, 0, false), &format!("{}: close to the wall, alone: it keeps its round, and nobody shoves the air", name));
        c.line(told[1] == (true, 1, true), &format!("{}: close to the wall with a zombie at one's side the trigger shoves it over", name));
    }
}
