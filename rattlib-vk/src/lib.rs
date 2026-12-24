// rattlib-vk - plays a rattlib program's draw lists on Vulkan (fangvk), offscreen or in a window. A program changes only the line
// that makes its App: rattlib_vk::app(name, w, h) instead of App::new(name, w, h).
//
// Scripts, state, `see` and the warnings stay in rattlib and are worked out by its software renderer, so they read the same
// whatever draws. The picture (the pixels= hash, `shot`, the window) is Vulkan's.
//
// In a window: the frame keeps the program's size and is scaled to the window; Escape closes it; mouse motion arrives while the
// right button is held. FANG_VK_HEADLESS=1 makes a window that is never shown and FANG_VK_FRAMES=N ends after N frames: both
// are for trying the window path where nothing may appear on the desktop. FANG_VK_TYPE=TEXT types there, a character a frame: ~ is F8,
// | Enter; FANG_VK_REPORT_AT=X,Y puts the pointer of a report,
// FANG_VK_REPORT_FORM=FILE.png keeps a picture of its form.
//
// Sound: a window opens the default device (fangsound, which names its switches: FANG_SOUND=0, FANG_SOUND_VOLUME, FANG_SOUND_LOG);
// a hidden window sends it silence. On Windows a program started with no argument opens its window, so that a double click plays.

use std::time::Instant;

use fang::color::Color as FColor;
use fang::frame::Framebuffer;
use fang::host::{Input, KEY_ESCAPE};
use fang::math::tan;
use fang::pad::{Pad, PadKeys, GAME, GAME_LOOK};
use fangvk::gpu::{Environment, Gpu, PictureVertex, WindowTarget};
use fangvk::mesh::{push_ribbon, Vertex};
use fangvk::typing;
use fangvk::window::Window;
use rattlib::backend::{Backend, Waiting};
use rattlib::geom::{self, Segment, Span, TexTri, Tri};
use rattlib::image::{sprite_map, tinted};
use rattlib::list::{Assets, Cmd, DrawList, Kind};
use rattlib::{App, Color};

// What one frame takes: fangvk's overlay holds this many rectangles, and its vertex buffer this many corners of 3D (with room
// left for the overlay).
const MAX_RECTS: usize = 10000;
const MAX_VERTICES: usize = 360000;
// The same buffer in bytes, for a frame with pictures: a corner of 3D takes 20, a corner of a picture 64.
const WORLD_BYTES: usize = MAX_VERTICES * 20;

#[cfg(windows)]
const ON_WINDOWS: bool = true;
#[cfg(not(windows))]
const ON_WINDOWS: bool = false;

// The program's App, drawn by Vulkan.
pub fn app(title: &str, width: i32, height: i32) -> App {
    App::with_backend(title, width, height, Box::new(VkBackend::new(width, height)))
}

// A rectangle of the 2D overlay.
#[derive(Clone, Copy)]
struct Patch {
    x0: i32,
    x1: i32,
    y0: i32,
    y1: i32,
    color: Color,
}

pub struct VkBackend {
    gpu: Option<Gpu>,       // declared before the window, so that it is dropped first
    window: Option<Window>, // the swapchain needs its window until the Gpu is gone
    pad_keys: PadKeys,
    width: i32,
    height: i32,
    last: Instant,
    frames: u64,
    max_frames: u64, // 0: until the window is closed
    asked: bool,     // F8 was pressed
    held_escape: bool, // the Escape that closed a report is still down: it does not end the program
    waiting: bool, // a report's form is open
    cursor: (i32, i32),
    to_type: Vec<char>, // FANG_VK_TYPE, the last first
    told: bool,      // the overlay was too small once, and that was said
    verts: Vec<Vertex>,
    tris: Vec<Tri>,
    segs: Vec<Segment>,
    spans: Vec<Span>,
    patches: Vec<Patch>,
    sound: Option<fangsound::Device>, // opened with the window
    // pictures
    pictures: Vec<usize>,                 // the renderer's number of each of the program's pictures
    stickers: Vec<(usize, usize)>,        // the sprites: (how many patches are under it, the call)
    worn: Vec<PictureVertex>,             // the corners of the shapes that wear a picture
    runs: Vec<(usize, usize)>,            // (picture, how many corners of `worn`)
    textured: Vec<TexTri>,
}

fn to_color(c: Color) -> FColor {
    FColor::rgb(c.r, c.g, c.b)
}

