// Edit mode (worldlib::pointer), driven with scripted `Input`s and no renderer: every cell of the table in docs/design/edits.md ("Edit
// mode: aim and click"), every bullet under it, and that the ghost's triangles are those the chunk, or the cars' group, gets when the
// thing is put down. Mostly without the game's update, so that the view is exactly the camera as it is put.

use fang::batch::Batch;
use worldlib::mats::{MAT_GROUND, MAT_LIT};
use fang::host::{Input, BUTTON_LEFT, BUTTON_RIGHT, KEY_BRAKE, KEY_CTRL, KEY_E, KEY_F2, KEY_I, KEY_Q, KEY_R, KEY_UP, KEY_Z};
use worldgen::edits;
use worldgen::terrain::Ctx;
use worldlib::editor;
use worldlib::game::Game;
use worldlib::pointer::{self, LIST};
use worldlib::scatter;
use worldlib::things::{Chunks, Thing};

use crate::trees::lone;
use crate::Tally;

const DT: f32 = 1.0 / 30.0;

fn has(s: &str, part: &str) -> bool {
    s.find(part).is_some()
}

fn game(cars: bool, rich: bool) -> Game {
    let mut g = crate::things::grid_game();
    g.world.set_rich(rich);
    if cars {
        g.enable_cars();
    }
    g
}

// One frame as a host has it, but for the game's own update: the mode's keys, then what the view looks at. The input that the game
// would get.
pub fn step(g: &mut Game, keys: u64, buttons: u8, wheel: i32) -> Input {
    let raw = Input { keys: keys, dt: DT, buttons: buttons, dx: 0, dy: 0, wheel: wheel };
    let out = pointer::keys(g, &raw);
    pointer::aim(g);
    out
}

// Idle frames until the aim has its answer (a listing a frame).
pub fn settle(g: &mut Game) {
    for _i in 0..60 {
        step(g, 0, 0, 0);
        if !g.pointer.on || g.pointer.aimed() {
            break;
        }
    }
}

pub fn press(g: &mut Game, key: u64) {
    step(g, key, 0, 0);
    settle(g);
}

pub fn left(g: &mut Game) {
    step(g, 0, BUTTON_LEFT, 0);
    settle(g);
}

pub fn right(g: &mut Game) {
    step(g, 0, BUTTON_RIGHT, 0);
    settle(g);
}

pub fn wheel(g: &mut Game, keys: u64, n: i32) {
    step(g, keys, 0, n);
    settle(g);
}

pub fn ground(g: &mut Game, x: f64, y: f64) -> f64 {
    g.world.stream(edits::chunk_of(x), edits::chunk_of(y), 1, 0);
    g.world.surface(x, y)
}

// The camera at `eye`, looking at `to`, with the ground round both there.
pub fn camera(g: &mut Game, eye: [f64; 3], to: [f64; 3]) {
    let (dx, dy, dz) = (to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]);
    g.cam.x = eye[0];
    g.cam.y = eye[1];
    g.cam.alt = eye[2];
    g.cam.yaw = (-dx).atan2(-dy) as f32;
    g.cam.pitch = dz.atan2((dx * dx + dy * dy).sqrt()) as f32;
    g.world.stream(edits::chunk_of(to[0]), edits::chunk_of(to[1]), 1, 0);
}

// Look at the ground of (x, y) from 300 east of it and 600 above.
pub fn at_ground(g: &mut Game, x: f64, y: f64) {
    let h = ground(g, x, y);
    camera(g, [x + 300.0, y, h + 600.0], [x, y, h]);
    settle(g);
}

// Straight down on a thing.
fn on_thing(g: &mut Game, t: &Thing) {
    camera(g, [t.x, t.y, t.top + 200.0], [t.x, t.y, t.z0]);
    settle(g);
}

// The console's answer to a command from where the game looks, in another game.
fn console(g: &Game, h: &mut Game, line: &str) -> String {
    let (eye, dir) = g.view();
    match editor::command(h, line, eye, dir) {
        Some(said) => said[0].clone(),
        None => String::from("(not the editor's)"),
    }
}

pub fn answer(g: &Game) -> String {
    String::from(g.pointer.answer().unwrap_or(""))
}

// The hand on the thing of the list called `name`, from an empty one.
pub fn take_in_hand(g: &mut Game, name: &str) -> bool {
    for _i in 0..LIST.len() + 1 {
        press(g, KEY_E);
        if g.pointer.held() == format!("in hand: {}", name) || has(&g.pointer.held(), &format!("in hand: {},", name)) {
            return true;
        }
    }
    false
}

pub fn empty_hand(g: &mut Game) {
    if g.pointer.held().len() > 0 {
        right(g);
    }
}

