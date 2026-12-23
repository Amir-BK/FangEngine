// worldvk::report - a player or a testing agent says what is wrong from inside the session (docs/design/feedback.md, "Step 2").
//
// FANG_REPORT=1 (the launchers set it) writes every session down (tape.rs) in the folder FANG_REPORTS, else FangReports in the user's home,
// and switches F8 on: the game stops, the mouse moves a pointer over the picture, the keys write a line, Enter files the report, Escape
// drops it. Nothing of that enters the game, so nothing of it is on the tape: a report names a frame, and a replay runs through it.
// A session that ends without a report leaves nothing; one that crashed leaves its tape. tools/report.sh reads all of it.
//
// In a run without a person FANG_VK_TYPE types F8 as ~ and the line after it, and FANG_VK_REPORT_AT=X,Y puts the pointer there;
// FANG_VK_REPORT_FORM=FILE keeps a picture (PPM) of the form.

use std::time::Instant;

use fang::color::Color;
use fang::frame::Framebuffer;
use fang::host::KEY_ESCAPE;
use fangvk::gpu::Gpu;
use fangvk::typing;
use fangvk::window::Window;
use worldlib::game::Game;
use worldlib::pointed::pointed;

use crate::console::Console;
use crate::menu::Menu;
use crate::settings::Settings;
use crate::frames::Frame;
use crate::screen::Screen;
use crate::tape::{self, Recorder};
use crate::{fail, write_ppm, Rates, Scene};

const KEPT: usize = 600; // frames whose times a report has
const SLOWEST: usize = 5;
const TEXT_MAX: usize = 200;
const NOTE_SECONDS: f32 = 4.0;
const WHITE: Color = Color { r: 255, g: 255, b: 255 };
const GREY: Color = Color { r: 200, g: 200, b: 200 };
const DARK: Color = Color { r: 16, g: 16, b: 16 };

pub struct Reports {
    folder: String,
    session: String, // S12
    pub taped: bool, // the session's tape is good so far
    keep: bool,      // a report was filed or tried: the tape stays
    times: Vec<Frame>, // a ring
    at: usize,
    note: String,
    noted: Option<Instant>,
}

// Makes FOLDER/<letter><n> with the first free number after the highest there is. Making the folder is what takes the number.
fn take(folder: &str, letter: char) -> Result<String, String> {
    let why = |e: std::io::Error| format!("cannot make a folder in {}: {}", folder, e);
    std::fs::create_dir_all(folder).map_err(why)?;
    let mut top: u64 = 0;
    for entry in std::fs::read_dir(folder).map_err(why)? {
        if let Ok(e) = entry {
            let name = e.file_name().to_string_lossy().to_string();
            if let Some(n) = name.strip_prefix(letter) {
                top = top.max(n.parse::<u64>().unwrap_or(0).min(999_999_999));
            }
        }
    }
    let mut last = String::new();
    for i in 1..100 {
        let name = format!("{}{}", letter, top + i);
        match std::fs::create_dir(format!("{}/{}", folder, name)) {
            Ok(()) => return Ok(name),
            Err(e) => last = why(e),
        }
    }
    Err(last)
}

fn place() -> Option<String> {
    if let Ok(f) = std::env::var("FANG_REPORTS") {
        if f.len() > 0 {
            return Some(f);
        }
    }
    let home = std::env::var("USERPROFILE").or(std::env::var("HOME")).ok()?;
    Some(format!("{}/FangReports", home))
}

impl Reports {
    // None without FANG_REPORT=1, or when the folder cannot be made (said on stderr; the game goes on without).
    pub fn from_env() -> Option<Reports> {
        if std::env::var("FANG_REPORT").map_or(true, |v| v != "1") {
            return None;
        }
        let folder = match place() {
            Some(f) => f,
            None => {
                eprintln!("worldvk: report: no folder: neither FANG_REPORTS nor a home is set");
                return None;
            }
        };
        match take(&format!("{}/sessions", folder), 'S') {
            Ok(session) => Some(Reports { folder: folder, session: session, taped: true, keep: false, times: Vec::with_capacity(KEPT), at: 0, note: String::new(), noted: None }),
            Err(e) => {
                eprintln!("worldvk: report: {}", e);
                None
            }
        }
    }

