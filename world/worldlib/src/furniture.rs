// furniture - the meshes and collision boxes of the pieces that worldgen's furnish.rs places (docs/design/look2.md, slice 5). The shapes
// start from PIECE_PARTS of ZombieGame's furniture-models.js, with more parts where one comes close to them.
//
// A piece is drawn in its own measures: u across its front (to its own right is positive), v from its back to its front, both from
// the middle, and h up from its bottom. Everything stays inside the box of piece_box, so what is seen is what stops a walker. In the
// richer look most kinds have the shapes of oldfurniture.rs.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_ENAMEL, MAT_GLASS, MAT_TILE, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin, Vec3, TWO_PI};
use worldgen::furnish::{
    front_of, Piece, ARMCHAIR, BASIN, BATH, BED, BOOKSHELF, CHAIR, COAT_STAND, COFFEE_TABLE, COUNTER, DESK, DRESSER, FLOOR_LAMP, FRIDGE, MIRROR, NIGHTSTAND,
    PICTURE, PLANT, RUG, SHOE_CABINET, SINK, SOFA, STOVE, TABLE, TABLE_LAMP, TOILET, TV, WARDROBE,
};
use worldgen::hash::mix;
use worldgen::terrain::HOME_STOREY;

use crate::gfx::Pal;
use crate::oldfurniture;
use crate::roomuse;
use crate::shapes::{pt, quad_pts, tri_pts};

// Where a house's frame (furnish.rs: x along the plan's i, y along its j, from the plan's cell 0,0) lies in the world.
#[derive(Clone, Copy)]
pub struct Place {
    pub x: f64, // the origin, in game units
    pub y: f64,
    pub ux: f64, // the unit vector of the house's x
    pub uy: f64,
    pub vx: f64, // and of its y
    pub vy: f64,
    pub z: f64, // the height of the ground floor
    pub storey: f64, // from one floor to the next
    pub used: u8, // what its room is used for (roomuse.rs), which the richer look goes by
}

impl Place {
    // The house frame as the world's own, on height 0.
    pub fn flat() -> Place {
        Place { x: 0.0, y: 0.0, ux: 1.0, uy: 0.0, vx: 0.0, vy: 1.0, z: 0.0, storey: HOME_STOREY, used: roomuse::HOME }
    }

    pub fn at(&self, a: f64, b: f64, h: f64) -> Vec3 {
        pt(self.x + self.ux * a + self.vx * b, self.z + h, self.y + self.uy * a + self.vy * b)
    }
}

// A box in the house's frame, heights from the ground floor.
#[derive(Clone, Copy)]
pub struct Box3 {
    pub x0: f64,
    pub y0: f64,
    pub z0: f64,
    pub x1: f64,
    pub y1: f64,
    pub z1: f64,
}

// The box of a piece. Whether it stops anybody is the piece's `blocks`.
pub fn piece_box(p: &Piece, storey: f64) -> Box3 {
    let z = (p.floor as f64) * storey + p.base;
    Box3 { x0: p.x - p.hx, y0: p.y - p.hy, z0: z, x1: p.x + p.hx, y1: p.y + p.hy, z1: z + p.height }
}

// One house's colours.
pub(crate) struct Paints {
    pub(crate) wood: Color,
    pub(crate) wood_dark: Color,
    pub(crate) wood_light: Color,
    pub(crate) fabric: Color,
    pub(crate) fabric_dark: Color,
    pub(crate) accent: Color,
    pub(crate) linen: Color,
    pub(crate) white: Color,
    pub(crate) steel: Color,
    pub(crate) black: Color,
    pub(crate) stone: Color,
    pub(crate) cabinet: Color, // the kitchen's fronts
    pub(crate) leaf: Color,
    pub(crate) pot: Color,
    pub(crate) shade: Color,
}

fn paints(pal: &Pal, house: u32) -> Paints {
    // wood: body, shade, light
    const WOODS: [[u32; 3]; 4] = [[0x9a7048, 0x6e4c30, 0xb8905f], [0x7c5238, 0x553626, 0x9a7050], [0xb49066, 0x856442, 0xcfae83], [0x8d8172, 0x655b50, 0xaba091]];
    const FABRICS: [[u32; 2]; 6] = [[0x6f8796, 0x536977], [0x8a9a72, 0x6b7a57], [0xa86a58, 0x835044], [0x9c8a74, 0x796a58], [0x6c6f8c, 0x52546e], [0xb0925c, 0x8a7145]];
    const ACCENTS: [u32; 6] = [0xb8654a, 0x4f7d80, 0xc59a4a, 0x8a5c74, 0x5e7a52, 0x53698f];
    const CABINETS: [u32; 4] = [0xd9d5c9, 0x8fa394, 0x93a3b5, 0xc8b79a];
    if pal.rich {
        return old_paints(pal, house);
    }
    let w = WOODS[(mix(house, 1) % 4) as usize];
    let f = FABRICS[(mix(house, 2) % 6) as usize];
    Paints {
        wood: pal.hex(w[0]),
        wood_dark: pal.hex(w[1]),
        wood_light: pal.hex(w[2]),
        fabric: pal.hex(f[0]),
        fabric_dark: pal.hex(f[1]),
        accent: pal.hex(ACCENTS[(mix(house, 3) % 6) as usize]),
        linen: pal.hex(0xe6e1d5),
        white: pal.hex(0xdfe0dc),
        steel: pal.hex(0x9aa1a6),
        black: pal.hex(0x2b2d31),
        stone: pal.hex(0x55565a),
        cabinet: pal.hex(CABINETS[(mix(house, 4) % 4) as usize]),
        leaf: pal.hex(0x4f7a3c),
        pot: pal.hex(0xa8664a),
        shade: pal.hex(0xeadfb6),
    }
}

// The same in the richer look: bought in the seventies and left behind (docs/design/bleak.md).
fn old_paints(pal: &Pal, house: u32) -> Paints {
    // veneer: polished brown, dark, honey gone dull, grey
    const WOODS: [[u32; 3]; 4] = [[0x7a5b42, 0x543d2d, 0x927053], [0x5f4636, 0x43322a, 0x765b49], [0x8f7552, 0x665239, 0xa58a66], [0x6e6152, 0x4d4339, 0x857663]];
    const FABRICS: [[u32; 2]; 6] = [[0x7b6a50, 0x5c4f3c], [0x6f5748, 0x534136], [0x72745a, 0x555743], [0x84503f, 0x613b30], [0x86774f, 0x65593b], [0x6b6a66, 0x50504d]];
    const ACCENTS: [u32; 6] = [0x7d4a3a, 0x6f7a58, 0x9a7c44, 0x6e5448, 0x5c6b66, 0x84654a];
    const CABINETS: [u32; 4] = [0xa39c88, 0x7f8c7c, 0x91866a, 0x848d8c];
    let w = WOODS[(mix(house, 1) % 4) as usize];
    let f = FABRICS[(mix(house, 2) % 6) as usize];
    Paints {
        wood: pal.hex(w[0]),
        wood_dark: pal.hex(w[1]),
        wood_light: pal.hex(w[2]),
        fabric: pal.hex(f[0]),
        fabric_dark: pal.hex(f[1]),
        accent: pal.hex(ACCENTS[(mix(house, 3) % 6) as usize]),
        linen: pal.hex(0xb7ad98),
        white: pal.hex(0xb1ad9e),
        steel: pal.hex(0x868783),
        black: pal.hex(0x2f2e2c),
        stone: pal.hex(0x5c5a55),
        cabinet: pal.hex(CABINETS[(mix(house, 4) % 4) as usize]),
        leaf: pal.hex(0x6e6440), // (nobody has watered it)
        pot: pal.hex(0x86604c),
        shade: pal.hex(0xb3a37c),
    }
}

// Furniture that opens where doors are worked: doors that swing, or drawers that slide (fronts.rs has which stand open).
pub fn opens(kind: u8) -> bool {
    kind == WARDROBE || kind == FRIDGE || kind == COUNTER || kind == SINK || kind == SHOE_CABINET || kind == DRESSER || kind == NIGHTSTAND || kind == TV
}

// The body of one that opens: how high it is with its top, how thick the top, and its fronts in columns and rows.
pub(crate) struct Cab {
    pub(crate) height: f64,
    pub(crate) lid: f64,
    pub(crate) cols: i32,
    pub(crate) rows: i32,
    pub(crate) foot: f64, // where its body begins, over its legs
}

