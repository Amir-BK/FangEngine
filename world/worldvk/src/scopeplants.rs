// scopeplants - the plants of the ground as a rifle scope shows them (docs/design/forest.md, "Through a rifle scope"). Without a scope they end 39 to
// 84 m from the eye (plants.rs), and the ground is bare just where a scope looks. Here every chunk out to RIM has its plants in a batch
// of its own, and how many of them stand, and how wide the blades of grass are, goes by how far off they look (plant.vert with FAR).
//
// One looks into a scope 0.2 s after the tap, and 440 m of meadow take seconds to make. So it is made ahead: from the moment on that somebody on
// foot has a gun with a scope in hand, PER_FRAME chunks a frame, those in front first, which are there by the time the scope is up. That is a count
// and not a time, so that a replay has the same pictures. A chunk that comes while one looks grows out of the ground.

use fang::math::{exp2, log2, Vec3};
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::{push_batch, TreeInstance, Vertex};
use worldlib::game::Game;
use worldlib::groundcover::{self, Plant, DRY, FIRST_CROWN, GRASS, KINDS, MEADOW, PEBBLE, TURF};

use crate::plants::{record, tile_of, RANKS, SIDE, TILES};
use crate::trees;

// Renderer units (3 m). RIM, BLADES and LEAVES are plant.vert's too.
const RIM: f32 = 146.0; // the last plants: as far as the chunks are built with everything (main.rs DEFAULT_DETAIL)
const BLADES: [f32; 2] = [7.0, 1.5]; // the grass: how far off it may look before it thins out, and how fast it does
const LEAVES: [f32; 2] = [12.0, 1.0]; // all else
const ROUGH: [f32; 2] = [6.0, 10.0]; // while a tile goes from looking this far off to that its plants change to the shapes of fewer triangles, a class of ranks at a time
const OVER: f32 = 1.5; // a tuft reaches so far over its tile's edge at most, as wide as the shader may draw it
const PER_FRAME: usize = 2; // chunks, 0.4 to 0.6 ms each: some 400 frames for all of them, once a gun with a scope comes to hand
const CONE: f32 = 0.2; // the ones in front: so far to either side for each unit away, which is more than the least magnification shows
const GROW: f32 = 0.4; // seconds in which a late chunk's plants come up
const KEEP: f32 = 60.0; // seconds for which all is kept when the gun is put away

// The plants of one kind in a chunk's batch, tile by tile, and by rank within a tile, the highest first.
struct Kind {
    kind: usize,
    first: u32,
    upto: [[u16; RANKS]; TILES], // how many of a tile have a rank of 16 k or more
}

// The plants of one chunk.
struct Stand {
    live: bool,
    cx: i32,
    cy: i32,
    epoch: u32,
    made: u32, // Chunk::made: plants of an earlier build are made again, and drawn until then
    grown: f32, // 0 to 1
    batch: Option<MeshId>,
    span: [[f32; 2]; TILES], // from the lowest foot to the highest tip, renderer units; the other way round where nothing grows
    whole: [f32; 2], // the same for all of the chunk
    kinds: Vec<Kind>,
}

pub struct ScopePlants {
    fine: [MeshId; KINDS], // plants.rs's shapes
    rough: [Option<MeshId>; KINDS], // those of fewer triangles, of the kinds that have one
    order: Vec<(i32, i32)>, // the chunks some of which is nearer than RIM wherever in its own the camera is, the nearest first
    stands: Vec<Stand>,     // by world slot
    live: Vec<usize>,       // indices into `stands`
    unused: f32,            // seconds since such a gun was in hand
    list: Vec<Plant>,
    records: Vec<TreeInstance>,
    ends: Vec<u32>, // while sorting: where in `records` the plants of a kind, tile and class of ranks go
}

// The lowest class of ranks (16 of 256 each) some of which still stand so far off: `d` from the eye, which looks like `looks`. RANKS: none.
fn lowest(d: f32, looks: f32, thin: [f32; 2]) -> usize {
    let r = (1.0 - exp2(thin[1] * log2(thin[0] / looks.max(thin[0])))).max((d / RIM - 0.82) / 0.18);
    if r >= 1.0 {
        RANKS
    } else {
        (r.max(0.0) * (RANKS as f32)) as usize
    }
}

