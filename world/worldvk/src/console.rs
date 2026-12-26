// console - a line to type commands into while playing: ` (the key left of 1) or F1 opens and closes it, Escape closes it. While it is
// open the game sees no keys and no mouse, but goes on. Opening it lists every command (`commands`).
// FANG_CMD="tp town; time 21:00" runs commands before the first frame, in any mode
// (FANG_CMD_AT=N: after the Nth frame's update instead; `at N` among them: what follows, after the Nth). The words that edit the world
// are worldlib's (editor.rs); `edit` turns edit mode on and off (pointer.rs).

use fang::color::Color;
use fang::math::{atan2, cos, sin};
use fangvk::gpu::Gpu;
use fangvk::typing;
use survival::item;
use worldgen::roads::{floor_div, town_at, OMT_F, TOWN_REGION};
use worldgen::townname::town_name;
use worldlib::carbody::{BODY_AMBULANCE, BODY_ESTATE, BODY_HATCH, BODY_PICKUP, BODY_POLICE, BODY_SEDAN, BODY_SPORTS, BODY_SUV, BODY_TRUCK, BODY_VAN};
use worldlib::carmodel::{AMBULANCE, PAINTS, PICKUP, POLICE, SEDAN, SPORTS, SUV, TRUCK};
use worldlib::editor;
use worldlib::game::Game;
use worldlib::landmarks::named;
use worldlib::survive_signal;
use worldlib::markers::{world_of, Found};

use crate::daylight::Daylight;

const LINES: usize = 14; // of what was said, over the line being typed: more would cover the middle, which `what` looks at
const MAX_LINE: usize = 100;
const WIDE: usize = 100; // of an answer: longer ones go on in the next line
const HELP: [&str; 13] = [
    "tp town        the nearest town (tp town 2: the second nearest ...)",
    "tp airfield    nearest field    heli / plane    beside that one there",
    "tp car         beside the nearest parked car    tp boat: the nearest boat at a shore (F gets in)",
    "car TYPE 3     drive a sedan hatch estate pickup van police sports suv truck ambulance (paint 0-7)",
    "bike           a bicycle beside you    jump 600: skydiving, from so many metres up (space opens)",
    "tp spawn       where the world starts (tp coast: beach; tp back: last tp)",
    "tp X Y         a place, in the units that where shows    tp marker NAME: a marker of the map",
    "towns          the towns around, nearest first    markers: the map's, right click on it sets one",
    "map            the map, open or closed (as M does)    where: where you are",
    "time 21:30     the time of day (with the richer look)",
    "weather rain   or clear, windy, storm, snow, blizzard, auto (the world's own), off (richer look)",
    "onslaught      the zombie horde begins (as O does)",
    "settings       the settings menu (or Esc)    help edit: changing the world; edit (F2): aim and click",
];

const CARS: &str = "sedan hatch estate pickup van police sports suv truck ambulance";

// Every command, in at most LINES rows, for the game that runs (opening the console shows it; HELP says more). A command added to run(),
// survival_run() or the editor goes in here too.
fn commands(game: &Game, look: bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // (an island's own places, which HELP leaves out)
    let mut own = String::new();
    if let Some(net) = game.world.cache.laid(&game.world.seed) {
        for n in named(net) {
            if !own.contains(n.word) {
                own.push_str(n.word);
                own.push_str(", ");
            }
        }
    }
    out.push(format!("GO     tp town, town 2, airfield, car, spawn, marker NAME, {}{}back or X Y   heli  plane  jump 600  towns  markers  where  map", own, if game.world.island == 0 { "" } else if game.boats.is_some() { "coast, boat, " } else { "coast, " }));
    out.push(format!("DRIVE  car {} (paint 0 to 7){}", CARS, if game.bikes.is_some() { "   bike" } else { "" }));
    if look {
        out.push(format!("SKY    time 21:30   weather {} auto off", worldgen::weather::WORDS.join(" ")));
    } else if game.survival.is_some() {
        out.push("SKY    time 21:30".to_string());
    }
    if game.survival.is_some() {
        out.push("FIGHT  heal   night   zombies 6   band   brute   horde   crate   stalker   fly   fit PART".to_string());
    } else {
        out.push("FIGHT  onslaught".to_string());
    }
    out.push("BUILD  place THING   remove KIND   what   undo   save FILE   edits   edit (or F2)   help edit".to_string());
    out.push("LOOK   outfit [top|color|pants|vest|pack|hat|hair|haircolor|skin|random|reset]  pack NAME  hat NAME".to_string());
    if game.survival.is_some() {
        // (the items' words go on in the same row, or there would be one too many)
        out.push(format!("OTHER  help   settings   crash, crash later   give ITEM 5: {}", item::WORDS.join(" ")));
    } else {
        out.push("OTHER  help (what each does)   settings   crash or crash later (end the game, for tests)".to_string());
    }
    out
}

