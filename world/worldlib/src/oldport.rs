// oldport - the things of a quay as they were in the seventies (docs/design/props.md): the lift truck, crates of planks in a frame, pallets,
// steel drums, coils of rope and cast bollards. Only shapes: where they stand and what stops one is port_cargo.rs' and landing.rs' business.

use fang::batch::{Batch, GRAIN_NONE, MAT_PLAIN};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};

use crate::gfx::Pal;
use crate::mats::{MAT_CLOTH, MAT_ENAMEL, MAT_GLASS, MAT_WOOD};
use crate::solids::{face, shell, Here, TAU};

// Paint that weathers from the ground up: its material and its grain (port.rs, `worn`).
pub type Worn = (u8, u8);

fn put(b: &mut Batch, w: Worn) {
    b.mat = w.0;
    b.grain = w.1;
}

fn plain(b: &mut Batch, mat: u8) {
    b.mat = mat;
    b.grain = GRAIN_NONE;
}

// A wheel standing on the ground, its axle along w, its better side towards `out` (1 or -1): a tyre and a dished rim with its hub.
fn wheel(b: &mut Batch, h: &Here, u: f64, w: f64, r: f64, thick: f64, out: f64, tyre: Color, rim: Color) {
    let s = Here { origin: h.at(u, w, r), u: h.u, w: h.up, up: h.w * (out as f32) };
    let t = thick * 0.5;
    plain(b, MAT_PLAIN);
    let mut rings = Vec::new();
    for (rr, at) in [(r * 0.90, -t), (r, -t * 0.55), (r, t * 0.55), (r * 0.92, t), (r * 0.66, t * 0.94), (r * 0.60, t * 0.30)] {
        rings.push(s.ring(0.0, 0.0, at, rr, rr, 14));
    }
    shell(b, &rings, true, true, tyre);
    plain(b, MAT_ENAMEL);
    s.lathe(b, 0.0, 0.0, &[(r * 0.60, t * 0.20), (r * 0.60, t * 0.62), (r * 0.52, t * 0.60)], 14, rim);
    s.lathe(b, 0.0, 0.0, &[(r * 0.32, t * 0.50), (r * 0.27, t * 0.96), (r * 0.12, t * 1.05)], 8, rim.scaled(0.8));
}

// The outline of a cast or pressed body across u: from low to high, half as wide as `hw`, its upper edges cut off by `c`.
fn across(h: &Here, u: f64, hw: f64, low: f64, high: f64, c: f64) -> Vec<Vec3> {
    vec![h.at(u, -hw, low), h.at(u, hw, low), h.at(u, hw, high - c), h.at(u, hw - c, high), h.at(u, c - hw, high), h.at(u, -hw, high - c)]
}

