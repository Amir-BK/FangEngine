// The console's editing (worldlib::editor), driven without a renderer: every command of the table in docs/design/edits.md and what the
// design says about them. The files it writes go into a folder of its own under build/, which it removes.

use fang::host::Input;
use worldgen::edits::{self, Edits};
use worldlib::editor;
use worldlib::game::Game;
use worldlib::things::{self, Chunks, Thing};

use crate::trees::lone;
use crate::Tally;

const START: &str = "world dead-signal grid\n# by hand\nremove bin 8000 -4000   # a note\n";

fn game(cars: bool, rich: bool) -> Game {
    let mut g = crate::things::grid_game();
    g.world.set_rich(rich);
    if cars {
        g.enable_cars();
    }
    g
}

// The one answer to a command looked from `eye` at `to`.
fn say(g: &mut Game, line: &str, eye: [f64; 3], to: [f64; 3]) -> String {
    match editor::command(g, line, eye, [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]]) {
        Some(said) => said[0].clone(),
        None => String::from("(not the editor's)"),
    }
}

// A command whose view does not matter.
fn tell(g: &mut Game, line: &str) -> String {
    say(g, line, [0.0, 0.0, 3000.0], [0.0, 0.0, 0.0])
}

fn ground(g: &mut Game, x: f64, y: f64) -> f64 {
    g.world.stream(edits::chunk_of(x), edits::chunk_of(y), 1, 0);
    g.world.surface(x, y)
}

// An eye above and beside a place, and the point on the ground there: from the east, else from the south.
fn from_east(g: &mut Game, x: f64, y: f64) -> ([f64; 3], [f64; 3]) {
    let h = ground(g, x, y);
    ([x + 300.0, y, h + 600.0], [x, y, h])
}

fn from_south(g: &mut Game, x: f64, y: f64) -> ([f64; 3], [f64; 3]) {
    let h = ground(g, x, y);
    ([x, y + 300.0, h + 600.0], [x, y, h])
}

// Straight down on a thing: nothing is in the way but what stands on it.
fn down_on(t: &Thing) -> ([f64; 3], [f64; 3]) {
    ([t.x, t.y, t.top + 200.0], [t.x, t.y, t.z0])
}

fn has(s: &str, part: &str) -> bool {
    s.find(part).is_some()
}

// Is there a thing of the kind at the place, the seed's or placed?
fn stands(g: &mut Game, kind: u8, x: f64, y: f64) -> bool {
    let mut chunks = Chunks::new();
    chunks.within(&mut g.world, kind, x, y, 1.0).len() > 0
}

fn at(word: &str, t: &Thing) -> String {
    format!("{} at {} {}", word, t.x.round(), t.y.round())
}

// A place near the start town with nothing within 150 of it.
fn open_ground(g: &mut Game) -> (f64, f64) {
    let mut chunks = Chunks::new();
    for cy in -12..8 {
        for cx in -8..10 {
            let (x, y) = ((cx as f64) * 1000.0 + 500.0, (cy as f64) * 1000.0 + 500.0);
            if chunks.within(&mut g.world, edits::ALL, x, y, 150.0).len() == 0 {
                return (x, y);
            }
        }
    }
    (500.0, 500.0)
}

// Two of the seed's things of a kind within the default radius of each other.
fn pair(g: &mut Game) -> Option<Thing> {
    for cy in -8..6 {
        for cx in -6..8 {
            let c = things::info(&mut g.world, cx, cy);
            for i in 0..c.things.len() {
                for j in 0..c.things.len() {
                    let (a, b) = (c.things[i], c.things[j]);
                    let d = (a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y);
                    if i != j && a.kind == b.kind && a.kind != edits::BUSH && a.kind != edits::CAR && d < 100.0 && d > 4.0 {
                        return Some(a);
                    }
                }
            }
        }
    }
    None
}

