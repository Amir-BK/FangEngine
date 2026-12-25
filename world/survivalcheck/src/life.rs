// life - one whole life, played by balance.rs's simple player with the keys and buttons of a person: it picks up what lies near the
// start, takes food and drink off the furniture, gets hungry and thirsty through the day and eats and drinks, fires a shot that draws a zombie, lives
// through the first night's pack, then stands still until it is dead, and starts again. The report lines are the same text from
// every compiler (tools/check-survival.sh compares them). Only the ways into the houses are not walked: loot.rs does that.

use fang::host::{Input, BUTTON_LEFT, BUTTON_RIGHT, KEY_1, KEY_E, KEY_RESTART, KEY_UP};
use fang::math::{atan2, sin, cos, PI};
use survival::bag::Cell;
use survival::foe;
use survival::item::{self, Kind};
use survival::senses::Mind;
use worldlib::game::Game;
use worldlib::survive::{Action, EventKind};

use crate::balance::{play, Player};
use crate::harness::{frame, input, new_game, report, seen, survival, survival_mut, Check, take_in_hand};
use crate::loot::{open_specs, take, things_of};

// How many things of a kind are in the bag.
fn stores(g: &Game, kind: Kind) -> u32 {
    let mut n = 0;
    for e in survival(g).bag.list.iter() {
        if item::def(e.item).kind == kind {
            n += e.count as u32;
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

// Eats or drinks by the number key of that kind of thing. When what the key named is eaten up, another of the sort is dragged onto the
// last key.
fn use_one(g: &mut Game, kind: Kind) -> bool {
    let n = match survival(g).key_of(kind) {
        Some(n) => n,
        None => {
            let cell = match survival(g).bag.list.iter().find(|e| item::def(e.item).kind == kind) {
                Some(e) => Cell::of(e),
                None => return false,
            };
            survival_mut(g).act(Action::Bind(8, cell));
            frame(g, &input(0, 0));
            9
        }
    };
    let keys = [KEY_1, KEY_1 << 1, KEY_1 << 2, KEY_1 << 3, fang::host::KEY_5, fang::host::KEY_6, fang::host::KEY_7, fang::host::KEY_8, fang::host::KEY_9];
    frame(g, &input(keys[n - 1], 0));
    let used = seen(g, EventKind::Used) > 0;
    frame(g, &input(0, 0));
    used
}

pub fn run(c: &mut Check) {
    let mut g = new_game();
    let mut p = Player::new();
    for _i in 0..300 {
        frame(&mut g, &input(0, 0));
    }
    // (a day's food and drink take a pack: a T-shirt and jeans hold little)
    survival_mut(&mut g).bag.add(item::TACTICAL_PACK, 1);
    // what lies near the start
    let things: Vec<(f64, f64)> = survival(&g).loot.ground.iter().map(|t| (t.x, t.y)).collect();
    for i in 0..things.len() {
        let far = ((things[i].0 - g.ch.x) * (things[i].0 - g.ch.x) + (things[i].1 - g.ch.y) * (things[i].1 - g.ch.y)).sqrt();
        if far < 400.0 && walk_to(&mut g, things[i].0, things[i].1) {
            tap(&mut g, KEY_E);
        }
    }
    let got = survival(&g).bag.count(item::BAT) == 1 && survival(&g).bag.count(item::WATER) > 0;
    report(&g);
    c.line(got, "the food, the water and the bat of the start are walked to and picked up");

    // food and drink off the furniture of the houses about, until there is enough for a day and a night
    let mut taken = 0;
    let specs = open_specs(&g);
    let enough = |g: &Game| stores(g, Kind::Drink) >= 6 && stores(g, Kind::Food) >= 3;
    for h in 0..specs.len().min(24) {
        if enough(&g) {
            break;
        }
        let list = things_of(&mut g, &specs[h]);
        for t in list.iter() {
            let kind = item::def(t.stack.item).kind;
            if !enough(&g) && (kind == Kind::Food || kind == Kind::Drink) && take(&mut g, &specs[h], t) {
                taken += 1;
            }
        }
    }
    println!("      {} things taken: {} to eat, {} to drink", taken, stores(&g, Kind::Food), stores(&g, Kind::Drink));
    report(&g);
    c.line(taken > 0 && stores(&g, Kind::Drink) >= 2, "food and drink are picked up where they lie in houses");

    // the day makes hungry and thirsty
    play_until(&mut g, &mut p, 17.0);
    let (food, water) = (survival(&g).needs.food, survival(&g).needs.water);
    report(&g);
    let ate = use_one(&mut g, Kind::Food);
    let drank = use_one(&mut g, Kind::Drink);
    report(&g);
    c.line(!survival(&g).dead && food < 60.0 && water < 60.0 && ate && drank && survival(&g).needs.food > food && survival(&g).needs.water > water, "by evening it is hungry and thirsty, eats and drinks");

    // a shot is heard: a walker that looks the other way, first left alone, then with a real shot
    // (the houses have filled the pack: the bat goes to the side, so that the pistol has the hands, and a can makes room for rounds)
    let mut home = None;
    let _ = survival_mut(&mut g).bag.put_away(&mut home);
    let can = survival(&g).bag.list.iter().find(|e| item::def(e.item).kind == Kind::Food).map(|e| Cell::of(e));
    if let Some(cell) = can {
        let _ = survival_mut(&mut g).bag.take(cell, 1);
    }
    survival_mut(&mut g).command("give", "pistol");
    survival_mut(&mut g).command("give", "ammo9 30");
    let _ = take_in_hand(survival_mut(&mut g), item::PISTOL);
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
