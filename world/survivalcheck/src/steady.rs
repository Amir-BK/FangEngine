// The checks of what advanced ballistics asks of the shooter (worldlib's survive_steady.rs): the muzzle that wanders down the sights, the breath, the
// sights' distance, the climb of a shot, and that with all that a shot from the sights hits. Without ballistics nothing of it is there.

use fang::host::{BUTTON_LEFT, BUTTON_RIGHT, KEY_PAGE_DOWN, KEY_PAGE_UP, KEY_THRUST, KEY_UP, KEY_Z};
use fang::math::{atan2, cos, sin, PI};
use survival::ballistics;
use survival::foe;
use survival::mode;
use survival::senses::Mind;
use survival::weapon;
use worldlib::game::Game;
use worldlib::survive::EventKind;
use worldlib::survive_steady::{BREATH_MOST, UNSIGHTED};

use crate::harness::{frame, input, seen, survival, survival_mut, Check};
use crate::sights::{arm, clear_way, fresh, hold, raise, up};

fn turned(a: f32, b: f32) -> f64 {
    let mut d = a - b;
    while d > PI {
        d -= 2.0 * PI;
    }
    while d < -PI {
        d += 2.0 * PI;
    }
    d as f64
}

// How far the view wanders from where the player holds it over some seconds with these keys, and its longest way in one frame, radians.
fn wander(g: &mut Game, frames: u32, keys: u64) -> (f64, f64) {
    let (mut most, mut jump) = (0.0f64, 0.0f64);
    let mut last = turned(g.cam.yaw, g.boom.yaw);
    for _f in 0..frames {
        hold(g, 1, keys, 0);
        let off = turned(g.cam.yaw, g.boom.yaw);
        most = most.max(off.abs());
        jump = jump.max((off - last).abs());
        last = off;
    }
    (most, jump)
}

fn sways(c: &mut Check) {
    let mut g = fresh(weapon::MOSIN);
    raise(&mut g);
    let (none, _) = wander(&mut g, 120, 0);
    c.line(up(&g) && none == 0.0 && g.boom.sway == (0.0, 0.0), "without ballistics the view stands still down the sights");
    g.set_ballistics(Some(true));
    hold(&mut g, 30, 0, 0);
    let (stand, a) = wander(&mut g, 600, 0);
    survival_mut(&mut g).sneaking = true;
    hold(&mut g, 60, 0, 0);
    let (crouched, b) = wander(&mut g, 600, 0);
    survival_mut(&mut g).sneaking = false;
    hold(&mut g, 60, 0, 0);
    let (_, d) = wander(&mut g, 30, KEY_THRUST);
    let (held, e) = wander(&mut g, 200, KEY_THRUST);
    let (_, f) = wander(&mut g, 60, 0);
    let (walking, h) = wander(&mut g, 240, KEY_UP);
    let (_, k) = wander(&mut g, 60, 0);
    let jump = a.max(b).max(d).max(e).max(f).max(h).max(k);
    println!("      at 50 m the sights wander {:.1} units standing, {:.1} crouched, {:.1} with the breath held, {:.1} walking; {:.2} at most from one frame to the next", stand * 1667.0, crouched * 1667.0, held * 1667.0, walking * 1667.0, jump * 1667.0);
    c.line(up(&g) && crouched < 0.6 * stand && crouched > 0.3 * stand && walking > 2.0 * stand && held < 0.3 * stand && held > 0.0, "with ballistics it wanders, less crouched or with the breath held, more walking");
    c.line(jump * 1667.0 < 3.0, "and it never jumps");
    hold(&mut g, 1, 0, BUTTON_RIGHT);
    hold(&mut g, 40, 0, 0);
    c.line(!up(&g) && turned(g.cam.yaw, g.boom.yaw) == 0.0, "over the shoulder it does not");
}

