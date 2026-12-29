// Furniture in edit mode (docs/design/edits.md, "Furniture", "In the console and in edit mode"), driven with scripted `Input`s: the
// pieces aimed at with an empty hand, removed and moved, the list of Q and E in a house and out of it, the hand's keys, the ghost
// against what the chunk gets, the slide beside a wall, and what a frame may cost.

use fang::batch::Batch;
use worldlib::mats::MAT_LIT;
use fang::host::{KEY_COMMA, KEY_CTRL, KEY_E, KEY_F2, KEY_G, KEY_Q, KEY_R, KEY_Z};
use worldgen::edits::FURNITURE;
use worldgen::furnish::{self, stands_on, Piece, PLACED, REMOVED, SIZES, TABLE_LAMP};
use worldlib::editor;
use worldlib::furniture::{add_piece, dear, has_looks, Place};
use worldlib::game::Game;
use worldlib::housewalk::{self, looks, piece_at, piece_block, to_local, to_world};
use worldlib::indoors::{self, Copies};
use worldlib::sites;
use worldlib::town::{draw_pieces, draw_whole, house_centre, HouseSpec};

use crate::inroom::{faces, fresh, front, opened, play, settle as rooms, Play};
use crate::pointer::{alike, camera, gained, left, press, right, settle, step, tris, wheel, Tri};
use crate::Tally;

const INDOORS_ONLY: &str = "furniture stands in a house: look at a floor or a wall indoors";

fn has(s: &str, part: &str) -> bool {
    s.find(part).is_some()
}

// The camera at `eye` looking at `to`, with the rooms there and the aim's answer.
fn aim(p: &mut Play, eye: [f64; 3], to: [f64; 3]) {
    camera(&mut p.g, eye, to);
    p.settle();
    settle(&mut p.g);
}

// Straight down at (x, y) from under the ceiling of storey k of the house `s`.
fn over_in(p: &mut Play, s: &HouseSpec, x: f64, y: f64, k: usize) {
    let z = s.level(k as i32) + housewalk::GROUND_UP;
    aim(p, [x, y, z + 60.0], [x, y, z]);
}

fn over(p: &mut Play, x: f64, y: f64, k: usize) {
    let s = p.s;
    over_in(p, &s, x, y, k);
}

fn click(p: &mut Play) {
    left(&mut p.g);
    p.settle();
    settle(&mut p.g);
}

fn right_click(p: &mut Play) {
    right(&mut p.g);
    p.settle();
    settle(&mut p.g);
}

fn answer(p: &Play) -> String {
    String::from(p.g.pointer.answer().unwrap_or(""))
}

fn label(p: &Play) -> String {
    String::from(p.g.pointer.label())
}

fn held(p: &Play) -> String {
    p.g.pointer.held()
}

fn hinted(p: &Play, word: &str) -> bool {
    p.g.pointer.hints().iter().any(|h| *h == word)
}

// The whole text, as `save` would write it.
fn whole(p: &Play) -> String {
    p.g.editor.text()
}

// The piece's box in the world: its middle.
fn middle(s: &HouseSpec, q: &Piece) -> [f64; 3] {
    let b = piece_block(s, q);
    let (x, y) = to_world(s, (b.a0 + b.a1) * 0.5, (b.f0 + b.f1) * 0.5);
    [x, y, (b.z0 + b.z1) * 0.5]
}

// The camera on a piece of the kind, from before it, such that the empty hand's aim names it.
fn on_piece(p: &mut Play, kind: &str) -> Option<Piece> {
    let s = p.s;
    let list = p.pieces();
    for q in list.iter() {
        if FURNITURE[q.kind as usize] == kind && q.state != REMOVED {
            let (eye, at) = front(&s, q);
            aim(p, eye, at);
            if label(p).starts_with(&format!("{}, ", kind)) {
                // (that one, and not another of its kind before it)
                let corners = p.g.pointer.frame_box()?;
                let m = middle(&s, q);
                let near = (0..2).all(|i| {
                    let mean = corners.iter().map(|c| c[i]).sum::<f64>() / 8.0;
                    (mean - m[i]).abs() < 0.5
                });
                if near {
                    return Some(*q);
                }
            }
        }
    }
    None
}

// The hand on the thing called `name`, by E from whatever is there, up to the whole of a list.
fn take(p: &mut Play, name: &str) -> bool {
    for _i in 0..50 {
        let h = held(p);
        if h == format!("in hand: {}", name) || h.starts_with(&format!("in hand: {},", name)) {
            return true;
        }
        press(&mut p.g, KEY_E);
    }
    false
}

fn empty(p: &mut Play) {
    if held(p).len() > 0 {
        right(&mut p.g);
    }
}

// A place on storey k of `p.s` where a piece of `kind` put by a typed line is without a warning, looked at from above.
fn spot(p: &mut Play, kind: &str, k: usize) -> Option<(f64, f64)> {
    crate::inroom::free(p, kind, k)
}

fn land(p: &mut Play, cx: i32, cy: i32) -> Vec<Tri> {
    p.settle();
    match p.g.world.get(cx, cy) {
        Some(i) => tris(&p.g.world.slots[i].land),
        None => Vec::new(),
    }
}

// The chunk that an open house is drawn in.
fn chunk_with(g: &Game, s: &HouseSpec) -> Option<(i32, i32)> {
    for c in g.world.slots.iter() {
        if c.live && c.open.iter().any(|h| h.spec.lcx == s.lcx && h.spec.lcy == s.lcy) {
            return Some((c.cx, c.cy));
        }
    }
    None
}

fn ghost_of(p: &Play) -> Vec<Tri> {
    match p.g.pointer.ghost() {
        Some(g) => tris(g.0),
        None => Vec::new(),
    }
}

// The same triangles, a lit window aside.
fn same_tris(a: &Vec<Tri>, b: &Vec<Tri>) -> bool {
    a.len() == b.len() && (0..a.len()).all(|i| alike(&(a[i].0, a[i].1, a[i].2 & !MAT_LIT), &(b[i].0, b[i].1, b[i].2 & !MAT_LIT)))
}

