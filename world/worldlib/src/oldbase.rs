// oldbase - an airfield's control tower and its barracks as the richer look draws them (docs/design/bleak.md, "Tower and barracks"): what forty years
// without a painter have left of a base. Only the picture is made here. The walls, floors, openings and heights that the rules know are those of
// sites.rs and civic.rs, the same in both looks. In two places the picture has more than they have: the tower's cab, 5.8 m high for them, has a
// ceiling at 3.2 m with a deck and a plant room over it, and in the shaft's solid walls are strips of glass bricks.

use fang::batch::{Batch, GRAIN_NONE, MAT_PLAIN};
use crate::mats::{MAT_BRICK, MAT_CONCRETE, MAT_ENAMEL, MAT_GLASS, MAT_INDOOR, MAT_PLASTER, MAT_SHINGLE, MAT_TILE, MAT_WOOD};
use fang::color::Color;
use fang::math::Vec3;

use crate::civic::{letters, wall_colour, SERVICE};
use crate::gfx::Pal;
use crate::housewalk::{Cut, HouseWalk, GROUND_UP, OUTER_T, SLAB};
use crate::interior::{self, face, FACE_A, FACE_F, FACE_H};
use crate::roompaint;
use crate::shapes::{disc, link, quad_pts, tri_pts};
use crate::sites::{cab_window, shell, Skin, CAB_OVER, CAB_SILL, CONTROL, SOLE};
use crate::town::{rich_window, weathered, Frame, HouseSpec};
use crate::walls::{cement, Walls, ALL};

// ---- the control tower ----------------------------------------------------------------------------------------------------

const RENDER: usize = 0;
const RED: usize = 1;
const PALE: usize = 2;
const PANES: usize = 3;
const SHEET: usize = 4;

// Its boxes from the ground up: the foot of each over the tower's floor, its height and half its width, all of them such as a record of farhouses.rs
// can hold (airfield::TOWER has the plain look's), and its paint. The first ones are the shaft, then the cab's windows and the plant room.
const BOXES: [([f64; 3], usize); 7] = [
    ([0.0, 280.0, 160.0], RENDER),
    ([280.0, 280.0, 160.0], RENDER),
    ([560.0, 100.0, 160.0], RED),
    ([660.0, 100.0, 160.0], PALE),
    ([760.0, 100.0, 160.0], RED),
    ([840.0, 100.0, 208.0], PANES),
    ([930.0, 100.0, 160.0], SHEET),
];
const SHAFT: usize = 5;
const HALF: f64 = 160.0;

fn paint(pal: &Pal, k: usize) -> Color {
    pal.hex(if k == RENDER {
        0xa09a89
    } else if k == RED {
        0x8a6054
    } else if k == PALE {
        0xaea898
    } else if k == PANES {
        0x2c4454 // (dark: tree.vert knows the cab by its red, as airfield::tower_paint says)
    } else {
        0x7d8178
    })
}

// The same for the distance, where the dirt on them is in the colour.
pub(crate) fn tower_boxes(pal: &Pal) -> Vec<([f64; 3], Color)> {
    let mut out = Vec::new();
    for n in 0..BOXES.len() {
        let c = paint(pal, BOXES[n].1);
        out.push((BOXES[n].0, if BOXES[n].1 == PANES { c } else { c.scaled(0.86) }));
    }
    out
}

// Over the cab's floor, as the picture has them: the top of its windows, its ceiling, and the deck that is its roof.
const HEAD: f64 = 98.0;
const LID: f64 = 106.0;
const DECK: [f64; 2] = [106.5, 117.0];
const DECK_OUT: f64 = 16.0; // past the cab's walls
const PIER: f64 = 26.0; // the width of the frame's piers, at the corners
const PIER_OUT: f64 = 3.5; // and how far they stand out of the walls between them
const GLAZED: f64 = 22.0; // half the width of a strip of glass bricks

// Its storeys as sites.rs has them: the last is the cab.
fn storey(s: &HouseSpec, k: i32) -> f64 {
    s.level(k) + GROUND_UP
}

fn cab_floor(s: &HouseSpec) -> f64 {
    storey(s, s.storeys - 1)
}

// The byte that tells the shaft's walls how high they are, box by box: only the lowest of them stands on the wet ground (roompaint::foot_byte).
fn byte_of(s: &HouseSpec, n: usize) -> u8 {
    roompaint::foot_byte(if n == 0 { s.base - 4.0 } else { s.base - SOLE + BOXES[n].0[0] - 150.0 })
}

// A piece of the shaft's outside on the line `p` of the axis, in the paint of its bands (interior.rs asks for it cell by cell).
pub(crate) fn shaft_face(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, axis: usize, p: f64, u0: f64, u1: f64, lo: f64, hi: f64, dir: f64) {
    let was = b.grain;
    b.mat = MAT_PLASTER;
    for n in 0..SHAFT {
        let foot = s.base - SOLE + BOXES[n].0[0];
        b.grain = byte_of(s, n);
        face(b, fr, axis, p, u0, u1, lo.max(foot), hi.min(foot + BOXES[n].0[1]), dir, paint(pal, BOXES[n].1));
    }
    b.grain = was;
}

