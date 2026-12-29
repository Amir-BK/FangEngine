// Houses from the console, in edit mode and on the map (docs/design/edits.md, "Houses"): placed, moved, removed and undone by command
// and by click, the refusals, what is aimed at, what moves out of a new house's way, and the map that follows.

use worldlib::mats::MAT_LIT;
use fang::host::{KEY_COMMA, KEY_F2, KEY_G, KEY_R, KEY_Z};
use worldgen::edits::{self, chunk_of, Place};
use worldgen::terrain::Ctx;
use worldlib::airfield;
use worldlib::editfile;
use worldlib::editor;
use worldlib::game::{Game, SEEDS};
use worldlib::obstacle::{Obstacle, KIND_CAR};
use worldlib::sites;
use worldlib::town::house_centre;
use worldlib::worldmap::Baker;

use crate::pointer::{answer, at_ground, camera, empty_hand, ground, left, press, right, settle, take_in_hand, wheel};
use crate::things::{self, Chunks};
use crate::Tally;

const STEP_BACK: &str = "you are standing there: step back";

fn has(s: &str, part: &str) -> bool {
    s.find(part).is_some()
}

fn game(cars: bool) -> Game {
    let mut g = crate::things::grid_game();
    g.world.set_rich(true);
    if cars {
        g.enable_cars();
    }
    // far from everything the checks build on
    stand(&mut g, 90000.0, 90000.0);
    g
}

fn stand(g: &mut Game, x: f64, y: f64) {
    let z = ground(g, x, y);
    g.ch.x = x;
    g.ch.y = y;
    g.ch.z = z;
}

// The console's answer to a line, looking from `eye` to `to`.
fn say(g: &mut Game, line: &str, eye: [f64; 3], to: [f64; 3]) -> String {
    let d = [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]];
    match editor::command(g, line, eye, d) {
        Some(said) => said[0].clone(),
        None => String::from("(not the editor's)"),
    }
}

fn tell(g: &mut Game, line: &str) -> String {
    say(g, line, [0.0, 0.0, 3000.0], [0.0, 1.0, 0.0])
}

fn placing(line: &str) -> Place {
    match editfile::parse(&format!("world dead-signal grid\n{}\n", line)) {
        Ok(e) => e.places[0],
        Err(list) => {
            println!("FAIL the check's own edits: {}", list.join(" / "));
            std::process::exit(1);
        }
    }
}

fn last_line(g: &Game) -> String {
    String::from(g.editor.text().trim_end().rsplit('\n').next().unwrap_or(""))
}

// The house boxes a chunk's listing has in the chunk itself: those of the seed, and those the edits placed.
fn boxes_of(g: &mut Game, cx: i32, cy: i32) -> Vec<Obstacle> {
    let c = things::info(&mut g.world, cx, cy);
    let mut out = Vec::new();
    for o in c.houses.iter() {
        if o.house && !o.rooftop && chunk_of(o.x) == cx && chunk_of(o.y) == cy {
            out.push(*o);
        }
    }
    out
}

fn inside(o: &Obstacle, x: f64, y: f64, margin: f64) -> bool {
    let dx = x - o.x;
    let dy = y - o.y;
    (dx * o.ux + dy * o.uy).abs() < o.hu + margin && (dy * o.ux - dx * o.uy).abs() < o.hv + margin
}

// Does the footprint of a placed house meet another building's? By points all over it.
fn on_another(g: &mut Game, p: &Place) -> bool {
    let (w, d) = p.dimensions();
    let c = things::info(&mut g.world, chunk_of(p.x), chunk_of(p.y));
    for j in 0..41 {
        for i in 0..41 {
            let a = w * ((i as f64) / 40.0 - 0.5) * 0.99;
            let f = d * ((j as f64) / 40.0 - 0.5) * 0.99;
            let (x, y) = (p.x - p.fy * a + p.fx * f, p.y + p.fx * a + p.fy * f);
            if c.houses.iter().any(|o| !(o.lot_x == p.x && o.lot_y == p.y) && inside(o, x, y, 0.0)) {
                return true;
            }
        }
    }
    false
}

