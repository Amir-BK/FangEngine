// boatdraw - the boats of worldlib's boats.rs on the GPU, as cardraw.rs has the cars: each boat that lies at a berth is one mesh in
// its chunk's coordinates, uploaded when it comes into view, and the boat one is in and those one has left are skinned into the
// dynamic vertex buffer, where they ride the swell.
//
// FANG_BOAT=lying|row|motor (with FANG_SEA=1) is a hook for pictures until the game has boats of its own: the boats of the world are
// laid out, and with row or motor one of that kind is also left on the water ahead of the camera as it was at the first frame.

use fang::math::{Mat4, Vec3};
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_batch, push_skinned, Vertex};
use worldlib::boatmodel::{MOTOR, ROW};
use worldlib::boats::{BoatView, Boats};
use worldlib::game::Game;

// As the cars': a chunk farther from the camera than this (renderer units of 3 m) shows the far mesh.
const NEAR: f32 = 20.0;
const AHEAD: f64 = 260.0; // game units, of the hook's boat

#[derive(Clone, Copy)]
struct Resident {
    mesh: Option<MeshId>,
    far: Option<MeshId>,
    stamp: u32,
}

struct Hook {
    boats: Boats,
    kind: u8,
    put: bool,
}

pub struct BoatDraw {
    resident: Vec<Resident>, // by group of Boats
    verts: Vec<Vertex>,
    hook: Option<Hook>,
}

impl BoatDraw {
    pub fn new() -> BoatDraw {
        let hook = match std::env::var("FANG_BOAT") {
            Ok(v) => match v.trim() {
                "lying" => Some(Hook { boats: Boats::new(), kind: ROW, put: true }),
                "row" => Some(Hook { boats: Boats::new(), kind: ROW, put: false }),
                "motor" => Some(Hook { boats: Boats::new(), kind: MOTOR, put: false }),
                _ => None,
            },
            Err(_) => None,
        };
        BoatDraw { resident: Vec::new(), verts: Vec::new(), hook: hook }
    }

    // Before begin_frame: the meshes of the boats that came into view go up, the others that left it go.
    pub fn upload(&mut self, gpu: &mut Gpu, boats: &Boats, game: &Game) -> Result<(), String> {
        while self.resident.len() < boats.group_count() {
            self.resident.push(Resident { mesh: None, far: None, stamp: 0 });
        }
        for i in 0..self.resident.len() {
            let want = if i < boats.group_count() { boats.group(i, game.ccx, game.ccy, game.world.radius) } else { None };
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
                    if let Some(b) = boats.group_far(i) {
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

    fn skinned(&mut self, gpu: &mut Gpu, boats: &Boats, v: &BoatView, skin_mats: &mut Vec<Mat4>, skin_posed: &mut Vec<Vec3>) {
        self.verts.clear();
        push_skinned(boats.mesh(v.mesh), &v.bones, &v.model, skin_mats, skin_posed, &mut self.verts);
        gpu.draw_dynamic(&self.verts);
    }

    pub fn draw(&mut self, gpu: &mut Gpu, boats: &Boats, game: &Game, skin_mats: &mut Vec<Mat4>, skin_posed: &mut Vec<Vec3>) {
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
                        if dx * dx + dz * dz + eye.y * eye.y > NEAR * NEAR {
                            shown = f;
                        }
                    }
                    gpu.draw_mesh(shown, Vec3::new(x, 0.0, z));
                }
            }
        }
        for v in boats.left_views(&game.world, game.ox, game.oy, game.seconds).iter() {
            self.skinned(gpu, boats, v, skin_mats, skin_posed);
        }
        if let Some(v) = boats.driven_view(game.ox, game.oy) {
            self.skinned(gpu, boats, &v, skin_mats, skin_posed);
        }
    }

    // The FANG_BOAT hook: nothing without it.
    pub fn upload_hook(&mut self, gpu: &mut Gpu, game: &mut Game) -> Result<(), String> {
        let mut hook = match self.hook.take() {
            Some(h) => h,
            None => return Ok(()),
        };
        hook.boats.set_start(game.start_place());
        hook.boats.stream(&mut game.world, game.ccx, game.ccy);
        if !hook.put && game.world.sea && game.world.get(game.ccx, game.ccy).is_some() {
            let yaw = game.cam.yaw;
            let (fx, fy) = (-(fang::math::sin(yaw) as f64), -(fang::math::cos(yaw) as f64));
            let (x, y) = (game.cam.x + fx * AHEAD, game.cam.y + fy * AHEAD);
            game.world.stream((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, 1, 0);
            hook.boats.put_driven(&game.world, x, y, (fang::math::atan2(fy as f32, fx as f32) + 0.9) as f64, hook.kind, 1);
            hook.boats.abandon(&mut game.world);
            hook.put = true;
        }
        let done = self.upload(gpu, &hook.boats, game);
        self.hook = Some(hook);
        done
    }

    pub fn draw_hook(&mut self, gpu: &mut Gpu, game: &Game, skin_mats: &mut Vec<Mat4>, skin_posed: &mut Vec<Vec3>) {
        if let Some(hook) = self.hook.take() {
            self.draw(gpu, &hook.boats, game, skin_mats, skin_posed);
            self.hook = Some(hook);
        }
    }
}
