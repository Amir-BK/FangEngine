// trample - persistent toroidal 128x128 RGBA8 grass trample map covering 48 m x 48 m (16 renderer units) around the player/camera.
// Each texel encodes (bend_x * 0.5 + 0.5, bend_z * 0.5 + 0.5, crush, 255). Feet and car tires press blades along the travel direction;
// flattened trails stay matted down and rise back naturally over ~35-40 seconds.

use fang::math::{cos, sin};
use fangvk::gpu::Gpu;
use worldlib::fleet::{BIKE, CAR};
use worldlib::game::Game;

const SIDE: usize = 128;
const SIDE_I32: i32 = 128;
const HALF_I32: i32 = 64;
const CELL_GU: f64 = 12.5; // 1600.0 game units (16 ru = 48 m) / 128 texels = 0.375 m per texel
const BYTES: usize = SIDE * SIDE * 4;

fn wrap_cell(c: i32) -> usize {
    let m = c % SIDE_I32;
    (if m < 0 { m + SIDE_I32 } else { m }) as usize
}

fn to_byte(v: f32) -> u8 {
    let c = if v < 0.0 { 0.0 } else if v > 1.0 { 1.0 } else { v };
    (c * 255.0 + 0.5) as u8
}

pub struct Trample {
    center: [i32; 2],
    ready: bool,
    active: bool,
    f32_map: Vec<f32>,
    u8_map: Vec<u8>,
    prev_player: Option<[f64; 2]>,
    prev_wheels: Option<[[f64; 2]; 2]>,
    prev_npcs: Vec<(u32, [f64; 2])>,
    prev_convoy: Vec<(u32, [f64; 2])>,
}

impl Trample {
    pub fn new() -> Trample {
        let mut u8_map = vec![0u8; BYTES];
        let mut i = 0;
        while i < BYTES {
            u8_map[i] = 128;
            u8_map[i + 1] = 128;
            u8_map[i + 2] = 0;
            u8_map[i + 3] = 255;
            i += 4;
        }
        Trample {
            center: [0; 2],
            ready: false,
            active: false,
            f32_map: vec![0.0f32; BYTES],
            u8_map: u8_map,
            prev_player: None,
            prev_wheels: None,
            prev_npcs: Vec::new(),
            prev_convoy: Vec::new(),
        }
    }

    fn clear_all(&mut self) {
        for i in 0..BYTES {
            self.f32_map[i] = 0.0;
        }
        self.active = false;
    }

    fn clear_col(&mut self, wx: i32) {
        let ix = wrap_cell(wx);
        for iy in 0..SIDE {
            let idx = (iy * SIDE + ix) * 4;
            self.f32_map[idx] = 0.0;
            self.f32_map[idx + 1] = 0.0;
            self.f32_map[idx + 2] = 0.0;
            self.f32_map[idx + 3] = 0.0;
        }
    }

    fn clear_row(&mut self, wy: i32) {
        let iy = wrap_cell(wy);
        let row = iy * SIDE;
        for ix in 0..SIDE {
            let idx = (row + ix) * 4;
            self.f32_map[idx] = 0.0;
            self.f32_map[idx + 1] = 0.0;
            self.f32_map[idx + 2] = 0.0;
            self.f32_map[idx + 3] = 0.0;
        }
    }

    fn shift_window(&mut self, nx: i32, ny: i32) {
        if !self.ready {
            self.center = [nx, ny];
            self.ready = true;
            return;
        }
        let dx = nx - self.center[0];
        let dy = ny - self.center[1];
        if dx == 0 && dy == 0 {
            return;
        }
        if dx.abs() >= SIDE_I32 || dy.abs() >= SIDE_I32 {
            self.clear_all();
            self.center = [nx, ny];
            return;
        }
        if dx > 0 {
            for k in 0..dx {
                self.clear_col(self.center[0] + HALF_I32 + k);
            }
        } else if dx < 0 {
            for k in 0..(-dx) {
                self.clear_col(self.center[0] - HALF_I32 - 1 - k);
            }
        }
        if dy > 0 {
            for k in 0..dy {
                self.clear_row(self.center[1] + HALF_I32 + k);
            }
        } else if dy < 0 {
            for k in 0..(-dy) {
                self.clear_row(self.center[1] - HALF_I32 - 1 - k);
            }
        }
        self.center = [nx, ny];
    }

