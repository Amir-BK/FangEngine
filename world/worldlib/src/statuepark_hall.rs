// statuepark_hall - the round hall of the park (statuepark.rs) with the names on its wall, the hand of white stone that holds the torch whose
// flame still burns, what was left in its shelter, and the mound behind it: the paved round about the statue and the walls on its flank.

use fang::batch::MAT_PLAIN;
use crate::mats::{MAT_CLOTH, MAT_CONCRETE, MAT_LAMP, MAT_LIT, MAT_ROCK};
use fang::color::Color;
use fang::math::{cos, sin};
use worldgen::places::Park;

use crate::landmarks::Patch;
use crate::obstacle::{Obstacle, KIND_STAND};
use crate::shapes::{jit, link, tri_pts};
use crate::statuepark::{block, close, face, holds, lay, profile, round_stop, stop, v, wall, HALL_A, PAVE};

const PARTS: i32 = 24; // of the round wall
const INNER: f64 = 274.0;
const OUTER: f64 = 310.0;
const HIGH: f64 = 300.0; // the wall, under the roof
const EYE: f64 = 135.0; // the radius of the hole in the roof
const DOOR: f64 = 200.0; // how high the two doorways are
const PLINTH: f64 = 46.0;

// Where the flame burns, in the world: for who lights it (worldvk's daylight.rs).
pub fn flame(park: &Park) -> (f64, f64, f64) {
    let (x, y) = park.at.at(HALL_A, 0.0);
    (x, y, park.terraces[0].z + 192.0)
}

// A point of the hall's plan: at radius r, `turn` parts of the wall from the side towards the gate.
fn round(r: f64, turn: f64) -> (f64, f64) {
    let t = (turn * 6.283185307179586 / (PARTS as f64)) as f32;
    (HALL_A + r * (cos(t) as f64), r * (sin(t) as f64))
}

fn at(c: (f64, f64), z: f64) -> [f64; 3] {
    [c.0, c.1, z]
}

// Is this part of the wall a doorway? One towards the gate, one towards the statue.
fn door(k: i32) -> bool {
    k == 0 || k == PARTS - 1 || k == PARTS / 2 || k == PARTS / 2 - 1
}

// A band of the round between two radii at one height, seen from above or from below.
fn annulus(p: &mut Patch, park: &Park, k: i32, r0: f64, r1: f64, z: f64, from: f64, col: Color) {
    let (u, w) = (k as f64, (k + 1) as f64);
    let m = round((r0 + r1) * 0.5, u + 0.5);
    face(p, park, [at(round(r0, u), z), at(round(r0, w), z), at(round(r1, w), z), at(round(r1, u), z)], [m.0, m.1, z - from], col);
}

// An upright face of one part at radius r, seen from outside (out 1) or from the middle (-1).
fn drum(p: &mut Patch, park: &Park, r: f64, u: f64, w: f64, z0: f64, z1: f64, out: f64, col: Color) {
    let m = round(r - out * 30.0, (u + w) * 0.5);
    face(p, park, [at(round(r, u), z0), at(round(r, w), z0), at(round(r, w), z1), at(round(r, u), z1)], [m.0, m.1, z0], col);
}

// What stops at one part of the wall (or of the roof over it).
fn part_stop(p: &mut Patch, park: &Park, k: i32, r0: f64, r1: f64, z0: f64, top: f64, over: bool) {
    let (u, w) = (round((r0 + r1) * 0.5, k as f64), round((r0 + r1) * 0.5, (k + 1) as f64));
    let (am, om) = ((u.0 + w.0) * 0.5, (u.1 + w.1) * 0.5);
    if !holds(p, park, am, om) {
        return;
    }
    let (da, dobj) = (w.0 - u.0, w.1 - u.1);
    let long = (da * da + dobj * dobj).sqrt();
    let (x, y) = park.at.at(am, om);
    let (ux, uy) = (park.at.ux, park.at.uy);
    let mut f = Obstacle::new(KIND_STAND);
    f.x = x;
    f.y = y;
    f.ux = (ux * da - uy * dobj) / long;
    f.uy = (uy * da + ux * dobj) / long;
    f.hu = long * 0.5;
    f.hv = (r1 - r0) * 0.5;
    f.z0 = z0;
    f.top = top;
    f.rooftop = over;
    p.obs.push(f);
}

