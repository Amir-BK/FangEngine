// worldvk::tape - a session in the window, written down so that it can be played again exactly (docs/design/feedback.md).
// FANG_TAPE=FILE records one, FANG_TAPE_PLAY=FILE plays it (tools/tape.sh does that: hidden, with the tape's switches). With FANG_TAPE_FAST=1
// only the last frames are drawn (DRAWN), for the picture at the end; FANG_VK_FRAMES=N ends the run after N frames, as ever.
//
// A tape is text. First what the session was made with, up to `go`:
//   tape 1                       the version of this format
//   build WORDS                  what the file PROGRAM.build beside the program says (the build scripts write the commit there)
//   set FANG_NAME=value          every switch of SWITCHES that was set; what the full game has (settings.rs, FULL), always, 1 or 0: a tape without one of
//                                them is of the time when they were off by default; and FANG_ORGANIC=full, always: the towns every world has. A tape without
//                                that is of the time when they were a choice, and plays in those that it began with (old_towns)
//   base LINE                    a line of what was built when the session began (worldlib's keep.rs), if anything was
//   settings KEY=VALUE;...       the menu's settings (settings.rs), with launcher=1 for a session the launcher started; the size is not taken from it
//   edits N                      the edit file (FANG_EDITS): N lines follow, each after "| "
//   marker SEED ISLAND X Y NAME  a marker the map had (worldlib's markers.rs): the console can go to one
// then a line for every frame, `f` and those of these that are not as usual (nothing pressed, nothing built, the step, size and r of the frame before):
//   t=HEX    the time step, the bits of the f32         k=HEX  keys          b=N  buttons     m=DX,DY  mouse    w=N  wheel     s=WxH  size
//   x=1      Escape closed the console                  e=1    Escape closed the map or survival's window              l=1  the view is being filled
//   r=1/0    from here on the window cannot / can capture the mouse (edit mode turns the view otherwise)
//   p=1      the menu is open: the game stands still
//   c=N      always there, and the last: chunks built beyond the 3 x 3. All before the N is in the file before the frame is worked out, so a
//            session that crashed ends in `c=` without a number: the frame that did it (a killed one does too: the frame it was in)
// and between them
//   settings KEY=VALUE;...       changed in the menu, for the frame of the next line
//   y HEX                        typed (UTF-8), for the frame of the next line; in the file before the console reads it
//   h N PART...                  after N frames: the fingerprint of the game (worldlib's fingerprint.rs), hexadecimal, 0 for a part that is not there
//   end N                        the session ended, after N frames; a tape without it was cut off (a crash) and plays up to its last whole line or unfinished frame

use std::io::Write;
use std::time::Instant;

use fang::host::Input;
use worldlib::fingerprint::{NAMES, PARTS};
use worldlib::game::Game;

use crate::settings;

const DRAWN: u64 = 240; // frames drawn at the end of a fast replay: the distant trees and houses take a while to be there
const EVERY: u64 = 60; // frames between two fingerprints (FANG_TAPE_EVERY=N: another number, to find the very frame of a difference)

// The switches that change the game or the picture: the only ones a tape keeps, and the only ones tools/tape.sh takes from one (it reads
// this list). None may name a file or a folder. Sound is not among them: it changes nothing in the game.
pub const SWITCHES: [&str; 55] = [
    "FANG_ARMS",
    "FANG_AUTOPILOT",
    "FANG_BALLISTICS",
    "FANG_BIKES",
    "FANG_BLUEPRINT_BUILD",
    "FANG_CARS",
    "FANG_CIVIC",
    "FANG_CMD",
    "FANG_CMD_AT",
    "FANG_DAY",
    "FANG_DIVE",
    "FANG_FLIGHT_CAM",
    "FANG_FLOW",
    "FANG_HARDCORE",
    "FANG_HORDE",
    "FANG_HOUSES",
    "FANG_ISLAND",
    "FANG_ISLAND_KM",
    "FANG_LARGE_TOWNS",
    "FANG_NPCS",
    "FANG_NPC_TUNE",
    "FANG_ORGANIC",
    "FANG_REDUCE_FLASHES",
    "FANG_RELIEF",
    "FANG_RIVERS",
    "FANG_ROADS",
    "FANG_ROYALE",
    "FANG_ROYALE_SEED",
    "FANG_ROYALE_ZOMBIES",
    "FANG_SEA",
    "FANG_SIGHTS",
    "FANG_SURVHUD_DEMO",
    "FANG_SURVIVAL",
    "FANG_TEST_MAP",
    "FANG_TIME",
    "FANG_TRAFFIC",
    "FANG_VK_AT_PLANE",
    "FANG_VK_BIRDS",
    "FANG_VK_CLOUDS",
    "FANG_VK_DETAIL",
    "FANG_VK_FAR",
    "FANG_VK_HEIGHTFMT",
    "FANG_VK_HLSL",
    "FANG_VK_HUD",
    "FANG_VK_LOOK",
    "FANG_VK_MAXVIEW",
    "FANG_VK_MSAA",
    "FANG_VK_SCALE",
    "FANG_VK_STAGING",
    "FANG_VK_START",
    "FANG_VK_TREES_KM",
    "FANG_VK_TREES_RATE",
    "FANG_VK_VIEW",
    "FANG_VOXEL_BUILD",
    "FANG_WEATHER",
];

