// What stands into the holes of broken walls (ragged.rs): nothing for a house that is whole, no more triangles than allowed for a car's
// hole or for a house with all of its walls broken, nothing across a doorway or a window that is left, the same every time, and nothing
// of what stops a walker is touched.

use fang::batch::Batch;
use survival::breaking;
use worldlib::game::Game;
use worldlib::housewalk::{self, to_local, Cut, HouseWalk, OUTER_T};
use worldlib::ragged;

use crate::breaking::{knock_out, spots, Spot};
use crate::harness::{frame, input, new_game, survival_mut, Check};

fn wait(g: &mut Game, frames: u32) {
    for _n in 0..frames {
        survival_mut(g).foes.list.clear();
        frame(g, &input(0, 0));
    }
}

fn house_of(g: &Game, lot: (f64, f64)) -> Option<(usize, usize)> {
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let s = g.world.slots[i].open[k].spec;
            if s.lcx == lot.0 && s.lcy == lot.1 {
                return Some((i, k));
            }
        }
    }
    None
}

// The house's own ragged triangles, about its lot.
fn made(g: &Game, at: (usize, usize)) -> Batch {
    let h = &g.world.slots[at.0].open[at.1];
    let mut b = Batch::new();
    if let Some(n) = housewalk::find_plan(&g.world.plans, &h.spec) {
        ragged::of_house(&mut b, &g.world.pal, h, &g.world.plans[n].plan, h.spec.lcx, h.spec.lcy);
    }
    b
}

// Its triangles in the house's frame (a, f, height).
fn tris(b: &Batch, h: &HouseWalk) -> Vec<[[f64; 3]; 3]> {
    let s = &h.spec;
    let mut out = Vec::new();
    for t in 0..b.indices.len() / 3 {
        let mut p = [[0.0f64; 3]; 3];
        for k in 0..3 {
            let v = b.positions[b.indices[t * 3 + k] as usize];
            let (a, f) = to_local(s, s.lcx + v.x as f64 * 100.0, s.lcy + v.z as f64 * 100.0);
            p[k] = [a, f, v.y as f64 * 100.0];
        }
        out.push(p);
    }
    out
}

fn is_broken(h: &HouseWalk, c: &Cut) -> bool {
    h.holes.iter().any(|q| q.floor == c.floor && q.along_i == c.along_i && (q.lo - c.lo).abs() < 0.1 && (q.hi - c.hi).abs() < 0.1 && (q.t0 - c.t0).abs() < 0.1 && (q.z0 - c.z0).abs() < 0.1)
}

// How many points of these triangles lie in a doorway or a window that is left.
fn across(h: &HouseWalk, list: &Vec<[[f64; 3]; 3]>) -> usize {
    let mut n = 0;
    for c in h.cuts.iter() {
        if is_broken(h, c) {
            continue;
        }
        for t in list.iter() {
            for i in 0..9 {
                for j in 0..9 - i {
                    let (x, y) = (i as f64 / 8.0, j as f64 / 8.0);
                    let mut p = [0.0f64; 3];
                    for k in 0..3 {
                        p[k] = t[0][k] * (1.0 - x - y) + t[1][k] * x + t[2][k] * y;
                    }
                    let (u, v) = if c.along_i { (p[0], p[1]) } else { (p[1], p[0]) };
                    if u > c.lo + 0.2 && u < c.hi - 0.2 && v > c.t0 - 3.0 && v < c.t1 + 3.0 && p[2] > c.z0 + 0.2 && p[2] < c.z1 - 0.2 {
                        n += 1;
                    }
                }
            }
        }
    }
    n
}

fn same(a: &Batch, b: &Batch) -> bool {
    a.indices == b.indices && a.mats == b.mats && a.positions.len() == b.positions.len() && a.positions.iter().zip(b.positions.iter()).all(|(p, q)| p.x == q.x && p.y == q.y && p.z == q.z)
}

