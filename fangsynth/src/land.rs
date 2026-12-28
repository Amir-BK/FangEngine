// land - what the place one is in gives back of a sound: single echoes (house walls, slopes, trunks) and after them a dense, fading rest.
// One for the whole mixer, however many sounds ring in it: each voice says how much of it goes in (Spot::wet), and the game says how much
// of each kind of place is about (Land). It is worked out only while something rings in it, so that without it every sample is as it was.
// Where the walls round the ear are known (Traced: rays have found what they give back), that takes the place of the house walls and the room made up here.
// The rest is a feedback delay network, delay lines that feed one another through a matrix (Jot's design): eight long ones out of doors (Net), and sixteen
// for what walls give back (Room), which need care: too few or too short lines ring at single tones, and that sounds like metal.

use fang::math::{exp2, sin, TWO_PI};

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
    pub traced: Traced,
}

pub const NOWHERE: Land = Land { of: [0.0; KINDS], traced: UNKNOWN };

pub const TAPS: usize = 12;

// One echo off a wall: how late (seconds), how loud beside the sound at one metre, from which side (-1 left, 1 right) and what is left of its pitch.
#[derive(Clone, Copy)]
pub struct Tap {
    pub late: f32,
    pub gain: f32,
    pub side: f32,
    pub hz: f32,
}

// What the walls round the ear give back, as found by rays (fangecho's Answer has the same). `look`: the number of the look it comes from; 0: the walls are
// not known, and the kinds TOWN and ROOM stand for them. Only a new number is taken over, but for the sides, which follow the ear as it turns.
#[derive(Clone, Copy)]
pub struct Traced {
    pub look: u32,
    pub taps: [Tap; TAPS],
    pub count: usize,
    pub rest: f32,  // how loud all is that is no single echo, beside the sound at one metre,
    pub after: f32, // seconds until it begins
    pub long: f32,  // and until it is 60 dB down
    pub damp: f32,  // Hz: above this it is gone sooner
}

pub const UNKNOWN: Traced = Traced { look: 0, taps: [Tap { late: 0.0, gain: 0.0, side: 0.0, hz: 0.0 }; TAPS], count: 0, rest: 0.0, after: 0.0, long: 0.1, damp: 4000.0 };

// Nobody plays a game as loud as a shot is. An echo at its true strength, a hundredth of the shot, would be lost: it is played as the root of that times LIFT,
// and what is strong already, in a room, no louder than LIFT / LEVEL.
const LIFT: f32 = 2.0;
const LEVEL: f32 = 3.0;
const TOUCH: f32 = 0.008; // seconds: an echo sooner than this is fainter
const LIFT_REST: f32 = 1.8;
const FADE: f32 = 0.18; // seconds from one look to the next

const LINE: usize = 1 << 17; // samples: the longest echo is within 2.9 s
const WAY: usize = 1 << 13; // samples: the longest line of the network and of the smearing
const LINES: usize = 8;
const OUT: [usize; LINES] = [1867, 2383, 2917, 3511, 4093, 4787, 5419, 6151]; // out of doors: samples of each line, with no common factor
const MANY: usize = 16;
// Between walls. All of them together are over half a second: that many tones lie so close that none is heard by itself.
const IN: [usize; MANY] = [701, 787, 883, 991, 1117, 1249, 1409, 1579, 1777, 1987, 2237, 2503, 2819, 3163, 3557, 3989];
const ROUND: f32 = 1921.8; // their mean
// Signs, a bit for each line: such that neither side is a row of the matrix (it would play one line's copy by itself), and the two have nothing in common.
const LEFT: u32 = 0x7888;
const RIGHT: u32 = 0xC60A;
const DRIFT: f32 = 7.0; // samples: each line grows and shrinks by this, slowly, so that no tone stays where it is
const SPREAD: [[usize; 4]; 2] = [[61, 107, 173, 271], [67, 113, 167, 283]]; // what goes in is spread out first, left and right apart
const ROUGH: [[usize; 4]; 2] = [[29, 67, 109, 173], [31, 61, 127, 163]]; // and a wall is not smooth: its echo is no copy of the sound
const ROUGHLY: f32 = 0.5;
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
        Kind { echoes: vec![echo(0.004, 0.42, -0.6), echo(0.007, 0.40, 0.7), echo(0.011, 0.34, 0.1), echo(0.017, 0.28, -0.8), echo(0.023, 0.24, 0.5)], hz: 6500.0, rest: 0.62, after: samples(0.008), long: 0.7, damp: 4200.0, smear: false },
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

