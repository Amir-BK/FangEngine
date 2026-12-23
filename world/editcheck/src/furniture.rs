// Furniture removed and placed by an edit file (docs/design/edits.md, "Furniture"): the parser; in a house of each sort, every kind
// taken from what is drawn and from what stops a walker, and nothing else with it; the lamp with its stand; `remove furniture`; what
// outdoor lines and furniture lines leave of each other; the world that the game streams; and the listing of rooms read back. Then
// `place`: every kind placed; over many houses, the sizes the generator makes, and every piece of the seed put back by a line made of
// its listing; and every warning of the check.

use fang::batch::Batch;
use survival::loot::{self, Rolled};
use worldgen::colour::Look;
use worldgen::edits::{self, chunk_of, Edits, ALL_FURNITURE, FURNITURE};
use worldgen::furnish::{self, floor_geo, Piece, NIGHTSTAND, OF_SEED, PLACED, REMOVED, RUG, TABLE_LAMP};
use worldgen::outposts::NUCLEAR;
use worldgen::terrain::Ctx;
use worldlib::airfield;
use worldlib::chunk;
use worldlib::doors::Doors;
use worldlib::editfile;
use worldlib::gfx::Pal;
use worldlib::housewalk::{self, footprint_away, looks, names_piece, piece_at, HouseWalk, PlanSlot};
use worldlib::sites;
use worldlib::survive_loot::room_things;
use worldlib::town::{self, house_centre, HouseSpec};
use worldlib::world::World;

use crate::indoor::{self, tenth};
use crate::same;
use crate::things;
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
    refused(t, "place couch 1 2", "expected a thing after 'place'");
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

fn placing_parser(t: &mut Tally) {
    let e = read("place sofa 1.5 -2\nplace table-lamp 3 4 up 20 look 4294967295 high 15 deep 10 wide 10 turn 90 floor 3\nplace picture 1 2\nplace mirror 1 2\nplace table 1 2\n", false);
    let g = &e.pieces_placed;
    let ok = g.len() == 4 && e.places.len() == 1 && e.places[0].kind == edits::TABLE && !e.is_empty()
        && FURNITURE[g[0].kind as usize] == "sofa" && g[0].x == 1.5 && g[0].y == -2.0 && g[0].line == 2 && g[0].floor == 1 && g[0].turn == 0.0
        && g[0].wide == 68.0 && g[0].deep == 30.0 && g[0].high == 28.0 && g[0].up == 0.0 && g[0].look.is_none()
        && g[1].up == 20.0 && g[1].look == Some(4294967295) && g[1].floor == 3 && g[1].turn == 90.0 && g[1].wide == 10.0 && g[1].high == 15.0
        && g[2].up == 40.0 && g[2].wide == 28.0 && g[3].up == 34.0;
    t.check(ok, "place lines: every option in any order, the defaults, `place table` stays the garden's");
    refused(t, "place furniture 1 2", "expected one piece a line after 'place', such as sofa or table-lamp, found 'furniture'");
    refused(t, "place sofa one 2", "expected a number for X");
    refused(t, "place sofa 1 2 up 3", "expected floor, turn, wide, deep, high or look or the end of the line for the sofa, found 'up'");
    refused(t, "place sofa 1 2 paint 3", "found 'paint'");
    refused(t, "place rock 1 2 wide 3", "found 'wide'");
    refused(t, "place sofa 1 2 floor 11", "expected a floor from 1 to 10, found '11'");
    refused(t, "place sofa 1 2 wide 68.1", "expected a width from 42 to 68 for the sofa, found '68.1'");
    refused(t, "place sofa 1 2 deep 5", "expected a depth from 26 to 30 for the sofa, found '5'");
    refused(t, "place sofa 1 2 high 50", "expected a height from 25 to 28 for the sofa, found '50'");
    refused(t, "place picture 1 2 up -1", "expected up from 0 to 84, found '-1'");
    refused(t, "place picture 1 2 up 90", "expected up from 0 to 84, found '90'");
    refused(t, "place sofa 1 2 look -1", "expected a look from 0 to 4294967295, found '-1'");
    refused(t, "place sofa 1 2 look 4294967296", "expected a look from 0 to 4294967295");
    refused(t, "place sofa 1 2 turn 0 turn 0", "expected 'turn' once, found it again");
    let mut many = String::from("world dead-signal grid\n");
    for _i in 0..edits::MAX_EDITS {
        many.push_str("place sofa 1 2\n");
    }
    many.push_str("remove tree 1 2\n");
    let full = match editfile::parse(&many) {
        Ok(_) => false,
        Err(list) => list.len() == 1 && list[0].contains("at most 4000"),
    };
    t.check(full, "place lines count among the 4000");
}

