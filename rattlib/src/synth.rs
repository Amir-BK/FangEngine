// The synthesiser: tones, the ready sounds, lines of notes, and what is measured of the samples. Mono, 16-bit, RATE samples a
// second. Sines are fang::math's and every sum is done in one order, so the samples are the same in every build.

use fang::math::{sin, TWO_PI};
use fang::rng::Rng;

pub const RATE: u32 = 44100;
const RATE_F: f32 = 44100.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Wave {
    Sine,
    Square,
    Saw,
    Triangle,
    Noise, // random values; freq is how many new ones a second, so a low one is a dull rumble and a high one a hiss
}

// A sound as plain numbers. Make one with Tone::new and change what differs.
#[derive(Clone, Copy, PartialEq)]
pub struct Tone {
    pub wave: Wave,
    pub freq: f32,     // Hz at the start, 20 to 20000
    pub slide_to: f32, // Hz at the end, reached in a straight line; 0: it stays at freq
    pub length: f32,   // seconds, up to 10
    pub attack: f32,   // seconds to rise from silence
    pub fade: f32,     // seconds to fall to silence at the end
    pub volume: f32,   // 0 to 1; 0.3 leaves room for several sounds at once
}

impl Tone {
    pub fn new(wave: Wave, freq: f32, length: f32) -> Tone {
        Tone { wave: wave, freq: freq, slide_to: 0.0, length: length, attack: 0.005, fade: length * 0.5, volume: 0.3 }
    }
}

// The longest sound that is made or loaded: five minutes.
pub const MAX_SAMPLES: usize = 300 * 44100;
pub const MAX_TONE_SECONDS: f32 = 10.0;
const MAX_MUSIC_SECONDS: f32 = 120.0;

// The number of samples of `seconds`.
fn samples_of(seconds: f32) -> usize {
    (seconds.max(0.0).min(300.0) * RATE_F + 0.5) as usize
}

