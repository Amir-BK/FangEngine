// A Voice is one playing copy of a patch: its inputs, its knobs, and what its blocks remember. It runs the patch's operations over
// BLOCK samples at a time. Every random number comes from the seeds in the patch, so a voice always gives the same samples.

use fang::math::{clamp, exp2, log2, sin, tan, tanh, TWO_PI};
use fang::rng::Rng;

use crate::patch::{Fun, Kind, Op, Patch, Preset, MAX_CONTROLS};
use crate::{BLOCK, RATE};

const RATE_F: f32 = RATE as f32;
const BLOCK_F: f32 = BLOCK as f32;
const LOG2_E: f32 = 1.44269504;

const LINE: usize = 4096; // samples a tube can hold: 20 m there and back at 450 m/s
const MAX_CYLINDERS: usize = 16;
const GRAINS: usize = 8;

// The two shapes of a firing, soft and hard, over SHAPE_LONG times the width.
const SHAPE_STEPS: usize = 64;
const SHAPE_LONG: usize = 12;
const SHAPE: usize = SHAPE_STEPS * SHAPE_LONG;

#[derive(Clone, Copy)]
struct Cylinder {
    since: f32,  // how far it is past its own firing, in cycles
    size: f32,   // of the last firing
    wide: f32,   // the same: how much longer than usual it is
    late: f32,   // the same: cycles
    own: f32,    // what sets this cylinder apart, -1 to 1
    pipe: f32,   // its own length of pipe, 0 to 1
}

#[derive(Clone, Copy)]
struct Grain {
    left: f32, // samples to go
    long: f32,
    loud: f32,
    hz: f32,
    low: f32, // its low-pass
    phase: f32,
}

// What a block remembers. One shape for every kind: only a few fields are used by each.
struct State {
    rng: Rng,
    phase: f32,
    a: f32,
    b: f32,
    c: [f32; 3], // the filter's coefficients at the end of the last piece
    fresh: bool,
    line: Vec<f32>,
    at: usize,
    cylinders: Vec<Cylinder>,
    grains: Vec<Grain>,
}

pub struct Voice {
    wanted: Vec<f32>, // the inputs as the game set them
    inputs: Vec<f32>, // and eased
    eased: bool,
    knobs: Vec<f32>,
    was: Vec<f32>, // the controls at the start of the piece
    now: Vec<f32>, // and at its end
    sounds: Vec<f32>,
    states: Vec<State>,
    soft: Vec<f32>,
    hard: Vec<f32>,
    out: usize,
    left: usize, // samples of the last piece that nobody has had yet
    first: bool,
}

fn exp(x: f32) -> f32 {
    exp2(x * LOG2_E)
}

fn wrap(x: f32) -> f32 {
    x - x.floor()
}

// Rounds off the corner of a wave that jumps by 2 upwards at phase 0, so that it does not ring with false tones.
fn corner(p: f32, step: f32) -> f32 {
    if p < step {
        let t = p / step;
        return t + t - t * t - 1.0;
    }
    if p > 1.0 - step {
        let t = (p - 1.0) / step;
        return t * t + t + t + 1.0;
    }
    0.0
}

fn quiet(x: f32) -> f32 {
    // a number that has all but died away is slow to calculate with
    if x.abs() < 1.0e-20 {
        0.0
    } else {
        x
    }
}

// Where cylinder number `i` in the firing order fires (a share of the cycle) and on which side it is (1 or 2).
fn firing(i: usize, n: usize, layout: usize) -> (f32, usize) {
    let even = (i as f32) / (n as f32);
    match layout {
        1 => {
            // 1-8-4-3-6-5-7-2 with the odd ones on one side: even together, a limp on each side
            const SIDES: [usize; 8] = [1, 2, 2, 1, 2, 1, 1, 2];
            (even, if n == 8 { SIDES[i] } else { 1 + i % 2 })
        }
        2 => (if i % 2 == 1 { even + 0.125 / (n as f32) } else { even }, 1), // 45 degrees between two that share a crank pin
        _ => (even, 1),
    }
}

