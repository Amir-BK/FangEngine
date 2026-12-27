// manycheck - a world that keeps chunks for several eyes (World::for_many, worldlib/src/manyeyes.rs) against the ring made for one, with
// the settings the survival game plays with: the island of 10 km, mountains, rivers, roads, the sea, houses with doors that work, the
// civic buildings, the richer look and an edit file. No pictures.
//   manycheck          PASS / FAIL lines, "ALL PASS" last, exit status 1 on a failure; the same text every run
//   manycheck times    milliseconds a chunk for one eye and for two, and of a tick with nothing to build for 32 (stderr)
//   manycheck horde N  what the zombies round N eyes in N towns cost the server, call by call (stderr)
//   manycheck census towns|country   who lives in settlements of every size; out in the country, at places all over the default island
//   manycheck mem N    the process's memory with a settled world of N eyes and no pictures (stderr; Linux)

use worldgen::edits::{self, Edits};
use worldgen::island::DEFAULT_RADIUS;
use worldgen::isleroads::towns_of;
use worldgen::roads::{HAMLET, OMT_F, TOWN, VILLAGE};
use worldlib::doors::DoorAt;
use worldlib::farforest::{in_town, towns_near};
use worldlib::game::SEEDS;
use worldlib::horde::{residents, Herd, Wish};
use worldlib::housewalk::Block;
use worldlib::walker::{self, Feet};
use worldlib::world::{World, INNER_KEEP, INNER_R};

const RADIUS: i32 = 4;
const NEAR: i32 = 3;
const BASIS: u64 = 1469598103934665603;

struct Check {
    failures: u32,
}

impl Check {
    fn line(&mut self, ok: bool, what: &str) {
        if ok {
            println!("PASS  {}", what);
        } else {
            println!("FAIL  {}", what);
            self.failures += 1;
        }
    }
}

fn read_edits(lines: &str) -> Edits {
    match edits::parse(&format!("world {} organic\n{}", SEEDS[0], lines)) {
        Ok(e) => e,
        Err(errors) => {
            println!("FAIL  the check's own edits: {}", errors[0]);
            std::process::exit(1);
        }
    }
}

// The settings of the survival game, in the order it makes them.
fn dress(w: &mut World) {
    w.seed.civic = true;
    w.doors.worked = true;
    w.doors.full = survival::door::HP;
    w.set_rich(true);
    w.set_forest(true);
    w.set_relief(true);
    w.set_island(DEFAULT_RADIUS);
    w.set_sea(true);
    w.set_roads(true);
    w.set_houses(true);
}

fn many() -> World {
    let mut w = World::for_many(SEEDS[0], RADIUS);
    dress(&mut w);
    w
}

fn ring() -> World {
    let mut w = World::with_max(SEEDS[0], RADIUS);
    w.radius = RADIUS;
    dress(&mut w);
    w
}

// As new, but for the island's rivers and roads: no chunk, no plan, no door record, caches that have seen nothing.
fn fresh(w: &mut World, edit_lines: &str) {
    w.doors.list.clear();
    w.pictures = true;
    w.set_edits(read_edits(edit_lines));
    w.set_relief(true);
}

fn mix(h: u64, v: u64) -> u64 {
    (h ^ v).wrapping_mul(1099511628211)
}

fn mix_f(h: u64, v: f64) -> u64 {
    mix(h, v.to_bits())
}

fn mix_block(mut h: u64, b: &Block) -> u64 {
    for v in [b.a0, b.a1, b.f0, b.f1, b.z0, b.z1] {
        h = mix_f(h, v);
    }
    h
}

fn mix_blocks(mut h: u64, list: &Vec<Block>) -> u64 {
    h = mix(h, list.len() as u64);
    for i in 0..list.len() {
        h = mix_block(h, &list[i]);
    }
    h
}

// The ground, the water and what stops a walker in the open: the same however near the eye is.
fn outside(w: &World, i: usize) -> u64 {
    let c = &w.slots[i];
    let mut h = BASIS;
    h = mix(h, c.cx as u64);
    h = mix(h, c.cy as u64);
    for k in 0..121 {
        h = mix(h, c.hn[k].to_bits() as u64);
        h = mix(h, c.wn[k].to_bits() as u64);
        h = mix(h, c.rn[k].to_bits() as u64);
    }
    h = mix(h, c.lift.len() as u64);
    for k in 0..c.lift.len() {
        h = mix(h, c.lift[k] as u64);
    }
    h = mix(h, c.obs.len() as u64);
    for k in 0..c.obs.len() {
        let o = &c.obs[k];
        h = mix(h, o.kind as u64);
        for v in [o.x, o.y, o.ux, o.uy, o.hu, o.hv, o.z0, o.top, o.rise, o.crown_r, o.crown_z0, o.crown_top, o.lot_x, o.lot_y] {
            h = mix_f(h, v);
        }
    }
    h
}

fn doors_of(w: &World, i: usize, mut h: u64) -> u64 {
    for k in 0..w.slots[i].open.len() {
        let house = &w.slots[i].open[k];
        h = mix_f(h, house.spec.lcx);
        h = mix_f(h, house.spec.lcy);
        for n in 0..house.doors.len() {
            h = mix(h, house.doors[n].open as u64);
            h = mix_f(h, house.doors[n].hp);
        }
    }
    h
}

