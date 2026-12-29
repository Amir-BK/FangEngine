// statuepark_hall - the round hall of the park (statuepark.rs) with the names on its wall, the hand of white stone that holds the torch whose
// flame went out when the gas did, what was left in its shelter, and the mound behind it: the paved round about the statue and the walls on its flank.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_CLOTH, MAT_CONCRETE, MAT_ENAMEL, MAT_ROCK, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use worldgen::places::Park;

use crate::landmarks::Patch;
use crate::obstacle::{Obstacle, KIND_STAND};
use crate::cyrillic::glyph_strokes;
use crate::shapes::{boulder, jit, quad_pts, tri_out, tri_pts};
use crate::statuepark::{block, close, face, holds, lay, profile, round_stop, stop, v, wall, HALL_A, PAVE};
use crate::statuepark_props::{bar, loft, sheet, tube, Here, TAU};

const PARTS: i32 = 24; // of the round wall
const INNER: f64 = 274.0;
const OUTER: f64 = 310.0;
const HIGH: f64 = 300.0; // the wall, under the roof
const EYE: f64 = 135.0; // the radius of the hole in the roof
const DOOR: f64 = 200.0; // how high the two doorways are
const PLINTH: f64 = 46.0;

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
    let inner = pal.hex(0xc4baa4);
    let base = pal.hex(0x8e675a);
    let roof = pal.hex(0x857e72);
    let under = pal.hex(0xb8ae9a);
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
        // a pier between two parts
        drum(p, park, OUTER + 10.0, u - 0.14, u + 0.14, z + 36.0, z + 235.0, 1.0, stone.scaled(1.06));
        for e in [u - 0.14, u + 0.14] {
            face(p, park, [at(round(OUTER, e), z + 36.0), at(round(OUTER + 10.0, e), z + 36.0), at(round(OUTER + 10.0, e), z + 235.0), at(round(OUTER, e), z + 235.0)], [round(OUTER + 4.0, u).0, round(OUTER + 4.0, u).1, z + 100.0], stone.scaled(0.9));
        }
        plaque(p, park, k, z);
    }
    // the floor, dark
    if close(p, park, HALL_A, 0.0, INNER) {
        p.b.mat = MAT_CONCRETE;
        for k in 0..PARTS {
            let tone = pal.hex(0xb3a793).scaled(if k % 2 == 0 { 1.0 } else { 0.88 });
            lay(p, park, &[(HALL_A, 0.0), round(INNER, k as f64), round(INNER, (k + 1) as f64)], [0.0, 1.0], [PAVE + 0.8, PAVE + 0.8], tone);
        }
    }
}

// The names are cut into plates of bronze gone dull, on the flat of the wall between two piers: surnames out of the makers' heads, of
// letters with few strokes (cyrillic.rs's numbers), and an initial.
const STEMS: [[u8; 3]; 12] = [[14, 3, 23], [21, 22, 15], [18, 8, 24], [16, 3, 14], [13, 11, 21], [14, 22, 6], [15, 3, 21], [24, 3, 18], [27, 11, 14], [26, 22, 23], [7, 11, 16], [19, 22, 21]];
const ENDS: [[u8; 2]; 5] = [[11, 16], [22, 16], [11, 13], [3, 13], [11, 26]];
const INITIALS: [u8; 9] = [3, 6, 11, 13, 16, 18, 21, 22, 24];
const ROWS: u32 = 3;

// One letter at (x, y) of the plate, its strokes that follow on from each other drawn as one bent ribbon.
fn letter(b: &mut Batch, here: &Here, id: u8, x: f64, y: f64, col: Color) {
    let strokes = glyph_strokes(id);
    let (sx, sy, half) = (3.9 / 6.0, 7.4 / 10.0, 0.48);
    let pt = |q: [u8; 4], end: usize| (x + sx * (q[end * 2] as f64), y + sy * (q[end * 2 + 1] as f64));
    let dir = |a: (f64, f64), c: (f64, f64)| {
        let l = ((c.0 - a.0) * (c.0 - a.0) + (c.1 - a.1) * (c.1 - a.1)).sqrt().max(0.001);
        ((c.0 - a.0) / l, (c.1 - a.1) / l)
    };
    let behind = here.at(x, -20.0, y);
    let mut i = 0;
    while i < strokes.len() {
        let mut path = vec![pt(strokes[i], 0), pt(strokes[i], 1)];
        i += 1;
        while i < strokes.len() {
            let n = path.len();
            let (from, to) = (pt(strokes[i], 0), pt(strokes[i], 1));
            let (d0, d1) = (dir(path[n - 2], path[n - 1]), dir(from, to));
            if from != path[n - 1] || d0.0 * d1.0 + d0.1 * d1.1 < -0.2 {
                break;
            }
            path.push(to);
            i += 1;
        }
        let n = path.len();
        let base = b.positions.len() as u32;
        for k in 0..n {
            let d0 = if k > 0 { dir(path[k - 1], path[k]) } else { dir(path[0], path[1]) };
            let d1 = if k + 1 < n { dir(path[k], path[k + 1]) } else { d0 };
            // (the corner of a joint: both sides' normals, as long as they need to be)
            let far = half / (1.0 + d0.0 * d1.0 + d0.1 * d1.1);
            let (nx, ny) = (-(d0.1 + d1.1) * far, (d0.0 + d1.0) * far);
            let cap = if k == 0 { -half * 0.7 } else if k + 1 == n { half * 0.7 } else { 0.0 };
            let (px, py) = (path[k].0 + d0.0 * cap, path[k].1 + d0.1 * cap);
            b.add_vertex(here.at(px + nx, 1.9, py + ny));
            b.add_vertex(here.at(px - nx, 1.9, py - ny));
        }
        for k in 0..n as u32 - 1 {
            let q = base + k * 2;
            tri_out(b, q, q + 1, q + 3, behind, col);
            tri_out(b, q, q + 3, q + 2, behind, col);
        }
    }
}