// The eye on the east of a house, level with its windows, and the point it looks at.
fn beside(o: &Obstacle, far: f64) -> ([f64; 3], [f64; 3]) {
    ([o.x + far, o.y, o.z0 + 110.0], [o.x, o.y, o.z0 + 60.0])
}

fn above(o: &Obstacle) -> ([f64; 3], [f64; 3]) {
    ([o.x + 40.0, o.y, o.top + 900.0], [o.x, o.y, o.top])
}

// A seed's house near the start town that is seen from its east side, with nothing in between.
fn seen_house(g: &mut Game) -> Option<Obstacle> {
    for cy in -4..2 {
        for cx in -2..4 {
            for o in boxes_of(g, cx, cy) {
                let (eye, to) = beside(&o, 600.0);
                let said = say(g, "what", eye, to);
                if said.starts_with(&format!("house at {} {},", o.x.round(), o.y.round())) && o.civic == 0 {
                    return Some(o);
                }
            }
        }
    }
    None
}

// A place for a house of the size with open ground round it, where it takes something.
fn busy_spot(g: &mut Game, line: fn(f64, f64) -> String) -> Option<(f64, f64, usize)> {
    let mut chunks = Chunks::new();
    for cy in -10..6 {
        for cx in -8..10 {
            let (x, y) = ((cx as f64) * 1000.0 + 500.0, (cy as f64) * 1000.0 + 500.0);
            let p = placing(&line(x, y));
            let near = things::houses_within(&mut g.world, x, y, 900.0).len();
            if near > 0 {
                continue;
            }
            let n = things::under_house(&mut g.world, &mut chunks, &p).len();
            if n > 0 && ground(g, x, y) > 20.0 {
                return Some((x, y, n));
            }
        }
    }
    None
}

fn large(x: f64, y: f64) -> String {
    format!("place house large {} {} turn 90", x, y)
}

