// stagefile - the text of a scene (docs/design/scenes.md, "The file"): who is there, what they are told and when, and the camera's shots. Plain data
// and its reader; stage.rs plays it. Places stay as they are written, metres from the origin: the world they are in is not known here.
// Every bad line is told, with its number, what was expected and what was found.

use survival::item::{self, ItemId};
use survival::npc::{Level, Nature, Role, ALL_LEVELS};
use survival::npcio;
use survival::weapon;

use crate::bikemodel;
use crate::boatmodel;
use crate::carbody;
use crate::carmodel::{self, PAINTS};
use crate::fleet::{self, BIKE, BOAT, CAR};
use crate::fleetair::{HELICOPTER, PLANE};
use crate::people::Outfit;

pub const MOST_PEOPLE: usize = 24;
pub const MOST_VEHICLES: usize = 32;
const MOST_ZOMBIES: f64 = 200.0;
const FARTHEST: f64 = 100000.0; // metres from the origin
const LONGEST: f64 = 3600.0; // seconds

// What a vehicle can be: the word, the kind, its style (of a boat and a bicycle which one) and a car's shape.
const KINDS: [(&str, u8, u8, u8); 18] = [
    ("sedan", CAR, carmodel::SEDAN, carbody::BODY_SEDAN),
    ("hatch", CAR, carmodel::SEDAN, carbody::BODY_HATCH),
    ("estate", CAR, carmodel::SEDAN, carbody::BODY_ESTATE),
    ("pickup", CAR, carmodel::PICKUP, carbody::BODY_PICKUP),
    ("van", CAR, carmodel::PICKUP, carbody::BODY_VAN),
    ("police", CAR, carmodel::POLICE, carbody::BODY_POLICE),
    ("sports", CAR, carmodel::SPORTS, carbody::BODY_SPORTS),
    ("suv", CAR, carmodel::SUV, carbody::BODY_SUV),
    ("truck", CAR, carmodel::TRUCK, carbody::BODY_TRUCK),
    ("ambulance", CAR, carmodel::AMBULANCE, carbody::BODY_AMBULANCE),
    ("plane", PLANE, 0, 0),
    ("helicopter", HELICOPTER, 0, 0),
    ("rowboat", BOAT, boatmodel::ROW, 0),
    ("motorboat", BOAT, boatmodel::MOTOR, 0),
    ("ferry", BOAT, boatmodel::FERRY, 0),
    ("bicycle", BIKE, 0, 0),
    ("bicycle2", BIKE, 1, 0),
    ("bicycle3", BIKE, 2, 0),
];

// The places of an island that have a word: the middle of it, and what landmarks.rs and the towns know. (0 and 1 are found in another way.)
pub const MARKS: [&str; 9] = ["airfield", "town", "middle", "tower", "memorial", "port", "village", "ferry", "lodge"];

// A place: metres from the origin, and above the ground; or what a name stands for (an index into points, people or vehicles).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spot {
    At(f64, f64, f64), // metres along, to the right and up
    Point(usize),
    Person(usize),
    Vehicle(usize),
    Zombies, // the nearest one that is up: only to face, to aim and to fire at
    Mark(u8, f64, f64, f64), // one of MARKS, and metres from it: ahead (the way one arrives there), to the right and up
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Origin {
    Mark(u8),
    At(f64, f64), // game units
}

