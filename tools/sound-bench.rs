// sound-bench - shots from any distance in any place, through the game's own mixer, patches and rules (fangsynth's mix.rs and land.rs,
// worldlib's survive_sounds.rs), for the page tools/sound-bench.html to play. tools/build-sound-bench.sh builds it twice: for the browser,
// where the page writes a scene as text and gets samples, and native: sound-bench SCENE.txt OUT.wav, which must give the same samples.
//
// A scene is a line each of:  seconds 6 | land OPEN WOODS TOWN HILLS ROOM | loud GAIN FROM FAINT AIR WET [REST LAND] | hush 5 | answered 1 | wind 0.22
// shot GUN AT METRES SIDE [ASIDE]   ASIDE: its round goes past, so many metres from the ear (gun: rifle ak shotgun pistol charge; AT: seconds, when it is fired; SIDE -1 to 1)
// traced REST AFTER LONG DAMP [LATE GAIN SIDE HZ]...      what rays found round a real place (tools/sound-places.rs)
// near PATCH PRESET AT X Z NEAR GAIN HZ KEEP WET           any other sound, X metres to the right and Z ahead
// step AT                        a footstep of one's own on a road, to set the volume by

use fang::math::Vec3;
use fangsynth::land::{Land, Tap, KINDS, NOWHERE, TAPS};
use fangsynth::mix::{place, place_loud, Heard, Loud, Mixer, Spot, HERE, HUSH, LOUD, MAX_INPUTS};
use fangsynth::{parse_patch, parse_presets, wav, Patch, Preset, RATE};
use survival::{ballistics, weapon};
use worldlib::survive_sounds::{blast_at, crack_of, shot_at, CRACK_KEEP, CRACK_NEAR, CRACK_REACH};

const FRAME: usize = RATE / 60;
const GU: f64 = 100.0 / 3.0; // game units in a metre
const TEXTS: [(&str, &str, &str); 8] = [
    ("gun", include_str!("../sounds/gun.patch"), include_str!("../sounds/gun.presets")),
    ("report", include_str!("../sounds/report.patch"), include_str!("../sounds/report.presets")),
    ("crack", include_str!("../sounds/crack.patch"), include_str!("../sounds/crack.presets")),
    ("blast", include_str!("../sounds/blast.patch"), include_str!("../sounds/blast.presets")),
    ("wind", include_str!("../sounds/wind.patch"), include_str!("../sounds/wind.presets")),
    ("step", include_str!("../sounds/step.patch"), include_str!("../sounds/step.presets")),
    ("voice", include_str!("../sounds/voice.patch"), include_str!("../sounds/voice.presets")),
    ("door", include_str!("../sounds/door.patch"), include_str!("../sounds/door.presets")),
];

struct Ring {
    from: f32, // seconds
    to: f32,
    heard: Heard,
}

struct Bench {
    patches: Vec<Patch>,
    presets: Vec<Vec<Preset>>,
}

impl Bench {
    fn new() -> Result<Bench, String> {
        let mut b = Bench { patches: Vec::new(), presets: Vec::new() };
        for t in &TEXTS {
            let p = parse_patch(t.0, t.1)?;
            b.presets.push(parse_presets(t.0, t.2, &p)?);
            b.patches.push(p);
        }
        Ok(b)
    }

    fn heard(&self, key: u32, patch: &str, preset: &str, spot: Spot, given: &[(&str, f32)]) -> Heard {
        let n = TEXTS.iter().position(|t| t.0 == patch).unwrap_or(0);
        let mut inputs = [0.0f32; MAX_INPUTS];
        for (name, v) in given {
            if let Some(i) = self.patches[n].input(name) {
                inputs[i] = *v;
            }
        }
        Heard { key: key, patch: n, preset: self.presets[n].iter().position(|p| p.name == preset).unwrap_or(0), spot: spot, inputs: inputs }
    }

