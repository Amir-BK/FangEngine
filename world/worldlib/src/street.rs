// street - what the richer look (Pal::rich) adds to the roads: the faces under the kerbs, the worn gravel where the ground meets
// them, kerbs round the junction squares, stop lines and crossings, and the data fangvk's street.glsl draws the surface from.
// Nothing here marks `lift` or makes an obstacle: walkers and cars stand where they stood.
//
// The data. A road's shader needs to know where a point is across the road and which way the road runs, which the world position does
// not say. The corners of street, kerb and verge triangles therefore carry data in place of a colour and a normal (Batch's smooth
// lists, which cover the first vertices of a batch: the ground, the water and then the roads, so every road vertex gets an entry):
//   MAT_STREET  colour: distance across from the centre line times 0.65, + 127.5, direction (0 to pi as 0 to 256), how far from a junction
//               (0 at one, 255 in the middle of a block: the wear of the wheels fades out on the way there)
//               normal x: half the asphalt's width / 254
//   MAT_KERB    colour: the same distance across, the direction, a KERB_ constant; normal x: half / 254. For KERB_RISER the first
//               number is the height up the face (0 to 255); for a corner it and normal y are the distances from its two inner edges
//   MAT_VERGE   colour: the ground's own colour there; normal x: 0 at the pavement to 1 where it is ground again
// The other materials of a road keep their triangle's colour and normal (`keep`).

use fang::batch::{Batch, MAT_DIRT, MAT_KERB, MAT_PAINT, MAT_STREET, MAT_VERGE};
use fang::color::Color;
use fang::math::{atan2, Vec3, PI};
use worldgen::hash::hash2;
use worldgen::organic::{band_of, GRAVEL, PAVED, STREET};
use worldgen::roads::KIND_STREET;
use worldgen::terrain::Ctx;

use crate::chunk::{surf, NODES};
use crate::gfx::Pal;
use crate::shapes::{pt, tri_pts};
use crate::town::{self, road_quad, road_slope, CURB_IN, HALF, LIFT_ASPHALT, LIFT_DASH, LIFT_KERB, LIFT_O_ASPHALT, LIFT_O_SHOULDER, SHOULDER};

pub const KERB_BAND: u8 = 0;
pub const KERB_RISER: u8 = 64;
pub const ROAD_RISER: u8 = 96; // the edge of an organic street's asphalt, which stands above its pavement
pub const KERB_CORNER_MIN: u8 = 128; // a corner square between two roads
pub const KERB_CORNER_MAX: u8 = 192; // the outer corner of a bend
pub const KERB_PLAIN: u8 = 224; // pavement round a disc: no joints

pub const VERGE_W: f64 = 18.0; // the gravel beside a lattice pavement
pub const VERGE_W_ORG: f64 = 12.0;
pub const VERGE_FOOT: f64 = 0.3; // its outer edge, just above the ground

const WEAR_RAMP: f64 = 90.0; // the wear comes and goes over this far before a junction
const FAR: f64 = 127.0; // a corner's edge that is no road

// Where the next vertices and triangles of the batch will start.
pub fn start(b: &Batch) -> (usize, usize) {
    (b.positions.len(), b.colors.len())
}

// Whether the smooth lists cover everything before `at`, so that entries for what follows fall on their own vertices.
fn in_step(b: &Batch, at: (usize, usize)) -> bool {
    b.smooth_colors.len() == at.0 && b.smooth_normals.len() == at.0
}

// Plain triangles among the road's: their own colour and face normal, three new vertices a triangle.
pub fn keep(b: &mut Batch, at: (usize, usize)) {
    if !in_step(b, at) {
        return;
    }
    for i in at.0..b.positions.len() {
        let t = at.1 + (i - at.0) / 3;
        if t >= b.colors.len() {
            return;
        }
        let c = b.colors[t];
        let n = b.normals[t];
        b.smooth_colors.push(c);
        b.smooth_normals.push(n);
    }
}

// A straight stretch in world units: from (ax, ay) along the unit vector (ux, uy); across is along (-uy, ux), as road_quad has it.
#[derive(Clone, Copy)]
pub struct Run {
    pub ax: f64,
    pub ay: f64,
    pub ux: f64,
    pub uy: f64,
    pub half: f64, // of the asphalt
    pub f0: f64,   // the wear starts this far along (a junction before it; very negative: none)
    pub f1: f64,   // and ends here
    pub wear: f64, // 0 on junction squares and discs
}

