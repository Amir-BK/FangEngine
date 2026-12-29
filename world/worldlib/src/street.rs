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
//
// The roads outside the towns (isleroads.rs) use the same two materials, with the kind of surface in normal y (CODE_ times 8, as a signed
// byte; 0 is a town's street or a lattice road, which is all there is without FANG_ROADS):
//   MAT_STREET  colour and normal x as above (x: half the width at this vertex, which narrows at a town's gate). normal z: for asphalt the
//               share of a ragged edge (fades out at junctions), or below 0 how far the road has become a street before a town's gate;
//               for gravel and earth 1 on a bridge's deck, where no grass may show; for spilt gravel or earth how much of it lies there
//               (1 at the loose road, 0 out on the asphalt). On a disc the distance from its middle stands for the distance across
//   MAT_VERGE   the shoulder of an asphalt road: as a verge, normal y the road's kind; x stays 0 on a bridge's deck
// Gravel and earth leave the ground beside and between them to be seen (look.frag leaves samples out), so they need no colour of it.
//
// Where a road of the island comes to a town (a gate) it takes the street's width over TAPER (gravel and earth over FLARE), the
// two are mitred, and the pavement grows from nothing over NOSE; a wide street in the town comes to the next piece's width over
// STEP_OVER.

use fang::batch::Batch;
use crate::mats::{MAT_KERB, MAT_PAINT, MAT_STREET, MAT_VERGE};
use fang::color::Color;
use fang::math::{atan2, Vec3, PI};
use worldgen::hash::hash2;
use worldgen::organic::{band_of, GRAVEL, MAJOR, ONode, OPiece, PAVED, STREET};
use worldgen::roads::KIND_STREET;
use worldgen::terrain::Ctx;

use crate::chunk::{surf, NODES};
use crate::gfx::Pal;
use crate::paving::{self, Paving, Rank};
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

pub const CODE_SPILL_GRAVEL: u8 = 5; // gravel carried out onto asphalt (1 to 4 are the road kinds themselves)
pub const CODE_SPILL_EARTH: u8 = 6;
pub const CODE_DISC_GRAVEL: u8 = 7; // a junction or an end of a gravel road
pub const CODE_DISC_TRACK: u8 = 8;

const LIFT_GRAVEL: f64 = 4.4; // the loose roads lie just under the asphalt they join
const LIFT_EARTH: f64 = 4.0;
const LOW_GRAVEL: f64 = 1.7; // and elsewhere nearly on the ground, which shows between their stones and ruts
const LOW_EARTH: f64 = 1.2;
const PATCH_DROP: f64 = 0.2; // the patch under a loose junction lies this far below the roads on it
const ARM_STEP: f64 = 0.20; // where loose roads meet, each lies this far above the next,
const HOLD: f64 = 450.0; // for this far along the road, as two that part at a sharp angle long lie over each other (260 as a rule, 425 at most)
const LET_GO: f64 = 150.0; // and comes back over this far
const HAND_OVER: f64 = 150.0; // between two junctions nearer than that the step goes over from the one to the other in twice this
const RAMP: f64 = 80.0; // they come up to it over this far
const LOOSE_EDGE: f64 = 22.0; // a loose road starts to fall to the ground this far inside its half width
const TAPER: f64 = 220.0; // a road comes to the street's width over this far before a town's gate
const NOSE: f64 = 110.0; // and the pavement comes to its full width over this far after it
const STEP_OVER: f64 = 150.0; // a wide street in a town comes to the narrower one's width over this far
const SPILL: f64 = 100.0; // how far gravel is carried onto asphalt
const FLARE: f64 = 140.0; // a loose road widens to the street's width over this far before a town's gate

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

