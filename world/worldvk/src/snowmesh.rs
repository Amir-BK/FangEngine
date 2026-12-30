// snowmesh - camera-centered toroidal 3D snowdrifts (48x48 cells, 42 cm spacing, ~20 m x 20 m).
// Raises organic world-anchored 3D snowdrift mounds on soft ground, depressed smoothly where tracks pass through.
// Fine tire ruts and pushed-up side berms are rendered at full pixel resolution by bicubic POM + analytical gradients
// in weather_scene.glsl so there are no coarse 42 cm sawtooth triangles along tracks.
// Pure triangle-list dynamic draw: works identically on Vulkan and WebGPU without hardware tessellation.
// Adapted in part from dxu/wobble-fx (d5b1d66, MIT), modified: asymmetric wind-leaned snowdrifts.

use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use fangvk::gpu::Gpu;
use fangvk::mesh::Vertex;
use worldgen::weather as rules;
use worldlib::game::Game;

use crate::snowmap::SnowMap;

const SNOWPACK_MAT: i8 = 92; // MAT_INDOOR + MAT_VERGE: never occurs indoors (look.frag / weather_scene.glsl)
const GRID: usize = 48;
const VERTS_SIDE: usize = GRID + 1;
const TOTAL: usize = VERTS_SIDE * VERTS_SIDE;
const STEP_GU: f64 = 14.0; // 42 cm = 0.14 renderer units
const STEP_RU: f32 = 0.14;
const HALF_I32: i32 = (GRID / 2) as i32;

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).max(0.0).min(1.0);
    t * t * (3.0 - 2.0 * t)
}

// Asymmetric wind-leaned macro drift noise: gentle windward ramp and steeper leeward slip-face.
fn drift_noise(wx: f64, wy: f64, wind_x: f32, wind_y: f32) -> f32 {
    let x = (wx * 0.0022) as f32;
    let y = (wy * 0.0022) as f32;
    let u = x * wind_x + y * wind_y;
    let v = -x * wind_y + y * wind_x;
    let base = (sin(u * 1.3 + v * 0.9) * 0.55 + sin(u * -0.7 + v * 2.1 + 1.4) * 0.45) * 0.5 + 0.5;
    let ul = u - 0.55 * (base - 0.5);
    let a = sin(ul * 1.7 + v * 0.9) * 0.5 + 0.5;
    let b = sin(ul * -0.8 + v * 2.3 + 1.4) * 0.5 + 0.5;
    let c = sin(ul * 3.1 + v * 2.7 + 0.6) * 0.5 + 0.5;
    a * 0.50 + b * 0.35 + c * 0.15
}

#[derive(Clone, Copy)]
struct Sample {
    gz: f32,        // ground footing height (game units)
    is_road: bool,
    sheltered: bool,
    underwater: bool,
}

pub struct SnowMesh {
    origin: [i32; 2], // snapped grid center cell
    ready: bool,
    edits_seen: u32,
    tag: u32,
    cache: Vec<Sample>,
    heights: Vec<f32>,  // renderer-unit Y for each grid vertex
    lifts: Vec<f32>,    // positive 3D lift above ground (0 = hidden below terrain)
    pile_n: Vec<f32>,   // normalized pile thickness (0..1)
    normals: Vec<Vec3>,
    verts: Vec<Vertex>,
}

impl SnowMesh {
    pub fn new() -> SnowMesh {
        SnowMesh {
            origin: [0; 2],
            ready: false,
            edits_seen: 0,
            tag: 0,
            cache: vec![Sample { gz: 0.0, is_road: false, sheltered: true, underwater: false }; TOTAL],
            heights: vec![0.0; TOTAL],
            lifts: vec![0.0; TOTAL],
            pile_n: vec![0.0; TOTAL],
            normals: vec![Vec3::new(0.0, 1.0, 0.0); TOTAL],
            verts: Vec::with_capacity(GRID * GRID * 6),
        }
    }

    fn query_sample(game: &Game, gx: i32, gy: i32) -> Sample {
        let wx = gx as f64 * STEP_GU;
        let wy = gy as f64 * STEP_GU;
        let cx = (wx / 1000.0).floor() as i32;
        let cy = (wy / 1000.0).floor() as i32;
        if game.world.get(cx, cy).is_none() {
            return Sample { gz: 0.0, is_road: false, sheltered: true, underwater: false };
        }
        let (base_z, lift) = game.world.base(wx, wy);
        let surf = game.world.surface(wx, wy);
        let water = game.world.water(wx, wy);
        // Treat road cell and its immediate neighbors as road so drift mounds never encroach onto roads or kerbs.
        let mut is_road = lift > 0.0 || base_z > surf + 0.05;
        if !is_road {
            for (ox, oy) in [(STEP_GU, 0.0), (-STEP_GU, 0.0), (0.0, STEP_GU), (0.0, -STEP_GU)] {
                if game.world.base(wx + ox, wy + oy).1 > 0.0 {
                    is_road = true;
                    break;
                }
            }
        }
        let gz = (base_z + lift).max(surf);
        let underwater = water > gz - 1.0;
        let sheltered = game.world.indoors(wx, wy, gz + 10.0) || game.world.blocks.covered(wx, wy, gz + 10.0);
        Sample { gz: gz as f32, is_road: is_road, sheltered: sheltered, underwater: underwater }
    }

