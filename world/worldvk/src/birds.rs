// worldvk::birds - flocks of birds (FANG_VK_BIRDS=n, off by default), simulated on the GPU (fangvk/shaders/birds.comp) and drawn as
// flapping two-triangle shapes from the simulation's own buffer (birds.vert), so no bird ever passes through the CPU.
//
// Where they are: the world is cut into cells of 600 m, and a cell with a town in it (its centre) or else a lake has one flock, over
// that place: a pure function of the seed. The flocks nearest to the camera's cell are the ones that exist: there are 8 slots of
// n / 8 birds in the buffers; when the camera moves to another cell, a slot whose place has fallen behind is given to a nearer one
// (its birds are placed anew, by the shader, from the place's number). They are shown to 750 m and gone at 950 m (birds.vert), and
// a place is normally taken up or dropped farther out than that.
//
// A flock circles a point that goes round its place, over a flat floor: the highest ground of a 5 x 5 grid of points around it (an
// upper bound: the hills without the lakes' dip), so birds never enter a slope. The birds keep from the aircraft.
//
// Determinism: a step is one frame, with that frame's dt; nothing here reads a clock. The buffers are two, read one and written the
// other in turn, so a run with the same script gives the same birds on the same GPU. The cost is brute force: every bird tests
// every other bird of its flock, n * n / 8 pairs a frame (2 million at n = 4096, 34 million at the most n of 16384).

use fang::math::{cos, sin, Vec3};
use fangvk::compute::{BindId, BufferId, DrawerId};
use fangvk::gpu::Gpu;
use fangvk::spv;
use fangvk::sys::{VkVertexInputAttributeDescription, FORMAT_R32G32B32A32_SFLOAT};
use worldgen::hash::Seed;
use worldgen::relief;
use worldgen::roads::{floor_div, region_of, town_at, TownCache, OMT, OMT_F};
use worldgen::terrain::{altitude_at, hills_raw, spawn_mask, ALTITUDE_REACH, HILL_CAP, REACH};
use worldgen::zones::{lake_with, REGION};
use worldlib::game::Game;

use crate::fail;

pub const MAX_BIRDS: usize = 16384;
const FLOCKS: usize = 8;
const BIRD_BYTES: usize = 32;  // two vec4: position and wing phase, velocity and wing effort
const LOCAL_SIZE: u32 = 64;    // birds.comp's local_size_x
const PUSH_BYTES: usize = 64;  // birds.comp's push constants
const CELL: f64 = 20000.0;     // game units (600 m): at most one flock in each
const SEARCH: i32 = 3;         // cells each way round the camera's that are looked at for places
const KEEP: usize = 2;         // a flock stays while its place is among the FLOCKS + KEEP nearest (so that a slot is not traded to and fro)
const RADIUS: f32 = 17.0;      // of a flock, renderer units (3 m each)
const ORBIT: f32 = 16.0;       // the radius of the point's round
const TURN: f32 = 0.22;        // and how fast it goes (radians a second)
const LOW: f32 = 7.0;          // the height band over the floor
const HIGH: f32 = 30.0;
const PLANE_RADIUS: f32 = 18.0;  // birds keep this far from the aircraft
const BOUND: f32 = 70.0;         // the sphere round a flock's place that holds its birds, for culling
const DRAW_WITHIN: f32 = 400.0;  // flocks whose place is farther (renderer units, on the ground) are not drawn
const MAX_DT: f32 = 0.05;        // a long frame is a short step

#[derive(Clone, Copy)]
struct Flock {
    live: bool,
    cell: (i32, i32),
    x: f64, // the place, game units
    y: f64,
    floor: f64,
    seed: u32,
    time: f32,  // seconds of steps since it was placed
    fresh: bool, // the next step places the birds
}

const NO_FLOCK: Flock = Flock { live: false, cell: (0, 0), x: 0.0, y: 0.0, floor: 0.0, seed: 0, time: 0.0, fresh: false };

#[derive(Clone, Copy)]
struct Site {
    cell: (i32, i32),
    x: f64,
    y: f64,
    far: f64, // squared distance from the middle of the camera's cell
}

