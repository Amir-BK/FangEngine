// Fang world on Vulkan: the same world, controls, HUD and seeds as examples/world, drawn by the GPU backend (fangvk) at
// 1280 x 720 with multisampling, per-fragment lighting and fog, and a sky. worldlib has everything that is not drawing; this file
// uploads each streamed chunk's batch as a GPU mesh and skins the figure on the CPU into the dynamic vertex buffer. Two ways to run:
//   offscreen (the default): the finished frame is read back, the HUD drawn on it by the CPU, and it goes down the FANG protocol
//     (stdin/stdout) to the bridge; no clock and no window, so a run is a function of its input.
//   --window (or FANG_VK_WINDOW=1): a window on the X server; frames are presented through a swapchain with no readback and no pipe,
//     the HUD is drawn by the GPU as rectangles, keys come from the window, and the time between frames is the real one.
// Environment, both: FANG_VK_SIZE=WxH (offscreen: the frame size, default 1280x720; in a window: an explicit size that is rendered
// at and scaled to the window by the blit, where without it the frame is the size of the window), FANG_VK_VIEW=n (starting view distance in chunks, default 8), and fangvk's
// own (FANG_VK_VALIDATE, FANG_VK_MSAA, FANG_VK_DEVICE). Offscreen: FANG_VK_TIMING=1 (print where the time goes, every 120 frames, to
// stderr). Window: FANG_VK_VSYNC=0|1 (default 1), FANG_VK_FRAMES=n (leave after n frames), FANG_VK_KEYS=mask (keys held all the time:
// the bridge's key mask, decimal or 0x..), FANG_VK_SCRIPT=[[frames,mask],...] or [[frames,mask,dx,dy,buttons,wheel],...] (the
// snapshot tool's script format: keys and mouse for a number of frames, in turn; then none; the mask bit 0x8000 is Escape), FANG_VK_RESIZE=frame:WxH[,frame:WxH...] (ask the window
// manager for a new window size at a frame), FANG_VK_CAPTURE=path (write the last frame, HUD included, as a PPM), FANG_VK_HEADLESS=1 (create
// the window but never map it: for test runs, nothing appears on the desktop; the swapchain, presents and key script work as usual).
// Organic towns (key T, or FANG_ORGANIC=1 to start with them): free-angle streets and lots instead of the lattice (worldgen::organic).
// Onslaught mode (key O, see worldlib's onslaught.rs): the zombies are instanced posed meshes (fangvk's horde_draw: one draw per pose);
// FANG_HORDE=n starts every run with n zombies alive and holds the count, FANG_HORDE_LOD=n sets the distance (game units) within which
// the detailed body is used, FANG_HORDE_NAIVE=1 skins and draws every figure on its own
// instead (for comparison; the dynamic vertex buffer holds about a hundred).
// Far view: FANG_VK_MAXVIEW=n (the farthest - and + go, default 48, at most 64; it sizes the chunk store), FANG_VK_DETAIL=n (chunks farther than n from
// the camera are the far variant, default 16), FANG_VK_STREAM_MS=n (window: chunk-building budget per frame, default 2). Airfields (key G goes to the
// nearest) and collision: FANG_AIRFIELD=0 and FANG_COLLIDE=0 turn them off; FANG_RELIEF=1 adds the mountain layer (worldgen's relief.rs; off by default, and then every frame is as before). The An-2 (worldlib's flight.rs) stands on the apron of the airfield the figure arrives at (F boards it near the plane): FANG_AUTOPILOT=takeoff|circuit flies it by script (take-off, or take-off, a left-hand circuit and a landing on the same strip), FANG_FLIGHT_CAM=chase|cockpit|flyby picks the camera it starts with (key V cycles), and the plane is skinned on the CPU into the dynamic vertex buffer like the figure. Window measurement: FANG_VK_SECONDS=n (leave after n seconds), FANG_VK_STILL_SECONDS=n
// (hold the script back and fill the view first), FANG_VK_SCRIPT_MS=1 (script times in milliseconds), FANG_VK_SLOW_MS=n (report frames slower than n ms).
// FANG_VK_FARTEST=1: a throwaway test of fangvk's textures and far pass (a test pattern drawn behind the world; off by default, see fangvk/README.md).

use std::time::Instant;

use fang::camera::Camera;
use fang::batch::Batch;
use fang::color::Color;
use fang::frame::Framebuffer;
use fang::host::{Host, Input, KEY_ESCAPE};
use fang::math::{Mat4, Vec3};
use fang::render::CullView;
use fangvk::gpu::{Environment, Gpu, MeshId, WindowTarget};
use fangvk::sys::{FORMAT_R16_UNORM, FORMAT_R32_SFLOAT, FORMAT_R8G8B8A8_UNORM};
use fangvk::mesh::{push_batch, push_ribbon, push_skinned, HordeInstance, Vertex};
use fangvk::window::Window;
use worldlib::game::{push_label, push_value, Game, HudText, FOG, MOUSE_SENS, SKY_TOP};
use worldlib::onslaught::{BUCKETS, POSES};
use worldlib::world;

const DEFAULT_WIDTH: i32 = 1280;
const DEFAULT_HEIGHT: i32 = 720;
const DEFAULT_VIEW: i32 = 8; // chunks each way; the software world starts at 6, and a frame this size is still fast enough
const DEFAULT_MAX_VIEW: i32 = 48; // the farthest -/+ goes (FANG_VK_MAXVIEW, at most 64)
const DEFAULT_DETAIL: i32 = 16; // chunks within this distance get everything, farther ones the far variant (FANG_VK_DETAIL)
const STREAM_MS: f64 = 2.0; // a window run builds chunks for about this long each frame (FANG_VK_STREAM_MS), the nearest first
const HORDE_CAP: usize = 3000; // the most zombies alive at once in the onslaught mode
const WINDOW_MOUSE_SENS: f32 = 0.0025; // radians per window pixel of mouse motion (right button held)
const WARMUP_FRAMES: u64 = 30; // the first frames of a window run (chunk streaming, first-use costs) are left out of its statistics

fn fail(what: &str, e: String) -> ! {
    eprintln!("worldvk: {}: {}", what, e);
    std::process::exit(1);
}

// FANG_VK_SIZE=WxH, else the default; the third is true when it was asked for.
fn frame_size() -> (i32, i32, bool) {
    if let Ok(v) = std::env::var("FANG_VK_SIZE") {
        let parts: Vec<&str> = v.split('x').collect();
        if parts.len() == 2 {
            if let (Ok(w), Ok(h)) = (parts[0].parse::<i32>(), parts[1].parse::<i32>()) {
                if w >= 64 && h >= 64 && w <= 4096 && h <= 4096 {
                    return (w, h, true);
                }
            }
        }
        eprintln!("worldvk: ignoring FANG_VK_SIZE={} (want WxH, 64 to 4096)", v);
    }
    (DEFAULT_WIDTH, DEFAULT_HEIGHT, false)
}

