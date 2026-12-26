// walk - an NPC is there, walks by itself, sees another, and a run is the same twice.

use survival::npc::{Level, Nature, Role};
use worldlib::survive_npcs::Newcomer;

use crate::{arena, step, survival, Tally};

fn one(role: Role, x: f64, y: f64, yaw: f32) -> Newcomer {
    Newcomer { role: role, nature: Nature::Hostile, level: Level::Regular, band: 0, number: 0, at: [x, y, 0.0], indoors: false, yaw: yaw, kit: true }
}

fn walked() -> (f64, u64, usize) {
    let mut g = arena(0.0, 0.0);
    for _ in 0..60 {
        step(&mut g);
    }
    let (x, y) = (g.ch.x, g.ch.y);
    let s = g.survival.as_mut().unwrap();
    let a = s.npc_spawn(&g.world, one(Role::Fighter, x + 100.0, y, 0.0));
    let from = survival(&mut g).npcs.list[0].place();
    let mut far: f64 = 0.0;
    let mut knew = 0;
    let mut met = 0; // the step in which another one came
    let mut near = Vec::new();
    for k in 0..1200 {
        // alone for ten seconds, then there is another one before it, as soon as it looks along a clear line
        if k >= 300 && met == 0 {
            let s = survival(&mut g);
            let (p, look, within) = (s.npcs.list[0].place(), s.npcs.list[0].look, s.npcs.list[0].within);
            let (x, y) = (p[0] - fang::math::sin(look) as f64 * 300.0, p[1] - fang::math::cos(look) as f64 * 300.0);
            let z = g.world.footing(x, y);
            if !within && !g.world.indoors(x, y, z + 30.0) && g.world.sight_blocked([p[0], p[1], p[2] + 55.0], [x, y, z + 45.0], &mut near).is_none() {
                let s = g.survival.as_mut().unwrap();
                let _ = s.npc_spawn(&g.world, one(Role::Fighter, x, y, look + 3.1415));
                met = k;
            }
        }
        if met > 0 && k > met + 120 {
            break;
        }
        step(&mut g);
        let s = survival(&mut g);
        if let Some(i) = s.npcs.at(a) {
            let p = s.npcs.list[i].place();
            if k < 300 {
                far = far.max(((p[0] - from[0]) * (p[0] - from[0]) + (p[1] - from[1]) * (p[1] - from[1])).sqrt());
            }
            knew = knew.max(s.npcs.list[i].eyes.known.len());
        }
    }
    (far, g.fingerprint()[3], knew)
}

pub fn run(t: &mut Tally) {
    let (far, print, knew) = walked();
    t.line(far > 200.0, &format!("an NPC walks by itself: {} units in 10 seconds", far.round()));
    t.line(knew > 0, "and sees the other one");
    let again = walked();
    t.line(again.1 == print, "the same run twice ends in the same numbers");
}
