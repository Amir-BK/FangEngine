// yardlife - the small things by which one sees that people lived there: a scarecrow in the field, poles for beans, a watering can by the
// bed, whitewashed bricks round the flowers, tools against the shed, a basket under the washing, chess on the garden table, a paper on
// the bench, the loudspeakers on lamps and poles (docs/design/props.md). Only the picture: nothing here stops anybody or is known to the
// rules, so they are thin, low, or within what stops one already. `beside` puts them where townprops.rs' props are, by those props' own numbers.

use fang::batch::{Batch, GRAIN_NONE, MAT_PLAIN};
use fang::color::Color;
use fang::math::{cos, sin};
use worldgen::hash::hash2;

use crate::chunk::surf;
use crate::gfx::Pal;
use crate::mats::{MAT_CLOTH, MAT_CONCRETE, MAT_ENAMEL, MAT_FOLIAGE, MAT_WOOD};
use crate::solids::{face, sheet, shell, Here, TAU};
use crate::townprops::{Prop, PROP_BENCH, PROP_CROP, PROP_FLOWERS, PROP_LAMP, PROP_POLE, PROP_PUMP, PROP_SHED, PROP_TABLE, PROP_VEG, PROP_WASHING};

pub fn roll(seed: i32, i: i32) -> f64 {
    hash2(seed.wrapping_add(i.wrapping_mul(7919)), i.wrapping_sub(seed.wrapping_mul(31)), 398)
}

fn mat(b: &mut Batch, m: u8) {
    b.mat = m;
    b.grain = GRAIN_NONE;
}

// A frame lying on its side: what was up now points along u of `h`, its origin at (u, w, z).
fn along(h: &Here, u: f64, w: f64, z: f64) -> Here {
    Here { origin: h.at(u, w, z), u: h.w, w: h.up, up: h.u }
}

// Two horns of the village radio, back to back on a pole, their middle `z` up; one of them hangs its head.
pub fn horns(b: &mut Batch, pal: &Pal, h: &Here, z: f64) {
    let grey = pal.hex(0x7d7f77);
    mat(b, MAT_ENAMEL);
    h.block(b, -4.6, 4.6, -4.4, 4.4, z - 1.2, z + 1.2, pal.hex(0x4a4742));
    for s in [-1.0, 1.0] {
        let side = h.moved(0.0, 0.0, 0.0, if s > 0.0 { 0.25 } else { 3.3 });
        let q = along(&side.tipped(if s > 0.0 { 0.10 } else { 0.34 }), 3.0, 0.0, z);
        let q = if s > 0.0 { q } else { Here { origin: side.at(3.0, 0.0, z), u: q.u, w: q.w, up: q.up } };
        let mut rings = Vec::new();
        for (r, at) in [(2.6, 0.0), (2.6, 3.6), (1.5, 4.4), (2.3, 9.0), (4.2, 13.0), (7.4, 16.4), (7.8, 16.8), (6.8, 16.2), (3.4, 12.0), (1.8, 8.6)] {
            rings.push(q.ring(0.0, 0.0, at, r, r, 10));
        }
        shell(b, &rings, true, true, grey);
    }
    mat(b, MAT_PLAIN);
}

// An enamel plate with a red flash on it, nailed to a pole `r` thick: high voltage.
pub fn warning(b: &mut Batch, pal: &Pal, h: &Here, r: f64, z: f64) {
    mat(b, MAT_ENAMEL);
    h.block(b, r - 0.4, r + 0.3, -3.4, 3.4, z, z + 9.4, pal.hex(0xa99a62));
    let u = r + 0.36;
    let ink = pal.hex(0x3a3632);
    let flash = pal.hex(0x7c3128);
    let inside = h.at(0.0, 0.0, z + 5.0);
    face(b, [h.at(u, 0.7, z + 8.6), h.at(u, -1.5, z + 4.4), h.at(u, 0.3, z + 4.4), h.at(u, 1.5, z + 8.4)], inside, flash);
    face(b, [h.at(u, -0.6, z + 5.0), h.at(u, 1.5, z + 5.0), h.at(u, -0.7, z + 1.2), h.at(u, -0.7, z + 1.2)], inside, flash);
    for (w0, w1) in [(-3.0, -2.6), (2.6, 3.0)] {
        face(b, [h.at(u, w0, z + 0.4), h.at(u, w1, z + 0.4), h.at(u, w1, z + 9.0), h.at(u, w0, z + 9.0)], inside, ink);
    }
    mat(b, MAT_PLAIN);
}