    fn refresh_cache(&mut self, game: &Game, nx: i32, ny: i32) {
        let tag = (game.world.seed_idx as u32) * 2 + (game.world.organic as u32);
        let invalidate = !self.ready || tag != self.tag || game.world.edits_stamp != self.edits_seen;
        if invalidate {
            self.origin = [nx, ny];
            self.ready = true;
            self.tag = tag;
            self.edits_seen = game.world.edits_stamp;
            for iy in 0..VERTS_SIDE {
                let gy = ny - HALF_I32 + iy as i32;
                for ix in 0..VERTS_SIDE {
                    let gx = nx - HALF_I32 + ix as i32;
                    self.cache[iy * VERTS_SIDE + ix] = Self::query_sample(game, gx, gy);
                }
            }
            return;
        }
        let dx = nx - self.origin[0];
        let dy = ny - self.origin[1];
        if dx == 0 && dy == 0 {
            return;
        }
        if dx.abs() >= VERTS_SIDE as i32 || dy.abs() >= VERTS_SIDE as i32 {
            self.ready = false;
            self.refresh_cache(game, nx, ny);
            return;
        }
        // Shift cached array and only query newly exposed rows/columns.
        let mut next = self.cache.clone();
        for iy in 0..VERTS_SIDE {
            let old_y = iy as i32 + dy;
            let gy = ny - HALF_I32 + iy as i32;
            for ix in 0..VERTS_SIDE {
                let old_x = ix as i32 + dx;
                let gx = nx - HALF_I32 + ix as i32;
                if old_x >= 0 && old_x < VERTS_SIDE as i32 && old_y >= 0 && old_y < VERTS_SIDE as i32 {
                    next[iy * VERTS_SIDE + ix] = self.cache[old_y as usize * VERTS_SIDE + old_x as usize];
                } else {
                    next[iy * VERTS_SIDE + ix] = Self::query_sample(game, gx, gy);
                }
            }
        }
        self.cache = next;
        self.origin = [nx, ny];
    }

    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game, snowmap: &SnowMap) {
        if !gpu.look_on() {
            return;
        }
        let (cover, blizzard, wind_dir) = match &game.skies {
            Some(s) => (s.cover as f32, rules::blizzard_amount(s.snow, s.wind.strength) as f32, s.wind.dir as f32),
            None => return,
        };
        let wind_x = cos(wind_dir);
        let wind_y = sin(wind_dir);
        if cover <= 0.42 {
            return;
        }
        let depth_scale = smoothstep(0.42, 1.0, cover) * (0.85 + 0.15 * blizzard);
        if depth_scale <= 0.001 {
            return;
        }

        // Skip drawing the close 3D blanket when flying high above terrain.
        let cam_wx = game.ox + game.cam_pos.x as f64 * 100.0;
        let cam_wy = game.oy + game.cam_pos.z as f64 * 100.0;
        let cam_ground = game.world.surface(cam_wx, cam_wy) * 0.01;
        if (game.cam_pos.y as f64 - cam_ground) > 45.0 {
            return;
        }

        // Center grid slightly ahead of the camera so more of the forward view gets 3D snow depth.
        let fwd = game.cam_orient.rotate(Vec3::new(0.0, 0.0, -1.0));
        let cx_w = cam_wx + (fwd.x as f64) * 350.0;
        let cy_w = cam_wy + (fwd.z as f64) * 350.0;
        let nx = (cx_w / STEP_GU).floor() as i32;
        let ny = (cy_w / STEP_GU).floor() as i32;
        self.refresh_cache(game, nx, ny);

        let ox_gu = game.ox;
        let oy_gu = game.oy;
        let inv_half = 1.0 / HALF_I32 as f32;

        for iy in 0..VERTS_SIDE {
            let gy = ny - HALF_I32 + iy as i32;
            let wy = gy as f64 * STEP_GU;
            let ry = (iy as f32 - HALF_I32 as f32) * inv_half;
            for ix in 0..VERTS_SIDE {
                let gx = nx - HALF_I32 + ix as i32;
                let wx = gx as f64 * STEP_GU;
                let rx = (ix as f32 - HALF_I32 as f32) * inv_half;
                let idx = iy * VERTS_SIDE + ix;
                let smp = self.cache[idx];
                let r = (rx * rx + ry * ry).sqrt();
                let edge_fade = 1.0 - smoothstep(0.75, 1.0, r);
                // Organic world-anchored 3D snowdrift mounds on soft ground only (roads keep crisp curbs).
                let total = if smp.is_road {
                    0.0
                } else {
                    let mound = smoothstep(0.56, 0.88, drift_noise(wx, wy, wind_x, wind_y)) * 0.085 * depth_scale;
                    if mound <= 0.002 {
                        0.0
                    } else {
                        // 5-tap average so driving through a drift depresses it smoothly without single-vertex teeth.
                        let half = STEP_GU * 0.5;
                        let carved_smooth = snowmap.sample(wx, wy).0 * 0.40
                            + snowmap.sample(wx + half, wy).0 * 0.15
                            + snowmap.sample(wx - half, wy).0 * 0.15
                            + snowmap.sample(wx, wy + half).0 * 0.15
                            + snowmap.sample(wx, wy - half).0 * 0.15;
                        (mound * (1.0 - 1.15 * carved_smooth)).max(0.0) * edge_fade
                    }
                };

                self.lifts[idx] = total;
                self.heights[idx] = if total <= 0.002 {
                    smp.gz * 0.01 - 0.006
                } else {
                    smp.gz * 0.01 + total
                };
                self.pile_n[idx] = (total / 0.10).min(1.0);
            }
        }

        // Zero-seam vertex normals: blend smoothly to (0, 1, 0) wherever a drift or berm meets ground.
        for iy in 0..VERTS_SIDE {
            let iy0 = if iy > 0 { iy - 1 } else { iy };
            let iy1 = if iy + 1 < VERTS_SIDE { iy + 1 } else { iy };
            let dz = (iy1 - iy0) as f32 * STEP_RU;
            for ix in 0..VERTS_SIDE {
                let ix0 = if ix > 0 { ix - 1 } else { ix };
                let ix1 = if ix + 1 < VERTS_SIDE { ix + 1 } else { ix };
                let dx = (ix1 - ix0) as f32 * STEP_RU;
                let idx = iy * VERTS_SIDE + ix;
                let n_blend = smoothstep(0.002, 0.022, self.lifts[idx]);
                let hl = self.heights[iy * VERTS_SIDE + ix0];
                let hr = self.heights[iy * VERTS_SIDE + ix1];
                let hu = self.heights[iy0 * VERTS_SIDE + ix];
                let hd = self.heights[iy1 * VERTS_SIDE + ix];
                let nx_v = ((hl - hr) / dx.max(0.01)) * n_blend;
                let nz_v = ((hu - hd) / dz.max(0.01)) * n_blend;
                self.normals[idx] = Vec3::new(nx_v, 1.0, nz_v).normalized();
            }
        }

        self.verts.clear();
        let make_vert = |ix: usize, iy: usize, heights: &[f32], pile_n: &[f32], normals: &[Vec3], cache: &[Sample]| -> Vertex {
            let idx = iy * VERTS_SIDE + ix;
            let gx = nx - HALF_I32 + ix as i32;
            let gy = ny - HALF_I32 + iy as i32;
            let x = ((gx as f64 * STEP_GU - ox_gu) * 0.01) as f32;
            let z = ((gy as f64 * STEP_GU - oy_gu) * 0.01) as f32;
            let y = heights[idx];
            let p_u8 = (pile_n[idx] * 255.0 + 0.5) as u8;
            let r_u8 = if cache[idx].is_road { 255 } else { 0 };
            let mut v = Vertex::new(Vec3::new(x, y, z), normals[idx], Color::rgb(p_u8, r_u8, 255));
            v.normal[3] = SNOWPACK_MAT;
            v
        };

        for iy in 0..GRID {
            for ix in 0..GRID {
                let i00 = iy * VERTS_SIDE + ix;
                let i10 = i00 + 1;
                let i01 = i00 + VERTS_SIDE;
                let i11 = i01 + 1;
                if self.lifts[i00] <= 0.002 && self.lifts[i10] <= 0.002 && self.lifts[i01] <= 0.002 && self.lifts[i11] <= 0.002 {
                    continue;
                }
                let c00 = self.cache[i00];
                let c10 = self.cache[i10];
                let c01 = self.cache[i01];
                let c11 = self.cache[i11];
                if c00.sheltered || c10.sheltered || c01.sheltered || c11.sheltered {
                    continue;
                }
                if c00.underwater || c10.underwater || c01.underwater || c11.underwater {
                    continue;
                }
                if self.normals[i00].y < 0.52 || self.normals[i10].y < 0.52 || self.normals[i01].y < 0.52 || self.normals[i11].y < 0.52 {
                    continue;
                }
                let v00 = make_vert(ix, iy, &self.heights, &self.pile_n, &self.normals, &self.cache);
                let v10 = make_vert(ix + 1, iy, &self.heights, &self.pile_n, &self.normals, &self.cache);
                let v01 = make_vert(ix, iy + 1, &self.heights, &self.pile_n, &self.normals, &self.cache);
                let v11 = make_vert(ix + 1, iy + 1, &self.heights, &self.pile_n, &self.normals, &self.cache);
                self.verts.push(v00);
                self.verts.push(v01);
                self.verts.push(v10);
                self.verts.push(v10);
                self.verts.push(v01);
                self.verts.push(v11);
            }
        }
        if !self.verts.is_empty() {
            gpu.draw_dynamic(&self.verts);
        }
    }
}