// Whether every vertex has its entry: the data just given can be changed.
fn whole(b: &Batch) -> bool {
    b.smooth_colors.len() == b.positions.len() && b.smooth_normals.len() == b.positions.len()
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

// The place of a piece, and of a node's disc or wedge, among the surfaces of a layer (paving.rs).
fn rank_of(p: &OPiece) -> Rank {
    Rank { class: if p.road == MAJOR { paving::HIGHWAY } else { paving::PIECE }, at: [p.x1, p.y1, p.x2, p.y2] }
}

fn node_rank(n: &ONode) -> Rank {
    Rank { class: if n.road == STREET { paving::PATCH_OVER } else { paving::PATCH_UNDER }, at: [n.x, n.y, 0.0, 0.0] }
}

const RISER_UNDER: f64 = 0.03; // the face under an edge of asphalt ends this far below it: where another road goes on over it, it must not show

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

// The surface of a road kind as the data says it: normal y (see the header).
fn code_part(code: u8) -> f32 {
    ((code as f64) * 8.0 / 127.0) as f32
}

// The town's gate within `reach` of the piece from (x1, y1) to (x2, y2), on a road outside the towns or a street that begins at one.
fn gate_near(ctx: &Ctx, x1: f64, y1: f64, x2: f64, y2: f64, reach: f64) -> Option<ONode> {
    if !ctx.seed.laid() {
        return None;
    }
    for k in 0..ctx.onodes.len() {
        let n = ctx.onodes[k];
        if n.gate && (from_gate(&n, x1, y1) < reach || from_gate(&n, x2, y2) < reach) {
            return Some(n);
        }
    }
    None
}

fn from_gate(n: &ONode, x: f64, y: f64) -> f64 {
    ((x - n.x) * (x - n.x) + (y - n.y) * (y - n.y)).sqrt()
}

// The cut of an arm that leaves (x, y) along (wx, wy), where that is a town's gate: the road outside and the street may meet at a
// slight angle, and are mitred there as at a bend. None elsewhere, as `mitre_at`.
fn gate_mitre(ctx: &Ctx, x: f64, y: f64, wx: f64, wy: f64) -> Option<(f64, f64)> {
    for k in 0..ctx.onodes.len() {
        let n = ctx.onodes[k];
        if !n.gate || (n.x - x).abs() > 1.5 || (n.y - y).abs() > 1.5 {
            continue;
        }
        // the other arm: the street (b) for the road, the road (-a) for the street
        let street = wx * n.bx + wy * n.by > -(wx * n.ax + wy * n.ay);
        let (vx, vy) = if street { (-n.ax, -n.ay) } else { (n.bx, n.by) };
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

// Where a stretch of a piece near a gate is cut so that what changes with the distance from it can go straight between the cuts: the
// ends, and the point `reach` from the gate if the piece crosses it.
fn gate_cuts(n: &ONode, x1: f64, y1: f64, x2: f64, y2: f64, len: f64, reach: f64) -> Vec<f64> {
    let e0 = from_gate(n, x1, y1);
    let e1 = from_gate(n, x2, y2);
    let mut out = vec![0.0];
    if (e0 - reach) * (e1 - reach) < 0.0 {
        out.push(len * (reach - e0) / (e1 - e0));
    }
    out.push(len);
    out
}

// The cuts without those that lie in a mitred end, whose slant reaches along the piece for as far as it does at `w` from the middle. A
// stretch between such a cut and the end would fold over itself, one of its sides running back, and paving.rs could not cut it.
fn clear_cuts(cuts: &Vec<f64>, m0: Option<(f64, f64)>, m1: Option<(f64, f64)>, ux: f64, uy: f64, len: f64, w: f64) -> Vec<f64> {
    let lo = slide(m0, ux, uy, w, len * 0.5).abs() + 1.0;
    let hi = len - slide(m1, ux, uy, w, len * 0.5).abs() - 1.0;
    let mut out = vec![0.0];
    for k in 0..cuts.len() {
        if cuts[k] > lo && cuts[k] < hi {
            out.push(cuts[k]);
        }
    }
    out.push(len);
    out
}

// How much a road stands on a bridge's deck at (lx, ly) of the chunk: 1 there, 0 where it lies on the ground.
fn on_deck(ctx: &Ctx, lx: f64, ly: f64) -> f64 {
    if ctx.fresh.none {
        return 0.0;
    }
    let fx = (lx / 100.0).max(0.0).min(9.999);
    let fy = (ly / 100.0).max(0.0).min(9.999);
    let i = fx.floor() as usize;
    let j = fy.floor() as usize;
    let u = fx - (i as f64);
    let v = fy - (j as f64);
    let k = j * NODES + i;
    let d = &ctx.fresh.deck;
    let low = d[k] + (d[k + 1] - d[k]) * u;
    let high = d[k + NODES] + (d[k + NODES + 1] - d[k + NODES]) * u;
    ((low + (high - low) * v - 1.0) / 5.0).max(0.0).min(1.0)
}

// A stretch of an asphalt road outside the towns, from s0 along the piece (half width w0 there) to s1 (w1): the asphalt, and with
// `detail` its gravel shoulders. `m0`, `m1`: the mitres at its two ends.
fn paved_stretch(b: &mut Batch, pv: &mut Paving, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], ox: f64, oy: f64, k: usize, s0: f64, w0: f64, s1: f64, w1: f64, m0: Option<(f64, f64)>, m1: Option<(f64, f64)>, junctions: &Vec<(f64, f64, f64)>, detail: bool) {
    if s1 - s0 < 0.5 {
        return;
    }
    let p = ctx.opieces[k];
    let dx = p.x2 - p.x1;
    let dy = p.y2 - p.y1;
    let len = (dx * dx + dy * dy).sqrt();
    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;
    let lim = len * 0.5;
    // the point t along and o across
    let at_t = |t: f64, o: f64| (p.x1 + ux * t + nx * o, p.y1 + uy * t + ny * o);
    let mut poly: Vec<(f64, f64)> = Vec::new();
    for c in 0..4 {
        let w = if c == 0 || c == 3 { w0 } else { w1 };
        let o = if c < 2 { w } else { -w };
        let t = if c == 0 || c == 3 { s0 + slide(m0, ux, uy, o, lim) } else { s1 + slide(m1, ux, uy, o, lim) };
        let q = at_t(t, o);
        poly.push((q.0 - ox, q.1 - oy));
    }
    let at = start(b);
    b.mat = MAT_STREET;
    pv.lay(b, hn, 1, rank_of(&p), &poly, LIFT_O_ASPHALT, surface_colour(pal, p.road));
    if pv.gathering {
        return;
    }
    let run = Run::new(p.x1, p.y1, ux, uy, p.hw);
    data_road(b, at, ox, oy, &run, junctions);
    let gate = gate_near(ctx, p.x1, p.y1, p.x2, p.y2, TAPER);
    if whole(b) {
        for i in at.0..b.positions.len() {
            let (x, y) = at_of(b, i, ox, oy);
            let t = (((x - p.x1) * ux + (y - p.y1) * uy - s0) / (s1 - s0)).max(0.0).min(1.0);
            let mut ragged = (b.smooth_colors[i].b as f64) / 255.0;
            if let Some(n) = gate {
                // below zero: how far the road has become a street (no ragged edge, the street's tone)
                let near = 1.0 - (from_gate(&n, x, y) / TAPER).min(1.0);
                if near > 0.0 {
                    ragged = -near;
                }
            }
            b.smooth_normals[i] = Vec3::new(part(w0 + (w1 - w0) * t), code_part(p.road), ragged as f32);
        }
    }
    if !detail {
        return;
    }
    let band = band_of(p.road);
    for side in 0..2 {
        let s = if side == 0 { 1.0 } else { -1.0 };
        let t0 = s0 + slide(m0, ux, uy, w0 * s, lim);
        let t1 = s1 + slide(m1, ux, uy, w1 * s, lim);
        let a = at_t(t0, w0 * s);
        let c = at_t(t1, w1 * s);
        let ex = c.0 - a.0;
        let ey = c.1 - a.1;
        let el = (ex * ex + ey * ey).sqrt();
        if el < 0.5 {
            continue;
        }
        let mx = -ey / el * s;
        let my = ex / el * s;
        let ext0 = t0 - (s0 + slide(m0, ux, uy, (w0 + band) * s, lim));
        let ext1 = s1 + slide(m1, ux, uy, (w1 + band) * s, lim) - t1;
        let from = start(b);
        verge(b, hn, ox, oy, a.0, a.1, c.0, c.1, mx, my, band, LIFT_O_ASPHALT - 0.15, ext0, ext1, pal.apron);
        shoulder_data(b, from, ctx, p.road);
    }
}

// What a verge just laid says of the asphalt road it borders (see the header).
fn shoulder_data(b: &mut Batch, at: (usize, usize), ctx: &Ctx, road: u8) {
    if !whole(b) {
        return;
    }
    for i in at.0..b.positions.len() {
        let q = b.positions[i];
        let deck = on_deck(ctx, (q.x as f64) * 100.0, (q.z as f64) * 100.0);
        let t = (b.smooth_normals[i].x as f64) * (1.0 - deck);
        b.smooth_normals[i] = Vec3::new(t as f32, code_part(road), 0.0);
    }
}

// A highway or a country road outside the towns. Before a town's gate it comes to the width of the street that begins there.
fn paved_piece(b: &mut Batch, pv: &mut Paving, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], ox: f64, oy: f64, k: usize, junctions: &Vec<(f64, f64, f64)>, detail: bool) {
    let p = ctx.opieces[k];
    let dx = p.x2 - p.x1;
    let dy = p.y2 - p.y1;
    let len = (dx * dx + dy * dy).sqrt();
    let ux = dx / len;
    let uy = dy / len;
    let mut m0 = mitre_at(ctx, p.x1, p.y1, ux, uy);
    let mut m1 = mitre_at(ctx, p.x2, p.y2, -ux, -uy);
    let gate = gate_near(ctx, p.x1, p.y1, p.x2, p.y2, TAPER);
    let n = match gate {
        Some(n) => n,
        None => {
            paved_stretch(b, pv, ctx, pal, hn, ox, oy, k, 0.0, p.hw, len, p.hw, m0, m1, junctions, detail);
            return;
        }
    };
    if m0.is_none() {
        m0 = gate_mitre(ctx, p.x1, p.y1, ux, uy);
    }
    if m1.is_none() {
        m1 = gate_mitre(ctx, p.x2, p.y2, -ux, -uy);
    }
    let widest = p.hw.max(n.hwb) + band_of(p.road);
    let cuts = clear_cuts(&gate_cuts(&n, p.x1, p.y1, p.x2, p.y2, len, TAPER), m0, m1, ux, uy, len, widest);
    let width = |t: f64| n.hwb + (p.hw - n.hwb) * (from_gate(&n, p.x1 + ux * t, p.y1 + uy * t) / TAPER).min(1.0);
    for c in 1..cuts.len() {
        let t0 = cuts[c - 1];
        let t1 = cuts[c];
        paved_stretch(b, pv, ctx, pal, hn, ox, oy, k, t0, width(t0), t1, width(t1), if c == 1 { m0 } else { None }, if c + 1 == cuts.len() { m1 } else { None }, junctions, detail);
    }
}

// The ends and junctions of asphalt within `reach` of (x, y): where they are and how far the asphalt goes.
fn asphalt_near(ctx: &Ctx, x: f64, y: f64, reach: f64) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    for k in 0..ctx.onodes.len() {
        let n = ctx.onodes[k];
        if (n.gate || n.road != STREET && n.road <= PAVED) && (n.x - x).abs() < reach && (n.y - y).abs() < reach {
            out.push([n.x, n.y, if n.kind == 2 { n.hw * 1.4 } else { 20.0 }]);
        }
    }
    out
}