    fn play(&self, scene: &str) -> Vec<i16> {
        let mut mixer = Mixer::new();
        for t in &TEXTS {
            if let Ok(p) = parse_patch(t.0, t.1) {
                let q = parse_presets(t.0, t.2, &p).unwrap_or(Vec::new());
                mixer.add(p, q);
            }
        }
        let right = Vec3::new(1.0, 0.0, 0.0);
        let mut how: Loud = LOUD;
        let mut land: Land = NOWHERE;
        let (mut seconds, mut wind, mut answered) = (6.0f32, 0.22f32, 1.0f32);
        mixer.hush = HUSH;
        let mut rings: Vec<Ring> = Vec::new();
        for line in scene.lines() {
            let w: Vec<&str> = line.split_whitespace().collect();
            let n = |i: usize| -> f32 { w.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0) };
            let key = 100 + rings.len() as u32;
            match w.first().map_or("", |v| *v) {
                "seconds" => seconds = n(1).max(0.1).min(60.0),
                "land" => {
                    for k in 0..KINDS {
                        land.of[k] = n(1 + k);
                    }
                }
                "traced" => {
                    // what rays found in a real place (tools/sound-places.rs): REST AFTER LONG DAMP and of each echo LATE GAIN SIDE HZ
                    let t = &mut land.traced;
                    t.look = 1;
                    t.rest = n(1);
                    t.after = n(2);
                    t.long = n(3);
                    t.damp = n(4);
                    t.count = ((w.len().max(5) - 5) / 4).min(TAPS);
                    for k in 0..t.count {
                        t.taps[k] = Tap { late: n(5 + 4 * k), gain: n(6 + 4 * k), side: n(7 + 4 * k), hz: n(8 + 4 * k) };
                    }
                }
                "near" => {
                    // a sound of the game near by: PATCH PRESET FROM X Z NEAR GAIN HZ KEEP WET (metres to the right and ahead)
                    if w.len() > 2 && TEXTS.iter().any(|t| t.0 == w[1]) {
                        let mut spot = place(Vec3::new(n(4), 0.0, -n(5)), right, n(6).max(0.5));
                        spot.gain *= n(7);
                        spot.hz = spot.hz.min(n(8).max(60.0));
                        spot.wet = n(10);
                        rings.push(Ring { from: n(3), to: n(3) + n(9), heard: self.heard(key, w[1], w[2], spot, &[("force", 0.6)]) });
                    }
                }
                "loud" => how = Loud { gain: n(1), from: n(2), faint: n(3), air: n(4), wet: n(5), rest: if w.len() > 6 { n(6) } else { LOUD.rest }, land: if w.len() > 7 { n(7) } else { LOUD.land } },
                "hush" => mixer.hush = n(1),
                "answered" => answered = n(1),
                "wind" => wind = n(1),
                "step" => {
                    let spot = place(Vec3::new(0.0, -1.7, 0.0), right, 3.0);
                    rings.push(Ring { from: n(1), to: n(1) + 0.6, heard: self.heard(key, "step", "player", spot, &[("force", 0.4), ("road", 1.0)]) });
                }
                "shot" => {
                    let metres = n(3).max(0.5);
                    let d = metres as f64 * GU;
                    let gun = match w[1] {
                        "ak" => weapon::AK,
                        "shotgun" => weapon::SHOTGUN,
                        "pistol" => weapon::PISTOL,
                        _ => weapon::RIFLE,
                    };
                    let s = match if w[1] == "charge" { blast_at(2, d) } else { shot_at(gun, d, false) } {
                        Some(s) => s,
                        None => continue,
                    };
                    let side = n(4).max(-1.0).min(1.0);
                    let at = Vec3::new(metres * side, 0.0, -metres * (1.0 - side * side).max(0.0).sqrt());
                    let how = Loud { land: how.land * (1.0 - land.of[KINDS - 1]), ..how }; // (as worldvk's sound.rs)
                    let mut spot = place_loud(at, right, s.near, s.reach, &how);
                    spot.gain *= s.gain;
                    let room = land.of[KINDS - 1];
                    let outside = room > 0.0 && metres > 12.0;
                    if outside {
                        spot.gain *= 0.55; // through the walls of a house, as sounding.rs has it
                        spot.hz = spot.hz.min(850.0);
                    }
                    let mut late = if metres > 60.0 { metres / 342.0 } else { 0.0 };
                    if w.len() > 5 && w[1] != "charge" {
                        // to a point ASIDE metres from the ear, on the right, across the line of sight
                        let (ax, az) = (-at.z / metres * n(5), at.x / metres * n(5));
                        let d = Vec3::new(ax - at.x, 0.0, az - at.z);
                        let long = d.length().max(1.0e-3);
                        let from = [at.x as f64 * GU, at.z as f64 * GU, 0.0];
                        if let Some(p) = ballistics::past(gun, from, [(d.x / long) as f64, (d.z / long) as f64, 0.0], [0.0; 3]) {
                            let by = Vec3::new((p.at[0] / GU) as f32, 0.0, (p.at[1] / GU) as f32);
                            let spot = place_loud(by, right, CRACK_NEAR, CRACK_REACH, &how);
                            let from = n(2) + p.late as f32;
                            rings.push(Ring { from: from, to: from + CRACK_KEEP, heard: self.heard(key + 5000, "crack", crack_of(gun, p.mach), spot, &[("off", (p.miss / 60.0) as f32)]) });
                            late = metres / 342.0;
                        }
                    }
                    let keep = if s.patch == "blast" { 7.0 } else { 3.2 };
                    let inputs = [("far", s.far), ("answered", answered), ("indoors", if outside { 0.0 } else { room }), ("walls", if outside { 0.0 } else { land.of[2].max(room) })];
                    rings.push(Ring { from: n(2) + late, to: n(2) + late + keep, heard: self.heard(key, s.patch, s.preset, spot, &inputs) });
                }
                _ => {}
            }
        }
        mixer.land = land;
        let leaves = 0.1 + 0.6 * land.of[1].max(0.3);
        let mut all: Vec<i16> = Vec::new();
        for f in 0..(seconds * 60.0) as usize {
            let t = (f as f32) / 60.0;
            let mut list: Vec<Heard> = Vec::new();
            for r in &rings {
                if t >= r.from && t < r.to {
                    list.push(r.heard);
                }
            }
            if wind > 0.0 {
                for i in 0..2u32 {
                    let spot = Spot { gain: 0.7, side: if i == 0 { -0.75 } else { 0.75 }, yields: true, ..HERE };
                    list.push(self.heard(5 + i, "wind", "open", spot, &[("breeze", wind), ("leaves", leaves), ("shelter", land.of[KINDS - 1])]));
                }
            }
            mixer.hear(&list);
            let mut s = vec![0i16; 2 * FRAME];
            mixer.render(&mut s);
            all.extend_from_slice(&s);
        }
        all
    }
}

