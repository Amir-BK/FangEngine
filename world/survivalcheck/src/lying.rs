// The checks of lying down (worldlib's survive_lying.rs, lying.rs; docs/design/arms.md): the way down and up, C and Space, what gets one up,
// no room at a wall, ground too steep, the crawl, the heights shots and the camera come from, and that nothing of the figure goes under the
// ground.

use fang::host::{BUTTON_LEFT, BUTTON_RIGHT, KEY_A, KEY_C, KEY_DOWN, KEY_FIRE, KEY_THRUST, KEY_UP, KEY_Z};
use fang::math::{PI, TWO_PI, Vec3};
use survival::weapon;
use worldlib::character::BODY_RADIUS;
use worldlib::game::Game;
use worldlib::lying;
use worldlib::survive::{EventKind, CHEST};

use crate::harness::{seen, survival, survival_mut, Check};
use crate::sights::{clear_way, fresh, hold, raise, up};
use crate::steady::wander_with;

fn press(g: &mut Game, key: u64) {
    hold(g, 1, key, 0);
}

fn armed(w: u8) -> Game {
    let mut g = fresh(w);
    g.arms_on = true;
    if let Some(yaw) = clear_way(&mut g, 300.0) {
        g.ch.yaw = yaw;
        g.boom.yaw = yaw;
    }
    hold(&mut g, 20, 0, 0);
    g
}

// Flat on the ground.
fn lie(g: &mut Game) {
    press(g, KEY_Z);
    hold(g, 60, 0, 0);
}

fn flat(g: &Game) -> bool {
    g.ch.prone >= 1.0 && survival(g).lying
}

fn on_feet(g: &Game) -> bool {
    g.ch.prone <= 0.0 && !survival(g).lying && !survival(g).player.lying
}

// The frames until `done`, at most `most`.
fn until(g: &mut Game, most: u32, done: &dyn Fn(&Game) -> bool) -> u32 {
    let mut n = 0;
    while n < most && !done(g) {
        hold(g, 1, 0, 0);
        n += 1;
    }
    n
}

// The lowest that any joint of the figure is over the ground under it, game units.
fn lowest(g: &mut Game) -> f64 {
    let (ox, oy) = (g.ch.x, g.ch.y);
    let model = g.ch.pose(ox, oy);
    let mut low = 100.0f64;
    for bone in [0, 3, 5, 8, 9, 12, 13, 15, 16, 17, 19, 20, 21] {
        let p = model.transform_point(g.ch.bones()[bone].transform_point(Vec3::ZERO));
        let (x, y, z) = (ox + (p.x as f64) * 100.0, oy + (p.z as f64) * 100.0, (p.y as f64) * 100.0);
        low = low.min(z - g.world.stand(x, y, g.ch.z));
    }
    low
}

fn ways(c: &mut Check) {
    let mut g = armed(weapon::RIFLE);
    let head = |g: &mut Game| {
        g.ch.pose(g.ch.x, g.ch.y);
        g.ch.bone_y(5)
    };
    let (stood, cam) = (head(&mut g), g.cam.alt - g.ch.z);
    press(&mut g, KEY_Z);
    let down = until(&mut g, 120, &flat) + 1;
    hold(&mut g, 60, 0, 0);
    let (lay, low_cam) = (head(&mut g), g.cam.alt - g.ch.z);
    println!("      down in {} frames; the head {:.2} -> {:.2} m, the camera {:.0} -> {:.0} units over the ground", down, stood, lay, cam, low_cam);
    c.line(flat(&g) && down >= 42 && down <= 45 && stood > 1.4 && lay < 0.45 && low_cam < cam - 15.0, "Z lies down in 0.7 s, and the head and the camera come down");
    press(&mut g, KEY_Z);
    let rose = until(&mut g, 120, &on_feet) + 1;
    hold(&mut g, 30, 0, 0);
    c.line(rose >= 54 && rose <= 57 && head(&mut g) > 1.4 && !survival(&g).sneaking, "Z again gets up, in 0.9 s");

    lie(&mut g);
    press(&mut g, KEY_C);
    until(&mut g, 120, &on_feet);
    hold(&mut g, 60, 0, 0);
    c.line(on_feet(&g) && survival(&g).sneaking && g.ch.crouch > 0.99, "C gets up to a crouch");
    press(&mut g, KEY_Z);
    hold(&mut g, 60, 0, 0);
    let lay = flat(&g) && !survival(&g).sneaking;
    press(&mut g, KEY_FIRE);
    until(&mut g, 120, &on_feet);
    c.line(lay && on_feet(&g) && !survival(&g).sneaking, "from a crouch Z lies down, and Space stands up");
    // half way up and down again
    lie(&mut g);
    press(&mut g, KEY_Z);
    hold(&mut g, 20, 0, 0);
    let half = g.ch.prone;
    press(&mut g, KEY_Z);
    hold(&mut g, 2, 0, 0);
    let again = g.ch.prone > half - 0.05;
    hold(&mut g, 60, 0, 0);
    c.line(half > 0.4 && half < 0.8 && again && flat(&g), "Z half way up lies down again");

    let mut g = fresh(weapon::RIFLE);
    press(&mut g, KEY_Z);
    hold(&mut g, 60, 0, 0);
    c.line(g.ch.prone == 0.0 && !survival(&g).lying, "without arms Z lies nobody down");
}

