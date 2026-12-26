// lives - one NPC alone among the zombies, by the game's whole step: how long it lives, what it dies of, and what it does until then. `npccheck lives SEED
// [MINUTES] [ROLE]`; its level is SEED's place in the list of levels. The player is a ghost that goes where it goes, so that the world is there.

use fang::host::Input;
use survival::item;
use survival::needs::End;
use survival::npc::{Level, Role, ALL_LEVELS};
use worldlib::survive_npcs::Newcomer;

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
