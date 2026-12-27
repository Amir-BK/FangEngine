// Editing while playing (World::change_edits): after any list of changes and the streaming that follows, every chunk, group of cars
// and stand-in tile is what it would be in a world that had the resulting text from the start, and what was not touched is not built
// again.

use worldgen::edits;
use worldlib::doors::DoorAt;
use worldlib::cars::{Car, Cars};
use worldlib::farforest::{build_tile, TreeInst, TILE_GU};
use worldlib::farmap::FarBaker;
use worldlib::townprops;
use worldlib::world::World;

use crate::same::{chunk_print, mix};
use crate::things::{self, Chunks};
use crate::trees::{line_of, lone};
use crate::Tally;

const CCX: i32 = 1; // the camera's chunk, by the start town
const CCY: i32 = -2;

// One change to the text: lines added at the end, or the line at `drop` taken out; `at`: where it can change anything, (x, y, reach).
struct Step {
    add: Vec<String>,
    drop: Option<usize>,
    at: Vec<(f64, f64, f64)>,
}

fn add(line: String, x: f64, y: f64, reach: f64) -> Step {
    Step { add: vec![line], drop: None, at: vec![(x, y, reach)] }
}

pub fn parsed(lines: &[String]) -> edits::Edits {
    if lines.len() == 0 {
        return edits::Edits::none();
    }
    let mut text = String::from("world dead-signal grid\n");
    for i in 0..lines.len() {
        text.push_str(&lines[i]);
        text.push('\n');
    }
    match worldlib::editfile::parse(&text) {
        Ok(e) => e,
        Err(errors) => {
            println!("FAIL the check's own edits: {}", errors[0]);
            std::process::exit(1);
        }
    }
}

fn stream_all(w: &mut World, cx: i32, cy: i32) {
    while w.build_next(cx, cy) {}
}

pub fn ring(radius: i32, detail: i32) -> World {
    let mut w = things::world_for(0, false, false);
    w.radius = radius;
    w.set_detail(detail);
    w
}

fn square_touched(cx: i32, cy: i32, at: &[(f64, f64, f64)]) -> bool {
    let x = (cx as f64) * 1000.0;
    let y = (cy as f64) * 1000.0;
    for i in 0..at.len() {
        let (px, py, r) = at[i];
        if px - r <= x + 1000.0 && px + r >= x && py - r <= y + 1000.0 && py + r >= y {
            return true;
        }
    }
    false
}

// Slots of the two worlds that are not the same: what is drawn, what stops, the detail.
pub fn unlike(a: &World, b: &World) -> usize {
    let mut n = 0;
    for i in 0..a.slots.len() {
        let (p, q) = (&a.slots[i], &b.slots[i]);
        if p.live != q.live {
            n += 1;
        } else if p.live && (p.cx != q.cx || p.cy != q.cy || p.detail != q.detail || p.inner != q.inner || chunk_print(p) != chunk_print(q)) {
            n += 1;
        }
    }
    n
}

// A wire that reaches from the chunk that draws it into another, near the start town: that chunk, and the pole over there.
fn crossing_wire(w: &mut World) -> Option<(i32, i32, f64, f64)> {
    for cy in (CCY - 8)..(CCY + 9) {
        for cx in (CCX - 8)..(CCX + 9) {
            let list = things::props_of(w, cx, cy);
            for i in 0..list.len() {
                let p = list[i];
                if p.kind != townprops::PROP_WIRE {
                    continue;
                }
                let ends = [(p.x, p.y), (p.x + p.ux * p.len, p.y + p.uy * p.len)];
                for e in 0..2 {
                    let (x, y) = ends[e];
                    if edits::chunk_of(x) != cx || edits::chunk_of(y) != cy {
                        return Some((cx, cy, x.round(), y.round()));
                    }
                }
            }
        }
    }
    None
}