// A diesel lift truck of three tonnes, looking along u, its forks up with a pallet on them: 46 behind its middle, 36 before it to the forks,
// 27 to each side; the forks at 56, the guard over the driver at 89 and the mast at 112. `near`: with all that is only seen close by.
pub fn lift_truck(b: &mut Batch, pal: &Pal, h: &Here, paint: Color, worn: Worn, near: bool) {
    let iron = pal.hex(0x3b3a36);
    let black = pal.hex(0x292826);
    let steel = pal.hex(0x77756c);
    // the counterweight: a casting that rounds off behind, cut out over the wheels that steer
    put(b, worn);
    let rings = vec![across(h, -46.0, 16.0, 15.0, 33.0, 4.0), across(h, -44.6, 19.6, 11.5, 37.0, 4.6), across(h, -41.0, 21.6, 10.0, 39.6, 4.6), across(h, -38.6, 22.0, 18.6, 40.2, 4.4), across(h, -21.0, 22.0, 18.6, 41.0, 3.4)];
    shell(b, &rings, true, true, paint.scaled(0.92));
    // the bonnet under the seat, the frame with a step at each side, and the cowl before the driver
    let rings = vec![across(h, -21.0, 18.0, 16.0, 43.0, 2.4), across(h, -5.0, 18.0, 16.0, 43.0, 2.4), across(h, -3.4, 17.0, 16.0, 41.6, 2.4)];
    shell(b, &rings, true, true, paint);
    h.block(b, -19.0, 9.0, -15.0, 15.0, 9.0, 20.0, iron);
    let cowl = |z: f64, u0: f64, u1: f64, w: f64| vec![h.at(u0, -w, z), h.at(u1, -w, z), h.at(u1, w, z), h.at(u0, w, z)];
    shell(b, &vec![cowl(9.0, 9.0, 29.6, 18.0), cowl(27.0, 11.0, 29.6, 18.0), cowl(29.0, 15.0, 29.0, 17.0), cowl(43.0, 18.0, 25.0, 15.4), cowl(45.4, 19.4, 23.6, 14.0)], true, true, paint);
    for s in [-1.0, 1.0] {
        // the wing over the front wheel, in three straight pieces
        for (p, q) in [([4.0, 20.0], [9.4, 26.4]), ([9.4, 26.4], [28.6, 26.4]), ([28.6, 26.4], [31.0, 22.0])] {
            h.board(b, [p[0], s * 22.8, p[1]], [q[0], s * 22.8, q[1]], [0.0, 4.8, 0.0], 0.6, paint.scaled(0.96));
        }
    }
    plain(b, MAT_ENAMEL);
    h.block(b, -18.0, 5.0, -21.0, 21.0, 12.0, 13.4, black); // the steps
    h.block(b, -3.4, 13.0, -17.6, 17.6, 19.4, 20.6, black); // the floor
    h.block(b, -30.6, -27.4, -14.0, 14.0, 7.0, 10.0, black); // the axle that steers
    for s in [-1.0, 1.0] {
        wheel(b, h, 19.0, s * 22.6, 12.0, 8.4, s, black, steel);
        wheel(b, h, -29.6, s * 18.6, 8.6, 7.0, s, black, steel);
    }
    // the seat, its back leaning
    plain(b, MAT_CLOTH);
    let stuff = pal.hex(0x3a332c);
    let cushion = |z: f64, i: f64| vec![h.at(-19.0 + i, i - 8.6, z), h.at(-5.4 - i, i - 8.6, z), h.at(-5.4 - i, 8.6 - i, z), h.at(-19.0 + i, 8.6 - i, z)];
    shell(b, &vec![cushion(43.0, 0.4), cushion(46.4, 0.0), cushion(47.6, 1.4)], false, true, stuff);
    h.board(b, [-18.4, 0.0, 46.0], [-21.4, 0.0, 61.0], [0.0, 8.0, 0.0], 1.4, stuff.scaled(1.12));
    // the guard: a bent bar at each side and slats between them
    plain(b, MAT_ENAMEL);
    let bar = pal.hex(0x45443e);
    for s in [-1.0, 1.0] {
        h.bar(b, &[[-24.4, s * 18.4, 40.0], [-22.0, s * 18.4, 84.0], [-18.6, s * 18.4, 87.6], [9.0, s * 18.4, 87.6], [12.6, s * 18.4, 84.6], [24.6, s * 17.0, 27.0]], 1.35, 5, bar);
    }
    for i in 0..(if near { 7 } else { 3 }) {
        let u = if near { -17.0 + 4.2 * i as f64 } else { -17.0 + 12.6 * i as f64 };
        h.board(b, [u, -18.4, 88.0], [u, 18.4, 88.0], [1.1, 0.0, 0.0], 0.45, bar);
    }
    // the mast: two channels that stand, two rails run up in them, the ram between them
    for s in [-1.0, 1.0] {
        h.block(b, 31.0, 36.0, s * 14.2, s * 15.6, 3.0, 84.0, iron);
        h.block(b, 31.0, 32.0, s * 11.6, s * 14.2, 3.0, 84.0, iron.scaled(0.9));
        h.block(b, 35.0, 36.0, s * 11.6, s * 14.2, 3.0, 84.0, iron.scaled(1.08));
        h.block(b, 32.4, 34.8, s * 9.4, s * 11.8, 27.0, 112.0, steel.scaled(0.8));
        h.bar(b, &[[15.0, s * 18.6, 17.0], [31.4, s * 15.0, 33.0]], 1.4, 5, steel); // it tips the mast
    }
    h.block(b, 30.0, 31.2, -15.6, 15.6, 78.0, 84.0, iron);
    h.block(b, 30.0, 31.2, -15.6, 15.6, 6.0, 13.0, iron);
    h.block(b, 32.0, 34.5, -11.5, 11.5, 107.6, 112.4, steel.scaled(0.75));
    h.lathe(b, 33.0, 0.0, &[(2.7, 4.0), (2.7, 58.0), (1.4, 58.6), (1.4, 107.8)], 7, steel);
    // the carriage and the forks
    for z in [57.0, 68.0] {
        h.block(b, 36.2, 38.0, -17.0, 17.0, z, z + 3.8, iron);
    }
    for w in [-11.0, 11.0] {
        h.block(b, 38.0, 39.8, w - 1.8, w + 1.8, 56.0, 72.4, steel.scaled(0.7));
        let end = |u: f64, hw: f64, z0: f64, z1: f64| vec![h.at(u, w - hw, z0), h.at(u, w + hw, z0), h.at(u, w + hw, z1), h.at(u, w - hw, z1)];
        shell(b, &vec![end(38.2, 1.8, 56.0, 58.4), end(66.0, 1.8, 56.6, 58.2), end(82.0, 1.1, 57.3, 57.9)], true, true, steel.scaled(0.7));
    }
    if near {
        // the rack behind the load, and the chains it hangs by
        for w in [-15.4, -7.7, 0.0, 7.7, 15.4] {
            h.block(b, 36.6, 37.6, w - 0.6, w + 0.6, 71.6, 97.0, iron);
        }
        h.block(b, 36.4, 37.8, -16.4, 16.4, 96.4, 98.4, iron);
        for w in [-4.6, 4.6] {
            h.block(b, 34.6, 35.4, w - 0.8, w + 0.8, 70.0, 108.0, black);
        }
        // the wheel on its column, the levers, and what looks at the driver from the cowl
        let seat = Here { origin: h.at(9.0, 0.0, 52.0), u: h.w, w: (h.up * 0.80 + h.u * 0.60), up: (h.up * 0.60 - h.u * 0.80) };
        h.bar(b, &[[19.6, 0.0, 44.0], [9.4, 0.0, 51.8]], 0.9, 5, black);
        let mut rim = Vec::new();
        for i in 0..11 {
            let t = (i as f32) * TAU * 0.1;
            rim.push([5.6 * cos(t) as f64, 5.6 * sin(t) as f64, 0.0]);
        }
        seat.bar(b, &rim, 0.5, 4, black);
        for i in [1, 4, 8] {
            seat.bar(b, &[[0.0, 0.0, -0.4], rim[i]], 0.4, 4, steel);
        }
        for i in 0..3 {
            let w = 7.0 + 2.6 * i as f64;
            h.bar(b, &[[18.6, w, 43.0], [15.4 - 0.7 * i as f64, w, 52.6]], 0.35, 4, steel);
            h.lathe(b, 15.4 - 0.7 * i as f64, w, &[(0.5, 52.0), (1.0, 52.8), (0.6, 53.8)], 5, [pal.hex(0x6b2f28), black, black][i]);
        }
        // lamps on the front posts, and red glass behind
        for s in [-1.0, 1.0] {
            let l = Here { origin: h.at(21.6, s * 20.4, 41.0), u: h.w, w: h.up, up: h.u };
            plain(b, MAT_ENAMEL);
            l.lathe(b, 0.0, 0.0, &[(0.8, -2.6), (2.4, -1.2), (2.9, 1.2), (2.6, 1.4)], 8, black);
            plain(b, MAT_GLASS);
            l.lathe(b, 0.0, 0.0, &[(2.5, 1.4), (1.4, 2.0)], 8, pal.hex(0xa9a99c));
            h.block(b, -44.6, -43.4, s * 17.6 - 1.4, s * 17.6 + 1.4, 32.0, 35.0, pal.hex(0x6a2822));
        }
        // stripes across its back, the pipe with its flap, and the cap of the tank
        plain(b, MAT_PLAIN);
        for i in 0..4 {
            let w = -13.0 + 7.2 * i as f64;
            face(b, [h.at(-46.08, w, 16.4), h.at(-46.08, w + 3.2, 16.4), h.at(-46.08, w + 6.4, 22.6), h.at(-46.08, w + 3.2, 22.6)], h.at(-40.0, w, 19.0), black);
        }
        plain(b, MAT_ENAMEL);
        h.lathe(b, -36.0, -14.0, &[(1.5, 39.0), (1.5, 52.0), (1.7, 52.2), (1.7, 53.0)], 6, pal.hex(0x5c4336));
        h.lathe(b, -27.0, 15.0, &[(1.8, 40.4), (1.8, 42.4), (1.2, 42.8)], 7, black);
    }
    plain(b, MAT_PLAIN);
}

