// oldfurniture - the furniture of the richer look (docs/design/bleak.md): a flat of the seventies that was left in a hurry. furniture.rs asks
// here first where pal.rich; the kinds that are not here keep their shapes there.
//
// The same measures as there (u across the front, v from the back to the front, h up), the same boxes, and the same fronts, shelves and rows
// of books: loot lies where it lay. What lies ON a piece does too (spots.rs `areas`), so seats, tops, rims and mattresses are at the heights
// given there, or less than 0.5 under them, never over. A face that nobody sees is left out: the back of what stands against a wall, the
// underside near the floor. The pieces must cost no more triangles than the old ones (furnishview count).

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_ENAMEL, MAT_GLASS, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin, TWO_PI};
use worldgen::furnish::{
    Piece, ARMCHAIR, BASIN, BATH, BED, BOOKSHELF, CHAIR, COAT_STAND, COFFEE_TABLE, DESK, DRESSER, FLOOR_LAMP, FRIDGE, MIRROR, NIGHTSTAND, PICTURE, PLANT,
    RUG, SHOE_CABINET, SOFA, STOVE, TABLE, TABLE_LAMP, TOILET, TV, WARDROBE,
};
use worldgen::hash::mix;

use crate::furniture::{boards, books, cab, fronts, shelves, Book, Cab, Front, Kit, Paints};
use crate::gfx::Pal;
use crate::roomuse;
use crate::shapes::{quad_pts, tri_pts};

// The faces of a block: which of them are drawn.
const TOP: u32 = 1;
const UNDER: u32 = 2;
const FRONT: u32 = 4;
const BACK: u32 = 8;
const LEFT: u32 = 16; // towards lower u
const RIGHT: u32 = 32;
const SIDES: u32 = FRONT | BACK | LEFT | RIGHT;

type At = (f64, f64, f64); // u, v, h

// A quad (corners in cyclic order) that looks the way of `out`.
fn quad(k: &Kit, b: &mut Batch, col: Color, c: [At; 4], out: At) {
    let mid = ((c[0].0 + c[1].0 + c[2].0 + c[3].0) * 0.25, (c[0].1 + c[1].1 + c[2].1 + c[3].1) * 0.25, (c[0].2 + c[1].2 + c[2].2 + c[3].2) * 0.25);
    let inside = k.p(mid.0 - out.0, mid.1 - out.1, mid.2 - out.2);
    quad_pts(b, k.p(c[0].0, c[0].1, c[0].2), k.p(c[1].0, c[1].1, c[1].2), k.p(c[2].0, c[2].1, c[2].2), k.p(c[3].0, c[3].1, c[3].2), inside, col);
}

fn tri(k: &Kit, b: &mut Batch, col: Color, c: [At; 3], out: At) {
    let mid = ((c[0].0 + c[1].0 + c[2].0) / 3.0, (c[0].1 + c[1].1 + c[2].1) / 3.0, (c[0].2 + c[1].2 + c[2].2) / 3.0);
    let inside = k.p(mid.0 - out.0, mid.1 - out.1, mid.2 - out.2);
    tri_pts(b, k.p(c[0].0, c[0].1, c[0].2), k.p(c[1].0, c[1].1, c[1].2), k.p(c[2].0, c[2].1, c[2].2), inside, col);
}

// Both sides of a thin blade.
fn blade(k: &Kit, b: &mut Batch, col: Color, c: [At; 3], out: At) {
    tri(k, b, col, c, out);
    tri(k, b, col, c, (-out.0, -out.1, -out.2));
}

// A patch that looks to the front, at depth v.
fn patch(k: &Kit, b: &mut Batch, col: Color, u0: f64, u1: f64, v: f64, h0: f64, h1: f64) {
    quad(k, b, col, [(u0, v, h0), (u1, v, h0), (u1, v, h1), (u0, v, h1)], (0.0, 1.0, 0.0));
}

// A patch that looks to the back.
fn patch_back(k: &Kit, b: &mut Batch, col: Color, u0: f64, u1: f64, v: f64, h0: f64, h1: f64) {
    quad(k, b, col, [(u0, v, h0), (u1, v, h0), (u1, v, h1), (u0, v, h1)], (0.0, -1.0, 0.0));
}

// A level patch that looks up.
fn lies(k: &Kit, b: &mut Batch, col: Color, u0: f64, u1: f64, v0: f64, v1: f64, h: f64) {
    quad(k, b, col, [(u0, v0, h), (u1, v0, h), (u1, v1, h), (u0, v1, h)], (0.0, 0.0, 1.0));
}

// A level patch that looks down.
fn lies_under(k: &Kit, b: &mut Batch, col: Color, u0: f64, u1: f64, v0: f64, v1: f64, h: f64) {
    quad(k, b, col, [(u0, v0, h), (u1, v0, h), (u1, v1, h), (u0, v1, h)], (0.0, 0.0, -1.0));
}

// A block from the rectangle `lo` (u0, u1, v0, v1) at h0 to the rectangle `hi` at h1: it may taper and lean.
fn block(k: &Kit, b: &mut Batch, col: Color, lo: [f64; 4], h0: f64, hi: [f64; 4], h1: f64, faces: u32) {
    let p0 = (lo[0], lo[2], h0);
    let p1 = (lo[1], lo[2], h0);
    let p2 = (lo[1], lo[3], h0);
    let p3 = (lo[0], lo[3], h0);
    let q0 = (hi[0], hi[2], h1);
    let q1 = (hi[1], hi[2], h1);
    let q2 = (hi[1], hi[3], h1);
    let q3 = (hi[0], hi[3], h1);
    if faces & TOP != 0 {
        quad(k, b, col, [q0, q1, q2, q3], (0.0, 0.0, 1.0));
    }
    if faces & UNDER != 0 {
        quad(k, b, col, [p0, p1, p2, p3], (0.0, 0.0, -1.0));
    }
    if faces & FRONT != 0 {
        quad(k, b, col, [p3, p2, q2, q3], (0.0, 1.0, 0.0));
    }
    if faces & BACK != 0 {
        quad(k, b, col, [p0, p1, q1, q0], (0.0, -1.0, 0.0));
    }
    if faces & LEFT != 0 {
        quad(k, b, col, [p0, p3, q3, q0], (-1.0, 0.0, 0.0));
    }
    if faces & RIGHT != 0 {
        quad(k, b, col, [p1, p2, q2, q1], (1.0, 0.0, 0.0));
    }
}

fn slab(k: &Kit, b: &mut Batch, col: Color, u0: f64, u1: f64, v0: f64, v1: f64, h0: f64, h1: f64, faces: u32) {
    block(k, b, col, [u0, u1, v0, v1], h0, [u0, u1, v0, v1], h1, faces);
}

// A square leg from `foot` (u, v) on height h0 to `head` on h1, `thin` half as thick at the foot and `thick` at the head.
fn leg(k: &Kit, b: &mut Batch, col: Color, foot: (f64, f64), head: (f64, f64), thin: f64, thick: f64, h0: f64, h1: f64, faces: u32) {
    let lo = [foot.0 - thin, foot.0 + thin, foot.1 - thin, foot.1 + thin];
    let hi = [head.0 - thick, head.0 + thick, head.1 - thick, head.1 + thick];
    block(k, b, col, lo, h0, hi, h1, faces);
}

// The i-th point of a ring of `n` about (u, v), radius r, squeezed by sv along v.
fn ring(u: f64, v: f64, r: f64, sv: f64, n: usize, i: usize) -> (f64, f64) {
    let a = ((i % n) as f32) * TWO_PI / (n as f32);
    (u + cos(a) as f64 * r, v + sin(a) as f64 * r * sv)
}

// The wall of a round thing from radius r0 at h0 to r1 at h1, seen from outside.
fn wall(k: &Kit, b: &mut Batch, col: Color, u: f64, v: f64, r0: f64, r1: f64, h0: f64, h1: f64, sv: f64, n: usize) {
    for i in 0..n {
        let (a, c) = (ring(u, v, r0, sv, n, i), ring(u, v, r0, sv, n, i + 1));
        let (d, e) = (ring(u, v, r1, sv, n, i), ring(u, v, r1, sv, n, i + 1));
        let m = ring(0.0, 0.0, 1.0, 1.0, n * 2, i * 2 + 1);
        quad(k, b, col, [(a.0, a.1, h0), (c.0, c.1, h0), (e.0, e.1, h1), (d.0, d.1, h1)], (m.0, m.1, 0.0));
    }
}

// A level disc, n - 2 triangles.
fn disc(k: &Kit, b: &mut Batch, col: Color, u: f64, v: f64, r: f64, h: f64, sv: f64, n: usize) {
    let a = ring(u, v, r, sv, n, 0);
    for i in 1..n - 1 {
        let (c, d) = (ring(u, v, r, sv, n, i), ring(u, v, r, sv, n, i + 1));
        tri(k, b, col, [(a.0, a.1, h), (c.0, c.1, h), (d.0, d.1, h)], (0.0, 0.0, 1.0));
    }
}

fn hex(pal: &Pal, list: &[u32], at: u32) -> Color {
    pal.hex(list[(at as usize) % list.len()])
}

// The shapes of this look. False: the kind keeps its old one.
pub(crate) fn mesh(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, p: &Piece, hollow: bool) -> bool {
    match p.kind {
        SOFA => divan(k, b, c, pal, p.house, false),
        ARMCHAIR => divan(k, b, c, pal, p.house, true),
        TABLE => {
            if k.at.used == roomuse::CLASS {
                school_desk(k, b, pal, p.house);
            } else {
                table(k, b, c, pal, p.house);
            }
        }
        CHAIR => chair(k, b, c, p.house),
        BED => bed(k, b, c, pal, p.tint),
        WARDROBE if roomuse::lockers(k.at.used) => locker(k, b, c, pal, p, hollow),
        NIGHTSTAND | WARDROBE => veneer(k, b, c, p.kind, hollow),
        DRESSER => {
            veneer(k, b, c, p.kind, hollow);
            on_dresser(k, b, pal, p.house);
        }
        SHOE_CABINET => {
            veneer(k, b, c, p.kind, hollow);
            on_shoe_cabinet(k, b, c, pal, p.house);
        }
        TV => {
            veneer(k, b, c, p.kind, hollow);
            television(k, b, c, pal, p.house);
        }
        DESK => desk(k, b, c, pal, p.house),
        COFFEE_TABLE => coffee_table(k, b, c, pal, p.house),
        FRIDGE => fridge(k, b, c, pal, hollow),
        STOVE => stove(k, b, c, pal),
        BATH => bath(k, b, c, pal),
        BASIN => basin(k, b, c, pal),
        TOILET => toilet(k, b, c, pal, p.house),
        PICTURE => picture(k, b, c, pal, own_tint(p)),
        MIRROR => mirror(k, b, c, pal, p.house),
        RUG => rug(k, b, pal, p.tint),
        PLANT => plant(k, b, c, pal, p.tint),
        TABLE_LAMP => lamp(k, b, c, pal, p.house, k.h * 0.55 + 0.6),
        FLOOR_LAMP => lamp(k, b, c, pal, p.house, k.h - 10.0),
        COAT_STAND => coat_stand(k, b, c, pal, p.tint),
        BOOKSHELF => {
            if roomuse::books(k.at.used) {
                bookshelf(k, b, c, pal, p.tint);
            } else {
                shelf_unit(k, b, c, pal, p.tint);
            }
        }
        _ => return false,
    }
    true
}

// The height of a seat at u: its top runs straight from point to point of `at`, of which `parts` + 1 count.
fn seat_height(at: &[(f64, f64); 4], parts: usize, u: f64) -> f64 {
    let mut t = at[0].1;
    for q in 0..parts {
        if u >= at[q].0 - 0.001 && u <= at[q + 1].0 + 0.001 {
            t = at[q].1 + (at[q + 1].1 - at[q].1) * (u - at[q].0) / (at[q + 1].0 - at[q].0);
        }
    }
    t
}

// A fold-out divan of the seventies, or the armchair that goes with it: a low seat that has sagged, back slabs that lean, and on either side
// a thin varnished board on two uprights that go on down as the legs. Broad woven stripes, and a corner torn down to the foam.
fn divan(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, house: u32, chair: bool) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let h = k.h;
    let (cloth, side) = if chair { (c.accent, c.accent.scaled(0.82)) } else { (c.fabric, c.fabric_dark) };
    let wide = if chair { 4.4 } else { 5.0 }; // of an arm; the seat starts just inside it
    let (splay, rise) = if chair { (2.2, 1.0) } else { (1.0, 0.0) };
    // the arms
    b.mat = MAT_WOOD;
    for i in 0..2 {
        let s = if i == 0 { -1.0 } else { 1.0 };
        let (u0, u1) = if i == 0 { (-hw, -hw + wide) } else { (hw - wide, hw) };
        let (back, front) = (-hd + 1.4, hd - 0.6);
        patch(k, b, c.wood, u0, u1, front, 18.0, 19.2 + rise);
        patch_back(k, b, c.wood, u0, u1, back, 18.0, 19.2);
        quad(k, b, c.wood, [(u0, back, 19.2), (u1, back, 19.2), (u1, front, 19.2 + rise), (u0, front, 19.2 + rise)], (0.0, 0.0, 1.0));
        quad(k, b, c.wood_dark, [(u0, back, 18.0), (u0, front, 18.0), (u0, front, 19.2 + rise), (u0, back, 19.2)], (-1.0, 0.0, 0.0));
        quad(k, b, c.wood_dark, [(u1, back, 18.0), (u1, front, 18.0), (u1, front, 19.2 + rise), (u1, back, 19.2)], (1.0, 0.0, 0.0));
        let u = s * (hw - 2.3);
        leg(k, b, c.wood_dark, (s * (hw - 1.2), hd - 1.4), (u, hd - 1.4 - splay * 1.4), 0.7, 1.1, 0.0, 18.0, SIDES);
        leg(k, b, c.wood_dark, (s * (hw - 1.2), -hd + 1.4), (u, -hd + 1.4 + splay), 0.7, 1.1, 0.0, 18.0, SIDES);
    }
    // the seat: its top in facets that have given way in the middle
    b.mat = MAT_PLAIN;
    let (u0, u1) = (-hw + wide + 0.2, hw - wide - 0.2);
    let n: usize = if chair { 1 } else if k.w > 50.0 { 3 } else { 2 };
    let cw = (u1 - u0) / n as f64;
    let (vb, vf) = (-hd + 3.0, hd - 0.3);
    let parts: usize = if n == 3 { 3 } else { 2 };
    let edge = 14.38;
    let at = if n == 3 {
        [(u0, edge), (u0 + cw, 14.0), (u0 + 2.0 * cw, 14.05), (u1, edge)]
    } else {
        [(u0, edge), ((u0 + u1) * 0.5, 14.0), (u1, edge), (u1, edge)]
    };
    for i in 0..parts {
        let (ua, ta) = at[i];
        let (ub, tb) = at[i + 1];
        quad(k, b, cloth, [(ua, vb, ta), (ub, vb, tb), (ub, vf, tb), (ua, vf, ta)], (0.0, 0.0, 1.0));
        quad(k, b, side, [(ua, vf, 6.5), (ub, vf, 6.5), (ub, vf, tb), (ua, vf, ta)], (0.0, 1.0, 0.0));
    }
    quad(k, b, side, [(u0, vb, 6.5), (u0, vf, 6.5), (u0, vf, edge), (u0, vb, edge)], (-1.0, 0.0, 0.0));
    quad(k, b, side, [(u1, vb, 6.5), (u1, vf, 6.5), (u1, vf, edge), (u1, vb, edge)], (1.0, 0.0, 0.0));
    patch_back(k, b, side, u0, u1, vb, 4.0, 14.0);
    b.mat = MAT_WOOD;
    slab(k, b, c.wood_dark, u0 + 0.6, u1 - 0.6, vb + 0.4, hd - 1.4, 4.0, 6.5, FRONT | LEFT | RIGHT);
    // the back slabs
    b.mat = MAT_PLAIN;
    let (low, high) = (11.0, h);
    let (near0, far0, near1, far1) = (-hd + 4.4, -hd + 9.6, -hd + 0.4, -hd + 4.4);
    // (where the front of a slab is at a height)
    let front = |t: f64| far0 + (far1 - far0) * (t - low) / (high - low);
    for i in 0..n {
        let a = u0 + i as f64 * cw + 0.3;
        let e = u0 + (i + 1) as f64 * cw - 0.3;
        block(k, b, cloth.scaled(0.94), [a, e, near0, far0], low, [a, e, near1, far1], high, TOP | SIDES);
    }
    // stripes, woven in: on the seat and up the back
    let stripe = cloth.mix(hex(pal, &[0x8a7a52, 0x6a4038, 0x555c4c, 0x9a8a68], mix(house, 61)), 0.7);
    let stripes: usize = if chair { 2 } else { n };
    for i in 0..stripes {
        let a = if chair { u0 + (u1 - u0) * (0.16 + 0.52 * i as f64) } else { u0 + i as f64 * cw + cw * 0.3 };
        let e = if chair { a + (u1 - u0) * 0.16 } else { a + cw * 0.24 };
        let top = |u: f64| seat_height(&at, parts, u) + 0.11;
        // (split where the seat bends under it)
        let mut cut = e;
        for q in 1..parts {
            if at[q].0 > a + 0.4 && at[q].0 < e - 0.4 {
                cut = at[q].0;
            }
        }
        quad(k, b, stripe, [(a, vb, top(a)), (cut, vb, top(cut)), (cut, vf, top(cut)), (a, vf, top(a))], (0.0, 0.0, 1.0));
        if cut < e {
            quad(k, b, stripe, [(cut, vb, top(cut)), (e, vb, top(e)), (e, vf, top(e)), (cut, vf, top(cut))], (0.0, 0.0, 1.0));
        }
        quad(k, b, stripe.scaled(0.86), [(a, vf + 0.14, 6.5), (e, vf + 0.14, 6.5), (e, vf + 0.14, top(e) - 0.11), (a, vf + 0.14, top(a) - 0.11)], (0.0, 1.0, 0.0));
        let (t0, t1) = (15.0, h - 0.2);
        quad(k, b, stripe.scaled(0.94), [(a, front(t0) + 0.15, t0), (e, front(t0) + 0.15, t0), (e, front(t1) + 0.15, t1), (a, front(t1) + 0.15, t1)], (0.0, 1.0, 0.0));
    }
    // the torn corner, short of the first stripe
    let reach = (if chair { (u1 - u0) * 0.16 } else { cw * 0.3 }).min(5.3) - 0.3;
    let foam = pal.hex(0xa89a6c);
    let (end, to) = if mix(house, 62) % 2 == 0 { (u0, 1.0) } else { (u1, -1.0) };
    tri(k, b, foam, [(end, vf + 0.28, 14.2), (end + to * reach, vf + 0.28, 13.7), (end + to * 0.6, vf + 0.28, 9.6)], (0.0, 1.0, 0.0));
    let lay = |u: f64, v: f64| (u, v, seat_height(&at, parts, u) + 0.12);
    tri(k, b, foam.scaled(0.9), [lay(end, vf - 3.6), lay(end + to * (reach - 0.2), vf), lay(end, vf)], (0.0, 0.0, 1.0));
}

