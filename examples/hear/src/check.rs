// What must hold whatever the patches say: a mistake in a patch or preset is told with its line, the voice stays in bounds and repeats
// itself, a sound that is played once begins at once and ends in time, and the functions the synthesiser stands on are close to the true ones.

use fang::math::{exp2, log2, tanh};
use fangsynth::mix::{Heard, Mixer, HERE, MAX_INPUTS};
use fangsynth::{parse_patch, parse_presets, Voice, RATE};

const HEAD: &str = "patch p\nin rpm 800 rpm 300..8000\nknob a 1 0..2\npick way one one|two\n";

// A patch with this as its fifth line, and what has to be in the answer.
const WRONG: [(&str, &str); 20] = [
    ("x = rpn * 2", "t:5: \"rpn\" is not on a line above; there is: rpm a way"),
    ("x = (a + 2", "expected \")\""),
    ("x = a 2", "a sign is missing"),
    ("x = a +", "a name or a number is missing"),
    ("x = foo(a, 2)", "is not known: there are min(a,b)"),
    ("x = sine", "sine needs hz="),
    ("x = sin hz=3", "there is no block \"sin\"; there are: sine saw"),
    ("x = sine hz=100 q=2", "sine has no \"q\"; it takes hz="),
    ("x = lowpass hz=100", "lowpass needs in="),
    ("n = noise seed=-1", "a seed is a whole number"),
    ("a = 3", "\"a\" is there already, from line 3"),
    ("knob b 5 0..2", "b: 5 is outside its range 0..2"),
    ("knob b 1 2..0", "the lower first"),
    ("pick b three one|two", "\"three\" is not one of: one two"),
    ("wobble 3", "was not understood"),
    ("once", "expected: once SECONDS"),
    ("once 0", "expected: once SECONDS"),
    ("e = envelope attack=1", "envelope needs decay="),
    ("e = envelope decay=1\nx = sine hz=100*e", "this is sound, and hz takes a control"),
    ("out = a * 2", "\"out\" is a control, not a sound"),
];

const PRESETS: [(&str, &str); 4] = [
    ("a 1", "s:1: expected \"preset NAME\" first"),
    ("preset q\nb 1", "s:2: patch p has no knob \"b\"; it has: a way"),
    ("preset q\nkeep a 3", "s:2: a: 3 is outside its range 0..2"),
    ("preset q\na 1\na 2", "\"a\" is set twice"),
];

fn told(bad: &mut u32, what: &str, answer: Option<String>, want: &str) {
    match answer {
        Some(e) if e.contains(want) => {}
        Some(e) => {
            println!("FAIL {}: said \"{}\", not \"{}\"", what, e, want);
            *bad += 1;
        }
        None => {
            println!("FAIL {}: was taken", what);
            *bad += 1;
        }
    }
}

// A tenth of a second played once through the mixer, asked for a whole second long and then no more: loud from the first
// millisecond, silent after its time and not begun again; and one whose key is dropped early fades within a third of a second.
fn once(bad: &mut u32) {
    let text = "patch o\nonce 0.1\nn = noise\nt = clock\nk = chance low=0.5 high=0.5\ne = envelope decay=10\nout = n*e*k + 0*t\n";
    let mut m = Mixer::new();
    match parse_patch("o", text) {
        Ok(p) => m.add(p, Vec::new()),
        Err(e) => {
            println!("FAIL the patch that is played once was refused: {}", e);
            *bad += 1;
            return;
        }
    };
    let one = Heard { key: 7, patch: 0, preset: 0, spot: HERE, inputs: [0.0; MAX_INPUTS] };
    let mut s = vec![0i16; 2 * RATE];
    for f in 0..10 {
        m.hear(&[one]);
        m.render(&mut s[f * RATE / 5..(f + 1) * RATE / 5]);
    }
    let loudest = |from: usize, to: usize| -> i32 {
        let mut p = 0i32;
        for i in 2 * from..2 * to {
            p = p.max((s[i] as i32).abs());
        }
        p
    };
    let (first, late) = (loudest(0, RATE / 1000), loudest(RATE / 10 + 64, RATE));
    let held = m.voices();
    m.hear(&[Heard { key: 8, ..one }]);
    let mut t = vec![0i16; 400];
    m.render(&mut t);
    m.hear(&[]);
    m.render(&mut s[0..RATE / 2]);
    if first < 8000 || late > 0 || held != 1 || m.voices() != 0 {
        println!("FAIL played once: {} in the first millisecond, {} after its end, {} voices held, {} left", first, late, held, m.voices());
        *bad += 1;
    }
}

pub fn run() -> bool {
    let mut bad = 0u32;
    for i in 0..WRONG.len() {
        let text = format!("{}{}\n", HEAD, WRONG[i].0);
        told(&mut bad, WRONG[i].0, parse_patch("t", &text).err(), WRONG[i].1);
    }
    let good = format!("{}f = sine hz=rpm*1000*a\nl = lowpass in=f*1000 hz=rpm*rpm q=50\nt = tube in=l length=a*100 reflect=5\nout = f/0 + t + engine_\n", HEAD);
    let good = good.replace("engine_\n", "e\n").replace("out =", "e = engine rpm=rpm*50 load=9 cylinders=99 layout=way uneven=7 spread=50 pop=9\nout =");
    match parse_patch("t", &good) {
        Ok(p) => {
            for i in 0..PRESETS.len() {
                told(&mut bad, PRESETS[i].0, parse_presets("s", PRESETS[i].0, &p).err(), PRESETS[i].1);
            }
            // values far outside anything sensible: numbers must stay numbers, and a second voice must say the same
            let mut v = Voice::new(&p, None);
            let mut w = Voice::new(&p, None);
            let mut x = vec![0.0f32; 30011];
            let mut y = vec![0.0f32; 30011];
            v.set(&p, 0, f32::NAN);
            w.set(&p, 0, 800.0);
            v.render(&p, &mut x);
            let mut at = 0;
            while at < y.len() {
                let to = (at + 777).min(y.len());
                w.render(&p, &mut y[at..to]);
                at = to;
            }
            let mut wild = 0;
            let mut other = 0;
            for i in 0..x.len() {
                if !x[i].is_finite() {
                    wild += 1;
                }
                if x[i].to_bits() != y[i].to_bits() {
                    other += 1;
                }
            }
            if wild > 0 || other > 0 {
                println!("FAIL a voice pushed too far: {} samples are not numbers, {} differ when asked for in other pieces", wild, other);
                bad += 1;
            }
        }
        Err(e) => {
            println!("FAIL the good patch was refused: {}", e);
            bad += 1;
        }
    }
    once(&mut bad);
    let mut worst = 0.0f64;
    for i in 0..4000 {
        let x = (i as f32) * 0.01 - 20.0;
        let e = (x as f64) * 0.6931471805599453;
        worst = worst.max(((exp2(x) as f64) / e.exp() - 1.0).abs());
        let h = (x as f64) * 0.25;
        worst = worst.max((tanh(x * 0.25) as f64 - (h.exp() - (-h).exp()) / (h.exp() + (-h).exp())).abs());
        worst = worst.max((log2(exp2(x)) as f64 - x as f64).abs() * 0.1);
    }
    if !(worst < 2.0e-6) {
        println!("FAIL exp2, log2 or tanh is off by {}", worst);
        bad += 1;
    }
    println!("check: {} wrong lines, a wild voice, one played once, exp2 log2 tanh: {}", WRONG.len() + PRESETS.len(), if bad == 0 { "PASS" } else { "FAIL" });
    bad == 0
}