// A listed thing as a `place` line: the same words, without the `=`.
fn place_line(s: &HouseSpec, p: &Piece) -> String {
    let said = indoor::thing_line(s, p);
    let (mut kind, mut x, mut y, mut rest) = (String::new(), String::new(), String::new(), String::new());
    for word in said.split_whitespace() {
        if let Some(i) = word.find('=') {
            let (key, value) = (&word[..i], &word[(i + 1)..]);
            if key == "kind" {
                kind = String::from(value);
            } else if key == "x" {
                x = String::from(value);
            } else if key == "y" {
                y = String::from(value);
            } else {
                rest.push_str(&format!(" {} {}", key, value));
            }
        }
    }
    format!("place {} {} {}{}\n", kind, x, y, rest)
}

// The world's point of a point of the house's plan.
fn point(s: &HouseSpec, px: f64, py: f64) -> (f64, f64) {
    housewalk::to_world(s, s.shift - s.w * 0.5 + px, s.front_b - s.d + py)
}

// Every kind placed in one house: the list is the seed's and then the piece, and what is drawn and what stops a walker are the
// seed's and then the piece's own.
fn every_kind(t: &mut Tally, h: &mut Home) {
    let all = h.seed_pieces.clone();
    let before = shown(h, &all);
    let (mx, my) = house_centre(&h.s);
    let mut bad = String::new();
    let mut tried = 0;
    for kind in 0..ALL_FURNITURE {
        let floor = (kind as i32) % h.s.storeys;
        let e = read(&format!("place {} {} {} floor {}\n", FURNITURE[kind as usize], tenth(mx), tenth(my), floor + 1), false);
        h.slot.apply(&e, 1);
        let edited = h.slot.pieces.clone();
        let got = shown(h, &edited);
        let q = edited[edited.len() - 1];
        let alone = vec![q];
        let own = shown(h, &alone);
        let mut want = before.clone();
        for i in 0..own.0.len() {
            want.0.push(own.0[i]);
        }
        for i in 0..own.1.len() {
            want.1.push(own.1[i]);
        }
        for i in 0..own.2.len() {
            want.2.push(own.2[i]);
        }
        let size = [e.pieces_placed[0].wide, e.pieces_placed[0].deep, e.pieces_placed[0].high];
        let ok = edited.len() == all.len() + 1 && edited[..all.len()].iter().all(|p| p.state == OF_SEED) && q.state == PLACED && q.kind == kind
            && q.floor == floor as usize && q.hx.max(q.hy) * 2.0 == size[0].max(size[1]) && q.hx.min(q.hy) * 2.0 == size[0].min(size[1])
            && q.height == size[2] && got == want && own.0.len() > 0 && (own.2.len() > 0) == furnish::blocks(kind);
        tried += 1;
        if !ok {
            bad.push_str(&format!(" {}", FURNITURE[kind as usize]));
        }
    }
    h.slot.apply(&Edits::none(), 0);
    t.check(bad.len() == 0 && tried == 27 && h.slot.pieces.len() == all.len(), &format!("{}: {} kinds placed: what is drawn and what stops a walker are the seed's and the piece's own{}", h.what, tried, bad));
}

// Placed and removed lines on a house furnished part of the way, then the rest of the way: what is there of the seed's is what it
// would be, and every placed piece is there once.
fn placed_partly(t: &mut Tally, h: &mut Home) {
    let (mx, my) = house_centre(&h.s);
    let lines = format!("place plant {} {}\nplace table-lamp {} {}\n", tenth(mx), tenth(my), tenth(mx), tenth(my));
    let e = read(&lines, false);
    let seed = h.w.seed;
    let mut slot = PlanSlot::new(&seed, &h.s, h.cx, h.cy);
    let mut plain = PlanSlot::new(&seed, &h.s, h.cx, h.cy);
    let mut once = true;
    while !slot.ready() {
        slot.furnish_next(&seed, &h.s);
        slot.apply(&e, 1);
        once = once && slot.pieces.iter().filter(|p| p.state == PLACED).count() == 2;
    }
    slot.apply(&e, 2);
    while !plain.ready() {
        plain.furnish_next(&seed, &h.s);
    }
    let n = plain.pieces.len();
    let same = slot.pieces.len() == n + 2 && (0..n).all(|i| {
        let (a, b) = (slot.pieces[i], plain.pieces[i]);
        a.kind == b.kind && a.x == b.x && a.y == b.y && a.tint == b.tint && a.house == b.house
    });
    t.check(once && same && n > 0, &format!("{}: furnished a room at a time under `place` lines: each placed piece once, the seed's list as without them", h.what));
}

