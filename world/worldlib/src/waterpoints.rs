// Village water points. The local front faces the road, with the handle to the right.
use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_ENAMEL, MAT_ROCK, MAT_WOOD};
use crate::solids::{face, loft, shell, tube, Here};
use fang::color::Color;
use fang::math::{cos, sin};
use crate::gfx::Pal;
use crate::shapes::{link, prism};
use crate::town::Frame;

pub fn pump(b: &mut Batch, pal: &Pal, fr: &Frame, z: f64, lever: bool) {
    let p = |a, f, h| fr.at(a, f, z + h);
    let paint = pal.hex(if lever { 0x29668a } else { 0x356450 });
    let rust = pal.hex(0x914e32);
    let iron = pal.hex(0x413c35);
    b.mat = MAT_CONCRETE;
    fr.cuboid(b, -17.0, 17.0, -13.0, 25.0, z - 6.0, z + 2.0, pal.hex(0x918e81));
    b.mat = MAT_ENAMEL;
    fr.cuboid(b, -9.0, 9.0, 9.0, 22.0, z + 2.0, z + 2.4, iron);
    for i in -3..4 {
        let a = i as f64 * 2.5;
        fr.cuboid(b, a - 0.6, a + 0.6, 9.0, 22.0, z + 2.4, z + 2.9, pal.hex(0x716960));
    }
    for (h, r, top, c) in [(2.0, 9.0, 4.0, rust), (4.0, 6.5, 9.0, paint), (9.0, 4.8, 26.0, paint),
        (26.0, 6.7, 27.5, iron), (27.5, 6.2, 39.0, paint), (39.0, 7.1, 41.0, rust)] {
        prism(b, fr.x, fr.y, z + h, r, top - h, 10, true, c);
    }
    link(b, p(0.0, 4.0, 32.0), p(0.0, 15.0, 31.0), 3.2, 2.4, paint);
    link(b, p(0.0, 14.0, 32.0), p(0.0, 16.0, 26.0), 2.6, 2.2, rust);
    link(b, p(0.0, 16.0, 26.0), p(0.0, 16.0, 25.6), 1.7, 1.7, iron);
    if lever {
        prism(b, fr.x, fr.y, z + 41.0, 2.1, 7.0, 8, true, iron);
        link(b, p(4.0, 0.0, 38.0), p(10.0, 0.0, 46.0), 2.0, 2.0, paint);
        link(b, p(-2.0, 0.0, 48.0), p(14.0, 0.0, 46.0), 1.7, 2.0, paint);
        link(b, p(13.0, 0.0, 46.0), p(21.0, 0.0, 29.0), 2.0, 1.2, paint);
        link(b, p(21.0, 0.0, 30.0), p(26.0, 0.0, 23.0), 1.7, 1.8, iron);
        link(b, p(10.0, -2.5, 46.0), p(10.0, 2.5, 46.0), 1.5, 1.5, rust);
    } else {
        prism(b, fr.x, fr.y, z + 41.0, 4.5, 3.0, 10, true, paint);
        prism(b, fr.x, fr.y, z + 44.0, 1.6, 5.0, 6, true, iron);
        let rim = |i: i32| {
            let t = (i % 12) as f32 * 0.5235988;
            p(8.0 * cos(t) as f64, 8.0 * sin(t) as f64, 48.0)
        };
        for i in 0..12 {
            link(b, rim(i), rim(i+1), 1.1, 1.1, pal.hex(0xad3926));
            if i % 4 == 0 {
                link(b, rim(i), p(0.0, 0.0, 48.0), 0.9, 0.9, rust);
            }
        }
    }
    b.mat = MAT_PLAIN;
}

