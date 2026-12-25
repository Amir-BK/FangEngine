// The checks of bullets that fly, in the game (worldlib's survive_rounds.rs): which mode has them, that a hit takes its time, what stops a
// round, the sights' distance, the wind, and a shot out of a car. The rules of flight alone are in ballistics.rs, a shot without them in fight.rs.

use fang::host::{BUTTON_LEFT, BUTTON_RIGHT, KEY_RESTART};
use fang::math::{atan2, cos, sin, PI};
use survival::ballistics;
use survival::foe::{self, FoeKind};
use survival::mode::{ARCADE, HARDCORE};
use survival::senses::Mind;
use survival::weapon;
use worldlib::game::Game;
use worldlib::obstacle::{Obstacle, KIND_TRUNK};
use worldlib::skies::Skies;
use worldlib::survive::EventKind;

use crate::fight::{aim_at, arm, clear_way, hold_still, put, wait, wall_places, zombie_hp};
use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

// One pull, aimed already: the frames until the hit is told (0: in the frame of the shot, None: not within `most`).
fn pull(g: &mut Game, most: u32) -> Option<u32> {
    hold_still(g);
    frame(g, &input(0, BUTTON_RIGHT | BUTTON_LEFT));
    for n in 0..most {
        if seen(g, EventKind::Hit) > 0 {
            return Some(n);
        }
        wait(g, 1, 0, BUTTON_RIGHT);
    }
    None
}

fn switches(c: &mut Check) {
    let mut g = Game::with_options(6, true, true, false);
    g.mode = HARDCORE;
    g.enable_survival();
    let slow = survival(&g).ballistics;
    g.set_ballistics(Some(false));
    let off = survival(&g).ballistics;
    survival_mut(&mut g).needs.health = 0.0;
    wait(&mut g, 3, 0, 0);
    wait(&mut g, 1, KEY_RESTART, 0);
    wait(&mut g, 1, 0, 0);
    let after = survival(&g).ballistics;
    let alive = !survival(&g).dead;
    g.set_ballistics(None);
    c.line(slow && !off && survival(&g).ballistics, "bullets fly in hardcore, unless switched off, and again when the mode decides");
    c.line(alive && !after, "what was chosen holds for the life after a death");
    let mut g = Game::with_options(6, true, true, false);
    g.mode = ARCADE;
    g.enable_survival();
    let quick = survival(&g).ballistics;
    g.set_ballistics(Some(true));
    c.line(!quick && survival(&g).ballistics, "in arcade they do not, unless switched on");
}

// A hit comes when the round gets there; without ballistics in the frame of the shot, and nothing is ever in the air.
fn hits(c: &mut Check, g: &mut Game, yaw: f32) {
    let cases: [(u8, f64, f64); 5] = [(weapon::PISTOL, 220.0, 34.0), (weapon::PISTOL, 500.0, 34.0), (weapon::MOSIN, 500.0, 34.0), (weapon::RIFLE, 500.0, 34.0), (weapon::SHOTGUN, 220.0, 34.0)];
    for k in 0..cases.len() {
        let (w, far, high) = cases[k];
        g.set_ballistics(Some(false));
        arm(g, w);
        put(g, foe::WALKER, yaw, far);
        g.boom.yaw = yaw;
        aim_at(g, high, BUTTON_RIGHT);
        let there = pull(g, 30);
        let none = survival(g).fight.rounds.is_empty();
        g.set_ballistics(Some(true));
        arm(g, w);
        put(g, foe::WALKER, yaw, far);
        g.boom.yaw = yaw;
        aim_at(g, high, BUTTON_RIGHT);
        let took = pull(g, 60);
        // (it starts abreast of the player's own chest and meets the body's near side, in a frame that it goes through a part of)
        let want = far / ballistics::load(w).speed * 60.0;
        let ok = match took {
            Some(n) => (n as f64) > want - 2.0 && (n as f64) < want * 1.2 + 1.0,
            None => false,
        };
        if !(ok && there == Some(0) && none) {
            println!("      without {:?}, with {:?}, wanted about {:.1}", there, took, want);
        }
        c.line(ok && there == Some(0) && none, &format!("{} at {:.0} units: at once without ballistics, after {} frames with them", weapon::def(w).name, far, took.unwrap_or(0)));
    }
}