// Removing that pole reaches the wire's chunk too.
fn wires(t: &mut Tally) {
    let mut w = ring(3, 2);
    let (cx, cy, x, y) = match crossing_wire(&mut w) {
        Some(v) => v,
        None => {
            t.check(false, "a wire that crosses a chunk line near the start town");
            return;
        }
    };
    stream_all(&mut w, cx, cy);
    let had = match w.get(cx, cy) {
        Some(i) => chunk_print(&w.slots[i]),
        None => return,
    };
    let lines = vec![format!("remove pole {} {}", x, y)];
    w.change_edits(parsed(&lines));
    stream_all(&mut w, cx, cy);
    let mut fresh = ring(3, 2);
    fresh.set_edits(parsed(&lines));
    stream_all(&mut fresh, cx, cy);
    let lost = match w.get(cx, cy) {
        Some(i) => chunk_print(&w.slots[i]) != had,
        None => false,
    };
    t.check(lost && unlike(&w, &fresh) == 0, "a pole removed: the chunk that draws the wire reaching it is built again without it, as from the start");
}

// The changes the chunks and the stand-ins are put through, each on top of the one before, and then taken back.
fn steps(w: &mut World) -> Option<Vec<Step>> {
    let mut chunks = Chunks::new();
    let tree = lone(&mut chunks, w, edits::TREE)?;
    let (ox, oy) = ((CCX as f64) * 1000.0, (CCY as f64) * 1000.0);
    let mut out: Vec<Step> = Vec::new();
    out.push(add(line_of("tree", &tree), tree.x.round(), tree.y.round(), 12.0));
    out.push(add(format!("place tree pine {} {} size 1.4", ox + 250.0, oy + 260.0), ox + 250.0, oy + 260.0, 0.0));
    out.push(add(format!("place rock {} {}", ox - 640.0, oy + 1500.0), ox - 640.0, oy + 1500.0, 0.0));
    // on the line between two chunks
    out.push(add(format!("place bin {} {}", ox + 1000.0, oy + 430.0), ox + 1000.0, oy + 430.0, 0.0));
    out.push(add(format!("remove all {} {} within 700", ox + 100.0, oy + 100.0), ox + 100.0, oy + 100.0, 1180.0));
    out.push(add(String::from("remove all 8000 -4000 within 600"), 8000.0, -4000.0, 1080.0));
    out.push(add(String::from("place tree leafy 8003 -3950 size 2"), 8003.0, -3950.0, 0.0));
    // the second line out of the middle (the placed tree), then the last two, and the rest at once
    out.push(Step { add: Vec::new(), drop: Some(1), at: vec![(ox + 250.0, oy + 260.0, 0.0)] });
    out.push(Step { add: Vec::new(), drop: Some(5), at: vec![(8003.0, -3950.0, 0.0)] });
    out.push(Step { add: Vec::new(), drop: Some(4), at: vec![(8000.0, -4000.0, 1080.0)] });
    Some(out)
}

fn applied(lines: &mut Vec<String>, s: &Step) {
    if let Some(i) = s.drop {
        lines.remove(i);
    }
    for i in 0..s.add.len() {
        lines.push(s.add[i].clone());
    }
}

