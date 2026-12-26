// senses - what an NPC notices (worldlib::survive_npceyes): farther by day than by night, a better level sooner and farther, who sneaks or keeps still later; never through a
// wall nor behind its back; and it hears a shot, and where from.

use fang::math::atan2;
use survival::npc::{Level, Nature, Role, ALL_LEVELS};
use survival::npcio::PERSON;
use worldlib::game::Game;
use worldlib::survive_npceyes::Heard;
use worldlib::survive_npcs::{Driver, Newcomer, STEP};

use crate::arena::{goes_to, open_ground, town_ground, Ground};
use crate::{arena, survival, Tally};

const M: f64 = 1.0 / 0.03;

fn stands(g: &mut Game, level: Level, at: [f64; 2], towards: [f64; 2]) -> u32 {
    let yaw = atan2(-((towards[0] - at[0]) as f32), -((towards[1] - at[1]) as f32));
    let s = match g.survival.as_mut() {
        Some(s) => s,
        None => return 0,
    };
    let id = s.npc_spawn(&g.world, Newcomer { role: Role::Fighter, nature: Nature::Hostile, level: level, band: 0, number: 0, at: [at[0], at[1], 0.0], indoors: false, yaw: yaw, kit: false });
    if let Some(i) = s.npcs.at(id) {
        s.npcs.list[i].driver = Driver::Outside;
    }
    id
}

// Seconds until one of `level` is sure of somebody so many metres before it (`behind`: at its back); 99: never in 12.
fn until(g: &mut Game, at: &Ground, level: Level, metres: f64, sneaks: bool, behind: bool, seed: u32) -> f64 {
    survival(g).npcs_reset(seed);
    let a = [at.x - at.along[0] * metres * M * 0.5, at.y - at.along[1] * metres * M * 0.5];
    let b = [at.x + at.along[0] * metres * M * 0.5, at.y + at.along[1] * metres * M * 0.5];
    let away = [a[0] - at.along[0] * 100.0, a[1] - at.along[1] * 100.0];
    let who = stands(g, level, a, if behind { away } else { b });
    let other = stands(g, Level::Rookie, b, a);
    let ready = if sneaks { 1.0 } else { 0.0 }; // (the first second it has to crouch down)
    let mut t = 0.0;
    while t < 12.0 {
        let s = match g.survival.as_mut() {
            Some(s) => s,
            None => return 99.0,
        };
        if let Some(i) = s.npcs.at(other) {
            s.npcs.list[i].controls.sneak = sneaks;
        }
        s.npcs_alone(&mut g.world);
        t += STEP;
        if let Some(i) = s.npcs.at(who) {
            if t > ready && s.npcs.list[i].eyes.known.iter().any(|k| k.what == PERSON && k.id == other && k.sure >= 1.0) {
                return t - ready;
            }
        }
    }
    99.0
}

// How far off it is sure of somebody within three seconds, in metres.
fn reach(g: &mut Game, at: &Ground, level: Level, sneaks: bool) -> f64 {
    let mut far = 0.0;
    for m in [10.0, 15.0, 20.0, 25.0, 30.0, 35.0, 40.0, 50.0, 60.0, 70.0, 80.0, 90.0, 100.0, 110.0] {
        if until(g, at, level, m, sneaks, false, 5) <= 3.0 {
            far = m;
        } else {
            break;
        }
    }
    far
}

