// arena - NPCs against each other, to see what the numbers of a level are worth (docs/design/npcs.md, "Trying them out"): duels, a lone one against a band,
// last one standing. Nothing is drawn, and the player is a ghost that only keeps the world loaded. Every fight has dice of its own, from its number: the
// same table comes out however many run side by side. tools/npc-arena.sh starts the parts and puts their tables together.

use fang::host::Input;
use survival::bag::Stack;
use survival::item::{self, ItemId};
use survival::npc::{Level, Mix, Nature, Role, Skills, ALL_LEVELS};
use survival::npcio::{Controls, View};
use worldlib::game::Game;
use worldlib::survive::EventKind;
use worldlib::survive_npcs::{Circle, Driver, Newcomer, Npc, STEP};

use crate::{arena, step, survival, Tally};

const M: f64 = 1.0 / 0.03; // game units in a metre
const FIRST: [f64; 2] = [0.0, 0.0]; // the town round the start

// Somewhere to fight: its middle, and which way the two sides stand from it.
#[derive(Clone, Copy)]
pub struct Ground {
    pub x: f64,
    pub y: f64,
    pub along: [f64; 2],
}

// The runway of an airfield: level, and nothing to hide behind.
pub fn open_ground(g: &mut Game) -> Ground {
    match g.world.airfield_near(FIRST[0], FIRST[1]) {
        Some(a) => Ground { x: a.cx, y: a.cy, along: [a.dx, a.dy] },
        None => Ground { x: 0.0, y: 0.0, along: [1.0, 0.0] },
    }
}

pub fn town_ground(_g: &mut Game) -> Ground {
    Ground { x: FIRST[0], y: FIRST[1], along: [1.0, 0.0] }
}

// The world round it is there. False: it did not come.
pub fn goes_to(g: &mut Game, at: &Ground) -> bool {
    g.teleport(at.x, at.y, 0.0);
    let (cx, cy) = ((at.x / 1000.0).floor() as i32, (at.y / 1000.0).floor() as i32);
    for _ in 0..600 {
        step(g);
        let mut all = true;
        for dy in -4..5 {
            for dx in -4..5 {
                all = all && g.world.has(cx + dx, cy + dy);
            }
        }
        if all {
            return true;
        }
    }
    false
}

// What one side brings: a level for each, and what they carry (None: what one of their level has).
pub struct Side {
    pub levels: Vec<Level>,
    pub gun: Option<ItemId>,
}

pub struct Fight {
    pub metres: f64,
    pub flying: bool,
    pub limit: f64, // seconds
    pub seed: u32,
    pub prey: Option<fn(&View, &mut Vec<f32>) -> Controls>, // what the first side does instead of fighting
    pub bandits: bool, // the second side are bandits, who may run; otherwise everybody fights to the end
}

#[derive(Clone, Copy)]
pub struct Outcome {
    pub winner: i32, // 0 or 1; -1 nobody
    pub time: f64,
    pub shots: [f64; 2],
    pub hits: [f64; 2],
    pub left: [f64; 2], // of the health it began with, 0..1
}

fn rounds_for(gun: ItemId) -> (ItemId, u16) {
    let d = survival::weapon::def(item::def(gun).weapon);
    (d.ammo, d.magazine * 5)
}

pub fn fight(g: &mut Game, at: &Ground, sides: &[Side; 2], f: &Fight) -> Outcome {
    fight_watched(g, at, sides, f, &mut |_| {})
}

// Stands there and does nothing, or walks up and down across.
fn idle(_v: &View, _s: &mut Vec<f32>) -> Controls {
    Controls::still()
}

fn strolls(v: &View, s: &mut Vec<f32>) -> Controls {
    s[0] += v.dt;
    let mut c = Controls::still();
    c.walk(if (s[0] / 3.0).floor() as i32 % 2 == 0 { 1.5708 } else { -1.5708 }, 1.0);
    c
}

