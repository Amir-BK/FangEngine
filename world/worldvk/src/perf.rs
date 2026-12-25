// worldvk::perf - what a session's frames cost, written down second by second (docs/design/feedback.md, "The performance log"), so that a slow
// stretch can be explained afterwards: the processor's work by stage, the GPU's by pass, and how busy the machine was with other things.
//
// Every session that is written down for reports (FANG_REPORT=1, the launchers) has one, in FOLDER/perf/P<n>.txt; the last KEPT stay, with or
// without a report. FANG_PERF=FILE writes it there instead, in any run in the window, a replayed tape too. tools/report.sh perf reads it.
// Nothing of it enters the game or the tape. The writing has a thread of its own: a write takes 0.8 ms, on a busy machine up to 8.

use std::fs::File;
use std::io::Write;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use fang::reports;
use fangvk::gpu::Gpu;
use fangvk::load::Load;
use fangvk::marks::{Passes, NO_PASSES};
use worldlib::game::Game;

use crate::frames::Frame;

const KEPT: usize = 20; // logs in the folder: a few hours of play are about a megabyte each
const SLOW_MS: f64 = 33.0; // the slowest frame of a second is written out when it took longer

pub struct PerfLog {
    to: Option<Sender<[String; 2]>>, // a second's line, and the rest of what is written with it
    writer: Option<JoinHandle<()>>,
    ms: f64, // of this second, as all below
    frames: u64,
    over: u64,
    cpu: [u64; 11],
    gpu: Passes,
    timed: bool, // the device measures its passes
    tiles: u64,
    built: u64,
    worst: Option<(Frame, Passes)>,
}

const STAGES: [&str; 11] = ["poll", "game", "sim", "stream", "upload", "record", "wait", "acquire", "submit", "present", "hud"];

fn stages(f: &Frame) -> [u64; 11] {
    [f.poll, f.game, f.sim, f.stream, f.upload, f.record, f.wait, f.acquire, f.submit, f.present, f.hud]
}

impl PerfLog {
    // `session`: the name of the session that is written down for reports. None: nothing to write, or it cannot be (said on stderr).
    pub fn open(session: Option<&str>, settings: &str, gpu: &mut Gpu) -> Option<PerfLog> {
        let made = match std::env::var("FANG_PERF") {
            Ok(path) if path.len() > 0 => File::create(&path).map_err(|e| format!("cannot write {}: {}", path, e)),
            _ => {
                session?;
                reports::place().and_then(|f| next(&format!("{}/perf", f)))
            }
        };
        let mut file = match made {
            Ok(f) => f,
            Err(e) => {
                eprintln!("worldvk: perf: {}", e);
                return None;
            }
        };
        let head = format!("perf 1\nsession {}\nbuild {}\ngpu {}\nframe {}x{} msaa={} present={}\nprocessors {}\nsettings {}\n", session.unwrap_or("none"), reports::build(), gpu.device_name(), gpu.width(), gpu.height(), gpu.samples(), gpu.present_mode_name(), std::thread::available_parallelism().map_or(0, |n| n.get()), settings);
        if file.write_all(head.as_bytes()).is_err() {
            return None;
        }
        let (to, from) = channel();
        let writer = match std::thread::Builder::new().name("perf log".to_string()).spawn(move || write(file, from)) {
            Ok(w) => w,
            Err(e) => {
                eprintln!("worldvk: perf: no thread: {}", e);
                return None;
            }
        };
        gpu.time_passes();
        Some(PerfLog { to: Some(to), writer: Some(writer), ms: 0.0, frames: 0, over: 0, cpu: [0; 11], gpu: NO_PASSES, timed: gpu.pass_times().is_some(), tiles: 0, built: 0, worst: None })
    }

    // After every frame. The GPU's times are those of the frame before: what this one waited for.
    pub fn frame(&mut self, f: &Frame, gpu: &Gpu, game: &Game, hour: f32) {
        if f.frame == 0 {
            return; // it has the loading in it
        }
        let g = gpu.pass_times().unwrap_or(NO_PASSES);
        self.ms += f.ms;
        self.frames += 1;
        self.over += if f.ms > SLOW_MS { 1 } else { 0 };
        let s = stages(f);
        for i in 0..s.len() {
            self.cpu[i] += s[i];
        }
        self.gpu.shadows += g.shadows;
        self.gpu.prepare += g.prepare;
        self.gpu.scene += g.scene;
        self.gpu.clouds += g.clouds;
        self.gpu.post += g.post;
        self.tiles += f.tiles;
        self.built += f.built;
        if self.worst.map_or(true, |w| f.ms > w.0.ms) {
            self.worst = Some((*f, g));
        }
        if self.ms >= 1000.0 {
            self.second(f.frame + 1, gpu, game, hour);
        }
    }

