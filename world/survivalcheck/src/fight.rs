// The fight slice's checks: every weapon's blows or shots to kill a walker, loading and interrupting it, the dry click, walls,
// noise, spread and the weapon in the hand. Each test puts its own zombie, held still, on a clear line in front of the player.
// `survivalcheck golden-fight` also prints the tables and shot geometry that tools/golden/survival-fight.mjs compares with
// the JavaScript.

use fang::host::{BUTTON_LEFT, BUTTON_RIGHT, KEY_1, KEY_ALT, KEY_R};
use fang::math::{atan2, cos, sin, PI};
use fang::rng::Rng;
use survival::foe::{self, FoeKind};
use survival::item;
use survival::needs::{Needs, SWING_COST};
use survival::senses::{self, Mind, NOISE_MELEE, NOISE_SHOT};
use survival::weapon;
use worldlib::game::Game;
use worldlib::housewalk::{to_world, HouseWalk};
use worldlib::obstacle::{Obstacle, KIND_CAR, KIND_TRUNK};
use worldlib::survive::{EventKind, CHEST};
use worldlib::survive_fight::Fight;

use crate::harness::{aim_at_nearest, frame, input, new_game, report, seen, survival, survival_mut, Check};

const GUNS: [u8; 3] = [weapon::PISTOL, weapon::SHOTGUN, weapon::RIFLE];

fn give(g: &mut Game, what: &str, count: &str) {
    let mut arg = what.to_string();
    arg.push(' ');
    arg.push_str(count);
    survival_mut(g).command("give", &arg);
}

// Fresh hands, a fresh body and nobody about; the weapon in hand, a gun loaded.
pub fn arm(g: &mut Game, w: u8) {
    let s = survival_mut(g);
    s.bag.clear();
    s.needs = Needs::new();
    s.fight = Fight::new(1);
    s.foes.list.clear();
    match w {
        weapon::BAT => give(g, "bat", "1"),
        weapon::KNIFE => give(g, "knife", "1"),
        weapon::HATCHET => give(g, "hatchet", "1"),
        weapon::PISTOL => give(g, "pistol", "1"),
        weapon::SHOTGUN => give(g, "shotgun", "1"),
        weapon::RIFLE => give(g, "rifle", "1"),
        weapon::MOSIN => give(g, "mosin", "1"),
        weapon::GARAND => give(g, "garand", "1"),
        weapon::WINCHESTER => give(g, "winchester", "1"),
        weapon::SMG => give(g, "smg", "1"),
        weapon::NAIL_BAT => give(g, item::WORDS[item::NAIL_BAT as usize], "1"),
        weapon::SPEAR => give(g, item::WORDS[item::SPEAR as usize], "1"),
        // the newer ones: items and weapons count on from the AK's
        _ => {
            if w >= weapon::AK {
                give(g, item::WORDS[(item::AK + (w - weapon::AK)) as usize], "1");
            }
        }
    }
    if weapon::def(w).gun {
        survival_mut(g).fight.loaded[w as usize] = weapon::def(w).magazine;
    }
}

pub fn wait(g: &mut Game, frames: u32, keys: u64, buttons: u8) {
    for _f in 0..frames {
        hold_still(g);
        frame(g, &input(keys, buttons));
    }
}

// The steps from the click until a blow of `w` lands, and whether one of them told of a hit.
fn come_round(g: &mut Game, w: u8) -> bool {
    let mut hit = seen(g, EventKind::Hit) > 0;
    for _f in 0..(weapon::wind_up(w) * 60.0).round() as u32 {
        wait(g, 1, 0, 0);
        hit = hit || seen(g, EventKind::Hit) > 0;
    }
    hit
}

// The zombies stand where they were put (a stagger, which damage does not ask about).
pub fn hold_still(g: &mut Game) {
    let s = survival_mut(g);
    for i in 0..s.foes.list.len() {
        s.foes.list[i].stagger = 1.0;
    }
}

// A way from the player along which the next `far` units are free and level.
pub fn clear_way(g: &mut Game, far: f64) -> f32 {
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    let mut scratch: Vec<Obstacle> = Vec::new();
    for k in 0..16 {
        let yaw = (k as f32) * PI / 8.0;
        let fx = -(sin(yaw) as f64);
        let fy = -(cos(yaw) as f64);
        let rx = cos(yaw) as f64;
        let ry = -(sin(yaw) as f64);
        let mut free = true;
        for side in 0..5 {
            let off = ((side as f64) - 2.0) * 20.0;
            let a = [x + rx * off, y + ry * off, z + CHEST];
            let b = [x + rx * off + fx * far, y + ry * off + fy * far, z + CHEST];
            free = free && g.world.sight_blocked(a, b, &mut scratch).is_none();
        }
        for step in 1..9 {
            let d = far * (step as f64) / 8.0;
            free = free && (g.world.footing(x + fx * d, y + fy * d) - z).abs() < 12.0;
        }
        if free {
            return yaw;
        }
    }
    println!("      no clear way from the start");
    g.boom.yaw
}

// One walker `far` units along `yaw`.
pub fn put(g: &mut Game, kind: FoeKind, yaw: f32, far: f64) {
    let x = g.ch.x - (sin(yaw) as f64) * far;
    let y = g.ch.y - (cos(yaw) as f64) * far;
    let z = g.world.footing(x, y);
    survival_mut(g).foes.spawn(kind, x, y, z, yaw + PI, Mind::Idle, false);
}

// Turns and tilts the camera until the cross-hair is `high` above the feet of the zombie, holding the buttons (aim).
pub fn aim_at(g: &mut Game, high: f64, buttons: u8) {
    for _f in 0..45 {
        if survival(g).foes.list.is_empty() {
            return;
        }
        let z = survival(g).foes.list[0];
        let dx = z.x - g.cam.x;
        let dy = z.y - g.cam.y;
        let yaw = atan2(-(dx as f32), -(dy as f32));
        let pitch = atan2((z.z + high - g.cam.alt) as f32, (dx * dx + dy * dy).sqrt() as f32);
        let mut turn = yaw - g.boom.yaw;
        while turn > PI {
            turn -= 2.0 * PI;
        }
        while turn < -PI {
            turn += 2.0 * PI;
        }
        g.boom.yaw += turn * 0.7;
        g.boom.tilt -= (pitch - g.cam.pitch) * 0.5;
        hold_still(g);
        frame(g, &input(0, buttons));
    }
}

