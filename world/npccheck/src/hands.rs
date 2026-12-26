// hands - shots, blows, loading and being hurt (worldlib::survive_npchands), and zombies that go for NPCs. The NPCs are driven from here (Driver::Outside):
// the check lays their guns and pulls their triggers. All on one piece of level, open ground that it looks for at the start.

use fang::host::{Input, BUTTON_LEFT, BUTTON_RIGHT};
use fang::math::{atan2, cos, sin, PI};
use survival::ballistics::{self, METRE};
use survival::foe;
use survival::item::{self, ItemId};
use survival::needs::Needs;
use survival::npc::{self, Level, Nature, Role};
use survival::npcio::{Controls, Hand, GUN};
use survival::senses::Mind;
use survival::weapon;
use worldlib::game::Game;
use worldlib::obstacle::Obstacle;
use worldlib::survive::{EventKind, CHEST};
use worldlib::survive_npcs::{Driver, Newcomer, PLAYER};

use crate::{arena, survival, Tally, DT};

const FAR: f64 = 2000.0; // 60 m
const NEAR: f64 = 667.0; // 20 m
const HEAD: f64 = 55.0; // above the feet of one who stands

// A stretch of level ground with nothing on it: where it begins, and which way it goes (a yaw: forward is (-sin, -cos)).
#[derive(Clone, Copy)]
struct Lane {
    x: f64,
    y: f64,
    yaw: f32,
}

impl Lane {
    // `far` units along it and `aside` to its left.
    fn at(&self, far: f64, aside: f64) -> (f64, f64) {
        let (fx, fy) = (-(sin(self.yaw) as f64), -(cos(self.yaw) as f64));
        (self.x + fx * far + fy * aside, self.y + fy * far - fx * aside)
    }
}

fn level(g: &Game, x: f64, y: f64, z: f64) -> bool {
    (g.world.footing(x, y) - z).abs() < 10.0 && g.world.water(x, y) <= g.world.footing(x, y)
}

// Level and open for `long` units along a yaw from (x, y), and a wedge of 45 degrees to the left of its start.
fn open(g: &Game, lane: Lane, long: f64) -> bool {
    let z = g.world.footing(lane.x, lane.y);
    let mut scratch: Vec<Obstacle> = Vec::new();
    for side in [-40.0, 0.0, 40.0] {
        let (ax, ay) = lane.at(-60.0, side);
        let (bx, by) = lane.at(long, side);
        for up in [15.0, 55.0] {
            if g.world.sight_blocked([ax, ay, z + up], [bx, by, z + up], &mut scratch).is_some() {
                return false;
            }
        }
        for k in 0..((long / 50.0) as i32 + 2) {
            let (px, py) = lane.at(k as f64 * 50.0 - 60.0, side);
            if !level(g, px, py, z) {
                return false;
            }
        }
    }
    for k in 1..9 {
        let d = k as f64 * 50.0;
        let (px, py) = lane.at(d * 0.707, d * 0.707);
        if !level(g, px, py, z) || g.world.sight_blocked([lane.x, lane.y, z + 40.0], [px, py, z + 40.0], &mut scratch).is_some() {
            return false;
        }
    }
    true
}

fn find_lane() -> Option<(Game, Lane)> {
    let mut g = arena(0.0, 0.0);
    step(&mut g, &[]);
    let home = (g.ch.x, g.ch.y);
    for ring in 0..12 {
        for i in -ring..(ring + 1) {
            for j in -ring..(ring + 1) {
                if (i as i32).abs().max((j as i32).abs()) != ring {
                    continue;
                }
                for k in 0..16 {
                    let lane = Lane { x: home.0 + i as f64 * 300.0, y: home.1 + j as f64 * 300.0, yaw: k as f32 * PI / 8.0 };
                    if open(&g, lane, FAR + 100.0) {
                        g.teleport(lane.x, lane.y, lane.yaw);
                        for _f in 0..30 {
                            step(&mut g, &[]);
                        }
                        if open(&g, lane, FAR + 100.0) {
                            return Some((g, lane));
                        }
                    }
                }
            }
        }
    }
    None
}

