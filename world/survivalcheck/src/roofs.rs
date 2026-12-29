// Holes in roofs: their outline, which roofs take one, what becomes of them when the house comes down, in a new life and after the game was closed.

use survival::breaking;
use survival::building;
use survival::foe;
use survival::needs::Needs;
use survival::senses::Mind;
use survival::timber;
use worldlib::blocks::{self, Built};
use worldlib::game::Game;
use worldlib::housewalk::{to_local, to_world};
use worldlib::logs;
use worldlib::obstacle::{Obstacle, KIND_TRUNK};
use worldlib::roofs::{self, RoofHole, CORNERS};
use worldlib::ruins::stuff_of;
use worldlib::survive::EventKind;
use worldlib::town::{house_centre, HouseSpec};

use crate::collapse::{before, columns, game, knock, public, round_about, typical, walk, Column};
use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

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
    c.line(g.world.doors.roofs.len() == 1 && said == "a hole in the roof" && odd[0].starts_with("hole X Y (") && odd[1] == odd[0] && odd[2] == "not there", &format!("hole X Y says \"{}\"; without sense \"{}\", \"{}\", \"{}\"", said, odd[0], odd[1], odd[2]));
    on_houses(c);
    on_concrete(c);
    kept_and_cost(c);
}

// ---- a tree comes down on a house ----

fn trees(g: &Game) -> Vec<Obstacle> {
    let mut out: Vec<Obstacle> = Vec::new();
    for s in g.world.slots.iter() {
        for o in s.obs.iter() {
            if s.live && o.kind == KIND_TRUNK {
                out.push(*o);
            }
        }
    }
    out
}

fn homes_open(g: &Game) -> Vec<HouseSpec> {
    open_houses(g).into_iter().filter(|s| s.civic == 0).collect()
}

fn high_of(g: &Game, o: &Obstacle) -> f64 {
    o.crown_top.max(o.top) - g.world.footing(o.x, o.y) - 20.0
}

// Trees of three sizes, as they grow round here: small, middle and large.
fn sizes(g: &Game) -> Option<[Obstacle; 3]> {
    let mut grown: Vec<Obstacle> = trees(g);
    grown.sort_by(|a, b| high_of(g, a).partial_cmp(&high_of(g, b)).unwrap_or(std::cmp::Ordering::Equal));
    if grown.len() < 10 {
        return None;
    }
    Some([grown[grown.len() / 5], grown[grown.len() / 2], grown[grown.len() * 19 / 20]])
}

fn moved(g: &Game, o: &Obstacle, x: f64, y: f64) -> Obstacle {
    let up = g.world.footing(x, y) - g.world.footing(o.x, o.y);
    Obstacle { x: x, y: y, z0: o.z0 + up, top: o.top + up, crown_z0: o.crown_z0 + up, crown_top: o.crown_top + up, ..*o }
}

// Where a tree stands to fall on the house from side `side` (0 back, 1 front, 2 and 3 the ends), at `along` of it, and which way it goes; None:
// there is no open ground there.
fn spot(g: &mut Game, s: &HouseSpec, side: u32, along: f64, back: f64) -> Option<((f64, f64), (f64, f64))> {
    let (a, f, da, df) = match side {
        0 => (s.shift + (along - 0.5) * s.w, s.front_b - s.d, 0.0, -1.0),
        1 => (s.shift + (along - 0.5) * s.w, s.front_b, 0.0, 1.0),
        2 => (s.shift - s.w * 0.5, s.front_b - s.d * (1.0 - along), -1.0, 0.0),
        _ => (s.shift + s.w * 0.5, s.front_b - s.d * (1.0 - along), 1.0, 0.0),
    };
    let stump = to_world(s, a + da * back, f + df * back);
    let wall = to_world(s, a, f);
    let ground = g.world.footing(stump.0, stump.1);
    let (mut x, mut y) = stump;
    let mut near = Vec::new();
    if (ground - s.base - 18.0).abs() > 40.0 || g.world.water_over(x, y) > 0.0 || g.world.indoors(x, y, ground + 30.0) || g.world.collide_circle(&mut x, &mut y, 14.0, ground, &mut near) {
        return None;
    }
    Some((stump, ((wall.0 - stump.0) / back, (wall.1 - stump.1) / back)))
}

fn fell(g: &mut Game, tree: &Obstacle, at: ((f64, f64), (f64, f64))) -> bool {
    let o = moved(g, tree, (at.0).0, (at.0).1);
    let near = (g.ch.x, g.ch.y);
    g.world.fell_tree(&o, at.1, 20.0, near)
}

