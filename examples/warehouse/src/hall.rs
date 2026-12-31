// The warehouse: its walls, roof, windows and lamps put together here, everything that stands in it from the baked models.
// Metres; x to the right, y up, the open dock door at -z. The west wall (-x) has the windows the sun comes through.
use fang::math::{cos, sin, Vec3};
use fangray::model::{Material, Model};
use fangray::tracer::{Light, Place, Scene, Sky, View};

const W: f32 = 8.0; // half the width
const L: f32 = 12.0; // half the length
const EAVE: f32 = 6.2;
const RIDGE: f32 = 7.8;
const SILL: f32 = 2.6; // up to here the walls are painted blocks, above it steel sheet

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

struct Hall {
    dir: String,
    small: bool,
    names: Vec<String>,
    scene: Scene,
}

impl Hall {
    fn read(&self, name: &str) -> Result<Model, String> {
        let mut m = Model::load(&format!("{}/{}.fmdl", self.dir, name))?;
        if self.small {
            m.halve();
        }
        Ok(m)
    }

    fn model(&mut self, name: &str) -> Result<usize, String> {
        if let Some(i) = self.names.iter().position(|n| n == name) {
            return Ok(i);
        }
        let m = self.read(name)?;
        self.names.push(name.to_string());
        self.scene.models.push(m);
        Ok(self.names.len() - 1)
    }

    // Puts a model with its foot at a place, turned by degrees (0 as it was made, more turns left).
    fn put(&mut self, name: &str, x: f32, y: f32, z: f32, turn: f32) -> Result<(), String> {
        let model = self.model(name)?;
        let a = turn.to_radians();
        let (s, c) = (sin(a), cos(a));
        self.scene.places.push(Place { model, rows: [c, 0.0, s, x, 0.0, 1.0, 0.0, y, -s, 0.0, c, z] });
        Ok(())
    }

    // A wheel laid flat (made standing, its axle along z, middle at height r): its middle at x, z and its axle's middle at y.
    fn lay(&mut self, name: &str, x: f32, y: f32, z: f32, r: f32, turn: f32) -> Result<(), String> {
        let model = self.model(name)?;
        let a = turn.to_radians();
        let (s, c) = (sin(a), cos(a));
        self.scene.places.push(Place { model, rows: [c, -s, 0.0, x + s * r, 0.0, 0.0, 1.0, y, -s, -c, 0.0, z + c * r] });
        Ok(())
    }
}

// A flat wall from a corner along two unit directions, with rectangular holes [x0, y0, x1, y1] in it.
#[allow(clippy::too_many_arguments)]
fn panel(m: &mut Model, o: Vec3, u: Vec3, w: Vec3, wide: f32, high: f32, holes: &[[f32; 4]], mat: u32, tile: f32) {
    let (mut xs, mut ys) = (vec![0.0, wide], vec![0.0, high]);
    for h in holes {
        xs.extend([h[0], h[2]]);
        ys.extend([h[1], h[3]]);
    }
    for c in [&mut xs, &mut ys] {
        c.sort_by(|a, b| a.total_cmp(b));
        c.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    }
    for i in 1..xs.len() {
        for j in 1..ys.len() {
            let (x, y) = ((xs[i - 1] + xs[i]) * 0.5, (ys[j - 1] + ys[j]) * 0.5);
            if holes.iter().any(|h| x > h[0] && x < h[2] && y > h[1] && y < h[3]) {
                continue;
            }
            m.face(o + u * xs[i - 1] + w * ys[j - 1], u * (xs[i] - xs[i - 1]), w * (ys[j] - ys[j - 1]), mat, tile, [xs[i - 1] / tile, -ys[j - 1] / tile]);
        }
    }
}

// A beam of rolled steel from a to b; up: the way its web stands.
fn beam(m: &mut Model, a: Vec3, b: Vec3, up: Vec3, high: f32, wide: f32, mat: u32) {
    let (t, h) = (0.007, high * 0.5);
    m.plank(a, b, up, wide * 0.5, t, up * (h - t), mat);
    m.plank(a, b, up, wide * 0.5, t, up * (t - h), mat);
    m.plank(a, b, up, t * 0.7, h - 2.0 * t, v(0.0, 0.0, 0.0), mat);
}

