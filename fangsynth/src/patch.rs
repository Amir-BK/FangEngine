// The patch and preset files: read, checked, and turned into a flat list of operations (Op) that a Voice runs top to bottom.
//
//   patch NAME            about TEXT            # a comment
//   in   NAME DEFAULT [UNIT] LOW..HIGH [smooth N ms] [TEXT]     what the game drives
//   knob NAME DEFAULT [UNIT] LOW..HIGH [TEXT]                   what a person turns
//   pick NAME DEFAULT ONE|TWO|THREE [TEXT]                      a knob with words for values: 0, 1, 2
//   once SECONDS                                                it is played once and over after so long (a shot, a step), not held
//   NAME = BLOCK key=VALUE key=VALUE ...                        a step made by a block (blocks() below); no blanks inside a VALUE
//   NAME = VALUE                                                or by arithmetic: + - * / ( ) min max clamp pow
//   out  = ...                                                  the last step is what is heard
//
// A value is either sound (a new number every sample) or a control (inputs, knobs, numbers, drift, clock, chance, and arithmetic on them: worked out
// once in BLOCK samples and drawn as a straight line between). A line uses only names from lines above it, so there are no circles.

#[derive(Clone, Copy, PartialEq)]
pub enum Fun {
    Add,
    Sub,
    Mul,
    Div, // by nothing is 0
    Min,
    Max,
    Pow, // of nothing or less is 0
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Sine,
    Saw,
    Pulse,
    Noise,
    Drift,
    Lowpass,
    Highpass,
    Bandpass,
    Tube,
    Drive,
    Limiter,
    Grains,
    Engine,
    Envelope,
    Clock,
    Chance,
}

impl Kind {
    // Does it give a control, not sound?
    pub fn slow(self) -> bool {
        self == Kind::Drift || self == Kind::Clock || self == Kind::Chance
    }
}

pub const MAX_CONTROLS: usize = 10;

