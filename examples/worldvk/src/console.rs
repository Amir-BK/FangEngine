// console - a line to type commands into while playing: ` (the key left of 1) or F1 opens and closes it, Escape closes it. While it is
// open the game sees no keys and no mouse, but goes on. FANG_CMD="tp town; time 21:00" runs commands before the first frame, in any mode.

use fang::color::Color;
use fangvk::gpu::Gpu;
use fangvk::typing;
use worldlib::carbody::{BODY_AMBULANCE, BODY_ESTATE, BODY_HATCH, BODY_PICKUP, BODY_POLICE, BODY_SEDAN, BODY_SPORTS, BODY_SUV, BODY_TRUCK, BODY_VAN};
use worldlib::carmodel::{AMBULANCE, PAINTS, PICKUP, POLICE, SEDAN, SPORTS, SUV, TRUCK};
use worldlib::game::Game;

use crate::daylight::Daylight;

const LINES: usize = 9; // of what was said, over the line being typed
const MAX_LINE: usize = 60;
const HELP: [&str; 10] = [
    "tp town        the nearest town (tp town 2: the second nearest ...)",
    "tp airfield    beside the plane of the nearest airfield",
    "tp spawn       where the world starts",
    "tp X Y         a place, in the units that where shows",
    "tp back        where you were before the last tp",
    "towns          the towns around, nearest first",
    "where          where you are",
    "time 21:30     the time of day (with the richer look)",
    "car TYPE [0-7] spawn sedan|pickup|police|sports|suv|truck|ambulance|van|hatch|estate",
    "onslaught      start the zombie horde mode",
];

pub struct Console {
    pub open: bool,
    line: String,
    said: Vec<String>,
    history: Vec<String>,
    at: usize, // the line of the history shown (its length: the new one)
    back: Option<(f64, f64, f32)>,
}

impl Console {
    pub fn new() -> Console {
        Console { open: false, line: String::new(), said: Vec::new(), history: Vec::new(), at: 0, back: None }
    }

    // FANG_CMD: commands to begin with, separated by semicolons.
    pub fn start(&mut self, game: &mut Game, day: &mut Daylight, look: bool) {
        if let Ok(v) = std::env::var("FANG_CMD") {
            for part in v.split(';') {
                self.run(part, game, day, look);
            }
            for s in self.said.iter() {
                eprintln!("worldvk: console: {}", s);
            }
        }
    }

    // What was typed since the last frame.
    pub fn feed(&mut self, typed: &str, game: &mut Game, day: &mut Daylight, look: bool) {
        for c in typed.chars() {
            if c == typing::CONSOLE {
                self.open = !self.open;
                self.line.clear();
                self.at = self.history.len();
                if self.open && self.said.is_empty() {
                    self.say("Type help for the commands.");
                }
            } else if !self.open {
                continue;
            } else if c == typing::ENTER {
                let line = self.line.clone();
                self.line.clear();
                if line.trim().is_empty() {
                    continue;
                }
                self.say(&format!("> {}", line));
                self.history.push(line.clone());
                self.at = self.history.len();
                if self.run(&line, game, day, look) {
                    self.open = false; // it moved the player: let them see where
                }
            } else if c == typing::BACKSPACE {
                self.line.pop();
            } else if c == typing::UP || c == typing::DOWN {
                if c == typing::UP && self.at > 0 {
                    self.at -= 1;
                } else if c == typing::DOWN && self.at < self.history.len() {
                    self.at += 1;
                }
                self.line = if self.at < self.history.len() { self.history[self.at].clone() } else { String::new() };
            } else if self.line.len() < MAX_LINE {
                self.line.push(if c == ';' { ':' } else { c }); // no Shift needed for a time
            }
        }
    }

    fn say(&mut self, s: &str) {
        self.said.push(s.to_string());
        while self.said.len() > LINES {
            self.said.remove(0);
        }
    }

    // One command. True if it moved the player.
    fn run(&mut self, line: &str, game: &mut Game, day: &mut Daylight, look: bool) -> bool {
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.is_empty() {
            return false;
        }
        let arg = if words.len() > 1 { words[1] } else { "" };
        let arg2 = if words.len() > 2 { words[2] } else { "" };
        if self.survival_run(words[0], line.trim(), game) {
            return false;
        }
        match words[0] {
            "help" => {
                for i in 0..HELP.len() {
                    self.say(HELP[i]);
                }
                if game.survival.is_some() {
                    self.say("give ITEM [N]   heal   night   fly   (survival)");
                }
            }
            "tp" => return self.travel(arg, arg2, game),
            "towns" => {
                let towns = game.towns_near();
                for i in 0..towns.len().min(LINES - 1) {
                    let t = towns[i];
                    self.say(&format!("{}  {} m to the {}   ({} {})", i + 1, (t.0 * 0.03) as i64, compass(t.1 - game.at().0, t.2 - game.at().1), t.1 as i64, t.2 as i64));
                }
            }
            "where" => {
                let p = game.at();
                self.say(&format!("{} {}", p.0 as i64, p.1 as i64));
            }
            "time" => {
                if !look {
                    self.say("the time of day needs the richer look (FANG_VK_LOOK=1)");
                } else if !day.set(arg) {
                    self.say("time HH:MM");
                }
            }
            "car" => return self.spawn_car(arg, arg2, game),
            "onslaught" => {
                game.start_onslaught();
                self.say("onslaught started");
                return true;
            }
            _ => self.say(&format!("no command {} (type help)", words[0])),
        }
        false
    }

