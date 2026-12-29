// Gables (worldlib's gables.rs): over a rectangle a pitched roof has its ridge run through to a gable at both short ends, whatever the order
// it was built in and however its panels are turned; over any other outline it slopes to all sides, as before; a square's look the way its
// door does; one that is damaged keeps its shape, and is mended to it; lines of sight and of fire meet what one sees; it is in the text of a
// base; and what it costs.

use std::time::Instant;

use survival::blast;
use survival::building::SIDE;
use survival::framing::{self, DECK, HIGH, HUNG, PITCH, ROOF, STOREY, THIN, WALL};
use worldlib::blocks::{Blocks, Built};
use worldlib::game::Game;

use crate::cabin::{door, field, hut, start};
use crate::harness::Check;
use crate::storeys::up;

const HALF: f64 = SIDE * 0.5;
const BASE: f64 = 100.0;

type Tiles = Vec<(i32, i32)>;

struct Dice(u32);

impl Dice {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.0 >> 8) as f64) / 16777216.0
    }

    fn below(&mut self, n: usize) -> usize {
        ((self.next() * n as f64) as usize).min(n - 1)
    }
}

// Where the tiles lie: the point of the middle of (0, 0), and the way a.
#[derive(Clone, Copy)]
struct Lie {
    x: f64,
    y: f64,
    way: f64,
}

impl Lie {
    fn at(&self, a: f64, b: f64) -> (f64, f64) {
        let (c, s) = (self.way.cos(), self.way.sin());
        (self.x + (c * a - s * b) * SIDE, self.y + (s * a + c * b) * SIDE)
    }

    // A piece whose middle is at (a, b), turned by so many quarters.
    fn piece(&self, kind: u8, stage: u8, a: f64, b: f64, quarters: usize, z: f64) -> Built {
        let (x, y) = self.at(a, b);
        let way = self.way + quarters as f64 * std::f64::consts::FRAC_PI_2;
        Built { kind: framing::code(kind, stage), x: x, y: y, ux: way.cos(), uy: way.sin(), z: z, foot: z, turn: 0, over: true, left: 1.0, hid: 0 }
    }
}

fn rect(w: i32, d: i32) -> Tiles {
    (0..w * d).map(|n| (n % w, n / w)).collect()
}

// The roof over these tiles, put up one after another in a shuffled order, each panel turned as it comes.
fn roof(tiles: &Tiles, lie: Lie, dice: &mut Dice, each: bool) -> Blocks {
    let mut all = Blocks::none();
    let mut left = tiles.clone();
    while left.len() > 0 {
        let t = left.remove(dice.below(left.len()));
        all.add(lie.piece(ROOF, 1, t.0 as f64, t.1 as f64, dice.below(4), BASE));
        if each {
            all.settle();
        }
    }
    all.settle();
    all
}

fn panel(all: &Blocks, lie: Lie, t: (i32, i32)) -> Option<usize> {
    let p = lie.at(t.0 as f64, t.1 as f64);
    all.list.iter().position(|b| framing::kind_of(b.kind) == ROOF && (b.x - p.0).abs() < 1.0 && (b.y - p.1).abs() < 1.0)
}

// How high the roof is over its panels' tops at (a, b), as the panel on tile t has it.
fn high(all: &Blocks, lie: Lie, t: (i32, i32), a: f64, b: f64) -> f64 {
    let p = lie.at(a, b);
    panel(all, lie, t).map_or(-1.0, |i| {
        let q = all.list[i].local(p.0, p.1);
        all.list[i].height(q.0, q.1) - BASE - DECK
    })
}

// The most that a roof with gables over these tiles is off from the plain rule, and how many panels have a gable on an end where there is
// to be one, and where there is not.
fn off(all: &Blocks, lie: Lie, w: i32, d: i32, along_a: bool) -> (f64, usize, usize) {
    let mut worst = 0.0f64;
    let (mut good, mut bad) = (0, 0);
    for t in rect(w, d) {
        for n in 0..81 {
            let (a, b) = (t.0 as f64 + ((n % 9) as f64 - 4.0) * 0.12499, t.1 as f64 + ((n / 9) as f64 - 4.0) * 0.12499);
            let (at, wide) = if along_a { (b + 0.5, d as f64) } else { (a + 0.5, w as f64) };
            worst = worst.max((high(all, lie, t, a, b) - PITCH * at.min(wide - at)).abs());
        }
        let g = match panel(all, lie, t).and_then(|i| all.list[i].gable().map(|g| (i, g))) {
            Some(g) => g,
            None => return (1.0e9, 0, 0),
        };
        for (stands, to) in [(g.1.first, -1.0), (g.1.last, 1.0)] {
            // which way out is that?
            let b = &all.list[g.0];
            let p = if g.1.along_v { b.world(0.0, SIDE * to) } else { b.world(SIDE * to, 0.0) };
            let open = rect(w, d).iter().all(|o| {
                let q = lie.at(o.0 as f64, o.1 as f64);
                (q.0 - p.0).abs() > 1.0 || (q.1 - p.1).abs() > 1.0
            });
            let there = lie.at(t.0 as f64 + if along_a { 1.0 } else { 0.0 }, t.1 as f64 + if along_a { 0.0 } else { 1.0 });
            let runs = ((there.0 - b.x) * (p.0 - b.x) + (there.1 - b.y) * (p.1 - b.y)).abs() > 1.0;
            if stands && open && runs {
                good += 1;
            } else if stands || (open && runs) {
                bad += 1;
            }
        }
    }
    (worst, good, bad)
}

