// Guns where there is no room for them (worldlib's survive_room.rs): before a plain wall, nearer and nearer, each gun is aimed, shot and
// looked along. What the hands hold against everything else that is solid is poke.rs's.

use fang::host::{BUTTON_LEFT, BUTTON_RIGHT, KEY_UP};
use survival::{framing, weapon};
use worldlib::game::Game;
use worldlib::survive_held;

use crate::cabin::{calm, field, hut, put};
use crate::fight::arm;
use crate::harness::{new_game, survival, survival_mut, Check};
use crate::sights::raise;

const GUNS: [(u8, &str); 12] = [
    (weapon::PISTOL, "pistol"),
    (weapon::REVOLVER, "revolver"),
    (weapon::SAWN_OFF, "sawn-off"),
    (weapon::SMG, "smg"),
    (weapon::CROSSBOW, "crossbow"),
    (weapon::AK, "ak"),
    (weapon::CARBINE, "carbine"),
    (weapon::WINCHESTER, "winchester"),
    (weapon::SHOTGUN, "shotgun"),
    (weapon::RIFLE, "rifle"),
    (weapon::GARAND, "garand"),
    (weapon::MOSIN, "mosin"),
];
const FACE: f64 = 62.0; // the outer face of the hut's wall, from its middle

fn shoots(g: &mut Game, w: u8) -> bool {
    let s = survival_mut(g);
    s.fight.loaded[w as usize] = 1;
    s.fight.cooldown = 0.0;
    calm(g, 0, BUTTON_RIGHT | BUTTON_LEFT, 0.0, 1);
    let shot = survival(g).fight.loaded[w as usize] == 0;
    calm(g, 0, BUTTON_RIGHT, 0.0, 3);
    shot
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
    // at the window, from inside: down the sights each of them shoots out of it, close to the sill as from farther back
    for (w, name) in GUNS.iter() {
        let mut out = 0;
        for d in [14.0, 18.0, 24.0, 32.0] {
            put(&mut g, x - 52.0 + d, y, -1.0, 0.0);
            arm(&mut g, *w);
            g.sights_on = true;
            raise(&mut g);
            let s = survival_mut(&mut g);
            s.fight.cooldown = 0.0;
            let had = s.fight.loaded[*w as usize];
            let up = g.boom.sights >= 1.0;
            calm(&mut g, 0, BUTTON_LEFT, 0.0, 1);
            out += (up && survival(&g).fight.loaded[*w as usize] + 1 == had) as u32;
            survival_mut(&mut g).sights.up = false;
            calm(&mut g, 0, 0, 0.0, 20);
            g.sights_on = false;
        }
        c.line(out == 4, &format!("{}: down the sights it shoots out of the window from {} of 4 places before it", name, out));
    }
    for (w, name) in GUNS.iter() {
        put(&mut g, x, y - FACE - 60.0, 0.0, 1.0);
        arm(&mut g, *w);
        if survival(&g).weapon() != *w {
            c.line(false, &format!("{} in hand", name));
            continue;
        }
        let mut far = [0.0f64; 3]; // the farthest at which it does not shoot, is not at the shoulder, is not looked along
        let mut near = [1.0e9f64; 3]; // and the nearest at which it does
        let (mut deep, mut turns, mut wrong) = (-1.0e9f64, 0, 0);
        for k in 0..30 {
            let d = 14.0 + 2.5 * k as f64;
            put(&mut g, x, y - FACE - d, 0.0, 1.0);
            calm(&mut g, 0, BUTTON_RIGHT, 0.0, 30);
            let mut full = survival(&g).fight.room.full;
            for _i in 0..30 {
                calm(&mut g, 0, BUTTON_RIGHT, 0.0, 1);
                turns += (survival(&g).fight.room.full != full) as u32;
                full = survival(&g).fight.room.full;
            }
            if let Some(h) = survival(&g).fight.held {
                deep = deep.max(h.muzzle()[1] - (y - FACE));
            }
            let held = survival(&g).fight.room.give <= 0.0 && !full;
            let shot = shoots(&mut g, *w);
            wrong += (shot == full) as u32;
            if !shot {
                wrong += (survival(&g).fight.room.told <= 0.0 || survival(&g).fight.loaded[*w as usize] != 1) as u32;
            }
            calm(&mut g, 0, 0, 0.0, 40);
            g.sights_on = true;
            raise(&mut g);
            let seen = g.boom.sights >= 1.0;
            survival_mut(&mut g).sights.up = false;
            calm(&mut g, 0, 0, 0.0, 20);
            g.sights_on = false;
            for (n, ok) in [shot, held, seen].iter().enumerate() {
                if *ok { near[n] = near[n].min(d) } else { far[n] = far[n].max(d) }
            }
        }
        let cm = |v: f64| (v * 3.0).round() as i32;
        c.line(wrong == 0, &format!("{}: it shoots where there is room, and where there is none it keeps its round and the screen says so", name));
        c.line((0..3).all(|n| far[n] < near[n]) && near[0] <= near[1] && near[1] < 1.0e8 && near[2] < 1.0e8, &format!("{}: from the wall it shoots at {} cm, is at the shoulder at {} and is looked along at {}", name, cm(near[0]), cm(near[1]), cm(near[2])));
        c.line(deep < 1.0, &format!("{}: its muzzle stays out of the wall ({:.0} cm)", name, deep * 3.0));
        c.line(turns == 0, &format!("{}: it does not go to and fro before the wall ({})", name, turns));
        // running up to the wall, aimed: who stops there still leans ahead for some steps, and a long gun held upright leans with them
        put(&mut g, x, y - FACE - 90.0, 0.0, 1.0);
        let (mut deep, mut turns) = (-1.0e9f64, 0);
        let mut full = false;
        for _i in 0..150 {
            calm(&mut g, KEY_UP, BUTTON_RIGHT, 0.0, 1);
            turns += (survival(&g).fight.room.full != full) as u32;
            full = survival(&g).fight.room.full;
            if let Some(h) = survival(&g).fight.held {
                deep = deep.max(h.muzzle()[1] - (y - FACE));
            }
        }
        c.line(deep < 4.2 && turns <= 1, &format!("{}: running up to it, it is in the wall by {:.0} cm at most ({} turns); it can come back {:.0} cm", name, deep * 3.0, turns, survive_held::most(*w) * 100.0));
    }
}