// The houses the sweep walks: of a lattice town and an organic one, placed ones, outposts', and an airfield's.
fn many() -> Vec<(World, Vec<HouseSpec>)> {
    let mut out = Vec::new();
    let mut w = indoor::world(0, false, false, None);
    let mut list = indoor::houses(&mut w, 1000.0, -1500.0, 5000.0);
    let posts = things::outpost_houses(&mut w, 1000.0, -1500.0, 24000.0);
    for i in 0..posts.len() {
        list.push(posts[i]);
    }
    let more = of_each_code(&mut w, &list);
    for i in 0..more.len() {
        list.push(more[i]);
    }
    out.push((w, list));
    let mut w = indoor::world(0, true, false, None);
    let list = indoor::houses(&mut w, 1000.0, -1500.0, 3500.0);
    out.push((w, list));
    let mut lines = String::new();
    let turns = [37.0, 123.4, 200.0, 301.7, 359.0, 45.0];
    for k in 0..12 {
        let size = ["small", "medium", "large"][k % 3];
        lines.push_str(&format!("place house {} {} {} turn {} storeys {}\n", size, -3000 + (k as i32) * 900, 700 + ((k % 4) as i32) * 800, turns[k % 6], k % 3 + 1));
    }
    let mut w = indoor::world(0, false, false, Some(read(&lines, false)));
    let mut list = Vec::new();
    for k in 0..w.edits.places.len() {
        let p = w.edits.places[k];
        let near = indoor::houses(&mut w, p.x, p.y, 0.0);
        for i in 0..near.len() {
            if near[i].lcx == p.x && near[i].lcy == p.y {
                list.push(near[i]);
            }
        }
    }
    out.push((w, list));
    // (the airfield of byhand.rs: one of the world with the mountain layer)
    let mut w = indoor::world(0, false, true, None);
    let seed = w.seed;
    let mut list = Vec::new();
    for dy in -5..6 {
        for dx in -5..6 {
            let (cx, cy) = (chunk_of(1589222.0) + dx, chunk_of(-210554.0) + dy);
            let ctx = Ctx::new(&seed, &mut w.cache, cx, cy);
            airfield::add_lots(&ctx, cx, cy, &mut list);
        }
    }
    out.push((w, list));
    out
}

// One building of each code of civic.rs and the outposts' that the lists above lack: the first found round the start town.
fn of_each_code(w: &mut World, have: &Vec<HouseSpec>) -> Vec<HouseSpec> {
    let seed = w.seed;
    let mut found = [false; 16];
    for i in 0..have.len() {
        found[(have[i].civic as usize).min(15)] = true;
    }
    let mut out = Vec::new();
    for ring in 0..30 {
        for dy in -ring..(ring + 1) {
            for dx in -ring..(ring + 1) {
                let (dx, dy): (i32, i32) = (dx, dy);
                if dx.abs() != ring && dy.abs() != ring {
                    continue;
                }
                let mut lots = Vec::new();
                let ctx = Ctx::new(&seed, &mut w.cache, 1 + dx, -2 + dy);
                let mut list = Vec::new();
                town::houses(&ctx, 1 + dx, -2 + dy, 0.0, &mut list);
                for i in 0..list.len() {
                    lots.push(list[i].0);
                }
                // (an outpost's tile is 8 chunks)
                let posts = things::outpost_houses(w, (dx as f64) * 8000.0, (dy as f64) * 8000.0, 0.0);
                for i in 0..posts.len() {
                    lots.push(posts[i]);
                }
                for i in 0..lots.len() {
                    let c = (lots[i].civic as usize).min(15);
                    if !found[c] && indoor::furnished(w, &lots[i]).map_or(false, |v| v.pieces.len() > 0) {
                        found[c] = true;
                        out.push(lots[i]);
                    }
                }
            }
        }
    }
    out
}

