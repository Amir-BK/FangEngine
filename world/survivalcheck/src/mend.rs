// Mending a house of one's own in arcade, where T is for the cubes (worldlib's survive_mend.rs): at what is broken, or at the hole it left, T
// plans it as it was and E puts it back; at what is whole, at a hole with a cube in it and at what was taken down by hand T is for the cubes
// as ever; nothing is lost or made; and in hardcore T at a hole does what it did.

use fang::host::{BUTTON_RIGHT, KEY_E, KEY_RESTART, KEY_T};
use survival::building::SIDE;
use survival::framing::{self, DOORWAY, FLIGHT, FLOOR, HUNG, PLATED, ROOF, WALL, WINDOW};
use survival::item;
use survival::mode::{Mode, ARCADE, HARDCORE};
use worldlib::blocks::Built;
use worldlib::game::Game;

use crate::cabin::{calm, counts, field, give, hut, start};
use crate::gables::hut_of;
use crate::harness::{survival, survival_mut, Check};
use crate::storeys::{house, stand_at};

fn begin(mode: Mode) -> Game {
    let mut g = start();
    g.mode = mode;
    survival_mut(&mut g).mode = mode;
    let s = survival_mut(&mut g);
    s.foes.nobody = true;
    s.drops.wait = 1.0e9;
    s.stalk.wait = 1.0e9;
    g
}

fn at(g: &Game, b: &Built) -> Option<Built> {
    g.world.blocks.at(b.x, b.y, b.z).map(|i| g.world.blocks.list[i])
}

fn code_at(g: &Game, b: &Built) -> u8 {
    at(g, b).map_or(0, |b| b.kind)
}

// Takes it down to so many stages, as blows do.
fn wear(g: &mut Game, b: &Built, stays: u8) {
    while let Some(i) = g.world.blocks.at(b.x, b.y, b.z) {
        let p = g.world.blocks.list[i];
        if framing::stage_of(p.kind) <= stays {
            break;
        }
        let _ = g.survival.as_mut().unwrap().wear_frame(&mut g.world, i, 0.1, false);
    }
    calm(g, 0, 0, 0.0, 2);
}

// Stands before a piece, on the side of the middle of the house, and looks at it.
fn before(g: &mut Game, b: &Built, x: f64, y: f64) {
    let (dx, dy) = (b.x - x, b.y - y);
    let far = (dx * dx + dy * dy).sqrt().max(1.0);
    let (fx, fy) = (dx / far, dy / far);
    stand_at(g, b.x - fx * 38.0, b.y - fy * 38.0, b.z + 20.0, fx, fy);
    // (the crosshair is over the shoulder)
    let yaw = g.boom.yaw;
    for n in 0..24 {
        g.boom.yaw = yaw + 0.05 * ((n / 2) as f32) * if n % 2 == 0 { 1.0 } else { -1.0 };
        calm(g, 0, 0, 0.1, 4);
        let s = survival(g);
        if [s.raise.piece, s.raise.hole].iter().any(|p| p.map_or(false, |p| (p.x - b.x).abs() < 1.0 && (p.y - b.y).abs() < 1.0)) {
            return;
        }
    }
}

fn tap(g: &mut Game, keys: u64) {
    calm(g, keys, 0, 0.1, 1);
    calm(g, 0, 0, 0.1, 3);
}

// T here is for the cubes: it takes the hands to them and plans nothing. Then it is ended.
fn cubes(g: &mut Game) -> bool {
    let plans = g.world.blocks.plans.len();
    tap(g, KEY_T);
    let on = survival(g).building.on && !framing::is(survival(g).building.kind);
    tap(g, KEY_T);
    on && !survival(g).building.on && g.world.blocks.plans.len() == plans
}

// T and E, again and again, until T is for the cubes. How often T was wanted; what the screen said first.
fn mend(g: &mut Game, b: &Built, x: f64, y: f64) -> (u32, Option<&'static str>) {
    before(g, b, x, y);
    let said = survival(g).fort_hint();
    let mut n = 0;
    while survival(g).mends() && n < 8 {
        tap(g, KEY_T);
        if survival(g).building.on || g.world.blocks.plans.is_empty() {
            break;
        }
        n += 1;
        calm(g, KEY_E, 0, 0.1, 900);
        calm(g, 0, 0, 0.1, 3);
        before(g, b, x, y);
    }
    (n, said)
}

