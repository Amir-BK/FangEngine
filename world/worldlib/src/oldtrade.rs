// oldtrade - the outsides of shop, cafe and petrol station in the richer look, and what they share with the port, the ferry, barn, lodge and
// the airfield's huts (docs/design/bleak.md): faded paint on rusty sheet iron, a panel gone and one hanging, letters that hang crooked or are
// gone but for their shadow, a torn awning or only its frame, thin roof edges under tin, gutters and pipes, and small things on the walls.
// Which of them goes wrong goes by the house's place (roompaint::chance), so it is the same on every machine. Only the picture.

use fang::batch::{Batch, GRAIN_NONE, MAT_PLAIN};
use crate::mats::{MAT_BRICK, MAT_CONCRETE, MAT_PLASTER, MAT_SHINGLE, MAT_SIDING, MAT_TILE, MAT_WOOD};
use fang::color::Color;
use fang::math::Vec3;
use worldgen::civic::{DINER, FUEL, SHOP};

use crate::civic::{letters, FUEL_WORD};
use crate::gfx::Pal;
use crate::housewalk::GROUND_UP;
use crate::premises;
use crate::roompaint::{self, chance};
use crate::shapes::quad_pts;
use crate::town::{Frame, HouseSpec};
use crate::upkeep;
use crate::walls::{Walls, ALL};

// What is used next is `mat`, weathered from a foot at height `foot` (fangvk/shaders/rooms.glsl, rm_outside). Returns the grain to put back.
pub(crate) fn weather(b: &mut Batch, mat: u8, foot: f64) -> u8 {
    let was = b.grain;
    b.mat = mat;
    b.grain = roompaint::foot_byte(foot);
    was
}

// The one faded colour of a shop, a cafe or a station. (Sheet iron is drawn darker and greyer than its colour.)
pub(crate) fn accent(pal: &Pal, civic: u8) -> Color {
    pal.hex(if civic == SHOP {
        0x769a76
    } else if civic == DINER {
        0xb26c58
    } else {
        0x6f93ab
    })
}

pub(crate) fn rusty(pal: &Pal) -> Color {
    pal.hex(0x80604a)
}

fn chalk(pal: &Pal) -> Color {
    pal.hex(0xc4bda6)
}

// Turns what was drawn since vertex `from` about `pivot` in the upright plane that runs along `right`, and lets it slip by `drop`.
pub(crate) fn tilt(b: &mut Batch, from: usize, pivot: Vec3, right: Vec3, angle: f64, drop: f64) {
    let r = right.normalized();
    let (c, s) = (fang::math::cos(angle as f32), fang::math::sin(angle as f32));
    for n in from..b.positions.len() {
        let d = b.positions[n] - pivot;
        let (x, y) = (d.dot(r), d.y);
        let dx = x * c - y * s - x;
        let dy = x * s + y * c - y - (drop * 0.01) as f32;
        b.positions[n] = b.positions[n] + r * dx + Vec3::new(0.0, dy, 0.0);
    }
}

// (civic.rs: how many columns of dots a letter takes)
fn glyph_width(i: usize) -> usize {
    if i == 2 || i == 7 || i == 11 || i == 19 || i == 21 || i == 22 { 5 } else if i == 8 || i == 10 { 4 } else { 3 }
}

fn word_width(word: &[usize]) -> f64 {
    let mut count: i32 = -1;
    for j in 0..word.len() {
        count += glyph_width(word[j]) as i32 + 1;
    }
    count as f64
}