// How far a loose road at (x, y) lies below the lift it has where it joins asphalt.
fn sunk(asphalt: &Vec<[f64; 3]>, x: f64, y: f64, road: u8) -> f64 {
    let mut away: f64 = 1.0;
    for k in 0..asphalt.len() {
        let a = asphalt[k];
        let d = ((x - a[0]) * (x - a[0]) + (y - a[1]) * (y - a[1])).sqrt();
        away = away.min(((d - a[2]) / RAMP).max(0.0));
    }
    away * if road == GRAVEL { LIFT_GRAVEL - LOW_GRAVEL } else { LIFT_EARTH - LOW_EARTH }
}

// Loose roads that meet lie over each other, as what the shader leaves out of one shows the other. So that no two share a plane, each
// arm of a junction lies a step above the one before it: by where the arms lie in the world, so that every chunk says the same. How
// far piece p is raised at the junction (x, y) it ends at. A track that comes to a gravel road's patch lies under that, and goes down.
fn arm_step(ctx: &Ctx, p: &OPiece, x: f64, y: f64) -> f64 {
    let mut under = 0;
    let mut patch = p.road;
    for k in 0..ctx.opieces.len() {
        let o = ctx.opieces[k];
        if o.road <= PAVED || !ends_at(&o, x, y) {
            continue;
        }
        patch = patch.min(o.road);
        if o.road == p.road && rank_of(p).over(&rank_of(&o)) {
            under += 1;
        }
    }
    (under as f64) * if patch < p.road { -ARM_STEP } else { ARM_STEP }
}

fn ends_at(o: &OPiece, x: f64, y: f64) -> bool {
    (o.x1 - x).abs() < 1.5 && (o.y1 - y).abs() < 1.5 || (o.x2 - x).abs() < 1.5 && (o.y2 - y).abs() < 1.5
}