impl State {
    fn new(kind: Kind, seed: u32) -> State {
        let mut rng = Rng::new(seed);
        let mut line: Vec<f32> = Vec::new();
        let mut cylinders: Vec<Cylinder> = Vec::new();
        let mut grains: Vec<Grain> = Vec::new();
        if kind == Kind::Tube {
            line = vec![0.0f32; LINE];
        }
        if kind == Kind::Engine {
            for _ in 0..MAX_CYLINDERS {
                let own = rng.range(-1.0, 1.0);
                let pipe = rng.next_f32();
                cylinders.push(Cylinder { since: 0.9, size: 0.0, wide: 1.0, late: 0.0, own: own, pipe: pipe });
            }
        }
        if kind == Kind::Grains {
            for _ in 0..GRAINS {
                grains.push(Grain { left: 0.0, long: 1.0, loud: 0.0, hz: 0.0, low: 0.0, phase: 0.0 });
            }
        }
        State { rng: rng, phase: 0.0, a: 0.0, b: 0.0, c: [0.0; 3], fresh: true, line: line, at: 0, cylinders: cylinders, grains: grains }
    }

    // A filter whose cut-off may move at any speed (Zavalishin's state variable filter).
    fn filter(&mut self, kind: Kind, listen: &[f32], to: &mut [f32], hz: f32, q: f32) {
        let g = tan(3.14159265 * clamp(hz, 10.0, 19000.0) / RATE_F);
        let k = 1.0 / clamp(q, 0.3, 50.0);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let end = [a1, g * a1, g * g * a1];
        if self.fresh {
            self.c = end;
            self.fresh = false;
        }
        let mut c = self.c;
        let d = [(end[0] - c[0]) / BLOCK_F, (end[1] - c[1]) / BLOCK_F, (end[2] - c[2]) / BLOCK_F];
        let mut s1 = self.a;
        let mut s2 = self.b;
        for i in 0..BLOCK {
            c[0] += d[0];
            c[1] += d[1];
            c[2] += d[2];
            let x = listen[i];
            let v3 = x - s2;
            let v1 = c[0] * s1 + c[1] * v3;
            let v2 = s2 + c[1] * s1 + c[2] * v3;
            s1 = 2.0 * v1 - s1;
            s2 = 2.0 * v2 - s2;
            to[i] = match kind {
                Kind::Lowpass => v2,
                Kind::Bandpass => k * v1,
                _ => x - k * v1 - v2,
            };
        }
        self.a = quiet(s1);
        self.b = quiet(s2);
        self.c = end;
    }

    // The engine: every cylinder gives a pulse when its turn comes in the cycle of two turns of the crank.
    fn engine(&mut self, to: &mut [f32], was: &[f32; MAX_CONTROLS], now: &[f32; MAX_CONTROLS], soft: &[f32], hard: &[f32]) {
        let n = clamp(now[2] + 0.5, 1.0, MAX_CYLINDERS as f32) as usize;
        let layout = clamp(now[3] + 0.5, 0.0, 3.0) as usize;
        let bank = clamp(now[4] + 0.5, 0.0, 2.0) as usize;
        let uneven = clamp(now[5], 0.0, 1.0);
        let load = clamp(now[1], 0.0, 1.0);
        let pop = clamp(now[8], 0.0, 1.0);
        let sharp = clamp(now[9], 0.0, 1.0);
        let step0 = was[0].max(0.0) / 120.0 / RATE_F; // cycles a sample
        let step1 = now[0].max(0.0) / 120.0 / RATE_F;
        let second = step1 * RATE_F; // cycles a second
        // A pulse lasts some degrees of the crank and some time; an open throttle makes it shorter and harder.
        let width = 0.0125 * (1.4 - 0.6 * load) + 0.0002 * second;
        let gas = clamp(now[6], 0.0, 10.0) / 450.0 * second;
        let mut count = 0;
        let mut places = [0.0f32; MAX_CYLINDERS];
        let mut which = [0usize; MAX_CYLINDERS];
        for i in 0..n {
            let (at, side) = firing(i, n, layout);
            if bank == 0 || side == bank {
                places[count] = at + now[7] + gas * self.cylinders[i].pipe;
                which[count] = i;
                count += 1;
            }
        }
        for s in 0..BLOCK {
            let t = ((s + 1) as f32) / BLOCK_F;
            self.phase = wrap(self.phase + step0 + (step1 - step0) * t);
            let mut sum = 0.0;
            for k in 0..count {
                let c = &mut self.cylinders[which[k]];
                let since = wrap(self.phase - places[k] - c.late);
                if since < c.since - 0.5 {
                    // it fires
                    let r1 = self.rng.range(-1.0, 1.0);
                    let r2 = self.rng.range(-1.0, 1.0);
                    let r3 = self.rng.next_f32();
                    let r4 = self.rng.next_f32();
                    c.size = (0.15 + 0.85 * load) * (1.0 + uneven * (0.3 * c.own + 0.45 * r1)).max(0.1);
                    c.wide = 1.0 + uneven * 0.3 * r2;
                    c.late = uneven * 0.006 * (1.0 + r2);
                    if r3 < 0.1 * uneven * (1.0 - load) {
                        c.size *= 0.25; // it hardly burns
                    }
                    if r3 < 0.35 * pop {
                        c.size = 0.8 + 1.8 * r4 * pop; // what was left unburnt goes off in the pipe
                        c.wide = 0.5 + 0.5 * r4;
                    }
                }
                c.since = since;
                let u = since / (width * c.wide) * (SHAPE_STEPS as f32);
                if u < (SHAPE - 2) as f32 {
                    let j = u as usize;
                    let f = u - (j as f32);
                    let a = soft[j] + (hard[j] - soft[j]) * sharp;
                    let b = soft[j + 1] + (hard[j + 1] - soft[j + 1]) * sharp;
                    sum += c.size * (a + (b - a) * f);
                }
                if since < 0.25 {
                    // and then the piston pushes the rest out
                    let y = since * 4.0;
                    sum += 0.5 * c.size * y * (1.0 - y);
                }
            }
            to[s] = sum;
        }
    }