// The chunk of a world slot that is on the GPU.
#[derive(Clone, Copy)]
struct Resident {
    mesh: Option<MeshId>,
    cx: i32,
    cy: i32,
    detail: bool,
}

fn sub0(a: u64, b: u64) -> u64 {
    if a > b {
        a - b
    } else {
        0
    }
}

fn micros(t: Instant) -> u64 {
    t.elapsed().as_micros() as u64
}

// ---- FANG_VK_FARTEST=1: a throwaway proof of the texture and far-pass plumbing (fangvk's texture_create, texture_upload, far_set,
// draw_far). The far terrain replaces it. A 256x256 colour texture (a checkerboard over a gradient, shifted every 60 frames by a
// re-upload) and a 256x256 height texture (a radial gradient, in the format the device filters best) are drawn behind the world.
const FARTEST_SIZE: i32 = 256;
const FARTEST_PERIOD: u64 = 60;

struct FarTest {
    color: usize,
    frame: u64,
}

fn fartest_color(shift: i32) -> Vec<u8> {
    let mut px: Vec<u8> = vec![0u8; (FARTEST_SIZE * FARTEST_SIZE * 4) as usize];
    for y in 0..FARTEST_SIZE {
        for x in 0..FARTEST_SIZE {
            let check = ((x + shift) / 32 + y / 32) % 2 == 0;
            let i = ((y * FARTEST_SIZE + x) * 4) as usize;
            px[i] = x as u8;
            px[i + 1] = y as u8;
            px[i + 2] = if check { 255 } else { 64 };
            px[i + 3] = 255;
        }
    }
    px
}

fn fartest_height(format: u32) -> Vec<u8> {
    let tb = fangvk::gpu::texel_bytes(format);
    let mut px: Vec<u8> = vec![0u8; (FARTEST_SIZE * FARTEST_SIZE) as usize * tb];
    for y in 0..FARTEST_SIZE {
        for x in 0..FARTEST_SIZE {
            let dx = (x - FARTEST_SIZE / 2) as f32;
            let dy = (y - FARTEST_SIZE / 2) as f32;
            let d = (dx * dx + dy * dy).sqrt() / 181.0;
            let h = (1.0 - 0.7 * d).max(0.3).min(1.0);
            let i = ((y * FARTEST_SIZE + x) as usize) * tb;
            if format == FORMAT_R16_UNORM {
                let v = (h * 65535.0) as u32;
                px[i] = (v & 255) as u8;
                px[i + 1] = (v >> 8) as u8;
            } else if format == FORMAT_R32_SFLOAT {
                let b = h.to_bits();
                px[i] = (b & 255) as u8;
                px[i + 1] = ((b >> 8) & 255) as u8;
                px[i + 2] = ((b >> 16) & 255) as u8;
                px[i + 3] = (b >> 24) as u8;
            } else {
                let v = (h * 65535.0) as u32;
                px[i] = (v >> 8) as u8;
                px[i + 1] = (v & 255) as u8;
                px[i + 3] = 255;
            }
        }
    }
    px
}

impl FarTest {
    fn new(gpu: &mut Gpu) -> FarTest {
        let hf = gpu.height_format();
        let color = match gpu.texture_create(FARTEST_SIZE, FARTEST_SIZE, FORMAT_R8G8B8A8_UNORM) {
            Ok(t) => t,
            Err(e) => fail("texture_create", e),
        };
        let height = match gpu.texture_create(FARTEST_SIZE, FARTEST_SIZE, hf) {
            Ok(t) => t,
            Err(e) => fail("texture_create", e),
        };
        if let Err(e) = gpu.texture_upload(color, &fartest_color(0)) {
            fail("texture_upload", e);
        }
        if let Err(e) = gpu.texture_upload(height, &fartest_height(hf)) {
            fail("texture_upload", e);
        }
        if let Err(e) = gpu.far_set(color, height) {
            fail("far_set", e);
        }
        FarTest { color: color, frame: 0 }
    }

    // Between frames: every FARTEST_PERIOD frames the colour texture gets a shifted pattern.
    fn before_frame(&mut self, gpu: &mut Gpu) {
        if self.frame > 0 && self.frame % FARTEST_PERIOD == 0 {
            let shift = ((self.frame / FARTEST_PERIOD) * 8) as i32;
            if let Err(e) = gpu.texture_upload(self.color, &fartest_color(shift)) {
                fail("texture_upload", e);
            }
        }
        self.frame += 1;
    }

    // Right after begin_frame: the far pass with a constant tint (the first vec4 of the uniform block).
    fn draw(&self, gpu: &mut Gpu) {
        let tint: [f32; 4] = [1.0, 0.85, 0.7, 1.0];
        let mut bytes: Vec<u8> = Vec::new();
        for k in 0..4 {
            let b = tint[k].to_bits();
            bytes.push((b & 255) as u8);
            bytes.push(((b >> 8) & 255) as u8);
            bytes.push(((b >> 16) & 255) as u8);
            bytes.push((b >> 24) as u8);
        }
        gpu.draw_far(&bytes);
    }
}

fn environment(reach: f32) -> Environment {
    Environment {
        light_dir: Vec3::new(0.45, 0.85, 0.35),
        ambient: 0.6,
        fog_color: FOG,
        fog_start: (reach - 2.0) * 0.586,
        fog_end: reach - 2.0,
        sky_top: SKY_TOP,
        sun_glow: 0.35,
    }
}

// The game's world on the GPU: which chunk is in which mesh, and the scratch space of a frame.
struct Scene {
    resident: Vec<Resident>,
    verts: Vec<Vertex>,
    skin_verts: Vec<Vertex>,
    skin_mats: Vec<Mat4>,
    skin_posed: Vec<Vec3>,
    camera: Camera,
    // the crowd (onslaught mode)
    horde_ready: bool,
    bones: Vec<Mat4>,
    batch: Vec<HordeInstance>,
    ribbon: Vec<Vertex>,
    t_prepare: u64, // microseconds this frame spent building the draw list, posing the buckets and filling the instances
    t_pose: u64,
    t_fill: u64,
    announced: bool,
    in_view: u32, // chunks within the view radius that are loaded, and their triangles (before culling)
    tris_in_view: u64,
    fartest_on: bool, // FANG_VK_FARTEST=1
    fartest: Option<FarTest>, // made at the first frame
}

impl Scene {
    fn new(game: &Game) -> Scene {
        let mut camera = Camera::new();
        camera.near = 0.05;
        Scene {
            resident: vec![Resident { mesh: None, cx: 0, cy: 0, detail: true }; game.world.slots.len()],
            verts: Vec::new(),
            skin_verts: Vec::new(),
            skin_mats: Vec::new(),
            skin_posed: Vec::new(),
            camera: camera,
            horde_ready: false,
            bones: Vec::new(),
            batch: Vec::new(),
            ribbon: Vec::new(),
            t_prepare: 0,
            t_pose: 0,
            t_fill: 0,
            announced: false,
            in_view: 0,
            tris_in_view: 0,
            fartest_on: env_on("FANG_VK_FARTEST"),
            fartest: None,
        }
    }

