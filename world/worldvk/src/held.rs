// held - what survival draws with triangles of its own, Survival::props: things on the ground, the weapon in the figure's hand,
// the muzzle flash and the marks (worldlib's survive_held.rs builds those), and the doors (doors.rs; the software renderer draws the same batch). Owner:
// the fight slice. Called after the zombies; nothing happens without survival.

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
        let mut batch = Batch::new();
        match &game.survival {
            Some(s) => s.props(game.ox, game.oy, &mut batch),
            None => match &game.led {
                // (a shared world: nothing is in anybody's hands yet)
                Some(l) => l.shelves.draw(game.ch.x, game.ch.y, game.ox, game.oy, l.target.as_ref(), &mut batch),
                None => return,
            },
        }
        game.world.draw_doors(game.cam.x, game.cam.y, game.ox, game.oy, &mut batch);
        game.world.blocks.draw(game.cam.x, game.cam.y, game.ox, game.oy, &mut batch);
        if batch.triangle_count() == 0 {
            return;
        }
        self.verts.clear();
        push_batch(&batch, &mut self.verts);
        gpu.draw_dynamic(&self.verts);
    }
}