fn chunks_after_changes(t: &mut Tally, list: &[Step]) {
    let mut w = ring(3, 2);
    stream_all(&mut w, CCX, CCY);
    let mut lines: Vec<String> = Vec::new();
    let mut wrong = 0;
    let mut marked = 0;
    let mut built = 0;
    let mut kept = 0;
    let mut bad_sets = 0;
    let n = list.len() + 1;
    for k in 0..n {
        let mut at: Vec<(f64, f64, f64)> = Vec::new();
        if k < list.len() {
            applied(&mut lines, &list[k]);
            for i in 0..list[k].at.len() {
                at.push(list[k].at[i]);
            }
        } else {
            // back to no edits at all: every place any of the remaining lines can change
            for i in 0..list.len() {
                for j in 0..list[i].at.len() {
                    if i == 0 || i == 2 || i == 3 || i == 4 {
                        at.push(list[i].at[j]);
                    }
                }
            }
            lines.clear();
        }
        let mut before: Vec<(u32, bool)> = Vec::new();
        for i in 0..w.slots.len() {
            before.push((w.slots[i].made, w.slots[i].detail));
        }
        let live = w.live;
        w.change_edits(parsed(&lines));
        // nothing is dropped: what is touched is marked, and stands until it is built again
        for i in 0..w.slots.len() {
            let c = &w.slots[i];
            if c.live && (c.stale != square_touched(c.cx, c.cy, &at) || c.made != before[i].0) {
                bad_sets += 1;
            }
            if c.live && c.stale {
                marked += 1;
            }
        }
        if w.live != live {
            bad_sets += 1;
        }
        stream_all(&mut w, CCX, CCY);
        for i in 0..w.slots.len() {
            let c = &w.slots[i];
            if !c.live {
                continue;
            }
            let again = c.made != before[i].0;
            if again != square_touched(c.cx, c.cy, &at) || c.stale || c.detail != before[i].1 {
                bad_sets += 1;
            }
            if again {
                built += 1;
            } else {
                kept += 1;
            }
        }
        let mut fresh = ring(3, 2);
        fresh.set_edits(parsed(&lines));
        stream_all(&mut fresh, CCX, CCY);
        wrong += unlike(&w, &fresh);
    }
    t.check(wrong == 0, &format!("{} changes while the chunks stand: after each, every chunk is that of a world that had the text from the start", n));
    t.check(bad_sets == 0 && marked == built && built > 0 && kept > 4 * built, &format!("the touched ones are marked and built again with their detail, {} times in all; the other {} are not built again", built, kept));

    // a figure does not wait: the stale chunks beside the camera are built by stream whatever its budget, those farther out stay
    let mut w = ring(3, 2);
    stream_all(&mut w, CCX, CCY);
    let (ox, oy) = ((CCX as f64) * 1000.0, (CCY as f64) * 1000.0);
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("remove all {} {} within 2000", ox + 500.0, oy + 500.0));
    w.change_edits(parsed(&lines));
    let n = w.stream(CCX, CCY, 1, 0);
    let mut near = 0;
    let mut far = 0;
    for dy in -3..4 {
        for dx in -3..4 {
            if let Some(i) = w.get(CCX + dx, CCY + dy) {
                if w.slots[i].stale {
                    if dx.abs() <= 1 && dy.abs() <= 1 {
                        near += 1;
                    } else {
                        far += 1;
                    }
                }
            }
        }
    }
    t.check(n == 9 && near == 0 && far > 0 && w.live == 49, &format!("stream builds the 9 stale chunks beside the camera at once; {} farther out wait their turn and are still there", far));
}

// A house with rooms is built again with them, also where a fresh build from there would not give it any.
fn open_houses(t: &mut Tally) {
    let mut w = ring(5, 5);
    w.set_houses(true);
    for _i in 0..3000 {
        w.prefetch_house(CCX, CCY);
        w.build_next(CCX, CCY);
    }
    let mut found: Option<(i32, i32, usize)> = None;
    for dy in -1..2 {
        for dx in -1..2 {
            if let Some(i) = w.get(CCX + dx, CCY + dy) {
                if found.is_none() && w.slots[i].inner && w.slots[i].open.len() > 0 {
                    found = Some((CCX + dx, CCY + dy, w.slots[i].open.len()));
                }
            }
        }
    }
    let (cx, cy, open) = match found {
        Some(v) => v,
        None => {
            t.check(false, "an open house near the start town");
            return;
        }
    };
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("place bin {} {}", (cx as f64) * 1000.0 + 500.0, (cy as f64) * 1000.0 + 500.0));
    // from four chunks off: beyond where a chunk gets rooms, within where it keeps them
    let away = cx + 4;
    stream_all(&mut w, away, cy);
    let made = match w.get(cx, cy) {
        Some(i) => w.slots[i].made,
        None => 0,
    };
    w.change_edits(parsed(&lines));
    stream_all(&mut w, away, cy);
    let mut ok = false;
    if let Some(i) = w.get(cx, cy) {
        let c = &w.slots[i];
        ok = c.made != made && c.inner && c.open.len() == open;
        let mut fresh = ring(5, 5);
        fresh.set_houses(true);
        fresh.set_edits(parsed(&lines));
        for _k in 0..3000 {
            fresh.prefetch_house(CCX, CCY);
            fresh.build_next(CCX, CCY);
        }
        stream_all(&mut fresh, away, cy);
        ok = ok && match fresh.get(cx, cy) {
            Some(j) => chunk_print(c) == chunk_print(&fresh.slots[j]),
            None => false,
        };
    }
    t.check(ok, &format!("a chunk with {} open houses, built again for an edit from four chunks off, keeps its rooms", open));
}

