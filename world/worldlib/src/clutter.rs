// clutter - what people who left in a hurry did not take with them, in the rooms of the richer look (docs/design/bleak.md): radiators
// under the windows, a torn curtain, a bare bulb, a carpet on the wall, boxes, papers, plaster off the ceiling. It is only drawn. Nothing
// collides with it and nobody can pick it up, and no piece, loot, layout or chunk mesh knows of it: a house's clutter has a mesh of its
// own (worldvk's clutterdraw.rs).
//
// Every thing has a roll of its own, by the lot's place, the storey, the room's number and what it is, so the same house has the same
// clutter on every machine. `place` works out what a house has; `stays` leaves out of that what the house as it is now has no room for
// (boards on a window, a broken wall, a piece a file put there, a place where loot lies), so that such a change moves nothing else.
// Everything is in the house's own frame, as housewalk.rs has it: `a` across the front, `f` forward, `z` the height.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_INDOOR, MAT_LIT, MAT_PLASTER, MAT_WOOD};
use fang::color::Color;
use fang::math::Vec3;
use worldgen::civic::{POLICE, SCHOOL};
use worldgen::furnish::{front_of, Piece, BED, PLACED, SOFA};
use worldgen::hash::mix;
use worldgen::houseplan::{HousePlan, ROOM_BATHROOM, ROOM_BEDROOM, ROOM_HALL, ROOM_KITCHEN, ROOM_LIVING};
use worldgen::organic_rng::{js_cos, js_sin};
use worldgen::outposts::BASE;

use crate::civicrooms;
use crate::flats;
use crate::furniture;
use crate::gfx::Pal;
use crate::housewalk::{self, piece_block, Block, Cut, HouseWalk, DOOR_H, OUTER_T};
use crate::nightlights;
use crate::oldshelves::{book, Binding};
use crate::pieces::furniture_stamp;
use crate::roompaint;
use crate::shapes::{quad_pts, tri_pts};
use crate::solids::{face, loft, Here};
use crate::town::{Frame, HouseSpec};
use crate::upkeep;
use crate::world::World;

pub const STOREY_TRIS: usize = 2600; // the most for one storey,
pub const HOUSE_TRIS: usize = 5200; // and for a whole house

// What a thing is.
pub const RADIATOR: u8 = 0;
pub const CURTAIN: u8 = 1;
pub const BULB: u8 = 2;
pub const CARPET: u8 = 3;
pub const SWITCH: u8 = 4;
pub const SHELF: u8 = 5;
pub const HOOKS: u8 = 6;
pub const CLOCK: u8 = 7;
pub const CALENDAR: u8 = 8;
pub const BOX: u8 = 9;
pub const PAPERS: u8 = 10;
pub const BOOKS: u8 = 11;
pub const SUITCASE: u8 = 12;
pub const CLOTHES: u8 = 13;
pub const SHOES: u8 = 14;
pub const BUCKET: u8 = 15;
pub const ROLL: u8 = 16; // a rolled carpet
pub const BOARDS: u8 = 17;
pub const CHAIR: u8 = 18;
pub const CROCKERY: u8 = 19;
pub const PLASTER: u8 = 20;
pub const GLASS: u8 = 21;

pub const NAMES: [&str; 22] = ["radiator", "curtain", "bulb", "carpet", "switch", "shelf", "hooks", "clock", "calendar", "box", "papers", "books", "suitcase", "clothes", "shoes", "bucket", "roll", "boards", "chair", "crockery", "plaster", "glass"];

const ABOVE: f64 = 0.35; // flat things lie this far over the floor at the least

// A side of a thing: a triangle or a quad, and a point behind it.
#[derive(Clone, Copy)]
pub struct Face {
    pub p: [[f64; 3]; 4], // a, f, z
    pub corners: usize,   // 3 or 4
    pub inside: [f64; 3],
    pub col: Color,
    pub mat: u8,
}

// One thing of one room.
pub struct Item {
    pub kind: u8,
    pub floor: usize,
    pub room: usize,
    pub rank: u8,          // the lowest are put in first when a storey's triangles run short
    pub parts: Vec<Block>, // the boxes it takes up
    pub faces: Vec<Face>,
}

impl Item {
    pub fn tris(&self) -> usize {
        let mut n = 0;
        for i in 0..self.faces.len() {
            n += self.faces[i].corners - 2;
        }
        n
    }
}

// A place where something that can be picked up lies, in the world: nothing comes within `r` of it.
#[derive(Clone, Copy)]
pub struct Keep {
    pub x: f64,
    pub y: f64,
    pub z0: f64,
    pub z1: f64,
    pub r: f64,
}

// Is this a building whose rooms have clutter? The homes, and of the public buildings the barracks, the police station and the school.
pub fn wanted(s: &HouseSpec) -> bool {
    s.civic == 0 || flats::is(s.civic) || s.civic == BASE || s.civic == POLICE || s.civic == SCHOOL
}

// A frame to build a thing in: `x` along one unit vector of the plan, `y` along another, `z` up from `z`.
#[derive(Clone, Copy)]
struct Pose {
    a: f64,
    f: f64,
    z: f64,
    xa: f64,
    xf: f64,
    ya: f64,
    yf: f64,
}

impl Pose {
    fn at(&self, x: f64, y: f64, z: f64) -> [f64; 3] {
        [self.a + self.xa * x + self.ya * y, self.f + self.xf * x + self.yf * y, self.z + z]
    }

    // The same frame at (x, y, z) of it, turned by `t` radians.
    fn moved(&self, x: f64, y: f64, z: f64, t: f64) -> Pose {
        let p = self.at(x, y, z);
        let (c, s) = (js_cos(t), js_sin(t));
        Pose { a: p[0], f: p[1], z: p[2], xa: self.xa * c + self.ya * s, xf: self.xf * c + self.yf * s, ya: self.ya * c - self.xa * s, yf: self.yf * c - self.xf * s }
    }
}

// The sides of a slab that are drawn.
const X0: u8 = 1;
const X1: u8 = 2;
const Y0: u8 = 4;
const Y1: u8 = 8;
const Z0: u8 = 16;
const Z1: u8 = 32;
const ALL: u8 = 63;
const STANDING: u8 = ALL - Z0; // on the floor
const HUNG: u8 = ALL - Y0; // on a wall

// A thing being built.
struct Shape {
    faces: Vec<Face>,
    parts: Vec<Block>,
    fresh: bool, // the next face starts a part of its own
}

impl Shape {
    fn new() -> Shape {
        Shape { faces: Vec::new(), parts: Vec::new(), fresh: true }
    }

    fn part(&mut self) {
        self.fresh = true;
    }

    fn face(&mut self, p: [[f64; 3]; 4], corners: usize, inside: [f64; 3], col: Color, mat: u8) {
        if self.fresh {
            self.fresh = false;
            self.parts.push(Block::new(p[0][0], p[0][0], p[0][1], p[0][1], p[0][2], p[0][2]));
        }
        let n = self.parts.len() - 1;
        let b = &mut self.parts[n];
        for i in 0..corners {
            b.a0 = b.a0.min(p[i][0]);
            b.a1 = b.a1.max(p[i][0]);
            b.f0 = b.f0.min(p[i][1]);
            b.f1 = b.f1.max(p[i][1]);
            b.z0 = b.z0.min(p[i][2]);
            b.z1 = b.z1.max(p[i][2]);
        }
        self.faces.push(Face { p: p, corners: corners, inside: inside, col: col, mat: mat });
    }

    fn quad(&mut self, q: &Pose, p: [[f64; 3]; 4], inside: [f64; 3], col: Color, mat: u8) {
        let c = [q.at(p[0][0], p[0][1], p[0][2]), q.at(p[1][0], p[1][1], p[1][2]), q.at(p[2][0], p[2][1], p[2][2]), q.at(p[3][0], p[3][1], p[3][2])];
        self.face(c, 4, q.at(inside[0], inside[1], inside[2]), col, mat);
    }

    fn tri(&mut self, q: &Pose, p: [[f64; 3]; 3], inside: [f64; 3], col: Color, mat: u8) {
        let c = [q.at(p[0][0], p[0][1], p[0][2]), q.at(p[1][0], p[1][1], p[1][2]), q.at(p[2][0], p[2][1], p[2][2])];
        self.face([c[0], c[1], c[2], c[2]], 3, q.at(inside[0], inside[1], inside[2]), col, mat);
    }

    fn slab(&mut self, q: &Pose, x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64, col: Color, mat: u8, sides: u8) {
        let mid = [(x0 + x1) * 0.5, (y0 + y1) * 0.5, (z0 + z1) * 0.5];
        if sides & X0 != 0 {
            self.quad(q, [[x0, y0, z0], [x0, y1, z0], [x0, y1, z1], [x0, y0, z1]], mid, col, mat);
        }
        if sides & X1 != 0 {
            self.quad(q, [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]], mid, col, mat);
        }
        if sides & Y0 != 0 {
            self.quad(q, [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], mid, col, mat);
        }
        if sides & Y1 != 0 {
            self.quad(q, [[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]], mid, col, mat);
        }
        if sides & Z0 != 0 {
            self.quad(q, [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0]], mid, col, mat);
        }
        if sides & Z1 != 0 {
            self.quad(q, [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], mid, col, mat);
        }
    }

    // A flat piece on a wall, `y` out from it.
    fn flat(&mut self, q: &Pose, x0: f64, x1: f64, y: f64, z0: f64, z1: f64, col: Color) {
        self.quad(q, [[x0, y, z0], [x1, y, z0], [x1, y, z1], [x0, y, z1]], [(x0 + x1) * 0.5, y - 2.0, (z0 + z1) * 0.5], col, MAT_PLAIN);
    }

    // A thin thing seen from both sides; `out`: the unit vector from its second face to its first.
    fn leaf(&mut self, q: &Pose, p: [[f64; 3]; 4], out: [f64; 3], col: Color, mat: u8) {
        let mid = [(p[0][0] + p[2][0]) * 0.5, (p[0][1] + p[2][1]) * 0.5, (p[0][2] + p[2][2]) * 0.5];
        self.quad(q, p, [mid[0] - out[0], mid[1] - out[1], mid[2] - out[2]], col, mat);
        let back = |v: [f64; 3]| [v[0] - out[0] * 0.2, v[1] - out[1] * 0.2, v[2] - out[2] * 0.2];
        self.quad(q, [back(p[0]), back(p[1]), back(p[2]), back(p[3])], [mid[0] + out[0], mid[1] + out[1], mid[2] + out[2]], col, mat);
    }

    // What was drawn in `own` below, into this frame.
    fn take(&mut self, q: &Pose, b: &Batch) {
        for t in 0..b.colors.len() {
            let v = |k: usize| b.positions[b.indices[t * 3 + k] as usize] * 100.0;
            let (p0, p1, p2) = (v(0), v(1), v(2));
            let n = (p1 - p0).cross(p2 - p0).normalized();
            let mid = (p0 + p1 + p2) * (1.0 / 3.0) - n * 0.5;
            let at = |p: Vec3| [p.x as f64, p.z as f64, p.y as f64];
            self.tri(q, [at(p0), at(p1), at(p2)], at(mid), b.colors[t], b.mats[t]);
        }
    }

    // Moves all of it by (da, df).
    fn shift(&mut self, da: f64, df: f64) {
        for n in 0..self.faces.len() {
            let q = &mut self.faces[n];
            for i in 0..4 {
                q.p[i][0] += da;
                q.p[i][1] += df;
            }
            q.inside[0] += da;
            q.inside[1] += df;
        }
        for n in 0..self.parts.len() {
            let b = &mut self.parts[n];
            b.a0 += da;
            b.a1 += da;
            b.f0 += df;
            b.f1 += df;
        }
    }
}

// The frame to draw a thing in with solids.rs, for `take`: u is its x, w its y.
fn own() -> Here {
    Here { origin: Vec3::ZERO, u: Vec3::new(0.01, 0.0, 0.0), w: Vec3::new(0.0, 0.0, 0.01), up: Vec3::new(0.0, 0.01, 0.0) }
}

// The rolls of one thing: from 0 to 1, each drawn after the other.
struct Dice {
    key: u32,
    n: u32,
}

impl Dice {
    fn new(key: u32, salt: u32) -> Dice {
        Dice { key: mix(key, salt), n: 0 }
    }

    fn next(&mut self) -> f64 {
        self.n += 1;
        (mix(self.key, self.n) >> 8) as f64 / 16777216.0
    }

    fn between(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next()
    }

    fn of(&mut self, list: &[u32]) -> u32 {
        list[((self.next() * list.len() as f64) as usize).min(list.len() - 1)]
    }
}

// A stretch of wall that looks into a room: `along_i` it runs along `a`, its face at `v`, the room towards `dir` of it, from u0 to u1.
#[derive(Clone, Copy)]
struct Stretch {
    along_i: bool,
    v: f64,
    dir: f64,
    u0: f64,
    u1: f64,
}

impl Stretch {
    // The frame at `u` of its face, on the floor: x along the wall, y into the room.
    fn pose(&self, u: f64, floor: f64) -> Pose {
        if self.along_i {
            Pose { a: u, f: self.v, z: floor, xa: 1.0, xf: 0.0, ya: 0.0, yf: self.dir }
        } else {
            Pose { a: self.v, f: u, z: floor, xa: 0.0, xf: 1.0, ya: self.dir, yf: 0.0 }
        }
    }
}

