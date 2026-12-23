// Furniture removed by an edit file (docs/design/edits.md, "Furniture"): the parser; in a house of each sort, every kind taken from
// what is drawn and from what stops a walker, and nothing else with it; the lamp with its stand; `remove furniture`; what outdoor
// lines and furniture lines leave of each other; the world that the game streams; and the listing of rooms read back.

use fang::batch::Batch;
use worldgen::colour::Look;
use worldgen::edits::{self, chunk_of, Edits, ALL_FURNITURE, FURNITURE};
use worldgen::furnish::{Piece, NIGHTSTAND, OF_SEED, REMOVED, TABLE_LAMP};
use worldgen::terrain::Ctx;
use worldlib::chunk;
use worldlib::doors::Doors;
use worldlib::editfile;
use worldlib::gfx::Pal;
use worldlib::housewalk::{self, footprint_away, names_piece, piece_at, HouseWalk, PlanSlot};
use worldlib::sites;
use worldlib::town::{self, house_centre, HouseSpec};
use worldlib::world::World;

use crate::indoor::{self, tenth};
use crate::same;
use crate::Tally;

fn read(lines: &str, organic: bool) -> Edits {
    let text = format!("world dead-signal {}\n{}", if organic { "organic" } else { "grid" }, lines);
    match editfile::parse(&text) {
        Ok(e) => e,
        Err(errors) => {
            println!("FAIL the check's own edits: {}", errors[0]);
            std::process::exit(1);
        }
    }
}

fn refused(t: &mut Tally, line: &str, says: &str) {
    let (ok, got) = match editfile::parse(&format!("world dead-signal grid\n{}\n", line)) {
        Ok(_) => (false, String::from("accepted")),
        Err(list) => (list.len() == 1 && list[0].starts_with("line 2: ") && list[0].contains(says), list.join(" / ")),
    };
    t.check(ok, &format!("refused: {}", got));
}

fn parser(t: &mut Tally) {
    let e = read("remove sofa 1482 -655\nremove table-lamp 1.5 2 floor 2 within 3\nremove dining-table 1 2 within 0\nremove furniture 1 2\nremove furniture 1 2 floor 10\nremove table 1 2\n", false);
    let g = &e.pieces_gone;
    let ok = g.len() == 5 && e.removals.len() == 1 && e.removals[0].kind == edits::TABLE
        && FURNITURE[g[0].kind as usize] == "sofa" && g[0].floor == 1 && g[0].r == 12.0 && g[0].x == 1482.0 && g[0].line == 2
        && g[1].kind == TABLE_LAMP && g[1].floor == 2 && g[1].r == 3.0 && g[1].x == 1.5
        && FURNITURE[g[2].kind as usize] == "dining-table" && g[2].r == 0.0
        && g[3].kind == ALL_FURNITURE && g[3].floor == 0 && g[4].kind == ALL_FURNITURE && g[4].floor == 10;
    t.check(ok, "furniture lines: kinds, floor 1 where none is said, every floor for `remove furniture`, the radius 12, a list of their own");
    refused(t, "remove furniture 1 2 within 3", "expected 'floor N' or the end of the line, found 'within'");
    refused(t, "remove furniture 1 2 floor 1 x", "expected the end of the line, found 'x'");
    refused(t, "remove sofa 1 2 floor 0", "expected a floor from 1 to 10, found '0'");
    refused(t, "remove sofa 1 2 floor 11", "expected a floor from 1 to 10, found '11'");
    refused(t, "remove sofa 1 2 floor", "expected a floor from 1 to 10, found the end of the line");
    refused(t, "remove sofa 1 2 near 3", "expected 'floor N', 'within R' or the end of the line, found 'near'");
    refused(t, "remove sofa 1 2 within 3 floor 2", "expected the end of the line, found 'floor'");
    refused(t, "remove sofa 1 2 floor 2 floor 2", "expected 'within R' or the end of the line, found 'floor'");
    refused(t, "remove sofa 1 2 within 3000", "expected R from 0 to 2000");
    refused(t, "remove sofa one 2", "expected a number for X");
    refused(t, "remove tree 1 2 floor 2", "expected 'within R' or the end of the line, found 'floor'");
    refused(t, "remove couch 1 2", "indoors: furniture, or a piece such as sofa or table-lamp), found 'couch'");
    refused(t, "place sofa 1 2", "expected a thing after 'place'");
    let mut many = String::from("world dead-signal grid\n");
    for _i in 0..edits::MAX_EDITS {
        many.push_str("remove sofa 1 2\n");
    }
    many.push_str("remove tree 1 2\n");
    let full = match editfile::parse(&many) {
        Ok(_) => false,
        Err(list) => list.len() == 1 && list[0].contains("at most 4000"),
    };
    t.check(full, "furniture lines count among the 4000");
}

