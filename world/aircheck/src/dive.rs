// Out of the door (docs/design/vehicles.md, V1; worldlib's skydive.rs): free fall, the parachute, the landing, jumping from both
// aircraft and what becomes of the one that is left. `aircheck dive` runs these alone.

use fang::host::{Input, KEY_D, KEY_DOWN, KEY_F, KEY_FIRE, KEY_THRUST, KEY_UP};
use fang::math::Vec3;
use survival::mode;
use worldlib::character::SWIM_IN;
use worldlib::flight::{self, GU};
use worldlib::game::Game;
use worldlib::obstacle::{Obstacle, KIND_BOX};
use worldlib::skydive::{self, Dive, Pull};
use worldlib::sounding;
use worldlib::survive_sounds::Once;
use worldlib::walker::STEP;

use crate::{aboard_on_runway, fl, fl_mut, fx, home, input, new_game, Report, DT};

// A place high over the start of a game, where nothing is in the way.
fn sky(g: &Game) -> [f64; 3] {
    [g.ch.x, g.ch.y, g.world.footing(g.ch.x, g.ch.y) + 3000.0 * GU]
}

fn hold(g: &mut Game, keys: u64, secs: f32) {
    let n = (secs / DT + 0.5) as i32;
    for _i in 0..n {
        g.update(&input(keys));
        g.update_horde(&input(keys));
    }
}

fn now(g: &Game) -> Dive {
    match &g.dive {
        Some(d) => d.now,
        None => Dive::new(0.0, 0.0, 0.0, [0.0; 3], 0.0),
    }
}

// The mouse pulled down by so much at once: one looks down.
fn look_down(g: &mut Game, dy: i32) {
    g.update(&Input { keys: 0, dt: DT, buttons: 0, dx: 0, dy: dy, wheel: 0 });
}

fn near(a: f64, b: f64, by: f64) -> bool {
    (a - b).abs() <= by
}

fn d1(v: f64) -> String {
    fx(v as f32, 1)
}

// ---------------------------------------------------------------- the steady falls
fn check_postures(r: &mut Report) {
    let mut g = new_game(0);
    let at = sky(&g);
    let mut run = |keys: u64, look: i32| -> (f64, f64) {
        g.start_dive(at, [0.0; 3], 0.0);
        if look != 0 {
            look_down(&mut g, look);
        }
        hold(&mut g, keys, 30.0);
        (now(&g).speed_down(), now(&g).speed_ahead())
    };
    let flat = run(0, 0);
    let spread = run(KEY_DOWN, 0);
    let over = run(KEY_UP, 0);
    let head = run(KEY_UP, 600);
    let aside = run(KEY_D, 0);
    let ok = near(flat.0, 54.0, 0.5) && near(spread.0, 48.0, 0.5) && near(head.0, 78.0, 0.8) && near(flat.1, 6.0, 0.2) && spread.1 < 0.2;
    r.check("dive1", ok, "the steady falls: spread, flat, head down", &format!("{} / {} / {} m/s, ahead {} / {} / {}", d1(spread.0), d1(flat.0), d1(head.0), d1(spread.1), d1(flat.1), d1(head.1)));
    let ok = near(over.1, 18.0, 0.5) && near(over.0, 66.0, 0.8) && near(head.1, 8.0, 0.4) && near((aside.1 * aside.1 - 36.0).max(0.0).sqrt(), 5.0, 0.3);
    r.check("dive1", ok, "half over it goes farthest; aside it slides", &format!("ahead {} m/s falling {}; D: {} m/s over the ground", d1(over.1), d1(over.0), d1(aside.1)));
}