// One frame, with no zombies in it but those of `keep`.
fn frame(g: &mut Game, i: &Input, keep: &[u32]) {
    survival(g).foes.list.retain(|z| keep.contains(&z.id));
    g.update(i);
    g.update_horde(i);
}

fn step(g: &mut Game, keep: &[u32]) {
    frame(g, &Input::idle(DT), keep);
}

fn seen(g: &mut Game, kind: EventKind) -> u32 {
    survival(g).events.iter().filter(|e| e.kind == kind).count() as u32
}

// A fresh one at (x, y) with nothing but clothes, driven from here.
fn put(g: &mut Game, x: f64, y: f64, yaw: f32, band: u32) -> u32 {
    let c = Newcomer { role: Role::Fighter, nature: Nature::Friendly, level: Level::Regular, band: band, number: 0, at: [x, y, 0.0], indoors: false, yaw: yaw, kit: false };
    let s = g.survival.as_mut().unwrap();
    let id = s.npc_spawn(&g.world, c);
    let i = s.npcs.at(id).unwrap();
    s.npcs.list[i].driver = Driver::Outside;
    s.npcs.list[i].controls = Controls::still();
    id
}

fn index(g: &mut Game, id: u32) -> usize {
    survival(g).npcs.at(id).unwrap()
}

// Gives it weapon `what` in hand, `loaded` in it and `spare` rounds in the bag.
fn arm(g: &mut Game, id: u32, what: ItemId, loaded: u16, spare: u16) {
    let i = index(g, id);
    let n = &mut survival(g).npcs.list[i];
    let w = item::def(what).weapon;
    n.bag.add(what, 1);
    if spare > 0 {
        n.bag.add(weapon::def(w).ammo, spare);
    }
    n.hands.weapon = w;
    n.hands.loaded[w as usize] = loaded;
    n.hands.wait = 0.0;
    n.hands.draw = 0.0;
}

fn controls(g: &mut Game, id: u32, c: Controls) {
    let i = index(g, id);
    survival(g).npcs.list[i].controls = c;
}

fn aiming(fire: bool) -> Controls {
    let mut c = Controls::still();
    c.aim = true;
    c.fire = fire;
    c
}

// Lays its gun from its chest on the point `to`, `aside` radians to the left of it and `over` above; with flying rounds the drop allowed for.
fn lay(g: &mut Game, id: u32, to: [f64; 3], aside: f32, over: f32) {
    let i = index(g, id);
    let s = survival(g);
    let flying = s.ballistics;
    let n = &mut s.npcs.list[i];
    let from = n.chest();
    let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
    let d = (dx * dx + dy * dy).sqrt();
    n.look = atan2(-(dx as f32), -(dy as f32)) + aside;
    n.pitch = atan2(dz as f32, d as f32) + over;
    let w = n.hands.weapon;
    if flying && weapon::def(w).gun {
        n.pitch += (ballistics::lift(w, d / METRE) - ballistics::lift(w, ballistics::zeros(w)[ballistics::usual(w)])) as f32;
    }
}

fn point(g: &mut Game, id: u32, high: f64) -> [f64; 3] {
    let i = index(g, id);
    let p = survival(g).npcs.list[i].place();
    [p[0], p[1], p[2] + high]
}

fn health(g: &mut Game, id: u32) -> f64 {
    match survival(g).npcs.at(id) {
        Some(i) => survival(g).npcs.list[i].needs.health,
        None => -1.0,
    }
}

fn heal(g: &mut Game, id: u32) {
    let i = index(g, id);
    survival(g).npcs.list[i].needs = Needs::new();
}