pub const NO_END: f64 = 1.0e9;
const ACROSS: f64 = 0.65; // distances across are stored times this: the widest organic pavement is 190 units from the middle (look.frag has it too)

impl Run {
    pub fn new(ax: f64, ay: f64, ux: f64, uy: f64, half: f64) -> Run {
        Run { ax: ax, ay: ay, ux: ux, uy: uy, half: half, f0: -NO_END, f1: NO_END, wear: 1.0 }
    }

    fn across(&self, x: f64, y: f64) -> f64 {
        (y - self.ay) * self.ux - (x - self.ax) * self.uy
    }

    fn angle(&self) -> u8 {
        let mut a = atan2(self.uy as f32, self.ux as f32);
        if a < 0.0 {
            a += PI;
        }
        (((a * (256.0 / PI) + 0.5) as i32) & 255) as u8
    }

    fn wear_at(&self, x: f64, y: f64) -> f64 {
        let t = (x - self.ax) * self.ux + (y - self.ay) * self.uy;
        let up = ((t - self.f0) / WEAR_RAMP).max(0.0).min(1.0);
        let down = ((self.f1 - t) / WEAR_RAMP).max(0.0).min(1.0);
        self.wear * up * down
    }
}

fn byte(v: f64) -> u8 {
    v.max(0.0).min(255.0) as u8
}

fn signed(v: f64) -> u8 {
    byte(v * ACROSS + 127.5 + 0.5)
}

fn part(v: f64) -> f32 {
    (v / 254.0) as f32
}

// The world position (x, y) of vertex i of a chunk at (ox, oy).
fn at_of(b: &Batch, i: usize, ox: f64, oy: f64) -> (f64, f64) {
    let p = b.positions[i];
    (ox + (p.x as f64) * 100.0, oy + (p.z as f64) * 100.0)
}

// The data of a road surface for the vertices from `at`. `junctions`: (x, y, radius) of places the wear keeps away from.
pub fn data_road(b: &mut Batch, at: (usize, usize), ox: f64, oy: f64, run: &Run, junctions: &Vec<(f64, f64, f64)>) {
    if !in_step(b, at) {
        return;
    }
    let angle = run.angle();
    for i in at.0..b.positions.len() {
        let (x, y) = at_of(b, i, ox, oy);
        let mut wear = run.wear_at(x, y);
        for k in 0..junctions.len() {
            if wear <= 0.0 {
                break;
            }
            let j = junctions[k];
            let d = ((x - j.0) * (x - j.0) + (y - j.1) * (y - j.1)).sqrt();
            wear = wear.min(((d - j.2) / WEAR_RAMP).max(0.0));
        }
        b.smooth_colors.push(Color::rgb(signed(run.across(x, y)), angle, byte(wear * 255.0 + 0.5)));
        b.smooth_normals.push(Vec3::new(part(run.half), 0.0, 0.0));
    }
}

// The data of a pavement along `run` (kind KERB_BAND or KERB_PLAIN).
pub fn data_kerb(b: &mut Batch, at: (usize, usize), ox: f64, oy: f64, run: &Run, kind: u8) {
    if !in_step(b, at) {
        return;
    }
    let angle = run.angle();
    for i in at.0..b.positions.len() {
        let (x, y) = at_of(b, i, ox, oy);
        b.smooth_colors.push(Color::rgb(signed(run.across(x, y)), angle, kind));
        b.smooth_normals.push(Vec3::new(part(run.half), 0.0, 0.0));
    }
}

// The pavement round a disc: the distance from its middle stands for the distance across.
pub fn data_disc(b: &mut Batch, at: (usize, usize), ox: f64, oy: f64, nx: f64, ny: f64, half: f64) {
    if !in_step(b, at) {
        return;
    }
    for i in at.0..b.positions.len() {
        let (x, y) = at_of(b, i, ox, oy);
        let d = ((x - nx) * (x - nx) + (y - ny) * (y - ny)).sqrt();
        b.smooth_colors.push(Color::rgb(signed(d), 0, KERB_PLAIN));
        b.smooth_normals.push(Vec3::new(part(half), 0.0, 0.0));
    }
}

// The asphalt of a disc or a junction square: no direction and no wear.
pub fn data_flat(b: &mut Batch, at: (usize, usize)) {
    if !in_step(b, at) {
        return;
    }
    for _i in at.0..b.positions.len() {
        b.smooth_colors.push(Color::rgb(signed(0.0), 0, 0));
        b.smooth_normals.push(Vec3::new(part(HALF), 0.0, 0.0));
    }
}