// The dense rest between walls. What goes in at 1 comes out about as loud on each side, however long it rings.
struct Room {
    lines: Vec<Vec<f32>>,
    low: [f32; MANY],
    keep: [f32; MANY],
    high: [f32; MANY], // the share of the highs that one round leaves
    k: [f32; MANY],
    late: [f32; MANY],  // how long each line is now, in samples,
    more: [f32; MANY],  // and what it gains with each sample
    phase: [f32; MANY], // 0 to 1: where its drift is
    put: f32,
    spread: [Smear; 2],
}

impl Room {
    fn new(long: f32, damp: f32) -> Room {
        let mut late = [0.0f32; MANY];
        let mut phase = [0.0f32; MANY];
        for i in 0..MANY {
            late[i] = IN[i] as f32;
            phase[i] = ((i * 7) % MANY) as f32 / (MANY as f32);
        }
        let zero = [0.0f32; MANY];
        let spread = [Smear::new(SPREAD[0], ROUGHLY), Smear::new(SPREAD[1], ROUGHLY)];
        let mut r = Room { lines: vec![vec![0.0f32; WAY]; MANY], low: zero, keep: zero, high: zero, k: zero, late, more: zero, phase, put: 0.0, spread };
        r.set(long, damp);
        r
    }

    // `long`: seconds until it is 60 dB down; `damp`: Hz.
    fn set(&mut self, long: f32, damp: f32) {
        let long = long.max(0.05);
        for i in 0..MANY {
            // A long line is gone through less often: each round takes more, so that all of them fade alike, at every pitch.
            let share = (IN[i] as f32) / 943.0;
            self.keep[i] = exp2(-9.965784 * (IN[i] as f32) / ((RATE as f32) * long));
            self.high[i] = exp2(-2.0 * share);
            self.k[i] = through(damp / share.sqrt());
        }
        // what goes round adds up: the longer it rings, the less is put in
        let g = exp2(-2.0 * 9.965784 * ROUND / ((RATE as f32) * long));
        self.put = 0.5 * ((1.0 - g) / g).sqrt();
    }

    // Once a block: where the lines drift to.
    fn drift(&mut self) {
        for i in 0..MANY {
            let turns = 0.31 + 0.053 * (i as f32); // a second
            self.phase[i] = (self.phase[i] + turns * (BLOCK as f32) / (RATE as f32)).fract();
            let to = (IN[i] as f32) + DRIFT * sin(self.phase[i] * TWO_PI);
            self.more[i] = (to - self.late[i]) / (BLOCK as f32);
        }
    }

    fn step(&mut self, at: usize, v: f32) -> (f32, f32) {
        let sent = [self.spread[0].step(at, v * self.put, 0), self.spread[1].step(at, v * self.put, 0)];
        let mut o = [0.0f32; MANY];
        let (mut l, mut r) = (0.0f32, 0.0f32);
        for i in 0..MANY {
            self.late[i] += self.more[i];
            let whole = self.late[i] as usize;
            let part = self.late[i] - whole as f32;
            let line = &self.lines[i];
            let a = line[(at + 2 * WAY - whole) % WAY];
            let b = line[(at + 2 * WAY - whole - 1) % WAY];
            let x = a + (b - a) * part;
            self.low[i] += (x - self.low[i]) * self.k[i];
            o[i] = self.keep[i] * (self.high[i] * x + (1.0 - self.high[i]) * self.low[i]);
            l += if (LEFT >> i) & 1 == 0 { o[i] } else { -o[i] };
            r += if (RIGHT >> i) & 1 == 0 { o[i] } else { -o[i] };
        }
        // Everything goes everywhere (Hadamard's matrix, by sums and differences).
        let mut half = 1;
        while half < MANY {
            for i in 0..MANY {
                if i & half == 0 {
                    let (a, b) = (o[i], o[i + half]);
                    o[i] = a + b;
                    o[i + half] = a - b;
                }
            }
            half *= 2;
        }
        for i in 0..MANY {
            let j = (i * 5 + 3) % MANY; // moved about: the matrix twice over would give each line itself back
            self.lines[i][at % WAY] = 0.25 * o[j] + if (LEFT >> i) & 1 == 0 { sent[i & 1] } else { -sent[i & 1] };
        }
        (0.5 * l, 0.5 * r)
    }