// A house to try lines on: its spec, its world's ground under it, its plan with all the furniture.
struct Home {
    w: World,
    s: HouseSpec,
    cx: i32, // the chunk that lists the house: an organic one goes by its owner's place
    cy: i32,
    slot: PlanSlot,
    seed_pieces: Vec<Piece>,
    walk: HouseWalk, // with no furniture
    pal: Pal,
    what: &'static str,
}

// What is drawn of a house's furniture and what of it stops a walker: corners, colours and materials; the boxes.
fn shown(h: &mut Home, pieces: &Vec<Piece>) -> (Vec<u64>, Vec<u64>) {
    h.walk.pieces.clear();
    h.walk.add_pieces(pieces);
    let mut b = Batch::new();
    town::draw_pieces(&mut b, &h.pal, &h.walk, pieces, 0.0, 0.0);
    let mut drawn = Vec::new();
    for i in 0..b.indices.len() {
        let p = b.positions[b.indices[i] as usize];
        drawn.push(((p.x.to_bits() as u64) << 32) | (p.y.to_bits() as u64));
        drawn.push(p.z.to_bits() as u64);
    }
    for i in 0..b.colors.len() {
        let c = b.colors[i];
        drawn.push(((b.mats[i] as u64) << 24) | ((c.r as u64) << 16) | ((c.g as u64) << 8) | (c.b as u64));
    }
    let mut stops = Vec::new();
    for q in h.walk.pieces.iter() {
        let v = [q.a0, q.a1, q.f0, q.f1, q.z0, q.z1];
        for i in 0..v.len() {
            stops.push(v[i].to_bits());
        }
    }
    (drawn, stops)
}

// Is what the line leaves of the house exactly what is left of the seed's list without `gone` (by the number in it), drawn and
// stood against?
fn leaves(h: &mut Home, line: &str, gone: &Vec<bool>) -> bool {
    let e = read(line, false);
    h.slot.apply(&e, 1);
    let edited = h.slot.pieces.clone();
    let got = shown(h, &edited);
    let mut left = Vec::new();
    for i in 0..h.seed_pieces.len() {
        if !gone[i] {
            left.push(h.seed_pieces[i]);
        }
    }
    let want = shown(h, &left);
    // (and every piece keeps its place in the list)
    edited.len() == h.seed_pieces.len() && got == want
}

// The check's own answer to what goes with a kind on a floor near a point of the house's frame: those, and the lamps on stands that go.
fn named(h: &Home, kind: u8, floor: usize, x: f64, y: f64, r: f64) -> Vec<bool> {
    let mut gone = vec![false; h.seed_pieces.len()];
    for i in 0..h.seed_pieces.len() {
        let p = h.seed_pieces[i];
        gone[i] = p.kind == kind && p.floor == floor && (p.x - x) * (p.x - x) + (p.y - y) * (p.y - y) <= r * r;
    }
    for i in 0..h.seed_pieces.len() {
        let p = h.seed_pieces[i];
        for k in 0..h.seed_pieces.len() {
            let q = h.seed_pieces[k];
            // (the generator puts a lamp on the middle of its stand)
            if p.kind == TABLE_LAMP && q.kind == NIGHTSTAND && gone[k] && q.floor == p.floor && q.x == p.x && q.y == p.y {
                gone[i] = true;
            }
        }
    }
    gone
}

