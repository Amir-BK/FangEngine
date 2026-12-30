// groundcover - the small plants near the camera in the richer look: grass tufts, flowers, ferns, reeds, dry tufts and pebbles on the
// ground, and sprays of leaves on the crowns of the near trees. A plant is one small shape (template) placed many times, each with its
// own place, turn, height and colour; the Vulkan example draws them instanced, shrinks them away with distance and sways them
// (plant.vert). Where they stand is a function of the place alone, read from a chunk built with everything: its heights, road cells,
// obstacles, ground colours and airfields. Nothing collides with them, and nothing here touches the world.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_GRASS, MAT_LEAF};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::biome::{biome_weights, SWAMP};
use worldgen::hash::{roll, Seed};
use worldgen::noise::vnoise2;
use worldgen::trees::{tree_style, PINE};
use worldgen::zones::spot_biome;

use crate::chunk::{surf, Chunk, LIFT_N, NODES};
use crate::foliage;
use crate::scatter;
use crate::gfx::Pal;
use crate::obstacle::{KIND_BOX, KIND_FENCE, KIND_POLE, KIND_ROCK, KIND_TRUNK};
use crate::scatter::on_kept;

pub const GRASS: usize = 0; // a tuft of short blades
pub const MEADOW: usize = 1; // taller blades and a few seed stalks
pub const FLOWER_WHITE: usize = 2;
pub const FLOWER_YELLOW: usize = 3;
pub const FLOWER_VIOLET: usize = 4;
pub const FERN: usize = 5;
pub const DRY: usize = 6; // the thin splayed tuft of dry ground
pub const REED: usize = 7;
pub const PEBBLE: usize = 8;
pub const TURF: usize = 9; // a patch of thin blades: what makes a meadow of the tufts; only near the camera
pub const SHRUB: usize = 10; // a bush of the wood's edge, waist high
// what people have planted (beds.rs)
pub const WHEAT: usize = 11; // a handful of stalks with nodding ears
pub const POTATO: usize = 12; // a low leafy plant with a few white flowers
pub const MAIZE: usize = 13; // one stem with long arching leaves, two cobs and a tassel
pub const DAHLIA: usize = 14; // a tall garden flower, in the colour of the plant
pub const MARIGOLD: usize = 15; // a low cushion of them
pub const CABBAGE: usize = 16;
pub const SPRAY: usize = 17; // leaves on a broadleaf crown
pub const NEEDLES: usize = 18; // drooping points on a pine's tiers
pub const HEDGE_SIDE: usize = 19; // leaves on the side of a hedge (hedge.rs)
pub const HEDGE_TOP: usize = 20; // and on its top
pub const KINDS: usize = 21;
pub const FIRST_CROWN: usize = SPRAY; // kinds from here on are on the trees and the hedges

pub const PATCHES: i32 = 4; // of turf, at most, to a spot
pub const STEP: f64 = 26.0; // one spot for a plant in every square of this side, game units

// One plant: x and y local to the chunk, h the height of its foot (game units), its turn about the vertical (256ths of a circle, from +x
// towards -y), a number that says how early it shrinks away, its size in game units, and its colour.
#[derive(Clone, Copy)]
pub struct Plant {
    pub kind: u8,
    pub turn: u8,
    pub rank: u8,
    pub size: u8,
    pub x: f64,
    pub y: f64,
    pub h: f64,
    pub col: Color,
}

// ---- the shapes --------------------------------------------------------------------------------------------------------

// Shapes are in units of the plant's size: x and z across, y up. A vertex colour is a factor on the plant's colour (200 is 1.0 in
// plant.vert), except for MAT_PLAIN triangles, whose colour is their own.
fn vert(b: &mut Batch, x: f64, y: f64, z: f64, n: Vec3, col: Color) -> u32 {
    let i = b.add_vertex(Vec3::new(x as f32, y as f32, z as f32));
    b.smooth_normals.push(n.normalized());
    b.smooth_colors.push(col);
    i
}

fn factor(f: f64) -> Color {
    let v = (f * 200.0).max(0.0).min(255.0) as u8;
    Color::rgb(v, v, v)
}

fn tint(r: f64, g: f64, b: f64) -> Color {
    let ch = |x: f64| (x * 200.0).max(0.0).min(255.0) as u8;
    Color::rgb(ch(r), ch(g), ch(b))
}

fn around(k: f64) -> (f64, f64) {
    let a = (k * 6.283185307179586) as f32;
    (cos(a) as f64, sin(a) as f64)
}

// A blade: a curved V-fold strip sunk slightly into the ground so slopes never show floating roots.
fn blade_tinted(b: &mut Batch, root: (f64, f64), out: (f64, f64), height: f64, width: f64, bend: f64, cr: f64, cg: f64, cb: f64) {
    let sdir = (-out.1, out.0);
    let side = (sdir.0 * width * 0.5, sdir.1 * width * 0.5);
    let nbl = Vec3::new((out.0 * 0.22 - sdir.0 * 0.34) as f32, 1.0, (out.1 * 0.22 - sdir.1 * 0.34) as f32);
    let nbr = Vec3::new((out.0 * 0.22 + sdir.0 * 0.34) as f32, 1.0, (out.1 * 0.22 + sdir.1 * 0.34) as f32);
    let nml = Vec3::new((out.0 * 0.52 - sdir.0 * 0.34) as f32, 0.88, (out.1 * 0.52 - sdir.1 * 0.34) as f32);
    let nmr = Vec3::new((out.0 * 0.52 + sdir.0 * 0.34) as f32, 0.88, (out.1 * 0.52 + sdir.1 * 0.34) as f32);
    let nt = Vec3::new((out.0 * 0.82) as f32, 0.72, (out.1 * 0.82) as f32);
    let mid = (root.0 + out.0 * bend * 0.35, root.1 + out.1 * bend * 0.35);
    let c_root = tint(0.36 * cr, 0.52 * cg, 0.42 * cb);
    let c_mid = tint(0.84 * cr, 0.96 * cg, 0.76 * cb);
    let c_tip = tint(1.04 * cr, 1.14 * cg, 0.74 * cb);
    let a = vert(b, root.0 - side.0, -0.08, root.1 - side.1, nbl, c_root);
    let c = vert(b, root.0 + side.0, -0.08, root.1 + side.1, nbr, c_root);
    let d = vert(b, mid.0 + side.0 * 0.7, height * 0.6, mid.1 + side.1 * 0.7, nmr, c_mid);
    let e = vert(b, mid.0 - side.0 * 0.7, height * 0.6, mid.1 - side.1 * 0.7, nml, c_mid);
    let tip = vert(b, root.0 + out.0 * bend, height, root.1 + out.1 * bend, nt, c_tip);
    b.add_quad(a, c, d, e, Color::WHITE);
    b.add_tri(e, d, tip, Color::WHITE);
}

fn blade(b: &mut Batch, root: (f64, f64), out: (f64, f64), height: f64, width: f64, bend: f64) {
    blade_tinted(b, root, out, height, width, bend, 1.0, 1.0, 1.0);
}

fn tuft(b: &mut Batch, blades: i32, spread: f64, width: f64, bend: f64, low: f64) {
    b.mat = MAT_GRASS;
    for i in 0..blades {
        let t = (i as f64) / (blades as f64);
        let out = around(t + 0.07 * roll(i, blades, 81));
        let far = spread * (0.25 + 0.75 * roll(i, blades, 82));
        let stalk_like = i % 6 == 5;
        let height = (low + (1.0 - low) * roll(i, blades, 83)) * if stalk_like { 1.18 } else { 1.0 };
        let v = roll(i, blades, 141);
        let (cr, cg, cb) = if stalk_like {
            (1.16, 1.08, 0.80)
        } else {
            (0.92 + 0.16 * v, 0.94 + 0.12 * v, 0.88 + 0.16 * (1.0 - v))
        };
        blade_tinted(b, (out.0 * far, out.1 * far), out, height, width, bend * (0.5 + roll(i, blades, 84)), cr, cg, cb);
    }
}

// A thin triangle from the ground to (x, y, z): a stalk.
fn stalk(b: &mut Batch, root: (f64, f64), x: f64, y: f64, z: f64, width: f64, low: Color, high: Color) {
    let n = Vec3::new(0.0, 1.0, 0.0);
    let a = vert(b, root.0 - width, 0.0, root.1, n, low);
    let c = vert(b, root.0 + width, 0.0, root.1, n, low);
    let tip = vert(b, x, y, z, n, high);
    b.add_tri(a, c, tip, Color::WHITE);
}

// A flower's head: four petals round a yellow heart, tilted a little towards +x.
fn head(b: &mut Batch, x: f64, y: f64, z: f64, r: f64, col: Color) {
    let n = Vec3::new(0.2, 1.0, 0.0);
    b.mat = MAT_PLAIN;
    let heart = vert(b, x, y + r * 0.2, z, n, Color::rgb(232, 190, 60));
    let mut ring = [0u32; 8];
    for k in 0..8 {
        let (c, s) = around((k as f64) / 8.0);
        let far = if k % 2 == 0 { r } else { r * 0.45 };
        ring[k] = vert(b, x + c * far, y - c * far * 0.2, z + s * far, n, col);
    }
    for k in 0..8 {
        b.add_tri(heart, ring[k], ring[(k + 1) % 8], Color::WHITE);
    }
}