const TOWNS: &str = "full"; // what a tape has for FANG_ORGANIC, which is no switch of the program otherwise ...
const GRID: &str = "0"; // ... but for this, which the checks use

// The towns of the session being played, if it was recorded while they were a choice: organic ones, smaller than today's, or a grid. And a grid
// with FANG_ORGANIC=0, for the checks whose clicks and places are those of the original's towns (check-edit-play.sh, check-tape.sh).
pub fn old_towns(settings: Option<&settings::Settings>) -> Option<bool> {
    let v = std::env::var("FANG_ORGANIC").unwrap_or(String::new());
    if v == GRID {
        return Some(false);
    }
    if std::env::var("FANG_TAPE_PLAY").is_err() {
        return None;
    }
    if v == TOWNS {
        return None;
    }
    match settings {
        Some(s) if s.from_launcher => Some(s.old_organic),
        _ => Some(v == "1"),
    }
}

// All that entered the game in a frame.
#[derive(Clone)]
pub struct Step {
    pub input: Input,
    pub typed: String,
    pub shut_console: bool,
    pub shut_window: bool,
    pub width: i32,
    pub height: i32,
    pub built: u64,
    pub fill: bool,
    pub paused: bool,
    pub settings: Option<String>,
    pub hold_right: bool, // edit mode: the window cannot capture the mouse (the pointer's own rule, by platform)
}

impl Step {
    pub fn new() -> Step {
        Step { input: Input::idle(0.0), typed: String::new(), shut_console: false, shut_window: false, width: 0, height: 0, built: 0, fill: false, paused: false, settings: None, hold_right: false }
    }
}