// All that a walker meets: with the above, how the chunk was built, and the walls, floors, furniture and doors of its open houses.
fn inside(w: &World, i: usize) -> u64 {
    let c = &w.slots[i];
    let mut h = outside(w, i);
    // (of a chunk with no house and no shed to open, `inner` only says from how near it was last built: the game asks it of the chunk
    // that draws a house (survive_foes.rs), and no two ways of getting here need agree)
    let inner = c.inner && (c.lots.len() > 0 || c.sheds > 0 || c.open.len() > 0);
    for v in [c.detail as u64, inner as u64, c.sheds as u64, c.ajar as u64, c.lots.len() as u64, c.open.len() as u64] {
        h = mix(h, v);
    }
    for k in 0..c.open.len() {
        let house = &c.open[k];
        h = mix(h, house.walls.len() as u64);
        for n in 0..house.walls.len() {
            h = mix(h, house.walls[n].floor as u64);
            h = mix_block(h, &house.walls[n].b);
        }
        h = mix_blocks(h, &house.solid);
        h = mix_blocks(h, &house.floors);
        h = mix_blocks(h, &house.cover);
        h = mix_blocks(h, &house.pieces);
        for n in 0..house.doors.len() {
            h = mix_block(h, &house.doors[n].rest);
        }
    }
    doors_of(w, i, h)
}

// What differs round (cx, cy) between two worlds: within INNER_R everything, out to the radius what is outside (farther than INNER_R a
// house keeps rooms or not by where the eye has been).
fn differences(a: &World, b: &World, cx: i32, cy: i32) -> u32 {
    let mut n = 0;
    for dy in -RADIUS..(RADIUS + 1) {
        for dx in -RADIUS..(RADIUS + 1) {
            match (a.get(cx + dx, cy + dy), b.get(cx + dx, cy + dy)) {
                (Some(i), Some(j)) => {
                    let near = dx * dx + dy * dy <= INNER_R * INNER_R;
                    let same = if near { inside(a, i) == inside(b, j) } else { outside(a, i) == outside(b, j) };
                    if !same {
                        n += 1;
                    }
                }
                _ => n += 1,
            }
        }
    }
    n
}

// How far the plans of houses have come.
fn progress(w: &World) -> u64 {
    let mut n = w.plans.len() as u64;
    for i in 0..w.plans.len() {
        n += 1000 * (w.plans[i].floor as u64 * 100 + w.plans[i].room as u64);
    }
    n
}

// A world that is still building after this many rounds never will be done: two rules undo each other.
fn give_up_after(rounds: u32) {
    if rounds > 12 {
        println!("FAIL  the chunks never settle: the same are built over and over");
        std::process::exit(1);
    }
}

fn settle_ring(w: &mut World, cx: i32, cy: i32) {
    let mut rounds = 0;
    loop {
        rounds += 1;
        give_up_after(rounds);
        let built = w.stream(cx, cy, NEAR, 1000);
        let mut steps = 0;
        loop {
            let was = progress(w);
            w.prefetch_house(cx, cy);
            if progress(w) == was {
                break;
            }
            steps += 1;
        }
        if built == 0 && steps == 0 {
            break;
        }
    }
}

// How often each place has been built.
struct Tally {
    list: Vec<(i32, i32, u32, u32)>, // cx, cy, the last build seen there, how many
}

impl Tally {
    fn new() -> Tally {
        Tally { list: Vec::new() }
    }

    fn look(&mut self, w: &World) {
        for i in 0..w.slots.len() {
            let c = &w.slots[i];
            if !c.live {
                continue;
            }
            let mut found = false;
            for k in 0..self.list.len() {
                if self.list[k].0 == c.cx && self.list[k].1 == c.cy {
                    if self.list[k].2 != c.made {
                        self.list[k].2 = c.made;
                        self.list[k].3 += 1;
                    }
                    found = true;
                    break;
                }
            }
            if !found {
                self.list.push((c.cx, c.cy, c.made, 1));
            }
        }
    }

    fn at(&self, cx: i32, cy: i32) -> u32 {
        for k in 0..self.list.len() {
            if self.list[k].0 == cx && self.list[k].1 == cy {
                return self.list[k].3;
            }
        }
        0
    }
}

fn builds(w: &World) -> u32 {
    w.built_detail + w.built_far
}

// Streams until there is nothing left to build or to plan round the eyes, with the index checked at every turn. False if it broke.
fn settle(w: &mut World, tally: &mut Tally) -> bool {
    let mut good = true;
    let mut rounds = 0;
    loop {
        rounds += 1;
        give_up_after(rounds);
        let built = w.stream_many(NEAR, 1000);
        tally.look(w);
        good = good && w.places_agree();
        let was = progress(w);
        w.prefetch_house_many(100000);
        if built == 0 && progress(w) == was {
            break;
        }
    }
    good
}

fn chunk_of(v: f64) -> i32 {
    (v / 1000.0).floor() as i32
}

// The towns' middles, as chunks.
fn towns(w: &World) -> Vec<[i32; 2]> {
    let list = towns_of(&w.seed);
    let mut out = Vec::new();
    for i in 0..list.len() {
        out.push([chunk_of((list[i].cx as f64) * OMT_F), chunk_of((list[i].cy as f64) * OMT_F)]);
    }
    out
}

struct Seen {
    open: u32,
    doors: u32,
    obs: u32,
}

fn look_round(w: &World, seen: &mut Seen) {
    for i in 0..w.slots.len() {
        if w.slots[i].live {
            seen.obs += w.slots[i].obs.len() as u32;
            seen.open += w.slots[i].open.len() as u32;
            for k in 0..w.slots[i].open.len() {
                seen.doors += w.slots[i].open[k].doors.len() as u32;
            }
        }
    }
}

fn no_pictures(w: &World) -> bool {
    for i in 0..w.slots.len() {
        let c = &w.slots[i];
        if c.live && (c.land.positions.capacity() + c.land.indices.capacity() + c.water.positions.capacity() + c.grove.trees.capacity() + c.grove.under.capacity() + c.gcol.capacity() + c.lamps.capacity()) > 0 {
            return false;
        }
    }
    true
}