impl VkBackend {
    pub fn new(width: i32, height: i32) -> VkBackend {
        VkBackend {
            gpu: None,
            window: None,
            pad_keys: PadKeys::new(),
            width: width,
            height: height,
            last: Instant::now(),
            frames: 0,
            max_frames: 0,
            asked: false,
            held_escape: false,
            waiting: false,
            cursor: (0, 0),
            to_type: Vec::new(),
            told: false,
            verts: Vec::new(),
            tris: Vec::new(),
            segs: Vec::new(),
            spans: Vec::new(),
            patches: Vec::new(),
            sound: None,
            pictures: Vec::new(),
            stickers: Vec::new(),
            worn: Vec::new(),
            runs: Vec::new(),
            textured: Vec::new(),
        }
    }

    // The 3D calls of the list as triangles in the world.
    fn build_world(&mut self, list: &DrawList, assets: &Assets) {
        self.verts.clear();
        self.worn.clear();
        self.runs.clear();
        let eye = list.eye;
        let forward = (list.target - eye).normalized();
        let light = geom::LIGHT.normalized();
        let toward_light = geom::to_fang(light);
        // half a pixel, at distance 1
        let half_pixel = tan(geom::camera(eye, list.target).fov_y * 0.5) / (self.height as f32);
        for i in 0..list.cmds.len() {
            let cmd = &list.cmds[i];
            if !cmd.kind.is_3d() {
                continue;
            }
            if cmd.image >= 0 {
                self.build_worn(cmd, assets, eye);
                continue;
            }
            self.tris.clear();
            self.segs.clear();
            geom::triangles(cmd, assets, eye, &mut self.tris);
            geom::segments(cmd, &mut self.segs);
            for t in 0..self.tris.len() {
                let tri = self.tris[t];
                let n = geom::to_fang(tri.n);
                let c = to_color(tri.color);
                self.verts.push(Vertex::new(geom::to_fang(tri.a), n, c));
                self.verts.push(Vertex::new(geom::to_fang(tri.b), n, c));
                self.verts.push(Vertex::new(geom::to_fang(tri.c), n, c));
            }
            // Lines are thin ribbons, cut into pieces so that each is about one pixel wide at its own distance. A normal that
            // faces the light leaves them unshaded, and they sit a little nearer than they are, so a face does not swallow them.
            let color = to_color(cmd.color);
            for s in 0..self.segs.len() {
                let seg = self.segs[s];
                let a = eye + (seg.a - eye) * 0.998;
                let b = eye + (seg.b - eye) * 0.998;
                for k in 0..8 {
                    let p = a + (b - a) * ((k as f32) / 8.0);
                    let q = a + (b - a) * (((k + 1) as f32) / 8.0);
                    let depth = ((p + q) * 0.5 - eye).dot(forward).max(geom::NEAR);
                    push_ribbon(geom::to_fang(p), geom::to_fang(q), depth * half_pixel, geom::to_fang(eye), toward_light, color, &mut self.verts);
                }
            }
        }
    }

    // The 2D calls as rectangles: rows of the same width that follow each other are one.
    fn build_overlay(&mut self, list: &DrawList) {
        self.patches.clear();
        self.stickers.clear();
        for i in 0..list.cmds.len() {
            let cmd = &list.cmds[i];
            if cmd.kind.is_3d() {
                continue;
            }
            if cmd.kind == Kind::Sprite {
                self.stickers.push((self.patches.len(), i));
                continue;
            }
            self.spans.clear();
            geom::spans(cmd, self.width, self.height, &mut self.spans);
            let start = self.patches.len();
            for s in 0..self.spans.len() {
                let sp = self.spans[s];
                let n = self.patches.len();
                if n > start && self.patches[n - 1].x0 == sp.x0 && self.patches[n - 1].x1 == sp.x1 && self.patches[n - 1].y1 == sp.y {
                    self.patches[n - 1].y1 += 1;
                } else {
                    self.patches.push(Patch { x0: sp.x0, x1: sp.x1, y0: sp.y, y1: sp.y + 1, color: cmd.color });
                }
            }
        }
    }

