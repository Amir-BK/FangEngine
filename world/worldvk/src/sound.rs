// sound - the world heard (FANG_VK_SOUND=1; off by default): every frame worldlib's sounding.rs lists what makes a sound, and here the
// list is given its patches and places and goes to fangsynth's mixer. The patches are read from sounds/ in the folder the program is
// started in. Without them the world is silent, and one line says so; one that is wrong is told and left out, and the others are heard
// (`worldvk --check-sounds` reads them all and fails if one is: tools/check-sounds.sh).
//
// In a window the mixer and the device (fangsound) live in a thread of their own: it keeps about 60 ms ahead of the loudspeaker
// whatever the frames do, and while a frame is late everything goes on as it last was. Nothing comes back from it. Offscreen there is
// no device: every frame mixes its own dt, so that a scripted run gives the same samples each time; FANG_VK_SOUND_WAV=file writes them.
// FANG_VK_SOUND_LOG=1: a line a second of what is heard, to stderr, and at the end how the device kept up. FANG_SOUND=0 and
// FANG_SOUND_VOLUME=0..1 are fangsound's; a window that is not shown is sent silence.
// In a browser (wasm32) there is no thread: each frame mixes what the page's sound lacks and hands it to the device.

#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
#[cfg(not(target_arch = "wasm32"))]
use std::thread::JoinHandle;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

use fang::math::Vec3;
use fang::math::exp2;
use fangsynth::land::{Land, NOWHERE};
use fangsynth::mix::{doppler, place, place_loud, Heard, Loud, Mixer, Spot, HERE, HUSH, LOUD, MAX_INPUTS};
use fangsynth::{parse_patch, parse_presets, wav, Patch, Preset, RATE};
use worldlib::game::Game;
use worldlib::sounding::{self, Emitter};
use worldlib::flight::GU;
use worldlib::survive_sounds::{name_of, Once, Told};

use crate::echoes::Echoing;

const PATCHES: [&str; 28] = ["motor", "tyres", "wind", "gun", "step", "door", "blow", "handling", "voice", "rain", "gale", "thunder", "oar", "fire", "siren", "radio", "river", "chute", "flutter", "bicycle", "bell", "timber", "house", "blast", "blaze", "report", "crack", "fauna"];
const BACKGROUND: [&str; 5] = ["wind", "gale", "rain", "river", "flutter"]; // what steps back while a shot rings
const IN_A_ROOM: f32 = 0.18; // how much of a step, a door or a blow the walls of a room give back; out of doors only what is loud comes back
const AT_HAND: f32 = 1.5; // metres: nothing is between the ear and what is nearer
const LIE_EVERY: f32 = 0.4; // seconds between two looks at the land round the ear
#[cfg(not(target_arch = "wasm32"))]
const SLEEP_MS: u64 = 4;

// The names of a patch, which the mixer has by number: its place in Sound::names.
struct Names {
    patch: &'static str,
    presets: Vec<String>,
    inputs: Vec<String>,
    once: f32, // seconds it lasts, of one that is played once
}

#[cfg(not(target_arch = "wasm32"))]
enum AudioCmd {
    Heard(Vec<Heard>, Land),
    Volume(f32),
}

enum Player {
    #[cfg(not(target_arch = "wasm32"))]
    Thread { to: Sender<AudioCmd>, thread: JoinHandle<()> },
    #[cfg(target_arch = "wasm32")]
    Page { mixer: Mixer, device: fangsound::Device, buf: Vec<i16> },
    Here { mixer: Mixer, owed: f64, kept: Vec<i16>, file: Option<String>, volume: f32 },
}

pub struct Sound {
    player: Option<Player>,
    names: Vec<Names>,
    emitters: Vec<Emitter>,
    once: Once, // what rings
    log: bool,
    since: f32,
    seconds: f64,
    struck: f64, // Skies::time a frame ago
    land: Land,  // what is about the ear
    echoing: Echoing, // and the walls there
    looked: f32, // seconds since it was looked at
}

fn on(name: &str) -> bool {
    match std::env::var(name) {
        Ok(v) => v.trim() == "1",
        Err(_) => false,
    }
}

fn read(file: &str) -> Result<String, String> {
    match std::fs::read_to_string(file) {
        Ok(t) => Ok(t),
        Err(_) => Err(format!("cannot read {} (start the program in the folder that has sounds/)", file)),
    }
}

