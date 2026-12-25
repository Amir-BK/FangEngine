// skydraw - the parachute on the GPU (worldlib's chute.rs): over the one who dives, and lying where one came down. It is made anew every
// frame and drawn from the dynamic vertex buffer, lit and in shadow as the boats are.

use fang::batch::Batch;
use fangvk::gpu::Gpu;
use fangvk::mesh::{push_batch, Vertex};
use worldlib::game::Game;

pub struct SkyDraw {
    batch: Batch,
    verts: Vec<Vertex>,
}

impl SkyDraw {
    pub fn new() -> SkyDraw {
        SkyDraw { batch: Batch::new(), verts: Vec::new() }
    }

    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game) {
        self.batch = Batch::new();
        game.parachute(&mut self.batch);
        if self.batch.triangle_count() == 0 {
            return;
        }
        self.verts.clear();
        push_batch(&self.batch, &mut self.verts);
        gpu.draw_dynamic(&self.verts);
    }
}
