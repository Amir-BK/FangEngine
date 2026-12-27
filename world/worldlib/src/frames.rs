// frames - what the pieces of a house of one's own look like (survival::framing; where they are and what they stop is blocks.rs): a deck of
// boards on joists and stilts, walls of studs with siding and then sheet metal on them, a post where two walls meet, doorways and window
// walls with their boards. The door itself is drawn apart from them, since it moves.

use fang::batch::{Batch, MAT_PLAIN};
use fang::color::Color;
use fang::math::{cos, sin, Vec3, PI};
use survival::building::SIDE;
use survival::framing::{self, DECK, DOORWAY, DOOR_HALF, DOOR_HIGH, FAR_SIDE, FLOOR, HEAD, HIGH, HUNG, BARRED, PLATED, POST, SILL, THIN, WALL, WINDOW_HALF};
use survival::structure;

use crate::blocks::{Blocks, Built};
use crate::mats::{MAT_ENAMEL, MAT_WOOD};
use crate::shapes::{pt, quad_pts};

const HALF: f64 = SIDE * 0.5;
const STUD: Color = Color { r: 196, g: 158, b: 106 };
const WOODS: [Color; 4] = [Color { r: 158, g: 124, b: 84 }, Color { r: 146, g: 113, b: 75 }, Color { r: 168, g: 134, b: 93 }, Color { r: 137, g: 106, b: 71 }];
const STEEL: Color = Color { r: 126, g: 128, b: 130 };
const RIB: Color = Color { r: 150, g: 152, b: 152 };
const RUST: Color = Color { r: 118, g: 82, b: 58 };
const IRON: Color = Color { r: 62, g: 62, b: 66 };
const ROW: f64 = 11.25; // a board of the siding: eight of them up a wall
const LEAF: f64 = 1.2; // half as thick as a door is

fn shade(c: Color, k: f64) -> Color {
    let f = |v: u8| -> u8 { ((v as f64) * k).max(0.0).min(255.0) as u8 };
    Color::rgb(f(c.r), f(c.g), f(c.b))
}

// Draws at one piece: `u` along it, `v` across, `z` up from its foot.
struct Pen<'a> {
    p: &'a Built,
    ox: f64,
    oy: f64,
    worn: f64, // the more it has been beaten the darker it is
}

impl Pen<'_> {
    fn at(&self, u: f64, v: f64, z: f64) -> Vec3 {
        let (x, y) = self.p.world(u, v);
        pt(x - self.ox, self.p.z + z, y - self.oy)
    }

    fn slab(&self, b: &mut Batch, u: (f64, f64), v: (f64, f64), z: (f64, f64), col: Color) {
        let col = shade(col, self.worn);
        let p = [self.at(u.0, v.0, z.0), self.at(u.1, v.0, z.0), self.at(u.1, v.1, z.0), self.at(u.0, v.1, z.0), self.at(u.0, v.0, z.1), self.at(u.1, v.0, z.1), self.at(u.1, v.1, z.1), self.at(u.0, v.1, z.1)];
        let inside = self.at((u.0 + u.1) * 0.5, (v.0 + v.1) * 0.5, (z.0 + z.1) * 0.5);
        quad_pts(b, p[4], p[5], p[6], p[7], inside, shade(col, 1.04));
        quad_pts(b, p[0], p[1], p[2], p[3], inside, shade(col, 0.8));
        for i in 0..4 {
            let j = (i + 1) % 4;
            quad_pts(b, p[i], p[j], p[j + 4], p[i + 4], inside, col);
        }
    }

    // Boards one over the other on both faces, from z.0 to z.1.
    fn siding(&self, b: &mut Batch, u: (f64, f64), z: (f64, f64), near: bool) {
        b.mat = MAT_WOOD;
        if !near {
            self.slab(b, u, (-THIN, THIN), z, WOODS[0]);
            return;
        }
        let rows = ((z.1 - z.0) / ROW).round().max(1.0);
        let high = (z.1 - z.0) / rows;
        for k in 0..rows as i32 {
            let from = z.0 + high * (k as f64);
            // (no two alike, and not the same in the wall beside it)
            let n = ((self.p.x * 0.37 + self.p.y * 0.71).abs() as usize).wrapping_mul(7).wrapping_add(k as usize * 3);
            let col = WOODS[n % 4];
            self.slab(b, u, (1.0, THIN), (from + 0.25, from + high), col);
            self.slab(b, u, (-THIN, -1.0), (from + 0.25, from + high), col);
        }
    }

    // A sheet of ribbed metal on the face at v.0.
    fn sheet(&self, b: &mut Batch, u: (f64, f64), v: (f64, f64), z: (f64, f64), near: bool) {
        b.mat = MAT_ENAMEL;
        self.slab(b, u, (v.0.min(v.1), v.0.max(v.1)), z, STEEL);
        if !near {
            return;
        }
        let out = v.1 + (v.1 - v.0).signum() * 0.8;
        let ribs = ((u.1 - u.0) / 8.0).floor().max(2.0);
        for k in 0..ribs as i32 {
            let m = u.0 + (u.1 - u.0) * ((k as f64) + 0.5) / ribs;
            self.slab(b, (m - 1.5, m + 1.5), (v.1.min(out), v.1.max(out)), (z.0 + 0.6, z.1 - 0.6), if k % 5 == 3 { RUST } else { RIB });
        }
    }
}