// Doors that work (survival): an open and a broken one stay so when their chunk is built again for an edit beside the house.
fn doors_kept(t: &mut Tally) {
    let mut w = ring(4, 4);
    w.doors.worked = true;
    w.doors.full = 6.0;
    w.set_houses(true);
    for _i in 0..2000 {
        w.prefetch_house(CCX, CCY);
        w.build_next(CCX, CCY);
    }
    let mut found = None;
    for i in 0..w.slots.len() {
        if found.is_none() && w.slots[i].live && w.slots[i].open.len() > 0 && w.slots[i].open[0].doors.len() > 2 {
            found = Some(i);
        }
    }
    let i = match found {
        Some(v) => v,
        None => {
            t.check(false, "a house with three doors near the start town");
            return;
        }
    };
    w.set_door(DoorAt { slot: i, house: 0, n: 0 }, true);
    let broke = w.hit_door(DoorAt { slot: i, house: 0, n: 1 }, 10.0);
    let made = w.slots[i].made;
    let lines = vec![format!("place bin {} {}", (w.slots[i].cx as f64) * 1000.0 + 500.0, (w.slots[i].cy as f64) * 1000.0 + 500.0)];
    w.change_edits(parsed(&lines));
    stream_all(&mut w, CCX, CCY);
    let d = &w.slots[i].open[0].doors;
    let ok = broke && w.slots[i].made != made && d[0].open && d[0].hp > 0.0 && d[1].hp <= 0.0 && !d[2].open && d[2].hp == 6.0;
    t.check(ok, "an open door and a broken one stay so when their chunk is built again for an edit");
}

// ---- cars --------------------------------------------------------------------------------------------------------------

fn settle(w: &mut World, cars: &mut Cars) {
    stream_all(w, CCX, CCY);
    for _i in 0..60 {
        cars.stream(w, CCX, CCY);
    }
}

// Every group of cars that would be drawn: its chunk and a fingerprint of its mesh; and the cars standing in it.
fn groups(cars: &Cars, radius: i32) -> Vec<(i32, i32, u64, u64, u32)> {
    let mut out = Vec::new();
    for i in 0..cars.group_count() {
        if let Some((cx, cy, stamp, b)) = cars.group(i, CCX, CCY, radius) {
            let mut h: u64 = 0xcbf29ce484222325;
            for k in 0..b.positions.len() {
                let p = b.positions[k];
                h = mix(mix(mix(h, p.x.to_bits() as u64), p.y.to_bits() as u64), p.z.to_bits() as u64);
            }
            for k in 0..b.colors.len() {
                let c = b.colors[k];
                h = mix(h, ((c.r as u64) << 16) | ((c.g as u64) << 8) | (c.b as u64));
            }
            let mut list: Vec<Car> = Vec::new();
            cars.standing(cx, cy, &mut list);
            let mut s: u64 = 0xcbf29ce484222325;
            for k in 0..list.len() {
                let c = list[k];
                s = mix(mix(mix(s, c.state.x.to_bits()), c.state.y.to_bits()), c.state.angle.to_bits());
                s = mix(s, ((c.style as u64) << 16) | ((c.paint as u64) << 8) | (c.look as u64));
            }
            out.push((cx, cy, h, s, stamp));
        }
    }
    out
}

fn same_groups(a: &[(i32, i32, u64, u64, u32)], b: &[(i32, i32, u64, u64, u32)]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    for i in 0..a.len() {
        if a[i].0 != b[i].0 || a[i].1 != b[i].1 || a[i].2 != b[i].2 || a[i].3 != b[i].3 {
            return false;
        }
    }
    true
}

