// fang::host - "FANG v2" display protocol, lockstep over stdin/stdout.
//   out: header (10 bytes) "FANG" + protocol version u16 LE (2) + width u16 LE + height u16 LE, then one RGBA8 frame per input
//   in : one 20-byte input record per frame (all integers little-endian):
//          byte 0      dt in milliseconds (1..100)
//          byte 1      mouse buttons held: 1 left, 2 right, 4 middle
//          byte 2      mouse wheel, signed notches since the last record (positive = scrolled away from the user)
//          byte 3      the protocol version (2): an older host sends 0 here, which the game reports and refuses
//          bytes 4..6  mouse dx, i16: motion since the last record in pixels of the frame (+ right)
//          bytes 6..8  mouse dy, i16: the same downwards (+ down)
//          bytes 8..16 key mask, u64 (the table is below and in bridge/README.md)
//          bytes 16..20 reserved, zero
// The game never reads a clock; a run is fully determined by its input records.
//
// Key mask bits 0..7: left, right, up, down, thrust, fire, restart, brake.
// Bits 8..15 (what the first protocol sent as its second key byte): bit 8 camera/mode (C), 9 strafe left (Q), 10 strafe right (E),
// 11 view distance down (- or [), 12 view distance up (+ or ]), 13 O (onslaught mode, world example), 14 T (organic towns, world
// example), 15 Escape (the window path only: the bridge page never sends it, and `Input` does not carry it).
// Bits 16..29 (new in v2): F board / leave a vehicle, G landing gear / spare, R, V camera view, B brakes, 1 2 3 4, Tab, PageUp,
// PageDown, comma, period. Bit 30 (new, without renumbering anything): Ctrl (either one; throttle down aboard an aircraft). Bits 31 and 32: A and D, set
// together with left and right, for a game where they do something else than the arrows (strafing). Bits 33..39: I, 5 6 7 8 9, M
// (the survival game of the world example). Bits 40 and 41: F2 and Z (the world example's edit mode). Bit 42: Alt (either one; held to look
// around). Bits 43..63 are unassigned.

use std::io::{Read, Write};

use crate::frame::Framebuffer;

pub const PROTOCOL_VERSION: u8 = 2;
pub const INPUT_BYTES: usize = 20;

// The key mask bits (the whole table, so that every host and game uses the same names).
pub const KEY_LEFT: u64 = 1;
pub const KEY_RIGHT: u64 = 2;
pub const KEY_UP: u64 = 4;
pub const KEY_DOWN: u64 = 8;
pub const KEY_THRUST: u64 = 16;
pub const KEY_FIRE: u64 = 32;
pub const KEY_RESTART: u64 = 64;
pub const KEY_BRAKE: u64 = 128;
pub const KEY_C: u64 = 1 << 8;
pub const KEY_Q: u64 = 1 << 9;
pub const KEY_E: u64 = 1 << 10;
pub const KEY_LESS: u64 = 1 << 11;
pub const KEY_MORE: u64 = 1 << 12;
pub const KEY_O: u64 = 1 << 13;
pub const KEY_T: u64 = 1 << 14;
pub const KEY_ESCAPE: u64 = 1 << 15;
pub const KEY_F: u64 = 1 << 16;
pub const KEY_G: u64 = 1 << 17;
pub const KEY_R: u64 = 1 << 18;
pub const KEY_V: u64 = 1 << 19;
pub const KEY_B: u64 = 1 << 20;
pub const KEY_1: u64 = 1 << 21;
pub const KEY_2: u64 = 1 << 22;
pub const KEY_3: u64 = 1 << 23;
pub const KEY_4: u64 = 1 << 24;
pub const KEY_TAB: u64 = 1 << 25;
pub const KEY_PAGE_UP: u64 = 1 << 26;
pub const KEY_PAGE_DOWN: u64 = 1 << 27;
pub const KEY_COMMA: u64 = 1 << 28;
pub const KEY_PERIOD: u64 = 1 << 29;
pub const KEY_CTRL: u64 = 1 << 30;
pub const KEY_A: u64 = 1 << 31; // with KEY_LEFT: it was A, not the arrow
pub const KEY_D: u64 = 1 << 32; // with KEY_RIGHT
pub const KEY_I: u64 = 1 << 33;
pub const KEY_5: u64 = 1 << 34;
pub const KEY_6: u64 = 1 << 35;
pub const KEY_7: u64 = 1 << 36;
pub const KEY_8: u64 = 1 << 37;
pub const KEY_9: u64 = 1 << 38;
pub const KEY_M: u64 = 1 << 39;
pub const KEY_F2: u64 = 1 << 40;
pub const KEY_Z: u64 = 1 << 41;
pub const KEY_ALT: u64 = 1 << 42;

