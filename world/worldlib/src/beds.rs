// beds - what grows in rows and beds: the crops of the fields, the vegetables, the flowers before the houses and in the planters, and the
// bushes of the gardens (docs/design/props.md). Two parts, like a hedge (hedge.rs): a plain body in the chunk's mesh, which is all one sees
// from far off, and near the camera the plants themselves, drawn instanced and moved by the wind (groundcover.rs has their shapes).
// Nothing here stops anybody or is known to the rules.

use fang::batch::{Batch, MAT_PLAIN};
use fang::color::Color;
use worldgen::hash::hash2;

use crate::chunk::{surf, Chunk, NODES};
use crate::gfx::Pal;
use crate::groundcover::{turn_of, Plant, CABBAGE, DAHLIA, MAIZE, MARIGOLD, POTATO, SHRUB, WHEAT};
use crate::mats::MAT_FOLIAGE;
use crate::shapes::{pt, quad_pts};
use crate::solids::{shell, Here};

pub const FIELD: u8 = 0; // a row of a field, its tint which crop
pub const VEGETABLES: u8 = 1; // three rows along u
pub const FLOWERS: u8 = 2;
pub const PLANTER: u8 = 3; // flowers in earth of a height of its own
pub const BUSH: u8 = 4; // one bush of a garden and a smaller one beside it

// A bed of a chunk: its middle (local to the chunk), the way it runs, its size, the height of its earth (planters only).
#[derive(Clone, Copy)]
pub struct Bed {
    pub kind: u8,
    pub tint: u8,
    pub x: f64,
    pub y: f64,
    pub ux: f64,
    pub uy: f64,
    pub len: f64,
    pub wid: f64,
    pub level: f64,
    pub seed: i32,
}

// A crop: its kind of plant, their height, how far apart they stand along the row and how many side by side, how far to the side, the
// colour, and the body: its half width and height.
struct Crop {
    kind: usize,
    high: f64,
    step: f64,
    abreast: i32,
    side: f64,
    col: u32,
    half: f64,
    body: f64,
}

const CROPS: [Crop; 3] = [
    Crop { kind: WHEAT, high: 33.0, step: 13.0, abreast: 3, side: 19.0, col: 0xb39a58, half: 25.0, body: 20.0 },
    Crop { kind: POTATO, high: 17.0, step: 15.0, abreast: 1, side: 3.0, col: 0x56703a, half: 7.0, body: 3.4 },
    Crop { kind: MAIZE, high: 64.0, step: 17.0, abreast: 1, side: 4.0, col: 0x6f8444, half: 3.0, body: 24.0 },
];

const BUSHES: [u32; 4] = [0x4c6036, 0x55683a, 0x44583a, 0x626a3c];
const PETALS: [u32; 5] = [0xa8472f, 0xb98632, 0x8d5070, 0xbdb29a, 0x9c5a33]; // what grew before such a house: rust, ochre, mauve, cream, copper

fn roll(seed: i32, i: i32, salt: i32) -> f64 {
    hash2(seed.wrapping_add(i.wrapping_mul(7919)), i.wrapping_sub(seed.wrapping_mul(31)), salt)
}