// One eye on a path of 42 chunks through a town, without turning back.
fn one_eye(c: &mut Check, m: &mut World, r: &mut World, town: [i32; 2], pictures: bool) {
    fresh(m, "");
    fresh(r, "");
    m.pictures = pictures;
    let mut at = [town[0] - 16, town[1] - 5];
    let mut tally = Tally::new();
    let mut bad = 0;
    let mut index = true;
    let mut empty = true;
    let mut seen = Seen { open: 0, doors: 0, obs: 0 };
    for step in 0..43 {
        if step > 0 {
            if step % 4 == 0 {
                at[1] += 1;
            } else {
                at[0] += 1;
            }
        }
        m.set_eyes(&[at]);
        index = settle(m, &mut tally) && index;
        settle_ring(r, at[0], at[1]);
        bad += differences(m, r, at[0], at[1]);
        look_round(m, &mut seen);
        if !pictures {
            empty = empty && no_pictures(m);
        }
    }
    let what = if pictures { "pictures on" } else { "pictures off" };
    c.line(bad == 0, &format!("one eye, {}: a path of 42 chunks, the same walls, doors, heights and water round it as in a ring world ({} differ)", what, bad));
    c.line(index, &format!("one eye, {}: the index stays in step with the slots", what));
    c.line(seen.open > 0 && seen.doors > 0 && seen.obs > 0, &format!("one eye, {}: the path has open houses, doors and obstacles", what));
    if !pictures {
        c.line(empty, "pictures off: no chunk keeps a mesh, a tree, a colour or a lamp");
    }
}

// The places the island has one of (worldgen::places): the tower's hall, the park, and out on every quay, with their floors over the water.
fn landmarks(c: &mut Check, m: &mut World, r: &mut World) {
    fresh(m, "");
    fresh(r, "");
    m.pictures = false;
    let (mut spots, mut floors): (Vec<(f64, f64)>, usize) = (Vec::new(), 0);
    if let Some(net) = m.cache.laid(&m.seed) {
        for l in net.places.lots() {
            spots.push((l.x, l.y));
        }
        for d in net.places.decks() {
            spots.push((d[0], d[1]));
            floors += 1;
        }
        if let Some(k) = &net.places.park {
            spots.push(k.at.at(0.0, 0.0));
        }
    }
    let mut chunks: Vec<[i32; 2]> = Vec::new();
    for p in spots.iter() {
        let at = [(p.0 / 1000.0).floor() as i32, (p.1 / 1000.0).floor() as i32];
        if !chunks.contains(&at) {
            chunks.push(at);
        }
    }
    let mut tally = Tally::new();
    let mut bad = 0;
    let mut index = true;
    let mut over = 0;
    for at in chunks.iter() {
        m.set_eyes(&[*at]);
        index = settle(m, &mut tally) && index;
        settle_ring(r, at[0], at[1]);
        bad += differences(m, r, at[0], at[1]);
        if let Some(i) = m.get(at[0], at[1]) {
            over += m.slots[i].lift.iter().any(|v| *v > 0) as u32;
        }
    }
    c.line(chunks.len() > 8 && floors > 3 && over > 3 && bad == 0 && index, &format!("the landmarks, {} chunks with {} floors: the same as in a ring world ({} differ)", chunks.len(), floors, bad));
}

// Two eyes `gap` apart: standing, then both walking 10 chunks.
fn two_eyes(c: &mut Check, m: &mut World, s: &mut World, t: &mut World, r: &mut World, a: [i32; 2], b: [i32; 2], name: &str) {
    fresh(m, "");
    fresh(s, "");
    fresh(t, "");
    fresh(r, "");
    let mut tm = Tally::new();
    let mut ts = Tally::new();
    let mut tt = Tally::new();
    let (m0, s0, t0) = (builds(m), builds(s), builds(t));
    m.set_eyes(&[a, b]);
    let mut index = settle(m, &mut tm);
    let was = builds(m);
    let mut later = 0;
    for _tick in 0..200 {
        m.prefetch_house_many(1);
        later += m.stream_many(NEAR, 8);
    }
    index = index && m.places_agree();
    c.line(later == 0 && builds(m) == was, &format!("{}: standing, nothing is built in 200 ticks after the first settling", name));
    settle_ring(r, a[0], a[1]);
    let mut bad = differences(m, r, a[0], a[1]);
    settle_ring(r, b[0], b[1]);
    bad += differences(m, r, b[0], b[1]);
    for step in 0..11 {
        let pa = [a[0], a[1] + step];
        let pb = [b[0] + step / 3, b[1] + step];
        m.set_eyes(&[pa, pb]);
        index = settle(m, &mut tm) && index;
        s.set_eyes(&[pa]);
        index = settle(s, &mut ts) && index;
        t.set_eyes(&[pb]);
        index = settle(t, &mut tt) && index;
        bad += differences(m, s, pa[0], pa[1]) + differences(m, t, pb[0], pb[1]);
    }
    let mut more = 0;
    for k in 0..tm.list.len() {
        let e = tm.list[k];
        if e.3 > ts.at(e.0, e.1) + tt.at(e.0, e.1) {
            more += 1;
        }
    }
    let (all, sum) = (builds(m) - m0, (builds(s) - s0) + (builds(t) - t0));
    c.line(more == 0 && all <= sum, &format!("{}: walking, no chunk is built more often than when each walks alone ({} of {} are; {} builds, alone {})", name, more, tm.list.len(), all, sum));
    c.line(bad == 0, &format!("{}: round each the same as in a world of one eye ({} chunks differ)", name, bad));
    c.line(index, &format!("{}: the index stays in step with the slots", name));
}

// The open house with the most doors within `NEAR` of an eye at `at`: its chunk and its lot.
fn a_house(w: &World, at: [i32; 2]) -> Option<([i32; 2], f64, f64, usize)> {
    let mut best: Option<([i32; 2], f64, f64, usize)> = None;
    for dy in -NEAR..(NEAR + 1) {
        for dx in -NEAR..(NEAR + 1) {
            if let Some(i) = w.get(at[0] + dx, at[1] + dy) {
                for k in 0..w.slots[i].open.len() {
                    let h = &w.slots[i].open[k];
                    let n = h.doors.len();
                    let more = match best {
                        Some(b) => n > b.3,
                        None => n > 0,
                    };
                    if more {
                        best = Some(([at[0] + dx, at[1] + dy], h.spec.lcx, h.spec.lcy, n));
                    }
                }
            }
        }
    }
    best
}

