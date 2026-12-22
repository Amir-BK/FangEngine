// Sound as numbers and as a picture, for whoever cannot hear it.

use fang::color::Color;
use fang::frame::Framebuffer;
use fang::math::{cos, exp2, log2, sin, TWO_PI};
use fangsynth::RATE;

pub const SIZE: usize = 4096; // samples in one spectrum
const HALF: usize = SIZE / 2;
pub const BANDS: usize = 8;
// Hz between the bands
const EDGES: [f32; BANDS + 1] = [30.0, 60.0, 120.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 16000.0];
pub const BAND_NAMES: [&str; BANDS] = ["30", "60", "120", "250", "500", "1k", "2k", "4k+"];

pub fn db(power: f32) -> f32 {
    3.0103 * log2(power.max(1.0e-12))
}

pub struct Fourier {
    window: Vec<f32>,
    cos: Vec<f32>,
    sin: Vec<f32>,
}

impl Fourier {
    pub fn new() -> Fourier {
        let mut f = Fourier { window: Vec::new(), cos: Vec::new(), sin: Vec::new() };
        for i in 0..SIZE {
            f.window.push(0.5 - 0.5 * cos(TWO_PI * (i as f32) / (SIZE as f32)));
        }
        for i in 0..HALF {
            f.cos.push(cos(TWO_PI * (i as f32) / (SIZE as f32)));
            f.sin.push(sin(TWO_PI * (i as f32) / (SIZE as f32)));
        }
        f
    }

    // The power in each of HALF steps of frequency of the SIZE samples from `at` on (silence past the end), so scaled that they add
    // up to the mean square of the samples.
    pub fn power(&self, s: &[f32], at: usize) -> Vec<f32> {
        let mut re = vec![0.0f32; SIZE];
        let mut im = vec![0.0f32; SIZE];
        for i in 0..SIZE {
            let mut j = 0; // the 12 bits of i the other way round
            for b in 0..12 {
                j = j * 2 + ((i >> b) & 1);
            }
            re[j] = if at + i < s.len() { s[at + i] * self.window[i] } else { 0.0 };
        }
        let mut long = 2;
        while long <= SIZE {
            let half = long / 2;
            let skip = SIZE / long;
            let mut from = 0;
            while from < SIZE {
                for k in 0..half {
                    let c = self.cos[k * skip];
                    let d = self.sin[k * skip];
                    let a = from + k;
                    let b = a + half;
                    let x = re[b] * c + im[b] * d;
                    let y = im[b] * c - re[b] * d;
                    re[b] = re[a] - x;
                    im[b] = im[a] - y;
                    re[a] += x;
                    im[a] += y;
                }
                from += long;
            }
            long *= 2;
        }
        let scale = 2.0 / (0.375 * (SIZE as f32) * (SIZE as f32));
        let mut out: Vec<f32> = Vec::new();
        for i in 0..HALF {
            out.push((re[i] * re[i] + im[i] * im[i]) * scale);
        }
        out
    }
}

pub fn hz_of(bin: usize) -> f32 {
    (bin as f32) * (RATE as f32) / (SIZE as f32)
}

// How much of a tone's power the ear takes at that frequency (the A curve, 1 at 1000 Hz).
fn ear(hz: f32) -> f32 {
    let f2 = hz * hz / 1.0e6; // in kHz, squared
    let a = 148.693636 * f2 * f2;
    let b = (f2 + 0.000424297) * (f2 + 148.693636) * ((f2 + 0.0115993) * (f2 + 0.544496)).sqrt();
    let r = a / b * 1.2589;
    r * r
}

#[derive(Clone, Copy)]
pub struct Slice {
    pub bands: [f32; BANDS], // power
    pub ear: f32,            // all of it, as the ear weighs it
}

