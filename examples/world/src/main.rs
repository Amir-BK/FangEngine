// Fang world: run around an endless, seeded, streamed world in the clay-diorama look of ZombieGame, as a figure seen from a boom
// camera (character mode, the default), or fly over it (free-fly mode).
//   character mode                                          free-fly mode
//   up / down     run forward / back (camera relative)      up / down  forward / back
//   left / right  turn the camera around the figure         left / right  turn
//   Q / E         strafe left / right                       shift (thrust)  rise
//   shift         walk (slow)                               X (brake)  descend
//   space (fire)  sprint                                    space (fire)  go fast
//   X (brake)     hold: close-up camera
//   C switches between the two modes, enter (restart) starts the next seed.
// The terrain, roads, lots, biomes, trees and colours come from worldgen (a port of the game's generators); character.rs is the
// figure and its camera; this file is the modes, the chunk ring and the HUD.

mod body;
mod character;
mod chunk;
mod gfx;
mod rigdata;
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

use character::{Boom, Character, GAIT_NAMES};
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

fn begin_seed(world: &mut World, cam: &mut Cam, ch: &mut Character, boom: &mut Boom, idx: usize) {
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
    ch.place(cam.x, cam.y, 0.0);
    ch.ground(world);
    *boom = Boom::new(0.0);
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
    let mut ch = Character::new();
    let mut boom = Boom::new(0.0);
    begin_seed(&mut world, &mut cam, &mut ch, &mut boom, 0);
    let mut char_mode = true;
    let mut snap = true; // put the boom camera straight behind the figure (first frame, mode switch, new seed)
    let mut prev_restart = false;
    let mut prev_camera = false;
    let mut prev_more = false;
    let mut prev_less = false;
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
            begin_seed(&mut world, &mut cam, &mut ch, &mut boom, next);
            snap = true;
        }
        prev_restart = input.restart();
        if input.camera() && !prev_camera {
            char_mode = !char_mode;
            snap = true;
            if !char_mode {
                // free-fly starts where the boom camera was; the figure stays where it stands
                cam.alt = cam.alt.max(0.0);
            }
        }
        prev_camera = input.camera();
        // view distance: [ and ] change how many chunks are streamed and drawn, and the fog and far plane with them
        if input.more() && !prev_more && world.radius < world::R_MAX {
            world.radius += 1;
        }
        if input.less() && !prev_less && world.radius > world::R_MIN {
            world.radius -= 1;
        }
        prev_more = input.more();
        prev_less = input.less();
        let reach = (world.radius * 10) as f32;
        r.camera.far = reach + 10.0;
        r.fog_end = reach - 2.0;
        r.fog_start = (reach - 2.0) * 0.586;

        let mut ground = 0.0;
        let speed_now: f32;
        if char_mode {
            // controls: the move direction is relative to the camera; the figure turns towards it
            let mut fwd = 0.0f32;
            if input.up() {
                fwd += 1.0;
            }
            if input.down() {
                fwd -= 1.0;
            }
            let mut strafe = 0.0f32;
            if input.strafe_right() {
                strafe += 1.0;
            }
            if input.strafe_left() {
                strafe -= 1.0;
            }
            let mut turn = 0.0f32;
            if input.left() {
                turn += 1.0;
            }
            if input.right() {
                turn -= 1.0;
            }
            // the camera's forward and right in the world's (x, y) plane
            let fx = -sin(boom.yaw);
            let fy = -cos(boom.yaw);
            let rx = cos(boom.yaw);
            let ry = -sin(boom.yaw);
            let mut dx = fx * fwd + rx * strafe;
            let mut dy = fy * fwd + ry * strafe;
            let len = (dx * dx + dy * dy).sqrt();
            let mut dir = None;
            if len > 0.001 {
                dx /= len;
                dy /= len;
                dir = Some((dx, dy));
            }
            // the ground under the figure has to exist before it moves on
            let hx = (ch.x / 1000.0).floor() as i32;
            let hy = (ch.y / 1000.0).floor() as i32;
            world.stream(hx, hy, 1, 0);
            ch.step(dt, dir, input.thrust(), input.fire());
            let nx = (ch.x / 1000.0).floor() as i32;
            let ny = (ch.y / 1000.0).floor() as i32;
            world.stream(nx, ny, 1, 0);
            ch.ground(&world);
            ch.animate(dt);
            speed_now = ch.speed;
            let v = boom.update(&world, &ch, turn, input.brake(), dt, snap);
            cam.x = v.x;
            cam.y = v.y;
            cam.alt = v.alt;
            cam.yaw = v.yaw;
            cam.pitch = v.pitch;
            ground = ch.z;
        } else {
            // the figure stands still while the camera flies
            ch.step(dt, None, false, false);
            ch.animate(dt);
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
            speed_now = move_s as f32;
            let climb = if fast { 1500.0 } else { 450.0 };
            if input.thrust() {
                cam.alt += climb * dtd;
            }
            if input.brake() {
                cam.alt -= climb * dtd;
            }
        }
        snap = false;

        // streaming: the chunk ring around the camera (one new chunk per frame)
        let ccx = (cam.x / 1000.0).floor() as i32;
        let ccy = (cam.y / 1000.0).floor() as i32;
        world.prefetch_lakes(ccx, ccy);
        world.stream(ccx, ccy, 1, if world.radius > world::R_DEFAULT { 3 } else { 1 });

        if !char_mode {
            // stay above the ground (the mesh itself, a little ahead too) and above the water
            let fx = -(sin(cam.yaw) as f64);
            let fy = -(cos(cam.yaw) as f64);
            let mut g = world.surface(cam.x, cam.y);
            let ahead = world.surface(cam.x + fx * 90.0, cam.y + fy * 90.0);
            if ahead > g {
                g = ahead;
            }
            if g < WATER_Y {
                g = WATER_Y;
            }
            ground = g;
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
        }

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
        let rad = world.radius;
        for dy in -rad..(rad + 1) {
            for dx in -rad..(rad + 1) {
                if let Some(i) = world.get(ccx + dx, ccy + dy) {
                    r.draw_batch(&world.slots[i].land, Vec3::new((dx * 10) as f32, 0.0, (dy * 10) as f32));
                }
            }
        }
        ch.draw(&mut r, ox, oy);

        // HUD
        font::draw_text(&mut r.fb, 9, 9, 2, Color::rgb(30, 40, 60), "FANG WORLD");
        font::draw_text(&mut r.fb, 8, 8, 2, Color::WHITE, "FANG WORLD");
        let mut x = label(&mut r.fb, 8, 28, "SEED");
        x = label(&mut r.fb, x, 28, SEEDS[world.seed_idx]);
        let b = biome_at(&world.seed, ch_or_cam_x(char_mode, &ch, &cam), ch_or_cam_y(char_mode, &ch, &cam));
        label(&mut r.fb, x, 28, biome_name(b));
        let mut x2 = label(&mut r.fb, 8, 40, if char_mode { "CHARACTER" } else { "FREE-FLY" });
        x2 = label(&mut r.fb, x2, 40, "X");
        x2 = value(&mut r.fb, x2, 40, clamp_i32(if char_mode { ch.x } else { cam.x }));
        x2 = label(&mut r.fb, x2, 40, "Y");
        x2 = value(&mut r.fb, x2, 40, clamp_i32(if char_mode { ch.y } else { cam.y }));
        if char_mode {
            x2 = label(&mut r.fb, x2, 40, "PACE");
            label(&mut r.fb, x2, 40, GAIT_NAMES[ch.gait]);
        } else {
            x2 = label(&mut r.fb, x2, 40, "ALT");
            value(&mut r.fb, x2, 40, clamp_i32(cam.alt - ground));
        }
        let mut x3 = label(&mut r.fb, 8, 52, "CHUNK");
        x3 = value(&mut r.fb, x3, 52, ccx);
        x3 = value(&mut r.fb, x3, 52, ccy);
        x3 = label(&mut r.fb, x3 + 6, 52, "LOADED");
        x3 = value(&mut r.fb, x3, 52, world.live as i32);
        x3 = label(&mut r.fb, x3 + 6, 52, "VIEW");
        value(&mut r.fb, x3, 52, world.radius);
        let mut x4 = label(&mut r.fb, 8, 64, "TRIS");
        x4 = value(&mut r.fb, x4, 64, r.tris_drawn as i32);
        x4 = label(&mut r.fb, x4 + 6, 64, "SPEED");
        x4 = value(&mut r.fb, x4, 64, clamp_i32(speed_now as f64));
        if char_mode {
            x4 = label(&mut r.fb, x4 + 6, 64, "SLIDE");
            value(&mut r.fb, x4, 64, clamp_i32((ch.speed - ch.foot_speed()).abs() as f64));
        }
        if char_mode {
            label(&mut r.fb, 8, HEIGHT - 12, "UP/DOWN RUN  LEFT/RIGHT CAMERA  Q/E STRAFE  SHIFT WALK  SPACE SPRINT  X CLOSE  C FLY  -/+ VIEW  ENTER SEED");
        } else {
            label(&mut r.fb, 8, HEIGHT - 12, "ARROWS MOVE  SHIFT UP  X DOWN  SPACE FAST  C CHARACTER  -/+ VIEW  ENTER SEED");
        }

        host.present(&r.fb);
    }
}

fn ch_or_cam_x(char_mode: bool, ch: &Character, cam: &Cam) -> f64 {
    if char_mode {
        ch.x
    } else {
        cam.x
    }
}

fn ch_or_cam_y(char_mode: bool, ch: &Character, cam: &Cam) -> f64 {
    if char_mode {
        ch.y
    } else {
        cam.y
    }
}