fn pieces(c: &mut Check, x: f64, y: f64) {
    let mut g = begin(ARCADE);
    // walls with metal, a door, two boards on the window
    let _ = hut(&mut g, x, y, 3, HUNG, 2);
    stand_at(&mut g, x, y, 1.0e6, 1.0, 0.0);
    give(&mut g, 30, 90, 20, 10);
    let find = |g: &Game, kind: u8, dx: f64, dy: f64| g.world.blocks.list.iter().find(|b| framing::kind_of(b.kind) == kind && (b.x - x - dx).abs() < 1.0 && (b.y - y - dy).abs() < 1.0).copied();
    let (wall, door, window) = match (find(&g, WALL, 0.0, 60.0), find(&g, DOORWAY, 60.0, 0.0), find(&g, WINDOW, -60.0, 0.0)) {
        (Some(a), Some(b), Some(d)) => (a, b, d),
        _ => return c.line(false, "a hut to mend"),
    };
    before(&mut g, &wall, x, y);
    c.line(survival(&g).raise.piece.is_some() && !survival(&g).mends() && cubes(&mut g), "before a wall that is whole T is for the cubes");

    // from farther off than one works at it, but no farther than cubes are put
    wear(&mut g, &wall, 0);
    survival_mut(&mut g).loot.ground.clear();
    let now = counts(&g);
    stand_at(&mut g, x, wall.y - 74.0, wall.z + 20.0, 0.0, 1.0);
    let yaw = g.boom.yaw;
    let mut far = (false, 0, false, 9);
    let mut told = (None, None);
    for n in 0..24 {
        g.boom.yaw = yaw + 0.03 * ((n / 2) as f32) * if n % 2 == 0 { 1.0 } else { -1.0 };
        calm(&mut g, 0, 0, 0.1, 4);
        if survival(&g).raise.hole.is_some() {
            tap(&mut g, KEY_T);
            far.0 = !survival(&g).building.on;
            far.1 = g.world.blocks.plans.len();
            told.0 = survival(&g).fort_hint();
            calm(&mut g, KEY_E, 0, 0.1, 200);
            far.2 = code_at(&g, &wall) == 0 && counts(&g) == now;
            // (two steps closer, with the same look, E is for it)
            let (yaw, from) = (g.boom.yaw, (g.ch.x, g.ch.y, g.ch.yaw));
            g.ch.place(from.0, from.1 + 20.0, from.2);
            g.boom.yaw = yaw;
            calm(&mut g, 0, 0, 0.1, 3);
            told.1 = survival(&g).fort_hint();
            g.ch.place(from.0, from.1, from.2);
            g.boom.yaw = yaw;
            calm(&mut g, 0, 0, 0.1, 3);
            tap(&mut g, KEY_T);
            far.3 = g.world.blocks.plans.len();
            break;
        }
    }
    c.line(far == (true, 1, true, 0), &format!("from 2.2 m T plans what was there, E builds nothing from so far off, and T drops the plan again ({:?})", far));
    c.line(told == (Some("drop the plan, or step closer to build it"), Some("drop the plan")), &format!("so far off the screen says to step closer, and no more once one has ({:?})", told));
    // a cube before the hole: it is that which is looked at
    let post = Built { kind: survival::building::WOOD, x: wall.x, y: wall.y - 30.0, z: wall.z, foot: wall.z, ..wall };
    stand_at(&mut g, x, wall.y - 100.0, wall.z + 20.0, 0.0, 1.0);
    let mut seen = Vec::new();
    for n in 0..24 {
        g.boom.yaw = yaw + 0.02 * ((n / 2) as f32) * if n % 2 == 0 { 1.0 } else { -1.0 };
        calm(&mut g, 0, 0, 0.1, 4);
        if survival(&g).raise.hole.is_some() {
            seen.push(g.boom.yaw);
        }
    }
    let fits = g.world.blocks.add(post) && g.world.blocks.add(Built { z: post.z + SIDE, ..post });
    let mut hid = 0;
    for to in seen.iter() {
        g.boom.yaw = *to;
        calm(&mut g, 0, 0, 0.1, 4);
        hid += (survival(&g).raise.hole.is_none() && !survival(&g).mends()) as usize;
    }
    while let Some(i) = g.world.blocks.list.iter().position(|b| b.kind == post.kind) {
        let _ = g.world.blocks.remove(i);
    }
    c.line(fits && hid > 0, &format!("a cube that stands before the hole keeps T for the cubes ({} of {} ways to look at it)", hid, seen.len()));
    let _ = g.world.blocks.add(wall);
    g.world.blocks.settle();
    survival_mut(&mut g).raise.lost.clear();

    // a stage off, and T twice
    wear(&mut g, &wall, 2);
    let now = counts(&g);
    before(&mut g, &wall, x, y);
    let said = survival(&g).fort_hint();
    tap(&mut g, KEY_T);
    let one = g.world.blocks.plans.len();
    tap(&mut g, KEY_T);
    let none = g.world.blocks.plans.len();
    c.line(said == Some("metal on the wall") && one == 1 && none == 0 && !survival(&g).building.on && counts(&g) == now, &format!("T at a wall that has lost its metal plans that ({:?}), T again drops it, for nothing", said));

    for (b, name, goes) in [(wall, "wall", 0), (wall, "wall", 1), (wall, "wall", 2), (door, "door", 0), (door, "door", 1), (window, "window", 0), (window, "window", 2)] {
        wear(&mut g, &b, goes);
        give(&mut g, 8, 20, 4, 2);
        let had = counts(&g);
        let gone = code_at(&g, &b);
        let (n, said) = mend(&mut g, &b, x, y);
        // (with E held on, more boards follow at a window)
        let whole = at(&g, &b).map_or(false, |p| framing::kind_of(p.kind) == framing::kind_of(b.kind) && p.kind >= b.kind && p.left > 0.999);
        before(&mut g, &b, x, y);
        let rest = cubes(&mut g);
        c.line(gone != b.kind && whole && rest && counts(&g) == had && survival(&g).raise.lost.is_empty(), &format!("a {} broken down to {} stages is as it was again ({:?}, T {} times), and then T is for the cubes", name, goes, said, n));
    }

    // a plate comes back as a plate
    if let Some(i) = g.world.blocks.at(window.x, window.y, window.z) {
        g.world.blocks.become_kind(i, framing::code(PLATED, 2), 0, 1.0);
    }
    wear(&mut g, &window, 0);
    let (_, said) = mend(&mut g, &window, x, y);
    c.line(code_at(&g, &window) == framing::code(PLATED, 2), &format!("a window with a metal plate has its plate again, and no boards ({:?})", said));

    // a cube in the hole; and what was taken down by hand
    wear(&mut g, &wall, 0);
    before(&mut g, &wall, x, y);
    let hole = survival(&g).raise.hole.is_some();
    let cube = Built { kind: survival::building::WOOD, x: wall.x, y: wall.y, z: wall.z, foot: wall.z, ..wall };
    let fits = g.world.blocks.add(cube);
    before(&mut g, &wall, x, y);
    let kept = survival(&g).raise.hole.is_none() && cubes(&mut g);
    if let Some(i) = g.world.blocks.list.iter().position(|b| b.kind == cube.kind) {
        let _ = g.world.blocks.remove(i);
    }
    c.line(hole && fits && kept, "a hole with a cube in it is closed: T is for the cubes there");
    let _ = mend(&mut g, &wall, x, y);
    before(&mut g, &wall, x, y);
    survival_mut(&mut g).raise_begin(WALL);
    calm(&mut g, 0, 0, 0.1, 5);
    calm(&mut g, 0, BUTTON_RIGHT, 0.1, 600);
    calm(&mut g, 0, 0, 0.1, 3);
    tap(&mut g, KEY_T);
    let down = code_at(&g, &wall) == 0;
    before(&mut g, &wall, x, y);
    c.line(down && survival(&g).raise.hole.is_none() && survival(&g).raise.lost.is_empty() && cubes(&mut g), "a wall that was taken down by hand is no harm to mend");
}