// What a thing may not be in.
struct Storey {
    k: usize,
    floor: f64,
    ceil: f64,
    solid: Vec<Block>,   // nothing is in these: walls, furniture, built-in things, stairs, leaves, doorways
    windows: Vec<Block>, // nothing but a curtain is in these
    swings: Vec<Block>,  // nothing that stands on the floor is in these: where doors swing and one walks through them
}

fn meet(a: &Block, b: &Block) -> bool {
    a.a0 < b.a1 - 0.05 && b.a0 < a.a1 - 0.05 && a.f0 < b.f1 - 0.05 && b.f0 < a.f1 - 0.05 && a.z0 < b.z1 - 0.05 && b.z0 < a.z1 - 0.05
}

fn grown(b: &Block, by: f64) -> Block {
    Block::new(b.a0 - by, b.a1 + by, b.f0 - by, b.f1 + by, b.z0, b.z1)
}

// The box round a hole: `long` beside it, `deep` before and behind its wall, from `z0` to `z1`.
fn about(c: &Cut, long: f64, deep: f64, z0: f64, z1: f64) -> Block {
    if c.along_i {
        Block::new(c.lo - long, c.hi + long, c.t0 - deep, c.t1 + deep, z0, z1)
    } else {
        Block::new(c.t0 - deep, c.t1 + deep, c.lo - long, c.hi + long, z0, z1)
    }
}

fn storey_of(h: &HouseWalk, pieces: &Vec<Piece>, k: usize) -> Storey {
    let s = &h.spec;
    let (floor, ceil) = (h.floor_z(k), h.ceil_z(k));
    let mut t = Storey { k: k, floor: floor, ceil: ceil, solid: Vec::new(), windows: Vec::new(), swings: Vec::new() };
    for i in 0..h.walls.len() {
        if h.walls[i].floor == k {
            t.solid.push(grown(&h.walls[i].b, 0.3));
        }
    }
    for i in 0..h.cuts.len() {
        let c = h.cuts[i];
        if c.floor != k {
            continue;
        }
        if c.door {
            t.solid.push(about(&c, 6.0, 4.0, floor, c.z1 + 7.0));
            let w = c.hi - c.lo;
            t.swings.push(about(&c, 14.0, w + 8.0, floor, floor + DOOR_H));
        } else {
            t.windows.push(about(&c, 5.5, 6.0, c.z0 - 2.6, c.z1 + 6.0));
        }
    }
    // the leaves where they stand open; a leaf that swings right round sweeps beside its hinge too
    for i in 0..h.leaves.len() {
        if h.leaves[i].floor == k {
            t.solid.push(grown(&h.leaves[i].b, 3.0));
        }
    }
    for i in 0..h.doors.len() {
        let d = &h.doors[i];
        let c = h.cuts[d.cut];
        if c.floor != k {
            continue;
        }
        t.solid.push(grown(&d.rest, 3.0));
        if d.flat {
            t.swings.push(about(&c, c.hi - c.lo + 6.0, c.hi - c.lo + 6.0, floor, floor + DOOR_H));
        }
    }
    for i in 0..pieces.len() {
        let p = &pieces[i];
        if p.floor != k || p.state == PLACED {
            continue;
        }
        let b = piece_block(s, p);
        t.solid.push(grown(&b, 1.5));
        // what opens needs room before it
        if furniture::opens(p.kind) {
            let (x, y) = front_of(p.turn);
            t.swings.push(Block::new(b.a0 + 18.0 * x.min(0.0), b.a1 + 18.0 * x.max(0.0), b.f0 + 18.0 * y.min(0.0), b.f1 + 18.0 * y.max(0.0), floor, floor + DOOR_H));
        }
    }
    for i in 0..h.pieces.len() {
        t.solid.push(grown(&h.pieces[i], 1.5));
    }
    let (a, f) = (s.shift - s.w * 0.5, s.front_b - s.d);
    let built = civicrooms::in_the_way(s);
    for i in 0..built.len() {
        let q = &built[i];
        if q.floor == k {
            t.solid.push(grown(&Block::new(a + q.r.x0, a + q.r.x1, f + q.r.y0, f + q.r.y1, floor + q.z0, floor + q.z1), 1.5));
        }
    }
    // a flight that goes up from here, and the hole of the one that comes up
    for i in 0..h.stairs.len() {
        let q = &h.stairs[i];
        if q.floor == k || q.floor + 1 == k {
            t.solid.push(Block::new(q.b.a0 - 6.0, q.b.a1 + 6.0, q.b.f0 - 6.0, q.b.f1 + 6.0, floor, ceil));
        }
    }
    for i in 0..h.rails.len() {
        if h.rails[i].floor == k {
            let b = h.rails[i].b;
            t.solid.push(Block::new(b.a0 - 2.0, b.a1 + 2.0, b.f0 - 2.0, b.f1 + 2.0, floor, ceil));
        }
    }
    t
}

fn room_at(h: &HouseWalk, plan: &HousePlan, k: usize, a: f64, f: f64) -> i32 {
    plan.floors[k].room_at((a - h.a0) * (plan.cw as f64) / h.spec.w, (f - h.f0) * (plan.ch as f64) / h.spec.d, plan.cw, plan.ch)
}

// Is there room for a thing? `window`: it is one that hangs before a window.
fn fits(h: &HouseWalk, plan: &HousePlan, t: &Storey, room: usize, q: &Shape, window: bool, placed: &Vec<Item>) -> bool {
    for n in 0..q.parts.len() {
        let b = &q.parts[n];
        if b.a0 < h.a0 + OUTER_T + 0.1 || b.a1 > h.a1 - OUTER_T - 0.1 || b.f0 < h.f0 + OUTER_T + 0.1 || b.f1 > h.f1 - OUTER_T - 0.1 || b.z0 < t.floor + ABOVE - 0.05 || b.z1 > t.ceil - 0.2 {
            return false;
        }
        for i in 0..5 {
            let (a, f) = if i == 4 { ((b.a0 + b.a1) * 0.5, (b.f0 + b.f1) * 0.5) } else { (if i % 2 == 0 { b.a0 } else { b.a1 }, if i < 2 { b.f0 } else { b.f1 }) };
            if room_at(h, plan, t.k, a, f) != room as i32 {
                return false;
            }
        }
        for i in 0..t.solid.len() {
            if meet(b, &t.solid[i]) {
                return false;
            }
        }
        for i in 0..t.windows.len() {
            if !window && meet(b, &t.windows[i]) {
                return false;
            }
        }
        // (a thing high on the wall is out of a door's way)
        for i in 0..t.swings.len() {
            if b.z0 < t.floor + 20.0 && meet(b, &t.swings[i]) {
                return false;
            }
        }
        for i in 0..placed.len() {
            if placed[i].floor != t.k {
                continue;
            }
            for m in 0..placed[i].parts.len() {
                if meet(&grown(&placed[i].parts[m], 0.6), b) {
                    return false;
                }
            }
        }
    }
    // (a room need not be a rectangle)
    for n in 0..q.faces.len() {
        for i in 0..q.faces[n].corners {
            if room_at(h, plan, t.k, q.faces[n].p[i][0], q.faces[n].p[i][1]) != room as i32 {
                return false;
            }
        }
    }
    true
}

// The stretches of the walls of storey k that look into room r.
fn stretches(h: &HouseWalk, plan: &HousePlan, k: usize, r: usize, out: &mut Vec<Stretch>) {
    out.clear();
    for i in 0..h.walls.len() {
        let w = h.walls[i];
        if w.floor != k {
            continue;
        }
        let (lo, hi) = if w.along_i { (w.b.a0, w.b.a1) } else { (w.b.f0, w.b.f1) };
        for side in 0..2 {
            let dir = if side == 0 { -1.0 } else { 1.0 };
            let v = if w.along_i { if side == 0 { w.b.f0 } else { w.b.f1 } } else if side == 0 { w.b.a0 } else { w.b.a1 };
            let mut from = lo;
            let mut open = false;
            let mut u = lo + 1.0;
            while u < hi + 2.0 {
                let (a, f) = if w.along_i { (u, v + dir * 2.0) } else { (v + dir * 2.0, u) };
                let here = u < hi - 0.5 && h.inside_footprint(a, f) && !h.wall_at(k, a, f) && room_at(h, plan, k, a, f) == r as i32;
                if here && !open {
                    from = u;
                    open = true;
                }
                if !here && open {
                    if u - from >= 12.0 {
                        out.push(Stretch { along_i: w.along_i, v: v, dir: dir, u0: from - 1.0, u1: u - 1.0 });
                    }
                    open = false;
                }
                u += 2.0;
            }
        }
    }
}

// The parts of those stretches at whose foot nothing stands.
fn cleared(list: &Vec<Stretch>, t: &Storey, placed: &Vec<Item>, out: &mut Vec<Stretch>) {
    let mut blocks: Vec<Block> = Vec::new();
    blocks.extend_from_slice(&t.solid);
    blocks.extend_from_slice(&t.swings);
    for i in 0..placed.len() {
        if placed[i].floor == t.k {
            blocks.extend_from_slice(&placed[i].parts);
        }
    }
    out.clear();
    let mut free: Vec<(f64, f64)> = Vec::new();
    for i in 0..list.len() {
        let w = list[i];
        free.clear();
        free.push((w.u0, w.u1));
        for n in 0..blocks.len() {
            let b = &blocks[n];
            let (v0, v1, u0, u1) = if w.along_i { (b.f0, b.f1, b.a0, b.a1) } else { (b.a0, b.a1, b.f0, b.f1) };
            let (near, far) = if w.dir > 0.0 { (v0 - w.v, v1 - w.v) } else { (w.v - v1, w.v - v0) };
            if far < 0.5 || near > 9.0 || b.z0 > t.floor + 12.0 {
                continue;
            }
            let mut m = 0;
            while m < free.len() {
                let (lo, hi) = free[m];
                if u1 <= lo || u0 >= hi {
                    m += 1;
                    continue;
                }
                free.remove(m);
                if u1 < hi {
                    free.insert(m, (u1, hi));
                }
                if u0 > lo {
                    free.insert(m, (lo, u0));
                    m += 1;
                }
            }
        }
        for n in 0..free.len() {
            if free[n].1 - free[n].0 >= 14.0 {
                out.push(Stretch { along_i: w.along_i, v: w.v, dir: w.dir, u0: free[n].0, u1: free[n].1 });
            }
        }
    }
}

// A stretch by its length, and a place on it for something `half` wide on either side; half of them by an end.
fn spot_on(list: &Vec<Stretch>, dice: &mut Dice, half: f64) -> Option<(Stretch, f64)> {
    let mut all = 0.0;
    for i in 0..list.len() {
        all += (list[i].u1 - list[i].u0 - 2.0 * half).max(0.0);
    }
    if all <= 0.0 {
        return None;
    }
    let mut at = dice.next() * all;
    for i in 0..list.len() {
        let q = list[i];
        let free = (q.u1 - q.u0 - 2.0 * half).max(0.0);
        if at < free {
            let end = dice.next();
            let u = if end < 0.22 { q.u0 + half + 0.5 } else if end < 0.44 { q.u1 - half - 0.5 } else { q.u0 + half + at };
            return Some((q, u));
        }
        at -= free;
    }
    None
}

// A window of a room: the hole, and its inner face from the hole's one side to the other.
#[derive(Clone, Copy)]
struct Window {
    c: Cut,
    wall: Stretch,
}

// ---- the things. Each is built about (0, 0) of its frame: x along the wall it was put by, y away from it, z up from the floor.

fn radiator(pal: &Pal, w: &Window, floor: f64, ceil: f64, pipe_at: f64, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let mid = (w.c.lo + w.c.hi) * 0.5;
    let q = w.wall.pose(mid, floor);
    let ribs = (((w.c.hi - w.c.lo - 8.0) / 5.0) as i32).max(5).min(7);
    let half = ribs as f64 * 5.0 * 0.5;
    // it fits under the board inside the sill
    let top = (w.c.z0 - floor - 3.0).min(27.0);
    let iron = pal.hex(dice.of(&[0x9d9a87, 0x8c8d84, 0xa29c85]));
    let dark = iron.scaled(0.82);
    for i in 0..ribs {
        let x = -half + i as f64 * 5.0 + 0.9;
        s.slab(&q, x, x + 3.2, 1.0, 4.6, 2.6, top, iron, MAT_PLAIN, X0 | X1 | Y1);
    }
    for z in [4.6, top - 4.0] {
        s.slab(&q, -half - 1.0, half + 1.0, 1.8, 3.4, z, z + 1.6, dark, MAT_PLAIN, Y1 | Z1);
    }
    if pipe_at != 0.0 {
        let rust = pal.hex(0x87705c);
        // along the wall to the side, and up it
        let out = pipe_at;
        let (x0, x1) = if out > 0.0 { (half + 1.0, out + 0.8) } else { (out - 0.8, -half - 1.0) };
        s.part();
        s.slab(&q, x0, x1, 1.9, 3.3, top - 3.9, top - 2.5, rust, MAT_PLAIN, Y1 | Z1 | Z0);
        s.part();
        s.slab(&q, out - 0.8, out + 0.8, 0.9, 2.5, top - 3.9, ceil - floor - 0.4, rust, MAT_PLAIN, X0 | X1 | Y1);
    }
    s
}

