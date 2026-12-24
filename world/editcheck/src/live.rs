// Houses placed, changed, moved and removed while playing (World::change_edits), in the world round the camera with rooms and working
// doors: after each change and its undoing, with the chunks built again one at a time, everything is what it would be in a world that
// had the text from the start; no other house shuts on the way; and only what the line changed loses its plan and its door.

use worldgen::edits::{chunk_of, Edits};
use worldgen::terrain::Ctx;
use worldlib::doors::DoorAt;
use worldlib::farforest::{build_tile, TreeInst, TILE_GU};
use worldlib::farmap::FarBaker;
use worldlib::town::{self, house_centre};
use worldlib::world::World;

use crate::houses::{boxes, tile};
use crate::partial::{parsed, ring, unlike};
use crate::placed::crowded;
use crate::same;
use crate::things;
use crate::Tally;

const CCX: i32 = 1; // the camera's chunk, by the start town
const CCY: i32 = -2;

fn walled() -> World {
    let mut w = ring(3, 2);
    w.doors.worked = true;
    w.doors.full = 6.0;
    w.set_houses(true);
    w
}

// Every chunk and every room there is to make from the camera's chunk.
fn settle(w: &mut World) {
    let (mut idle, mut rounds) = (0, 0);
    while idle < 40 && rounds < 20000 {
        rounds += 1;
        let made = w.plans_made;
        w.prefetch_house(CCX, CCY);
        let built = w.build_next(CCX, CCY);
        // (a house is furnished a room a step, with nothing to show for it until its chunk can be built)
        let busy = built || w.plans_made != made || w.plans.iter().any(|p| !p.ready());
        idle = if busy { 0 } else { idle + 1 };
    }
}

fn open_in(w: &World, cx: i32, cy: i32, x: f64, y: f64) -> Option<(usize, usize)> {
    let i = w.get(cx, cy)?;
    for k in 0..w.slots[i].open.len() {
        if w.slots[i].open[k].spec.lcx == x && w.slots[i].open[k].spec.lcy == y {
            return Some((i, k));
        }
    }
    None
}

// The open houses of the chunks that have rooms: chunk and name.
fn opened(w: &World) -> Vec<(i32, i32, f64, f64)> {
    let mut out = Vec::new();
    for i in 0..w.slots.len() {
        let c = &w.slots[i];
        if !c.live || !c.inner {
            continue;
        }
        for k in 0..c.open.len() {
            out.push((c.cx, c.cy, c.open[k].spec.lcx, c.open[k].spec.lcy));
        }
    }
    out
}

fn groves(a: &World, b: &World) -> usize {
    let mut n = 0;
    for i in 0..a.slots.len() {
        let (p, q) = (&a.slots[i].grove, &b.slots[i].grove);
        let alike = p.trees.len() == q.trees.len() && (0..p.trees.len()).all(|k| p.trees[k].x == q.trees[k].x && p.trees[k].y == q.trees[k].y && p.trees[k].h == q.trees[k].h);
        n += !alike as usize;
    }
    n
}

// The stand-ins of a distant tile, houses and forest, as one list of fingerprints.
fn far(w: &mut World, baker: &FarBaker, tx: i32, ty: i32) -> (Vec<u64>, Vec<u64>) {
    let houses = tile(w, baker, tx, ty).0;
    let seed = w.seed;
    let mut list: Vec<TreeInst> = Vec::new();
    build_tile(&seed, &mut w.cache, &baker.front, &w.pal, tx, ty, 0, w.organic, true, &mut list);
    let mut trees = Vec::new();
    for r in list.iter() {
        trees.push(same::mix(same::mix(same::mix(0, r.x as u64), r.z as u64), ((r.y as u64) << 16) | (r.size as u64)));
    }
    trees.sort();
    (houses, trees)
}