pub struct Birds {
    total: usize,
    per: usize, // birds in a slot (the last used slot may have fewer)
    slots: usize,
    buffers: [BufferId; 2],
    binds: [BindId; 2], // [0] reads buffers[0] and writes buffers[1], [1] the reverse
    drawer: DrawerId,
    current: usize, // the buffer that holds the latest step
    flocks: [Flock; FLOCKS],
    sh: u32,
    relief: bool,
    island: u32,
    at: (i32, i32), // the camera's cell when the places were chosen
    chosen: bool,
    placed: u64, // flocks placed (for the report)
    steps: u64,
}

fn mix(a: u32, b: u32) -> u32 {
    let mut h = a ^ b.wrapping_mul(0x9e3779b1);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846ca68b);
    h ^ (h >> 16)
}

// The number of a place: of the seed and the cell.
fn place_number(sh: u32, cell: (i32, i32)) -> u32 {
    mix(mix(sh, cell.0 as u32), cell.1 as u32)
}

fn push_u32(out: &mut [u8; PUSH_BYTES], at: usize, v: u32) {
    for k in 0..4 {
        out[at * 4 + k] = ((v >> (8 * (k as u32))) & 255) as u8;
    }
}

fn push_f32(out: &mut [u8; PUSH_BYTES], at: usize, v: f32) {
    push_u32(out, at, v.to_bits());
}

fn same_cell(a: (i32, i32), b: (i32, i32)) -> bool {
    a.0 == b.0 && a.1 == b.1
}

fn in_cell(cell: (i32, i32), x: f64, y: f64) -> bool {
    (x / CELL).floor() as i32 == cell.0 && (y / CELL).floor() as i32 == cell.1
}

// The place of a cell, if it has one: the centre of a town in it, else one of the lakes in it (which one is the seed's choice).
fn site_in(seed: &Seed, cell: (i32, i32)) -> Option<(f64, f64)> {
    let x0 = (cell.0 as f64) * CELL;
    let y0 = (cell.1 as f64) * CELL;
    let x1 = x0 + CELL;
    let y1 = y0 + CELL;
    for ry in region_of(floor_div(y0 as i32, OMT))..(region_of(floor_div(y1 as i32, OMT)) + 1) {
        for rx in region_of(floor_div(x0 as i32, OMT))..(region_of(floor_div(x1 as i32, OMT)) + 1) {
            let t = town_at(seed, rx, ry);
            if t.ok {
                let x = (t.cx as f64) * OMT_F;
                let y = (t.cy as f64) * OMT_F;
                if in_cell(cell, x, y) {
                    return Some((x, y));
                }
            }
        }
    }
    let mut lakes: Vec<(f64, f64)> = Vec::new();
    let mut towns = TownCache::new();
    for ry in ((y0 / REGION).floor() as i32)..((y1 / REGION).ceil() as i32) {
        for rx in ((x0 / REGION).floor() as i32)..((x1 / REGION).ceil() as i32) {
            if let Some(l) = lake_with(seed, &mut towns, rx, ry) {
                if in_cell(cell, l.x, l.y) {
                    lakes.push((l.x, l.y));
                }
            }
        }
    }
    if lakes.is_empty() {
        return None;
    }
    Some(lakes[(place_number(seed.sh, cell) as usize) % lakes.len()])
}

// An upper bound of the ground round a place, game units: the altitude and the hills (without the dip towards water) and the mountain
// layer, the highest of 5 x 5 points over 240 m.
fn floor_at(seed: &Seed, x: f64, y: f64) -> f64 {
    let mut top = 0.0f64;
    for j in 0..5 {
        for i in 0..5 {
            let px = x + ((i - 2) as f64) * 2000.0;
            let py = y + ((j - 2) as f64) * 2000.0;
            let mask = spawn_mask(px, py);
            let mut h = altitude_at(seed, px, py, ALTITUDE_REACH) + hills_raw(seed.sh, px, py, 0.0, 1.0).min(HILL_CAP * REACH) * mask;
            if seed.relief {
                h += relief::height(seed, px, py);
            }
            top = top.max(h);
        }
    }
    top
}