fn console(t: &mut Tally) {
    let mut g = game(true);
    let (o, spot) = match (seen_house(&mut g), busy_spot(&mut g, large)) {
        (Some(o), Some(s)) => (o, s),
        _ => {
            t.check(false, "console: a house to look at and a spot where a house takes something");
            return;
        }
    };
    let (x, y, n) = spot;
    let said = tell(&mut g, &large(x, y));
    let goes = if n == 1 { String::from(", and 1 thing that stood there goes") } else { format!(", and {} things that stood there go", n) };
    let left = things::under_house(&mut g.world, &mut Chunks::new(), &placing(&large(x, y))).len();
    t.check(said.starts_with(&format!("{}: adds 1{} (", large(x, y), goes)) && left == 0 && things::houses_within(&mut g.world, x, y, 10.0).len() == 1, &format!("console: place house adds it and says what goes: {}", said));
    let z = ground(&mut g, x, y);
    let eye = [x + 40.0, y, z + 1500.0];
    let what = say(&mut g, "what", eye, [x, y, z]);
    t.check(what.starts_with(&format!("house at {} {}, ", x, y)) && has(&what, &format!("placed by line 2: {}", large(x, y))), &format!("console: what names a placed house: {}", what));
    let gone = say(&mut g, "remove house", eye, [x, y, z]);
    t.check(gone.starts_with(&format!("{}: line taken out", large(x, y))) && g.editor.text() == "world dead-signal grid\n" && things::houses_within(&mut g.world, x, y, 10.0).len() == 0, &format!("console: remove house at a placed one takes its line out: {}", gone));

    let (name_x, name_y) = (o.x.round(), o.y.round());
    let (eye, to) = beside(&o, 600.0);
    let what = say(&mut g, "what", eye, to);
    let (seen, _far) = editor::glance(&mut g, eye, [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]]);
    t.check(what.ends_with(", of the seed") && seen.starts_with(&format!("house at {} {},", name_x, name_y)), &format!("console: what and a report name a house of the seed's: {}", seen));
    let other = say(&mut g, "remove tree", eye, to);
    t.check(other.starts_with("you are looking at no tree"), "console: remove tree at a wall takes no house");
    let text = g.editor.text();
    let takes = format!("remove house {} {}: takes 1 (", name_x, name_y);
    let bare = say(&mut g, "remove", eye, to);
    let bare_gone = things::houses_within(&mut g.world, o.x, o.y, 1.0).len() == 0;
    let back = tell(&mut g, "undo").starts_with("undone: ") && g.editor.text() == text && things::houses_within(&mut g.world, o.x, o.y, 1.0).len() == 1;
    t.check(bare.starts_with(&takes) && bare_gone && back, &format!("console: remove, looking at a house, takes it, and undo gives it back: {}", bare));
    let typed = say(&mut g, &format!("remove house {} {}", name_x, name_y), eye, to);
    let _ = tell(&mut g, "undo");
    let looked = say(&mut g, "remove house", eye, to);
    let _ = tell(&mut g, "undo");
    t.check(typed.starts_with(&takes) && looked.starts_with(&takes), "console: remove house, typed at its place and at the house looked at");
    let round = things::houses_within(&mut g.world, x, y + 3000.0, 1.0).len();
    let many = things::houses_within(&mut g.world, o.x, o.y, 1500.0).len();
    let wide = say(&mut g, &format!("remove house {} {} within 1500", name_x, name_y), eye, to);
    t.check(round == 0 && many > 1 && has(&wide, &format!(": takes {} (", many)) && things::houses_within(&mut g.world, o.x, o.y, 1490.0).len() == 0, &format!("console: remove house within takes all there: {}", wide));
    let _ = tell(&mut g, "undo");

    // without X Y at a house: before it, with its whole size free (one on open ground, so that there is room before it)
    let (hx, hy) = (90000.0, 93000.0);
    let _ = tell(&mut g, &format!("place house small {} {}", hx, hy));
    let z = ground(&mut g, hx, hy);
    let (eye, to) = ([hx + 1200.0, hy, z + 130.0], [hx, hy, z + 60.0]);
    let said = say(&mut g, "place house large", eye, to);
    let p = placing(&last_line(&g));
    let free = !on_another(&mut g, &p);
    let towards = p.x > hx + 200.0 && p.x < eye[0] && (p.turn < 30.0 || p.turn > 330.0) && (p.y - hy).abs() < 30.0;
    t.check(has(&said, ": adds 1") && free && towards, &format!("console: place house without a place, at a house, stands before it and faces you: {}", said));
    let _ = tell(&mut g, "undo");
    let _ = tell(&mut g, "undo");
}