fn flower(b: &mut Batch, petals: Color) {
    for i in 0..3 {
        let out = around((i as f64) / 3.0 + 0.11);
        let lean = 0.10 + 0.25 * roll(i, 5, 85);
        let height = 0.62 + 0.38 * roll(i, 5, 86);
        let x = out.0 * (0.1 + lean);
        let z = out.1 * (0.1 + lean);
        b.mat = MAT_GRASS;
        stalk(b, (out.0 * 0.1, out.1 * 0.1), x, height, z, 0.035, factor(0.8), factor(0.95));
        head(b, x, height, z, 0.21, petals);
    }
    b.mat = MAT_GRASS;
    for i in 0..4 {
        let out = around((i as f64) / 4.0 + 0.3);
        blade(b, (out.0 * 0.08, out.1 * 0.08), out, 0.42, 0.14, 0.22);
    }
}

// Six fronds that arch out and down, each a few broad leaflets along a midrib.
fn fern(b: &mut Batch) {
    b.mat = MAT_LEAF;
    for i in 0..6 {
        let out = around((i as f64) / 6.0 + 0.05 * roll(i, 6, 87));
        let side = (-out.1, out.0);
        let reach = 0.95 + 0.45 * roll(i, 6, 88);
        let top = 0.65 + 0.35 * roll(i, 6, 89);
        let n = Vec3::new((out.0 * 0.45) as f32, 1.0, (out.1 * 0.45) as f32);
        // the midrib: distance out, height, half width of the leaflets there
        let path: [[f64; 3]; 4] = [[0.05, 0.05, 0.03], [0.38, top, 0.27], [0.72, top * 0.92, 0.20], [1.0, top * 0.45, 0.02]];
        let mut spine = [0u32; 4];
        let mut left = [0u32; 4];
        let mut right = [0u32; 4];
        for k in 0..4 {
            let d = path[k][0] * reach;
            let w = path[k][2];
            let f = 0.78 + 0.16 * (k as f64);
            spine[k] = vert(b, out.0 * d, path[k][1], out.1 * d, n, factor(f * 0.85));
            left[k] = vert(b, out.0 * (d + 0.08) + side.0 * w, path[k][1] - 0.06, out.1 * (d + 0.08) + side.1 * w, n, factor(f * 1.08));
            right[k] = vert(b, out.0 * (d + 0.08) - side.0 * w, path[k][1] - 0.06, out.1 * (d + 0.08) - side.1 * w, n, factor(f * 1.08));
        }
        for k in 0..3 {
            b.add_tri(spine[k], left[k], spine[k + 1], Color::WHITE);
            b.add_tri(spine[k], spine[k + 1], right[k], Color::WHITE);
        }
    }
}

fn reed(b: &mut Batch) {
    b.mat = MAT_LEAF;
    for i in 0..7 {
        let out = around((i as f64) / 7.0);
        let far = 0.06 + 0.14 * roll(i, 7, 90);
        let height = 0.7 + 0.3 * roll(i, 7, 91);
        let bend = 0.05 + 0.18 * roll(i, 7, 92);
        blade(b, (out.0 * far, out.1 * far), out, height, 0.05, bend);
        if i % 3 == 0 {
            // a cattail: a brown club under the tip
            b.mat = MAT_PLAIN;
            let brown = Color::rgb(112, 76, 46);
            let x = out.0 * (far + bend * 0.7);
            let z = out.1 * (far + bend * 0.7);
            let n = Vec3::new(out.0 as f32, 0.6, out.1 as f32);
            let lo = vert(b, x, height * 0.74, z, n, brown);
            let hi = vert(b, x, height * 1.02, z, n, brown);
            let mut ring = [0u32; 4];
            for k in 0..4 {
                let (c, s) = around((k as f64) / 4.0);
                ring[k] = vert(b, x + c * 0.035, height * 0.88, z + s * 0.035, n, brown);
            }
            for k in 0..4 {
                b.add_tri(ring[k], ring[(k + 1) % 4], hi, Color::WHITE);
                b.add_tri(ring[(k + 1) % 4], ring[k], lo, Color::WHITE);
            }
            b.mat = MAT_LEAF;
        }
    }
}

fn pebble(b: &mut Batch) {
    b.mat = MAT_PLAIN;
    let up = Vec3::new(0.0, 1.0, 0.0);
    let top = vert(b, 0.08, 0.55, -0.05, up, Color::rgb(168, 160, 146));
    let mut ring = [0u32; 5];
    for k in 0..5 {
        let (c, s) = around((k as f64) / 5.0);
        let r = 0.7 + 0.5 * roll(k as i32, 8, 93);
        ring[k] = vert(b, c * r, 0.0, s * r, Vec3::new(c as f32, 0.7, s as f32), Color::rgb(140, 132, 120));
    }
    for k in 0..5 {
        b.add_tri(ring[k], ring[(k + 1) % 5], top, Color::WHITE);
    }
}

// A patch of turf: 16 fuller curved 3-tri V-fold blades with sunk roots, deep cool-to-warm root AO, and 3 taller golden stalks.
fn turf(b: &mut Batch) {
    b.mat = MAT_GRASS;
    for i in 0..16 {
        let at = around(0.618034 * (i as f64));
        let far = 1.72 * (((i as f64) + 0.5) / 16.0).sqrt();
        let root = (at.0 * far, at.1 * far);
        let out = around(roll(i, 16, 110));
        let stalk_like = i >= 13;
        let height = if stalk_like { 1.12 + 0.40 * roll(i, 16, 111) } else { 0.62 + 0.54 * roll(i, 16, 111) };
        let bend = if stalk_like { 0.42 + 0.36 * roll(i, 16, 112) } else { 0.22 + 0.42 * roll(i, 16, 112) };
        let wide = if stalk_like { 0.048 } else { 0.072 + 0.028 * roll(i, 16, 113) };
        let v = roll(i, 16, 142);
        let (cr, cg, cb) = if stalk_like {
            (1.24, 1.12, 0.70)
        } else {
            (0.90 + 0.18 * v, 0.92 + 0.14 * v, 0.86 + 0.18 * (1.0 - v))
        };
        blade_tinted(b, root, out, height, wide, bend, cr, cg, cb);
    }
}

// A bush: leaves on a lumpy round of boughs from the ground up, dark inside and below, light on top.
fn shrub(b: &mut Batch) {
    b.mat = MAT_LEAF;
    for i in 0..6 {
        let out = around((i as f64) / 6.0 + 0.1 * roll(i, 12, 114));
        let far = 0.25 + 0.3 * roll(i, 12, 115);
        stalk(b, (out.0 * 0.05, out.1 * 0.05), out.0 * far, 0.55 + 0.25 * roll(i, 12, 116), out.1 * far, 0.02, factor(0.42), factor(0.5));
    }
    for i in 0..84 {
        // evenly over the dome, from its rim to its top
        let up = ((i as f64) + 0.5) / 84.0;
        let at = around(0.618034 * (i as f64));
        let lump = 0.80 + 0.28 * roll(i / 7, 12, 117) + 0.12 * roll(i, 12, 118);
        let ring = (1.0 - up * up).max(0.0).sqrt() * 0.58 * lump;
        let y = 0.12 + 0.80 * up * lump;
        let (x, z) = (at.0 * ring, at.1 * ring);
        let n = Vec3::new((at.0 * (1.0 - up)) as f32, (0.35 + up) as f32, (at.1 * (1.0 - up)) as f32);
        let f = (0.70 + 0.44 * up) * (0.88 + 0.24 * roll(i, 12, 119));
        let t = around(roll(i, 12, 120));
        let (l, w) = (0.13 + 0.05 * roll(i, 12, 121), 0.055);
        let dip = 0.05 - 0.09 * roll(i, 12, 122);
        let root = vert(b, x - t.0 * l * 0.5, y, z - t.1 * l * 0.5, n, factor(f * 0.9));
        let tip = vert(b, x + t.0 * l, y + dip, z + t.1 * l, n, factor(f * 1.1));
        let p = vert(b, x + t.0 * l * 0.25 - t.1 * w, y + 0.03, z + t.1 * l * 0.25 + t.0 * w, n, factor(f));
        let q = vert(b, x + t.0 * l * 0.25 + t.1 * w, y + 0.03, z + t.1 * l * 0.25 - t.0 * w, n, factor(f));
        b.add_tri(root, p, tip, Color::WHITE);
        b.add_tri(root, tip, q, Color::WHITE);
    }
}

// A few pointed leaves fanned out from the middle towards +x (outwards from the crown, once turned).
fn spray(b: &mut Batch) {
    b.mat = MAT_LEAF;
    for i in 0..7 {
        let a = -1.9 + 3.8 * ((i as f64) + 0.5 * roll(i, 9, 94)) / 7.0;
        let (c, s) = (cos(a as f32) as f64, sin(a as f32) as f64);
        let y = 1.1 * (roll(i, 9, 95) - 0.45);
        let far = 0.75 + 0.55 * roll(i, 9, 96);
        let n = Vec3::new(c as f32, 0.8, s as f32);
        let f = 0.86 + 0.34 * roll(i, 9, 97);
        let root = vert(b, c * 0.1, y * 0.4, s * 0.1, n, factor(0.85 * f));
        let tip = vert(b, c * far * 1.25, y - 0.12, s * far * 1.25, n, factor(1.12 * f));
        let l = vert(b, c * far * 0.6 - s * 0.34, y + 0.06, s * far * 0.6 + c * 0.34, n, factor(f));
        let r = vert(b, c * far * 0.6 + s * 0.34, y - 0.02, s * far * 0.6 - c * 0.34, n, factor(f));
        b.add_tri(root, l, tip, Color::WHITE);
        b.add_tri(root, tip, r, Color::WHITE);
    }
}

