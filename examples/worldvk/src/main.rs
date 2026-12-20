// Fang world on Vulkan: the same world, controls, HUD and seeds as examples/world, drawn by the GPU backend (fangvk) at
// 1280 x 720 with multisampling, per-fragment lighting and fog, and a sky. worldlib has everything that is not drawing; this file
// uploads each streamed chunk's batch as a GPU mesh, skins the figure on the CPU into the dynamic vertex buffer, and sends
// the finished frame down the FANG protocol with the HUD drawn on top.
// Environment: FANG_VK_SIZE=WxH (default 1280x720), FANG_VK_VIEW=n (starting view distance in chunks, default 8), FANG_VK_TIMING=1 (print
// where the time goes, every 120 frames, to stderr), and fangvk's own (FANG_VK_VALIDATE, FANG_VK_MSAA, FANG_VK_DEVICE).

use std::time::Instant;

use fang::camera::Camera;
use fang::frame::Framebuffer;
use fang::host::Host;
use fang::math::{Mat4, Vec3};
use fangvk::gpu::{Environment, Gpu, MeshId};
use fangvk::mesh::{push_batch, push_skinned, Vertex};
use worldlib::game::{Game, FOG, SKY_TOP};
use worldlib::world;

const DEFAULT_WIDTH: i32 = 1280;
const DEFAULT_HEIGHT: i32 = 720;
const DEFAULT_VIEW: i32 = 8; // chunks each way; the software world starts at 6, and a frame this size is still fast enough

fn fail(what: &str, e: String) -> ! {
    eprintln!("worldvk: {}: {}", what, e);
    std::process::exit(1);
}

// FANG_VK_SIZE=WxH, else the default.
fn frame_size() -> (i32, i32) {
    if let Ok(v) = std::env::var("FANG_VK_SIZE") {
        let parts: Vec<&str> = v.split('x').collect();
        if parts.len() == 2 {
            if let (Ok(w), Ok(h)) = (parts[0].parse::<i32>(), parts[1].parse::<i32>()) {
                if w >= 64 && h >= 64 && w <= 4096 && h <= 4096 {
                    return (w, h);
                }
            }
        }
        eprintln!("worldvk: ignoring FANG_VK_SIZE={} (want WxH, 64 to 4096)", v);
    }
    (DEFAULT_WIDTH, DEFAULT_HEIGHT)
}

// The chunk of a world slot that is on the GPU.
#[derive(Clone, Copy)]
struct Resident {
    mesh: Option<MeshId>,
    cx: i32,
    cy: i32,
}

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
}

impl Timing {
    fn report(&mut self) {
        if !self.on || self.frames < 120 {
            return;
        }
        let n = self.frames as u64;
        eprintln!(
            "worldvk: per frame (us, mean of {}): game {} upload {} record {} submit {} gpu-wait {} readback {} hud {} pipe {}; {} triangles",
            n,
            self.update / n,
            self.upload / n,
            self.record / n,
            self.submit / n,
            self.wait / n,
            self.readback / n,
            self.hud / n,
            self.present / n,
            self.triangles / n
        );
        *self = Timing { on: true, frames: 0, update: 0, upload: 0, record: 0, submit: 0, wait: 0, readback: 0, hud: 0, present: 0, triangles: 0 };
    }
}

fn micros(t: Instant) -> u64 {
    t.elapsed().as_micros() as u64
}

fn main() {
    let (width, height) = frame_size();
    let mut gpu = match Gpu::new(width, height) {
        Ok(g) => g,
        Err(e) => fail("cannot start Vulkan", e),
    };
    let mut host = Host::new(width, height);
    let mut fb = Framebuffer::new(width, height);

    let mut game = Game::new();
    game.world.radius = DEFAULT_VIEW;
    if let Ok(v) = std::env::var("FANG_VK_VIEW") {
        if let Ok(n) = v.parse::<i32>() {
            game.world.radius = n.max(world::R_MIN).min(world::R_MAX);
        }
    }
    let mut camera = Camera::new();
    camera.near = 0.05;
    let env = |reach: f32| Environment {
        light_dir: Vec3::new(0.45, 0.85, 0.35),
        ambient: 0.6,
        fog_color: FOG,
        fog_start: (reach - 2.0) * 0.586,
        fog_end: reach - 2.0,
        sky_top: SKY_TOP,
        sun_glow: 0.35,
    };

    let mut resident: Vec<Resident> = vec![Resident { mesh: None, cx: 0, cy: 0 }; game.world.slots.len()];
    let mut verts: Vec<Vertex> = Vec::new();
    let mut skin_verts: Vec<Vertex> = Vec::new();
    let mut skin_mats: Vec<Mat4> = Vec::new();
    let mut skin_posed: Vec<Vec3> = Vec::new();
    let scale = (width / 640).max(1);
    let mut timing = Timing { on: false, frames: 0, update: 0, upload: 0, record: 0, submit: 0, wait: 0, readback: 0, hud: 0, present: 0, triangles: 0 };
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

        // the GPU copy of every chunk that has been replaced or dropped goes now; the ones that came into view are uploaded
        let t = Instant::now();
        for i in 0..game.world.slots.len() {
            let s = &game.world.slots[i];
            let r = resident[i];
            if let Some(m) = r.mesh {
                if !s.live || s.cx != r.cx || s.cy != r.cy {
                    gpu.release_mesh(m);
                    resident[i].mesh = None;
                }
            }
        }
        let rad = game.world.radius;
        for dy in -rad..(rad + 1) {
            for dx in -rad..(rad + 1) {
                if let Some(i) = game.world.get(game.ccx + dx, game.ccy + dy) {
                    if resident[i].mesh.is_none() {
                        let s = &game.world.slots[i];
                        verts.clear();
                        push_batch(&s.land, &mut verts);
                        match gpu.upload_mesh(&verts) {
                            Ok(m) => resident[i] = Resident { mesh: Some(m), cx: s.cx, cy: s.cy },
                            Err(e) => fail("cannot upload a chunk", e),
                        }
                    }
                }
            }
        }
        timing.upload += micros(t);

        let t = Instant::now();
        camera.far = game.reach + 10.0;
        camera.position = game.cam_pos;
        camera.orientation = game.cam_orient;
        if let Err(e) = gpu.begin_frame(&camera, &env(game.reach)) {
            fail("begin_frame", e);
        }
        for dy in -rad..(rad + 1) {
            for dx in -rad..(rad + 1) {
                if let Some(i) = game.world.get(game.ccx + dx, game.ccy + dy) {
                    if let Some(m) = resident[i].mesh {
                        gpu.draw_mesh(m, Vec3::new((dx * 10) as f32, 0.0, (dy * 10) as f32));
                    }
                }
            }
        }
        let model = game.ch.pose(game.ox, game.oy);
        skin_verts.clear();
        push_skinned(game.ch.mesh(), game.ch.bones(), &model, &mut skin_mats, &mut skin_posed, &mut skin_verts);
        gpu.draw_dynamic(&skin_verts);
        timing.record += micros(t);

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
