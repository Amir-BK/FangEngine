// hardcore - the slow mode (survival's mode.rs): through a day and a night nobody is sent after the player and nothing falls from the sky,
// while those who live here are there, at their slower pace, and come for a noise; no kill is rewarded, no bite softened, and a life after a
// death begins like the first. Beside each the same in arcade, so that a check that looks at nothing would show.

use fang::host::{KEY_RESTART, KEY_T};
use survival::foe;
use survival::weapon;
use survival::item;
use survival::mode::{self, Mode, ARCADE, HARDCORE};
use survival::needs::{Needs, MAX};
use survival::senses::Mind;
use worldlib::game::Game;
use worldlib::survive::EventKind;

use crate::harness::{frame, input, seen, survival, survival_mut, take_in_hand, Check};

const LONG: f32 = 0.1; // the longest step the rules take
const FOUGHT_OFF: f64 = 700.0;

// The game as it is started, with everything of its mode at work.
fn start(mode: Mode) -> Game {
    let mut g = Game::with_options(6, true, true, false);
    g.mode = mode;
    g.newcomers = true;
    g.enable_survival();
    g
}

struct Day {
    sent: u32,        // events of somebody who was sent
    bands: u32,
    crates: u32,
    prizes: u32,
    strangers: usize, // zombies seen that do not live here
    brutes: usize,    // at once
    lived: u32,
    most: usize, // residents at once
}

// From eight in the morning over a night to the next morning, kept well, with a kill now and then. Whoever gets close is gone after ten seconds, as if
// fought off: arcade sends the next ones only when it has been quiet for a while.
fn day(mode: Mode) -> Day {
    let mut g = start(mode);
    let mut d = Day { sent: 0, bands: 0, crates: 0, prizes: 0, strangers: 0, brutes: 0, lived: 0, most: 0 };
    let mut i = input(0, 0);
    i.dt = LONG;
    let mut steps = 0;
    while survival(&g).night.lived == 0 && steps < 30000 {
        g.update(&i);
        g.update_horde(&i);
        steps += 1;
        for k in [EventKind::Opening, EventKind::Band, EventKind::Horde, EventKind::Brute, EventKind::Pack, EventKind::Stalker, EventKind::StalkerComes, EventKind::Prowls, EventKind::Stirs, EventKind::Rises] {
            d.sent += seen(&g, k);
        }
        d.bands += seen(&g, EventKind::Band);
        d.crates += seen(&g, EventKind::CrateComes);
        for k in [EventKind::SecondWind, EventKind::Reward, EventKind::Spoils, EventKind::HordeBroken] {
            d.prizes += seen(&g, k);
        }
        let (x, y) = (g.ch.x, g.ch.y);
        let s = survival_mut(&mut g);
        s.needs = Needs::new();
        d.most = d.most.max(s.foes.list.iter().filter(|z| z.alive() && z.resident).count());
        d.strangers = d.strangers.max(s.foes.list.iter().filter(|z| z.alive() && !z.resident).count());
        d.brutes = d.brutes.max(s.foes.list.iter().filter(|z| z.kind == foe::BRUTE).count());
        if steps % 600 < 4 {
            s.kills += 1; // four, one soon after the other: enough for a second wind
        }
        if steps % 100 == 0 {
            s.foes.list.retain(|z| (z.x - x).abs() > FOUGHT_OFF || (z.y - y).abs() > FOUGHT_OFF);
        }
    }
    d.lived = survival(&g).night.lived;
    d
}

// The residents near the start: how many, the fastest walker and the fastest of all.
fn residents(g: &mut Game) -> (usize, f64, f64) {
    for _ in 0..120 {
        frame(g, &input(0, 0));
        survival_mut(g).needs = Needs::new();
    }
    let (mut n, mut walker, mut any) = (0, 0.0f64, 0.0f64);
    for z in survival(g).foes.list.iter().filter(|z| z.resident) {
        n += 1;
        any = any.max(z.speed);
        if z.kind == foe::WALKER {
            walker = walker.max(z.speed);
        }
    }
    (n, walker, any)
}

