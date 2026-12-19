// Fang world: fly or walk through an endless, seeded, streamed world in the clay-diorama look of ZombieGame.
//   left / right  turn         up / down  forward / back
//   shift (thrust) rise        X (brake)  descend
//   space (fire)  go fast      enter (restart) next seed
// The terrain, roads, lots, biomes, trees and colours come from worldgen (a port of the game's generators); this file is the
// camera, the chunk ring and the HUD.

mod chunk;
mod gfx;
mod scatter;
mod shapes;
mod town;
mod world;

use fang::color::Color;
use fang::font;
use fang::host::Host;
use fang::math::{cos, sin, tan, Quat, Vec3};
use fang::render::Renderer;
use worldgen::biome::{biome_at, biome_name, DESERT, SWAMP};
use worldgen::roads::{hub, town_at};

use chunk::WATER_Y;
use world::World;

const SEEDS: [&str; 6] = ["dead-signal", "ashfall", "mirelands", "cinder-fork", "salt-flats", "greenwater"];
const WIDTH: i32 = 640;
const HEIGHT: i32 = 360;
const EYE: f64 = 60.0; // game units
const FOG: Color = Color { r: 223, g: 233, b: 255 };
const SKY_TOP: Color = Color { r: 120, g: 168, b: 226 };

struct Cam {
    x: f64,
    y: f64,
    alt: f64,
    yaw: f32,
    pitch: f32,
}

// Where a seed starts: seed 0 at the spawn, the others at the first town in a desert or swamp (else any town) near the origin.
fn start_point(idx: usize, name: &str) -> (f64, f64) {
    if idx == 0 {
        return (0.0, 0.0);
    }
    let seed = worldgen::hash::Seed::new(name);
    let mut any_x = 0.0;
    let mut any_y = 0.0;
    let mut have_any = false;
    for ring in 1..4 {
        for ty in -ring..(ring + 1) {
            for tx in -ring..(ring + 1) {
                let t = town_at(&seed, tx, ty);
                if !t.ok {
                    continue;
                }
                let px = (t.cx as f64) * 960.0;
                let py = (t.cy as f64) * 960.0;
                let b = biome_at(&seed, px, py);
                if b == DESERT || b == SWAMP {
                    return (px, py);
                }
                if !have_any {
                    have_any = true;
                    any_x = px;
                    any_y = py;
                }
            }
        }
    }
    if have_any {
        return (any_x, any_y);
    }
    let h = hub(&seed, 1, 0);
    ((h.0 as f64) * 960.0, (h.1 as f64) * 960.0)
}

fn begin_seed(world: &mut World, cam: &mut Cam, idx: usize) {
    let name = SEEDS[idx];
    world.set_seed(name, idx);
    let p = start_point(idx, name);
    cam.x = p.0;
    cam.y = p.1;
    cam.yaw = 0.0;
    cam.pitch = -0.25;
    let ccx = (cam.x / 1000.0).floor() as i32;
    let ccy = (cam.y / 1000.0).floor() as i32;
    world.stream(ccx, ccy, 3, 0);
    cam.alt = world.surface(cam.x, cam.y).max(WATER_Y) + 1400.0;
}

fn draw_signed(fb: &mut fang::frame::Framebuffer, x: i32, y: i32, scale: i32, col: Color, v: i32) -> i32 {
    let mut cx = x;
    let mut mag = v as i64;
    if v < 0 {
        font::draw_char(fb, cx, y, scale, col, 45);
        cx += 6 * scale;
        mag = 0 - mag;
    }
    let w = font::draw_number(fb, cx, y, scale, col, mag as u32);
    cx + w + 6 * scale
}

fn clamp_i32(v: f64) -> i32 {
    if v > 999999999.0 {
        return 999999999;
    }
    if v < -999999999.0 {
        return -999999999;
    }
    v as i32
}

fn label(fb: &mut fang::frame::Framebuffer, x: i32, y: i32, text: &str) -> i32 {
    font::draw_text(fb, x + 1, y + 1, 1, Color::rgb(30, 40, 60), text);
    font::draw_text(fb, x, y, 1, Color::WHITE, text);
    x + font::text_width(text, 1) + 6
}

fn value(fb: &mut fang::frame::Framebuffer, x: i32, y: i32, v: i32) -> i32 {
    draw_signed(fb, x + 1, y + 1, 1, Color::rgb(30, 40, 60), v);
    draw_signed(fb, x, y, 1, Color::rgb(255, 244, 200), v)
}