fn rectangles(c: &mut Check, dice: &mut Dice) {
    let (mut worst, mut ends, mut bad, mut n, mut squares) = (0.0f64, true, 0, 0, 0);
    for w in 1..13 {
        for d in 1..13 {
            if w.min(d) > 7 {
                continue;
            }
            let lie = Lie { x: 350.0 * dice.next(), y: 350.0 * dice.next(), way: if n % 3 == 0 { 0.0 } else { 6.28 * dice.next() } };
            let all = roof(&rect(w, d), lie, dice, n % 2 == 0);
            n += 1;
            if w == d {
                squares += 1;
                let (one, other) = (off(&all, lie, w, d, true), off(&all, lie, w, d, false));
                let o = if one.0 < other.0 { one } else { other };
                worst = worst.max(o.0);
                ends = ends && o.1 == 2 * w as usize;
                bad += o.2;
                continue;
            }
            let o = off(&all, lie, w, d, w > d);
            worst = worst.max(o.0);
            ends = ends && o.1 == 2 * w.min(d) as usize;
            bad += o.2;
        }
    }
    c.line(worst < 0.01 && ends && bad == 0, &format!("{} rectangles, {} of them square, however they lie and in whatever order they are built: {:.4} off the plain rule at most, a gable at both ends and nowhere else", n, squares, worst));
}

// As storeys.rs has it: how many tiles a corner is in from the edge of the outline.
fn sloped(all: &Blocks, lie: Lie, tiles: &Tiles) -> bool {
    tiles.iter().all(|t| {
        let bare = panel(all, lie, *t).map_or(false, |i| all.list[i].gable().is_none() && all.list[i].turn == 0);
        bare && (0..4).all(|k| {
            let (a, b) = (t.0 + (k & 1), t.1 + (k >> 1));
            let deep = (1..4).take_while(|r| (-r..*r).all(|i| (-r..*r).all(|j| tiles.contains(&(a + i, b + j))))).count();
            let (px, py) = (a as f64 - 0.5, b as f64 - 0.5);
            (high(all, lie, *t, px + (t.0 as f64 - px) * 1.0e-6, py + (t.1 as f64 - py) * 1.0e-6) - deep as f64 * PITCH).abs() < 0.01
        })
    })
}

fn shapes() -> Vec<(&'static str, Tiles)> {
    let less = |w: i32, d: i32, gone: &dyn Fn(i32, i32) -> bool| -> Tiles { rect(w, d).into_iter().filter(|t| !gone(t.0, t.1)).collect() };
    vec![
        ("L", less(6, 5, &|a, b| a >= 3 && b >= 3)),
        ("T", less(7, 5, &|a, b| b >= 2 && (a < 2 || a > 4))),
        ("U", less(7, 5, &|a, b| b >= 2 && a > 1 && a < 5)),
        ("one with a gap", less(5, 5, &|a, b| a == 2 && b == 2)),
        ("one with a corner off", less(5, 3, &|a, b| a == 0 && b == 0)),
        ("8 by 9", rect(9, 8)),
    ]
}

fn others(c: &mut Check, dice: &mut Dice) {
    let mut wrong = Vec::new();
    let all = shapes();
    for (name, tiles) in all.iter() {
        for k in 0..4 {
            let lie = Lie { x: 40.0, y: -70.0, way: k as f64 * 0.9 };
            if !sloped(&roof(tiles, lie, dice, k % 2 == 0), lie, tiles) {
                wrong.push(*name);
            }
        }
    }
    c.line(wrong.is_empty(), &format!("{} other outlines, L, T, U, with a gap, wider than 7: they slope to all sides as they did ({:?})", all.len(), wrong));
}

