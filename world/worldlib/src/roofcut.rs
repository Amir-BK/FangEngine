// roofcut - how a hole in a roof (roofs.rs) looks. The house is drawn whole first, closed (town.rs, add_house) or with its rooms (add_open_house); then the
// hole's shapes are cut, straight down, out of the triangles of its roof and of the ceiling under it, and what a torn roof shows is added: the edge of
// the covering with its thickness, broken rafters and laths, what lies under the roof, plaster hanging into the room and what came down. The closed
// house and the open one get the same, so that nothing jumps when one takes the other's place. Which triangles are roof is told from where they lie
// (on the slopes of town.rs' roof, or on the flat one), so every kind of building that has such a roof can be opened.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_BRICK, MAT_INDOOR, MAT_PLASTER, MAT_SHINGLE, MAT_TILE, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::terrain::Ctx;

use crate::barn;
use crate::gfx::Pal;
use crate::housewalk::{to_world, HouseWalk, GROUND_UP, OUTER_T};
use crate::roofs::{RoofHole, Shape, CORNERS};
use crate::shapes::{quad_pts, tri_pts, SCALE};
use crate::town::{self, Frame, HouseSpec, ROOF_THICK};

pub const CEIL: f64 = 0.85; // the ceiling's hole is so large, of the roof's

const RAFTER: f64 = 52.0; // from one rafter to the next
const BATTEN: f64 = 34.0;
const JOIST: f64 = 50.0;

const OLD_WOOD: u32 = 0x6b4f36;
const BOARDS: u32 = 0x9a7b58;
const SPLINTER: u32 = 0xcaa977;
const LATH: u32 = 0xae9064;
const FELT: u32 = 0x35302c;
const DUST: u32 = 0x9b8a72;
const PLASTER_WHITE: u32 = 0xd8d2c4;
const DARK_ROOM: u32 = 0x39322b;

// A point of a house: along its front (a), forward (f) and the height, game units.
type P = [f64; 3];

// The house's roof as town.rs has it: `u` runs along the ridge and `v` across it from the middle (a flat roof: along the front and forward).
pub struct Roof {
    pub pitched: bool,
    ridge_lat: bool,
    am: f64,
    fm: f64,
    pub span: f64, // half of what a slope falls over
    pub len: f64,  // half the ridge, overhang included
    pub over: f64, // the eaves past the walls
    pub top: f64,
    pub rise: f64,
    hw: f64, // half the footprint
    hd: f64,
}

impl Roof {
    pub fn new(s: &HouseSpec) -> Roof {
        let am = s.shift;
        let fm = s.front_b - s.d * 0.5;
        let lat = !s.pitched || s.ridge_lat;
        let rise = if s.pitched { town::far_rise(s) } else { 0.0 };
        let span = if lat { s.d * 0.5 } else { s.w * 0.5 };
        let len = (if lat { s.w * 0.5 } else { s.d * 0.5 }) + if s.pitched { 18.0 } else { 0.0 };
        let over = if s.pitched { (12.0 / (rise / span)).min(26.0).max(8.0) } else { 0.0 };
        Roof { pitched: s.pitched, ridge_lat: lat, am: am, fm: fm, span: span, len: len, over: over, top: s.top(), rise: rise, hw: s.w * 0.5, hd: s.d * 0.5 }
    }

    pub fn uv(&self, a: f64, f: f64) -> (f64, f64) {
        if self.ridge_lat { (a - self.am, f - self.fm) } else { (f - self.fm, a - self.am) }
    }

    pub fn af(&self, u: f64, v: f64) -> (f64, f64) {
        if self.ridge_lat { (self.am + u, self.fm + v) } else { (self.am + v, self.fm + u) }
    }

    // The underside of the covering over (a, f); the covering is `thick` above it.
    pub fn under(&self, a: f64, f: f64) -> f64 {
        if !self.pitched {
            return self.top - 0.6;
        }
        let (_u, v) = self.uv(a, f);
        self.top + self.rise * (1.0 - v.abs() / self.span)
    }

    pub fn thick(&self) -> f64 {
        if self.pitched { ROOF_THICK } else { 5.0 }
    }

    // How far the covering reaches from the middle, along the ridge and across it.
    fn reach(&self) -> (f64, f64) {
        if self.pitched { (self.len, self.span + self.over) } else { (self.len - 8.0, self.span - 8.0) }
    }
}

// What a triangle is, by where it lies.
const NOT_ROOF: u8 = 0;
const COVERING: u8 = 1; // the upper side: tiles, a flat roof's sheet
const ROOFING: u8 = 2;  // the rest of the roof: the boards under them, the boards of its edges
const CEILING: u8 = 3;

fn kind(r: &Roof, t: &[P; 3], mat: u8, wall_mat: u8) -> u8 {
    let e = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
    let g = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
    let n = [e[1] * g[2] - e[2] * g[1], e[2] * g[0] - e[0] * g[2], e[0] * g[1] - e[1] * g[0]];
    let long = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if long < 1.0e-6 {
        return NOT_ROOF;
    }
    let up = n[2].abs() / long;
    let level = up > 0.998;
    if level && t.iter().all(|p| (p[2] - (r.top - 1.0)).abs() < 0.3) {
        return CEILING;
    }
    if t.iter().any(|p| (p[0] - r.am).abs() > r.hw + 40.0 || (p[1] - r.fm).abs() > r.hd + 40.0) {
        return NOT_ROOF;
    }
    if up < 0.05 && mat & 31 == wall_mat {
        return NOT_ROOF; // a gable
    }
    if r.pitched {
        if level || t.iter().any(|p| { let h = p[2] - r.under(p[0], p[1]); h < -5.5 || h > ROOF_THICK + 1.6 }) {
            return NOT_ROOF;
        }
        if t.iter().all(|p| p[2] - r.under(p[0], p[1]) > ROOF_THICK - 1.5) { COVERING } else { ROOFING }
    } else {
        if t.iter().any(|p| p[2] < r.top - 0.6 || p[2] > r.top + 8.5) {
            return NOT_ROOF;
        }
        if level && t.iter().all(|p| p[2] > r.top + 2.0) { COVERING } else { ROOFING }
    }
}

// How far (a, f) is to the inner side of the edge from p to q, of a shape whose corners have the inside on their left.
fn side(p: (f64, f64), q: (f64, f64), a: f64, f: f64) -> f64 {
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    (dx * (f - p.1) - dy * (a - p.0)) / (dx * dx + dy * dy).sqrt().max(1.0e-9)
}

// The part of a flat piece inside the edge p..q and the part outside it.
fn split(poly: &Vec<P>, p: (f64, f64), q: (f64, f64)) -> (Vec<P>, Vec<P>) {
    let mut yes: Vec<P> = Vec::new();
    let mut no: Vec<P> = Vec::new();
    for k in 0..poly.len() {
        let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
        let (da, db) = (side(p, q, a[0], a[1]), side(p, q, b[0], b[1]));
        if da >= 0.0 {
            yes.push(a);
        }
        if da <= 0.0 {
            no.push(a);
        }
        if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
            let t = da / (da - db);
            let m = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
            yes.push(m);
            no.push(m);
        }
    }
    (yes, no)
}

// Twice the area of a flat piece.
fn size(poly: &[P]) -> f64 {
    let mut sum = [0.0f64; 3];
    for k in 1..poly.len().max(1) - 1 {
        let (a, b, c) = (poly[0], poly[k], poly[k + 1]);
        let e = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let g = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        sum[0] += e[1] * g[2] - e[2] * g[1];
        sum[1] += e[2] * g[0] - e[0] * g[2];
        sum[2] += e[0] * g[1] - e[1] * g[0];
    }
    (sum[0] * sum[0] + sum[1] * sum[1] + sum[2] * sum[2]).sqrt()
}

fn shape_box(s: &Shape) -> [f64; 4] {
    let (mut lo_a, mut hi_a, mut lo_f, mut hi_f) = (s.p[0].0, s.p[0].0, s.p[0].1, s.p[0].1);
    for i in 1..CORNERS {
        lo_a = lo_a.min(s.p[i].0);
        hi_a = hi_a.max(s.p[i].0);
        lo_f = lo_f.min(s.p[i].1);
        hi_f = hi_f.max(s.p[i].1);
    }
    [lo_a, hi_a, lo_f, hi_f]
}