pub fn zombie_hp(g: &Game) -> f64 {
    let s = survival(g);
    if s.foes.list.is_empty() {
        return 0.0;
    }
    s.foes.list[0].hp
}

fn dead(g: &Game) -> bool {
    let s = survival(g);
    !s.foes.list.is_empty() && !s.foes.list[0].alive()
}

// Single clicks, aimed, until the zombie is dead: how many it took (0: it never died).
fn shots_to_kill(g: &mut Game, w: u8, high: f64) -> u32 {
    let x = survival(g).foes.list[0].x;
    let y = survival(g).foes.list[0].y;
    let gap = (weapon::def(w).cooldown * 60.0) as u32 + 3;
    let gun = weapon::def(w).gun;
    let hold = if gun { BUTTON_RIGHT } else { 0 };
    for n in 1..12 {
        // back where it stood: a blow pushes it, soon out of reach
        if !gun {
            survival_mut(g).foes.list[0].x = x;
            survival_mut(g).foes.list[0].y = y;
        }
        if gun {
            aim_at(g, high, BUTTON_RIGHT);
        }
        hold_still(g);
        frame(g, &input(0, hold | BUTTON_LEFT));
        if !gun {
            come_round(g, w);
        }
        if dead(g) {
            return n;
        }
        wait(g, gap, 0, hold);
    }
    0
}

// Shots and blows to kill: the weapon, the zombie's kind, how far, how high it is aimed.
fn check_kills(c: &mut Check, g: &mut Game, yaw: f32) {
    let cases: [(u8, FoeKind, f64, f64, u32, &str); 30] = [
        (weapon::FISTS, foe::WALKER, 55.0, 36.0, 3, "fists: 3 blows kill a walker"),
        (weapon::BAT, foe::WALKER, 70.0, 36.0, 2, "bat: 2 blows"),
        (weapon::KNIFE, foe::WALKER, 50.0, 36.0, 3, "knife: 3 blows"),
        (weapon::HATCHET, foe::WALKER, 60.0, 36.0, 3, "hatchet: 3 blows"),
        (weapon::PISTOL, foe::WALKER, 220.0, 34.0, 2, "pistol: 2 shots to the body"),
        (weapon::PISTOL, foe::WALKER, 220.0, 56.0, 1, "pistol: 1 shot to the head"),
        (weapon::SHOTGUN, foe::WALKER, 110.0, 34.0, 1, "shotgun: 1 shot near by"),
        (weapon::SHOTGUN, foe::WALKER, 390.0, 34.0, 2, "shotgun: 2 shots at the end of its range, where one pellet gets there"),
        (weapon::MOSIN, foe::WALKER, 500.0, 34.0, 1, "Mosin-Nagant: 1 shot"),
        (weapon::GARAND, foe::WALKER, 500.0, 34.0, 1, "Garand: 1 shot"),
        (weapon::WINCHESTER, foe::WALKER, 500.0, 34.0, 1, "Winchester: 1 shot"),
        (weapon::RIFLE, foe::WALKER, 500.0, 34.0, 1, "rifle: 1 shot"),
        (weapon::SMG, foe::WALKER, 220.0, 34.0, 3, "submachine gun: 3 rounds to the body, one more than the pistol"),
        (weapon::SMG, foe::WALKER, 220.0, 56.0, 2, "and 2 to the head"),
        (weapon::SMG, foe::FERAL, 220.0, 24.0, 2, "2 for a feral"),
        (weapon::SMG, foe::WALKER, 600.0, 34.0, 3, "the same near the end of its range"),
        (weapon::SMG, foe::POLICE, 220.0, 34.0, 9, "and 9 against a police vest"),
        (weapon::PISTOL, foe::POLICE, 220.0, 34.0, 7, "pistol against a police vest: 7 to the body"),
        (weapon::PISTOL, foe::POLICE, 220.0, 56.0, 2, "and 2 to the head, which the vest does not cover"),
        (weapon::PISTOL, foe::WALKER, 31.0, 34.0, 2, "pistol against one that touches the player"),
        (weapon::AK, foe::WALKER, 500.0, 34.0, 2, "AK-47: 2 rounds to the body"),
        (weapon::CARBINE, foe::WALKER, 500.0, 34.0, 2, "service rifle: 2 rounds"),
        (weapon::REVOLVER, foe::WALKER, 400.0, 34.0, 1, "revolver: 1 shot"),
        (weapon::SAWN_OFF, foe::WALKER, 90.0, 34.0, 1, "sawn-off shotgun: 1 shot near by"),
        (weapon::CROSSBOW, foe::WALKER, 400.0, 34.0, 1, "crossbow: 1 bolt"),
        (weapon::MACHETE, foe::WALKER, 66.0, 36.0, 2, "machete: 2 blows"),
        (weapon::FIRE_AXE, foe::WALKER, 75.0, 36.0, 1, "fire axe: 1 blow"),
        (weapon::CROWBAR, foe::WALKER, 66.0, 36.0, 2, "crowbar: 2 blows"),
        (weapon::SLEDGE, foe::WALKER, 75.0, 36.0, 1, "sledgehammer: 1 blow"),
        (weapon::SAWN_OFF, foe::WALKER, 500.0, 34.0, 0, "the sawn-off does nothing across a street"),
    ];
    for k in 0..cases.len() {
        let (w, kind, far, high, want, what) = cases[k];
        arm(g, w);
        put(g, kind, yaw, far);
        g.boom.yaw = yaw;
        let n = shots_to_kill(g, w, high);
        let told = seen(g, EventKind::Headshot) > 0;
        let head = weapon::def(w).gun && high == 56.0;
        if told != head {
            c.line(false, "a kill by a shot in the head is told, and no other");
        }
        if n != want {
            println!("      {}: took {}, the zombie has {} left", what, n, zombie_hp(g));
        }
        c.line(n == want, what);
    }
    arm(g, weapon::PISTOL);
    put(g, foe::WALKER, yaw, 1200.0);
    aim_at(g, 34.0, BUTTON_RIGHT);
    let before = zombie_hp(g);
    frame(g, &input(0, BUTTON_RIGHT | BUTTON_LEFT));
    c.line(seen(g, EventKind::Shot) == 1 && zombie_hp(g) == before, "a pistol's bullet ends before 1200 units");
    arm(g, weapon::SMG);
    put(g, foe::WALKER, yaw, 800.0);
    aim_at(g, 34.0, BUTTON_RIGHT);
    let before = zombie_hp(g);
    frame(g, &input(0, BUTTON_RIGHT | BUTTON_LEFT));
    c.line(seen(g, EventKind::Shot) == 1 && zombie_hp(g) == before, "a submachine gun's before 800, where the pistol's still hits");
    arm(g, weapon::FISTS);
    put(g, foe::WALKER, yaw, 90.0);
    g.boom.yaw = yaw;
    wait(g, 2, 0, 0);
    frame(g, &input(0, BUTTON_LEFT));
    c.line(seen(g, EventKind::Swing) == 1 && seen(g, EventKind::Hit) == 0, "nothing is hit beyond the reach");
    arm(g, weapon::BAT);
    put(g, foe::WALKER, yaw + PI, 60.0);
    g.boom.yaw = yaw;
    wait(g, 2, 0, 0);
    frame(g, &input(0, BUTTON_LEFT));
    let swung = seen(g, EventKind::Swing) == 1;
    c.line(swung && !come_round(g, weapon::BAT), "nor behind the back");
}