// `tone` added to `out` from sample `at` on (out grows as needed). The numbers are inside their ranges (see App::sound).
fn add_tone(out: &mut Vec<f32>, at: usize, tone: &Tone, rng: &mut Rng) {
    let n = samples_of(tone.length);
    while out.len() < at + n {
        out.push(0.0);
    }
    let end = if tone.slide_to > 0.0 { tone.slide_to } else { tone.freq };
    let attack = samples_of(tone.attack).max(1) as f32;
    let fade = samples_of(tone.fade).max(1) as f32;
    let mut phase = 0.0f32; // in waves
    let mut held = rng.range(-1.0, 1.0); // noise
    for i in 0..n {
        let f = tone.freq + (end - tone.freq) * ((i as f32) / (n as f32));
        let v = match tone.wave {
            Wave::Sine => sin(phase * TWO_PI),
            Wave::Square => {
                if phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Wave::Saw => 2.0 * phase - 1.0,
            Wave::Triangle => {
                if phase < 0.5 {
                    4.0 * phase - 1.0
                } else {
                    3.0 - 4.0 * phase
                }
            }
            Wave::Noise => held,
        };
        let rise = ((i as f32) / attack).min(1.0);
        let fall = (((n - i) as f32) / fade).min(1.0);
        out[at + i] += v * rise * fall * tone.volume;
        phase += f / RATE_F;
        if phase >= 1.0 {
            phase -= phase.floor();
            held = rng.range(-1.0, 1.0);
        }
    }
}

fn quantize(mix: &[f32]) -> Vec<i16> {
    let mut out: Vec<i16> = Vec::new();
    for i in 0..mix.len() {
        out.push((mix[i] * 32767.0).max(-32767.0).min(32767.0) as i16);
    }
    out
}

// The samples of one tone.
pub fn render(tone: &Tone) -> Vec<i16> {
    let mut mix: Vec<f32> = Vec::new();
    let mut rng = Rng::new(7); // the sound's own numbers, never the program's: adding a sound changes nothing else
    add_tone(&mut mix, 0, tone, &mut rng);
    quantize(&mix)
}

// ---- the ready sounds ----

pub const READY: [&str; 10] = ["jump", "coin", "hit", "shoot", "explosion", "click", "win", "lose", "bounce", "powerup"];

fn part(out: &mut Vec<f32>, rng: &mut Rng, start: f32, wave: Wave, freq: f32, slide_to: f32, length: f32, fade: f32, volume: f32) {
    let tone = Tone { wave: wave, freq: freq, slide_to: slide_to, length: length, attack: 0.003, fade: fade, volume: volume };
    add_tone(out, samples_of(start), &tone, rng);
}

// The samples of READY[which].
pub fn ready(which: usize) -> Vec<i16> {
    let mut m: Vec<f32> = Vec::new();
    let mut r = Rng::new(11);
    match which {
        0 => part(&mut m, &mut r, 0.0, Wave::Square, 240.0, 660.0, 0.17, 0.07, 0.22),
        1 => {
            part(&mut m, &mut r, 0.0, Wave::Square, 988.0, 0.0, 0.07, 0.005, 0.2);
            part(&mut m, &mut r, 0.07, Wave::Square, 1319.0, 0.0, 0.28, 0.24, 0.2);
        }
        2 => {
            part(&mut m, &mut r, 0.0, Wave::Noise, 4000.0, 700.0, 0.12, 0.1, 0.22);
            part(&mut m, &mut r, 0.0, Wave::Triangle, 220.0, 60.0, 0.14, 0.08, 0.26);
        }
        3 => part(&mut m, &mut r, 0.0, Wave::Saw, 1300.0, 220.0, 0.15, 0.09, 0.25),
        4 => {
            part(&mut m, &mut r, 0.0, Wave::Noise, 6000.0, 300.0, 0.9, 0.8, 0.3);
            part(&mut m, &mut r, 0.0, Wave::Sine, 110.0, 35.0, 0.6, 0.45, 0.22);
        }
        5 => part(&mut m, &mut r, 0.0, Wave::Triangle, 1600.0, 0.0, 0.03, 0.02, 0.3),
        6 => {
            part(&mut m, &mut r, 0.0, Wave::Square, 523.0, 0.0, 0.11, 0.02, 0.2);
            part(&mut m, &mut r, 0.11, Wave::Square, 659.0, 0.0, 0.11, 0.02, 0.2);
            part(&mut m, &mut r, 0.22, Wave::Square, 784.0, 0.0, 0.11, 0.02, 0.2);
            part(&mut m, &mut r, 0.33, Wave::Square, 1047.0, 0.0, 0.42, 0.3, 0.2);
        }
        7 => {
            part(&mut m, &mut r, 0.0, Wave::Triangle, 392.0, 0.0, 0.18, 0.03, 0.32);
            part(&mut m, &mut r, 0.18, Wave::Triangle, 311.0, 0.0, 0.18, 0.03, 0.32);
            part(&mut m, &mut r, 0.36, Wave::Triangle, 262.0, 190.0, 0.5, 0.3, 0.32);
        }
        8 => part(&mut m, &mut r, 0.0, Wave::Triangle, 330.0, 520.0, 0.07, 0.04, 0.32),
        _ => {
            part(&mut m, &mut r, 0.0, Wave::Square, 330.0, 660.0, 0.12, 0.02, 0.18);
            part(&mut m, &mut r, 0.12, Wave::Square, 440.0, 880.0, 0.12, 0.02, 0.18);
            part(&mut m, &mut r, 0.24, Wave::Square, 660.0, 1320.0, 0.2, 0.1, 0.18);
        }
    }
    quantize(&m)
}

// ---- a line of notes ----

// Hz of C to B in the fourth octave.
const OCTAVE4: [f32; 12] = [261.626, 277.183, 293.665, 311.127, 329.628, 349.228, 369.994, 391.995, 415.305, 440.0, 466.164, 493.883];

// "C4", "F#3", "Bb5" as Hz.
fn note_hz(word: &str) -> Option<f32> {
    let b = word.as_bytes();
    if b.len() < 2 || b.len() > 3 {
        return None;
    }
    let mut semitone: i32 = match b[0] {
        b'C' | b'c' => 0,
        b'D' | b'd' => 2,
        b'E' | b'e' => 4,
        b'F' | b'f' => 5,
        b'G' | b'g' => 7,
        b'A' | b'a' => 9,
        b'B' | b'b' => 11,
        _ => return None,
    };
    if b.len() == 3 {
        if b[1] == b'#' {
            semitone += 1;
        } else if b[1] == b'b' {
            semitone -= 1;
        } else {
            return None;
        }
    }
    let digit = b[b.len() - 1];
    if digit < b'0' || digit > b'8' {
        return None;
    }
    let mut octave = (digit - b'0') as i32;
    if semitone < 0 {
        semitone += 12;
        octave -= 1;
    }
    if semitone > 11 {
        semitone -= 12;
        octave += 1;
    }
    let mut hz = OCTAVE4[semitone as usize];
    while octave > 4 {
        hz *= 2.0;
        octave -= 1;
    }
    while octave < 4 {
        hz *= 0.5;
        octave += 1;
    }
    Some(hz)
}

// A line of notes as samples. Words with blanks between them: a note ("C4", "F#3", "Bb5"), "." or "-" for a rest, either with
// ":N" for N beats; "|" is ignored. `beat` is seconds. The result is exactly as long as the beats, so that loops stay in time.
pub fn notes(wave: Wave, beat: f32, line: &str) -> Result<Vec<i16>, String> {
    if !(beat >= 0.02 && beat <= 4.0) {
        return Err(format!("the beat is {} seconds; it is from 0.02 to 4", beat));
    }
    let mut mix: Vec<f32> = Vec::new();
    let mut rng = Rng::new(13);
    let mut beats: u32 = 0;
    for word in line.split_whitespace() {
        if word == "|" {
            continue;
        }
        let mut name = word;
        let mut long: u32 = 1;
        if let Some(colon) = word.find(':') {
            name = &word[..colon];
            long = match word[colon + 1..].parse::<u32>() {
                Ok(n) if n >= 1 && n <= 64 => n,
                _ => return Err(format!("\"{}\": the number of beats after \":\" is from 1 to 64", word)),
            };
        }
        let start = (beats as f32) * beat;
        beats += long;
        let length = (long as f32) * beat;
        if (beats as f32) * beat > MAX_MUSIC_SECONDS {
            return Err(format!("the notes are longer than {} seconds", MAX_MUSIC_SECONDS));
        }
        if name == "." || name == "-" {
            continue;
        }
        let hz = match note_hz(name) {
            Some(h) => h,
            None => return Err(format!("\"{}\" is not a note: expected a letter A to G, # or b, an octave 0 to 8 (C4, F#3, Bb5), or \".\" for a rest", word)),
        };
        let tone = Tone { wave: wave, freq: hz, slide_to: 0.0, length: length, attack: 0.005, fade: (length * 0.3).min(0.05), volume: 0.2 };
        add_tone(&mut mix, samples_of(start), &tone, &mut rng);
    }
    if beats == 0 {
        return Err("there are no notes in the line".to_string());
    }
    let total = samples_of((beats as f32) * beat);
    while mix.len() < total {
        mix.push(0.0);
    }
    mix.truncate(total);
    Ok(quantize(&mix))
}

// ---- what the samples are like ----

#[derive(Clone, Copy, PartialEq)]
pub enum Pitch {
    None,  // too few waves to tell
    Noise, // no steady wave
    Hz(i32, i32), // near the start and near the end
}

#[derive(Clone, Copy)]
pub struct Measure {
    pub peak: i32,     // the largest sample, either way: 0 to 32768
    pub loudness: i32, // the root of the mean square of the loudest 50 ms
    pub pitch: Pitch,
}

fn root(v: u64) -> u64 {
    let mut r = (v as f64).sqrt() as u64;
    while r * r > v {
        r -= 1;
    }
    while (r + 1) * (r + 1) <= v {
        r += 1;
    }
    r
}

const CROSSINGS: usize = 9;

// The frequency of up to CROSSINGS upward zero crossings (positions in samples), or that they are not regular.
fn pitch_of(at: &[f32]) -> Pitch {
    if at.len() < 3 {
        return Pitch::None;
    }
    let mut change = 0.0f32;
    let mut sum = 0.0f32;
    for i in 1..at.len() {
        let d = at[i] - at[i - 1];
        sum += d;
        if i >= 2 {
            change += (d - (at[i - 1] - at[i - 2])).abs();
        }
    }
    let mean = sum / ((at.len() - 1) as f32);
    if change / ((at.len() - 2) as f32) > mean * 0.25 {
        return Pitch::Noise;
    }
    let hz = (RATE_F / mean + 0.5) as i32;
    Pitch::Hz(hz, hz)
}

pub fn measure(s: &[i16]) -> Measure {
    const WINDOW: usize = 2205; // 50 ms
    let mut peak = 0i32;
    let mut loudest = 0u64;
    let mut at = 0;
    while at < s.len() {
        let end = (at + WINDOW).min(s.len());
        let mut sum = 0u64;
        for i in at..end {
            let v = s[i] as i32;
            peak = peak.max(v.abs());
            sum += (v * v) as u64;
        }
        // a short last piece counts as a whole window, unless it is all there is
        let n = if at == 0 { end - at } else { WINDOW };
        loudest = loudest.max(sum / (n as u64));
        at = end;
    }
    let mut first: Vec<f32> = Vec::new();
    let mut last: Vec<f32> = Vec::new();
    for i in 1..s.len() {
        let a = s[i - 1] as i32;
        let b = s[i] as i32;
        if a < 0 && b >= 0 {
            let p = ((i - 1) as f32) + ((-a) as f32) / ((b - a) as f32);
            if first.len() < CROSSINGS {
                first.push(p);
            }
            if last.len() == CROSSINGS {
                last.remove(0);
            }
            last.push(p);
        }
    }
    let pitch = match (pitch_of(&first), pitch_of(&last)) {
        (Pitch::Noise, _) => Pitch::Noise,
        (Pitch::Hz(a, _), Pitch::Hz(b, _)) => Pitch::Hz(a, b),
        (Pitch::Hz(a, _), _) => Pitch::Hz(a, a),
        _ => Pitch::None,
    };
    Measure { peak: peak, loudness: root(loudest) as i32, pitch: pitch }
}
