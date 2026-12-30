// oldshelves - what stands on the shelves of the richer look (docs/design/props.md): books one by one, each with its rounded back, its
// boards, its leaves and the printing on it; and in shops, stores, workshops, laboratories and offices the things that belong there.
//
// The boards and the rows are furniture.rs's (`books` gives the rows): loot lies beside a row, so everything keeps to the room of its row.
// u across the front, w from the back to the front, h up, as in oldfurniture.rs.
//
// All that is dear: a shelf of books has 2,300 triangles, a shop's 5,000. So a chunk's mesh has the boards and `rough` goods, a tenth of that, and what
// is near the camera gets the real ones as a mesh of its own (closeups.rs). The rough ones stay where they are when the real ones come: they
// lie INSIDE them, each in its own (a block of books in the books, a post in a tin), so nothing has to be taken away. For that both must draw the
// same rolls: a branch for `rough` may leave out triangles, never a roll that something after it needs. `furnishcheck forms` holds them to it.

use fang::batch::{Batch, MAT_PLAIN};
use fang::color::Color;
use fang::math::{cos, sin};
use worldgen::hash::mix;

use crate::furniture::{books, shelves, Book, Form, Kit, Paints};
use crate::gfx::Pal;
use crate::mats::{MAT_CLOTH, MAT_ENAMEL, MAT_GLASS, MAT_WOOD};
use crate::oldfurniture::{here, stock};
use crate::roomuse;
use crate::solids::{face, loft, shell, Here, TAU};

// The rolls for one row: from 0 to 1, each drawn after the other.
struct Rolls {
    key: u32,
    n: u32,
}

impl Rolls {
    fn new(key: u32) -> Rolls {
        Rolls { key: key, n: 0 }
    }

    fn next(&mut self) -> f64 {
        self.n += 1;
        (mix(self.key, self.n) >> 8) as f64 / 16777216.0
    }

    fn between(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next()
    }

    fn of(&mut self, n: usize) -> usize {
        ((self.next() * n as f64) as usize).min(n - 1)
    }
}

// A row's room: from u0 to u1 along the shelf, w0 (the back) to w1, and how high.
#[derive(Clone, Copy)]
struct Cell {
    u0: f64,
    u1: f64,
    w0: f64,
    w1: f64,
    tall: f64,
}

impl Cell {
    fn wide(&self) -> f64 {
        self.u1 - self.u0
    }

    fn deep(&self) -> f64 {
        self.w1 - self.w0
    }
}

// ---- rough shapes ------------------------------------------------------------------------------------------------------------

// An upright through rings (radius, height), closed on top, open below. A round thing of ten sides has room for one of 0.95 of its radius.
fn post(q: &Here, b: &mut Batch, u: f64, w: f64, outline: &[(f64, f64)], sides: usize, col: Color) {
    q.lathe(b, u, w, outline, sides, col);
}

// A patch looking to the front at depth w.
fn front(q: &Here, b: &mut Batch, u0: f64, u1: f64, w: f64, h0: f64, h1: f64, col: Color) {
    q.plate(b, u0, u1, w, h0, h1, 1.0, col);
}

// One at u that looks along the shelf, to the side `out`.
fn side(q: &Here, b: &mut Batch, u: f64, w0: f64, w1: f64, h0: f64, h1: f64, out: f64, col: Color) {
    face(b, [q.at(u, w0, h0), q.at(u, w1, h0), q.at(u, w1, h1), q.at(u, w0, h1)], q.at(u - out, w0, h0), col);
}

// And one that looks up.
fn lid(q: &Here, b: &mut Batch, u0: f64, u1: f64, w0: f64, w1: f64, h: f64, col: Color) {
    face(b, [q.at(u0, w0, h), q.at(u1, w0, h), q.at(u1, w1, h), q.at(u0, w1, h)], q.at(u0, w0, h - 1.0), col);
}

// Front and both ends of something against the back of its shelf.
fn slab(q: &Here, b: &mut Batch, u0: f64, u1: f64, w0: f64, w1: f64, h0: f64, h1: f64, col: Color) {
    front(q, b, u0, u1, w1, h0, h1, col);
    side(q, b, u0, w0, w1, h0, h1, -1.0, col.scaled(0.9));
    side(q, b, u1, w0, w1, h0, h1, 1.0, col.scaled(0.9));
}

// ---- books -----------------------------------------------------------------------------------------------------------------

const CLOTHS: [u32; 12] = [0x5e2f2a, 0x2f3d4c, 0x3c4a38, 0x7a6238, 0x4a3a30, 0x7d7460, 0x33302e, 0x456064, 0x6d4430, 0x8c8468, 0x553a48, 0x5d6650];
const GILT: u32 = 0xa89058;
const PALE: u32 = 0xb0a688;

// How a book is bound: its cloth, its printing, and which of the ways of printing a back it has.
#[derive(Clone, Copy)]
pub(crate) struct Binding {
    pub(crate) cloth: Color,
    pub(crate) ink: Color,
    pub(crate) way: usize,
}

fn binding(pal: &Pal, r: &mut Rolls) -> Binding {
    let at = r.of(CLOTHS.len());
    let cloth = pal.hex(CLOTHS[at]).scaled(r.between(0.85, 1.12) as f32);
    let light = at == 5 || at == 9 || at == 3;
    let ink = if light { pal.hex(0x3a2f28) } else { pal.hex(if r.next() < 0.6 { GILT } else { PALE }) };
    Binding { cloth: cloth, ink: ink, way: r.of(6) }
}

// A book standing at `h` (its lower left corner at the back of the shelf), t thick, `deep` deep and `tall` high, its back to the front.
pub(crate) fn book(h: &Here, b: &mut Batch, t: f64, deep: f64, tall: f64, q: &Binding, paper: Color) {
    let bow = (t * 0.28).min(0.4);
    let edge = 0.14f64.min(t * 0.2);
    let mid = h.at(t * 0.5, deep * 0.5, tall * 0.5);
    // the two boards, the leaves between them a little lower, and the back in three faces
    let side = q.cloth.scaled(0.9);
    face(b, [h.at(0.0, 0.0, 0.0), h.at(0.0, deep - bow, 0.0), h.at(0.0, deep - bow, tall), h.at(0.0, 0.0, tall)], mid, side);
    face(b, [h.at(t, 0.0, 0.0), h.at(t, deep - bow, 0.0), h.at(t, deep - bow, tall), h.at(t, 0.0, tall)], mid, side);
    let leaves = tall - 0.16;
    face(b, [h.at(edge, 0.0, leaves), h.at(t - edge, 0.0, leaves), h.at(t - edge, deep - bow, leaves), h.at(edge, deep - bow, leaves)], mid, paper);
    for (u0, u1) in [(0.0, edge), (t - edge, t)] {
        face(b, [h.at(u0, 0.0, tall), h.at(u1, 0.0, tall), h.at(u1, deep - bow, tall), h.at(u0, deep - bow, tall)], mid, q.cloth);
    }
    let out = [(0.0, 0.0), (0.24, 0.92), (0.76, 0.92), (1.0, 0.0)];
    let spine = |i: usize, lift: f64, at: f64| h.at(out[i].0 * t, deep - bow + bow * out[i].1 + lift, at);
    let shade = [0.9f32, 1.04, 0.9];
    for i in 0..3 {
        face(b, [spine(i, 0.0, 0.0), spine(i + 1, 0.0, 0.0), spine(i + 1, 0.0, tall), spine(i, 0.0, tall)], mid, q.cloth.scaled(shade[i]));
    }
    let cap = h.at(t * 0.5, deep, 0.0);
    face(b, [spine(0, 0.0, tall), spine(1, 0.0, tall), spine(2, 0.0, tall), spine(3, 0.0, tall)], cap, q.cloth.scaled(0.8));
    // the printing: bands round the back, a label, and the words of a title
    let mut band = |from: f64, to: f64, col: Color| {
        for i in 0..3 {
            face(b, [spine(i, 0.17, from), spine(i + 1, 0.17, from), spine(i + 1, 0.17, to), spine(i, 0.17, to)], mid, col);
        }
    };
    let label = q.way == 2 || q.way == 4;
    match q.way {
        0 => {
            band(tall * 0.88, tall * 0.905, q.ink);
            band(tall * 0.12, tall * 0.145, q.ink);
        }
        1 => {
            for at in [0.2, 0.4, 0.72, 0.9] {
                band(tall * at, tall * at + 0.16, q.ink);
            }
        }
        2 => band(tall * 0.56, tall * 0.84, q.cloth.scaled(0.55)),
        3 => band(tall * 0.0, tall * 0.2, q.cloth.scaled(0.6)),
        4 => band(tall * 0.6, tall * 0.86, Color::rgb(168, 158, 130)),
        _ => {}
    }
    let ink = if q.way == 4 { Color::rgb(66, 52, 44) } else { q.ink };
    let mut words = |u0: f64, u1: f64, h0: f64, h1: f64| {
        let lift = deep - bow * 0.08 + 0.3;
        face(b, [h.at(u0, lift, h0), h.at(u1, lift, h0), h.at(u1, lift, h1), h.at(u0, lift, h1)], mid, ink);
    };
    if t > 1.35 || label {
        // set across, line under line
        for (i, long) in [(0.8, 0.52), (0.735, 0.38), (0.67, 0.46)] {
            words(t * (0.5 - long * 0.5), t * (0.5 + long * 0.5), tall * i - 0.13, tall * i + 0.13);
        }
        words(t * 0.4, t * 0.6, tall * 0.06, tall * 0.06 + 0.3);
    } else {
        // set along the back: the author's name, and the title
        words(t * 0.36, t * 0.64, tall * 0.62, tall * 0.8);
        words(t * 0.33, t * 0.6, tall * 0.28, tall * 0.44);
        words(t * 0.33, t * 0.6, tall * 0.47, tall * 0.56);
    }
}

// The colour of a book's back from afar, its label and bands in it.
fn from_afar(q: &Binding) -> Color {
    match q.way {
        2 => q.cloth.scaled(0.85),
        3 => q.cloth.scaled(0.9),
        4 => q.cloth.scaled(0.95).mix(Color::rgb(168, 158, 130), 0.26),
        _ => q.cloth.scaled(0.95).mix(q.ink, 0.05),
    }
}

// Rough books side by side: the backs of two or so of them as one patch, as low and as far back as the least of them.
struct Backs {
    u0: f64,
    u1: f64,
    tall: f64,
    deep: f64,
    sum: [f64; 3],
}