#[derive(Clone)]
pub struct Line {
    pub name: String,
    pub through: Vec<Spot>,
    pub closed: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Start {
    Stands(Spot),
    Sits(usize, u8), // in which vehicle, on which seat
}

#[derive(Clone)]
pub struct PersonLine {
    pub name: String,
    pub start: Start,
    pub face: f64, // degrees
    pub role: Role,
    pub nature: Nature,
    pub level: Level,
    pub gun: Option<ItemId>,
    pub with: Vec<ItemId>, // other weapons it carries
    pub tough: bool, // nothing hurts it
    pub side: u32, // 0: none
    pub wear: Vec<(String, String)>, // parts of its outfit (the console's `outfit`), in place of those of its bag,
    pub tint: Option<[u8; 3]>,       // and its top in a colour of its own
}

#[derive(Clone)]
pub struct VehicleLine {
    pub name: String,
    pub kind: u8,
    pub looks: [u8; 3], // style, shape and paint
    pub at: Spot,
    pub face: f64,
}

#[derive(Clone, Copy)]
pub struct ZombieLine {
    pub count: usize,
    pub at: Spot,
    pub within: f64, // metres
}

#[derive(Clone, Copy)]
pub struct PlayerLine {
    pub at: Spot,
    pub face: f64,
    pub gun: Option<ItemId>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pace {
    Walk,
    Run,
    Sprint,
    Sneak,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Order {
    Hold,
    To(Pace, Spot),
    Along(Pace, usize), // a path
    Face(Spot),
    Aim(Spot),
    Fire(Spot, f64), // for so many seconds
    Strike(Spot), // goes there and strikes with what it has in its hands
    Reload,
    Draw(ItemId),
    Hunt(Spot), // the zombies: they go for somebody, or to a place
    Fight,
    Board(usize, u8),
    Leave,
    Say(u8), // npcio::WARN ...
    Die,
    Glance(Option<Spot>, f64, f64), // the head turns to a place (None: ahead) and stops so many degrees short, which the eyes make up; in seconds
    Smile(f64, f64),                // 0 to 1, in seconds
    Drive(usize, f64, bool), // a path, km/h, through its end
    Stop,
    Crash, // an aircraft: what it touches from now on ends its flight
    Jump(f64, Option<Spot>), // out of an aircraft: the canopy opens so many metres over the ground, and flies there
    Time(f64, f64),   // World's: an hour, and in how many seconds
    Weather(usize),   // a word of Scene::words
    Clouds(f64),      // how many times as fast as they go
    Do(usize),        // one of Scene::commands
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Who {
    Person(usize),
    Vehicle(usize),
    World,
}

// A command of the console, with the places of the scene in it.
#[derive(Clone)]
pub enum Bit {
    Text(String),
    Place(Spot),
    Face(f64),
}

// Letters that stand in the world.
#[derive(Clone)]
pub struct TextLine {
    pub text: String,
    pub at: Spot,
    pub face: f64, // the way they look
    pub high: f64, // metres, a capital letter
    pub deep: f64,
    pub paint: [u8; 3],
    pub side: [u8; 3],
    pub from: f64,
    pub to: f64,
    pub rise: f64, // seconds in which they come out of the ground
    pub level: bool, // on one line, whatever the ground does; else each stands on the ground under it
    pub drop: f64, // metres above it from which they are let go; 0: they stand
    pub loose: f64, // and how far out of true, degrees
}

#[derive(Clone, Copy)]
pub struct Cue {
    pub at: f64,
    pub who: Who,
    pub order: Order,
    pub eyes: Order, // what it does on its way: Face, Aim, Fire or (nothing) Hold,
    pub low: bool,   // and crouched
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stand {
    Still(Spot),
    On(usize), // a path
    Ride(Who, [f64; 3]), // metres ahead, to the right and up
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Focus {
    Seen, // what it looks at
    On(Spot),
    Metres(f64),
}

#[derive(Clone, Copy)]
pub struct Shot {
    pub from: f64,
    pub to: f64,
    pub stand: Stand,
    pub look: Option<Spot>, // None: ahead
    pub lens: [f64; 2],     // millimetres, at the beginning and the end
    pub aperture: f64,      // 0: everything is sharp
    pub focus: [Focus; 2],  // the same
    pub pans: Option<Spot>, // what it looks at in the end, when that is something else
    pub tilt: f64, // degrees up from what it looks at
    pub roll: f64,
    pub bank: f64, // on a path: how far it lies into the bends, 1 as an aircraft would
    pub shake: f64,
    pub ease: bool,
}

pub struct Scene {
    pub island: Option<String>,
    pub km: f64,
    pub relief: bool,
    pub origin: Origin,
    pub turn: f64,
    pub edits: Option<String>,
    pub time: Option<String>,
    pub weather: Option<String>,
    pub decay: Option<u8>, // how far the buildings have gone down, 0 to 100 (upkeep.rs); None: as the mode has it
    pub lights: bool, // street lamps and windows, which are dark in the game (the power is out)
    pub length: f64,
    pub points: Vec<(String, Spot)>,
    pub paths: Vec<Line>,
    pub people: Vec<PersonLine>,
    pub vehicles: Vec<VehicleLine>,
    pub zombies: Vec<ZombieLine>,
    pub player: Option<PlayerLine>,
    pub cues: Vec<Cue>, // in the order of time; those of one moment as they are written
    pub shots: Vec<Shot>, // in the order of time
    pub texts: Vec<TextLine>,
    pub words: Vec<String>, // weathers
    pub commands: Vec<Vec<Bit>>,
}

// The words of a line that are not read yet.
struct Words<'a> {
    w: Vec<&'a str>,
    k: usize,
    line: &'a str,
}

type Read<T> = Result<T, String>;

fn wanted<T>(what: &str, found: Option<&str>) -> Read<T> {
    match found {
        Some(f) => Err(format!("expected {}, found '{}'", what, f)),
        None => Err(format!("expected {}, found the end of the line", what)),
    }
}

fn mark_of(word: &str) -> Option<u8> {
    MARKS.iter().position(|m| *m == word).map(|k| k as u8)
}

fn number(word: &str) -> Option<f64> {
    match word.parse::<f64>() {
        Ok(v) if v.is_finite() => Some(v),
        _ => None,
    }
}

impl<'a> Words<'a> {
    // (a comma is a word of its own, wherever it stands; what is in quotes is one, with the first of them)
    fn of(line: &'a str) -> Words<'a> {
        let mut w: Vec<&'a str> = Vec::new();
        let mut after = line;
        while let Some(i) = after.find('"') {
            Words::split(&after[..i], &mut w);
            let end = after[i + 1..].find('"').map_or(after.len(), |k| i + 1 + k);
            w.push(&after[i..end]);
            after = if end < after.len() { &after[end + 1..] } else { "" };
        }
        Words::split(after, &mut w);
        Words { w: w, k: 0, line: line }
    }

    fn split(line: &'a str, w: &mut Vec<&'a str>) {
        for part in line.split_whitespace() {
            let mut rest = part;
            while let Some(i) = rest.find(',') {
                if i > 0 {
                    w.push(&rest[..i]);
                }
                w.push(&rest[i..i + 1]);
                rest = &rest[i + 1..];
            }
            if rest.len() > 0 {
                w.push(rest);
            }
        }
    }

    fn peek(&self) -> Option<&'a str> {
        self.w.get(self.k).copied()
    }

    fn next(&mut self) -> Option<&'a str> {
        let w = self.peek();
        if w.is_some() {
            self.k += 1;
        }
        w
    }

    // Is this the next word? Then it is read.
    fn takes(&mut self, word: &str) -> bool {
        let yes = self.peek() == Some(word);
        if yes {
            self.k += 1;
        }
        yes
    }

    fn need(&mut self, word: &str) -> Read<()> {
        if self.takes(word) { Ok(()) } else { wanted(&format!("'{}'", word), self.peek()) }
    }

    fn word(&mut self, what: &str) -> Read<&'a str> {
        match self.next() {
            Some(w) if w != "," => Ok(w),
            other => wanted(what, other),
        }
    }

    fn num(&mut self, what: &str, lo: f64, hi: f64) -> Read<f64> {
        let range = format!("{} from {} to {}", what, lo, hi);
        match self.next() {
            Some(w) => match number(w) {
                Some(v) if v >= lo && v <= hi => Ok(v),
                _ => wanted(&range, Some(w)),
            },
            None => wanted(&range, None),
        }
    }

    fn end(&self) -> Read<()> {
        match self.peek() {
            None => Ok(()),
            Some(w) => Err(format!("expected the end of the line, found '{}'", w)),
        }
    }
}

// The names of a file, before what they stand for is read: a line may use one that comes later.
struct Names {
    points: Vec<String>,
    paths: Vec<String>,
    people: Vec<String>,
    vehicles: Vec<String>,
}

fn place_in(list: &Vec<String>, name: &str) -> Option<usize> {
    list.iter().position(|n| n == name)
}

impl Names {
    // What somebody aims at: a place, or `zombies`.
    fn mark(&self, w: &mut Words) -> Read<Spot> {
        if w.takes("zombies") {
            return Ok(Spot::Zombies);
        }
        self.spot(w)
    }

    // What is in focus: one number is metres, two are a place.
    fn sharp(&self, w: &mut Words) -> Read<Focus> {
        if w.peek().and_then(number).is_some() && w.w.get(w.k + 1).copied().and_then(number).is_none() {
            return Ok(Focus::Metres(w.num("metres", 0.1, FARTHEST)?));
        }
        Ok(Focus::On(self.spot(w)?))
    }

    fn spot(&self, w: &mut Words) -> Read<Spot> {
        let what = "a place (X Y, or the name of a point, a person or a vehicle)";
        let first = w.word(what)?;
        if let Some(x) = number(first) {
            if x.abs() > FARTHEST {
                return wanted(&format!("metres up to {}", FARTHEST), Some(first));
            }
            let y = w.num("the second number of the place, metres", -FARTHEST, FARTHEST)?;
            let up = if w.takes("up") { w.num("metres over the ground", -100.0, 20000.0)? } else { 0.0 };
            return Ok(Spot::At(x, y, up));
        }
        if let Some(k) = mark_of(first) {
            // (the place itself, or so many metres from it)
            let (mut x, mut y) = (0.0, 0.0);
            if w.peek().and_then(number).is_some() {
                x = w.num("metres ahead", -FARTHEST, FARTHEST)?;
                y = w.num("metres to the right", -FARTHEST, FARTHEST)?;
            }
            let up = if w.takes("up") { w.num("metres over the ground", -100.0, 20000.0)? } else { 0.0 };
            return Ok(Spot::Mark(k, x, y, up));
        }
        if let Some(i) = place_in(&self.points, first) {
            return Ok(Spot::Point(i));
        }
        if let Some(i) = place_in(&self.people, first) {
            return Ok(Spot::Person(i));
        }
        if let Some(i) = place_in(&self.vehicles, first) {
            return Ok(Spot::Vehicle(i));
        }
        wanted(what, Some(first))
    }

    // A place that does not move.
    fn fixed(&self, w: &mut Words) -> Read<Spot> {
        let first = w.peek();
        match self.spot(w)? {
            Spot::Person(_) | Spot::Vehicle(_) => wanted("a place that does not move (X Y, or the name of a point)", first),
            s => Ok(s),
        }
    }

    fn path(&self, w: &mut Words) -> Read<usize> {
        let name = w.word("the name of a path")?;
        match place_in(&self.paths, name) {
            Some(i) => Ok(i),
            None => wanted("the name of a path", Some(name)),
        }
    }

    fn vehicle(&self, w: &mut Words) -> Read<usize> {
        let name = w.word("the name of a vehicle")?;
        match place_in(&self.vehicles, name) {
            Some(i) => Ok(i),
            None => wanted("the name of a vehicle", Some(name)),
        }
    }

    fn unit(&self, w: &mut Words) -> Read<Who> {
        let name = w.word("the name of a person or a vehicle")?;
        if let Some(i) = place_in(&self.people, name) {
            return Ok(Who::Person(i));
        }
        match place_in(&self.vehicles, name) {
            Some(i) => Ok(Who::Vehicle(i)),
            None => wanted("the name of a person or a vehicle", Some(name)),
        }
    }
}

fn seat(w: &mut Words) -> Read<u8> {
    if w.takes("seat") { Ok(w.num("a seat", 0.0, 7.0)?.floor() as u8) } else { Ok(255) }
}

fn gun(w: &mut Words) -> Read<ItemId> {
    let word = w.word("a gun")?;
    match item::find(word) {
        Some(i) if weapon::def(weapon::of_item(Some(i))).gun => Ok(i),
        _ => wanted("a gun (pistol, rifle, shotgun ... as the console's give has them)", Some(word)),
    }
}

fn weapon_word(w: &mut Words) -> Read<ItemId> {
    let word = w.word("a weapon")?;
    match item::find(word) {
        Some(i) if weapon::of_item(Some(i)) != weapon::FISTS => Ok(i),
        _ => wanted("a weapon (machete, bat, pistol, rifle ... as the console's give has them)", Some(word)),
    }
}

fn is_name(word: &str) -> bool {
    let b = word.as_bytes();
    b.len() > 0 && b.len() <= 32 && !b[0].is_ascii_digit() && b[0] != b'-' && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'-')
}

// Words that mean something where a name may stand.
const TAKEN: [&str; 11] = ["ahead", "at", "on", "ride", "up", "closed", "zombies", "time", "weather", "clouds", "do"];

fn names_of(lines: &[(u32, &str)], errors: &mut Vec<(u32, String)>) -> Names {
    let mut n = Names { points: Vec::new(), paths: Vec::new(), people: Vec::new(), vehicles: Vec::new() };
    for (at, line) in lines.iter() {
        let mut w = Words::of(line);
        let what = w.next().unwrap_or("");
        if what != "point" && what != "path" && what != "person" && what != "vehicle" {
            continue;
        }
        let name = w.next().unwrap_or("");
        let twice = place_in(&n.points, name).is_some() || place_in(&n.paths, name).is_some() || place_in(&n.people, name).is_some() || place_in(&n.vehicles, name).is_some();
        if !is_name(name) || TAKEN.contains(&name) || mark_of(name).is_some() {
            errors.push((*at, format!("expected a name (letters, digits, _ and -, no digit first), found '{}'", name)));
        } else if twice {
            errors.push((*at, format!("expected a new name, '{}' is there already", name)));
        }
        // (a bad one is kept too: the indices have to be those of the lines)
        match what {
            "point" => n.points.push(name.to_string()),
            "path" => n.paths.push(name.to_string()),
            "person" => n.people.push(name.to_string()),
            _ => n.vehicles.push(name.to_string()),
        }
    }
    n
}

fn order_of(who: Who, w: &mut Words, n: &Names) -> Read<Order> {
    let word = w.word("an order")?;
    if let Who::Vehicle(_) = who {
        return match word {
            "drive" => {
                let path = n.path(w)?;
                w.need("speed")?;
                let kmh = w.num("km/h", 1.0, 900.0)?;
                Ok(Order::Drive(path, kmh, w.takes("through")))
            }
            "stop" => Ok(Order::Stop),
            "crash" => Ok(Order::Crash),
            _ => wanted("an order for a vehicle (drive, stop)", Some(word)),
        };
    }
    let pace = match word {
        "walk" => Some(Pace::Walk),
        "run" => Some(Pace::Run),
        "sprint" => Some(Pace::Sprint),
        "sneak" => Some(Pace::Sneak),
        _ => None,
    };
    if let Some(p) = pace {
        if let Some(i) = w.peek().and_then(|name| place_in(&n.paths, name)) {
            w.next();
            return Ok(Order::Along(p, i));
        }
        return Ok(Order::To(p, n.spot(w)?));
    }
    match word {
        "hold" => Ok(Order::Hold),
        "face" => Ok(Order::Face(n.mark(w)?)),
        "aim" => Ok(Order::Aim(n.mark(w)?)),
        "fire" => {
            let at = n.mark(w)?;
            Ok(Order::Fire(at, if w.takes("for") { w.num("seconds", 0.0, LONGEST)? } else { LONGEST }))
        }
        "strike" => Ok(Order::Strike(n.mark(w)?)),
        "reload" => Ok(Order::Reload),
        "draw" => Ok(Order::Draw(weapon_word(w)?)),
        "fight" | "live" => Ok(Order::Fight),
        "jump" => {
            let open = if w.takes("open") { w.num("metres over the ground", 60.0, 5000.0)? } else { 250.0 };
            Ok(Order::Jump(open, if w.takes("to") { Some(n.fixed(w)?) } else { None }))
        }
        "board" => {
            let v = n.vehicle(w)?;
            Ok(Order::Board(v, seat(w)?))
        }
        "leave" => Ok(Order::Leave),
        "say" => {
            let what = w.word("warn, greet or contact")?;
            match what {
                "warn" => Ok(Order::Say(npcio::WARN)),
                "greet" => Ok(Order::Say(npcio::GREET)),
                "contact" => Ok(Order::Say(npcio::CONTACT)),
                _ => wanted("warn, greet or contact", Some(what)),
            }
        }
        "die" => Ok(Order::Die),
        "glance" => {
            let at = if w.takes("ahead") { None } else { Some(n.spot(w)?) };
            let eyes = if w.takes("eyes") { w.num("degrees", -25.0, 25.0)? } else { 0.0 };
            Ok(Order::Glance(at, eyes, if w.takes("over") { w.num("seconds", 0.0, LONGEST)? } else { 0.5 }))
        }
        "smile" => {
            let k = w.num("0 to 1", 0.0, 1.0)?;
            Ok(Order::Smile(k, if w.takes("over") { w.num("seconds", 0.0, LONGEST)? } else { 0.4 }))
        }
        _ => wanted("an order for a person (walk, run, sprint, sneak, hold, face, aim, fire, strike, reload, draw, fight, live, board, leave, jump, say, die)", Some(word)),
    }
}

// What somebody does with the eyes and the hands on the way, and whether it is crouched.
fn beside_of(order: Order, w: &mut Words, n: &Names) -> Read<(Order, bool)> {
    let mut eyes = Order::Hold;
    let going = match order {
        Order::To(p, _) | Order::Along(p, _) => Some(p),
        _ => None,
    };
    if let (Some(p), Some(word)) = (going, w.peek()) {
        if word == "face" || word == "aim" || word == "fire" {
            if p == Pace::Sprint {
                return wanted("nothing more (who sprints cannot aim: run or walk)", Some(word));
            }
            w.next();
            let at = n.mark(w)?;
            eyes = match word {
                "face" => Order::Face(at),
                "aim" => Order::Aim(at),
                _ => Order::Fire(at, if w.takes("for") { w.num("seconds", 0.0, LONGEST)? } else { LONGEST }),
            };
        }
    }
    let stands = matches!(order, Order::Hold | Order::Face(_) | Order::Aim(_) | Order::Fire(..));
    Ok((eyes, stands && w.takes("low")))
}

fn hour_of(w: &mut Words) -> Read<f64> {
    let t = w.word("HH:MM")?;
    let mut c = crate::clock::Clock::new();
    if c.set(t) { Ok(c.hour) } else { wanted("HH:MM", Some(t)) }
}

fn weather_of(w: &mut Words) -> Read<String> {
    let k = w.word("a weather")?;
    if k != "auto" && k != "mist" && worldgen::weather::spell_named(k).is_none() {
        return wanted("auto, clear, mist, windy, rain, storm, snow or blizzard", Some(k));
    }
    Ok(k.to_string())
}

// The rest of a line after `do`: {X Y} (or any other place) becomes the two numbers the console takes, {face D} the degrees.
fn command_of(text: &str, n: &Names) -> Read<Vec<Bit>> {
    let mut bits = Vec::new();
    let mut rest = text.trim();
    if rest.len() == 0 {
        return wanted("a command of the console", None);
    }
    while let Some(i) = rest.find('{') {
        let end = match rest.find('}') {
            Some(e) if e > i => e,
            _ => return wanted("a '}' after the '{'", Some(rest)),
        };
        bits.push(Bit::Text(rest[..i].to_string()));
        let mut w = Words::of(&rest[i + 1..end]);
        bits.push(if w.takes("face") { Bit::Face(w.num("degrees", -360.0, 360.0)?) } else { Bit::Place(n.fixed(&mut w)?) });
        w.end()?;
        rest = &rest[end + 1..];
    }
    bits.push(Bit::Text(rest.to_string()));
    Ok(bits)
}

fn text_of(w: &mut Words, n: &Names) -> Read<TextLine> {
    let word = w.word("the words in quotes")?;
    if !word.starts_with('"') || word.len() < 2 {
        return wanted("the words in quotes", Some(word));
    }
    w.need("at")?;
    let mut t = TextLine { text: word[1..].to_string(), at: n.fixed(w)?, face: 180.0, high: 3.0, deep: 0.0, paint: [236, 232, 220], side: [0; 3], from: 0.0, to: LONGEST, rise: 0.0, level: false, drop: 0.0, loose: 0.0 };
    let mut side = None;
    let mut deep = None;
    while let Some(word) = w.next() {
        match word {
            "face" => t.face = w.num("degrees", -360.0, 360.0)?,
            "high" => t.high = w.num("metres", 0.1, 500.0)?,
            "deep" => deep = Some(w.num("metres", 0.01, 500.0)?),
            "paint" | "side" => {
                let mut c = [0u8; 3];
                for k in 0..3 {
                    c[k] = w.num("red, green or blue", 0.0, 255.0)? as u8;
                }
                if word == "paint" {
                    t.paint = c;
                } else {
                    side = Some(c);
                }
            }
            "from" => t.from = w.num("a second", 0.0, LONGEST)?,
            "to" => t.to = w.num("a second", 0.0, LONGEST)?,
            "rise" => t.rise = w.num("seconds", 0.0, 60.0)?,
            "level" => t.level = true,
            "drop" => t.drop = w.num("metres above the ground", 0.1, 500.0)?,
            "loose" => t.loose = w.num("degrees", 0.0, 90.0)?,
            _ => return wanted("face, high, deep, paint, side, from, to, rise, level, drop or loose", Some(word)),
        }
    }
    let darker = |c: u8| ((c as u32) * 55 / 100) as u8;
    t.side = side.unwrap_or([darker(t.paint[0]), darker(t.paint[1]), darker(t.paint[2])]);
    t.deep = deep.unwrap_or(t.high * 0.22);
    Ok(t)
}

fn shot_of(w: &mut Words, n: &Names) -> Read<Shot> {
    let from = w.num("the second it begins", 0.0, LONGEST)?;
    w.need("to")?;
    let to = w.num("the second it ends", 0.0, LONGEST)?;
    if to <= from {
        return Err(format!("expected an end after {}, found '{}'", from, to));
    }
    let word = w.word("where the camera is (at, on, ride)")?;
    let stand = match word {
        "at" => Stand::Still(n.fixed(w)?),
        "on" => Stand::On(n.path(w)?),
        "ride" => {
            let who = n.unit(w)?;
            let a = w.num("metres ahead of it", -500.0, 500.0)?;
            let r = w.num("metres to the right of it", -500.0, 500.0)?;
            let u = w.num("metres above it", -500.0, 500.0)?;
            Stand::Ride(who, [a, r, u])
        }
        _ => return wanted("where the camera is (at, on, ride)", Some(word)),
    };
    let mut s = Shot { from: from, to: to, stand: stand, look: None, lens: [35.0, 35.0], aperture: 0.0, focus: [Focus::Seen; 2], pans: None, tilt: 0.0, roll: 0.0, bank: 0.0, shake: 0.0, ease: false };
    while let Some(word) = w.next() {
        match word {
            "look" => {
                s.look = if w.takes("ahead") { None } else { Some(n.spot(w)?) };
                s.pans = if s.look.is_some() && w.takes("to") { Some(n.spot(w)?) } else { None };
            }
            "lens" => {
                let a = w.num("millimetres", 8.0, 1200.0)?;
                s.lens = [a, if w.takes("to") { w.num("millimetres", 8.0, 1200.0)? } else { a }];
            }
            "aperture" => s.aperture = w.num("an f-number", 0.7, 64.0)?,
            "focus" => {
                let a = n.sharp(w)?;
                s.focus = [a, if w.takes("to") { n.sharp(w)? } else { a }];
            }
            "tilt" => s.tilt = w.num("degrees up", -89.0, 89.0)?,
            "roll" => s.roll = w.num("degrees", -180.0, 180.0)?,
            "bank" => s.bank = w.num("a share of an aircraft's bank", 0.0, 2.0)?,
            "shake" => s.shake = w.num("a shake", 0.0, 20.0)?,
            "ease" => s.ease = true,
            _ => return wanted("look, lens, aperture, focus, tilt, roll, bank, shake or ease", Some(word)),
        }
    }
    Ok(s)
}

impl Scene {
    fn empty() -> Scene {
        Scene {
            island: None,
            km: 3.0,
            relief: true,
            origin: Origin::Mark(0),
            turn: 0.0,
            edits: None,
            time: None,
            weather: None,
            decay: None,
            lights: false,
            length: 0.0,
            points: Vec::new(),
            paths: Vec::new(),
            people: Vec::new(),
            vehicles: Vec::new(),
            zombies: Vec::new(),
            player: None,
            cues: Vec::new(),
            shots: Vec::new(),
            texts: Vec::new(),
            words: Vec::new(),
            commands: Vec::new(),
        }
    }