fn words(t: &mut Tally, g: &mut Game) {
    let mut others = true;
    for line in ["", "help", "tp town", "time 12:00", "where", "towns", "heal", "give ammo 3", "plac tree"] {
        others = others && editor::command(g, line, [0.0, 0.0, 100.0], [1.0, 0.0, 0.0]).is_none();
    }
    t.check(others, "console: other words are not the editor's");
    let help = editor::command(g, "help edit", [0.0, 0.0, 100.0], [1.0, 0.0, 0.0]).unwrap_or(Vec::new());
    let mut ok = help.len() == 11;
    for i in 0..help.len() {
        ok = ok && help[i].len() <= 100 && !has(&help[i], "[") && !has(&help[i], "|");
    }
    for word in ["place", "remove", "what", "undo", "save", "edits"] {
        let mut found = false;
        for i in 0..help.len() {
            found = found || has(&help[i], word);
        }
        ok = ok && found;
    }
    t.check(ok, "console: help edit: 11 lines of at most 100 letters, every command in them");
}

// place, what, remove and undo with the eye on things.
fn session(t: &mut Tally, dir: &str) {
    let mut g = game(true, true);
    let mut find = Chunks::new();
    let found = (lone(&mut find, &mut g.world, edits::TREE), lone(&mut find, &mut g.world, edits::ROCK), lone(&mut find, &mut g.world, edits::SHED));
    let (tree, rock, shed) = match found {
        (Some(a), Some(b), Some(c)) => (a, b, c),
        _ => {
            t.check(false, "console: a lone tree, rock and shed near the start town");
            return;
        }
    };
    let file = format!("{}/start.txt", dir);
    let text = String::from(START);
    let _ = std::fs::write(file.as_str(), text.as_str());
    g.set_edits(match worldlib::editfile::parse(START) {
        Ok(e) => e,
        Err(_) => Edits::none(),
    });
    g.editor.open(&file, START);
    let said = tell(&mut g, "edits");
    t.check(has(&said, "1 edit (1 remove, 0 place lines), 0 changes not saved") && has(&said, "start.txt"), "console: edits: how many, how many changes are not saved, which file");

    // what
    let (eye, to) = down_on(&tree);
    let said = say(&mut g, "what", eye, to);
    t.check(has(&said, &at("tree", &tree)) && has(&said, "m away, of the seed"), "console: what: a tree of the seed, its place and distance");
    // a slanted look at its trunk and crown from 300 off
    let mid = (tree.z0 + tree.top) * 0.5;
    let said = say(&mut g, "what", [tree.x - 300.0, tree.y, mid + 100.0], [tree.x, tree.y, mid]);
    t.check(has(&said, &at("tree", &tree)) && has(&said, "9 m away"), "console: what: the same looked at from the side, 9 m off");
    let said = say(&mut g, "what", [tree.x, tree.y, 3000.0], [tree.x + 100.0, tree.y, 4000.0]);
    let high = say(&mut g, "what", [tree.x, tree.y, 9000.0], [tree.x, tree.y + 1.0, 0.0]);
    t.check(said == "you are looking at the sky" && !has(&high, "tree"), "console: what: the sky is said, and nothing is found past 8000");

    // remove: the thing looked at
    let line = format!("remove tree {} {}", tree.x.round(), tree.y.round());
    let said = say(&mut g, "remove", down_on(&tree).0, down_on(&tree).1);
    t.check(said == format!("{}: takes 1 (1 change not saved)", line) && has(&g.editor.text(), &line) && !stands(&mut g, edits::TREE, tree.x, tree.y), "console: remove: the tree looked at goes, the answer says the line and what it took");
    let said = tell(&mut g, &line);
    t.check(has(&said, "takes nothing, no line added") && has(&said, "the nearest tree:") && g.editor.unsaved() == 1, "console: a removal that takes nothing adds no line and names the nearest");
    let (eye, to) = down_on(&rock);
    let said = say(&mut g, "remove tree", eye, to);
    t.check(has(&said, "you are looking at no tree; the nearest tree:") && g.editor.unsaved() == 1, "console: remove tree with a rock in the middle of the view: refused");
    let said = say(&mut g, "remove rock", eye, to);
    t.check(has(&said, "remove rock ") && has(&said, ": takes 1 (2 changes"), "console: remove KIND takes the one looked at");
    let (eye, to) = down_on(&shed);
    let said = say(&mut g, "remove shed within 30", eye, to);
    t.check(has(&said, "remove shed ") && has(&said, "within 30: takes ") && !stands(&mut g, edits::SHED, shed.x, shed.y), "console: remove KIND within R: round the point looked at");

    // place
    let (x, y) = open_ground(&mut g);
    let said = tell(&mut g, &format!("place rock {} {} size 1.5", x, y));
    t.check(said == format!("place rock {} {} size 1.5: adds 1 (4 changes not saved)", x, y) && stands(&mut g, edits::ROCK, x, y), "console: place THING X Y with its options: the line, and the thing is there");
    let (eye, to) = down_on(&Thing { kind: edits::ROCK, x: x, y: y, cx: 0, cy: 0, n: 0, r: 20.0, z0: ground(&mut g, x, y), top: ground(&mut g, x, y) + 20.0 });
    let said = say(&mut g, "what", eye, to);
    t.check(has(&said, "placed by line ") && has(&said, &format!("place rock {} {} size 1.5", x, y)), "console: what: a placed thing says its line");
    let (eye, to) = from_east(&mut g, x + 100.0, y);
    let east = say(&mut g, "place bin", eye, to);
    let (eye, to) = from_south(&mut g, x - 100.0, y);
    let south = say(&mut g, "place car pickup paint 2", eye, to);
    t.check(east == format!("place bin {} {} turn 0: adds 1 (5 changes not saved)", x + 100.0, y), "console: place without X Y: where you look, facing you (from the east: turn 0)");
    t.check(south == format!("place car pickup {} {} paint 2 turn 90: adds 1 (6 changes not saved)", x - 100.0, y), "console: a car too (from the south: turn 90), after its other options");
    let h = ground(&mut g, x, y + 100.0);
    let said = say(&mut g, &format!("place lamp {} {}", x, y + 100.0), [x, y - 200.0, h + 300.0], [x, y, h]);
    let given = tell(&mut g, &format!("place sign {} {} turn 45", x + 100.0, y + 100.0));
    t.check(has(&said, "turn 270: adds 1") && has(&given, "turn 45: adds 1"), "console: with X Y and no turn it faces you too; a turn given is kept");
    let said = tell(&mut g, &format!("place tree cactus {} {}", x, y - 100.0));
    t.check(said == format!("place tree cactus {} {}: adds 1 (9 changes not saved)", x, y - 100.0), "console: a tree takes no turn");
    let sky = say(&mut g, "place rock", [x, y, 500.0], [x + 100.0, y, 600.0]);
    let bad = tell(&mut g, "place elephant 1 2");
    let half = tell(&mut g, "place rock 100");
    let none = tell(&mut g, "place");
    let size = tell(&mut g, "place rock size 9");
    t.check(sky == "you are looking at the sky" && has(&bad, "expected a thing after 'place'") && has(&half, "expected a number for Y") && has(&none, "expected a thing") && has(&size, "expected a size") && g.editor.unsaved() == 9, "console: a placing that cannot be adds no line and says why");

    // the text is the truth: a fresh world with it has the same
    let now = g.editor.text();
    t.check(has(&now, "# by hand\nremove bin 8000 -4000   # a note\nremove tree "), "console: the lines stay as written, comments and all, the new ones after them");
    let same = match worldlib::editfile::parse(&now) {
        Ok(e) => e.removals.len() == g.world.edits.removals.len() && e.places.len() == g.world.edits.places.len(),
        Err(_) => false,
    };
    t.check(same, "console: the world has exactly the edits of the text");

    // a placed thing loses its line
    let (eye, to) = from_east(&mut g, x + 100.0, y);
    let said = say(&mut g, "remove bin", eye, to);
    t.check(said == format!("place bin {} {} turn 0: line taken out (10 changes not saved)", x + 100.0, y) && !has(&g.editor.text(), "place bin") && !stands(&mut g, edits::BIN, x + 100.0, y), "console: remove of a placed thing takes its place line out");
    let said = tell(&mut g, &format!("remove all {} {}", x, y));
    t.check(said == "remove all needs within R", "console: remove all without within: refused");
    let said = tell(&mut g, &format!("remove all {} {} within 400", x, y));
    t.check(has(&said, "within 400: takes ") && has(&said, "and 5 placing lines out") && !has(&g.editor.text(), "place rock") && !has(&g.editor.text(), "place car") && !stands(&mut g, edits::CAR, x - 100.0, y), "console: remove all within R takes the placed lines inside out");
    let (sx, sy) = (shed.x.round(), shed.y.round());
    let _ = tell(&mut g, &format!("place bench {} {}", sx, sy));
    let said = tell(&mut g, &format!("remove all {} {} within 250", sx, sy));
    let text = g.editor.text();
    t.check(has(&said, "takes ") && has(&said, "and 1 placing line out") && has(&text, &format!("remove all {} {} within 250\n", sx, sy)) && !has(&text, "place bench"), "console: seed things and placed ones at once: a remove line, and the place line out");

    // save: to FILE, then to where it came from
    let changes = g.editor.unsaved();
    let other = format!("{}/other.txt", dir);
    let _ = std::fs::write(other.as_str(), "something else\n");
    let said = tell(&mut g, &format!("save {}", other));
    let kept = std::fs::read_to_string(other.as_str()).unwrap_or(String::new()) == "something else\n";
    t.check(has(&said, "was neither read nor written") && kept && g.editor.unsaved() == changes, "console: save refuses a file it neither read nor wrote");
    let said = tell(&mut g, &format!("save {}/no/such.txt", dir));
    t.check(has(&said, "cannot write") && g.editor.unsaved() == changes, "console: a file that cannot be written is said, the changes stay unsaved");
    let said = tell(&mut g, "save");
    let text = g.editor.text();
    let back = std::fs::read_to_string(file.as_str()).unwrap_or(String::new());
    t.check(has(&said, "saved ") && back == text && g.editor.unsaved() == 0, "console: save writes to the file it came from, the text as it is");
    let said = tell(&mut g, &format!("save {} over", other));
    t.check(has(&said, "saved ") && std::fs::read_to_string(other.as_str()).unwrap_or(String::new()) == text, "console: save FILE over writes over it");
    let third = format!("{}/third.txt", dir);
    let _ = tell(&mut g, &format!("save {}", third));
    let _ = tell(&mut g, &format!("place rock {} {}", x, y));
    let _ = tell(&mut g, "save");
    let said = tell(&mut g, "edits");
    t.check(has(&said, "third.txt") && std::fs::read_to_string(third.as_str()).unwrap_or(String::new()) == g.editor.text() && std::fs::read_to_string(other.as_str()).unwrap_or(String::new()) == text, "console: save with no FILE goes where the last one went");
    // a game started with the saved file has the same, and saves it as it is
    let saved = std::fs::read_to_string(third.as_str()).unwrap_or(String::new());
    let ok = match worldlib::editfile::parse(&saved) {
        Ok(e) => {
            let mut h = game(true, true);
            h.set_edits(e);
            h.editor.open(&third, &saved);
            let mut same = true;
            for cy in edits::chunk_of(y - 500.0)..(edits::chunk_of(y + 500.0) + 1) {
                for cx in edits::chunk_of(x - 500.0)..(edits::chunk_of(x + 500.0) + 1) {
                    let (a, b) = (things::info(&mut g.world, cx, cy), things::info(&mut h.world, cx, cy));
                    same = same && a.things.len() == b.things.len() && a.things.iter().zip(b.things.iter()).all(|(p, q)| p.kind == q.kind && p.x == q.x && p.y == q.y && p.top == q.top);
                }
            }
            same && h.editor.text() == saved && h.editor.unsaved() == 0
        }
        Err(_) => false,
    };
    t.check(ok, "console: the saved file read back: the same text, the same things");

    // undo, back to how it started
    let said = tell(&mut g, "undo");
    t.check(said == format!("undone: place rock {} {}: adds 1 (1 change not saved)", x, y) && !stands(&mut g, edits::ROCK, x, y), "console: undo takes back the last change, saved or not");
    let mut n = 0;
    while n < 100 && tell(&mut g, "undo") != "nothing to undo" {
        n += 1;
    }
    t.check(n == changes && g.editor.text() == START && stands(&mut g, edits::TREE, tree.x, tree.y) && stands(&mut g, edits::ROCK, rock.x, rock.y) && stands(&mut g, edits::SHED, shed.x, shed.y), &format!("console: {} more undos: the text and the things as the game started", n));
    for f in [file, other, third] {
        let _ = std::fs::remove_file(f.as_str());
    }
}

