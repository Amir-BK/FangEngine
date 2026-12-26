// struck - the player goes for somebody who did him no harm: does that one stand up for himself, or run? The player is played with his own keys and
// buttons, walks up to him and strikes or shoots for as long as there is anybody to strike (docs/design/npcs.md, "Fight or flight").
//   npccheck struck             the checks
//   npccheck struck TIMES [open|town]   the table: what every level does with a gun, a blade and bare hands against fists, a bat and a pistol
//   npccheck struck watch LEVEL gun|blade|nothing|kit fists|bat|knife|pistol|rifle [SEED [BLOWS [friendly|wary [METRES [follows [LATE]]]]]]   one of them, a line
//                              a third of a second; after BLOWS he is let go, or followed and struck once more LATE seconds after he ran; from METRES away the player stands and shoots
//   npccheck struck follow LEVEL TIMES   struck twice and then followed, with one more blow at any moment of his flight: does he stand there, does he dither

use fang::host::{Input, BUTTON_LEFT, BUTTON_RIGHT, KEY_THRUST, KEY_UP};
use fang::math::{atan2, sin};
use survival::item::{self, ItemId};
use survival::needs::Needs;
use survival::npc::{Level, Nature, Role, ALL_LEVELS};
use survival::npcio::HURT;
use survival::weapon;
use worldlib::game::Game;
use worldlib::survive::EventKind;
use worldlib::survive_fight::Fight;
use worldlib::survive_npcs::{Newcomer, PLAYER};

use crate::arena::{goes_to, open_ground, town_ground, Ground};
use crate::{arena, survival, Tally, DT};

const PI: f32 = std::f32::consts::PI;
const M: f64 = 1.0 / 0.03; // game units in a metre
const LASTS: f64 = 25.0; // seconds an attack is followed,
const AFTER: f64 = 60.0; // and one that ends with him let go
const FIRST: f64 = 4.0; // seconds after the first blow that say how he takes it
const SLOW: f64 = 40.0; // units a second: less than a walk
const GOES_ON: u32 = 1_000_000; // blows: for as long as there is anybody to strike

// What he has: a pistol and a blade, a blade, nothing, or what one of his kind comes with.
#[derive(Clone, Copy, PartialEq)]
pub enum Has {
    Gun,
    Blade,
    Nothing,
    Kit,
}

#[derive(Clone, Copy)]
pub struct Attack {
    pub role: Role,
    pub nature: Nature,
    pub level: Level,
    pub has: Has,
    pub with: Option<ItemId>, // the player's weapon; None: his fists
    pub metres: f64,          // from which he shoots, standing there; 0: he comes up to him
    pub blows: u32,           // that meet, and then the player lets him go and stands where he is,
    pub follows: bool,        // or stays at his heels and strikes no more,
    pub late: f64,            // but for one blow so many seconds after he first ran; 0: none
    pub flying: bool,
    pub seed: u32,
}

#[derive(Clone, Copy)]
pub struct Taken {
    pub began: bool, // a blow has met him at all
    pub stood: bool, // in the first seconds after it he fought (or took cover to) longer than he ran
    pub ran: f64,    // seconds he ran, of the whole
    pub back: f64,   // health the player lost to him
    pub fell: f64,   // seconds from the first blow until he was dead; below 0: he lives
    pub beat: bool,  // the player would be dead
    pub far: f64,    // metres between the two at the end
    pub still: f64,  // the longest he stood, in seconds, with the player less than 10 m off, from when he first ran and whatever he was at, but not to fight him
    pub dithers: u32, // how often he took to his heels, or to his fists, for less than half a second
    pub whole: bool, // at the end he lives and does not bleed
    pub again: f64,  // metres: the nearest he came to the player again, from the fifteenth second on
    pub said: [bool; 16],
}

fn wrap(a: f32) -> f32 {
    let mut a = a;
    while a > PI {
        a -= 2.0 * PI;
    }
    while a < -PI {
        a += 2.0 * PI;
    }
    a
}

