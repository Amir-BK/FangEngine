// comes - who comes into a game by himself (survive_npccome.rs): the strangers who live there, somebody who comes by where nobody has been near for long, and
// the raids. And `npccheck soak SEED [MINUTES] [foot|car|stands] [hardcore] [off] [who]`: the whole game as it comes, zombies, nights and all, round somebody who
// cannot die and goes about a town and on to the next: whom one meets, and whether anything goes wrong in the long run (tools/npc-arena.sh soak). `off`: without
// NPCs, to compare what a step takes; `who`: everybody who came, and what he was at every ten seconds.

use fang::host::Input;
use fang::math::{atan2, cos, sin};
use fang::rng::Rng;
use survival::mode::{self, Mode};
use survival::needs::Needs;
use survival::npc::{Level, Nature, Role};
use survival::npcio::ZOMBIE;
use worldlib::game::Game;
use worldlib::npcshow::DRAWN;
use worldlib::obstacle::Obstacle;
use worldlib::survive::EventKind;
use worldlib::survive_npccome::{Raid, MOST};
use worldlib::survive_npcs::Newcomer;

use crate::{survival, Tally, DT};

const MET: f64 = 2000.0; // units: whoever was so near has been met
const ON_FOOT: f64 = 140.0; // units a second
const BY_CAR: f64 = 500.0;

// Somebody who came.
struct Guest {
    id: u32,
    role: Role,
    band: u32,
    at: f64,     // when, seconds,
    far: f64,    // how far off,
    shown: bool, // and in the player's sight
    near: f64,   // the nearest it has been to the player
    met: f64,    // when it was so near as to be met; below 0: never
    dead: bool,
    killer: u32,
    told: String, // what it was last seen doing
}

struct Life {
    guests: Vec<Guest>,
    raids: Vec<(f64, u32)>, // when, and which band
    most: usize,            // at a time
    shots: usize,
    lost: f64, // health the player lost to them and to the zombies
    lived: u32, // nights
    slow: Vec<f32>, // what every survival step took, ms
    stuck: Vec<String>,
    idle: Vec<String>, // who stood in one place for two minutes, and what for
    gone: Vec<String>, // who was there in one step and not in the next, where the player could see it
    torn: Vec<String>, // who changed his mind five times within a second
}

fn start(mode: Mode, npcs: bool) -> Game {
    let mut g = Game::with_options(6, true, true, false);
    g.mode = mode;
    g.npcs_on = npcs;
    g.enable_survival();
    let (x, y) = g.start_place();
    g.teleport(x, y, 0.0);
    g
}

