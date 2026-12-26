// afardraw - the vehicles of worldlib's afar.rs on the GPU: the cars of a chunk, its bicycles, a boat or an aircraft that stands beyond those that
// cardraw.rs and the others draw. Each patch is one mesh in its chunk's coordinates, made when it comes into the list and let go when it has left
// it. Where its chunk is there it is drawn like the chunk, else as landmarks.rs draws the towers, with the distant things' depth. And the others'
// cars, bicycles and boats that roll out there, each frame anew.

use fang::camera::Camera;
use fang::math::{Mat4, Vec3};
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_skinned, TreeInstance, Vertex, VERTEX_BYTES};
use worldlib::afar::{Afar, Far, Meshes, BIKES_SEEN, CARS_SEEN};
use worldlib::farmap::Layer;
use worldlib::fleet::{BIKE, BOAT, CAR};
use worldlib::game::Game;

use crate::fail;
use crate::onlinefleet::{near, KEPT_FREE};
use crate::trees::chunk_drawn;

const PIECES: usize = 24; // the most made in a frame; one that a near keeper lets go of is the nearest, so it is among them

struct Piece {
    mark: u64, // afar::Patch::mark
    cx: i32,
    cy: i32,
    mesh: MeshId,
    record: MeshId, // the highest place in it and how far the far ground is above one (tree.vert's landmark mode)
}

pub struct AfarDraw {
    afar: Afar,
    meshes: Meshes,
    made: Vec<Piece>, // in the order of `mark`
    missing: Vec<(f64, usize)>,
    verts: Vec<Vertex>,
    skin_mats: Vec<Mat4>,
    skin_posed: Vec<Vec3>,
}

impl AfarDraw {
    pub fn new() -> AfarDraw {
        AfarDraw { afar: Afar::new(), meshes: Meshes::new(), made: Vec::new(), missing: Vec::new(), verts: Vec::new(), skin_mats: Vec::new(), skin_posed: Vec::new() }
    }

    // Between frames, once the vehicles near by have been moved. `may_make` as TreeField::update has it.
    pub fn update(&mut self, gpu: &mut Gpu, game: &mut Game, layer: &Layer, fill: bool, may_make: &mut bool) {
        self.afar.update(game, fill, may_make);
        let mut wanted: Vec<(u64, usize)> = self.afar.patches.iter().enumerate().map(|(i, p)| (p.mark, i)).collect();
        wanted.sort();
        // both lists are in the order of the marks
        let mut kept: Vec<Piece> = Vec::with_capacity(wanted.len());
        self.missing.clear();
        let mut k = 0;
        for p in self.made.drain(..) {
            while k < wanted.len() && wanted[k].0 < p.mark {
                self.missing.push((0.0, wanted[k].1));
                k += 1;
            }
            if k < wanted.len() && wanted[k].0 == p.mark {
                k += 1;
                kept.push(p);
            } else {
                gpu.release_mesh(p.mesh);
                gpu.release_mesh(p.record);
            }
        }
        while k < wanted.len() {
            self.missing.push((0.0, wanted[k].1));
            k += 1;
        }
        self.made = kept;
        if self.missing.len() == 0 {
            return;
        }
        for m in self.missing.iter_mut() {
            let p = &self.afar.patches[m.1];
            let (dx, dy) = ((p.cx as f64 + 0.5) * 1000.0 - game.cam.x, (p.cy as f64 + 0.5) * 1000.0 - game.cam.y);
            m.0 = dx * dx + dy * dy;
        }
        self.missing.sort_by(|a, b| a.0.total_cmp(&b.0));
        for i in 0..self.missing.len().min(if fill { usize::MAX } else { PIECES }) {
            self.make(gpu, game, layer, self.missing[i].1);
        }
        self.made.sort_by_key(|p| p.mark);
    }

