// fang::host - "FANG v1" display protocol, lockstep over stdin/stdout.
//   out: header "FANG" + width u16 LE + height u16 LE, then one RGBA8 frame per input
//   in : 4 bytes per frame: byte0 key bitmask, byte1 dt in milliseconds, byte2 second key bitmask, byte3 ignored
// Key bits (0..7): left, right, up, down, thrust, fire, restart, brake.
// Second mask (byte 2, bridge key mask bits 8..15): bit 0 camera/mode (C), bit 1 strafe left (Q), bit 2 strafe right (E),
// bit 3 view distance down (- or [), bit 4 view distance up (+ or ]), bit 5 O (onslaught mode, world example), bit 6 T (organic towns, world example), bit 7 spare. Programs that only read `keys` behave exactly as with the original protocol, which sent 0 there.

use std::io::{Read, Write};

use crate::frame::Framebuffer;

#[derive(Clone, Copy)]
pub struct Input {
    pub keys: u8,
    pub dt: f32, // seconds
    pub keys2: u8,
}

impl Input {
    pub fn left(&self) -> bool {
        self.keys & 1 != 0
    }
    pub fn right(&self) -> bool {
        self.keys & 2 != 0
    }
    pub fn up(&self) -> bool {
        self.keys & 4 != 0
    }
    pub fn down(&self) -> bool {
        self.keys & 8 != 0
    }
    pub fn thrust(&self) -> bool {
        self.keys & 16 != 0
    }
    pub fn fire(&self) -> bool {
        self.keys & 32 != 0
    }
    pub fn restart(&self) -> bool {
        self.keys & 64 != 0
    }
    pub fn brake(&self) -> bool {
        self.keys & 128 != 0
    }
    // Second mask.
    pub fn camera(&self) -> bool {
        self.keys2 & 1 != 0
    }
    pub fn strafe_left(&self) -> bool {
        self.keys2 & 2 != 0
    }
    pub fn strafe_right(&self) -> bool {
        self.keys2 & 4 != 0
    }
    pub fn less(&self) -> bool {
        self.keys2 & 8 != 0
    }
    pub fn more(&self) -> bool {
        self.keys2 & 16 != 0
    }
    // O: the onslaught mode of the world example (key mask bit 0x2000).
    pub fn onslaught(&self) -> bool {
        self.keys2 & 32 != 0
    }
    // T: organic towns on / off in the world example (key mask bit 0x4000).
    pub fn organic(&self) -> bool {
        self.keys2 & 64 != 0
    }
}

pub struct Host {
    pub width: i32,
    pub height: i32,
}

impl Host {
    // Writes the 8-byte header and flushes.
    pub fn new(width: i32, height: i32) -> Host {
        let mut header = [0u8; 8];
        header[0] = 70; // F
        header[1] = 65; // A
        header[2] = 78; // N
        header[3] = 71; // G
        let w = (width as u16).to_le_bytes();
        let h = (height as u16).to_le_bytes();
        header[4] = w[0];
        header[5] = w[1];
        header[6] = h[0];
        header[7] = h[1];
        let mut out = std::io::stdout();
        let r = out.write_all(&header);
        if r.is_ok() {
            let _ = out.flush();
        }
        Host { width: width, height: height }
    }

    // Blocks for the next input; None on EOF or error.
    pub fn poll(&mut self) -> Option<Input> {
        let mut buf = [0u8; 4];
        let r = std::io::stdin().read_exact(&mut buf);
        if r.is_err() {
            return None;
        }
        Some(Input { keys: buf[0], dt: (buf[1] as f32) * 0.001, keys2: buf[2] })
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