// From the end (x, y) of piece k on along the loose road, round its bends, to the next junction: how far away it is and how far the arm
// that comes to it from here is raised there. Where none is near, or the road ends or becomes asphalt before it: no step, out of reach.
fn next_step(ctx: &Ctx, k: usize, x: f64, y: f64) -> (f64, f64) {
    let mut at = k;
    let mut ex = x;
    let mut ey = y;
    let mut away = 0.0;
    while away < HOLD + LET_GO {
        let mut arms = 0;
        let mut on = at;
        for m in 0..ctx.opieces.len() {
            if ends_at(&ctx.opieces[m], ex, ey) {
                arms += 1;
                if m != at {
                    on = m;
                }
            }
        }
        if arms > 2 {
            return (away, arm_step(ctx, &ctx.opieces[at], ex, ey));
        }
        let o = ctx.opieces[on];
        if on == at || o.road <= PAVED {
            break;
        }
        away += ((o.x2 - o.x1) * (o.x2 - o.x1) + (o.y2 - o.y1) * (o.y2 - o.y1)).sqrt();
        let first = (o.x1 - ex).abs() < 1.5 && (o.y1 - ey).abs() < 1.5;
        ex = if first { o.x2 } else { o.x1 };
        ey = if first { o.y2 } else { o.y1 };
        at = on;
    }
    (HOLD + LET_GO, 0.0)
}

// How far a loose road is raised where the junctions on its two sides are `a.0` and `b.0` away and raise it by `a.1` and `b.1`.
fn raised(a: (f64, f64), b: (f64, f64)) -> f64 {
    let end = HOLD + LET_GO;
    let (da, db) = (a.0.min(end), b.0.min(end));
    let over = (0.5 + (da - db) / (2.0 * HAND_OVER)).max(0.0).min(1.0);
    let held = |d: f64| ((end - d) / LET_GO).min(1.0);
    a.1 * held(da) * (1.0 - over) + b.1 * held(db) * over
}

// A gravel road or a dirt track: flat in the middle, its sides falling to the ground at the outer edge of its band. The shader leaves
// out what is grass. Where it meets asphalt, some of it lies on that.
fn loose_piece(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], ox: f64, oy: f64, k: usize, junctions: &Vec<(f64, f64, f64)>) {
    let p = ctx.opieces[k];
    let dx = p.x2 - p.x1;
    let dy = p.y2 - p.y1;
    let len = (dx * dx + dy * dy).sqrt();
    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;
    let mut m0 = mitre_at(ctx, p.x1, p.y1, ux, uy);
    let mut m1 = mitre_at(ctx, p.x2, p.y2, -ux, -uy);
    if m0.is_none() {
        m0 = gate_mitre(ctx, p.x1, p.y1, ux, uy);
    }
    if m1.is_none() {
        m1 = gate_mitre(ctx, p.x2, p.y2, -ux, -uy);
    }
    let lim = len * 0.5;
    let lift = if p.road == GRAVEL { LIFT_GRAVEL } else { LIFT_EARTH };
    let step0 = next_step(ctx, k, p.x1, p.y1);
    let step1 = next_step(ctx, k, p.x2, p.y2);
    let band = band_of(p.road);
    let run = Run::new(p.x1, p.y1, ux, uy, p.hw);
    let mut none: Vec<u8> = Vec::new();
    let asphalt = asphalt_near(ctx, (p.x1 + p.x2) * 0.5, (p.y1 + p.y2) * 0.5, len * 0.5 + 500.0);
    // into a town's gate it widens to the street's width, so that no corner of the asphalt is left standing beside it
    let mouth = match gate_near(ctx, p.x1, p.y1, p.x2, p.y2, FLARE) {
        Some(n) => if n.hwb > p.hw + 1.0 { Some(n) } else { None },
        None => None,
    };
    let cuts = match mouth {
        Some(n) => clear_cuts(&gate_cuts(&n, p.x1, p.y1, p.x2, p.y2, len, FLARE), m0, m1, ux, uy, len, p.hw.max(n.hwb) + band),
        None => vec![0.0, len],
    };
    let width = |t: f64| match mouth {
        Some(n) => p.hw + (n.hwb - p.hw) * (1.0 - from_gate(&n, p.x1 + ux * t, p.y1 + uy * t) / FLARE).max(0.0),
        None => p.hw,
    };
    for c in 1..cuts.len() {
        let t0 = cuts[c - 1];
        let t1 = cuts[c];
        let run_t = t1 - t0;
        if run_t < 0.5 {
            continue;
        }
        let h0 = width(t0);
        let h1 = width(t1);
        let from = if t0 <= 0.0 { m0 } else { None };
        let to = if t1 >= len { m1 } else { None };
        for strip in 0..3 {
            // the middle, then the two sides
            let s = if strip == 2 { -1.0 } else { 1.0 };
            let mut poly: Vec<(f64, f64)> = Vec::new();
            for q in 0..4 {
                let h = if q == 0 || q == 3 { h0 } else { h1 };
                let inner = if strip == 0 { -(h - LOOSE_EDGE) } else { (h - LOOSE_EDGE) * s };
                let outer = if strip == 0 { h - LOOSE_EDGE } else { (h + band) * s };
                let o = if q < 2 { outer } else { inner };
                let t = if q == 0 || q == 3 { t0 + slide(from, ux, uy, o, lim) } else { t1 + slide(to, ux, uy, o, lim) };
                poly.push((p.x1 + ux * t + nx * o - ox, p.y1 + uy * t + ny * o - oy));
            }
            // a side falls straight across from its inner edge, which leans where the road widens
            let lean = h1 - h0;
            let long = (run_t * run_t + lean * lean).sqrt();
            let mx = (nx * s * run_t - ux * lean) / long;
            let my = (ny * s * run_t - uy * lean) / long;
            let fall = if strip == 0 { 0.0 } else { (lift - VERGE_FOOT) / ((LOOSE_EDGE + band) * run_t / long) };
            let edge = (h0 - LOOSE_EDGE) * s;
            let at = start(b);
            b.mat = MAT_STREET;
            road_slope(b, hn, &mut none, &poly, lift, -mx * fall, -my * fall, p.x1 + ux * t0 + nx * edge - ox, p.y1 + uy * t0 + ny * edge - oy, surface_colour(pal, p.road), false);
            data_road(b, at, ox, oy, &run, junctions);
            if whole(b) {
                for i in at.0..b.positions.len() {
                    let (x, y) = at_of(b, i, ox, oy);
                    let along = (((x - p.x1) * ux + (y - p.y1) * uy - t0) / run_t).max(0.0).min(1.0);
                    let across = ((x - p.x1) * nx + (y - p.y1) * ny).abs() - (h0 + lean * along - LOOSE_EDGE);
                    let level = 1.0 - (across / (LOOSE_EDGE + band)).max(0.0).min(1.0);
                    let t = ((x - p.x1) * ux + (y - p.y1) * uy).max(0.0).min(len);
                    let step = raised((step0.0 + t, step0.1), (step1.0 + len - t, step1.1));
                    b.positions[i].y += ((step - sunk(&asphalt, x, y, p.road) * level) * 0.01) as f32;
                    let q = b.positions[i];
                    let deck = on_deck(ctx, (q.x as f64) * 100.0, (q.z as f64) * 100.0);
                    b.smooth_normals[i] = Vec3::new(part(h0 + lean * along), code_part(p.road), deck as f32);
                }
            }
        }
    }
    spill(b, ctx, pal, hn, ox, oy, k, p.x1, p.y1, ux, uy, junctions);
    spill(b, ctx, pal, hn, ox, oy, k, p.x2, p.y2, -ux, -uy, junctions);
}