// Pieces about 40 wide and 33 high out of every wall, between its doorways and under and over its windows: all of them, or every other
// one (which leaves the most edges).
fn pieces(h: &HouseWalk, checker: bool) -> Vec<Cut> {
    let mut out = Vec::new();
    for w in h.walls.iter() {
        let (u0, u1, t0, t1) = if w.along_i { (w.b.a0, w.b.a1, w.b.f0, w.b.f1) } else { (w.b.f0, w.b.f1, w.b.a0, w.b.a1) };
        let u0 = if w.along_i { u0 + OUTER_T } else { u0 };
        let u1 = if w.along_i { u1 - OUTER_T } else { u1 };
        let side = if w.along_i {
            if w.b.f0 <= h.f0 + 0.01 { 0 } else if w.b.f1 >= h.f1 - 0.01 { 1 } else { -1 }
        } else if w.b.a0 <= h.a0 + 0.01 {
            2
        } else if w.b.a1 >= h.a1 - 0.01 {
            3
        } else {
            -1
        };
        let (floor, top) = (h.floor_z(w.floor), h.ceil_z(w.floor));
        let cuts: Vec<&Cut> = h.cuts.iter().filter(|c| c.floor == w.floor && c.along_i == w.along_i && c.t1.min(t1) - c.t0.max(t0) > 0.5).collect();
        let mut marks = vec![u0, u1];
        for c in cuts.iter() {
            for v in [c.lo, c.hi] {
                if v > u0 && v < u1 {
                    marks.push(v);
                }
            }
        }
        marks.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let rows = ((top - floor) / 33.0).round().max(1.0) as usize;
        let mut column = 0;
        for m in 1..marks.len() {
            let (from, to) = (marks[m - 1], marks[m]);
            if to - from < 6.0 {
                continue;
            }
            let cols = ((to - from) / 40.0).round().max(1.0) as usize;
            for n in 0..cols {
                let (lo, hi) = (from + (to - from) * n as f64 / cols as f64, from + (to - from) * (n + 1) as f64 / cols as f64);
                column += 1;
                for k in 0..rows {
                    if checker && (column + k) % 2 == 1 {
                        continue;
                    }
                    let (mut z0, mut z1) = (floor + (top - floor) * k as f64 / rows as f64, floor + (top - floor) * (k + 1) as f64 / rows as f64);
                    for c in cuts.iter() {
                        if lo + 0.1 < c.hi && hi - 0.1 > c.lo {
                            if c.door || (z0 < c.z1 && z1 > c.z0 && z0 >= c.z0) {
                                z0 = z0.max(c.z1);
                            } else if z0 < c.z0 {
                                z1 = z1.min(c.z0);
                            }
                        }
                    }
                    if z1 - z0 > 1.0 {
                        out.push(Cut { floor: w.floor, door: false, front: false, along_i: w.along_i, lo: lo, hi: hi, t0: t0, t1: t1, z0: z0, z1: z1, side: side });
                    }
                }
            }
        }
    }
    out
}

// A car's hole where a spot is: two rows of two or three columns.
fn drive_in(g: &mut Game, s: &Spot) {
    for side in [-36.0, 0.0, 36.0] {
        for z in [12.0, 45.0] {
            knock_out(g, s, side, z);
        }
    }
    wait(g, 3);
}