// What the fall did: (the house cracked, it groaned, how many frames).
fn settle(g: &mut Game, s: &HouseSpec) -> (bool, bool, u32) {
    let (mut frames, mut cracked, mut groaned) = (0, false, false);
    while frames < 900 {
        wait(g, 1);
        frames += 1;
        cracked = cracked || g.world.ruins.cracks.iter().any(|q| q.spec.lcx == s.lcx && q.spec.lcy == s.lcy);
        groaned = groaned || seen(g, EventKind::HouseGroans) > 0;
        if cracked || g.world.logs.list.iter().all(|l| l.still() && l.told == logs::LANDED) {
            break;
        }
    }
    (cracked, groaned, frames)
}

// Everything whole again, and nothing lying about.
fn mend(g: &mut Game) {
    g.world.ruins.cracks.clear();
    g.world.mend_walls();
    g.world.logs.clear();
    wait(g, 3);
}

fn holes_of(g: &Game, s: &HouseSpec) -> Vec<RoofHole> {
    g.world.doors.roofs.iter().filter(|h| h.lot_x == s.lcx && h.lot_y == s.lcy).copied().collect()
}

fn pieces_of(g: &Game, s: &HouseSpec) -> u32 {
    g.world.doors.holes.iter().filter(|w| w.lot_x == s.lcx && w.lot_y == s.lcy && w.left <= 0.0).count() as u32
}

// How the parts of the fallen tree lie: how deep the worst is in something that should hold it, and how far above all the nearest of them hangs.
fn lies(g: &Game, s: &HouseSpec) -> (f64, f64) {
    let mut near = Vec::new();
    let (mut deep, mut gap) = (0.0f64, 1.0e9f64);
    for l in g.world.logs.list.iter() {
        let (mut over, mut least) = (false, 1.0e9f64);
        let mut h = l.low() + 1.0;
        // (the thin top of a whole tree gives way, and the very end of a part may touch)
        while h < if l.part == 0 { l.top().min(l.high * 0.96) } else { l.top() } - 12.0 {
            let p = l.point(h);
            let (a, f) = to_local(s, p[0], p[1]);
            let under = g.world.bears(p[0], p[1], 1.0e9, &mut near) - (p[2] - l.thick(h));
            if (a - s.shift).abs() <= s.w * 0.5 && f <= s.front_b && f >= s.front_b - s.d {
                over = true;
                deep = deep.max(under);
            }
            // (what is not at its lower end; a wall holds what leans against it)
            if h > l.low() + 60.0 || l.part > 0 {
                let by = (a - s.shift).abs() <= s.w * 0.5 + 8.0 && f <= s.front_b + 8.0 && f >= s.front_b - s.d - 8.0;
                least = least.min(if by && p[2] - l.thick(h) < s.top() { 0.0 } else { -under });
            }
            h += 4.0;
        }
        if over {
            gap = gap.min(least);
        }
    }
    (deep, if gap > 1.0e8 { 0.0 } else { gap })
}

const STUCK: f64 = 14.0; // deeper than this in what should hold it, a trunk sticks in it,
const AIR: f64 = 24.0; // and no nearer than this to anything, it hangs in the air

