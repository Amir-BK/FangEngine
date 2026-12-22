// worldvk::tape - a session in the window, written down so that it can be played again exactly (docs/design/feedback.md).
// FANG_TAPE=FILE records one, FANG_TAPE_PLAY=FILE plays it (tools/tape.sh does that: hidden, with the tape's switches). With FANG_TAPE_FAST=1
// only the last frames are drawn (DRAWN), for the picture at the end; FANG_VK_FRAMES=N ends the run after N frames, as ever.
//
// A tape is text. First what the session was made with, up to `go`:
//   tape 1                       the version of this format
//   build WORDS                  what the file PROGRAM.build beside the program says (the build scripts write the commit there)
//   set FANG_NAME=value          every switch of SWITCHES that was set
//   edits N                      the edit file (FANG_EDITS): N lines follow, each after "| "
// then a line for every frame, `f` and those of these that are not as usual (nothing pressed, nothing built, the step, size and r of the frame before):
//   t=HEX    the time step, the bits of the f32         k=HEX  keys          b=N  buttons     m=DX,DY  mouse    w=N  wheel
//   c=N      chunks built beyond the 3 x 3              s=WxH  size          y=HEX  typed (UTF-8)
//   x=1      Escape closed the console                  e=1    Escape closed survival's window              l=1  the view is being filled
//   r=1/0    from here on the window cannot / can capture the mouse (edit mode turns the view otherwise)
// and between them
//   h N PART...                  after N frames: the fingerprint of the game (worldlib's fingerprint.rs), hexadecimal, 0 for a part that is not there
//   end N                        the session ended, after N frames; a tape without it was cut off (a crash) and plays up to its last whole line

use std::io::Write;
use std::time::Instant;

use fang::host::Input;
use worldlib::fingerprint::{NAMES, PARTS};
use worldlib::game::Game;

const DRAWN: u64 = 240; // frames drawn at the end of a fast replay: the distant trees and houses take a while to be there
const EVERY: u64 = 60; // frames between two fingerprints (FANG_TAPE_EVERY=N: another number, to find the very frame of a difference)

// The switches that change the game or the picture: the only ones a tape keeps, and the only ones tools/tape.sh takes from one (it reads
// this list). None may name a file or a folder. Sound is not among them: it changes nothing in the game.
pub const SWITCHES: [&str; 47] = [
    "FANG_AIRFIELD",
    "FANG_AUTOPILOT",
    "FANG_CARS",
    "FANG_CIVIC",
    "FANG_CMD",
    "FANG_CMD_AT",
    "FANG_COLLIDE",
    "FANG_DAY",
    "FANG_FLIGHT_CAM",
    "FANG_HORDE",
    "FANG_HORDE_LOD",
    "FANG_HORDE_NAIVE",
    "FANG_HOUSES",
    "FANG_ORGANIC",
    "FANG_RELIEF",
    "FANG_SURVHUD_DEMO",
    "FANG_SURVIVAL",
    "FANG_TIME",
    "FANG_TRAFFIC",
    "FANG_VK_AO",
    "FANG_VK_AT_PLANE",
    "FANG_VK_BIRDS",
    "FANG_VK_BLOOM",
    "FANG_VK_CLOUDS",
    "FANG_VK_CLOUD_COVER",
    "FANG_VK_CLOUD_HALF",
    "FANG_VK_DASH",
    "FANG_VK_DETAIL",
    "FANG_VK_FAR",
    "FANG_VK_FAR_REBAKE",
    "FANG_VK_GRADE",
    "FANG_VK_HEIGHTFMT",
    "FANG_VK_HLSL",
    "FANG_VK_HOUSES",
    "FANG_VK_HUD",
    "FANG_VK_LOOK",
    "FANG_VK_MAXVIEW",
    "FANG_VK_MSAA",
    "FANG_VK_ROADS",
    "FANG_VK_ROADS_KM",
    "FANG_VK_STAGING",
    "FANG_VK_START",
    "FANG_VK_SUN",
    "FANG_VK_TREES",
    "FANG_VK_TREES_KM",
    "FANG_VK_TREES_RATE",
    "FANG_VK_VIEW",
];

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
    pub hold_right: bool, // edit mode: the window cannot capture the mouse (the pointer's own rule, by platform)
}