// The glass bricks of storey k, from the bottom to the top. There are none beside the door and none in the cab.
fn bricks_z(s: &HouseSpec, k: i32) -> [f64; 2] {
    [storey(s, k) + 8.0, storey(s, k) + 78.0]
}

// The same as openings, for the light in the rooms (roomlight.rs): to everybody else they are wall.
pub(crate) fn bricks(h: &HouseWalk, k: usize) -> Option<[Cut; 2]> {
    if !h.rich || h.spec.civic != CONTROL || k == 0 || k + 1 >= h.storeys {
        return None;
    }
    let z = bricks_z(&h.spec, k as i32);
    let of = |side: i32, t0: f64| Cut { floor: k, door: false, front: false, along_i: true, lo: -GLAZED, hi: GLAZED, t0: t0, t1: t0 + OUTER_T, z0: z[0], z1: z[1], side: side };
    Some([of(0, h.f0), of(1, h.f1 - OUTER_T)])
}

// An opening as the picture has it: the cab's windows end below its ceiling.
pub(crate) fn as_seen(h: &HouseWalk, c: &Cut) -> Cut {
    let mut q = *c;
    if h.rich && h.spec.civic == CONTROL && c.floor + 1 == h.storeys && c.side >= 0 {
        q.z1 = q.z1.min(h.floor_z(c.floor) + HEAD);
    }
    q
}

// The ceiling of storey k, as the picture has it.
pub(crate) fn ceiling(h: &HouseWalk, k: usize) -> f64 {
    if h.rich && h.spec.civic == CONTROL && k + 1 == h.storeys { h.floor_z(k) + LID } else { h.ceil_z(k) }
}

fn steel(pal: &Pal) -> Color {
    pal.hex(0x565b59)
}

// What its walls are drawn with outside, the cab's too, where nobody goes in: the open one's are made with its rooms (interior.rs, `cab`).
pub(crate) fn tower_closed(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let under = cab_floor(s) - SLAB;
    for side in 0..4 {
        let (axis, p, dir) = if side == 0 { (FACE_F, HALF, 1.0) } else if side == 1 { (FACE_F, -HALF, -1.0) } else if side == 2 { (FACE_A, HALF, 1.0) } else { (FACE_A, -HALF, -1.0) };
        shaft_face(b, fr, pal, s, axis, p, -HALF, HALF, s.base - SOLE, under, dir);
    }
    let wide = HALF + CAB_OVER;
    let w = Walls { fr: fr, a: [-wide, wide], f: [-wide, wide] };
    let floor = cab_floor(s);
    let was = b.grain;
    b.mat = MAT_CONCRETE;
    b.grain = roompaint::foot_byte(under - 150.0);
    for side in 0..4 {
        w.flat(b, side, [-wide, wide], [under, floor + DECK[0]], 0.0, paint(pal, SHEET));
    }
    b.grain = was;
    underside(b, fr, pal, s);
    let mut cab = *s;
    cab.w = wide * 2.0;
    cab.d = wide * 2.0;
    cab.front_b = wide;
    for side in 0..4 {
        for m in 0..3 {
            let (lo, hi) = cab_window(-wide, wide, m);
            rich_window(b, fr, pal, &cab, side, (lo + hi) * 0.5, floor + CAB_SILL, (hi - lo) * 0.5, HEAD - CAB_SILL, near);
        }
    }
}

// What stands out over the shaft, from below.
fn underside(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let z = cab_floor(s) - SLAB;
    let (i, o) = (HALF, HALF + CAB_OVER);
    b.mat = MAT_CONCRETE;
    let col = cement(pal);
    face(b, fr, FACE_H, z, -o, o, -o, -i, -1.0, col);
    face(b, fr, FACE_H, z, -o, o, i, o, -1.0, col);
    face(b, fr, FACE_H, z, -o, -i, -i, i, -1.0, col);
    face(b, fr, FACE_H, z, i, o, -i, i, -1.0, col);
}

