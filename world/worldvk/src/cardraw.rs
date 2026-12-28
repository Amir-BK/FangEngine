// cardraw - the cars of worldlib's cars.rs on the GPU: each chunk's standing cars are one mesh, uploaded when its batch changes and
// drawn like the chunk, and the driven car is skinned into the dynamic vertex buffer like the figure. Nothing happens without cars.
// In the richer look a chunk's cars have a second mesh with less to it (carbody.rs), drawn when the chunk is far from the camera.

use worldlib::mats::{MAT_CARPAINT, MAT_LAMP, MAT_LIT, MAT_TAILLAMP};
use fang::math::{Mat4, Vec3};
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_batch, push_skinned, Vertex};
use worldlib::carbody::brake_red;
use worldlib::game::Game;

// A chunk whose nearest point is farther from the camera than this (renderer units of 3 m) shows its far cars: 60 m, where a door cut or
// a spoke is well under a pixel.
const NEAR: f32 = 20.0;

// Match cars::bake for moving vehicles. Use the unposed positions, so a
// paint chip stays on its panel even when the vehicle banks or turns.
pub fn surfaces(mesh: &fang::skin::SkinMesh, verts: &mut [Vertex], air: bool) {
    if mesh.indices.len() != verts.len() {
        return;
    }
    for t in 0..mesh.colors.len() {
        let mat = mesh.mats[t];
        let kind = if air {
            if mat == flightlib::an2::GLAZING { 90 } else { 89 }
        } else {
            worldlib::carbody::finish(mat)
        };
        if kind == mat {
            continue;
        }
        for j in 0..3 {
            let k = 3 * t + j;
            let p = mesh.positions[mesh.indices[k] as usize];
            verts[k].color = worldlib::carbody::surface(p, mesh.colors[t], air);
            verts[k].normal[3] = kind as i8;
        }
    }
}

// The lamps of a car in the dynamic buffer. The tail lamps are brighter while it brakes. For one of the others' by night (`lit`) the lamps
// are made of the glass that glows by itself, as the shader lights a car's lamps only inside the driven one's box (night_scene.glsl); a
// cracked head lamp stays dark.
pub fn lamps(verts: &mut [Vertex], braking: bool, lit: bool) {
    let head = (MAT_CARPAINT + MAT_LIT) as i8;
    let tail = (MAT_TAILLAMP + MAT_LIT) as i8;
    let glows = (MAT_LAMP + MAT_LIT) as i8;
    let red = brake_red();
    for v in verts.iter_mut() {
        if v.normal[3] == tail {
            if braking {
                v.color = [red.r, red.g, red.b, 255];
            }
            if lit {
                v.normal[3] = glows;
            }
        } else if lit && v.normal[3] == head && v.color[0].max(v.color[1]).max(v.color[2]) > 180 {
            if v.color[0] > 200 && v.color[1] > 200 && v.color[2] > 180 {
                v.color = [245, 248, 255, 255]; // (a little more blue than red is the shader's mark for a white lamp)
            }
            v.normal[3] = glows;
        }
    }
}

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

    // Before begin_frame: the meshes of the groups that changed or came into view go up, the others that were rebuilt or dropped go.
    pub fn upload(&mut self, gpu: &mut Gpu, game: &mut Game) -> Result<(), String> {
        let count = match &game.cars {
            Some(c) => c.group_count(),
            None => return Ok(()),
        };
        while self.resident.len() < count {
            self.resident.push(Resident { mesh: None, far: None, stamp: 0 });
        }
        for i in 0..count {
            let mut uploaded = false;
            {
                let cars = match &game.cars {
                    Some(c) => c,
                    None => return Ok(()),
                };
                let r = self.resident[i];
                if let Some(m) = r.mesh {
                    if !cars.group_is_same(i, r.stamp) {
                        gpu.release_mesh(m);
                        self.resident[i].mesh = None;
                        if let Some(f) = r.far {
                            gpu.release_mesh(f);
                            self.resident[i].far = None;
                        }
                    }
                }
                if self.resident[i].mesh.is_none() {
                    if let Some(w) = cars.group(i, game.ccx, game.ccy, game.world.radius) {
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
                        uploaded = true;
                    }
                }
            }
            if uploaded {
                if let Some(c) = game.cars.as_mut() {
                    c.drop_group_batches(i);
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
        let near = NEAR * crate::offline::vehicles(game);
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
                        if dx * dx + dz * dz + eye.y * eye.y > near * near {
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
            if gpu.look_on() {
                surfaces(cars.mesh(v.mesh), &mut self.verts, false);
            }
            lamps(&mut self.verts, v.braking, false);
            gpu.draw_dynamic(&self.verts);
        }
    }
}