// Could the shape box [lo_a, hi_a, lo_f, hi_f] and a flat piece with these least and most of a and f have any of each other?
fn reaches_box(box_: [f64; 4], lo: (f64, f64), hi: (f64, f64)) -> bool {
    box_[1] > lo.0 && box_[0] < hi.0 && box_[3] > lo.1 && box_[2] < hi.1
}

// Takes a convex shape out of the pieces. True if there was any of them in it.
fn less(parts: &mut Vec<Vec<P>>, shape: &Shape) -> bool {
    let mut out: Vec<Vec<P>> = Vec::new();
    let mut took = false;
    for n in 0..parts.len() {
        // (the outside of the edges first: a piece that is wholly beside one of them stays as it is)
        let mut apart = false;
        for i in 0..CORNERS {
            let (p, q) = (shape.p[i], shape.p[(i + 1) % CORNERS]);
            if parts[n].iter().all(|c| side(p, q, c[0], c[1]) <= 0.001) {
                apart = true;
                break;
            }
        }
        if apart {
            out.push(parts[n].clone());
            continue;
        }
        let mut rest = parts[n].clone();
        let mut outside: Vec<Vec<P>> = Vec::new();
        for i in 0..CORNERS {
            let (inside, beyond) = split(&rest, shape.p[i], shape.p[(i + 1) % CORNERS]);
            if beyond.len() >= 3 && size(&beyond) > 0.6 {
                outside.push(beyond);
            }
            rest = inside;
            if rest.len() < 3 {
                break;
            }
        }
        if rest.len() >= 3 && size(&rest) > 0.6 {
            took = true;
            for p in outside {
                out.push(p);
            }
        } else {
            out.push(parts[n].clone());
        }
    }
    *parts = out;
    took
}

// From where to where, of 0 to 1, the line from p to q is inside the shape.
fn within(shape: &Shape, p: (f64, f64), q: (f64, f64)) -> Option<(f64, f64)> {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for i in 0..CORNERS {
        let (e0, e1) = (shape.p[i], shape.p[(i + 1) % CORNERS]);
        let (v0, v1) = (side(e0, e1, p.0, p.1), side(e0, e1, q.0, q.1));
        if v0 < 0.0 && v1 < 0.0 {
            return None;
        }
        if v0 < 0.0 {
            t0 = t0.max(v0 / (v0 - v1));
        } else if v1 < 0.0 {
            t1 = t1.min(v0 / (v0 - v1));
        }
    }
    if t1 - t0 > 1.0e-6 { Some((t0, t1)) } else { None }
}

// The stretches of the line from p to q that are in one of the shapes, in order.
fn covered(shapes: &[Shape], p: (f64, f64), q: (f64, f64)) -> Vec<(f64, f64)> {
    let mut list: Vec<(f64, f64)> = Vec::new();
    for s in shapes.iter() {
        if let Some(iv) = within(s, p, q) {
            let mut i = 0;
            while i < list.len() && list[i].0 < iv.0 {
                i += 1;
            }
            list.insert(i, iv);
        }
    }
    let mut out: Vec<(f64, f64)> = Vec::new();
    for iv in list {
        match out.last_mut() {
            Some(l) if iv.0 <= l.1 + 1.0e-6 => l.1 = l.1.max(iv.1),
            _ => out.push(iv),
        }
    }
    out
}

fn mix(p: (f64, f64), q: (f64, f64), t: f64) -> (f64, f64) {
    (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t)
}

// The edge of the union of the shapes: stretches from p to q with the hole on their left.
fn outline(shapes: &[Shape], away: &[Shape]) -> Vec<((f64, f64), (f64, f64))> {
    let mut out: Vec<((f64, f64), (f64, f64))> = Vec::new();
    for i in 0..shapes.len() {
        for k in 0..CORNERS {
            let (p, q) = (shapes[i].p[k], shapes[i].p[(k + 1) % CORNERS]);
            let mut others: Vec<Shape> = away.to_vec();
            for j in 0..shapes.len() {
                if j != i {
                    others.push(shapes[j]);
                }
            }
            let mut from = 0.0;
            for (t0, t1) in covered(&others, p, q) {
                if t0 - from > 1.0e-4 {
                    out.push((mix(p, q, from), mix(p, q, t0)));
                }
                from = t1;
            }
            if 1.0 - from > 1.0e-4 {
                out.push((mix(p, q, from), mix(p, q, 1.0)));
            }
        }
    }
    out
}

// The shapes of the other holes than number i (`small`: the ceiling's). Where holes run into each other nothing of one stands in another.
fn besides(torn: &Vec<Torn>, i: usize, small: bool) -> Vec<Shape> {
    let mut out = Vec::new();
    for j in 0..torn.len() {
        if j != i {
            out.extend_from_slice(if small { &torn[j].small } else { &torn[j].big });
        }
    }
    out
}

// Is the point at `t` of the way from p to q in one of the shapes?
fn held(shapes: &[Shape], p: (f64, f64), q: (f64, f64), t: f64) -> bool {
    covered(shapes, p, q).iter().any(|i| t > i.0 && t < i.1)
}

// The part of the line from p to q where c0 + ca * a + cf * f is not under nothing.
fn keep(seg: Option<((f64, f64), (f64, f64))>, c0: f64, ca: f64, cf: f64) -> Option<((f64, f64), (f64, f64))> {
    let (p, q) = seg?;
    let (v0, v1) = (c0 + ca * p.0 + cf * p.1, c0 + ca * q.0 + cf * q.1);
    if v0 < 0.0 && v1 < 0.0 {
        None
    } else if v0 < 0.0 {
        Some((mix(p, q, v0 / (v0 - v1)), q))
    } else if v1 < 0.0 {
        Some((p, mix(p, q, v0 / (v0 - v1))))
    } else {
        Some((p, q))
    }
}

// One hole in one house's roof.
struct Torn {
    hole: RoofHole,
    big: Vec<Shape>,        // in the roof,
    big_boxes: Vec<[f64; 4]>,
    small: Vec<Shape>,      // in the ceiling,
    small_boxes: Vec<[f64; 4]>,
    notches: Vec<Shape>,    // and the tiles that are gone beside it
    notch_boxes: Vec<[f64; 4]>,
}

impl Torn {
    fn new(hole: &RoofHole) -> Torn {
        let big = hole.shapes(1.0);
        let small = hole.shapes(CEIL);
        let big_boxes = big.iter().map(shape_box).collect();
        let small_boxes = small.iter().map(shape_box).collect();
        Torn { hole: *hole, big: big, big_boxes: big_boxes, small: small, small_boxes: small_boxes, notches: Vec::new(), notch_boxes: Vec::new() }
    }

    // A number of its own for each thing about it, 0 to 1.
    fn draw(&self, n: i32) -> f64 {
        self.hole.draw(100 + n)
    }

    // Is (a, f) in the roof's hole?
    fn covers(&self, a: f64, f: f64) -> bool {
        self.big.iter().any(|s| s.covers(a, f))
    }

    // From where to where along the ridge (or across it) its shapes reach.
    fn extent(&self, r: &Roof, across: bool) -> (f64, f64) {
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for s in self.big.iter() {
            for p in s.p.iter() {
                let (u, v) = r.uv(p.0, p.1);
                let w = if across { v } else { u };
                lo = lo.min(w);
                hi = hi.max(w);
            }
        }
        (lo, hi)
    }
}

// The tiles gone along the edge: rectangles outside the outline, on one slope.
fn notches(r: &Roof, t: &Torn) -> Vec<Shape> {
    let mut out: Vec<Shape> = Vec::new();
    if !r.pitched {
        return out; // (a flat roof's sheet has none to lose)
    }
    let (ul, vl) = r.reach();
    let mut n = 0;
    for (p, q) in outline(&t.big, &[]) {
        let len = ((q.0 - p.0) * (q.0 - p.0) + (q.1 - p.1) * (q.1 - p.1)).sqrt();
        let (dx, dy) = ((q.0 - p.0) / len.max(1.0e-6), (q.1 - p.1) / len.max(1.0e-6));
        let mut along = 4.0;
        while along + 3.0 < len {
            n += 1;
            let m = (p.0 + dx * along, p.1 + dy * along);
            along += 14.0 + 26.0 * t.draw(800 + n);
            if t.draw(700 + n) > 0.4 {
                continue;
            }
            // over the edge (away from the hole is to the right of p to q): mostly little, here and there a larger piece
            let far = 2.0 + 17.0 * t.draw(850 + n) * t.draw(860 + n);
            let c = (m.0 + dy * far * 0.5, m.1 - dx * far * 0.5);
            let (cu, cv) = r.uv(c.0, c.1);
            let (hu, hv) = (3.5 + 3.5 * t.draw(900 + n), 3.0 + far * 0.5);
            if cu.abs() + hu > ul - 2.0 || cv.abs() + hv > vl - 2.0 || cv.abs() < hv + 1.0 {
                continue;
            }
            let at = [(cu - hu, cv - hv), (cu, cv - hv), (cu + hu, cv - hv), (cu + hu, cv + hv), (cu, cv + hv), (cu - hu, cv + hv)];
            let mut sh = Shape { p: [(0.0, 0.0); CORNERS] };
            for i in 0..CORNERS {
                // (with the inside on their left, whichever way u and v lie)
                let k = if r.ridge_lat { i } else { CORNERS - 1 - i };
                sh.p[i] = r.af(at[k].0, at[k].1);
            }
            out.push(sh);
        }
    }
    out
}