// The file changed outside the game, while it runs: `save` does not write over that.
fn outside(t: &mut Tally, dir: &str) {
    let mut g = game(false, false);
    let file = format!("{}/outside.txt", dir);
    let read = |f: &str| std::fs::read_to_string(f).unwrap_or(String::new());
    // as an editor with CRLF line ends leaves it
    let crlf = String::from("world dead-signal grid\r\n# by hand\r\n");
    let _ = std::fs::write(file.as_str(), crlf.as_str());
    g.editor.open(&file, &crlf);
    let _ = tell(&mut g, "place rock 100 100");
    let first = tell(&mut g, "save");
    let _ = tell(&mut g, "place rock 200 100");
    let second = tell(&mut g, "save");
    t.check(has(&first, "saved ") && has(&second, "saved ") && read(&file) == g.editor.text(), "console: save after open (CRLF on disk) and twice in a row");
    let theirs = format!("{}# added by hand\n", read(&file));
    let _ = std::fs::write(file.as_str(), theirs.as_str());
    let _ = tell(&mut g, "place rock 300 100");
    let mine = g.editor.text();
    let said = tell(&mut g, "save");
    let named = tell(&mut g, &format!("save {}", file));
    let refused = format!("{} was changed outside the game: save {} over replaces it", file, file);
    t.check(said == refused && named == refused && read(&file) == theirs, "console: save refuses a file changed outside the game, named or not");
    let kept = g.editor.unsaved() == 1 && g.editor.text() == mine;
    let undone = tell(&mut g, "undo");
    t.check(kept && has(&undone, "undone: place rock 300 100"), "console: a refused save leaves the unsaved changes and the undo history");
    // only the line ends differ
    let _ = std::fs::write(file.as_str(), g.editor.text().replace("\n", "\r\n").as_str());
    let said = tell(&mut g, "save");
    t.check(has(&said, "was changed outside the game"), "console: save: other line ends are a change too");
    let said = tell(&mut g, &format!("save {} over", file));
    let again = tell(&mut g, "save");
    t.check(has(&said, "saved ") && has(&again, "saved ") && read(&file) == g.editor.text(), "console: save FILE over replaces a changed file, and save goes on");
    // bytes that are no text
    let _ = std::fs::write(file.as_str(), [255u8, 254, 0, 10]);
    let said = tell(&mut g, "save");
    t.check(has(&said, "was changed outside the game") && std::fs::read(file.as_str()).unwrap_or(Vec::new()).len() == 4, "console: save: a file that cannot be read counts as changed");
    let _ = std::fs::remove_file(file.as_str());
    let said = tell(&mut g, "save");
    t.check(has(&said, "saved ") && read(&file) == g.editor.text(), "console: save writes a file that was deleted meanwhile");
    let _ = std::fs::remove_file(file.as_str());
}

