// The foes slice's checks: who lives where, what they see and hear, their attack and how to dodge it, walls and doors, the car, the
// dead. Three arguments run something else instead (modes):
//   golden   prints the senses and tables on seeded random cases, for tools/golden/survival-foes.mjs to compare with the JavaScript
//   falls    only the bodies a car or a shot leaves, and the zombies far away
//   stress   times Survival::step with many bodies falling, and with 120 zombies awake round a player in a town

use std::time::Instant;

use fang::host::{BUTTON_LEFT, KEY_C, KEY_RESTART, KEY_THRUST, KEY_UP, KEY_Z};
use fang::math::{atan2, cos, sin, Quat, Vec3};
use fang::rng::Rng;
use survival::door::{self, Bash};
use survival::foe;
use survival::needs::Needs;
use survival::night;
use survival::senses::{self, Brain, Mind};
use worldgen::houseplan::HousePlan;
use worldgen::island;
use worldgen::roads::{town_at, HAMLET, OMT_F, TOWN, VILLAGE};
use worldgen::terrain::Ctx;
use worldlib::character::SWIM_IN;
use worldlib::farforest::{in_town, towns_near};
use worldlib::flats;
use worldlib::game::Game;
use worldlib::housewalk::{make_plan, to_local, to_world, HouseWalk};
use worldlib::town::{openable_lots, HouseSpec};
use worldlib::obstacle::KIND_BOX;
use worldlib::survive::EventKind;
use worldlib::survive_foes::{Body, Move, Zombie, INDOORS, INDOORS_WAITING};
use worldlib::zombie_pose;

use crate::harness::{frame, input, new_game, report, seen, set_all_doors, survival, survival_mut, Check, DT};

// ---- helpers --------------------------------------------------------------------------------------------------------------

pub fn flat(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    ((bx - ax) * (bx - ax) + (by - ay) * (by - ay)).sqrt()
}

// The yaw that looks along (dx, dy).
fn yaw_to(dx: f64, dy: f64) -> f32 {
    atan2(-(dx as f32), -(dy as f32))
}

pub fn find(g: &Game, id: u32) -> Option<Zombie> {
    let s = survival(g);
    for i in 0..s.foes.list.len() {
        if s.foes.list[i].id == id {
            return Some(s.foes.list[i]);
        }
    }
    None
}

fn get(g: &Game, id: u32) -> Zombie {
    match find(g, id) {
        Some(z) => z,
        None => {
            println!("FAIL  a zombie went missing");
            std::process::exit(1);
        }
    }
}

pub fn spawn(g: &mut Game, x: f64, y: f64, yaw: f32, mind: Mind, pack: bool) -> u32 {
    let z = g.world.footing(x, y);
    survival_mut(g).foes.spawn(foe::WALKER, x, y, z, yaw, mind, pack)
}

fn idle(g: &mut Game, frames: u32) {
    for _f in 0..frames {
        frame(g, &input(0, 0));
    }
}

// A direction from the player in which `len` units are flat open ground: nothing in the way of sight or of a walker.
fn lane(g: &mut Game, len: f64) -> (f64, f64) {
    wide_lane(g, len, 25.0)
}

// The same with nothing within `side` of it.
fn wide_lane(g: &mut Game, len: f64, side: f64) -> (f64, f64) {
    let mut scratch = Vec::new();
    let (px, py, pz) = (g.ch.x, g.ch.y, g.ch.z);
    for k in 0..64 {
        let a = 6.283185 * (k as f32) / 64.0;
        let ux = cos(a) as f64;
        let uy = sin(a) as f64;
        let mut free = true;
        let mut d = 20.0;
        while d <= len && free {
            let (x0, y0) = (px + ux * d, py + uy * d);
            let (mut x, mut y) = (x0, y0);
            let ground = g.world.footing(x, y);
            g.world.collide_circle(&mut x, &mut y, side, ground, &mut scratch);
            if x != x0 || y != y0 || (ground - pz).abs() > 20.0 || g.world.sight_blocked([px, py, pz + 42.0], [x0, y0, ground + 42.0], &mut scratch).is_some() {
                free = false;
            }
            d += 20.0;
        }
        if free {
            return (ux, uy);
        }
    }
    println!("FAIL  no open lane of {} from the player", len);
    std::process::exit(1);
}

// A game with nobody in it yet, the player standing at the start.
fn quiet() -> Game {
    let mut g = new_game();
    idle(&mut g, 240);
    survival_mut(&mut g).foes.list.clear();
    g
}

// Ten walkers that hunt the player, in front (what a life began with in wave 0: other slices' checks use it too).
pub fn hunters(g: &mut Game) {
    let (x, y, yaw) = (g.ch.x, g.ch.y, g.ch.yaw);
    if let Some(s) = g.survival.as_mut() {
        s.foes_hunters(&g.world, x, y, yaw, 10);
    }
}

// ---- the checks -------------------------------------------------------------------------------------------------------------

// The wiring: they come, they bite, the player dies, Enter starts again.
fn check_life(c: &mut Check) {
    let mut g = new_game();
    let (sx, sy) = (g.ch.x, g.ch.y);
    c.line(survival(&g).foes.alive() == 0 && survival(&g).needs.health >= 100.0, "a life starts with full health and nobody at hand");
    idle(&mut g, 240);
    let mut near = 0;
    for i in 0..survival(&g).foes.list.len() {
        let z = survival(&g).foes.list[i];
        if flat(z.home_x, z.home_y, sx, sy) < foe::START_CLEAR {
            near += 1;
        }
    }
    let n = survival(&g).foes.alive();
    println!("      residents round the start: {} in the world, {} waiting", survival(&g).foes.awake(), survival(&g).foes.stored);
    c.line(n > 10 && near == 0, "the residents move in, none within 600 of the start");
    hunters(&mut g);
    report(&g);
    let seed = g.world.seed_idx;
    let mut attacks = 0;
    let mut bites = 0;
    let mut first = -1;
    let mut died = 0;
    for f in 0..3600 {
        // Enter does nothing while alive
        let i = if f == 30 { input(KEY_RESTART, 0) } else { input(0, 0) };
        frame(&mut g, &i);
        attacks += seen(&g, EventKind::Attack);
        bites += seen(&g, EventKind::Hurt);
        died += seen(&g, EventKind::PlayerDied);
        if first < 0 && survival(&g).needs.health < 100.0 {
            first = f;
            report(&g);
        }
        if survival(&g).dead {
            break;
        }
    }
    c.line(g.world.seed_idx == seed, "Enter while alive changes nothing");
    c.line(attacks > 0 && bites > 0 && first > 30, "they walk over and their bites lower health");
    c.line(survival(&g).dead && died == 1, "standing still, the player dies");
    report(&g);
    let (x, y) = (g.ch.x, g.ch.y);
    for _f in 0..60 {
        frame(&mut g, &input(KEY_UP, 0));
    }
    c.line((g.ch.x - x).abs() + (g.ch.y - y).abs() < 1.0, "the dead do not walk");
    frame(&mut g, &input(KEY_RESTART, 0));
    idle(&mut g, 1);
    let s = survival(&g);
    c.line(!s.dead && s.needs.health >= 100.0 && s.kills == 0 && g.world.seed_idx == seed, "Enter after death starts again, in the same world");
    report(&g);
}

fn check_senses(c: &mut Check) {
    let mut g = quiet();
    let (ux, uy) = lane(&mut g, 460.0);
    let (px, py) = (g.ch.x, g.ch.y);
    // its back to the player
    let id = spawn(&mut g, px + ux * 200.0, py + uy * 200.0, yaw_to(ux, uy), Mind::Idle, false);
    survival_mut(&mut g).foes.list[0].timer = 100.0; // or it may turn round on its own while we wait, by its number
    let mut noticed = 0;
    for _f in 0..150 {
        frame(&mut g, &input(0, 0));
        noticed += seen(&g, EventKind::Noticed);
    }
    let z = get(&g, id);
    c.line(noticed == 0 && !z.sees && z.mind != Mind::Chase, "a player behind its back is not noticed");
    // facing the player
    survival_mut(&mut g).foes.list.clear();
    let id = spawn(&mut g, px + ux * 300.0, py + uy * 300.0, yaw_to(-ux, -uy), Mind::Idle, false);
    for _f in 0..60 {
        frame(&mut g, &input(0, 0));
    }
    let z = get(&g, id);
    c.line(z.mind == Mind::Chase && flat(z.x, z.y, px, py) < 260.0, "a player in front of it is seen and chased");
    // sneaking: seen only from half as far
    let mut g = quiet();
    let id = spawn(&mut g, px + ux * 300.0, py + uy * 300.0, yaw_to(-ux, -uy), Mind::Idle, false);
    survival_mut(&mut g).foes.list[0].timer = 100.0;
    frame(&mut g, &input(KEY_C, 0));
    survival_mut(&mut g).foes.list[0].sees = false;
    survival_mut(&mut g).foes.list[0].mind = Mind::Idle;
    idle(&mut g, 90);
    let z = get(&g, id);
    let hidden = survival(&g).sneaking && !z.sees && z.mind == Mind::Idle;
    frame(&mut g, &input(KEY_C, 0));
    idle(&mut g, 60);
    c.line(hidden && get(&g, id).mind == Mind::Chase, "crouched at 300 it does not see the player, upright it does");
    // footsteps behind its back
    for sneak in [true, false] {
        let mut g = quiet();
        if sneak {
            frame(&mut g, &input(KEY_C, 0));
        }
        g.boom.yaw = yaw_to(-ux, -uy);
        let id = spawn(&mut g, px + ux * 90.0, py + uy * 90.0, yaw_to(ux, uy), Mind::Idle, false);
        survival_mut(&mut g).foes.list[0].timer = 100.0;
        for _f in 0..30 {
            frame(&mut g, &input(KEY_UP, 0));
        }
        let z = get(&g, id);
        if sneak {
            c.line(z.mind == Mind::Idle && !z.sees, "sneaking away behind its back goes unheard");
        } else {
            c.line(z.mind == Mind::Investigate || z.mind == Mind::Chase || z.mind == Mind::Hunt, "walking away behind its back is heard");
        }
    }
    // darkness
    c.line(senses::sight_range(false, night::sight_scale(23.0)) < 240.0 && senses::sight_range(false, 1.0) == 420.0, "at night it sees 55 percent as far");
}

// A noise round the corner of a house carries 65 percent as far.
fn check_noise_wall(c: &mut Check) {
    let mut g = quiet();
    let mut done = false;
    let mut muffled = false;
    let mut open = false;
    for i in 0..g.world.slots.len() {
        if done || !g.world.slots[i].live {
            continue;
        }
        for k in 0..g.world.slots[i].obs.len() {
            let o = g.world.slots[i].obs[k];
            if done || o.kind != KIND_BOX || !o.house || flat(o.x, o.y, g.ch.x, g.ch.y) < 700.0 {
                continue;
            }
            // by one corner: a point beside each of the two faces, and one more on the first face's side
            let at = |a: f64, b: f64| (o.x + a * o.ux - b * o.uy, o.y + a * o.uy + b * o.ux);
            let p = at(o.hu - 40.0, o.hv + 16.0);
            let q = at(o.hu + 16.0, o.hv - 40.0);
            let free = at(o.hu - 40.0, o.hv + 16.0 + flat(p.0, p.1, q.0, q.1));
            let d = flat(p.0, p.1, q.0, q.1);
            let mut scratch = Vec::new();
            let z = g.world.footing(p.0, p.1) + 45.0;
            if g.world.sight_blocked([p.0, p.1, z], [q.0, q.1, z], &mut scratch).is_none() || g.world.sight_blocked([p.0, p.1, z], [free.0, free.1, z], &mut scratch).is_some() {
                continue;
            }
            done = true;
            let id = spawn(&mut g, p.0, p.1, yaw_to(-o.ux, -o.uy), Mind::Idle, false);
            survival_mut(&mut g).foes.list[0].timer = 100.0;
            let floor = g.world.footing(q.0, q.1);
            survival_mut(&mut g).foes.noise(q.0, q.1, floor, d * 1.2);
            idle(&mut g, 30);
            muffled = get(&g, id).mind == Mind::Idle;
            let floor = g.world.footing(free.0, free.1);
            survival_mut(&mut g).foes.noise(free.0, free.1, floor, d * 1.2);
            idle(&mut g, 30);
            let z = get(&g, id);
            open = z.mind == Mind::Investigate && flat(z.goal_x, z.goal_y, free.0, free.1) < 1.0;
        }
    }
    c.line(done && muffled && open, "the same noise is heard in the open and not through a house corner");
}

// The fight's and the loot's noises are made after foes_step: both wait for the next one, which answers them.
fn check_noise_order(c: &mut Check) {
    let mut g = quiet();
    let (ux, uy) = lane(&mut g, 460.0);
    let (px, py) = (g.ch.x, g.ch.y);
    // two that look away from the player, each within earshot of one noise only
    let near = spawn(&mut g, px + ux * 150.0, py + uy * 150.0, yaw_to(ux, uy), Mind::Idle, false);
    let far = spawn(&mut g, px + ux * 440.0, py + uy * 440.0, yaw_to(ux, uy), Mind::Idle, false);
    for i in 0..2 {
        survival_mut(&mut g).foes.list[i].timer = 100.0;
        survival_mut(&mut g).foes.list[i].look_t = 100.0;
    }
    let floor = g.ch.z;
    survival_mut(&mut g).foes.noise(px + ux * 190.0, py + uy * 190.0, floor, 60.0);
    survival_mut(&mut g).foes.noise(px + ux * 400.0, py + uy * 400.0, floor, 60.0);
    frame(&mut g, &input(0, 0));
    let a = get(&g, near);
    let b = get(&g, far);
    let both = a.mind == Mind::Investigate && b.mind == Mind::Investigate && flat(a.goal_x, a.goal_y, px + ux * 190.0, py + uy * 190.0) < 1.0 && flat(b.goal_x, b.goal_y, px + ux * 400.0, py + uy * 400.0) < 1.0;
    c.line(both && survival(&g).foes.noises.len() == 0, "two noises made after a step are both heard in the next, then gone");
}