fn kinds(t: &mut Tally, h: &mut Home) {
    let (mx, my) = house_centre(&h.s);
    let all = h.seed_pieces.clone();
    let untouched = shown(h, &all);
    let (mut tried, mut wrong, mut lamps) = (0, 0, 0);
    let mut bad = String::new();
    for floor in 0..(h.s.storeys as usize) {
        for kind in 0..ALL_FURNITURE {
            let mut first = None;
            for i in 0..all.len() {
                if all[i].kind == kind && all[i].floor == floor && first.is_none() {
                    first = Some(all[i]);
                }
            }
            let p = match first {
                Some(p) => p,
                None => continue,
            };
            // all of the kind on the floor, and then the one, by its listed place
            let every = named(h, kind, floor, p.x, p.y, 1.0e9);
            let line = format!("remove {} {} {} floor {} within 2000\n", FURNITURE[kind as usize], tenth(mx), tenth(my), floor + 1);
            let (x, y) = piece_at(&h.s, &p);
            let one = named(h, kind, floor, p.x, p.y, 12.0);
            let short = format!("remove {} {} {} floor {}\n", FURNITURE[kind as usize], tenth(x), tenth(y), floor + 1);
            let ok = leaves(h, &line, &every) && leaves(h, &short, &one);
            // something does go, from the picture and, for what blocks, from the walker
            h.slot.apply(&read(&line, false), 1);
            let edited = h.slot.pieces.clone();
            let after = shown(h, &edited);
            let ok = ok && after.0.len() < untouched.0.len() && (!p.blocks || after.1.len() < untouched.1.len());
            tried += 1;
            if !ok {
                wrong += 1;
                bad.push_str(&format!(" {}/{}", FURNITURE[kind as usize], floor + 1));
            }
            if kind == NIGHTSTAND {
                for i in 0..all.len() {
                    lamps += (every[i] && all[i].kind == TABLE_LAMP) as u32;
                }
            }
        }
    }
    t.check(wrong == 0 && tried >= 4, &format!("{}: {} kinds by floor, all of a kind and one: exactly the named go from what is drawn and what stops a walker{}", h.what, tried, bad));
    if all.iter().any(|p| p.kind == TABLE_LAMP) {
        t.check(lamps > 0, &format!("{}: a lamp goes with its stand", h.what));
    }

    // the house emptied: a floor, then all of it; from the middle of a corner of the footprint as from the middle
    let top = h.s.storeys as usize;
    let mut one = vec![false; all.len()];
    for i in 0..all.len() {
        one[i] = all[i].floor == top - 1;
    }
    let (cx, cy) = housewalk::to_world(&h.s, h.s.shift + h.s.w * 0.45, h.s.front_b - h.s.d * 0.05);
    let by_floor = leaves(h, &format!("remove furniture {} {} floor {}\n", tenth(cx), tenth(cy), top), &one);
    let every = vec![true; all.len()];
    let whole = leaves(h, &format!("remove furniture {} {}\n", tenth(mx), tenth(my)), &every);
    let (ox, oy) = housewalk::to_world(&h.s, h.s.shift + h.s.w * 0.5 + 30.0 + sites::over(&h.s), h.s.front_b - h.s.d * 0.5);
    let none = vec![false; all.len()];
    let outside = leaves(h, &format!("remove furniture {} {}\n", tenth(ox), tenth(oy)), &none);
    t.check(by_floor && whole && outside && top >= 2, &format!("{}: `remove furniture` empties floor {} or all of the house, and nothing from outside it", h.what, top));
    let outdoors = leaves(h, &format!("remove all {} {} within 2000\nremove table {} {} within 2000\n", tenth(mx), tenth(my), tenth(mx), tenth(my)), &none);
    t.check(outdoors, &format!("{}: `remove all` and an outdoor `remove table` take nothing indoors", h.what));

    // the listing read back: a line made of a thing's kind, place and floor names it
    let (mut lines, mut missed, mut doubled) = (0, 0, 0);
    for i in 0..all.len() {
        let said = indoor::thing_line(&h.s, &all[i]);
        let mut at = [String::new(), String::new(), String::new(), String::new()];
        for word in said.split_whitespace() {
            let keys = ["kind=", "x=", "y=", "floor="];
            for k in 0..keys.len() {
                if word.starts_with(keys[k]) {
                    at[k] = String::from(&word[keys[k].len()..]);
                }
            }
        }
        let e = read(&format!("remove {} {} {} floor {} within 1\n", at[0], at[1], at[2], at[3]), false);
        let taken = all.iter().filter(|p| names_piece(&h.s, &e.pieces_gone[0], p)).count();
        lines += 1;
        missed += !names_piece(&h.s, &e.pieces_gone[0], &all[i]) as usize;
        doubled += (taken > 1) as usize;
    }
    h.slot.apply(&Edits::none(), 0);
    t.check(lines > 8 && missed == 0 && doubled == 0 && h.slot.pieces.iter().all(|p| p.state == OF_SEED), &format!("{}: {} listed things, each named by its own line with `within 1` ({} missed, {} with another)", h.what, lines, missed, doubled));
}

