// npcdraw - the people who are not players on the screen (docs/design/npcs.md, "How they look"): their figures (worldlib's npcshow.rs) skinned as the other
// players of a shared world are (online.rs), the weapons in their hands, and the words over their heads. Without NPCs nothing happens here. Owner: the
// NPC pictures.

use fang::batch::Batch;
use fang::camera::Camera;
use fang::color::Color;
use fang::math::{tan, Vec3};
use fangvk::gpu::Gpu;
use fangvk::mesh::{push_batch, Vertex, VERTEX_BYTES};
use worldlib::game::Game;
use worldlib::npcshow::NpcShow;
use worldlib::survive_held::MuzzleFlash;

use crate::figures::Figures;
use crate::screen;

const KEPT_FREE: usize = 1 << 20; // of the frame's vertex buffer, for what comes after the figures: one that overflows ends the run
const WHITE: Color = Color { r: 255, g: 255, b: 255 };
const YELLOW: Color = Color { r: 240, g: 220, b: 130 };

pub struct NpcDraw {
    show: NpcShow,
    batch: Batch,
    verts: Vec<Vertex>,
}

impl NpcDraw {
    pub fn new() -> NpcDraw {
        NpcDraw { show: NpcShow::new(), batch: Batch::new(), verts: Vec::new() }
    }

    // Once a frame, where the other figures are drawn. `soft`: shotdraw.rs draws the flashes of their shots.
    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game, camera: &Camera, figures: &mut Figures, scratch: &mut Vec<Vec3>, soft: bool) {
        let npcs = match &game.survival {
            Some(s) if s.npcs.on => &s.npcs,
            _ => {
                self.show.figures.clear();
                return;
            }
        };
        self.show.update(npcs, &game.world, game.ox, game.oy, camera.position, camera.forward(), game.seconds);
        for f in self.show.figures.iter_mut() {
            let size = match f.ch.dressed() {
                Some(m) => m.indices.len() * VERTEX_BYTES,
                None => 0,
            };
            if !f.shown || size + KEPT_FREE > gpu.dynamic_free() {
                continue;
            }
            let model = f.ch.pose(game.ox, game.oy);
            figures.player(gpu, &f.ch, &model, scratch);
        }
        self.batch = Batch::new();
        self.show.soft = soft;
        self.show.weapons(game.ox, game.oy, &mut self.batch);
        if self.batch.triangle_count() > 0 {
            self.verts.clear();
            push_batch(&self.batch, &mut self.verts);
            if self.verts.len() * VERTEX_BYTES + KEPT_FREE <= gpu.dynamic_free() {
                gpu.draw_dynamic(&self.verts);
            }
        }
    }

    // The flashes of their shots, as of the last draw.
    pub fn flashes(&self) -> Vec<MuzzleFlash> {
        self.show.flashes()
    }

    // What they say, and for who watches what they are.
    pub fn hud(&self, gpu: &mut Gpu, game: &Game, camera: &Camera) {
        let npcs = match &game.survival {
            Some(s) if s.npcs.on => &s.npcs,
            _ => return,
        };
        let (w, h) = (gpu.width(), gpu.height());
        let u = ((h as f32) / 720.0).max(0.7);
        let small = screen::size(12.0 * u);
        let (forward, right, up) = (camera.forward(), camera.right(), camera.up());
        let focal = 0.5 * (h as f32) / tan(0.5 * camera.fov_y);
        let line = 13.0 * (small as f32);
        let mut taken: Vec<(f32, f32, f32)> = Vec::new(); // (left, top, width) of those already written: the nearest first
        for (at, text, watching) in self.show.labels(npcs) {
            let v = Vec3::new(((at[0] - game.ox) * 0.01) as f32, (at[2] * 0.01) as f32, ((at[1] - game.oy) * 0.01) as f32) - camera.position;
            let d = v.dot(forward);
            if d < 0.3 {
                continue;
            }
            let wide = gpu.hud_label_width(small, &text) as f32;
            let x = 0.5 * (w as f32) + v.dot(right) / d * focal - 0.5 * wide;
            let mut y = 0.5 * (h as f32) - v.dot(up) / d * focal - 7.0 * (small as f32);
            // (who would be written over another is written above it)
            let mut k = 0;
            while k < taken.len() {
                let (left, top, width) = taken[k];
                // (half a point of slack: a line put exactly one above must not count as in the way, or this would not end)
                if x < left + width && left < x + wide && (y - top).abs() < line - 0.5 {
                    y = top - line;
                    k = 0;
                } else {
                    k += 1;
                }
            }
            if x > -200.0 && x < w as f32 && y > 0.0 && y < h as f32 {
                taken.push((x, y, wide));
                gpu.hud_label(x as i32, y as i32, small, if watching { YELLOW } else { WHITE }, 0.9, &text);
            }
        }
    }
}