// A kitchen table on thin tapered legs: in most houses under an oilcloth in a faded check that hangs over the edges, in the others bare
// worn boards. An enamel plate left on it.
fn table(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, house: u32) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let top = k.h - 2.0;
    // oilcloth is for a home and a diner; elsewhere the boards are bare, and only where people ate is a plate left
    let homely = k.at.used == roomuse::HOME || k.at.used == roomuse::DINER_ROOM;
    let cloth = homely && mix(house, 31) % 5 < 3;
    b.mat = MAT_WOOD;
    for i in 0..4 {
        let su = if i % 2 == 0 { -1.0 } else { 1.0 };
        let sv = if i < 2 { -1.0 } else { 1.0 };
        leg(k, b, c.wood, (su * (hw - 2.0), sv * (hd - 2.0)), (su * (hw - 3.0), sv * (hd - 3.0)), 0.7, 1.2, 0.0, top - 1.3, SIDES);
    }
    if cloth {
        b.mat = MAT_PLAIN;
        let ground = c.linen.scaled(0.9);
        let dull = [ground, ground.mix(hex(pal, &[0x8a5c4c, 0x66765c, 0x5c6872, 0x8f7444], mix(house, 32)), 0.62)];
        const COLS: usize = 3;
        let (au, av) = (hw - 0.7, hd - 0.7);
        let cu = 2.0 * au / COLS as f64;
        for i in 0..COLS {
            for j in 0..2 {
                let u = -au + i as f64 * cu;
                let v = -av + j as f64 * av;
                lies(k, b, dull[(i + j) % 2], u, u + cu, v, v + av, top);
            }
        }
        // the hanging edge: flaring a little, lower at every other fold and lowest at the corners
        let low = |i: usize, n: usize| if i == 0 || i == n { top - 7.2 } else if i % 2 == 0 { top - 6.2 } else { top - 5.2 };
        for side in 0..2 {
            let s = if side == 0 { -1.0 } else { 1.0 };
            for i in 0..COLS {
                let (a, e) = (-au + i as f64 * cu, -au + (i + 1) as f64 * cu);
                let lo_a = if i == 0 { -hw } else { a };
                let lo_e = if i + 1 == COLS { hw } else { e };
                let col = dull[(i + side + 1) % 2].scaled(0.9);
                quad(k, b, col, [(a, s * av, top), (e, s * av, top), (lo_e, s * hd, low(i + 1, COLS)), (lo_a, s * hd, low(i, COLS))], (0.0, s, 0.3));
            }
            for j in 0..2 {
                let (a, e) = (-av + j as f64 * av, -av + (j + 1) as f64 * av);
                let lo_a = if j == 0 { -hd } else { a };
                let lo_e = if j == 1 { hd } else { e };
                let col = dull[(j + side * (COLS % 2) + 1) % 2].scaled(0.84);
                quad(k, b, col, [(s * au, a, top), (s * au, e, top), (s * hw, lo_e, low(j + 1, 2)), (s * hw, lo_a, low(j, 2))], (s, 0.0, 0.3));
            }
        }
    } else {
        // three boards of unequal wear
        let worn = [c.wood, c.wood_light, c.wood.scaled(1.12)];
        let dv = k.d / 3.0;
        for j in 0..3 {
            let v = -hd + j as f64 * dv;
            lies(k, b, worn[(j + (house % 3) as usize) % 3], -hw, hw, v, v + dv, top);
        }
        slab(k, b, c.wood_dark, -hw, hw, -hd, hd, top - 1.3, top, SIDES);
        slab(k, b, c.wood_dark, -hw + 2.6, hw - 2.6, -hd + 2.6, hd - 2.6, top - 4.2, top - 1.3, SIDES);
    }
    if !homely && k.at.used != roomuse::MESS {
        return;
    }
    // the plate: a flat bottom and a rim that rises, and a chip in the enamel
    b.mat = MAT_ENAMEL;
    let white = c.white.scaled(1.06);
    disc(k, b, white, 0.0, 0.0, 3.4, top + 0.25, 1.0, 6);
    for i in 0..6 {
        let (a, e) = (ring(0.0, 0.0, 3.4, 1.0, 6, i), ring(0.0, 0.0, 3.4, 1.0, 6, i + 1));
        let (d, f) = (ring(0.0, 0.0, 4.9, 1.0, 6, i), ring(0.0, 0.0, 4.9, 1.0, 6, i + 1));
        quad(k, b, white.scaled(0.88), [(a.0, a.1, top + 0.25), (e.0, e.1, top + 0.25), (f.0, f.1, top + 1.0), (d.0, d.1, top + 1.0)], (0.0, 0.0, 1.0));
    }
    let chip = ring(0.0, 0.0, 4.9, 1.0, 6, 1 + (house % 4) as usize);
    tri(k, b, c.black, [(chip.0, chip.1, top + 1.12), (chip.0 * 0.78 + 0.9, chip.1 * 0.78, top + 0.82), (chip.0 * 0.78 - 0.9, chip.1 * 0.78, top + 0.82)], (0.0, 0.0, 1.0));
}

// A school desk or table: a bare top scratched and inked, a rim in dull paint, a shelf for satchels under it, on legs of steel tube.
fn school_desk(k: &Kit, b: &mut Batch, pal: &Pal, house: u32) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let top = k.h - 2.0;
    let paint = hex(pal, &[0x66745f, 0x5f7072, 0x746553], mix(house, 33));
    let iron = pal.hex(0x4a4c4a);
    b.mat = MAT_PLAIN;
    for i in 0..4 {
        let su = if i % 2 == 0 { -1.0 } else { 1.0 };
        let sv = if i < 2 { -1.0 } else { 1.0 };
        leg(k, b, iron, (su * (hw - 1.6), sv * (hd - 1.6)), (su * (hw - 1.6), sv * (hd - 1.6)), 0.6, 0.6, 0.0, top - 2.2, SIDES);
    }
    slab(k, b, paint, -hw, hw, -hd, hd, top - 2.2, top, SIDES);
    slab(k, b, paint.scaled(0.75), -hw + 2.6, hw - 2.6, -hd + 1.2, hd - 4.0, top - 7.0, top - 6.0, TOP | FRONT | UNDER);
    b.mat = MAT_WOOD;
    let board = pal.hex(0x8f7a5a);
    lies(k, b, board, -hw, hw, -hd, hd, top);
    // scratches and a blot of ink, each a little over the last
    b.mat = MAT_PLAIN;
    let at = -hw + 3.0 + (mix(house, 34) % 7) as f64;
    quad(k, b, board.scaled(1.3), [(at, -hd + 3.0, top + 0.12), (at + 7.0, -1.0, top + 0.12), (at + 7.0, -0.4, top + 0.12), (at, -hd + 3.6, top + 0.12)], (0.0, 0.0, 1.0));
    lies(k, b, board.scaled(0.68), hw * 0.3, hw * 0.3 + 3.2, hd * 0.15, hd * 0.15 + 2.6, top + 0.12);
}

// A slim kitchen chair: legs a little splayed, a back of two slats that bend to it, a thin seat, with a cushion in some houses.
fn chair(k: &Kit, b: &mut Batch, c: &Paints, house: u32) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let h = k.h;
    let cushion = mix(house, 41) % 3 == 0;
    b.mat = MAT_WOOD;
    let (wood, dark) = (c.wood, c.wood_dark);
    for i in 0..2 {
        let s = if i == 0 { -1.0 } else { 1.0 };
        leg(k, b, dark, (s * (hw - 0.7), hd - 0.8), (s * (hw - 1.5), hd - 1.7), 0.5, 0.8, 0.0, 13.6, SIDES);
        leg(k, b, dark, (s * (hw - 1.2), -hd + 0.6), (s * (hw - 1.9), -hd + 1.4), 0.5, 0.7, 0.0, 13.6, SIDES);
        leg(k, b, dark, (s * (hw - 1.9), -hd + 1.4), (s * (hw - 1.4), -hd + 0.8), 0.7, 0.6, 13.6, h, SIDES);
    }
    // the seat, a little narrower at the back (things lie on all of it, at 15)
    let (f, r, vf, vb) = (hw - 0.15, hw - 0.5, hd - 0.2, -hd + 0.8);
    let (s0, s1) = if cushion { (13.2, 14.5) } else { (13.6, 15.0) };
    let base = [(-r, vb, s0), (r, vb, s0), (f, vf, s0), (-f, vf, s0)];
    let up = [(-r, vb, s1), (r, vb, s1), (f, vf, s1), (-f, vf, s1)];
    let out = [(0.0, -1.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (-1.0, 0.0, 0.0)];
    for i in 0..4 {
        let j = (i + 1) % 4;
        quad(k, b, wood.scaled(0.9), [base[i], base[j], up[j], up[i]], out[i]);
    }
    if cushion {
        b.mat = MAT_PLAIN;
        let col = if mix(house, 42) % 2 == 0 { c.fabric } else { c.accent };
        let crown = [(-r + 0.5, vb + 1.3, 15.0), (r - 0.5, vb + 1.3, 15.0), (f - 0.6, vf - 0.6, 15.0), (-f + 0.6, vf - 0.6, 15.0)];
        quad(k, b, col, crown, (0.0, 0.0, 1.0));
        for i in 0..4 {
            let j = (i + 1) % 4;
            quad(k, b, col.scaled(0.84), [up[i], up[j], crown[j], crown[i]], (out[i].0, out[i].1, 1.0));
        }
    } else {
        quad(k, b, wood, up, (0.0, 0.0, 1.0));
    }
    // the back: each slat two flat pieces that meet further back than the uprights stand
    b.mat = MAT_WOOD;
    let e = hw - 1.7;
    let (ends, middle) = (-hd + 1.15, -hd + 0.15);
    let slats: usize = if cushion { 1 } else { 2 };
    for n in 0..slats {
        let (h0, h1) = if n == 0 { (h - 5.6, h - 1.2) } else { (h - 10.4, h - 8.4) };
        for i in 0..2 {
            let u = if i == 0 { -e } else { e };
            quad(k, b, wood, [(u, ends + 0.55, h0), (0.0, middle + 0.55, h0), (0.0, middle + 0.55, h1), (u, ends + 0.55, h1)], (0.0, 1.0, 0.0));
            quad(k, b, dark, [(u, ends, h0), (0.0, middle, h0), (0.0, middle, h1), (u, ends, h1)], (0.0, -1.0, 0.0));
            if n == 0 {
                quad(k, b, wood, [(u, ends, h1), (0.0, middle, h1), (0.0, middle + 0.55, h1), (u, ends + 0.55, h1)], (0.0, 0.0, 1.0));
            }
        }
    }
}

// A bed left unmade: a narrow one is an iron bedstead, a wide one plain wood; a bare mattress in ticking, the blanket pulled half off
// over one side and a flat pillow with no case.
fn bed(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, tint: u32) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let h = k.h;
    let iron = k.w <= 40.0;
    let foot_h = h.min(if iron { 22.5 } else { 20.0 });
    let side = if mix(tint, 71) % 2 == 0 { -1.0 } else { 1.0 };
    let blanket = hex(pal, &[0x77736a, 0x6e5545, 0x60624f, 0x75503f, 0x827258], mix(tint, 72));
    let tick = pal.hex(0x6c675a);
    let (mw, vm0, vm1) = if iron { (hw - 0.9, -hd + 1.3, hd - 1.2) } else { (hw - 1.3, -hd + 1.9, hd - 1.05) };
    if iron {
        b.mat = MAT_ENAMEL;
        let paint = hex(pal, &[0x5e625a, 0x6d6a5e, 0x4f5254], mix(tint, 73));
        for i in 0..2 {
            let s = if i == 0 { -1.0 } else { 1.0 };
            let u = s * (hw - 0.7);
            slab(k, b, paint, u - 0.6, u + 0.6, -hd + 0.1, -hd + 1.2, 0.0, h, SIDES);
            slab(k, b, paint, u - 0.6, u + 0.6, hd - 1.0, hd - 0.05, 0.0, foot_h, SIDES);
        }
        slab(k, b, paint, -hw + 1.3, hw - 1.3, -hd + 0.25, -hd + 1.0, h - 1.5, h - 0.3, TOP | FRONT | BACK);
        slab(k, b, paint, -hw + 1.3, hw - 1.3, hd - 0.9, hd - 0.2, foot_h - 1.5, foot_h - 0.3, TOP | FRONT | BACK);
        for i in 0..3 {
            let u = (i as f64 - 1.0) * hw * 0.45;
            patch(k, b, paint, u - 0.35, u + 0.35, -hd + 0.6, 11.0, h - 1.5);
        }
        for i in 0..2 {
            let u = if i == 0 { -hw * 0.3 } else { hw * 0.3 };
            patch(k, b, paint, u - 0.35, u + 0.35, hd - 0.35, 11.0, foot_h - 1.5);
            patch_back(k, b, paint, u - 0.35, u + 0.35, hd - 0.75, 11.0, foot_h - 1.5);
        }
        // the angle irons of the frame
        slab(k, b, paint.scaled(0.8), -hw + 0.3, hw - 0.3, -hd + 1.2, hd - 1.15, 9.4, 11.2, LEFT | RIGHT);
    } else {
        b.mat = MAT_WOOD;
        // the headboard: its top rises to the middle
        let v1 = -hd + 1.8;
        patch_back(k, b, c.wood_dark, -hw, hw, -hd, 4.0, h - 2.5);
        tri(k, b, c.wood_dark, [(-hw, -hd, h - 2.5), (hw, -hd, h - 2.5), (0.0, -hd, h)], (0.0, -1.0, 0.0));
        patch(k, b, c.wood, -hw, hw, v1, 4.0, h - 2.5);
        tri(k, b, c.wood, [(-hw, v1, h - 2.5), (hw, v1, h - 2.5), (0.0, v1, h)], (0.0, 1.0, 0.0));
        for i in 0..2 {
            let s = if i == 0 { -1.0 } else { 1.0 };
            quad(k, b, c.wood_light, [(s * hw, -hd, h - 2.5), (0.0, -hd, h), (0.0, v1, h), (s * hw, v1, h - 2.5)], (0.0, 0.0, 1.0));
            quad(k, b, c.wood_dark, [(s * hw, -hd, 4.0), (s * hw, v1, 4.0), (s * hw, v1, h - 2.5), (s * hw, -hd, h - 2.5)], (s, 0.0, 0.0));
        }
        slab(k, b, c.wood, -hw, hw, hd - 0.95, hd, 4.0, foot_h, TOP | SIDES);
        for i in 0..2 {
            let s = if i == 0 { -1.0 } else { 1.0 };
            let outer = if i == 0 { LEFT } else { RIGHT };
            leg(k, b, c.wood_dark, (s * (hw - 1.6), -hd + 1.0), (s * (hw - 1.2), -hd + 0.9), 0.6, 0.9, 0.0, 4.0, FRONT | outer);
            leg(k, b, c.wood_dark, (s * (hw - 1.6), hd - 0.6), (s * (hw - 1.2), hd - 0.5), 0.55, 0.5, 0.0, 4.0, SIDES);
            let (u0, u1) = if i == 0 { (-hw + 0.3, -hw + 1.6) } else { (hw - 1.6, hw - 0.3) };
            slab(k, b, c.wood_dark, u0, u1, -hd + 1.8, hd - 0.95, 7.0, 11.2, TOP | outer);
        }
    }
    // the mattress and its stripes (what lies on a bed lies on 17.8: the mattress is a little under that, the blanket nearly there)
    b.mat = MAT_PLAIN;
    let top = 17.45f64.min(h - 0.6);
    let ends = if iron { FRONT } else { 0 };
    let used = c.linen.mix(pal.hex(0x857a5e), 0.45).scaled(0.88);
    slab(k, b, used, -mw, mw, vm0, vm1, 11.2, top, TOP | LEFT | RIGHT | ends);
    let stripes: usize = if iron { 2 } else { 3 };
    for i in 0..stripes {
        let u = -mw + (i as f64 + 0.5) * 2.0 * mw / stripes as f64 - 0.6;
        lies(k, b, tick, u - 1.9, u + 1.9, vm0, vm1, top + 0.11);
    }
    // the blanket: across the foot half, off the other side of the mattress and over one edge of it
    let t = top + 0.23;
    let edge = side * (mw + 0.14);
    let other = -side * mw * if mix(tint, 74) % 2 == 0 { 0.45 } else { 0.7 };
    let (near, far) = (-hd + 19.0 + (mix(tint, 75) % 5) as f64, -hd + 27.0 + (mix(tint, 76) % 7) as f64);
    let to = vm1 - 0.1;
    quad(k, b, blanket, [(edge, near, t), (other, far, t), (other * 0.8, to - 4.0, t), (edge, to, t)], (0.0, 0.0, 1.0));
    // the turned-back edge shows its other side
    quad(k, b, blanket.scaled(1.25), [(edge, near, t + 0.12), (other, far, t + 0.12), (other, far + 3.4, t + 0.12), (edge, near + 3.4, t + 0.12)], (0.0, 0.0, 1.0));
    quad(k, b, blanket.scaled(0.8), [(edge, near + 1.0, t), (edge, to, t), (side * (hw - 0.02), to - 6.0, 5.0), (side * (hw - 0.02), near + 9.0, 8.0)], (side, 0.0, 0.2));
    if iron {
        quad(k, b, blanket.scaled(0.9), [(edge, to + 0.04, t), (other * 0.8, to - 4.0, t), (other * 0.8, vm1 + 0.14, 14.0), (edge, vm1 + 0.14, 12.5)], (0.0, 1.0, 0.3));
    }
    // the pillow: flat and grey, shoved a little askew
    let stain = c.linen.mix(pal.hex(0x8a7e62), 0.4);
    let high = 19.6f64.min(h);
    let pillows: usize = if iron { 1 } else { 2 };
    for i in 0..pillows {
        let (a, e) = if iron { (-hw + 4.0, hw - 4.0) } else if i == 0 { (-hw + 4.0, -2.0) } else { (2.0, hw - 4.5) };
        let off = if i == 0 { 0.9 } else { -0.4 };
        block(k, b, stain, [a, e, -hd + 3.4 + off, -hd + 14.0 + off], top + 0.14, [a + 1.4, e - 1.4, -hd + 5.0 + off, -hd + 12.4 + off], high, TOP | FRONT | LEFT | RIGHT);
    }
}