// Of a dear piece (furniture.rs) the ghost has all, and the chunk its body: the last one of the kind put into the house, as town.rs draws the two.
fn forms(p: &Play, s: &HouseSpec, kind: u8, cx: i32, cy: i32) -> Option<(Vec<Tri>, Vec<Tri>)> {
    let w = &p.g.world;
    let plan = housewalk::find_plan(&w.plans, s)?;
    let q = w.plans[plan].pieces.iter().rev().find(|q| q.kind == kind && q.state == PLACED)?;
    let h = w.slots[w.get(cx, cy)?].open.iter().find(|h| h.spec.lcx == s.lcx && h.spec.lcy == s.lcy)?;
    let one = vec![*q];
    let (ox, oy) = (cx as f64 * 1000.0, cy as f64 * 1000.0);
    let (mut body, mut all) = (Batch::new(), Batch::new());
    draw_pieces(&mut body, &w.pal, h, &one, ox, oy);
    draw_whole(&mut all, &w.pal, h, &one, ox, oy);
    Some((tris(&body), tris(&all)))
}

// Every kind in the hand, put on the floor at (x, y) of storey k of `s`: the chunk gets the ghost's triangles (of a dear one its body). Returns how many
// kinds did, and the first that did not.
fn ghosts_in(p: &mut Play, s: &HouseSpec, x: f64, y: f64, k: usize) -> (usize, String) {
    let (mut fine, mut wrong) = (0, String::new());
    empty(p);
    over_in(p, s, x, y, k);
    let (cx, cy) = match chunk_with(&p.g, s) {
        Some(v) => v,
        None => return (0, String::from("the house is not open")),
    };
    let text = whole(p);
    for kind in 0..furnish::KINDS {
        empty(p);
        if !take(p, FURNITURE[kind]) {
            wrong = format!("{}: not in the list", FURNITURE[kind]);
            break;
        }
        settle(&mut p.g);
        let ghost = ghost_of(p);
        let line = String::from(p.g.pointer.would());
        let before = land(p, cx, cy);
        click(p);
        let after = land(p, cx, cy);
        let got = gained(&before, &after);
        let ok = ghost.len() > 0 && match got {
            Some(g) if dear(kind as u8, &p.g.world.pal) => match forms(p, s, kind as u8, cx, cy) {
                Some((body, all)) => same_tris(&g, &body) && same_tris(&ghost, &all),
                None => false,
            },
            Some(g) => same_tris(&g, &ghost),
            None => false,
        };
        if ok {
            fine += 1;
        } else if wrong.len() == 0 {
            wrong = format!("{}: the ghost has {} triangles; {}; {}", FURNITURE[kind], ghost.len(), line, answer(p));
        }
        if whole(p) != text {
            press(&mut p.g, KEY_Z);
            p.settle();
        }
    }
    empty(p);
    (fine, wrong)
}

fn empty_handed(t: &mut Tally, p: &mut Play) {
    let s = p.s;
    let sofa = match on_piece(p, "sofa").or_else(|| on_piece(p, "armchair")) {
        Some(v) => v,
        None => {
            t.check(false, "a sofa or an armchair seen from before it");
            return;
        }
    };
    let name = FURNITURE[sofa.kind as usize];
    let (x, y) = piece_at(&s, &sofa);
    let eye = front(&s, &sofa).0;
    let far = (((x - eye[0]) * (x - eye[0]) + (y - eye[1]) * (y - eye[1])).sqrt() * 0.03).round();
    let want = format!("{}, {} m, of the seed: left picks it up, right button removes it", name, far);
    t.check(label(p) == want && p.g.pointer.frame().is_none() && p.g.pointer.ghost().is_none(), &format!("an empty hand on a piece of the seed: {}", label(p)));
    let corners = p.g.pointer.frame_box().unwrap_or([[0.0; 3]; 8]);
    let b = piece_block(&s, &sofa);
    let all = corners.iter().all(|c| {
        let (a, f) = to_local(&s, c[0], c[1]);
        ((a - b.a0).abs() < 0.01 || (a - b.a1).abs() < 0.01) && ((f - b.f0).abs() < 0.01 || (f - b.f1).abs() < 0.01) && (c[2] == b.z0 || c[2] == b.z1)
    });
    t.check(all, "the frame is round the piece's box: its eight corners");
    t.check(hinted(p, "pick up") && hinted(p, "remove") && p.text() == "", &format!("the keys for a piece of the seed, and nothing is changed: {:?}", p.g.pointer.hints()));

    // the right button is the console's `remove` from there
    let view = front(&s, &sofa);
    let said = p.say(&format!("remove {}", name), view.0, view.1);
    let text = whole(p);
    p.tell("undo");
    aim(p, view.0, view.1);
    right_click(p);
    t.check(answer(p) == said && whole(p) == text && has(&said, ": takes 1"), &format!("right removes it as `remove` does: {} / {}", answer(p), said));
    let now = p.pieces();
    t.check(now.iter().filter(|q| q.state == REMOVED).count() >= 1, "and it is gone");
    p.all_back();
}

