// land - what the place one is in gives back of a sound: single echoes (house walls, slopes, trunks) and after them a dense, fading rest.
// One for the whole mixer, however many sounds ring in it: each voice says how much of it goes in (Spot::wet), and the game says how much
// of each kind of place is about (Land). It is worked out only while something rings in it, so that without it every sample is as it was.
// The rest is a feedback delay network, eight delay lines that feed one another through a reflection matrix (Jot's design).

use fang::math::{exp2, TWO_PI};

use crate::{BLOCK, RATE};

const LOG2_E: f32 = 1.44269504;
pub const KINDS: usize = 5;
pub const OPEN: usize = 0; // meadows and fields: hardly anything, dull and low
pub const WOODS: usize = 1; // trunks scatter it: many small answers at once, then a soft hiss
pub const TOWN: usize = 2; // house walls: a few hard slaps, soon over
pub const HILLS: usize = 3; // slopes far off: late, dull echoes and a long roll
pub const ROOM: usize = 4; // four walls: short and bright

// How much of each kind is about, each 0 to 1. All 0: nothing comes back.
#[derive(Clone, Copy)]
pub struct Land {
    pub of: [f32; KINDS],
}

pub const NOWHERE: Land = Land { of: [0.0; KINDS] };

const LINE: usize = 1 << 17; // samples: the longest echo is within 2.9 s
const WAY: usize = 1 << 13; // samples: the longest line of the network and of the smearing
const LINES: usize = 8;
const OUT: [usize; LINES] = [1867, 2383, 2917, 3511, 4093, 4787, 5419, 6151]; // out of doors: samples of each line, with no common factor
const IN: [usize; LINES] = [419, 557, 683, 811, 947, 1103, 1259, 1427]; // and in a room
const SMEAR: [usize; 4] = [347, 731, 1201, 1933]; // a slope is no wall: what comes back from it is spread out
const SMEARED: f32 = 0.62;
const EASE: f32 = 0.35; // seconds in which the place changes round one who walks
const STILL: f32 = 1.0e-6; // what is fainter than this is nothing
const RINGS_ON: usize = 9 * RATE / BLOCK; // blocks without anything new after which all of it is over

struct Echo {
    late: usize, // samples
    left: f32,
    right: f32,
}

struct Kind {
    echoes: Vec<Echo>,
    hz: f32,     // what is left of their pitch
    rest: f32,   // how loud the dense rest is,
    after: usize, // samples after the sound,
    long: f32,   // seconds until it is 60 dB down,
    damp: f32,   // Hz: above this it is gone sooner
    smear: bool,
}

fn echo(late: f32, gain: f32, side: f32) -> Echo {
    Echo { late: ((late * (RATE as f32)) as usize).max(1).min(LINE - BLOCK - 1), left: gain * (1.0 - side).sqrt(), right: gain * (1.0 + side).sqrt() }
}

fn kinds() -> Vec<Kind> {
    let mut trunks: Vec<Echo> = Vec::new();
    let mut n = 0x2545u32;
    for i in 0..26 {
        n = n.wrapping_mul(1664525).wrapping_add(1013904223);
        let a = ((n >> 16) as f32) / 65536.0;
        n = n.wrapping_mul(1664525).wrapping_add(1013904223);
        let b = ((n >> 16) as f32) / 65536.0;
        let late = 0.018 + 0.017 * ((i as f32) + a);
        trunks.push(echo(late, 0.30 * exp2(-late * 6.0) * (if i % 2 == 0 { 1.0 } else { -1.0 }), 1.7 * b - 0.85));
    }
    let samples = |s: f32| -> usize { (s * (RATE as f32)) as usize };
    vec![
        Kind { echoes: vec![echo(0.09, 0.20, -0.3), echo(0.31, 0.16, 0.5), echo(0.74, 0.10, -0.6)], hz: 900.0, rest: 0.16, after: samples(0.12), long: 1.6, damp: 900.0, smear: true },
        Kind { echoes: trunks, hz: 3200.0, rest: 0.34, after: samples(0.05), long: 1.7, damp: 2600.0, smear: true },
        Kind {
            echoes: vec![echo(0.046, 0.52, -0.7), echo(0.071, 0.44, 0.8), echo(0.118, 0.38, 0.3), echo(0.163, 0.33, -0.5), echo(0.247, 0.27, 0.7), echo(0.352, 0.20, -0.8), echo(0.49, 0.13, 0.2)],
            hz: 5200.0,
            rest: 0.30,
            after: samples(0.06),
            long: 1.25,
            damp: 3600.0,
            smear: false,
        },
        Kind { echoes: vec![echo(0.42, 0.50, 0.6), echo(0.83, 0.42, -0.7), echo(1.31, 0.33, 0.2), echo(1.87, 0.24, -0.3), echo(2.55, 0.15, 0.8)], hz: 1500.0, rest: 0.42, after: samples(0.38), long: 3.6, damp: 1300.0, smear: true },
        Kind { echoes: vec![echo(0.004, 0.42, -0.6), echo(0.007, 0.40, 0.7), echo(0.011, 0.34, 0.1), echo(0.017, 0.28, -0.8), echo(0.023, 0.24, 0.5)], hz: 6500.0, rest: 0.75, after: samples(0.008), long: 0.7, damp: 4200.0, smear: false },
    ]
}

