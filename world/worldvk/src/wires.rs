// worldvk::wires - the wires of the power grid (worldgen's power.rs, which says where each hangs; docs/design/power.md). The chunks never draw
// them: they are drawn here at every distance, by one pass (Gpu::draw_wires), so nothing appears where the chunks end. The meshes are made once, a
// pair for each square of the island that has spans (near and far: the far one has fewer segments), and only the squares near the camera are
// looked at in a frame. A parted wire hangs from its stands to the ground and trails over it.

use fang::math::Vec3;
use fangvk::gpu::{Gpu, MeshId};
use fangvk::mesh::Vertex;
use worldgen::basins::land;
use worldgen::hash::Seed;
use worldgen::power::{Power, Span, DOWN};
use worldlib::game::Game;

use crate::fail;

const CELL: f64 = 20000.0; // a square's side, game units (600 m)
const FAR: f32 = 1000.0; // renderer units (3 km): tree.vert's WIRE_GONE
const COARSE: f32 = 100.0; // renderer units (300 m): a square farther off than this is drawn with its fewer segments
const LONG: f64 = 3000.0; // a span longer than this is one of the pylons'
const PHASE: u8 = 12; // radii, tenths of a game unit: a 110 kV line's three wires ...
const EARTH: u8 = 8; // ... the earth wire over them
const POLE: u8 = 7; // and a 10 kV line's
const FALLEN: usize = 14; // segments of a parted end, near and far alike: its drop would move where the meshes change over
const ALUMINIUM: [u8; 3] = [84, 86, 90]; // dark and weathered
const STEEL: [u8; 3] = [70, 70, 72]; // the earth wire

#[derive(Clone, Copy)]
struct Square {
    near: MeshId,
    far: MeshId,
    mid: Vec3, // the middle of its wires from its corner, renderer units
    radius: f32,
}

#[derive(Clone)]
struct Mesh {
    verts: Vec<Vertex>,
    index: Vec<u32>,
}

impl Mesh {
    // A wire through `points` (game units; z the height) as a ribbon that tree.vert gives its width: two corners for every point.
    fn line(&mut self, points: &[[f64; 3]], x0: f64, y0: f64, radius: u8, c: [u8; 3]) {
        let n = points.len();
        if n < 2 {
            return;
        }
        for i in 0..n {
            let (a, b) = (points[if i > 0 { i - 1 } else { 0 }], points[if i + 1 < n { i + 1 } else { n - 1 }]);
            let along = Vec3::new((b[0] - a[0]) as f32, (b[2] - a[2]) as f32, (b[1] - a[1]) as f32).normalized();
            let p = points[i];
            let at = Vec3::new(((p[0] - x0) * 0.01) as f32, (p[2] * 0.01) as f32, ((p[1] - y0) * 0.01) as f32);
            let mut v = Vertex::new(at, along, fang::color::Color::rgb(c[0], c[1], c[2]));
            v.color[3] = radius;
            self.verts.push(v);
            v.color[3] = radius | 128;
            self.verts.push(v);
            if i > 0 {
                let k = self.verts.len() as u32 - 4;
                // (both triangles of a segment begin with the same corner: the flat shading of the plain look takes the normal from it)
                self.index.extend_from_slice(&[k, k + 2, k + 3, k, k + 3, k + 1]);
            }
        }
    }
}

// Where a parted wire lies that was held at `h` and ran towards (dx, dy): down to the ground and on over it for `reach`.
fn hanging(seed: &Seed, h: [f64; 3], dx: f64, dy: f64, reach: f64, steps: usize, out: &mut Vec<[f64; 3]>) {
    out.clear();
    out.push(h);
    for i in 1..steps + 1 {
        let t = (i as f64) / (steps as f64);
        let bend = 40.0 * (t - 0.3).max(0.0) * worldgen::water::sin64(9.0 * t + h[0] * 0.001);
        let (x, y) = (h[0] + dx * reach * t - dy * bend, h[1] + dy * reach * t + dx * bend);
        let ground = land(seed, x, y).max(0.0) + 3.0;
        let fall = 1.0 - (t / 0.42).min(1.0);
        out.push([x, y, ground + (h[2] - ground).max(0.0) * fall * fall * fall]);
    }
}

// The wires of one span into `mesh`, a whole wire of each kind in `long` or `short` segments.
fn span(seed: &Seed, p: &Power, s: &Span, mesh: &mut Mesh, x0: f64, y0: f64, long: usize, short: usize, points: &mut Vec<[f64; 3]>) {
    let (a, b) = (&p.stands[s.a as usize], &p.stands[s.b as usize]);
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = (dx * dx + dy * dy).sqrt().max(1.0);
    let (dx, dy) = (dx / length, dy / length);
    let segments = if length > LONG { long } else { short };
    for w in 0..p.wires(s) {
        let (radius, c) = if !a.high_voltage() || !b.high_voltage() {
            (POLE, ALUMINIUM)
        } else if w == 3 {
            (EARTH, STEEL)
        } else {
            (PHASE, ALUMINIUM)
        };
        if s.parted & (1u8 << w) != 0 {
            let (from, to) = p.ends(s, w);
            let reach = if a.high_voltage() { (length * 0.35).min(2600.0) } else { (length * 0.45).min(760.0) };
            for (stand, h, way) in [(a, from, 1.0), (b, to, -1.0)] {
                if stand.fate != DOWN {
                    hanging(seed, h, dx * way, dy * way, reach, FALLEN, points);
                    mesh.line(points, x0, y0, radius, c);
                }
            }
            continue;
        }
        points.clear();
        for i in 0..segments + 1 {
            points.push(p.at(s, w, (i as f64) / (segments as f64)));
        }
        mesh.line(points, x0, y0, radius, c);
    }
}