fn ready(g: &mut Game, a: &Attack) {
    let s = survival(g);
    s.npcs_reset(a.seed);
    s.npcs.ghost = false;
    s.ballistics = a.flying;
    s.bag.clear();
    s.needs = Needs::new();
    s.dead = false;
    s.fight = Fight::new(a.seed);
    s.foes.list.clear();
    if let Some(w) = a.with {
        s.bag.add(w, 1);
        if let Some(cell) = s.bag.find(w) {
            let mut home = s.hand_from;
            s.bag.hold(cell, &mut home);
            s.hand_from = home;
        }
        let k = item::def(w).weapon;
        if weapon::def(k).gun {
            s.fight.loaded[k as usize] = weapon::def(k).magazine;
            s.bag.add(weapon::def(k).ammo, weapon::def(k).magazine * 4);
        }
    }
}

// One attack. `each` sees him in every step.
pub fn attack(g: &mut Game, at: &Ground, a: &Attack, each: &mut dyn FnMut(&Game, usize, f64)) -> Taken {
    let mut out = Taken { began: false, stood: false, ran: 0.0, back: 0.0, fell: -1.0, beat: false, far: 0.0, still: 0.0, dithers: 0, whole: false, again: 1.0e3, said: [false; 16] };
    g.teleport(at.x, at.y, 0.0);
    ready(g, a);
    let gun = a.with.map_or(false, |w| weapon::def(item::def(w).weapon).gun);
    let sniper = a.metres > 0.0;
    let far = if sniper { a.metres * M } else if gun { 9.0 * M } else { 3.0 * M };
    let there = [at.x + at.along[0] * far, at.y + at.along[1] * far, 0.0];
    let yaw = atan2(at.along[0] as f32, at.along[1] as f32) + if sniper { PI } else { 0.0 }; // (towards the player, or with his back to him)
    let c = Newcomer { role: a.role, nature: a.nature, level: a.level, band: 0, number: 0, at: there, indoors: false, yaw: yaw, kit: a.has == Has::Kit };
    let id = match g.survival.as_mut() {
        Some(s) => s.npc_spawn(&g.world, c),
        None => return out,
    };
    match a.has {
        Has::Gun => survival(g).npc_gives(id, &[(item::PISTOL, 1), (weapon::def(weapon::PISTOL).ammo, 30), (item::BAT, 1), (item::BANDAGE, 1)]),
        Has::Blade => survival(g).npc_gives(id, &[(item::BAT, 1), (item::BANDAGE, 1)]),
        Has::Nothing => survival(g).npc_gives(id, &[(item::BANDAGE, 1)]),
        Has::Kit => {}
    }
    let mut time = 0.0;
    let mut struck = -1.0;
    let (mut fights, mut runs) = (0.0, 0.0);
    let mut shot = 0.0;
    let (mut met, mut flight, mut still, mut away, mut late) = (0, 0.0, 0.0, 0.0, a.late);
    let (mut was, mut held) = (false, 1.0);
    let lasts = if a.blows < GOES_ON { AFTER } else { LASTS };
    while time < lasts + 6.0 {
        time += DT as f64;
        let mut i = Input::idle(DT);
        let k = match survival(g).npcs.at(id) {
            Some(k) => k,
            None => break,
        };
        let p = survival(g).npcs.list[k].place();
        let me = survival(g).player;
        let (dx, dy) = (p[0] - me.x, p[1] - me.y);
        let d = (dx * dx + dy * dy).sqrt();
        // eyes on him, as well as a hand does it
        let (ex, ey) = if gun { (g.cam.x, g.cam.y) } else { (me.x, me.y) };
        let shaky = if sniper { 0.0 } else { 0.02 * sin((time * 2.3) as f32 + a.seed as f32) };
        let to = atan2(-((p[0] - ex) as f32), -((p[1] - ey) as f32)) + shaky;
        let off = wrap(to - g.boom.yaw);
        g.boom.yaw = wrap(g.boom.yaw + off.max(-0.25).min(0.25));
        shot -= DT as f64;
        // (half a second in peace first: he has seen who comes)
        let strikes = met < a.blows;
        if time > 0.6 && (strikes || a.follows) {
            if gun {
                i.buttons |= BUTTON_RIGHT;
                let flat = ((p[0] - g.cam.x) * (p[0] - g.cam.x) + (p[1] - g.cam.y) * (p[1] - g.cam.y)).sqrt();
                let pitch = atan2((p[2] + 38.0 - g.cam.alt) as f32, flat as f32);
                g.boom.tilt -= (pitch - g.cam.pitch) * 0.4;
                if strikes && off.abs() < (if sniper { 0.004 } else { 0.05 }) && shot <= 0.0 && time > 1.2 {
                    i.buttons |= BUTTON_LEFT;
                    shot = if sniper { 1.5 } else { 0.45 };
                }
                if d > 14.0 * M && !sniper {
                    i.keys |= KEY_UP;
                }
            } else {
                g.boom.tilt = 0.25;
                let reach = weapon::def(survival(g).weapon()).reach;
                if d > reach * 0.7 {
                    i.keys |= KEY_UP | if d > 4.0 * M { KEY_THRUST } else { 0 };
                }
                if strikes && d < reach && off.abs() < 0.5 && shot <= 0.0 {
                    i.buttons |= BUTTON_LEFT;
                    shot = 0.2;
                }
            }
        }
        let before = survival(g).needs.health;
        survival(g).foes.list.clear();
        g.update(&i);
        g.update_horde(&i);
        let s = survival(g);
        let lost = (before - s.needs.health).max(0.0);
        out.back += lost;
        if s.needs.health < 15.0 {
            // (he goes on, so that one sees how it ends for the other)
            out.beat = true;
            let keep = s.needs.stamina;
            s.needs = Needs::new();
            s.needs.stamina = keep;
        }
        for e in s.events.iter() {
            if e.kind == EventKind::NpcSays && e.amount >= 0.0 && e.amount < 16.0 {
                out.said[e.amount as usize] = true;
            }
            met += (e.kind == EventKind::NpcHurt && e.amount > 5.0) as u32;
        }
        let k = match s.npcs.at(id) {
            Some(k) => k,
            None => break,
        };
        let n = &s.npcs.list[k];
        if struck < 0.0 && n.hurt_by.0 == PLAYER {
            struck = time;
            out.began = true;
        }
        if struck >= 0.0 {
            if n.dead {
                out.fell = time - struck;
                out.whole = false;
                break;
            }
            let mood = n.mood();
            let flees = mood == "flees";
            let deals = mood == "fights" || mood == "hides" || mood == "peeks" || mood == "wants a weapon" || mood == "searches";
            if flees {
                out.ran += DT as f64;
            }
            // (a second to turn round in)
            if flees || away > 0.0 {
                away += DT as f64;
            }
            flight = if flees { flight + DT as f64 } else { 0.0 };
            still = if away > 0.0 && !deals && !(flees && flight < 1.0) && d < 10.0 * M && n.speed() < SLOW { still + DT as f64 } else { 0.0 };
            if flees != was {
                out.dithers += (held < 0.5) as u32;
                held = 0.0;
            }
            was = flees;
            held += DT as f64;
            out.still = out.still.max(still);
            out.whole = n.needs.bleeding == 0;
            if time - struck < FIRST {
                if flees {
                    runs += 1.0;
                } else if deals {
                    fights += 1.0;
                }
            }
            if time - struck > lasts {
                break;
            }
            if time - struck > 15.0 {
                out.again = out.again.min(d / M);
            }
        }
        let q = n.place();
        if late > 0.0 && away >= late {
            let from = [s.player.x, s.player.y, s.player.z];
            s.npc_hurt(id, 4.0, PLAYER, from);
            late = 0.0;
        }
        out.far = ((q[0] - s.player.x) * (q[0] - s.player.x) + (q[1] - s.player.y) * (q[1] - s.player.y)).sqrt() / M;
        each(g, k, time - struck.max(0.0));
    }
    out.stood = fights > runs;
    out
}