    fn stamp_point(&mut self, wx: f64, wy: f64, radius: f64, crush_max: f32, travel_w: f64, dir_x: f64, dir_y: f64, has_dir: bool) {
        let gx = wx / CELL_GU;
        let gy = wy / CELL_GU;
        let r_cells = (radius / CELL_GU).ceil() as i32;
        let cx0 = (gx.floor() as i32 - r_cells).max(self.center[0] - HALF_I32 + 1);
        let cx1 = (gx.floor() as i32 + r_cells).min(self.center[0] + HALF_I32 - 2);
        let cy0 = (gy.floor() as i32 - r_cells).max(self.center[1] - HALF_I32 + 1);
        let cy1 = (gy.floor() as i32 + r_cells).min(self.center[1] + HALF_I32 - 2);
        let radial_w = 1.0 - travel_w;
        for cy in cy0..(cy1 + 1) {
            let py = ((cy as f64) + 0.5) * CELL_GU;
            let dy = py - wy;
            let iy = wrap_cell(cy);
            for cx in cx0..(cx1 + 1) {
                let px = ((cx as f64) + 0.5) * CELL_GU;
                let dx = px - wx;
                let d = (dx * dx + dy * dy).sqrt();
                if d >= radius {
                    continue;
                }
                let inv_d = if d > 0.01 { 1.0 / d } else { 0.0 };
                let rx = dx * inv_d;
                let ry = dy * inv_d;
                let mut bx_f = if has_dir { travel_w * dir_x + radial_w * rx } else { rx };
                let mut by_f = if has_dir { travel_w * dir_y + radial_w * ry } else { ry };
                let blen = (bx_f * bx_f + by_f * by_f).sqrt();
                if blen > 0.001 {
                    bx_f /= blen;
                    by_f /= blen;
                } else {
                    bx_f = rx;
                    by_f = ry;
                }
                let w = ((1.0 - d / radius).powf(1.15)) as f32;
                let ix = wrap_cell(cx);
                let idx = (iy * SIDE + ix) * 4;
                let old_c = self.f32_map[idx + 2];
                let new_c = if w * crush_max > old_c { w * crush_max } else { old_c };
                let blend = (w * 1.15).min(1.0);
                let mut nx = self.f32_map[idx] * (1.0 - blend) + (bx_f as f32) * blend;
                let mut ny = self.f32_map[idx + 1] * (1.0 - blend) + (by_f as f32) * blend;
                let nlen = (nx * nx + ny * ny).sqrt();
                if nlen > 1.0 {
                    nx /= nlen;
                    ny /= nlen;
                }
                self.f32_map[idx] = nx;
                self.f32_map[idx + 1] = ny;
                self.f32_map[idx + 2] = new_c;
                self.active = true;
            }
        }
    }

    fn stamp_segment(&mut self, p0: [f64; 2], p1: [f64; 2], radius: f64, crush_max: f32, travel_w: f64) {
        let dx = p1[0] - p0[0];
        let dy = p1[1] - p0[1];
        let dist = (dx * dx + dy * dy).sqrt();
        if dist > 600.0 {
            self.stamp_point(p1[0], p1[1], radius, crush_max, travel_w, 0.0, 0.0, false);
            return;
        }
        let has_dir = dist > 0.2;
        let dir_x = if has_dir { dx / dist } else { 0.0 };
        let dir_y = if has_dir { dy / dist } else { 0.0 };
        let steps = ((dist / 8.0).ceil() as usize).max(1).min(32);
        let inv = 1.0 / (steps as f64);
        for s in 1..(steps + 1) {
            let u = (s as f64) * inv;
            self.stamp_point(p0[0] + dx * u, p0[1] + dy * u, radius, crush_max, travel_w, dir_x, dir_y, has_dir);
        }
    }

