// A window's session written down, and the reports on it (docs/design/feedback.md, "Step 3"). What enters a program in a frame is an Input, so a
// session is a script that --run plays: a `tick` a frame, written before the program sees it, and now and then a `same`, what the
// library held after it. With FANG_REPORT=1 the session lies in the reports' folder and goes at its end if nothing was reported.

use std::fs::File;
use std::io::Write;

use fang::host::Input;
use fang::reports::{self, Session};

use crate::input::{key_names, BUTTONS};
use crate::list::{Assets, DrawList};
use crate::report::{Report, Value};
use crate::types::Vec3;

pub(crate) const EVERY: u32 = 60; // frames between two `same`
const KEPT: usize = 600; // frames whose times a report has
pub(crate) const HEADER: &str = "# session 1 "; // how such a script begins; the line is not counted

// What a report tells of a frame.
pub(crate) struct Moment {
    pub frame: u32,
    pub seconds: f32,
    pub picture: Vec<u8>, // PNG
    pub look: String,
    pub state: String,
}

pub(crate) struct Keeper {
    session: Option<Session>, // none: only a tape (FANG_TAPE)
    file: Option<File>,       // none once it could not be written
    path: String,
    program: String,
    stamped: u32, // the frame of the last `same`
    pub failures: usize, // reports of failed checks that were made
    ms: Vec<f64>, // a ring of the frames' times
    at: usize,
}

// The program's name as its reports and tapes have it: build/skyhop-rustc and skyhop.exe are skyhop.
fn program_name(first: &str) -> String {
    let mut name = first.rsplit(|c: char| c == '/' || c == '\\').next().unwrap_or("");
    for end in [".exe", "-rustc", "-rattle-dev", "-rattle-o3", "-proved", "-o3"] {
        name = name.strip_suffix(end).unwrap_or(name);
    }
    let clean: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
    if clean.is_empty() { "program".to_string() } else { clean }
}