// A bat and a hatchet land a tenth of a second after the click, where one looks by then; what ends the blow before that ends it.
fn check_wind_up(c: &mut Check, g: &mut Game, yaw: f32) {
    for (w, want, what) in [(weapon::FISTS, 0, "fists land with the click"), (weapon::KNIFE, 0, "so does a knife"), (weapon::BAT, 6, "a bat lands 6 steps after it"), (weapon::HATCHET, 6, "and a hatchet")] {
        arm(g, w);
        put(g, foe::WALKER, yaw, 45.0);
        g.boom.yaw = yaw;
        wait(g, 2, 0, 0);
        let mut at = -1;
        let mut hits = 0;
        for f in 0..30 {
            hold_still(g);
            frame(g, &input(0, if f == 0 { BUTTON_LEFT } else { 0 }));
            if seen(g, EventKind::Hit) > 0 {
                hits += 1;
                at = f;
            }
        }
        if at != want || hits != 1 {
            println!("      landed at step {}, {} hits", at, hits);
        }
        c.line(at == want && hits == 1, what);
    }
    arm(g, weapon::BAT);
    let mut swings = 0;
    for _f in 0..240 {
        frame(g, &input(0, BUTTON_LEFT));
        survival_mut(g).needs.stamina = 100.0;
        swings += seen(g, EventKind::Swing);
    }
    c.line(swings == 5, "held for 4 s, the bat swings 5 times (every 0.8 s, as before)");
    for away in 0..2 {
        // clicked at it and turned away, and the other way about
        arm(g, weapon::BAT);
        put(g, foe::WALKER, yaw, 60.0);
        g.boom.yaw = if away == 1 { yaw } else { yaw + PI };
        wait(g, 2, 0, 0);
        frame(g, &input(0, BUTTON_LEFT));
        g.boom.yaw = if away == 1 { yaw + PI } else { yaw };
        let hit = come_round(g, weapon::BAT);
        c.line(hit == (away == 0), if away == 1 { "a bat's blow misses what one has turned away from" } else { "and hits what one has turned to" });
    }
    arm(g, weapon::BAT);
    put(g, foe::WALKER, yaw, 60.0);
    g.boom.yaw = yaw;
    wait(g, 2, 0, 0);
    frame(g, &input(0, BUTTON_LEFT));
    let mut i = input(0, 0);
    i.wheel = 1;
    hold_still(g);
    frame(g, &i);
    c.line(survival(g).weapon() != weapon::BAT && !come_round(g, weapon::BAT), "changing the weapon ends a blow that has not landed");
}