// Points of needles hanging over the edge of a pine's tier, towards +x.
fn needles(b: &mut Batch) {
    b.mat = MAT_LEAF;
    for i in 0..5 {
        let a = -1.3 + 2.6 * (i as f64) / 4.0;
        let (c, s) = (cos(a as f32) as f64, sin(a as f32) as f64);
        let far = 0.8 + 0.5 * roll(i, 10, 98);
        let n = Vec3::new(c as f32, 0.9, s as f32);
        let l = vert(b, -s * 0.3, 0.14, c * 0.3, n, factor(0.92));
        let r = vert(b, s * 0.3, 0.14, -c * 0.3, n, factor(0.92));
        let tip = vert(b, c * far, -0.28 - 0.2 * roll(i, 10, 99), s * far, n, factor(1.14));
        b.add_tri(l, r, tip, Color::WHITE);
    }
}

// A patch of the small leaves of a clipped hedge: on its side, facing +x and hanging down from its place (what lies below that keeps still
// in the wind, so that no storm lifts the leaves off the hedge), or on its top, along x.
fn clipped(b: &mut Batch, top: bool) {
    b.mat = MAT_LEAF;
    let s = if top { 17 } else { 16 };
    for i in 0..24 {
        // evenly over the patch: how far out of the hedge, and where on it
        let u = 1.9 * (((i as f64) + 0.5) / 24.0 - 0.5);
        let v = 1.9 * ((0.618034 * (i as f64) + 0.1 * roll(i, s, 123)) % 1.0 - 0.5);
        // (over the edges of a top they follow the hedge down)
        let out = 0.02 + 0.16 * roll(i, s, 124) - if top { 0.9 * (v.abs() - 0.45).max(0.0) } else { 0.0 };
        let t = around(roll(i, s, 125));
        let (long, wide) = (0.30 + 0.12 * roll(i, s, 126), 0.13);
        let lift = (if top { 0.02 } else { 0.05 }) + 0.20 * roll(i, s, 127);
        let f = 0.78 + 0.40 * roll(i, s, 128);
        // (out, along, up the side) to the shape's own axes
        let place = |o: f64, a: f64, c: f64| if top { (a, o, c) } else { (o, c - 0.55, a) };
        let n = place(1.0, 0.9 * (roll(i, s, 129) - 0.5), 0.9 * (roll(i, s, 130) - 0.5));
        let n = Vec3::new(n.0 as f32, (if top { 1.0 } else { n.1 + 0.95 }) as f32, n.2 as f32);
        let mut put = |o: f64, along: f64, side: f64, f: f64| {
            let p = place(o, u + t.0 * along - t.1 * side, v + t.1 * along + t.0 * side);
            vert(b, p.0, p.1, p.2, n, factor(f))
        };
        let root = put(out - 0.10, -0.5 * long, 0.0, f * 0.80);
        let l = put(out + 0.4 * lift, 0.0, wide, f);
        let r = put(out + 0.4 * lift, 0.0, -wide, f * 0.94);
        let tip = put(out + lift, 0.5 * long, 0.0, f * 1.10);
        b.add_tri(root, l, tip, Color::WHITE);
        b.add_tri(root, tip, r, Color::WHITE);
    }
}

// A pointed leaf from `p` to `q`, half of it to either side of the line between them, folded a little along it.
fn leaflet(b: &mut Batch, p: [f64; 3], q: [f64; 3], half: f64, low: Color, high: Color) {
    let (dx, dz) = (q[0] - p[0], q[2] - p[2]);
    let l = (dx * dx + dz * dz).sqrt().max(0.001);
    let (sx, sz) = (-dz / l * half, dx / l * half);
    let m = [p[0] * 0.55 + q[0] * 0.45, p[1] * 0.55 + q[1] * 0.45 + half * 0.35, p[2] * 0.55 + q[2] * 0.45];
    let n = Vec3::new((dx * 0.4) as f32, 1.0, (dz * 0.4) as f32);
    let root = vert(b, p[0], p[1], p[2], n, low);
    let tip = vert(b, q[0], q[1], q[2], n, high);
    let e = vert(b, m[0] + sx, m[1], m[2] + sz, n + Vec3::new((sx / half * 0.4) as f32, 0.0, (sz / half * 0.4) as f32), high);
    let f = vert(b, m[0] - sx, m[1], m[2] - sz, n - Vec3::new((sx / half * 0.4) as f32, 0.0, (sz / half * 0.4) as f32), low);
    b.add_tri(root, e, tip, Color::WHITE);
    b.add_tri(root, tip, f, Color::WHITE);
}

// A handful of wheat: thin stalks that part a little, on each an ear with its beard that nods outwards, and dry leaves low down.
// `rough`: the same from fewer triangles.
fn wheat(b: &mut Batch, rough: bool) {
    b.mat = MAT_LEAF;
    let up = Vec3::new(0.0, 1.0, 0.0);
    for i in 0..13 {
        let at = around(0.618034 * (i as f64));
        let far = 0.34 * (((i as f64) + 0.5) / 13.0).sqrt();
        let high = 0.74 + 0.22 * roll(i, 21, 143);
        let lean = 0.04 + 0.13 * roll(i, 21, 144);
        let (rx, rz) = (at.0 * far, at.1 * far);
        let (x, z) = (rx + at.0 * lean, rz + at.1 * lean);
        let f = 0.90 + 0.22 * roll(i, 21, 145);
        stalk(b, (rx, rz), x, high, z, 0.017, factor(0.52), factor(0.92 * f));
        // the ear: a spindle that goes on along the stalk's bend and over
        let nod = 0.05 + 0.09 * roll(i, 21, 146);
        let (tx, ty, tz) = (x + at.0 * nod, high + 0.22 - nod * 0.7, z + at.1 * nod);
        let (mx, my, mz) = ((x * 0.6 + tx * 0.4), high + 0.10, (z * 0.6 + tz * 0.4));
        let fat = if rough { 0.014 } else { 0.0115 };
        let (sx, sz) = (-at.1 * fat, at.0 * fat);
        let c = [factor(0.74 * f), factor(1.16 * f), factor(0.98 * f)];
        let lo = vert(b, x, high - 0.02, z, up, c[0]);
        let hi = vert(b, tx, ty, tz, up, c[1]);
        let l = vert(b, mx + sx, my, mz + sz, up, c[2]);
        let r = vert(b, mx - sx, my, mz - sz, up, c[0]);
        b.add_tri(lo, l, hi, Color::WHITE);
        b.add_tri(lo, hi, r, Color::WHITE);
        if rough {
            continue;
        }
        let o = vert(b, mx + at.0 * fat, my, mz + at.1 * fat, up, c[1]);
        let q = vert(b, mx - at.0 * fat, my, mz - at.1 * fat, up, c[0]);
        b.add_tri(lo, o, hi, Color::WHITE);
        b.add_tri(lo, hi, q, Color::WHITE);
        // its beard: three bristles, each from a side of the ear out past its tip
        let (ax, ay, az) = (tx - mx, ty - my, tz - mz);
        for (s, out) in [(1.0f64, 0.0f64), (-1.0, 0.0), (0.0, 1.0)] {
            let (ex, ez) = (sx * s + at.0 * fat * out, sz * s + at.1 * fat * out);
            let p0 = vert(b, mx + ex, my + 0.02, mz + ez, up, c[2]);
            let p1 = vert(b, mx + ex * 0.4 + ax * 0.3, my + ay * 0.3, mz + ez * 0.4 + az * 0.3, up, c[2]);
            let p2 = vert(b, mx + ex * 5.5 + ax * 1.75, my + ay * 1.62, mz + ez * 5.5 + az * 1.75, up, factor(1.26 * f));
            b.add_tri(p0, p1, p2, Color::WHITE);
        }
        if i % 4 == 0 {
            let t = around(roll(i, 21, 147));
            leaflet(b, [rx, high * 0.40, rz], [rx + t.0 * 0.20, high * 0.26, rz + t.1 * 0.20], 0.012, factor(0.50), factor(0.70));
        }
    }
}

// A potato plant: three leaves of leaflets in pairs on each of its stems, dark within, and a few flowers.
fn potato(b: &mut Batch) {
    for i in 0..9 {
        b.mat = MAT_LEAF;
        let at = around((i as f64) / 9.0 * if i < 6 { 1.5 } else { 3.0 } + 0.1 * roll(i, 22, 148));
        let (reach, top) = if i < 6 { (0.62 + 0.14 * roll(i, 22, 149), 0.52 + 0.12 * roll(i, 22, 150)) } else { (0.28, 0.86) };
        let f = 0.82 + 0.26 * roll(i, 22, 151);
        let side = (-at.1, at.0);
        let place = |t: f64, s: f64, y: f64| [at.0 * reach * t + side.0 * s, y, at.1 * reach * t + side.1 * s];
        leaflet(b, place(0.55, 0.0, top * 0.98), place(1.12, 0.0, top * 0.72), 0.13, factor(f * 0.84), factor(f * 1.12));
        for s in [-1.0, 1.0] {
            leaflet(b, place(0.50, 0.0, top * 0.96), place(0.66, s * 0.30, top * 0.84), 0.10, factor(f * 0.70), factor(f * 1.02));
        }
        stalk(b, (0.0, 0.0), at.0 * reach * 0.6, top * 0.97, at.1 * reach * 0.6, 0.03, factor(0.45), factor(0.7));
    }
    for i in 0..3 {
        let at = around(0.29 + (i as f64) / 3.0);
        head(b, at.0 * 0.2, 0.93 + 0.06 * roll(i, 22, 152), at.1 * 0.2, 0.075, Color::rgb(206, 200, 196));
    }
}