// Dawn takes the pack's knowledge of where the player is (night.rs sets pack and mind).
fn check_dawn(c: &mut Check) {
    let mut g = quiet();
    let (ux, uy) = lane(&mut g, 460.0);
    let (px, py) = (g.ch.x, g.ch.y);
    let id = spawn(&mut g, px + ux * 450.0, py + uy * 450.0, yaw_to(ux, uy), Mind::Hunt, true);
    idle(&mut g, 2);
    let hunting = get(&g, id).mind == Mind::Hunt;
    survival_mut(&mut g).foes.list[0].pack = false;
    survival_mut(&mut g).foes.list[0].mind = Mind::Idle;
    survival_mut(&mut g).foes.list[0].timer = 100.0;
    let yaw = yaw_to(ux, uy);
    survival_mut(&mut g).foes.list[0].yaw = yaw;
    idle(&mut g, 60);
    let dropped = get(&g, id).mind == Mind::Idle;
    if let Some(s) = g.survival.as_mut() {
        s.hurt_zombie(&g.world, 0, 0.1, false, px, py, 0.0, 0.0);
    }
    let z = get(&g, id);
    idle(&mut g, 2);
    c.line(hunting && dropped && z.mind == Mind::Hunt && get(&g, id).hunt <= senses::HUNT_MEMORY, "after dawn one of the pack stands, and hunts only as long as any other");
}

// The wind-up and lunge go where the player stood when they began.
fn check_lunge(c: &mut Check) {
    let mut dodged = false;
    let mut bitten = false;
    for dodge in [false, true] {
        let mut g = quiet();
        let (ux, uy) = lane(&mut g, 200.0);
        let (px, py) = (g.ch.x, g.ch.y);
        spawn(&mut g, px + ux * 80.0, py + uy * 80.0, yaw_to(-ux, -uy), Mind::Idle, false);
        // the camera looks across the line of attack
        g.boom.yaw = yaw_to(-uy, ux);
        let mut began = -1;
        let mut hurt = 0;
        let mut attacks = 0;
        for f in 0..180 {
            let keys = if dodge && began >= 0 { KEY_UP | KEY_THRUST } else { 0 };
            frame(&mut g, &input(keys, 0));
            attacks += seen(&g, EventKind::Attack);
            hurt += seen(&g, EventKind::Hurt);
            if began < 0 && attacks > 0 {
                began = f;
            }
            if began >= 0 && f > began + 50 {
                break;
            }
        }
        if dodge {
            dodged = attacks == 1 && hurt == 0;
        } else {
            bitten = attacks == 1 && hurt == 1;
        }
    }
    c.line(bitten, "standing still, the lunge bites");
    c.line(dodged, "a step aside during the wind-up and it misses");
    // nothing through a wall: the two bodies within reach across a house's corner
    let mut g = quiet();
    let mut done = false;
    let mut spared = false;
    for i in 0..g.world.slots.len() {
        if done || !g.world.slots[i].live {
            continue;
        }
        for k in 0..g.world.slots[i].obs.len() {
            let o = g.world.slots[i].obs[k];
            if done || o.kind != KIND_BOX || !o.house || flat(o.x, o.y, g.ch.x, g.ch.y) > 1500.0 {
                continue;
            }
            done = true;
            let at = |a: f64, b: f64| (o.x + a * o.ux - b * o.uy, o.y + a * o.uy + b * o.ux);
            let p = at(o.hu - 16.0, o.hv + 8.0);
            let q = at(o.hu + 8.0, o.hv - 16.0);
            g.ch.x = q.0;
            g.ch.y = q.1;
            g.ch.z = g.world.footing(q.0, q.1);
            survival_mut(&mut g).foes.list.clear();
            spawn(&mut g, p.0, p.1, yaw_to(q.0 - p.0, q.1 - p.1), Mind::Hunt, false);
            let mut attacks = 0;
            for _f in 0..10 {
                frame(&mut g, &input(0, 0));
                attacks += seen(&g, EventKind::Attack);
            }
            spared = attacks == 0 && flat(p.0, p.1, q.0, q.1) < foe::PLAYER_RADIUS + foe::def(foe::WALKER).radius;
        }
    }
    c.line(done && spared, "within reach but with a wall between, no attack begins");
}

// A free spot on the ground floor of a house.
fn spot(h: &HouseWalk) -> Option<(f64, f64)> {
    let mut rng = Rng::new(11);
    for _n in 0..100 {
        let a = h.a0 + 30.0 + (rng.next_f32() as f64) * (h.a1 - h.a0 - 60.0);
        let f = h.f0 + 30.0 + (rng.next_f32() as f64) * (h.f1 - h.f0 - 60.0);
        let (mut x, mut y) = to_world(&h.spec, a, f);
        if !h.push(&mut x, &mut y, 16.0, h.floor_z(0)) {
            return Some((x, y));
        }
    }
    None
}

// Zombies that hunt somebody inside walk round the house and in by a door: straight in where they stand open, and where all are shut
// (`shut`) by beating down those on the way.
fn check_doors(c: &mut Check, shut: bool) {
    let mut g = quiet();
    let start = (g.ch.x, g.ch.y);
    let places = [(0.0, 0.0), (1500.0, 800.0), (-1600.0, 1200.0), (900.0, -1900.0), (-2200.0, -1500.0), (3200.0, 100.0)];
    let mut tried = 0;
    let mut got_in = 0;
    let mut done: Vec<(f64, f64)> = Vec::new();
    for place in places {
        if tried >= 12 {
            break;
        }
        g.teleport(start.0 + place.0, start.1 + place.1, 0.0);
        idle(&mut g, 900);
        let home = (g.ch.x, g.ch.y, g.ch.z);
        // the lots of some open houses round here
        let mut houses: Vec<(f64, f64)> = Vec::new();
        for i in 0..g.world.slots.len() {
            let chunk = &g.world.slots[i];
            if !chunk.live {
                continue;
            }
            for k in 0..chunk.open.len() {
                let h = &chunk.open[k];
                let mut new = true;
                for n in 0..done.len() {
                    if done[n].0 == h.spec.lcx && done[n].1 == h.spec.lcy {
                        new = false;
                    }
                }
                if new && houses.len() < 4 && flat(h.cx, h.cy, home.0, home.1) < 2200.0 {
                    houses.push((h.spec.lcx, h.spec.lcy));
                    done.push((h.spec.lcx, h.spec.lcy));
                }
            }
        }
        for n in 0..houses.len() {
            let mut at: Option<(f64, f64, f64, f64, f64)> = None;
            for i in 0..g.world.slots.len() {
                let chunk = &g.world.slots[i];
                for k in 0..chunk.open.len() {
                    let h = &chunk.open[k];
                    if h.spec.lcx == houses[n].0 && h.spec.lcy == houses[n].1 {
                        if let Some((x, y)) = spot(h) {
                            // behind the house, across it from the front door
                            let (bx, by) = to_world(&h.spec, (h.a0 + h.a1) * 0.5 + 60.0, h.f0 - 140.0);
                            at = Some((x, y, h.floor_z(0), bx, by));
                        }
                    }
                }
            }
            let (x, y, floor, bx, by) = match at {
                Some(a) => a,
                None => continue,
            };
            let (mut fx, mut fy) = (bx, by);
            let mut scratch = Vec::new();
            let ground = g.world.footing(bx, by);
            g.world.collide_circle(&mut fx, &mut fy, 20.0, ground, &mut scratch);
            tried += 1;
            if !shut {
                set_all_doors(&mut g, true);
            }
            survival_mut(&mut g).foes.list.clear();
            g.ch.x = x;
            g.ch.y = y;
            g.ch.z = floor;
            let id = spawn(&mut g, fx, fy, 0.0, Mind::Hunt, true);
            let mut arrived = false;
            for _t in 0..(if shut { 4800 } else { 1800 }) {
                frame(&mut g, &input(0, 0));
                survival_mut(&mut g).needs = Needs::new();
                survival_mut(&mut g).dead = false;
                let z = get(&g, id);
                if g.world.indoors(z.x, z.y, z.z + 30.0) && flat(z.x, z.y, x, y) < 80.0 {
                    arrived = true;
                    break;
                }
            }
            if arrived {
                got_in += 1;
            } else {
                let z = get(&g, id);
                println!("      not in: lot {:.0} {:.0}, player {:.0} {:.0}, zombie {:.0} {:.0} {:.0}", houses[n].0, houses[n].1, x, y, z.x, z.y, z.z);
                report_place(&g, z.x, z.y, z.z);
                report_place(&g, x, y, floor);
            }
            g.ch.x = home.0;
            g.ch.y = home.1;
            g.ch.z = home.2;
            idle(&mut g, 2);
        }
    }
    println!("      hunted into the house{}: {} of {}", if shut { " through shut doors" } else { "" }, got_in, tried);
    c.line(tried >= 8 && got_in * 4 >= tried * 3, if shut { "with every door shut it beats down those on its way" } else { "a hunter comes round the house and in by a door" });
}

// Residents who live in a house stand in it once it has its rooms.
fn check_indoors(c: &mut Check) {
    let mut g = new_game();
    idle(&mut g, 1200);
    let mut inside = 0;
    let mut in_a_house = 0;
    let mut waiting = 0;
    let s = survival(&g);
    for i in 0..s.foes.list.len() {
        let z = s.foes.list[i];
        if z.resident && z.inside == INDOORS {
            inside += 1;
            if g.world.indoors(z.x, z.y, z.z + 30.0) {
                in_a_house += 1;
            }
        }
    }
    let mut all: Vec<Zombie> = Vec::new();
    s.foes.waiting(&mut all);
    for i in 0..all.len() {
        if all[i].inside == INDOORS_WAITING && flat(all[i].x, all[i].y, g.ch.x, g.ch.y) < 1000.0 {
            waiting += 1;
        }
    }
    println!("      indoor residents: {} placed in rooms, {} of them indoors, {} near ones still waiting", inside, in_a_house, waiting);
    c.line(inside >= 3 && in_a_house == inside, "residents of houses are in their rooms");
}

// Many hunters in a town: nobody ends up inside a closed house or in a wall of an open one.
fn check_walls(c: &mut Check) {
    let mut g = quiet();
    let mut rng = Rng::new(5);
    let (px, py) = (g.ch.x, g.ch.y);
    let mut n = 0;
    while n < 60 {
        let a = rng.next_f32() * 6.283185;
        let d = 300.0 + 900.0 * (rng.next_f32() as f64);
        let x = px + (cos(a) as f64) * d;
        let y = py + (sin(a) as f64) * d;
        if near_house(&g, x, y, 25.0) || !g.world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
            continue;
        }
        spawn(&mut g, x, y, 0.0, Mind::Hunt, true);
        n += 1;
    }
    let mut inside = 0;
    for f in 0..1200 {
        frame(&mut g, &input(0, 0));
        survival_mut(&mut g).needs = Needs::new();
        if f % 60 == 0 {
            for i in 0..survival(&g).foes.list.len() {
                let z = survival(&g).foes.list[i];
                if !z.in_window() && (inside_closed(&g, z.x, z.y, -4.0) || in_a_wall(&g, z.x, z.y, z.z)) {
                    inside += 1;
                }
            }
        }
    }
    let mut arrived = 0;
    for i in 0..survival(&g).foes.list.len() {
        let z = survival(&g).foes.list[i];
        if z.pack && flat(z.x, z.y, px, py) < 200.0 {
            arrived += 1;
        }
    }
    println!("      of 60 hunters {} got within 200 in 20 s", arrived);
    c.line(inside == 0, "none walks through a wall");
    c.line(arrived >= 30, "most find their way past houses, trees and each other");
}

// Is the point in a wall of an open house, and in none of its doorways?
pub fn in_a_wall(g: &Game, x: f64, y: f64, z: f64) -> bool {
    for i in 0..g.world.slots.len() {
        let chunk = &g.world.slots[i];
        for k in 0..chunk.open.len() {
            let h = &chunk.open[k];
            if !chunk.live || !h.indoors(x, y, z + 20.0) {
                continue;
            }
            let mut floor = 0;
            while floor + 1 < h.storeys && z > h.floor_z(floor + 1) - 20.0 {
                floor += 1;
            }
            let (a, f) = to_local(&h.spec, x, y);
            let mut way = false;
            for n in 0..h.cuts.len() {
                way = way || (h.cuts[n].door && h.cuts[n].floor == floor && h.cuts[n].covers(a, f));
            }
            if !way && h.wall_at(floor, a, f) {
                return true;
            }
        }
    }
    false
}

fn inside_closed(g: &Game, x: f64, y: f64, m: f64) -> bool {
    in_house(g, x, y, m, true)
}

fn near_house(g: &Game, x: f64, y: f64, m: f64) -> bool {
    in_house(g, x, y, m, false)
}

// Is the point in the footprint of a house (`closed`: of one that is not open), `m` wider than it is?
fn in_house(g: &Game, x: f64, y: f64, m: f64, closed: bool) -> bool {
    for i in 0..g.world.slots.len() {
        let chunk = &g.world.slots[i];
        if !chunk.live {
            continue;
        }
        for k in 0..chunk.obs.len() {
            let o = chunk.obs[k];
            if o.kind == KIND_BOX && o.house && !(closed && g.world.opened(&o)) {
                let dx = x - o.x;
                let dy = y - o.y;
                if (dx * o.ux + dy * o.uy).abs() < o.hu + m && (-dx * o.uy + dy * o.ux).abs() < o.hv + m {
                    return true;
                }
            }
        }
    }
    false
}

// ---- population -------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Who {
    id: u32,
    kind: u8,
    x: f64,
    y: f64,
}

// The residents of the nine chunks round (x, y), by number: who they are and where they were first put.
fn residents(g: &Game, x: f64, y: f64) -> Vec<Who> {
    let s = survival(g);
    let mut all: Vec<Zombie> = Vec::new();
    s.foes.waiting(&mut all);
    for i in 0..s.foes.list.len() {
        if s.foes.list[i].alive() {
            all.push(s.foes.list[i]);
        }
    }
    let cx = (x / 1000.0).floor() as i32;
    let cy = (y / 1000.0).floor() as i32;
    let mut out: Vec<Who> = Vec::new();
    for i in 0..all.len() {
        let z = all[i];
        let zx = ((z.home_x / 1000.0).floor() as i32 - cx).abs();
        let zy = ((z.home_y / 1000.0).floor() as i32 - cy).abs();
        if z.resident && zx <= 1 && zy <= 1 {
            let mut k = 0;
            while k < out.len() && out[k].id < z.id {
                k += 1;
            }
            out.insert(k, Who { id: z.id, kind: z.kind, x: z.home_x, y: z.home_y });
        }
    }
    out
}