// A square roof over walls with doors to these sides: does the ridge run along a?
fn over_doors(lie: Lie, dice: &mut Dice, doors: &[usize], down: f64) -> Option<bool> {
    let mut all = Blocks::none();
    for k in 0..4 {
        for n in 0..3 {
            let (a, b) = match k {
                0 => (2.5, n as f64),
                1 => (n as f64, 2.5),
                2 => (-0.5, n as f64),
                _ => (n as f64, -0.5),
            };
            let (kind, stage) = if n == 1 && doors.contains(&k) { (framing::DOORWAY, HUNG) } else { (WALL, 2) };
            all.add(lie.piece(kind, stage, a, b, if k % 2 == 0 { 1 } else { 0 }, BASE - HIGH - down));
        }
    }
    for t in rect(3, 3) {
        all.add(lie.piece(ROOF, 1, t.0 as f64, t.1 as f64, dice.below(4), BASE));
    }
    all.settle();
    let (one, other) = (off(&all, lie, 3, 3, true), off(&all, lie, 3, 3, false));
    if one.0 < 0.01 && one.1 == 6 && one.2 == 0 { Some(true) } else if other.0 < 0.01 && other.1 == 6 && other.2 == 0 { Some(false) } else { None }
}

fn squares(c: &mut Check, dice: &mut Dice) {
    let mut good = true;
    for n in 0..8 {
        let lie = Lie { x: 12.0, y: 9.0, way: n as f64 * 0.8 };
        for k in 0..4 {
            good = good && over_doors(lie, dice, &[k], 0.0) == Some(k % 2 == 0) && over_doors(lie, dice, &[k], STOREY) == Some(k % 2 == 0);
        }
        let none = over_doors(lie, dice, &[], 0.0);
        good = good && none.is_some() && over_doors(lie, dice, &[0, 1], 0.0) == none;
    }
    c.line(good, "over a square the gable looks the way the door does, also with the door a storey further down; without one, or with doors to both, always the same way");
}

fn damage(c: &mut Check, dice: &mut Dice) {
    let lie = Lie { x: 0.0, y: 0.0, way: 0.4 };
    let mut all = roof(&rect(5, 3), lie, dice, true);
    let as_was = |all: &Blocks, was: &Vec<Built>| all.list.iter().all(|b| was.iter().any(|o| o.x == b.x && o.y == b.y && o.turn == b.turn && o.hid == b.hid));
    let was = all.list.clone();
    let gone = [(2, 1), (0, 0), (4, 2)];
    for t in gone {
        let _ = panel(&all, lie, t).map(|i| all.remove(i));
        all.settle();
    }
    let kept = all.list.len() == 12 && as_was(&all, &was);
    c.line(kept, "with three of its panels gone, two of them from its ends, the others stay as they were");
    // they are put back, turned as may be
    let mut good = true;
    for t in gone {
        all.add(lie.piece(ROOF, 1, t.0 as f64, t.1 as f64, dice.below(4), BASE));
        all.settle();
        good = good && all.list.iter().all(|b| b.gable().is_some());
    }
    let o = off(&all, lie, 5, 3, true);
    c.line(good && o.0 < 0.01 && o.1 == 6 && o.2 == 0, "and one after another put back they fit in at once");
    // one more outside; a whole row; and all of that away again
    all.add(lie.piece(ROOF, 1, 5.0, 0.0, 0, BASE));
    all.settle();
    let mut tiles = rect(5, 3);
    tiles.push((5, 0));
    let slopes = sloped(&all, lie, &tiles);
    for b in 1..3 {
        all.add(lie.piece(ROOF, 1, 5.0, b as f64, 0, BASE));
        all.settle();
    }
    let o = off(&all, lie, 6, 3, true);
    c.line(slopes && o.0 < 0.01 && o.1 == 6 && o.2 == 0, "one put on outside makes it slope to all sides, until the row is full");
    // metal on it does not change it
    let was = all.list.clone();
    for i in 0..all.list.len() {
        let b = all.list[i];
        all.become_kind(i, framing::code(ROOF, 2), b.turn, 1.0);
    }
    stir(&mut all);
    all.settle();
    c.line(as_was(&all, &was), "nor does metal on it");
}

// A piece far off comes and goes: all of it is looked at again.
fn stir(all: &mut Blocks) {
    let far = Lie { x: 9000.0, y: 9000.0, way: 0.0 };
    if all.add(far.piece(WALL, 2, 0.0, 0.0, 0, BASE)) {
        let _ = all.remove(all.list.len() - 1);
    }
}