// Two poles crossed, an old coat on them, a sack for a head and a hat: 66 high, its arms along w.
pub fn scarecrow(b: &mut Batch, pal: &Pal, h: &Here, seed: i32) {
    let wood = pal.hex(0x6a5a47);
    let coat = pal.hex([0x5b5245, 0x4d5450, 0x64503f][((roll(seed, 1) * 3.0) as usize).min(2)]);
    mat(b, MAT_WOOD);
    h.bar(b, &[[0.0, 0.0, -4.0], [0.6, 0.4, 58.0]], 1.2, 5, wood);
    h.bar(b, &[[0.6, -24.0, 45.6], [1.0, 24.0, 48.4]], 0.9, 5, wood);
    mat(b, MAT_CLOTH);
    // the coat: from the shoulders to a torn hem, open in front
    let ring = |z: f64, u: f64, w: f64, k: f64| vec![h.at(u, -w * 0.6, z), h.at(u * 1.1, -w * 0.12, z + k), h.at(u * 1.1, w * 0.12, z - k), h.at(u, w * 0.6, z), h.at(0.0, w, z + k), h.at(-u, w * 0.6, z - k), h.at(-u, -w * 0.6, z + k), h.at(0.0, -w, z)];
    shell(b, &vec![ring(17.0, 5.6, 10.6, 1.8), ring(30.0, 4.6, 8.4, 0.0), ring(43.0, 4.0, 8.8, 0.0), ring(49.4, 2.4, 7.6, 0.0), ring(51.0, 1.6, 2.4, 0.0)], false, true, coat);
    for s in [-1.0, 1.0] {
        // sleeves that hang from the cross pole, straw at their ends
        let cut = |w: f64, z: f64, r: f64, low: f64| vec![h.at(-r, s * w, z), h.at(0.0, s * w, z + r), h.at(r, s * w, z), h.at(r * 0.5, s * w, z - low), h.at(-r * 0.5, s * w, z - low)];
        shell(b, &vec![cut(6.4, 47.0, 3.0, 5.0), cut(14.0, 47.2, 2.5, 6.4), cut(21.0, 47.4, 2.2, 7.4)], true, true, coat.scaled(0.92));
        for i in 0..4 {
            let t = i as f64 - 1.5;
            sheet(b, [h.at(t * 0.7, s * 20.4, 45.0), h.at(t * 0.7 + 0.6, s * 20.4, 45.0), h.at(t * 1.5, s * (25.6 + 0.6 * t), 42.6 - t), h.at(t * 1.5, s * (25.6 + 0.6 * t), 42.6 - t)], pal.hex(0x9a8655));
        }
    }
    // the front of the coat, and twine round it
    face(b, [h.at(6.3, -0.5, 18.0), h.at(6.3, 0.5, 18.0), h.at(4.5, 0.5, 44.0), h.at(4.5, -0.5, 44.0)], h.at(0.0, 0.0, 30.0), coat.scaled(0.55));
    let g = [vec![h.ring(0.0, 0.0, 31.0, 5.2, 8.9, 8)], vec![h.ring(0.0, 0.0, 32.2, 5.2, 8.9, 8)]];
    shell(b, &vec![g[0][0].clone(), g[1][0].clone()], true, true, pal.hex(0x857550));
    h.lathe(b, 0.8, 0.2, &[(1.6, 50.0), (4.0, 53.0), (4.4, 57.0), (3.4, 60.4), (1.4, 61.4)], 8, pal.hex(0x8c7f62));
    for w in [-1.5, 1.7] {
        h.block(b, 4.4, 5.2, w - 0.6, w + 0.6, 56.6, 57.8, pal.hex(0x2f2b26));
    }
    let hat = h.moved(0.6, 0.2, 59.4, 0.0).tipped(0.16);
    let felt = pal.hex(0x4a4239);
    let mut rings = Vec::new();
    for (r, z) in [(3.4, -0.1), (7.6, -0.5), (7.7, 0.2), (4.2, 0.8), (3.9, 4.2), (2.4, 4.8)] {
        rings.push(hat.ring(0.0, 0.0, z, r, r, 9));
    }
    shell(b, &rings, true, true, felt);
    mat(b, MAT_PLAIN);
}

