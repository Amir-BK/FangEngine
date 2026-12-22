// fang::pad - a gamepad as the FANG input: a pure step from what the pad reports to keys, mouse buttons, look motion and wheel
// notches (Input of host.rs), so a game that knows the keyboard and the mouse knows a pad too, and a replay stays the same records.
// The sticks are therefore on or off as keys (a direction is down from half way); only the look stick is analog, as mouse motion.
// Who reads the device is the window (fangvk); which button is which key is a table of `Bind`, one per situation (`GAME` below for
// a plain game, worldlib::padkeys for the world).
//
// `dead_zone`, the three resting limits and the way `from_xinput` scales are adapted from gilrs, modified:
// https://github.com/Arvamer/gilrs at 78581b7 (gilrs/src/ev/filter.rs and gilrs-core/src/platform/windows_xinput/gamepad.rs), copyright
// (c) 2016-2018 Mateusz Sieczko and other GilRs Developers, taken under its MIT licence (THIRD-PARTY-NOTICES.md).

use crate::host::*;

// The controls, a bit each. The buttons have the bits XInput gives them; they are named by place (SOUTH is A on an Xbox pad).
pub const PAD_UP: u32 = 0x0001;
pub const PAD_DOWN: u32 = 0x0002;
pub const PAD_LEFT: u32 = 0x0004;
pub const PAD_RIGHT: u32 = 0x0008;
pub const PAD_START: u32 = 0x0010;
pub const PAD_BACK: u32 = 0x0020;
pub const PAD_L3: u32 = 0x0040; // the left stick pressed
pub const PAD_R3: u32 = 0x0080;
pub const PAD_LB: u32 = 0x0100;
pub const PAD_RB: u32 = 0x0200;
pub const PAD_SOUTH: u32 = 0x1000;
pub const PAD_EAST: u32 = 0x2000;
pub const PAD_WEST: u32 = 0x4000;
pub const PAD_NORTH: u32 = 0x8000;
const PAD_BUTTONS: u32 = 0xF3FF;
// what `controls` makes of the triggers and of the left stick
pub const PAD_LT: u32 = 1 << 16;
pub const PAD_RT: u32 = 1 << 17;
pub const PAD_STICK_UP: u32 = 1 << 18;
pub const PAD_STICK_DOWN: u32 = 1 << 19;
pub const PAD_STICK_LEFT: u32 = 1 << 20;
pub const PAD_STICK_RIGHT: u32 = 1 << 21;
const PAD_STICK: u32 = PAD_STICK_UP | PAD_STICK_DOWN | PAD_STICK_LEFT | PAD_STICK_RIGHT;

// How far a worn stick or trigger may rest from its middle.
const LEFT_REST: f32 = 7849.0 / 32767.0;
const RIGHT_REST: f32 = 8689.0 / 32767.0;
const TRIGGER_REST: f32 = 30.0 / 255.0;

// A trigger or a stick direction goes down at PRESS and up again at LET_GO, so it does not flicker in between.
const PRESS: f32 = 0.45;
const LET_GO: f32 = 0.3;

// The pad now. Sticks -1 to 1 (+ right, + up) with the dead zone taken out, triggers 0 to 1.
#[derive(Clone, Copy)]
pub struct Pad {
    pub buttons: u32,
    pub lx: f32,
    pub ly: f32,
    pub rx: f32,
    pub ry: f32,
    pub lt: f32,
    pub rt: f32,
}

impl Pad {
    pub fn idle() -> Pad {
        Pad { buttons: 0, lx: 0.0, ly: 0.0, rx: 0.0, ry: 0.0, lt: 0.0, rt: 0.0 }
    }

    // From the fields of an XINPUT_GAMEPAD.
    pub fn from_xinput(buttons: u16, triggers: [u8; 2], left: [i16; 2], right: [i16; 2]) -> Pad {
        let l = dead_zone(axis(left[0]), axis(left[1]), LEFT_REST);
        let r = dead_zone(axis(right[0]), axis(right[1]), RIGHT_REST);
        let lt = dead_zone((triggers[0] as f32) / 255.0, 0.0, TRIGGER_REST);
        let rt = dead_zone((triggers[1] as f32) / 255.0, 0.0, TRIGGER_REST);
        Pad { buttons: (buttons as u32) & PAD_BUTTONS, lx: l.0, ly: l.1, rx: r.0, ry: r.1, lt: lt.0, rt: rt.0 }
    }
}

fn axis(v: i16) -> f32 {
    ((v as f32) / 32767.0).max(-1.0)
}

// Nothing within `rest` of the middle, and from there evenly up to 1. The zone is round: a slow diagonal is not cut to an axis.
pub fn dead_zone(x: f32, y: f32, rest: f32) -> (f32, f32) {
    let length = (x * x + y * y).sqrt();
    if length <= rest {
        return (0.0, 0.0);
    }
    let k = (length.min(1.0) - rest) / (1.0 - rest) / length;
    (x * k, y * k)
}

// What one control does while it is down. The wheel turns once per press. `latch`: a press holds it down until the left stick is
// back in the middle (running).
#[derive(Clone, Copy)]
pub struct Bind {
    pub control: u32,
    pub keys: u64,
    pub buttons: u8,
    pub wheel: i32,
    pub latch: bool,
}