fn of_three(a: u8, b: u8, c: u8, wa: f64, wb: f64, wc: f64) -> u8 {
    byte((a as f64) * wa + (b as f64) * wb + (c as f64) * wc + 0.5)
}

// The ground's colour at a point of the chunk, from the colours of its nodes (which are the first of the smooth colours), cut along
// the same diagonal as the mesh.
fn ground_at(b: &Batch, lx: f64, ly: f64) -> Color {
    let fx = (lx / 100.0).max(0.0).min(9.999);
    let fy = (ly / 100.0).max(0.0).min(9.999);
    let i = fx.floor() as usize;
    let j = fy.floor() as usize;
    let u = fx - (i as f64);
    let v = fy - (j as f64);
    let k = j * NODES + i;
    let (p, q, r, wp, wq) = if u + v <= 1.0 { (k + 1, k + NODES, k, u, v) } else { (k + NODES, k + 1, k + NODES + 1, 1.0 - u, 1.0 - v) };
    let a = b.smooth_colors[p];
    let c = b.smooth_colors[q];
    let d = b.smooth_colors[r];
    let wd = 1.0 - wp - wq;
    Color::rgb(of_three(a.r, c.r, d.r, wp, wq, wd), of_three(a.g, c.g, d.g, wp, wq, wd), of_three(a.b, c.b, d.b, wp, wq, wd))
}

