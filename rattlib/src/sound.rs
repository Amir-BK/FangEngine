// Sound: the calls of App and the mixer. A call only notes what was asked; at the end of the frame the calls are carried out in
// order, each start is one line of text, and the frame's samples are mixed (mono, synth::RATE, whole-number sums). Nothing here
// touches a device: in a window the samples go to the Backend.

use crate::app::{hex, App};
use crate::report::*;
use crate::synth::{self, Measure, Pitch, Tone, Wave, MAX_TONE_SECONDS, RATE, READY};
use crate::wav;

// A sound that can be played: one of the ready ones, or what app.sound, app.music and app.load_sound give.
#[derive(Clone, Copy, PartialEq)]
pub struct Sound(pub usize);

impl Sound {
    pub const JUMP: Sound = Sound(0);
    pub const COIN: Sound = Sound(1);
    pub const HIT: Sound = Sound(2);
    pub const SHOOT: Sound = Sound(3);
    pub const EXPLOSION: Sound = Sound(4);
    pub const CLICK: Sound = Sound(5);
    pub const WIN: Sound = Sound(6);
    pub const LOSE: Sound = Sound(7);
    pub const BOUNCE: Sound = Sound(8);
    pub const POWERUP: Sound = Sound(9);
}

const MAX_SOUNDS: usize = 1000;
const MAX_VOICES: usize = 32;
const MAX_CALLS_A_FRAME: usize = 200;
const EVERY_FRAMES: u32 = 5;
const AUDIBLE: i32 = 164; // half a percent of full scale: nothing above it is silence
const UNIT: i32 = 256; // the gain of volume 1
const HASH_START: u32 = 2166136261;

// What a sound was made from, so that making it again costs nothing.
#[derive(PartialEq)]
enum Recipe {
    Ready,
    Tone(Tone),
    Notes(Wave, f32, String),
    File(String),
}

struct Clip {
    name: String,
    recipe: Recipe,
    samples: Vec<i16>, // a ready one is empty until it is first played
    measure: Measure,
    count: u32, // how often it was started
    last_start: u32,
    in_a_row: u32, // frames running in which it was started
}

#[derive(Clone, Copy)]
struct Voice {
    sound: usize,
    pos: u64,  // in the samples, 16 bits of fraction
    step: u64, // the same, per sample of the mix: the pitch
    gain: i32, // UNIT is the sound as it is
    volume: f32,
    pitch: f32,
    looping: bool,
    heard: bool,
    done: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Play,
    Loop,
    Stop,
    StopAll,
}

#[derive(Clone, Copy)]
struct Call {
    act: Act,
    sound: usize,
    volume: f32,
    pitch: f32,
}

pub(crate) struct Audio {
    clips: Vec<Clip>,
    calls: Vec<Call>, // of this frame
    volume: Option<f32>, // waiting for the next play
    pitch: Option<f32>,
    voices: Vec<Voice>,
    pub(crate) started: u32,
    hash: u32,
    pub(crate) wav: Option<String>, // --wav FILE
    pub(crate) keep: bool,          // the whole mix is kept
    mixed: Vec<i16>,
    pub(crate) block: Vec<i16>, // the last frame's samples
    owed: f32,                  // a part of a sample, where the time of a frame decides how many
    sum: Vec<i32>,
}

fn percent_of_full(v: i64) -> i64 {
    (v * 100 + 16383) / 32767
}

impl Audio {
    pub(crate) fn new() -> Audio {
        let mut clips: Vec<Clip> = Vec::new();
        for i in 0..READY.len() {
            clips.push(Audio::clip(READY[i], Recipe::Ready, Vec::new()));
        }
        Audio {
            clips: clips,
            calls: Vec::new(),
            volume: None,
            pitch: None,
            voices: Vec::new(),
            started: 0,
            hash: HASH_START,
            wav: None,
            keep: false,
            mixed: Vec::new(),
            block: Vec::new(),
            owed: 0.0,
            sum: Vec::new(),
        }
    }

    fn clip(name: &str, recipe: Recipe, samples: Vec<i16>) -> Clip {
        let measure = synth::measure(&samples);
        Clip { name: name.to_string(), recipe: recipe, samples: samples, measure: measure, count: 0, last_start: 0, in_a_row: 0 }
    }