fn of_blades(kind: usize) -> bool {
    kind == TURF || kind == GRASS || kind == MEADOW || kind == DRY
}

impl ScopePlants {
    // `fine`: the shapes of plants.rs.
    pub fn new(gpu: &mut Gpu, game: &Game, fine: [MeshId; KINDS]) -> Result<ScopePlants, String> {
        let mut rough: [Option<MeshId>; KINDS] = [None; KINDS];
        let mut verts: Vec<Vertex> = Vec::new();
        for k in 0..KINDS {
            if let Some(shape) = groundcover::far_template(k) {
                verts.clear();
                push_batch(&shape, &mut verts);
                rough[k] = Some(gpu.upload_mesh(&verts)?);
            }
        }
        let mut order: Vec<(i32, i32)> = Vec::new();
        let most = RIM * 0.1;
        let span = most as i32 + 2;
        for dy in -span..(span + 1) {
            for dx in -span..(span + 1) {
                let (gx, gy) = ((dx.abs() - 1).max(0) as f32, (dy.abs() - 1).max(0) as f32);
                if gx * gx + gy * gy < most * most {
                    order.push((dx, dy));
                }
            }
        }
        order.sort_by_key(|&(dx, dy)| dx * dx + dy * dy);
        let mut stands: Vec<Stand> = Vec::new();
        for _i in 0..game.world.slots.len() {
            stands.push(Stand { live: false, cx: 0, cy: 0, epoch: 0, made: 0, grown: 1.0, batch: None, span: [[0.0; 2]; TILES], whole: [0.0; 2], kinds: Vec::new() });
        }
        Ok(ScopePlants { fine: fine, rough: rough, order: order, stands: stands, live: Vec::new(), unused: 0.0, list: Vec::new(), records: Vec::new(), ends: Vec::new() })
    }

    fn release(&mut self, gpu: &mut Gpu, i: usize) {
        if let Some(m) = self.stands[i].batch {
            gpu.release_mesh(m);
            self.stands[i].batch = None;
        }
        if self.stands[i].live {
            self.stands[i].live = false;
            if let Some(pos) = self.live.iter().position(|&x| x == i) {
                self.live.swap_remove(pos);
            }
        }
    }

    // Before begin_frame, for every frame that is not one drawn again: makes what a scope will show while a gun with one is in hand. `ahead` is where the
    // camera looks, `dt` the game's seconds since the last frame. `fill`: the host builds the whole view at once.
    pub fn update(&mut self, gpu: &mut Gpu, game: &Game, ahead: Vec3, dt: f32, fill: bool) -> Result<(), String> {
        let (at_hand, shown) = game.survival.as_ref().map_or((false, false), |s| (s.scope_at_hand(), s.scope_shown()));
        self.unused = if at_hand || shown { 0.0 } else { (self.unused + dt).min(KEEP) };
        if self.unused >= KEEP {
            for _n in 0..8 {
                if let Some(&i) = self.live.last() {
                    self.release(gpu, i);
                }
            }
            return Ok(());
        }
        let far = RIM * 0.1 + 3.0;
        let mut idx = 0;
        while idx < self.live.len() {
            let i = self.live[idx];
            let r = &mut self.stands[i];
            let s = &game.world.slots[i];
            let (dx, dy) = ((r.cx - game.ccx) as f32, (r.cy - game.ccy) as f32);
            if !s.live || s.cx != r.cx || s.cy != r.cy || !s.detail || r.epoch != game.world.epoch || dx * dx + dy * dy > far * far {
                self.release(gpu, i);
            } else {
                r.grown = (r.grown + dt / GROW).min(1.0);
                idx += 1;
            }
        }
        if !at_hand && !shown {
            return Ok(());
        }
        // the nearest chunks that lack their plants: of those in front, and of all
        let level = (ahead.x * ahead.x + ahead.z * ahead.z).sqrt();
        let (fx, fz) = if level > 0.01 { (ahead.x / level, ahead.z / level) } else { (0.0, 0.0) };
        let most = if fill { self.order.len() } else { PER_FRAME };
        let mut front: Vec<usize> = Vec::new();
        let mut round: Vec<usize> = Vec::new();
        for &(dx, dy) in self.order.iter() {
            if front.len() >= most {
                break;
            }
            let i = match game.world.get(game.ccx + dx, game.ccy + dy) {
                Some(i) => i,
                None => continue,
            };
            if !game.world.slots[i].detail || (self.stands[i].live && self.stands[i].made == game.world.slots[i].made) {
                continue;
            }
            let (x, z) = ((dx * 10) as f32 + 5.0 - game.cam_pos.x, (dy * 10) as f32 + 5.0 - game.cam_pos.z);
            let along = x * fx + z * fz;
            if along > -7.1 && (x * fz - z * fx).abs() < along.max(0.0) * CONE + 7.1 {
                front.push(i);
            } else if round.len() < most {
                round.push(i);
            }
        }
        for n in 0..(front.len() + round.len()).min(most) {
            let i = if n < front.len() { front[n] } else { round[n - front.len()] };
            self.make(gpu, game, i, if shown && !fill { 0.0 } else { 1.0 })?;
        }
        Ok(())
    }

