// cardraw - the cars of worldlib's cars.rs on the GPU: each chunk's standing cars are one mesh, uploaded when its batch changes and
// drawn like the chunk, and the driven car is skinned into the dynamic vertex buffer like the figure. Nothing happens without cars.

use fang::math::{Mat4, Vec3};
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_batch, push_skinned, Vertex};
use worldlib::game::Game;

#[derive(Clone, Copy)]
struct Resident {
    mesh: Option<MeshId>,
    stamp: u32,
}

pub struct CarDraw {
    resident: Vec<Resident>, // by group of Cars
    verts: Vec<Vertex>,
}

impl CarDraw {
    pub fn new() -> CarDraw {
        CarDraw { resident: Vec::new(), verts: Vec::new() }
    }

    // Before begin_frame: the meshes of the groups that changed or came into view go up, the others that left it go.
    pub fn upload(&mut self, gpu: &mut Gpu, game: &Game) -> Result<(), String> {
        let cars = match &game.cars {
            Some(c) => c,
            None => return Ok(()),
        };
        while self.resident.len() < cars.group_count() {
            self.resident.push(Resident { mesh: None, stamp: 0 });
        }
        for i in 0..cars.group_count() {
            let want = cars.group(i, game.ccx, game.ccy, game.world.radius);
            let r = self.resident[i];
            if let Some(m) = r.mesh {
                let keep = match &want {
                    Some(w) => w.2 == r.stamp,
                    None => false,
                };
                if !keep {
                    gpu.release_mesh(m);
                    self.resident[i].mesh = None;
                }
            }
            if let Some(w) = want {
                if self.resident[i].mesh.is_none() {
                    self.verts.clear();
                    push_batch(w.3, &mut self.verts);
                    self.resident[i] = Resident { mesh: Some(gpu.upload_mesh(&self.verts)?), stamp: w.2 };
                }
            }
        }
        Ok(())
    }

    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game, skin_mats: &mut Vec<Mat4>, skin_posed: &mut Vec<Vec3>) {
        let cars = match &game.cars {
            Some(c) => c,
            None => return,
        };
        for i in 0..self.resident.len() {
            if let Some(m) = self.resident[i].mesh {
                if let Some(w) = cars.group(i, game.ccx, game.ccy, game.world.radius) {
                    gpu.draw_mesh(m, Vec3::new(((w.0 - game.ccx) * 10) as f32, 0.0, ((w.1 - game.ccy) * 10) as f32));
                }
            }
        }
        if let Some(v) = cars.driven_view(game.ox, game.oy) {
            self.verts.clear();
            push_skinned(cars.mesh(v.mesh), &v.bones, &v.model, skin_mats, skin_posed, &mut self.verts);
            gpu.draw_dynamic(&self.verts);
        }
    }
}
