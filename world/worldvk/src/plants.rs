// plants - the ground cover and the leaf sprays of the richer look on the GPU: for every chunk near the camera a batch of instance
// records for each kind of plant, made from the chunk as it is (worldlib's groundcover.rs), a couple of chunks a frame, before the
// camera is close enough to see them; drawn with fangvk's plant pipeline, which shrinks them away with distance and sways them.

use fang::math::Vec3;
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_batch, TreeInstance, Vertex};
use worldlib::game::Game;
use worldlib::groundcover::{self, Plant, FIRST_CROWN, KINDS, PEBBLE};

// Renderer units (3 m): where the last plants of the ground have shrunk away (60 m), and the leaves of the crowns (84 m).
const END_GROUND: f32 = 20.0;
const END_CROWN: f32 = 28.0;
const AHEAD: f64 = 800.0; // game units beyond the farthest plant drawn at which a chunk's plants are made
const HIGH: f64 = 4000.0; // game units above the ground from which nothing is drawn or made
const PER_FRAME: usize = 2;

#[derive(Clone, Copy)]
struct Resident {
    live: bool,
    cx: i32,
    cy: i32,
    epoch: u32,
    made: u32, // Chunk::made: plants of an earlier build are made again, and drawn until then
    batch: [Option<MeshId>; KINDS],
}

pub struct PlantField {
    shapes: [MeshId; KINDS],
    slots: Vec<Resident>, // by world slot
    list: Vec<Plant>,
    records: Vec<TreeInstance>,
}

