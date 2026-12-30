// console - a line to type commands into while playing: ` (the key left of 1) or F1 opens and closes it, Escape closes it. While it is
// open the game sees no keys and no mouse, but goes on. Opening it lists every command. Under the line stands what the command takes and
// how the word begun could go on; Tab completes it, and goes through the choices when there are several. What there is to list, explain
// and offer is worldlib's commands.rs: a command added to run(), survival_run() or the editor gets its row there.
// FANG_CMD="tp town; time 21:00" runs commands before the first frame, in any mode
// (FANG_CMD_AT=N: after the Nth frame's update instead; `at N` among them: what follows, after the Nth). The words that edit the world
// are worldlib's (editor.rs); `edit` turns edit mode on and off (pointer.rs).

use fang::color::Color;
use fang::math::{atan2, cos, sin};
use fangvk::gpu::Gpu;
use fangvk::typing;
use worldgen::roads::{floor_div, town_at, OMT_F, TOWN_REGION};
use worldgen::townname::town_name;
use worldlib::carbody::{BODY_AMBULANCE, BODY_ESTATE, BODY_HATCH, BODY_PICKUP, BODY_POLICE, BODY_SEDAN, BODY_SPORTS, BODY_SUV, BODY_TRUCK, BODY_VAN};
use worldlib::carmodel::{AMBULANCE, PAINTS, PICKUP, POLICE, SEDAN, SPORTS, SUV, TRUCK};
use worldlib::commands::{self, Offer};
use worldlib::editor;
use worldlib::game::Game;
use worldlib::landmarks::{city_near, named};
use worldlib::survive_signal;
use worldlib::markers::{world_of, Found};

use crate::daylight::Daylight;

use crate::ink::{DIM, GREY, PLATE, WHITE};

const LINES: usize = 14; // of what was said, over the line being typed: more would cover the middle, which `what` looks at
const MAX_LINE: usize = 100;
const WIDE: usize = 100; // of an answer: longer ones go on in the next line
const OFFERED: usize = 6; // rows of choices under the line

// Where one arrives at an island's own place (worldlib's landmarks.rs), if it has it.
fn landmark(game: &Game, word: &str) -> Option<(f64, f64, f32)> {
    if word.eq_ignore_ascii_case("bunker") {
        return game.world.deep.map(|d| d.before()); // (no map tells of it, and neither does the list of names)
    }
    if word.eq_ignore_ascii_case("city") {
        let (x, y, _) = game.at();
        return city_near(&game.world.seed, x, y).map(|p| (p.0, p.1, 0.0));
    }
    let net = game.world.cache.laid(&game.world.seed)?;
    named(net).iter().find(|n| n.word.eq_ignore_ascii_case(word)).map(|n| n.before)
}

#[derive(Clone, Copy, PartialEq)]
enum Ink {
    Hint,
    Word,
    Chosen,
    Note,
}

// A piece of a row under the line: `at` characters from the left.
struct Part {
    at: usize,
    ink: Ink,
    text: String,
}

impl Part {
    // (cut where the row ends)
    fn new(at: usize, ink: Ink, text: &str, wide: usize) -> Part {
        Part { at: at, ink: ink, text: text.chars().take(wide.saturating_sub(at)).collect() }
    }
}