pub struct Block {
    pub name: &'static str,
    pub kind: Kind,
    pub listens: bool, // has in=, a sound
    pub seeded: bool,  // has seed=, a whole number
    pub controls: Vec<(&'static str, Option<f32>)>, // a name and what it is when left out (None: it has to be there)
    pub about: &'static str,
}

// Every block there is.
pub fn blocks() -> Vec<Block> {
    let filter = vec![("hz", None), ("q", Some(0.707))];
    vec![
        Block { name: "sine", kind: Kind::Sine, listens: false, seeded: false, controls: vec![("hz", None)], about: "a sine, -1 to 1" },
        Block { name: "saw", kind: Kind::Saw, listens: false, seeded: false, controls: vec![("hz", None)], about: "a saw, -1 to 1" },
        Block { name: "pulse", kind: Kind::Pulse, listens: false, seeded: false, controls: vec![("hz", None), ("width", Some(0.5))], about: "1 for the share `width` of a wave, else -1" },
        Block { name: "noise", kind: Kind::Noise, listens: false, seeded: true, controls: Vec::new(), about: "white noise, -1 to 1" },
        Block { name: "drift", kind: Kind::Drift, listens: false, seeded: true, controls: vec![("seconds", None)], about: "a control that wanders slowly, mostly inside -1 to 1" },
        Block { name: "lowpass", kind: Kind::Lowpass, listens: true, seeded: false, controls: filter.clone(), about: "lets through what is below hz; a q above 1 rings" },
        Block { name: "highpass", kind: Kind::Highpass, listens: true, seeded: false, controls: filter.clone(), about: "lets through what is above hz" },
        Block { name: "bandpass", kind: Kind::Bandpass, listens: true, seeded: false, controls: filter.clone(), about: "lets through what is near hz; narrower with a higher q" },
        Block { name: "tube", kind: Kind::Tube, listens: true, seeded: false, controls: vec![("length", None), ("reflect", None), ("damp", Some(4000.0)), ("speed", Some(450.0))], about: "a pipe open at the far end: length in metres, reflect 0 to 0.95, damp Hz lost at the open end, speed of sound in the hot gas" },
        Block { name: "drive", kind: Kind::Drive, listens: true, seeded: false, controls: vec![("amount", None)], about: "bends loud sound over (tanh), quiet sound stays as it is" },
        Block { name: "limiter", kind: Kind::Limiter, listens: true, seeded: false, controls: vec![("at", Some(0.5))], about: "turns down what is louder than `at`" },
        Block { name: "grains", kind: Kind::Grains, listens: false, seeded: true, controls: vec![("rate", None), ("hz", None), ("spread", Some(0.0)), ("length", None), ("thump", Some(0.0))], about: "short bursts of dull noise at random, `rate` a second; thump adds a falling thud" },
        Block { name: "envelope", kind: Kind::Envelope, listens: false, seeded: false, controls: vec![("at", Some(0.0)), ("attack", Some(0.0)), ("hold", Some(0.0)), ("decay", None)], about: "one rise and fall, 0 to 1 and back, `at` seconds after the voice began: up in attack, there for hold, and all but gone (a thousandth) after decay seconds more" },
        Block { name: "clock", kind: Kind::Clock, listens: false, seeded: false, controls: Vec::new(), about: "a control: the seconds since the voice began" },
        Block { name: "chance", kind: Kind::Chance, listens: false, seeded: true, controls: vec![("low", None), ("high", None)], about: "a control: a number between low and high, drawn once for each voice, so that no two sound the same" },
        Block {
            name: "engine",
            kind: Kind::Engine,
            listens: false,
            seeded: true,
            controls: vec![
                ("rpm", None),
                ("load", None),
                ("cylinders", None),
                ("layout", Some(0.0)), // 0 inline, 1 v8 (or any V: every other cylinder on the other side), 2 vtwin, 3 radial
                ("bank", Some(0.0)),   // 1 or 2: only the cylinders on that side; 0: all
                ("uneven", Some(0.0)), // 0 to 1: how much one firing differs from the next
                ("spread", Some(0.0)), // metres by which the pipes from the cylinders differ in length
                ("at", Some(0.0)),     // a share of the cycle by which everything is later (0.5: the intake)
                ("pop", Some(0.0)),    // 0 to 1: how many of the firings bang
                ("sharp", Some(0.5)),  // 0 to 1: how hard the front of a pulse is
            ],
            about: "the pressure pulses of a four-stroke engine, one for each cylinder in two turns of the crank",
        },
    ]
}

// A control or a sound, by its number.
#[derive(Clone, Copy, PartialEq)]
pub enum Value {
    Control(usize),
    Sound(usize),
}

#[derive(Clone, Copy)]
pub enum Op {
    Number { to: usize, value: f32 },
    Input { to: usize, which: usize },
    Knob { to: usize, which: usize },
    Control { to: usize, fun: Fun, a: usize, b: usize },
    Line { to: usize, from: usize }, // a control as sound
    Sound { to: usize, fun: Fun, a: usize, b: usize },
    Block { to: usize, kind: Kind, state: usize, listen: usize, controls: [usize; MAX_CONTROLS], count: usize },
}

// An input or a knob.
pub struct Port {
    pub name: String,
    pub unit: String,
    pub about: String,
    pub start: f32,
    pub low: f32,
    pub high: f32,
    pub smooth: f32, // seconds
    pub words: Vec<String>, // of a pick
}

pub struct Step {
    pub name: String,
    pub value: Value,
    line: usize,
    used: bool,
}

pub struct Patch {
    pub name: String,
    pub about: String,
    pub inputs: Vec<Port>,
    pub knobs: Vec<Port>,
    pub steps: Vec<Step>, // the named ones, inputs and knobs too
    pub ops: Vec<Op>,
    pub controls: usize,
    pub sounds: usize,
    pub seeds: Vec<u32>, // one for each block
    pub once: f32,       // seconds after which it is over; 0: it is held as long as it is wanted
    pub out: usize,
    pub sent: Option<usize>, // what the place round it hears of it (land.rs), when that is another step: a line `sent = ...`
    pub warnings: Vec<String>,
}

pub struct Setting {
    pub knob: usize,
    pub value: f32,
    pub keep: bool, // a person set it: nobody else changes it
}

pub struct Preset {
    pub name: String,
    pub label: String,
    pub settings: Vec<Setting>,
}

fn is_name(w: &str) -> bool {
    let b = w.as_bytes();
    if b.is_empty() || !(b[0].is_ascii_alphabetic() || b[0] == b'_') {
        return false;
    }
    for i in 0..b.len() {
        if !(b[i].is_ascii_alphanumeric() || b[i] == b'_') {
            return false;
        }
    }
    true
}

fn number(w: &str) -> Option<f32> {
    match w.parse::<f32>() {
        Ok(v) if v.is_finite() => Some(v),
        _ => None,
    }
}

fn join(words: &[&str]) -> String {
    let mut s = String::new();
    for i in 0..words.len() {
        if i > 0 {
            s.push(' ');
        }
        s.push_str(words[i]);
    }
    s
}

// ---------------------------------------------------------------- the arithmetic of a line

#[derive(Clone, PartialEq)]
enum Token {
    Number(f32),
    Name(String),
    Sign(u8),
    End,
}

fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let b = text.as_bytes();
    let mut out: Vec<Token> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b' ' || c == b'\t' {
            i += 1;
        } else if c.is_ascii_digit() || c == b'.' {
            let start = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                i += 1;
            }
            match number(&text[start..i]) {
                Some(v) => out.push(Token::Number(v)),
                None => return Err(format!("\"{}\" is not a number", &text[start..i])),
            }
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            out.push(Token::Name(text[start..i].to_string()));
        } else if c == b'+' || c == b'-' || c == b'*' || c == b'/' || c == b'(' || c == b')' || c == b',' {
            out.push(Token::Sign(c));
            i += 1;
        } else {
            return Err(format!("\"{}\" was not understood: a value is made of names, numbers, + - * / ( ) and min max clamp pow", text));
        }
    }
    out.push(Token::End);
    Ok(out)
}

