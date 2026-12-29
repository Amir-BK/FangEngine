// fishers - what stands at the fishermen's place (worldgen::places::Quay, FISHERS) besides its jetties (deck.rs) and its sheds (wharf.rs):
// the end of the track from the gate to the jetty, nets on their poles, racks of split fish, lobster pots and barrels, two boats pulled up and turned
// over, a slip of logs into the water, a fire place with benches, firewood, and a lamp post at the jetty's end with nothing in it.
//
// Places are the quay's (a, o): a out to sea, o to its left, both from the shore.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CONCRETE, MAT_DIRT, MAT_ROCK, MAT_WOOD};
use fang::color::Color;
use fang::math::{Mat4, Vec3};
use worldgen::hash::mix;
use worldgen::places::Quay;

use crate::boatmodel::{self, at_rest, boat_mesh, ROW};
use crate::deck::LIFT;
use crate::landmarks::Patch;
use crate::obstacle::{Obstacle, KIND_FENCE, KIND_STAND};
use crate::solids::{face, sheet, tube, Here};
use crate::shapes::{boulder, link, prism, quad_pts, tri_pts};
use crate::town::{clip_chunk, Frame};

const POST: u32 = 0x6b5a46;
const PALE: u32 = 0x9a8c74;
const NET: u32 = 0x4d5a55;
const FISH: u32 = 0xb08a5c;

// A rowing boat's hull as a part of a batch: its still waterline at `at`, its bow towards `angle` (radians in the plane of the ground,
// from x towards y); `over`: keel up, without its oars.
pub(crate) fn boat(b: &mut Batch, paint: u8, at: Vec3, angle: f64, over: bool, far: bool) {
    let m = boat_mesh(ROW, paint, far);
    let bones = boatmodel::bones(ROW, &at_rest());
    let turn = Mat4::rotation_x(if over { 3.14159265 } else { 0.0 });
    let model = Mat4::translation(at).mul(&Mat4::rotation_y(-(angle as f32))).mul(&turn);
    let base = b.positions.len() as u32;
    for i in 0..m.positions.len() {
        let p = bones[m.bones[i] as usize].transform_point(m.positions[i]);
        b.add_vertex(model.transform_point(p));
    }
    for t in 0..m.colors.len() {
        if over && m.bones[m.indices[t * 3] as usize] != 0 {
            continue;
        }
        b.mat = m.mats[t];
        b.add_tri(base + m.indices[t * 3], base + m.indices[t * 3 + 1], base + m.indices[t * 3 + 2], m.colors[t]);
    }
}

// A cord, as a flat strip seen from both its sides: `wide` across it, `face` the way one of the sides looks. (A round link would be four
// times the vertices, and there are hundreds.)
fn cord_strip(b: &mut Batch, p: Vec3, q: Vec3, wide: Vec3, face: Vec3, col: Color) {
    for way in [-1.0f32, 1.0] {
        quad_pts(b, p - wide, q - wide, q + wide, p + wide, (p + q) * 0.5 - face * way, col);
    }
}

// The place's frame as a house's: `at(a, -o, height)`.
fn frame(p: &Patch, q: &Quay) -> Frame {
    Frame { x: q.at.x - p.ox(), y: q.at.y - p.oy(), fx: q.at.uy, fy: -q.at.ux }
}

// Is the thing at (a, o) this chunk's? And the ground under it, if so.
fn here(p: &Patch, q: &Quay, a: f64, o: f64) -> Option<f64> {
    let (x, y) = q.at.at(a, o);
    if p.holds(x, y) { Some(p.ground(x, y).max(if p.hn.is_none() { q.at.z } else { -400.0 })) } else { None }
}

// Something that stops people: its middle, half its length along `a` and along `o`.
fn stop(p: &mut Patch, q: &Quay, kind: u8, a: f64, o: f64, ha: f64, ho: f64, z0: f64, top: f64) {
    let mut ob = Obstacle::new(kind);
    let (x, y) = q.at.at(a, o);
    ob.x = x;
    ob.y = y;
    ob.ux = q.at.ux;
    ob.uy = q.at.uy;
    ob.hu = ha;
    ob.hv = ho;
    ob.z0 = z0;
    ob.top = top;
    p.obs.push(ob);
}