// How much of a step towards a value is made in one sample by what lets `hz` through.
fn through(hz: f32) -> f32 {
    1.0 - exp2(-LOG2_E * TWO_PI * hz / (RATE as f32))
}

struct Net {
    of: [usize; LINES],
    lines: Vec<Vec<f32>>,
    low: [f32; LINES],
    keep: [f32; LINES],
    k: f32,
}

impl Net {
    fn new(of: [usize; LINES]) -> Net {
        Net { of: of, lines: vec![vec![0.0f32; WAY]; LINES], low: [0.0; LINES], keep: [0.0; LINES], k: 1.0 }
    }

    // `long`: seconds until it is 60 dB down; `damp`: Hz.
    fn set(&mut self, long: f32, damp: f32) {
        for i in 0..LINES {
            self.keep[i] = exp2(-9.965784 * (self.of[i] as f32) / ((RATE as f32) * long.max(0.05)));
        }
        self.k = through(damp);
    }

    fn step(&mut self, at: usize, v: f32) -> (f32, f32) {
        let mut o = [0.0f32; LINES];
        let mut sum = 0.0f32;
        for i in 0..LINES {
            let x = self.lines[i][(at + WAY - self.of[i]) % WAY];
            self.low[i] += (x - self.low[i]) * self.k;
            // the lows ring for `long`, the highs are gone sooner
            o[i] = self.keep[i] * (0.25 * x + 0.75 * self.low[i]);
            sum += o[i];
        }
        let back = v - 0.25 * sum;
        for i in 0..LINES {
            self.lines[i][at % WAY] = o[i] + back;
        }
        (0.5 * (o[0] - o[2] + o[4] - o[6]), 0.5 * (o[1] - o[3] + o[5] - o[7]))
    }

    fn clear(&mut self) {
        for l in self.lines.iter_mut() {
            for v in l.iter_mut() {
                *v = 0.0;
            }
        }
        self.low = [0.0; LINES];
    }
}

// Spreads a sharp sound out in time without colouring it.
struct Smear {
    lines: Vec<Vec<f32>>,
}

impl Smear {
    fn step(&mut self, at: usize, v: f32, more: usize) -> f32 {
        let mut x = v;
        for i in 0..SMEAR.len() {
            let old = self.lines[i][(at + WAY - SMEAR[i] - more) % WAY];
            let new = x + SMEARED * old;
            self.lines[i][at % WAY] = new;
            x = old - SMEARED * new;
        }
        x
    }
}

pub struct Echoes {
    kinds: Vec<Kind>,
    now: [f32; KINDS],
    line: Vec<f32>,
    at: usize, // the sample that comes next
    low: [[f32; 4]; KINDS],
    smears: [Smear; 2],
    out: Net,
    room: Net,
    still: usize, // blocks since something came in
    set: [f32; 2],
}

