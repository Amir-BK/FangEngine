// landmarks - the compounds, the station, the water towers and the sword memorial of an island with its own roads, seen from beyond the chunks.
//
// They are few, so each keeps its real shape on the GPU from the start: one mesh for each chunk it lies in (outposts::add, what the chunk
// itself draws), drawn where that chunk is not there. Nothing changes when the chunk comes. Without the island's own roads nothing here is
// made, and farhouses.rs draws the station's stand-in as before.

use fang::batch::Batch;
use fang::math::Vec3;
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_batch, Vertex};
use worldgen::outposts::Site;
use worldlib::chunk::LIFT_N;
use worldlib::farmap::Layer;
use worldlib::game::Game;
use worldlib::obstacle::Obstacle;
use worldlib::outposts;
use worldlib::shapes::SCALE;

// A mesh is drawn up to so many times its radius away: there it is some 6 pixels wide.
const FAR: f32 = 300.0;

struct Piece {
    mesh: MeshId,
    cx: i32,
    cy: i32,
    x: f64, // its site's middle and ground, game units
    y: f64,
    z: f64,
    radius: f32,
}

pub struct Landmarks {
    pieces: Vec<Piece>,
    made: Option<u32>, // World::epoch they were made in
}

impl Landmarks {
    pub fn new() -> Landmarks {
        Landmarks { pieces: Vec::new(), made: None }
    }

    // Before begin_frame: makes the meshes once for each world.
    pub fn update(&mut self, gpu: &mut Gpu, game: &Game) -> Result<(), String> {
        if self.made == Some(game.world.epoch) {
            return Ok(());
        }
        for p in self.pieces.iter() {
            gpu.release_mesh(p.mesh);
        }
        self.pieces.clear();
        self.made = Some(game.world.epoch);
        if !game.world.seed.laid() {
            return Ok(());
        }
        let mut verts: Vec<Vertex> = Vec::new();
        if let Some(net) = &game.world.cache.roads {
            for i in 0..net.sites.len() {
                let s: Site = net.sites[i].2;
                let reach = s.half + 800.0; // (outposts::add looks no farther)
                let (x0, x1) = (((s.x - reach) / 1000.0).floor() as i32, ((s.x + reach) / 1000.0).floor() as i32);
                let (y0, y1) = (((s.y - reach) / 1000.0).floor() as i32, ((s.y + reach) / 1000.0).floor() as i32);
                for cy in y0..y1 + 1 {
                    for cx in x0..x1 + 1 {
                        let mut b = Batch::new();
                        // (what is solid there is the chunk's business)
                        let mut solid: Vec<Obstacle> = Vec::new();
                        let mut lift = vec![0u8; LIFT_N * LIFT_N];
                        outposts::add(&mut b, &mut solid, &mut lift, s, &game.world.pal, cx, cy);
                        verts.clear();
                        push_batch(&b, &mut verts);
                        if verts.is_empty() {
                            continue;
                        }
                        let mut r = 0.0f32;
                        let first = verts[0].pos;
                        for v in verts.iter() {
                            let d = Vec3::new(v.pos[0] - first[0], v.pos[1] - first[1], v.pos[2] - first[2]);
                            r = r.max(d.length_sq());
                        }
                        let mesh = gpu.upload_mesh(&verts)?;
                        self.pieces.push(Piece { mesh: mesh, cx: cx, cy: cy, x: s.x, y: s.y, z: s.z, radius: r.sqrt() * 0.6 });
                    }
                }
            }
        }
        Ok(())
    }

    // After begin_frame, with the chunks. `far` is the far ground they stand on there.
    pub fn draw(&self, gpu: &mut Gpu, game: &Game, far: &Layer, eye: Vec3) {
        for p in self.pieces.iter() {
            let r = game.world.radius;
            if (p.cx - game.ccx).abs() <= r && (p.cy - game.ccy).abs() <= r && game.world.get(p.cx, p.cy).is_some() {
                continue;
            }
            let (x, z) = (((p.cx - game.ccx) * 10) as f32, ((p.cy - game.ccy) * 10) as f32);
            if (x - eye.x) * (x - eye.x) + (z - eye.z) * (z - eye.z) > FAR * FAR * p.radius * p.radius {
                continue;
            }
            let lift = match far.ground_at(p.x, p.y) {
                Some(g) => (g.h - p.z) * SCALE,
                None => continue,
            };
            gpu.draw_mesh(p.mesh, Vec3::new(x, lift as f32, z));
        }
    }
}