fn same(a: &Vec<Who>, b: &Vec<Who>) -> bool {
    if a.len() != b.len() {
        return false;
    }
    for i in 0..a.len() {
        if a[i].id != b[i].id || a[i].kind != b[i].kind || (a[i].x - b[i].x).abs() > 0.001 || (a[i].y - b[i].y).abs() > 0.001 {
            return false;
        }
    }
    true
}

// Frames with the camera turning, watching that nobody appears before its eyes. Answers how many did.
fn look_round(g: &mut Game, frames: u32) -> u32 {
    let mut shown = 0;
    let mut scratch = Vec::new();
    let mut before: Vec<u32> = Vec::new();
    for f in 0..frames {
        before.clear();
        for i in 0..survival(g).foes.list.len() {
            before.push(survival(g).foes.list[i].id);
        }
        let mut i = input(0, 0);
        i.dx = if f > frames / 2 { 8 } else { 0 };
        frame(g, &i);
        for k in 0..survival(g).foes.list.len() {
            let z = survival(g).foes.list[k];
            let mut new = true;
            for n in 0..before.len() {
                if before[n] == z.id {
                    new = false;
                }
            }
            if !new || !z.resident {
                continue;
            }
            let d = flat(z.x, z.y, g.ch.x, g.ch.y);
            let lx = -(sin(g.cam.yaw) as f64);
            let ly = -(cos(g.cam.yaw) as f64);
            let vx = z.x - g.cam.x;
            let vy = z.y - g.cam.y;
            let ahead = vx * lx + vy * ly > 0.55 * (vx * vx + vy * vy).sqrt();
            if d < 280.0 || (d < 1850.0 && ahead && g.world.sight_blocked([g.cam.x, g.cam.y, g.cam.alt], [z.x, z.y, z.z + 40.0], &mut scratch).is_none()) {
                shown += 1;
            }
        }
    }
    shown
}

// No two, in the world or waiting, carry one number.
fn distinct(g: &Game) -> bool {
    let s = survival(g);
    let mut all: Vec<Zombie> = Vec::new();
    s.foes.waiting(&mut all);
    for i in 0..s.foes.list.len() {
        all.push(s.foes.list[i]);
    }
    for i in 0..all.len() {
        for k in (i + 1)..all.len() {
            if all[i].id == all[k].id {
                return false;
            }
        }
    }
    true
}

fn check_population(c: &mut Check) {
    // two ways to the same place
    let mut first: Vec<Who> = Vec::new();
    let mut shown = 0;
    let mut same_way = false;
    let mut game = new_game();
    let (sx, sy) = (game.ch.x, game.ch.y);
    let (px, py) = (sx + 6500.0, sy + 500.0);
    for round in 0..2 {
        let mut g = new_game();
        idle(&mut g, 240);
        if round == 1 {
            g.teleport(sx - 5000.0, sy - 7000.0, 1.0);
            shown += look_round(&mut g, 300);
        }
        g.teleport(px, py, 0.0);
        shown += look_round(&mut g, 700);
        let there = residents(&g, px, py);
        if round == 0 {
            first = there;
            game = g;
        } else {
            same_way = same(&first, &there);
            println!("      residents round one place: {} on one walk, {} on the other", first.len(), there.len());
        }
    }
    c.line(first.len() > 3 && same_way, "the same seed puts the same residents there, whichever way the player came");
    // again in the built-up country by the start, come to from two sides
    let mut near: Vec<Who> = Vec::new();
    let mut alike = false;
    for round in 0..2 {
        let mut g = new_game();
        idle(&mut g, 240);
        let from = if round == 0 { (8000.0, 2000.0) } else { (-3000.0, -8000.0) };
        g.teleport(sx + from.0, sy + from.1, 0.0);
        look_round(&mut g, 300);
        g.teleport(sx + 1500.0, sy + 900.0, 0.0);
        look_round(&mut g, 700);
        let there = residents(&g, sx + 1500.0, sy + 900.0);
        if round == 0 {
            near = there;
        } else {
            alike = same(&near, &there);
            println!("      residents by the start: {} on one walk, {} on the other", near.len(), there.len());
        }
    }
    c.line(near.len() > 10 && alike, "and the same in the town by the start");
    c.line(shown == 0, "none appears in front of the camera or at the player's side");
    // the dead stay dead
    let mut killed: Vec<u32> = Vec::new();
    let mut n = 0;
    while n < survival(&game).foes.list.len() {
        let z = survival(&game).foes.list[n];
        if z.alive() && z.resident && flat(z.x, z.y, px, py) < 1500.0 {
            if let Some(s) = game.survival.as_mut() {
                s.hurt_zombie(&game.world, n, 100.0, false, z.x, z.y, 0.0, 0.0);
            }
            killed.push(z.id);
        }
        n += 1;
    }
    let mut bodies: Vec<Body> = Vec::new();
    survival(&game).foes.bodies(&mut bodies);
    let lie = bodies.len();
    game.teleport(px + 20000.0, py, 0.0);
    idle(&mut game, 600);
    let mut left = 0;
    for i in 0..survival(&game).foes.list.len() {
        let z = survival(&game).foes.list[i];
        if z.alive() && flat(z.x, z.y, px, py) < 3000.0 {
            left += 1;
        }
    }
    c.line(left == 0, "far off, the living are put away");
    game.teleport(px, py, 0.0);
    look_round(&mut game, 700);
    let back = residents(&game, px, py);
    let mut risen = 0;
    for i in 0..back.len() {
        for k in 0..killed.len() {
            if back[i].id == killed[k] {
                risen += 1;
            }
        }
    }
    println!("      killed {}, lying {}, back {} of {} residents", killed.len(), lie, back.len(), first.len());
    c.line(killed.len() > 0 && lie == killed.len() && risen == 0 && back.len() < first.len(), "the killed stay dead after leaving and coming back");
    c.line(distinct(&game), "no number is used twice, after putting away and bringing back");
    // at most 60 bodies
    for _i in 0..80 {
        let id = spawn(&mut game, px + 100.0, py, 0.0, Mind::Idle, false);
        let n = survival(&game).foes.list.len() - 1;
        if let Some(s) = game.survival.as_mut() {
            if s.foes.list[n].id == id {
                s.hurt_zombie(&game.world, n, 100.0, false, px, py, 0.0, 0.0);
            }
        }
    }
    idle(&mut game, 2);
    survival(&game).foes.bodies(&mut bodies);
    let most = bodies.len();
    let mut timed = true;
    for i in 0..bodies.len() {
        if bodies[i].left <= 0.0 || bodies[i].left > foe::BODY_STAYS {
            timed = false;
        }
    }
    c.line(most == foe::BODIES_CAP && timed, "at most 60 bodies lie, each with its time left");
}

// How many are up round somebody who has just come to (x, y); None if one cannot stand there.
fn met_at(g: &mut Game, x: f64, y: f64) -> Option<usize> {
    if !g.teleport(x, y, 0.0) {
        return None;
    }
    for _f in 0..200 {
        frame(g, &input(0, 0));
        survival_mut(g).needs = Needs::new();
        survival_mut(g).dead = false;
    }
    Some(survival(g).foes.list.iter().filter(|z| z.alive() && z.resident).count())
}

// The dead live in the settlements, more to a street the larger the place, and next to nobody in the wild (foe.rs, "who lives where").
fn check_ecology(c: &mut Check) {
    let mut g = new_game();
    idle(&mut g, 240);
    let seed = g.world.seed.clone();
    let mut mean = [0.0f64; 4]; // the wild, hamlets, villages, towns
    for (k, class) in [(1, HAMLET), (2, VILLAGE), (3, TOWN)] {
        let (mut n, mut sum) = (0, 0);
        for i in 0..81 {
            let t = town_at(&seed, i % 9 - 4, i / 9 - 4);
            if n < 4 && t.ok && t.class == class && (t.tx != 0 || t.ty != 0) {
                if let Some(met) = met_at(&mut g, t.cx as f64 * OMT_F, t.cy as f64 * OMT_F) {
                    n += 1;
                    sum += met;
                }
            }
        }
        mean[k] = sum as f64 / (n as f64).max(1.0);
    }
    let (mut n, mut sum) = (0, 0);
    let mut near = Vec::new();
    for i in 0..60 {
        let (a, r) = (i as f32 * 2.4, 12000.0 + 2500.0 * i as f64);
        let (x, y) = (cos(a) as f64 * r, sin(a) as f64 * r);
        towns_near(&seed, x, y, x, y, &mut near);
        let wild = !in_town(&near, true, x, y, 5000.0) && g.world.airfield_near(x, y).map_or(true, |f| flat(f.cx, f.cy, x, y) > 9000.0);
        if n < 12 && wild {
            if let Some(met) = met_at(&mut g, x, y) {
                n += 1;
                sum += met;
            }
        }
    }
    mean[0] = sum as f64 / (n as f64).max(1.0);
    println!("      zombies up round a player: {:.1} in the wild ({} places), {:.1} in a hamlet, {:.1} in a village, {:.1} in a town", mean[0], n, mean[1], mean[2], mean[3]);
    c.line(n >= 8 && mean[0] < 1.0, "next to nobody lives in the wild");
    c.line(mean[1] > 1.0 && mean[2] > 1.5 * mean[1] && mean[3] > 1.5 * mean[2] && mean[3] > 40.0, "the larger the settlement, the more to a street");
}

// ---- the car ----------------------------------------------------------------------------------------------------------------

// The player drives at a zombie: answers its state after, the kills, whether it was touched, and the speed the car kept.
fn run_over(speed: f64) -> (Zombie, u32, bool, f64) {
    let mut g = quiet();
    let (ux, uy) = lane(&mut g, 600.0);
    let (px, py) = (g.ch.x, g.ch.y);
    let id = spawn(&mut g, px + ux * 400.0, py + uy * 400.0, yaw_to(ux, uy), Mind::Idle, false);
    survival_mut(&mut g).foes.list[0].timer = 100.0;
    let angle = atan2(uy as f32, ux as f32) as f64;
    if let Some(cars) = g.cars.as_mut() {
        cars.put_driven(&g.world, px + ux * 100.0, py + uy * 100.0, angle, 0, 0);
    }
    let mut hit = false;
    for _f in 0..400 {
        if let Some(cars) = g.cars.as_mut() {
            if let Some(d) = cars.driven.as_mut() {
                d.state.speed = speed;
            }
        }
        frame(&mut g, &input(0, 0));
        if seen(&g, EventKind::Hit) > 0 {
            hit = true;
            break;
        }
        let z = get(&g, id);
        if flat(z.x, z.y, g.ch.x, g.ch.y) < 60.0 {
            break;
        }
    }
    let kills = survival(&g).kills;
    let mut kept = 0.0;
    if let Some(cars) = g.cars.as_ref() {
        if let Some(d) = cars.driven.as_ref() {
            kept = d.state.speed / speed;
        }
    }
    (get(&g, id), kills, hit, kept)
}

fn check_car(c: &mut Check) {
    let (z, kills, hit, kept) = run_over(450.0);
    c.line(hit && !z.alive() && kills == 1, "a fast car kills and throws");
    c.line(kept < 0.91 && kept > 0.8, "and it is a little slower for it");
    let (z, kills, hit, _kept) = run_over(220.0);
    c.line(hit && z.alive() && z.knock > 2.0 && z.hp < 2.1 && kills == 0, "a slower one hurts and knocks down");
    let (z, _kills, hit, _kept) = run_over(70.0);
    c.line(!hit && z.alive() && z.hp > 2.0, "a crawling one does not");
    // out of the window: one ahead and one behind the car
    let mut fell = [0, 0];
    let mut spent = 0;
    let mut flashed = 0; // of these seen outside the window that the round left by
    for turn in 0..2 {
        let mut g = quiet();
        let (ux, uy) = lane(&mut g, 600.0);
        let (px, py) = (g.ch.x, g.ch.y);
        let way = if turn == 0 { 1.0 } else { -1.0 };
        if let Some(cars) = g.cars.as_mut() {
            cars.put_driven(&g.world, px + ux * 300.0, py + uy * 300.0, atan2((uy * way) as f32, (ux * way) as f32) as f64, 0, 0);
        }
        for _f in 0..60 {
            frame(&mut g, &input(0, 0));
        }
        spawn(&mut g, px + ux * 590.0, py + uy * 590.0, yaw_to(-ux, -uy), Mind::Idle, false);
        let s = survival_mut(&mut g);
        s.foes.list[0].timer = 100.0;
        s.bag.add(survival::item::PISTOL, 1);
        s.bag.add(survival::item::AMMO_9, 30);
        s.fight.loaded[survival::weapon::of_item(Some(survival::item::PISTOL)) as usize] = 12;
        for f in 0..300 {
            survival_mut(&mut g).needs.health = 90.0;
            frame(&mut g, &input(0, if f % 10 < 5 { BUTTON_LEFT } else { 0 }));
            fell[turn] += seen(&g, EventKind::ZombieDied);
            let shots = seen(&g, EventKind::Shot);
            spent += shots;
            let s = survival(&g);
            if let (true, Some(m), Some(t)) = (shots > 0, s.muzzle_flash(), s.fight.tracers.last()) {
                flashed += ((m.at[0] - t.ax).abs() < 0.01 && (m.at[1] - t.ay).abs() < 0.01) as usize;
            }
        }
    }
    println!("      shot out of the car: ahead {}, behind {}, {} rounds", fell[0], fell[1], spent);
    c.line(fell[0] == 1 && fell[1] == 0, "the gun fires out of the car at whoever is ahead");
    c.line(spent > 0 && flashed == spent as usize, "and each shot flashes where its streak starts");
}