    pub fn tape(&self) -> String {
        format!("{}/sessions/{}/tape", self.folder, self.session)
    }

    pub fn frame(&mut self, f: &Frame) {
        if f.frame == 0 {
            return; // it has the loading in it
        }
        if self.times.len() < KEPT {
            self.times.push(*f);
        } else {
            self.times[self.at] = *f;
            self.at = (self.at + 1) % KEPT;
        }
    }

    // The session has ended as it should (its tape is closed): without a report it leaves nothing, but for the copy FANG_TAPE=FILE asks for.
    pub fn close(&self) {
        let tape = self.tape();
        if let Ok(to) = std::env::var("FANG_TAPE") {
            if to.len() > 0 {
                let copied = match std::fs::read(&tape) {
                    Ok(b) => std::fs::write(&to, b),
                    Err(e) => Err(e),
                };
                if let Err(e) = copied {
                    eprintln!("worldvk: report: {} is not copied to {}: {}", tape, to, e);
                    return;
                }
            }
        }
        if !self.keep && !self.named() {
            let _ = std::fs::remove_file(&tape);
            let _ = std::fs::remove_dir(format!("{}/sessions/{}", self.folder, self.session));
        }
    }

    // Is there a report on this session by another way (report.sh new, while the game runs)?
    fn named(&self) -> bool {
        let line = format!("session {}", self.session);
        let entries = match std::fs::read_dir(&self.folder) {
            Ok(e) => e,
            Err(_) => return true,
        };
        for entry in entries {
            if let Ok(e) = entry {
                let text = std::fs::read_to_string(format!("{}/{}/report.txt", self.folder, e.file_name().to_string_lossy())).unwrap_or(String::new());
                if text.lines().any(|l| l.trim_end() == line) {
                    return true;
                }
            }
        }
        false
    }

    // F8. The game stands still in here: `frames` have been played, the last one is on the screen. `keys`: what a run without a person types.
    pub fn ask(&mut self, window: &mut Window, gpu: &mut Gpu, game: &mut Game, scene: &mut Scene, screen: &mut Screen, console: &Console, rates: &mut Rates, menu: Option<(&Menu, &Settings)>, frames: u64, keys: &mut Vec<char>, headless: bool) {
        let had = window.captured();
        window.set_capture(false); // the system's own pointer
        let mut cursor = window.cursor();
        let mut picture: Option<Framebuffer> = None;
        let mut text = String::new();
        let mut at = placed().unwrap_or((gpu.width() / 2, gpu.height() / 2));
        let mut thing: Option<String> = None; // under the pointer; looked for when it rests
        let mut escape_up = false; // an Escape that was down already drops nothing
        scene.dt = 0.0;
        loop {
            if let Err(e) = window.poll() {
                fail("window", e);
            }
            if window.take_resized() {
                let (w, h) = window.size();
                gpu.note_window_size(w, h);
            }
            if let Err(e) = gpu.sync_window() {
                fail("sync_window", e);
            }
            let mut typed = window.take_typed();
            if thing.is_some() {
                if let Some(c) = keys.pop() {
                    typed.push(scripted(c));
                }
            }
            let mut file = false;
            for c in typed.chars() {
                if c == typing::ENTER {
                    file = text.trim().len() > 0;
                } else if c == typing::BACKSPACE {
                    text.pop();
                } else if c >= ' ' && c != typing::CONSOLE && text.len() < TEXT_MAX {
                    text.push(c);
                }
            }
            let escape = window.keys() & KEY_ESCAPE != 0;
            if window.closed() || (escape && escape_up) {
                break;
            }
            escape_up = escape_up || !escape;
            let now = window.cursor();
            let to = if now != cursor { gpu.window_to_frame(now.0, now.1) } else { at };
            cursor = now;
            if to != at {
                at = to;
                thing = None;
            } else if thing.is_none() {
                let (eye, dir) = ray(scene, game, at, gpu.width(), gpu.height());
                thing = Some(pointed(game, eye, dir));
            }
            if file {
                if let Some(p) = &picture {
                    let what = thing.clone().unwrap_or(String::new());
                    self.note = match self.write(game, p, frames, text.trim(), at, &what) {
                        Ok(name) if self.taped => format!("{} is filed. Thank you.", name),
                        Ok(name) => format!("{} is filed, but the session could not be written down.", name),
                        Err(e) => format!("not filed: {}", e),
                    };
                    eprintln!("worldvk: report: {}", self.note);
                    self.noted = Some(Instant::now());
                    break;
                }
            }

            scene.record(gpu, game);
            super::draw_hud(gpu, game, scene, screen, console, rates, menu);
            // the first picture is the report's: as the last frame was, without the form
            if picture.is_some() {
                form(gpu, &text, at, thing.as_ref().map_or("", |t| t.as_str()));
            }
            let shot = if picture.is_none() {
                true
            } else {
                headless && text.len() > 0 && std::env::var("FANG_VK_REPORT_FORM").is_ok()
            };
            let mut fb = Framebuffer::new(if shot { gpu.width() } else { 1 }, if shot { gpu.height() } else { 1 });
            if let Err(e) = gpu.end_frame_present(if shot { Some(&mut fb) } else { None }) {
                fail("end_frame_present", e);
            }
            if picture.is_none() {
                picture = Some(fb);
            } else if shot {
                if let Ok(path) = std::env::var("FANG_VK_REPORT_FORM") {
                    if let Err(e) = write_ppm(&path, &fb) {
                        fail("report", e);
                    }
                }
            }
        }
        if had {
            window.set_capture(true);
        }
        window.take_mouse();
        window.take_typed();
    }