fn clear(g: &mut Game) {
    let s = survival(g);
    s.npcs.list.clear();
    s.fight.rounds.clear();
    s.foes.list.clear();
}

// One pull of the trigger by NPC `id`, and the frames after it until the round has long arrived.
fn pull(g: &mut Game, id: u32) {
    controls(g, id, aiming(true));
    step(g, &[]);
    step(g, &[]);
    controls(g, id, aiming(false));
    for _f in 0..45 {
        step(g, &[]);
    }
}

// Two facing each other `far` apart, the first with a gun, and looked at for long enough to be seen.
fn pair(g: &mut Game, lane: Lane, far: f64, gun: ItemId) -> (u32, u32) {
    clear(g);
    let (ax, ay) = lane.at(0.0, 0.0);
    let (bx, by) = lane.at(far, 0.0);
    let a = put(g, ax, ay, lane.yaw, 0);
    let b = put(g, bx, by, lane.yaw + PI, 0);
    arm(g, a, gun, weapon::def(item::def(gun).weapon).magazine, 0);
    controls(g, a, aiming(false));
    let at = point(g, b, CHEST);
    lay(g, a, at, 0.0, 0.0);
    for _f in 0..45 {
        step(g, &[]);
    }
    (a, b)
}

// One shot with the gun laid `aside` and `over` radians off the point `high` above the other's feet: what it lost.
fn shot(g: &mut Game, a: u32, b: u32, high: f64, aside: f32, over: f32) -> f64 {
    heal(g, b);
    let i = index(g, a);
    let w = survival(g).npcs.list[i].hands.weapon;
    survival(g).npcs.list[i].hands.loaded[w as usize] = weapon::def(w).magazine;
    survival(g).npcs.list[i].hands.wait = 0.0;
    let at = point(g, b, high);
    lay(g, a, at, aside, over);
    pull(g, a);
    100.0 - health(g, b)
}