    // The GPU copy of every chunk that has been replaced or dropped goes now; the ones that came into view are uploaded.
    fn upload(&mut self, gpu: &mut Gpu, game: &mut Game) {
        for i in 0..game.world.slots.len() {
            let s = &game.world.slots[i];
            let r = self.resident[i];
            if let Some(m) = r.mesh {
                if !s.live || s.cx != r.cx || s.cy != r.cy || s.detail != r.detail {
                    gpu.release_mesh(m);
                    self.resident[i].mesh = None;
                }
            }
        }
        self.in_view = 0;
        self.tris_in_view = 0;
        let rad = game.world.radius;
        for dy in -rad..(rad + 1) {
            for dx in -rad..(rad + 1) {
                if let Some(i) = game.world.get(game.ccx + dx, game.ccy + dy) {
                    if self.resident[i].mesh.is_none() {
                        let s = &game.world.slots[i];
                        self.verts.clear();
                        push_batch(&s.land, &mut self.verts);
                        match gpu.upload_mesh(&self.verts) {
                            Ok(m) => self.resident[i] = Resident { mesh: Some(m), cx: s.cx, cy: s.cy, detail: s.detail },
                            Err(e) => fail("cannot upload a chunk", e),
                        }
                        // the GPU has it: the CPU copy of the geometry (the biggest part of a chunk) is not needed again
                        game.world.slots[i].land = Batch::new();
                    }
                    self.in_view += 1;
                    self.tris_in_view += game.world.slots[i].tris as u64;
                }
            }
        }
    }

    // Starts the frame and records the sky, the chunks in view and the figure.
    fn record(&mut self, gpu: &mut Gpu, game: &mut Game) {
        let rad = game.world.radius;
        self.camera.far = game.reach + 10.0;
        self.camera.position = game.cam_pos;
        self.camera.orientation = game.cam_orient;
        self.t_prepare = 0;
        self.t_pose = 0;
        self.t_fill = 0;
        if game.onslaught.on && !self.announced {
            self.announced = true;
            let (hi, lo) = game.onslaught.triangle_counts();
            eprintln!("worldvk: onslaught: zombie body {} triangles ({} in the low-detail variant), at most {} alive", hi, lo, game.onslaught.horde_cap);
        }
        if game.onslaught.on {
            // the draw list does not need the GPU, so it is built before begin_frame waits for the last frame
            let t = Instant::now();
            let cull = CullView::new(&self.camera, (gpu.width() as f32) / (gpu.height() as f32));
            game.onslaught.prepare(game.ox, game.oy, &cull, game.reach - 2.0);
            self.t_prepare = micros(t);
        }
        if self.fartest_on {
            if self.fartest.is_none() {
                self.fartest = Some(FarTest::new(gpu));
            }
            if let Some(ft) = self.fartest.as_mut() {
                ft.before_frame(gpu);
            }
        }
        if let Err(e) = gpu.begin_frame(&self.camera, &environment(game.reach)) {
            fail("begin_frame", e);
        }
        if let Some(ft) = self.fartest.as_ref() {
            ft.draw(gpu);
        }
        for dy in -rad..(rad + 1) {
            for dx in -rad..(rad + 1) {
                if let Some(i) = game.world.get(game.ccx + dx, game.ccy + dy) {
                    if let Some(m) = self.resident[i].mesh {
                        gpu.draw_mesh(m, Vec3::new((dx * 10) as f32, 0.0, (dy * 10) as f32));
                    }
                }
            }
        }
        if game.character_visible() {
            let model = game.ch.pose(game.ox, game.oy);
            self.skin_verts.clear();
            push_skinned(game.ch.mesh(), game.ch.bones(), &model, &mut self.skin_mats, &mut self.skin_posed, &mut self.skin_verts);
            gpu.draw_dynamic(&self.skin_verts);
        }
        if let Some(v) = game.plane_view() {
            if let Some(f) = &game.flight {
                let parts = f.parts(&v);
                for p in parts.iter() {
                    self.skin_verts.clear();
                    push_skinned(p.mesh, &p.bones, &v.model, &mut self.skin_mats, &mut self.skin_posed, &mut self.skin_verts);
                    gpu.draw_dynamic(&self.skin_verts);
                }
            }
        }
        if game.onslaught.on {
            self.draw_horde(gpu, game);
        }
        // the see-through propeller disc goes over everything opaque (zombies and tracers included)
        if let Some(v) = game.plane_view() {
            if let Some(f) = &game.flight {
                if let Some(p) = f.disc_part(&v) {
                    self.skin_verts.clear();
                    push_skinned(p.mesh, &p.bones, &v.model, &mut self.skin_mats, &mut self.skin_posed, &mut self.skin_verts);
                    gpu.draw_dynamic_blend(&self.skin_verts, f.disc_alpha());
                }
            }
        }
    }

    // The onslaught zombies and the shots' tracers. Shared poses: each bucket in use is skinned once into its region of the
    // persistent buffer, then every instance of it goes down in one instanced draw. With `naive`: every figure is skinned
    // into the dynamic buffer and drawn on its own.
    fn draw_horde(&mut self, gpu: &mut Gpu, game: &mut Game) {
        let ox = game.ox;
        let oy = game.oy;
        let on = &mut game.onslaught;
        if on.naive {
            let t = Instant::now();
            for b in 0..BUCKETS {
                let (a, e) = on.bucket_range(b);
                for i in a..e {
                    let model = on.instances[i].model;
                    on.pose_bones(b % POSES, &mut self.bones);
                    self.skin_verts.clear();
                    push_skinned(on.mesh(b / POSES), &self.bones, &model, &mut self.skin_mats, &mut self.skin_posed, &mut self.skin_verts);
                    gpu.draw_dynamic(&self.skin_verts);
                }
            }
            self.t_pose = micros(t);
        } else {
            if !self.horde_ready {
                let most = on.mesh(0).triangle_count().max(on.mesh(1).triangle_count()) * 3;
                if let Err(e) = gpu.horde_reserve(BUCKETS, most, on.horde_cap + 256) {
                    fail("cannot reserve the instancing buffer", e);
                }
                self.horde_ready = true;
            }
            let t = Instant::now();
            for b in 0..BUCKETS {
                let (a, e) = on.bucket_range(b);
                if a == e {
                    continue;
                }
                on.pose_bones(b % POSES, &mut self.bones);
                self.skin_verts.clear();
                push_skinned(on.mesh(b / POSES), &self.bones, &Mat4::IDENTITY, &mut self.skin_mats, &mut self.skin_posed, &mut self.skin_verts);
                gpu.horde_set_pose(b, &self.skin_verts);
            }
            self.t_pose = micros(t);
            let t = Instant::now();
            for b in 0..BUCKETS {
                let (a, e) = on.bucket_range(b);
                if a == e {
                    continue;
                }
                self.batch.clear();
                for i in a..e {
                    self.batch.push(HordeInstance::new(&on.instances[i].model, on.instances[i].tint));
                }
                gpu.horde_draw(b, &self.batch);
            }
            self.t_fill = micros(t);
        }
        if !on.tracers.is_empty() {
            self.ribbon.clear();
            let light = environment(game.reach).light_dir.normalized();
            for k in 0..on.tracers.len() {
                let tr = on.tracers[k];
                let a = Vec3::new(((tr.ax - ox) * 0.01) as f32, tr.az * 0.01, ((tr.ay - oy) * 0.01) as f32);
                let b = Vec3::new(((tr.bx - ox) * 0.01) as f32, tr.bz * 0.01, ((tr.by - oy) * 0.01) as f32);
                push_ribbon(a, b, 0.012, self.camera.position, light, Color::rgb(255, 236, 140), &mut self.ribbon);
            }
            gpu.draw_dynamic(&self.ribbon);
        }
    }
}