    fn make(&mut self, gpu: &mut Gpu, game: &Game, layer: &Layer, patch: usize) {
        let p = &self.afar.patches[patch];
        let (ox, oy) = (p.cx as f64 * 1000.0, p.cy as f64 * 1000.0);
        let (mut floor, mut rise) = (0.0f64, 0.0f64);
        self.verts.clear();
        for f in self.afar.list[p.first..(p.first + p.count)].iter() {
            let (mats, posed, verts) = (&mut self.skin_mats, &mut self.skin_posed, &mut self.verts);
            self.meshes.parts(game, f, ox, oy, &mut |mesh, bones, model| push_skinned(mesh, bones, model, mats, posed, verts));
            floor = floor.max(f.at[2]);
            if let Some(g) = layer.ground_at(f.at[0], f.at[1]) {
                rise = rise.max(g.h - f.at[2]);
            }
        }
        let at = [TreeInstance { pos: [rise.ceil().min(65535.0) as u16, 0, floor.min(65535.0) as u16, 0], tint: [0, 0, 0, 0] }];
        match (gpu.upload_mesh(&self.verts), gpu.upload_trees(&at, Vec3::ZERO, 0.0)) {
            (Ok(m), Ok(r)) => self.made.push(Piece { mark: p.mark, cx: p.cx, cy: p.cy, mesh: m, record: r }),
            (Err(e), _) => fail("cannot upload a distant vehicle", e),
            (_, Err(e)) => fail("cannot upload a distant vehicle", e),
        }
    }

    pub fn draw(&self, gpu: &mut Gpu, game: &Game, ring: f32) {
        for p in self.made.iter() {
            let off = Vec3::new((((p.cx as f64) * 1000.0 - game.ox) * 0.01) as f32, 0.0, (((p.cy as f64) * 1000.0 - game.oy) * 0.01) as f32);
            if chunk_drawn(game, p.cx, p.cy) {
                gpu.draw_mesh(p.mesh, off);
            } else {
                gpu.draw_landmark(p.mesh, p.record, off, ring);
            }
        }
    }

    // The others' that roll beyond the chunks that onlinefleet.rs and boatdraw.rs draw them in. The far ground may be a little above one, as it may be
    // above what stands there: it is drawn as much nearer to the eye as tree.vert's landmark mode takes for the depth, and as much smaller, which
    // looks the same.
    pub fn draw_rolling(&mut self, gpu: &mut Gpu, game: &Game, layer: Option<&Layer>, camera: &Camera) {
        let led = match &game.led {
            Some(l) => l,
            None => return,
        };
        for v in led.convoy.rolling.iter() {
            let seen = if v.kind == BIKE { BIKES_SEEN } else { CARS_SEEN };
            let (dx, dy) = (v.x - game.cam.x, v.y - game.cam.y);
            if (v.kind != CAR && v.kind != BIKE && v.kind != BOAT) || near(game, v.x, v.y) || dx * dx + dy * dy > seen * seen {
                continue;
            }
            let to = Vec3::new(((v.x - game.ox) * 0.01) as f32, (v.z * 0.01) as f32, ((v.y - game.oy) * 0.01) as f32) - camera.position;
            if to.dot(camera.forward()) < 0.0 {
                continue;
            }
            let mut k = 1.0f32;
            if !chunk_drawn(game, (v.x / 1000.0).floor() as i32, (v.y / 1000.0).floor() as i32) {
                let rise = layer.and_then(|l| l.ground_at(v.x, v.y)).map_or(0.0, |g| ((g.h - v.z) * 0.01) as f32);
                if rise > 0.0 {
                    k = (1.0 + (rise + 0.1) / to.y.min(-0.001)).max(0.85);
                }
            }
            let eye = camera.position;
            let nearer = Mat4::translation(eye).mul(&Mat4::scaling(k)).mul(&Mat4::translation(Vec3::ZERO - eye));
            let f = Far { kind: v.kind, looks: if v.kind == CAR { v.looks } else { [v.looks[0], 0, v.looks[2]] }, at: [v.x, v.y, v.z], angle: v.angle, pitch: v.pitch as f32, roll: v.roll as f32, plane: None };
            self.verts.clear();
            let (mats, posed, verts) = (&mut self.skin_mats, &mut self.skin_posed, &mut self.verts);
            self.meshes.parts(game, &f, game.ox, game.oy, &mut |mesh, bones, model| push_skinned(mesh, bones, &nearer.mul(model), mats, posed, verts));
            if self.verts.len() * VERTEX_BYTES + KEPT_FREE <= gpu.dynamic_free() {
                gpu.draw_dynamic(&self.verts);
            }
        }
    }
}