// The same, and `each` is shown everybody who is alive after every step.
pub fn fight_watched(g: &mut Game, at: &Ground, sides: &[Side; 2], f: &Fight, each: &mut dyn FnMut(&Npc)) -> Outcome {
    let s = match g.survival.as_mut() {
        Some(s) => s,
        None => return Outcome { winner: -1, time: 0.0, shots: [0.0; 2], hits: [0.0; 2], left: [0.0; 2] },
    };
    s.npcs_reset(f.seed);
    s.ballistics = f.flying;
    let mut of: Vec<(u32, usize)> = Vec::new(); // whose side a number is on
    for k in 0..2 {
        let away = if k == 0 { -0.5 } else { 0.5 };
        let n = sides[k].levels.len();
        for i in 0..n {
            let out = (i as f64 - (n as f64 - 1.0) * 0.5) * 70.0;
            let x = at.x + at.along[0] * away * f.metres * M - at.along[1] * out;
            let y = at.y + at.along[1] * away * f.metres * M + at.along[0] * out;
            let (dx, dy) = (-at.along[0] * away, -at.along[1] * away);
            let yaw = fang::math::atan2(-(dx as f32), -(dy as f32));
            let role = if k == 1 && f.bandits { Role::Bandit } else { Role::Fighter };
            let id = s.npc_spawn(&g.world, Newcomer { role: role, nature: Nature::Hostile, level: sides[k].levels[i], band: k as u32 + 1, number: i as u8, at: [x, y, 0.0], indoors: false, yaw: yaw, kit: sides[k].gun.is_none() });
            if let Some(gun) = sides[k].gun {
                s.npc_gives(id, &[(gun, 1), rounds_for(gun), (item::KNIFE, 1), (item::BANDAGE, 2)]);
            }
            if let (0, Some(how), Some(at)) = (k, f.prey, s.npcs.at(id)) {
                s.npcs.list[at].driver = Driver::Own(how, vec![0.0]);
            }
            of.push((id, k));
        }
    }
    let mut o = Outcome { winner: -1, time: 0.0, shots: [0.0; 2], hits: [0.0; 2], left: [0.0; 2] };
    while o.time < f.limit {
        s.npcs_alone(&mut g.world);
        o.time += STEP;
        for e in s.events.iter() {
            if e.kind != EventKind::NpcShot && e.kind != EventKind::NpcHurt {
                continue;
            }
            // whose it is: the one that stands there
            let mut near = 1.0e9;
            let mut side = 0;
            for n in s.npcs.list.iter() {
                let p = n.place();
                let d = (p[0] - e.x) * (p[0] - e.x) + (p[1] - e.y) * (p[1] - e.y);
                if d < near {
                    near = d;
                    side = side_of(&of, n.id);
                }
            }
            if e.kind == EventKind::NpcShot {
                o.shots[side] += 1.0;
            } else {
                o.hits[1 - side] += 1.0;
            }
        }
        let mut up = [0, 0];
        o.left = [0.0; 2];
        for n in s.npcs.list.iter() {
            if !n.dead {
                each(n);
                let k = side_of(&of, n.id);
                up[k] += 1;
                o.left[k] += n.needs.health / 100.0 / sides[k].levels.len() as f64;
            }
        }
        if up[0] == 0 || up[1] == 0 {
            o.winner = if up[0] > 0 { 0 } else if up[1] > 0 { 1 } else { -1 };
            return o;
        }
    }
    o
}

fn side_of(of: &Vec<(u32, usize)>, id: u32) -> usize {
    for o in of.iter() {
        if o.0 == id {
            return o.1;
        }
    }
    0
}

// ---- duels -------------------------------------------------------------------------------------------------------------------------------------

pub const GUNS: [(&str, ItemId, [f64; 3]); 6] = [
    ("pistol", item::PISTOL, [10.0, 25.0, 45.0]),
    ("shotgun", item::SHOTGUN, [8.0, 16.0, 25.0]),
    ("smg", item::SMG, [10.0, 25.0, 45.0]),
    ("ak", item::AK, [15.0, 40.0, 80.0]),
    ("rifle", item::RIFLE, [20.0, 45.0, 80.0]),
    ("mosin", item::MOSIN, [25.0, 55.0, 90.0]),
];
const PAIRS: [(usize, usize); 4] = [(0, 1), (1, 2), (2, 3), (0, 3)];

pub struct Cell {
    pub won: f64, // the share the better one won; a draw is half
    pub drawn: f64,
    pub time: f64,
    pub hit: [f64; 2], // hits for a shot
}