// ---------------------------------------------------------------- the opening
fn check_opening(r: &mut Report) {
    let g = new_game(0);
    let at = sky(&g);
    let mut all = true;
    let mut text = String::new();
    let mut worst = 0.0f64;
    for (name, w, tip) in [("spread", 48.0, -1.0f32), ("flat", 54.0, 0.0), ("head down", 78.0, 1.0)] {
        let mut d = Dive::new(at[0], at[1], at[2], [8.0, 0.0, -w], 0.0);
        d.tip = tip;
        let mut p = Pull::nothing(0.0);
        p.open = true;
        let mut steps = 0;
        let z0 = d.z;
        while d.state != skydive::GLIDES && steps < 300 {
            let was = (d.vx, d.vy, d.vz);
            skydive::step(&mut d, &g.world, &p);
            p.open = false;
            steps += 1;
            if d.state != skydive::FALLS && steps > 1 {
                let (a, b, c) = (d.vx - was.0, d.vy - was.1, d.vz - was.2);
                worst = worst.max((a * a + b * b + c * c).sqrt() / (STEP as f64) / 9.81);
            }
        }
        let far = (z0 - d.z) / GU;
        // what is still left to slow is slowed as gently
        for _i in 0..90 {
            let was = (d.vx, d.vy, d.vz);
            skydive::step(&mut d, &g.world, &p);
            let (a, b, c) = (d.vx - was.0, d.vy - was.1, d.vz - was.2);
            worst = worst.max((a * a + b * b + c * c).sqrt() / (STEP as f64) / 9.81);
        }
        all = all && far > 75.0 && far < 140.0 && near((steps as f64) * (STEP as f64), 2.4, 0.07) && near(d.speed_down(), 4.8, 0.1);
        text.push_str(&format!("{} {} m  ", name, d1(far)));
    }
    r.check("dive2", all, "a full canopy 2.4 s after the pull", &text);
    r.check("dive2", worst <= 4.501 && worst > 2.0, "the opening never slows by more than 4.5 g", &format!("most {} g", fx(worst as f32, 2)));
}

// ---------------------------------------------------------------- under the canopy
// Under a full canopy, gliding.
fn under_canopy(g: &mut Game, at: [f64; 3], yaw: f32) {
    let (s, c) = (fang::math::sin(yaw) as f64, fang::math::cos(yaw) as f64);
    g.start_dive(at, [-s * 10.5, -c * 10.5, -4.8], yaw);
    if let Some(d) = g.dive.as_mut() {
        d.now.state = skydive::GLIDES;
        d.now.open = 1.0;
        d.before = d.now;
    }
}

fn check_canopy(r: &mut Report) {
    let mut g = new_game(0);
    let at = sky(&g);
    let mut run = |keys: u64, secs: f32| -> Dive {
        under_canopy(&mut g, at, 0.0);
        hold(&mut g, keys, secs);
        now(&g)
    };
    let glide = run(0, 8.0);
    let dive = run(KEY_UP, 8.0);
    let braked = run(KEY_DOWN, 8.0);
    let ok = near(glide.speed_ahead(), 10.5, 0.2) && near(glide.speed_down(), 4.8, 0.1) && near(dive.speed_ahead(), 14.0, 0.3) && near(dive.speed_down(), 7.5, 0.2) && near(braked.speed_ahead(), 4.0, 0.2) && near(braked.speed_down(), 3.4, 0.1);
    r.check("dive3", ok, "glide, dive and full brakes", &format!("ahead/down {}/{}, {}/{}, {}/{} m/s", d1(glide.speed_ahead()), d1(glide.speed_down()), d1(dive.speed_ahead()), d1(dive.speed_down()), d1(braked.speed_ahead()), d1(braked.speed_down())));
    let a = run(KEY_D, 2.0);
    let b = run(KEY_D, 3.0);
    let mut turned = fang::math::atan2(fang::math::sin(a.yaw - b.yaw), fang::math::cos(a.yaw - b.yaw)) as f64 * 180.0 / 3.14159265;
    if turned < 0.0 {
        turned += 360.0;
    }
    let ok = near(turned, 70.0, 1.0) && near(b.speed_down(), 4.8 * 1.6, 0.2);
    r.check("dive3", ok, "D turns to the right and she sinks faster", &format!("{} degrees a second, down {} m/s", d1(turned), d1(b.speed_down())));
    // the flare: brakes from the full glide
    under_canopy(&mut g, at, 0.0);
    hold(&mut g, 0, 2.0);
    let mut least = 100.0f64;
    let mut after = 0.0f64;
    let mut late = 0.0f64;
    for i in 0..360 {
        g.update(&input(KEY_DOWN));
        let t = (i as f32) * DT;
        let w = now(&g).speed_down();
        if t < 1.2 {
            least = least.min(w);
        }
        if t > 2.5 && t < 3.1 {
            after = after.max(w);
        }
        late = w;
    }
    r.check("dive3", least < 1.6 && near(after, 5.5, 0.2) && near(late, 3.4, 0.2), "the flare floats, drops and flies again", &format!("down to {} m/s, then {}, then {}", d1(least), d1(after), d1(late)));
}

