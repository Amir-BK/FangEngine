// What the hands hold, and the arms, against everything that is solid: one walks up to it until it stops one, turns round there with each
// weapon, and what is in the thing or beyond it is measured. The map of it for docs/design/arms.md.

use fang::host::{BUTTON_LEFT, BUTTON_RIGHT, KEY_UP};
use fang::math::{cos, sin, Vec3};
use survival::weapon;
use worldlib::game::Game;
use worldlib::obstacle::{Obstacle, KIND_BOX, KIND_CAR, KIND_FENCE, KIND_ROCK, KIND_STAND, KIND_TRUNK};

use crate::cabin::{calm, put};
use crate::fight::arm;
use crate::harness::{new_game, survival, survival_mut, Check};

const HELD: [u8; 8] = [weapon::HATCHET, weapon::BAT, weapon::SLEDGE, weapon::KNIFE, weapon::PISTOL, weapon::SMG, weapon::SHOTGUN, weapon::MOSIN];
const NAMES: [&str; 8] = ["hatchet", "bat", "sledge", "knife", "pistol", "smg", "shotgun", "mosin"];
const WAYS: usize = 6;
const WAY: [&str; WAYS] = ["at rest", "aimed", "reloading", "a blow", "on back", "sights"];
const THINGS: [&str; 8] = ["house wall", "shut door", "furniture, frame, open door", "own wall", "car", "fence", "trunk, rock", "other"];

// Where the way from a to b first comes into something solid (0..1), and what that is; 2 if nowhere.
fn into(g: &Game, a: [f64; 3], b: [f64; 3], near: &Vec<Obstacle>) -> (f64, usize) {
    let mut best = (2.0f64, 7usize);
    let mut take = |t: f64, k: usize| {
        if t < 1.0 && t < best.0 - 1.0e-6 {
            best = (t, k);
        }
    };
    for s in g.world.slots.iter().filter(|s| s.live) {
        for h in s.open.iter() {
            if (h.cx - a[0]).abs() < h.reach + 100.0 && (h.cy - a[1]).abs() < h.reach + 100.0 {
                take(h.sight_walls(a, b), 0);
                take(h.sight(a, b), 1);
            }
        }
    }
    take(g.world.blocks.enter(a, b, 0.0).0, 3);
    take(g.world.things_way(a, b), 2);
    for n in 0..13 {
        let t = n as f64 / 12.0;
        let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
        for o in near.iter() {
            if o.sphere_hit(p[0], p[1], p[2], 0.05).is_some() {
                take((t - 0.001).max(0.0), match o.kind { KIND_CAR => 4, KIND_FENCE => 5, KIND_TRUNK | KIND_ROCK => 6, _ => 7 });
            }
        }
    }
    best
}

// How long a piece of the arms, and of what is in the hand, is in something or beyond it (game units), and in what.
fn poked(g: &mut Game, w: u8, near: &Vec<Obstacle>) -> [(f64, usize); 2] {
    let (x, y) = (g.ch.x, g.ch.y);
    let m = g.ch.pose(x, y);
    let at = |bone: usize, up: f32| {
        let p = m.transform_point(g.ch.bones()[bone].transform_point(Vec3::new(0.0, up, 0.0)));
        [x + p.x as f64 * 100.0, y + p.z as f64 * 100.0, p.y as f64 * 100.0]
    };
    let mut lines: [Vec<Vec<[f64; 3]>>; 2] = [Vec::new(), Vec::new()];
    for s in [7, 11] {
        lines[0].push(vec![at(s, 0.0), at(s + 1, 0.0), at(s + 2, 0.0), at(s + 2, 0.09)]);
    }
    let upm = g.ch.units_per_metre() as f64;
    if let Some(h) = survival(g).fight.held {
        let f = h.forward.normalized();
        let far = worldlib::strikes::long(w) as f64 * upm;
        let end = if weapon::def(w).gun { h.muzzle() } else { [h.at[0] + f.x as f64 * far, h.at[1] + f.z as f64 * far, h.at[2] + f.y as f64 * far] };
        // (from the chest, so that a fist beyond the wall already counts with all it holds)
        lines[1].push(vec![[x, y, h.at[2].max(g.ch.z + 20.0)], h.at, end]);
    }
    let mut out = [(0.0, 7), (0.0, 7)];
    for k in 0..2 {
        for l in lines[k].iter() {
            let mut gone = 0.0;
            let mut what = 7;
            for i in 1..l.len() {
                let len = ((l[i][0] - l[i - 1][0]).powi(2) + (l[i][1] - l[i - 1][1]).powi(2) + (l[i][2] - l[i - 1][2]).powi(2)).sqrt();
                let own = if k == 1 && i == 1 { 0.0 } else { len };
                if gone > 0.0 {
                    gone += own;
                    continue;
                }
                let (t, n) = into(g, l[i - 1], l[i], near);
                if t < 1.0 {
                    gone = (own * (1.0 - t)).max(0.01);
                    what = n;
                }
            }
            if gone > out[k].0 {
                out[k] = (gone, what);
            }
        }
    }
    out
}

