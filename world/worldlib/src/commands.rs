// commands - the words of the console: one table of what there is and what it does, the values each word takes in the game that runs, and
// how a line begun could go on. The console (worldvk's console.rs) shows its list, `help WORD` and what Tab offers from here; it runs the
// commands itself. A command added there (or in the editor, or in survive.rs's `command`) gets its row in COMMANDS, and is then
// listed, explained and completed. No renderer: editcheck drives it.

use survival::{craft, fit, item, npc, structure};
use worldgen::edits;
use worldgen::roads::{floor_div, OMT_F, TOWN_REGION};
use worldgen::townname::town_name;

use crate::game::Game;
use crate::landmarks::named;
use crate::markers::world_of;
use crate::people;

// When a word is there.
#[derive(Clone, Copy, PartialEq)]
pub enum When {
    Always,
    Bikes,
    Look,     // the richer look
    Clock,    // the look, or survival's own clock
    Open,     // not in survival
    Survival,
    Hunts,    // survival's modes that have it
    Crates,
    Beacon,
    Blueprints,
}

#[derive(Clone, Copy)]
pub struct Command {
    pub word: &'static str,
    pub group: &'static str,
    pub usage: &'static str, // what follows the word
    pub help: &'static str,
    pub when: When,
}

const fn row(group: &'static str, word: &'static str, usage: &'static str, when: When, help: &'static str) -> Command {
    Command { word: word, group: group, usage: usage, help: help, when: when }
}

pub const GROUPS: [&str; 7] = ["GO", "DRIVE", "SKY", "FIGHT", "BUILD", "LOOK", "OTHER"];

pub const COMMANDS: [Command; 42] = [
    row("GO", "tp", "PLACE, or X Y", When::Always, "go to a place: a town, an airfield, a marker, or coordinates"),
    row("GO", "heli", "", When::Always, "to the nearest airfield, beside the helicopter"),
    row("GO", "plane", "", When::Always, "to the nearest airfield, beside the aeroplane"),
    row("GO", "jump", "METRES", When::Always, "skydive from so many metres up (600); Space opens"),
    row("GO", "towns", "", When::Always, "the towns around, nearest first"),
    row("GO", "markers", "", When::Always, "the map's markers; a right click on the map sets one"),
    row("GO", "where", "", When::Always, "where you are, in the units of tp X Y"),
    row("GO", "map", "", When::Always, "open or close the map (M)"),
    row("DRIVE", "car", "TYPE PAINT", When::Always, "drive a car; the paint is 0 to 7"),
    row("DRIVE", "bike", "", When::Bikes, "a bicycle beside you"),
    row("SKY", "time", "HH:MM", When::Clock, "set the time of day (; types a colon)"),
    row("SKY", "weather", "KIND", When::Look, "hold a weather; auto: the world's own"),
    row("FIGHT", "give", "ITEM COUNT", When::Survival, "put an item into the bag"),
    row("FIGHT", "fit", "PART", When::Survival, "fit a part to the gun in the hands; none takes all off"),
    row("FIGHT", "heal", "", When::Survival, "full health, food and water"),
    row("FIGHT", "night", "", When::Survival, "night falls now"),
    row("FIGHT", "npc", "WHO", When::Survival, "people: bandit, scavenger, builder, a level, how many; list, clear"),
    row("FIGHT", "zombies", "COUNT", When::Survival, "zombies come at you (6, at most 40)"),
    row("FIGHT", "band", "", When::Hunts, "a band comes now"),
    row("FIGHT", "brute", "", When::Hunts, "a brute comes now"),
    row("FIGHT", "horde", "", When::Hunts, "a horde comes now"),
    row("FIGHT", "stalker", "", When::Hunts, "something follows you"),
    row("FIGHT", "crate", "", When::Crates, "a supply crate is dropped"),
    row("FIGHT", "tower", "on or off", When::Beacon, "the radio tower's power"),
    row("FIGHT", "fly", "", When::Survival, "fly freely, and back"),
    row("FIGHT", "onslaught", "", When::Open, "the zombie horde begins (O)"),
    row("BUILD", "place", "THING X Y turn D size S", When::Always, "put a thing where you look, or at X Y"),
    row("BUILD", "remove", "KIND X Y within R", When::Always, "take away what you look at, or what is there"),
    row("BUILD", "what", "", When::Always, "what you look at"),
    row("BUILD", "undo", "", When::Always, "take back the last change to the world"),
    row("BUILD", "save", "FILE", When::Always, "write the changes; no FILE: where they came from"),
    row("BUILD", "edits", "", When::Always, "how many changes there are, and which file"),
    row("BUILD", "edit", "", When::Always, "edit mode, on or off: aim and click (F2)"),
    row("BUILD", "craft", "RECIPE", When::Survival, "plan something to craft; list, feed, finish, clear"),
    row("BUILD", "fort", "PIECE", When::Blueprints, "plan what makes a house fast; list"),
    row("LOOK", "outfit", "PART VALUE", When::Always, "what you wear; random, reset"),
    row("LOOK", "pack", "KIND", When::Always, "the pack on your back"),
    row("LOOK", "hat", "KIND", When::Always, "the hat on your head"),
    row("OTHER", "help", "COMMAND", When::Always, "what a command does and takes; help edit: changing the world"),
    row("OTHER", "clear", "", When::Always, "empty the console"),
    row("OTHER", "settings", "", When::Always, "the settings menu (Esc)"),
    row("OTHER", "crash", "later", When::Always, "end the game, for tests"),
];

