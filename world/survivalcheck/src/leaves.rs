// The open doors of tall cupboards (worldlib's survive_leaf.rs): who stands where a leaf comes to stand is moved clear of it, stays in the
// house and in reach, and can walk away.

use fang::host::{KEY_DOWN, KEY_UP};
use fang::math::Vec3;
use survival::weapon;
use worldlib::game::Game;
use worldlib::leaf::Leaf;
use worldlib::survive_leaf::CLEAR;

use crate::cabin::{calm, put};
use crate::fight::arm;
use crate::harness::{new_game, survival, survival_mut, Check};

struct Case {
    house: (i64, i64),
    key: u32,
    mid: (f64, f64),
    way: (f64, f64),
    z: f64,
    deep: f64,
    leaves: Vec<Leaf>,
}

fn nearest(leaves: &Vec<Leaf>, x: f64, y: f64) -> f64 {
    let mut near = 1.0e12f64;
    for l in leaves.iter() {
        let (ax, ay) = l.off(x, y);
        near = near.min((ax * ax + ay * ay).sqrt());
    }
    near
}

const HELD: [u8; 10] = [weapon::HATCHET, weapon::BAT, weapon::RIFLE, weapon::PISTOL, weapon::KNIFE, weapon::FIRE_AXE, weapon::SHOTGUN, weapon::SLEDGE, weapon::FISTS, weapon::SMG];

// How far what one strikes with reaches from the fist, metres (as posecheck has it).
fn haft(w: u8) -> f32 {
    match w {
        weapon::BAT => 0.7,
        weapon::HATCHET => 0.33,
        weapon::FIRE_AXE => 0.66,
        weapon::SLEDGE => 0.68,
        _ => 0.22,
    }
}

// Does the line from a to b (x, y, height) go through one of these leaves?
fn through(leaves: &Vec<Leaf>, a: [f64; 3], b: [f64; 3]) -> bool {
    leaves.iter().any(|l| {
        let (dx, dy) = (l.b.0 - l.a.0, l.b.1 - l.a.1);
        let side = |p: [f64; 3]| (p[0] - l.a.0) * dy - (p[1] - l.a.1) * dx;
        let (s, e) = (side(a), side(b));
        if s * e >= 0.0 {
            return false;
        }
        let t = s / (s - e);
        let along = ((a[0] + (b[0] - a[0]) * t - l.a.0) * dx + (a[1] + (b[1] - a[1]) * t - l.a.1) * dy) / (dx * dx + dy * dy);
        along > 0.0 && along < 1.0 && a[2] + (b[2] - a[2]) * t < l.top
    })
}

// Are the arms, and is what is in the hand, through a leaf?
fn poked(g: &mut Game, leaves: &Vec<Leaf>, w: u8) -> (bool, bool) {
    let (x, y) = (g.ch.x, g.ch.y);
    let m = g.ch.pose(x, y);
    let at = |bone: usize, up: f32| {
        let p = m.transform_point(g.ch.bones()[bone].transform_point(Vec3::new(0.0, up, 0.0)));
        [x + p.x as f64 * 100.0, y + p.z as f64 * 100.0, p.y as f64 * 100.0]
    };
    let mut arms = false;
    for shoulder in [7, 11] {
        let (a, b, c, d) = (at(shoulder, 0.0), at(shoulder + 1, 0.0), at(shoulder + 2, 0.0), at(shoulder + 2, 0.09));
        arms = arms || through(leaves, a, b) || through(leaves, b, c) || through(leaves, c, d);
    }
    let upm = g.ch.units_per_metre() as f64;
    let held = match survival(g).fight.held {
        Some(h) if weapon::def(w).gun => through(leaves, h.at, h.muzzle()),
        Some(h) => {
            let far = haft(w) as f64 * upm;
            let f = h.forward.normalized();
            through(leaves, h.at, [h.at[0] + f.x as f64 * far, h.at[1] + f.z as f64 * far, h.at[2] + f.y as f64 * far])
        }
        None => false,
    };
    (arms, held)
}

