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
    let _ = s.npc_spawn(&g.world, one(Role::Fighter, x + 100.0, y - 500.0, 3.1415));
    let from = survival(&mut g).npcs.list[0].place();
    let mut far: f64 = 0.0;
    let mut knew = 0;
    for _ in 0..300 {
        step(&mut g);
        let s = survival(&mut g);
        if let Some(i) = s.npcs.at(a) {
            let p = s.npcs.list[i].place();
            far = far.max(((p[0] - from[0]) * (p[0] - from[0]) + (p[1] - from[1]) * (p[1] - from[1])).sqrt());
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
