// digest - one number out of many, from their exact bits: what the parts of the game add themselves to for its fingerprint (fingerprint.rs), and
// what a server and its clients compare.

use fang::math::Vec3;
use survival::bag::{Cell, Entry, Stack};

// 64-bit FNV-1a taken a word at a time, with a shift so that the high bits come down.
pub struct Mix {
    h: u64,
}

impl Mix {
    pub fn new() -> Mix {
        Mix { h: 0xcbf29ce484222325 }
    }
    pub fn word(&mut self, v: u64) {
        let x = (self.h ^ v).wrapping_mul(0x100000001b3);
        self.h = x ^ (x >> 29);
    }
    pub fn int(&mut self, v: i64) {
        self.word(v as u64);
    }
    pub fn flag(&mut self, v: bool) {
        self.word(if v { 1 } else { 0 });
    }
    pub fn long(&mut self, v: f64) {
        self.word(v.to_bits());
    }
    pub fn real(&mut self, v: f32) {
        self.word(v.to_bits() as u64);
    }
    pub fn vec(&mut self, v: Vec3) {
        self.real(v.x);
        self.real(v.y);
        self.real(v.z);
    }
    pub fn cell(&mut self, c: Cell) {
        self.int(c.place as i64);
        self.int(c.x as i64);
        self.int(c.y as i64);
    }

    pub fn entry(&mut self, e: &Entry) {
        self.int(e.item as i64);
        self.int(e.count as i64);
        self.cell(Cell::of(e));
        self.flag(e.turned);
    }

    pub fn stack(&mut self, s: &Stack) {
        self.word(((s.item as u64) << 16) | (s.count as u64));
    }
    pub fn get(&self) -> u64 {
        self.h
    }
}