// A non-negative number from an environment variable, if it is set and is one.
fn env_number(name: &str) -> Option<i64> {
    match std::env::var(name) {
        Ok(v) => match v.trim().parse::<i64>() {
            Ok(n) => Some(n),
            Err(_) => {
                eprintln!("worldvk: ignoring {}={} (want a number)", name, v);
                None
            }
        },
        Err(_) => None,
    }
}

// True if an environment variable is set to 1 (FANG_RELIEF=1 turns the mountain layer on).
fn env_on(name: &str) -> bool {
    match std::env::var(name) {
        Ok(v) => v.trim() == "1",
        Err(_) => false,
    }
}

fn env_off(name: &str) -> bool {
    match std::env::var(name) {
        Ok(v) => v.trim() == "0",
        Err(_) => false,
    }
}

// `host_streams`: the window loop builds the chunks beyond the 3 x 3 itself, within a time budget (the offscreen path builds a few
// per frame: no clock, so a run is a function of its input).
fn new_game(host_streams: bool) -> Game {
    let mut max_view = DEFAULT_MAX_VIEW;
    if let Some(n) = env_number("FANG_VK_MAXVIEW") {
        max_view = (n as i32).max(world::R_MIN).min(world::R_LIMIT);
    }
    // FANG_AIRFIELD=0: no airfields (key G does nothing); FANG_COLLIDE=0: buildings, trunks and rocks do not stop anyone; FANG_RELIEF=1: the mountain layer (off by default)
    let mut game = Game::with_options(max_view, !env_off("FANG_AIRFIELD"), !env_off("FANG_COLLIDE"), env_on("FANG_RELIEF"));
    game.host_streams = host_streams;
    // FANG_VK_DETAIL=n: chunks farther than n from the camera are built as the far variant (no scatter, plain houses, asphalt only)
    let mut detail = DEFAULT_DETAIL;
    if let Some(n) = env_number("FANG_VK_DETAIL") {
        detail = n as i32;
    }
    game.world.set_detail(detail);
    game.onslaught.horde_cap = HORDE_CAP;
    game.onslaught.lod_dist = 5.0;
    if let Ok(v) = std::env::var("FANG_HORDE") {
        if let Ok(n) = v.trim().parse::<usize>() {
            game.onslaught.stress = n.min(5000);
        }
    }
    if let Ok(v) = std::env::var("FANG_HORDE_LOD") {
        if let Ok(n) = v.trim().parse::<u32>() {
            game.onslaught.lod_dist = (n as f32) * 0.01; // game units within which the detailed body is used
        }
    }
    if let Ok(v) = std::env::var("FANG_HORDE_NAIVE") {
        game.onslaught.naive = v.trim() == "1";
    }
    game.world.radius = DEFAULT_VIEW.min(game.world.rmax);
    if let Ok(v) = std::env::var("FANG_VK_VIEW") {
        if let Ok(n) = v.parse::<i32>() {
            game.world.radius = n.max(world::R_MIN).min(game.world.rmax);
        }
    }
    // FANG_AUTOPILOT=takeoff|circuit: board the An-2 on the first frame and fly it by script; FANG_FLIGHT_CAM=chase|cockpit|flyby: the camera aboard
    if let Ok(v) = std::env::var("FANG_AUTOPILOT") {
        game.set_autopilot(v.trim());
    }
    if let Ok(v) = std::env::var("FANG_FLIGHT_CAM") {
        game.set_flight_camera(v.trim());
    }
    // FANG_ORGANIC=1: start with organic towns (key T switches them on and off while running)
    if let Ok(v) = std::env::var("FANG_ORGANIC") {
        if v.trim() == "1" {
            game.start_organic();
        }
    }
    game
}

fn main() {
    let (width, height, explicit_size) = frame_size();
    let mut windowed = false;
    if let Ok(v) = std::env::var("FANG_VK_WINDOW") {
        windowed = v == "1";
    }
    let args: Vec<String> = std::env::args().collect();
    for i in 1..args.len() {
        if args[i] == "--window" {
            windowed = true;
        } else {
            eprintln!("worldvk: unknown argument {} (the only one is --window)", args[i]);
            std::process::exit(2);
        }
    }
    if windowed {
        run_window(width, height, explicit_size);
    } else {
        run_offscreen(width, height);
    }
}

// ---- offscreen: through the FANG protocol ------------------------------------------------------------------------------

// Time spent in each part of the frame loop, microseconds, summed over a report period.
struct Timing {
    on: bool,
    frames: u32,
    update: u64,
    upload: u64,
    record: u64,
    submit: u64,
    wait: u64,
    readback: u64,
    hud: u64,
    present: u64,
    triangles: u64,
    sim: u64, // the onslaught mode: the zombies' simulation, and (inside record) the draw list, posing and instance filling
    prepare: u64,
    pose: u64,
    fill: u64,
}

impl Timing {
    fn report(&mut self) {
        if !self.on || self.frames < 120 {
            return;
        }
        let n = self.frames as u64;
        eprintln!(
            "worldvk: per frame (us, mean of {}): game {} upload {} record {} submit {} gpu-wait {} readback {} hud {} pipe {}; {} triangles; horde sim {} prepare {} pose {} fill {} (the last three are part of record)",
            n,
            self.update / n,
            self.upload / n,
            self.record / n,
            self.submit / n,
            self.wait / n,
            self.readback / n,
            self.hud / n,
            self.present / n,
            self.triangles / n,
            self.sim / n,
            self.prepare / n,
            self.pose / n,
            self.fill / n
        );
        *self = Timing { on: true, frames: 0, update: 0, upload: 0, record: 0, submit: 0, wait: 0, readback: 0, hud: 0, present: 0, triangles: 0, sim: 0, prepare: 0, pose: 0, fill: 0 };
    }
}

