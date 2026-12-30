// snowmap - persistent toroidal 512x512 RGBA8 snow deformation map covering 48 m x 48 m (16 ru x 16 ru) around the camera.
// Each texel encodes:
//   R: carved trench depth (0..1)
//   G: pushed-up snow berm / ridge height on the sides of tracks (0..1)
//   B: tread / compacted snow roughness at rut bottom (0..1)
//   A: local drift bias (0..1, neutral 0.5)
// Works identically with u_trample's toroidal world wrap: uv = fract(w.xz * (1.0 / 16.0)).
// Adapted in part from dxu/wobble-fx (d5b1d66, MIT), modified: anatomical boot-sole SDF and ragged powder rims.

use fang::math::{cos, sin};
use fangvk::gpu::Gpu;
use survival::foe;
use worldgen::weather as rules;
use worldlib::fleet::{BIKE, CAR};
use worldlib::game::Game;

const SIDE: usize = 512;
const SIDE_I32: i32 = 512;
const HALF_I32: i32 = 256;
const CELL_GU: f64 = 1600.0 / 512.0; // 3.125 gu (9.375 cm) per texel
const BYTES: usize = SIDE * SIDE * 4;
const NEUTRAL_A: f32 = 0.5;
const NEUTRAL_A_U8: u8 = 128;

// Car wheel offsets in car-local game units (cardrive HALF_LENGTH ~68, HALF_WIDTH ~28).
const AXLE_FRONT: f64 = 46.0;
const AXLE_REAR: f64 = -46.0;
const TRACK_HALF: f64 = 25.0;

fn wrap_cell(c: i32) -> usize {
    let m = c % SIDE_I32;
    (if m < 0 { m + SIDE_I32 } else { m }) as usize
}

fn to_byte(v: f32) -> u8 {
    let c = if v < 0.0 { 0.0 } else if v > 1.0 { 1.0 } else { v };
    (c * 255.0 + 0.5) as u8
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).max(0.0).min(1.0);
    t * t * (3.0 - 2.0 * t)
}

// Smooth deterministic wave noise for ragged powder breakage along track/boot edges.
fn snow_wave(x: f64, y: f64) -> f64 {
    let a = (x * 1.13 + y * 0.71).sin();
    let b = (x * -0.57 + y * 1.39 + 1.7).sin();
    let c = (x * 0.89 - y * 0.94 + 3.1).cos();
    a * 0.48 + b * 0.32 + c * 0.20
}

// Anatomical boot-sole SDF in normalized boot coordinates (q_across, q_along) where ~1.0 = half-width/half-length.
// Mirrors left/right for true boot asymmetry with distinct toe box, narrow waist/arch, and heel capsule.
fn boot_sole_sdf(across: f64, along: f64, half_w: f64, half_l: f64, side: f64) -> f64 {
    // Scale into wobble-fx metre-space (~0.048 m toe radius at half_w=3.0 gu, ~0.12 m half length at half_l=5.8 gu)
    let sx = 0.068 / half_w.max(1.0);
    let sy = 0.140 / half_l.max(1.0);
    let qx = if side < 0.0 { -across * sx } else { across * sx };
    let qy = along * sy;
    let toe_dx = qx - 0.006 * (1.0 - qy * 6.0);
    let toe_dy = (qy - 0.062).abs() - 0.045;
    let toe_y = if toe_dy > 0.0 { toe_dy } else { 0.0 };
    let toe = (toe_dx * toe_dx + toe_y * toe_y).sqrt() - 0.048;
    let heel_dy = (qy + 0.098).abs() - 0.018;
    let heel_y = if heel_dy > 0.0 { heel_dy } else { 0.0 };
    let heel = (qx * qx + heel_y * heel_y).sqrt() - 0.036;
    let arch = (qx.abs() - 0.027).max((qy + 0.03).abs() - 0.06);
    let d_m = toe.min(heel).min(arch);
    // Return signed distance in game units (~1 m = 33.33 gu).
    d_m * 33.333
}

pub struct SnowMap {
    center: [i32; 2],
    ready: bool,
    active: bool,
    uploaded_clean: bool,
    dirty: bool,
    decay_slice: usize,
    f32_map: Vec<f32>,
    u8_map: Vec<u8>,
    tread_phase: f64,
    prev_car_wheels: Option<[[f64; 2]; 4]>,
    prev_car_center: Option<[f64; 2]>,
    prev_bike_wheels: Option<[[f64; 2]; 2]>,
    prev_player: Option<[f64; 3]>,
    player_dist: f64,
    player_foot: bool,
    player_side: f64,
    prev_npcs: Vec<(u32, [f64; 2], f64, bool)>,
    prev_foes: Vec<(u32, [f64; 2], f64, bool)>,
    prev_convoy: Vec<(u32, [f64; 2])>,
    prev_plane_wheels: Option<[[f64; 2]; 3]>,
    stamped_logs: Vec<(i32, i32, u8)>,
}