// What a ride of the driven car over a zombie looks like, frame by frame: the zombie after it, the farthest it moved in one frame, the
// worst its body was out of joint and in the ground while it moved, how long until it lay still (0: it never did), how far it got, the
// farthest one of its bones moved in a frame, and whether it stood at the end.
struct Ride {
    z: Zombie,
    leap: f64,
    joint: f32,
    deep: f32,
    rest: f64,
    far: f64,
    jerk: f32,
    stood: bool,
}

fn ride(speed: f64, aside: f64, seconds: f64) -> Ride {
    let mut g = quiet();
    let (ux, uy) = wide_lane(&mut g, 880.0, 110.0); // the farthest go 850, and a parked car beside the way would spin them
    let (px, py) = (g.ch.x, g.ch.y);
    let (sx, sy) = (px + ux * 330.0 - uy * aside, py + uy * 330.0 + ux * aside);
    let id = spawn(&mut g, sx, sy, yaw_to(-ux, -uy), Mind::Idle, false);
    survival_mut(&mut g).foes.list[0].timer = 100.0;
    let angle = atan2(uy as f32, ux as f32) as f64;
    if let Some(cars) = g.cars.as_mut() {
        cars.put_driven(&g.world, px + ux * 100.0, py + uy * 100.0, angle, 0, 0);
    }
    let mut out = Ride { z: get(&g, id), leap: 0.0, joint: 0.0, deep: 0.0, rest: 0.0, far: 0.0, jerk: 0.0, stood: false };
    let mut was: Vec<[f64; 3]> = Vec::new();
    let mut hit = -1.0;
    let mut t = 0.0;
    while t < seconds {
        if let Some(cars) = g.cars.as_mut() {
            if let Some(d) = cars.driven.as_mut() {
                // it drives on for a moment after the hit, then brakes
                if hit < 0.0 {
                    d.state.speed = speed;
                } else if t > hit + 0.15 {
                    d.state.speed *= 0.95;
                }
            }
        }
        frame(&mut g, &input(0, 0));
        t += 1.0 / 60.0;
        if hit < 0.0 && seen(&g, EventKind::Hit) > 0 {
            hit = t;
        }
        let z = get(&g, id);
        out.leap = out.leap.max(flat(z.x, z.y, out.z.x, out.z.y));
        out.z = z;
        out.far = flat(z.x, z.y, sx, sy);
        // where its bones are drawn
        let mut now: Vec<[f64; 3]> = Vec::new();
        let s = survival(&g);
        for k in 0..s.foes.dolls.len() {
            let d = &s.foes.dolls[k];
            if d.id != id {
                continue;
            }
            for b in 0..d.bones.len() {
                let m = &d.bones[b].m;
                now.push([d.x + m[12] as f64, d.z + m[13] as f64, d.y + m[14] as f64]);
            }
            if d.awake {
                let (joint, deep) = d.faults(&g.world);
                out.joint = out.joint.max(joint);
                out.deep = out.deep.max(deep);
            } else if out.rest == 0.0 {
                out.rest = t - hit;
            }
        }
        if now.is_empty() && hit < 0.0 {
            let mut bones = Vec::new();
            g.onslaught.figure_bones(&s.foes.figure(&z), &mut bones);
            for b in 0..bones.len() {
                let m = &bones[b].m;
                now.push([z.x + m[12] as f64, z.z + m[13] as f64, z.y + m[14] as f64]);
            }
        }
        for b in 0..now.len().min(was.len()) {
            let d = [now[b][0] - was[b][0], now[b][1] - was[b][1], now[b][2] - was[b][2]];
            out.jerk = out.jerk.max((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() as f32);
        }
        was = now;
        out.stood = z.alive() && z.knock <= 0.0 && s.foes.dolls.is_empty();
    }
    println!("      at {} ({} aside): went {:.0}, at most {:.1} in a frame, a bone {:.1}, out of joint {:.3}, in the ground {:.1}, still after {:.1} s", speed, aside, out.far, out.leap, out.jerk, out.joint, out.deep, out.rest);
    out
}

// Bodies fly, fall and lie: no leaps, nothing torn, nothing in the ground.
fn check_ragdoll(c: &mut Check) {
    let speeds = [320.0, 450.0, 600.0];
    let mut smooth = true;
    let mut whole = true;
    let mut lies = true;
    let mut flies = true;
    let mut last = 0.0;
    for k in 0..speeds.len() {
        let mut far = 0.0; // (of the three: how one body tumbles is a matter of chance)
        for side in 0..3 {
            let r = ride(speeds[k], [0.0, 30.0, -50.0][side], 12.0);
            smooth = smooth && r.leap < 12.0 && r.jerk < 17.0; // 1000 units a second
            whole = whole && r.joint < 0.2 && r.deep < 1.0;
            lies = lies && !r.z.alive() && r.rest > 0.2 && r.rest < 9.5;
            flies = flies && r.far > 40.0;
            far += r.far / 3.0;
        }
        flies = flies && far > last;
        last = far;
    }
    c.line(smooth, "a body that a car hits moves from where it stood, without a leap");
    c.line(whole, "its bones hold together and stay out of the ground");
    c.line(flies, "the faster the car the farther it goes");
    c.line(lies, "and it comes to rest");
    let r = ride(200.0, 10.0, 9.0);
    c.line(r.z.alive() && r.stood && r.leap < 8.0 && r.jerk < 17.0, "one that lives through it gets up again where it lay");
    // a shot one goes down where it is
    let mut g = quiet();
    let (ux, uy) = lane(&mut g, 300.0);
    let (px, py) = (g.ch.x, g.ch.y);
    let id = spawn(&mut g, px + ux * 200.0, py + uy * 200.0, yaw_to(-ux, -uy), Mind::Idle, false);
    survival_mut(&mut g).foes.list[0].timer = 100.0;
    idle(&mut g, 2);
    let before = get(&g, id);
    if let Some(s) = g.survival.as_mut() {
        s.hurt_zombie(&g.world, 0, 100.0, true, px, py, 0.0, 9.0);
    }
    idle(&mut g, 420);
    let z = get(&g, id);
    let mut bodies: Vec<Body> = Vec::new();
    survival(&g).foes.bodies(&mut bodies);
    let far = flat(z.x, z.y, before.x, before.y);
    let mut low = false;
    let mut there = false;
    if survival(&g).foes.dolls.len() == 1 && bodies.len() == 1 {
        let d = &survival(&g).foes.dolls[0];
        low = d.z - z.z < 14.0 && !d.awake;
        there = flat(bodies[0].x, bodies[0].y, d.x, d.y) < 0.01;
    }
    println!("      shot: {:.0} from where it stood", far);
    c.line(far < 90.0 && low, "a shot one falls down there and lies on the ground");
    c.line(there, "and is searched where its body lies");
}

// Those far off are not statues: they stand about and stroll.
fn check_far(c: &mut Check) {
    let mut g = quiet();
    idle(&mut g, 600);
    let (px, py) = (g.ch.x, g.ch.y);
    let mut ids: Vec<u32> = Vec::new();
    let mut from: Vec<(f64, f64)> = Vec::new();
    for k in 0..96 {
        let a = 6.283185 * (k as f32) / 32.0;
        let off = 2200.0 + 300.0 * ((k / 32) as f64);
        let x = px + off * cos(a) as f64;
        let y = py + off * sin(a) as f64;
        if ids.len() < 12 && g.world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) && g.world.footing(x, y) > worldlib::chunk::WATER_Y + 5.0 {
            ids.push(spawn(&mut g, x, y, a, Mind::Idle, false));
        }
    }
    idle(&mut g, 5);
    for k in 0..ids.len() {
        let z = get(&g, ids[k]);
        from.push((z.x, z.y));
    }
    let mut alive = 0; // figures of which no second passed without another picture
    let mut same: Vec<u32> = Vec::new();
    let mut most: Vec<u32> = Vec::new();
    let mut looks: Vec<(u16, f32)> = Vec::new();
    for _k in 0..ids.len() {
        same.push(0);
        most.push(0);
        looks.push((65535, 0.0));
    }
    for _f in 0..900 {
        idle(&mut g, 1);
        for k in 0..ids.len() {
            let f = survival(&g).foes.figure(&get(&g, ids[k]));
            if f.pose == looks[k].0 && f.lean == looks[k].1 {
                same[k] += 1;
                most[k] = most[k].max(same[k]);
            } else {
                same[k] = 0;
            }
            looks[k] = (f.pose, f.lean);
        }
    }
    let mut walked = 0;
    let mut noticed = 0;
    for k in 0..ids.len() {
        let z = get(&g, ids[k]);
        if most[k] < 60 {
            alive += 1;
        }
        if flat(z.x, z.y, from[k].0, from[k].1) > 10.0 {
            walked += 1;
        }
        if z.mind != Mind::Idle && z.mind != Mind::Wander {
            noticed += 1;
        }
    }
    println!("      66 to 84 m off: {} of {} never stand like statues, {} walked in 15 s", alive, ids.len(), walked);
    c.line(ids.len() > 6 && alive == ids.len() && walked * 2 > ids.len() && noticed == 0, "the zombies far away stand about and stroll, and notice nothing");
}

// A spot on the ground floor and one on storey `high` of a house, away from the stair and well apart.
// `apart`: how far from each other on the map at least.
fn two_floors(h: &HouseWalk, high: usize, apart: f64) -> Option<((f64, f64, f64), (f64, f64, f64))> {
    let mut rng = Rng::new(5);
    let mut up: Option<(f64, f64, f64)> = None;
    for _n in 0..400 {
        let a = h.a0 + 30.0 + (rng.next_f32() as f64) * (h.a1 - h.a0 - 60.0);
        let f = h.f0 + 30.0 + (rng.next_f32() as f64) * (h.f1 - h.f0 - 60.0);
        let k = if up.is_none() { high } else { 0 };
        let mut near_stair = false;
        for i in 0..h.stairs.len() {
            let b = h.stairs[i].b;
            if h.stairs[i].floor != k && h.stairs[i].floor + 1 != k {
                continue;
            }
            if a > b.a0 - 30.0 && a < b.a1 + 30.0 && f > b.f0 - 30.0 && f < b.f1 + 30.0 {
                near_stair = true;
            }
        }
        let (mut x, mut y) = to_world(&h.spec, a, f);
        let z = h.floor_z(k);
        if near_stair || h.push(&mut x, &mut y, 16.0, z) || !h.indoors(x, y, z + 30.0) {
            continue;
        }
        match up {
            None => up = Some((x, y, z)),
            Some(u) => {
                if flat(u.0, u.1, x, y) > apart {
                    return Some(((x, y, z), u));
                }
            }
        }
    }
    None
}

// Where in its house a point is, for the text of a failure.
fn report_place(g: &Game, x: f64, y: f64, z: f64) {
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let h = &g.world.slots[i].open[k];
            if g.world.slots[i].live && h.indoors(x, y, z + 20.0) {
                let (a, f) = to_local(&h.spec, x, y);
                println!("        at {:.0} {:.0} height {:.0} in the {:.0} by {:.0} house of lot {:.0} {:.0}", a - h.a0, f - h.f0, z - h.floor_z(0), h.spec.w, h.spec.d, h.spec.lcx, h.spec.lcy);
                for n in 0..h.stairs.len() {
                    let b = h.stairs[n].b;
                    println!("        stair {} up {}: {:.0}..{:.0}, {:.0}..{:.0}", n, h.stairs[n].up, b.a0 - h.a0, b.a1 - h.a0, b.f0 - h.f0, b.f1 - h.f0);
                }
            }
        }
    }
}

// A hunter on the ground floor finds the stairs to somebody on storey `high`, or (`down`) one up there those to somebody on the ground.
// Does a hunter get from one point of a house to somebody at another, `high` storeys up or down?
fn chase(g: &mut Game, from: (f64, f64, f64), to: (f64, f64, f64), high: usize) -> bool {
    survival_mut(g).foes.list.clear();
    g.ch.x = to.0;
    g.ch.y = to.1;
    g.ch.z = to.2;
    let id = spawn(g, from.0, from.1, 0.0, Mind::Hunt, true);
    survival_mut(g).foes.list[0].z = from.2;
    // time to break down two shut doors on the way (a police station has one at each end of its stair)
    for _t in 0..3000 * high {
        frame(g, &input(0, 0));
        survival_mut(g).needs = Needs::new();
        survival_mut(g).dead = false;
        let z = get(g, id);
        if (z.z - g.ch.z).abs() < 30.0 && flat(z.x, z.y, g.ch.x, g.ch.y) < 80.0 {
            return true;
        }
    }
    let z = get(g, id);
    println!("      not there: player {:.0} {:.0} {:.0}, zombie {:.0} {:.0} {:.0}", g.ch.x, g.ch.y, g.ch.z, z.x, z.y, z.z);
    report_place(g, z.x, z.y, z.z);
    report_place(g, g.ch.x, g.ch.y, g.ch.z);
    false
}

// A hunter up the stairs of house k in slot i to its top storey, and down again to the ground floor (the lighthouse's go round).
pub fn climb(c: &mut Check, g: &mut Game, (i, k): (usize, usize), name: &str) {
    let high = g.world.slots[i].open[k].storeys - 1;
    let pair = two_floors(&g.world.slots[i].open[k], high, 40.0);
    let (up, down) = match pair {
        Some((low, top)) => (chase(g, low, top, high), chase(g, top, low, high)),
        None => (false, false),
    };
    c.line(up && down, &format!("{}: a hunter climbs to somebody at its top ({}) and comes down again ({})", name, up, down));
    survival_mut(g).foes.list.clear();
}