// What one sees of a roof is there at (x, y, z), `more` closer round it.
fn solid(all: &Blocks, p: [f64; 3], more: f64) -> bool {
    all.list.iter().any(|b| {
        let (u, v) = b.local(p[0], p[1]);
        if u.abs() > HALF + more || v.abs() > HALF + more {
            return false;
        }
        let h = b.height(u.max(-HALF).min(HALF), v.max(-HALF).min(HALF));
        if p[2] <= h + more && p[2] >= h - DECK - more {
            return true;
        }
        let under = b.gable().map_or(false, |g| {
            let a = if g.along_v { v } else { u };
            (g.first && a < -HALF + THIN + more) || (g.last && a > HALF - THIN - more)
        });
        under && p[2] >= b.z - more && p[2] <= h + more
    })
}

fn lines(c: &mut Check, dice: &mut Dice) {
    let mut kinds: Vec<Tiles> = vec![rect(3, 3), rect(5, 3), rect(4, 2), rect(1, 1), rect(7, 7)];
    kinds.extend(shapes().into_iter().map(|s| s.1));
    let (mut hits, mut misses, mut wrong) = (0, 0, 0);
    for tiles in kinds.iter() {
        let lie = Lie { x: 0.0, y: 0.0, way: 6.28 * dice.next() };
        let mut all = roof(tiles, lie, dice, false);
        if tiles.len() == 15 {
            let _ = panel(&all, lie, (2, 1)).map(|i| all.remove(i));
            all.settle();
        }
        for _n in 0..400 {
            let mut end = || -> [f64; 3] {
                let p = lie.at(12.0 * dice.next() - 3.0, 12.0 * dice.next() - 3.0);
                [p.0, p.1, BASE - 60.0 + 200.0 * dice.next()]
            };
            let (p, q) = (end(), end());
            let long = ((q[0] - p[0]) * (q[0] - p[0]) + (q[1] - p[1]) * (q[1] - p[1]) + (q[2] - p[2]) * (q[2] - p[2])).sqrt();
            let at = |t: f64| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t];
            let t = all.enter(p, q, 0.0).0;
            // step by step until the first point in it; nothing thicker than a graze may be passed over or made up
            let steps = (long / 0.25) as usize + 1;
            let first = (0..steps + 1).map(|k| k as f64 / steps as f64).find(|k| solid(&all, at(*k), 0.0));
            match first {
                Some(k) if t <= k + 0.03 / long && (t <= 0.0 || solid(&all, at(t), 0.05)) => hits += 1,
                None if t > 1.0 || solid(&all, at(t), 0.05) => misses += 1,
                _ => wrong += 1,
            }
        }
    }
    c.line(wrong == 0 && hits > 500 && misses > 500, &format!("lines through roofs of all kinds meet what one sees of them, and nothing else: {} do, {} do not, {} wrong", hits, misses, wrong));
}

// A hut in the world, its door in the east wall.
pub(crate) fn hut_of(g: &mut Game, x: f64, y: f64) -> f64 {
    let _ = hut(g, x, y, 2, HUNG, 0);
    let z = door(g).z;
    for i in -1..2 {
        for j in -1..2 {
            let b = up(g, ROOF, 1, x + SIDE * (i as f64), y + SIDE * (j as f64), false, z + HIGH);
            g.world.blocks.add(b);
        }
    }
    g.world.blocks.settle();
    z
}