// What a bite of 20 takes at `health`, long after the first minute or in it.
fn bite(mode: Mode, health: f64, seconds: f64) -> f64 {
    let mut g = start(mode);
    let s = survival_mut(&mut g);
    s.player.on_foot = true;
    s.seconds = seconds;
    s.needs.health = health;
    s.hurt_player(20.0, 0.0, 0.0, 0.0, false);
    health - s.needs.health
}

// Dies, and presses Enter.
fn die(g: &mut Game) {
    survival_mut(g).needs.health = 0.0;
    for _ in 0..3 {
        frame(g, &input(0, 0));
    }
    frame(g, &input(KEY_RESTART, 0));
    frame(g, &input(0, 0));
}

pub fn run(c: &mut Check) {
    let slow = day(HARDCORE);
    let busy = day(ARCADE);
    println!("      a day and a night, hardcore: {} sent, {} crates, {} prizes, {} strangers, {} brutes, up to {} residents", slow.sent, slow.crates, slow.prizes, slow.strangers, slow.brutes, slow.most);
    println!("      arcade: {} sent, {} bands, {} crates, {} prizes, {} strangers, {} brutes, up to {} residents", busy.sent, busy.bands, busy.crates, busy.prizes, busy.strangers, busy.brutes, busy.most);
    c.line(slow.lived == 1 && slow.sent == 0 && slow.strangers == 0, "hardcore: through a day and a night nobody is sent after the player");
    c.line(slow.brutes == 0 && busy.brutes > 0, "no brutes, which arcade has");
    c.line(slow.crates == 0 && busy.crates > 0, "no supply crates, which arcade has");
    c.line(slow.prizes == 0 && busy.prizes > 0, "no prize for kills in a row, which arcade has");
    c.line(busy.lived == 1 && busy.sent > 10 && busy.bands > 5, "arcade sends somebody all the time");
    c.line(slow.most > 0, "hardcore: those who live here are there");

    let mut g = start(HARDCORE);
    let (n, walker, any) = residents(&mut g);
    let mut a = start(ARCADE);
    let (_, quick, _) = residents(&mut a);
    println!("      {} residents, the fastest walker {:.0}, the fastest of all {:.0}; in arcade the fastest walker {:.0}", n, walker, any, quick);
    c.line(n > 0 && walker > 60.0 && walker <= 85.0 && any <= 145.0 && quick > 85.0, "they are slower than in arcade");

    // they come for what they hear
    let at = survival(&g).foes.list.iter().position(|z| z.alive() && z.resident && (z.mind == Mind::Idle || z.mind == Mind::Wander));
    if let Some(k) = at {
        let z = survival(&g).foes.list[k];
        survival_mut(&mut g).foes.noise(z.x + 150.0, z.y, z.z, 600.0);
        frame(&mut g, &input(0, 0));
        let after = survival(&g).foes.list.iter().find(|q| q.id == z.id).map(|q| q.mind);
        c.line(after == Some(Mind::Investigate) || after == Some(Mind::Chase), "one that hears something goes to look");
    } else {
        c.line(false, "one that hears something goes to look (nobody was there)");
    }

    // half a day without a drink: all of it in arcade, half in hardcore
    let after = |m: Mode| -> (f64, f64) {
        let mut n = survival::needs::Needs::new();
        n.pace = m.appetite;
        for _i in 0..9000 {
            let _ = n.tick(0.1, survival::needs::Exertion { sprinting: false, moving: true });
        }
        (n.food, n.water)
    };
    let (quick, slow) = (after(ARCADE), after(HARDCORE));
    println!("      after 15 minutes (12 hours of the clock) food and water: arcade {:.0} {:.0}, hardcore {:.0} {:.0}", quick.0, quick.1, slow.0, slow.1);
    c.line(quick.1 < 0.1 && (slow.1 - 50.0).abs() < 0.1 && slow.0 > slow.1 && g.survival.as_ref().map_or(false, |s| s.needs.pace == HARDCORE.appetite), "in hardcore water lasts a day, in arcade half of one");

    c.line(bite(HARDCORE, 90.0, 5.0) == 20.0 && bite(ARCADE, 90.0, 5.0) < 20.0, "a bite in the first minute is a whole one");
    c.line(bite(HARDCORE, 30.0, 500.0) == 20.0 && bite(ARCADE, 30.0, 500.0) < 20.0, "and so is one when nearly dead");

    die(&mut g);
    let s = survival(&g);
    let empty = s.bag.list.len() == 2 && s.bag.count(item::TEE) == 1 && s.bag.count(item::JEANS) == 1 && s.bag.hot.iter().all(|k| k.is_none());
    c.line(!s.dead && s.mode == HARDCORE && !s.foes.fast && empty && s.needs.health > MAX - 1.0 && s.clock.label() == "08:00", "a life after a death is hardcore too, begins at eight, and with nothing but a T-shirt and jeans");
    die(&mut a);
    let s = survival(&a);
    c.line(s.mode == ARCADE && s.bag.count(item::PISTOL) == 1 && s.clock.hour >= 19.0, "in arcade it begins with a pistol, close to dark");
    // (all of what arcade gives back has to fit a T-shirt and jeans)
    let rounds = s.bag.count(item::AMMO_9) + s.fight.loaded[weapon::PISTOL as usize] as u32;
    let all = rounds == 24 && s.bag.count(item::BAT) == 1 && s.bag.count(item::BANDAGE) == 2 && s.bag.count(item::FIRE_BOTTLE) == 1;
    c.line(all && s.weapon() == weapon::PISTOL, "with 24 rounds, a bat, two bandages and a fire bottle, the pistol in hand");
    let bat = take_in_hand(survival_mut(&mut a), item::BAT);
    let s = survival(&a);
    c.line(bat && s.weapon() == weapon::BAT && s.bag.count(item::PISTOL) == 1 && s.bag.count(item::FIRE_BOTTLE) == 1, "and the pistol goes into the jeans when the bat is taken");

    let told = mode::ALL.iter().all(|m| mode::from_options(mode::to_options(*m)) == Some(*m) && mode::from_options(mode::to_options(*m) | 1) == Some(*m) && mode::find(m.key) == Some(*m));
    c.line(told && mode::from_options(0) == Some(ARCADE) && mode::from_options(2) == Some(HARDCORE) && mode::from_options(14).is_none(), "a server's options say the mode, with a password or without");

    let s = survival_mut(&mut g);
    let refused = ["band", "brute", "horde", "stalker", "crate"].iter().all(|w| s.command(w, "") == Some("not in hardcore survival".to_string()));
    c.line(refused, "the console sends nobody either");

    // T, with wood in the bag: does it begin to build?
    let builds = |m: Mode| -> bool {
        let mut g = start(m);
        survival_mut(&mut g).bag.add(item::WOOD, 10);
        frame(&mut g, &input(0, 0));
        let told = survival(&g).build_hint();
        frame(&mut g, &input(KEY_T, 0));
        told && survival(&g).building.on
    };
    c.line(builds(ARCADE) && !builds(HARDCORE), "Voxel Build Mode is in arcade and not in hardcore");
    c.line(builds(HARDCORE.with_voxel_build(Some(true))) && !builds(ARCADE.with_voxel_build(Some(false))) && ARCADE.with_voxel_build(None) == ARCADE, "unless the switch says otherwise");
    s.set_clock(Some("21:00".to_string()), None);
    c.line(s.objective().starts_with("Dark until dawn, ") || s.objective().starts_with("Find"), "and the line under the clock does not speak of holding out");
}