// The corners of the batch's triangle t in the house's frame.
fn corners(b: &Batch, fr: &Frame, t: usize) -> [P; 3] {
    let mut out = [[0.0; 3]; 3];
    for k in 0..3 {
        let p = b.positions[b.indices[t * 3 + k] as usize];
        let (x, z) = (p.x as f64 / SCALE - fr.x, p.z as f64 / SCALE - fr.y);
        out[k] = [fr.fx * z - fr.fy * x, fr.fx * x + fr.fy * z, p.y as f64 / SCALE];
    }
    out
}

// Is the run of twelve triangles from t a box of the house's frame (town.rs, Frame::cuboid)? Its least and most.
fn boxed(b: &Batch, fr: &Frame, t: usize) -> Option<(P, P)> {
    // (first what is soon told: a box has two heights, and no other)
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    for &i in b.indices[t * 3..(t + 12) * 3].iter() {
        let y = b.positions[i as usize].y;
        low = low.min(y);
        high = high.max(y);
    }
    let near = (0.05 * SCALE) as f32;
    if high - low < SCALE as f32 || b.indices[t * 3..(t + 12) * 3].iter().any(|&i| { let y = b.positions[i as usize].y; y - low > near && high - y > near }) {
        return None;
    }
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    let mut all = [[0.0f64; 3]; 36];
    for n in 0..12 {
        let c = corners(b, fr, t + n);
        for i in 0..3 {
            for k in 0..3 {
                lo[k] = lo[k].min(c[i][k]);
                hi[k] = hi[k].max(c[i][k]);
            }
            all[n * 3 + i] = c[i];
        }
    }
    if (0..3).any(|k| hi[k] - lo[k] < 1.0) {
        return None;
    }
    if all.iter().any(|p| (0..3).any(|k| (p[k] - lo[k]).abs() > 0.05 && (p[k] - hi[k]).abs() > 0.05)) {
        return None;
    }
    Some((lo, hi))
}

// The rectangle of the batch's x and z that everything of the holes is in, `more` game units round it: what is wholly beside it has nothing to do with them.
fn about(fr: &Frame, torn: &Vec<Torn>, more: f64) -> [f32; 4] {
    let mut out = [f32::MAX, f32::MIN, f32::MAX, f32::MIN];
    for t in torn.iter() {
        for sh in t.big.iter().chain(t.small.iter()).chain(t.notches.iter()) {
            for p in sh.p.iter() {
                let q = fr.at(p.0, p.1, 0.0);
                out = [out[0].min(q.x), out[1].max(q.x), out[2].min(q.z), out[3].max(q.z)];
            }
        }
    }
    let more = (more * SCALE) as f32;
    [out[0] - more, out[1] + more, out[2] - more, out[3] + more]
}

// Is the batch's triangle t wholly beside the rectangle, or all of it lower than `lowest`?
fn beside(b: &Batch, t: usize, at: &[f32; 4], lowest: f32) -> bool {
    let p = [b.positions[b.indices[t * 3] as usize], b.positions[b.indices[t * 3 + 1] as usize], b.positions[b.indices[t * 3 + 2] as usize]];
    (p[0].y < lowest && p[1].y < lowest && p[2].y < lowest) || (p[0].x < at[0] && p[1].x < at[0] && p[2].x < at[0]) || (p[0].x > at[1] && p[1].x > at[1] && p[2].x > at[1])
        || (p[0].z < at[2] && p[1].z < at[2] && p[2].z < at[2]) || (p[0].z > at[3] && p[1].z > at[3] && p[2].z > at[3])
}

// Has a thing with its middle at (a, f), of half sizes (x, y), lost its footing: its middle is in a hole, or more than a fifth of its foot is over them?
fn footless(torn: &Vec<Torn>, a: f64, f: f64, x: f64, y: f64) -> bool {
    let over = |a: f64, f: f64| torn.iter().any(|t| t.covers(a, f));
    let in_hole = (0..25).filter(|i| over(a + x * 0.45 * ((i % 5) - 2) as f64, f + y * 0.45 * ((i / 5) - 2) as f64)).count();
    over(a, f) || in_hole > 5
}