    // A shape with a picture, lit here as the software renderer lights it.
    fn build_worn(&mut self, cmd: &Cmd, assets: &Assets, eye: rattlib::Vec3) {
        self.textured.clear();
        geom::textured_triangles(cmd, assets, eye, &mut self.textured);
        for t in 0..self.textured.len() {
            let tri = self.textured[t];
            let lit = geom::shade(tri.n);
            let color = [tri.color.r as f32 / 255.0 * lit, tri.color.g as f32 / 255.0 * lit, tri.color.b as f32 / 255.0 * lit];
            let uv = tri.uv;
            let rect = [uv[0].x.min(uv[1].x).min(uv[2].x), uv[0].y.min(uv[1].y).min(uv[2].y), uv[0].x.max(uv[1].x).max(uv[2].x), uv[0].y.max(uv[1].y).max(uv[2].y)];
            let at = [tri.a, tri.b, tri.c];
            for k in 0..3 {
                self.worn.push(PictureVertex { pos: [at[k].x, at[k].y, at[k].z], uv: [uv[k].x, uv[k].y], rect: rect, color: color, map: [0.0; 4] });
            }
        }
        let count = self.textured.len() * 3;
        let image = cmd.image as usize;
        let n = self.runs.len();
        if n > 0 && self.runs[n - 1].0 == image {
            self.runs[n - 1].1 += count;
        } else if count > 0 {
            self.runs.push((image, count));
        }
    }

    // The two triangles of a sprite, cut to the frame.
    fn sticker(&self, cmd: &Cmd, out: &mut Vec<PictureVertex>) {
        let m = sprite_map(cmd);
        let (x0, y0) = (m.x0.max(0), m.y0.max(0));
        let (x1, y1) = (m.x1.min(self.width), m.y1.min(self.height));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let rect = [m.rect[0] as f32, m.rect[1] as f32, m.rect[2] as f32, m.rect[3] as f32];
        let color = [cmd.color.r as f32 / 255.0, cmd.color.g as f32 / 255.0, cmd.color.b as f32 / 255.0];
        let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y0), (x1, y1), (x0, y1)];
        // the fragment shader works out each pixel's place itself, as SpriteMap::at does
        for k in 0..6 {
            let (x, y) = corners[k];
            out.push(PictureVertex { pos: [x as f32, y as f32, 0.0], uv: [m.u, m.v], rect: rect, color: color, map: [m.ux, m.uy, m.vx, m.vy] });
        }
    }

    // The 2D of the frame in the order it was made: the rectangles, and between them the sprites (those of one picture that follow
    // each other in one draw). Only the first MAX_RECTS rectangles, and what is under them.
    fn overlay(&mut self, list: &DrawList) {
        let n = self.patches.len().min(MAX_RECTS);
        let mut batch: Vec<PictureVertex> = Vec::new();
        let mut of = 0usize;
        let mut s = 0;
        for i in 0..n + 1 {
            while s < self.stickers.len() && self.stickers[s].0 == i {
                let cmd = &list.cmds[self.stickers[s].1];
                let picture = self.pictures[cmd.image as usize];
                if picture != of {
                    self.draw_batch(of, &mut batch);
                    of = picture;
                }
                self.sticker(cmd, &mut batch);
                s += 1;
            }
            if i < n {
                self.draw_batch(of, &mut batch);
                let p = self.patches[i];
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.hud_rect(p.x0, p.y0, p.x1 - p.x0, p.y1 - p.y0, to_color(p.color));
                }
            }
        }
        self.draw_batch(of, &mut batch);
    }

    fn draw_batch(&mut self, picture: usize, batch: &mut Vec<PictureVertex>) {
        if batch.is_empty() {
            return;
        }
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.picture_draw_overlay(picture, batch);
        }
        batch.clear();
    }

    // What the overlay could not take is painted on the picture that came back, in its order.
    fn paint_rest(&self, list: &DrawList, assets: &Assets, fb: &mut Framebuffer) {
        if self.patches.len() <= MAX_RECTS {
            return;
        }
        let mut s = 0;
        while s < self.stickers.len() && self.stickers[s].0 <= MAX_RECTS {
            s += 1;
        }
        for i in MAX_RECTS..self.patches.len() + 1 {
            while s < self.stickers.len() && self.stickers[s].0 == i {
                let cmd = &list.cmds[self.stickers[s].1];
                let m = sprite_map(cmd);
                let image = &assets.images[cmd.image as usize];
                for y in m.y0.max(0)..m.y1.min(self.height) {
                    for x in m.x0.max(0)..m.x1.min(self.width) {
                        if let Some((u, v)) = m.at(x, y) {
                            if let Some(t) = image.texel(u, v) {
                                self.paint(fb, x, y, tinted(t, cmd.color));
                            }
                        }
                    }
                }
                s += 1;
            }
            if i < self.patches.len() {
                let p = self.patches[i];
                for y in p.y0..p.y1 {
                    for x in p.x0..p.x1 {
                        self.paint(fb, x, y, p.color);
                    }
                }
            }
        }
    }

    fn paint(&self, fb: &mut Framebuffer, x: i32, y: i32, c: Color) {
        let o = ((y * self.width + x) * 4) as usize;
        fb.color[o] = c.r;
        fb.color[o + 1] = c.g;
        fb.color[o + 2] = c.b;
    }

    // Records the frame; the caller ends it.
    fn record(&mut self, list: &DrawList, assets: &Assets) -> Result<(), String> {
        self.build_world(list, assets);
        self.build_overlay(list);
        if self.verts.len() > MAX_VERTICES {
            return Err(format!("Vulkan: this frame has {} corners of 3D and one frame takes {}: draw fewer spheres and meshes", self.verts.len(), MAX_VERTICES));
        }
        let env = Environment {
            light_dir: geom::to_fang(geom::LIGHT),
            ambient: geom::AMBIENT,
            fog_color: to_color(list.clear),
            fog_start: 1.0e7,
            fog_end: 2.0e7,
            sky_top: to_color(list.clear), // a sky of one colour is clear(color)
            sun_glow: 0.0,
        };
        if !self.worn.is_empty() && self.verts.len() * 20 + self.worn.len() * 64 > WORLD_BYTES {
            return Err("Vulkan: this frame has more 3D than one frame takes: draw fewer spheres, meshes and pictures".to_string());
        }
        let camera = geom::camera(list.eye, list.target);
        let gpu = match self.gpu.as_mut() {
            Some(g) => g,
            None => return Err("Vulkan: no device".to_string()),
        };
        // pictures made since the last frame
        for i in self.pictures.len()..assets.images.len() {
            let image = &assets.images[i];
            self.pictures.push(gpu.picture_create(image.width, image.height, &image.rgba)?);
        }
        gpu.begin_frame(&camera, &env)?;
        gpu.draw_dynamic(&self.verts);
        let mut at = 0;
        for i in 0..self.runs.len() {
            let (image, count) = self.runs[i];
            gpu.picture_draw_world(self.pictures[image], &self.worn[at..at + count]);
            at += count;
        }
        self.overlay(list);
        Ok(())
    }
}