// Sticks tied together in pairs over a ridge along w, `half` to each side, and beans that climb them.
pub fn bean_poles(b: &mut Batch, pal: &Pal, h: &Here, half: f64, seed: i32) {
    let wood = pal.hex(0x746450);
    let n = ((half * 2.0 / 13.0) as i32).max(2);
    mat(b, MAT_WOOD);
    h.bar(b, &[[0.0, -half - 3.0, 44.6], [0.0, half + 3.0, 45.6]], 0.6, 4, wood);
    for i in 0..n {
        let w = -half + 2.0 * half * i as f64 / (n - 1) as f64;
        for s in [-1.0, 1.0] {
            h.bar(b, &[[s * 9.0, w, -2.0], [-s * 1.6, w + s * 0.8, 49.0]], 0.55, 4, wood.scaled(0.9 + 0.1 * s as f32));
        }
    }
    mat(b, MAT_FOLIAGE);
    let leaf = pal.hex(0x51653a);
    for i in 0..n {
        let w = -half + 2.0 * half * i as f64 / (n - 1) as f64;
        for s in [-1.0f64, 1.0] {
            for j in 0..7 {
                let k = i * 16 + j * 2 + if s > 0.0 { 1 } else { 0 };
                let z = 5.0 + 5.8 * j as f64 + 2.0 * roll(seed, k + 100);
                let u = s * (9.0 - 10.6 * (z + 2.0) / 51.0);
                let t = (roll(seed, k + 200) as f32) * TAU;
                let r = 2.6 + 1.6 * roll(seed, k + 300);
                let (du, dw) = (r * cos(t) as f64, r * sin(t) as f64);
                // (three leaves on a stalk are one kite here)
                sheet(b, [h.at(u, w, z), h.at(u + du - dw * 0.5, w + dw + du * 0.5, z - 0.3), h.at(u + du * 2.0, w + dw * 2.0, z - 2.4), h.at(u + du + dw * 0.5, w + dw - du * 0.5, z - 0.3)], leaf.scaled(0.84 + 0.34 * roll(seed, k + 400) as f32));
            }
        }
    }
    mat(b, MAT_PLAIN);
}

// A can of zinc, its spout along +u.
pub fn watering_can(b: &mut Batch, pal: &Pal, h: &Here) {
    let zinc = pal.hex(0x83867f);
    mat(b, MAT_ENAMEL);
    let mut rings = Vec::new();
    for (z, r) in [(0.0, 3.9), (0.6, 4.1), (7.6, 3.7), (8.0, 3.9), (8.0, 3.4), (5.2, 3.4)] {
        rings.push(h.ring(0.0, 0.0, z, r, r, 10));
    }
    shell(b, &rings, true, true, zinc);
    h.bar(b, &[[3.4, 0.0, 1.8], [7.4, 0.0, 5.4], [10.6, 0.0, 9.6]], 0.7, 5, zinc.scaled(0.94));
    let rose = Here { origin: h.at(10.4, 0.0, 9.4), u: h.w, w: h.up * 0.8 - h.u * 0.6, up: h.u * 0.8 + h.up * 0.6 };
    rose.lathe(b, 0.0, 0.0, &[(0.7, 0.0), (2.0, 1.8), (1.8, 2.2)], 8, zinc.scaled(0.9));
    h.bar(b, &[[2.8, 0.0, 8.0], [1.6, 0.0, 11.6], [-2.6, 0.0, 11.4], [-5.6, 0.0, 7.4], [-3.9, 0.0, 3.0]], 0.45, 4, zinc.scaled(0.8));
    mat(b, MAT_PLAIN);
}