// With a table lamp on the first nightstand, as furnish.rs means to set one: it never fits one there (a lamp's bottom touches the
// stand's top, which its test of room counts as overlapping), so the lamp that goes with its stand is put in by hand.
fn home_of(mut w: World, at: (HouseSpec, i32, i32), what: &'static str) -> Option<Home> {
    let (s, cx, cy) = at;
    let mut slot = indoor::furnished(&w, &s)?;
    for i in 0..slot.pieces.len() {
        let p = slot.pieces[i];
        if p.kind == NIGHTSTAND {
            let mut lamp = p;
            lamp.kind = TABLE_LAMP;
            lamp.hx = 5.0;
            lamp.hy = 5.0;
            lamp.base = p.height;
            lamp.height = 15.0;
            lamp.blocks = false;
            slot.pieces.push(lamp);
            break;
        }
    }
    let seed_pieces = slot.pieces.clone();
    let seed = w.seed;
    let ctx = Ctx::new(&seed, &mut w.cache, cx, cy);
    let walk = HouseWalk::new(&ctx, &s, &slot.plan, s.base, true, &Doors::none());
    let mut pal = Pal::new();
    pal.rich = true;
    Some(Home { w: w, s: s, cx: cx, cy: cy, slot: slot, seed_pieces: seed_pieces, walk: walk, pal: pal, what: what })
}

// The first house round the start town with two floors or more, that is public or not, and has a nightstand if it is not.
fn find(organic: bool, public: bool) -> Option<(HouseSpec, i32, i32)> {
    let mut w = indoor::world(0, organic, false, None);
    for ring in 0..13 {
        for dy in -ring..(ring + 1) {
            for dx in -ring..(ring + 1) {
                let (dx, dy): (i32, i32) = (dx, dy);
                if dx.abs() != ring && dy.abs() != ring {
                    continue;
                }
                let seed = w.seed;
                let ctx = Ctx::new(&seed, &mut w.cache, 1 + dx, -2 + dy);
                let mut list = Vec::new();
                town::houses(&ctx, 1 + dx, -2 + dy, 0.0, &mut list);
                for i in 0..list.len() {
                    let s = list[i].0;
                    if s.storeys < 2 || (s.civic != 0) != public || s.civic >= sites::CONTROL {
                        continue;
                    }
                    if let Some(slot) = indoor::furnished(&w, &s) {
                        if public || slot.pieces.iter().any(|p| p.kind == NIGHTSTAND) {
                            return Some((s, 1 + dx, -2 + dy));
                        }
                    }
                }
            }
        }
    }
    None
}

// A house placed at an odd angle, with a nightstand in it.
fn placed() -> Option<((HouseSpec, i32, i32), String)> {
    let mut w = indoor::world(0, false, false, None);
    for k in 0..24 {
        let line = format!("place house large {} {} turn 37 storeys 2\n", -2400 + k * 700, -1500 + (k % 5) * 300);
        w.set_edits(read(&line, false));
        let p = w.edits.places[0];
        let list = indoor::houses(&mut w, p.x, p.y, 0.0);
        for i in 0..list.len() {
            let s = list[i];
            if s.lcx == p.x && s.lcy == p.y {
                if let Some(slot) = indoor::furnished(&w, &s) {
                    if slot.pieces.iter().any(|q| q.kind == NIGHTSTAND) {
                        return Some(((s, chunk_of(p.x), chunk_of(p.y)), line));
                    }
                }
            }
        }
    }
    None
}