    // `grown`: how far its plants have come up, if the chunk had none.
    fn make(&mut self, gpu: &mut Gpu, game: &Game, i: usize, grown: f32) -> Result<(), String> {
        let had = self.stands[i].live;
        self.release(gpu, i); // those of the chunk as it was
        let ch = &game.world.slots[i];
        groundcover::cover(&game.world.seed, &game.world.pal, ch, game.world.organic, &mut self.list);
        groundcover::crowns(&game.world.seed, &game.world.pal, ch, &mut self.list); // appends
        worldlib::hedge::leaves(&game.world.pal, ch, &mut self.list); // and so does this
        worldlib::beds::plants(&game.world.pal, ch, &mut self.list); // and this
        let place = |p: &Plant| ((p.kind as usize) * TILES + tile_of(p.x, p.y)) * RANKS + RANKS - 1 - (p.rank >> 4) as usize;
        self.ends.clear();
        self.ends.resize(KINDS * TILES * RANKS + 1, 0);
        let mut span = [[1.0e9f32, -1.0e9f32]; TILES];
        for p in self.list.iter() {
            self.ends[place(p) + 1] += 1;
            let t = tile_of(p.x, p.y);
            let (h, size) = (p.h as f32 * 0.01, p.size as f32 * 0.01);
            span[t] = [span[t][0].min(if p.kind as usize >= FIRST_CROWN { h - size } else { h }), span[t][1].max(h + 1.3 * size)];
        }
        let mut whole = span[0];
        for t in 1..TILES {
            whole = [whole[0].min(span[t][0]), whole[1].max(span[t][1])];
        }
        for k in 1..self.ends.len() {
            self.ends[k] += self.ends[k - 1];
        }
        self.records.clear();
        self.records.resize(self.list.len(), TreeInstance { pos: [0; 4], tint: [0; 4] });
        for p in self.list.iter() {
            let k = place(p);
            self.records[self.ends[k] as usize] = record(p);
            self.ends[k] += 1; // in the end where those of `k` end
        }
        let s = &mut self.stands[i];
        *s = Stand { live: true, cx: ch.cx, cy: ch.cy, epoch: game.world.epoch, made: ch.made, grown: if had { s.grown } else { grown }, batch: None, span: span, whole: whole, kinds: std::mem::replace(&mut s.kinds, Vec::new()) };
        s.kinds.clear();
        let mut first = 0;
        for k in 0..KINDS {
            let mut kind = Kind { kind: k, first: first, upto: [[0; RANKS]; TILES] };
            for t in 0..TILES {
                let at = first;
                for n in 0..RANKS {
                    first = self.ends[(k * TILES + t) * RANKS + n];
                    kind.upto[t][RANKS - 1 - n] = (first - at) as u16;
                }
            }
            if first > kind.first {
                s.kinds.push(kind);
            }
        }
        self.live.push(i);
        if !self.records.is_empty() {
            self.stands[i].batch = Some(gpu.upload_trees(&self.records, Vec3::new(5.0, 0.0, 5.0), 0.0)?); // (draw looks for itself what is in view)
        }
        Ok(())
    }

