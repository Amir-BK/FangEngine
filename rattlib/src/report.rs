// The text a run prints: one fact a line, `word key=value ...`. Also what it keeps count of: warnings, checks and state values.

use std::collections::HashMap;
use std::io::Write;

use crate::script::Op;

#[derive(Clone, Copy, PartialEq)]
pub enum Sink {
    Stdout,
    Stderr, // the no-argument mode, where stdout carries frames
    Captured,
}

pub enum Value {
    Int(i32),
    Float(f32),
    Bool(bool),
    Text(String),
}

impl Value {
    fn kind(&self) -> &'static str {
        match self {
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Bool(_) => "bool",
            Value::Text(_) => "string",
        }
    }
    pub fn show(&self) -> String {
        match self {
            Value::Int(v) => format!("{}", v),
            Value::Float(v) => fixed(*v, 3),
            Value::Bool(v) => format!("{}", v),
            Value::Text(v) => quoted(v),
        }
    }
}

// A number with `digits` decimals; a value that rounds to zero is printed without a minus sign.
pub fn fixed(v: f32, digits: usize) -> String {
    let s = format!("{:.*}", digits, v);
    if s.starts_with('-') && !s.bytes().any(|b| b >= b'1' && b <= b'9') && !s.contains('i') {
        return s[1..].to_string();
    }
    s
}

// In quotes, on one line.
pub fn quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        if ch == '"' {
            out.push_str("\\\"");
        } else if ch == '\n' {
            out.push_str("\\n");
        } else if ch == '\\' {
            out.push_str("\\\\");
        } else {
            out.push(ch);
        }
    }
    out.push('"');
    out
}

pub const WARN_BEHIND: &str = "behind the camera";
pub const WARN_OUTSIDE: &str = "outside the screen";
pub const WARN_TINY: &str = "smaller than a pixel";
pub const WARN_HIDDEN: &str = "hidden";
pub const WARN_NAN: &str = "not a number";
pub const WARN_TEXT: &str = "text past the edge";
pub const WARN_CLEAR: &str = "drawn before clear";
pub const WARN_TWICE: &str = "name used twice";
pub const WARN_TYPE: &str = "state changed type";
pub const WARN_NOTHING: &str = "nothing drawn";
pub const WARN_GLYPH: &str = "missing character";
pub const WARN_ARGUMENT: &str = "bad argument";
pub const WARN_LOUD: &str = "too loud";
pub const WARN_SILENT: &str = "silent";
pub const WARN_EVERY: &str = "started every frame";
pub const WARN_CLEAR_PICTURE: &str = "only clear pixels";

struct Warning {
    kind: &'static str,
    name: String,
    frames: u32, // how many frames it happened in
    first: u32,
    last: u32,
}

// A name that was drawn and not visible. A thing that leaves the view is ordinary play; one that was never visible in the whole run is
// a mistake, so these are held back until the run is over and dropped as soon as the name shows a pixel.
struct Unseen {
    kind: &'static str,
    name: String,
    detail: String, // of the first frame
    first: u32,
    frames: u32,
}

struct Check {
    what: String,
    fails: u32,
    first: u32,
    last: u32,
}

pub struct Fail {
    pub frame: u32,
    pub key: String,  // what failed, the same in every run: check="..." or expect="..."
    pub line: String, // as it was printed
}

const FAILS_KEPT: usize = 40;

pub struct Report {
    pub sink: Sink,
    pub output: String, // Sink::Captured
    warnings: Vec<Warning>,
    visible: HashMap<String, u32>, // every name that has shown a pixel, and the first frame it did (never listed, so its order is of no matter)
    unseen: Vec<Unseen>,
    checks: Vec<Check>,
    state: Vec<(String, Value)>,
    pub fails: Vec<Fail>, // the first ones, for a report
    pub expects: u32,
    pub expects_failed: u32,
    pub other_failures: u32, // the run itself: a shot that could not be written, a loop left early
}

impl Report {
    pub fn new(sink: Sink) -> Report {
        Report { sink: sink, output: String::new(), warnings: Vec::new(), visible: HashMap::new(), unseen: Vec::new(), checks: Vec::new(), state: Vec::new(), fails: Vec::new(), expects: 0, expects_failed: 0, other_failures: 0 }
    }

    pub fn line(&mut self, s: &str) {
        match self.sink {
            Sink::Captured => {
                self.output.push_str(s);
                self.output.push('\n');
            }
            Sink::Stdout => {
                let mut out = std::io::stdout();
                let mut text = s.to_string();
                text.push('\n');
                // a closed pipe (`prog | head`) is not an error of the program
                let _ = out.write_all(text.as_bytes());
                let _ = out.flush();
            }
            Sink::Stderr => eprintln!("{}", s),
        }
    }