    fn write(&mut self, game: &Game, picture: &Framebuffer, frames: u64, text: &str, at: (i32, i32), thing: &str) -> Result<String, String> {
        self.keep = true;
        let name = take(&self.folder, 'R')?;
        let dir = format!("{}/{}", self.folder, name);
        let mut s = format!("report 1\ntext {}\nsession {}\nframe {}\nseconds {:.2}\nbuild {}\n", text, self.session, frames, game.seconds, tape::build());
        s.push_str(&format!("pointer {} {} of {} {}\n", at.0, at.1, picture.width, picture.height));
        if thing.len() > 0 {
            s.push_str(&format!("thing {}\n", thing));
        }
        let (x, y, _) = game.at();
        match &game.survival {
            Some(v) => s.push_str(&format!("player x={:.1} y={:.1} z={:.1}\nsurvival {}\n", x, y, v.player.z, v.report())),
            None => s.push_str(&format!("player x={:.1} y={:.1} z={:.1}\n", x, y, game.cam.alt)),
        }
        s.push_str(&self.lines());
        write_ppm(&format!("{}/picture.ppm", dir), picture)?;
        // last, and what the tools look for: a folder with it is whole
        let part = format!("{}/report.part", dir);
        std::fs::write(&part, s).and_then(|_| std::fs::rename(&part, format!("{}/report.txt", dir))).map_err(|e| format!("cannot write in {}: {}", dir, e))?;
        Ok(name)
    }

    // The times of the last frames, and the slowest of them.
    fn lines(&self) -> String {
        if self.times.is_empty() {
            return String::new();
        }
        let mut sorted = self.times.clone();
        sorted.sort_by(|a, b| b.ms.total_cmp(&a.ms));
        let mut sum = 0.0;
        let mut over = (0, 0);
        for f in sorted.iter() {
            sum += f.ms;
            over.0 += if f.ms > 16.0 { 1 } else { 0 };
            over.1 += if f.ms > 33.0 { 1 } else { 0 };
        }
        let mut s = format!("times frames={} mean={:.1} worst={:.1} over16={} over33={}\n", sorted.len(), sum / (sorted.len() as f64), sorted[0].ms, over.0, over.1);
        for f in sorted.iter().take(SLOWEST) {
            // the frame's number as on the tape: from 1
            s.push_str(&format!("slow frame={} ms={:.1} game={} sim={} stream={} upload={} record={} wait={} present={} built={}\n", f.frame + 1, f.ms, f.game, f.sim, f.stream, f.upload, f.record, f.wait, f.present, f.built));
        }
        s
    }