// small: textures of half the size.
pub fn build(dir: &str, small: bool) -> Result<Scene, String> {
    let mut h = Hall { dir: dir.to_string(), small, names: Vec::new(), scene: Scene::default() };
    h.scene.room = [[-W - 0.02, -0.02, -L - 0.02], [W + 0.02, RIDGE + 0.05, L + 0.02]];
    shell(&mut h)?;
    goods(&mut h)?;
    Ok(h.scene)
}

fn shell(h: &mut Hall) -> Result<(), String> {
    let mut m = Model::default();
    let floor = m.surface(&h.read("concrete036")?, [0.92, 0.90, 0.87], 0.62, 0.8, 0.0)?;
    let paint = m.surface(&h.read("concrete036")?, [1.75, 1.15, 0.10], 0.75, 0.8, 0.0)?;
    let brick = m.surface(&h.read("paintedbricks004")?, [0.92, 0.93, 0.92], 1.0, 1.0, 0.0)?;
    let sheet = m.surface(&h.read("corrugatedsteel005")?, [1.45, 1.47, 1.42], 0.9, 1.0, 0.0)?;
    let apron = m.surface(&h.read("concrete034")?, [0.55, 0.55, 0.56], 1.0, 1.0, 0.0)?;
    let steel = m.material(Material::plain([0.10, 0.17, 0.23], 0.42, 0.0));
    let purlin = m.material(Material::plain([0.55, 0.56, 0.57], 0.38, 0.9));
    let frame = m.material(Material::plain([0.30, 0.31, 0.32], 0.4, 0.0));
    let yellow = m.material(Material::plain([0.75, 0.45, 0.02], 0.45, 0.0));
    let rubber = m.material(Material::plain([0.02, 0.02, 0.02], 0.75, 0.0));
    let red = m.material(Material::plain([0.45, 0.02, 0.015], 0.35, 0.0));
    let zinc = m.material(Material::plain([0.62, 0.63, 0.64], 0.34, 1.0));
    let shade = m.material(Material::plain([0.03, 0.10, 0.07], 0.25, 0.0));
    let white = m.material(Material::plain([0.8, 0.8, 0.78], 0.5, 0.0));
    let bulb = m.material(Material::lamp([9.0, 7.6, 5.6]));
    let (x, y, z) = (v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0), v(0.0, 0.0, 1.0));

    // ---- floor, with the lanes painted on it ----
    m.face(v(-W, 0.0, L), x * (2.0 * W), z * (-2.0 * L), floor, 3.2, [0.0, 0.0]);
    for (x0, z0, wide, long) in [(-5.3, -L + 0.3, 0.1, 21.0), (1.9, -L + 0.3, 0.1, 15.2), (1.9, 3.4, 5.6, 0.1), (-W + 0.2, 9.2, 2.8, 0.1)] {
        m.face(v(x0, 0.0008, z0 + long), x * wide, z * -long, paint, 3.2, [x0 / 3.2, z0 / 3.2]);
    }
    m.face(v(-40.0, -0.03, -L), x * 80.0, z * -60.0, apron, 4.0, [0.0, 0.0]);

    // ---- across the yard: another hall, a kerb, posts ----
    m.face(v(-26.0, 0.0, -46.0), x * 44.0, y * 3.0, brick, 2.4, [0.0, 0.0]);
    m.face(v(-26.0, 3.0, -46.0), x * 44.0, y * 5.0, sheet, 2.0, [0.0, 0.0]);
    m.block(v(-26.3, 7.9, -60.0), v(18.3, 8.25, -45.7), frame, 1.0);
    m.block(v(-26.5, 2.95, -46.1), v(18.0, 3.05, -45.92), frame, 1.0);
    for i in 0..5 {
        let a = -22.5 + i as f32 * 8.0;
        m.block(v(a - 0.15, 0.0, -46.1), v(a + 3.75, 4.35, -45.85), frame, 1.0);
        for k in 0..14 {
            // a door of slats
            m.block(v(a, k as f32 * 0.3, -45.9), v(a + 3.6, k as f32 * 0.3 + 0.285, -45.8), if i == 2 { yellow } else { white }, 1.0);
        }
    }
    m.block(v(-40.0, -0.03, -46.0), v(40.0, 0.12, -44.6), apron, 4.0);
    for i in 0..6 {
        let a = -20.0 + i as f32 * 6.5;
        m.face(v(a, -0.028, -30.0), x * 0.14, z * -9.0, white, 1.0, [0.0, 0.0]);
    }

    // ---- walls: blocks below, steel sheet above ----
    let door = [3.5, 0.0, 7.1, 4.0]; // in the north wall, from its west corner
    let low = [door[0], door[1], door[2], SILL];
    let high = [door[0], 0.0, door[2], door[3] - SILL];
    panel(&mut m, v(-W, 0.0, -L), x, y, 2.0 * W, SILL, &[low], brick, 2.4);
    panel(&mut m, v(-W, SILL, -L), x, y, 2.0 * W, EAVE - SILL, &[high], sheet, 2.0);
    panel(&mut m, v(W, 0.0, L), x * -1.0, y, 2.0 * W, SILL, &[], brick, 2.4);
    panel(&mut m, v(W, SILL, L), x * -1.0, y, 2.0 * W, EAVE - SILL, &[], sheet, 2.0);
    panel(&mut m, v(W, 0.0, -L), z, y, 2.0 * L, SILL, &[], brick, 2.4);
    panel(&mut m, v(W, SILL, -L), z, y, 2.0 * L, EAVE - SILL, &[], sheet, 2.0);
    let windows: Vec<[f32; 4]> = (0..5).map(|i| 0.9 + i as f32 * 4.8).map(|a| [a, 1.0, a + 3.0, 2.8]).collect();
    // (the west wall runs from the south to the north)
    panel(&mut m, v(-W, 0.0, L), z * -1.0, y, 2.0 * L, SILL, &[], brick, 2.4);
    panel(&mut m, v(-W, SILL, L), z * -1.0, y, 2.0 * L, EAVE - SILL, &windows, sheet, 2.0);
    for s in [-1.0f32, 1.0] {
        // a ledge where the blocks end, and the gables above the eaves
        m.block(v(s * W - 0.06, SILL - 0.03, -L), v(s * W + 0.06, SILL + 0.03, L), frame, 1.0);
        for i in 0..8 {
            let (a, b) = (i as f32, i as f32 + 1.0);
            let top = |a: f32| EAVE + (RIDGE - EAVE) * (1.0 - a / W);
            // strips under the slope: a rectangle, its upper edge hidden behind the end beam
            for t in [-1.0f32, 1.0] {
                m.face(v(if t > 0.0 { a } else { -b }, EAVE, s * L), x, y * (top(a) - EAVE), sheet, 2.0, [a / 2.0, 0.0]);
            }
        }
    }
    for s in [-1.0f32, 1.0] {
        let e = s * L;
        let cuts: Vec<(f32, f32)> = if s < 0.0 { vec![(-W, -W + door[0]), (-W + door[2], W)] } else { vec![(-W, W)] };
        for (a, b) in cuts {
            m.block(v(a, SILL - 0.03, e - 0.06), v(b, SILL + 0.03, e + 0.06), frame, 1.0);
        }
    }
    // windows: reveals, a frame and bars
    for w in windows.iter() {
        let (z0, z1, y0, y1) = (L - w[2], L - w[0], SILL + w[1], SILL + w[3]);
        let (a, b) = (-W - 0.16, -W + 0.03);
        m.block(v(a, y0 - 0.05, z0 - 0.05), v(b + 0.05, y0, z1 + 0.05), frame, 1.0);
        m.block(v(a, y1, z0 - 0.05), v(b, y1 + 0.05, z1 + 0.05), frame, 1.0);
        m.block(v(a, y0, z0 - 0.05), v(b, y1, z0), frame, 1.0);
        m.block(v(a, y0, z1), v(b, y1, z1 + 0.05), frame, 1.0);
        for i in 1..4 {
            let c = z0 + (z1 - z0) * i as f32 / 4.0;
            m.block(v(-W - 0.10, y0, c - 0.018), v(-W - 0.05, y1, c + 0.018), frame, 1.0);
        }
        let c = (y0 + y1) * 0.5;
        m.block(v(-W - 0.095, c - 0.016, z0), v(-W - 0.055, c + 0.016, z1), frame, 1.0);
        h.scene.lights.push(Light::new(v(-W - 0.17, c, (z0 + z1) * 0.5), y * ((y1 - y0) * 0.5), z * ((z1 - z0) * 0.5), [1.0; 3], true));
    }

    // ---- roof: two slopes of sheet with strips of light in them, on purlins and frames ----
    let run = ((RIDGE - EAVE) * (RIDGE - EAVE) + W * W).sqrt();
    for s in [-1.0f32, 1.0] {
        let up = v(-s * W / run, (RIDGE - EAVE) / run, 0.0);
        let out = if s < 0.0 { up.cross(z) * -1.0 } else { z.cross(up) * -1.0 }; // away from the room
        let holes: Vec<[f32; 4]> = (0..4).map(|i| 1.9 + i as f32 * 6.0).map(|a| [a, 2.2, a + 1.0, 6.2]).collect();
        panel(&mut m, v(s * W, EAVE, -L), z, up, 2.0 * L, run, &holes, sheet, 2.0);
        for q in holes.iter() {
            let mid = v(s * W, EAVE, -L) + z * ((q[0] + q[2]) * 0.5) + up * ((q[1] + q[3]) * 0.5) + out * 0.12;
            let (a, b) = (up * ((q[3] - q[1]) * 0.5), z * ((q[2] - q[0]) * 0.5));
            h.scene.lights.push(if s < 0.0 { Light::new(mid, a, b, [0.8; 3], true) } else { Light::new(mid, b, a, [0.8; 3], true) });
            for e in [q[0], q[2]] {
                let p = v(s * W, EAVE, -L) + z * e + out * 0.05;
                m.plank(p + up * q[1], p + up * q[3], out, 0.02, 0.07, v(0.0, 0.0, 0.0), frame);
            }
            for i in 0..5 {
                let p = v(s * W, EAVE, -L) + up * (q[1] + (q[3] - q[1]) * i as f32 / 4.0) + out * 0.05;
                m.plank(p + z * q[0], p + z * q[2], out, 0.02, 0.05, v(0.0, 0.0, 0.0), frame);
            }
        }
        for i in 0..7 {
            let p = v(s * W, EAVE, -L) + up * (0.35 + i as f32 * 1.22) - out * 0.09;
            beam(&mut m, p, p + z * (2.0 * L), out, 0.16, 0.06, purlin);
        }
        for i in 0..6 {
            let c = (-L + i as f32 * 4.8).clamp(-L + 0.12, L - 0.12);
            let foot = v(s * (W - 0.16), 0.0, c);
            beam(&mut m, foot, foot + y * (EAVE - 0.1), x, 0.26, 0.2, steel);
            m.block(v(foot.x - 0.2, 0.0, c - 0.16), v(foot.x + 0.15, 0.018, c + 0.16), steel, 1.0);
            let e = v(s * W, EAVE, c) - out * 0.33;
            beam(&mut m, e, e + up * run, out, 0.3, 0.16, steel);
            // yellow and black guards at the feet of the columns on the lane
            if s < 0.0 && i > 0 && i < 5 {
                for k in 0..6 {
                    let (a, b) = (0.1 + k as f32 * 0.15, 0.25 + k as f32 * 0.15);
                    m.block(v(-W + 0.32, a, c - 0.13), v(-W + 0.35, b, c + 0.13), if k % 2 == 0 { yellow } else { rubber }, 1.0);
                }
            }
        }
        // ties between the frames, along the eaves
        beam(&mut m, v(s * (W - 0.2), 5.75, -L), v(s * (W - 0.2), 5.75, L), y, 0.18, 0.1, steel);
    }

    // ---- the dock door: rolled up in its box, rails, bumpers, posts ----
    let (a, b) = (-W + door[0], -W + door[2]);
    m.block(v(a - 0.2, door[3], -L - 0.02), v(b + 0.2, door[3] + 0.5, -L + 0.5), zinc, 1.0);
    m.block(v(a, door[3] - 0.22, -L + 0.06), v(b, door[3], -L + 0.1), zinc, 1.0);
    m.block(v(a, door[3] - 0.27, -L + 0.05), v(b, door[3] - 0.22, -L + 0.11), rubber, 1.0);
    for (p, q) in [(a - 0.12, a), (b, b + 0.12)] {
        m.block(v(p, 0.0, -L - 0.25), v(q, door[3], -L + 0.13), frame, 1.0);
    }
    m.block(v(a - 0.12, door[3], -L - 0.25), v(b + 0.12, door[3] + 0.1, -L), frame, 1.0);
    m.block(v(a, -0.03, -L - 0.25), v(b, 0.004, -L + 0.12), zinc, 1.0);
    for p in [a - 0.32, b + 0.32] {
        for k in 0..5 {
            m.pipe(v(p, k as f32 * 0.2, -L + 0.45), v(p, k as f32 * 0.2 + 0.2, -L + 0.45), 0.07, 0.07, 32, if k % 2 == 0 { yellow } else { rubber });
        }
        m.pipe(v(p, 1.0, -L + 0.45), v(p, 1.035, -L + 0.45), 0.07, 0.03, 32, yellow);
        m.pipe(v(p, 1.035, -L + 0.45), v(p, 1.036, -L + 0.45), 0.03, 0.0, 32, yellow);
    }
    h.scene.lights.push(Light::new(v((a + b) * 0.5, door[3] * 0.5, -L - 0.26), x * ((b - a) * 0.5), y * (door[3] * 0.5), [1.0; 3], true));

    // ---- lamps on their chains ----
    for (lx, lz) in [(-2.0, -8.6), (-2.0, -2.9), (-2.0, 2.9), (-2.0, 8.6), (5.7, -8.6), (5.7, -2.9), (5.7, 2.9), (5.7, 8.6)] {
        let (low, r) = (4.7, 0.27);
        let top = RIDGE - (RIDGE - EAVE) * f32::abs(lx) / W - 0.2;
        m.pipe(v(lx, low, lz), v(lx, low + 0.2, lz), r, 0.1, 48, shade);
        m.pipe(v(lx, low + 0.001, lz), v(lx, low + 0.199, lz), r - 0.004, 0.098, 48, white);
        m.pipe(v(lx, low + 0.2, lz), v(lx, low + 0.42, lz), 0.085, 0.075, 32, shade);
        m.pipe(v(lx, low + 0.42, lz), v(lx, low + 0.421, lz), 0.075, 0.0, 32, shade);
        m.pipe(v(lx, low + 0.42, lz), v(lx, top, lz), 0.006, 0.006, 8, zinc);
        let e = 0.13;
        m.block(v(lx - e, low + 0.081, lz - e), v(lx + e, low + 0.1, lz + e), white, 1.0);
        m.face(v(lx - e, low + 0.08, lz - e), x * (2.0 * e), z * (2.0 * e), bulb, 1.0, [0.0, 0.0]);
        h.scene.lights.push(Light::new(v(lx, low + 0.08, lz), x * e, z * e, [9.0, 7.6, 5.6], false));
    }

    // ---- pipes and conduits along the walls ----
    for (y0, r, c, off) in [(5.1, 0.045, red, 0.42), (3.05, 0.013, zinc, 0.05), (3.0, 0.013, zinc, 0.05)] {
        m.pipe(v(W - off, y0, -L), v(W - off, y0, L), r, r, 32, c);
    }
    for z0 in [-7.0f32, 0.2, 7.4] {
        m.pipe(v(W - 0.05, 1.3, z0), v(W - 0.05, 3.0, z0), 0.013, 0.013, 16, zinc);
        m.block(v(W - 0.12, 1.1, z0 - 0.09), v(W, 1.35, z0 + 0.09), frame, 1.0);
    }
    m.pipe(v(-W + 0.09, 0.0, 11.3), v(-W + 0.09, EAVE, 11.3), 0.055, 0.055, 32, zinc);
    m.pipe(v(-W + 0.05, 1.35, -10.9), v(-W + 0.05, 5.9, -10.9), 0.013, 0.013, 16, zinc);
    m.block(v(-W, 0.95, -11.2), v(-W + 0.2, 1.75, -10.6), frame, 1.0);

    h.names.push("(shell)".to_string());
    h.scene.models.push(m);
    h.put("(shell)", 0.0, 0.0, 0.0, 0.0)
}