// A counter's doors: one, a pair, or as many pairs as keep a door no wider than a person's arm is long (about 60 cm).
fn counter_doors(w: f64) -> i32 {
    if w > 26.0 { 2 * ((w - 2.0) / 36.0).ceil() as i32 } else { 1 }
}

// How high the cabinet is that a television stands on: the set takes the rest of the piece.
pub(crate) const TV_STAND: f64 = 18.5;

// Which end of its cabinet the set stands at, -1 or 1; the other end is free (spots.rs lays things there).
pub(crate) fn tv_side(house: u32) -> f64 {
    if mix(house, 91) % 2 == 0 { -1.0 } else { 1.0 }
}

pub(crate) fn cab(kind: u8, w: f64, h: f64) -> Cab {
    match kind {
        NIGHTSTAND => Cab { height: h, lid: 1.5, cols: 1, rows: 2, foot: 3.0 },
        WARDROBE => Cab { height: h, lid: 2.5, cols: 2, rows: 1, foot: 3.0 },
        DRESSER => Cab { height: h - 4.0, lid: 1.8, cols: 2, rows: 3, foot: 3.0 },
        TV => Cab { height: TV_STAND, lid: 1.5, cols: 2, rows: 1, foot: 6.5 },
        COUNTER => Cab { height: h, lid: 3.0, cols: counter_doors(w), rows: 1, foot: 3.0 },
        SINK => Cab { height: h - 6.0, lid: 3.0, cols: 2, rows: 1, foot: 3.0 },
        _ => Cab { height: h - 3.0, lid: 1.8, cols: 2, rows: 1, foot: 3.0 },
    }
}

// A front that opens: a door hinged at one of its sides, or the face of a drawer.
#[derive(Clone, Copy)]
pub struct Front {
    pub u0: f64,
    pub u1: f64,
    pub h0: f64,
    pub h1: f64,
    pub drawer: bool,
    pub right: bool, // a door hinged at its side of higher u
}

pub fn fronts(kind: u8, w: f64, h: f64, out: &mut Vec<Front>) {
    out.clear();
    let hw = w * 0.5;
    if kind == FRIDGE {
        let split = h * 0.62;
        out.push(Front { u0: -hw + 0.3, u1: hw - 0.3, h0: 2.5, h1: split - 0.4, drawer: false, right: true });
        out.push(Front { u0: -hw + 0.3, u1: hw - 0.3, h0: split + 0.4, h1: h - 0.5, drawer: false, right: true });
        return;
    }
    let c = cab(kind, w, h);
    let cw = (w - 2.0) / c.cols as f64;
    let ch = (c.height - c.lid - c.foot - 1.0) / c.rows as f64;
    for i in 0..c.cols {
        for j in 0..c.rows {
            let u0 = -hw + 1.0 + i as f64 * cw + 0.5;
            let h0 = c.foot + 0.5 + j as f64 * ch + 0.4;
            out.push(Front { u0: u0, u1: u0 + cw - 1.0, h0: h0, h1: h0 + ch - 0.8, drawer: c.rows > 1, right: c.cols == 1 || i % 2 == 1 });
        }
    }
}

// How far the doors of a piece with so many fronts are turned, `e` of the way open. (Where pairs stand side by side a door stops short of
// square, or it would stand in its neighbour's.)
fn door_turn(count: usize, e: f64) -> f32 {
    (e * if count > 2 { 1.35 } else { 1.75 }) as f32
}

// The hinge and the edge of the door `f` of a piece of depth d with so many fronts, `e` of the way open: u, v and u, v.
pub(crate) fn leaf_line(kind: u8, d: f64, f: &Front, count: usize, e: f64) -> [f64; 4] {
    let turn = door_turn(count, e);
    let (hinge, side) = if f.right { (f.u1, -1.0) } else { (f.u0, 1.0) };
    let v = d * 0.5 - if kind == FRIDGE { 1.5 } else { 1.4 };
    let len = f.u1 - f.u0;
    [hinge, v, hinge + side * len * cos(turn) as f64, v + len * sin(turn) as f64]
}

// How far a drawer of a piece of depth d comes out.
pub fn draw_out(d: f64) -> f64 {
    (d * 0.65).min(10.0)
}

// A room inside a shut piece where a thing can stand: u and v from..to, the floor of it and what fits under what is above.
#[derive(Clone, Copy)]
pub struct Hollow {
    pub u0: f64,
    pub u1: f64,
    pub v0: f64,
    pub v1: f64,
    pub h: f64,
    pub tall: f64,
    pub slide: bool, // in a drawer, which takes it along
}

// The shelves of one with doors, as the carcass has them: the heights of their tops.
pub(crate) fn boards(kind: u8, w: f64, h: f64, out: &mut Vec<f64>) {
    out.clear();
    if kind == FRIDGE {
        let split = h * 0.62;
        out.push(split * 0.42);
        out.push(split * 0.72);
        out.push(split + 0.8);
        return;
    }
    let c = cab(kind, w, h);
    let room = c.height - c.lid - 4.2;
    if kind == WARDROBE {
        out.push((c.height * 0.62).min(48.0));
    } else if kind == COUNTER || kind == SHOE_CABINET {
        out.push(4.2 + room * 0.5);
    }
}

// Where things stand inside a piece that opens, by its size alone.
pub fn hollows(kind: u8, w: f64, d: f64, h: f64, out: &mut Vec<Hollow>) {
    out.clear();
    let (hw, hd) = (w * 0.5, d * 0.5);
    let c = cab(kind, w, h);
    if kind != FRIDGE && c.rows > 1 {
        let mut list: Vec<Front> = Vec::new();
        fronts(kind, w, h, &mut list);
        // in the top drawers alone: the ones below come out under them, and nothing in those would be seen
        let top = list.iter().fold(0.0f64, |m, f| m.max(f.h0));
        for f in list.iter().filter(|f| f.h0 >= top - 0.1) {
            out.push(Hollow { u0: f.u0 + 0.8, u1: f.u1 - 0.8, v0: -hd + 3.0, v1: hd - 1.6, h: f.h0 + 1.0, tall: f.h1 - f.h0 - 0.5, slide: true });
        }
        return;
    }
    let mut tops: Vec<f64> = Vec::new();
    boards(kind, w, h, &mut tops);
    let (floor, roof, back, front) = if kind == FRIDGE { (3.5, h - 1.0, -hd + 1.2, hd - 2.4) } else { (c.foot + 1.2, c.height - c.lid - 0.6, -hd + 1.2, hd - 1.8) };
    let mut low = floor;
    for i in 0..tops.len() + 1 {
        let next = if i < tops.len() { tops[i] - 1.0 } else { roof };
        out.push(Hollow { u0: -hw + 1.6, u1: hw - 1.6, v0: back, v1: front, h: low, tall: next - low, slide: false });
        if i < tops.len() {
            low = tops[i];
        }
    }
}

// A piece being built.
pub(crate) struct Kit {
    pub(crate) at: Place,
    x: f64,
    y: f64,
    fx: f64, // its front, in the house's frame
    fy: f64,
    z: f64,
    pub(crate) w: f64, // its width, depth and height
    pub(crate) d: f64,
    pub(crate) h: f64,
}

impl Kit {
    pub(crate) fn p(&self, u: f64, v: f64, h: f64) -> Vec3 {
        self.at.at(self.x + self.fy * u + self.fx * v, self.y - self.fx * u + self.fy * v, self.z + h)
    }

    // A box. Its bottom is left out unless it can be seen from below (it hangs high).
    fn cube(&self, b: &mut Batch, mat: u8, col: Color, u0: f64, u1: f64, v0: f64, v1: f64, h0: f64, h1: f64) {
        b.mat = mat;
        let inside = self.p((u0 + u1) * 0.5, (v0 + v1) * 0.5, (h0 + h1) * 0.5);
        let p = [self.p(u0, v0, h0), self.p(u1, v0, h0), self.p(u1, v1, h0), self.p(u0, v1, h0), self.p(u0, v0, h1), self.p(u1, v0, h1), self.p(u1, v1, h1), self.p(u0, v1, h1)];
        quad_pts(b, p[4], p[5], p[6], p[7], inside, col);
        if self.z + h0 > 30.0 {
            quad_pts(b, p[0], p[1], p[2], p[3], inside, col);
        }
        for i in 0..4 {
            let j = (i + 1) % 4;
            quad_pts(b, p[i], p[j], p[j + 4], p[i + 4], inside, col);
        }
    }

