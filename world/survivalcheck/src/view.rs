// view - what is right before the lens. lens.rs asks whether the camera is in something; this asks what one sees: rays through the picture
// against the triangles of the chunks round it, wherever one can stand in the streets and in the houses near the start. A sign, a trunk
// or a post that fills the picture, or stands between the camera and the figure, is what is counted.

use std::collections::BTreeMap;

use fang::math::{cos, sin, PI};
use worldlib::character::{Boom, LEVEL_TILT};
use worldlib::collide::{CHASE_MIN, CHASE_ROOM};
use worldlib::game::Game;
use worldlib::obstacle::{self, Obstacle};

use crate::harness::{frame, input, new_game, survival_mut, Check};

const CELL: f64 = 100.0;
const COLS: i32 = 9;
const ROWS: i32 = 5;
const TAN_W: f64 = 1.03; // half the picture's width and height at a distance of 1
const TAN_H: f64 = 0.58;
const CLOSE: f64 = 34.0; // game units: a thing nearer than this fills much of the picture

type Tri = [[f64; 3]; 3];

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

// Where the ray from p along d meets the triangle.
fn meets(p: [f64; 3], d: [f64; 3], t: &Tri) -> Option<f64> {
    let (e, f) = (sub(t[1], t[0]), sub(t[2], t[0]));
    let h = cross(d, f);
    let a = dot(e, h);
    if a.abs() < 1.0e-9 {
        return None;
    }
    let s = sub(p, t[0]);
    let u = dot(s, h) / a;
    let q = cross(s, e);
    let v = dot(d, q) / a;
    if u < 0.0 || v < 0.0 || u + v > 1.0 {
        return None;
    }
    let r = dot(f, q) / a;
    if r > 0.0 { Some(r) } else { None }
}

// The triangles of the loaded chunks, by squares of the ground.
fn triangles(g: &Game) -> BTreeMap<(i32, i32), Vec<Tri>> {
    let mut out: BTreeMap<(i32, i32), Vec<Tri>> = BTreeMap::new();
    for s in g.world.slots.iter().filter(|s| s.live) {
        let (ox, oy) = (s.cx as f64 * 1000.0, s.cy as f64 * 1000.0);
        for t in 0..s.land.colors.len() {
            let mut q = [[0.0f64; 3]; 3];
            for n in 0..3 {
                let p = s.land.positions[s.land.indices[t * 3 + n] as usize];
                q[n] = [ox + p.x as f64 * 100.0, oy + p.z as f64 * 100.0, p.y as f64 * 100.0];
            }
            let lo = |k: usize| (q[0][k].min(q[1][k]).min(q[2][k]) / CELL).floor() as i32;
            let hi = |k: usize| (q[0][k].max(q[1][k]).max(q[2][k]) / CELL).floor() as i32;
            if hi(0) - lo(0) > 12 || hi(1) - lo(1) > 12 {
                continue;
            }
            for y in lo(1)..(hi(1) + 1) {
                for x in lo(0)..(hi(0) + 1) {
                    out.entry((x, y)).or_insert_with(Vec::new).push(q);
                }
            }
        }
    }
    out
}

// How far the box round the triangle is from the point: the triangle is no nearer.
fn away(p: [f64; 3], t: &Tri) -> f64 {
    let gap = |k: usize| {
        let (lo, hi) = (t[0][k].min(t[1][k]).min(t[2][k]), t[0][k].max(t[1][k]).max(t[2][k]));
        (lo - p[k]).max(p[k] - hi).max(0.0)
    };
    let d = [gap(0), gap(1), gap(2)];
    dot(d, d).sqrt()
}

// How broad it is: a lamp post or a railing hides nothing.
fn breadth(t: &Tri) -> f64 {
    let (e, f, g) = (sub(t[1], t[0]), sub(t[2], t[0]), sub(t[2], t[1]));
    let n = cross(e, f);
    dot(n, n).sqrt() / dot(e, e).max(dot(f, f)).max(dot(g, g)).sqrt().max(1.0e-6)
}