// A round thing standing on the ground: a barrel, a stump.
fn round(p: &mut Patch, q: &Quay, a: f64, o: f64, z: f64, r: f64, h: f64, col: Color) {
    let (x, y) = q.at.at(a, o);
    let (lx, ly) = (x - p.ox(), y - p.oy());
    prism(p.b, lx, ly, z - 2.0, r, h + 2.0, 9, true, col);
}

fn track(p: &mut Patch, q: &Quay) {
    let (ox, oy) = (p.ox(), p.oy());
    let z = q.at.z;
    // the worn way, and the two ruts in it
    for (o0, o1, lift, col) in [(-46.0, 46.0, 0.5, 0x93815f), (-30.0, -16.0, 1.1, 0x75654a), (16.0, 30.0, 1.1, 0x75654a)] {
        // (the road runs in from the gate as far as a = -900: from there on)
        for k in 0..2 {
            let (a0, a1) = (-900.0 + 100.0 * (k as f64), -800.0 + 100.0 * (k as f64));
            let at = |a: f64, o: f64| {
                let w = q.at.at(a, o);
                (w.0 - ox, w.1 - oy)
            };
            let c = clip_chunk(&[at(a0, o0), at(a1, o0), at(a1, o1), at(a0, o1)]);
            let col = p.pal.hex(col);
            p.b.mat = MAT_DIRT;
            for t in 1..c.len().max(2) - 1 {
                let pt = |v: (f64, f64), h: f64| crate::shapes::pt(v.0, h, v.1);
                tri_pts(p.b, pt(c[0], z + lift), pt(c[t], z + lift), pt(c[t + 1], z + lift), pt(c[0], z - 500.0), col);
            }
        }
    }
}

// Three lines of poles with the nets hung over them to dry, inland of the sheds.
fn nets(p: &mut Patch, q: &Quay) {
    let fr = frame(p, q);
    let (post, net, cork) = (p.pal.hex(POST), p.pal.hex(NET), p.pal.hex(0xa2633c));
    for (line, a, o0, n) in [(0u32, -1520.0, 330.0, 3), (1, -1390.0, 250.0, 3), (2, -1250.0, 420.0, 2)] {
        for k in 0..n {
            let (u, v) = (o0 + 190.0 * (k as f64), o0 + 190.0 * (k as f64 + 1.0));
            let z = match here(p, q, a, (u + v) * 0.5) {
                Some(z) => z,
                None => continue,
            };
            p.b.mat = MAT_WOOD;
            for o in [u, v] {
                link(p.b, fr.at(a, -o, z - 4.0), fr.at(a + 3.0, -o, z + 96.0), 4.0, 3.0, post);
            }
            if p.far {
                continue;
            }
            link(p.b, fr.at(a + 3.0, -u, z + 93.0), fr.at(a + 3.0, -v, z + 93.0), 1.6, 1.6, post);
            stop(p, q, KIND_FENCE, a + 2.0, (u + v) * 0.5, 4.0, 95.0, z - 10.0, z + 95.0);
            if !p.detail {
                continue;
            }
            // the net: its cords sag between the poles, the threads hang between them
            let cord = |i: i32, t: f64| {
                let sag = 4.0 * t * (1.0 - t) * (6.0 + 5.0 * (i as f64));
                fr.at(a + 3.0 + 3.0 * (i as f64), -(u + (v - u) * t), z + 90.0 - 17.0 * (i as f64) - sag)
            };
            p.b.mat = MAT_PLAIN;
            let up = Vec3::new(0.0, 0.008, 0.0);
            let along = fr.at(a, -1.0, 0.0) - fr.at(a, 0.0, 0.0);
            let face = fr.at(a + 1.0, 0.0, 0.0) - fr.at(a, 0.0, 0.0);
            for i in 0..4 {
                for j in 0..4 {
                    cord_strip(p.b, cord(i, (j as f64) / 4.0), cord(i, (j as f64 + 1.0) / 4.0), up, face, net);
                }
            }
            for j in 0..10 {
                let t = (j as f64) / 9.0;
                for i in 0..3 {
                    cord_strip(p.b, cord(i, t), cord(i + 1, t), along * 0.6, face, net);
                }
                if j % 3 == 1 && mix(line, (k * 20 + j) as u32) % 3 != 0 {
                    let c = cord(3, t);
                    link(p.b, c, Vec3::new(c.x, c.y - 0.06, c.z), 2.6, 2.6, cork);
                }
            }
        }
    }
}