// Which triangles from `first` on are things that stand on the roof with their foot in a hole: the chimney and its cap, a ventilator. They go whole.
fn fallen(b: &Batch, fr: &Frame, r: &Roof, torn: &Vec<Torn>, first: usize) -> Vec<bool> {
    let count = b.colors.len();
    let mut gone = vec![false; count - first];
    // (quickly past what cannot be one: it is above the walls, and near a hole)
    let (near, lowest) = (about(fr, torn, 120.0), ((r.top - 1.5) * SCALE) as f32);
    let mut t = first;
    while t + 12 <= count {
        let found = if beside(b, t, &near, lowest) { None } else { boxed(b, fr, t) };
        match found {
            Some((lo, hi)) => {
                let (a, f) = ((lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5);
                let stands = lo[2] > r.top - 1.5 && hi[2] > r.under(a, f) + 16.0 && hi[0] - lo[0] <= 110.0 && hi[1] - lo[1] <= 110.0;
                if stands && footless(torn, a, f, (hi[0] - lo[0]) * 0.5, (hi[1] - lo[1]) * 0.5) {
                    for n in t..t + 12 {
                        gone[n - first] = true;
                    }
                }
                t += 12;
            }
            None => t += 1,
        }
    }
    gone
}

// A flat piece in the colour and the material the batch has set.
fn put(b: &mut Batch, fr: &Frame, poly: &Vec<P>, colour: Color) {
    for n in 2..poly.len() {
        let (p, q, c) = (poly[0], poly[n - 1], poly[n]);
        if size(&[p, q, c]) > 0.05 {
            b.add_tri_pts(fr.at(p[0], p[1], p[2]), fr.at(q[0], q[1], q[2]), fr.at(c[0], c[1], c[2]), colour);
        }
    }
}

// Cuts the holes out of the triangles from `first` on: those that are in the way are taken out, and what is left of them is put at the end. `lined`: the
// boards under a pitched roof, which can now be seen from below, are within the walls bare wood of this colour and a room's (no rain or snow lies on them).
fn cut_with(b: &mut Batch, first: usize, fr: &Frame, s: &HouseSpec, torn: &Vec<Torn>, lined: Option<Color>) {
    let r = Roof::new(s);
    let wall_mat = town::wall_material(s);
    let mut taken = fallen(b, fr, &r, torn, first);
    let count = b.colors.len();
    // (no roof and no ceiling is so low: most of a house with its rooms is soon passed by)
    let lowest = ((r.top - 40.0) * SCALE) as f32;
    let near = about(fr, torn, 1.0);
    let (mat, grain) = (b.mat, b.grain);
    for t in first..count {
        // (the boards under the roof are lined all over, on the slope with no hole too: one sees it through the other's)
        let wood = lined.is_some() && r.pitched && b.mats[t] & 31 == MAT_WOOD && b.positions[b.indices[t * 3] as usize].y >= lowest;
        if taken[t - first] || !wood && beside(b, t, &near, lowest) {
            continue;
        }
        let local = corners(b, fr, t);
        let k = kind(&r, &local, b.mats[t], wall_mat);
        if k == NOT_ROOF {
            continue;
        }
        let lo = (local[0][0].min(local[1][0]).min(local[2][0]), local[0][1].min(local[1][1]).min(local[2][1]));
        let hi = (local[0][0].max(local[1][0]).max(local[2][0]), local[0][1].max(local[1][1]).max(local[2][1]));
        let mut parts: Vec<Vec<P>> = Vec::new();
        let mut cut = false;
        for h in torn.iter() {
            let (list, boxes) = if k == CEILING { (&h.small, &h.small_boxes) } else { (&h.big, &h.big_boxes) };
            let (more, more_boxes): (&[Shape], &[[f64; 4]]) = if k == COVERING { (&h.notches, &h.notch_boxes) } else { (&[], &[]) };
            for (sh, bx) in list.iter().zip(boxes.iter()).chain(more.iter().zip(more_boxes.iter())) {
                if !reaches_box(*bx, lo, hi) {
                    continue;
                }
                if parts.is_empty() {
                    parts.push(local.to_vec()); // (none has been taken from it yet: a piece that is all gone is not met again)
                }
                cut = less(&mut parts, sh) || cut;
                if parts.is_empty() {
                    break;
                }
            }
            if cut && parts.is_empty() {
                break;
            }
        }
        let boards = lined.is_some() && r.pitched && k == ROOFING && b.mats[t] & 31 == MAT_WOOD && local.iter().all(|p| (p[2] - r.under(p[0], p[1])).abs() < 0.2);
        if !cut && !boards {
            continue;
        }
        if !cut && parts.is_empty() {
            parts.push(local.to_vec());
        }
        taken[t - first] = true;
        let (made, colour) = (b.mats[t], b.colors[t]);
        b.grain = b.grains[t];
        for p in parts.iter() {
            b.mat = made;
            if !boards {
                put(b, fr, p, colour);
                continue;
            }
            // over the walls they stay as they were; within them they are the room's
            let foot = [(r.am - r.hw, r.fm - r.hd), (r.am + r.hw, r.fm - r.hd), (r.am + r.hw, r.fm + r.hd), (r.am - r.hw, r.fm + r.hd)];
            let mut rest = p.clone();
            for i in 0..4 {
                let (inside, beyond) = split(&rest, foot[i], foot[(i + 1) % 4]);
                if beyond.len() >= 3 {
                    put(b, fr, &beyond, colour);
                }
                rest = inside;
                if rest.len() < 3 {
                    break;
                }
            }
            if rest.len() >= 3 {
                b.mat = made | MAT_INDOOR;
                put(b, fr, &rest, lined.unwrap_or(colour));
            }
        }
    }
    b.mat = mat;
    b.grain = grain;
    // what was taken is filled from the end, the last first, so that only those move (their order in the batch means nothing)
    let mut end = b.colors.len();
    for t in (first..count).rev() {
        if !taken[t - first] {
            continue;
        }
        end -= 1;
        if t != end {
            for k in 0..3 {
                b.indices[t * 3 + k] = b.indices[end * 3 + k];
            }
            b.colors[t] = b.colors[end];
            b.normals[t] = b.normals[end];
            b.mats[t] = b.mats[end];
            b.grains[t] = b.grains[end];
        }
    }
    b.indices.truncate(end * 3);
    b.colors.truncate(end);
    b.normals.truncate(end);
    b.mats.truncate(end);
    b.grains.truncate(end);
}

// The holes cut out of what of the house is in the batch from triangle `first` on, and nothing added (ruindraw.rs).
pub(crate) fn cut(b: &mut Batch, first: usize, fr: &Frame, s: &HouseSpec, holes: &Vec<RoofHole>) {
    let torn: Vec<Torn> = holes.iter().filter(|h| h.is_of(s)).map(|h| Torn::new(h)).collect();
    if !torn.is_empty() {
        cut_with(b, first, fr, s, &torn, None); // (a falling house's pieces keep what they are made of: ruindraw.rs takes a room's for what is within)
    }
}

// The same for a house that is drawn with its lot at (x, y) of the batch's chunk. (The check.)
pub fn cut_at(b: &mut Batch, first: usize, s: &HouseSpec, x: f64, y: f64, holes: &Vec<RoofHole>) {
    cut(b, first, &Frame { x: x, y: y, fx: s.fx, fy: s.fy }, s, holes);
}

// ---------------------------------------------------------------- what is added

// A box of eight corners: the lower four in order round it, and the upper over them.
fn solid(b: &mut Batch, fr: &Frame, lo: [P; 4], hi: [P; 4], col: Color) {
    let mut p = [Vec3::ZERO; 8];
    let mut mid = Vec3::ZERO;
    for i in 0..4 {
        p[i] = fr.at(lo[i][0], lo[i][1], lo[i][2]);
        p[i + 4] = fr.at(hi[i][0], hi[i][1], hi[i][2]);
        mid = mid + (p[i] + p[i + 4]) * 0.125;
    }
    quad_pts(b, p[4], p[5], p[6], p[7], mid, col);
    quad_pts(b, p[0], p[1], p[2], p[3], mid, col);
    for i in 0..4 {
        let j = (i + 1) % 4;
        quad_pts(b, p[i], p[j], p[j + 4], p[i + 4], mid, col);
    }
}

// The way across the line from p to q in the plan, one unit long.
fn across(p: P, q: P) -> (f64, f64) {
    let (da, df) = (q[0] - p[0], q[1] - p[1]);
    let l = (da * da + df * df).sqrt();
    if l < 1.0e-3 { (1.0, 0.0) } else { (-df / l, da / l) }
}

fn moved(p: P, a: f64, f: f64, h: f64) -> P {
    [p[0] + a, p[1] + f, p[2] + h]
}

// A beam from p to q (the middle of its underside at each end), `wide` across the way it runs and `high`.
fn beam(b: &mut Batch, fr: &Frame, p: P, q: P, wide: f64, high: f64, col: Color) {
    let (na, nf) = across(p, q);
    let (na, nf) = (na * wide * 0.5, nf * wide * 0.5);
    let lo = [moved(p, -na, -nf, 0.0), moved(p, na, nf, 0.0), moved(q, na, nf, 0.0), moved(q, -na, -nf, 0.0)];
    solid(b, fr, lo, [moved(lo[0], 0.0, 0.0, high), moved(lo[1], 0.0, 0.0, high), moved(lo[2], 0.0, 0.0, high), moved(lo[3], 0.0, 0.0, high)], col);
}

// The broken end of a beam from p to q: spikes of pale wood out of its face at q.
fn splinters(b: &mut Batch, fr: &Frame, t: &Torn, n: i32, p: P, q: P, wide: f64, high: f64, col: Color) {
    let (na, nf) = across(p, q);
    let d = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
    let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1.0e-3);
    let at = |x: f64, z: f64, out: f64| -> Vec3 {
        fr.at(q[0] + na * x + d[0] / l * out, q[1] + nf * x + d[1] / l * out, q[2] + z + d[2] / l * out)
    };
    for k in 0..3 {
        let x0 = wide * (k as f64 / 3.0 - 0.5);
        let x1 = x0 + wide / 3.0;
        let z = high * 0.85 * t.draw(n + k * 7);
        let tip = at((x0 + x1) * 0.5 + 1.5 * (t.draw(n + k * 7 + 1) - 0.5), z, 3.0 + 8.0 * t.draw(n + k * 7 + 2));
        let base = [at(x0, 0.0, 0.0), at(x1, 0.0, 0.0), at(x1, high * 0.85, 0.0), at(x0, high * 0.85, 0.0)]; // (lower than the beam: no face in one plane)
        let mid = at((x0 + x1) * 0.5, high * 0.5, -3.0);
        for i in 0..4 {
            tri_pts(b, base[i], base[(i + 1) % 4], tip, mid, col);
        }
    }
}

// What the covering of this house is drawn with.
fn tiles(s: &HouseSpec) -> u8 {
    if (s.ri + s.wi) % 3 == 0 { MAT_TILE } else { MAT_SHINGLE }
}