// A tree felled onto each of many houses: does the trunk come to rest well, and what does it do to them? (`survivalcheck roofsurvey`)
pub fn survey(c: &mut Check) {
    let most = 200;
    let mut g = new_game();
    survival_mut(&mut g).foes.nobody = true;
    survival_mut(&mut g).newcomer = false;
    g.world.set_rich(true);
    g.world.set_forest(true);
    wait(&mut g, 90);
    let grown = match sizes(&g) {
        Some(q) => q,
        None => return c.line(false, "there are trees"),
    };
    let start = (g.ch.x, g.ch.y);
    let mut done: Vec<(f64, f64)> = Vec::new();
    // of each size: houses, stuck, in the air, with a hole, with pieces out, cracked, groaning, in parts, pieces, holes' length
    let mut sum = [[0.0f64; 10]; 3];
    let mut n = 0u32;
    'places: for place in 0..320 {
        if place > 0 {
            // out from the start, ring by ring
            let k = place as f64;
            let t = (k * 2.39996) as f32;
            let r = 2500.0 * k.sqrt();
            g.teleport(start.0 + r * fang::math::cos(t) as f64, start.1 + r * fang::math::sin(t) as f64, 0.0);
            wait(&mut g, 50);
        }
        for s in homes_open(&g) {
            if n >= most {
                break 'places;
            }
            if done.contains(&(s.lcx, s.lcy)) || stuff_of(&s).is_none() || !homes_open(&g).iter().any(|q| q.lcx == s.lcx && q.lcy == s.lcy) {
                continue;
            }
            done.push((s.lcx, s.lcy));
            let size = (n % 3) as usize;
            let high = high_of(&g, &grown[size]);
            // a side and a place along it that has open ground before it
            let mut at = None;
            for turn in 0..4 {
                let along = 0.5 + 0.3 * (((n * 7 + turn) % 3) as f64 - 1.0);
                at = spot(&mut g, &s, (turn + n / 3) % 4, along, high * (0.3 + 0.1 * ((n / 4) % 3) as f64));
                if at.is_some() {
                    break;
                }
            }
            g.world.mend_walls();
            g.world.logs.clear();
            match at {
                Some(at) => {
                    if !fell(&mut g, &grown[size], at) {
                        continue;
                    }
                }
                None => continue,
            }
            let (cracked, groaned, _frames) = settle(&mut g, &s);
            let (deep, gap) = if cracked { (0.0, 0.0) } else { lies(&g, &s) };
            let on = g.world.logs.list.iter().any(|l| {
                let mut h = l.low();
                while h < l.top() {
                    let p = l.point(h);
                    let (a, f) = to_local(&s, p[0], p[1]);
                    if (a - s.shift).abs() <= s.w * 0.5 && f <= s.front_b && f >= s.front_b - s.d {
                        return true;
                    }
                    h += 6.0;
                }
                false
            });
            // (and a house that is no longer there: the tree that fell on the player has sent him to another place)
            if !on || !cracked && !homes_open(&g).iter().any(|q| q.lcx == s.lcx && q.lcy == s.lcy) {
                mend(&mut g);
                continue;
            }
            n += 1;
            let holes = holes_of(&g, &s);
            let pieces = pieces_of(&g, &s);
            let what = [1.0, if deep > STUCK { 1.0 } else { 0.0 }, if gap > AIR { 1.0 } else { 0.0 }, if holes.is_empty() { 0.0 } else { 1.0 }, if pieces > 0 { 1.0 } else { 0.0 },
                if cracked { 1.0 } else { 0.0 }, if groaned && !cracked { 1.0 } else { 0.0 }, if g.world.logs.list.len() > 1 { 1.0 } else { 0.0 }, pieces as f64, holes.iter().map(|h| 2.0 * h.long).sum::<f64>()];
            for k in 0..10 {
                sum[size][k] += what[k];
            }
            if deep > STUCK || gap > AIR {
                println!("      #{} {} tree at {:.0},{:.0}: {} storeys of stuff {}, {} pieces out, {} holes, {:.0} deep, {:.0} in the air", n, ["small", "middle", "large"][size], (at.map_or((0.0, 0.0), |q| q.0)).0, (at.map_or((0.0, 0.0), |q| q.0)).1, s.storeys, stuff_of(&s).unwrap_or(0), pieces, holes.len(), deep, gap);
            }
            mend(&mut g);
        }
    }
    for k in 0..3 {
        let q = &sum[k];
        println!("      {} trees ({:.0} m, radius {:.0}): {} houses, {} stuck, {} in the air, {} with a roof hole ({:.0} long), {} with pieces out ({:.1} each), {} groan, {} come down, {} broke in parts",
            ["small", "middle", "large"][k], high_of(&g, &grown[k]) * 0.03, grown[k].hu, q[0], q[1], q[2], q[3], q[9] / q[3].max(1.0), q[4], q[8] / q[4].max(1.0), q[6], q[5], q[7]);
    }
    let (houses, stuck, air) = (sum[0][0] + sum[1][0] + sum[2][0], sum[0][1] + sum[1][1] + sum[2][1], sum[0][2] + sum[1][2] + sum[2][2]);
    c.line(houses >= most as f64 * 0.75 && stuck * 20.0 <= houses && air * 20.0 <= houses, &format!("a tree on each of {} houses: the trunk sticks in something in {} and hangs in the air in {}", houses, stuck, air));
}

