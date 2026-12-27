// bridge - where a road of the lattice crosses a river of the rolling land (worldgen::islerivers). The river is dug through under the road
// (terrain.rs, Fresh::dig); the road is laid on the ground as it would be without it (Chunk::rn), and here come the deck's sides and
// underside, railings and piers. The railings stop a walker and a car; so do the sides below them, because the ground has one height
// at a point and that is the deck's: nobody wades through under a bridge.

use fang::batch::Batch;
use crate::mats::MAT_CONCRETE;
use worldgen::roads::OMT;
use worldgen::organic::{band_of, PAVED};
use worldgen::terrain::{seg_dist, Ctx};

use crate::chunk::surf;
use crate::gfx::Pal;
use crate::obstacle::{Obstacle, KIND_FENCE};
use crate::shapes::{pt, quad_pts, tri_pts};
use crate::street::{mitre_at, slide, VERGE_W};
use crate::town::{clip_chunk, lift_of, mark_poly, HALF, LIFT_KERB};

const SLICE: f64 = 24.0; // along the road, 40 to a segment
const SIDE: f64 = HALF + VERGE_W; // from the middle of the road to the side of the deck
const DEPTH: f64 = 26.0; // of the deck
const RAIL: f64 = 34.0; // height of the railing
const GAP: f64 = 4.0; // so far above the ground the road is a bridge

// One road, axis-parallel: the way (t, o) from its first end, t along and o to its left, to the chunk's own x and y.
struct Way {
    ax: f64,
    ay: f64,
    dx: f64,
    dy: f64,
}

impl Way {
    fn at(&self, t: f64, o: f64) -> (f64, f64) {
        (self.ax + self.dx * t - self.dy * o, self.ay + self.dy * t + self.dx * o)
    }
}

fn inside(p: (f64, f64)) -> bool {
    p.0 >= 0.0 && p.1 >= 0.0 && p.0 < 1000.0 && p.1 < 1000.0
}

// A bar between two points of the deck's side, `w` wide and `h` high, its top at `top` over each.
fn bar(b: &mut Batch, way: &Way, t0: f64, t1: f64, o: f64, z0: f64, z1: f64, top: f64, w: f64, h: f64, col: fang::color::Color) {
    let (a, c) = (way.at(t0, o - w * 0.5), way.at(t1, o - w * 0.5));
    let (d, e) = (way.at(t0, o + w * 0.5), way.at(t1, o + w * 0.5));
    let m = way.at((t0 + t1) * 0.5, o);
    let mid = pt(m.0, (z0 + z1) * 0.5 + top - h * 0.5, m.1);
    quad_pts(b, pt(a.0, z0 + top - h, a.1), pt(c.0, z1 + top - h, c.1), pt(c.0, z1 + top, c.1), pt(a.0, z0 + top, a.1), mid, col);
    quad_pts(b, pt(d.0, z0 + top - h, d.1), pt(e.0, z1 + top - h, e.1), pt(e.0, z1 + top, e.1), pt(d.0, z0 + top, d.1), mid, col);
    quad_pts(b, pt(a.0, z0 + top, a.1), pt(c.0, z1 + top, c.1), pt(e.0, z1 + top, e.1), pt(d.0, z0 + top, d.1), mid, col);
}

// An upright box round (t, o), `l` along the road and `w` across, without its ends.
fn upright(b: &mut Batch, way: &Way, t: f64, o: f64, l: f64, w: f64, lo: f64, hi: f64, col: fang::color::Color) {
    let c = [way.at(t - l * 0.5, o - w * 0.5), way.at(t + l * 0.5, o - w * 0.5), way.at(t + l * 0.5, o + w * 0.5), way.at(t - l * 0.5, o + w * 0.5)];
    let m = way.at(t, o);
    let mid = pt(m.0, (lo + hi) * 0.5, m.1);
    for k in 0..4 {
        let (p, q) = (c[k], c[(k + 1) & 3]);
        quad_pts(b, pt(p.0, lo, p.1), pt(q.0, lo, q.1), pt(q.0, hi, q.1), pt(p.0, hi, p.1), mid, col);
    }
}