fn moving_a_seed_piece(t: &mut Tally, p: &mut Play) {
    let s = p.s;
    empty(p);
    let q = match on_piece(p, "sofa").or_else(|| on_piece(p, "armchair")) {
        Some(v) => v,
        None => {
            t.check(false, "a sofa to move");
            return;
        }
    };
    let name = FURNITURE[q.kind as usize];
    let view = front(&s, &q);
    let (x, y) = piece_at(&s, &q);
    let (cx, cy) = chunk_with(&p.g, &s).unwrap_or((0, 0));
    let before = land(p, cx, cy);
    let built = p.g.world.built_detail + p.g.world.built_far;
    let kept = whole(p);

    click(p);
    let moving = held(p);
    t.check(moving.starts_with(&format!("moving: {}", name)) && whole(p) == kept, &format!("left picks up a piece of the seed, and nothing is changed: {}", moving));
    t.check(hinted(p, "put") && hinted(p, "empty hand") && hinted(p, "Wheel") && !hinted(p, "G"), &format!("the keys with it in the hand: {:?}", p.g.pointer.hints()));
    // the mover's own old piece does not stand in the way of the look, nor in the check
    aim(p, view.0, view.1);
    // (the line's place is not in front of where it stands: a look that stopped at the old piece would put it there)
    let w: Vec<String> = p.g.pointer.would().split_whitespace().map(String::from).collect();
    let past = w.len() > 3 && match (w[2].parse::<f64>(), w[3].parse::<f64>()) {
        (Ok(a), Ok(b)) => ((a - view.0[0]).powi(2) + (b - view.0[1]).powi(2)).sqrt() > ((x - view.0[0]).powi(2) + (y - view.0[1]).powi(2)).sqrt() - 1.0,
        _ => false,
    };
    t.check(past, &format!("the look goes through the piece in the hand: {} / {}", p.g.pointer.would(), label(p)));
    right_click(p);
    t.check(held(p) == "" && whole(p) == kept, "right lets go: it stays where it was");
    aim(p, view.0, view.1);
    click(p);
    press(&mut p.g, KEY_F2);
    t.check(!p.g.pointer.on && whole(p) == kept && held(p) == "", "leaving the mode lets go too");
    press(&mut p.g, KEY_F2);
    t.check(p.g.world.built_detail + p.g.world.built_far == built, "nothing is built again while it is only looked at and held");

    // put down elsewhere on the same floor
    let to = match spot(p, name, q.floor) {
        Some(v) => v,
        None => {
            t.check(false, "a free place for it");
            return;
        }
    };
    aim(p, view.0, view.1);
    click(p);
    over(p, to.0, to.1, q.floor);
    let line = String::from(p.g.pointer.would());
    let said_before = label(p);
    let ghost = ghost_of(p);
    let (wx, wy) = looks(&s, q.turn);
    t.check(line.starts_with(&format!("place {} ", name)) && line.ends_with(&format!(" look {}", q.tint)) && has(&line, &format!(" turn {} ", indoors::degrees(wx, wy))), &format!("its own turn and its own look: {}", line));
    let built = p.g.world.built_detail + p.g.world.built_far;
    click(p);
    let said = answer(p);
    let text = p.text();
    let lines: Vec<&str> = text.lines().collect();
    let remove = format!("remove {} {} {} floor {}", name, indoors::tenth(x), indoors::tenth(y), q.floor + 1);
    t.check(lines.len() == 2 && lines[0].starts_with(&remove) && lines[1] == line, &format!("put down it is a `remove` and a `place` line: {:?}", lines));
    t.check(said.starts_with(&format!("{}: moved from {} {}", line, x.round(), y.round())) && has(&said, "(1 change not saved)") && held(p) == "", &format!("one change: {}", said));
    t.check(said_before == "" || has(&said, &said_before), &format!("the answer says what the label said: {} / {}", said_before, said));
    let after = land(p, cx, cy);
    t.check(p.g.world.built_detail + p.g.world.built_far == built + 1, "only its chunk is built again");
    fresh(t, &p.g.world, 1, -2, &text, "a piece of the seed moved by click");

    // the same triangles, moved: what went and what came differ by one shift
    let went: Vec<Tri> = before.iter().filter(|a| !after.iter().any(|b| *b == **a)).cloned().collect();
    let came: Vec<Tri> = after.iter().filter(|a| !before.iter().any(|b| *b == **a)).cloned().collect();
    let mut moved = went.len() == came.len() && went.len() > 10 && ghost.len() == came.len() && same_tris(&came, &ghost);
    if moved {
        let (dx, dz) = (came[0].0[0] - went[0].0[0], came[0].0[2] - went[0].0[2]);
        for i in 0..went.len() {
            let mut w = went[i];
            for k in 0..3 {
                w.0[k * 3] += dx;
                w.0[k * 3 + 2] += dz;
            }
            moved = moved && w.1 == came[i].1 && w.2 & !MAT_LIT == came[i].2 & !MAT_LIT && (0..9).all(|k| (w.0[k] - came[i].0[k]).abs() < 0.002);
        }
    }
    t.check(moved, &format!("the same look stands elsewhere: {} triangles went, {} came, the ghost had {}", went.len(), came.len(), ghost.len()));

    press(&mut p.g, KEY_Z);
    p.settle();
    t.check(whole(p).lines().count() <= 1 && p.text() == "" && same_tris(&land(p, cx, cy), &before), "one undo gives the world before");
    fresh(t, &p.g.world, 1, -2, "", "undone");

    // a placed one: its line is replaced where it stands, a note after it stays
    let note = format!("place {} {} {} floor {} look 3 # by the window", name, indoors::tenth(to.0), indoors::tenth(to.1), q.floor + 1);
    p.g.editor.open("x", &format!("world dead-signal grid\n{}\nremove tree 10 10\n", note));
    let e = editfile_of(&whole(p));
    p.g.world.change_edits(e);
    p.settle();
    let now = p.pieces();
    let placed = now.iter().filter(|q| q.state == PLACED).count();
    let mine = match now.iter().find(|q| q.state == PLACED) {
        Some(v) => *v,
        None => {
            t.check(false, "the placed piece is there");
            return;
        }
    };
    let view = front(&s, &mine);
    empty(p);
    aim(p, view.0, view.1);
    let on = label(p);
    t.check(on.starts_with(&format!("{}, ", name)) && on.ends_with(" m, placed: left button moves it, right removes it") && hinted(p, "move"), &format!("on a placed piece: {}", on));
    let kept = whole(p);
    click(p);
    let to = spot(p, "plant", q.floor).unwrap_or(to);
    over(p, to.0, to.1, q.floor);
    let line = String::from(p.g.pointer.would());
    click(p);
    let after = whole(p);
    let after: Vec<&str> = after.lines().collect();
    t.check(placed == 1 && after.len() == 3 && after[1] == format!("{} # by the window", line) && after[2] == "remove tree 10 10" && has(&line, " look 3"), &format!("its line is replaced where it stands: {:?}", after));
    press(&mut p.g, KEY_Z);
    t.check(whole(p) == kept, "and one undo brings it back, byte for byte");
    p.g.editor.open("", "");
    p.g.world.change_edits(worldgen::edits::Edits::none());
    p.settle();
}

fn editfile_of(text: &str) -> worldgen::edits::Edits {
    match worldlib::editfile::parse(text) {
        Ok(e) => e,
        Err(errors) => {
            println!("FAIL the check's own edits: {}", errors[0]);
            std::process::exit(1);
        }
    }
}

