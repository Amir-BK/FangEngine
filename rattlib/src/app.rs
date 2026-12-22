// App: the window, the loop and everything a program asks about. A frame is what happens between two calls of next(): the program
// draws into a list and reports its state; next() draws the list, says what was asked for, and reads the next input.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use fang::frame::Framebuffer;
use fang::host::{Host, Input};
use fang::rng::Rng;

use crate::backend::Backend;
use crate::image::Extras;
use crate::input::{button_bit, key_bit, key_names, Key, Mouse, BUTTONS};
use crate::list::{Assets, DrawList};
use crate::png;
use crate::raster::{Screen, Shape};
use crate::report::*;
use crate::script::{self, Action, Step};
use crate::see::{self, Seen};
use crate::sound::Audio;
use crate::types::{vec3, Color, Vec3};

const HASH_START: u32 = 2166136261;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Run,    // --run SCRIPT
    Stdio,  // no arguments: FANG v2
    Window, // --window
    Help,
    Done,
}

// Eight hex digits.
pub(crate) fn hex(v: u32) -> String {
    let digits = "0123456789abcdef".as_bytes();
    let mut s = String::new();
    for i in 0..8 {
        s.push(digits[((v >> (28 - 4 * i)) & 15) as usize] as char);
    }
    s
}

// What the drawing calls of a frame leave behind.
pub(crate) struct Recording {
    pub(crate) list: DrawList,
    pub(crate) name: String,       // waiting for the next draw call
    pub(crate) turn: Option<Vec3>, // the same
    pub(crate) extras: Extras,     // the same, for pictures
    pub(crate) names: HashMap<String, u32>,
    pub(crate) cleared: bool,
}

pub struct App {
    title: String,
    mode: Mode,
    status: i32, // the exit status, once done
    input: Input,
    before: Input,
    pub(crate) frame: u32,
    time: f32,
    pub(crate) rec: RefCell<Recording>,
    width: i32,
    height: i32,
    pub(crate) assets: Assets,
    pub(crate) report: RefCell<Report>,
    screen: Screen,
    shapes: Vec<Shape>,
    seen: Vec<Seen>,
    backend: Option<Box<dyn Backend>>,
    picture: Framebuffer, // what the backend drew, when there is one
    host: Option<Host>,
    steps: Vec<Step>,
    pc: usize,
    left: u32, // frames still to play of the step at pc
    open: bool,
    hash: u32,
    pub(crate) following: bool,
    pub(crate) trail: Vec3,
    rng: Cell<u32>,
    asked_keys: Cell<u64>,
    asked_buttons: Cell<u8>,
    pub(crate) audio: RefCell<Audio>,
}

enum Source {
    Args(Vec<String>),
    Script(String),
    Help,
}

impl App {
    // The program's screen is width x height pixels (each from 16 to 2048). `title` names the window and the help text. The
    // command line decides what next() does: --run SCRIPT, --window, --help, or nothing (FANG v2 on stdin and stdout).
    pub fn new(title: &str, width: i32, height: i32) -> App {
        let args: Vec<String> = std::env::args().collect();
        App::start(title, width, height, Source::Args(args), None)
    }

    // As new, with a second renderer (rattlib_vk::app is how it is used).
    pub fn with_backend(title: &str, width: i32, height: i32, backend: Box<dyn Backend>) -> App {
        let args: Vec<String> = std::env::args().collect();
        App::start(title, width, height, Source::Args(args), Some(backend))
    }

    // For checks of the library itself: plays `script` and keeps the text (see output) instead of printing and exiting.
    pub fn captured(title: &str, width: i32, height: i32, script: &str) -> App {
        App::start(title, width, height, Source::Script(script.to_string()), None)
    }

    // As captured, for the text of --help.
    pub fn captured_help(title: &str, width: i32, height: i32) -> App {
        App::start(title, width, height, Source::Help, None)
    }