// Shots until a walker is dead, near by: as many as without ballistics (check_kills in fight.rs), but for the shotgun farther off.
fn kills(c: &mut Check, g: &mut Game, yaw: f32) {
    let cases: [(u8, FoeKind, f64, f64, u32, &str); 15] = [
        (weapon::PISTOL, foe::WALKER, 220.0, 34.0, 2, "pistol: 2 to the body"),
        (weapon::PISTOL, foe::WALKER, 220.0, 56.0, 1, "pistol: 1 to the head"),
        (weapon::PISTOL, foe::WALKER, 31.0, 34.0, 2, "pistol against one that touches the player: 2"),
        (weapon::PISTOL, foe::POLICE, 220.0, 34.0, 7, "pistol against a police vest: 7"),
        (weapon::PISTOL, foe::POLICE, 220.0, 56.0, 2, "and 2 to the head"),
        (weapon::SMG, foe::WALKER, 220.0, 34.0, 3, "submachine gun: 3"),
        (weapon::SMG, foe::FERAL, 220.0, 24.0, 2, "2 for a feral"),
        (weapon::SMG, foe::POLICE, 220.0, 34.0, 9, "9 against a police vest"),
        (weapon::SMG, foe::WALKER, 550.0, 34.0, 3, "submachine gun at 16 m: 3"),
        (weapon::SHOTGUN, foe::WALKER, 110.0, 34.0, 1, "shotgun near by: 1"),
        (weapon::SHOTGUN, foe::WALKER, 390.0, 34.0, 1, "shotgun at 12 m: 1, where without ballistics it takes 2: more of a round pattern gets there than of a flat fan"),
        (weapon::MOSIN, foe::WALKER, 500.0, 34.0, 1, "Mosin-Nagant: 1"),
        (weapon::GARAND, foe::WALKER, 500.0, 34.0, 1, "Garand: 1"),
        (weapon::WINCHESTER, foe::WALKER, 500.0, 34.0, 1, "Winchester: 1"),
        (weapon::RIFLE, foe::WALKER, 500.0, 34.0, 1, "hunting rifle: 1"),
    ];
    for k in 0..cases.len() {
        let (w, kind, far, high, want, what) = cases[k];
        arm(g, w);
        put(g, kind, yaw, far);
        g.boom.yaw = yaw;
        let mut n = 0;
        let mut head = 0;
        while n < 12 && survival(g).foes.list[0].alive() {
            aim_at(g, high, BUTTON_RIGHT);
            hold_still(g);
            frame(g, &input(0, BUTTON_RIGHT | BUTTON_LEFT));
            n += 1;
            for _f in 0..((weapon::def(w).cooldown * 60.0) as u32 + 15) {
                head += seen(g, EventKind::Headshot);
                wait(g, 1, 0, BUTTON_RIGHT);
            }
        }
        if n != want {
            println!("      took {}, {:.1} left", n, zombie_hp(g));
        }
        c.line(n == want && (head > 0) == (high == 56.0), what);
    }
}