// A pallet of rough boards, its middle at u, w and its feet at h: 34 along u, 40 across; its deck is 6.6 up.
pub fn pallet(b: &mut Batch, h: &Here, col: Color, near: bool) {
    b.mat = MAT_WOOD;
    b.grain = h.grain();
    if !near {
        h.block(b, -17.0, 17.0, -20.0, 20.0, 0.0, 6.6, col);
        return;
    }
    for w in [-18.0, 0.0, 18.0] {
        h.block(b, -17.0, 17.0, w - 2.0, w + 2.0, 0.0, 1.1, col.scaled(0.86));
        for u in [-15.0, 0.0, 15.0] {
            h.block(b, u - 2.0, u + 2.0, w - 2.0, w + 2.0, 1.1, 5.4, col.scaled(0.78));
        }
    }
    b.grain = h.moved(0.0, 0.0, 0.0, 1.5707963).grain();
    for i in 0..7 {
        let u = -15.2 + 5.05 * i as f64;
        h.block(b, u - 1.9, u + 1.9, -20.0, 20.0, 5.4, 6.6, col.scaled(0.92 + 0.05 * ((i * 5 % 4) as f32)));
    }
    b.grain = GRAIN_NONE;
}

// A crate from (u0, w0) to (u1, w1), from h0 to h1: planks behind a frame of battens at its corners and edges, a slanting one on two of its
// sides. Its top is flat: one stands on some.
pub fn crate_of(b: &mut Batch, h: &Here, u0: f64, u1: f64, w0: f64, w1: f64, h0: f64, h1: f64, col: Color, worn: Worn, near: bool) {
    put(b, worn);
    if !near {
        h.stump(b, u0, u1, w0, w1, h0, h1, col);
        return;
    }
    let size = (u1 - u0).min(w1 - w0).min(h1 - h0);
    let (deep, wide) = (0.9 + size * 0.006, 2.0 + size * 0.045); // of a batten
    h.block(b, u0 + deep, u1 - deep, w0 + deep, w1 - deep, h0, h1, col);
    // the gaps between the planks
    let gap = col.scaled(0.38);
    let n = ((h1 - h0) / 8.5) as i32;
    for i in 1..n {
        let z = h0 + (h1 - h0) * i as f64 / n as f64;
        for s in [-1.0, 1.0] {
            let w = if s < 0.0 { w0 + deep - 0.06 } else { w1 - deep + 0.06 };
            h.plate(b, u0 + deep, u1 - deep, w, z - 0.28, z + 0.28, s, gap);
            let u = if s < 0.0 { u0 + deep - 0.06 } else { u1 - deep + 0.06 };
            face(b, [h.at(u, w0 + deep, z - 0.28), h.at(u, w1 - deep, z - 0.28), h.at(u, w1 - deep, z + 0.28), h.at(u, w0 + deep, z + 0.28)], h.at(u - s, w0, z), gap);
        }
    }
    let batten = col.scaled(1.12);
    b.mat = MAT_WOOD;
    b.grain = GRAIN_NONE;
    let top = h1 - 0.25;
    for (u, uu) in [(u0, u0 + wide), (u1 - wide, u1)] {
        for (w, ww) in [(w0, w0 + wide), (w1 - wide, w1)] {
            h.stump(b, u, uu, w, ww, h0, top, batten);
        }
    }
    for z in [h0 + 0.4, top - wide - 0.3] {
        for w in [w0 + 0.15, w1 - deep - 0.15] {
            h.block(b, u0 + wide, u1 - wide, w, w + deep, z, z + wide, batten.scaled(0.94));
        }
        for u in [u0 + 0.15, u1 - deep - 0.15] {
            h.block(b, u, u + deep, w0 + wide, w1 - wide, z, z + wide, batten.scaled(0.9));
        }
    }
    let (low, high) = (h0 + 0.4 + wide, top - wide - 0.3);
    for (w, turn) in [(w0 + 0.55, 1.0), (w1 - 0.55, -1.0)] {
        let m = (u0 + u1) * 0.5;
        let r = ((u1 - u0) * 0.5 - wide - 0.6) * turn;
        h.board(b, [m - r, w, low + 0.6], [m + r, w, high - 0.6], [wide * 0.36, 0.0, wide * -0.36 * turn], 0.45, batten.scaled(0.97));
    }
}