// Maize: a stem as thick as a thumb, leaves in two rows that rise, bend over and hang, a cob on either side and the tassel.
fn maize(b: &mut Batch) {
    b.mat = MAT_LEAF;
    let up = Vec3::new(0.0, 1.0, 0.0);
    stalk(b, (0.0, 0.0), 0.012, 0.94, 0.0, 0.026, factor(0.66), factor(0.96));
    let n = Vec3::new(1.0, 0.6, 0.0);
    let (p, q, t) = (vert(b, 0.0, 0.0, -0.026, n, factor(0.6)), vert(b, 0.0, 0.0, 0.026, n, factor(0.6)), vert(b, 0.012, 0.94, 0.0, n, factor(0.92)));
    b.add_tri(p, q, t, Color::WHITE);
    for i in 0..9 {
        // the leaves stand to the two sides of the stem, each pair turned a little on
        let at = around((i % 2) as f64 * 0.5 + 0.09 * (roll(i, 23, 153) - 0.5) + 0.03 * (i as f64));
        let side = (-at.1, at.0);
        let from = 0.10 + 0.085 * (i as f64);
        let reach = (0.34 - 0.016 * (i as f64)) * (0.85 + 0.3 * roll(i, 23, 154));
        let f = 0.76 + 0.035 * (i as f64) + 0.12 * roll(i, 23, 155);
        let path = [[0.0, 0.0, 0.014], [0.34, 0.13, 0.034], [0.72, 0.13, 0.028], [1.0, -0.01 - 0.08 * roll(i, 23, 156), 0.003]];
        let mut last = [0u32; 3];
        for (k, s) in path.iter().enumerate() {
            let d = s[0] * reach;
            let nl = Vec3::new((at.0 * 0.5 + side.0 * 0.5) as f32, 1.0, (at.1 * 0.5 + side.1 * 0.5) as f32);
            let nr = Vec3::new((at.0 * 0.5 - side.0 * 0.5) as f32, 1.0, (at.1 * 0.5 - side.1 * 0.5) as f32);
            let shade = f * (0.80 + 0.13 * (k as f64));
            // (a gutter: the midrib lies lower than the edges)
            let now = [vert(b, at.0 * d + side.0 * s[2], from + s[1] + s[2] * 0.4, at.1 * d + side.1 * s[2], nl, factor(shade * 1.08)), vert(b, at.0 * d, from + s[1], at.1 * d, up, factor(shade * 0.84)), vert(b, at.0 * d - side.0 * s[2], from + s[1] + s[2] * 0.4, at.1 * d - side.1 * s[2], nr, factor(shade))];
            if k > 0 {
                for e in 0..2 {
                    b.add_tri(last[e], last[e + 1], now[e + 1], Color::WHITE);
                    if k < 3 {
                        b.add_tri(last[e], now[e + 1], now[e], Color::WHITE);
                    }
                }
            }
            last = now;
        }
    }
    for s in 0..2 {
        // a cob in its husk, with a brown beard
        let at = around(0.12 + 0.5 * (s as f64));
        let y = 0.40 + 0.09 * (s as f64);
        leaflet(b, [at.0 * 0.01, y, at.1 * 0.01], [at.0 * 0.085, y + 0.17, at.1 * 0.085], 0.034, factor(0.95), factor(1.22));
        b.mat = MAT_PLAIN;
        leaflet(b, [at.0 * 0.075, y + 0.15, at.1 * 0.075], [at.0 * 0.115, y + 0.20, at.1 * 0.115], 0.012, Color::rgb(92, 62, 40), Color::rgb(112, 74, 44));
        b.mat = MAT_LEAF;
    }
    b.mat = MAT_PLAIN;
    for i in 0..5 {
        let at = around((i as f64) / 5.0 + 0.07);
        let far = if i == 0 { 0.01 } else { 0.07 };
        stalk(b, (0.012, 0.0), 0.012 + at.0 * far, if i == 0 { 1.12 } else { 1.05 }, at.1 * far, 0.0, Color::rgb(150, 128, 76), Color::rgb(158, 134, 82));
        let k = b.positions.len() - 3;
        b.positions[k] = Vec3::new(0.004, 0.92, 0.0);
        b.positions[k + 1] = Vec3::new(0.022, 0.92, 0.0);
    }
}

// The green of a flower whose petals take the plant's colour.
fn green(f: f64) -> Color {
    Color::rgb((74.0 * f) as u8, (88.0 * f) as u8, (48.0 * f) as u8)
}

// A full garden flower's head: two rings of petals, the inner one steeper and lighter, tilted towards (x, z).
fn bloom(b: &mut Batch, x: f64, y: f64, z: f64, r: f64, tilt: (f64, f64)) {
    b.mat = MAT_LEAF;
    let n = Vec3::new(tilt.0 as f32, 1.0, tilt.1 as f32);
    for layer in 0..2 {
        let (far, rise, f) = if layer == 0 { (r, 0.0, 0.86) } else { (r * 0.62, r * 0.42, 1.14) };
        let mid = vert(b, x, y - r * 0.12 + rise * 0.4, z, n, factor(f * 0.72));
        let mut ring = [0u32; 10];
        for k in 0..10 {
            let (c, s) = around((k as f64) / 10.0 + 0.05 * (layer as f64));
            let d = if k % 2 == 0 { far } else { far * 0.72 };
            ring[k] = vert(b, x + c * d, y + rise - (c * tilt.0 + s * tilt.1) * d, z + s * d, n + Vec3::new(c as f32 * 0.5, 0.0, s as f32 * 0.5), factor(if k % 2 == 0 { f * 1.08 } else { f * 0.9 }));
        }
        for k in 0..10 {
            b.add_tri(mid, ring[k], ring[(k + 1) % 10], Color::WHITE);
        }
    }
}

fn dahlia(b: &mut Batch) {
    for i in 0..5 {
        let at = around((i as f64) / 5.0 + 0.1 * roll(i, 24, 157));
        let (far, high) = (0.16 + 0.17 * roll(i, 24, 158), 0.62 + 0.36 * roll(i, 24, 159));
        let (x, z) = (at.0 * far, at.1 * far);
        b.mat = MAT_PLAIN;
        stalk(b, (at.0 * 0.05, at.1 * 0.05), x, high, z, 0.02, green(0.7), green(1.0));
        if i < 4 {
            bloom(b, x, high, z, 0.115 + 0.03 * roll(i, 24, 160), (at.0 * 0.5, at.1 * 0.5));
        } else {
            // one still closed
            leaflet(b, [x, high - 0.02, z], [x + at.0 * 0.03, high + 0.09, z + at.1 * 0.03], 0.035, green(1.0), green(1.2));
        }
    }
    b.mat = MAT_PLAIN;
    for i in 0..11 {
        let at = around(0.618034 * (i as f64));
        let y = 0.10 + 0.045 * (i as f64);
        let far = 0.30 - 0.012 * (i as f64);
        let f = 0.74 + 0.04 * (i as f64);
        leaflet(b, [at.0 * 0.03, y, at.1 * 0.03], [at.0 * far, y + 0.05 - 0.1 * roll(i, 24, 161), at.1 * far], 0.075, green(f * 0.8), green(f * 1.25));
    }
}

fn marigold(b: &mut Batch) {
    b.mat = MAT_PLAIN;
    for i in 0..16 {
        let at = around(0.618034 * (i as f64));
        let up = ((i as f64) + 0.5) / 16.0;
        let far = 0.62 * (1.0 - up * up).sqrt();
        let y = 0.12 + 0.52 * up;
        let f = 0.68 + 0.5 * up;
        leaflet(b, [at.0 * far * 0.3, y, at.1 * far * 0.3], [at.0 * (far + 0.12), y + 0.05, at.1 * (far + 0.12)], 0.10, green(f * 0.8), green(f * 1.2));
    }
    for i in 0..6 {
        let at = around(0.05 + 0.618034 * (i as f64));
        let far = if i == 0 { 0.05 } else { 0.36 + 0.10 * roll(i, 25, 162) };
        bloom(b, at.0 * far, 0.86 - far * 0.42, at.1 * far, 0.17, (at.0 * far, at.1 * far));
    }
}

// A cabbage: broad cupped leaves in two rounds about a closed head.
fn cabbage(b: &mut Batch) {
    b.mat = MAT_LEAF;
    for i in 0..11 {
        let outer = i < 6;
        let at = around(if outer { (i as f64) / 6.0 } else { (i as f64) / 5.0 + 0.09 } + 0.05 * roll(i, 26, 163));
        let side = (-at.1, at.0);
        let f = if outer { 0.84 } else { 1.02 } * (0.92 + 0.16 * roll(i, 26, 164));
        // how far out, how high, how wide: root, middle, rim
        let path = if outer { [[0.10, 0.06, 0.12], [0.55, 0.26, 0.36], [0.92, 0.30 - 0.16 * roll(i, 26, 165), 0.20]] } else { [[0.08, 0.10, 0.12], [0.36, 0.42, 0.30], [0.52, 0.66, 0.16]] };
        let n = Vec3::new((at.0 * 0.3) as f32, 1.0, (at.1 * 0.3) as f32);
        let mut last = [0u32; 3];
        for (k, s) in path.iter().enumerate() {
            let shade = f * (0.72 + 0.20 * (k as f64));
            let now = [
                vert(b, at.0 * s[0] + side.0 * s[2], s[1] + s[2] * 0.35, at.1 * s[0] + side.1 * s[2], n, factor(shade)),
                vert(b, at.0 * (s[0] + 0.05), s[1], at.1 * (s[0] + 0.05), n, factor(shade * 1.16)),
                vert(b, at.0 * s[0] - side.0 * s[2], s[1] + s[2] * 0.35, at.1 * s[0] - side.1 * s[2], n, factor(shade * 0.92)),
            ];
            if k > 0 {
                for e in 0..2 {
                    b.add_quad(last[e], last[e + 1], now[e + 1], now[e], Color::WHITE);
                }
            }
            last = now;
        }
    }
    let top = vert(b, 0.02, 0.66, 0.0, Vec3::new(0.0, 1.0, 0.0), factor(1.24));
    let mut ring = [0u32; 6];
    for k in 0..6 {
        let (c, s) = around((k as f64) / 6.0);
        ring[k] = vert(b, c * 0.30, 0.36, s * 0.30, Vec3::new(c as f32, 0.7, s as f32), factor(0.96));
    }
    for k in 0..6 {
        b.add_tri(ring[k], ring[(k + 1) % 6], top, Color::WHITE);
    }
}

