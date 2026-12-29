// oldshed - a garden shed of the richer look as somebody knocked it together: upright boards of whatever there was, posts at the corners, a
// footing of bricks, a roof of corrugated sheets, tar paper or tin, a door of planks with a brace, a small window with a cross of bars.
//
// It is drawn over the walls that townprops.rs (one that stays shut) and sites.rs (one with a room) give it, in the frame of the prop: u across
// the front, w forward, h over the ground in its middle. The walk of sites.rs counts across the front the other way (a = -u). What stops people, the room, the door and the window are theirs and stay.

use fang::batch::{Batch, MAT_PLAIN};
use fang::color::Color;
use worldgen::hash::mix;

use crate::gfx::Pal;
use crate::mats::{MAT_BRICK, MAT_CONCRETE, MAT_ENAMEL, MAT_GLASS, MAT_WOOD};
use crate::sites::{SHED_DOOR, SHED_DOOR_H, SHED_WINDOW};
use crate::solids::{face, Here};

const LIFT: f64 = 0.7; // how thick a board is

pub fn roof_colour(pal: &Pal, tint: u8) -> Color {
    pal.hex([0x7d7c72, 0x4c4a46, 0x7a5a4c][(tint % 3) as usize])
}

// What is to be seen in the openings: a shut door and its glass, a dark hole and the glass, or only the frames about them.
#[derive(Clone, Copy, PartialEq)]
pub enum Front {
    Shut,
    Ajar,
    Open,
    Nailed, // shut for good, with boards across: the ground is too steep for a floor, so nobody gets in
}

// The number its boards go by: of the place where it stands.
pub fn key(x: f64, y: f64) -> u32 {
    mix(x.floor() as i32 as u32, y.floor() as i32 as u32)
}

// A board against a wall: from u0 to u1, up from h0 to t0 at its one edge and t1 at the other. Its ends are not seen.
fn slat(b: &mut Batch, q: &Here, u0: f64, u1: f64, h0: f64, t0: f64, t1: f64, thick: f64, col: Color) {
    let mid = q.at((u0 + u1) * 0.5, -3.0, (h0 + t0) * 0.5);
    face(b, [q.at(u0, thick, h0), q.at(u1, thick, h0), q.at(u1, thick, t1), q.at(u0, thick, t0)], mid, col);
    let edge = col.scaled(0.55);
    face(b, [q.at(u0, 0.0, h0), q.at(u0, thick, h0), q.at(u0, thick, t0), q.at(u0, 0.0, t0)], q.at(u1, 0.0, h0), edge);
    face(b, [q.at(u1, 0.0, h0), q.at(u1, thick, h0), q.at(u1, thick, t1), q.at(u1, 0.0, t1)], q.at(u0, 0.0, h0), edge);
}

// A plank or a batten on a wall with its four edges.
fn plank(b: &mut Batch, q: &Here, u0: f64, u1: f64, w0: f64, w1: f64, h0: f64, h1: f64, col: Color) {
    q.block(b, u0, u1, w0, w1, h0, h1, col);
}

