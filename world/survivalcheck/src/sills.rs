// The windows of a house of one's own (worldlib's survive_window.rs): in and out of them with the jump key and not with E, not through boards,
// at a price from upstairs; in at those of town houses from the street; and that a jump under a roof of one's own (blocks.rs) carries nobody through a wall.

use fang::host::{KEY_E, KEY_FIRE, KEY_THRUST, KEY_UP};
use fang::math::{cos, sin};
use survival::building::SIDE;
use survival::framing::{DECK, FLOOR, HIGH, HUNG, WALL, WINDOW};
use survival::needs::Needs;
use survival::structure::{MAX_PARTS, PLANKS};
use worldlib::game::Game;
use worldlib::survive::EventKind;
use worldlib::survive_fortify::Fort;

use crate::cabin::{calm, door, field, hut, piece, put, start};
use crate::harness::{frame, input, new_game, survival, survival_mut, Check};

// A lid of nine floors on the hut about (x, y); how high one stands on it.
fn lid(g: &mut Game, x: f64, y: f64) -> f64 {
    let z = door(g).z + HIGH;
    for i in -1..2 {
        for j in -1..2 {
            let mut b = piece(g, FLOOR, 1, x + SIDE * (i as f64), y + SIDE * (j as f64), false, z);
            b.foot = z; // (it lies on walls)
            g.world.blocks.add(b);
        }
    }
    z + DECK
}

// Stands the player at (x, y) on the floor that is at about z, looking along (fx, fy).
fn stand(g: &mut Game, x: f64, y: f64, z: f64, fx: f64, fy: f64) {
    put(g, x, y, fx, fy);
    g.ch.z = g.world.house_surface(x, y, z).unwrap_or(g.world.footing(x, y));
    calm(g, 0, 0, 0.0, 3);
}

fn within(g: &Game, x: f64, y: f64) -> bool {
    (g.ch.x - x).abs() < SIDE * 1.5 && (g.ch.y - y).abs() < SIDE * 1.5
}

// What it costs to hold `keys` for so many frames.
fn go(g: &mut Game, keys: u64, frames: u32) -> f64 {
    survival_mut(g).needs = Needs::new();
    let was = survival(g).needs.health;
    for n in 0..frames + 90 {
        survival_mut(g).foes.list.clear();
        frame(g, &input(if n < frames { keys } else { 0 }, 0));
    }
    was - survival(g).needs.health
}

fn climbs(c: &mut Check, x: f64, y: f64) {
    for roofed in [false, true] {
        let mut g = start();
        let _ = hut(&mut g, x, y, 2, HUNG, 0);
        if roofed {
            lid(&mut g, x, y);
        }
        let floor = door(&g).z;
        let mut told = String::new();
        let mut good = true;
        // from right at the wall and from a step before it, and from somewhat beside the window
        for (name, keys, frames, want) in [("E held", KEY_E, 60, 0), ("a tap of E", KEY_E, 4, 0), ("the jump key", KEY_FIRE, 4, 4)] {
            let mut got = [0; 2];
            for (away, beside) in [(16.0, 0.0), (30.0, 0.0), (42.0, 6.0), (20.0, -9.0)] {
                for out in [true, false] {
                    let s = if out { 1.0 } else { -1.0 };
                    stand(&mut g, x - 60.0 + away * s, y + beside, floor, -s, 0.0);
                    // (only under a roof is one in a house, so only there it says "in")
                    let hinted = survival(&g).leap_at.map_or(false, |l| l.into == (roofed && !out));
                    let lost = go(&mut g, keys, frames);
                    let through = within(&g, x, y) != out && survival(&g).player.indoors == (roofed && within(&g, x, y));
                    let under = g.world.house_surface(g.ch.x, g.ch.y, floor).unwrap_or(g.world.footing(g.ch.x, g.ch.y));
                    got[out as usize] += (hinted && through && (g.ch.z - under).abs() < 2.0 && lost < 0.5) as i32;
                }
            }
            good = good && got == [want; 2];
            told.push_str(&format!(" {}: in {}, out {} of 4;", name, got[0], got[1]));
        }
        c.line(good, &format!("a window of one's own, {}:{}", if roofed { "under a roof" } else { "no roof" }, told));
    }
    let mut asked = 0;
    let mut through = 0;
    let mut g = start();
    for boards in 1..5 {
        let _ = hut(&mut g, x, y, 2, HUNG, boards);
        lid(&mut g, x, y);
        for s in [1.0, -1.0] {
            for keys in [KEY_E, KEY_FIRE | KEY_UP] {
                let floor = door(&g).z;
                stand(&mut g, x - 60.0 + 20.0 * s, y, floor, -s, 0.0);
                asked += survival(&g).leap_at.is_some() as i32;
                go(&mut g, keys, 40);
                through += (within(&g, x, y) != (s > 0.0)) as i32;
            }
        }
    }
    c.line(asked == 0 && through == 0, &format!("one board or more shuts it: asked {} times, through {} times", asked, through));
}

