// The form of a report (F8 in a window with FANG_REPORT=1): what it says, drawn with the library's own calls over the frame that stands still.

use crate::backend::Waiting;
use crate::list::{Cmd, DrawList, Kind};
use crate::types::Color;

pub const NOTE_FRAMES: u32 = 180;
const TEXT_MAX: usize = 200;

#[derive(Clone, Copy, PartialEq)]
pub enum Then {
    Wait,
    Drop,
    File,
}

pub struct Form {
    pub text: String,
    pub at: (i32, i32), // the pointer
    escape_up: bool,    // an Escape that was down already drops nothing
    width: i32,
    height: i32,
}

impl Form {
    pub fn new(width: i32, height: i32) -> Form {
        Form { text: String::new(), at: (width / 2, height / 2), escape_up: false, width: width, height: height }
    }

    pub fn take(&mut self, w: &Waiting) -> Then {
        if let Some((x, y)) = w.cursor {
            self.at = (x.max(0).min(self.width - 1), y.max(0).min(self.height - 1));
        }
        for c in w.typed.chars() {
            if c == '\n' {
                if !self.text.trim().is_empty() {
                    return Then::File;
                }
            } else if c == '\u{8}' {
                self.text.pop();
            } else if !c.is_control() && self.text.chars().count() < TEXT_MAX {
                self.text.push(c);
            }
        }
        if w.closed || (w.escape && self.escape_up) {
            return Then::Drop;
        }
        self.escape_up = self.escape_up || !w.escape;
        Then::Wait
    }

    pub fn draw(&self, list: &mut DrawList, thing: &str) {
        let scale = scale_of(list);
        let fits = (((list.width / scale) - 8) / 6 - 1).max(1) as usize;
        // the end of a long line is what is being typed
        let n = self.text.chars().count();
        let end: String = self.text.chars().skip(n - n.min(fits - fits.min(2))).collect();
        let lines = ["What is wrong? The game waits.".to_string(), format!("> {}_", end), format!("At: {}", thing), "Enter: send  Esc: back".to_string()];
        let high = (4 * 10 + 6) * scale;
        // at the top, or at the bottom when what is pointed at is up there
        let top = if self.at.1 < high + 10 * scale { list.height - high } else { 0 };
        rect(list, 0, top, list.width, high, Color::rgb(16, 16, 16));
        for i in 0..lines.len() {
            let line: String = lines[i].chars().take(fits + 1).collect();
            let color = if i < 2 { Color::WHITE } else { Color::LIGHT_GRAY };
            text(list, 4 * scale, top + (4 + 10 * (i as i32)) * scale, scale, color, &line);
        }
        // the pointer: a cross with a dark edge and nothing in its middle
        for (color, e) in [(Color::BLACK, 1), (Color::WHITE, 0)] {
            let (x, y) = self.at;
            let (a, b) = (2 * scale + 1, 7 * scale);
            rect(list, x - b - e, y - e, b - a + 2 * e, 1 + 2 * e, color);
            rect(list, x + a + 1 - e, y - e, b - a + 2 * e, 1 + 2 * e, color);
            rect(list, x - e, y - b - e, 1 + 2 * e, b - a + 2 * e, color);
            rect(list, x - e, y + a + 1 - e, 1 + 2 * e, b - a + 2 * e, color);
        }
    }
}

// What became of the last report, over the game that goes on.
pub fn note(list: &mut DrawList, said: &str) {
    let scale = scale_of(list);
    let line: String = said.chars().take((((list.width / scale) - 8) / 6).max(1) as usize).collect();
    rect(list, 0, 0, list.width, 15 * scale, Color::rgb(16, 16, 16));
    text(list, 4 * scale, 4 * scale, scale, Color::WHITE, &line);
}

fn scale_of(list: &DrawList) -> i32 {
    (list.height / 240).max(1).min(list.width / 160).max(1)
}

fn rect(list: &mut DrawList, x: i32, y: i32, w: i32, h: i32, color: Color) {
    let mut c = Cmd::new(Kind::Rect, color);
    c.p = [x, y, w, h, 0, 0];
    list.cmds.push(c);
}

fn text(list: &mut DrawList, x: i32, y: i32, scale: i32, color: Color, s: &str) {
    let mut c = Cmd::new(Kind::Text, color);
    c.p = [x, y, scale, 0, 0, 0];
    c.text = s.to_string();
    list.cmds.push(c);
}