// civic.rs's letters on a face to the front at `f`, one at a time: one hangs crooked, and of a long word another is gone, its paint left
// as a shadow on the board `back`. The word stays one to read.
pub(crate) fn worn_letters(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, word: &[usize], a: f64, f: f64, z: f64, step: f64, back: Color) {
    let n = word.len();
    let crooked = (chance(s, 0, 1.0, 7501) * n as f64) as usize % n;
    let gone = if n > 5 { (crooked + 2 + (chance(s, 0, 2.0, 7502) * (n - 3) as f64) as usize) % n } else { n };
    // (looked after: every letter in its place)
    let (crooked, gone) = if upkeep::left(pal) { (crooked, gone) } else { (n, n) };
    let paint = chalk(pal);
    let right = fr.at(-100.0, 0.0, 0.0) - fr.at(0.0, 0.0, 0.0);
    let mut left = a + word_width(word) * step * 0.5;
    for j in 0..n {
        let wide = glyph_width(word[j]) as f64 * step;
        let mid = left - wide * 0.5;
        let one = [word[j]];
        if j == gone {
            letters(b, fr, &one, mid, f - 0.3, z, step, 1.0, back.mix(paint, 0.34));
        } else {
            let from = b.positions.len();
            letters(b, fr, &one, mid, f, z, step, 1.0, paint.scaled(if (j * 3 + crooked) % 4 == 0 { 0.82 } else { 1.0 }));
            if j == crooked {
                let lean = if n > 3 { 0.30 } else { 0.14 }; // (a word of three letters has none to spare)
                let angle = if chance(s, 0, 3.0, 7503) < 0.5 { lean } else { -lean };
                tilt(b, from, fr.at(mid, f, z + 4.5 + 4.0 * step), right, angle, 2.5);
            }
        }
        left -= wide + step;
    }
}

// The band over a front, from `u` to `v` and `z0` to `z1`, `o` out of the wall: panels of sheet iron (or boards, `mat`) on battens, of which
// one is gone and one hangs by a corner. Neither of the two is under `clear`, where the sign hangs.
pub(crate) fn fascia(b: &mut Batch, w: &Walls, pal: &Pal, s: &HouseSpec, u: f64, v: f64, z0: f64, z1: f64, o: f64, clear: [f64; 2], mat: u8, col: Color) {
    let n = (((v - u) / 70.0) as i32).max(3);
    let each = (v - u) / n as f64;
    let mut free: Vec<i32> = Vec::new();
    for k in 0..n {
        let (p, q) = (u + each * k as f64, u + each * (k + 1) as f64);
        if q <= clear[0] + 1.0 || p >= clear[1] - 1.0 {
            free.push(k);
        }
    }
    let (gone, hung) = if free.len() < 2 || !upkeep::left(pal) {
        (-1, -1)
    } else {
        let g = (chance(s, 0, 4.0, 7504) * free.len() as f64) as usize % free.len();
        let h = (g + 1 + (chance(s, 0, 5.0, 7505) * (free.len() - 1) as f64) as usize) % free.len();
        (free[g], free[h])
    };
    let was = b.grain;
    for k in 0..n {
        let (p, q) = (u + each * k as f64, u + each * (k + 1) as f64);
        if k == gone {
            b.mat = MAT_PLAIN;
            b.grain = GRAIN_NONE;
            for z in [z0 + 4.0, z1 - 7.0] {
                w.flat(b, 0, [p, q], [z, z + 3.0], 0.9, pal.hex(0x4e463d));
            }
            continue;
        }
        weather(b, mat, z0 - 90.0);
        let tone = 0.88 + 0.2 * chance(s, 0, 10.0 + k as f64, 7506) as f32;
        let from = b.positions.len();
        // (the hanging one stands a little proud: it lies across its neighbour, and may lie across the downpipe, whose faces are 4.6 and 5.6 out)
        w.rib(b, 0, [p, q - 0.8], [z0 + 0.3 * (k & 1) as f64, z1], o + if k == hung { 1.1 } else { 0.0 }, ALL, col.scaled(tone));
        if k == hung {
            // held at one upper corner, the other has sagged
            let pivot = w.at(0, p, o, z1);
            let right = w.at(0, q, o, z1) - pivot;
            tilt(b, from, pivot, right, -0.20, 0.0);
        }
    }
    b.grain = was;
}

