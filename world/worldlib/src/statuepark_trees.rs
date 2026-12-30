// statuepark_trees - the poplars of the park (statuepark.rs): planted in rows, and trees like all others of the richer look (grove.rs), with
// branches and leaves, that fall when they are cut. A chunk lists its own (`add`), the view beyond the chunks asks for the same (farforest.rs).
// Without that look they are statuepark.rs's plain ones, in the same places.

use fang::color::Color;
use worldgen::edits::{self, Edits};
use worldgen::places::Park;

use crate::eztree::{ALDER, VARIANTS};
use crate::gfx::Pal;
use crate::grove::{self, Grove, GroveTree};
use crate::obstacle::Obstacle;
use crate::shapes::jit;

// Rows: from, to, how far apart, how far from the axis, the terrace.
const ROWS: [(f64, f64, f64, f64, usize); 7] = [
    (6990.0, 7730.0, 148.0, 330.0, 3),
    (6990.0, 7730.0, 148.0, 470.0, 3),
    (8330.0, 8730.0, 200.0, 1100.0, 4),
    (3600.0, 5360.0, 220.0, 980.0, 1),
    (1900.0, 2900.0, 200.0, 820.0, 0),
    (6010.0, 6370.0, 180.0, 800.0, 2),
    (7010.0, 7670.0, 220.0, 1100.0, 3),
];

#[derive(Clone, Copy)]
pub struct Planted {
    pub a: f64, // its place in the park's frame
    pub o: f64,
    pub x: f64, // and in the world
    pub y: f64,
    pub z: f64,
    pub high: f64,
    pub seed: u32,
}

pub fn all(park: &Park) -> Vec<Planted> {
    let mut out = Vec::new();
    for k in 0..ROWS.len() {
        let (from, to, gap, o, on) = ROWS[k];
        let n = ((to - from) / gap).round() as i32;
        for i in 0..n + 1 {
            for s in [-1.0f64, 1.0] {
                let seed = (k as u32) * 100 + (i as u32) * 2 + if s > 0.0 { 1 } else { 0 };
                // one here and there is gone
                if jit(77, seed) > 0.9 {
                    continue;
                }
                // (planted in a line, but nothing grows quite straight up from it)
                let a = from + (to - from) * (i as f64) / (n as f64) + 7.0 * jit(seed, 6);
                let o = s * o + 6.0 * jit(seed, 7);
                let (x, y) = park.at.at(a, o);
                out.push(Planted { a: a, o: o, x: x, y: y, z: park.terraces[on].z, high: 560.0 + 90.0 * jit(seed, 1), seed: seed });
            }
        }
    }
    out
}

// The tree as the forest's are listed, at (lx, ly) of whoever lists it. Its leaves are an alder's, short level boughs all the way up one straight
// trunk, drawn in to a poplar's column.
pub fn grown(pal: &Pal, t: &Planted, lx: f64, ly: f64, h: f64) -> GroveTree {
    let r = |k: u32| 0.5 + 0.5 * jit(t.seed, k);
    let dead = jit(78, t.seed) > 0.9;
    let leaf: Color = pal.hex(0x5c7236).mix(pal.hex(0x82904a), r(3) as f32);
    GroveTree {
        x: lx as f32,
        y: ly as f32,
        h: h as f32,
        height: t.high as f32,
        spread: (0.60 + 0.10 * jit(t.seed, 2)) as f32,
        species: ALDER as u8,
        variant: ((r(4) * (VARIANTS as f64)) as usize).min(VARIANTS - 1) as u8,
        turn: (r(5) * 255.0) as u8,
        leaf: leaf.scaled((0.95 + 0.08 * jit(t.seed, 8)) as f32),
        bark: pal.hex(0x77705f).scaled((1.0 + 0.10 * jit(t.seed, 9)) as f32),
        thin: if dead { 0.0 } else { (0.86 + 0.14 * jit(t.seed, 10)) as f32 },
    }
}

// Those of a chunk, on its ground `h`, with what stops people and aircraft where it is a near one.
pub fn add(park: &Park, pal: &Pal, edits: &Edits, h: &dyn Fn(f64, f64) -> f64, cx: i32, cy: i32, detail: bool, obs: &mut Vec<Obstacle>, wood: &mut Grove) {
    let (ox, oy) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
    let (mx, my) = park.at.at(4500.0, 0.0);
    if !pal.forest || (mx - ox - 500.0).abs().max((my - oy - 500.0).abs()) > 6500.0 {
        return;
    }
    for t in all(park).iter() {
        let (lx, ly) = (t.x - ox, t.y - oy);
        if lx < 0.0 || ly < 0.0 || lx >= 1000.0 || ly >= 1000.0 || edits.gone(edits::TREE, t.x, t.y) {
            continue;
        }
        let tree = grown(pal, t, lx, ly, h(lx, ly));
        if detail {
            obs.push(grove::obstacle(&tree, t.x, t.y));
        }
        wood.add(tree);
    }
}
