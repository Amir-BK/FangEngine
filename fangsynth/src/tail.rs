// tail - the dense part of what a place gives back of a sound, as a sound itself: noise that is there at once and from then on only fades, the highs before
// the lows. What is sent in is convolved with it (in pieces, by Fourier transform). Nothing goes round in a circle, so no tone rings on, nothing beats and
// nothing swells, which loops of delay lines all did. The noise stays the same; how it fades is given anew for every piece, so a place may change at any time.

use fang::math::{cos, exp2, sin, TWO_PI};

use crate::{BLOCK, RATE};

const N: usize = 1024; // samples of a transform
const HOP: usize = 448; // samples of a piece
const EDGE: usize = 64; // samples: fading each pitch by itself smears a piece by about this much either way, which must not spill over its ends
pub const LATE: usize = HOP + EDGE; // what comes back is this much late at least
const HALF: usize = N / 2 + 1;
const PIECES: usize = 394; // 4 s
const BANDS: usize = 24;
const GONE: f32 = 2.0e-5; // a share of the loudest: what is fainter is left out

// One way of fading. Several are heard on top of each other, in the same noise.
#[derive(Clone, Copy)]
pub struct Fade {
    pub loud: f32,  // beside what is sent in, all of it together, however long it is
    pub after: f32, // seconds
    pub long: f32,  // seconds until the lows are 60 dB down
    pub half: f32,  // Hz: this fades in half the time, what is higher much sooner (with the square, as air has it)
    pub hz: f32,    // what is left of the pitch at the start
}

pub const FADES: usize = 12;
pub const SILENT: Fade = Fade { loud: 0.0, after: 0.0, long: 1.0, half: 1000.0, hz: 1000.0 };

struct Wave {
    re: Vec<f32>,
    im: Vec<f32>,
}

fn wave(n: usize) -> Wave {
    Wave { re: vec![0.0f32; n], im: vec![0.0f32; n] }
}

pub struct Tail {
    turn: Wave,       // the circle in N steps
    noise: [Wave; 2], // left and right, one piece after the other, HALF each
    came: Wave,       // the last PIECES pieces that were sent in
    some: Vec<bool>,  // whether there is anything in one
    newest: usize,
    sent: Vec<f32>, // the piece that comes in, after the one before it
    out: Vec<f32>,  // the pairs that go out
    at: usize,      // how far both are
    work: Wave,
    sum: [Wave; 2],
    first: [usize; BANDS + 1], // the bins of a band. How loud it is goes in a straight line from its first to the next one's: a step would click
}

impl Tail {
    pub fn new() -> Tail {
        let mut turn = wave(N / 2);
        for i in 0..N / 2 {
            let a = TWO_PI * (i as f32) / (N as f32);
            turn.re[i] = cos(a);
            turn.im[i] = -sin(a);
        }
        let mut first = [0usize; BANDS + 1];
        for b in 1..=BANDS {
            // four times three bins, then ever wider
            let to = if b < 5 { 3 * b } else { (12.0 * exp2(((b - 4) as f32) * 0.27075)) as usize };
            first[b] = to.max(first[b - 1] + 1).min(HALF);
        }
        first[BANDS] = HALF;
        let mut t = Tail {
            turn,
            noise: [wave(PIECES * HALF), wave(PIECES * HALF)],
            came: wave(PIECES * HALF),
            some: vec![false; PIECES],
            newest: 0,
            sent: vec![0.0f32; N],
            out: vec![0.0f32; N],
            at: 0,
            work: wave(N),
            sum: [wave(HALF), wave(HALF)],
            first,
        };
        let mut n = 0x1D872B41u32;
        for side in 0..2 {
            for p in 0..PIECES {
                for i in 0..N {
                    n = n.wrapping_mul(1664525).wrapping_add(1013904223);
                    // evenly between -1.73 and 1.73: a strength of 1
                    t.work.re[i] = if i < HOP { ((n >> 8) as f32 / 16777216.0 - 0.5) * 3.4641016 } else { 0.0 };
                    t.work.im[i] = 0.0;
                }
                t.transform();
                for k in 0..HALF {
                    t.noise[side].re[p * HALF + k] = t.work.re[k];
                    t.noise[side].im[p * HALF + k] = t.work.im[k];
                }
            }
        }
        t
    }

