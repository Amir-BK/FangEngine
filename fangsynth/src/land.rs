// land - what the place one is in gives back of a sound: single echoes (house walls, slopes, trunks) and after them a dense, fading rest.
// One for the whole mixer, however many sounds ring in it: each voice says how much of it goes in (Spot::wet), and the game says how much
// of each kind of place is about (Land). It is worked out only while something rings in it, so that without it every sample is as it was.
// Where the walls round the ear are known (Traced: rays have found what they give back), that takes the place of the house walls and the room made up here.
// The rest is noise that fades (tail.rs). It begins at once and only ever gets fainter: what comes back late and loud is heard as a swelling, not as a place.

use fang::math::{exp2, TWO_PI};

use crate::tail::{Fade, Tail, FADES, LATE, SILENT};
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
const PULSES: usize = 24;
const ROUGH: f32 = 0.012; // seconds over which a wall spreads an echo: none is smooth
const ROUGHS: usize = 4;  // and no two alike: the same echo over and over is heard as a pitch. So many ways, each for the left and the right
const RUBBLE: usize = 1024; // samples: more than ROUGH
const EASE: f32 = 0.35; // seconds in which the place changes round one who walks
const STILL: f32 = 1.0e-6; // what is fainter than this is nothing
const RINGS_ON: usize = 9 * RATE / BLOCK; // blocks without anything new after which all of it is over

const ECHOES: usize = 5; // of one kind of place

struct Echo {
    late: usize, // samples
    left: f32,
    right: f32,
}

struct Kind {
    echoes: Vec<Echo>,
    pass: f32,  // what is left of their pitch
    near: Fade, // and the dense rest: what is round one soon fades,
    far: Fade,  // and the land farther off rolls on, fainter
}

fn echo(late: f32, gain: f32, side: f32) -> Echo {
    Echo { late: ((late * (RATE as f32)) as usize).max(1).min(LINE - BLOCK - 1), left: gain * (1.0 - side).sqrt(), right: gain * (1.0 + side).sqrt() }
}

fn kinds() -> Vec<Kind> {
    let fade = |hz: f32, loud: f32, long: f32, half: f32| -> Fade { Fade { loud, after: 0.0, long, half, hz } };
    let walls = vec![echo(0.046, 0.52, -0.7), echo(0.071, 0.44, 0.8), echo(0.118, 0.38, 0.3), echo(0.163, 0.30, -0.5), echo(0.247, 0.18, 0.7)];
    let near = vec![echo(0.004, 0.42, -0.6), echo(0.007, 0.40, 0.7), echo(0.011, 0.34, 0.1), echo(0.017, 0.28, -0.8), echo(0.023, 0.24, 0.5)];
    vec![
        Kind { echoes: Vec::new(), pass: 1.0, near: fade(1500.0, 0.80, 1.0, 1200.0), far: fade(900.0, 0.55, 3.5, 1000.0) },
        Kind { echoes: Vec::new(), pass: 1.0, near: fade(3000.0, 0.55, 1.6, 3000.0), far: fade(1200.0, 0.50, 3.2, 1300.0) },
        Kind { echoes: walls, pass: through(5200.0), near: fade(5200.0, 0.90, 1.3, 3500.0), far: fade(1500.0, 0.40, 3.0, 1500.0) },
        Kind { echoes: Vec::new(), pass: 1.0, near: fade(2200.0, 0.40, 1.6, 2000.0), far: fade(1500.0, 1.10, 4.5, 1500.0) },
        Kind { echoes: near, pass: through(6500.0), near: fade(6500.0, 1.00, 0.6, 3000.0), far: SILENT },
    ]
}

// How much of a step towards a value is made in one sample by what lets `hz` through.
fn through(hz: f32) -> f32 {
    1.0 - exp2(-LOG2_E * TWO_PI * hz / (RATE as f32))
}

// Spreads an echo off a wall over a few milliseconds: some copies, each fainter, this way up or that.
struct Rough {
    late: [usize; PULSES],
    gain: [f32; PULSES],
    line: [f32; RUBBLE],
}

impl Rough {
    fn new(seed: u32) -> Rough {
        let mut r = Rough { late: [0; PULSES], gain: [0.0; PULSES], line: [0.0; RUBBLE] };
        let mut n = seed;
        let mut sum = 0.0f32;
        for i in 0..PULSES {
            n = n.wrapping_mul(1664525).wrapping_add(1013904223);
            let t = ((i as f32) + ((n >> 16) as f32) / 65536.0) / (PULSES as f32);
            r.late[i] = if i == 0 { 0 } else { ((t * ROUGH * (RATE as f32)) as usize).min(RUBBLE - 1) };
            r.gain[i] = exp2(-1.5 * t) * (if (n >> 9) & 1 == 0 || i == 0 { 1.0 } else { -1.0 });
            sum += r.gain[i] * r.gain[i];
        }
        for i in 0..PULSES {
            r.gain[i] /= sum.sqrt();
        }
        r
    }