impl Step {
    pub fn new() -> Step {
        Step { input: Input::idle(0.0), typed: String::new(), shut_console: false, shut_window: false, width: 0, height: 0, built: 0, fill: false, hold_right: false }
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
    waiting: String, // not written yet: a write a frame would show in the frame times
    dt: u32,         // of the frame before
    size: (i32, i32),
    hold_right: bool,
    frames: u64,
    every: u64,
    cost_us: u64, // what recording took, all frames and the longest
    worst_us: u64,
}

impl Recorder {
    // FANG_TAPE=FILE, None without it.
    pub fn from_env() -> Option<Recorder> {
        let path = match std::env::var("FANG_TAPE") {
            Ok(p) => p,
            Err(_) => return None,
        };
        if path.len() == 0 {
            return None;
        }
        let file = match std::fs::File::create(&path) {
            Ok(f) => f,
            Err(e) => {
                eprintln!("worldvk: tape: cannot write {}: {}", path, e);
                return None;
            }
        };
        let mut head = String::from("tape 1\n");
        let program = std::env::args().next().unwrap_or(String::new());
        let build = std::fs::read_to_string(format!("{}.build", program.trim_end_matches(".exe"))).unwrap_or(String::from("unknown"));
        head.push_str(&format!("build {}\n", build.lines().next().unwrap_or("unknown")));
        for i in 0..SWITCHES.len() {
            if let Ok(v) = std::env::var(SWITCHES[i]) {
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
        head.push_str("go\n");
        eprintln!("worldvk: tape: recording to {}", path);
        Some(Recorder { file: file, waiting: head, dt: 0, size: (0, 0), hold_right: false, frames: 0, every: every(), cost_us: 0, worst_us: 0 })
    }

    // At the end of a frame: what entered it, and what the game has become.
    pub fn frame(&mut self, s: &Step, game: &Game) {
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
        if s.built != 0 {
            line.push_str(&format!(" c={}", s.built));
        }
        if (s.width, s.height) != self.size {
            line.push_str(&format!(" s={}x{}", s.width, s.height));
            self.size = (s.width, s.height);
        }
        if s.hold_right != self.hold_right {
            line.push_str(if s.hold_right { " r=1" } else { " r=0" });
            self.hold_right = s.hold_right;
        }
        if s.typed.len() > 0 {
            line.push_str(&format!(" y={}", hex_of(&s.typed)));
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
        line.push('\n');
        self.waiting.push_str(&line);
        self.frames += 1;
        if self.frames % self.every == 0 {
            self.stamp(game);
            self.write();
        }
        let us = t.elapsed().as_micros() as u64;
        self.cost_us += us;
        self.worst_us = self.worst_us.max(us);
    }

    fn stamp(&mut self, game: &Game) {
        let parts = game.fingerprint();
        self.waiting.push_str(&format!("h {}", self.frames));
        for i in 0..PARTS {
            self.waiting.push_str(&format!(" {:x}", parts[i]));
        }
        self.waiting.push('\n');
    }

    fn write(&mut self) {
        if let Err(e) = self.file.write_all(self.waiting.as_bytes()) {
            eprintln!("worldvk: tape: {}", e);
        }
        self.waiting.clear();
    }

    pub fn close(&mut self, game: &Game) {
        if self.frames % self.every != 0 {
            self.stamp(game);
        }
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
    pub steps: Vec<Step>,
    marks: Vec<(u64, [u64; PARTS])>,
    at: usize, // the next of `marks`
    frames: u64,
    same: u64,
    parted: Option<u64>, // the frame of the first fingerprint that differs
    short: u64,          // frames in which there were fewer chunks to build than the tape has
    whole: bool,         // the tape has its end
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
        } else if name == "y" {
            s.typed = text_of(v)?;
        } else if name == "x" {
            s.shut_console = v == "1";
        } else if name == "e" {
            s.shut_window = v == "1";
        } else if name == "r" {
            s.hold_right = v == "1";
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
        let mut p = Player { steps: Vec::new(), marks: Vec::new(), at: 0, frames: 0, same: 0, parted: None, short: 0, whole: false, fast: std::env::var("FANG_TAPE_FAST").map_or(false, |v| v == "1") };
        let mut set: Vec<(String, String)> = Vec::new();
        let mut going = false;
        let mut last = Step::new();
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
                } else if let Some(rest) = line.strip_prefix("set ") {
                    if let Some((name, v)) = rest.split_once('=') {
                        set.push((name.to_string(), v.to_string()));
                    }
                }
                continue;
            }
            // the last line of a tape that was cut off may be half a line
            if i + 1 == lines.len() && !complete {
                break;
            }
            if line.starts_with("f") {
                match read_step(line, &last) {
                    Some(s) => {
                        last = s.clone();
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
        self.steps.get(frame as usize).cloned()
    }

    pub fn last(&self, frame: u64) -> bool {
        frame + 1 >= self.steps.len() as u64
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
        if built != self.steps[self.frames as usize].built {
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
        // with no fingerprint compared nothing was shown
        let ok = self.parted.is_none() && self.short == 0 && self.same > 0;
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