struct Reader {
    tokens: Vec<Token>,
    at: usize,
}

impl Reader {
    fn sign(&self) -> u8 {
        match self.tokens[self.at] {
            Token::Sign(c) => c,
            _ => 0,
        }
    }

    fn eat(&mut self, c: u8, whole: &str) -> Result<(), String> {
        if self.sign() != c {
            return Err(format!("\"{}\": expected \"{}\"", whole, c as char));
        }
        self.at += 1;
        Ok(())
    }
}

impl Patch {
    fn new() -> Patch {
        Patch { name: String::new(), about: String::new(), inputs: Vec::new(), knobs: Vec::new(), steps: Vec::new(), ops: Vec::new(), controls: 0, sounds: 0, seeds: Vec::new(), once: 0.0, out: 0, sent: None, warnings: Vec::new() }
    }

    fn control(&mut self) -> usize {
        self.controls += 1;
        self.controls - 1
    }

    fn sound(&mut self) -> usize {
        self.sounds += 1;
        self.sounds - 1
    }

    fn number(&mut self, value: f32) -> Value {
        let to = self.control();
        self.ops.push(Op::Number { to: to, value: value });
        Value::Control(to)
    }

    fn as_sound(&mut self, v: Value) -> usize {
        match v {
            Value::Sound(s) => s,
            Value::Control(c) => {
                let to = self.sound();
                self.ops.push(Op::Line { to: to, from: c });
                to
            }
        }
    }

    fn apply(&mut self, fun: Fun, a: Value, b: Value) -> Value {
        if let (Value::Control(x), Value::Control(y)) = (a, b) {
            let to = self.control();
            self.ops.push(Op::Control { to: to, fun: fun, a: x, b: y });
            return Value::Control(to);
        }
        let x = self.as_sound(a);
        let y = self.as_sound(b);
        let to = self.sound();
        self.ops.push(Op::Sound { to: to, fun: fun, a: x, b: y });
        Value::Sound(to)
    }

    fn names(&self) -> String {
        let mut s = String::new();
        for i in 0..self.steps.len() {
            if i > 0 {
                s.push(' ');
            }
            s.push_str(&self.steps[i].name);
        }
        s
    }