// Over many houses: each piece the generator made is within the table of sizes, its listing is a `place` line, and that line, after
// its removal, puts it back with its colour and in its room, and the check's test has nothing against it.
fn put_back(t: &mut Tally, worlds: &mut Vec<(World, Vec<HouseSpec>)>) {
    let (mut houses, mut public, mut posts, mut towers, mut hangars, mut pieces) = (0, 0, 0, 0, 0, 0);
    let mut codes = [false; 16];
    let (mut outside, mut unread, mut moved, mut looks, mut warned) = (0, 0, 0, 0, 0);
    let mut first = [String::new(), String::new(), String::new(), String::new(), String::new()];
    for (w, list) in worlds.iter_mut() {
        for s in list.iter() {
            let mut slot = match indoor::furnished(w, s) {
                Some(v) => v,
                None => continue,
            };
            houses += 1;
            codes[(s.civic as usize).min(15)] = true;
            public += (s.civic != 0 && s.civic < NUCLEAR) as u32;
            posts += (s.civic >= NUCLEAR && s.civic < sites::CONTROL) as u32;
            towers += (s.civic == sites::CONTROL) as u32;
            hangars += (s.civic == sites::HANGAR) as u32;
            let all = slot.pieces.clone();
            for i in 0..all.len() {
                let p = all[i];
                if p.floor >= s.storeys as usize {
                    continue;
                }
                pieces += 1;
                let (wide, deep) = if p.turn % 2 == 0 { (p.hx * 2.0, p.hy * 2.0) } else { (p.hy * 2.0, p.hx * 2.0) };
                let size = [wide, deep, p.height];
                for n in 0..3 {
                    let (lo, hi) = furnish::size_limits(p.kind, n);
                    if size[n] < lo - 0.001 || size[n] > hi + 0.001 {
                        outside += 1;
                        first[0] = format!("{} {} of {} to {}", FURNITURE[p.kind as usize], size[n], lo, hi);
                    }
                }
                let line = place_line(s, &p);
                let (x, y) = piece_at(s, &p);
                let text = format!("world dead-signal grid\nremove {} {} {} floor {} within 0.2\n{}", FURNITURE[p.kind as usize], tenth(x), tenth(y), p.floor + 1, line);
                let e = match editfile::parse(&text) {
                    Ok(e) => e,
                    Err(errors) => {
                        unread += 1;
                        first[1] = format!("{}: {}", line.trim(), errors[0]);
                        continue;
                    }
                };
                slot.apply(&e, 1);
                let me = slot.pieces.len() - 1;
                let q = slot.pieces[me];
                let near = |a: f64, b: f64, by: f64| (a - b).abs() < by;
                if !(slot.pieces.len() == all.len() + 1 && q.state == PLACED && q.kind == p.kind && q.floor == p.floor && q.turn == p.turn && q.room == p.room
                    && near(q.x, p.x, 0.15) && near(q.y, p.y, 0.15) && near(q.hx, p.hx, 0.051) && near(q.hy, p.hy, 0.051) && near(q.height, p.height, 0.051)
                    && near(q.base, p.base, 0.051) && q.tint == p.tint && q.house == p.house && q.blocks == p.blocks) {
                    moved += 1;
                    first[2] = format!("{}: room {} for {}, colour {} for {}", line.trim(), q.room, p.room, q.house, p.house);
                }
                // without `look`: the tint of the room's own piece of the kind (a public building's: of the first of them there)
                let mut bare = e.pieces_placed[0];
                bare.look = None;
                let own = slot.placed_piece(&bare).map(|r| r.tint);
                let mut want = p.tint;
                if s.civic != 0 {
                    for k in (0..all.len()).rev() {
                        if all[k].kind == p.kind && all[k].floor == p.floor && all[k].room == p.room {
                            want = all[k].tint;
                        }
                    }
                }
                if own != Some(want) {
                    looks += 1;
                    first[3] = format!("{}: {:?} for {}", line.trim(), own, want);
                }
                let said = slot.trouble(me, q);
                if said.len() > 0 {
                    warned += 1;
                    first[4] = format!("{}: code {} in a house of kind {}", line.trim(), said[0].code, s.civic);
                }
            }
        }
    }
    // every code a furnished building can have: 1 to 4 the towns', 5 to 9 the outposts', 11 the control tower, 12 the hangar
    let mut kinds = String::new();
    let mut lacking = 0;
    for c in 1..16 {
        if codes[c] {
            kinds.push_str(&format!(" {}", c));
        } else if c <= 9 || c == sites::CONTROL as usize || c == sites::HANGAR as usize {
            lacking += 1;
        }
    }
    let walked = format!("{} houses ({} public, {} outposts', {} towers, {} hangars; building codes{}), {} pieces", houses, public, posts, towers, hangars, kinds, pieces);
    t.check(houses > 50 && lacking == 0 && pieces > 1000, &format!("the sweep walks {}", walked));
    t.check(outside == 0, &format!("every generated piece is within the table of sizes ({} outside {})", outside, first[0]));
    t.check(unread == 0, &format!("every generated piece's listing is a `place` line that parses ({} not {})", unread, first[1]));
    t.check(moved == 0, &format!("removed and placed again it is where it was, as large, with its colours, in its room ({} not {})", moved, first[2]));
    t.check(looks == 0, &format!("without `look` it has the tint of the room's own piece of the kind ({} not {})", looks, first[3]));
    t.check(warned == 0, &format!("the check has nothing against any generated piece put back ({} warned {})", warned, first[4]));
}