// How much of the way t0 .. t1 at offset `o` lies in the chunk.
fn within(way: &Way, t0: f64, t1: f64, o: f64) -> (f64, f64) {
    let (mut lo, mut hi) = (t0, t1);
    let p = way.at(0.0, o);
    let ends = [(p.0, way.dx), (p.1, way.dy)];
    for k in 0..2 {
        let (at, d) = ends[k];
        if d.abs() < 1.0e-9 {
            if at < 0.0 || at >= 1000.0 {
                return (0.0, 0.0);
            }
            continue;
        }
        let (a, b) = ((0.0 - at) / d, (999.99 - at) / d);
        lo = lo.max(a.min(b));
        hi = hi.min(a.max(b));
    }
    (lo, hi)
}

// The bridges of the roads that run any way they like (isleroads.rs): piece by piece, the sides carried round the bends as the road's are.
fn add_pieces(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], rn: &[f32; 121], lifts: &mut Vec<u8>, obs: &mut Vec<Obstacle>, ox: f64, oy: f64, detail: bool) {
    let deck = pal.hex(0x9a9892);
    let rail = pal.hex(0x6f7478);
    let gap = |p: (f64, f64)| surf(rn, p.0, p.1) - surf(hn, p.0, p.1);
    for k in 0..ctx.opieces.len() {
        let p = ctx.opieces[k];
        let side = p.hw + band_of(p.road);
        let m = side + 40.0;
        if p.x1.min(p.x2) - m > ox + 1000.0 || p.x1.max(p.x2) + m < ox || p.y1.min(p.y2) - m > oy + 1000.0 || p.y1.max(p.y2) + m < oy {
            continue;
        }
        let len = ((p.x2 - p.x1) * (p.x2 - p.x1) + (p.y2 - p.y1) * (p.y2 - p.y1)).sqrt();
        if len < 1.0 {
            continue;
        }
        let way = Way { ax: p.x1 - ox, ay: p.y1 - oy, dx: (p.x2 - p.x1) / len, dy: (p.y2 - p.y1) / len };
        let ends = [mitre_at(ctx, p.x1, p.y1, way.dx, way.dy), mitre_at(ctx, p.x2, p.y2, -way.dx, -way.dy)];
        let n = (len / SLICE).ceil() as i32;
        for i in 0..n {
            let t0 = len * (i as f64) / (n as f64);
            let t1 = len * ((i + 1) as f64) / (n as f64);
            let t = (t0 + t1) * 0.5;
            if gap(way.at(t, 0.0)).max(gap(way.at(t, side))).max(gap(way.at(t, -side))) < GAP {
                continue;
            }
            // where the slice begins and ends at an offset
            let span = |o: f64| {
                let a = if i == 0 { slide(ends[0], way.dx, way.dy, o, len * 0.5) } else { t0 };
                let c = if i == n - 1 { len + slide(ends[1], way.dx, way.dy, o, len * 0.5) } else { t1 };
                (a, c)
            };
            let height = |q: (f64, f64)| surf(rn, q.0, q.1) + LIFT_KERB;
            let mid = way.at(t, 0.0);
            // the underside
            let (l, r) = (span(side), span(-side));
            let under = clip_chunk(&[way.at(l.0, side), way.at(l.1, side), way.at(r.1, -side), way.at(r.0, -side)]);
            for q in 1..under.len().max(2) - 1 {
                let c = [under[0], under[q], under[q + 1]];
                tri_pts(b, pt(c[0].0, height(c[0]) - DEPTH, c[0].1), pt(c[1].0, height(c[1]) - DEPTH, c[1].1), pt(c[2].0, height(c[2]) - DEPTH, c[2].1), pt(mid.0, height(mid) + 500.0, mid.1), deck);
            }
            if p.road > PAVED {
                // these roads have no shoulder of their own: the deck shows between their edge and the railing, and carries there too
                for s in 0..2 {
                    let (e, f) = if s == 0 { (side, p.hw) } else { (-side, -p.hw) };
                    let (u, w) = (span(e), span(f));
                    let top = clip_chunk(&[way.at(u.0, e), way.at(u.1, e), way.at(w.1, f), way.at(w.0, f)]);
                    for q in 1..top.len().max(2) - 1 {
                        let c = [top[0], top[q], top[q + 1]];
                        tri_pts(b, pt(c[0].0, height(c[0]), c[0].1), pt(c[1].0, height(c[1]), c[1].1), pt(c[2].0, height(c[2]), c[2].1), pt(mid.0, height(mid) - 500.0, mid.1), deck);
                    }
                }
                mark_poly(lifts, &under, lift_of(p.road)); // (as much as the road's own cells have)
            }
            for s in 0..2 {
                let e = if s == 0 { side } else { -side };
                let all = span(e);
                let (a, c) = within(&way, all.0, all.1, e);
                if c - a < 0.05 {
                    continue;
                }
                let (u, w) = (way.at(a, e), way.at(c, e));
                let (z0, z1) = (height(u), height(w));
                quad_pts(b, pt(u.0, z0 - DEPTH, u.1), pt(w.0, z1 - DEPTH, w.1), pt(w.0, z1, w.1), pt(u.0, z0, u.1), pt(mid.0, (z0 + z1) * 0.5, mid.1), deck);
                // open where another road comes in
                let q = way.at((a + c) * 0.5, e);
                let mut open = false;
                for j in 0..ctx.opieces.len() {
                    let o = ctx.opieces[j];
                    open = open || (j != k && seg_dist(q.0 + ox, q.1 + oy, o.x1, o.y1, o.x2, o.y2) < o.hw + band_of(o.road) - 6.0);
                }
                if open {
                    continue;
                }
                bar(b, &way, a, c, e, z0, z1, RAIL, 4.0, 4.0, rail);
                if detail {
                    bar(b, &way, a, c, e, z0, z1, RAIL * 0.55, 2.0, 3.0, rail);
                    if i % 3 == 0 {
                        upright(b, &way, (a + c) * 0.5, e, 4.0, 4.0, (z0 + z1) * 0.5 - 4.0, (z0 + z1) * 0.5 + RAIL, rail);
                    }
                }
                let mut f = Obstacle::new(KIND_FENCE);
                f.x = q.0 + ox;
                f.y = q.1 + oy;
                f.ux = way.dx;
                f.uy = way.dy;
                f.hu = (c - a) * 0.5 + 0.5;
                f.hv = 4.0;
                f.z0 = surf(hn, q.0, q.1).min(z0) - 30.0;
                f.top = z0.max(z1) + RAIL;
                obs.push(f);
            }
            // a pier every 8 slices or so where the road stands high enough
            let turn = ((p.along + t) / SLICE).floor() as i32;
            if turn % 8 == 4 && inside(mid) && gap(mid) > DEPTH + 25.0 {
                upright(b, &way, t, 0.0, 16.0, side * 1.5, surf(hn, mid.0, mid.1) - 25.0, height(mid) - DEPTH + 2.0, deck);
            }
        }
    }
}

