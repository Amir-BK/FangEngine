// boatdraw - the boats of worldlib's boats.rs on the GPU, as cardraw.rs has the cars: each boat that lies at a berth is one mesh in
// its chunk's coordinates, uploaded when it comes into view, and the boat one is in and those one has left are skinned into the
// dynamic vertex buffer, where they ride the swell.


use fang::math::{Mat4, Vec3};
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_batch, push_skinned, Vertex, VERTEX_BYTES};
use worldlib::boats::{BoatView, Boats};
use worldlib::boatshown::Afloat;
use worldlib::game::Game;

use crate::onlinefleet::{near, KEPT_FREE};

// As the cars': a chunk farther from the camera than this (renderer units of 3 m) shows the far mesh.
const NEAR: f32 = 20.0;
// No water is drawn inside a hull this near (game units); farther it is a few pixels.
const DRY: f64 = 6000.0;

#[derive(Clone, Copy)]
struct Resident {
    mesh: Option<MeshId>,
    far: Option<MeshId>,
    stamp: u32,
}

pub struct BoatDraw {
    resident: Vec<Resident>, // by group of Boats
    verts: Vec<Vertex>,
    lids: Vec<Vec3>,
}

impl BoatDraw {
    pub fn new() -> BoatDraw {
        BoatDraw { resident: Vec::new(), verts: Vec::new(), lids: Vec::new() }
    }

    // Before begin_frame: the meshes of the boats that came into view go up, the others that were taken or dropped go.
    pub fn upload(&mut self, gpu: &mut Gpu, game: &mut Game) -> Result<(), String> {
        let count = match &game.boats {
            Some(b) => b.group_count(),
            None => return Ok(()), // the switch is off
        };
        while self.resident.len() < count {
            self.resident.push(Resident { mesh: None, far: None, stamp: 0 });
        }
        for i in 0..self.resident.len() {
            let mut uploaded = false;
            {
                let boats = match &game.boats {
                    Some(b) => b,
                    None => return Ok(()),
                };
                let r = self.resident[i];
                if let Some(m) = r.mesh {
                    if !boats.group_is_same(i, r.stamp) {
                        gpu.release_mesh(m);
                        self.resident[i].mesh = None;
                        if let Some(f) = r.far {
                            gpu.release_mesh(f);
                            self.resident[i].far = None;
                        }
                    }
                }
                if i < count && self.resident[i].mesh.is_none() {
                    if let Some(w) = boats.group(i, game.ccx, game.ccy, game.world.radius) {
                        self.verts.clear();
                        push_batch(w.3, &mut self.verts);
                        let mesh = gpu.upload_mesh(&self.verts)?;
                        let mut far = None;
                        if let Some(b) = boats.group_far(i) {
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
                if let Some(b) = game.boats.as_mut() {
                    b.drop_group_batches(i);
                }
            }
        }
        Ok(())
    }

    fn skinned(&mut self, gpu: &mut Gpu, boats: &Boats, v: &BoatView, skin_mats: &mut Vec<Mat4>, skin_posed: &mut Vec<Vec3>) {
        self.verts.clear();
        push_skinned(boats.mesh(v.mesh), &v.bones, &v.model, skin_mats, skin_posed, &mut self.verts);
        gpu.draw_dynamic(&self.verts);
    }

    // The boats of a shared world that move or ride the swell: the nearest first, as far as there is room for them in the frame's buffer. Those
    // that lie are the ones of the chunks that boats are drawn in, and none that is under way is beyond them (afardraw.rs has the others).
    fn shared(&mut self, gpu: &mut Gpu, game: &Game, boats: &Boats, skin_mats: &mut Vec<Mat4>, skin_posed: &mut Vec<Vec3>) {
        let far = |a: &Afloat| (a.x - game.cam.x) * (a.x - game.cam.x) + (a.y - game.cam.y) * (a.y - game.cam.y);
        let mut all = boats.shown(&game.world, game.seconds);
        all.retain(|a| !a.moves || near(game, a.x, a.y));
        all.sort_by(|a, b| far(a).partial_cmp(&far(b)).unwrap_or(std::cmp::Ordering::Equal));
        for a in all.iter() {
            let v = boats.view(a, game.ox, game.oy, game.cam.x, game.cam.y);
            if boats.mesh(v.mesh).indices.len() * VERTEX_BYTES + KEPT_FREE <= gpu.dynamic_free() {
                self.skinned(gpu, boats, &v, skin_mats, skin_posed);
            }
        }
    }

    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game, skin_mats: &mut Vec<Mat4>, skin_posed: &mut Vec<Vec3>) {
        let boats = match &game.boats {
            Some(b) => b,
            None => return,
        };
        let near = NEAR * crate::offline::vehicles(game);
        for i in 0..self.resident.len().min(boats.group_count()) {
            if let Some(m) = self.resident[i].mesh {
                if let Some(w) = boats.group(i, game.ccx, game.ccy, game.world.radius) {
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
        if boats.is_shared() {
            self.shared(gpu, game, boats, skin_mats, skin_posed);
        } else {
            for v in boats.left_views(&game.world, game.ox, game.oy, game.seconds).iter() {
                self.skinned(gpu, boats, v, skin_mats, skin_posed);
            }
            if let Some(v) = boats.driven_view(game.ox, game.oy) {
                self.skinned(gpu, boats, &v, skin_mats, skin_posed);
            }
        }
        self.lids.clear();
        boats.lids(&game.world, game.cam.x, game.cam.y, DRY, game.ox, game.oy, game.seconds, &mut self.lids);
        self.verts.clear();
        for p in self.lids.iter() {
            self.verts.push(Vertex { pos: [p.x, p.y, p.z], normal: [0, 127, 0, 0], color: [0, 0, 0, 255] });
        }
        gpu.draw_water_lid(&self.verts);
    }
}