// A lamp on a stand goes where the stand goes: the file's on a stand of the seed's that has none, the file's on one of the file's, and
// the seed's own.
fn stands(t: &mut Tally, p: &mut Play) {
    let s = p.s;
    p.all_back();
    let lit = |list: &Vec<Piece>| list.iter().filter(|q| q.kind == TABLE_LAMP && q.state != REMOVED).count();
    let seed_lamps = lit(&p.pieces());
    t.check(seed_lamps > 0, &format!("this house's seed puts lamps on its stands: {}", seed_lamps));
    for placed in 0..3 {
        p.all_back();
        empty(p);
        let list = p.pieces();
        let stand = match list.iter().find(|q| FURNITURE[q.kind as usize] == "nightstand" && list.iter().any(|l| stands_on(l, q)) == (placed == 2)) {
            Some(v) => *v,
            None => {
                t.check(false, "a nightstand");
                return;
            }
        };
        let stand = if placed != 1 {
            stand
        } else {
            let at = match spot(p, "nightstand", stand.floor) {
                Some(v) => v,
                None => {
                    t.check(false, "a free place for a nightstand");
                    return;
                }
            };
            p.tell(&format!("place nightstand {} {} floor {} turn 0", indoors::tenth(at.0), indoors::tenth(at.1), stand.floor + 1));
            match p.pieces().pop() {
                Some(v) => v,
                None => return,
            }
        };
        let (x, y) = piece_at(&s, &stand);
        let (lx, ly) = if placed == 2 { (0.0, 0.0) } else { (2.0, 1.0) }; // where on the stand
        if placed != 2 {
            p.tell(&format!("place table-lamp {} {} floor {} turn 0 up {}", indoors::tenth(x + lx), indoors::tenth(y + ly), stand.floor + 1, stand.height));
        }
        let lamps = seed_lamps + (placed != 2) as usize;
        let kept = whole(p);
        // the stand from before it, under the lamp
        let view = front(&s, &stand);
        aim(p, view.0, view.1);
        click(p);
        let what = held(p);
        let to = spot(p, "armchair", stand.floor).unwrap_or((s.lcx, s.lcy));
        over(p, to.0, to.1, stand.floor);
        wheel(&mut p.g, 0, 1);
        let ghost = ghost_of(p);
        click(p);
        let said = answer(p);
        let list = p.pieces();
        let at = list.iter().find(|q| FURNITURE[q.kind as usize] == "nightstand" && q.state == PLACED).map(|q| *q);
        let on = match at {
            Some(a) => list.iter().filter(|q| q.kind == TABLE_LAMP && q.state != REMOVED && stands_on(q, &a)).count(),
            None => 0,
        };
        t.check(has(&what, "moving: nightstand") && on == 1 && has(&said, ", and the lamp on it") && lit(&list) == lamps, &format!("{}: {}", ["a stand of the seed moved with the file's lamp", "a stand placed moved with the file's lamp", "a stand of the seed moved with its own lamp"][placed], said));
        // at its place on the stand, turned with it, in the stand's own axes
        let turned_with = match at {
            Some(a) => list.iter().any(|q| {
                if q.kind != TABLE_LAMP || q.state == REMOVED || !stands_on(q, &a) {
                    return false;
                }
                let was = own_axes(&s, &stand, x + lx, y + ly);
                let (qx, qy) = piece_at(&s, q);
                let is = own_axes(&s, &a, qx, qy);
                (was.0 - is.0).abs() < 0.2 && (was.1 - is.1).abs() < 0.2 && a.turn != stand.turn
            }),
            None => false,
        };
        t.check(turned_with, "the lamp is where it was on the stand, turned with it");
        t.check(ghost.len() > 30, "and it is in the ghost");
        press(&mut p.g, KEY_Z);
        t.check(whole(p) == kept, "one undo brings stand and lamp back, byte for byte");
        p.settle();
        let text = p.text();
        fresh(t, &p.g.world, 1, -2, &text, "undone");
        // the right button takes both
        aim(p, view.0, view.1);
        empty(p);
        right_click(p);
        t.check(has(&answer(p), ", and the lamp on it") && lit(&p.pieces()) + 1 == lamps, &format!("right removes the stand with its lamp: {}", answer(p)));
    }
    p.all_back();
}

// A point as the piece sees it: across and along its front.
fn own_axes(s: &HouseSpec, q: &Piece, x: f64, y: f64) -> (f64, f64) {
    let (px, py) = piece_at(s, q);
    let (fx, fy) = looks(s, q.turn);
    let (dx, dy) = (x - px, y - py);
    (dx * fy - dy * fx, dx * fx + dy * fy)
}

fn lists(t: &mut Tally, p: &mut Play) {
    let s = p.s;
    p.all_back();
    empty(p);
    let (hx, hy) = house_centre(&s);
    over(p, hx, hy, 0);
    let mut names = Vec::new();
    for _i in 0..furnish::KINDS {
        press(&mut p.g, KEY_E);
        names.push(held(p));
    }
    let all = (0..furnish::KINDS).all(|k| names[k] == format!("in hand: {}", FURNITURE[k]));
    press(&mut p.g, KEY_E);
    let past = held(p);
    press(&mut p.g, KEY_Q);
    let last = held(p);
    t.check(all && past == "" && last == "in hand: coat-stand", &format!("in a house Q and E go along the 27 kinds: {} {} {}", all, past, last));

    // out into the garden with it: it stays in the hand, and the next Q or E is the outdoor list's
    let out = (s.lcx + s.fx * 300.0, s.lcy + s.fy * 300.0);
    let z = p.g.world.surface(out.0, out.1);
    take_first(p, "sofa");
    aim(p, [out.0, out.1, z + 400.0], [out.0 + s.fx * 100.0, out.1 + s.fy * 100.0, z]);
    t.check(held(p) == "in hand: sofa" && label(p) == INDOORS_ONLY && p.g.pointer.ghost().is_none() && p.g.pointer.would() == "", &format!("in the garden it has no place: {} / {}", held(p), label(p)));
    let kept = whole(p);
    click(p);
    t.check(answer(p) == INDOORS_ONLY && whole(p) == kept && held(p) == "in hand: sofa", "and a click says so");
    press(&mut p.g, KEY_E);
    t.check(held(p) == "in hand: tree pine", &format!("E then takes the first of the outdoor list: {}", held(p)));
    over(p, hx, hy, 0);
    t.check(held(p) == "in hand: tree pine", "and that stays in the hand indoors");
    press(&mut p.g, KEY_Q);
    t.check(held(p) == "in hand: coat-stand", &format!("Q then takes the last of the indoor list: {}", held(p)));
    aim(p, [out.0, out.1, z + 400.0], [out.0, out.1, z]);
    press(&mut p.g, KEY_Q);
    t.check(held(p).starts_with("in hand: house large"), &format!("and Q out of doors the last of that one: {}", held(p)));

    // no rooms, no indoor list
    let mut g = crate::things::grid_game();
    press(&mut g, KEY_F2);
    camera(&mut g, [hx, hy, p.floor_z(0) + 60.0], [hx, hy, p.floor_z(0)]);
    settle(&mut g);
    press(&mut g, KEY_E);
    t.check(g.pointer.held() == "in hand: tree pine", &format!("with no rooms in the game there is the outdoor list only: {}", g.pointer.held()));
}