// Fells `tree` onto the house from a side with room, always the same one for the same house. None: there is no room.
fn onto(g: &mut Game, s: &HouseSpec, tree: &Obstacle) -> Option<((f64, f64), (f64, f64))> {
    for back in [0.4, 0.3, 0.55] {
        for side in [0, 2, 3, 1] {
            for along in [0.5, 0.25, 0.75] {
                if let Some(at) = spot(g, s, side, along, high_of(g, tree) * back) {
                    if fell(g, tree, at) {
                        return Some(at);
                    }
                }
            }
        }
    }
    None
}

// The player's health lost while the tree comes down, with him at (x, y, z).
fn under_it(g: &mut Game, at: (f64, f64, f64)) -> f64 {
    g.ch.place(at.0, at.1, 0.0);
    g.ch.z = at.2;
    survival_mut(g).needs = Needs::new();
    let before = survival(g).needs.health;
    let mut least = before;
    for _n in 0..600 {
        frame(g, &input(0, 0));
        least = least.min(survival(g).needs.health);
        if g.world.logs.list.iter().all(|l| l.still() && l.told == logs::LANDED) {
            break;
        }
    }
    before - least
}

// How often the house groans as one more piece of its wall goes.
fn knocked(g: &mut Game, list: &mut Vec<Column>) -> u32 {
    while let Some(q) = list.pop() {
        if knock(g, &q) {
            return seen(g, EventKind::HouseGroans);
        }
    }
    99
}

// The top storey's floor under the middle of the first hole of the house, in the world.
fn under_hole(g: &Game, s: &HouseSpec, storey: i32) -> Option<(f64, f64, f64)> {
    let h = holes_of(g, s).first().copied()?;
    let (x, y) = to_world(s, h.a, h.f);
    let walk = walk(g, (s.lcx, s.lcy))?;
    Some((x, y, walk.floor_z(if storey < 0 { walk.storeys - 1 } else { storey as usize })))
}

// Concrete keeps its walls and its roof, whatever tree comes down on it. (Only public buildings are of concrete. A game of its own: the search ends in another town.)
fn on_concrete(c: &mut Check) {
    let mut g = game();
    g.world.set_rich(true);
    g.world.set_forest(true);
    wait(&mut g, 90);
    let (grown, s) = match (sizes(&g), public(&mut g, breaking::CONCRETE)) {
        (Some(grown), Some(s)) => (grown, s),
        _ => return c.line(false, "there are trees of three sizes and a public building of concrete"),
    };
    let (mut least, mut holes, mut struck) = (100, 0, 0);
    for size in 0..3 {
        mend(&mut g);
        let solid = columns(&g, (s.lcx, s.lcy));
        if solid.is_empty() || onto(&mut g, &s, &grown[size]).is_none() {
            return c.line(false, "the building of concrete has walls, and there is room for a tree before it");
        }
        let _ = settle(&mut g, &s);
        // (that it does lie on the building)
        let on = |l: &logs::Log| (0..60).map(|n| l.point(l.low() + (l.top() - l.low()) * n as f64 / 60.0)).any(|p| worldlib::housechange::over(&s, p[0], p[1], 0.0) && p[2] > s.top() - 10.0);
        struck += g.world.logs.list.iter().any(|l| on(l)) as u32;
        least = least.min(solid.iter().filter(|q| g.world.wall_met([q.p.0, q.p.1, q.z], [q.q.0, q.q.1, q.z], true).map_or(false, |m| !g.world.wall_gone(&m))).count() * 100 / solid.len());
        holes += holes_of(&g, &s).len();
    }
    c.line(struck == 3 && least >= 99 && holes == 0, &format!("concrete keeps its walls and its roof under each of {} trees that lie on it ({} of a hundred places at the least, {} holes)", struck, least, holes));
}