// Gravel (earth) carried out onto the asphalt, where the loose road of piece k, leaving (x, y) along (gx, gy), meets one there.
fn spill(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], ox: f64, oy: f64, k: usize, x: f64, y: f64, gx: f64, gy: f64, junctions: &Vec<(f64, f64, f64)>) {
    let p = ctx.opieces[k];
    for m in 0..ctx.onodes.len() {
        let n = ctx.onodes[m];
        // (a town's gate is such a joint too: the street there is asphalt)
        let asphalt = n.gate || n.road != STREET && n.road <= PAVED;
        if !asphalt || (n.x - x).abs() > 1.5 || (n.y - y).abs() > 1.5 {
            continue;
        }
        // where the asphalt ends along the loose road: at its own end on a joint; at a junction the other road's half width away, more
        // when the two meet at a slant
        let mut reach = 0.0;
        if n.kind == 2 {
            let mut sine = 1.0;
            for q in 0..ctx.opieces.len() {
                let a = ctx.opieces[q];
                if a.road == STREET || a.road > PAVED || !((a.x1 - x).abs() < 1.5 && (a.y1 - y).abs() < 1.5 || (a.x2 - x).abs() < 1.5 && (a.y2 - y).abs() < 1.5) {
                    continue;
                }
                let ax = a.x2 - a.x1;
                let ay = a.y2 - a.y1;
                sine = ((gx * ay - gy * ax) / (ax * ax + ay * ay).sqrt()).abs();
                break;
            }
            reach = n.hw / sine.max(0.7);
        }
        // (what two roads spill at one place lies over each other too)
        let mut under = 0;
        for q in 0..ctx.opieces.len() {
            let o = ctx.opieces[q];
            if o.road > PAVED && ends_at(&o, x, y) && rank_of(&p).over(&rank_of(&o)) {
                under += 1;
            }
        }
        let lift = LIFT_O_ASPHALT + 0.3 + (under as f64) * ARM_STEP;
        let near = reach - SPILL;
        let far = reach + 14.0;
        // (at a town's gate the loose road has come to the street's width)
        let hw = if n.gate { p.hw.max(n.hwb) } else { p.hw };
        // (wider than the road, so that the ragged side of what is spilt ends it and not the polygon's; `across` reaches 196)
        let side = hw + (190.0 - hw).min(35.0).max(0.0);
        let poly = vec![
            (x + gx * near - gy * side - ox, y + gy * near + gx * side - oy),
            (x + gx * far - gy * side - ox, y + gy * far + gx * side - oy),
            (x + gx * far + gy * side - ox, y + gy * far - gx * side - oy),
            (x + gx * near + gy * side - ox, y + gy * near - gx * side - oy),
        ];
        let mut none: Vec<u8> = Vec::new();
        let at = start(b);
        b.mat = MAT_STREET;
        road_slope(b, hn, &mut none, &poly, lift, 0.0, 0.0, 0.0, 0.0, surface_colour(pal, p.road), false);
        // (the same junctions as the road beneath, so that its wheel tracks are as worn and no edge of this shows in them)
        data_road(b, at, ox, oy, &Run::new(x, y, gx, gy, hw), junctions);
        if whole(b) {
            let code = if p.road == GRAVEL { CODE_SPILL_GRAVEL } else { CODE_SPILL_EARTH };
            for i in at.0..b.positions.len() {
                let (qx, qy) = at_of(b, i, ox, oy);
                let amount = (((qx - x) * gx + (qy - y) * gy - near) / SPILL).max(0.0).min(1.0);
                b.smooth_normals[i] = Vec3::new(part(hw), code_part(code), amount as f32);
            }
        }
        return;
    }
}

// Where a street piece of width hw goes on at (x, y) as a narrower one (the steps of a wide road into a town): the narrower half width.
fn narrows_at(ctx: &Ctx, x: f64, y: f64, hw: f64) -> Option<f64> {
    if !ctx.seed.laid() {
        return None;
    }
    for k in 0..ctx.onodes.len() {
        let n = ctx.onodes[k];
        if n.kind == 1 && !n.gate && n.road == STREET && (n.x - x).abs() < 1.5 && (n.y - y).abs() < 1.5 && n.hwa.min(n.hwb) < hw - 1.0 {
            return Some(n.hwa.min(n.hwb));
        }
    }
    None
}