    // A flat patch on the front of something, facing forwards at depth v.
    fn face(&self, b: &mut Batch, mat: u8, col: Color, u0: f64, u1: f64, v: f64, h0: f64, h1: f64) {
        b.mat = mat;
        let inside = self.p((u0 + u1) * 0.5, v - 1.0, (h0 + h1) * 0.5);
        quad_pts(b, self.p(u0, v, h0), self.p(u1, v, h0), self.p(u1, v, h1), self.p(u0, v, h1), inside, col);
    }

    // A flat patch lying level at height h.
    fn top(&self, b: &mut Batch, mat: u8, col: Color, u0: f64, u1: f64, v0: f64, v1: f64, h: f64) {
        b.mat = mat;
        let inside = self.p((u0 + u1) * 0.5, (v0 + v1) * 0.5, h - 1.0);
        quad_pts(b, self.p(u0, v0, h), self.p(u1, v0, h), self.p(u1, v1, h), self.p(u0, v1, h), inside, col);
    }

    // A round thing: radii r0 at h0 and r1 at h1 (squeezed by sv along v), closed on top.
    fn round(&self, b: &mut Batch, mat: u8, col: Color, u: f64, v: f64, r0: f64, r1: f64, h0: f64, h1: f64, sv: f64, sides: usize) {
        b.mat = mat;
        let inside = self.p(u, v, (h0 + h1) * 0.5);
        let cap = self.p(u, v, h1);
        for k in 0..sides {
            let a = (k as f32) * TWO_PI / (sides as f32);
            let c = ((k + 1) % sides) as f32 * TWO_PI / (sides as f32);
            let (au, av) = (cos(a) as f64, sin(a) as f64 * sv);
            let (cu, cv) = (cos(c) as f64, sin(c) as f64 * sv);
            let low0 = self.p(u + au * r0, v + av * r0, h0);
            let low1 = self.p(u + cu * r0, v + cv * r0, h0);
            let up0 = self.p(u + au * r1, v + av * r1, h1);
            let up1 = self.p(u + cu * r1, v + cv * r1, h1);
            quad_pts(b, low0, low1, up1, up0, inside, col);
            tri_pts(b, up0, up1, cap, inside, col);
        }
    }

    // Four square legs under a top, `inset` from the edges.
    fn legs(&self, b: &mut Batch, col: Color, inset: f64, t: f64, h1: f64) {
        let u = self.w * 0.5 - inset;
        let v = self.d * 0.5 - inset;
        self.cube(b, MAT_WOOD, col, -u, -u + t, -v, -v + t, 0.0, h1);
        self.cube(b, MAT_WOOD, col, u - t, u, -v, -v + t, 0.0, h1);
        self.cube(b, MAT_WOOD, col, -u, -u + t, v - t, v, 0.0, h1);
        self.cube(b, MAT_WOOD, col, u - t, u, v - t, v, 0.0, h1);
    }

    // A box of any four corners (u, v) from h0 to h1.
    fn prism(&self, b: &mut Batch, mat: u8, col: Color, c: [(f64, f64); 4], h0: f64, h1: f64) {
        b.mat = mat;
        let mut u = 0.0;
        let mut v = 0.0;
        for i in 0..4 {
            u += c[i].0 * 0.25;
            v += c[i].1 * 0.25;
        }
        let inside = self.p(u, v, (h0 + h1) * 0.5);
        let p = [self.p(c[0].0, c[0].1, h0), self.p(c[1].0, c[1].1, h0), self.p(c[2].0, c[2].1, h0), self.p(c[3].0, c[3].1, h0), self.p(c[0].0, c[0].1, h1), self.p(c[1].0, c[1].1, h1), self.p(c[2].0, c[2].1, h1), self.p(c[3].0, c[3].1, h1)];
        quad_pts(b, p[4], p[5], p[6], p[7], inside, col);
        quad_pts(b, p[0], p[1], p[2], p[3], inside, col);
        for i in 0..4 {
            let j = (i + 1) % 4;
            quad_pts(b, p[i], p[j], p[j + 4], p[i + 4], inside, col);
        }
    }

    // The top of a cupboard; a sink's has its bowl sunk into it, as deep as the top is thick.
    fn lid(&self, b: &mut Batch, kind: u8, mat: u8, col: Color, z0: f64, z1: f64) {
        let hw = self.w * 0.5;
        let hd = self.d * 0.5;
        if kind != SINK {
            self.cube(b, mat, col, -hw, hw, -hd, hd, z0, z1);
            return;
        }
        let (u, v0, v1) = (hw * 0.6, -hd + 5.0, hd - 3.0);
        self.cube(b, mat, col, -hw, hw, -hd, v0, z0, z1);
        self.cube(b, mat, col, -hw, hw, v1, hd, z0, z1);
        self.cube(b, mat, col, -hw, -u, v0, v1, z0, z1);
        self.cube(b, mat, col, u, hw, v0, v1, z0, z1);
        self.cube(b, mat, col.scaled(0.78), -u, u, v0, v1, z0, z0 + 0.5);
    }

    // What stands behind the fronts of a cabinet that opens: a back, sides, a floor and shelves, under the top.
    fn carcass(&self, b: &mut Batch, kind: u8, body: Color, top: Color, mat: u8) {
        let hw = self.w * 0.5;
        let hd = self.d * 0.5;
        let c = cab(kind, self.w, self.h);
        let dim = body.scaled(0.78);
        let roof = c.height - c.lid;
        self.cube(b, mat, dim, -hw + 0.4, hw - 0.4, -hd, -hd + 1.0, c.foot, roof);
        self.cube(b, mat, body, -hw + 0.4, -hw + 1.4, -hd + 1.0, hd - 1.4, c.foot, roof);
        self.cube(b, mat, body, hw - 1.4, hw - 0.4, -hd + 1.0, hd - 1.4, c.foot, roof);
        self.cube(b, mat, dim, -hw + 1.4, hw - 1.4, -hd + 1.0, hd - 1.4, c.foot, c.foot + 1.2);
        if c.lid > 0.0 {
            self.lid(b, kind, mat, top, roof, c.height);
        }
        // its underside, seen from inside
        b.mat = mat;
        let above = self.p(0.0, 0.0, roof + 1.0);
        quad_pts(b, self.p(-hw + 1.4, -hd + 1.0, roof - 0.05), self.p(hw - 1.4, -hd + 1.0, roof - 0.05), self.p(hw - 1.4, hd - 1.4, roof - 0.05), self.p(-hw + 1.4, hd - 1.4, roof - 0.05), above, dim);
        if c.rows > 1 {
            let ch = (roof - 4.0) / c.rows as f64;
            for j in 1..c.rows {
                let at = 3.5 + j as f64 * ch;
                self.cube(b, mat, body, -hw + 1.4, hw - 1.4, -hd + 1.0, hd - 1.4, at - 0.3, at + 0.3);
            }
        } else {
            let mut tops: Vec<f64> = Vec::new();
            boards(kind, self.w, self.h, &mut tops);
            for &s in tops.iter() {
                self.cube(b, mat, body, -hw + 1.4, hw - 1.4, -hd + 1.0, hd - 1.8, s - 1.0, s);
            }
        }
    }

