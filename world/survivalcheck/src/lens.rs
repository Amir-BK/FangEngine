// lens - the camera behind the player keeps out of walls, doors, ceilings and tall furniture, wherever one can stand in and round the
// houses near the start (Boom::update; housewalk.rs, HouseWalk::enter). The picture is cut open when a surface is nearer to the camera
// than the corners of its near plane.

use fang::math::{atan2, cos, sin, PI};
use worldlib::character::{Boom, LEVEL_TILT};
use worldlib::doors::DoorAt;
use worldlib::game::Game;
use worldlib::obstacle::Obstacle;
use worldlib::housewalk::{to_local, to_world, Block, HouseWalk};

use crate::harness::{frame, input, new_game, set_all_doors, survival, survival_mut, Check};

pub const BODY: f64 = 12.0;
const GRID: f64 = 28.0; // game units between the places tried
const NEAR: f64 = 5.0; // the near plane's distance, and half its width and height at 16 to 9
const WIDE: f64 = 5.2;
const HIGH: f64 = 2.9;

// How far a point is from a box, 0 in it.
pub fn gap(b: &Block, a: f64, f: f64, z: f64) -> f64 {
    let ea = a - a.max(b.a0).min(b.a1);
    let ef = f - f.max(b.f0).min(b.f1);
    let ez = z - z.max(b.z0).min(b.z1);
    (ea * ea + ef * ef + ez * ez).sqrt()
}

// The nearest thing of the house to a point: how far, and what.
pub fn nearest(h: &HouseWalk, a: f64, f: f64, z: f64) -> (f64, usize) {
    let mut best = (1.0e9, 0);
    let mut take = |b: &Block, what: usize| {
        let d = gap(b, a, f, z);
        if d < best.0 {
            best = (d, what);
        }
    };
    for b in h.solid.iter() { take(b, 0); }
    for b in h.floors.iter() { take(b, 1); }
    for b in h.cover.iter() { take(b, 2); }
    for b in h.trim.iter() { take(b, 5); }
    for n in 0..h.doors.len() {
        if let Some(b) = h.door_block(n) { take(&b, 3); }
    }
    for b in h.pieces.iter() { take(b, 4); }
    best
}

const WHAT: [&str; 6] = ["wall", "floor", "ceiling, porch or stair", "door", "furniture", "frame or sill"];