    pub fn update(&mut self, gpu: &mut Gpu, game: &Game, dt: f32) {
        let wx = game.ox + (game.cam_pos.x as f64) * 100.0;
        let wy = game.oy + (game.cam_pos.z as f64) * 100.0;
        self.shift_window((wx / CELL_GU).floor() as i32, (wy / CELL_GU).floor() as i32);

        let driven = game.cars.as_ref().and_then(|c| c.driven);
        if let Some(d) = driven {
            let a = d.state.angle as f32;
            let fx = cos(a) as f64;
            let fy = sin(a) as f64;
            let lx = -fy * 28.0;
            let ly = fx * 28.0;
            let cur = [
                [d.state.x + lx, d.state.y + ly],
                [d.state.x - lx, d.state.y - ly],
            ];
            let prev = self.prev_wheels.unwrap_or(cur);
            self.stamp_segment(prev[0], cur[0], 28.0, 1.0, 0.65);
            self.stamp_segment(prev[1], cur[1], 28.0, 1.0, 0.65);
            self.stamp_point(d.state.x, d.state.y, 32.0, 0.68, 0.60, fx, fy, true);
            self.prev_wheels = Some(cur);
            self.prev_player = None;
        } else {
            self.prev_wheels = None;
            let ground = game.world.surface(game.ch.x, game.ch.y);
            if (game.ch.z - ground).abs() < 45.0 {
                let cur = [game.ch.x, game.ch.y];
                let prev = self.prev_player.unwrap_or(cur);
                self.stamp_segment(prev, cur, 38.0, 0.98, 0.62);
                self.prev_player = Some(cur);
            } else {
                self.prev_player = None;
            }
        }

        // stamp nearby grounded NPCs so companions, crowds and scene actors leave persistent paths
        let mut next_npcs: Vec<(u32, [f64; 2])> = Vec::new();
        if let Some(s) = game.survival.as_ref() {
            for n in s.npcs.list.iter() {
                if n.dead {
                    continue;
                }
                let p = n.feet.place();
                if (p[0] - wx).abs() > 2200.0 || (p[1] - wy).abs() > 2200.0 {
                    continue;
                }
                let ground = game.world.surface(p[0], p[1]);
                if (p[2] - ground).abs() >= 45.0 {
                    continue;
                }
                let cur = [p[0], p[1]];
                let mut prev = cur;
                for item in self.prev_npcs.iter() {
                    if item.0 == n.id {
                        prev = item.1;
                        break;
                    }
                }
                self.stamp_segment(prev, cur, 30.0, 0.90, 0.58);
                next_npcs.push((n.id, cur));
            }
        }
        self.prev_npcs = next_npcs;

        // stamp nearby rolling convoy / scene vehicles (dual tire ruts for cars, narrow trail for bikes)
        let mut next_convoy: Vec<(u32, [f64; 2])> = Vec::new();
        if let Some(c) = game.convoy() {
            for r in c.rolling.iter() {
                if r.kind != CAR && r.kind != BIKE {
                    continue;
                }
                if (r.x - wx).abs() > 2200.0 || (r.y - wy).abs() > 2200.0 {
                    continue;
                }
                let cur = [r.x, r.y];
                let mut prev = cur;
                for item in self.prev_convoy.iter() {
                    if item.0 == r.id {
                        prev = item.1;
                        break;
                    }
                }
                if r.kind == CAR {
                    let a = r.angle as f32;
                    let fx = cos(a) as f64;
                    let fy = sin(a) as f64;
                    let lx = -fy * 28.0;
                    let ly = fx * 28.0;
                    self.stamp_segment([prev[0] + lx, prev[1] + ly], [cur[0] + lx, cur[1] + ly], 28.0, 1.0, 0.65);
                    self.stamp_segment([prev[0] - lx, prev[1] - ly], [cur[0] - lx, cur[1] - ly], 28.0, 1.0, 0.65);
                    self.stamp_point(cur[0], cur[1], 32.0, 0.68, 0.60, fx, fy, true);
                } else {
                    self.stamp_segment(prev, cur, 18.0, 0.85, 0.60);
                }
                next_convoy.push((r.id, cur));
            }
        }
        self.prev_convoy = next_convoy;

        if !self.active {
            return;
        }
        let step_dt = dt.max(0.0).min(0.1);
        let mut any = false;
        let mut i = 0;
        while i < BYTES {
            let mut bx = self.f32_map[i];
            let mut by = self.f32_map[i + 1];
            let mut c = self.f32_map[i + 2];
            if c > 0.0 {
                c = (c - step_dt * (0.016 + 0.008 * c)).max(0.0);
                if c < 0.003 {
                    let keep = (1.0 - step_dt * 2.0).max(0.0);
                    bx *= keep;
                    by *= keep;
                    if c <= 0.0 {
                        bx = 0.0;
                        by = 0.0;
                    }
                }
                self.f32_map[i] = bx;
                self.f32_map[i + 1] = by;
                self.f32_map[i + 2] = c;
                if c > 0.0 {
                    any = true;
                }
            }
            self.u8_map[i] = to_byte(bx * 0.5 + 0.5);
            self.u8_map[i + 1] = to_byte(by * 0.5 + 0.5);
            self.u8_map[i + 2] = to_byte(c);
            self.u8_map[i + 3] = 255;
            i += 4;
        }
        self.active = any;
        gpu.look_trample(&self.u8_map);
    }
}