// The veneer family: a body with thin edges under a thin top, on short tapered legs, and fronts where `fronts` has them. `hollow`: the
// carcass alone, with its shelves (add_fronts draws the fronts).
fn veneer(k: &Kit, b: &mut Batch, c: &Paints, kind: u8, hollow: bool) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let Cab { height, lid, cols: _, rows } = cab(kind, k.w, k.h);
    let under = height - 1.0; // of the thin top
    b.mat = MAT_WOOD;
    for i in 0..2 {
        let s = if i == 0 { -1.0 } else { 1.0 };
        let outer = if i == 0 { LEFT } else { RIGHT };
        leg(k, b, c.wood_dark, (s * (hw - 1.3), hd - 2.4), (s * (hw - 2.2), hd - 2.8), 0.55, 1.1, 0.0, 3.0, FRONT | outer);
        leg(k, b, c.wood_dark, (s * (hw - 1.3), -hd + 1.4), (s * (hw - 2.2), -hd + 1.8), 0.55, 1.1, 0.0, 3.0, FRONT | outer);
    }
    // the set's cabinet is dark, with lighter doors
    let (body, front) = if kind == TV { (c.wood_dark, c.wood) } else { (c.wood, c.wood_light) };
    if !hollow {
        slab(k, b, body, -hw + 0.4, hw - 0.4, -hd, hd - 1.4, 3.0, under, FRONT | LEFT | RIGHT);
    } else {
        let dim = body.scaled(0.78);
        let roof = height - lid;
        patch(k, b, dim, -hw + 1.4, hw - 1.4, -hd + 1.0, 3.0, roof);
        for i in 0..2 {
            let (u0, u1) = if i == 0 { (-hw + 0.4, -hw + 1.4) } else { (hw - 1.4, hw - 0.4) };
            slab(k, b, body, u0, u1, -hd, hd - 1.4, 3.0, under, FRONT | LEFT | RIGHT);
        }
        slab(k, b, dim, -hw + 1.4, hw - 1.4, -hd + 1.0, hd - 1.4, 3.0, 4.2, TOP | FRONT);
        // the rail over the fronts, and its underside seen from inside
        patch(k, b, body, -hw + 1.4, hw - 1.4, hd - 1.4, roof, under);
        lies_under(k, b, dim, -hw + 1.4, hw - 1.4, -hd + 1.0, hd - 1.4, roof - 0.05);
        if rows > 1 {
            let ch = (roof - 4.0) / rows as f64;
            for j in 1..rows {
                let at = 3.5 + j as f64 * ch;
                slab(k, b, body, -hw + 1.4, hw - 1.4, -hd + 1.0, hd - 1.4, at - 0.3, at + 0.3, TOP | FRONT | UNDER);
            }
        } else {
            let mut tops: Vec<f64> = Vec::new();
            boards(kind, k.w, k.h, &mut tops);
            for &s in tops.iter() {
                slab(k, b, body, -hw + 1.4, hw - 1.4, -hd + 1.0, hd - 1.8, s - 1.0, s, TOP | FRONT | UNDER);
            }
        }
    }
    // the back, in one board (seen when a car has shoved it off its wall)
    patch_back(k, b, c.wood_dark, -hw + 0.4, hw - 0.4, -hd, 3.0, height);
    // (only a high one shows the underside of its overhang)
    let below = if under > 40.0 { UNDER } else { 0 };
    slab(k, b, c.wood_dark, -hw, hw, -hd, hd, under, height, TOP | FRONT | LEFT | RIGHT | below);
    if hollow {
        return;
    }
    let mut list: Vec<Front> = Vec::new();
    fronts(kind, k.w, k.h, &mut list);
    for n in 0..list.len() {
        let f = list[n];
        let tall = f.h1 - f.h0;
        // (where add_fronts draws the shut one: its face, and the handles' places)
        patch(k, b, front, f.u0, f.u1, hd - 0.6, f.h0, f.h1);
        if f.drawer {
            let m = (f.u0 + f.u1) * 0.5;
            let at = f.h0 + tall * 0.55;
            patch(k, b, c.black, m - 2.5, m + 2.5, hd - 0.1, at, at + 1.0);
        } else {
            let (u, to) = if f.right { (f.u0 + 1.6, RIGHT) } else { (f.u1 - 2.6, LEFT) };
            let at = f.h0 + tall * 0.55;
            slab(k, b, c.black, u, u + 1.0, hd - 0.6, hd - 0.1, at, at + 4.0, FRONT | to);
        }
    }
}

// The paint of a public building's lockers: dull green or grey, the same all through it.
pub(crate) fn locker_paint(pal: &Pal, house: u32) -> Color {
    hex(pal, &[0x68755f, 0x767972, 0x5d6b64, 0x80826f], mix(house, 111))
}

// Does this locker have a door that does not shut?
pub(crate) fn ajar(p: &Piece) -> bool {
    mix(p.tint, 112) % 3 == 0
}

// How many places in a hundred of a shelf have something on them: more where somebody still fills them.
fn stock(pal: &Pal, few: u32) -> u32 {
    few + (90 - few.min(90)) * pal.upkeep as u32 / crate::upkeep::KEPT as u32
}

// A steel locker of two doors, in the box of the wardrobe it is: vents at the head of each door, and rust at the foot.
fn locker(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, p: &Piece, hollow: bool) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let Cab { height, lid, cols: _, rows: _ } = cab(WARDROBE, k.w, k.h);
    let under = height - 1.0;
    let paint = locker_paint(pal, p.house);
    let dim = paint.scaled(0.72);
    b.mat = MAT_PLAIN;
    for i in 0..2 {
        let (u0, u1) = if i == 0 { (-hw + 0.6, -hw + 2.2) } else { (hw - 2.2, hw - 0.6) };
        slab(k, b, dim, u0, u1, -hd + 1.0, hd - 2.0, 0.0, 3.0, SIDES);
    }
    if !hollow {
        slab(k, b, paint, -hw + 0.4, hw - 0.4, -hd, hd - 1.4, 3.0, under, FRONT | LEFT | RIGHT);
    } else {
        let roof = height - lid;
        patch(k, b, dim, -hw + 1.4, hw - 1.4, -hd + 1.0, 3.0, roof);
        for i in 0..2 {
            let (u0, u1) = if i == 0 { (-hw + 0.4, -hw + 1.4) } else { (hw - 1.4, hw - 0.4) };
            slab(k, b, paint, u0, u1, -hd, hd - 1.4, 3.0, under, FRONT | LEFT | RIGHT);
        }
        slab(k, b, dim, -hw + 1.4, hw - 1.4, -hd + 1.0, hd - 1.4, 3.0, 4.2, TOP | FRONT);
        patch(k, b, paint, -hw + 1.4, hw - 1.4, hd - 1.4, roof, under);
        lies_under(k, b, dim, -hw + 1.4, hw - 1.4, -hd + 1.0, hd - 1.4, roof - 0.05);
        let mut tops: Vec<f64> = Vec::new();
        boards(WARDROBE, k.w, k.h, &mut tops);
        for &s in tops.iter() {
            slab(k, b, paint, -hw + 1.4, hw - 1.4, -hd + 1.0, hd - 1.8, s - 1.0, s, TOP | FRONT | UNDER);
        }
    }
    patch_back(k, b, dim, -hw + 0.4, hw - 0.4, -hd, 3.0, height);
    slab(k, b, dim, -hw, hw, -hd, hd, under, height, TOP | FRONT | LEFT | RIGHT | UNDER);
    if hollow {
        return;
    }
    let mut list: Vec<Front> = Vec::new();
    fronts(WARDROBE, k.w, k.h, &mut list);
    let door = paint.scaled(1.1);
    let slot = pal.hex(0x31332b);
    for n in 0..list.len() {
        let f = list[n];
        let open = n == 1 && ajar(p);
        // (the one that does not shut hangs out at its free edge, and shows the dark beside it)
        let (near, far) = if f.right { (f.u1, f.u0) } else { (f.u0, f.u1) };
        let way = if near > far { -1.0 } else { 1.0 };
        let (free, v0, v1) = if open { (far - way * 2.0, hd - 1.25, hd - 0.36) } else { (far, hd - 0.6, hd - 0.6) };
        if open {
            patch(k, b, slot, f.u0, f.u1, hd - 1.3, f.h0, f.h1);
        }
        quad(k, b, door, [(near, v0, f.h0), (free, v1, f.h0), (free, v1, f.h1), (near, v0, f.h1)], (0.0, 1.0, 0.0));
        let on = |u: f64| v0 + (v1 - v0) * (u - near) / (free - near) + 0.13;
        let (a, e) = (near + way * 2.6, free - way * 2.6);
        for i in 0..2 {
            let h = f.h1 - 4.0 - i as f64 * 2.6;
            quad(k, b, slot, [(a, on(a), h), (e, on(e), h), (e, on(e), h + 0.9), (a, on(a), h + 0.9)], (0.0, 1.0, 0.0));
        }
        let u = free - way * 2.2;
        let at = f.h0 + (f.h1 - f.h0) * 0.55;
        quad(k, b, c.black, [(u - 0.5, on(u - 0.5) + 0.12, at), (u + 0.5, on(u + 0.5) + 0.12, at), (u + 0.5, on(u + 0.5) + 0.12, at + 4.0), (u - 0.5, on(u - 0.5) + 0.12, at + 4.0)], (0.0, 1.0, 0.0));
        if n == 0 && crate::upkeep::left(pal) {
            tri(k, b, pal.hex(0x6e4c32), [(a, on(a), f.h0 + 0.2), (a + way * 5.0, on(a + way * 5.0), f.h0 + 0.2), (a + way * 1.5, on(a + way * 1.5), f.h0 + 4.5)], (0.0, 1.0, 0.0));
        }
    }
}

// The vents of a locker's door as it swings (the measures are door_rust's).
pub(crate) fn vents_open(k: &Kit, b: &mut Batch, pal: &Pal, hinge: f64, side: f64, hinge_v: f64, turn: f32, len: f64, thick: f64, h1: f64) {
    let (ca, sa) = (cos(turn) as f64, sin(turn) as f64);
    let out = thick + 0.12;
    let at = |along: f64, h: f64| (hinge + side * (along * ca - out * sa), hinge_v + along * sa + out * ca, h);
    let look = (-side * sa, ca, 0.0);
    let slot = pal.hex(0x31332b);
    for i in 0..2 {
        let h = h1 - 4.0 - i as f64 * 2.6;
        quad(k, b, slot, [at(2.6, h), at(len - 2.6, h), at(len - 2.6, h + 0.9), at(2.6, h + 0.9)], look);
    }
}

// A vase of dull glass.
fn vase(k: &Kit, b: &mut Batch, col: Color, u: f64, r: f64, h0: f64, h1: f64, sides: usize) {
    b.mat = MAT_GLASS;
    let waist = h0 + (h1 - h0) * 0.6;
    wall(k, b, col, u, 0.0, r * 0.7, r, h0, waist, 1.0, sides);
    wall(k, b, col.scaled(1.1), u, 0.0, r, r * 0.55, waist, h1, 1.0, sides);
}

// A heavy glass ashtray.
fn ashtray(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, u: f64, v: f64, r: f64, h: f64) {
    b.mat = MAT_GLASS;
    let glass = pal.hex(0x72807a);
    wall(k, b, glass, u, v, r * 0.82, r, h, h + 1.0, 1.0, 6);
    disc(k, b, c.stone, u, v, r * 0.8, h + 0.55, 1.0, 6);
}

// On the dresser: folded cloth or old papers (things may lie on them, so they are always 2 high), and in some houses a glass vase.
fn on_dresser(k: &Kit, b: &mut Batch, pal: &Pal, house: u32) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let top = k.h - 4.0;
    b.mat = MAT_PLAIN;
    let papers = mix(house, 81) % 2 == 0;
    let col = if papers { pal.hex(0xa9a18a) } else { hex(pal, &[0x8f8a7c, 0x7c6a58, 0x6d7064], mix(house, 82)) };
    slab(k, b, col, hw * 0.2, hw * 0.65, -hd * 0.4, hd * 0.3, top, top + 1.88, TOP | FRONT | LEFT | RIGHT);
    // a fold, or the top sheet lying crooked
    lies(k, b, col.scaled(if papers { 1.12 } else { 0.85 }), hw * 0.24, hw * 0.52, -hd * 0.3, hd * 0.22, top + 2.0);
    if mix(house, 83) % 3 != 0 {
        vase(k, b, hex(pal, &[0x6f8078, 0x8a7a58, 0x66707a], mix(house, 84)), -hw * 0.55, 2.4, top, k.h, 4);
    }
}

fn on_shoe_cabinet(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, house: u32) {
    let hw = k.w * 0.5;
    let top = k.h - 3.0;
    match mix(house, 85) % 3 {
        0 => vase(k, b, hex(pal, &[0x6f8078, 0x8a7a58], mix(house, 86)), -hw * 0.45, 2.8, top, k.h, 6),
        1 => ashtray(k, b, c, pal, -hw * 0.45, 0.0, 2.8, top),
        _ => {}
    }
}