// The shape of one kind of plant.
pub fn template(kind: usize) -> Batch {
    let mut b = Batch::new();
    if kind == GRASS {
        tuft(&mut b, 14, 0.95, 0.088, 0.45, 0.5);
    } else if kind == MEADOW {
        tuft(&mut b, 7, 0.45, 0.072, 0.38, 0.45);
        b.mat = MAT_GRASS;
        for i in 0..3 {
            let out = around((i as f64) / 3.0 + 0.2);
            let x = out.0 * 0.32;
            let z = out.1 * 0.32;
            let y = 0.95 + 0.2 * roll(i, 11, 100);
            stalk(&mut b, (out.0 * 0.06, out.1 * 0.06), x, y, z, 0.022, factor(0.9), factor(1.15));
            let n = Vec3::new(0.0, 1.0, 0.0);
            let c = factor(1.27);
            let a = vert(&mut b, x, y - 0.14, z, n, c);
            let l = vert(&mut b, x - 0.035, y - 0.04, z, n, c);
            let t = vert(&mut b, x, y + 0.08, z, n, c);
            let r = vert(&mut b, x + 0.035, y - 0.04, z, n, c);
            b.add_tri(a, r, t, Color::WHITE);
            b.add_tri(a, t, l, Color::WHITE);
        }
    } else if kind == FLOWER_WHITE {
        flower(&mut b, Color::rgb(238, 236, 228));
    } else if kind == FLOWER_YELLOW {
        flower(&mut b, Color::rgb(240, 200, 48));
    } else if kind == FLOWER_VIOLET {
        flower(&mut b, Color::rgb(160, 112, 204));
    } else if kind == FERN {
        fern(&mut b);
    } else if kind == DRY {
        tuft(&mut b, 9, 0.35, 0.06, 0.75, 0.45);
    } else if kind == REED {
        reed(&mut b);
    } else if kind == PEBBLE {
        pebble(&mut b);
    } else if kind == TURF {
        turf(&mut b);
    } else if kind == SHRUB {
        shrub(&mut b);
    } else if kind == WHEAT {
        wheat(&mut b, false);
    } else if kind == POTATO {
        potato(&mut b);
    } else if kind == MAIZE {
        maize(&mut b);
    } else if kind == DAHLIA {
        dahlia(&mut b);
    } else if kind == MARIGOLD {
        marigold(&mut b);
    } else if kind == CABBAGE {
        cabbage(&mut b);
    } else if kind == SPRAY {
        spray(&mut b);
    } else if kind == HEDGE_SIDE || kind == HEDGE_TOP {
        clipped(&mut b, kind == HEDGE_TOP);
    } else {
        needles(&mut b);
    }
    b.finish();
    b
}

// ---- the shapes some way off -------------------------------------------------------------------------------------------

// A blade as one triangle, matching blade_tinted() and turf() so near -> far LOD switches stay invisible.
fn sliver(b: &mut Batch, root: (f64, f64), out: (f64, f64), height: f64, half: f64, bend: f64, low: f64, high: f64) {
    let sdir = (-out.1, out.0);
    let side = (sdir.0 * half, sdir.1 * half);
    let nl = Vec3::new((out.0 * 0.42 - sdir.0 * 0.30) as f32, 0.90, (out.1 * 0.42 - sdir.1 * 0.30) as f32);
    let nr = Vec3::new((out.0 * 0.42 + sdir.0 * 0.30) as f32, 0.90, (out.1 * 0.42 + sdir.1 * 0.30) as f32);
    let nt = Vec3::new((out.0 * 0.80) as f32, 0.72, (out.1 * 0.80) as f32);
    let c_lo = tint(0.38 * low / 0.74, 0.54 * low / 0.74, 0.44 * low / 0.74);
    let c_hi = tint(1.04 * high / 1.13, 1.14 * high / 1.13, 0.74 * high / 1.13);
    let a = vert(b, root.0 - side.0, -0.08, root.1 - side.1, nl, c_lo);
    let c = vert(b, root.0 + side.0, -0.08, root.1 + side.1, nr, c_lo);
    let tip = vert(b, root.0 + out.0 * bend, height, root.1 + out.1 * bend, nt, c_hi);
    b.add_tri(a, c, tip, Color::WHITE);
}

// tuft() of slivers: the same blades.
fn slivers(b: &mut Batch, blades: i32, spread: f64, width: f64, bend: f64, low: f64) {
    b.mat = MAT_GRASS;
    for i in 0..blades {
        let t = (i as f64) / (blades as f64);
        let out = around(t + 0.07 * roll(i, blades, 81));
        let far = spread * (0.25 + 0.75 * roll(i, blades, 82));
        let height = low + (1.0 - low) * roll(i, blades, 83);
        sliver(b, (out.0 * far, out.1 * far), out, height, width * 0.65, bend * (0.5 + roll(i, blades, 84)), 0.74, 1.13);
    }
}

// A flat thing of two triangles, its corners at `x` and `z` from the middle (x, y, z).
fn diamond(b: &mut Batch, x: f64, y: f64, z: f64, dx: f64, dz: f64, slope: f64, col: Color) {
    let n = Vec3::new(slope as f32, 1.0, 0.0);
    let e = vert(b, x + dx, y - dx * slope, z, n, col);
    let s = vert(b, x, y, z + dz, n, col);
    let w = vert(b, x - dx, y + dx * slope, z, n, col);
    let o = vert(b, x, y, z - dz, n, col);
    b.add_tri(e, s, w, Color::WHITE);
    b.add_tri(e, w, o, Color::WHITE);
}

// The shape of one kind of plant as a scope shows it from where it looks some 24 m away (worldvk's scopeplants.rs): the same outline and as much leaf
// from a third of the triangles. None: the kind keeps its shape. (Ferns and bushes do: with broad leaves in place of their many small ones ferns look like maples, and bushes like heaps of dashes.)
pub fn far_template(kind: usize) -> Option<Batch> {
    let mut b = Batch::new();
    if kind == GRASS {
        slivers(&mut b, 14, 0.95, 0.088, 0.45, 0.5);
    } else if kind == DRY {
        slivers(&mut b, 9, 0.35, 0.06, 0.75, 0.45);
    } else if kind == MEADOW {
        slivers(&mut b, 7, 0.45, 0.072, 0.38, 0.45);
        for i in 0..3 {
            let out = around((i as f64) / 3.0 + 0.2);
            let (x, z) = (out.0 * 0.32, out.1 * 0.32);
            let y = 0.95 + 0.2 * roll(i, 11, 100);
            stalk(&mut b, (out.0 * 0.06, out.1 * 0.06), x, y, z, 0.022, factor(0.9), factor(1.15));
            // the seeds: a spindle seen from the side
            let n = Vec3::new(0.0, 1.0, 0.0);
            let c = factor(1.27);
            let l = vert(&mut b, x - 0.035, y - 0.10, z, n, c);
            let r = vert(&mut b, x + 0.035, y - 0.10, z, n, c);
            let t = vert(&mut b, x, y + 0.10, z, n, c);
            b.add_tri(l, r, t, Color::WHITE);
        }
    } else if kind == FLOWER_WHITE || kind == FLOWER_YELLOW || kind == FLOWER_VIOLET {
        let petals = if kind == FLOWER_WHITE { Color::rgb(236, 231, 211) } else if kind == FLOWER_YELLOW { Color::rgb(239, 199, 49) } else { Color::rgb(167, 120, 190) }; // (with a little of the heart's yellow)
        for i in 0..3 {
            let out = around((i as f64) / 3.0 + 0.11);
            let lean = 0.10 + 0.25 * roll(i, 5, 85);
            let height = 0.62 + 0.38 * roll(i, 5, 86);
            let (x, z) = (out.0 * (0.1 + lean), out.1 * (0.1 + lean));
            b.mat = MAT_GRASS;
            stalk(&mut b, (out.0 * 0.1, out.1 * 0.1), x, height, z, 0.035, factor(0.8), factor(0.95));
            b.mat = MAT_PLAIN;
            diamond(&mut b, x, height, z, 0.17, 0.17, 0.2, petals);
        }
        b.mat = MAT_GRASS;
        for i in 0..4 {
            let out = around((i as f64) / 4.0 + 0.3);
            sliver(&mut b, (out.0 * 0.08, out.1 * 0.08), out, 0.42, 0.14 * 0.65, 0.22, 0.74, 1.13);
        }
    } else if kind == REED {
        b.mat = MAT_LEAF;
        for i in 0..7 {
            let out = around((i as f64) / 7.0);
            let far = 0.06 + 0.14 * roll(i, 7, 90);
            let height = 0.7 + 0.3 * roll(i, 7, 91);
            let bend = 0.05 + 0.18 * roll(i, 7, 92);
            sliver(&mut b, (out.0 * far, out.1 * far), out, height, 0.05 * 0.65, bend, 0.74, 1.13);
            if i % 3 == 0 {
                b.mat = MAT_PLAIN;
                let (x, z) = (out.0 * (far + bend * 0.7), out.1 * (far + bend * 0.7));
                let n = Vec3::new(out.0 as f32, 0.6, out.1 as f32);
                let brown = Color::rgb(112, 76, 46);
                let lo = vert(&mut b, x, height * 0.74, z, n, brown);
                let hi = vert(&mut b, x, height * 1.02, z, n, brown);
                let l = vert(&mut b, x - 0.03, height * 0.88, z - 0.03, n, brown);
                let r = vert(&mut b, x + 0.03, height * 0.88, z + 0.03, n, brown);
                b.add_tri(lo, r, hi, Color::WHITE);
                b.add_tri(lo, hi, l, Color::WHITE);
                b.mat = MAT_LEAF;
            }
        }
    } else if kind == TURF {
        b.mat = MAT_GRASS;
        for i in 0..16 {
            let at = around(0.618034 * (i as f64));
            let far = 1.72 * (((i as f64) + 0.5) / 16.0).sqrt();
            let stalk_like = i >= 13;
            let wide = if stalk_like { 0.036 } else { 0.054 + 0.020 * roll(i, 16, 113) };
            let h = if stalk_like { 1.12 + 0.40 * roll(i, 16, 111) } else { 0.62 + 0.54 * roll(i, 16, 111) };
            let bend = if stalk_like { 0.42 + 0.36 * roll(i, 16, 112) } else { 0.22 + 0.42 * roll(i, 16, 112) };
            sliver(&mut b, (at.0 * far, at.1 * far), around(roll(i, 16, 110)), h, wide, bend, 0.74, 1.14);
        }
    } else if kind == WHEAT {
        wheat(&mut b, true);
    } else {
        return None;
    }
    b.finish();
    Some(b)
}