// Where one arrives at an island's own place (worldlib's landmarks.rs), if it has it.
fn landmark(game: &Game, word: &str) -> Option<(f64, f64, f32)> {
    let net = game.world.cache.laid(&game.world.seed)?;
    named(net).iter().find(|n| n.word.eq_ignore_ascii_case(word)).map(|n| n.before)
}

pub struct Console {
    pub open: bool,
    pub map_toggle: bool,
    doomed: bool,
    pub want_menu: bool,
    line: String,
    said: Vec<String>,
    history: Vec<String>,
    at: usize, // the line of the history shown (its length: the new one)
    back: Option<(f64, f64, f32)>,
    later: Option<(u64, String)>, // FANG_CMD waiting for its frame
    echo: bool,                   // what is said goes to stderr too (FANG_CMD)
    scripted: bool,               // there is a FANG_CMD: the answers to clicks go to stderr as well
}

impl Console {
    pub fn new() -> Console {
        Console { open: false, doomed: false, want_menu: false, map_toggle: false, line: String::new(), said: Vec::new(), history: Vec::new(), at: 0, back: None, later: None, echo: false, scripted: false }
    }

    pub fn take_menu(&mut self) -> bool {
        let m = self.want_menu;
        self.want_menu = false;
        m
    }

    // Runs preset semicolon-separated commands (e.g. from the launcher) before the first frame.
    pub fn run_preset(&mut self, commands: &str, game: &mut Game, day: &mut Daylight, look: bool) {
        self.script(commands, game, day, look);
    }

    // FANG_CMD: commands to begin with, separated by semicolons.
    pub fn start(&mut self, game: &mut Game, day: &mut Daylight, look: bool) {
        if let Ok(v) = std::env::var("FANG_CMD") {
            self.scripted = true;
            let at = match std::env::var("FANG_CMD_AT") {
                Ok(n) => n.trim().parse::<u64>().unwrap_or(0),
                Err(_) => 0,
            };
            if at == 0 {
                self.script(&v, game, day, look);
            } else {
                self.later = Some((at, v));
            }
        }
    }

    // After the game's update of frame `frame` (the first is 1).
    pub fn frame(&mut self, frame: u64, game: &mut Game, day: &mut Daylight, look: bool) {
        let due = match &self.later {
            Some(l) => l.0 == frame,
            None => false,
        };
        if due {
            if let Some((_, commands)) = self.later.take() {
                self.script(&commands, game, day, look);
            }
        }
    }

    fn script(&mut self, commands: &str, game: &mut Game, day: &mut Daylight, look: bool) {
        self.echo = true;
        let parts: Vec<&str> = commands.split(';').collect();
        for i in 0..parts.len() {
            let w: Vec<&str> = parts[i].split_whitespace().collect();
            if w.len() == 2 && w[0] == "at" {
                if let Ok(n) = w[1].parse::<u64>() {
                    self.later = Some((n, parts[(i + 1)..].join(";")));
                    break;
                }
            }
            self.run(parts[i], game, day, look);
        }
        self.echo = false;
    }