fn main() {
    let mut host = Host::new(WIDTH, HEIGHT);
    let mut r = Renderer::new(WIDTH, HEIGHT);
    r.camera.near = 0.05;
    r.camera.far = 70.0;
    r.fog_color = FOG;
    r.fog_start = 34.0;
    r.fog_end = 58.0;
    r.light_dir = Vec3::new(0.45, 0.85, 0.35);
    r.ambient = 0.6;

    let mut world = World::new(SEEDS[0]);
    let mut cam = Cam { x: 0.0, y: 0.0, alt: 0.0, yaw: 0.0, pitch: -0.25 };
    begin_seed(&mut world, &mut cam, 0);
    let mut prev_restart = false;
    let half_tan = tan(r.camera.fov_y * 0.5);

    loop {
        let input = match host.poll() {
            Some(i) => i,
            None => break,
        };
        let dt = input.dt;
        let dtd = dt as f64;
        if input.restart() && !prev_restart {
            let next = (world.seed_idx + 1) % SEEDS.len();
            begin_seed(&mut world, &mut cam, next);
        }
        prev_restart = input.restart();

        // controls
        if input.left() {
            cam.yaw += 1.5 * dt;
        }
        if input.right() {
            cam.yaw -= 1.5 * dt;
        }
        let fast = input.fire();
        let speed = if fast { 2600.0 } else { 520.0 };
        let fx = -(sin(cam.yaw) as f64);
        let fy = -(cos(cam.yaw) as f64);
        let mut move_s = 0.0;
        if input.up() {
            move_s += speed;
        }
        if input.down() {
            move_s -= speed * 0.6;
        }
        cam.x += fx * move_s * dtd;
        cam.y += fy * move_s * dtd;
        let speed_now = move_s;
        let climb = if fast { 1500.0 } else { 450.0 };
        if input.thrust() {
            cam.alt += climb * dtd;
        }
        if input.brake() {
            cam.alt -= climb * dtd;
        }

        // streaming: the chunk ring around the camera (one new chunk per frame)
        let ccx = (cam.x / 1000.0).floor() as i32;
        let ccy = (cam.y / 1000.0).floor() as i32;
        world.prefetch_lakes(ccx, ccy);
        world.stream(ccx, ccy, 1, 1);

        // stay above the ground (the mesh itself, a little ahead too) and above the water
        let mut ground = world.surface(cam.x, cam.y);
        let ahead = world.surface(cam.x + fx * 90.0, cam.y + fy * 90.0);
        if ahead > ground {
            ground = ahead;
        }
        if ground < WATER_Y {
            ground = WATER_Y;
        }
        let floor_alt = ground + EYE;
        if cam.alt < floor_alt {
            cam.alt = floor_alt;
        }
        if cam.alt > 14000.0 {
            cam.alt = 14000.0;
        }
        // look down more the higher we are
        let mut above = (cam.alt - ground) / 4000.0;
        if above > 1.0 {
            above = 1.0;
        }
        let target = -0.06 - 0.5 * (above as f32);
        cam.pitch += (target - cam.pitch) * (3.0 * dt).min(1.0);

        // camera, rebased to its chunk (positions in fang units are exact within a chunk)
        let ox = (ccx as f64) * 1000.0;
        let oy = (ccy as f64) * 1000.0;
        r.camera.position = Vec3::new(((cam.x - ox) * 0.01) as f32, (cam.alt * 0.01) as f32, ((cam.y - oy) * 0.01) as f32);
        let qy = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), cam.yaw);
        let qx = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), cam.pitch);
        r.camera.orientation = qy.mul(qx).normalized();

        r.begin_frame(FOG);
        // sky: blue at the top fading into the fog colour at the horizon
        let mut hy = (HEIGHT as f32) * 0.5 + (HEIGHT as f32) * 0.5 * tan(cam.pitch) / half_tan;
        if hy > (HEIGHT as f32) {
            hy = HEIGHT as f32;
        }
        if hy > 1.0 {
            r.fb.gradient_rows(0, hy as i32, SKY_TOP, FOG);
        }
        for dy in -world::R..(world::R + 1) {
            for dx in -world::R..(world::R + 1) {
                if let Some(i) = world.get(ccx + dx, ccy + dy) {
                    r.draw_batch(&world.slots[i].land, Vec3::new((dx * 10) as f32, 0.0, (dy * 10) as f32));
                }
            }
        }

        // HUD
        font::draw_text(&mut r.fb, 9, 9, 2, Color::rgb(30, 40, 60), "FANG WORLD");
        font::draw_text(&mut r.fb, 8, 8, 2, Color::WHITE, "FANG WORLD");
        let mut x = label(&mut r.fb, 8, 28, "SEED");
        x = label(&mut r.fb, x, 28, SEEDS[world.seed_idx]);
        let b = biome_at(&world.seed, cam.x, cam.y);
        label(&mut r.fb, x, 28, biome_name(b));
        let mut x2 = label(&mut r.fb, 8, 40, "X");
        x2 = value(&mut r.fb, x2, 40, clamp_i32(cam.x));
        x2 = label(&mut r.fb, x2, 40, "Y");
        x2 = value(&mut r.fb, x2, 40, clamp_i32(cam.y));
        x2 = label(&mut r.fb, x2, 40, "ALT");
        value(&mut r.fb, x2, 40, clamp_i32(cam.alt - ground));
        let mut x3 = label(&mut r.fb, 8, 52, "CHUNK");
        x3 = value(&mut r.fb, x3, 52, ccx);
        x3 = value(&mut r.fb, x3, 52, ccy);
        x3 = label(&mut r.fb, x3 + 6, 52, "LOADED");
        value(&mut r.fb, x3, 52, world.live as i32);
        let mut x4 = label(&mut r.fb, 8, 64, "TRIS");
        x4 = value(&mut r.fb, x4, 64, r.tris_drawn as i32);
        x4 = label(&mut r.fb, x4 + 6, 64, "SPEED");
        value(&mut r.fb, x4, 64, clamp_i32(speed_now));
        label(&mut r.fb, 8, HEIGHT - 12, "ARROWS MOVE  SHIFT UP  X DOWN  SPACE FAST  ENTER NEXT SEED");

        host.present(&r.fb);
    }
}
