// mix - several voices as one stereo sound. The game says every frame what is to be heard now (a list of Heard) and the mixer does the
// rest: a key that is new starts a voice and fades it in, one that is gone fades out, and everything in between moves smoothly. The
// same lists at the same samples give the same sound. A patch that is played once (`once` in the patch) begins at full loudness and is over
// by itself, counted in samples; its key stays in the list as long as it rings, and one that leaves early fades. `place` turns where something is into how it is heard.

use fang::math::{exp2, log2, Vec3, TWO_PI};

use crate::patch::{Patch, Preset};
use crate::voice::Voice;
use crate::{BLOCK, RATE};

pub const MAX_INPUTS: usize = 6;
#[cfg(not(target_arch = "wasm32"))]
pub const MAX_VOICES: usize = 48; // more than this at once are not started (Mixer::dropped counts them)
#[cfg(target_arch = "wasm32")]
pub const MAX_VOICES: usize = 20; // fewer in a single-threaded browser frame
const LOG2_E: f32 = 1.44269504;
const FADE_IN: f32 = 0.12; // seconds
const FADE_OUT: f32 = 0.25;
const EASE: f32 = 0.03; // seconds in which loudness, side and muffling follow
const CEILING: f32 = 0.85; // of full scale: louder than this is turned down
const RECOVER: f32 = 0.3; // seconds until it is turned up again
const SOUND_SPEED: f32 = 343.0; // m/s
const OPEN_HZ: f32 = 18000.0; // what is close by loses nothing that can be heard
const HALF_AT: f32 = 160.0; // metres of air that halve the highest pitch that comes through
const FAINT: f32 = 0.05; // of its loudness: what is left of a loud thing at the end of its reach
const GONE: f32 = 1.4; // times its reach: there nothing is left of it

// How something is heard: its loudness, its side (-1 left, 1 right) and the pitch above which it is muffled.
#[derive(Clone, Copy)]
pub struct Spot {
    pub gain: f32,
    pub side: f32,
    pub hz: f32,
}

pub const HERE: Spot = Spot { gain: 1.0, side: 0.0, hz: OPEN_HZ };

// Something `at` metres from the ear, which has its right-hand side towards `right` (a unit vector). It is as loud as its patch within
// `near` metres and falls off as distance does; the closer it is, the less it sits on one side.
pub fn place(at: Vec3, right: Vec3, near: f32) -> Spot {
    let near = near.max(0.1);
    let d = at.length();
    if !d.is_finite() {
        return Spot { gain: 0.0, side: 0.0, hz: OPEN_HZ };
    }
    let side = at.dot(right) / (d + near);
    Spot { gain: near / d.max(near), side: side.max(-1.0).min(1.0), hz: OPEN_HZ / (1.0 + d / HALF_AT) }
}

// What `place`'s loudness is to be multiplied by for something far louder than a loudspeaker can be, a shot or a blast. Close by it is only as loud
// as the rest, so falling off as distance does it would be lost at a few hundred metres, where in truth it is still the loudest thing about.
// Up to `from` metres nothing changes; from there it falls off just so much more slowly that FAINT of it is left at `reach`, and it is
// gone at GONE times that. Never less than `place` has it before `reach`.
pub fn carry(d: f32, near: f32, from: f32, reach: f32) -> f32 {
    let near = near.max(0.1);
    let from = from.max(near);
    if !d.is_finite() || d <= from {
        return 1.0;
    }
    if !(reach > from) || d >= reach * GONE {
        return 0.0;
    }
    let power = (log2(near / from / FAINT) / log2(reach / from)).max(0.0).min(1.0);
    let ends = ((reach * GONE - d) / (reach * (GONE - 1.0))).min(1.0);
    exp2((1.0 - power) * log2(d / from)) * ends
}