// `hn` is the ground's mesh, `rn` the one the road is laid on.
pub fn add(b: &mut Batch, ctx: &Ctx, pal: &Pal, hn: &[f32; 121], rn: &[f32; 121], lifts: &mut Vec<u8>, obs: &mut Vec<Obstacle>, ox: f64, oy: f64, detail: bool) {
    let o = OMT as f64;
    let deck = pal.hex(0x9a9892);
    let rail = pal.hex(0x6f7478);
    let gap = |p: (f64, f64)| surf(rn, p.0, p.1) - surf(hn, p.0, p.1);
    b.mat = MAT_CONCRETE;
    if ctx.seed.laid() {
        add_pieces(b, ctx, pal, hn, rn, lifts, obs, ox, oy, detail);
        return;
    }
    for k in 0..ctx.lat.nseg {
        let s = ctx.lat.seg[k];
        let flat = s[1] == s[3];
        let way = Way { ax: (s[0] as f64) * o - ox, ay: (s[1] as f64) * o - oy, dx: if flat { 1.0 } else { 0.0 }, dy: if flat { 0.0 } else { 1.0 } };
        let (along, across) = if flat { (way.ax, way.ay) } else { (way.ay, way.ax) };
        if along > 1000.0 || along + o < 0.0 || across > 1000.0 + SIDE || across < -SIDE {
            continue;
        }
        let mut n = 0;
        while (n as f64) * SLICE < o {
            let t0 = ((n as f64) * SLICE).max(-along);
            let t1 = ((n as f64 + 1.0) * SLICE).min(1000.0 - along);
            n += 1;
            if t1 - t0 < 0.01 {
                continue;
            }
            let t = (t0 + t1) * 0.5;
            // (surf holds a point beside the chunk to its border)
            if gap(way.at(t, 0.0)).max(gap(way.at(t, SIDE))).max(gap(way.at(t, -SIDE))) < GAP {
                continue;
            }
            let height = |t: f64, o: f64| {
                let p = way.at(t, o);
                surf(rn, p.0, p.1) + LIFT_KERB
            };
            // the underside, as far as it is in this chunk
            let left = if flat { 1.0 } else { -1.0 }; // which way across `o` grows
            let (mut o0, mut o1) = ((0.0 - across) * left, (1000.0 - across) * left);
            if o0 > o1 {
                std::mem::swap(&mut o0, &mut o1);
            }
            o0 = o0.max(-SIDE);
            o1 = o1.min(SIDE);
            if o1 - o0 > 0.1 {
                let c = [way.at(t0, o0), way.at(t1, o0), way.at(t1, o1), way.at(t0, o1)];
                let m = way.at(t, (o0 + o1) * 0.5);
                let above = pt(m.0, height(t, 0.0), m.1);
                quad_pts(
                    b,
                    pt(c[0].0, height(t0, o0) - DEPTH, c[0].1),
                    pt(c[1].0, height(t1, o0) - DEPTH, c[1].1),
                    pt(c[2].0, height(t1, o1) - DEPTH, c[2].1),
                    pt(c[3].0, height(t0, o1) - DEPTH, c[3].1),
                    above,
                    deck,
                );
            }
            for side in 0..2 {
                let e = if side == 0 { SIDE } else { -SIDE };
                let p = way.at(t, e);
                if !inside(p) {
                    continue;
                }
                // open where another road comes in
                let mut open = false;
                for q in 0..ctx.lat.nseg {
                    let r = ctx.lat.seg[q];
                    if (r[1] == r[3]) != flat {
                        let (x0, y0, x1, y1) = ((r[0] as f64) * o - ox, (r[1] as f64) * o - oy, (r[2] as f64) * o - ox, (r[3] as f64) * o - oy);
                        open = open || (p.0 > x0.min(x1) - SIDE && p.0 < x0.max(x1) + SIDE && p.1 > y0.min(y1) - SIDE && p.1 < y0.max(y1) + SIDE);
                    }
                }
                let (z0, z1) = (height(t0, e), height(t1, e));
                let (a, c) = (way.at(t0, e), way.at(t1, e));
                let m = way.at(t, 0.0);
                quad_pts(b, pt(a.0, z0 - DEPTH, a.1), pt(c.0, z1 - DEPTH, c.1), pt(c.0, z1, c.1), pt(a.0, z0, a.1), pt(m.0, (z0 + z1) * 0.5, m.1), deck);
                if open {
                    continue;
                }
                bar(b, &way, t0, t1, e, z0, z1, RAIL, 4.0, 4.0, rail);
                if detail {
                    bar(b, &way, t0, t1, e, z0, z1, RAIL * 0.55, 2.0, 3.0, rail);
                    if n % 3 == 0 {
                        upright(b, &way, t, e, 4.0, 4.0, (z0 + z1) * 0.5 - 4.0, (z0 + z1) * 0.5 + RAIL, rail);
                    }
                }
                let mut f = Obstacle::new(KIND_FENCE);
                f.x = p.0 + ox;
                f.y = p.1 + oy;
                f.ux = way.dx;
                f.uy = way.dy;
                f.hu = (t1 - t0) * 0.5 + 0.5;
                f.hv = 4.0;
                f.z0 = surf(hn, p.0, p.1).min(z0) - 30.0;
                f.top = z0.max(z1) + RAIL;
                obs.push(f);
            }
            // a pier in the middle of the slices 8 apart that stand high enough
            let m = way.at(t, 0.0);
            if n % 8 == 4 && inside(m) && gap(m) > DEPTH + 25.0 {
                upright(b, &way, t, 0.0, 16.0, SIDE * 1.5, surf(hn, m.0, m.1) - 25.0, height(t, 0.0) - DEPTH + 2.0, deck);
            }
        }
    }
}