const BACKS: f64 = 2.0; // so wide is a patch at the least
const IN_BOOK: f64 = 0.5; // behind the foremost of a rounded back, and
const UNDER_BOOK: f64 = 0.3; // under the boards' upper edge

impl Backs {
    fn new(u: f64) -> Backs {
        Backs { u0: u, u1: u, tall: 1.0e9, deep: 1.0e9, sum: [0.0; 3] }
    }

    fn add(&mut self, t: f64, tall: f64, deep: f64, q: &Binding) {
        let col = from_afar(q);
        self.u1 += t;
        self.tall = self.tall.min(tall);
        self.deep = self.deep.min(deep);
        self.sum = [self.sum[0] + col.r as f64 * t, self.sum[1] + col.g as f64 * t, self.sum[2] + col.b as f64 * t];
    }

    fn wide(&self) -> f64 {
        self.u1 - self.u0
    }

    // Draws them, with the ends of the row where they are one.
    fn draw(&self, h: &Here, b: &mut Batch, c: &Cell, first: bool, last: bool) {
        let f = 1.0 / self.wide().max(0.01);
        let col = Color::rgb((self.sum[0] * f).min(255.0) as u8, (self.sum[1] * f).min(255.0) as u8, (self.sum[2] * f).min(255.0) as u8);
        let (w1, top) = (c.w0 + self.deep - IN_BOOK, self.tall - UNDER_BOOK);
        let (u0, u1) = (self.u0 + if first { 0.1 } else { 0.0 }, self.u1 - if last { 0.1 } else { 0.0 });
        front(h, b, u0, u1, w1, 0.0, top, col);
        if first {
            side(h, b, u0, c.w0, w1, 0.0, top, -1.0, col.scaled(0.9));
        }
        if last {
            side(h, b, u1, c.w0, w1, 0.0, top, 1.0, col.scaled(0.9));
        }
    }
}

// Books side by side from u0 up to u1; `lean`: and one that leans against the last.
fn standing(h: &Here, b: &mut Batch, pal: &Pal, c: &Cell, from: f64, r: &mut Rolls, lean: bool, rough: bool) {
    let mut u = from;
    let end = c.u1 - if lean { 2.6 } else { 0.0 };
    let mut last = 0.0;
    let mut backs = Backs::new(u);
    while u < end - 0.5 {
        let t = r.between(0.75, 1.95).min(end - u);
        let tall = c.tall * r.between(0.72, 1.0);
        let deep = c.deep() - r.between(0.0, 1.3);
        let q = binding(pal, r);
        let paper = leaves(pal, r);
        if rough {
            backs.add(t + 0.03, tall, deep, &q);
        } else {
            book(&h.moved(u, c.w0, 0.0, 0.0), b, t, deep, tall, &q, paper);
        }
        u += t + 0.03;
        last = tall;
        if rough && (backs.wide() >= BACKS || u >= end - 0.5) {
            backs.draw(h, b, c, backs.u0 == from, u >= end - 0.5);
            backs = Backs::new(u);
        }
    }
    if lean && last > 0.0 {
        // (it stands on its left lower edge, and its left upper one is at the book beside it)
        let t = r.between(0.8, 1.3);
        let tall = (c.tall * r.between(0.72, 0.9)).min(last * 0.98);
        let by = ((c.u1 - u - t) / tall).max(0.05).min(0.24);
        let q = binding(pal, r);
        let at = h.moved(u + tall * by + 0.05, c.w0, 0.0, 0.0).tipped(-by);
        let paper = leaves(pal, r);
        if rough {
            let col = from_afar(&q);
            front(&at, b, 0.1, t - 0.1, c.deep() - 0.9 - IN_BOOK, 0.1, tall - UNDER_BOOK, col);
            side(&at, b, t - 0.1, 0.0, c.deep() - 0.9 - IN_BOOK, 0.1, tall - UNDER_BOOK, 1.0, col.scaled(0.9));
        } else {
            book(&at, b, t, c.deep() - 0.9, tall, &q, paper);
        }
    }
}

fn leaves(pal: &Pal, r: &mut Rolls) -> Color {
    pal.hex([0xa99d7c, 0x9c9070, 0xb0a68a][r.of(3)])
}

// Volumes of one work: the same cloth and height, a number on each.
fn volumes(h: &Here, b: &mut Batch, pal: &Pal, c: &Cell, r: &mut Rolls, rough: bool) {
    let mut q = binding(pal, r);
    q.way = [1, 2, 4][r.of(3)];
    let t = r.between(1.25, 1.75);
    let n = (c.wide() / (t + 0.03)).floor().max(1.0) as usize;
    let missing = if r.next() < 0.5 { r.of(n) } else { n };
    let paper = leaves(pal, r);
    if rough {
        // (one patch, or one on either side of the gap)
        let gap = if n > 3 { missing } else { n };
        for (i, j) in [(0, gap), (gap + 1, n)] {
            if i < j {
                let at = |k: usize| c.u0 + (t + 0.03) * k as f64;
                slab(h, b, at(i) + 0.1, at(j) - 0.13, c.w0, c.w0 + c.deep() - 0.65 - IN_BOOK, 0.0, c.tall * 0.94 - UNDER_BOOK, from_afar(&q));
            }
        }
        return;
    }
    for i in 0..n {
        if i == missing && n > 3 {
            continue;
        }
        let pushed = r.between(0.0, 0.35);
        book(&h.moved(c.u0 + (t + 0.03) * i as f64, c.w0, 0.0, 0.0), b, t, c.deep() - 0.3 - pushed, c.tall * 0.94, &q, paper);
    }
}

// Books lying on one another, their backs to the front; gives the height of the pile.
fn piled(h: &Here, b: &mut Batch, pal: &Pal, c: &Cell, r: &mut Rolls, rough: bool) -> f64 {
    let mut z = 0.0;
    let n = 3 + r.of(3);
    let mut long = c.wide().min(8.5);
    for _ in 0..n {
        let t = r.between(0.8, 1.5);
        if z + t > c.tall {
            break;
        }
        let q = binding(pal, r);
        let turn = r.between(-0.05, 0.05);
        // laid on its side: its height runs along the shelf
        let at = h.moved(c.u0 + (c.wide() - long) * 0.5, c.w0 + 0.3, z, turn);
        let lying = Here { origin: at.at(0.0, 0.0, t), u: at.up * -1.0, w: at.w, up: at.u };
        let deep = c.deep() - r.between(0.8, 1.6);
        let paper = leaves(pal, r);
        if rough {
            // (nothing at its lower end, as the book itself: that would be seen through it)
            let (u1, w1, col) = (long - UNDER_BOOK, deep - IN_BOOK, from_afar(&q));
            front(&at, b, 0.1, u1, w1, 0.05, t - 0.05, col);
            side(&at, b, u1, 0.0, w1, 0.05, t - 0.05, 1.0, col.scaled(0.9));
            lid(&at, b, 0.1, u1, 0.0, w1, t - 0.05, col.scaled(0.95));
        } else {
            book(&lying, b, t, deep, long, &q, paper);
        }
        z += t + 0.03;
        long *= r.between(0.88, 0.98);
    }
    z
}

// What people keep among their books, in the middle of `c` on height z.
fn keepsake(h: &Here, b: &mut Batch, pal: &Pal, c: &Cell, z: f64, r: &mut Rolls, rough: bool) {
    let (u, w) = ((c.u0 + c.u1) * 0.5, (c.w0 + c.w1) * 0.5 + 0.8);
    let room = c.tall - z;
    let kind = if room < 4.0 { 0 } else { r.of(4) };
    b.mat = MAT_ENAMEL;
    if kind == 0 {
        // an alarm clock on two feet
        let q = h.moved(u, w, z, r.between(-0.3, 0.3));
        let ring = |rad: f64, d: f64| round(&q, 0.0, 2.0, rad, d, 12);
        let case = pal.hex([0x5d6b60, 0x7a4a3c, 0x8b8878][r.of(3)]);
        if rough {
            q.block(b, -1.05, 1.05, -0.45, 0.45, 0.95, 3.05, case.mix(pal.hex(0xb4ad96), 0.5));
            b.mat = MAT_PLAIN;
            return;
        }
        shell(b, &vec![ring(1.5, -0.8), ring(1.7, -0.5), ring(1.7, 0.6), ring(1.5, 0.75)], true, false, case);
        loft(b, &vec![ring(1.5, 0.6), ring(1.48, 0.66)], true, pal.hex(0xb4ad96));
        b.mat = MAT_PLAIN;
        let black = pal.hex(0x2c2a28);
        q.block(b, -0.08, 0.08, 0.68, 0.74, 2.0, 3.1, black);
        q.block(b, 0.0, 0.8, 0.68, 0.76, 1.94, 2.08, black);
        for s in [-1.0, 1.0] {
            q.bar(b, &[[s * 0.8, 0.0, 0.75], [s * 1.2, 0.0, 0.0]], 0.16, 4, black);
        }
    } else if kind == 1 {
        // a photograph in a frame, leaning back
        let q = h.moved(u, w - 0.6, z, r.between(-0.25, 0.25));
        let f = Here { origin: q.origin, u: q.w * -1.0, w: q.u, up: q.up }.tipped(0.2);
        b.mat = MAT_WOOD;
        if rough {
            f.block(b, -0.1, 0.1, -2.0, 2.0, 0.1, 5.3, pal.hex(0x7c7159));
            b.mat = MAT_PLAIN;
            return;
        }
        f.block(b, -0.15, 0.15, -2.1, 2.1, 0.0, 5.4, pal.hex(0x5a4230));
        b.mat = MAT_PLAIN;
        f.block(b, -0.24, -0.15, -1.7, 1.7, 0.4, 5.0, pal.hex(0xa79f86));
        f.block(b, -0.3, -0.24, -1.2, 1.2, 1.0, 4.4, pal.hex(0x6b6354));
        // (who is on it)
        f.block(b, -0.36, -0.3, -0.75, 0.75, 1.0, 2.5, pal.hex(0x3c3832));
        f.block(b, -0.36, -0.3, -0.38, 0.38, 2.6, 3.7, pal.hex(0xa09379));
    } else if kind == 2 {
        // a vase of cut glass colour
        let col = pal.hex([0x4a6468, 0x74402f, 0x8a7a4a][r.of(3)]);
        if rough {
            post(&h.moved(u, w, z, 0.0), b, 0.0, 0.0, &[(0.85, 0.05), (1.45, 1.7), (1.4, 2.6), (0.55, 3.8)], 5, col);
            b.mat = MAT_PLAIN;
            return;
        }
        h.moved(u, w, z, 0.0).lathe(b, 0.0, 0.0, &[(1.0, 0.0), (1.1, 0.3), (1.7, 1.6), (1.6, 2.6), (0.7, 3.8), (0.95, 4.6), (0.8, 4.6)], 10, col);
    } else {
        // a wooden doll, painted
        let q = h.moved(u, w, z, r.between(-0.4, 0.4));
        let coat = pal.hex([0x8a3a30, 0x3f5c56, 0x9a7a38][r.of(3)]);
        if rough {
            post(&q, b, 0.0, 0.0, &[(0.9, 0.05), (1.3, 0.8), (1.3, 1.7), (0.8, 2.9), (0.6, 4.0)], 5, coat);
            b.mat = MAT_PLAIN;
            return;
        }
        q.lathe(b, 0.0, 0.0, &[(1.0, 0.0), (1.45, 0.7), (1.5, 1.7), (1.0, 2.9)], 10, coat);
        q.lathe(b, 0.0, 0.0, &[(0.95, 2.8), (1.05, 3.4), (0.75, 4.1), (0.2, 4.4)], 10, coat.scaled(0.7));
        b.mat = MAT_PLAIN;
        loft(b, &vec![round(&q, 0.0, 3.4, 0.62, 0.8, 8), round(&q, 0.0, 3.4, 0.55, 1.02, 8)], true, pal.hex(0xb5987a));
        loft(b, &vec![round(&q, 0.0, 1.5, 0.75, 1.2, 8), round(&q, 0.0, 1.5, 0.65, 1.52, 8)], true, pal.hex(0xa8986c));
    }
    b.mat = MAT_PLAIN;
}