// Nothing is put where the player is, and what else moves is put beside it.
fn in_the_way(t: &mut Tally) {
    let mut g = game(true);
    let o = match seen_house(&mut g) {
        Some(o) => o,
        None => {
            t.check(false, "console: a house to look at");
            return;
        }
    };
    let (x, y) = (90000.0, 90500.0);
    stand(&mut g, x, y);
    let text = g.editor.text();
    let line = format!("place house small {} {}", x, y);
    let here = tell(&mut g, &line);
    // turned a quarter, its 512 run east to west
    let edge = tell(&mut g, &format!("place house small {} {} turn 90", x + 256.0 + 8.0, y));
    t.check(here == STEP_BACK && edge == STEP_BACK && g.editor.text() == text, "console: a house is not placed where the player stands");
    let clear = tell(&mut g, &format!("place house small {} {} turn 90", x + 256.0 + 20.0, y));
    t.check(has(&clear, ": adds 1"), "console: and it is placed just beside him");
    let _ = tell(&mut g, "undo");

    // the seed's back over him
    stand(&mut g, 90000.0, 90000.0);
    let _ = tell(&mut g, &format!("remove house {} {}", o.x, o.y));
    let text = g.editor.text();
    stand(&mut g, o.x, o.y);
    let kept = tell(&mut g, "undo");
    let same = g.editor.text() == text && things::houses_within(&mut g.world, o.x, o.y, 1.0).len() == 0;
    stand(&mut g, o.x + 900.0, o.y);
    let gave = tell(&mut g, "undo");
    t.check(kept == STEP_BACK && same && gave.starts_with("undone: remove house"), "console: nor does undo put one back over him");

    // the car he drives, put far from where the figure stood: a frame takes the figure with it
    let (x, y) = (90000.0, 91500.0);
    stand(&mut g, x, y - 5000.0);
    g.world.stream(chunk_of(x), chunk_of(y), 2, 0);
    if let Some(c) = g.cars.as_mut() {
        c.put_driven(&g.world, x, y, 0.0, 0, 0);
    }
    g.update(&fang::host::Input::idle(1.0 / 30.0));
    let with_it = g.driving() && (g.ch.x - x).abs() < 1.0 && (g.ch.y - y).abs() < 1.0;
    let driven = tell(&mut g, &format!("place house small {} {} turn 0", x + 208.0 + 60.0, y));
    let far = tell(&mut g, &format!("place house small {} {} turn 0", x + 208.0 + 130.0, y));
    t.check(with_it && driven == STEP_BACK && has(&far, ": adds 1"), "console: the car he drives counts as the player");
    let _ = tell(&mut g, "undo");

    // the car he left: out of the new house's way
    if let Some(c) = g.cars.as_mut() {
        c.abandon(&mut g.world);
    }
    stand(&mut g, 90000.0, 90000.0);
    let cars = |g: &mut Game| {
        g.world.stream(chunk_of(x), chunk_of(y), 2, 0);
        if let Some(c) = g.cars.as_mut() {
            for _i in 0..200 {
                c.stream(&mut g.world, chunk_of(x), chunk_of(y));
            }
        }
        let mut out = Vec::new();
        for c in g.world.slots.iter() {
            for o in c.obs.iter() {
                if c.live && o.kind == KIND_CAR && (o.x - x).abs() < 900.0 && (o.y - y).abs() < 900.0 {
                    out.push((o.x, o.y));
                }
            }
        }
        out
    };
    let before = cars(&mut g);
    let said = tell(&mut g, &format!("place house large {} {}", x, y));
    let after = cars(&mut g);
    let p = placing(&last_line(&g));
    let out = after.iter().all(|c| p.from_footprint(c.0, c.1) > 90.0);
    t.check(has(&said, ": adds 1") && before.iter().any(|c| c.0 == x && c.1 == y) && out && after.len() == before.len() && after.len() > 0, "console: the car he left goes beside a house placed over it");
}

// Animals do not walk out of a house, so they are put out of it.
fn animals(t: &mut Tally) {
    let mut g = crate::things::grid_game();
    g.world.set_rich(true);
    g.enable_survival();
    if let Some(s) = g.survival.as_mut() {
        s.wildlife.set_on(true); // (the game has none for now)
    }
    for _i in 0..300 {
        let raw = fang::host::Input::idle(1.0 / 30.0);
        g.update(&raw);
        g.update_horde(&raw);
    }
    let (px, py) = (g.ch.x, g.ch.y);
    let found = g.survival.as_ref().and_then(|s| s.wildlife.animals.iter().find(|a| (a.x - px).abs() + (a.y - py).abs() > 900.0).map(|a| (a.x, a.y)));
    let (x, y) = match found {
        Some(v) => v,
        None => {
            t.check(false, "console: an animal away from the player");
            return;
        }
    };
    let said = tell(&mut g, &format!("place house large {} {} turn 90", x, y));
    let p = placing(&large(x, y));
    let out = g.survival.as_ref().map(|s| s.wildlife.animals.iter().all(|a| p.from_footprint(a.x, a.y) > 20.0)) == Some(true);
    t.check(has(&said, ": adds 1") && out, &format!("console: an animal under a new house is put beside it: {}", said));
}