    fn find(&mut self, name: &str) -> Result<Value, String> {
        for i in 0..self.steps.len() {
            if self.steps[i].name == name {
                self.steps[i].used = true;
                return Ok(self.steps[i].value);
            }
        }
        Err(format!("\"{}\" is not on a line above; there is: {}", name, self.names()))
    }

    fn sum(&mut self, r: &mut Reader, whole: &str) -> Result<Value, String> {
        let mut v = self.product(r, whole)?;
        loop {
            let fun = match r.sign() {
                b'+' => Fun::Add,
                b'-' => Fun::Sub,
                _ => return Ok(v),
            };
            r.at += 1;
            let w = self.product(r, whole)?;
            v = self.apply(fun, v, w);
        }
    }

    fn product(&mut self, r: &mut Reader, whole: &str) -> Result<Value, String> {
        let mut v = self.factor(r, whole)?;
        loop {
            let fun = match r.sign() {
                b'*' => Fun::Mul,
                b'/' => Fun::Div,
                _ => return Ok(v),
            };
            r.at += 1;
            let w = self.factor(r, whole)?;
            v = self.apply(fun, v, w);
        }
    }

    fn factor(&mut self, r: &mut Reader, whole: &str) -> Result<Value, String> {
        let t = r.tokens[r.at].clone();
        match t {
            Token::Number(v) => {
                r.at += 1;
                Ok(self.number(v))
            }
            Token::Name(name) => {
                r.at += 1;
                if r.sign() != b'(' {
                    return self.find(&name);
                }
                r.at += 1;
                let mut parts: Vec<Value> = Vec::new();
                loop {
                    parts.push(self.sum(r, whole)?);
                    if r.sign() != b',' {
                        break;
                    }
                    r.at += 1;
                }
                r.eat(b')', whole)?;
                if name == "clamp" && parts.len() == 3 {
                    let v = self.apply(Fun::Max, parts[0], parts[1]);
                    return Ok(self.apply(Fun::Min, v, parts[2]));
                }
                let fun = match name.as_str() {
                    "min" => Fun::Min,
                    "max" => Fun::Max,
                    "pow" => Fun::Pow,
                    _ => return Err(format!("\"{}(...)\" is not known: there are min(a,b) max(a,b) pow(a,b) clamp(a,low,high)", name)),
                };
                if parts.len() != 2 {
                    return Err(format!("{} takes two values, not {}", name, parts.len()));
                }
                Ok(self.apply(fun, parts[0], parts[1]))
            }
            Token::Sign(b'-') => {
                r.at += 1;
                let zero = self.number(0.0);
                let v = self.factor(r, whole)?;
                Ok(self.apply(Fun::Sub, zero, v))
            }
            Token::Sign(b'(') => {
                r.at += 1;
                let v = self.sum(r, whole)?;
                r.eat(b')', whole)?;
                Ok(v)
            }
            _ => Err(format!("\"{}\": a name or a number is missing", whole)),
        }
    }

    fn value(&mut self, text: &str) -> Result<Value, String> {
        let mut r = Reader { tokens: tokens(text)?, at: 0 };
        let v = self.sum(&mut r, text)?;
        if r.tokens[r.at] != Token::End {
            return Err(format!("\"{}\": a sign is missing between two values, or a \")\" is too many", text));
        }
        Ok(v)
    }

    // ---------------------------------------------------------------- lines