pub fn run(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).director.on = false;
    g.world.set_rich(true);
    calm(&mut g, 0, 0, 0.0, 240);
    let mut list = Vec::new();
    for h in survival(&g).loot.shelves.houses.iter() {
        let mut here = 0;
        for o in h.openings.iter() {
            let mut leaves = Vec::new();
            o.leaves(&mut leaves);
            if !leaves.is_empty() && here < 6 && list.len() < 90 {
                here += 1;
                let f = o.handle();
                let deep = (f.0 - o.cx) * o.fx + (f.1 - o.cy) * o.fy;
                list.push(Case { house: (h.hx, h.hy), key: o.key, mid: (o.cx, o.cy), way: (o.fx, o.fy), z: o.z, deep: deep, leaves: leaves });
            }
        }
    }
    let mut behind = 0;
    let (mut looks, mut arms, mut held) = ([0; HELD.len()], [0; HELD.len()], [0; HELD.len()]);
    let (mut tried, mut inside, mut still, mut close, mut out, mut lost, mut walked, mut far) = (0, 0, 0, 0, 0, 0, 0, 0.0f64);
    for p in list.iter() {
        for side in [-24.0, -16.0, -8.0, 0.0, 8.0, 16.0, 24.0] {
            for away in [16.0, 24.0, 32.0] {
                survival_mut(&mut g).loot.shelves.opened.clear();
                let v = p.deep + away;
                let (x, y) = (p.mid.0 - p.way.1 * side + p.way.0 * v, p.mid.1 + p.way.0 * side + p.way.1 * v);
                let (mut fx, mut fy) = (x, y);
                if g.world.collide_circle(&mut fx, &mut fy, 13.0, p.z, &mut Vec::new()) || !g.world.indoors(x, y, p.z + 30.0) {
                    continue; // (something else stands there)
                }
                put(&mut g, x, y, -p.way.0, -p.way.1);
                g.ch.z = p.z;
                calm(&mut g, 0, 0, 0.0, 30);
                let (x0, y0) = (g.ch.x, g.ch.y);
                if !survival(&g).player.indoors || (g.ch.z - p.z).abs() > 3.0 || (x0 - x).abs() + (y0 - y).abs() > 6.0 {
                    continue;
                }
                let k = tried as usize % HELD.len();
                arm(&mut g, HELD[k]);
                tried += 1;
                let was = nearest(&p.leaves, x0, y0);
                inside += (was < CLEAR - 0.5) as i32;
                survival_mut(&mut g).loot.shelves.opened.push((p.house.0, p.house.1, p.key));
                calm(&mut g, 0, 0, 0.0, 60);
                let now = nearest(&p.leaves, g.ch.x, g.ch.y);
                // (the camera in front of the leaves too)
                let (eye, lens) = ([g.ch.x, g.ch.y, g.ch.z + 44.0], [g.cam.x, g.cam.y, g.cam.alt]);
                behind += (g.world.leaf_way(eye, lens) < 1.0) as i32;
                still += (now < CLEAR - 0.5) as i32;
                close += (now < CLEAR - 0.5 && now < was + 0.5 && was < 8.0) as i32;
                far = far.max(((g.ch.x - x0) * (g.ch.x - x0) + (g.ch.y - y0) * (g.ch.y - y0)).sqrt());
                out += (!survival(&g).player.indoors || (g.ch.z - p.z).abs() > 3.0) as i32;
                // what E would work before one is the piece still, or what lies in it
                let near = survival(&g).use_prompt().is_some();
                lost += !near as i32;
                // whichever way one turns there
                let yaw = g.boom.yaw;
                for n in 0..8 {
                    g.boom.yaw = yaw + n as f32 * 0.7854;
                    calm(&mut g, 0, 0, 0.0, 40);
                    let (a, h) = poked(&mut g, &p.leaves, HELD[k]);
                    looks[k] += 1;
                    arms[k] += a as i32;
                    held[k] += h as i32;
                }
                g.boom.yaw = yaw;
                calm(&mut g, 0, 0, 0.0, 40);
                // and away again, back or forth
                let (x1, y1) = (g.ch.x, g.ch.y);
                calm(&mut g, KEY_DOWN, 0, 0.0, 40);
                let mut went = (g.ch.x - x1).abs() + (g.ch.y - y1).abs();
                if went < 12.0 {
                    calm(&mut g, KEY_UP, 0, 0.0, 40);
                    went = (g.ch.x - x1).abs() + (g.ch.y - y1).abs();
                }
                walked += (went >= 12.0) as i32;
            }
        }
    }
    let (all, pokes) = (looks.iter().sum::<i32>(), arms.iter().sum::<i32>() + held.iter().sum::<i32>());
    println!("      {} tall cupboards, {} places before them; a leaf comes to stand in the body at {}, after it at {} ({} as deep as before); moved {:.0} at most; nothing for E at {}; walked off from {}", list.len(), tried, inside, still, close, far, lost, walked);
    for k in 0..HELD.len() {
        println!("      weapon {:2}: of {} looks an arm through the door {}, what it holds {}", HELD[k], looks[k], arms[k], held[k]);
    }
    c.line(list.len() >= 10 && inside >= 40 && still * 10 <= inside, "who stands where a tall cupboard's door comes to stand is moved clear of it");
    c.line(all > 2000 && pokes * 500 <= all, &format!("neither an arm nor what it holds comes through the door, whichever way one turns ({} of {} looks)", pokes, all));
    c.line(behind == 0, &format!("and the camera is not behind the door ({} times)", behind));
    c.line(out == 0 && far < 30.0, "not out of the house, and not far");
    c.line(lost * 20 <= tried, "and what is in it stays in reach");
    c.line(walked * 50 >= tried * 49, "nobody is held by an open door");
}
