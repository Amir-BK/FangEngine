// clutterdraw - the meshes of what lies about in the open houses near the camera (worldlib's clutter.rs), one for each of the nearest
// few, about its lot's place, so that the renderer's origin may move without building it anew. A house's is built again when something
// that changes it does: boards, a broken wall, a piece of furniture, the loot that is laid in it. FANG_CLUTTER=0 draws none.

use fang::batch::Batch;
use fang::math::Vec3;
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_batch, Vertex};
use worldgen::hash::mix;
use worldlib::clutter::{self, Keep};
use worldlib::game::Game;
use worldlib::housewalk::HouseWalk;
use worldlib::shelves::{Shelves, Thing};

const REACH: f64 = 1200.0; // how near a house's footprint the camera is for its things to be drawn
const HOUSES: usize = 4; // and of how many houses at the most
const HOLD: f64 = 120.0; // one that is drawn stays until another is so much nearer

struct Kept {
    lot: (u64, u64),
    key: u32,
    mesh: Option<MeshId>,
    x: f64, // the lot's place, which the mesh is about
    y: f64,
}

pub struct ClutterDraw {
    on: bool,
    kept: Vec<Kept>,
    verts: Vec<Vertex>,
}

// The loot the game has, if it has any.
fn shelves(game: &Game) -> Option<&Shelves> {
    match &game.survival {
        Some(s) => Some(&s.loot.shelves),
        None => match &game.led {
            Some(l) => Some(&l.shelves),
            None => None,
        },
    }
}

// Changes when the loot of a house would be laid elsewhere.
fn loot_stamp(game: &Game, h: &HouseWalk) -> u32 {
    let mut n = mix(game.world.epoch, game.world.wiped);
    if let Some(s) = shelves(game) {
        if let Some(seed) = s.seed_of(&game.world, &h.spec) {
            n = mix(mix(n, seed), 1 + s.arms as u32 + ((s.round as u32) << 1) + ((s.shared as u32) << 2));
        }
    }
    n
}

// Where loot lies in a house, as it was laid: what has been taken keeps its place clear too, so that nothing appears where it was.
fn places(game: &Game, h: &HouseWalk) -> Vec<Keep> {
    let mut out: Vec<Keep> = Vec::new();
    let s = match shelves(game) {
        Some(s) => s,
        None => return out,
    };
    let (seed, (plan, pieces)) = match (s.seed_of(&game.world, &h.spec), clutter::of_house(&game.world, h)) {
        (Some(seed), Some(of)) => (seed, of),
        _ => return out,
    };
    let mut things: Vec<Thing> = Vec::new();
    s.laid(seed, h, plan, pieces, &mut things);
    s.keep_off(&things, &mut out);
    out
}

impl ClutterDraw {
    pub fn new() -> ClutterDraw {
        ClutterDraw { on: crate::settings::full("FANG_CLUTTER", true), kept: Vec::new(), verts: Vec::new() }
    }

    fn release(&mut self, gpu: &mut Gpu, n: usize) {
        if let Some(m) = self.kept.swap_remove(n).mesh {
            gpu.release_mesh(m);
        }
    }

    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game) {
        if !self.on || !game.world.pal.rich || !game.world.houses {
            while self.kept.len() > 0 {
                self.release(gpu, 0);
            }
            return;
        }
        let (cx, cy) = (game.cam.x, game.cam.y);
        let mut near = clutter::near(&game.world, cx, cy, REACH);
        for n in 0..near.len() {
            let h = &game.world.slots[near[n].1].open[near[n].2];
            let lot = (h.spec.lcx.to_bits(), h.spec.lcy.to_bits());
            if self.kept.iter().any(|k| k.lot == lot) {
                near[n].0 -= HOLD;
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(HOUSES);
        // those of houses left behind
        let mut n = 0;
        while n < self.kept.len() {
            let lot = self.kept[n].lot;
            if near.iter().any(|q| {
                let s = &game.world.slots[q.1].open[q.2].spec;
                (s.lcx.to_bits(), s.lcy.to_bits()) == lot
            }) {
                n += 1;
            } else {
                self.release(gpu, n);
            }
        }
        // at most one house is built in a frame, the nearest first
        for q in near.iter() {
            let h = &game.world.slots[q.1].open[q.2];
            let lot = (h.spec.lcx.to_bits(), h.spec.lcy.to_bits());
            let key = clutter::stamp(&game.world, h, loot_stamp(game, h));
            let had = self.kept.iter().position(|k| k.lot == lot);
            if had.map_or(false, |i| self.kept[i].key == key) {
                continue;
            }
            if let Some(i) = had {
                self.release(gpu, i);
            }
            let mut batch = Batch::new();
            if let Some((plan, pieces)) = clutter::of_house(&game.world, h) {
                clutter::build(&mut batch, &game.world.pal, h, plan, pieces, &places(game, h), h.spec.lcx, h.spec.lcy);
            }
            let mut mesh = None;
            if batch.triangle_count() > 0 {
                self.verts.clear();
                push_batch(&batch, &mut self.verts);
                mesh = gpu.upload_mesh(&self.verts).ok();
            }
            self.kept.push(Kept { lot: lot, key: key, mesh: mesh, x: h.spec.lcx, y: h.spec.lcy });
            break;
        }
        for k in self.kept.iter() {
            if let Some(m) = k.mesh {
                gpu.draw_mesh(m, Vec3::new(((k.x - game.ox) * 0.01) as f32, 0.0, ((k.y - game.oy) * 0.01) as f32));
            }
        }
    }
}