// Is this the first of the walls (or tiles) that have a post at this corner? The others leave it to that one.
fn first_at(all: &Blocks, i: usize, x: f64, y: f64) -> bool {
    let b = &all.list[i];
    let floor = framing::kind_of(b.kind) == FLOOR;
    let e = HALF;
    for k in all.pick(x, x, y, y) {
        let o = &all.list[k];
        if k >= i || !o.framed() || (framing::kind_of(o.kind) == FLOOR) != floor || (o.z - b.z).abs() > 1.0 {
            continue;
        }
        let (u, v) = o.local(x, y);
        if (u.abs() - e).abs() < 0.6 && (if floor { (v.abs() - e).abs() } else { v.abs() }) < 0.6 {
            return false;
        }
    }
    true
}

// Piece `i`, and the posts at its ends that no other has.
pub fn draw(all: &Blocks, i: usize, ox: f64, oy: f64, near: bool, b: &mut Batch) {
    let p = &all.list[i];
    let mut posts = [false; 4];
    let ends = if framing::kind_of(p.kind) == FLOOR { 4 } else { 2 };
    for k in 0..ends {
        let (u, v) = corner(p, k);
        let (x, y) = p.world(u, v);
        posts[k] = first_at(all, i, x, y);
    }
    solid(p, posts, ox, oy, near, b);
}

fn corner(p: &Built, k: usize) -> (f64, f64) {
    let u = if k & 1 == 0 { -HALF } else { HALF };
    (u, if framing::kind_of(p.kind) != FLOOR { 0.0 } else if k & 2 == 0 { -HALF } else { HALF })
}

