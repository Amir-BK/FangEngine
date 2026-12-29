// worldgen::edits - hand-made changes on top of the seed (docs/design/edits.md): a short text that says what is different in one world.
// Plain data, its parser and the one question every generator asks (`gone`). No file access here.
//
// Everything is decided by a thing's own place, so that a chunk, its neighbour, its far variant and the distant stand-ins agree.

use crate::furnish;
use crate::organic_rng::{js_cos, js_sin};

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

// Furniture, by furnish.rs's kind numbers: names that nothing outdoors has (`table` and `lamp` stay the garden's and the street's).
pub const FURNITURE: [&str; furnish::KINDS] = [
    "bed", "nightstand", "table-lamp", "wardrobe", "dresser", "desk", "chair", "bookshelf", "sofa", "armchair", "coffee-table", "tv", "rug",
    "dining-table", "counter", "stove", "fridge", "kitchen-sink", "bath", "toilet", "basin", "floor-lamp", "plant", "picture", "mirror", "shoe-cabinet", "coat-stand",
];
pub const ALL_FURNITURE: u8 = furnish::KINDS as u8; // `remove furniture`: all that the seed put into a house
pub const MAX_FLOOR: u32 = 10; // the control tower's

// The variants of a placed tree (the first three are trees.rs's PINE, LEAFY and AUTUMN) and of a placed car (carmodel's styles).
pub const TREE_PINE: u8 = 0;
pub const TREE_LEAFY: u8 = 1;
pub const TREE_AUTUMN: u8 = 2;
pub const TREE_CYPRESS: u8 = 3;
pub const TREE_CACTUS: u8 = 4;
pub const TREES: [&str; 5] = ["pine", "leafy", "autumn", "cypress", "cactus"];
pub const CARS: [&str; 2] = ["sedan", "pickup"];

pub const PLACEABLE: [&str; 13] = ["tree", "rock", "car", "lamp", "mailbox", "bin", "bench", "hydrant", "sign", "shed", "table", "shrub", "house"];

// A placed house: its sizes (`variant`), width across the front by depth, its shapes and the side of its front door.
pub const SIZES: [&str; 3] = ["small", "medium", "large"];
pub const HOUSE_SIZES: [[f64; 2]; 3] = [[512.0, 416.0], [608.0, 480.0], [768.0, 544.0]];
pub const SHAPE_LONG: u8 = 0;  // a gable along the street
pub const SHAPE_FRONT: u8 = 1; // one facing it
pub const SHAPE_FLAT: u8 = 2;
pub const SHAPES: [&str; 3] = ["long", "front", "flat"];
pub const SIDES: [&str; 2] = ["left", "right"]; // of the door, seen from the street
pub const TAKEN_ROUND: f64 = 40.0; // a placed house takes what stands in its footprint or this near it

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

// A removal indoors. The generators outdoors never look at these; a house's furniture is edited when it has been made (worldlib's
// housewalk.rs, PlanSlot::apply).
#[derive(Clone, Copy)]
pub struct PieceRemoval {
    pub kind: u8,  // furnish.rs's, or ALL_FURNITURE
    pub floor: u8, // 1 the ground floor; 0 every floor (`remove furniture` without one)
    pub x: f64,
    pub y: f64,
    pub r: f64,    // 0 for `remove furniture`, whose measure is the house
    pub line: u32,
}

// A piece a file places indoors, as its line says it (what it leaves out is furnish.rs's first choice).
#[derive(Clone, Copy)]
pub struct PiecePlace {
    pub kind: u8,
    pub floor: u8,         // 1 the ground floor
    pub x: f64,
    pub y: f64,
    pub turn: f64,         // degrees: 0 east, 90 south, the way its front looks
    pub wide: f64,
    pub deep: f64,
    pub high: f64,
    pub up: f64,           // its bottom above the floor
    pub look: Option<u32>, // the piece's tint; None: that of the room's own piece of the kind
    pub line: u32,
}