// A street of an island with roads that does not keep its shape from end to end. Within NOSE of a town's gate the pavement and its
// gravel widen from nothing beside the asphalt; where the next piece is narrower (n0 at its start, n1 at its end) it comes to that
// width over STEP_OVER.
fn shaped_street(b: &mut Batch, pv: &mut Paving, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], ox: f64, oy: f64, k: usize, gate: Option<ONode>, n0: Option<f64>, n1: Option<f64>, junctions: &Vec<(f64, f64, f64)>, detail: bool) {
    let p = ctx.opieces[k];
    let dx = p.x2 - p.x1;
    let dy = p.y2 - p.y1;
    let len = (dx * dx + dy * dy).sqrt();
    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;
    let lim = len * 0.5;
    let mut m0 = mitre_at(ctx, p.x1, p.y1, ux, uy);
    let mut m1 = mitre_at(ctx, p.x2, p.y2, -ux, -uy);
    if m0.is_none() {
        m0 = gate_mitre(ctx, p.x1, p.y1, ux, uy);
    }
    if m1.is_none() {
        m1 = gate_mitre(ctx, p.x2, p.y2, -ux, -uy);
    }
    let at_t = |t: f64, o: f64| (p.x1 + ux * t + nx * o, p.y1 + uy * t + ny * o);
    let run = Run::new(p.x1, p.y1, ux, uy, p.hw);
    let over = STEP_OVER.min(if n0.is_some() && n1.is_some() { len * 0.5 } else { len });
    let mut cuts = match gate {
        Some(n) => gate_cuts(&n, p.x1, p.y1, p.x2, p.y2, len, NOSE),
        None => vec![0.0, len],
    };
    if n0.is_some() {
        cuts.push(over);
    }
    if n1.is_some() {
        cuts.push(len - over);
    }
    for i in 1..cuts.len() {
        let mut j = i;
        while j > 0 && cuts[j - 1] > cuts[j] {
            let v = cuts[j];
            cuts[j] = cuts[j - 1];
            cuts[j - 1] = v;
            j -= 1;
        }
    }
    let cuts = clear_cuts(&cuts, m0, m1, ux, uy, len, p.hw + band_of(STREET) + VERGE_W_ORG);
    // how much of the pavement's width there is at t, and half the asphalt's there
    let share = |t: f64| match gate {
        Some(n) => (from_gate(&n, p.x1 + ux * t, p.y1 + uy * t) / NOSE).min(1.0),
        None => 1.0,
    };
    let half = |t: f64| {
        let mut h = p.hw;
        if let Some(w) = n0 {
            h = h.min(w + (p.hw - w) * (t / over).max(0.0).min(1.0));
        }
        if let Some(w) = n1 {
            h = h.min(w + (p.hw - w) * ((len - t) / over).max(0.0).min(1.0));
        }
        h
    };
    for c in 1..cuts.len() {
        let t0 = cuts[c - 1];
        let t1 = cuts[c];
        if t1 - t0 < 0.5 {
            continue;
        }
        let from = if t0 <= 0.0 { m0 } else { None };
        let to = if t1 >= len { m1 } else { None };
        let h0 = half(t0);
        let h1 = half(t1);
        let wide0 = h0 + 1.0 + (band_of(STREET) - 1.0) * share(t0);
        let wide1 = h1 + 1.0 + (band_of(STREET) - 1.0) * share(t1);
        for layer in 0..2 {
            if layer == 0 && !detail {
                continue;
            }
            let w0 = if layer == 0 { wide0 } else { h0 };
            let w1 = if layer == 0 { wide1 } else { h1 };
            let mut poly: Vec<(f64, f64)> = Vec::new();
            for q in 0..4 {
                let w = if q == 0 || q == 3 { w0 } else { w1 };
                let o = if q < 2 { w } else { -w };
                let t = if q == 0 || q == 3 { t0 + slide(from, ux, uy, o, lim) } else { t1 + slide(to, ux, uy, o, lim) };
                let at = at_t(t, o);
                poly.push((at.0 - ox, at.1 - oy));
            }
            let at = start(b);
            b.mat = if layer == 0 { MAT_KERB } else { MAT_STREET };
            let lift = if layer == 0 { LIFT_O_SHOULDER } else { LIFT_O_ASPHALT };
            pv.lay(b, hn, layer, rank_of(&p), &poly, lift, if layer == 0 { pal.kerb } else { pal.asphalt });
            if pv.gathering {
                continue;
            }
            if layer == 0 {
                data_kerb(b, at, ox, oy, &run, KERB_BAND);
            } else {
                data_road(b, at, ox, oy, &run, junctions);
            }
            if whole(b) {
                for i in at.0..b.positions.len() {
                    let (x, y) = at_of(b, i, ox, oy);
                    let along = (((x - p.x1) * ux + (y - p.y1) * uy - t0) / (t1 - t0)).max(0.0).min(1.0);
                    b.smooth_normals[i] = Vec3::new(part(h0 + (h1 - h0) * along), 0.0, 0.0);
                }
            }
        }
        if !detail || pv.gathering {
            continue;
        }
        for side in 0..2 {
            let s = if side == 0 { 1.0 } else { -1.0 };
            let a = at_t(t0 + slide(from, ux, uy, h0 * s, lim), h0 * s);
            let e = at_t(t1 + slide(to, ux, uy, h1 * s, lim), h1 * s);
            riser(b, hn, ox, oy, a.0, a.1, e.0, e.1, nx * s, ny * s, LIFT_O_SHOULDER - 0.2, LIFT_O_ASPHALT - RISER_UNDER, ROAD_RISER, pal.asphalt);
            let q0 = t0 + slide(from, ux, uy, wide0 * s, lim);
            let q1 = t1 + slide(to, ux, uy, wide1 * s, lim);
            let a = at_t(q0, wide0 * s);
            let e = at_t(q1, wide1 * s);
            let ex = e.0 - a.0;
            let ey = e.1 - a.1;
            let el = (ex * ex + ey * ey).sqrt();
            if el < 0.5 {
                continue;
            }
            let mx = -ey / el * s;
            let my = ex / el * s;
            let ext0 = q0 - (t0 + slide(from, ux, uy, (wide0 + VERGE_W_ORG) * s, lim));
            let ext1 = t1 + slide(to, ux, uy, (wide1 + VERGE_W_ORG) * s, lim) - q1;
            verge(b, hn, ox, oy, a.0, a.1, e.0, e.1, mx, my, VERGE_W_ORG, LIFT_O_SHOULDER, ext0, ext1, pal.kerb);
        }
    }
}

