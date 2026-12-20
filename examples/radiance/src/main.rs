// radiance - a top-down 2D lighting demo: a box you move among walls, coloured lights and a patch of fog, lit by
// reciprocal holographic radiance cascades (hrc.rs; the algorithm is Orion Reed's, see that file). Light is solved on a
// 256 x 128 grid of cells every frame, with soft shadows and coloured mixing, and drawn scaled up 2.5 times.
//
// Controls: arrows move the box, Space switches its lamp, Enter the next room.

mod hrc;

use fang::color::Color;
use fang::font;
use fang::host::Host;
use fang::frame::Framebuffer;
use fang::math::{cos, sin};

const WIDTH: i32 = 640;
const HEIGHT: i32 = 360;
const GW: usize = 256;
const GH: usize = 128;
const TOP: i32 = 20; // the grid is drawn at y = TOP, 640 x 320
const EXPOSURE: f32 = 0.6;
const SPEED: f32 = 46.0; // cells per second
const BOX: f32 = 7.0;

#[derive(Clone, Copy)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

#[derive(Clone, Copy)]
struct Light {
    x: f32,
    y: f32,
    size: f32,
    r: f32,
    g: f32,
    b: f32,
    orbit: f32, // radius of a slow circle, 0 = fixed
    rate: f32,
}

struct Room {
    name: &'static str,
    walls: Vec<Rect>,
    fog: Vec<Rect>,
    lights: Vec<Light>,
    start: (f32, f32),
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x: x, y: y, w: w, h: h }
}

fn light(x: f32, y: f32, r: f32, g: f32, b: f32, orbit: f32, rate: f32) -> Light {
    Light { x: x, y: y, size: 4.0, r: r, g: g, b: b, orbit: orbit, rate: rate }
}

fn rooms() -> Vec<Room> {
    let mut v: Vec<Room> = Vec::new();
    v.push(Room {
        name: "COURTYARD",
        walls: vec![rect(58.0, 28.0, 24.0, 16.0), rect(110.0, 72.0, 10.0, 38.0), rect(150.0, 22.0, 40.0, 8.0), rect(192.0, 58.0, 20.0, 20.0), rect(28.0, 86.0, 30.0, 10.0), rect(214.0, 98.0, 26.0, 8.0), rect(96.0, 14.0, 8.0, 8.0)],
        fog: vec![rect(150.0, 84.0, 34.0, 28.0)],
        lights: vec![light(20.0, 18.0, 9.0, 1.2, 0.8, 0.0, 0.0), light(236.0, 24.0, 1.0, 8.0, 2.0, 0.0, 0.0), light(132.0, 112.0, 1.2, 2.5, 10.0, 0.0, 0.0), light(128.0, 48.0, 7.0, 5.0, 2.5, 14.0, 0.7)],
        start: (128.0, 66.0),
    });
    v.push(Room {
        name: "SLATS",
        walls: vec![rect(40.0, 20.0, 4.0, 60.0), rect(60.0, 48.0, 4.0, 60.0), rect(80.0, 20.0, 4.0, 60.0), rect(100.0, 48.0, 4.0, 60.0), rect(150.0, 40.0, 60.0, 4.0), rect(150.0, 84.0, 60.0, 4.0), rect(150.0, 40.0, 4.0, 18.0), rect(150.0, 70.0, 4.0, 18.0)],
        fog: vec![rect(200.0, 10.0, 46.0, 24.0)],
        lights: vec![light(14.0, 64.0, 10.0, 3.0, 1.0, 0.0, 0.0), light(180.0, 62.0, 1.0, 6.0, 9.0, 0.0, 0.0), light(232.0, 110.0, 9.0, 1.0, 7.0, 8.0, 1.1)],
        start: (124.0, 100.0),
    });
    v.push(Room {
        name: "PINHOLE",
        walls: vec![rect(84.0, 0.0, 5.0, 60.0), rect(84.0, 66.0, 5.0, 62.0), rect(168.0, 0.0, 5.0, 30.0), rect(168.0, 36.0, 5.0, 56.0), rect(168.0, 98.0, 5.0, 30.0)],
        fog: vec![],
        lights: vec![light(30.0, 62.0, 12.0, 10.0, 8.0, 0.0, 0.0), light(128.0, 20.0, 9.0, 1.0, 1.0, 0.0, 0.0), light(128.0, 108.0, 1.0, 2.0, 10.0, 0.0, 0.0), light(224.0, 62.0, 1.0, 9.0, 3.0, 12.0, 0.9)],
        start: (128.0, 64.0),
    });
    v
}

struct Across {
    solver: hrc::Solver,
    emission: Vec<f32>,
    opacity: Vec<f32>,
    fluence: Vec<f32>,
}

struct Grid {
    emission: Vec<f32>,
    opacity: Vec<f32>,
    kind: Vec<u8>, // 0 floor, 1 wall, 2 light, 3 the box, 4 fog
}