fn curtain(pal: &Pal, w: &Window, floor: f64, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let width = w.c.hi - w.c.lo;
    let q = w.wall.pose((w.c.lo + w.c.hi) * 0.5, floor);
    let z = w.c.z1 - floor + 3.0;
    let rod = pal.hex(0x5d5348);
    let side = if dice.next() < 0.5 { -1.0 } else { 1.0 };
    // the rod; some have come off their hook at the far end
    let drop = if dice.next() < 0.3 { dice.between(9.0, 17.0) } else { 0.0 };
    let (near, far) = (side * (width * 0.5 + 5.0), -side * (width * 0.5 + 4.0));
    for dz in [0.0, 1.0] {
        let y = if dz == 0.0 { 5.0 } else { 4.6 };
        s.quad(&q, [[near, y, z + dz], [far, y, z + dz - drop], [far, y, z + dz - drop + 0.8], [near, y, z + dz + 0.8]], [0.0, 0.0, z - drop * 0.5], rod, MAT_PLAIN);
    }
    // the cloth, in folds: no more than a third of the opening. It is gathered below, and torn.
    let cloth = pal.hex(dice.of(&[0x8b7c64, 0x717765, 0x816b66, 0x968d73, 0x6d7478, 0x8d6f55]));
    let wide = width * dice.between(0.22, 0.31) + 5.0;
    let long = if dice.next() < 0.6 { dice.between(13.0, 18.0) } else { dice.between(28.0, 40.0) };
    let folds = 5;
    let gather = dice.between(0.6, 0.85);
    let top = |i: usize| near - side * (0.6 + wide * i as f64 / folds as f64);
    let depth = |i: usize| if i % 2 == 0 { 5.3 } else { 8.6 };
    let mut low = [(0.0, 0.0); 6];
    for i in 0..folds + 1 {
        let z0 = long + if i % 2 == 0 { dice.between(-3.0, 4.0) } else { dice.between(3.0, 12.0) };
        low[i] = (near - side * (0.6 + wide * gather * i as f64 / folds as f64), z0);
    }
    for i in 0..folds {
        let (x0, x1) = (top(i), top(i + 1));
        let (y0, y1) = (depth(i), depth(i + 1));
        let col = if i % 2 == 0 { cloth.scaled(1.08) } else { cloth.scaled(0.7) };
        s.leaf(&q, [[low[i].0, y0, low[i].1], [low[i + 1].0, y1, low[i + 1].1], [x1, y1, z - 0.3], [x0, y0, z - 0.3]], [0.0, 1.0, 0.0], col, MAT_PLAIN);
        // a rag of it hangs on below
        if i % 2 == 0 && dice.next() < 0.6 {
            let tip = [(low[i].0 + low[i + 1].0) * 0.5 + dice.between(-2.0, 2.0), (y0 + y1) * 0.5, low[i].1.min(low[i + 1].1) - dice.between(5.0, 10.0)];
            let a = [low[i].0, y0, low[i].1];
            let b = [low[i + 1].0, y1, low[i + 1].1];
            s.tri(&q, [a, b, tip], [tip[0], tip[1] - 2.0, tip[2]], col, MAT_PLAIN);
            s.tri(&q, [[a[0], a[1] - 0.2, a[2]], [b[0], b[1] - 0.2, b[2]], [tip[0], tip[1] - 0.2, tip[2]]], [tip[0], tip[1] + 2.0, tip[2]], col, MAT_PLAIN);
        }
    }
    s
}

fn bulb(pal: &Pal, q: &Pose, high: f64, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let cable = pal.hex(0x34322e);
    let kind = dice.next();
    let low = high - dice.between(13.0, 20.0);
    // the cable, two flat strips across one another
    let top = high - 0.3;
    s.quad(q, [[-0.4, 0.0, low + 2.0], [0.4, 0.0, low + 2.0], [0.4, 0.0, top], [-0.4, 0.0, top]], [0.0, -1.0, (low + top) * 0.5], cable, MAT_PLAIN);
    s.quad(q, [[0.0, -0.4, low + 2.0], [0.0, 0.4, low + 2.0], [0.0, 0.4, top], [0.0, -0.4, top]], [-1.0, 0.0, (low + top) * 0.5], cable, MAT_PLAIN);
    s.slab(q, -1.3, 1.3, -1.3, 1.3, low - 0.4, low + 2.0, cable, MAT_PLAIN, X0 | X1 | Y0 | Y1);
    // the glass
    let glass = pal.hex(0xb6ad8c);
    let ring = [[2.4, 0.0], [-1.2, 2.1], [-1.2, -2.1]];
    for i in 0..3 {
        let (a, b) = (ring[i], ring[(i + 1) % 3]);
        s.tri(q, [[a[0], a[1], low - 3.0], [b[0], b[1], low - 3.0], [0.0, 0.0, low - 6.2]], [0.0, 0.0, low - 3.0], glass, MAT_PLAIN);
        s.tri(q, [[a[0], a[1], low - 3.0], [b[0], b[1], low - 3.0], [0.0, 0.0, low - 0.5]], [0.0, 0.0, low - 3.0], glass, MAT_PLAIN);
    }
    if kind < 0.6 {
        // a shade of enamel or of cloth, dented on one side
        let col = pal.hex(dice.of(&[0x66735f, 0xa59d86, 0x8a6f52, 0x6b7680]));
        let under = col.scaled(1.12);
        let dent = ((dice.next() * 5.0) as usize).min(4);
        let mut rim = [[0.0f64; 3]; 5];
        let mut neck = [[0.0f64; 3]; 5];
        for i in 0..5 {
            let t = i as f64 * 1.2566370614;
            let r = if i == dent { 6.5 } else { 9.5 };
            rim[i] = [r * js_cos(t), r * js_sin(t), if i == dent { low - 1.0 } else { low - 3.4 }];
            neck[i] = [2.0 * js_cos(t), 2.0 * js_sin(t), low + 1.6];
        }
        for i in 0..5 {
            let j = (i + 1) % 5;
            let lift = |p: [f64; 3]| [p[0], p[1], p[2] - 0.25];
            s.quad(q, [rim[i], rim[j], neck[j], neck[i]], [0.0, 0.0, low - 9.0], col, MAT_PLAIN);
            s.quad(q, [lift(rim[i]), lift(rim[j]), lift(neck[j]), lift(neck[i])], [0.0, 0.0, low + 12.0], under, MAT_PLAIN);
        }
    }
    s
}

// A diamond on a wall, `y` out from it, about (u, c).
fn diamond(s: &mut Shape, q: &Pose, u: f64, c: f64, dx: f64, dz: f64, y: f64, col: Color) {
    s.quad(q, [[u - dx, y, c], [u, y, c - dz], [u + dx, y, c], [u, y, c + dz]], [u, y - 2.0, c], col, MAT_PLAIN);
}

// A woven carpet hung on the wall, `wide` by `high` from `z`.
fn carpet(pal: &Pal, q: &Pose, wide: f64, z: f64, high: f64, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let field = pal.hex(dice.of(&[0x70423a, 0x6b3f43, 0x7a4c38]));
    let edge = pal.hex(0x4b3b35);
    let pale = pal.hex(0x9d8865);
    let mid = pal.hex(0x87594a);
    let (x, y, top, b) = (wide * 0.5, 0.45, z + high, 3.6);
    // the border round it, the field, and the figures on the field
    s.flat(q, -x, x, y, z, z + b, edge);
    s.flat(q, -x, x, y, top - b, top, edge);
    s.flat(q, -x, -x + b, y, z + b, top - b, edge);
    s.flat(q, x - b, x, y, z + b, top - b, edge);
    s.flat(q, -x + b, -x + b + 1.4, y, z + b, top - b, pale);
    s.flat(q, x - b - 1.4, x - b, y, z + b, top - b, pale);
    s.flat(q, -x + b + 1.4, x - b - 1.4, y, z + b, top - b, field);
    let c = z + high * 0.5;
    let (dx, dz) = (wide * 0.2, high * 0.3);
    diamond(&mut s, q, 0.0, c, dx, dz, 0.8, pale);
    diamond(&mut s, q, 0.0, c, dx * 0.55, dz * 0.55, 1.15, mid);
    for side in [-1.0, 1.0] {
        diamond(&mut s, q, side * wide * 0.29, c, dx * 0.4, dz * 0.5, 0.8, mid);
    }
    // the fringe
    let thread = pal.hex(0x91846b);
    let n = 9;
    for i in 0..n {
        let u = -x + (i as f64 + 0.5) * wide / n as f64;
        s.tri(q, [[u - 1.2, y, z - 0.05], [u + 1.2, y, z - 0.05], [u + dice.between(-0.8, 0.8), y, z - 3.2]], [u, y - 2.0, z - 1.0], thread, MAT_PLAIN);
    }
    s
}

fn switch(pal: &Pal, q: &Pose) -> Shape {
    let mut s = Shape::new();
    s.slab(q, -1.7, 1.7, 0.3, 1.2, 40.0, 44.6, pal.hex(0x9c9583), MAT_PLAIN, X0 | X1 | Y1 | Z1);
    s.flat(q, -0.7, 0.7, 1.55, 41.2, 43.4, pal.hex(0x4a453c));
    s
}

fn shelf(pal: &Pal, q: &Pose, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let wood = pal.hex(dice.of(&[0x6e5843, 0x7a6750, 0x86826f]));
    let z = dice.between(45.0, 51.0);
    s.slab(q, -12.0, 12.0, 0.3, 6.4, z, z + 1.3, wood, MAT_WOOD, HUNG);
    for x in [-9.0, 9.0] {
        for side in [-0.5, 0.5] {
            s.tri(q, [[x + side, 0.3, z - 0.05], [x + side, 5.0, z - 0.05], [x + side, 0.3, z - 5.0]], [x, 1.0, z - 1.0], wood, MAT_PLAIN);
        }
    }
    // old jars, empty and grey with dust
    let mut x = -10.5;
    while x < 7.0 {
        let wide = dice.between(2.6, 3.8);
        if dice.next() < 0.75 {
            let tall = dice.between(3.4, 5.6);
            let glass = pal.hex(dice.of(&[0x767f77, 0x6f7a7c, 0x837d68]));
            s.slab(q, x, x + wide, 1.6, 1.6 + wide, z + 1.55, z + 1.55 + tall, glass, MAT_PLAIN, STANDING);
            s.slab(q, x + 0.4, x + wide - 0.4, 2.0, 1.2 + wide, z + 1.8 + tall, z + 2.6 + tall, pal.hex(0x6b625a), MAT_PLAIN, STANDING);
        }
        x += wide + dice.between(1.0, 3.0);
    }
    s
}

fn hooks(pal: &Pal, q: &Pose, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let wood = pal.hex(dice.of(&[0x5f4b3a, 0x74684f]));
    s.slab(q, -15.0, 15.0, 0.3, 1.3, 48.0, 51.6, wood, MAT_WOOD, X0 | X1 | Y1 | Z1);
    let iron = pal.hex(0x3f3d3a);
    let gone = if dice.next() < 0.5 { 1 } else { 9 }; // (one is missing)
    for i in 0..5 {
        let x = -12.0 + 6.0 * i as f64;
        if i == gone {
            continue;
        }
        s.quad(q, [[x - 0.6, 1.4, 49.6], [x + 0.6, 1.4, 49.6], [x + 0.6, 4.0, 48.8], [x - 0.6, 4.0, 48.8]], [x, 2.0, 44.0], iron, MAT_PLAIN);
        s.quad(q, [[x - 0.6, 4.0, 48.8], [x + 0.6, 4.0, 48.8], [x + 0.6, 4.3, 51.8], [x - 0.6, 4.3, 51.8]], [x, 1.0, 50.0], iron, MAT_PLAIN);
    }
    s
}

// A corner of a clock's face, `r` from its middle at height `z`.
fn dial(i: usize, r: f64, y: f64, z: f64) -> [f64; 3] {
    let t = i as f64 * 1.0471975512;
    [r * js_cos(t), y, z + r * js_sin(t)]
}

fn clock(pal: &Pal, q: &Pose, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let rim = pal.hex(dice.of(&[0x5c4636, 0x6c7268, 0x84765c]));
    let face = pal.hex(0xaca58e);
    let dark = pal.hex(0x2f2c29);
    let z = dice.between(60.0, 68.0);
    for i in 0..6 {
        s.tri(q, [[0.0, 1.5, z], dial(i, 4.6, 1.5, z), dial(i + 1, 4.6, 1.5, z)], [0.0, -1.0, z], face, MAT_PLAIN);
        s.quad(q, [dial(i, 4.6, 1.5, z), dial(i + 1, 4.6, 1.5, z), dial(i + 1, 6.0, 1.0, z), dial(i, 6.0, 1.0, z)], [0.0, -4.0, z], rim, MAT_PLAIN);
        s.quad(q, [dial(i, 6.0, 1.0, z), dial(i + 1, 6.0, 1.0, z), dial(i + 1, 6.0, 0.3, z), dial(i, 6.0, 0.3, z)], [0.0, 0.5, z], rim, MAT_PLAIN);
    }
    // stopped
    for hand in 0..2 {
        let (len, wide, y) = if hand == 0 { (2.6, 0.5, 1.9) } else { (3.8, 0.35, 2.25) };
        let t = dice.between(0.0, 6.283185307);
        let (c, n) = (js_cos(t), js_sin(t));
        s.quad(q, [[n * wide, y, z - c * wide], [c * len + n * wide * 0.4, y, z + n * len - c * wide * 0.4], [c * len - n * wide * 0.4, y, z + n * len + c * wide * 0.4], [-n * wide, y, z + c * wide]], [0.0, y - 2.0, z], dark, MAT_PLAIN);
    }
    s
}