    fn block(&mut self, b: &Block, words: &[&str]) -> Result<Value, String> {
        let mut listen: Option<usize> = None;
        let mut seed: u32 = 1;
        let mut controls = [0usize; MAX_CONTROLS];
        let mut given = [false; MAX_CONTROLS];
        for w in words {
            let eq = match w.find('=') {
                Some(e) => e,
                None => return Err(format!("\"{}\": {} takes key=value words with no blanks inside a value", w, b.name)),
            };
            let key = &w[..eq];
            let text = &w[eq + 1..];
            if key == "in" && b.listens {
                let v = self.value(text)?;
                listen = Some(self.as_sound(v));
                continue;
            }
            if key == "seed" && b.seeded {
                seed = match text.parse::<u32>() {
                    Ok(n) => n,
                    Err(_) => return Err(format!("seed={}: a seed is a whole number", text)),
                };
                continue;
            }
            let mut which = b.controls.len();
            for i in 0..b.controls.len() {
                if b.controls[i].0 == key {
                    which = i;
                }
            }
            if which == b.controls.len() {
                return Err(format!("{} has no \"{}\"; it takes {}", b.name, key, takes(b)));
            }
            match self.value(text)? {
                Value::Control(c) => controls[which] = c,
                Value::Sound(_) => return Err(format!("{}={}: this is sound, and {} takes a control (inputs, knobs, numbers, drift, clock, chance)", key, text, key)),
            }
            given[which] = true;
        }
        for i in 0..b.controls.len() {
            if !given[i] {
                match b.controls[i].1 {
                    Some(v) => {
                        if let Value::Control(c) = self.number(v) {
                            controls[i] = c;
                        }
                    }
                    None => return Err(format!("{} needs {}=; it takes {}", b.name, b.controls[i].0, takes(b))),
                }
            }
        }
        if b.listens && listen.is_none() {
            return Err(format!("{} needs in=, the sound it works on", b.name));
        }
        let state = self.seeds.len();
        self.seeds.push(seed);
        let slow = b.kind.slow();
        let to = if slow { self.control() } else { self.sound() };
        self.ops.push(Op::Block { to: to, kind: b.kind, state: state, listen: listen.unwrap_or(0), controls: controls, count: b.controls.len() });
        Ok(if slow { Value::Control(to) } else { Value::Sound(to) })
    }

    fn free(&self, name: &str) -> Result<(), String> {
        if !is_name(name) {
            return Err(format!("\"{}\" is not a name: letters, digits and _, not beginning with a digit", name));
        }
        for s in &self.steps {
            if s.name == name {
                return Err(format!("\"{}\" is there already, from line {}", name, s.line));
            }
        }
        Ok(())
    }

    fn port(&mut self, words: &[&str], line: usize) -> Result<(), String> {
        let shape = match words[0] {
            "in" => "in NAME DEFAULT [UNIT] LOW..HIGH [smooth N ms] [TEXT]",
            "knob" => "knob NAME DEFAULT [UNIT] LOW..HIGH [TEXT]",
            _ => "pick NAME DEFAULT ONE|TWO|THREE [TEXT]",
        };
        if words.len() < 4 {
            return Err(format!("expected: {}", shape));
        }
        self.free(words[1])?;
        let mut port = Port { name: words[1].to_string(), unit: String::new(), about: String::new(), start: 0.0, low: 0.0, high: 0.0, smooth: 0.0, words: Vec::new() };
        let mut next = 4;
        if words[0] == "pick" {
            for w in words[3].split('|') {
                port.words.push(w.to_string());
            }
            port.high = (port.words.len() - 1) as f32;
            port.start = port.read(words[2])?;
        } else {
            let mut range = words[3];
            if !range.contains("..") {
                port.unit = range.to_string();
                if words.len() < 5 {
                    return Err(format!("the range LOW..HIGH is missing; expected: {}", shape));
                }
                range = words[4];
                next = 5;
            }
            let dots = match range.find("..") {
                Some(d) => d,
                None => return Err(format!("\"{}\" is not a range LOW..HIGH; expected: {}", range, shape)),
            };
            match (number(&range[..dots]), number(&range[dots + 2..])) {
                (Some(lo), Some(hi)) if lo < hi => {
                    port.low = lo;
                    port.high = hi;
                }
                _ => return Err(format!("\"{}\" is not a range LOW..HIGH of two numbers, the lower first", range)),
            }
            port.start = port.read(words[2])?;
        }
        if words[0] == "in" && next + 2 < words.len() && words[next] == "smooth" && words[next + 2] == "ms" {
            port.smooth = match number(words[next + 1]) {
                Some(ms) if ms >= 0.0 && ms <= 5000.0 => ms / 1000.0,
                _ => return Err(format!("smooth {} ms: a number from 0 to 5000", words[next + 1])),
            };
            next += 3;
        }
        port.about = join(&words[next.min(words.len())..]);
        let to = self.control();
        let name = port.name.clone();
        if words[0] == "in" {
            self.ops.push(Op::Input { to: to, which: self.inputs.len() });
            self.inputs.push(port);
        } else {
            self.ops.push(Op::Knob { to: to, which: self.knobs.len() });
            self.knobs.push(port);
        }
        self.steps.push(Step { name: name, value: Value::Control(to), line: line, used: false });
        Ok(())
    }