    fn tube(&mut self, listen: &[f32], to: &mut [f32], was: &[f32; MAX_CONTROLS], now: &[f32; MAX_CONTROLS]) {
        let long0 = clamp(2.0 * was[0] / was[3].max(50.0) * RATE_F, 2.0, (LINE - 2) as f32);
        let long1 = clamp(2.0 * now[0] / now[3].max(50.0) * RATE_F, 2.0, (LINE - 2) as f32);
        let back = clamp(now[1], 0.0, 0.95);
        let keep = exp(-TWO_PI * clamp(now[2], 20.0, 19000.0) / RATE_F);
        for i in 0..BLOCK {
            let long = long0 + (long1 - long0) * ((i + 1) as f32) / BLOCK_F;
            let whole = long as usize;
            let f = long - (whole as f32);
            let x0 = self.line[(self.at + LINE - whole) % LINE];
            let x1 = self.line[(self.at + LINE - whole - 1) % LINE];
            let echo = x0 + (x1 - x0) * f;
            // the open end sends the wave back upside down and keeps the highest part of it
            self.a = echo + (self.a - echo) * keep;
            let y = listen[i] - back * self.a;
            self.line[self.at] = quiet(y);
            self.at = (self.at + 1) % LINE;
            to[i] = y;
        }
        self.a = quiet(self.a);
    }

    fn grains(&mut self, to: &mut [f32], now: &[f32; MAX_CONTROLS]) {
        for i in 0..BLOCK {
            to[i] = 0.0;
        }
        if self.rng.next_f32() < now[0] * BLOCK_F / RATE_F {
            let r1 = self.rng.range(-1.0, 1.0);
            let r2 = self.rng.range(-1.0, 1.0);
            let loud = self.rng.range(0.5, 1.0);
            let spread = clamp(now[2], 0.0, 1.0);
            let long = (now[3] * (1.0 + spread * r2) * RATE_F).max(16.0);
            self.grains[self.at] = Grain { left: long, long: long, loud: loud, hz: now[1] * (1.0 + spread * r1), low: 0.0, phase: 0.0 };
            self.at = (self.at + 1) % GRAINS;
        }
        for k in 0..GRAINS {
            let g = &mut self.grains[k];
            if g.left <= 0.0 {
                continue;
            }
            let keep = exp(-TWO_PI * clamp(g.hz, 20.0, 19000.0) / RATE_F);
            for i in 0..BLOCK {
                if g.left <= 0.0 {
                    break;
                }
                let rise = ((g.long - g.left) / 44.0).min(1.0); // a millisecond
                let fall = g.left / g.long;
                let x = self.rng.range(-1.0, 1.0);
                g.low = x + (g.low - x) * keep;
                let thud = 70.0 + 110.0 * fall * fall;
                g.phase = wrap(g.phase + thud / RATE_F);
                to[i] += g.loud * rise * fall * (g.low + now[4] * sin(g.phase * TWO_PI));
                g.left -= 1.0;
            }
        }
    }

