// deck - floors over the beach and the sea: the quays, moles and jetties of worldgen::places. A floor is a surface like a road's: it lies on
// Chunk::rn, which `raise` lifts to its level at the nodes round it, and `lay` marks the cells of Chunk::lift that carry (world.rs, `base`).
// So whoever stands there is dry, and the ground still has one height at a point: nobody wades, swims or rows through under a jetty. Walls
// along its edges stop who comes from the water; who stands on it may step off.
//
// The shore line and the bed are as they were (far.frag draws them from the same numbers): walls and piles go down to the bed.

use fang::batch::{Batch, MAT_CONCRETE, MAT_WOOD};
use worldgen::places::{Places, Quay, FERRY, FERRY_ISLE};

use crate::chunk::surf;
use crate::landmarks::{Patch, SEA_BED};
use crate::obstacle::{Obstacle, KIND_FENCE, KIND_STAND};
use crate::shapes::{pt, quad_pts, tri_pts};
use crate::town::{clip_chunk, mark_poly};

pub const LIFT: f64 = 2.0; // of the floor over the level of the yard before it
const NEAR: f64 = 142.0; // a node so near may be a corner of a cell of nodes with floor in it
const STEP: f64 = 100.0; // the floor and its edges are laid in pieces so long
const WALL: f64 = 14.0; // half as thick as what stops a swimmer at the edge: more than a cell of `lift` reaches out
const KERB: [f64; 2] = [12.0, 7.0]; // the beam along the edge: its width and height
const PLANK: f64 = 9.0; // how thick a floor on piles is
const PILE_GAP: f64 = 200.0;

// Lifts the nodes of `rn` round every floor to its level.
pub fn raise(rn: &mut [f32; 121], places: &Places, ox: f64, oy: f64) {
    for q in places.quays.iter() {
        for k in 0..q.decks.len() {
            let p = q.deck(k);
            if worldgen::organic::rpad_distance(&p, ox + 500.0, oy + 500.0, 1.0) > 900.0 {
                continue;
            }
            for j in 0..11 {
                for i in 0..11 {
                    if worldgen::organic::rpad_distance(&p, ox + (i as f64) * 100.0, oy + (j as f64) * 100.0, 1.0) < NEAR {
                        rn[j * 11 + i] = rn[j * 11 + i].max(p[6] as f32);
                    }
                }
            }
        }
    }
}

// Is (a, o) on another floor of the quay? There an edge is open.
fn joined(q: &Quay, but: usize, a: f64, o: f64) -> bool {
    for k in 0..q.decks.len() {
        let d = q.decks[k];
        if k != but && a > d.a0 - 1.0 && a < d.a1 + 1.0 && o > d.o0 - 1.0 && o < d.o1 + 1.0 {
            return true;
        }
    }
    false
}