// A strip of worn gravel outward (mx, my) from the edge (x0, y0)-(x1, y1) of a pavement that stands `top` above the mesh, sloping
// down to the ground. `ext0`, `ext1`: how much longer its outer edge is at each end (a corner: the next side meets it on the
// diagonal; a bend: on the mitre).
pub fn verge(b: &mut Batch, hn: &[f32; 121], ox: f64, oy: f64, x0: f64, y0: f64, x1: f64, y1: f64, mx: f64, my: f64, width: f64, top: f64, ext0: f64, ext1: f64, col: Color) {
    let at = start(b);
    if !in_step(b, at) || b.smooth_colors.len() < NODES * NODES {
        return;
    }
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.5 {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let poly = vec![
        (x0 - ox, y0 - oy),
        (x1 - ox, y1 - oy),
        (x1 + mx * width + ux * ext1 - ox, y1 + my * width + uy * ext1 - oy),
        (x0 + mx * width - ux * ext0 - ox, y0 + my * width - uy * ext0 - oy),
    ];
    let fall = (top - VERGE_FOOT) / width;
    b.mat = MAT_VERGE;
    let mut none: Vec<u8> = Vec::new();
    road_slope(b, hn, &mut none, &poly, top, -mx * fall, -my * fall, x0 - ox, y0 - oy, col, false);
    for i in at.0..b.positions.len() {
        let (x, y) = at_of(b, i, ox, oy);
        let t = (((x - x0) * mx + (y - y0) * my) / width).max(0.0).min(1.0);
        let ground = ground_at(b, x - ox, y - oy);
        b.smooth_colors.push(ground);
        b.smooth_normals.push(Vec3::new(t as f32, 0.0, 0.0));
    }
}

// The upright face under an edge (x0, y0)-(x1, y1), from `lo` to `hi` above the mesh, seen from the (mx, my) side. It is cut where
// the mesh bends: at the cells' sides and diagonals, and at the chunk's border.
pub fn riser(b: &mut Batch, hn: &[f32; 121], ox: f64, oy: f64, x0: f64, y0: f64, x1: f64, y1: f64, mx: f64, my: f64, lo: f64, hi: f64, kind: u8, col: Color) {
    let ax = x0 - ox;
    let ay = y0 - oy;
    let dx = x1 - x0;
    let dy = y1 - y0;
    let mut cuts: Vec<f64> = vec![0.0, 1.0];
    for axis in 0..3 {
        let a = if axis == 0 { ax } else if axis == 1 { ay } else { ax + ay };
        let d = if axis == 0 { dx } else if axis == 1 { dy } else { dx + dy };
        if d.abs() < 1.0e-6 {
            continue;
        }
        let e = a + d;
        let mut k = (a.min(e) / 100.0).ceil();
        while k * 100.0 < a.max(e) {
            let t = (k * 100.0 - a) / d;
            // kept in order
            let mut j = cuts.len();
            cuts.push(t);
            while j > 0 && cuts[j - 1] > t {
                cuts[j] = cuts[j - 1];
                j -= 1;
            }
            cuts[j] = t;
            k += 1.0;
        }
    }
    let at = start(b);
    b.mat = MAT_KERB;
    for k in 1..cuts.len() {
        let t0 = cuts[k - 1];
        let t1 = cuts[k];
        if t1 - t0 < 1.0e-4 {
            continue;
        }
        let tm = (t0 + t1) * 0.5;
        let mid_x = ax + dx * tm;
        let mid_y = ay + dy * tm;
        if mid_x < -0.01 || mid_x > 1000.01 || mid_y < -0.01 || mid_y > 1000.01 {
            continue;
        }
        let px = ax + dx * t0;
        let py = ay + dy * t0;
        let qx = ax + dx * t1;
        let qy = ay + dy * t1;
        let hp = surf(hn, px, py);
        let hq = surf(hn, qx, qy);
        let behind = pt(mid_x - mx * 4.0, (hp + hq) * 0.5 + lo, mid_y - my * 4.0);
        tri_pts(b, pt(px, hp + lo, py), pt(qx, hq + lo, qy), pt(qx, hq + hi, qy), behind, col);
        tri_pts(b, pt(px, hp + lo, py), pt(qx, hq + hi, qy), pt(px, hp + hi, py), behind, col);
    }
    if !in_step(b, at) {
        return;
    }
    for i in at.0..b.positions.len() {
        let p = b.positions[i];
        let h = (p.y as f64) * 100.0 - surf(hn, (p.x as f64) * 100.0, (p.z as f64) * 100.0);
        let up = ((h - lo) / (hi - lo)).max(0.0).min(1.0);
        b.smooth_colors.push(Color::rgb(byte(up * 255.0 + 0.5), 0, kind));
        b.smooth_normals.push(Vec3::new(0.0, 0.0, 0.0));
    }
}

// ---------------------------------------------------------------- the lattice

// The four ways from a node, as their step: north, east, south, west.
pub const DIRS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

// What is painted on the arm that leaves node (x, y) in direction `dir`: a stop line, a crossing. Only at real junctions of town
// streets: three ways or four. At three the stem stops, and more often than not is also crossed. At four a crossing on every arm or
// none, and the two arms of one street stop.
pub fn arm_marks(ctx: &Ctx, x: i32, y: i32, dir: usize) -> (bool, bool) {
    let none = (false, false);
    let ways = town::sides(ctx, x, y);
    let deg = (ways[0] as i32) + (ways[1] as i32) + (ways[2] as i32) + (ways[3] as i32);
    if !ways[dir] || deg < 3 || ctx.lat.at(x, y) != KIND_STREET {
        return none;
    }
    // (an arm that goes to a highway or into an organic town gets nothing)
    if ctx.lat.at(x + DIRS[dir].0, y + DIRS[dir].1) != KIND_STREET {
        return none;
    }
    let cross = hash2(x, y, 611);
    if deg == 3 {
        let stem = !ways[(dir + 2) & 3];
        return (stem, stem && cross < 0.6);
    }
    let minor = if hash2(x, y, 612) < 0.5 { 0 } else { 1 };
    ((dir & 1) == minor, cross < 0.5)
}

// How far from the node the paint of an arm reaches along it: the centre dashes start beyond it.
pub fn mark_reach(marks: (bool, bool)) -> f64 {
    let (stop, zebra) = marks;
    if stop && zebra {
        HALF + 104.0
    } else if zebra {
        HALF + 80.0
    } else if stop {
        HALF + 38.0
    } else {
        0.0
    }
}

// The stop line and the crossing of an arm from the node at (px, py) along (ux, uy), as the traffic on the right drives.
pub fn draw_marks(b: &mut Batch, pal: &Pal, hn: &[f32; 121], lifts: &mut Vec<u8>, ox: f64, oy: f64, px: f64, py: f64, ux: f64, uy: f64, marks: (bool, bool)) {
    let (stop, zebra) = marks;
    let at = start(b);
    b.mat = MAT_PAINT;
    if zebra {
        for k in 0..9 {
            let o = ((k - 4) as f64) * 28.0;
            road_quad(b, hn, lifts, ox, oy, px, py, ux, uy, HALF + 8.0, HALF + 66.0, o - 7.0, o + 7.0, LIFT_DASH, pal.dash);
        }
    }
    if stop {
        let t = HALF + if zebra { 80.0 } else { 14.0 };
        // traffic coming to the node heads along (-ux, -uy): its right is where `across` is negative
        road_quad(b, hn, lifts, ox, oy, px, py, ux, uy, t, t + 12.0, -CURB_IN + 3.0, -4.0, LIFT_DASH, pal.dash);
    }
    keep(b, at);
}

// The kerbs, faces and gravel along the two sides of a lattice road between t0 and t1 from (ax, ay) along (ux, uy): what add_roads
// does not draw itself (it lays the pavement tops, whose lift walkers need).
pub fn lattice_edges(b: &mut Batch, pal: &Pal, hn: &[f32; 121], ox: f64, oy: f64, ax: f64, ay: f64, ux: f64, uy: f64, t0: f64, t1: f64) {
    for side in 0..2 {
        let s = if side == 0 { 1.0 } else { -1.0 };
        let mx = -uy * s; // outward
        let my = ux * s;
        let ix = ax + mx * CURB_IN;
        let iy = ay + my * CURB_IN;
        riser(b, hn, ox, oy, ix + ux * t0, iy + uy * t0, ix + ux * t1, iy + uy * t1, -mx, -my, LIFT_ASPHALT - 0.2, LIFT_KERB, KERB_RISER, pal.kerb);
        let gx = ax + mx * HALF;
        let gy = ay + my * HALF;
        verge(b, hn, ox, oy, gx + ux * t0, gy + uy * t0, gx + ux * t1, gy + uy * t1, mx, my, VERGE_W, LIFT_KERB, 0.0, 0.0, pal.kerb);
    }
}

// The kerbs round the junction square of an open node: a corner stone in each corner and a band on every side no road leaves by.
pub fn junction_kerbs(b: &mut Batch, pal: &Pal, hn: &[f32; 121], ox: f64, oy: f64, px: f64, py: f64, ways: [bool; 4]) {
    let mut none: Vec<u8> = Vec::new();
    let mid = (CURB_IN + HALF) * 0.5;
    for d in 0..4 {
        if ways[d] {
            continue;
        }
        let mx = DIRS[d].0 as f64;
        let my = DIRS[d].1 as f64;
        let ux = -my;
        let uy = mx;
        // the band, between the corner stones
        let at = start(b);
        b.mat = MAT_KERB;
        let poly = vec![
            (px + mx * CURB_IN - ux * CURB_IN - ox, py + my * CURB_IN - uy * CURB_IN - oy),
            (px + mx * CURB_IN + ux * CURB_IN - ox, py + my * CURB_IN + uy * CURB_IN - oy),
            (px + mx * HALF + ux * CURB_IN - ox, py + my * HALF + uy * CURB_IN - oy),
            (px + mx * HALF - ux * CURB_IN - ox, py + my * HALF - uy * CURB_IN - oy),
        ];
        road_slope(b, hn, &mut none, &poly, LIFT_KERB, 0.0, 0.0, 0.0, 0.0, pal.kerb, false);
        data_kerb(b, at, ox, oy, &Run::new(px, py, ux, uy, CURB_IN), KERB_BAND);
        let ix = px + mx * CURB_IN;
        let iy = py + my * CURB_IN;
        riser(b, hn, ox, oy, ix - ux * CURB_IN, iy - uy * CURB_IN, ix + ux * CURB_IN, iy + uy * CURB_IN, -mx, -my, LIFT_ASPHALT - 0.2, LIFT_KERB, KERB_RISER, pal.kerb);
        // the gravel behind it and behind the corner stones at its ends
        let before = (d + 3) & 3; // the side at the -u end
        let after = (d + 1) & 3;
        let gx = px + mx * HALF;
        let gy = py + my * HALF;
        // (-u is the side `before` for every d: u is the way of the next side)
        verge(b, hn, ox, oy, gx - ux * HALF, gy - uy * HALF, gx + ux * HALF, gy + uy * HALF, mx, my, VERGE_W, LIFT_KERB, if ways[before] { 0.0 } else { VERGE_W }, if ways[after] { 0.0 } else { VERGE_W }, pal.kerb);
    }
    for c in 0..4 {
        // the corner between the sides c and c + 1
        let next = (c + 1) & 3;
        let sx = (DIRS[c].0 + DIRS[next].0) as f64;
        let sy = (DIRS[c].1 + DIRS[next].1) as f64;
        let at = start(b);
        b.mat = MAT_KERB;
        let cx = px + sx * mid;
        let cy = py + sy * mid;
        let h = (HALF - CURB_IN) * 0.5;
        let poly = vec![(cx - h - ox, cy - h - oy), (cx + h - ox, cy - h - oy), (cx + h - ox, cy + h - oy), (cx - h - ox, cy + h - oy)];
        road_slope(b, hn, &mut none, &poly, LIFT_KERB, 0.0, 0.0, 0.0, 0.0, pal.kerb, false);
        // its edges on the asphalt: towards side c's opening runs one, towards side next's the other
        let open_c = ways[c];
        let open_n = ways[next];
        // the edge that looks along -DIRS[next] borders the arm c; the one that looks along -DIRS[c] borders the arm next
        let nx = DIRS[next].0 as f64;
        let ny = DIRS[next].1 as f64;
        let ax = DIRS[c].0 as f64;
        let ay = DIRS[c].1 as f64;
        if in_step(b, at) {
            let kind = if !open_c && !open_n { KERB_CORNER_MAX } else { KERB_CORNER_MIN };
            for i in at.0..b.positions.len() {
                let (x, y) = at_of(b, i, ox, oy);
                // distances from the two inner edges, outward
                let d_next = (x - px) * nx + (y - py) * ny - CURB_IN; // from the edge that borders arm c
                let d_c = (x - px) * ax + (y - py) * ay - CURB_IN; // from the edge that borders arm next
                let one = if open_c || !open_n { d_next } else { FAR };
                let two = if open_n || !open_c { d_c } else { FAR };
                b.smooth_colors.push(Color::rgb(signed(one), 0, kind));
                b.smooth_normals.push(Vec3::new(part(CURB_IN), part(two), 0.0));
            }
        }
        let h = HALF;
        if open_c {
            // the face towards the asphalt that goes on into arm c
            let ex = px + nx * CURB_IN;
            let ey = py + ny * CURB_IN;
            riser(b, hn, ox, oy, ex + ax * CURB_IN, ey + ay * CURB_IN, ex + ax * h, ey + ay * h, -nx, -ny, LIFT_ASPHALT - 0.2, LIFT_KERB, KERB_RISER, pal.kerb);
        }
        if open_n {
            let ex = px + ax * CURB_IN;
            let ey = py + ay * CURB_IN;
            riser(b, hn, ox, oy, ex + nx * CURB_IN, ey + ny * CURB_IN, ex + nx * h, ey + ny * h, -ax, -ay, LIFT_ASPHALT - 0.2, LIFT_KERB, KERB_RISER, pal.kerb);
        }
    }
}

// ---------------------------------------------------------------- organic streets

const MITRE_MIN: f64 = -0.2; // the cosine of the sharpest bend that is mitred (about 100 degrees)

// At the end (ex, ey) of a piece whose arm leaves it along (wx, wy): where a bend carries the street on, the unit normal of the
// mitre line, towards this piece's side. None at a junction, a gate or a dead end.
pub fn mitre_at(ctx: &Ctx, ex: f64, ey: f64, wx: f64, wy: f64) -> Option<(f64, f64)> {
    for k in 0..ctx.onodes.len() {
        let n = ctx.onodes[k];
        if (n.x - ex).abs() > 1.5 || (n.y - ey).abs() > 1.5 {
            continue;
        }
        if n.kind != 1 || n.gate {
            return None;
        }
        // the other arm: whichever of the node's two is not this one (one leaves along -a, the other along b)
        let first = -(wx * n.ax + wy * n.ay) > wx * n.bx + wy * n.by;
        let (vx, vy) = if first { (n.bx, n.by) } else { (-n.ax, -n.ay) };
        if -(wx * vx + wy * vy) < MITRE_MIN {
            return None;
        }
        let mx = wx - vx;
        let my = wy - vy;
        let l = (mx * mx + my * my).sqrt();
        if l < 0.1 {
            return None;
        }
        return Some((mx / l, my / l));
    }
    None
}

// Whether the bend at node k is made of mitred ends, so that it needs no wedge.
pub fn mitred(ctx: &Ctx, k: usize) -> bool {
    let n = ctx.onodes[k];
    n.kind == 1 && !n.gate && n.ax * n.bx + n.ay * n.by >= MITRE_MIN
}

// How far along the piece the mitre line is at offset `o` across it.
pub fn slide(m: Option<(f64, f64)>, ux: f64, uy: f64, o: f64, limit: f64) -> f64 {
    match m {
        Some((mx, my)) => {
            let along = ux * mx + uy * my;
            if along.abs() < 0.05 {
                return 0.0;
            }
            (-o * (ux * my - uy * mx) / along).max(-limit).min(limit)
        }
        None => 0.0,
    }
}

// The places the wear of the wheels keeps away from: junctions and street ends near the chunk.
pub fn organic_junctions(ctx: &Ctx, ox: f64, oy: f64) -> Vec<(f64, f64, f64)> {
    let mut out: Vec<(f64, f64, f64)> = Vec::new();
    for k in 0..ctx.onodes.len() {
        let n = ctx.onodes[k];
        let m = 400.0;
        if (n.kind == 2 || n.gate) && n.x > ox - m && n.x < ox + 1000.0 + m && n.y > oy - m && n.y < oy + 1000.0 + m {
            out.push((n.x, n.y, n.hw + 20.0));
        }
    }
    out
}

// The colour of a road's surface (organic::OPiece::road).
pub fn surface_colour(pal: &Pal, road: u8) -> Color {
    if road <= PAVED {
        return pal.asphalt;
    }
    if road == GRAVEL {
        return pal.apron;
    }
    pal.track
}

// Piece k of the organic streets in the richer look: the pavement band and the asphalt, their ends mitred where the street carries
// on, the face at the asphalt's edge and the gravel beside the pavement. Lift is marked by the plain shapes, as without the look.
pub fn organic_piece(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], lifts: &mut Vec<u8>, ox: f64, oy: f64, k: usize, junctions: &Vec<(f64, f64, f64)>, detail: bool) {
    let p = ctx.opieces[k];
    let dx = p.x2 - p.x1;
    let dy = p.y2 - p.y1;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1.0e-3 {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;
    let band = band_of(p.road);
    let paved = p.road == STREET;
    if detail && p.road <= PAVED {
        town::mark_poly(lifts, &town::clip_chunk(&town::strip(p.x1, p.y1, p.x2, p.y2, p.hw + band, ox, oy)), LIFT_O_SHOULDER);
    }
    town::mark_poly(lifts, &town::clip_chunk(&town::strip(p.x1, p.y1, p.x2, p.y2, p.hw, ox, oy)), LIFT_O_ASPHALT);
    let m0 = mitre_at(ctx, p.x1, p.y1, ux, uy);
    let m1 = mitre_at(ctx, p.x2, p.y2, -ux, -uy);
    let lim = len * 0.5;
    // where the pieces overlap anyway, at a junction, one of them lies a hair above, so that they do not flicker
    let hair = ((k % 4) as f64) * 0.015;
    let mut none: Vec<u8> = Vec::new();
    let mut run = Run::new(p.x1, p.y1, ux, uy, p.hw);
    for layer in 0..2 {
        if layer == 0 && (!detail || p.road > PAVED) {
            continue;
        }
        let w = if layer == 0 { p.hw + band } else { p.hw };
        let lift = hair + if layer == 0 { LIFT_O_SHOULDER } else { LIFT_O_ASPHALT };
        let mut poly: Vec<(f64, f64)> = Vec::new();
        for c in 0..4 {
            let o = if c == 0 || c == 1 { w } else { -w };
            let t = if c == 0 || c == 3 { slide(m0, ux, uy, o, lim) } else { len + slide(m1, ux, uy, o, lim) };
            poly.push((p.x1 + ux * t + nx * o - ox, p.y1 + uy * t + ny * o - oy));
        }
        let at = start(b);
        let loose = p.road > PAVED || (layer == 0 && !paved); // gravel or earth
        b.mat = if loose { MAT_DIRT } else if layer == 0 { MAT_KERB } else { MAT_STREET };
        road_slope(b, hn, &mut none, &poly, lift, 0.0, 0.0, 0.0, 0.0, if layer == 1 { surface_colour(pal, p.road) } else if paved { pal.kerb } else { pal.apron }, false);
        if loose {
            keep(b, at);
        } else if layer == 0 {
            data_kerb(b, at, ox, oy, &run, KERB_BAND);
        } else {
            run.wear = 1.0;
            data_road(b, at, ox, oy, &run, junctions);
        }
    }
    if !detail || !paved {
        return;
    }
    for side in 0..2 {
        let s = if side == 0 { 1.0 } else { -1.0 };
        let mx = nx * s;
        let my = ny * s;
        // the face of the asphalt's edge, down to the pavement
        let o = p.hw * s;
        let t0 = slide(m0, ux, uy, o, lim);
        let t1 = len + slide(m1, ux, uy, o, lim);
        riser(b, hn, ox, oy, p.x1 + ux * t0 + nx * o, p.y1 + uy * t0 + ny * o, p.x1 + ux * t1 + nx * o, p.y1 + uy * t1 + ny * o, mx, my, LIFT_O_SHOULDER - 0.2, LIFT_O_ASPHALT + hair, ROAD_RISER, pal.asphalt);
        // the gravel outside the pavement
        let o = (p.hw + SHOULDER) * s;
        let oo = (p.hw + SHOULDER + VERGE_W_ORG) * s;
        let t0 = slide(m0, ux, uy, o, lim);
        let t1 = len + slide(m1, ux, uy, o, lim);
        let ext0 = t0 - slide(m0, ux, uy, oo, lim);
        let ext1 = len + slide(m1, ux, uy, oo, lim) - t1;
        verge(b, hn, ox, oy, p.x1 + ux * t0 + nx * o, p.y1 + uy * t0 + ny * o, p.x1 + ux * t1 + nx * o, p.y1 + uy * t1 + ny * o, mx, my, VERGE_W_ORG, LIFT_O_SHOULDER + hair, ext0, ext1, pal.kerb);
    }
}

// A disc (or a wedge) of a node, one layer of it, in the richer look: `poly` is the shape the plain look draws, chunk-local.
pub fn organic_node(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], lifts: &mut Vec<u8>, ox: f64, oy: f64, k: usize, poly: &Vec<(f64, f64)>, layer: i32) {
    let n = ctx.onodes[k];
    let lift = if layer == 0 { LIFT_O_SHOULDER } else { LIFT_O_ASPHALT };
    town::mark_poly(lifts, &town::clip_chunk(poly), lift);
    if mitred(ctx, k) {
        return;
    }
    let mut none: Vec<u8> = Vec::new();
    let at = start(b);
    if n.road != STREET {
        let loose = n.road > PAVED || layer == 0;
        b.mat = if loose { MAT_DIRT } else { MAT_STREET };
        road_slope(b, hn, &mut none, poly, lift + 0.07, 0.0, 0.0, 0.0, 0.0, if layer == 0 { pal.apron } else { surface_colour(pal, n.road) }, false);
        if loose {
            keep(b, at);
        } else {
            data_flat(b, at);
        }
        return;
    }
    b.mat = if layer == 0 { MAT_KERB } else { MAT_STREET };
    road_slope(b, hn, &mut none, poly, lift + 0.07, 0.0, 0.0, 0.0, 0.0, if layer == 0 { pal.kerb } else { pal.asphalt }, false);
    if layer == 0 {
        data_disc(b, at, ox, oy, n.x, n.y, n.hw);
    } else {
        data_flat(b, at);
    }
    if n.kind != 2 {
        return;
    }
    // round the edge of the disc: the gravel outside the pavement, the face of the asphalt (both are hidden where a street goes on)
    let sides = poly.len();
    for q in 0..sides {
        let p0 = (poly[q].0 + ox, poly[q].1 + oy);
        let p1 = (poly[(q + 1) % sides].0 + ox, poly[(q + 1) % sides].1 + oy);
        let mut mx = (p0.0 + p1.0) * 0.5 - n.x;
        let mut my = (p0.1 + p1.1) * 0.5 - n.y;
        let l = (mx * mx + my * my).sqrt();
        if l < 1.0 {
            continue;
        }
        mx /= l;
        my /= l;
        if layer == 0 {
            // (half the outer edge's extra length: the gravel of two neighbouring sides meets)
            let e = VERGE_W_ORG * 0.199;
            // p0 to p1 runs with the angle, so outward is on its right
            verge(b, hn, ox, oy, p0.0, p0.1, p1.0, p1.1, mx, my, VERGE_W_ORG, LIFT_O_SHOULDER + 0.07, e, e, pal.kerb);
        } else {
            riser(b, hn, ox, oy, p0.0, p0.1, p1.0, p1.1, mx, my, LIFT_O_SHOULDER - 0.2, LIFT_O_ASPHALT + 0.07, ROAD_RISER, pal.asphalt);
        }
    }
}