    fn line(&mut self, text: &str, line: usize) -> Result<(), String> {
        let words: Vec<&str> = text.split_whitespace().collect();
        if words.is_empty() {
            return Ok(());
        }
        if words.len() > 1 && words[1] == "=" {
            self.free(words[0])?;
            let all = blocks();
            let mut value: Option<Value> = None;
            if words.len() > 2 {
                for b in &all {
                    if b.name == words[2] {
                        value = Some(self.block(b, &words[3..])?);
                    }
                }
                if value.is_none() && words.len() > 3 && words[3].contains('=') {
                    let mut s = String::new();
                    for b in &all {
                        s.push(' ');
                        s.push_str(b.name);
                    }
                    return Err(format!("there is no block \"{}\"; there are:{}", words[2], s));
                }
            }
            let v = match value {
                Some(v) => v,
                None => self.value(&join(&words[2..]))?,
            };
            self.steps.push(Step { name: words[0].to_string(), value: v, line: line, used: words[0] == "out" || words[0] == "sent" });
            return Ok(());
        }
        match words[0] {
            "patch" if words.len() == 2 => self.name = words[1].to_string(),
            "about" => {
                if !self.about.is_empty() {
                    self.about.push(' ');
                }
                self.about.push_str(&join(&words[1..]));
            }
            "once" => {
                self.once = match number(words[words.len() - 1]) {
                    Some(s) if words.len() == 2 && s > 0.0 && s <= 30.0 => s,
                    _ => return Err("expected: once SECONDS, more than 0 and at most 30".to_string()),
                }
            }
            "in" | "knob" | "pick" => self.port(&words, line)?,
            _ => return Err(format!("\"{}\" was not understood; a line begins with patch, about, once, in, knob or pick, or is NAME = ...", text.trim())),
        }
        Ok(())
    }

    pub fn input(&self, name: &str) -> Option<usize> {
        for i in 0..self.inputs.len() {
            if self.inputs[i].name == name {
                return Some(i);
            }
        }
        None
    }

    pub fn knob(&self, name: &str) -> Option<usize> {
        for i in 0..self.knobs.len() {
            if self.knobs[i].name == name {
                return Some(i);
            }
        }
        None
    }

    // The sound step of that name, to listen to it alone.
    pub fn listen(&self, name: &str) -> Result<usize, String> {
        let mut s = String::new();
        for i in 0..self.steps.len() {
            if let Value::Sound(k) = self.steps[i].value {
                if self.steps[i].name == name {
                    return Ok(k);
                }
                s.push(' ');
                s.push_str(&self.steps[i].name);
            }
        }
        Err(format!("\"{}\" is not a step with sound; there are:{}", name, s))
    }
}

impl Port {
    // A value written in a file: a number inside the range, or one of the words of a pick.
    fn read(&self, w: &str) -> Result<f32, String> {
        if !self.words.is_empty() {
            let mut s = String::new();
            for i in 0..self.words.len() {
                if self.words[i] == w {
                    return Ok(i as f32);
                }
                s.push(' ');
                s.push_str(&self.words[i]);
            }
            return Err(format!("{}: \"{}\" is not one of:{}", self.name, w, s));
        }
        match number(w) {
            Some(v) if v >= self.low && v <= self.high => Ok(v),
            Some(v) => Err(format!("{}: {} is outside its range {}..{}", self.name, v, self.low, self.high)),
            None => Err(format!("{}: \"{}\" is not a number", self.name, w)),
        }
    }
}