fn fill(g: &mut Grid, r: Rect, kind: u8, opacity: f32, er: f32, eg: f32, eb: f32) {
    let x0 = (r.x.floor() as i32).max(0);
    let y0 = (r.y.floor() as i32).max(0);
    let x1 = ((r.x + r.w).floor() as i32).min(GW as i32);
    let y1 = ((r.y + r.h).floor() as i32).min(GH as i32);
    for y in y0..y1 {
        for x in x0..x1 {
            let i = (y as usize) * GW + (x as usize);
            g.kind[i] = kind;
            g.opacity[i] = opacity;
            g.emission[i * 3] = er;
            g.emission[i * 3 + 1] = eg;
            g.emission[i * 3 + 2] = eb;
        }
    }
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

fn light_rect(l: &Light, t: f32) -> Rect {
    let cx = l.x + l.orbit * cos(t * l.rate);
    let cy = l.y + l.orbit * sin(t * l.rate);
    rect(cx - l.size * 0.5, cy - l.size * 0.5, l.size, l.size)
}

fn blocked(room: &Room, b: Rect) -> bool {
    if b.x < 0.0 || b.y < 0.0 || b.x + b.w > (GW as f32) || b.y + b.h > (GH as f32) {
        return true;
    }
    for w in room.walls.iter() {
        if overlaps(*w, b) {
            return true;
        }
    }
    false
}

// Brightness to display value: x / (1 + x), then the power 3/4 as a cheap gamma.
fn tone(x: f32) -> f32 {
    let v = x * EXPOSURE;
    let u = v / (1.0 + v);
    let r = u.sqrt();
    r * r.sqrt()
}

fn text(fb: &mut Framebuffer, x: i32, y: i32, c: Color, s: &str) -> i32 {
    font::draw_text(fb, x, y, 1, c, s);
    x + font::text_width(s, 1)
}

fn main() {
    let mut host = Host::new(WIDTH, HEIGHT);
    let mut fb = Framebuffer::new(WIDTH, HEIGHT);
    let all = rooms();
    let mut room_idx = 0usize;
    let mut px = all[0].start.0;
    let mut py = all[0].start.1;
    let mut lamp = false;
    let mut prev_fire = false;
    let mut prev_restart = false;
    let mut time = 0.0f32;

    let n = GW * GH;
    let mut grid = Grid { emission: vec![0.0; n * 3], opacity: vec![0.0; n], kind: vec![0; n] };
    let mut fluence = vec![0.0f32; n * 3];
    let mut down = hrc::Solver::new(GH, GW); // lines running row to row
    // the same on the transposed grid (lines running column to column), solved on a second thread
    let mut across = Some(Across { solver: hrc::Solver::new(GW, GH), emission: vec![0.0f32; n * 3], opacity: vec![0.0f32; n], fluence: vec![0.0f32; n * 3] });

    loop {
        let input = match host.poll() {
            Some(i) => i,
            None => break,
        };
        let dt = input.dt;
        time += dt;
        if input.restart() && !prev_restart {
            room_idx = (room_idx + 1) % all.len();
            px = all[room_idx].start.0;
            py = all[room_idx].start.1;
        }
        prev_restart = input.restart();
        if input.fire() && !prev_fire {
            lamp = !lamp;
        }
        prev_fire = input.fire();
        let room = &all[room_idx];

        // move the box, one axis at a time so it slides along walls
        let mut dx = 0.0f32;
        let mut dy = 0.0f32;
        if input.left() {
            dx -= 1.0;
        }
        if input.right() {
            dx += 1.0;
        }
        if input.up() {
            dy -= 1.0;
        }
        if input.down() {
            dy += 1.0;
        }
        if dx != 0.0 && dy != 0.0 {
            dx *= 0.7071;
            dy *= 0.7071;
        }
        let nx = px + dx * SPEED * dt;
        if !blocked(room, rect(nx - BOX * 0.5, py - BOX * 0.5, BOX, BOX)) {
            px = nx;
        }
        let ny = py + dy * SPEED * dt;
        if !blocked(room, rect(px - BOX * 0.5, ny - BOX * 0.5, BOX, BOX)) {
            py = ny;
        }

        // the scene as cells
        for i in 0..n {
            grid.kind[i] = 0;
            grid.opacity[i] = 0.0;
        }
        for v in grid.emission.iter_mut() {
            *v = 0.0;
        }
        for f in room.fog.iter() {
            fill(&mut grid, *f, 4, 0.035, 0.0, 0.0, 0.0);
        }
        for w in room.walls.iter() {
            fill(&mut grid, *w, 1, 1.0, 0.0, 0.0, 0.0);
        }
        for l in room.lights.iter() {
            fill(&mut grid, light_rect(l, time), 2, 1.0, l.r, l.g, l.b);
        }
        let boxr = rect(px - BOX * 0.5, py - BOX * 0.5, BOX, BOX);
        if lamp {
            fill(&mut grid, boxr, 3, 1.0, 2.6, 2.2, 1.7);
        } else {
            fill(&mut grid, boxr, 3, 1.0, 0.0, 0.0, 0.0);
        }

        // light: both families of lines
        for v in fluence.iter_mut() {
            *v = 0.0;
        }
        let mut ac = match across.take() {
            Some(a) => a,
            None => break,
        };
        for v in ac.fluence.iter_mut() {
            *v = 0.0;
        }
        for y in 0..GH {
            for x in 0..GW {
                let a = y * GW + x;
                let b = x * GH + y;
                ac.opacity[b] = grid.opacity[a];
                ac.emission[b * 3] = grid.emission[a * 3];
                ac.emission[b * 3 + 1] = grid.emission[a * 3 + 1];
                ac.emission[b * 3 + 2] = grid.emission[a * 3 + 2];
            }
        }
        let worker = std::thread::spawn(move || {
            let mut a = ac;
            a.solver.solve(&a.emission, &a.opacity, &mut a.fluence);
            a
        });
        down.solve(&grid.emission, &grid.opacity, &mut fluence);
        let ac = match worker.join() {
            Ok(a) => a,
            Err(_) => break,
        };
        for y in 0..GH {
            for x in 0..GW {
                let a = y * GW + x;
                let b = x * GH + y;
                fluence[a * 3] += ac.fluence[b * 3];
                fluence[a * 3 + 1] += ac.fluence[b * 3 + 1];
                fluence[a * 3 + 2] += ac.fluence[b * 3 + 2];
            }
        }

        across = Some(ac);

        // draw: 2.5 screen pixels per cell, light interpolated between cells, solids drawn crisp on top
        fb.clear(Color::rgb(8, 9, 12));
        for sy in 0..320i32 {
            let gy = ((sy as f32) + 0.5) * 0.4 - 0.5;
            let y0 = (gy.floor() as i32).max(0).min(GH as i32 - 1) as usize;
            let y1 = (y0 + 1).min(GH - 1);
            let fy = (gy - (y0 as f32)).max(0.0).min(1.0);
            let cy = ((sy * 2) / 5) as usize;
            for sx in 0..640i32 {
                let gx = ((sx as f32) + 0.5) * 0.4 - 0.5;
                let x0 = (gx.floor() as i32).max(0).min(GW as i32 - 1) as usize;
                let x1 = (x0 + 1).min(GW - 1);
                let fx = (gx - (x0 as f32)).max(0.0).min(1.0);
                let cx = ((sx * 2) / 5) as usize;
                let cell = cy * GW + cx;
                let kind = grid.kind[cell];
                let mut rgb = [0.0f32; 3];
                if kind == 2 || (kind == 3 && lamp) {
                    // a light is drawn in its own colour at full brightness
                    let e = &grid.emission[cell * 3..cell * 3 + 3];
                    let m = e[0].max(e[1]).max(e[2]).max(0.001);
                    for c in 0..3 {
                        rgb[c] = (0.25 + 0.75 * e[c] / m).min(1.0);
                    }
                } else {
                    let i00 = (y0 * GW + x0) * 3;
                    let i01 = (y0 * GW + x1) * 3;
                    let i10 = (y1 * GW + x0) * 3;
                    let i11 = (y1 * GW + x1) * 3;
                    // a faint tiled floor so the light has something to fall on
                    let tile = if ((cx / 8) + (cy / 8)) % 2 == 0 { 1.0 } else { 0.93 };
                    for c in 0..3 {
                        let top = fluence[i00 + c] * (1.0 - fx) + fluence[i01 + c] * fx;
                        let bot = fluence[i10 + c] * (1.0 - fx) + fluence[i11 + c] * fx;
                        let f = top * (1.0 - fy) + bot * fy;
                        if kind == 1 {
                            rgb[c] = 0.10 + 0.5 * tone(fluence[cell * 3 + c]);
                        } else if kind == 3 {
                            rgb[c] = 0.22 + 0.6 * tone(fluence[cell * 3 + c]);
                        } else {
                            rgb[c] = tone(f) * tile;
                        }
                    }
                    if kind == 4 {
                        for c in 0..3 {
                            rgb[c] = rgb[c] * 0.9 + 0.05;
                        }
                    }
                }
                fb.set_pixel(sx, sy + TOP, Color::rgb(fang::color::clamp_u8(rgb[0] * 255.0), fang::color::clamp_u8(rgb[1] * 255.0), fang::color::clamp_u8(rgb[2] * 255.0)));
            }
        }

        let ink = Color::rgb(225, 228, 235);
        let dim = Color::rgb(140, 146, 158);
        let x = text(&mut fb, 8, 6, ink, "FANG RADIANCE");
        let x = text(&mut fb, x + 12, 6, dim, room.name);
        text(&mut fb, x + 12, 6, dim, if lamp { "LAMP ON" } else { "LAMP OFF" });
        text(&mut fb, 8, HEIGHT - 13, dim, "ARROWS MOVE  SPACE LAMP  ENTER NEXT ROOM   LIGHT: RECIPROCAL HRC BY ORION REED");
        host.present(&fb);
    }
}
