// bikedraw - the bicycles of worldlib's bikes.rs on the GPU, as cardraw.rs has the cars: each chunk's standing ones are one mesh, uploaded when its
// batch changes and drawn like the chunk, and the ridden one is skinned into the dynamic vertex buffer like the figure.

use fang::math::{Mat4, Vec3};
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_batch, push_skinned, Vertex};
use worldlib::game::Game;

// A chunk whose nearest point is farther from the camera than this (renderer units of 3 m) shows the far meshes: 30 m, where a spoke is well
// under a pixel.
const NEAR: f32 = 10.0;

#[derive(Clone, Copy)]
struct Resident {
    mesh: Option<MeshId>,
    far: Option<MeshId>,
    stamp: u32,
}

pub struct BikeDraw {
    resident: Vec<Resident>, // by group of Bikes
    verts: Vec<Vertex>,
}

impl BikeDraw {
    pub fn new() -> BikeDraw {
        BikeDraw { resident: Vec::new(), verts: Vec::new() }
    }

    // Before begin_frame: the meshes of the groups that changed or came into view go up, the others that left it go.
    pub fn upload(&mut self, gpu: &mut Gpu, game: &Game) -> Result<(), String> {
        let bikes = match &game.bikes {
            Some(b) => b,
            None => return Ok(()),
        };
        while self.resident.len() < bikes.group_count() {
            self.resident.push(Resident { mesh: None, far: None, stamp: 0 });
        }
        for i in 0..bikes.group_count() {
            let want = bikes.group(i, game.ccx, game.ccy, game.world.radius);
            let r = self.resident[i];
            if let Some(m) = r.mesh {
                let keep = match &want {
                    Some(w) => w.2 == r.stamp,
                    None => false,
                };
                if !keep {
                    gpu.release_mesh(m);
                    self.resident[i].mesh = None;
                    if let Some(f) = r.far {
                        gpu.release_mesh(f);
                        self.resident[i].far = None;
                    }
                }
            }
            if let Some(w) = want {
                if self.resident[i].mesh.is_none() {
                    self.verts.clear();
                    push_batch(w.3, &mut self.verts);
                    let mesh = gpu.upload_mesh(&self.verts)?;
                    self.verts.clear();
                    push_batch(bikes.group_far(i), &mut self.verts);
                    let far = Some(gpu.upload_mesh(&self.verts)?);
                    self.resident[i] = Resident { mesh: Some(mesh), far: far, stamp: w.2 };
                }
            }
        }
        Ok(())
    }

    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game, skin_mats: &mut Vec<Mat4>, skin_posed: &mut Vec<Vec3>) {
        let bikes = match &game.bikes {
            Some(b) => b,
            None => return,
        };
        let near = NEAR * crate::offline::vehicles(game);
        for i in 0..self.resident.len() {
            if let Some(m) = self.resident[i].mesh {
                if let Some(w) = bikes.group(i, game.ccx, game.ccy, game.world.radius) {
                    let x = ((w.0 - game.ccx) * 10) as f32;
                    let z = ((w.1 - game.ccy) * 10) as f32;
                    let eye = game.cam_pos;
                    let dx = (x - eye.x).max(eye.x - x - 10.0).max(0.0);
                    let dz = (z - eye.z).max(eye.z - z - 10.0).max(0.0);
                    let mut shown = m;
                    if let Some(f) = self.resident[i].far {
                        if dx * dx + dz * dz + eye.y * eye.y > near * near {
                            shown = f;
                        }
                    }
                    gpu.draw_mesh(shown, Vec3::new(x, 0.0, z));
                }
            }
        }
        if let Some(v) = bikes.ridden_view(game.ox, game.oy) {
            self.verts.clear();
            push_skinned(bikes.mesh(v.mesh), &v.bones, &v.model, skin_mats, skin_posed, &mut self.verts);
            gpu.draw_dynamic(&self.verts);
        }
    }
}