// From the upper floor it costs health, and from the ground one gets in on the ground floor only.
fn upstairs(c: &mut Check, x: f64, y: f64) {
    let mut g = start();
    let _ = hut(&mut g, x, y, 2, HUNG, 0);
    let z = lid(&mut g, x, y);
    for k in -1..2 {
        let b = piece(&g, if k == 0 { WINDOW } else { WALL }, if k == 0 { 1 } else { 2 }, x - 60.0, y + SIDE * (k as f64), true, z);
        g.world.blocks.add(b);
    }
    stand(&mut g, x - 40.0, y, z, -1.0, 0.0);
    let high = survival(&g).leap_at.map_or(0.0, |l| l.high());
    let lost = go(&mut g, KEY_FIRE, 4);
    let down = !within(&g, x, y) && (g.ch.z - g.world.footing(g.ch.x, g.ch.y)).abs() < 12.0;
    c.line(high > HIGH && down && lost > 0.5 && lost < 20.0, &format!("out of the upper floor: {:.0} down, {:.1} health", high, lost));
    let floor = door(&g).z;
    stand(&mut g, x - 80.0, y, floor, 1.0, 0.0);
    let to = survival(&g).leap_at.map_or(1.0e9, |l| l.to[2]);
    c.line((to - floor).abs() < 2.0, "from the ground one gets in on the ground floor");
}