// Places near the start town with nothing within 150 of them, at least 600 apart.
pub fn open_ground(g: &mut Game, n: usize) -> Vec<(f64, f64)> {
    let mut chunks = Chunks::new();
    let mut out = Vec::new();
    for cy in -12..8 {
        for cx in -8..10 {
            let (x, y) = ((cx as f64) * 1000.0 + 500.0, (cy as f64) * 1000.0 + 500.0);
            if out.len() < n && chunks.within(&mut g.world, edits::ALL, x, y, 150.0).len() == 0 {
                out.push((x, y));
            }
        }
    }
    out
}

fn empty_handed(t: &mut Tally) {
    let mut g = game(true, true);
    let mut h = game(true, true);
    let mut find = Chunks::new();
    let found = (lone(&mut find, &mut g.world, edits::TREE), lone(&mut find, &mut g.world, edits::ROCK), lone(&mut find, &mut g.world, edits::SHED));
    let spots = open_ground(&mut g, 2);
    let (tree, rock, shed) = match found {
        (Some(a), Some(b), Some(c)) if spots.len() == 2 => (a, b, c),
        _ => {
            t.check(false, "pointer: a lone tree, rock and shed and open ground near the start town");
            return;
        }
    };
    press(&mut g, KEY_F2);
    on_thing(&mut g, &tree);
    let seen = g.pointer.frame();
    let label = String::from(g.pointer.label());
    t.check(g.pointer.on && seen.map(|s| s.x == tree.x && s.y == tree.y) == Some(true) && label == "tree, 0 m, of the seed: right button removes it" && g.pointer.hints()[0] == "Right" && g.pointer.ghost().is_none(), "pointer: F2, empty hand: a frame round the thing aimed at, its name, distance and origin");
    left(&mut g);
    wheel(&mut g, 0, 1);
    press(&mut g, KEY_R);
    t.check(g.editor.text() == "" && g.pointer.held() == "" && g.pointer.answer().is_none(), "pointer: empty hand: left, the wheel and R do nothing to a thing of the seed");
    let would = console(&g, &mut h, "remove");
    right(&mut g);
    let text = g.editor.text();
    t.check(answer(&g) == would && text == h.editor.text() && has(&text, &format!("remove tree {} {}\n", tree.x.round(), tree.y.round())), "pointer: empty hand: right removes the thing: the line and the answer of the console's remove");
    on_thing(&mut g, &rock);
    let before = g.editor.unsaved();
    press(&mut g, KEY_Z);
    let back = g.editor.text() != text && g.editor.unsaved() + 1 == before;
    on_thing(&mut g, &tree);
    t.check(back && g.pointer.frame().map(|s| s.x == tree.x) == Some(true) && has(&answer(&g), "undone: remove tree"), "pointer: Z takes back the last change");

    // a placed thing: picked up, moved, taken out
    let (x, y) = spots[0];
    let (x2, y2) = spots[1];
    let _ = console(&g, &mut h, "undo");
    for w in [&mut g, &mut h] {
        let _ = editor::command(w, &format!("place lamp {} {} turn 180   # by the road", x, y), [x, y, 3000.0], [0.0, 0.1, -1.0]);
    }
    let h0 = ground(&mut g, x, y);
    let lamp = Thing { kind: edits::LAMP, x: x, y: y, cx: 0, cy: 0, n: 0, r: 10.0, z0: h0, top: h0 + 165.0 };
    on_thing(&mut g, &lamp);
    t.check(has(g.pointer.label(), "lamp, 0 m, placed: left button moves it") && g.pointer.hints()[0] == "Left", "pointer: a placed thing says so");
    // (a comment is the line's own: written by hand here, as a file would have it)
    let written = g.editor.text().replace(&format!("turn 180\n"), "turn 180 # by the road\n");
    g.editor.open("", &written);
    let _ = editor::command(&mut g, &format!("place rock {} {}", x2 + 250.0, y2), [x, y, 3000.0], [0.0, 0.1, -1.0]);
    on_thing(&mut g, &lamp);
    let text = g.editor.text();
    left(&mut g);
    t.check(g.pointer.held() == "moving: lamp" && g.editor.text() == text && g.pointer.frame().is_none(), "pointer: left on a placed thing picks it up, and the text stays as it is until it is put down");
    at_ground(&mut g, x2, y2);
    let line = String::from(g.pointer.would());
    left(&mut g);
    let moved = g.editor.text();
    let replaced = text.replace(&format!("place lamp {} {} turn 180 # by the road", x, y), &format!("{} # by the road", line));
    t.check(line == format!("place lamp {} {} turn 180", x2, y2) && moved == replaced && moved != text && g.pointer.held() == "" && has(&answer(&g), &format!(": moved from {} {}", x, y)), "pointer: put down, its line is replaced where it stands, its turn kept, and the hand is empty");
    press(&mut g, KEY_Z);
    t.check(g.editor.text() == text, "pointer: one undo brings a moved thing back");
    on_thing(&mut g, &lamp);
    left(&mut g);
    at_ground(&mut g, x2, y2);
    wheel(&mut g, 0, -1);
    t.check(has(g.pointer.would(), "turn 165") && g.pointer.held() == "moving: lamp, turned 345", "pointer: the wheel turns a thing being moved from how it stood");
    right(&mut g);
    t.check(g.pointer.held() == "" && g.editor.text() == text, "pointer: right empties the hand, a moved thing stays where it was");
    on_thing(&mut g, &lamp);
    left(&mut g);
    press(&mut g, KEY_Z);
    t.check(g.pointer.held() == "" && g.editor.text() != text, "pointer: Z while moving lets go of the thing");
    on_thing(&mut g, &lamp);
    left(&mut g);
    let held = g.pointer.held();
    let _ = editor::command(&mut g, &format!("place rock {} {}", x2 - 250.0, y2), [x, y, 3000.0], [0.0, 0.1, -1.0]);
    settle(&mut g);
    t.check(held == "moving: lamp" && g.pointer.held() == "", "pointer: a typed command lets go of a thing being moved");
    on_thing(&mut g, &lamp);
    let text = g.editor.text();
    left(&mut g);
    press(&mut g, KEY_F2);
    t.check(!g.pointer.on && g.editor.text() == text && g.pointer.held() == "" && g.pointer.frame().is_none() && g.pointer.answer().is_none(), "pointer: leaving the mode loses nothing; off, there is nothing to see");
    press(&mut g, KEY_F2);
    on_thing(&mut g, &lamp);
    right(&mut g);
    t.check(has(&answer(&g), "line taken out") && !has(&g.editor.text(), &format!("place lamp {} {}", x, y)), "pointer: right on a placed thing takes its line out");
    on_thing(&mut g, &shed);
    let nothing = {
        at_ground(&mut g, x, y);
        right(&mut g);
        answer(&g)
    };
    t.check(has(&nothing, "nothing there to remove; the nearest"), "pointer: right on bare ground says so and names the nearest");

    // the list
    empty_hand(&mut g);
    at_ground(&mut g, x, y);
    press(&mut g, KEY_Q);
    let last = g.pointer.held();
    press(&mut g, KEY_E);
    let past = g.pointer.held();
    press(&mut g, KEY_E);
    let first = g.pointer.held();
    press(&mut g, KEY_Q);
    let before = g.pointer.held();
    let mut n = 0;
    for _i in 0..LIST.len() {
        press(&mut g, KEY_E);
        if g.pointer.held() == format!("in hand: {}", LIST[n]) || has(&g.pointer.held(), &format!("in hand: {},", LIST[n])) {
            n += 1;
        }
    }
    t.check(last.starts_with("in hand: house large, 2 storeys") && past == "" && first == "in hand: tree pine" && before == "" && n == LIST.len(), "pointer: Q and E take the last or the first of the list, step along it, and past the ends the hand is empty");
    let mut bare = game(false, false);
    press(&mut bare, KEY_F2);
    let mut names = Vec::new();
    for _i in 0..11 {
        press(&mut bare, KEY_E);
        names.push(bare.pointer.held());
    }
    let houses = names[6].starts_with("in hand: house small, 1 storey,") && names[8].starts_with("in hand: house large, 2 storeys,");
    t.check(names[5] == "in hand: rock" && houses && names[9] == "" && names[10] == "in hand: tree pine", "pointer: without cars and the richer look their things are not in the list, and the houses are");
}