    // One line for the second that is over, in one write.
    fn second(&mut self, frame: u64, gpu: &Gpu, game: &Game, hour: f32) {
        let n = self.frames.max(1);
        let clock = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let (x, y, _) = game.at();
        let mut s = format!("s clock={} frame={} n={} ms={:.1} worst={:.1} over33={}", clock, frame, self.frames, self.ms / (n as f64), self.worst.map_or(0.0, |w| w.0.ms), self.over);
        for i in 0..STAGES.len() {
            s.push_str(&format!(" {}={}", STAGES[i], self.cpu[i] / n));
        }
        if self.timed {
            let g = self.gpu;
            s.push_str(&format!(" gpu={} g.shadows={} g.prepare={} g.scene={} g.clouds={} g.post={}", g.total() / n, g.shadows / n, g.prepare / n, g.scene / n, g.clouds / n, g.post / n));
        }
        s.push_str(&format!(" hour={:.2} x={:.0} y={:.0} triangles={} built={} tiles={} size={}x{}", hour, x, y, gpu.stats.triangles, self.built, self.tiles, gpu.width(), gpu.height()));
        let mut slow = String::new();
        if let Some((f, g)) = self.worst {
            if f.ms > SLOW_MS {
                let (c, p) = (stages(&f), f.split);
                slow.push_str(&format!("slow frame={} ms={:.1}", f.frame + 1, f.ms));
                for i in 0..STAGES.len() {
                    slow.push_str(&format!(" {}={}", STAGES[i], c[i]));
                }
                slow.push_str(&format!(" r.far={} r.trees={} r.houses={} r.roads={} r.begin={} r.chunks={} r.standins={} r.dynamic={}", p.far, p.trees, p.houses, p.roads, p.begin, p.chunks, p.standins, p.dynamic));
                slow.push_str(&format!(" gpu={} built={} tiles={} bytes={} flush={}\n", g.total(), f.built, f.tiles, f.bytes, f.flush_us));
            }
        }
        if let Some(to) = &self.to {
            let _ = to.send([s, slow]);
        }
        self.ms = 0.0;
        self.frames = 0;
        self.over = 0;
        self.cpu = [0; 11];
        self.gpu = NO_PASSES;
        self.tiles = 0;
        self.built = 0;
        self.worst = None;
    }
}

impl Drop for PerfLog {
    // What is still on its way is written before the program ends.
    fn drop(&mut self) {
        self.to = None;
        if let Some(w) = self.writer.take() {
            let _ = w.join();
        }
    }
}

// The thread: adds how busy the machine was since the last line, and writes.
fn write(mut file: File, from: Receiver<[String; 2]>) {
    let mut load = Load::new();
    while let Ok([line, more]) = from.recv() {
        let busy = match load.step() {
            Some((machine, own)) => format!(" machine={} own={}", machine, own),
            None => String::new(),
        };
        if file.write_all(format!("{}{}\n{}", line, busy, more).as_bytes()).is_err() {
            return; // a full disk is no reason to stop the game
        }
    }
}

// Makes the next P<n>.txt of the folder, and lets go of the oldest: only files of that very name.
fn next(folder: &str) -> Result<File, String> {
    let why = |e: std::io::Error| format!("cannot write in {}: {}", folder, e);
    std::fs::create_dir_all(folder).map_err(why)?;
    let mut all: Vec<u64> = Vec::new();
    for entry in std::fs::read_dir(folder).map_err(why)? {
        if let Ok(e) = entry {
            let name = e.file_name().to_string_lossy().to_string();
            if let Some(n) = name.strip_prefix('P').and_then(|r| r.strip_suffix(".txt")).and_then(|r| r.parse::<u64>().ok()) {
                if name == format!("P{}.txt", n) {
                    all.push(n);
                }
            }
        }
    }
    all.sort();
    let top = all.last().map_or(0, |n| *n);
    for i in 1..100 {
        // (two programs that start together: only one of them can make it)
        match std::fs::OpenOptions::new().write(true).create_new(true).open(format!("{}/P{}.txt", folder, top + i)) {
            Ok(f) => {
                for k in 0..(all.len() + 1).saturating_sub(KEPT) {
                    let _ = std::fs::remove_file(format!("{}/P{}.txt", folder, all[k]));
                }
                return Ok(f);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(why(e)),
        }
    }
    Err(format!("no free number in {}", folder))
}