    fn clear(&mut self) {
        for l in self.lines.iter_mut() {
            for v in l.iter_mut() {
                *v = 0.0;
            }
        }
        self.low = [0.0; MANY];
        for s in self.spread.iter_mut() {
            s.clear();
        }
    }
}

// Spreads a sharp sound out in time without colouring it.
struct Smear {
    of: [usize; 4],
    by: f32,
    lines: Vec<Vec<f32>>,
}

impl Smear {
    fn new(of: [usize; 4], by: f32) -> Smear {
        Smear { of, by, lines: vec![vec![0.0f32; WAY]; 4] }
    }

    fn clear(&mut self) {
        for l in self.lines.iter_mut() {
            for v in l.iter_mut() {
                *v = 0.0;
            }
        }
    }

    fn step(&mut self, at: usize, v: f32, more: usize) -> f32 {
        let mut x = v;
        for i in 0..4 {
            let old = self.lines[i][(at + WAY - self.of[i] - more) % WAY];
            let new = x + self.by * old;
            self.lines[i][at % WAY] = new;
            x = old - self.by * new;
        }
        x
    }
}

// The echoes of one look, as they are played.
#[derive(Clone, Copy)]
struct Played {
    late: [usize; TAPS],
    gain: [f32; TAPS],
    side: [f32; TAPS],
    pass: [f32; TAPS],
    low: [f32; TAPS],
    left: [f32; TAPS],
    right: [f32; TAPS],
    count: usize,
    rest: f32,
    after: usize,
}

const NO_ECHO: Played = Played { late: [1; TAPS], gain: [0.0; TAPS], side: [0.0; TAPS], pass: [1.0; TAPS], low: [0.0; TAPS], left: [0.0; TAPS], right: [0.0; TAPS], count: 0, rest: 0.0, after: 1 };

fn sane(v: f32, lo: f32, hi: f32) -> f32 {
    if v.is_finite() { v.max(lo).min(hi) } else { lo }
}

fn samples_of(late: f32) -> usize {
    ((sane(late, 0.0, 2.8) * (RATE as f32)) as usize).max(1).min(LINE - BLOCK - 1)
}

impl Played {
    fn new(t: &Traced) -> Played {
        let mut p = NO_ECHO;
        p.count = t.count.min(TAPS);
        for i in 0..p.count {
            let e = t.taps[i];
            p.late[i] = samples_of(e.late);
            let g = sane(e.gain, 0.0, 4.0).sqrt();
            // (the wall one leans on gives no echo, it only colours what one hears)
            p.gain[i] = LIFT * g / (1.0 + LEVEL * g) * (sane(e.late, 0.0, 1.0) / TOUCH).min(1.0);
            p.side[i] = sane(e.side, -1.0, 1.0);
            p.pass[i] = through(sane(e.hz, 100.0, 16000.0));
        }
        p.turn();
        p.rest = LIFT_REST * sane(t.rest, 0.0, 9.0).sqrt();
        p.after = samples_of(t.after);
        p
    }

    fn turn(&mut self) {
        for i in 0..TAPS {
            self.left[i] = self.gain[i] * (1.0 - self.side[i]).max(0.0).sqrt();
            self.right[i] = self.gain[i] * (1.0 + self.side[i]).max(0.0).sqrt();
        }
    }
}

pub struct Echoes {
    walls: [Played; 2], // the look that fades in, and the one before it
    looks: u32,         // the first one's number
    fade: f32,          // 0 to 1: how far in it is
    rings: [f32; 2],    // `long` and `damp` of the room, as they are now
    kinds: Vec<Kind>,
    now: [f32; KINDS],
    line: Vec<f32>,
    at: usize, // the sample that comes next
    low: [[f32; 4]; KINDS],
    smears: [Smear; 2],
    rough: [Smear; 2],
    out: Net,
    room: Room,
    still: usize, // blocks since something came in
    set: [f32; 2],
}

impl Echoes {
    pub fn new() -> Echoes {
        Echoes { walls: [NO_ECHO; 2], looks: 0, fade: 1.0, rings: [0.7, 4200.0], kinds: kinds(), now: [0.0; KINDS], line: vec![0.0f32; LINE], at: LINE, low: [[0.0; 4]; KINDS], smears: [Smear::new(SMEAR, SMEARED), Smear::new(SMEAR, SMEARED)], rough: [Smear::new(ROUGH[0], ROUGHLY), Smear::new(ROUGH[1], ROUGHLY)], out: Net::new(OUT), room: Room::new(0.7, 4200.0), still: RINGS_ON, set: [0.0; 2] }
    }

