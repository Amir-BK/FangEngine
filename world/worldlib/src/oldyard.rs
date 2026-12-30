// oldyard - the things of the streets and gardens as they were in a small eastern town of the seventies (docs/design/props.md): benches of
// slats on cast iron, lamps on tapered masts, wooden poles tied to a stub of concrete, dustbins of galvanised sheet, fences of laths and
// boards, washing on the line. Only shapes: where they stand and what stops one is townprops.rs' and parks.rs' business, and none of these
// reaches farther than its obstacle but by a hand's breadth.

use fang::batch::{Batch, GRAIN_NONE, MAT_PLAIN};
use fang::color::Color;
use worldgen::hash::hash2;

use crate::gfx::Pal;
use crate::mats::{MAT_CLOTH, MAT_CONCRETE, MAT_ENAMEL, MAT_LAMP, MAT_LIT, MAT_WOOD};
use crate::solids::{sheet, shell, tube, Here};

fn roll(seed: i32, i: i32, salt: i32) -> f64 {
    hash2(seed.wrapping_add(i.wrapping_mul(7919)), i.wrapping_sub(seed.wrapping_mul(31)), salt)
}

fn shade(col: Color, seed: i32, i: i32) -> Color {
    col.scaled((0.88 + 0.22 * roll(seed, i, 380)) as f32)
}

pub const WOODS: [u32; 4] = [0x6f5d49, 0x586350, 0x5f6663, 0x75503f]; // bare and grey, and paint that was green, blue and oxide red

// A bench, u along it and w from its front to its back, `half` as long: slats with gaps on two cast sides with arms. The seat is 18 high
// as ever. Some have lost a slat.
pub fn bench(b: &mut Batch, pal: &Pal, h: &Here, half: f64, paint: u8, seed: i32) {
    let iron = pal.hex(0x33393a);
    b.mat = MAT_ENAMEL;
    for u in [5.0 - half, half - 5.0] {
        h.bar(b, &[[u, 11.0, -2.0], [u, 7.0, 7.0], [u, 7.2, 15.0], [u, 10.8, 35.0]], 1.4, 4, iron);
        h.bar(b, &[[u, -10.0, -2.0], [u, -7.0, 6.0], [u, -8.8, 14.4]], 1.4, 4, iron);
        h.bar(b, &[[u, -9.2, 14.4], [u, 7.4, 14.4]], 1.2, 4, iron);
        h.bar(b, &[[u, -8.6, 14.4], [u, -10.4, 20.0], [u, -8.0, 24.2], [u, 9.0, 24.6]], 1.0, 4, iron);
    }
    b.mat = MAT_WOOD;
    b.grain = h.grain();
    let wood = pal.hex(WOODS[(paint & 3) as usize]);
    let lost = (roll(seed, 1, 381) * 26.0) as i32; // which slat is gone or broken (from 7 on: none)
    for i in 0..4 {
        let w = -7.6 + 4.3 * i as f64;
        let col = shade(wood, seed, i);
        if i == lost {
            // broken off: its end hangs to the ground
            h.board(b, [-half, w, 16.7], [half * 0.1, w, 16.7], [0.0, 1.8, 0.0], 0.9, col);
            h.board(b, [half * 0.2, w - 1.0, 14.0], [half * 0.86, w - 4.0, 1.2], [0.0, 1.8, 0.0], 0.9, col.scaled(0.9));
        } else {
            h.board(b, [-half, w, 16.7], [half, w, 16.7], [0.0, 1.8, 0.0], 0.9, col);
        }
    }
    for i in 0..3 {
        let up = 21.5 + 5.4 * i as f64;
        let w = 5.0 + (up - 15.0) * 0.18;
        if i + 4 != lost {
            h.board(b, [-half, w, up], [half, w, up], [0.0, 0.4, 2.1], 0.9, shade(wood, seed, i + 4));
        }
    }
    b.grain = GRAIN_NONE;
    b.mat = MAT_PLAIN;
}