fn aimed_house(g: &Game, o: &Obstacle) -> bool {
    g.pointer.frame().map(|h| h.kind == edits::HOUSE && h.x == o.x && h.y == o.y) == Some(true)
}

fn aiming(t: &mut Tally) {
    let mut g = game(false);
    let o = match seen_house(&mut g) {
        Some(o) => o,
        None => {
            t.check(false, "pointer: a house to look at");
            return;
        }
    };
    press(&mut g, KEY_F2);
    let (eye, to) = beside(&o, 600.0);
    camera(&mut g, eye, to);
    settle(&mut g);
    let m = ((o.x - eye[0]).abs() * 0.03).round();
    let corners = g.pointer.frame_box().map(|b| b.iter().all(|c| inside(&o, c[0], c[1], 1.0))) == Some(true);
    t.check(aimed_house(&g, &o) && corners && g.pointer.label() == format!("house, {} m, of the seed: right button removes it", m), &format!("pointer: aimed at a wall it is the house, framed by its box: {}", g.pointer.label()));
    let (eye, to) = above(&o);
    camera(&mut g, eye, to);
    settle(&mut g);
    t.check(aimed_house(&g, &o), "pointer: and aimed at its roof");

    // a thing before the wall comes first
    let (eye, to) = beside(&o, o.reach() + 300.0);
    let (rx, ry) = (o.x + o.reach() + 40.0, o.y);
    let _ = tell(&mut g, &format!("place rock {} {} size 2", rx, ry));
    let z = ground(&mut g, rx, ry);
    camera(&mut g, eye, [rx, ry, z + 8.0]);
    settle(&mut g);
    t.check(g.pointer.frame().map(|h| h.kind) == Some(edits::ROCK), "pointer: a thing before the wall comes first");
    let _ = to;
    let _ = tell(&mut g, "undo");

    // from inside
    let eye = [o.x, o.y, o.z0 + 110.0];
    camera(&mut g, eye, [o.x + 30.0, o.y, o.z0]);
    settle(&mut g);
    stand(&mut g, o.x, o.y);
    let text = g.editor.text();
    let seen = aimed_house(&g, &o);
    right(&mut g);
    t.check(seen && answer(&g) == STEP_BACK && g.editor.text() == text, "pointer: from inside, the floor is the house, and the right button does not take it from under him");
    stand(&mut g, 90000.0, 90000.0);
    settle(&mut g);
    right(&mut g);
    t.check(answer(&g) == STEP_BACK && g.editor.text() == text, "pointer: nor from round a flying camera");
    let (out, to) = beside(&o, 600.0);
    camera(&mut g, out, to);
    settle(&mut g);
    right(&mut g);
    let took = has(&answer(&g), &format!("remove house {} {}: takes 1", o.x.round(), o.y.round()));
    press(&mut g, KEY_Z);
    t.check(took && g.editor.text() == text, "pointer: from outside the right button takes it, and Z gives it back");

    // the open house: its walls, from inside
    let mut g = game(false);
    g.enable_houses();
    let (cx, cy) = (chunk_of(o.x), chunk_of(o.y));
    g.world.stream(cx, cy, 2, 2);
    for _i in 0..4000 {
        g.world.prefetch_house(cx, cy);
        let _ = g.world.build_next(cx, cy);
    }
    let floor = g.world.get(cx, cy).and_then(|i| g.world.slots[i].open.iter().find(|h| h.spec.lcx == o.lot_x && h.spec.lcy == o.lot_y).map(|h| h.floor_z(0)));
    let floor = match floor {
        Some(v) => v,
        None => {
            t.check(false, "pointer: the house built with rooms");
            return;
        }
    };
    press(&mut g, KEY_F2);
    stand(&mut g, o.x, o.y);
    g.ch.z = floor;
    let mut walls = 0;
    for k in 0..4 {
        let a = (k as f64) * 1.5707963267948966;
        camera(&mut g, [o.x, o.y, floor + 50.0], [o.x + 100.0 * a.cos(), o.y + 100.0 * a.sin(), floor + 45.0]);
        settle(&mut g);
        if aimed_house(&g, &o) {
            walls += 1;
        }
    }
    let text = g.editor.text();
    right(&mut g);
    t.check(walls >= 3 && answer(&g) == STEP_BACK && g.editor.text() == text, &format!("pointer: inside an open house its walls are the house ({} of 4 ways)", walls));
}