fn thing(g: &Game, p: [f64; 3], obs: &mut Vec<Obstacle>) -> &'static str {
    g.world.obstacles_near(p[0], p[1], 14.0, obs);
    let mut best = (1.0e9, "something else");
    for o in obs.iter() {
        let d = ((o.x - p[0]) * (o.x - p[0]) + (o.y - p[1]) * (o.y - p[1])).sqrt() - if o.is_box() { o.reach() } else { o.hu };
        let what = match o.kind {
            obstacle::KIND_BOX => "house",
            obstacle::KIND_TRUNK => "tree",
            obstacle::KIND_ROCK => "rock",
            obstacle::KIND_POLE => "pole or sign",
            obstacle::KIND_CAR => "car",
            obstacle::KIND_FENCE => "fence, hedge or shed",
            _ => "other obstacle",
        };
        if d < best.0 {
            best = (d, what);
        }
    }
    best.1
}

struct Count {
    looks: u32,
    filled: u32,  // two thirds of the picture nearer than CLOSE
    covered: u32, // the figure's chest and head not to be seen
    gone: u32,    // the figure not drawn
    by: BTreeMap<&'static str, (u32, u32)>,
}

pub fn run(c: &mut Check) {
    let mut g = new_game();
    g.world.set_rich(true);
    for _n in 0..300 {
        survival_mut(&mut g).foes.list.clear();
        frame(&mut g, &input(0, 0));
    }
    let tris = triangles(&g);
    let mut obs: Vec<Obstacle> = Vec::new();
    let mut count = [
        Count { looks: 0, filled: 0, covered: 0, gone: 0, by: BTreeMap::new() },
        Count { looks: 0, filled: 0, covered: 0, gone: 0, by: BTreeMap::new() },
    ];
    let mut told = [0, 0];
    let (mx, my) = (g.ch.x, g.ch.y);
    for n in 0..3600 {
        let (x0, y0) = (mx + ((n % 60) as f64 - 30.0) * 41.0, my + ((n / 60) as f64 - 30.0) * 41.0);
        let (mut x, mut y) = (x0, y0);
        let floor = g.world.stand(x, y, g.world.footing(x, y));
        if g.world.collide_circle(&mut x, &mut y, 12.0, floor, &mut obs) || g.world.push_houses(&mut x, &mut y, 12.0, floor) {
            let (qx, qy) = (x, y);
            if g.world.collide_circle(&mut x, &mut y, 12.0, floor, &mut obs) && (x - qx).abs() + (y - qy).abs() > 0.5 {
                continue;
            }
        }
        let floor = g.world.stand(x, y, floor);
        let side = if g.world.indoors(x, y, floor + 30.0) { 0 } else { 1 };
        if g.world.inside_building(x, y, floor + 30.0, &mut obs) && side == 1 {
            continue;
        }
        g.ch.place(x, y, 0.0);
        g.ch.z = floor;
        for m in 0..16 {
            let turn = m % 8;
            let mut boom = Boom::new(PI * (turn as f32) / 4.0);
            boom.shoulder = true;
            if m >= 8 {
                boom.look(0.0, LEVEL_TILT); // as survival begins
            }
            let v = boom.update(&g.world, &g.ch, 0.0, false, 1.0 / 60.0, true, &mut obs);
            let eye = [v.x, v.y, v.alt];
            let (sy, cy, sp, cp) = (sin(v.yaw) as f64, cos(v.yaw) as f64, sin(v.pitch) as f64, cos(v.pitch) as f64);
            let ahead = [-sy * cp, -cy * cp, sp];
            let right = [cy, -sy, 0.0];
            let up = [sy * sp, cy * sp, cp];
            let mut near: Vec<&Tri> = Vec::new();
            for y in ((eye[1] - 175.0) / CELL).floor() as i32..((eye[1] + 175.0) / CELL).floor() as i32 + 1 {
                for x in ((eye[0] - 175.0) / CELL).floor() as i32..((eye[0] + 175.0) / CELL).floor() as i32 + 1 {
                    if let Some(l) = tris.get(&(x, y)) {
                        near.extend(l.iter());
                    }
                }
            }
            // (the rays through the picture ask only for what is nearer than CLOSE, and the longest of them are 1.55 long at a distance of 1)
            let beside: Vec<&Tri> = near.iter().filter(|t| away(eye, t) < CLOSE * 1.6).copied().collect();
            let first = |near: &Vec<&Tri>, d: [f64; 3], broad: f64| {
                let mut best = 1.0e9f64;
                for t in near.iter() {
                    if let Some(r) = meets(eye, d, t) {
                        if r < best && breadth(t) > broad {
                            best = r;
                        }
                    }
                }
                best
            };
            let mut close = 0;
            let mut at = eye;
            for k in 0..(COLS * ROWS) {
                let (u, w) = ((((k % COLS) as f64 + 0.5) / COLS as f64 * 2.0 - 1.0) * TAN_W, (((k / COLS) as f64 + 0.5) / ROWS as f64 * 2.0 - 1.0) * TAN_H);
                let d = [ahead[0] + right[0] * u + up[0] * w, ahead[1] + right[1] * u + up[1] * w, ahead[2] + up[2] * w];
                let r = first(&beside, d, 0.0);
                if r < CLOSE {
                    close += 1;
                    at = [eye[0] + d[0] * r, eye[1] + d[1] * r, eye[2] + d[2] * r];
                }
            }
            let mut covered = !boom.close;
            for h in [36.0, 54.0] {
                let d = sub([x, y, floor + h], eye);
                let r = first(&near, d, 7.0);
                if r > 0.9 {
                    covered = false;
                } else {
                    at = [eye[0] + d[0] * r, eye[1] + d[1] * r, eye[2] + d[2] * r];
                }
            }
            let filled = close * 3 > COLS * ROWS * 2;
            let q = &mut count[side];
            q.looks += 1;
            q.gone += boom.close as u32;
            q.filled += filled as u32;
            q.covered += covered as u32;
            if filled || covered {
                let what = thing(&g, at, &mut obs);
                let e = count[side].by.entry(what).or_insert((0, 0));
                e.0 += filled as u32;
                e.1 += covered as u32;
                if told[side] < 4 {
                    told[side] += 1;
                    println!("        {} at {:.0} {:.0} turn {}: {} of {} close, covered {}, {} at {:.0} {:.0} {:.0}, camera {:.0} {:.0} {:.0}, boom {:.2}, hidden {}", if side == 0 { "in" } else { "out" }, x, y, turn, close, COLS * ROWS, covered, what, at[0], at[1], at[2] - floor, eye[0], eye[1], eye[2] - floor, boom.t, boom.close);
                }
            }
        }
    }
    for side in 0..2 {
        let q = &count[side];
        let share = |n: u32| n as f64 * 100.0 / q.looks.max(1) as f64;
        println!("      {}: {} looks; of a hundred the picture is filled in {:.2}, the figure behind something in {:.2}, not drawn in {:.2}", if side == 0 { "indoors" } else { "outside" }, q.looks, share(q.filled), share(q.covered), share(q.gone));
        for (k, v) in q.by.iter() {
            println!("        {}: fills {}, covers {}", k, v.0, v.1);
        }
    }
    c.line(count[0].looks > 200 && count[1].looks > 5000, "there is enough to look at");
    // (who stands with the back to a wall sees what is before the eyes: that is the house's share)
    let things: u32 = count[1].by.iter().filter(|e| *e.0 != "house").map(|e| (e.1).0 + (e.1).1).sum();
    c.line(things <= 2, &format!("in the open no sign, post, roof or shed fills the picture or hides the player: {} times", things));
    c.line(count[1].filled * 1000 < count[1].looks, "nor does a house, but seldom");
    behind_a_sign(c, &mut g, &mut obs);
    drives(c, &mut g, &mut obs);
}