    // One rise and fall. `at` counts the samples since the voice began.
    fn envelope(&mut self, to: &mut [f32], now: &[f32; MAX_CONTROLS]) {
        let from = now[0].max(0.0) * RATE_F;
        let up = now[1].max(0.0) * RATE_F;
        let top = from + up + now[2].max(0.0) * RATE_F;
        let keep = exp(-6.9078 / (now[3].max(0.0005) * RATE_F));
        for i in 0..BLOCK {
            let t = (self.at + i) as f32;
            if t < from {
                self.a = 0.0;
            } else if t < from + up {
                self.a = (t - from) / up;
            } else if t <= top {
                self.a = 1.0;
            } else {
                self.a *= keep;
            }
            to[i] = self.a;
        }
        self.a = quiet(self.a);
        self.at = (self.at + BLOCK).min(1 << 23);
    }

    fn run(&mut self, kind: Kind, listen: &[f32], to: &mut [f32], was: &[f32; MAX_CONTROLS], now: &[f32; MAX_CONTROLS], soft: &[f32], hard: &[f32]) {
        match kind {
            Kind::Sine => {
                for i in 0..BLOCK {
                    let hz = was[0] + (now[0] - was[0]) * ((i + 1) as f32) / BLOCK_F;
                    to[i] = sin(self.phase * TWO_PI);
                    self.phase = wrap(self.phase + hz / RATE_F);
                }
            }
            Kind::Saw => {
                for i in 0..BLOCK {
                    let step = clamp((was[0] + (now[0] - was[0]) * ((i + 1) as f32) / BLOCK_F) / RATE_F, 1.0e-6, 0.45);
                    to[i] = 2.0 * self.phase - 1.0 - corner(self.phase, step);
                    self.phase = wrap(self.phase + step);
                }
            }
            Kind::Pulse => {
                for i in 0..BLOCK {
                    let t = ((i + 1) as f32) / BLOCK_F;
                    let step = clamp((was[0] + (now[0] - was[0]) * t) / RATE_F, 1.0e-6, 0.45);
                    let width = clamp(was[1] + (now[1] - was[1]) * t, 0.01, 0.99);
                    let flat = if self.phase < width { 1.0 } else { -1.0 };
                    to[i] = flat + corner(self.phase, step) - corner(wrap(self.phase - width), step);
                    self.phase = wrap(self.phase + step);
                }
            }
            Kind::Noise => {
                for i in 0..BLOCK {
                    to[i] = self.rng.range(-1.0, 1.0);
                }
            }
            Kind::Drift | Kind::Clock | Kind::Chance => {} // controls: see Voice::piece
            Kind::Envelope => self.envelope(to, now),
            Kind::Lowpass | Kind::Highpass | Kind::Bandpass => self.filter(kind, listen, to, now[0], now[1]),
            Kind::Tube => self.tube(listen, to, was, now),
            Kind::Drive => {
                let amount = now[0].max(0.01);
                for i in 0..BLOCK {
                    to[i] = tanh(listen[i] * amount) / amount;
                }
            }
            Kind::Limiter => {
                let at = now[0].max(0.001);
                for i in 0..BLOCK {
                    let level = listen[i].abs();
                    // 5 ms up, 300 ms down
                    self.a += (level - self.a) * if level > self.a { 0.0045 } else { 0.000076 };
                    let turn = if self.a > at { (at + (self.a - at) * 0.1) / self.a } else { 1.0 };
                    to[i] = listen[i] * turn;
                }
                self.a = quiet(self.a);
            }
            Kind::Grains => self.grains(to, now),
            Kind::Engine => self.engine(to, was, now, soft, hard),
        }
    }
}