pub fn run(c: &mut Check) {
    let mut g = new_game();
    wait(&mut g, 30);
    let mut found: Vec<Spot> = Vec::new();
    for at in [None, Some((3947.0, 3600.0)), Some((4258.0, 2841.0)), Some((217.0, 2950.0))] {
        if let Some((x, y)) = at {
            g.teleport(x, y, 0.0);
            wait(&mut g, 420);
        }
        for s in spots(&g) {
            if !found.iter().any(|q| q.stuff == s.stuff) && [breaking::SIDING, breaking::BRICK, breaking::RENDER].contains(&s.stuff) {
                found.push(s);
            }
        }
    }
    let picked: Vec<&Spot> = found.iter().collect();
    c.line(picked.len() == 3, &format!("there are homes of wood, brick and render to break: {} of 3", picked.len()));

    let mut whole = 0;
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            whole += made(&g, (i, k)).triangle_count();
        }
    }
    c.line(whole == 0, &format!("nothing is made for a house that is whole: {} triangles", whole));

    for s in picked.iter() {
        let name = if s.stuff == breaking::SIDING { "wood" } else if s.stuff == breaking::BRICK { "brick" } else { "render" };
        g.world.mend_walls();
        g.teleport(s.x - s.fx * 60.0, s.y - s.fy * 60.0, 0.0);
        wait(&mut g, 420);
        drive_in(&mut g, s);
        let at = match house_of(&g, s.lot) {
            Some(at) => at,
            None => {
                c.line(false, &format!("the {} house is there", name));
                continue;
            }
        };
        let solid: Vec<[f64; 6]> = g.world.slots[at.0].open[at.1].solid.iter().map(|b| [b.a0, b.a1, b.f0, b.f1, b.z0, b.z1]).collect();
        let b = made(&g, at);
        let h = &g.world.slots[at.0].open[at.1];
        let n = b.triangle_count();
        let holes = h.holes.len();
        c.line(holes >= 4 && n > 100 && n <= ragged::WALL_MOST, &format!("{}: a car's hole of {} pieces gets {} triangles (at most {})", name, holes, n, ragged::WALL_MOST));
        let list = tris(&b, h);
        let bad = across(h, &list);
        c.line(bad == 0, &format!("{}: nothing of it across a doorway or a window that is left: {} points", name, bad));
        c.line(same(&b, &made(&g, at)), &format!("{}: the same when it is made again", name));
        let after: Vec<[f64; 6]> = h.solid.iter().map(|b| [b.a0, b.a1, b.f0, b.f1, b.z0, b.z1]).collect();
        c.line(solid == after, &format!("{}: what stops a walker is as it was: {} boxes", name, after.len()));
        // one more piece: what is not near it stays where it was
        let before: Vec<[[f64; 3]; 3]> = list.clone();
        knock_out(&mut g, s, 72.0, 12.0);
        wait(&mut g, 3);
        if let Some(at) = house_of(&g, s.lot) {
            let h = &g.world.slots[at.0].open[at.1];
            let now = tris(&made(&g, at), h);
            let (a, f) = to_local(&h.spec, s.x - s.fy * 72.0, s.y + s.fx * 72.0);
            let far: Vec<&[[f64; 3]; 3]> = before.iter().filter(|t| (t[0][0] - a).abs() + (t[0][1] - f).abs() > 90.0).collect();
            let kept = far.iter().filter(|t| now.iter().any(|q| (0..3).all(|k| (0..3).all(|j| (q[k][j] - t[k][j]).abs() < 0.05)))).count();
            c.line(far.len() > 20 && kept * 10 >= far.len() * 9, &format!("{}: a piece more broken leaves what is away from it: {} of {} triangles", name, kept, far.len()));
        }
    }

    // however much is broken, in every house about
    let mut most = 0;
    let mut bad = 0;
    let mut houses = 0;
    let mut took = 1.0e9f64;
    let mut at_most = (0, 0);
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            for checker in [false, true] {
                let holes = pieces(&g.world.slots[i].open[k], checker);
                let was = std::mem::replace(&mut g.world.slots[i].open[k].holes, holes);
                let t = std::time::Instant::now();
                let b = made(&g, (i, k));
                let ms = t.elapsed().as_secs_f64() * 1000.0;
                let h = &g.world.slots[i].open[k];
                if b.triangle_count() > most {
                    most = b.triangle_count();
                    at_most = (i, k);
                }
                // (a house in seven is looked through point by point: it takes a while)
                if houses % 7 == 0 {
                    bad += across(h, &tris(&b, h));
                }
                g.world.slots[i].open[k].holes = was;
                houses += 1;
                took = took.min(ms);
            }
        }
    }
    c.line(houses >= 10 && most > 1000 && most <= ragged::HOUSE_MOST, &format!("{} houses broken all over: {} triangles at most (at most {})", houses, most, ragged::HOUSE_MOST));
    c.line(bad == 0, &format!("and nothing across their doorways and windows that are left: {} points", bad));

    // what it costs: the least of several, so that a busy machine does not tell
    let holes = pieces(&g.world.slots[at_most.0].open[at_most.1], true);
    g.world.slots[at_most.0].open[at_most.1].holes = holes;
    let mut worst = 1.0e9f64;
    for _n in 0..9 {
        let t = std::time::Instant::now();
        let _ = made(&g, at_most);
        worst = worst.min(t.elapsed().as_secs_f64() * 1000.0);
    }
    c.line(worst < 3.0, &format!("the fullest of them is made in {:.2} ms", worst));
}