// A lamp of a street or a quay: a tapered mast with a little door in its foot, a bent arm over +u, and a lantern of pressed sheet with a
// bowl of glass under it. The glass hangs `out` from the mast, 148 to 153 high for a mast of 164.
pub fn lamp(b: &mut Batch, pal: &Pal, h: &Here, high: f64, out: f64, glow: bool) {
    let paint = pal.hex(0x5d6660);
    let k = high - 164.0;
    b.mat = MAT_ENAMEL;
    h.lathe(b, 0.0, 0.0, &[(5.2, -4.0), (5.0, 2.0), (4.4, 24.0), (3.1, 27.0), (2.0, 146.0 + k)], 6, paint);
    h.block(b, 3.6, 4.55, -1.75, 1.75, 6.0, 17.0, pal.hex(0x4c4740));
    let at = |u: f64, z: f64| h.at(u, 0.0, z + k);
    let (end, bow) = (out - 9.0, out * 0.26);
    tube(b, &[at(0.0, 143.0), at(1.0, 151.0), at(bow, 157.5), at(bow * 2.0, 159.6), at(end, 159.0)], &[1.9, 1.8, 1.6, 1.5, 1.4], 5, paint);
    // the lantern: rings across u, flat below
    let mut rings = Vec::new();
    for (u, wide, up, low) in [(end - 2.0, 1.8, 160.6, 157.4), (end + 3.0, 4.6, 161.6, 155.4), (end + 12.0, 5.4, 160.6, 154.8), (end + 19.0, 3.0, 157.4, 154.8)] {
        rings.push(vec![h.at(u, -wide, low + k), h.at(u, wide, low + k), h.at(u, wide * 0.92, low + (up - low) * 0.55 + k), h.at(u, wide * 0.4, up + k), h.at(u, -wide * 0.4, up + k), h.at(u, -wide * 0.92, low + (up - low) * 0.55 + k)]);
    }
    shell(b, &rings, true, true, pal.hex(0x6b716c));
    b.mat = if glow { MAT_LAMP | MAT_LIT } else { MAT_PLAIN };
    let glass = pal.hex(if glow { 0xe6dcc0 } else { 0x9b9d92 });
    let mid = end + 9.6;
    shell(b, &vec![h.ring(mid, 0.0, 155.2 + k, 6.6, 4.2, 6), h.ring(mid, 0.0, 152.4 + k, 5.4, 3.4, 6), h.ring(mid, 0.0, 150.9 + k, 2.4, 1.5, 6)], false, true, glass);
    b.mat = MAT_PLAIN;
}

// A pole of the power line: a trunk tied with wire to a stub of concrete that stands in the ground, so that it does not rot; a braced arm
// along w with a glass insulator at each end, where the wires hang (214 high, 20 out).
pub fn pole(b: &mut Batch, pal: &Pal, h: &Here, seed: i32) {
    let wood = pal.hex(0x5f5245);
    let iron = pal.hex(0x4a4440);
    b.mat = MAT_WOOD;
    h.lathe(b, 0.0, 0.0, &[(3.9, 3.0), (3.6, 90.0), (2.7, 224.0), (0.8, 227.0)], 6, wood);
    h.block(b, -2.9, -0.7, -25.0, 25.0, 207.0, 212.0, shade(wood, seed, 1));
    b.mat = MAT_CONCRETE;
    let foot = [vec![h.at(3.0, -3.0, -5.0), h.at(9.0, -3.0, -5.0), h.at(9.0, 3.0, -5.0), h.at(3.0, 3.0, -5.0)], vec![h.at(3.2, -2.4, 58.0), h.at(7.6, -2.4, 56.0), h.at(7.6, 2.4, 56.0), h.at(3.2, 2.4, 58.0)]];
    shell(b, &vec![foot[0].clone(), foot[1].clone()], false, true, pal.hex(0x8a867b));
    b.mat = MAT_ENAMEL;
    for z in [16.0, 46.0] {
        h.block(b, -4.4, 9.2, -4.2, 4.2, z, z + 2.0, iron);
    }
    for s in [-1.0, 1.0] {
        h.bar(b, &[[-1.8, 0.0, 190.0], [-1.8, s * 15.0, 207.4]], 0.8, 4, iron);
        h.lathe(b, -1.8, s * 20.0, &[(0.7, 211.0), (0.8, 213.6), (2.7, 214.0), (2.4, 216.4), (1.5, 217.0), (1.5, 219.6)], 6, pal.hex(0x6f8c80));
    }
    b.mat = MAT_PLAIN;
}