fn gunfire(t: &mut Tally, g: &mut Game, lane: Lane) {
    let flesh = survival(g).mode.flesh;
    for flying in [false, true] {
        survival(g).ballistics = flying;
        let how = if flying { "flying" } else { "at once" };
        for (gun, far) in [(item::PISTOL, NEAR), (item::RIFLE, FAR)] {
            let d = weapon::def(item::def(gun).weapon);
            let (a, b) = pair(g, lane, far, gun);
            let body = shot(g, a, b, CHEST, 0.0, 0.0);
            let full = npc::harm(d.damage, false, flesh).min(100.0);
            let ok = if flying { body > full * 0.5 && body <= full + 0.1 } else { (body - full).abs() < 0.1 };
            t.line(ok, &format!("{} ({}) at {} m takes {:.1} of {:.1}", d.name, how, (far * 0.03).round(), body, full));
            if far < FAR {
                let head = shot(g, a, b, HEAD, 0.0, 0.0);
                t.line(head > body * 2.0, &format!("and to the head more: {:.1}", head));
                // where it went, as the shooter sees it
                let cases: [(f32, f32, &str); 4] = [(0.05, 0.0, "left"), (-0.05, 0.0, "right"), (0.0, 0.09, "over"), (0.0, -0.09, "under")];
                for (aside, over, name) in cases {
                    let lost = shot(g, a, b, CHEST, aside, over);
                    let f = survival(g).npcs.list[0].hands.fall;
                    let ok = lost == 0.0 && !f.hit && f.age < 2.0 && (f.aside - aside).abs() < 0.02 && (f.over - over).abs() < 0.02;
                    t.line(ok, &format!("({}) a shot laid {} is seen there: aside {:.3}, over {:.3}", how, name, f.aside, f.over));
                }
                shot(g, a, b, CHEST, 0.0, 0.0);
                let f = survival(g).npcs.list[0].hands.fall;
                t.line(f.hit && f.age < 2.0, &format!("({}) and one that hits is seen to", how));
                heal(g, b);
                let k = index(g, b);
                survival(g).npcs.list[k].eyes.passed = 1.0e6;
                let at = point(g, b, CHEST);
                lay(g, a, at, atan2(35.0, far as f32), 0.0);
                survival(g).npcs.list[0].hands.wait = 0.0;
                pull(g, a);
                let k = index(g, b);
                let passed = survival(g).npcs.list[k].eyes.passed;
                t.line(passed < 2.0 && health(g, b) > 99.0, &format!("({}) a round that goes by is noticed", how));
                // and with a zombie beside him it is not held against the one who shot
                let minds = survival(g).npcs.list[k].eyes.grudges.contains(&a);
                survival(g).npcs.list[k].eyes.grudges.clear();
                survival(g).npcs.list[k].eyes.known.clear();
                survival(g).npcs.list[k].eyes.passed = 1.0e6;
                survival(g).npcs.list[k].role = Role::Scavenger; // (a Fighter has no strangers)
                let (zx, zy) = lane.at(far + 40.0, -120.0);
                let z = zombie(g, zx, zy, lane.yaw);
                survival(g).npcs.list[0].hands.wait = 0.0;
                lay(g, a, at, atan2(35.0, far as f32), 0.0);
                controls(g, a, aiming(true));
                for f in 0..20 {
                    if f == 2 {
                        controls(g, a, aiming(false));
                    }
                    step(g, &[z]);
                }
                let k = index(g, b);
                let e = &survival(g).npcs.list[k].eyes;
                t.line(minds && e.passed < 2.0 && e.grudges.is_empty(), &format!("({}) and makes an enemy, but not where a zombie stands beside him", how));
                // but a bandit is shot at himself, whatever stands beside him
                survival(g).npcs.list[k].nature = Nature::Hostile;
                survival(g).npcs.list[k].eyes.known.clear();
                survival(g).npcs.list[0].hands.wait = 0.0;
                lay(g, a, at, atan2(35.0, far as f32), 0.0);
                controls(g, a, aiming(true));
                for f in 0..20 {
                    if f == 2 {
                        controls(g, a, aiming(false));
                    }
                    step(g, &[z]);
                }
                let k = index(g, b);
                t.line(survival(g).npcs.list[k].eyes.known.iter().any(|o| o.id == a && o.sure >= 1.0 && o.holds == GUN), &format!("({}) a bandit learns from it who shoots, zombie or not", how));
            }
        }
    }
    survival(g).ballistics = false;
}