    // A cabinet: a plinth, the body, and `cols` by `rows` fronts with knobs, under a top `lid` thick. `hollow`: the plinth and the
    // carcass alone (its fronts are drawn by add_fronts).
    fn cabinet(&self, b: &mut Batch, kind: u8, hollow: bool, body: Color, front: Color, knob: Color, top: Color, mat: u8) {
        let hw = self.w * 0.5;
        let hd = self.d * 0.5;
        let Cab { height, lid, cols, rows, foot } = cab(kind, self.w, self.h);
        self.cube(b, MAT_PLAIN, knob, -hw + 1.5, hw - 1.5, -hd, hd - 3.0, 0.0, foot);
        if hollow {
            self.carcass(b, kind, body, top, mat);
            return;
        }
        self.cube(b, mat, body, -hw + 0.4, hw - 0.4, -hd, hd - 1.4, foot, height - lid);
        if lid > 0.0 {
            self.lid(b, kind, mat, top, height - lid, height);
        }
        let cw = (self.w - 2.0) / cols as f64;
        let ch = (height - lid - foot - 1.0) / rows as f64;
        for i in 0..cols {
            for j in 0..rows {
                let u0 = -hw + 1.0 + i as f64 * cw + 0.5;
                let h0 = foot + 0.5 + j as f64 * ch + 0.4;
                self.face(b, mat, front, u0, u0 + cw - 1.0, hd - 0.9, h0, h0 + ch - 0.8);
                if rows == 1 {
                    // doors: a knob by the middle
                    let k = if cols > 1 && i % 2 == 0 { u0 + cw - 3.6 } else { u0 + 1.6 };
                    self.cube(b, MAT_PLAIN, knob, k, k + 1.0, hd - 0.9, hd - 0.1, h0 + ch * 0.55, h0 + ch * 0.55 + 4.0);
                } else {
                    let m = u0 + (cw - 1.0) * 0.5;
                    self.face(b, MAT_PLAIN, knob, m - 2.5, m + 2.5, hd - 0.6, h0 + ch * 0.55, h0 + ch * 0.55 + 1.0);
                }
            }
        }
    }
}

fn bed(k: &Kit, b: &mut Batch, c: &Paints, cover: Color) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    // two legs: the headboard is the others
    k.cube(b, MAT_WOOD, c.wood_dark, -hw, -hw + 3.0, hd - 3.0, hd, 0.0, 4.0);
    k.cube(b, MAT_WOOD, c.wood_dark, hw - 3.0, hw, hd - 3.0, hd, 0.0, 4.0);
    k.cube(b, MAT_WOOD, c.wood, -hw, hw, -hd + 3.0, hd, 4.0, 10.0);
    k.cube(b, MAT_PLAIN, c.linen, -hw + 1.2, hw - 1.2, -hd + 3.0, hd - 1.2, 10.0, 16.0);
    // the duvet hangs a little over the sides, its top turned down
    let fold = -hd + 20.0;
    k.cube(b, MAT_PLAIN, cover, -hw + 0.4, hw - 0.4, fold, hd - 0.5, 11.0, 17.8);
    k.cube(b, MAT_PLAIN, c.linen, -hw + 0.3, hw - 0.3, fold - 0.3, fold + 6.0, 16.0, 18.4);
    if k.w > 40.0 {
        k.cube(b, MAT_PLAIN, c.white, -hw + 4.0, -2.0, -hd + 5.0, -hd + 16.0, 16.0, 20.5);
        k.cube(b, MAT_PLAIN, c.white, 2.0, hw - 4.0, -hd + 5.0, -hd + 16.0, 16.0, 20.5);
    } else {
        k.cube(b, MAT_PLAIN, c.white, -hw + 5.0, hw - 5.0, -hd + 5.0, -hd + 16.0, 16.0, 20.5);
    }
    k.cube(b, MAT_WOOD, c.wood_dark, -hw, hw, -hd, -hd + 3.0, 0.0, k.h);
}

// A sofa, or an armchair: legs, base, seat cushions, back and arms.
fn seat(k: &Kit, b: &mut Batch, c: &Paints, col: Color, shade: Color, cushions: i32) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    let arm = if k.w > 40.0 { 7.0 } else { 6.0 };
    k.legs(b, c.wood_dark, 1.0, 2.5, 3.5);
    k.cube(b, MAT_PLAIN, shade, -hw + arm, hw - arm, -hd + 6.0, hd - 0.5, 3.5, 10.0);
    let cw = (k.w - 2.0 * arm) / cushions as f64;
    for i in 0..cushions {
        let u0 = -hw + arm + i as f64 * cw;
        k.cube(b, MAT_PLAIN, col, u0 + 0.3, u0 + cw - 0.3, -hd + 7.0, hd, 10.0, 14.5);
        k.cube(b, MAT_PLAIN, col, u0 + 0.6, u0 + cw - 0.6, -hd + 6.0, -hd + 10.5, 14.5, k.h - 1.0);
    }
    k.cube(b, MAT_PLAIN, shade, -hw + arm, hw - arm, -hd, -hd + 6.0, 3.5, k.h);
    k.cube(b, MAT_PLAIN, col, -hw, -hw + arm, -hd, hd - 0.5, 3.5, 20.0);
    k.cube(b, MAT_PLAIN, col, hw - arm, hw, -hd, hd - 0.5, 3.5, 20.0);
}

// A row of books: on which shelf, from where to where across the shelf, how high, and which colour.
#[derive(Clone, Copy)]
pub struct Book {
    pub shelf: i32,
    pub u0: f64,
    pub u1: f64,
    pub tall: f64,
    pub deep: f64, // how far short of the shelf's front it ends
    pub colour: usize,
}

pub fn shelves(h: f64) -> i32 {
    ((h - 3.0) / 14.0).floor().max(1.0) as i32
}

// The books of a shelf unit `w` wide and `h` high: two or three rows a shelf, with gaps between.
pub fn books(w: f64, h: f64, tint: u32, out: &mut Vec<Book>) {
    out.clear();
    let hw = w * 0.5;
    let shelves = shelves(h);
    let step = (h - 2.0) / shelves as f64;
    for s in 0..shelves {
        let mut u = -hw + 2.4;
        let mut n = 0u32;
        while u < hw - 7.0 && n < 3 {
            let r = mix(tint, s as u32 * 16 + n + 1);
            let wide = 5.0 + (r % 9) as f64;
            let tall = (step - 4.0) * (0.65 + ((r >> 8) % 8) as f64 * 0.05);
            let u1 = (u + wide).min(hw - 2.4);
            out.push(Book { shelf: s, u0: u, u1: u1, tall: tall, deep: 2.0 + ((r >> 20) % 3) as f64 * 0.6, colour: ((r >> 16) % 6) as usize });
            u = u1 + 0.6 + ((r >> 24) % 5) as f64;
            n += 1;
        }
    }
}

fn bookshelf(k: &Kit, b: &mut Batch, c: &Paints, tint: u32) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    // the sides and the back stop under the top board: no two parts may share a plane (planecheck)
    let under = k.h - 1.8;
    k.cube(b, MAT_WOOD, c.wood, -hw, -hw + 1.8, -hd, hd, 0.0, under);
    k.cube(b, MAT_WOOD, c.wood, hw - 1.8, hw, -hd, hd, 0.0, under);
    k.cube(b, MAT_WOOD, c.wood_dark, -hw + 1.8, hw - 1.8, -hd, -hd + 1.2, 0.0, under);
    let shelves = shelves(k.h);
    let step = (k.h - 2.0) / shelves as f64;
    const BOOKS: [u32; 6] = [0x9c4a3c, 0x3f5f7a, 0x5b6f45, 0xbe9a55, 0x6b4a6a, 0xd2cbb8];
    let pal_books: [Color; 6] = [
        c.accent,
        c.fabric,
        c.linen,
        mixed(c.accent, BOOKS[0]),
        mixed(c.fabric_dark, BOOKS[1]),
        mixed(c.wood_light, BOOKS[2]),
    ];
    let mut rows: Vec<Book> = Vec::new();
    books(k.w, k.h, tint, &mut rows);
    for s in 0..shelves {
        let h0 = s as f64 * step;
        k.cube(b, MAT_WOOD, c.wood, -hw + 1.8, hw - 1.8, -hd + 1.2, hd - 0.3, h0, h0 + 1.6);
        for i in 0..rows.len() {
            let r = rows[i];
            if r.shelf == s {
                k.cube(b, MAT_PLAIN, pal_books[r.colour], r.u0, r.u1, -hd + 1.5, hd - r.deep, h0 + 1.6, h0 + 1.6 + r.tall);
            }
        }
    }
    k.cube(b, MAT_WOOD, c.wood_dark, -hw, hw, -hd, hd, under, k.h);
}

// A colour halfway to a fixed one, so that the books keep to the house's tones.
fn mixed(a: Color, hex: u32) -> Color {
    a.mix(Color::rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8), 0.6)
}

fn lamp(k: &Kit, b: &mut Batch, c: &Paints, stem_top: f64) {
    let r = k.w * 0.5;
    k.round(b, MAT_PLAIN, c.black, 0.0, 0.0, r * 0.6, r * 0.5, 0.0, 1.5, 1.0, 6);
    k.round(b, MAT_PLAIN, c.black, 0.0, 0.0, 0.8, 0.8, 1.5, stem_top, 1.0, 4);
    k.round(b, MAT_PLAIN, c.shade, 0.0, 0.0, r, r * 0.6, stem_top - 1.0, k.h, 1.0, 8);
}