    fn start(title: &str, width: i32, height: i32, source: Source, backend: Option<Box<dyn Backend>>) -> App {
        let captured = match source {
            Source::Args(_) => false,
            _ => true,
        };
        let mut mode = Mode::Stdio;
        let mut problem = String::new();
        let mut text: Option<String> = None;
        let mut wav: Option<String> = None;
        if width < 16 || height < 16 || width > 2048 || height > 2048 {
            problem = format!("App::new(\"{}\", {}, {}): the width and the height are each from 16 to 2048", title, width, height);
        }
        match source {
            Source::Args(args) => {
                if args.len() > 1 {
                    let first = args[1].as_str();
                    if first == "--run" && (args.len() == 3 || (args.len() == 5 && args[3] == "--wav")) {
                        mode = Mode::Run;
                        if args.len() == 5 {
                            wav = Some(args[4].clone());
                        }
                        match std::fs::read_to_string(args[2].as_str()) {
                            Ok(s) => text = Some(s),
                            Err(e) => problem = format!("cannot read the script {}: {}", args[2], e),
                        }
                    } else if first == "--window" && args.len() == 2 {
                        mode = Mode::Window;
                        if backend.is_none() {
                            problem = "--window: this program has no window; build it on rattlib_vk::app (see rattlib/README.md)".to_string();
                        }
                    } else if (first == "--help" || first == "-h") && args.len() == 2 {
                        mode = Mode::Help;
                    } else {
                        problem = format!("unknown arguments: {} (expected --run SCRIPT [--wav FILE], --window, --help or nothing)", args[1..].join(" "));
                    }
                } else if let Some(b) = backend.as_ref() {
                    if b.window_by_default() {
                        mode = Mode::Window;
                    }
                }
            }
            Source::Script(s) => {
                mode = Mode::Run;
                text = Some(s);
            }
            Source::Help => mode = Mode::Help,
        }
        let sink = if captured {
            Sink::Captured
        } else if mode == Mode::Stdio {
            Sink::Stderr
        } else {
            Sink::Stdout
        };
        let mut steps: Vec<Step> = Vec::new();
        if problem.is_empty() {
            if let Some(s) = text {
                match script::parse(&s) {
                    Ok(v) => steps = v,
                    Err(e) => problem = format!("script {}", e),
                }
            }
        }
        let (w, h) = if width < 16 || height < 16 || width > 2048 || height > 2048 { (16, 16) } else { (width, height) };
        let mut app = App {
            title: title.to_string(),
            mode: mode,
            status: 0,
            input: Input::idle(1.0 / 60.0),
            before: Input::idle(1.0 / 60.0),
            frame: 0,
            time: 0.0,
            rec: RefCell::new(Recording {
                list: DrawList { width: w, height: h, clear: Color::BLACK, eye: vec3(0.0, 5.0, 10.0), target: Vec3::ZERO, cmds: Vec::new() },
                name: String::new(),
                turn: None,
                extras: Extras::none(),
                names: HashMap::new(),
                cleared: false,
            }),
            width: w,
            height: h,
            assets: Assets { ball: fang::mesh::icosphere(2), meshes: Vec::new(), uvs: Vec::new(), images: Vec::new() },
            report: RefCell::new(Report::new(sink)),
            screen: Screen::new(w, h),
            shapes: Vec::new(),
            seen: Vec::new(),
            backend: backend,
            picture: Framebuffer::new(w, h),
            host: None,
            steps: steps,
            pc: 0,
            left: 0,
            open: false,
            hash: HASH_START,
            following: false,
            trail: Vec3::ZERO,
            rng: Cell::new(Rng::new(1).state),
            asked_keys: Cell::new(0),
            asked_buttons: Cell::new(0),
            audio: RefCell::new(Audio::new()),
        };
        let audio = app.audio.get_mut();
        audio.keep = captured || wav.is_some();
        audio.wav = wav;
        if !problem.is_empty() {
            if captured {
                app.report.get_mut().line(&problem);
                app.mode = Mode::Done;
                app.status = 2;
                return app;
            }
            eprintln!("{}: {}", app.title, problem);
            std::process::exit(2);
        }
        if app.mode == Mode::Stdio {
            app.host = Some(Host::new(w, h));
        }
        if app.mode == Mode::Window {
            let mut failed = String::new();
            if let Some(b) = app.backend.as_mut() {
                if let Err(e) = b.open_window(title, w, h) {
                    failed = e;
                }
            }
            if !failed.is_empty() {
                eprintln!("{}: cannot open a window: {}", app.title, failed);
                std::process::exit(1);
            }
        }
        app
    }

    // ---- the loop ----