    pub fn fail(&mut self, frame: u32, key: &str, line: &str) {
        self.line(line);
        if self.fails.len() < FAILS_KEPT {
            self.fails.push(Fail { frame: frame, key: key.to_string(), line: line.to_string() });
        }
    }

    // What `f` prints, instead of printing it.
    pub fn aside<F: FnOnce(&mut Report)>(&mut self, f: F) -> String {
        let (sink, kept) = (self.sink, std::mem::take(&mut self.output));
        self.sink = Sink::Captured;
        f(self);
        self.sink = sink;
        std::mem::replace(&mut self.output, kept)
    }

    pub fn values(&self) -> &[(String, Value)] {
        &self.state
    }

    // Printed the first time a (kind, name) pair happens; after that only counted.
    pub fn warn(&mut self, frame: u32, kind: &'static str, name: &str, detail: &str) {
        let name = if name.is_empty() { "-" } else { name };
        for i in 0..self.warnings.len() {
            if self.warnings[i].kind == kind && self.warnings[i].name == name {
                if self.warnings[i].last != frame {
                    self.warnings[i].frames += 1;
                    self.warnings[i].last = frame;
                }
                return;
            }
        }
        self.warnings.push(Warning { kind: kind, name: name.to_string(), frames: 1, first: frame, last: frame });
        let line = if kind == WARN_NOTHING { format!("warn frame={} {}: {}", frame, kind, detail) } else { format!("warn frame={} name={} {}: {}", frame, name, kind, detail) };
        self.line(&line);
    }

    // The call `name` shows at least one pixel in this frame.
    pub fn was_visible(&mut self, frame: u32, name: &str) {
        if self.visible.contains_key(name) {
            return;
        }
        self.visible.insert(name.to_string(), frame);
        for i in 0..self.unseen.len() {
            if self.unseen[i].name == name {
                self.unseen.remove(i);
                return;
            }
        }
    }

    pub fn has_been_visible(&self, name: &str) -> bool {
        self.visible.contains_key(name)
    }

    // It was drawn in this frame and shows nothing, for the reason `kind`; a warning if that stays so until the end of the run.
    pub fn not_visible(&mut self, frame: u32, kind: &'static str, name: &str, detail: &str) {
        for i in 0..self.unseen.len() {
            if self.unseen[i].name == name {
                self.unseen[i].frames += 1;
                return;
            }
        }
        self.unseen.push(Unseen { kind: kind, name: name.to_string(), detail: detail.to_string(), first: frame, frames: 1 });
    }

    // The end of the run: what was never visible is a warning now.
    pub fn settle(&mut self) {
        let unseen = std::mem::take(&mut self.unseen);
        for u in unseen.iter() {
            let detail = format!("{} (never visible, drawn in {} frame{})", u.detail, u.frames, if u.frames == 1 { "" } else { "s" });
            self.warn(u.first, u.kind, &u.name, &detail);
        }
    }

    pub fn warning_count(&self) -> usize {
        self.warnings.len()
    }

    pub fn check(&mut self, frame: u32, ok: bool, what: &str) {
        let mut at = self.checks.len();
        for i in 0..self.checks.len() {
            if self.checks[i].what == what {
                at = i;
            }
        }
        if at == self.checks.len() {
            self.checks.push(Check { what: what.to_string(), fails: 0, first: 0, last: 0 });
        }
        if ok {
            return;
        }
        if self.checks[at].fails == 0 {
            self.checks[at].first = frame;
            let key = format!("check={}", quoted(what));
            let line = format!("fail frame={} {}", frame, key);
            self.fail(frame, &key, &line);
        }
        if self.checks[at].last != frame {
            self.checks[at].fails += 1;
            self.checks[at].last = frame;
        }
    }

    pub fn checks(&self) -> usize {
        self.checks.len()
    }

    pub fn failed(&self) -> u32 {
        let mut n = self.expects_failed + self.other_failures;
        for i in 0..self.checks.len() {
            if self.checks[i].fails > 0 {
                n += 1;
            }
        }
        n
    }

    // How often the warnings and failed checks that were printed once came back.
    pub fn repeats(&mut self) {
        let mut lines: Vec<String> = Vec::new();
        for w in self.warnings.iter() {
            if w.frames > 1 {
                let name = if w.kind == WARN_NOTHING { String::new() } else { format!("name={} ", w.name) };
                lines.push(format!("warn {}{}: in {} frames, first {}, last {}", name, w.kind, w.frames, w.first, w.last));
            }
        }
        for c in self.checks.iter() {
            if c.fails > 1 {
                lines.push(format!("fail check={}: in {} frames, first {}, last {}", quoted(&c.what), c.fails, c.first, c.last));
            }
        }
        for i in 0..lines.len() {
            self.line(&lines[i]);
        }
    }