// A dug well. `roof`: the old kind, a crib of notched logs under a little roof of boards; else a ring of concrete with a windlass between two
// pipes under a hood of tin. Both have what makes a well one: a mouth with a lid, half of it open, over it the drum with its chain, a crank to turn it, and the
// bucket that hangs from it.
pub fn well(b: &mut Batch, pal: &Pal, fr: &Frame, z: f64, roof: bool) {
    let o = fr.at(0.0, 0.0, z);
    let h = Here { origin: o, u: fr.at(1.0, 0.0, z) - o, w: fr.at(0.0, 1.0, z) - o, up: fr.at(0.0, 0.0, z + 1.0) - o };
    let wood = pal.hex(0x7a6247);
    let iron = pal.hex(0x57504a);
    let black = pal.hex(0x14140f);
    let stone = pal.hex(0x85816f);
    if roof {
        // flat stones round it, that the mud stays off
        b.mat = MAT_ROCK;
        for k in 0..11 {
            let t = k as f32 * 0.5711987;
            let (c, s) = (cos(t) as f64, sin(t) as f64);
            let r = 29.0 + (k % 3) as f64 * 1.5;
            let q = h.moved(r * c, r * s, 0.0, t as f64);
            q.lathe(b, 0.0, 0.0, &[(7.9, -4.0), (7.6 - (k % 2) as f64, 1.4 + 0.3 * (k % 3) as f64), (6.4, 2.0 + 0.3 * (k % 3) as f64)], 7, stone.scaled(0.88 + 0.06 * (k % 4) as f32));
        }
        // the crib: six rounds of logs, their ends crossing at the corners
        b.mat = MAT_WOOD;
        let half = 19.0;
        for i in 0..6 {
            let at = 2.2 + 4.3 * i as f64;
            for s in [-1.0, 1.0] {
                let tone = wood.scaled(0.86 + 0.07 * ((i * 2 + if s > 0.0 { 1 } else { 0 }) % 4) as f32);
                let over = half + 4.4 - 0.5 * ((i * 3) % 4) as f64;
                h.bar(b, &[[-over, s * half, at], [over, s * half, at]], 2.45, 8, tone);
                h.bar(b, &[[s * half, -over, at + 2.15], [s * half, over, at + 2.15]], 2.45, 8, tone.scaled(0.94));
            }
        }
        let rim = 28.6;
        inner(b, &h, half - 1.4, rim, 4, black);
        // the lid: one leaf shut, one thrown back
        for i in 0..4 {
            let u = -half - 1.0 + 5.2 * i as f64;
            h.block(b, u + 0.12, u + 5.05, -half - 2.0, half + 2.0, rim, rim + 1.3, wood.scaled([1.05f32, 0.9, 1.12, 0.97][i]));
        }
        for w in [-11.0, 11.0] {
            h.block(b, -half - 0.6, 1.2, w - 1.6, w + 1.6, rim + 1.3, rim + 2.3, wood.scaled(0.8));
        }
        let back = Here { origin: h.at(half + 2.0, 0.0, rim + 0.6), u: h.u * 0.33 + h.up * 0.944, w: h.w, up: h.up * -0.33 + h.u * 0.944 };
        for i in 0..4 {
            let w = -half - 1.0 + 10.0 * i as f64;
            back.block(b, 0.0, 18.0, w + 0.12, w + 9.8, -0.65, 0.65, wood.scaled([0.95f32, 1.1, 0.88, 1.02][i]));
        }
        // the posts and their braces, on the outside of the crib
        let dark = pal.hex(0x5b4835);
        for s in [-1.0, 1.0] {
            let a = s * (half + 4.6);
            h.stump(b, a - 2.0, a + 2.0, -2.0, 2.0, -8.0, 80.0, dark);
            for e in [-1.0, 1.0] {
                h.board(b, [a, e * 1.0, 56.0], [a, e * 17.0, 67.6], [1.1, 0.0, 0.0], 1.1, dark.scaled(1.1));
            }
        }
        windlass(b, pal, &h, half + 4.6, 45.0, 4.4, wood.scaled(1.1), true);
        // the roof: rafters, boards down the slope, a cap
        b.mat = MAT_WOOD;
        let (eu, ev, low, high) = (34.0, 27.0, 62.0, 84.0);
        for s in [-1.0, 1.0] {
            for a in [-half - 4.6, half + 4.6] {
                h.board(b, [a, 0.0, high - 2.6], [a, s * (ev - 1.0), low - 2.0], [1.3, 0.0, 0.0], 1.3, dark);
            }
            for i in 0..10 {
                let u = -eu + 6.8 * i as f64 + 3.4;
                let tone = pal.hex([0x776a58, 0x6a6152, 0x7f735f, 0x5f6150][(i * 7 + if s > 0.0 { 2 } else { 0 }) % 4]);
                let short = [0.0, 1.2, 0.4, 2.0][(i * 3) % 4];
                h.board(b, [u, s * 0.2, high + 0.15 * (i % 2) as f64], [u, s * (ev - short), low + 0.8 * short + 0.15 * (i % 2) as f64], [3.28, 0.0, 0.0], 0.6, tone);
            }
        }
        for s in [-1.0, 1.0] {
            h.board(b, [-eu - 0.6, s * 1.9, high + 0.1], [eu + 0.6, s * 1.9, high + 0.1], [0.0, s * 2.0, -1.55], 0.5, dark.scaled(1.25));
        }
    } else {
        // a slab with a crack in it, and two rings of concrete on it
        b.mat = MAT_CONCRETE;
        h.stump(b, -33.0, 33.0, -33.0, 33.0, -9.0, 1.8, pal.hex(0x8a877a));
        let grey = pal.hex(0x969284);
        for (h0, h1, tone) in [(1.6, 14.2, 0.92f32), (14.8, 27.6, 1.0)] {
            shell(b, &vec![h.ring(0.0, 0.0, h0, 23.6, 23.6, 24), h.ring(0.0, 0.0, h0 + 0.8, 24.2, 24.2, 24), h.ring(0.0, 0.0, h1 - 0.8, 24.2, 24.2, 24), h.ring(0.0, 0.0, h1, 23.6, 23.6, 24)], false, false, grey.scaled(tone));
        }
        shell(b, &vec![h.ring(0.0, 0.0, 14.0, 23.3, 23.3, 24), h.ring(0.0, 0.0, 15.0, 23.3, 23.3, 24)], false, false, grey.scaled(0.5));
        shell(b, &vec![h.ring(0.0, 0.0, 27.6, 23.6, 23.6, 24), h.ring(0.0, 0.0, 27.6, 19.8, 19.8, 24), h.ring(0.0, 0.0, 27.0, 19.6, 19.6, 24), h.ring(0.0, 0.0, 26.0, 23.6, 23.6, 24), h.ring(0.0, 0.0, 27.6, 23.6, 23.6, 24)], false, false, grey.scaled(1.08));
        inner(b, &h, 19.4, 27.3, 16, black);
        // the lid of planks, half of it folded back on its hinges
        b.mat = MAT_WOOD;
        for i in 0..4 {
            let u = -21.0 + 5.4 * i as f64;
            let long = (22.6f64 * 22.6 - (u + 2.6) * (u + 2.6)).max(0.0).sqrt();
            h.block(b, u + 0.12, u + 5.25, -long, long, 27.7, 29.0, wood.scaled([1.0f32, 0.88, 1.1, 0.95][i]));
        }
        for w in [-9.0, 9.0] {
            h.block(b, -19.5, 0.4, w - 1.5, w + 1.5, 29.0, 30.0, wood.scaled(0.8));
        }
        // two pipes, painted, on the slab; the hood over them
        b.mat = MAT_ENAMEL;
        let paint = pal.hex(0x466468);
        for s in [-1.0, 1.0] {
            h.bar(b, &[[s * 28.0, 0.0, 1.0], [s * 28.0, 0.0, 64.0]], 1.5, 8, paint);
            h.lathe(b, s * 28.0, 0.0, &[(3.6, 1.6), (3.6, 2.6), (2.0, 2.9)], 8, paint.scaled(0.8));
            for e in [-1.0, 1.0] {
                h.bar(b, &[[s * 28.0, 0.0, 50.0], [s * 28.0, e * 15.0, 61.0]], 0.8, 6, paint);
            }
        }
        let tin = pal.hex(0x7c5a48);
        for s in [-1.0, 1.0] {
            for i in 0..5 {
                let u = -34.0 + 13.6 * i as f64;
                let tone = tin.scaled([1.0f32, 0.9, 1.08, 0.94, 1.03][i]);
                h.board(b, [u + 6.8, 0.0, 74.0], [u + 6.8, s * 21.0, 60.5], [6.8, 0.0, 0.0], 0.25, tone);
                if i > 0 {
                    h.board(b, [u, 0.0, 74.8], [u, s * 21.2, 61.2], [0.3, 0.0, 0.0], 0.7, tone.scaled(1.1));
                }
            }
        }
        h.bar(b, &[[-34.4, 0.0, 74.4], [34.4, 0.0, 74.4]], 1.1, 6, tin.scaled(0.85));
        windlass(b, pal, &h, 28.0, 44.0, 3.6, pal.hex(0x5f625c), false);
    }
    // the bucket on the shut half of the lid, its chain slack up to the drum
    let lid = if roof { 29.9 } else { 29.0 };
    let q = h.moved(-8.5, 1.5, lid, 0.4);
    pail(b, &q, pal.hex(0x8b8f89));
    b.mat = MAT_ENAMEL;
    let drum = if roof { (45.0, 5.2) } else { (44.0, 4.4) };
    let f = q.at(0.0, 0.0, 12.4);
    let top = h.at(-3.0, drum.1, drum.0);
    let sag = (f + top) * 0.5 + h.w * 2.4 - h.up * 1.4;
    tube(b, &[f, sag, top], &[0.4, 0.4, 0.4], 5, iron);
    // a second one of enamel on the ground by it
    pail(b, &h.moved(24.0, 28.5, 1.6, 1.9), pal.hex([0x55707c, 0x8d8b78][if roof { 0 } else { 1 }]));
    b.mat = MAT_PLAIN;
}