    // Finishes the frame before (if there is one) and starts the next. False when the run is over. With --run, a run in which
    // an expect or a check failed exits here with status 1.
    pub fn next(&mut self) -> bool {
        if self.mode == Mode::Done {
            return false;
        }
        if self.open {
            self.finish_frame();
        }
        match self.mode {
            Mode::Run => self.next_step(),
            Mode::Stdio => {
                let input = match self.host.as_mut() {
                    Some(h) => h.poll(),
                    None => None,
                };
                match input {
                    Some(i) => {
                        self.begin(i);
                        true
                    }
                    None => {
                        self.sound_end();
                        self.report.get_mut().settle();
                        self.mode = Mode::Done;
                        false
                    }
                }
            }
            Mode::Window => {
                let mut input = Ok(None);
                if let Some(b) = self.backend.as_mut() {
                    input = b.poll();
                }
                match input {
                    Ok(Some(i)) => {
                        self.begin(i);
                        true
                    }
                    Ok(None) => {
                        self.sound_end();
                        self.report.get_mut().settle();
                        self.mode = Mode::Done;
                        false
                    }
                    Err(e) => self.broken(&e),
                }
            }
            Mode::Help => {
                if self.frame == 0 {
                    self.begin(Input::idle(1.0 / 60.0));
                    true
                } else {
                    self.help();
                    self.mode = Mode::Done;
                    false
                }
            }
            Mode::Done => false,
        }
    }

    fn broken(&mut self, what: &str) -> bool {
        eprintln!("{}: {}", self.title, what);
        if self.report.get_mut().sink != Sink::Captured {
            std::process::exit(1);
        }
        self.mode = Mode::Done;
        self.status = 1;
        false
    }

    fn next_step(&mut self) -> bool {
        loop {
            if self.pc >= self.steps.len() {
                self.finish_run();
                return false;
            }
            if let Action::Play { input, frames } = self.steps[self.pc].action {
                if self.left == 0 {
                    self.left = frames;
                }
                self.left -= 1;
                if self.left == 0 {
                    self.pc += 1;
                }
                self.begin(input);
                return true;
            }
            self.query();
            self.pc += 1;
        }
    }

    fn begin(&mut self, input: Input) {
        self.before = self.input;
        self.input = input;
        self.frame = self.frame.wrapping_add(1);
        // counted from the frame number in a script, so that it does not drift
        if self.mode == Mode::Run {
            self.time = ((self.frame - 1) as f32) / 60.0;
        } else if self.frame > 1 {
            self.time += self.before.dt;
        }
        let rec = self.rec.get_mut();
        rec.list.cmds.clear();
        rec.list.clear = Color::BLACK;
        rec.names.clear();
        rec.cleared = false;
        self.open = true;
    }

    fn finish_frame(&mut self) {
        self.open = false;
        let frame = self.frame;
        if self.mode != Mode::Help {
            self.sound_frame(); // --help lists the sounds that were asked for and carries none out
        }
        let rec = self.rec.get_mut();
        let report = self.report.get_mut();
        if !rec.name.is_empty() {
            let name = std::mem::take(&mut rec.name);
            let detail = format!("name(\"{}\") was not followed by a draw call in this frame", name);
            report.warn(frame, WARN_ARGUMENT, &name, &detail);
        }
        if rec.turn.take().is_some() {
            report.warn(frame, WARN_ARGUMENT, "", "turn() was not followed by a draw call in this frame");
        }
        let words = std::mem::replace(&mut rec.extras, Extras::none()).waiting();
        for i in 0..words.len() {
            let detail = format!("{}() was not followed by a draw call in this frame", words[i]);
            report.warn(frame, WARN_ARGUMENT, "", &detail);
        }
        if !rec.cleared && !rec.list.cmds.is_empty() {
            report.warn(frame, WARN_CLEAR, &rec.list.cmds[0].name, "this frame never called clear(); call app.clear(color) first in the loop");
        }
        self.screen.draw(&rec.list, &self.assets, &mut self.shapes);
        see::analyse(frame, &rec.list, &self.shapes, &mut self.screen, &self.assets, &mut self.seen, report);
        if self.mode == Mode::Help {
            return;
        }
        let mut failed = String::new();
        if let Some(b) = self.backend.as_mut() {
            let result = if self.mode == Mode::Window { b.present(&rec.list, &self.assets) } else { b.render(&rec.list, &self.assets, &mut self.picture) };
            if let Err(e) = result {
                failed = e;
            }
        }
        if !failed.is_empty() {
            self.broken(&failed);
            return;
        }
        if self.mode == Mode::Window {
            return;
        }
        let shown = if self.backend.is_some() { &self.picture } else { &self.screen.fb };
        let mut h = self.hash;
        let c = &shown.color;
        let mut i = 0;
        while i + 3 < c.len() {
            let word = (c[i] as u32) | ((c[i + 1] as u32) << 8) | ((c[i + 2] as u32) << 16);
            h = (h ^ word).wrapping_mul(16777619);
            i += 4;
        }
        self.hash = h;
        if let Some(host) = self.host.as_mut() {
            host.present(shown);
        }
    }