// The mouse button bits.
pub const BUTTON_LEFT: u8 = 1;
pub const BUTTON_RIGHT: u8 = 2;
pub const BUTTON_MIDDLE: u8 = 4;

#[derive(Clone, Copy)]
pub struct Input {
    pub keys: u64,
    pub dt: f32, // seconds
    pub buttons: u8,
    pub dx: i32,    // mouse motion this frame, pixels of the frame, + right
    pub dy: i32,    // + down
    pub wheel: i32, // notches this frame, + away from the user
}

impl Input {
    // The record of a frame with nothing pressed and the mouse still.
    pub fn idle(dt: f32) -> Input {
        Input { keys: 0, dt: dt, buttons: 0, dx: 0, dy: 0, wheel: 0 }
    }

    // Any key of the mask (KEY_* above) is down.
    pub fn has(&self, mask: u64) -> bool {
        self.keys & mask != 0
    }
    pub fn left(&self) -> bool {
        self.keys & KEY_LEFT != 0
    }
    pub fn right(&self) -> bool {
        self.keys & KEY_RIGHT != 0
    }
    pub fn up(&self) -> bool {
        self.keys & KEY_UP != 0
    }
    pub fn down(&self) -> bool {
        self.keys & KEY_DOWN != 0
    }
    pub fn thrust(&self) -> bool {
        self.keys & KEY_THRUST != 0
    }
    pub fn fire(&self) -> bool {
        self.keys & KEY_FIRE != 0
    }
    pub fn restart(&self) -> bool {
        self.keys & KEY_RESTART != 0
    }
    pub fn brake(&self) -> bool {
        self.keys & KEY_BRAKE != 0
    }
    // C: camera / mode.
    pub fn camera(&self) -> bool {
        self.keys & KEY_C != 0
    }
    pub fn strafe_left(&self) -> bool {
        self.keys & KEY_Q != 0
    }
    pub fn strafe_right(&self) -> bool {
        self.keys & KEY_E != 0
    }
    pub fn less(&self) -> bool {
        self.keys & KEY_LESS != 0
    }
    pub fn more(&self) -> bool {
        self.keys & KEY_MORE != 0
    }
    // O: the onslaught mode of the world example.
    pub fn onslaught(&self) -> bool {
        self.keys & KEY_O != 0
    }
    // T: organic towns on / off in the world example.
    pub fn organic(&self) -> bool {
        self.keys & KEY_T != 0
    }
    // F: board / leave a vehicle.
    pub fn board(&self) -> bool {
        self.keys & KEY_F != 0
    }
    // G: landing gear (or whatever a game keeps spare).
    pub fn gear(&self) -> bool {
        self.keys & KEY_G != 0
    }
    pub fn key_r(&self) -> bool {
        self.keys & KEY_R != 0
    }
    // V: camera view.
    pub fn view(&self) -> bool {
        self.keys & KEY_V != 0
    }
    // B: brakes.
    pub fn brakes(&self) -> bool {
        self.keys & KEY_B != 0
    }
    // The number keys 1 to 4 (n outside 1..4 is never down).
    pub fn num(&self, n: u32) -> bool {
        match n {
            1 => self.keys & KEY_1 != 0,
            2 => self.keys & KEY_2 != 0,
            3 => self.keys & KEY_3 != 0,
            4 => self.keys & KEY_4 != 0,
            _ => false,
        }
    }
    pub fn tab(&self) -> bool {
        self.keys & KEY_TAB != 0
    }
    pub fn page_up(&self) -> bool {
        self.keys & KEY_PAGE_UP != 0
    }
    pub fn page_down(&self) -> bool {
        self.keys & KEY_PAGE_DOWN != 0
    }
    pub fn comma(&self) -> bool {
        self.keys & KEY_COMMA != 0
    }
    // A and D themselves (left() and right() are true as well).
    pub fn key_a(&self) -> bool {
        self.keys & KEY_A != 0
    }
    pub fn key_d(&self) -> bool {
        self.keys & KEY_D != 0
    }
    // Ctrl (either one).
    // Held: the mouse turns the camera only (the world example's freelook).
    pub fn alt(&self) -> bool {
        self.keys & KEY_ALT != 0
    }
    pub fn ctrl(&self) -> bool {
        self.keys & KEY_CTRL != 0
    }
    pub fn period(&self) -> bool {
        self.keys & KEY_PERIOD != 0
    }
    // Mouse: motion since the last frame in pixels of the frame (+ right / + down), the wheel in notches (+ away from the user),
    // and the buttons: 0 left, 1 right, 2 middle.
    pub fn mouse_dx(&self) -> i32 {
        self.dx
    }
    pub fn mouse_dy(&self) -> i32 {
        self.dy
    }
    pub fn wheel(&self) -> i32 {
        self.wheel
    }
    pub fn button(&self, n: u32) -> bool {
        n < 8 && (self.buttons >> n) & 1 != 0
    }
}