// A ring about the line through (u, h) from the back to the front, at depth w.
fn round(q: &Here, u: f64, h: f64, r: f64, w: f64, sides: usize) -> Vec<fang::math::Vec3> {
    let mut out = Vec::new();
    for k in 0..sides {
        let t = (k as f32 + 0.5) * (TAU / sides as f32);
        out.push(q.at(u + r * cos(t) as f64, w, h + r * sin(t) as f64));
    }
    out
}

// The boards of a shelf unit. `open`: a rack without a back. `lean`: without the faces that lie against another board.
fn frame(k: &Kit, b: &mut Batch, h: &Here, mat: u8, body: Color, back: Color, top: Color, open: bool, lean: bool) {
    let (hw, hd) = (k.w * 0.5, k.d * 0.5);
    let under = k.h - 1.8;
    b.mat = mat;
    if open {
        // four angle irons, and two braces across the back
        for s in [-1.0, 1.0] {
            for w in [-hd, hd - 1.3] {
                let (u0, u1) = if s < 0.0 { (-hw, -hw + 1.3) } else { (hw - 1.3, hw) };
                h.stump(b, u0, u1, w, w + 1.3, 0.0, under, body);
            }
        }
        for i in 0..2 {
            let (a, e) = if i == 0 { (-hw + 1.0, hw - 1.0) } else { (hw - 1.0, -hw + 1.0) };
            let w = -hd + 0.3 + 0.3 * i as f64;
            h.board(b, [a, w, 2.0], [e, w, under - 1.0], [0.0, 0.0, 0.6], 0.08, back);
        }
    } else {
        for (u0, u1) in [(-hw, -hw + 1.8), (hw - 1.8, hw)] {
            if lean {
                front(h, b, u0, u1, hd, 0.0, under, body);
                side(h, b, u0, -hd, hd, 0.0, under, -1.0, body);
                side(h, b, u1, -hd, hd, 0.0, under, 1.0, body);
                h.plate(b, u0, u1, -hd, 0.0, under, -1.0, body);
            } else {
                h.stump(b, u0, u1, -hd, hd, 0.0, under, body);
            }
        }
        h.plate(b, -hw + 1.8, hw - 1.8, -hd + 1.2, 0.0, under, 1.0, back);
        h.plate(b, -hw + 1.8, hw - 1.8, -hd + 0.1, 0.0, under, -1.0, back);
    }
    let count = shelves(k.h);
    let step = (k.h - 2.0) / count as f64;
    let (in0, w0) = if open { (hw - 1.4, -hd + 0.9) } else { (hw - 1.8, -hd + 1.2) };
    for s in 0..count {
        let h0 = s as f64 * step;
        if s == 0 && !open {
            // the plinth under the lowest
            h.plate(b, -in0, in0, hd - 0.9, 0.0, 0.9, 1.0, body.scaled(0.7));
        }
        if lean && !open {
            // (its back is at the unit's, its ends are at the sides)
            let col = body.scaled(1.04);
            front(h, b, -in0, in0, hd - 0.3, h0 + 0.8, h0 + 1.6, col);
            lid(h, b, -in0, in0, w0, hd - 0.3, h0 + 1.6, col);
            if s > 0 {
                face(b, [h.at(-in0, w0, h0 + 0.8), h.at(in0, w0, h0 + 0.8), h.at(in0, hd - 0.3, h0 + 0.8), h.at(-in0, hd - 0.3, h0 + 0.8)], h.at(0.0, 0.0, h0 + 1.6), col);
            }
        } else {
            h.block(b, -in0, in0, w0, hd - 0.3, h0 + 0.8, h0 + 1.6, body.scaled(1.04));
        }
    }
    h.block(b, -hw, hw, -hd, hd, under, k.h, top);
    b.mat = MAT_PLAIN;
}

pub(crate) fn bookshelf(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, tint: u32, form: Form) {
    let h = here(k);
    let hd = k.d * 0.5;
    let rough = form == Form::Body;
    if form != Form::Goods {
        frame(k, b, &h, MAT_WOOD, c.wood, c.wood_dark, c.wood_dark, false, rough);
    }
    let step = (k.h - 2.0) / shelves(k.h) as f64;
    let mut rows: Vec<Book> = Vec::new();
    books(k.w, k.h, tint, &mut rows);
    for i in 0..rows.len() {
        let q = rows[i];
        let mut r = Rolls::new(mix(tint, 100u32.wrapping_add(i as u32)));
        let on = h.moved(0.0, 0.0, q.shelf as f64 * step + 1.6, 0.0);
        let cell = Cell { u0: q.u0, u1: q.u1, w0: -hd + 1.5, w1: hd - q.deep, tall: q.tall };
        b.mat = MAT_PLAIN;
        let way = if cell.wide() < 5.0 { 0 } else { r.of(9) };
        match way {
            0 | 1 | 2 => standing(&on, b, pal, &cell, cell.u0, &mut r, false, rough),
            3 | 4 => standing(&on, b, pal, &cell, cell.u0, &mut r, true, rough),
            5 | 6 => volumes(&on, b, pal, &cell, &mut r, rough),
            7 => {
                let z = piled(&on, b, pal, &cell, &mut r, rough);
                if cell.tall - z > 3.8 {
                    keepsake(&on, b, pal, &cell, z, &mut r, rough);
                }
            }
            _ => {
                // half a row, and something in the rest of it
                let mut left = cell;
                left.u1 = cell.u1 - 4.6;
                let mut right = cell;
                right.u0 = left.u1;
                standing(&on, b, pal, &left, left.u0, &mut r, false, rough);
                keepsake(&on, b, pal, &right, 0.0, &mut r, rough);
            }
        }
    }
}

// ---- goods -----------------------------------------------------------------------------------------------------------------

// A tin with its label and rims.
fn tin(q: &Here, b: &mut Batch, u: f64, w: f64, z: f64, r: f64, tall: f64, label: Color, steel: Color, rough: bool) {
    if rough {
        b.mat = MAT_PLAIN;
        post(q, b, u, w, &[(r * 0.88, z + 0.05), (r * 0.88, z + tall - 0.3)], 6, label.mix(Color::rgb(180, 170, 140), 0.2).mix(steel, 0.1));
        return;
    }
    b.mat = MAT_ENAMEL;
    q.lathe(b, u, w, &[(r, z), (r, z + 0.2), (r * 0.94, z + 0.3), (r * 0.94, z + tall - 0.3), (r, z + tall - 0.2), (r, z + tall), (r * 0.86, z + tall), (r * 0.84, z + tall - 0.18)], 10, steel);
    b.mat = MAT_PLAIN;
    q.lathe(b, u, w, &[(r * 0.97, z + 0.34), (r * 0.97, z + tall - 0.34), (r * 0.9, z + tall - 0.34)], 10, label);
    q.lathe(b, u, w, &[(r * 1.0, z + tall * 0.36), (r * 1.0, z + tall * 0.6), (r * 0.9, z + tall * 0.6)], 10, label.mix(Color::rgb(180, 170, 140), 0.75));
}

// A bottle: its glass, its label, its stopper.
fn bottle(q: &Here, b: &mut Batch, u: f64, w: f64, r: f64, tall: f64, glass: Color, cork: Color, label: Option<Color>, rough: bool) {
    b.mat = MAT_GLASS;
    let neck = r * 0.36;
    if rough {
        if let Some(col) = label {
            // (the glass over the label and under it is the label's too: from afar a paler foot)
            b.mat = MAT_PLAIN;
            post(q, b, u, w, &[(r * 0.86, 0.05), (r * 0.9, tall * 0.5)], 6, col.mix(glass, 0.35));
            b.mat = MAT_GLASS;
            post(q, b, u, w, &[(r * 0.8, tall * 0.5), (r * 0.7, tall * 0.68), (neck * 0.85, tall * 0.78), (neck * 0.85, tall * 0.98)], 5, glass);
        } else {
            post(q, b, u, w, &[(r * 0.86, 0.05), (r * 0.9, tall * 0.57), (r * 0.7, tall * 0.68), (neck * 0.85, tall * 0.78), (neck * 0.85, tall * 0.98)], 5, glass);
        }
        return;
    }
    q.lathe(b, u, w, &[(r * 0.92, 0.0), (r, 0.25), (r, tall * 0.58), (r * 0.8, tall * 0.68), (neck, tall * 0.78), (neck, tall * 0.93), (neck * 1.25, tall * 0.94), (neck * 1.25, tall * 0.97)], 10, glass);
    b.mat = MAT_PLAIN;
    q.lathe(b, u, w, &[(neck * 0.9, tall * 0.95), (neck, tall), (neck * 0.7, tall)], 8, cork);
    if let Some(col) = label {
        q.lathe(b, u, w, &[(r * 1.03, tall * 0.16), (r * 1.03, tall * 0.46), (r * 0.9, tall * 0.46)], 10, col);
        q.lathe(b, u, w, &[(r * 1.06, tall * 0.32), (r * 1.06, tall * 0.37), (r * 0.9, tall * 0.37)], 10, col.scaled(0.45));
    }
}