fn weapon_name(w: Option<ItemId>) -> &'static str {
    match w {
        Some(w) => item::def(w).name,
        None => "Fists",
    }
}

fn has_name(h: Has) -> &'static str {
    match h {
        Has::Gun => "a gun",
        Has::Blade => "a bat",
        Has::Nothing => "nothing",
        Has::Kit => "his kit",
    }
}

pub struct Sum {
    pub of: u32,
    pub stood: u32,
    pub hurt: u32, // the player was
    pub beat: u32,
    pub fell: u32,
    pub back: f64,
    pub ran: f64,
}

// So many of one kind, half of them friendly and half wary.
pub fn many(g: &mut Game, at: &Ground, level: Level, has: Has, with: Option<ItemId>, times: u32) -> Sum {
    let mut sum = Sum { of: 0, stood: 0, hurt: 0, beat: 0, fell: 0, back: 0.0, ran: 0.0 };
    for k in 0..times {
        let nature = if k % 2 == 0 { Nature::Friendly } else { Nature::Wary };
        let a = Attack { role: Role::Scavenger, nature: nature, level: level, has: has, with: with, metres: 0.0, blows: GOES_ON, follows: false, late: 0.0, flying: k % 4 > 1, seed: 100 + k * 7 + level.index() as u32 * 1000 };
        let o = attack(g, at, &a, &mut |_g, _k, _t| {});
        if !o.began {
            continue;
        }
        sum.of += 1;
        sum.stood += o.stood as u32;
        sum.hurt += (o.back > 1.0) as u32;
        sum.beat += o.beat as u32;
        sum.fell += (o.fell >= 0.0) as u32;
        sum.back += o.back;
        sum.ran += o.ran;
    }
    sum
}