// A steel drum with its two hoops and the rim round its lid, 40 high.
pub fn drum(b: &mut Batch, h: &Here, col: Color, worn: Worn, near: bool) {
    put(b, worn);
    if !near {
        h.lathe(b, 0.0, 0.0, &[(15.4, 0.0), (15.4, 40.0)], 10, col);
        return;
    }
    h.lathe(b, 0.0, 0.0, &[(15.0, 0.0), (15.8, 0.8), (15.0, 1.8), (15.0, 12.4), (16.0, 13.4), (15.0, 14.4), (15.0, 25.6), (16.0, 26.6), (15.0, 27.6), (15.0, 38.4), (15.8, 39.2), (15.6, 40.0), (14.6, 40.0), (14.4, 38.6)], 14, col);
    plain(b, MAT_ENAMEL);
    h.lathe(b, 9.0, 3.0, &[(2.0, 38.6), (2.0, 39.8), (1.4, 40.0)], 6, col.scaled(0.6));
}

// A rope laid down in rings on each other, its end run out over the stones: about 22 wide and 9 high.
pub fn coil(b: &mut Batch, h: &Here, col: Color) {
    plain(b, MAT_CLOTH);
    // each layer lies a little beside the one under it
    let layers: [(f64, f64, f32); 4] = [(0.0, 0.6, 0.86), (0.9, -0.5, 1.0), (-0.7, -0.8, 0.92), (0.4, 0.9, 1.06)];
    for (i, (u, w, light)) in layers.iter().enumerate() {
        let z = 2.5 * i as f64;
        let (out, inside) = (21.6 - 1.1 * i as f64, 11.0 + 0.6 * i as f64);
        let mut rings = Vec::new();
        for (r, up) in [(out - 1.0, 0.0), (out, 1.3), (out - 1.0, 2.6), (out - 2.6, 1.9), (out - 4.2, 2.8), (out - 5.8, 1.9), (inside + 1.6, 2.7), (inside, 1.3), (inside + 0.8, 0.0)] {
            rings.push(h.ring(*u, *w, z + up, r, r, 16));
        }
        shell(b, &rings, false, false, col.scaled(*light));
    }
    h.bar(b, &[[12.0, 12.6, 10.6], [17.0, 13.0, 9.0], [22.0, 11.0, 3.6], [27.0, 6.0, 1.2], [31.0, -3.0, 1.1], [29.0, -11.0, 1.1], [34.0, -18.0, 1.1]], 1.25, 5, col.scaled(1.04));
    b.mat = MAT_PLAIN;
}