fn in_hand(t: &mut Tally) {
    let mut g = game(false);
    let spots = crate::pointer::open_ground(&mut g, 4);
    if spots.len() != 4 {
        t.check(false, "pointer: open ground near the start town");
        return;
    }
    let (x, y) = spots[3];
    press(&mut g, KEY_F2);
    take_in_hand(&mut g, "house large");
    let levels = g.world.cache.levels.len();
    at_ground(&mut g, x, y);
    let start = format!("place house large {} {} turn 0", x, y);
    let dark = g.pointer.ghost().map(|b| b.0.mats.iter().all(|m| m & MAT_LIT == 0)) == Some(true);
    t.check(g.pointer.would() == start && dark && g.world.cache.levels.len() == levels, &format!("pointer: a house in the hand stands where one aims, no window lit, no level kept: {}", g.pointer.would()));
    press(&mut g, KEY_R);
    press(&mut g, KEY_G);
    press(&mut g, KEY_G);
    press(&mut g, KEY_COMMA);
    wheel(&mut g, 0, 2);
    let line = format!("place house large {} {} turn 30 storeys 3 walls 1 roof 2", x, y);
    let held = g.pointer.held() == "in hand: house large, 3 storeys, wall colour 2, roof colour 3, turned 30";
    t.check(g.pointer.would() == line && held && g.pointer.hints().contains(&"storeys"), &format!("pointer: R the walls, G the roof, the comma the storeys, the wheel the turn: {}", g.pointer.would()));
    press(&mut g, KEY_COMMA);
    let one = has(g.pointer.would(), "storeys 1");
    press(&mut g, KEY_COMMA);
    let two = !has(g.pointer.would(), "storeys");
    press(&mut g, KEY_COMMA);
    press(&mut g, KEY_R);
    press(&mut g, KEY_R);
    press(&mut g, KEY_R);
    press(&mut g, KEY_G);
    press(&mut g, KEY_G);
    t.check(one && two && g.pointer.would() == format!("place house large {} {} turn 30 storeys 3", x, y), "pointer: the storeys go round 1, 2, 3 and the colours round the four");
    press(&mut g, KEY_R);
    press(&mut g, KEY_G);
    let line = String::from(g.pointer.would());
    left(&mut g);
    t.check(has(&answer(&g), &format!("{}: adds 1", line)) && last_line(&g) == line, &format!("pointer: left places it: {}", answer(&g)));

    // picked up, moved, put back by Z
    empty_hand(&mut g);
    let z = ground(&mut g, x, y);
    camera(&mut g, [x + 40.0, y, z + 1400.0], [x, y, z]);
    settle(&mut g);
    let m = 1;
    let says = g.pointer.label().starts_with("house large, ") && g.pointer.label().ends_with(" m, placed: left button moves it, right removes it") && m == 1;
    t.check(says, &format!("pointer: a placed house says so: {}", g.pointer.label()));
    let text = g.editor.text();
    left(&mut g);
    let moving = g.pointer.held() == "moving: house large, 3 storeys, wall colour 2, roof colour 2" && g.editor.text() == text;
    let through = g.pointer.would().starts_with("place house large ") && g.pointer.ghost().is_some();
    let (x2, y2) = spots[1];
    at_ground(&mut g, x2, y2);
    let line = format!("place house large {} {} turn 30 storeys 3 walls 1 roof 1", x2, y2);
    let would = g.pointer.would() == line;
    left(&mut g);
    let moved = has(&answer(&g), &format!("moved from {} {}", x, y)) && last_line(&g) == line && g.pointer.held() == "";
    press(&mut g, KEY_Z);
    t.check(moving && through && would && moved && g.editor.text() == text, "pointer: a placed house is picked up, seen through where it stood, moved with its whole look, and put back by Z");
    let _ = tell(&mut g, "undo");

    let (x3, y3) = spots[2];
    let _ = tell(&mut g, &format!("place house small {} {} turn 37 walls 3 shape flat door right", x3, y3));
    let z = ground(&mut g, x3, y3);
    camera(&mut g, [x3 + 40.0, y3, z + 1400.0], [x3, y3, z]);
    settle(&mut g);
    left(&mut g);
    at_ground(&mut g, x2, y2);
    left(&mut g);
    t.check(last_line(&g) == format!("place house small {} {} turn 37 walls 3 shape flat door right", x2, y2), &format!("pointer: moved, it keeps its turn, shape and door: {}", last_line(&g)));
    let _ = tell(&mut g, "undo");

    // inside it: neither picked up nor placed over
    camera(&mut g, [x3 + 40.0, y3, z + 1400.0], [x3, y3, z]);
    settle(&mut g);
    stand(&mut g, x3, y3);
    left(&mut g);
    let held = g.pointer.held() == "" && answer(&g) == STEP_BACK;
    stand(&mut g, x2, y2);
    take_in_hand(&mut g, "house small");
    at_ground(&mut g, x2, y2);
    let text = g.editor.text();
    let ghost = g.pointer.ghost().is_some();
    left(&mut g);
    t.check(held && ghost && answer(&g) == STEP_BACK && g.editor.text() == text, "pointer: he is not shut in by a click, nor is the house he is in picked up");
    stand(&mut g, 90000.0, 90000.0);

    // at another house
    let (hx, hy) = (90000.0, 93000.0);
    let _ = tell(&mut g, &format!("place house small {} {}", hx, hy));
    let z = ground(&mut g, hx, hy);
    camera(&mut g, [hx + 1200.0, hy, z + 130.0], [hx, hy, z + 60.0]);
    settle(&mut g);
    let line = String::from(g.pointer.would());
    let free = line.len() > 0 && {
        let p = placing(&line);
        p.x > hx + 200.0 && !on_another(&mut g, &p)
    };
    t.check(free, &format!("pointer: aimed at another house it stands before it with its whole size free: {}", line));
}