// `h`: its middle on the ground; (hu, hv) half its width and depth; walls `top` high, the ridge at `ridge`; its floor at `floor`.
pub fn dress(b: &mut Batch, pal: &Pal, h: &Here, hu: f64, hv: f64, top: f64, ridge: f64, floor: f64, wall: Color, tint: u8, key: u32, front: Front) {
    let quarter = 1.5707963267948966;
    let walls = [h.moved(0.0, hv, 0.0, 0.0), h.moved(0.0, -hv, 0.0, 2.0 * quarter), h.moved(hu, 0.0, 0.0, -quarter), h.moved(-hu, 0.0, 0.0, quarter)];
    let low = 2.6;
    // the footing
    b.mat = MAT_BRICK;
    let brick = pal.hex(0x7c6656);
    for (n, q) in walls.iter().enumerate() {
        let half = if n < 2 { hu } else { hv };
        face(b, [q.at(-half - 1.1, 1.1, -9.0), q.at(half + 1.1, 1.1, -9.0), q.at(half + 1.1, 1.1, low), q.at(-half - 1.1, 1.1, low)], q.at(0.0, 0.0, 0.0), brick);
        face(b, [q.at(-half - 1.1, 0.0, low), q.at(half + 1.1, 0.0, low), q.at(half + 1.1, 1.1, low), q.at(-half - 1.1, 1.1, low)], q.at(0.0, 0.0, 0.0), brick);
    }
    // the boards
    b.mat = MAT_WOOD;
    let mut n = 0u32;
    let mut shade = |f: f32| {
        n += 1;
        let r = mix(key, n);
        // (now and then one that came from somewhere else)
        let c = if r % 11 == 0 { wall.mix(pal.hex(0x7a7468), 0.6) } else { wall };
        c.scaled(f * (0.86 + ((r >> 8) % 29) as f32 * 0.01))
    };
    let (d0, d1, w0, w1) = (-SHED_DOOR[1], -SHED_DOOR[0], -SHED_WINDOW[1], -SHED_WINDOW[0]);
    let sill = [floor + 28.0, floor + 48.0];
    let lintel = floor + SHED_DOOR_H;
    for (k, q) in walls.iter().enumerate() {
        let cuts: Vec<f64> = if k == 0 { vec![-hu, d0, d1, w0, w1, hu] } else if k < 2 { vec![-hu, hu] } else { vec![-hv, 0.0, hv] };
        let up = |u: f64| if k < 2 { top } else { top + (ridge - top) * (1.0 - u.abs() / hv) };
        for i in 0..cuts.len() - 1 {
            let long = cuts[i + 1] - cuts[i];
            let count = (long / 6.4 + 0.5).floor().max(1.0);
            let one = long / count;
            for j in 0..count as usize {
                let (u0, u1) = (cuts[i] + one * j as f64 + 0.16, cuts[i] + one * (j as f64 + 1.0) - 0.16);
                let col = shade(1.0);
                let thick = LIFT - 0.12 * (j % 3) as f64;
                if k == 0 && i == 3 {
                    slat(b, q, u0, u1, low - 0.8, sill[0], sill[0], thick, col);
                    slat(b, q, u0, u1, sill[1], up(u0), up(u1), thick, col);
                } else if k == 0 && i == 1 {
                    slat(b, q, u0, u1, lintel, up(u0), up(u1), thick, col);
                } else {
                    // (rotten short at the foot here and there)
                    let foot = low - 0.8 + if (mix(key, 400 + n_of(k, i, j))) % 9 == 0 { 2.6 } else { 0.0 };
                    slat(b, q, u0, u1, foot, up(u0), up(u1), thick, col);
                }
            }
        }
    }
    // the corners
    let post = wall.scaled(0.72);
    for (su, sv) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        let (u, w) = (su * (hu - 0.9), sv * (hv - 0.9));
        h.stump(b, u - 2.1, u + 2.1, w - 2.1, w + 2.1, low - 0.3, top - 0.6, post);
    }
    roof(b, pal, h, hu, hv, top, ridge, tint, post, front == Front::Open);
    // the frames of the door and of the window
    let q = &walls[0];
    let trim = wall.scaled(1.22).mix(pal.hex(0x9a927e), 0.45);
    b.mat = MAT_WOOD;
    plank(b, q, d0 - 2.6, d0 + 0.4, 0.05, 1.7, floor - 1.0, lintel, trim);
    plank(b, q, d1 - 0.4, d1 + 2.6, 0.05, 1.7, floor - 1.0, lintel, trim);
    plank(b, q, d0 - 3.4, d1 + 3.4, 0.05, 1.95, lintel - 0.4, lintel + 2.8, trim.scaled(0.93));
    let (wm, hm) = ((w0 + w1) * 0.5, (sill[0] + sill[1]) * 0.5);
    for (u0, u1) in [(w0 - 2.2, w0 + 0.5), (w1 - 0.5, w1 + 2.2)] {
        plank(b, q, u0, u1, 0.05, 1.5, sill[0] - 0.4, sill[1] + 0.4, trim);
    }
    plank(b, q, w0 - 2.9, w1 + 2.9, 0.05, 1.7, sill[1] - 0.4, sill[1] + 2.2, trim.scaled(0.95));
    plank(b, q, w0 - 2.9, w1 + 2.9, 0.05, 2.9, sill[0] - 2.0, sill[0] + 0.2, trim.scaled(0.95));
    plank(b, q, wm - 0.55, wm + 0.55, -0.2, 0.75, sill[0], sill[1], trim.scaled(0.9));
    plank(b, q, w0, w1, -0.15, 0.7, hm - 0.55, hm + 0.55, trim.scaled(0.9));
    if front != Front::Open {
        b.mat = MAT_GLASS;
        q.plate(b, w0, w1, 0.2, sill[0], sill[1], 1.0, pal.hex(0x49524c));
    }
    if front == Front::Shut || front == Front::Nailed {
        // the leaf behind the planks, as doors.rs has it: it shows between them
        b.mat = MAT_WOOD;
        q.plate(b, d0 + 1.0, d1 - 1.0, 0.2, floor + 0.5, lintel - 1.0, 1.0, wall.scaled(0.65));
        planks(b, pal, &q.moved(d0 + 0.5, 0.35, 0.0, 0.0), d1 - d0 - 1.0, floor + 0.4, lintel - 0.6, wall.scaled(0.78), key);
    } else if front == Front::Ajar {
        b.mat = MAT_PLAIN;
        q.plate(b, d0, d1, 0.2, floor, lintel, 1.0, pal.hex(0x1f1c19));
    }
    if front == Front::Nailed {
        let grey = pal.hex(0x857b6a);
        for (n, (a0, a1)) in [(17.0, 24.0), (43.0, 37.5)].iter().enumerate() {
            b.mat = MAT_WOOD;
            let tone = grey.scaled([1.0f32, 0.86][n]);
            q.board(b, [d0 - 4.6, 3.1, floor + a0], [d1 + 4.6, 3.1, floor + a1], [0.0, 0.0, 2.5], 0.55, tone);
            b.mat = MAT_ENAMEL;
            for u in [d0 - 2.0, d0 - 0.9, d1 + 0.9, d1 + 2.0] {
                let z = floor + a0 + (a1 - a0) * (u - d0 + 4.6) / (d1 - d0 + 9.2);
                q.block(b, u - 0.3, u + 0.3, 3.5, 3.85, z - 0.3, z + 0.3, pal.hex(0x4a423c));
            }
        }
    }
    // a horseshoe over the door
    b.mat = MAT_ENAMEL;
    let (cu, ch) = ((d0 + d1) * 0.5, lintel + 1.2);
    if top - lintel > 4.0 {
        let mut ring = Vec::new();
        for i in 0..8 {
            let t = (2.25 + 0.68 * i as f64) as f32;
            ring.push([cu + 1.9 * fang::math::cos(t) as f64, 2.15, ch + 0.2 + 1.9 * fang::math::sin(t) as f64]);
        }
        q.bar(b, &ring, 0.42, 4, pal.hex(0x6a5344));
    }
    b.mat = MAT_PLAIN;
}