// The listing made into lines gives the same triangles to a tenth of a unit, with the same colours.
fn round_trip(t: &mut Tally, h: &mut Home) {
    let all = h.seed_pieces.clone();
    let (mut tried, mut wrong) = (0, 0);
    for i in 0..all.len() {
        let p = all[i];
        let e = read(&place_line(&h.s, &p), false);
        h.slot.apply(&e, 1);
        let q = h.slot.pieces[h.slot.pieces.len() - 1];
        let a = shown(h, &vec![p]);
        let b = shown(h, &vec![q]);
        tried += 1;
        let close = a.0.len() == b.0.len() && (0..a.0.len()).all(|k| (f32::from_bits(a.0[k] as u32) - f32::from_bits(b.0[k] as u32)).abs() < 0.15);
        wrong += !(close && a.0.len() > 0 && a.1 == b.1 && a.2.len() == b.2.len()) as u32;
    }
    h.slot.apply(&Edits::none(), 0);
    t.check(wrong == 0 && tried > 8, &format!("{}: {} listed things written as `place` draw their own triangles again ({} not)", h.what, tried, wrong));
}

// The listing's rooms and doors are of one house: every door between two rooms stands on a side of a room's corners.
fn corners(t: &mut Tally, h: &mut Home) {
    let (mx, my) = house_centre(&h.s);
    let mut out = Vec::new();
    indoor::list(&mut h.w, mx, my, 0.0, &mut out);
    let s = h.s;
    let number = |line: &str, key: &str| -> f64 {
        for word in line.split_whitespace() {
            if word.starts_with(key) && word[key.len()..].starts_with('=') {
                return word[(key.len() + 1)..].parse::<f64>().unwrap_or(1.0e9);
            }
        }
        1.0e9
    };
    // the plan's point of a world's
    let local = |x: f64, y: f64| -> (f64, f64) {
        let (a, f) = housewalk::to_local(&s, x, y);
        (a - s.shift + s.w * 0.5, f - s.front_b + s.d)
    };
    let (mut doors, mut off, mut within) = (0, 0, false);
    for line in out.iter() {
        if line.starts_with("house ") {
            within = (number(line, "x") - mx).abs() < 0.1 && (number(line, "y") - my).abs() < 0.1;
        }
        if !within || !line.starts_with("door ") {
            continue;
        }
        let (x, y) = local(number(line, "x"), number(line, "y"));
        // (an outer door is in the footprint's wall)
        if x < 12.0 || y < 12.0 || x > s.w - 12.0 || y > s.d - 12.0 {
            continue;
        }
        doors += 1;
        let mut on = false;
        for room in out.iter() {
            if !room.starts_with("room ") || number(room, "floor") != number(line, "floor") {
                continue;
            }
            let (ax, ay) = local(number(room, "x0"), number(room, "y0"));
            let (bx, by) = local(number(room, "x2"), number(room, "y2"));
            on = on || (((x - ax).abs() < 0.2 || (x - bx).abs() < 0.2) && y > ay.min(by) && y < ay.max(by))
                || (((y - ay).abs() < 0.2 || (y - by).abs() < 0.2) && x > ax.min(bx) && x < ax.max(bx));
        }
        off += !on as u32;
    }
    t.check(doors >= 2 && off == 0, &format!("{}: each of its {} inner doors stands on a side of a listed room ({} not)", h.what, doors, off));
}

// With a copy of every cupboard placed a little beside it, every room rolls what it rolled, and nothing falls to a placed one.
fn rolls_apart(t: &mut Tally, h: &mut Home) {
    let all = h.seed_pieces.clone();
    let mut lines = String::new();
    for i in 0..all.len() {
        if loot::searchable(all[i].kind) {
            lines.push_str(&place_line(&h.s, &all[i]));
        }
    }
    let mut e = read(&lines, false);
    for i in 0..e.pieces_placed.len() {
        e.pieces_placed[i].x += 3.0;
    }
    h.slot.apply(&e, 1);
    let with = h.slot.pieces.clone();
    h.slot.apply(&Edits::none(), 0);
    let (mut rolls, mut wrong) = (0, 0);
    let mut a: Vec<Rolled> = Vec::new();
    let mut b: Vec<Rolled> = Vec::new();
    for house in 1..40u32 {
        for floor in 0..h.slot.plan.floors.len() {
            for room in 0..h.slot.plan.floors[floor].rooms.len() {
                let kind = h.slot.plan.floors[floor].rooms[room].kind;
                room_things(house, &h.slot.pieces, floor, room, kind, &mut a);
                room_things(house, &with, floor, room, kind, &mut b);
                rolls += a.len();
                let same = a.len() == b.len() && (0..a.len()).all(|i| a[i].at == b[i].at && a[i].stack.item == b[i].stack.item && a[i].stack.count == b[i].stack.count);
                wrong += !same as u32;
            }
        }
    }
    t.check(wrong == 0 && rolls > 0 && with.len() > all.len() + 3, &format!("{}: with {} cupboards placed beside the seed's, every room rolls what it rolled ({} rolls not)", h.what, with.len() - all.len(), wrong));
}