    // The Fourier transform of `work`, in place.
    fn transform(&mut self) {
        let (re, im) = (&mut self.work.re, &mut self.work.im);
        let mut j = 0usize;
        for i in 1..N {
            let mut bit = N >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j |= bit;
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut half = 1;
        while half < N {
            let step = N / 2 / half;
            let mut from = 0;
            while from < N {
                for k in 0..half {
                    let (c, s) = (self.turn.re[k * step], self.turn.im[k * step]);
                    let (a, b) = (from + k, from + k + half);
                    let x = re[b] * c - im[b] * s;
                    let y = re[b] * s + im[b] * c;
                    re[b] = re[a] - x;
                    im[b] = im[a] - y;
                    re[a] += x;
                    im[a] += y;
                }
                from += 2 * half;
            }
            half *= 2;
        }
    }

    // Takes a block and gives the next pairs of what comes back.
    pub fn step(&mut self, sent: &[f32; BLOCK], fades: &[Fade; FADES], to: &mut [f32; 2 * BLOCK]) {
        for i in 0..BLOCK {
            self.sent[N - HOP + self.at + i] = sent[i];
            to[2 * i] = self.out[2 * (self.at + i)];
            to[2 * i + 1] = self.out[2 * (self.at + i) + 1];
        }
        self.at += BLOCK;
        if self.at >= HOP {
            self.at = 0;
            self.piece(fades);
        }
    }

    fn piece(&mut self, fades: &[Fade; FADES]) {
        let mut some = false;
        for i in 0..N {
            let v = self.sent[i];
            some = some || v.abs() > 1.0e-7;
            self.work.re[i] = v;
            self.work.im[i] = 0.0;
        }
        for i in 0..N - HOP {
            self.sent[i] = self.sent[HOP + i];
        }
        self.newest = (self.newest + 1) % PIECES;
        self.some[self.newest] = some;
        if some {
            self.transform();
            let at = self.newest * HALF;
            for k in 0..HALF {
                self.came.re[at + k] = self.work.re[k];
                self.came.im[at + k] = self.work.im[k];
            }
        }
        for side in 0..2 {
            for k in 0..HALF {
                self.sum[side].re[k] = 0.0;
                self.sum[side].im[k] = 0.0;
            }
        }
        // how loud each band of each fade is now, and what of it is left a piece later
        let mut loud = [[0.0f32; BANDS + 1]; FADES];
        let mut keep = [[0.0f32; BANDS + 1]; FADES];
        let mut begins = [0usize; FADES];
        let mut most = 0.0f32;
        let piece = (HOP as f32) / (RATE as f32);
        for f in 0..FADES {
            let w = fades[f];
            if !(w.loud > 1.0e-5) {
                continue;
            }
            let long = w.long.max(0.05);
            begins[f] = ((w.after / piece - 0.5).max(0.0) as usize).min(PIECES);
            let whole = w.loud * (13.815511 / (long * (RATE as f32))).sqrt();
            for b in 0..=BANDS {
                let hz = (self.first[b] as f32) * (RATE as f32) / (N as f32);
                loud[f][b] = whole / (1.0 + (hz / w.hz) * (hz / w.hz)).sqrt();
                keep[f][b] = exp2(-9.965784 * piece * (1.0 + (hz / w.half) * (hz / w.half)) / long);
            }
            most = most.max(loud[f][0]);
        }
        for p in 0..PIECES {
            let mut now = [0.0f32; BANDS + 1];
            let mut bands = 0;
            let mut more = false;
            for f in 0..FADES {
                if loud[f][0] <= most * GONE {
                    continue;
                }
                more = true;
                if p < begins[f] {
                    continue;
                }
                for b in 0..=BANDS {
                    now[b] += loud[f][b];
                    loud[f][b] *= keep[f][b];
                }
            }
            if !more {
                break;
            }
            for b in 0..BANDS {
                if now[b] > most * GONE {
                    bands = b + 1;
                }
            }
            let from = (self.newest + PIECES - p) % PIECES;
            if !self.some[from] {
                continue;
            }
            for b in 0..bands {
                let (lo, hi) = (self.first[b], self.first[b + 1]);
                let g = now[b];
                let more = (now[b + 1] - g) / ((hi - lo) as f32);
                let xr = &self.came.re[from * HALF + lo..from * HALF + hi];
                let xi = &self.came.im[from * HALF + lo..from * HALF + hi];
                for side in 0..2 {
                    let nr = &self.noise[side].re[p * HALF + lo..p * HALF + hi];
                    let ni = &self.noise[side].im[p * HALF + lo..p * HALF + hi];
                    let s = &mut self.sum[side];
                    for k in 0..hi - lo {
                        let g = g + more * (k as f32);
                        s.re[lo + k] += g * (xr[k] * nr[k] - xi[k] * ni[k]);
                        s.im[lo + k] += g * (xr[k] * ni[k] + xi[k] * nr[k]);
                    }
                }
            }
        }
        // Back: left as the real part, right as the imaginary one. (The transform once more, with the two changed over, is the way back.)
        for k in 0..HALF {
            let (lr, li, rr, ri) = (self.sum[0].re[k], self.sum[0].im[k], self.sum[1].re[k], self.sum[1].im[k]);
            let ends = k == 0 || k == N / 2;
            self.work.im[k] = if ends { lr } else { lr - ri };
            self.work.re[k] = if ends { rr } else { li + rr };
            if !ends {
                self.work.im[N - k] = lr + ri;
                self.work.re[N - k] = rr - li;
            }
        }
        self.transform();
        for i in 0..HOP {
            self.out[2 * i] = self.work.im[N - LATE + i] / (N as f32);
            self.out[2 * i + 1] = self.work.re[N - LATE + i] / (N as f32);
        }
    }

    pub fn clear(&mut self) {
        for v in self.sent.iter_mut() {
            *v = 0.0;
        }
        for v in self.out.iter_mut() {
            *v = 0.0;
        }
        for v in self.some.iter_mut() {
            *v = false;
        }
    }
}
