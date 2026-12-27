// blaze - checks of fire that goes from thing to thing (worldlib survive_blaze.rs, survival blaze.rs): what catches, how long it takes, what is left. (What it does
// to who stands in it, the weather's sparks and what becomes of a house that is left behind come with the rules' slice.)

use survival::blaze;
use survival::breaking;
use survival::needs::Needs;
use worldlib::breakwall;
use worldlib::game::Game;
use worldlib::housewalk::to_world;
use worldlib::obstacle::Obstacle;
use worldlib::survive::EventKind;
use worldlib::survive_blaze::What;
use worldlib::town::HouseSpec;

use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

// A frame with nobody about and a player who neither tires, starves nor burns.
fn quiet(g: &mut Game) {
    survival_mut(g).needs = Needs::new();
    frame(g, &input(0, 0));
}

fn wait(g: &mut Game, frames: u32) {
    for _n in 0..frames {
        quiet(g);
    }
}

fn game() -> Game {
    let mut g = new_game();
    g.world.set_rich(true); // the towns have no fences without it
    survival_mut(&mut g).foes.nobody = true;
    survival_mut(&mut g).newcomer = false;
    survival_mut(&mut g).director.on = false;
    wait(&mut g, 60);
    survival_mut(&mut g).foes.list.clear();
    g
}

fn alight(g: &Game) -> usize {
    survival(g).blaze.alight()
}

// Sets alight what is within `wide` of a place.
fn light(g: &mut Game, at: [f64; 3], wide: f64) {
    let s = g.survival.as_mut().unwrap();
    s.warm(&g.world, at, wide, 10.0);
}

fn rules(c: &mut Check) {
    let mut ok = true;
    for along in [-0.9, -0.3, 0.0, 0.3, 0.9] {
        let r = blaze::reach(along);
        ok = ok && blaze::across(r * 0.99, along, false) > 0.0 && blaze::across(r * 1.01, along, false) == 0.0;
        let mut was = 1.0e9;
        for d in 0..60 {
            let g = blaze::across(d as f64 * 10.0, along, false);
            ok = ok && g <= was && g >= blaze::across(d as f64 * 10.0, along, true);
            was = g;
        }
    }
    ok = ok && blaze::across(100.0, 0.5, false) > blaze::across(100.0, 0.0, false) && blaze::across(100.0, 0.0, false) > blaze::across(100.0, -0.5, false);
    c.line(ok, "the farther the less warmth, more of it down the wind and less against it, and nothing beyond its reach");
    let mut high = 0.0f64;
    for k in 0..200 {
        let v = blaze::vigour(k as f64, 170.0);
        ok = ok && v >= 0.0 && v <= 1.0;
        high = high.max(v);
    }
    c.line(ok && high == 1.0 && blaze::vigour(170.0, 170.0) == 0.0 && blaze::vigour(-1.0, 170.0) == 0.0, "a part flares up, burns, burns low and is out");
}

// A fence burns for its time and is gone, by one change of the world, and leaves nothing to pick up.
fn a_fence(c: &mut Check) {
    let mut g = game();
    let o = match crate::breaking::find(&g, breaking::PLANKS, 0) {
        Some(f) => f.0,
        None => return c.line(false, "there is a fence"),
    };
    g.teleport(o.x + 300.0, o.y + 300.0, 0.0);
    wait(&mut g, 60);
    survival_mut(&mut g).loot.ground.clear();
    let lies = survival(&g).loot.ground.len();
    let edits = g.world.edits.removals.len();
    light(&mut g, [o.x, o.y, o.z0 + 5.0], 4.0);
    quiet(&mut g);
    let caught = alight(&g) >= 1 && seen(&g, EventKind::Catches) >= 1;
    let there = |g: &Game| {
        let mut near: Vec<Obstacle> = Vec::new();
        g.world.obstacles_near(o.x, o.y, 5.0, &mut near);
        near.iter().any(|q| q.x == o.x && q.y == o.y && q.kind == o.kind)
    };
    let mut gone = 0.0;
    for n in 0..1800 {
        quiet(&mut g);
        if gone == 0.0 && !there(&g) {
            gone = n as f64 / 60.0;
        }
    }
    c.line(caught && gone > 18.0 && gone < 22.0, &format!("a fence that is lit burns for twenty seconds and is gone ({:.1} s)", gone));
    c.line(g.world.edits.removals.len() > edits && survival(&g).loot.ground.len() == lies, "the world has changed for it, and nothing of it is left to pick up");
}

fn homes(g: &Game, what: u8) -> Vec<HouseSpec> {
    let mut out = Vec::new();
    for i in 0..g.world.slots.len() {
        for h in g.world.slots[i].open.iter() {
            if g.world.slots[i].live && h.spec.civic == 0 && worldlib::ruins::stuff_of(&h.spec) == Some(what) {
                out.push(h.spec);
            }
        }
    }
    out.sort_by(|a, b| (a.w * a.d).partial_cmp(&(b.w * b.d)).unwrap_or(std::cmp::Ordering::Equal));
    out
}