#[derive(Clone, Copy)]
pub struct Place {
    pub kind: u8,    // TREE, ROCK, CAR, a dressing kind or HOUSE
    pub variant: u8, // TREE_* for a tree, the style for a car, the size of a house
    pub x: f64,      // a house: the middle of its footprint
    pub y: f64,
    pub size: f64,   // tree and rock
    pub turn: f64,   // degrees: 0 east, 90 south
    pub paint: u32,  // car
    pub storeys: u8, // house, as the four below
    pub walls: u8,
    pub roof: u8,
    pub shape: u8,
    pub door: i8,    // +1 left, -1 right: the sign of the door's place along the house's `a` axis (-fy, fx)
    pub fx: f64,     // where a house's front door looks: `turn` as a vector
    pub fy: f64,
    pub line: u32,
}

impl Place {
    // A placed house's width across its front and its depth.
    pub fn dimensions(&self) -> (f64, f64) {
        let s = HOUSE_SIZES[self.variant as usize];
        (s[0], s[1])
    }

    // How far (x, y) is from a placed house's footprint, 0 in it.
    pub fn from_footprint(&self, x: f64, y: f64) -> f64 {
        let (w, d) = self.dimensions();
        let dx = x - self.x;
        let dy = y - self.y;
        let a = ((dy * self.fx - dx * self.fy).abs() - w * 0.5).max(0.0);
        let f = ((dx * self.fx + dy * self.fy).abs() - d * 0.5).max(0.0);
        (a * a + f * f).sqrt()
    }
}

#[derive(Clone)]
pub struct Edits {
    pub world: String, // the seed's name; empty in an empty set
    pub organic: bool,
    pub removals: Vec<Removal>,
    pub places: Vec<Place>,
    pub pieces_gone: Vec<PieceRemoval>,
    pub pieces_placed: Vec<PiecePlace>,
}

impl Edits {
    pub fn none() -> Edits {
        Edits { world: String::new(), organic: false, removals: Vec::new(), places: Vec::new(), pieces_gone: Vec::new(), pieces_placed: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.removals.len() == 0 && self.places.len() == 0 && self.pieces_gone.len() == 0 && self.pieces_placed.len() == 0
    }

    // Is the generated thing of `kind` whose own place is (x, y) taken away: by a removal, or by a placed house that stands there? No
    // house is taken by a house.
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
        if kind != HOUSE {
            for i in 0..self.places.len() {
                let p = &self.places[i];
                if p.kind == HOUSE && p.from_footprint(x, y) <= TAKEN_ROUND {
                    return true;
                }
            }
        }
        false
    }

    // The removal by which just the thing whose own place is (x, y) was knocked down in the game (worldlib's World::break_things), not one of a
    // circle that an edit file clears: its radius, which of a length of fence says the way it fell.
    pub fn knocked(&self, kind: u8, x: f64, y: f64) -> Option<f64> {
        self.removals.iter().rev().find(|r| r.kind == kind && r.r < 2.0 && (r.x - x).abs() < 0.05 && (r.y - y).abs() < 0.05).map(|r| r.r)
    }