// Studs that were never more, as after the game was closed: they go on to planks.
fn begun(c: &mut Check, x: f64, y: f64) {
    let mut g = begin(ARCADE);
    let _ = hut(&mut g, x, y, 1, 1, 0);
    give(&mut g, 10, 30, 4, 2);
    stand_at(&mut g, x, y, 1.0e6, 1.0, 0.0);
    let mut good = 0;
    for (kind, dx, dy, want) in [(WALL, 0.0, 60.0, 2), (DOORWAY, 60.0, 0.0, HUNG)] {
        if let Some(b) = g.world.blocks.list.iter().find(|b| framing::kind_of(b.kind) == kind && (b.x - x - dx).abs() < 1.0 && (b.y - y - dy).abs() < 1.0).copied() {
            let (n, _) = mend(&mut g, &b, x, y);
            good += (n == 1 && code_at(&g, &b) == framing::code(kind, want)) as u32;
        }
    }
    c.line(good == 2, &format!("bare studs and a doorway without a door go on, though nothing is remembered of them ({} of 2)", good));
    // empty hands: nothing is offered in words, and a plan costs nothing
    let mut g = begin(ARCADE);
    let _ = hut(&mut g, x, y, 2, HUNG, 0);
    let wall = g.world.blocks.list.iter().find(|b| framing::kind_of(b.kind) == WALL && (b.x - x).abs() < 1.0 && b.y > y).copied();
    if let Some(b) = wall {
        wear(&mut g, &b, 0);
        survival_mut(&mut g).loot.ground.clear();
        before(&mut g, &b, x, y);
        let said = survival(&g).fort_hint();
        tap(&mut g, KEY_T);
        c.line(said.is_none() && g.world.blocks.plans.len() == 1 && g.world.blocks.list.iter().all(|o| o.x != b.x || o.y != b.y || o.z != b.z), "with empty hands it is planned all the same, and nothing is built");
    }
}