fn plant(k: &Kit, b: &mut Batch, c: &Paints, tint: u32) {
    let r = k.w * 0.5;
    k.round(b, MAT_PLAIN, c.pot, 0.0, 0.0, r * 0.45, r * 0.62, 0.0, k.h * 0.3, 1.0, 7);
    k.round(b, MAT_PLAIN, c.wood_dark, 0.0, 0.0, r * 0.55, r * 0.5, k.h * 0.3, k.h * 0.32, 1.0, 7);
    let light = c.leaf.scaled(1.18);
    k.round(b, MAT_PLAIN, c.leaf, 0.0, 0.0, 1.2, r * 0.62, k.h * 0.36, k.h * 0.62, 1.0, 6);
    k.round(b, MAT_PLAIN, light, 0.0, 0.0, r * 0.4, 0.5, k.h * 0.62, k.h, 1.0, 6);
    // leaves sticking out
    b.mat = MAT_PLAIN;
    for n in 0..9u32 {
        let a = n as f32 * TWO_PI / 9.0 + (mix(tint, n) % 100) as f32 * 0.006;
        let (cu, cv) = (cos(a) as f64, sin(a) as f64);
        // (the light ones higher than the dark ones beside them, or two could lie in one plane)
        let up = k.h * (0.45 + 0.24 * (n % 2) as f64 + (mix(tint, n + 20) % 17) as f64 * 0.01);
        let root = k.p(0.0, 0.0, k.h * 0.34);
        let tip = k.p(cu * r, cv * r, up);
        let left = k.p(cu * r * 0.45 - cv * r * 0.28, cv * r * 0.45 + cu * r * 0.28, up * 0.86);
        let right = k.p(cu * r * 0.45 + cv * r * 0.28, cv * r * 0.45 - cu * r * 0.28, up * 0.86);
        let col = if n % 2 == 0 { c.leaf } else { light };
        let under = k.p(cu * r * 0.45, cv * r * 0.45, 0.0);
        tri_pts(b, root, left, tip, under, col);
        tri_pts(b, root, tip, right, under, col);
    }
}

// A framed landscape: sky, two hills and a sun.
fn picture(k: &Kit, b: &mut Batch, c: &Paints, pal: &Pal, tint: u32) {
    let hw = k.w * 0.5;
    let hd = k.d * 0.5;
    const SKIES: [u32; 4] = [0xaec6d6, 0xd9c2a0, 0xc4b6c8, 0xb8d0c4];
    const HILLS: [u32; 4] = [0x6f8a58, 0x8a7a54, 0x5d7486, 0x9a6650];
    let sky = pal.hex(SKIES[(mix(tint, 1) % 4) as usize]);
    let hill = pal.hex(HILLS[(mix(tint, 2) % 4) as usize]);
    k.cube(b, MAT_WOOD, c.wood_dark, -hw, hw, -hd, hd - 0.4, 0.0, k.h);
    k.face(b, MAT_PLAIN, sky, -hw + 1.6, hw - 1.6, hd - 0.3, 1.6, k.h - 1.6);
    b.mat = MAT_PLAIN;
    let v = hd - 0.2;
    let back = k.p(0.0, -hd - 4.0, k.h * 0.5);
    let peak = -hw * 0.3 + (mix(tint, 3) % 100) as f64 * 0.006 * hw;
    tri_pts(b, k.p(-hw + 1.6, v, 1.6), k.p(hw * 0.4, v, 1.6), k.p(peak, v, k.h * 0.68), back, hill);
    tri_pts(b, k.p(-hw * 0.2, v + 0.05, 1.6), k.p(hw - 1.6, v + 0.05, 1.6), k.p(hw * 0.45, v + 0.05, k.h * 0.5), back, hill.scaled(0.8));
    k.face(b, MAT_PLAIN, pal.hex(0xf0d27a), hw * 0.4, hw * 0.4 + 3.0, v, k.h - 6.0, k.h - 3.2);
}

// Does a piece's tint (`look` in an edit file) show in its mesh? editcheck holds this to add_piece.
pub fn has_looks(kind: u8) -> bool {
    kind == BED || kind == BOOKSHELF || kind == RUG || kind == PLANT || kind == PICTURE || kind == COAT_STAND
}

// What is drawn of a piece. A few kinds of the richer look are dear (oldshelves.rs, `dear`): of those a chunk has the body, and what is near the camera
// gets the rest as a mesh of its own over it (closeups.rs). Body and goods together look as the whole.
#[derive(Clone, Copy, PartialEq)]
pub enum Form {
    Whole,
    Body,  // its boards, and rough shapes that lie inside its goods
    Goods, // all that the body has not
}

// Is a piece one that has goods of its own?
pub fn dear(kind: u8, pal: &Pal) -> bool {
    pal.rich && (kind == BOOKSHELF || kind == TV || kind == TABLE_LAMP || kind == FLOOR_LAMP)
}

// The mesh of one piece, added to the batch. The batch's `mat` is left as it was.
// A piece as it is for good: its fronts shut and solid.
pub fn add_piece(b: &mut Batch, p: &Piece, at: &Place, pal: &Pal) {
    mesh(b, p, at, pal, false, Form::Whole);
}

// A piece as a chunk has it; `hollow` as in add_hollow.
pub fn add_body(b: &mut Batch, p: &Piece, at: &Place, pal: &Pal, hollow: bool) {
    mesh(b, p, at, pal, hollow, Form::Body);
}

// And what a dear one shows from near by, over its body. Nothing for the others.
pub fn add_goods(b: &mut Batch, p: &Piece, at: &Place, pal: &Pal) {
    if dear(p.kind, pal) {
        mesh(b, p, at, pal, false, Form::Goods);
    }
}

// One that opens without its fronts, which add_fronts draws as they stand.
pub fn add_hollow(b: &mut Batch, p: &Piece, at: &Place, pal: &Pal) {
    mesh(b, p, at, pal, true, Form::Whole);
}

// The shut fronts as one board, for a piece too far off for more to show.
pub fn add_board(b: &mut Batch, p: &Piece, at: &Place, pal: &Pal, light: u8) {
    if !opens(p.kind) {
        return;
    }
    let was = b.mat;
    let c = paints(pal, p.house);
    let (fx, fy) = front_of(p.turn);
    let (w, d) = if p.turn % 2 == 0 { (p.hx * 2.0, p.hy * 2.0) } else { (p.hy * 2.0, p.hx * 2.0) };
    let k = Kit { at: *at, x: p.x, y: p.y, fx: fx, fy: fy, z: piece_box(p, at.storey).z0, w: w, d: d, h: p.height };
    let (col, mat) = match p.kind {
        FRIDGE => (c.white, MAT_ENAMEL),
        COUNTER | SINK => (c.cabinet.scaled(1.07), MAT_PLAIN),
        TV => (c.wood, MAT_WOOD),
        _ => (c.wood_light, MAT_WOOD),
    };
    let (col, mat) = match own_front(p, at, pal) {
        Some(q) => q,
        None => (col, mat),
    };
    let mut list: Vec<Front> = Vec::new();
    fronts(p.kind, w, p.height, &mut list);
    let (mut u0, mut u1, mut h0, mut h1) = (w, -w, p.height, 0.0f64);
    for f in list.iter() {
        u0 = u0.min(f.u0);
        u1 = u1.max(f.u1);
        h0 = h0.min(f.h0);
        h1 = h1.max(f.h1);
    }
    let mut col = col;
    if pal.rich && p.kind == FRIDGE {
        h1 = h1.min(oldfurniture::fridge_board(p.height));
        col = oldfurniture::door_white(&c, pal);
    }
    if u1 > u0 {
        let v = d * 0.5 - 1.4;
        k.cube(b, mat | light, col, u0, u1, v, v + 0.6, h0, h1);
    }
    b.mat = was;
}