fn breathes(c: &mut Check) {
    let mut g = fresh(weapon::RIFLE);
    g.set_ballistics(Some(true));
    raise(&mut g);
    let before = survival(&g).needs.stamina;
    let mut long = 0;
    let mut after = before;
    for _f in 0..400 {
        hold(&mut g, 1, KEY_THRUST, 0);
        after = after.min(survival(&g).needs.stamina);
        if survival(&g).steady.breath >= 1.0 {
            long += 1;
        }
    }
    let seconds = long as f64 / 60.0;
    println!("      the breath is held for {:.1} s and costs {:.0} stamina", seconds, before - after);
    c.line(up(&g) && seconds > BREATH_MOST - 0.6 && seconds <= BREATH_MOST + 0.05, "Shift holds the breath, for about 4 seconds");
    c.line(before - after > 20.0 && before - after < 40.0 && survival(&g).steady.breath == 0.0 && survival(&g).steady.gasps, "it costs stamina, and it is not held again before the key is let go");
    hold(&mut g, 60, 0, 0);
    let mut again = 0;
    for _f in 0..300 {
        hold(&mut g, 1, KEY_THRUST, 0);
        if !survival(&g).steady.gasps {
            again += 1;
        }
    }
    c.line(again > 30 && again < 240, "after one second only what has come back can be held");
    hold(&mut g, 300, 0, 0);
    survival_mut(&mut g).needs.stamina = 0.0;
    survival_mut(&mut g).needs.winded = true;
    hold(&mut g, 5, KEY_THRUST, 0);
    c.line(survival(&g).steady.breath == 0.0, "out of breath it cannot be held");
    // a step aside while the breath is held is no running; running up to it is
    survival_mut(&mut g).needs.stamina = 100.0;
    survival_mut(&mut g).needs.winded = false;
    hold(&mut g, 60, 0, 0);
    hold(&mut g, 20, KEY_THRUST, 0);
    hold(&mut g, 30, KEY_THRUST | KEY_UP, 0);
    let stays = up(&g);
    hold(&mut g, 30, KEY_UP, 0);
    hold(&mut g, 5, KEY_THRUST | KEY_UP, 0);
    c.line(stays && !up(&g), "a step while the breath is held leaves the sights up, and running from a walk lowers them");
    hold(&mut g, 60, 0, 0);
    raise(&mut g);
    g.set_ballistics(Some(false));
    survival_mut(&mut g).needs.stamina = 100.0;
    survival_mut(&mut g).needs.winded = false;
    hold(&mut g, 60, KEY_THRUST, 0);
    c.line(up(&g) && survival(&g).needs.stamina == 100.0, "without ballistics Shift does nothing to one who stands in the sights");
}

fn zeroes(c: &mut Check) {
    let mut g = fresh(weapon::RIFLE);
    let press = |g: &mut Game| {
        hold(g, 1, KEY_Z, 0);
        hold(g, 1, 0, 0);
    };
    press(&mut g);
    let kept = survival(&g).zero_of(weapon::RIFLE) == 75.0;
    g.set_ballistics(Some(true));
    let all = ballistics::zeros(weapon::RIFLE);
    let mut right = true;
    for k in 0..all.len() {
        right = right && survival(&g).zero_of(weapon::RIFLE) == all[(k + 1) % all.len()] && (k == 0 || all[k] > all[k - 1]);
        press(&mut g);
    }
    right = right && survival(&g).zero_of(weapon::RIFLE) == all[1];
    press(&mut g);
    c.line(kept && right, "Z sets the sights to the next distance and round again, with ballistics only");
    c.line(survival(&g).zero_of(weapon::RIFLE) == all[2] && survival(&g).zero_of(weapon::MOSIN) == 50.0, "of the gun in hand only");
}

