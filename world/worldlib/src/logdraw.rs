// logdraw - felled trees of the plain look (docs/design/destruction.md, "Trees"), in both renderers: a stump with a light top, and the log made
// of boxes as a falling tree is (survive_debris.rs), leaning as far as it has come, without the lengths that have been taken. The branching
// trees of the richer look are worldvk's (timberdraw.rs). Also the notch of an axe in a plain trunk.

use fang::batch::Batch;
use fang::color::Color;
use fang::math::{cos, sin, Vec3};

use crate::logs::{Log, Notch};
use crate::shapes::{pt, quad_pts};
use crate::survive_debris::beam;
use crate::world::World;

const FAR: f64 = 10000.0; // game units: farther off none is drawn
const BARK: Color = Color { r: 98, g: 76, b: 56 };
const WOOD: Color = Color { r: 196, g: 164, b: 118 };
const UNDER: Color = Color { r: 150, g: 112, b: 70 };

fn log(out: &mut Batch, l: &Log, ox: f64, oy: f64) {
    // the stump
    let stand = |h: f64, p: f64, q: f64| -> Vec3 { pt(l.x - ox + l.ux * p - l.uy * q, l.z + h, l.y - oy + l.uy * p + l.ux * q) };
    beam(out, &stand, -3.0, l.cut, l.r * 0.95, 0.0, 0.0, BARK);
    beam(out, &stand, l.cut, l.cut + 0.6, l.r * 0.8, 0.0, 0.0, WOOD);
    if l.is_stump() {
        return;
    }
    let lean = l.lean() as f32;
    let (s, c) = (sin(lean) as f64, cos(lean) as f64);
    // a point `h` up the trunk, `q` to its side and `p` before it
    let at = |h: f64, p: f64, q: f64| -> Vec3 {
        let m = l.point(h);
        pt(m[0] - ox + l.ux * c * p - l.uy * q, m[2] - s * p, m[1] - oy + l.uy * c * p + l.ux * q)
    };
    for k in 0..l.n {
        if !l.has(k) {
            continue;
        }
        let (h0, h1) = l.ends(k);
        let w = l.thick((h0 + h1) * 0.5) * 0.9;
        beam(out, &at, h0, h1, w, 0.0, 0.0, BARK);
        // where it has been cut, the wood shows
        if k == 0 || !l.has(k - 1) {
            beam(out, &at, h0 - 0.6, h0, w * 0.85, 0.0, 0.0, WOOD);
        }
        if k + 1 < l.n && !l.has(k + 1) {
            beam(out, &at, h1, h1 + 0.6, w * 0.85, 0.0, 0.0, WOOD);
        }
    }
    // boughs with their leaves, each a flat box to one side of the trunk
    for k in 0..7 {
        let h = l.high * (0.42 + 0.08 * (k as f64));
        if !l.has(l.length_at(h + l.high * 0.045)) {
            continue;
        }
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        let wide = l.high * (0.20 - 0.018 * (k as f64));
        beam(out, &at, h, h + l.high * 0.09, wide * 0.5, side * wide * 0.45, if k % 3 == 0 { wide * 0.3 } else { -wide * 0.2 }, if k % 2 == 0 { Color::rgb(70, 104, 52) } else { Color::rgb(58, 90, 46) });
    }
}

// The notch in a plain trunk, on the side the blows came from: two faces of bare wood, wider and taller the deeper it goes.
pub fn notch(n: &Notch, ground: f64, ox: f64, oy: f64, out: &mut Batch) {
    let deep = (1.0 - n.left).max(0.05).min(1.0);
    let half = n.r * (0.4 + 0.6 * deep);
    let tall = n.r * (0.3 + 0.9 * deep);
    let front = n.r * 1.04 + 0.6;
    // a point `q` to the side of the notch's middle, `h` above it, `p` out of the trunk's middle towards the blows
    let at = |q: f64, h: f64, p: f64| -> Vec3 { pt(n.x - ox - n.ux * p - n.uy * q, ground + n.up + h, n.y - oy - n.uy * p + n.ux * q) };
    let inside = at(0.0, 0.0, 0.0);
    quad_pts(out, at(-half, 0.0, front), at(half, 0.0, front), at(half * 0.6, tall * 0.55, front), at(-half * 0.6, tall * 0.55, front), inside, UNDER);
    quad_pts(out, at(-half, 0.0, front), at(half, 0.0, front), at(half * 0.6, -tall * 0.45, front), at(-half * 0.6, -tall * 0.45, front), inside, WOOD);
}

impl World {
    // The felled trees of the plain look round (x, y).
    pub fn draw_logs(&self, x: f64, y: f64, ox: f64, oy: f64, out: &mut Batch) {
        for l in self.logs.list.iter() {
            if l.tree.is_none() && (l.x - x).abs() < FAR && (l.y - y).abs() < FAR {
                log(out, l, ox, oy);
            }
        }
    }
}