// The edge of the covering round the hole: the thickness of what is torn, from the boards up to the tiles.
fn edge(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, r: &Roof, t: &Torn, away: &[Shape]) {
    let roof = pal.roofs[s.ri];
    let (ul, vl) = r.reach();
    for (p, q) in outline(&t.big, away) {
        let len = ((q.0 - p.0) * (q.0 - p.0) + (q.1 - p.1) * (q.1 - p.1)).sqrt();
        if len < 0.5 {
            continue;
        }
        // (away from the hole is to the right of p to q)
        let out = ((q.1 - p.1) / len * 8.0, -(q.0 - p.0) / len * 8.0);
        // on the roof, and on one slope at a time
        let (ua, uf, va, vf) = if r.ridge_lat { (1.0, 0.0, 0.0, 1.0) } else { (0.0, 1.0, 1.0, 0.0) };
        let (u0, v0) = r.uv(0.0, 0.0);
        let mut seg = Some((p, q));
        seg = keep(seg, ul + u0, ua, uf);
        seg = keep(seg, ul - u0, -ua, -uf);
        seg = keep(seg, vl + v0, va, vf);
        seg = keep(seg, vl - v0, -va, -vf);
        let slopes = if r.pitched { [keep(seg, v0, va, vf), keep(seg, -v0, -va, -vf)] } else { [seg, None] };
        for part in slopes {
            let (p, q) = match part {
                Some(x) => x,
                None => continue,
            };
            let layers: [(f64, f64, u8, Color); 3] = if r.pitched {
                [(-0.2, 2.8, MAT_WOOD, pal.hex(SPLINTER).scaled(0.8)), (2.8, 4.2, MAT_PLAIN, pal.hex(FELT)), (4.2, ROOF_THICK + 0.3, tiles(s), roof.scaled(0.68))]
            } else {
                [(-0.4, 2.2, MAT_PLASTER, pal.hex(0x8d877c)), (2.2, 3.8, MAT_PLAIN, pal.hex(SPLINTER).scaled(0.55)), (3.8, 6.6, MAT_PLAIN, pal.hex(FELT))]
            };
            for (z0, z1, mat, col) in layers {
                b.mat = mat;
                let at = |v: (f64, f64), z: f64| fr.at(v.0, v.1, r.under(v.0, v.1) + z);
                let m = mix(p, q, 0.5);
                quad_pts(b, at(p, z0), at(q, z0), at(q, z1), at(p, z1), fr.at(m.0 + out.0, m.1 + out.1, r.under(m.0, m.1) + (z0 + z1) * 0.5), col);
            }
        }
    }
}

// Broken tiles and the ends of boards along the edge: some stick out over the hole, some stand up.
// `raised`: by so much higher than the first hole's, for where two holes meet.
fn teeth(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, r: &Roof, t: &Torn, away: &[Shape], raised: f64) {
    let roof = pal.roofs[s.ri];
    let (ul, vl) = r.reach();
    let mut n = 0;
    for (p, q) in outline(&t.big, away) {
        let len = ((q.0 - p.0) * (q.0 - p.0) + (q.1 - p.1) * (q.1 - p.1)).sqrt();
        let (dx, dy) = ((q.0 - p.0) / len.max(1.0e-6), (q.1 - p.1) / len.max(1.0e-6));
        let inward = (-dy, dx);
        let mut at = 2.0;
        while at + 6.0 < len {
            n += 1;
            let k = 1000 + n * 5;
            let wide = (5.0 + 12.0 * t.draw(k)).min(len - at);
            let a0 = (p.0 + dx * at, p.1 + dy * at);
            let a1 = (p.0 + dx * (at + wide), p.1 + dy * (at + wide));
            at += wide + 7.0 * t.draw(k + 1);
            let (mu, mv) = r.uv((a0.0 + a1.0) * 0.5, (a0.1 + a1.1) * 0.5);
            if mu.abs() > ul - 4.0 || mv.abs() > vl - 4.0 || r.pitched && mv.abs() < 9.0 {
                continue;
            }
            let pick = t.draw(k + 2);
            if pick > 0.72 {
                continue;
            }
            // a tile that sticks out, one that stands up, or a splintered board below them
            let board = r.pitched && pick > 0.62;
            let up = !board && pick < 0.13;
            let reach = if up { 2.0 + 3.0 * t.draw(k + 3) } else if board { 4.0 + 12.0 * t.draw(k + 3) } else { 3.0 + 8.0 * t.draw(k + 3) };
            let lift = if up { 6.0 + 6.0 * t.draw(k + 4) } else { -6.0 * t.draw(k + 4) * t.draw(k + 9) };
            // (its top a hair over the tiles' and not as high as the teeth that can reach it: no two faces in one plane)
            let z = if board { 0.4 } else { r.thick() - 1.85 + 0.05 * (n % 7) as f64 + raised };
            let skew = (t.draw(k + 6) - 0.5) * 6.0;
            let thick = if board { 1.6 } else { 2.0 };
            let base = |v: (f64, f64)| -> P { [v.0 - inward.0 * 0.6, v.1 - inward.1 * 0.6, r.under(v.0, v.1) + z] };
            let tip = |v: (f64, f64), slide: f64| -> P {
                let w = (v.0 + inward.0 * reach + dx * slide, v.1 + inward.1 * reach + dy * slide);
                [w.0, w.1, r.under(v.0, v.1) + z + lift]
            };
            let narrow = wide * if board { 0.3 } else if up { 0.08 } else { 0.18 + 0.3 * t.draw(k + 8) };
            let lo = [base(a0), base(a1), tip(a1, skew - narrow), tip(a0, skew + narrow)];
            b.mat = if board { MAT_WOOD } else { tiles(s) };
            let col = if board { pal.hex(SPLINTER).scaled(0.85) } else { roof.scaled(0.9 + 0.14 * t.draw(k + 7) as f32) };
            solid(b, fr, lo, [moved(lo[0], 0.0, 0.0, thick), moved(lo[1], 0.0, 0.0, thick), moved(lo[2], 0.0, 0.0, thick), moved(lo[3], 0.0, 0.0, thick)], col);
        }
    }
}

// The beam that sticks into the hole from its edge at (u, v) = `from` towards `to`, broken off `long` from there, its top at `lift` over the underside
// of the covering; `hang`: broken at the edge and hanging so steeply.
fn stub(b: &mut Batch, fr: &Frame, pal: &Pal, r: &Roof, t: &Torn, n: i32, from: (f64, f64), to: (f64, f64), long: f64, hang: f64, wide: f64, high: f64, lift: f64, col: Color) {
    let (du, dv) = (to.0 - from.0, to.1 - from.1);
    let l = (du * du + dv * dv).sqrt().max(1.0e-6);
    let at = |d: f64, drop: f64| -> P {
        let (a, f) = r.af(from.0 + du / l * d, from.1 + dv / l * d);
        [a, f, r.under(a, f) + lift - high - drop]
    };
    let root = at(-5.0, 0.0);
    let (c, s) = (cos(hang as f32) as f64, sin(hang as f32) as f64);
    let tip = if hang > 0.0 {
        let p = at(long * c, 0.0);
        let (a, f) = r.af(from.0, from.1);
        [p[0], p[1], r.under(a, f) + lift - high - long * s]
    } else {
        at(long, 0.0)
    };
    let hinge = at(0.0, 0.0);
    b.mat = MAT_WOOD;
    beam(b, fr, root, hinge, wide, high, col);
    beam(b, fr, hinge, tip, wide, high, col);
    splinters(b, fr, t, n, hinge, tip, wide, high, pal.hex(SPLINTER));
}