// The body of a field's row: a low ridge in the crop's colour, darker down its sides, uneven like what stands there.
pub fn body(b: &mut Batch, pal: &Pal, hn: &[f32; 121], bed: &Bed) {
    if bed.kind == BUSH || bed.kind == FLOWERS {
        lumps(b, pal, hn, bed);
    }
    if bed.kind != FIELD {
        return;
    }
    let c = &CROPS[(bed.tint % 3) as usize];
    b.mat = MAT_FOLIAGE;
    let n = ((bed.len / 46.0) as i32).max(1);
    let top = pal.hex(c.col).scaled(0.80);
    let side = top.scaled(0.66);
    // the four points of a section: foot, shoulder, shoulder, foot
    let cut = |i: i32| {
        let a = -bed.len * 0.5 + bed.len * (i as f64) / (n as f64);
        let (x, y) = (bed.x + bed.ux * a, bed.y + bed.uy * a);
        let g = surf(hn, x, y);
        let h = c.body * (0.86 + 0.28 * roll(bed.seed, i, 366));
        let at = |w: f64, h: f64| pt(x - bed.uy * w, g + h, y + bed.ux * w);
        [at(-c.half, 0.0), at(-c.half * 0.72, h), at(c.half * 0.72, h * 0.96), at(c.half, 0.0), at(0.0, 0.0)]
    };
    let mut p = cut(0);
    quad_pts(b, p[0], p[1], p[2], p[3], cut(1)[4], side);
    for i in 0..n {
        let q = cut(i + 1);
        let inside = (p[4] + q[4]) * 0.5;
        quad_pts(b, p[0], q[0], q[1], p[1], inside, side);
        quad_pts(b, p[1], q[1], q[2], p[2], inside, top.scaled((0.94 + 0.12 * roll(bed.seed, i, 367)) as f32));
        quad_pts(b, p[2], q[2], q[3], p[3], inside, side);
        if i == n - 1 {
            quad_pts(b, q[0], q[1], q[2], q[3], p[4], side);
        }
        p = q;
    }
    b.mat = MAT_PLAIN;
}

// The dark inside of a garden bush, and the low green of a flower bed clump by clump: what is seen of them beyond the plants, and what one
// who places a bush sees in the hand.
fn lumps(b: &mut Batch, pal: &Pal, hn: &[f32; 121], bed: &Bed) {
    b.mat = MAT_FOLIAGE;
    let mut lump = |a: f64, c: f64, ru: f64, rw: f64, high: f64, col: Color| {
        let (x, y) = (bed.x + bed.ux * a - bed.uy * c, bed.y + bed.uy * a + bed.ux * c);
        let h = Here::new(x, y, surf(hn, x, y), bed.ux, bed.uy);
        shell(b, &vec![h.ring(0.0, 0.0, -2.0, ru * 0.72, rw * 0.72, 6), h.ring(0.0, 0.0, high * 0.45, ru, rw, 6), h.ring(0.0, 0.0, high, ru * 0.5, rw * 0.5, 6)], false, true, col);
    };
    if bed.kind == BUSH {
        let col = pal.hex(BUSHES[(bed.tint & 3) as usize]).scaled(1.3);
        lump(0.0, 0.0, 8.0, 8.0, 17.0, col);
        lump(13.0, 4.0, 5.6, 5.6, 12.0, col.scaled(0.92));
    } else {
        let n = (bed.len / 8.0) as i32;
        for clump in 0..(n + 3) / 4 {
            let (petal, tall) = clump_of(bed, clump);
            let (a0, a1) = (-0.5 * bed.len + clump as f64 * 32.0, (-0.5 * bed.len + clump as f64 * 32.0 + 32.0).min(0.5 * bed.len));
            lump((a0 + a1) * 0.5, 0.0, (a1 - a0) * 0.5 - 1.5, bed.wid * 0.5 - 2.5, if tall { 8.0 } else { 5.0 }, pal.hex(0x44562f).mix(pal.hex(petal), 0.22).scaled(0.8));
        }
    }
    b.mat = MAT_PLAIN;
}

// The colour of a clump of flowers, and whether they are the tall ones.
fn clump_of(bed: &Bed, clump: i32) -> (u32, bool) {
    (PETALS[(((roll(bed.seed, clump, 375) * 5.0) as usize) + bed.tint as usize) % 5], roll(bed.seed, clump, 376) < 0.45)
}

// The plants of a chunk's beds, added to `out`.
pub fn plants(pal: &Pal, ch: &Chunk, out: &mut Vec<Plant>) {
    if !ch.detail || ch.gcol.len() != NODES * NODES {
        return;
    }
    for bed in ch.beds.iter() {
        grow(pal, &ch.hn, bed, out);
    }
}