fn plaque(p: &mut Patch, park: &Park, k: i32, z: f64) {
    let (from, to) = (round(INNER, k as f64), round(INNER, (k + 1) as f64));
    let long = ((to.0 - from.0) * (to.0 - from.0) + (to.1 - from.1) * (to.1 - from.1)).sqrt();
    let u = [(to.0 - from.0) / long, (to.1 - from.1) / long];
    let mid = ((from.0 + to.0) * 0.5 - HALL_A, (from.1 + to.1) * 0.5);
    let far = (mid.0 * mid.0 + mid.1 * mid.1).sqrt();
    // u along the wall, w into the hall
    let here = Here::new(p, park, from.0, from.1, z, u, [-mid.0 / far, -mid.1 / far]);
    let pal = p.pal;
    let plate = pal.hex(0x51483a);
    let frame = pal.hex(0x6a5a3e);
    let cut = pal.hex(0xc0ae82);
    let b = &mut *p.b;
    b.mat = MAT_CONCRETE;
    let (x0, x1) = (long * 0.5 - 27.0, long * 0.5 + 27.0);
    let flat = |w: f64, d: f64, h0: f64, h1: f64| vec![here.at(x0 - d, w, h0 - d), here.at(x1 + d, w, h0 - d), here.at(x1 + d, w, h1 + d), here.at(x0 - d, w, h1 + d)];
    loft(b, &vec![flat(0.3, 0.0, 46.0, 192.0), flat(1.6, 0.0, 46.0, 192.0)], true, plate);
    // the raised frame round it: from the plate's edge up, out and back to the wall
    loft(b, &vec![flat(1.6, -0.2, 46.0, 192.0), flat(3.0, 0.6, 46.0, 192.0), flat(3.0, 2.6, 46.0, 192.0), flat(0.3, 3.6, 46.0, 192.0)], false, frame);
    // a star at the head
    let c = long * 0.5;
    let base = b.positions.len() as u32;
    for i in 0..10 {
        let t = (i as f32) * (TAU / 10.0) + TAU / 4.0;
        let r = if i % 2 == 0 { 9.0 } else { 3.8 };
        b.add_vertex(here.at(c + r * (cos(t) as f64), 1.8, 176.0 + r * (sin(t) as f64)));
    }
    let tip = b.add_vertex(here.at(c, 3.6, 176.0));
    let behind = here.at(c, -20.0, 176.0);
    for i in 0..10u32 {
        tri_out(b, tip, base + i, base + (i + 1) % 10, behind, frame.scaled(1.15));
    }
    for row in 0..ROWS {
        let n = (k as u32) * 41 + row * 7;
        let mut word: Vec<u8> = STEMS[((n * 5 + k as u32) % 12) as usize].to_vec();
        word.extend_from_slice(&ENDS[((n / 3 + row) % 5) as usize]);
        word.push(0);
        word.push(INITIALS[((n * 2 + 1) % 9) as usize]);
        word.push(45);
        let y = 140.0 - 32.0 * (row as f64);
        let mut x = x0 + 6.0;
        for id in word {
            if id == 45 {
                // (the stop: one small wedge)
                let behind = here.at(x, -20.0, y);
                let (l, r, t) = (here.at(x - 0.1, 1.9, y - 0.4), here.at(x + 1.3, 1.9, y - 0.4), here.at(x + 0.6, 1.9, y + 1.1));
                tri_pts(b, l, r, t, behind, cut);
                x += 2.6;
            } else if id == 0 {
                x += 2.8;
            } else {
                letter(b, &here, id, x, y, cut);
                x += 4.9;
            }
        }
    }
}