    // Instead of PlantField::draw while one looks through a scope.
    pub fn draw(&self, gpu: &mut Gpu, game: &Game) {
        let time = (game.seconds - (game.seconds / 3600.0).floor() * 3600.0) as f32; // the wind's clock
        let sight = trees::sight(game);
        let side = 10.0 / (SIDE as f32);
        for &(dx, dy) in self.order.iter() {
            let i = match game.world.get(game.ccx + dx, game.ccy + dy) {
                Some(i) => i,
                None => continue,
            };
            let s = &self.stands[i];
            let batch = match s.batch {
                Some(m) => m,
                None => continue,
            };
            let offset = Vec3::new((dx * 10) as f32, 0.0, (dy * 10) as f32);
            let half = 0.5 * (s.whole[1] - s.whole[0]);
            if !gpu.box_in_view(offset + Vec3::new(5.0, s.whole[0] + half, 5.0), Vec3::new(5.0 + OVER, half, 5.0 + OVER)) {
                continue;
            }
            // which tiles are in view, from which class of ranks on their plants stand (the blades, all else), and from which on in their full shape
            let mut from = [[RANKS; 2]; TILES];
            let mut full = [0usize; TILES];
            let mut any = false;
            for t in 0..TILES {
                let (low, high) = (s.span[t][0], s.span[t][1]);
                if low > high {
                    continue;
                }
                let half = 0.5 * (high - low);
                let mid = offset + Vec3::new(((t % SIDE) as f32 + 0.5) * side, low + half, ((t / SIDE) as f32 + 0.5) * side);
                let to = mid - game.cam_pos;
                let d = Vec3::new((to.x.abs() - 0.5 * side).max(0.0), (to.y.abs() - half).max(0.0), (to.z.abs() - 0.5 * side).max(0.0)).length();
                let looks = d * sight;
                if d < RIM && gpu.box_in_view(mid, Vec3::new(0.5 * side + OVER, half, 0.5 * side + OVER)) {
                    from[t] = [lowest(d, looks, BLADES), lowest(d, looks, LEAVES)];
                    full[t] = (((looks - ROUGH[0]) / (ROUGH[1] - ROUGH[0])).max(0.0).min(1.0) * (RANKS as f32)) as usize;
                    any = true;
                }
            }
            if !any {
                continue;
            }
            for k in s.kinds.iter() {
                let blades = of_blades(k.kind);
                for shape in [Some(self.fine[k.kind]), self.rough[k.kind]] {
                    let shape = match shape {
                        Some(m) => m,
                        None => continue,
                    };
                    let mut runs = [(0u32, 0u32); TILES];
                    let mut n = 0;
                    let mut first = k.first;
                    for t in 0..TILES {
                        // of the plants that stand the first ones have the full shape
                        let upto = |class: usize| if class < RANKS { k.upto[t][class] as u32 } else { 0 };
                        let class = from[t][if blades { 0 } else { 1 }];
                        let fine = upto(if self.rough[k.kind].is_some() { class.max(full[t]) } else { class });
                        let (at, count) = if shape == self.fine[k.kind] { (first, fine) } else { (first + fine, upto(class) - fine) };
                        if count > 0 {
                            if n > 0 && runs[n - 1].0 + runs[n - 1].1 == at {
                                runs[n - 1].1 += count;
                            } else {
                                runs[n] = (at, count);
                                n += 1;
                            }
                        }
                        first += upto(0);
                    }
                    if n > 0 {
                        gpu.draw_plants_far(shape, batch, offset, time, if blades { sight } else { -sight }, s.grown, k.kind != PEBBLE, &runs[..n]);
                    }
                }
            }
        }
    }
}
