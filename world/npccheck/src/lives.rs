// lives - one NPC alone among the zombies, by the game's whole step: how long it lives, what it dies of, and what it does until then. `npccheck lives SEED
// [MINUTES] [ROLE]`; its level is SEED's place in the list of levels. The player is a ghost that goes where it goes, so that the world is there.

use fang::host::Input;
use fang::math::atan2;
use survival::bag::Stack;
use survival::item;
use survival::needs::End;
use survival::npc::{Level, Nature, Role, ALL_LEVELS};
use survival::npcio::{Controls, View};
use worldlib::survive_npcs::{Driver, Newcomer};

use crate::arena::{goes_to, open_ground};
use crate::{arena, step, survival, Tally, DT};

// By themselves, as the game drives them, in a town where nobody is after them: a builder boards up its house, and a scavenger who begins with nothing finds
// things. (`day` tries every errand by itself, with a driver of its own; this is all of it together.)
pub fn check(t: &mut Tally) {
    let mut g = arena(0.0, 0.0);
    for _ in 0..90 {
        step(&mut g);
    }
    let (x, y) = (g.ch.x, g.ch.y);
    let s = g.survival.as_mut().unwrap();
    s.npcs_reset(5);
    let b = s.npc_spawn(&g.world, Newcomer { role: Role::Builder, nature: Role::Builder.usual(), level: Level::Veteran, band: 0, number: 0, at: [x + 100.0, y, 0.0], indoors: false, yaw: 0.0, kit: true });
    let c = s.npc_spawn(&g.world, Newcomer { role: Role::Scavenger, nature: Role::Scavenger.usual(), level: Level::Regular, band: 0, number: 0, at: [x - 100.0, y, 0.0], indoors: false, yaw: 0.0, kit: false });
    let k = s.npcs.at(b).unwrap();
    s.npcs.list[k].bag.add(item::WOOD, 20);
    s.npcs.list[k].bag.add(item::NAILS, 40);
    let had = s.npcs.list[s.npcs.at(c).unwrap()].bag.list.len();
    let began = g.world.doors.forts.len();
    let mut works = 0;
    let mut wonders = 0;
    let steps = 150 * 30;
    for _ in 0..steps {
        step(&mut g);
        let s = survival(&mut g);
        let n = &s.npcs.list[s.npcs.at(b).unwrap()];
        works += if n.day.busy() { 1 } else { 0 };
        wonders += if n.mood() == "wonders" { 1 } else { 0 };
    }
    let put = g.world.doors.forts.len() - began;
    let s = survival(&mut g);
    let home = s.npcs.list[s.npcs.at(b).unwrap()].day.home_at();
    t.line(home.is_some() && put >= 4, &format!("a builder by itself puts up {} pieces at its house in 150 s, at work {} % of the time", put, works * 100 / steps));
    t.line(wonders * 10 < steps, &format!("and it does not go looking for its own hammer: {} % of the time it looks where a noise was", wonders * 100 / steps));
    let n = &s.npcs.list[s.npcs.at(c).unwrap()];
    t.line(n.bag.list.len() >= had + 2 && n.day.has_looked() > 0, &format!("a scavenger who begins with nothing has {} things more after it, from {} houses", n.bag.list.len() - had, n.day.has_looked()));
    drop(g);
    arms(t);
}

fn stands(_v: &View, _s: &mut Vec<f32>) -> Controls {
    Controls::still()
}