pub struct Wires {
    made: Option<(u32, u32, bool)>, // the seed whose grid the squares are of
    grid: Vec<Option<Square>>,      // the squares from (x0, y0) on, `wide` to a row
    x0: i64,
    y0: i64,
    wide: i64,
}

impl Wires {
    pub fn new() -> Wires {
        Wires { made: None, grid: Vec::new(), x0: 0, y0: 0, wide: 0 }
    }

    fn drop_meshes(&mut self, gpu: &mut Gpu) {
        for s in self.grid.iter() {
            if let Some(s) = s {
                gpu.release_mesh(s.near);
                gpu.release_mesh(s.far);
            }
        }
        self.grid.clear();
        self.wide = 0;
        self.made = None;
    }

    fn make(&mut self, gpu: &mut Gpu, seed: &Seed, p: &Power) {
        let cell = |s: &Span| {
            let (a, b) = (&p.stands[s.a as usize], &p.stands[s.b as usize]);
            (((a.x + b.x) * 0.5 / CELL).floor() as i64, ((a.y + b.y) * 0.5 / CELL).floor() as i64)
        };
        let (mut x0, mut y0, mut x1, mut y1) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
        for s in p.spans.iter() {
            let (x, y) = cell(s);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        if x0 > x1 {
            return;
        }
        (self.x0, self.y0, self.wide) = (x0, y0, x1 - x0 + 1);
        let count = (self.wide * (y1 - y0 + 1)) as usize;
        let mut of: Vec<Vec<usize>> = vec![Vec::new(); count];
        for (i, s) in p.spans.iter().enumerate() {
            let (x, y) = cell(s);
            of[((y - y0) * self.wide + x - x0) as usize].push(i);
        }
        self.grid = vec![None; count];
        let mut points: Vec<[f64; 3]> = Vec::new();
        for k in 0..count {
            if of[k].is_empty() {
                continue;
            }
            let (cx, cy) = ((self.x0 + (k as i64) % self.wide) as f64 * CELL, (self.y0 + (k as i64) / self.wide) as f64 * CELL);
            let mut near = Mesh { verts: Vec::new(), index: Vec::new() };
            let mut far = near.clone();
            for &i in of[k].iter() {
                span(seed, p, &p.spans[i], &mut near, cx, cy, 20, 8, &mut points);
                span(seed, p, &p.spans[i], &mut far, cx, cy, 8, 3, &mut points);
            }
            if near.index.is_empty() {
                continue;
            }
            let upload = |gpu: &mut Gpu, m: &Mesh| match gpu.upload_shape(&m.verts, &m.index) {
                Ok(id) => id,
                Err(e) => fail("cannot upload the wires", e),
            };
            let (a, b) = (upload(gpu, &near), upload(gpu, &far));
            let (mid, radius) = gpu.mesh_sphere(a);
            self.grid[k] = Some(Square { near: a, far: b, mid: mid, radius: radius });
        }
    }

    // Between frames: makes the meshes of the world's grid once, and lets them go with the world.
    pub fn update(&mut self, gpu: &mut Gpu, game: &Game) {
        let seed = &game.world.seed;
        let grid = game.world.cache.laid(seed).and_then(|net| net.power.as_ref());
        let want = grid.map(|_p| (seed.sh, seed.island, seed.civic));
        if want == self.made {
            return;
        }
        self.drop_meshes(gpu);
        if let Some(p) = grid {
            self.make(gpu, seed, p);
            self.made = want;
        }
    }

    pub fn draw(&self, gpu: &mut Gpu, game: &Game) {
        if self.grid.is_empty() {
            return;
        }
        let rows = (self.grid.len() as i64) / self.wide;
        // (a square's wires reach a span's half length beyond it)
        let reach = (FAR as f64) * 100.0 + CELL;
        let cells = |at: f64, first: i64, n: i64| (((at - reach) / CELL).floor() as i64 - first).max(0)..(((at + reach) / CELL).floor() as i64 - first + 1).min(n);
        let (x, y) = (game.ox + (game.cam_pos.x as f64) * 100.0, game.oy + (game.cam_pos.z as f64) * 100.0);
        for j in cells(y, self.y0, rows) {
            for i in cells(x, self.x0, self.wide) {
                let s = match self.grid[(j * self.wide + i) as usize] {
                    Some(s) => s,
                    None => continue,
                };
                let off = Vec3::new(((((self.x0 + i) as f64) * CELL - game.ox) * 0.01) as f32, 0.0, ((((self.y0 + j) as f64) * CELL - game.oy) * 0.01) as f32);
                let away = (off + s.mid - game.cam_pos).length() - s.radius;
                if away > FAR {
                    continue;
                }
                gpu.draw_wires(if away > COARSE { s.far } else { s.near }, off, game.world.radius);
            }
        }
    }
}