fn shell(p: &mut Patch, park: &Park, z: f64) {
    let pal = p.pal;
    let stone = pal.hex(0xc6bfae);
    let inner = pal.hex(0x6f685c);
    let base = pal.hex(0x8e675a);
    let roof = pal.hex(0x857e72);
    let under = pal.hex(0x4c473f);
    let name = pal.hex(0xc2a874);
    for k in 0..PARTS {
        let (u, w) = (k as f64, (k + 1) as f64);
        let m = round((INNER + OUTER) * 0.5, u + 0.5);
        if !holds(p, park, m.0, m.1) {
            continue;
        }
        let from = if door(k) { z + DOOR } else { z - 6.0 };
        p.b.mat = MAT_CONCRETE;
        drum(p, park, OUTER, u, w, from, z + HIGH, 1.0, stone.scaled(1.0 + 0.04 * jit(61, k as u32) as f32));
        drum(p, park, INNER, u, w, from, z + HIGH, -1.0, inner);
        if door(k) {
            annulus(p, park, k, INNER, OUTER, from, -30.0, under);
            part_stop(p, park, k, INNER, OUTER, from, z + HIGH, true);
        } else {
            part_stop(p, park, k, INNER, OUTER, z - 10.0, z + HIGH, false);
        }
        // the roof, open in the middle
        annulus(p, park, k, EYE, OUTER + 16.0, z + HIGH + 18.0, 30.0, roof);
        annulus(p, park, k, EYE, OUTER + 16.0, z + HIGH, -30.0, under);
        drum(p, park, OUTER + 16.0, u, w, z + HIGH, z + HIGH + 18.0, 1.0, base);
        drum(p, park, EYE, u, w, z + HIGH, z + HIGH + 18.0, -1.0, stone);
        part_stop(p, park, k, EYE, OUTER + 16.0, z + HIGH, z + HIGH + 18.0, true);
        // a crown of short piers over the roof's edge
        if p.detail || k % 2 == 0 {
            drum(p, park, OUTER + 6.0, u + 0.2, u + 0.8, z + HIGH + 18.0, z + HIGH + 46.0, 1.0, stone);
            drum(p, park, OUTER - 14.0, u + 0.2, u + 0.8, z + HIGH + 18.0, z + HIGH + 46.0, -1.0, stone.scaled(0.8));
            let (a, b, c, d) = (round(OUTER + 6.0, u + 0.2), round(OUTER + 6.0, u + 0.8), round(OUTER - 14.0, u + 0.8), round(OUTER - 14.0, u + 0.2));
            let mm = round(OUTER - 4.0, u + 0.5);
            face(p, park, [at(a, z + HIGH + 46.0), at(b, z + HIGH + 46.0), at(c, z + HIGH + 46.0), at(d, z + HIGH + 46.0)], [mm.0, mm.1, z], stone);
            for (e, g) in [(a, d), (b, c)] {
                face(p, park, [at(e, z + HIGH + 18.0), at(g, z + HIGH + 18.0), at(g, z + HIGH + 46.0), at(e, z + HIGH + 46.0)], [mm.0, mm.1, z + HIGH + 30.0], stone.scaled(0.9));
            }
        }
        if door(k) {
            // the end of the wall beside the doorway, seen from in it
            let turn = if k == 0 || k == PARTS / 2 { w } else { u };
            let wall_side = round(INNER + 18.0, if k == 0 || k == PARTS / 2 { turn + 0.5 } else { turn - 0.5 });
            face(p, park, [at(round(INNER, turn), z - 6.0), at(round(OUTER, turn), z - 6.0), at(round(OUTER, turn), z + DOOR), at(round(INNER, turn), z + DOOR)], [wall_side.0, wall_side.1, z], stone.scaled(0.86));
            continue;
        }
        drum(p, park, OUTER + 6.0, u, w, z - 6.0, z + 36.0, 1.0, base);
        annulus(p, park, k, OUTER, OUTER + 6.0, z + 36.0, 30.0, base);
        drum(p, park, OUTER + 2.0, u, w, z + 236.0, z + 262.0, 1.0, base.scaled(1.15));
        if !p.detail {
            continue;
        }
        // a pier between two parts, and the names: rows of short raised strokes
        drum(p, park, OUTER + 10.0, u - 0.14, u + 0.14, z + 36.0, z + 235.0, 1.0, stone.scaled(1.06));
        for e in [u - 0.14, u + 0.14] {
            face(p, park, [at(round(OUTER, e), z + 36.0), at(round(OUTER + 10.0, e), z + 36.0), at(round(OUTER + 10.0, e), z + 235.0), at(round(OUTER, e), z + 235.0)], [round(OUTER + 4.0, u).0, round(OUTER + 4.0, u).1, z + 100.0], stone.scaled(0.9));
        }
        for row in 0..8 {
            let h = z + 52.0 + 19.0 * (row as f64);
            let mut t = u + 0.07;
            for word in 0..2 {
                let long = 0.36 + 0.07 * jit(63, (k * 40 + row * 4 + word) as u32);
                // on the flat of the wall, just before it
                let (from, to) = (round(INNER, u), round(INNER, w));
                let on = |s: f64| {
                    let c = (from.0 + (to.0 - from.0) * (s - u), from.1 + (to.1 - from.1) * (s - u));
                    (c.0 + (HALL_A - c.0) * 1.5 / INNER, c.1 - c.1 * 1.5 / INNER)
                };
                let (l, r) = (on(t), on(t + long));
                face(p, park, [at(l, h), at(r, h), at(r, h + 4.0), at(l, h + 4.0)], [m.0, m.1, h], name);
                t += long + 0.09;
            }
        }
    }
    // the floor, dark
    if close(p, park, HALL_A, 0.0, INNER) {
        p.b.mat = MAT_CONCRETE;
        for k in 0..PARTS {
            let tone = pal.hex(0x5e564c).scaled(if k % 2 == 0 { 1.0 } else { 0.88 });
            lay(p, park, &[(HALL_A, 0.0), round(INNER, k as f64), round(INNER, (k + 1) as f64)], [0.0, 1.0], [PAVE + 0.8, PAVE + 0.8], tone);
        }
    }
}

