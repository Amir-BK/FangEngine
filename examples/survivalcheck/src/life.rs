// life - one whole life, played by balance.rs's simple player with the keys and buttons of a person: it picks up what lies near the
// start, searches a cupboard, gets hungry and thirsty through the day and eats and drinks, fires a shot that draws a zombie, lives
// through the first night's pack, then stands still until it is dead, and starts again. The report lines are the same text from
// every compiler (tools/check-survival.sh compares them). Only the way to the cupboard is not walked: loot.rs does that.

use fang::host::{Input, BUTTON_LEFT, BUTTON_RIGHT, KEY_1, KEY_E, KEY_RESTART, KEY_UP};
use fang::math::{atan2, sin, cos, PI};
use survival::foe;
use survival::item::{self, Kind};
use survival::senses::Mind;
use worldlib::game::Game;
use worldlib::survive::{Action, EventKind};

use crate::balance::{play, Player};
use crate::harness::{frame, input, new_game, report, seen, survival, survival_mut, Check};
use crate::loot::stand_before_stock;

// How many things of a kind are in the bag.
fn stores(g: &Game, kind: Kind) -> u32 {
    let mut n = 0;
    for i in 0..survival(g).bag.slots.len() {
        if let Some(k) = survival(g).bag.slot(i) {
            if item::def(k.item).kind == kind {
                n += k.count as u32;
            }
        }
    }
    n
}

// Plays until the clock shows `hour` or later (the same day), or the player is dead.
fn play_until(g: &mut Game, p: &mut Player, hour: f64) {
    while survival(g).clock.hour < hour && !survival(g).dead {
        let (keys, buttons) = play(g, p, false);
        frame(g, &input(keys, buttons));
    }
}

fn tap(g: &mut Game, key: u64) {
    frame(g, &input(key, 0));
    frame(g, &input(0, 0));
}

// Walks up to (x, y); true if it got there.
fn walk_to(g: &mut Game, x: f64, y: f64) -> bool {
    for _i in 0..600 {
        let dx = x - g.ch.x;
        let dy = y - g.ch.y;
        if dx * dx + dy * dy < 30.0 * 30.0 {
            frame(g, &input(0, 0));
            return true;
        }
        g.boom.yaw = atan2(-(dx as f32), -(dy as f32));
        frame(g, &input(KEY_UP, 0));
    }
    false
}

// Eats, drinks or dresses with the first pocket of that kind, by its number key.
fn use_one(g: &mut Game, kind: Kind) -> bool {
    for i in 0..9 {
        if let Some(k) = survival(g).bag.slot(i) {
            if item::def(k.item).kind == kind {
                let keys = [KEY_1, KEY_1 << 1, KEY_1 << 2, KEY_1 << 3, fang::host::KEY_5, fang::host::KEY_6, fang::host::KEY_7, fang::host::KEY_8, fang::host::KEY_9];
                frame(g, &input(keys[i], 0));
                let used = seen(g, EventKind::Used) > 0;
                frame(g, &input(0, 0));
                return used;
            }
        }
    }
    false
}

