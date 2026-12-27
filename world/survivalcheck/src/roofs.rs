// Holes in roofs: their outline, which roofs take one, what becomes of them when the house comes down, in a new life and after the game was closed.

use survival::breaking;
use survival::building;
use survival::needs::Needs;
use worldlib::blocks::{self, Built};
use worldlib::game::Game;
use worldlib::housewalk::to_world;
use worldlib::roofs::{self, RoofHole, CORNERS};
use worldlib::ruins::stuff_of;
use worldlib::town::{house_centre, HouseSpec};

use crate::harness::{frame, input, new_game, survival_mut, Check};

fn wait(g: &mut Game, frames: u32) {
    for _n in 0..frames {
        survival_mut(g).foes.list.clear();
        survival_mut(g).needs = Needs::new();
        frame(g, &input(0, 0));
    }
}

fn open_houses(g: &Game) -> Vec<HouseSpec> {
    let mut out = Vec::new();
    for s in g.world.slots.iter() {
        if s.live {
            for h in s.open.iter() {
                out.push(h.spec);
            }
        }
    }
    out
}

// How many holes the open house of this lot has.
fn has(g: &Game, s: &HouseSpec) -> Option<usize> {
    for slot in g.world.slots.iter() {
        if slot.live {
            for h in slot.open.iter() {
                if h.spec.lcx == s.lcx && h.spec.lcy == s.lcy {
                    return Some(h.roofs.len());
                }
            }
        }
    }
    None
}

// The outline: each piece convex and the right way round, none beyond the hole's length and width, and it looks torn and is no slit.
fn outline(c: &mut Check, s: &HouseSpec) {
    let (x, y) = house_centre(s);
    let (mut bent, mut beyond, mut empty, mut larger, mut n) = (0, 0, 0, 0, 0);
    let (mut least, mut most) = (1.0f64, 0.0f64);
    for i in 0..300 {
        let t = i as f32 * 0.37;
        let (long, wide) = (30.0 + (i % 23) as f64 * 11.0, 14.0 + (i % 7) as f64 * 5.0);
        let h = RoofHole::new(s, x + (i % 11) as f64 * 9.0, y - (i % 13) as f64 * 7.0, fang::math::cos(t) as f64, fang::math::sin(t) as f64, long.max(wide), wide);
        for q in h.shapes(1.0).iter() {
            for k in 0..CORNERS {
                let (a, b, d) = (q.p[k], q.p[(k + 1) % CORNERS], q.p[(k + 2) % CORNERS]);
                if (b.0 - a.0) * (d.1 - b.1) - (b.1 - a.1) * (d.0 - b.0) <= 0.0 {
                    bent += 1;
                }
                let (u, v) = h.along(a.0, a.1);
                if u.abs() > h.long + 0.001 || v.abs() > h.wide + 0.001 {
                    beyond += 1;
                }
            }
        }
        if !h.covers(h.a, h.f, 1.0) {
            empty += 1;
        }
        let (mut inside, mut all) = (0, 0);
        for j in 0..40 {
            for k in 0..20 {
                let (u, v) = (((j as f64 + 0.5) / 20.0 - 1.0) * h.long, ((k as f64 + 0.5) / 10.0 - 1.0) * h.wide);
                let (a, f) = (h.a + u * h.ua - v * h.uf, h.f + u * h.uf + v * h.ua);
                all += 1;
                if h.covers(a, f, 1.0) {
                    inside += 1;
                } else if h.covers(a, f, 0.85) {
                    larger += 1;
                }
            }
        }
        let part = inside as f64 / all as f64;
        least = least.min(part);
        most = most.max(part);
        n += 1;
    }
    c.line(bent == 0 && beyond == 0 && empty == 0, &format!("{} holes: {} corners turn the wrong way, {} lie beyond the length and width, {} have no middle", n, bent, beyond, empty));
    c.line(least > 0.45 && most < 0.98, &format!("their outline is torn: it takes {:.0} to {:.0} % of its length times its width; {} points of the smaller hole in the ceiling are not under it", least * 100.0, most * 100.0, larger));
}