// Upstairs: the floor falls with the walls under it, and comes back once those stand; and the stairs, both halves.
fn upstairs(c: &mut Check, x: f64, y: f64) {
    let mut g = begin(ARCADE);
    let (z, _, good) = house(&mut g, x, y, 2);
    let flights: Vec<Built> = g.world.blocks.list.iter().filter(|b| framing::kind_of(b.kind) == FLIGHT && b.z < z + 60.0).copied().collect();
    let low = match flights.iter().find(|b| b.z < z + 10.0) {
        Some(b) if good => *b,
        _ => return c.line(false, "a house with stairs to mend"),
    };
    wear(&mut g, &low, 0);
    let left = g.world.blocks.list.iter().filter(|b| framing::kind_of(b.kind) == FLIGHT && b.z < z + 60.0).count();
    give(&mut g, 12, 40, 0, 0);
    let had = counts(&g);
    stand_at(&mut g, x, y + 10.0, z + 10.0, 0.0, -1.0);
    let mut planned = 0;
    let mut said = None;
    'all: for turn in 0..32 {
        for tilt in [0.25, 0.45, 0.65] {
            g.boom.yaw = 0.196 * (turn as f32);
            calm(&mut g, 0, 0, tilt, 3);
            if survival(&g).raise.hole.map_or(false, |b| framing::kind_of(b.kind) == FLIGHT) {
                said = survival(&g).fort_hint();
                calm(&mut g, KEY_T, 0, tilt, 1);
                calm(&mut g, 0, 0, tilt, 2);
                planned = g.world.blocks.plans.iter().filter(|p| p.b.flight()).count();
                calm(&mut g, KEY_E, 0, tilt, 700);
                calm(&mut g, 0, 0, tilt, 2);
                break 'all;
            }
        }
    }
    let back = flights.iter().filter(|b| code_at(&g, b) == b.kind).count();
    c.line(left == 0 && said == Some("put the stairs back") && planned == 2 && back == 2 && counts(&g) == had, &format!("stairs that were broken are planned whole and come back whole ({} left, {} planned, {} back)", left, planned, back));
    let count = |g: &Game| g.world.blocks.plans.len() + g.world.blocks.list.iter().filter(|b| framing::kind_of(b.kind) == FLOOR).count();
    let n = count(&g);
    let over = g.world.blocks.list.iter().filter(|b| framing::kind_of(b.kind) == FLOOR && b.z > z + 200.0 - 40.0).copied().last();
    if let Some(b) = over {
        wear(&mut g, &b, 0);
        let hole = survival(&g).raise.lost.iter().any(|o| o.x == b.x && o.y == b.y && o.z == b.z);
        c.line(hole && count(&g) == n - 1, "and a tile of the floor above is remembered as well");
    }
}

