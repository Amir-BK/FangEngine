// The listings the editor keeps between commands (worldlib::things::Chunks): they must not change an answer. Two games get the same
// commands and the same changes of world, and one of them drops its listings before every command. And `editcheck times`: what a
// command costs with the listings kept and without.

use std::time::Instant;

use worldgen::edits;
use worldlib::editor;
use worldlib::game::{Game, SEEDS};
use worldlib::things::{self, Info};

use crate::Tally;

fn game() -> Game {
    let mut g = crate::things::grid_game();
    g.world.set_rich(true);
    g.enable_cars();
    g
}

// The answer to a command looked at the ground of (x, y) from 600 above and 400 to the west of it.
fn say(g: &mut Game, line: &str, x: f64, y: f64) -> String {
    g.world.stream(edits::chunk_of(x), edits::chunk_of(y), 1, 0);
    let h = g.world.surface(x, y);
    let eye = [x - 400.0, y, h + 600.0];
    match editor::command(g, line, eye, [400.0, 0.0, -600.0]) {
        Some(said) => said[0].clone(),
        None => String::from("(not the editor's)"),
    }
}

fn same_info(a: &Info, b: &Info) -> bool {
    let mut same = a.things.len() == b.things.len() && a.houses.len() == b.houses.len() && a.lift == b.lift;
    for i in 0..121 {
        same = same && a.hn[i] == b.hn[i];
    }
    if same {
        for i in 0..a.things.len() {
            let (p, q) = (a.things[i], b.things[i]);
            same = same && p.kind == q.kind && p.x == q.x && p.y == q.y && p.r == q.r && p.z0 == q.z0 && p.top == q.top && p.n == q.n;
        }
    }
    same
}

struct Pair {
    a: Game, // keeps its listings
    b: Game, // lists afresh for every command
    asked: u32,
    wrong: u32,
    most: usize, // the most listings kept
}

impl Pair {
    fn both(&mut self, line: &str, x: f64, y: f64) -> String {
        let said = say(&mut self.a, line, x, y);
        self.b.editor.forget();
        let fresh = say(&mut self.b, line, x, y);
        self.asked += 1;
        if said != fresh || self.a.editor.text() != self.b.editor.text() {
            self.wrong += 1;
            println!("  differs: {} at {} {}: {} | {}", line, x, y, said, fresh);
        }
        self.most = self.most.max(self.a.editor.listed().list.len());
        said
    }

    // Every listing that would still be used is what a fresh one is. (How many are kept, how many of them differ.)
    fn listings(&mut self) -> (usize, u32) {
        let mut wrong = 0;
        let mut n = 0;
        for i in 0..self.a.editor.listed().list.len() {
            let c = &self.a.editor.listed().list[i];
            let x = (c.cx as f64) * 1000.0;
            let y = (c.cy as f64) * 1000.0;
            if self.a.world.touched(c.stamp, [x, y, x + 1000.0, y + 1000.0]) {
                continue;
            }
            n += 1;
            let fresh = things::info(&mut self.b.world, c.cx, c.cy);
            if !same_info(c, &fresh) {
                wrong += 1;
            }
        }
        (n, wrong)
    }

    // Looks all round a few places, some with changes among them.
    fn round(&mut self) {
        for k in 0..12 {
            let x = 250.0 + 420.0 * ((k % 4) as f64);
            let y = -2100.0 + 700.0 * ((k / 4) as f64);
            self.both("what", x, y);
        }
    }
}

pub fn run(t: &mut Tally) {
    let mut p = Pair { a: game(), b: game(), asked: 0, wrong: 0, most: 0 };
    p.round();
    let mut changed = 0;
    let lines = [
        ("remove", 620.0, -620.0),
        ("remove all within 500", 700.0, -1400.0),
        ("place rock", 670.0, -1400.0),
        ("place tree pine", 690.0, -1500.0),
        ("place shed", 1100.0, -900.0),
        ("remove pole within 700", 1500.0, -1600.0),
        ("place car sedan", 500.0, -500.0),
        ("remove", 500.0, -500.0),
        ("remove lamp 1475 -163", 1475.0, -163.0),
        ("undo", 0.0, 0.0),
        ("undo", 0.0, 0.0),
    ];
    for i in 0..lines.len() {
        let said = p.both(lines[i].0, lines[i].1, lines[i].2);
        if said.find("not saved)").is_some() {
            changed += 1;
        }
        p.both("what", lines[i].1, lines[i].2);
    }
    p.round();
    let (n, wrong) = p.listings();
    t.check(changed >= 8 && n > 4 && wrong == 0, "kept listings: after places, removals and undo each is as a fresh one");

    // far apart, so that more are listed than are kept
    for k in 0..30 {
        p.both("what", -20000.0 + 1900.0 * (k as f64), 3000.0);
    }
    p.round();
    let most = p.most;
    t.check(most > 20 && p.a.editor.listed().list.len() <= 60, "kept listings: the farthest go, those round the look stay");

    for g in [&mut p.a, &mut p.b] {
        g.world.set_seed(SEEDS[1], 1);
    }
    p.round();
    let (n1, w1) = p.listings();
    for g in [&mut p.a, &mut p.b] {
        g.world.set_seed(SEEDS[0], 0);
        g.world.set_organic(true);
    }
    p.round();
    let (n2, w2) = p.listings();
    for g in [&mut p.a, &mut p.b] {
        g.world.set_organic(false);
        g.world.set_rich(false);
    }
    p.round();
    let (n3, w3) = p.listings();
    for g in [&mut p.a, &mut p.b] {
        g.world.set_rich(true);
    }
    p.round();
    p.both("undo", 0.0, 0.0);
    p.round();
    let (n4, w4) = p.listings();
    t.check(n1 > 4 && n2 > 4 && n3 > 4 && n4 > 4 && w1 + w2 + w3 + w4 == 0, "kept listings: none outlives a change of seed, town layout or look");
    t.check(p.wrong == 0 && p.asked > 140, "kept listings: every answer is the one with fresh listings");
}

// The same looks timed: the first of each command, then again with the listings kept, and without them.
pub fn times() {
    let mut g = game();
    let eye = [0.0, 0.0, 1500.0];
    let dir = [0.683, 0.683, -0.259]; // heading 45, pitch -15
    for line in ["what", "what", "what", "remove", "undo", "remove", "undo", "place rock", "undo", "place rock", "undo"] {
        let at = Instant::now();
        let said = editor::command(&mut g, line, eye, dir).unwrap_or(Vec::new());
        println!("kept   {:6.1} ms  {}: {}", (at.elapsed().as_micros() as f64) / 1000.0, line, said.first().map(|s| s.as_str()).unwrap_or(""));
    }
    for line in ["what", "remove", "undo", "place rock", "undo"] {
        g.editor.forget();
        let at = Instant::now();
        let _ = editor::command(&mut g, line, eye, dir);
        println!("fresh  {:6.1} ms  {}", (at.elapsed().as_micros() as f64) / 1000.0, line);
    }
}