// The map shows the houses as the edits leave them, also while it is open: in both zooms that have houses.
fn map(t: &mut Tally) {
    let mut g = game(false);
    let o = match seen_house(&mut g) {
        Some(o) => o,
        None => {
            t.check(false, "map: a house near the start town");
            return;
        }
    };
    let bake = |baker: &mut Baker, g: &mut Game, zoom: usize| {
        for _i in 0..20000 {
            baker.step(&mut g.world, o.x, o.y, zoom);
            if baker.finished() {
                break;
            }
        }
    };
    // (the houses on the map, gone and placed)
    let count = |baker: &Baker, zoom: usize| match baker.shown(o.x, o.y, zoom) {
        Some(s) => (s.houses.len(), s.houses.iter().filter(|h| h.gone).count(), s.placed.len()),
        None => (0, 0, 0),
    };
    for zoom in 0..2 {
        let mut baker = Baker::new();
        bake(&mut baker, &mut g, zoom);
        let plain = count(&baker, zoom);
        let _ = tell(&mut g, &format!("place house medium {} {}", o.x + 2000.0, o.y));
        baker.step(&mut g.world, o.x, o.y, zoom);
        let one = count(&baker, zoom);
        let _ = tell(&mut g, &format!("remove house {} {}", o.x, o.y));
        baker.step(&mut g.world, o.x, o.y, zoom);
        let two = count(&baker, zoom);
        let mut fresh = Baker::new();
        bake(&mut fresh, &mut g, zoom);
        let anew = count(&fresh, zoom);
        let _ = tell(&mut g, "undo");
        let _ = tell(&mut g, "undo");
        baker.step(&mut g.world, o.x, o.y, zoom);
        let back = count(&baker, zoom);
        t.check(plain.0 > 10 && plain.1 == 0 && plain.2 == 0 && one == (plain.0, 0, 1) && two == (plain.0, 1, 1) && anew == two && back == plain, &format!("map, zoom {}: an open map follows a house placed, removed and undone, and is as one made anew ({:?} {:?} {:?})", zoom, plain, two, back));
    }
}