// The mean over the samples `from` to `to`.
pub fn slice(f: &Fourier, s: &[f32], from: usize, to: usize) -> Slice {
    let mut r = Slice { bands: [0.0; BANDS], ear: 0.0 };
    let mut n = 0.0;
    let mut at = from;
    while at == from || at + SIZE <= to {
        let p = f.power(s, at);
        for i in 1..HALF {
            let hz = hz_of(i);
            r.ear += p[i] * ear(hz);
            for b in 0..BANDS {
                if hz >= EDGES[b] && hz < EDGES[b + 1] {
                    r.bands[b] += p[i];
                }
            }
        }
        n += 1.0;
        at += HALF;
    }
    for b in 0..BANDS {
        r.bands[b] /= n;
    }
    r.ear /= n;
    r
}

// How well the sound from `at` on repeats after two turns of the crank at `rpm` (give or take 5%): 1 is exactly, 0 not at all.
pub fn repeats(s: &[f32], at: usize, rpm: f32) -> f32 {
    const EVERY: usize = 6;
    let cycle = 120.0 / rpm * (RATE as f32) / (EVERY as f32);
    let long = (cycle * 2.0) as usize;
    let mut x: Vec<f32> = Vec::new();
    for i in 0..long + (cycle * 1.05) as usize + 2 {
        let mut sum = 0.0;
        for k in 0..EVERY {
            let j = at + i * EVERY + k;
            sum += if j < s.len() { s[j] } else { 0.0 };
        }
        x.push(sum);
    }
    let mut best = -1.0f32;
    for lag in (cycle * 0.95) as usize..(cycle * 1.05) as usize + 1 {
        let mut ab = 0.0;
        let mut aa = 1.0e-9;
        let mut bb = 1.0e-9;
        for i in 0..long {
            ab += x[i] * x[i + lag];
            aa += x[i] * x[i];
            bb += x[i + lag] * x[i + lag];
        }
        best = best.max(ab / (aa * bb).sqrt());
    }
    best
}

fn heat(t: f32) -> Color {
    // black, purple, orange, pale yellow
    let p: [[f32; 3]; 5] = [[4.0, 4.0, 16.0], [84.0, 18.0, 110.0], [196.0, 60.0, 78.0], [250.0, 150.0, 40.0], [252.0, 250.0, 200.0]];
    let x = t.max(0.0).min(0.999) * 4.0;
    let i = x as usize;
    let f = x - (i as f32);
    let mut c = [0u8; 3];
    for k in 0..3 {
        c[k] = (p[i][k] + (p[i + 1][k] - p[i][k]) * f) as u8;
    }
    Color { r: c[0], g: c[1], b: c[2] }
}

// Time to the right, 30 Hz to 16 kHz upwards (a grey tick on the left edge at 100, 1000 and 10000 Hz); 70 dB from black to white.
pub fn picture(f: &Fourier, s: &[f32]) -> Framebuffer {
    let w = 1000usize;
    let h = 360usize;
    let mut fb = Framebuffer::new(w as i32, h as i32);
    let octaves = log2(16000.0 / 30.0);
    for x in 0..w {
        let p = f.power(s, x * (s.len().saturating_sub(SIZE) / 64) / w * 64);
        for y in 0..h {
            let up = ((h - 1 - y) as f32) / ((h - 1) as f32);
            let hz = 30.0 * exp2(up * octaves);
            let next = hz * exp2(octaves / (h as f32));
            let a = (hz / hz_of(1)) as usize;
            let b = ((next / hz_of(1)) as usize).max(a + 1).min(HALF);
            let mut top = 0.0f32;
            for i in a..b {
                top = top.max(p[i]);
            }
            fb.set_pixel(x as i32, y as i32, heat((db(top) + 85.0) / 70.0));
        }
    }
    let ticks: [f32; 3] = [100.0, 1000.0, 10000.0];
    for i in 0..3 {
        let y = ((1.0 - log2(ticks[i] / 30.0) / octaves) * ((h - 1) as f32)) as i32;
        fb.fill_rect(0, y, 14, 2, Color { r: 220, g: 220, b: 220 });
    }
    fb
}