pub fn run(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).foes.nobody = true;
    survival_mut(&mut g).newcomer = false;
    wait(&mut g, 90);
    let homes = open_houses(&g);
    let s = match homes.iter().find(|s| roofs::may_open(s) && s.pitched && s.civic == 0) {
        Some(s) => *s,
        None => {
            c.line(false, "no home with a pitched roof round the start");
            return;
        }
    };
    outline(c, &s);
    // it is there, over the right place, and the house is made again with it
    let whole = g.fingerprint();
    let (x, y) = house_centre(&s);
    let (px, py) = to_world(&s, s.shift + 40.0, s.front_b - s.d * 0.5 + 10.0);
    let made = g.world.open_roof(&s, RoofHole::new(&s, px, py, 0.6, 0.8, 70.0, 26.0));
    let marked = g.fingerprint() != whole;
    wait(&mut g, 4);
    let far = to_world(&s, s.shift - s.w * 0.5 + 5.0, s.front_b - 5.0);
    let there = g.world.doors.roof_hole(&s, px, py).is_some() && g.world.doors.roof_hole(&s, far.0, far.1).is_none();
    c.line(made && marked && there && has(&g, &s) == Some(1), &format!("a hole in the roof of a home of {:.1} x {:.1} m: the house has it, the world's mark is another", s.w * 0.03, s.d * 0.03));
    // what takes none
    let mut n = 1;
    while n < 20 && g.world.open_roof(&s, RoofHole::new(&s, x, y, 1.0, n as f64 * 0.1, 40.0, 20.0)) {
        n += 1;
    }
    let beside = g.world.open_roof(&s, RoofHole::new(&s, x + s.w + s.d, y, 1.0, 0.0, 40.0, 20.0));
    let (mut hold, mut opened) = (0, 0);
    for q in homes.iter() {
        if stuff_of(q).map_or(true, |k| k == breaking::CONCRETE) {
            hold += 1;
            let (hx, hy) = house_centre(q);
            opened += if g.world.open_roof(q, RoofHole::new(q, hx, hy, 1.0, 0.0, 40.0, 20.0)) { 1 } else { 0 };
        }
    }
    c.line(n == roofs::OF_A_HOUSE && !beside && opened == 0, &format!("a roof takes {} holes, none beside the house, and {} of {} roofs that hold take one", n, opened, hold));
    // kept with something built beside it, and put back
    let at = to_world(&s, s.shift, s.front_b - s.d - 80.0);
    let z = g.world.footing(at.0, at.1);
    let cube = Built { kind: building::WOOD, x: at.0, y: at.1, ux: 1.0, uy: 0.0, z: z, foot: z, turn: blocks::WEST, over: false, left: 1.0, hid: 0 };
    let _ = g.world.blocks.add(cube);
    let text = g.kept();
    let lines = text.lines().filter(|l| l.starts_with("roof ")).count();
    let before = g.world.doors.roofs.clone();
    let mut again = new_game();
    let built = again.take_kept(&text);
    let same = again.world.doors.roofs == before && again.kept() == text;
    c.line(lines == n && built > 0 && same, &format!("after the game was closed: {} holes were written down, and {} are there again", lines, again.world.doors.roofs.len()));
    let mut odd = new_game();
    let torn: String = text.lines().map(|l| if l.starts_with("roof ") { format!("{}9\nroof 1 2 3\n", &l[..l.len() - 6]) } else { format!("{}\n", l) }).collect();
    let _ = odd.take_kept(&torn);
    c.line(odd.world.doors.roofs.iter().all(|h| h.is_sound()), &format!("lines that make no sense make no hole that makes none ({} came of {})", odd.world.doors.roofs.len(), n));
    // a new life near something built, and without
    g.world.renew();
    let kept = g.world.doors.roofs.len();
    g.world.blocks.clear();
    g.world.renew();
    wait(&mut g, 4);
    c.line(kept == n && g.world.doors.roofs.is_empty() && has(&g, &s) == Some(0), &format!("a new life leaves the {} holes by something built, and mends the roof without", kept));
    // the house comes down with it
    let opened = g.world.open_roof(&s, RoofHole::new(&s, px, py, 0.6, 0.8, 70.0, 26.0));
    wait(&mut g, 4);
    let razed = g.world.raze(&s, (g.ch.x, g.ch.y));
    let falls = g.world.ruins.list.last().map_or(0, |r| r.roofs.len());
    c.line(opened && razed && falls == 1 && g.world.doors.roofs.is_empty(), &format!("a house that comes down takes its {} holes with it ({} stay), and the picture of its fall knows them ({})", falls, g.world.doors.roofs.len(), razed));
    // the console's word
    let mut g = new_game();
    wait(&mut g, 60);
    let said = g.hole_word(&format!("{} {} turn 45 long 60 wide 20", x, y), [0.0; 3], [1.0, 0.0, 0.0]);
    let odd = [g.hole_word("here", [0.0; 3], [1.0, 0.0, 0.0]), g.hole_word("1 2 turn", [0.0; 3], [1.0, 0.0, 0.0]), g.hole_word(&format!("{} {} long 5 wide 20", x, y), [0.0; 3], [1.0, 0.0, 0.0])];
    c.line(g.world.doors.roofs.len() == 1, &format!("hole X Y says \"{}\"; without sense \"{}\", \"{}\", \"{}\"", said, odd[0], odd[1], odd[2]));
}