// What a lying player can do, and on the way there cannot.
fn shots(c: &mut Check) {
    let mut g = armed(weapon::RIFLE);
    survival_mut(&mut g).foes.list.clear();
    let full = survival(&g).rounds().0;
    press(&mut g, KEY_Z);
    let mut fired = 0;
    for _f in 0..20 {
        hold(&mut g, 1, 0, BUTTON_LEFT);
        fired += seen(&g, EventKind::Shot);
        hold(&mut g, 1, 0, 0);
    }
    let between = g.ch.prone;
    let hidden = survival(&g).player.lying;
    hold(&mut g, 40, 0, 0);
    c.line(fired == 0 && between > 0.5 && between < 1.0 && survival(&g).rounds().0 == full, "on the way down nothing is fired");
    c.line(!hidden && survival(&g).player.lying, "one is hidden as who lies only once flat");
    let chest = g.ch.lowered(g.ch.z + CHEST, lying::CHEST_UP) - g.ch.z;
    hold(&mut g, 1, 0, BUTTON_LEFT);
    let shot = seen(&g, EventKind::Shot);
    let tracer = survival(&g).fight.tracers.last().map(|t| t.az as f64 - g.ch.z);
    println!("      lying, a shot starts {:.0} units over the ground (the rules' chest at {:.0})", tracer.unwrap_or(-1.0), chest);
    c.line(shot == 1 && chest < 14.0 && tracer.map_or(false, |h| h > 0.0 && h < 16.0) && flat(&g), "lying one shoots, from the lying height");
    hold(&mut g, 90, 0, 0);
    raise(&mut g);
    hold(&mut g, 20, 0, 0);
    let eye = g.cam.alt - g.ch.z;
    c.line(up(&g) && eye > 12.0 && eye < 17.0, "down the sights the eye is 14 units over the ground");
    press(&mut g, KEY_C);
    hold(&mut g, 10, 0, 0);
    let lowered = g.boom.sights < 1.0;
    hold(&mut g, 80, 0, 0);
    let eye = g.cam.alt - g.ch.z;
    c.line(lowered && up(&g) && g.boom.sights >= 1.0 && eye > 35.0, "getting up lowers the view and gives it back");
}

// Lying a gun wanders a quarter as much as standing.
fn sways(c: &mut Check) {
    let mut most = [0.0f64; 2];
    let mut stayed = true;
    for (i, down) in [false, true].iter().enumerate() {
        let mut g = armed(weapon::MOSIN);
        survival_mut(&mut g).foes.list.clear();
        g.set_ballistics(Some(false));
        if *down {
            lie(&mut g);
        }
        raise(&mut g);
        hold(&mut g, 30, 0, 0);
        let mut last = 0.0;
        for _k in 0..30 {
            survival_mut(&mut g).foes.list.clear(); // or one comes up and gets the lying one to his feet
            most[i] = most[i].max(wander_with(&mut g, 30, 0, 0, &mut last).0);
        }
        stayed = stayed && flat(&g) == *down;
    }
    println!("      at 30 m down the sights: {:.1} units standing, {:.1} lying", most[0] * 1000.0, most[1] * 1000.0);
    c.line(stayed && most[1] > 0.15 * most[0] && most[1] < 0.4 * most[0], "lying a gun wanders a quarter as much");
}

fn gets_up(c: &mut Check) {
    let mut g = armed(weapon::KNIFE);
    lie(&mut g);
    let lay = flat(&g);
    let mut swung = 0;
    for _f in 0..90 {
        hold(&mut g, 1, 0, BUTTON_LEFT);
        swung += seen(&g, EventKind::Swing);
    }
    let held = on_feet(&g);
    hold(&mut g, 2, 0, 0);
    hold(&mut g, 1, 0, BUTTON_LEFT);
    let after = seen(&g, EventKind::Swing);
    c.line(lay && held && swung == 0 && after == 1, "a click with a knife gets one up and does nothing else; the next one swings");
    lie(&mut g);
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    survival_mut(&mut g).hurt_player(1.0, x + 30.0, y, z, false);
    hold(&mut g, 90, 0, 0);
    c.line(on_feet(&g), "a blow gets one up");
    lie(&mut g);
    survival_mut(&mut g).needs.health = 0.0;
    hold(&mut g, 90, 0, 0);
    c.line(survival(&g).dead && g.ch.prone >= 1.0, "who dies lying stays down");
}