fn hex_of(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

fn text_of(hex: &str) -> Option<String> {
    let digits = hex.as_bytes();
    if digits.len() % 2 != 0 {
        return None;
    }
    let mut bytes: Vec<u8> = Vec::new();
    for i in 0..digits.len() / 2 {
        let hi = (digits[2 * i] as char).to_digit(16)?;
        let lo = (digits[2 * i + 1] as char).to_digit(16)?;
        bytes.push((hi * 16 + lo) as u8);
    }
    String::from_utf8(bytes).ok()
}

// ---- recording -----------------------------------------------------------------------------------------------------------

pub struct Recorder {
    file: std::fs::File,
    broken: bool,    // a write failed: nothing more is written
    waiting: String, // not written yet
    dt: u32,         // of the frame before
    size: (i32, i32),
    hold_right: bool,
    frames: u64,
    stamped: u64, // the frames of the last fingerprint
    every: u64,
    begun_us: u64,
    cost_us: u64, // what recording took, all frames and the longest
    worst_us: u64,
}

impl Recorder {
    // To the file `path`, None for no name or a file that cannot be written. `seed`: of a battle royale's first round (royale.rs), which the program
    // may have taken from the clock: the tape has it as FANG_ROYALE_SEED.
    pub fn new(path: &str, settings: &str, markers: &str, base: &str, seed: Option<u32>) -> Option<Recorder> {
        if path.len() == 0 {
            return None;
        }
        let file = match std::fs::File::create(path) {
            Ok(f) => f,
            Err(e) => {
                eprintln!("worldvk: tape: cannot write {}: {}", path, e);
                return None;
            }
        };
        let mut head = String::from("tape 1\n");
        head.push_str(&format!("build {}\n", fang::reports::build()));
        head.push_str(&format!("settings {}\n", settings));
        for l in base.lines() {
            head.push_str(&format!("base {}\n", l));
        }
        // (its towns are the played tape's, or a check's grid)
        let given = std::env::var("FANG_TAPE_PLAY").is_ok() || std::env::var("FANG_ORGANIC").map_or(false, |v| v == GRID);
        for i in 0..SWITCHES.len() {
            let towns = SWITCHES[i] == "FANG_ORGANIC" && !given;
            // what the full game has, always: a build in which it was off by default plays the tape too
            let full = settings::FULL.contains(&SWITCHES[i]) && std::env::var("FANG_TAPE_PLAY").is_err();
            let value = if towns {
                Ok(String::from(TOWNS))
            } else if let (true, Some(n)) = (SWITCHES[i] == "FANG_ROYALE_SEED", seed) {
                Ok(n.to_string())
            } else if let (true, Some(w)) = (SWITCHES[i] == "FANG_WEATHER", settings::weather()) {
                Ok(w)
            } else if full {
                Ok(String::from(if settings::full(SWITCHES[i], false) { "1" } else { "0" }))
            } else {
                std::env::var(SWITCHES[i])
            };
            if let Ok(v) = value {
                if !v.contains('\n') {
                    head.push_str(&format!("set {}={}\n", SWITCHES[i], v));
                }
            }
        }
        if let Ok(p) = std::env::var("FANG_EDITS") {
            if let Ok(text) = std::fs::read_to_string(&p) {
                let lines: Vec<&str> = text.lines().collect();
                head.push_str(&format!("edits {}\n", lines.len()));
                for l in lines.iter() {
                    head.push_str(&format!("| {}\n", l));
                }
            }
        }
        for l in markers.lines() {
            head.push_str(&format!("marker {}\n", l));
        }
        head.push_str("go\n");
        eprintln!("worldvk: tape: recording to {}", path);
        Some(Recorder { file: file, broken: false, waiting: head, dt: 0, size: (0, 0), hold_right: false, frames: 0, stamped: 0, every: every(), begun_us: 0, cost_us: 0, worst_us: 0 })
    }

    // What was typed for the frame that comes, before the console has it: a command can be what crashes.
    pub fn typed(&mut self, text: &str) {
        if text.len() > 0 {
            self.waiting.push_str(&format!("y {}\n", hex_of(text)));
            self.write();
        }
    }

    pub fn settings(&mut self, line: &str) {
        self.waiting.push_str(&format!("settings {}\n", line));
    }

    // What enters a frame, before it is worked out.
    pub fn begin(&mut self, s: &Step) {
        let t = Instant::now();
        let mut line = String::from("f");
        let dt = s.input.dt.to_bits();
        if dt != self.dt {
            line.push_str(&format!(" t={:x}", dt));
            self.dt = dt;
        }
        if s.input.keys != 0 {
            line.push_str(&format!(" k={:x}", s.input.keys));
        }
        if s.input.buttons != 0 {
            line.push_str(&format!(" b={}", s.input.buttons));
        }
        if s.input.dx != 0 || s.input.dy != 0 {
            line.push_str(&format!(" m={},{}", s.input.dx, s.input.dy));
        }
        if s.input.wheel != 0 {
            line.push_str(&format!(" w={}", s.input.wheel));
        }
        if (s.width, s.height) != self.size {
            line.push_str(&format!(" s={}x{}", s.width, s.height));
            self.size = (s.width, s.height);
        }
        if s.hold_right != self.hold_right {
            line.push_str(if s.hold_right { " r=1" } else { " r=0" });
            self.hold_right = s.hold_right;
        }
        if s.shut_console {
            line.push_str(" x=1");
        }
        if s.shut_window {
            line.push_str(" e=1");
        }
        if s.fill {
            line.push_str(" l=1");
        }
        if s.paused {
            line.push_str(" p=1");
        }
        line.push_str(" c=");
        self.waiting.push_str(&line);
        self.write();
        self.begun_us = t.elapsed().as_micros() as u64;
    }

    // At the end of the frame: the chunks built in it, and at times what the game has become.
    pub fn end(&mut self, built: u64, game: &Game) {
        let t = Instant::now();
        self.waiting.push_str(&format!("{}\n", built));
        self.frames += 1;
        if self.frames % self.every == 0 {
            self.stamp(game);
        }
        self.write(); // now: what goes wrong before the next frame begins is not this one's doing
        let us = self.begun_us + t.elapsed().as_micros() as u64;
        self.cost_us += us;
        self.worst_us = self.worst_us.max(us);
    }

    fn stamp(&mut self, game: &Game) {
        if self.stamped == self.frames {
            return;
        }
        self.stamped = self.frames;
        let parts = game.fingerprint();
        self.waiting.push_str(&format!("h {}", self.frames));
        for i in 0..PARTS {
            self.waiting.push_str(&format!(" {:x}", parts[i]));
        }
        self.waiting.push('\n');
    }

    // For a report: the game as it is now, whatever the frame, and everything in the file. False when the tape could not be written.
    pub fn mark(&mut self, game: &Game) -> bool {
        self.stamp(game);
        self.write();
        !self.broken
    }

    fn write(&mut self) {
        if !self.broken {
            if let Err(e) = self.file.write_all(self.waiting.as_bytes()) {
                eprintln!("worldvk: tape: {}: nothing more is recorded", e);
                self.broken = true;
            }
        }
        self.waiting.clear();
    }

    pub fn close(&mut self, game: &Game) {
        self.stamp(game);
        self.waiting.push_str(&format!("end {}\n", self.frames));
        self.write();
        eprintln!("worldvk: tape: {} frames recorded, in {} us altogether, at most {} us in a frame", self.frames, self.cost_us, self.worst_us);
    }
}

fn every() -> u64 {
    match std::env::var("FANG_TAPE_EVERY") {
        Ok(v) => v.trim().parse::<u64>().unwrap_or(EVERY).max(1),
        Err(_) => EVERY,
    }
}

// ---- playing -------------------------------------------------------------------------------------------------------------

pub struct Player {
    pub base: String, // what was built when it began, as keep.rs writes it
    pub settings: Option<String>, // the session began with
    pub markers: String,          // that the map had, a line each
    pub steps: Vec<Step>,
    marks: Vec<(u64, [u64; PARTS])>,
    at: usize, // the next of `marks`
    frames: u64,
    same: u64,
    parted: Option<u64>, // the frame of the first fingerprint that differs
    short: u64,          // frames in which there were fewer chunks to build than the tape has
    whole: bool,         // the tape has its end
    unfinished: bool,    // the last frame has no number of chunks: the session never got to the end of it
    pub fast: bool,
}

fn read_step(line: &str, last: &Step) -> Option<Step> {
    let mut s = Step::new();
    s.input.dt = last.input.dt;
    s.width = last.width;
    s.height = last.height;
    s.hold_right = last.hold_right;
    for word in line.split_whitespace().skip(1) {
        let (name, v) = word.split_once('=')?;
        if name == "t" {
            s.input.dt = f32::from_bits(u32::from_str_radix(v, 16).ok()?);
        } else if name == "k" {
            s.input.keys = u64::from_str_radix(v, 16).ok()?;
        } else if name == "b" {
            s.input.buttons = v.parse::<u8>().ok()?;
        } else if name == "m" {
            let (x, y) = v.split_once(',')?;
            s.input.dx = x.parse::<i32>().ok()?;
            s.input.dy = y.parse::<i32>().ok()?;
        } else if name == "w" {
            s.input.wheel = v.parse::<i32>().ok()?;
        } else if name == "c" {
            s.built = v.parse::<u64>().ok()?;
        } else if name == "s" {
            let (w, h) = v.split_once('x')?;
            s.width = w.parse::<i32>().ok()?;
            s.height = h.parse::<i32>().ok()?;
        } else if name == "x" {
            s.shut_console = v == "1";
        } else if name == "e" {
            s.shut_window = v == "1";
        } else if name == "r" {
            s.hold_right = v == "1";
        } else if name == "p" {
            s.paused = v == "1";
        } else if name == "l" {
            s.fill = v == "1";
        } else {
            return None;
        }
    }
    Some(s)
}

fn read_mark(line: &str) -> Option<(u64, [u64; PARTS])> {
    let words: Vec<&str> = line.split_whitespace().collect();
    if words.len() != PARTS + 2 {
        return None;
    }
    let mut parts = [0u64; PARTS];
    for i in 0..PARTS {
        parts[i] = u64::from_str_radix(words[i + 2], 16).ok()?;
    }
    Some((words[1].parse::<u64>().ok()?, parts))
}

impl Player {
    // FANG_TAPE_PLAY=FILE, None without it. A tape that cannot be read, or whose switches are not the program's: the reason on stderr
    // and exit status 2.
    pub fn from_env() -> Option<Player> {
        let path = match std::env::var("FANG_TAPE_PLAY") {
            Ok(p) => p,
            Err(_) => return None,
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => refuse(&format!("cannot read {}: {}", path, e)),
        };
        let mut p = Player { base: String::new(), settings: None, markers: String::new(), steps: Vec::new(), marks: Vec::new(), at: 0, frames: 0, same: 0, parted: None, short: 0, whole: false, unfinished: false, fast: std::env::var("FANG_TAPE_FAST").map_or(false, |v| v == "1") };
        let mut set: Vec<(String, String)> = Vec::new();
        let mut going = false;
        let mut last = Step::new();
        let mut changed: Option<String> = None;
        let mut typed: Option<String> = None; // of the frame whose line comes
        let complete = text.ends_with('\n');
        let lines: Vec<&str> = text.lines().collect();
        for i in 0..lines.len() {
            let line = lines[i];
            if i == 0 && line != "tape 1" {
                refuse("this is not a tape of version 1 (its first line)");
            }
            if !going {
                if line == "go" {
                    going = true;
                } else if let Some(rest) = line.strip_prefix("settings ") {
                    p.settings = Some(rest.to_string());
                } else if let Some(rest) = line.strip_prefix("base ") {
                    p.base.push_str(rest);
                    p.base.push('\n');
                } else if let Some(rest) = line.strip_prefix("marker ") {
                    p.markers.push_str(&format!("{}\n", rest));
                } else if let Some(rest) = line.strip_prefix("set ") {
                    if let Some((name, v)) = rest.split_once('=') {
                        set.push((name.to_string(), v.to_string()));
                    }
                }
                continue;
            }
            // the last line of a tape that was cut off may be half a line, or a frame that was being worked out
            if i + 1 == lines.len() && !complete {
                if !(line.starts_with("f") && line.ends_with(" c=")) {
                    break;
                }
                p.unfinished = true;
            }
            if let Some(v) = line.strip_prefix("settings ") {
                changed = Some(v.to_string());
            } else if let Some(v) = line.strip_prefix("y ") {
                match text_of(v) {
                    Some(t) => typed = Some(t),
                    None => refuse(&format!("line {}: not a text: {}", i + 1, line)),
                }
            } else if line.starts_with("f") {
                match read_step(line.strip_suffix("c=").unwrap_or(line), &last) {
                    Some(mut s) => {
                        last = s.clone();
                        s.settings = changed.take();
                        s.typed = typed.take().unwrap_or(String::new());
                        if p.unfinished {
                            s.built = u64::MAX; // not known: all that are missing
                        }
                        p.steps.push(s);
                    }
                    None => refuse(&format!("line {}: not a frame: {}", i + 1, line)),
                }
            } else if line.starts_with("h ") {
                match read_mark(line) {
                    Some(m) => p.marks.push(m),
                    None => refuse(&format!("line {}: not a fingerprint of this program ({} parts)", i + 1, PARTS)),
                }
            } else if line.starts_with("end ") {
                p.whole = true;
            } else {
                refuse(&format!("line {}: not understood: {}", i + 1, line));
            }
        }
        if !p.whole {
            if let Some(t) = typed {
                // it ended between what was typed and the rest of that frame
                let mut s = last.clone();
                s.input.keys = 0;
                s.typed = t;
                s.built = u64::MAX;
                p.steps.push(s);
                p.unfinished = true;
            }
        }
        if p.steps.len() == 0 {
            refuse("there is no frame on the tape");
        }
        for i in 0..SWITCHES.len() {
            let here = std::env::var(SWITCHES[i]).ok();
            let mut there: Option<String> = None;
            for s in set.iter() {
                if s.0 == SWITCHES[i] {
                    there = Some(s.1.clone());
                }
            }
            if here != there {
                refuse(&format!("{} is {} here and {} on the tape (tools/tape.sh sets them)", SWITCHES[i], here.unwrap_or(String::from("not set")), there.unwrap_or(String::from("not set"))));
            }
        }
        eprintln!("worldvk: tape: playing {}: {} frames", path, p.steps.len());
        Some(p)
    }

    // What entered frame `frame`, None after the last.
    pub fn step(&self, frame: u64) -> Option<Step> {
        if self.unfinished && self.last(frame) {
            eprintln!("worldvk: tape: at frame={}, which the session did not finish", frame + 1);
        }
        self.steps.get(frame as usize).cloned()
    }

    pub fn last(&self, frame: u64) -> bool {
        frame + 1 >= self.steps.len() as u64
    }

    // Frame `frame` is one of the last `n`, taking one in `step` and always the very last.
    pub fn in_last(&self, frame: u64, max_frames: Option<u64>, n: i64, step: i64) -> bool {
        let end = self.steps.len() as u64;
        let end = max_frames.map_or(end, |m| end.min(m));
        frame < end && end - 1 - frame < n.max(1) as u64 && (end - 1 - frame) % (step.max(1) as u64) == 0
    }

    // Frame `frame` need not be drawn: the replay is a fast one and this is well before its last frame.
    pub fn unseen(&self, frame: u64, max_frames: Option<u64>) -> bool {
        let n = self.steps.len() as u64;
        let end = match max_frames {
            Some(m) => n.min(m),
            None => n,
        };
        self.fast && frame + DRAWN < end
    }

    // At the end of a frame, `built` the chunks that could be built: the game against the tape.
    pub fn frame(&mut self, built: u64, game: &Game) {
        let there = self.steps[self.frames as usize].built;
        if built != there && there != u64::MAX {
            self.short += 1;
        }
        self.frames += 1;
        if self.at >= self.marks.len() || self.marks[self.at].0 != self.frames {
            return;
        }
        let there = self.marks[self.at].1;
        self.at += 1;
        let here = game.fingerprint();
        let mut other = String::new();
        for i in 0..PARTS {
            if here[i] != there[i] {
                other.push_str(if other.len() > 0 { "," } else { "" });
                other.push_str(NAMES[i]);
            }
        }
        if other.len() == 0 {
            self.same += 1;
        } else if self.parted.is_none() {
            self.parted = Some(self.frames);
            let before = if self.at > 1 { self.marks[self.at - 2].0 } else { 0 };
            eprintln!("worldvk: tape: diverged after={} by={} parts={}", before, self.frames, other);
        }
    }

    // The verdict. True when the run was the tape's as far as it went.
    pub fn close(&self, game: &Game) -> bool {
        let p = game.at();
        eprintln!("worldvk: tape: state frame={} seconds={:.2} x={:.1} y={:.1}", self.frames, game.seconds, p.0, p.1);
        if let Some(s) = &game.survival {
            eprintln!("worldvk: tape: survival {}", s.report());
        }
        let ok = self.parted.is_none() && self.short == 0;
        if ok && self.same == 0 {
            refuse(&format!("nothing to compare: the tape's first fingerprint is after frame {}", self.marks.first().map_or(0, |m| m.0)));
        }
        if self.unfinished && self.frames == self.steps.len() as u64 {
            eprintln!("worldvk: tape: alive after the frame the session did not finish");
        }
        eprintln!(
            "worldvk: tape: {} frames={} of={} fingerprints={} same={} chunk_mismatch={} tape={}",
            if ok { "same" } else { "different" },
            self.frames,
            self.steps.len(),
            self.at,
            self.same,
            self.short,
            if self.whole { "whole" } else { "cut" }
        );
        ok
    }
}

fn refuse(why: &str) -> ! {
    eprintln!("worldvk: tape: {}", why);
    std::process::exit(2);
}