// A tube set of the seventies on its stand: a veneered case nearly as high as wide on four short feet, its back drawn in where the tube
// ends, the picture bulging out of a pale mask, a strip of knobs beside it and an aerial of two rods. Beside it what stands beside a
// television: a crocheted mat with a vase or a little radio, and the week's papers. Loot lies in front of it on the stand, so nothing
// here comes farther forward than 0.6.
fn television(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, house: u32) {
    let (hw, hd) = (k.w * 0.5, k.d * 0.5);
    let ahead = (0.0, 1.0, 0.0);
    let stand = 13.0;
    let (foot, top) = (stand + 1.5, k.h - 4.6);
    let shift = if mix(house, 91) % 2 == 0 { -4.6 } else { 4.6 }; // to one side, so that there is room on the other
    let (u0, u1) = (shift - 11.4, shift + 11.4);
    b.mat = MAT_WOOD;
    let case = hex(pal, &[0x6d4a30, 0x5c4333, 0x7a5a3c], mix(house, 92));
    for u in [u0 + 2.2, u1 - 2.2] {
        slab(k, b, c.black, u - 0.8, u + 0.8, -hd + 1.6, -0.9, stand, foot, SIDES);
    }
    lies_under(k, b, case.scaled(0.6), u0, u1, -hd + 2.0, 0.0, foot);
    block(k, b, case, [u0, u1, -3.6, 0.0], foot, [u0 + 0.5, u1 - 0.5, -3.6, 0.0], top, TOP | LEFT | RIGHT);
    // the back of the case, narrower and lower
    block(k, b, c.black.scaled(1.3), [u0 + 2.0, u1 - 2.0, -hd + 0.2, -3.6], foot + 0.6, [u0 + 3.0, u1 - 3.0, -hd + 1.0, -3.6], top - 1.6, TOP | BACK | LEFT | RIGHT);
    // the front: the frame of veneer about the mask and the strip of knobs
    let (s0, s1, t0, t1) = (u0 + 5.6, u1 - 1.1, foot + 1.3, top - 1.3);
    let edge = case.scaled(1.15);
    quad(k, b, edge.scaled(0.85), [(u0, 0.0, foot), (u1, 0.0, foot), (u1 - 1.1, 0.0, t0), (u0 + 1.1, 0.0, t0)], ahead);
    quad(k, b, edge, [(u0 + 1.1, 0.0, t1), (u1 - 1.1, 0.0, t1), (u1 - 0.5, 0.0, top), (u0 + 0.5, 0.0, top)], ahead);
    quad(k, b, edge, [(u0, 0.0, foot), (u0 + 1.1, 0.0, t0), (u0 + 1.1, 0.0, t1), (u0 + 0.5, 0.0, top)], ahead);
    quad(k, b, edge, [(s1, 0.0, t0), (u1, 0.0, foot), (u1 - 0.5, 0.0, top), (s1, 0.0, t1)], ahead);
    // the mask, sunk towards the glass, and the glass: eight corners, highest in the middle
    b.mat = MAT_PLAIN;
    let mask = pal.hex(0x8b8270);
    let (cu, ch) = ((s0 + s1) * 0.5, (t0 + t1) * 0.5);
    let (ru, rh) = ((s1 - s0) * 0.5, (t1 - t0) * 0.5);
    let corner = |i: usize, f: f64, v: f64| {
        // the outline of a tube: straight sides that bow a little, corners cut round
        let q = [(1.0, -0.62), (1.0, 0.62), (0.78, 1.0), (-0.78, 1.0), (-1.0, 0.62), (-1.0, -0.62), (-0.78, -1.0), (0.78, -1.0)][i % 8];
        (cu + q.0 * ru * f, v, ch + q.1 * rh * f)
    };
    let frame = |i: usize| {
        let q = [(1.0, -1.0), (1.0, 1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (-1.0, -1.0), (1.0, -1.0)][i % 8];
        (cu + q.0 * ru, 0.02, ch + q.1 * rh)
    };
    for i in 0..8 {
        let j = i + 1;
        if i % 2 == 0 {
            quad(k, b, mask.scaled(if i == 6 { 1.1 } else { 0.95 }), [frame(i), frame(j), corner(j, 0.84, -0.35), corner(i, 0.84, -0.35)], ahead);
        } else {
            tri(k, b, mask, [frame(i), corner(j, 0.84, -0.35), corner(i, 0.84, -0.35)], ahead);
        }
    }
    b.mat = MAT_GLASS;
    let glass = pal.hex(0x3d4540);
    for i in 0..8 {
        quad(k, b, glass, [corner(i, 0.84, -0.35), corner(i + 1, 0.84, -0.35), corner(i + 1, 0.52, 0.42), corner(i, 0.52, 0.42)], ahead);
        tri(k, b, glass, [corner(i, 0.52, 0.42), corner(i + 1, 0.52, 0.42), (cu, 0.58, ch)], ahead);
    }
    // the strip: two dials, a row of keys and the loudspeaker's slots
    b.mat = MAT_PLAIN;
    let (p0, p1) = (u0 + 1.1, s0);
    let pm = (p0 + p1) * 0.5;
    patch(k, b, pal.hex(0x4b463e), p0, p1, 0.03, t0, t1);
    for i in 0..2 {
        let at = t1 - 2.1 - 3.5 * i as f64;
        let mut last = ring(pm, at, 1.35, 1.0, 6, 0);
        for n in 1..7 {
            let now = ring(pm, at, 1.35, 1.0, 6, n);
            tri(k, b, c.steel.scaled(1.05 + 0.05 * (n % 3) as f32), [(pm, 0.56, at), (last.0, 0.2, last.1), (now.0, 0.2, now.1)], ahead);
            last = now;
        }
    }
    patch(k, b, c.stone, p0 + 0.7, p1 - 0.7, 0.2, t1 - 8.3, t1 - 7.5);
    for i in 0..3 {
        let at = t0 + 0.8 + 1.3 * i as f64;
        patch(k, b, c.black, p0 + 0.6, p1 - 0.6, 0.12, at, at + 0.6);
    }
    // the aerial: a foot and two rods
    b.mat = MAT_ENAMEL;
    let v = -2.4;
    slab(k, b, c.black, shift - 1.6, shift + 1.6, v - 1.0, v + 1.0, top, top + 0.9, TOP | SIDES);
    blade(k, b, c.steel, [(shift - 0.7, v, top + 0.8), (shift - 0.1, v, top + 0.8), (shift - 8.0, v - 1.4, k.h - 0.1)], ahead);
    blade(k, b, c.steel, [(shift + 0.1, v, top + 0.8), (shift + 0.7, v, top + 0.8), (shift + 6.6, v - 1.4, k.h - 0.9)], ahead);
    // what stands beside it
    b.mat = MAT_PLAIN;
    let mid = -shift.signum() * (hw - 5.6);
    let mut last = ring(mid, -3.4, 4.6, 0.62, 10, 0);
    for n in 1..11 {
        let far = if n % 2 == 0 { 4.6 } else { 3.9 };
        let now = ring(mid, -3.4, far, 0.62, 10, n);
        tri(k, b, c.linen, [(mid, -3.4, stand + 0.12), (last.0, last.1, stand + 0.12), (now.0, now.1, stand + 0.12)], (0.0, 0.0, 1.0));
        last = now;
    }
    if mix(house, 93) % 5 < 3 {
        // a vase, and what is left of the flowers
        let glaze = hex(pal, &[0x7b4a3a, 0x4f6470, 0x8a7a48], mix(house, 94));
        b.mat = MAT_ENAMEL;
        for (r0, r1, h0, h1) in [(1.0, 1.9, 0.1, 2.6), (1.9, 0.8, 2.6, 5.4), (0.8, 1.2, 5.4, 6.4)] {
            wall(k, b, glaze, mid, -3.4, r0, r1, stand + h0, stand + h1, 1.0, 7);
        }
        b.mat = MAT_PLAIN;
        let dry = pal.hex(0x6f6040);
        for (n, (du, h)) in [(-2.6, 13.0), (0.4, 15.0), (2.8, 12.2)].iter().enumerate() {
            blade(k, b, dry, [(mid - 0.25, -3.4, stand + 6.0), (mid + 0.25, -3.4, stand + 6.0), (mid + du, -3.2, stand + h)], ahead);
            blade(k, b, pal.hex([0x8a5a48, 0x927c4c, 0x7a5560][n]), [(mid + du - 1.0, -3.2, stand + h - 0.4), (mid + du + 0.8, -3.2, stand + h - 1.4), (mid + du * 1.2, -3.0, stand + h + 1.4)], ahead);
        }
    } else {
        // a transistor radio with its cloth, its dial and a strap
        b.mat = MAT_ENAMEL;
        let (r0, r1) = (mid - 4.2, mid + 4.2);
        slab(k, b, hex(pal, &[0x5d3a30, 0x6f6a58, 0x3f4a4c], mix(house, 95)), r0, r1, -5.0, -2.4, stand + 0.1, stand + 5.4, TOP | SIDES);
        patch(k, b, pal.hex(0x9a8c68), r0 + 0.5, r0 + 4.9, -2.28, stand + 0.7, stand + 4.8);
        patch(k, b, pal.hex(0xa39d88), r0 + 5.4, r1 - 0.5, -2.28, stand + 2.6, stand + 4.8);
        patch(k, b, c.black, r0 + 5.9, r0 + 7.3, -2.2, stand + 0.8, stand + 2.0);
        blade(k, b, c.steel, [(r1 - 0.6, -4.4, stand + 5.3), (r1 - 0.2, -4.4, stand + 5.3), (r1 - 0.2, -4.6, stand + 12.0)], ahead);
    }
}

// A writing desk: a thin top, two tapered legs and a set of drawers; a sheet of paper, and in some houses a small radio.
fn desk(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, house: u32) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let top = k.h - 1.5;
    b.mat = MAT_WOOD;
    slab(k, b, c.wood, -hw, hw, -hd, hd, top - 1.3, top, TOP | SIDES);
    leg(k, b, c.wood_dark, (-hw + 1.4, hd - 1.8), (-hw + 2.4, hd - 2.8), 0.6, 1.1, 0.0, top - 1.3, FRONT | LEFT | RIGHT);
    leg(k, b, c.wood_dark, (-hw + 1.4, -hd + 1.8), (-hw + 2.4, -hd + 2.8), 0.6, 1.1, 0.0, top - 1.3, FRONT | LEFT | RIGHT);
    slab(k, b, c.wood_dark, hw - 13.0, hw - 1.0, -hd + 1.0, hd - 2.0, 0.0, top - 1.3, SIDES);
    for i in 0..2 {
        let (h0, h1) = if i == 0 { (3.4, 11.0) } else { (12.0, top - 2.6) };
        patch(k, b, c.wood_light, hw - 12.2, hw - 1.8, hd - 1.85, h0, h1);
        patch(k, b, c.black, hw - 9.0, hw - 5.0, hd - 1.7, h1 - 2.4, h1 - 1.4);
    }
    b.mat = MAT_PLAIN;
    lies(k, b, c.linen.scaled(1.08), -3.6, 4.6, 0.4, hd - 3.2, top + 0.12);
    if mix(house, 87) % 2 == 0 {
        let (u0, u1, v1) = (-hw + 3.0, -hw + 11.8, -hd + 7.4);
        slab(k, b, hex(pal, &[0x6e5440, 0x8a8674, 0x5d6660], mix(house, 88)), u0, u1, -hd + 3.0, v1, top, k.h, TOP | FRONT | RIGHT);
        patch(k, b, pal.hex(0xb5a777), u0 + 1.0, u0 + 5.0, v1 + 0.12, top + 0.3, k.h - 0.3);
    }
}

// A low table with its corners cut off, on splayed legs: a shelf for papers, an ashtray.
fn coffee_table(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, house: u32) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let top = k.h - 1.2;
    let cut = 1.0; // (no more: things lie almost into the corners)
    b.mat = MAT_WOOD;
    let q = [(-hw + cut, -hd), (hw - cut, -hd), (hw, -hd + cut), (hw, hd - cut), (hw - cut, hd), (-hw + cut, hd), (-hw, hd - cut), (-hw, -hd + cut)];
    let up = (0.0, 0.0, 1.0);
    quad(k, b, c.wood, [(q[0].0, q[0].1, top), (q[1].0, q[1].1, top), (q[4].0, q[4].1, top), (q[5].0, q[5].1, top)], up);
    quad(k, b, c.wood, [(q[1].0, q[1].1, top), (q[2].0, q[2].1, top), (q[3].0, q[3].1, top), (q[4].0, q[4].1, top)], up);
    quad(k, b, c.wood, [(q[5].0, q[5].1, top), (q[6].0, q[6].1, top), (q[7].0, q[7].1, top), (q[0].0, q[0].1, top)], up);
    let out = [(0.0, -1.0, 0.0), (1.0, -1.0, 0.0), (1.0, 0.0, 0.0), (1.0, 1.0, 0.0), (0.0, 1.0, 0.0), (-1.0, 1.0, 0.0), (-1.0, 0.0, 0.0), (-1.0, -1.0, 0.0)];
    for i in 0..8 {
        let j = (i + 1) % 8;
        quad(k, b, c.wood_dark, [(q[i].0, q[i].1, top - 1.3), (q[j].0, q[j].1, top - 1.3), (q[j].0, q[j].1, top), (q[i].0, q[i].1, top)], out[i]);
    }
    for i in 0..4 {
        let su = if i % 2 == 0 { -1.0 } else { 1.0 };
        let sv = if i < 2 { -1.0 } else { 1.0 };
        leg(k, b, c.wood_dark, (su * (hw - 1.4), sv * (hd - 1.4)), (su * (hw - 3.6), sv * (hd - 3.6)), 0.55, 1.1, 0.0, top - 1.3, SIDES);
    }
    slab(k, b, c.wood_dark, -hw + 3.6, hw - 3.6, -hd + 3.6, hd - 3.6, 4.0, 4.7, TOP | FRONT | BACK);
    b.mat = MAT_PLAIN;
    lies(k, b, c.linen, -hw * 0.5, -hw * 0.12, -hd * 0.45, hd * 0.25, top + 0.14);
    lies(k, b, pal.hex(0x9a8c6e), -hw * 0.4, -hw * 0.05, -hd * 0.2, hd * 0.35, top + 0.28);
    if mix(house, 89) % 3 != 0 {
        ashtray(k, b, c, pal, hw * 0.45, 0.0, 2.0, top);
    }
}

// The enamel of a refrigerator that has yellowed.
fn yellowed(c: &Paints, pal: &Pal) -> Color {
    c.white.mix(pal.hex(0xc4b586), 0.45)
}

// The outline of the upper door (u, h), from its lower left and round: its top corners cut.
fn shoulder(e: f64, h0: f64, h1: f64) -> [(f64, f64); 6] {
    [(-e, h0), (e, h0), (e, h1 - 2.2), (e - 2.4, h1), (-e + 2.4, h1), (-e, h1 - 2.2)]
}

// How high the board may be that stands for the doors of a far refrigerator: under its shoulders.
pub(crate) fn fridge_board(h: f64) -> f64 {
    h - 3.0
}