fn loading(t: &mut Tally, g: &mut Game, lane: Lane) {
    clear(g);
    let (x, y) = lane.at(0.0, 0.0);
    let a = put(g, x, y, lane.yaw, 0);
    arm(g, a, item::PISTOL, 12, 30);
    let ammo = weapon::def(weapon::PISTOL).ammo;
    let mut fired = 0;
    let mut loads = 0;
    let mut before = 0.0;
    for _f in 0..600 {
        let i = index(g, a);
        let n = &survival(g).npcs.list[i];
        let empty = n.hands.loaded[weapon::PISTOL as usize] == 0;
        if n.hands.reload > before {
            loads += 1;
        }
        before = n.hands.reload;
        let mut c = aiming(true);
        c.reload = empty;
        controls(g, a, c);
        step(g, &[]);
        fired += seen(g, EventKind::NpcShot);
    }
    let i = index(g, a);
    let n = &survival(g).npcs.list[i];
    let left = n.hands.loaded[weapon::PISTOL as usize] as u32 + n.bag.count(ammo);
    t.line(fired == 42 && left == 0 && loads == 3, &format!("42 rounds are 42 shots over {} loadings: {} fired, {} left", loads, fired, left));
    // a run stops the loading, and nothing leaves the bag
    arm(g, a, item::PISTOL, 0, 12);
    let mut c = Controls::still();
    c.reload = true;
    controls(g, a, c);
    step(g, &[]);
    step(g, &[]);
    let i = index(g, a);
    let loading = survival(g).npcs.list[i].hands.reload > 0.0;
    c.reload = false;
    c.sprint = true;
    c.ahead = 1.0;
    controls(g, a, c);
    for _f in 0..60 {
        step(g, &[]);
    }
    let i = index(g, a);
    let n = &survival(g).npcs.list[i];
    t.line(loading && n.hands.reload == 0.0 && n.hands.loaded[weapon::PISTOL as usize] == 0 && n.bag.count(ammo) == 12, "a run stops the loading");
    clear(g);
    let a = put(g, x, y, lane.yaw, 0);
    arm(g, a, item::MOSIN, 5, 0);
    let mut fired = 0;
    for round in 0..2 {
        controls(g, a, aiming(true));
        for _f in 0..90 {
            step(g, &[]);
            fired += seen(g, EventKind::NpcShot);
        }
        t.line(fired == round + 1, &format!("a bolt action shoots once for each pull: {} after {} pulls", fired, round + 1));
        controls(g, a, aiming(false));
        step(g, &[]);
        step(g, &[]);
    }
    // the best gun it has rounds for, and it takes a moment to get it out
    clear(g);
    let a = put(g, x, y, lane.yaw, 0);
    arm(g, a, item::PISTOL, 12, 0);
    let i = index(g, a);
    survival(g).npcs.list[i].bag.add(item::AK, 1);
    survival(g).npcs.list[i].bag.add(item::BAT, 1);
    let mut c = Controls::still();
    c.hand = Hand::Gun;
    controls(g, a, c);
    step(g, &[]);
    step(g, &[]);
    let i = index(g, a);
    let kept = survival(g).npcs.list[i].hands.weapon == weapon::PISTOL;
    survival(g).npcs.list[i].bag.add(weapon::def(weapon::AK).ammo, 30);
    c.fire = true;
    controls(g, a, c);
    step(g, &[]);
    step(g, &[]);
    let i = index(g, a);
    let n = &survival(g).npcs.list[i];
    t.line(kept && n.hands.weapon == weapon::AK && n.hands.draw > 0.2 && n.view.arm.has_blade, "it takes the better gun once it has rounds for it, which takes a moment");
    c.hand = Hand::Blade;
    c.fire = false;
    controls(g, a, c);
    for _f in 0..30 {
        step(g, &[]);
    }
    let i = index(g, a);
    t.line(survival(g).npcs.list[i].hands.weapon == weapon::BAT, "and the club when a blade is asked for");
}

fn blows(t: &mut Tally, g: &mut Game, lane: Lane) {
    clear(g);
    let (ax, ay) = lane.at(0.0, 0.0);
    let (bx, by) = lane.at(45.0, 0.0);
    let a = put(g, ax, ay, lane.yaw, 3);
    let b = put(g, bx, by, lane.yaw + PI, 3);
    arm(g, a, item::KNIFE, 0, 0);
    let i = index(g, a);
    let before = survival(g).npcs.list[i].needs.stamina;
    let mut c = Controls::still();
    c.fire = true;
    controls(g, a, c);
    step(g, &[]);
    step(g, &[]);
    let lost = 100.0 - health(g, b);
    let full = npc::harm(weapon::def(weapon::KNIFE).damage, false, survival(g).mode.flesh);
    let i = index(g, a);
    let spent = before - survival(g).npcs.list[i].needs.stamina;
    t.line((lost - full).abs() < 1.0 && spent > 1.0, &format!("an NPC's knife takes {:.1} of {:.1}, and breath", lost, full));
    let k = index(g, b);
    let s = survival(g);
    t.line(s.npcs.list[k].eyes.struck < 1.0 && s.npcs.list[k].eyes.grudges.is_empty(), "a hit by one's own band is felt and not held against it");
    // the player's car, going along the lane, 40 units behind it
    heal(g, b);
    let at = point(g, b, 0.0);
    let (fx, fy) = (-(sin(lane.yaw) as f64), -(cos(lane.yaw) as f64));
    survival(g).npc_run_over(at[0] - fx * 40.0, at[1] - fy * 40.0, at[2], fx, fy, 300.0);
    survival(g).npc_run_over(at[0] - fx * 40.0, at[1] - fy * 40.0, at[2], fx, fy, 300.0);
    let lost = 100.0 - health(g, b);
    let full = npc::harm(foe::car_damage(300.0), false, survival(g).mode.flesh);
    t.line((lost - full).abs() < 1.0, &format!("a car at 9 m/s takes {:.1}, once", lost));
}