fn in_the_world(c: &mut Check) {
    let mut g = start();
    let (x, y) = match field(&g) {
        Some(p) => p,
        None => return c.line(false, "there is a level field"),
    };
    let z = hut_of(&mut g, x, y);
    let roofs = |g: &Game| -> Vec<Built> { g.world.blocks.list.iter().filter(|b| framing::kind_of(b.kind) == ROOF).copied().collect() };
    let (ridge, eaves) = (g.world.stand(x + 58.0, y, 1.0e6) - z - HIGH, g.world.stand(x, y + 59.9, 1.0e6) - z - HIGH);
    let dry = g.world.indoors(x, y, z + 20.0) && g.world.sheltered(x + 40.0, y + 40.0, z + 20.0);
    c.line((ridge - DECK - 36.0).abs() < 0.1 && (eaves - DECK).abs() < 0.2 && dry, &format!("a hut of nine tiles has its ridge {:.0} over its eaves, a gable over its door, and is dry and a room", ridge - eaves));
    // from outside: at the gable, at the slope, and over the ridge
    let hit = |g: &Game, a: [f64; 3], b: [f64; 3]| g.world.blocks.enter(a, b, 0.0).0 <= 1.0;
    let high = z + HIGH + DECK + 18.0;
    let at_gable = hit(&g, [x + 300.0, y, high], [x + 50.0, y, high]) && hit(&g, [x - 300.0, y, high], [x - 50.0, y, high]);
    let at_slope = hit(&g, [x, y + 300.0, high], [x, y, high]);
    let over = !hit(&g, [x + 300.0, y, high + 22.0], [x - 300.0, y, high + 22.0]) && !hit(&g, [x + 300.0, y + 50.0, high], [x - 300.0, y + 50.0, high]);
    c.line(at_gable && at_slope && over, "a shot meets the gable and the slope, and goes over the ridge and past the slope");
    // in the text of a base and out of it, and out of one that knows no gables
    let was = roofs(&g);
    let text = g.kept();
    let _ = g.take_kept(&text);
    let same = g.kept() == text && roofs(&g).len() == 9 && roofs(&g).iter().all(|b| was.iter().any(|o| o.x == b.x && o.y == b.y && o.turn == b.turn && o.hid == b.hid));
    let before: String = text.lines().map(|l| {
        let mut w: Vec<String> = l.split(' ').map(|w| w.to_string()).collect();
        if w[0] == "block" && w[1] == framing::code(ROOF, 1).to_string() {
            w[8] = "0".to_string();
        }
        w.join(" ") + "\n"
    }).collect();
    let _ = g.take_kept(&before);
    let gets = before != text && roofs(&g).len() == 9 && roofs(&g).iter().all(|b| was.iter().any(|o| o.x == b.x && o.y == b.y && o.turn == b.turn));
    c.line(same && gets, "it is in the text of a base as it is, and one from before gables has them when it is loaded");
    // a grenade on the roof
    let _ = hut_of(&mut g, x, y);
    let was = roofs(&g);
    let at = [x, y + 40.0, g.world.stand(x, y + 40.0, 1.0e6) + 2.0];
    crate::cabin::boom(&mut g, blast::GRENADE, at);
    crate::cabin::calm(&mut g, 0, 0, 0.0, 120);
    let left = roofs(&g);
    let same = left.iter().all(|b| was.iter().any(|o| o.x == b.x && o.y == b.y && o.turn == b.turn && o.hid == b.hid));
    let worn = left.len() < 9 || left.iter().any(|b| b.left < 1.0);
    c.line(same && worn && g.world.unborne().is_empty(), &format!("a grenade on it: {} of 9 panels are left, all in the shape they had", left.len()));
}

fn cost(c: &mut Check, dice: &mut Dice) {
    let lie = Lie { x: 0.0, y: 0.0, way: 0.3 };
    // (against one as large that slopes to all sides; it is over the open, which costs both the most)
    let time = |all: &mut Blocks| -> f64 {
        let t = Instant::now();
        for _n in 0..50 {
            stir(all);
            all.settle();
        }
        t.elapsed().as_secs_f64() * 1000.0 / 50.0
    };
    let mut less = rect(12, 7);
    less.remove(0);
    let sloped = time(&mut roof(&less, lie, dice, false));
    let mut all = roof(&rect(12, 7), lie, dice, false);
    let settle = time(&mut all);
    let (p, q) = ([-300.0, 40.0, BASE + 30.0], [700.0, 160.0, BASE + 20.0]);
    let t = Instant::now();
    let mut sum = 0.0;
    for n in 0..20000 {
        sum += all.enter(p, [q[0], q[1] + n as f64 * 0.001, q[2]], 0.0).0;
    }
    let line = t.elapsed().as_secs_f64() * 1.0e6 / 20000.0;
    println!("      a roof of 84 panels over the open: {:.3} ms to work out after a change, one that slopes to all sides {:.3}; {:.2} us for a line along it ({:.1})", settle, sloped, line, sum / 20000.0);
    let count = |all: &Blocks, far: f64| -> usize {
        let mut b = fang::batch::Batch::new();
        all.draw(far, 0.0, 0.0, 0.0, &mut b);
        b.triangle_count()
    };
    let (small, tiles) = (roof(&rect(3, 3), lie, dice, false), rect(3, 3).len());
    let (near, far) = (count(&small, 0.0), count(&small, 2000.0));
    c.time(settle < sloped * 1.5 + 1.0, "with gables under half as much again as without, and 1 ms");
    c.line(near < 1500 && far < 250 && far > 0, &format!("a roof of {} panels with its gables is {} triangles, and {} from afar", tiles, near, far));
}

pub fn run(c: &mut Check) {
    println!("gables:");
    let mut dice = Dice(20261228);
    rectangles(c, &mut dice);
    others(c, &mut dice);
    squares(c, &mut dice);
    damage(c, &mut dice);
    lines(c, &mut dice);
    in_the_world(c);
    cost(c, &mut dice);
}