// What the check says of the last `place` line of `lines`.
fn says(w: &mut World, lines: &str) -> (bool, String) {
    let e = read(lines, false);
    indoor::check_placed(w, &e, &e.pieces_placed[e.pieces_placed.len() - 1])
}

// The line for a piece of a kind with its middle at (x, y) of the house's plan, its front to the house's quarter `q`.
fn line_at(s: &HouseSpec, kind: &str, x: f64, y: f64, floor: usize, q: u8, more: &str) -> String {
    let (wx, wy) = point(s, x, y);
    let (vx, vy) = looks(s, q);
    format!("place {} {} {} floor {} turn {}{}\n", kind, tenth(wx), tenth(wy), floor + 1, tenth(indoor::degrees(vx, vy)), more)
}

// A spot of a storey of the furnished house where a piece of the kind draws nothing from the check's test.
fn free_spot(slot: &PlanSlot, kind: &str, floor: usize) -> Option<(f64, f64)> {
    let s = slot.spec;
    let mut y = 30.0;
    while y < s.d - 30.0 {
        let mut x = 30.0;
        while x < s.w - 30.0 {
            let e = read(&line_at(&s, kind, x, y, floor, 0, ""), false);
            let p = match slot.placed_piece(&e.pieces_placed[0]) {
                Some(p) => p,
                None => return None,
            };
            if slot.trouble(slot.pieces.len(), p).len() == 0 {
                return Some((x, y));
            }
            x += 17.0;
        }
        y += 17.0;
    }
    None
}