fn check_loading(c: &mut Check, g: &mut Game) {
    for w in [weapon::MOSIN, weapon::GARAND, weapon::WINCHESTER] {
        arm(g, w);
        let d = weapon::def(w);
        give(g, "ammo308", "3");
        frame(g, &input(0, 0)); // release the previous case's trigger before clicking
        frame(g, &input(0, BUTTON_LEFT));
        let fired = seen(g, EventKind::Shot) == 1;
        wait(g, 90, 0, BUTTON_LEFT);
        c.line(fired && survival(g).rounds() == (d.magazine - 1, 3), &format!("{} fires once per click", d.name));
        frame(g, &input(KEY_R, 0));
        wait(g, 200, 0, 0);
        c.line(survival(g).rounds() == (d.magazine, 2), &format!("{} reloads from rifle rounds", d.name));
    }
    arm(g, weapon::PISTOL);
    survival_mut(g).fight.loaded[weapon::PISTOL as usize] = 0;
    give(g, "9mm_rounds", "5");
    c.line(survival(g).weapon() == weapon::PISTOL && survival(g).rounds() == (0, 5), "a pistol and 5 rounds");
    frame(g, &input(KEY_R, 0));
    c.line(seen(g, EventKind::Reload) == 1, "R begins a reload");
    wait(g, 100, 0, 0);
    c.line(survival(g).rounds() == (5, 0), "1.5 s later the 5 are in and the bag is empty of them");
    let mut shots = 0;
    for f in 0..40 {
        frame(g, &input(0, if f == 0 || f == 20 { BUTTON_LEFT } else { 0 }));
        shots += seen(g, EventKind::Shot);
    }
    c.line(shots == 2 && survival(g).rounds() == (3, 0), "2 clicks, 2 shots, 3 left");
    give(g, "9mm_rounds", "20");
    frame(g, &input(KEY_R, 0));
    wait(g, 100, 0, 0);
    c.line(survival(g).rounds() == (12, 11), "a reload fills the magazine of 12 and takes 9 of 20");

    // interrupted: by the wheel, and by a hotbar key
    survival_mut(g).fight.loaded[weapon::PISTOL as usize] = 4;
    frame(g, &input(KEY_R, 0));
    wait(g, 30, 0, 0);
    let mut i = input(0, 0);
    i.wheel = 1;
    frame(g, &i);
    let other = survival(g).weapon();
    wait(g, 120, 0, 0);
    i.wheel = -1;
    frame(g, &i);
    wait(g, 5, 0, 0);
    c.line(other == weapon::FISTS && survival(g).weapon() == weapon::PISTOL && survival(g).rounds() == (4, 11), "changing the weapon stops a reload with nothing loaded");
    frame(g, &input(KEY_R, 0));
    wait(g, 30, 0, 0);
    // (the pistol's own key puts it away)
    frame(g, &input(KEY_1, 0));
    wait(g, 120, 0, 0);
    c.line(survival(g).weapon() == weapon::FISTS && survival(g).fight.loaded[weapon::PISTOL as usize] == 4 && survival(g).bag.count(weapon::def(weapon::PISTOL).ammo) == 11, "so does a hotbar key");

    // a held trigger: the weapon's own rate
    arm(g, weapon::PISTOL);
    let mut shots = 0;
    let mut first = false;
    for f in 0..120 {
        frame(g, &input(0, BUTTON_LEFT));
        shots += seen(g, EventKind::Shot);
        if f == 0 {
            first = shots == 1;
        }
    }
    c.line(first, "the shot is on the frame of the click");
    c.line(shots == 9 && survival(g).rounds().0 == 3, "held for 2 s, the pistol fires 9 times (every 0.23 s)");

    // the submachine gun: automatic, from a magazine of 30, on the pistol's rounds
    arm(g, weapon::SMG);
    let mut shots = 0;
    for _f in 0..120 {
        frame(g, &input(0, BUTTON_LEFT));
        shots += seen(g, EventKind::Shot);
    }
    c.line(shots == 23 && survival(g).rounds() == (7, 0), "held for 2 s, the submachine gun fires 23 times (every 0.09 s)");
    if shots != 23 {
        println!("      {} shots", shots);
    }
    wait(g, 20, 0, 0);
    give(g, "9mm_rounds", "40");
    frame(g, &input(KEY_R, 0));
    let began = seen(g, EventKind::Reload) == 1;
    wait(g, 125, 0, 0);
    let early = survival(g).rounds() == (7, 40);
    wait(g, 15, 0, 0);
    c.line(began && early && survival(g).rounds() == (30, 17), "2.2 s later 23 of the pistol's rounds have filled it");
    let mut shots = 0;
    let mut loads = 0;
    for _f in 0..400 {
        frame(g, &input(0, BUTTON_LEFT));
        shots += seen(g, EventKind::Shot);
        loads += seen(g, EventKind::Reload);
    }
    c.line(shots == 47 && loads == 1 && survival(g).rounds() == (0, 0), "held on, it empties itself, loads the last 17 and fires them too");

    // empty: the trigger loads it, or clicks
    arm(g, weapon::SHOTGUN);
    survival_mut(g).fight.loaded[weapon::SHOTGUN as usize] = 0;
    give(g, "shells", "2");
    frame(g, &input(0, BUTTON_LEFT));
    c.line(seen(g, EventKind::Reload) == 1 && seen(g, EventKind::Dry) == 0, "the trigger on an empty shotgun with shells in the bag loads it");
    wait(g, 200, 0, 0);
    c.line(survival(g).rounds() == (2, 0), "3 s: the two shells are in");
    let mut shots = 0;
    let mut dry = 0;
    for _f in 0..150 {
        frame(g, &input(0, BUTTON_LEFT));
        shots += seen(g, EventKind::Shot);
        dry += seen(g, EventKind::Dry);
    }
    c.line(shots == 2 && dry >= 1, "out of ammunition: Dry and no shot");
    frame(g, &input(0, 0));
    wait(g, 30, 0, 0);
    frame(g, &input(0, BUTTON_LEFT));
    c.line(seen(g, EventKind::Dry) == 1 && seen(g, EventKind::Shot) == 0 && survival(g).rounds() == (0, 0), "and again at the next click");
}

// The newer guns and blows: one shot a pull or not, how they are loaded, and the bolt.
fn check_newer(c: &mut Check, g: &mut Game, yaw: f32) {
    for (w, rounds, one) in [(weapon::AK, "ammo762", false), (weapon::CARBINE, "ammo556", false), (weapon::REVOLVER, "ammo44", true), (weapon::SAWN_OFF, "shells", true), (weapon::CROSSBOW, "bolts", true)] {
        arm(g, w);
        let d = weapon::def(w);
        give(g, rounds, "3");
        g.boom.yaw = yaw;
        frame(g, &input(0, 0));
        frame(g, &input(0, BUTTON_LEFT));
        let mut shots = seen(g, EventKind::Shot);
        for _f in 0..30 {
            frame(g, &input(0, BUTTON_LEFT));
            shots += seen(g, EventKind::Shot);
        }
        let fired = if one { shots == 1 } else { shots >= 5 };
        c.line(fired, &format!("{}: {} while the button is held", d.name, if one { "one shot a pull" } else { "one after the other" }));
        frame(g, &input(0, 0));
        // (the empty ones began to reload by themselves at the held trigger's first pull after the shot, or do now)
        frame(g, &input(KEY_R, 0));
        wait(g, 220, 0, 0);
        let taken = (shots as u16).min(3);
        let want = (d.magazine - shots as u16 + taken, 3 - taken as u32);
        c.line(survival(g).rounds() == want, &format!("{} reloads from its own rounds", d.name));
    }
    // the service rifle's burst blooms more slowly than the AK's
    let mut bloom = [0.0f64; 2];
    for (k, w) in [weapon::AK, weapon::CARBINE].iter().enumerate() {
        arm(g, *w);
        frame(g, &input(0, 0));
        frame(g, &input(0, BUTTON_LEFT));
        bloom[k] = survival(g).fight.bloom;
    }
    c.line(bloom[1] < bloom[0], "the service rifle blooms more slowly");
    // bolts: none flies as a streak, and of 40 into the ground about 6 in 10 lie there again
    let mut lain = 0;
    let mut streaks = 0;
    arm(g, weapon::CROSSBOW);
    g.boom.yaw = yaw;
    for _k in 0..40 {
        survival_mut(g).fight.loaded[weapon::CROSSBOW as usize] = 1;
        survival_mut(g).fight.cooldown = 0.0;
        g.boom.tilt = 0.75;
        let before = survival(g).loot.ground.iter().filter(|t| t.stack.item == item::BOLTS).count();
        wait(g, 2, 0, 0);
        frame(g, &input(0, BUTTON_LEFT));
        for _f in 0..30 {
            streaks += survival(g).fight.tracers.len();
            frame(g, &input(0, 0));
        }
        lain += survival(g).loot.ground.iter().filter(|t| t.stack.item == item::BOLTS).count() - before;
    }
    c.line(streaks == 0, "a bolt draws no streak");
    if !(16..=32).contains(&lain) {
        println!("      {} of 40 bolts lie there", lain);
    }
    c.line((16..=32).contains(&lain), "of 40 bolts into the ground about 6 in 10 lie there again");
}