// The cab with its room: its walls with their windows, floor and ceiling, and what is fixed in it.
pub(crate) fn cab(b: &mut Batch, fr: &Frame, h: &HouseWalk, pal: &Pal) {
    let s = &h.spec;
    let k = h.storeys - 1;
    let (a0, a1, f0, f1) = h.foot(k);
    let floor = h.floor_z(k);
    let under = h.ceil_z(k - 1);
    let q = roompaint::wall(pal, s, k, 0, SERVICE + CONTROL);
    let r = roompaint::reveal(pal);
    let outside = Skin { mat: MAT_CONCRETE, col: paint(pal, SHEET), grain: roompaint::foot_byte(under - 150.0) };
    let inside = Skin { mat: q.mat, col: q.col, grain: roompaint::height_byte(floor) };
    let sides = Skin { mat: r.mat, col: r.col, grain: GRAIN_NONE };
    shell(b, fr, h, k, OUTER_T, [under, floor + DECK[0]], floor + LID, floor + LID, floor + HEAD, &outside, &inside, &sides);
    underside(b, fr, pal, s);
    for n in 0..h.cuts.len() {
        let c = as_seen(h, &h.cuts[n]);
        if c.floor == k && !h.window_gone(&c) {
            interior::window(b, fr, pal, s, &c);
        }
    }
    let q = roompaint::ceiling(pal, s, k, 0);
    b.mat = q.mat;
    face(b, fr, FACE_H, floor + LID, a0, a1, f0, f1, -1.0, q.col);
    let q = roompaint::floor(pal, s, k, 0, SERVICE + CONTROL, false);
    b.mat = q.mat;
    for n in 0..h.floors.len() {
        let g = h.floors[n];
        if g.z1 == floor {
            face(b, fr, FACE_H, floor, g.a0, g.a1, g.f0, g.f1, 1.0, q.col);
        }
    }
    // the edge of the floor round the stair hole
    b.mat = MAT_PLAIN | MAT_INDOOR;
    for n in 0..h.stairs.len() {
        let g = h.stairs[n].b;
        if h.stairs[n].floor + 1 == k {
            face(b, fr, FACE_A, g.a0, g.f0, g.f1, under, floor, 1.0, cement(pal));
            face(b, fr, FACE_A, g.a1, g.f0, g.f1, under, floor, -1.0, cement(pal));
            face(b, fr, FACE_F, g.f0, g.a0, g.a1, under, floor, 1.0, cement(pal));
            face(b, fr, FACE_F, g.f1, g.a0, g.a1, under, floor, -1.0, cement(pal));
        }
    }
    fittings(b, fr, pal, &Walls { fr: fr, a: [a0, a1], f: [f0, f1] }, floor);
}

// What is fixed to the cab's walls and hangs from its ceiling: dials over the front windows, radiators below the others, dead tubes.
fn fittings(b: &mut Batch, fr: &Frame, pal: &Pal, w: &Walls, floor: f64) {
    let grey = pal.hex(0x6c716c);
    let black = pal.hex(0x2a2c2b);
    let lid = floor + LID;
    // the panel with the wind, the clock and the pressure, hung before the front windows
    b.mat = MAT_ENAMEL | MAT_INDOOR;
    let f = w.f[1] - 40.0;
    fr.cuboid(b, -74.0, 74.0, f, f + 13.0, lid - 24.0, lid - 5.0, grey);
    for u in [-60.0, 60.0] {
        fr.cuboid(b, u - 1.2, u + 1.2, f + 5.0, f + 7.4, lid - 5.0, lid, black);
    }
    let (across, up) = ((fr.at(100.0, 0.0, 0.0) - fr.at(0.0, 0.0, 0.0)).normalized(), Vec3::new(0.0, 1.0, 0.0));
    for n in 0..5 {
        let u = -56.0 + 28.0 * (n as f64);
        b.mat = MAT_PLAIN | MAT_INDOOR;
        disc(b, fr.at(u, f - 0.4, lid - 14.5), across, up, fr.at(u, f + 6.0, lid - 14.5), 7.6, black);
        disc(b, fr.at(u, f - 0.8, lid - 14.5), across, up, fr.at(u, f + 6.0, lid - 14.5), 6.6, pal.hex(0xb5b09f));
        // (each hand stopped where it was)
        let (x, y) = ([-3.0, 2.6, 0.6, 3.6, -1.5][n], [3.2, 3.6, -4.2, -1.0, 4.4][n]);
        let hand = |a: f64, z: f64| fr.at(u + a, f - 1.1, lid - 14.5 + z);
        tri_pts(b, hand(-y * 0.14, x * 0.14), hand(y * 0.14, -x * 0.14), hand(x, y), fr.at(u, f + 6.0, lid - 14.5), black);
    }
    // a loudspeaker in the corner
    b.mat = MAT_WOOD | MAT_INDOOR;
    fr.cuboid(b, w.a[1] - OUTER_T - 22.0, w.a[1] - OUTER_T - 6.0, f, f + 11.0, lid - 26.0, lid - 3.0, pal.hex(0x5d4a3a));
    // ribbed radiators, five elements drawn as one with its gaps
    b.mat = MAT_PLAIN | MAT_INDOOR;
    for side in 2..4 {
        for m in 0..3 {
            let (lo, hi) = cab_window(w.f[0], w.f[1], m);
            let u = (lo + hi) * 0.5;
            if m == 0 {
                continue; // (the stairs come up there)
            }
            for e in 0..8 {
                let v = u - 28.0 + 7.0 * (e as f64);
                w.block(b, side, [v, v + 5.2], [-OUTER_T - 8.5, -OUTER_T - 3.0], [floor + 7.0, floor + 32.0], pal.hex(0x8d8a7e));
            }
            w.block(b, side, [u - 34.0, u + 32.0], [-OUTER_T - 6.6, -OUTER_T - 5.0], [floor + 9.0, floor + 11.0], pal.hex(0x7d7a70));
        }
    }
    // two tubes in tin troughs, one of them hanging by an end
    for (u, slope) in [(-96.0, 0.0), (84.0, 11.0)] {
        let (p, q) = (fr.at(u, -30.0, lid - 5.0), fr.at(u, 50.0, lid - 5.0 - slope));
        b.mat = MAT_PLAIN | MAT_INDOOR;
        link(b, p, q, 4.0, 4.0, pal.hex(0x9b9a92));
        link(b, fr.at(u, -30.0, lid - 5.0), fr.at(u, -30.0, lid), 0.7, 0.7, black);
        link(b, fr.at(u, 50.0, lid - 5.0 - slope), fr.at(u, 47.0, lid), 0.7, 0.7, black);
    }
}