fn with_a_thing(t: &mut Tally) {
    let mut g = game(true, true);
    let mut h = game(true, true);
    let spots = open_ground(&mut g, 3);
    if spots.len() != 3 {
        t.check(false, "pointer: open ground near the start town");
        return;
    }
    let (x, y) = spots[0];
    press(&mut g, KEY_F2);
    take_in_hand(&mut g, "bench");
    at_ground(&mut g, x, y);
    let line = String::from(g.pointer.would());
    t.check(line == format!("place bench {} {} turn 0", x, y) && g.pointer.ghost().is_some() && g.pointer.frame().is_none() && g.pointer.label() == "", "pointer: with a thing: the thing itself where it would stand, and nothing is aimed at");
    // from the north-east, a little more east than north: the nearest 15 degrees
    let h0 = ground(&mut g, x, y);
    camera(&mut g, [x + 300.0, y - 200.0, h0 + 600.0], [x, y, h0]);
    settle(&mut g);
    let faces = has(g.pointer.would(), "turn 330");
    wheel(&mut g, 0, 1);
    let turned = has(g.pointer.would(), "turn 345") && has(&g.pointer.held(), "turned 15");
    wheel(&mut g, 0, -2);
    let back = has(g.pointer.would(), "turn 315") && has(&g.pointer.held(), "turned 345");
    at_ground(&mut g, x, y);
    t.check(faces && turned && back && has(g.pointer.would(), "turn 345"), "pointer: it faces you to 15 degrees; the wheel adds to that, and what it added stays");
    wheel(&mut g, 0, 1);
    let line = String::from(g.pointer.would());
    let would = console(&g, &mut h, &line);
    left(&mut g);
    t.check(answer(&g) == would && g.editor.text() == h.editor.text() && g.pointer.held() == "in hand: bench", "pointer: left puts it there, as the console's place does, and the hand keeps one more");
    press(&mut g, KEY_Z);
    t.check(g.editor.text() == "world dead-signal grid\n" || g.editor.text() == "", "pointer: Z with a thing in the hand takes back the last change");
    press(&mut g, KEY_E);
    t.check(g.pointer.held() == "in hand: hydrant" && has(g.pointer.would(), "turn 0"), "pointer: another thing is taken without the turn that was added");
    empty_hand(&mut g);
    t.check(g.pointer.held() == "" && g.pointer.would() == "" && g.pointer.ghost().is_none(), "pointer: right empties the hand");

    // the size of a tree or rock
    take_in_hand(&mut g, "rock");
    at_ground(&mut g, x, y);
    wheel(&mut g, 0, 1);
    let plain = g.pointer.held() == "in hand: rock";
    wheel(&mut g, KEY_CTRL, 3);
    let bigger = has(g.pointer.would(), "size 1.3");
    wheel(&mut g, KEY_CTRL, 20);
    let most = has(g.pointer.would(), "size 2");
    wheel(&mut g, KEY_CTRL, -30);
    let least = has(g.pointer.would(), "size 0.5");
    let keeps = {
        left(&mut g);
        has(&g.editor.text(), &format!("place rock {} {} size 0.5", x, y)) && g.pointer.held() == "in hand: rock, size 0.5"
    };
    t.check(plain && bigger && most && least && keeps, "pointer: with Ctrl the wheel changes a rock's size by tenths, 0.5 to 2; without, a rock does not turn");

    // a car's paint
    empty_hand(&mut g);
    take_in_hand(&mut g, "car pickup");
    let (x2, y2) = spots[1];
    at_ground(&mut g, x2, y2);
    wheel(&mut g, KEY_CTRL, 1);
    let no_size = !has(g.pointer.would(), "size") && has(g.pointer.would(), "turn 0");
    press(&mut g, KEY_R);
    let one = has(g.pointer.would(), "paint 1") && g.pointer.held() == "in hand: car pickup, colour 2";
    let mut n = 0;
    while n < 20 && has(g.pointer.would(), "paint") {
        press(&mut g, KEY_R);
        n += 1;
    }
    t.check(no_size && one && n == worldlib::carmodel::PAINTS - 1, "pointer: R gives a car the next colour, round and round; Ctrl leaves it as it is");

    // what a click does is what the last picture showed
    let shown = String::from(g.pointer.would());
    g.cam.y += 200.0;
    step(&mut g, 0, BUTTON_LEFT, 0);
    t.check(has(&g.editor.text(), &shown) && shown.len() > 0, "pointer: a click does what the last picture showed, though the view has moved");
    settle(&mut g);

    // no place
    empty_hand(&mut g);
    take_in_hand(&mut g, "bin");
    let h0 = ground(&mut g, x, y);
    camera(&mut g, [x, y, h0 + 500.0], [x + 100.0, y, h0 + 600.0]);
    settle(&mut g);
    let sky = g.pointer.label() == "you are looking at the sky" && g.pointer.ghost().is_none() && g.pointer.would() == "";
    let text = g.editor.text();
    left(&mut g);
    let unchanged = g.editor.text() == text && answer(&g) == "you are looking at the sky";
    camera(&mut g, [x, y, h0 + 2000.0], [x + 5000.0, y, h0]);
    settle(&mut g);
    let far = has(g.pointer.label(), "too far") && g.pointer.ghost().is_none();
    camera(&mut g, [x, y, h0 + 2000.0], [x + 1800.0, y, h0]);
    settle(&mut g);
    let near = g.pointer.would().len() > 0 && g.pointer.ghost().is_some();
    t.check(sky && unchanged && far && near, "pointer: the sky and what is too far have no ghost, the label says why; 3000 is reached");
    let mut house = None;
    let mut chunks = Chunks::new();
    for cy in -4..2 {
        for cx in -2..4 {
            let i = chunks.get(&mut g.world, cx, cy);
            for o in chunks.list[i].houses.iter() {
                if house.is_none() && edits::chunk_of(o.x) == cx && o.house {
                    house = Some(*o);
                }
            }
        }
    }
    let roof = match house {
        Some(o) => {
            camera(&mut g, [o.x, o.y, o.z0 + 900.0], [o.x, o.y, o.z0]);
            settle(&mut g);
            has(g.pointer.label(), "looking at a house: no room") && g.pointer.ghost().is_none()
        }
        None => false,
    };
    t.check(roof, "pointer: straight down on a roof there is no room, and it is said");

    // another world
    g.world.set_organic(true);
    at_ground(&mut g, x, y);
    let both = "the edits are for dead-signal grid, this is dead-signal organic";
    let said = has(g.pointer.label(), both) && g.pointer.ghost().is_none();
    let text = g.editor.text();
    left(&mut g);
    t.check(said && has(&answer(&g), both) && g.editor.text() == text, "pointer: in another world than the text's there is no ghost and a click says why");
}