fn check_noise(c: &mut Check, g: &mut Game, yaw: f32) {
    for k in 0..GUNS.len() {
        let w = GUNS[k];
        arm(g, w);
        put(g, foe::WALKER, yaw + PI, 600.0);
        g.boom.yaw = yaw;
        frame(g, &input(0, BUTTON_LEFT));
        let radius = NOISE_SHOT * weapon::def(w).noise;
        let s = survival(g);
        let mut found = false;
        for i in 0..s.foes.noises.len() {
            let n = s.foes.noises[i];
            let z = s.foes.list[0];
            let d = ((n.x - z.x) * (n.x - z.x) + (n.y - z.y) * (n.y - z.y)).sqrt();
            found = found || (n.radius == radius && senses::hears(d, n.radius, 1.0, false));
        }
        let mut what = "a shot of the ".to_string();
        what.push_str(weapon::def(w).name);
        what.push_str(" is a noise a zombie 600 units behind hears");
        c.line(found, &what);
    }
    arm(g, weapon::BAT);
    frame(g, &input(0, BUTTON_LEFT));
    come_round(g, weapon::BAT);
    let s = survival(g);
    let mut found = false;
    for i in 0..s.foes.noises.len() {
        found = found || s.foes.noises[i].radius == NOISE_MELEE;
    }
    c.line(found, "a blow is a small noise");
}

fn check_spread(c: &mut Check, g: &mut Game) {
    arm(g, weapon::PISTOL);
    wait(g, 5, 0, BUTTON_RIGHT);
    let aimed = survival(g).fight.spread_now();
    wait(g, 5, 0, 0);
    let hip = survival(g).fight.spread_now();
    wait(g, 30, fang::host::KEY_UP, 0);
    let walking = survival(g).fight.spread_now();
    wait(g, 60, 0, 0);
    c.line(aimed == 0.0 && hip > aimed && walking > hip, "aimed and still a pistol shoots true, from the hip wider, walking wider yet");
    wait(g, 100, 0, BUTTON_LEFT);
    let burst = survival(g).fight.spread_now();
    wait(g, 90, 0, 0);
    let rested = survival(g).fight.spread_now();
    c.line(burst > hip + 0.05 && rested == hip, "a burst blooms and it comes back");
    arm(g, weapon::RIFLE);
    wait(g, 5, 0, 0);
    let hip = survival(g).fight.spread_now();
    wait(g, 5, 0, BUTTON_RIGHT);
    let aimed = survival(g).fight.spread_now();
    c.line(hip == 0.10 && aimed == 0.0, "the rifle: 0.10 from the hip, none aimed");
    arm(g, weapon::SMG);
    wait(g, 5, 0, 0);
    let hip = survival(g).fight.spread_now();
    wait(g, 5, 0, BUTTON_RIGHT);
    let aimed = survival(g).fight.spread_now();
    wait(g, 60, 0, BUTTON_RIGHT | BUTTON_LEFT);
    let burst = survival(g).fight.spread_now();
    c.line(hip == 0.05 && aimed == 0.0 && burst > 0.05 && burst < 0.10, "the submachine gun: 0.05 from the hip, none aimed until a burst shakes it");
    arm(g, weapon::SHOTGUN);
    wait(g, 5, 0, BUTTON_RIGHT);
    c.line(survival(g).fight.spread_now() == 0.30, "the shotgun: its fan of 0.30");
    arm(g, weapon::KNIFE);
    wait(g, 2, 0, 0);
    c.line(survival(g).fight.spread_now() == 0.0, "no spread without a gun");
}