// Every warning, each given where it is due and not for the same kind of piece where it is not.
fn warnings(t: &mut Tally, h: &mut Home) {
    let s = h.s;
    let geo = floor_geo(&h.slot.plan, s.w, s.d, 0);
    let all = h.seed_pieces.clone();
    let w = &mut h.w;
    let told = |t: &mut Tally, got: (bool, String), part: &str, what: &str| {
        let ok = got.0 && got.1.contains(part);
        t.check(ok, &format!("warned: {}: {}", what, if ok { String::from(part) } else { got.1 }));
    };
    let table = free_spot(&h.slot, "coffee-table", 0);
    let upstairs = free_spot(&h.slot, "coffee-table", 1);
    let (fx, fy) = match table {
        Some(v) => v,
        None => {
            t.check(false, "a free spot for a coffee table");
            return;
        }
    };
    let up = upstairs.map_or((true, String::new()), |(x, y)| says(w, &line_at(&s, "coffee-table", x, y, 1, 0, "")));
    t.check(!up.0, "a piece on an upper floor, with no warning");
    let clean = says(w, &line_at(&s, "coffee-table", fx, fy, 0, 0, ""));
    t.check(!clean.0 && clean.1 == "adds 1", "a coffee table in a free spot: adds 1");
    // a wall between rooms, and the stairs
    let mut walled = (false, String::new());
    for n in 4..geo.walls.len() {
        let r = geo.walls[n].r;
        let got = says(w, &line_at(&s, "coffee-table", (r.x0 + r.x1) * 0.5, (r.y0 + r.y1) * 0.5, 0, 0, ""));
        if got.1.contains("in a wall") {
            walled = got;
            break;
        }
    }
    told(t, walled, "in a wall", "a coffee table in a wall");
    let st = geo.stairs[0].r;
    let got = says(w, &line_at(&s, "coffee-table", (st.x0 + st.x1) * 0.5, (st.y0 + st.y1) * 0.5, 0, 0, ""));
    told(t, got, "on the stairs", "a coffee table on the stairs");
    // another piece, the seed's and the file's
    let mut big = all[0];
    for i in 0..all.len() {
        if all[i].floor == 0 && all[i].kind != RUG && all[i].hx * all[i].hy > big.hx * big.hy {
            big = all[i];
        }
    }
    let got = says(w, &line_at(&s, "coffee-table", big.x, big.y, 0, 0, ""));
    told(t, got, &format!("in the seed's {}", FURNITURE[big.kind as usize]), "a coffee table in the largest thing there");
    let one = line_at(&s, "coffee-table", fx, fy, 0, 0, "");
    let got = says(w, &format!("{}{}", one, one));
    told(t, got, "in the coffee-table of line 2; at the very place of line 2", "the same line twice");
    let got = says(w, &format!("{}{}", line_at(&s, "rug", fx, fy, 0, 0, ""), one));
    t.check(!got.0, &format!("a coffee table on a placed rug: no warning ({})", got.1));
    // a doorway, and a window
    let mut door = None;
    let mut window = None;
    for n in 0..geo.holes.len() {
        let g = geo.holes[n];
        if g.door && g.side < 0 && door.is_none() {
            door = Some(g);
        }
        if !g.door && window.is_none() {
            window = Some(g);
        }
    }
    if let Some(g) = door {
        let (mid, line) = ((g.lo + g.hi) * 0.5, (g.t0 + g.t1) * 0.5);
        let (x, y) = if g.along_x { (mid, line) } else { (line, mid) };
        told(t, says(w, &line_at(&s, "plant", x, y, 0, 0, "")), "in a doorway", "a plant in a doorway");
    } else {
        t.check(false, "a house with an inner door");
    }
    if let Some(g) = window {
        let mid = (g.lo + g.hi) * 0.5;
        // (just inside the wall, its back to it)
        let inward = |by: f64| if g.side == 0 || g.side == 2 { g.t1 + by } else { g.t0 - by };
        let q: u8 = if g.side == 0 { 0 } else if g.side == 1 { 2 } else if g.side == 2 { 1 } else { 3 };
        let (x, y) = if g.along_x { (mid, inward(8.0)) } else { (inward(8.0), mid) };
        told(t, says(w, &line_at(&s, "wardrobe", x, y, 0, q, " wide 28")), "before a window that is lower than it is high", "a wardrobe before a window");
        let low = says(w, &line_at(&s, "coffee-table", x, y, 0, q, ""));
        t.check(!low.1.contains("window"), &format!("a coffee table before the window: not for that ({})", low.1));
    } else {
        t.check(false, "a house with a window");
    }
    // what hangs or stands on something
    told(t, says(w, &line_at(&s, "table-lamp", fx, fy, 0, 0, "")), "hangs in the air, with nothing under it", "a table lamp over bare floor");
    for i in 0..all.len() {
        if all[i].kind == NIGHTSTAND {
            let p = all[i];
            let got = says(w, &line_at(&s, "table-lamp", p.x, p.y, p.floor, p.turn, ""));
            t.check(!got.0, &format!("a table lamp on a nightstand: no warning ({})", got.1));
            break;
        }
    }
    told(t, says(w, &line_at(&s, "picture", fx, fy, 0, 0, "")), "no wall behind it", "a picture in the middle of a room");
    told(t, says(w, &line_at(&s, "mirror", fx, fy, 0, 0, " up 70")), "through the ceiling: up and high together are at most 84", "a mirror hung too high");
    // the turn
    let (wx, wy) = point(&s, fx, fy);
    let (vx, vy) = looks(&s, 0);
    let square = indoor::degrees(vx, vy);
    told(t, says(w, &format!("place coffee-table {} {} turn {}\n", tenth(wx), tenth(wy), tenth(square + 45.0))), "a piece stands square to its house: turn it ", "turned by half a quarter");
    let got = says(w, &format!("place coffee-table {} {} turn {}\n", tenth(wx), tenth(wy), tenth(square + 8.0)));
    t.check(!got.1.contains("square"), &format!("turned 8 degrees off: no warning ({})", got.1));
    // a way shut: something long across the front of a door, clear of the doorway itself
    let mut shut = (false, String::from("no door could be shut"));
    for n in 0..geo.holes.len() {
        let g = geo.holes[n];
        if !g.door || shut.0 {
            continue;
        }
        let mid = (g.lo + g.hi) * 0.5;
        for side in [g.t0 - 27.5, g.t1 + 27.5] {
            let (x, y) = if g.along_x { (mid, side) } else { (side, mid) };
            let q: u8 = if g.along_x { 0 } else { 1 };
            let got = says(w, &line_at(&s, "counter", x, y, 0, q, " wide 120 deep 26 high 25"));
            if !shut.0 && got.1.contains("can no longer be reached") && !got.1.contains("doorway") {
                shut = got;
            }
        }
    }
    told(t, shut, "a door or the stairs can no longer be reached", "a long counter across a door");
    // no house, no rooms, no floor
    told(t, says(w, "place toilet 2000000 5\n"), "in no house", "a toilet far from any house");
    let got = says(w, &line_at(&s, "plant", fx, fy, 9, 0, ""));
    told(t, got, "no such floor, the house there has ", "a plant on floor 10");
}