fn check_stairs(c: &mut Check, high: usize, down: bool) {
    let mut g = quiet();
    idle(&mut g, 900);
    let mut floors: Vec<((f64, f64, f64), (f64, f64, f64))> = Vec::new();
    for i in 0..g.world.slots.len() {
        let chunk = &g.world.slots[i];
        if !chunk.live {
            continue;
        }
        for k in 0..chunk.open.len() {
            let h = &chunk.open[k];
            if h.storeys > high && floors.len() < 4 && flat(h.cx, h.cy, g.ch.x, g.ch.y) < 2200.0 {
                if let Some(pair) = two_floors(h, high, 150.0) {
                    floors.push(pair);
                }
            }
        }
    }
    let mut got = 0;
    for n in 0..floors.len() {
        let (from, to) = if down { (floors[n].1, floors[n].0) } else { floors[n] };
        got += chase(&mut g, from, to, high) as usize;
    }
    println!("      hunted {} the stairs, {} storeys: {} of {}", if down { "down" } else { "up" }, high, got, floors.len());
    c.line(floors.len() > 0 && got == floors.len(), if down { "a hunter comes down the stairs to somebody on the ground floor" } else if high > 1 { "a hunter climbs both stairs to somebody on the top floor" } else { "a hunter climbs the stair to somebody upstairs" });
}

fn check_stealth_and_pack(c: &mut Check) {
    // 1. Stealth crouch animation lowers head/hips & camera while keeping feet near the ground.
    let mut g = quiet();
    g.ch.pose(g.ox, g.oy);
    let head_up = g.ch.bone_y(5);
    let foot_up = g.ch.bone_y(16);
    let cam_up = g.cam.alt;
    let crouch0 = g.ch.crouch;
    frame(&mut g, &input(KEY_C, 0));
    idle(&mut g, 70);
    g.ch.pose(g.ox, g.oy);
    let crouch1 = g.ch.crouch;
    let head_down = g.ch.bone_y(5);
    let foot_down = g.ch.bone_y(16);
    let cam_down = g.cam.alt;
    frame(&mut g, &input(KEY_C, 0));
    idle(&mut g, 70);
    let crouch2 = g.ch.crouch;
    let ok1 = crouch0 == 0.0 && crouch1 > 0.99 && crouch2 == 0.0 && (head_up - head_down) > 0.14 && (foot_up - foot_down).abs() < 0.10 && cam_down < cam_up - 5.0;
    if !ok1 {
        println!("      stealth: c0={} c1={} c2={} head={}->{} foot={}->{} cam={}->{}", crouch0, crouch1, crouch2, head_up, head_down, foot_up, foot_down, cam_up, cam_down);
    }
    c.line(ok1, "stealth crouch lowers head and camera with feet planted and returns upright");

    // 2. Alert level tracks hidden (0), investigating (1), and spotted (2) + pack alert propagation.
    let mut g = quiet();
    let (ux, uy) = lane(&mut g, 420.0);
    let (px, py) = (g.ch.x, g.ch.y);
    let a = spawn(&mut g, px + ux * 280.0, py + uy * 280.0, yaw_to(-ux, -uy), Mind::Idle, false);
    let b = spawn(&mut g, px + ux * 280.0 - uy * 110.0, py + uy * 280.0 + ux * 110.0, yaw_to(ux, uy), Mind::Idle, false);
    survival_mut(&mut g).foes.list[0].timer = 100.0;
    survival_mut(&mut g).foes.list[1].timer = 100.0;
    survival_mut(&mut g).foes.list[0].look_t = 100.0;
    survival_mut(&mut g).foes.list[1].look_t = 100.0;
    let lvl_hidden = survival(&g).foes.alert_level();
    let pz = g.ch.z;
    survival_mut(&mut g).foes.noise(px + ux * 280.0 - uy * 160.0, py + uy * 280.0 + ux * 160.0, pz, 80.0);
    frame(&mut g, &input(0, 0));
    let lvl_caution = survival(&g).foes.alert_level();
    survival_mut(&mut g).foes.list[0].look_t = 0.0;
    survival_mut(&mut g).foes.list[1].mind = Mind::Idle;
    survival_mut(&mut g).foes.list[1].timer = 100.0;
    survival_mut(&mut g).foes.list[1].look_t = 100.0;
    idle(&mut g, 20);
    let lvl_spotted = survival(&g).foes.alert_level();
    let ok2 = lvl_hidden == 0 && lvl_caution == 1 && lvl_spotted == 2 && get(&g, a).mind == Mind::Chase && get(&g, b).mind == Mind::Investigate;
    if !ok2 {
        println!("      alert: hidden={} caution={} spotted={} a={} b={}", lvl_hidden, lvl_caution, lvl_spotted, mind_word(get(&g, a).mind), mind_word(get(&g, b).mind));
    }
    c.line(ok2, "pack alert wakes nearby idle zombie and alert_level reports 0/1/2");

    // 3. Crowd flanking spreads nearby hunters laterally rather than queuing on a single line.
    let mut g = quiet();
    let (ux, uy) = lane(&mut g, 360.0);
    let (px, py) = (g.ch.x, g.ch.y);
    let h0 = spawn(&mut g, px + ux * 240.0, py + uy * 240.0, yaw_to(-ux, -uy), Mind::Hunt, false);
    let h1 = spawn(&mut g, px + ux * 245.0, py + uy * 245.0, yaw_to(-ux, -uy), Mind::Hunt, false);
    let h2 = spawn(&mut g, px + ux * 250.0, py + uy * 250.0, yaw_to(-ux, -uy), Mind::Hunt, false);
    let ids = [h0, h1, h2];
    for _f in 0..60 {
        frame(&mut g, &input(0, 0));
    }
    let mut min_lat = 1.0e9f64;
    let mut max_lat = -1.0e9f64;
    for k in 0..3 {
        let z = get(&g, ids[k]);
        let lat = -(z.x - px) * uy + (z.y - py) * ux;
        if lat < min_lat {
            min_lat = lat;
        }
        if lat > max_lat {
            max_lat = lat;
        }
    }
    c.line((max_lat - min_lat) > 20.0, "hunting zombies fan out laterally when moving together");
}

// ---- how they move (the richer look; drawing only) ------------------------------------------------------------------------------

// The turn from a to b, radians.
fn turn_between(a: Quat, b: Quat) -> f32 {
    let d = a.dot(b).abs().min(1.0);
    2.0 * atan2((1.0 - d * d).sqrt(), d)
}

// What is shown of zombie `id`: its own bones' turns.
fn shown(g: &Game, id: u32) -> Option<Vec<Quat>> {
    let slots = survival(g).own_poses();
    for k in 0..slots.len() {
        if slots[k].used && slots[k].id == id {
            let mut out = Vec::new();
            for b in 0..slots[k].shown.rot.len() {
                out.push(slots[k].shown.rot[b]);
            }
            return Some(out);
        }
    }
    None
}

// Bone `bone` of zombie `id` as drawn, in the world (game units; x, y on the ground, z up).
fn bone_at(g: &Game, id: u32, bone: usize) -> (f64, f64, f64) {
    let z = get(g, id);
    let s = survival(g);
    let f = s.foes.figure(&z);
    let mut bones = Vec::new();
    let slots = s.own_poses();
    for b in 0..slots[f.own as usize - 1].bones.len() {
        bones.push(slots[f.own as usize - 1].bones[b]);
    }
    g.onslaught.body_bones(&f, &mut bones);
    let p = bones[bone].transform_point(Vec3::ZERO);
    (z.x + p.x as f64, z.y + p.z as f64, p.y as f64)
}

fn moving_game() -> Game {
    let mut g = quiet();
    g.onslaught.set_rich(true);
    g
}

// How fast the feet of one that walks at a steady pace slide while they are down: the mean, units a second.
fn slide(c: &mut Check, kind: u8, mind: Mind, far: f64, name: &str, bound: f64) {
    let mut g = moving_game();
    let (ux, uy) = lane(&mut g, far + 40.0);
    let (px, py, z) = (g.ch.x, g.ch.y, g.ch.z);
    let pack = mind == Mind::Hunt;
    // a stroll goes where it faces, which is away from the player
    let (x, y, yaw) = if pack { (px + ux * far, py + uy * far, yaw_to(-ux, -uy)) } else { (px + ux * 200.0, py + uy * 200.0, yaw_to(ux, uy)) };
    let id = survival_mut(&mut g).foes.spawn(kind, x, y, z, yaw, mind, pack);
    survival_mut(&mut g).foes.list[0].timer = 1000.0;
    if !pack {
        survival_mut(&mut g).foes.list[0].rest = 1000.0;
    }
    idle(&mut g, 90);
    let mut total = 0.0;
    let mut samples = 0;
    let mut was = [false, false];
    let mut at = [(0.0, 0.0, 0.0), (0.0, 0.0, 0.0)];
    let start = get(&g, id);
    let steps = 240;
    for _f in 0..steps {
        frame(&mut g, &input(0, 0));
        let zed = get(&g, id);
        if zed.act != Move::Free || flat(px, py, zed.x, zed.y) < 130.0 {
            break;
        }
        for k in 0..2 {
            let now = zombie_pose::planted(&zed.anim, zombie_pose::variant_of(id), k);
            let p = bone_at(&g, id, if k == 0 { 16 } else { 20 });
            if now && was[k] {
                total += flat(at[k].0, at[k].1, p.0, p.1) / (DT as f64);
                samples += 1;
            }
            was[k] = now;
            at[k] = p;
        }
    }
    let end = get(&g, id);
    let pace = flat(start.x, start.y, end.x, end.y) / ((steps as f64) * (DT as f64));
    let mean = total / (samples.max(1) as f64);
    let mut said = String::from("planted feet of one that ");
    said.push_str(name);
    said.push_str(" slide ");
    said.push_str(&((mean * 10.0).round() / 10.0).to_string());
    said.push_str(" units a second (it goes ");
    said.push_str(&pace.round().to_string());
    said.push_str(", bound ");
    said.push_str(&bound.to_string());
    said.push_str(")");
    c.line(samples > 40 && mean < bound, &said);
}

// A stroll, the player noticed, the chase, attacks, a blow taken, the player gone again: no bone leaps, and it is never a statue.
fn check_motion(c: &mut Check) {
    let mut g = moving_game();
    let (ux, uy) = lane(&mut g, 460.0);
    let (px, py) = (g.ch.x, g.ch.y);
    let id = spawn(&mut g, px + ux * 330.0, py + uy * 330.0, yaw_to(ux, uy), Mind::Idle, false);
    survival_mut(&mut g).foes.list[0].timer = 1.0;
    let mut before = match shown(&g, id) {
        Some(p) => p,
        None => Vec::new(),
    };
    let mut most_calm = 0.0f32; // the largest turn of a bone in one step, without a blow
    let mut most_hit = 0.0f32; // and while one is felt
    let mut attacks = 0;
    let mut hits = 0;
    let mut over = 0;
    let mut was_act = Move::Free;
    for f in 0..900 {
        if let Some(s) = g.survival.as_mut() {
            s.needs.health = 100.0;
        }
        if f == 120 {
            // it turns to the player
            survival_mut(&mut g).foes.list[0].yaw = yaw_to(-ux, -uy);
            survival_mut(&mut g).foes.list[0].face_x = -ux;
            survival_mut(&mut g).foes.list[0].face_y = -uy;
        }
        if f == 500 || f == 620 {
            if let Some(s) = g.survival.as_mut() {
                s.hurt_zombie(&g.world, 0, 0.1, false, px + uy * 40.0, py - ux * 40.0, 0.35, 8.0);
                hits += 1;
            }
        }
        if f == 700 {
            survival_mut(&mut g).foes.list[0].rest = 1000.0;
            survival_mut(&mut g).foes.list[0].mind = Mind::Idle;
            survival_mut(&mut g).foes.list[0].timer = 1000.0;
            survival_mut(&mut g).foes.list[0].hunt = 0.0;
        }
        frame(&mut g, &input(0, 0));
        let z = get(&g, id);
        if z.act == Move::Windup && was_act != Move::Windup {
            attacks += 1;
        }
        was_act = z.act;
        if let Some(now) = shown(&g, id) {
            for b in 0..now.len().min(before.len()) {
                let t = turn_between(before[b], now[b]);
                if z.anim.hit_age < 0.25 {
                    most_hit = most_hit.max(t);
                } else {
                    most_calm = most_calm.max(t);
                }
                if t > zombie_pose::rate(&z.anim, b) * DT + 0.002 {
                    over += 1;
                }
            }
            before = now;
        }
    }
    let mut said = String::from("stroll, notice, chase, attack, hit and back: no bone turns faster than its limit (");
    said.push_str(&attacks.to_string());
    said.push_str(" attacks, ");
    said.push_str(&hits.to_string());
    said.push_str(" hits; most in a step ");
    said.push_str(&((most_calm * 100.0).round() / 100.0).to_string());
    said.push_str(" rad, ");
    said.push_str(&((most_hit * 100.0).round() / 100.0).to_string());
    said.push_str(" as a blow lands)");
    // the fastest meant motion is the claws coming down within hit_delay: about 2 rad in five steps, so 0.6 rad is the most
    c.line(attacks >= 2 && over == 0 && most_calm <= zombie_pose::RATE_ATTACK * DT + 0.002 && most_hit <= zombie_pose::RATE_HIT * DT + 0.002, &said);

    // standing about: in every two seconds the head or a hand goes somewhere
    let mut g = moving_game();
    let (ux, uy) = lane(&mut g, 460.0);
    let (px, py) = (g.ch.x, g.ch.y);
    let mut ids = Vec::new();
    for k in 0..3 {
        let id = spawn(&mut g, px + ux * (200.0 + 70.0 * k as f64), py + uy * (200.0 + 70.0 * k as f64), yaw_to(ux, uy), Mind::Idle, false);
        ids.push(id);
    }
    for i in 0..survival(&g).foes.list.len() {
        survival_mut(&mut g).foes.list[i].timer = 1000.0;
        survival_mut(&mut g).foes.list[i].rest = 1000.0;
    }
    idle(&mut g, 60);
    let mut least = 1000.0f64; // the least any of them moved in a window of two seconds
    for _w in 0..20 {
        let mut from = Vec::new();
        for n in 0..ids.len() {
            for k in 0..3 {
                from.push(bone_at(&g, ids[n], if k == 0 { 5 } else if k == 1 { 9 } else { 13 }));
            }
        }
        let mut far = vec![0.0f64; ids.len()];
        for _f in 0..120 {
            frame(&mut g, &input(0, 0));
            for n in 0..ids.len() {
                for k in 0..3 {
                    let p = bone_at(&g, ids[n], if k == 0 { 5 } else if k == 1 { 9 } else { 13 });
                    let q = from[n * 3 + k];
                    let d = flat(q.0, q.1, p.0, p.1);
                    let up = p.2 - q.2;
                    far[n] = far[n].max((d * d + up * up).sqrt());
                }
            }
        }
        for n in 0..ids.len() {
            least = least.min(far[n]);
        }
    }
    let mut said = String::from("standing about, head or hands move in every 2 s (at least ");
    said.push_str(&((least * 10.0).round() / 10.0).to_string());
    said.push_str(" units of 60)");
    c.line(least > 2.0, &said);

    slide(c, foe::WALKER, Mind::Wander, 0.0, "strolls", 3.0);
    slide(c, foe::WALKER, Mind::Hunt, 900.0, "chases", 8.0);
    slide(c, foe::FERAL, Mind::Hunt, 1050.0, "runs as a feral", 15.0);
}

