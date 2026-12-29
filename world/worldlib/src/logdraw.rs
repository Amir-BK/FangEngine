// logdraw - felled trees of the plain look (docs/design/destruction.md, "Trees"), in both renderers: a stump with a light top, and the log made
// of boxes as a falling tree is (survive_debris.rs), leaning as far as it has come, without the lengths that have been taken; where it broke in two,
// a few splinters stand out of each end. The branching
// trees of the richer look are worldvk's (timberdraw.rs). Also the notch of an axe in a plain trunk.

use fang::batch::Batch;
use crate::mats::MAT_ENAMEL;
use fang::color::Color;
use fang::math::Vec3;

use crate::logs::{Log, Notch};
use crate::shapes::{beam, pt, quad_pts};
use crate::world::World;

const FAR: f64 = 10000.0; // game units: farther off none is drawn
const BARK: Color = Color { r: 98, g: 76, b: 56 };
const WOOD: Color = Color { r: 196, g: 164, b: 118 };
const METAL: Color = Color { r: 61, g: 68, b: 72 };
const GLASS: Color = Color { r: 168, g: 164, b: 146 };
const UNDER: Color = Color { r: 150, g: 112, b: 70 };
const CHAR: Color = Color { r: 34, g: 28, b: 24 };      // of one that has burnt: its bark
const CHARRED: Color = Color { r: 52, g: 42, b: 34 };   // and its wood

// The splinters where the trunk broke before its length `k`, out of the end at `h` of one `w` thick: the part below it reaches up (`up` 1), the
// part above down (-1), and where one's is long the other's is short.
fn torn(out: &mut Batch, at: &dyn Fn(f64, f64, f64) -> Vec3, l: &Log, k: u8, h: f64, w: f64, up: f64) {
    let wood = if l.burnt { CHARRED } else { WOOD };
    let long = (l.thick(h) * 3.6).min(40.0);
    let bits = l.x.to_bits().wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ l.y.to_bits().wrapping_add(k as u64);
    let drawn = bits.wrapping_mul(0xff51_afd7_ed55_8ccd) >> 40;
    for (i, (q, p)) in [(-0.55, 0.25), (0.5, -0.35), (0.1, 0.55)].iter().enumerate() {
        let f = 0.25 + 0.75 * (((drawn >> (i * 8)) & 255) as f64) / 255.0;
        let f = if up > 0.0 { f } else { 1.25 - f };
        beam(out, at, h, h + up * long * f, w * 0.22, q * w, p * w, wood);
    }
}

// A street lamp that has come down, made as townprops.rs makes one that stands (its light is out): the post, its thick foot, the arm and the head.
fn post(out: &mut Batch, l: &Log, ox: f64, oy: f64) {
    let was = out.mat;
    out.mat = MAT_ENAMEL;
    if l.part == 0 {
        let stand = |h: f64, p: f64, q: f64| -> Vec3 { pt(l.x - ox + p, l.z + h, l.y - oy + q) };
        beam(out, &stand, -3.0, l.cut * 0.7, 4.8, 0.0, 0.0, METAL);
        beam(out, &stand, l.cut * 0.7, l.cut, 1.4, 2.2, 1.0, METAL);
        beam(out, &stand, l.cut * 0.7, l.cut * 0.85, 1.4, -2.0, -1.6, METAL);
    }
    let lie = l.now();
    let side = l.post as f64;
    // a point `h` up the post, `q` along its arm and `p` across
    let at = |h: f64, p: f64, q: f64| -> Vec3 {
        let m = lie.point(h);
        pt(m[0] - ox + lie.ux * lie.up * p - lie.uy * q * side, m[2] - lie.out * p, m[1] - oy + lie.uy * lie.up * p + lie.ux * q * side)
    };
    for k in 0..l.n {
        if l.has(k) {
            let (h0, h1) = l.ends(k);
            beam(out, &at, h0, h1, l.r, 0.0, 0.0, METAL);
        }
    }
    if l.has(l.n - 1) {
        let top = l.high;
        for k in 0..4 {
            beam(out, &at, top - 5.0, top - 1.0, 4.2, 4.0 + 7.5 * k as f64, 0.0, METAL);
        }
        for k in 0..2 {
            beam(out, &at, top - 9.0, top - 2.0, 5.5, 27.0 + 8.0 * k as f64, 0.0, METAL);
            beam(out, &at, top - 11.0, top - 9.0, 4.4, 27.0 + 8.0 * k as f64, 0.0, GLASS);
        }
    }
    out.mat = was;
}

fn log(out: &mut Batch, l: &Log, ox: f64, oy: f64) {
    if l.post != 0 {
        post(out, l, ox, oy);
        return;
    }
    let (bark, wood, under) = if l.burnt { (CHAR, CHARRED, CHARRED) } else { (BARK, WOOD, UNDER) };
    // the stump
    if l.part == 0 {
        let stand = |h: f64, p: f64, q: f64| -> Vec3 { pt(l.x - ox + l.ux * p - l.uy * q, l.z + h, l.y - oy + l.uy * p + l.ux * q) };
        beam(out, &stand, -3.0, l.cut, l.r * 0.95, 0.0, 0.0, bark);
        beam(out, &stand, l.cut, l.cut + 0.6, l.r * 0.8, 0.0, 0.0, wood);
    }
    if l.is_stump() {
        return;
    }
    let lie = l.now();
    // a point `h` up the trunk, `q` to its side and `p` before it
    let at = |h: f64, p: f64, q: f64| -> Vec3 {
        let m = lie.point(h);
        pt(m[0] - ox + lie.ux * lie.up * p - lie.uy * q, m[2] - lie.out * p, m[1] - oy + lie.uy * lie.up * p + lie.ux * q)
    };
    for k in 0..l.n {
        if !l.has(k) {
            continue;
        }
        let (h0, h1) = l.ends(k);
        let w = l.thick((h0 + h1) * 0.5) * 0.9;
        beam(out, &at, h0, h1, w, 0.0, 0.0, bark);
        // where it has been cut, the wood shows; where it broke, it is torn
        if k == l.first && k > 0 {
            torn(out, &at, l, k, h0, w, -1.0);
            beam(out, &at, h0 - 0.6, h0, w * 0.6, 0.0, 0.0, under);
        } else if k == 0 || !l.has(k - 1) {
            beam(out, &at, h0 - 0.6, h0, w * 0.85, 0.0, 0.0, wood);
        }
        if k + 1 == l.end && l.end < l.n {
            torn(out, &at, l, k + 1, h1, w, 1.0);
            beam(out, &at, h1, h1 + 0.6, w * 0.6, 0.0, 0.0, under);
        } else if k + 1 < l.n && !l.has(k + 1) {
            beam(out, &at, h1, h1 + 0.6, w * 0.85, 0.0, 0.0, wood);
        }
    }
    // boughs with their leaves, each a flat box to one side of the trunk
    if l.burnt {
        return;
    }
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