fn run_offscreen(width: i32, height: i32) {
    let mut gpu = match Gpu::new(width, height) {
        Ok(g) => g,
        Err(e) => fail("cannot start Vulkan", e),
    };
    let mut host = Host::new(width, height);
    let mut fb = Framebuffer::new(width, height);

    let mut game = new_game(false);
    // the bridge page gives mouse motion in pixels of this frame: keep the angle per physical movement as for a 640-pixel frame
    game.mouse_sens = MOUSE_SENS * 640.0 / (width as f32);
    let mut scene = Scene::new(&game);
    let scale = (width / 640).max(1);
    let mut timing = Timing { on: false, frames: 0, update: 0, upload: 0, record: 0, submit: 0, wait: 0, readback: 0, hud: 0, present: 0, triangles: 0, sim: 0, prepare: 0, pose: 0, fill: 0 };
    if let Ok(v) = std::env::var("FANG_VK_TIMING") {
        timing.on = v == "1";
    }

    loop {
        let input = match host.poll() {
            Some(i) => i,
            None => break,
        };
        let t = Instant::now();
        game.update(&input);
        timing.update += micros(t);
        let t = Instant::now();
        game.update_horde(&input);
        timing.sim += micros(t);

        let t = Instant::now();
        scene.upload(&mut gpu, &mut game);
        timing.upload += micros(t);

        let t = Instant::now();
        scene.record(&mut gpu, &mut game);
        timing.record += micros(t);
        timing.prepare += scene.t_prepare;
        timing.pose += scene.t_pose;
        timing.fill += scene.t_fill;

        if let Err(e) = gpu.end_frame(&mut fb) {
            fail("end_frame", e);
        }
        timing.submit += gpu.stats.submit_us;
        timing.wait += gpu.stats.wait_us;
        timing.readback += gpu.stats.readback_us;
        timing.triangles += gpu.stats.triangles as u64;

        let t = Instant::now();
        game.draw_hud(&mut fb, scale, gpu.stats.triangles as i32);
        timing.hud += micros(t);

        let t = Instant::now();
        host.present(&fb);
        timing.present += micros(t);
        timing.frames += 1;
        timing.report();
    }
    // the GPU resources go when `gpu` is dropped, with a count of the validation messages if validation was on
}

// ---- window --------------------------------------------------------------------------------------------------------------

// Every non-negative number in a string, in order (so "100:800x600" works).
fn numbers(s: &str) -> Vec<u64> {
    let mut out: Vec<u64> = Vec::new();
    let mut cur: u64 = 0;
    let mut inside = false;
    for b in s.bytes() {
        if b >= 48 && b <= 57 {
            cur = (cur * 10 + ((b - 48) as u64)).min(1_000_000_000);
            inside = true;
        } else if inside {
            out.push(cur);
            cur = 0;
            inside = false;
        }
    }
    if inside {
        out.push(cur);
    }
    out
}

const MASK_LIMIT: u64 = 9_007_199_254_740_992; // 2^53, the most a JSON number holds exactly

// One piece of a script: for `frames` frames the keys and mouse buttons are held, and the mouse moves by (dx, dy) and the wheel by
// `wheel` notches on every one of them.
#[derive(Clone, Copy)]
struct Segment {
    frames: u64,
    keys: u64,
    dx: i32,
    dy: i32,
    buttons: u8,
    wheel: i32,
}

const NO_SEGMENT: Segment = Segment { frames: 0, keys: 0, dx: 0, dy: 0, buttons: 0, wheel: 0 };

fn nth(g: &[i64], i: usize) -> i64 {
    if i < g.len() {
        g[i]
    } else {
        0
    }
}

// A script as the snapshot tool reads it: [[frames,mask],...] or [[frames,mask,dx,dy,buttons,wheel],...] (JSON; the numbers of each
// inner array in order, signed, missing trailing ones zero; anything that is not a number or a bracket is skipped). Malformed
// input gives what could be read.
fn parse_script(v: &str) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::new();
    let mut depth: i32 = 0;
    let mut group: Vec<i64> = Vec::new();
    let mut cur: i64 = 0;
    let mut neg = false;
    let mut inside = false;
    for b in v.bytes() {
        if b >= 48 && b <= 57 {
            cur = (cur * 10 + ((b - 48) as i64)).min(MASK_LIMIT as i64);
            inside = true;
            continue;
        }
        if inside {
            group.push(if neg { -cur } else { cur });
            cur = 0;
            inside = false;
        }
        if b == 45 {
            neg = true;
        } else if b == 91 {
            depth += 1;
            if depth == 2 {
                group.clear();
            }
            neg = false;
        } else if b == 93 {
            if depth == 2 && group.len() >= 2 {
                out.push(Segment {
                    frames: nth(&group, 0).max(0) as u64,
                    keys: nth(&group, 1).max(0) as u64,
                    dx: nth(&group, 2).max(-1_000_000).min(1_000_000) as i32,
                    dy: nth(&group, 3).max(-1_000_000).min(1_000_000) as i32,
                    buttons: nth(&group, 4).max(0).min(7) as u8,
                    wheel: nth(&group, 5).max(-1_000_000).min(1_000_000) as i32,
                });
            }
            depth -= 1;
            neg = false;
        } else {
            neg = false;
        }
    }
    out
}

// A key mask in decimal or as 0x...; 0 if unset or unreadable.
fn env_mask(name: &str) -> u64 {
    let v = match std::env::var(name) {
        Ok(v) => v,
        Err(_) => return 0,
    };
    let t = v.trim();
    let mut m: u64 = 0;
    if t.starts_with("0x") || t.starts_with("0X") {
        for b in t.bytes().skip(2) {
            let d = if b >= 48 && b <= 57 {
                (b - 48) as u64
            } else if b >= 97 && b <= 102 {
                (b - 97 + 10) as u64
            } else if b >= 65 && b <= 70 {
                (b - 65 + 10) as u64
            } else {
                eprintln!("worldvk: ignoring {}={} (not a number)", name, v);
                return 0;
            };
            m = (m * 16 + d).min(MASK_LIMIT);
        }
    } else {
        for b in t.bytes() {
            if b < 48 || b > 57 {
                eprintln!("worldvk: ignoring {}={} (not a number)", name, v);
                return 0;
            }
            m = (m * 10 + ((b - 48) as u64)).min(MASK_LIMIT);
        }
    }
    m
}

fn env_frames() -> Option<u64> {
    match std::env::var("FANG_VK_FRAMES") {
        Ok(v) => match v.trim().parse::<u64>() {
            Ok(n) => Some(n),
            Err(_) => {
                eprintln!("worldvk: ignoring FANG_VK_FRAMES={} (want a number)", v);
                None
            }
        },
        Err(_) => None,
    }
}