// Through a whole attack: the claws are down when the bite lands, and the feet do not drag along the ground.
fn check_blow(c: &mut Check, kind: u8, name: &str) {
    let mut g = moving_game();
    let (ux, uy) = lane(&mut g, 460.0);
    let (px, py, z) = (g.ch.x, g.ch.y, g.ch.z);
    let id = survival_mut(&mut g).foes.spawn(kind, px + ux * 250.0, py + uy * 250.0, z, yaw_to(-ux, -uy), Mind::Hunt, true);
    let mut short = 0.0f32; // the widest an arm still was from where it is meant to be as a bite landed
    let mut bites = 0;
    let mut drag = 0.0; // units a foot travelled on the ground in one attack, the most
    let mut now = [0.0f64, 0.0];
    let mut at = [(0.0, 0.0, 0.0), (0.0, 0.0, 0.0)];
    let mut was_act = Move::Free;
    let mut floor = [1000.0f64, 1000.0];
    for f in 0..600 {
        survival_mut(&mut g).needs.health = 100.0;
        frame(&mut g, &input(0, 0));
        let zed = get(&g, id);
        if f < 30 || shown(&g, id).is_none() {
            was_act = zed.act;
            continue;
        }
        for k in 0..2 {
            let p = bone_at(&g, id, if k == 0 { 16 } else { 20 });
            floor[k] = floor[k].min(p.2);
            if zed.act != Move::Free && was_act != Move::Free && p.2 < floor[k] + 1.0 && at[k].2 < floor[k] + 1.0 {
                now[k] += flat(at[k].0, at[k].1, p.0, p.1);
            }
            at[k] = p;
        }
        if zed.act == Move::Free && was_act != Move::Free {
            drag = f64::max(drag, f64::max(now[0], now[1]));
            now = [0.0, 0.0];
        }
        if zed.act == Move::Recover && was_act == Move::Lunge && zed.bitten {
            bites += 1;
            let want = g.onslaught.wanted_pose(&zed.anim, zombie_pose::variant_of(id));
            if let Some(have) = shown(&g, id) {
                for b in [7, 8, 11, 12] {
                    short = short.max(turn_between(have[b], want.rot[b]));
                }
            }
        }
        was_act = zed.act;
    }
    let mut said = String::from("the claws of one that ");
    said.push_str(name);
    said.push_str(" are where they are meant to be as the bite lands (");
    said.push_str(&bites.to_string());
    said.push_str(" bites, ");
    said.push_str(&((short * 100.0).round() / 100.0).to_string());
    said.push_str(" rad short at the most)");
    c.line(bites >= 2 && short < 0.2, &said);
    let mut said = String::from("and its feet drag ");
    said.push_str(&((drag * 10.0).round() / 10.0).to_string());
    said.push_str(" units along the ground in an attack at the most (of 75 and more that it lunges)");
    c.line(drag < 25.0, &said);
}

// The player swims out: one that is after it stops where the water gets deep, and stands there alive (no walking on the spot).
fn check_shore(c: &mut Check) {
    let mut g = moving_game();
    g.set_sea(true);
    let shore = island::shore_on_ray(&g.world.seed, 1.0, 0.0);
    let mut out = shore - 200.0;
    g.world.stream((out / 1000.0).floor() as i32, 0, 2, 0);
    while g.world.water_over(out, 0.0) < SWIM_IN + 30.0 {
        out += 10.0;
        g.world.stream((out / 1000.0).floor() as i32, 0, 2, 0);
    }
    g.teleport(out, 0.0, -1.5707963);
    survival_mut(&mut g).foes.list.clear();
    let z = g.world.footing(shore - 250.0, 0.0);
    let id = survival_mut(&mut g).foes.spawn(foe::WALKER, shore - 250.0, 0.0, z, yaw_to(1.0, 0.0), Mind::Hunt, false);
    let mut deep = 0.0f64;
    let mut least = 1000.0f64; // the least it moved in a window of two seconds, once at the shore
    let mut walking = 0.0f32;
    let mut from = (0.0, 0.0, 0.0);
    let mut far = 0.0f64;
    let mut was = (0.0, 0.0);
    let mut still = 0;
    let mut windows = 0;
    for _f in 0..1800 {
        survival_mut(&mut g).needs.health = 100.0;
        // (it keeps after the player all the while: a slow one would give up before the deep water)
        for z in survival_mut(&mut g).foes.list.iter_mut() {
            if z.id == id {
                z.hunt = 10.0;
            }
        }
        frame(&mut g, &input(0, 0));
        let zed = get(&g, id);
        deep = deep.max(g.world.water_over(zed.x, zed.y));
        let stands = flat(was.0, was.1, zed.x, zed.y) < 0.05 && shown(&g, id).is_some();
        was = (zed.x, zed.y);
        if !stands || zed.mind == Mind::Idle {
            still = 0;
            continue;
        }
        still += 1;
        if still < 60 {
            continue;
        }
        walking = walking.max(zed.anim.moving);
        let head = bone_at(&g, id, 5);
        let hand = bone_at(&g, id, 9);
        let at = (head.0 + hand.0, head.1 + hand.1, head.2 + hand.2);
        if (still - 60) % 120 == 0 {
            if still > 60 {
                least = least.min(far);
                windows += 1;
            }
            from = at;
            far = 0.0;
        }
        let d = flat(from.0, from.1, at.0, at.1);
        far = far.max((d * d + (at.2 - from.2) * (at.2 - from.2)).sqrt());
    }
    let mut said = String::from("one after a swimmer stops in water ");
    said.push_str(&(deep.round()).to_string());
    said.push_str(" deep and stands there moving (at least ");
    said.push_str(&((least * 10.0).round() / 10.0).to_string());
    said.push_str(" units of head and hand in 2 s), not walking on the spot");
    c.line(windows >= 2 && deep <= SWIM_IN + 1.0 && least > 3.0 && walking < 0.1, &said);
}

// Where the bones of zombie `id` are drawn, in the world (empty: it is not there).
pub(crate) fn drawn_bones(g: &Game, id: u32) -> Vec<[f64; 3]> {
    let s = survival(g);
    let mut out = Vec::new();
    let mut bones = Vec::new();
    let mut at = [0.0, 0.0, 0.0];
    for k in 0..s.foes.dolls.len() {
        let d = &s.foes.dolls[k];
        if d.id == id {
            let shown = if d.drawn.is_empty() { &d.bones } else { &d.drawn };
            for b in 0..shown.len() {
                bones.push(shown[b]);
            }
            at = [d.x, d.y, d.z];
        }
    }
    if bones.is_empty() {
        let z = match find(g, id) {
            Some(z) => z,
            None => return out,
        };
        let f = s.foes.figure(&z);
        at = [f.x, f.y, f.z];
        if f.own > 0 {
            let slots = s.own_poses();
            for b in 0..slots[f.own as usize - 1].bones.len() {
                bones.push(slots[f.own as usize - 1].bones[b]);
            }
            g.onslaught.body_bones(&f, &mut bones);
        } else if g.onslaught.rich() {
            g.onslaught.shared_bones(&f, &mut bones);
        } else {
            g.onslaught.figure_bones(&f, &mut bones);
        }
    }
    for b in 0..bones.len() {
        let m = &bones[b].m;
        out.push([at[0] + m[12] as f64, at[1] + m[14] as f64, at[2] + m[13] as f64]);
    }
    out
}

struct Fight {
    prints: Vec<u64>,             // Game::fingerprint every second
    bodies: Vec<(u32, f64, f64, f64)>, // where the bodies are at the end, and whose
    falls: u32,
    rose: bool,
    at_fall: f64, // the farthest a drawn bone went in the step a body was made
    easing: f64,  // and in any step while there was one
}

// Two are killed by blows and one knocked down by the car (it gets up again), with four more about.
fn fight(rich: bool, view: Option<[f64; 3]>) -> Fight {
    let mut g = quiet();
    g.onslaught.set_rich(rich);
    let (ux, uy) = wide_lane(&mut g, 880.0, 110.0);
    let (px, py) = (g.ch.x, g.ch.y);
    let mut ids = Vec::new();
    for k in 0..5 {
        let (along, aside) = [(330.0, 0.0), (240.0, 95.0), (300.0, -95.0), (420.0, 95.0), (480.0, -95.0)][k];
        let id = spawn(&mut g, px + ux * along - uy * aside, py + uy * along + ux * aside, yaw_to(-ux, -uy), Mind::Idle, false);
        survival_mut(&mut g).foes.list[k].timer = 100.0;
        ids.push(id);
    }
    survival_mut(&mut g).foes.own_most = 2;
    survival_mut(&mut g).foes.pose_view = view;
    idle(&mut g, 60);
    let angle = atan2(uy as f32, ux as f32) as f64;
    if let Some(cars) = g.cars.as_mut() {
        cars.put_driven(&g.world, px + ux * 100.0, py + uy * 100.0, angle, 0, 0);
    }
    let mut out = Fight { prints: Vec::new(), bodies: Vec::new(), falls: 0, rose: false, at_fall: 0.0, easing: 0.0 };
    let mut was: Vec<Vec<[f64; 3]>> = Vec::new();
    for k in 0..ids.len() {
        was.push(drawn_bones(&g, ids[k]));
    }
    let mut had = [false; 5];
    let mut hit = -1;
    for f in 0..900 {
        if let Some(cars) = g.cars.as_mut() {
            if let Some(d) = cars.driven.as_mut() {
                if hit < 0 {
                    d.state.speed = 200.0;
                } else if f > hit + 9 {
                    d.state.speed *= 0.95;
                }
            }
        }
        survival_mut(&mut g).needs.health = 100.0;
        if f == 40 || f == 200 {
            let id = ids[if f == 40 { 1 } else { 2 }];
            if let Some(s) = g.survival.as_mut() {
                for i in 0..s.foes.list.len() {
                    if s.foes.list[i].id == id {
                        s.hurt_zombie(&g.world, i, 100.0, false, px, py, 0.35, 9.0);
                        break;
                    }
                }
            }
        }
        frame(&mut g, &input(0, 0));
        if hit < 0 && get(&g, ids[0]).knock > 0.0 {
            hit = f;
        }
        for k in 0..ids.len() {
            let mut lies = false;
            for n in 0..survival(&g).foes.dolls.len() {
                lies = lies || survival(&g).foes.dolls[n].id == ids[k];
            }
            let now = drawn_bones(&g, ids[k]);
            for b in 0..now.len().min(was[k].len()) {
                let (a, q) = (now[b], was[k][b]);
                let d = ((a[0] - q[0]) * (a[0] - q[0]) + (a[1] - q[1]) * (a[1] - q[1]) + (a[2] - q[2]) * (a[2] - q[2])).sqrt();
                if lies && !had[k] {
                    out.at_fall = out.at_fall.max(d);
                }
                if lies || had[k] {
                    out.easing = out.easing.max(d);
                }
            }
            if lies && !had[k] {
                out.falls += 1;
            }
            if k == 0 && had[k] && !lies {
                out.rose = true;
            }
            had[k] = lies;
            was[k] = now;
        }
        if f % 60 == 59 {
            let p = g.fingerprint();
            for k in 0..p.len() {
                out.prints.push(p[k]);
            }
        }
    }
    let s = survival(&g);
    for k in 0..s.foes.dolls.len() {
        let d = &s.foes.dolls[k];
        out.bodies.push((d.id, d.x, d.y, d.z));
    }
    out
}

fn same_fight(a: &Fight, b: &Fight) -> bool {
    if a.prints.len() != b.prints.len() || a.bodies.len() != b.bodies.len() {
        return false;
    }
    for k in 0..a.prints.len() {
        if a.prints[k] != b.prints[k] {
            return false;
        }
    }
    for k in 0..a.bodies.len() {
        let (p, q) = (a.bodies[k], b.bodies[k]);
        if p.0 != q.0 || p.1 != q.1 || p.2 != q.2 || p.3 != q.3 {
            return false;
        }
    }
    true
}

// Bodies are searched, so where they lie is of the rules: neither the look nor the camera has a say. The look only eases what is drawn.
fn check_look(c: &mut Check) {
    let off = fight(false, None);
    let ahead = fight(true, Some([1.0, 0.0, 0.0]));
    let back = fight(true, Some([-1.0, 0.0, 0.0]));
    let mut said = String::from("a fight with ");
    said.push_str(&off.falls.to_string());
    said.push_str(" falls, one of them getting up: the same fingerprint and resting places with the richer look on or off, the camera either way");
    for (name, o) in [("ahead", &ahead), ("back", &back)] {
        for k in 0..off.prints.len().min(o.prints.len()) {
            if off.prints[k] != o.prints[k] {
                println!("      {}: second {} {}", name, k / worldlib::fingerprint::PARTS, worldlib::fingerprint::NAMES[k % worldlib::fingerprint::PARTS]);
                break;
            }
        }
    }
    c.line(off.falls >= 3 && off.rose && off.bodies.len() == 2 && same_fight(&off, &ahead) && same_fight(&off, &back), &said);
    let at_fall = ahead.at_fall.max(back.at_fall);
    let easing = ahead.easing.max(back.easing);
    let mut said = String::from("with the look on no drawn bone leaps as a body falls (at most ");
    said.push_str(&((at_fall * 10.0).round() / 10.0).to_string());
    said.push_str(" units in that step) or while it falls and gets up (");
    said.push_str(&((easing * 10.0).round() / 10.0).to_string());
    said.push_str(" units in a step)");
    c.line(at_fall < 3.0 && easing < 17.0, &said);
}