impl Birds {
    // Makes the buffers and the pipelines for `n` birds (at most MAX_BIRDS).
    pub fn new(gpu: &mut Gpu, n: usize) -> Birds {
        let total = n.max(1).min(MAX_BIRDS);
        let per = ((total + FLOCKS - 1) / FLOCKS).max(64);
        let slots = (total + per - 1) / per;
        let bytes = (slots * per * BIRD_BYTES) as u64;
        let look_on = gpu.look_on();
        let c = &mut gpu.compute;
        let mut buffers = [0usize; 2];
        for k in 0..2 {
            buffers[k] = match c.storage_create(bytes) {
                Ok(b) => b,
                Err(e) => fail("birds", e),
            };
        }
        let pass = match c.pass_create(&spv::BIRDS_COMP, 2, PUSH_BYTES, LOCAL_SIZE) {
            Ok(p) => p,
            Err(e) => fail("birds", e),
        };
        let mut binds = [0usize; 2];
        for k in 0..2 {
            binds[k] = match c.bind_create(pass, &[buffers[k], buffers[1 - k]]) {
                Ok(b) => b,
                Err(e) => fail("birds", e),
            };
        }
        let attributes: [VkVertexInputAttributeDescription; 2] = [
            VkVertexInputAttributeDescription { location: 0, binding: 0, format: FORMAT_R32G32B32A32_SFLOAT, offset: 0 },
            VkVertexInputAttributeDescription { location: 1, binding: 0, format: FORMAT_R32G32B32A32_SFLOAT, offset: 16 },
        ];
        let frag: &[u32] = if look_on { &spv::LOOK_BIRDS_FRAG } else { &spv::BIRDS_FRAG };
        let drawer = match c.drawer_create(&spv::BIRDS_VERT, frag, BIRD_BYTES as u32, &attributes) {
            Ok(d) => d,
            Err(e) => fail("birds", e),
        };
        let (groups, local) = c.limits();
        eprintln!("worldvk: birds: {} in {} flocks of up to {}, simulated on the GPU (the device allows {} work groups a dispatch, {} invocations a group)", total, slots, per, groups, local);
        Birds { total: total, per: per, slots: slots, buffers: buffers, binds: binds, drawer: drawer, current: 0, flocks: [NO_FLOCK; FLOCKS], sh: 0, relief: false, island: 0, at: (0, 0), chosen: false, placed: 0, steps: 0 }
    }

    // The camera's place on the ground, game units.
    fn camera(game: &Game) -> (f64, f64) {
        (game.ox + (game.cam_pos.x as f64) * 100.0, game.oy + (game.cam_pos.z as f64) * 100.0)
    }

    // Gives the slots to the places nearest the camera's cell.
    fn choose(&mut self, seed: &Seed, cell: (i32, i32)) {
        let mx = (cell.0 as f64 + 0.5) * CELL;
        let my = (cell.1 as f64 + 0.5) * CELL;
        let mut sites: Vec<Site> = Vec::new();
        for dy in -SEARCH..(SEARCH + 1) {
            for dx in -SEARCH..(SEARCH + 1) {
                let c = (cell.0 + dx, cell.1 + dy);
                if let Some((x, y)) = site_in(seed, c) {
                    let far = (x - mx) * (x - mx) + (y - my) * (y - my);
                    // kept sorted, nearest first; the cells are visited in a fixed order, so ties are too
                    let mut k = sites.len();
                    while k > 0 && sites[k - 1].far > far {
                        k -= 1;
                    }
                    sites.insert(k, Site { cell: c, x: x, y: y, far: far });
                }
            }
        }
        for i in 0..self.slots {
            if !self.flocks[i].live {
                continue;
            }
            let mut held = false;
            for k in 0..sites.len().min(self.slots + KEEP) {
                if same_cell(sites[k].cell, self.flocks[i].cell) {
                    held = true;
                }
            }
            self.flocks[i].live = held;
        }
        for k in 0..sites.len().min(self.slots) {
            let s = sites[k];
            let mut held = false;
            for i in 0..self.slots {
                if self.flocks[i].live && same_cell(self.flocks[i].cell, s.cell) {
                    held = true;
                }
            }
            if held {
                continue;
            }
            for i in 0..self.slots {
                if !self.flocks[i].live {
                    let floor = floor_at(seed, s.x, s.y);
                    self.flocks[i] = Flock { live: true, cell: s.cell, x: s.x, y: s.y, floor: floor, seed: place_number(seed.sh, s.cell), time: 0.0, fresh: true };
                    self.placed += 1;
                    break;
                }
            }
        }
    }