fn steps(w: &mut World, cx: i32, cy: i32) {
    let (mut idle, mut rounds) = (0, 0);
    while idle < 3 && rounds < 4000 {
        rounds += 1;
        let made = w.plans_made;
        w.prefetch_house(cx, cy);
        let busy = w.plans_made != made || w.plans.iter().any(|p| !p.ready());
        idle = if busy { 0 } else { idle + 1 };
    }
    w.build_next(cx, cy);
}

// The game's own way, from the file to the chunk: what is streamed with the file is what a chunk built by hand from the seed's
// furniture without the named pieces shows, and survival's walkers meet the same.
fn streamed(t: &mut Tally, h: &mut Home, extra: &str) {
    let (mx, my) = house_centre(&h.s);
    let (cx, cy) = (h.cx, h.cy);
    let organic = h.w.organic;
    let mut kind = 0;
    for p in h.seed_pieces.iter() {
        if p.floor == 0 {
            kind = p.kind;
        }
    }
    let lines = format!("{}remove furniture {} {} floor 2\nremove {} {} {} within 2000\n", extra, tenth(mx), tenth(my), FURNITURE[kind as usize], tenth(mx), tenth(my));
    let e = read(&lines, organic);
    let build = |edits: Edits| -> World {
        let mut w = indoor::world(0, organic, false, Some(edits));
        w.radius = 1;
        w.set_houses(true);
        w.stream(cx, cy, 0, 0);
        steps(&mut w, cx, cy);
        w
    };
    let a = build(e);
    let mut b = build(read(extra, organic));
    let look = Look::new();
    let (mut same_drawn, mut same_stops, mut went) = (false, false, false);
    for k in 0..b.plans.len() {
        if b.plans[k].x != h.s.lcx || b.plans[k].y != h.s.lcy {
            continue;
        }
        let whole = b.plans[k].pieces.clone();
        let mut left = Vec::new();
        for i in 0..whole.len() {
            if !(whole[i].floor == 1 || (whole[i].floor == 0 && whole[i].kind == kind)) {
                left.push(whole[i]);
            }
        }
        went = left.len() < whole.len();
        b.plans[k].pieces = left;
        let seed = b.seed;
        let want = chunk::build_with(&seed, &mut b.cache, &look, &b.pal, cx, cy, true, true, true, &b.plans, &b.doors);
        if let Some(i) = a.get(cx, cy) {
            let got = same::chunk_print(&a.slots[i]);
            let asked = same::chunk_print(&want);
            same_drawn = got.0 == asked.0 && got.1 == asked.1;
            for n in 0..a.slots[i].open.len() {
                let o = &a.slots[i].open[n];
                for m in 0..want.open.len() {
                    let q = &want.open[m];
                    if o.spec.lcx == h.s.lcx && o.spec.lcy == h.s.lcy && q.spec.lcx == h.s.lcx && q.spec.lcy == h.s.lcy {
                        same_stops = o.pieces.len() == q.pieces.len() && (0..o.pieces.len()).all(|j| o.pieces[j].a0 == q.pieces[j].a0 && o.pieces[j].f0 == q.pieces[j].f0 && o.pieces[j].z0 == q.pieces[j].z0);
                    }
                }
            }
        }
    }
    t.check(same_drawn && same_stops && went, &format!("{}: streamed with the file, the chunk and its open house are those without the named pieces", h.what));
}

