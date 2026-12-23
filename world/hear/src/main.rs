// hear - plays a patch of sounds/ through a scenario without a sound device, and says in text and in a picture what came out.
//   hear show PATCH                                     its inputs, knobs and presets
//   hear play PATCH PRESET SCENARIO DIR [alone=STEP] [KNOB=VALUE ...]
//                                                       writes DIR/PATCH-PRESET-SCENARIO.wav and .png, prints a line for every half second
//   hear play PATCH PRESET takes DIR [INPUT=VALUE ...]   the same for a patch that is played once: four takes, a line for each
//   hear compare A.wav B.wav                            how B differs from A, band by band
//   hear speed PATCH PRESET [INPUT=VALUE ...]           how much of a processor core one voice takes (reads a clock; the rest does not)
//   hear pass DIR                                       an aeroplane flies past a standing car, through the mixer, in stereo (DIR/pass.wav)
//   hear look FILE.wav                                  a stereo recording (hear pass, or the world's FANG_VK_SOUND_WAV): loudness, sides, holes and clicks
//                                                       (hear look FILE.wav LOG: a click is no fault where the run's log says that a shot or a step began)
//   hear blocks                                         what a patch can be made of
//   hear check                                          the synthesiser's own tests
// Run from the root of the repository (it reads sounds/PATCH.patch and sounds/PATCH.presets); tools/hear.sh builds and runs it.
// Exit status: 0; 1 if something is wrong with the sound (a FAIL line says what); 2 if a file or the arguments are.

mod check;
mod measure;
mod pass;
mod scenario;
mod takes;

use fangsynth::patch::blocks;
use fangsynth::{parse_patch, parse_presets, Patch, Preset, Voice, RATE};
use measure::*;

const HALF_SECOND: usize = RATE / 2;
const FRAME: usize = RATE / 60;

pub fn stop(why: &str) -> ! {
    eprintln!("hear: {}", why);
    std::process::exit(2);
}

fn read_text(file: &str) -> Option<String> {
    match std::fs::read(file) {
        Ok(b) => match String::from_utf8(b) {
            Ok(t) => Some(t),
            Err(_) => stop(&format!("{} is not text", file)),
        },
        Err(_) => None,
    }
}

pub fn load(name: &str) -> (Patch, Vec<Preset>) {
    let file = format!("sounds/{}.patch", name);
    let text = match read_text(&file) {
        Some(t) => t,
        None => stop(&format!("cannot read {}", file)),
    };
    let patch = match parse_patch(&file, &text) {
        Ok(p) => p,
        Err(e) => stop(&e),
    };
    for w in &patch.warnings {
        println!("warn {}", w);
    }
    let file = format!("sounds/{}.presets", name);
    let presets = match read_text(&file) {
        Some(t) => match parse_presets(&file, &t, &patch) {
            Ok(p) => p,
            Err(e) => stop(&e),
        },
        None => Vec::new(),
    };
    (patch, presets)
}

// The number of the preset called `name`.
pub fn find(all: &Vec<Preset>, name: &str) -> usize {
    let mut s = String::new();
    for i in 0..all.len() {
        if all[i].name == name {
            return i;
        }
        s.push(' ');
        s.push_str(&all[i].name);
    }
    stop(&format!("there is no preset \"{}\"; there are:{}", name, s))
}

// One place after the point.
pub fn tenth(v: f32) -> String {
    let n = (v.abs() * 10.0 + 0.5) as i32;
    format!("{}{}.{}", if v < 0.0 && n > 0 { "-" } else { "" }, n / 10, n % 10)
}

pub fn hex(v: u32) -> String {
    let digits = b"0123456789abcdef";
    let mut s = String::new();
    for i in 0..8 {
        s.push(digits[((v >> (28 - 4 * i)) & 15) as usize] as char);
    }
    s
}

fn show(name: &str) {
    let (p, presets) = load(name);
    println!("{}: {}", p.name, p.about);
    if p.once > 0.0 {
        println!("once  {} s", p.once);
    }
    for i in &p.inputs {
        println!("in    {} {}..{} {} ({}) {}", i.name, i.low, i.high, i.unit, i.start, i.about);
    }
    for n in 0..p.knobs.len() {
        let k = &p.knobs[n];
        let mut line = if k.words.is_empty() {
            format!("knob  {} {}..{} {} ({}) {}", k.name, k.low, k.high, k.unit, k.start, k.about)
        } else {
            let mut words = String::new();
            for w in &k.words {
                words.push(' ');
                words.push_str(w);
            }
            format!("pick  {} of{} ({}) {}", k.name, words, k.words[k.start as usize], k.about)
        };
        for q in &presets {
            for s in &q.settings {
                if s.knob == n {
                    line.push_str(&format!("  {}{}={}", q.name, if s.keep { "(keep)" } else { "" }, s.value));
                }
            }
        }
        println!("{}", line);
    }
    for q in &presets {
        println!("preset {}: {}", q.name, q.label);
    }
}