pub fn run(t: &mut Tally) {
    let mut g = arena(0.0, 0.0);
    let at = open_ground(&mut g);
    if !goes_to(&mut g, &at) {
        t.line(false, "there is ground to look over");
        return;
    }
    let mut far = [[0.0f64; 4]; 3];
    for (row, name) in ["by day", "by day, one who sneaks", "by night"].iter().enumerate() {
        survival(&mut g).clock.set(if row == 2 { "01:00" } else { "12:00" });
        for l in ALL_LEVELS {
            far[row][l.index()] = reach(&mut g, &at, l, row == 1);
        }
        println!("      sure within 3 s {}: rookie {} m, regular {} m, veteran {} m, elite {} m", name, far[row][0], far[row][1], far[row][2], far[row][3]);
    }
    let mut rises = true;
    let mut less = true;
    for k in 0..4 {
        rises = rises && (k == 0 || (far[0][k] > far[0][k - 1] && far[1][k] >= far[1][k - 1] && far[2][k] >= far[2][k - 1]));
        less = less && far[1][k] < far[0][k] && far[2][k] < far[0][k] && far[2][k] > 0.0;
    }
    t.line(rises, "a better level sees farther");
    t.line(less, "and all of them less far by night, and one who sneaks");
    survival(&mut g).clock.set("12:00");
    let quick = until(&mut g, &at, Level::Elite, 30.0, false, false, 6);
    let slow = until(&mut g, &at, Level::Rookie, 30.0, false, false, 6);
    t.line(quick < slow, &format!("at 30 m an elite is sure after {:.1} s, a rookie after {:.1}", quick, slow));
    let back = until(&mut g, &at, Level::Elite, 20.0, false, true, 7);
    t.line(back > 90.0, "nobody sees behind his back");

    // a noise from behind: heard, and put about where it was
    survival(&mut g).npcs_reset(9);
    let who = stands(&mut g, Level::Regular, [at.x, at.y], [at.x + at.along[0] * 100.0, at.y + at.along[1] * 100.0]);
    let from = [at.x - at.along[0] * 900.0, at.y - at.along[1] * 900.0];
    let s = survival(&mut g);
    s.npcs.heard.push(Heard { x: from[0], y: from[1], z: s.npcs.list[0].place()[2], radius: 1500.0 });
    g.survival.as_mut().unwrap().npcs_alone(&mut g.world);
    let s = survival(&mut g);
    let v = &s.npcs.list[s.npcs.at(who).unwrap_or(0)].view;
    let n = v.noises[0];
    t.line(n.loud > 0.0 && n.bearing.abs() > 2.7 && (n.distance - 900.0).abs() < 220.0, &format!("a shot 27 m behind it is heard there: {} m off", (n.distance * 0.03).round()));

    // in the town: whoever is behind a wall is not known
    let town = town_ground(&mut g);
    if !goes_to(&mut g, &town) {
        t.line(false, "there is a town");
        return;
    }
    let mut hidden = 0;
    let mut wrong = 0;
    let mut open = 0;
    let mut missed = 0;
    let mut dice = fang::rng::Rng::new(4711);
    let mut near = Vec::new();
    for k in 0..900 {
        if hidden >= 40 && open >= 20 {
            break;
        }
        let mut two = [[0.0f64; 2]; 2];
        for p in two.iter_mut() {
            *p = [town.x + (dice.next_f32() as f64 - 0.5) * 2600.0, town.y + (dice.next_f32() as f64 - 0.5) * 2600.0];
        }
        let d = ((two[0][0] - two[1][0]) * (two[0][0] - two[1][0]) + (two[0][1] - two[1][1]) * (two[0][1] - two[1][1])).sqrt();
        let mut good = d > 200.0 && d < 1200.0;
        for p in two.iter() {
            let z = g.world.footing(p[0], p[1]);
            let (mut x, mut y) = (p[0], p[1]);
            good = good && z >= g.world.water(p[0], p[1]) && !g.world.inside_building(p[0], p[1], z + 10.0, &mut near) && !g.world.collide_circle(&mut x, &mut y, 14.0, z, &mut near);
        }
        if !good {
            continue;
        }
        survival(&mut g).npcs_reset(100 + k);
        let a = stands(&mut g, Level::Elite, two[0], two[1]);
        let b = stands(&mut g, Level::Rookie, two[1], two[0]);
        // is there a line from the one's eyes to any of the other: feet, chest, head?
        let s = survival(&mut g);
        let eye = s.npcs.list[0].eye();
        let to = s.npcs.list[1].place();
        let mut line = false;
        for h in [6.0, 20.0, 33.0, 45.0, 58.0] {
            line = line || g.world.sight_blocked(eye, [to[0], to[1], to[2] + h], &mut near).is_none();
        }
        for _ in 0..90 {
            g.survival.as_mut().unwrap().npcs_alone(&mut g.world);
        }
        let s = survival(&mut g);
        let knows = s.npcs.at(a).map_or(false, |i| s.npcs.list[i].eyes.known.iter().any(|k| k.id == b));
        if line {
            open += 1;
            missed += if knows { 0 } else { 1 };
        } else {
            hidden += 1;
            wrong += if knows { 1 } else { 0 };
        }
    }
    t.line(hidden >= 40 && wrong == 0, &format!("nobody is known through a wall: {} pairs in the town, {} wrong", hidden, wrong));
    t.line(open >= 10 && missed * 5 <= open, &format!("and in the open an elite misses {} of {} (fences, a rise of the ground)", missed, open));
}