// The camera and the cross-hair onto a point, holding the buttons.
fn aim(g: &mut Game, to: [f64; 3], buttons: u8) {
    for _f in 0..45 {
        let (dx, dy) = (to[0] - g.cam.x, to[1] - g.cam.y);
        let yaw = atan2(-(dx as f32), -(dy as f32));
        let pitch = atan2((to[2] - g.cam.alt) as f32, (dx * dx + dy * dy).sqrt() as f32);
        let mut turn = yaw - g.boom.yaw;
        while turn > PI {
            turn -= 2.0 * PI;
        }
        while turn < -PI {
            turn += 2.0 * PI;
        }
        g.boom.yaw += turn * 0.7;
        g.boom.tilt -= (pitch - g.cam.pitch) * 0.5;
        press(g, buttons);
    }
}

fn press(g: &mut Game, buttons: u8) {
    let mut i = Input::idle(DT);
    i.buttons = buttons;
    frame(g, &i, &[]);
}

// One click, and how many hits the player is told of within a second.
fn click(g: &mut Game, hold: u8) -> u32 {
    press(g, hold | BUTTON_LEFT);
    let mut hits = seen(g, EventKind::Hit);
    for _f in 0..30 {
        press(g, hold);
        hits += seen(g, EventKind::Hit);
    }
    hits
}

fn players_own(t: &mut Tally, g: &mut Game, lane: Lane) {
    clear(g);
    g.teleport(lane.x, lane.y, lane.yaw);
    let s = survival(g);
    s.bag.clear();
    s.needs = Needs::new();
    let _ = s.command("give", "pistol 1");
    s.fight.loaded[weapon::PISTOL as usize] = 12;
    let (bx, by) = lane.at(250.0, 0.0);
    let b = put(g, bx, by, lane.yaw + PI, 0);
    for _f in 0..30 {
        step(g, &[]);
    }
    for flying in [false, true] {
        survival(g).ballistics = flying;
        heal(g, b);
        let at = point(g, b, CHEST);
        aim(g, at, BUTTON_RIGHT);
        let hits = click(g, BUTTON_RIGHT);
        let lost = 100.0 - health(g, b);
        t.line(hits == 1 && lost > 8.0 && lost < 20.0, &format!("the player's {} shot hits an NPC and marks it: {:.1}", if flying { "flying" } else { "at once" }, lost));
    }
    survival(g).ballistics = false;
    clear(g);
    let (bx, by) = lane.at(50.0, 0.0);
    let b = put(g, bx, by, lane.yaw + PI, 0);
    let s = survival(g);
    s.bag.clear();
    let _ = s.command("give", "knife 1");
    let (slain, kills) = (s.npcs.slain, s.kills);
    g.boom.yaw = lane.yaw;
    for _f in 0..10 {
        press(g, 0);
    }
    let hits = click(g, 0);
    let lost = 100.0 - health(g, b);
    t.line(hits == 1 && lost > 8.0, &format!("the player's blow too: {:.1}", lost));
    let i = index(g, b);
    survival(g).npcs.list[i].needs.health = 5.0;
    click(g, 0);
    let s = survival(g);
    let i = index_of_dead(s, b);
    t.line(s.npcs.list[i].dead && s.npcs.list[i].killer == PLAYER && s.npcs.slain == slain + 1 && s.kills == kills, "the player kills one: it counts as that and not as a zombie");
}

