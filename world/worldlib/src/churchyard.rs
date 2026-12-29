// churchyard - the old graves beside and behind a church (church.rs, docs/design/church.md), in a low wall with an iron gate. They lie on
// the lot, outside the building: what stops people is obstacles (wharf.rs's collision), and they are drawn with the church's outside,
// near chunks only. Which grave is what follows from the lot alone.
//
// Places are the church's plan's, in units: x along the front, y from the back wall to the front.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_ROCK};
use fang::color::Color;
use worldgen::hash::mix;

use crate::church;
use crate::gfx::Pal;
use crate::housewalk::to_world;
use crate::obstacle::{Obstacle, KIND_FENCE};
use crate::shapes::quad_pts;
use crate::town::{Frame, HouseSpec};

pub const OUT: f64 = 82.0; // the wall stands so far beside the nave: inside the narrowest lot
pub const BACK: f64 = 56.0; // and so far behind it
const HIGH: f64 = 28.0; // the wall
const THICK: f64 = 9.0;
const GATE: f64 = 44.0; // the gap the gate leaves

pub const STONE: u8 = 0; // a headstone with a rounded head
pub const LEANING: u8 = 1; // one that has sunk to a side
pub const IRON: u8 = 2; // an iron cross on a stone foot

pub struct Grave {
    pub x: f64,
    pub y: f64,
    pub along: bool, // does its face look along y (behind the nave) rather than along x (beside it)?
    pub kind: u8,
    pub tall: f64,
    pub lean: f64,
}

// How far forward the churchyard comes.
pub fn front(s: &HouseSpec) -> f64 {
    (s.d * 0.55).round()
}

pub fn graves(s: &HouseSpec) -> Vec<Grave> {
    let seed = mix(s.lcx as i32 as u32, s.lcy as i32 as u32);
    let mut out: Vec<Grave> = Vec::new();
    let mut n = 0u32;
    let mut add = |out: &mut Vec<Grave>, x: f64, y: f64, along: bool| {
        n += 1;
        let r = mix(seed, 3100 + n);
        if r % 7 == 0 {
            return; // (nobody there)
        }
        let kind = if r % 5 == 1 { IRON } else if r % 5 == 2 { LEANING } else { STONE };
        let tall = 24.0 + ((r >> 4) % 12) as f64;
        let lean = if kind == LEANING { (((r >> 8) % 9) as f64 + 4.0) * if (r >> 12) % 2 == 0 { 1.0 } else { -1.0 } } else { 0.0 };
        let shift = ((r >> 16) % 9) as f64 - 4.0;
        out.push(Grave { x: x + if along { 0.0 } else { shift }, y: y + if along { shift * 0.5 } else { 0.0 }, along: along, kind: kind, tall: tall, lean: lean });
    };
    // a row down each side, and one behind, leaving the way out of the sacristy free
    let mut y = 14.0;
    while y < front(s) - 30.0 {
        add(&mut out, -48.0, y, false);
        add(&mut out, s.w + 48.0, y, false);
        y += 44.0;
    }
    let mut x = 26.0;
    while x < 260.0 {
        add(&mut out, x, -32.0, true);
        x += 46.0;
    }
    out
}

// The stretches of the low wall, each (x0, x1, y0, y1): behind, down the sides, and across the front with the gate's gap on the side
// of the sacristy.
pub fn walls(s: &HouseSpec) -> Vec<[f64; 4]> {
    let f = front(s);
    let (l, r) = (-OUT, s.w + OUT);
    let gate = s.w + 18.0;
    vec![
        [l, r, -BACK, -BACK + THICK],
        [l, l + THICK, -BACK + THICK, f],
        [r - THICK, r, -BACK + THICK, f],
        [l + THICK, -1.0, f - THICK, f],
        [s.w + 1.0, gate, f - THICK, f],
        [gate + GATE, r - THICK, f - THICK, f],
    ]
}

fn place(s: &HouseSpec, x: f64, y: f64) -> (f64, f64) {
    (s.shift - s.w * 0.5 + x, s.front_b - s.d + y)
}

// A solid slab between two quads that may lean: its foot (`w` by `t` at (x, y)) and its head moved by `lean` along x of its face.
fn slab(b: &mut Batch, fr: &Frame, s: &HouseSpec, g: &Grave, w: f64, t: f64, z0: f64, z1: f64, w1: f64, lean: f64, col: Color) {
    let (x, y) = (g.x, g.y);
    // (u across the face, v through it)
    let p = |u: f64, v: f64, z: f64| {
        let k = ((z - z0) / g.tall).max(0.0);
        let u = u + lean * k;
        let (a, f) = if g.along { place(s, x + u, y + v) } else { place(s, x + v, y + u) };
        fr.at(a, f, z)
    };
    let low = [p(-w, -t, z0), p(w, -t, z0), p(w, t, z0), p(-w, t, z0)];
    let high = [p(-w1, -t, z1), p(w1, -t, z1), p(w1, t, z1), p(-w1, t, z1)];
    let inside = p(0.0, 0.0, (z0 + z1) * 0.5);
    for i in 0..4 {
        let j = (i + 1) % 4;
        quad_pts(b, low[i], low[j], high[j], high[i], inside, col);
    }
    quad_pts(b, high[0], high[1], high[2], high[3], inside, col);
}