fn read_wav(file: &str) -> Vec<f32> {
    let bytes = match std::fs::read(file) {
        Ok(b) => b,
        Err(_) => stop(&format!("cannot read {}", file)),
    };
    match rattlib::wav::decode(&bytes) {
        Ok(s) => {
            let mut out: Vec<f32> = Vec::new();
            for i in 0..s.len() {
                out.push((s[i] as f32) / 32767.0);
            }
            out
        }
        Err(e) => stop(&format!("{}: {}", file, e)),
    }
}

pub fn write(file: &str, bytes: &[u8]) {
    if std::fs::write(file, bytes).is_err() {
        stop(&format!("cannot write {}", file));
    }
}

pub fn bands(s: &Slice) -> String {
    let mut line = String::new();
    for b in 0..BANDS {
        line.push_str(&format!(" {}:{}", BAND_NAMES[b], db(s.bands[b]) as i32));
    }
    line
}

fn play(args: &[String]) -> bool {
    let (patch, presets) = load(&args[0]);
    let q = find(&presets, &args[1]);
    if patch.once > 0.0 {
        if args[2] != "takes" {
            stop(&format!("{} is played once: its scenario is \"takes\"", args[0]));
        }
        return takes::play(&patch, &presets[q], &args[3], &args[4..]);
    }
    let moments = match scenario::play(&args[2], &args[1]) {
        Some(m) => m,
        None => stop(&format!("there is no scenario \"{}\"; there are: {}", args[2], scenario::NAMES)),
    };
    let mut voice = Voice::new(&patch, Some(&presets[q]));
    let mut name = format!("{}/{}-{}-{}", args[3], args[0], args[1], args[2]);
    let mut whole = true;
    for n in 4..args.len() {
        let a = &args[n];
        let eq = match a.find('=') {
            Some(e) => e,
            None => stop(&format!("\"{}\": expected alone=STEP or KNOB=VALUE", a)),
        };
        let key = &a[..eq];
        let value = &a[eq + 1..];
        if key == "alone" {
            match patch.listen(value) {
                Ok(s) => voice.alone(s),
                Err(e) => stop(&e),
            }
            name.push_str(&format!("-{}", value));
            whole = false;
            continue;
        }
        match (patch.knob(key), value.parse::<f32>()) {
            (Some(k), Ok(v)) => voice.turn(&patch, k, v),
            (None, _) => stop(&format!("{} has no knob \"{}\"", args[0], key)),
            _ => stop(&format!("{}: \"{}\" is not a number", key, value)),
        }
    }
    let mut s = vec![0.0f32; moments.len() * FRAME];
    for i in 0..moments.len() {
        let m = moments[i];
        for k in 0..patch.inputs.len() {
            if let Some(v) = m.of(&patch.inputs[k].name) {
                voice.set(&patch, k, v);
            }
        }
        voice.render(&patch, &mut s[i * FRAME..(i + 1) * FRAME]);
    }

    // as the device would get it
    let mut samples: Vec<i16> = Vec::new();
    let mut hash = 2166136261u32;
    let mut clipped = 0;
    let mut peak = 0.0f32;
    let mut sum = 0.0f64;
    let mut broken = false;
    for i in 0..s.len() {
        let v = s[i];
        broken = broken || !v.is_finite();
        peak = peak.max(v.abs());
        sum += v as f64;
        if v.abs() > 1.0 {
            clipped += 1;
        }
        let n = (v.max(-1.0).min(1.0) * 32767.0) as i16;
        hash = (hash ^ (n as u16 as u32)).wrapping_mul(16777619);
        samples.push(n);
    }
    write(&format!("{}.wav", name), &rattlib::wav::encode(&samples));
    let f = Fourier::new();
    write(&format!("{}.png", name), &rattlib::png::encode(&picture(&f, &s)));

    let mut at = 0;
    let mut fits = 0.0;
    let mut slices = 0.0;
    while at + HALF_SECOND <= s.len() {
        let m = moments[(at + HALF_SECOND / 4) / FRAME];
        let b = slice(&f, &s, at, at + HALF_SECOND);
        let fit = if m.rpm > 0.0 { repeats(&s, at + HALF_SECOND / 4, m.rpm) } else { 0.0 };
        fits += fit;
        slices += 1.0;
        if m.rpm <= 0.0 {
            println!("at={} speed={} skid={} loud={}  dB{}", tenth((at as f32) / (RATE as f32)), tenth(m.speed), tenth(m.skid), tenth(db(b.ear)), bands(&b));
            at += HALF_SECOND;
            continue;
        }
        println!("at={} rpm={} load={} loud={} repeats={}%  dB{}", tenth((at as f32) / (RATE as f32)), m.rpm as i32, tenth(m.load), tenth(db(b.ear)), (fit * 100.0) as i32, bands(&b));
        at += HALF_SECOND;
    }
    let all = slice(&f, &s, 0, s.len());
    let still = (sum / (s.len() as f64)) as f32;
    println!(
        "whole seconds={} peak={}% loud={} repeats={}% offset={}% clipped={} samples={}  dB{}",
        tenth((s.len() as f32) / (RATE as f32)),
        (peak * 100.0) as i32,
        tenth(db(all.ear)),
        (fits / slices * 100.0) as i32,
        tenth(still * 100.0),
        clipped,
        hex(hash),
        bands(&all)
    );
    println!("wrote {}.wav and .png", name);
    let mut wrong: Vec<&str> = Vec::new();
    if broken {
        wrong.push("there are samples that are not numbers");
    }
    if !(peak > 0.01) {
        wrong.push("it is silent");
    }
    if whole && clipped > 0 {
        wrong.push("it is louder than full scale and is cut off");
    }
    if whole && still.abs() > 0.01 {
        wrong.push("it pushes the speaker to one side (put a highpass at 20 Hz before out)");
    }
    for w in &wrong {
        println!("FAIL {} {} {}: {}", args[0], args[1], args[2], w);
    }
    wrong.is_empty()
}