// ---------------------------------------------------------------- landing, harm and the device
// A survival game in a mode, over the middle of the runway of its airfield: the game, the place on the ground and the runway's yaw.
fn over_runway(m: mode::Mode) -> (Game, [f64; 3], f32) {
    let mut g = new_game(0);
    g.mode = m;
    g.enable_survival();
    let (px, py) = (g.ch.x, g.ch.y);
    let af = match g.world.airfield_near(px, py) {
        Some(a) => a,
        None => {
            println!("FAIL no airfield near the start in survival");
            std::process::exit(2);
        }
    };
    g.teleport(af.cx, af.cy, 0.0);
    let z = g.world.footing(af.cx, af.cy);
    let yaw = fang::math::atan2(-(af.dx as f32), -(af.dy as f32));
    (g, [af.cx, af.cy, z], yaw)
}

fn health(g: &Game) -> (f64, bool) {
    match &g.survival {
        Some(s) => (s.needs.health, s.dead),
        None => (0.0, true),
    }
}

// Falls (or glides) until down: the metres above the ground at which the canopy was pulled (negative: never).
fn until_down(g: &mut Game, keys: u64, flare_below: f64) -> f64 {
    let mut pulled = -1.0f64;
    for _i in 0..6000 {
        if g.dive.is_none() {
            break;
        }
        let d = now(g);
        let up = d.height(&g.world);
        let k = if d.state == skydive::GLIDES && up < flare_below { KEY_DOWN } else { keys };
        g.update(&input(k));
        g.update_horde(&input(k));
        if let Some(d) = &g.dive {
            if d.pulled {
                pulled = d.now.height(&g.world);
            }
        }
    }
    hold(g, 0, 0.2);
    pulled
}

fn landed(g: &Game) -> (f64, f64, u8, f64) {
    match g.landed {
        Some((l, _t)) => (l.speed, l.down, l.on, l.canopy as f64),
        None => (-1.0, -1.0, 9, 0.0),
    }
}

fn check_landing(r: &mut Report) {
    // flared: no harm
    let (mut g, at, yaw) = over_runway(mode::HARDCORE);
    under_canopy(&mut g, [at[0], at[1], at[2] + 30.0 * GU], yaw);
    let before = health(&g).0;
    until_down(&mut g, 0, 2.5);
    let after = health(&g);
    let l = landed(&g);
    r.check("dive4", g.dive.is_none() && l.0 > 0.0 && l.0 < 5.5 && after.0 > before - 0.5 && !after.1, "a flared landing does no harm", &format!("touched at {} m/s down, {} counted, health {} -> {}", d1(l.1), d1(l.0), d1(before), d1(after.0)));
    // without a canopy, too low for one, and with mercy
    under_canopy(&mut g, [at[0], at[1], at[2] + 30.0 * GU], yaw);
    g.start_dive([at[0], at[1], at[2] + 600.0 * GU], [0.0; 3], yaw);
    let pulled = until_down(&mut g, 0, 0.0);
    let after = health(&g);
    let l = landed(&g);
    r.check("dive4", pulled < 0.0 && after.1 && l.1 > 50.0, "without a canopy the ground kills, and in hardcore nothing opens it", &format!("at {} m/s down, dead {}", d1(l.1), after.1));
    let (mut g, at, yaw) = over_runway(mode::HARDCORE);
    g.start_dive([at[0], at[1], at[2] + 250.0 * GU], [0.0; 3], yaw);
    for _i in 0..1200 {
        if g.dive.is_none() || now(&g).height(&g.world) < 30.0 {
            break;
        }
        g.update(&input(0));
    }
    g.update(&input(KEY_FIRE));
    until_down(&mut g, 0, 0.0);
    let l = landed(&g);
    r.check("dive4", health(&g).1 && l.3 < 1.0, "a canopy opened too low to have filled does not save", &format!("open {}, {} m/s down", fx(l.3 as f32, 2), d1(l.1)));
    let (mut g, at, yaw) = over_runway(mode::ARCADE);
    g.start_dive([at[0], at[1], at[2] + 600.0 * GU], [0.0; 3], yaw);
    let pulled = until_down(&mut g, 0, 0.0);
    let after = health(&g);
    r.check("dive4", pulled > 130.0 && pulled < 151.0 && !after.1 && landed(&g).3 >= 1.0, "with mercy it opens by itself at 150 m", &format!("at {} m, health {}", d1(pulled), d1(after.0)));
    let mut g = new_game(0);
    let at = sky(&g);
    g.start_dive([at[0], at[1], at[2] - 2700.0 * GU], [0.0; 3], 0.0);
    let mut pulled = -1.0;
    for _i in 0..900 {
        g.update(&input(0));
        if let Some(d) = &g.dive {
            if d.pulled {
                pulled = d.now.height(&g.world);
            }
        }
    }
    r.check("dive4", pulled > 130.0 && pulled < 151.0, "and outside survival", &format!("at {} m", d1(pulled)));
}