// The hand of white stone on its plinth, the torch in it, cold and black with soot, and the candles of those who kept a light there a while longer.
fn hand(p: &mut Patch, park: &Park, z: f64) {
    if !holds(p, park, HALL_A, 0.0) {
        return;
    }
    let pal = p.pal;
    let white = pal.hex(0xe4dfd0);
    let grey = pal.hex(0xb9b3a4);
    let iron = pal.hex(0x6f6a5a);
    let bronze = pal.hex(0x9a7a44);
    let granite = pal.hex(0x71625a);
    let here = Here::new(p, park, HALL_A, 0.0, z, [1.0, 0.0], [0.0, 1.0]);
    let detail = p.detail;
    round_stop(p, park, HALL_A, 0.0, PLINTH + 2.0, z - 6.0, z + 180.0);
    let b = &mut *p.b;
    b.mat = MAT_CONCRETE;
    if !detail {
        here.lathe(b, 0.0, 0.0, &[(48.0, -4.0), (46.0, 46.0)], 8, granite);
        b.mat = MAT_CONCRETE;
        here.lathe(b, 0.0, 0.0, &[(24.0, 45.0), (13.0, 92.0)], 6, white);
        here.lathe(b, -5.0, 0.0, &[(14.0, 92.0), (18.0, 112.0), (18.0, 140.0), (10.0, 146.0)], 6, white);
        here.lathe(b, 0.0, 0.0, &[(7.0, 140.0), (10.0, 162.0), (26.0, 188.0)], 6, iron);
        return;
    }
    // the plinth: sixteen sides in steps, a band and a star of bronze
    here.lathe(b, 0.0, 0.0, &[(50.0, -4.0), (50.0, 8.0), (46.0, 9.5), (46.0, 16.0), (40.0, 17.5), (40.0, 39.0), (43.0, 40.0), (44.0, 46.0)], 16, granite);
    here.lathe(b, 0.0, 0.0, &[(42.0, 45.5), (41.0, 47.5)], 16, pal.hex(0x8a7a70));
    b.mat = MAT_ENAMEL;
    here.lathe(b, 0.0, 0.0, &[(40.0, 19.0), (41.2, 19.8), (41.2, 22.2), (40.0, 23.0)], 16, bronze);
    for side in [-1.0, 1.0] {
        let base = b.positions.len() as u32;
        for i in 0..10 {
            let t = (i as f32) * (TAU / 10.0) + TAU / 4.0;
            let r = if i % 2 == 0 { 7.5 } else { 3.1 };
            b.add_vertex(here.at(side * 39.3, side * r * (cos(t) as f64), 29.5 + r * (sin(t) as f64)));
        }
        let tip = b.add_vertex(here.at(side * 42.0, 0.0, 29.5));
        let behind = here.at(0.0, 0.0, 29.5);
        for i in 0..10u32 {
            tri_out(b, tip, base + i, base + (i + 1) % 10, behind, bronze.scaled(1.1));
        }
    }
    b.mat = MAT_CONCRETE;
    // the sleeve's end, in folds that lie on the plinth, with a rolled edge
    let mut cuff = Vec::new();
    for (h, r, fold) in [(47.0, 29.0, 2.2), (53.0, 27.0, 1.8), (59.0, 23.5, 0.9), (61.0, 25.0, 0.9), (64.0, 22.0, 0.5)] {
        let mut ring = Vec::new();
        for i in 0..18 {
            let t = (i as f32) * (TAU / 18.0);
            // (folds that run down it, three deeper than the others)
            let far = r + [fold, 0.0, -fold * 0.4][i % 3] + if i % 6 == 0 { fold * 0.6 } else { 0.0 };
            ring.push(here.at(far * 0.92 * (cos(t) as f64), far * 1.06 * (sin(t) as f64), h));
        }
        cuff.push(ring);
    }
    loft(b, &cuff, true, grey);
    // the forearm, the wrist, the palm behind the handle and the ball of the thumb
    let mut arm = Vec::new();
    for (h, u, w, ru, rw) in [(62.0, 0.0, 0.0, 19.0, 22.0), (74.0, -2.0, 0.0, 15.5, 18.5), (86.0, -5.0, 0.0, 11.5, 14.0), (95.0, -8.0, 0.0, 10.0, 12.5), (104.0, -12.0, 0.5, 9.5, 16.5), (117.0, -13.5, 1.0, 7.5, 18.0), (131.0, -13.5, 2.0, 7.0, 18.5), (140.0, -12.0, 3.0, 6.0, 16.0), (145.0, -10.5, 3.0, 3.0, 10.0)] {
        arm.push(here.ring(u, w, h, ru, rw, 10, 0.5));
    }
    loft(b, &arm, true, white);
    let ball = [here.at(-10.0, -7.0, 96.0), here.at(-10.5, -12.0, 106.0), here.at(-9.0, -15.0, 117.0), here.at(-6.0, -15.0, 124.0)];
    tube(b, &ball, &[5.0, 8.5, 7.0, 4.0], 8, white);
    // a point round the handle: at `deg` from the front towards o
    let round_it = |deg: f32, r: f64, h: f64| {
        let t = deg * (TAU / 360.0);
        here.at(r * (cos(t) as f64), r * (sin(t) as f64), h)
    };
    // four fingers of three joints round the handle, the knuckles standing out
    for f in 0..4 {
        let h = 137.0 - 9.6 * (f as f64);
        let thick = [5.3, 5.6, 5.3, 4.6][f];
        let r = 8.0 + thick * 0.9;
        let turn = if f == 3 { -8.0 } else { 0.0 };
        let path = [round_it(152.0 + turn, r + 1.0, h - 1.0), round_it(112.0 + turn, r + 3.6, h), round_it(82.0 + turn, r + 0.5, h + 0.3), round_it(48.0 + turn, r + 2.0, h + 0.6), round_it(14.0 + turn, r - 0.4, h + 0.8), round_it(-20.0 + turn, r + 1.2, h + 0.8), round_it(-48.0 + turn, r - 0.6, h + 0.6), round_it(-74.0 + turn, r - 1.6, h + 0.4)];
        let radius = [thick, thick * 1.18, thick * 0.92, thick * 1.06, thick * 0.86, thick * 0.94, thick * 0.82, thick * 0.4];
        tube(b, &path, &radius, 7, white);
        // the nail
        let n = |deg: f32, out: f64, up: f64| round_it(deg + turn, out, h + 0.5 + up);
        let far = r + thick * 0.55;
        sheet(b, [n(-52.0, far, -thick * 0.42), n(-68.0, far - 0.9, -thick * 0.25), n(-68.0, far - 0.9, thick * 0.25), n(-52.0, far, thick * 0.42)], grey);
    }
    // the thumb, over the first finger
    let thumb = [round_it(-118.0, 16.0, 112.0), round_it(-104.0, 17.5, 128.0), round_it(-88.0, 15.0, 137.0), round_it(-62.0, 17.0, 144.0), round_it(-36.0, 14.5, 146.5), round_it(-10.0, 14.0, 147.5), round_it(12.0, 12.5, 147.0)];
    tube(b, &thumb, &[7.0, 6.6, 5.0, 5.5, 4.2, 4.3, 1.8], 8, white);
    // the torch: a turned handle with its knob, a collar and a bowl that is hollow
    b.mat = MAT_ENAMEL;
    here.lathe(b, 0.0, 0.0, &[(3.0, 85.0), (9.5, 89.0), (10.0, 93.0), (6.5, 97.0), (8.2, 101.0), (8.0, 150.0), (10.0, 152.0), (10.0, 154.5), (7.5, 157.0)], 10, iron);
    here.lathe(b, 0.0, 0.0, &[(7.5, 156.0), (14.0, 160.0), (15.0, 163.5), (11.5, 166.0)], 12, bronze);
    here.lathe(b, 0.0, 0.0, &[(10.5, 165.0), (13.5, 168.0), (21.0, 177.0), (25.0, 182.0), (27.0, 184.0), (27.0, 188.0), (23.5, 188.5), (21.0, 184.0), (15.0, 180.0), (6.0, 178.5)], 14, iron);
    let soot = pal.hex(0x1d1b19);
    here.lathe(b, 0.0, 0.0, &[(27.5, 185.2), (27.5, 188.4), (23.2, 189.0), (20.6, 184.5), (14.8, 180.5), (6.0, 179.1)], 14, soot); // (over the iron, not in it)
    here.lathe(b, 0.0, 0.0, &[(20.8, 176.0), (22.6, 177.6), (22.6, 178.8), (21.4, 179.6)], 14, bronze);
    // the dead burner over old ash, its pipe and three jets
    here.lathe(b, 0.0, 0.0, &[(3.0, 178.0), (3.0, 189.0), (5.0, 190.0), (5.0, 192.5), (0.5, 193.0)], 8, soot.scaled(1.5));
    for i in 0..3 {
        let t = (i as f32) * (TAU / 3.0) + 0.4;
        let (c, s) = (cos(t) as f64, sin(t) as f64);
        tube(b, &[here.at(3.0 * c, 3.0 * s, 183.0), here.at(12.0 * c, 12.0 * s, 185.0), here.at(13.0 * c, 13.0 * s, 191.0)], &[1.2, 1.2, 1.0], 5, soot.scaled(1.7));
    }
    b.mat = MAT_PLAIN;
    here.lathe(b, 0.0, 0.0, &[(17.0, 180.5), (9.0, 182.5), (0.5, 183.0)], 9, pal.hex(0x5d5a55));
    // candle ends on the plinth's lower step, burnt down in pools of their wax; in two rows, none where the wreaths lean
    let wax = [pal.hex(0xc9bfa2), pal.hex(0xb8ab8c), pal.hex(0x9c4a3c)];
    for i in 0..11u32 {
        let t = (0.9 + 0.13 * ((i % 6) as f64) + 0.05 * jit(91, i) + if i >= 6 { 3.05 } else { 0.0 }) as f32;
        let r = 43.2 + 1.6 * jit(92, i);
        let (u, w) = (r * (cos(t) as f64), r * (sin(t) as f64));
        let (high, col) = (2.6 + 2.2 * jit(93, i), wax[(i % 3) as usize]);
        here.lathe(b, u, w, &[(2.2, 15.8), (1.3, 16.9), (1.1, 16.6 + high)], 6, col);
        here.lathe(b, u, w, &[(0.25, 16.4 + high), (0.2, 17.6 + high)], 3, soot);
    }
}