    // Those that can matter in the rectangle (x0, y0)-(x1, y1): the removals that reach into it, the placings in it, and the placed
    // houses that reach into it (their ground and what they take). No furniture: nothing outdoors asks for it.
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
            let out_by = if p.kind == HOUSE { HOUSE_OFF } else { 0.0 };
            if p.x >= x0 - out_by && p.x <= x1 + out_by && p.y >= y0 - out_by && p.y <= y1 + out_by {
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

// A whole number from `lo` to `hi`, the value of an option.
fn whole(w: &[&str], i: usize, what: &str, lo: u32, hi: u32) -> Result<u8, String> {
    if i < w.len() {
        if let Ok(n) = w[i].parse::<u32>() {
            if n >= lo && n <= hi {
                return Ok(n as u8);
            }
        }
    }
    Err(format!("expected {} from {} to {}, {}", what, lo, hi, found(w, i)))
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
        None => return Err(format!("expected a kind after 'remove' ({}; indoors: furniture, or a piece such as sofa or table-lamp), {}", words_of(&kinds), found(w, 1))),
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

// `remove KIND X Y [floor N] [within R]` for a piece's name, `remove furniture X Y [floor N]` for a house's.
fn piece_removal(w: &[&str], line: u32) -> Result<PieceRemoval, String> {
    let kind = match find(&FURNITURE, w[1]) {
        Some(i) => i as u8,
        None => ALL_FURNITURE,
    };
    let all = kind == ALL_FURNITURE;
    let x = number(w, 2, "X")?;
    let y = number(w, 3, "Y")?;
    let mut floor = if all { 0 } else { 1 };
    let mut r = if all { 0.0 } else { DEFAULT_WITHIN };
    let mut end = 4;
    let mut can = if all { "'floor N' or the end of the line" } else { "'floor N', 'within R' or the end of the line" };
    if w.len() > end && w[end] == "floor" {
        floor = whole(w, end + 1, "a floor", 1, MAX_FLOOR)?;
        end += 2;
        can = if all { "the end of the line" } else { "'within R' or the end of the line" };
    }
    if !all && w.len() > end && w[end] == "within" {
        r = number(w, end + 1, "R")?;
        if r < 0.0 || r > MAX_WITHIN {
            return Err(format!("expected R from 0 to {}, {}", MAX_WITHIN, found(w, end + 1)));
        }
        end += 2;
        can = "the end of the line";
    }
    if w.len() > end {
        return Err(format!("expected {}, {}", can, found(w, end)));
    }
    Ok(PieceRemoval { kind: kind, floor: floor, x: x, y: y, r: r, line: line })
}

// `place KIND X Y` for a piece's name, with its options in any order.
fn piece_placing(w: &[&str], line: u32) -> Result<PiecePlace, String> {
    let kind = match find(&FURNITURE, w[1]) {
        Some(i) => i as u8,
        None => return Err(format!("expected one piece a line after 'place', such as sofa or table-lamp, {}", found(w, 1))),
    };
    let x = number(w, 2, "X")?;
    let y = number(w, 3, "Y")?;
    let size = furnish::first_size(kind);
    let mut p = PiecePlace { kind: kind, floor: 1, x: x, y: y, turn: 0.0, wide: size[0], deep: size[1], high: size[2], up: furnish::first_up(kind), look: None, line: line };
    let rising: [&str; 7] = ["floor", "turn", "wide", "deep", "high", "look", "up"];
    let standing: [&str; 6] = ["floor", "turn", "wide", "deep", "high", "look"];
    let options: &[&str] = if furnish::may_rise(kind) { &rising } else { &standing };
    let mut seen = [false; 7];
    let mut at = 4;
    while at < w.len() {
        let which = match find(options, w[at]) {
            Some(i) => i,
            None => return Err(format!("expected {} or the end of the line for the {}, {}", words_of(options), w[1], found(w, at))),
        };
        if seen[which] {
            return Err(format!("expected '{}' once, found it again", w[at]));
        }
        seen[which] = true;
        if w[at] == "floor" {
            p.floor = whole(w, at + 1, "a floor", 1, MAX_FLOOR)?;
        } else if w[at] == "turn" {
            p.turn = number(w, at + 1, "D")?;
        } else if w[at] == "look" {
            p.look = match w.get(at + 1).map(|s| s.parse::<u32>()) {
                Some(Ok(n)) => Some(n),
                _ => return Err(format!("expected a look from 0 to 4294967295, {}", found(w, at + 1))),
            };
        } else if w[at] == "up" {
            p.up = number(w, at + 1, "U")?;
            if p.up < 0.0 || p.up > furnish::CEILING {
                return Err(format!("expected up from 0 to {}, {}", furnish::CEILING, found(w, at + 1)));
            }
        } else {
            let (which, what) = if w[at] == "wide" { (0, "a width") } else if w[at] == "deep" { (1, "a depth") } else { (2, "a height") };
            let v = number(w, at + 1, if which == 0 { "W" } else if which == 1 { "D" } else { "H" })?;
            let (lo, hi) = furnish::size_limits(kind, which);
            if v < lo || v > hi {
                return Err(format!("expected {} from {} to {} for the {}, {}", what, lo, hi, w[1], found(w, at + 1)));
            }
            if which == 0 {
                p.wide = v;
            } else if which == 1 {
                p.deep = v;
            } else {
                p.high = v;
            }
        }
        at += 2;
    }
    Ok(p)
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
    let mut p = Place { kind: kind, variant: 0, x: 0.0, y: 0.0, size: 1.0, turn: 0.0, paint: 0, storeys: 0, walls: 0, roof: 0, shape: SHAPE_LONG, door: 1, fx: 1.0, fy: 0.0, line: line };
    let mut at = 2;
    if kind == TREE || kind == CAR || kind == HOUSE {
        let list: &[&str] = if kind == TREE { &TREES } else if kind == CAR { &CARS } else { &SIZES };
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
    } else if kind == HOUSE {
        &["turn", "storeys", "walls", "roof", "shape", "door"]
    } else {
        &["turn"]
    };
    let mut seen = [false; 6];
    while at < w.len() {
        let which = match find(options, w[at]) {
            Some(i) => i,
            None => return Err(format!("expected {} or the end of the line for a {}, {}", words_of(options), w[1], found(w, at))),
        };
        if seen[which] {
            return Err(format!("expected '{}' once, found it again", w[at]));
        }
        seen[which] = true;
        if w[at] == "size" {
            p.size = number(w, at + 1, "S")?;
            if p.size < 0.5 || p.size > 2.0 {
                return Err(format!("expected a size from 0.5 to 2, {}", found(w, at + 1)));
            }
        } else if w[at] == "turn" {
            p.turn = number(w, at + 1, "D")?;
        } else if w[at] == "paint" {
            p.paint = match w.get(at + 1).map(|s| s.parse::<u32>()) {
                Some(Ok(n)) => n,
                _ => return Err(format!("expected a paint number, {}", found(w, at + 1))),
            };
        } else if w[at] == "storeys" {
            p.storeys = whole(w, at + 1, "storeys", 1, 3)?;
        } else if w[at] == "walls" {
            p.walls = whole(w, at + 1, "walls", 0, 3)?;
        } else if w[at] == "roof" {
            p.roof = whole(w, at + 1, "roof", 0, 3)?;
        } else if w[at] == "shape" {
            p.shape = match w.get(at + 1).and_then(|s| find(&SHAPES, s)) {
                Some(i) => i as u8,
                None => return Err(format!("expected {} after 'shape', {}", words_of(&SHAPES), found(w, at + 1))),
            };
        } else {
            p.door = match w.get(at + 1).and_then(|s| find(&SIDES, s)) {
                Some(i) => if i == 0 { 1 } else { -1 },
                None => return Err(format!("expected {} after 'door', {}", words_of(&SIDES), found(w, at + 1))),
            };
        }
        at += 2;
    }
    if kind == HOUSE {
        if p.storeys == 0 {
            p.storeys = if p.variant == 0 { 1 } else { 2 };
        }
        let a = p.turn * (3.141592653589793 / 180.0);
        p.fx = js_cos(a);
        p.fy = js_sin(a);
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
        if e.removals.len() + e.places.len() + e.pieces_gone.len() + e.pieces_placed.len() >= MAX_EDITS {
            if !full {
                errors.push((line, format!("expected at most {} edits, found more", MAX_EDITS)));
                full = true;
            }
            continue;
        }
        if w[0] == "remove" && w.len() > 1 && (w[1] == "furniture" || find(&FURNITURE, w[1]).is_some()) {
            match piece_removal(&w, line) {
                Ok(r) => e.pieces_gone.push(r),
                Err(m) => errors.push((line, m)),
            }
        } else if w[0] == "place" && w.len() > 1 && (w[1] == "furniture" || find(&FURNITURE, w[1]).is_some()) {
            match piece_placing(&w, line) {
                Ok(p) => e.pieces_placed.push(p),
                Err(m) => errors.push((line, m)),
            }
        } else if w[0] == "remove" {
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