// A letter box of folded sheet on a tube, with a hood over the slot, a lock and in some a paper that nobody took out. It faces +u.
pub fn letterbox(b: &mut Batch, pal: &Pal, h: &Here, tint: u8, seed: i32) {
    let paint = shade(pal.hex([0x4d6273, 0x6f4438, 0x5c6652, 0x4d6273][(tint & 3) as usize]), seed, 1);
    b.mat = MAT_ENAMEL;
    h.bar(b, &[[-1.0, 0.0, -3.0], [-1.0, 0.0, 26.0]], 1.2, 5, pal.hex(0x6c6a62));
    let side = |w: f64, m: f64| vec![h.at(-3.4 - m, w, 22.0 - m), h.at(2.6 + m, w, 22.0 - m), h.at(2.6 + m, w, 33.0), h.at(-3.4 - m, w, 38.0 + m)];
    shell(b, &vec![side(-6.5, 0.0), side(6.5, 0.0)], true, true, paint);
    // the hood stands out over the slot
    h.board(b, [-0.2, -7.2, 36.0], [-0.2, 7.2, 36.0], [4.2, 0.0, -3.4], 0.35, paint.scaled(0.86));
    b.mat = MAT_PLAIN;
    let dark = pal.hex(0x2a2826);
    crate::solids::face(b, [h.at(2.75, -4.6, 29.6), h.at(2.75, 4.6, 29.6), h.at(2.75, 4.6, 31.0), h.at(2.75, -4.6, 31.0)], h.at(0.0, 0.0, 30.0), dark);
    h.block(b, 2.5, 3.1, -0.9, 0.9, 25.0, 26.8, pal.hex(0x8d8a7c));
    if roll(seed, 2, 382) < 0.4 {
        h.bar(b, &[[1.0, -1.0, 30.2], [7.0, -2.0, 31.4]], 1.0, 5, pal.hex(0xa9a28d));
    }
}

// A dustbin of galvanised sheet with two pressed rings, handles and a lid that lies on it, a little askew, or against it.
pub fn dustbin(b: &mut Batch, pal: &Pal, h: &Here, tint: u8, seed: i32) {
    let tin = shade(pal.hex([0x7e8482, 0x5a6656, 0x716a60, 0x7e8482][(tint & 3) as usize]), seed, 1);
    b.mat = MAT_ENAMEL;
    h.lathe(b, 0.0, 0.0, &[(8.0, -1.0), (8.6, 10.0), (9.4, 11.0), (8.8, 12.0), (9.2, 22.0), (10.0, 23.0), (9.4, 24.0), (9.6, 30.0), (8.9, 30.2), (8.7, 25.0)], 8, tin);
    for s in [-1.0, 1.0] {
        h.bar(b, &[[s * 9.2, -2.6, 26.6], [s * 12.0, -2.2, 26.0], [s * 12.0, 2.2, 26.0], [s * 9.2, 2.6, 26.6]], 0.55, 4, tin.scaled(0.7));
    }
    let off = roll(seed, 3, 383) < 0.25;
    let lid = if off { h.moved(0.0, 14.5, 9.6, 1.5708).tipped(0.93) } else { h.moved(1.4 * (roll(seed, 4, 383) - 0.5), 1.2 * (roll(seed, 5, 383) - 0.5), 29.6, 3.0 * roll(seed, 6, 383)).tipped(0.05 * roll(seed, 7, 383)) };
    let cover = pal.hex(0x747a77).scaled((0.9 + 0.15 * roll(seed, 8, 383)) as f32);
    let rings = vec![lid.ring(0.0, 0.0, 0.0, 10.8, 10.8, 8), lid.ring(0.0, 0.0, 1.8, 10.8, 10.8, 8), lid.ring(0.0, 0.0, 2.4, 8.6, 8.6, 8), lid.ring(0.0, 0.0, 4.6, 3.0, 3.0, 8)];
    shell(b, &rings, true, true, cover);
    lid.bar(b, &[[-3.0, 0.0, 4.0], [-2.4, 0.0, 6.6], [2.4, 0.0, 6.6], [3.0, 0.0, 4.0]], 0.5, 4, cover.scaled(0.7));
    if off {
        // what was thrown in last
        b.mat = MAT_PLAIN;
        for i in 0..3 {
            let (u, w) = (7.0 * (roll(seed, 10 + i, 384) - 0.5), 7.0 * (roll(seed, 20 + i, 384) - 0.5));
            let q = h.moved(u, w, 25.0, 6.0 * roll(seed, 30 + i, 384)).tipped(0.4 * (roll(seed, 40 + i, 384) - 0.5));
            q.block(b, -3.0, 3.0, -2.0, 2.0, 0.0, 4.4 + i as f64, pal.hex([0x8b7f66, 0x76695a, 0x9a978a][i as usize]));
        }
    }
    b.mat = MAT_PLAIN;
}