// A leaf folded along its rib, seen from both sides: its stalk, an edge, the rib, the other edge and the tip.
fn leaf(b: &mut Batch, q: [Vec3; 5], col: Color) {
    let base = b.positions.len() as u32;
    for c in q.iter() {
        b.add_vertex(*c);
    }
    for (half, tone) in [([2, 0, 1, 4], col), ([2, 4, 3, 0], col.scaled(0.84))] { // (each half as a fan round the rib's middle)
        for t in [[0, 1, 2], [0, 2, 3]] {
            b.add_tri(base + half[t[0]], base + half[t[1]], base + half[t[2]], tone);
            b.add_tri(base + half[t[0]], base + half[t[2]], base + half[t[1]], tone);
        }
    }
}

// A wreath at (a, o, z): a ring of fir and laurel with a back to it, leaves folded along their ribs all round, dried in places, some
// faded flowers and a ribbon with two tails on the ground. It leans towards (la, lo): on what is there, or on a stand of wire.
fn wreath(p: &mut Patch, park: &Park, a: f64, o: f64, z: f64, la: f64, lo: f64, stand: bool, seed: u32) {
    if !holds(p, park, a, o) {
        return;
    }
    let pal = p.pal;
    let body = pal.hex(0x37422a);
    let leaves = [pal.hex(0x40552f), pal.hex(0x576a32), pal.hex(0x6c6a37), pal.hex(0x49603a)];
    let dry = [pal.hex(0x7d5f2e), pal.hex(0x94753a)];
    let ribbon = pal.hex(0x8d3a30);
    let upright = Here::new(p, park, a, o, z, [-lo, la], [-la, -lo]);
    let mut here = upright;
    here.lean = [0.0, if stand { -0.2 } else { -0.36 }];
    let detail = p.detail;
    let b = &mut *p.b;
    b.mat = MAT_PLAIN;
    let (big, thick, up) = (20.0, 5.0, if stand { 33.0 } else { 26.0 });
    // a point of the ring: `turn` of the way round it, `deg` round its thickness (0 outward, 90 to the front), `r` from its middle line
    let on = |turn: f32, deg: f32, r: f64| {
        let (t, q) = (turn * TAU, deg * (TAU / 360.0));
        let out = big + r * (cos(q) as f64);
        here.at(out * (cos(t) as f64), r * (sin(q) as f64), up + out * (sin(t) as f64))
    };
    let (round, about) = if detail { (14, 5) } else { (8, 4) };
    let mut rings = Vec::new();
    for i in 0..round + 1 {
        let mut ring = Vec::new();
        for j in 0..about {
            ring.push(on((i as f32) / (round as f32), (j as f32) * (360.0 / about as f32) + 90.0, if detail { thick } else { thick + 2.0 }));
        }
        rings.push(ring);
    }
    loft(b, &rings, false, if detail { body } else { leaves[0] });
    if !detail {
        return;
    }
    for i in 0..64u32 {
        let turn = ((i as f32) + 0.5 * (jit(seed, i) as f32)) / 64.0;
        let deg = [90.0, 25.0, 155.0, 75.0, 270.0, 340.0, 200.0][(i % 7) as usize] + 18.0 * (jit(seed + 1, i) as f32);
        // (some go the other way round, and a few stand off)
        let go = if i % 11 == 5 { -0.052 } else { 0.052 };
        let off = thick + if i % 13 == 3 { 3.6 } else { 1.3 };
        let patch = (turn > 0.12 && turn < 0.2) || (turn > 0.58 && turn < 0.63);
        let col = if patch { dry[(i % 2) as usize] } else { leaves[((i * 3 + seed) % 4) as usize] };
        // stalk, one edge, the rib, the other edge, the tip
        let q = [
            on(turn - go * 0.3, deg, thick - 0.4),
            on(turn + go * 0.35, deg - 40.0, off),
            on(turn + go * 0.35, deg, off + 1.8),
            on(turn + go * 0.35, deg + 40.0, off),
            on(turn + go, deg + 10.0 * (jit(seed + 2, i) as f32), off + 1.0),
        ];
        leaf(b, q, col);
    }
    // faded flowers
    for i in 0..4u32 {
        let turn = [0.68, 0.75, 0.30, 0.96][i as usize];
        let deg = 90.0 + 30.0 * (jit(seed + 3, i) as f32);
        let col = if i % 2 == 0 { pal.hex(0xa9594c) } else { pal.hex(0xc6bca6) };
        let mid = on(turn, deg, thick + 4.6);
        for k in 0..5 {
            let petal = |k: i32, far: f64, out: f64| {
                let t = (k as f32) * (TAU / 5.0);
                mid + (here.at(far * (cos(t) as f64), 0.0, far * (sin(t) as f64)) - here.at(0.0, 0.0, 0.0)) + (on(turn, deg, thick + out) - on(turn, deg, thick))
            };
            sheet(b, [mid, petal(k, 3.6, 0.0), petal(k, 4.4, 1.0).lerp(petal(k + 1, 4.4, 1.0), 0.5), petal(k + 1, 3.6, 0.0)], col.scaled(if k % 2 == 0 { 1.0 } else { 0.9 }));
        }
        sheet(b, [on(turn - 0.004, deg, thick + 5.6), on(turn, deg - 6.0, thick + 5.6), on(turn + 0.004, deg, thick + 5.6), on(turn, deg + 6.0, thick + 5.6)], pal.hex(0x7a5a24));
    }
    // the ribbon: a band across the lower side, a knot and two tails that reach the ground and lie on it
    b.mat = MAT_CLOTH;
    let mut sash = Vec::new();
    for i in 0..7 {
        let turn = 0.79 + 0.028 * (i as f32);
        sash.push(vec![on(turn, 40.0, thick + 4.0), on(turn, 90.0, thick + 4.6), on(turn, 140.0, thick + 4.0), on(turn, 90.0, thick + 3.6)]);
    }
    loft(b, &sash, true, ribbon);
    let foot = up - big;
    let knot = |b: &mut Batch| {
        here.cuboid(b, 6.0, 11.0, thick + 3.0, thick + 7.0, foot - 1.0, foot + 5.0, ribbon.scaled(1.1));
    };
    knot(b);
    for (s, out) in [(-1.0, 0.0), (1.0, 1.0)] {
        let path = [[8.5, thick + 6.0 - out * 1.2, foot + 1.0], [8.5 + s * 5.0, thick + 8.0 + out * 0.6, foot * 0.5 + 1.0], [8.5 + s * 9.0, thick + 12.0 + out, 1.0], [8.5 + s * 14.0, thick + 19.0 + out * 4.0, 0.8]];
        let mut strip = Vec::new();
        for i in 0..4 {
            let q = path[i];
            let (hw, tall) = (2.0 + 0.3 * (i as f64), 0.8);
            strip.push(vec![here.at(q[0] - hw, q[1], q[2]), here.at(q[0] + hw, q[1], q[2]), here.at(q[0] + hw, q[1] + 0.3, q[2] + tall), here.at(q[0] - hw, q[1] + 0.3, q[2] + tall)]);
        }
        loft(b, &strip, true, ribbon.scaled(if out > 0.0 { 0.85 } else { 1.0 }));
    }
    if stand {
        b.mat = MAT_ENAMEL;
        let wire = pal.hex(0x4d4e48);
        let apex = [0.0, -18.0, 50.0];
        for s in [-1.0, 1.0] {
            bar(b, &upright, &[[s * 20.0, 5.0, -1.0], apex], 1.0, 4, wire);
        }
        bar(b, &upright, &[[0.0, -32.0, -1.0], apex], 1.0, 4, wire);
        bar(b, &upright, &[[-17.0, 2.5, 7.0], [17.0, 2.5, 7.0]], 0.9, 4, wire);
    }
    b.mat = MAT_PLAIN;
}