// The blocks of flats round the spawn, at most `most` of them.
fn blocks_near(g: &mut Game, most: usize) -> Vec<HouseSpec> {
    lots_near(g, most, false)
}

// The same, or if `split` the houses whose lot's origin is in another chunk than their middle, which is the chunk that draws them.
fn lots_near(g: &mut Game, most: usize, split: bool) -> Vec<HouseSpec> {
    let seed = g.world.seed;
    let mut found: Vec<HouseSpec> = Vec::new();
    let mut lots = Vec::new();
    for ring in 0..80 {
        for cy in -ring..ring + 1 {
            for cx in -ring..ring + 1 {
                let (icx, icy): (i32, i32) = (cx, cy);
                if found.len() >= most || icx.abs().max(icy.abs()) != ring {
                    continue;
                }
                let ctx = Ctx::new(&seed, &mut g.world.cache, icx, icy);
                lots.clear();
                openable_lots(&ctx, icx, icy, &mut lots);
                for s in lots.iter() {
                    let apart = (s.lcx / 1000.0).floor() as i32 != icx || (s.lcy / 1000.0).floor() as i32 != icy;
                    let wanted = if split { s.civic == 0 && apart } else { flats::is(s.civic) };
                    if wanted && found.len() < most && !found.iter().any(|o| o.lcx == s.lcx && o.lcy == s.lcy) {
                        found.push(*s);
                    }
                }
            }
        }
    }
    found
}

// A free place in room `room` of storey k of a block.
fn in_room(h: &HouseWalk, plan: &HousePlan, k: usize, room: usize) -> Option<(f64, f64, f64)> {
    let r = plan.floors[k].rooms[room].rects[0];
    let (cx, cy) = (h.spec.w / plan.cw as f64, h.spec.d / plan.ch as f64);
    let z = h.floor_z(k);
    let mut rng = Rng::new(11);
    for _n in 0..400 {
        let a = h.a0 + (r[0] + rng.next_f32() as f64 * (r[2] - r[0])) * cx;
        let f = h.f0 + (r[1] + rng.next_f32() as f64 * (r[3] - r[1])) * cy;
        let (mut x, mut y) = to_world(&h.spec, a, f);
        if !h.push(&mut x, &mut y, 15.0, z) && h.indoors(x, y, z + 30.0) {
            return Some((x, y, z));
        }
    }
    None
}

// A hunter over the four storeys of a block of flats (worldlib::flats), from the bathroom of one flat on the ground floor to that of
// the other on the top storey, or down: every door and flight on the way.
fn check_block(c: &mut Check, down: bool) {
    let mut g = quiet();
    let spec = match blocks_near(&mut g, 1).first() {
        Some(s) => *s,
        None => return c.line(false, "there is a block of flats near the spawn"),
    };
    let street = to_world(&spec, spec.shift, spec.front_b + 200.0);
    g.teleport(street.0, street.1, 0.0);
    idle(&mut g, 900);
    let plan = make_plan(&g.world.seed, &spec);
    let mut pair = None;
    for i in 0..g.world.slots.len() {
        let chunk = &g.world.slots[i];
        for k in 0..chunk.open.len() {
            let h = &chunk.open[k];
            if chunk.live && h.spec.lcx == spec.lcx && h.spec.lcy == spec.lcy {
                pair = in_room(h, &plan, 0, flats::FLAT_ROOMS).zip(in_room(h, &plan, 3, 2 * flats::FLAT_ROOMS));
            }
        }
    }
    let got = match pair {
        Some(floors) => {
            let (from, to) = if down { (floors.1, floors.0) } else { floors };
            survival_mut(&mut g).foes.list.clear();
            g.ch.x = to.0;
            g.ch.y = to.1;
            g.ch.z = to.2;
            let id = spawn(&mut g, from.0, from.1, 0.0, Mind::Hunt, true);
            survival_mut(&mut g).foes.list[0].z = from.2;
            let mut got = false;
            let mut frames = 0;
            // three flights, and the doors of two flats and their rooms to break down
            while !got && frames < 18000 {
                frame(&mut g, &input(0, 0));
                survival_mut(&mut g).needs = Needs::new();
                survival_mut(&mut g).dead = false;
                let z = get(&g, id);
                got = (z.z - g.ch.z).abs() < 30.0 && flat(z.x, z.y, g.ch.x, g.ch.y) < 80.0;
                frames += 1;
            }
            let z = get(&g, id);
            println!("      a block of flats, {} from {:.0} to {:.0}: {} after {} frames, at {:.0} {:.0} {:.0}", if down { "down" } else { "up" }, from.2, to.2, if got { "there" } else { "not there" }, frames, z.x, z.y, z.z);
            got
        }
        None => false,
    };
    c.line(got, if down { "a hunter on the top storey of a block of flats comes down to somebody on the ground floor" } else { "a hunter climbs a block of flats to somebody on its top storey" });
}

// Those who live in blocks of flats: by the lot as in a house, on any storey, each on a floor and clear of the walls.
fn check_residents(c: &mut Check) {
    let mut g = new_game(); // (not quiet(): that takes away those who live round the spawn)
    let blocks = blocks_near(&mut g, 24);
    let mut lived = 0;
    let mut most = 0;
    let (mut total, mut out, mut wrong) = (0, 0, 0);
    let mut on = [0u32; 4];
    for s in blocks.iter() {
        let street = to_world(s, s.shift, s.front_b + 200.0);
        g.teleport(street.0, street.1, 0.0);
        for _t in 0..120 {
            frame(&mut g, &input(0, 0));
            survival_mut(&mut g).needs = Needs::new();
            survival_mut(&mut g).dead = false;
        }
        let floors: Vec<f64> = g.world.slots.iter().filter(|chunk| chunk.live).flat_map(|chunk| chunk.open.iter()).filter(|h| h.spec.lcx == s.lcx && h.spec.lcy == s.lcy).map(|h| h.floor_z(0)).collect();
        let list: Vec<Zombie> = survival(&g).foes.list.iter().filter(|z| z.resident && z.lot_x == s.lcx && z.lot_y == s.lcy).copied().collect();
        lived += (list.len() > 0) as u32;
        most = most.max(list.len());
        for z in list.iter() {
            total += 1;
            if z.inside != INDOORS || floors.len() == 0 {
                out += 1;
                continue;
            }
            let k = ((z.z - floors[0]) / 100.0).round().max(0.0).min(3.0) as usize;
            on[k] += 1;
            wrong += ((z.z - floors[0] - k as f64 * 100.0).abs() > 1.0 || in_a_wall(&g, z.x, z.y, z.z)) as u32;
        }
    }
    println!("      {} blocks of flats, {} lived in, {} residents ({} at most in one), {} not indoors, {} off a floor or in a wall; by storey {:?}", blocks.len(), lived, total, most, out, wrong, on);
    let storeys = on.iter().filter(|n| **n > 0).count();
    c.line(total > 0 && out == 0 && wrong == 0 && storeys > 1 && most <= foe::PER_HOUSE, "the residents of blocks of flats are indoors, on floors of more storeys than one, two a block at most");
}

// Those who live in houses that the chunk next to their lot's own draws: at home as in any other house, on the ground floor.
fn check_split(c: &mut Check) {
    let mut g = new_game();
    let houses = lots_near(&mut g, 40, true);
    let (mut total, mut out, mut wrong) = (0, 0, 0);
    for s in houses.iter() {
        let street = to_world(s, s.shift, s.front_b + 200.0);
        g.teleport(street.0, street.1, 0.0);
        for _t in 0..120 {
            frame(&mut g, &input(0, 0));
            survival_mut(&mut g).needs = Needs::new();
            survival_mut(&mut g).dead = false;
        }
        let list: Vec<Zombie> = survival(&g).foes.list.iter().filter(|z| z.resident && z.lot_x == s.lcx && z.lot_y == s.lcy).copied().collect();
        for z in list.iter() {
            total += 1;
            if z.inside != INDOORS {
                out += 1;
            } else {
                wrong += in_a_wall(&g, z.x, z.y, z.z) as u32;
            }
        }
    }
    println!("      {} houses drawn by the chunk next to their lot's, {} residents, {} not indoors, {} in a wall", houses.len(), total, out, wrong);
    c.line(total > 0 && out == 0 && wrong == 0, "the residents of a house that the next chunk draws are indoors");
}

// With arms one can lie down (docs/design/arms.md): seen and heard less.
fn check_lying(c: &mut Check) {
    // seen: a zombie that looks at the player from `far`; `chases`: it was after him already
    let seen_at = |lie: bool, sneak: bool, far: f64, chases: bool| {
        let mut g = quiet();
        g.arms_on = true;
        let (ux, uy) = lane(&mut g, 320.0);
        let (px, py) = (g.ch.x, g.ch.y);
        g.ch.yaw = yaw_to(ux, uy);
        g.boom.yaw = g.ch.yaw;
        if lie {
            frame(&mut g, &input(KEY_Z, 0));
        }
        if sneak {
            frame(&mut g, &input(KEY_C, 0));
        }
        idle(&mut g, 60);
        let id = spawn(&mut g, px + ux * far, py + uy * far, yaw_to(-ux, -uy), Mind::Idle, false);
        // (others have come into the list by now: ours is the last)
        let z = match survival_mut(&mut g).foes.list.last_mut() {
            Some(z) => z,
            None => return false,
        };
        z.timer = 100.0;
        if chases {
            z.mind = Mind::Chase;
            z.hunt = 15.0;
            z.sees = true;
            z.look_t = 0.0;
        }
        idle(&mut g, 20);
        assert_eq!(survival(&g).player.lying, lie);
        get(&g, id).sees
    };
    c.line(seen_at(false, false, 160.0, false) && seen_at(false, true, 160.0, false) && !seen_at(true, false, 160.0, false), "at 160 a zombie sees one who stands or sneaks, not one who lies");
    c.line(seen_at(true, false, 100.0, false), "at 100 it sees one who lies too");
    c.line(seen_at(true, false, 160.0, true), "one that is after him already does not lose him for his lying down");
    for lie in [true, false] {
        let mut g = quiet();
        g.arms_on = true;
        let (ux, uy) = lane(&mut g, 200.0);
        let (px, py) = (g.ch.x, g.ch.y);
        g.ch.yaw = yaw_to(-ux, -uy);
        g.boom.yaw = g.ch.yaw;
        if lie {
            frame(&mut g, &input(KEY_Z, 0));
            idle(&mut g, 60);
        }
        let id = spawn(&mut g, px + ux * 90.0, py + uy * 90.0, yaw_to(ux, uy), Mind::Idle, false);
        if let Some(z) = survival_mut(&mut g).foes.list.last_mut() {
            z.timer = 100.0;
        }
        for _f in 0..40 {
            frame(&mut g, &input(KEY_UP, 0));
        }
        let z = get(&g, id);
        if lie {
            c.line(z.mind == Mind::Idle && !z.sees && survival(&g).player.lying, "crawling away behind its back goes unheard");
        } else {
            c.line(z.mind != Mind::Idle, "and walking away there is heard");
        }
    }
    c.line(senses::sight_range_lying(1.0) == 120.0 && senses::sight_range_lying(night::sight_scale(23.0)) < 68.0, "lying is seen 120 units off by day, and as much less by night");
}

pub fn run(c: &mut Check) {
    check_lying(c);
    check_life(c);
    check_senses(c);
    check_noise_wall(c);
    check_noise_order(c);
    check_dawn(c);
    check_lunge(c);
    check_doors(c, false);
    check_doors(c, true);
    check_stairs(c, 1, false);
    check_stairs(c, 1, true);
    check_stairs(c, 2, false);
    check_stairs(c, 2, true);
    check_block(c, false);
    check_block(c, true);
    check_residents(c);
    check_split(c);
    check_indoors(c);
    check_walls(c);
    check_population(c);
    check_ecology(c);
    check_car(c);
    check_ragdoll(c);
    check_far(c);
    check_stealth_and_pack(c);
    check_motion(c);
    check_shore(c);
    check_look(c);
    check_blow(c, foe::WALKER, "walks");
    check_blow(c, foe::FERAL, "is feral");
}

// ---- golden ---------------------------------------------------------------------------------------------------------------

fn pick(rng: &mut Rng, n: u32) -> u32 {
    ((rng.next_f32() * n as f32) as u32).min(n - 1)
}

// A number that is a whole count of 64ths, so that sums of them are exact here and in JavaScript.
fn dice(rng: &mut Rng) -> f64 {
    pick(rng, 64) as f64 / 64.0
}

fn mind_word(m: Mind) -> &'static str {
    match m {
        Mind::Idle => "idle",
        Mind::Wander => "wander",
        Mind::Investigate => "investigate",
        Mind::Chase => "chase",
        Mind::Hunt => "hunt",
    }
}