// A hydrant as fire brigades there had them: a slim iron column on a flange, a domed cap with a square key and an outlet to either side.
pub fn hydrant(b: &mut Batch, pal: &Pal, h: &Here, seed: i32) {
    let red = shade(pal.hex(0x6b3a31), seed, 1);
    let cap = pal.hex(0x85857d);
    b.mat = MAT_ENAMEL;
    h.lathe(b, 0.0, 0.0, &[(6.2, -2.0), (6.2, 1.2), (3.6, 1.6), (3.3, 17.0), (4.6, 18.0), (4.6, 22.0), (3.4, 24.6), (1.4, 25.6)], 8, red);
    h.block(b, -0.9, 0.9, -0.9, 0.9, 25.0, 27.6, cap);
    for s in [-1.0, 1.0] {
        tube(b, &[h.at(0.0, s * 3.0, 19.8), h.at(0.0, s * 6.2, 19.8)], &[2.0, 2.0], 6, red);
        tube(b, &[h.at(0.0, s * 6.0, 19.8), h.at(0.0, s * 8.2, 19.8)], &[2.6, 2.4], 6, cap);
    }
    // four bolts on the flange
    for k in 0..4 {
        let (u, w) = if k < 2 { (4.9 * (2 * k - 1) as f64, 0.0) } else { (0.0, 4.9 * (2 * k - 5) as f64) };
        h.block(b, u - 0.7, u + 0.7, w - 0.7, w + 0.7, 1.0, 2.2, cap.scaled(0.7));
    }
    b.mat = MAT_PLAIN;
}

// What a run of fence is made of.
pub const LATHS: u8 = 0;
pub const RAILS: u8 = 1;
pub const BOARDS: u8 = 2;