// The rafters that the hole has broken, down the slopes (a flat roof: its joists under the sheet).
fn rafters(b: &mut Batch, fr: &Frame, pal: &Pal, r: &Roof, t: &Torn, away: &[Shape], near: bool) {
    let (ul, vl) = r.reach();
    let (lo, hi) = t.extent(r, false);
    let (lo, hi) = (lo.max(8.0 - ul), hi.min(ul - 8.0));
    let step = if r.pitched { RAFTER } else { RAFTER * 0.9 };
    let mut u = (lo / step).floor() * step + step * 0.5;
    let mut n = 0;
    while u < hi {
        n += 1;
        if u > lo {
            let (p, q) = (r.af(u, -vl), r.af(u, vl));
            for (t0, t1) in covered(&t.big, p, q) {
                let (x, y) = (-vl + 2.0 * vl * t0, -vl + 2.0 * vl * t1);
                for e in 0..2 {
                    let k = 2000 + n * 40 + e * 20;
                    let (from, to) = if e == 0 { (x, y) } else { (y, x) };
                    // (an end at the eaves is nothing that holds a beam; of a short gap one end is enough, or the two would lie in each other)
                    if from.abs() > vl - 3.0 || e == 1 && y - x < 14.0 || held(away, p, q, (from + vl) / (2.0 * vl)) {
                        continue;
                    }
                    let mut long = ((y - x) * (0.18 + 0.27 * t.draw(k))).min(48.0).max(5.0);
                    if r.pitched && from * to < 0.0 {
                        long = long.min(from.abs()); // not past the ridge
                    }
                    let hang = if t.draw(k + 1) < 0.28 && long > 14.0 { 0.45 + 0.7 * t.draw(k + 2) } else { 0.0 };
                    let col = pal.hex(OLD_WOOD).scaled(0.9 + 0.2 * t.draw(k + 3) as f32);
                    if r.pitched {
                        stub(b, fr, pal, r, t, k + 4, (u, from), (u, to), long, hang, 8.5, 9.0, -0.3, col);
                    } else {
                        stub(b, fr, pal, r, t, k + 4, (u, from), (u, to), long, hang.min(0.5), 7.0, 3.6, 3.4, col);
                    }
                }
            }
        }
        u += step;
    }
    if !near {
        return;
    }
    // the laths the tiles lay on, along the slopes (a flat roof: the rods of its concrete)
    let (lo, hi) = t.extent(r, true);
    let (lo, hi) = (lo.max(6.0 - vl), hi.min(vl - 6.0));
    let step = if r.pitched { BATTEN } else { 21.0 };
    let mut v = (lo / step).floor() * step + step * 0.5;
    let mut n = 0;
    while v < hi {
        n += 1;
        if v > lo {
            let (p, q) = (r.af(-ul, v), r.af(ul, v));
            for (t0, t1) in covered(&t.big, p, q) {
                let (x, y) = (-ul + 2.0 * ul * t0, -ul + 2.0 * ul * t1);
                for e in 0..2 {
                    let k = 3000 + n * 40 + e * 20;
                    let (from, to) = if e == 0 { (x, y) } else { (y, x) };
                    if from.abs() > ul - 3.0 || t.draw(k) < 0.15 || e == 1 && y - x < 8.0 || held(away, p, q, (from + ul) / (2.0 * ul)) {
                        continue;
                    }
                    let long = ((y - x) * (0.08 + 0.37 * t.draw(k + 1))).min(60.0).max(3.0);
                    let hang = if t.draw(k + 2) < 0.25 { 0.2 + 0.9 * t.draw(k + 3) } else { 0.0 };
                    if r.pitched {
                        stub(b, fr, pal, r, t, k + 4, (from, v), (to, v), long, hang, 3.2, 2.2, 3.4, pal.hex(LATH));
                    } else {
                        let at = |d: f64, drop: f64| -> P {
                            let (a, f) = r.af(from + if y > x && e == 0 { d } else { -d }, v);
                            [a, f, r.top + 1.0 - drop]
                        };
                        b.mat = MAT_PLAIN;
                        let mid = at(long * 0.6, 3.0 * t.draw(k + 5));
                        beam(b, fr, at(-4.0, 0.0), mid, 1.4, 1.4, pal.hex(0x5f4334));
                        beam(b, fr, mid, at(long, 4.0 + 10.0 * t.draw(k + 6)), 1.4, 1.4, pal.hex(0x5f4334));
                    }
                }
            }
        }
        v += step;
    }
    // and the board of the ridge, where the hole takes it
    if r.pitched {
        let (p, q) = (r.af(-ul, 0.0), r.af(ul, 0.0));
        for (t0, t1) in covered(&t.big, p, q) {
            let (x, y) = (-ul + 2.0 * ul * t0, -ul + 2.0 * ul * t1);
            for e in 0..2 {
                let k = 3900 + e * 20;
                let (from, to) = if e == 0 { (x, y) } else { (y, x) };
                if from.abs() > ul - 3.0 || held(away, p, q, (from + ul) / (2.0 * ul)) {
                    continue;
                }
                let long = ((y - x) * (0.2 + 0.25 * t.draw(k))).min(55.0);
                let hang = if t.draw(k + 1) < 0.4 { 0.2 + 0.4 * t.draw(k + 2) } else { 0.0 };
                stub(b, fr, pal, r, t, k + 4, (from, 0.0), (to, 0.0), long, hang, 5.0, 8.0, -1.0, pal.hex(OLD_WOOD));
            }
        }
    }
}

// Where the tiles are gone beside the edge: the boards under them, as far as they are not torn open too.
fn patches(b: &mut Batch, fr: &Frame, pal: &Pal, r: &Roof, t: &Torn, away: &[Shape]) {
    for sh in t.notches.iter() {
        let at = [sh.p[0], sh.p[2], sh.p[3], sh.p[5]];
        let z = |q: (f64, f64)| r.under(q.0, q.1) + r.thick() - 3.0;
        let mut parts: Vec<Vec<P>> = Vec::new();
        parts.push(at.iter().map(|q| [q.0, q.1, z(*q)]).collect());
        for hole in t.big.iter().chain(away.iter()) {
            less(&mut parts, hole);
        }
        let mid = mix(at[0], at[2], 0.5);
        let below = fr.at(mid.0, mid.1, z(mid) - 30.0);
        b.mat = MAT_WOOD;
        for p in parts.iter() {
            for n in 2..p.len() {
                let v = |q: P| fr.at(q[0], q[1], q[2]);
                tri_pts(b, v(p[0]), v(p[n - 1]), v(p[n]), below, pal.hex(0x655548));
            }
        }
    }
}

// The gables from inside, which nobody could see in a whole house.
fn gables(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, r: &Roof) {
    if !r.pitched || barn::is(s.civic) {
        return; // (a barn draws its own)
    }
    let col = crate::civic::wall_colour(pal, s).scaled(0.62);
    b.mat = town::wall_material(s) | MAT_INDOOR;
    let half = r.len - 18.0 - OUTER_T;
    let z = r.top; // (from the walls' top on: lower, it would lie in the plane of their inner faces)
    let wide = r.span - 2.0;
    for sg in [-1.0, 1.0] {
        let at = |v: f64, h: f64| {
            let (a, f) = r.af(sg * half, v);
            fr.at(a, f, h)
        };
        let (a, f) = r.af(sg * (half + 20.0), 0.0);
        tri_pts(b, at(-wide, z), at(wide, z), at(0.0, z + r.rise * wide / r.span), fr.at(a, f, z), col);
    }
}

// The ceiling's upper side, grey with dust, with its own hole.
fn attic_floor(b: &mut Batch, fr: &Frame, pal: &Pal, r: &Roof, torn: &Vec<Torn>) {
    let (a0, a1) = (r.am - r.hw + OUTER_T, r.am + r.hw - OUTER_T);
    let (f0, f1) = (r.fm - r.hd + OUTER_T, r.fm + r.hd - OUTER_T);
    let z = r.top - 0.4;
    let mut parts: Vec<Vec<P>> = Vec::new();
    parts.push(vec![[a0, f0, z], [a1, f0, z], [a1, f1, z], [a0, f1, z]]);
    for t in torn.iter() {
        for sh in t.small.iter() {
            less(&mut parts, sh);
        }
    }
    b.mat = MAT_PLASTER;
    let below = fr.at(r.am, r.fm, z - 100.0);
    for p in parts.iter() {
        for n in 2..p.len() {
            let at = |q: P| fr.at(q[0], q[1], q[2]);
            tri_pts(b, at(p[0]), at(p[n - 1]), at(p[n]), below, pal.hex(if pal.rich { DUST } else { DARK_ROOM })); // (the plain look has no shadows to make a hole of it)
        }
    }
}

