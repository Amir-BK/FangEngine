// sockdraw - the windsocks of the airfields in view (worldlib's windsock.rs): one chain of cloth, moved on by the game's time and wind, drawn on
// every mast whose chunk is drawn. The mast itself is part of the chunk. Only in the richer look, as there.

use fang::batch::Batch;
use fang::camera::Camera;
use fang::math::{tan, Vec3};
use fangvk::gpu::Gpu;
use fangvk::mesh::{push_batch, Vertex};
use worldlib::airfield::POLE_H;
use worldlib::game::Game;
use worldlib::windsock::Sock;

use crate::trees::chunk_drawn;

// Farther from the camera than this (renderer units of 3 m) fewer triangles do: the sock is some 15 pixels long there.
const FAR: f32 = 90.0;
// Farther behind the eye than this not even its shadow is seen.
const BEHIND: f32 = 40.0;

pub struct SockDraw {
    sock: Sock,
    masts: Vec<(usize, i32, i32, [f64; 3])>, // the slot, the chunk and the foot of each that a chunk with a mesh has
    batch: Batch,
    verts: Vec<Vertex>,
}

impl SockDraw {
    pub fn new() -> SockDraw {
        SockDraw { sock: Sock::new(), masts: Vec::new(), batch: Batch::new(), verts: Vec::new() }
    }

    // The chunk in slot `i` has been made into a mesh.
    pub fn note(&mut self, game: &Game, i: usize) {
        self.masts.retain(|m| m.0 != i);
        let s = &game.world.slots[i];
        if let (Some(foot), true) = (s.sock, game.world.pal.rich) {
            self.masts.push((i, s.cx, s.cy, foot));
        }
    }

    // After every update of the game, with the weather's, whether a sock is in view or not: so how it hangs depends on the game's time and wind alone.
    pub fn step(&mut self, game: &Game) {
        if game.world.pal.rich {
            self.sock.follow(game.seconds, game.skies.as_ref().map(|s| (s.wind.dir, s.blow)));
        }
    }

    // After the chunks' meshes. A frame drawn again is the same.
    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game) {
        self.masts.retain(|m| game.world.get(m.1, m.2) == Some(m.0));
        // through a scope it is as large as from so much nearer
        let zoom = tan(game.fov() * 0.5) / tan(Camera::new().fov_y * 0.5);
        for m in self.masts.iter() {
            if !chunk_drawn(game, m.1, m.2) {
                continue;
            }
            let foot = Vec3::new(((m.3[0] - game.ox) * 0.01) as f32, (m.3[2] * 0.01) as f32, ((m.3[1] - game.oy) * 0.01) as f32);
            let to = foot - game.cam_pos;
            if to.dot(game.cam_orient.rotate(Vec3::new(0.0, 0.0, -1.0))) < -BEHIND {
                continue;
            }
            self.batch = Batch::new();
            self.sock.shape(&game.world.pal, foot, POLE_H, to.length() * zoom > FAR, &mut self.batch);
            self.verts.clear();
            push_batch(&self.batch, &mut self.verts);
            gpu.draw_dynamic(&self.verts);
        }
    }
}