// A piece with these of its posts.
fn solid(p: &Built, posts: [bool; 4], ox: f64, oy: f64, near: bool, b: &mut Batch) {
    let (kind, count) = (framing::kind_of(p.kind), framing::stage_of(p.kind));
    let pen = Pen { p: p, ox: ox, oy: oy, worn: 0.6 + 0.4 * p.left.max(0.0).min(1.0) };
    let deep = p.foot - p.z;
    b.mat = MAT_WOOD;
    if kind == FLOOR {
        for k in 0..4 {
            if posts[k] && deep < -0.5 {
                let (u, v) = corner(p, k);
                pen.slab(b, (u - 2.0, u + 2.0), (v - 2.0, v + 2.0), (deep, 0.4), STUD);
            }
        }
        if !near {
            pen.slab(b, (-HALF, HALF), (-HALF, HALF), (0.0, DECK), WOODS[2]);
            return;
        }
        for v in [-HALF + 0.3, -1.5, HALF - 3.3] {
            pen.slab(b, (-HALF, HALF), (v, v + 3.0), (0.0, DECK - 1.6), shade(STUD, 0.85));
        }
        for k in 0..5 {
            let u = -HALF + 8.0 * (k as f64);
            let n = ((p.x * 0.53 + p.y * 0.29).abs() as usize).wrapping_add(k * 3);
            pen.slab(b, (u + 0.2, u + 7.8), (-HALF, HALF), (DECK - 1.6, DECK), WOODS[n % 4]);
        }
        return;
    }
    for k in 0..2 {
        if posts[k] {
            let (u, _v) = corner(p, k);
            pen.slab(b, (u - POST, u + POST), (-POST, POST), (deep.min(0.0), HIGH + 0.4), STUD);
        }
    }
    let within = (-HALF + POST, HALF - POST);
    if kind == WALL {
        if near || count == 1 {
            pen.slab(b, within, (-1.0, 1.0), (0.0, 3.0), STUD);
            pen.slab(b, within, (-1.0, 1.0), (HIGH - 3.0, HIGH), STUD);
            for u in [-7.2, 4.2] {
                pen.slab(b, (u, u + 3.0), (-1.0, 1.0), (3.0, HIGH - 3.0), STUD);
            }
        }
        if count >= 2 {
            pen.siding(b, within, (0.0, HIGH), near);
        }
        if count >= 3 {
            pen.sheet(b, within, (THIN, THIN + 0.7), (1.0, HIGH - 1.0), near);
            pen.sheet(b, within, (-THIN, -THIN - 0.7), (1.0, HIGH - 1.0), near);
        }
    } else if kind == DOORWAY {
        pen.slab(b, (-DOOR_HALF, DOOR_HALF), (-THIN - 0.6, THIN + 0.6), (DOOR_HIGH, DOOR_HIGH + 3.0), STUD);
        pen.siding(b, within, (DOOR_HIGH + 3.0, HIGH), near);
    } else {
        pen.siding(b, within, (0.0, SILL - 1.5), near);
        pen.siding(b, within, (HEAD, HIGH), near);
        for side in [-1.0, 1.0] {
            let (a, c) = (side * WINDOW_HALF, side * (HALF - POST));
            pen.slab(b, (a.min(c), a.max(c)), (-THIN, THIN), (SILL - 1.5, HEAD), WOODS[1]);
        }
        pen.slab(b, (-WINDOW_HALF - 1.5, WINDOW_HALF + 1.5), (-THIN - 1.6, THIN + 1.6), (SILL - 1.5, SILL), STUD);
        // what is nailed over it is on the side it was put up from
        let to = if p.turn & FAR_SIDE != 0 { 1.0 } else { -1.0 };
        let face = |from: f64, till: f64| -> (f64, f64) { (to * from, to * till) };
        if kind == PLATED {
            if count > 1 {
                pen.sheet(b, (-WINDOW_HALF - 3.0, WINDOW_HALF + 3.0), face(THIN, THIN + 0.9), (SILL - 1.0, HEAD + 3.0), near);
            }
        } else {
            for n in 1..count {
                let quarter = (HEAD - SILL) * 0.25;
                let z = SILL + quarter * (structure::plank_at(n - 1) as f64);
                let v = face(THIN + 0.1, THIN + 1.9);
                b.mat = MAT_WOOD;
                pen.slab(b, (-HALF + 1.0 + (n % 2) as f64, HALF - 2.0), (v.0.min(v.1), v.0.max(v.1)), (z + 0.6, z + quarter - 0.4), WOODS[(n as usize * 3) % 4]);
            }
        }
    }
}