pub struct Console {
    pub open: bool,
    pub map_toggle: bool,
    doomed: bool,
    pub want_menu: bool,
    line: String,
    offer: Offer,            // how the line could go on
    chosen: Option<usize>,   // the choice Tab has put into the line; the offer is then still that of the text before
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
        Console { open: false, doomed: false, want_menu: false, map_toggle: false, line: String::new(), offer: Offer::none(), chosen: None, said: Vec::new(), history: Vec::new(), at: 0, back: None, later: None, echo: false, scripted: false }
    }

    pub fn take_menu(&mut self) -> bool {
        let m = self.want_menu;
        self.want_menu = false;
        m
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
        // what a scene has the console do (stage.rs, `at T do`)
        let wants = match game.stage.as_mut() {
            Some(s) => std::mem::replace(&mut s.wants, Vec::new()),
            None => return,
        };
        for w in wants.iter() {
            self.script(w, game, day, look);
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
            if c == typing::TAB {
                if self.open {
                    self.tab(game, look);
                }
                continue;
            }
            self.chosen = None;
            if c == typing::CONSOLE {
                self.open = !self.open;
                self.line.clear();
                self.at = self.history.len();
                if self.open {
                    self.said.clear();
                    self.list(game, look);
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
            self.look_up(game, look);
        }
    }

    fn look_up(&mut self, game: &Game, look: bool) {
        self.offer = if self.open && !self.line.trim().is_empty() { commands::offer(game, look, &self.line) } else { Offer::none() };
    }

    // Tab: the word as far as it is certain, then one choice after the other.
    fn tab(&mut self, game: &Game, look: bool) {
        if self.chosen.is_none() {
            self.offer = commands::offer(game, look, &self.line);
        }
        let n = self.offer.choices.len();
        if n == 0 {
            return;
        }
        if self.chosen.is_none() && !self.line.trim().is_empty() {
            let common = commands::common(&self.offer, &self.line);
            if n == 1 || self.offer.begin == 1 {
                let word = self.offer.choices[0].word.clone();
                self.put(&word);
                self.line.push(' ');
                self.look_up(game, look);
                return;
            }
            if !common.is_empty() {
                self.put(&common);
                self.look_up(game, look);
                return;
            }
        }
        let i = match self.chosen {
            Some(i) => (i + 1) % n,
            None => 0,
        };
        let word = self.offer.choices[i].word.clone();
        self.put(&word);
        self.chosen = Some(i);
    }

    // The word being typed, replaced.
    fn put(&mut self, word: &str) {
        self.line.truncate(self.offer.start);
        self.line.push_str(word);
    }

    fn list(&mut self, game: &Game, look: bool) {
        for row in commands::overview(game, look) {
            self.say(&row);
        }
        self.say("Tab completes a word or takes the next choice. Up: the last line again. help WORD explains one");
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
                if arg.is_empty() {
                    self.said.clear();
                    self.list(game, look);
                } else {
                    for row in commands::explain(game, look, arg) {
                        self.say(&row);
                    }
                }
            }
            "clear" => self.said.clear(),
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
                // (`onslaught plain`: the bare crowd without survival's world, for measuring and pictures)
                if arg == "plain" && game.survival.is_none() {
                    game.start_onslaught();
                    return true;
                }
                if game.survival.is_some() && game.rush.is_none() {
                    self.say("not in survival (zombies N brings some)");
                    return false;
                }
                game.enable_rush();
                // `onslaught later SECONDS`: it begins so far into the run; `auto`: and takes its cards by itself (for checks and pictures)
                if arg == "auto" || arg == "later" {
                    game.rush_later(arg2.parse::<f64>().unwrap_or(0.0), arg == "auto");
                }
                return true;
            }
            "squad" => {
                if game.led.is_some() || game.rush.is_some() || game.royale.is_some() || game.airlift.is_some() {
                    self.say("not in this way to play");
                    return false;
                }
                if !game.enable_squad() {
                    self.say("this island has no base to raid");
                    return false;
                }
                // `squad auto`: the four play by themselves (for checks, pictures and films)
                if let (Some(q), "auto") = (game.squad.as_mut(), arg) {
                    q.auto = true;
                }
                return true;
            }
            "airlift" => {
                if game.led.is_some() || game.rush.is_some() || game.royale.is_some() {
                    self.say("not in this way to play");
                    return false;
                }
                if !game.enable_airlift() {
                    self.say("this island has too few places for colonies (it needs its roads and airfields)");
                    return false;
                }
                // `airlift deliver`, `fetch` or `relieve`: with such a job already; `airlift auto`: he plays it himself (for checks and pictures; airpilot.rs)
                let kind = match arg {
                    "deliver" => Some(survival::airlift::Kind::Deliver),
                    "fetch" => Some(survival::airlift::Kind::Fetch),
                    "relieve" => Some(survival::airlift::Kind::Relieve),
                    _ => None,
                };
                if let Some(k) = kind {
                    let _ = game.airlift_take(k);
                }
                if let Some(a) = game.airlift.as_mut() {
                    if arg == "auto" || arg2 == "auto" {
                        a.pilot = Some(worldlib::airpilot::Pilot::new());
                    }
                }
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
            "fell" => {
                if game.led.is_some() {
                    self.say("not in a shared world");
                } else {
                    let said = game.fell_word(line.trim()[4..].trim(), eye, dir);
                    self.say(&said);
                }
            }
            "boom" => {
                let said = match game.survival.as_mut() {
                    Some(_) if game.led.is_some() => "not in a shared world".to_string(),
                    Some(s) => s.boom_word(&mut game.world, line.trim()[4..].trim(), eye, dir),
                    None => "only in survival".to_string(),
                };
                self.say(&said);
            }
            "shot" => {
                let said = match game.survival.as_mut() {
                    Some(_) if game.led.is_some() => "not in a shared world".to_string(),
                    Some(s) => s.shot_word(line.trim()[4..].trim(), eye, dir),
                    None => "only in survival".to_string(),
                };
                self.say(&said);
            }
            "burn" => {
                let said = match game.survival.as_mut() {
                    Some(_) if game.led.is_some() => "not in a shared world".to_string(),
                    Some(s) => s.burn_word(&game.world, line.trim()[4..].trim(), eye, dir),
                    None => "only in survival".to_string(),
                };
                self.say(&said);
            }
            "raze" => {
                if game.led.is_some() {
                    self.say("not in a shared world");
                } else {
                    let said = game.raze_word(line.trim()[4..].trim(), eye, dir);
                    self.say(&said);
                }
            }
            "hole" => {
                if game.led.is_some() {
                    self.say("not in a shared world");
                } else {
                    let said = game.hole_word(line.trim()[4..].trim(), eye, dir);
                    self.say(&said);
                }
            }
            "dive" => {
                let said = game.dive_word(line.trim()[4..].trim());
                self.say(&said);
            }
            "wreck" => {
                if game.led.is_some() {
                    self.say("not in a shared world");
                } else {
                    let said = game.wreck_word(line.trim()[5..].trim());
                    self.say(&said);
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
            self.say("outfit top|color|pants|vest|pack|hat|hair|haircolor|eyecolor|skin|body|beard VALUE  |  outfit random  |  outfit reset");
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
            if word == "animals" {
                if rest == "clear" {
                    s.wildlife.animals.clear();
                    self.say("animals cleared");
                    return true;
                }
                if let Some(args) = rest.strip_prefix("campfire ") {
                    let parts: Vec<&str> = args.split_whitespace().collect();
                    if parts.len() == 2 {
                        if let (Ok(x), Ok(y)) = (parts[0].parse::<f64>(), parts[1].parse::<f64>()) {
                            s.place_campfire(&game.world, x, y);
                            self.say("campfire lit");
                            return true;
                        }
                    }
                    self.say("animals campfire X Y");
                    return true;
                }
                if let Some(args) = rest.strip_prefix("spawn ") {
                    let parts: Vec<&str> = args.split_whitespace().collect();
                    if parts.len() >= 3 {
                        let spec = match parts[0] {
                            "deer" => Some((worldlib::wildlife::DEER, false)),
                            "stag" => Some((worldlib::wildlife::DEER, true)),
                            "fox" => Some((worldlib::wildlife::FOX, false)),
                            "rabbit" => Some((worldlib::wildlife::RABBIT, false)),
                            "wolf" => Some((worldlib::wildlife::WOLF, false)),
                            "boar" => Some((worldlib::wildlife::BOAR, false)),
                            "crow" => Some((worldlib::wildlife::CROW, false)),
                            _ => None,
                        };
                        if let (Some((kind, stag)), Ok(x), Ok(y)) = (spec, parts[1].parse::<f64>(), parts[2].parse::<f64>()) {
                            let mut count = 1u32;
                            let mut dead = false;
                            for p in &parts[3..] {
                                if *p == "dead" {
                                    dead = true;
                                } else if let Ok(n) = p.parse::<u32>() {
                                    count = n;
                                }
                            }
                            let got = s.wildlife.spawn_here(&game.world, kind, x, y, count, stag, dead);
                            self.say(&format!("spawned {}", got));
                            return true;
                        }
                    }
                    self.say("animals spawn KIND X Y [N] [dead]");
                    return true;
                }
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
        } else if arg.eq_ignore_ascii_case("bunker") && !arg2.is_empty() {
            done = game.teleport_bunker(arg2.parse::<usize>().unwrap_or(0).wrapping_sub(1)); // `tp bunker N`: under its lamp N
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

    // What stands under the line, `wide` characters a row: what the command takes and does, and the choices. A few of them each have a row with
    // their note; many stand side by side, and the note of the one chosen (or first) under them.
    fn below(&self, wide: usize) -> Vec<Vec<Part>> {
        let mut out: Vec<Vec<Part>> = Vec::new();
        let list = &self.offer.choices;
        if !self.offer.hint.is_empty() {
            out.push(vec![Part::new(0, Ink::Hint, &self.offer.hint, wide)]);
        }
        if list.is_empty() {
            return out;
        }
        let mut longest = 0;
        for c in list.iter() {
            longest = longest.max(c.word.len());
        }
        let ink = |i: usize| if self.chosen == Some(i) { Ink::Chosen } else { Ink::Word };
        let cell = longest + 2;
        if list.len() <= OFFERED {
            for i in 0..list.len() {
                out.push(vec![Part::new(2, ink(i), &list[i].word, wide), Part::new(2 + cell, Ink::Note, &list[i].note, wide)]);
            }
            return out;
        }
        let across = ((wide - 2) / cell).max(1);
        let rows = (list.len() + across - 1) / across;
        let seen = rows.min(OFFERED - 1);
        let at = self.chosen.unwrap_or(0);
        let first = (at / across + 1).max(seen) - seen;
        for r in first..(first + seen) {
            let mut row: Vec<Part> = Vec::new();
            for i in (r * across)..((r + 1) * across).min(list.len()) {
                row.push(Part::new(2 + (i - r * across) * cell, ink(i), &list[i].word, wide));
            }
            out.push(row);
        }
        let note = if list[at].note.is_empty() { String::new() } else { format!(": {}", list[at].note) };
        out.push(vec![Part::new(2, Ink::Note, &format!("{} of {}   {}{}", at + 1, list.len(), list[at].word, note), wide)]);
        out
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
        let (left, top) = (8 * scale, 6 * scale);
        let below = self.below(((w - 2 * left) / (6 * scale)).max(20) as usize);
        // all of it stays over the middle; what is offered takes the place of the oldest answers
        let room = ((gpu.height() / 2 - 10 * scale) / step).max(8) as usize;
        let shown = self.said.len().min(room.saturating_sub(1 + below.len()));
        let rows = (shown + 1 + below.len()) as i32;
        gpu.hud_panel(0, 0, w, rows * step + 10 * scale, Color::rgb(16, 16, 16), 0.8);
        let mut y = top;
        for i in (self.said.len() - shown)..self.said.len() {
            let color = if self.said[i].starts_with("> ") { WHITE } else { GREY };
            gpu.hud_text_cased(left, y, scale, color, &self.said[i]);
            y += step;
        }
        gpu.hud_text_cased(left, y, scale, WHITE, &format!("> {}", self.line));
        let x = left + ((self.line.len() as i32) + 2) * 6 * scale;
        gpu.hud_rect(x, y, scale.max(2), 7 * scale, WHITE);
        for row in below.iter() {
            y += step;
            for p in row.iter() {
                let x = left + (p.at as i32) * 6 * scale;
                if p.ink == Ink::Chosen {
                    gpu.hud_rect(x - scale, y - scale, (p.text.len() as i32) * 6 * scale + scale, 10 * scale, WHITE);
                }
                let color = match p.ink {
                    Ink::Hint => GREY,
                    Ink::Word => WHITE,
                    Ink::Chosen => PLATE,
                    Ink::Note => DIM,
                };
                gpu.hud_text_cased(x, y, scale, color, &p.text);
            }
        }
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