// The scripted segment frame `frame` falls in (nothing pressed after the last one).
fn script_at(script: &[Segment], frame: u64) -> Segment {
    let mut end: u64 = 0;
    for i in 0..script.len() {
        end += script[i].frames;
        if frame < end {
            return script[i];
        }
    }
    NO_SEGMENT
}

// The same with the index of the segment (usize::MAX after the last one).
fn script_index(script: &[Segment], frame: u64) -> usize {
    let mut end: u64 = 0;
    for i in 0..script.len() {
        end += script[i].frames;
        if frame < end {
            return i;
        }
    }
    usize::MAX
}

// The HUD scale for a frame of this size when it follows the window: about one pixel of the 5x7 font per 180 pixels of height (2 at
// 720, 6 at 2055), no more than the width allows at 640 pixels a unit.
fn window_hud_scale(width: i32, height: i32) -> i32 {
    ((height + 180) / 360).min(width / 640).max(1)
}

// Milliseconds with one decimal, as text ("7.3").
fn tenths(ms: f64) -> String {
    let t = (ms * 10.0 + 0.5) as i64;
    format!("{}.{}", t / 10, t % 10)
}

// Writes the picture as a binary PPM (P6).
fn write_ppm(path: &str, fb: &Framebuffer) -> Result<(), String> {
    let n = (fb.width as usize) * (fb.height as usize);
    let mut out: Vec<u8> = format!("P6\n{} {}\n255\n", fb.width, fb.height).into_bytes();
    out.reserve(n * 3);
    for i in 0..n {
        out.push(fb.color[i * 4]);
        out.push(fb.color[i * 4 + 1]);
        out.push(fb.color[i * 4 + 2]);
    }
    match std::fs::write(path, out) {
        Ok(()) => Ok(()),
        Err(e) => Err(format!("cannot write {}: {}", path, e)),
    }
}

// Sums of what the frames after the warm-up cost, in microseconds (and the frame times in milliseconds).
struct WindowStats {
    frames: u64,
    stream_us: u64, // building chunks (the timed loop)
    built: u64,     // chunks built in the measured frames
    lag_sum: f64,   // per frame: how many chunks short of the view radius the nearest unbuilt chunk is
    lag_max: f64,
    lag_frames: u64, // frames with anything unbuilt inside the view
    view_tris: u64,  // triangles of the loaded chunks inside the view (before culling), summed over frames
    view_chunks: u64,
    build_max_us: u64,    // the longest single chunk build, and the longest airfield placement
    air_max_us: u64,
    filled_frames: u64,   // frames after the view was first full (the lag statistics count these only)
    plain_sum: u64, // chunks in the far variant inside the detail radius (waiting for their upgrade), summed over frames, and the most at once
    plain_max: u32,
    sum_ms: f64,
    worst_ms: f64,
    poll: u64,
    game: u64,
    upload: u64,
    record: u64,
    hud: u64,
    wait: u64,
    submit: u64,
    acquire: u64,
    present: u64,
    triangles: u64,
    sim: u64, // the onslaught mode: the simulation, then (all inside record) the draw list, posing the buckets, filling the instances
    prepare: u64,
    pose: u64,
    fill: u64,
}