// A dried fish that hangs by its tail from `h` (the string's knot, u along its height, w across its thickness), `long` from there to its nose: split at the
// belly and held open by a splint, with its forked tail, its fins, its gills and its eye.
pub(crate) fn dried(b: &mut Batch, h: &Here, long: f64, tone: f32, dark: Color, pale: Color) {
    let k = long / 20.0;
    // (how far down, to the back, to the belly, half how thick)
    let line = [(2.6, 0.55, 0.55, 0.32), (5.2, 1.3, 1.2, 0.5), (8.6, 2.0, 2.2, 0.85), (12.6, 2.2, 2.9, 1.15), (15.6, 2.0, 2.5, 1.2), (17.8, 1.35, 1.6, 0.95), (19.4, 0.55, 0.75, 0.5), (20.0, 0.2, 0.3, 0.2)];
    let (back, side, belly) = (dark.scaled(tone), dark.mix(pale, 0.55).scaled(tone), pale.scaled(tone));
    let ring = |i: usize, j: usize| {
        let (d, up, low, thick) = line[i];
        let p = [(up, 0.0), (up * 0.62, 0.8), (-low * 0.1, 1.0), (-low * 0.72, 0.72), (-low, 0.0), (-low * 0.72, -0.72), (-low * 0.1, -1.0), (up * 0.62, -0.8)][j % 8];
        h.at(p.0 * k, p.1 * thick * k, -d * k)
    };
    for i in 0..line.len() - 1 {
        let mid = h.at(0.0, 0.0, -(line[i].0 + line[i + 1].0) * 0.5 * k);
        for j in 0..8 {
            let col = match j { 0 | 7 => back, 1 | 6 => side, _ => belly };
            let col = if i >= 5 { col.scaled(0.8) } else { col };
            face(b, [ring(i, j), ring(i, j + 1), ring(i + 1, j + 1), ring(i + 1, j)], mid, col);
        }
    }
    let at = |u: f64, w: f64, d: f64| h.at(u * k, w * k, -d * k);
    // the tail, the fins of its back and its belly
    let fin = back.scaled(0.82);
    sheet(b, [at(0.5, 0.0, 3.0), at(3.0, 0.1, -0.6), at(1.3, 0.0, 0.8), at(0.0, 0.0, 1.6)], fin);
    sheet(b, [at(-0.5, 0.0, 3.0), at(-3.0, -0.1, -0.6), at(-1.3, 0.0, 0.8), at(0.0, 0.0, 1.6)], fin);
    sheet(b, [at(1.0, 0.0, 6.0), at(2.6, 0.1, 6.4), at(2.9, 0.1, 7.0), at(1.7, 0.0, 8.6)], fin);
    sheet(b, [at(1.8, 0.0, 9.4), at(3.7, -0.1, 9.9), at(4.0, -0.1, 10.8), at(2.1, 0.0, 13.0)], fin);
    sheet(b, [at(-1.2, 0.0, 6.2), at(-2.9, 0.1, 6.5), at(-3.0, 0.1, 7.2), at(-2.0, 0.0, 8.8)], fin);
    // the cut: dark inside, its lips drawn apart
    let deep = Color::rgb(92, 48, 36).scaled(tone);
    for s in [-1.0, 1.0] {
        sheet(b, [at(-2.0, s * 0.5, 9.2), at(-3.7, s * 1.25, 11.2), at(-3.6, s * 1.15, 13.6), at(-2.4, s * 0.7, 15.0)], belly.scaled(0.9));
        let mid = h.at(5.0, 0.0, -12.0 * k);
        face(b, [at(-2.35, 0.0, 9.0), at(-2.75, s * 0.8, 11.2), at(-2.75, s * 0.75, 13.6), at(-2.6, 0.0, 15.2)], mid, deep);
        // the fin behind the gill, the gill, the eye
        sheet(b, [at(-0.6, s * 1.25, 14.8), at(-0.2, s * 1.9, 12.6), at(-1.2, s * 1.9, 12.2), at(-1.4, s * 1.2, 14.4)], fin);
        let look = h.at(0.0, 0.0, -16.0 * k);
        face(b, [at(1.3, s * 1.06, 15.9), at(1.4, s * 0.98, 16.3), at(-1.3, s * 1.12, 16.5), at(-1.4, s * 1.2, 16.0)], look, deep.scaled(0.8));
        face(b, [at(0.75, s * 0.93, 17.5), at(0.95, s * 0.83, 18.0), at(0.55, s * 0.83, 18.4), at(0.3, s * 0.94, 17.9)], look, Color::rgb(28, 26, 24));
    }
    tube(b, &[at(-3.4, -1.5, 12.3), at(-3.4, 1.5, 12.3)], &[0.16, 0.16], 4, Color::rgb(140, 116, 78));
}