// A cast bollard, 15 high: a flange with its bolts, a waist worn bright by ropes and a head that keeps them on.
pub fn bollard(b: &mut Batch, pal: &Pal, h: &Here, col: Color) {
    plain(b, MAT_ENAMEL);
    h.lathe(b, 0.0, 0.0, &[(6.4, -0.4), (6.2, 1.0), (4.4, 1.6), (3.5, 4.0)], 10, col);
    h.lathe(b, 0.0, 0.0, &[(3.5, 4.0), (3.4, 8.6)], 10, pal.hex(0x7d776b));
    h.lathe(b, 0.0, 0.0, &[(3.4, 8.6), (6.0, 10.6), (6.4, 12.6), (5.0, 14.4), (2.4, 15.2)], 10, col);
    for i in 0..4 {
        let t = 0.7853982 + (i as f32) * 1.5707963;
        h.lathe(b, 5.1 * cos(t) as f64, 5.1 * sin(t) as f64, &[(0.7, 1.0), (0.6, 2.0)], 5, col.scaled(1.3));
    }
    b.mat = MAT_PLAIN;
}

// A mooring post of a quay for big ships, 26 high: a wide foot, a waist, and a head that leans to the land with a horn on each side.
pub fn mooring(b: &mut Batch, pal: &Pal, h: &Here, col: Color, near: bool) {
    plain(b, MAT_ENAMEL);
    let sides = if near { 12 } else { 6 };
    h.lathe(b, 0.0, 0.0, &[(12.0, 0.0), (11.6, 1.6), (8.4, 2.6), (6.4, 6.0), (6.0, 14.0), (9.6, 18.6), (11.0, 21.0), (9.8, 24.0), (5.0, 25.8)], sides, col);
    if near {
        h.lathe(b, 0.0, 0.0, &[(6.6, 8.0), (6.5, 12.6), (5.0, 12.8)], sides, pal.hex(0x6f695d));
        h.bar(b, &[[0.0, -14.4, 16.6], [0.0, 14.4, 16.6]], 2.1, 7, col);
        for i in 0..6 {
            let t = (i as f32) * TAU / 6.0;
            h.lathe(b, 10.0 * cos(t) as f64, 10.0 * sin(t) as f64, &[(1.1, 1.6), (1.0, 3.2)], 6, col.scaled(1.25));
        }
    }
    b.mat = MAT_PLAIN;
}