fn calendar(pal: &Pal, q: &Pose, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let paper = pal.hex(0xb4ad95);
    let head = pal.hex(dice.of(&[0x875448, 0x566a72, 0x6d7256]));
    let ink = pal.hex(0x6d675a);
    let z = dice.between(36.0, 42.0);
    s.flat(q, -5.0, 5.0, 0.45, z, z + 12.0, paper);
    s.flat(q, -5.0, 5.0, 0.45, z + 12.0, z + 17.0, head);
    for i in 0..3 {
        let row = z + 2.0 + 3.2 * i as f64;
        s.flat(q, -3.8, 3.8, 0.8, row, row + 1.0, ink);
    }
    s.flat(q, -0.5, 0.5, 0.8, z + 17.3, z + 19.0, ink);
    s
}

fn cardboard(pal: &Pal, q: &Pose, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let card = pal.hex(dice.of(&[0x8d7958, 0x7f6e51, 0x948265]));
    let inner = card.scaled(0.68);
    let (x, y, h) = (dice.between(7.0, 10.0), dice.between(5.5, 7.5), dice.between(8.0, 12.0));
    let q = q.moved(0.0, 0.0, 0.0, dice.between(-0.35, 0.35));
    s.slab(&q, -x, x, -y, y, ABOVE, h, card, MAT_PLAIN, X0 | X1 | Y0 | Y1);
    if dice.next() < 0.3 {
        // another, shut, on top of it
        let q = q.moved(0.0, 0.0, h, dice.between(-0.4, 0.4));
        s.slab(&q, -x * 0.75, x * 0.75, -y * 0.8, y * 0.8, 0.2, h * 0.7, card.scaled(1.07), MAT_PLAIN, ALL);
        s.slab(&q, -x * 0.75 - 0.3, x * 0.75 + 0.3, -1.1, 1.1, h * 0.7 + 0.25, h * 0.7 + 0.5, inner, MAT_PLAIN, Z1);
        return s;
    }
    // open: what one sees down inside, and the flaps
    s.slab(&q, -x + 0.3, x - 0.3, -y + 0.3, y - 0.3, ABOVE, h * 0.35, inner.scaled(0.8), MAT_PLAIN, Z1);
    for n in 0..4 {
        let (sx, sy) = if n == 0 { (-1.0, 0.0) } else if n == 1 { (1.0, 0.0) } else if n == 2 { (0.0, -1.0) } else { (0.0, 1.0) };
        let long = (if n < 2 { x } else { y }) * dice.between(0.45, 0.75);
        let lift = dice.between(-0.55, 0.9);
        let (dx, dz) = (long * js_cos(lift), long * js_sin(lift));
        let (ex, ey) = if n < 2 { (0.0, y - 0.4) } else { (x - 0.4, 0.0) };
        let (bx, by) = (sx * x, sy * y);
        let a = [bx - ex, by - ey, h + 0.15];
        let b = [bx + ex, by + ey, h + 0.15];
        let c = [bx + ex + sx * dx, by + ey + sy * dx, h + 0.15 + dz];
        let d = [bx - ex + sx * dx, by - ey + sy * dx, h + 0.15 + dz];
        s.leaf(&q, [a, b, c, d], [-sx * js_sin(lift), -sy * js_sin(lift), js_cos(lift)], card.scaled(0.94), MAT_PLAIN);
    }
    s
}

// Old newspapers or school exercise books in a bundle, tied round both ways.
fn papers(pal: &Pal, q: &Pose, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let q = q.moved(0.0, 0.0, 0.0, dice.between(-0.4, 0.4));
    let news = dice.next() < 0.65;
    let (hx, hy) = if news { (6.9, 4.9) } else { (4.4, 5.6) };
    let shades = if news { [0x9b9378, 0xa79e82, 0x8d8569, 0xb0a78c] } else { [0x6d7a68, 0x7c6a50, 0x5f6c7a, 0x7d5a4a] };
    let mut b = Batch::new();
    let h = own();
    let n = 6 + (dice.next() * 4.0) as usize;
    let mut z = ABOVE;
    let mut last = h;
    for i in 0..n {
        let t = if news { dice.between(0.55, 0.95) } else { dice.between(0.35, 0.5) };
        let on = h.moved(dice.between(-0.13, 0.13), dice.between(-0.13, 0.13), z, dice.between(-0.02, 0.02));
        let col = pal.hex(shades[(i + n) & 3]);
        if news {
            // a folded sheet: round at the fold, open at the other side
            let ring = |y: f64| vec![on.at(-hx, y, t * 0.3), on.at(-hx + 0.25, y, 0.0), on.at(hx, y, 0.0), on.at(hx, y, t), on.at(-hx + 0.25, y, t), on.at(-hx, y, t * 0.7)];
            loft(&mut b, &vec![ring(-hy), ring(hy)], true, col);
        } else {
            // a cover over its leaves
            on.block(&mut b, -hx + 0.12, hx - 0.12, -hy + 0.1, hy - 0.1, 0.0, t - 0.2, pal.hex(0xaaa288));
            on.block(&mut b, -hx, hx, -hy, hy, t - 0.08, t, col);
        }
        z += t + 0.13; // (no two sheets in one plane)
        last = Here { origin: on.at(0.0, 0.0, t + 0.12), u: on.u, w: on.w, up: on.up };
    }
    let under = last.at(0.0, 0.0, -5.0);
    let on = |up: f64, x0: f64, x1: f64, y0: f64, y1: f64, col: Color, b: &mut Batch| face(b, [last.at(x0, y0, up), last.at(x1, y0, up), last.at(x1, y1, up), last.at(x0, y1, up)], under, col);
    let print = |x0: f64, x1: f64, y0: f64, y1: f64, col: Color, b: &mut Batch| on(0.0, x0, x1, y0, y1, col, b);
    let ink = pal.hex(0x3a3732);
    if news {
        // the head of the paper, a picture, and its columns
        print(-5.9, 1.6, 3.0, 4.2, ink, &mut b);
        print(2.4, 6.2, 3.7, 4.0, ink, &mut b);
        print(2.4, 5.2, 3.1, 3.3, ink, &mut b);
        print(-6.2, 6.2, 2.5, 2.62, ink, &mut b);
        on(0.0, -6.1, -1.2, -1.9, 1.9, pal.hex(0x6f6a5c), &mut b);
        on(0.12, -4.6, -2.7, -1.9, 0.9, pal.hex(0x4a463d), &mut b);
        for c in 0..3 {
            let x = -0.7 + 2.35 * c as f64;
            for r in 0..9 {
                let y = 1.7 - 0.68 * r as f64;
                let short = if (r * 5 + c * 3) % 7 == 0 { 0.8 } else { 0.0 };
                print(x, x + 2.0 - short, y - 0.12, y + 0.12, ink.mix(pal.hex(0x9b9378), 0.35), &mut b);
            }
        }
        for r in 0..3 {
            let y = -2.6 - 0.68 * r as f64;
            print(-6.1, -1.2, y - 0.12, y + 0.12, ink.mix(pal.hex(0x9b9378), 0.35), &mut b);
        }
    } else {
        // the label of an exercise book, with a name and a class in it
        print(-2.8, 2.8, 0.9, 3.9, pal.hex(0xaea68c), &mut b);
        for r in 0..3 {
            let y = 3.2 - 0.8 * r as f64;
            on(0.12, -2.3, 2.2 - 0.9 * r as f64, y - 0.07, y + 0.07, ink, &mut b);
        }
    }
    // the string, close about the bundle both ways, and the bow that ties it
    let string = pal.hex(0x7c6a4a);
    let r = 0.15;
    let (x, y, top) = (hx + 0.3, hy + 0.3, z + 0.2);
    let at = if news { 0.8 } else { 0.0 };
    h.bar(&mut b, &[[at, -y, ABOVE], [at, -y, z - 0.35], [at, -y + 0.45, top], [at, y - 0.45, top], [at, y, z - 0.35], [at, y, ABOVE]], r, 5, string);
    h.bar(&mut b, &[[-x, 0.2, ABOVE], [-x, 0.2, z - 0.35], [-x + 0.45, 0.2, top + 0.02], [at - 0.5, 0.2, top + 0.05], [at, 0.2, top + 0.24], [at + 0.5, 0.2, top + 0.05], [x - 0.45, 0.2, top + 0.02], [x, 0.2, z - 0.35], [x, 0.2, ABOVE]], r, 5, string);
    h.lathe(&mut b, at, 0.2, &[(0.36, top + 0.1), (0.42, top + 0.32), (0.2, top + 0.52)], 6, string);
    for (sx, sy) in [(1.0, 1.0), (-1.0, 0.8)] {
        h.bar(&mut b, &[[at, 0.2, top + 0.3], [at + sx * 0.9, 0.2 + sy * 0.7, top + 0.55], [at + sx * 1.7, 0.2 + sy * 0.6, top + 0.2], [at + sx * 1.0, 0.2 + sy * 0.1, top + 0.12], [at, 0.2, top + 0.3]], 0.1, 4, string);
        h.bar(&mut b, &[[at, 0.2, top + 0.3], [at + sx * 0.7, 0.2 - sy * 1.1, top + 0.2], [at + sx * 1.1, 0.2 - sy * 2.3, top + 0.08]], 0.1, 4, string);
    }
    s.take(&q, &b);
    s
}


// Books off their shelf: some shut, one lying open.
fn books(pal: &Pal, q: &Pose, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let covers = [0x5e2f2a, 0x3c4a38, 0x2f3d4c, 0x7a6238, 0x456064];
    let mut b = Batch::new();
    let h = own();
    let n = 1 + (dice.next() * 3.0) as usize;
    for i in 0..n {
        let col = pal.hex(dice.of(&covers));
        let (along, away) = (-11.0 + 11.0 * i as f64 + dice.between(-0.3, 0.3), dice.between(-1.0, 1.0));
        let (deep, tall) = (dice.between(4.8, 6.4), dice.between(7.0, 8.6));
        let t = 1.1 + 0.45 * i as f64;
        let on = h.moved(along, away, ABOVE, dice.between(-0.5, 0.5)); // (so far apart that none is in another)
        // laid on its side: what is its height runs along x
        let lying = Here { origin: on.at(-tall * 0.5, -deep * 0.5, t), u: on.up * -1.0, w: on.w, up: on.u };
        let bound = Binding { cloth: col, ink: pal.hex(0xa89058), way: (dice.next() * 5.0) as usize };
        book(&lying, &mut b, t, deep, tall, &bound, pal.hex(0xa99d7c));
        // the title on its cover, and a frame about it
        let mid = on.at(0.0, 0.0, 0.0);
        let mut print = |x0: f64, x1: f64, y0: f64, y1: f64| face(&mut b, [on.at(x0, y0, t + 0.12), on.at(x1, y0, t + 0.12), on.at(x1, y1, t + 0.12), on.at(x0, y1, t + 0.12)], mid, bound.ink);
        let (hx, hy) = (tall * 0.5, deep * 0.5);
        print(hx * 0.36, hx * 0.52, -hy * 0.62, hy * 0.42);
        print(hx * 0.1, hx * 0.2, -hy * 0.45, hy * 0.25);
        for e in [-1.0, 1.0] {
            print(e * hx * 0.84 - 0.05, e * hx * 0.84 + 0.05, -hy * 0.82, hy * 0.62);
        }
    }
    // the open one: its boards, and the leaves rising from the fold and falling to both sides
    let on = h.moved(dice.between(-5.0, 5.0), 15.0, ABOVE, dice.between(-0.6, 0.6));
    let col = pal.hex(dice.of(&covers));
    on.block(&mut b, -7.2, 7.2, -5.0, 5.0, 0.0, 0.22, col);
    let paper = pal.hex(0xaaa288);
    let ink = pal.hex(0x5c574c);
    let line = [(0.0, 0.5), (0.7, 1.15), (2.2, 1.4), (4.6, 1.15), (6.7, 0.75)];
    for side in [-1.0, 1.0] {
        let ring = |y: f64| vec![on.at(0.0, y, 0.34), on.at(side * line[0].0, y, line[0].1), on.at(side * line[1].0, y, line[1].1), on.at(side * line[2].0, y, line[2].1), on.at(side * line[3].0, y, line[3].1), on.at(side * line[4].0, y, line[4].1), on.at(side * 6.6, y, 0.34)];
        loft(&mut b, &vec![ring(-4.7), ring(4.7)], true, paper);
        // the lines of print, over the bend of the leaf
        let under = on.at(side * 3.0, 0.0, -3.0);
        for r in 0..11 {
            let y = 3.9 - 0.7 * r as f64;
            if side < 0.0 && (r == 3 || r == 4 || r == 5) {
                continue;
            }
            for (i, f) in [(2, 1.0), (3, if r % 5 == 4 { 0.3 } else { 0.85 })] {
                let (p, n) = (line[i], line[i + 1]);
                let from = if i == 2 { (p.0 - 0.0, p.1) } else { p };
                let to = (p.0 + (n.0 - p.0) * f, p.1 + (n.1 - p.1) * f);
                face(&mut b, [on.at(side * from.0, y - 0.1, from.1 + 0.13), on.at(side * to.0, y - 0.1, to.1 + 0.13), on.at(side * to.0, y + 0.1, to.1 + 0.13), on.at(side * from.0, y + 0.1, from.1 + 0.13)], under, ink);
            }
        }
    }
    s.take(q, &b);
    s
}