pub const fn key(control: u32, keys: u64) -> Bind {
    Bind { control: control, keys: keys, buttons: 0, wheel: 0, latch: false }
}
pub const fn mouse(control: u32, buttons: u8) -> Bind {
    Bind { control: control, keys: 0, buttons: buttons, wheel: 0, latch: false }
}
pub const fn wheel(control: u32, notches: i32) -> Bind {
    Bind { control: control, keys: 0, buttons: 0, wheel: notches, latch: false }
}
pub const fn latch(control: u32, keys: u64) -> Bind {
    Bind { control: control, keys: keys, buttons: 0, wheel: 0, latch: true }
}

// A plain game's table (rattlib's window uses it): stick and cross are the arrows, A Space, B Shift, X the X key, Y E, the shoulders Q and
// R, the triggers the mouse buttons (right: left button), Start Enter, Back Tab.
pub const GAME: [Bind; 18] = [
    key(PAD_STICK_UP, KEY_UP),
    key(PAD_STICK_DOWN, KEY_DOWN),
    key(PAD_STICK_LEFT, KEY_LEFT),
    key(PAD_STICK_RIGHT, KEY_RIGHT),
    key(PAD_UP, KEY_UP),
    key(PAD_DOWN, KEY_DOWN),
    key(PAD_LEFT, KEY_LEFT),
    key(PAD_RIGHT, KEY_RIGHT),
    key(PAD_SOUTH, KEY_FIRE),
    key(PAD_EAST, KEY_THRUST),
    key(PAD_WEST, KEY_BRAKE),
    key(PAD_NORTH, KEY_E),
    key(PAD_LB, KEY_Q),
    key(PAD_RB, KEY_R),
    mouse(PAD_RT, BUTTON_LEFT),
    mouse(PAD_LT, BUTTON_RIGHT),
    key(PAD_START, KEY_RESTART),
    key(PAD_BACK, KEY_TAB),
];
pub const GAME_LOOK: f32 = 900.0; // pixels a second with the look stick all the way over

// What the pad adds to a frame's Input.
#[derive(Clone, Copy)]
pub struct Added {
    pub keys: u64,
    pub buttons: u8,
    pub dx: i32,
    pub dy: i32,
    pub wheel: i32,
}

// What is kept between two frames.
pub struct PadKeys {
    prev: u32,    // the controls that were down
    muted: u32,   // down since before the table changed: they do nothing until let go
    latched: u32,
    table: u32,
    rest_x: f32, // the part of a pixel the look has still to give
    rest_y: f32,
}

impl PadKeys {
    // A button that is down already does nothing until it is let go.
    pub fn new() -> PadKeys {
        PadKeys { prev: 0, muted: !PAD_STICK, latched: 0, table: 0, rest_x: 0.0, rest_y: 0.0 }
    }

    // One frame of `dt` seconds. `table` tells the tables apart: when it changes, a button that is still held does not also do what
    // it means in the new one (Y gets into a car, and does not get out again). `look` is in pixels a second.
    pub fn step(&mut self, pad: &Pad, table: u32, binds: &[Bind], look: f32, dt: f32) -> Added {
        let down = controls(pad, self.prev);
        let pressed = down & !self.prev;
        if table != self.table {
            self.table = table;
            self.muted = self.prev & !PAD_STICK;
            self.latched = 0;
        }
        self.muted &= down;
        self.prev = down;
        if down & PAD_STICK == 0 {
            self.latched = 0;
        }
        let mut a = Added { keys: 0, buttons: 0, dx: 0, dy: 0, wheel: 0 };
        for i in 0..binds.len() {
            let b = binds[i];
            if b.latch && pressed & b.control != 0 && down & PAD_STICK != 0 {
                self.latched |= b.control;
            }
            if ((down & !self.muted) | self.latched) & b.control != 0 {
                a.keys |= b.keys;
                a.buttons |= b.buttons;
            }
            if pressed & b.control != 0 {
                a.wheel += b.wheel;
            }
        }
        // slow near the middle, for aiming: the speed goes with the square of the way over
        let far = (pad.rx * pad.rx + pad.ry * pad.ry).sqrt().min(1.0);
        if far > 0.0 {
            let x = self.rest_x + pad.rx * far * look * dt;
            let y = self.rest_y - pad.ry * far * look * dt;
            a.dx = x as i32;
            a.dy = y as i32;
            self.rest_x = x - (a.dx as f32);
            self.rest_y = y - (a.dy as f32);
        } else {
            self.rest_x = 0.0;
            self.rest_y = 0.0;
        }
        a
    }
}

// Every control that is down, given those that were.
fn controls(pad: &Pad, prev: u32) -> u32 {
    let mut m = pad.buttons;
    m |= over(pad.lt, PAD_LT, prev);
    m |= over(pad.rt, PAD_RT, prev);
    m |= over(pad.ly, PAD_STICK_UP, prev);
    m |= over(-pad.ly, PAD_STICK_DOWN, prev);
    m |= over(-pad.lx, PAD_STICK_LEFT, prev);
    m |= over(pad.lx, PAD_STICK_RIGHT, prev);
    m
}

fn over(v: f32, control: u32, prev: u32) -> u32 {
    let limit = if prev & control != 0 { LET_GO } else { PRESS };
    if v >= limit { control } else { 0 }
}