// ---- where they stand --------------------------------------------------------------------------------------------------

fn between(p: u8, q: u8, t: f64) -> u8 {
    ((p as f64) * (1.0 - t) + (q as f64) * t).max(0.0).min(255.0) as u8
}

fn blend(a: Color, b: Color, t: f64) -> Color {
    Color::rgb(between(a.r, b.r, t), between(a.g, b.g, t), between(a.b, b.b, t))
}

fn weighed(p: u8, q: u8, r: u8, wa: f64, wb: f64, wc: f64) -> u8 {
    ((p as f64) * wa + (q as f64) * wb + (r as f64) * wc).max(0.0).min(255.0) as u8
}

// The colour of the ground at (lx, ly), across the two triangles of its cell as the GPU blends it.
fn ground_at(g: &[Color], lx: f64, ly: f64) -> Color {
    let fx = (lx / 100.0).max(0.0).min(9.999);
    let fy = (ly / 100.0).max(0.0).min(9.999);
    let i = fx as usize;
    let j = fy as usize;
    let u = fx - (i as f64);
    let v = fy - (j as f64);
    let k = j * NODES + i;
    let (a, b, c, wa, wb, wc) = if u + v <= 1.0 { (g[k], g[k + 1], g[k + NODES], 1.0 - u - v, u, v) } else { (g[k + NODES + 1], g[k + NODES], g[k + 1], u + v - 1.0, 1.0 - u, 1.0 - v) };
    Color::rgb(weighed(a.r, b.r, c.r, wa, wb, wc), weighed(a.g, b.g, c.g, wa, wb, wc), weighed(a.b, b.b, c.b, wa, wb, wc))
}

// Is there a road, a kerb or a runway's paving within 20 units of (lx, ly)?
fn paved(lift: &[u8], lx: f64, ly: f64) -> bool {
    if lift.len() != LIFT_N * LIFT_N {
        return false;
    }
    let cell = 1000.0 / (LIFT_N as f64);
    let last = (LIFT_N as i32) - 1;
    let x0 = (((lx - 20.0) / cell).floor() as i32).max(0).min(last);
    let x1 = (((lx + 20.0) / cell).floor() as i32).max(0).min(last);
    let y0 = (((ly - 20.0) / cell).floor() as i32).max(0).min(last);
    let y1 = (((ly + 20.0) / cell).floor() as i32).max(0).min(last);
    for y in y0..(y1 + 1) {
        for x in x0..(x1 + 1) {
            if lift[(y as usize) * LIFT_N + (x as usize)] > 0 {
                return true;
            }
        }
    }
    false
}

// The plants on the ground of a chunk built with everything (empty for any other). `organic` is the world's town layout (airfields'
// tracks differ with it).
pub fn cover(seed: &Seed, pal: &Pal, ch: &Chunk, organic: bool, out: &mut Vec<Plant>) {
    cover_in(seed, pal, ch, organic, None, out);
}

// Of those only the shrubs at least `size` high whose spots reach into the rectangle `within` (local to the chunk).
pub fn shrubs(seed: &Seed, pal: &Pal, ch: &Chunk, organic: bool, within: [f64; 4], size: u8, out: &mut Vec<Plant>) {
    cover_in(seed, pal, ch, organic, Some(within), out);
    out.retain(|p| p.size >= size);
}