// The buttons and keys: whose they are, and when they count.
fn input(t: &mut Tally) {
    let mut g = game(false, true);
    let spots = open_ground(&mut g, 1);
    if spots.is_empty() {
        t.check(false, "pointer: open ground near the start town");
        return;
    }
    let (x, y) = spots[0];
    let all = KEY_UP | KEY_E | KEY_Q | KEY_R | KEY_Z | KEY_BRAKE | KEY_CTRL;
    let same = |a: Input, keys: u64, buttons: u8, wheel: i32| a.keys == keys && a.buttons == buttons && a.wheel == wheel;
    let off = step(&mut g, all, 7, 2);
    let held = step(&mut g, all, 7, -1);
    t.check(same(off, all, 7, 2) && same(held, all, 7, -1) && g.editor.text() == "" && g.pointer.frame().is_none(), "pointer: off, the input is the game's as it was");
    step(&mut g, 0, 0, 0);
    // F2 with the left button, E and W down
    let on = step(&mut g, KEY_F2 | KEY_E | KEY_UP, BUTTON_LEFT, 0);
    t.check(g.pointer.on && same(on, KEY_UP, 0, 0) && g.pointer.held() == "", "pointer: on, the mode's keys, buttons and the wheel are not the game's; walking is");
    take_in_hand(&mut g, "tree pine");
    empty_hand(&mut g);
    step(&mut g, 0, 0, 0);
    let text = g.editor.text();
    take_in_hand(&mut g, "rock");
    at_ground(&mut g, x, y);
    // on again with the button down: it counts after it was let go
    press(&mut g, KEY_F2);
    step(&mut g, 0, BUTTON_LEFT, 0);
    step(&mut g, KEY_F2, BUTTON_LEFT, 0);
    step(&mut g, KEY_E, BUTTON_LEFT, 0);
    settle_holding(&mut g, BUTTON_LEFT);
    let waits = g.editor.text() == text && g.pointer.held() == "in hand: tree pine";
    step(&mut g, 0, 0, 0);
    settle(&mut g);
    left(&mut g);
    t.check(waits && g.editor.text() != text, "pointer: what is down when the mode goes on counts only after it was let go");
    step(&mut g, 0, 0, 0);
    let down = step(&mut g, KEY_F2 | KEY_E, BUTTON_RIGHT, 0);
    let still = step(&mut g, KEY_E, BUTTON_RIGHT, 0);
    let gone = step(&mut g, 0, 0, 0);
    let again = step(&mut g, KEY_E, BUTTON_RIGHT, 0);
    t.check(!g.pointer.on && same(down, 0, 0, 0) && same(still, 0, 0, 0) && same(gone, 0, 0, 0) && same(again, KEY_E, BUTTON_RIGHT, 0), "pointer: and when it goes off the game gets them only after they were let go");
    step(&mut g, 0, 0, 0);

    // the console
    press(&mut g, KEY_F2);
    take_in_hand(&mut g, "rock");
    at_ground(&mut g, x, y);
    g.pointer.console = true;
    let text = g.editor.text();
    let through = step(&mut g, KEY_E, BUTTON_LEFT, 1);
    step(&mut g, KEY_F2, 0, 0);
    let hidden = g.pointer.ghost().is_none() && g.pointer.frame().is_none() && !g.pointer.shows(&g);
    g.pointer.console = false;
    step(&mut g, 0, 0, 0);
    settle(&mut g);
    t.check(same(through, KEY_E, BUTTON_LEFT, 1) && hidden && g.editor.text() == text && g.pointer.on && g.pointer.ghost().is_some(), "pointer: while the console is open the mode does nothing and hides its ghost");

    // a window that looks round with the right button held
    empty_hand(&mut g);
    g.pointer.hold_right = true;
    take_in_hand(&mut g, "rock");
    let drag = |g: &mut Game, dx: i32| {
        for buttons in [BUTTON_RIGHT, BUTTON_RIGHT, 0] {
            let raw = Input { keys: 0, dt: DT, buttons: buttons, dx: dx, dy: 0, wheel: 0 };
            let _ = pointer::keys(g, &raw);
            pointer::aim(g);
        }
    };
    drag(&mut g, 3);
    let kept = g.pointer.held() == "in hand: rock";
    drag(&mut g, 1);
    t.check(kept && g.pointer.held() == "", "pointer: there a right click counts when it is let go without having moved more than 4 pixels");
    g.pointer.hold_right = false;

    // the answer goes after four seconds
    take_in_hand(&mut g, "rock");
    at_ground(&mut g, x, y);
    left(&mut g);
    let shown = g.pointer.answer().is_some();
    for _i in 0..(5 * 30) {
        step(&mut g, 0, 0, 0);
    }
    t.check(shown && g.pointer.answer().is_none(), "pointer: the last answer is there for four seconds");

    // one listing a frame
    let mut g = game(false, true);
    step(&mut g, KEY_F2, 0, 0);
    let h = ground(&mut g, x, y);
    camera(&mut g, [x + 2500.0, y, h + 900.0], [x, y, h]);
    let mut most = 0;
    let mut frames = 0;
    for _i in 0..60 {
        let before = g.editor.listed().list.len();
        step(&mut g, 0, 0, 0);
        most = most.max(g.editor.listed().list.len() - before);
        frames += 1;
        if g.pointer.aimed() {
            break;
        }
    }
    t.check(most == 1 && frames > 2 && g.pointer.aimed(), "pointer: at most one listing is built a frame, and there is no target until all are");
}