// A refrigerator of the fifties with round shoulders, bar handles and rust at its foot. Its doors are where `fronts` has them.
fn fridge(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, hollow: bool) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let h = k.h;
    let split = h * 0.62;
    let white = yellowed(c, pal);
    let dim = white.scaled(0.9);
    b.mat = MAT_PLAIN;
    slab(k, b, c.black, -hw + 1.0, hw - 1.0, -hd, hd - 3.0, 0.0, 2.0, FRONT | LEFT | RIGHT);
    b.mat = MAT_ENAMEL;
    let (v0, v1, nose) = (-hd, hd - 2.0, hd - 3.0);
    let (sh, cut) = (h - 3.0, 2.5);
    // the shoulders and the top
    for i in 0..2 {
        let s = if i == 0 { -1.0 } else { 1.0 };
        quad(k, b, white, [(s * hw, v1, sh), (s * (hw - cut), nose, h), (s * (hw - cut), v0, h), (s * hw, v0, sh)], (s, 0.0, 1.0));
        tri(k, b, white, [(s * hw, v1, sh), (s * (hw - cut), v1, h - 1.0), (s * (hw - cut), nose, h)], (s, 1.0, 1.0));
        quad(k, b, dim, [(s * hw, v0, 2.0), (s * hw, v1, 2.0), (s * hw, v1, sh), (s * hw, v0, sh)], (s, 0.0, 0.0));
    }
    lies(k, b, white, -hw + cut, hw - cut, v0, nose, h);
    patch_back(k, b, dim, -hw, hw, v0, 2.0, sh);
    quad(k, b, dim, [(-hw, v0, sh), (hw, v0, sh), (hw - cut, v0, h), (-hw + cut, v0, h)], (0.0, -1.0, 0.0));
    quad(k, b, white, [(-hw + cut, v1, h - 1.0), (hw - cut, v1, h - 1.0), (hw - cut, nose, h), (-hw + cut, nose, h)], (0.0, 1.0, 1.0));
    if !hollow {
        // the front of the shell, round the doors
        patch(k, b, dim, -hw, hw, v1, 2.0, sh);
        quad(k, b, dim, [(-hw, v1, sh), (hw, v1, sh), (hw - cut, v1, h - 1.0), (-hw + cut, v1, h - 1.0)], (0.0, 1.0, 0.0));
    } else {
        patch(k, b, dim, -hw + 1.4, hw - 1.4, -hd + 1.0, 3.5, h - 1.0);
        for i in 0..2 {
            let s = if i == 0 { -1.0 } else { 1.0 };
            quad(k, b, white, [(s * (hw - 1.4), -hd + 1.0, 2.0), (s * (hw - 1.4), v1, 2.0), (s * (hw - 1.4), v1, h - 1.0), (s * (hw - 1.4), -hd + 1.0, h - 1.0)], (-s, 0.0, 0.0));
            patch(k, b, dim, if i == 0 { -hw } else { hw - 1.4 }, if i == 0 { -hw + 1.4 } else { hw }, v1, 2.0, sh);
        }
        quad(k, b, dim, [(-hw + 1.4, v1, sh), (hw - 1.4, v1, sh), (hw - cut, v1, h - 1.0), (-hw + cut, v1, h - 1.0)], (0.0, 1.0, 0.0));
        lies_under(k, b, dim, -hw + 1.4, hw - 1.4, -hd + 1.0, v1, h - 1.0);
        slab(k, b, dim, -hw + 1.4, hw - 1.4, -hd + 1.0, hd - 2.0, 2.0, 3.5, TOP | FRONT);
        let mut tops: Vec<f64> = Vec::new();
        boards(FRIDGE, k.w, h, &mut tops);
        for i in 0..tops.len() {
            let col = if i == 2 { white } else { c.steel };
            slab(k, b, col, -hw + 1.4, hw - 1.4, -hd + 1.0, hd - 2.4, tops[i] - 1.0, tops[i], TOP | FRONT | UNDER);
        }
        return;
    }
    // the doors, where add_fronts draws them shut: the upper one round-shouldered too
    let door = door_white(c, pal);
    slab(k, b, door, -hw + 0.3, hw - 0.3, v1, hd - 0.5, 2.5, split - 0.4, TOP | FRONT | LEFT | RIGHT);
    let q = shoulder(hw - 0.3, split + 0.4, h - 1.2);
    let v = hd - 0.5;
    let ahead = (0.0, 1.0, 0.0);
    quad(k, b, door, [(q[0].0, v, q[0].1), (q[1].0, v, q[1].1), (q[2].0, v, q[2].1), (q[5].0, v, q[5].1)], ahead);
    quad(k, b, door, [(q[5].0, v, q[5].1), (q[2].0, v, q[2].1), (q[3].0, v, q[3].1), (q[4].0, v, q[4].1)], ahead);
    let out = [(1.0, 0.0, 0.0), (1.0, 0.0, 1.0), (0.0, 0.0, 1.0), (-1.0, 0.0, 1.0), (-1.0, 0.0, 0.0)];
    for i in 0..5 {
        let (a, e) = (q[i + 1], q[(i + 2) % 6]);
        quad(k, b, door.scaled(0.9), [(a.0, v1, a.1), (e.0, v1, e.1), (e.0, v, e.1), (a.0, v, a.1)], out[i]);
    }
    let handle = c.steel.scaled(1.12);
    slab(k, b, handle, -hw + 2.0, -hw + 3.4, v, hd, split - 15.4, split - 2.9, FRONT | LEFT | RIGHT);
    slab(k, b, handle, -hw + 2.0, -hw + 3.4, v, hd, split + 2.9, split + 12.9, FRONT | LEFT | RIGHT);
    b.mat = MAT_PLAIN;
    door_rust(k, b, pal, hw - 0.3, -1.0, hd - 1.5, 0.0, 2.0 * hw - 0.6, 2.5);
}

// The refrigerator's doors: its yellowed enamel.
pub(crate) fn door_white(c: &Paints, pal: &Pal) -> Color {
    c.white.mix(yellowed(c, pal), 0.7)
}

// Rust coming up from the foot of the lower door, as far as it has swung (the measures are upper_door's).
pub(crate) fn door_rust(k: &Kit, b: &mut Batch, pal: &Pal, hinge: f64, side: f64, hinge_v: f64, turn: f32, len: f64, h0: f64) {
    let (ca, sa) = (cos(turn) as f64, sin(turn) as f64);
    let at = |along: f64, h: f64| (hinge + side * (along * ca - 1.12 * sa), hinge_v + along * sa + 1.12 * ca, h);
    let look = (-side * sa, ca, 0.0);
    let rust = pal.hex(0x86603f);
    quad(k, b, rust, [at(7.7, h0), at(0.3, h0), at(0.3, h0 + 5.0), at(3.1, h0 + 2.1)], look);
    tri(k, b, rust.scaled(0.8), [at(len - 2.7, h0), at(len - 7.2, h0), at(len - 4.3, h0 + 1.9)], look);
}

// The upper door of the refrigerator as it swings: add_fronts's door with the corners cut. `hinge` and `hinge_v` are where it turns,
// `side` which way along u it goes from there, `turn` how far it is open.
pub(crate) fn upper_door(k: &Kit, b: &mut Batch, col: Color, hinge: f64, side: f64, hinge_v: f64, turn: f32, len: f64, h0: f64, h1: f64) {
    let (ca, sa) = (cos(turn) as f64, sin(turn) as f64);
    let at = |along: f64, out: f64, h: f64| (hinge + side * (along * ca - out * sa), hinge_v + along * sa + out * ca, h);
    // (the same outline as the shut one, measured along the door from its hinge)
    let q = shoulder(len * 0.5, h0, h1 - 0.7);
    let face = |i: usize, out: f64| at(q[i].0 + len * 0.5, out, q[i].1);
    for layer in 0..2 {
        let (out, way) = if layer == 0 { (0.0, -1.0) } else { (1.0, 1.0) };
        let look = (-side * sa * way, ca * way, 0.0);
        quad(k, b, col, [face(0, out), face(1, out), face(2, out), face(5, out)], look);
        quad(k, b, col, [face(5, out), face(2, out), face(3, out), face(4, out)], look);
    }
    let mid = at(len * 0.5, 0.5, (h0 + h1) * 0.5);
    for i in 0..6 {
        let j = (i + 1) % 6;
        let c = [face(i, 0.0), face(j, 0.0), face(j, 1.0), face(i, 1.0)];
        let m = ((c[0].0 + c[2].0) * 0.5 - mid.0, (c[0].1 + c[2].1) * 0.5 - mid.1, (c[0].2 + c[2].2) * 0.5 - mid.2);
        quad(k, b, col.scaled(0.9), c, m);
    }
}

// An enamelled gas cooker: four burners with crossed grates, the knobs on a slanted panel, a small window in the oven, chips at the edges.
fn stove(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let top = k.h - 0.9;
    let (fv, tv, low) = (hd - 1.2, hd - 3.6, top - 6.0);
    b.mat = MAT_ENAMEL;
    let white = c.white.mix(pal.hex(0xbfb394), 0.3);
    patch(k, b, white, -hw, hw, fv, 0.0, low);
    lies(k, b, white, -hw, hw, -hd, tv, top);
    quad(k, b, white.scaled(0.9), [(-hw, fv, low), (hw, fv, low), (hw, tv, top), (-hw, tv, top)], (0.0, 1.0, 0.5));
    for i in 0..2 {
        let s = if i == 0 { -1.0 } else { 1.0 };
        quad(k, b, white.scaled(0.94), [(s * hw, -hd, 0.0), (s * hw, fv, 0.0), (s * hw, fv, low), (s * hw, -hd, low)], (s, 0.0, 0.0));
        quad(k, b, white.scaled(0.94), [(s * hw, -hd, low), (s * hw, fv, low), (s * hw, tv, top), (s * hw, -hd, top)], (s, 0.0, 0.0));
    }
    patch_back(k, b, white.scaled(0.9), -hw, hw, -hd, 0.0, top);
    // a low upstand at the back
    slab(k, b, white, -hw, hw, -hd, -hd + 1.0, top, k.h, TOP | FRONT);
    // the knobs on the panel
    b.mat = MAT_PLAIN;
    for i in 0..4 {
        let u = -hw + 3.0 + i as f64 * (k.w - 6.0) / 3.0;
        let v = |h: f64| fv + (tv - fv) * (h - low) / (top - low) + 0.2;
        let m = low + 3.0;
        quad(k, b, c.black, [(u - 1.0, v(m), m), (u, v(m - 1.2), m - 1.2), (u + 1.0, v(m), m), (u, v(m + 1.2), m + 1.2)], (0.0, 1.0, 0.3));
    }
    // the oven door
    patch(k, b, c.stone, -hw + 4.6, hw - 4.6, fv + 0.12, 8.4, 16.2);
    b.mat = MAT_GLASS;
    patch(k, b, c.black, -hw + 5.6, hw - 5.6, fv + 0.25, 9.4, 15.2);
    b.mat = MAT_ENAMEL;
    slab(k, b, c.steel, -hw + 3.0, hw - 3.0, fv, hd, 18.4, 19.6, TOP | FRONT);
    b.mat = MAT_PLAIN;
    patch(k, b, c.stone, -hw + 0.8, hw - 0.8, fv + 0.12, 4.4, 4.9);
    // burners and grates
    for i in 0..2 {
        let u = if i == 0 { -k.w * 0.24 } else { k.w * 0.24 };
        for j in 0..2 {
            let v = if j == 0 { -k.d * 0.24 } else { k.d * 0.1 };
            lies(k, b, c.stone, u - 2.0, u + 2.0, v - 2.0, v + 2.0, top + 0.15);
            slab(k, b, c.black, u - 3.9, u + 3.9, v - 0.45, v + 0.45, k.h - 0.45, k.h, TOP | FRONT | BACK);
            slab(k, b, c.black, u - 0.45, u + 0.45, v - 3.6, v + 3.6, k.h - 0.45, k.h, TOP | LEFT | RIGHT);
        }
    }
    // chips down to the iron
    let chip = c.black.mix(pal.hex(0x6e4a30), 0.5);
    let ahead = (0.0, 1.0, 0.0);
    tri(k, b, chip, [(-hw, fv + 0.14, low), (-hw + 3.0, fv + 0.14, low), (-hw, fv + 0.14, low - 2.6)], ahead);
    tri(k, b, chip, [(hw, fv + 0.14, 0.4), (hw - 3.4, fv + 0.14, 0.4), (hw, fv + 0.14, 2.6)], ahead);
    tri(k, b, chip, [(hw, tv - 3.0, top + 0.12), (hw - 1.8, tv - 0.4, top + 0.12), (hw, tv, top + 0.12)], (0.0, 0.0, 1.0));
}

// A cast-iron bath on four feet, its ends cut off at the corners; empty, with a rusty run under the tap.
fn bath(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let rim = k.h - 3.0;
    let cut = 3.2;
    b.mat = MAT_ENAMEL;
    let white = c.white.mix(pal.hex(0xb9ae92), 0.25);
    let skirt = white.scaled(0.86);
    let o = [(-hw + cut, -hd), (hw - cut, -hd), (hw, -hd + cut), (hw, hd - cut), (hw - cut, hd), (-hw + cut, hd), (-hw, hd - cut), (-hw, -hd + cut)];
    let (su, sv) = ((hw - 3.0) / hw, (hd - 3.4) / hd);
    let out = [(0.0, -1.0, 0.0), (1.0, -1.0, 0.0), (1.0, 0.0, 0.0), (1.0, 1.0, 0.0), (0.0, 1.0, 0.0), (-1.0, 1.0, 0.0), (-1.0, 0.0, 0.0), (-1.0, -1.0, 0.0)];
    for i in 0..8 {
        let j = (i + 1) % 8;
        quad(k, b, skirt, [(o[i].0 * su, o[i].1 * sv, 3.6), (o[j].0 * su, o[j].1 * sv, 3.6), (o[j].0, o[j].1, rim), (o[i].0, o[i].1, rim)], out[i]);
    }
    let n = [(-hw + 4.0, -hd + 4.0), (hw - 4.0, -hd + 4.0), (hw - 4.0, hd - 4.0), (-hw + 4.0, hd - 4.0)];
    let f = [(-hw + 6.5, -hd + 5.5), (hw - 6.5, -hd + 5.5), (hw - 6.5, hd - 5.5), (-hw + 6.5, hd - 5.5)];
    for i in 0..4 {
        let j = (i + 1) % 4;
        let (a, e) = (o[2 * i], o[2 * i + 1]);
        quad(k, b, white, [(a.0, a.1, rim), (e.0, e.1, rim), (n[j].0, n[j].1, rim), (n[i].0, n[i].1, rim)], (0.0, 0.0, 1.0));
        let t = o[(2 * i + 2) % 8];
        tri(k, b, white, [(e.0, e.1, rim), (t.0, t.1, rim), (n[j].0, n[j].1, rim)], (0.0, 0.0, 1.0));
        // the inside: each wall looks to the middle
        let m = (-(n[i].0 + n[j].0), -(n[i].1 + n[j].1), 1.0);
        quad(k, b, white.scaled(0.9), [(n[i].0, n[i].1, rim), (n[j].0, n[j].1, rim), (f[j].0, f[j].1, 6.0), (f[i].0, f[i].1, 6.0)], m);
    }
    lies(k, b, white.scaled(0.8), f[0].0, f[1].0, f[0].1, f[2].1, 6.0);
    // the feet: claws worn to a wedge
    b.mat = MAT_PLAIN;
    let iron = c.stone.scaled(0.8);
    for i in 0..4 {
        let s = if i % 2 == 0 { -1.0 } else { 1.0 };
        let t = if i < 2 { -1.0 } else { 1.0 };
        let (u, v) = (s * (hw - 6.5), t * (hd - 2.6));
        tri(k, b, iron, [(u - 2.2, v - t * 1.6, 4.6), (u + 2.2, v - t * 1.6, 4.6), (u + s * 1.2, v, 0.0)], (0.0, t, 0.0));
        tri(k, b, iron.scaled(0.85), [(u + s * 2.2, v - t * 1.6, 4.6), (u + s * 0.4, v - t * 4.0, 4.6), (u + s * 1.2, v, 0.0)], (s, 0.0, 0.0));
    }
    // the rust run down the end under the tap and along to the plug hole
    let rust = pal.hex(0x8a6540);
    let slope = |h: f64| -hw + 4.0 + 2.5 * (rim - h) / (rim - 6.0);
    quad(k, b, rust, [(slope(14.4) + 0.14, -0.5, 14.4), (slope(14.4) + 0.14, 0.5, 14.4), (slope(6.2) + 0.14, 1.5, 6.2), (slope(6.2) + 0.14, -1.2, 6.2)], (1.0, 0.0, 0.0));
    lies(k, b, rust, f[0].0 + 0.1, -hw + 9.6, -1.2, 1.5, 6.14);
    lies(k, b, c.black, -hw + 9.6, -hw + 12.0, -1.25, 1.25, 6.14);
    b.mat = MAT_ENAMEL;
    slab(k, b, c.steel, -hw + 1.0, -hw + 2.8, -0.9, 0.9, rim, k.h, TOP | FRONT | BACK | RIGHT);
    slab(k, b, c.steel, -hw + 2.8, -hw + 6.5, -0.7, 0.7, k.h - 1.3, k.h - 0.2, TOP | FRONT | BACK);
}