// A small canvas tent with a ridge that sags, its two poles, guy ropes to pegs and one flap thrown back on the dark inside. u along it.
fn tent(p: &mut Patch, park: &Park, a: f64, o: f64, g: f64) {
    if !holds(p, park, a, o) {
        return;
    }
    stop(p, park, KIND_STAND, a - 58.0, a + 58.0, o - 46.0, o + 46.0, g - 5.0, g + 50.0);
    let pal = p.pal;
    let cloth = pal.hex(0x6d7350);
    let patched = pal.hex(0x7c7a58);
    let dark = pal.hex(0x2f3026);
    let rope = pal.hex(0xb0a284);
    let wood = pal.hex(0x6e5236);
    let here = Here::new(p, park, a, o, g, [1.0, 0.0], [0.0, 1.0]);
    let detail = p.detail;
    let b = &mut *p.b;
    b.mat = MAT_CLOTH;
    if !detail {
        for s in [-1.0, 1.0] {
            sheet(b, [here.at(-58.0, s * 46.0, 0.0), here.at(58.0, s * 46.0, 0.0), here.at(52.0, 0.0, 58.0), here.at(-52.0, 0.0, 58.0)], cloth);
        }
        sheet(b, [here.at(-58.0, -46.0, 0.0), here.at(-58.0, 46.0, 0.0), here.at(-52.0, 0.0, 58.0), here.at(-52.0, 0.0, 58.0)], cloth.scaled(0.8));
        sheet(b, [here.at(55.0, -46.0, 0.0), here.at(55.0, 46.0, 0.0), here.at(52.0, 0.0, 58.0), here.at(52.0, 0.0, 58.0)], dark);
        b.mat = MAT_PLAIN;
        return;
    }
    // a point of one side (s): `i` of four along it, `j` of two up to the ridge; `out` to hold the two faces of the canvas apart
    let at = |s: f64, i: usize, j: usize, out: f64| {
        let t = (i as f64) * 0.25;
        let sag = 4.0 * t * (1.0 - t);
        let (u, w, h) = [(-58.0 + 116.0 * t, 46.0 - 3.0 * sag, 0.3), (-55.0 + 110.0 * t, 23.0 - 5.0 * sag, 28.0 - 2.0 * sag), (-52.0 + 104.0 * t, 0.0, 58.0 - 8.0 * sag)][j];
        here.at(u, s * (w + out), h + out * 0.5)
    };
    let face_out = |b: &mut Batch, q: [Vec3; 4], inside: Vec3, col: Color| quad_pts(b, q[0], q[1], q[2], q[3], inside, col);
    for s in [-1.0, 1.0] {
        for i in 0..4 {
            for j in 0..2 {
                let col = if s < 0.0 && i == 1 && j == 0 { patched } else { cloth.scaled(1.0 - 0.05 * ((i + j) % 2) as f32) };
                let q = [at(s, i, j, 0.4), at(s, i + 1, j, 0.4), at(s, i + 1, j + 1, 0.4), at(s, i, j + 1, 0.4)];
                face_out(b, q, here.at(0.0, -s * 20.0, -20.0), col);
                let q = [at(s, i, j, -0.4), at(s, i + 1, j, -0.4), at(s, i + 1, j + 1, -0.4), at(s, i, j + 1, -0.4)];
                face_out(b, q, here.at(0.0, s * 200.0, 200.0), dark);
            }
        }
        // the seam half way up, and the hem at the ground
        let seam: Vec<Vec3> = (0..5).map(|i| at(s, i, 1, 0.8)).collect();
        tube(b, &seam, &[0.8, 0.8, 0.8, 0.8, 0.8], 4, cloth.scaled(0.68));
        let hem: Vec<Vec3> = (0..5).map(|i| at(s, i, 0, 0.6)).collect();
        tube(b, &hem, &[1.2, 1.2, 1.2, 1.2, 1.2], 4, cloth.scaled(0.74));
    }
    let ridge: Vec<Vec3> = (0..5).map(|i| at(1.0, i, 2, 0.0)).collect();
    tube(b, &ridge, &[1.5, 1.5, 1.5, 1.5, 1.5], 5, cloth.scaled(0.62));
    // the back end, closed
    let back = [here.at(-58.0, -46.0, 0.3), here.at(-58.0, 46.0, 0.3), here.at(-55.0, 23.0, 28.0), here.at(-52.0, 0.0, 58.0), here.at(-55.0, -23.0, 28.0)];
    let mid = here.at(-60.0, 0.0, 26.0);
    for i in 0..5 {
        let (c, d) = (back[i], back[(i + 1) % 5]);
        tri_pts(b, mid, c, d, here.at(0.0, 0.0, 26.0), cloth.scaled(0.82));
        tri_pts(b, mid + (here.at(1.0, 0.0, 0.0) - here.at(0.0, 0.0, 0.0)), c, d, here.at(-200.0, 0.0, 26.0), dark);
    }
    // the front: one flap hangs shut, the other is thrown back
    sheet(b, [here.at(55.0, -46.0, 0.3), here.at(56.0, -2.0, 1.0), here.at(52.0, 0.0, 57.0), here.at(55.0, -23.0, 28.0)], cloth.scaled(0.92));
    sheet(b, [here.at(55.0, 46.0, 0.3), here.at(76.0, 58.0, 1.0), here.at(70.0, 36.0, 14.0), here.at(55.0, 23.0, 28.0)], cloth.scaled(1.08));
    sheet(b, [here.at(55.0, 23.0, 28.0), here.at(70.0, 36.0, 14.0), here.at(52.0, 0.0, 57.0), here.at(52.0, 0.0, 57.0)], cloth.scaled(1.02));
    // the groundsheet and a blanket in it
    sheet(b, [here.at(-56.0, -42.0, 0.5), here.at(58.0, -42.0, 0.5), here.at(58.0, 42.0, 0.5), here.at(-56.0, 42.0, 0.5)], pal.hex(0x3a3c33));
    here.cuboid(b, -44.0, 30.0, -6.0, 24.0, 0.8, 4.0, pal.hex(0x6a3f38));
    b.mat = MAT_WOOD;
    for u in [-51.5, 51.5] {
        bar(b, &here, &[[u, 0.0, -1.0], [u, 0.0, 61.0]], 1.6, 6, wood);
    }
    b.mat = MAT_PLAIN;
    // the guy ropes and their pegs
    for (from, peg) in [([52.0, 0.0, 59.0], [84.0, 8.0]), ([-52.0, 0.0, 59.0], [-84.0, -6.0]), ([-27.0, 19.0, 26.0], [-34.0, 64.0]), ([27.0, 19.0, 26.0], [34.0, 62.0]), ([-27.0, -19.0, 26.0], [-34.0, -64.0]), ([27.0, -19.0, 26.0], [34.0, -64.0])] {
        bar(b, &here, &[from, [peg[0], peg[1], 3.0]], 0.45, 3, rope);
        let lean = |v: f64| v * 0.035;
        bar(b, &here, &[[peg[0] - lean(peg[0]), peg[1] - lean(peg[1]), -2.0], [peg[0] + lean(peg[0]), peg[1] + lean(peg[1]), 6.0]], 1.3, 4, pal.hex(0x55544c));
    }
}