fn stands(cars: &Cars, x: f64, y: f64) -> bool {
    let mut list: Vec<Car> = Vec::new();
    cars.standing(edits::chunk_of(x), edits::chunk_of(y), &mut list);
    for i in 0..list.len() {
        if (list[i].state.x - x).abs() < 1.0 && (list[i].state.y - y).abs() < 1.0 {
            return true;
        }
    }
    false
}

fn cars_after_changes(t: &mut Tally) {
    let mut w = ring(5, 5);
    let mut cars = Cars::new();
    settle(&mut w, &mut cars);
    // a parked car of the seed's near the camera
    let mut parked = None;
    for dy in -2..3 {
        for dx in -2..3 {
            let list = things::cars_of(&mut w, CCX + dx, CCY + dy);
            if parked.is_none() && list.len() > 0 {
                parked = Some((list[0].x.round(), list[0].y.round()));
            }
        }
    }
    let (px, py) = match parked {
        Some(v) => v,
        None => {
            t.check(false, "a parked car near the start town");
            return;
        }
    };
    let (ox, oy) = ((CCX as f64) * 1000.0, (CCY as f64) * 1000.0);
    let texts: [Vec<String>; 5] = [
        vec![format!("remove car {} {}", px, py)],
        vec![format!("remove car {} {}", px, py), format!("place car pickup {} {} turn 90 paint 2", ox + 400.0, oy + 500.0)],
        vec![format!("remove car {} {}", px, py), format!("place car pickup {} {} turn 90 paint 2", ox + 400.0, oy + 500.0), format!("place car sedan {} {}", ox + 700.0, oy + 500.0)],
        vec![format!("place car sedan {} {}", ox + 700.0, oy + 500.0)],
        Vec::new(),
    ];
    let mut wrong = 0;
    let mut others = 0;
    let mut kept_stamps = 0;
    for k in 0..texts.len() {
        let before = groups(&cars, w.radius);
        w.change_edits(parsed(&texts[k]));
        settle(&mut w, &mut cars);
        let after = groups(&cars, w.radius);
        for i in 0..after.len() {
            for j in 0..before.len() {
                if after[i].0 == before[j].0 && after[i].1 == before[j].1 {
                    others += 1;
                    if after[i].4 == before[j].4 {
                        kept_stamps += 1;
                    }
                }
            }
        }
        let mut fresh = ring(5, 5);
        fresh.set_edits(parsed(&texts[k]));
        let mut fc = Cars::new();
        settle(&mut fresh, &mut fc);
        if !same_groups(&after, &groups(&fc, fresh.radius)) {
            wrong += 1;
        }
        wrong += unlike(&w, &fresh);
    }
    t.check(wrong == 0 && kept_stamps > 0 && others - kept_stamps <= 6, &format!("{} changes to the cars: after each, the groups and the obstacles are those of a fresh world; {} of {} groups stood untouched", texts.len(), kept_stamps, others));

    // the player takes a placed car: other edits leave it taken, deleting its line and placing it again shows it
    let (ax, ay) = (ox + 400.0, oy + 500.0);
    let (bx, by) = (ox + 700.0, oy + 500.0);
    let a = format!("place car pickup {} {} paint 2", ax, ay);
    let b = format!("place car sedan {} {}", bx, by);
    w.change_edits(parsed(&[a.clone()]));
    settle(&mut w, &mut cars);
    let mut boarded = false;
    if let Some((_d, i, k)) = cars.in_reach(&w, [ax, ay, w.footing(ax, ay)]) {
        cars.board(&mut w, i, k, 0.0, (ax, ay, 500.0));
        boarded = cars.driving();
    }
    settle(&mut w, &mut cars);
    let gone = !stands(&cars, ax, ay);
    w.change_edits(parsed(&[b.clone(), a.clone()]));
    settle(&mut w, &mut cars);
    let still = !stands(&cars, ax, ay) && stands(&cars, bx, by);
    w.change_edits(parsed(&[b.clone()]));
    settle(&mut w, &mut cars);
    w.change_edits(parsed(&[b.clone(), a.clone()]));
    settle(&mut w, &mut cars);
    t.check(boarded && gone && still && stands(&cars, ax, ay) && stands(&cars, bx, by), "a taken placed car stays taken when a line comes before its own, and shows again when its line is deleted and written anew");
}

