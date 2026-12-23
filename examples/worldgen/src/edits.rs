// worldgen::edits - hand-made changes on top of the seed (docs/design/edits.md): a short text that says what is different in one world.
// Plain data, its parser and the one question every generator asks (`gone`). No file access here.
//
// Everything is decided by a thing's own place, so that a chunk, its neighbour, its far variant and the distant stand-ins agree.

// What a removal takes. TREE is cacti and cypresses too; FENCE is picket, rail and board.
pub const TREE: u8 = 0;
pub const ROCK: u8 = 1;
pub const CAR: u8 = 2;
pub const LAMP: u8 = 3;
pub const POLE: u8 = 4;
pub const MAILBOX: u8 = 5;
pub const BIN: u8 = 6;
pub const BENCH: u8 = 7;
pub const HYDRANT: u8 = 8;
pub const SIGN: u8 = 9;
pub const SHED: u8 = 10;
pub const WASHING: u8 = 11;
pub const VEG: u8 = 12;
pub const FLOWERS: u8 = 13;
pub const TABLE: u8 = 14;
pub const SHRUB: u8 = 15;
pub const FENCE: u8 = 16;
pub const HEDGE: u8 = 17;
pub const PATH: u8 = 18;
pub const DRIVE: u8 = 19;
pub const PAVING: u8 = 20;
pub const SOIL: u8 = 21;
pub const ALL: u8 = 22;  // everything above, and the bushes
pub const BUSH: u8 = 23; // a bush: no file names one, only `all` takes it
pub const HOUSE: u8 = 24; // a house, by the middle of its footprint: `all` does not take it, a file must name it
pub const KINDS: [&str; 25] = ["tree", "rock", "car", "lamp", "pole", "mailbox", "bin", "bench", "hydrant", "sign", "shed", "washing", "veg", "flowers", "table", "shrub", "fence", "hedge", "path", "drive", "paving", "soil", "all", "bush", "house"];

// The variants of a placed tree (the first three are trees.rs's PINE, LEAFY and AUTUMN) and of a placed car (carmodel's styles).
pub const TREE_PINE: u8 = 0;
pub const TREE_LEAFY: u8 = 1;
pub const TREE_AUTUMN: u8 = 2;
pub const TREE_CYPRESS: u8 = 3;
pub const TREE_CACTUS: u8 = 4;
pub const TREES: [&str; 5] = ["pine", "leafy", "autumn", "cypress", "cactus"];
pub const CARS: [&str; 2] = ["sedan", "pickup"];

const PLACEABLE: [&str; 12] = ["tree", "rock", "car", "lamp", "mailbox", "bin", "bench", "hydrant", "sign", "shed", "table", "shrub"];

pub const DEFAULT_WITHIN: f64 = 12.0;
pub const MAX_WITHIN: f64 = 2000.0;
pub const MAX_EDITS: usize = 4000;
pub const MAX_PLACE: f64 = 1.0e8;
// A house's middle is no farther than this from its owner's place (town.rs `houses`): the chunk that lists it goes by that place,
// a removal by the middle.
pub const HOUSE_OFF: f64 = 1000.0;

#[derive(Clone, Copy)]
pub struct Removal {
    pub kind: u8,
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub line: u32,
}

#[derive(Clone, Copy)]
pub struct Place {
    pub kind: u8,    // TREE, ROCK, CAR or a dressing kind
    pub variant: u8, // TREE_* for a tree, the style for a car
    pub x: f64,
    pub y: f64,
    pub size: f64,   // tree and rock
    pub turn: f64,   // degrees: 0 east, 90 south
    pub paint: u32,  // car
    pub line: u32,
}

#[derive(Clone)]
pub struct Edits {
    pub world: String, // the seed's name; empty in an empty set
    pub organic: bool,
    pub removals: Vec<Removal>,
    pub places: Vec<Place>,
}