// A way a word could go on.
#[derive(Clone)]
pub struct Choice {
    pub word: String,
    pub note: String,
}

// How a line could go on: its text from `start` is what the choices would replace.
pub struct Offer {
    pub start: usize,
    pub choices: Vec<Choice>, // those that begin as the text does first
    pub begin: usize,         // how many of them do
    pub hint: String,         // the command typed, what it takes and does ("" before there is one)
}

impl Offer {
    pub fn none() -> Offer {
        Offer { start: 0, choices: Vec::new(), begin: 0, hint: String::new() }
    }
}

pub fn there(game: &Game, look: bool, when: When) -> bool {
    let mode = match &game.survival {
        Some(s) => Some(s.mode),
        None => None,
    };
    match when {
        When::Always => true,
        When::Bikes => game.bikes.is_some(),
        When::Look => look,
        When::Clock => look || mode.is_some(),
        When::Open => mode.is_none(),
        When::Survival => mode.is_some(),
        When::Hunts => mode.map_or(false, |m| m.hunts),
        When::Crates => mode.map_or(false, |m| m.crates),
        When::Beacon => mode.map_or(false, |m| m.beacon),
        When::Blueprints => mode.map_or(false, |m| m.blueprint_build),
    }
}

pub fn find(word: &str) -> Option<Command> {
    for i in 0..COMMANDS.len() {
        if COMMANDS[i].word == word {
            return Some(COMMANDS[i]);
        }
    }
    None
}

// "give ITEM COUNT - put an item into the bag"
fn told(c: &Command) -> String {
    let gap = if c.usage.is_empty() { "" } else { " " };
    format!("{}{}{} - {}", c.word, gap, c.usage, c.help)
}

// Every word there is in this game, a row for each group.
pub fn overview(game: &Game, look: bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for g in GROUPS.iter() {
        let mut line = format!("{:<6}", g);
        for c in COMMANDS.iter() {
            if c.group == *g && there(game, look, c.when) {
                line.push_str("  ");
                line.push_str(c.word);
            }
        }
        out.push(line);
    }
    out
}

// `help WORD`: what it does, and the values it takes.
pub fn explain(game: &Game, look: bool, word: &str) -> Vec<String> {
    let c = match find(word) {
        Some(c) => c,
        None => return vec![format!("no command {}", word)],
    };
    let mut out = vec![told(&c)];
    if !there(game, look, c.when) {
        out.push("(not in this game)".to_string());
    }
    if word == "help" {
        return out;
    }
    let list = values(game, look, &[word]);
    if !list.is_empty() {
        let mut line = String::from("  ");
        for i in 0..list.len() {
            if i > 0 {
                line.push_str("  ");
            }
            line.push_str(&list[i].word);
        }
        out.push(line);
    }
    out
}

fn small(text: &str) -> String {
    text.to_ascii_lowercase()
}