// The fronts of a piece that opens, `open` from 0 (shut) to 1, in the light `light` (MAT_INDOOR, with MAT_LIT in a lit room).
pub fn add_fronts(b: &mut Batch, p: &Piece, at: &Place, pal: &Pal, open: f64, light: u8) {
    if !opens(p.kind) {
        return;
    }
    let was = b.mat;
    let c = paints(pal, p.house);
    let (fx, fy) = front_of(p.turn);
    let (w, d) = if p.turn % 2 == 0 { (p.hx * 2.0, p.hy * 2.0) } else { (p.hy * 2.0, p.hx * 2.0) };
    let k = Kit { at: *at, x: p.x, y: p.y, fx: fx, fy: fy, z: piece_box(p, at.storey).z0, w: w, d: d, h: p.height };
    let hd = d * 0.5;
    let (col, knob, mat) = match p.kind {
        FRIDGE => (c.white, c.steel, MAT_ENAMEL),
        COUNTER | SINK => (c.cabinet.scaled(1.07), c.black, MAT_PLAIN),
        TV => (c.wood, c.black, MAT_WOOD),
        _ => (c.wood_light, c.black, MAT_WOOD),
    };
    let (col, mat) = match own_front(p, at, pal) {
        Some(q) => q,
        None => (col, mat),
    };
    let steel = pal.rich && p.kind == WARDROBE && roomuse::lockers(at.used);
    // (one locker in three has a door that does not shut)
    let ajar = steel && oldfurniture::ajar(p);
    // (the richer look's refrigerator has yellowed doors, round shoulders on the upper one, rust at the foot of the lower one,
    // and handles that keep to the box)
    let old = pal.rich && p.kind == FRIDGE;
    let col = if old { oldfurniture::door_white(&c, pal) } else { col };
    let mat = mat | light;
    let knob_mat = if p.kind == FRIDGE { MAT_ENAMEL | light } else { MAT_PLAIN | light };
    let e = open * open * (3.0 - 2.0 * open);
    let mut list: Vec<Front> = Vec::new();
    fronts(p.kind, w, p.height, &mut list);
    for n in 0..list.len() {
        let f = list[n];
        let face_v = if p.kind == FRIDGE { hd - 1.0 } else { hd - 0.9 };
        let tall = f.h1 - f.h0;
        if f.drawer {
            let off = e * draw_out(d);
            let v = face_v - 0.5 + off;
            k.cube(b, mat, col, f.u0, f.u1, v, v + 0.8, f.h0, f.h1);
            if e > 0.02 {
                let back = -hd + 2.2 + off;
                let wall = c.wood_dark;
                k.cube(b, mat, wall, f.u0 + 0.2, f.u1 - 0.2, back, v, f.h0 + 0.2, f.h0 + 1.0);
                k.cube(b, mat, wall, f.u0 + 0.2, f.u0 + 0.8, back, v, f.h0 + 1.0, f.h1 - 1.2);
                k.cube(b, mat, wall, f.u1 - 0.8, f.u1 - 0.2, back, v, f.h0 + 1.0, f.h1 - 1.2);
                k.cube(b, mat, wall, f.u0 + 0.8, f.u1 - 0.8, back, back + 0.6, f.h0 + 1.0, f.h1 - 1.2);
            }
            let m = (f.u0 + f.u1) * 0.5;
            k.cube(b, knob_mat, knob, m - 2.5, m + 2.5, v + 0.8, v + 1.3, f.h0 + tall * 0.55, f.h0 + tall * 0.55 + 1.0);
            continue;
        }
        // a door: `along` it from the hinge, `out` from its back face
        let slack = if ajar && n == 1 { 1.0 - e } else { 0.0 };
        let turn = door_turn(list.len(), e);
        let (ca, sa) = (cos(turn) as f64, sin(turn) as f64);
        let (hinge, side) = if f.right { (f.u1, -1.0) } else { (f.u0, 1.0) };
        let hinge_v = face_v - 0.5;
        let at_uv = |along: f64, out: f64| (hinge + side * (along * ca - out * sa), hinge_v + along * sa + out * ca);
        let len = f.u1 - f.u0 - slack * 1.8;
        let thick = if p.kind == FRIDGE { 1.0 } else { 0.8 };
        if old && n == 1 {
            b.mat = mat;
            oldfurniture::upper_door(&k, b, col, hinge, side, hinge_v, turn, len, f.h0, f.h1);
        } else {
            k.prism(b, mat, col, [at_uv(0.0, 0.0), at_uv(len, 0.0), at_uv(len, thick), at_uv(0.0, thick)], f.h0, f.h1);
        }
        if old && n == 0 {
            b.mat = MAT_PLAIN | light;
            oldfurniture::door_rust(&k, b, pal, hinge, side, hinge_v, turn, len, f.h0);
        }
        if steel {
            b.mat = MAT_PLAIN | light;
            oldfurniture::vents_open(&k, b, pal, hinge, side, hinge_v, turn, len, thick, f.h1);
        }
        let (k0, k1, h0, h1) = if p.kind == FRIDGE {
            // long handles near the middle of the front
            let (lo, hi) = if n == 0 { (f.h1 - 15.0, f.h1 - 2.5) } else { (f.h0 + 2.5, f.h0 + 12.5) };
            (len - 3.1, len - 1.7, lo, hi)
        } else {
            (len - 2.6, len - 1.6, f.h0 + tall * 0.55, f.h0 + tall * 0.55 + 4.0)
        };
        let out = if old { thick + 0.5 } else { thick + 0.8 };
        k.prism(b, knob_mat, knob, [at_uv(k0, thick), at_uv(k1, thick), at_uv(k1, out), at_uv(k0, out)], h0, h1);
    }
    b.mat = was;
}

// The fronts of a piece whose room gives it colours of its own: a locker, a counter at work.
fn own_front(p: &Piece, at: &Place, pal: &Pal) -> Option<(Color, u8)> {
    if !pal.rich {
        None
    } else if p.kind == WARDROBE && roomuse::lockers(at.used) {
        Some((oldfurniture::locker_paint(pal, p.house).scaled(1.1), MAT_PLAIN))
    } else if p.kind == COUNTER && counter_of(pal, at.used).is_some() {
        counter_of(pal, at.used).map(|q| (q.1, q.3))
    } else {
        None
    }
}

// A counter's body, front, top and material where it is not a kitchen's: a police or a ticket counter of dark panels, a workshop's bench, a
// laboratory's chipped white one with a stained black top, a shop's in faded paint.
fn counter_of(pal: &Pal, used: u8) -> Option<(Color, Color, Color, u8)> {
    let q: (u32, u32, u32, u8) = if used == roomuse::OFFICE {
        (0x4c3a2b, 0x5e4833, 0x7d684c, MAT_WOOD)
    } else if used == roomuse::PARTS || used == roomuse::STORE {
        (0x565c52, 0x646a5e, 0x8a7356, MAT_WOOD)
    } else if used == roomuse::LAB {
        (0x808074, 0x8b8a7d, 0x3b403c, MAT_PLAIN)
    } else if used == roomuse::SALES {
        (0x6d776c, 0x7e877a, 0x7f6a4e, MAT_WOOD)
    } else if used == roomuse::VESTRY {
        (0x33261c, 0x3f2f22, 0x4a3727, MAT_WOOD)
    } else {
        return None;
    };
    Some((pal.hex(q.0), pal.hex(q.1), pal.hex(q.2), q.3))
}