// A control tower: its cab is beyond the shaft, on its own floor alone.
fn tower(t: &mut Tally, worlds: &mut Vec<(World, Vec<HouseSpec>)>) {
    let last = worlds.len() - 1;
    let (w, list) = &mut worlds[last];
    let mut found = None;
    for s in list.iter() {
        if s.civic == sites::CONTROL {
            found = Some(*s);
            break;
        }
    }
    let s = match found {
        Some(s) => s,
        None => {
            t.check(false, "an airfield's control tower");
            return;
        }
    };
    let top = s.storeys as usize;
    let (x, y) = (s.w + sites::over(&s) * 0.5, s.d * 0.5);
    let up = says(w, &line_at(&s, "plant", x, y, top - 1, 0, ""));
    let below = says(w, &line_at(&s, "plant", x, y, top - 2, 0, ""));
    t.check(!up.1.contains("wall") && !up.1.contains("no house"), &format!("the tower's cab, beyond the shaft: in it ({})", up.1));
    t.check(below.0 && below.1.contains("in a wall"), &format!("the floor below, at the same spot: outside its walls ({})", below.1));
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

// What is drawn of a house's furniture and what of it stops a walker: corners; colours and materials; the boxes.
fn shown(h: &mut Home, pieces: &Vec<Piece>) -> (Vec<u64>, Vec<u64>, Vec<u64>) {
    h.walk.pieces.clear();
    h.walk.add_pieces(pieces);
    let mut b = Batch::new();
    town::draw_pieces(&mut b, &h.pal, &h.walk, pieces, 0.0, 0.0);
    let mut drawn = Vec::new();
    for i in 0..b.indices.len() {
        let p = b.positions[b.indices[i] as usize];
        drawn.push(p.x.to_bits() as u64);
        drawn.push(p.y.to_bits() as u64);
        drawn.push(p.z.to_bits() as u64);
    }
    let mut paints = Vec::new();
    for i in 0..b.colors.len() {
        let c = b.colors[i];
        paints.push(((b.mats[i] as u64) << 24) | ((c.r as u64) << 16) | ((c.g as u64) << 8) | (c.b as u64));
    }
    let mut stops = Vec::new();
    for q in h.walk.pieces.iter() {
        let v = [q.a0, q.a1, q.f0, q.f1, q.z0, q.z1];
        for i in 0..v.len() {
            stops.push(v[i].to_bits());
        }
    }
    (drawn, paints, stops)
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
            let ok = ok && after.0.len() < untouched.0.len() && (!p.blocks || after.2.len() < untouched.2.len());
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
    let put = format!("place plant {} {} floor 2\n", tenth(mx), tenth(my));
    let lines = format!("{}remove furniture {} {} floor 2\nremove {} {} {} within 2000\n{}", extra, tenth(mx), tenth(my), FURNITURE[kind as usize], tenth(mx), tenth(my), put);
    let e = read(&lines, organic);
    let placed = e.pieces_placed[0];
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
        if let Some(p) = b.plans[k].placed_piece(&placed) {
            left.push(p);
        } else {
            went = false;
        }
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
    t.check(same_drawn && same_stops && went, &format!("{}: streamed with the file, the chunk and its open house are those without the named pieces and with the placed one", h.what));
}

// A house that is furnished part of the way, as between two frames: a chunk may be built with it as it is, so it has the lines then,
// and takes them again when it has more. Until that chunk is built, a change leaves it as it was.
fn partly(t: &mut Tally, h: &mut Home, extra: &str) {
    let (mx, my) = house_centre(&h.s);
    let organic = h.w.organic;
    let mut w = indoor::world(0, organic, false, Some(read(extra, organic)));
    w.set_houses(true);
    let seed = w.seed;
    let mut slot = PlanSlot::new(&seed, &h.s, h.cx, h.cy);
    while !slot.ready() && slot.pieces.is_empty() {
        slot.furnish_next(&seed, &h.s);
    }
    let part = !slot.ready() && !slot.pieces.is_empty();
    w.plans.push(slot);
    w.change_edits(read(&format!("{}remove furniture {} {}\n", extra, tenth(mx), tenth(my)), organic));
    let waits = w.plans[0].pieces.iter().all(|p| p.state == OF_SEED) && w.plans[0].stamp != w.edits_stamp;
    w.stream(h.cx, h.cy, 0, 0);
    let marked = w.plans.len() == 1 && w.plans[0].pieces.iter().all(|p| p.state == REMOVED) && w.plans[0].stamp == w.edits_stamp;
    let before = w.plans[0].pieces.len();
    while !w.plans[0].ready() && w.plans[0].pieces.len() == before {
        w.plans[0].furnish_next(&seed, &h.s);
    }
    let again = w.plans[0].stamp != w.edits_stamp;
    t.check(part && waits && marked && again, &format!("{}: partly furnished, it takes the lines when its chunk is built and again after more", h.what));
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
    placing_parser(t);
    let mut worlds = many();
    put_back(t, &mut worlds);
    tower(t, &mut worlds);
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
            every_kind(t, h);
            round_trip(t, h);
            placed_partly(t, h);
            corners(t, h);
            rolls_apart(t, h);
        } else {
            t.check(false, "a house with rooms");
        }
        n += 1;
    }
    if let Some(h) = &mut homes[0] {
        apart(t, h);
        warnings(t, h);
    }
}