// A pail of enamel, `water`: something in it.
pub fn pail(b: &mut Batch, pal: &Pal, h: &Here, col: Color) {
    mat(b, MAT_ENAMEL);
    let mut rings = Vec::new();
    for (z, r) in [(0.0, 3.6), (0.8, 3.8), (8.8, 5.0), (9.2, 5.3), (9.2, 4.7), (4.0, 4.0)] {
        rings.push(h.ring(0.0, 0.0, z, r, r, 10));
    }
    shell(b, &rings, true, true, col);
    // the handle lies on the rim
    let mut path = Vec::new();
    for k in 0..7 {
        let t = (k as f32) * (TAU / 12.0);
        path.push([5.4 * sin(t) as f64, 5.2 * cos(t) as f64, 9.0 - 1.6 * sin(t) as f64]);
    }
    h.bar(b, &path, 0.28, 4, pal.hex(0x55524b));
    mat(b, MAT_PLAIN);
}

// A basket of willow with washing in it, and a peg or two beside it.
pub fn basket(b: &mut Batch, pal: &Pal, h: &Here, seed: i32) {
    let willow = pal.hex(0x7d6748);
    mat(b, MAT_WOOD);
    let mut rings = Vec::new();
    for (z, r) in [(0.0, 7.0), (2.6, 8.2), (2.9, 8.6), (5.6, 9.4), (5.9, 9.8), (8.6, 10.4), (9.4, 10.9), (9.6, 10.0), (6.6, 9.2)] {
        rings.push(h.ring(0.0, 0.0, z, r * 1.25, r * 0.86, 12));
    }
    shell(b, &rings, true, true, willow);
    for s in [-1.0, 1.0] {
        h.bar(b, &[[s * 13.0, -3.0, 9.2], [s * 14.0, -2.0, 12.0], [s * 14.0, 2.0, 12.0], [s * 13.0, 3.0, 9.2]], 0.6, 4, willow.scaled(0.86));
    }
    mat(b, MAT_CLOTH);
    for (i, (u, w, r, col)) in [(-3.6, 0.6, 6.6, 0x9b9687), (4.6, -1.0, 5.4, 0x67727a)].iter().enumerate() {
        let mut rings = Vec::new();
        for (z, k) in [(6.6, 1.0), (9.6, 0.9), (12.0 - i as f64, 0.5)] {
            let mut ring = Vec::new();
            for n in 0..9 {
                let t = (n as f32) * (TAU / 9.0);
                let q = r * k * (0.84 + 0.2 * roll(seed, n + 20 * i as i32));
                ring.push(h.at(u + q * cos(t) as f64, w + q * 0.9 * sin(t) as f64, z + 1.2 * roll(seed, n + 50)));
            }
            rings.push(ring);
        }
        shell(b, &rings, true, true, pal.hex(*col));
    }
    mat(b, MAT_PLAIN);
}

// A spade, a fork and a rake that lean on a wall: it stands at u = 0 and they before it, along w. Above them hangs a tub of zinc.
pub fn tools(b: &mut Batch, pal: &Pal, h: &Here) {
    let (ash, iron) = (pal.hex(0x77664e), pal.hex(0x55524c));
    mat(b, MAT_WOOD);
    for (w, high) in [(-18.0, 38.0), (-9.0, 36.0), (1.0, 52.0)] {
        h.bar(b, &[[9.0 - 2.6, w, if w > 0.0 { 1.4 } else { 9.0 }], [1.0, w + 1.0, high]], 0.6, 5, ash);
    }
    h.bar(b, &[[1.0, -19.6, 38.2], [1.0, -14.6, 38.2]], 0.6, 4, ash);
    h.bar(b, &[[1.0, -10.6, 36.2], [1.0, -5.6, 36.2]], 0.6, 4, ash);
    mat(b, MAT_ENAMEL);
    // the blade of the spade, worn round
    h.board(b, [8.6, -18.0, 0.6], [6.6, -18.0, 10.4], [0.0, 3.0, 0.0], 0.3, iron);
    // the tines of the fork, and the rake's head
    h.bar(b, &[[6.8, -11.6, 8.4], [6.8, -6.4, 8.4]], 0.45, 4, iron);
    for w in [-11.6, -9.9, -8.1, -6.4] {
        h.bar(b, &[[6.8, w, 8.4], [8.6, w, 0.2]], 0.3, 4, iron);
    }
    h.bar(b, &[[6.6, -5.0, 1.8], [6.6, 7.0, 1.8]], 0.5, 4, iron);
    for i in 0..7 {
        let w = -4.8 + 1.94 * i as f64;
        h.bar(b, &[[6.6, w, 1.8], [8.8, w, 1.2]], 0.24, 3, iron);
    }
    let q = along(h, 0.0, 20.0, 40.0);
    let mut rings = Vec::new();
    for (r, at) in [(10.6, 0.3), (11.2, 0.7), (10.4, 1.4), (8.4, 6.4), (7.6, 6.8)] {
        rings.push(q.ring(0.0, 0.0, at, r, r, 12));
    }
    shell(b, &rings, true, true, pal.hex(0x7f827b));
    mat(b, MAT_PLAIN);
}