    fn render_ready(&mut self, i: usize) {
        if i < READY.len() && self.clips[i].samples.is_empty() {
            self.clips[i].samples = synth::ready(i);
            self.clips[i].measure = synth::measure(&self.clips[i].samples);
        }
    }

    // How many samples a frame of `seconds` stands for, carrying the part that is left over.
    pub(crate) fn samples_for(&mut self, seconds: f32) -> usize {
        let want = seconds.max(0.0).min(0.1) * (RATE as f32) + self.owed;
        let n = want.floor();
        self.owed = want - n;
        n as usize
    }

    // ---- the end of a frame ----

    // Carries out the frame's calls and mixes `n` samples into `block`.
    pub(crate) fn frame(&mut self, frame: u32, n: usize, report: &mut Report) {
        if self.volume.take().is_some() {
            report.warn(frame, WARN_ARGUMENT, "", "volume() was not followed by play() or play_loop() in this frame");
        }
        if self.pitch.take().is_some() {
            report.warn(frame, WARN_ARGUMENT, "", "pitch() was not followed by play() or play_loop() in this frame");
        }
        for i in 0..self.calls.len() {
            let c = self.calls[i];
            match c.act {
                Act::Play => {
                    if self.clips[c.sound].last_start != frame {
                        self.start(frame, c, report);
                    }
                }
                Act::Loop => {
                    let mut there = false;
                    for k in 0..self.voices.len() {
                        if self.voices[k].looping && self.voices[k].sound == c.sound {
                            there = true;
                            self.set_voice(k, c.volume, c.pitch);
                        }
                    }
                    if !there {
                        self.start(frame, c, report);
                    }
                }
                Act::Stop => self.stop(frame, c.sound, report),
                Act::StopAll => {
                    while !self.voices.is_empty() {
                        let s = self.voices[0].sound;
                        self.stop(frame, s, report);
                    }
                }
            }
        }
        self.calls.clear();
        self.mix(frame, n, report);
    }

    fn set_voice(&mut self, k: usize, volume: f32, pitch: f32) {
        let v = &mut self.voices[k];
        v.volume = volume;
        v.pitch = pitch;
        v.gain = (volume * (UNIT as f32) + 0.5) as i32;
        v.step = (pitch * 65536.0 + 0.5) as u64;
    }

    fn start(&mut self, frame: u32, c: Call, report: &mut Report) {
        let looping = c.act == Act::Loop;
        self.render_ready(c.sound);
        if self.voices.len() >= MAX_VOICES {
            let mut oldest: Option<usize> = None;
            for k in 0..self.voices.len() {
                if !self.voices[k].looping {
                    oldest = Some(k);
                    break;
                }
            }
            match oldest {
                Some(k) => {
                    self.voices.remove(k);
                }
                None => return,
            }
        }
        self.voices.push(Voice { sound: c.sound, pos: 0, step: 65536, gain: UNIT, volume: 1.0, pitch: 1.0, looping: looping, heard: false, done: false });
        let k = self.voices.len() - 1;
        self.set_voice(k, c.volume, c.pitch);
        let gain = self.voices[k].gain;
        let clip = &mut self.clips[c.sound];
        clip.in_a_row = if clip.last_start != 0 && clip.last_start == frame.wrapping_sub(1) { clip.in_a_row.saturating_add(1) } else { 1 };
        clip.last_start = frame;
        clip.count = clip.count.saturating_add(1);
        self.started = self.started.saturating_add(1);
        let peak = (clip.measure.peak as i64) * (gain as i64) / (UNIT as i64);
        let loudness = (clip.measure.loudness as i64) * (gain as i64) / (UNIT as i64);
        let length = (clip.samples.len() as f32) / (RATE as f32) / c.pitch;
        let mut line = format!("sound frame={} name={} length={} peak={}% loudness={}%", frame, clip.name, fixed(length, 2), percent_of_full(peak), percent_of_full(loudness));
        match clip.measure.pitch {
            Pitch::Hz(a, b) => {
                let from = ((a as f32) * c.pitch + 0.5) as i32;
                let to = ((b as f32) * c.pitch + 0.5) as i32;
                if (to - from).abs() * 50 <= from {
                    line.push_str(&format!(" hz={}", from));
                } else {
                    line.push_str(&format!(" hz={}..{}", from, to));
                }
            }
            Pitch::Noise => line.push_str(" hz=noise"),
            Pitch::None => {}
        }
        if c.volume != 1.0 {
            line.push_str(&format!(" volume={}", fixed(c.volume, 2)));
        }
        if c.pitch != 1.0 {
            line.push_str(&format!(" pitch={}", fixed(c.pitch, 2)));
        }
        if looping {
            line.push_str(" loop=true");
        }
        report.line(&line);
        if clip.in_a_row >= EVERY_FRAMES {
            let detail = format!("\"{}\" was started in {} frames running; a player hears a buzz: use app.pressed (not down), a cooldown, or app.play_loop", clip.name, EVERY_FRAMES);
            report.warn(frame, WARN_EVERY, &clip.name, &detail);
        }
        // a loop that begins at volume 0 may be turned up later: that is told at its end, if it never sounded
        if peak < AUDIBLE as i64 && (!looping || (clip.measure.peak as i64) < AUDIBLE as i64) {
            let detail = format!("\"{}\" makes no sound: its peak is {}% of full scale at volume {}; check the volume, and the length, or the file", clip.name, percent_of_full(peak), fixed(c.volume, 2));
            report.warn(frame, WARN_SILENT, &clip.name, &detail);
        }
    }

