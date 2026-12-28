// The mixer heard: a scene of its own, and what a stereo recording is like: how loud, where, and whether it breaks off or clicks.

use fang::math::Vec3;
use fangsynth::mix::{doppler, place, Heard, Mixer, Spot, HERE, MAX_INPUTS};
use fangsynth::{wav, RATE};

use crate::measure::{db, picture, slice, Fourier};
use crate::{bands, find, hex, load, stop, tenth, write};

const FRAME: usize = RATE / 60;

// The inputs of a motor, whose first three are rpm, load and pop.
fn motor(rpm: f32, load: f32) -> [f32; MAX_INPUTS] {
    let mut i = [0.0f32; MAX_INPUTS];
    i[0] = rpm;
    i[1] = load;
    i
}

// 16 seconds: a car stands to the right and is switched off after 12; an An-2 comes from the left at 55 m/s, 60 m up, and goes.
pub fn pass(dir: &str) {
    let mut m = Mixer::new();
    let (patch, presets) = load("motor");
    let car = find(&presets, "car");
    let plane = find(&presets, "aeroplane");
    let engine = m.add(patch, presets);
    let (patch, presets) = load("wind");
    let wind = m.add(patch, presets);
    let right = Vec3::new(1.0, 0.0, 0.0);
    let mut all: Vec<i16> = Vec::new();
    for f in 0..16 * 60 {
        let t = (f as f32) / 60.0;
        let mut list: Vec<Heard> = Vec::new();
        let at = Vec3::new(55.0 * (t - 8.0), 60.0, -40.0);
        let rpm = 1900.0 * doppler(at, Vec3::new(55.0, 0.0, 0.0));
        list.push(Heard { key: 3, patch: engine, preset: plane, spot: place(at, right, 22.0), inputs: motor(rpm, 0.8) });
        if t < 12.0 {
            list.push(Heard { key: 1, patch: engine, preset: car, spot: place(Vec3::new(12.0, 0.0, -6.0), right, 16.0), inputs: motor(750.0, 0.0) });
        }
        for i in 0..2u32 {
            let mut inputs = [0.0f32; MAX_INPUTS];
            inputs[0] = 0.25;
            inputs[1] = 0.6;
            list.push(Heard { key: 5 + i, patch: wind, preset: 0, spot: Spot { gain: 0.7, side: if i == 0 { -0.75 } else { 0.75 }, hz: 18000.0, ..HERE }, inputs: inputs });
        }
        m.hear(&list);
        let mut s = vec![0i16; 2 * FRAME];
        m.render(&mut s);
        all.extend_from_slice(&s);
    }
    let file = format!("{}/pass.wav", dir);
    write(&file, &wav::encode(&all));
    println!("wrote {}", file);
}

// Steps between two samples that nothing before them leads up to: where the change of a change is far above what it is around it.
// 22 times was measured: the hardest pulse of an engine alone (the aeroplane's at full throttle) reaches 18, and of breaks cut into
// recordings of the world (5 ms left out) four in five are above it.
fn clicks(s: &[f32]) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    let mut usual = 0.0f32;
    for i in 3..s.len() {
        let bend = ((s[i] - s[i - 1]) - (s[i - 1] - s[i - 2]) - ((s[i - 1] - s[i - 2]) - (s[i - 2] - s[i - 3]))).abs();
        if i > 2000 && bend > 0.02 && bend > 22.0 * usual {
            if out.is_empty() || i - out[out.len() - 1] > RATE / 100 {
                out.push(i);
            }
        }
        usual += (bend - usual) * 0.002;
    }
    out
}

// When the sounds that are played once began, from the lines "worldvk: once at T s: ..." of a run's log (FANG_VK_SOUND_LOG=1).
// Each with the seconds for which it may be as sharp as a break.
fn begun(log: &str) -> Vec<(f32, f32)> {
    let bytes = match std::fs::read(log) {
        Ok(b) => b,
        Err(_) => stop(&format!("cannot read {}", log)),
    };
    let mut out = Vec::new();
    // bridge/snapshot.mjs puts its [game] wherever a piece of the output begins, also inside a line
    for line in String::from_utf8_lossy(&bytes).replace("[game] ", "").lines() {
        if let Some(at) = line.find("once at ") {
            let words: Vec<&str> = line[at + 8..].split_whitespace().collect();
            if words.len() > 2 {
                if let Ok(t) = words[0].parse::<f32>() {
                    let works = words[2].starts_with("door/") || words[2].starts_with("gun/") || words[2].starts_with("handling/") || words[2].starts_with("thunder/");
                    out.push((t, if works { WORKS } else { JUST }));
                }
            }
        }
    }
    out
}