// A game of chess that was not finished, its middle at the origin of `h`: the board 14 wide, the pieces small turned things.
pub fn chess(b: &mut Batch, pal: &Pal, h: &Here, seed: i32) {
    let (dark, light) = (pal.hex(0x4b3a2c), pal.hex(0xa08c68));
    mat(b, MAT_WOOD);
    h.block(b, -7.4, 7.4, -7.4, 7.4, 0.0, 0.8, dark);
    face(b, [h.at(-6.4, -6.4, 0.86), h.at(6.4, -6.4, 0.86), h.at(6.4, 6.4, 0.86), h.at(-6.4, 6.4, 0.86)], h.at(0.0, 0.0, 0.0), light);
    for i in 0..8 {
        for j in 0..8 {
            if (i + j) % 2 == 0 {
                let (u, w) = (-6.4 + 1.6 * i as f64, -6.4 + 1.6 * j as f64);
                face(b, [h.at(u, w, 0.92), h.at(u + 1.6, w, 0.92), h.at(u + 1.6, w + 1.6, 0.92), h.at(u, w + 1.6, 0.92)], h.at(u, w, 0.0), dark);
            }
        }
    }
    for k in 0..15 {
        let mine = k % 2 == 0;
        let row = if mine { (roll(seed, k + 500) * 3.4) as i32 } else { 7 - (roll(seed, k + 500) * 3.4) as i32 };
        let (u, w) = (-5.6 + 1.6 * row as f64, -5.6 + 1.6 * ((k / 2 + if mine { 0 } else { 1 }) % 8) as f64);
        let high = if row == 0 || row == 7 { 2.7 } else { 1.7 };
        h.lathe(b, u, w, &[(0.6, 0.9), (0.32, 1.3), (0.26, 0.9 + high * 0.66), (0.46, 0.9 + high * 0.8), (0.12, 0.9 + high)], 5, if mine { pal.hex(0xab9a78) } else { pal.hex(0x3b2d25) });
    }
    // one that was taken, lying beside the board
    h.bar(b, &[[2.0, 9.0, 0.5], [3.8, 9.8, 0.5]], 0.45, 5, pal.hex(0xab9a78));
    mat(b, MAT_PLAIN);
}

// A jug, two cups and a plate, for a table whose top is at the origin's height.
pub fn tea(b: &mut Batch, pal: &Pal, h: &Here) {
    mat(b, MAT_ENAMEL);
    let (cream, blue) = (pal.hex(0xa9a490), pal.hex(0x5b6a76));
    h.lathe(b, -4.0, 1.0, &[(1.9, 0.0), (2.5, 1.4), (2.5, 3.4), (1.6, 5.4), (1.8, 6.6), (1.4, 6.6), (1.3, 5.6)], 9, blue);
    h.bar(b, &[[-6.2, 1.0, 5.6], [-7.8, 1.0, 4.8], [-7.6, 1.0, 2.4], [-6.3, 1.0, 1.8]], 0.32, 4, blue);
    for (u, w) in [(3.0, -5.0), (5.0, 5.4)] {
        h.lathe(b, u, w, &[(1.1, 0.0), (1.5, 2.2), (1.2, 2.2), (1.0, 0.6)], 8, cream);
        h.bar(b, &[[u + 1.4, w, 1.8], [u + 2.3, w, 1.5], [u + 1.3, w, 0.6]], 0.2, 4, cream);
    }
    h.lathe(b, 1.6, 11.0, &[(1.8, 0.0), (3.3, 0.5), (3.2, 0.7), (1.9, 0.3)], 10, cream.scaled(0.95));
    mat(b, MAT_PLAIN);
}