fn refusals(t: &mut Tally, dir: &str) {
    // without the switches
    let mut g = game(false, false);
    let car = tell(&mut g, "place car sedan 100 100");
    let cars = tell(&mut g, "remove car 100 100");
    let lamp = tell(&mut g, "place lamp 100 100");
    let fence = tell(&mut g, "remove fence 100 100 within 500");
    t.check(has(&car, "FANG_CARS=1") && has(&cars, "FANG_CARS=1") && has(&lamp, "FANG_VK_LOOK=1") && has(&fence, "FANG_VK_LOOK=1") && g.editor.text() == "", "console: without cars or the look, their things are refused with the switch to set");
    // with no text yet, the first edit writes the world line; save with nothing still says the world
    let none = tell(&mut g, "save");
    let empty = format!("{}/empty.txt", dir);
    let _ = tell(&mut g, &format!("save {}", empty));
    let text = std::fs::read_to_string(empty.as_str()).unwrap_or(String::new());
    t.check(has(&none, "there is no file yet") && text == "world dead-signal grid\n", "console: save needs a file; with no edits it writes the world line");
    let _ = tell(&mut g, "place tree pine 8100 -4100");
    t.check(g.editor.text() == "world dead-signal grid\nplace tree pine 8100 -4100\n", "console: the first edit writes the world line of the world shown");
    let _ = std::fs::remove_file(empty.as_str());

    // another world
    let text = g.editor.text();
    g.world.set_organic(true);
    let place = tell(&mut g, "place rock 100 100");
    let remove = tell(&mut g, "remove tree 100 100");
    let undo = tell(&mut g, "undo");
    let count = tell(&mut g, "edits");
    let both = "the edits are for dead-signal grid, this is dead-signal organic";
    t.check(has(&place, both) && has(&remove, both) && has(&undo, both) && has(&count, "1 edit") && g.editor.text() == text, "console: another world than the text's: editing is refused with both names");
}