    // print, look, shot and expect: about the frame that was drawn last
    fn query(&mut self) {
        let line = self.steps[self.pc].line;
        let frame = self.frame;
        let report = self.report.get_mut();
        match &self.steps[self.pc].action {
            Action::Play { .. } => {}
            Action::Print => {
                let s = report.state_line(frame);
                report.line(&s);
            }
            Action::Look => {
                see::look(frame, &self.rec.get_mut().list, &self.seen, report);
                self.audio.get_mut().look(frame, report);
            }
            Action::Shot { file } => {
                let shown = if self.backend.is_some() { &self.picture } else { &self.screen.fb };
                match std::fs::write(file.as_str(), png::encode(shown)) {
                    Ok(_) => {
                        let s = format!("shot frame={} file={}", frame, file);
                        report.line(&s);
                    }
                    Err(e) => {
                        report.other_failures += 1;
                        let s = format!("fail frame={} line={} shot=\"{}\" cannot be written: {} (does the folder exist?)", frame, line, file, e);
                        report.line(&s);
                    }
                }
            }
            Action::Expect { name, op, value, text } => {
                // sound.NAME and playing.NAME are the library's, unless the program has a state value of that name
                match self.audio.get_mut().answer(name) {
                    Some(have) if !report.has(name) => report.expect_value(frame, line, *op, value, text, name, have),
                    _ => report.expect(frame, line, name, *op, value, text),
                }
            }
        }
    }

    // At the end of the frame: the sound calls are carried out and the frame's samples are mixed; in a window they go to the device.
    fn sound_frame(&mut self) {
        let audio = self.audio.get_mut();
        let mut wanted: Option<usize> = None;
        if self.mode == Mode::Window {
            if let Some(b) = self.backend.as_mut() {
                wanted = b.sound_wanted();
            }
        }
        let n = match wanted {
            Some(n) => n,
            None if self.mode == Mode::Run => (crate::synth::RATE / 60) as usize,
            None => audio.samples_for(self.input.dt),
        };
        audio.frame(self.frame, n, self.report.get_mut());
        if wanted.is_some() {
            if let Some(b) = self.backend.as_mut() {
                b.sound_push(&audio.block);
            }
        }
    }

    fn sound_end(&mut self) {
        self.audio.get_mut().end(self.frame, self.report.get_mut());
    }

    // A file or a line of notes the program cannot go on without: says what is wrong and ends with status 2.
    pub(crate) fn refuse_run(&mut self, what: &str) {
        if self.report.get_mut().sink == Sink::Captured {
            self.report.get_mut().line(what);
            self.mode = Mode::Done;
            self.status = 2;
            self.open = false;
            return;
        }
        eprintln!("{}: {}", self.title, what);
        std::process::exit(2);
    }

    fn finish_run(&mut self) {
        self.mode = Mode::Done;
        self.sound_end();
        let audio = self.audio.get_mut();
        let report = self.report.get_mut();
        if !audio.save(self.frame, report) {
            report.other_failures += 1;
        }
        report.settle();
        report.repeats();
        let failed = report.failed();
        let s = format!(
            "done frames={} checks={} expects={} failed={} warnings={}{} pixels={}",
            self.frame,
            report.checks(),
            report.expects,
            failed,
            report.warning_count(),
            audio.summary(),
            hex(self.hash)
        );
        report.line(&s);
        self.status = if failed > 0 { 1 } else { 0 };
        if self.status != 0 && report.sink != Sink::Captured {
            std::process::exit(self.status);
        }
    }