    pub fn set(&mut self, frame: u32, name: &str, value: Value) {
        if let Value::Float(v) = value {
            if !(v - v == 0.0) {
                self.warn(frame, WARN_NAN, name, &format!("state value {} is {}; look for a division by zero", name, fixed(v, 3)));
            }
        }
        for i in 0..self.state.len() {
            if self.state[i].0 == name {
                if self.state[i].1.kind() != value.kind() {
                    let detail = format!("it was {} and is now {}; use one state_ function for one name", self.state[i].1.kind(), value.kind());
                    self.warn(frame, WARN_TYPE, name, &detail);
                }
                self.state[i].1 = value;
                return;
            }
        }
        self.state.push((name.to_string(), value));
    }

    pub fn state_line(&self, frame: u32) -> String {
        let mut s = format!("state frame={}", frame);
        for i in 0..self.state.len() {
            s.push(' ');
            s.push_str(&self.state[i].0);
            s.push('=');
            s.push_str(&self.state[i].1.show());
        }
        s
    }

    pub fn state_names(&self) -> String {
        let mut s = String::new();
        for i in 0..self.state.len() {
            if i > 0 {
                s.push(' ');
            }
            s.push_str(&self.state[i].0);
        }
        s
    }

    // `expect NAME OP VALUE` against the state. Numbers compared with == and != are compared as `print` shows them.
    pub fn expect(&mut self, frame: u32, line: u32, name: &str, op: Op, value: &str, text: &str) {
        self.expects += 1;
        let mut found: Option<usize> = None;
        for i in 0..self.state.len() {
            if self.state[i].0 == name {
                found = Some(i);
            }
        }
        let (ok, got) = match found {
            None => {
                let known = if self.state.is_empty() { "none (call app.state_i and its kin)".to_string() } else { self.state_names() };
                (false, format!("nothing: there is no state value {}; the program's state values are: {}", name, known))
            }
            Some(i) => {
                let got = format!("{}={}", name, self.state[i].1.show());
                match compare(&self.state[i].1, op, value) {
                    Ok(ok) => (ok, got),
                    Err(e) => (false, format!("{}: {}", got, e)),
                }
            }
        };
        if !ok {
            self.expects_failed += 1;
            let out = format!("fail frame={} line={} expect=\"{}\" got {}", frame, line, text, got);
            self.fail(frame, &format!("expect=\"{}\"", text), &out);
        }
    }

    // There is a state value of this name.
    pub fn has(&self, name: &str) -> bool {
        for i in 0..self.state.len() {
            if self.state[i].0 == name {
                return true;
            }
        }
        false
    }

    // As expect, for a value the library keeps itself (sound.NAME, playing.NAME), or why it has none.
    pub fn expect_value(&mut self, frame: u32, line: u32, op: Op, value: &str, text: &str, name: &str, have: Result<Value, String>) {
        self.expects += 1;
        let (ok, got) = match have {
            Err(e) => (false, format!("nothing: {}", e)),
            Ok(v) => {
                let got = format!("{}={}", name, v.show());
                match compare(&v, op, value) {
                    Ok(ok) => (ok, got),
                    Err(e) => (false, format!("{}: {}", got, e)),
                }
            }
        };
        if !ok {
            self.expects_failed += 1;
            let out = format!("fail frame={} line={} expect=\"{}\" got {}", frame, line, text, got);
            self.fail(frame, &format!("expect=\"{}\"", text), &out);
        }
    }
}

fn ordered(a: f64, op: Op, b: f64) -> bool {
    match op {
        Op::Eq => a == b,
        Op::Ne => a != b,
        Op::Lt => a < b,
        Op::Le => a <= b,
        Op::Gt => a > b,
        Op::Ge => a >= b,
    }
}

fn compare(have: &Value, op: Op, want: &str) -> Result<bool, String> {
    let number = |w: &str| match w.parse::<f64>() {
        Ok(v) => Ok(v),
        Err(_) => Err(format!("\"{}\" is not a number", w)),
    };
    match have {
        Value::Int(v) => Ok(ordered(*v as f64, op, number(want)?)),
        Value::Float(v) => {
            let w = number(want)?;
            if op == Op::Eq || op == Op::Ne {
                // equal when `print` would show the same three decimals
                let same = fixed(*v, 3) == fixed(w as f32, 3);
                Ok(if op == Op::Eq { same } else { !same })
            } else {
                Ok(ordered(*v as f64, op, w))
            }
        }
        Value::Bool(v) => {
            if (want != "true" && want != "false") || (op != Op::Eq && op != Op::Ne) {
                return Err("a bool is compared with == or != and true or false".to_string());
            }
            let same = *v == (want == "true");
            Ok(if op == Op::Eq { same } else { !same })
        }
        Value::Text(v) => {
            if op != Op::Eq && op != Op::Ne {
                return Err("a string is compared with == or !=".to_string());
            }
            let same = v == want;
            Ok(if op == Op::Eq { same } else { !same })
        }
    }
}