pub fn duel(g: &mut Game, at: &Ground, pair: (usize, usize), gun: ItemId, metres: f64, flying: bool, times: u32) -> Cell {
    let mut c = Cell { won: 0.0, drawn: 0.0, time: 0.0, hit: [0.0; 2] };
    let mut shots = [0.0f64; 2];
    for k in 0..times {
        // (each stands on either end in turn)
        let better = (k % 2) as usize;
        let mut levels = [ALL_LEVELS[pair.0], ALL_LEVELS[pair.0]];
        levels[better] = ALL_LEVELS[pair.1];
        let sides = [Side { levels: vec![levels[0]], gun: Some(gun) }, Side { levels: vec![levels[1]], gun: Some(gun) }];
        let o = fight(g, at, &sides, &Fight { metres: metres, flying: flying, limit: 90.0, seed: 1000 + k * 77 + metres as u32, prey: None, bandits: false });
        if o.winner == better as i32 {
            c.won += 1.0;
        } else if o.winner < 0 {
            c.won += 0.5;
            c.drawn += 1.0;
        }
        c.time += o.time;
        c.hit[0] += o.hits[1 - better];
        c.hit[1] += o.hits[better];
        shots[0] += o.shots[1 - better];
        shots[1] += o.shots[better];
    }
    let n = times.max(1) as f64;
    c.won /= n;
    c.drawn /= n;
    c.time /= n;
    c.hit = [c.hit[0] / shots[0].max(1.0), c.hit[1] / shots[1].max(1.0)];
    c
}

// `npccheck duels GUN straight|flying open|town [TIMES]`: a row for each distance.
pub fn duels(args: &[String]) {
    let gun = GUNS.iter().find(|g| g.0 == args[0]).copied().unwrap_or(GUNS[0]);
    let flying = args.len() > 1 && args[1] == "flying";
    let town = args.len() > 2 && args[2] == "town";
    let times = if args.len() > 3 { args[3].parse::<u32>().unwrap_or(16) } else { 16 };
    let mut g = arena(0.0, 0.0);
    let at = if town { town_ground(&mut g) } else { open_ground(&mut g) };
    if !goes_to(&mut g, &at) {
        println!("no ground to fight on");
        return;
    }
    for metres in gun.2 {
        let mut line = format!("{:<10} {:<8} {:<4} {:>3} m", gun.0, if flying { "flying" } else { "straight" }, if town { "town" } else { "open" }, metres as i32);
        for p in PAIRS {
            let c = duel(&mut g, &at, p, gun.1, metres, flying, times);
            line.push_str(&format!(" | {:>3} {:>2}s {:>2}:{:<2}", (c.won * 100.0).round() as i32, c.time.round() as i32, (c.hit[0] * 100.0).round() as i32, (c.hit[1] * 100.0).round() as i32));
        }
        println!("{}", line);
    }
}

// ---- one against a band --------------------------------------------------------------------------------------------------------------------------

// `npccheck bands LEVEL straight|flying open|town [TIMES]`: how often a lone one of a level, with what such a one carries, outlives a band. LEVEL may be `stands` or
// `strolls`: one that does nothing about it, or walks to and fro. The seconds then say how long somebody has who is caught in the open.
pub fn bands(args: &[String]) {
    let level = Level::find(&args[0]).unwrap_or(Level::Regular);
    let prey: Option<fn(&View, &mut Vec<f32>) -> Controls> = if args[0] == "stands" { Some(idle) } else if args[0] == "strolls" { Some(strolls) } else { None };
    let flying = args.len() > 1 && args[1] == "flying";
    let town = args.len() > 2 && args[2] == "town";
    let times = if args.len() > 3 { args[3].parse::<u32>().unwrap_or(12) } else { 12 };
    // (as they come in the game: they may run, and who is still alive after two minutes has got rid of them)
    let bandits = args.len() > 4 && args[4] == "bandits";
    let mut g = arena(0.0, 0.0);
    let at = if town { town_ground(&mut g) } else { open_ground(&mut g) };
    if !goes_to(&mut g, &at) {
        println!("no ground to fight on");
        return;
    }
    for nights in [0, 3, 7] {
        let mut line = format!("{:<8} {:<8} {:<4} night {}", args[0], if flying { "flying" } else { "straight" }, if town { "town" } else { "open" }, nights);
        for size in 1..6 {
            let mut won = 0.0;
            let mut time = 0.0;
            let mut runs = 0.0;
            for k in 0..times {
                let mut dice = fang::rng::Rng::new(5000 + k * 131 + size as u32);
                let mut band: Vec<Level> = Vec::new();
                for i in 0..size {
                    band.push(survival::npc::of_group(nights, i, size, dice.next_f32() as f64));
                }
                let mut ran = false;
                let o = fight_watched(&mut g, &at, &[Side { levels: vec![level], gun: None }, Side { levels: band, gun: None }], &Fight { metres: 40.0, flying: flying, limit: 120.0, seed: 9000 + k * 53 + size as u32, prey: prey, bandits: bandits }, &mut |n| ran = ran || n.band == 2 && n.mood() == "flees");
                won += if o.winner == 0 { 1.0 } else if o.winner < 0 { if bandits { 1.0 } else { 0.5 } } else { 0.0 };
                time += o.time;
                runs += ran as u32 as f64;
            }
            line.push_str(&format!(" | {} : {:>3} % {:>3} s", size, (won * 100.0 / times as f64).round() as i32, (time / times as f64).round() as i32));
            if bandits {
                line.push_str(&format!(", {:>3} % run", (runs * 100.0 / times as f64).round() as i32));
            }
        }
        println!("{}", line);
    }
}

