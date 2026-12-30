// plants - the ground cover and the leaf sprays of the richer look on the GPU: for every chunk near the camera a batch of instance
// records for each kind of plant, made from the chunk as it is (worldlib's groundcover.rs), a couple of chunks a frame, before the
// camera is close enough to see them; drawn with fangvk's plant pipeline, which shrinks them away with distance and sways them. What a rifle
// scope shows is scopeplants.rs's.

use crate::offline;
use fang::math::Vec3;
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_batch, TreeInstance, Vertex};
use worldlib::game::Game;
use worldlib::groundcover::{self, Plant, FIRST_CROWN, KINDS, PEBBLE, SHRUB, TURF};

// Renderer units (3 m): where the last plants of the ground have shrunk away (114 m), the leaves of the crowns (84 m), and the turf (114 m).
const END_GROUND: f32 = 38.0;
const END_CROWN: f32 = 28.0;
const END_TURF: f32 = 38.0;
const LOD_FAR: f32 = 11.0; // switch grass kinds to 1-tri slivers from 33 m out
pub const RANKS: usize = 16;
const AHEAD: f64 = 800.0; // game units beyond the farthest plant drawn at which a chunk's plants are made
const HIGH: f64 = 4000.0; // game units above the ground from which nothing is drawn or made
const PER_FRAME: usize = 1; // a chunk's turf makes this 0.3 ms, 0.8 at the worst
pub const SIDE: usize = 4; // the turf of a chunk is drawn in SIDE x SIDE tiles, each only as far as it is seen
pub const TILES: usize = SIDE * SIDE;

#[derive(Clone, Copy)]
struct Resident {
    live: bool,
    cx: i32,
    cy: i32,
    epoch: u32,
    made: u32, // Chunk::made: plants of an earlier build are made again, and drawn until then
    trod: usize, // how many of its shrubs were flat when these were uploaded (Chunk::trod)
    batch: [Option<MeshId>; KINDS],
    turf: [[u32; RANKS]; TILES], // the same for each tile of the turf, counted from the tile's first
    span: [[f32; 2]; TILES], // the lowest and the highest foot there, renderer units
    upto: [[u32; RANKS]; KINDS], // how many plants have a rank of 16 k or more: a batch has the last to go first
}

// The tile of the turf at (x, y) of a chunk, game units.
pub fn tile_of(x: f64, y: f64) -> usize {
    let side = 1000.0 / (SIDE as f64);
    let i = ((x / side).max(0.0) as usize).min(SIDE - 1);
    let j = ((y / side).max(0.0) as usize).min(SIDE - 1);
    j * SIDE + i
}

// Which entry of a list by rank holds how many plants still stand `d` units from the eye and farther. plant.vert: one of rank r (0 to 1) is
// gone at 0.55 + 0.45 r of the end.
fn standing(d: f32, end: f32) -> usize {
    ((((d / end - 0.55) / 0.45).max(0.0).min(0.999)) * (RANKS as f32)) as usize
}

// How far from the eye the last plants of a kind go.
fn end_of(kind: usize, farther: f32) -> f32 {
    farther * if kind == TURF {
        END_TURF
    } else if kind == SHRUB || kind >= FIRST_CROWN {
        END_CROWN
    } else {
        END_GROUND
    }
}

pub struct PlantField {
    pub shapes: [MeshId; KINDS],
    far_shapes: [Option<MeshId>; KINDS],
    slots: Vec<Resident>, // by world slot
    live: Vec<usize>,     // indices into `slots` that are currently live
    list: Vec<Plant>,
    shrubs: Vec<Vec<Plant>>, // by world slot: its shrubs, those that go flat (worldlib's brush.rs) taken out as they do
    records: Vec<TreeInstance>,
    ranked: Vec<Vec<TreeInstance>>, // the same by rank, on their way there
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

pub fn record(p: &Plant) -> TreeInstance {
    TreeInstance { pos: [across(p.x), (p.h + 0.5).max(0.0).min(65535.0) as u16, across(p.y), ((p.turn as u16) << 8) | (p.rank as u16)], tint: [p.col.r, p.col.g, p.col.b, p.size] }
}

impl PlantField {
    pub fn new(gpu: &mut Gpu, game: &Game) -> Result<PlantField, String> {
        let mut shapes = [0 as MeshId; KINDS];
        let mut far_shapes: [Option<MeshId>; KINDS] = [None; KINDS];
        let mut verts: Vec<Vertex> = Vec::new();
        for k in 0..KINDS {
            verts.clear();
            push_batch(&groundcover::template(k), &mut verts);
            shapes[k] = gpu.upload_mesh(&verts)?;
            if let Some(shape) = groundcover::far_template(k) {
                verts.clear();
                push_batch(&shape, &mut verts);
                far_shapes[k] = Some(gpu.upload_mesh(&verts)?);
            }
        }
        let empty = Resident { live: false, cx: 0, cy: 0, epoch: 0, made: 0, trod: 0, batch: [None; KINDS], turf: [[0; RANKS]; TILES], span: [[0.0; 2]; TILES], upto: [[0; RANKS]; KINDS] };
        Ok(PlantField { shapes: shapes, far_shapes: far_shapes, slots: vec![empty; game.world.slots.len()], live: Vec::new(), list: Vec::new(), shrubs: vec![Vec::new(); game.world.slots.len()], records: Vec::new(), ranked: vec![Vec::new(); RANKS * TILES] })
    }