    fn step(&mut self, at: usize, v: f32) -> f32 {
        self.line[at % RUBBLE] = v;
        let mut x = 0.0f32;
        for i in 0..PULSES {
            x += self.gain[i] * self.line[(at + RUBBLE - self.late[i]) % RUBBLE];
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
    rest: Fade,
}

const NO_ECHO: Played = Played { late: [1; TAPS], gain: [0.0; TAPS], side: [0.0; TAPS], pass: [1.0; TAPS], low: [0.0; TAPS], left: [0.0; TAPS], right: [0.0; TAPS], count: 0, rest: SILENT };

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
        // `damp` says how much sooner the highs are gone (fangecho's `sum_up`), and those are its rays' high band, about 4 kHz
        let share = (fang::math::log2(sane(t.damp, 520.0, 11000.0) / 500.0) / 4.585).max(0.05).min(0.99);
        let half = 4000.0 / (1.0 / (share * share) - 1.0).sqrt();
        p.rest = Fade { loud: LIFT_REST * sane(t.rest, 0.0, 9.0).sqrt(), after: sane(t.after, 0.0, 1.0) - (LATE as f32) / (RATE as f32), long: sane(t.long, 0.08, 4.0), half: half.max(60.0), hz: 9000.0 };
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
    kinds: Vec<Kind>,
    now: [f32; KINDS],
    guess: f32, // 0 to 1: how much of TOWN and ROOM is heard. With the walls known only the town farther off is left
    line: Vec<f32>,
    at: usize, // the sample that comes next
    low: [[[f32; 2]; ECHOES]; KINDS],
    rough: Vec<Rough>, // ROUGHS for the left, then as many for the right
    tail: Tail,
    still: usize, // blocks since something came in
}

impl Echoes {
    pub fn new() -> Echoes {
        Echoes {
            walls: [NO_ECHO; 2],
            looks: 0,
            fade: 1.0,
            kinds: kinds(),
            now: [0.0; KINDS],
            guess: 1.0,
            line: vec![0.0f32; LINE],
            at: LINE,
            low: [[[0.0; 2]; ECHOES]; KINDS],
            rough: (0..2 * ROUGHS).map(|i| Rough::new(0x5A17 + 0x69C2 * (i as u32))).collect(),
            tail: Tail::new(),
            still: RINGS_ON,
        }
    }

    // Adds to `to` (BLOCK pairs) what comes back of `sent` in the place `land`. False: nothing rings.
    pub fn add(&mut self, sent: &[f32; BLOCK], land: &Land, to: &mut [f32]) -> bool {
        let mut some = false;
        for v in sent.iter() {
            some = some || v.abs() > STILL;
        }
        if self.still >= RINGS_ON {
            self.now = land.of; // nobody hears it change
            self.guess = if land.traced.look > 0 { 0.0 } else { 1.0 };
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
        for k in 0..KINDS {
            let want = if land.of[k].is_finite() { land.of[k].max(0.0).min(1.0) } else { 0.0 };
            self.now[k] += (want - self.now[k]) * ease;
        }
        self.guess += ((if land.traced.look > 0 { 0.0 } else { 1.0 }) - self.guess) * ease;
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
        let mut fades = [SILENT; FADES];
        for k in 0..KINDS {
            fades[2 * k] = self.kinds[k].near;
            fades[2 * k].loud *= self.now[k] * if k == TOWN || k == ROOM { self.guess } else { 1.0 };
            fades[2 * k + 1] = self.kinds[k].far;
            fades[2 * k + 1].loud *= self.now[k];
        }
        for n in 0..2 {
            fades[2 * KINDS + n] = self.walls[n].rest;
            fades[2 * KINDS + n].loud *= if n == 0 { self.fade } else { 1.0 - self.fade };
        }
        let mut rest = [0.0f32; 2 * BLOCK];
        self.tail.step(sent, &fades, &mut rest);
        let faster = 1.0 / ((RATE as f32) * FADE);
        for i in 0..BLOCK {
            let at = self.at;
            self.line[at % LINE] = sent[i];
            let mut wall = [0.0f32; 2 * ROUGHS];
            for k in 0..KINDS {
                let w = self.now[k] * self.guess;
                if w < 0.001 || self.kinds[k].echoes.is_empty() {
                    continue;
                }
                let kind = &self.kinds[k];
                let low = &mut self.low[k];
                for (n, e) in kind.echoes.iter().enumerate() {
                    // (what is left of the pitch, one step for each: they are few)
                    let v = self.line[(at - e.late) % LINE];
                    let low = &mut low[n % ECHOES];
                    low[0] += (v - low[0]) * kind.pass;
                    low[1] += (low[0] - low[1]) * kind.pass;
                    wall[n % ROUGHS] += w * e.left * low[1];
                    wall[ROUGHS + n % ROUGHS] += w * e.right * low[1];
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
                    wall[k % ROUGHS] += w * p.left[k] * p.low[k];
                    wall[ROUGHS + k % ROUGHS] += w * p.right[k] * p.low[k];
                }
            }
            for n in 0..ROUGHS {
                to[2 * i] += self.rough[n].step(at, wall[n]);
                to[2 * i + 1] += self.rough[ROUGHS + n].step(at, wall[ROUGHS + n]);
            }
            to[2 * i] += rest[2 * i];
            to[2 * i + 1] += rest[2 * i + 1];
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
        for r in self.rough.iter_mut() {
            r.line = [0.0; RUBBLE];
        }
        self.low = [[[0.0; 2]; ECHOES]; KINDS];
        self.tail.clear();
    }
}