impl Edits {
    pub fn none() -> Edits {
        Edits { world: String::new(), organic: false, removals: Vec::new(), places: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.removals.len() == 0 && self.places.len() == 0
    }

    // Is the generated thing of `kind` whose own place is (x, y) taken away?
    pub fn gone(&self, kind: u8, x: f64, y: f64) -> bool {
        for i in 0..self.removals.len() {
            let r = &self.removals[i];
            // (`all` is what it was before there were houses to take: a file that clears trees goes on meaning that)
            if r.kind == kind || (r.kind == ALL && kind != HOUSE) {
                let dx = x - r.x;
                let dy = y - r.y;
                if dx * dx + dy * dy <= r.r * r.r {
                    return true;
                }
            }
        }
        false
    }

    // Those that can matter in the rectangle (x0, y0)-(x1, y1): the removals that reach into it and the placings in it.
    pub fn near(&self, x0: f64, y0: f64, x1: f64, y1: f64) -> Edits {
        let mut out = Edits::none();
        for i in 0..self.removals.len() {
            let r = self.removals[i];
            let dx = (x0 - r.x).max(r.x - x1).max(0.0);
            let dy = (y0 - r.y).max(r.y - y1).max(0.0);
            // a house counts by its reach: a chunk may list one whose middle is farther out than the chunk itself looks
            let reach = if r.kind == HOUSE { r.r + HOUSE_OFF } else { r.r };
            if dx * dx + dy * dy <= reach * reach {
                out.removals.push(r);
            }
        }
        for i in 0..self.places.len() {
            let p = self.places[i];
            if p.x >= x0 && p.x <= x1 && p.y >= y0 && p.y <= y1 {
                out.places.push(p);
            }
        }
        out
    }
}

// The 1000-unit chunk that holds a place: the one that draws what is placed there.
pub fn chunk_of(v: f64) -> i32 {
    (v / 1000.0).floor() as i32
}

fn find(list: &[&str], word: &str) -> Option<usize> {
    for i in 0..list.len() {
        if list[i] == word {
            return Some(i);
        }
    }
    None
}

fn words_of(list: &[&str]) -> String {
    let mut s = String::new();
    for i in 0..list.len() {
        if i > 0 {
            s.push_str(if i + 1 == list.len() { " or " } else { ", " });
        }
        s.push_str(list[i]);
    }
    s
}

// What is there instead of what was expected.
fn found(w: &[&str], i: usize) -> String {
    if i < w.len() {
        format!("found '{}'", w[i])
    } else {
        String::from("found the end of the line")
    }
}

// A finite number of at most MAX_PLACE either way.
fn number(w: &[&str], i: usize, what: &str) -> Result<f64, String> {
    if i < w.len() {
        if let Ok(v) = w[i].parse::<f64>() {
            if v.is_finite() && v.abs() <= MAX_PLACE {
                return Ok(v);
            }
        }
    }
    Err(format!("expected a number for {} (at most 1e8 either way), {}", what, found(w, i)))
}

fn removal(w: &[&str], line: u32) -> Result<Removal, String> {
    let mut kinds: Vec<&str> = KINDS.to_vec();
    kinds.remove(BUSH as usize); // no file names a bush
    let kind = match w.get(1) {
        Some(k) => {
            if find(&kinds, k).is_some() {
                find(&KINDS, k).map(|i| i as u8)
            } else {
                None
            }
        }
        None => None,
    };
    let kind = match kind {
        Some(k) => k,
        None => return Err(format!("expected a kind after 'remove' ({}), {}", words_of(&kinds), found(w, 1))),
    };
    let x = number(w, 2, "X")?;
    let y = number(w, 3, "Y")?;
    let mut r = DEFAULT_WITHIN;
    let mut end = 4;
    if w.len() > 4 {
        if w[4] != "within" {
            return Err(format!("expected 'within R' or the end of the line, {}", found(w, 4)));
        }
        r = number(w, 5, "R")?;
        if r < 0.0 || r > MAX_WITHIN {
            return Err(format!("expected R from 0 to {}, {}", MAX_WITHIN, found(w, 5)));
        }
        end = 6;
    }
    if w.len() > end {
        return Err(format!("expected the end of the line, {}", found(w, end)));
    }
    Ok(Removal { kind: kind, x: x, y: y, r: r, line: line })
}

fn placing(w: &[&str], line: u32) -> Result<Place, String> {
    let kind = match w.get(1) {
        Some(k) => {
            if find(&PLACEABLE, k).is_some() {
                find(&KINDS, k).map(|i| i as u8)
            } else {
                None
            }
        }
        None => None,
    };
    let kind = match kind {
        Some(k) => k,
        None => return Err(format!("expected a thing after 'place' ({}), {}", words_of(&PLACEABLE), found(w, 1))),
    };
    let mut p = Place { kind: kind, variant: 0, x: 0.0, y: 0.0, size: 1.0, turn: 0.0, paint: 0, line: line };
    let mut at = 2;
    if kind == TREE || kind == CAR {
        let list: &[&str] = if kind == TREE { &TREES } else { &CARS };
        let v = match w.get(2) {
            Some(k) => find(list, k),
            None => None,
        };
        p.variant = match v {
            Some(v) => v as u8,
            None => return Err(format!("expected {} after '{}', {}", words_of(list), w[1], found(w, 2))),
        };
        at = 3;
    }
    p.x = number(w, at, "X")?;
    p.y = number(w, at + 1, "Y")?;
    at += 2;
    let options: &[&str] = if kind == TREE || kind == ROCK {
        &["size"]
    } else if kind == CAR {
        &["turn", "paint"]
    } else {
        &["turn"]
    };
    let mut seen = [false; 3];
    while at < w.len() {
        if find(options, w[at]).is_none() {
            return Err(format!("expected {} or the end of the line for a {}, {}", words_of(options), w[1], found(w, at)));
        }
        let which = if w[at] == "size" { 0 } else if w[at] == "turn" { 1 } else { 2 };
        if seen[which] {
            return Err(format!("expected '{}' once, found it again", w[at]));
        }
        seen[which] = true;
        if which == 0 {
            p.size = number(w, at + 1, "S")?;
            if p.size < 0.5 || p.size > 2.0 {
                return Err(format!("expected a size from 0.5 to 2, {}", found(w, at + 1)));
            }
        } else if which == 1 {
            p.turn = number(w, at + 1, "D")?;
        } else {
            p.paint = match w.get(at + 1).map(|s| s.parse::<u32>()) {
                Some(Ok(n)) => n,
                _ => return Err(format!("expected a paint number, {}", found(w, at + 1))),
            };
        }
        at += 2;
    }
    Ok(p)
}

// Reads the whole text: every edit that is right, and every line that is not, with what is wrong with it.
pub fn read(text: &str) -> (Edits, Vec<(u32, String)>) {
    let mut e = Edits::none();
    let mut errors: Vec<(u32, String)> = Vec::new();
    let mut line = 0u32;
    let mut has_world = false;
    let mut tried_world = false;
    let mut said_first = false;
    let mut full = false;
    for raw in text.lines() {
        line += 1;
        let code = match raw.find('#') {
            Some(i) => &raw[..i],
            None => raw,
        };
        let w: Vec<&str> = code.split_whitespace().collect();
        if w.len() == 0 {
            continue;
        }
        if w[0] == "world" {
            if tried_world {
                errors.push((line, String::from("expected one 'world' line, found a second one")));
                continue;
            }
            tried_world = true;
            let grid = w.len() > 2 && w[2] == "grid";
            let organic = w.len() > 2 && w[2] == "organic";
            if w.len() != 3 || !(grid || organic) {
                errors.push((line, format!("expected 'world SEED grid|organic', found '{}'", code.trim())));
                continue;
            }
            has_world = true;
            e.world = String::from(w[1]);
            e.organic = organic;
            continue;
        }
        if !tried_world && !said_first {
            errors.push((line, format!("expected 'world SEED grid|organic' first, found '{}'", code.trim())));
            said_first = true;
        }
        if w[0] != "remove" && w[0] != "place" {
            errors.push((line, format!("expected 'remove' or 'place', {}", found(&w, 0))));
            continue;
        }
        if e.removals.len() + e.places.len() >= MAX_EDITS {
            if !full {
                errors.push((line, format!("expected at most {} edits, found more", MAX_EDITS)));
                full = true;
            }
            continue;
        }
        if w[0] == "remove" {
            match removal(&w, line) {
                Ok(r) => e.removals.push(r),
                Err(m) => errors.push((line, m)),
            }
        } else {
            match placing(&w, line) {
                Ok(p) => e.places.push(p),
                Err(m) => errors.push((line, m)),
            }
        }
    }
    if !has_world && !tried_world && !said_first {
        errors.push((line.max(1), String::from("expected a 'world SEED grid|organic' line, found none")));
    }
    (e, errors)
}

// One error as it is printed.
pub fn said(line: u32, what: &str) -> String {
    format!("line {}: {}", line, what)
}

// The edits of a text, or every bad line of it.
pub fn parse(text: &str) -> Result<Edits, Vec<String>> {
    let (e, errors) = read(text);
    if errors.len() == 0 {
        return Ok(e);
    }
    let mut out: Vec<String> = Vec::new();
    for i in 0..errors.len() {
        out.push(said(errors[i].0, &errors[i].1));
    }
    Err(out)
}