fn n_of(k: usize, i: usize, j: usize) -> u32 {
    (k * 100 + i * 20 + j) as u32
}

// A door of planks with two ledges and a brace, strap hinges, a hasp and a handle. u runs from the hinges to `len` (below nothing: the other
// way), w out of the wall.
pub(crate) fn planks(b: &mut Batch, pal: &Pal, q: &Here, len: f64, h0: f64, h1: f64, wood: Color, key: u32) {
    let s = len.signum();
    let n = 6;
    let one = len.abs() / n as f64;
    b.mat = MAT_WOOD;
    for i in 0..n {
        let (a, c) = (s * (one * i as f64 + 0.12), s * (one * (i as f64 + 1.0) - 0.12));
        let col = wood.scaled(0.9 + (mix(key, 900 + i as u32) % 22) as f32 * 0.01);
        plank(b, q, a.min(c), a.max(c), 0.0, 1.0 - 0.1 * (i % 2) as f64, h0, h1, col);
    }
    let high = h1 - h0;
    let ledge = wood.scaled(1.18);
    let (a, c) = (s * 1.4, len - s * 1.4);
    for at in [0.16, 0.78] {
        plank(b, q, a.min(c), a.max(c), 0.8, 1.95, h0 + high * at, h0 + high * at + 5.0, ledge);
    }
    q.board(b, [s * 3.6, 1.38, h0 + high * 0.16 + 5.6], [len - s * 3.6, 1.38, h0 + high * 0.78 - 0.6], [s * 1.9, 0.0, -1.2], 0.5, ledge.scaled(0.92));
    b.mat = MAT_ENAMEL;
    let iron = pal.hex(0x4a423c);
    for at in [0.16, 0.78] {
        let z = h0 + high * at + 2.5;
        q.board(b, [-s * 0.6, 2.05, z], [len * 0.62, 2.05, z], [0.0, 0.0, 0.75], 0.14, iron);
        q.bar(b, &[[-s * 0.3, 2.0, z - 1.8], [-s * 0.3, 2.0, z + 1.8]], 0.5, 6, iron);
    }
    let (u, z) = (len - s * 3.0, h0 + high * 0.52);
    q.board(b, [u - s * 2.2, 1.12, z], [len + s * 1.2, 1.12, z], [0.0, 0.0, 0.8], 0.16, iron);
    q.bar(b, &[[u, 0.9, z - 9.0], [u, 2.7, z - 8.2], [u, 2.7, z - 3.8], [u, 0.9, z - 3.0]], 0.45, 6, iron.scaled(1.3));
}