fn index_of_dead(s: &worldlib::survive::Survival, id: u32) -> usize {
    s.npcs.at(id).unwrap()
}

// The player is hurt and killed by an NPC.
fn player_hurt(t: &mut Tally, g: &mut Game, lane: Lane) {
    clear(g);
    g.teleport(lane.x, lane.y, lane.yaw);
    let s = survival(g);
    s.npcs.ghost = false;
    s.needs = Needs::new();
    let (x, y) = lane.at(600.0, 0.0);
    let a = put(g, x, y, lane.yaw + PI, 0);
    arm(g, a, item::RIFLE, 5, 0);
    let to = [g.ch.x, g.ch.y, g.ch.z + CHEST];
    let mut first = 0.0;
    let mut shots = 0;
    for flying in [false, true, true, true, true, true, true, true] {
        if survival(g).dead {
            break;
        }
        survival(g).ballistics = flying;
        let i = index(g, a);
        survival(g).npcs.list[i].hands.loaded[weapon::RIFLE as usize] = 5;
        survival(g).npcs.list[i].hands.wait = 0.0;
        lay(g, a, to, 0.0, 0.0);
        let before = survival(g).needs.health;
        pull(g, a);
        shots += 1;
        if shots == 1 {
            first = before - survival(g).needs.health;
        }
    }
    let s = survival(g);
    t.line(first > 10.0, &format!("an NPC's rifle hurts the player: {:.1}", first));
    t.line(s.dead, &format!("and kills him, with flying rounds too ({} shots)", shots));
    s.ballistics = false;
}

fn zombie(g: &mut Game, x: f64, y: f64, yaw: f32) -> u32 {
    let z = g.world.footing(x, y);
    survival(g).foes.spawn(foe::WALKER, x, y, z, yaw, Mind::Idle, false)
}

fn get(g: &mut Game, id: u32) -> Option<worldlib::survive_foes::Zombie> {
    survival(g).foes.list.iter().find(|z| z.id == id).map(|z| *z)
}