fn goods(h: &mut Hall) -> Result<(), String> {
    // ---- the double row of racks beside the lane; shelves at 0.51, 1.63 and 2.38 ----
    let r = 3.35;
    for z in [-8.9, -4.85, -0.8] {
        h.put("rack3", r, 0.0, z, 90.0)?;
    }
    // (name, across from the row's middle, shelf, along, turned)
    let shelves = [0.51, 1.63, 2.38];
    for (n, x, s, z, t) in [
        ("load_wide", -0.45, 0, -10.1, 2.0), ("load_low", -0.4, 0, -8.7, 91.0), ("load_strap", -0.42, 0, -7.6, -3.0),
        ("load_box", -0.45, 1, -9.9, 92.0), ("load_low", -0.4, 1, -8.5, 1.0), ("load_strap", -0.42, 1, -7.5, 88.0),
        ("load_tarp", -0.4, 2, -10.1, 4.0), ("load_step", -0.35, 2, -8.6, 93.0), ("load_blue", -0.3, 2, -7.3, 88.0),
        ("load_low", -0.4, 0, -6.1, -2.0), ("load_wide", -0.4, 0, -4.8, 91.0), ("load_box", -0.46, 0, -3.5, 3.0),
        ("load_strap", -0.45, 1, -6.2, 1.0), ("load_box", -0.42, 1, -4.9, -88.0), ("load_low", -0.4, 1, -3.6, 92.0),
        ("load_blue", -0.35, 2, -6.0, 1.0), ("load_strap", -0.4, 2, -4.6, 5.0), ("load_wide", -0.4, 2, -3.5, -1.0),
        ("load_box", -0.45, 0, -2.0, 90.0), ("load_strap", -0.43, 0, -0.75, 2.0), ("load_wide", -0.4, 0, 0.45, 88.0),
        ("load_low", -0.4, 1, -1.9, 0.0), ("load_strap", -0.42, 1, -0.55, 91.0),
        ("load_step", -0.35, 2, -2.0, -88.0), ("load_box", -0.44, 2, -0.6, 3.0), ("load_tarp", -0.4, 2, 0.6, 88.0),
        // the far side of the row
        ("load_box", 0.55, 0, -9.8, 0.0), ("load_wide", 0.5, 0, -5.0, 0.0), ("load_low", 0.45, 0, -0.9, 90.0), ("load_strap", 0.55, 1, -1.9, 0.0),
        ("load_blue", 0.6, 2, -9.0, 0.0), ("load_step", 0.65, 2, -4.6, 0.0), ("load_wide", 0.6, 2, -1.0, 0.0),
    ] {
        h.put(n, r + x, shelves[s] + 0.002, z, t)?;
    }
    for (n, x, z, t) in [("box_fragile", -0.75, 0.05, 80.0), ("box_label", -0.72, 0.42, 95.0), ("box_white", -0.78, 0.8, 70.0), ("woodcrate", -0.35, 0.3, 12.0), ("box_small", -0.72, 1.02, 100.0)] {
        h.put(n, r + x, 1.632, z, t)?;
    }

    // ---- the single row at the east wall; shelves at 0.51 and 2.51 ----
    for z in [-9.4, -5.35, -1.3, 2.75] {
        h.put("rack2", 7.0, 0.0, z, 90.0)?;
    }
    for (n, y, z, t) in [
        ("crate_tall", 0.51, -10.6, 0.0), ("load_tarp", 0.51, -9.2, 90.0), ("load_blue", 0.51, -8.0, 90.0), ("crate_cube", 2.51, -10.3, 2.0), ("load_wide", 2.51, -8.8, 90.0),
        ("load_step", 0.51, -6.5, 90.0), ("crate_tall", 0.51, -5.1, 90.0), ("load_blue", 0.51, -4.0, 92.0), ("load_tarp", 2.51, -6.3, 0.0), ("crate_cube", 2.51, -4.6, -3.0),
        ("crate_cube", 0.51, -2.6, 1.0), ("load_tarp", 0.51, -1.2, 90.0), ("load_wide", 0.51, 0.1, 90.0), ("load_blue", 2.51, -2.3, 90.0), ("load_strap", 2.51, -0.9, 0.0),
        ("load_step", 0.51, 1.6, 88.0), ("load_blue", 0.51, 2.95, 91.0), ("load_strap", 0.51, 4.15, 90.0), ("crate_long", 2.51, 1.9, 90.0), ("load_tarp", 2.51, 3.9, 88.0),
    ] {
        h.put(n, 7.0, y + 0.002, z, t)?;
    }

    // ---- the yard in front of the racks: crates, drums, a tank ----
    h.put("crate_long", 3.5, 0.0, 4.75, 4.0)?;
    h.put("crate_cube", 3.05, 1.021, 4.8, -9.0)?;
    h.put("crate_tall", 5.35, 0.0, 4.9, -3.0)?;
    h.put("pallet_used", 3.2, 0.0, 6.9, 8.0)?;
    for (n, x, z, t) in [("drum_blue", 2.88, 6.68, 40.0), ("drum_blue", 3.5, 6.62, 200.0), ("drum_blue", 3.18, 7.2, 110.0)] {
        h.put(n, x, if n == "drum_blue" { 0.212 } else { 0.0 }, z, t)?;
    }
    h.put("drum_steel", 4.35, 0.0, 6.7, 30.0)?;
    h.put("drum_steel", 4.95, 0.0, 7.05, 160.0)?;
    h.put("drum_fiber", 4.45, 0.0, 7.4, 70.0)?;
    h.put("ibc", 6.6, 0.0, 6.6, 88.0)?;
    h.put("ibc", 6.65, 0.0, 8.1, 92.0)?;
    h.put("ibc", 6.6, 1.2, 6.62, 89.0)?;
    h.put("bundle", 4.6, 0.0, 9.2, 25.0)?;
    h.put("drum_small", 2.45, 0.0, 7.75, 0.0)?;
    h.put("drum_small", 2.82, 0.0, 7.95, 60.0)?;

    // ---- the lane: a truck with its load, a hand jack ----
    let (fx, fz, turn) = (-0.75f32, -2.6f32, 24.0f32);
    h.put("forklift", fx, 0.0, fz, turn)?;
    let a = turn.to_radians();
    h.put("load_strap", fx + sin(a) * 1.98, 0.045, fz + cos(a) * 1.98, turn + 180.0)?;
    h.put("jack", -4.4, 0.0, -6.9, 14.0)?;
    h.put("pallet_new", -4.1, 0.0, -5.75, 104.0)?;
    h.put("load_box", -4.1, 0.212, -5.75, 104.0)?;
    h.put("cone", -2.9, 0.0, 0.7, 20.0)?;
    h.put("cone", 0.9, 0.0, 1.6, 75.0)?;
    h.put("cone", -4.9, 0.0, -9.9, 0.0)?;

    // ---- along the window wall: the bench with its tools, and what gathers there ----
    let (bx, bz) = (-7.1, 3.0);
    h.put("table", bx, 0.0, bz, 90.0)?;
    let top = 0.934;
    for (n, x, z, t) in [
        ("hammer", 0.18, -0.55, 35.0), ("tape", 0.25, -0.2, 0.0), ("scissors", 0.3, 0.05, 120.0), ("gloves", 0.15, 0.42, 200.0), ("papers", 0.24, 0.8, 98.0),
        ("spraycan", -0.12, -0.75, 0.0), ("spraycan", -0.2, -0.68, 90.0), ("thinner", -0.18, -0.5, 80.0), ("reel", -0.15, 0.2, 60.0), ("box_flat", 0.05, -0.95, 85.0),
    ] {
        h.put(n, bx + x, top, bz + z, t)?;
    }
    h.put("stool", -6.2, 0.0, 3.3, 15.0)?;
    h.put("ladder", -7.45, 0.0, 0.55, 90.0)?;
    h.put("handtruck", -7.2, 0.0, 5.3, 78.0)?;
    h.put("bin_green", -7.35, 0.0, 6.55, 95.0)?;
    h.put("flatboxes", -6.9, 0.0, 7.9, 86.0)?;
    h.put("mopbucket", -6.35, 0.0, 6.0, 35.0)?;
    h.put("bucket", -5.95, 0.0, 6.5, 10.0)?;
    h.put("bucket_green", -6.05, 0.0, 5.55, 200.0)?;
    h.put("extinguisher", -7.62, 0.75, 1.5, 90.0)?;
    h.put("sign", -4.75, 0.0, 5.1, 68.0)?;
    for i in 0..4 {
        h.lay("tyre", -7.45 + i as f32 * 0.02, 0.13 + i as f32 * 0.262, -1.3 + (i % 2) as f32 * 0.03, 0.345, i as f32 * 37.0)?;
    }
    for (n, y, t) in [("crate_grey", 0.0, 90.0), ("crate_grey", 0.171, 91.0), ("crate_blue", 0.342, 88.0), ("crate_grey", 0.513, 90.0), ("crate_blue", 0.684, 93.0)] {
        h.put(n, -7.45, y, -2.5, t)?;
    }
    for (n, y, t) in [("crate_blue", 0.0, 90.0), ("crate_blue", 0.171, 87.0), ("box_fruit", 0.342, 10.0)] {
        h.put(n, -7.45, y, -3.25, t)?;
    }
    h.put("pallet_used", -6.9, 0.0, -4.8, 92.0)?;
    h.put("pallet_used", -6.88, 0.21, -4.79, 89.0)?;
    h.put("pallet_used", -6.92, 0.42, -4.81, 94.0)?;
    h.put("pallet_used", -6.9, 0.63, -4.8, 91.0)?;
    h.put("drum_steel", -7.4, 0.0, -6.4, 90.0)?;
    h.put("drum_steel", -7.35, 0.0, -7.1, 10.0)?;
    h.put("drum_blue", -6.75, 0.0, -6.75, 250.0)?;
    h.put("load_tarp", -7.0, 0.0, -9.2, 90.0)?;
    // the yard
    h.put("load_tarp", -6.2, -0.03, -31.0, 20.0)?;
    h.put("ibc", -9.5, -0.03, -42.5, 0.0)?;
    h.put("ibc", -8.2, -0.03, -42.4, 4.0)?;
    h.put("crate_long", 1.5, -0.03, -41.5, 12.0)?;
    // boxes somebody put down
    h.put("box_fragile", -5.0, 0.0, 7.1, 25.0)?;
    h.put("box_label", -4.98, 0.262, 7.12, 40.0)?;
    h.put("box_white", -4.6, 0.0, 7.5, 80.0)?;
    Ok(())
}