// ---------------------------------------------------------------- roofs, walls and water
// A building near the start's nearest town that is big enough to stand on; the chunks there are loaded.
fn a_building(g: &mut Game) -> Option<Obstacle> {
    let towns = g.towns_near();
    for t in towns.iter().take(2) {
        g.teleport(t.1, t.2, 0.0);
        let mut near_by: Vec<Obstacle> = Vec::new();
        g.world.obstacles_near(t.1, t.2, 1500.0, &mut near_by);
        for o in near_by.iter() {
            if o.kind == KIND_BOX && !o.rooftop && o.hu >= 80.0 && o.hv >= 80.0 {
                return Some(*o);
            }
        }
    }
    None
}

fn check_roof(r: &mut Report, houses: bool) {
    let mut g = new_game(0);
    if houses {
        g.enable_houses();
    }
    let what = if houses { "walk-in houses" } else { "closed houses" };
    let o = match a_building(&mut g) {
        Some(o) => o,
        None => {
            r.check("dive5", false, "a building to land on", what);
            return;
        }
    };
    g.teleport(o.x, o.y, 0.0);
    g.world.stream((o.x / 1000.0).floor() as i32, (o.y / 1000.0).floor() as i32, 2, 0);
    let ground = g.world.footing(o.x, o.y);
    let yaw = fang::math::atan2(-(o.ux as f32), -(o.uy as f32));
    g.start_dive([o.x, o.y, o.top + o.rise + 1.5 * GU], [0.0, 0.0, -3.0], yaw);
    if let Some(d) = g.dive.as_mut() {
        d.now.state = skydive::GLIDES;
        d.now.open = 1.0;
        d.before = d.now;
    }
    until_down(&mut g, KEY_DOWN, 0.0);
    let l = landed(&g);
    hold(&mut g, 0, 2.0);
    let stood = g.ch.z;
    let ok = l.2 == skydive::ROOF && stood > ground + 60.0 && !g.ch.swimming;
    r.check("dive5", ok, "landing on a roof one stands on it", &format!("{}: {} m above the ground", what, d1((stood - ground) / GU)));
    hold(&mut g, KEY_UP, 8.0);
    let down = g.ch.z - g.world.footing(g.ch.x, g.ch.y);
    r.check("dive5", down < 30.0 && !g.ch.perched, "and walks off it", &format!("{}: then {} m above the ground", what, d1(down / GU)));
    // into its wall, from the side: never inside, and down beside it
    let (vx, vy) = (o.ux, o.uy);
    let start = [o.x - vx * (o.hu + 2.0 * GU), o.y - vy * (o.hu + 2.0 * GU)];
    let z = g.world.footing(start[0], start[1]);
    g.start_dive([start[0], start[1], z + 70.0], [vx * 12.0, vy * 12.0, -2.0], yaw);
    let mut inside = 0;
    for _i in 0..600 {
        if g.dive.is_none() {
            break;
        }
        g.update(&input(0));
        let (dx, dy) = (g.ch.x - o.x, g.ch.y - o.y);
        let (lu, lv) = (dx * o.ux + dy * o.uy, -dx * o.uy + dy * o.ux);
        if lu.abs() < o.hu && lv.abs() < o.hv && g.ch.z < o.top - 30.0 {
            inside += 1;
        }
    }
    let l = landed(&g);
    r.check("dive5", inside == 0 && g.dive.is_none() && l.2 == skydive::GROUND, "into a wall one slides down it, never through", &format!("{}: {} frames inside", what, inside));
}