// E or Q until the thing is in the hand, from an empty one.
fn take_first(p: &mut Play, name: &str) {
    empty(p);
    take(p, name);
}

fn keys(t: &mut Tally, p: &mut Play) {
    let s = p.s;
    p.all_back();
    let to = spot(p, "armchair", 0).unwrap_or(house_centre(&s));
    empty(p);
    over(p, to.0, to.1, 0);
    take_first(p, "sofa");
    settle(&mut p.g);
    let turned = |line: &str| line.split(" turn ").nth(1).map(|v| v.split(' ').next().unwrap_or("").parse::<f64>().unwrap_or(-1.0)).unwrap_or(-1.0);
    let line = String::from(p.g.pointer.would());
    let was = turned(&line);
    wheel(&mut p.g, 0, 1);
    let now = turned(p.g.pointer.would());
    t.check(held(p) == "in hand: sofa, turned 90" && (now - was - 90.0).rem_euclid(360.0) < 0.2, &format!("a notch of the wheel is a quarter turn: {} then {}", was, now));
    wheel(&mut p.g, 0, -1);
    t.check(held(p) == "in hand: sofa" && p.g.pointer.would() == line, "and back");
    wheel(&mut p.g, KEY_CTRL, 1);
    press(&mut p.g, KEY_G);
    press(&mut p.g, KEY_R);
    t.check(held(p) == "in hand: sofa" && p.g.pointer.would() == line, &format!("Ctrl with the wheel, G and, for a kind with one look, R do nothing: {}", held(p)));
    let rows: Vec<[f64; 3]> = SIZES.iter().filter(|r| r.0 == furnish::SOFA).map(|r| [r.1, r.2, r.3]).collect();
    let mut all = true;
    for i in 1..(rows.len() + 1) {
        press(&mut p.g, KEY_COMMA);
        let r = rows[i % rows.len()];
        let want = if i % rows.len() == 0 { String::from("in hand: sofa") } else { format!("in hand: sofa, {} by {} by {}", r[0], r[1], r[2]) };
        all = all && held(p) == want;
        if i == 2 {
            let w = p.g.pointer.would();
            t.check(has(w, &format!(" wide {}", r[0])) == (r[0] != rows[0][0]) && has(w, &format!(" high {}", r[2])) == (r[2] != rows[0][2]), &format!("the line has the sizes that differ from the first: {}", w));
        }
    }
    t.check(all, "the comma goes round the sizes the generator makes of the kind");
    take_first(p, "bed");
    let mut seen = Vec::new();
    for _i in 0..9 {
        press(&mut p.g, KEY_R);
        seen.push(held(p));
    }
    let round = (0..8).all(|i| seen[i] == format!("in hand: bed, look {}", i) ) && seen[8] == "in hand: bed";
    t.check(round, &format!("R goes round the room's own look and 0 to 7: {:?}", seen));
    press(&mut p.g, KEY_R);
    t.check(has(p.g.pointer.would(), " look 0"), "and the line has it");

    // the keys named are those that do something for the kind, and `look` is offered where the mesh shows it
    let (mut named, mut shows) = (0, 0);
    for kind in 0..furnish::KINDS {
        take_first(p, FURNITURE[kind]);
        let sizes = SIZES.iter().filter(|r| r.0 == kind as u8).count();
        named += (hinted(p, "Comma") == (sizes > 1) && hinted(p, "R") == has_looks(kind as u8) && hinted(p, "Wheel") && !hinted(p, "G") && !hinted(p, "Ctrl Wheel")) as usize;
        let size = furnish::first_size(kind as u8);
        let mut first: Vec<Tri> = Vec::new();
        let mut differs = false;
        for tint in 0..8u32 {
            let piece = Piece { kind: kind as u8, floor: 0, room: 0, x: 0.0, y: 0.0, hx: size[0] * 0.5, hy: size[1] * 0.5, base: 0.0, height: size[2], turn: 0, blocks: true, house: 5, tint: tint, state: PLACED };
            let mut b = Batch::new();
            add_piece(&mut b, &piece, &Place::flat(), &p.g.world.pal);
            let now = tris(&b);
            if tint == 0 {
                first = now;
            } else {
                differs = differs || now != first;
            }
        }
        shows += (differs == has_looks(kind as u8)) as usize;
    }
    t.check(named == furnish::KINDS, &format!("the line of keys names what works for each kind ({} of {})", named, furnish::KINDS));
    t.check(shows == furnish::KINDS, &format!("a look shows in the mesh where R is offered ({} of {})", shows, furnish::KINDS));
    t.check(p.text() == "", "none of this changed anything");
}