// Two racks of split fish between the smokehouse and the water.
fn racks(p: &mut Patch, q: &Quay) {
    let fr = frame(p, q);
    let post = p.pal.hex(POST);
    let (dark, pale) = (p.pal.hex(0x6c6048), p.pal.hex(0xa8916a));
    for (k, a, o) in [(0u32, -950.0, -760.0), (1, -950.0, -590.0)] {
        let z = match here(p, q, a, o) {
            Some(z) => z,
            None => continue,
        };
        p.b.mat = MAT_WOOD;
        for u in [a - 110.0, a, a + 110.0] {
            link(p.b, fr.at(u, -(o - 30.0), z - 4.0), fr.at(u, -o, z + 92.0), 4.0, 3.0, post);
            link(p.b, fr.at(u, -(o + 30.0), z - 4.0), fr.at(u, -o, z + 92.0), 4.0, 3.0, post);
        }
        if p.far {
            continue;
        }
        for (side, high) in [(0.0, 94.0), (-13.0, 58.0), (13.0, 58.0)] {
            link(p.b, fr.at(a - 120.0, -(o + side), z + high), fr.at(a + 120.0, -(o + side), z + high), 1.8, 1.8, post);
        }
        stop(p, q, KIND_FENCE, a, o, 118.0, 24.0, z - 10.0, z + 94.0);
        if !p.detail {
            continue;
        }
        p.b.mat = MAT_PLAIN;
        let twine = p.pal.hex(0x8a7a58);
        for (row, side, high) in [(0u32, 0.0, 94.0), (1, -13.0, 58.0), (2, 13.0, 58.0)] {
            for j in 0..15 {
                let roll = mix(k * 100 + row, j);
                if roll % 8 == 0 {
                    continue;
                }
                let u = a - 103.0 + 14.7 * (j as f64);
                if (u - a).abs() < 5.0 {
                    continue;
                }
                let long = 22.0 + (roll % 7) as f64;
                let tone = 0.82 + ((roll >> 4) % 6) as f32 * 0.07;
                // its flat side to those who walk along, a little turned; the head swings out
                let o0 = fr.at(u, -(o + side), z + high);
                let bed = Here { origin: o0, u: fr.at(u + 1.0, -(o + side), z + high) - o0, w: fr.at(u, -(o + side) + 1.0, z + high) - o0, up: fr.at(u, -(o + side), z + high + 1.0) - o0 };
                let way = (if (roll >> 9) % 2 == 0 { 0.0 } else { 3.1415926 }) + (((roll >> 12) % 100) as f64 - 50.0) * 0.009;
                let hung = bed.moved(0.0, 0.0, 0.0, way);
                tube(p.b, &[hung.at(-0.3, -1.9, 0.0), hung.at(0.0, 0.0, 2.2), hung.at(0.3, 1.9, 0.0), hung.at(0.0, 0.3, -4.4 - long * 0.11)], &[0.24, 0.24, 0.24, 0.24], 4, twine);
                dried(p.b, &hung.moved(0.0, 0.2, -2.6, 0.0), long, tone, dark, pale);
            }
        }
    }
}

