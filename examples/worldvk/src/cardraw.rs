// cardraw - the cars of worldlib's cars.rs on the GPU: each chunk's standing cars are one mesh, uploaded when its batch changes and
// drawn like the chunk, and the driven car is skinned into the dynamic vertex buffer like the figure. Nothing happens without cars.
// In the richer look a chunk's cars have a second mesh with less to it (carbody.rs), drawn when the chunk is far from the camera.

use fang::batch::{MAT_LIT, MAT_TAILLAMP};
use fang::math::{Mat4, Vec3};
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_batch, push_skinned, Vertex};
use worldlib::carbody::brake_red;
use worldlib::game::Game;

// A chunk whose nearest point is farther from the camera than this (renderer units of 3 m) shows its far cars: 60 m, where a door cut or
// a spoke is well under a pixel.
const NEAR: f32 = 20.0;

#[derive(Clone, Copy)]
struct Resident {
    mesh: Option<MeshId>,
    far: Option<MeshId>,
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
            self.resident.push(Resident { mesh: None, far: None, stamp: 0 });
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
                    let mut far = None;
                    if let Some(b) = cars.group_far(i) {
                        self.verts.clear();
                        push_batch(b, &mut self.verts);
                        far = Some(gpu.upload_mesh(&self.verts)?);
                    }
                    self.resident[i] = Resident { mesh: Some(mesh), far: far, stamp: w.2 };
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
                    let x = ((w.0 - game.ccx) * 10) as f32;
                    let z = ((w.1 - game.ccy) * 10) as f32;
                    let eye = game.cam_pos;
                    let dx = (x - eye.x).max(eye.x - x - 10.0).max(0.0);
                    let dz = (z - eye.z).max(eye.z - z - 10.0).max(0.0);
                    let mut shown = m;
                    if let Some(f) = self.resident[i].far {
                        if dx * dx + dz * dz + eye.y * eye.y > NEAR * NEAR {
                            shown = f;
                        }
                    }
                    gpu.draw_mesh(shown, Vec3::new(x, 0.0, z));
                }
            }
        }
        if let Some(v) = cars.driven_view(game.ox, game.oy) {
            self.verts.clear();
            push_skinned(cars.mesh(v.mesh), &v.bones, &v.model, skin_mats, skin_posed, &mut self.verts);
            if v.braking {
                let lamp = (MAT_TAILLAMP + MAT_LIT) as i8;
                let red = brake_red();
                for k in 0..self.verts.len() {
                    if self.verts[k].normal[3] == lamp {
                        self.verts[k].color = [red.r, red.g, red.b, 255];
                    }
                }
            }
            gpu.draw_dynamic(&self.verts);
        }
    }
}