// One with bare hands who sees a foe with a gun from the first moment on goes for the gun that lies to the side, not for the foe.
fn arms(t: &mut Tally) {
    let mut g = arena(0.0, 0.0);
    let at = open_ground(&mut g);
    if !goes_to(&mut g, &at) {
        return t.line(false, "there is open ground");
    }
    let (u, w) = (at.along, [-at.along[1], at.along[0]]);
    let there = Newcomer { role: Role::Fighter, nature: Nature::Hostile, level: Level::Elite, band: 0, number: 0, at: [at.x, at.y, 0.0], indoors: false, yaw: atan2(-u[0] as f32, -u[1] as f32), kit: false };
    let s = g.survival.as_mut().unwrap();
    s.npcs_reset(5);
    s.loot.ground.clear();
    let foe = s.npc_spawn(&g.world, Newcomer { at: [at.x + u[0] * 1200.0, at.y + u[1] * 1200.0, 0.0], kit: true, ..there });
    let one = s.npc_spawn(&g.world, there);
    let k = s.npcs.at(foe).unwrap();
    s.npcs.list[k].driver = Driver::Own(stands, Vec::new());
    let (x, y) = (at.x + w[0] * 350.0, at.y + w[1] * 350.0);
    let _ = s.loot.lay(x, y, g.world.footing(x, y), Stack { item: item::PISTOL, count: 1 }, Vec::new());
    let mut knew = 0.0;
    let mut time = 0.0;
    while time < 12.0 && !s.npcs.list[s.npcs.at(one).unwrap()].view.arm.has_gun {
        s.npcs_alone(&mut g.world);
        time += DT;
        knew += if s.npcs.list[s.npcs.at(one).unwrap()].eyes.known.iter().any(|k| k.id == foe) { DT } else { 0.0 };
    }
    t.line(time < 6.0 && knew > time * 0.6, &format!("one with bare hands and a foe in sight ({} of {} s) goes for the gun that lies to the side", (knew * 10.0).round() / 10.0, (time * 10.0).round() / 10.0));
}

pub fn run(args: &[String]) {
    let seed = args[0].parse::<u32>().unwrap_or(1);
    let minutes = if args.len() > 1 { args[1].parse::<f64>().unwrap_or(12.0) } else { 12.0 };
    let role = if args.len() > 2 { Role::find(&args[2]).unwrap_or(Role::Scavenger) } else { Role::Scavenger };
    let level = ALL_LEVELS[(seed % 4) as usize];
    let mut g = arena(0.0, 0.0);
    let i = Input::idle(DT);
    for _ in 0..90 {
        crate::step(&mut g);
    }
    let (x, y) = (g.ch.x + 40.0 * (seed % 7) as f64, g.ch.y);
    let s = match g.survival.as_mut() {
        Some(s) => s,
        None => return,
    };
    s.npcs_reset(seed);
    let id = s.npc_spawn(&g.world, Newcomer { role: role, nature: role.usual(), level: level, band: 0, number: 0, at: [x, y, 0.0], indoors: false, yaw: seed as f32, kit: true });
    let mut time = 0.0;
    let mut way = 0.0;
    let mut last = [x, y];
    let mut inside = 0.0;
    let mut most = 0;
    let mut end = "lives".to_string();
    while time < minutes * 60.0 {
        g.update(&i);
        g.update_horde(&i);
        time += DT as f64;
        let s = survival(&mut g);
        let k = match s.npcs.at(id) {
            Some(k) => k,
            None => break,
        };
        let n = &s.npcs.list[k];
        let p = n.place();
        way += ((p[0] - last[0]) * (p[0] - last[0]) + (p[1] - last[1]) * (p[1] - last[1])).sqrt();
        last = [p[0], p[1]];
        inside += if n.going.indoors { DT as f64 } else { 0.0 };
        most = most.max(n.bag.list.len());
        if n.dead {
            end = match n.needs.end {
                End::Killed | End::Alive => "killed".to_string(),
                _ => "starved, thirsted or bled".to_string(),
            };
            break;
        }
        g.ch.x = p[0];
        g.ch.y = p[1];
    }
    let s = survival(&mut g);
    let carries: Vec<String> = match s.npcs.at(id) {
        Some(k) => s.npcs.list[k].bag.list.iter().map(|e| format!("{} {}", e.count, survival::item::def(e.item).name)).collect(),
        None => Vec::new(),
    };
    println!("LIVES {} {} {} {} after {} s; {} m, {} % of it indoors; carries {}", seed, level.name(), role.name(), end, time.round() as i32, (way * 0.03).round() as i32, (inside / time.max(1.0) * 100.0).round() as i32, carries.join(", "));
}