// What is left of an awning of 104 units over a door: the frame of iron, and of the cloth some strips, or (`bare`) a single rag.
fn awning(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, z: f64, col: Color, bare: bool) {
    let (a, f) = (s.shift, s.front_b);
    let half = 52.0;
    b.mat = MAT_PLAIN;
    let iron = pal.hex(0x4a443d);
    for u in [a - half, a, a + half - 2.0] {
        fr.cuboid(b, u, u + 2.0, f, f + 43.0, z + 2.0, z + 3.6, iron);
    }
    fr.cuboid(b, a - half, a + half, f + 43.0, f + 45.0, z, z + 2.0, iron);
    let canvas = pal.hex(0xa79f8a);
    let each = half * 2.0 / 7.0;
    let whole = !upkeep::left(pal);
    let bare = bare && !whole;
    let lost = if whole { 9 } else { (chance(s, 0, 6.0, 7507) * 4.0) as usize + 1 };
    for k in 0..7 {
        if bare && k != lost {
            continue;
        }
        if !bare && k == lost {
            continue;
        }
        let (u, v) = (a - half + each * k as f64, a - half + each * (k + if bare { 3 } else { 1 }) as f64);
        let cloth = if k % 2 == 0 { col } else { canvas };
        // (a torn strip stops short)
        let torn = !bare && (!whole && k == (lost + 3) % 7);
        let (out, low) = if bare { (44.0, z - 26.0) } else if torn { (22.0, z + 4.4) } else { (44.0, z + 2.4) };
        if bare {
            // the rag hangs from the front bar
            for (o, way) in [(45.3, 1.0), (45.1, -1.0)] {
                quad_pts(b, fr.at(u + 4.0, f + o, z + 2.0), fr.at(v - 9.0, f + o, z + 2.0), fr.at(v - 15.0, f + o, low + 17.0), fr.at(u + 6.0, f + o, low), fr.at(u, f + o - 30.0 * way, z), canvas.mix(cloth, 0.35).scaled(0.8));
            }
            continue;
        }
        for (up, way) in [(0.0, -1.0), (-0.3, 1.0)] {
            quad_pts(b, fr.at(u, f, z + 6.0 + up), fr.at(v, f, z + 6.0 + up), fr.at(v, f + out, low + up), fr.at(u, f + out, low + up + if torn { 2.0 } else { 0.0 }), fr.at(u, f + 20.0, z + 100.0 * way), cloth);
        }
        if !torn {
            let hem = z - 5.0 - 4.0 * chance(s, 0, 20.0 + k as f64, 7508);
            for (o, way) in [(45.4, 1.0), (45.2, -1.0)] {
                quad_pts(b, fr.at(u, f + o, z + 2.4), fr.at(v, f + o, z + 2.4), fr.at(v - 1.0, f + o, hem), fr.at(u + 2.0, f + o, hem + 3.0), fr.at(u, f + o - 30.0 * way, z), cloth.scaled(0.9));
            }
        }
    }
}

// The walls of a flat-roofed house go on `high` over its top, under a thin coping of tin; the roof's slab and no thick slab of an edge.
pub(crate) fn roof_edge(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, wall_mat: u8, wall: Color, high: f64) {
    let (a0, a1, f0, f1) = (s.shift - s.w * 0.5, s.shift + s.w * 0.5, s.front_b - s.d, s.front_b);
    let (am, fm, top) = (s.shift, (f0 + f1) * 0.5, s.top());
    let (o, t) = (2.5, 8.0);
    let was = weather(b, wall_mat, s.base + 18.0);
    for n in 0..4 {
        // the outer face, seen from outside, and the inner one, from the roof
        for inner in [false, true] {
            let (d, z, way) = if inner { (t, top + 4.0, 20.0) } else { (0.0, top, -20.0) };
            let q = |u: f64, z: f64, back: f64| match n {
                0 => fr.at(am + u * (s.w * 0.5 - d), f1 - d + back, z),
                1 => fr.at(am + u * (s.w * 0.5 - d), f0 + d - back, z),
                2 => fr.at(a1 - d + back, fm + u * (s.d * 0.5 - d), z),
                _ => fr.at(a0 + d - back, fm + u * (s.d * 0.5 - d), z),
            };
            quad_pts(b, q(-1.0, z, 0.0), q(1.0, z, 0.0), q(1.0, top + high, 0.0), q(-1.0, top + high, 0.0), q(0.0, z, way), wall);
        }
    }
    b.grain = was;
    b.mat = MAT_PLAIN;
    let tin = roompaint::tin(pal);
    let (z0, z1, i) = (top + high - 1.0, top + high + 1.5, t + 1.0);
    fr.cuboid(b, a0 - o, a1 + o, f1 - i, f1 + o, z0, z1, tin);
    fr.cuboid(b, a0 - o, a1 + o, f0 - o, f0 + i, z0, z1, tin);
    fr.cuboid(b, a0 - o, a0 + i, f0 + i, f1 - i, z0, z1, tin);
    fr.cuboid(b, a1 - i, a1 + o, f0 + i, f1 - i, z0, z1, tin);
}