// A tree comes down on a house (docs/design/destruction.md, "A house takes the blow").
fn on_houses(c: &mut Check) {
    let mut g = game();
    g.world.set_rich(true);
    g.world.set_forest(true);
    wait(&mut g, 90);
    let grown = match sizes(&g) {
        Some(q) => q,
        None => return c.line(false, "there are trees of three sizes"),
    };
    // the V, the hole and how the trunk lies, in each stuff
    let mut out = [[0u32; 3]; 4];
    let (mut holed, mut bad, mut worst) = (0, 0, (0.0f64, 0.0f64));
    let (mut down, mut fallen) = ([0u32; 4], [0u32; 4]);
    for (k, what) in [breaking::SIDING, breaking::RENDER, breaking::BRICK].iter().enumerate() {
        let s = match typical(&mut g, *what, 1).or_else(|| typical(&mut g, *what, 0)) {
            Some(s) => s,
            None => {
                return c.line(false, "there are houses of wood, render and brick");
            }
        };
        for size in 0..3 {
            mend(&mut g);
            if onto(&mut g, &s, &grown[size]).is_none() {
                return c.line(false, "there is room for a tree before the house");
            }
            let (cracked, _groaned, _frames) = settle(&mut g, &s);
            out[k][size] = pieces_of(&g, &s);
            down[k] += if cracked { 1 } else { 0 };
            fallen[k] += 1;
            if size == 2 && !holes_of(&g, &s).is_empty() {
                holed += 1;
            }
            if !cracked {
                let (deep, gap) = lies(&g, &s);
                bad += if deep > STUCK || gap > AIR { 1 } else { 0 };
                if deep > STUCK || gap > AIR {
                    println!("      stuff {} size {}: {:.0} deep, {:.0} in the air; holes {}", what, size, deep, gap, holes_of(&g, &s).len());
                    for l in g.world.logs.list.iter() {
                        let (p, q) = (l.point(l.low()), l.point(l.top()));
                        let (a, b) = (to_local(&s, p[0], p[1]), to_local(&s, q[0], q[1]));
                        println!("        part {} {:.0}..{:.0} rest {:.2} from {:.0},{:.0},{:.0} to {:.0},{:.0},{:.0}; house a {:.0}..{:.0} f {:.0}..{:.0} top {:.0}", l.part, l.low(), l.top(), l.rest, a.0, a.1, p[2] - s.base, b.0, b.1, q[2] - s.base, s.shift - s.w * 0.5, s.shift + s.w * 0.5, s.front_b - s.d, s.front_b, s.top() - s.base);
                    }
                    for h in holes_of(&g, &s) {
                        println!("        hole at {:.0},{:.0} way {:.1},{:.1} long {:.0} wide {:.0}", h.a, h.f, h.ua, h.uf, h.long, h.wide);
                    }
                }
                worst = (worst.0.max(deep), worst.1.max(gap));
            }
        }
    }
    let v = out[0][2] >= 4 && out[0][0] <= out[0][1] && out[0][1] <= out[0][2] && out[2][2] >= 1 && out[2][2] < out[0][2] && out[1][2] >= out[2][2];
    c.line(v, &format!("pieces out under a small, a middle and a large tree: wood {}, {}, {}; render {}, {}, {}; brick {}, {}, {}", out[0][0], out[0][1], out[0][2], out[1][0], out[1][1], out[1][2], out[2][0], out[2][1], out[2][2]));
    c.line(holed == 3, &format!("a large tree opens the roof of {} of 3 (wood, render, brick)", holed));
    c.line(bad == 0, &format!("and the trunk comes to rest: at the worst {:.0} into what holds it and {:.0} above all ({} of them badly)", worst.0, worst.1, bad));

    // who is under it
    let two = match typical(&mut g, breaking::SIDING, 2).or_else(|| typical(&mut g, breaking::RENDER, 2)) {
        Some(s) => s,
        None => return c.line(false, "there is a house of two storeys"),
    };
    mend(&mut g);
    let at = match onto(&mut g, &two, &grown[2]) {
        Some(at) => at,
        None => return c.line(false, "there is room for a tree before the house of two storeys"),
    };
    let _ = settle(&mut g, &two);
    let (up, low) = match (under_hole(&g, &two, -1), under_hole(&g, &two, 0)) {
        (Some(up), Some(low)) => (up, low),
        _ => return c.line(false, "the large tree opens the roof of the house of two storeys"),
    };
    mend(&mut g);
    let above = survival_mut(&mut g).foes.spawn(foe::WALKER, up.0, up.1, up.2, 0.0, Mind::Idle, false);
    let below = survival_mut(&mut g).foes.spawn(foe::WALKER, low.0, low.1, low.2, 0.0, Mind::Idle, false);
    let _ = fell(&mut g, &grown[2], at);
    for _n in 0..600 {
        survival_mut(&mut g).needs = Needs::new();
        // (they stay where they are, and do not stroll out from under it)
        for z in survival_mut(&mut g).foes.list.iter_mut() {
            z.timer = 100.0;
        }
        frame(&mut g, &input(0, 0));
        if g.world.logs.list.iter().all(|l| l.still() && l.told == logs::LANDED) {
            break;
        }
    }
    let health = |g: &Game, id: u32| survival(g).foes.list.iter().find(|z| z.id == id).map_or(0.0, |z| if z.alive() { z.hp } else { 0.0 });
    let (a, b) = (health(&g, above), health(&g, below));
    survival_mut(&mut g).foes.list.clear();
    mend(&mut g);
    let _ = fell(&mut g, &grown[2], at);
    let hurt = under_it(&mut g, up);
    c.line(a <= 0.0 && b >= foe::def(foe::WALKER).hp && hurt >= timber::UNDER_TRUNK * 0.5, &format!("under the hole in the top storey a walker is left with {:.0} and the player loses {:.0}; a walker on the floor below keeps {:.0}", a, hurt, b));

    // whoever walks into a hole falls into the room
    mend(&mut g);
    let (cx, cy) = house_centre(&two);
    let (x, y) = (cx + 6.0, cy + 6.0);
    before(&mut g, &two);
    let roof = g.world.stand(x, y, two.top() + 1000.0);
    let inside = [x, y, two.base + 40.0];
    let above_it = [x, y, roof + 150.0];
    let mut scratch = Vec::new();
    let shut = g.world.sight_blocked(above_it, inside, &mut scratch).is_some();
    let made = g.world.open_roof(&two, RoofHole::new(&two, x, y, 1.0, 0.0, 70.0, 30.0));
    wait(&mut g, 4);
    let top = walk(&g, (two.lcx, two.lcy)).map_or(0.0, |h| h.floor_z(h.storeys - 1));
    let top_floor = [x, y, top + 30.0];
    let through = g.world.sight_blocked(above_it, top_floor, &mut scratch).is_none() && g.world.sight_blocked(top_floor, above_it, &mut scratch).is_none();
    let beside = g.world.sight_blocked([x + 120.0, y + 120.0, roof + 150.0], [x + 120.0, y + 120.0, top + 30.0], &mut scratch).is_some();
    c.line(shut && made && through && beside, &format!("a shot goes through the hole, from above and from below (not before: {}), and not beside it", shut));
    g.ch.place(x, y, 0.0);
    g.ch.z = roof;
    survival_mut(&mut g).needs = Needs::new();
    let was = survival(&g).needs.health;
    for _n in 0..120 {
        frame(&mut g, &input(0, 0));
    }
    c.line((g.ch.z - top).abs() < 2.0 && survival(&g).needs.health < was, &format!("one who stands on the roof over it falls {:.1} m to the floor of the top storey and loses {:.0}", (roof - g.ch.z) * 0.03, was - survival(&g).needs.health));

    // the load: a tree lying on a house makes it groan sooner, and no longer when it is gone
    mend(&mut g);
    let loaded = match typical(&mut g, breaking::SIDING, 2).or_else(|| typical(&mut g, breaking::RENDER, 2)) {
        Some(s) => s,
        None => return c.line(false, "there is a house of two storeys"),
    };
    let mut round = round_about(&columns(&g, (loaded.lcx, loaded.lcy)));
    round.reverse();
    // how many pieces go until it groans
    let until = |g: &mut Game, list: &mut Vec<Column>| {
        let mut n = 1;
        while n < 60 && knocked(g, list) == 0 {
            n += 1;
        }
        n
    };
    if onto(&mut g, &loaded, &grown[2]).is_none() {
        return c.line(false, "there is room for a tree before the house of two storeys");
    }
    let (cracked, _groaned, _frames) = settle(&mut g, &loaded);
    let load = walk(&g, (loaded.lcx, loaded.lcy)).map_or(0.0, |h| worldlib::survive_timber::load_on(&g.world, h));
    wait(&mut g, 150);
    let mut list = round.clone();
    let with = until(&mut g, &mut list);
    g.world.logs.clear();
    wait(&mut g, 150);
    // (the next piece is not heard, and then the house groans again when it is as far gone as without a tree: it has stopped, not fallen silent)
    let after = knocked(&mut g, &mut list);
    let again = with + 1 + if after == 0 { until(&mut g, &mut list) } else { 0 };
    mend(&mut g);
    wait(&mut g, 150);
    let without = until(&mut g, &mut round.clone());
    c.line(!cracked && load > 0.0 && with < without && after == 0 && again == without, &format!("a large tree on a house of two storeys (load {:.2}): it groans at the {}. piece of its wall, without the tree at the {}.; with the tree gone after it groaned, again at the {}.", load, with, without, again));

    // a big tree brings a wooden bungalow down
    mend(&mut g);
    let mut wooden_down = 0;
    let mut tried = 0;
    let bungalow = typical(&mut g, breaking::SIDING, 1);
    if let Some(s) = bungalow {
        for _n in 0..2 {
            if onto(&mut g, &s, &grown[2]).is_some() {
                tried += 1;
                if settle(&mut g, &s).0 {
                    wooden_down += 1;
                    break;
                }
            }
        }
    }
    c.line(wooden_down == 1 && down[2] == 0, &format!("a wooden house of one storey comes down under a large tree (at the {}. one; the brick house {} times)", tried, down[2]));
}