    // Survival's own words, and `time` for its clock. False: not one of them.
    fn survival_run(&mut self, word: &str, line: &str, game: &mut Game) -> bool {
        if game.survival.is_none() {
            return false;
        }
        if word == "fly" {
            game.toggle_fly();
            return true;
        }
        let rest = line[word.len()..].trim();
        if let Some(s) = game.survival.as_mut() {
            if word == "time" {
                if !s.clock.set(rest) {
                    self.say("time HH:MM");
                }
                return true;
            }
            if let Some(said) = s.command(word, rest) {
                self.say(&said);
                return true;
            }
        }
        false
    }

    fn spawn_car(&mut self, arg: &str, arg2: &str, game: &mut Game) -> bool {
        let name = arg.to_ascii_lowercase();
        let (style, look, label) = match name.as_str() {
            "sedan" => (SEDAN, BODY_SEDAN, "sedan"),
            "hatch" | "hatchback" => (SEDAN, BODY_HATCH, "hatchback"),
            "estate" | "wagon" => (SEDAN, BODY_ESTATE, "estate"),
            "pickup" => (PICKUP, BODY_PICKUP, "pickup"),
            "van" => (PICKUP, BODY_VAN, "van"),
            "police" => (POLICE, BODY_POLICE, "police"),
            "sports" | "coupe" => (SPORTS, BODY_SPORTS, "sports"),
            "suv" | "4x4" => (SUV, BODY_SUV, "suv"),
            "truck" | "boxtruck" => (TRUCK, BODY_TRUCK, "truck"),
            "ambulance" | "medic" => (AMBULANCE, BODY_AMBULANCE, "ambulance"),
            _ => {
                self.say("car sedan|pickup|police|sports|suv|truck|ambulance|van|hatch|estate [0-7]");
                return false;
            }
        };
        let paint = if arg2.is_empty() { 0 } else { arg2.parse::<usize>().unwrap_or(0) % PAINTS } as u8;
        if game.spawn_vehicle(style, look, paint) {
            self.say(&format!("spawned {} (paint {})", label, paint));
            true
        } else {
            self.say("no clear space for a vehicle here");
            false
        }
    }

    fn travel(&mut self, arg: &str, arg2: &str, game: &mut Game) -> bool {
        let from = game.at();
        let mut done = false;
        if arg == "town" {
            let towns = game.towns_near();
            let n = if arg2.is_empty() { 1 } else { arg2.parse::<usize>().unwrap_or(0) };
            if n >= 1 && n <= towns.len() {
                done = game.teleport(towns[n - 1].1, towns[n - 1].2, 0.0);
            } else {
                self.say(&format!("no town {} (towns lists them)", arg2));
                return false;
            }
        } else if arg == "airfield" || arg == "plane" {
            done = game.teleport_airfield();
        } else if arg == "spawn" {
            let p = game.start_place();
            done = game.teleport(p.0, p.1, 0.0);
        } else if arg == "back" {
            if let Some(p) = self.back {
                done = game.teleport(p.0, p.1, p.2);
            }
        } else if let (Ok(x), Ok(y)) = (arg.parse::<f64>(), arg2.parse::<f64>()) {
            if x.abs() < 1.0e8 && y.abs() < 1.0e8 {
                done = game.teleport(x, y, 0.0);
            }
        } else {
            self.say("tp town | airfield | spawn | back | X Y");
            return false;
        }
        if done {
            self.back = Some(from);
        } else {
            self.say("there is no place to stand there");
        }
        done
    }

    pub fn draw(&self, gpu: &mut Gpu) {
        if !self.open {
            return;
        }
        let w = gpu.width();
        let scale = ((gpu.height() as f32) / 480.0 + 0.5).max(1.0) as i32;
        let step = 11 * scale;
        let rows = (self.said.len() + 1) as i32;
        gpu.hud_panel(0, 0, w, rows * step + 10 * scale, Color::rgb(16, 16, 16), 0.8);
        for i in 0..self.said.len() {
            gpu.hud_text(8 * scale, 6 * scale + (i as i32) * step, scale, Color::rgb(200, 200, 200), &self.said[i]);
        }
        let y = 6 * scale + (rows - 1) * step;
        gpu.hud_text(8 * scale, y, scale, Color::rgb(255, 255, 255), &format!("> {}", self.line));
        let x = 8 * scale + ((self.line.len() as i32) + 2) * 6 * scale;
        gpu.hud_rect(x, y, scale.max(2), 7 * scale, Color::rgb(255, 255, 255));
    }
}

// The compass word for a direction of the world (x east, y south).
fn compass(dx: f64, dy: f64) -> &'static str {
    let ew = dx.abs() > 0.41 * dy.abs();
    let ns = dy.abs() > 0.41 * dx.abs();
    if ns && ew {
        return if dy < 0.0 { if dx > 0.0 { "north-east" } else { "north-west" } } else if dx > 0.0 { "south-east" } else { "south-west" };
    }
    if ns {
        return if dy < 0.0 { "north" } else { "south" };
    }
    if dx > 0.0 { "east" } else { "west" }
}