fn add(out: &mut Vec<Choice>, word: &str, note: &str) {
    for c in out.iter() {
        if c.word == word {
            return;
        }
    }
    out.push(Choice { word: word.to_string(), note: note.to_string() });
}

fn add_all(out: &mut Vec<Choice>, words: &[&str], note: &str) {
    for w in words.iter() {
        add(out, w, note);
    }
}

// Names as they are shown, as words one can type: "Field Pack" is field_pack.
fn add_names(out: &mut Vec<Choice>, names: &[&str]) {
    for n in names.iter() {
        add(out, &small(n).replace(" ", "_"), "");
    }
}

fn kind_word(kind: item::Kind) -> &'static str {
    match kind {
        item::Kind::Food => "food",
        item::Kind::Drink => "drink",
        item::Kind::Heal => "medicine",
        item::Kind::Weapon => "weapon",
        item::Kind::Ammo => "ammunition",
        item::Kind::Material => "material",
        item::Kind::Gear => "clothing",
        item::Kind::Part => "gun part",
    }
}

fn metres(units: f64) -> String {
    let m = units * 0.03;
    if m < 1000.0 { format!("{} m", m as i64) } else { format!("{:.1} km", m / 1000.0) }
}

// What may stand after the words `before` (the command first).
fn values(game: &Game, look: bool, before: &[&str]) -> Vec<Choice> {
    let mut out: Vec<Choice> = Vec::new();
    let n = before.len();
    let first = before[0];
    let second = if n > 1 { before[1] } else { "" };
    if first == "tp" && n == 1 {
        add(&mut out, "town", "the nearest town, or: town NUMBER");
        add(&mut out, "airfield", "the nearest airfield");
        if game.cars.is_some() {
            add(&mut out, "car", "beside the nearest parked car");
        }
        if game.boats.is_some() && game.world.island != 0 {
            add(&mut out, "boat", "the nearest boat at a shore");
        }
        add(&mut out, "marker", "a marker of the map, by its name");
        add(&mut out, "spawn", "where the world starts");
        add(&mut out, "back", "where the last tp left from");
        if game.world.island != 0 {
            add(&mut out, "coast", "the nearest beach");
        }
        add(&mut out, "wardrobe", "the nearest wardrobe");
        if let Some(net) = game.world.cache.laid(&game.world.seed) {
            for l in named(net).iter() {
                add(&mut out, l.word, l.name);
            }
        }
    } else if first == "tp" && second == "town" && n == 2 {
        let towns = game.towns_near();
        for i in 0..towns.len() {
            let (far, x, y) = towns[i];
            let rx = floor_div((x / OMT_F + 0.5).floor() as i32 + TOWN_REGION / 2, TOWN_REGION);
            let ry = floor_div((y / OMT_F + 0.5).floor() as i32 + TOWN_REGION / 2, TOWN_REGION);
            let name = town_name(&game.world.seed, rx, ry).to_english();
            add(&mut out, &format!("{}", i + 1), &format!("{}, {}", name, metres(far)));
        }
    } else if first == "tp" && second == "marker" {
        for i in game.markers.here(&world_of(&game.world)).iter() {
            add(&mut out, &game.markers.list[*i].name, "");
        }
    } else if first == "car" && n == 1 {
        add_all(&mut out, &["sedan", "hatch", "estate", "pickup", "van", "police", "sports", "suv", "truck", "ambulance"], "");
    } else if first == "car" && n == 2 {
        add_all(&mut out, &["0", "1", "2", "3", "4", "5", "6", "7"], "paint");
    } else if first == "time" && n == 1 {
        add(&mut out, "06:00", "dawn");
        add(&mut out, "12:00", "noon");
        add(&mut out, "18:30", "evening");
        add(&mut out, "21:30", "dusk");
        add(&mut out, "00:00", "midnight");
    } else if first == "weather" && n == 1 {
        add_all(&mut out, &worldgen::weather::WORDS, "");
        add(&mut out, "mist", "a misty night's, at any hour");
        add(&mut out, "auto", "the world's own");
        add(&mut out, "off", "none");
    } else if first == "give" && n == 1 {
        for i in 0..item::COUNT {
            let d = item::def(i as item::ItemId);
            add(&mut out, item::WORDS[i], &format!("{}, {}", d.name, kind_word(d.kind)));
        }
    } else if first == "fit" && n == 1 {
        for i in 0..item::COUNT {
            if fit::slot_of(i as item::ItemId).is_some() {
                add(&mut out, item::WORDS[i], item::def(i as item::ItemId).name);
            }
        }
        add(&mut out, "none", "take all off");
    } else if first == "tower" && n == 1 {
        add_all(&mut out, &["on", "off"], "");
    } else if first == "craft" && n == 1 {
        add(&mut out, "list", "every recipe");
        add(&mut out, "feed", "put what you have into the plan");
        add(&mut out, "finish", "make it");
        add(&mut out, "clear", "give the parts back");
        for i in 0..craft::count(game.survival.as_ref().map_or(false, |s| s.arms)) {
            let r = craft::def(i as u8);
            add(&mut out, r.key, r.name);
        }
    } else if first == "fort" && n == 1 {
        add(&mut out, "list", "every piece");
        for k in 0..structure::KINDS {
            add(&mut out, structure::key(k), structure::name(k));
        }
    } else if first == "npc" && n == 1 {
        for r in npc::ROLES {
            add(&mut out, r.name(), &format!("one comes; {} if nothing else is said", r.usual().name()));
        }
        add(&mut out, "raid", "a band comes looking for you");
        add(&mut out, "list", "who is awake, and what they do");
        add(&mut out, "watch", "what each knows and does, over its head");
        add(&mut out, "tune", "a number of a level, for those who come from now on");
        add(&mut out, "clear", "all gone");
    } else if first == "npc" && second == "tune" {
        if n == 2 {
            for l in npc::ALL_LEVELS {
                add(&mut out, l.name(), "");
            }
            add(&mut out, "all", "every level");
        } else if n == 3 {
            add_all(&mut out, &npc::NAMES, "");
        }
    } else if first == "npc" && npc::Role::find(second).is_some() {
        for l in npc::ALL_LEVELS {
            add(&mut out, l.name(), "its level");
        }
        for t in npc::NATURES {
            add(&mut out, t.name(), "how it meets you");
        }
        add_all(&mut out, &["2", "3", "4", "5"], "how many: a band");
    } else if first == "crash" && n == 1 {
        add(&mut out, "later", "when the frame is drawn");
    } else if first == "outfit" && n == 1 {
        add_all(&mut out, &["top", "color", "pants", "vest", "pack", "hat", "hair", "haircolor", "skin"], "");
        add(&mut out, "random", "all of it by chance");
        add(&mut out, "reset", "as at the start");
    } else if (first == "outfit" && n == 2) || ((first == "pack" || first == "hat") && n == 1) {
        match if n == 2 { second } else { first } {
            "top" => add_names(&mut out, &people::TOP_NAMES),
            "color" => add_names(&mut out, &people::TOP_COLOR_NAMES),
            "pants" => add_names(&mut out, &people::PANTS_NAMES),
            "vest" => add_all(&mut out, &["on", "off"], ""),
            "pack" => add_names(&mut out, &people::PACK_NAMES),
            "hat" => add_names(&mut out, &people::HAT_NAMES),
            "hair" => add_names(&mut out, &people::HAIR_NAMES),
            "haircolor" => add_names(&mut out, &people::HAIR_COLOR_NAMES),
            "skin" => add_names(&mut out, &people::SKIN_NAMES),
            _ => {}
        }
    } else if first == "help" && n == 1 {
        for c in COMMANDS.iter() {
            if there(game, look, c.when) {
                add(&mut out, c.word, c.help);
            }
        }
    } else if first == "place" || first == "remove" {
        edit_values(first == "place", before, &mut out);
    }
    out
}