fn load_one(name: &'static str) -> Result<(Names, Patch, Vec<Preset>), String> {
    let file = format!("sounds/{}.patch", name);
    let patch = parse_patch(&file, &read(&file)?)?;
    if patch.inputs.len() > MAX_INPUTS {
        return Err(format!("{}: {} inputs, and the mixer takes {} (MAX_INPUTS in fangsynth/src/mix.rs)", file, patch.inputs.len(), MAX_INPUTS));
    }
    let file = format!("sounds/{}.presets", name);
    let presets = parse_presets(&file, &read(&file)?, &patch)?;
    let mut n = Names { patch: name, presets: Vec::new(), inputs: Vec::new(), once: patch.once };
    for p in &presets {
        n.presets.push(p.name.clone());
    }
    for p in &patch.inputs {
        n.inputs.push(p.name.clone());
    }
    Ok((n, patch, presets))
}

// Every patch that can be read, and what is wrong with the others.
fn load(mixer: &mut Mixer, names: &mut Vec<Names>) -> Vec<String> {
    let mut wrong = Vec::new();
    for i in 0..PATCHES.len() {
        match load_one(PATCHES[i]) {
            Ok((n, patch, presets)) => {
                names.push(n);
                mixer.add(patch, presets);
            }
            Err(e) => wrong.push(e),
        }
    }
    wrong
}

// The same for a game that starts: false if there is nothing to be heard.
fn loaded(mixer: &mut Mixer, names: &mut Vec<Names>, tell: bool) -> bool {
    let wrong = load(mixer, names);
    if tell && names.is_empty() {
        eprintln!("worldvk: no sound: {}", wrong[0]);
    } else if tell {
        for e in &wrong {
            eprintln!("worldvk: a sound is left out: {}", e);
        }
    }
    !names.is_empty()
}

// `worldvk --check-sounds`: reads every sound as a game does, and starts none.
pub fn check() -> bool {
    let mut names = Vec::new();
    let wrong = load(&mut Mixer::new(), &mut names);
    for e in &wrong {
        println!("FAIL {}", e);
    }
    println!("{} {} of {} sounds can be heard", if wrong.is_empty() { "PASS" } else { "FAIL" }, names.len(), PATCHES.len());
    wrong.is_empty()
}