// The factor on every pitch of something at `at` that moves by `motion` m/s seen from the ear: above 1 while it comes nearer.
pub fn doppler(at: Vec3, motion: Vec3) -> f32 {
    let d = at.length();
    if !(d > 1.0) || !d.is_finite() {
        return 1.0;
    }
    let away = at.dot(motion) / d;
    if !away.is_finite() {
        return 1.0;
    }
    SOUND_SPEED / (SOUND_SPEED + away.max(-150.0).min(150.0))
}

// One thing that is heard this frame. The key says which it is from frame to frame.
#[derive(Clone, Copy)]
pub struct Heard {
    pub key: u32,
    pub patch: usize,  // the number Mixer::add gave
    pub preset: usize, // of that patch
    pub spot: Spot,
    pub inputs: [f32; MAX_INPUTS], // in the patch's order; the rest is ignored
}

struct Bus {
    key: u32,
    patch: usize,
    preset: usize,
    voice: Voice,
    want: Spot,
    now: Spot,
    fade: f32,
    leaving: bool,
    played: usize, // samples, of a patch that is played once
    over: bool,    // and it is through: silent until its key is gone
    low: [f32; 2],
}

pub struct Mixer {
    patches: Vec<Patch>,
    presets: Vec<Vec<Preset>>,
    buses: Vec<Bus>,
    pub volume: f32,
    loud: f32, // what the ceiling measures
    piece: Vec<f32>, // the last BLOCK, left and right in turn
    left: usize, // pairs of it that nobody has had yet
    pub dropped: usize, // how often there was no voice for something new
}

fn part(seconds: f32) -> f32 {
    1.0 - exp2(-LOG2_E * (BLOCK as f32) / ((RATE as f32) * seconds))
}

fn toward(v: f32, to: f32, by: f32) -> f32 {
    if v < to {
        to.min(v + by)
    } else {
        to.max(v - by)
    }
}

fn sane(s: Spot) -> Spot {
    let ok = s.gain.is_finite() && s.side.is_finite() && s.hz.is_finite();
    if ok {
        Spot { gain: s.gain.max(0.0).min(4.0), side: s.side.max(-1.0).min(1.0), hz: s.hz.max(60.0).min(OPEN_HZ) }
    } else {
        Spot { gain: 0.0, side: 0.0, hz: OPEN_HZ }
    }
}

// The two loudspeakers for a side: equal power, and 1 each in the middle.
fn sides(side: f32) -> (f32, f32) {
    ((1.0 - side).sqrt(), (1.0 + side).sqrt())
}

impl Mixer {
    pub fn new() -> Mixer {
        Mixer { patches: Vec::new(), presets: Vec::new(), buses: Vec::new(), volume: 1.0, loud: 0.0, piece: vec![0.0f32; 2 * BLOCK], left: 0, dropped: 0 }
    }

    // A patch that may be heard, with its presets; returns its number.
    pub fn add(&mut self, patch: Patch, presets: Vec<Preset>) -> usize {
        self.patches.push(patch);
        self.presets.push(presets);
        self.patches.len() - 1
    }

    pub fn voices(&self) -> usize {
        self.buses.len()
    }

    // What is heard from now on.
    pub fn hear(&mut self, list: &[Heard]) {
        for b in self.buses.iter_mut() {
            b.leaving = true;
        }
        for h in list {
            if h.patch >= self.patches.len() {
                continue;
            }
            let mut at = self.buses.len();
            for i in 0..self.buses.len() {
                let b = &self.buses[i];
                if b.key == h.key && b.patch == h.patch && b.preset == h.preset {
                    at = i;
                }
            }
            let p = &self.patches[h.patch];
            if at == self.buses.len() {
                if at >= MAX_VOICES {
                    self.dropped += 1;
                    continue;
                }
                let all = &self.presets[h.patch];
                let preset = if h.preset < all.len() { Some(&all[h.preset]) } else { None };
                let spot = sane(h.spot);
                self.buses.push(Bus { key: h.key, patch: h.patch, preset: h.preset, voice: Voice::varied(p, preset, h.key), want: spot, now: spot, fade: if p.once > 0.0 { 1.0 } else { 0.0 }, leaving: false, played: 0, over: false, low: [0.0; 2] });
            }
            let b = &mut self.buses[at];
            b.leaving = false;
            b.want = sane(h.spot);
            for i in 0..p.inputs.len().min(MAX_INPUTS) {
                b.voice.set(p, i, h.inputs[i]);
            }
        }
    }