// The strips of glass bricks from the stairs. The light that comes through them is the daylight outside, so they are not of the room.
pub(crate) fn strips_inside(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    let w = Walls { fr: fr, a: [-HALF, HALF], f: [-HALF, HALF] };
    let was = b.grain;
    for k in 1..s.storeys - 1 {
        let z = bricks_z(s, k);
        for side in 0..2 {
            b.grain = GRAIN_NONE;
            b.mat = MAT_PLASTER | MAT_INDOOR;
            w.flat(b, side, [-GLAZED - 4.0, GLAZED + 4.0], [z[0] - 4.0, z[1] + 4.0], -OUTER_T - 0.4, pal.hex(0x837f74));
            b.mat = MAT_GLASS;
            b.grain = roompaint::BRICKS_INSIDE;
            w.flat(b, side, [-GLAZED, GLAZED], z, -OUTER_T - 0.9, pal.hex(BRICK_GLASS));
        }
    }
    b.grain = was;
}

const BRICK_GLASS: u32 = 0xa3b0a6;

// Everything on the outside that is neither wall nor window: the frame's piers, the glass bricks, the brackets below the cab, the deck over it with its
// rail, the plant room, the masts and the airfield's letters. `near`: with what is too thin to be seen from the next chunks.
pub(crate) fn tower_dress(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let w = Walls { fr: fr, a: [-HALF, HALF], f: [-HALF, HALF] };
    let floor = cab_floor(s);
    let under = floor - SLAB;
    let pier = pal.hex(0x8f8b7e);
    let dark = steel(pal);
    let was = b.grain;
    b.mat = MAT_CONCRETE;
    // the piers, painted with the bands
    for n in 0..SHAFT {
        let foot = s.base - SOLE + BOXES[n].0[0];
        let z = [foot, (foot + BOXES[n].0[1]).min(under)];
        let col = if BOXES[n].1 == RENDER { pier } else { paint(pal, BOXES[n].1).scaled(0.95) };
        b.grain = byte_of(s, n);
        for side in 0..4 {
            w.rib(b, side, [-HALF - PIER_OUT, PIER - HALF], z, PIER_OUT, [false, true, false, false], col);
            w.rib(b, side, [HALF - PIER, HALF + PIER_OUT], z, PIER_OUT, [true, false, false, false], col);
        }
    }
    // the frame's beams at every third storey, and the joints between
    for k in 1..s.storeys - 1 {
        let z = storey(s, k) - SLAB;
        let beam = k % 3 == 0;
        if !beam && !near {
            continue;
        }
        let (z, o) = if beam { ([z - 9.0, z + 9.0], 2.2) } else { ([z - 1.1, z + 1.1], 0.7) };
        b.grain = roompaint::foot_byte(z[0] - 150.0);
        for side in 0..4 {
            let col = if beam { pier } else { pier.scaled(0.62) };
            if side < 2 {
                w.rib(b, side, [PIER - HALF, -GLAZED - 5.0], z, o, [false, false, true, true], col);
                w.rib(b, side, [GLAZED + 5.0, HALF - PIER], z, o, [false, false, true, true], col);
            } else {
                w.rib(b, side, [PIER - HALF, HALF - PIER], z, o, [false, false, true, true], col);
            }
        }
    }
    // the glass bricks between two ribs that go up all the storeys
    let (low, high) = (storey(s, 1) + 2.0, storey(s, s.storeys - 2) + 82.0);
    for side in 0..2 {
        for k in 1..s.storeys - 1 {
            let z = bricks_z(s, k);
            b.mat = MAT_GLASS;
            b.grain = roompaint::BRICKS;
            w.flat(b, side, [-GLAZED, GLAZED], z, 0.8, pal.hex(BRICK_GLASS));
            b.mat = MAT_CONCRETE;
            b.grain = roompaint::foot_byte(z[0] - 150.0);
            w.flat(b, side, [-GLAZED, GLAZED], [if k == 1 { low } else { z[0] - 20.0 }, z[0]], 0.8, pier.scaled(0.80));
            // the ribs beside it
            let part = [if k == 1 { low } else { z[0] - 20.0 }, if k == s.storeys - 2 { high } else { z[1] }];
            for (u, seen) in [([-GLAZED - 5.0, -GLAZED], ALL), ([GLAZED, GLAZED + 5.0], ALL)] {
                w.rib(b, side, u, part, 4.5, [seen[0], seen[1], k == 1, k == s.storeys - 2], pier);
            }
        }
        b.grain = GRAIN_NONE;
        w.block(b, side, [-GLAZED - 8.0, GLAZED + 8.0], [0.0, 6.5], [low - 4.0, low], cement(pal));
    }
    b.grain = GRAIN_NONE;
    // a slab over the door
    w.block(b, 0, [-48.0, 48.0], [0.0, 37.0], [s.base + 99.0, s.base + 105.0], cement(pal));
    // brackets below what stands out
    for side in 0..4 {
        for u in [-116.0, -52.0, 52.0, 116.0] {
            let p = |u: f64, o: f64, z: f64| w.at(side, u, o, under + z);
            let mid = p(u, 14.0, -12.0);
            for e in [-6.0, 6.0] {
                quad_pts(b, p(u + e, 0.0, -46.0), p(u + e, 0.0, 0.0), p(u + e, 45.0, 0.0), p(u + e, 45.0, -9.0), mid, pier);
            }
            quad_pts(b, p(u - 6.0, 0.0, -46.0), p(u + 6.0, 0.0, -46.0), p(u + 6.0, 45.0, -9.0), p(u - 6.0, 45.0, -9.0), mid, pier);
            quad_pts(b, p(u - 6.0, 45.0, -9.0), p(u + 6.0, 45.0, -9.0), p(u + 6.0, 45.0, 0.0), p(u - 6.0, 45.0, 0.0), mid, pier);
        }
    }
    // the deck over the cab, and the plant room on it with its roof
    let wide = HALF + CAB_OVER;
    let edge = wide + DECK_OUT;
    fr.cuboid(b, -edge, edge, -edge, edge, floor + DECK[0], floor + DECK[1], cement(pal));
    let (deck, top) = (floor + DECK[1], s.top());
    b.grain = roompaint::foot_byte(deck - 60.0);
    for side in 0..4 {
        w.flat(b, side, [-HALF, HALF], [deck, top], 0.0, paint(pal, SHEET));
    }
    b.grain = GRAIN_NONE;
    b.mat = MAT_SHINGLE;
    fr.cuboid(b, -HALF - 7.0, HALF + 7.0, -HALF - 7.0, HALF + 7.0, top, top + 6.0, pal.roofs[1]);
    // the mast, in what is left of its red and white
    b.mat = MAT_PLAIN;
    for n in 0..5 {
        let (z, r) = (top + 6.0 + 34.0 * (n as f64), 4.4 - 0.5 * (n as f32));
        link(b, fr.at(0.0, 0.0, z), fr.at(0.0, 0.0, z + 34.0), r, r - 0.5, paint(pal, if n % 2 == 0 { RED } else { PALE }));
    }
    if !near {
        b.grain = was;
        return;
    }
    let c = Walls { fr: fr, a: [-wide, wide], f: [-wide, wide] };
    for side in 0..4 {
        // an iron edge below the cab's sheets, and their seams
        b.mat = MAT_PLAIN;
        c.rib(b, side, [-wide - 1.4, wide + 1.4], [under - 0.5, under + 4.0], 1.4, [false, false, true, true], dark);
        for n in 0..8 {
            let u = -182.0 + 52.0 * (n as f64);
            c.rib(b, side, [u - 0.8, u + 0.8], [under + 4.0, floor + CAB_SILL - 2.0], 0.9, [true, true, false, false], paint(pal, SHEET).scaled(0.78));
        }
        // louvres, and at the back a door to the deck
        let half = if side == 1 { 0 } else { 2 };
        for n in 0..half {
            let u = -78.0 + 156.0 * (n as f64);
            w.flat(b, side, [u - 38.0, u + 38.0], [deck + 18.0, deck + 56.0], 0.6, pal.hex(0x2b2d2b));
            for q in 0..6 {
                let z = deck + 19.5 + 6.2 * (q as f64);
                w.rib(b, side, [u - 38.0, u + 38.0], [z, z + 3.0], 2.4, [false, false, true, true], pal.hex(0x74786f));
            }
        }
        if side == 1 {
            w.rib(b, side, [-20.0, 20.0], [deck + 1.0, deck + 62.0], 1.6, ALL, pal.hex(0x4f5552));
        }
    }
    rail(b, fr, pal, deck, edge - 8.0);
    // aerials on the plant room's corners, held by nothing much, and arms on the mast
    link(b, fr.at(132.0, 128.0, top + 6.0), fr.at(135.0, 127.0, top + 122.0), 1.1, 0.4, dark);
    link(b, fr.at(-130.0, 118.0, top + 6.0), fr.at(-130.0, 121.0, top + 92.0), 1.1, 0.4, dark);
    link(b, fr.at(-126.0, -128.0, top + 6.0), fr.at(-126.0, -128.0, top + 60.0), 1.8, 1.4, dark);
    for n in 0..3 {
        let z = top + 34.0 + 12.0 * (n as f64);
        fr.cuboid(b, -127.0 - 20.0, -127.0 + 21.0, -128.6, -127.4, z, z + 1.2, dark);
    }
    for (z, half) in [(96.0, 26.0), (128.0, 19.0)] {
        fr.cuboid(b, -half, half, -0.8, 0.8, top + z, top + z + 1.6, dark);
        fr.cuboid(b, -0.8, 0.8, -half, half, top + z + 0.2, top + z + 1.4, dark);
    }
    // a dish that looks along the runway, and a siren
    let (x, y) = (108.0, -118.0);
    link(b, fr.at(x, y, top + 6.0), fr.at(x, y, top + 44.0), 2.4, 2.4, dark);
    let (centre, out) = (fr.at(x + 7.0, y + 3.0, top + 46.0), fr.at(x + 60.0, y + 22.0, top + 58.0));
    let axis = (out - centre).normalized();
    let across = axis.cross(Vec3::new(0.0, 1.0, 0.0)).normalized();
    let up = across.cross(axis);
    disc(b, centre, across, up, fr.at(x, y, top + 45.0), 24.0, pal.hex(0x9a988d));
    disc(b, centre - axis * 0.02, across, up, out, 24.0, pal.hex(0x6e6e66));
    link(b, centre, centre + axis * 0.16, 1.0, 2.6, dark);
    for u in [-150.0, 150.0] {
        link(b, fr.at(u, edge - 12.0, deck + 34.0), fr.at(u * 1.08, edge + 6.0, deck + 36.0), 2.0, 8.0, pal.hex(0x7c7f78));
    }
    // the lightning conductor down the back
    b.mat = MAT_PLAIN;
    w.rib(b, 1, [118.0, 119.6], [s.base, under], 1.5, [true, true, false, false], dark);
    // АЭРОДРОМ, over the front of the deck
    letters(b, fr, &[3, 14, 4, 1, 19, 4, 1, 7], 0.0, edge - 5.0, deck - 1.0, 5.6, 1.0, pal.hex(0xb7b09b));
    b.grain = was;
}