// The editor's two long lines (worldgen::edits has their grammar).
fn edit_values(place: bool, before: &[&str], out: &mut Vec<Choice>) {
    let n = before.len();
    let second = if n > 1 { before[1] } else { "" };
    if n == 1 {
        if place {
            add_all(out, &edits::PLACEABLE, "");
        } else {
            for k in 0..edits::KINDS.len() {
                if k != edits::BUSH as usize {
                    add(out, edits::KINDS[k], ""); // (no line names a bush)
                }
            }
            add(out, "furniture", "all that stands in a house");
        }
        add_all(out, &edits::FURNITURE, "furniture");
        return;
    }
    if place && n == 2 {
        match second {
            "tree" => add_all(out, &edits::TREES, ""),
            "car" => add_all(out, &edits::CARS, ""),
            "house" => add_all(out, &edits::SIZES, ""),
            _ => {}
        }
    }
    match before[n - 1] {
        "shape" => {
            add_all(out, &edits::SHAPES, "");
            return;
        }
        "door" => {
            add_all(out, &edits::SIDES, "");
            return;
        }
        // a number follows these
        "turn" | "size" | "paint" | "within" | "floor" | "storeys" | "walls" | "roof" | "wide" | "deep" | "high" | "up" | "look" => return,
        _ => {}
    }
    let inside = edits::FURNITURE.iter().any(|f| *f == second) || second == "furniture";
    let mut options: Vec<&str> = Vec::new();
    if inside {
        options.push("floor");
    }
    if !place {
        options.push("within");
    } else if inside {
        options.extend_from_slice(&["turn", "wide", "deep", "high", "up", "look"]);
    } else if second == "house" {
        options.extend_from_slice(&["turn", "storeys", "walls", "roof", "shape", "door"]);
    } else if second == "car" {
        options.extend_from_slice(&["turn", "paint"]);
    } else if second == "tree" || second == "rock" {
        options.push("size");
    } else {
        options.push("turn");
    }
    for o in options.iter() {
        if !before.iter().any(|w| w == o) {
            add(out, o, "");
        }
    }
}