fn door_at(w: &World, at: [i32; 2], x: f64, y: f64, n: usize) -> Option<DoorAt> {
    let i = match w.get(at[0], at[1]) {
        Some(i) => i,
        None => return None,
    };
    for k in 0..w.slots[i].open.len() {
        let s = &w.slots[i].open[k].spec;
        if s.lcx == x && s.lcy == y && n < w.slots[i].open[k].doors.len() {
            return Some(DoorAt { slot: i, house: k, n: n });
        }
    }
    None
}

// (open, hit points) of every door of the house.
fn state(w: &World, at: [i32; 2], x: f64, y: f64) -> Vec<(bool, f64)> {
    let mut out = Vec::new();
    let mut n = 0;
    loop {
        match door_at(w, at, x, y, n) {
            Some(d) => out.push((w.slots[d.slot].open[d.house].doors[d.n].open, w.slots[d.slot].open[d.house].doors[d.n].hp)),
            None => break,
        }
        n += 1;
    }
    out
}

fn doors_stay(c: &mut Check, m: &mut World, town: [i32; 2]) {
    fresh(m, "");
    let mut tally = Tally::new();
    m.set_eyes(&[town]);
    let mut index = settle(m, &mut tally);
    let (p, x, y, n) = match a_house(m, town) {
        Some(h) => h,
        None => return c.line(false, "doors: a house with doors"),
    };
    let full = m.doors.full;
    m.set_eyes(&[p, p]);
    index = settle(m, &mut tally) && index;
    let slot = m.get(p[0], p[1]);
    let made = match slot {
        Some(i) => m.slots[i].made,
        None => 0,
    };
    let mut kept = true;
    let mut as_left = true;
    let mut want = state(m, p, x, y);
    for away in 1..31 {
        m.set_eyes(&[p, [p[0] + away, p[1] + away / 3]]);
        index = settle(m, &mut tally) && index;
        // the doors are worked from inside: one opens or shuts, one takes a blow, one gets broken down
        let k = (away as usize) % n;
        if let Some(d) = door_at(m, p, x, y, k) {
            if away % 7 == 3 {
                m.hit_door(d, full * 2.0);
            } else if away % 3 == 1 {
                m.hit_door(d, full * 0.1);
            } else {
                let open = !m.slots[d.slot].open[d.house].doors[d.n].open;
                m.set_door(d, open);
            }
            want = state(m, p, x, y);
        }
        m.step_doors(0.1);
        index = settle(m, &mut tally) && index;
        kept = kept && m.get(p[0], p[1]) == slot && slot.map_or(false, |i| m.slots[i].made == made && m.slots[i].open.len() > 0);
        as_left = as_left && state(m, p, x, y) == want;
    }
    c.line(kept, "doors: while the other eye leaves, 1 to 30 chunks, the house stays open and its chunk is not built again");
    c.line(as_left && want.len() == n && m.doors.list.len() > 0, &format!("doors: the {} doors stay as they are ({} noted)", n, m.doors.list.len()));
    m.set_eyes(&[[p[0] + 30, p[1] + 10], [p[0] - 25, p[1]]]);
    index = settle(m, &mut tally) && index;
    let gone = m.get(p[0], p[1]).is_none();
    m.set_eyes(&[p, [p[0] - 25, p[1]]]);
    index = settle(m, &mut tally) && index;
    c.line(gone && state(m, p, x, y) == want, "doors: both leave until the chunk is let go, one comes back: the doors are as they were left");
    c.line(index, "doors: the index stays in step with the slots");
}

// A server's tick: a few chunks and one step of a house's plan. The plans have to last from one tick to the next, those round every
// eye at once.
fn ticks(c: &mut Check, m: &mut World, s: &mut World, a: [i32; 2], b: [i32; 2]) {
    fresh(m, "");
    m.set_eyes(&[a, b]);
    let mut quiet = 0;
    let mut n = 0;
    let mut index = true;
    while quiet < 20 && n < 6000 {
        let was = progress(m);
        let built = m.stream_many(NEAR, 2);
        m.prefetch_house_many(1);
        index = index && m.places_agree();
        quiet = if built == 0 && progress(m) == was { quiet + 1 } else { 0 };
        n += 1;
    }
    c.line(quiet == 20 && index, "ticks of 2 chunks and 1 step of a plan: two eyes come to an end, the index in step");
    let mut bad = 0;
    let mut open = [0, 0];
    for (k, e) in [a, b].into_iter().enumerate() {
        fresh(s, "");
        let mut tally = Tally::new();
        s.set_eyes(&[e]);
        settle(s, &mut tally);
        bad += differences(m, s, e[0], e[1]);
        for dy in -INNER_R..(INNER_R + 1) {
            for dx in -INNER_R..(INNER_R + 1) {
                if let Some(i) = m.get(e[0] + dx, e[1] + dy) {
                    open[k] += m.slots[i].open.len();
                }
            }
        }
    }
    c.line(open[0] > 0 && open[1] > 0 && bad == 0, &format!("ticks: {} and {} houses open round the eyes, the same as round one eye alone ({} chunks differ)", open[0], open[1], bad));
}

// The live chunks and the plans are all near an eye.
fn all_near(w: &World, eyes: &Vec<[i32; 2]>) -> (bool, bool) {
    let near = |cx: i32, cy: i32, rad: i32| eyes.iter().any(|e| (cx - e[0]).abs() <= rad && (cy - e[1]).abs() <= rad);
    let chunks = w.slots.iter().all(|s| !s.live || near(s.cx, s.cy, RADIUS + 2));
    let plans = w.plans.iter().all(|p| near(p.cx, p.cy, INNER_KEEP + 1));
    (chunks, plans)
}