// The rail round the deck: iron pipe on posts, `half` from the middle.
fn rail(b: &mut Batch, fr: &Frame, pal: &Pal, deck: f64, half: f64) {
    let col = pal.hex(0x6f6a5f);
    let w = Walls { fr: fr, a: [-half, half], f: [-half, half] };
    b.mat = MAT_PLAIN;
    for side in 0..4 {
        for n in 0..5 {
            let u = -half + half * 0.5 * (n as f64);
            if side > 1 && (n == 0 || n == 4) {
                continue;
            }
            w.block(b, side, [u - 1.1, u + 1.1], [-1.1, 1.1], [deck, deck + 33.0], col);
        }
        let (long, drop) = if side > 1 { (half - 1.1, 0.12) } else { (half + 1.1, 0.0) };
        for z in [16.0, 32.0] {
            w.block(b, side, [-long, long], [-0.9, 0.9], [deck + z - drop, deck + z + 1.8 - drop], col);
        }
    }
}

// ---- the barracks ---------------------------------------------------------------------------------------------------------

const RISE: f64 = 19.0; // of its roof over the walls: no higher than the sign of the plain look, below what an airfield keeps free
const EAVES: f64 = 17.0;
const SHEETS: f64 = 1.5; // the roof's top over the shape it covers

// Its outside but for walls, windows and doors: a low roof of corrugated sheets, a plinth, pilasters, a slab over the door, and what hangs beside it.
pub(crate) fn barracks(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, near: bool) {
    let (hw, hd) = (s.w * 0.5, s.d * 0.5);
    let w = Walls { fr: fr, a: [s.shift - hw, s.shift + hw], f: [s.front_b - s.d, s.front_b] };
    let (am, fm) = (s.shift, s.front_b - hd);
    let (z, top) = (s.base, s.top());
    let wall = wall_colour(pal, s);
    let was = b.grain;
    let byte = weathered(pal, s, top + RISE);
    // the gables
    b.mat = MAT_PLASTER;
    b.grain = byte;
    let inner = fr.at(am, fm, top);
    for a in w.a {
        tri_pts(b, fr.at(a, w.f[0], top), fr.at(a, w.f[1], top), fr.at(a, fm, top + RISE), inner, wall);
    }
    b.grain = GRAIN_NONE;
    // the two slopes, the boards under their eaves and at their ends, and the gutters
    let at = |a: f64, v: f64, up: f64| fr.at(am + a, fm + v, top + RISE * (1.0 - v.abs() / hd) + up);
    let (long, out) = (hw + 12.0, hd + EAVES);
    let boards = pal.hex(0x726a5c);
    let tin = roompaint::tin(pal);
    for sg in [-1.0, 1.0] {
        let v = sg * out;
        let mid = fr.at(am, fm + sg * hd * 0.5, top - 20.0);
        b.mat = MAT_TILE;
        quad_pts(b, at(-long, 0.0, SHEETS), at(long, 0.0, SHEETS), at(long, v, SHEETS), at(-long, v, SHEETS), mid, pal.roofs[2]);
        b.mat = MAT_WOOD;
        let over = fr.at(am, fm + v, top + 60.0);
        quad_pts(b, at(-long, sg * (hd - 1.0), -1.5), at(long, sg * (hd - 1.0), -1.5), at(long, v, -1.5), at(-long, v, -1.5), over, boards);
        b.mat = MAT_PLAIN;
        for e in [-1.0, 1.0] {
            let a = e * long;
            // (the ends overhang too: their underside, and the board that closes them)
            quad_pts(b, at(e * (hw - 1.0), 0.0, -1.6), at(a, 0.0, -1.6), at(a, v, -1.6), at(e * (hw - 1.0), v, -1.6), fr.at(am + a, fm + v * 0.5, top + 80.0), boards);
            quad_pts(b, at(a, 0.0, -7.0), at(a, 0.0, SHEETS), at(a, v, SHEETS), at(a, v, -7.0), fr.at(am + a * 0.9, fm + v * 0.5, top), boards.scaled(0.9));
        }
        let side = if sg > 0.0 { 0 } else { 1 };
        let eaves = top - RISE * EAVES / hd;
        w.block(b, side, [am - long, am + long], [EAVES - 1.0, EAVES + 5.0], [eaves - 6.0, eaves - 1.2], tin);
        // the pipe at one end, a hand off the wall
        let u = am + sg * (hw - 17.0);
        w.rib(b, side, [u - 1.8, u + 1.8], [z + 8.0, top - 11.0], 5.2, [true, true, false, false], tin);
        let p = |du: f64, o: f64, up: f64| w.at(side, u + du, o, up);
        for (o0, o1) in [(5.2, EAVES + 3.0), (1.6, EAVES - 0.6)] {
            quad_pts(b, p(-1.8, o0, top - 11.0), p(1.8, o0, top - 11.0), p(1.8, o1, eaves - 5.5), p(-1.8, o1, eaves - 5.5), p(0.0, if o0 > 3.0 { 2.0 } else { 9.0 }, top - 9.0), tin);
        }
    }
    // the plinth in oil paint, and pilasters between the windows (civic.rs has these at 1.65, 4.5 and 7.35 of 12 cells from each end)
    b.mat = MAT_CONCRETE;
    b.grain = byte;
    let dado = pal.hex(0x918c79);
    let strip = wall.mix(pal.hex(0x8f8b7e), 0.45);
    let cell = s.w / 24.0;
    for side in 0..4 {
        let (lo, hi) = if side < 2 { (w.a[0], w.a[1]) } else { (w.f[0], w.f[1]) };
        let mid = (lo + hi) * 0.5;
        let parts = if side < 2 { [[lo - 1.6, mid - 28.0], [mid + 28.0, hi + 1.6]] } else { [[lo - 1.6, mid], [mid, hi + 1.6]] };
        for u in parts {
            b.grain = roompaint::foot_byte(z - 14.0); // (the oil paint keeps the damp behind it)
            w.rib(b, side, u, [z + 18.0, z + 39.0], 1.6, [u[0] > lo, u[1] < hi, false, true], dado);
        }
        b.grain = byte;
        let head = [z + 39.0, top - 9.0];
        w.rib(b, side, [lo - 3.0, lo + 15.0], head, 3.0, [false, true, false, false], strip);
        w.rib(b, side, [hi - 15.0, hi + 3.0], head, 3.0, [true, false, false, false], strip);
        if side < 2 {
            for at in [3.075, 5.925, 8.8] {
                for u in [lo + at * cell, hi - at * cell] {
                    w.rib(b, side, [u - 8.0, u + 8.0], head, 2.4, [true, true, false, false], strip);
                }
            }
        } else {
            w.rib(b, side, [mid - 8.0, mid + 8.0], head, 2.4, [true, true, false, false], strip);
        }
        // the cornice they carry
        w.rib(b, side, [lo - 4.0, hi + 4.0], [top - 9.0, top - 2.2], 4.0, [false, false, true, false], strip);
    }
    b.grain = GRAIN_NONE;
    // a slab over the front door on two pipes
    fr.cuboid(b, am - 62.0, am + 62.0, s.front_b, s.front_b + 52.0, z + 96.0, z + 102.0, cement(pal));
    b.mat = MAT_PLAIN;
    for u in [-56.0, 56.0] {
        link(b, fr.at(am + u, s.front_b + 46.0, z - 10.0), fr.at(am + u, s.front_b + 46.0, z + 96.0), 2.2, 2.2, steel(pal));
    }
    // two chimneys and the pipes of the washroom
    for (a, v) in [(-0.50, -0.20), (0.56, 0.16)] {
        let (a, f) = (am + a * hw, fm + v * hd);
        b.mat = MAT_BRICK;
        b.grain = roompaint::foot_byte(top - 180.0);
        fr.cuboid(b, a - 15.0, a + 15.0, f - 12.0, f + 12.0, top + 4.0, top + RISE + 32.0, roompaint::chimney(pal));
        b.grain = GRAIN_NONE;
        b.mat = MAT_CONCRETE;
        fr.cuboid(b, a - 18.0, a + 18.0, f - 15.0, f + 15.0, top + RISE + 32.0, top + RISE + 36.5, cement(pal).scaled(0.9));
    }
    if !near {
        b.grain = was;
        return;
    }
    b.mat = MAT_PLAIN;
    for (a, v) in [(0.12, -0.34), (0.17, -0.34)] {
        link(b, fr.at(am + a * hw, fm + v * hd, top + 6.0), fr.at(am + a * hw, fm + v * hd, top + RISE + 14.0), 3.0, 3.0, pal.hex(0x5f625f));
    }
    beside_the_door(b, pal, &w, am, z);
    b.grain = was;
}