// Straight before every plate near by, on both sides: the camera behind the figure does not get beyond it.
fn behind_a_sign(c: &mut Check, g: &mut Game, obs: &mut Vec<Obstacle>) {
    let mut signs: Vec<Tri> = Vec::new();
    for s in g.world.slots.iter().filter(|s| s.live) {
        for q in s.screens.iter() {
            let t = q.t;
            let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
            // (upright, and at a height where it hides something)
            let low = t[0][2].min(t[1][2]).min(t[2][2]) - g.world.footing(t[0][0], t[0][1]);
            if q.broad && n[2].abs() < 0.1 * dot(n, n).sqrt() && low > 30.0 && low < 70.0 && breadth(&t) > 15.0 {
                signs.push(t);
            }
        }
    }
    let (mut looks, mut beyond, mut before) = (0, 0, 0);
    for t in signs.iter() {
        let m = [(t[0][0] + t[1][0] + t[2][0]) / 3.0, (t[0][1] + t[1][1] + t[2][1]) / 3.0];
        let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let l = (n[0] * n[0] + n[1] * n[1]).sqrt().max(1.0e-9);
        for side in [-1.0, 1.0] {
            let (nx, ny) = (n[0] / l * side, n[1] / l * side);
            for away in [35.0, 60.0, 90.0] {
                let (mut x, mut y) = (m[0] + nx * away, m[1] + ny * away);
                let floor = g.world.footing(x, y);
                if g.world.collide_circle(&mut x, &mut y, 12.0, floor, obs) || g.world.indoors(x, y, floor + 30.0) || g.world.inside_building(x, y, floor + 30.0, obs) {
                    continue;
                }
                g.ch.place(x, y, 0.0);
                g.ch.z = floor;
                let mut boom = Boom::new(fang::math::atan2(-nx as f32, -ny as f32));
                boom.shoulder = true;
                let v = boom.update(&g.world, &g.ch, 0.0, false, 1.0 / 60.0, true, obs);
                looks += 1;
                // from the eyes to the camera
                let (from, to) = ([x, y, floor + 46.0], [v.x, v.y, v.alt]);
                beyond += meets(from, sub(to, from), t).map_or(false, |r| r < 1.0) as i32;
                let full = [x - nx * 160.0, y - ny * 160.0, floor + 76.0];
                before += meets(from, sub(full, from), t).map_or(false, |r| r < 1.0) as i32;
            }
        }
    }
    println!("      {} looks with the back to a sign or a band: {} have it behind them, {} cameras beyond it", looks, before, beyond);
    c.line(before >= 20 && beyond == 0, "with the back to a sign the camera stays before it");
}