    // Says so if a loop that goes never sounded.
    fn went(&self, frame: u32, v: &Voice, report: &mut Report) {
        if v.looping && !v.heard {
            let name = &self.clips[v.sound].name;
            let detail = format!("the loop \"{}\" was never heard: its volume stayed 0", name);
            report.warn(frame, WARN_SILENT, name, &detail);
        }
    }

    fn stop(&mut self, frame: u32, sound: usize, report: &mut Report) {
        let mut any = false;
        let mut k = 0;
        while k < self.voices.len() {
            if self.voices[k].sound == sound {
                let v = self.voices.remove(k);
                self.went(frame, &v, report);
                any = true;
            } else {
                k += 1;
            }
        }
        if any {
            let line = format!("stop frame={} name={}", frame, self.clips[sound].name);
            report.line(&line);
        }
    }

    // The end of the run.
    pub(crate) fn end(&mut self, frame: u32, report: &mut Report) {
        for k in 0..self.voices.len() {
            let v = self.voices[k];
            self.went(frame, &v, report);
        }
    }

    fn mix(&mut self, frame: u32, n: usize, report: &mut Report) {
        self.sum.clear();
        self.sum.resize(n, 0);
        let mut loudest = 0i64;
        let mut loudest_sound = 0;
        for k in 0..self.voices.len() {
            let mut v = self.voices[k];
            let samples = &self.clips[v.sound].samples;
            let len = samples.len() as u64;
            let mut here = 0i64;
            for i in 0..n {
                let mut at = v.pos >> 16;
                if at >= len {
                    if !v.looping || len == 0 {
                        break;
                    }
                    v.pos %= len << 16;
                    at = v.pos >> 16;
                }
                let a = samples[at as usize] as i64;
                let next = if at + 1 < len {
                    at + 1
                } else if v.looping {
                    0
                } else {
                    at
                };
                let b = samples[next as usize] as i64;
                let s = a + (b - a) * ((v.pos & 0xffff) as i64) / 65536;
                let out = s * (v.gain as i64) / (UNIT as i64);
                self.sum[i] = self.sum[i].saturating_add(out as i32);
                here = here.max(out.abs());
                v.pos += v.step;
            }
            v.heard = v.heard || here >= AUDIBLE as i64;
            v.done = !v.looping && (v.pos >> 16) >= len;
            self.voices[k] = v;
            if here > loudest {
                loudest = here;
                loudest_sound = v.sound;
            }
        }
        self.block.clear();
        let mut top = 0i64;
        for i in 0..n {
            let s = self.sum[i] as i64;
            top = top.max(s.abs());
            let out = s.max(-32767).min(32767) as i16;
            self.block.push(out);
            self.hash = (self.hash ^ (out as u16 as u32)).wrapping_mul(16777619);
        }
        if top > 32767 {
            let mut playing = String::new();
            for k in 0..self.voices.len() {
                playing.push(' ');
                playing.push_str(&self.clips[self.voices[k].sound].name);
            }
            let name = self.clips[loudest_sound].name.clone();
            let detail = format!("the sounds add up to {}% of full scale and are cut off; playing:{}; give some a smaller app.volume(...)", percent_of_full(top), playing);
            report.warn(frame, WARN_LOUD, &name, &detail);
        }
        if self.keep {
            self.mixed.extend_from_slice(&self.block);
        }
        let mut k = 0;
        while k < self.voices.len() {
            if self.voices[k].done {
                self.voices.remove(k);
            } else {
                k += 1;
            }
        }
    }