// An enamel plate with the word БАЗА and a board for orders on one side of the front door, on the other the fire point: a red board with a hook, a
// spade and a bucket.
fn beside_the_door(b: &mut Batch, pal: &Pal, w: &Walls, am: f64, z: f64) {
    let f = w.f[1];
    b.mat = MAT_ENAMEL;
    w.block(b, 0, [am + 30.0, am + 53.0], [0.0, 1.2], [z + 67.5, z + 80.5], pal.hex(0x4b5348));
    letters(b, w.fr, &[15, 3, 16, 3], am + 41.5, f + 1.2, z + 66.25, 1.3, 1.0, pal.hex(0xb9b29c));
    b.mat = MAT_WOOD;
    w.block(b, 0, [am + 32.0, am + 66.0], [0.0, 1.5], [z + 42.0, z + 63.0], pal.hex(0x6b5c49));
    b.mat = MAT_PLAIN;
    for (u, y, wide, high) in [(37.0, 46.5, 7.0, 10.0), (46.5, 45.0, 7.5, 11.5), (56.0, 47.5, 6.5, 9.0)] {
        w.flat(b, 0, [am + u, am + u + wide], [z + y, z + y + high], 1.8, pal.hex(0xa59f8b));
    }
    let red = pal.hex(0x80503f);
    let iron = pal.hex(0x3b3936);
    w.block(b, 0, [am - 77.0, am - 37.0], [0.0, 1.4], [z + 44.0, z + 76.0], red);
    w.block(b, 0, [am - 79.0, am - 35.0], [0.0, 2.2], [z + 76.0, z + 78.5], red.scaled(0.8));
    // the spade and the hook: a stick each, and its iron
    for (u, long, wide) in [(-70.0, 27.0, 5.5), (-61.0, 24.0, 2.4)] {
        w.block(b, 0, [am + u - 0.6, am + u + 0.6], [1.4, 2.8], [z + 47.0, z + 47.0 + long], pal.hex(0x8a7455));
        w.block(b, 0, [am + u - wide * 0.5, am + u + wide * 0.5], [1.4, 3.2], [z + 46.0, z + 53.0], iron);
    }
    // the bucket, a cone as they are
    let p = |u: f64, o: f64, up: f64| w.at(0, am + u, o, z + up);
    let mid = p(-46.0, 5.0, 58.0);
    for k in 0..4 {
        let rim = [(-52.0, 5.6), (-46.0, 11.0), (-40.0, 5.6), (-46.0, 1.6), (-52.0, 5.6)];
        let (g, h) = (rim[k], rim[k + 1]);
        tri_pts(b, p(g.0, g.1, 64.0), p(h.0, h.1, 64.0), p(-46.0, 5.6, 48.0), mid, red.scaled(1.15));
    }
}