// A wash basin on two brackets with its waste pipe below, empty.
fn basin(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let rim = k.h - 5.0;
    let low = rim - 6.0;
    b.mat = MAT_ENAMEL;
    let white = c.white.mix(pal.hex(0xb9ae92), 0.25);
    let under = white.scaled(0.88);
    quad(k, b, under, [(-hw + 2.6, hd - 3.0, low), (hw - 2.6, hd - 3.0, low), (hw, hd, rim), (-hw, hd, rim)], (0.0, 1.0, -0.5));
    for i in 0..2 {
        let s = if i == 0 { -1.0 } else { 1.0 };
        quad(k, b, under.scaled(0.94), [(s * (hw - 2.6), -hd, low), (s * (hw - 2.6), hd - 3.0, low), (s * hw, hd, rim), (s * hw, -hd, rim)], (s, 0.0, -0.3));
    }
    let n = [(-hw + 2.6, -hd + 5.0), (hw - 2.6, -hd + 5.0), (hw - 2.6, hd - 2.0), (-hw + 2.6, hd - 2.0)];
    lies(k, b, white, -hw, hw, -hd, -hd + 5.0, rim);
    quad(k, b, white, [(n[3].0, n[3].1, rim), (n[2].0, n[2].1, rim), (hw, hd, rim), (-hw, hd, rim)], (0.0, 0.0, 1.0));
    quad(k, b, white, [(-hw, -hd + 5.0, rim), (n[0].0, n[0].1, rim), (n[3].0, n[3].1, rim), (-hw, hd, rim)], (0.0, 0.0, 1.0));
    quad(k, b, white, [(n[1].0, n[1].1, rim), (hw, -hd + 5.0, rim), (hw, hd, rim), (n[2].0, n[2].1, rim)], (0.0, 0.0, 1.0));
    let f = [(-hw + 4.6, -hd + 6.0), (hw - 4.6, -hd + 6.0), (hw - 4.6, hd - 4.0), (-hw + 4.6, hd - 4.0)];
    for i in 0..4 {
        let j = (i + 1) % 4;
        let m = (-(n[i].0 + n[j].0), -(n[i].1 + n[j].1), 1.0);
        quad(k, b, white.scaled(0.9), [(n[i].0, n[i].1, rim), (n[j].0, n[j].1, rim), (f[j].0, f[j].1, rim - 4.6), (f[i].0, f[i].1, rim - 4.6)], m);
    }
    lies(k, b, white.scaled(0.8), f[0].0, f[1].0, f[0].1, f[2].1, rim - 4.6);
    b.mat = MAT_PLAIN;
    lies(k, b, pal.hex(0x8a6540), -1.6, 1.6, f[0].1 + 0.3, 1.2, rim - 4.48);
    lies(k, b, c.black, -1.0, 1.0, -0.8, 1.0, rim - 4.34);
    // the pipe: down, a bottle trap, and back into the wall
    b.mat = MAT_ENAMEL;
    let pipe = c.steel.scaled(0.86);
    slab(k, b, pipe, -0.8, 0.8, -hd + 3.0, -hd + 4.6, 6.0, low, FRONT | LEFT | RIGHT);
    slab(k, b, pipe.scaled(0.85), -1.6, 1.6, -hd + 2.2, -hd + 5.4, 9.5, 13.0, TOP | FRONT | LEFT | RIGHT);
    slab(k, b, pipe, -0.8, 0.8, -hd, -hd + 3.0, 6.0, 7.6, TOP | LEFT | RIGHT);
    for i in 0..2 {
        let u = if i == 0 { -hw + 4.0 } else { hw - 4.0 };
        blade(k, b, c.stone, [(u, -hd, low), (u, -hd, low - 7.0), (u, -hd + 7.5, low)], (1.0, 0.0, 0.0));
    }
    slab(k, b, c.steel, -0.9, 0.9, -hd + 1.5, -hd + 3.3, rim, k.h - 0.2, SIDES);
    slab(k, b, c.steel, -0.9, 0.9, -hd + 3.3, -hd + 7.0, k.h - 1.4, k.h, TOP | FRONT | LEFT | RIGHT);
}

// A plain closet: its lid stands up against the cistern, or seat and lid are gone.
fn toilet(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, house: u32) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let h = k.h;
    b.mat = MAT_ENAMEL;
    let white = c.white.mix(pal.hex(0xb9ae92), 0.25);
    slab(k, b, white.scaled(0.94), -hw + 1.0, hw - 1.0, -hd, -hd + 6.5, 10.0, h - 1.5, FRONT | LEFT | RIGHT | UNDER);
    slab(k, b, white, -hw + 0.5, hw - 0.5, -hd, -hd + 7.0, h - 1.5, h, TOP | FRONT | LEFT | RIGHT);
    patch_back(k, b, white.scaled(0.9), -hw + 1.0, hw - 1.0, -hd, 10.0, h);
    let r = (k.w * 0.42).min((k.d - 7.0) * 0.5);
    let v = hd - r * 1.2;
    // the outlet to the wall; the foot, long and narrow under the back of the bowl; the bowl, that leans out over it to the front
    slab(k, b, white.scaled(0.86), -2.2, 2.2, -hd, v - r * 0.5, 6.0, 9.5, TOP | LEFT | RIGHT);
    let rings = [(v - r * 0.34, r * 0.56, r * 0.98, 0.0), (v - r * 0.3, r * 0.44, r * 0.76, 5.0), (v, r, r * 1.2, 12.6)];
    for n in 0..2 {
        let (lo, hi) = (rings[n], rings[n + 1]);
        for i in 0..8 {
            let (a, e) = (ring(0.0, lo.0, lo.1, lo.2 / lo.1, 8, i), ring(0.0, lo.0, lo.1, lo.2 / lo.1, 8, i + 1));
            let (d, f) = (ring(0.0, hi.0, hi.1, hi.2 / hi.1, 8, i), ring(0.0, hi.0, hi.1, hi.2 / hi.1, 8, i + 1));
            let m = ring(0.0, 0.0, 1.0, 1.0, 16, i * 2 + 1);
            quad(k, b, white.scaled(if n == 0 { 0.88 } else { 0.94 }), [(a.0, a.1, lo.3), (e.0, e.1, lo.3), (f.0, f.1, hi.3), (d.0, d.1, hi.3)], (m.0, m.1, 0.0));
        }
    }
    // in two houses of three the seat is down on the rim and its lid stands against the cistern
    let seat = mix(house, 51) % 3 != 0;
    let seat_col = if mix(house, 52) % 2 == 0 { pal.hex(0x5d4a3a) } else { c.linen.scaled(0.86) };
    let rim = if seat { seat_col } else { white };
    for i in 0..8 {
        let (a, e) = (ring(0.0, v, r, 1.2, 8, i), ring(0.0, v, r, 1.2, 8, i + 1));
        let (d, f) = (ring(0.0, v, r * 0.74, 1.2, 8, i), ring(0.0, v, r * 0.74, 1.2, 8, i + 1));
        let (g, j) = (ring(0.0, v, r * 0.4, 1.2, 8, i), ring(0.0, v, r * 0.4, 1.2, 8, i + 1));
        quad(k, b, rim, [(a.0, a.1, 12.6), (e.0, e.1, 12.6), (f.0, f.1, 12.6), (d.0, d.1, 12.6)], (0.0, 0.0, 1.0));
        let m = (-(d.0 + f.0), v * 2.0 - d.1 - f.1, 4.0);
        quad(k, b, white.scaled(0.82), [(d.0, d.1, 12.6), (f.0, f.1, 12.6), (j.0, j.1, 8.0), (g.0, g.1, 8.0)], m);
    }
    b.mat = MAT_PLAIN;
    disc(k, b, pal.hex(0x6e6248), 0.0, v, r * 0.4, 8.0, 1.2, 8);
    // the handle of the flush, at the side
    let side = hw - 0.88;
    quad(k, b, c.steel, [(side, -hd + 2.4, h - 5.0), (side, -hd + 5.4, h - 5.0), (side, -hd + 5.4, h - 3.8), (side, -hd + 2.4, h - 3.8)], (1.0, 0.0, 0.0));
    let back = -hd + 7.15;
    if seat {
        b.mat = MAT_ENAMEL;
        let (mid, half) = (12.9 + (h - 13.2) * 0.5, (h - 13.2) * 0.5);
        let at = |i: usize| {
            let p = ring(0.0, 0.0, 1.0, 1.0, 8, i);
            (p.0 * r * 0.94, back + 0.35 - 0.35 * p.1, mid + p.1 * half)
        };
        for i in 1..7 {
            tri(k, b, seat_col.scaled(0.9), [at(0), at(i), at(i + 1)], (0.0, 1.0, 0.0));
        }
    } else {
        // two rusty hinge stubs where it was
        for i in 0..2 {
            let u = if i == 0 { -2.6 } else { 2.6 };
            lies(k, b, pal.hex(0x86603f), u - 0.6, u + 0.6, back - 0.1, back + 1.2, 12.74);
        }
    }
}

// The pictures of a room share one tint, so where they hang tells them apart: two on one wall are at least 90 from each other (furnish.rs). A look
// that was chosen by hand, 0 to 7, stays.
fn own_tint(p: &Piece) -> u32 {
    if p.tint < 8 {
        return p.tint;
    }
    mix(p.tint, ((p.x + p.y + 40000.0) / 90.0) as u32 * 4 + p.turn as u32)
}

// Something on the wall that was theirs: the eight hand-picked looks and a run of local prints.
fn picture(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, tint: u32) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let h = k.h;
    // by the tint itself, so that the eight looks one can choose by hand are the eight sorts
    let sort = tint % 8;
    // some hang crooked, one sort always: turned about the middle, and drawn smaller so that it stays in the box
    let mut lean: f64 = if sort == 7 { 0.11 } else if mix(tint, 22) % 5 == 0 { 0.05 } else { 0.0 };
    if mix(tint, 23) % 2 == 0 {
        lean = -lean;
    }
    let shrink = if lean != 0.0 { if sort == 7 { 0.82 } else { 0.9 } } else { 1.0 };
    let (ca, sa) = (cos(lean as f32) as f64, sin(lean as f32) as f64);
    let t = |u: f64, y: f64, v: f64| (shrink * (u * ca - (y - h * 0.5) * sa), v, h * 0.5 + shrink * (u * sa + (y - h * 0.5) * ca));
    let ahead = (0.0, 1.0, 0.0);
    let flat = |b: &mut Batch, col: Color, q: [(f64, f64); 4], v: f64| quad(k, b, col, [t(q[0].0, q[0].1, v), t(q[1].0, q[1].1, v), t(q[2].0, q[2].1, v), t(q[3].0, q[3].1, v)], ahead);
    let tip = |b: &mut Batch, col: Color, q: [(f64, f64); 3], v: f64| tri(k, b, col, [t(q[0].0, q[0].1, v), t(q[1].0, q[1].1, v), t(q[2].0, q[2].1, v)], ahead);
    let rect = |u0: f64, u1: f64, h0: f64, h1: f64| [(u0, h0), (u1, h0), (u1, h1), (u0, h1)];
    // the layers, from the back of the frame to its front
    let (z0, z1, z2, z3, z4) = (-hd + 0.7, -hd + 0.84, -hd + 0.98, -hd + 1.12, -hd + 1.26);
    // a frame: its face, and the edges one can see (top and sides), `e` half as wide as it
    let frame = |b: &mut Batch, col: Color, e: f64| {
        flat(b, col, rect(-e, e, 0.0, h), z0);
        quad(k, b, col.scaled(1.2), [t(-e, h, -hd), t(e, h, -hd), t(e, h, z0), t(-e, h, z0)], (0.0, 0.0, 1.0));
        quad(k, b, col, [t(-e, 0.0, -hd), t(-e, h, -hd), t(-e, h, z0), t(-e, 0.0, z0)], (-1.0, 0.0, 0.0));
        quad(k, b, col, [t(e, 0.0, -hd), t(e, h, -hd), t(e, h, z0), t(e, 0.0, z0)], (1.0, 0.0, 0.0));
    };
    let (iu, i0, i1) = (hw - 1.4, 1.4, h - 1.4);
    let pick = tint % 20;
    if pick >= 8 {
        b.mat = MAT_WOOD;
        frame(b, c.wood_dark, hw);
        b.mat = MAT_PLAIN;
        let at = |x, y, d| {
            let (u, v, z) = t(x, y, d);
            k.p(u, v, z)
        };
        crate::wallart::print(b, pal, pick - 8, at(-iu, i0, z1), at(iu, i0, z1), at(-iu, i1, z1), at(-iu, i0, z1 + 1.0));
        return;
    }
    match sort {
        // a landscape whose colours have gone
        0 | 7 => {
            b.mat = MAT_WOOD;
            frame(b, c.wood_dark, hw);
            b.mat = MAT_PLAIN;
            flat(b, hex(pal, &[0x9aa09a, 0xa8a290, 0x96999c], mix(tint, 1)), rect(-iu, iu, i0, i1), z1);
            let hill = hex(pal, &[0x6f745c, 0x7d705a, 0x66706c], mix(tint, 2));
            let peak = -hw * 0.3 + (mix(tint, 3) % 100) as f64 * 0.006 * hw;
            tip(b, hill, [(-iu, i0), (iu * 0.45, i0), (peak, h * 0.7)], z2);
            tip(b, hill.scaled(0.82), [(-hw * 0.15, i0), (iu, i0), (hw * 0.45, h * 0.52)], z3);
            flat(b, hex(pal, &[0x8a7e56, 0x77745a], mix(tint, 4)), [(-iu, i0), (iu, i0), (iu, h * 0.24), (-iu, h * 0.3)], z4);
        }
        // somebody's old father or mother, in the dark
        1 => {
            b.mat = MAT_WOOD;
            let half = hw.min(h * 0.62);
            frame(b, c.wood.scaled(0.9), half);
            b.mat = MAT_PLAIN;
            let inner = half - 1.4;
            flat(b, pal.hex(0x3d382f), rect(-inner, inner, i0, i1), z1);
            let old = mix(tint, 5) % 2 == 0;
            let coat = hex(pal, &[0x211f1d, 0x3a2f2c, 0x2c3032], mix(tint, 6));
            let skin = pal.hex(0x9c8068);
            flat(b, coat, [(-inner * 0.8, i0), (inner * 0.8, i0), (inner * 0.42, h * 0.42), (-inner * 0.42, h * 0.42)], z2);
            let (fw, chin, brow) = (half * 0.3, h * 0.36, h * 0.7);
            flat(b, skin, [(-fw * 0.6, chin), (fw * 0.6, chin), (fw, brow), (-fw, brow)], z3);
            if old {
                // white hair and a moustache
                tip(b, pal.hex(0x8d897d), [(-fw * 1.1, brow - 0.5), (fw * 1.1, brow - 0.5), (0.3, brow + h * 0.11)], z4);
                tip(b, pal.hex(0x6c665b), [(-fw * 0.7, chin + h * 0.08), (fw * 0.7, chin + h * 0.08), (0.0, chin + h * 0.15)], z4);
            } else {
                // a headscarf
                let scarf = hex(pal, &[0x7a5348, 0x8b877a, 0x5a6254], mix(tint, 7));
                tip(b, scarf, [(-fw * 1.25, h * 0.62), (fw * 1.25, h * 0.62), (0.0, h * 0.82)], z4);
                tip(b, scarf.scaled(0.8), [(-fw * 0.9, chin), (fw * 0.9, chin), (0.0, chin - h * 0.12)], z4);
            }
        }
        // a wall calendar, stopped
        2 => {
            b.mat = MAT_PLAIN;
            let cw = (h * 0.5).min(hw);
            let paper = pal.hex(0xb4ac96);
            let ink = pal.hex(0x4a4540);
            let (v, w) = (-hd + 0.3, -hd + 0.45);
            flat(b, paper, rect(-cw, cw, 0.0, h - 0.4), v);
            flat(b, pal.hex(0x844436), rect(-cw, cw, h - 3.6, h), w);
            // the day of the month, large: a one and a seven (in a house +u is on the viewer's left)
            let (top, foot) = (h - 4.8, h * 0.36);
            flat(b, ink, rect(cw * 0.2, cw * 0.45, foot, top), w);
            flat(b, ink, rect(-cw * 0.55, -cw * 0.02, top - 1.5, top), w);
            flat(b, ink, [(-cw * 0.06, foot), (-cw * 0.3, foot), (-cw * 0.55, top - 1.5), (-cw * 0.31, top - 1.5)], w);
            for i in 0..3 {
                let at = 1.2 + 1.7 * i as f64;
                flat(b, ink.mix(paper, 0.35), rect(-cw * 0.8, cw * 0.8, at, at + 0.6), w);
            }
        }
        // an icon on a dull gold ground
        3 => {
            let half = hw.min(h * 0.45);
            b.mat = MAT_WOOD;
            frame(b, c.wood_dark, half);
            b.mat = MAT_ENAMEL;
            let tall = half - 1.4;
            flat(b, pal.hex(0x8f7843), rect(-tall, tall, i0, i1), z1);
            flat(b, pal.hex(0xb39a58), [(0.0, h * 0.4), (tall * 0.7, h * 0.64), (0.0, h * 0.88), (-tall * 0.7, h * 0.64)], z2);
            b.mat = MAT_PLAIN;
            let robe = hex(pal, &[0x5c322a, 0x2f3a46, 0x3c3a2a], mix(tint, 8));
            flat(b, robe, [(-tall * 0.9, i0), (tall * 0.9, i0), (tall * 0.3, h * 0.5), (-tall * 0.3, h * 0.5)], z3);
            flat(b, pal.hex(0x8a6448), [(0.0, h * 0.46), (tall * 0.35, h * 0.63), (0.0, h * 0.77), (-tall * 0.35, h * 0.63)], z4);
        }
        // a school or a brigade, photographed all together
        4 => {
            b.mat = MAT_WOOD;
            flat(b, c.wood.scaled(0.8), rect(-hw, hw, 0.0, h), z0);
            quad(k, b, c.wood, [t(-hw, h, -hd), t(hw, h, -hd), t(hw, h, z0), t(-hw, h, z0)], (0.0, 0.0, 1.0));
            b.mat = MAT_PLAIN;
            flat(b, pal.hex(0xa39a85), rect(-hw + 1.0, hw - 1.0, 1.0, h - 1.0), z1);
            flat(b, pal.hex(0x4a4438), rect(-hw + 2.2, hw - 2.2, 2.2, h - 2.2), z2);
            let step = (2.0 * hw - 4.0) / 3.0;
            // two rows of faces, three behind and two in front
            for row in 0..2 {
                let base = if row == 0 { h * 0.24 } else { h * 0.53 };
                let heads = 2 + row;
                for i in 0..heads {
                    let u = (i as f64 - (heads - 1) as f64 * 0.5) * step * 0.95;
                    let (chin, crown) = (base, base + h * 0.19);
                    flat(b, pal.hex(if row == 0 { 0xa08c72 } else { 0x8c7a63 }), [(u - 0.8, chin), (u + 0.8, chin), (u + 1.15, crown), (u - 1.15, crown)], z3);
                }
            }
        }
        // a woven hanging
        5 => {
            b.mat = MAT_PLAIN;
            let ground = hex(pal, &[0x6e372e, 0x5c4a34, 0x4d5040], mix(tint, 9));
            let figure = hex(pal, &[0x9a834e, 0x8f8671], mix(tint, 10));
            let (v, w, x) = (-hd + 0.4, -hd + 0.55, -hd + 0.7);
            flat(b, ground, rect(-hw, hw, 2.2, h), v);
            flat(b, ground.scaled(0.68), rect(-hw + 2.0, hw - 2.0, 4.0, h - 1.8), w);
            let m = 2.2 + (h - 2.2) * 0.5;
            for i in 0..3 {
                let u = (i as f64 - 1.0) * hw * 0.6;
                let r = if i == 1 { h * 0.3 } else { h * 0.17 };
                flat(b, figure.scaled(if i == 1 { 1.0 } else { 0.85 }), [(u - r * 0.8, m), (u, m - r), (u + r * 0.8, m), (u, m + r)], x);
            }
            for i in 0..4 {
                let u = -hw + (i as f64 + 0.5) * hw * 0.5;
                tip(b, ground.scaled(1.2), [(u - hw * 0.2, 2.2), (u + hw * 0.2, 2.2), (u, 0.0)], v);
            }
        }
        // a frame with nothing in it any more
        _ => {
            b.mat = MAT_WOOD;
            let col = c.wood;
            let o = [(-hw, 0.0), (hw, 0.0), (hw, h), (-hw, h)];
            let n = [(-hw + 2.2, 2.2), (hw - 2.2, 2.2), (hw - 2.2, h - 2.2), (-hw + 2.2, h - 2.2)];
            for i in 0..4 {
                let j = (i + 1) % 4;
                flat(b, if i % 2 == 0 { col.scaled(0.85) } else { col }, [o[i], o[j], n[j], n[i]], z2);
            }
            quad(k, b, col.scaled(1.2), [t(-hw, h, -hd), t(hw, h, -hd), t(hw, h, z2), t(-hw, h, z2)], (0.0, 0.0, 1.0));
            quad(k, b, col, [t(-hw, 0.0, -hd), t(-hw, h, -hd), t(-hw, h, z2), t(-hw, 0.0, z2)], (-1.0, 0.0, 0.0));
            quad(k, b, col, [t(hw, 0.0, -hd), t(hw, h, -hd), t(hw, h, z2), t(hw, 0.0, z2)], (1.0, 0.0, 0.0));
        }
    }
}

