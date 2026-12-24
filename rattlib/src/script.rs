// The script language of `--run`: one step a line. The whole file is read and checked before the first frame.

use fang::host::Input;

use crate::input::{BUTTONS, KEYS};
use crate::session::{Held, HEADER};

pub const STEPS: &str = "KEYS FRAMES, wait FRAMES, mouse DX DY FRAMES [KEYS], wheel NOTCHES FRAMES [KEYS], print, look, shot FILE.png, expect NAME [OP] VALUE, or in a recorded session tick SECONDS [KEYS] [mouse=DX,DY] [wheel=N] and same";

const MAX_FRAMES: u32 = 1_000_000;

#[derive(Clone, Copy, PartialEq)]
pub enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

pub enum Action {
    Play { input: Input, frames: u32 },
    Print,
    Look,
    Shot { file: String },
    Same { held: Held },
    Expect { name: String, op: Op, value: String, text: String },
}

pub struct Step {
    pub line: u32,
    pub action: Action,
    pub tick: bool, // a frame of a recorded session, with its own length
}

fn frames_of(word: &str) -> Result<u32, String> {
    match word.parse::<u32>() {
        Ok(n) if n >= 1 && n <= MAX_FRAMES => Ok(n),
        _ => Err(format!("\"{}\" is not a number of frames: expected a whole number from 1 to {}", word, MAX_FRAMES)),
    }
}

fn whole_of(word: &str, what: &str, lo: i32, hi: i32) -> Result<i32, String> {
    match word.parse::<i32>() {
        Ok(n) if n >= lo && n <= hi => Ok(n),
        _ => Err(format!("\"{}\" is not {}: expected a whole number from {} to {}", word, what, lo, hi)),
    }
}

// Adds the keys and buttons of "right+space" to the input.
fn keys_of(word: &str, input: &mut Input) -> Result<(), String> {
    for name in word.split('+') {
        let mut found = false;
        for i in 0..KEYS.len() {
            // the number keys also go by their digit
            if KEYS[i].1 == name || (KEYS[i].1.starts_with("num") && &KEYS[i].1[3..] == name) {
                input.keys |= KEYS[i].2;
                found = true;
            }
        }
        for i in 0..BUTTONS.len() {
            if BUTTONS[i].1 == name {
                input.buttons |= BUTTONS[i].2;
                found = true;
            }
        }
        if !found {
            return Err(format!("\"{}\" is not a step or a key: expected {}. The keys are: {} mouse_left mouse_right mouse_middle", name, STEPS, all_keys()));
        }
    }
    Ok(())
}

fn all_keys() -> String {
    crate::input::key_names(!0u64)
}

// The line without its comment: '#' starts one, except inside "quotes".
fn uncommented(line: &str) -> String {
    let mut quoted = false;
    let mut out = String::new();
    for ch in line.chars() {
        if ch == '"' {
            quoted = !quoted;
        }
        if ch == '#' && !quoted {
            break;
        }
        out.push(ch);
    }
    out
}

fn op_of(word: &str) -> Option<Op> {
    match word {
        "==" | "=" => Some(Op::Eq),
        "!=" => Some(Op::Ne),
        "<" => Some(Op::Lt),
        "<=" => Some(Op::Le),
        ">" => Some(Op::Gt),
        ">=" => Some(Op::Ge),
        _ => None,
    }
}

fn expect_of(rest: &str) -> Result<Action, String> {
    let usage = "expected: expect NAME VALUE or expect NAME OP VALUE, with OP one of == != < <= > >=";
    let rest = rest.trim();
    let name = match rest.split_whitespace().next() {
        Some(n) => n,
        None => return Err(usage.to_string()),
    };
    let mut tail = rest[name.len()..].trim();
    let mut op = Op::Eq;
    if let Some(word) = tail.split_whitespace().next() {
        if let Some(o) = op_of(word) {
            op = o;
            tail = tail[word.len()..].trim();
        }
    }
    let value = if tail.len() >= 2 && tail.starts_with('"') && tail.ends_with('"') {
        &tail[1..tail.len() - 1]
    } else {
        if tail.is_empty() || tail.split_whitespace().count() != 1 {
            return Err(usage.to_string());
        }
        tail
    };
    // what follows the word "expect", as written, without the quotes that would confuse the line it is printed in
    let text = rest.replace('"', "'");
    Ok(Action::Expect { name: name.to_string(), op: op, value: value.to_string(), text: text })
}

fn number_after<'a>(word: &'a str, name: &str) -> Option<&'a str> {
    word.strip_prefix(name)?.strip_prefix('=')
}