// A panel of a roof with gables, seen from under it: it comes back in the shape it had.
fn overhead(c: &mut Check, x: f64, y: f64) {
    let mut g = begin(ARCADE);
    let _ = hut_of(&mut g, x, y);
    stand_at(&mut g, x, y, 1.0e6, 0.0, 1.0);
    let z = g.world.blocks.list.iter().filter(|b| framing::kind_of(b.kind) == FLOOR).map(|b| b.top()).fold(-1.0e9, f64::max);
    stand_at(&mut g, x, y, z + 10.0, 0.0, 1.0);
    give(&mut g, 12, 40, 6, 0);
    let mut back = 0;
    let mut said = None;
    let mut tried = 0;
    let panels: Vec<Built> = g.world.blocks.list.iter().filter(|b| framing::kind_of(b.kind) == ROOF).copied().collect();
    for b in panels.iter().filter(|b| b.y > y + 10.0) {
        if let Some(i) = g.world.blocks.at(b.x, b.y, b.z) {
            // (with metal on it)
            g.world.blocks.become_kind(i, framing::code(ROOF, 2), b.turn, 1.0);
        }
        tried += 1;
        wear(&mut g, b, 0);
        'look: for turn in -8..9 {
            for k in 0..6 {
                // (no higher than the mouse goes)
                let tilt = (-0.3 - 0.04 * (k as f32)).max(worldlib::character::TILT_MIN);
                g.boom.yaw = 3.1416 + 0.12 * (turn as f32);
                calm(&mut g, 0, 0, tilt, 3);
                if survival(&g).raise.hole.map_or(false, |o| (o.x - b.x).abs() < 1.0 && (o.y - b.y).abs() < 1.0) {
                    said = survival(&g).fort_hint();
                    for _n in 0..2 {
                        calm(&mut g, KEY_T, 0, tilt, 1);
                        calm(&mut g, 0, 0, tilt, 2);
                        calm(&mut g, KEY_E, 0, tilt, 400);
                        calm(&mut g, 0, 0, tilt, 2);
                    }
                    break 'look;
                }
            }
        }
        back += at(&g, b).map_or(false, |o| o.kind == framing::code(ROOF, 2) && o.turn == b.turn) as u32;
    }
    c.line(tried > 0 && back == tried && said == Some("put the roof back"), &format!("a panel of a roof with gables comes back from below, with its metal and in the shape it had ({} of {}, {:?})", back, tried, said));
}