fn suitcase(pal: &Pal, q: &Pose, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let skin = pal.hex(dice.of(&[0x6d503b, 0x59503f, 0x6f4a3e, 0x4f5550]));
    let lining = pal.hex(0x8d8168);
    let q = q.moved(0.0, 0.0, 0.0, dice.between(-0.3, 0.3));
    s.slab(&q, -11.0, 11.0, -7.0, 7.0, ABOVE, 4.8, skin, MAT_PLAIN, X0 | X1 | Y0 | Y1);
    s.slab(&q, -10.6, 10.6, -6.6, 6.6, ABOVE, 3.4, lining, MAT_PLAIN, Z1);
    // what was left in it, and one sleeve over the edge
    let cloth = pal.hex(dice.of(&[0x6d7f90, 0x9a7a63, 0x8a8f6e, 0x93655f]));
    let top = [dice.between(-5.0, -2.0), 0.0, dice.between(6.2, 7.6)];
    let ring = [[-9.5, -5.5, 3.7], [0.0, -5.0, 4.8], [6.0, -5.5, 3.7], [8.0, 4.0, 4.4], [-2.0, 5.5, 3.7], [-9.0, 4.0, 4.6]];
    for i in 0..6 {
        s.tri(&q, [ring[i], ring[(i + 1) % 6], top], [0.0, 0.0, 0.0], if i % 2 == 0 { cloth } else { cloth.scaled(0.72) }, MAT_PLAIN);
    }
    let shirt = pal.hex(0xa9a48f);
    s.quad(&q, [[2.0, 1.0, 5.6], [7.0, 2.0, 5.6], [9.5, 9.0, 0.8], [5.5, 9.4, 0.6]], [5.0, 3.0, 0.0], shirt, MAT_PLAIN);
    // the lid, stood back on its hinges
    let lift = dice.between(1.7, 2.1);
    let (dy, dz) = (js_cos(lift) * 13.0, js_sin(lift) * 13.0);
    let (z, y) = (5.1, -7.3);
    let (ny, nz) = (js_sin(lift), -js_cos(lift));
    s.leaf(&q, [[-11.0, y, z], [11.0, y, z], [11.0, y + dy, z + dz], [-11.0, y + dy, z + dz]], [0.0, -ny, nz], skin, MAT_PLAIN);
    // its lining, and the strap across it
    let line = |x: f64, part: f64, out: f64| [x, y + dy * part + ny * out, z + dz * part + nz * out];
    s.quad(&q, [line(-9.5, 0.1, 0.55), line(9.5, 0.1, 0.55), line(9.5, 0.9, 0.55), line(-9.5, 0.9, 0.55)], [0.0, y - 9.0, z], lining, MAT_PLAIN);
    s.quad(&q, [line(-9.5, 0.5, 1.0), line(9.5, 0.5, 1.0), line(9.5, 0.62, 1.0), line(-9.5, 0.62, 1.0)], [0.0, y - 9.0, z], skin.scaled(0.8), MAT_PLAIN);
    for x in [-6.0, 6.0] {
        s.slab(&q, x - 0.9, x + 0.9, 7.2, 7.45, 2.4, 4.4, pal.hex(0x8f8a7a), MAT_PLAIN, Y1 | X0 | X1);
    }
    s
}

// Clothes pulled out and left in a heap: one rumple of cloth in three colours, its hem along the floor and its middle in folds. (None
// is laid out by itself: that would pass for a garment to pick up.)
fn clothes(pal: &Pal, q: &Pose, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let dyes = [0x66747f, 0x80665a, 0x938a75, 0x687055, 0x74606e, 0xa29d89];
    let q = q.moved(0.0, 0.0, 0.0, dice.between(-0.9, 0.9));
    let first = (dice.next() * 6.0) as usize;
    let dye = |i: usize| pal.hex(dyes[(first + i) % 6]);
    let high = dice.between(5.0, 6.5);
    let mut p = [[0.0f64; 3]; 30];
    for j in 0..5 {
        for i in 0..6 {
            let x = -14.0 + 5.6 * i as f64 + dice.between(-1.6, 1.6);
            let y = -9.0 + 4.5 * j as f64 + dice.between(-1.3, 1.3);
            let edge = i == 0 || i == 5 || j == 0 || j == 4;
            // (the corners are drawn in: nothing laid out has this shape)
            let pull = if (i == 0 || i == 5) && (j == 0 || j == 4) { dice.between(0.75, 0.88) } else { 1.0 };
            let up = if edge { dice.between(0.0, 0.15) } else if (i + j) % 2 == 0 { high * dice.between(0.75, 1.0) } else { high * dice.between(0.35, 0.65) };
            p[j * 6 + i] = [x * pull, y * pull, ABOVE + up];
        }
    }
    let under = [0.0, 0.0, -6.0];
    for j in 0..4 {
        for i in 0..5 {
            let n = j * 6 + i;
            let garment = if i + j / 2 < 3 { 0 } else if i + j / 2 < 5 { 1 } else { 3 };
            // (one colour for both halves: where a cell folds over they would flicker)
            let c = if (i + j) % 2 == 0 { dye(garment) } else { dye(garment).scaled(0.78) };
            s.tri(&q, [p[n], p[n + 1], p[n + 7]], under, c, MAT_PLAIN);
            s.tri(&q, [p[n], p[n + 7], p[n + 6]], under, c, MAT_PLAIN);
        }
    }
    // a sleeve and a leg trail out of it onto the floor
    for i in 0..2 {
        let col = dye(if i == 0 { 1 } else { 4 }).scaled(0.9);
        let at = q.moved(if i == 0 { -9.0 } else { 6.0 }, 4.0, 0.0, if i == 0 { dice.between(0.3, 1.0) } else { dice.between(-1.0, -0.2) });
        let (z, low) = (high * 0.6 + 0.4 * i as f64, ABOVE + 0.5 + 0.3 * i as f64);
        let bend = dice.between(-4.0, 4.0);
        s.quad(&at, [[-3.0, 0.0, z], [3.0, 0.0, z], [bend + 2.6, 8.0, low], [bend - 2.6, 8.0, low]], [0.0, 4.0, -6.0], col, MAT_PLAIN);
        s.quad(&at, [[bend - 2.6, 8.0, low], [bend + 2.6, 8.0, low], [bend * 2.0 + 2.1, 14.0, low], [bend * 2.0 - 2.1, 14.0, low]], [bend, 11.0, -6.0], col.scaled(1.12), MAT_PLAIN);
    }
    s
}

// One shoe or boot about (0, 0), its toe along +y: the sole, the heel and what stands round the ankle, and the instep down to the toe.
fn shoe(s: &mut Shape, q: &Pose, leather: Color, sole: Color, boot: bool) {
    let (welt, tip) = (ABOVE + 1.0, ABOVE + 2.6);
    let heel = if boot { 12.5 } else { 5.0 };
    let c = [0.0, 1.0, welt];
    s.slab(q, -1.9, 1.9, -4.6, -1.0, ABOVE, welt, sole, MAT_PLAIN, X0 | X1 | Y0);
    for x in [-1.9, 1.9] {
        s.quad(q, [[x, -1.0, ABOVE], [x, 4.8, ABOVE], [x, 4.8, welt], [x, -1.0, welt]], c, sole, MAT_PLAIN);
    }
    s.quad(q, [[-1.9, 4.8, ABOVE], [1.9, 4.8, ABOVE], [1.9, 4.8, welt], [-1.9, 4.8, welt]], c, sole, MAT_PLAIN);
    s.slab(q, -1.9, 1.9, -4.6, -1.0, welt, heel, leather, MAT_PLAIN, X0 | X1 | Y0 | Y1);
    s.slab(q, -1.9, 1.9, -4.6, -1.0, welt, heel - 0.6, leather.scaled(0.4), MAT_PLAIN, Z1);
    s.quad(q, [[-1.9, -1.0, 5.0], [1.9, -1.0, 5.0], [1.8, 4.8, tip], [-1.8, 4.8, tip]], c, leather.scaled(1.18), MAT_PLAIN);
    for x in [-1.0, 1.0] {
        s.quad(q, [[x * 1.9, -1.0, welt], [x * 1.8, 4.8, welt], [x * 1.8, 4.8, tip], [x * 1.9, -1.0, 5.0]], c, leather, MAT_PLAIN);
    }
    s.quad(q, [[-1.8, 4.8, welt], [1.8, 4.8, welt], [1.8, 4.8, tip], [-1.8, 4.8, tip]], c, leather.scaled(0.8), MAT_PLAIN);
}

fn shoes(pal: &Pal, q: &Pose, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let boot = dice.next() < 0.5;
    let leather = pal.hex(dice.of(&[0x6d523c, 0x585652, 0x7c5c40]));
    let sole = pal.hex(0x8a7a60);
    let left = q.moved(-3.4, 0.0, 0.0, dice.between(-0.3, 0.3));
    shoe(&mut s, &left, leather, sole, boot);
    let along = dice.between(4.5, 7.0);
    let away = dice.between(-2.0, 3.0);
    let right = q.moved(along, away, 0.0, dice.between(-1.6, 1.6));
    shoe(&mut s, &right, leather, sole, boot);
    s
}

// Point i of a ring of a pail, `h` up its axis and `r` from it: standing the axis is z, lying it runs along x.
fn pail(i: usize, r: f64, h: f64, over: bool) -> [f64; 3] {
    let t = i as f64 * 1.0471975512 + 0.5235987756;
    let (u, v) = (r * js_cos(t), r * js_sin(t));
    if over { [h - 6.0, u, ABOVE + 6.6 + v] } else { [u, v, ABOVE + h] }
}

// A zinc pail, standing or kicked over.
fn bucket(pal: &Pal, q: &Pose, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let zinc = pal.hex(0x8e938e);
    let inner = pal.hex(0x66645d);
    let rust = pal.hex(0x74604f);
    let over = dice.next() < 0.4;
    let q = q.moved(0.0, 0.0, 0.0, if over { dice.between(-1.0, 1.0) } else { 0.0 });
    let (low, high, deep) = (4.8, 6.6, 11.0);
    let axis = [0.0, 0.0, ABOVE + 6.6];
    let floor = [if over { -6.0 } else { 0.0 }, 0.0, if over { ABOVE + 6.6 } else { ABOVE + 0.6 }];
    for i in 0..6 {
        let col = if i == 1 { rust } else { zinc };
        s.quad(&q, [pail(i, low, 0.0, over), pail(i + 1, low, 0.0, over), pail(i + 1, high, deep, over), pail(i, high, deep, over)], axis, col, MAT_PLAIN);
        // its inside, seen from the mouth
        let a = pail(i, 14.0, 6.0, over);
        let b = pail(i + 1, 14.0, 6.0, over);
        let out = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5, (a[2] + b[2]) * 0.5];
        s.quad(&q, [pail(i, low - 0.3, 0.6, over), pail(i + 1, low - 0.3, 0.6, over), pail(i + 1, high - 0.3, deep, over), pail(i, high - 0.3, deep, over)], out, inner, MAT_PLAIN);
        let below = [if over { -12.0 } else { 0.0 }, 0.0, if over { ABOVE + 6.6 } else { -4.0 }];
        s.tri(&q, [pail(i, low - 0.3, 0.6, over), pail(i + 1, low - 0.3, 0.6, over), floor], below, inner, MAT_PLAIN);
    }
    // the handle, down against its side or lying by it
    let wire = pal.hex(0x45423d);
    let pts = if over {
        [[4.0, 7.0, ABOVE + 5.0], [6.5, 11.0, ABOVE + 0.2], [1.0, 12.5, ABOVE + 0.2], [-1.5, 9.0, ABOVE + 0.2]]
    } else {
        [[-6.9, 0.0, 10.4], [-4.5, 7.6, 4.0], [4.5, 7.6, 4.0], [6.9, 0.0, 10.4]]
    };
    for i in 0..3 {
        let (a, b) = (pts[i], pts[i + 1]);
        s.quad(&q, [a, b, [b[0], b[1], b[2] + 0.7], [a[0], a[1], a[2] + 0.7]], [0.0, 0.0, 6.0], wire, MAT_PLAIN);
    }
    s
}