// A home with walls of this stuff, the player some way before its front.
fn home(g: &mut Game, what: u8, storeys: i32) -> Option<HouseSpec> {
    let (hx, hy) = (g.ch.x, g.ch.y);
    for n in 0..30 {
        if n > 0 {
            g.teleport(hx + ((n % 5) as f64 - 2.0) * 5000.0, hy + ((n / 5) as f64 - 2.0) * 5000.0, 0.0);
            wait(g, 60);
        }
        let list: Vec<HouseSpec> = homes(g, what).into_iter().filter(|s| storeys == 0 || s.storeys == storeys).collect();
        if list.len() > 0 {
            let s = list[list.len() / 2];
            g.teleport(s.lcx + s.fx * (s.front_b + 400.0), s.lcy + s.fy * (s.front_b + 400.0), 0.0);
            wait(g, 60);
            return Some(s);
        }
    }
    None
}

fn rooms(g: &Game, s: &HouseSpec) -> (usize, usize, usize) {
    let (mut all, mut on, mut out) = (0, 0, 0);
    for p in survival(g).blaze.parts.iter() {
        if let What::Room { lot_x, lot_y, .. } = p.what {
            if lot_x == s.lcx && lot_y == s.lcy {
                all += 1;
                on += if p.age >= 0.0 { 1 } else { 0 };
                out += if p.age >= p.lasts { 1 } else { 0 };
            }
        }
    }
    (all, on, out)
}

// The longest frames, with when they were.
fn longest(slow: &mut Vec<(f64, f64)>) -> Vec<String> {
    slow.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    slow.iter().take(6).map(|s| format!("{:.1} at {:.1}", s.0, s.1)).collect()
}

// A wooden house lit in one corner burns down; one of brick burns out.
fn a_house(c: &mut Check, what: u8, name: &str) {
    let mut g = game();
    let s = match home(&mut g, what, if what == breaking::SIDING { 2 } else { 0 }) {
        Some(s) => s,
        None => return c.line(false, &format!("there is a {} house", name)),
    };
    let (x, y) = to_world(&s, s.shift - s.w * 0.5 + 40.0, s.front_b - s.d + 40.0);
    let fp = g.world.doors.holes.len();
    light(&mut g, [x, y, s.base + 40.0], 10.0);
    let (mut all, mut groans, mut cracks, mut falls, mut most) = (0.0, 0.0, 0.0, 0.0, 0);
    let mut slow: Vec<(f64, f64)> = Vec::new();
    let mut sum = 0.0;
    for n in 0..(300 * 60) {
        let t = std::time::Instant::now();
        quiet(&mut g);
        let took = t.elapsed().as_secs_f64() * 1000.0;
        let at = n as f64 / 60.0;
        sum += took;
        slow.push((took, at));
        let r = rooms(&g, &s);
        most = most.max(r.0);
        if all == 0.0 && r.0 > 0 && r.1 == r.0 {
            all = at;
        }
        for (kind, when) in [(EventKind::HouseGroans, &mut groans), (EventKind::HouseCracks, &mut cracks), (EventKind::HouseFalls, &mut falls)] {
            if *when == 0.0 && seen(&g, kind) > 0 {
                *when = at;
            }
        }
        if survival(&g).blaze.parts.is_empty() {
            break;
        }
    }
    let holes = g.world.doors.holes.len() - fp.min(g.world.doors.holes.len());
    println!("  {}: {:.0} x {:.0}, {} parts, all alight after {:.0} s, groans at {:.0}, cracks at {:.0}, falls at {:.0}; {} holes, {} parts black; frames of {:.2} ms, the longest {:?}", name, s.w, s.d, most, all, groans, cracks, falls, holes, g.world.doors.burnt.len(), sum / slow.len() as f64, longest(&mut slow));
    if what == breaking::SIDING {
        c.line(all > 30.0 && all < 130.0, "a wooden house lit in one corner is alight all over within two minutes");
        c.line(cracks > 100.0 && cracks < 240.0 && falls > cracks, "and comes down in two to four minutes, by the rule that every house comes down by");
        c.line(!worldlib::ruins::stuff_of(&s).is_none() && g.world.ruins.any(), "its rubble lies there");
    } else {
        c.line(all > 30.0 && cracks == 0.0 && !g.world.ruins.any() && holes > 0, "a house of brick burns out, loses what was inside and stands");
        c.line(g.world.doors.burnt.len() == most, "and all of it is black");
        light(&mut g, [x, y, s.base + 40.0], 10.0);
        wait(&mut g, 60);
        c.line(alight(&g) == 0, "what has burnt out does not burn again");
    }
}