// The plants of one bed.
pub fn grow(pal: &Pal, hn: &[f32; 121], bed: &Bed, out: &mut Vec<Plant>) {
    let mut put = |kind: usize, a: f64, w: f64, high: f64, i: i32, col: Color| {
        let (x, y) = (bed.x + bed.ux * a - bed.uy * w, bed.y + bed.uy * a + bed.ux * w);
        let h = if bed.kind == PLANTER { bed.level } else { surf(hn, x, y) };
        let light = 0.88 + 0.24 * roll(bed.seed, i, 371);
        out.push(Plant { kind: kind as u8, turn: turn_of(6.28 * roll(bed.seed, i, 372)), rank: (roll(bed.seed, i, 373) * 255.0) as u8, size: (high * (0.84 + 0.32 * roll(bed.seed, i, 374))) as u8, x: x, y: y, h: h.max(0.0), col: col.scaled(light as f32) });
    };
    if bed.kind == FIELD {
        let c = &CROPS[(bed.tint % 3) as usize];
        let n = (bed.len / c.step) as i32;
        for i in 0..n {
            for j in 0..c.abreast {
                let k = i * c.abreast + j;
                if roll(bed.seed, k, 368) < 0.06 {
                    continue; // (one that did not come up)
                }
                let a = -0.5 * bed.len + (i as f64 + 0.15 + 0.7 * roll(bed.seed, k, 369)) * bed.len / (n as f64);
                let w = if c.abreast > 1 { c.side * (j as f64 - 1.0) } else { 0.0 } + (roll(bed.seed, k, 370) - 0.5) * 0.7 * c.side;
                put(c.kind, a, w, c.high, k, pal.hex(c.col));
            }
        }
    } else if bed.kind == VEGETABLES {
        for r in 0..3 {
            let w = (bed.wid * 0.5 - 18.0) * (r as f64 - 1.0);
            let what = (roll(bed.seed, r, 355) * 4.0) as i32;
            let (kind, high, step, col) = if what == 0 { (POTATO, 15.0, 14.0, 0x5a723c) } else if what == 1 { (CABBAGE, 12.0, 20.0, 0x6f8a62) } else if what == 2 { (CABBAGE, 11.0, 20.0, 0x6f7462) } else { (DAHLIA, 21.0, 18.0, 0xa8472f) };
            let n = ((bed.len - 16.0) / step) as i32;
            for i in 0..n {
                let k = r * 64 + i;
                if roll(bed.seed, k, 368) < 0.14 {
                    continue;
                }
                let a = -0.5 * bed.len + 8.0 + (i as f64 + 0.3 + 0.4 * roll(bed.seed, k, 369)) * step;
                put(kind, a, w + 5.0 * (roll(bed.seed, k, 370) - 0.5), high, k, pal.hex(col));
            }
        }
    } else if bed.kind == BUSH {
        let col = pal.hex(BUSHES[(bed.tint & 3) as usize]);
        put(SHRUB, 0.0, 0.0, 34.0, 0, col);
        put(SHRUB, 13.0, 4.0, 25.0, 1, col);
    } else {
        // low ones along the edge, taller ones behind them, in clumps of one colour
        let step = if bed.kind == PLANTER { 5.6 } else { 8.0 };
        let n = (bed.len / step) as i32;
        for i in 0..n {
            let a = -0.5 * bed.len + (i as f64 + 0.2 + 0.6 * roll(bed.seed, i, 369)) * step;
            let (petal, tall) = clump_of(bed, i / 4);
            let col = pal.hex(petal);
            if roll(bed.seed, i, 368) < 0.1 {
                continue;
            }
            let w = (bed.wid * 0.5 - 5.0) * if i % 2 == 0 { -1.0 } else { 1.0 };
            put(if tall { DAHLIA } else { MARIGOLD }, a, w + 3.0 * (roll(bed.seed, i, 370) - 0.5), if tall { 22.0 } else { 11.0 }, i, col);
        }
    }
}