// Its roof: the same slopes as ever, but of sheets one sees the edges of; under the eaves the rafters, at the gables the barge boards.
fn roof(b: &mut Batch, pal: &Pal, h: &Here, hu: f64, hv: f64, top: f64, ridge: f64, tint: u8, timber: Color, roomy: bool) {
    let col = roof_colour(pal, tint);
    let (eu, ev, low, high) = (hu + 6.0, hv + 7.0, top - 4.0, ridge + 4.0);
    let kind = tint % 3;
    for s in [-1.0, 1.0] {
        // a point of the slope: f from the eaves (0) to the ridge (1), `up` over it
        let at = |u: f64, f: f64, up: f64| h.at(u, s * ev * (1.0 - f), low + (high - low) * f + up);
        let inside = h.at(0.0, 0.0, 0.0);
        if kind == 0 {
            // corrugated: two rows of sheets, the upper over the lower
            b.mat = MAT_CONCRETE;
            const WAVES: usize = 15;
            let wave = [0.35, 1.3, 1.3];
            let step = 2.0 * eu / (WAVES * 3) as f64;
            for (f0, f1, over) in [(0.0, 0.56, 0.0), (0.5, 1.0, 0.45)] {
                for i in 0..WAVES * 3 {
                    let (u0, u1) = (-eu + step * i as f64, -eu + step * (i as f64 + 1.0));
                    let (a, c) = (wave[i % 3] + over, wave[(i + 1) % 3] + over);
                    let sheet = (i / 9 + if f0 > 0.0 { 3 } else { 0 }) as u32;
                    let tone = col.scaled(0.9 + (mix(tint as u32 + 7, sheet) % 20) as f32 * 0.01);
                    face(b, [at(u0, f0, a), at(u1, f0, c), at(u1, f1, c), at(u0, f1, a)], inside, tone);
                    // the edge of the sheet
                    face(b, [at(u0, f0, a), at(u1, f0, c), at(u1, f0, c - 0.42), at(u0, f0, a - 0.42)], at(u0, f0 + 0.2, 0.0), tone.scaled(0.6));
                }
            }
        } else {
            // boards under tar paper with laths over its joints, or tin with standing seams
            b.mat = if kind == 1 { MAT_PLAIN } else { MAT_ENAMEL };
            const PANELS: usize = 7;
            let one = 2.0 * eu / PANELS as f64;
            for i in 0..PANELS {
                let (u0, u1) = (-eu + one * i as f64, -eu + one * (i as f64 + 1.0));
                let tone = col.scaled(0.88 + (mix(tint as u32 + 31, i as u32) % 24) as f32 * 0.01);
                face(b, [at(u0, 0.0, 0.5), at(u1, 0.0, 0.5), at(u1, 1.0, 0.5), at(u0, 1.0, 0.5)], inside, tone);
                face(b, [at(u0, 0.0, 0.5), at(u1, 0.0, 0.5), at(u1, 0.0, -1.0), at(u0, 0.0, -1.0)], at(u0, 0.3, 0.0), tone.scaled(0.7));
                if i > 0 {
                    let (wide, tall, rib) = if kind == 1 { (0.9, 1.0, timber.scaled(1.1)) } else { (0.28, 1.5, tone.scaled(1.12)) };
                    let mid = at(u0, 0.5, 0.0);
                    face(b, [at(u0 - wide, 0.0, 0.5 + tall), at(u0 + wide, 0.0, 0.5 + tall), at(u0 + wide, 1.0, 0.5 + tall), at(u0 - wide, 1.0, 0.5 + tall)], mid, rib);
                    for e in [-1.0, 1.0] {
                        face(b, [at(u0 + e * wide, 0.0, 0.5), at(u0 + e * wide, 0.0, 0.5 + tall), at(u0 + e * wide, 1.0, 0.5 + tall), at(u0 + e * wide, 1.0, 0.5)], mid, rib.scaled(0.8));
                    }
                    face(b, [at(u0 - wide, 0.0, 0.5), at(u0 + wide, 0.0, 0.5), at(u0 + wide, 0.0, 0.5 + tall), at(u0 - wide, 0.0, 0.5 + tall)], mid, rib.scaled(0.7));
                }
            }
        }
        // its underside, where a room does not have one
        b.mat = MAT_WOOD;
        if !roomy {
            let sky = h.at(0.0, 0.0, high + 200.0);
            face(b, [at(-eu, 0.0, -0.9), at(eu, 0.0, -0.9), at(eu, 1.0, -0.9), at(-eu, 1.0, -0.9)], sky, timber.scaled(0.8));
        }
        // the ends of the rafters
        for i in 0..5 {
            let u = -hu + 6.0 + (2.0 * hu - 12.0) * i as f64 / 4.0;
            let (p, q) = (at(u, 0.045, -2.6), at(u, 0.2, -2.6));
            let wide = h.u * 1.1;
            let deep = h.up * 1.5;
            let ring = |m: fang::math::Vec3| vec![m - wide - deep, m + wide - deep, m + wide + deep, m - wide + deep];
            crate::solids::loft(b, &vec![ring(p), ring(q)], true, timber);
        }
        // the barge boards
        for e in [-1.0, 1.0] {
            let u = e * (eu - 0.5);
            let out = h.u * (0.55 * e as f32);
            let ring = |f: f64| {
                let (m, n) = (at(u, f, -3.4), at(u, f, 0.35));
                vec![m - out, m + out, n + out, n - out]
            };
            crate::solids::loft(b, &vec![ring(0.0), ring(1.0)], true, timber.scaled(1.2));
        }
    }
    // the cap of the ridge
    b.mat = if kind == 0 { MAT_CONCRETE } else { MAT_ENAMEL };
    let cap = if kind == 0 { col.scaled(0.92) } else { col.scaled(1.1) };
    let (z, fall) = (high + 2.5, 0.42);
    for s in [-1.0, 1.0] {
        let mid = h.at(0.0, 0.0, high - 20.0);
        face(b, [h.at(-eu - 0.4, 0.0, z), h.at(eu + 0.4, 0.0, z), h.at(eu + 0.4, s * 5.4, z - 5.4 * fall - 0.6), h.at(-eu - 0.4, s * 5.4, z - 5.4 * fall - 0.6)], mid, cap);
        face(b, [h.at(-eu - 0.4, s * 5.4, z - 5.4 * fall - 0.6), h.at(eu + 0.4, s * 5.4, z - 5.4 * fall - 0.6), h.at(eu + 0.4, s * 5.4, z - 5.4 * fall - 1.7), h.at(-eu - 0.4, s * 5.4, z - 5.4 * fall - 1.7)], mid, cap.scaled(0.7));
        for e in [-1.0, 1.0] {
            face(b, [h.at(e * (eu + 0.4), 0.0, z), h.at(e * (eu + 0.4), s * 5.4, z - 5.4 * fall - 0.6), h.at(e * (eu + 0.4), s * 5.4, z - 5.4 * fall - 1.7), h.at(e * (eu + 0.4), 0.0, z - 3.0)], h.at(0.0, 0.0, z - 1.0), cap.scaled(0.75));
        }
    }
    b.mat = MAT_PLAIN;
}