fn settle_holding(g: &mut Game, buttons: u8) {
    for _i in 0..60 {
        step(g, 0, buttons, 0);
        if g.pointer.aimed() {
            break;
        }
    }
}

// In survival, with the bag open, the mode does nothing.
fn bag(t: &mut Tally) {
    let mut g = crate::things::grid_game();
    g.world.set_rich(true);
    g.enable_survival();
    let frame = |g: &mut Game, keys: u64, buttons: u8| {
        let raw = Input { keys: keys, dt: DT, buttons: buttons, dx: 0, dy: 0, wheel: 0 };
        let out = pointer::keys(g, &raw);
        g.update(&out);
        g.update_horde(&out);
        pointer::aim(g);
        out
    };
    for _i in 0..5 {
        frame(&mut g, 0, 0);
    }
    frame(&mut g, KEY_F2, 0);
    let out = frame(&mut g, 0, BUTTON_LEFT);
    let stripped = out.buttons == 0;
    frame(&mut g, 0, 0);
    frame(&mut g, KEY_I, 0);
    frame(&mut g, 0, 0);
    let open = g.survival.as_ref().map(|s| s.ui_open()) == Some(true);
    let text = g.editor.text();
    let through = frame(&mut g, KEY_E, BUTTON_LEFT);
    let hidden = !g.pointer.shows(&g) && g.pointer.frame().is_none() && g.pointer.ghost().is_none();
    t.check(stripped && open && hidden && through.buttons == BUTTON_LEFT && through.keys == KEY_E && g.editor.text() == text && g.pointer.on, "pointer: in survival no click reaches the game; with the bag open the mode does nothing and shows nothing");
}