// 32 places over the island: its towns, the farthest apart first.
fn scattered(w: &World) -> Vec<[i32; 2]> {
    let list = towns(w);
    let mut out = vec![list[0]];
    while out.len() < 32 {
        let mut best = 0;
        let mut far = -1;
        for i in 0..list.len() {
            let mut near = i32::MAX;
            for k in 0..out.len() {
                let (dx, dy) = (list[i][0] - out[k][0], list[i][1] - out[k][1]);
                near = near.min(dx * dx + dy * dy);
            }
            if near > far {
                far = near;
                best = i;
            }
        }
        out.push(list[best]);
    }
    out
}

fn crowd(c: &mut Check, m: &mut World) {
    fresh(m, "");
    m.pictures = false;
    let mut eyes = scattered(m);
    let square = ((2 * (RADIUS + 2) + 1) * (2 * (RADIUS + 2) + 1)) as usize;
    let bound = 32 * square;
    let mut index = true;
    let (mut live, mut plans) = (0, 0);
    let mut chunks_near = true;
    let mut plans_near = true;
    for step in 0..61 {
        for k in 0..eyes.len() {
            if step > 0 {
                let way = [[1, 0], [0, 1], [-1, 0], [0, -1]][k % 4];
                eyes[k][0] += way[0];
                eyes[k][1] += way[1];
            }
        }
        m.set_eyes(&eyes);
        m.stream_many(if step == 0 { 2 } else { 1 }, 8);
        m.prefetch_house_many(32);
        index = index && m.places_agree();
        live = live.max(m.live as usize);
        plans = plans.max(m.plans.len());
        let near = all_near(m, &eyes);
        chunks_near = chunks_near && near.0;
        plans_near = plans_near && near.1;
    }
    c.line(chunks_near && plans_near, "32 eyes, 60 chunks each: every chunk kept is within radius + 2 of an eye, every plan near one");
    c.line(live <= bound && m.slots.len() <= bound && plans <= 2000, &format!("32 eyes: at most {} chunks live, {} slots, {} plans (bounds {}, {}, 2000)", live, m.slots.len(), plans, bound, bound));
    c.line(index, "32 eyes: the index stays in step with the slots");
    let slots = m.slots.len();
    let mut tally = Tally::new();
    let here = eyes[0];
    for k in 0..eyes.len() {
        eyes[k] = here;
    }
    m.set_eyes(&eyes);
    let index = settle(m, &mut tally);
    let near = all_near(m, &eyes);
    c.line(near.0 && near.1 && m.live as usize <= square && m.slots.len() == slots && index, &format!("32 eyes gathered in one place: only what is near them is left ({} chunks, {} plans)", m.live, m.plans.len()));
}

fn order(c: &mut Check, m: &mut World, u: &mut World, at: [i32; 2]) {
    fresh(m, "");
    fresh(u, "");
    let mut tm = Tally::new();
    let mut tu = Tally::new();
    let mut bad = 0;
    for step in 0..6 {
        let a = [at[0] + step, at[1]];
        let b = [at[0] + 2, at[1] + 4 + step];
        let d = [at[0] - 5, at[1] - step];
        m.set_eyes(&[a, b, d]);
        u.set_eyes(&[d, b, a, b]);
        // (a few at a time: what comes first shows the order)
        for _tick in 0..4 {
            m.stream_many(1, 3);
            u.stream_many(1, 3);
            m.prefetch_house_many(5);
            u.prefetch_house_many(5);
            for k in 0..m.slots.len() {
                if m.slots[k].live {
                    let same = match u.get(m.slots[k].cx, m.slots[k].cy) {
                        Some(j) => inside(m, k) == inside(u, j),
                        None => false,
                    };
                    if !same {
                        bad += 1;
                    }
                }
            }
            if m.live != u.live {
                bad += 1;
            }
        }
        settle(m, &mut tm);
        settle(u, &mut tu);
        for e in [a, b, d] {
            bad += differences(m, u, e[0], e[1]);
        }
    }
    c.line(bad == 0, &format!("the order of the eyes makes no difference ({} chunks differ)", bad));
}

fn stale(w: &World) -> u32 {
    w.slots.iter().filter(|s| s.live && s.stale).count() as u32
}

fn edits_and_doors(c: &mut Check, m: &mut World, r: &mut World, a: [i32; 2], b: [i32; 2]) {
    fresh(m, "");
    let mut tally = Tally::new();
    m.set_eyes(&[a, b]);
    let mut index = settle(m, &mut tally);
    let ha = a_house(m, a);
    let (ha, hb) = match (ha, a_house(m, b)) {
        (Some(x), Some(y)) => (x, y),
        _ => return c.line(false, "edits: a house by each eye"),
    };
    let lines = format!("remove house {} {}\nremove all {} {} within 300\n", ha.1.floor(), ha.2.floor(), hb.1.floor(), hb.2.floor());
    let before = tally.list.len();
    let was: Vec<(i32, i32, u32)> = tally.list.iter().map(|e| (e.0, e.1, e.2)).collect();
    m.change_edits(read_edits(&lines));
    let marked = stale(m);
    let busy = m.rebuilding();
    index = settle(m, &mut tally) && index;
    let mut again = 0;
    for k in 0..was.len() {
        if let Some(i) = m.get(was[k].0, was[k].1) {
            if m.slots[i].made != was[k].2 {
                again += 1;
            }
        }
    }
    c.line(marked > 0 && busy && !m.rebuilding() && stale(m) == 0 && again >= marked && (again as usize) < before, &format!("edits changed while two eyes look: {} chunks stale, {} of {} built again, none stale after", marked, again, before));
    fresh(r, &lines);
    settle_ring(r, a[0], a[1]);
    let mut bad = differences(m, r, a[0], a[1]);
    settle_ring(r, b[0], b[1]);
    bad += differences(m, r, b[0], b[1]);
    c.line(bad == 0, &format!("edits: round each eye the same as in a ring world that had them from the start ({} differ)", bad));

    // reset_doors: an open front door of a house that has lost its rooms is built shut again
    fresh(m, "");
    let mut tally = Tally::new();
    m.set_eyes(&[a, b]);
    index = settle(m, &mut tally) && index;
    let (p, x, y, n) = match a_house(m, a) {
        Some(h) => h,
        None => return c.line(false, "reset: a house with doors"),
    };
    for k in 0..n {
        if let Some(d) = door_at(m, p, x, y, k) {
            m.set_door(d, true);
        }
    }
    m.set_eyes(&[[p[0] + 4, p[1] + 4], b]);
    index = settle(m, &mut tally) && index;
    let ajar = m.get(p[0], p[1]).map_or(0, |i| m.slots[i].ajar);
    let live = m.live;
    m.reset_doors();
    index = index && m.places_agree();
    let dropped = live - m.live;
    c.line(ajar > 0 && dropped > 0 && m.get(p[0], p[1]).is_none() && m.doors.list.is_empty(), &format!("reset_doors with two eyes: the chunks that show an open door are dropped ({})", dropped));
    index = settle(m, &mut tally) && index;
    c.line(m.get(p[0], p[1]).map_or(false, |i| m.slots[i].ajar == 0), "reset_doors: they are built again, the doors shut");
    m.set_rich(true);
    index = index && m.places_agree() && m.live == 0;
    index = settle(m, &mut tally) && index;
    c.line(index && m.live > 0, "edits and doors: the index stays in step with the slots, also when every chunk is dropped");
}