fn work(fun: Fun, a: f32, b: f32) -> f32 {
    match fun {
        Fun::Add => a + b,
        Fun::Sub => a - b,
        Fun::Mul => a * b,
        Fun::Div => {
            if b == 0.0 {
                0.0
            } else {
                a / b
            }
        }
        Fun::Min => a.min(b),
        Fun::Max => a.max(b),
        Fun::Pow => {
            if a <= 0.0 {
                0.0
            } else {
                exp2(log2(a) * b)
            }
        }
    }
}

impl Voice {
    // A voice of `patch`, with the knobs of `preset` or else as the patch has them.
    pub fn new(patch: &Patch, preset: Option<&Preset>) -> Voice {
        Voice::varied(patch, preset, 0)
    }

    // The same with other random numbers for every `other` but 0, so that two of a kind do not move together.
    pub fn varied(patch: &Patch, preset: Option<&Preset>, other: u32) -> Voice {
        let mut inputs: Vec<f32> = Vec::new();
        for p in &patch.inputs {
            inputs.push(p.start);
        }
        let mut knobs: Vec<f32> = Vec::new();
        for p in &patch.knobs {
            knobs.push(p.start);
        }
        if let Some(q) = preset {
            for s in &q.settings {
                knobs[s.knob] = s.value;
            }
        }
        let mut states: Vec<State> = Vec::new();
        let mut has_engine = false;
        for op in &patch.ops {
            if let Op::Block { kind, state, .. } = op {
                if matches!(kind, Kind::Engine) {
                    has_engine = true;
                }
                states.push(State::new(*kind, patch.seeds[*state].wrapping_add(other.wrapping_mul(7919))));
            }
        }
        let mut soft: Vec<f32> = Vec::new();
        let mut hard: Vec<f32> = Vec::new();
        if has_engine {
            soft.reserve(SHAPE);
            hard.reserve(SHAPE);
            for i in 0..SHAPE {
                let u = (i as f32) / (SHAPE_STEPS as f32);
                soft.push(u * exp(1.0 - u));
                hard.push(1.35 * (1.0 - exp(-12.0 * u)) * exp(-u));
            }
        }
        Voice {
            wanted: inputs.clone(),
            inputs: inputs,
            eased: false,
            knobs: knobs,
            was: vec![0.0f32; patch.controls],
            now: vec![0.0f32; patch.controls],
            sounds: vec![0.0f32; patch.sounds * BLOCK],
            states: states,
            soft: soft,
            hard: hard,
            out: patch.out,
            left: 0,
            first: true,
        }
    }

    // What the game says now. Out of range is held at the range's end. The first values count at once, later ones are eased towards.
    pub fn set(&mut self, patch: &Patch, input: usize, value: f32) {
        let p = &patch.inputs[input];
        self.wanted[input] = if value.is_finite() { clamp(value, p.low, p.high) } else { p.start };
        if !self.eased {
            self.inputs[input] = self.wanted[input];
        }
    }

    pub fn turn(&mut self, patch: &Patch, knob: usize, value: f32) {
        let p = &patch.knobs[knob];
        self.knobs[knob] = if value.is_finite() { clamp(value, p.low, p.high) } else { p.start };
    }

    // Listens to one step (Patch::listen) instead of `out`.
    pub fn alone(&mut self, sound: usize) {
        self.out = sound;
    }