pub fn views() -> Vec<(&'static str, View)> {
    let see = |eye: Vec3, at: Vec3, fov: f32| {
        let d = at - eye;
        let flat = (d.x * d.x + d.z * d.z).sqrt();
        View { eye, yaw: f32::atan2(-d.x, -d.z), pitch: f32::atan2(d.y, flat), fov: fov.to_radians(), lens: 0.0, focus: 5.0 }
    };
    vec![
        ("hall", see(v(-3.6, 1.65, 10.6), v(0.6, 1.75, -4.0), 52.0)),
        ("truck", see(v(-2.6, 1.45, 2.9), v(-0.1, 0.95, -1.9), 46.0)),
        ("bench", see(v(-4.9, 1.6, 4.6), v(-7.2, 1.0, 2.7), 46.0)),
        ("drums", see(v(1.2, 1.5, 9.2), v(4.2, 0.75, 5.8), 46.0)),
        ("racks", see(v(-3.8, 1.6, -9.8), v(3.4, 1.9, -1.5), 56.0)),
        ("above", see(v(-6.6, 5.0, 11.0), v(1.6, 0.6, -3.0), 58.0)),
    ]
}

// Late morning, evening, and night with only the lamps on.
pub fn sky(hour: usize) -> Sky {
    let day = Sky { sun: v(-0.80, 0.50, -0.42), sun_light: [21.0, 17.6, 13.4], zenith: [0.32, 0.55, 1.05], horizon: [1.0, 1.08, 1.2], strength: 1.0, dust: 0.010 };
    match hour {
        1 => Sky { sun: v(-0.86, 0.27, -0.36), sun_light: [13.0, 6.6, 2.5], zenith: [0.22, 0.34, 0.62], horizon: [0.95, 0.66, 0.48], strength: 0.45, dust: 0.016 },
        2 => Sky { sun: v(-0.80, 0.30, -0.42), sun_light: [0.0; 3], zenith: [0.25, 0.4, 0.9], horizon: [0.5, 0.6, 0.9], strength: 0.012, dust: 0.008 },
        _ => day,
    }
}