// How the line could go on. The words that begin as the last one does come first, then those that have it somewhere inside, then those
// whose note begins with it or has a word that does ("canned" finds beans, a town is found by its name).
pub fn offer(game: &Game, look: bool, line: &str) -> Offer {
    let lead = line.len() - line.trim_start().len();
    let mut start = match line.rfind(' ') {
        Some(i) => i + 1,
        None => 0,
    };
    let mut before: Vec<&str> = line[..start].split_whitespace().collect();
    if before.len() >= 2 && before[0] == "tp" && before[1] == "marker" {
        // a marker's name may have spaces: it is all that is left of the line
        start = lead + line[lead..].find("marker").unwrap_or(0) + 7;
        before.truncate(2);
    }
    let text = small(&line[start..]);
    let mut all: Vec<Choice> = Vec::new();
    let mut hint = String::new();
    if before.is_empty() {
        for c in COMMANDS.iter() {
            if there(game, look, c.when) {
                add(&mut all, c.word, c.help);
            }
        }
        if let Some(c) = find(&text) {
            hint = told(&c);
        }
    } else {
        match find(before[0]) {
            Some(c) => {
                hint = told(&c);
                if there(game, look, c.when) {
                    all = values(game, look, &before);
                }
            }
            None => hint = format!("no command {}", before[0]),
        }
    }
    let mut ranked: [Vec<Choice>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for c in all.iter() {
        let word = small(&c.word);
        let by_note = !before.is_empty() && small(&c.note).split(' ').any(|w| w.starts_with(text.as_str()));
        let rank = if word.starts_with(text.as_str()) {
            0
        } else if word.contains(text.as_str()) {
            1
        } else if by_note {
            2
        } else {
            continue;
        };
        ranked[rank].push(c.clone());
    }
    let begin = ranked[0].len();
    let mut choices: Vec<Choice> = Vec::new();
    for r in ranked.iter() {
        choices.extend_from_slice(r);
    }
    Offer { start: start, choices: choices, begin: begin, hint: hint }
}

// What Tab can add without choosing: the longest beginning that all the words which begin as the text does have in common. Empty if
// there is none, or if it is no longer than the text.
pub fn common(offer: &Offer, line: &str) -> String {
    let typed = line.len() - offer.start;
    if offer.begin == 0 {
        return String::new();
    }
    let first: Vec<char> = offer.choices[0].word.chars().collect();
    let mut n = first.len();
    for i in 1..offer.begin {
        let mut k = 0;
        for c in offer.choices[i].word.chars() {
            if k >= n || first[k] != c {
                break;
            }
            k += 1;
        }
        n = k;
    }
    let mut out = String::new();
    for i in 0..n {
        out.push(first[i]);
    }
    if out.len() > typed { out } else { String::new() }
}