// The page's side: it asks for room for a text, writes it there, asks for the samples and reads them where they are.
static TEXT: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());
static OUT: std::sync::Mutex<Vec<i16>> = std::sync::Mutex::new(Vec::new());

#[no_mangle]
pub extern "C" fn text(len: usize) -> *mut u8 {
    let mut t = TEXT.lock().unwrap();
    t.clear();
    t.resize(len, 0);
    t.as_mut_ptr()
}

// The number of samples, left and right counted apart.
#[no_mangle]
pub extern "C" fn play() -> usize {
    let t = TEXT.lock().unwrap();
    let scene = std::str::from_utf8(&t).unwrap_or("");
    let mut o = OUT.lock().unwrap();
    *o = Bench::new().map(|b| b.play(scene)).unwrap_or(Vec::new());
    o.len()
}

#[no_mangle]
pub extern "C" fn samples() -> *const i16 {
    OUT.lock().unwrap().as_ptr()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        return; // the page's: it only starts the program
    }
    let scene = std::fs::read_to_string(&args[1]).expect("no such scene");
    let b = Bench::new().expect("a patch does not read");
    let start = std::time::Instant::now();
    let s = b.play(&scene);
    println!("{} samples in {} ms", s.len(), start.elapsed().as_millis());
    std::fs::write(&args[2], wav::encode(&s)).expect("cannot write");
}