// A preserving jar with what is in it and its lid.
fn jar(q: &Here, b: &mut Batch, u: f64, w: f64, r: f64, tall: f64, inside: Color, cover: Color, rough: bool) {
    b.mat = MAT_GLASS;
    if rough {
        post(q, b, u, w, &[(r * 0.84, 0.05), (r * 0.9, tall * 0.69)], 6, inside);
        b.mat = MAT_ENAMEL;
        post(q, b, u, w, &[(r * 0.62, tall * 0.69), (r * 0.62, tall * 0.97)], 5, cover);
        return;
    }
    q.lathe(b, u, w, &[(r * 0.9, 0.0), (r, 0.3), (r, tall * 0.7), (r * 0.72, tall * 0.84)], 10, inside);
    b.mat = MAT_ENAMEL;
    q.lathe(b, u, w, &[(r * 0.8, tall * 0.82), (r * 0.82, tall * 0.98), (r * 0.7, tall)], 10, cover);
}

// A paper packet: folded over at the top, with its printing.
fn packet(q: &Here, b: &mut Batch, u: f64, w: f64, hu: f64, hw: f64, tall: f64, paper: Color, ink: Color, rough: bool) {
    b.mat = MAT_PLAIN;
    let ring = |a: f64, c: f64, z: f64| vec![q.at(u - a, w - c, z), q.at(u + a, w - c, z), q.at(u + a, w + c, z), q.at(u - a, w + c, z)];
    if rough {
        shell(b, &vec![ring(hu * 0.9, hw * 0.84, 0.05), ring(hu * 0.9, hw * 0.84, tall * 0.78), ring(hu * 0.8, hw * 0.1, tall * 0.96)], false, true, paper.mix(ink, 0.25));
        return;
    }
    loft(b, &vec![ring(hu * 0.96, hw * 0.94, 0.0), ring(hu, hw, tall * 0.4), ring(hu * 0.97, hw * 0.92, tall * 0.8), ring(hu * 0.9, hw * 0.2, tall)], true, paper);
    let print = |h0: f64, h1: f64, a: f64, col: Color, b: &mut Batch| q.block(b, u - a, u + a, w + hw * 0.6, w + hw + 0.07, h0, h1, col);
    print(tall * 0.42, tall * 0.68, hu * 0.8, ink, b);
    print(tall * 0.2, tall * 0.25, hu * 0.7, ink.scaled(0.8), b);
    print(tall * 0.3, tall * 0.34, hu * 0.55, ink.scaled(0.8), b);
}

// A carton: tape over its lid and down its front, a label.
fn carton(q: &Here, b: &mut Batch, c: &Cell, tall: f64, card: Color, pale: Color, rough: bool) {
    b.mat = MAT_PLAIN;
    let w1 = c.w1 - 0.6;
    if rough {
        q.stump(b, c.u0 + 0.15, c.u1 - 0.15, c.w0 + 0.15, w1 - 0.25, 0.0, tall - 0.2, card);
        let l = c.u0 + c.wide() * 0.12;
        front(q, b, l, l + c.wide() * 0.4, w1 - 0.12, tall * 0.2, tall * 0.55, pale.scaled(0.92));
        return;
    }
    q.block(b, c.u0, c.u1, c.w0, w1, 0.0, tall, card);
    let m = (c.u0 + c.u1) * 0.5;
    let tape = card.mix(Color::rgb(150, 128, 84), 0.6);
    q.block(b, m - 0.6, m + 0.6, c.w0, w1 + 0.07, tall * 0.72, tall + 0.07, tape);
    // the gap between its two flaps
    q.block(b, c.u0 + 0.1, c.u1 - 0.1, (c.w0 + w1) * 0.5 - 0.06, (c.w0 + w1) * 0.5 + 0.06, tall - 0.1, tall + 0.12, card.scaled(0.45));
    let l = c.u0 + c.wide() * 0.12;
    q.block(b, l, l + c.wide() * 0.4, w1 - 0.1, w1 + 0.1, tall * 0.2, tall * 0.55, pale);
    for i in 0..3 {
        let at = tall * (0.27 + 0.08 * i as f64);
        q.block(b, l + 0.3, l + c.wide() * (0.36 - 0.07 * i as f64), w1, w1 + 0.15, at, at + 0.16, pale.scaled(0.4));
    }
}

fn sales(q: &Here, b: &mut Batch, pal: &Pal, c: &Cell, r: &mut Rolls, rough: bool) {
    let m = (c.u0 + c.u1) * 0.5;
    match r.of(6) {
        0 | 1 => {
            // tins, two deep and some on top of others
            let col = pal.hex([0x7a3b30, 0x3f5b62, 0x8a6e34, 0x4f5f40][r.of(4)]);
            let steel = pal.hex(0x83857d);
            let (rad, tall) = (1.25, r.between(2.9, 3.5));
            let n = ((c.wide() / (rad * 2.1)).floor() as usize).max(1);
            for i in 0..n {
                let u = c.u0 + rad + (rad * 2.1) * i as f64;
                for row in 0..2 {
                    if r.next() < 0.8 {
                        tin(q, b, u, c.w1 - rad - 0.4 - 2.75 * row as f64 + r.between(-0.1, 0.1), 0.0, rad, tall, col, steel, rough);
                        if row == 0 && i + 1 < n && r.next() < 0.45 && c.tall > tall * 2.0 {
                            tin(q, b, u + rad * 0.2, c.w1 - rad - 0.6, tall, rad, tall, col, steel, rough);
                        }
                    }
                }
            }
        }
        2 => {
            // packets of flour, salt and tea
            let paper = pal.hex([0xa89c7c, 0x8f8a78, 0x9d8458][r.of(3)]);
            let ink = pal.hex([0x7a3a30, 0x3d566a, 0x4b5b3c][r.of(3)]);
            let n = ((c.wide() / 3.1).floor() as usize).max(1);
            for i in 0..n {
                if r.next() < 0.82 {
                    packet(&q.moved(c.u0 + 1.5 + 3.1 * i as f64, c.w1 - 1.7, 0.0, r.between(-0.12, 0.12)), b, 0.0, 0.0, 1.35, 0.95, 5.0f64.min(c.tall), paper, ink, rough);
                }
            }
        }
        3 => {
            let glass = pal.hex([0x4c5e44, 0x5c4326, 0x71807a][r.of(3)]);
            let n = ((c.wide() / 2.6).floor() as usize).max(1);
            for i in 0..n {
                if r.next() < 0.8 {
                    let w = c.w1 - 1.4 - r.between(0.0, 1.2);
                    bottle(q, b, c.u0 + 1.25 + 2.6 * i as f64, w, 1.1, (c.tall * 0.95).min(8.6), glass, pal.hex(0x8a8272), if r.next() < 0.8 { Some(pal.hex(0xa89e80)) } else { None }, rough);
                }
            }
        }
        4 => {
            let n = ((c.wide() / 3.4).floor() as usize).max(1);
            let inside = pal.hex([0x5e6a38, 0x7c3a28, 0x8a6a34][r.of(3)]);
            for i in 0..n {
                jar(q, b, c.u0 + 1.6 + 3.4 * i as f64, c.w1 - 1.9 - r.between(0.0, 0.8), 1.5, 4.6f64.min(c.tall), inside, pal.hex(0x8f8d80), rough);
            }
        }
        _ => {
            let mut half = *c;
            half.u0 = m - (c.wide() * 0.5).min(4.5);
            half.u1 = m + (c.wide() * 0.5).min(4.5);
            carton(q, b, &half, c.tall * 0.7, pal.hex(0x836c4c), pal.hex(0xa89f86), rough);
        }
    }
}

// A crate of slats with something in it.
fn slats(q: &Here, b: &mut Batch, c: &Cell, tall: f64, wood: Color, full: Color, rough: bool) {
    b.mat = MAT_WOOD;
    let (u0, u1, w0, w1) = (c.u0, c.u1, c.w0, c.w1 - 0.3);
    if rough {
        for i in 0..3 {
            let z = tall * (0.02 + 0.34 * i as f64) + 0.05;
            let z1 = z - 0.1 + tall * 0.27;
            let col = wood.scaled([1.0f32, 0.9, 1.07][i]);
            front(q, b, u0 + 0.05, u1 - 0.05, w1 - 0.1, z, z1, col);
            side(q, b, u0 + 0.1, w0 + 0.4, w1 - 0.4, z + 0.04, z1 - 0.04, -1.0, col.scaled(0.95));
            side(q, b, u1 - 0.1, w0 + 0.4, w1 - 0.4, z + 0.04, z1 - 0.04, 1.0, col.scaled(0.95));
        }
        b.mat = MAT_PLAIN;
        lid(q, b, u0 + 1.3, u1 - 1.3, w0 + 1.3, w1 - 1.3, tall * 0.58, full);
        return;
    }
    q.block(b, u0 + 0.3, u1 - 0.3, w0 + 0.3, w1 - 0.3, 0.1, 0.5, wood.scaled(0.7));
    for (u, w) in [(u0 + 0.35, w0 + 0.35), (u1 - 1.05, w0 + 0.35), (u0 + 0.35, w1 - 1.05), (u1 - 1.05, w1 - 1.05)] {
        q.block(b, u, u + 0.7, w, w + 0.7, 0.05, tall - 0.1, wood.scaled(0.8));
    }
    for i in 0..3 {
        let z = tall * (0.02 + 0.34 * i as f64);
        let z1 = z + tall * 0.27;
        let col = wood.scaled([1.0f32, 0.9, 1.07][i]);
        q.block(b, u0, u1, w1 - 0.33, w1, z, z1, col);
        q.block(b, u0, u1, w0, w0 + 0.33, z, z1, col);
        q.block(b, u0, u0 + 0.33, w0 + 0.35, w1 - 0.35, z + 0.04, z1 - 0.04, col.scaled(0.95));
        q.block(b, u1 - 0.33, u1, w0 + 0.35, w1 - 0.35, z + 0.04, z1 - 0.04, col.scaled(0.95));
    }
    // straw, or what is left of the potatoes
    b.mat = MAT_PLAIN;
    let ring = |a: f64, z: f64| vec![q.at(u0 + a, w0 + a, z), q.at(u1 - a, w0 + a, z), q.at(u1 - a, w1 - a, z), q.at(u0 + a, w1 - a, z)];
    shell(b, &vec![ring(1.1, 0.6), ring(1.1, tall * 0.62), ring(2.2, tall * 0.8)], false, true, full);
}