// A bedroll in two straps, a dented pot on stones over the ashes of a small fire, and a rucksack.
fn gear(p: &mut Patch, park: &Park, a: f64, o: f64, g: f64) {
    if !p.detail || !holds(p, park, a, o) {
        return;
    }
    let pal = p.pal;
    let here = Here::new(p, park, a, o, g, [1.0, 0.0], [0.0, 1.0]);
    let (x, y) = park.at.at(a, o);
    let (ox, oy) = (p.ox(), p.oy());
    let b = &mut *p.b;
    // each thing is built large round its own middle and then drawn together
    let shrink = |b: &mut Batch, from: usize, about: Vec3, by: f32| {
        for i in from..b.positions.len() {
            b.positions[i] = about + (b.positions[i] - about) * by;
        }
    };
    let first = b.positions.len();
    b.mat = MAT_CLOTH;
    let roll = pal.hex(0x7c5a4a);
    let strap = pal.hex(0x37342c);
    bar(b, &here, &[[64.0, -4.0, 8.4], [64.0, 36.0, 8.4]], 8.4, 10, roll);
    // (its end: the turns of the blanket)
    for (w, s) in [(-4.0, -1.0), (36.0, 1.0)] {
        for (r, out, col) in [(6.4, 0.5, roll.scaled(0.7)), (4.4, 1.0, roll.scaled(1.15)), (2.4, 1.5, roll.scaled(0.7))] {
            bar(b, &here, &[[64.0, w - s * 0.5, 8.4], [64.0, w + s * out, 8.4]], r, 10, col);
        }
    }
    for w in [5.0, 24.0] {
        bar(b, &here, &[[64.0, w, 8.4], [64.0, w + 3.4, 8.4]], 9.1, 10, strap);
    }
    shrink(b, first, here.at(64.0, 16.0, 0.0), 0.65);
    // the fire: ashes, three charred sticks, three stones and the pot on them
    b.mat = MAT_PLAIN;
    let (pu, pw) = (80.0, -34.0);
    let first = b.positions.len();
    here.lathe(b, pu, pw, &[(15.0, -0.5), (12.0, 0.6), (5.0, 1.6)], 11, pal.hex(0x55534e));
    for (du, dw) in [(19.0, 6.0), (-15.0, 12.0), (-4.0, -18.0)] {
        bar(b, &here, &[[pu + du, pw + dw, 1.6], [pu - du * 0.15, pw - dw * 0.15, 3.0]], 1.5, 5, pal.hex(0x211d1a));
    }
    b.mat = MAT_ROCK;
    for i in 0..3u32 {
        let t = (i as f32) * (TAU / 3.0) + 0.5;
        let (du, dw) = (9.5 * (cos(t) as f64), 9.5 * (sin(t) as f64));
        boulder(b, x - ox + park.at.ux * (pu + du) - park.at.uy * (pw + dw), y - oy + park.at.uy * (pu + du) + park.at.ux * (pw + dw), g + 2.5, 5.0, 4.0, 5.0, 610 + i, pal.hex(0x77736a));
    }
    b.mat = MAT_ENAMEL;
    let tin = pal.hex(0x585b55);
    let mut rings = Vec::new();
    for (i, q) in [(6.5, 6.0), (9.0, 8.0), (9.6, 14.0), (9.2, 19.0), (10.2, 20.2), (8.4, 20.4), (8.0, 12.0)].iter().enumerate() {
        let mut ring = here.ring(pu, pw, q.1, q.0, q.0, 10, 0.0);
        if i == 2 || i == 3 {
            // the dent
            ring[1] = ring[1].lerp(here.at(pu, pw, q.1), 0.3);
        }
        rings.push(ring);
    }
    loft(b, &rings, true, tin);
    bar(b, &here, &[[pu - 9.4, pw, 18.0], [pu - 7.0, pw, 25.0], [pu, pw, 28.0], [pu + 7.0, pw, 25.0], [pu + 9.4, pw, 18.0]], 0.6, 4, pal.hex(0x34352f));
    shrink(b, first, here.at(pu, pw, 0.0), 0.65);
    let first = b.positions.len();
    // the rucksack: a soft body, its flap, two pockets and the straps
    b.mat = MAT_CLOTH;
    let sack = pal.hex(0x5c5a3c);
    let (su, sw) = (66.0, -62.0);
    let soft = |u: f64, w: f64, ru: f64, rw: f64, h: f64| {
        let (cu, cw) = (ru * 0.55, rw * 0.55);
        vec![here.at(u - cu, w - rw, h), here.at(u + cu, w - rw, h), here.at(u + ru, w - cw, h), here.at(u + ru, w + cw, h), here.at(u + cu, w + rw, h), here.at(u - cu, w + rw, h), here.at(u - ru, w + cw, h), here.at(u - ru, w - cw, h)]
    };
    loft(b, &vec![soft(su, sw, 10.0, 12.0, 0.0), soft(su, sw, 12.5, 14.5, 9.0), soft(su - 0.5, sw, 11.5, 13.5, 24.0), soft(su - 2.0, sw, 9.0, 11.0, 32.0)], true, sack);
    loft(b, &vec![soft(su - 1.0, sw, 12.2, 13.0, 25.0), soft(su - 2.0, sw, 10.5, 12.2, 33.0), soft(su - 2.0, sw, 7.0, 9.0, 36.5)], true, sack.scaled(1.12));
    for s in [-1.0, 1.0] {
        loft(b, &vec![soft(su, sw + s * 15.5, 6.5, 4.0, 3.0), soft(su, sw + s * 16.0, 7.5, 4.6, 9.0), soft(su, sw + s * 14.5, 5.5, 3.4, 18.0)], true, sack.scaled(0.86));
        bar(b, &here, &[[su + 9.0, sw + s * 5.5, 35.0], [su + 13.0, sw + s * 6.0, 26.0], [su + 13.6, sw + s * 6.5, 14.0], [su + 12.0, sw + s * 7.0, 5.0]], 1.3, 4, strap);
    }
    shrink(b, first, here.at(su, sw, 0.0), 0.6);
    b.mat = MAT_PLAIN;
}