// A downpipe on side `side` at `u`, from the ground to `z1`, with the box it drains into at its head.
pub(crate) fn pipe(b: &mut Batch, w: &Walls, pal: &Pal, side: usize, u: f64, z0: f64, z1: f64) {
    b.mat = MAT_PLAIN;
    let tin = roompaint::tin(pal);
    w.rib(b, side, [u - 1.8, u + 1.8], [z0, z1 - 7.0], 4.6, [true, true, false, false], tin);
    w.rib(b, side, [u - 4.0, u + 4.0], [z1 - 7.0, z1], 5.6, ALL, tin.scaled(0.85));
}

// A meter box of grey iron with its cable.
pub(crate) fn meter(b: &mut Batch, w: &Walls, pal: &Pal, side: usize, u: f64, z: f64) {
    b.mat = MAT_PLAIN;
    w.block(b, side, [u - 6.0, u + 6.0], [0.0, 3.5], [z, z + 16.0], pal.hex(0x6f736c));
    w.flat(b, side, [u - 2.5, u + 2.5], [z + 7.0, z + 12.0], 3.8, pal.hex(0x23251f));
    w.flat(b, side, [u - 0.6, u + 0.6], [z + 16.0, z + 52.0], 0.9, pal.hex(0x2f2d29));
}

// A wall patched with mortar that does not match, in two pieces.
pub(crate) fn patch(b: &mut Batch, w: &Walls, pal: &Pal, side: usize, u: f64, z: f64) {
    if !upkeep::left(pal) {
        return;
    }
    let was = weather(b, MAT_CONCRETE, z - 120.0);
    w.flat(b, side, [u - 24.0, u + 18.0], [z, z + 26.0], 0.45, pal.hex(0x9a968a));
    w.flat(b, side, [u - 8.0, u + 26.0], [z + 26.0, z + 39.0], 0.45, pal.hex(0x8e8a7e));
    b.grain = was;
}

// An opening that has been bricked up (`brick`) or boarded over: its frame and lintel stayed.
pub(crate) fn blocked(b: &mut Batch, w: &Walls, pal: &Pal, side: usize, u: f64, z: f64, half: f64, high: f64, brick: bool) {
    if pal.upkeep == upkeep::KEPT {
        return;
    }
    let was = weather(b, MAT_CONCRETE, z - 120.0);
    let frame = pal.hex(0x8b877a);
    w.rib(b, side, [u - half - 3.0, u + half + 3.0], [z + high, z + high + 6.0], 1.4, ALL, frame);
    w.rib(b, side, [u - half - 3.0, u + half + 3.0], [z - 3.0, z], 2.0, ALL, frame);
    w.flat(b, side, [u - half - 2.5, u - half], [z, z + high], 0.9, frame);
    w.flat(b, side, [u + half, u + half + 2.5], [z, z + high], 0.9, frame);
    if brick {
        weather(b, MAT_BRICK, z - 120.0);
        w.flat(b, side, [u - half, u + half], [z, z + high], 0.6, pal.hex(0xa89c8c));
    } else {
        weather(b, MAT_WOOD, z - 120.0);
        w.flat(b, side, [u - half, u + half], [z, z + high], 0.6, pal.hex(0x2a2620));
        let plank = pal.hex(0x8d8472);
        for (k, (dz, lean)) in [(0.10, 2.0), (0.42, -1.5), (0.74, 1.0)].iter().enumerate() {
            let y = z + high * dz;
            let o = 1.6 + 0.5 * k as f64;
            let p = |u: f64, z: f64| w.at(side, u, o, z);
            quad_pts(b, p(u - half - 2.0, y - lean), p(u + half + 2.0, y + lean), p(u + half + 2.0, y + lean + high * 0.2), p(u - half - 2.0, y - lean + high * 0.2), w.at(side, u, o - 10.0, y), plank.scaled(1.0 - 0.12 * k as f32));
        }
    }
    b.grain = was;
}