// Between two doors, looking half at each: the one that is being beaten down is the one E and B are about.
fn struck_door(c: &mut Check) {
    let mut g = new_game();
    for _n in 0..240 {
        survival_mut(&mut g).foes.list.clear();
        frame(&mut g, &input(0, 0));
    }
    set_all_doors(&mut g, false);
    let mut pairs = Vec::new();
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let n = g.world.slots[i].open[k].doors.len();
            for m in 0..n {
                for o in (m + 1)..n {
                    let (p, q) = (DoorAt { slot: i, house: k, n: m }, DoorAt { slot: i, house: k, n: o });
                    let (a, b) = (g.world.door_place(p), g.world.door_place(q));
                    let d = ((a.0 - b.0) * (a.0 - b.0) + (a.1 - b.1) * (a.1 - b.1)).sqrt();
                    if d > 45.0 && d < 130.0 && (a.2 - b.2).abs() < 1.0 {
                        pairs.push((p, q, a, b));
                    }
                }
            }
        }
    }
    // the door E would work for somebody at (x, y) who looks at `to`, with blows on the one at `struck`
    let mut obs: Vec<Obstacle> = Vec::new();
    let door_for = |g: &mut Game, x: f64, y: f64, z: f64, to: (f64, f64), struck: Option<(f64, f64, f64)>| {
        let yaw = atan2((x - to.0) as f32, (y - to.1) as f32);
        g.ch.place(x, y, yaw);
        g.ch.z = z;
        g.boom = Boom::new(yaw);
        for _k in 0..2 {
            survival_mut(g).foes.list.clear();
            survival_mut(g).door_told = if struck.is_some() { 3.0 } else { 0.0 };
            survival_mut(g).door_at = struck.unwrap_or((0.0, 0.0, 0.0));
            frame(g, &input(0, 0));
        }
        survival(g).door.map(|u| u.at)
    };
    let (mut tried, mut right, mut before, mut kept) = (0, 0, 0, 0);
    for n in 0..pairs.len() {
        let (p, q, a, b) = pairs[n];
        let mid = ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
        for k in 0..81 {
            let (mut x, mut y) = (mid.0 + ((k % 9) as f64 - 4.0) * 12.0, mid.1 + ((k / 9) as f64 - 4.0) * 12.0);
            g.world.push_houses(&mut x, &mut y, BODY, a.2);
            g.world.collide_circle(&mut x, &mut y, BODY, a.2, &mut obs);
            // a place from where one can work either
            if door_for(&mut g, x, y, a.2, (a.0, a.1), None) != Some(p) || door_for(&mut g, x, y, a.2, (b.0, b.1), None) != Some(q) {
                continue;
            }
            // looking between them
            let (da, db) = (((a.0 - x) * (a.0 - x) + (a.1 - y) * (a.1 - y)).sqrt().max(1.0), ((b.0 - x) * (b.0 - x) + (b.1 - y) * (b.1 - y)).sqrt().max(1.0));
            let to = (x + (a.0 - x) / da + (b.0 - x) / db, y + (a.1 - y) / da + (b.1 - y) / db);
            let plain = door_for(&mut g, x, y, a.2, to, None);
            if plain != Some(p) && plain != Some(q) {
                continue;
            }
            for (at, place) in [(p, a), (q, b)] {
                tried += 1;
                before += (plain == Some(at)) as i32;
                right += (door_for(&mut g, x, y, a.2, to, Some(place)) == Some(at)) as i32;
                // who looks straight at the other still gets the other
                let (other, there) = if at == p { (q, b) } else { (p, a) };
                kept += (door_for(&mut g, x, y, a.2, (there.0, there.1), Some(place)) == Some(other)) as i32;
            }
        }
    }
    println!("      between two doors: the struck one {} of {} times, {} if it were not struck ({} pairs)", right, tried, before, pairs.len());
    println!("      looking straight at the other: that one {} of {} times", kept, tried);
    c.line(tried >= 10 && right * 100 >= tried * 80, "of two doors the one being beaten down is the one to bar");
    c.line(kept * 100 >= tried * 85, "unless one looks straight at the other");
}