impl Backend for VkBackend {
    fn render(&mut self, list: &DrawList, assets: &Assets, fb: &mut Framebuffer) -> Result<(), String> {
        if self.gpu.is_none() {
            self.gpu = Some(Gpu::new(self.width, self.height)?);
        }
        self.record(list, assets)?;
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.end_frame(fb)?;
        }
        self.paint_rest(list, assets, fb);
        Ok(())
    }

    fn open_window(&mut self, title: &str, width: i32, height: i32) -> Result<(), String> {
        let hidden = match std::env::var("FANG_VK_HEADLESS") {
            Ok(v) => v == "1",
            Err(_) => false,
        };
        if let Ok(v) = std::env::var("FANG_VK_FRAMES") {
            self.max_frames = match v.parse::<u64>() {
                Ok(n) => n,
                Err(_) => return Err(format!("FANG_VK_FRAMES={} is not a number", v)),
            };
        }
        let window = if hidden { Window::open_unmapped(title, width, height)? } else { Window::open(title, width, height)? };
        if hidden {
            self.to_type = std::env::var("FANG_VK_TYPE").unwrap_or(String::new()).chars().rev().collect();
        }
        let target = WindowTarget { connection: window.connection(), window: window.id() as usize };
        let gpu = Gpu::new_windowed(width, height, &target, true, false)?;
        self.window = Some(window);
        self.gpu = Some(gpu);
        self.sound = fangsound::Device::open(hidden);
        self.last = Instant::now();
        Ok(())
    }

    fn poll(&mut self) -> Result<Option<Input>, String> {
        let window = match self.window.as_mut() {
            Some(w) => w,
            None => return Ok(None),
        };
        let gpu = match self.gpu.as_mut() {
            Some(g) => g,
            None => return Ok(None),
        };
        window.poll()?;
        // Alt+Enter and F11; the frame keeps its size and is drawn to fill the window
        if window.take_fullscreen_toggle() {
            let on = !window.fullscreen();
            window.set_fullscreen(on)?;
        }
        if window.take_resized() {
            let (w, h) = window.size();
            gpu.note_window_size(w, h);
        }
        let keys = window.keys();
        self.waiting = false;
        self.asked = window.take_typed().contains(typing::REPORT);
        if self.frames > 0 && self.to_type.last().is_some() {
            self.asked = self.asked || self.to_type.pop() == Some('~');
        }
        self.held_escape = self.held_escape && keys & KEY_ESCAPE != 0;
        if window.closed() || (keys & KEY_ESCAPE != 0 && !self.held_escape) || (self.max_frames > 0 && self.frames >= self.max_frames) {
            return Ok(None);
        }
        gpu.sync_window()?;
        let now = Instant::now();
        let ms = (now.duration_since(self.last).as_micros() as f64) / 1000.0;
        self.last = now;
        // the first frame has no frame before it; a stall does not make the game jump
        let dt = if self.frames == 0 { 1.0f32 / 60.0 } else { (ms.max(1.0).min(100.0) / 1000.0) as f32 };
        self.frames += 1;
        let (dx, dy, wheel) = window.take_mouse();
        let pad = match window.pad() {
            Some(p) => p,
            None => Pad::idle(),
        };
        let a = self.pad_keys.step(&pad, 0, &GAME, GAME_LOOK, dt);
        let (dx, dy, wheel) = (dx + a.dx, dy + a.dy, wheel + a.wheel);
        Ok(Some(Input {
            keys: (keys | a.keys) & !KEY_ESCAPE,
            dt: dt,
            buttons: window.buttons() | a.buttons,
            dx: dx.max(-32768).min(32767),
            dy: dy.max(-32768).min(32767),
            wheel: wheel.max(-128).min(127),
        }))
    }

    fn present(&mut self, list: &DrawList, assets: &Assets) -> Result<(), String> {
        self.record(list, assets)?;
        if self.patches.len() > MAX_RECTS && !self.told {
            self.told = true;
            eprintln!("rattlib-vk: a frame has more 2D than the window's overlay takes ({} rectangles of {}); the rest is not shown", self.patches.len(), MAX_RECTS);
        }
        let form = if self.waiting { std::env::var("FANG_VK_REPORT_FORM").ok() } else { None };
        let mut fb = Framebuffer::new(if form.is_some() { self.width } else { 1 }, if form.is_some() { self.height } else { 1 });
        match self.gpu.as_mut() {
            Some(gpu) => gpu.end_frame_present(if form.is_some() { Some(&mut fb) } else { None })?,
            None => return Err("Vulkan: no window".to_string()),
        }
        match form {
            Some(file) => std::fs::write(file, rattlib::png::encode(&fb)).map_err(|e| format!("FANG_VK_REPORT_FORM: {}", e)),
            None => Ok(()),
        }
    }

    fn present_kept(&mut self, list: &DrawList, assets: &Assets, fb: &mut Framebuffer) -> Result<(), String> {
        self.record(list, assets)?;
        match self.gpu.as_mut() {
            Some(gpu) => gpu.end_frame_present(Some(fb)),
            None => Err("Vulkan: no window".to_string()),
        }
    }

    fn report_key(&mut self) -> bool {
        let asked = self.asked;
        self.asked = false;
        if let Some(w) = self.window.as_ref() {
            if asked {
                self.cursor = w.cursor();
            }
        }
        asked
    }

    fn wait(&mut self) -> Result<Option<Waiting>, String> {
        let (window, gpu) = match (self.window.as_mut(), self.gpu.as_mut()) {
            (Some(w), Some(g)) => (w, g),
            _ => return Ok(None),
        };
        window.poll()?;
        if window.take_resized() {
            let (w, h) = window.size();
            gpu.note_window_size(w, h);
        }
        gpu.sync_window()?;
        window.take_mouse(); // the program does not turn by it afterwards
        let mut typed = window.take_typed();
        if let Some(c) = self.to_type.pop() {
            typed.push(if c == '|' { typing::ENTER } else { c });
        }
        let now = window.cursor();
        let moved = now != self.cursor;
        self.cursor = now;
        let mut cursor = if moved { Some(gpu.window_to_frame(now.0, now.1)) } else { None };
        if let Ok(v) = std::env::var("FANG_VK_REPORT_AT") {
            if let Some((x, y)) = v.split_once(',') {
                cursor = Some((x.parse::<i32>().unwrap_or(0), y.parse::<i32>().unwrap_or(0)));
            }
        }
        let escape = window.keys() & KEY_ESCAPE != 0;
        self.held_escape = escape;
        self.waiting = !typed.contains(typing::ENTER); // then the next picture is the program's
        self.last = Instant::now(); // the program's time stood still
        typed.retain(|c| c == typing::ENTER || c == typing::BACKSPACE || (c >= ' ' && c != typing::CONSOLE));
        Ok(Some(Waiting { typed: typed, cursor: cursor, escape: escape, closed: window.closed() }))
    }

    fn sound_wanted(&mut self) -> Option<usize> {
        match self.sound.as_mut() {
            Some(d) => d.wanted(),
            None => None,
        }
    }

    fn sound_push(&mut self, samples: &[i16]) {
        if let Some(d) = self.sound.as_mut() {
            d.push(samples);
        }
    }

    fn window_by_default(&self) -> bool {
        ON_WINDOWS
    }
}