    fn help(&mut self) {
        let mut text = String::new();
        text.push_str(&format!("usage: {} [--run SCRIPT | --window | --help]\n", self.title));
        let windowed = match self.backend.as_ref() {
            Some(b) => b.window_by_default(),
            None => false,
        };
        if windowed {
            text.push_str("  (no argument)  opens the window\n");
        } else {
            text.push_str("  (no argument)  speaks FANG v2 on stdin and stdout, for the bridge page\n");
        }
        text.push_str("  --run SCRIPT   plays the script with no window and prints text; status 0 when every expect and check held\n");
        text.push_str("  --window       opens a window (only in a program built on rattlib-vk)\n");
        text.push_str("  --help         this text\n");
        text.push_str(&format!("screen: {}x{}\n", self.width, self.height));
        let keys = key_names(self.asked_keys.get());
        text.push_str(&format!("keys asked about in the first frame: {}\n", if keys.is_empty() { "none".to_string() } else { keys }));
        let mut mouse = String::new();
        for i in 0..BUTTONS.len() {
            if self.asked_buttons.get() & BUTTONS[i].2 != 0 {
                if !mouse.is_empty() {
                    mouse.push(' ');
                }
                mouse.push_str(BUTTONS[i].1);
            }
        }
        if !mouse.is_empty() {
            text.push_str(&format!("mouse buttons asked about in the first frame: {}\n", mouse));
        }
        let state = self.report.get_mut().state_names();
        text.push_str(&format!("state values: {}\n", if state.is_empty() { "none".to_string() } else { state }));
        let mut names = String::new();
        for i in 0..self.seen.len() {
            if !self.seen[i].name.is_empty() {
                if !names.is_empty() {
                    names.push(' ');
                }
                names.push_str(&self.seen[i].name);
            }
        }
        text.push_str(&format!("names drawn in the first frame: {}\n", if names.is_empty() { "none".to_string() } else { names }));
        let sounds = self.audio.get_mut().asked();
        if !sounds.is_empty() {
            text.push_str(&format!("sounds played in the first frame: {}\n", sounds));
            text.push_str("  --run SCRIPT --wav FILE  also writes the run's sound to a WAV file\n");
        }
        text.push_str(&format!("script steps, one a line: {}", script::STEPS));
        self.report.get_mut().line(&text);
    }

    // Something the program cannot go on without is missing or broken: status 2, as for a script that does not parse.
    pub(crate) fn give_up(&mut self, problem: &str) {
        if self.report.get_mut().sink == Sink::Captured {
            self.report.get_mut().line(problem);
            self.mode = Mode::Done;
            self.status = 2;
            return;
        }
        eprintln!("{}: {}", self.title, problem);
        std::process::exit(2);
    }

    // ---- time and size ----

    // Seconds the frame stands for: 1/60 in a script, the real time of the last frame in a window.
    pub fn dt(&self) -> f32 {
        self.input.dt
    }

    // Seconds since the first frame.
    pub fn time(&self) -> f32 {
        self.time
    }