impl SnowMap {
    pub fn new() -> SnowMap {
        let mut f32_map = vec![0.0f32; BYTES];
        let mut u8_map = vec![0u8; BYTES];
        let mut i = 0;
        while i < BYTES {
            f32_map[i + 3] = NEUTRAL_A;
            u8_map[i + 3] = NEUTRAL_A_U8;
            i += 4;
        }
        SnowMap {
            center: [0; 2],
            ready: false,
            active: false,
            uploaded_clean: true,
            dirty: false,
            decay_slice: 0,
            f32_map: f32_map,
            u8_map: u8_map,
            tread_phase: 0.0,
            prev_car_wheels: None,
            prev_car_center: None,
            prev_bike_wheels: None,
            prev_player: None,
            player_dist: 0.0,
            player_foot: false,
            player_side: 1.0,
            prev_npcs: Vec::new(),
            prev_foes: Vec::new(),
            prev_convoy: Vec::new(),
            prev_plane_wheels: None,
            stamped_logs: Vec::new(),
        }
    }

    fn write_texel(&mut self, idx: usize, carved: f32, berm: f32, tread: f32, drift: f32) {
        self.f32_map[idx] = carved;
        self.f32_map[idx + 1] = berm;
        self.f32_map[idx + 2] = tread;
        self.f32_map[idx + 3] = drift;
        self.u8_map[idx] = to_byte(carved);
        self.u8_map[idx + 1] = to_byte(berm);
        self.u8_map[idx + 2] = to_byte(tread);
        self.u8_map[idx + 3] = to_byte(drift);
    }

    fn clear_all(&mut self) {
        let mut i = 0;
        while i < BYTES {
            self.write_texel(i, 0.0, 0.0, 0.0, NEUTRAL_A);
            i += 4;
        }
        self.active = false;
        self.dirty = true;
    }

    fn clear_col(&mut self, wx: i32) {
        let ix = wrap_cell(wx);
        for iy in 0..SIDE {
            let idx = (iy * SIDE + ix) * 4;
            self.write_texel(idx, 0.0, 0.0, 0.0, NEUTRAL_A);
        }
        self.dirty = true;
    }