// A door, so far open (0 to 1), and its bars.
fn leaf(p: &Built, t: f64, ox: f64, oy: f64, b: &mut Batch) {
    let e = t * t * (3.0 - 2.0 * t);
    let to = if p.turn & FAR_SIDE != 0 { 1.0 } else { -1.0 };
    let turn = (e as f32) * PI * 0.5;
    // it hangs on the post at the low end, and is a piece of its own there, turned
    let mut q = *p;
    let (x, y) = p.world(-DOOR_HALF + 0.4, 0.0);
    let (c, s) = (cos(turn) as f64, sin(turn) as f64 * to);
    q.x = x;
    q.y = y;
    q.ux = p.ux * c - p.uy * s;
    q.uy = p.uy * c + p.ux * s;
    let pen = Pen { p: &q, ox: ox, oy: oy, worn: 0.6 + 0.4 * p.left.max(0.0).min(1.0) };
    let long = 2.0 * DOOR_HALF - 0.8;
    b.mat = MAT_WOOD;
    for k in 0..4 {
        let part = long / 4.0;
        pen.slab(b, (part * (k as f64) + 0.15, part * ((k + 1) as f64) - 0.15), (-LEAF * 0.6, LEAF * 0.6), (0.6, DOOR_HIGH - 0.6), WOODS[(k * 3 + 1) % 4]);
    }
    for z in [10.0, 58.0] {
        pen.slab(b, (1.0, long - 1.0), (-LEAF - 0.8, LEAF + 0.8), (z, z + 6.0), shade(STUD, 0.86));
    }
    b.mat = MAT_PLAIN;
    for z in [11.8, 59.8] {
        pen.slab(b, (0.0, 9.0), (-LEAF - 1.1, LEAF + 1.1), (z, z + 2.0), IRON);
    }
    pen.slab(b, (long - 5.0, long - 3.4), (-LEAF - 2.6, LEAF + 2.6), (34.0, 38.0), IRON);
    if framing::stage_of(p.kind) == BARRED {
        let pen = Pen { p: p, ox: ox, oy: oy, worn: 1.0 };
        let v = (to * (THIN + 1.2), to * (THIN + 4.2));
        b.mat = MAT_WOOD;
        for z in [26.0, 48.0] {
            pen.slab(b, (-HALF - 1.0, HALF + 1.0), (v.0.min(v.1), v.0.max(v.1)), (z, z + 6.0), WOODS[2]);
        }
    }
}

// The doors within `far` of (x, y), as they are now.
pub fn draw_leaves(all: &Blocks, x: f64, y: f64, far: f64, ox: f64, oy: f64, b: &mut Batch) {
    if !all.framed {
        return;
    }
    let was = b.mat;
    for p in all.list.iter() {
        if !p.framed() || framing::kind_of(p.kind) != DOORWAY || framing::stage_of(p.kind) < HUNG || (p.x - x).abs() > far || (p.y - y).abs() > far {
            continue;
        }
        let mut t = if p.open() { 1.0 } else { 0.0 };
        let mut q = *p;
        if let Some(s) = all.swings.iter().find(|s| (s.at[0] - p.x).abs() + (s.at[1] - p.y).abs() + (s.at[2] - p.z).abs() < 1.0) {
            t = if s.open { s.done } else { 1.0 - s.done };
            if framing::stage_of(p.kind) == HUNG {
                q.turn = if s.far { FAR_SIDE } else { 0 };
            }
        }
        leaf(&q, t, ox, oy, b);
    }
    b.mat = was;
}

// A piece as it will be, alone: for its plan, which is drawn see-through.
pub fn draw_ghost(p: &Built, ox: f64, oy: f64, b: &mut Batch) {
    let was = b.mat;
    let (kind, count) = (framing::kind_of(p.kind), framing::stage_of(p.kind));
    if kind == DOORWAY && count >= HUNG {
        leaf(p, 0.0, ox, oy, b);
    } else {
        solid(p, [true; 4], ox, oy, true, b);
    }
    b.mat = was;
}