pub fn run(c: &mut Check) {
    let mut g = new_game();
    let mut p = Player::new();
    for _i in 0..300 {
        frame(&mut g, &input(0, 0));
    }
    // what lies near the start
    let things = survival(&g).loot.ground.clone();
    for i in 0..things.len() {
        let far = ((things[i].x - g.ch.x) * (things[i].x - g.ch.x) + (things[i].y - g.ch.y) * (things[i].y - g.ch.y)).sqrt();
        if far < 400.0 && walk_to(&mut g, things[i].x, things[i].y) {
            tap(&mut g, KEY_E);
        }
    }
    let got = survival(&g).bag.count(item::BAT) == 1 && survival(&g).bag.count(item::WATER) > 0;
    report(&g);
    c.line(got, "the food, the water and the bat of the start are walked to and picked up");

    // cupboards, until there is enough for a day and a night
    let mut searched = 0;
    for _k in 0..14 {
        if stores(&g, Kind::Drink) >= 6 && stores(&g, Kind::Food) >= 3 {
            break;
        }
        if !stand_before_stock(&mut g) {
            break;
        }
        tap(&mut g, KEY_E);
        for _i in 0..200 {
            frame(&mut g, &input(0, 0));
        }
        let open = survival(&g).loot.container.is_some();
        tap(&mut g, KEY_E); // takes all
        if survival(&g).loot.container.is_some() {
            tap(&mut g, KEY_E); // closes it
        }
        if survival(&g).loot.container.is_some() {
            survival_mut(&mut g).act(Action::Close); // the bag was full
            frame(&mut g, &input(0, 0));
        }
        if open {
            searched += 1;
        }
    }
    println!("      {} cupboards searched: {} to eat, {} to drink", searched, stores(&g, Kind::Food), stores(&g, Kind::Drink));
    report(&g);
    c.line(searched > 0 && stores(&g, Kind::Drink) >= 2, "cupboards are searched and emptied into the bag");

    // the day makes hungry and thirsty
    play_until(&mut g, &mut p, 17.0);
    let (food, water) = (survival(&g).needs.food, survival(&g).needs.water);
    report(&g);
    let ate = use_one(&mut g, Kind::Food);
    let drank = use_one(&mut g, Kind::Drink);
    report(&g);
    c.line(!survival(&g).dead && food < 60.0 && water < 60.0 && ate && drank && survival(&g).needs.food > food && survival(&g).needs.water > water, "by evening it is hungry and thirsty, eats and drinks");

    // a shot is heard: a walker that looks the other way, first left alone, then with a real shot
    survival_mut(&mut g).command("give", "pistol");
    survival_mut(&mut g).command("give", "ammo9 30");
    let hand = (0..survival(&g).bag.slots.len()).find(|i| survival(&g).bag.slot(*i).map(|s| s.item) == Some(item::PISTOL));
    if let Some(i) = hand {
        survival_mut(&mut g).hand = i;
    }
    frame(&mut g, &input(fang::host::KEY_R, 0));
    for _i in 0..120 {
        frame(&mut g, &input(0, 0));
    }
    let (x, y) = (g.ch.x, g.ch.y);
    let yaw = g.ch.yaw;
    let mut drawn = false;
    let mut id = 0;
    for k in 0..16 {
        // behind the player's back, somewhere it can stand
        let a = yaw + PI + 0.39 * (k as f32);
        let (zx, zy) = (x - (sin(a) as f64) * 550.0, y - (cos(a) as f64) * 550.0);
        if g.can_stand(zx, zy) {
            let z = g.world.footing(zx, zy);
            id = survival_mut(&mut g).foes.spawn(foe::WALKER, zx, zy, z, a, Mind::Idle, false);
            break;
        }
    }
    let mind = |g: &Game| -> Option<Mind> { survival(g).foes.list.iter().find(|z| z.id == id).map(|z| z.mind) };
    for _i in 0..30 {
        frame(&mut g, &input(0, 0));
    }
    let calm = mind(&g) == Some(Mind::Idle) || mind(&g) == Some(Mind::Wander);
    frame(&mut g, &input(0, BUTTON_RIGHT));
    frame(&mut g, &input(0, BUTTON_RIGHT | BUTTON_LEFT));
    let shot = seen(&g, EventKind::Shot) == 1;
    for _i in 0..30 {
        frame(&mut g, &input(0, 0));
        let m = mind(&g);
        drawn = drawn || (m.is_some() && m != Some(Mind::Idle) && m != Some(Mind::Wander));
    }
    c.line(calm && shot && drawn, "a real shot draws a zombie that had not noticed the player");

    // the night
    while survival(&g).night.lived == 0 && !survival(&g).dead {
        let (keys, buttons) = play(&mut g, &mut p, false);
        frame(&mut g, &input(keys, buttons));
        if survival(&g).needs.water < 35.0 {
            use_one(&mut g, Kind::Drink);
        }
        if survival(&g).needs.food < 35.0 {
            use_one(&mut g, Kind::Food);
        }
    }
    report(&g);
    c.line(survival(&g).night.lived == 1 && !survival(&g).dead && survival(&g).kills > 0, "it lives through the first night's pack");

    // the end, and a new life
    survival_mut(&mut g).command("night", "");
    let mut frames = 0;
    while !survival(&g).dead && frames < 60 * 60 * 13 {
        frame(&mut g, &input(0, 0));
        frames += 1;
    }
    report(&g);
    let died = survival(&g).dead;
    let again: Input = input(KEY_RESTART, 0);
    frame(&mut g, &again);
    frame(&mut g, &input(0, 0));
    report(&g);
    let s = survival(&g);
    c.line(died && !s.dead && s.needs.health == 100.0 && s.kills == 0 && s.night.lived == 0, "standing still the second night kills, and Enter starts a new life");
}