fn ground(g: &mut Game, name: &str) -> Ground {
    if name == "town" { town_ground(g) } else { open_ground(g) }
}

// Those who run with the player at their heels, and one more blow at any moment of the first ten seconds: does one of them stand there all the same?
fn followed(level: Level, times: u32) {
    let mut g = arena(0.0, 0.0);
    let at = open_ground(&mut g);
    goes_to(&mut g, &at);
    let (mut of, mut ran, mut stops, mut dither, mut most) = (0, 0, 0, 0, 0.0f64);
    for tenth in 0..50 {
        for k in 0..times {
            let nature = if k % 2 == 0 { Nature::Friendly } else { Nature::Wary };
            let late = tenth as f64 * 0.2;
            let a = Attack { role: Role::Scavenger, nature: nature, level: level, has: Has::Nothing, with: Some(item::BAT), metres: 0.0, blows: 2, follows: true, late: late, flying: false, seed: 100 + k * 7 };
            let o = attack(&mut g, &at, &a, &mut |_g, _k, _t| {});
            of += 1;
            ran += (o.ran > 0.0) as u32;
            if o.dithers > 2 {
                dither += 1;
                if dither < 6 {
                    println!("  {:8} seed {} struck again after {:.1} s: dithers {} times", level.name(), a.seed, late, o.dithers);
                }
            }
            if o.still > 0.7 {
                stops += 1;
                println!("  {:8} seed {} struck again after {:.1} s: stands for {:.1} s", level.name(), a.seed, late, o.still);
            }
            most = most.max(o.still);
        }
    }
    println!("FOLLOWED {:8} {} of {} ran; {} of them stood for more than 0.7 s with him behind them ({:.1} s at most), {} dithered", level.name(), ran, of, stops, most, dither);
}

pub fn table(args: &[String]) {
    if args.len() > 3 && args[0] == "watch" {
        return watch(args);
    }
    if args.len() > 1 && args[0] == "follow" {
        let level = ALL_LEVELS.iter().copied().find(|l| l.name() == args[1]).unwrap_or(Level::Rookie);
        return followed(level, args.get(2).and_then(|n| n.parse().ok()).unwrap_or(4));
    }
    let times: u32 = args[0].parse().unwrap_or(8);
    let where_to = if args.len() > 1 { args[1].as_str() } else { "open" };
    let only = if args.len() > 2 { args[2].as_str() } else { "" };
    let mut g = arena(0.0, 0.0);
    let at = ground(&mut g, where_to);
    goes_to(&mut g, &at);
    for level in ALL_LEVELS {
        if !only.is_empty() && only != level.name() {
            continue;
        }
        for has in [Has::Kit, Has::Gun, Has::Blade, Has::Nothing] {
            for with in [None, Some(item::BAT), Some(item::PISTOL)] {
                let s = many(&mut g, &at, level, has, with, times);
                let n = s.of.max(1) as f64;
                println!(
                    "STRUCK {:8} with {:8} against {:7}: stands {:3.0} %, hurts you {:3.0} % (takes {:3.0}), beats you {:3.0} %, falls {:3.0} %, runs {:4.1} s   ({} of {})",
                    level.name(), has_name(has), weapon_name(with), s.stood as f64 * 100.0 / n, s.hurt as f64 * 100.0 / n, s.back / n, s.beat as f64 * 100.0 / n, s.fell as f64 * 100.0 / n, s.ran / n, s.of, times
                );
            }
        }
    }
}