// The view after a teleport is the new one at once, though no frame has been drawn: a script goes on from there.
fn after_teleport(t: &mut Tally) {
    let mut g = game(false, true);
    g.update(&Input::idle(1.0 / 60.0));
    let old = g.view().0;
    let (x, y) = open_ground(&mut g);
    let went = g.teleport(x, y, 0.0);
    let (eye, dir) = g.view();
    let here = (eye[0] - x).abs() < 200.0 && (eye[1] - y).abs() < 200.0 && ((old[0] - x).abs() > 300.0 || (old[1] - y).abs() > 300.0);
    let said = editor::command(&mut g, "place rock", eye, dir).unwrap_or(Vec::new());
    let near = match g.world.edits.places.last() {
        Some(p) => (p.x - x).abs() < 1500.0 && (p.y - y).abs() < 1500.0,
        None => false,
    };
    t.check(went && here && said.len() == 1 && near, "console: after a teleport what is placed lands where the new view looks");
}

// What is behind a house is not taken, a look at the ground takes what is near, and a car the player took is not there.
fn looking(t: &mut Tally) {
    let mut g = game(true, true);
    let mut house = None;
    for cy in -4..2 {
        for cx in -2..4 {
            let c = things::info(&mut g.world, cx, cy);
            for i in 0..c.houses.len() {
                if house.is_none() && edits::chunk_of(c.houses[i].x) == cx && c.houses[i].house {
                    house = Some(c.houses[i]);
                }
            }
        }
    }
    let o = match house {
        Some(o) => o,
        None => {
            t.check(false, "console: a house near the start town");
            return;
        }
    };
    let d = o.reach() + 60.0;
    let _ = tell(&mut g, &format!("place rock {} {} size 2", o.x + d, o.y));
    let rock = ground(&mut g, o.x + d, o.y);
    let said = say(&mut g, "what", [o.x - d, o.y, o.z0 + 90.0], [o.x + d, o.y, rock + 8.0]);
    let over = say(&mut g, "what", [o.x + d, o.y, rock + 500.0], [o.x + d, o.y, rock]);
    t.check(said.starts_with("house at ") && has(&said, ", of the seed") && has(&over, "rock at "), "console: a rock behind a house is not found; from above it is");
    // a place at a wall is in front of it, on the side looked from; from straight above there is no such side
    let wall = say(&mut g, "place car sedan", [o.x - d - 300.0, o.y, o.z0 + 90.0], [o.x, o.y, o.z0 + 60.0]);
    let p = g.world.edits.places[g.world.edits.places.len() - 1];
    let (px, py) = (p.x - o.x, p.y - o.y);
    let clear = (px * o.ux + py * o.uy).abs() >= o.hu + 70.0 || (py * o.ux - px * o.uy).abs() >= o.hv + 70.0;
    t.check(has(&wall, ": adds 1") && p.kind == edits::CAR && clear && px < 0.0 && px > -d - 300.0, "console: a car placed at a wall stands in front of it, clear of the house");
    let roof = say(&mut g, "place bin", [o.x, o.y, o.z0 + 900.0], [o.x, o.y, o.z0]);
    t.check(has(&roof, "looking at a house"), "console: straight down on a roof there is no place");

    let (x, y) = open_ground(&mut g);
    let _ = tell(&mut g, &format!("place rock {} {}", x, y));
    let h = ground(&mut g, x, y);
    let near = say(&mut g, "what", [x + 50.0, y, h + 900.0], [x + 50.0, y, h]);
    let far = say(&mut g, "what", [x + 100.0, y, h + 900.0], [x + 100.0, y, h]);
    t.check(has(&near, &format!("rock at {} {}", x, y)) && has(&far, "nothing there: the ground at "), "console: looking at the ground takes the thing within 60 of the point");

    // the player takes a parked car
    let mut parked = None;
    for dy in -3..4 {
        for dx in -3..4 {
            let list = crate::things::cars_of(&mut g.world, 1 + dx, -2 + dy);
            if parked.is_none() && list.len() > 0 {
                parked = Some((list[0].x, list[0].y));
            }
        }
    }
    let (px, py) = match parked {
        Some(v) => v,
        None => {
            t.check(false, "console: a parked car near the start town");
            return;
        }
    };
    let (ccx, ccy) = (edits::chunk_of(px), edits::chunk_of(py));
    g.world.stream(ccx, ccy, 3, 0);
    let ph = ground(&mut g, px, py);
    let before = say(&mut g, "what", [px, py, ph + 400.0], [px, py, ph]);
    let mut taken = false;
    if let Some(c) = g.cars.as_mut() {
        for _i in 0..60 {
            c.stream(&mut g.world, ccx, ccy);
        }
        if let Some((_d, i, k)) = c.in_reach(&g.world, [px, py, ph]) {
            c.board(&mut g.world, i, k, 0.0, (px, py, 500.0));
            taken = c.driving();
        }
    }
    let after = say(&mut g, "what", [px, py, ph + 400.0], [px, py, ph]);
    t.check(taken && has(&before, "car at ") && !has(&after, "car at "), "console: a car the player took is not an edit's to remove");
}