// Piece k of the organic streets in the richer look: the pavement band and the asphalt, their ends mitred where the street carries
// on, the face at the asphalt's edge and the gravel beside the pavement. Lift is marked by the plain shapes, as without the look.
// A road outside the towns is drawn by paved_piece or loose_piece.
pub fn organic_piece(b: &mut Batch, pv: &mut Paving, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], lifts: &mut Vec<u8>, ox: f64, oy: f64, k: usize, junctions: &Vec<(f64, f64, f64)>, detail: bool) {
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
    if pv.gathering && p.road > PAVED {
        return;
    }
    if !pv.gathering && detail && p.road <= PAVED {
        town::mark_poly(lifts, &town::clip_chunk(&town::strip(p.x1, p.y1, p.x2, p.y2, p.hw + band, ox, oy)), LIFT_O_SHOULDER);
    }
    if !pv.gathering {
        town::mark_poly(lifts, &town::clip_chunk(&town::strip(p.x1, p.y1, p.x2, p.y2, p.hw, ox, oy)), town::lift_of(p.road));
    }
    if p.road > PAVED {
        loose_piece(b, ctx, pal, hn, ox, oy, k, junctions);
        return;
    }
    if p.road != STREET {
        paved_piece(b, pv, ctx, pal, hn, ox, oy, k, junctions, detail);
        return;
    }
    let gate = gate_near(ctx, p.x1, p.y1, p.x2, p.y2, NOSE);
    let n0 = narrows_at(ctx, p.x1, p.y1, p.hw);
    let n1 = narrows_at(ctx, p.x2, p.y2, p.hw);
    if gate.is_some() || n0.is_some() || n1.is_some() {
        shaped_street(b, pv, ctx, pal, hn, ox, oy, k, gate, n0, n1, junctions, detail);
        return;
    }
    let m0 = mitre_at(ctx, p.x1, p.y1, ux, uy);
    let m1 = mitre_at(ctx, p.x2, p.y2, -ux, -uy);
    let lim = len * 0.5;
    let mut run = Run::new(p.x1, p.y1, ux, uy, p.hw);
    for layer in 0..2 {
        if layer == 0 && !detail {
            continue;
        }
        let w = if layer == 0 { p.hw + band } else { p.hw };
        let lift = if layer == 0 { LIFT_O_SHOULDER } else { LIFT_O_ASPHALT };
        let mut poly: Vec<(f64, f64)> = Vec::new();
        for c in 0..4 {
            let o = if c == 0 || c == 1 { w } else { -w };
            let t = if c == 0 || c == 3 { slide(m0, ux, uy, o, lim) } else { len + slide(m1, ux, uy, o, lim) };
            poly.push((p.x1 + ux * t + nx * o - ox, p.y1 + uy * t + ny * o - oy));
        }
        let at = start(b);
        b.mat = if layer == 0 { MAT_KERB } else { MAT_STREET };
        pv.lay(b, hn, layer, rank_of(&p), &poly, lift, if layer == 1 { surface_colour(pal, p.road) } else { pal.kerb });
        if pv.gathering {
            continue;
        }
        if layer == 0 {
            data_kerb(b, at, ox, oy, &run, KERB_BAND);
        } else {
            run.wear = 1.0;
            data_road(b, at, ox, oy, &run, junctions);
        }
    }
    if !detail || pv.gathering {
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
        riser(b, hn, ox, oy, p.x1 + ux * t0 + nx * o, p.y1 + uy * t0 + ny * o, p.x1 + ux * t1 + nx * o, p.y1 + uy * t1 + ny * o, mx, my, LIFT_O_SHOULDER - 0.2, LIFT_O_ASPHALT - RISER_UNDER, ROAD_RISER, pal.asphalt);
        // the gravel outside the pavement
        let o = (p.hw + SHOULDER) * s;
        let oo = (p.hw + SHOULDER + VERGE_W_ORG) * s;
        let t0 = slide(m0, ux, uy, o, lim);
        let t1 = len + slide(m1, ux, uy, o, lim);
        let ext0 = t0 - slide(m0, ux, uy, oo, lim);
        let ext1 = len + slide(m1, ux, uy, oo, lim) - t1;
        verge(b, hn, ox, oy, p.x1 + ux * t0 + nx * o, p.y1 + uy * t0 + ny * o, p.x1 + ux * t1 + nx * o, p.y1 + uy * t1 + ny * o, mx, my, VERGE_W_ORG, LIFT_O_SHOULDER, ext0, ext1, pal.kerb);
    }
}