// The hole and the log are there after the game was closed, the same twice leaves the same marks, and what it costs.
fn kept_and_cost(c: &mut Check) {
    let run = |g: &mut Game| {
        g.world.set_rich(true);
        g.world.set_forest(true);
        wait(g, 90);
        let grown = sizes(g)?;
        let s = typical(g, breaking::SIDING, 2).or_else(|| typical(g, breaking::RENDER, 2))?;
        onto(g, &s, &grown[2])?;
        let mut longest = 0.0f64;
        let mut all = 0.0;
        let mut n = 0;
        while n < 600 && !g.world.logs.list.iter().all(|l| l.still() && l.told == logs::LANDED) {
            survival_mut(g).needs = Needs::new();
            let from = std::time::Instant::now();
            frame(g, &input(0, 0));
            let took = from.elapsed().as_secs_f64() * 1000.0;
            longest = longest.max(took);
            all += took;
            n += 1;
        }
        Some((s, grown, longest, all / n as f64))
    };
    let mut g = game();
    let (s, grown, longest, usual) = match run(&mut g) {
        Some(q) => q,
        None => return c.line(false, "a tree falls onto a house of two storeys"),
    };
    let mark = g.fingerprint();
    // (what is kept is what is round something built)
    for (x, y) in [(s.lcx, s.lcy), g.world.logs.list.first().map_or((s.lcx, s.lcy), |l| (l.x, l.y))] {
        let z = g.world.footing(x, y);
        let _ = g.world.blocks.add(Built { kind: building::WOOD, x: x, y: y, ux: 1.0, uy: 0.0, z: z + 2000.0, foot: z, turn: blocks::WEST, over: false, left: 1.0, hid: 0 });
    }
    let text = g.kept();
    let mut other = game();
    let same = run(&mut other).is_some() && other.fingerprint() == mark;
    c.line(same, "the same twice leaves the same marks");
    let holes = holes_of(&g, &s);
    let parts = g.world.logs.list.len();
    let mut again = game();
    let built = again.take_kept(&text);
    again.teleport(g.ch.x, g.ch.y, 0.0);
    wait(&mut again, 90);
    let there = holes_of(&again, &s) == holes && again.world.logs.list.len() == parts && pieces_of(&again, &s) == pieces_of(&g, &s);
    c.line(built > 0 && !holes.is_empty() && there, &format!("after the game was closed {} holes, {} parts of the tree and {} pieces out of the wall are there again", holes_of(&again, &s).len(), again.world.logs.list.len(), pieces_of(&again, &s)));
    // many logs lie about, some of them on houses
    let mut onto_houses = 0;
    let homes = homes_open(&g);
    for q in homes.iter() {
        if onto_houses < 10 && (q.lcx != s.lcx || q.lcy != s.lcy) && onto(&mut g, q, &grown[1]).is_some() {
            onto_houses += 1;
            let _ = settle(&mut g, q);
        }
    }
    let list = trees(&g);
    let mut felled = g.world.logs.list.len();
    for o in list.iter() {
        if felled >= 60 {
            break;
        }
        let near = (g.ch.x, g.ch.y);
        if (o.x - near.0) * (o.x - near.0) + (o.y - near.1) * (o.y - near.1) > 600.0 * 600.0 && g.world.fell_tree(o, (1.0, 0.0), 20.0, near) {
            felled += 1;
        }
    }
    wait(&mut g, 600);
    let logs_now = g.world.logs.list.len();
    let from = std::time::Instant::now();
    wait(&mut g, 120);
    let many = from.elapsed().as_secs_f64() * 1000.0 / 120.0;
    g.world.logs.clear();
    wait(&mut g, 10);
    let from = std::time::Instant::now();
    wait(&mut g, 120);
    let none = from.elapsed().as_secs_f64() * 1000.0 / 120.0;
    // (times of a busy machine say little: these are wide bounds)
    c.time(longest < 40.0 && many < none + 2.0, &format!("the step in which it lands takes {:.1} ms (one of its fall {:.2}); a step with {} logs about, {} of them felled onto houses, {:.3} ms, without {:.3}", longest, usual, logs_now, onto_houses, many, none));
}