// The hand of white stone on its plinth, the torch in it, and the flame.
fn hand(p: &mut Patch, park: &Park, z: f64) {
    if !holds(p, park, HALL_A, 0.0) {
        return;
    }
    let pal = p.pal;
    let white = pal.hex(0xe4dfd0);
    let grey = pal.hex(0xb9b3a4);
    let iron = pal.hex(0x8a8270);
    p.b.mat = MAT_ROCK;
    for k in 0..8 {
        let c = |i: i32, r: f64| {
            let t = (i as f32) * 0.7853982;
            (HALL_A + r * (cos(t) as f64), r * (sin(t) as f64))
        };
        let (u, w) = (c(k, PLINTH), c(k + 1, PLINTH));
        face(p, park, [at(u, z - 4.0), at(w, z - 4.0), at(w, z + PLINTH), at(u, z + PLINTH)], [HALL_A, 0.0, z], pal.hex(0x71625a));
        face(p, park, [at(u, z + PLINTH), at(w, z + PLINTH), [HALL_A, 0.0, z + PLINTH], [HALL_A, 0.0, z + PLINTH]], [HALL_A, 0.0, z], pal.hex(0x8a7a70));
    }
    round_stop(p, park, HALL_A, 0.0, PLINTH + 2.0, z - 6.0, z + 180.0);
    p.b.mat = MAT_CONCRETE;
    let to = |p: &Patch, a: f64, o: f64, h: f64| v(p, park, HALL_A + a, o, z + h);
    let limb = |p: &mut Patch, u: [f64; 3], w: [f64; 3], r: f32, tip: f32, col: Color| {
        let (u, w) = (to(p, u[0], u[1], u[2]), to(p, w[0], w[1], w[2]));
        link(p.b, u, w, r, tip, col);
    };
    // the arm out of the plinth, the heel of the hand behind the torch
    limb(p, [0.0, 0.0, PLINTH], [-8.0, 0.0, 100.0], 25.0, 17.0, white);
    limb(p, [-8.0, 0.0, 98.0], [-13.0, 0.0, 130.0], 18.0, 21.0, white);
    // four fingers round the handle, and the thumb over them
    for f in 0..4 {
        let h = 108.0 + 9.5 * (f as f64);
        limb(p, [-12.0, 15.0, h - 3.0], [8.0, 14.0, h], 5.4, 5.0, white);
        limb(p, [8.0, 14.0, h], [14.0, -2.0, h + 1.0], 5.0, 4.6, white);
        limb(p, [14.0, -2.0, h + 1.0], [6.0, -14.0, h + 1.0], 4.6, 3.8, grey);
    }
    limb(p, [-14.0, -12.0, 116.0], [-2.0, -16.0, 142.0], 8.0, 5.0, white);
    limb(p, [-2.0, -16.0, 142.0], [9.0, -5.0, 150.0], 5.0, 3.8, white);
    // the torch: handle, collar and bowl
    limb(p, [0.0, 0.0, 88.0], [0.0, 0.0, 166.0], 7.0, 10.0, iron);
    limb(p, [0.0, 0.0, 158.0], [0.0, 0.0, 164.0], 15.0, 15.0, grey);
    limb(p, [0.0, 0.0, 164.0], [0.0, 0.0, 182.0], 13.0, 25.0, white);
    // the flame's heart (the tongues that move are the drawing's)
    p.b.mat = MAT_LAMP | MAT_LIT;
    let fire = [pal.hex(0xff8a1e), pal.hex(0xffc23c), pal.hex(0xff6414)];
    limb(p, [0.0, 0.0, 182.0], [0.0, 1.0, 216.0], 15.0, 0.5, fire[0]);
    limb(p, [6.0, -5.0, 182.0], [9.0, -7.0, 204.0], 8.0, 0.5, fire[2]);
    limb(p, [-6.0, 5.0, 182.0], [-8.0, 9.0, 200.0], 8.0, 0.5, fire[2]);
    limb(p, [0.0, 0.0, 184.0], [1.0, 0.0, 226.0], 7.0, 0.3, fire[1]);
}