// A sack, slumped, its neck tied.
fn sack(q: &Here, b: &mut Batch, u: f64, w: f64, ru: f64, rw: f64, tall: f64, cloth: Color, r: &mut Rolls, rough: bool) {
    b.mat = MAT_CLOTH;
    let mut rings = Vec::new();
    let turn = r.between(0.0, 1.0) as f32;
    if rough {
        let ring = |h: f64, f: f64| q.ring(u, w, tall * h, ru * f, rw * f, 6);
        shell(b, &vec![ring(0.02, 0.74), ring(0.14, 0.86), ring(0.4, 0.82), ring(0.6, 0.6), ring(0.78, 0.13)], false, true, cloth);
        return;
    }
    for (h, f) in [(0.0, 0.86), (0.12, 1.0), (0.38, 0.97), (0.6, 0.8), (0.76, 0.46), (0.82, 0.17), (0.93, 0.34), (1.0, 0.42)] {
        let mut ring = Vec::new();
        for k in 0..10 {
            let t = (k as f32 + turn) * (TAU / 10.0);
            let fold = if h > 0.5 { 1.0 + 0.14 * cos(5.0 * t) as f64 } else { 1.0 + 0.05 * sin(3.0 * t) as f64 };
            ring.push(q.at(u + ru * f * fold.min(1.0 / f) * cos(t) as f64, w + rw * f * fold.min(1.0 / f) * sin(t) as f64, tall * h));
        }
        rings.push(ring);
    }
    loft(b, &rings, true, cloth);
    b.mat = MAT_PLAIN;
    loft(b, &vec![q.ring(u, w, tall * 0.8, ru * 0.23, rw * 0.23, 8), q.ring(u, w, tall * 0.845, ru * 0.23, rw * 0.23, 8)], true, Color::rgb(92, 76, 52));
}

// A coil: windings on windings.
fn coil(q: &Here, b: &mut Batch, u: f64, w: f64, r: f64, thick: f64, n: usize, col: Color, rough: bool) {
    b.mat = MAT_PLAIN;
    for i in 0..n {
        let z = thick * (0.95 + 1.75 * i as f64);
        let off = 0.12 * ((i * 7 % 5) as f64 - 2.0) * thick;
        let col = col.scaled([1.0f32, 0.88, 1.06][i % 3]);
        const ROUND: usize = 12;
        if rough {
            // (a band along the middle of the rope)
            for k in 0..ROUND {
                let at = |k: usize, z: f64| {
                    let t = ((k % ROUND) as f32) * (TAU / ROUND as f32);
                    q.at(u + off + (r - thick) * cos(t) as f64, w + (r - thick) * sin(t) as f64, z)
                };
                face(b, [at(k, z - 0.45 * thick), at(k + 1, z - 0.45 * thick), at(k + 1, z + 0.45 * thick), at(k, z + 0.45 * thick)], q.at(u + off, w, z), col);
            }
            continue;
        }
        let mut rings = Vec::new();
        for k in 0..ROUND + 1 {
            let t = ((k % ROUND) as f32) * (TAU / ROUND as f32);
            let (cu, cw) = (cos(t) as f64, sin(t) as f64);
            let mut ring = Vec::new();
            for j in 0..5 {
                let a = j as f32 * (TAU / 5.0);
                let rr = r - thick + thick * cos(a) as f64;
                ring.push(q.at(u + off + rr * cu, w + rr * cw, z + thick * sin(a) as f64));
            }
            rings.push(ring);
        }
        loft(b, &rings, false, col);
    }
}

fn store(q: &Here, b: &mut Batch, pal: &Pal, c: &Cell, r: &mut Rolls, rough: bool) {
    let (um, wm) = ((c.u0 + c.u1) * 0.5, (c.w0 + c.w1) * 0.5);
    match r.of(7) {
        0 | 1 => slats(q, b, c, c.tall * 0.8, pal.hex([0x7c6646, 0x6c5a42, 0x857256][r.of(3)]), pal.hex([0x6e5a38, 0x8a7848][r.of(2)]), rough),
        2 => sack(q, b, um, wm, (c.wide() * 0.47).min(3.9), c.deep() * 0.47, c.tall * 0.95, pal.hex([0x7d7052, 0x6b6450][r.of(2)]), r, rough),
        3 => {
            let rad = (c.wide() * 0.5).min(c.deep() * 0.5);
            coil(q, b, um, wm, rad, 0.62, 3 + r.of(2), pal.hex(0x80704c), rough);
        }
        4 => {
            // a fuel can: its body with a pressed cross, three handles and a spout
            b.mat = MAT_ENAMEL;
            let paint = pal.hex([0x4a5140, 0x5c3a30][r.of(2)]);
            let (hu, hw, tall) = ((c.wide() * 0.46).min(3.6), 1.7, (c.tall * 0.82).min(7.2));
            if rough {
                q.stump(b, um - hu + 0.15, um + hu - 0.15, wm - hw + 0.15, wm + hw - 0.15, 0.45, tall - 0.75, paint);
                b.mat = MAT_PLAIN;
                return;
            }
            let ring = |a: f64, z: f64| vec![q.at(um - hu + a, wm - hw, z), q.at(um + hu - a, wm - hw, z), q.at(um + hu - a, wm + hw, z), q.at(um - hu + a, wm + hw, z)];
            loft(b, &vec![ring(0.4, 0.0), ring(0.0, 0.4), ring(0.0, tall - 0.7), ring(0.7, tall)], true, paint);
            for (a, e) in [(-1.0, 1.0), (1.0, -1.0)] {
                q.board(b, [um + a * hu * 0.7, wm + hw + 0.02 * a, tall * 0.16], [um + e * hu * 0.7, wm + hw + 0.02 * a, tall * 0.8], [0.3, 0.0, 0.0], 0.12, paint.scaled(0.8));
            }
            for w in [-0.9, 0.0, 0.9] {
                q.bar(b, &[[um - hu * 0.45, wm + w, tall - 0.1], [um - hu * 0.4, wm + w, tall + 0.8], [um + hu * 0.4, wm + w, tall + 0.8], [um + hu * 0.45, wm + w, tall - 0.1]], 0.16, 5, paint);
            }
            q.lathe(b, um + hu * 0.72, wm, &[(0.6, tall - 0.5), (0.6, tall + 0.5), (0.35, tall + 0.6)], 8, paint.scaled(0.75));
        }
        5 => {
            // pails in one another
            b.mat = MAT_ENAMEL;
            let zinc = pal.hex(0x7f837e);
            let rad = (c.wide() * 0.48).min(c.deep() * 0.44).min(3.2);
            if rough {
                // (in the wall of the lowest, and in the topmost's where it looks out)
                let sheet = |a: (f64, f64), e: (f64, f64)| vec![q.ring(um, wm, a.1, rad * a.0, rad * a.0, 12), q.ring(um, wm, e.1, rad * e.0, rad * e.0, 12)];
                shell(b, &sheet((0.7, 0.05), (0.935, 4.55)), false, false, zinc.scaled(0.92));
                shell(b, &sheet((0.862, 4.6), (0.935, 6.05)), false, false, zinc);
                b.mat = MAT_PLAIN;
                return;
            }
            for i in 0..3 {
                let z = 0.75 * i as f64;
                q.lathe(b, um, wm, &[(rad * 0.72, z), (rad * 0.97, z + 4.6), (rad, z + 4.7), (rad, z + 4.95), (rad * 0.92, z + 4.9), (rad * 0.7, z + 0.8)], 12, zinc.scaled(0.92 + 0.06 * i as f32));
            }
            q.bar(b, &[[um - rad, wm, 6.2], [um - rad * 0.9, wm + rad * 0.7, 6.55], [um, wm + rad * 1.08, 6.7], [um + rad * 0.9, wm + rad * 0.7, 6.55], [um + rad, wm, 6.2]], 0.12, 4, zinc.scaled(0.6));
        }
        _ => paints(q, b, pal, c, r, rough),
    }
    b.mat = MAT_PLAIN;
}

// Tins of paint, what has run down them, a handle.
fn paints(q: &Here, b: &mut Batch, pal: &Pal, c: &Cell, r: &mut Rolls, rough: bool) {
    let n = ((c.wide() / 3.9).floor() as usize).max(1);
    for i in 0..n {
        let (u, w, rad, tall) = (c.u0 + 1.9 + 3.9 * i as f64, c.w1 - 2.2 - r.between(0.0, 1.0), 1.75, r.between(3.4, 4.2));
        let paint = pal.hex([0x4a6670, 0x7a3f30, 0x5c6a44, 0xa39a80][r.of(4)]);
        tin(q, b, u, w, 0.0, rad, tall, pal.hex(0x73756c), pal.hex(0x868880), rough);
        let t = r.between(0.9, 2.2) as f32;
        let run = r.between(0.3, 0.7) * tall;
        if rough {
            continue;
        }
        q.lathe(b, u, w, &[(rad * 0.8, tall - 0.2), (rad * 0.74, tall - 0.12)], 10, paint);
        let at = |d: f64, a: f32| (u + rad * d * cos(t + a) as f64, w + rad * d * sin(t + a) as f64);
        let (p0, p1) = (at(1.05, -0.2), at(1.05, 0.2));
        face(b, [q.at(p0.0, p0.1, tall), q.at(p1.0, p1.1, tall), q.at(p1.0, p1.1, tall - run), q.at(p0.0, p0.1, tall - run * 0.8)], q.at(u, w, tall * 0.5), paint);
        q.bar(b, &[[u - rad, w, tall * 0.8], [u - rad * 0.75, w + rad * 0.8, tall * 0.55], [u, w + rad * 1.15, tall * 0.42], [u + rad * 0.75, w + rad * 0.8, tall * 0.55], [u + rad, w, tall * 0.8]], 0.08, 4, pal.hex(0x55564f));
    }
}

// A gear wheel lying on its side, z the height of its lower face.
fn gear(q: &Here, b: &mut Batch, u: f64, w: f64, z: f64, r: f64, thick: f64, teeth: usize, col: Color, rough: bool) {
    b.mat = MAT_ENAMEL;
    if rough {
        post(q, b, u, w, &[(r * 0.8, z + 0.03), (r * 0.8, z + thick * 0.7)], 8, col);
        return;
    }
    let ring = |h: f64, f: f64| {
        let mut out = Vec::new();
        for k in 0..teeth * 4 {
            let t = (k as f32) * (TAU / (teeth * 4) as f32);
            let rr = r * f * if k % 4 < 2 { 1.0 } else { 0.84 };
            out.push(q.at(u + rr * cos(t) as f64, w + rr * sin(t) as f64, h));
        }
        out
    };
    shell(b, &vec![ring(z, 1.0), ring(z + thick, 1.0), ring(z + thick, 0.7), ring(z + thick * 0.75, 0.68)], false, true, col);
    q.lathe(b, u, w, &[(r * 0.36, z + thick * 0.5), (r * 0.36, z + thick * 1.35), (r * 0.2, z + thick * 1.35), (r * 0.18, z + thick * 0.8)], 8, col.scaled(0.85));
}