    // What became of the last report, for a moment, over the game that goes on.
    pub fn draw_note(&self, gpu: &mut Gpu) {
        if let Some(t) = self.noted {
            if t.elapsed().as_secs_f32() < NOTE_SECONDS {
                let scale = scale_of(gpu);
                let w = (self.note.chars().count() as i32) * 6 * scale;
                let x = ((gpu.width() - w) / 2).max(0);
                gpu.hud_panel(x - 6 * scale, 10 * scale, w + 12 * scale, 17 * scale, DARK, 0.8);
                gpu.hud_text(x, 15 * scale, scale, WHITE, &self.note);
            }
        }
    }
}

// The character a scripted run means: ~ is F8, | is Enter.
pub fn scripted(c: char) -> char {
    match c {
        '~' => typing::REPORT,
        '|' => typing::ENTER,
        _ => c,
    }
}

fn placed() -> Option<(i32, i32)> {
    let v = std::env::var("FANG_VK_REPORT_AT").ok()?;
    let (x, y) = v.split_once(',')?;
    Some((x.trim().parse::<i32>().ok()?, y.trim().parse::<i32>().ok()?))
}

fn scale_of(gpu: &Gpu) -> i32 {
    ((gpu.height() as f32) / 480.0 + 0.5).max(1.0) as i32
}

// The ray through a pixel, in the game's axes (x east, y south, height).
fn ray(scene: &Scene, game: &Game, at: (i32, i32), w: i32, h: i32) -> ([f64; 3], [f64; 3]) {
    let aspect = (w as f32) / (h as f32);
    let tan_y = 1.0 / scene.camera.projection(aspect).m[5];
    let nx = (2.0 * (at.0 as f32 + 0.5) / (w as f32) - 1.0) * tan_y * aspect;
    let ny = (1.0 - 2.0 * (at.1 as f32 + 0.5) / (h as f32)) * tan_y;
    let d = scene.camera.forward() + scene.camera.right() * nx + scene.camera.up() * ny;
    (game.view().0, [d.x as f64, d.z as f64, d.y as f64])
}

fn form(gpu: &mut Gpu, text: &str, at: (i32, i32), thing: &str) {
    let scale = scale_of(gpu);
    let (w, step) = (gpu.width(), 12 * scale);
    // at the top, or at the bottom when what is pointed at is up there
    let high = 4 * step + 8 * scale;
    let top = if at.1 < high + step { gpu.height() - high } else { 0 };
    gpu.hud_panel(0, top, w, high, DARK, 0.85);
    let x = 8 * scale;
    let mut y = top + 6 * scale;
    gpu.hud_text(x, y, scale, WHITE, "What is wrong here? The game waits.");
    y += step;
    let fits = ((w - 2 * x) / (6 * scale) - 3).max(1) as usize;
    let n = text.chars().count();
    let end: String = text.chars().skip(n - n.min(fits)).collect();
    gpu.hud_text(x, y, scale, WHITE, &format!("> {}", end));
    gpu.hud_rect(x + ((n.min(fits) as i32) + 2) * 6 * scale, y, scale.max(2), 7 * scale, WHITE);
    y += step;
    gpu.hud_text(x, y, scale, GREY, &format!("Pointing at: {}", thing));
    y += step;
    gpu.hud_text(x, y, scale, GREY, "Mouse  point     Enter  send     Esc  back to the game");
    // the pointer: a cross with a dark edge and nothing in its middle
    for (c, e) in [(DARK, scale.max(1)), (WHITE, 0)] {
        let (a, b, t) = (3 * scale, 9 * scale, scale);
        gpu.hud_rect(at.0 - b - e, at.1 - t / 2 - e, b - a + 2 * e, t + 2 * e, c);
        gpu.hud_rect(at.0 + a - e, at.1 - t / 2 - e, b - a + 2 * e, t + 2 * e, c);
        gpu.hud_rect(at.0 - t / 2 - e, at.1 - b - e, t + 2 * e, b - a + 2 * e, c);
        gpu.hud_rect(at.0 - t / 2 - e, at.1 + a - e, t + 2 * e, b - a + 2 * e, c);
    }
}

// What a session writes its tape with: the reports' folder, else FANG_TAPE=FILE.
pub fn recorder(reports: &Option<Reports>, settings: &str) -> Option<Recorder> {
    match reports {
        Some(r) => Recorder::new(&r.tape(), settings),
        None => Recorder::new(&std::env::var("FANG_TAPE").unwrap_or(String::new()), settings),
    }
}
