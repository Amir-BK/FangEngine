// held - what survival draws with triangles of its own: the weapon in the figure's hand and the muzzle flash (to come), and
// Survival::props (things on the ground). Owner: the fight slice. Called after the zombies; nothing happens without survival.

use fang::batch::Batch;
use fangvk::gpu::Gpu;
use fangvk::mesh::{push_batch, Vertex};
use worldlib::game::Game;

pub struct Held {
    verts: Vec<Vertex>,
}

impl Held {
    pub fn new() -> Held {
        Held { verts: Vec::new() }
    }

    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game) {
        let s = match &game.survival {
            Some(s) => s,
            None => return,
        };
        let mut batch = Batch::new();
        s.props(game.ox, game.oy, &mut batch);
        if batch.triangle_count() == 0 {
            return;
        }
        self.verts.clear();
        push_batch(&batch, &mut self.verts);
        gpu.draw_dynamic(&self.verts);
    }
}