fn watch(args: &[String]) {
    let level = ALL_LEVELS.iter().copied().find(|l| l.name() == args[1]).unwrap_or(Level::Rookie);
    let has = match args[2].as_str() {
        "gun" => Has::Gun,
        "blade" => Has::Blade,
        "nothing" => Has::Nothing,
        _ => Has::Kit,
    };
    let with = match args[3].as_str() {
        "bat" => Some(item::BAT),
        "knife" => Some(item::KNIFE),
        "pistol" => Some(item::PISTOL),
        "rifle" => Some(item::RIFLE),
        _ => None,
    };
    let seed: u32 = if args.len() > 4 { args[4].parse().unwrap_or(1) } else { 1 };
    let blows: u32 = if args.len() > 5 { args[5].parse().unwrap_or(GOES_ON) } else { GOES_ON };
    let nature = if args.len() > 6 && args[6] == "wary" { Nature::Wary } else { Nature::Friendly };
    let metres: f64 = if args.len() > 7 { args[7].parse().unwrap_or(0.0) } else { 0.0 };
    let follows = args.len() > 8 && args[8] == "follows";
    let late: f64 = if args.len() > 9 { args[9].parse().unwrap_or(0.0) } else { 0.0 };
    let mut g = arena(0.0, 0.0);
    let at = open_ground(&mut g);
    goes_to(&mut g, &at);
    let a = Attack { role: Role::Scavenger, nature: nature, level: level, has: has, with: with, metres: metres, blows: blows, follows: follows, late: late, flying: false, seed: seed };
    let mut told = 0.0;
    let mut last = String::new();
    let o = attack(&mut g, &at, &a, &mut |g, k, t| {
        if let Some(s) = g.survival.as_ref() {
            let n = &s.npcs.list[k];
            let now = n.mood().to_string();
            told += DT as f64;
            if now != last || told > 0.33 {
                told = 0.0;
                let p = n.place();
                let d = ((p[0] - s.player.x) * (p[0] - s.player.x) + (p[1] - s.player.y) * (p[1] - s.player.y)).sqrt() / M;
                let knows = match n.eyes.known.iter().find(|k| k.id == PLAYER) {
                    Some(k) => format!("{} {:.1} s ago, {:.0} m off", if k.seen { "sees you" } else { "saw you" }, k.since, ((p[0] - k.at[0]) * (p[0] - k.at[0]) + (p[1] - k.at[1]) * (p[1] - k.at[1])).sqrt() / M),
                    None => "knows of nobody".to_string(),
                };
                println!("{:5.1} s  {:16} {:5.1} m off, health {:3.0}, {} loaded {}, says {}; you {:3.0}   {:3.0} u/s, breath {:3.0}{}, ahead {:.1} aside {:.1}{}; {}", t, now, d, n.needs.health, weapon::def(n.hands.weapon).name, n.hands.loaded[n.hands.weapon as usize], n.said, s.needs.health, n.speed(), n.needs.stamina, if n.needs.can_sprint() { "" } else { " gone" }, n.controls.ahead, n.controls.aside, if n.sprints { " sprints" } else { "" }, knows);
                last = now;
            }
        }
    });
    println!("stood: {}, ran {:.1} s, took {:.0}, fell after {:.1} s, {:.0} m apart, came again to {:.0} m", o.stood, o.ran, o.back, o.fell, o.far, o.again);
}

// How many of so many attacks came out as `is` says, and the longest anybody stood before the one he ran from.
fn count(g: &mut Game, at: &Ground, a: &Attack, times: u32, is: &dyn Fn(&Taken) -> bool) -> (u32, f64) {
    let (mut n, mut still) = (0, 0.0f64);
    for k in 0..times {
        let mut one = *a;
        one.seed = a.seed + k * 7;
        one.nature = if a.nature == Nature::Friendly && k % 2 == 1 { Nature::Wary } else { a.nature };
        let o = attack(g, at, &one, &mut |_g, _k, _t| {});
        n += (o.began && is(&o)) as u32;
        still = still.max(o.still);
    }
    (n, still)
}