    // The number of the frame, 1 on the first: the number the printed text uses.
    pub fn frame(&self) -> i32 {
        self.frame.min(2_000_000_000) as i32
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    // ---- input ----

    // The key is held.
    pub fn down(&self, key: Key) -> bool {
        let bit = key_bit(key);
        self.asked_keys.set(self.asked_keys.get() | bit);
        self.input.keys & bit != 0
    }

    // It went down in this frame.
    pub fn pressed(&self, key: Key) -> bool {
        self.down(key) && self.before.keys & key_bit(key) == 0
    }

    // It came up in this frame.
    pub fn released(&self, key: Key) -> bool {
        !self.down(key) && self.before.keys & key_bit(key) != 0
    }

    pub fn mouse_down(&self, button: Mouse) -> bool {
        let bit = button_bit(button);
        self.asked_buttons.set(self.asked_buttons.get() | bit);
        self.input.buttons & bit != 0
    }

    pub fn mouse_pressed(&self, button: Mouse) -> bool {
        self.mouse_down(button) && self.before.buttons & button_bit(button) == 0
    }

    pub fn mouse_released(&self, button: Mouse) -> bool {
        !self.mouse_down(button) && self.before.buttons & button_bit(button) != 0
    }

    // How far the mouse moved in this frame, in pixels: + right. There is no mouse position.
    pub fn mouse_dx(&self) -> f32 {
        self.input.dx as f32
    }

    // + down.
    pub fn mouse_dy(&self) -> f32 {
        self.input.dy as f32
    }

    // Notches in this frame, + away from the user.
    pub fn mouse_wheel(&self) -> f32 {
        self.input.wheel as f32
    }

    // ---- random numbers: the same in every run, unless seed() is given something that differs ----

    pub fn seed(&self, seed: u32) {
        self.rng.set(Rng::new(seed).state);
    }

    fn roll(&self) -> Rng {
        let mut r = Rng { state: self.rng.get() };
        let copy = r;
        r.next_u32();
        self.rng.set(r.state);
        copy
    }

    // From lo up to (not including) hi.
    pub fn random(&self, lo: f32, hi: f32) -> f32 {
        let mut r = self.roll();
        r.range(lo.min(hi), lo.max(hi))
    }

    // A whole number from lo to hi, both included.
    pub fn random_i(&self, lo: i32, hi: i32) -> i32 {
        let mut r = self.roll();
        let (a, b) = (lo.min(hi) as i64, lo.max(hi) as i64);
        (a + (r.next_u32() as i64) % (b - a + 1)) as i32
    }

    // ---- state and checks ----

    // Named values that `print` shows and `expect` tests. A value stays until it is set again.
    pub fn state_i(&mut self, name: &str, value: i32) {
        self.set_state(name, Value::Int(value));
    }

    pub fn state_f(&mut self, name: &str, value: f32) {
        self.set_state(name, Value::Float(value));
    }

    pub fn state_b(&mut self, name: &str, value: bool) {
        self.set_state(name, Value::Bool(value));
    }

    pub fn state_s(&mut self, name: &str, value: &str) {
        self.set_state(name, Value::Text(value.to_string()));
    }

    fn set_state(&mut self, name: &str, value: Value) {
        let mut clean = String::new();
        for ch in name.chars() {
            clean.push(if ch.is_whitespace() || ch == '=' || ch == '"' { '_' } else { ch });
        }
        if clean != name || clean.is_empty() {
            let detail = format!("state name \"{}\" has a space, = or \" in it (or is empty); it is written {}", name, clean);
            self.report.get_mut().warn(self.frame, WARN_ARGUMENT, &clean, &detail);
        }
        self.report.get_mut().set(self.frame, &clean, value);
    }

    // Something that must be true in every frame. A failure is printed once, with the frame, and the run exits with status 1.
    pub fn check(&mut self, ok: bool, what: &str) {
        self.report.get_mut().check(self.frame, ok, what);
    }

    // ---- for checks of the library and for tools ----

    // What happens when the program stops calling next(): questions left in the script are answered; frames left in it are a
    // failure. Dropping the App does this, so a program has no reason to call it.
    pub fn abandon(&mut self) {
        if self.mode == Mode::Help {
            if self.open {
                self.finish_frame();
            }
            self.help();
            self.mode = Mode::Done;
            return;
        }
        if self.mode != Mode::Run {
            return;
        }
        if self.open {
            self.finish_frame();
        }
        let mut unplayed: u64 = self.left as u64;
        let from = if self.left > 0 { self.pc + 1 } else { self.pc };
        for i in from..self.steps.len() {
            if let Action::Play { frames, .. } = self.steps[i].action {
                unplayed += frames as u64;
            }
        }
        if unplayed == 0 {
            // only questions about the last frame are left
            while self.pc < self.steps.len() {
                self.query();
                self.pc += 1;
            }
        } else {
            self.report.get_mut().other_failures += 1;
            let s = format!("fail frame={} the program left its loop with {} script frames still to play: do not break out of `while app.next()`", self.frame, unplayed);
            self.report.get_mut().line(&s);
        }
        self.finish_run();
    }

    // How many pixels of the last finished frame a second renderer drew otherwise than the software one (0 without one).
    pub fn renderer_difference(&self) -> u32 {
        if self.backend.is_none() {
            return 0;
        }
        let (a, b) = (&self.screen.fb.color, &self.picture.color);
        let mut n = 0;
        let mut i = 0;
        while i + 3 < a.len() && i + 3 < b.len() {
            if a[i] != b[i] || a[i + 1] != b[i + 1] || a[i + 2] != b[i + 2] {
                n += 1;
            }
            i += 4;
        }
        n
    }

    // The text of a captured run so far.
    pub fn output(&self) -> String {
        self.report.borrow().output.clone()
    }

    // The exit status of a captured run that is over.
    pub fn status(&self) -> i32 {
        self.status
    }

    // The call named `name` in the last finished frame, as `look` tells it.
    pub fn seen(&self, name: &str) -> Option<&Seen> {
        for i in 0..self.seen.len() {
            if self.seen[i].name == name {
                return Some(&self.seen[i]);
            }
        }
        None
    }

    // A pixel of the software renderer's picture of the last finished frame.
    pub fn pixel(&self, x: i32, y: i32) -> Color {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return Color::BLACK;
        }
        let o = ((y * self.width + x) * 4) as usize;
        Color::rgb(self.screen.fb.color[o], self.screen.fb.color[o + 1], self.screen.fb.color[o + 2])
    }
}

// A program that leaves its loop before the script is over has not been tested: say so, and fail.
impl Drop for App {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.abandon();
        }
    }
}