// Lobster pots in stacks: slats on two frames.
fn pots(p: &mut Patch, q: &Quay) {
    if p.far {
        return;
    }
    let fr = frame(p, q);
    let (wood, net) = (p.pal.hex(PALE), p.pal.hex(NET));
    for (a, o, high, deck) in [(-770.0, 180.0, 3, false), (-815.0, 228.0, 2, false), (-790.0, -190.0, 2, false), (-1180.0, 250.0, 3, false), (-655.0, 650.0, 2, false), (1765.0, -380.0, 2, true), (1800.0, -325.0, 1, true)] {
        let z = match here(p, q, a, o) {
            Some(z) => if deck { q.at.z + LIFT } else { z },
            None => continue,
        };
        for k in 0..high {
            let y = z + 19.0 * (k as f64);
            let (u, f) = (a + (k as f64) * 3.0, -o);
            p.b.mat = MAT_WOOD;
            fr.cuboid(p.b, u - 21.0, u + 21.0, f - 14.0, f + 14.0, y, y + 2.5, wood.scaled(0.8));
            let along = fr.at(u + 1.0, f, y) - fr.at(u, f, y);
            for v in [u - 20.0, u, u + 20.0] {
                let hoop = [(f - 13.0, y + 2.0), (f - 13.0, y + 12.0), (f - 6.0, y + 17.0), (f + 6.0, y + 17.0), (f + 13.0, y + 12.0), (f + 13.0, y + 2.0)];
                for n in 0..5 {
                    cord_strip(p.b, fr.at(v, hoop[n].0, hoop[n].1), fr.at(v, hoop[n + 1].0, hoop[n + 1].1), along * 1.3, along, wood);
                }
            }
            p.b.mat = MAT_PLAIN;
            let up = Vec3::new(0.0, 0.01, 0.0);
            let out = fr.at(u, f + 1.0, y) - fr.at(u, f, y);
            for (g, high, col) in [(f - 6.0, 17.0, wood), (f + 6.0, 17.0, wood), (f - 13.5, 8.0, net), (f + 13.5, 8.0, net)] {
                cord_strip(p.b, fr.at(u - 20.0, g, y + high), fr.at(u + 20.0, g, y + high), up, out, col);
            }
        }
        stop(p, q, KIND_FENCE, a, o, 23.0, 15.0, z - 10.0, z + 19.0 * (high as f64));
    }
}

fn barrels(p: &mut Patch, q: &Quay) {
    let fr = frame(p, q);
    let (wood, iron) = (p.pal.hex(0x76563a), p.pal.hex(0x3b3936));
    for (a, o, deck) in [(-1120.0, -720.0, false), (-1090.0, -742.0, false), (-1125.0, -755.0, false), (-640.0, 330.0, false), (-668.0, 352.0, false), (1760.0, 390.0, true), (1788.0, 368.0, true), (-760.0, 1180.0, false)] {
        let z = match here(p, q, a, o) {
            Some(z) => if deck { q.at.z + LIFT } else { z },
            None => continue,
        };
        p.b.mat = MAT_WOOD;
        round(p, q, a, o, z, 13.0, 36.0, wood);
        if p.detail {
            p.b.mat = MAT_PLAIN;
            for y in [z + 7.0, z + 28.0] {
                round(p, q, a, o, y, 13.8, 1.0, iron);
            }
            fr.cuboid(p.b, a - 8.0, a + 8.0, -o - 1.0, -o + 1.0, z + 36.0, z + 36.8, iron);
        }
        stop(p, q, KIND_STAND, a, o, 12.0, 12.0, z - 10.0, z + 36.0);
    }
}