    // The answers of clicks in edit mode.
    pub fn clicked(&self, answers: Vec<String>) {
        if self.scripted {
            for a in answers.iter() {
                eprintln!("worldvk: edit: {}", a);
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
                if self.open {
                    self.said.clear();
                    for row in commands(game, look) {
                        self.say(&row);
                    }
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
                    self.open = false; // let them see where they are now, or what they aim at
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

    // One answer, wrapped at spaces.
    fn say(&mut self, s: &str) {
        let mut row = String::new();
        let mut first = true;
        for word in s.split(' ') {
            if !first && row.len() + 1 + word.len() > WIDE {
                self.say_row(row);
                row = String::new();
                first = true;
            }
            if !first {
                row.push(' ');
            }
            row.push_str(word);
            first = false;
        }
        self.say_row(row);
    }

    fn say_row(&mut self, row: String) {
        if self.echo {
            eprintln!("worldvk: console: {}", row);
        }
        self.said.push(row);
        while self.said.len() > LINES {
            self.said.remove(0);
        }
    }

    // One command. True if the console is to close after it: it moved the player, or turned edit mode on.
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
        let (eye, dir) = game.view();
        if let Some(said) = editor::command(game, line, eye, dir) {
            for s in said.iter() {
                self.say(s);
            }
            return false;
        }
        match words[0] {
            "edit" => {
                game.pointer.on = !game.pointer.on;
                self.say(if game.pointer.on { "edit mode on: aim and click (F2 leaves it)" } else { "edit mode off" });
                return game.pointer.on; // the console closes: the mode is at work only without it
            }
            "help" => {
                self.said.clear();
                let survival = game.survival.is_some();
                for i in 0..HELP.len() {
                    if survival && HELP[i].starts_with("onslaught") {
                        self.say("give beans 5   fit red_dot (to the gun)   heal   night (it falls)   zombies 6   fly (up, and back)");
                        self.say("band   brute   horde   crate   stalker: each comes now   tp wardrobe   tower on|off");
                    } else {
                        self.say(HELP[i]);
                    }
                }
            }
            "heli" | "plane" => {
                let from = game.at();
                if game.select_aircraft(words[0] == "heli") {
                    self.back = Some(from);
                    return true;
                }
                self.say("no airfield nearby");
            }
            "tp" if arg.eq_ignore_ascii_case("marker") => return self.to_marker(&words[2..].join(" "), game),
            "tp" => return self.travel(arg, arg2, game),
            "markers" => self.list_markers(game),
            "car" => return self.spawn_car(arg, arg2, game),
            "bike" => {
                if game.bikes.is_none() {
                    self.say("there are no bicycles (FANG_CARS=1)");
                } else if !game.spawn_bike() {
                    self.say("no room for a bicycle here");
                } else {
                    return true;
                }
                return false;
            }
            "jump" => {
                let high = arg.parse::<f64>().unwrap_or(600.0);
                if game.jump_from(high) {
                    self.say(&format!("out at {} m", high));
                } else {
                    self.say("not from here (get out first; 10 m or more)");
                }
            }
            "onslaught" => {
                if game.survival.is_some() {
                    self.say("not in survival (zombies N brings some)");
                    return false;
                }
                game.start_onslaught();
                return true;
            }
            "map" => {
                self.map_toggle = true;
                return true;
            }
            "towns" => {
                let towns = game.towns_near();
                for i in 0..towns.len().min(LINES - 1) {
                    let t = towns[i];
                    let rx = floor_div((t.1 / OMT_F + 0.5).floor() as i32 + TOWN_REGION / 2, TOWN_REGION);
                    let ry = floor_div((t.2 / OMT_F + 0.5).floor() as i32 + TOWN_REGION / 2, TOWN_REGION);
                    let nm = town_name(&game.world.seed, rx, ry);
                    let eng = nm.to_english();
                    let feat = nm.feature_summary();
                    self.say(&format!("{}  {} ({})  {} m {}  ({} {})", i + 1, eng, feat, (t.0 * 0.03) as i64, compass(t.1 - game.at().0, t.2 - game.at().1), t.1 as i64, t.2 as i64));
                }
            }
            // on purpose, for the checks of what a crash leaves behind; `crash later`: when the frame is drawn
            "crash" => {
                if arg == "later" {
                    self.doomed = true;
                } else {
                    panic!("crash: typed in the console");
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
            "weather" => {
                if look {
                    let said = crate::weather::command(game, arg);
                    self.say(&said);
                } else {
                    self.say("the weather needs the richer look (FANG_VK_LOOK=1)");
                }
            }
            "settings" | "menu" => {
                self.want_menu = true;
                return true;
            }
            "outfit" => {
                self.outfit_cmd(arg, arg2, game);
            }
            "pack" => {
                if arg.is_empty() {
                    self.say("pack: none, daypack, field, hiking, tactical");
                } else {
                    self.outfit_cmd("pack", arg, game);
                }
            }
            "hat" => {
                if arg.is_empty() {
                    self.say("hat: none, cap, beanie, boonie");
                } else {
                    self.outfit_cmd("hat", arg, game);
                }
            }
            _ => self.say(&format!("no command {} (type help)", words[0])),
        }
        false
    }

    fn outfit_cmd(&mut self, arg: &str, arg2: &str, game: &mut Game) {
        if arg.is_empty() {
            self.say(&game.ch.outfit.summary());
            self.say("outfit top|color|pants|vest|pack|hat|hair|haircolor|skin VALUE  |  outfit random  |  outfit reset");
            return;
        }
        let k = arg.to_ascii_lowercase();
        if k == "random" {
            let seed = (game.seconds * 1000.0) as u32 ^ (game.ch.x as u32) ^ (game.ch.outfit.top as u32).wrapping_mul(31).wrapping_add(game.ch.outfit.pack as u32).wrapping_add(1);
            let o = worldlib::people::Outfit::random(seed);
            game.ch.set_outfit(o);
            self.say(&format!("outfit: {}", game.ch.outfit.summary()));
            return;
        }
        if k == "reset" {
            game.ch.set_outfit(worldlib::people::Outfit::default());
            self.say(&format!("outfit: {}", game.ch.outfit.summary()));
            return;
        }
        let mut o = game.ch.chosen;
        match o.set_part(&k, arg2) {
            Ok(msg) => {
                game.ch.set_outfit(o);
                self.say(&msg);
            }
            Err(e) => self.say(&e),
        }
    }

    fn spawn_car(&mut self, arg: &str, arg2: &str, game: &mut Game) -> bool {
        let (style, look) = match arg.to_ascii_lowercase().as_str() {
            "sedan" => (SEDAN, BODY_SEDAN),
            "hatch" => (SEDAN, BODY_HATCH),
            "estate" => (SEDAN, BODY_ESTATE),
            "pickup" => (PICKUP, BODY_PICKUP),
            "van" => (PICKUP, BODY_VAN),
            "police" => (POLICE, BODY_POLICE),
            "sports" => (SPORTS, BODY_SPORTS),
            "suv" => (SUV, BODY_SUV),
            "truck" => (TRUCK, BODY_TRUCK),
            "ambulance" => (AMBULANCE, BODY_AMBULANCE),
            _ => {
                self.say("car sedan, hatch, estate, pickup, van, police, sports, suv, truck or ambulance, and a paint from 0 to 7");
                return false;
            }
        };
        let paint = arg2.parse::<usize>().unwrap_or(0) % PAINTS;
        let from = game.at();
        if game.spawn_vehicle(style, look, paint as u8) {
            self.back = Some(from);
            return true;
        }
        self.say("no room for a car here");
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
            if word == "zombies" {
                // walkers in front of the figure, or of the car it drives, and they come
                let count = if rest.is_empty() { 6 } else { rest.parse::<usize>().unwrap_or(0).min(40) };
                let mut yaw = s.player.yaw;
                if let Some(cars) = &game.cars {
                    if let Some(d) = &cars.driven {
                        yaw = atan2(-cos(d.state.angle as f32), -sin(d.state.angle as f32));
                    }
                }
                s.foes_hunters(&game.world, s.player.x, s.player.y, yaw, count);
                self.say(&format!("{} zombies", count));
                return true;
            }
            if word == "tower" && s.signal.station.is_none() {
                s.signal.station = survive_signal::station(&game.world); // FANG_CMD comes before the first step
            }
            if let Some(said) = s.command(word, rest) {
                self.say(&said);
                return true;
            }
        }
        false
    }

    // `tp marker NAME`; without a name to the only one there is.
    fn to_marker(&mut self, name: &str, game: &mut Game) -> bool {
        let i = match game.markers.find(&world_of(&game.world), name) {
            Found::One(i) => i,
            Found::Several => {
                self.say(if name.is_empty() { "which one? tp marker NAME" } else { "more than one marker is called that" });
                self.list_markers(game);
                return false;
            }
            Found::Nothing => {
                if !name.is_empty() {
                    self.say(&format!("no marker {}", name));
                }
                self.list_markers(game);
                return false;
            }
        };
        let from = game.at();
        let (x, y) = (game.markers.list[i].x, game.markers.list[i].y);
        if game.teleport(x, y, 0.0) {
            self.back = Some(from);
            return true;
        }
        self.say("there is no place to stand there");
        false
    }

    fn list_markers(&mut self, game: &Game) {
        let here = game.markers.here(&world_of(&game.world));
        if here.is_empty() {
            self.say("no markers here: open the map (M) and right click on it");
            return;
        }
        let p = game.at();
        let mut rows: Vec<String> = Vec::new();
        for i in here.iter() {
            let m = &game.markers.list[*i];
            let (dx, dy) = (m.x - p.0, m.y - p.1);
            rows.push(format!("{} ({} m {})", m.name, ((dx * dx + dy * dy).sqrt() * 0.03) as i64, compass(dx, dy)));
        }
        self.say(&format!("markers: {}", rows.join(", ")));
    }

    fn travel(&mut self, arg: &str, arg2: &str, game: &mut Game) -> bool {
        let from = game.at();
        let mut done = false;
        if arg == "town" {
            let towns = game.towns_near();
            if arg2.is_empty() {
                if !towns.is_empty() {
                    done = game.teleport(towns[0].1, towns[0].2, 0.0);
                }
            } else if let Ok(n) = arg2.parse::<usize>() {
                if n >= 1 && n <= towns.len() {
                    done = game.teleport(towns[n - 1].1, towns[n - 1].2, 0.0);
                } else {
                    self.say(&format!("no town {} (towns lists them)", arg2));
                    return false;
                }
            } else {
                // Case-insensitive match against nearby town English names.
                let query = arg2.to_ascii_lowercase();
                let mut found = false;
                for i in 0..towns.len() {
                    let t = towns[i];
                    let rx = floor_div((t.1 / OMT_F + 0.5).floor() as i32 + TOWN_REGION / 2, TOWN_REGION);
                    let ry = floor_div((t.2 / OMT_F + 0.5).floor() as i32 + TOWN_REGION / 2, TOWN_REGION);
                    if town_at(&game.world.seed, rx, ry).ok {
                        let eng = town_name(&game.world.seed, rx, ry).to_english().to_ascii_lowercase();
                        if eng.contains(&query) {
                            done = game.teleport(t.1, t.2, 0.0);
                            found = true;
                            break;
                        }
                    }
                }
                if !found {
                    self.say(&format!("no nearby town matching {} (towns lists them)", arg2));
                    return false;
                }
            }
        } else if arg == "airfield" || arg == "plane" {
            done = game.teleport_airfield();
        } else if arg == "wardrobe" {
            done = game.teleport_wardrobe();
        } else if arg == "car" {
            if game.cars.is_none() {
                self.say("there are no cars (FANG_CARS=1)");
                return false;
            }
            done = game.teleport_car();
        } else if arg == "boat" {
            if game.boats.is_none() || game.world.island == 0 {
                self.say("there are no boats (an island with FANG_SEA=1 has them)");
                return false;
            }
            done = if arg2 == "ferry" { game.teleport_ferry() } else { game.teleport_boat() };
        } else if arg == "spawn" {
            let p = game.start_place();
            done = game.teleport(p.0, p.1, 0.0);
        } else if arg == "coast" {
            if game.world.island == 0 {
                self.say("island mode is off");
                return false;
            }
            let r = (from.0 * from.0 + from.1 * from.1).sqrt();
            let (ux, uy) = if r > 100.0 { (from.0 / r, from.1 / r) } else { (1.0, 0.0) };
            let sr = worldgen::island::shore_on_ray(&game.world.seed, ux, uy);
            let px = ux * (sr - 500.0);
            let py = uy * (sr - 500.0);
            done = game.teleport(px, py, atan2(-ux as f32, -uy as f32));
        } else if arg == "back" {
            if let Some(p) = self.back {
                done = game.teleport(p.0, p.1, p.2);
            }
        } else if let Some(at) = landmark(game, arg) {
            done = game.teleport(at.0, at.1, at.2);
        } else if let (Ok(x), Ok(y)) = (arg.parse::<f64>(), arg2.parse::<f64>()) {
            if x.abs() < 1.0e8 && y.abs() < 1.0e8 {
                done = game.teleport(x, y, 0.0);
            }
        } else {
            self.say("tp town, airfield, car, boat, boat ferry, spawn, coast, marker NAME, back or X Y; on an island tower, memorial, port, village, ferry, lodge");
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
        if self.doomed {
            panic!("crash later: typed in the console");
        }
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
        // the middle of the view: what `what` and `remove` look at
        let (cx, cy) = (w / 2, gpu.height() / 2);
        gpu.hud_rect(cx - 4 * scale - scale / 2, cy - scale / 2, 9 * scale, scale, Color::rgb(255, 255, 255));
        gpu.hud_rect(cx - scale / 2, cy - 4 * scale - scale / 2, scale, 9 * scale, Color::rgb(255, 255, 255));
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