// ---- what those who left could not carry ----------------------------------------------------------------------------------

// A suitcase of pressed card standing on its long side, `thick` along u and `wide` along w: bound edges, two straps, a handle.
pub fn suitcase(b: &mut Batch, pal: &Pal, h: &Here, thick: f64, wide: f64, high: f64, col: Color) {
    plain(b, MAT_CLOTH);
    let (t, w) = (thick * 0.5, wide * 0.5);
    let leather = pal.hex(0x4a372a);
    let ring = |z: f64, i: f64| vec![h.at(i - t, 1.2 + i - w, z), h.at(t - i, 1.2 + i - w, z), h.at(t, 2.4 + i - w, z), h.at(t, w - 2.4 - i, z), h.at(t - i, w - 1.2 - i, z), h.at(i - t, w - 1.2 - i, z), h.at(-t, w - 2.4 - i, z), h.at(-t, 2.4 + i - w, z)];
    shell(b, &vec![ring(0.0, 0.6), ring(0.8, 0.0), ring(high - 0.8, 0.0), ring(high, 0.6)], true, true, col);
    // where it opens
    h.block(b, -0.25, 0.25, 0.9 - w, w - 0.9, 0.6, high + 0.12, leather);
    for s in [-1.0, 1.0] {
        let at = s * w * 0.52;
        h.block(b, -t - 0.25, t + 0.25, at - 0.8, at + 0.8, -0.1, high + 0.25, leather.scaled(1.15));
        // caps on its corners
        for z in [0.0, high - 2.4] {
            h.block(b, -t - 0.12, t + 0.12, s * (w - 0.8) - 1.4, s * (w - 0.8) + 1.4, z - 0.1, z + 2.5, leather);
        }
    }
    plain(b, MAT_ENAMEL);
    h.bar(b, &[[0.0, -3.4, high], [0.0, -2.8, high + 2.4], [0.0, 2.8, high + 2.4], [0.0, 3.4, high]], 0.55, 5, leather);
    for s in [-1.0, 1.0] {
        h.block(b, t - 0.1, t + 0.4, s * w * 0.52 - 0.9, s * w * 0.52 + 0.9, high * 0.62, high * 0.62 + 1.5, pal.hex(0x8d8468));
    }
    b.mat = MAT_PLAIN;
}

// A box for fish of pressed sheet, 54 along u, 38 across and 11 high, its rim turned out. `open`: it is the one on top, with ice melted and dirt left in it.
pub fn fish_box(b: &mut Batch, h: &Here, col: Color, worn: Worn, open: bool) {
    put(b, worn);
    let ring = |u: f64, w: f64, z: f64| vec![h.at(-u, -w, z), h.at(u, -w, z), h.at(u, w, z), h.at(-u, w, z)];
    shell(b, &vec![ring(24.6, 16.6, 0.0), ring(26.0, 18.0, 9.4), ring(27.0, 19.0, 9.6), ring(27.0, 19.0, 11.0), ring(25.6, 17.6, 11.0), ring(24.6, 16.6, if open { 3.4 } else { 10.0 })], true, true, col);
    if open {
        let g = ring(24.7, 16.7, 3.6);
        face(b, [g[0], g[1], g[2], g[3]], h.at(0.0, 0.0, 0.0), col.scaled(0.42));
    }
    // the holds at its ends
    let dark = col.scaled(0.36);
    for s in [-1.0, 1.0] {
        let u = |z: f64| s * (24.72 + 1.4 * z / 9.4);
        face(b, [h.at(u(5.6), -4.6, 5.6), h.at(u(5.6), 4.6, 5.6), h.at(u(8.0), 4.6, 8.0), h.at(u(8.0), -4.6, 8.0)], h.at(0.0, 0.0, 6.0), dark);
    }
    b.grain = GRAIN_NONE;
}