// What stays: named, and taken by no command and no click.
fn fixed(t: &mut Tally) {
    let mut g = game(false);
    // (the airfield is one of the world with the mountain layer)
    g.world.set_relief(true);
    g.world.set_airfield(true);
    let (seed, cx, cy) = (g.world.seed, chunk_of(1589222.0), chunk_of(-210554.0));
    let mut lots = Vec::new();
    for dy in -12..13 {
        for dx in -12..13 {
            let ctx = Ctx::new(&seed, &mut g.world.cache, cx + dx, cy + dy);
            airfield::add_lots(&ctx, cx + dx, cy + dy, &mut lots);
        }
    }
    let hangar = lots.iter().find(|s| s.civic == sites::HANGAR).map(|s| house_centre(s));
    let tower = lots.iter().find(|s| s.civic == sites::CONTROL).map(|s| house_centre(s));
    g.world.seed.civic = true;
    let post = crate::houses::outpost(&mut g.world).map(|h| house_centre(&h.0));
    g.world.seed.civic = false;
    let (hangar, tower, post) = match (hangar, tower, post) {
        (Some(a), Some(b), Some(c)) => (a, b, c),
        _ => {
            t.check(false, "stays: an airfield's hangar and tower and an outpost's building");
            return;
        }
    };
    // in a world without public buildings there is no outpost to speak of
    let none = tell(&mut g, &format!("remove house {} {}", post.0.round(), post.1.round()));
    t.check(has(&none, "takes nothing, no line added; ") && !has(&none, "stays"), &format!("stays: no outpost in a world without public buildings: {}", none));
    g.world.seed.civic = true;
    g.world.set_seed(SEEDS[0], 0);
    press(&mut g, KEY_F2);
    for (name, at) in [("a hangar", hangar), ("a control tower", tower), ("an outpost's building", post)] {
        let z = ground(&mut g, at.0, at.1);
        let (eye, to) = ([at.0 + 60.0, at.1, z + 1800.0], [at.0, at.1, z]);
        let what = say(&mut g, "what", eye, to);
        let typed = tell(&mut g, &format!("remove house {} {}", at.0.round(), at.1.round()));
        let looked = say(&mut g, "remove", eye, to);
        camera(&mut g, eye, to);
        settle(&mut g);
        let label = String::from(g.pointer.label());
        right(&mut g);
        let click = answer(&g);
        let named = what.starts_with("a building at ") && what.ends_with("it stays") && label.starts_with("a building that stays, ");
        let kept = has(&typed, "an outpost's building, hangar or tower stays") && has(&looked, "stays") && has(&click, "stays") && g.editor.text() == "";
        if !(named && kept) {
            println!("  what: {} / typed: {} / looked: {} / label: {} / click: {}", what, typed, looked, label, click);
        }
        t.check(named && kept, &format!("stays: {} is named, and neither a command nor a click takes it", name));
    }
    // a house in the hand stands before one too
    let z = ground(&mut g, hangar.0, hangar.1);
    take_in_hand(&mut g, "house small");
    camera(&mut g, [hangar.0 + 2200.0, hangar.1, z + 150.0], [hangar.0, hangar.1, z + 80.0]);
    settle(&mut g);
    let line = String::from(g.pointer.would());
    let free = line.len() > 0 && {
        let p = placing(&line);
        !on_another(&mut g, &p)
    };
    t.check(free, &format!("stays: aimed at a hangar, a house in the hand stands before it: {} {}", line, g.pointer.label()));
}

pub fn run(t: &mut Tally) {
    fixed(t);
    console(t);
    in_the_way(t);
    animals(t);
    aiming(t);
    in_hand(t);
    map(t);
}