// ---- last one standing -------------------------------------------------------------------------------------------------------------------------

// What lies about for a round: two places for each who plays, with a gun and its rounds, and at every third a bandage and something to strike with.
fn scatter(g: &mut Game, at: &Ground, count: usize, dice: &mut fang::rng::Rng) {
    let guns: [ItemId; 8] = [item::PISTOL, item::PISTOL, item::SHOTGUN, item::SMG, item::SMG, item::AK, item::RIFLE, item::MOSIN];
    let mut near = Vec::new();
    let mut lain = 0;
    for _ in 0..4000 {
        if lain >= count * 2 {
            return;
        }
        let (a, r) = (dice.next_f32() * fang::math::TWO_PI, 2300.0 * (dice.next_f32() as f64).sqrt());
        let (x, y) = (at.x + fang::math::cos(a) as f64 * r, at.y + fang::math::sin(a) as f64 * r);
        let z = g.world.footing(x, y);
        let (mut fx, mut fy) = (x, y);
        if g.world.water_over(x, y) > 0.0 || g.world.inside_building(x, y, z + 10.0, &mut near) || g.world.collide_circle(&mut fx, &mut fy, 20.0, z, &mut near) {
            continue;
        }
        let gun = guns[(dice.next_u32() % 8) as usize];
        let d = survival::weapon::def(item::def(gun).weapon);
        let mut what = vec![(gun, 1), (d.ammo, d.magazine * 3)];
        if lain % 3 == 0 {
            what.push((item::BANDAGE, 1));
            what.push((if lain % 2 == 0 { item::BAT } else { item::HATCHET }, 1));
        }
        for (k, w) in what.iter().enumerate() {
            let _ = survival(g).loot.lay(x + 9.0 * k as f64, y, z, Stack { item: w.0, count: w.1 }, Vec::new());
        }
        lain += 1;
    }
}