fn parts(q: &Here, b: &mut Batch, pal: &Pal, c: &Cell, r: &mut Rolls, rough: bool) {
    let (um, wm) = ((c.u0 + c.u1) * 0.5, (c.w0 + c.w1) * 0.5);
    let iron = pal.hex(0x50514b);
    match r.of(8) {
        0 | 1 => {
            // steel bins with a low front, bolts and nuts in them
            let paint = pal.hex([0x51604f, 0x4c5a64, 0x6b5a3c][r.of(3)]);
            let n = ((c.wide() / 4.2).floor() as usize).max(1);
            let wide = c.wide() / n as f64 - 0.2;
            let tall = (c.tall * 0.55).min(4.6);
            for i in 0..n {
                let u = c.u0 + (wide + 0.2) * i as f64;
                b.mat = MAT_ENAMEL;
                let (w0, w1) = (c.w0 + 0.6, c.w1 - 0.2);
                if rough {
                    front(q, b, u + 0.05, u + wide - 0.05, w1 - 0.1, 0.0, tall * 0.45 - 0.05, paint);
                    front(q, b, u + 0.25, u + wide - 0.25, w0 + 0.1, 0.0, tall - 0.05, paint);
                    side(q, b, u + 0.1, w0 + 0.3, w1 - 0.3, 0.0, tall * 0.44, -1.0, paint.scaled(0.92));
                    side(q, b, u + wide - 0.1, w0 + 0.3, w1 - 0.3, 0.0, tall * 0.44, 1.0, paint.scaled(0.92));
                    lid(q, b, u + 0.3, u + wide - 0.3, w0 + 0.3, w1 - 0.3, tall * 0.3 - 0.08, pal.hex(0x4a4641));
                    continue;
                }
                q.block(b, u, u + wide, w0, w0 + 0.2, 0.0, tall, paint);
                q.block(b, u, u + wide, w1 - 0.2, w1, 0.0, tall * 0.45, paint);
                q.block(b, u + 0.2, u + wide - 0.2, w0 + 0.2, w1 - 0.2, 0.0, tall * 0.3, pal.hex(0x3e3d39));
                for s in [u, u + wide - 0.2] {
                    let side = |a: f64| vec![q.at(a, w0 + 0.2, 0.0), q.at(a, w1 - 0.2, 0.0), q.at(a, w1 - 0.2, tall * 0.45), q.at(a, w1 - 1.6, tall), q.at(a, w0 + 0.2, tall)];
                    loft(b, &vec![side(s), side(s + 0.2)], true, paint.scaled(0.92));
                }
                b.mat = MAT_PLAIN;
                q.block(b, u + wide * 0.2, u + wide * 0.8, w1, w1 + 0.08, tall * 0.1, tall * 0.34, pal.hex(0xa89f86));
                b.mat = MAT_ENAMEL;
                for _ in 0..5 {
                    let (bu, bw, t) = (u + r.between(0.9, wide - 0.9), r.between(w0 + 1.0, w1 - 1.0), r.between(0.0, 6.0) as f32);
                    let (du, dw) = (cos(t) as f64 * 0.55, sin(t) as f64 * 0.55);
                    let z = tall * 0.3 + 0.2;
                    let steel = pal.hex([0x7d7b72, 0x74553c][r.of(2)]);
                    q.bar(b, &[[bu - du, bw - dw, z], [bu + du, bw + dw, z + 0.15]], 0.17, 5, steel);
                    q.lathe(b, bu - du, bw - dw, &[(0.36, z - 0.2), (0.36, z + 0.2), (0.3, z + 0.22)], 6, steel);
                }
            }
        }
        2 => {
            // an electric motor: ribs along it, its shaft, its foot, its terminals
            b.mat = MAT_ENAMEL;
            let paint = pal.hex([0x51615a, 0x5b6168][r.of(2)]);
            let rad = (c.wide() * 0.42).min(c.tall * 0.36).min(2.9);
            let (w0, w1) = (c.w0 + 0.8, c.w1 - 1.6);
            let z = rad + 0.5;
            if rough {
                loft(b, &vec![round(q, um, z, rad * 0.88, w0 + 0.55, 8), round(q, um, z, rad * 0.88, w1 - 0.55, 8)], true, paint);
                b.mat = MAT_PLAIN;
                return;
            }
            loft(b, &vec![round(q, um, z, rad * 0.7, w0, 12), round(q, um, z, rad * 0.96, w0 + 0.5, 12), round(q, um, z, rad * 0.96, w1 - 0.5, 12), round(q, um, z, rad * 0.62, w1, 12)], true, paint);
            for k in 0..9 {
                let t = (k as f32 - 0.5) * (TAU / 16.0);
                let (cu, ch) = (cos(t) as f64, sin(t) as f64);
                q.board(b, [um + rad * cu, w0 + 0.8, z + rad * ch], [um + rad * cu, w1 - 0.8, z + rad * ch], [0.14 * cu, 0.0, 0.14 * ch], 0.07, paint.scaled(0.85));
            }
            loft(b, &vec![round(q, um, z, 0.42, w1 - 0.1, 8), round(q, um, z, 0.42, w1 + 1.4, 8)], true, pal.hex(0x8a8880));
            q.block(b, um - rad * 0.9, um + rad * 0.9, w0 + 1.0, w1 - 1.0, 0.0, 0.5, iron);
            q.block(b, um - 0.8, um + 0.8, wm - 1.3, wm + 0.6, z + rad * 0.8, z + rad + 0.75, iron);
        }
        3 => {
            let rad = (c.wide() * 0.48).min(c.deep() * 0.48);
            gear(q, b, um, wm, 0.0, rad, 1.0, 14, pal.hex(0x62605a), rough);
            gear(q, b, um + rad * 0.16, wm + 0.2, 1.36, rad * 0.66, 0.9, 11, pal.hex(0x6e5844), rough);
        }
        4 => {
            // oil cans with their long spouts
            let n = ((c.wide() / 4.0).floor() as usize).max(1);
            for i in 0..n {
                let (u, w) = (c.u0 + 2.0 + 4.0 * i as f64, c.w1 - 2.4 - r.between(0.0, 1.5));
                b.mat = MAT_ENAMEL;
                let paint = pal.hex([0x6e3a2e, 0x47584e, 0x86713c][r.of(3)]);
                let s = if r.next() < 0.5 { -1.0 } else { 1.0 };
                if rough {
                    post(q, b, u, w, &[(1.42, 0.05), (1.42, 2.15), (0.38, 3.35), (0.36, 3.85)], 6, paint);
                    continue;
                }
                q.lathe(b, u, w, &[(1.55, 0.0), (1.6, 0.2), (1.55, 2.2), (0.9, 3.2), (0.42, 3.5), (0.42, 3.9), (0.3, 4.0)], 10, paint);
                q.bar(b, &[[u, w, 3.7], [u + s * 0.6, w + 0.1, 5.0], [u + s * 1.7, w + 0.3, 6.2f64.min(c.tall)]], 0.14, 5, pal.hex(0x85837a));
                q.bar(b, &[[u - s * 1.4, w, 2.3], [u - s * 1.95, w, 1.9], [u - s * 1.95, w, 0.9], [u - s * 1.5, w, 0.6]], 0.12, 4, iron);
            }
        }
        5 => {
            // lengths of pipe, their ends to the front
            let rad = 0.62;
            let n = ((c.wide() / (rad * 2.05)).floor() as usize).max(2).min(6);
            for row in 0..3 {
                for i in 0..n.saturating_sub(row) {
                    let u = c.u0 + rad + rad * 2.05 * (i as f64 + 0.5 * row as f64);
                    let z = rad + rad * 1.76 * row as f64;
                    let col = if r.next() < 0.6 { pal.hex(0x6f706a) } else { pal.hex(0x74543a) };
                    let w1 = c.w1 - r.between(0.0, 1.4);
                    b.mat = MAT_ENAMEL;
                    if rough {
                        let ring = |w: f64| vec![q.at(u - 0.39, w, z - 0.39), q.at(u + 0.39, w, z - 0.39), q.at(u + 0.39, w, z + 0.39), q.at(u - 0.39, w, z + 0.39)];
                        shell(b, &vec![ring(c.w0), ring(w1 - 0.55)], false, true, col);
                        continue;
                    }
                    shell(b, &vec![round(q, u, z, rad, c.w0, 8), round(q, u, z, rad, w1, 8), round(q, u, z, rad * 0.7, w1, 8), round(q, u, z, rad * 0.68, w1 - 0.4, 8)], false, false, col);
                    loft(b, &vec![round(q, u, z, rad * 0.7, w1 - 0.5, 8), round(q, u, z, rad * 0.7, w1 - 0.36, 8)], true, pal.hex(0x23211f));
                }
            }
        }
        6 => {
            // a battery: its case, six caps, two poles, a strap
            b.mat = MAT_PLAIN;
            let (hu, hw) = ((c.wide() * 0.46).min(4.2), 2.3);
            let black = pal.hex(0x2f2f2f);
            if rough {
                q.stump(b, um - hu + 0.1, um + hu - 0.1, wm - hw + 0.1, wm + hw - 0.1, 0.0, 4.9, black.scaled(1.15));
                return;
            }
            q.block(b, um - hu, um + hu, wm - hw, wm + hw, 0.0, 4.6, black);
            q.block(b, um - hu - 0.12, um + hu + 0.12, wm - hw - 0.12, wm + hw + 0.12, 4.0, 5.0, black.scaled(1.3));
            q.block(b, um - hu * 0.7, um + hu * 0.7, wm + hw, wm + hw + 0.16, 1.2, 3.2, pal.hex(0x8a3f32));
            for i in 0..6 {
                q.lathe(b, um - hu * 0.75 + hu * 0.3 * i as f64, wm, &[(0.42, 4.9), (0.42, 5.35), (0.3, 5.4)], 6, pal.hex(0x8a7440));
            }
            b.mat = MAT_ENAMEL;
            for s in [-1.0, 1.0] {
                q.lathe(b, um + s * hu * 0.78, wm + hw * 0.6, &[(0.38, 4.9), (0.32, 5.8), (0.2, 5.85)], 8, pal.hex(0x868478));
            }
        }
        _ => carton(q, b, c, c.tall * 0.6, pal.hex([0x7d6848, 0x6b6452][r.of(2)]), pal.hex(0xa89f86), rough),
    }
    b.mat = MAT_PLAIN;
}