fn climbs(c: &mut Check) {
    for &w in [weapon::PISTOL, weapon::MOSIN, weapon::RIFLE].iter() {
        let mut g = fresh(w);
        raise(&mut g);
        let still = (g.boom.tilt, g.boom.yaw);
        hold(&mut g, 1, 0, BUTTON_LEFT);
        hold(&mut g, 60, 0, 0);
        let off = (g.boom.tilt, g.boom.yaw) == still;
        g.set_ballistics(Some(true));
        survival_mut(&mut g).fight.loaded[w as usize] = 3;
        hold(&mut g, 120, 0, 0);
        let from = g.boom.tilt;
        hold(&mut g, 1, 0, BUTTON_LEFT);
        let mut top = 0.0f64;
        for _f in 0..150 {
            hold(&mut g, 1, 0, 0);
            top = top.max((from - g.boom.tilt) as f64);
        }
        let left = (from - g.boom.tilt) as f64;
        let climb = ballistics::climb(w);
        if !(off && top > 0.6 * climb && top < climb && (left - climb * ballistics::KEPT).abs() < 0.02 * climb) {
            println!("      unmoved {} top {:.4} left {:.4} climb {:.4}", off, top, left, climb);
        }
        c.line(off && top > 0.6 * climb && top < climb && (left - climb * ballistics::KEPT).abs() < 0.02 * climb, &format!("{}: a shot throws the view up and a third of it stays, with ballistics only", weapon::def(w).name));
    }
}

// Holds the middle of the frame on `p` as a player would, with the breath held.
fn hold_on(g: &mut Game, p: [f64; 3], frames: u32, keys: u64) {
    for _f in 0..frames {
        let (dx, dy, dz) = (p[0] - g.cam.x, p[1] - g.cam.y, p[2] - g.cam.alt);
        let yaw = atan2(-(dx as f32), -(dy as f32));
        let pitch = atan2(dz as f32, (dx * dx + dy * dy).sqrt() as f32);
        g.boom.yaw += turned(yaw, g.cam.yaw) as f32 * 0.5;
        g.boom.tilt -= (pitch - g.cam.pitch) * 0.5;
        hold(g, 1, keys, 0);
    }
}

fn hits(c: &mut Check) {
    let mut g = fresh(weapon::RIFLE);
    g.set_ballistics(Some(true));
    let far = 850.0;
    let start = (g.ch.x, g.ch.y);
    let places: [[f64; 2]; 5] = [[0.0, 0.0], [600.0, 0.0], [0.0, 600.0], [-900.0, -300.0], [1500.0, 900.0]];
    let mut way = None;
    for p in places.iter() {
        g.teleport(start.0 + p[0], start.1 + p[1], 0.0);
        hold(&mut g, 30, 0, 0);
        way = clear_way(&mut g, far + 40.0);
        if way.is_some() {
            break;
        }
    }
    let yaw = match way {
        Some(y) => y,
        None => return c.line(false, "a clear way"),
    };
    for &w in [weapon::PISTOL, weapon::RIFLE, weapon::MOSIN, weapon::GARAND, weapon::WINCHESTER, weapon::SMG].iter() {
        arm(&mut g, w);
        g.boom.yaw = yaw;
        g.boom.tilt = worldlib::character::LEVEL_TILT;
        hold(&mut g, 60, 0, 0);
        raise(&mut g);
        let (x, y) = (g.ch.x - (sin(yaw) as f64) * far, g.ch.y - (cos(yaw) as f64) * far);
        let z = g.world.footing(x, y);
        let mut hit = 0;
        for _k in 0..5 {
            survival_mut(&mut g).foes.list.clear();
            survival_mut(&mut g).foes.spawn(foe::WALKER, x, y, z, yaw + PI, Mind::Idle, false);
            survival_mut(&mut g).fight.loaded[w as usize] = 5;
            hold_on(&mut g, [x, y, z + 36.0], 60, 0);
            hold_on(&mut g, [x, y, z + 36.0], 40, KEY_THRUST);
            frame(&mut g, &input(KEY_THRUST, BUTTON_LEFT));
            let mut told = seen(&g, EventKind::Hit);
            for _f in 0..100 {
                hold(&mut g, 1, 0, 0);
                told += seen(&g, EventKind::Hit);
            }
            if told > 0 {
                hit += 1;
            }
        }
        if hit < 5 {
            println!("      {}: {} of 5", weapon::def(w).name, hit);
        }
        c.line(up(&g) && hit == 5, &format!("{}: 5 of 5 on the chest at {:.0} m down the sights", weapon::def(w).name, far * 0.03));
    }
    // over the shoulder the cross-hair is as wide as the shots stray
    arm(&mut g, weapon::RIFLE);
    hold(&mut g, 1, 0, BUTTON_RIGHT);
    hold(&mut g, 60, 0, BUTTON_RIGHT);
    let shoulder = survival(&g).fight.spread_now();
    g.set_ballistics(Some(false));
    hold(&mut g, 2, 0, BUTTON_RIGHT);
    let before = survival(&g).fight.spread_now();
    c.line(!up(&g) && (shoulder - before - UNSIGHTED).abs() < 1.0e-9, "with ballistics a shot over the shoulder strays a little more, and the cross-hair says so");
    g.set_ballistics(Some(true));
    g.sights_on = false;
    hold(&mut g, 2, 0, BUTTON_RIGHT);
    c.line(survival(&g).fight.spread_now() == before, "not where there are no sights to look down");
}