// Beside a wall a piece slides until it is clear, or is left where it was aimed at.
fn corners(t: &mut Tally, p: &mut Play) {
    let s = p.s;
    p.all_back();
    let (a0, a1, f0) = (s.shift - s.w * 0.5, s.shift + s.w * 0.5, s.front_b - s.d);
    let z = p.floor_z(0);
    // the inner face of the back wall, close to each of its corners
    let mut slid = 0;
    for end in 0..2 {
        let a = if end == 0 { a0 + furnish::OUTER_T + 3.0 } else { a1 - furnish::OUTER_T - 3.0 };
        let (tx, ty) = to_world(&s, a, f0 + furnish::OUTER_T);
        let (ex, ey) = to_world(&s, a, f0 + furnish::OUTER_T + 45.0);
        for kind in ["sofa", "bookshelf", "picture"] {
            empty(p);
            aim(p, [ex, ey, z + 12.0], [tx, ty, z + 12.0]);
            take_first(p, kind);
            settle(&mut p.g);
            let line = String::from(p.g.pointer.would());
            let w: Vec<&str> = line.split(' ').collect();
            if w.len() < 4 {
                t.check(false, &format!("a {} looked at the wall by a corner has a line: {}", kind, label(p)));
                continue;
            }
            let (x, y) = (w[2].parse::<f64>().unwrap_or(0.0), w[3].parse::<f64>().unwrap_or(0.0));
            let (ca, cf) = to_local(&s, x, y);
            let size = furnish::first_size(furnish_kind(kind));
            let side = if end == 0 { (ca - size[0] * 0.5) - (a0 + furnish::OUTER_T) } else { (a1 - furnish::OUTER_T) - (ca + size[0] * 0.5) };
            let gap = if kind == "picture" { furnish::HUNG_GAP } else { furnish::WALL_GAP };
            let back = cf - size[1] * 0.5 - (f0 + furnish::OUTER_T);
            slid += ((side - furnish::WALL_GAP).abs() < 0.1 && (back - gap).abs() < 0.1 && !has(&label(p), "in a wall")) as usize;
            // the console by the same look writes the same line
            let said = p.say(&format!("place {}", kind), [ex, ey, z + 12.0], [tx, ty, z + 12.0]);
            t.check(said.starts_with(&format!("{}: adds 1", line)), &format!("the console by the same look: {} / {}", said, line));
            p.tell("undo");
            p.settle();
        }
    }
    t.check(slid == 6, &format!("looked at a wall by its corner a piece slides until it is 4 off the wall beside it ({} of 6)", slid));

    // over the whole floor: a big piece is clear of the walls wherever it is put, or was left where it was aimed at
    let (mut moved, mut clear, mut stayed, mut wrong) = (0, 0, 0, String::new());
    for kind in ["sofa", "rug"] {
        empty(p);
        take_first(p, kind);
        let mut j = f0 + 20.0;
        while j < s.front_b - 15.0 {
            let mut i = a0 + 20.0;
            while i < a1 - 15.0 {
                let (x, y) = to_world(&s, i, j);
                over(p, x, y, 0);
                let line = String::from(p.g.pointer.would());
                let w: Vec<&str> = line.split(' ').collect();
                if w.len() > 4 {
                    let at = (w[2].parse::<f64>().unwrap_or(0.0), w[3].parse::<f64>().unwrap_or(0.0));
                    let same = (at.0 - x).abs() < 0.11 && (at.1 - y).abs() < 0.11;
                    let walled = has(&label(p), "in a wall");
                    moved += !same as usize;
                    clear += !walled as usize;
                    stayed += (walled && same) as usize;
                    if walled && !same && wrong.len() == 0 {
                        wrong = format!("{}: moved from {} {} and still in a wall", line, indoors::tenth(x), indoors::tenth(y));
                    }
                }
                i += 37.0;
            }
            j += 37.0;
        }
    }
    t.check(wrong.len() == 0 && moved > 3 && clear > 20, &format!("a piece on the floor near a wall is pushed off it: {} moved, {} clear, {} left in a wall where aimed at {}", moved, clear, stayed, wrong));
}

fn furnish_kind(name: &str) -> u8 {
    for k in 0..furnish::KINDS {
        if FURNITURE[k] == name {
            return k as u8;
        }
    }
    0
}

// Only what would stand round the player is refused, and the label says it before the click.
fn standing(t: &mut Tally, p: &mut Play) {
    let s = p.s;
    p.all_back();
    let to = spot(p, "armchair", 0).unwrap_or(house_centre(&s));
    let kept = (p.g.ch.x, p.g.ch.y, p.g.ch.z);
    empty(p);
    over(p, to.0, to.1, 0);
    p.g.ch.x = to.0;
    p.g.ch.y = to.1;
    p.g.ch.z = p.floor_z(0);
    take_first(p, "armchair");
    settle(&mut p.g);
    t.check(label(p) == "you are standing there: step back" && p.g.pointer.ghost().is_some(), &format!("a piece that would stand round you: {}", label(p)));
    let text = whole(p);
    click(p);
    t.check(answer(p) == "you are standing there: step back" && whole(p) == text, &format!("and the click is refused: {}", answer(p)));
    take_first(p, "rug");
    settle(&mut p.g);
    t.check(label(p) != "you are standing there: step back", "a rug stands round nobody");
    // one that is moved onto the figure
    empty(p);
    p.g.ch.x = kept.0;
    p.g.ch.y = kept.1;
    p.g.ch.z = kept.2;
    if let Some(q) = on_piece(p, "armchair").or_else(|| on_piece(p, "sofa")) {
        click(p);
        p.g.ch.x = to.0;
        p.g.ch.y = to.1;
        p.g.ch.z = p.floor_z(q.floor);
        over(p, to.0, to.1, q.floor);
        let said = label(p);
        click(p);
        t.check(said == "you are standing there: step back" && answer(p) == said && whole(p) == text, &format!("nor is a piece moved there: {} / {}", said, answer(p)));
    } else {
        t.check(false, "a seat to move onto the figure");
    }
    p.g.ch.x = kept.0;
    p.g.ch.y = kept.1;
    p.g.ch.z = kept.2;
    empty(p);
}

// The check's warnings are said before the click, and the answer says the same.
fn warnings(t: &mut Tally, p: &mut Play) {
    let s = p.s;
    p.all_back();
    let list = p.pieces();
    let (mut said, mut same) = (0, 0);
    empty(p);
    take_first(p, "bookshelf");
    for q in list.iter().filter(|q| q.floor == 0 && q.blocks).take(4) {
        let (x, y) = piece_at(&s, q);
        over(p, x, y, 0);
        let want = label(p);
        if want.len() > 0 {
            said += 1;
            click(p);
            same += has(&answer(p), &format!("adds 1; {} (", want)) as usize;
            press(&mut p.g, KEY_Z);
            p.settle();
        }
    }
    t.check(said >= 2 && same == said, &format!("the label gives the warnings before the click, and the answer the same ({} of {})", same, said));
    empty(p);
}