    fn release(&mut self, gpu: &mut Gpu, i: usize) {
        for k in 0..KINDS {
            if let Some(m) = self.slots[i].batch[k] {
                gpu.release_mesh(m);
                self.slots[i].batch[k] = None;
            }
        }
        if self.slots[i].live {
            self.slots[i].live = false;
            if let Some(pos) = self.live.iter().position(|&x| x == i) {
                self.live.swap_remove(pos);
            }
        }
    }

    // Before begin_frame: drops the plants of chunks that are gone or far, and makes those of the nearest chunks that lack them.
    pub fn update(&mut self, gpu: &mut Gpu, game: &Game) -> Result<(), String> {
        let x = game.ox + (game.cam_pos.x as f64) * 100.0;
        let y = game.oy + (game.cam_pos.z as f64) * 100.0;
        let above = (game.cam_pos.y as f64) * 100.0 - game.world.surface(x, y);
        let farther = offline::farther(game);
        let far = (END_GROUND.max(END_CROWN) as f64) * 100.0 * (farther as f64) + AHEAD;
        let high = HIGH * (farther as f64);
        let mut idx = 0;
        while idx < self.live.len() {
            let i = self.live[idx];
            let r = self.slots[i];
            let s = &game.world.slots[i];
            if !s.live || s.cx != r.cx || s.cy != r.cy || !s.detail || r.epoch != game.world.epoch || reach(x, y, r.cx, r.cy) > far + 1000.0 {
                self.release(gpu, i);
            } else {
                if s.trod.len() != r.trod && r.made == s.made {
                    self.trodden(gpu, game, i)?;
                }
                idx += 1;
            }
        }
        if above > high {
            return Ok(());
        }
        let span = (far / 1000.0).ceil() as i32;
        for _n in 0..(if offline::on() { usize::MAX } else { PER_FRAME }) {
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

    // Some of the shrubs of the chunk in slot i have gone flat: the others are uploaded again.
    fn trodden(&mut self, gpu: &mut Gpu, game: &Game, i: usize) -> Result<(), String> {
        let trod = &game.world.slots[i].trod;
        self.slots[i].trod = trod.len();
        self.shrubs[i].retain(|p| !trod.iter().any(|t| (t.0 - p.x).abs() < 0.01 && (t.1 - p.y).abs() < 0.01));
        if let Some(m) = self.slots[i].batch[SHRUB] {
            gpu.release_mesh(m);
            self.slots[i].batch[SHRUB] = None;
        }
        self.list.clear();
        self.list.extend_from_slice(&self.shrubs[i]);
        self.load(gpu, i, SHRUB)
    }

    fn make(&mut self, gpu: &mut Gpu, game: &Game, i: usize) -> Result<(), String> {
        self.release(gpu, i); // those of the chunk as it was
        let ch = &game.world.slots[i];
        groundcover::cover(&game.world.seed, &game.world.pal, ch, game.world.organic, &mut self.list);
        groundcover::crowns(&game.world.seed, &game.world.pal, ch, &mut self.list); // appends
        worldlib::hedge::leaves(&game.world.pal, ch, &mut self.list); // and so does this
        worldlib::beds::plants(&game.world.pal, ch, &mut self.list); // and this
        self.slots[i] = Resident { live: true, cx: ch.cx, cy: ch.cy, epoch: game.world.epoch, made: ch.made, trod: ch.trod.len(), batch: [None; KINDS], turf: [[0; RANKS]; TILES], span: [[0.0; 2]; TILES], upto: [[0; RANKS]; KINDS] };
        self.live.push(i);
        self.shrubs[i].clear();
        self.shrubs[i].extend(self.list.iter().filter(|p| p.kind as usize == SHRUB));
        for k in 0..KINDS {
            self.load(gpu, i, k)?;
        }
        Ok(())
    }

    // Uploads the plants of kind `k` on the list as those of slot i.
    fn load(&mut self, gpu: &mut Gpu, i: usize, k: usize) -> Result<(), String> {
        {
            self.records.clear();
            let mut lo = 1.0e18f64;
            let mut hi = -1.0e18f64;
            // by rank, the highest first, so that a chunk some way off draws only the part of its plants that still stands
            // (the turf tile by tile, and by rank within a tile)
            for n in 0..self.ranked.len() {
                self.ranked[n].clear();
            }
            let mut span = [[1.0e9f32, -1.0e9f32]; TILES];
            for p in self.list.iter() {
                if p.kind as usize == k {
                    let t = if k == TURF { tile_of(p.x, p.y) } else { 0 };
                    self.ranked[t * RANKS + (p.rank >> 4) as usize].push(record(p));
                    lo = lo.min(p.h);
                    hi = hi.max(p.h);
                    span[t] = [span[t][0].min(p.h as f32 * 0.01), span[t][1].max(p.h as f32 * 0.01)];
                }
            }
            for t in 0..(if k == TURF { TILES } else { 1 }) {
                let first = self.records.len();
                for n in 0..RANKS {
                    let r = RANKS - 1 - n;
                    self.records.extend_from_slice(&self.ranked[t * RANKS + r]);
                    let sofar = (self.records.len() - first) as u32;
                    if k == TURF {
                        self.slots[i].turf[t][r] = sofar;
                    } else {
                        self.slots[i].upto[k][r] = sofar;
                    }
                }
            }
            if k == TURF {
                self.slots[i].span = span;
            }
            if self.records.is_empty() {
                return Ok(());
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
        let farther = offline::farther(game);
        if (game.cam_pos.y as f64) * 100.0 - game.world.surface(x, y) > HIGH * (farther as f64) {
            return;
        }
        let time = (game.seconds - (game.seconds / 3600.0).floor() * 3600.0) as f32; // the wind's clock
        for &i in self.live.iter() {
            let r = &self.slots[i];
            let d = reach(x, y, r.cx, r.cy);
            let offset = Vec3::new(((r.cx - game.ccx) * 10) as f32, 0.0, ((r.cy - game.ccy) * 10) as f32);
            for k in 0..KINDS {
                let end = end_of(k, farther);
                if d > (end as f64) * 100.0 {
                    continue;
                }
                if let Some(m) = r.batch[k] {
                    if k != TURF {
                        let shape = if (d * 0.01) as f32 >= LOD_FAR {
                            self.far_shapes[k].unwrap_or(self.shapes[k])
                        } else {
                            self.shapes[k]
                        };
                        gpu.draw_plants(shape, m, offset, time, end, k != PEBBLE, 0, r.upto[k][standing((d * 0.01) as f32, end)], None);
                        continue;
                    }
                    let side = 10.0 / (SIDE as f32);
                    let mut first = 0;
                    for t in 0..TILES {
                        let all = r.turf[t][0];
                        if all > 0 {
                            let (low, high) = (r.span[t][0], r.span[t][1] + 0.2);
                            let mid = Vec3::new(((t % SIDE) as f32 + 0.5) * side, (low + high) * 0.5, ((t / SIDE) as f32 + 0.5) * side);
                            // the eye to the nearest point of the tile's box
                            let to = mid + offset - game.cam_pos;
                            let near = Vec3::new((to.x.abs() - 0.5 * side).max(0.0), (to.y.abs() - 0.5 * (high - low)).max(0.0), (to.z.abs() - 0.5 * side).max(0.0)).length();
                            if near < end {
                                let half = 0.5 * (high - low);
                                let radius = (0.5 * side * side + half * half).sqrt() + 0.4;
                                let shape = if near >= LOD_FAR {
                                    self.far_shapes[k].unwrap_or(self.shapes[k])
                                } else {
                                    self.shapes[k]
                                };
                                gpu.draw_plants(shape, m, offset, time, end, true, first, r.turf[t][standing(near, end)], Some((mid, radius)));
                            }
                        }
                        first += all;
                    }
                }
            }
        }
    }
}