// `only`: nothing but shrubs, in that rectangle.
fn cover_in(seed: &Seed, pal: &Pal, ch: &Chunk, organic: bool, only: Option<[f64; 4]>, out: &mut Vec<Plant>) {
    out.clear();
    if !ch.detail || ch.gcol.len() != NODES * NODES {
        return;
    }
    let ox = (ch.cx as f64) * 1000.0;
    let oy = (ch.cy as f64) * 1000.0;
    // Bin obstacles by their conservative world-space AABB into an 8x8 chunk-local grid so each spot checks only its cell.
    const GRID_N: usize = 8;
    const CELL: f64 = 1000.0 / (GRID_N as f64);
    let cell_of = |v: f64| -> usize { ((v / CELL).floor() as i32).max(0).min((GRID_N as i32) - 1) as usize };
    let obs_span = |k: usize| -> Option<(usize, usize, usize, usize)> {
        let o = &ch.obs[k];
        let (hx, hy) = if o.kind == KIND_BOX {
            // house distance is compared up to 500.0 away
            (o.hu * o.ux.abs() + o.hv * o.uy.abs() + 501.0, o.hu * o.uy.abs() + o.hv * o.ux.abs() + 501.0)
        } else if o.kind == KIND_FENCE || o.kind == KIND_POLE {
            (o.hu * o.ux.abs() + o.hv * o.uy.abs() + 4.0, o.hu * o.uy.abs() + o.hv * o.ux.abs() + 4.0)
        } else if o.kind == KIND_TRUNK || o.kind == KIND_ROCK {
            let r = (o.crown_r + 150.0).max(80.0) + 1.0;
            (r, r)
        } else {
            return None;
        };
        let lx = o.x - ox;
        let ly = o.y - oy;
        Some((cell_of(lx - hx), cell_of(lx + hx), cell_of(ly - hy), cell_of(ly + hy)))
    };
    let mut start = [0usize; GRID_N * GRID_N + 1];
    for k in 0..ch.obs.len() {
        if let Some((x0, x1, y0, y1)) = obs_span(k) {
            for cy in y0..(y1 + 1) {
                for cx in x0..(x1 + 1) {
                    start[cy * GRID_N + cx + 1] += 1;
                }
            }
        }
    }
    for c in 1..(GRID_N * GRID_N + 1) {
        start[c] += start[c - 1];
    }
    let mut grid_items: Vec<u32> = vec![0; start[GRID_N * GRID_N]];
    let mut next = start;
    for k in 0..ch.obs.len() {
        if let Some((x0, x1, y0, y1)) = obs_span(k) {
            for cy in y0..(y1 + 1) {
                for cx in x0..(x1 + 1) {
                    let c = cy * GRID_N + cx;
                    grid_items[next[c]] = k as u32;
                    next[c] += 1;
                }
            }
        }
    }
    // the biome weights at the corners (they change over kilometres); the patches inside the band are rolled per spot
    let w00 = biome_weights(seed, ox, oy);
    let w10 = biome_weights(seed, ox + 1000.0, oy);
    let w01 = biome_weights(seed, ox, oy + 1000.0);
    let w11 = biome_weights(seed, ox + 1000.0, oy + 1000.0);
    // Well inland no spot is on the beach. That is asked once, for the chunk's middle, as finding the way to the coast for every spot took up to half the time.
    // The 10000 are ample: on 170 islands, from the royale's small one to the largest, no spot of a chunk that passes was nearer to the coast than 5300; the beach ends at 780.
    const SHORE: f64 = worldgen::island::BEACH * 0.65;
    let inland = worldgen::island::on_land(seed, ox + 500.0, oy + 500.0, SHORE + 10000.0);
    let i0 = (ox / STEP).ceil() as i32;
    let i1 = ((ox + 1000.0) / STEP).ceil() as i32;
    let j0 = (oy / STEP).ceil() as i32;
    let j1 = ((oy + 1000.0) / STEP).ceil() as i32;
    let (i0, i1, j0, j1) = match only {
        Some(r) => (i0.max(((ox + r[0]) / STEP).floor() as i32), i1.min(((ox + r[2]) / STEP).floor() as i32 + 1), j0.max(((oy + r[1]) / STEP).floor() as i32), j1.min(((oy + r[3]) / STEP).floor() as i32 + 1)),
        None => (i0, i1, j0, j1),
    };
    for gy in j0..j1 {
        for gx in i0..i1 {
            let x = ((gx as f64) + 0.05 + 0.9 * roll(gx, gy, 61)) * STEP;
            let y = ((gy as f64) + 0.05 + 0.9 * roll(gx, gy, 62)) * STEP;
            let lx = x - ox;
            let ly = y - oy;
            if paved(&ch.lift, lx, ly) {
                continue;
            }
            // what stands here or near
            let mut taken = false;
            let mut house = 1.0e9f64; // to the nearest house's wall
            let mut under = false; // under a tree's crown
            let mut edge = false; // near one
            let cell = cell_of(ly) * GRID_N + cell_of(lx);
            for gi in start[cell]..start[cell + 1] {
                let o = &ch.obs[grid_items[gi] as usize];
                let dx = x - o.x;
                let dy = y - o.y;
                if o.kind == KIND_BOX {
                    let across = dx * o.ux + dy * o.uy;
                    let back = dy * o.ux - dx * o.uy;
                    let u = (across.abs() - o.hu).max(0.0);
                    let v = (back.abs() - o.hv).max(0.0);
                    let d = (u * u + v * v).sqrt();
                    house = house.min(d);
                    taken = taken || d < 9.0; // nothing against the walls
                } else if o.kind == KIND_FENCE || o.kind == KIND_POLE {
                    taken = taken || ((dx * o.ux + dy * o.uy).abs() < o.hu + 3.0 && (dy * o.ux - dx * o.uy).abs() < o.hv + 3.0);
                } else if o.kind == KIND_TRUNK || o.kind == KIND_ROCK {
                    let reach = o.crown_r + 150.0;
                    if dx.abs() > reach.max(80.0) || dy.abs() > reach.max(80.0) {
                        continue;
                    }
                    let d = (dx * dx + dy * dy).sqrt();
                    taken = taken || d < o.hu + 6.0;
                    if o.crown_r > 0.0 {
                        under = under || d < o.crown_r * 0.95;
                        edge = edge || d < reach;
                    }
                }
            }
            if taken || on_kept(&ch.keep, x, y, 5.0) {
                continue;
            }
            let mut clear = true;
            for k in 0..ch.air.len() {
                if !ch.air[k].clear_of(organic, x, y, 40.0) {
                    clear = false;
                }
            }
            if !clear {
                continue;
            }
            let fu = lx / 1000.0;
            let fv = ly / 1000.0;
            let desert = (w00.desert * (1.0 - fu) + w10.desert * fu) * (1.0 - fv) + (w01.desert * (1.0 - fu) + w11.desert * fu) * fv;
            let swampw = (w00.swamp * (1.0 - fu) + w10.swamp * fu) * (1.0 - fv) + (w01.swamp * (1.0 - fu) + w11.swamp * fu) * fv;
            let biome_roll = if desert + swampw > 0.0 { vnoise2(x / 600.0, y / 600.0, 70) + 0.25 * (roll(gx, gy, 71) - 0.5) } else { 2.0 };
            let dry = biome_roll < desert;
            let swamp = !dry && biome_roll < desert + swampw;
            let h = surf(&ch.hn, lx, ly);
            let water = surf(&ch.wn, lx, ly);
            if h > 65000.0 || h < water - 6.0 {
                continue;
            }
            let ground = ground_at(&ch.gcol, lx, ly);
            let wet = h < water + 1.5; // only the bed and banks of a lake lie below zero: low dry land and town lots are at zero or above
            let green = (ground.g as i32) - (ground.r as i32).max(ground.b as i32);
            let lush = (((green + 6) as f64) / 30.0).max(0.0).min(1.0);
            let snow = ground.r > 186 && ground.g > 186 && ground.b > 186;
            if snow {
                continue;
            }
            let r = roll(gx, gy, 63);
            let s = roll(gx, gy, 64);
            let clump = vnoise2(x / 130.0, y / 130.0, 72);
            let tall = vnoise2(x / 240.0, y / 240.0, 73);
            let patch = vnoise2(x / 290.0, y / 290.0, 74);
            let on_beach = !inland && !worldgen::island::on_land(seed, x, y, SHORE);
            if only.is_none() && !on_beach && !wet && !dry && lush > 0.0 && house > 42.0 {
                // (a patch may lie 33 from its spot and reach 7 beyond that: none comes through a wall)
                // the turf between the tufts: lush knee-high in open meadows, tidier on town lawns, thin under trees
                let much = lush * if house < 380.0 { 0.98 } else if under { 0.48 } else { 0.82 + 0.18 * (clump * 1.6).min(1.0) };
                let high = if house < 380.0 { 4.8 } else if under { 6.0 } else { 7.2 + 4.8 * tall + 2.2 * clump };
                for n in 0..PATCHES {
                    let q = n * 8 + 130;
                    if roll(gx, gy, q) >= much {
                        continue;
                    }
                    // one in each quarter of the spot's square
                    let bx = ((gx as f64) + 0.5 * ((n & 1) as f64) + 0.5 * roll(gx, gy, q + 1)) * STEP - ox;
                    let by = ((gy as f64) + 0.5 * ((n >> 1) as f64) + 0.5 * roll(gx, gy, q + 2)) * STEP - oy;
                    if bx < 0.0 || by < 0.0 || bx >= 1000.0 || by >= 1000.0 || paved(&ch.lift, bx, by) || on_kept(&ch.keep, ox + bx, oy + by, 5.0) {
                        continue;
                    }
                    let at = surf(&ch.hn, bx, by);
                    if at < surf(&ch.wn, bx, by) + 1.5 {
                        continue;
                    }
                    let mut c = ground_at(&ch.gcol, bx, by);
                    if patch < 0.34 {
                        c = blend(c, Color::rgb(176, 160, 96), 0.55 * (0.34 - patch) * 3.0);
                    }
                    let high = high * (0.8 + 0.4 * roll(gx, gy, q + 3));
                    out.push(Plant { kind: TURF as u8, turn: (roll(gx, gy, q + 4) * 255.0) as u8, rank: (roll(gx, gy, q + 5) * 255.0) as u8, size: high as u8, x: bx, y: by, h: at.max(0.0), col: c });
                }
            }
            let kind: usize;
            let size: f64;
            let mut col = ground;
            let mut lawn = false; // mown grass stands closer: two tufts to a spot
            if on_beach {
                if !wet && r > 0.985 && h >= water + 2.0 {
                    kind = PEBBLE;
                    size = 2.0 + 4.0 * s * s;
                    col = Color::WHITE;
                } else {
                    continue;
                }
            } else if wet || (h < water + 18.0 && house > 380.0 && (swamp || r < 0.24 || (h < water + 10.0 && r > 0.88))) {
                // the water's edge: reeds, cattails and river pebbles along banks and lake coves
                if !swamp && h >= water - 4.0 && h < water + 10.0 && r > 0.88 {
                    kind = PEBBLE;
                    size = 2.5 + 5.0 * s * s;
                    col = Color::WHITE;
                } else {
                    let p = if swamp { 0.34 } else if wet { 0.19 } else { 0.19 * (1.0 - ((h - water - 3.0) / 15.0).max(0.0).min(1.0)) };
                    let min_clump = if swamp { 0.45 } else { 0.42 };
                    if r >= p || clump < min_clump {
                        continue;
                    }
                    kind = REED;
                    size = 22.0 + 12.0 * s;
                    col = blend(ground, Color::rgb(112, 140, 66), 0.7);
                }
            } else if !dry && house > 380.0 && h >= water + 2.0 && h < water + 32.0 && r < 0.22 {
                // lush ferns and damp tall grass lining riverbanks and lakeshores
                if r < 0.09 {
                    kind = FERN;
                    size = 10.0 + 9.0 * s;
                    col = blend(ground, Color::rgb(68, 114, 48), 0.75);
                } else {
                    kind = MEADOW;
                    size = 10.0 + 7.0 * s;
                }
            } else if dry {
                if r < 0.015 + 0.20 * ((clump - 0.5) * 3.0).max(0.0).min(1.0) {
                    kind = DRY;
                    size = 7.0 + 8.0 * s;
                    col = blend(ground, Color::rgb(160, 134, 78), 0.55);
                } else if r > 0.975 {
                    kind = PEBBLE;
                    size = 2.0 + 4.0 * s * s;
                    col = Color::WHITE;
                } else {
                    continue;
                }
            } else if house < 380.0 {
                // gardens and streets: a short lawn, flower beds along some walls
                if house < 40.0 && vnoise2(x / 110.0, y / 110.0, 75) > 0.46 && r < 0.8 {
                    let c = vnoise2(x / 260.0, y / 260.0, 76);
                    kind = if c < 0.42 { FLOWER_YELLOW } else if c < 0.58 { FLOWER_WHITE } else { FLOWER_VIOLET };
                    size = 8.0 + 4.0 * s;
                } else if r < 0.95 * lush {
                    kind = GRASS;
                    size = 6.0 + 3.5 * s + 2.0 * clump;
                    lawn = true;
                } else if r > 0.992 {
                    kind = FLOWER_WHITE;
                    size = 5.0 + 2.0 * s;
                } else {
                    continue;
                }
            } else if (under || edge) && pal.forest && ch.forest {
                // the floor of a tall wood: bilberry in low drifts, ferns in others, some of them dried, and thin grass between them
                let berry = vnoise2(x / 360.0, y / 360.0, 78);
                let ferns = ((clump - 0.40) * 2.4).max(0.04).min(0.44);
                if r < 0.60 * ((berry - 0.52) * 5.0).max(0.0).min(1.0) {
                    kind = SHRUB;
                    size = 9.0 + 9.0 * s;
                    col = blend(ground, if roll(gx, gy, 69) < 0.16 { Color::rgb(112, 74, 50) } else { Color::rgb(62, 92, 48) }, 0.8);
                } else if roll(gx, gy, 69) < 0.02 {
                    kind = SHRUB;
                    size = 20.0 + 14.0 * s;
                    col = blend(ground, Color::rgb(66, 104, 46), 0.8);
                } else if r < ferns {
                    kind = FERN;
                    size = 11.0 + 13.0 * s * (0.5 + clump);
                    let dead = roll(gx, gy, 68) < 0.12 + 0.9 * (patch - 0.5).max(0.0);
                    col = blend(ground, if dead { Color::rgb(134, 98, 60) } else if tall > 0.5 { Color::rgb(70, 112, 46) } else { Color::rgb(92, 122, 50) }, 0.75);
                } else if r < ferns + 0.05 + 0.34 * lush {
                    kind = GRASS;
                    size = 6.0 + 6.0 * s;
                } else {
                    continue;
                }
            } else if !under && edge && house > 500.0 && roll(gx, gy, 69) < 0.045 * lush * (clump * 2.0).min(1.0) {
                kind = SHRUB;
                size = 24.0 + 18.0 * s;
                col = blend(ground, if tall > 0.5 { Color::rgb(74, 112, 48) } else { Color::rgb(96, 120, 52) }, 0.8);
            } else if under && pal.forest && roll(gx, gy, 69) < 0.012 * lush {
                kind = SHRUB;
                size = 20.0 + 14.0 * s;
                col = blend(ground, Color::rgb(66, 104, 46), 0.8);
            } else if under && pal.forest {
                // the floor of a tall wood: ferns in drifts, thin grass between them
                let ferns = ((clump - 0.40) * 2.4).max(0.04).min(0.44);
                if r < ferns {
                    kind = FERN;
                    size = 11.0 + 13.0 * s * (0.5 + clump);
                    col = blend(ground, if tall > 0.5 { Color::rgb(70, 118, 46) } else { Color::rgb(92, 128, 50) }, 0.75);
                } else if r < ferns + 0.34 * lush {
                    kind = GRASS;
                    size = 6.0 + 6.0 * s;
                } else {
                    continue;
                }
            } else if under {
                if r < 0.07 {
                    kind = FERN;
                    size = 9.0 + 7.0 * s;
                    col = blend(ground, Color::rgb(76, 122, 54), 0.7);
                } else if r < 0.07 + 0.45 * lush * clump {
                    kind = GRASS;
                    size = 6.0 + 5.0 * s;
                } else {
                    continue;
                }
            } else if edge {
                // the edge of a wood: the thickest growth
                if r < 0.05 {
                    kind = FERN;
                    size = 10.0 + 7.0 * s;
                    col = blend(ground, Color::rgb(84, 128, 56), 0.65);
                } else if r < 0.05 + 0.92 * lush {
                    kind = if roll(gx, gy, 65) < 0.35 { MEADOW } else { GRASS };
                    size = 12.0 + 5.0 * s + 4.0 * tall;
                } else {
                    continue;
                }
            } else if patch > 0.62 && r < 0.16 * lush {
                let c = vnoise2(x / 700.0, y / 700.0, 77);
                kind = if c < 0.45 { FLOWER_YELLOW } else if c < 0.56 { FLOWER_WHITE } else { FLOWER_VIOLET };
                size = 9.0 + 5.0 * s;
            } else if swamp && r < 0.04 {
                kind = FERN;
                size = 10.0 + 6.0 * s;
                col = blend(ground, Color::rgb(78, 110, 52), 0.7);
            } else if r < (0.34 + 0.95 * ((clump - 0.18) * 2.2).max(0.0).min(1.0)) * lush {
                if tall > 0.54 {
                    kind = MEADOW;
                    size = 12.5 + 6.5 * s;
                } else {
                    kind = GRASS;
                    size = 9.5 + 5.0 * s + 3.0 * clump;
                }
                if swamp {
                    col = blend(ground, Color::rgb(92, 112, 52), 0.35);
                }
            } else if r > 0.996 {
                kind = PEBBLE;
                size = 2.0 + 4.0 * s * s;
                col = Color::WHITE;
            } else {
                continue;
            }
            if kind == SHRUB {
                if ch.trod.iter().any(|t| (t.0 - lx).abs() < 0.01 && (t.1 - ly).abs() < 0.01) {
                    continue;
                }
            } else if only.is_some() {
                continue;
            }
            // patches of dry and of fresh grass, faint, so that the field is not one colour
            if kind == GRASS || kind == MEADOW {
                if patch < 0.34 {
                    col = blend(col, Color::rgb(176, 160, 96), 0.55 * (0.34 - patch) * 3.0);
                }
            }
            let turn = (roll(gx, gy, 66) * 255.0) as u8;
            let rank = (roll(gx, gy, 67) * 255.0) as u8;
            out.push(Plant { kind: kind as u8, turn: turn, rank: rank, size: size as u8, x: lx, y: ly, h: h.max(0.0), col: col });
            if lawn && house > 22.0 {
                // the second tuft half a step along, if that is no road either
                let (bx, by) = (lx + 0.5 * STEP, ly + STEP * (roll(gx, gy, 68) - 0.5));
                if !paved(&ch.lift, bx, by) && !on_kept(&ch.keep, ox + bx, oy + by, 5.0) {
                    out.push(Plant { kind: kind as u8, turn: turn.wrapping_add(97), rank: rank.wrapping_add(128), size: size as u8, x: bx, y: by, h: surf(&ch.hn, bx, by).max(0.0), col: ground_at(&ch.gcol, bx, by) });
                }
            }
        }
    }
}