// The middle of a place for a small house in chunk (cx, cy), clear of houses and off the road.
fn spot(w: &mut World, cx: i32, cy: i32) -> Option<(f64, f64)> {
    let seed = w.seed;
    let ctx = Ctx::new(&seed, &mut w.cache, cx, cy);
    for j in 1..9 {
        for i in 1..9 {
            let (x, y) = ((cx as f64) * 1000.0 + (i as f64) * 100.0 + 7.0, (cy as f64) * 1000.0 + (j as f64) * 100.0 + 3.0);
            if ctx.road_near(x, y) > 120.0 && !crowded(&ctx, x, y, 80.0) {
                return Some((x, y));
            }
        }
    }
    None
}

fn house(x: f64, y: f64, turn: f64, more: &str) -> String {
    format!("place house small {} {} turn {}{}", x, y, turn, more)
}

struct Change {
    what: &'static str,
    lines: Vec<String>,
    gone: Vec<(f64, f64)>, // the names of the houses it takes or makes anew
    come: Vec<(f64, f64)>,
    plans: u32, // how many plans are made for it
}

fn steps(t: &mut Tally, baker: &FarBaker) {
    let mut w = walled();
    settle(&mut w);
    let all = opened(&w);
    // a free place in a chunk with rooms beside the camera that has other open houses, and one in a far chunk
    let mut at = None;
    for o in all.iter() {
        let there = all.iter().filter(|p| p.0 == o.0 && p.1 == o.1).count();
        if at.is_none() && (o.0 - CCX).abs() <= 2 && (o.1 - CCY).abs() <= 2 && there > 1 {
            at = spot(&mut w, o.0, o.1);
        }
    }
    let mut away = None;
    for dx in -2..3 {
        if away.is_none() {
            away = spot(&mut w, CCX + dx, CCY + 3);
        }
    }
    let ((x, y), (fx, fy)) = match (at, away) {
        (Some(a), Some(b)) => (a, b),
        _ => {
            t.check(false, "free places for a house near the camera and far from it");
            return;
        }
    };
    let (hcx, hcy) = (chunk_of(x), chunk_of(y));
    // a lot house of that chunk, which a line takes away, and another, which nothing touches
    let mut beside = Vec::new();
    for o in all.iter() {
        if o.0 == hcx && o.1 == hcy {
            beside.push((o.2, o.3));
        }
    }
    let mut listed = Vec::new();
    {
        let seed = w.seed;
        let ctx = Ctx::new(&seed, &mut w.cache, hcx, hcy);
        town::houses(&ctx, hcx, hcy, 0.0, &mut listed);
    }
    let mut lot = None;
    for h in listed.iter() {
        if lot.is_none() && h.0.civic == 0 && beside.iter().any(|b| *b == (h.0.lcx, h.0.lcy)) {
            lot = Some(h.0);
        }
    }
    let (lot, still) = match (lot, beside.len() > 1) {
        (Some(s), true) => (s, if beside[0] == (s.lcx, s.lcy) { beside[1] } else { beside[0] }),
        _ => {
            t.check(false, &format!("two open houses in the chunk of {} {}", x, y));
            return;
        }
    };
    let (mx, my) = house_centre(&lot);
    let taken = format!("remove house {} {}", mx.round(), my.round());
    let name = (x, y);
    let moved = (x + 60.0, y);
    let list = vec![
        Change { what: "a house placed", lines: vec![house(x, y, 20.0, "")], gone: vec![], come: vec![name], plans: 1 },
        Change { what: "turned", lines: vec![house(x, y, 35.0, "")], gone: vec![name], come: vec![name], plans: 1 },
        Change { what: "given a storey", lines: vec![house(x, y, 35.0, " storeys 2")], gone: vec![name], come: vec![name], plans: 1 },
        Change { what: "moved", lines: vec![house(moved.0, moved.1, 35.0, " storeys 2")], gone: vec![name], come: vec![moved], plans: 1 },
        Change { what: "moved far", lines: vec![house(fx, fy, 35.0, " storeys 2")], gone: vec![moved], come: vec![(fx, fy)], plans: 0 },
        Change { what: "undone", lines: vec![], gone: vec![(fx, fy)], come: vec![], plans: 0 },
        Change { what: "a lot's house removed", lines: vec![taken], gone: vec![(lot.lcx, lot.lcy)], come: vec![], plans: 0 },
        Change { what: "and undone", lines: vec![], gone: vec![], come: vec![(lot.lcx, lot.lcy)], plans: 1 },
    ];
    let still_at = open_in(&w, hcx, hcy, still.0, still.1);
    let lot_at = open_in(&w, hcx, hcy, lot.lcx, lot.lcy);
    let (still_at, lot_at) = match (still_at, lot_at) {
        (Some(a), Some(b)) => (a, b),
        _ => return,
    };
    w.set_door(DoorAt { slot: still_at.0, house: still_at.1, n: 0 }, true);
    w.set_door(DoorAt { slot: lot_at.0, house: lot_at.1, n: 0 }, true);
    let tiles = [((x / TILE_GU).floor() as i32, (y / TILE_GU).floor() as i32), ((fx / TILE_GU).floor() as i32, (fy / TILE_GU).floor() as i32), ((mx / TILE_GU).floor() as i32, (my / TILE_GU).floor() as i32)];
    let (mut shut, mut doors, mut retiled, mut steps_seen) = (0, true, 0, 0);
    let mut kept_tiles = true;
    for c in list.iter() {
        let mut before = Vec::new();
        for k in 0..tiles.len() {
            before.push(far(&mut w, baker, tiles[k].0, tiles[k].1));
        }
        let open = opened(&w);
        let made = w.plans_made;
        let since = w.edits_stamp;
        w.change_edits(parsed(&c.lines));
        for n in c.gone.iter() {
            if let Some((i, k)) = open_in(&w, chunk_of(n.0), chunk_of(n.1), n.0, n.1) {
                w.set_door(DoorAt { slot: i, house: k, n: 0 }, true);
            }
        }
        loop {
            w.prefetch_house(CCX, CCY);
            let built = w.build_next(CCX, CCY);
            steps_seen += 1;
            for o in open.iter() {
                let changed = c.gone.iter().any(|g| *g == (o.2, o.3));
                shut += (!changed && open_in(&w, o.0, o.1, o.2, o.3).is_none()) as usize;
            }
            if !built {
                break;
            }
        }
        // all of it was made as the chunks were: nothing is left for later
        let now = w.plans_made.wrapping_sub(made);
        settle(&mut w);
        let later = w.plans_made.wrapping_sub(made) - now;
        for k in 0..tiles.len() {
            let after = far(&mut w, baker, tiles[k].0, tiles[k].1);
            let (ox, oy) = ((tiles[k].0 as f64) * TILE_GU, (tiles[k].1 as f64) * TILE_GU);
            if after != before[k] {
                retiled += 1;
                kept_tiles = kept_tiles && w.touched(since, [ox, oy, ox + TILE_GU, oy + TILE_GU]);
            }
        }
        let mut fresh = walled();
        if c.lines.len() > 0 {
            fresh.set_edits(parsed(&c.lines));
        }
        settle(&mut fresh);
        let wrong = unlike(&w, &fresh);
        t.check(wrong == 0 && now == c.plans && later == 0, &format!("{}: the chunks are those of a world that had the text from the start ({} are not), and {} plans are made ({})", c.what, wrong, c.plans, now));
        // the house beside keeps its open door; a door of a changed house is shut again
        doors = doors && open_in(&w, hcx, hcy, still.0, still.1).map_or(false, |(i, k)| w.slots[i].open[k].doors[0].open);
        for n in c.gone.iter() {
            if !c.come.iter().any(|m| m == n) {
                doors = doors && !w.doors.list.iter().any(|r| (r.lot_x, r.lot_y) == *n);
            }
        }
        for n in c.come.iter() {
            if let Some((i, k)) = open_in(&w, chunk_of(n.0), chunk_of(n.1), n.0, n.1) {
                doors = doors && !w.slots[i].open[k].doors[0].open;
                w.set_door(DoorAt { slot: i, house: k, n: 0 }, true);
            }
        }
    }
    t.check(shut == 0, &format!("no other house shuts, at any of the {} builds", steps_seen));
    t.check(doors, "the house beside keeps its open door through all of it; a changed one is built with its doors shut");
    t.check(kept_tiles && retiled >= 6, &format!("the distant tiles that change are among the touched ({} did)", retiled));
}