// What was broken is kept with the base: after the game was closed, and in the next life.
fn later(c: &mut Check, x: f64, y: f64) {
    let mut g = begin(ARCADE);
    let _ = hut(&mut g, x, y, 3, HUNG, 2);
    stand_at(&mut g, x, y, 1.0e6, 1.0, 0.0);
    let find = |g: &Game, kind: u8, dx: f64, dy: f64| g.world.blocks.list.iter().find(|b| framing::kind_of(b.kind) == kind && (b.x - x - dx).abs() < 1.0 && (b.y - y - dy).abs() < 1.0).copied();
    let (wall, door, window) = match (find(&g, WALL, 0.0, 60.0), find(&g, DOORWAY, 60.0, 0.0), find(&g, WINDOW, -60.0, 0.0)) {
        (Some(a), Some(b), Some(d)) => (a, b, d),
        _ => return c.line(false, "a hut to mend later"),
    };
    let lines = |t: &str| t.lines().filter(|l| l.starts_with("broken ")).count();
    let before_it = lines(&g.kept());
    wear(&mut g, &wall, 0);
    wear(&mut g, &door, 1);
    wear(&mut g, &window, 0);
    survival_mut(&mut g).loot.ground.clear();
    calm(&mut g, 0, 0, 0.0, 2);
    let text = g.kept();
    let mut h = begin(ARCADE);
    let _ = h.take_kept(&text);
    let same = h.kept() == text && h.fingerprint() != begin(ARCADE).fingerprint();
    c.line(before_it == 0 && lines(&text) == 3 && same, &format!("three broken pieces are in the text of a base, and come out of it the same ({} lines)", lines(&text)));
    let all = |g: &mut Game| -> usize {
        let mut good = 0;
        for b in [wall, door, window].iter() {
            give(g, 8, 20, 4, 2);
            let _ = mend(g, b, x, y);
            good += at(g, b).map_or(false, |p| framing::kind_of(p.kind) == framing::kind_of(b.kind) && p.kind >= b.kind) as usize;
        }
        good
    };
    stand_at(&mut h, x, y, 1.0e6, 1.0, 0.0);
    let good = all(&mut h);
    c.line(good == 3 && lines(&h.kept()) == 0, &format!("after the game was closed T mends them as they were ({} of 3), and then nothing of it is kept", good));
    // the next life, and the one after it
    let mut n = Vec::new();
    for _k in 0..2 {
        survival_mut(&mut g).dead = true;
        calm(&mut g, KEY_RESTART, 0, 0.0, 1);
        calm(&mut g, 0, 0, 0.0, 60);
        n.push(survival(&g).raise.lost.len());
    }
    let s = survival_mut(&mut g);
    s.foes.nobody = true;
    // (a new life has no pack, and wood does not go into pockets)
    s.bag.clear();
    s.bag.add(item::TACTICAL_PACK, 1);
    stand_at(&mut g, x, y, 1.0e6, 1.0, 0.0);
    let good = all(&mut g);
    c.line(n == [3, 3] && good == 3, &format!("and so it does in the next lives ({:?} remembered, {} of 3)", n, good));
    // lines that make no sense, and one of a piece that stands there whole
    let first = text.lines().next().unwrap_or("").to_string();
    let block = text.lines().find(|l| l.starts_with("block ")).unwrap_or("").to_string();
    let stands = block.replacen("block ", "broken ", 1);
    let mut bad = format!("{}\n{}\n{}\n", first, block, stands);
    for l in ["broken", "broken 1 0 0 1 0 0 0 0 0 1", "broken 16 0 0 1 0 0 0 0 0 1", "broken 200 0 0 1 0 0 0 0 0 1", "broken 17 nan 0 1 0 0 0 0 0 1", "broken 17 0 0 5 5 0 0 0 0 1", "broken 17 0 0 1 0 0"] {
        bad.push_str(l);
        bad.push('\n');
    }
    let mut h = begin(ARCADE);
    let took = h.take_kept(&bad);
    c.line(took == 1 && survival(&h).raise.lost.is_empty(), &format!("a line that makes no sense, or that is of a piece which stands there whole, is passed over ({} left)", survival(&h).raise.lost.len()));
    // no more than are remembered
    let mut many = format!("{}\n{}\n", first, block);
    for k in 0..400 {
        many.push_str(&format!("broken {} {} {} 1 0 0 0 0 0 1\n", framing::code(WALL, 2), 40 * k, 0));
    }
    let mut h = begin(ARCADE);
    let _ = h.take_kept(&many);
    c.line(survival(&h).raise.lost.len() == 240, &format!("and of too many the last 240 are taken ({})", survival(&h).raise.lost.len()));
    // hardcore writes none
    let mut g = begin(HARDCORE);
    let _ = hut(&mut g, x, y, 2, HUNG, 0);
    wear(&mut g, &wall, 0);
    c.line(!g.world.blocks.list.is_empty() && lines(&g.kept()) == 0, "a base of hardcore is written as before");
}

// What a piece gives back that has no room in the pack lies before one, and the screen says so.
fn full(c: &mut Check, x: f64, y: f64) {
    let mut g = begin(HARDCORE);
    let _ = hut(&mut g, x, y, 2, HUNG, 0);
    stand_at(&mut g, x, y, 1.0e6, 1.0, 0.0);
    let wall = match g.world.blocks.list.iter().find(|b| framing::kind_of(b.kind) == WALL && (b.x - x).abs() < 1.0 && b.y > y).copied() {
        Some(b) => b,
        None => return c.line(false, "a wall to take down"),
    };
    let mut said = [false, false];
    let mut wood = [0, 0];
    for k in 0..2 {
        survival_mut(&mut g).loot.ground.clear();
        if k == 1 {
            let _ = g.world.blocks.add(wall);
            g.world.blocks.settle();
            // (as much as goes in)
            while survival_mut(&mut g).bag.add(item::WOOD, 1) > 0 {}
        }
        before(&mut g, &wall, x, y);
        let had = survival(&g).bag.count(item::WOOD);
        survival_mut(&mut g).raise_begin(WALL);
        calm(&mut g, 0, 0, 0.1, 5);
        for _n in 0..600 {
            calm(&mut g, 0, BUTTON_RIGHT, 0.1, 1);
            let s = survival(&g);
            said[k] = said[k] || (s.fort.notice_left > 0.0 && s.fort.notice == "Your pack is full: the rest lies at your feet");
        }
        calm(&mut g, 0, 0, 0.1, 3);
        tap(&mut g, KEY_T);
        let s = survival(&g);
        wood[k] = s.bag.count(item::WOOD) - had + s.loot.ground.iter().filter(|o| o.stack.item == item::WOOD).map(|o| o.stack.count as u32).sum::<u32>();
    }
    c.line(said == [false, true] && wood == [4, 4], &format!("what a wall gives back and the pack has no room for lies at one's feet, and that is said ({:?}, {:?} wood)", said, wood));
}