    fn block(&mut self) {
        for v in self.piece.iter_mut() {
            *v = 0.0;
        }
        let ease = part(EASE);
        let step = (BLOCK as f32) / (RATE as f32);
        let mut mono = [0.0f32; BLOCK];
        for b in self.buses.iter_mut() {
            if b.over {
                continue;
            }
            let (l0, r0) = sides(b.now.side);
            let g0 = b.now.gain * b.fade;
            b.now.gain += (b.want.gain - b.now.gain) * ease;
            b.now.side += (b.want.side - b.now.side) * ease;
            b.now.hz += (b.want.hz - b.now.hz) * ease;
            let once = (self.patches[b.patch].once * (RATE as f32)) as usize; // its length in samples, 0 of one that is held
            b.played = (b.played + BLOCK).min(1 << 30);
            b.over = once > 0 && b.played >= once;
            b.fade = if b.over {
                0.0
            } else if b.leaving {
                toward(b.fade, 0.0, step / FADE_OUT)
            } else {
                toward(b.fade, 1.0, step / FADE_IN)
            };
            let (l1, r1) = sides(b.now.side);
            let g1 = b.now.gain * b.fade;
            b.voice.render(&self.patches[b.patch], &mut mono);
            // two gentle low-passes for what the air takes
            let k = 1.0 - exp2(-LOG2_E * TWO_PI * b.now.hz / (RATE as f32));
            let (l0, r0, l1, r1) = (l0 * g0, r0 * g0, l1 * g1, r1 * g1);
            for i in 0..BLOCK {
                b.low[0] += (mono[i] - b.low[0]) * k;
                b.low[1] += (b.low[0] - b.low[1]) * k;
                let t = ((i + 1) as f32) / (BLOCK as f32);
                self.piece[2 * i] += b.low[1] * (l0 + (l1 - l0) * t);
                self.piece[2 * i + 1] += b.low[1] * (r0 + (r1 - r0) * t);
            }
            for v in b.low.iter_mut() {
                if v.abs() < 1.0e-20 || !v.is_finite() {
                    *v = 0.0;
                }
            }
        }
        let mut i = 0;
        while i < self.buses.len() {
            if self.buses[i].leaving && (self.buses[i].over || self.buses[i].fade <= 0.0) {
                self.buses.remove(i);
            } else {
                i += 1;
            }
        }
        // both sides are turned down together, at once, and come back slowly
        let back = 1.0 / (RECOVER * (RATE as f32));
        for i in 0..BLOCK {
            let l = self.piece[2 * i] * self.volume;
            let r = self.piece[2 * i + 1] * self.volume;
            let peak = l.abs().max(r.abs());
            if peak > self.loud {
                self.loud = peak;
            } else {
                self.loud += (peak - self.loud) * back;
            }
            let g = if self.loud > CEILING { CEILING / self.loud } else { 1.0 };
            self.piece[2 * i] = l * g;
            self.piece[2 * i + 1] = r * g;
        }
        self.left = BLOCK;
    }

    // The next samples, left and right in turn; `to` holds an even number.
    pub fn render(&mut self, to: &mut [i16]) {
        let pairs = to.len() / 2;
        for n in 0..pairs {
            if self.left == 0 {
                self.block();
            }
            let at = 2 * (BLOCK - self.left);
            for s in 0..2 {
                let v = self.piece[at + s] * 32767.0;
                to[2 * n + s] = if v.is_finite() { v.max(-32767.0).min(32767.0) as i16 } else { 0 };
            }
            self.left -= 1;
        }
    }
}