// A greyed mirror with a corner broken out of it and a crack across.
fn mirror(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, house: u32) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let h = k.h;
    b.mat = MAT_WOOD;
    let z0 = -hd + 0.7;
    patch(k, b, c.wood_dark, -hw, hw, z0, 0.0, h);
    lies(k, b, c.wood, -hw, hw, -hd, z0, h);
    quad(k, b, c.wood_dark, [(-hw, -hd, 0.0), (-hw, z0, 0.0), (-hw, z0, h), (-hw, -hd, h)], (-1.0, 0.0, 0.0));
    quad(k, b, c.wood_dark, [(hw, -hd, 0.0), (hw, z0, 0.0), (hw, z0, h), (hw, -hd, h)], (1.0, 0.0, 0.0));
    b.mat = MAT_GLASS;
    let glass = pal.hex(0x8e9794);
    let s = if mix(house, 91) % 2 == 0 { -1.0 } else { 1.0 };
    let (e, lo, hi) = (hw - 1.5, 1.5, h - 1.5);
    let (bu, bh) = ((3.5 + (mix(house, 92) % 4) as f64).min(e), 4.0 + (mix(house, 93) % 4) as f64);
    let v = -hd + 0.86;
    // five corners: all but the broken one
    let q = [(-s * e, lo), (s * (e - bu), lo), (s * e, lo + bh), (s * e, hi), (-s * e, hi)];
    let ahead = (0.0, 1.0, 0.0);
    for i in 1..4 {
        tri(k, b, glass, [(q[0].0, v, q[0].1), (q[i].0, v, q[i].1), (q[i + 1].0, v, q[i + 1].1)], ahead);
    }
    b.mat = MAT_PLAIN;
    tri(k, b, pal.hex(0x6a5a44), [(s * (e - bu), v, lo), (s * e, v, lo), (s * e, v, lo + bh)], ahead);
    let w = v + 0.14;
    quad(k, b, pal.hex(0xb4bab6), [(s * (e - bu * 0.6), w, lo + bh * 0.4), (s * (e - bu * 0.6) - s * 0.35, w, lo + bh * 0.4), (-s * e * 0.5, w, hi), (-s * e * 0.5 + s * 0.35, w, hi)], ahead);
}

// A rug of dull red or olive: a border, a medallion, the middle walked through to its threads and one corner turned over.
fn rug(k: &Kit, b: &mut Batch, pal: &Pal, tint: u32) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let h = k.h;
    b.mat = MAT_PLAIN;
    let ground = hex(pal, &[0x6a3a30, 0x5c5a3c, 0x74472f, 0x5a4838], mix(tint, 11));
    let su = if mix(tint, 12) % 2 == 0 { -1.0 } else { 1.0 };
    let sv = if mix(tint, 13) % 2 == 0 { -1.0 } else { 1.0 };
    let cut = (hd * 0.5).min(hw * 0.4).min(11.0);
    let at = |u: f64, v: f64, y: f64| (su * u, sv * v, y);
    let up = (0.0, 0.0, 1.0);
    let flat = |b: &mut Batch, col: Color, q: [(f64, f64); 4], y: f64| quad(k, b, col, [at(q[0].0, q[0].1, y), at(q[1].0, q[1].1, y), at(q[2].0, q[2].1, y), at(q[3].0, q[3].1, y)], up);
    // (in the corner's own measures: +u and +v go to the turned one)
    let border = ground.scaled(0.66);
    flat(b, border, [(-hw, -hd), (hw, -hd), (hw, hd - cut), (-hw, hd - cut)], h * 0.45);
    flat(b, border, [(-hw, hd - cut), (hw, hd - cut), (hw - cut, hd), (-hw, hd)], h * 0.45);
    let edge = 4.0f64.min(hd * 0.4);
    let (fu, fv) = (hw - edge, hd - edge);
    let y = h * 0.62;
    let off = cut - edge;
    if off > 0.5 {
        flat(b, ground, [(-fu, -fv), (fu, -fv), (fu, fv - off), (-fu, fv - off)], y);
        flat(b, ground, [(-fu, fv - off), (fu, fv - off), (fu - off, fv), (-fu, fv)], y);
    } else {
        flat(b, ground, [(-fu, -fv), (fu, -fv), (fu, fv), (-fu, fv)], y);
    }
    let gold = hex(pal, &[0x8c7a52, 0x8a8268, 0x7d6a48], mix(tint, 14));
    flat(b, gold.mix(ground, 0.45), [(-hw * 0.5, 0.0), (0.0, -hd * 0.52), (hw * 0.5, 0.0), (0.0, hd * 0.52)], h * 0.78);
    // worn through
    let (wu, wv) = ((mix(tint, 15) % 7) as f64 * 0.04 - 0.12, (mix(tint, 16) % 7) as f64 * 0.04 - 0.12);
    let worn = ground.mix(pal.hex(0x8d826b), 0.45);
    flat(b, worn, [(hw * (wu - 0.28), hd * wv), (hw * (wu - 0.02), hd * (wv - 0.24)), (hw * (wu + 0.3), hd * (wv - 0.05)), (hw * (wu + 0.04), hd * (wv + 0.26))], h * 0.9);
    // the corner turned back over: its pale back
    tri(k, b, border.mix(pal.hex(0x9a9078), 0.55), [at(hw, hd - cut, h), at(hw - cut, hd, h), at(hw - cut, hd - cut, h)], up);
}

// A pot plant nobody has watered: a cracked pot, bare stems and a few brown leaves hanging.
fn plant(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, tint: u32) {
    let r = k.w * 0.5;
    let h = k.h;
    let soil = h * 0.27;
    b.mat = MAT_PLAIN;
    wall(k, b, c.pot, 0.0, 0.0, r * 0.45, r * 0.64, 0.0, h * 0.3, 1.0, 6);
    disc(k, b, pal.hex(0x4e4232), 0.0, 0.0, r * 0.62, soil, 1.0, 6);
    let (a, e) = (ring(0.0, 0.0, r * 0.66, 1.0, 6, 1), ring(0.0, 0.0, r * 0.66, 1.0, 6, 2));
    let lip = (a.1 + e.1) * 0.5 + 0.1;
    tri(k, b, c.black, [(-1.0, lip, h * 0.3), (0.9, lip, h * 0.3), (0.4, lip - 0.5, h * 0.12)], (0.0, 1.0, 0.0));
    // a shard of it on the floor
    let s = ring(0.0, 0.0, r * 0.7, 1.0, 16, (mix(tint, 17) % 16) as usize);
    tri(k, b, c.pot.scaled(0.85), [(s.0, s.1, 0.3), (s.0 * 0.66 - s.1 * 0.3, s.1 * 0.66 + s.0 * 0.3, 0.3), (s.0 * 0.66 + s.1 * 0.3, s.1 * 0.66 - s.0 * 0.3, 0.3)], (0.0, 0.0, 1.0));
    let stem = pal.hex(0x5b4a35);
    let brown = hex(pal, &[0x7e6438, 0x6e5230, 0x8a7444], mix(tint, 18));
    for n in 0..4u32 {
        let q = mix(tint, 30 + n);
        let turn = n as f32 * TWO_PI / 4.0 + (q % 100) as f32 * 0.009;
        let (cu, cv) = (cos(turn) as f64, sin(turn) as f64);
        let out = r * (0.22 + ((q >> 8) % 4) as f64 * 0.09);
        let bend = (cu * out * 0.6, cv * out * 0.6, h * (0.52 + ((q >> 12) % 4) as f64 * 0.04));
        let end = (cu * out * 1.5 - cv * 1.4, cv * out * 1.5 + cu * 1.4, h * (0.72 + ((q >> 16) % 5) as f64 * 0.07));
        let foot = (cu * 0.9, cv * 0.9, soil);
        let w = 0.65;
        let base = [(foot.0 - w, foot.1, foot.2), (foot.0, foot.1 + w, foot.2), (foot.0 + w, foot.1 - w * 0.5, foot.2)];
        let mid = [(bend.0 - w * 0.6, bend.1, bend.2), (bend.0, bend.1 + w * 0.6, bend.2), (bend.0 + w * 0.6, bend.1 - w * 0.3, bend.2)];
        let looks = [(-1.0, 1.0, 0.0), (1.0, 1.0, 0.0), (0.0, -1.0, 0.0)];
        for i in 0..3 {
            let j = (i + 1) % 3;
            quad(k, b, stem, [base[i], base[j], mid[j], mid[i]], looks[i]);
            tri(k, b, stem, [mid[i], mid[j], end], looks[i]);
        }
        // a leaf at the bend and on most one at the end, hanging
        let leaves = if (q >> 20) % 4 == 0 { 1 } else { 2 };
        for l in 0..leaves {
            let from = if l == 0 { bend } else { end };
            let tip = (from.0 + cu * 1.6, from.1 + cv * 1.6, from.2 - 5.5 - l as f64);
            let side = (from.0 - cv * 1.9 + cu * 1.0, from.1 + cu * 1.9 + cv * 1.0, from.2 - 2.2);
            blade(k, b, if l == 0 { brown.scaled(0.85) } else { brown }, [from, side, tip], (cu, cv, 0.3));
        }
    }
}

// A lamp whose fringed cloth shade sits askew; `rim`: the height of the shade's lower edge.
fn lamp(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, house: u32, rim: f64) {
    let r = k.w * 0.5;
    b.mat = MAT_PLAIN;
    block(k, b, c.wood_dark, [-r * 0.55, r * 0.55, -r * 0.55, r * 0.55], 0.0, [-r * 0.3, r * 0.3, -r * 0.3, r * 0.3], 1.6, TOP | SIDES);
    wall(k, b, c.black, 0.0, 0.0, 0.8, 0.6, 1.6, rim + 2.0, 1.0, 3);
    let cloth = c.shade.mix(hex(pal, &[0x9a6a48, 0x8a8058, 0xa89a70], mix(house, 95)), 0.55);
    const N: usize = 6;
    let lean = (mix(house, 96) % 628) as f32 * 0.01;
    // the lower edge: tipped, higher on one side; the upper ring slid the other way
    let low = |i: usize| rim + 0.9 * cos((i % N) as f32 * TWO_PI / N as f32 - lean) as f64;
    let (ou, ov) = (-(cos(lean) as f64) * r * 0.16, -(sin(lean) as f64) * r * 0.16);
    let high = |i: usize| k.h - 0.7 - 0.6 * cos((i % N) as f32 * TWO_PI / N as f32 - lean) as f64;
    for i in 0..N {
        let (a, e) = (ring(0.0, 0.0, r * 0.98, 1.0, N, i), ring(0.0, 0.0, r * 0.98, 1.0, N, i + 1));
        let (d, f) = (ring(ou, ov, r * 0.46, 1.0, N, i), ring(ou, ov, r * 0.46, 1.0, N, i + 1));
        let m = ring(0.0, 0.0, 1.0, 1.0, N * 2, i * 2 + 1);
        quad(k, b, cloth, [(a.0, a.1, low(i)), (e.0, e.1, low(i + 1)), (f.0, f.1, high(i + 1)), (d.0, d.1, high(i))], (m.0, m.1, 0.4));
        // the fringe: two tassels a side
        for t in 0..2 {
            let (s0, s1) = (t as f64 * 0.5, t as f64 * 0.5 + 0.5);
            let p = |s: f64| (a.0 + (e.0 - a.0) * s, a.1 + (e.1 - a.1) * s, low(i) + (low(i + 1) - low(i)) * s);
            let mut tip = p((s0 + s1) * 0.5);
            tip.2 -= 1.2;
            tri(k, b, cloth.scaled(0.7), [p(s0), p(s1), tip], (m.0, m.1, 0.0));
        }
    }
    let top = ring(ou, ov, r * 0.46, 1.0, N, 0);
    for i in 1..N - 1 {
        let (a, e) = (ring(ou, ov, r * 0.46, 1.0, N, i), ring(ou, ov, r * 0.46, 1.0, N, i + 1));
        tri(k, b, cloth.scaled(0.8), [(top.0, top.1, high(0)), (a.0, a.1, high(i)), (e.0, e.1, high(i + 1))], (0.0, 0.0, 1.0));
    }
}

