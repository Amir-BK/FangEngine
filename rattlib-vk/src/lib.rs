// rattlib-vk - plays a rattlib program's draw lists on Vulkan (fangvk), offscreen or in a window. A program changes only the line
// that makes its App: rattlib_vk::app(name, w, h) instead of App::new(name, w, h).
//
// Scripts, state, `see` and the warnings stay in rattlib and are worked out by its software renderer, so they read the same
// whatever draws. The picture (the pixels= hash, `shot`, the window) is Vulkan's.
//
// In a window: the frame keeps the program's size and is scaled to the window; Escape closes it; mouse motion arrives while the
// right button is held. FANG_VK_HEADLESS=1 makes a window that is never shown and FANG_VK_FRAMES=N ends after N frames: both
// are for trying the window path where nothing may appear on the desktop.
//
// Sound: a window opens the default device (fangsound, which names its switches: FANG_SOUND=0, FANG_SOUND_VOLUME, FANG_SOUND_LOG);
// a hidden window sends it silence. On Windows a program started with no argument opens its window, so that a double click plays.

use std::time::Instant;

use fang::color::Color as FColor;
use fang::frame::Framebuffer;
use fang::host::{Input, KEY_ESCAPE};
use fang::math::tan;
use fangvk::gpu::{Environment, Gpu, WindowTarget};
use fangvk::mesh::{push_ribbon, Vertex};
use fangvk::window::Window;
use rattlib::backend::Backend;
use rattlib::geom::{self, Segment, Span, Tri};
use rattlib::list::{Assets, DrawList};
use rattlib::{App, Color};

// What one frame takes: fangvk's overlay holds this many rectangles, and its vertex buffer this many corners of 3D (with room
// left for the overlay).
const MAX_RECTS: usize = 10000;
const MAX_VERTICES: usize = 360000;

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
    width: i32,
    height: i32,
    last: Instant,
    frames: u64,
    max_frames: u64, // 0: until the window is closed
    told: bool,      // the overlay was too small once, and that was said
    verts: Vec<Vertex>,
    tris: Vec<Tri>,
    segs: Vec<Segment>,
    spans: Vec<Span>,
    patches: Vec<Patch>,
    sound: Option<fangsound::Device>, // opened with the window
}

fn to_color(c: Color) -> FColor {
    FColor::rgb(c.r, c.g, c.b)
}

impl VkBackend {
    pub fn new(width: i32, height: i32) -> VkBackend {
        VkBackend {
            gpu: None,
            window: None,
            width: width,
            height: height,
            last: Instant::now(),
            frames: 0,
            max_frames: 0,
            told: false,
            verts: Vec::new(),
            tris: Vec::new(),
            segs: Vec::new(),
            spans: Vec::new(),
            patches: Vec::new(),
            sound: None,
        }
    }

    // The 3D calls of the list as triangles in the world.
    fn build_world(&mut self, list: &DrawList, assets: &Assets) {
        self.verts.clear();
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
        for i in 0..list.cmds.len() {
            let cmd = &list.cmds[i];
            if cmd.kind.is_3d() {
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
        let camera = geom::camera(list.eye, list.target);
        let gpu = match self.gpu.as_mut() {
            Some(g) => g,
            None => return Err("Vulkan: no device".to_string()),
        };
        gpu.begin_frame(&camera, &env)?;
        gpu.draw_dynamic(&self.verts);
        let n = self.patches.len().min(MAX_RECTS);
        for i in 0..n {
            let p = self.patches[i];
            gpu.hud_rect(p.x0, p.y0, p.x1 - p.x0, p.y1 - p.y0, to_color(p.color));
        }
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
        // what the overlay could not take is painted on the picture that came back
        for i in MAX_RECTS..self.patches.len() {
            let p = self.patches[i];
            for y in p.y0..p.y1 {
                for x in p.x0..p.x1 {
                    let o = ((y * self.width + x) * 4) as usize;
                    fb.color[o] = p.color.r;
                    fb.color[o + 1] = p.color.g;
                    fb.color[o + 2] = p.color.b;
                }
            }
        }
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
        if window.take_resized() {
            let (w, h) = window.size();
            gpu.note_window_size(w, h);
        }
        let keys = window.keys();
        if window.closed() || keys & KEY_ESCAPE != 0 || (self.max_frames > 0 && self.frames >= self.max_frames) {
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
        Ok(Some(Input {
            keys: keys & !KEY_ESCAPE,
            dt: dt,
            buttons: window.buttons(),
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
        match self.gpu.as_mut() {
            Some(gpu) => gpu.end_frame_present(None),
            None => Err("Vulkan: no window".to_string()),
        }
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