// What is left of posters: torn paper on paper.
pub(crate) fn posters(b: &mut Batch, w: &Walls, pal: &Pal, s: &HouseSpec, side: usize, u: f64, z: f64) {
    if pal.upkeep == upkeep::KEPT {
        return;
    }
    b.mat = MAT_PLAIN;
    let p = |u: f64, z: f64, o: f64| w.at(side, u, o, z);
    let paper: [u32; 3] = [0x9c9582, 0x857264, 0x747a72];
    for k in 0..3 {
        let t = chance(s, 0, 30.0 + k as f64, 7509);
        let (du, dz) = ([-4.0, 3.0, -1.0][k], [1.0, 4.0, -5.0][k]);
        let o = 0.5 + 0.3 * k as f64;
        let (x, y) = (u + du, z + dz);
        // (one torn off at a slant, one with a corner gone)
        let top = if k == 1 { y + 7.0 + 4.0 * t } else { y + 17.0 - 3.0 * t };
        quad_pts(b, p(x - 6.0, y + 2.0 * t, o), p(x + 5.0, y + 5.0 * (1.0 - t), o), p(x + 6.0, top, o), p(x - 6.0, y + 13.0 + 3.0 * t + if k == 2 { -7.0 } else { 0.0 }, o), p(x, y, o - 10.0), pal.hex(paper[k]));
    }
}

// What the closed house and the open one of a shop, a cafe or a station have over their walls (premises::exterior is the plain look's).
pub(crate) fn front(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let w = Walls::of(fr, s);
    let a = s.shift;
    let (a0, a1) = (w.a[0], w.a[1]);
    let (f0, f1) = (w.f[0], w.f[1]);
    let roof = s.top();
    let col = accent(pal, s.civic);
    let was = b.grain;
    b.grain = GRAIN_NONE;
    b.mat = MAT_SHINGLE;
    fr.cuboid(b, a0 + 1.0, a1 - 1.0, f0 + 1.0, f1 - 1.0, roof, roof + 4.0, pal.roofs[s.ri]);
    roof_edge(b, fr, pal, s, MAT_PLASTER, premises::wall_colour(pal, s), 19.5);
    let low = s.base + premises::fascia(s.civic);
    let word: &[usize] = if s.civic == SHOP { &[0, 4, 1, 19, 20, 12, 13, 21] } else if s.civic == DINER { &[12, 3, 22, 23] } else { &FUEL_WORD };
    let step = 4.2;
    let half = word_width(word) * step * 0.5 + 8.0;
    let mat = if s.civic == DINER { MAT_SIDING } else if s.civic == SHOP { MAT_TILE } else { MAT_CONCRETE };
    fascia(b, &w, pal, s, a0 - 1.0, a1 + 1.0, low, low + 31.0, 4.0, [a - half, a + half], mat, col);
    let ground = s.base + GROUND_UP;
    if s.civic != FUEL {
        awning(b, fr, pal, s, ground + 82.0, col, s.civic == DINER);
    }
    if near {
        // the sign's board, and its letters
        let back = col.scaled(0.62);
        let was = weather(b, MAT_CONCRETE, low - 120.0);
        fr.cuboid(b, a - half, a + half, f1 - 6.0, f1 + 9.0, low + 0.5, low + 30.5, back);
        b.grain = was;
        b.mat = MAT_PLAIN;
        worn_letters(b, fr, pal, s, word, a, f1 + 9.0, low + 0.5, step, back);
        pipe(b, &w, pal, 1, a0 + 9.0, s.base, roof + 17.0);
        if s.civic != FUEL {
            pipe(b, &w, pal, 0, a1 - 7.0, s.base, low - 1.0);
            meter(b, &w, pal, 0, a0 + 17.0, ground + 36.0);
            posters(b, &w, pal, s, 0, a + 44.0, ground + 30.0);
            posters(b, &w, pal, s, 0, a - 44.0, ground + 26.0);
        } else {
            meter(b, &w, pal, 2, f0 + s.d * 0.7, ground + 36.0);
        }
        let blind = if s.civic == DINER { a0 + s.w * 0.13 } else if s.civic == SHOP { a0 + s.w * 0.80 } else { a0 + s.w * 0.70 };
        blocked(b, &w, pal, 1, blind, ground + 36.0, 22.0, 34.0, s.civic != FUEL);
        patch(b, &w, pal, 1, if s.civic == SHOP { a0 + s.w * 0.64 } else { a0 + s.w * 0.62 }, ground + 14.0);
        patch(b, &w, pal, 3, f0 + 34.0, ground + 4.0);
    }
    b.grain = was;
    b.mat = MAT_PLAIN;
}