// (town grids and regions, lake shapes) made since the world's caches were new
fn made(w: &World) -> (u32, u32) {
    (w.cache.towns.made, w.cache.lakes.made)
}

// Without the roads and rivers, which are laid once for the whole island: the towns' streets and the lakes come from the generator's
// caches as the chunks want them.
fn unlaid(w: &mut World) {
    fresh(w, "");
    w.set_roads(false);
    w.set_rivers(false);
}

// Two distant eyes by turns, against a ring world for each, which has the generator's caches as one camera does.
fn caches(c: &mut Check, m: &mut World, r: &mut World, a: [i32; 2], gap: i32) {
    let b = [a[0] - gap, a[1]];
    let mut alone = (0, 0);
    for from in [a, b] {
        unlaid(r);
        let was = made(r);
        for step in 0..12 {
            r.stream(from[0], from[1] + step, NEAR, 1000);
        }
        alone = (alone.0 + made(r).0 - was.0, alone.1 + made(r).1 - was.1);
    }
    unlaid(m);
    let was = made(m);
    let mut index = true;
    for step in 0..12 {
        let pa = [a[0], a[1] + step];
        let pb = [b[0], b[1] + step];
        // one eye's chunks, then the other's
        m.set_eyes(&[pa, [pb[0], pb[1] - 1]]);
        m.stream_many(NEAR, 1000);
        m.set_eyes(&[pa, pb]);
        m.stream_many(NEAR, 1000);
        index = index && m.places_agree();
    }
    let both = (made(m).0 - was.0, made(m).1 - was.1);
    let used = alone.0 > 0 && alone.1 > 0;
    c.line(index && used && both.0 <= alone.0 && both.1 <= alone.1, &format!("eyes {} chunks apart, walking by turns: the generator makes {} town grids and {} lake shapes, each alone {} and {} in all", gap, both.0, both.1, alone.0, alone.1));
    // every chunk gone and built again, the caches as they are: what one eye wanted has not pushed out what the other did
    let was = made(m);
    m.set_edits(Edits::none());
    for step in 0..12 {
        m.set_eyes(&[[a[0], a[1] + step], [b[0], b[1] + step]]);
        m.stream_many(NEAR, 1000);
    }
    let again = (made(m).0 - was.0, made(m).1 - was.1);
    c.line(again == (0, 0), &format!("eyes {} chunks apart: built a second time, the generator makes {} town grids and {} lake shapes", gap, again.0, again.1));
}

fn run() -> u32 {
    let mut c = Check { failures: 0 };
    let mut m = many();
    let mut r = ring();
    let mut s = many();
    let mut t = many();
    let list = towns(&m);
    let spawn = list[0];
    let (mut west, mut east) = (spawn, spawn);
    for i in 0..list.len() {
        if list[i][0] < west[0] {
            west = list[i];
        }
        if list[i][0] > east[0] {
            east = list[i];
        }
    }
    println!("-- {} towns on the island, its ends {} chunks apart", list.len(), east[0] - west[0]);
    one_eye(&mut c, &mut m, &mut r, spawn, true);
    one_eye(&mut c, &mut m, &mut r, spawn, false);
    landmarks(&mut c, &mut m, &mut r);
    for gap in [3, INNER_KEEP + 1, INNER_KEEP + 2, 2 * RADIUS + 1, 32, 256] {
        two_eyes(&mut c, &mut m, &mut s, &mut t, &mut r, spawn, [spawn[0] - gap, spawn[1]], &format!("two eyes {} chunks apart", gap));
    }
    two_eyes(&mut c, &mut m, &mut s, &mut t, &mut r, west, east, "two eyes at the island's ends");
    ticks(&mut c, &mut m, &mut s, spawn, west);
    doors_stay(&mut c, &mut m, spawn);
    crowd(&mut c, &mut m);
    order(&mut c, &mut m, &mut s, spawn);
    edits_and_doors(&mut c, &mut m, &mut r, spawn, west);
    caches(&mut c, &mut m, &mut r, spawn, 154);
    caches(&mut c, &mut m, &mut r, spawn, 256);
    c.failures
}

// ---------------------------------------------------------------- numbers, for a person