// So many minutes, in which `moves` puts the player where he is next. He cannot die.
fn life(g: &mut Game, minutes: f64, moves: &mut dyn FnMut(&mut Game, f64)) -> Life {
    let mut l = Life { guests: Vec::new(), raids: Vec::new(), most: 0, shots: 0, lost: 0.0, lived: 0, slow: Vec::new(), stuck: Vec::new(), idle: Vec::new(), gone: Vec::new(), torn: Vec::new() };
    let mut there: Vec<(u32, [f64; 3])> = Vec::new(); // the living of the last step
    let mut walks: Vec<(u32, [f64; 2], f64, f64)> = Vec::new(); // who, where it was, its age at the last look, how long it has walked since it was there
    let mut since: Vec<f64> = Vec::new(); // and its age when it came there
    let mut minds: Vec<(&'static str, f64, u32)> = Vec::new(); // its mood, and how often that has changed since when
    let mut scratch = Vec::new();
    let i = Input::idle(DT);
    let mut time = 0.0;
    while time < minutes * 60.0 {
        time += DT as f64;
        moves(g, time);
        let s = survival(g);
        l.lost += 100.0 - s.needs.health;
        s.needs = Needs::new();
        s.dead = false;
        g.update(&i);
        let began = std::time::Instant::now();
        g.update_horde(&i);
        l.slow.push((began.elapsed().as_secs_f64() * 1000.0) as f32);
        let (cam, world) = (&g.cam, &g.world);
        let s = match &g.survival {
            Some(s) => s,
            None => return l,
        };
        l.shots += s.events.iter().filter(|e| e.kind == EventKind::NpcShot).count();
        l.most = l.most.max(s.npcs.list.len());
        l.lived = s.night.lived;
        if s.npcs.comes.raids as usize > l.raids.len() {
            l.raids.push((time, s.npcs.comes.raid.map_or(0, |r| r.band)));
        }
        let mut in_sight = |p: [f64; 3]| {
            let (dx, dy) = (p[0] - s.player.x, p[1] - s.player.y);
            let d = (dx * dx + dy * dy).sqrt();
            d < DRAWN && -(dx * sin(cam.yaw) as f64) - dy * cos(cam.yaw) as f64 > 0.8 * d && world.sight_blocked([cam.x, cam.y, cam.alt], [p[0], p[1], p[2] + 45.0], &mut scratch).is_none()
        };
        for o in there.iter() {
            if !s.npcs.list.iter().any(|n| n.id == o.0) && in_sight(o.1) {
                let d = ((o.1[0] - s.player.x) * (o.1[0] - s.player.x) + (o.1[1] - s.player.y) * (o.1[1] - s.player.y)).sqrt();
                l.gone.push(format!("{} vanished in sight, {:.0} m off, at {:.0} s", o.0, d * 0.03, time));
            }
        }
        there.clear();
        for n in s.npcs.list.iter() {
            let p = n.place();
            if !n.dead {
                there.push((n.id, p));
            }
            let (dx, dy) = (p[0] - s.player.x, p[1] - s.player.y);
            let d = (dx * dx + dy * dy).sqrt();
            let k = match l.guests.iter().position(|o| o.id == n.id) {
                Some(k) => k,
                None => {
                    let shown = in_sight(p);
                    l.guests.push(Guest { id: n.id, role: n.role, band: n.band, at: time, far: d, shown: shown, near: d, met: -1.0, dead: false, killer: 0, told: String::new() });
                    walks.push((n.id, [p[0], p[1]], n.age, 0.0));
                    since.push(n.age);
                    minds.push((n.mood(), time, 0));
                    l.guests.len() - 1
                }
            };
            let o = &mut l.guests[k];
            if (time * 30.0) as i64 % 300 == 0 {
                o.told.push_str(&format!("\n        {:4.0} s: {:4.0} m off, {}", time, d * 0.03, s.npc_told(n)));
            }
            if n.dead {
                o.dead = true;
                o.killer = n.killer;
                continue;
            }
            o.near = o.near.min(d);
            if d < MET && o.met < 0.0 {
                o.met = time;
            }
            let m = &mut minds[k];
            if time - m.1 > 1.0 {
                *m = (m.0, time, 0);
            }
            if n.mood() != m.0 {
                m.2 += 1;
                if m.2 == 5 {
                    let near = n.eyes.known.iter().map(|o| format!("{} {:.0} m off", if o.what == ZOMBIE { "a zombie" } else { "somebody" }, ((o.at[0] - p[0]) * (o.at[0] - p[0]) + (o.at[1] - p[1]) * (o.at[1] - p[1])).sqrt() * 0.03)).collect::<Vec<String>>().join(", ");
                    l.torn.push(format!("{} {} {}, {} or {}, health {:.0}, breath {:.0}, {} at {:.0} s", n.id, n.level.name(), n.role.name(), m.0, n.mood(), n.needs.health, n.needs.stamina, near, time));
                }
                m.0 = n.mood();
            }
            // whoever walks for a minute gets somewhere (its age stands still while it sleeps)
            let w = &mut walks[k];
            if (p[0] - w.1[0]) * (p[0] - w.1[0]) + (p[1] - w.1[1]) * (p[1] - w.1[1]) > 60.0 * 60.0 {
                *w = (n.id, [p[0], p[1]], n.age, 0.0);
                since[k] = n.age;
            } else {
                if n.age - since[k] > 120.0 {
                    let goal = n.going.goal.map_or("nowhere".to_string(), |g| format!("{}{}", g.what, if n.going.there { ", there" } else if n.going.lost { ", no way" } else { "" }));
                    l.idle.push(format!("{} {} {} at {} {}, {}, goes to {}, food {:.0} water {:.0}, {} at {:.0} s", n.id, n.role.name(), if n.band == 0 { 0 } else { n.number }, p[0].round(), p[1].round(), n.mood(), goal, n.needs.food, n.needs.water, if n.day.busy() { "busy" } else { "idle" }, time));
                    since[k] = 1.0e9;
                }
                w.3 += if n.controls.ahead != 0.0 || n.controls.aside != 0.0 { n.age - w.2 } else { 0.0 };
                w.2 = n.age;
                if w.3 > 60.0 {
                    l.stuck.push(format!("{} {} at {} {}, {}", n.id, n.role.name(), p[0].round(), p[1].round(), n.mood()));
                    w.3 = -1.0e9;
                }
            }
        }
    }
    l
}

pub fn run(t: &mut Tally) {
    let mut stands = |_: &mut Game, _: f64| {};
    let l = life(&mut start(mode::ARCADE, true), 20.0, &mut stands);
    let came = l.guests.iter().fold(1.0e9, |a: f64, o| a.min(o.at));
    let first = l.guests.iter().filter(|o| o.met >= 0.0).fold(1.0e9, |a: f64, o| a.min(o.met));
    t.line(came < 345.0 && first < 900.0, &format!("arcade: where nobody lives somebody turns up after {} s, and somebody has come near after {} s", came.round(), first.round()));
    let early = l.guests.iter().filter(|o| o.role == Role::Bandit && o.at < 900.0 && o.near < 2600.0).count();
    t.line(early == 0, "and no bandit comes by before the first raid is due");
    let shown = l.guests.iter().filter(|o| o.shown || o.far < 1500.0).count();
    t.line(l.guests.len() > 2 && shown == 0, &format!("{} came in 20 minutes, out of sight and not nearer than {} m", l.guests.len(), (l.guests.iter().fold(1.0e9, |a: f64, o| a.min(o.far)) * 0.03).round()));
    let (at, band) = if l.raids.len() > 0 { l.raids[0] } else { (0.0, 0) };
    let near = l.guests.iter().filter(|o| o.band == band).fold(1.0e9, |a: f64, o| a.min(o.near));
    t.line(l.raids.len() == 1 && at > 899.0 && at < 960.0 && near < 1300.0, &format!("a raid sets out after {} s and comes as near as {} m", at.round(), (near * 0.03).round()));
    t.line(l.most <= MOST && l.stuck.len() == 0, &format!("never more than {} at a time ({}), and whoever walks gets somewhere", MOST, l.most));
    t.line(l.gone.len() == 0, &format!("nobody vanishes where the player can see it ({})", l.gone.join("; ")));
    t.line(l.torn.len() == 0, &format!("and nobody is of two minds, five times in a second ({})", l.torn.join("; ")));
    full(t);
    let h = life(&mut start(mode::HARDCORE, true), 20.0, &mut stands);
    t.line(h.raids.len() == 0 && h.guests.len() < l.guests.len(), &format!("hardcore: no raid, and {} came in 20 minutes", h.guests.len()));
    let mut g = start(mode::ARCADE, true);
    survival(&mut g).foes.nobody = true;
    let e = life(&mut g, 17.0, &mut stands);
    t.line(e.guests.len() == 0 && e.raids.len() == 0, "where nobody is wanted (the test map) nobody comes");
}

// With as many as there may be, all of them far off and asleep, others come all the same, and the farthest make room for them.
fn full(t: &mut Tally) {
    let mut g = start(mode::ARCADE, true);
    let mut stands = |_: &mut Game, _: f64| {};
    life(&mut g, 0.1, &mut stands);
    let (x, y) = (g.ch.x, g.ch.y);
    if let Some(s) = g.survival.as_mut() {
        for k in 0..MOST {
            let (turn, far) = (k as f32 * 0.26, 4300.0 + 20.0 * k as f64);
            let at = [x + cos(turn) as f64 * far, y + sin(turn) as f64 * far, 0.0];
            s.npc_spawn(&g.world, Newcomer { role: Role::Scavenger, nature: Nature::Wary, level: Level::Rookie, band: 0, number: 0, at: at, indoors: false, yaw: 0.0, kit: true });
        }
    }
    let a = life(&mut g, 6.5, &mut stands);
    let company = a.guests.len() as i32 - MOST as i32;
    if let Some(s) = g.survival.as_mut() {
        s.command("npc", "raid");
    }
    let b = life(&mut g, 0.5, &mut stands);
    t.line(company > 0 && a.most <= MOST && b.most <= MOST, &format!("where {} sleep far off somebody comes by all the same: {} came", MOST, company));
    t.line(b.raids.len() == 1 && a.gone.len() + b.gone.len() == 0, "and a raid does; who makes room for them is not seen to go");
    // a band that has given up, in plain sight a hundred metres off
    let mut g = start(mode::ARCADE, true);
    life(&mut g, 0.1, &mut stands);
    let mut scratch = Vec::new();
    let mut open = None;
    for k in 0..240 {
        let (turn, far) = (k as f32 * 0.105, 2800.0 + 300.0 * (k / 60) as f64);
        let (x, y) = (g.ch.x + cos(turn) as f64 * far, g.ch.y + sin(turn) as f64 * far);
        let z = g.world.footing(x, y);
        let clear = |up: f64, near: &mut Vec<Obstacle>| g.world.sight_blocked([g.ch.x, g.ch.y, g.ch.z + 70.0], [x, y, z + up], near).is_none();
        if open.is_none() && z >= g.world.water(x, y) && !g.world.inside_building(x, y, z + 10.0, &mut scratch) && clear(15.0, &mut scratch) && clear(60.0, &mut scratch) {
            open = Some([x, y, 0.0]);
        }
    }
    let at = match open {
        Some(p) => p,
        None => return t.line(false, "there is a place in plain sight"),
    };
    let mut looks = |g: &mut Game, _: f64| g.boom.yaw = atan2((g.ch.x - at[0]) as f32, (g.ch.y - at[1]) as f32);
    life(&mut g, 0.05, &mut looks);
    if let Some(s) = g.survival.as_mut() {
        s.npc_spawn(&g.world, Newcomer { role: Role::Bandit, nature: Nature::Hostile, level: Level::Rookie, band: 77, number: 0, at: at, indoors: false, yaw: 0.0, kit: false });
        s.npcs.comes.raid = Some(Raid { band: 77, left: -6.0 });
    }
    let c = life(&mut g, 0.05, &mut looks);
    let there = survival(&mut g).npcs.list.len();
    let mut away = |g: &mut Game, _: f64| g.boom.yaw = atan2((at[0] - g.ch.x) as f32, (at[1] - g.ch.y) as f32);
    let d = life(&mut g, 0.05, &mut away);
    let left = survival(&mut g).npcs.list.len();
    t.line(there == 1 && left == 0 && c.gone.len() + d.gone.len() == 0, &format!("a band that gives up goes when the player looks away ({} there while he looks, {} after; {})", there, left, c.gone.join("; ")));
}

pub fn soak(args: &[String]) {
    let seed = args[0].parse::<u32>().unwrap_or(1);
    let minutes = if args.len() > 1 { args[1].parse::<f64>().unwrap_or(20.0) } else { 20.0 };
    let speed = if args.iter().any(|a| a == "car") { BY_CAR } else if args.iter().any(|a| a == "stands") { 0.0 } else { ON_FOOT };
    let mode = if args.iter().any(|a| a == "hardcore") { mode::HARDCORE } else { mode::ARCADE };
    let mut g = start(mode, !args.iter().any(|a| a == "off"));
    let mut dice = Rng::new(seed.wrapping_mul(7919) | 1);
    let (x, y) = g.start_place();
    let mut town = [x, y];
    let mut to = town;
    let mut stays: f64 = 20.0;
    let mut places = 0;
    let mut been: Vec<[f64; 2]> = vec![town];
    // Eight places in a town, some time at each, and on to the nearest town that is new.
    let mut goes = |g: &mut Game, _: f64| {
        let (dx, dy) = (to[0] - g.ch.x, to[1] - g.ch.y);
        let d = (dx * dx + dy * dy).sqrt();
        if d > 30.0 {
            // (through everything)
            g.ch.x += dx / d * speed * DT as f64;
            g.ch.y += dy / d * speed * DT as f64;
            g.boom.yaw = atan2(-dx as f32, -dy as f32);
            return;
        }
        stays -= DT as f64;
        if stays > 0.0 {
            return;
        }
        places += 1;
        if places % 8 == 0 {
            for t in g.towns_near().iter() {
                if !been.iter().any(|b| (b[0] - t.1).abs() + (b[1] - t.2).abs() < 100.0) {
                    town = [t.1, t.2];
                    been.push(town);
                    break;
                }
            }
        }
        to = [town[0] + (dice.next_f32() as f64 - 0.5) * 5000.0, town[1] + (dice.next_f32() as f64 - 0.5) * 5000.0];
        stays = 10.0 + 30.0 * dice.next_f32() as f64;
    };
    let l = life(&mut g, minutes, &mut goes);
    let met = |r: Role| l.guests.iter().filter(|o| o.met >= 0.0 && o.role == r).count();
    let first = l.guests.iter().filter(|o| o.met >= 0.0).fold(1.0e9, |a: f64, o| a.min(o.met));
    let (dead, by) = (l.guests.iter().filter(|o| o.dead).count(), l.guests.iter().filter(|o| o.dead && o.killer > 1).count());
    let mut order = l.slow.clone();
    order.sort_by(|a, b| a.total_cmp(b));
    let all: f64 = l.slow.iter().map(|v| *v as f64).sum();
    println!(
        "{:3} {} {} min, {}: {} raids, {} came, at most {} at a time; met {} scavengers, {} builders, {} bandits, the first after {} s; {} dead, {} by others; {} shots; the player lost {:.0} health; a step {:.3} ms, one in a thousand over {:.1}, the worst {:.1}; got nowhere: {}, stood about: {}, vanished in sight: {}, of two minds: {}{}",
        seed, mode.key, minutes, if speed == BY_CAR { "by car" } else if speed == 0.0 { "standing" } else { "on foot" }, l.raids.len(), l.guests.len(), l.most, met(Role::Scavenger), met(Role::Builder), met(Role::Bandit),
        if first < 1.0e8 { format!("{}", first.round()) } else { "-".to_string() }, dead, by, l.shots, l.lost, all / l.slow.len() as f64, order[order.len() - 1 - order.len() / 1000], order[order.len() - 1], l.stuck.len(), l.idle.len(), l.gone.len(), l.torn.len(),
        l.stuck.iter().chain(l.idle.iter()).chain(l.gone.iter()).chain(l.torn.iter()).map(|w| format!("\n    {}", w)).collect::<Vec<String>>().join("")
    );
    if args.iter().any(|a| a == "who") {
        for o in l.guests.iter() {
            println!("    {} {} of band {} came after {:.0} s {:.0} m off, was as near as {:.0} m{}", o.id, o.role.name(), o.band, o.at, o.far * 0.03, o.near * 0.03, o.told);
        }
    }
    if l.most > MOST {
        println!("FAIL  too many at a time");
        std::process::exit(1);
    }
}