fn golden() {
    let mut rng = Rng::new(20261222);
    println!("G doors {} {} {} {} {}", door::HP, door::REACH, door::BASH_DELAY, door::BASH_GRACE, door::KEEP_RANGE);
    for k in 0..foe::COUNT {
        // one of each kind at a door, now and then pushed off it for a few steps: when it strikes, and how hard
        println!("G basher {}", foe::def(k as u8).name);
        let mut b = Bash::none();
        let mut left = 0;
        let mut touching = false;
        for n in 0..3000 {
            if left == 0 {
                touching = !touching;
                left = 1 + pick(&mut rng, if touching { 300 } else { 40 });
            }
            left -= 1;
            let now = (n as f64) / 60.0;
            println!("G bash {} {} {}", now, touching, door::bash(&mut b, touching, k as u8, now, 1.0 / 60.0));
        }
    }
    for k in 0..foe::COUNT {
        let d = foe::def(k as u8);
        let a = d.attack;
        println!("G kind {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}", d.name, d.hp, d.bullet_factor, d.radius, d.scale, d.damage, d.speed, d.speed_spread, d.bleed, a.start_range, a.windup, a.lunge_distance, a.lunge_time, a.hit_delay, a.recover_hit, a.recover_miss, a.interruptible);
    }
    println!("G attack {} {}", foe::BITE_GAP, foe::INTERRUPT_DELAY);
    println!("G habitats {} {} {} {}", foe::per_chunk(foe::WILD), foe::per_chunk(foe::ISOLATED), foe::per_chunk(foe::FRINGE), foe::per_chunk(foe::DENSE));
    println!("G people {} {} {} {} {}", foe::INDOOR_SHARE, foe::OCCUPIED_CHANCE, foe::START_CLEAR, foe::BODIES_CAP, foe::BODY_STAYS);
    println!("G carrules {} {} {} {} {}", foe::CAR_MIN_HIT, foe::CAR_DAMAGE_PER_SPEED, foe::CAR_HIT_COOLDOWN, foe::DOWN_SECONDS, foe::GET_UP_SECONDS);
    println!("G noises {} {} {} {} {} {}", senses::HUNT_MEMORY, senses::WALL_HEARING, senses::NOISE_SNEAKING, senses::NOISE_WALKING, senses::NOISE_SPRINTING, senses::STEP_EVERY);
    for biome in 0..3 {
        for h in 0..4u8 {
            println!("G scale {} {} {}", biome, h, foe::zombie_scale(biome, h));
        }
    }
    for _n in 0..400 {
        let r = rng.next_f32() as f64;
        println!("G roll {} {}", r, foe::def(foe::live_kind(foe::roll_kind(r))).name);
    }
    for _n in 0..200 {
        let h = pick(&mut rng, 4) as u8;
        let biome = pick(&mut rng, 3) as i32;
        let r = dice(&mut rng);
        println!("G count {} {} {} {}", h, biome, r, foe::resident_count(h, biome, r));
    }
    for _n in 0..200 {
        let v = (rng.next_f32() as f64) * 900.0 - 200.0;
        println!("G car {} {} {}", v, foe::car_damage(v), foe::car_throw(v));
    }
    for n in 0..3000 {
        let mut dx = (rng.next_f32() as f64) * 1000.0 - 500.0;
        let mut dy = (rng.next_f32() as f64) * 1000.0 - 500.0;
        if n % 7 == 0 {
            // about where the near circle ends
            dx = dx / 8.0;
            dy = dy / 8.0;
        }
        let a = rng.next_f32() * 6.283185;
        let fx = cos(a) as f64;
        let fy = sin(a) as f64;
        let sneaking = pick(&mut rng, 2) == 1;
        let light = if pick(&mut rng, 2) == 1 { 1.0 } else { night::NIGHT_SIGHT };
        let sees = senses::in_view(dx, dy, fx, fy, senses::sight_range(sneaking, light));
        println!("G see {} {} {} {} {} {} {}", dx, dy, fx, fy, sneaking, light, sees);
    }
    for _n in 0..1000 {
        let radius = 20.0 + (rng.next_f32() as f64) * 900.0;
        let d = (rng.next_f32() as f64) * 1.2 * radius;
        let wall = pick(&mut rng, 2) == 1;
        println!("G hear {} {} {} {}", d, radius, wall, senses::hears(d, radius, 1.0, wall));
    }
    // lives of one zombie: the player comes and goes, noises are made
    for life in 0..60 {
        let dt = 0.125;
        let start = dice(&mut rng);
        let mut b = Brain { mind: Mind::Idle, goal_x: 0.0, goal_y: 0.0, timer: senses::idle_time(start), hunt: 0.0, face_x: 1.0, face_y: 0.0 };
        let (mut x, mut y) = (0.0f64, 0.0f64);
        let (mut px, mut py) = (600.0f64, 0.0f64);
        let mut alive = true;
        let mut sneaking = false;
        println!("G life {} {}", life, start);
        for _step in 0..400 {
            if pick(&mut rng, 24) == 0 {
                // the player is somewhere else: near, far, behind
                let far = if pick(&mut rng, 3) == 0 { 2000.0 } else { 350.0 };
                px = x + ((rng.next_f32() as f64) - 0.5) * 2.0 * far;
                py = y + ((rng.next_f32() as f64) - 0.5) * 2.0 * far;
            }
            if pick(&mut rng, 80) == 0 {
                alive = !alive;
            }
            if pick(&mut rng, 40) == 0 {
                sneaking = !sneaking;
            }
            // (the game never lets the two overlap; on the very spot the original turns east, which nothing depends on)
            if flat(x, y, px, py) < 32.0 {
                px += 200.0;
            }
            let mut noise: Option<(f64, f64, f64)> = None;
            if pick(&mut rng, 30) == 0 {
                let r = 50.0 + (rng.next_f32() as f64) * 600.0;
                noise = Some((x + ((rng.next_f32() as f64) - 0.5) * 900.0, y + ((rng.next_f32() as f64) - 0.5) * 900.0, r));
            }
            let roll1 = dice(&mut rng);
            let roll2 = dice(&mut rng);
            let sees = alive && senses::in_view(px - x, py - y, b.face_x, b.face_y, senses::sight_range(sneaking, 1.0));
            let seen_at = if sees { Some((px, py)) } else { None };
            let heard = match noise {
                Some(n) => {
                    if senses::hears(flat(x, y, n.0, n.1), n.2, 1.0, false) {
                        Some((n.0, n.1))
                    } else {
                        None
                    }
                }
                None => None,
            };
            let prey = if alive { Some((px, py)) } else { None };
            let (mx, my) = senses::think(&mut b, x, y, seen_at, heard, prey, 75.0, dt, roll1, roll2);
            x += mx;
            y += my;
            let (nx, ny, nr) = match noise {
                Some(n) => n,
                None => (0.0, 0.0, 0.0),
            };
            println!("G step {} {} {} {} {} {} {} {} {} {} {} {}", px, py, alive, sneaking, nx, ny, nr, roll1, roll2, mind_word(b.mind), x, y);
        }
    }
}

// ---- stress -------------------------------------------------------------------------------------------------------------

// Times Survival::step over `steps` frames; with `count` zombies spawned round a player indoors, all after it. Shots ring now and then.
fn timed(count: u32, steps: u32) -> (f64, f64, f64, usize) {
    let mut g = quiet();
    idle(&mut g, 900);
    // stand inside an open house, so that the hunters have doors to find
    let mut inside: Option<(f64, f64, f64)> = None;
    for i in 0..g.world.slots.len() {
        let chunk = &g.world.slots[i];
        for k in 0..chunk.open.len() {
            let h = &chunk.open[k];
            if inside.is_none() && flat(h.cx, h.cy, g.ch.x, g.ch.y) < 1500.0 {
                if let Some((x, y)) = spot(h) {
                    inside = Some((x, y, h.floor_z(0)));
                }
            }
        }
    }
    if let Some((x, y, z)) = inside {
        g.ch.x = x;
        g.ch.y = y;
        g.ch.z = z;
    }
    survival_mut(&mut g).foes.list.clear();
    let mut rng = Rng::new(9);
    let mut n = 0;
    while n < count {
        let a = rng.next_f32() * 6.283185;
        let d = 150.0 + 1200.0 * (rng.next_f32() as f64);
        let x = g.ch.x + (cos(a) as f64) * d;
        let y = g.ch.y + (sin(a) as f64) * d;
        if inside_closed(&g, x, y, 20.0) || !g.world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
            continue;
        }
        // all of them after the player: the dearest case
        spawn(&mut g, x, y, a, Mind::Hunt, true);
        n += 1;
    }
    let mut total = 0.0;
    let mut worst = 0.0;
    let mut times: Vec<f64> = Vec::new();
    for f in 0..steps {
        let i = input(0, 0);
        g.update(&i);
        if f % 45 == 0 {
            let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
            survival_mut(&mut g).foes.noise(x, y, z, senses::NOISE_SHOT);
        }
        let start = Instant::now();
        g.update_horde(&i);
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        total += ms;
        if ms > worst {
            worst = ms;
        }
        let mut k = 0;
        while k < times.len() && times[k] < ms {
            k += 1;
        }
        times.insert(k, ms);
        survival_mut(&mut g).needs = Needs::new();
        survival_mut(&mut g).dead = false;
    }
    let mut busy = 0;
    for i in 0..survival(&g).foes.list.len() {
        let z = survival(&g).foes.list[i];
        if z.alive() && (z.mind == Mind::Chase || z.mind == Mind::Hunt || z.mind == Mind::Investigate || z.act != Move::Free) {
            busy += 1;
        }
    }
    println!("      {} awake at the end, {} of them after somebody", survival(&g).foes.awake(), busy);
    (total / steps as f64, times[times.len() * 99 / 100], worst, survival(&g).foes.awake())
}

// Times Survival::step while the player is carried across country at a car's pace: chunks are planned and residents come and go.
fn travelled(steps: u32) -> (f64, f64, f64) {
    let mut g = quiet();
    idle(&mut g, 600);
    let mut total = 0.0;
    let mut worst = 0.0;
    let mut times: Vec<f64> = Vec::new();
    for _f in 0..steps {
        let i = input(0, 0);
        g.ch.x += 7.5;
        g.ch.y += 3.0;
        g.ch.z = g.world.footing(g.ch.x, g.ch.y);
        g.update(&i);
        let start = Instant::now();
        g.update_horde(&i);
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        total += ms;
        if ms > worst {
            worst = ms;
        }
        let mut k = 0;
        while k < times.len() && times[k] < ms {
            k += 1;
        }
        times.insert(k, ms);
        survival_mut(&mut g).needs = Needs::new();
        survival_mut(&mut g).dead = false;
    }
    println!("      {} awake and {} waiting at the end", survival(&g).foes.awake(), survival(&g).foes.stored);
    (total / steps as f64, times[times.len() * 99 / 100], worst)
}

// The dearest hearing: 120 idle zombies so far from a shot that each needs a line to it to know whether a wall muffles it.
fn listening(rounds: u32) -> (f64, f64) {
    let mut g = quiet();
    idle(&mut g, 600);
    survival_mut(&mut g).foes.list.clear();
    let mut rng = Rng::new(31);
    let (px, py) = (g.ch.x, g.ch.y);
    let mut n = 0;
    while n < 120 {
        let a = rng.next_f32() * 6.283185;
        let d = senses::NOISE_SHOT * (0.66 + 0.33 * rng.next_f32() as f64);
        let x = px + (cos(a) as f64) * d;
        let y = py + (sin(a) as f64) * d;
        if inside_closed(&g, x, y, 20.0) {
            continue;
        }
        spawn(&mut g, x, y, a, Mind::Idle, false);
        n += 1;
    }
    let mut total = 0.0;
    let mut worst = 0.0;
    for _r in 0..rounds {
        for i in 0..survival(&g).foes.list.len() {
            survival_mut(&mut g).foes.list[i].mind = Mind::Idle;
            survival_mut(&mut g).foes.list[i].timer = 100.0;
        }
        let i = input(0, 0);
        g.update(&i);
        let floor = g.ch.z;
        survival_mut(&mut g).foes.noise(px, py, floor, senses::NOISE_SHOT);
        let start = Instant::now();
        g.update_horde(&i);
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        total += ms;
        if ms > worst {
            worst = ms;
        }
        survival_mut(&mut g).needs = Needs::new();
    }
    (total / rounds as f64, worst)
}

// `count` zombies round the player all killed in one step: the dearest frames of the two seconds in which their bodies fall.
fn pile(count: u32) -> (f64, f64, f64, usize) {
    let mut g = quiet();
    idle(&mut g, 900);
    survival_mut(&mut g).foes.list.clear();
    for n in 0..count {
        let a = 6.283185 * (n as f32) / (count as f32);
        let d = 120.0 + 60.0 * ((n % 4) as f64);
        let (x, y) = (g.ch.x + d * cos(a) as f64, g.ch.y + d * sin(a) as f64);
        spawn(&mut g, x, y, a, Mind::Idle, false);
    }
    let (px, py) = (g.ch.x, g.ch.y);
    if let Some(s) = g.survival.as_mut() {
        for n in 0..s.foes.list.len() {
            s.hurt_zombie(&g.world, n, 1000.0, false, px, py, 0.0, 30.0);
        }
    }
    let mut total = 0.0;
    let mut first = 0.0; // the step that makes them
    let mut worst = 0.0f64; // of the others
    let mut most = 0;
    for f in 0..120 {
        let i = input(0, 0);
        g.update(&i);
        let start = Instant::now();
        g.update_horde(&i);
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        total += ms;
        if f == 0 {
            first = ms;
        } else {
            worst = worst.max(ms);
        }
        let mut moving = 0;
        for k in 0..survival(&g).foes.dolls.len() {
            if survival(&g).foes.dolls[k].awake {
                moving += 1;
            }
        }
        most = moving.max(most);
    }
    (total / 120.0, first, worst, most)
}

fn stress() {
    for n in [10, 40] {
        let (mean, first, worst, most) = pile(n);
        println!("{} bodies falling: mean {:.3} ms, the first step {:.3} ms, worst after it {:.3} ms", most, mean, first, worst);
    }
    let (mean, worst) = listening(300);
    println!("a shot, 120 listen: mean {:.3} ms in that step, worst {:.3} ms", mean, worst);
    let (mean, p99, worst) = travelled(3600);
    println!("travelling:        mean {:.3} ms, 99th percentile {:.3} ms, worst {:.3} ms", mean, p99, worst);
    let (mean, p99, worst, _n) = timed(0, 1800);
    println!("residents only:    mean {:.3} ms, 99th percentile {:.3} ms, worst {:.3} ms", mean, p99, worst);
    let (mean, p99, worst, _n) = timed(120, 1800);
    println!("120 more spawned:  mean {:.3} ms, 99th percentile {:.3} ms, worst {:.3} ms", mean, p99, worst);
}

// The other things this binary does when asked (main calls it first).
pub fn modes() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 {
        if args[1] == "golden" {
            golden();
            std::process::exit(0);
        }
        if args[1] == "falls" {
            let mut c = Check::new();
            check_ragdoll(&mut c);
            check_far(&mut c);
            std::process::exit(if c.failures == 0 { 0 } else { 1 });
        }
        if args[1] == "stress" {
            stress();
            std::process::exit(0);
        }
    }
}