// A coat stand with a padded jacket or a long coat left on it.
fn coat_stand(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, tint: u32) {
    let hw = k.w * 0.5;
    let h = k.h;
    b.mat = MAT_WOOD;
    let wood = c.wood_dark;
    // three flat feet
    for i in 0..3 {
        let a = i as f32 * TWO_PI / 3.0 + 0.5;
        let (cu, cv) = (cos(a) as f64, sin(a) as f64);
        let r = hw * 0.92;
        blade(k, b, wood, [(cu * 0.6, cv * 0.6, 7.5), (cu * r, cv * r, 0.0), (cu * 0.6, cv * 0.6, 4.0)], (-cv, cu, 0.0));
        blade(k, b, wood, [(cu * r, cv * r, 0.0), (cu * r, cv * r, 1.4), (cu * 0.6, cv * 0.6, 7.5)], (-cv, cu, 0.0));
    }
    slab(k, b, wood, -0.8, 0.8, -0.8, 0.8, 3.0, h, TOP | SIDES);
    for i in 0..4 {
        let a = i as f32 * TWO_PI / 4.0 + 0.4;
        let (cu, cv) = (cos(a) as f64, sin(a) as f64);
        blade(k, b, wood, [(cu * 0.8, cv * 0.8, h - 5.0), (cu * 0.8, cv * 0.8, h - 3.4), (cu * hw * 0.75, cv * hw * 0.75, h - 1.4)], (-cv, cu, 0.0));
    }
    b.mat = MAT_PLAIN;
    let long = mix(tint, 24) % 2 == 0;
    let cloth = if long { hex(pal, &[0x66645d, 0x54463a, 0x4c4f4c], mix(tint, 25)) } else { hex(pal, &[0x5a5c46, 0x4a5054, 0x6a5a40], mix(tint, 25)) };
    let hem = if long { 13.0 } else { h - 29.0 };
    let (neck, sh, width) = (h - 6.0, h - 11.0, if long { hw * 0.9 } else { hw * 0.74 });
    let waist = if long { hw * 0.7 } else { hw * 0.72 };
    let (vb, vf) = (0.9, if long { 4.0 } else { 4.8 });
    for i in 0..2 {
        let (v, way) = if i == 0 { (vb, -1.0) } else { (vf, 1.0) };
        let look = (0.0, way, 0.0);
        let inner = if i == 0 { 1.0 } else { vf - 1.4 };
        quad(k, b, cloth, [(-1.6, inner, neck), (1.6, inner, neck), (waist, v, sh), (-waist, v, sh)], look);
        quad(k, b, cloth, [(-waist, v, sh), (waist, v, sh), (width, v, hem), (-width, v, hem)], look);
    }
    for i in 0..2 {
        let s = if i == 0 { -1.0 } else { 1.0 };
        tri(k, b, cloth.scaled(0.85), [(s * 1.6, vf - 1.4, neck), (s * waist, vf, sh), (s * waist, vb, sh)], (s, 0.0, 0.5));
        quad(k, b, cloth.scaled(0.8), [(s * waist, vb, sh), (s * waist, vf, sh), (s * width, vf, hem), (s * width, vb, hem)], (s, 0.0, 0.0));
        // a sleeve hanging by the side, its cuff a little forward
        let cuff = if long { h - 34.0 } else { h - 27.0 };
        let (a, e) = (s * (waist + 0.1), s * (hw - 0.05));
        quad(k, b, cloth.scaled(0.9), [(s * (waist - 2.2), vf - 0.8, sh + 1.0), (a, vf - 0.5, sh - 0.5), (e, vf + 0.6, cuff), (e - s * 2.2, vf + 0.6, cuff)], (0.0, 1.0, 0.0));
        quad(k, b, cloth.scaled(0.72), [(a, vf - 0.5, sh - 0.5), (a, vb + 0.6, sh - 0.5), (e, vb + 1.8, cuff), (e, vf + 0.6, cuff)], (s, 0.0, 0.0));
    }
    // the opening down the front, a collar, and on the padded one its quilting
    let dark = cloth.scaled(0.55);
    patch(k, b, dark, -0.35, 0.35, vf + 0.14, hem + 0.5, sh - 0.2);
    for i in 0..2 {
        let s = if i == 0 { -1.0 } else { 1.0 };
        tri(k, b, cloth.scaled(1.2), [(s * 0.2, vf - 1.2, neck + 0.4), (s * 2.6, vf - 0.5, neck - 2.6), (s * 0.2, vf + 0.3, sh - 1.0)], (0.0, 1.0, 0.0));
    }
    if !long {
        for i in 0..3 {
            let at = hem + 2.4 + i as f64 * 4.2;
            patch(k, b, dark.mix(cloth, 0.4), -waist + 0.3, waist - 0.3, vf + 0.28, at, at + 0.5);
        }
    }
}

// A shelf unit whose books have slumped: some lean, some lie flat, the spines dull. Every row stays in the room `books` gives it.
fn bookshelf(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, tint: u32) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let under = k.h - 1.8;
    b.mat = MAT_WOOD;
    for i in 0..2 {
        let (u0, u1) = if i == 0 { (-hw, -hw + 1.8) } else { (hw - 1.8, hw) };
        slab(k, b, c.wood, u0, u1, -hd, hd, 0.0, under, FRONT | LEFT | RIGHT);
    }
    patch(k, b, c.wood_dark, -hw + 1.8, hw - 1.8, -hd + 1.2, 0.0, under);
    patch_back(k, b, c.wood_dark, -hw, hw, -hd, 0.0, k.h);
    let count = shelves(k.h);
    let step = (k.h - 2.0) / count as f64;
    let mut rows: Vec<Book> = Vec::new();
    books(k.w, k.h, tint, &mut rows);
    let spine = |n: u32| hex(pal, &[0x6e4438, 0x4d5450, 0x66603f, 0x8a744a, 0x55463c, 0x8f8772, 0x73352c], n);
    let pages = c.linen.scaled(0.86);
    for s in 0..count {
        let h0 = s as f64 * step;
        b.mat = MAT_WOOD;
        slab(k, b, c.wood, -hw + 1.8, hw - 1.8, -hd + 1.2, hd - 0.3, h0, h0 + 1.6, TOP | FRONT);
        b.mat = MAT_PLAIN;
        for i in 0..rows.len() {
            let r = rows[i];
            if r.shelf != s {
                continue;
            }
            let n = mix(tint, 100u32.wrapping_add(i as u32));
            let (col, col2) = (spine((n >> 4) % 7), spine((n >> 12) % 7));
            let (v0, v1) = (-hd + 1.5, hd - r.deep);
            let y = h0 + 1.6;
            let wide = r.u1 - r.u0;
            match n % 4 {
                // a few lying flat on one another
                0 => {
                    let t = (r.tall * 0.22).min(2.6);
                    slab(k, b, col, r.u0, r.u1, v0, v1, y, y + t, FRONT | LEFT | RIGHT);
                    slab(k, b, col2, r.u0 + 0.4, r.u1 - 0.9, v0, v1 - 0.5, y + t, y + t * 1.8, TOP | FRONT | LEFT | RIGHT);
                }
                // one leaning against the rest
                1 => {
                    let m = r.u1 - wide * 0.45;
                    slab(k, b, col, r.u0, m, v0, v1, y, y + r.tall, TOP | FRONT | LEFT | RIGHT);
                    let t = (r.u1 - m) * 0.45;
                    let top = y + r.tall * 0.86;
                    quad(k, b, col2, [(r.u1 - t, v1 - 0.3, y), (r.u1, v1 - 0.3, y), (m + t, v1 - 0.3, top), (m, v1 - 0.3, top)], (0.0, 1.0, 0.0));
                    quad(k, b, pages, [(m, v0, top), (m + t, v0, top), (m + t, v1 - 0.3, top), (m, v1 - 0.3, top)], (0.0, 0.0, 1.0));
                    quad(k, b, col2.scaled(0.8), [(r.u1, v0, y), (r.u1, v1 - 0.3, y), (m + t, v1 - 0.3, top), (m + t, v0, top)], (1.0, 0.0, 0.4));
                }
                // standing, of two heights
                _ => {
                    let m = r.u0 + wide * (0.4 + ((n >> 20) % 3) as f64 * 0.1);
                    let low = y + r.tall * (0.74 + ((n >> 24) % 3) as f64 * 0.06);
                    slab(k, b, col, r.u0, m, v0, v1, y, y + r.tall, TOP | FRONT | LEFT | RIGHT);
                    slab(k, b, col2, m, r.u1, v0, v1 - 0.4, y, low, TOP | FRONT | RIGHT);
                }
            }
        }
    }
    b.mat = MAT_WOOD;
    slab(k, b, c.wood_dark, -hw, hw, -hd, hd, under, k.h, TOP | FRONT | LEFT | RIGHT | UNDER);
}

// Shelves of anything but books, in the same boards and within the room of the same rows (`books` gives it, and loot lies where it did): a
// shop's last cartons, tins and jars behind their price strips; crates, sacks and rope in a store; boxes and spares; a laboratory's bottles;
// in an office binders and bundles of paper.
fn shelf_unit(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, tint: u32) {
    let used = k.at.used;
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let under = k.h - 1.8;
    let wooden = used == roomuse::OFFICE || used == roomuse::STAFF || used == roomuse::CLASS || used == roomuse::MESS;
    let (frame, back) = if wooden { (c.wood, c.wood_dark) } else if used == roomuse::SALES || used == roomuse::LAB { (pal.hex(0x9a988a), pal.hex(0x77766c)) } else { (pal.hex(0x585d55), pal.hex(0x42463f)) };
    // a tall rack is open: one sees through it
    let open = !wooden && k.h >= 66.0;
    b.mat = if wooden { MAT_WOOD } else { MAT_PLAIN };
    for i in 0..2 {
        let (u0, u1) = if i == 0 { (-hw, -hw + 1.8) } else { (hw - 1.8, hw) };
        slab(k, b, frame, u0, u1, -hd, hd, 0.0, under, FRONT | LEFT | RIGHT | if open { BACK } else { 0 });
    }
    if open {
        // two braces across the back
        let v = -hd + 0.6;
        for i in 0..2 {
            let (a, e) = if i == 0 { (-hw + 1.8, hw - 1.8) } else { (hw - 1.8, -hw + 1.8) };
            blade(k, b, back, [(a, v + 0.15 * i as f64, 1.0), (a, v + 0.15 * i as f64, 3.0), (e, v + 0.15 * i as f64, under - 1.0)], (0.0, 1.0, 0.0));
        }
    } else {
        patch(k, b, back, -hw + 1.8, hw - 1.8, -hd + 1.2, 0.0, under);
        patch_back(k, b, back, -hw, hw, -hd, 0.0, k.h);
    }
    let count = shelves(k.h);
    let step = (k.h - 2.0) / count as f64;
    let mut rows: Vec<Book> = Vec::new();
    books(k.w, k.h, tint, &mut rows);
    for s in 0..count {
        let h0 = s as f64 * step;
        b.mat = if wooden { MAT_WOOD } else { MAT_PLAIN };
        slab(k, b, frame, -hw + 1.8, hw - 1.8, -hd + 1.2, hd - 0.3, h0, h0 + 1.6, TOP | FRONT | if open { UNDER } else { 0 });
        // a price strip on the edge of the board, here and there gone
        if used == roomuse::SALES && mix(tint, 300 + s as u32) % 4 != 0 {
            b.mat = MAT_PLAIN;
            let a = -hw + 3.0 + (mix(tint, 320 + s as u32) % 9) as f64;
            patch(k, b, pal.hex(0xb4a880), a, a + (k.w * 0.3).min(16.0), hd - 0.16, h0 + 0.3, h0 + 1.3);
        }
    }
    for i in 0..rows.len() {
        let r = rows[i];
        let n = mix(tint, 200u32.wrapping_add(i as u32));
        let y = r.shelf as f64 * step + 1.6;
        let (v0, v1) = (-hd + 1.5, hd - r.deep);
        let wide = r.u1 - r.u0;
        if wide < 2.0 {
            continue;
        }
        let kind = (n >> 4) % 4;
        let part = |a: f64| r.u0 + wide * a;
        let um = part(0.5);
        let vm = (v0 + v1) * 0.5;
        let round = (wide * 0.5).min((v1 - v0) * 0.5);
        b.mat = MAT_PLAIN;
        if used == roomuse::SALES {
            // near empty
            if n % 100 >= stock(pal, 45) {
                continue;
            }
            if kind < 2 {
                let tall = r.tall * 0.8;
                let col = hex(pal, &[0x8a7a5a, 0x7a5146, 0x5f6e66, 0x9a9580], n >> 8);
                slab(k, b, col, r.u0, r.u1, v0, v1 - 1.0, y, y + tall, TOP | FRONT | LEFT | RIGHT);
                patch(k, b, pal.hex(0xb3ab92), part(0.15), part(0.85), v1 - 0.86, y + tall * 0.3, y + tall * 0.6);
            } else if kind == 2 {
                // two tins
                let tin = pal.hex(0x8b8d86);
                for j in 0..2 {
                    let u = part(0.27 + 0.46 * j as f64);
                    let rr = round.min(wide * 0.22);
                    wall(k, b, if j == 0 { tin } else { hex(pal, &[0x7a5146, 0x66735c], n >> 8) }, u, v1 - rr, rr, rr, y, y + r.tall * 0.45, 1.0, 4);
                    disc(k, b, tin.scaled(1.1), u, v1 - rr, rr, y + r.tall * 0.45, 1.0, 4);
                }
            } else {
                jar(k, b, pal, um, v1 - round, round * 0.8, y, r.tall * 0.8, n >> 8);
            }
        } else if used == roomuse::STORE || used == roomuse::BARN_STORE {
            if n % 100 >= stock(pal, 65) {
                continue;
            }
            let back_too = if open { BACK } else { 0 };
            if kind < 2 {
                // a crate of slats
                let tall = r.tall * 0.85;
                let wood = hex(pal, &[0x86704e, 0x756247, 0x8c7c5e], n >> 8);
                b.mat = MAT_WOOD;
                slab(k, b, wood, r.u0, r.u1, v0, v1, y, y + tall, TOP | FRONT | LEFT | RIGHT | back_too);
                patch(k, b, wood.scaled(0.5), r.u0 + 0.6, r.u1 - 0.6, v1 + 0.12, y + tall * 0.42, y + tall * 0.56);
            } else if kind == 2 {
                // a sack, slumped
                let col = hex(pal, &[0x8a7c5c, 0x6f6a58], n >> 8);
                block(k, b, col, [r.u0, r.u1, v0, v1], y, [part(0.22), part(0.68), v0 + 1.0, v1 - 1.2], y + r.tall * 0.8, TOP | FRONT | LEFT | RIGHT | back_too);
            } else {
                // a coil of rope
                let rope = pal.hex(0x8f7d58);
                wall(k, b, rope, um, vm, round, round, y, y + r.tall * 0.35, 1.0, 6);
                disc(k, b, rope.scaled(0.85), um, vm, round, y + r.tall * 0.35, 1.0, 6);
                disc(k, b, back.scaled(0.6), um, vm, round * 0.45, y + r.tall * 0.35 + 0.12, 1.0, 4);
            }
        } else if used == roomuse::PARTS {
            if n % 100 >= stock(pal, 70) {
                continue;
            }
            if kind < 2 {
                let tall = r.tall * (0.45 + 0.15 * kind as f64);
                let col = hex(pal, &[0x8a7a5a, 0x5f6b58, 0x6a5a4a, 0x7c3f32], n >> 8);
                slab(k, b, col, r.u0, r.u1, v0, v1, y, y + tall, TOP | FRONT | LEFT | RIGHT);
                patch(k, b, pal.hex(0xaaa288), part(0.2), part(0.6), v1 + 0.12, y + tall * 0.35, y + tall * 0.75);
            } else if kind == 2 {
                // a motor or a reel
                let iron = pal.hex(0x4a4a44);
                wall(k, b, iron, um, vm, round, round, y, y + r.tall * 0.6, 1.0, 5);
                disc(k, b, pal.hex(0x8a5a36), um, vm, round, y + r.tall * 0.6, 1.0, 5);
            } else {
                // lengths of pipe and rod
                for j in 0..2 {
                    let u = part(0.1 + 0.5 * j as f64);
                    slab(k, b, if j == 0 { c.steel } else { pal.hex(0x86603f) }, u, u + wide * 0.25, v0, v1, y, y + 1.6, TOP | FRONT | LEFT);
                }
            }
        } else if used == roomuse::LAB {
            if n % 100 >= stock(pal, 50) {
                continue;
            }
            for j in 0..2 {
                let rr = round.min(wide * 0.23);
                if j == 0 || kind < 3 {
                    jar(k, b, pal, part(0.26 + 0.48 * j as f64), v1 - rr, rr, y, r.tall * (0.55 + 0.1 * ((n >> (8 + j)) % 4) as f64), n >> (10 + j));
                }
            }
        } else {
            // binders, or a bundle of papers
            if n % 100 >= stock(pal, 80) {
                continue;
            }
            if kind == 3 {
                let paper = pal.hex(0x9e957a);
                slab(k, b, paper, r.u0, r.u1, v0, v1, y, y + r.tall * 0.22, FRONT | LEFT | RIGHT);
                slab(k, b, paper.scaled(0.85), part(0.1), part(0.85), v0, v1 - 0.6, y + r.tall * 0.22, y + r.tall * 0.4, TOP | FRONT | LEFT | RIGHT);
                continue;
            }
            let tall = r.tall * 0.95;
            let col = hex(pal, &[0x3c3d3a, 0x5a4a38, 0x4a5248, 0x6a3c32, 0x77705c], n >> 8);
            slab(k, b, col, r.u0, r.u1, v0, v1, y, y + tall, TOP | FRONT | LEFT | RIGHT);
            // the joins between them, and their labels
            patch(k, b, col.scaled(0.5), part(0.48), part(0.52), v1 + 0.12, y, y + tall);
            for j in 0..2 {
                let a = 0.1 + 0.5 * j as f64;
                patch(k, b, pal.hex(0xaea68c), part(a), part(a + 0.3), v1 + 0.12, y + tall * 0.55, y + tall * 0.78);
            }
        }
    }
    b.mat = if wooden { MAT_WOOD } else { MAT_PLAIN };
    slab(k, b, if wooden { c.wood_dark } else { frame }, -hw, hw, -hd, hd, under, k.h, TOP | FRONT | LEFT | RIGHT | UNDER);
}

// A jar or a bottle of dull glass with its lid.
fn jar(k: &Kit, b: &mut Batch, pal: &Pal, u: f64, v: f64, r: f64, h0: f64, tall: f64, roll: u32) {
    b.mat = MAT_GLASS;
    let glass = hex(pal, &[0x6f8078, 0x7a5c36, 0x66705a, 0x8a8c7c], roll);
    wall(k, b, glass, u, v, r, r, h0, h0 + tall * 0.75, 1.0, 4);
    b.mat = MAT_PLAIN;
    disc(k, b, pal.hex(0x6c6a5e), u, v, r, h0 + tall * 0.75, 1.0, 4);
}
