// A sound that is played once (`once` in its patch), heard four times over: every take is a voice of its own, as in the game, so that
// what chance changes is heard too. In text: how loud, how soon, how long it lasts, and whether it is over when its time is. "loudest" is the loudest tenth of a second as the ear weighs it.

use fangsynth::{Patch, Preset, Voice, RATE};

use crate::measure::{db, picture, slice, Fourier, SIZE};
use crate::{bands, hex, stop, tenth, write};

const TAKES: u32 = 4;
const STEP: usize = RATE / 200; // 5 ms

// `settings`: INPUT=VALUE, KNOB=VALUE or alone=STEP. The inputs are named in the file's name.
pub fn play(patch: &Patch, preset: &Preset, dir: &str, settings: &[String]) -> bool {
    let long = (patch.once * (RATE as f32)) as usize;
    let mut name = format!("{}/{}-{}-takes", dir, patch.name, preset.name);
    let mut all: Vec<f32> = Vec::new();
    let mut whole = true;
    for take in 1..TAKES + 1 {
        let mut v = Voice::varied(patch, Some(preset), take);
        for a in settings {
            let eq = match a.find('=') {
                Some(e) => e,
                None => stop(&format!("\"{}\": expected INPUT=VALUE, KNOB=VALUE or alone=STEP", a)),
            };
            let (key, value) = (&a[..eq], &a[eq + 1..]);
            if key == "alone" {
                match patch.listen(value) {
                    Ok(s) => v.alone(s),
                    Err(e) => stop(&e),
                }
                whole = false;
            } else {
                match (patch.input(key), patch.knob(key), value.parse::<f32>()) {
                    (Some(i), _, Ok(x)) => v.set(patch, i, x),
                    (None, Some(k), Ok(x)) => v.turn(patch, k, x),
                    (None, None, _) => stop(&format!("{} has no input or knob \"{}\"", patch.name, key)),
                    _ => stop(&format!("{}: \"{}\" is not a number", key, value)),
                }
            }
            if take == 1 && (key == "alone" || patch.input(key).is_some()) {
                name.push_str(&format!("-{}{}", if key == "alone" { "" } else { key }, value));
            }
        }
        let from = all.len();
        all.resize(from + long, 0.0);
        v.render(patch, &mut all[from..]);
    }
    let f = Fourier::new();
    let mut samples: Vec<i16> = Vec::new();
    let mut hash = 2166136261u32;
    let mut wrong: Vec<String> = Vec::new();
    for i in 0..all.len() {
        if !all[i].is_finite() {
            all[i] = 0.0;
            wrong.push("there are samples that are not numbers".to_string());
        }
        let n = (all[i].max(-1.0).min(1.0) * 32767.0) as i16;
        hash = (hash ^ (n as u16 as u32)).wrapping_mul(16777619);
        samples.push(n);
    }
    let mut top = 0.0f32;
    let mut padded: Vec<f32> = Vec::new(); // every take after half a window of silence: a window begins at nothing and would miss the attack
    for k in 0..TAKES as usize {
        let s = &all[k * long..(k + 1) * long];
        let mut level: Vec<f32> = Vec::new(); // the loudest sample of every 5 ms
        let mut at = 0;
        while at + STEP <= s.len() {
            level.push(s[at..at + STEP].iter().fold(0.0f32, |a, v| a.max(v.abs())));
            at += STEP;
        }
        let mut peak = 0;
        for i in 0..level.len() {
            if level[i] > level[peak] {
                peak = i;
            }
        }
        let most = level[peak];
        let since = |under: f32| -> usize {
            let mut last = 0;
            for i in 0..level.len() {
                if level[i] > most * under {
                    last = i;
                }
            }
            last * 5
        };
        let begins = padded.len();
        padded.resize(begins + SIZE / 2, 0.0);
        padded.extend_from_slice(s);
        let all_of = slice(&f, &padded, begins, padded.len());
        let mut loudest = 0.0f32; // of its windows, as the ear weighs them
        let mut w = begins;
        while w + SIZE <= padded.len() {
            loudest = loudest.max(slice(&f, &padded, w, w + 1).ear);
            w += SIZE / 4;
        }
        println!("take={} peak={}% at_ms={} under20dB_ms={} under40dB_ms={} loudest={}  dB{}", k + 1, (most * 100.0) as i32, peak * 5, since(0.1), since(0.01), tenth(db(loudest)), bands(&all_of));
        top = top.max(most);
        let end = level[level.len() - 1];
        if whole && end > 0.02 * most {
            wrong.push(format!("take {} is cut off: at its end it is still at {}% of its peak", k + 1, (end / most * 100.0) as i32));
        }
        if !(most > 0.005) {
            wrong.push(format!("take {} is silent", k + 1));
        }
    }
    if whole && top > 1.0 {
        wrong.push(format!("it is louder than full scale: {}%", (top * 100.0) as i32));
    }
    let b = slice(&f, &padded, 0, padded.len());
    println!("whole seconds={} each peak={}% loud={} samples={}  dB{}", tenth(patch.once), (top * 100.0) as i32, tenth(db(b.ear)), hex(hash), bands(&b));
    write(&format!("{}.wav", name), &rattlib::wav::encode(&samples));
    write(&format!("{}.png", name), &rattlib::png::encode(&picture(&f, &padded)));
    println!("wrote {}.wav and .png", name);
    for w in &wrong {
        println!("FAIL {} {}: {}", patch.name, preset.name, w);
    }
    wrong.is_empty()
}