// Two boats pulled up and turned keel up, their gunwales on a pair of logs.
fn turned(p: &mut Patch, q: &Quay) {
    // (a boat is two thousand vertices and a speck from afar)
    if p.far {
        return;
    }
    let fr = frame(p, q);
    let post = p.pal.hex(POST);
    for (paint, a, o, swing) in [(1u8, -720.0, -300.0, 0.12), (2u8, -730.0, -450.0, -0.2)] {
        let z = match here(p, q, a, o) {
            Some(z) => z,
            None => continue,
        };
        let heading = fang::math::atan2(q.at.uy as f32, q.at.ux as f32) as f64 + swing;
        let (x, y) = q.at.at(a, o);
        boat(p.b, paint, crate::shapes::pt(x - p.ox(), z + 19.0, y - p.oy()), heading, true, true);
        p.b.mat = MAT_WOOD;
        for u in [a - 36.0, a + 36.0] {
            link(p.b, fr.at(u, -o - 30.0, z + 1.0), fr.at(u, -o + 30.0, z + 1.0), 5.0, 5.0, post);
        }
        stop(p, q, KIND_FENCE, a, o, 62.0, 22.0, z - 10.0, z + 26.0);
    }
}

// The slip before the first shed: logs laid across, down into the water, and two long ones under them.
fn slip(p: &mut Patch, q: &Quay) {
    let fr = frame(p, q);
    let log = p.pal.hex(0x5d4a36);
    for k in 0..12 {
        let a = -640.0 + 34.0 * (k as f64);
        let z = match here(p, q, a, 520.0) {
            Some(z) => z,
            None => continue,
        };
        p.b.mat = MAT_WOOD;
        let skew = ((mix(k, 9) % 9) as f64) - 4.0;
        link(p.b, fr.at(a + skew, -450.0, z + 3.0), fr.at(a - skew, -590.0, z + 3.0), 6.0, 6.0, log.scaled(0.85 + (mix(k, 3) % 4) as f32 * 0.08));
    }
}

fn fire(p: &mut Patch, q: &Quay) {
    let fr = frame(p, q);
    let (a, o) = (-930.0, -290.0);
    if let Some(z) = here(p, q, a, o) {
        let (x, y) = q.at.at(a, o);
        let (lx, ly) = (x - p.ox(), y - p.oy());
        p.b.mat = MAT_PLAIN;
        prism(p.b, lx, ly, z - 2.0, 27.0, 3.0, 10, true, p.pal.hex(0x2a2826));
        if !p.far {
            p.b.mat = MAT_ROCK;
            for k in 0..9 {
                let t = (k as f64) * 0.698;
                boulder(p.b, lx + worldgen::water::cos64(t) * 30.0, ly + worldgen::water::sin64(t) * 30.0, z + 3.0, 9.0, 7.0, 9.0, 40 + k, p.pal.hex(0x8b877e));
            }
            p.b.mat = MAT_WOOD;
            let char_wood = p.pal.hex(0x2e241c);
            link(p.b, fr.at(a - 22.0, -o - 6.0, z + 3.0), fr.at(a + 18.0, -o + 8.0, z + 9.0), 4.0, 3.0, char_wood);
            link(p.b, fr.at(a + 4.0, -o - 22.0, z + 3.0), fr.at(a - 8.0, -o + 18.0, z + 10.0), 4.0, 3.0, char_wood);
            // the pot that was left on its three sticks
            for t in 0..3 {
                let s = (t as f64) * 2.094;
                link(p.b, fr.at(a + worldgen::water::cos64(s) * 34.0, -o + worldgen::water::sin64(s) * 34.0, z), fr.at(a, -o, z + 66.0), 2.0, 2.0, p.pal.hex(POST));
            }
            link(p.b, fr.at(a, -o, z + 66.0), fr.at(a, -o, z + 32.0), 0.8, 0.8, p.pal.hex(0x3b3936));
            round(p, q, a, o, z + 20.0, 11.0, 13.0, p.pal.hex(0x34383a));
            stop(p, q, KIND_FENCE, a, o, 30.0, 30.0, z - 10.0, z + 12.0);
        }
    }
    // the benches round it: squared logs on stumps
    for (ba, bo, ha, ho) in [(a - 74.0, o, 10.0, 46.0), (a, o - 74.0, 46.0, 10.0), (a, o + 74.0, 46.0, 10.0)] {
        let z = match here(p, q, ba, bo) {
            Some(z) => z,
            None => continue,
        };
        if p.far {
            continue;
        }
        p.b.mat = MAT_WOOD;
        for s in [-0.7, 0.7] {
            let (su, so) = if ha > ho { (ba + ha * s, bo) } else { (ba, bo + ho * s) };
            round(p, q, su, so, z, 7.0, 12.0, p.pal.hex(POST));
        }
        fr.cuboid(p.b, ba - ha, ba + ha, -bo - ho, -bo + ho, z + 13.0, z + 21.0, p.pal.hex(PALE));
        stop(p, q, KIND_FENCE, ba, bo, ha, ho, z - 10.0, z + 21.0);
    }
}