// `npccheck royale SEED straight|flying [COUNT]`: bots of all levels round a town with nothing in their hands, weapons lying about, and a circle that closes.
pub fn royale(args: &[String]) {
    let seed = args[0].parse::<u32>().unwrap_or(1);
    let flying = args.len() > 1 && args[1] == "flying";
    let count = if args.len() > 2 { args[2].parse::<usize>().unwrap_or(12) } else { 12 };
    let mut g = arena(0.0, 0.0);
    let at = town_ground(&mut g);
    if !goes_to(&mut g, &at) {
        println!("no ground to fight on");
        return;
    }
    let mix = Mix { shares: [0.35, 0.35, 0.2, 0.1] };
    let mut dice = fang::rng::Rng::new(seed.wrapping_mul(7919) | 1);
    survival(&mut g).loot.ground.clear();
    scatter(&mut g, &at, count, &mut dice);
    let s = match g.survival.as_mut() {
        Some(s) => s,
        None => return,
    };
    s.npcs_reset(seed);
    s.ballistics = flying;
    let mut levels: Vec<(u32, Level)> = Vec::new();
    for k in 0..count {
        let a = k as f32 / count as f32 * fang::math::TWO_PI;
        let r = 1900.0 + 500.0 * dice.next_f32() as f64;
        let (x, y) = (at.x + fang::math::cos(a) as f64 * r, at.y + fang::math::sin(a) as f64 * r);
        let l = mix.draw(dice.next_f32() as f64);
        let id = s.npc_spawn(&g.world, Newcomer { role: Role::Fighter, nature: Nature::Hostile, level: l, band: 0, number: 0, at: [x, y, 0.0], indoors: false, yaw: dice.next_f32() * fang::math::TWO_PI, kit: false });
        levels.push((id, l));
    }
    s.npcs.zone = Some(Circle { x: at.x, y: at.y, radius: 2700.0, shrinks: 2500.0 / 360.0, least: 120.0, hurts: 2.0 });
    let mut time = 0.0;
    let mut deaths: Vec<String> = Vec::new();
    let mut dead: Vec<(u32, u32, f64)> = Vec::new(); // who, by whom, when
    let mut armed: Vec<u32> = Vec::new();
    let mut first = 0.0;
    let mut shots = 0;
    while time < 600.0 && s.npcs.alive() > 1 {
        s.npcs_alone(&mut g.world);
        time += STEP;
        shots += s.events.iter().filter(|e| e.kind == EventKind::NpcShot).count();
        for n in s.npcs.list.iter() {
            if n.view.arm.has_gun && !armed.contains(&n.id) {
                armed.push(n.id);
                first = if armed.len() == 1 { time } else { first };
            }
            if n.dead && !dead.iter().any(|d| d.0 == n.id) {
                dead.push((n.id, n.killer, time));
                let by = levels.iter().find(|l| l.0 == n.killer).map(|l| l.1.name()).unwrap_or("the circle");
                let gun = s.npcs.list.iter().find(|o| o.id == n.killer).map(|o| survival::weapon::def(o.hands.weapon).name).unwrap_or("-");
                deaths.push(format!("{} s {} by {} ({})", time.round() as i32, n.level.name(), by, gun));
            }
        }
    }
    let winner = s.npcs.list.iter().find(|n| !n.dead).map(|n| n.level.name()).unwrap_or("nobody");
    if s.npcs.alive() > 1 {
        for n in s.npcs.list.iter().filter(|n| !n.dead) {
            let p = n.place();
            let far = ((p[0] - at.x) * (p[0] - at.x) + (p[1] - at.y) * (p[1] - at.y)).sqrt();
            println!("  still there: {} {}, {} health, {} from the middle, {} up, {}, {} to go to", n.level.name(), n.mood(), n.needs.health.round(), far.round(), (p[2] - g.world.footing(p[0], p[1])).round(), if n.within { "in a house" } else { "outdoors" }, n.eyes.spots.len());
        }
    }
    // one line for each who played, for the sums of tools/npc-arena.sh: level, won, found a gun, kills, seconds lived
    for (id, l) in levels.iter() {
        let end = dead.iter().find(|d| d.0 == *id);
        let kills = dead.iter().filter(|d| d.1 == *id).count();
        println!("seat {} {} {} {} {}", l.name(), if end.is_none() { 1 } else { 0 }, if armed.contains(id) { 1 } else { 0 }, kills, end.map_or(time, |d| d.2).round() as i32);
    }
    println!(
        "ROYALE {} {} winner {} after {} s; {} of {} found a gun, the first after {} s, {} shots; {}",
        seed, if flying { "flying" } else { "straight" }, winner, time.round() as i32, armed.len(), count, first.round() as i32, shots, deaths.join(", ")
    );
}

// ---- what has to hold ----------------------------------------------------------------------------------------------------------------------------

// `npccheck levels straight|flying`: the better one wins, at every distance its gun is made for.
pub fn levels(t: &mut Tally, flying: bool) {
    let mut g = arena(0.0, 0.0);
    let at = open_ground(&mut g);
    if !goes_to(&mut g, &at) {
        t.line(false, "there is ground to fight on");
        return;
    }
    let how = if flying { "flying rounds" } else { "rounds that are there at once" };
    let mut all = [0.0f64; 4];
    let mut cells = 0.0;
    for (name, gun, metres) in [GUNS[0], GUNS[3], GUNS[5]] {
        for m in [metres[0], metres[1]] {
            let mut told = String::new();
            for (k, p) in PAIRS.iter().enumerate() {
                let c = duel(&mut g, &at, *p, gun, m, flying, 10);
                all[k] += c.won;
                told.push_str(&format!(" {}", (c.won * 100.0).round() as i32));
            }
            cells += 1.0;
            println!("      {} at {} m, {}: the better one wins{} %", name, m, how, told);
        }
    }
    for k in 0..4 {
        all[k] /= cells;
    }
    let share = |k: usize| (all[k] * 100.0).round() as i32;
    t.line(all[0] > 0.55 && all[1] > 0.55 && all[2] > 0.55, &format!("with {} each level beats the one below: {} %, {} %, {} % of the duels", how, share(0), share(1), share(2)));
    t.line(all[3] > 0.8, &format!("and an elite a rookie: {} %", share(3)));
}