// In at the windows of the town by the start, from the street: one lands on the floor of the house, unhurt, and is heard. Not with E, not
// through boards, not upstairs and not through bars.
fn town(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).director.on = false;
    g.world.set_rich(true);
    calm(&mut g, 0, 0, 0.0, 240);
    let mut list = Vec::new();
    for slot in g.world.slots.iter() {
        for h in slot.open.iter() {
            for q in h.cuts.iter() {
                if q.door || q.side < 0 || list.len() >= 160 {
                    continue;
                }
                let out = if q.side == 0 || q.side == 2 { -1.0 } else { 1.0 };
                let face = if out < 0.0 { q.t0 } else { q.t1 };
                let u = (q.lo + q.hi) * 0.5;
                let at = |v: f64| if q.along_i { worldlib::housewalk::to_world(&h.spec, u, v) } else { worldlib::housewalk::to_world(&h.spec, v, u) };
                list.push((at(face + out * 22.0), at(face - out * 22.0), h.spec, *q, h.floor_z(0), h.spec.civic == worldgen::civic::POLICE));
            }
        }
    }
    let (mut below, mut asked, mut tapped, mut came, mut heard, mut lost) = (0, 0, 0, 0, 0, 0.0f64);
    let (mut wrong, mut others, mut boarded, mut shut) = (0, 0, 0, 0);
    let mut one = None;
    for (from, to, spec, cut, floor, police) in list.iter() {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        g.world.doors.forts.clear();
        survival_mut(&mut g).foes.list.clear();
        put(&mut g, from.0, from.1, dx, dy);
        g.ch.z = g.world.footing(from.0, from.1);
        calm(&mut g, 0, 0, 0.0, 3);
        if survival(&g).player.indoors {
            continue;
        }
        let ground = cut.floor == 0 && !police;
        below += ground as i32;
        let l = match survival(&g).leap_at {
            Some(l) => l,
            None => continue,
        };
        if !ground {
            // (of an upper window it may be the one under it)
            others += 1;
            wrong += (*police || (l.to[2] - floor).abs() > 2.0) as i32;
            continue;
        }
        wrong += !l.into as i32;
        asked += 1;
        go(&mut g, KEY_E, 40);
        tapped += survival(&g).player.indoors as i32;
        put(&mut g, from.0, from.1, dx, dy);
        g.ch.z = g.world.footing(from.0, from.1);
        calm(&mut g, 0, 0, 0.0, 3);
        survival_mut(&mut g).needs = Needs::new();
        frame(&mut g, &input(KEY_FIRE, 0));
        heard += survival(&g).events.iter().any(|e| e.kind == EventKind::Smash) as i32;
        for _n in 0..90 {
            survival_mut(&mut g).foes.list.clear();
            frame(&mut g, &input(0, 0));
        }
        lost = lost.max(100.0 - survival(&g).needs.health);
        let good = survival(&g).player.indoors && (g.ch.z - floor).abs() < 3.0;
        came += good as i32;
        if good && one.is_none() {
            one = Some((*from, dx, dy));
        }
        // and with a board over it
        put(&mut g, from.0, from.1, dx, dy);
        g.ch.z = g.world.footing(from.0, from.1);
        calm(&mut g, 0, 0, 0.0, 2);
        let mid = (((from.0 + to.0) * 0.5), ((from.1 + to.1) * 0.5));
        g.world.add_fort(Fort { id: 0, lot_x: spec.lcx, lot_y: spec.lcy, kind: PLANKS, cut: *cut, low: false, stage: 1, hp: 4.0, whole: 4.0, planned: false, filled: [0; MAX_PARTS], progress: 0.0, on: false, x: mid.0, y: mid.1, z: cut.z0 });
        if g.world.boarded(spec, cut) {
            boarded += 1;
            calm(&mut g, 0, 0, 0.0, 2);
            shut += survival(&g).leap_at.is_none() as i32;
        }
    }
    if let Some((p, dx, dy)) = one {
        println!("      the first of them: stand at {:.0} {:.0}, looking along {:.0} {:.0}", p.0, p.1, dx, dy);
    }
    println!("      {} windows, {} of them on the ground floor, {} to get in at; before {} others the one under them", list.len(), below, asked, others);
    c.line(asked * 2 >= below && asked >= 20 && wrong == 0, &format!("in at most windows of the ground floor, and at no others ({} wrong)", wrong));
    c.line(came == asked && lost < 0.5 && heard == asked, &format!("the jump key takes one in, onto the floor: {} of {}, {:.1} health, heard {} times", came, asked, lost, heard));
    c.line(tapped == 0, &format!("and E, held, never ({} times)", tapped));
    c.line(boarded == asked && shut == boarded, &format!("boards shut it: {} of {}", shut, boarded));
}

// Jumps from everywhere in a roofed hut whose window is boarded up, every way, walking and running.
fn jumps(c: &mut Check, x: f64, y: f64) {
    let mut g = start();
    let _ = hut(&mut g, x, y, 2, HUNG, 4);
    lid(&mut g, x, y);
    let floor = door(&g).z;
    let mut out = 0;
    let mut tried = 0;
    let mut high = 0.0f64;
    for n in 0..24 {
        let a = (n as f32) * 0.2618;
        let (fx, fy) = (sin(a) as f64, cos(a) as f64);
        for (px, py) in [(0.0, 0.0), (30.0, 30.0), (-30.0, 30.0), (30.0, -30.0)] {
            stand(&mut g, x + px, y + py, floor, fx, fy);
            let sprint = if n % 2 == 0 { KEY_THRUST } else { 0 };
            calm(&mut g, KEY_UP | sprint, 0, 0.0, 14);
            for k in 0..60 {
                calm(&mut g, KEY_UP | sprint | if k < 4 { KEY_FIRE } else { 0 }, 0, 0.0, 1);
                high = high.max(g.ch.z - floor);
            }
            tried += 1;
            out += !within(&g, x, y) as i32;
        }
    }
    c.line(out == 0 && high > 20.0, &format!("{} jumps under a roof, up to {:.0}: {} times out through a wall", tried, high, out));
}

pub fn run(c: &mut Check) {
    let g = start();
    let (x, y) = match field(&g) {
        Some(p) => p,
        None => {
            c.line(false, "a field to build on");
            return;
        }
    };
    climbs(c, x, y);
    upstairs(c, x, y);
    jumps(c, x, y);
    town(c);
}