// On one line, without control characters.
fn flat(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

impl Keeper {
    // `script`: the text of --run, which is the session then; without it a window's frames are written. `folder`: for a check, instead of
    // the environment. None when nothing is to be kept, or cannot be (said on stderr: the program goes on without).
    pub fn new(name: &str, width: i32, height: i32, script: Option<&str>, folder: Option<&str>) -> Option<Keeper> {
        let mut session = None;
        let mut path = String::new();
        if folder.is_some() || reports::wanted() {
            let place = match folder {
                Some(f) => Ok(f.to_string()),
                None => reports::place(),
            };
            match place.and_then(|f| Session::open(&f)) {
                Ok(s) => {
                    path = s.tape();
                    session = Some(s);
                }
                Err(e) => eprintln!("{}: report: {}", name, e),
            }
        }
        if session.is_none() && script.is_none() {
            path = std::env::var("FANG_TAPE").unwrap_or(String::new());
        }
        if path.is_empty() {
            return None;
        }
        let mut k = Keeper { session: session, file: None, path: path, program: program_name(name), stamped: 0, failures: 0, ms: Vec::new(), at: 0 };
        match File::create(k.path.as_str()) {
            Ok(f) => k.file = Some(f),
            Err(e) => eprintln!("{}: the session is not written down: {}: {}", k.program, k.path, e),
        }
        let mut head = format!("{}program={} size={}x{} {}\n", HEADER, k.program, width, height, reports::build());
        if let Some(text) = script {
            for line in text.lines() {
                // a copy that is played again writes nothing
                if line.trim_start().starts_with("shot") {
                    head.push_str("# ");
                }
                head.push_str(line);
                head.push('\n');
            }
        }
        k.write(&head);
        Some(k)
    }

    fn write(&mut self, text: &str) {
        let result = match self.file.as_mut() {
            Some(f) => f.write_all(text.as_bytes()),
            None => return,
        };
        if let Err(e) = result {
            eprintln!("{}: the session is not written down any further: {}: {}", self.program, self.path, e);
            self.file = None;
        }
    }

    pub fn whole(&self) -> bool {
        self.file.is_some()
    }

    pub fn reports(&self) -> bool {
        self.session.is_some()
    }

    // What the window gives the program for the next frame.
    pub fn tick(&mut self, input: &Input) {
        let ms = (input.dt as f64) * 1000.0;
        if self.ms.len() < KEPT {
            self.ms.push(ms);
        } else {
            self.ms[self.at] = ms;
            self.at = (self.at + 1) % KEPT;
        }
        let mut line = format!("tick {}", input.dt);
        let mut keys = key_names(input.keys).replace(' ', "+");
        for i in 0..BUTTONS.len() {
            if input.buttons & BUTTONS[i].2 != 0 {
                if !keys.is_empty() {
                    keys.push('+');
                }
                keys.push_str(BUTTONS[i].1);
            }
        }
        if !keys.is_empty() {
            line.push(' ');
            line.push_str(&keys);
        }
        if input.dx != 0 || input.dy != 0 {
            line.push_str(&format!(" mouse={},{}", input.dx, input.dy));
        }
        if input.wheel != 0 {
            line.push_str(&format!(" wheel={}", input.wheel));
        }
        line.push('\n');
        self.write(&line);
    }

    // After `frame`, which left this behind.
    pub fn same(&mut self, frame: u32, held: Held) {
        if self.stamped != frame {
            self.stamped = frame;
            self.write(&format!("same {}\n", held.words()));
        }
    }

    pub fn died(&mut self, frame: u32) {
        self.write(&format!("# died frame={}\n", frame));
    }

    // The session is over as it should be.
    pub fn close(&mut self) {
        self.write("# end\n");
        self.file = None;
        if let Some(s) = &self.session {
            if let Err(e) = s.close() {
                eprintln!("{}: report: {}", self.program, e);
            }
        }
    }

    // A report of a person (`at`: where they pointed) or of a failed check (`fails`: its key, then the lines). Says what became of it.
    pub fn file(&mut self, text: &str, m: &Moment, at: Option<(i32, i32, &str)>, fails: &[String], windowed: bool) -> String {
        let said = match self.try_file(text, m, at, fails, windowed) {
            Ok(s) => s,
            Err(e) => format!("not filed: {}", e),
        };
        eprintln!("{}: report: {}", self.program, said);
        said
    }

    fn try_file(&mut self, text: &str, m: &Moment, at: Option<(i32, i32, &str)>, fails: &[String], windowed: bool) -> Result<String, String> {
        let whole = self.whole();
        let s = match self.session.as_mut() {
            Some(s) => s,
            None => return Err("FANG_REPORT=1 is not set".to_string()),
        };
        if !fails.is_empty() {
            if let Some(name) = again(s, &self.program, &flat(&fails[0]), m.frame)? {
                return Ok(format!("{} again, see {}", flat(&fails[0]), name));
            }
        }
        let name = s.begin()?;
        self.failures += if fails.is_empty() { 0 } else { 1 };
        let mut t = format!("report 1\ntext {}\nprogram {}\nsession {}\nframe {}\nseconds {:.2}\nbuild {}\n", flat(text), self.program, s.name, m.frame, m.seconds, reports::build());
        if let Some((x, y, thing)) = at {
            t.push_str(&format!("pointer {} {}\nthing {}\n", x, y, flat(thing)));
        }
        if !m.state.is_empty() {
            t.push_str(&format!("state {}\n", flat(&m.state)));
        }
        for i in 0..fails.len() {
            t.push_str(&if i == 0 { format!("failed {}\n", flat(&fails[0])) } else { format!("{}\n", flat(&fails[i])) });
        }
        if windowed {
            t.push_str(&reports::times(&self.ms));
        }
        std::fs::write(s.beside(&name, "picture.png"), &m.picture).map_err(|e| format!("cannot write the picture of {}: {}", name, e))?;
        std::fs::write(s.beside(&name, "look.txt"), &m.look).map_err(|e| format!("cannot write what is seen in {}: {}", name, e))?;
        s.finish(&name, &t)?;
        Ok(if whole { format!("{} is filed.", name) } else { format!("{} is filed, but the session could not be written down.", name) })
    }
}

// The same check of the same program has a report that is not dealt with (or that nobody wants): it gets a line in its log instead.
fn again(s: &Session, program: &str, key: &str, frame: u32) -> Result<Option<String>, String> {
    let (program, failed) = (format!("program {}", program), format!("failed {}", key));
    for (name, text) in s.reports()?.iter() {
        if !text.lines().any(|l| l.trim_end() == program) || !text.lines().any(|l| l.trim_end() == failed) {
            continue;
        }
        let log = std::fs::read_to_string(s.beside(name, "log.txt")).unwrap_or(String::new());
        let mut done = false;
        for l in log.lines() {
            match l.split(' ').next().unwrap_or("") {
                "fixed" | "seen" => done = true,
                "approved" | "declined" => done = false,
                _ => {}
            }
        }
        if done {
            continue;
        }
        let line = format!("note machine again frame={} {}\n", frame, reports::build());
        std::fs::OpenOptions::new().create(true).append(true).open(s.beside(name, "log.txt")).and_then(|mut f| f.write_all(line.as_bytes())).map_err(|e| format!("cannot write the log of {}: {}", name, e))?;
        return Ok(Some(name.clone()));
    }
    Ok(None)
}

// ---- what the library holds after a frame ----

#[derive(Clone, Copy, PartialEq)]
pub struct Held {
    pub state: u32,  // the state values
    pub random: u32, // the random numbers to come
    pub draw: u32,   // the draw list
}

impl Held {
    fn words(self) -> String {
        format!("state={} random={} draw={}", crate::app::hex(self.state), crate::app::hex(self.random), crate::app::hex(self.draw))
    }
}

struct Mix {
    h: u32,
}

impl Mix {
    fn int(&mut self, v: u32) {
        let b = v.to_le_bytes();
        for i in 0..4 {
            self.h = (self.h ^ (b[i] as u32)).wrapping_mul(16777619);
        }
    }
    fn real(&mut self, v: f32) {
        self.int(v.to_bits());
    }
    fn point(&mut self, p: Vec3) {
        self.real(p.x);
        self.real(p.y);
        self.real(p.z);
    }
    fn text(&mut self, s: &str) {
        self.int(s.len() as u32);
        for b in s.bytes() {
            self.h = (self.h ^ (b as u32)).wrapping_mul(16777619);
        }
    }
}

// The program's pictures and meshes, which are only ever added to: a hash of each kind, and how many are in it.
pub(crate) struct Made {
    images: (u32, usize),
    meshes: (u32, usize),
}

impl Made {
    pub fn new() -> Made {
        Made { images: (2166136261, 0), meshes: (2166136261, 0) }
    }

    pub fn add(&mut self, assets: &Assets) {
        let mut m = Mix { h: self.images.0 };
        for i in self.images.1..assets.images.len() {
            let p = &assets.images[i];
            m.int(p.width as u32);
            m.int(p.height as u32);
            for b in p.rgba.iter() {
                m.h = (m.h ^ (*b as u32)).wrapping_mul(16777619);
            }
        }
        self.images = (m.h, assets.images.len());
        let mut m = Mix { h: self.meshes.0 };
        for i in self.meshes.1..assets.meshes.len() {
            m.int(assets.meshes[i].len() as u32);
            for p in assets.meshes[i].iter() {
                m.point(*p);
            }
            for p in assets.uvs[i].iter() {
                m.real(p.x);
                m.real(p.y);
            }
        }
        self.meshes = (m.h, assets.meshes.len());
    }
}

pub(crate) fn held(report: &Report, random: u32, list: &DrawList, made: &Made) -> Held {
    let mut m = Mix { h: 2166136261 };
    for (name, value) in report.values().iter() {
        m.text(name);
        match value {
            Value::Int(v) => m.int(*v as u32),
            Value::Float(v) => m.real(*v),
            Value::Bool(v) => m.int(if *v { 1 } else { 0 }),
            Value::Text(v) => m.text(v),
        }
    }
    let state = m.h;
    let mut m = Mix { h: 2166136261 };
    m.int(list.clear.r as u32 | (list.clear.g as u32) << 8 | (list.clear.b as u32) << 16);
    let mut points = vec![list.eye, list.target];
    for i in 0..list.cmds.len() {
        let c = &list.cmds[i];
        m.text(c.kind.word());
        m.text(&c.name);
        m.text(&c.text);
        m.int(c.color.r as u32 | (c.color.g as u32) << 8 | (c.color.b as u32) << 16);
        for p in c.p.iter().chain(c.src.iter()) {
            m.int(*p as u32);
        }
        m.int(c.n as u32);
        m.int(c.image as u32);
        m.int((if c.flip[0] { 1 } else { 0 }) + (if c.flip[1] { 2 } else { 0 }));
        m.real(c.angle);
        points.push(c.pos);
        points.push(c.size);
        points.push(c.turn);
    }
    for p in points.iter() {
        m.point(*p);
    }
    m.int(made.images.0);
    m.int(made.meshes.0);
    Held { state: state, random: random, draw: m.h }
}