// The table for a report (`survivalcheck rooftable`): what trees of three sizes do to homes, one after another until one comes down.
// What the trees round sixty places of the island strike with: the smallest, the median and the largest.
fn blows(g: &mut Game) {
    let start = (g.ch.x, g.ch.y);
    let mut all: Vec<(f64, f64, f64, f64)> = Vec::new();
    for place in 0..60 {
        let k = place as f64;
        let t = (k * 2.39996) as f32;
        let r = 2500.0 * k.sqrt();
        g.teleport(start.0 + r * fang::math::cos(t) as f64, start.1 + r * fang::math::sin(t) as f64, 0.0);
        wait(g, 50);
        for o in trees(g) {
            if !all.iter().any(|q| q.2 == o.x && q.3 == o.y) {
                all.push((high_of(g, &o), o.hu, o.x, o.y));
            }
        }
    }
    for (what, turned) in [("onto a house (turned 60 degrees)", 1.047), ("flat on the ground (turned 90 degrees)", 1.5708)] {
        let mut of: Vec<(f64, f64, f64)> = all.iter().map(|q| (timber::blow(q.1, q.0, turned), q.0, q.1)).collect();
        of.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let n = of.len();
        if n > 0 {
            for (name, q) in [("smallest", of[0]), ("median", of[n / 2]), ("largest", of[n - 1])] {
                println!("      blow {} of {} trees, {}: {:.1} rounds ({:.0} m, radius {:.0})", what, n, name, q.0, q.1 * 0.03, q.2);
            }
        }
    }
    g.teleport(start.0, start.1, 0.0);
    wait(g, 90);
}