pub(crate) fn draw(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let base = s.base;
    let stone = [pal.hex(0x8d8a80), pal.hex(0x77766e), pal.hex(0xa09c8e), pal.hex(0x6e7266)];
    let iron = pal.hex(0x2e2d2b);
    let mound = pal.hex(0x5c5a41);
    for (n, g) in graves(s).iter().enumerate() {
        let col = stone[(n * 3 + (g.tall as usize)) % 4];
        b.mat = MAT_ROCK;
        // the mound before it, towards the church
        let (a, f) = place(s, g.x, g.y);
        if g.along {
            fr.cuboid(b, a - 9.0, a + 9.0, f + 5.0, f + 22.0, base - 16.0, base + 2.5, mound);
        } else {
            let way = if g.x < 0.0 { 1.0 } else { -1.0 };
            fr.cuboid(b, a.min(a + way * 5.0).min(a + way * 26.0), a.max(a + way * 5.0).max(a + way * 26.0), f - 9.0, f + 9.0, base - 16.0, base + 2.5, mound);
        }
        if g.kind == IRON {
            slab(b, fr, s, g, 7.0, 5.0, base - 16.0, base + 6.0, 6.0, 0.0, col);
            b.mat = MAT_PLAIN;
            let top = base + g.tall + 8.0;
            slab(b, fr, s, g, 1.1, 1.0, base + 6.0, top, 1.1, 0.0, iron);
            slab(b, fr, s, g, 8.0, 0.8, top - 10.0, top - 8.0, 8.0, 0.0, iron);
            slab(b, fr, s, g, 2.6, 1.3, top, top + 2.0, 2.6, 0.0, iron);
        } else {
            let top = base + g.tall;
            slab(b, fr, s, g, 9.0, 3.5, base - 16.0, top - 5.0, 9.0, g.lean, col);
            // (its head rounded off)
            let head = Grave { x: g.x + if g.along { g.lean } else { 0.0 }, y: g.y + if g.along { 0.0 } else { g.lean }, along: g.along, kind: g.kind, tall: g.tall, lean: 0.0 };
            slab(b, fr, s, &head, 9.0, 3.5, top - 5.0, top, 5.0, 0.0, col);
        }
    }
    // the low wall with its coping
    for q in walls(s) {
        let (a0, f0) = place(s, q[0], q[2]);
        let (a1, f1) = place(s, q[1], q[3]);
        b.mat = MAT_CONCRETE;
        fr.cuboid(b, a0, a1, f0, f1, base - 24.0, base + HIGH - 4.0, pal.hex(0xa8a291));
        b.mat = MAT_ROCK;
        fr.cuboid(b, a0 - 0.6, a1 + 0.6, f0 - 0.6, f1 + 0.6, base + HIGH - 4.0, base + HIGH, pal.hex(0x7c7a70));
    }
    // the iron gate between two posts, one leaf swung open inwards
    b.mat = MAT_CONCRETE;
    let f = front(s);
    let gate = s.w + 18.0;
    for x in [gate - 3.0, gate + GATE - 9.0] {
        let (a, p) = place(s, x, f - THICK - 1.5);
        fr.cuboid(b, a, a + 12.0, p, p + THICK + 3.0, base - 16.0, base + 42.0, pal.hex(0x9b9585));
    }
    b.mat = MAT_PLAIN;
    for leaf in 0..2 {
        // leaf 0 is shut in the plane of the wall, leaf 1 stands open along it into the yard
        for k in 0..5 {
            let along = 2.0 + 4.0 * (k as f64);
            let (x, y) = if leaf == 0 { (gate + 9.0 + along, f - 4.5) } else { (gate + GATE - 11.5, f - THICK - 2.0 - along) };
            let (a, p) = place(s, x, y);
            fr.cuboid(b, a - 0.8, a + 0.8, p - 0.8, p + 0.8, base + 3.0, base + 33.0 + if k % 2 == 0 { 3.0 } else { 0.0 }, iron);
        }
        for z in [8.0, 27.0] {
            let (x0, x1, y0, y1) = if leaf == 0 { (gate + 9.0, gate + 30.0, f - 5.0, f - 4.0) } else { (gate + GATE - 12.0, gate + GATE - 11.0, f - THICK - 22.0, f - THICK - 2.0) };
            let (a0, f0) = place(s, x0, y0);
            let (a1, f1) = place(s, x1, y1);
            fr.cuboid(b, a0, a1, f0, f1, base + z, base + z + 2.0, iron);
        }
    }
    b.mat = MAT_PLAIN;
}

// The graves and the wall stop walker and car, as garden things do.
pub fn collision(s: &HouseSpec, obs: &mut Vec<Obstacle>) {
    if !church::is(s.civic) {
        return;
    }
    let mut add = |x0: f64, x1: f64, y0: f64, y1: f64, high: f64| {
        let (a, f) = place(s, (x0 + x1) * 0.5, (y0 + y1) * 0.5);
        let mut o = Obstacle::new(KIND_FENCE);
        let (x, y) = to_world(s, a, f);
        o.x = x;
        o.y = y;
        o.ux = -s.fy;
        o.uy = s.fx;
        o.hu = (x1 - x0) * 0.5;
        o.hv = (y1 - y0) * 0.5;
        o.z0 = s.base - 30.0;
        o.top = s.base + high;
        obs.push(o);
    };
    for q in walls(s) {
        add(q[0], q[1], q[2], q[3], HIGH);
    }
    for g in graves(s) {
        let (w, t) = if g.kind == IRON { (7.0, 5.0) } else { (9.0, 3.5) };
        let (hx, hy) = if g.along { (w, t) } else { (t, w) };
        add(g.x - hx, g.x + hx, g.y - hy, g.y + hy, g.tall);
    }
    // the gate's posts
    let f = front(s);
    let gate = s.w + 18.0;
    for x in [gate - 3.0, gate + GATE - 9.0] {
        add(x, x + 12.0, f - THICK - 1.5, f + 1.5, 42.0);
    }
}