// A disc or a wedge of a node outside the towns, one layer of it. Its asphalt is laid only where no road that reaches it goes on
// (paving.rs); round a disc a gravel shoulder. A loose one is a patch wider than the road, ragged at its rim. It falls to the ground there
// as the sides of the roads do: no spot is farther across a road than from the node, so it is under them everywhere.
fn outer_node(b: &mut Batch, pv: &mut Paving, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], ox: f64, oy: f64, n: &ONode, poly: &Vec<(f64, f64)>, layer: i32) {
    let loose = n.road > PAVED;
    let band = band_of(n.road);
    let mut none: Vec<u8> = Vec::new();
    if pv.gathering && (loose || layer == 0) {
        return;
    }
    if layer == 0 {
        if n.kind != 2 {
            return;
        }
        // `poly` is the disc with its shoulder: the asphalt's rim is inside it
        let share = n.hw / (n.hw + band);
        let sides = poly.len();
        let cx = n.x - ox;
        let cy = n.y - oy;
        for q in 0..sides {
            let a = (cx + (poly[q].0 - cx) * share + ox, cy + (poly[q].1 - cy) * share + oy);
            let r = (q + 1) % sides;
            let c = (cx + (poly[r].0 - cx) * share + ox, cy + (poly[r].1 - cy) * share + oy);
            let mut mx = (a.0 + c.0) * 0.5 - n.x;
            let mut my = (a.1 + c.1) * 0.5 - n.y;
            let l = (mx * mx + my * my).sqrt();
            if l < 1.0 {
                continue;
            }
            mx /= l;
            my /= l;
            let e = band * 0.199;
            let from = start(b);
            verge(b, hn, ox, oy, a.0, a.1, c.0, c.1, mx, my, band, LIFT_O_ASPHALT - 0.2, e, e, pal.apron);
            shoulder_data(b, from, ctx, n.road);
        }
        return;
    }
    let mut shape: Vec<(f64, f64)> = Vec::new();
    let grow = if loose && n.kind == 2 { (n.hw + band) / n.hw } else { 1.0 };
    for q in 0..poly.len() {
        shape.push((n.x - ox + (poly[q].0 - (n.x - ox)) * grow, n.y - oy + (poly[q].1 - (n.y - oy)) * grow));
    }
    let lift = if n.road > GRAVEL { LIFT_EARTH - PATCH_DROP } else if loose { LIFT_GRAVEL - PATCH_DROP } else { LIFT_O_ASPHALT };
    let at = start(b);
    b.mat = MAT_STREET;
    let asphalt = if loose { asphalt_near(ctx, n.x, n.y, 500.0) } else { Vec::new() };
    let mut rims: Vec<(usize, f64, f64, f64, f64)> = Vec::new(); // of a side: its first vertex, the way out, where it starts and how wide it is
    let falls = loose && n.kind == 2 && n.hw > LOOSE_EDGE;
    if falls {
        let (cx, cy) = (n.x - ox, n.y - oy);
        let sides = shape.len();
        let share = (n.hw - LOOSE_EDGE) / (n.hw + band);
        let mut deck: Vec<(f64, f64)> = Vec::new();
        for q in 0..sides {
            deck.push((cx + (shape[q].0 - cx) * share, cy + (shape[q].1 - cy) * share));
        }
        road_slope(b, hn, &mut none, &deck, lift, 0.0, 0.0, 0.0, 0.0, surface_colour(pal, n.road), false);
        for q in 0..sides {
            let r = (q + 1) % sides;
            let mx = (deck[q].0 + deck[r].0) * 0.5 - cx;
            let my = (deck[q].1 + deck[r].1) * 0.5 - cy;
            let l = (mx * mx + my * my).sqrt();
            if l < 1.0 {
                continue;
            }
            let fall = (lift - (VERGE_FOOT - PATCH_DROP)) / (l / share - l);
            rims.push((b.positions.len(), mx / l, my / l, l, l / share - l));
            let side = vec![deck[q], shape[q], shape[r], deck[r]];
            road_slope(b, hn, &mut none, &side, lift, -mx / l * fall, -my / l * fall, deck[q].0, deck[q].1, surface_colour(pal, n.road), false);
        }
    } else if loose {
        road_slope(b, hn, &mut none, &shape, lift, 0.0, 0.0, 0.0, 0.0, surface_colour(pal, n.road), false);
    } else {
        pv.lay(b, hn, 1, node_rank(n), &shape, lift, surface_colour(pal, n.road));
    }
    if pv.gathering || !in_step(b, at) {
        return;
    }
    let code = if n.road == GRAVEL { CODE_DISC_GRAVEL } else if loose { CODE_DISC_TRACK } else { n.road };
    for i in at.0..b.positions.len() {
        let (x, y) = at_of(b, i, ox, oy);
        let d = ((x - n.x) * (x - n.x) + (y - n.y) * (y - n.y)).sqrt();
        if loose {
            // (by the same measure as its faces fall)
            let mut level = 1.0;
            for q in 0..rims.len() {
                if i >= rims[q].0 {
                    let out = (x - n.x) * rims[q].1 + (y - n.y) * rims[q].2 - rims[q].3;
                    level = 1.0 - (out / rims[q].4).max(0.0).min(1.0);
                }
            }
            b.positions[i].y -= (sunk(&asphalt, x, y, n.road) * level * 0.01) as f32;
        }
        let q = b.positions[i];
        // (normal z: the whole ragged edge for asphalt, the deck for the loose ones)
        let third = if loose { on_deck(ctx, (q.x as f64) * 100.0, (q.z as f64) * 100.0) } else { 1.0 };
        b.smooth_colors.push(Color::rgb(signed(d), 0, 0));
        b.smooth_normals.push(Vec3::new(part(n.hw), code_part(code), third as f32));
    }
}

// A disc (or a wedge) of a node, one layer of it, in the richer look: `poly` is the shape the plain look draws, chunk-local.
pub fn organic_node(b: &mut Batch, pv: &mut Paving, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], lifts: &mut Vec<u8>, ox: f64, oy: f64, k: usize, poly: &Vec<(f64, f64)>, layer: i32) {
    let n = ctx.onodes[k];
    let lift = if layer == 0 { LIFT_O_SHOULDER } else { town::lift_of(n.road) };
    if !pv.gathering {
        town::mark_poly(lifts, &town::clip_chunk(poly), lift);
    }
    // (nor where a road of the island comes in at a town's gate: the two arms are mitred there)
    if mitred(ctx, k) || n.gate && ctx.seed.laid() && n.ax * n.bx + n.ay * n.by >= MITRE_MIN {
        return;
    }
    let at = start(b);
    if n.road != STREET {
        outer_node(b, pv, ctx, pal, hn, ox, oy, &n, poly, layer);
        return;
    }
    b.mat = if layer == 0 { MAT_KERB } else { MAT_STREET };
    pv.lay(b, hn, layer as usize, node_rank(&n), poly, lift, if layer == 0 { pal.kerb } else { pal.asphalt });
    if pv.gathering {
        return;
    }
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
            verge(b, hn, ox, oy, p0.0, p0.1, p1.0, p1.1, mx, my, VERGE_W_ORG, LIFT_O_SHOULDER, e, e, pal.kerb);
        } else {
            riser(b, hn, ox, oy, p0.0, p0.1, p1.0, p1.1, mx, my, LIFT_O_SHOULDER - 0.2, LIFT_O_ASPHALT - RISER_UNDER, ROAD_RISER, pal.asphalt);
        }
    }
}