// The distance (game units) from (x, y) to the nearest point of chunk (cx, cy).
fn reach(x: f64, y: f64, cx: i32, cy: i32) -> f64 {
    let x0 = (cx as f64) * 1000.0;
    let y0 = (cy as f64) * 1000.0;
    let dx = (x0 - x).max(x - x0 - 1000.0).max(0.0);
    let dy = (y0 - y).max(y - y0 - 1000.0).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

// A position in the chunk (game units) as plant.vert reads it.
fn across(v: f64) -> u16 {
    (((v * 0.01 + 3.0) / 16.0) * 65535.0 + 0.5).max(0.0).min(65535.0) as u16
}

fn record(p: &Plant) -> TreeInstance {
    TreeInstance { pos: [across(p.x), (p.h + 0.5).max(0.0).min(65535.0) as u16, across(p.y), ((p.turn as u16) << 8) | (p.rank as u16)], tint: [p.col.r, p.col.g, p.col.b, p.size] }
}

impl PlantField {
    pub fn new(gpu: &mut Gpu, game: &Game) -> Result<PlantField, String> {
        let mut shapes = [0 as MeshId; KINDS];
        let mut verts: Vec<Vertex> = Vec::new();
        for k in 0..KINDS {
            verts.clear();
            push_batch(&groundcover::template(k), &mut verts);
            shapes[k] = gpu.upload_mesh(&verts)?;
        }
        let empty = Resident { live: false, cx: 0, cy: 0, epoch: 0, made: 0, batch: [None; KINDS] };
        Ok(PlantField { shapes: shapes, slots: vec![empty; game.world.slots.len()], list: Vec::new(), records: Vec::new() })
    }

    fn release(&mut self, gpu: &mut Gpu, i: usize) {
        for k in 0..KINDS {
            if let Some(m) = self.slots[i].batch[k] {
                gpu.release_mesh(m);
                self.slots[i].batch[k] = None;
            }
        }
        self.slots[i].live = false;
    }

    // Before begin_frame: drops the plants of chunks that are gone or far, and makes those of the nearest chunks that lack them.
    pub fn update(&mut self, gpu: &mut Gpu, game: &Game) -> Result<(), String> {
        let x = game.ox + (game.cam_pos.x as f64) * 100.0;
        let y = game.oy + (game.cam_pos.z as f64) * 100.0;
        let above = (game.cam_pos.y as f64) * 100.0 - game.world.surface(x, y);
        let far = (END_CROWN as f64) * 100.0 + AHEAD;
        for i in 0..self.slots.len() {
            let r = self.slots[i];
            if !r.live {
                continue;
            }
            let s = &game.world.slots[i];
            if !s.live || s.cx != r.cx || s.cy != r.cy || !s.detail || r.epoch != game.world.epoch || reach(x, y, r.cx, r.cy) > far + 1000.0 {
                self.release(gpu, i);
            }
        }
        if above > HIGH {
            return Ok(());
        }
        let span = (far / 1000.0).ceil() as i32;
        for _n in 0..PER_FRAME {
            let mut best = far;
            let mut found: Option<usize> = None;
            for dy in -span..(span + 1) {
                for dx in -span..(span + 1) {
                    let cx = game.ccx + dx;
                    let cy = game.ccy + dy;
                    let d = reach(x, y, cx, cy);
                    if d > best {
                        continue;
                    }
                    if let Some(i) = game.world.get(cx, cy) {
                        if (!self.slots[i].live || self.slots[i].made != game.world.slots[i].made) && game.world.slots[i].detail {
                            best = d;
                            found = Some(i);
                        }
                    }
                }
            }
            match found {
                Some(i) => self.make(gpu, game, i)?,
                None => break,
            }
        }
        Ok(())
    }

    fn make(&mut self, gpu: &mut Gpu, game: &Game, i: usize) -> Result<(), String> {
        self.release(gpu, i); // those of the chunk as it was
        let ch = &game.world.slots[i];
        groundcover::cover(&game.world.seed, &game.world.pal, ch, game.world.organic, &mut self.list);
        groundcover::crowns(&game.world.seed, &game.world.pal, ch, &mut self.list); // appends
        self.slots[i] = Resident { live: true, cx: ch.cx, cy: ch.cy, epoch: game.world.epoch, made: ch.made, batch: [None; KINDS] };
        for k in 0..KINDS {
            self.records.clear();
            let mut lo = 1.0e18f64;
            let mut hi = -1.0e18f64;
            for p in self.list.iter() {
                if p.kind as usize == k {
                    self.records.push(record(p));
                    lo = lo.min(p.h);
                    hi = hi.max(p.h);
                }
            }
            if self.records.is_empty() {
                continue;
            }
            let mid = ((lo + hi) * 0.005) as f32;
            let half = ((hi - lo) * 0.005) as f32 + 1.0;
            let center = Vec3::new(5.0, mid, 5.0);
            let radius = (2.0 * 6.0 * 6.0 + half * half).sqrt();
            self.slots[i].batch[k] = Some(gpu.upload_trees(&self.records, center, radius)?);
        }
        Ok(())
    }

    pub fn draw(&self, gpu: &mut Gpu, game: &Game) {
        let x = game.ox + (game.cam_pos.x as f64) * 100.0;
        let y = game.oy + (game.cam_pos.z as f64) * 100.0;
        if (game.cam_pos.y as f64) * 100.0 - game.world.surface(x, y) > HIGH {
            return;
        }
        let time = (game.seconds - (game.seconds / 3600.0).floor() * 3600.0) as f32; // the wind's clock
        for i in 0..self.slots.len() {
            let r = &self.slots[i];
            if !r.live {
                continue;
            }
            let d = reach(x, y, r.cx, r.cy);
            let offset = Vec3::new(((r.cx - game.ccx) * 10) as f32, 0.0, ((r.cy - game.ccy) * 10) as f32);
            for k in 0..KINDS {
                let end = if k < FIRST_CROWN { END_GROUND } else { END_CROWN };
                if d > (end as f64) * 100.0 {
                    continue;
                }
                if let Some(m) = r.batch[k] {
                    gpu.draw_plants(self.shapes[k], m, offset, time, end, k != PEBBLE, u32::MAX);
                }
            }
        }
    }
}
