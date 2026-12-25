// basefile - what the player has built, and the world round it, in a file: fang-base.txt beside the settings, or FANG_BASE=FILE (none: no
// file). It has a part for each world, as worldlib's keep.rs writes and reads it. The world's part is read when a survival session
// begins, and written every few seconds if it has changed and once more at the end. A base of which nothing is left is taken out.
// Whatever cannot be read is left alone, and the file before the last writing stays beside it (.old) for the case that it was cut off.

use worldlib::game::Game;

const FILE: &str = "fang-base.txt";
const EVERY: f32 = 5.0; // seconds
const HEAD: &str = "# FangEngine: what was built, world by world.\n";
const TAIL: &str = "end\n";

pub struct Base {
    path: Option<String>,
    had: String,   // the world's part as it is in the file
    world: String, // and which it is (World::mark),
    wiped: u32,    // with World::wiped when it was read
    wait: f32,
    failed: bool, // told once that it cannot be written
}

// The file beside the settings'.
fn beside(settings: &str) -> String {
    match settings.rfind(|c: char| c == '/' || c == '\\') {
        Some(i) => format!("{}{}", &settings[..i + 1], FILE),
        None => FILE.to_string(),
    }
}

// The text of a file that was written to its end; of the one before it, if this one was not.
fn read(path: &str) -> String {
    for name in [path.to_string(), format!("{}.old", path)] {
        if let Ok(text) = std::fs::read_to_string(&name) {
            if text.ends_with(TAIL) {
                return text;
            }
        }
    }
    String::new()
}

// Its lines of this world (`mine`), or those of all the others.
fn part(text: &str, world: &str, mine: bool) -> String {
    let mut out = String::new();
    let mut here = false;
    let mut any = false;
    for line in text.lines() {
        if let Some(mark) = line.strip_prefix("world ") {
            here = mark == world;
            any = true;
        }
        if any && here == mine && line != "end" {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

impl Base {
    // Of a session: `settings` is the settings' file, if there is one.
    pub fn new(settings: Option<&str>, able: bool) -> Base {
        let path = match std::env::var("FANG_BASE") {
            Ok(v) if v.trim().is_empty() || v.trim() == "none" || v.trim() == "0" => None,
            Ok(v) => Some(v.trim().to_string()),
            Err(_) => settings.map(|s| beside(s)),
        };
        Base { path: if able { path } else { None }, had: String::new(), world: String::new(), wiped: 0, wait: EVERY, failed: false }
    }

    // Puts the base of the world the game is in there, if the file has one. What it was, for a tape.
    pub fn begin(&mut self, game: &mut Game) -> String {
        self.had = String::new();
        self.world = game.world.mark();
        self.wiped = game.world.wiped;
        let path = match &self.path {
            Some(p) => p.clone(),
            None => return String::new(),
        };
        let mine = part(&read(&path), &self.world, true);
        if mine.len() > 0 {
            let n = game.take_kept(&mine);
            eprintln!("worldvk: base: {} blocks from {}", n, path);
            self.had = mine.clone();
        }
        mine
    }

    // Once a frame.
    pub fn step(&mut self, game: &mut Game, dt: f32) {
        if self.path.is_none() {
            return;
        }
        if game.world.wiped != self.wiped || game.world.mark() != self.world {
            // another world, or this one from the beginning (typed, or from an edit file): nothing the player did took the blocks away.
            // What is in the file stays, for the next session; a tape could not have it put there now.
            eprintln!("worldvk: base: the world was changed; what is built from here on is not kept");
            self.path = None;
            return;
        }
        self.wait -= dt;
        if self.wait <= 0.0 {
            self.wait = EVERY;
            self.write(game);
        }
    }

    pub fn write(&mut self, game: &Game) {
        let path = match &self.path {
            Some(p) => p.clone(),
            None => return,
        };
        if game.world.wiped != self.wiped || game.world.mark() != self.world {
            return;
        }
        let now = game.kept();
        if now == self.had {
            return;
        }
        let old = read(&path);
        let text = format!("{}{}{}{}", HEAD, part(&old, &self.world, false), now, TAIL);
        if old.len() > 0 {
            let _ = std::fs::write(format!("{}.old", path), &old);
        }
        match std::fs::write(&path, text) {
            Ok(()) => self.had = now,
            Err(e) => {
                if !self.failed {
                    eprintln!("worldvk: base: cannot write {}: {}", path, e);
                }
                self.failed = true;
            }
        }
    }
}
