// How many shots and blows the animals take from real weapons, aimed at the body from seven metres, in arcade and in hardcore (where rounds fly).

use fang::host::{BUTTON_LEFT, BUTTON_RIGHT};
use fang::math::{atan2, PI};
use survival::item;
use survival::weapon;
use worldlib::character::Boom;
use worldlib::game::Game;
use worldlib::wildlife::{Animal, BOAR, DEER, FOX, RABBIT, WOLF};

use crate::cabin::{field, start};
use crate::fight::arm;
use crate::harness::{frame, input, new_game, survival, survival_mut, Check};

const BEASTS: [(u8, &str); 5] = [(DEER, "deer"), (FOX, "fox"), (RABBIT, "rabbit"), (WOLF, "wolf"), (BOAR, "boar")];
// the weapon, how far off the animal is, and the most it may take for the biggest of them, in arcade and in hardcore
const ARMS: [(u8, &str, f64, u32, u32); 6] = [
    (weapon::RIFLE, "rifle", 230.0, 2, 1),
    (weapon::MOSIN, "mosin", 230.0, 1, 1),
    (weapon::SHOTGUN, "shotgun", 120.0, 3, 1),
    (weapon::PISTOL, "pistol", 230.0, 5, 4),
    (weapon::BAT, "bat", 26.0, 5, 3),
    (weapon::KNIFE, "knife", 26.0, 5, 4),
];

// How many it takes; 0: it is alive after 20.
fn takes(g: &mut Game, w: u8, kind: u8, far: f64) -> u32 {
    let gun = weapon::def(w).gun;
    let (x, y) = (g.ch.x + far, g.ch.y);
    let z = g.world.footing(x, y);
    let mut a = Animal::new(kind, x, y, z, 5);
    a.id = 900;
    let s = survival_mut(g);
    s.wildlife.animals.clear();
    s.wildlife.animals.push(a);
    let gap = (weapon::def(w).cooldown * 60.0) as u32 + 40;
    let hold = if gun { BUTTON_RIGHT } else { 0 };
    for n in 0..21 {
        for i in 0..gap {
            // it stays where it is, side on, and nobody else is about
            let s = survival_mut(g);
            s.foes.list.clear();
            s.needs = survival::needs::Needs::new();
            s.wildlife.animals.retain(|o| o.id == 900);
            let b = match s.wildlife.animals.first_mut() {
                Some(b) if b.alive() => b,
                _ => return n,
            };
            b.x = x;
            b.y = y;
            b.z = z;
            b.yaw = 0.0;
            let up = z + if kind == RABBIT || kind == FOX { 6.0 } else { 18.0 };
            let (dx, dy) = (x - g.cam.x, y - g.cam.y);
            let mut turn = atan2(-(dx as f32), -(dy as f32)) - g.boom.yaw;
            while turn > PI {
                turn -= 2.0 * PI;
            }
            while turn < -PI {
                turn += 2.0 * PI;
            }
            g.boom.yaw += turn * 0.7;
            g.boom.tilt -= (atan2((up - g.cam.alt) as f32, (dx * dx + dy * dy).sqrt() as f32) - g.cam.pitch) * 0.5;
            frame(g, &input(0, hold | if i == gap - 1 && n < 20 { BUTTON_LEFT } else { 0 }));
        }
    }
    0
}

pub fn run(c: &mut Check) {
    for hard in [false, true] {
        let mut g = if hard { start() } else { new_game() };
        for _n in 0..60 {
            frame(&mut g, &input(0, 0));
        }
        let (x, y) = match field(&g) {
            Some(p) => p,
            None => {
                c.line(false, "a field to hunt on");
                return;
            }
        };
        g.ch.place(x - 100.0, y, -PI * 0.5);
        g.ch.z = g.world.stand(x - 100.0, y, 1.0e6);
        g.boom = Boom::new(-PI * 0.5);
        survival_mut(&mut g).wildlife.set_on(true);
        for (w, name, far, arcade, hardcore) in ARMS.iter() {
            let most = if hard { *hardcore } else { *arcade };
            let mut told = Vec::new();
            let mut good = true;
            for (kind, called) in BEASTS.iter() {
                arm(&mut g, *w);
                let s = survival_mut(&mut g);
                s.bag.add(item::TACTICAL_PACK, 1);
                if weapon::def(*w).gun {
                    s.fight.loaded[*w as usize] = 30;
                }
                let n = takes(&mut g, *w, *kind, *far);
                good = good && n >= 1 && n <= most;
                told.push(format!("{} {}", called, n));
            }
            c.line(good && survival(&g).weapon() == *w, &format!("{}: a {} kills with so many hits: {}", if hard { "hardcore" } else { "arcade" }, name, told.join(", ")));
        }
    }
}