// A house of which nothing is left at all, as after a fire: it can be put back on the bare ground, floor first, after the game was closed too.
fn gone(c: &mut Check, x: f64, y: f64) {
    let mut g = begin(ARCADE);
    let n = hut(&mut g, x, y, 2, HUNG, 1);
    let was: Vec<Built> = g.world.blocks.list.clone();
    stand_at(&mut g, x, y, 1.0e6, 1.0, 0.0);
    for b in was.iter().rev() {
        wear(&mut g, b, 0);
    }
    survival_mut(&mut g).loot.ground.clear();
    calm(&mut g, 0, 0, 0.0, 30);
    let bare = g.world.blocks.list.is_empty();
    let text = g.kept();
    let lines = text.lines().filter(|l| l.starts_with("broken ")).count();
    let mut g = begin(ARCADE);
    let _ = g.take_kept(&text);
    stand_at(&mut g, x, y, 1.0e6, 1.0, 0.0);
    give(&mut g, 40, 100, 0, 0);
    let mut said = None;
    for b in was.iter().filter(|b| framing::kind_of(b.kind) == FLOOR) {
        // from the ground beside it, looking down at where it was
        'look: for side in [-1.0, 1.0] {
            stand_at(&mut g, b.x, b.y + side * 45.0, 1.0e6, 0.0, -side);
            let yaw = g.boom.yaw;
            for turn in -6..7 {
                for tilt in [0.2, 0.35, 0.5, 0.65] {
                    g.boom.yaw = yaw + 0.1 * (turn as f32);
                    calm(&mut g, 0, 0, tilt, 3);
                    if survival(&g).raise.hole.map_or(false, |o| (o.x - b.x).abs() < 1.0 && (o.y - b.y).abs() < 1.0 && framing::kind_of(o.kind) == FLOOR) {
                        said = said.or(survival(&g).fort_hint());
                        calm(&mut g, KEY_T, 0, tilt, 1);
                        calm(&mut g, 0, 0, tilt, 2);
                        calm(&mut g, KEY_E, 0, tilt, 400);
                        calm(&mut g, 0, 0, tilt, 2);
                        break 'look;
                    }
                }
            }
        }
    }
    for b in was.iter().filter(|b| framing::kind_of(b.kind) != FLOOR) {
        give(&mut g, 8, 20, 2, 0);
        let _ = mend(&mut g, b, x, y);
    }
    let back = was.iter().filter(|b| at(&g, b).map_or(false, |p| framing::kind_of(p.kind) == framing::kind_of(b.kind) && p.kind >= b.kind)).count();
    let rest = survival(&g).raise.lost.len();
    c.line(bare && lines == n && said == Some("put the floor back") && back == n && rest == 0, &format!("a house of which nothing is left is put back piece by piece ({} of {} remembered, {} back, {:?}, {} left to do)", lines, n, back, said, rest));
}

// In hardcore nothing changes: T at a hole begins to plan.
fn hardcore(c: &mut Check, x: f64, y: f64) {
    let mut g = begin(HARDCORE);
    let _ = hut(&mut g, x, y, 2, HUNG, 0);
    survival_mut(&mut g).bag.add(item::WOOD, 10);
    let wall = g.world.blocks.list.iter().find(|b| framing::kind_of(b.kind) == WALL && (b.x - x).abs() < 1.0 && b.y > y).copied();
    if let Some(b) = wall {
        wear(&mut g, &b, 0);
        stand_at(&mut g, b.x, b.y - SIDE, b.z + 20.0, 0.0, 1.0);
        calm(&mut g, 0, 0, 0.1, 10);
        let hole = survival(&g).raise.hole.is_none() && !survival(&g).mends();
        tap(&mut g, KEY_T);
        c.line(hole && survival(&g).building.on && framing::is(survival(&g).building.kind), "in hardcore T at a hole begins to plan, as before");
    }
}

pub fn run(c: &mut Check) {
    println!("mend:");
    let at = field(&start());
    let (x, y) = match at {
        Some(p) => p,
        None => return c.line(false, "level ground to build on"),
    };
    pieces(c, x, y);
    begun(c, x, y);
    gone(c, x, y);
    full(c, x, y);
    upstairs(c, x, y);
    overhead(c, x, y);
    later(c, x, y);
    hardcore(c, x, y);
}