// With a flying camera in a room and the figure elsewhere, a click that misses a piece does not take the house; from outside it does.
fn house_round_the_eye(t: &mut Tally, p: &mut Play) {
    let s = p.s;
    p.all_back();
    empty(p);
    let walls = faces(&p.g.world, &s, 0);
    let z = p.floor_z(0) + 75.0;
    let text = whole(p);
    let mut said = String::new();
    for &(at, n) in walls.iter() {
        let (x, y) = to_world(&s, at[0], at[1]);
        let (ex, ey) = to_world(&s, at[0] + n[0] * 40.0, at[1] + n[1] * 40.0);
        if said.len() == 0 {
            aim(p, [ex, ey, z], [x, y, z]);
            if label(p).starts_with("the house") {
                said = label(p);
                right_click(p);
            }
        }
    }
    t.check(said == "the house you are in" && answer(p) == "you are standing there: step back" && whole(p) == text, &format!("a click at a wall of the house the eye is in leaves it: {} / {}", said, answer(p)));
    let (hx, hy) = house_centre(&s);
    aim(p, [hx, hy, s.base + 900.0], [hx + 1.0, hy, s.base]);
    let above = label(p);
    right_click(p);
    t.check(above.starts_with("house, ") && answer(p).starts_with("remove house ") && whole(p) != text, &format!("and from over it the click takes it: {} / {}", above, answer(p)));
    p.all_back();
}

// Looked at from all round, what an empty hand meets outdoors is the same with the rooms' pieces as without them.
fn outdoors_as_before(t: &mut Tally, p: &mut Play) {
    let s = p.s;
    p.all_back();
    let (hx, hy) = house_centre(&s);
    let (mut rays, mut pieces, mut unlike) = (0, 0, String::new());
    let eyes = [(hx, hy, p.floor_z(0) + 45.0), (hx + s.fx * 500.0, hy + s.fy * 500.0, p.floor_z(0) + 80.0), (hx + 700.0, hy - 650.0, p.floor_z(0) + 500.0)];
    for e in eyes {
        for i in 0..48 {
            for k in 0..3 {
                let a = (i as f64) * 3.141592653589793 / 24.0;
                let dir = [a.cos(), a.sin(), -0.02 - 0.2 * (k as f64)];
                let n = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
                let dir = [dir[0] / n, dir[1] / n, dir[2] / n];
                let eye = [e.0, e.1, e.2];
                let with = editor::looked(&mut p.g, eye, dir, true);
                let without = editor::looked(&mut p.g, eye, dir, false);
                rays += 1;
                if with.1 {
                    pieces += 1;
                } else if with.0 != without.0 && unlike.len() == 0 {
                    unlike = format!("eye {} {} {} dir {} {}: {} / {}", eye[0], eye[1], eye[2], i, k, with.0, without.0);
                }
            }
        }
    }
    t.check(unlike.len() == 0 && pieces > 20, &format!("where no piece is met a look is the same as without the rooms ({} rays, {} on pieces) {}", rays, pieces, unlike));
}

// A tree outside a window is aimed at from inside with an empty hand, as ever.
fn through_a_window(t: &mut Tally, p: &mut Play) {
    let s = p.s;
    p.all_back();
    empty(p);
    let mut windows = Vec::new();
    for c in p.g.world.slots.iter() {
        for h in c.open.iter() {
            if h.spec.lcx == s.lcx && h.spec.lcy == s.lcy {
                for cut in h.cuts.iter() {
                    if !cut.door && cut.side >= 0 && cut.floor == 0 {
                        windows.push(*cut);
                    }
                }
            }
        }
    }
    let mut said = String::new();
    for c in windows.iter() {
        let m = (c.lo + c.hi) * 0.5;
        let n = [[0.0, -1.0], [0.0, 1.0], [-1.0, 0.0], [1.0, 0.0]][c.side as usize];
        let (a, f) = if c.along_i { (m, (c.t0 + c.t1) * 0.5) } else { ((c.t0 + c.t1) * 0.5, m) };
        let (ex, ey) = to_world(&s, a - n[0] * 40.0, f - n[1] * 40.0);
        let (tx, ty) = to_world(&s, a + n[0] * 160.0, f + n[1] * 160.0);
        let line = format!("place tree pine {} {}", indoors::tenth(tx), indoors::tenth(ty));
        if !p.tell(&line).contains(": adds 1") {
            continue;
        }
        p.settle();
        let ground = p.g.world.surface(tx, ty);
        // through the middle of the window at the trunk
        let mz = (c.z0 + c.z1) * 0.5;
        aim(p, [ex, ey, mz], [tx, ty, mz.max(ground + 20.0)]);
        if label(p).starts_with("tree pine, ") {
            said = label(p);
        }
        p.tell("undo");
        p.settle();
        if said.len() > 0 {
            break;
        }
    }
    t.check(has(&said, "placed: left button moves it"), &format!("a tree outside a window is aimed at from inside ({} windows): {}", windows.len(), said));
}

// Pick up or remove a house by click that has furniture lines in it: the answer says it.
fn house_of_lines(t: &mut Tally, p: &mut Play) {
    let s = p.s;
    p.all_back();
    empty(p);
    let to = spot(p, "plant", 0).unwrap_or(house_centre(&s));
    p.tell(&format!("place plant {} {} floor 1", indoors::tenth(to.0), indoors::tenth(to.1)));
    let (hx, hy) = house_centre(&s);
    aim(p, [hx, hy, p.floor_z(0) + 900.0], [hx, hy, p.floor_z(0)]);
    let on = label(p);
    right_click(p);
    let said = answer(p);
    t.check(has(&on, "house") && has(&said, "1 line of furniture was for the house as it was"), &format!("a house with furniture lines removed by click: {} / {}", on, said));
    p.all_back();
}

