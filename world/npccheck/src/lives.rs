// lives - one NPC alone among the zombies, by the game's whole step: how long it lives, what it dies of, and what it does until then. `npccheck lives SEED
// [MINUTES] [ROLE] [watch]`; its level is SEED's place in the list of levels. The player is a ghost that goes where it goes, so that the world is there.

use fang::host::Input;
use fang::math::atan2;
use survival::bag::Stack;
use survival::item;
use survival::needs::End;
use survival::npc::{Level, Nature, Role, ALL_LEVELS};
use survival::npcio::{Controls, View, ZOMBIE};
use worldlib::survive::EventKind;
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
    pair(t);
    timber(t);
    arms(t);
    thirst(t);
}

// Two who go together: the second keeps near the first, and finds things for itself all the same.
fn pair(t: &mut Tally) {
    let mut g = arena(0.0, 0.0);
    for _ in 0..90 {
        step(&mut g);
    }
    let (x, y) = (g.ch.x, g.ch.y);
    let s = g.survival.as_mut().unwrap();
    s.npcs_reset(5);
    let mut ids = [0; 2];
    for k in 0..2 {
        let at = [x + 60.0 * k as f64, y, 0.0];
        ids[k] = s.npc_spawn(&g.world, Newcomer { role: Role::Scavenger, nature: Nature::Friendly, level: Level::Regular, band: 1, number: k as u8, at: at, indoors: false, yaw: 0.0, kit: false });
    }
    let had = [0, 1].map(|k: usize| s.npcs.list[s.npcs.at(ids[k]).unwrap()].bag.list.len());
    let steps = 200 * 30;
    let (mut apart, mut most, mut works, mut walked, mut far) = (0.0, 0.0, 0, 0.0, 0.0);
    let mut last = [x, y];
    let mut begun = [x, y];
    for k in 0..steps {
        step(&mut g);
        let s = survival(&mut g);
        let (a, b) = (s.npcs.list[s.npcs.at(ids[0]).unwrap()].place(), &s.npcs.list[s.npcs.at(ids[1]).unwrap()]);
        let p = b.place();
        let d = ((a[0] - p[0]) * (a[0] - p[0]) + (a[1] - p[1]) * (a[1] - p[1])).sqrt();
        apart += d;
        most = f64::max(most, d);
        works += if b.day.busy() { 1 } else { 0 };
        walked += ((last[0] - p[0]) * (last[0] - p[0]) + (last[1] - p[1]) * (last[1] - p[1])).sqrt();
        last = [p[0], p[1]];
        if k % 300 == 299 {
            // (as the crow flies, every ten seconds: whoever goes out and back walks far and gets nowhere)
            far += ((begun[0] - p[0]) * (begun[0] - p[0]) + (begun[1] - p[1]) * (begun[1] - p[1])).sqrt();
            begun = last;
        }
    }
    let s = survival(&mut g);
    let more = [0, 1].map(|k: usize| s.npcs.list[s.npcs.at(ids[k]).unwrap()].bag.list.len() - had[k]);
    let apart = apart / steps as f64;
    t.line(
        more[0] >= 2 && more[1] >= 2 && apart < 700.0,
        &format!("two who go together have {} and {} things more, {} m apart on average and {} at most", more[0], more[1], (apart * 0.03).round(), (most * 0.03).round()),
    );
    t.line(walked > 0.0, &format!("the second is at work {} % of the time, walks {} m and gets {} m", works * 100 / steps, (walked * 0.03).round(), (far * 0.03).round()));
}

// A builder whose wood and nails are gone gets more as a player would, out of furniture, and boards on with it; and it moves into no house that somebody else
// has boarded up.
fn timber(t: &mut Tally) {
    let mut g = arena(0.0, 0.0);
    for _ in 0..90 {
        step(&mut g);
    }
    let there = Newcomer { role: Role::Builder, nature: Nature::Friendly, level: Level::Regular, band: 0, number: 0, at: [g.ch.x + 100.0, g.ch.y, 0.0], indoors: false, yaw: 0.0, kit: true };
    let s = g.survival.as_mut().unwrap();
    s.npcs_reset(5);
    let one = s.npc_spawn(&g.world, there);
    let k = s.npcs.at(one).unwrap();
    s.npcs.list[k].bag.spend(item::WOOD, 99);
    s.npcs.list[k].bag.spend(item::NAILS, 99);
    let none = s.npcs.list[k].bag.count(item::WOOD) + s.npcs.list[k].bag.count(item::NAILS);
    let mut time = 0.0;
    let mut first = 0.0;
    let mut blows = 0;
    let mut tool = true;
    while time < 300.0 {
        step(&mut g);
        time += DT;
        let s = survival(&mut g);
        let n = &s.npcs.list[s.npcs.at(one).unwrap()];
        let struck = s.events.iter().filter(|e| e.kind == EventKind::Chop).count();
        tool = tool && (struck == 0 || !survival::weapon::def(n.hands.weapon).gun);
        blows += struck;
        if first == 0.0 && g.world.doors.forts.len() > 0 {
            first = time;
        }
    }
    let broken = g.world.doors.wrecks.iter().filter(|w| w.left <= 0.0).count();
    let boards = g.world.doors.forts.len();
    t.line(none == 0 && broken >= 4 && blows >= broken * 4 && tool, &format!("a builder without wood breaks up {} pieces of furniture with {} blows, a tool in its hand", broken, blows));
    t.line(boards >= 3 && first > 20.0, &format!("and boards up {} openings of its house with that, the first after {} s", boards, first.round()));
    let s = g.survival.as_mut().unwrap();
    let home = s.npcs.list[s.npcs.at(one).unwrap()].day.home_at();
    let other = s.npc_spawn(&g.world, there);
    let mut far = 0.0;
    for _ in 0..90 {
        step(&mut g);
        let s = survival(&mut g);
        if let (Some(a), Some(b)) = (home, s.npcs.list[s.npcs.at(other).unwrap()].day.home_at()) {
            far = ((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1])).sqrt();
        }
    }
    t.line(home.is_some() && far > 200.0, &format!("another builder leaves that house alone and settles {} m from it", (far * 0.03).round()));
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