// A gutter of tin under the eaves of a pitched roof whose ridge runs from front to back, and a pipe down each side near the back. `low` is
// the height of the eaves' underside, `over` how far they stand past the walls.
pub(crate) fn gutters(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, low: f64, over: f64) {
    let w = Walls::of(fr, s);
    let tin = roompaint::tin(pal);
    b.mat = MAT_PLAIN;
    let (lo, hi) = (w.f[0] - 16.0, w.f[1] + 16.0);
    for side in 2..4 {
        w.block(b, side, [lo, hi], [over + 0.8, over + 5.4], [low - 2.8, low + 1.6], tin);
        let u = w.f[0] + 14.0;
        w.rib(b, side, [u - 1.8, u + 1.8], [s.base, low - 12.0], 5.0, [true, true, false, false], tin);
        let p = |u: f64, o: f64, z: f64| w.at(side, u, o, z);
        quad_pts(b, p(u - 1.8, 5.0, low - 12.0), p(u + 1.8, 5.0, low - 12.0), p(u + 1.8, over + 2.0, low - 2.8), p(u - 1.8, over + 2.0, low - 2.8), p(u, 1.0, low), tin);
    }
}

// The same for a word of cyrillic.rs on an upright face that looks along `n`, its middle at `origin`, `high` units tall.
pub(crate) fn worn_word(b: &mut Batch, pal: &Pal, s: &HouseSpec, origin: Vec3, n: Vec3, ids: &[u8], high: f64, col: Color) {
    let right = Vec3::new(n.z, 0.0, -n.x);
    let up = Vec3::new(0.0, 1.0, 0.0);
    let cell = high as f32 * 0.01;
    let count = ids.len();
    let advance = cell * 0.56 * 1.34;
    let total = count as f32 * advance - cell * 0.56 * 0.34;
    let crooked = if upkeep::left(pal) { (chance(s, 0, 8.0, 7511) * count as f64) as usize % count } else { count };
    for k in 0..count {
        let mid = origin + right * (-0.5 * total + k as f32 * advance + cell * 0.28);
        // (the crooked one stands a little proud: it may lie across a neighbour)
        let mid = if k == crooked { mid + n * 0.004 } else { mid };
        let from = b.positions.len();
        crate::cyrillic::add_text(b, mid, right, up, n, &ids[k..k + 1], 1000.0, cell, high as f32 * 0.0008, col.scaled(if (k * 3 + crooked) % 4 == 0 { 0.82 } else { 1.0 }));
        if k == crooked && count > 1 {
            let angle = if chance(s, 0, 9.0, 7512) < 0.5 { 0.10 } else { -0.10 };
            tilt(b, from, mid + up * (cell * 0.4), right, angle, high * 0.10);
        }
    }
}

// Weathered grey boards: the edges of the pitched roofs of barn, lodge and the port's houses.
pub(crate) fn eaves(pal: &Pal) -> Color {
    pal.hex(0x837c6e)
}