// The weapon sits by the figure's hand, points where an aimed shot goes, and is drawn.
fn check_hand(c: &mut Check, g: &mut Game, yaw: f32) {
    let all: [u8; 19] = [weapon::BAT, weapon::KNIFE, weapon::HATCHET, weapon::PISTOL, weapon::SHOTGUN, weapon::RIFLE, weapon::MOSIN, weapon::GARAND, weapon::WINCHESTER, weapon::SMG, weapon::AK, weapon::CARBINE, weapon::REVOLVER, weapon::SAWN_OFF, weapon::CROSSBOW, weapon::MACHETE, weapon::FIRE_AXE, weapon::CROWBAR, weapon::SLEDGE];
    let mut there = true;
    let mut drawn = true;
    let mut pointing = true;
    for k in 0..all.len() {
        let w = all[k];
        arm(g, w);
        g.boom.yaw = yaw;
        g.boom.tilt = -0.18;
        let buttons = if weapon::def(w).gun { BUTTON_RIGHT } else { 0 };
        wait(g, 40, 0, buttons);
        let mut batch = fang::batch::Batch::new();
        survival(g).props(g.ox, g.oy, &mut batch);
        drawn = drawn && batch.triangle_count() > 20;
        match survival(g).fight.held {
            Some(h) => {
                let dx = h.at[0] - g.ch.x;
                let dy = h.at[1] - g.ch.y;
                let up = h.at[2] - g.ch.z;
                there = there && h.weapon == w && (dx * dx + dy * dy).sqrt() < 24.0 && up > 15.0 && up < 60.0;
                if weapon::def(w).gun {
                    // the camera's way, which is the shot's
                    let cp = cos(g.cam.pitch);
                    let look = fang::math::Vec3::new(-sin(g.cam.yaw) * cp, sin(g.cam.pitch), -cos(g.cam.yaw) * cp);
                    let close = h.forward.normalized().dot(look);
                    pointing = pointing && close > 0.99;
                    if close <= 0.99 {
                        println!("      {}: {} off the cross-hair's way", weapon::def(w).name, close);
                    }
                }
            }
            None => there = false,
        }
    }
    c.line(there, "every weapon is in the figure's hand");
    c.line(drawn, "and is drawn");
    c.line(pointing, "an aimed gun points where it shoots");
    arm(g, weapon::PISTOL);
    g.boom.yaw = yaw;
    wait(g, 40, 0, BUTTON_RIGHT);
    frame(g, &input(0, BUTTON_RIGHT | BUTTON_LEFT));
    let s = survival(g);
    let from_muzzle = match s.fight.held {
        Some(h) => {
            let m = h.muzzle();
            s.fight.tracers.len() == 1 && (s.fight.tracers[0].ax - m[0]).abs() < 0.01 && (s.fight.tracers[0].ay - m[1]).abs() < 0.01
        }
        None => false,
    };
    c.line(from_muzzle, "the tracer starts at the muzzle");
    // and so does a round that flies: each step's streak goes on where the last one ended, until it is on the round's own line
    g.set_ballistics(Some(true));
    let mut leaves = false;
    let mut goes_on = true;
    let mut apart: Vec<f64> = Vec::new(); // from where it is to where it is drawn, step by step
    arm(g, weapon::PISTOL);
    g.boom.yaw = yaw;
    g.boom.tilt = 0.0;
    wait(g, 40, 0, BUTTON_RIGHT);
    frame(g, &input(0, BUTTON_RIGHT | BUTTON_LEFT));
    let mut last: Option<[f64; 3]> = None;
    for k in 0..40 {
        let s = survival(g);
        if s.fight.rounds.len() != 1 || s.fight.tracers.is_empty() {
            break;
        }
        let t = s.fight.tracers[s.fight.tracers.len() - 1];
        let off = |a: [f64; 3], b: [f64; 3]| ((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1]) + (a[2] - b[2]) * (a[2] - b[2])).sqrt();
        let from = [t.ax, t.ay, t.az as f64];
        let to = [t.bx, t.by, t.bz as f64];
        if k == 0 {
            leaves = s.fight.held.map_or(false, |h| off(h.muzzle(), from) < 0.01);
        }
        goes_on = goes_on && last.map_or(true, |l| off(l, from) < 0.01);
        last = Some(to);
        apart.push(off(s.fight.rounds[0].round.at, to));
        frame(g, &input(0, BUTTON_RIGHT));
    }
    let nears = apart.windows(2).all(|w| w[1] <= w[0] + 0.01);
    let joined = apart.len() > 3 && apart[0] > 1.0 && apart[apart.len() - 1] < apart[0] * 0.9;
    if !(leaves && goes_on && nears && joined) {
        println!("      leaves {} goes on {} nears {}: {:?}", leaves, goes_on, nears, apart);
    }
    c.line(leaves && goes_on && nears && joined, "a flying round is seen to leave the muzzle and comes onto its line");
    g.set_ballistics(None);

    // Long guns stay two-handed even when NOT aiming (both idle and sprinting).
    let longs: [u8; 5] = [weapon::SHOTGUN, weapon::RIFLE, weapon::MOSIN, weapon::GARAND, weapon::WINCHESTER];
    let mut two_idle = true;
    let mut two_sprint = true;
    for k in 0..longs.len() {
        let w = longs[k];
        arm(g, w);
        g.boom.yaw = yaw;
        wait(g, 30, 0, 0);
        two_idle = two_idle && g.ch.arms.on && g.ch.arms.right.is_some() && g.ch.arms.left.is_some();
        wait(g, 20, fang::host::KEY_UP | fang::host::KEY_THRUST, 0);
        two_sprint = two_sprint && g.ch.arms.on && g.ch.arms.right.is_some() && g.ch.arms.left.is_some();
    }
    c.line(two_idle, "long guns are held in two hands when not aiming");
    c.line(two_sprint, "long guns are held in two hands while sprinting");
}

// A point of a house's frame in the world.
fn in_house(h: &HouseWalk, along_i: bool, u: f64, v: f64) -> (f64, f64) {
    let (a, f) = if along_i { (u, v) } else { (v, u) };
    to_world(&h.spec, a, f)
}

// A place just outside an outer wall and one just inside it, where the wall has no hole: (outside, inside, floor).
pub fn wall_places(g: &mut Game) -> Option<((f64, f64), (f64, f64), f64)> {
    let mut scratch: Vec<Obstacle> = Vec::new();
    let mut near_misses = 0;
    for i in 0..g.world.slots.len() {
        let chunk = &g.world.slots[i];
        if !chunk.live {
            continue;
        }
        for k in 0..chunk.open.len() {
            let h = &chunk.open[k];
            for n in 0..h.cuts.len() {
                let cut = h.cuts[n];
                if cut.floor != 0 || cut.side < 0 {
                    continue;
                }
                let (face, out) = if cut.side == 0 || cut.side == 2 { (cut.t0, -1.0) } else { (cut.t1, 1.0) };
                for side in 0..2 {
                    let u = if side == 0 { cut.lo - 36.0 } else { cut.hi + 36.0 };
                    let z = h.floor_z(0);
                    let a = in_house(h, cut.along_i, u, face + out * 26.0);
                    let b = in_house(h, cut.along_i, u, face - out * 34.0);
                    // a wall between them, and free ground behind the outer one
                    let far = in_house(h, cut.along_i, u, face + out * 140.0);
                    let through = g.world.sight_blocked([a.0, a.1, z + CHEST], [b.0, b.1, z + CHEST], &mut scratch).is_some();
                    let free = g.world.sight_blocked([a.0, a.1, z + CHEST], [far.0, far.1, z + CHEST], &mut scratch).is_none();
                    let level = (g.world.footing(a.0, a.1) - z).abs() < 30.0 && (g.world.footing(far.0, far.1) - z).abs() < 30.0;
                    if through {
                        near_misses += 1;
                    }
                    if through && free && level {
                        return Some((a, b, z));
                    }
                }
            }
        }
    }
    println!("      walls tried: {}", near_misses);
    None
}

