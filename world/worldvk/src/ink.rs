// ink - the interface's colours and sizes, in one place: every word and panel on the screen takes them from here (the dials and the map's
// ground have their own). White for what counts, grey for the rest, and red only for what has gone wrong; what is chosen is turned round,
// dark on white. No yellow, no green, no brackets (the owner, 2026-12-29; docs/design/interface.md).

use fang::color::Color;
use fangvk::gpu::Gpu;

pub const WHITE: Color = Color { r: 236, g: 239, b: 241 };
pub const SOFT: Color = Color { r: 212, g: 216, b: 220 }; // beside something white, over the world,
pub const GREY: Color = Color { r: 190, g: 195, b: 200 }; // and on a plate
pub const DIM: Color = Color { r: 146, g: 152, b: 158 }; // what cannot be had, and names of empty places
pub const PLATE: Color = Color { r: 20, g: 22, b: 25 }; // under words, and the words on white
pub const RED: Color = Color { r: 232, g: 78, b: 66 };

// The size of the few larger words (a title, the rounds in the gun) beside words of the size `text`.
pub fn big(text: i32) -> i32 {
    text + (text / 2).max(1)
}

// With a large first letter.
pub fn capital(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(c) => c.to_uppercase().collect::<String>() + letters.as_str(),
        None => String::new(),
    }
}

// The largest size up to `size` at which the words are no wider than `width`.
pub fn fitting(gpu: &Gpu, size: i32, text: &str, width: i32) -> i32 {
    let mut s = size;
    while s > 1 && gpu.hud_words_width(s, text) > width {
        s -= 1;
    }
    s
}