const JUST: f32 = 0.15; // seconds: a step, a blow
const WORKS: f32 = 0.6; // what has a latch, a bolt or a magazine that falls into place later, and a thunder that cracks again
const EARLY: f32 = 0.05; // the log says when a frame ended

// `log`: of a run with shots and steps in it, which begin as hard as a break does: a click where one of them has just begun is no fault.
pub fn look(file: &str, log: Option<&str>) -> bool {
    let starts = match log {
        Some(l) => begun(l),
        None => Vec::new(),
    };
    let bytes = match std::fs::read(file) {
        Ok(b) => b,
        Err(_) => stop(&format!("cannot read {}", file)),
    };
    let samples = match wav::decode(&bytes) {
        Some(s) => s,
        None => stop(&format!("{}: only stereo files of this synthesiser are read", file)),
    };
    let n = samples.len() / 2;
    let mut left: Vec<f32> = Vec::new();
    let mut right: Vec<f32> = Vec::new();
    let mut both: Vec<f32> = Vec::new();
    let mut hash = 2166136261u32;
    let mut peak = 0.0f32;
    let mut full = 0;
    let mut hole = 0; // the longest run of samples that are exactly nothing, after the first sound
    let mut run = 0;
    for i in 0..n {
        let l = (samples[2 * i] as f32) / 32767.0;
        let r = (samples[2 * i + 1] as f32) / 32767.0;
        left.push(l);
        right.push(r);
        both.push(0.5 * (l + r));
        for v in [samples[2 * i], samples[2 * i + 1]] {
            hash = (hash ^ (v as u16 as u32)).wrapping_mul(16777619);
        }
        let p = l.abs().max(r.abs());
        peak = peak.max(p);
        if p > 0.999 {
            full += 1;
        }
        run = if p == 0.0 && peak > 0.0 { run + 1 } else { 0 };
        hole = hole.max(run);
    }
    let f = Fourier::new();
    let mut at = 0;
    while at + RATE <= n {
        let l = slice(&f, &left, at, at + RATE);
        let r = slice(&f, &right, at, at + RATE);
        let b = slice(&f, &both, at, at + RATE);
        println!("at={} left={} right={}  dB{}", at / RATE, tenth(db(l.ear)), tenth(db(r.ear)), bands(&b));
        at += RATE;
    }
    // what begins, as the ear weighs it: the loudest fifth of a second of the first one, and the quieter half of the second before
    let fifth = RATE / 5;
    for s in &starts {
        let from = (s.0.max(0.0) * (RATE as f32)) as usize;
        let ear = |at: usize| -> f32 { slice(&f, &both, at, at + fifth).ear };
        let mut loud = 0.0f32;
        for k in 0..19 {
            // (the first ones begin before it: a window begins at nothing, and would miss the attack of a lone shot)
            let at = (from + k * fifth / 4).saturating_sub(3 * fifth / 4);
            if at + fifth <= n {
                loud = loud.max(ear(at));
            }
        }
        let mut before: Vec<f32> = Vec::new();
        for k in 1..6 {
            if from >= k * fifth {
                before.push(ear(from - k * fifth));
            }
        }
        before.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        if !before.is_empty() {
            println!("begins={} ear={} before={}", tenth(s.0), tenth(db(loud)), tenth(db(before[before.len() / 2])));
        }
    }
    let mut c = clicks(&left);
    c.extend(clicks(&right));
    let all = c.len();
    c.retain(|i| {
        let t = (*i as f32) / (RATE as f32);
        !starts.iter().any(|s| t > s.0 - EARLY && t < s.0 + s.1)
    });
    let mut where_ = String::new();
    for i in 0..c.len().min(12) {
        where_.push_str(&format!(" {}", tenth((c[i] as f32) / (RATE as f32))));
    }
    println!("whole seconds={} peak={}% full={} longest_silence_ms={} clicks={}{} samples={}", tenth((n as f32) / (RATE as f32)), (peak * 100.0) as i32, full, hole * 1000 / RATE, c.len(), where_, hex(hash));
    if log.is_some() {
        println!("{} sharp beginnings of the {} sounds in the log", all - c.len(), starts.len());
    }
    let name = file.trim_end_matches(".wav");
    write(&format!("{}.png", name), &rattlib::png::encode(&picture(&f, &both)));
    println!("wrote {}.png", name);
    let mut good = true;
    if !(peak > 0.01) {
        println!("FAIL {}: it is silent", file);
        good = false;
    }
    if hole > RATE / 200 {
        println!("FAIL {}: it breaks off for {} ms", file, hole * 1000 / RATE);
        good = false;
    }
    if !c.is_empty() {
        println!("FAIL {}: {} clicks", file, c.len());
        good = false;
    }
    if full > 0 {
        println!("FAIL {}: {} samples at full scale", file, full);
        good = false;
    }
    good
}