fn walk_ms(w: &mut World, from: &Vec<[i32; 2]>) -> f64 {
    fresh(w, "");
    w.pictures = false;
    let mut eyes = from.clone();
    w.set_eyes(&eyes);
    let mut tally = Tally::new();
    settle(w, &mut tally);
    let built = builds(w);
    let start = std::time::Instant::now();
    for _step in 0..20 {
        for k in 0..eyes.len() {
            eyes[k][1] += 1;
        }
        w.set_eyes(&eyes);
        w.stream_many(NEAR, 1000);
        w.prefetch_house_many(20);
    }
    let took = start.elapsed().as_secs_f64() * 1000.0;
    took / ((builds(w) - built) as f64)
}

fn times() {
    let mut w = many();
    let places = scattered(&w);
    for _turn in 0..2 {
        let other = [places[0][0] - 256, places[0][1]];
        let one = walk_ms(&mut w, &vec![places[0]]);
        let second = walk_ms(&mut w, &vec![other]);
        let two = walk_ms(&mut w, &vec![places[0], other]);
        eprintln!("a chunk built: {:.2} ms with one eye walking, {:.2} ms with the other alone, {:.2} ms with both (256 chunks apart)", one, second, two);
    }
    fresh(&mut w, "");
    w.pictures = false;
    w.set_eyes(&places);
    let mut tally = Tally::new();
    settle(&mut w, &mut tally);
    let start = std::time::Instant::now();
    let mut built = 0;
    for _tick in 0..1000 {
        built += w.stream_many(NEAR, 8);
    }
    let tick = start.elapsed().as_secs_f64();
    let start = std::time::Instant::now();
    for _tick in 0..1000 {
        w.prefetch_house_many(1);
    }
    let plan = start.elapsed().as_secs_f64();
    eprintln!("32 eyes, {} chunks, nothing to build ({} built): stream_many {:.3} ms a tick, prefetch_house_many {:.3} ms", w.live, built, tick, plan);
}

fn horde(n: usize) {
    let mut w = many();
    w.pictures = false;
    let places = scattered(&w);
    let eyes: Vec<[i32; 2]> = places[0..n.min(places.len())].to_vec();
    w.set_eyes(&eyes);
    let mut tally = Tally::new();
    settle(&mut w, &mut tally);
    let ms = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1000.0;
    let home = walker::home(&w);
    let mut herd = Herd::new();
    let (mut born, mut all, mut most) = (Vec::new(), 0, 0.0f64);
    let start = std::time::Instant::now();
    for e in eyes.iter() {
        for dy in -3..4 {
            for dx in -3..4 {
                let t = std::time::Instant::now();
                if let Some(list) = residents(&w, e[0] + dx, e[1] + dy, &home, 77, true) {
                    born.push((*e, list));
                }
                most = most.max(ms(t));
                all += 1;
            }
        }
    }
    eprintln!("planned: {:.3} ms a chunk, {:.2} at worst, {} chunks", ms(start) / all as f64, most, all);
    let mut bodies = Vec::new();
    let mut feet = Vec::new();
    let (mut lived, mut waits) = (0, 0);
    let start = std::time::Instant::now();
    for (e, list) in born.iter_mut() {
        for r in list.iter_mut() {
            lived += 1;
            match herd.comes(&w, r) {
                Some(b) => {
                    bodies.push(b);
                    let mut f = Feet::nowhere();
                    let (x, y) = ((e[0] as f64) * 1000.0 + 500.0, (e[1] as f64) * 1000.0 + 500.0);
                    f.x = x.to_bits();
                    f.y = y.to_bits();
                    f.z = w.footing(x, y).to_bits();
                    feet.push(f);
                }
                None => waits += 1,
            }
        }
    }
    eprintln!("{} residents, {} in the world, {} wait for their rooms: {:.4} ms each", lived, bodies.len(), waits, ms(start) / lived.max(1) as f64);
    let count = bodies.len().max(1) as f64;
    for (name, round, far, near) in [("stroll", false, 153u16, 0u16), ("after somebody 60 m off, round houses", true, 836, 8192)] {
        let (mut sum, mut worst) = (0.0, 0.0f64);
        for step in 0..150u32 {
            let t = std::time::Instant::now();
            herd.begin();
            for b in bodies.iter() {
                herd.put(b, round);
            }
            for i in 0..bodies.len() {
                let p = bodies[i].place();
                let a = ((bodies[i].id % 64) as f64) + ((step / 90) as f64);
                let q = if round { feet[i].place() } else { [p.0 + 400.0 * a.cos(), p.1 + 400.0 * a.sin(), p.2] };
                let w0 = Wish { x: walker::grid(q[0]), y: walker::grid(q[1]), z: walker::grid(q[2]), far: far, near: near, round: round, fans: round, aside: 0 };
                herd.go(&w, i, &mut bodies[i], &w0);
            }
            sum += ms(t);
            worst = worst.max(ms(t));
        }
        eprintln!("{}: {:.4} ms each, a step of all {:.2} ms, {:.2} at worst", name, sum / 150.0 / count, sum / 150.0, worst);
    }
    // a figure 12 m off, all round
    let start = std::time::Instant::now();
    let mut seen = 0;
    for k in 0..20 {
        for b in bodies.iter() {
            let p = b.place();
            let mut f = Feet::nowhere();
            let a = (k as f64) * 0.314;
            f.x = (p.0 + 400.0 * a.cos()).to_bits();
            f.y = (p.1 + 400.0 * a.sin()).to_bits();
            f.z = p.2.to_bits();
            seen += herd.is_seen(&w, &f, b) as u32;
        }
    }
    eprintln!("a line of sight over 12 m: {:.4} ms, {} of {} free", ms(start) / 20.0 / count, seen, 20 * bodies.len());
    let start = std::time::Instant::now();
    for i in 0..bodies.len() {
        herd.is_seen(&w, &feet[i], &bodies[i]);
    }
    eprintln!("a line of sight to the middle of the place: {:.4} ms", ms(start) / count);
}