// A frame furnishes one house at most, and the aim has no target until all it needs are there.
fn one_a_frame(t: &mut Tally, p: &mut Play) {
    p.all_back();
    empty(p);
    let (mut most, mut frames_of_most, mut ok, mut views) = (0, 0, true, 0);
    // from the middle of each open house, out through its windows and doors, until a view needs more than one house
    let houses = opened(&p.g.world);
    for h in houses.iter() {
        let (mx, my) = house_centre(h);
        for i in 0..16 {
            if most >= 2 {
                break;
            }
            views += 1;
            let a = (i as f64) * 3.141592653589793 / 8.0;
            let e = h.base + housewalk::GROUND_UP + 40.0;
            camera(&mut p.g, [mx, my, e], [mx + a.cos() * 300.0, my + a.sin() * 300.0, e - 10.0]);
            p.g.editor.forget();
            let mut frames = 0;
            for _f in 0..80 {
                let before = p.g.editor.kept_houses();
                step(&mut p.g, 0, 0, 0);
                frames += 1;
                let now = p.g.editor.kept_houses();
                ok = ok && now <= before + 1;
                if p.g.pointer.aimed() {
                    break;
                }
            }
            ok = ok && p.g.pointer.aimed();
            if p.g.editor.kept_houses() > most {
                most = p.g.editor.kept_houses();
                frames_of_most = frames;
            }
        }
    }
    t.check(ok && most >= 2 && frames_of_most >= most, &format!("a frame furnishes one house at most ({} houses took {} frames, view {})", most, frames_of_most, views));
    // and it comes to an end however many are needed
    let need: Vec<HouseSpec> = opened(&p.g.world).iter().filter(|h| indoors::furnished(&p.g.world, h).is_some()).map(|h| *h).collect();
    let mut copies = Copies::new();
    let mut calls = 0;
    let mut steady = true;
    while calls < need.len() + 5 {
        let before = copies.len();
        let ready = copies.ready(&p.g.world, &need);
        calls += 1;
        steady = steady && copies.len() <= before + 1;
        if ready {
            break;
        }
    }
    t.check(steady && need.len() > 8 && calls == need.len() && copies.len() == need.len() && copies.ready(&p.g.world, &need), &format!("{} houses needed at once: ready after {} calls, {} kept", need.len(), calls, copies.len()));
}

// The ghost is what the chunk gets, for every kind: in a house of the lattice, upstairs, in a placed house at an odd angle and in a
// public building.
fn ghosts(t: &mut Tally, p: &mut Play) {
    let s = p.s;
    p.all_back();
    let (hx, hy) = house_centre(&s);
    let (n, wrong) = ghosts_in(p, &s, hx + 7.0, hy - 11.0, 0);
    t.check(n == furnish::KINDS, &format!("the ghost is what the chunk gets, in a house of the lattice: {} of {} {}", n, furnish::KINDS, wrong));
    let (n, wrong) = ghosts_in(p, &s, hx - 13.0, hy + 9.0, 1);
    t.check(n == furnish::KINDS, &format!("on an upper floor: {} of {} {}", n, furnish::KINDS, wrong));

    // a house placed at an odd angle
    let had = opened(&p.g.world);
    let mut placed = None;
    for d in 0..40 {
        let (x, y) = (1500.0 + ((d % 8) as f64) * 260.0, -2300.0 + ((d / 8) as f64) * 260.0);
        let said = p.tell(&format!("place house medium {} {} turn 30", x, y));
        if said.contains(": adds 1") {
            p.settle();
            placed = opened(&p.g.world).iter().find(|h| !had.iter().any(|o| o.lcx == h.lcx && o.lcy == h.lcy)).map(|h| *h);
            if placed.is_some() {
                break;
            }
        }
        p.tell("undo");
    }
    match placed {
        Some(h) => {
            let (x, y) = house_centre(&h);
            let (n, wrong) = ghosts_in(p, &h, x + 9.0, y - 6.0, 0);
            t.check(n == furnish::KINDS && h.fx.abs() > 0.3 && h.fx.abs() < 0.9, &format!("in a house placed at an odd angle: {} of {} {}", n, furnish::KINDS, wrong));
        }
        None => t.check(false, "a place for a house at an odd angle"),
    }
    p.all_back();

    // a public building
    let mut g = crate::things::grid_game();
    g.world.set_rich(true);
    g.world.seed.civic = true;
    g.world.radius = 2;
    g.world.set_houses(true);
    rooms(&mut g.world, 1, -2);
    let public = opened(&g.world).iter().find(|h| h.civic != 0 && h.civic != sites::SHED).map(|h| *h);
    match public {
        Some(h) => {
            let mut q = Play { g: g, s: h, said: Vec::new() };
            press(&mut q.g, KEY_F2);
            let (x, y) = house_centre(&h);
            let (n, wrong) = ghosts_in(&mut q, &h, x + 12.0, y + 8.0, 0);
            t.check(n == furnish::KINDS, &format!("in a public building ({}): {} of {} {}", h.civic, n, furnish::KINDS, wrong));
        }
        None => t.check(false, "a public building by the start town"),
    }
}

pub fn run(t: &mut Tally) {
    let mut p = match play() {
        Some(v) => v,
        None => {
            t.check(false, "a house for the furniture of edit mode");
            return;
        }
    };
    press(&mut p.g, KEY_F2);
    empty_handed(t, &mut p);
    moving_a_seed_piece(t, &mut p);
    stands(t, &mut p);
    lists(t, &mut p);
    keys(t, &mut p);
    corners(t, &mut p);
    standing(t, &mut p);
    warnings(t, &mut p);
    house_round_the_eye(t, &mut p);
    outdoors_as_before(t, &mut p);
    through_a_window(t, &mut p);
    house_of_lines(t, &mut p);
    one_a_frame(t, &mut p);
    ghosts(t, &mut p);
}

// What `aim` costs a frame in a room, in microseconds.
pub fn times() {
    let mut p = match play() {
        Some(v) => v,
        None => return,
    };
    press(&mut p.g, KEY_F2);
    let s = p.s;
    let (hx, hy) = house_centre(&s);
    let z = p.floor_z(0);
    for what in ["empty hand, still", "empty hand, turning", "a piece held still", "a piece, moving"] {
        empty(&mut p);
        aim(&mut p, [hx, hy, z + 50.0], [hx + 100.0, hy, z + 20.0]);
        if what.starts_with("a piece") {
            take(&mut p, "sofa");
        }
        settle(&mut p.g);
        let (mut sum, mut worst, frames) = (0.0f64, 0.0f64, 600);
        for i in 0..frames {
            let turning = what == "empty hand, turning" || what == "a piece, moving";
            let a = if turning { (i as f64) * 0.02 } else { 0.0 };
            // (the camera is put each frame, as the game's update would)
            let (dx, dy, dz) = (a.cos() * 100.0, a.sin() * 100.0, -30.0f64);
            p.g.cam.yaw = (-dx).atan2(-dy) as f32;
            p.g.cam.pitch = dz.atan2((dx * dx + dy * dy).sqrt()) as f32;
            let start = std::time::Instant::now();
            worldlib::pointer::aim(&mut p.g);
            let us = start.elapsed().as_secs_f64() * 1.0e6;
            sum += us;
            worst = worst.max(us);
        }
        println!("aim in a room, {}: mean {:.1} us, worst {:.1} us", what, sum / (frames as f64), worst);
    }
}