// Somewhere near the start where one stands free but cannot lie along `yaw`: a wall or a trunk within reach of head or feet.
fn by_a_wall(g: &mut Game) -> Option<(f64, f64, f32)> {
    let mut scratch = Vec::new();
    let (sx, sy) = (g.ch.x, g.ch.y);
    for ring in 1..80 {
        for k in 0..(ring * 8) {
            let a = TWO_PI * (k as f32) / ((ring * 8) as f32);
            let (x, y) = (sx + 12.0 * (ring as f64) * (fang::math::cos(a) as f64), sy + 12.0 * (ring as f64) * (fang::math::sin(a) as f64));
            let z = g.world.footing(x, y);
            let (mut px, mut py) = (x, y);
            if g.world.collide_circle(&mut px, &mut py, BODY_RADIUS, z, &mut scratch) || g.world.indoors(x, y, z + 30.0) {
                continue;
            }
            for turn in 0..4 {
                let yaw = -PI + 0.5 * PI * (turn as f32);
                // blocked here, free 40 units back along the same line
                let (bx, by) = (x + 40.0 * (fang::math::sin(yaw) as f64), y + 40.0 * (fang::math::cos(yaw) as f64));
                if !lying::room(&g.world, x, y, z, yaw, &mut scratch) && lying::room(&g.world, bx, by, g.world.footing(bx, by), yaw, &mut scratch) && !lying::too_steep(&g.world, bx, by, g.world.footing(bx, by), yaw) {
                    return Some((x, y, yaw));
                }
            }
        }
    }
    None
}

fn walls(c: &mut Check) {
    let mut g = armed(weapon::RIFLE);
    let (x, y, yaw) = match by_a_wall(&mut g) {
        Some(p) => p,
        None => return c.line(false, "a place beside a wall"),
    };
    g.ch.place(x, y, yaw);
    g.boom.yaw = yaw;
    hold(&mut g, 20, 0, 0);
    press(&mut g, KEY_Z);
    hold(&mut g, 2, 0, 0);
    let s = survival(&g);
    c.line(g.ch.prone == 0.0 && !s.lying && s.lie_told > 0.0 && s.lie_no == worldlib::survive_lying::NO_ROOM, "with no room at a wall one stays up, and the screen says so");
    // from a little way back: crawl at it, and turn beside it
    let (bx, by) = (x + 40.0 * (fang::math::sin(yaw) as f64), y + 40.0 * (fang::math::cos(yaw) as f64));
    g.ch.place(bx, by, yaw);
    g.boom.yaw = yaw;
    hold(&mut g, 20, 0, 0);
    lie(&mut g);
    let lay = flat(&g);
    let mut free = true;
    let mut scratch = Vec::new();
    let mut moved = 0.0f64;
    for f in 0..600 {
        let was = (g.ch.x, g.ch.y);
        if f > 300 {
            g.boom.yaw += 0.02;
        }
        hold(&mut g, 1, if f > 300 && f % 100 > 50 { 0 } else { KEY_UP }, if f > 300 { BUTTON_RIGHT } else { 0 });
        moved += ((g.ch.x - was.0).powi(2) + (g.ch.y - was.1).powi(2)).sqrt();
        let now = lying::room(&g.world, g.ch.x, g.ch.y, g.ch.z, g.ch.yaw, &mut scratch);
        free = free && now;
    }
    c.line(lay && free && moved > 10.0, "crawling and turning, neither head nor feet go into the wall");
}

fn crawls(c: &mut Check) {
    let mut g = armed(weapon::RIFLE);
    lie(&mut g);
    let mut low = 100.0f64;
    let mut go = |g: &mut Game, keys: u64, buttons: u8| {
        hold(g, 30, keys, buttons);
        let (x, y) = (g.ch.x, g.ch.y);
        for _f in 0..60 {
            hold(g, 1, keys, buttons);
            low = low.min(lowest(g));
        }
        ((g.ch.x - x).powi(2) + (g.ch.y - y).powi(2)).sqrt()
    };
    let ahead = go(&mut g, KEY_UP | KEY_THRUST, 0);
    let back = go(&mut g, KEY_DOWN, 0);
    let aside = go(&mut g, KEY_A, BUTTON_RIGHT);
    println!("      a second of crawling: {:.0} units ahead (the sprint key held), {:.0} back, {:.0} aside", ahead, back, aside);
    c.line((ahead - 24.0).abs() < 1.5 && (back - 16.0).abs() < 1.5 && (aside - 16.0).abs() < 1.5 && !survival(&g).player.sprinting, "it crawls at 24 a second ahead, 16 aside and back, and never sprints");
    for _f in 0..20 {
        press(&mut g, KEY_Z);
        for _k in 0..70 {
            hold(&mut g, 1, 0, 0);
            low = low.min(lowest(&mut g));
        }
        if on_feet(&g) {
            break;
        }
    }
    c.line(low > -2.5, "and nothing of the figure goes under the ground, crawling or getting up");
}