// A chunk keeps the box of a house by the house's name, which is not its middle, and a removal goes by the middle: a house with a
// chunk that keeps its box beyond 1500 of the removal's circle is removed, and that chunk follows.
fn named_off(t: &mut Tally) {
    let mut w = ring(3, 2);
    let mut found = None;
    for dy in -12..13 {
        for dx in -12..13 {
            let (cx, cy) = (CCX + dx, CCY + dy);
            if found.is_some() {
                continue;
            }
            let seed = w.seed;
            let ctx = Ctx::new(&seed, &mut w.cache, cx, cy);
            let mut listed = Vec::new();
            town::houses(&ctx, cx, cy, 1500.0, &mut listed);
            let (ox, oy) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
            for h in listed.iter() {
                let (mx, my) = house_centre(&h.0);
                let line = format!("remove house {} {}", mx.round(), my.round());
                let gone = parsed(&[line.clone()]).removals[0];
                let out = gone.r + 1500.0;
                if found.is_none() && h.0.civic == 0 && (gone.x + out < ox || gone.x - out > ox + 1000.0 || gone.y + out < oy || gone.y - out > oy + 1000.0) {
                    found = Some((line, cx, cy, h.0));
                }
            }
        }
    }
    let (line, cx, cy, s) = match found {
        Some(v) => v,
        None => {
            t.check(false, "a house near the start town with a chunk that lists it beyond 1500 of its removal");
            return;
        }
    };
    while w.build_next(cx, cy) {}
    let had = w.get(cx, cy).map_or(0, |i| boxes(&w.slots[i], &s));
    w.change_edits(parsed(&[line.clone()]));
    while w.build_next(cx, cy) {}
    let mut fresh = ring(3, 2);
    fresh.set_edits(parsed(&[line]));
    while fresh.build_next(cx, cy) {}
    let has = w.get(cx, cy).map_or(1, |i| boxes(&w.slots[i], &s));
    let wrong = unlike(&w, &fresh);
    t.check(had > 0 && has == 0 && wrong == 0, &format!("a chunk that keeps a house's box beyond 1500 of its removal loses it too ({} chunks are not as from the start)", wrong));
}

