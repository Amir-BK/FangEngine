// held - what survival draws with triangles of its own, Survival::props: things on the ground, the weapon in the figure's hand,
// the muzzle flash and the marks (worldlib's survive_held.rs builds those), and the doors (doors.rs; the software renderer draws the same batch). Owner:
// the fight slice. Called after the zombies; nothing happens without survival.

use fang::batch::Batch;
use fang::math::Vec3;
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_batch, Vertex};
use worldlib::game::Game;
use worldlib::wildlife::{self, Animal};

pub struct Held {
    pub animals: Vec<Animal>, // those of a picture's scene (skyscene.rs)
    verts: Vec<Vertex>,
    block_mesh: Option<MeshId>,
    block_key: (u64, u64, i32, i32, i32, i32), // (stamp, wear_hash, ccx, ccy, near_x, near_y)
    block_key_valid: bool,
    block_batch: Batch,
}

impl Held {
    pub fn new() -> Held {
        Held { animals: Vec::new(), verts: Vec::new(), block_mesh: None, block_key: (0, 0, 0, 0, 0, 0), block_key_valid: false, block_batch: Batch::new() }
    }

    // The black round a scope, before all that it hides, which is not shaded then (`draw` has it again, behind itself).
    pub fn ring(&mut self, gpu: &mut Gpu, game: &Game) {
        if let Some(s) = game.survival.as_ref().filter(|s| s.scope_shown()) {
            let mut batch = Batch::new();
            s.scope_props(game.ox, game.oy, &mut batch);
            self.verts.clear();
            push_batch(&batch, &mut self.verts);
            gpu.draw_dynamic(&self.verts);
        }
    }

    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game) {
        let mut batch = Batch::new();
        match &game.survival {
            Some(s) => s.props(game.ox, game.oy, &mut batch),
            None => match &game.led {
                // (a shared world: nothing is in anybody's hands yet)
                Some(l) => {
                    l.shelves.draw(game.ch.x, game.ch.y, game.ox, game.oy, l.target.as_ref(), &mut batch);
                    l.splinters.debris.draw(game.ox, game.oy, &mut batch);
                }
                None => {
                    if let Some(m) = self.block_mesh.take() {
                        gpu.release_mesh(m);
                    }
                    self.block_key_valid = false;
                    return;
                }
            },
        }
        wildlife::draw_all(&self.animals, game.ox, game.oy, &mut batch);
        game.world.draw_doors(game.cam.x, game.cam.y, game.ox, game.oy, &mut batch);
        if game.world.blocks.any() {
            let mut wear: u64 = 0xcbf2_9ce4_8422_2325;
            for b in game.world.blocks.list.iter() {
                wear = (wear ^ b.left.to_bits()).wrapping_mul(0x0100_0000_01b3);
            }
            let near_x = (game.cam.x / 300.0).floor() as i32;
            let near_y = (game.cam.y / 300.0).floor() as i32;
            let key = (game.world.blocks.stamp, wear, game.ccx, game.ccy, near_x, near_y);
            if !self.block_key_valid || self.block_key != key {
                if let Some(m) = self.block_mesh.take() {
                    gpu.release_mesh(m);
                }
                self.block_batch = Batch::new();
                game.world.blocks.draw(game.cam.x, game.cam.y, game.ox, game.oy, &mut self.block_batch);
                if self.block_batch.triangle_count() > 0 {
                    self.verts.clear();
                    push_batch(&self.block_batch, &mut self.verts);
                    match gpu.upload_mesh(&self.verts) {
                        Ok(m) => {
                            self.block_mesh = Some(m);
                            self.block_key = key;
                            self.block_key_valid = true;
                        }
                        Err(_) => {
                            self.block_key_valid = false;
                            gpu.draw_dynamic(&self.verts);
                        }
                    }
                } else {
                    self.block_key = key;
                    self.block_key_valid = true;
                }
            }
            if let Some(m) = self.block_mesh {
                gpu.draw_mesh(m, Vec3::ZERO);
            }
        } else if let Some(m) = self.block_mesh.take() {
            gpu.release_mesh(m);
            self.block_key_valid = false;
        }
        if batch.triangle_count() == 0 {
            return;
        }
        self.verts.clear();
        push_batch(&batch, &mut self.verts);
        gpu.draw_dynamic(&self.verts);
    }
}