fn slopes(c: &mut Check) {
    let mut g = armed(weapon::RIFLE);
    g.world.set_relief(true);
    g.teleport(g.ch.x, g.ch.y, g.ch.yaw);
    let mut scratch = Vec::new();
    let mut steep: Option<(f64, f64, f32)> = None;
    let mut gentle: Option<(f64, f64, f32)> = None;
    let start = (g.ch.x, g.ch.y);
    // a grid over the island: by the lie of the land alone, then the place itself with what stands there
    let rise_at = |g: &Game, x: f64, y: f64| (g.world.footing(x, y - 22.0) - g.world.footing(x, y + 22.0)) / 44.0;
    let mut tried = 0;
    'search: for i in 0..600 {
        for j in 0..600 {
            let (x, y) = (start.0 - 180000.0 + 600.0 * (i as f64), start.1 - 180000.0 + 600.0 * (j as f64));
            if ((worldgen::relief::height(&g.world.seed, x, y - 40.0) - worldgen::relief::height(&g.world.seed, x, y + 40.0)) / 80.0).abs() <= 0.85 {
                continue;
            }
            tried += 1;
            g.world.stream((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, 1, 0);
            if g.world.water_over(x, y) <= -1.0 && lying::room(&g.world, x, y, g.world.footing(x, y), 0.0, &mut scratch) && rise_at(&g, x, y).abs() > 0.8 {
                steep = Some((x, y, 0.0));
            }
            // and somewhere near it, a gentle part of the same hill
            for k in 0..100 {
                let (x, y) = (x + 90.0 * ((k % 10) as f64) - 450.0, y + 90.0 * ((k / 10) as f64) - 450.0);
                let rise = rise_at(&g, x, y);
                let level = (g.world.footing(x + 10.0, y) - g.world.footing(x - 10.0, y)) / 20.0;
                if gentle.is_none() && rise.abs() > 0.25 && rise.abs() < 0.45 && level.abs() < 0.2 && g.world.water_over(x, y) <= -1.0 && lying::room(&g.world, x, y, g.world.footing(x, y), 0.0, &mut scratch) {
                    gentle = Some((x, y, if rise > 0.0 { 0.0 } else { PI }));
                }
            }
            if (steep.is_some() && gentle.is_some()) || tried > 40 {
                break 'search;
            }
        }
    }
    match steep {
        Some((x, y, yaw)) => {
            g.teleport(x, y, yaw);
            hold(&mut g, 30, 0, 0);
            let there = lying::too_steep(&g.world, g.ch.x, g.ch.y, g.ch.z, g.ch.yaw);
            press(&mut g, KEY_Z);
            hold(&mut g, 2, 0, 0);
            c.line(there && g.ch.prone == 0.0 && survival(&g).lie_no == worldlib::survive_lying::TOO_STEEP, "on ground steeper than 35 degrees one cannot lie down");
        }
        None => c.line(false, "a place too steep to lie on"),
    }
    match gentle {
        Some((x, y, yaw)) => {
            g.teleport(x, y, yaw);
            g.boom.yaw = yaw;
            hold(&mut g, 30, 0, 0);
            survival_mut(&mut g).foes.list.clear();
            lie(&mut g);
            let rise = (g.world.footing(g.ch.x, g.ch.y - 22.0) - g.world.footing(g.ch.x, g.ch.y + 22.0)) / 44.0;
            let low = lowest(&mut g);
            println!("      on a slope of {:.0} degrees up: the lowest joint {:.1} units over the ground", fang::math::atan2(rise.abs() as f32, 1.0) * 57.3, low);
            c.line(flat(&g) && low > -3.0, "on a slope the body tips with it, nothing under the ground");
        }
        None => c.line(false, "a gentle slope"),
    }
}

pub fn run(c: &mut Check) {
    ways(c);
    shots(c);
    sways(c);
    gets_up(c);
    walls(c);
    crawls(c);
    slopes(c);
}