fn lab(q: &Here, b: &mut Batch, pal: &Pal, c: &Cell, r: &mut Rolls, rough: bool) {
    let um = (c.u0 + c.u1) * 0.5;
    let wm = (c.w0 + c.w1) * 0.5 + 0.6;
    let clear = pal.hex(0x7d8c86);
    match r.of(7) {
        0 | 1 => {
            // reagents: brown and clear bottles, wide of shoulder, a ground stopper, a written label
            let n = ((c.wide() / 2.9).floor() as usize).max(1);
            for i in 0..n {
                if r.next() < 0.15 {
                    continue;
                }
                let u = c.u0 + 1.4 + 2.9 * i as f64;
                let w = c.w1 - 1.7 - r.between(0.0, 1.0);
                let tall = r.between(4.2, 6.2).min(c.tall);
                let glass = if r.next() < 0.6 { pal.hex(0x5a3a1c) } else { clear };
                b.mat = MAT_GLASS;
                if rough {
                    post(q, b, u, w, &[(1.1, 0.05), (1.18, tall * 0.61), (0.44, tall * 0.78), (0.44, tall * 0.87)], 6, glass);
                    continue;
                }
                q.lathe(b, u, w, &[(1.2, 0.0), (1.3, 0.2), (1.3, tall * 0.62), (1.05, tall * 0.72), (0.5, tall * 0.78), (0.5, tall * 0.86), (0.68, tall * 0.88)], 10, glass);
                q.lathe(b, u, w, &[(0.42, tall * 0.88), (0.66, tall * 0.94), (0.6, tall), (0.3, tall)], 8, glass.scaled(1.25));
                b.mat = MAT_PLAIN;
                let ring = |rad: f64, h: f64, k: usize| {
                    let t = 0.25 * TAU + (k as f32 - 2.0) * 0.32;
                    q.at(u + rad * cos(t) as f64, w + rad * sin(t) as f64, h)
                };
                for k in 0..4 {
                    face(b, [ring(1.35, tall * 0.18, k), ring(1.35, tall * 0.18, k + 1), ring(1.35, tall * 0.5, k + 1), ring(1.35, tall * 0.5, k)], q.at(u, w, tall * 0.3), pal.hex(0xaea68c));
                    if k == 1 || k == 2 {
                        face(b, [ring(1.4, tall * 0.33, k), ring(1.4, tall * 0.33, k + 1), ring(1.4, tall * 0.38, k + 1), ring(1.4, tall * 0.38, k)], q.at(u, w, tall * 0.3), pal.hex(0x3a3a44));
                    }
                }
            }
        }
        2 | 3 => {
            // flasks: a cone with a long neck, what has dried in it
            let n = ((c.wide() / 3.6).floor() as usize).max(1);
            for i in 0..n {
                let (u, w) = (c.u0 + 1.8 + 3.6 * i as f64, c.w1 - 2.1 - r.between(0.0, 0.8));
                let f = r.between(0.8, 1.05);
                let rest = pal.hex([0x5d6f3c, 0x7a4a2a, 0x3f5f6e, 0x7d8c86][r.of(4)]);
                b.mat = MAT_GLASS;
                if rough {
                    post(q, b, u, w, &[(1.38 * f, 0.05), (1.45 * f, 0.4), (1.18 * f, 1.45 * f)], 6, rest);
                    post(q, b, u, w, &[(1.16 * f, 1.52 * f), (0.44 * f, 3.6 * f), (0.44 * f, 5.0 * f)], 5, clear);
                    continue;
                }
                q.lathe(b, u, w, &[(1.5 * f, 0.0), (1.66 * f, 0.25), (1.3 * f, 1.5 * f)], 10, rest);
                q.lathe(b, u, w, &[(1.3 * f, 1.5 * f), (0.52 * f, 3.6 * f), (0.5 * f, 5.0 * f), (0.68 * f, 5.15 * f), (0.5 * f, 5.16 * f)], 10, clear);
            }
        }
        4 => {
            // a rack of tubes
            b.mat = MAT_WOOD;
            let wood = pal.hex(0x836844);
            let hu = (c.wide() * 0.47).min(5.0);
            if rough {
                q.stump(b, um - hu + 0.1, um + hu - 0.1, wm - 0.8, wm + 0.8, 0.0, 0.35, wood);
                q.block(b, um - hu + 0.6, um + hu - 0.6, wm - 0.7, wm + 0.7, 2.65, 2.9, wood);
            } else {
                q.block(b, um - hu, um + hu, wm - 0.9, wm + 0.9, 0.0, 0.4, wood);
                for s in [-1.0, 1.0] {
                    let u = um + s * (hu - 0.25);
                    q.block(b, u - 0.24, u + 0.24, wm - 0.86, wm + 0.86, 0.4, 3.5, wood.scaled(0.9));
            }
                q.block(b, um - hu + 0.5, um + hu - 0.5, wm - 0.8, wm + 0.8, 2.6, 2.95, wood.scaled(1.05));
            }
            let n = (((hu * 2.0 - 1.6) / 1.15).floor() as usize).max(2);
            for i in 0..n {
                if r.next() < 0.75 {
                    let u = um - hu + 1.1 + 1.15 * i as f64;
                    let full = pal.hex([0x7a2e28, 0x4a6a4a, 0x8a7a36, 0x44607a][r.of(4)]);
                    b.mat = MAT_GLASS;
                    if rough {
                        post(q, b, u, wm, &[(0.33, 0.85), (0.33, 4.7)], 4, clear.mix(full, 0.35));
                        continue;
                    }
                    q.lathe(b, u, wm, &[(0.2, 0.45), (0.4, 0.8), (0.4, 1.9)], 7, full);
                    q.lathe(b, u, wm, &[(0.4, 1.9), (0.4, 4.7), (0.5, 4.8), (0.36, 4.8)], 7, clear);
                }
            }
        }
        5 => {
            // a microscope: its horseshoe foot, its arm, its tube, its table
            let q = q.moved(um, wm - 0.4, 0.0, r.between(0.6, 1.2));
            b.mat = MAT_ENAMEL;
            let black = pal.hex(0x2b2d2f);
            let brass = pal.hex(0x8a7440);
            if rough {
                q.stump(b, -1.9, 0.9, -1.4, 1.4, 0.0, 0.5, black);
                q.stump(b, -1.95, -1.45, -0.25, 0.25, 0.5, 4.3, black);
                post(&q, b, 0.3, 0.0, &[(0.4, 3.55), (0.4, 6.2), (0.3, 6.45), (0.3, 7.35)], 5, brass);
                b.mat = MAT_PLAIN;
                return;
            }
            q.block(b, -2.0, 1.0, -1.5, 1.5, 0.0, 0.55, black);
            q.bar(b, &[[-1.3, 0.0, 0.4], [-1.7, 0.0, 2.4], [-1.7, 0.0, 4.4], [-0.7, 0.0, 5.8]], 0.42, 6, black);
            q.block(b, -1.4, 1.5, -1.2, 1.2, 2.3, 2.6, black.scaled(1.2));
            q.lathe(b, 0.3, 0.0, &[(0.22, 2.9), (0.3, 3.4), (0.45, 3.5), (0.45, 6.3), (0.36, 6.4), (0.36, 7.4), (0.5, 7.45), (0.5, 7.75), (0.2, 7.7)], 8, brass);
            q.block(b, -1.0, 0.3, -0.3, 0.3, 5.1, 5.8, black);
            q.bar(b, &[[-1.7, -0.95, 3.6], [-1.7, 0.95, 3.6]], 0.55, 8, brass);
            q.lathe(b, 0.2, 0.0, &[(0.6, 1.0), (0.62, 1.2), (0.5, 1.25)], 8, pal.hex(0x9aa09c));
        }
        _ => {
            // beakers
            let n = ((c.wide() / 3.4).floor() as usize).max(1);
            for i in 0..n {
                let (u, w, f) = (c.u0 + 1.7 + 3.4 * i as f64, c.w1 - 1.9 - r.between(0.0, 0.9), r.between(0.75, 1.0));
                b.mat = MAT_GLASS;
                let rad = 1.45 * f;
                if rough {
                    // (in the glass, which is hollow)
                    shell(b, &vec![q.ring(u, w, 0.25, rad * 0.94, rad * 0.94, 10), q.ring(u, w, 3.95 * f, rad * 0.97, rad * 0.97, 10)], false, false, clear);
                    continue;
                }
                q.lathe(b, u, w, &[(rad * 0.95, 0.0), (rad, 0.2), (rad, 4.0 * f), (rad * 1.1, 4.2 * f), (rad * 0.94, 4.15 * f), (rad * 0.9, 0.6)], 10, clear);
            }
        }
    }
    b.mat = MAT_PLAIN;
}

// A lever arch file: marbled boards, a cloth back with its ring and its label.
fn file(h: &Here, b: &mut Batch, pal: &Pal, t: f64, deep: f64, tall: f64, board: Color, r: &mut Rolls, rough: Option<(bool, bool)>) {
    let back = pal.hex(0x2f302f);
    let papers = tall - r.between(0.5, 1.0);
    if let Some((first, last)) = rough {
        front(h, b, 0.05, t - 0.05, deep - 0.18, 0.0, tall - 0.05, back);
        front(h, b, t * 0.16, t * 0.84, deep - 0.05, tall * 0.45, tall * 0.89, pal.hex(0xaca48a).scaled(0.86));
        if first {
            side(h, b, 0.08, 0.05, deep - 0.25, 0.0, tall - 0.05, -1.0, board);
        }
        if last {
            side(h, b, t - 0.08, 0.05, deep - 0.25, 0.0, tall - 0.05, 1.0, board);
        }
        return;
    }
    h.block(b, 0.0, 0.16, 0.0, deep - 0.2, 0.0, tall, board);
    h.block(b, t - 0.16, t, 0.0, deep - 0.2, 0.0, tall, board);
    h.block(b, 0.02, t - 0.02, deep - 0.2, deep, 0.0, tall, back);
    // the papers, not quite as high
    h.block(b, 0.3, t - 0.35, 0.3, deep - 0.9, 0.1, papers, pal.hex(0xa39a7e));
    let (l0, l1) = (tall * 0.44, tall * 0.9);
    h.block(b, t * 0.14, t * 0.86, deep - 0.05, deep + 0.06, l0, l1, pal.hex(0xaca48a));
    let ink = pal.hex(0x3b3630);
    for (at, wide) in [(0.84, 0.5), (0.76, 0.56), (0.69, 0.4), (0.56, 0.3)] {
        h.block(b, t * (0.5 - wide * 0.5), t * (0.5 + wide * 0.5), deep, deep + 0.11, tall * at - 0.09, tall * at + 0.09, ink);
    }
    b.mat = MAT_ENAMEL;
    let ring = |rad: f64, w: f64| round(h, t * 0.5, tall * 0.2, rad, w, 10);
    shell(b, &vec![ring(0.5, deep - 0.05), ring(0.5, deep + 0.12), ring(0.32, deep + 0.12), ring(0.3, deep + 0.03)], false, true, pal.hex(0x8d8c84));
    loft(b, &vec![ring(0.31, deep), ring(0.31, deep + 0.06)], true, pal.hex(0x1d1c1b));
    b.mat = MAT_PLAIN;
}