// The shaft as one sees it from above: its sides (4 of them, or many) going into the dark, and the dark.
fn inner(b: &mut Batch, h: &Here, r: f64, rim: f64, sides: usize, black: Color) {
    let was = b.mat;
    b.mat = MAT_PLAIN;
    let turn = 3.1415926 / sides as f32;
    let out = r / cos(turn) as f64;
    let at = |k: usize, up: f64| {
        let t = (2 * k + 1) as f32 * turn;
        h.at(out * cos(t) as f64, out * sin(t) as f64, up)
    };
    let low = h.at(0.0, 0.0, 0.0);
    for k in 0..sides {
        let t = (2 * k + 2) as f32 * turn;
        for (h0, h1, col) in [(2.7, 15.0, black), (15.0, rim, black.mix(Color::rgb(70, 62, 50), 0.4))] {
            face(b, [at(k, h0), at(k + 1, h0), at(k + 1, h1), at(k, h1)], h.at(300.0 * cos(t) as f64, 300.0 * sin(t) as f64, h0), col);
        }
        face(b, [h.at(0.0, 0.0, 2.7), at(k, 2.7), h.at(r * cos(t) as f64, r * sin(t) as f64, 2.7), at(k + 1, 2.7)], low, black);
    }
    b.mat = was;
}