// A wreath: a ring of dry leaves with a faded ribbon, its foot at (a, o, z), leaning back towards (la, lo).
fn wreath(p: &mut Patch, park: &Park, a: f64, o: f64, z: f64, la: f64, lo: f64) {
    if !holds(p, park, a, o) {
        return;
    }
    let pal = p.pal;
    let leaves = [pal.hex(0x4c5a34), pal.hex(0x6b6438)];
    p.b.mat = MAT_PLAIN;
    let at = |i: i32, r: f64| {
        let t = (i as f32) * 0.5235988;
        let (side, up) = (r * (cos(t) as f64), 27.0 + r * (sin(t) as f64));
        [a - lo * side + la * up * 0.35, o + la * side + lo * up * 0.35, z + up * 0.94]
    };
    for i in 0..12 {
        face(p, park, [at(i, 26.0), at(i + 1, 26.0), at(i + 1, 17.0), at(i, 17.0)], [a + la * 60.0, o + lo * 60.0, z + 27.0], leaves[(i % 2) as usize]);
    }
    for s in [-1.0, 1.0] {
        let q = |side: f64, up: f64, out: f64| [a - lo * side + la * (up * 0.35 - out), o + la * side + lo * (up * 0.35 - out), z + up * 0.94];
        face(p, park, [q(s * 3.0, 9.0, 2.0), q(s * 9.0, 9.0, 2.0), q(s * 17.0, -1.0, 2.0), q(s * 9.0, -1.0, 2.0)], [a + la * 60.0, o + lo * 60.0, z], pal.hex(0x8d3a30));
    }
}

// What was left: a tent somebody pitched out of the wind, wreaths, leaves that the wind swept into the corners.
fn left_behind(p: &mut Patch, park: &Park, z: f64) {
    let pal = p.pal;
    let (a, o) = (HALL_A + 15.0, 188.0);
    if holds(p, park, a, o) {
        let cloth = pal.hex(0x6d7350);
        p.b.mat = MAT_CLOTH;
        let g = z + PAVE + 1.0;
        let (lo, hi, ridge) = (o - 46.0, o + 46.0, g + 58.0);
        let inside = [a, o, g + 20.0];
        for side in [lo, hi] {
            face(p, park, [[a - 58.0, side, g], [a + 58.0, side, g], [a + 52.0, o, ridge], [a - 52.0, o, ridge]], inside, cloth);
        }
        face(p, park, [[a - 58.0, lo, g], [a - 58.0, hi, g], [a - 52.0, o, ridge], [a - 52.0, o, ridge]], inside, cloth.scaled(0.8));
        // the front, its flap thrown back
        face(p, park, [[a + 58.0, lo, g], [a + 58.0, hi, g], [a + 52.0, o, ridge], [a + 52.0, o, ridge]], inside, pal.hex(0x2c2d24));
        face(p, park, [[a + 60.0, lo, g], [a + 78.0, lo - 16.0, g + 2.0], [a + 54.0, o - 1.0, ridge], [a + 54.0, o - 1.0, ridge]], inside, cloth.scaled(1.1));
        stop(p, park, KIND_STAND, a - 58.0, a + 58.0, lo, hi, g - 5.0, g + 50.0);
        if p.detail {
            // a bedroll, a pot and the ashes of a small fire
            block(p, park, a + 66.0, a + 92.0, o - 4.0, o + 38.0, g, g + 12.0, pal.hex(0x7c5a4a));
            block(p, park, a + 74.0, a + 90.0, o - 36.0, o - 20.0, g, g + 11.0, pal.hex(0x40423f));
        }
    }
    wreath(p, park, HALL_A + PLINTH + 26.0, 14.0, z + PAVE + 1.0, -1.0, 0.0);
    wreath(p, park, HALL_A - 16.0, -(PLINTH + 26.0), z + PAVE + 1.0, 0.0, 1.0);
    // two more against the wall, outside, by the door to the gate
    for s in [-1.0, 1.0] {
        wreath(p, park, HALL_A + OUTER + 24.0, s * 128.0, z + PAVE, -1.0, 0.0);
    }
    if !p.detail {
        return;
    }
    p.b.mat = MAT_PLAIN;
    let brown = [pal.hex(0x8a6a2c), pal.hex(0x6e4a22), pal.hex(0x9a8434)];
    for i in 0..90u32 {
        // along the wall inside, where no door draughts
        let turn = 2.0 + 4.0 * ((i % 4) as f64) + 2.0 * jit(71, i) + if i % 4 >= 2 { 4.0 } else { 0.0 };
        let r = INNER - 4.0 - 26.0 * jit(72, i).abs();
        let c = round(r, turn);
        if holds(p, park, c.0, c.1) {
            let h = z + PAVE + 1.4 + 0.6 * ((i % 3) as f64); // (a height for each colour)
            let q = [v(p, park, c.0 + 6.0 * jit(73, i), c.1 + 4.0, h), v(p, park, c.0 - 4.0, c.1 + 6.0 * jit(74, i), h), v(p, park, c.0 - 2.0, c.1 - 6.0, h)];
            let under = v(p, park, c.0, c.1, z - 50.0);
            tri_pts(p.b, q[0], q[1], q[2], under, brown[(i % 3) as usize]);
        }
    }
}

