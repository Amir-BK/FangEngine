// The keys and mouse buttons. A Key is a bit of the FANG v2 key mask (fang::host), so there are exactly these: WASD are the same
// keys as the arrows, and Shift, Space, Enter and X are the ones the protocol calls thrust, fire, restart and brake.

use fang::host::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    Shift,
    Space,
    Enter,
    X,
    C,
    Q,
    E,
    Minus,
    Plus,
    O,
    T,
    F,
    G,
    R,
    V,
    B,
    Num1,
    Num2,
    Num3,
    Num4,
    Tab,
    PageUp,
    PageDown,
    Comma,
    Period,
    Ctrl,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mouse {
    Left,
    Right,
    Middle,
}

// Every key with its script word and its bit.
pub const KEYS: [(Key, &str, u64); 30] = [
    (Key::Left, "left", KEY_LEFT),
    (Key::Right, "right", KEY_RIGHT),
    (Key::Up, "up", KEY_UP),
    (Key::Down, "down", KEY_DOWN),
    (Key::Shift, "shift", KEY_THRUST),
    (Key::Space, "space", KEY_FIRE),
    (Key::Enter, "enter", KEY_RESTART),
    (Key::X, "x", KEY_BRAKE),
    (Key::C, "c", KEY_C),
    (Key::Q, "q", KEY_Q),
    (Key::E, "e", KEY_E),
    (Key::Minus, "minus", KEY_LESS),
    (Key::Plus, "plus", KEY_MORE),
    (Key::O, "o", KEY_O),
    (Key::T, "t", KEY_T),
    (Key::F, "f", KEY_F),
    (Key::G, "g", KEY_G),
    (Key::R, "r", KEY_R),
    (Key::V, "v", KEY_V),
    (Key::B, "b", KEY_B),
    (Key::Num1, "num1", KEY_1),
    (Key::Num2, "num2", KEY_2),
    (Key::Num3, "num3", KEY_3),
    (Key::Num4, "num4", KEY_4),
    (Key::Tab, "tab", KEY_TAB),
    (Key::PageUp, "pageup", KEY_PAGE_UP),
    (Key::PageDown, "pagedown", KEY_PAGE_DOWN),
    (Key::Comma, "comma", KEY_COMMA),
    (Key::Period, "period", KEY_PERIOD),
    (Key::Ctrl, "ctrl", KEY_CTRL),
];

pub const BUTTONS: [(Mouse, &str, u8); 3] = [(Mouse::Left, "mouse_left", BUTTON_LEFT), (Mouse::Right, "mouse_right", BUTTON_RIGHT), (Mouse::Middle, "mouse_middle", BUTTON_MIDDLE)];

pub fn key_bit(k: Key) -> u64 {
    for i in 0..KEYS.len() {
        if KEYS[i].0 == k {
            return KEYS[i].2;
        }
    }
    0
}

pub fn button_bit(m: Mouse) -> u8 {
    for i in 0..BUTTONS.len() {
        if BUTTONS[i].0 == m {
            return BUTTONS[i].2;
        }
    }
    0
}

// The words of the keys in a mask, in the table's order.
pub fn key_names(mask: u64) -> String {
    let mut s = String::new();
    for i in 0..KEYS.len() {
        if mask & KEYS[i].2 != 0 {
            if !s.is_empty() {
                s.push(' ');
            }
            s.push_str(KEYS[i].1);
        }
    }
    s
}