    // ---- what the text says ----

    // The lines of `look`: what sounds now.
    pub(crate) fn look(&self, frame: u32, report: &mut Report) {
        for k in 0..self.voices.len() {
            let v = self.voices[k];
            let clip = &self.clips[v.sound];
            let second = (RATE as f32) * v.pitch;
            let len = clip.samples.len() as u64;
            let at = if len == 0 { 0 } else { (v.pos >> 16) % len };
            let mut line = format!("playing frame={} name={} at={} length={}", frame, clip.name, fixed((at as f32) / second, 2), fixed((len as f32) / second, 2));
            if v.volume != 1.0 {
                line.push_str(&format!(" volume={}", fixed(v.volume, 2)));
            }
            if v.pitch != 1.0 {
                line.push_str(&format!(" pitch={}", fixed(v.pitch, 2)));
            }
            if v.looping {
                line.push_str(" loop=true");
            }
            report.line(&line);
        }
    }

    // What `expect sound.NAME` and `expect playing.NAME` compare with; None for any other name.
    pub(crate) fn answer(&self, name: &str) -> Option<Result<Value, String>> {
        let counted = name.starts_with("sound.");
        if !counted && !name.starts_with("playing.") {
            return None;
        }
        let what = &name[name.find('.').unwrap_or(0) + 1..];
        let mut found = false;
        let mut count = 0u32;
        for i in 0..self.clips.len() {
            if self.clips[i].name == what {
                found = true;
                count = count.saturating_add(self.clips[i].count);
            }
        }
        if !found {
            let mut known = String::new();
            for i in 0..self.clips.len() {
                known.push(' ');
                known.push_str(&self.clips[i].name);
            }
            return Some(Err(format!("there is no sound {}; the sounds are:{}", what, known)));
        }
        if counted {
            return Some(Ok(Value::Int(count.min(2_000_000_000) as i32)));
        }
        let mut playing = false;
        for k in 0..self.voices.len() {
            playing = playing || self.clips[self.voices[k].sound].name == what;
        }
        Some(Ok(Value::Bool(playing)))
    }

    // The part of the last line about sound: nothing when there was none.
    pub(crate) fn summary(&self) -> String {
        if self.started == 0 {
            return String::new();
        }
        format!(" sounds={} audio={}", self.started, hex(self.hash))
    }

    // The names asked to be played in this frame, for --help (which carries nothing out).
    pub(crate) fn asked(&self) -> String {
        let mut s = String::new();
        for i in 0..self.calls.len() {
            let c = self.calls[i];
            if c.act == Act::Play || c.act == Act::Loop {
                if !s.is_empty() {
                    s.push(' ');
                }
                s.push_str(&self.clips[c.sound].name);
            }
        }
        s
    }

    // Writes --wav FILE, and says so if the run made any sound (so that the text of a silent program does not change); false
    // when it cannot be written.
    pub(crate) fn save(&mut self, frame: u32, report: &mut Report) -> bool {
        let file = match self.wav.take() {
            Some(f) => f,
            None => return true,
        };
        match std::fs::write(file.as_str(), wav::encode(&self.mixed)) {
            Ok(_) if self.started == 0 => true,
            Ok(_) => {
                let mut top = 0i64;
                for i in 0..self.mixed.len() {
                    top = top.max((self.mixed[i] as i64).abs());
                }
                let s = format!("wav file={} seconds={} peak={}%", file, fixed((self.mixed.len() as f32) / (RATE as f32), 2), percent_of_full(top));
                report.line(&s);
                true
            }
            Err(e) => {
                let s = format!("fail frame={} wav=\"{}\" cannot be written: {} (does the folder exist?)", frame, file, e);
                report.line(&s);
                false
            }
        }
    }

    // Adds a made sound, or changes the one of that name.
    fn keep_sound(&mut self, name: &str, recipe: Recipe, samples: Vec<i16>) -> Sound {
        for i in READY.len()..self.clips.len() {
            if self.clips[i].name == name {
                self.clips[i].measure = synth::measure(&samples);
                self.clips[i].samples = samples;
                self.clips[i].recipe = recipe;
                return Sound(i);
            }
        }
        self.clips.push(Audio::clip(name, recipe, samples));
        Sound(self.clips.len() - 1)
    }