// The default radius would take a second thing of the kind: the line says within 1.
fn close_pair(t: &mut Tally) {
    let mut g = game(false, true);
    let a = match pair(&mut g) {
        Some(a) => a,
        None => {
            t.check(false, "console: two things of a kind within 10 of each other");
            return;
        }
    };
    let (eye, to) = down_on(&a);
    let said = say(&mut g, &format!("remove {}", edits::KINDS[a.kind as usize]), eye, to);
    t.check(has(&said, "within 1: takes 1"), "console: a second one within the default radius: the line says within 1");
}

// Furniture lines of a file: the console keeps and saves them, counts them among the removals and goes on with the other commands;
// in a game without rooms it refuses them when they are typed.
fn furniture_lines(t: &mut Tally, dir: &str) {
    let text = "world dead-signal grid\nremove sofa 1480 -640 floor 1   # indoors\nremove furniture 100 200\nplace plant 100 200\n";
    let file = format!("{}/indoors.txt", dir);
    let _ = std::fs::write(file.as_str(), text);
    let mut g = game(false, true);
    let loaded = match worldlib::editfile::parse(text) {
        Ok(e) => {
            let n = e.pieces_gone.len() + e.pieces_placed.len();
            g.set_edits(e);
            n == 3
        }
        Err(_) => false,
    };
    g.editor.open(&file, text);
    let count = tell(&mut g, "edits");
    let typed = tell(&mut g, "remove sofa 1480 -640");
    let all = tell(&mut g, "remove furniture 100 200");
    let put = tell(&mut g, "place sofa 1480 -640");
    let bare = tell(&mut g, "place table-lamp floor 2");
    let kept = g.editor.text() == text && g.editor.unsaved() == 0;
    let (x, y) = open_ground(&mut g);
    let placed = tell(&mut g, &format!("place rock {} {}", x, y));
    let saved = tell(&mut g, "save");
    let after = format!("{}place rock {} {}\n", text, x, y);
    let back = std::fs::read_to_string(file.as_str()).unwrap_or(String::new());
    let held = g.world.edits.pieces_gone.len();
    let undone = tell(&mut g, "undo");
    t.check(loaded && has(&count, "3 edits (2 remove, 1 place lines)") && kept, "console: a file with furniture lines: read, counted and kept as written");
    let no = "there are no rooms here: start with FANG_HOUSES=1";
    t.check(typed == no && all == no && put == no && bare == no, "console: a furniture line typed without rooms is refused with the switch to set");
    t.check(has(&placed, "adds 1") && has(&saved, "saved 4 edits") && back == after && held == 2 && has(&undone, "undone") && g.editor.text() == text, "console: the other commands go on beside them, and they are saved as they were");
    let _ = std::fs::remove_file(file.as_str());
}