// The statue's square on the mound: a paved round about its steps, a parapet round that with three ways through, walls on the flank.
fn mound(p: &mut Patch, park: &Park) {
    let pal = p.pal;
    let z = park.at.z;
    let slab = [pal.hex(0x9e8b7f), pal.hex(0xb0a89a)];
    let stone = pal.hex(0x8e675a);
    let cope = pal.hex(0xbcb6a6);
    let n = 48;
    let c = |i: i32, r: f64| {
        let t = (i as f32) * 6.2831855 / 48.0;
        (r * (cos(t) as f64), r * (sin(t) as f64))
    };
    for i in 0..n {
        let m = c(i, 960.0);
        if !close(p, park, m.0, m.1, 260.0) {
            continue;
        }
        p.b.mat = MAT_CONCRETE;
        for (r0, r1, k) in [(815.0, 940.0, 0), (940.0, 1078.0, 1)] {
            lay(p, park, &[c(i, r0), c(i + 1, r0), c(i + 1, r1), c(i, r1)], [0.0, 1.0], [PAVE, PAVE], slab[((i + k) % 2) as usize]);
        }
        // the parapet: open to the stair, to the back and to both sides
        let way = i < 3 || i >= n - 3 || (i >= 11 && i < 13) || (i >= 35 && i < 37) || (i >= 23 && i < 25);
        if way {
            continue;
        }
        p.b.mat = MAT_ROCK;
        let (u, w) = (c(i, 1092.0), c(i + 1, 1092.0));
        wall(p, park, [u.0, u.1], [w.0, w.1], 12.0, z - 40.0, [z + 34.0, z + 34.0], stone, true);
        let a = c(i, 1092.0);
        block(p, park, a.0 - 17.0, a.0 + 17.0, a.1 - 17.0, a.1 + 17.0, z + 34.5, z + 54.0, cope);
    }
    // two walls on the flank at each side of the stair, stepping down the mound
    for (a, out) in [(1340.0, 800.0), (1600.0, 920.0)] {
        if !close(p, park, a, 0.0, out + 100.0) {
            continue;
        }
        let g = profile(park, a);
        p.b.mat = MAT_ROCK;
        for s in [-1.0f64, 1.0] {
            let n = 4;
            for i in 0..n {
                let (u, w) = (345.0 + (out - 345.0) * (i as f64) / (n as f64), 345.0 + (out - 345.0) * ((i + 1) as f64) / (n as f64));
                wall(p, park, [a, s * u], [a, s * w], 20.0, g - 230.0, [g + 36.0, g + 36.0], stone, true); // (down to the grass where the mound curves away)
                block(p, park, a - 24.0, a + 24.0, (s * u).min(s * w), (s * u).max(s * w), g + 36.5, g + 46.0, cope);
            }
        }
    }
}

pub fn add(p: &mut Patch, park: &Park) {
    let z = park.terraces[0].z;
    if close(p, park, HALL_A, 0.0, 600.0) {
        shell(p, park, z);
        hand(p, park, z);
        left_behind(p, park, z);
    }
    if close(p, park, 600.0, 0.0, 1800.0) {
        mound(p, park);
    }
}