struct Tally {
    looks: [[u32; WAYS]; 8],                // by weapon and what it is doing
    arms: [[u32; WAYS]; 8],
    held: [[u32; WAYS]; 8],
    seen: [[u32; WAYS]; 8],                 // and of those that show: the figure is drawn
    long: [[Vec<f64>; WAYS]; 8],
    things: [[u32; 8]; 2],                  // arms, held: in what
    sites: [u32; 8],
    turns: [[u32; 2]; 8], // looks at so many eighths of a turn from facing it, and those with what it holds in something
    bare: [u32; 2], // the camera so near that the figure is not drawn (look.frag), and of those what it holds is
}

fn note(g: &mut Game, t: &mut Tally, k: usize, way: usize, q: usize, near: &Vec<Obstacle>) {
    let mut p = poked(g, HELD[k], near);
    if way == 4 {
        let back = survival(g).fight.slung.clone();
        if back.is_empty() {
            return;
        }
        p[1] = (0.0, 7);
        for h in back.iter() {
            let f = h.forward.normalized();
            let stock = [h.at[0] - f.x as f64 * 9.5, h.at[1] - f.z as f64 * 9.5, h.at[2] - f.y as f64 * 9.5];
            let len = |a: [f64; 3], b: [f64; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
            for end in [stock, h.muzzle()] {
                let (s, n) = into(g, h.at, end, near);
                if s < 1.0 && (1.0 - s) * len(h.at, end) > p[1].0 {
                    p[1] = ((1.0 - s) * len(h.at, end), n);
                }
            }
        }
    }
    let far = ((g.cam.x - g.ch.x).powi(2) + (g.cam.y - g.ch.y).powi(2) + (g.cam.alt - g.ch.z - 42.0).powi(2)).sqrt();
    if far < 50.0 && way != 5 && !g.boom.close {
        t.bare[0] += 1;
        t.bare[1] += !survival(g).fight.unseen as u32;
    }
    t.looks[k][way] += 1;
    if way != 3 && way != 4 {
        t.turns[q][0] += 1;
        t.turns[q][1] += (p[1].0 > 0.5) as u32;
    }
    t.arms[k][way] += (p[0].0 > 0.5) as u32;
    let shown = !g.boom.close && !survival(g).fight.unseen;
    if p[0].0 > 0.5 {
        t.things[0][p[0].1] += 1;
    }
    if p[1].0 > 0.5 {
        t.held[k][way] += 1;
        t.seen[k][way] += shown as u32;
        t.long[k][way].push(p[1].0 * 3.0);
        t.things[1][p[1].1] += 1;
    }
}

// One stands before something: round once with a weapon.
fn site(g: &mut Game, t: &mut Tally, n: usize, yaw: f32) {
    let k = n % HELD.len();
    arm(g, HELD[k]);
    if HELD[k] == weapon::KNIFE {
        survival_mut(g).command("give", "shotgun 1");
        survival_mut(g).command("give", "mosin 1");
    }
    let gun = weapon::def(HELD[k]).gun;
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    let mut near = Vec::new();
    g.world.obstacles_near(x, y, 60.0, &mut near);
    near.retain(|o| o.kind != KIND_BOX);
    for o in near.iter_mut() {
        o.crown_r = 0.0;
    }
    for q in 0..8 {
        g.boom.yaw = yaw + q as f32 * 0.7854;
        calm(g, 0, 0, 0.0, 40);
        note(g, t, k, 0, q, &near);
        note(g, t, k, 4, q, &near);
        if gun {
            calm(g, 0, BUTTON_RIGHT, 0.0, 30);
            note(g, t, k, 1, q, &near);
            calm(g, 0, 0, 0.0, 30);
            survival_mut(g).fight.reloading = HELD[k];
            survival_mut(g).fight.reload_left = 1.6;
            calm(g, 0, 0, 0.0, 20);
            if survival(g).fight.reload_left > 0.0 {
                note(g, t, k, 2, q, &near);
            }
            survival_mut(g).fight.reload_left = 0.0;
            g.sights_on = true;
            crate::sights::raise(g);
            if g.boom.sights >= 1.0 {
                note(g, t, k, 5, q, &near);
            }
            survival_mut(g).sights.up = false;
            g.sights_on = false;
            calm(g, 0, 0, 0.0, 20);
        } else if q == 0 {
            calm(g, 0, BUTTON_LEFT, 0.0, 1);
            for _i in 0..5 {
                calm(g, 0, 0, 0.0, 4);
                note(g, t, k, 3, q, &near);
            }
            calm(g, 0, 0, 0.0, 40);
        }
    }
    if (g.ch.x - x).abs() + (g.ch.y - y).abs() > 6.0 || (g.ch.z - z).abs() > 6.0 {
        println!("      (moved while turning by {:.0})", (g.ch.x - x).abs() + (g.ch.y - y).abs());
    }
}

// Walks from here until something stops one. False if nothing does.
fn walk_up(g: &mut Game) -> bool {
    for _n in 0..14 {
        let (x, y) = (g.ch.x, g.ch.y);
        calm(g, KEY_UP, 0, 0.0, 10);
        if (g.ch.x - x).abs() + (g.ch.y - y).abs() < 1.5 {
            return true;
        }
    }
    false
}

pub fn run(c: &mut Check) {
    let mut g = new_game();
    g.world.set_rich(true);
    calm(&mut g, 0, 0, 0.0, 240);
    let mut t = Tally { looks: [[0; WAYS]; 8], arms: [[0; WAYS]; 8], held: [[0; WAYS]; 8], seen: [[0; WAYS]; 8], long: std::array::from_fn(|_| std::array::from_fn(|_| Vec::new())), things: [[0; 8]; 2], sites: [0; 8], turns: [[0; 2]; 8], bare: [0; 2] };
    let mut spots: Vec<(f64, f64, f64, f32, bool)> = Vec::new(); // x, y, from what height one drops, which way, and in a house
    let mut r = 17u32;
    let mut next = || {
        r = r.wrapping_mul(1664525).wrapping_add(1013904223);
        (r >> 8) as f64 / 16777216.0
    };
    let homes: Vec<(f64, f64, f64)> = g.world.slots.iter().filter(|s| s.live).flat_map(|s| s.open.iter().map(|h| (h.cx, h.cy, h.reach))).collect();
    for h in homes.iter().take(24) {
        for _n in 0..22 {
            let (x, y) = (h.0 + (next() - 0.5) * 1.7 * h.2, h.1 + (next() - 0.5) * 1.7 * h.2);
            spots.push((x, y, g.world.footing(x, y) + 20.0, (next() * 6.283) as f32, true));
        }
    }
    let things: Vec<Obstacle> = g.world.slots.iter().filter(|s| s.live).flat_map(|s| s.obs.iter().copied()).collect();
    for kind in [KIND_CAR, KIND_FENCE, KIND_TRUNK, KIND_STAND, KIND_ROCK] {
        for o in things.iter().filter(|o| o.kind == kind).take(40) {
            let way = (next() * 6.283) as f32;
            let far = o.reach().min(120.0) + 30.0;
            spots.push((o.x + sin(way) as f64 * far, o.y + cos(way) as f64 * far, 1.0e6, way, false));
        }
    }
    let mut n = 0;
    for s in spots.iter() {
        let (mut fx, mut fy) = (s.0, s.1);
        let z = g.world.stand(s.0, s.1, s.2);
        if g.world.collide_circle(&mut fx, &mut fy, 13.0, z, &mut Vec::new()) {
            continue;
        }
        put(&mut g, s.0, s.1, -(sin(s.3) as f64), -(cos(s.3) as f64));
        g.ch.z = z;
        calm(&mut g, 0, 0, 0.0, 10);
        if !walk_up(&mut g) {
            continue;
        }
        n += 1;
        let yaw = g.boom.yaw;
        t.sites[if s.4 { survival(&g).player.indoors as usize } else { 2 }] += 1;
        site(&mut g, &mut t, n, yaw);
    }
    // and in a hut of one's own, from inside and outside
    let (hx, hy) = crate::cabin::field(&g).unwrap_or((0.0, 0.0));
    let _ = crate::cabin::hut(&mut g, hx, hy, 3, survival::framing::HUNG, 0);
    for i in 0..48 {
        let way = (next() * 6.283) as f32;
        let (x, y) = if i % 2 == 0 { (hx + (next() - 0.5) * 80.0, hy + (next() - 0.5) * 80.0) } else { (hx - sin(way) as f64 * 100.0, hy - cos(way) as f64 * 100.0) };
        let yaw = if i % 2 == 0 { way } else { way + 3.14159 };
        put(&mut g, x, y, -(sin(yaw) as f64), -(cos(yaw) as f64));
        if walk_up(&mut g) {
            n += 1;
            t.sites[3] += 1;
            let yaw = g.boom.yaw;
            site(&mut g, &mut t, n, yaw);
        }
    }
    println!("      {} at the walls of one's own hut", t.sites[3]);
    println!("      {} places where something stops one: {} outside by a house, {} indoors, {} by things in the open", n, t.sites[0], t.sites[1], t.sites[2]);
    for k in 0..HELD.len() {
        for w in 0..WAYS {
            if t.looks[k][w] == 0 {
                continue;
            }
            let l = &mut t.long[k][w];
            l.sort_by(|a, b| if a < b { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater });
            let (mid, most) = (l.get(l.len() / 2).copied().unwrap_or(0.0), l.last().copied().unwrap_or(0.0));
            println!("      {:8} {:9}: {:5} looks, arm in something {:3.0} %, what it holds {:3.0} % (drawn {:3.0} %), {:3.0} cm in the middle of them, {:3.0} at most", NAMES[k], WAY[w], t.looks[k][w], 100.0 * t.arms[k][w] as f64 / t.looks[k][w] as f64, 100.0 * t.held[k][w] as f64 / t.looks[k][w] as f64, 100.0 * t.seen[k][w] as f64 / t.looks[k][w] as f64, mid, most);
        }
    }
    for q in 0..8 {
        println!("      turned {:3} degrees from it: what one holds is in something in {:3.0} % of {} looks", q * 45, 100.0 * t.turns[q][1] as f64 / t.turns[q][0].max(1) as f64, t.turns[q][0]);
    }
    for i in 0..8 {
        println!("      in {:28}: arms {:5}, what they hold {:5}", THINGS[i], t.things[0][i], t.things[1][i]);
    }
    c.line(n > 150, "enough places looked at");
    // a gun comes back or goes up where there is no room (survive_room.rs); what is left is where the body itself is in the open front of a
    // piece of furniture
    for k in (0..HELD.len()).filter(|&k| weapon::def(HELD[k]).gun) {
        for w in [0, 1, 2, 5] {
            c.line(t.held[k][w] * 25 <= t.looks[k][w], &format!("{} {}: in something in {} of {} looks", NAMES[k], WAY[w], t.held[k][w], t.looks[k][w]));
        }
    }
    // and what one strikes with is drawn in, and stopped (survive_swing.rs)
    for k in (0..HELD.len()).filter(|&k| !weapon::def(HELD[k]).gun) {
        for w in [0, 3] {
            c.line(t.held[k][w] * 20 <= t.looks[k][w], &format!("{} {}: in something in {} of {} looks", NAMES[k], WAY[w], t.held[k][w], t.looks[k][w]));
        }
    }
    c.line(t.bare[0] > 20 && t.bare[1] == 0, &format!("where the figure is not drawn nothing it holds hangs in the air ({} of {} looks)", t.bare[1], t.bare[0]));
}