// The joists on the ceiling, broken where the hole is.
fn joists(b: &mut Batch, fr: &Frame, pal: &Pal, r: &Roof, torn: &Vec<Torn>, near: bool) {
    // (under a pitched roof they tie its two sides; a flat one has them along the depth)
    let (run, ties) = if r.pitched { (r.span - 15.0, r.len - 18.0 - 20.0) } else { (r.hd - 15.0, r.hw - 20.0) };
    let z = r.top - 0.4;
    let high = if r.pitched { 4.6 } else { 2.8 };
    let col = pal.hex(0x93714d);
    let mut u = -ties + (2.0 * ties - (2.0 * ties / JOIST).floor() * JOIST) * 0.5;
    let mut n = 0;
    while u <= ties + 0.5 {
        n += 1;
        let at = |v: f64| if r.pitched { r.af(u, v) } else { (r.am + u, r.fm + v) };
        let (p, q) = (at(-run), at(run));
        // the holes' stretches along this one
        let mut gaps: Vec<(f64, f64, usize)> = Vec::new();
        for h in 0..torn.len() {
            for (t0, t1) in covered(&torn[h].small, p, q) {
                gaps.push((-run + 2.0 * run * t0, -run + 2.0 * run * t1, h));
            }
        }
        let mut from = -run;
        let mut broken_at: Option<usize> = None;
        loop {
            // the next gap from here
            let mut next: Option<(f64, f64, usize)> = None;
            for g in gaps.iter() {
                if g.1 > from && next.map_or(true, |x| g.0 < x.0) {
                    next = Some(*g);
                }
            }
            let to = next.map_or(run, |g| g.0.max(from));
            let lead = broken_at.is_some();
            let tail = next.is_some();
            let t = &torn[broken_at.or(next.map(|g| g.2)).unwrap_or(0)];
            let k = 4000 + n * 30 + if tail { 10 } else { 0 };
            // a broken end reaches a little into the hole
            let v0 = if lead { from - 2.0 - 12.0 * t.draw(k + 1) } else { from };
            let v1 = if tail { to + 2.0 + 12.0 * t.draw(k + 2) } else { to };
            if to - from > 3.0 {
                let pt = |v: f64| -> P {
                    let (a, f) = at(v);
                    [a, f, z]
                };
                b.mat = MAT_WOOD;
                beam(b, fr, pt(v0), pt(v1), 6.0, high, col);
                if near && lead {
                    splinters(b, fr, t, k + 3, pt(v1), pt(v0), 6.0, high, pal.hex(SPLINTER));
                }
                if near && tail {
                    splinters(b, fr, t, k + 4, pt(v0), pt(v1), 6.0, high, pal.hex(SPLINTER));
                }
            }
            match next {
                Some(g) => {
                    from = from.max(g.1);
                    broken_at = Some(g.2);
                }
                None => break,
            }
            if from >= run {
                break;
            }
        }
        u += JOIST;
    }
}

// The ceiling's torn edge: the plaster's thickness, laths sticking out of it and pieces of it hanging.
fn ceiling_edge(b: &mut Batch, fr: &Frame, pal: &Pal, r: &Roof, t: &Torn, away: &[Shape], near: bool) {
    let z = r.top - 1.0;
    let white = pal.hex(PLASTER_WHITE);
    let inner = |p: (f64, f64)| (p.0 - r.am).abs() < r.hw - OUTER_T && (p.1 - r.fm).abs() < r.hd - OUTER_T;
    let mut n = 0;
    for (p, q) in outline(&t.small, away) {
        let len = ((q.0 - p.0) * (q.0 - p.0) + (q.1 - p.1) * (q.1 - p.1)).sqrt();
        if len < 0.5 {
            continue;
        }
        let (dx, dy) = ((q.0 - p.0) / len, (q.1 - p.1) / len);
        let mut seg = Some((p, q));
        seg = keep(seg, r.hw - OUTER_T + r.am, -1.0, 0.0);
        seg = keep(seg, r.hw - OUTER_T - r.am, 1.0, 0.0);
        seg = keep(seg, r.hd - OUTER_T + r.fm, 0.0, -1.0);
        seg = keep(seg, r.hd - OUTER_T - r.fm, 0.0, 1.0);
        let (p, q) = match seg {
            Some(x) => x,
            None => continue,
        };
        b.mat = MAT_PLASTER | MAT_INDOOR;
        let m = mix(p, q, 0.5);
        let out = fr.at(m.0 + dy * 8.0, m.1 - dx * 8.0, z + 1.0);
        quad_pts(b, fr.at(p.0, p.1, z), fr.at(q.0, q.1, z), fr.at(q.0, q.1, z + 2.6), fr.at(p.0, p.1, z + 2.6), out, white);
        if !near {
            continue;
        }
        // pieces of plaster that hang from it
        let len = ((q.0 - p.0) * (q.0 - p.0) + (q.1 - p.1) * (q.1 - p.1)).sqrt();
        let mut at = 3.0;
        while at + 8.0 < len {
            n += 1;
            let k = 5000 + n * 8;
            let wide = (7.0 + 10.0 * t.draw(k)).min(len - at);
            let a0 = (p.0 + dx * at, p.1 + dy * at);
            let a1 = (p.0 + dx * (at + wide), p.1 + dy * (at + wide));
            at += wide + 3.0 + 12.0 * t.draw(k + 1);
            if t.draw(k + 2) > 0.55 || !inner(a0) || !inner(a1) {
                continue;
            }
            let reach = 2.0 + 9.0 * t.draw(k + 3);
            let drop = 4.0 + 11.0 * t.draw(k + 4);
            let skew = (t.draw(k + 5) - 0.5) * 6.0;
            let tip = |v: (f64, f64), slide: f64| -> P { [v.0 - dy * reach + dx * slide, v.1 + dx * reach + dy * slide, z - drop] };
            let lo = [[a0.0, a0.1, z - 0.4], [a1.0, a1.1, z - 0.4], tip(a1, skew - wide * 0.25), tip(a0, skew + wide * 0.15)];
            solid(b, fr, lo, [moved(lo[0], 0.0, 0.0, 1.6), moved(lo[1], 0.0, 0.0, 1.6), moved(lo[2], 0.0, 0.0, 1.6), moved(lo[3], 0.0, 0.0, 1.6)], white.scaled(0.93));
        }
    }
    if !near {
        return;
    }
    // laths across the joists
    let (lo, hi) = {
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for s in t.small.iter() {
            for p in s.p.iter() {
                let (u, v) = r.uv(p.0, p.1);
                let w = if r.pitched { v } else { u };
                lo = lo.min(w);
                hi = hi.max(w);
            }
        }
        (lo, hi)
    };
    let run = if r.pitched { r.len - 18.0 - OUTER_T } else { r.hd - OUTER_T };
    let mut v = (lo / 13.0).floor() * 13.0 + 6.5;
    let mut n = 0;
    while v < hi {
        n += 1;
        let at = |u: f64| if r.pitched { r.af(u, v) } else { (r.am + v, r.fm + u) };
        let across_hole = if r.pitched { v.abs() < r.span - OUTER_T } else { v.abs() < r.hw - OUTER_T };
        if v > lo && across_hole {
            for (t0, t1) in covered(&t.small, at(-run), at(run)) {
                let (x, y) = (-run + 2.0 * run * t0, -run + 2.0 * run * t1);
                for e in 0..2 {
                    let k = 6000 + n * 20 + e * 10;
                    if t.draw(k) < 0.3 {
                        continue;
                    }
                    let (from, way) = if e == 0 { (x, 1.0) } else { (y, -1.0) };
                    let long = ((y - x) * (0.05 + 0.3 * t.draw(k + 1))).min(30.0).max(3.0);
                    let sag = 9.0 * t.draw(k + 2);
                    let pt = |d: f64, drop: f64| -> P {
                        let (a, f) = at(from + way * d);
                        [a, f, z - drop]
                    };
                    b.mat = MAT_WOOD | MAT_INDOOR;
                    beam(b, fr, pt(-3.0, -1.2), pt(long, sag), 2.6, 1.0, pal.hex(LATH));
                }
            }
        }
        v += 13.0;
    }
}

// A dark room under the hole of a closed house: the inner sides of the top storey's walls and its floor.
fn dark_room(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, r: &Roof) {
    let floor = if barn::is(s.civic) { s.base } else { s.level(s.storeys - 1) } + GROUND_UP;
    let (a0, a1) = (r.am - r.hw + OUTER_T, r.am + r.hw - OUTER_T);
    let (f0, f1) = (r.fm - r.hd + OUTER_T, r.fm + r.hd - OUTER_T);
    let z = r.top - 0.5;
    let col = pal.hex(DARK_ROOM);
    b.mat = MAT_PLAIN | MAT_INDOOR;
    quad_pts(b, fr.at(a0, f0, floor), fr.at(a1, f0, floor), fr.at(a1, f1, floor), fr.at(a0, f1, floor), fr.at(r.am, r.fm, floor - 100.0), col.scaled(0.8));
    let at = [(a0, f0), (a1, f0), (a1, f1), (a0, f1)];
    for i in 0..4 {
        let (p, q) = (at[i], at[(i + 1) % 4]);
        let m = mix(p, q, 0.5);
        // facing into the room: away from a point beyond the wall
        let beyond = fr.at(m.0 + (m.0 - r.am), m.1 + (m.1 - r.fm), (floor + z) * 0.5);
        quad_pts(b, fr.at(p.0, p.1, floor), fr.at(q.0, q.1, floor), fr.at(q.0, q.1, z), fr.at(p.0, p.1, z), beyond, col);
    }
}