// A house that is furnished part of the way, as between two frames: a chunk may be built with it as it is, so the lines are on it
// too, and it takes them again when it has more.
fn partly(t: &mut Tally, h: &mut Home, extra: &str) {
    let (mx, my) = house_centre(&h.s);
    let organic = h.w.organic;
    let mut w = indoor::world(0, organic, false, Some(read(extra, organic)));
    let seed = w.seed;
    let mut slot = PlanSlot::new(&seed, &h.s, h.cx, h.cy);
    while !slot.ready() && slot.pieces.is_empty() {
        slot.furnish_next(&seed, &h.s);
    }
    let part = !slot.ready() && !slot.pieces.is_empty();
    w.plans.push(slot);
    w.change_edits(read(&format!("{}remove furniture {} {}\n", extra, tenth(mx), tenth(my)), organic));
    let marked = w.plans.len() == 1 && w.plans[0].pieces.iter().all(|p| p.state == REMOVED) && w.plans[0].stamp == w.edits_stamp;
    let before = w.plans[0].pieces.len();
    while !w.plans[0].ready() && w.plans[0].pieces.len() == before {
        w.plans[0].furnish_next(&seed, &h.s);
    }
    let again = w.plans[0].stamp != w.edits_stamp;
    t.check(part && marked && again, &format!("{}: partly furnished, it has the lines on what there is and takes them again after more", h.what));
}

// A line for a dining table takes no garden table, and the chunk outdoors is as it was.
fn apart(t: &mut Tally, h: &mut Home) {
    let (mx, my) = house_centre(&h.s);
    let (cx, cy) = (h.cx, h.cy);
    let look = Look::new();
    let mut w = indoor::world(0, h.w.organic, false, None);
    let before = same::print(&mut w, &look, cx, cy, true);
    let e = read(&format!("remove dining-table {} {} within 2000\nremove furniture {} {}\n", tenth(mx), tenth(my), tenth(mx), tenth(my)), h.w.organic);
    let taken = e.gone(edits::TABLE, mx, my) || e.near(mx - 10.0, my - 10.0, mx + 10.0, my + 10.0).pieces_gone.len() > 0 || e.is_empty();
    w.set_edits(e);
    let after = same::print(&mut w, &look, cx, cy, true);
    t.check(!taken && same::equal(&before, &after), "furniture lines take nothing outdoors");
}

// A control tower's cab reaches beyond its shaft, and counts as footprint.
fn cab(t: &mut Tally, any: &HouseSpec) {
    let mut s = *any;
    s.civic = sites::CONTROL;
    let out = s.w * 0.5 + 20.0;
    let (x, y) = housewalk::to_world(&s, s.shift + out, s.front_b - s.d * 0.5);
    let house = footprint_away(any, x, y);
    t.check(footprint_away(&s, x, y) == 0.0 && house > 19.0 && house < 21.0, "a control tower's cab counts as its footprint");
}

pub fn run(t: &mut Tally) {
    parser(t);
    let lattice = find(false, false);
    let organic = find(true, false);
    let public = find(false, true);
    let odd = placed();
    let (lattice, organic, public, odd) = match (lattice, organic, public, odd) {
        (Some(a), Some(b), Some(c), Some(d)) => (a, b, c, d),
        _ => {
            t.check(false, "a lattice house, an organic one, a public one and a placed one with furniture");
            return;
        }
    };
    cab(t, &lattice.0);
    let mut homes = Vec::new();
    let mut extras = Vec::new();
    homes.push(home_of(indoor::world(0, false, false, None), lattice, "a lattice town's house"));
    extras.push(String::new());
    homes.push(home_of(indoor::world(0, true, false, None), organic, "an organic town's house"));
    extras.push(String::new());
    homes.push(home_of(indoor::world(0, false, false, Some(read(&odd.1, false))), odd.0, "a placed house at 37 degrees"));
    extras.push(odd.1.clone());
    homes.push(home_of(indoor::world(0, false, false, None), public, "a public building"));
    extras.push(String::new());
    let mut n = 0;
    for h in homes.iter_mut() {
        if let Some(h) = h {
            kinds(t, h);
            streamed(t, h, &extras[n]);
            partly(t, h, &extras[n]);
        } else {
            t.check(false, "a house with rooms");
        }
        n += 1;
    }
    if let Some(h) = &mut homes[0] {
        apart(t, h);
    }
}