// ---- stand-ins ---------------------------------------------------------------------------------------------------------

fn tile_print(w: &mut World, baker: &FarBaker, tx: i32, ty: i32, band: i32) -> Vec<u64> {
    let seed = w.seed;
    let mut list: Vec<TreeInst> = Vec::new();
    build_tile(&seed, &mut w.cache, &baker.front, &w.pal, tx, ty, band, w.organic, true, &mut list);
    let mut out = Vec::new();
    for i in 0..list.len() {
        let s = list[i];
        let mut h: u64 = 0xcbf29ce484222325;
        h = mix(h, ((s.x as u64) << 48) | ((s.z as u64) << 32) | ((s.y as u64) << 16) | (s.w as u64));
        out.push(mix(h, ((s.r as u64) << 24) | ((s.g as u64) << 16) | ((s.b as u64) << 8) | (s.size as u64)));
    }
    out
}

fn stand_ins_after_changes(t: &mut Tally, list: &[Step]) {
    let mut w = things::world_for(0, false, false);
    let mut baker = FarBaker::new();
    let seed = w.seed;
    baker.bake_now(&w.pal, &seed, 4000.0, -4000.0);
    let tiles: [(i32, i32); 6] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (0, 0), (1, 0)];
    let bands: [i32; 2] = [0, 2];
    let mut prints: Vec<Vec<u64>> = Vec::new();
    for i in 0..tiles.len() {
        for b in 0..bands.len() {
            prints.push(tile_print(&mut w, &baker, tiles[i].0, tiles[i].1, bands[b]));
        }
    }
    let mut lines: Vec<String> = Vec::new();
    let mut differed = 0;
    let mut missed = 0;
    let mut spared = 0;
    for k in 0..list.len() {
        applied(&mut lines, &list[k]);
        let since = w.edits_stamp;
        w.change_edits(parsed(&lines));
        for i in 0..tiles.len() {
            let x = (tiles[i].0 as f64) * TILE_GU;
            let y = (tiles[i].1 as f64) * TILE_GU;
            let touched = w.touched(since, [x, y, x + TILE_GU, y + TILE_GU]);
            if !touched {
                spared += 1;
            }
            for b in 0..bands.len() {
                let now = tile_print(&mut w, &baker, tiles[i].0, tiles[i].1, bands[b]);
                let at = i * bands.len() + b;
                if now != prints[at] {
                    differed += 1;
                    if !touched {
                        missed += 1;
                    }
                }
                prints[at] = now;
            }
        }
    }
    t.check(missed == 0 && differed > 6 && spared > 0, &format!("stand-ins: {} tiles came out otherwise after a change, each of them touched; {} times a tile was spared", differed, spared));
}

pub fn run(t: &mut Tally) {
    let mut w = things::world_for(0, false, false);
    let list = match steps(&mut w) {
        Some(l) => l,
        None => {
            t.check(false, "a lone tree near the start town");
            return;
        }
    };
    chunks_after_changes(t, &list);
    wires(t);
    open_houses(t);
    doors_kept(t);
    cars_after_changes(t);
    stand_ins_after_changes(t, &list);
    // the same set again reaches nothing
    let mut w = things::world_for(0, false, false);
    let mut lines: Vec<String> = Vec::new();
    applied(&mut lines, &list[0]);
    w.change_edits(parsed(&lines));
    let since = w.edits_stamp;
    w.change_edits(parsed(&lines));
    t.check(!w.touched(since, [-1.0e9, -1.0e9, 1.0e9, 1.0e9]) && w.touched(since.wrapping_sub(1), [-1.0e9, -1.0e9, 1.0e9, 1.0e9]), "a change to the same edits reaches nothing");
}