fn run_window(width: i32, height: i32, explicit_size: bool) {
    let vsync = match std::env::var("FANG_VK_VSYNC") {
        Ok(v) => v != "0",
        Err(_) => true,
    };
    let max_frames = env_frames();
    let max_seconds: Option<f64> = match env_number("FANG_VK_SECONDS") {
        Some(n) => Some(n.max(0) as f64),
        None => None,
    };
    // FANG_VK_STILL_SECONDS=n: for the first n seconds the script is held back and the chunks are built as fast as they can be (20 ms a frame), so
    // that a measured flight starts with the view filled; the statistics start with the script
    let still_seconds: f64 = match env_number("FANG_VK_STILL_SECONDS") {
        Some(n) => n.max(0) as f64,
        None => 0.0,
    };
    // FANG_VK_SCRIPT_MS=1: the first number of each segment of FANG_VK_SCRIPT is milliseconds since the script started instead of frames (so a script
    // means the same at any frame rate), and its wheel notches are applied once, on the first frame of the segment
    let script_ms = match std::env::var("FANG_VK_SCRIPT_MS") {
        Ok(v) => v.trim() == "1",
        Err(_) => false,
    };
    let mut last_seg: usize = usize::MAX - 1;
    let mut script_frame0: u64 = 0;
    let mut view_filled = false;
    // FANG_VK_SLOW_MS=n: print where the time went for every frame slower than n milliseconds (after the first 30)
    let slow_ms: f64 = match env_number("FANG_VK_SLOW_MS") {
        Some(n) => n.max(1) as f64,
        None => 0.0,
    };
    let mut script_started = still_seconds <= 0.0;
    let mut stream_ms = STREAM_MS;
    if let Some(n) = env_number("FANG_VK_STREAM_MS") {
        stream_ms = n.max(0) as f64;
    }
    let held = env_mask("FANG_VK_KEYS");
    let mut script: Vec<Segment> = Vec::new();
    if let Ok(v) = std::env::var("FANG_VK_SCRIPT") {
        script = parse_script(&v);
    }
    let mut resizes: Vec<(u64, i32, i32)> = Vec::new();
    if let Ok(v) = std::env::var("FANG_VK_RESIZE") {
        let nums = numbers(&v);
        let mut i = 0;
        while i + 2 < nums.len() {
            resizes.push((nums[i], nums[i + 1] as i32, nums[i + 2] as i32));
            i += 3;
        }
    }
    let capture_path: Option<String> = match std::env::var("FANG_VK_CAPTURE") {
        Ok(v) => Some(v),
        Err(_) => None,
    };

    // the window is declared first so that it is dropped last: the swapchain needs its connection until it is gone
    let headless = match std::env::var("FANG_VK_HEADLESS") {
        Ok(v) => v == "1",
        Err(_) => false,
    };
    let opened = if headless { Window::open_unmapped("FangEngine worldvk", width, height) } else { Window::open("FangEngine worldvk", width, height) };
    let mut window = match opened {
        Ok(w) => w,
        Err(e) => fail("cannot open a window", e),
    };
    if headless {
        eprintln!("worldvk: headless: the window is created but never mapped, so nothing appears on the desktop");
    }
    let target = WindowTarget { connection: window.connection(), window: window.id() };
    // the frame is the size of the window (and follows it) unless FANG_VK_SIZE asked for a size: then it is that size, scaled to the window
    let follow = !explicit_size;
    let mut gpu = match Gpu::new_windowed(width, height, &target, vsync, follow) {
        Ok(g) => g,
        Err(e) => fail("cannot start Vulkan with a window", e),
    };
    let mut game = new_game(true);
    // mouse motion in a window is in window pixels (one is about a pixel of the screen): 0.0025 rad each
    game.mouse_sens = WINDOW_MOUSE_SENS;
    let mut scene = Scene::new(&game);
    let mut capture_fb = Framebuffer::new(1, 1); // made at the frame's size when it is wanted
    let mut seen_keys: u64 = 0; // what the input of the run came to (reported in the summary: it is how a script's keys and mouse are checked)
    let mut seen_buttons: u8 = 0;
    let mut sum_dx: i64 = 0;
    let mut sum_dy: i64 = 0;
    let mut sum_wheel: i64 = 0;
    let mut items: Vec<HudText> = Vec::new();
    let mut stats = WindowStats { frames: 0, stream_us: 0, built: 0, lag_sum: 0.0, lag_max: 0.0, lag_frames: 0, view_tris: 0, view_chunks: 0, build_max_us: 0, air_max_us: 0, filled_frames: 0, plain_sum: 0, plain_max: 0, sum_ms: 0.0, worst_ms: 0.0, poll: 0, game: 0, upload: 0, record: 0, hud: 0, wait: 0, submit: 0, acquire: 0, present: 0, triangles: 0, sim: 0, prepare: 0, pose: 0, fill: 0 };

    // the frame-rate line of the HUD, refreshed every quarter of a second
    let mut hud_fps: u64 = 0;
    let mut hud_avg_ms: f64 = 0.0;
    let mut hud_worst_ms: f64 = 0.0;
    let mut hud_count: u64 = 0;
    let mut hud_sum_ms: f64 = 0.0;
    let mut hud_peak_ms: f64 = 0.0;

    // a short run (FANG_VK_FRAMES at most the warm-up) is measured whole
    let warmup = match max_frames {
        Some(n) => {
            if n <= WARMUP_FRAMES {
                0
            } else {
                WARMUP_FRAMES
            }
        }
        None => WARMUP_FRAMES,
    };
    let mut frame: u64 = 0;
    let mut last_ms: f64 = 16.0;
    // the clocks of the script and of FANG_VK_SECONDS start here, after the window, the device and the first chunks exist
    let run_start = Instant::now();
    let mut script_t0 = Instant::now();
    let mut last = Instant::now();
    loop {
        let t = Instant::now();
        if let Err(e) = window.poll() {
            fail("window", e);
        }
        if window.take_resized() {
            let (w, h) = window.size();
            gpu.note_window_size(w, h);
        }
        for i in 0..resizes.len() {
            if resizes[i].0 == frame {
                if let Err(e) = window.resize(resizes[i].1, resizes[i].2) {
                    fail("window", e);
                }
            }
        }
        if !script_started && run_start.elapsed().as_secs_f64() >= still_seconds {
            script_started = true;
            script_frame0 = frame;
            script_t0 = Instant::now();
        }
        let mut seg = NO_SEGMENT;
        if script_started {
            let at = if script_ms { script_t0.elapsed().as_millis() as u64 } else { frame - script_frame0 };
            seg = script_at(&script, at);
            if script_ms {
                let idx = script_index(&script, at);
                if idx == last_seg {
                    seg.wheel = 0;
                }
                last_seg = idx;
            }
        }
        let mask = window.keys() | held | seg.keys;
        let quit = window.closed() || mask & KEY_ESCAPE != 0;
        // the frame follows the window (a no-op for a fixed size): done here so that everything below sees this frame's size
        if let Err(e) = gpu.sync_window() {
            fail("sync_window", e);
        }
        let out_of_time = match max_seconds {
            Some(sec) => run_start.elapsed().as_secs_f64() >= still_seconds + sec,
            None => false,
        };
        let final_frame = quit || out_of_time || match max_frames {
            Some(n) => frame + 1 >= n,
            None => false,
        };
        let capturing = final_frame && capture_path.is_some();
        if quit && !capturing {
            break;
        }
        if let Some(0) = max_frames {
            break;
        }
        let poll_us = micros(t);

        let dt = (last_ms.max(1.0).min(100.0) / 1000.0) as f32;
        let (wdx, wdy, wwheel) = window.take_mouse();
        let input = Input {
            keys: mask & !KEY_ESCAPE,
            dt: dt,
            buttons: window.buttons() | seg.buttons,
            dx: (wdx + seg.dx).max(-32768).min(32767),
            dy: (wdy + seg.dy).max(-32768).min(32767),
            wheel: (wwheel + seg.wheel).max(-128).min(127),
        };
        seen_keys |= input.keys;
        seen_buttons |= input.buttons;
        sum_dx += input.dx as i64;
        sum_dy += input.dy as i64;
        sum_wheel += input.wheel as i64;
        let t = Instant::now();
        game.update(&input);
        let game_us = micros(t);
        // the chunks beyond the 3 x 3: for about stream_ms a frame, the nearest missing one (or the nearest of the wrong variant) first, and at least
        // one; the airfields the view can touch are placed here too, one a frame (a few milliseconds each)
        let t = Instant::now();
        let mut built_now: u64 = 0;
        let mut air_us: u64 = 0;
        let mut build_us: u64 = 0;
        if game.world.airfield {
            let ta = Instant::now();
            game.world.prefetch_airfields(game.ccx, game.ccy);
            air_us = micros(ta);
        }
        loop {
            let tb = Instant::now();
            if !game.world.build_next(game.ccx, game.ccy) {
                break;
            }
            build_us = build_us.max(micros(tb));
            built_now += 1;
            if (t.elapsed().as_micros() as f64) >= (if script_started { stream_ms } else { 20.0 }) * 1000.0 {
                break;
            }
        }
        let stream_us = micros(t);
        let (front, plain) = game.world.frontier(game.ccx, game.ccy);
        let lag = ((game.world.radius + 1) as f64 - front).max(0.0);
        let t = Instant::now();
        game.update_horde(&input);
        let sim_us = micros(t);

        let t = Instant::now();
        scene.upload(&mut gpu, &mut game);
        let upload_us = micros(t);

        let t = Instant::now();
        scene.record(&mut gpu, &mut game);
        let record_us = sub0(micros(t), gpu.stats.wait_us);

        let t = Instant::now();
        items.clear();
        // the HUD follows the frame's size: the same on-screen size of text in a bigger window (a fixed frame keeps the old rule)
        let fw = gpu.width();
        let fh = gpu.height();
        let scale = if explicit_size { (fw / 640).max(1) } else { window_hud_scale(fw, fh) };
        game.hud_items(fw, fh, scale, gpu.stats.triangles as i32, &mut items);
        let mode = gpu.present_mode_name();
        let short = match mode.split(' ').next() {
            Some(m) => m.to_string(),
            None => String::new(),
        };
        let mut x = push_label(&mut items, 8 * scale, 76 * scale, scale, "FPS");
        x = push_value(&mut items, x, 76 * scale, scale, hud_fps as i32);
        x = push_label(&mut items, x + 6 * scale, 76 * scale, scale, "FRAME");
        x = push_label(&mut items, x, 76 * scale, scale, &format!("{} MS", tenths(hud_avg_ms)));
        x = push_label(&mut items, x + 6 * scale, 76 * scale, scale, "WORST");
        x = push_label(&mut items, x, 76 * scale, scale, &format!("{} MS", tenths(hud_worst_ms)));
        push_label(&mut items, x + 6 * scale, 76 * scale, scale, &short);
        for it in items.iter() {
            gpu.hud_text(it.x, it.y, it.scale, it.color, &it.text);
        }
        let hud_us = micros(t);

        if capturing && (capture_fb.width != gpu.width() || capture_fb.height != gpu.height()) {
            capture_fb = Framebuffer::new(gpu.width(), gpu.height());
        }
        let res = if capturing { gpu.end_frame_present(Some(&mut capture_fb)) } else { gpu.end_frame_present(None) };
        if let Err(e) = res {
            fail("end_frame_present", e);
        }

        // the real time of this iteration (the next one's dt, the HUD line, the summary)
        let now = Instant::now();
        let ms = (now.duration_since(last).as_micros() as f64) / 1000.0;
        last = now;
        last_ms = ms;
        if slow_ms > 0.0 && ms >= slow_ms && frame >= WARMUP_FRAMES {
            eprintln!("worldvk: slow frame {}: {:.1} ms (game {} stream {} [airfield {} longest build {}] upload {} record {} wait {} acquire {} submit {} present {} hud {} us, {} chunks built)", frame, ms, game_us, stream_us, air_us, build_us, upload_us, record_us, gpu.stats.wait_us, gpu.stats.acquire_us, gpu.stats.submit_us, gpu.stats.present_us, hud_us, built_now);
        }
        hud_count += 1;
        hud_sum_ms += ms;
        if ms > hud_peak_ms {
            hud_peak_ms = ms;
        }
        if hud_sum_ms >= 250.0 {
            hud_fps = ((hud_count as f64) * 1000.0 / hud_sum_ms + 0.5) as u64;
            hud_avg_ms = hud_sum_ms / (hud_count as f64);
            hud_worst_ms = hud_peak_ms;
            hud_count = 0;
            hud_sum_ms = 0.0;
            hud_peak_ms = 0.0;
        }
        if frame >= warmup + script_frame0 && script_started {
            stats.frames += 1;
            stats.sum_ms += ms;
            if ms > stats.worst_ms {
                stats.worst_ms = ms;
            }
            stats.poll += poll_us;
            stats.game += game_us;
            stats.upload += upload_us;
            stats.stream_us += stream_us;
            if build_us > stats.build_max_us {
                stats.build_max_us = build_us;
            }
            if air_us > stats.air_max_us {
                stats.air_max_us = air_us;
            }
            stats.built += built_now;
            if lag == 0.0 {
                view_filled = true;
            }
            if view_filled {
                stats.filled_frames += 1;
                stats.lag_sum += lag;
                if lag > stats.lag_max {
                    stats.lag_max = lag;
                }
                if lag > 0.0 {
                    stats.lag_frames += 1;
                }
            }
            stats.view_tris += scene.tris_in_view;
            stats.view_chunks += scene.in_view as u64;
            stats.plain_sum += plain as u64;
            if plain > stats.plain_max {
                stats.plain_max = plain;
            }
            stats.record += record_us;
            stats.sim += sim_us;
            stats.prepare += scene.t_prepare;
            stats.pose += scene.t_pose;
            stats.fill += scene.t_fill;
            stats.hud += hud_us;
            stats.wait += gpu.stats.wait_us;
            stats.submit += gpu.stats.submit_us;
            stats.acquire += gpu.stats.acquire_us;
            stats.present += gpu.stats.present_us;
            stats.triangles += gpu.stats.triangles as u64;
        }
        if capturing {
            if let Some(path) = capture_path.as_ref() {
                if let Err(e) = write_ppm(path, &capture_fb) {
                    fail("capture", e);
                }
            }
        }
        frame += 1;
        if final_frame {
            break;
        }
    }

    let pool = gpu.pool_stats();
    let n = stats.frames.max(1);
    let mean = stats.sum_ms / (n as f64);
    eprintln!(
        "worldvk: summary: {} | present {} | {} frames ({} measured) | frame time mean {:.2} ms ({:.1} fps) worst {:.2} ms | per frame us: poll {} game {} upload {} record {} hud {} fence-wait {} acquire {} submit {} present {} | horde us: sim {} prepare {} pose {} fill {} (prepare, pose and fill are part of record) | far view: stream {} us, {} chunks built ({:.1}/s), longest chunk build {} us, longest airfield placement {} us, unbuilt frontier lag (after the view was first full) mean {:.2} max {:.2} chunks ({} of {} frames behind), chunks inside the detail radius still in the far variant mean {} max {}, in view {} chunks {} triangles, pool {} blocks {} MB reserved {} MB used (view {}, max {}, detail {}) | {} triangles drawn | swapchain rebuilt {} times, now {}x{} | frame {}x{} (made again {} times, {}) | input: keys seen {:#x} buttons seen {} mouse travel dx {} dy {} wheel {}",
        gpu.device_name(),
        gpu.present_mode_name(),
        frame,
        stats.frames,
        mean,
        1000.0 / mean.max(0.000001),
        stats.worst_ms,
        stats.poll / n,
        stats.game / n,
        stats.upload / n,
        stats.record / n,
        stats.hud / n,
        stats.wait / n,
        stats.acquire / n,
        stats.submit / n,
        stats.present / n,
        stats.sim / n,
        stats.prepare / n,
        stats.pose / n,
        stats.fill / n,
        stats.stream_us / n,
        stats.built,
        (stats.built as f64) * 1000.0 / stats.sum_ms.max(0.001),
        stats.build_max_us,
        stats.air_max_us,
        stats.lag_sum / (stats.filled_frames.max(1) as f64),
        stats.lag_max,
        stats.lag_frames,
        stats.filled_frames,
        stats.plain_sum / n,
        stats.plain_max,
        stats.view_chunks / n,
        stats.view_tris / n,
        pool.0,
        pool.1 >> 20,
        pool.2 >> 20,
        game.world.radius,
        game.world.rmax,
        game.world.detail,
        stats.triangles / n,
        gpu.swapchain_recreations(),
        gpu.swapchain_size().0,
        gpu.swapchain_size().1,
        gpu.width(),
        gpu.height(),
        gpu.frame_resizes(),
        if explicit_size { "fixed size, scaled to the window" } else { "the size of the window" },
        seen_keys,
        seen_buttons,
        sum_dx,
        sum_dy,
        sum_wheel
    );
    // the GPU resources go when `gpu` is dropped (then the window closes)
}