// The thread: as many samples as the device wants, until the other end of the channel is gone.
#[cfg(not(target_arch = "wasm32"))]
fn play(mut mixer: Mixer, lists: Receiver<AudioCmd>, hidden: bool, initial_vol: Option<f32>) {
    let mut device = match fangsound::Device::open_stereo_with_volume(hidden, initial_vol) {
        Some(d) => d,
        None => return,
    };
    let mut samples: Vec<i16> = Vec::new();
    loop {
        loop {
            match lists.try_recv() {
                Ok(AudioCmd::Heard(l, land)) => {
                    mixer.land = land;
                    mixer.hear(&l);
                }
                Ok(AudioCmd::Volume(v)) => device.set_volume(v),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        match device.wanted() {
            Some(n) => {
                samples.clear();
                samples.resize(n * 2, 0);
                mixer.render(&mut samples);
                device.push(&samples);
            }
            None => return,
        }
        std::thread::sleep(Duration::from_millis(SLEEP_MS));
    }
}

// The player of a window.
#[cfg(not(target_arch = "wasm32"))]
fn window_player(mixer: Mixer, hidden: bool, volume: Option<f32>) -> Option<Player> {
    let (to, lists) = channel();
    Some(Player::Thread { to: to, thread: std::thread::spawn(move || play(mixer, lists, hidden, volume)) })
}

#[cfg(target_arch = "wasm32")]
fn window_player(mixer: Mixer, hidden: bool, volume: Option<f32>) -> Option<Player> {
    match fangsound::Device::open_stereo_with_volume(hidden, volume) {
        Some(device) => Some(Player::Page { mixer: mixer, device: device, buf: Vec::new() }),
        None => None,
    }
}

fn named(all: &Vec<String>, name: &str) -> Option<usize> {
    for i in 0..all.len() {
        if all[i] == name {
            return Some(i);
        }
    }
    None
}

impl Sound {
    // `window`: whether there is one, and whether it is hidden.
    pub fn new(window: Option<bool>) -> Sound {
        let mut s = Sound { player: None, names: Vec::new(), emitters: Vec::new(), once: Once::new(), log: on("FANG_VK_SOUND_LOG"), since: 0.0, seconds: 0.0, struck: 0.0, land: NOWHERE, echoing: Echoing::new(), looked: LIE_EVERY };
        if !on("FANG_VK_SOUND") {
            return s;
        }
        let mut mixer = Mixer::new();
        mixer.hush = HUSH;
        if !loaded(&mut mixer, &mut s.names, true) {
            return s;
        }
        s.player = match window {
            Some(hidden) => window_player(mixer, hidden, None),
            None => Some(Player::Here { mixer: mixer, owed: 0.0, kept: Vec::new(), file: std::env::var("FANG_VK_SOUND_WAV").ok(), volume: 1.0 }),
        };
        s
    }

    // Window mode initializer with explicit enable & initial volume (0..1) so sound can be toggled/adjusted live.
    pub fn new_with(window: Option<bool>, enabled: bool, volume: f32) -> Sound {
        let mut s = Sound { player: None, names: Vec::new(), emitters: Vec::new(), once: Once::new(), log: on("FANG_VK_SOUND_LOG"), since: 0.0, seconds: 0.0, struck: 0.0, land: NOWHERE, echoing: Echoing::new(), looked: LIE_EVERY };
        let initial = if enabled { volume.max(0.0).min(1.0) } else { 0.0 };
        if window.is_none() && !enabled {
            return s;
        }
        let mut mixer = Mixer::new();
        mixer.hush = HUSH;
        if !loaded(&mut mixer, &mut s.names, enabled) {
            return s;
        }
        s.player = match window {
            Some(hidden) => window_player(mixer, hidden, Some(initial)),
            None => Some(Player::Here { mixer: mixer, owed: 0.0, kept: Vec::new(), file: std::env::var("FANG_VK_SOUND_WAV").ok(), volume: initial }),
        };
        s
    }

    // Live volume/mute update.
    pub fn set_volume(&mut self, enabled: bool, volume: f32) {
        let v = if enabled { volume.max(0.0).min(1.0) } else { 0.0 };
        let gone = match self.player.as_mut() {
            #[cfg(not(target_arch = "wasm32"))]
            Some(Player::Thread { to, .. }) => to.send(AudioCmd::Volume(v)).is_err(),
            #[cfg(target_arch = "wasm32")]
            Some(Player::Page { device, .. }) => {
                device.set_volume(v);
                false
            }
            Some(Player::Here { volume: cur, .. }) => {
                *cur = v;
                false
            }
            None => false,
        };
        if gone {
            self.player = None;
        }
    }

    // The sounds near by take the way that was found for them: from the doorway they come through, and as dull as the walls make them.
    fn take_ways(&mut self, ear: [f64; 3]) {
        let mut asked = 0;
        for b in &self.once.bare {
            let d = [(b.to[0] - ear[0]) / GU, (b.to[1] - ear[1]) / GU, (b.to[2] - ear[2]) / GU];
            let near = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() as f32;
            if near < AT_HAND {
                continue;
            }
            let way = match self.echoing.way(b.key, b.to, &mut asked) {
                Some(w) => w,
                None => break,
            };
            if let Some(e) = self.emitters.iter_mut().find(|e| e.key == b.key) {
                // (a wall at its true strength would leave nothing to hear: the root of it)
                e.gain = b.gain * way.gain.max(0.0).sqrt();
                e.passes = b.passes.min(way.hz);
                if !way.direct {
                    let far = e.at.length() - near + way.long;
                    e.at = Vec3::new(way.from[0], way.from[2], way.from[1]) * far.max(near);
                }
            }
        }
        self.echoing.done();
    }

    // `dazed`: Blasts::dazed, by which everything is dull and faint.
    fn heard(&self, right: Vec3, dazed: f32) -> Vec<Heard> {
        // full for the first half, then it clears
        let dull = (dazed * 2.0).max(0.0).min(1.0);
        // (in a room the walls are near: they give all of it back)
        let how = Loud { land: LOUD.land * (1.0 - self.land.of[fangsynth::land::ROOM]), ..LOUD };
        let mut out: Vec<Heard> = Vec::new();
        for e in &self.emitters {
            let patch = match self.names.iter().position(|n| n.patch == e.patch) {
                Some(p) => p,
                None => continue,
            };
            let names = &self.names[patch];
            if let Some(age) = e.once {
                if age > names.once + 0.1 {
                    continue; // it is over: a little later here, so that it is never begun again
                }
            }
            let mut spot = match e.side {
                Some(side) => Spot { side: side, ..HERE },
                None if e.reach > 0.0 => place_loud(e.at, right, e.near, e.reach, &how),
                None => place(e.at, right, e.near),
            };
            spot.gain *= e.gain;
            if e.reach > 0.0 && spot.gain <= 0.0 {
                continue; // too far off: it takes no voice
            }
            spot.yields = BACKGROUND.contains(&e.patch);
            if e.reach <= 0.0 && e.once.is_some() && e.side.is_none() && e.patch != "thunder" {
                // (under the open sky a step or a door rings hardly at all)
                let shut = 1.0 - self.echoing.open;
                spot.wet = IN_A_ROOM * if self.land.traced.look > 0 { shut * shut } else { self.land.of[fangsynth::land::ROOM] };
            }
            spot.hz = spot.hz.min(e.passes);
            // (not the tone in the ears, and not the first crack of what dazed them)
            if dull > 0.0 && !(e.patch == "blast" && (e.preset == "ears" || e.once.unwrap_or(1.0) < 0.25)) {
                spot.gain *= 1.0 - 0.67 * dull;
                spot.hz = spot.hz.min(700.0 * exp2((1.0 - dull) * 4.7));
            }
            let shift = doppler(e.at, e.motion);
            let mut inputs = [0.0f32; MAX_INPUTS];
            for (name, value) in &e.inputs {
                if let Some(i) = named(&names.inputs, name) {
                    inputs[i] = if *name == "rpm" { *value * shift } else { *value };
                }
            }
            out.push(Heard { key: e.key, patch: patch, preset: named(&names.presets, e.preset).unwrap_or(0), spot: spot, inputs: inputs });
        }
        out
    }

    // In a shared world, what the server says is heard once (netplay's Session::heard), before the frame's sounds.
    pub fn told(&mut self, game: &Game, list: &[netplay::Heard]) {
        if self.player.is_none() {
            return;
        }
        for h in list {
            let what = match h.what {
                netplay::BELL => Told::Bell,
                netplay::FALL => Told::Fall,
                netplay::CRASH => Told::Crash,
                netplay::THUD => Told::Thud,
                netplay::CRACK => Told::Breaks(h.loud),
                _ => continue,
            };
            self.once.told(game, what, h.at);
        }
    }

    // Once a frame, after the game's update.
    pub fn frame(&mut self, game: &Game, dt: f32) {
        if self.player.is_none() {
            return;
        }
        sounding::sounds(game, &mut self.once, dt, &mut self.emitters);
        let dazed = match &game.survival {
            Some(s) if !s.dead => s.blasts.dazed as f32,
            _ => 0.0,
        };
        self.looked += dt;
        if self.looked >= LIE_EVERY {
            self.looked = 0.0;
            self.land.of = sounding::lie(&game.world, game.cam.x, game.cam.y, game.cam.alt);
        }
        let right = game.cam_orient.rotate(Vec3::new(1.0, 0.0, 0.0));
        // (on foot the ear is the figure's, whose camera may be behind it)
        let ear = if let Some(q) = &game.squad { [q.view.at[0], q.view.at[1], q.view.at[2] + 250.0] } else if game.char_mode { [game.ch.x, game.ch.y, game.ch.z + 50.0] } else { [game.cam.x, game.cam.y, game.cam.alt] };
        self.echoing.step(&game.world, ear, dt);
        self.land.traced = self.echoing.now(right);
        self.take_ways(ear);
        let list = self.heard(right, dazed);
        self.seconds += dt as f64;
        self.since += dt;
        if self.log {
            self.say_new(game, &list);
        }
        self.struck = match &game.skies {
            Some(s) => s.time,
            None => 0.0,
        };
        if self.log && self.since >= 1.0 {
            self.since = 0.0;
            self.say(&list);
        }
        let mut gone = false;
        match self.player.as_mut() {
            #[cfg(not(target_arch = "wasm32"))]
            Some(Player::Thread { to, .. }) => gone = to.send(AudioCmd::Heard(list, self.land)).is_err(), // no device, or it was unplugged
            #[cfg(target_arch = "wasm32")]
            Some(Player::Page { mixer, device, buf }) => {
                mixer.land = self.land;
                mixer.hear(&list);
                match device.wanted() {
                    Some(n) => {
                        buf.clear();
                        buf.resize(2 * n, 0);
                        mixer.render(buf);
                        device.push(buf);
                    }
                    None => gone = true,
                }
            }
            Some(Player::Here { mixer, owed, kept, file, volume }) => {
                mixer.land = self.land;
                mixer.hear(&list);
                *owed += (dt as f64) * (RATE as f64);
                let n = *owed as usize;
                *owed -= n as f64;
                let mut samples = vec![0i16; 2 * n];
                mixer.render(&mut samples);
                if *volume < 0.999 {
                    let g = (*volume * 256.0 + 0.5) as i32;
                    for i in 0..samples.len() {
                        samples[i] = ((samples[i] as i32) * g / 256) as i16;
                    }
                }
                if file.is_some() {
                    kept.extend_from_slice(&samples);
                }
            }
            None => {}
        }
        if gone {
            self.player = None;
        }
    }

    // What happened in the survival game, what of it is not heard and why, and every sound that begins now.
    fn say_new(&self, game: &Game, list: &Vec<Heard>) {
        if let Some(s) = &game.survival {
            for e in &s.events {
                // hunger, thirst and bleeding hurt in every step
                if e.x != s.player.x || e.y != s.player.y || name_of(e.kind) != "hurt" {
                    eprintln!("worldvk: event at {:.2} s: {}", self.seconds, name_of(e.kind));
                }
            }
        }
        if let Some(s) = &game.skies {
            for c in &s.claps {
                if c.strike.t >= self.struck {
                    let state = if c.quiet { "silent (louder ones ring)" } else { "to come" };
                    eprintln!("worldvk: strike at {:.2} s: {:.0} units away, thunder at {:.2} s, level {:.2}, {}", self.seconds + c.strike.t - s.time, c.away, self.seconds + c.due - s.time, c.level, state);
                }
            }
        }
        for q in &self.once.quiet {
            eprintln!("worldvk: silent at {:.2} s: {} ({})", self.seconds, name_of(q.0), q.1);
        }
        for e in &self.emitters {
            if e.once != Some(0.0) {
                continue;
            }
            for h in list {
                if h.key == e.key {
                    eprintln!("worldvk: once at {:.2} s: {}/{} #{} gain {:.3} side {:.2} hz {:.0} {:?}", self.seconds, e.patch, e.preset, h.key, h.spot.gain, h.spot.side, h.spot.hz, e.inputs);
                }
            }
        }
    }

    fn say(&self, list: &Vec<Heard>) {
        let l = &self.land.of;
        let mut line = format!("worldvk: sound at {:.1} s: land open {:.2} woods {:.2} town {:.2} hills {:.2} room {:.2}", self.seconds, l[0], l[1], l[2], l[3], l[4]);
        for h in list {
            let n = &self.names[h.patch];
            if n.once > 0.0 {
                continue; // say_new has said it
            }
            line.push_str(&format!(" | {}/{} #{} gain {:.3} side {:.2} hz {:.0}", n.patch, n.presets[h.preset], h.key, h.spot.gain, h.spot.side, h.spot.hz));
            for i in 0..n.inputs.len() {
                line.push_str(&format!(" {} {:.2}", n.inputs[i], h.inputs[i]));
            }
        }
        eprintln!("{}", line);
        eprintln!("worldvk: walls at {:.1} s: {}", self.seconds, self.echoing.say());
    }

    // The end of the run: the thread closes the device, the file is written.
    pub fn close(&mut self) {
        match self.player.take() {
            #[cfg(not(target_arch = "wasm32"))]
            Some(Player::Thread { to, thread }) => {
                drop(to);
                let _ = thread.join();
            }
            Some(Player::Here { mixer, kept, file: Some(file), .. }) => match std::fs::write(file.as_str(), wav::encode(&kept)) {
                Ok(_) => eprintln!("worldvk: wrote {} ({:.1} s of sound, {} sounds found no voice)", file, kept.len() as f64 / 2.0 / (RATE as f64), mixer.dropped),
                Err(_) => eprintln!("worldvk: cannot write {}", file),
            },
            _ => {}
        }
    }
}
