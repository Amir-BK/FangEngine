// bicycle_bell - a sound written as text, played once near and once passing by: writes bell.wav (44,100 Hz, stereo).

use std::io::Write;

use fang::math::Vec3;
use fangsynth::mix::{place, Heard, Mixer, MAX_INPUTS};
use fangsynth::patch::parse_patch;
use fangsynth::{wav, RATE};

// Two strikes of a small steel dome. `size` is what the program may change while it sounds.
const BELL: &str = "patch bell
about A bicycle bell, struck twice.
once  1.4

in    size      1         0.5..2   How large the dome is
knob  level     0.3       0..4     Loudness

one     = envelope attack=0.002 decay=0.45
two     = envelope at=0.11 attack=0.002 decay=0.9
both    = 0.6*one + two
dome1   = sine    hz=2150/size
dome2   = sine    hz=2163/size
dome3   = sine    hz=5080/size
tings   = both*(0.5*dome1 + 0.4*dome2) + 0.22*both*both*dome3
whole   = level*tings
out     = highpass in=whole hz=80
";

fn main() {
    let patch = match parse_patch("bell", BELL) {
        Ok(p) => p,
        Err(e) => {
            println!("{}", e); // says the line and what is wrong with it
            return;
        }
    };
    let mut mixer = Mixer::new();
    let bell = mixer.add(patch, Vec::new());

    let right = Vec3::new(1.0, 0.0, 0.0); // the listener looks along -z
    let mut samples: Vec<i16> = Vec::new();
    let frames = 60 * 4;
    for frame in 0..frames {
        let t = (frame as f32) / 60.0;
        // what is heard in this frame: a small bell in front, and from second 1.5 on a larger one that rides past from left to right
        let mut heard: Vec<Heard> = Vec::new();
        let mut inputs = [0.0f32; MAX_INPUTS];
        if t < 1.5 {
            inputs[0] = 1.0;
            heard.push(Heard { key: 1, patch: bell, preset: 0, spot: place(Vec3::new(0.0, 0.0, -2.0), right, 2.0), inputs: inputs });
        } else {
            inputs[0] = 1.5;
            let x = (t - 2.2) * 8.0;
            heard.push(Heard { key: 2, patch: bell, preset: 0, spot: place(Vec3::new(x, 0.0, -2.0), right, 2.0), inputs: inputs });
        }
        mixer.hear(&heard);
        let mut piece = vec![0i16; RATE / 60 * 2];
        mixer.render(&mut piece);
        samples.extend_from_slice(&piece);
    }

    let mut loudest = 0;
    for s in samples.iter() {
        loudest = loudest.max((*s as i32).abs());
    }
    println!("{} s, the loudest sample is {}", samples.len() / 2 / RATE, loudest);
    let written = std::fs::File::create("bell.wav").and_then(|mut f| f.write_all(&wav::encode(&samples)));
    if written.is_err() {
        println!("bell.wav cannot be written here");
    }
}