// ---- the ghost -----------------------------------------------------------------------------------------------------------

// A triangle: its corners, colour and material.
pub(crate) type Tri = ([f32; 9], [u8; 3], u8);

pub(crate) fn tris(b: &Batch) -> Vec<Tri> {
    let mut out = Vec::new();
    for t in 0..b.colors.len() {
        let mut p = [0.0f32; 9];
        for k in 0..3 {
            let v = b.positions[b.indices[t * 3 + k] as usize];
            p[k * 3] = v.x;
            p[k * 3 + 1] = v.y;
            p[k * 3 + 2] = v.z;
        }
        let c = b.colors[t];
        out.push((p, [c.r, c.g, c.b], b.mats[t]));
    }
    out
}

pub(crate) fn alike(a: &Tri, b: &Tri) -> bool {
    let mut same = a.1 == b.1 && a.2 == b.2;
    for i in 0..9 {
        same = same && (a.0[i] - b.0[i]).abs() < 0.0005;
    }
    same
}

// What `after` has that `before` has not, when it was put in at one place.
pub(crate) fn gained(before: &[Tri], after: &[Tri]) -> Option<Vec<Tri>> {
    if after.len() < before.len() {
        return None;
    }
    let mut lo = 0;
    while lo < before.len() && before[lo] == after[lo] {
        lo += 1;
    }
    let n = after.len() - before.len();
    for i in lo..before.len() {
        if before[i] != after[i + n] {
            return None;
        }
    }
    Some(after[lo..(lo + n)].to_vec())
}