// The drum between two posts at -half and half, its axle, the rope or chain on it, and the crank at its right end.
fn windlass(b: &mut Batch, pal: &Pal, h: &Here, half: f64, at: f64, r: f64, col: Color, rope: bool) {
    let iron = pal.hex(0x57504a);
    let ring = |u: f64, rad: f64, n: usize| {
        let mut p = Vec::new();
        for k in 0..n {
            let t = k as f32 * (6.2831855 / n as f32);
            p.push(h.at(u, rad * cos(t) as f64, at + rad * sin(t) as f64));
        }
        p
    };
    b.mat = MAT_ENAMEL;
    h.bar(b, &[[-half - 3.4, 0.0, at], [half + 6.0, 0.0, at]], 1.0, 8, iron);
    b.mat = if rope { MAT_WOOD } else { MAT_ENAMEL };
    loft(b, &vec![ring(-half + 4.6, r, 12), ring(half - 4.6, r, 12)], true, col);
    for u in [-half + 5.4, half - 6.4] {
        loft(b, &vec![ring(u, r + 0.4, 12), ring(u + 1.0, r + 0.4, 12)], true, iron);
    }
    // the turns on it
    b.mat = if rope { MAT_PLAIN } else { MAT_ENAMEL };
    let line = if rope { pal.hex(0x8a7a58) } else { iron.scaled(1.25) };
    for i in 0..7 {
        let u = -6.6 + 1.3 * i as f64;
        loft(b, &vec![ring(u, r + 0.1, 12), ring(u + 0.3, r + 0.75, 12), ring(u + 0.9, r + 0.75, 12), ring(u + 1.2, r + 0.1, 12)], true, line.scaled(if i % 2 == 0 { 1.0 } else { 0.86 }));
    }
    // the crank
    b.mat = MAT_ENAMEL;
    let e = half + 5.4;
    h.bar(b, &[[e, 0.0, at], [e, 7.0, at - 8.6]], 0.9, 6, iron);
    h.bar(b, &[[e - 0.4, 7.0, at - 8.6], [e + 9.0, 7.0, at - 8.6]], 0.6, 6, iron);
    b.mat = MAT_WOOD;
    h.bar(b, &[[e + 1.8, 7.0, at - 8.6], [e + 8.6, 7.0, at - 8.6]], 1.15, 8, pal.hex(0x8a6f4c));
}

// A pail with its bail up, 12 high.
fn pail(b: &mut Batch, q: &Here, col: Color) {
    b.mat = MAT_ENAMEL;
    q.lathe(b, 0.0, 0.0, &[(3.6, 0.0), (3.7, 0.5), (5.2, 8.0), (5.45, 8.1), (5.45, 8.7), (5.1, 8.6), (4.4, 4.8), (0.2, 4.7)], 14, col);
    let dark = col.scaled(0.55);
    q.bar(b, &[[-5.3, 0.0, 7.8], [-4.6, 0.0, 10.4], [-2.2, 0.0, 12.2], [2.2, 0.0, 12.2], [4.6, 0.0, 10.4], [5.3, 0.0, 7.8]], 0.26, 5, dark);
    q.lathe(b, 0.0, 0.0, &[(4.85, 5.4), (4.95, 6.0), (4.7, 6.1)], 14, dark);
}
