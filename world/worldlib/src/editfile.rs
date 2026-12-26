// editfile - an edit file (worldgen::edits, docs/design/edits.md) for the game: the two things worldgen cannot check, which seeds there
// are and how many paints, and FANG_EDITS=FILE for the hosts.

use worldgen::edits::{self, Edits};

use crate::carmodel::PAINTS;
use crate::game::{seed_name, Game, SEEDS};

// The number of a seed of the game by its name.
pub fn seed_index(name: &str) -> Option<usize> {
    for i in 0..SEEDS.len() {
        if SEEDS[i] == name {
            return Some(i);
        }
    }
    None
}

pub fn seed_names() -> String {
    let mut s = String::new();
    for i in 0..SEEDS.len() {
        if i > 0 {
            s.push_str(", ");
        }
        s.push_str(SEEDS[i]);
    }
    s
}

// The line of the `world` line of a text (for the error about its seed).
fn world_line(text: &str) -> u32 {
    let mut n = 0u32;
    for line in text.lines() {
        n += 1;
        if line.trim().starts_with("world") {
            return n;
        }
    }
    n.max(1)
}

// The edits of a text, or every bad line of it in the order of the lines.
pub fn parse(text: &str) -> Result<Edits, Vec<String>> {
    let (e, mut errors) = edits::read(text);
    if e.world.len() > 0 && seed_index(&e.world).is_none() {
        errors.push((world_line(text), format!("expected a seed of the game ({}), found '{}'", seed_names(), e.world)));
    }
    for i in 0..e.places.len() {
        let p = e.places[i];
        if p.paint as usize >= PAINTS {
            errors.push((p.line, format!("expected a paint from 0 to {}, found '{}'", PAINTS - 1, p.paint)));
        }
    }
    if errors.len() == 0 {
        return Ok(e);
    }
    let mut out: Vec<String> = Vec::new();
    while errors.len() > 0 {
        let mut first = 0;
        for i in 1..errors.len() {
            if errors[i].0 < errors[first].0 {
                first = i;
            }
        }
        let (line, what) = errors.remove(first);
        out.push(edits::said(line, &what));
    }
    Err(out)
}

// The edits of a file, or what is wrong with it.
pub fn load(path: &str) -> Result<Edits, Vec<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text),
        Err(e) => Err(vec![format!("cannot read the file: {}", e)]),
    }
}

// FANG_EDITS=FILE, for a host (`host`: its name in what it prints), after the world it starts in is set up. A file that cannot be
// read, or has any bad line: every error on stderr and exit status 2.
pub fn from_env(game: &mut Game, host: &str) {
    let path = match std::env::var("FANG_EDITS") {
        Ok(v) => v,
        Err(_) => return,
    };
    if path.len() == 0 {
        return;
    }
    let read = match std::fs::read_to_string(&path) {
        Ok(text) => parse(&text).map(|e| (e, text)),
        Err(e) => Err(vec![format!("cannot read the file: {}", e)]),
    };
    let (e, text) = match read {
        Ok(v) => v,
        Err(errors) => {
            for m in errors.iter() {
                eprintln!("{}: {}: {}", host, path, m);
            }
            std::process::exit(2);
        }
    };
    let here = String::from(seed_name(game.world.seed_idx));
    if e.world != here || e.organic != game.world.organic {
        let towns = |organic: bool| if organic { "organic" } else { "grid" };
        eprintln!("{}: {}: the file is for {} {}, the game starts in {} {}: no edits apply until that world is shown", host, path, e.world, towns(e.organic), here, towns(game.world.organic));
    }
    game.set_edits(e);
    game.editor.open(&path, &text); // the console changes this text
}