fn check_walls(c: &mut Check, g: &mut Game) {
    let found = wall_places(g);
    c.line(found.is_some(), "an outer wall of a house is found");
    let (a, b, z) = match found {
        Some(v) => v,
        None => return,
    };
    // the player outside, turned to the wall
    let to_wall = atan2(-((b.0 - a.0) as f32), -((b.1 - a.1) as f32));
    g.teleport(a.0, a.1, to_wall);
    wait(g, 30, 0, 0);
    let weapons: [u8; 5] = [weapon::FISTS, weapon::BAT, weapon::PISTOL, weapon::RIFLE, weapon::SMG];
    for k in 0..weapons.len() {
        let w = weapons[k];
        let gun = weapon::def(w).gun;
        // through the wall
        arm(g, w);
        survival_mut(g).foes.spawn(foe::WALKER, b.0, b.1, z, to_wall + PI, Mind::Idle, false);
        g.boom.yaw = to_wall;
        let hold = if gun { BUTTON_RIGHT } else { 0 };
        if gun {
            aim_at(g, 34.0, hold);
        }
        let before = zombie_hp(g);
        hold_still(g);
        frame(g, &input(0, hold | BUTTON_LEFT));
        let acted = seen(g, EventKind::Shot) + seen(g, EventKind::Swing) == 1;
        let hit = if gun { seen(g, EventKind::Hit) > 0 } else { come_round(g, w) };
        let unharmed = !hit && zombie_hp(g) == before;
        let dust = !gun || (survival(g).fight.marks.len() == 1 && !survival(g).fight.marks[0].flesh);
        // the same on this side of it
        arm(g, w);
        let free = (2.0 * a.0 - b.0, 2.0 * a.1 - b.1);
        survival_mut(g).foes.spawn(foe::WALKER, free.0, free.1, z, to_wall, Mind::Idle, false);
        g.boom.yaw = to_wall + PI;
        if gun {
            aim_at(g, 34.0, hold);
        } else {
            wait(g, 40, 0, 0);
        }
        hold_still(g);
        frame(g, &input(0, hold | BUTTON_LEFT));
        let hit = if gun { seen(g, EventKind::Hit) > 0 } else { come_round(g, w) };
        let mut what = weapon::def(w).name.to_string();
        what.push_str(": the wall stops it, and the same without a wall hits");
        if !(acted && unharmed && dust && hit) {
            println!("      acted {} unharmed {} dust {} hit without wall {}", acted, unharmed, dust, hit);
        }
        c.line(acted && unharmed && dust && hit, &what);
        wait(g, 60, 0, 0);
    }
}

// A life as it starts, the fists and the turning to whoever is nearest: blows connect, and the kills are counted.
fn check_start(c: &mut Check) {
    let mut g = new_game();
    crate::foes::hunters(&mut g);
    let mut swings = 0;
    let mut hits = 0;
    let mut deaths = 0;
    for _f in 0..3600 {
        let (dx, any) = aim_at_nearest(&g);
        if !any || survival(&g).dead {
            break;
        }
        let mut i = input(0, BUTTON_LEFT);
        i.dx = dx;
        frame(&mut g, &i);
        swings += seen(&g, EventKind::Swing);
        hits += seen(&g, EventKind::Hit);
        deaths += seen(&g, EventKind::ZombieDied);
    }
    c.line(swings > 0 && hits > 0, "a blow of the fists connects");
    c.line(deaths > 0 && survival(&g).kills == deaths, "fists kill, and the kills are counted");
    report(&g);
}