// The triangles of the chunk and of its cars.
fn built(g: &mut Game, cx: i32, cy: i32) -> (Vec<Tri>, Vec<Tri>) {
    g.world.stream(cx, cy, 1, 0);
    let chunk = match g.world.get(cx, cy) {
        Some(i) => tris(&g.world.slots[i].land),
        None => Vec::new(),
    };
    let mut cars = Vec::new();
    if let Some(c) = g.cars.as_mut() {
        for _i in 0..150 {
            c.stream(&mut g.world, cx, cy);
        }
        for i in 0..c.group_count() {
            if let Some((x, y, _stamp, b)) = c.group(i, cx, cy, 1) {
                if x == cx && y == cy {
                    cars = tris(b);
                }
            }
        }
    }
    (chunk, cars)
}

// The same corners but for the height, the same colour, and the same material but for a lit window.
fn flat_alike(a: &Tri, b: &Tri, heights: bool) -> bool {
    let mut same = a.1 == b.1 && a.2 & !MAT_LIT == b.2 & !MAT_LIT;
    for i in 0..9 {
        same = same && ((!heights && i % 3 == 1) || (a.0[i] - b.0[i]).abs() < 0.0005);
    }
    same
}

// A house's ghost against what the click adds to the chunk: every triangle of the ghost is there, but that the foot of the walls goes
// by the ground as it then is (the eight triangles of the plinth); and every new one of the house's colours is in the ghost.
fn house_lands(before: &[Tri], after: &[Tri], ghost: &[Tri]) -> bool {
    let mut low = 0;
    for g in ghost.iter() {
        if after.iter().any(|a| flat_alike(a, g, true)) {
            continue;
        }
        if !after.iter().any(|a| flat_alike(a, g, false)) {
            return false;
        }
        low += 1;
    }
    let mine = |a: &Tri| ghost.iter().any(|g| g.1 == a.1 && g.2 & !MAT_LIT == a.2 & !MAT_LIT);
    let extra = after.iter().filter(|a| a.2 & !MAT_LIT != MAT_GROUND && mine(a) && !before.contains(a) && over_ghost(a, ghost) && !ghost.iter().any(|g| flat_alike(a, g, false))).count();
    ghost.len() > 20 && low <= 8 && extra == 0
}

// Is a triangle's middle within the box round the ghost?
fn over_ghost(a: &Tri, ghost: &[Tri]) -> bool {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for g in ghost.iter() {
        for i in 0..9 {
            lo[i % 3] = lo[i % 3].min(g.0[i]);
            hi[i % 3] = hi[i % 3].max(g.0[i]);
        }
    }
    (0..3).all(|k| {
        let m = (a.0[k] + a.0[k + 3] + a.0[k + 6]) / 3.0;
        m >= lo[k] && m <= hi[k]
    })
}

// For each thing of the list: the ghost against what the click adds. (Entries in the list, entries that differ.)
fn ghosts(g: &mut Game, x: f64, y: f64, names: &[&str]) -> (usize, usize) {
    let mut wrong = 0;
    let (cx, cy) = (edits::chunk_of(x), edits::chunk_of(y));
    let mut n = 0;
    for name in names {
        empty_hand(g);
        if !take_in_hand(g, name) {
            continue;
        }
        wheel(g, KEY_CTRL, 2);
        wheel(g, 0, 1);
        press(g, KEY_R);
        // a little aside of the last one
        let px = x + 90.0 * ((n % 4) as f64) - 135.0;
        let py = y + 90.0 * (((n / 4) % 4) as f64) - 135.0;
        let before = built(g, cx, cy);
        at_ground(g, px, py);
        let ghost = match g.pointer.ghost() {
            Some((b, a, c)) if a == cx && c == cy => tris(b),
            _ => Vec::new(),
        };
        left(g);
        let after = built(g, cx, cy);
        let (same, added) = if name.starts_with("car ") {
            (before.0 == after.0, gained(&before.1, &after.1))
        } else {
            (before.1 == after.1, gained(&before.0, &after.0))
        };
        let ok = match added {
            // a house levels its ground and takes what stands there: compared by itself
            _ if name.starts_with("house ") => before.1 == after.1 && house_lands(&before.0, &after.0, &ghost),
            Some(a) => same && a.len() == ghost.len() && ghost.len() > 0 && (0..a.len()).all(|i| alike(&a[i], &ghost[i])),
            None => false,
        };
        if !ok {
            wrong += 1;
            println!("  the ghost of {} at {} {} differs", name, px, py);
        }
        n += 1;
        press(g, KEY_Z);
    }
    (n, wrong)
}