// A carpet rolled up and left by the wall.
fn roll(pal: &Pal, q: &Pose, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let weave = pal.hex(dice.of(&[0x7a463c, 0x6e4a41, 0x855a3e]));
    let back = pal.hex(0x8d8065);
    let q = q.moved(0.0, 0.0, 0.0, dice.between(-0.12, 0.12));
    let x = dice.between(17.0, 25.0);
    let r = dice.between(3.4, 4.3);
    let z = ABOVE + r * 0.87;
    let at = |i: usize, u: f64, r2: f64| {
        let t = i as f64 * 1.0471975512;
        [u, r2 * js_cos(t), z + r2 * js_sin(t)]
    };
    let mid = [0.0, 0.0, z];
    let band = pal.hex(0xa08f6c);
    let ends = [-x, -x * 0.72, -x * 0.56, x * 0.56, x * 0.72, x];
    for i in 0..6 {
        for n in 0..5 {
            let col = if n == 1 || n == 3 { band } else { weave };
            let col = if i % 2 == 0 { col.scaled(1.1) } else { col };
            s.quad(&q, [at(i, ends[n], r), at(i + 1, ends[n], r), at(i + 1, ends[n + 1], r), at(i, ends[n + 1], r)], mid, col, MAT_PLAIN);
        }
        for side in [-1.0, 1.0] {
            s.tri(&q, [at(i, side * x, r), at(i + 1, side * x, r), [side * x, 0.0, z]], mid, back, MAT_PLAIN);
            s.tri(&q, [at(i, side * (x + 0.25), r * 0.5), at(i + 1, side * (x + 0.25), r * 0.5), [side * (x + 0.25), 0.0, z]], mid, weave.scaled(0.6), MAT_PLAIN);
        }
    }
    s
}

// Boards broken off something and thrown down across one another.
fn boards(pal: &Pal, q: &Pose, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let n = 3 + (dice.next() * 2.0) as usize;
    for i in 0..n {
        let col = pal.hex(dice.of(&[0x7d6a52, 0x8b7b62, 0x6b5a47, 0x928a78]));
        let along = dice.between(-6.0, 6.0);
        let away = dice.between(-3.0, 3.0);
        let at = q.moved(along, away, 0.0, dice.between(-0.9, 0.9));
        let long = dice.between(13.0, 22.0);
        let wide = dice.between(1.8, 3.0);
        let z = ABOVE + 1.0 * i as f64;
        s.slab(&at, -long, long, -wide, wide, z, z + 0.8, col, MAT_WOOD, X0 | X1 | Y0 | Y1 | Z1);
        // the splintered end
        let tip = long + dice.between(2.0, 4.0);
        s.tri(&at, [[long, -wide, z + 0.8], [tip, dice.between(-1.0, 1.0), z + 0.8], [long, wide, z + 0.8]], [long, 0.0, z - 2.0], col.scaled(1.15), MAT_WOOD);
    }
    s
}

// A bar of the chair that lies on its side. Stood up it would go from u0 to u1 across, v to its front and h up; lying, its height runs
// along x and what was across is up.
fn rung(s: &mut Shape, q: &Pose, u0: f64, u1: f64, v0: f64, v1: f64, h0: f64, h1: f64, col: Color, sides: u8) {
    s.slab(q, h0 - 16.0, h1 - 16.0, v0, v1, ABOVE + 8.0 + u0, ABOVE + 8.0 + u1, col, MAT_WOOD, sides);
}

// A kitchen chair lying on its side.
fn chair(pal: &Pal, q: &Pose, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let wood = pal.hex(dice.of(&[0x6d5542, 0x7c6a4c, 0x8a8470]));
    let q = q.moved(0.0, 0.0, 0.0, dice.between(-0.7, 0.7));
    rung(&mut s, &q, -8.0, 8.0, -7.6, 8.0, 14.0, 16.0, wood.scaled(1.08), ALL);
    for u in [-8.0, 6.0] {
        rung(&mut s, &q, u, u + 2.0, 6.0, 8.0, 0.0, 14.0, wood, ALL - X1);
        rung(&mut s, &q, u, u + 2.0, -8.0, -6.0, 0.0, 14.0, wood, ALL - X1);
        rung(&mut s, &q, u, u + 2.0, -8.0, -6.0, 16.0, 33.0, wood, ALL - X0);
    }
    rung(&mut s, &q, -5.9, 5.9, -7.8, -6.2, 27.0, 32.0, wood.scaled(0.92), ALL - Z0 - Z1);
    s
}

// Point i of the hexagon of a pan that leans on its rim by `tip`.
fn pan_rim(i: usize, r: f64, h: f64, tip: f64) -> [f64; 3] {
    let t = i as f64 * 1.0471975512;
    [r * js_cos(t), r * js_sin(t), ABOVE + h + tip * (0.5 - 0.5 * js_cos(t))]
}

// Broken plates, and a pan that fell with them.
fn crockery(pal: &Pal, q: &Pose, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let china = pal.hex(0xaeab9b);
    let rimmed = pal.hex(0x8e9a9a);
    for i in 0..8 {
        let turn = i as f64 * 0.78539816339 + dice.between(-0.2, 0.2);
        let out = dice.between(6.5, 10.5);
        let at = q.moved(-4.0 + out * js_cos(turn), out * 0.8 * js_sin(turn), 0.0, dice.between(-3.14, 3.14));
        let z = ABOVE + 0.14 * i as f64;
        let col = if i % 3 == 0 { rimmed } else { china };
        let size = dice.between(1.4, 2.8);
        s.tri(&at, [[-size, -size * 0.4, z], [size, -size * 0.7, z], [dice.between(-1.0, 1.0), size, z + 0.45]], [0.0, 0.0, -3.0], col, MAT_PLAIN);
    }
    // half a plate
    let along = dice.between(-5.0, -3.0);
    let away = dice.between(-1.0, 1.0);
    let half = q.moved(along, away, 0.0, dice.between(-3.14, 3.14));
    for i in 0..4 {
        let (t0, t1) = (i as f64 * 0.78539816339, (i + 1) as f64 * 0.78539816339);
        s.tri(&half, [[0.0, 0.0, 1.55], [4.6 * js_cos(t0), 4.6 * js_sin(t0), 2.3], [4.6 * js_cos(t1), 4.6 * js_sin(t1), 2.3]], [0.0, 0.0, -3.0], china, MAT_PLAIN);
    }
    // the pan, tipped up on its rim, and its handle
    let iron = pal.hex(0x46423f);
    let away = dice.between(-3.0, 3.0);
    let pan = q.moved(8.0, away, 0.0, dice.between(-1.0, 1.0));
    let tip = dice.between(0.6, 3.0);
    for i in 0..6 {
        s.tri(&pan, [pan_rim(i, 4.6, 0.3, tip), pan_rim(i + 1, 4.6, 0.3, tip), [0.0, 0.0, ABOVE + 0.3 + tip * 0.5]], [0.0, 0.0, -6.0], iron, MAT_PLAIN);
        s.quad(&pan, [pan_rim(i, 4.6, 0.3, tip), pan_rim(i + 1, 4.6, 0.3, tip), pan_rim(i + 1, 6.0, 2.2, tip), pan_rim(i, 6.0, 2.2, tip)], [0.0, 0.0, 6.0], iron.scaled(1.2), MAT_PLAIN);
    }
    s.slab(&pan, 5.9, 13.5, -0.8, 0.8, ABOVE + 1.6, ABOVE + 2.4, iron, MAT_PLAIN, ALL);
    s
}

// What has come down from the ceiling: lumps of plaster, flakes of it, and the laths it hung on.
fn plaster(pal: &Pal, q: &Pose, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let lime = [pal.hex(0xaaa591), pal.hex(0x99947f), pal.hex(0xb3ab93)];
    for i in 0..7 {
        let spread = if i < 3 { 7.0 } else { 17.0 };
        let along = dice.between(-spread, spread);
        let away = dice.between(-spread * 0.7, spread * 0.7);
        let at = q.moved(along, away, 0.0, dice.between(-3.14, 3.14));
        let r = if i < 3 { dice.between(5.0, 8.5) } else { dice.between(2.0, 4.0) };
        let z = ABOVE + 0.15 * i as f64;
        let tx = dice.between(-1.0, 1.0);
        let ty = dice.between(-1.0, 1.0);
        let top = [tx, ty, z + r * dice.between(0.5, 0.85)];
        let base = [[r, 0.0, z], [0.2 * r, r * 0.8, z], [-r * 0.9, 0.1 * r, z], [-0.1 * r, -r * 0.7, z]];
        for e in 0..4 {
            s.tri(&at, [base[e], base[(e + 1) % 4], top], [0.0, 0.0, z - 1.0], lime[(i + e) % 3], MAT_PLASTER);
        }
    }
    let lath = pal.hex(0x77634b);
    for i in 0..2 {
        let along = dice.between(-9.0, 9.0);
        let away = if i == 0 { dice.between(-9.0, -3.0) } else { dice.between(3.0, 9.0) };
        let at = q.moved(along, away, 0.0, dice.between(-0.55, 0.55));
        let long = dice.between(13.0, 20.0);
        let z = ABOVE + 2.0 + 1.1 * i as f64;
        s.slab(&at, -long, long, -0.8, 0.8, z, z + 0.7, lath, MAT_WOOD, X0 | X1 | Y0 | Y1 | Z1);
    }
    s
}

// Glass off the panes, on the floor under a window.
fn glass(pal: &Pal, q: &Pose, width: f64, dice: &mut Dice) -> Shape {
    let mut s = Shape::new();
    let col = [pal.hex(0x8fa09e), pal.hex(0xaab7b2)];
    for i in 0..9 {
        let along = width * ((i as f64 + 0.5) / 9.0 - 0.5) + dice.between(-1.0, 1.0);
        let away = dice.between(5.5, 17.0);
        let at = q.moved(along, away, 0.0, dice.between(-3.14, 3.14));
        let size = dice.between(0.9, 3.0);
        let z = ABOVE + 0.13 * i as f64;
        s.tri(&at, [[-size * 0.3, -size, z], [size * 0.4, -size * 0.2, z], [-size * 0.1, size, z + 0.3]], [0.0, 0.0, -3.0], col[i % 2], MAT_PLAIN);
    }
    s
}

// ---- the ways through a storey

const STEP: f64 = 4.0; // the floor in squares of this side,
const BODY: f64 = 11.0; // and half a walker's width

// Does it hang on a wall or from the ceiling?
pub fn hung(what: u8) -> bool {
    what <= CALENDAR
}

// What of a storey's floor a walker can be on.
struct Floor {
    a0: f64,
    f0: f64,
    nx: usize,
    ny: usize,
    free: Vec<bool>,
}

impl Floor {
    fn shut(&mut self, b: &Block) {
        let first = |v: f64, o: f64| (((v - BODY - o) / STEP).floor() - 1.0).max(0.0) as usize;
        for j in first(b.f0, self.f0)..self.ny {
            let f = self.f0 + (j as f64 + 0.5) * STEP;
            if f > b.f1 + BODY {
                return;
            }
            for i in first(b.a0, self.a0)..self.nx {
                let a = self.a0 + (i as f64 + 0.5) * STEP;
                if a > b.a1 + BODY {
                    break;
                }
                let (x, y) = (a - a.max(b.a0).min(b.a1), f - f.max(b.f0).min(b.f1));
                if x * x + y * y < BODY * BODY {
                    self.free[j * self.nx + i] = false;
                }
            }
        }
    }

    fn cell(&self, a: f64, f: f64) -> usize {
        let i = (((a - self.a0) / STEP).max(0.0) as usize).min(self.nx - 1);
        let j = (((f - self.f0) / STEP).max(0.0) as usize).min(self.ny - 1);
        j * self.nx + i
    }

    // Which of `ways` can be walked to from which: for each the first of them that it is joined with.
    fn joined(&self, ways: &Vec<usize>) -> Vec<usize> {
        let mut seen = vec![0u16; self.free.len()];
        let mut todo: Vec<usize> = Vec::new();
        let mut out = Vec::new();
        for n in 0..ways.len() {
            if seen[ways[n]] == 0 && self.free[ways[n]] {
                todo.push(ways[n]);
                while let Some(c) = todo.pop() {
                    if seen[c] != 0 || !self.free[c] {
                        continue;
                    }
                    seen[c] = n as u16 + 1;
                    let i = c % self.nx;
                    if i > 0 {
                        todo.push(c - 1);
                    }
                    if i + 1 < self.nx {
                        todo.push(c + 1);
                    }
                    if c >= self.nx {
                        todo.push(c - self.nx);
                    }
                    if c + self.nx < self.free.len() {
                        todo.push(c + self.nx);
                    }
                }
            }
            out.push(if seen[ways[n]] == 0 { n } else { seen[ways[n]] as usize - 1 });
        }
        out
    }

    // Shuts what of a thing stands in a walker's way.
    fn stand(&mut self, it: &Item, z: f64) {
        for i in 0..it.parts.len() {
            if it.parts[i].z1 > z + 3.0 {
                self.shut(&it.parts[i]);
            }
        }
    }
}