    // Once a frame, before begin_frame: the places for the camera, and one step of `dt` seconds of every flock, queued for the GPU.
    pub fn update(&mut self, gpu: &mut Gpu, game: &Game, dt: f32) {
        let seed = game.world.seed;
        if !self.chosen || seed.sh != self.sh || seed.relief != self.relief || seed.island != self.island {
            for i in 0..FLOCKS {
                self.flocks[i].live = false;
            }
            self.sh = seed.sh;
            self.relief = seed.relief;
            self.island = seed.island;
            self.chosen = false;
        }
        let (px, py) = Birds::camera(game);
        let cell = ((px / CELL).floor() as i32, (py / CELL).floor() as i32);
        if !self.chosen || !same_cell(cell, self.at) {
            self.choose(&seed, cell);
            self.at = cell;
            self.chosen = true;
        }
        let dt = dt.max(0.0).min(MAX_DT);
        // the aircraft, in game units (x, y, height)
        let mut plane: Option<(f64, f64, f64)> = None;
        if let Some(f) = game.flight.as_ref() {
            if f.placed {
                plane = Some(f.pos_game());
            }
        }
        for i in 0..self.slots {
            let mut f = self.flocks[i];
            if !f.live {
                continue;
            }
            let count = self.per.min(self.total - i * self.per) as u32;
            f.time += dt;
            let start = ((f.seed & 1023) as f32) * 0.00614;
            let turn = if f.seed & 1024 == 0 { TURN } else { -TURN };
            let a = start + f.time * turn;
            let mut p = [0u8; PUSH_BYTES];
            push_u32(&mut p, 0, (i * self.per) as u32);
            push_u32(&mut p, 1, count);
            push_u32(&mut p, 2, if f.fresh { 1 } else { 0 });
            push_u32(&mut p, 3, f.seed);
            push_f32(&mut p, 4, dt);
            push_f32(&mut p, 5, f.time);
            push_f32(&mut p, 6, LOW);
            push_f32(&mut p, 7, HIGH);
            if let Some((x, y, z)) = plane {
                push_f32(&mut p, 8, ((x - f.x) * 0.01) as f32);
                push_f32(&mut p, 9, ((z - f.floor) * 0.01) as f32);
                push_f32(&mut p, 10, ((y - f.y) * 0.01) as f32);
                push_f32(&mut p, 11, PLANE_RADIUS);
            }
            push_f32(&mut p, 12, ORBIT * cos(a));
            push_f32(&mut p, 13, 15.0 + 4.0 * sin(f.time * 0.17 + start));
            push_f32(&mut p, 14, ORBIT * sin(a));
            push_f32(&mut p, 15, RADIUS);
            if let Err(e) = gpu.compute.dispatch(self.binds[self.current], &p, (count + LOCAL_SIZE - 1) / LOCAL_SIZE) {
                fail("birds", e);
            }
            f.fresh = false;
            self.flocks[i] = f;
        }
        // every live flock was written into the other buffer: that one is the latest
        self.current = 1 - self.current;
        self.steps += 1;
    }

    // Inside the frame, after the opaque scenery: one instanced draw for each flock near enough.
    pub fn draw(&self, gpu: &mut Gpu, game: &Game) {
        for i in 0..self.slots {
            let f = self.flocks[i];
            if !f.live {
                continue;
            }
            let offset = Vec3::new(((f.x - game.ox) * 0.01) as f32, (f.floor * 0.01) as f32, ((f.y - game.oy) * 0.01) as f32);
            let dx = offset.x - game.cam_pos.x;
            let dz = offset.z - game.cam_pos.z;
            if dx * dx + dz * dz > DRAW_WITHIN * DRAW_WITHIN {
                continue;
            }
            let count = self.per.min(self.total - i * self.per) as u32;
            gpu.draw_instances(self.drawer, self.buffers[self.current], (i * self.per) as u32, count, 6, offset, BOUND);
        }
    }

    pub fn report(&self) {
        eprintln!("worldvk: birds: {} steps, {} flocks placed", self.steps, self.placed);
    }
}