// How far the view wanders from where the player holds it over some seconds with this button, and its longest way in one frame, radians.
pub fn wander_with(g: &mut Game, frames: u32, keys: u64, buttons: u8, last: &mut f64) -> (f64, f64) {
    let (mut most, mut jump) = (0.0f64, 0.0f64);
    for _f in 0..frames {
        hold(g, 1, keys, buttons);
        let off = turned(g.cam.yaw, g.boom.yaw);
        most = most.max(off.abs());
        jump = jump.max((off - *last).abs());
        *last = off;
    }
    (most, jump)
}

// With arms (docs/design/arms.md) a gun wanders whenever it is aimed, without ballistics too.
fn armed(c: &mut Check) {
    let mut down = [0.0f64; 2];
    let mut over = [0.0f64; 2];
    let mut jump = 0.0f64;
    for (i, m) in [mode::HARDCORE, mode::ARCADE].iter().enumerate() {
        let mut g = fresh(weapon::MOSIN);
        survival_mut(&mut g).set_mode(*m);
        g.arms_on = true;
        g.set_ballistics(Some(false));
        hold(&mut g, 30, 0, 0);
        let mut last = 0.0;
        let (rest, a) = wander_with(&mut g, 60, 0, 0, &mut last);
        let (most, b) = wander_with(&mut g, 600, 0, BUTTON_RIGHT, &mut last);
        over[i] = most;
        let (_, d) = wander_with(&mut g, 60, 0, 0, &mut last);
        let still = turned(g.cam.yaw, g.boom.yaw);
        raise(&mut g);
        last = turned(g.cam.yaw, g.boom.yaw);
        down[i] = wander_with(&mut g, 600, 0, 0, &mut last).0;
        let (_, e) = wander_with(&mut g, 4, 0, BUTTON_RIGHT, &mut last);
        let (_, f) = wander_with(&mut g, 60, 0, 0, &mut last);
        jump = jump.max(a).max(b).max(d).max(e).max(f);
        c.line(rest == 0.0 && still == 0.0 && !up(&g), &format!("arms, {}: a gun that is not aimed does not wander", m.name));
    }
    println!("      at 30 m without ballistics: hardcore {:.1} units down the sights and {:.1} over the shoulder, arcade {:.1} and {:.1}; {:.2} at most from one frame to the next", down[0] * 1000.0, over[0] * 1000.0, down[1] * 1000.0, over[1] * 1000.0, jump * 1000.0);
    c.line(down[0] > 0.0015 && over[0] > 2.0 * down[0] && over[0] < 3.0 * down[0], "arms: it wanders without ballistics too, some 2.5 times as much over the shoulder");
    c.line(down[1] > 0.45 * down[0] && down[1] < 0.75 * down[0] && over[1] > 0.45 * over[0] && over[1] < 0.75 * over[0], "arms: less in arcade than in hardcore");
    c.line(jump * 1000.0 < 2.5, "arms: and it never jumps, nor when the gun is raised or lowered");

    let mut g = fresh(weapon::RIFLE);
    g.arms_on = true;
    g.set_ballistics(Some(false));
    hold(&mut g, 30, 0, BUTTON_RIGHT);
    let before = survival(&g).needs.stamina;
    let mut last = 0.0;
    let free = wander_with(&mut g, 200, 0, BUTTON_RIGHT, &mut last).0;
    hold(&mut g, 60, KEY_THRUST, BUTTON_RIGHT);
    last = turned(g.cam.yaw, g.boom.yaw);
    let held = wander_with(&mut g, 150, KEY_THRUST, BUTTON_RIGHT, &mut last).0;
    let cost = before - survival(&g).needs.stamina;
    c.line(survival(&g).steady.breath >= 1.0 && held < 0.4 * free && cost > 10.0, "arms: Shift holds the breath over the shoulder, and it costs stamina");
    hold(&mut g, 40, KEY_THRUST | KEY_UP, BUTTON_RIGHT);
    let walks = !survival(&g).player.sprinting && g.ch.speed > 1.0 && g.ch.speed < 200.0;
    hold(&mut g, 30, 0, 0);
    hold(&mut g, 40, KEY_THRUST | KEY_UP, 0);
    c.line(walks && survival(&g).player.sprinting, "arms: a step with the key held since then does not run; pressed anew it runs");
    arm(&mut g, weapon::KNIFE);
    hold(&mut g, 60, 0, 0);
    let mut last = turned(g.cam.yaw, g.boom.yaw);
    c.line(wander_with(&mut g, 120, 0, BUTTON_RIGHT, &mut last).0 == 0.0, "arms: a blade does not wander");

    arm(&mut g, weapon::RIFLE);
    hold(&mut g, 5, 0, 0);
    let press = |g: &mut Game, key: u64| {
        hold(g, 1, key, 0);
        hold(g, 1, 0, 0);
    };
    let zero = |g: &Game| survival(g).zero_of(weapon::RIFLE);
    let all = ballistics::zeros(weapon::RIFLE);
    let usual = all[ballistics::usual(weapon::RIFLE)];
    press(&mut g, KEY_PAGE_UP);
    press(&mut g, KEY_PAGE_DOWN);
    let without = zero(&g);
    g.set_ballistics(Some(true));
    let start = zero(&g);
    press(&mut g, KEY_Z);
    let z = zero(&g);
    let mut up_to = true;
    for _k in 0..all.len() {
        press(&mut g, KEY_PAGE_UP);
    }
    up_to = up_to && zero(&g) == all[all.len() - 1];
    for k in (0..all.len() - 1).rev() {
        press(&mut g, KEY_PAGE_DOWN);
        up_to = up_to && zero(&g) == all[k];
    }
    press(&mut g, KEY_PAGE_DOWN);
    up_to = up_to && zero(&g) == all[0];
    press(&mut g, KEY_PAGE_UP);
    up_to = up_to && zero(&g) == all[1];
    c.line(without == usual && start == usual && z == usual && up_to, "arms: Page Up and Page Down set the sights and stop at the ends; Z does not");
    g.arms_on = false;
    press(&mut g, KEY_PAGE_UP);
    c.line(zero(&g) == all[1], "without arms the page keys do nothing");
}

pub fn run(c: &mut Check) {
    sways(c);
    breathes(c);
    zeroes(c);
    climbs(c);
    hits(c);
    armed(c);
}
