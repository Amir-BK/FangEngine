// The foes slice's checks: who lives where, what they see and hear, their attack and how to dodge it, walls and doors, the car, the
// dead. Two arguments run something else instead (modes):
//   golden   prints the senses and tables on seeded random cases, for tools/golden/survival-foes.mjs to compare with the JavaScript
//   stress   times Survival::step with 120 zombies awake round a player in a town

use std::time::Instant;

use fang::host::{KEY_C, KEY_RESTART, KEY_THRUST, KEY_UP};
use fang::math::{atan2, cos, sin};
use fang::rng::Rng;
use survival::foe;
use survival::needs::Needs;
use survival::night;
use survival::senses::{self, Brain, Mind};
use worldlib::game::Game;
use worldlib::housewalk::{to_world, HouseWalk};
use worldlib::obstacle::KIND_BOX;
use worldlib::survive::EventKind;
use worldlib::survive_foes::{Body, Move, Zombie, INDOORS, INDOORS_WAITING};

use crate::harness::{frame, input, new_game, report, seen, survival, survival_mut, Check};

// ---- helpers --------------------------------------------------------------------------------------------------------------

fn flat(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    ((bx - ax) * (bx - ax) + (by - ay) * (by - ay)).sqrt()
}

// The yaw that looks along (dx, dy).
fn yaw_to(dx: f64, dy: f64) -> f32 {
    atan2(-(dx as f32), -(dy as f32))
}

fn find(g: &Game, id: u32) -> Option<Zombie> {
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

fn spawn(g: &mut Game, x: f64, y: f64, yaw: f32, mind: Mind, pack: bool) -> u32 {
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
            g.world.collide_circle(&mut x, &mut y, 25.0, ground, &mut scratch);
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
            if done || o.kind != KIND_BOX || !o.house || g.world.opened(&o) || flat(o.x, o.y, g.ch.x, g.ch.y) < 700.0 {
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
            if done || o.kind != KIND_BOX || !o.house || g.world.opened(&o) || flat(o.x, o.y, g.ch.x, g.ch.y) > 1500.0 {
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

// Zombies that hunt somebody inside walk round the house and in by a door.
fn check_doors(c: &mut Check) {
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
            survival_mut(&mut g).foes.list.clear();
            g.ch.x = x;
            g.ch.y = y;
            g.ch.z = floor;
            let id = spawn(&mut g, fx, fy, 0.0, Mind::Hunt, true);
            let mut arrived = false;
            for _t in 0..1800 {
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
            }
            g.ch.x = home.0;
            g.ch.y = home.1;
            g.ch.z = home.2;
            idle(&mut g, 2);
        }
    }
    println!("      hunted into the house: {} of {}", got_in, tried);
    c.line(tried >= 8 && got_in * 4 >= tried * 3, "a hunter comes round the house and in by a door");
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

// Many hunters in a town: nobody ends up inside a closed house.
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
        if inside_closed(&g, x, y, 25.0) || !g.world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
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
                if inside_closed(&g, z.x, z.y, -4.0) {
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
    c.line(inside == 0, "none walks through a closed house");
    c.line(arrived >= 30, "most find their way past houses, trees and each other");
}

fn inside_closed(g: &Game, x: f64, y: f64, m: f64) -> bool {
    for i in 0..g.world.slots.len() {
        let chunk = &g.world.slots[i];
        if !chunk.live {
            continue;
        }
        for k in 0..chunk.obs.len() {
            let o = chunk.obs[k];
            if o.kind == KIND_BOX && o.house && !g.world.opened(&o) {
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
}

// A spot on each of the two lower floors of a house, away from the stair and well apart.
fn two_floors(h: &HouseWalk) -> Option<((f64, f64, f64), (f64, f64, f64))> {
    let mut rng = Rng::new(5);
    let mut up: Option<(f64, f64, f64)> = None;
    for _n in 0..400 {
        let a = h.a0 + 30.0 + (rng.next_f32() as f64) * (h.a1 - h.a0 - 60.0);
        let f = h.f0 + 30.0 + (rng.next_f32() as f64) * (h.f1 - h.f0 - 60.0);
        let mut near_stair = false;
        for i in 0..h.stairs.len() {
            let b = h.stairs[i].b;
            if a > b.a0 - 30.0 && a < b.a1 + 30.0 && f > b.f0 - 30.0 && f < b.f1 + 30.0 {
                near_stair = true;
            }
        }
        let k = if up.is_none() { 1 } else { 0 };
        let (mut x, mut y) = to_world(&h.spec, a, f);
        let z = h.floor_z(k);
        if near_stair || h.push(&mut x, &mut y, 16.0, z) || !h.indoors(x, y, z + 30.0) {
            continue;
        }
        match up {
            None => up = Some((x, y, z)),
            Some(u) => {
                if flat(u.0, u.1, x, y) > 150.0 {
                    return Some(((x, y, z), u));
                }
            }
        }
    }
    None
}

// A hunter downstairs finds the stair to somebody upstairs.
fn check_stairs(c: &mut Check) {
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
            if h.storeys > 1 && floors.len() < 4 && flat(h.cx, h.cy, g.ch.x, g.ch.y) < 2200.0 {
                if let Some(pair) = two_floors(h) {
                    floors.push(pair);
                }
            }
        }
    }
    let mut got = 0;
    for n in 0..floors.len() {
        let (down, up) = floors[n];
        survival_mut(&mut g).foes.list.clear();
        g.ch.x = up.0;
        g.ch.y = up.1;
        g.ch.z = up.2;
        let id = spawn(&mut g, down.0, down.1, 0.0, Mind::Hunt, true);
        survival_mut(&mut g).foes.list[0].z = down.2;
        for _t in 0..1800 {
            frame(&mut g, &input(0, 0));
            survival_mut(&mut g).needs = Needs::new();
            survival_mut(&mut g).dead = false;
            let z = get(&g, id);
            if (z.z - g.ch.z).abs() < 30.0 && flat(z.x, z.y, g.ch.x, g.ch.y) < 80.0 {
                got += 1;
                break;
            }
        }
    }
    println!("      hunted up the stairs: {} of {}", got, floors.len());
    c.line(floors.len() > 0 && got == floors.len(), "a hunter climbs the stair to somebody upstairs");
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

pub fn run(c: &mut Check) {
    check_life(c);
    check_senses(c);
    check_noise_wall(c);
    check_noise_order(c);
    check_dawn(c);
    check_lunge(c);
    check_doors(c);
    check_stairs(c);
    check_indoors(c);
    check_walls(c);
    check_population(c);
    check_car(c);
    check_stealth_and_pack(c);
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

fn stress() {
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
        if args[1] == "stress" {
            stress();
            std::process::exit(0);
        }
    }
}