    fn made(&self, name: &str, recipe: &Recipe) -> Option<Sound> {
        for i in READY.len()..self.clips.len() {
            if self.clips[i].name == name && self.clips[i].recipe == *recipe {
                return Some(Sound(i));
            }
        }
        None
    }
}

// `v` inside lo..hi; false when it was not (a NaN becomes lo).
fn within(v: &mut f32, lo: f32, hi: f32) -> bool {
    if *v >= lo && *v <= hi {
        return true;
    }
    *v = if *v > hi { hi } else { lo };
    false
}

impl App {
    // ---- sound: playing ----

    // Starts `sound` once, from its beginning. The same sound starts at most once in a frame.
    pub fn play(&self, sound: Sound) {
        self.sound_call(Act::Play, sound);
    }

    // Plays `sound` again and again until stop. While it loops, calling this again only sets its volume and pitch.
    pub fn play_loop(&self, sound: Sound) {
        self.sound_call(Act::Loop, sound);
    }

    // Ends `sound`, loop or not. Nothing happens if it is not playing.
    pub fn stop(&self, sound: Sound) {
        self.sound_call(Act::Stop, sound);
    }

    pub fn stop_all(&self) {
        self.sound_call(Act::StopAll, Sound(0));
    }

    // For the next play or play_loop: 1 is the sound as it is, 0.5 half as loud, up to 4.
    pub fn volume(&self, volume: f32) -> &App {
        let mut v = volume;
        if !within(&mut v, 0.0, 4.0) {
            let d = format!("volume({}): from 0 to 4, where 1 is the sound as it is", volume);
            self.report.borrow_mut().warn(self.frame, WARN_ARGUMENT, "", &d);
        }
        self.audio.borrow_mut().volume = Some(v);
        self
    }

    // For the next play or play_loop: 2 is twice as high and half as long, 0.5 an octave lower; 0.25 to 4.
    pub fn pitch(&self, pitch: f32) -> &App {
        let mut p = pitch;
        if !within(&mut p, 0.25, 4.0) {
            let d = format!("pitch({}): from 0.25 to 4, where 1 is the sound as it is", pitch);
            self.report.borrow_mut().warn(self.frame, WARN_ARGUMENT, "", &d);
        }
        self.audio.borrow_mut().pitch = Some(p);
        self
    }

    fn sound_call(&self, act: Act, sound: Sound) {
        let mut audio = self.audio.borrow_mut();
        let volume = audio.volume.take();
        let pitch = audio.pitch.take();
        if (act == Act::Stop || act == Act::StopAll) && (volume.is_some() || pitch.is_some()) {
            self.report.borrow_mut().warn(self.frame, WARN_ARGUMENT, "", "volume() and pitch() go before play() or play_loop(), not before stop");
        }
        if sound.0 >= audio.clips.len() {
            self.report.borrow_mut().warn(self.frame, WARN_ARGUMENT, "", "that Sound is not of this app: use Sound::JUMP and its kin, or what app.sound, music or load_sound gave");
            return;
        }
        if audio.calls.len() >= MAX_CALLS_A_FRAME {
            let d = format!("more than {} sound calls in one frame; the rest are dropped", MAX_CALLS_A_FRAME);
            self.report.borrow_mut().warn(self.frame, WARN_ARGUMENT, "", &d);
            return;
        }
        audio.calls.push(Call { act: act, sound: sound.0, volume: volume.unwrap_or(1.0), pitch: pitch.unwrap_or(1.0) });
    }

    // ---- sound: making (before the loop; asking again for the same costs nothing) ----

    // The name as the text writes it, and whether it may be used.
    fn sound_name(&mut self, name: &str) -> String {
        let mut clean = String::new();
        for ch in name.chars() {
            clean.push(if ch.is_whitespace() || ch == '=' || ch == '"' { '_' } else { ch });
        }
        if clean.is_empty() {
            clean.push_str("sound");
        }
        if clean != name {
            let d = format!("the sound name \"{}\" has a space, = or \" in it (or is empty); it is written {}", name, clean);
            self.report.get_mut().warn(self.frame, WARN_ARGUMENT, &clean, &d);
        }
        for i in 0..READY.len() {
            if clean == READY[i] {
                let d = format!("\"{}\" is the name of a ready sound; give yours another, or the text and expect mean both", clean);
                self.report.get_mut().warn(self.frame, WARN_TWICE, &clean, &d);
            }
        }
        clean
    }