// Split wood stacked against the weather beside the smokehouse, under a board.
fn firewood(p: &mut Patch, q: &Quay) {
    let fr = frame(p, q);
    let (a, o) = (-1510.0, -850.0);
    let z = match here(p, q, a, o) {
        Some(z) => z,
        None => return,
    };
    let (bark, cut) = (p.pal.hex(0x5d4a36), p.pal.hex(0xc09a66));
    p.b.mat = MAT_WOOD;
    if p.detail {
        for row in 0..4 {
            for k in 0..11 {
                let roll = mix(row, k);
                let f = -o - 60.0 + 11.6 * (k as f64) + (row % 2) as f64 * 5.0;
                let y = z + 5.5 + 10.0 * (row as f64);
                link(p.b, fr.at(a - 14.0 - (roll % 4) as f64, f, y), fr.at(a + 14.0 + ((roll >> 3) % 4) as f64, f, y), 5.6, 5.6, if roll % 3 == 0 { cut } else { bark });
            }
        }
    } else {
        fr.cuboid(p.b, a - 15.0, a + 15.0, -o - 64.0, -o + 64.0, z - 2.0, z + 40.0, bark);
    }
    fr.cuboid(p.b, a - 22.0, a + 22.0, -o - 72.0, -o + 72.0, z + 42.0, z + 46.0, p.pal.hex(PALE));
    stop(p, q, KIND_FENCE, a, o, 20.0, 68.0, z - 10.0, z + 46.0);
}

// The post at the jetty's end, and the cage where its lamp hung.
fn lamp(p: &mut Patch, q: &Quay) {
    let fr = frame(p, q);
    let (a, o) = (1825.0, 0.0);
    if here(p, q, a, o).is_none() {
        return;
    }
    let z = q.at.z + LIFT;
    let (post, iron) = (p.pal.hex(POST), p.pal.hex(0x35383a));
    p.b.mat = MAT_WOOD;
    link(p.b, fr.at(a, -o, z), fr.at(a, -o, z + 156.0), 6.0, 4.5, post);
    stop(p, q, KIND_STAND, a, o, 6.0, 6.0, z - 20.0, z + 156.0);
    if p.far {
        return;
    }
    p.b.mat = MAT_PLAIN;
    link(p.b, fr.at(a, -o, z + 152.0), fr.at(a - 34.0, -o, z + 152.0), 2.0, 2.0, iron);
    link(p.b, fr.at(a, -o, z + 126.0), fr.at(a - 24.0, -o, z + 151.0), 1.4, 1.4, iron);
    for (du, df) in [(-7.0, -7.0), (7.0, -7.0), (7.0, 7.0), (-7.0, 7.0)] {
        link(p.b, fr.at(a - 34.0 + du, -o + df, z + 128.0), fr.at(a - 34.0 + du * 0.6, -o + df * 0.6, z + 147.0), 0.9, 0.9, iron);
    }
    p.b.mat = MAT_CONCRETE;
    fr.cuboid(p.b, a - 43.0, a - 25.0, -o - 9.0, -o + 9.0, z + 147.0, z + 150.0, iron);
    fr.cuboid(p.b, a - 41.0, a - 27.0, -o - 7.0, -o + 7.0, z + 126.0, z + 128.0, iron);
}

pub fn add(p: &mut Patch, q: &Quay) {
    if !p.near(q.at.x, q.at.y, 3000.0) {
        return;
    }
    track(p, q);
    nets(p, q);
    racks(p, q);
    pots(p, q);
    barrels(p, q);
    turned(p, q);
    slip(p, q);
    fire(p, q);
    firewood(p, q);
    lamp(p, q);
    p.b.mat = MAT_PLAIN;
}