fn zombies(t: &mut Tally, g: &mut Game, lane: Lane) {
    // an NPC's kill gives the player nothing
    clear(g);
    g.teleport(lane.x, lane.y, lane.yaw);
    survival(g).npcs.ghost = true;
    let (ax, ay) = lane.at(0.0, 0.0);
    let (zx, zy) = lane.at(300.0, 0.0);
    let a = put(g, ax, ay, lane.yaw, 0);
    arm(g, a, item::RIFLE, 5, 0);
    let z = zombie(g, zx, zy, lane.yaw + PI);
    controls(g, a, aiming(false));
    let i = index(g, a);
    survival(g).npcs.list[i].look = lane.yaw;
    for _f in 0..30 {
        survival(g).foes.list.iter_mut().for_each(|o| o.stagger = 1.0);
        step(g, &[z]);
    }
    let ground = g.world.footing(zx, zy);
    lay(g, a, [zx, zy, ground + CHEST], 0.0, 0.0);
    let kills = survival(g).kills;
    survival(g).needs.stamina = 20.0;
    controls(g, a, aiming(true));
    let mut told = 0;
    for _f in 0..10 {
        step(g, &[z]);
        told += seen(g, EventKind::Hit) + seen(g, EventKind::ZombieDied) + seen(g, EventKind::Headshot);
    }
    let dead = get(g, z).map_or(false, |o| !o.alive());
    let s = survival(g);
    t.line(dead && told == 0 && s.kills == kills && s.needs.stamina < 30.0, "an NPC's kill of a zombie leaves the player's kills, breath and marks alone");

    // a zombie between a near NPC and a player farther off
    clear(g);
    g.teleport(lane.at(233.0, 233.0).0, lane.at(233.0, 233.0).1, lane.yaw);
    let s = survival(g);
    s.npcs.ghost = false;
    s.needs = Needs::new();
    let (ax, ay) = lane.at(130.0, 0.0);
    let a = put(g, ax, ay, lane.yaw + PI, 0);
    let z = zombie(g, lane.x, lane.y, lane.yaw);
    let mut went = false;
    let mut bitten = 0.0;
    for _f in 0..150 {
        step(g, &[z]);
        went = went || get(g, z).map_or(false, |o| o.after == a && o.mind == Mind::Chase);
        bitten = 100.0 - health(g, a);
        if bitten > 0.0 {
            break;
        }
    }
    let unhurt = survival(g).needs.health > 99.0;
    t.line(went && bitten > 10.0 && unhurt, &format!("a zombie goes for the near NPC and not the player farther off, and bites it: {:.1}", bitten));
    let i = index(g, a);
    survival(g).npcs.list[i].needs.health = 15.0;
    let mut frames = 0;
    while frames < 150 && !survival(g).npcs.list[i].dead {
        step(g, &[z]);
        frames += 1;
    }
    let s = survival(g);
    t.line(s.npcs.list[i].dead && s.npcs.list[i].killer == 0, "and kills it");
    let mut came = false;
    for _f in 0..150 {
        step(g, &[z]);
        came = came || (get(g, z).map_or(false, |o| o.after == 0 && o.mind == Mind::Chase) && survival(g).needs.health < 100.0);
        if came {
            break;
        }
    }
    t.line(came, "and then it turns to the player, and gets him");

    // it turns only to one much nearer
    for (player, turns) in [(260.0, false), (120.0, true)] {
        clear(g);
        let (px, py) = lane.at(player * 0.707, player * 0.707);
        g.teleport(px, py, lane.yaw);
        survival(g).needs = Needs::new();
        survival(g).npcs.ghost = true;
        let (ax, ay) = lane.at(320.0, 0.0);
        let a = put(g, ax, ay, lane.yaw + PI, 0);
        let z = zombie(g, lane.x, lane.y, lane.yaw);
        survival(g).foes.list[0].speed = 0.0;
        for _f in 0..20 {
            step(g, &[z]);
        }
        let first = get(g, z).map_or(false, |o| o.after == a && o.sees);
        survival(g).npcs.ghost = false;
        for _f in 0..20 {
            step(g, &[z]);
        }
        let after = get(g, z).map_or(9999, |o| o.after);
        t.line(first && after == if turns { 0 } else { a }, &format!("one after an NPC at 320 {} for the player at {}", if turns { "turns" } else { "does not turn" }, player));
    }

    // far from the player, it still sees and bites
    clear(g);
    g.teleport(lane.at(2300.0, 0.0).0, lane.at(2300.0, 0.0).1, lane.yaw);
    survival(g).npcs.ghost = false;
    let (ax, ay) = lane.at(130.0, 0.0);
    let a = put(g, ax, ay, lane.yaw + PI, 0);
    let z = zombie(g, lane.x, lane.y, lane.yaw);
    for _f in 0..150 {
        step(g, &[z]);
    }
    let lost = 100.0 - health(g, a);
    t.line(lost > 0.0, &format!("a zombie far from the player goes for an NPC by it: {:.1}", lost));
    survival(g).npcs.ghost = true;
}

pub fn run(t: &mut Tally) {
    let (mut g, lane) = match find_lane() {
        Some(v) => v,
        None => {
            t.line(false, "an open, level stretch of 63 m is found");
            return;
        }
    };
    gunfire(t, &mut g, lane);
    loading(t, &mut g, lane);
    blows(t, &mut g, lane);
    players_own(t, &mut g, lane);
    zombies(t, &mut g, lane);
    player_hurt(t, &mut g, lane);
}