    // The shot of a second. Between two the one before holds, unless somebody plays; `None`: his own eyes.
    pub fn shot_at(&self, t: f64) -> Option<usize> {
        let mut best = None;
        for i in 0..self.shots.len() {
            if self.shots[i].from <= t {
                best = Some(i);
            }
        }
        match best {
            Some(i) if self.player.is_some() && t >= self.shots[i].to => None,
            None if self.player.is_none() && self.shots.len() > 0 => Some(0),
            b => b,
        }
    }

    fn line(&mut self, w: &mut Words, n: &Names) -> Read<()> {
        let what = w.next().unwrap_or("");
        match what {
            "island" => {
                let name = w.word("a name for the island")?;
                if !is_name(name) {
                    return wanted("a name for the island (letters, digits, _ and -, no digit first)", Some(name));
                }
                self.island = Some(name.to_string());
                while let Some(word) = w.next() {
                    match word {
                        "km" => self.km = w.num("km", 1.5, 24.0)?,
                        "relief" => {
                            let on = w.word("on or off")?;
                            if on != "on" && on != "off" {
                                return wanted("on or off", Some(on));
                            }
                            self.relief = on == "on";
                        }
                        _ => return wanted("km or relief", Some(word)),
                    }
                }
            }
            "origin" => {
                if let Some(k) = w.peek().and_then(mark_of) {
                    w.next();
                    self.origin = Origin::Mark(k);
                } else if w.peek().and_then(number).is_none() {
                    return wanted(&format!("{}, or X Y in game units", MARKS.join(", ")), w.peek());
                } else {
                    let x = w.num("X, game units", -1.0e7, 1.0e7)?;
                    self.origin = Origin::At(x, w.num("Y, game units", -1.0e7, 1.0e7)?);
                }
                if w.takes("turn") {
                    self.turn = w.num("degrees", -360.0, 360.0)?;
                }
            }
            "edits" => self.edits = Some(w.word("a file")?.to_string()),
            "time" => {
                let t = w.word("HH:MM")?;
                if !crate::clock::Clock::new().set(t) {
                    return wanted("HH:MM", Some(t));
                }
                self.time = Some(t.to_string());
            }
            "weather" => {
                self.weather = Some(weather_of(w)?);
            }
            "weathering" => self.decay = Some(w.num("0 (kept) to 100 (left for years)", 0.0, 100.0)? as u8),
            "lights" => {
                let on = w.word("on or off")?;
                if on != "on" && on != "off" {
                    return wanted("on or off", Some(on));
                }
                self.lights = on == "on";
            }
            "length" => self.length = w.num("seconds", 0.1, LONGEST)?,
            "point" => {
                let name = w.next().unwrap_or("").to_string();
                let first = w.peek();
                // (a point may stand on one before it, so that none goes round in a circle)
                match n.fixed(w)? {
                    Spot::Point(k) if k >= self.points.len() => return wanted("a point of a line before this one", first),
                    s => self.points.push((name, s)),
                }
            }
            "path" => {
                let name = w.next().unwrap_or("").to_string();
                let mut p = Line { name: name, through: Vec::new(), closed: false };
                loop {
                    p.through.push(n.fixed(w)?);
                    if !w.takes(",") {
                        break;
                    }
                }
                p.closed = w.takes("closed");
                if p.through.len() < 2 {
                    return wanted("a comma and another place", w.peek());
                }
                w.end()?;
                self.paths.push(p);
            }
            "person" => {
                let name = w.next().unwrap_or("").to_string();
                let start = if w.takes("in") {
                    let v = n.vehicle(w)?;
                    Start::Sits(v, seat(w)?)
                } else if w.takes("at") {
                    Start::Stands(n.fixed(w)?)
                } else {
                    return wanted("'at' and a place, or 'in' and a vehicle", w.peek());
                };
                let mut p = PersonLine { name: name, start: start, face: 0.0, role: Role::Scavenger, nature: Nature::Wary, level: Level::Regular, gun: None, with: Vec::new(), tough: false, side: 0, wear: Vec::new(), tint: None };
                let mut nature = None;
                while let Some(word) = w.next() {
                    match word {
                        "face" => p.face = w.num("degrees", -360.0, 360.0)?,
                        "wear" => {
                            let part = w.word("a part of an outfit")?;
                            let value = w.word("what it is to be")?;
                            if let Err(e) = Outfit::default().set_part(part, value) {
                                return wanted("a part of an outfit and its value", Some(&e));
                            }
                            p.wear.push((part.to_string(), value.to_string()));
                        }
                        "tint" => {
                            let mut c = [0u8; 3];
                            for i in 0..3 {
                                c[i] = w.num("0 to 255", 0.0, 255.0)? as u8;
                            }
                            p.tint = Some(c);
                        }
                        "role" => {
                            let r = w.word("a role")?;
                            p.role = match Role::find(r) {
                                Some(r) => r,
                                None => return wanted("scavenger, builder, bandit or fighter", Some(r)),
                            };
                        }
                        "mood" => {
                            let m = w.word("a mood")?;
                            nature = Nature::find(m);
                            if nature.is_none() {
                                return wanted("friendly, wary or hostile", Some(m));
                            }
                        }
                        "level" => {
                            let l = w.word("a level")?;
                            p.level = match ALL_LEVELS.iter().find(|k| k.name() == l) {
                                Some(k) => *k,
                                None => return wanted("rookie, regular, veteran or elite", Some(l)),
                            };
                        }
                        "gun" => p.gun = Some(gun(w)?),
                        "with" => p.with.push(weapon_word(w)?),
                        "tough" => p.tough = true,
                        "side" => p.side = w.num("the number of a side", 1.0, 99.0)?.floor() as u32,
                        _ => return wanted("face, role, mood, level, gun, with, tough or side", Some(word)),
                    }
                }
                p.nature = nature.unwrap_or(p.role.usual());
                self.people.push(p);
            }
            "vehicle" => {
                let name = w.next().unwrap_or("").to_string();
                let word = w.word("a kind of vehicle")?;
                let k = match KINDS.iter().find(|k| k.0 == word) {
                    Some(k) => k,
                    None => return wanted("sedan, hatch, estate, pickup, van, police, sports, suv, truck, ambulance, plane, helicopter, rowboat, motorboat, ferry, bicycle, bicycle2 or bicycle3", Some(word)),
                };
                w.need("at")?;
                let mut v = VehicleLine { name: name, kind: k.1, looks: [k.2, k.3, 0], at: n.fixed(w)?, face: 0.0 };
                while let Some(word) = w.next() {
                    match word {
                        "face" => v.face = w.num("degrees", -360.0, 360.0)?,
                        "paint" => {
                            let most = if v.kind == BOAT { boatmodel::PAINTS } else if v.kind == BIKE { bikemodel::PAINTS } else { PAINTS };
                            v.looks[2] = w.num("a paint", 0.0, (most - 1) as f64)?.floor() as u8;
                        }
                        _ => return wanted("face or paint", Some(word)),
                    }
                }
                self.vehicles.push(v);
            }
            "zombies" => {
                let count = w.num("how many", 1.0, MOST_ZOMBIES)?.floor() as usize;
                w.need("at")?;
                let at = n.fixed(w)?;
                let within = if w.takes("within") { w.num("metres", 0.0, 2000.0)? } else { 10.0 };
                self.zombies.push(ZombieLine { count: count, at: at, within: within });
            }
            "player" => {
                w.need("at")?;
                let mut p = PlayerLine { at: n.fixed(w)?, face: 0.0, gun: None };
                while let Some(word) = w.next() {
                    match word {
                        "face" => p.face = w.num("degrees", -360.0, 360.0)?,
                        "gun" => p.gun = Some(gun(w)?),
                        _ => return wanted("face or gun", Some(word)),
                    }
                }
                self.player = Some(p);
            }
            "at" => {
                let at = w.num("a second", 0.0, LONGEST)?;
                let mut who = Who::World;
                let (mut eyes, mut low) = (Order::Hold, false);
                let order = if w.takes("time") {
                    let h = hour_of(w)?;
                    Order::Time(h, if w.takes("over") { w.num("seconds", 0.0, LONGEST)? } else { 0.0 })
                } else if w.takes("weather") {
                    self.words.push(weather_of(w)?);
                    Order::Weather(self.words.len() - 1)
                } else if w.takes("clouds") {
                    Order::Clouds(w.num("how many times as fast", 0.0, 500.0)?)
                } else if w.takes("zombies") {
                    w.need("hunt")?;
                    Order::Hunt(n.spot(w)?)
                } else if w.takes("do") {
                    let from = w.line.find(" do").map_or(0, |i| i + 3);
                    self.commands.push(command_of(&w.line[from..], n)?);
                    w.k = w.w.len();
                    Order::Do(self.commands.len() - 1)
                } else {
                    who = n.unit(w)?;
                    let order = order_of(who, w, n)?;
                    let b = beside_of(order, w, n)?;
                    eyes = b.0;
                    low = b.1;
                    order
                };
                self.cues.push(Cue { at: at, who: who, order: order, eyes: eyes, low: low });
            }
            "text" => self.texts.push(text_of(w, n)?),
            "shot" => {
                let s = shot_of(w, n)?;
                if let Some(o) = self.shots.iter().find(|o| s.from < o.to && o.from < s.to) {
                    return Err(format!("expected a shot beside the others, found one over that from {} to {}", o.from, o.to));
                }
                self.shots.push(s);
            }
            _ => return wanted("island, origin, edits, time, weather, weathering, lights, length, point, path, person, vehicle, zombies, player, at, text or shot", Some(what)),
        }
        w.end()
    }