fn ghost_is_the_thing(t: &mut Tally) {
    for rich in [true, false] {
        let mut g = game(true, rich);
        // a chunk of open country and one of a forest (its trees are taller)
        let mut open = None;
        let mut forest = None;
        for k in 0..400 {
            let (cx, cy) = (-10 + k % 20, -14 + k / 20);
            let seed = g.world.seed;
            let ctx = Ctx::new(&seed, &mut g.world.cache, cx, cy);
            let tall = scatter::height_scale(&ctx.seed, &ctx.lakes, cx, cy) > 1.0;
            let slot = if tall { &mut forest } else { &mut open };
            if slot.is_none() {
                let mut chunks = Chunks::new();
                let (x, y) = ((cx as f64) * 1000.0 + 500.0, (cy as f64) * 1000.0 + 500.0);
                let i = chunks.get(&mut g.world, cx, cy);
                // dry, and with no house near (a look at one puts the thing before it)
                let dry = chunks.list[i].hn[60] > 10.0;
                let clear = chunks.list[i].houses.iter().all(|o| (o.x - x).abs() > 600.0 || (o.y - y).abs() > 600.0);
                if dry && clear {
                    *slot = Some((x, y));
                }
            }
        }
        let (open, forest) = match (open, forest) {
            (Some(a), Some(b)) => (a, b),
            _ => {
                t.check(false, "pointer: a chunk of open country and one of forest");
                return;
            }
        };
        press(&mut g, KEY_F2);
        let (n, wrong) = ghosts(&mut g, open.0, open.1, &LIST);
        let (m, more) = ghosts(&mut g, forest.0, forest.1, &LIST[0..5]);
        let entries = if rich { LIST.len() } else { 11 };
        let look = if rich { "the richer look" } else { "the plain look" };
        t.check(n == entries && m == 5 && wrong + more == 0, &format!("pointer: {}: the ghost of each of {} things, and of the trees in a forest, is vertex for vertex what the click adds", look, entries));
    }
}

// The branching trees (Pal::forest) are listed for the renderer instead of being part of the chunk: the ghost stands on the same foot
// and is as tall as the tree that the click adds.
fn ghost_in_the_forest(t: &mut Tally) {
    let mut g = game(false, true);
    g.world.set_forest(true);
    press(&mut g, KEY_F2);
    let (x, y) = (500.0, 500.0);
    let mut good = 0;
    for name in LIST[0..4].iter() {
        empty_hand(&mut g);
        if !take_in_hand(&mut g, name) {
            continue;
        }
        at_ground(&mut g, x, y);
        let (mut low, mut high, mut tris) = (f32::MAX, f32::MIN, 0);
        if let Some((b, _, _)) = g.pointer.ghost() {
            tris = b.triangle_count();
            for p in b.positions.iter() {
                low = low.min(p.y * 100.0);
                high = high.max(p.y * 100.0);
            }
        }
        let before = grove_of(&mut g, x, y);
        left(&mut g);
        let after = grove_of(&mut g, x, y);
        if after.len() == before.len() + 1 {
            let tree = after[after.len() - 1]; // placed trees come last
            let (foot, top) = (tree.0, tree.0 + tree.1);
            if tris > 1000 && (low - foot).abs() < 0.1 * tree.1 && (high - top).abs() < 0.1 * tree.1 {
                good += 1;
            } else {
                println!("  the ghost of {}: {} triangles from {} to {}, the tree from {} to {}", name, tris, low, high, foot, top);
            }
        } else {
            println!("  {}: {} trees before the click, {} after", name, before.len(), after.len());
        }
        press(&mut g, KEY_Z);
    }
    t.check(good == 4, &format!("pointer: among the branching trees the ghost is as tall as the tree that the click adds ({} of 4)", good));
}

// Foot and height of the branching trees of a point's chunk.
fn grove_of(g: &mut Game, x: f64, y: f64) -> Vec<(f32, f32)> {
    g.world.stream(edits::chunk_of(x), edits::chunk_of(y), 1, 0);
    let mut out = Vec::new();
    if let Some(i) = g.world.get(edits::chunk_of(x), edits::chunk_of(y)) {
        for t in g.world.slots[i].grove.trees.iter() {
            out.push((t.h, t.height));
        }
    }
    out
}

pub fn run(t: &mut Tally) {
    empty_handed(t);
    with_a_thing(t);
    input(t);
    bag(t);
    ghost_is_the_thing(t);
    ghost_in_the_forest(t);
}