// A newspaper left open on a seat, its corner lifting, and an empty bottle beside it. The seat's height is the origin's.
pub fn paper(b: &mut Batch, pal: &Pal, h: &Here, bottle: bool) {
    let sheet_col = pal.hex(0x9d9782);
    let ink = pal.hex(0x57534a);
    mat(b, MAT_PLAIN);
    sheet(b, [h.at(-6.4, -4.4, 0.25), h.at(0.0, -4.6, 0.7), h.at(0.0, 4.4, 0.7), h.at(-6.4, 4.6, 0.25)], sheet_col);
    sheet(b, [h.at(0.0, -4.6, 0.7), h.at(6.2, -4.2, 0.3), h.at(7.0, 4.0, 1.7), h.at(0.0, 4.4, 0.7)], sheet_col.scaled(1.05));
    for (u0, u1) in [(-5.8, -3.4), (-3.0, -0.6), (0.8, 3.2), (3.6, 5.8)] {
        for i in 0..3 {
            let w = -2.0 + 2.2 * i as f64;
            face(b, [h.at(u0, w, 0.95), h.at(u1, w, 0.95), h.at(u1, w + 1.3, 1.05), h.at(u0, w + 1.3, 1.05)], h.at(u0, w, 0.0), ink.scaled(1.4));
        }
        face(b, [h.at(u0, -3.7, 0.95), h.at(u1, -3.7, 0.95), h.at(u1, -2.8, 0.95), h.at(u0, -2.8, 0.95)], h.at(u0, 0.0, 0.0), ink);
    }
    if bottle {
        mat(b, crate::mats::MAT_GLASS);
        h.lathe(b, 13.0, 1.0, &[(1.3, 0.0), (1.4, 5.0), (0.6, 6.8), (0.5, 8.6), (0.65, 8.9)], 8, pal.hex(0x4a5a42));
    }
    mat(b, MAT_PLAIN);
}

// Bricks set on edge along the front of a flower bed and round its ends, whitewashed once: along u, `half` to each side, at w. `ground`
// tells how high it is there.
pub fn edging(b: &mut Batch, pal: &Pal, h: &Here, half: f64, w: f64, seed: i32, ground: &dyn Fn(f64, f64) -> f64) {
    mat(b, MAT_CONCRETE);
    let n = (half * 2.0 / 7.4) as i32;
    for i in 0..n {
        if roll(seed, i + 600) < 0.08 {
            continue;
        }
        let u = -half + (i as f64 + 0.5) * half * 2.0 / n as f64;
        let q = h.moved(u, w, ground(u, w), 0.24 * (roll(seed, i + 700) - 0.5)).tipped(0.34);
        let chalk = pal.hex(0x9a958a).mix(pal.hex(0x7a5646), (roll(seed, i + 800) * 0.75) as f32);
        q.stump(b, -3.0, 3.0, -1.4, 1.4, -3.0, 4.6, chalk);
    }
    mat(b, MAT_PLAIN);
}