// The tops of the walls of the top storey, under the roof.
fn wall_tops(b: &mut Batch, fr: &Frame, pal: &Pal, walk: &HouseWalk) {
    let k = walk.storeys - 1;
    let z = walk.top() + 0.1;
    b.mat = MAT_PLASTER;
    for w in walk.walls.iter() {
        if w.floor == k {
            let q = w.b;
            quad_pts(b, fr.at(q.a0, q.f0, z), fr.at(q.a1, q.f0, z), fr.at(q.a1, q.f1, z), fr.at(q.a0, q.f1, z), fr.at((q.a0 + q.a1) * 0.5, (q.f0 + q.f1) * 0.5, z - 20.0), pal.hex(0x8f8676));
        }
    }
}

// A flat piece of rubble of half sizes (x, y), `high`, turned, with its foot at (a, f, z).
fn scrap(b: &mut Batch, fr: &Frame, a: f64, f: f64, z: f64, x: f64, y: f64, high: f64, turn: f64, col: Color) {
    let (s, c) = (sin(turn as f32) as f64, cos(turn as f32) as f64);
    let at = |i: f64, j: f64, h: f64| -> P { [a + i * x * c - j * y * s, f + i * x * s + j * y * c, z + h] };
    let lo = [at(-1.0, -1.0, 0.0), at(1.0, -0.8, 0.0), at(0.8, 1.0, 0.0), at(-0.9, 0.7, 0.0)];
    let hi = [at(-0.8, -0.8, high), at(0.9, -0.7, high * 0.7), at(0.6, 0.8, high), at(-0.8, 0.6, high * 0.8)];
    solid(b, fr, lo, hi, col);
}

// Broken tiles, laths and plaster on the floor under the hole.
fn floor_rubble(b: &mut Batch, fr: &Frame, pal: &Pal, walk: &HouseWalk, t: &Torn) {
    let s = &walk.spec;
    let k = if barn::is(s.civic) { 0 } else { walk.storeys - 1 };
    let z = walk.floor_z(k);
    let h = &t.hole;
    let many = (h.long * h.wide / 130.0).floor().max(12.0).min(36.0) as i32;
    for i in 0..many {
        let n = 7000 + i * 8;
        let x = (t.draw(n) - 0.5) * 1.7 * h.long;
        let y = (t.draw(n + 1) - 0.5) * 2.6 * h.wide;
        let (a, f) = (h.a + x * h.ua - y * h.uf, h.f + x * h.uf + y * h.ua);
        if a < walk.a0 + 22.0 || a > walk.a1 - 22.0 || f < walk.f0 + 22.0 || f > walk.f1 - 22.0 || walk.wall_at(k, a, f) || walk.stairs.iter().any(|q| q.floor + 1 == k && q.b.has(a, f)) {
            continue;
        }
        let turn = 6.2831853 * t.draw(n + 2);
        let lift = 0.1 + 0.11 * (i % 9) as f64;
        let what = t.draw(n + 3);
        if what < 0.4 {
            b.mat = tiles(s) | MAT_INDOOR;
            scrap(b, fr, a, f, z + lift, 6.0 + 3.0 * t.draw(n + 4), 5.0, 1.6, turn, pal.roofs[s.ri].scaled(0.9));
        } else if what < 0.65 {
            b.mat = MAT_WOOD | MAT_INDOOR;
            scrap(b, fr, a, f, z + lift, 10.0 + 14.0 * t.draw(n + 4), 1.4, 1.4, turn, pal.hex(if what < 0.53 { LATH } else { OLD_WOOD }));
        } else {
            b.mat = MAT_PLASTER | MAT_INDOOR;
            let size = 2.5 + 7.0 * t.draw(n + 4);
            scrap(b, fr, a, f, z + lift, size, size * 0.8, 1.2 + 4.0 * t.draw(n + 5) * t.draw(n + 5), turn, pal.hex(PLASTER_WHITE).scaled(0.8 + 0.2 * t.draw(n + 6) as f32));
        }
    }
}

// And a few pieces on the ground before the wall that is nearest to the hole.
fn ground_rubble(b: &mut Batch, fr: &Frame, ctx: &Ctx, pal: &Pal, s: &HouseSpec, r: &Roof, t: &Torn) {
    let (hu, hv) = r.uv(t.hole.a, t.hole.f);
    let sg = if hv >= 0.0 { 1.0 } else { -1.0 };
    let edge = r.span + r.over;
    for i in 0..7 {
        let n = 8000 + i * 8;
        let u = (hu + (t.draw(n) - 0.5) * 2.0 * t.hole.long).max(4.0 - r.len).min(r.len - 4.0);
        let v = sg * (edge + 2.0 + 30.0 * t.draw(n + 1) * t.draw(n + 1));
        let (a, f) = r.af(u, v);
        let (x, y) = to_world(s, a, f);
        let z = ctx.ground(x, y) + 0.2 + 0.13 * i as f64;
        let turn = 6.2831853 * t.draw(n + 2);
        if t.draw(n + 3) < 0.7 {
            b.mat = tiles(s);
            scrap(b, fr, a, f, z, 4.0 + 5.0 * t.draw(n + 4), 3.5, 1.6, turn, pal.roofs[s.ri].scaled(0.85));
        } else {
            b.mat = MAT_WOOD;
            scrap(b, fr, a, f, z, 9.0 + 12.0 * t.draw(n + 4), 1.4, 1.5, turn, pal.hex(LATH));
        }
    }
}

// The holes of this house, cut and made. `b` holds the house from triangle `first` on; `walk`: its rooms, none for a closed house, under whose hole a
// dark room is drawn. `near`: with the small things.
pub(crate) fn add(b: &mut Batch, first: usize, fr: &Frame, ctx: &Ctx, pal: &Pal, s: &HouseSpec, holes: &Vec<RoofHole>, walk: Option<&HouseWalk>, near: bool) {
    let mut torn: Vec<Torn> = holes.iter().filter(|h| h.is_of(s)).map(|h| Torn::new(h)).collect();
    if torn.is_empty() {
        return;
    }
    let r = Roof::new(s);
    let near = near && pal.rich;
    if near {
        for i in 0..torn.len() {
            let list = notches(&r, &torn[i]);
            torn[i].notch_boxes = list.iter().map(shape_box).collect();
            torn[i].notches = list;
        }
    }
    cut_with(b, first, fr, s, &torn, Some(pal.hex(BOARDS)));
    let (mat, grain) = (b.mat, b.grain);
    let hall = barn::is(s.civic); // a barn has no ceiling: it is open to its roof
    if walk.is_none() {
        dark_room(b, fr, pal, s, &r);
    } else if let Some(w) = walk {
        if !hall {
            wall_tops(b, fr, pal, w);
        }
    }
    gables(b, fr, pal, s, &r);
    if !hall {
        attic_floor(b, fr, pal, &r, &torn);
        if pal.rich {
            joists(b, fr, pal, &r, &torn, near);
        }
    }
    if near && !hall {
        if let Some((cu, cv)) = town::chimney(s) {
            // the stack goes on down to the ceiling
            if !footless(&torn, cu, cv, 17.0, 17.0) {
                b.mat = MAT_BRICK;
                fr.cuboid(b, cu - 16.5, cu + 16.5, cv - 16.5, cv + 16.5, r.top - 0.4, r.top + r.rise * 0.4, pal.walls[2].scaled(0.8));
            }
        }
    }
    for i in 0..torn.len() {
        if !pal.rich {
            continue;
        }
        let t = &torn[i];
        let (away, under) = (besides(&torn, i, false), besides(&torn, i, true));
        edge(b, fr, pal, s, &r, t, &away);
        rafters(b, fr, pal, &r, t, &away, near);
        if !hall {
            ceiling_edge(b, fr, pal, &r, t, &under, near);
        }
        if near {
            teeth(b, fr, pal, s, &r, t, &away, 0.35 * (i % 2) as f64);
            patches(b, fr, pal, &r, t, &away);
            if let Some(w) = walk {
                floor_rubble(b, fr, pal, w, t);
            }
            ground_rubble(b, fr, ctx, pal, s, &r, t);
        }
    }
    b.mat = mat;
    b.grain = grain;
}