// A run of fence along u from -half to half; the ground lies at 0 at its start and at `rise` at its end. `last`: a post at the end as well.
// `thin` brings the faces of one fence off those of another that stands in the same line.
pub fn fence(b: &mut Batch, pal: &Pal, h: &Here, half: f64, rise: f64, what: u8, tint: u8, last: bool, thin: f64, seed: i32) {
    let k = (tint & 3) as usize;
    let old = pal.hex([0x6a5e50, 0x5e5243, 0x776b5c, 0x6a5e50][k]);
    let paint = if what == LATHS { pal.hex([0x6c7a68, 0x6f8089, 0x8a8674, 0x7d6a50][k]) } else { old };
    let ground = |a: f64| rise * (a + half) / (2.0 * half);
    let high = if what == LATHS { 33.0 } else if what == RAILS { 30.0 } else { 44.0 };
    b.mat = MAT_WOOD;
    // (posts all of one shade: two runs may share one)
    for e in 0..2 {
        if e == 1 && !last {
            continue;
        }
        let a = if e == 0 { 3.5 - half } else { half - 3.5 }; // (its side farther in than the first board leans)
        let g = ground(a);
        if what == RAILS {
            // a round post, cut at a slant
            h.lathe(b, a, 0.0, &[(3.0 - thin, g - 3.0), (2.8 - thin, g + high + 1.6)], 6, old);
        } else {
            h.stump(b, a - 2.2 + thin, a + 2.2 - thin, thin - 2.0, 2.0 - thin, g - 3.0, g + high + 1.0 - thin, old);
        }
    }
    b.grain = h.grain();
    if what == RAILS {
        // two split poles, thicker at one end; now and then one has come down
        for r in 0..2 {
            let z = if r == 0 { 12.0 } else { 24.5 };
            let down = roll(seed, r, 385) < 0.025;
            let (z0, z1) = (z + ground(-half), if down { 1.6 } else { z + 1.6 * (roll(seed, r, 386) - 0.5) } + ground(half));
            tube(b, &[h.at(-half, 0.6, z0), h.at(half, if down { 5.0 + 4.6 * r as f64 } else { -0.4 }, z1)], &[1.9, 1.5], 5, shade(old, seed, r));
        }
        b.grain = GRAIN_NONE;
        b.mat = MAT_PLAIN;
        return;
    }
    // the two rails on the garden's side, and on the street's the laths or boards, each a little different
    let (z0, z1) = if what == LATHS { (9.0, 24.0) } else { (9.0, 34.0) };
    for z in [z0, z1] {
        h.board(b, [-half, 0.7, z + ground(-half)], [half, 0.7, z + ground(half)], [0.0, 0.0, 1.5], 0.7, old.scaled(0.9));
    }
    b.grain = GRAIN_NONE;
    let (step, wide) = if what == LATHS { (8.6, 2.3) } else { (10.4, 4.95) };
    let n = ((2.0 * half / step) as i32).max(1);
    let step = 2.0 * half / n as f64;
    let wide = if what == LATHS { wide } else { step * 0.459 }; // (so far apart that two that lean to each other do not meet)
    for i in 0..n {
        if roll(seed, i, 387) < if what == LATHS { 0.05 } else { 0.03 } {
            continue; // (gone)
        }
        let a = -half + (i as f64 + 0.5) * step;
        let g = ground(a);
        let top = high - 2.0 * roll(seed, i, 388) - if what == LATHS { 0.0 } else { 0.6 };
        // (one that hangs by a nail)
        let ends = i == 0 || i == n - 1;
        let hangs = !ends && roll(seed, i, 389) < 0.05;
        let lean = if ends { 0.0 } else if hangs { 3.4 } else { 0.8 * (roll(seed, i, 390) - 0.5) };
        // (that one before the next board, not in it)
        let off = if hangs { 1.0 } else if i == 0 { -0.05 } else { 0.0 }; // (and the first a hair off the last of the run before, should they meet)
        let (f0, f1) = (-0.2 - thin - off, thin * 0.4 - 1.5 - off);
        let low = 1.6 + 1.6 * roll(seed, i, 391);
        // (the first and the last end short of the corner, where the next fence has its faces)
        let (l, r) = ((a - wide).max(1.0 - half), (a + wide).min(half - 1.0));
        let ring = |w: f64| vec![h.at(l, w, g + low), h.at(r, w, g + low), h.at(r + lean, w, g + top - if what == LATHS { 3.4 } else { 0.8 * roll(seed, i, 392) }), h.at(a + lean, w, g + top), h.at(l + lean, w, g + top - if what == LATHS { 3.4 } else { 0.4 })];
        shell(b, &vec![ring(f0), ring(f1)], true, true, shade(paint, seed, i));
    }
    b.mat = MAT_PLAIN;
}

// A table of boards on crossed legs with a bench on either side, along w; u across. In some gardens an oilcloth is still on it.
pub fn table(b: &mut Batch, pal: &Pal, h: &Here, tint: u8, seed: i32) {
    let wood = pal.hex([0x6f6150, 0x5c6656, 0x7a5a45, 0x6f6150][(tint & 3) as usize]);
    b.mat = MAT_WOOD;
    let along = h.moved(0.0, 0.0, 0.0, 1.5707963);
    // (`along` has its u along the boards)
    for w in [-17.0, 17.0] {
        for s in [-1.0, 1.0] {
            h.board(b, [s * 12.0, w + s * 0.8, -1.0], [-s * 9.0, w + s * 0.8, 21.4], [1.4, 0.0, 0.7], 0.75, wood.scaled(0.86));
        }
        h.board(b, [-26.0, w, 9.6], [26.0, w, 9.6], [0.0, 0.0, 1.5], 0.7, wood.scaled(0.82));
    }
    b.grain = along.grain();
    for i in 0..4 {
        let w = -10.8 + 7.2 * i as f64;
        along.board(b, [-24.0, w, 22.4], [24.0, w, 22.4], [0.0, 3.35, 0.0], 0.9, shade(wood, seed, i));
    }
    for s in [-1.0, 1.0] {
        for i in 0..2 {
            let w = s * (22.0 + 5.4 * i as f64);
            along.board(b, [-23.0, w, 12.2], [23.0, w, 12.2], [0.0, 2.4, 0.0], 0.9, shade(wood, seed, 5 + i));
        }
    }
    b.grain = GRAIN_NONE;
    b.mat = MAT_PLAIN;
    b.mat = MAT_PLAIN;
}