fn mem(n: usize) {
    let mut w = many();
    w.pictures = false;
    let places = scattered(&w);
    let mut eyes = Vec::new();
    for k in 0..n.min(places.len()) {
        eyes.push(places[k]);
    }
    w.set_eyes(&eyes);
    let mut tally = Tally::new();
    if n > 0 {
        settle(&mut w, &mut tally);
    }
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or(String::new());
    for line in status.lines() {
        if line.starts_with("VmRSS") {
            eprintln!("{} eyes, {} chunks: {}", n, w.live, line);
        }
    }
}

// ---------------------------------------------------------------- who lives where

struct Place {
    houses: usize,
    lived: usize,
    chunks: usize,
}

// The chunks round (x, y) as far as `reach`, with what is outside a settlement left out if `town`: their houses and those who live there.
fn count_round(w: &mut World, x: f64, y: f64, reach: f64, town: bool) -> [Place; 3] {
    let r = (reach / 1000.0).ceil() as i32;
    let (ox, oy) = (chunk_of(x), chunk_of(y));
    let mut eyes = Vec::new();
    let mut dy = -r;
    while dy <= r + 3 {
        let mut dx = -r;
        while dx <= r + 3 {
            eyes.push([ox + dx, oy + dy]);
            dx += 3;
        }
        dy += 3;
    }
    w.set_eyes(&eyes);
    while w.stream_many(NEAR, 1000) > 0 {}
    let home = Feet::nowhere();
    let mut out = [Place { houses: 0, lived: 0, chunks: 0 }, Place { houses: 0, lived: 0, chunks: 0 }, Place { houses: 0, lived: 0, chunks: 0 }];
    let mut near = Vec::new();
    for cy in oy - r..oy + r + 1 {
        for cx in ox - r..ox + r + 1 {
            let (mx, my) = (cx as f64 * 1000.0 + 500.0, cy as f64 * 1000.0 + 500.0);
            if !worldgen::island::on_land(&w.seed, mx, my, 0.0) {
                continue;
            }
            towns_near(&w.seed, mx - 500.0, my - 500.0, mx + 500.0, my + 500.0, &mut near);
            let inside = in_town(&near, w.organic, mx, my, 0.0);
            if town && (!inside || (mx - x) * (mx - x) + (my - y) * (my - y) > reach * reach) {
                continue;
            }
            let list = match residents(w, cx, cy, &home, 77, true) {
                Some(l) => l,
                None => continue,
            };
            let (own, round) = (houses_of(w, cx, cy, 0), houses_of(w, cx, cy, 1));
            let k = if inside { 0 } else if round > 0 { 1 } else { 2 };
            out[k].chunks += 1;
            out[k].houses += own;
            out[k].lived += list.len();
        }
    }
    out
}

fn houses_of(w: &World, cx: i32, cy: i32, r: i32) -> usize {
    let mut n = 0;
    for y in cy - r..cy + r + 1 {
        for x in cx - r..cx + r + 1 {
            if let Some(i) = w.get(x, y) {
                n += w.slots[i].obs.iter().filter(|o| o.house && o.own_cx == x && o.own_cy == y && !worldlib::sites::of_sites(o.civic) && !worldlib::barn::is(o.civic)).count();
            }
        }
    }
    n
}

// manycheck census towns: those who live in settlements of every size.
fn census_towns() {
    let mut w = many();
    w.pictures = false;
    let list = towns_of(&w.seed);
    println!("class size   settlements  houses  residents  a chunk");
    for (class, name) in [(HAMLET, "hamlet"), (VILLAGE, "village"), (TOWN, "town")] {
        for size in 2..10 {
            let (mut n, mut houses, mut lived, mut chunks) = (0, 0, 0, 0);
            for t in list.iter().filter(|t| t.class == class && t.size == size).take(5) {
                let p = count_round(&mut w, t.cx as f64 * OMT_F, t.cy as f64 * OMT_F, t.r + 500.0, true);
                n += 1;
                houses += p[0].houses;
                lived += p[0].lived;
                chunks += p[0].chunks;
            }
            if n > 0 {
                println!("{:8} {}  {:4}  {:6.1}  {:6.1}  {:6.2}", name, size, n, houses as f64 / n as f64, lived as f64 / n as f64, lived as f64 / chunks.max(1) as f64);
            }
        }
    }
}

// manycheck census country: 150 places spread evenly over the island.
fn census_country() {
    let mut w = many();
    w.pictures = false;
    let mut all = [(0, 0, 0); 3];
    let far = w.seed.island as f64;
    for k in 0..150u32 {
        // spread evenly over the island's disc
        let (a, r) = (k as f64 * 2.399963, far * ((k as f64 + 0.5) / 150.0).sqrt());
        let p = count_round(&mut w, r * a.cos(), r * a.sin(), 3000.0, false);
        for i in 0..3 {
            all[i].0 += p[i].chunks;
            all[i].1 += p[i].houses;
            all[i].2 += p[i].lived;
        }
    }
    for (i, name) in ["in settlements", "by a lone house", "in the wild"].iter().enumerate() {
        let (c, h, l) = all[i];
        println!("{:16} {:5} chunks of 30 m, {:4} houses, {:4} residents: {:.3} a chunk, {:.0} a square kilometre", name, c, h, l, l as f64 / c.max(1) as f64, l as f64 / c.max(1) as f64 / 0.0009);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "times" {
        times();
        return;
    }
    if args.len() > 2 && args[1] == "census" {
        if args[2] == "towns" { census_towns() } else { census_country() }
        return;
    }
    if args.len() > 2 && args[1] == "horde" {
        horde(args[2].parse::<usize>().unwrap_or(16));
        return;
    }
    if args.len() > 2 && args[1] == "mem" {
        mem(args[2].parse::<usize>().unwrap_or(1));
        return;
    }
    let failures = run();
    if failures == 0 {
        println!("ALL PASS");
    } else {
        println!("{} FAILED", failures);
        std::process::exit(1);
    }
}