    // How many can sit in a vehicle.
    pub fn seats(&self, v: usize) -> u8 {
        let l = &self.vehicles[v];
        if l.kind != CAR {
            return fleet::places(l.kind, l.looks[0]);
        }
        let mut n = 0;
        while carbody::seat_at(l.looks[1], n).is_some() {
            n += 1;
        }
        n
    }
}

// The scene of a text, or every bad line of it in the order of the lines.
pub fn read(text: &str) -> Result<Scene, Vec<String>> {
    let mut lines: Vec<(u32, &str)> = Vec::new();
    let mut at = 0u32;
    for line in text.lines() {
        at += 1;
        let line = match line.find('#') {
            Some(i) => &line[..i],
            None => line,
        };
        if line.trim().len() > 0 {
            lines.push((at, line));
        }
    }
    let mut errors: Vec<(u32, String)> = Vec::new();
    let names = names_of(&lines, &mut errors);
    let mut s = Scene::empty();
    for (at, line) in lines.iter() {
        let mut w = Words::of(line);
        if let Err(e) = s.line(&mut w, &names) {
            errors.push((*at, e));
        }
    }
    if errors.len() == 0 {
        // what only the whole can say (the lists are as long as the names now)
        if s.people.len() > MOST_PEOPLE {
            errors.push((0, format!("expected at most {} people, found {}", MOST_PEOPLE, s.people.len())));
        }
        if s.vehicles.len() > MOST_VEHICLES {
            errors.push((0, format!("expected at most {} vehicles, found {}", MOST_VEHICLES, s.vehicles.len())));
        }
        let mut sits: Vec<(usize, u8)> = Vec::new();
        for p in s.people.iter() {
            if let Start::Sits(v, k) = p.start {
                sits.push((v, k));
            }
        }
        for c in s.cues.iter() {
            if let Order::Board(v, k) = c.order {
                sits.push((v, k));
            }
        }
        for (v, k) in sits.iter() {
            let most = s.seats(*v);
            if *k != 255 && *k >= most {
                errors.push((0, format!("expected a seat from 0 to {} of {}, found {}", most.max(1) - 1, s.vehicles[*v].name, k)));
            }
        }
    }
    if errors.len() > 0 {
        errors.sort_by(|a, b| a.0.cmp(&b.0));
        return Err(errors.iter().map(|e| if e.0 == 0 { e.1.clone() } else { format!("line {}: {}", e.0, e.1) }).collect());
    }
    s.cues.sort_by(|a, b| a.at.total_cmp(&b.at));
    s.shots.sort_by(|a, b| a.from.total_cmp(&b.from));
    if s.length <= 0.0 {
        s.length = s.shots.last().map_or(0.0, |k| k.to);
    }
    Ok(s)
}