// The floor of storey k without any clutter, and the places one comes onto it by: its doorways and the ends of its stairs.
fn floor_of(h: &HouseWalk, pieces: &Vec<Piece>, k: usize) -> (Floor, Vec<usize>) {
    let (a0, a1, f0, f1) = h.foot(k);
    let (nx, ny) = (((a1 - a0) / STEP).ceil() as usize, ((f1 - f0) / STEP).ceil() as usize);
    let mut g = Floor { a0: a0, f0: f0, nx: nx, ny: ny, free: vec![true; nx * ny] };
    let z = h.floor_z(k);
    // the walls with their doorways cut out of them, as they were built: a wall broken since moves nothing
    for i in 0..h.walls.len() {
        let w = h.walls[i];
        if w.floor != k {
            continue;
        }
        let (mut from, to) = if w.along_i { (w.b.a0, w.b.a1) } else { (w.b.f0, w.b.f1) };
        let (q0, q1) = if w.along_i { (w.b.f0, w.b.f1) } else { (w.b.a0, w.b.a1) };
        while from < to - 0.1 {
            // the next doorway along it
            let mut next = (to, to);
            for n in 0..h.cuts.len() {
                let c = h.cuts[n];
                if c.door && c.floor == k && c.along_i == w.along_i && c.t1.min(q1) - c.t0.max(q0) > 0.5 && c.hi > from && c.lo < next.0 {
                    next = (c.lo, c.hi);
                }
            }
            let end = next.0.min(to);
            if end > from + 0.1 {
                g.shut(&if w.along_i { Block::new(from, end, w.b.f0, w.b.f1, w.b.z0, w.b.z1) } else { Block::new(w.b.a0, w.b.a1, from, end, w.b.z0, w.b.z1) });
            }
            from = next.1;
        }
    }
    // the leaves that stand free are in a walker's way, those against a wall are not
    for i in 0..h.leaves.len() {
        let b = h.leaves[i].b;
        if h.leaves[i].floor == k && h.solid.iter().any(|q| q.a0 == b.a0 && q.a1 == b.a1 && q.f0 == b.f0 && q.f1 == b.f1 && q.z0 == b.z0 && q.z1 == b.z1) {
            g.shut(&b);
        }
    }
    for i in 0..pieces.len() {
        let p = &pieces[i];
        let b = piece_block(&h.spec, p);
        // (only what stops a walker)
        if p.floor == k && p.blocks && p.state != PLACED && b.z0 < z + 50.0 && b.z1 > z + 8.0 {
            g.shut(&b);
        }
    }
    for i in 0..h.pieces.len() {
        let b = h.pieces[i];
        if b.z0 < z + 50.0 && b.z1 > z + 8.0 {
            g.shut(&b);
        }
    }
    let mut ways: Vec<usize> = Vec::new();
    for i in 0..h.stairs.len() {
        let q = &h.stairs[i];
        if q.floor == k || q.floor + 1 == k {
            g.shut(&q.b);
        }
    }
    for i in 0..h.stairs.len() {
        let q = &h.stairs[i];
        if q.floor == k || q.floor + 1 == k {
            let (a, f) = q.place(if q.floor == k { -BODY - 3.0 } else { q.run() + BODY + 3.0 }, q.wide() * 0.5);
            ways.push(g.cell(a, f));
        }
    }
    for i in 0..h.cuts.len() {
        let c = h.cuts[i];
        if c.floor == k && c.door && c.side < 0 {
            let (u, v) = ((c.lo + c.hi) * 0.5, (c.t0 + c.t1) * 0.5);
            let (a, f) = if c.along_i { (u, v) } else { (v, u) };
            ways.push(g.cell(a, f));
        }
    }
    (g, ways)
}

// Leaves out of a storey's things those that would close a way through it: each in turn, the ones that came first stay.
fn keep_ways(h: &HouseWalk, pieces: &Vec<Piece>, k: usize, out: &mut Vec<Item>) {
    let z = h.floor_z(k);
    let (mut g, ways) = floor_of(h, pieces, k);
    let before = g.joined(&ways);
    let bare = g.free.clone();
    for i in 0..out.len() {
        if !hung(out[i].kind) {
            g.stand(&out[i], z);
        }
    }
    // (mostly none is in the way)
    let apart = |now: &Vec<usize>| (0..ways.len()).any(|i| (0..i).any(|j| before[i] == before[j] && now[i] != now[j]));
    if !apart(&g.joined(&ways)) {
        return;
    }
    g.free = bare;
    let mut n = 0;
    while n < out.len() {
        if !hung(out[n].kind) {
            let was = g.free.clone();
            g.stand(&out[n], z);
            if apart(&g.joined(&ways)) {
                g.free = was;
                out.remove(n);
                continue;
            }
        }
        n += 1;
    }
}

// ---- which room gets what

fn litter(pal: &Pal, kind: u8, q: &Pose, dice: &mut Dice) -> Shape {
    match kind {
        BOX => cardboard(pal, q, dice),
        PAPERS => papers(pal, q, dice),
        BOOKS => books(pal, q, dice),
        SUITCASE => suitcase(pal, q, dice),
        CLOTHES => clothes(pal, q, dice),
        SHOES => shoes(pal, q, dice),
        BUCKET => bucket(pal, q, dice),
        ROLL => roll(pal, q, dice),
        _ => boards(pal, q, dice),
    }
}

// Half of what a thing of the floor takes along its wall, about.
fn half_of(kind: u8) -> f64 {
    match kind {
        BOX => 13.0,
        SUITCASE => 15.0,
        CLOTHES => 21.0,
        ROLL => 27.0,
        BOARDS => 28.0,
        BOOKS => 16.0,
        BUCKET => 12.0,
        _ => 11.0,
    }
}

// What lies about in a room of each kind, and in the public buildings by which one it is.
fn litter_of(room: u8, civic: u8) -> &'static [u8] {
    match civic {
        BASE => return &[SHOES, SUITCASE, CLOTHES, PAPERS, SHOES, BOX, BUCKET, BOARDS],
        POLICE => return &[PAPERS, BOX, PAPERS, BOOKS, BOARDS],
        SCHOOL => return &[BOOKS, PAPERS, BOOKS, BOX, BUCKET, BOARDS],
        _ => {}
    }
    match room {
        ROOM_LIVING => &[BOX, PAPERS, BOOKS, SUITCASE, BOOKS, ROLL, CLOTHES, BOX, BOARDS],
        ROOM_BEDROOM => &[SUITCASE, CLOTHES, SHOES, BOX, BOOKS, CLOTHES, PAPERS, ROLL],
        ROOM_KITCHEN => &[BUCKET, BOX, PAPERS, BOARDS, BUCKET],
        ROOM_BATHROOM => &[BUCKET, CLOTHES, BOARDS, BUCKET],
        _ => &[SHOES, BOX, SHOES, SUITCASE, PAPERS, BUCKET, BOARDS, ROLL],
    }
}

// The key of a house's rolls: by the lot's place.
fn house_key(s: &HouseSpec) -> u32 {
    mix(mix(0x00c1_077e, s.lcx.floor() as i64 as u32), s.lcy.floor() as i64 as u32)
}

// One room while its things are put in.
struct Room<'a> {
    pal: &'a Pal,
    h: &'a HouseWalk,
    plan: &'a HousePlan,
    t: &'a Storey,
    r: usize,
    key: u32,
    walls: Vec<Stretch>,
    windows: Vec<Window>,
}

impl Room<'_> {
    fn dice(&self, salt: u32) -> Dice {
        Dice::new(self.key, salt)
    }

    // Puts a thing in if there is room for it.
    fn add(&self, out: &mut Vec<Item>, what: u8, rank: u8, q: Shape) -> bool {
        if q.faces.is_empty() || !fits(self.h, self.plan, self.t, self.r, &q, what == CURTAIN, out) {
            return false;
        }
        out.push(Item { kind: what, floor: self.t.k, room: self.r, rank: rank, parts: q.parts, faces: q.faces });
        true
    }

    // A thing hung on a wall somewhere.
    fn hung(&self, out: &mut Vec<Item>, what: u8, salt: u32, rank: u8, chance: f64, half: f64) {
        if self.dice(salt).next() >= chance {
            return;
        }
        for n in 0..6 {
            let mut d = self.dice(salt * 16 + n);
            if let Some((w, u)) = spot_on(&self.walls, &mut d, half) {
                let q = w.pose(u, self.t.floor);
                let shape = match what {
                    SHELF => shelf(self.pal, &q, &mut d),
                    HOOKS => hooks(self.pal, &q, &mut d),
                    CLOCK => clock(self.pal, &q, &mut d),
                    _ => calendar(self.pal, &q, &mut d),
                };
                if self.add(out, what, rank, shape) {
                    return;
                }
            }
        }
    }

    // A thing in the open floor near a wall, from `near` to `far` of it: the first place of a few that has room.
    fn loose(&self, out: &mut Vec<Item>, what: u8, salt: u32, half: f64, near: f64, far: f64) {
        for n in 0..8 {
            let mut d = self.dice(salt + n);
            if let Some((w, u)) = spot_on(&self.walls, &mut d, half) {
                let q = w.pose(u, self.t.floor).moved(0.0, d.between(near, far), 0.0, 0.0);
                let shape = match what {
                    CHAIR => chair(self.pal, &q, &mut d),
                    CROCKERY => crockery(self.pal, &q, &mut d),
                    _ => plaster(self.pal, &q, &mut d),
                };
                if self.add(out, what, 1, shape) {
                    return;
                }
            }
        }
    }
}