impl Echoes {
    pub fn new() -> Echoes {
        let smear = || -> Smear { Smear { lines: vec![vec![0.0f32; WAY]; SMEAR.len()] } };
        Echoes { kinds: kinds(), now: [0.0; KINDS], line: vec![0.0f32; LINE], at: LINE, low: [[0.0; 4]; KINDS], smears: [smear(), smear()], out: Net::new(OUT), room: Net::new(IN), still: RINGS_ON, set: [0.0; 2] }
    }

    // Adds to `to` (BLOCK pairs) what comes back of `sent` in the place `land`. False: nothing rings.
    pub fn add(&mut self, sent: &[f32; BLOCK], land: &Land, to: &mut [f32]) -> bool {
        let mut some = false;
        for v in sent.iter() {
            some = some || v.abs() > STILL;
        }
        if self.still >= RINGS_ON {
            self.now = land.of; // nobody hears it change
            if !some {
                return false;
            }
        }
        self.still = if some { 0 } else { self.still + 1 };
        if self.still >= RINGS_ON {
            self.clear();
            return false;
        }
        let ease = 1.0 - exp2(-LOG2_E * (BLOCK as f32) / ((RATE as f32) * EASE));
        // the network out of doors is one for all kinds: it rings as the kinds that are about do on the whole
        let (mut all, mut long, mut damp) = (0.0001f32, 0.00015f32, 0.12f32);
        for k in 0..KINDS {
            let want = if land.of[k].is_finite() { land.of[k].max(0.0).min(1.0) } else { 0.0 };
            self.now[k] += (want - self.now[k]) * ease;
            if k != ROOM {
                let w = self.now[k] * self.kinds[k].rest;
                all += w;
                long += w * self.kinds[k].long;
                damp += w * self.kinds[k].damp;
            }
        }
        let set = [long / all, damp / all];
        if (set[0] - self.set[0]).abs() > 0.002 || (set[1] - self.set[1]).abs() > 1.0 {
            self.out.set(set[0], set[1]);
            self.room.set(self.kinds[ROOM].long, self.kinds[ROOM].damp);
            self.set = set;
        }
        let mut pass = [0.0f32; KINDS];
        for k in 0..KINDS {
            pass[k] = through(self.kinds[k].hz);
        }
        for i in 0..BLOCK {
            let at = self.at;
            self.line[at % LINE] = sent[i];
            let mut hard = [0.0f32; 2]; // echoes as they are
            let mut soft = [0.0f32; 2]; // and those that are spread out
            let mut rest = 0.0f32;
            let mut room = 0.0f32;
            for k in 0..KINDS {
                let w = self.now[k];
                if w < 0.001 {
                    continue;
                }
                let kind = &self.kinds[k];
                let (mut l, mut r) = (0.0f32, 0.0f32);
                for e in &kind.echoes {
                    let v = self.line[(at - e.late) % LINE];
                    l += v * e.left;
                    r += v * e.right;
                }
                let low = &mut self.low[k];
                low[0] += (l - low[0]) * pass[k];
                low[1] += (r - low[1]) * pass[k];
                low[2] += (low[0] - low[2]) * pass[k];
                low[3] += (low[1] - low[3]) * pass[k];
                let to = if kind.smear { &mut soft } else { &mut hard };
                to[0] += w * low[2];
                to[1] += w * low[3];
                let v = w * kind.rest * self.line[(at - kind.after) % LINE];
                if k == ROOM {
                    room += v;
                } else {
                    rest += v;
                }
            }
            let l = self.smears[0].step(at, soft[0] + 0.5 * rest, 0);
            let r = self.smears[1].step(at, soft[1] + 0.5 * rest, 37);
            let a = self.out.step(at, 0.5 * (l + r) + 0.5 * rest);
            let b = self.room.step(at, room);
            to[2 * i] += hard[0] + l + a.0 + b.0;
            to[2 * i + 1] += hard[1] + r + a.1 + b.1;
            self.at = if at + 1 >= 2 * LINE { LINE } else { at + 1 };
        }
        true
    }

    fn clear(&mut self) {
        for v in self.line.iter_mut() {
            *v = 0.0;
        }
        for s in self.smears.iter_mut() {
            for l in s.lines.iter_mut() {
                for v in l.iter_mut() {
                    *v = 0.0;
                }
            }
        }
        self.low = [[0.0; 4]; KINDS];
        self.out.clear();
        self.room.clear();
    }
}