// A frame as a window had it (session.rs).
fn tick_of(words: &[&str]) -> Result<Action, String> {
    let usage = "expected: tick SECONDS [KEYS] [mouse=DX,DY] [wheel=NOTCHES], one frame of a recorded session";
    let mut input = match words.get(1).map(|w| w.parse::<f32>()) {
        Some(Ok(dt)) if dt > 0.0 && dt <= 1.0 => Input::idle(dt),
        _ => return Err(usage.to_string()),
    };
    for i in 2..words.len() {
        if let Some(v) = number_after(words[i], "mouse") {
            let (x, y) = v.split_once(',').ok_or(usage.to_string())?;
            input.dx = whole_of(x, "a mouse motion", -32768, 32767)?;
            input.dy = whole_of(y, "a mouse motion", -32768, 32767)?;
        } else if let Some(v) = number_after(words[i], "wheel") {
            input.wheel = whole_of(v, "a number of notches", -128, 127)?;
        } else if i == 2 {
            keys_of(words[i], &mut input)?;
        } else {
            return Err(usage.to_string());
        }
    }
    Ok(Action::Play { input: input, frames: 1 })
}

fn same_of(words: &[&str]) -> Result<Action, String> {
    let usage = "expected: same state=HEX random=HEX draw=HEX, as a recorded session has it";
    let mut v = [0u32; 3];
    if words.len() != 4 {
        return Err(usage.to_string());
    }
    for i in 0..3 {
        let hex = number_after(words[i + 1], ["state", "random", "draw"][i]).ok_or(usage.to_string())?;
        v[i] = u32::from_str_radix(hex, 16).map_err(|_| usage.to_string())?;
    }
    Ok(Action::Same { held: Held { state: v[0], random: v[1], draw: v[2] } })
}

fn step_of(line: &str) -> Result<Action, String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let first = words[0];
    let mut input = Input::idle(1.0 / 60.0);
    match first {
        "print" | "look" => {
            if words.len() != 1 {
                return Err(format!("\"{}\" takes nothing after it", first));
            }
            Ok(if first == "print" { Action::Print } else { Action::Look })
        }
        "shot" => {
            if words.len() != 2 || !words[1].ends_with(".png") {
                return Err("expected: shot FILE.png (a name without spaces)".to_string());
            }
            Ok(Action::Shot { file: words[1].to_string() })
        }
        "tick" => tick_of(&words),
        "same" => same_of(&words),
        "expect" => expect_of(&line.trim()[6..]),
        "wait" => {
            if words.len() != 2 {
                return Err("expected: wait FRAMES".to_string());
            }
            Ok(Action::Play { input: input, frames: frames_of(words[1])? })
        }
        "mouse" => {
            if words.len() != 4 && words.len() != 5 {
                return Err("expected: mouse DX DY FRAMES [KEYS] (pixels of motion in each frame, + right and + down)".to_string());
            }
            input.dx = whole_of(words[1], "a mouse motion", -32768, 32767)?;
            input.dy = whole_of(words[2], "a mouse motion", -32768, 32767)?;
            if words.len() == 5 {
                keys_of(words[4], &mut input)?;
            }
            Ok(Action::Play { input: input, frames: frames_of(words[3])? })
        }
        "wheel" => {
            if words.len() != 3 && words.len() != 4 {
                return Err("expected: wheel NOTCHES FRAMES [KEYS] (notches in each frame, + away from the user)".to_string());
            }
            input.wheel = whole_of(words[1], "a number of notches", -128, 127)?;
            if words.len() == 4 {
                keys_of(words[3], &mut input)?;
            }
            Ok(Action::Play { input: input, frames: frames_of(words[2])? })
        }
        _ => {
            keys_of(first, &mut input)?;
            if words.len() != 2 {
                return Err(format!("expected: {} FRAMES (how many frames to hold it)", first));
            }
            Ok(Action::Play { input: input, frames: frames_of(words[1])? })
        }
    }
}

// The steps of a script, or what is wrong with its first bad line.
pub fn parse(source: &str) -> Result<Vec<Step>, String> {
    let mut steps: Vec<Step> = Vec::new();
    let mut number = 0u32;
    let mut played = false;
    for raw in source.lines() {
        if number == 0 && steps.is_empty() && raw.starts_with(HEADER) {
            continue; // not counted, so that the copy of a script has the numbers of its own lines
        }
        number += 1;
        let line = uncommented(raw);
        if line.trim().is_empty() {
            continue;
        }
        let action = match step_of(line.trim()) {
            Ok(a) => a,
            Err(e) => return Err(format!("line {}: {}", number, e)),
        };
        match action {
            Action::Play { .. } => played = true,
            _ => {
                if !played {
                    return Err(format!("line {}: no frame has run yet: put a step that plays frames first, such as wait 1", number));
                }
            }
        }
        steps.push(Step { line: number, action: action, tick: line.trim().starts_with("tick") });
    }
    Ok(steps)
}