// Dry food is no help to one who is thirsty and full: it does not stand there about to eat (one did until it died of thirst), but takes the water that lies
// there, however many crackers it carries, and drinks it.
fn thirst(t: &mut Tally) {
    let mut g = arena(0.0, 0.0);
    let at = open_ground(&mut g);
    if !goes_to(&mut g, &at) {
        return t.line(false, "there is open ground");
    }
    let s = g.survival.as_mut().unwrap();
    s.npcs_reset(5);
    s.loot.ground.clear();
    let one = s.npc_spawn(&g.world, Newcomer { role: Role::Scavenger, nature: Nature::Wary, level: Level::Regular, band: 0, number: 0, at: [at.x, at.y, 0.0], indoors: false, yaw: 0.0, kit: false });
    let k = s.npcs.at(one).unwrap();
    s.npcs.list[k].bag.add(item::CRACKERS, 5);
    s.npcs.list[k].needs.water = 15.0;
    let dry = s.npcs.list[k].bag.count(item::CRACKERS);
    let (x, y) = (at.x + at.along[0] * 350.0, at.y + at.along[1] * 350.0);
    let _ = s.loot.lay(x, y, g.world.footing(x, y), Stack { item: item::WATER, count: 1 }, Vec::new());
    let mut time = 0.0;
    while time < 20.0 && s.npcs.list[s.npcs.at(one).unwrap()].needs.water < 45.0 {
        s.npcs_alone(&mut g.world);
        time += DT;
    }
    let n = &s.npcs.list[s.npcs.at(one).unwrap()];
    t.line(
        dry == 5 && time < 12.0 && n.bag.count(item::CRACKERS) == 5,
        &format!("a thirsty one with {} crackers eats none of them, fetches the water and has drunk it after {} s", dry, time.round()),
    );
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
    let watch = args.iter().any(|a| a == "watch");
    let (mut stood, mut since, mut longest, mut what) = ([x, y], 0.0, 0.0, String::new()); // the longest it was in one place, and what for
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
                End::Killed | End::Alive => "killed",
                End::Thirst => "died of thirst",
                End::Hunger => "starved",
                End::Bleeding => "bled to death",
                End::Drowned => "drowned",
            }
            .to_string();
            break;
        }
        if (p[0] - stood[0]).abs() + (p[1] - stood[1]).abs() > 80.0 {
            stood = [p[0], p[1]];
            since = time;
        } else if time - since > longest {
            longest = time - since;
            let goal = n.going.goal.map_or("nowhere".to_string(), |g| format!("{}{}", g.what, if n.going.there { ", there" } else if n.going.lost { ", no way" } else { "" }));
            what = format!("{}, goes to {}, food {:.0} water {:.0}, {} until {:.0} s", n.mood(), goal, n.needs.food, n.needs.water, if n.day.busy() { "busy" } else { "idle" }, time);
        }
        if watch && (time * 30.0).round() as i64 % 30 == 0 {
            let zombies: Vec<String> = n.view.known.iter().filter(|o| o.what == ZOMBIE).map(|o| format!("{:.0}", o.distance)).collect();
            let places: Vec<String> = n.view.places.iter().filter(|p| p.what != 0).map(|p| format!("{}#{} {:.0} {:.2}", p.what, p.id % 1000, p.distance, p.worth)).collect();
            let goal = n.going.goal.map_or("nowhere".to_string(), |g| format!("{}#{}{}", g.what, g.id % 1000, if n.going.there { " there" } else if n.going.lost { " no way" } else { "" }));
            println!(
                "    {:4.0} s: at {:.0} {:.0} {:.0}, {} {}, health {:.0} food {:.0} water {:.0} bleeds {}, {}{}, to {} ({:.0}), zombies at [{}], could go to [{}]",
                time, p[0], p[1], p[2], n.mood(), survival::weapon::def(n.hands.weapon).name, n.needs.health, n.needs.food, n.needs.water, n.needs.bleeding,
                if n.going.indoors { "in a house" } else { "outside" }, if n.day.busy() { ", busy" } else { "" }, goal, n.going.left, zombies.join(" "), places.join(", ")
            );
        }
        g.ch.x = p[0];
        g.ch.y = p[1];
    }
    let s = survival(&mut g);
    let carries: Vec<String> = match s.npcs.at(id) {
        Some(k) => s.npcs.list[k].bag.list.iter().map(|e| format!("{} {}", e.count, survival::item::def(e.item).name)).collect(),
        None => Vec::new(),
    };
    println!("LIVES {} {} {} {} after {} s; {} m, {} % of it indoors; stood {} s at most ({}); carries {}", seed, level.name(), role.name(), end, time.round() as i32, (way * 0.03).round() as i32, (inside / time.max(1.0) * 100.0).round() as i32, longest.round(), what, carries.join(", "));
}