pub fn table(c: &mut Check) {
    let mut g = game();
    g.world.set_rich(true);
    g.world.set_forest(true);
    wait(&mut g, 90);
    let grown = match sizes(&g) {
        Some(q) => q,
        None => return c.line(false, "there are trees of three sizes"),
    };
    for (tree, o) in ["small", "middle", "large"].iter().zip(grown.iter()) {
        println!("      the {} tree: {:.0} m, radius {:.0}", tree, high_of(&g, o) * 0.03, o.hu);
    }
    for (what, name) in [(breaking::SIDING, "wooden"), (breaking::RENDER, "rendered"), (breaking::BRICK, "brick")] {
        for storeys in 1..4 {
            let s = match typical(&mut g, what, storeys) {
                Some(s) => s,
                None => {
                    println!("      {} of {} storeys: none near", name, storeys);
                    continue;
                }
            };
            for (size, tree) in ["small", "middle", "large"].iter().enumerate() {
                mend(&mut g);
                let mut line = format!("      {} {} storeys, {} tree:", name, storeys, tree);
                let (mut trees, mut down) = (0, false);
                while trees < 4 {
                    // (the one before lies where it lies)
                    if onto(&mut g, &s, &grown[size]).is_none() {
                        line.push_str(" no room");
                        break;
                    }
                    trees += 1;
                    let (cracked, groaned, _frames) = settle(&mut g, &s);
                    let load = walk(&g, (s.lcx, s.lcy)).map_or(0.0, |h| worldlib::survive_timber::load_on(&g.world, h));
                    let hold = walk(&g, (s.lcx, s.lcy)).map_or((0, 0), |h| h.held(&g.world.doors).iter().fold((0, 0), |a, q| (a.0 + q.0, a.1 + q.1)));
                    if trees == 1 {
                        let long: f64 = holes_of(&g, &s).iter().fold(0.0, |a, h| a + 2.0 * h.long);
                        line.push_str(&format!(" {} pieces out, hole {:.1} m, columns {}/{}, load {:.2}{}", pieces_of(&g, &s), long * 0.03, hold.0, hold.1, load, if groaned { ", groans" } else { "" }));
                    }
                    if cracked {
                        line.push_str(&format!("; comes down at tree {}", trees));
                        down = true;
                        break;
                    }
                }
                if trees == 4 && !down {
                    line.push_str(&format!("; stands after 4 (load {:.2})", walk(&g, (s.lcx, s.lcy)).map_or(0.0, |h| worldlib::survive_timber::load_on(&g.world, h))));
                }
                println!("{}", line);
            }
        }
    }
    blows(&mut g);
    c.line(true, "the table");
}