fn takes(b: &Block) -> String {
    let mut s = String::new();
    if b.listens {
        s.push_str("in= ");
    }
    for i in 0..b.controls.len() {
        s.push_str(b.controls[i].0);
        s.push_str("= ");
    }
    if b.seeded {
        s.push_str("seed= ");
    }
    s.trim().to_string()
}

fn without_comment(line: &str) -> &str {
    match line.find('#') {
        Some(at) => &line[..at],
        None => line,
    }
}

// The patch in `text`; `file` is only named in what goes wrong: "file:line: what".
pub fn parse_patch(file: &str, text: &str) -> Result<Patch, String> {
    let mut p = Patch::new();
    let mut n = 0;
    for l in text.lines() {
        n += 1;
        if let Err(e) = p.line(without_comment(l), n) {
            return Err(format!("{}:{}: {}", file, n, e));
        }
    }
    let mut out: Option<Value> = None;
    let mut sent: Option<Value> = None;
    for s in &p.steps {
        if s.name == "out" {
            out = Some(s.value);
        } else if s.name == "sent" {
            sent = Some(s.value);
        } else if !s.used {
            p.warnings.push(format!("{}:{}: \"{}\" is never used", file, s.line, s.name));
        }
    }
    match out {
        Some(Value::Sound(s)) => p.out = s,
        Some(_) => return Err(format!("{}: \"out\" is a control, not a sound", file)),
        None => return Err(format!("{}: there is no line \"out = ...\"", file)),
    }
    match sent {
        Some(Value::Sound(s)) => p.sent = Some(s),
        Some(_) => return Err(format!("{}: \"sent\" is a control, not a sound", file)),
        None => {}
    }
    if p.name.is_empty() {
        return Err(format!("{}: there is no line \"patch NAME\"", file));
    }
    Ok(p)
}

// The presets in `text` for patch `p`:
//   preset NAME      label TEXT      KNOB VALUE      keep KNOB VALUE   (a person set it)
// A knob that a preset does not name has the patch's default.
pub fn parse_presets(file: &str, text: &str, p: &Patch) -> Result<Vec<Preset>, String> {
    let mut all: Vec<Preset> = Vec::new();
    let mut n = 0;
    for l in text.lines() {
        n += 1;
        let words: Vec<&str> = without_comment(l).split_whitespace().collect();
        if words.is_empty() {
            continue;
        }
        if words[0] == "preset" && words.len() == 2 {
            for q in &all {
                if q.name == words[1] {
                    return Err(format!("{}:{}: preset \"{}\" is there already", file, n, words[1]));
                }
            }
            all.push(Preset { name: words[1].to_string(), label: String::new(), settings: Vec::new() });
            continue;
        }
        let last = match all.last_mut() {
            Some(q) => q,
            None => return Err(format!("{}:{}: expected \"preset NAME\" first", file, n)),
        };
        if words[0] == "label" {
            last.label = join(&words[1..]);
            continue;
        }
        let keep = words[0] == "keep";
        let from = if keep { 1 } else { 0 };
        if words.len() != from + 2 {
            return Err(format!("{}:{}: expected \"KNOB VALUE\" or \"keep KNOB VALUE\"", file, n));
        }
        let knob = match p.knob(words[from]) {
            Some(k) => k,
            None => {
                let mut s = String::new();
                for k in &p.knobs {
                    s.push(' ');
                    s.push_str(&k.name);
                }
                return Err(format!("{}:{}: patch {} has no knob \"{}\"; it has:{}", file, n, p.name, words[from], s));
            }
        };
        for s in &last.settings {
            if s.knob == knob {
                return Err(format!("{}:{}: \"{}\" is set twice", file, n, words[from]));
            }
        }
        match p.knobs[knob].read(words[from + 1]) {
            Ok(v) => last.settings.push(Setting { knob: knob, value: v, keep: keep }),
            Err(e) => return Err(format!("{}:{}: {}", file, n, e)),
        }
    }
    Ok(all)
}