// The branching trees under a placed house go with its chunk's rebuild, and come back.
fn grove(t: &mut Tally) {
    let mut w = things::world_for(0, false, false);
    w.radius = 2;
    w.set_rich(true);
    w.set_forest(true);
    w.set_edits(Edits::none());
    let mut found = None;
    for r in 0..40 {
        let c = things::build(&mut w, &worldgen::colour::Look::new(), CCX - r, CCY, true);
        if found.is_none() && c.grove.trees.len() > 3 {
            found = Some((c.cx, (c.cx as f64) * 1000.0 + c.grove.trees[0].x as f64, (c.cy as f64) * 1000.0 + c.grove.trees[0].y as f64));
        }
    }
    let (cx, x, y) = match found {
        Some(v) => v,
        None => {
            t.check(false, "branching trees near the start town");
            return;
        }
    };
    while w.build_next(cx, CCY) {}
    let count = |w: &World| {
        let mut n = 0;
        for i in 0..w.slots.len() {
            n += w.slots[i].grove.trees.len();
        }
        n
    };
    let had = count(&w);
    let lines = vec![house(x.round(), y.round(), 0.0, "")];
    w.change_edits(parsed(&lines));
    while w.build_next(cx, CCY) {}
    let mut fresh = things::world_for(0, false, false);
    fresh.radius = 2;
    fresh.set_rich(true);
    fresh.set_forest(true);
    fresh.set_edits(parsed(&lines));
    while fresh.build_next(cx, CCY) {}
    let placed = count(&w);
    let same_there = groves(&w, &fresh) == 0;
    w.change_edits(Edits::none());
    while w.build_next(cx, CCY) {}
    t.check(same_there && placed < had && count(&w) == had, &format!("branching trees: {} of {} go under a placed house and come back with its line", had - placed.min(had), had));
}

pub fn run(t: &mut Tally, baker: &FarBaker) {
    steps(t, baker);
    named_off(t);
    grove(t);
}
