// closeupdraw - the meshes of worldlib's closeups.rs: the books and goods on the shelves, lamps and television sets near the camera, over the bodies that the
// chunks have of them. FANG_CLOSEUPS=0 draws none, which shows what one sees of them from afar.

use fang::batch::Batch;
use fang::math::Vec3;
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_batch, Vertex};
use worldlib::closeups::Closeups;
use worldlib::game::Game;

use crate::offline;

const ROUND: f32 = 0.7; // no piece is farther than so many metres from its middle

pub struct CloseupDraw {
    on: bool,
    near: Closeups,
    verts: Vec<Vertex>,
}

impl CloseupDraw {
    pub fn new() -> CloseupDraw {
        CloseupDraw { on: std::env::var("FANG_CLOSEUPS").map_or(true, |v| v != "0"), near: Closeups::new(), verts: Vec::new() }
    }

    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game) {
        if !self.on {
            return;
        }
        let farther = if offline::on() { offline::farther(game) as f64 } else { game.nearer() };
        let place = |x: f64, y: f64, z: f64| Vec3::new(((x - game.ox) * 0.01) as f32, (z * 0.01) as f32, ((y - game.oy) * 0.01) as f32);
        let looked = |x: f64, y: f64, z: f64| gpu.in_view(place(x, y, z), ROUND);
        self.near.step(&game.world, game.cam.x, game.cam.y, game.cam.alt, farther, &looked, offline::on());
        for m in self.near.gone.drain(..) {
            gpu.release_mesh(m as MeshId);
        }
        for c in self.near.list.iter_mut() {
            if c.batch.triangle_count() > 0 {
                self.verts.clear();
                push_batch(&c.batch, &mut self.verts);
                c.mesh = gpu.upload_mesh(&self.verts).ok().map(|m| m as usize);
                c.batch = Batch::new();
            }
            if let Some(m) = c.mesh {
                gpu.draw_mesh(m as MeshId, Vec3::new(((c.x - game.ox) * 0.01) as f32, 0.0, ((c.y - game.oy) * 0.01) as f32));
            }
        }
    }
}