fn compare(a: &str, b: &str) {
    let x = read_wav(a);
    let y = read_wav(b);
    let f = Fourier::new();
    let s = slice(&f, &x, 0, x.len());
    let t = slice(&f, &y, 0, y.len());
    let mut line = format!("B against A: loud {} dB, bands", tenth(db(t.ear) - db(s.ear)));
    for i in 0..BANDS {
        line.push_str(&format!(" {}:{}", BAND_NAMES[i], tenth(db(t.bands[i]) - db(s.bands[i]))));
    }
    println!("{}", line);
}

// `settings`: INPUT=VALUE, for a patch that is silent until the game says something.
fn speed(name: &str, which: &str, settings: &[String]) {
    let (patch, presets) = load(name);
    let mut voice = Voice::new(&patch, Some(&presets[find(&presets, which)]));
    if let (Some(r), Some(l)) = (patch.input("rpm"), patch.input("load")) {
        voice.set(&patch, r, 3000.0);
        voice.set(&patch, l, 1.0);
    }
    if let Some(r) = patch.input("speed").or(patch.input("rush")) {
        voice.set(&patch, r, 15.0);
    }
    for a in settings {
        let parts: Vec<&str> = a.split('=').collect();
        match (patch.input(parts[0]), if parts.len() == 2 { parts[1].parse::<f32>().ok() } else { None }) {
            (Some(i), Some(v)) => voice.set(&patch, i, v),
            _ => stop(&format!("\"{}\": expected INPUT=VALUE, an input of {}", a, name)),
        }
    }
    let mut s = vec![0.0f32; RATE];
    voice.render(&patch, &mut s);
    let start = std::time::Instant::now();
    for _ in 0..20 {
        voice.render(&patch, &mut s);
    }
    let us = start.elapsed().as_micros() as f32;
    println!("speed {} {}: {}% of a core ({} steps)", name, which, tenth(us / 20.0 / 10000.0), patch.ops.len());
}

fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    args.remove(0);
    let word = if args.is_empty() { String::new() } else { args[0].clone() };
    match word.as_str() {
        "show" if args.len() == 2 => show(&args[1]),
        "play" if args.len() >= 5 => {
            if !play(&args[1..]) {
                std::process::exit(1);
            }
        }
        "compare" if args.len() == 3 => compare(&args[1], &args[2]),
        "speed" if args.len() >= 3 => speed(&args[1], &args[2], &args[3..]),
        "pass" if args.len() == 2 => pass::pass(&args[1]),
        "look" if args.len() == 2 || args.len() == 3 => {
            if !pass::look(&args[1], if args.len() == 3 { Some(args[2].as_str()) } else { None }) {
                std::process::exit(1);
            }
        }
        "check" => {
            if !check::run() {
                std::process::exit(1);
            }
        }
        "blocks" => {
            for b in &blocks() {
                let mut s = String::new();
                if b.listens {
                    s.push_str(" in=");
                }
                for c in &b.controls {
                    match c.1 {
                        Some(v) => s.push_str(&format!(" [{}={}]", c.0, v)),
                        None => s.push_str(&format!(" {}=", c.0)),
                    }
                }
                if b.seeded {
                    s.push_str(" [seed=1]");
                }
                println!("{}{}: {}", b.name, s, b.about);
            }
        }
        _ => stop("show PATCH | play PATCH PRESET SCENARIO DIR [alone=STEP] [KNOB=VALUE ...] | compare A.wav B.wav | speed PATCH PRESET [INPUT=VALUE ...] | pass DIR | look FILE.wav [LOG] | blocks | check"),
    }
}