pub fn run(c: &mut Check) {
    struck_door(c);
    let mut g = new_game();
    g.world.set_rich(true);
    for _n in 0..240 {
        survival_mut(&mut g).foes.list.clear();
        frame(&mut g, &input(0, 0));
    }
    let mut obs: Vec<Obstacle> = Vec::new();
    let mut looks = [0u32; 2];
    let mut bad = [[0u32; 6]; 2];
    let mut houses = 0;
    let mut told = 0;
    let mut hidden = [0u32; 2];
    let mut out = [0.0f64; 2];
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            houses += 1;
            let storeys = g.world.slots[i].open[k].storeys;
            for floor in 0..storeys {
                let (a0, a1, f0, f1, z) = {
                    let h = &g.world.slots[i].open[k];
                    (h.a0 - 60.0, h.a1 + 60.0, h.f0 - 60.0, h.f1 + 60.0, h.floor_z(floor))
                };
                let na = ((a1 - a0) / GRID) as i32;
                let nf = ((f1 - f0) / GRID) as i32;
                for n in 0..(na * nf) {
                    let (a, f) = (a0 + GRID * ((n % na) as f64 + 0.5), f0 + GRID * ((n / na) as f64 + 0.5));
                    let within = {
                        let h = &g.world.slots[i].open[k];
                        a > h.a0 && a < h.a1 && f > h.f0 && f < h.f1
                    };
                    if !within && floor > 0 {
                        continue;
                    }
                    let spec = g.world.slots[i].open[k].spec;
                    let (mut x, mut y) = to_world(&spec, a, f);
                    // where a body fits, against the walls too: that is where the camera has least room
                    let ground = g.world.footing(x, y);
                    let feet = if within { z } else { ground };
                    g.world.push_houses(&mut x, &mut y, BODY, feet);
                    g.world.collide_circle(&mut x, &mut y, BODY, feet, &mut obs);
                    let (pa, pf) = to_local(&spec, x, y);
                    {
                        let h = &g.world.slots[i].open[k];
                        if h.solid.iter().chain(h.pieces.iter()).any(|b| gap(b, pa, pf, feet + 30.0) < BODY - 1.0) {
                            continue;
                        }
                        // (pushed out of the house, upstairs, or over the well of the stair: nobody stands there)
                        if floor > 0 && !h.surface(x, y, feet).map_or(false, |q| (q.0 - feet).abs() < 0.5) {
                            continue;
                        }
                    }
                    g.ch.place(x, y, 0.0);
                    g.ch.z = feet;
                    for m in 0..96 {
                        let (turn, tilt, aim) = (m % 16, (m / 16) % 3, m / 48);
                        let mut boom = Boom::new(PI * (turn as f32) / 8.0);
                        boom.shoulder = true;
                        boom.zoom = aim as f32;
                        boom.look(0.0, [LEVEL_TILT, 0.3, -0.35][tilt]);
                        let v = boom.update(&g.world, &g.ch, 0.0, aim == 1, 1.0 / 60.0, true, &mut obs);
                        let h = &g.world.slots[i].open[k];
                        let (ca, cf) = to_local(&spec, v.x, v.y);
                        // the four corners of the near plane, and the eye itself
                        let (sy, cy, sp, cp) = (sin(v.yaw) as f64, cos(v.yaw) as f64, sin(v.pitch) as f64, cos(v.pitch) as f64);
                        let (mut d, mut what) = nearest(h, ca, cf, v.alt);
                        for corner in 0..4 {
                            let u = if corner % 2 == 0 { WIDE } else { -WIDE };
                            let w = if corner < 2 { HIGH } else { -HIGH };
                            let ahead = NEAR * cp - w * sp;
                            let (qa, qf) = to_local(&spec, v.x - sy * ahead + cy * u, v.y - cy * ahead - sy * u);
                            let (e, thing) = nearest(h, qa, qf, v.alt + NEAR * sp + w * cp);
                            if e < d {
                                d = e;
                                what = thing;
                            }
                        }
                        let side = if within { 0 } else { 1 };
                        looks[side] += 1;
                        hidden[side] += boom.close as u32;
                        out[side] += boom.t.min(boom.door) as f64;
                        if d <= 0.0 {
                            bad[side][what] += 1;
                            if told < 12 {
                                told += 1;
                                println!("        {} civic {} floor {} at a {:.0} f {:.0} yaw {} tilt {} aim {}: camera a {:.0} f {:.0} z {:.0}, {:.1} from a {}, boom {:.2}, hidden {}", if within { "in" } else { "out" }, spec.civic, floor, pa, pf, turn, tilt, aim, ca, cf, v.alt - z, d, WHAT[what], boom.t, boom.close);
                            }
                        }
                    }
                }
            }
        }
    }
    println!("      {} houses, {} looks indoors, {} outside", houses, looks[0], looks[1]);
    for side in 0..2 {
        println!("      {}: the figure not drawn in {:.1} of a hundred, the boom {:.2} of its length out", if side == 0 { "indoors" } else { "outside" }, hidden[side] as f64 * 100.0 / looks[side].max(1) as f64, out[side] / looks[side].max(1) as f64);
    }
    for side in 0..2 {
        for w in 0..6 {
            println!("      {}: camera in a {} {} times", if side == 0 { "indoors" } else { "outside" }, WHAT[w], bad[side][w]);
        }
    }
    c.line(houses > 3 && looks[0] > 10000 && looks[1] > 10000, "there are houses to look round in");
    c.line(bad[0].iter().sum::<u32>() == 0, "indoors the camera is never in a wall, a door or a piece of furniture");
    c.line(bad[1].iter().sum::<u32>() == 0, "nor beside a house");
}