fn mesh(b: &mut Batch, p: &Piece, at: &Place, pal: &Pal, hollow: bool, form: Form) {
    let was = b.mat;
    let c = paints(pal, p.house);
    let (fx, fy) = front_of(p.turn);
    let (w, d) = if p.turn % 2 == 0 { (p.hx * 2.0, p.hy * 2.0) } else { (p.hy * 2.0, p.hx * 2.0) };
    let box3 = piece_box(p, at.storey);
    let k = Kit { at: *at, x: p.x, y: p.y, fx: fx, fy: fy, z: box3.z0, w: w, d: d, h: p.height };
    let hw = w * 0.5;
    let hd = d * 0.5;
    let h = p.height;
    let other = if mix(p.tint, 5) % 2 == 0 { c.accent } else { c.fabric };
    if pal.rich && oldfurniture::mesh(&k, b, &c, pal, p, hollow, form) {
        b.mat = was;
        return;
    }
    match p.kind {
        BED => bed(&k, b, &c, other),
        NIGHTSTAND => {
            k.cabinet(b, p.kind, hollow, c.wood, c.wood_light, c.black, c.wood_dark, MAT_WOOD);
        }
        TABLE_LAMP => lamp(&k, b, &c, h * 0.55),
        WARDROBE => {
            k.cabinet(b, p.kind, hollow, c.wood, c.wood_light, c.black, c.wood_dark, MAT_WOOD);
        }
        DRESSER => {
            k.cabinet(b, p.kind, hollow, c.wood, c.wood_light, c.black, c.wood_dark, MAT_WOOD);
            // something on top
            k.round(b, MAT_ENAMEL, c.accent, -hw * 0.55, 0.0, 2.0, 2.8, h - 4.0, h, 1.0, 6);
            k.cube(b, MAT_PLAIN, c.linen, hw * 0.2, hw * 0.65, -hd * 0.4, hd * 0.3, h - 4.0, h - 2.0);
        }
        DESK => {
            let top = h - 1.5;
            k.cube(b, MAT_WOOD, c.wood, -hw, hw, -hd, hd, top - 2.5, top);
            k.cube(b, MAT_WOOD, c.wood_dark, -hw + 1.0, -hw + 3.0, -hd + 1.0, hd - 1.0, 0.0, top - 2.5);
            k.cube(b, MAT_WOOD, c.wood_dark, hw - 13.0, hw - 1.0, -hd + 1.0, hd - 2.0, 0.0, top - 2.5);
            k.face(b, MAT_WOOD, c.wood_light, hw - 12.0, hw - 2.0, hd - 1.9, 12.0, top - 4.0);
            k.face(b, MAT_WOOD, c.wood_light, hw - 12.0, hw - 2.0, hd - 1.9, 3.0, 11.0);
            k.cube(b, MAT_PLAIN, c.accent, -hw + 4.0, -hw + 12.0, -hd + 3.0, -hd + 10.0, top, h);
            k.top(b, MAT_PLAIN, c.white, -4.0, 5.0, 0.0, hd - 3.0, top + 0.2);
        }
        CHAIR => {
            let seat_at = 15.0;
            k.cube(b, MAT_WOOD, c.wood_light, -hw, hw, -hd, hd, seat_at - 2.0, seat_at);
            k.legs(b, c.wood_dark, 0.5, 2.0, seat_at - 2.0);
            k.cube(b, MAT_WOOD, c.wood_dark, -hw + 0.5, -hw + 2.5, -hd, -hd + 2.0, seat_at, h);
            k.cube(b, MAT_WOOD, c.wood_dark, hw - 2.5, hw - 0.5, -hd, -hd + 2.0, seat_at, h);
            k.cube(b, MAT_WOOD, c.wood_light, -hw + 2.5, hw - 2.5, -hd + 0.2, -hd + 1.6, h - 7.0, h - 1.0);
        }
        BOOKSHELF => bookshelf(&k, b, &c, p.tint),
        SOFA => seat(&k, b, &c, c.fabric, c.fabric_dark, if w > 50.0 { 3 } else { 2 }),
        ARMCHAIR => seat(&k, b, &c, c.accent, c.accent.scaled(0.78), 1),
        COFFEE_TABLE => {
            let top = h - 1.2;
            k.cube(b, MAT_WOOD, c.wood, -hw, hw, -hd, hd, top - 2.5, top);
            k.legs(b, c.wood_dark, 1.0, 2.0, top - 2.5);
            k.cube(b, MAT_WOOD, c.wood_dark, -hw + 3.0, hw - 3.0, -hd + 3.0, hd - 3.0, 3.0, 4.0);
            k.cube(b, MAT_PLAIN, c.linen, -hw * 0.5, -hw * 0.05, -hd * 0.45, hd * 0.35, top, h);
            k.round(b, MAT_ENAMEL, c.accent, hw * 0.45, 0.0, 1.6, 2.0, top, h, 1.0, 6);
        }
        TV => {
            k.cabinet(b, p.kind, hollow, c.wood_dark, c.wood, c.black, c.wood, MAT_WOOD);
            // a deep set at one end of it
            let u = tv_side(p.house) * (hw - 10.6);
            k.cube(b, MAT_WOOD, c.wood, u - 10.0, u + 10.0, -1.0, hd - 1.6, TV_STAND, h - 1.0);
            k.cube(b, MAT_PLAIN, c.black, u - 7.5, u + 7.5, -hd + 0.4, -1.0, TV_STAND + 1.0, h - 3.0);
            k.face(b, MAT_GLASS, pal.hex(0x3a4654), u - 8.6, u + 4.4, hd - 1.4, TV_STAND + 1.6, h - 2.6);
            k.face(b, MAT_PLAIN, c.black, u + 5.4, u + 9.0, hd - 1.4, TV_STAND + 1.6, h - 2.6);
        }
        RUG => {
            k.top(b, MAT_PLAIN, other.scaled(0.8), -hw, hw, -hd, hd, 0.5);
            k.top(b, MAT_PLAIN, c.linen, -hw + 3.0, hw - 3.0, -hd + 3.0, hd - 3.0, 0.7);
            k.top(b, MAT_PLAIN, other, -hw + 5.0, hw - 5.0, -hd + 5.0, hd - 5.0, 0.85);
            k.top(b, MAT_PLAIN, c.linen, -hw * 0.3, hw * 0.3, -hd * 0.3, hd * 0.3, 0.95);
            k.top(b, MAT_PLAIN, other.scaled(0.8), -hw * 0.18, hw * 0.18, -hd * 0.18, hd * 0.18, h);
        }
        TABLE => {
            let top = h - 2.0;
            k.cube(b, MAT_WOOD, c.wood, -hw, hw, -hd, hd, top - 2.5, top);
            k.legs(b, c.wood_dark, 2.0, 2.5, top - 2.5);
            k.cube(b, MAT_WOOD, c.wood_dark, -hw + 3.0, hw - 3.0, -1.0, 1.0, top - 5.0, top - 2.5);
            k.round(b, MAT_ENAMEL, c.white, 0.0, 0.0, 2.5, 5.0, top, h, 1.0, 8);
        }
        COUNTER => {
            let own = if pal.rich { counter_of(pal, at.used) } else { None };
            let (body, front, top, mat) = match own {
                Some(q) => q,
                None => (c.cabinet, c.cabinet.scaled(1.07), c.stone, MAT_PLAIN),
            };
            k.cabinet(b, p.kind, hollow, body, front, c.black, top, mat);
        }
        SINK => {
            let top = h - 6.0;
            k.cabinet(b, p.kind, hollow, c.cabinet, c.cabinet.scaled(1.07), c.black, c.steel, MAT_PLAIN);
            k.top(b, MAT_PLAIN, c.black, -1.2, 1.2, 0.0, 2.4, top - 2.35); // the plug hole of the empty bowl
            k.cube(b, MAT_ENAMEL, c.steel, -1.0, 1.0, -hd + 1.5, -hd + 3.5, top, h);
            k.cube(b, MAT_ENAMEL, c.steel, -1.0, 1.0, -hd + 3.5, -hd + 9.0, h - 1.6, h);
        }
        STOVE => {
            let top = h - 0.6;
            k.cube(b, MAT_ENAMEL, c.white, -hw, hw, -hd, hd - 1.2, 0.0, top);
            k.face(b, MAT_GLASS, c.black, -hw + 3.0, hw - 3.0, hd - 1.1, 7.0, 19.0);
            k.cube(b, MAT_ENAMEL, c.steel, -hw + 2.5, hw - 2.5, hd - 1.2, hd, 21.0, 22.2);
            k.top(b, MAT_ENAMEL, c.black, -hw + 0.8, hw - 0.8, -hd + 0.8, hd - 2.0, top + 0.1);
            for i in 0..2 {
                let u = if i == 0 { -w * 0.23 } else { w * 0.23 };
                for j in 0..2 {
                    let v = if j == 0 { -d * 0.24 } else { d * 0.16 };
                    k.round(b, MAT_PLAIN, c.stone, u, v, 3.6, 3.2, top, h, 1.0, 6);
                }
                k.face(b, MAT_PLAIN, c.black, u - 1.2, u + 1.2, hd - 1.1, 24.5, 26.8);
            }
        }
        FRIDGE if hollow => {
            k.cube(b, MAT_PLAIN, c.black, -hw + 1.0, hw - 1.0, -hd, hd - 3.0, 0.0, 2.0);
            let white = c.white.scaled(0.93);
            k.cube(b, MAT_ENAMEL, white, -hw, hw, -hd, -hd + 1.0, 2.0, h);
            k.cube(b, MAT_ENAMEL, c.white, -hw, -hw + 1.4, -hd + 1.0, hd - 2.0, 2.0, h);
            k.cube(b, MAT_ENAMEL, c.white, hw - 1.4, hw, -hd + 1.0, hd - 2.0, 2.0, h);
            k.cube(b, MAT_ENAMEL, white, -hw + 1.4, hw - 1.4, -hd + 1.0, hd - 2.0, 2.0, 3.5);
            k.cube(b, MAT_ENAMEL, c.white, -hw + 1.4, hw - 1.4, -hd + 1.0, hd - 2.0, h - 1.0, h);
            let mut tops: Vec<f64> = Vec::new();
            boards(FRIDGE, w, h, &mut tops);
            for i in 0..tops.len() {
                let col = if i == 2 { c.white } else { c.steel };
                k.cube(b, MAT_ENAMEL, col, -hw + 1.4, hw - 1.4, -hd + 1.0, hd - 2.4, tops[i] - 1.0, tops[i]);
            }
        }
        FRIDGE => {
            k.cube(b, MAT_PLAIN, c.black, -hw + 1.0, hw - 1.0, -hd, hd - 3.0, 0.0, 2.0);
            k.cube(b, MAT_ENAMEL, c.white, -hw, hw, -hd, hd - 2.0, 2.0, h);
            let split = h * 0.62;
            k.cube(b, MAT_ENAMEL, c.white, -hw + 0.3, hw - 0.3, hd - 2.0, hd - 1.0, 2.5, split - 0.4);
            k.cube(b, MAT_ENAMEL, c.white, -hw + 0.3, hw - 0.3, hd - 2.0, hd - 1.0, split + 0.4, h - 0.5);
            k.cube(b, MAT_ENAMEL, c.steel, -hw + 2.0, -hw + 3.4, hd - 1.0, hd, split - 16.0, split - 3.0);
            k.cube(b, MAT_ENAMEL, c.steel, -hw + 2.0, -hw + 3.4, hd - 1.0, hd, split + 3.0, split + 13.0);
        }
        BATH => {
            let rim = h - 3.0;
            k.cube(b, MAT_ENAMEL, c.white, -hw, hw, -hd, -hd + 4.0, 0.0, rim);
            k.cube(b, MAT_ENAMEL, c.white, -hw, hw, hd - 4.0, hd, 0.0, rim);
            k.cube(b, MAT_ENAMEL, c.white, -hw, -hw + 4.0, -hd + 4.0, hd - 4.0, 0.0, rim);
            k.cube(b, MAT_ENAMEL, c.white, hw - 4.0, hw, -hd + 4.0, hd - 4.0, 0.0, rim);
            // empty: nobody has run a bath here for a long time. A dull bottom, the plug hole by the tap and a rusty run down to it
            k.top(b, MAT_ENAMEL, c.white.scaled(0.84), -hw + 4.0, hw - 4.0, -hd + 4.0, hd - 4.0, 4.0);
            k.top(b, MAT_PLAIN, pal.hex(0xa08c70), -hw + 4.0, -hw + 9.0, -0.8, 0.8, 4.15);
            k.top(b, MAT_PLAIN, c.black, -hw + 9.0, -hw + 11.5, -1.25, 1.25, 4.15);
            k.cube(b, MAT_ENAMEL, c.steel, -hw + 1.0, -hw + 3.0, -1.0, 1.0, rim, h);
            k.cube(b, MAT_ENAMEL, c.steel, -hw + 3.0, -hw + 7.0, -1.0, 1.0, h - 1.2, h);
        }
        TOILET => {
            k.cube(b, MAT_ENAMEL, c.white, -hw + 1.0, hw - 1.0, -hd, -hd + 6.5, 10.0, h - 1.5);
            k.cube(b, MAT_ENAMEL, c.white, -hw + 0.5, hw - 0.5, -hd, -hd + 7.0, h - 1.5, h);
            let r = (w * 0.42).min((d - 7.0) * 0.5);
            let v = hd - r * 1.2;
            k.cube(b, MAT_ENAMEL, c.white, -3.5, 3.5, -hd + 1.0, v, 0.0, 10.0);
            k.round(b, MAT_ENAMEL, c.white, 0.0, v, r * 0.65, r, 0.0, 12.0, 1.2, 8);
            k.round(b, MAT_ENAMEL, c.linen, 0.0, v, r, r, 12.0, 13.5, 1.2, 8);
            k.round(b, MAT_PLAIN, c.steel, 0.0, v, r * 0.55, r * 0.55, 13.5, 13.7, 1.2, 8);
        }
        BASIN => {
            let rim = h - 5.0;
            k.cube(b, MAT_ENAMEL, c.white, -3.0, 3.0, -hd + 2.0, -hd + 8.0, 0.0, rim - 6.0);
            // a bowl, empty as the bath is
            k.cube(b, MAT_ENAMEL, c.white, -hw, hw, -hd, -hd + 5.0, rim - 6.0, rim);
            k.cube(b, MAT_ENAMEL, c.white, -hw, hw, hd - 2.5, hd, rim - 6.0, rim);
            k.cube(b, MAT_ENAMEL, c.white, -hw, -hw + 3.0, -hd + 5.0, hd - 2.5, rim - 6.0, rim);
            k.cube(b, MAT_ENAMEL, c.white, hw - 3.0, hw, -hd + 5.0, hd - 2.5, rim - 6.0, rim);
            k.cube(b, MAT_ENAMEL, c.white.scaled(0.84), -hw + 3.0, hw - 3.0, -hd + 5.0, hd - 2.5, rim - 6.0, rim - 4.5);
            k.top(b, MAT_PLAIN, c.black, -1.0, 1.0, -1.0, 1.0, rim - 4.35);
            k.cube(b, MAT_ENAMEL, c.steel, -0.9, 0.9, -hd + 1.5, -hd + 3.3, rim, h);
            k.cube(b, MAT_ENAMEL, c.steel, -0.9, 0.9, -hd + 3.3, -hd + 7.0, h - 1.4, h);
        }
        FLOOR_LAMP => lamp(&k, b, &c, h - 11.0),
        PLANT => plant(&k, b, &c, p.tint),
        PICTURE => picture(&k, b, &c, pal, p.tint),
        MIRROR => {
            k.cube(b, MAT_WOOD, c.wood_dark, -hw, hw, -hd, hd - 0.4, 0.0, h);
            k.face(b, MAT_GLASS, pal.hex(0xbcd3de), -hw + 1.5, hw - 1.5, hd - 0.3, 1.5, h - 1.5);
            k.face(b, MAT_PLAIN, pal.hex(0xdcebf0), -hw * 0.5, -hw * 0.3, hd - 0.2, 4.0, h - 4.0);
        }
        SHOE_CABINET => {
            k.cabinet(b, p.kind, hollow, c.wood, c.wood_light, c.black, c.wood_dark, MAT_WOOD);
            k.round(b, MAT_ENAMEL, c.accent, -hw * 0.45, 0.0, 2.2, 3.5, h - 3.0, h, 1.0, 6);
        }
        COAT_STAND => {
            k.round(b, MAT_WOOD, c.wood_dark, 0.0, 0.0, hw * 0.8, hw * 0.3, 0.0, 3.0, 1.0, 6);
            k.cube(b, MAT_WOOD, c.wood_dark, -1.0, 1.0, -1.0, 1.0, 3.0, h);
            k.cube(b, MAT_WOOD, c.wood_dark, -hw * 0.7, hw * 0.7, -0.6, 0.6, h - 5.0, h - 3.6);
            k.cube(b, MAT_WOOD, c.wood_dark, -0.6, 0.6, -hd * 0.7, hd * 0.7, h - 8.0, h - 6.6);
            // a coat hung on one side
            k.cube(b, MAT_PLAIN, other, -hw * 0.75, hw * 0.75, 1.0, hd * 0.8, h - 28.0, h - 7.0);
            k.cube(b, MAT_PLAIN, other.scaled(0.85), -hw * 0.5, hw * 0.5, 1.2, hd * 0.9, h - 11.0, h - 7.5);
        }
        _ => k.cube(b, MAT_TILE, c.stone, -hw, hw, -hd, hd, 0.0, h),
    }
    b.mat = was;
}