// A car or a tree's trunk put between the two, in the chunk's own list, stops a bullet and a blow; taken away again, both land.
fn check_cover(c: &mut Check, g: &mut Game, yaw: f32) {
    let cases: [(u8, u8, f64, &str); 4] = [
        (weapon::PISTOL, KIND_CAR, 220.0, "a car stops a bullet"),
        (weapon::PISTOL, KIND_TRUNK, 220.0, "a trunk stops a bullet"),
        (weapon::BAT, KIND_CAR, 70.0, "a car stops a blow"),
        (weapon::BAT, KIND_TRUNK, 70.0, "a trunk stops a blow"),
    ];
    for k in 0..cases.len() {
        let (w, kind, far, what) = cases[k];
        let gun = weapon::def(w).gun;
        let hold = if gun { BUTTON_RIGHT } else { 0 };
        let mut unharmed = false;
        let mut lands = false;
        for covered in 0..2 {
            arm(g, w);
            put(g, foe::WALKER, yaw, far);
            g.boom.yaw = yaw;
            if gun {
                aim_at(g, 34.0, hold);
            } else {
                wait(g, 30, 0, 0);
            }
            let x = g.ch.x - (sin(yaw) as f64) * far * 0.5;
            let y = g.ch.y - (cos(yaw) as f64) * far * 0.5;
            let z = g.ch.z;
            let chunk = g.world.get((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
            let at = match chunk {
                Some(i) => i,
                None => return c.line(false, "the chunk between is there"),
            };
            let had = g.world.slots[at].obs.len();
            if covered == 0 {
                // thick: the shot leaves from the camera's line, beside the figure
                let mut o = Obstacle::circle(kind, x, y, 30.0, z - 5.0, z + 90.0);
                if kind == KIND_CAR {
                    // across the line
                    o.ux = cos(yaw) as f64;
                    o.uy = -(sin(yaw) as f64);
                    o.hu = 40.0;
                    o.hv = 8.0;
                }
                g.world.slots[at].obs.push(o);
            }
            let before = zombie_hp(g);
            hold_still(g);
            frame(g, &input(0, hold | BUTTON_LEFT));
            let mut hit = seen(g, EventKind::Hit) > 0;
            if !weapon::def(w).gun {
                hit = come_round(g, w) || hit;
            }
            if covered == 0 {
                unharmed = !hit && zombie_hp(g) == before;
                g.world.slots[at].obs.truncate(had);
            } else {
                lands = hit;
            }
            wait(g, 60, 0, 0);
        }
        if !(unharmed && lands) {
            println!("      unharmed behind it {} hit without it {}", unharmed, lands);
        }
        c.line(unharmed && lands, what);
    }
}

// Freelook (Alt): the view turns and the heading stays. Shots follow the camera, so a button held ends it at once.
fn check_freelook(c: &mut Check) {
    let mut g = new_game();
    arm(&mut g, weapon::PISTOL);
    wait(&mut g, 30, 0, 0);
    let yaw = g.boom.yaw;
    for _f in 0..20 {
        let mut i = input(KEY_ALT, 0);
        i.dx = 20;
        frame(&mut g, &i);
    }
    c.line(g.boom.yaw == yaw && g.cam.yaw != yaw, "freelook turns the view and not the heading");
    frame(&mut g, &input(KEY_ALT, BUTTON_RIGHT));
    c.line(g.cam.yaw == g.boom.yaw, "aiming ends freelook: the camera is behind the figure");
}

pub fn run(c: &mut Check) {
    check_start(c);
    check_freelook(c);
    let mut g = new_game();
    wait(&mut g, 600, 0, 0);
    let yaw = clear_way(&mut g, 560.0);
    check_kills(c, &mut g, yaw);
    check_wind_up(c, &mut g, yaw);
    check_loading(c, &mut g);
    check_newer(c, &mut g, yaw);
    check_cover(c, &mut g, yaw);
    check_noise(c, &mut g, yaw);
    check_spread(c, &mut g);
    check_hand(c, &mut g, yaw);
    // stamina: a blow costs 12 times the weapon's own
    arm(&mut g, weapon::BAT);
    frame(&mut g, &input(0, BUTTON_LEFT));
    c.line((100.0 - survival(&g).needs.stamina - SWING_COST * 1.3).abs() < 0.001, "a blow of the bat costs 15.6 stamina");
    check_walls(c, &mut g);
    // standing still, the figure turns to where one aims
    arm(&mut g, weapon::PISTOL);
    g.boom.yaw = g.ch.yaw + 2.5;
    wait(&mut g, 60, 0, BUTTON_RIGHT);
    c.line((sin(g.boom.yaw - g.ch.yaw)).abs() < 0.05 && cos(g.boom.yaw - g.ch.yaw) > 0.0, "standing still, the figure turns to where it aims");
    report(&g);
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "golden-fight" {
        golden();
    }
}

// ---- for tools/golden/survival-fight.mjs: one "G" line a fact, numbers in millionths -----------------------------------------

fn m(v: f64) -> i64 {
    (v * 1000000.0).round() as i64
}

fn between(r: &mut Rng, lo: f64, hi: f64) -> f64 {
    lo + (hi - lo) * (r.next_f32() as f64)
}

fn golden() {
    println!("G const {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}", m(SWING_COST), m(weapon::BULLET_SPEED), m(weapon::HEADSHOT_MULT), m(weapon::FIGURE_HEIGHT), m(weapon::HEAD_BAND), m(weapon::EYE_HEIGHT), m(weapon::AIM_FROM_REACH), m(weapon::AIM_FROM_TOP), m(weapon::BLOOM_BASE), m(weapon::BLOOM_STEP), m(weapon::BLOOM_MAX), m(weapon::BLOOM_RECOVER), m(weapon::BLOOM_GRACE), m(weapon::POINT_BLANK_REACH), m(weapon::PLAYER_RADIUS), m(weapon::KNOCK), m(weapon::KNOCK_BRUTE));
    for i in 0..weapon::MOSIN as usize { // only the original weapons have JavaScript counterparts
        let w = i as u8;
        let d = weapon::def(w);
        if d.gun {
            println!("G gun {} {} {} {} {} {} {} {} {} {}", i, m(d.damage), m(d.reach / weapon::BULLET_SPEED), m(d.cooldown), d.magazine, m(d.reload), d.pellets, m(d.spread), m(d.hip_spread), m(d.noise));
        } else {
            println!("G melee {} {} {} {} {} {} {} {}", i, m(d.damage), m(d.reach), m(d.arc), m(d.cooldown), m(d.stamina), m(d.stagger), m(d.push));
        }
        for k in 0..d.pellets {
            println!("G pellet {} {} {}", i, k, m(weapon::pellet_offset(w, k)));
        }
    }
    let mut r = Rng::new(77);
    let mut bloom = weapon::BLOOM_BASE;
    for _i in 0..200 {
        let idle = between(&mut r, 0.0, 0.5);
        let kept = weapon::bloom_recovered(bloom, idle);
        let next = weapon::bloom_after_shot(kept);
        println!("G bloom {} {} {} {}", m(bloom), m(idle), m(kept), m(next));
        bloom = if idle > 0.4 { kept } else { next };
    }
    for i in 0..300 {
        let kind = [foe::WALKER, foe::FERAL, foe::BRUTE][i % 3];
        let scale = foe::def(kind).scale;
        let h = between(&mut r, -10.0, 110.0);
        println!("G zone {} {} {}", kind, m(h), weapon::hit_zone(scale, h));
    }
    for _i in 0..200 {
        let p = [between(&mut r, -50.0, 50.0), between(&mut r, -50.0, 50.0), between(&mut r, -50.0, 50.0), between(&mut r, -50.0, 50.0), between(&mut r, -50.0, 50.0), between(&mut r, -50.0, 50.0)];
        println!("G seg {} {} {} {} {} {} {}", m(p[0]), m(p[1]), m(p[2]), m(p[3]), m(p[4]), m(p[5]), m(weapon::segment_distance(p[0], p[1], p[2], p[3], p[4], p[5])));
    }
    // whole bullets against up to three zombies: which one, where, and what it did
    let kinds: [FoeKind; 4] = [foe::WALKER, foe::FERAL, foe::BRUTE, foe::POLICE];
    for case in 0..1500 {
        let w = GUNS[case % 3];
        let px = between(&mut r, -100.0, 100.0);
        let py = between(&mut r, -100.0, 100.0);
        let angle = between(&mut r, -3.1, 3.1);
        let ux = cos(angle as f32) as f64;
        let uy = sin(angle as f32) as f64;
        let side = between(&mut r, -30.0, 30.0);
        let sx = px - uy * side;
        let sy = py + ux * side;
        let h0 = between(&mut r, 20.0, 80.0);
        let slope = between(&mut r, -0.2, 0.12);
        let n = 1 + (case / 3) % 3;
        let near = case % 5 == 0;
        let mut targets: Vec<weapon::Target> = Vec::new();
        let mut text = String::new();
        for k in 0..n {
            let kind = kinds[(case + k) % 4];
            let def = foe::def(kind);
            let far = if near && k == 0 { between(&mut r, 20.0, 50.0) } else { between(&mut r, 40.0, weapon::flight(w) + 40.0) };
            let off = between(&mut r, -40.0, 40.0);
            let x = sx + ux * far - uy * off;
            let y = sy + uy * far + ux * off;
            targets.push(weapon::Target { x: x, y: y, z: 0.0, radius: def.radius, scale: def.scale });
            text.push_str(&format!(" {} {} {}", kind, m(x), m(y)));
        }
        let b = weapon::Bullet { px: px, py: py, x: sx, y: sy, z: h0, ux: ux, uy: uy, slope: slope };
        let (at, zone) = match weapon::shot_hit(&targets, b, w, 1.0e9) {
            Some((i, zone, _along)) => (i as i64, zone as i64),
            None => (-1, -1),
        };
        println!("G shot {} {} {} {} {} {} {} {} {} {} {} {}{}", w, m(px), m(py), m(sx), m(sy), m(h0), m(angle), m(slope), at, zone, case, n, text);
    }
}