// A fish dried up where it fell, 14 long along u.
pub fn fish(b: &mut Batch, h: &Here, col: Color) {
    plain(b, MAT_PLAIN);
    let ring = |u: f64, w: f64, z: f64| vec![h.at(u, -w, 0.4), h.at(u, w * 0.2, 0.0), h.at(u, w, 0.5), h.at(u, w * 0.7, z), h.at(u, -w * 0.6, z)];
    shell(b, &vec![ring(-7.0, 0.3, 0.8), ring(-5.0, 1.5, 1.6), ring(-1.5, 2.2, 2.2), ring(3.0, 1.2, 1.4), ring(5.0, 0.4, 0.8)], true, true, col);
    crate::solids::sheet(b, [h.at(4.6, 0.0, 0.6), h.at(7.4, -2.0, 0.5), h.at(6.4, 0.0, 0.9), h.at(7.6, 1.9, 1.4)], col.scaled(0.8));
}

// A wheel with spokes, its axle along w of `h`, whose origin is its hub.
fn spoked(b: &mut Batch, h: &Here, r: f64, wood: Color, iron: Color) {
    let at = |t: f32, q: f64| [q * cos(t) as f64, 0.0, q * sin(t) as f64];
    let mut rim = Vec::new();
    for k in 0..13 {
        rim.push(at((k as f32) * TAU / 12.0, r - 1.0));
    }
    b.mat = MAT_WOOD;
    h.bar(b, &rim, 1.3, 4, wood);
    for k in 0..8 {
        let t = (k as f32) * TAU / 8.0;
        h.bar(b, &[at(t, 1.5), at(t, r - 1.4)], 0.7, 4, wood.scaled(0.92));
    }
    b.mat = MAT_ENAMEL;
    h.bar(b, &[[0.0, -2.6, 0.0], [0.0, 2.6, 0.0]], 2.2, 7, iron);
}

// A two-wheeled hand cart, its shafts along +u, sunk to the side where its wheel has come off (that lies beside it): 38 to each end, 27 to
// each side, its bed 24 up.
pub fn hand_cart(b: &mut Batch, pal: &Pal, h: &Here) {
    let (wood, iron) = (pal.hex(0x6d5f4c), pal.hex(0x4a413a));
    // (leaning over about u, and down on its shafts)
    let lean = Here { origin: h.at(0.0, 0.0, 17.0), u: h.u * 0.985 - h.up * 0.17, w: h.w * 0.965 - h.up * 0.26, up: h.up * 0.95 + h.u * 0.17 + h.w * 0.25 };
    b.mat = MAT_WOOD;
    b.grain = h.grain();
    for w in [-17.0, 17.0] {
        lean.board(b, [-38.0, w, 0.0], [66.0, w * 0.8, 1.0], [0.0, 1.5, 0.0], 1.4, wood.scaled(0.86));
    }
    for i in 0..8 {
        if i != 5 {
            let w = -20.0 + 5.72 * i as f64;
            lean.board(b, [-38.0, w, 2.4], [36.0, w, 2.4], [0.0, 2.6, 0.0], 0.8, wood.scaled(0.9 + 0.05 * ((i * 3 % 5) as f32)));
        }
    }
    for w in [-22.6, 22.6] {
        for z in [6.2, 11.6] {
            lean.board(b, [-38.0, w, z], [36.0, w, z], [0.0, 0.0, 2.2], 0.7, wood.scaled(if z > 8.0 { 1.06 } else { 0.96 }));
        }
        for u in [-34.0, 32.0] {
            lean.board(b, [u, w * 1.05, -1.0], [u, w * 1.05, 15.0], [1.5, 0.0, 0.0], 0.8, wood.scaled(0.84));
        }
    }
    for z in [6.2, 11.6] {
        lean.board(b, [-38.6, -22.0, z], [-38.6, 22.0, z], [0.0, 0.0, 2.2], 0.7, wood);
    }
    b.mat = MAT_ENAMEL;
    b.grain = GRAIN_NONE;
    lean.bar(b, &[[-4.0, -28.0, -2.4], [-4.0, 28.0, -2.4]], 1.1, 5, iron);
    let hub = Here { origin: lean.at(-4.0, -26.6, -2.4), u: h.u, w: lean.w, up: lean.up };
    spoked(b, &hub, 17.0, wood, iron);
    let flat = Here { origin: h.at(8.0, 47.0, 1.4), u: h.u, w: h.up, up: h.w };
    spoked(b, &flat, 17.0, wood, iron);
    b.mat = MAT_PLAIN;
}