// A line between two posts of pipe with a cross piece each, and the washing that nobody took in: sheets, shirts and trousers that have
// faded and sag between their pegs. Along u; `rise`: how much higher the ground is at the end.
pub fn washing(b: &mut Batch, pal: &Pal, h: &Here, half: f64, rise: f64, seed: i32) {
    let pipe = pal.hex(0x6e7069);
    b.mat = MAT_ENAMEL;
    for e in 0..2 {
        let (a, g) = if e == 0 { (-half, 0.0) } else { (half, rise) };
        h.bar(b, &[[a, 0.0, g - 4.0], [a, 0.0, g + 61.0]], 1.5, 6, pipe);
        h.bar(b, &[[a, -13.0, g + 60.6], [a, 13.0, g + 60.6]], 1.0, 5, pipe);
    }
    // how high the line w hangs at a
    let line = |a: f64| 60.6 + rise * (a + half) / (2.0 * half) - 5.0 * (1.0 - (a / half) * (a / half));
    b.mat = MAT_PLAIN;
    for w in [-9.0, 9.0] {
        for i in 0..4 {
            let (p, q) = (half * (i as f64 * 0.5 - 1.0), half * (i as f64 * 0.5 - 0.5));
            sheet(b, [h.at(p, w, line(p) - 0.2), h.at(q, w, line(q) - 0.2), h.at(q, w, line(q) + 0.3), h.at(p, w, line(p) + 0.3)], pal.hex(0x8d8a80));
        }
    }
    b.mat = MAT_CLOTH;
    let faded = [0x9f9a8b, 0x66727c, 0x7d5148, 0x8e8260, 0x6a7462, 0x4b505a];
    for s in 0..2 {
        let w = if s == 0 { -9.0 } else { 9.0 };
        let mut a = 14.0 - half + 26.0 * roll(seed, s, 394);
        let mut i = s * 16;
        while a < half - 30.0 {
            let what = (roll(seed, i, 395) * 4.0) as i32;
            let col = shade(pal.hex(faded[((roll(seed, i, 396) * 6.0) as usize).min(5)]), seed, i);
            let blow = 1.6 + 2.6 * roll(seed, i, 397);
            // a cloth between two pegs: its lower edge swings out, its upper one sags
            let mut cloth = |a0: f64, a1: f64, top: f64, drop: f64, parts: i32| {
                for k in 0..parts {
                    let at = |j: i32, low: bool| {
                        let t = j as f64 / parts as f64;
                        let x = a0 + (a1 - a0) * t;
                        let fold = blow * (((j * 5 + i) % 3) as f64 - 1.0) * 0.55;
                        let sag = 1.8 * 4.0 * t * (1.0 - t);
                        if low { h.at(x, w + blow + fold, line(x) - top - drop + 0.8 * fold) } else { h.at(x, w + fold * 0.25, line(x) - top - sag * (1.0 - top * 0.1).max(0.0)) }
                    };
                    sheet(b, [at(k, false), at(k + 1, false), at(k + 1, true), at(k, true)], if (k + i) % 2 == 0 { col } else { col.scaled(0.9) });
                }
            };
            if what == 0 {
                cloth(a, a + 32.0, 0.0, 34.0, 5);
                a += 38.0;
            } else if what == 1 {
                // a shirt by its hem, the arms hanging
                cloth(a, a + 14.0, 0.0, 20.0, 3);
                cloth(a - 3.4, a + 0.2, 15.0, 13.0, 1);
                cloth(a + 13.8, a + 17.4, 15.0, 13.0, 1);
                a += 25.0;
            } else if what == 2 {
                // trousers by the waist
                cloth(a, a + 12.0, 0.0, 9.0, 2);
                cloth(a, a + 5.4, 8.6, 21.0, 1);
                cloth(a + 6.6, a + 12.0, 8.6, 21.0, 1);
                a += 20.0;
            } else {
                cloth(a, a + 11.0, 0.0, 15.0, 2);
                a += 17.0;
            }
            i += 1;
            a += 16.0 * roll(seed, i, 398);
        }
    }
    b.mat = MAT_PLAIN;
}