    fn piece(&mut self, patch: &Patch) {
        for i in 0..self.inputs.len() {
            let smooth = patch.inputs[i].smooth;
            let part = if smooth > 0.0 { 1.0 - exp(-BLOCK_F / (RATE_F * smooth)) } else { 1.0 };
            self.inputs[i] += (self.wanted[i] - self.inputs[i]) * part;
        }
        self.eased = true;
        std::mem::swap(&mut self.was, &mut self.now);
        for op in &patch.ops {
            match *op {
                Op::Number { to, value } => self.now[to] = value,
                Op::Input { to, which } => self.now[to] = self.inputs[which],
                Op::Knob { to, which } => self.now[to] = self.knobs[which],
                Op::Control { to, fun, a, b } => self.now[to] = work(fun, self.now[a], self.now[b]),
                Op::Block { to, kind: Kind::Drift, state, controls, .. } => {
                    let s = &mut self.states[state];
                    let keep = exp(-BLOCK_F / (RATE_F * self.now[controls[0]].max(0.001)));
                    let r = s.rng.range(-1.0, 1.0);
                    s.a = s.a * keep + r * (1.0 - keep);
                    // the slower it is the smaller it gets: brought back to a third on the average
                    self.now[to] = s.a * 0.5774 * ((1.0 + keep) / (1.0 - keep)).sqrt();
                }
                Op::Block { to, kind: Kind::Clock, state, .. } => {
                    let s = &mut self.states[state];
                    s.at = (s.at + BLOCK).min(1 << 23);
                    self.now[to] = (s.at as f32) / RATE_F;
                }
                Op::Block { to, kind: Kind::Chance, state, controls, .. } => {
                    let s = &mut self.states[state];
                    if s.fresh {
                        s.fresh = false;
                        s.a = s.rng.next_f32();
                    }
                    self.now[to] = self.now[controls[0]] + (self.now[controls[1]] - self.now[controls[0]]) * s.a;
                }
                _ => {}
            }
        }
        if self.first {
            for i in 0..self.now.len() {
                self.was[i] = self.now[i];
            }
            self.first = false;
        }
        for op in &patch.ops {
            match *op {
                Op::Line { to, from } => {
                    let a = self.was[from];
                    let d = (self.now[from] - a) / BLOCK_F;
                    for i in 0..BLOCK {
                        self.sounds[to * BLOCK + i] = a + d * ((i + 1) as f32);
                    }
                }
                Op::Sound { to, fun, a, b } => {
                    // a step only listens to steps before it
                    let (before, rest) = self.sounds.split_at_mut(to * BLOCK);
                    let x = &before[a * BLOCK..a * BLOCK + BLOCK];
                    let y = &before[b * BLOCK..b * BLOCK + BLOCK];
                    let z = &mut rest[..BLOCK];
                    match fun {
                        Fun::Add => {
                            for i in 0..BLOCK {
                                z[i] = x[i] + y[i];
                            }
                        }
                        Fun::Mul => {
                            for i in 0..BLOCK {
                                z[i] = x[i] * y[i];
                            }
                        }
                        _ => {
                            for i in 0..BLOCK {
                                z[i] = work(fun, x[i], y[i]);
                            }
                        }
                    }
                }
                Op::Block { to, kind, state, listen, controls, count } => {
                    if kind.slow() {
                        continue;
                    }
                    let mut was = [0.0f32; MAX_CONTROLS];
                    let mut now = [0.0f32; MAX_CONTROLS];
                    for i in 0..count {
                        was[i] = self.was[controls[i]];
                        now[i] = self.now[controls[i]];
                    }
                    let (before, rest) = self.sounds.split_at_mut(to * BLOCK);
                    let empty: [f32; BLOCK] = [0.0; BLOCK];
                    let x: &[f32] = if before.len() >= (listen + 1) * BLOCK { &before[listen * BLOCK..listen * BLOCK + BLOCK] } else { &empty };
                    self.states[state].run(kind, x, &mut rest[..BLOCK], &was, &now, &self.soft, &self.hard);
                }
                _ => {}
            }
        }
        self.left = BLOCK;
    }

    // What the place round it hears of the block that `render` gave last (a line `sent = ...`). Without such a line: false, and it is the sound itself.
    pub fn sent(&self, patch: &Patch, to: &mut [f32; BLOCK]) -> bool {
        match patch.sent {
            Some(s) => {
                to.copy_from_slice(&self.sounds[s * BLOCK..s * BLOCK + BLOCK]);
                true
            }
            None => false,
        }
    }

    // The next samples, as many as `to` holds, 1.0 being full scale. The inputs may be set before every call.
    pub fn render(&mut self, patch: &Patch, to: &mut [f32]) {
        let mut done = 0;
        while done < to.len() {
            if self.left == 0 {
                self.piece(patch);
            }
            let n = self.left.min(to.len() - done);
            let from = self.out * BLOCK + BLOCK - self.left;
            to[done..done + n].copy_from_slice(&self.sounds[from..from + n]);
            self.left -= n;
            done += n;
        }
    }
}