pub fn run(t: &mut Tally) {
    let mut g = arena(0.0, 0.0);
    let at = open_ground(&mut g);
    goes_to(&mut g, &at);
    let a = |level: Level, has: Has, with: Option<ItemId>| Attack { role: Role::Scavenger, nature: Nature::Friendly, level: level, has: has, with: with, metres: 0.0, blows: GOES_ON, follows: false, late: 0.0, flying: false, seed: 300 };
    let (gun, bat) = (a(Level::Rookie, Has::Gun, Some(item::BAT)), a(Level::Regular, Has::Blade, Some(item::BAT)));
    let stand = [count(&mut g, &at, &gun, 8, &|o| o.stood).0, count(&mut g, &at, &bat, 8, &|o| o.stood).0];
    let hurt = [count(&mut g, &at, &gun, 8, &|o| o.back > 1.0).0, count(&mut g, &at, &bat, 8, &|o| o.back > 1.0).0];
    t.line(
        stand[0] >= 7 && stand[1] >= 7 && hurt[0] >= 4 && hurt[1] >= 7,
        &format!("struck with a bat, {} of 8 rookies with a pistol and {} of 8 regulars with a bat stand up for themselves, and {} and {} hurt the one who did it", stand[0], stand[1], hurt[0], hurt[1]),
    );

    let (some, _) = count(&mut g, &at, &a(Level::Rookie, Has::Blade, Some(item::BAT)), 16, &|o| o.stood);
    t.line(some >= 4 && some <= 14, &format!("not all of a level alike: of 16 rookies with a bat {} stand and {} run", some, 16 - some));

    let (none, still) = count(&mut g, &at, &a(Level::Rookie, Has::Nothing, Some(item::BAT)), 8, &|o| !o.stood && o.ran > 3.0);
    let (far, _) = count(&mut g, &at, &a(Level::Rookie, Has::Blade, Some(item::PISTOL)), 8, &|o| !o.stood);
    t.line(none >= 6 && far >= 6, &format!("but whoever has no chance runs: {} of 8 rookies with bare hands from a bat, {} of 8 with a bat from a pistol", none, far));
    t.line(still < 0.7, &format!("and does not stop with the other behind him ({:.1} s at most)", still));

    // the player at his heels strikes once more just when he would look round, or when he is out of breath, and only runs after him then
    let (mut of, mut worst, mut dither) = (0, 0.0f64, 0);
    for level in [Level::Rookie, Level::Regular] {
        for late in [3.0, 3.2, 3.4, 3.6, 3.8, 8.8, 9.0, 9.6] {
            let mut heels = a(level, Has::Nothing, Some(item::BAT));
            heels.blows = 2;
            heels.follows = true;
            heels.late = late;
            for seed in [100, 107, 114] {
                heels.seed = seed;
                let o = attack(&mut g, &at, &heels, &mut |_g, _k, _t| {});
                of += (o.ran > 0.0) as u32;
                worst = worst.max(o.still);
                dither += (o.dithers > 2) as u32;
            }
        }
    }
    t.line(of == 48 && worst < 0.7 && dither == 0, &format!("nor when the other stays at his heels: of {} who ran nobody stood there ({:.1} s at most), and {} were of two minds", of, worst, dither));

    let mut from_afar = a(Level::Veteran, Has::Blade, Some(item::RIFLE));
    from_afar.metres = 60.0;
    from_afar.blows = 1;
    let (runs, _) = count(&mut g, &at, &from_afar, 8, &|o| !o.stood && o.again > 40.0);
    t.line(runs == 8, &format!("nobody with a bat goes for one who shoots from 60 m, unseen: {} of 8 veterans run", runs));

    // struck twice and let go
    let mut let_go = a(Level::Rookie, Has::Nothing, Some(item::BAT));
    let_go.blows = 2;
    let (ran, _) = count(&mut g, &at, &let_go, 8, &|o| !o.stood);
    let (whole, _) = count(&mut g, &at, &let_go, 8, &|o| !o.stood && o.whole);
    let (gone, _) = count(&mut g, &at, &let_go, 8, &|o| !o.stood && o.again > 25.0);
    t.line(ran >= 5 && whole == ran && gone == ran, &format!("let go, he looks round and sees to his wounds, and keeps away for a minute ({} of 8 ran, {} of them bleed no more, {} do not come back)", ran, whole, gone));

    let (cries, _) = count(&mut g, &at, &let_go, 4, &|o| o.said[HURT as usize]);
    let mut bandit = a(Level::Regular, Has::Gun, Some(item::BAT));
    bandit.role = Role::Bandit;
    bandit.nature = Nature::Hostile;
    let (asks, _) = count(&mut g, &at, &bandit, 4, &|o| o.said[HURT as usize]);
    t.line(cries == 4 && asks == 0, "somebody who did no harm asks what that was for, a bandit does not");
}