// Everything a room has, onto `out`.
fn fill(m: &Room, pieces: &Vec<Piece>, out: &mut Vec<Item>) {
    let (h, plan, t, r, pal) = (m.h, m.plan, m.t, m.r, m.pal);
    let k = t.k;
    let kind = plan.floors[k].rooms[r].kind;
    let home = h.spec.civic == 0 || flats::is(h.spec.civic);
    let (cw, ch) = (h.spec.w / plan.cw as f64, h.spec.d / plan.ch as f64);
    let rects = &plan.floors[k].rooms[r].rects;
    let mut area = 0.0;
    for i in 0..rects.len() {
        area += (rects[i][2] - rects[i][0] + 1.0) * cw * (rects[i][3] - rects[i][1] + 1.0) * ch;
    }
    let worn = upkeep::wear(pal);
    let bare = m.dice(1).next() < 0.13;
    let wet = kind == ROOM_BATHROOM;
    let living = home && (kind == ROOM_LIVING || kind == ROOM_BEDROOM);
    let kitchen = home && kind == ROOM_KITCHEN;
    let hall = home && (kind == ROOM_HALL || kind == flats::STAIRWELL);

    // a radiator under a window, two in a large room
    let mut left = if area > 100000.0 { 2 } else { 1 };
    let count = m.windows.len();
    let start = (m.dice(2).next() * count as f64) as usize;
    for i in 0..count {
        if left == 0 {
            break;
        }
        let n = (start + i) % count;
        let w = &m.windows[n];
        let mut dice = m.dice(10 + n as u32);
        if dice.next() > 0.9 {
            continue;
        }
        // (the pipe on whichever side it can go up)
        let reach = (w.c.hi - w.c.lo) * 0.5 + 9.0;
        let first = if dice.next() < 0.5 { reach } else { -reach };
        for turn in 0..3 {
            let at = if turn == 0 { first } else if turn == 1 { -first } else { 0.0 };
            let mut d = m.dice(40 + n as u32);
            if m.add(out, RADIATOR, 0, radiator(pal, w, t.floor, t.ceil, at, &mut d)) {
                left -= 1;
                break;
            }
        }
    }

    // the light, over the middle of the room's largest part
    if m.dice(3).next() < if bare { 0.5 } else { 0.9 } {
        let mut order: Vec<usize> = Vec::new();
        for i in 0..rects.len() {
            let size = |n: usize| (rects[n][2] - rects[n][0] + 1.0) * (rects[n][3] - rects[n][1] + 1.0);
            let mut at = 0;
            while at < order.len() && size(order[at]) >= size(i) {
                at += 1;
            }
            order.insert(at, i);
        }
        for i in 0..order.len() {
            let x = rects[order[i]];
            let (a, f) = (h.a0 + (x[0] + x[2] + 1.0) * 0.5 * cw, h.f0 + (x[1] + x[3] + 1.0) * 0.5 * ch);
            let q = Pose { a: a, f: f, z: t.floor, xa: 1.0, xf: 0.0, ya: 0.0, yf: 1.0 };
            let mut d = m.dice(4);
            if m.add(out, BULB, 0, bulb(pal, &q, t.ceil - t.floor, &mut d)) {
                break;
            }
        }
    }

    // curtains, and glass under some windows
    let (mut hung_up, mut broken) = (0, 0);
    for i in 0..count {
        let w = &m.windows[i];
        let mut dice = m.dice(100 + i as u32);
        if !wet && hung_up < 2 && dice.next() < if living { 0.6 } else if kitchen { 0.45 } else { 0.25 } && m.add(out, CURTAIN, 1, curtain(pal, w, t.floor, &mut dice)) {
            hung_up += 1;
        }
        let mut dice = m.dice(130 + i as u32);
        if broken < 1 && dice.next() < 0.22 * worn {
            let q = w.wall.pose((w.c.lo + w.c.hi) * 0.5, t.floor);
            if m.add(out, GLASS, 3, glass(pal, &q, w.c.hi - w.c.lo, &mut dice)) {
                broken += 1;
            }
        }
    }

    // what came through the ceiling, by the same roll as its stain
    let rain = roompaint::rain(pal, &h.spec, k, r as i32);
    let fell = m.dice(5).next();
    if rain >= 2 && fell < 0.9 || rain == 1 && fell < 0.25 {
        m.loose(out, PLASTER, 140, 17.0, 14.0, 44.0);
    }

    // a carpet on the wall behind a bed or a sofa
    if living && m.dice(6).next() < 0.75 {
        let mut hung = false;
        for i in 0..pieces.len() {
            let p = &pieces[i];
            if hung || p.floor != k || p.room != r || p.state == PLACED || p.kind != BED && p.kind != SOFA {
                continue;
            }
            let b = piece_block(&h.spec, p);
            for n in 0..m.walls.len() {
                let w = m.walls[n];
                let near = if w.along_i { if w.dir > 0.0 { b.f0 - w.v } else { w.v - b.f1 } } else if w.dir > 0.0 { b.a0 - w.v } else { w.v - b.a1 };
                let (lo, hi) = if w.along_i { (b.a0, b.a1) } else { (b.f0, b.f1) };
                let (lo, hi) = (lo.max(w.u0 + 2.0), hi.min(w.u1 - 2.0));
                if near < -0.5 || near > 9.0 || hi - lo < 20.0 {
                    continue;
                }
                let mut d = m.dice(7);
                let low = (b.z1 - t.floor + 5.0).max(26.0);
                let wide = (hi - lo + 4.0).min(58.0).min(w.u1 - w.u0 - 4.0);
                let at = ((lo + hi) * 0.5).max(w.u0 + wide * 0.5 + 1.0).min(w.u1 - wide * 0.5 - 1.0);
                let high = (t.ceil - t.floor - low - 14.0).min(34.0);
                if high > 20.0 && m.add(out, CARPET, 1, carpet(pal, &w.pose(at, t.floor), wide, low, high, &mut d)) {
                    hung = true;
                    break;
                }
            }
        }
    }

    // a chair on its side
    if !bare && (home && kind == ROOM_LIVING || kitchen || !home) && m.dice(8).next() < 0.45 * worn {
        m.loose(out, CHAIR, 150, 22.0, 22.0, 40.0);
    }
    // broken crockery
    if kitchen && m.dice(9).next() < 0.75 * worn {
        m.loose(out, CROCKERY, 160, 16.0, 12.0, 26.0);
    }

    // along the walls and in the corners
    let list = litter_of(kind, if home { 0 } else { h.spec.civic });
    let mut things = if bare { (m.dice(11).next() * 2.0) as usize } else { 2 + (m.dice(11).next() * 3.0) as usize };
    if area > 60000.0 && !bare {
        things += 1;
    }
    if wet {
        things = things.min(2);
    }
    // (a house in order has nothing lying about)
    things = (things as f64 * worn + 0.5) as usize;
    let first = (m.dice(12).next() * list.len() as f64) as usize;
    let step = if list.len() % 2 == 0 { 3 } else { 2 };
    let mut low: Vec<Stretch> = Vec::new();
    for i in 0..things {
        // (one after another in the list, so that a room does not get the same thing three times)
        let what = list[(first + i * step) % list.len()];
        cleared(&m.walls, t, out, &mut low);
        for n in 0..8 {
            let mut d = m.dice(200 + 8 * i as u32 + n);
            if let Some((w, u)) = spot_on(&low, &mut d, half_of(what)) {
                let mut q = litter(pal, what, &w.pose(u, t.floor), &mut d);
                // out from the wall until it is clear of it
                let mut near = 1.0e9f64;
                for p in 0..q.parts.len() {
                    let b = q.parts[p];
                    let v = if w.along_i { if w.dir > 0.0 { b.f0 - w.v } else { w.v - b.f1 } } else if w.dir > 0.0 { b.a0 - w.v } else { w.v - b.a1 };
                    near = near.min(v);
                }
                let by = (d.between(1.6, 3.4) - near) * w.dir;
                if w.along_i {
                    q.shift(0.0, by);
                } else {
                    q.shift(by, 0.0);
                }
                if m.add(out, what, if i < 2 { 2 } else { 3 }, q) {
                    break;
                }
            }
        }
    }

    // on the walls
    if !bare {
        m.hung(out, HOOKS, 13, 2, if hall || h.spec.civic == BASE { 0.85 } else { 0.0 }, 17.0);
        m.hung(out, SHELF, 14, 2, if kitchen { 0.6 } else if hall || !home { 0.3 } else { 0.0 }, 14.0);
        m.hung(out, CLOCK, 15, 3, if kitchen || home && kind == ROOM_LIVING || !home { 0.55 } else { 0.0 }, 7.0);
        m.hung(out, CALENDAR, 16, 3, if kitchen || hall { 0.45 } else if wet { 0.0 } else { 0.3 }, 7.0);
    }

    // the switch, beside a door of the room
    let mut dice = m.dice(17);
    let mut doors: Vec<(Stretch, f64, f64)> = Vec::new();
    for i in 0..h.cuts.len() {
        let c = h.cuts[i];
        if c.floor != k || !c.door {
            continue;
        }
        for side in 0..2 {
            let (v, dir) = if side == 0 { (c.t0, -1.0) } else { (c.t1, 1.0) };
            let mid = (c.lo + c.hi) * 0.5;
            let (a, f) = if c.along_i { (mid, v + dir * 4.0) } else { (v + dir * 4.0, mid) };
            if h.inside_footprint(a, f) && room_at(h, plan, k, a, f) == r as i32 {
                doors.push((Stretch { along_i: c.along_i, v: v, dir: dir, u0: c.lo, u1: c.hi }, c.lo - 9.0, c.hi + 9.0));
            }
        }
    }
    if doors.len() > 0 {
        let from = (dice.next() * doors.len() as f64) as usize;
        let turn = if dice.next() < 0.5 { 1 } else { 0 };
        let mut put = false;
        for i in 0..doors.len() {
            let (w, lo, hi) = doors[(from + i) % doors.len()];
            for j in 0..2 {
                let u = if (j + turn) % 2 == 0 { lo } else { hi };
                let (a, f) = if w.along_i { (u, w.v - w.dir) } else { (w.v - w.dir, u) };
                if !put && h.wall_at(k, a, f) {
                    put = m.add(out, SWITCH, 2, switch(pal, &w.pose(u, t.floor)));
                }
            }
        }
    }
}

// What a house has, whatever has become of it since: by its walls, its doors and windows, and the furniture its seed gave it.
pub fn place(pal: &Pal, h: &HouseWalk, plan: &HousePlan, pieces: &Vec<Piece>) -> Vec<Item> {
    let mut all: Vec<Item> = Vec::new();
    if !wanted(&h.spec) {
        return all;
    }
    let own = upkeep::own(pal, h.spec.lcx, h.spec.lcy);
    let pal = own.as_ref().unwrap_or(pal);
    let storeys = h.storeys.min(plan.floors.len());
    let budget = STOREY_TRIS.min(HOUSE_TRIS / storeys.max(1));
    for k in 0..storeys {
        let t = storey_of(h, pieces, k);
        let mut out: Vec<Item> = Vec::new();
        for r in 0..plan.floors[k].rooms.len() {
            let mut walls: Vec<Stretch> = Vec::new();
            stretches(h, plan, k, r, &mut walls);
            let mut windows: Vec<Window> = Vec::new();
            for i in 0..h.cuts.len() {
                let c = h.cuts[i];
                if c.floor != k || c.door || c.side < 0 {
                    continue;
                }
                let (v, dir) = if c.side == 1 || c.side == 3 { (c.t0, -1.0) } else { (c.t1, 1.0) };
                let mid = (c.lo + c.hi) * 0.5;
                let (a, f) = if c.along_i { (mid, v + dir * 4.0) } else { (v + dir * 4.0, mid) };
                if room_at(h, plan, k, a, f) == r as i32 {
                    windows.push(Window { c: c, wall: Stretch { along_i: c.along_i, v: v, dir: dir, u0: c.lo, u1: c.hi } });
                }
            }
            let key = mix(mix(house_key(&h.spec), k as u32 + 1), r as u32 + 101);
            fill(&Room { pal: pal, h: h, plan: plan, t: &t, r: r, key: key, walls: walls, windows: windows }, pieces, &mut out);
        }
        keep_ways(h, pieces, k, &mut out);
        // the first of every room before the last of any
        let mut spent = 0;
        for rank in 0..4u8 {
            let mut i = 0;
            while i < out.len() {
                if out[i].rank == rank {
                    let it = out.remove(i);
                    if spent + it.tris() <= budget {
                        spent += it.tris();
                        all.push(it);
                    }
                } else {
                    i += 1;
                }
            }
        }
    }
    all
}

// Has the house as it is now room for it? Not where a piece was put since, on a window that is boarded, on a wall that is broken, or
// by a place where loot lies.
pub fn stays(h: &HouseWalk, it: &Item, pieces: &Vec<Piece>, keep: &Vec<Keep>) -> bool {
    let s = &h.spec;
    for n in 0..it.parts.len() {
        let b = &it.parts[n];
        for i in 0..pieces.len() {
            if pieces[i].state == PLACED && pieces[i].floor == it.floor && meet(b, &piece_block(s, &pieces[i])) {
                return false;
            }
        }
        for i in 0..h.holes.len() {
            let c = h.holes[i];
            if c.floor == it.floor && meet(b, &about(&c, 6.0, 8.0, c.z0 - 1.0, c.z1 + 4.0)) {
                return false;
            }
        }
        if it.kind == CURTAIN {
            for i in 0..h.boards.len() {
                if meet(&grown(b, 8.0), &h.boards[i].b) {
                    return false;
                }
            }
        }
        for i in 0..keep.len() {
            let q = keep[i];
            let (a, f) = housewalk::to_local(s, q.x, q.y);
            if q.z0 - b.z1 >= 10.0 || b.z0 - q.z1 >= 10.0 {
                continue;
            }
            let (da, df) = (a - a.max(b.a0).min(b.a1), f - f.max(b.f0).min(b.f1));
            if da * da + df * df < q.r * q.r {
                return false;
            }
        }
    }
    true
}

// The clutter of an open house into `b`, about (ox, oy). `keep`: where loot lies in it.
pub fn build(b: &mut Batch, pal: &Pal, h: &HouseWalk, plan: &HousePlan, pieces: &Vec<Piece>, keep: &Vec<Keep>, ox: f64, oy: f64) {
    let s = &h.spec;
    let own = upkeep::own(pal, s.lcx, s.lcy);
    let pal = own.as_ref().unwrap_or(pal);
    let first = b.colors.len();
    let items = place(pal, h, plan, pieces);
    let lit = nightlights::lit_rooms(h, plan);
    let fr = Frame { x: s.lcx - ox, y: s.lcy - oy, fx: s.fx, fy: s.fy };
    let at = |p: [f64; 3]| -> Vec3 { fr.at(p[0], p[1], p[2]) };
    for n in 0..items.len() {
        let it = &items[n];
        if !stays(h, it, pieces, keep) {
            continue;
        }
        // a room with somebody at home is lit
        let home = it.floor < lit.len() && it.room < lit[it.floor].len() && lit[it.floor][it.room];
        for i in 0..it.faces.len() {
            let q = it.faces[i];
            b.mat = q.mat | MAT_INDOOR | if home { MAT_LIT } else { 0 };
            if q.corners == 4 {
                quad_pts(b, at(q.p[0]), at(q.p[1]), at(q.p[2]), at(q.p[3]), at(q.inside), q.col);
            } else {
                tri_pts(b, at(q.p[0]), at(q.p[1]), at(q.p[2]), at(q.inside), q.col);
            }
        }
    }
    b.mat = MAT_PLAIN;
    upkeep::mark(b, first, pal);
}

// ---- which houses have theirs drawn

// The open houses whose footprint is within `reach` of (x, y) and which have clutter, the nearest first: how far, the chunk's slot and
// the house there.
pub fn near(world: &World, x: f64, y: f64, reach: f64) -> Vec<(f64, usize, usize)> {
    let mut found: Vec<(usize, usize)> = Vec::new();
    world.open_houses_near(x, y, reach, &mut found);
    let mut out: Vec<(f64, usize, usize)> = Vec::new();
    for n in 0..found.len() {
        let (i, k) = found[n];
        let h = &world.slots[i].open[k];
        let away = housewalk::footprint_away(&h.spec, x, y);
        if away > reach || !wanted(&h.spec) || of_house(world, h).is_none() {
            continue;
        }
        let mut at = out.len();
        while at > 0 && out[at - 1].0 > away {
            at -= 1;
        }
        out.insert(at, (away, i, k));
    }
    out
}

// Changes when anything does that can change what is drawn of a house's clutter; `loot` stands for what the places of its loot go by.
pub fn stamp(world: &World, h: &HouseWalk, loot: u32) -> u32 {
    let mut n = mix(loot, h.tris);
    n = mix(n, h.cuts.len() as u32 + ((h.doors.len() as u32) << 8) + ((h.leaves.len() as u32) << 16) + ((h.pieces.len() as u32) << 24));
    for i in 0..h.holes.len() {
        let c = h.holes[i];
        n = mix(mix(n, (c.lo * 4.0) as i64 as u32), (c.z0 * 4.0) as i64 as u32);
        n = mix(n, (c.t0 * 4.0) as i64 as u32);
    }
    for i in 0..h.boards.len() {
        let b = h.boards[i].b;
        n = mix(mix(n, (b.a0 * 4.0) as i64 as u32), (b.f0 * 4.0) as i64 as u32);
        n = mix(n, (b.z0 * 4.0) as i64 as u32);
    }
    if let Some(p) = housewalk::find_plan(&world.plans, &h.spec) {
        n = mix(n, furniture_stamp(&world.plans[p].pieces));
    }
    n
}

// The house's plan and furniture, once it has all of it.
pub fn of_house<'a>(world: &'a World, h: &HouseWalk) -> Option<(&'a HousePlan, &'a Vec<Piece>)> {
    match housewalk::find_plan(&world.plans, &h.spec) {
        Some(p) if world.plans[p].ready() => Some((&world.plans[p].plan, &world.plans[p].pieces)),
        _ => None,
    }
}