// What stands with this prop, if anything does: `x`, `y` its place in the chunk, `seed` its own numbers.
pub fn beside(b: &mut Batch, pal: &Pal, hn: &[f32; 121], x: f64, y: f64, p: &Prop, seed: i32) {
    let ground = |u: f64, w: f64| surf(hn, x + p.ux * u - p.uy * w, y + p.uy * u + p.ux * w);
    let stand = |u: f64, w: f64, up: f64| Here::new(x, y, 0.0, p.ux, p.uy).moved(u, w, ground(u, w) + up, 0.0);
    let (hu, hv) = (p.len * 0.5, p.wid * 0.5);
    let dice = roll(seed, 0);
    if p.kind == PROP_POLE {
        if dice < 0.16 {
            horns(b, pal, &stand(0.0, 0.0, 0.0).moved(0.0, 0.0, 0.0, 6.28 * roll(seed, 1)), 178.0);
        }
        if dice > 0.6 {
            warning(b, pal, &stand(0.0, 0.0, 0.0).moved(0.0, 0.0, 0.0, 3.1415927), 3.3, 66.0);
        }
    } else if p.kind == PROP_LAMP {
        // (along the street: on the default island, which has no poles, the only ones)
        if dice < 0.08 {
            horns(b, pal, &stand(0.0, 0.0, 0.0).moved(0.0, 0.0, 0.0, 1.5707963), 112.0);
        }
    } else if p.kind == PROP_CROP {
        // (not among the maize, where nobody would see it)
        if p.tint % 3 != 2 && dice < 0.07 {
            let u = hu * 1.4 * (roll(seed, 2) - 0.5);
            scarecrow(b, pal, &stand(u, 0.0, 0.0).moved(0.0, 0.0, 0.0, 6.28 * roll(seed, 3)), seed);
        }
    } else if p.kind == PROP_VEG {
        if dice < 0.5 {
            bean_poles(b, pal, &stand(hu - 16.0, 0.0, 0.0), hv - 12.0, seed);
        } else if dice < 0.68 {
            scarecrow(b, pal, &stand(0.0, 0.0, 0.0).moved(0.0, 0.0, 0.0, 6.28 * roll(seed, 3)), seed);
        }
        if roll(seed, 4) < 0.5 {
            watering_can(b, pal, &stand(-hu * 0.5, hv + 6.0, 0.0).moved(0.0, 0.0, 0.0, 6.28 * roll(seed, 5)));
        }
    } else if p.kind == PROP_FLOWERS {
        if dice < 0.65 {
            // (its front is where w is less: the other side is the house's)
            let h = Here::new(x, y, 0.0, -p.ux, -p.uy);
            edging(b, pal, &h, hu, hv + 1.6, seed, &|u: f64, w: f64| ground(-u, -w));
        }
        if roll(seed, 4) < 0.2 {
            watering_can(b, pal, &stand(hu * 0.6, -hv - 9.0, 0.0).moved(0.0, 0.0, 0.0, 6.28 * roll(seed, 5)));
        }
    } else if p.kind == PROP_WASHING {
        if dice < 0.7 {
            let u = hu * 0.9 * (roll(seed, 6) - 0.5);
            basket(b, pal, &stand(u, 0.0, 0.0).moved(0.0, 0.0, 0.0, 6.28 * roll(seed, 5)), seed);
        }
    } else if p.kind == PROP_SHED {
        if dice < 0.7 {
            // against its end; on ground that falls away there they would hang in the air
            let g = surf(hn, x, y);
            if (ground(hu + 4.0, 0.0) - g).abs() < 5.0 {
                tools(b, pal, &stand(hu, 0.0, 0.0));
            }
        }
    } else if p.kind == PROP_TABLE {
        let top = Here::new(x, y, surf(hn, x, y) + 23.3, p.ux, p.uy);
        if dice < 0.3 {
            chess(b, pal, &top.moved(0.0, -5.0, 0.0, 0.1), seed);
        } else if dice < 0.65 {
            tea(b, pal, &top.moved(0.0, -3.0, 0.0, 0.3 * roll(seed, 7)));
        }
    } else if p.kind == PROP_BENCH {
        if dice < 0.3 {
            // (as townprops.rs turns the bench)
            let g = surf(hn, x, y) + 17.7;
            let h = if p.len <= 20.5 { Here::new(x, y, g, -p.uy, p.ux) } else { Here::new(x, y, g, -p.ux, -p.uy) };
            paper(b, pal, &h.moved(-12.0, -1.6, 0.0, 0.2), roll(seed, 8) < 0.5);
        }
    } else if p.kind == PROP_PUMP {
        if dice < 0.6 {
            pail(b, pal, &stand(0.0, -15.5, 2.9), pal.hex([0x5b6a76, 0x9a9686, 0x6d7a68][((roll(seed, 9) * 3.0) as usize).min(2)]));
        }
    }
}