// FANG_NPC_TUNE: "veteran:reaction:0.3,all:sight:2000".
pub fn tuned(skills: &mut Skills) {
    if let Ok(text) = std::env::var("FANG_NPC_TUNE") {
        for w in skills.tune(&text).iter() {
            println!("FANG_NPC_TUNE: \"{}\" is no LEVEL NAME VALUE", w);
        }
    }
}

pub fn quick(g: &mut Game) -> f64 {
    // what a step of 16 that know of each other costs, in microseconds
    let at = open_ground(g);
    if !goes_to(g, &at) {
        return -1.0;
    }
    let sides = [Side { levels: vec![Level::Regular; 8], gun: Some(item::AK) }, Side { levels: vec![Level::Regular; 8], gun: Some(item::AK) }];
    let start = std::time::Instant::now();
    let o = fight(g, &at, &sides, &Fight { metres: 60.0, flying: true, limit: 8.0, seed: 3, prey: None, bandits: false });
    let steps = (o.time / STEP).max(1.0);
    let _ = survival(g);
    start.elapsed().as_secs_f64() * 1.0e6 / steps
}

// What a frame (a 60th of a second) of the whole survival step costs in a town, with 120 zombies hunting all the time and `count` NPCs among them, who are not
// let die: mean, 99th percentile and worst, in milliseconds. The player is there for the zombies.
fn beside(count: usize) -> (f64, f64, f64) {
    let mut g = arena(0.0, 0.0);
    let at = town_ground(&mut g);
    if !goes_to(&mut g, &at) {
        return (-1.0, -1.0, -1.0);
    }
    let mut dice = fang::rng::Rng::new(9);
    let i = Input::idle(1.0 / 60.0);
    let roles = [Role::Bandit, Role::Bandit, Role::Bandit, Role::Bandit, Role::Scavenger, Role::Scavenger, Role::Scavenger, Role::Scavenger, Role::Builder, Role::Builder, Role::Fighter, Role::Fighter];
    let s = g.survival.as_mut().unwrap();
    s.npcs_reset(5);
    s.npcs.ghost = false;
    for k in 0..count {
        let (a, d) = (dice.next_f32() * fang::math::TWO_PI, 300.0 + 900.0 * dice.next_f32() as f64);
        let role = roles[k % roles.len()];
        let to = [at.x + fang::math::cos(a) as f64 * d, at.y + fang::math::sin(a) as f64 * d, 0.0];
        let _ = s.npc_spawn(&g.world, Newcomer { role: role, nature: role.usual(), level: Level::Veteran, band: if role == Role::Bandit { 1 } else { 0 }, number: k as u8, at: to, indoors: false, yaw: a, kit: true });
    }
    let mut times: Vec<f64> = Vec::new();
    let mut total = 0.0;
    for f in 0..1860 {
        let s = g.survival.as_mut().unwrap();
        while s.foes.alive() < 120 {
            let (a, d) = (dice.next_f32() * fang::math::TWO_PI, 150.0 + 1200.0 * dice.next_f32() as f64);
            let (x, y) = (at.x + fang::math::cos(a) as f64 * d, at.y + fang::math::sin(a) as f64 * d);
            let _ = s.foes.spawn(survival::foe::WALKER, x, y, g.world.footing(x, y), a, survival::senses::Mind::Hunt, true);
        }
        s.needs = survival::needs::Needs::new();
        s.dead = false;
        for n in s.npcs.list.iter_mut() {
            n.needs = survival::needs::Needs::new();
        }
        g.update(&i);
        let start = std::time::Instant::now();
        g.update_horde(&i);
        // (the first second: everybody plans a way at once)
        if f >= 60 {
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            total += ms;
            times.push(ms);
        }
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    (total / times.len() as f64, times[times.len() * 99 / 100], times[times.len() - 1])
}

pub fn horde() {
    for count in [0, 12] {
        let (mean, high, worst) = beside(count);
        println!("      120 zombies hunting and {} NPCs among them: a frame's survival step {:.3} ms, one in a hundred over {:.3} ms, the worst {:.3} ms", count, mean, high, worst);
    }
}