// The floors of a quay, as far as they are in the chunk. From afar the ground is not known: walls and piles go deep enough for any bed.
pub fn lay(patch: &mut Patch, q: &Quay) {
    let (ox, oy) = (patch.ox(), patch.oy());
    let (hn, pal, detail) = (patch.hn, patch.pal, patch.detail);
    let b = &mut *patch.b;
    let obs = &mut *patch.obs;
    let lifts = &mut *patch.lifts;
    let s = q.at;
    let z = s.z + LIFT;
    for k in 0..q.decks.len() {
        let d = q.decks[k];
        if worldgen::organic::rpad_distance(&q.deck(k), ox + 500.0, oy + 500.0, 1.0) > 760.0 {
            continue;
        }
        let at = |a: f64, o: f64| {
            let p = s.at(a, o);
            (p.0 - ox, p.1 - oy)
        };
        let inside = |p: (f64, f64)| p.0 >= 0.0 && p.1 >= 0.0 && p.0 < 1000.0 && p.1 < 1000.0;
        let foot = |p: (f64, f64)| match hn {
            Some(h) => (surf(h, p.0, p.1) - 12.0).min(z - 20.0),
            None => SEA_BED,
        };
        let top = pal.hex(if d.solid { 0xa09d94 } else { 0x8a6f52 });
        let side = pal.hex(if d.solid { 0x77746c } else { 0x5b4836 });
        b.mat = if d.solid { MAT_CONCRETE } else { MAT_WOOD };
        // the floor
        let (na, no) = (((d.a1 - d.a0) / STEP).ceil() as i32, ((d.o1 - d.o0) / STEP).ceil() as i32);
        for j in 0..no {
            for i in 0..na {
                let (a0, a1) = (d.a0 + (d.a1 - d.a0) * (i as f64) / (na as f64), d.a0 + (d.a1 - d.a0) * ((i + 1) as f64) / (na as f64));
                let (o0, o1) = (d.o0 + (d.o1 - d.o0) * (j as f64) / (no as f64), d.o0 + (d.o1 - d.o0) * ((j + 1) as f64) / (no as f64));
                if joined(q, k, (a0 + a1) * 0.5, (o0 + o1) * 0.5) && q.decks.iter().take(k).any(|e| (a0 + a1) * 0.5 > e.a0 && (a0 + a1) * 0.5 < e.a1 && (o0 + o1) * 0.5 > e.o0 && (o0 + o1) * 0.5 < e.o1) {
                    continue; // two floors in one plane would flicker
                }
                let p = clip_chunk(&[at(a0, o0), at(a1, o0), at(a1, o1), at(a0, o1)]);
                for t in 1..p.len().max(2) - 1 {
                    let c = [p[0], p[t], p[t + 1]];
                    tri_pts(b, pt(c[0].0, z, c[0].1), pt(c[1].0, z, c[1].1), pt(c[2].0, z, c[2].1), pt(c[0].0, z - 500.0, c[0].1), top);
                }
            }
        }
        mark_poly(lifts, &clip_chunk(&[at(d.a0, d.o0), at(d.a1, d.o0), at(d.a1, d.o1), at(d.a0, d.o1)]), LIFT);
        // its edges: the far end and the two sides (the near end lies on the yard)
        let mid = ((d.a0 + d.a1) * 0.5, (d.o0 + d.o1) * 0.5);
        for e in 0..3 {
            let long = if e == 0 { d.o1 - d.o0 } else { d.a1 - d.a0 };
            let n = (long / STEP).ceil() as i32;
            for i in 0..n {
                let (t0, t1) = (long * (i as f64) / (n as f64), long * ((i + 1) as f64) / (n as f64));
                let spot = |t: f64, inward: f64| if e == 0 { (d.a1 - inward, d.o0 + t) } else if e == 1 { (d.a0 + t, d.o0 + inward) } else { (d.a0 + t, d.o1 - inward) };
                let m = spot((t0 + t1) * 0.5, 0.0);
                if joined(q, k, m.0, m.1) {
                    continue;
                }
                let c = at(m.0, m.1);
                if !inside(c) {
                    continue; // the chunk its middle is in has all of it
                }
                let (u, w) = (spot(t0, 0.0), spot(t1, 0.0));
                let (u, w) = (at(u.0, u.1), at(w.0, w.1));
                let within = at(mid.0, mid.1);
                let low = if d.solid { foot(u).min(foot(w)) } else { z - PLANK };
                let back = pt(within.0, z - 1.0, within.1);
                quad_pts(b, pt(u.0, low, u.1), pt(w.0, low, w.1), pt(w.0, z, w.1), pt(u.0, z, u.1), back, side);
                // (no kerb across the ferry's ramp where her own comes down on it)
                if detail && !(e == 0 && k == 0 && (q.kind == FERRY || q.kind == FERRY_ISLE)) {
                    let (u1, w1) = (spot(t0, KERB[0]), spot(t1, KERB[0]));
                    let (u1, w1) = (at(u1.0, u1.1), at(w1.0, w1.1));
                    let up = z + KERB[1];
                    let under = pt(c.0, z - 500.0, c.1);
                    quad_pts(b, pt(u.0, up, u.1), pt(w.0, up, w.1), pt(w1.0, up, w1.1), pt(u1.0, up, u1.1), under, side);
                    quad_pts(b, pt(u.0, z, u.1), pt(w.0, z, w.1), pt(w.0, up, w.1), pt(u.0, up, u.1), back, side);
                    let out = spot((t0 + t1) * 0.5, -50.0);
                    let out = at(out.0, out.1);
                    quad_pts(b, pt(u1.0, z, u1.1), pt(w1.0, z, w1.1), pt(w1.0, up, w1.1), pt(u1.0, up, u1.1), pt(out.0, z, out.1), side);
                }
                let mut f = Obstacle::new(if d.solid { KIND_STAND } else { KIND_FENCE });
                f.x = c.0 + ox;
                f.y = c.1 + oy;
                f.ux = (w.0 - u.0) / (t1 - t0);
                f.uy = (w.1 - u.1) / (t1 - t0);
                f.hu = (t1 - t0) * 0.5 + 0.5;
                f.hv = WALL;
                f.z0 = foot(c) - 20.0;
                f.top = s.z - 4.0;
                obs.push(f);
            }
        }
        if !d.solid {
            piles(b, &at, d.a0, d.a1, d.o0, d.o1, z - PLANK, &foot, &inside, side);
        }
    }
}

// Two rows of piles under a floor, their heads just under it.
fn piles(b: &mut Batch, at: &dyn Fn(f64, f64) -> (f64, f64), a0: f64, a1: f64, o0: f64, o1: f64, head: f64, foot: &dyn Fn((f64, f64)) -> f64, inside: &dyn Fn((f64, f64)) -> bool, col: fang::color::Color) {
    let (na, no) = (((a1 - a0) / PILE_GAP).round().max(1.0) as i32, ((o1 - o0) / PILE_GAP).round().max(1.0) as i32);
    for j in 0..no + 1 {
        for i in 0..na + 1 {
            let p = at(a0 + 10.0 + (a1 - a0 - 20.0) * (i as f64) / (na as f64), o0 + 10.0 + (o1 - o0 - 20.0) * (j as f64) / (no as f64));
            let low = foot(p);
            if inside(p) && head - low > 14.0 {
                crate::shapes::prism(b, p.0, p.1, low, 7.0, head - low, 6, false, col);
            }
        }
    }
}