// The camera behind a car, wherever cars stand near by, all round: with room to the walls.
fn drives(c: &mut Check, g: &mut Game, obs: &mut Vec<Obstacle>) {
    let mut at: Vec<(f64, f64)> = Vec::new();
    for s in g.world.slots.iter().filter(|s| s.live) {
        for o in s.obs.iter().filter(|o| o.kind == obstacle::KIND_CAR) {
            at.push((o.x, o.y));
        }
    }
    let (mut looks, mut into, mut tight) = (0, 0, 0);
    for (x, y) in at.iter() {
        let z = g.world.footing(*x, *y);
        for turn in 0..32 {
            let a = PI * turn as f32 / 16.0;
            let off = [sin(a) as f64 * 449.0, cos(a) as f64 * 449.0, 100.0];
            let p = [*x, *y, z + 75.0];
            let t = g.world.clear_way(p, off, CHASE_ROOM, true, obs).max(CHASE_MIN);
            let q = [p[0] + off[0] * t, p[1] + off[1] * t, p[2] + off[2] * t];
            looks += 1;
            into += g.world.inside_building(q[0], q[1], q[2], obs) as i32;
            // no wall on the way there either
            tight += (1..20).any(|k| { let r = t * k as f64 / 20.0; g.world.inside_building(p[0] + off[0] * r, p[1] + off[1] * r, p[2] + off[2] * r, obs) }) as i32;
        }
    }
    println!("      {} looks from behind {} cars: {} in a building, {} with one between", looks, at.len(), into, tight);
    c.line(looks > 200 && into * 200 <= looks && tight * 200 <= looks, "the camera behind a car stays out of the houses");
}