    // Adds to `to` (BLOCK pairs) what comes back of `sent` in the place `land`. False: nothing rings.
    pub fn add(&mut self, sent: &[f32; BLOCK], land: &Land, to: &mut [f32]) -> bool {
        let mut some = false;
        for v in sent.iter() {
            some = some || v.abs() > STILL;
        }
        if self.still >= RINGS_ON {
            self.now = land.of; // nobody hears it change
            for k in [TOWN, ROOM] {
                self.now[k] = if land.traced.look > 0 { 0.0 } else { land.of[k] };
            }
            self.look(&land.traced);
            self.fade = 1.0;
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
            let known = land.traced.look > 0 && (k == TOWN || k == ROOM);
            let want = if land.of[k].is_finite() && !known { land.of[k].max(0.0).min(1.0) } else { 0.0 };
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
            self.set = set;
        }
        if self.fade >= 1.0 && land.traced.look != self.looks {
            self.look(&land.traced);
            self.fade = 0.0;
        } else if land.traced.look == self.looks {
            for i in 0..self.walls[0].count {
                let e = &mut self.walls[0].side[i];
                *e += (sane(land.traced.taps[i].side, -1.0, 1.0) - *e) * 0.25;
            }
            self.walls[0].turn();
        }
        let ring = if land.traced.look > 0 { [sane(land.traced.long, 0.08, 4.0), sane(land.traced.damp, 300.0, 14000.0)] } else { [self.kinds[ROOM].long, self.kinds[ROOM].damp] };
        if ring != self.rings {
            for i in 0..2 {
                let step = ring[i] - self.rings[i];
                self.rings[i] = if step.abs() < 0.001 * ring[i] { ring[i] } else { self.rings[i] + step * ease };
            }
            self.room.set(self.rings[0], self.rings[1]);
        }
        let faster = 1.0 / ((RATE as f32) * FADE);
        let mut pass = [0.0f32; KINDS];
        for k in 0..KINDS {
            pass[k] = through(self.kinds[k].hz);
        }
        self.room.drift();
        for i in 0..BLOCK {
            let at = self.at;
            self.line[at % LINE] = sent[i];
            let mut hard = [0.0f32; 2]; // echoes as they are
            let mut wall = [0.0f32; 2]; // those off the walls the rays have found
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
            self.fade = (self.fade + faster).min(1.0);
            for n in 0..2 {
                let w = if n == 0 { self.fade } else { 1.0 - self.fade };
                if w <= 0.0 {
                    continue;
                }
                let p = &mut self.walls[n];
                for k in 0..p.count {
                    p.low[k] += (self.line[(at - p.late[k]) % LINE] - p.low[k]) * p.pass[k];
                    wall[0] += w * p.left[k] * p.low[k];
                    wall[1] += w * p.right[k] * p.low[k];
                }
                if p.rest > 0.0 {
                    room += w * p.rest * self.line[(at - p.after) % LINE];
                }
            }
            let l = self.smears[0].step(at, soft[0] + 0.5 * rest, 0);
            let r = self.smears[1].step(at, soft[1] + 0.5 * rest, 37);
            hard[0] += self.rough[0].step(at, wall[0], 0);
            hard[1] += self.rough[1].step(at, wall[1], 0);
            let a = self.out.step(at, 0.5 * (l + r) + 0.5 * rest);
            let b = self.room.step(at, room);
            to[2 * i] += hard[0] + l + a.0 + b.0;
            to[2 * i + 1] += hard[1] + r + a.1 + b.1;
            self.at = if at + 1 >= 2 * LINE { LINE } else { at + 1 };
        }
        true
    }

    fn look(&mut self, t: &Traced) {
        self.walls[1] = self.walls[0];
        self.walls[0] = if t.look > 0 { Played::new(t) } else { NO_ECHO };
        self.looks = t.look;
    }

    fn clear(&mut self) {
        for p in self.walls.iter_mut() {
            p.low = [0.0; TAPS];
        }
        for v in self.line.iter_mut() {
            *v = 0.0;
        }
        for s in self.smears.iter_mut() {
            s.clear();
        }
        for s in self.rough.iter_mut() {
            s.clear();
        }
        self.low = [[0.0; 4]; KINDS];
        self.out.clear();
        self.room.clear();
    }
}