fn check_water(r: &mut Report) {
    let mut g = new_game(0);
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_sea(true);
    let mut x = 0.0f64;
    while x < 4.0e6 && worldgen::island::sea_depth(&g.world.seed, x, 0.0) < 3000.0 {
        x += 1000.0;
    }
    g.world.stream((x / 1000.0).floor() as i32, 0, 1, 0);
    let deep = g.world.water_over(x, 0.0);
    let level = g.world.water(x, 0.0);
    under_canopy(&mut g, [x, 0.0, level + 15.0 * GU], 1.5);
    until_down(&mut g, 0, 0.0);
    let l = landed(&g);
    hold(&mut g, 0, 1.0);
    r.check("dive6", deep > SWIM_IN && l.2 == skydive::WATER && g.ch.swimming && l.0 < l.1 + 2.5, "into deep water one swims", &format!("{} m deep, {} m/s down counted as {}", d1(deep / GU), d1(l.1), d1(l.0)));
}

// ---------------------------------------------------------------- the same presses, whatever the frame rate
fn run_at(fps: i32) -> (u64, u64, u64, u64, u64) {
    let mut g = new_game(0);
    let at = sky(&g);
    g.start_dive([at[0], at[1], at[2] - 2700.0 * GU], [30.0, -20.0, 3.0], 0.4);
    // (parts of a sixth of a second: a whole number of frames at each of the rates)
    let script: [(u64, i32, i32); 7] = [(KEY_UP, 12, 0), (KEY_D, 6, 200), (KEY_DOWN, 4, 0), (KEY_FIRE, 6, 0), (0, 18, -300), (KEY_D | KEY_UP, 18, 0), (KEY_DOWN, 600, 0)];
    let dt = 1.0 / (fps as f32);
    for part in script.iter() {
        for i in 0..part.1 * fps / 6 {
            if g.dive.is_none() {
                break;
            }
            g.update(&Input { keys: part.0, dt: dt, buttons: 0, dx: if i == 0 { part.2 } else { 0 }, dy: 0, wheel: 0 });
        }
    }
    match g.landed {
        Some((l, _t)) => (l.x.to_bits(), l.y.to_bits(), l.z.to_bits(), l.down.to_bits(), l.ahead.to_bits()),
        None => (fps as u64, 0, 0, 0, 0),
    }
}