// What was left: a tent somebody pitched out of the wind with their things, wreaths, leaves that the wind swept into the corners.
fn left_behind(p: &mut Patch, park: &Park, z: f64) {
    let pal = p.pal;
    let g = z + PAVE + 1.0;
    tent(p, park, HALL_A + 15.0, 188.0, g);
    gear(p, park, HALL_A + 15.0, 188.0, g);
    wreath(p, park, HALL_A + 66.0, 8.0, g, -1.0, 0.0, false, 81);
    wreath(p, park, HALL_A - 8.0, -66.5, g, 0.0, 1.0, false, 87);
    // two more against the wall, outside, by the door to the gate
    for s in [-1.0, 1.0] {
        wreath(p, park, HALL_A + OUTER + 24.0, s * 128.0, z + PAVE, -1.0, 0.0, true, if s < 0.0 { 93 } else { 97 });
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
    let stone = pal.hex(0x8d7f74);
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
        p.b.mat = MAT_CONCRETE;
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
        p.b.mat = MAT_CONCRETE;
        for s in [-1.0f64, 1.0] {
            let n = 4;
            for i in 0..n {
                let (u, w) = (345.0 + (out - 345.0) * (i as f64) / (n as f64), 345.0 + (out - 345.0) * ((i + 1) as f64) / (n as f64));
                // (each piece as high as the slope is there, which swells beside the stair)
                let (x, y) = park.at.at(a, s * (u + w) * 0.5);
                if !p.holds(x, y) {
                    continue;
                }
                let g = if p.hn.is_some() { p.ground(x, y).max(profile(park, a) - 60.0) } else { profile(park, a) };
                wall(p, park, [a, s * u], [a, s * w], 20.0, g - 230.0, [g + 36.0, g + 36.0], stone, true);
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