// Game::view: what the picture is drawn with, before the first frame and after one.
fn view(t: &mut Tally) {
    let mut g = game(false, true);
    g.put_camera(500.0, -500.0, 1500.0, 90.0, -30.0);
    let (eye, dir) = g.view();
    let first = eye[0] == 500.0 && eye[1] == -500.0 && eye[2] == 1500.0 && (dir[0] - 0.866).abs() < 0.001 && dir[1].abs() < 0.001 && (dir[2] + 0.5).abs() < 0.001;
    g.update(&Input::idle(1.0 / 60.0));
    let (e2, d2) = g.view();
    let after = (e2[0] - 500.0).abs() < 0.01 && (e2[1] + 500.0).abs() < 0.01 && (e2[2] - g.cam.alt).abs() < 0.01 && (d2[0] - 0.866).abs() < 0.001 && (d2[2] + 0.5).abs() < 0.001;
    t.check(first && after, "console: the view is the camera's, heading 90 pitch -30, before and after the first frame");
    // walking: the boom's eye, above and behind the figure
    let mut g = game(false, true);
    for _i in 0..30 {
        g.update(&Input::idle(1.0 / 60.0));
    }
    let (e, d) = g.view();
    let (dx, dy) = (g.ch.x - e[0], g.ch.y - e[1]);
    t.check(g.char_mode && dx * d[0] + dy * d[1] > 20.0 && e[2] > g.ch.z, "console: walking, the eye is behind and above the figure, looking past it");
}

pub fn run(t: &mut Tally) {
    // a folder of this binary's own: the three builds of the checker run side by side
    let dir = format!("{}-tmp", std::env::args().next().unwrap_or(String::from("build/editcheck")));
    let _ = std::fs::create_dir_all(dir.as_str());
    let mut g = game(true, true);
    words(t, &mut g);
    session(t, &dir);
    outside(t, &dir);
    refusals(t, &dir);
    furniture_lines(t, &dir);
    after_teleport(t);
    looking(t);
    close_pair(t);
    view(t);
    let _ = std::fs::remove_dir(dir.as_str());
}