fn office(q: &Here, b: &mut Batch, pal: &Pal, c: &Cell, r: &mut Rolls, rough: bool) {
    let um = (c.u0 + c.u1) * 0.5;
    b.mat = MAT_PLAIN;
    match r.of(8) {
        0 | 1 | 2 => {
            // files, the last one leaning
            let t = 2.05;
            let tall = (c.tall * 0.98).min(9.6);
            let n = ((c.wide() / (t + 0.05)).floor() as usize).max(1);
            let board = pal.hex([0x5b5c5a, 0x4d5550, 0x5c4a40][r.of(3)]);
            for i in 0..n {
                let left = c.u0 + (t + 0.05) * i as f64;
                let ends = if rough { Some((i == 0, i + 2 >= n)) } else { None };
                if i > 0 && i + 1 == n && c.u1 - left > t + tall * 0.05 {
                    let by = ((c.u1 - left - t) / tall).min(0.2);
                    file(&q.moved(left + tall * by, c.w0, 0.0, 0.0).tipped(-by), b, pal, t, c.deep() - 0.4, tall, board, r, ends);
                } else {
                    file(&q.moved(left, c.w0, 0.0, 0.0), b, pal, t, c.deep() - r.between(0.0, 0.6), tall, board, r, ends);
                }
            }
        }
        3 | 4 => {
            // folders of card tied with tape, lying on one another
            let (hu, hw) = ((c.wide() * 0.48).min(4.6), c.deep() * 0.44);
            let mut z = 0.0;
            for _ in 0..6 {
                let t = r.between(0.5, 1.1);
                if z + t > c.tall {
                    break;
                }
                let g = q.moved(um + r.between(-0.2, 0.2), (c.w0 + c.w1) * 0.5, z, r.between(-0.06, 0.06));
                let card = pal.hex([0x8a7a58, 0x7c5f48, 0x6f7763, 0x927f62][r.of(4)]);
                if rough {
                    slab(&g, b, -hu + 0.3, hu - 0.3, -hw + 0.2, hw - 0.35, 0.1, t - 0.1, card.mix(pal.hex(0xaba288), 0.5));
                    lid(&g, b, -hu + 0.1, hu - 0.1, -hw + 0.1, hw - 0.1, t - 0.04, card);
                    z += t + 0.02;
                    continue;
                }
                g.block(b, -hu + 0.2, hu - 0.2, -hw + 0.1, hw - 0.25, 0.07, t - 0.07, pal.hex(0xaba288));
                g.block(b, -hu, hu, -hw, hw, 0.0, 0.08, card.scaled(0.85));
                g.block(b, -hu, hu, -hw, hw, t - 0.08, t, card);
                // the tape down its front
                g.block(b, -0.18, 0.18, hw - 0.1, hw + 0.08, 0.0, t, pal.hex(0xa39b84));
                z += t + 0.02;
            }
            if rough {
                return;
            }
            let bow = q.moved(um, (c.w0 + c.w1) * 0.5, z, 0.2);
            bow.block(b, -0.18, 0.18, -hw + 0.4, hw - 0.4, 0.0, 0.07, pal.hex(0xa39b84));
        }
        5 => {
            // boxes of index cards, their little labels
            b.mat = MAT_WOOD;
            let n = ((c.wide() / 4.6).floor() as usize).max(1);
            let wood = pal.hex([0x7a5c3c, 0x64492f][r.of(2)]);
            for i in 0..n {
                let u = c.u0 + 0.1 + 4.6 * i as f64;
                let (w0, w1) = (c.w0 + 0.4, c.w1 - 0.5);
                b.mat = MAT_WOOD;
                if rough {
                    q.stump(b, u + 0.1, u + 4.2, w0 + 0.1, w1 - 0.1, 0.0, 2.62, wood);
                    b.mat = MAT_PLAIN;
                    q.stump(b, u + 0.45, u + 3.85, w0 + 0.5, w1 - 0.5, 2.62, 3.45, pal.hex(0xa9a086));
                    continue;
                }
                q.block(b, u, u + 4.3, w0, w1, 0.0, 2.7, wood);
                b.mat = MAT_PLAIN;
                q.block(b, u + 0.35, u + 3.95, w0 + 0.4, w1 - 0.4, 2.6, 3.5, pal.hex(0xa9a086));
                for k in 0..3 {
                    let w = w0 + 1.2 + 2.0 * k as f64;
                    q.block(b, u + 0.5 + 1.0 * k as f64, u + 1.4 + 1.0 * k as f64, w, w + 0.12, 3.4, 3.95, pal.hex([0x7c4438, 0x55685e, 0x8c7a44][k]));
                }
                q.block(b, u + 1.1, u + 3.2, w1 - 0.1, w1 + 0.1, 1.2, 2.2, pal.hex(0xb0a88e));
                b.mat = MAT_ENAMEL;
                q.bar(b, &[[u + 1.7, w1, 0.75], [u + 1.7, w1 + 0.4, 0.75], [u + 2.6, w1 + 0.4, 0.75], [u + 2.6, w1, 0.75]], 0.09, 4, pal.hex(0x8a7440));
            }
        }
        6 => {
            // loose papers in a pile, not quite square
            let (hu, hw) = ((c.wide() * 0.46).min(3.9), c.deep() * 0.42);
            if rough {
                let wm = (c.w0 + c.w1) * 0.5;
                q.stump(b, um - hu + 0.8, um + hu - 0.8, wm - hw + 0.45, wm + hw - 0.45, 0.0, 2.5, pal.hex(0xa69c80));
                return;
            }
            for i in 0..5 {
                let g = q.moved(um + r.between(-0.35, 0.35), (c.w0 + c.w1) * 0.5, 0.52 * i as f64, r.between(-0.1, 0.1));
                g.block(b, -hu, hu, -hw, hw, 0.0, 0.5, pal.hex([0xa69c80, 0xb0a78e, 0x978d72][i % 3]));
            }
        }
        _ => standing(q, b, pal, c, c.u0, r, true, rough),
    }
    b.mat = MAT_PLAIN;
}

// Shelves of anything but books.
pub(crate) fn shelf_unit(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, tint: u32, form: Form) {
    let used = k.at.used;
    let h = here(k);
    let hd = k.d * 0.5;
    let wooden = used == roomuse::OFFICE || used == roomuse::STAFF || used == roomuse::CLASS || used == roomuse::MESS;
    let (body, back) = if wooden {
        (c.wood, c.wood_dark)
    } else if used == roomuse::SALES || used == roomuse::LAB {
        (pal.hex(0x928f80), pal.hex(0x74726a))
    } else {
        (pal.hex(0x585d55), pal.hex(0x42463f))
    };
    // a tall rack is open: one sees through it
    let open = !wooden && k.h >= 66.0;
    let rough = form == Form::Body;
    if form != Form::Goods {
        frame(k, b, &h, if wooden { MAT_WOOD } else { MAT_ENAMEL }, body, back, if wooden { c.wood_dark } else { body }, open, rough);
    }
    let count = shelves(k.h);
    let step = (k.h - 2.0) / count as f64;
    if used == roomuse::SALES && !rough {
        // the prices on the edges of the boards, here and there gone
        for s in 0..count {
            for i in 0..4 {
                let n = mix(tint, 300 + s as u32 * 8 + i);
                if n % 5 < 3 {
                    let u = -k.w * 0.5 + 3.0 + (k.w - 9.0) * (i as f64 + ((n >> 8) % 10) as f64 * 0.08) * 0.25;
                    h.block(b, u, u + 2.2, hd - 0.4, hd - 0.18, s as f64 * step + 0.55, s as f64 * step + 1.75, pal.hex(0xb0a682));
                    h.block(b, u + 0.4, u + 1.7, hd - 0.3, hd - 0.1, s as f64 * step + 1.0, s as f64 * step + 1.35, pal.hex(0x7a342a));
                }
            }
        }
    }
    let full = if used == roomuse::SALES {
        55
    } else if used == roomuse::LAB {
        65
    } else if used == roomuse::STORE || used == roomuse::BARN_STORE || used == roomuse::PARTS {
        75
    } else {
        84
    };
    let mut rows: Vec<Book> = Vec::new();
    books(k.w, k.h, tint, &mut rows);
    for i in 0..rows.len() {
        let q = rows[i];
        let n = mix(tint, 200u32.wrapping_add(i as u32));
        if q.u1 - q.u0 < 2.8 || n % 100 >= stock(pal, full) {
            continue;
        }
        let mut r = Rolls::new(n);
        let on = h.moved(0.0, 0.0, q.shelf as f64 * step + 1.6, 0.0);
        let cell = Cell { u0: q.u0, u1: q.u1, w0: -hd + 1.5, w1: hd - q.deep + 0.6, tall: q.tall };
        b.mat = MAT_PLAIN;
        if used == roomuse::SALES {
            sales(&on, b, pal, &cell, &mut r, rough);
        } else if used == roomuse::STORE || used == roomuse::BARN_STORE {
            store(&on, b, pal, &cell, &mut r, rough);
        } else if used == roomuse::PARTS {
            parts(&on, b, pal, &cell, &mut r, rough);
        } else if used == roomuse::LAB {
            lab(&on, b, pal, &cell, &mut r, rough);
        } else {
            office(&on, b, pal, &cell, &mut r, rough);
        }
    }
    b.mat = MAT_PLAIN;
}