    fn full_of_sounds(&mut self) -> bool {
        if self.audio.get_mut().clips.len() < MAX_SOUNDS {
            return false;
        }
        let d = format!("more than {} sounds were made: make each once, before the loop", MAX_SOUNDS);
        self.report.get_mut().warn(self.frame, WARN_ARGUMENT, "", &d);
        true
    }

    // A sound of your own from plain numbers. `name` is what the text calls it.
    pub fn sound(&mut self, name: &str, tone: Tone) -> Sound {
        let name = self.sound_name(name);
        let mut t = tone;
        let mut ok = within(&mut t.freq, 20.0, 20000.0);
        if t.slide_to != 0.0 {
            ok = within(&mut t.slide_to, 20.0, 20000.0) && ok;
        }
        ok = within(&mut t.length, 0.0, MAX_TONE_SECONDS) && ok;
        ok = within(&mut t.attack, 0.0, MAX_TONE_SECONDS) && ok;
        ok = within(&mut t.fade, 0.0, MAX_TONE_SECONDS) && ok;
        ok = within(&mut t.volume, 0.0, 1.0) && ok;
        if !ok {
            let d = format!(
                "sound \"{}\": freq and slide_to are 20 to 20000 Hz (slide_to 0 for no slide), length, attack and fade 0 to {} seconds, volume 0 to 1; got freq {} slide_to {} length {} attack {} fade {} volume {}",
                name, MAX_TONE_SECONDS, tone.freq, tone.slide_to, tone.length, tone.attack, tone.fade, tone.volume
            );
            self.report.get_mut().warn(self.frame, WARN_ARGUMENT, &name, &d);
        }
        let recipe = Recipe::Tone(t);
        if let Some(s) = self.audio.get_mut().made(&name, &recipe) {
            return s;
        }
        if self.full_of_sounds() {
            return Sound::CLICK;
        }
        self.audio.get_mut().keep_sound(&name, recipe, synth::render(&t))
    }

    // A line of notes as one sound, for a tune (play_loop) or a fanfare (play). `beat` is the seconds of one note.
    pub fn music(&mut self, name: &str, wave: Wave, beat: f32, line: &str) -> Sound {
        let name = self.sound_name(name);
        let recipe = Recipe::Notes(wave, beat, line.to_string());
        if let Some(s) = self.audio.get_mut().made(&name, &recipe) {
            return s;
        }
        if self.full_of_sounds() {
            return Sound::CLICK;
        }
        match synth::notes(wave, beat, line) {
            Ok(samples) => self.audio.get_mut().keep_sound(&name, recipe, samples),
            Err(e) => {
                let what = format!("music \"{}\": {}", name, e);
                self.refuse_run(&what);
                Sound::CLICK
            }
        }
    }

    // A 16-bit PCM WAV file, mono or stereo (mixed to mono). The text calls it by the file's name without folders and ".wav".
    pub fn load_sound(&mut self, path: &str) -> Sound {
        let mut from = 0;
        let b = path.as_bytes();
        for i in 0..b.len() {
            if b[i] == b'/' || b[i] == b'\\' {
                from = i + 1;
            }
        }
        let mut stem = &path[from..];
        if let Some(dot) = stem.rfind('.') {
            stem = &stem[..dot];
        }
        let name = self.sound_name(stem);
        let recipe = Recipe::File(path.to_string());
        if let Some(s) = self.audio.get_mut().made(&name, &recipe) {
            return s;
        }
        if self.full_of_sounds() {
            return Sound::CLICK;
        }
        let samples = match std::fs::read(path) {
            Ok(bytes) => wav::decode(&bytes),
            Err(e) => Err(format!("{}", e)),
        };
        match samples {
            Ok(samples) => self.audio.get_mut().keep_sound(&name, recipe, samples),
            Err(e) => {
                let what = format!("load_sound(\"{}\"): {}", path, e);
                self.refuse_run(&what);
                Sound::CLICK
            }
        }
    }

    // For checks of the library: the mix of a captured run so far.
    pub fn mixed(&self) -> Vec<i16> {
        self.audio.borrow().mixed.clone()
    }
}