// Burning petrol outside a wall: a wooden house catches, one of brick does not.
fn a_bottle(c: &mut Check) {
    for (what, catches) in [(breaking::SIDING, true), (breaking::BRICK, false)] {
        let mut g = game();
        let s = match home(&mut g, what, 0) {
            Some(s) => s,
            None => return c.line(false, "there is a home"),
        };
        let (x, y) = to_world(&s, s.shift + s.w * 0.3, s.front_b + 30.0);
        let z = g.world.footing(x, y);
        survival_mut(&mut g).set_fire(x, y, z);
        let mut on = 0;
        for _n in 0..900 {
            quiet(&mut g);
            on = on.max(rooms(&g, &s).1);
        }
        c.line((on > 0) == catches, if catches { "burning petrol at the foot of a wooden wall sets the house alight" } else { "at the foot of a brick wall it does nothing" });
    }
}

// The thickest wood about here: its middle, and how many trees are within 400 units of it.
fn wood(g: &mut Game) -> (f64, f64, usize) {
    let mut best = (0.0, 0.0, 0);
    let mut near: Vec<Obstacle> = Vec::new();
    let (hx, hy) = (g.ch.x, g.ch.y);
    for n in 0..25 {
        let (x, y) = (hx + ((n % 5) as f64 - 2.0) * 4000.0, hy + ((n / 5) as f64 - 2.0) * 4000.0);
        g.teleport(x, y, 0.0);
        wait(g, 30);
        for k in 0..49 {
            let (px, py) = (x + ((k % 7) as f64 - 3.0) * 400.0, y + ((k / 7) as f64 - 3.0) * 400.0);
            g.world.obstacles_near(px, py, 400.0, &mut near);
            let m = near.iter().filter(|o| breakwall::stuff_of(o).map_or(false, |s| s.0 == breaking::TREE)).count();
            if m > best.2 {
                best = (px, py, m);
            }
        }
    }
    best
}

// A few trees alight in a wood: how many follow, by the wind.
fn a_wood(c: &mut Check) {
    let mut after: Vec<usize> = Vec::new();
    for wind in [0.0, 0.4, 0.8] {
        let mut g = game();
        let (x, y, m) = wood(&mut g);
        g.teleport(x + 900.0, y, 0.0);
        wait(&mut g, 60);
        survival_mut(&mut g).blaze.held = Some(([-wind, 0.0], 0.0));
        let mut near: Vec<Obstacle> = Vec::new();
        g.world.obstacles_near(x, y, 400.0, &mut near);
        near.retain(|o| breakwall::stuff_of(o).map_or(false, |s| s.0 == breaking::TREE));
        near.sort_by(|a, b| ((a.x - x).abs() + (a.y - y).abs()).partial_cmp(&((b.x - x).abs() + (b.y - y).abs())).unwrap_or(std::cmp::Ordering::Equal));
        let o = near[0];
        let z = g.world.footing(o.x, o.y);
        light(&mut g, [o.x, o.y, z + 5.0], 150.0);
        let (mut n, mut most, mut longest, mut first) = (0, 0, 0.0f64, 0);
        let mut last = 0.0;
        for k in 0..(180 * 60) {
            let t = std::time::Instant::now();
            quiet(&mut g);
            longest = longest.max(t.elapsed().as_secs_f64());
            n += seen(&g, EventKind::Catches) as usize;
            first = if k == 0 { n } else { first };
            most = most.max(alight(&g));
            if alight(&g) > 0 {
                last = k as f64 / 60.0;
            }
        }
        let crown = near.iter().map(|o| o.crown_r).sum::<f64>() / near.len() as f64;
        println!("  a wood with {} trees within 12 m, crowns of {:.0}, wind {:.1}: {} lit, {} more caught in three minutes, at most {} at once, the last out after {:.0} s; {} logs, {} changes; longest frame {:.1} ms", m, crown, wind, first, n - first, most, last, g.world.logs.list.len(), g.world.edits.removals.len(), longest * 1000.0);
        after.push(n - first);
    }
    c.line(after[0] <= 8, "in calm weather a few trees that burn take a few others with them at most");
    c.line(after[2] > after[0] + 10, "with a strong wind the wood burns");
}

// The same twice, to the bit.
fn twice(c: &mut Check) {
    let mut all: Vec<[u64; 14]> = Vec::new();
    for _k in 0..2 {
        let mut g = game();
        if let Some(s) = home(&mut g, breaking::SIDING, 2) {
            let (x, y) = to_world(&s, s.shift, s.front_b - 40.0);
            light(&mut g, [x, y, s.base + 40.0], 10.0);
        }
        wait(&mut g, 1800);
        all.push(g.fingerprint());
    }
    c.line(all[0] == all[1], "the same fire twice ends in the same world");
}

pub fn run(c: &mut Check) {
    rules(c);
    a_fence(c);
    a_house(c, breaking::SIDING, "wooden");
    a_house(c, breaking::BRICK, "brick");
    a_bottle(c);
    a_wood(c);
    twice(c);
}