pub struct Host {
    pub width: i32,
    pub height: i32,
}

impl Host {
    // Writes the 10-byte header and flushes.
    pub fn new(width: i32, height: i32) -> Host {
        let mut header = [0u8; 10];
        header[0] = 70; // F
        header[1] = 65; // A
        header[2] = 78; // N
        header[3] = 71; // G
        let v = (PROTOCOL_VERSION as u16).to_le_bytes();
        let w = (width as u16).to_le_bytes();
        let h = (height as u16).to_le_bytes();
        header[4] = v[0];
        header[5] = v[1];
        header[6] = w[0];
        header[7] = w[1];
        header[8] = h[0];
        header[9] = h[1];
        let mut out = std::io::stdout();
        let r = out.write_all(&header);
        if r.is_ok() {
            let _ = out.flush();
        }
        Host { width: width, height: height }
    }

    // Blocks for the next input; None on EOF or error, or when the host speaks another protocol version (said on stderr).
    pub fn poll(&mut self) -> Option<Input> {
        let mut buf = [0u8; INPUT_BYTES];
        // the first four bytes are enough to tell the versions apart: byte 3 of an older host's record is a spare byte, zero
        let r = std::io::stdin().read_exact(&mut buf[0..4]);
        if r.is_err() {
            return None;
        }
        if buf[3] != PROTOCOL_VERSION {
            eprintln!(
                "fang: the host sent an input record that is not protocol version {} (its version byte is {}): an older bridge speaks FANG v1 with 4-byte records. Update bridge/ (or rebuild the game).",
                PROTOCOL_VERSION, buf[3]
            );
            return None;
        }
        let r = std::io::stdin().read_exact(&mut buf[4..INPUT_BYTES]);
        if r.is_err() {
            return None;
        }
        let dx = i16::from_le_bytes([buf[4], buf[5]]);
        let dy = i16::from_le_bytes([buf[6], buf[7]]);
        let keys = u64::from_le_bytes([buf[8], buf[9], buf[10], buf[11], buf[12], buf[13], buf[14], buf[15]]);
        // Escape belongs to the window path; no game sees it
        Some(Input {
            keys: keys & !KEY_ESCAPE,
            dt: (buf[0] as f32) * 0.001,
            buttons: buf[1],
            dx: dx as i32,
            dy: dy as i32,
            wheel: (buf[2] as i8) as i32,
        })
    }

    // Sends one frame (width*height*4 bytes) and flushes.
    pub fn present(&mut self, fb: &Framebuffer) {
        let mut out = std::io::stdout();
        let r = out.write_all(fb.color.as_slice());
        if r.is_ok() {
            let _ = out.flush();
        }
    }
}