    fn clear_row(&mut self, wy: i32) {
        let iy = wrap_cell(wy);
        let row = iy * SIDE;
        for ix in 0..SIDE {
            let idx = (row + ix) * 4;
            self.write_texel(idx, 0.0, 0.0, 0.0, NEUTRAL_A);
        }
        self.dirty = true;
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

    // Bilinear CPU read of (carved, berm) at world coordinate (wx, wy) for the 3D snow sheet.
    pub fn sample(&self, wx: f64, wy: f64) -> (f32, f32) {
        if !self.active || !self.ready {
            return (0.0, 0.0);
        }
        let gx = wx / CELL_GU - 0.5;
        let gy = wy / CELL_GU - 0.5;
        let x0 = gx.floor() as i32;
        let y0 = gy.floor() as i32;
        if (x0 - self.center[0]).abs() >= HALF_I32 - 1 || (y0 - self.center[1]).abs() >= HALF_I32 - 1 {
            return (0.0, 0.0);
        }
        let fx = (gx - x0 as f64) as f32;
        let fy = (gy - y0 as f64) as f32;
        let ix0 = wrap_cell(x0);
        let ix1 = wrap_cell(x0 + 1);
        let iy0 = wrap_cell(y0) * SIDE;
        let iy1 = wrap_cell(y0 + 1) * SIDE;
        let i00 = (iy0 + ix0) * 4;
        let i10 = (iy0 + ix1) * 4;
        let i01 = (iy1 + ix0) * 4;
        let i11 = (iy1 + ix1) * 4;
        let c0 = self.f32_map[i00] + (self.f32_map[i10] - self.f32_map[i00]) * fx;
        let c1 = self.f32_map[i01] + (self.f32_map[i11] - self.f32_map[i01]) * fx;
        let b0 = self.f32_map[i00 + 1] + (self.f32_map[i10 + 1] - self.f32_map[i00 + 1]) * fx;
        let b1 = self.f32_map[i01 + 1] + (self.f32_map[i11 + 1] - self.f32_map[i01 + 1]) * fx;
        (c0 + (c1 - c0) * fy, b0 + (b1 - b0) * fy)
    }

    fn in_window(&self, cx: i32, cy: i32) -> bool {
        cx > self.center[0] - HALF_I32 + 1
            && cx < self.center[0] + HALF_I32 - 1
            && cy > self.center[1] - HALF_I32 + 1
            && cy < self.center[1] + HALF_I32 - 1
    }

    // Stamps a smooth speed-independent capsule rut segment from p0 to p1 with beveled core, side berms, and lug tread ribs.
    fn stamp_rut_seg(&mut self, p0: [f64; 2], p1: [f64; 2], half_w: f64, depth: f32, berm_amp: f32, phase0: f64, tread_amp: f32) {
        let vx = p1[0] - p0[0];
        let vy = p1[1] - p0[1];
        let len2 = vx * vx + vy * vy;
        let seg_len = len2.sqrt();
        let outer = half_w * 2.25;
        let r_cells = (outer / CELL_GU).ceil() as i32;
        let min_x = p0[0].min(p1[0]);
        let max_x = p0[0].max(p1[0]);
        let min_y = p0[1].min(p1[1]);
        let max_y = p0[1].max(p1[1]);
        let cx0 = ((min_x / CELL_GU).floor() as i32 - r_cells).max(self.center[0] - HALF_I32 + 2);
        let cx1 = ((max_x / CELL_GU).floor() as i32 + r_cells).min(self.center[0] + HALF_I32 - 3);
        let cy0 = ((min_y / CELL_GU).floor() as i32 - r_cells).max(self.center[1] - HALF_I32 + 2);
        let cy1 = ((max_y / CELL_GU).floor() as i32 + r_cells).min(self.center[1] + HALF_I32 - 3);
        let inv_len2 = if len2 > 1.0e-6 { 1.0 / len2 } else { 0.0 };
        for cy in cy0..(cy1 + 1) {
            let py = (cy as f64 + 0.5) * CELL_GU;
            let iy = wrap_cell(cy) * SIDE;
            for cx in cx0..(cx1 + 1) {
                let px = (cx as f64 + 0.5) * CELL_GU;
                let t = if len2 > 1.0e-6 {
                    (((px - p0[0]) * vx + (py - p0[1]) * vy) * inv_len2).max(0.0).min(1.0)
                } else {
                    0.0
                };
                let dx = px - (p0[0] + vx * t);
                let dy = py - (p0[1] + vy * t);
                let d_raw = (dx * dx + dy * dy).sqrt();
                if d_raw >= outer {
                    continue;
                }
                // Low-frequency powder edge breakage (below Nyquist on the 3.125 gu grid).
                let rag = snow_wave(px * 0.075, py * 0.075);
                let d = d_raw + 0.22 * rag * smoothstep(0.45, 0.95, d_raw / half_w);
                let ix = wrap_cell(cx);
                let idx = (iy + ix) * 4;
                let mut carved = self.f32_map[idx];
                let mut berm = self.f32_map[idx + 1];
                let mut tread = self.f32_map[idx + 2];
                let drift = self.f32_map[idx + 3];
                if d < half_w {
                    let core = (1.0 - smoothstep(0.32, 1.0, d / half_w)) as f32;
                    let c_new = core * depth;
                    if c_new > carved {
                        carved = c_new;
                    }
                    let rib = (0.5 + 0.5 * sin((phase0 + seg_len * t) as f32 * 0.35)).max(0.0);
                    let t_new = core * tread_amp * (0.45 + 0.55 * rib);
                    if t_new > tread {
                        tread = t_new;
                    }
                    berm *= 1.0 - 0.85 * core;
                } else if berm_amp > 0.001 && d > half_w * 0.78 {
                    let u = (d - half_w * 1.32) / (half_w * 0.72);
                    let bell = (-u * u * 2.0).exp() as f32;
                    let clumps = (0.70 + 0.30 * (0.5 + 0.5 * snow_wave(px * 0.11, py * 0.11))) as f32;
                    let b_target = (bell * berm_amp * clumps * (1.0 - carved * 0.92)).min(1.0);
                    if b_target > berm {
                        berm = b_target;
                    }
                }
                self.write_texel(idx, carved, berm, tread, drift);
                self.active = true;
                self.dirty = true;
            }
        }
    }

    // Stamps a continuous tire or drag rut from p0 to p1, subdividing long moves into <= 50 gu capsule segments.
    fn stamp_rut(&mut self, p0: [f64; 2], p1: [f64; 2], half_w: f64, depth: f32, berm_amp: f32, tread_phase: f64, tread_amp: f32) {
        let dx = p1[0] - p0[0];
        let dy = p1[1] - p0[1];
        let dist = (dx * dx + dy * dy).sqrt();
        if dist > 450.0 {
            self.stamp_rut_seg(p1, p1, half_w, depth, berm_amp, tread_phase, tread_amp);
            return;
        }
        let max_seg = 50.0;
        let segs = ((dist / max_seg).ceil() as usize).max(1);
        let inv = 1.0 / segs as f64;
        for s in 0..segs {
            let u0 = s as f64 * inv;
            let u1 = (s + 1) as f64 * inv;
            self.stamp_rut_seg(
                [p0[0] + dx * u0, p0[1] + dy * u0],
                [p0[0] + dx * u1, p0[1] + dy * u1],
                half_w,
                depth,
                berm_amp,
                tread_phase + dist * u0,
                tread_amp,
            );
        }
    }

    // Oriented oval/capsule boot footprint with a raised displaced rim.
    fn stamp_boot(&mut self, wx: f64, wy: f64, yaw: f32, foot_side: f64, half_w: f64, half_l: f64, depth: f32, berm_amp: f32) {
        let c = cos(yaw) as f64;
        let s = sin(yaw) as f64;
        // Local offset: slightly left/right of character center
        let lat = foot_side * (half_w * 1.65 + 0.8);
        let fx = wx - s * lat;
        let fy = wy + c * lat;
        let outer = half_l + half_w * 2.0 + 3.0;
        let r_cells = (outer / CELL_GU).ceil() as i32;
        let gx = (fx / CELL_GU).floor() as i32;
        let gy = (fy / CELL_GU).floor() as i32;
        let cx0 = (gx - r_cells).max(self.center[0] - HALF_I32 + 2);
        let cx1 = (gx + r_cells).min(self.center[0] + HALF_I32 - 3);
        let cy0 = (gy - r_cells).max(self.center[1] - HALF_I32 + 2);
        let cy1 = (gy + r_cells).min(self.center[1] + HALF_I32 - 3);
        for cy in cy0..(cy1 + 1) {
            let py = (cy as f64 + 0.5) * CELL_GU;
            let dy = py - fy;
            let iy = wrap_cell(cy) * SIDE;
            for cx in cx0..(cx1 + 1) {
                let px = (cx as f64 + 0.5) * CELL_GU;
                let dx = px - fx;
                // Rotate into boot local coordinates (along = forward, across = lateral)
                let along = dx * c + dy * s;
                let across = -dx * s + dy * c;
                let base_edge = boot_sole_sdf(across, along, half_w, half_l, foot_side);
                let edge = base_edge + 0.24 * snow_wave(px * 0.12, py * 0.12) + 0.10 * snow_wave(px * 0.24, py * 0.24);
                if edge >= 5.2 {
                    continue;
                }
                let ix = wrap_cell(cx);
                let idx = (iy + ix) * 4;
                let mut carved = self.f32_map[idx];
                let mut berm = self.f32_map[idx + 1];
                let mut tread = self.f32_map[idx + 2];
                let drift = self.f32_map[idx + 3];
                if edge < 0.0 {
                    // Smooth anatomical sole depression with soft anti-aliased edge and lug tread ribs.
                    let core = smoothstep(0.0, -1.8, edge) as f32;
                    let lug = (0.5 + 0.5 * (along * 1.4 + 0.40 * across.abs()).sin()) as f32;
                    let c_new = core * depth * (0.90 + 0.10 * lug);
                    if c_new > carved {
                        carved = c_new;
                    }
                    let t_new = core * (0.45 + 0.45 * lug);
                    if t_new > tread {
                        tread = t_new;
                    }
                    berm *= 1.0 - 0.85 * core;
                } else {
                    // Soft powder ridge pushed outward, stronger ahead of the toe where the boot kicks out.
                    let ahead = smoothstep(0.0, 5.5, along);
                    let outward = edge / (1.0 + 0.85 * ahead);
                    let ragged = 0.50 + 0.50 * (0.5 + 0.5 * snow_wave(px * 0.14, py * 0.14));
                    let fall = smoothstep(5.2, 1.4, edge + 0.6 * snow_wave(px * 0.10, py * 0.10));
                    let hump = outward * (1.0 - outward).exp();
                    let b_target = ((hump * (1.0 + 0.85 * ahead) * ragged * fall) as f32 * berm_amp * (1.0 - carved * 0.90)).min(1.0);
                    if b_target > berm {
                        berm = b_target;
                    }
                }
                self.write_texel(idx, carved, berm, tread, drift);
                self.active = true;
                self.dirty = true;
            }
        }
    }

    // Radial snow crater with raised outer ring (landings, fallen logs, blast impacts).
    fn stamp_crater(&mut self, wx: f64, wy: f64, radius: f64, depth: f32, berm_amp: f32) {
        let outer = radius * 1.9;
        let r_cells = (outer / CELL_GU).ceil() as i32;
        let gx = (wx / CELL_GU).floor() as i32;
        let gy = (wy / CELL_GU).floor() as i32;
        let cx0 = (gx - r_cells).max(self.center[0] - HALF_I32 + 2);
        let cx1 = (gx + r_cells).min(self.center[0] + HALF_I32 - 3);
        let cy0 = (gy - r_cells).max(self.center[1] - HALF_I32 + 2);
        let cy1 = (gy + r_cells).min(self.center[1] + HALF_I32 - 3);
        for cy in cy0..(cy1 + 1) {
            let py = (cy as f64 + 0.5) * CELL_GU;
            let dy = py - wy;
            let iy = wrap_cell(cy) * SIDE;
            for cx in cx0..(cx1 + 1) {
                let px = (cx as f64 + 0.5) * CELL_GU;
                let dx = px - wx;
                let d = (dx * dx + dy * dy).sqrt();
                if d >= outer {
                    continue;
                }
                let ix = wrap_cell(cx);
                let idx = (iy + ix) * 4;
                let mut carved = self.f32_map[idx];
                let mut berm = self.f32_map[idx + 1];
                let mut tread = self.f32_map[idx + 2];
                let drift = self.f32_map[idx + 3];
                if d < radius {
                    let core = (1.0 - smoothstep(0.50, 1.0, d / radius)) as f32;
                    if core * depth > carved {
                        carved = core * depth;
                    }
                    if core * 0.5 > tread {
                        tread = core * 0.5;
                    }
                    berm *= 1.0 - 0.75 * core;
                } else {
                    let u = (d - radius * 1.32) / (radius * 0.42);
                    let bell = (-u * u * 2.2).exp() as f32;
                    let b_new = berm + bell * berm_amp * (1.0 - carved * 0.9);
                    berm = if b_new > 1.0 { 1.0 } else { b_new };
                }
                self.write_texel(idx, carved, berm, tread, drift);
                self.active = true;
                self.dirty = true;
            }
        }
    }

    pub fn update(&mut self, gpu: &mut Gpu, game: &Game, dt: f32) {
        let (cover, snow_rate, blizzard) = match &game.skies {
            Some(s) => (
                s.cover as f32,
                s.snow as f32,
                rules::blizzard_amount(s.snow, s.wind.strength) as f32,
            ),
            None => (0.0, 0.0, 0.0),
        };
        if cover <= 0.005 {
            if self.active || !self.uploaded_clean {
                self.clear_all();
                gpu.look_snow(&self.u8_map);
                self.uploaded_clean = true;
                self.dirty = false;
            }
            self.prev_car_wheels = None;
            self.prev_car_center = None;
            self.prev_bike_wheels = None;
            self.prev_player = None;
            self.prev_plane_wheels = None;
            self.stamped_logs.clear();
            return;
        }
        self.uploaded_clean = false;

        let wx = game.ox + (game.cam_pos.x as f64) * 100.0;
        let wy = game.oy + (game.cam_pos.z as f64) * 100.0;
        self.shift_window((wx / CELL_GU).floor() as i32, (wy / CELL_GU).floor() as i32);

        let depth_scale = (0.55 + 0.45 * cover).min(1.0);
        let step_dt = dt.max(0.0).min(0.1);

        // 1. Driven car: all 4 wheels + underbody scrape in deep snow.
        let driven = game.cars.as_ref().and_then(|c| c.driven);
        if let Some(d) = driven {
            let s = &d.state;
            if !game.world.indoors(s.x, s.y, d.z + 15.0) {
                let a = s.angle as f32;
                let fx = cos(a) as f64;
                let fy = sin(a) as f64;
                let lx = -fy;
                let ly = fx;
                let cur = [
                    [s.x + fx * AXLE_FRONT + lx * TRACK_HALF, s.y + fy * AXLE_FRONT + ly * TRACK_HALF],
                    [s.x + fx * AXLE_FRONT - lx * TRACK_HALF, s.y + fy * AXLE_FRONT - ly * TRACK_HALF],
                    [s.x + fx * AXLE_REAR + lx * TRACK_HALF, s.y + fy * AXLE_REAR + ly * TRACK_HALF],
                    [s.x + fx * AXLE_REAR - lx * TRACK_HALF, s.y + fy * AXLE_REAR - ly * TRACK_HALF],
                ];
                let prev = self.prev_car_wheels.unwrap_or(cur);
                let move_dist = ((cur[0][0] - prev[0][0]) * (cur[0][0] - prev[0][0]) + (cur[0][1] - prev[0][1]) * (cur[0][1] - prev[0][1])).sqrt();
                if move_dist > 0.4 {
                    for w in 0..4 {
                        self.stamp_rut(prev[w], cur[w], 6.8, 0.96 * depth_scale, 0.72 * depth_scale, self.tread_phase, 0.85);
                    }
                    if cover > 0.65 {
                        let prev_c = self.prev_car_center.unwrap_or([s.x, s.y]);
                        let belly = 0.28 * ((cover - 0.5) * 2.0).min(1.0);
                        self.stamp_rut(prev_c, [s.x, s.y], 16.0, belly, 0.0, 0.0, 0.25);
                    }
                    self.tread_phase += move_dist;
                }
                self.prev_car_wheels = Some(cur);
                self.prev_car_center = Some([s.x, s.y]);
            } else {
                self.prev_car_wheels = None;
                self.prev_car_center = None;
            }
            self.prev_bike_wheels = None;
            self.prev_player = None;
        } else if let Some(b) = game.bikes.as_ref().and_then(|bk| bk.shown()) {
            // 2. Ridden bicycle: narrow front and rear wheel ruts.
            self.prev_car_wheels = None;
            self.prev_car_center = None;
            self.prev_player = None;
            if !game.world.indoors(b.x, b.y, b.z + 15.0) {
                let a = b.angle as f32;
                let fx = cos(a) as f64;
                let fy = sin(a) as f64;
                let cur = [
                    [b.x + fx * 18.0, b.y + fy * 18.0],
                    [b.x - fx * 18.0, b.y - fy * 18.0],
                ];
                let prev = self.prev_bike_wheels.unwrap_or(cur);
                self.stamp_rut(prev[0], cur[0], 3.8, 0.82 * depth_scale, 0.45 * depth_scale, self.tread_phase, 0.55);
                self.stamp_rut(prev[1], cur[1], 3.8, 0.82 * depth_scale, 0.45 * depth_scale, self.tread_phase, 0.55);
                let md = (cur[0][0] - prev[0][0]).abs() + (cur[0][1] - prev[0][1]).abs();
                self.tread_phase += md;
                self.prev_bike_wheels = Some(cur);
            } else {
                self.prev_bike_wheels = None;
            }
        } else {
            // 3. Player on foot: alternating oriented boot prints, landing craters, crouch drag.
            self.prev_car_wheels = None;
            self.prev_car_center = None;
            self.prev_bike_wheels = None;
            let ch = &game.ch;
            let ground = game.world.footing(ch.x, ch.y);
            let water = game.world.water(ch.x, ch.y);
            let outdoors = !game.world.indoors(ch.x, ch.y, ch.z + 10.0) && water <= ground - 0.5;
            if outdoors && (ch.z - ground).abs() < 45.0 {
                let cur = [ch.x, ch.y, ch.z];
                let mut stamp_now = false;
                if let Some(prev) = self.prev_player {
                    let dx = cur[0] - prev[0];
                    let dy = cur[1] - prev[1];
                    let step_d = (dx * dx + dy * dy).sqrt();
                    if prev[2] - cur[2] > 18.0 {
                        // Landing impact: both boots deep + small crater.
                        self.stamp_crater(cur[0], cur[1], 14.0, 0.90 * depth_scale, 0.62 * depth_scale);
                        self.stamp_boot(cur[0], cur[1], ch.yaw, -1.0, 3.4, 6.2, 0.98 * depth_scale, 0.68 * depth_scale);
                        self.stamp_boot(cur[0], cur[1], ch.yaw, 1.0, 3.4, 6.2, 0.98 * depth_scale, 0.68 * depth_scale);
                    } else if step_d < 150.0 {
                        self.player_dist += step_d;
                        let foot = ch.stride().map(|p| {
                            let q = p - 0.02;
                            q - q.floor() < 0.5
                        });
                        if let Some(f) = foot {
                            if f != self.player_foot && ch.speed > 5.0 {
                                self.player_foot = f;
                                self.player_side = if f { -1.0 } else { 1.0 };
                                stamp_now = true;
                                self.player_dist = 0.0;
                            }
                        }
                        if !stamp_now && self.player_dist >= 22.0 {
                            self.player_side = -self.player_side;
                            stamp_now = true;
                            self.player_dist = 0.0;
                        }
                        // Crouch / prone furrow drag
                        if (ch.crouch > 0.5 || ch.prone > 0.3) && step_d > 0.5 {
                            self.stamp_rut([prev[0], prev[1]], [cur[0], cur[1]], if ch.prone > 0.3 { 10.0 } else { 5.2 }, 0.42 * depth_scale, 0.25 * depth_scale, 0.0, 0.30);
                        }
                    }
                } else {
                    stamp_now = true;
                }
                if stamp_now {
                    self.stamp_boot(cur[0], cur[1], ch.yaw, self.player_side, 3.4, 6.2, 0.92 * depth_scale, 0.62 * depth_scale);
                }
                self.prev_player = Some(cur);
            } else {
                self.prev_player = None;
            }
        }

        // 4. Grounded NPCs within 24 m of camera.
        let mut next_npcs: Vec<(u32, [f64; 2], f64, bool)> = Vec::new();
        if let Some(s) = game.survival.as_ref() {
            for n in s.npcs.list.iter() {
                if n.dead {
                    continue;
                }
                let p = n.feet.place();
                if (p[0] - wx).abs() > 800.0 || (p[1] - wy).abs() > 800.0 {
                    continue;
                }
                if game.world.indoors(p[0], p[1], p[2] + 10.0) {
                    continue;
                }
                let cur = [p[0], p[1]];
                let mut accum = 0.0;
                let mut side = true;
                let mut yaw = 0.0f32;
                let mut found = false;
                for item in self.prev_npcs.iter() {
                    if item.0 == n.id {
                        let dx = cur[0] - item.1[0];
                        let dy = cur[1] - item.1[1];
                        let dist = (dx * dx + dy * dy).sqrt();
                        if dist > 0.3 && dist < 120.0 {
                            accum = item.2 + dist;
                            yaw = dy.atan2(dx) as f32;
                        } else {
                            accum = item.2;
                        }
                        side = item.3;
                        found = true;
                        break;
                    }
                }
                if found && accum >= 22.0 {
                    side = !side;
                    accum = 0.0;
                    self.stamp_boot(cur[0], cur[1], yaw, if side { -1.0 } else { 1.0 }, 3.2, 5.8, 0.85 * depth_scale, 0.52 * depth_scale);
                }
                next_npcs.push((n.id, cur, accum, side));
            }
            // 5. Grounded Zombies within 24 m of camera.
            let mut next_foes: Vec<(u32, [f64; 2], f64, bool)> = Vec::new();
            for z in s.foes.list.iter() {
                if !z.alive() || (z.x - wx).abs() > 800.0 || (z.y - wy).abs() > 800.0 {
                    continue;
                }
                if game.world.indoors(z.x, z.y, z.z + 10.0) {
                    continue;
                }
                let cur = [z.x, z.y];
                let mut accum = 0.0;
                let mut side = true;
                let mut moved = false;
                for item in self.prev_foes.iter() {
                    if item.0 == z.id {
                        let dx = cur[0] - item.1[0];
                        let dy = cur[1] - item.1[1];
                        let dist = (dx * dx + dy * dy).sqrt();
                        if dist > 0.3 && dist < 120.0 {
                            accum = item.2 + dist;
                            moved = true;
                        } else {
                            accum = item.2;
                        }
                        side = item.3;
                        break;
                    }
                }
                let brute = z.kind == foe::BRUTE;
                let stride_len = if brute { 26.0 } else { 20.0 };
                if moved && accum >= stride_len {
                    side = !side;
                    accum = 0.0;
                    let w = if brute { 4.5 } else { 3.2 };
                    let l = if brute { 7.6 } else { 5.6 };
                    let d = if brute { 0.98 } else { 0.80 };
                    self.stamp_boot(cur[0], cur[1], z.yaw, if side { -1.0 } else { 1.0 }, w, l, d * depth_scale, 0.52 * depth_scale);
                }
                next_foes.push((z.id, cur, accum, side));
            }
            self.prev_foes = next_foes;
        } else {
            self.prev_foes.clear();
        }
        self.prev_npcs = next_npcs;

        // 6. Rolling convoy / scene vehicles.
        let mut next_convoy: Vec<(u32, [f64; 2])> = Vec::new();
        if let Some(c) = game.convoy() {
            for r in c.rolling.iter() {
                if r.kind != CAR && r.kind != BIKE {
                    continue;
                }
                if (r.x - wx).abs() > 800.0 || (r.y - wy).abs() > 800.0 {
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
                    let lx = -fy * TRACK_HALF;
                    let ly = fx * TRACK_HALF;
                    for (ax, lat) in [(AXLE_FRONT, 1.0), (AXLE_FRONT, -1.0), (AXLE_REAR, 1.0), (AXLE_REAR, -1.0)] {
                        self.stamp_rut(
                            [prev[0] + fx * ax + lx * lat, prev[1] + fy * ax + ly * lat],
                            [cur[0] + fx * ax + lx * lat, cur[1] + fy * ax + ly * lat],
                            6.8,
                            0.94 * depth_scale,
                            0.68 * depth_scale,
                            self.tread_phase,
                            0.80,
                        );
                    }
                } else {
                    self.stamp_rut(prev, cur, 3.8, 0.80 * depth_scale, 0.42 * depth_scale, self.tread_phase, 0.5);
                }
                next_convoy.push((r.id, cur));
            }
        }
        self.prev_convoy = next_convoy;

        // 7. Landed / taxiing aircraft wheel tracks.
        if let Some(f) = &game.flight {
            let p = &f.plane;
            if f.placed && !p.crashed() && (p.wheel_load[0] + p.wheel_load[1] + p.wheel_load[2] > 100.0) {
                let q = f.pos_game();
                if (q.0 - wx).abs() < 900.0 && (q.1 - wy).abs() < 900.0 {
                    let fwd = p.att.rotate(fang::math::Vec3::new(0.0, 0.0, -1.0));
                    let right = p.att.rotate(fang::math::Vec3::new(1.0, 0.0, 0.0));
                    let cur = [
                        [q.0 + right.x as f64 * 48.0 + fwd.x as f64 * 18.0, q.1 + right.z as f64 * 48.0 + fwd.z as f64 * 18.0],
                        [q.0 - right.x as f64 * 48.0 + fwd.x as f64 * 18.0, q.1 - right.z as f64 * 48.0 + fwd.z as f64 * 18.0],
                        [q.0 - fwd.x as f64 * 120.0, q.1 - fwd.z as f64 * 120.0],
                    ];
                    let prev = self.prev_plane_wheels.unwrap_or(cur);
                    for k in 0..3 {
                        self.stamp_rut(prev[k], cur[k], if k < 2 { 8.0 } else { 5.0 }, 0.96 * depth_scale, 0.72 * depth_scale, self.tread_phase, 0.65);
                    }
                    self.prev_plane_wheels = Some(cur);
                } else {
                    self.prev_plane_wheels = None;
                }
            } else {
                self.prev_plane_wheels = None;
            }
        }

        // 8. Newly resting felled logs near the camera leave furrows in the snow.
        if game.world.logs.any() {
            for l in game.world.logs.list.iter() {
                if !l.lies() || l.post != 0 {
                    continue;
                }
                if (l.x - wx).abs() > 800.0 || (l.y - wy).abs() > 800.0 {
                    continue;
                }
                let key = (l.x.floor() as i32, l.y.floor() as i32, l.part);
                if self.stamped_logs.contains(&key) {
                    continue;
                }
                if self.in_window((l.x / CELL_GU).floor() as i32, (l.y / CELL_GU).floor() as i32) {
                    let p0 = l.point(l.low());
                    let p1 = l.point(l.top());
                    self.stamp_rut([p0[0], p0[1]], [p1[0], p1[1]], (l.r * 1.4).max(8.0), 0.90 * depth_scale, 0.65 * depth_scale, 0.0, 0.45);
                    self.stamped_logs.push(key);
                    if self.stamped_logs.len() > 64 {
                        self.stamped_logs.remove(0);
                    }
                }
            }
        }

        // 9. Round-robin 4-slice snow refill/settling (128 rows/frame -> < 0.15 ms/frame).
        if self.active && step_dt > 0.0 {
            let rate = if snow_rate > 0.01 {
                (0.014 * snow_rate + 0.040 * blizzard) * step_dt * 4.0
            } else {
                0.0018 * step_dt * 4.0
            };
            let berm_rate = rate * 1.3;
            let row0 = self.decay_slice * (SIDE / 4);
            let row1 = row0 + (SIDE / 4);
            self.decay_slice = (self.decay_slice + 1) & 3;
            let mut slice_changed = false;
            for iy in row0..row1 {
                let row = iy * SIDE;
                for ix in 0..SIDE {
                    let idx = (row + ix) * 4;
                    let mut carved = self.f32_map[idx];
                    let mut berm = self.f32_map[idx + 1];
                    let mut tread = self.f32_map[idx + 2];
                    if carved > 0.0 || berm > 0.0 || tread > 0.0 {
                        carved = (carved - rate).max(0.0);
                        berm = (berm - berm_rate).max(0.0);
                        tread = (tread - rate * 1.1).max(0.0);
                        self.write_texel(idx, carved, berm, tread, self.f32_map[idx + 3]);
                        slice_changed = true;
                    }
                }
            }
            if slice_changed {
                self.dirty = true;
            }
        }

        if self.dirty {
            gpu.look_snow(&self.u8_map);
            self.dirty = false;
        }
    }
}