pub(crate) fn turn_of(a: f64) -> u8 {
    let k = -a / 6.283185307179586;
    (((k - k.floor()) * 256.0) as u32 % 256) as u8
}

// The sprays of leaves on the trees of a chunk: on the clumps of the broadleaf crowns and round the skirts of the pines, as foliage.rs
// draws them.
pub fn crowns(seed: &Seed, pal: &Pal, ch: &Chunk, out: &mut Vec<Plant>) {
    if pal.forest || !ch.detail || ch.gcol.len() != NODES * NODES {
        return; // the branching trees have leaves of their own
    }
    let ox = (ch.cx as f64) * 1000.0;
    let oy = (ch.cy as f64) * 1000.0;
    let hs = if ch.forest { 1.45 } else { 1.0 };
    for n in 0..ch.obs.len() {
        let o = &ch.obs[n];
        if o.kind != KIND_TRUNK || o.crown_r <= 0.0 {
            continue;
        }
        let mut gx = (o.x / 200.0).floor() as i32;
        let mut gy = (o.y / 200.0).floor() as i32;
        let mut ts = tree_style(o.x, o.y, hs);
        let mut swamp = spot_biome(seed, o.x, o.y) == SWAMP;
        let mut th = if swamp { ts.height * 1.15 } else { ts.height };
        // a tree an edit file placed has the kind, size and numbers the file gives it (scatter.rs)
        if o.grown > 0 {
            let p = scatter::placed_tree(o.grown - 1, o.x, o.y, hs, o.size);
            ts = p.0;
            swamp = p.1;
            th = p.2;
            gx = p.3;
            gy = p.4;
        }
        let foot = o.z0 + 4.0;
        let lx = o.x - ox;
        let ly = o.y - oy;
        let base = gx.wrapping_mul(53).wrapping_add(gy.wrapping_mul(97));
        if foliage::is_pine(&ts, swamp) {
            let (nx, ny) = foliage::lean(gx, gy, ts.height);
            for i in 0..foliage::TIERS {
                let t = foliage::tier(pal, &ts, i, gx, gy);
                let per = if i < 2 { 9 } else if i < 4 { 7 } else { 4 };
                for k in 0..per {
                    let q = base.wrapping_add((i * 16 + k) as i32);
                    let a = 6.283185307179586 * ((k as f64) + 0.7 * roll(q, gy, 101)) / (per as f64);
                    let in_from = 0.62 + 0.36 * roll(q, gy, 102);
                    let z = t.z + (1.0 - in_from) * (t.top - t.z) * 0.85;
                    let x = lx + nx * t.z / ts.height + t.r * in_from * (cos(a as f32) as f64);
                    let y = ly + ny * t.z / ts.height + t.r * in_from * (sin(a as f32) as f64);
                    let size = (t.r * 0.24).max(5.0).min(18.0);
                    out.push(Plant { kind: NEEDLES as u8, turn: turn_of(a), rank: (roll(q, gx, 103) * 255.0) as u8, size: size as u8, x: x, y: y, h: (foot + z).max(0.0), col: t.col.scaled((0.91 + 0.18 * roll(q, gx, 104)) as f32) });
                }
            }
        } else {
            let mut blobs = ts.blobs;
            if ts.kind == PINE {
                // a swamp pine is a cypress: the leafy blobs (scatter.rs does the same)
                for i in 0..4 {
                    let k = th / 116.0;
                    let b = worldgen::trees::LEAFY_BLOBS[i];
                    blobs[i] = [b[0] * k, b[1] * k, b[2] * k, b[3] * k, b[4]];
                }
            }
            let mut list = [foliage::Clump { x: 0.0, y: 0.0, z: 0.0, r: 0.0, col: Color::BLACK }; foliage::CLUMPS];
            foliage::crown(pal, &ts, &blobs, swamp, th, gx, gy, &mut list);
            for i in 0..foliage::CLUMPS {
                let c = list[i];
                let per = if i == 0 { 16 } else if i < 4 { 10 } else { 4 };
                for k in 0..per {
                    let q = base.wrapping_add((i * 32 + k) as i32);
                    // spread over the clump's surface, more on its upper half than under it
                    let a = 6.283185307179586 * ((k as f64) * 0.618 + 0.3 * roll(q, gy, 105));
                    let up = -0.45 + 1.4 * ((k as f64) + roll(q, gy, 106)) / (per as f64);
                    let flat = (1.0 - (up * up).min(0.92)).sqrt();
                    let x = lx + c.x + c.r * 0.96 * flat * (cos(a as f32) as f64);
                    let y = ly + c.y + c.r * 0.96 * flat * (sin(a as f32) as f64);
                    let z = c.z + c.r * 0.82 * up;
                    let size = (c.r * 0.24).max(5.0).min(14.0);
                    out.push(Plant { kind: SPRAY as u8, turn: turn_of(a), rank: (roll(q, gx, 107) * 255.0) as u8, size: size as u8, x: x, y: y, h: (foot + z).max(0.0), col: c.col.scaled((0.91 + 0.14 * up + 0.12 * roll(q, gx, 108)) as f32) });
                }
            }
        }
    }
}