fn check_rates(r: &mut Report) {
    let a = run_at(30);
    let b = run_at(60);
    let c = run_at(144);
    r.check("dive7", a == b && b == c && a.1 != 0, "the same presses at 30, 60 and 144 frames a second land in the same place to the bit", &format!("{} {} / {} {} / {} {}", d1(f64::from_bits(a.0)), d1(f64::from_bits(a.1)), d1(f64::from_bits(b.0)), d1(f64::from_bits(b.1)), d1(f64::from_bits(c.0)), d1(f64::from_bits(c.1))));
    // far from the map's middle: the same way through the air
    let mut g = new_game(0);
    let way = |g: &mut Game, x: f64, y: f64| -> [f64; 3] {
        g.world.stream((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, 1, 0);
        let mut d = Dive::new(x, y, 100000.0, [40.0, 25.0, 0.0], 1.0);
        let mut p = Pull::nothing(1.0);
        p.ahead = 1;
        p.aside = 1;
        for i in 0..240 {
            p.open = i == 150;
            skydive::step(&mut d, &g.world, &p);
        }
        [d.x - x, d.y - y, d.z - 100000.0]
    };
    let a = way(&mut g, 500.0, 500.0);
    let b = way(&mut g, 1200500.0, -900500.0);
    let off = (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs();
    r.check("dive7", off < 0.001, "and 45 km out as at the middle", &format!("{} m over the ground", d1((a[0] * a[0] + a[1] * a[1]).sqrt() / GU)));
}

// ---------------------------------------------------------------- out of the aircraft
// The aircraft in use, put `up` metres higher and flying forwards at `speed`.
fn lift(g: &mut Game, up: f32, speed: f32) {
    let f = fl_mut(g);
    let ahead = f.plane.att.rotate(Vec3::new(0.0, 0.0, -1.0));
    f.plane.pos.y += up;
    f.plane.vel = Vec3::new(ahead.x, 0.0, ahead.z).normalized() * speed;
    f.plane.snap_cameras();
    g.update(&input(0));
}

// Is the chunk under the aircraft of a kind loaded?
fn chunk_under(g: &Game, rotor: bool) -> bool {
    let f = fl(g);
    let (o, p) = if f.rotor == rotor { (f.origin, f.plane.pos) } else { (f.other.origin, f.other.plane.pos) };
    g.world.has((((o.0 + p.x as f64) * GU) / 1000.0).floor() as i32, (((o.1 + p.z as f64) * GU) / 1000.0).floor() as i32)
}

fn crashed_one(g: &Game, rotor: bool) -> bool {
    let f = fl(g);
    if f.rotor == rotor { f.plane.crashed() } else { f.other.plane.crashed() }
}

// Frames until what was jumped out of is down, and the diver too.
fn until_wreck(g: &mut Game, rotor: bool) -> f32 {
    let mut t = 0.0f32;
    while t < 400.0 && (fl(g).is_adrift(rotor) || g.dive.is_some()) {
        g.update(&Input { keys: 0, dt: STEP, buttons: 0, dx: 0, dy: 0, wheel: 0 });
        t += STEP;
    }
    t
}

fn check_jump(r: &mut Report, rotor: bool) {
    let what = if rotor { "helicopter" } else { "An-2" };
    let mut g;
    if rotor {
        g = new_game(0);
        g.select_aircraft(true);
        g.update(&input(0));
        g.update(&input(KEY_F));
        hold(&mut g, KEY_THRUST, 12.0);
        lift(&mut g, 300.0, 5.0);
    } else {
        g = aboard_on_runway(0, 0.0);
        hold(&mut g, KEY_THRUST, 5.0);
        lift(&mut g, 400.0, 45.0);
    }
    hold(&mut g, 0, 0.2);
    let air = fl(&g).airborne();
    // a tap does nothing
    g.update(&input(KEY_F));
    g.update(&input(0));
    hold(&mut g, KEY_F, 0.3);
    let half = fl(&g).jump_progress();
    hold(&mut g, 0, 0.1);
    r.check("dive8", air && g.aboard() && g.dive.is_none() && half > 0.4 && half < 0.8 && fl(&g).jump_progress() == 0.0, "a tap, or half the hold, leaves one aboard", &format!("{}: at {}", what, fx(half, 2)));
    let v = fl(&g).plane.vel;
    let other_before = (fl(&g).other.plane.pos, fl(&g).other.origin);
    let chunks = g.world.live;
    let mut held = 0.0f32;
    for _i in 0..120 {
        g.update(&input(KEY_F));
        held += DT;
        if g.dive.is_some() {
            break;
        }
    }
    let d = now(&g);
    let off = ((d.vx - v.x as f64).abs()).max((d.vy - v.z as f64).abs());
    let ok = g.dive.is_some() && !g.aboard() && near(held as f64, 0.5, 0.03) && off < 2.0 && fl(&g).is_adrift(rotor) && !g.plane_in_reach();
    r.check("dive8", ok, "F held half a second jumps out, with the aircraft's speed", &format!("{}: after {} s, {} m/s", what, fx(held, 2), d1(d.speed_ahead())));
    // F on the way down does nothing
    hold(&mut g, KEY_F, 0.6);
    let still = g.dive.is_some();
    let t = until_wreck(&mut g, rotor);
    let other_after = (fl(&g).other.plane.pos, fl(&g).other.origin);
    let same = other_after.0.x == other_before.0.x && other_after.0.z == other_before.0.z && other_after.1 == other_before.1;
    let ok = still && !fl(&g).is_adrift(rotor) && crashed_one(&g, rotor) && same;
    r.check("dive8", ok, "left alone it comes down and crashes, and the other stays as it was", &format!("{}: down after {} s, live chunks {} -> {}", what, fx(t, 0), chunks, g.world.live));
    if !rotor {
        r.check("dive8", !chunk_under(&g, rotor), "far beyond the loaded chunks, and none went with it", &format!("{}", what));
    }
    // ten minutes after, and only with the player away from the spot
    let af = home(fl(&g));
    let spot = flight::spot(&af, rotor);
    let player = |far: f64| (spot.0 + far * GU, spot.1);
    let replaced = |g: &mut Game, secs: f32, far: f64| -> bool {
        let p = player(far);
        let world = &mut g.world;
        if let Some(f) = g.flight.as_mut() {
            f.step_alone(world, secs, p.0, p.1);
        }
        !crashed_one(g, rotor)
    };
    let mut early = false;
    for _i in 0..57 {
        early = early || replaced(&mut g, 10.0, 500.0);
    }
    let close = replaced(&mut g, 40.0, 100.0);
    let far = replaced(&mut g, 1.0, 200.0);
    let f = fl(&g);
    let (o, p) = if f.rotor == rotor { (f.origin, f.plane.pos) } else { (f.other.origin, f.other.plane.pos) };
    let (dx, dy) = ((o.0 + p.x as f64) * GU - spot.0, (o.1 + p.z as f64) * GU - spot.1);
    r.check("dive8", !early && !close && far && (dx * dx + dy * dy).sqrt() < GU, "a new one stands on its spot after ten minutes, once the player is 150 m off", &format!("{}: early {}, close {}, then {}", what, early, close, far));
}

// The aeroplane engines that are heard: how far each is, metres, the nearest first.
pub fn engines(g: &Game) -> Vec<f32> {
    let mut out: Vec<sounding::Emitter> = Vec::new();
    sounding::sounds(g, &mut Once::new(), DT, &mut out);
    let mut far: Vec<f32> = out.iter().filter(|e| e.patch == "motor" && e.preset == "aeroplane").map(|e| e.at.length()).collect();
    far.sort_by(|a, b| a.total_cmp(b));
    far
}

// Out of the An-2 and straight to the helicopter: the one in the air cannot be taken and goes on, and is heard. Then out of the helicopter
// too: both come down.
fn check_other_one(r: &mut Report) {
    let mut g = aboard_on_runway(0, 0.0);
    lift(&mut g, 400.0, 45.0);
    hold(&mut g, KEY_F, 0.6);
    let jumped = g.dive.is_some();
    let af = home(fl(&g));
    let spot = flight::spot(&af, true);
    g.teleport(spot.0 + 3.0 * GU, spot.1, 0.0);
    g.update(&input(0));
    g.update(&input(KEY_F));
    g.update(&input(0));
    let f = fl(&g);
    let took = g.in_helicopter() && f.is_adrift(false);
    let was = (f.other.origin.0 + f.other.plane.pos.x as f64, f.other.origin.1 + f.other.plane.pos.z as f64);
    hold(&mut g, 0, 2.0);
    let f = fl(&g);
    let is = (f.other.origin.0 + f.other.plane.pos.x as f64, f.other.origin.1 + f.other.plane.pos.z as f64);
    let gone = ((is.0 - was.0) * (is.0 - was.0) + (is.1 - was.1) * (is.1 - was.1)).sqrt();
    r.check("dive9", jumped && took && gone > 40.0, "the other can be boarded while one is in the air, which flies on", &format!("{} m in 2 s", d1(gone)));
    hold(&mut g, KEY_THRUST, 2.0);
    let heard = engines(&g);
    r.check("dive9", heard.len() == 2 && heard[1] > heard[0] + 100.0, "and both engines are heard, each from where it is", &format!("{} engines, the farther one {} m off", heard.len(), if heard.len() == 2 { d1(heard[1] as f64) } else { String::new() }));
    hold(&mut g, KEY_THRUST, 10.0);
    lift(&mut g, 300.0, 5.0);
    hold(&mut g, 0, 0.2);
    hold(&mut g, KEY_F, 0.6);
    let both = fl(&g).is_adrift(false) && fl(&g).is_adrift(true) && g.dive.is_some();
    let a = until_wreck(&mut g, true);
    let b = until_wreck(&mut g, false);
    let down = !fl(&g).is_adrift(false) && !fl(&g).is_adrift(true) && crashed_one(&g, false) && crashed_one(&g, true);
    g.update(&input(0));
    r.check("dive9", both && down && engines(&g).len() == 0, "with nobody in either both come down, and are silent then", &format!("the helicopter after {} s, the An-2 {} s later", fx(a, 0), fx(b, 0)));
}

// ---------------------------------------------------------------- the camera falls with the figure
// How much the camera's height over the figure changes from one frame to the next, at most, in the first ten seconds of a fall: `ms` are the
// frames' lengths, one after the other and again from the first.
fn camera_shakes(ms: &[f32]) -> f64 {
    let (mut g, at, yaw) = over_runway(mode::ARCADE);
    g.start_dive([at[0], at[1], at[2] + 2000.0 * GU], [0.0; 3], yaw);
    let (mut most, mut before, mut t, mut i) = (0.0_f64, 0.0_f64, 0.0_f32, 0);
    while t < 10.0 && g.dive.is_some() {
        let dt = ms[i % ms.len()] / 1000.0;
        g.update(&Input { keys: 0, dt: dt, buttons: 0, dx: 0, dy: 0, wheel: 0 });
        let over = g.cam.alt - g.ch.z;
        if i > 1 {
            most = most.max((over - before).abs());
        }
        before = over;
        t += dt;
        i += 1;
    }
    most
}

fn check_camera(r: &mut Report) {
    let a = camera_shakes(&[20.0]);
    let b = camera_shakes(&[7.0]);
    let c = camera_shakes(&[7.0, 9.0, 6.0, 15.0]);
    r.check("dive10", a < 2.0 && b < 2.0 && c < 2.0, "the camera falls evenly with the figure, at 50 and 143 frames a second and at uneven ones", &format!("at most {} / {} / {} cm from one frame to the next", d1(a * 3.0), d1(b * 3.0), d1(c * 3.0)));
}

// The spring arm on foot, over an open runway: [how much farther off the camera is after two seconds of running, how far it is from where it
// began a second and a half after the stop, how much less than the figure it goes up in a jump, the most it jerks from one frame to the next],
// game units. `aims`: with the right button held all the time.
fn arm_at(ms: f32, aims: bool) -> [f64; 4] {
    let (mut g, _at, _yaw) = over_runway(mode::ARCADE);
    let dt = ms / 1000.0;
    let from = |g: &Game| -> [f64; 3] { [g.cam.x - g.ch.x, g.cam.y - g.ch.y, g.cam.alt - g.ch.z] };
    let flat = |v: [f64; 3]| -> f64 { (v[0] * v[0] + v[1] * v[1]).sqrt() };
    let go = |g: &mut Game, keys: u64, secs: f32| -> f64 {
        let (mut most, mut was, mut last) = (0.0_f64, from(g), [0.0_f64; 3]);
        for i in 0..(secs / dt + 0.5) as i32 {
            let input = Input { keys: keys, dt: dt, buttons: if aims { 2 } else { 0 }, dx: 0, dy: 0, wheel: 0 };
            g.update(&input);
            g.update_horde(&input);
            let now = from(g);
            let step = [now[0] - was[0], now[1] - was[1], now[2] - was[2]];
            if i > 1 {
                most = most.max((step[0] - last[0]).abs().max((step[1] - last[1]).abs()));
            }
            was = now;
            last = step;
        }
        most
    };
    go(&mut g, 0, 2.0);
    let rest = from(&g);
    let jerk = go(&mut g, KEY_UP, 2.0);
    let run = from(&g);
    go(&mut g, 0, 1.5);
    let back = from(&g);
    let (z, mut less) = (g.ch.z, 0.0_f64);
    for i in 0..(0.5 / dt) as i32 {
        go(&mut g, if i < 3 { KEY_FIRE } else { 0 }, dt);
        if g.ch.z > z + 1.0 {
            less = less.max(back[2] - from(&g)[2]);
        }
    }
    [flat(run) - flat(rest), (flat(back) - flat(rest)).abs() + (back[2] - rest[2]).abs(), less, jerk]
}

fn check_arm(r: &mut Report) {
    let a = arm_at(20.0, false);
    let b = arm_at(7.0, false);
    let c = arm_at(20.0, true);
    let say = |v: &[f64; 4]| -> String { format!("{} {} {} {}", d1(v[0]), d1(v[1]), d1(v[2]), d1(v[3])) };
    let text = format!("{} / {} / {}", say(&a), say(&b), say(&c));
    let springs = |v: &[f64; 4]| -> bool { v[0] > 5.0 && v[0] < 42.0 && v[1] < 1.0 && v[2] > 3.0 && v[2] < 42.0 && v[3] < 2.0 };
    r.check("dive11", springs(&a) && springs(&b), "the camera comes after a runner, catches up when he stops, and goes up softly in a jump", &text);
    r.check("dive11", (a[0] - b[0]).abs() < 1.0 && (a[2] - b[2]).abs() < 2.0, "as much at 50 frames a second as at 143", &text);
    r.check("dive11", c[0].abs() < 1.0, "and holds firm while one aims", &text);
}

pub fn run(r: &mut Report) {
    check_postures(r);
    check_opening(r);
    check_canopy(r);
    check_landing(r);
    check_roof(r, false);
    check_roof(r, true);
    check_water(r);
    check_rates(r);
    check_camera(r);
    check_arm(r);
    check_jump(r, false);
    check_jump(r, true);
    check_other_one(r);
}