// Behind a wall and behind a trunk nobody is hit, and what stopped it has the mark.
fn stopped(c: &mut Check, g: &mut Game, yaw: f32) {
    arm(g, weapon::PISTOL);
    put(g, foe::WALKER, yaw, 220.0);
    g.boom.yaw = yaw;
    aim_at(g, 34.0, BUTTON_RIGHT);
    let (x, y, z) = (g.ch.x - (sin(yaw) as f64) * 110.0, g.ch.y - (cos(yaw) as f64) * 110.0, g.ch.z);
    if let Some(at) = g.world.get((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
        let had = g.world.slots[at].obs.len();
        g.world.slots[at].obs.push(Obstacle::circle(KIND_TRUNK, x, y, 30.0, z - 5.0, z + 90.0));
        let hit = pull(g, 8); // (no longer: dust does not stay)
        g.world.slots[at].obs.truncate(had);
        let marks = &survival(g).fight.marks;
        c.line(hit.is_none() && marks.len() == 1 && !marks[0].flesh && survival(g).fight.rounds.is_empty(), "a trunk stops a round in flight");
    } else {
        c.line(false, "a trunk stops a round in flight (no chunk there)");
    }
    // what grows or stands there after the shot counts too: the round is on its way, not there yet
    arm(g, weapon::PISTOL);
    put(g, foe::WALKER, yaw, 500.0);
    g.boom.yaw = yaw;
    aim_at(g, 34.0, BUTTON_RIGHT);
    hold_still(g);
    frame(g, &input(0, BUTTON_RIGHT | BUTTON_LEFT));
    let away = survival(g).fight.rounds.len() == 1;
    survival_mut(g).foes.list[0].x += (cos(yaw) as f64) * 120.0;
    survival_mut(g).foes.list[0].y -= (sin(yaw) as f64) * 120.0;
    let mut hit = 0;
    for _f in 0..40 {
        wait(g, 1, 0, BUTTON_RIGHT);
        hit += seen(g, EventKind::Hit);
    }
    c.line(away && hit == 0, "one that steps aside while the round is on its way is not hit");
    let (a, b, floor) = match wall_places(g) {
        Some(v) => v,
        None => return c.line(false, "an outer wall of a house is found"),
    };
    let to_wall = atan2(-((b.0 - a.0) as f32), -((b.1 - a.1) as f32));
    let home = (g.ch.x, g.ch.y);
    g.teleport(a.0, a.1, to_wall);
    wait(g, 30, 0, 0);
    for w in [weapon::PISTOL, weapon::RIFLE] {
        arm(g, w);
        survival_mut(g).foes.spawn(foe::WALKER, b.0, b.1, floor, to_wall + PI, Mind::Idle, false);
        g.boom.yaw = to_wall;
        aim_at(g, 34.0, BUTTON_RIGHT);
        let before = zombie_hp(g);
        let hit = pull(g, 30);
        c.line(hit.is_none() && zombie_hp(g) == before, &format!("{}: a wall stops it, also with somebody right behind it", weapon::def(w).name));
        wait(g, 60, 0, 0);
    }
    g.teleport(home.0, home.1, yaw);
    wait(g, 60, 0, 0);
}

// Where a round fired upwards is after `frames`, and how steep it left. The same rolls each time (arm).
fn sent(g: &mut Game, w: u8, zero: u8, yaw: f32, frames: u32) -> ([f64; 3], f64) {
    arm(g, w);
    survival_mut(g).fight.zero[w as usize] = zero;
    g.boom.yaw = yaw;
    g.boom.tilt = -0.2;
    g.boom.kick = [0.0; 2]; // (what is left of the shot before)
    g.boom.back = [0.0; 2];
    wait(g, 45, 0, BUTTON_RIGHT);
    frame(g, &input(0, BUTTON_RIGHT | BUTTON_LEFT));
    if survival(g).fight.rounds.len() != 1 {
        return ([0.0; 3], 0.0);
    }
    let v = survival(g).fight.rounds[0].round.v;
    let steep = atan2(v[2] as f32, (v[0] * v[0] + v[1] * v[1]).sqrt() as f32) as f64;
    wait(g, frames, 0, BUTTON_RIGHT);
    if survival(g).fight.rounds.len() != 1 {
        return ([0.0; 3], 0.0);
    }
    (survival(g).fight.rounds[0].round.at, steep)
}

fn sights_and_wind(c: &mut Check, g: &mut Game, yaw: f32) {
    let w = weapon::PISTOL;
    let (still, near) = sent(g, w, 1, yaw, 20);
    let (_, far) = sent(g, w, 2, yaw, 20);
    let want = ballistics::lift(w, 50.0) - ballistics::lift(w, 25.0);
    c.line((far - near - want).abs() < 0.1 * want, "sights set to 50 m point the barrel higher than at 25 m");
    c.line(survival(g).zero_of(w) == 50.0 && survival(g).zero_of(weapon::RIFLE) == 75.0, "each gun has its own distance");
    g.skies = Skies::start(&g.world.seed, "storm");
    c.line(g.skies.is_some(), "a storm");
    let (blown, _) = sent(g, w, 1, yaw, 20);
    let wind = survival(g).wind;
    let hard = (wind[0] * wind[0] + wind[1] * wind[1]).sqrt();
    let (dx, dy) = (blown[0] - still[0], blown[1] - still[1]);
    let with = (dx * wind[0] + dy * wind[1]) / hard.max(1.0);
    let across = (dx * wind[1] - dy * wind[0]) / hard.max(1.0);
    println!("      wind {:.0} units a second: after a third of a second the round is {:.1} farther along it, {:.1} across", hard, with, across.abs());
    c.line(hard > 50.0 && still[0] != 0.0 && blown[0] != 0.0 && with > 0.5 && with > across.abs(), "a storm carries a round along with it");
    g.skies = None;
    wait(g, 1, 0, 0);
    let wind = survival(g).wind;
    c.line(wind[0] == 0.0 && wind[1] == 0.0, "without weather there is no wind");
}

// Out of a car window: whoever the car's aim has picked is hit, after the round's time.
fn from_a_car(c: &mut Check, g: &mut Game, yaw: f32) {
    let (x, y) = (g.ch.x, g.ch.y);
    let mut frames = Vec::new();
    for on in [false, true] {
        g.set_ballistics(Some(on));
        arm(g, weapon::PISTOL);
        if let Some(cars) = g.cars.as_mut() {
            cars.put_driven(&g.world, x, y, atan2(-(cos(yaw)), -(sin(yaw))) as f64, 0, 0);
        }
        g.boom.yaw = yaw;
        wait(g, 30, 0, 0);
        put(g, foe::WALKER, yaw, 300.0);
        wait(g, 5, 0, 0);
        hold_still(g);
        let before = zombie_hp(g);
        frame(g, &input(0, BUTTON_LEFT));
        let shot = seen(g, EventKind::Shot);
        let mut n = 0;
        while n < 40 && zombie_hp(g) == before {
            wait(g, 1, 0, 0);
            n += 1;
        }
        frames.push((shot, n));
        if let Some(cars) = g.cars.as_mut() {
            cars.driven = None;
        }
        wait(g, 30, 0, 0);
    }
    println!("      out of a car, (shots, frames to the hit): {:?}", frames);
    c.line(frames[0] == (1, 0) && frames[1].0 == 1 && frames[1].1 >= 2 && frames[1].1 < 12, "out of a car window whoever is aimed at is hit, after the round's time");
}

pub fn run(c: &mut Check) {
    switches(c);
    let mut g = new_game();
    wait(&mut g, 600, 0, 0);
    let yaw = clear_way(&mut g, 560.0);
    hits(c, &mut g, yaw);
    kills(c, &mut g, yaw);
    stopped(c, &mut g, yaw);
    sights_and_wind(c, &mut g, yaw);
    from_a_car(c, &mut g, yaw);
}
