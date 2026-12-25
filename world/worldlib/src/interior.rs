// interior - the mesh of a house one can walk into, drawn from the same lists that stop its walkers (housewalk.rs): the walls with their
// openings and reveals, floors, ceilings, the stair and its rail, door and window frames, open door leaves and the steps outside. The
// roof is the closed house's (town.rs).
//
// The walls are drawn as the union of their boxes: the plan is cut into a grid by every edge of every wall, hole and room, and each cell
// is solid over some heights. A face is drawn only where a solid meets something that is not, so no two faces share a plane and nothing
// is left open however the walls of a plan meet.

use fang::batch::{grain_along, Batch, MAT_BRICK, MAT_CONCRETE, MAT_INDOOR, MAT_PLAIN, MAT_PLASTER, MAT_SHINGLE, MAT_SIDING, MAT_TILE, MAT_WOOD};
use fang::color::Color;
use fang::math::Vec3;
use worldgen::houseplan::{HousePlan, ROOM_BATHROOM, ROOM_BEDROOM, ROOM_HALL, ROOM_KITCHEN, ROOM_LIVING};

use crate::barn;
use crate::breakwall::join;
use crate::flats;
use crate::gfx::Pal;
use crate::housewalk::{Block, Cut, HouseWalk, PLATFORM, TREADS, TREAD_RUN};
use crate::premises;
use crate::shapes::quad_pts;
use crate::town::Frame;

pub(crate) const FACE_A: usize = 0; // a face across `a`, one across `f`, a level one
pub(crate) const FACE_F: usize = 1;
pub(crate) const FACE_H: usize = 2;

// One face: a rectangle at `p` on the axis it faces (towards `dir`), from u0 to u1 and v0 to v1 on the two others (in the order a, f, h).
pub(crate) fn face(b: &mut Batch, fr: &Frame, axis: usize, p: f64, u0: f64, u1: f64, v0: f64, v1: f64, dir: f64, col: Color) {
    if u1 - u0 < 0.01 || v1 - v0 < 0.01 {
        return;
    }
    let um = (u0 + u1) * 0.5;
    let vm = (v0 + v1) * 0.5;
    let back = p - dir * 8.0;
    let (q0, q1, q2, q3, inside): (Vec3, Vec3, Vec3, Vec3, Vec3) = if axis == FACE_A {
        (fr.at(p, u0, v0), fr.at(p, u1, v0), fr.at(p, u1, v1), fr.at(p, u0, v1), fr.at(back, um, vm))
    } else if axis == FACE_F {
        (fr.at(u0, p, v0), fr.at(u1, p, v0), fr.at(u1, p, v1), fr.at(u0, p, v1), fr.at(um, back, vm))
    } else {
        (fr.at(u0, v0, p), fr.at(u1, v0, p), fr.at(u1, v1, p), fr.at(u0, v1, p), fr.at(um, vm, back))
    };
    // a floor is drawn in many pieces: their boards and tiles all run across the front of the house, not along each piece
    let was = b.grain;
    if axis == FACE_H {
        b.grain = grain_along(-fr.fy as f32, fr.fx as f32);
    }
    quad_pts(b, q0, q1, q2, q3, inside, col);
    b.grain = was;
}

fn cuboid(b: &mut Batch, fr: &Frame, k: &Block, col: Color) {
    fr.cuboid(b, k.a0, k.a1, k.f0, k.f1, k.z0, k.z1, col);
}

// A box given along and across a cut's wall.
fn cut_box(b: &mut Batch, fr: &Frame, c: &Cut, u0: f64, u1: f64, v0: f64, v1: f64, z0: f64, z1: f64, col: Color) {
    if c.along_i {
        fr.cuboid(b, u0, u1, v0.min(v1), v0.max(v1), z0, z1, col);
    } else {
        fr.cuboid(b, v0.min(v1), v0.max(v1), u0, u1, z0, z1, col);
    }
}

// Sorted, without repeats.
fn add_line(lines: &mut Vec<f64>, v: f64, lo: f64, hi: f64) {
    if v < lo - 0.01 || v > hi + 0.01 {
        return;
    }
    let mut i = 0;
    while i < lines.len() && lines[i] < v - 0.05 {
        i += 1;
    }
    if i < lines.len() && lines[i] - v < 0.05 {
        return;
    }
    lines.push(v);
    let mut k = lines.len() - 1;
    while k > i {
        lines[k] = lines[k - 1];
        k -= 1;
    }
    lines[i] = v;
}

// What one cell of the grid holds on one storey.
#[derive(Clone, Copy)]
struct Cell {
    wall: bool,
    c0: f64, // the heights a hole takes out of the wall (none when c0 >= c1)
    c1: f64,
    door: bool,
    room: u8,
    hole: bool,    // the floor is open here (a stair comes up)
    up_hole: bool, // the ceiling is open here (a stair goes up)
    gone: [(f64, f64); GONE], // and the heights broken out of it (breakwall.rs), from the bottom up: the first `gones`
    gones: usize,
}

const GONE: usize = 6;

// The heights over which a cell is solid.
fn solid(c: &Cell, z0: f64, z1: f64, out: &mut Vec<(f64, f64)>) {
    out.clear();
    if !c.wall {
        return;
    }
    if c.gones > 0 {
        let mut take: Vec<(f64, f64)> = Vec::new();
        if c.c0 < c.c1 {
            take.push((c.c0, c.c1));
        }
        for n in 0..c.gones {
            take.push(c.gone[n]);
        }
        out.push((z0, z1));
        less(out, &take);
        return;
    }
    if c.c0 >= c.c1 {
        out.push((z0, z1));
        return;
    }
    if c.c0 - z0 > 0.01 {
        out.push((z0, c.c0));
    }
    if z1 - c.c1 > 0.01 {
        out.push((c.c1, z1));
    }
}

// `pieces` less the stretches in `take`.
fn less(pieces: &mut Vec<(f64, f64)>, take: &Vec<(f64, f64)>) {
    for t in 0..take.len() {
        let (c0, c1) = take[t];
        let mut out: Vec<(f64, f64)> = Vec::new();
        for k in 0..pieces.len() {
            let (lo, hi) = pieces[k];
            if c1 <= lo || c0 >= hi {
                out.push((lo, hi));
                continue;
            }
            if c0 - lo > 0.01 {
                out.push((lo, c0));
            }
            if hi - c1 > 0.01 {
                out.push((c1, hi));
            }
        }
        *pieces = out;
    }
}

struct Paint {
    wall: Color,
    wall_mat: u8,
    plinth: Color,
    trim: Color,
    ceiling: Color,
    wood: Color,
    tile: Color,
    core: Color, // of a wall where it is broken
}

fn room_colour(pal: &Pal, room: u8) -> Color {
    if let Some(c) = premises::room_colour(pal, room) {
        c
    } else if let Some(c) = flats::room_colour(pal, room) {
        c
    } else if let Some(c) = crate::lodge::room_colour(pal, room) {
        c
    } else if let Some(c) = crate::wharf::room_colour(pal, room) {
        c
    } else if room == ROOM_LIVING {
        pal.hex(0xd9c3a0)
    } else if room == ROOM_KITCHEN {
        pal.hex(0xe4d8a6)
    } else if room == ROOM_BEDROOM {
        pal.hex(0x9fb3cf)
    } else if room == ROOM_BATHROOM {
        pal.hex(0x9cc7bd)
    } else {
        pal.hex(0xcfc8ba)
    }
}

struct Grid {
    xs: Vec<f64>,
    ys: Vec<f64>,
    nx: usize,
    ny: usize,
}

fn cells_of(g: &Grid, h: &HouseWalk, plan: &HousePlan, k: usize) -> Vec<Cell> {
    let mut cells: Vec<Cell> = Vec::new();
    for j in 0..g.ny {
        for i in 0..g.nx {
            let a = (g.xs[i] + g.xs[i + 1]) * 0.5;
            let f = (g.ys[j] + g.ys[j + 1]) * 0.5;
            let mut c = Cell { wall: h.wall_at(k, a, f), c0: 1.0e9, c1: -1.0e9, door: false, room: ROOM_HALL, hole: false, up_hole: false, gone: [(0.0, 0.0); GONE], gones: 0 };
            if c.wall {
                for n in 0..h.cuts.len() {
                    let cut = h.cuts[n];
                    if cut.floor == k && cut.covers(a, f) {
                        c.c0 = c.c0.min(cut.z0);
                        c.c1 = c.c1.max(cut.z1);
                        c.door = c.door || cut.door;
                    }
                }
                if h.holes.len() > 0 {
                    let mut open: Vec<(f64, f64)> = Vec::new();
                    for n in 0..h.holes.len() {
                        if h.holes[n].floor == k && h.holes[n].covers(a, f) {
                            join(&mut open, h.holes[n].z0, h.holes[n].z1);
                        }
                    }
                    c.gones = open.len().min(GONE);
                    for n in 0..c.gones {
                        c.gone[n] = open[n];
                    }
                }
            }
            let ci = (a - h.a0) / (h.a1 - h.a0) * (plan.cw as f64);
            let cj = (f - h.f0) / (h.f1 - h.f0) * (plan.ch as f64);
            let r = plan.floors[k].room_at(ci, cj, plan.cw, plan.ch);
            if r >= 0 {
                c.room = plan.floors[k].rooms[r as usize].kind;
            }
            for n in 0..h.stairs.len() {
                let s = h.stairs[n];
                if s.b.has(a, f) {
                    if s.floor == k {
                        c.up_hole = true;
                    } else if s.floor + 1 == k {
                        c.hole = true;
                    }
                }
            }
            cells.push(c);
        }
    }
    cells
}

// The vertical faces between two neighbouring cells (either may be outside the house: -1), on the line `p` of the axis, over u0..u1.
fn sides(b: &mut Batch, fr: &Frame, h: &HouseWalk, pal: &Pal, paint: &Paint, cells: &Vec<Cell>, k: usize, lo_cell: i32, hi_cell: i32, axis: usize, p: f64, u0: f64, u1: f64) {
    let z0 = h.wall_z0(k);
    let z1 = h.wall_z1(k);
    for turn in 0..2 {
        // the faces of the lower cell look up the axis, those of the higher one down it
        let (from, to, dir) = if turn == 0 { (lo_cell, hi_cell, 1.0) } else { (hi_cell, lo_cell, -1.0) };
        if from < 0 {
            continue;
        }
        let mut pieces: Vec<(f64, f64)> = Vec::new();
        solid(&cells[from as usize], z0, z1, &mut pieces);
        if to >= 0 {
            let mut other: Vec<(f64, f64)> = Vec::new();
            solid(&cells[to as usize], z0, z1, &mut other);
            less(&mut pieces, &other);
        }
        for n in 0..pieces.len() {
            let (lo, hi) = pieces[n];
            if to < 0 && h.spec.civic == crate::sites::CONTROL {
                crate::sites::shaft_face(b, fr, h, pal, axis, p, u0, u1, lo, hi, dir);
                continue;
            }
            if to < 0 {
                // outside: the plinth and the wall, as the closed house has them
                let plinth_top = h.floor_z(0);
                if lo < plinth_top {
                    b.mat = MAT_CONCRETE;
                    face(b, fr, axis, p, u0, u1, lo, hi.min(plinth_top), dir, paint.plinth);
                }
                if hi > plinth_top {
                    b.mat = paint.wall_mat;
                    face(b, fr, axis, p, u0, u1, lo.max(plinth_top), hi, dir, paint.wall);
                }
                continue;
            }
            let other = cells[to as usize];
            let lo = lo.max(h.floor_z(k));
            if other.wall && (other.gones > 0 || cells[from as usize].gones > 0) {
                b.mat = MAT_PLASTER;
                face(b, fr, axis, p, u0, u1, lo, hi, dir, paint.core);
            } else if other.wall {
                b.mat = MAT_PLAIN | MAT_INDOOR;
                face(b, fr, axis, p, u0, u1, lo, hi, dir, paint.trim);
            } else {
                if barn::is(h.spec.civic) {
                    b.mat = MAT_SIDING | MAT_INDOOR;
                    face(b, fr, axis, p, u0, u1, lo, hi, dir, barn::room_colour(pal, &h.spec));
                } else {
                    b.mat = MAT_PLASTER | MAT_INDOOR;
                    face(b, fr, axis, p, u0, u1, lo, hi, dir, room_colour(pal, other.room));
                }
            }
        }
    }
}

fn storey(b: &mut Batch, fr: &Frame, h: &HouseWalk, pal: &Pal, paint: &Paint, g: &Grid, cells: &Vec<Cell>, below: &Vec<Cell>, k: usize) {
    let nx = g.nx;
    let ny = g.ny;
    let fz = h.floor_z(k);
    let cz = h.ceil_z(k);
    for j in 0..ny {
        for i in 0..nx + 1 {
            let lo = if i == 0 { -1 } else { (j * nx + i - 1) as i32 };
            let hi = if i == nx { -1 } else { (j * nx + i) as i32 };
            sides(b, fr, h, pal, paint, cells, k, lo, hi, FACE_A, g.xs[i], g.ys[j], g.ys[j + 1]);
        }
    }
    for j in 0..ny + 1 {
        for i in 0..nx {
            let lo = if j == 0 { -1 } else { ((j - 1) * nx + i) as i32 };
            let hi = if j == ny { -1 } else { (j * nx + i) as i32 };
            sides(b, fr, h, pal, paint, cells, k, lo, hi, FACE_F, g.ys[j], g.xs[i], g.xs[i + 1]);
        }
    }
    for j in 0..ny {
        for i in 0..nx {
            let c = cells[j * nx + i];
            let (u0, u1, v0, v1) = (g.xs[i], g.xs[i + 1], g.ys[j], g.ys[j + 1]);
            let threshold = c.wall && (c.door && c.c0 <= fz + 0.01 || c.gones > 0 && c.gone[0].0 <= fz + 0.01);
            if (!c.wall || threshold) && !c.hole {
                if c.room == ROOM_KITCHEN || c.room == ROOM_BATHROOM || c.room == flats::STAIRWELL || premises::tiled(c.room) {
                    b.mat = MAT_CONCRETE | MAT_INDOOR;
                    face(b, fr, FACE_H, fz, u0, u1, v0, v1, 1.0, paint.tile);
                } else {
                    b.mat = MAT_WOOD | MAT_INDOOR;
                    face(b, fr, FACE_H, fz, u0, u1, v0, v1, 1.0, paint.wood);
                }
            }
            if !c.wall && !c.up_hole && !barn::is(h.spec.civic) {
                // (a barn's hall is open to its roof: barn.rs draws that)
                b.mat = MAT_PLASTER | MAT_INDOOR;
                face(b, fr, FACE_H, cz, u0, u1, v0, v1, -1.0, paint.ceiling);
            }
            if c.wall && c.gones > 0 {
                // over and under what is broken out of it
                let mut left: Vec<(f64, f64)> = Vec::new();
                solid(&c, h.wall_z0(k), h.wall_z1(k), &mut left);
                b.mat = MAT_PLASTER;
                for n in 0..left.len() {
                    let (lo, hi) = left[n];
                    if h.wall_z1(k) - hi > 0.01 && (hi - fz).abs() > 0.02 {
                        face(b, fr, FACE_H, hi, u0, u1, v0, v1, 1.0, paint.core);
                    }
                    if lo - h.wall_z0(k) > 0.01 {
                        face(b, fr, FACE_H, lo, u0, u1, v0, v1, -1.0, paint.core);
                    }
                }
            } else if c.wall && c.c0 < c.c1 {
                b.mat = MAT_PLAIN;
                if !c.door && c.c0 - h.wall_z0(k) > 0.01 {
                    face(b, fr, FACE_H, c.c0, u0, u1, v0, v1, 1.0, paint.trim);
                }
                if h.wall_z1(k) - c.c1 > 0.01 {
                    face(b, fr, FACE_H, c.c1, u0, u1, v0, v1, -1.0, paint.trim);
                }
            }
            // the edge of the floor round a stair hole, where no wall of the storey below covers it
            if c.hole {
                let z0 = h.ceil_z(k - 1);
                b.mat = MAT_PLAIN | MAT_INDOOR;
                for e in 0..4 {
                    let (oi, oj) = if e == 0 { (i as i32 - 1, j as i32) } else if e == 1 { (i as i32 + 1, j as i32) } else if e == 2 { (i as i32, j as i32 - 1) } else { (i as i32, j as i32 + 1) };
                    if oi < 0 || oj < 0 || oi >= nx as i32 || oj >= ny as i32 {
                        continue;
                    }
                    let o = (oj as usize) * nx + (oi as usize);
                    if cells[o].hole || below[o].wall {
                        continue;
                    }
                    if e < 2 {
                        face(b, fr, FACE_A, if e == 0 { u0 } else { u1 }, v0, v1, z0, fz, if e == 0 { 1.0 } else { -1.0 }, paint.trim);
                    } else {
                        face(b, fr, FACE_F, if e == 2 { v0 } else { v1 }, u0, u1, z0, fz, if e == 2 { 1.0 } else { -1.0 }, paint.trim);
                    }
                }
            }
        }
    }
}

// The treads, each a solid step from the floor: its top, its riser, its two sides and, under the last, the back. A hung flight has an
// underside too, in steps.
fn stair(b: &mut Batch, fr: &Frame, h: &HouseWalk, pal: &Pal, n: usize) {
    let s = h.stairs[n];
    let tread_col = pal.hex(0xb07c4c);
    let side_col = pal.hex(0x83603f);
    let riser_col = pal.hex(0xcbb99a);
    b.mat = MAT_WOOD | MAT_INDOOR;
    let along_a = s.up == 1 || s.up == 3;
    let dir = if s.up == 1 || s.up == 2 { 1.0 } else { -1.0 }; // the way it climbs, along its axis
    for t in 0..TREADS {
        let k = s.tread(t);
        let under = s.b.z0 + (s.b.z1 - s.b.z0) * (t as f64) / (TREADS as f64);
        face(b, fr, FACE_H, k.z1, k.a0, k.a1, k.f0, k.f1, 1.0, tread_col);
        if s.hung {
            face(b, fr, FACE_H, k.z0, k.a0, k.a1, k.f0, k.f1, -1.0, side_col);
            if t + 1 < TREADS {
                let next = s.tread(t + 1).z0;
                if along_a {
                    face(b, fr, FACE_A, if dir > 0.0 { k.a1 } else { k.a0 }, k.f0, k.f1, k.z0, next, dir, side_col);
                } else {
                    face(b, fr, FACE_F, if dir > 0.0 { k.f1 } else { k.f0 }, k.a0, k.a1, k.z0, next, dir, side_col);
                }
            }
        }
        // the sides stand a hair in from the walls
        if along_a {
            let low = if dir > 0.0 { k.a0 } else { k.a1 };
            face(b, fr, FACE_A, low, k.f0, k.f1, under, k.z1, -dir, riser_col);
            face(b, fr, FACE_F, k.f0 + 0.3, k.a0, k.a1, k.z0, k.z1, -1.0, side_col);
            face(b, fr, FACE_F, k.f1 - 0.3, k.a0, k.a1, k.z0, k.z1, 1.0, side_col);
            if t == TREADS - 1 {
                face(b, fr, FACE_A, if dir > 0.0 { k.a1 } else { k.a0 }, k.f0, k.f1, k.z0, k.z1, dir, side_col);
            }
        } else {
            let low = if dir > 0.0 { k.f0 } else { k.f1 };
            face(b, fr, FACE_F, low, k.a0, k.a1, under, k.z1, -dir, riser_col);
            face(b, fr, FACE_A, k.a0 + 0.3, k.f0, k.f1, k.z0, k.z1, -1.0, side_col);
            face(b, fr, FACE_A, k.a1 - 0.3, k.f0, k.f1, k.z0, k.z1, 1.0, side_col);
            if t == TREADS - 1 {
                face(b, fr, FACE_F, if dir > 0.0 { k.f1 } else { k.f0 }, k.a0, k.a1, k.z0, k.z1, dir, side_col);
            }
        }
    }
}

fn rail(b: &mut Batch, fr: &Frame, h: &HouseWalk, pal: &Pal, n: usize) {
    let r = h.rails[n];
    let k = r.b;
    b.mat = MAT_WOOD | MAT_INDOOR;
    fr.cuboid(b, k.a0, k.a1, k.f0, k.f1, k.z1 - 3.0, k.z1, pal.hex(0x8a5a34));
    let (lo, hi) = if r.along_i { (k.a0, k.a1) } else { (k.f0, k.f1) };
    let posts = (((hi - lo) / 22.0).ceil() as i32).max(1);
    for p in 0..posts + 1 {
        let u = lo + 1.5 + (hi - lo - 3.0) * (p as f64) / (posts as f64);
        if r.along_i {
            let m = (k.f0 + k.f1) * 0.5;
            fr.cuboid(b, u - 1.5, u + 1.5, m - 1.5, m + 1.5, k.z0, k.z1 - 3.0, pal.hex(0xcbb99a));
        } else {
            let m = (k.a0 + k.a1) * 0.5;
            fr.cuboid(b, m - 1.5, m + 1.5, u - 1.5, u + 1.5, k.z0, k.z1 - 3.0, pal.hex(0xcbb99a));
        }
    }
}

// How wide the frame of a hole is beside it: 5, unless the leaf of an open door stands from the wall there with a face in line with the
// frame's end.
fn frame_width(h: &HouseWalk, c: &Cut) -> f64 {
    let meets = |along_i: bool, k: &Block, wide: f64| {
        let (lo, hi, t0, t1) = if along_i { (k.a0, k.a1, k.f0, k.f1) } else { (k.f0, k.f1, k.a0, k.a1) };
        let near = |v: f64| (v - c.lo + wide).abs() < 0.12 || (v - c.hi - wide).abs() < 0.12;
        along_i != c.along_i && lo < c.t1 + 2.0 && hi > c.t0 - 2.0 && k.z0 < c.z1 && k.z1 > c.z0 && (near(t0) || near(t1))
    };
    for wide in [5.0, 4.7, 5.3] {
        let leaf = h.leaves.iter().any(|l| meets(l.along_i, &l.b, wide));
        if !leaf && !h.doors.iter().any(|d| meets(h.cuts[d.cut].along_i == d.flat, &d.rest, wide)) {
            return wide;
        }
    }
    5.0
}

// The frame of a doorway or a window. It stands a little out of the wall and a little into the hole, so that it shares no plane with the
// wall round it.
fn frame(b: &mut Batch, fr: &Frame, pal: &Pal, c: &Cut, rich: bool, wide: f64) {
    let trim = pal.marker;
    // the outer face of an outer wall, and the way out; an inner wall has two faces alike
    let out: f64 = if c.side == 1 || c.side == 3 { 1.0 } else { -1.0 };
    let v_out = if out > 0.0 { c.t1 } else { c.t0 };
    let v_in = if out > 0.0 { c.t0 } else { c.t1 };
    let proud_out = if c.side >= 0 && rich { 5.0 } else { 1.5 };
    let (v0, v1) = (v_out + out * proud_out, v_in - out * 1.5);
    b.mat = if c.side < 0 { MAT_PLAIN | MAT_INDOOR } else { MAT_PLAIN };
    if c.door {
        // (the posts end inside the lintel, not at the height where an open leaf ends)
        cut_box(b, fr, c, c.lo - wide, c.lo + 1.0, v0, v1, c.z0, c.z1 - 0.5, trim);
        cut_box(b, fr, c, c.hi - 1.0, c.hi + wide, v0, v1, c.z0, c.z1 - 0.5, trim);
        cut_box(b, fr, c, c.lo - wide, c.hi + wide, v0, v1, c.z1 - 1.0, c.z1 + 5.0, trim);
        return;
    }
    if !rich {
        // the plain closed house has no frames: a sill to mark the window
        cut_box(b, fr, c, c.lo - 3.0, c.hi + 3.0, v_out + out * 3.0, v_in - out * 2.0, c.z0 - 2.5, c.z0 + 0.6, trim);
        return;
    }
    cut_box(b, fr, c, c.lo - wide, c.lo + 1.0, v0, v1, c.z0 + 0.6, c.z1 - 1.0, trim);
    cut_box(b, fr, c, c.hi - 1.0, c.hi + wide, v0, v1, c.z0 + 0.6, c.z1 - 1.0, trim);
    cut_box(b, fr, c, c.lo - wide, c.hi + wide, v0, v1, c.z1 - 1.0, c.z1 + 5.0, trim);
    // (inside 3.3 deep: counters, rails and other things along the wall have faces 3 from it)
    cut_box(b, fr, c, c.lo - 8.0, c.hi + 8.0, v_out + out * 9.0, v_in - out * 3.3, c.z0 - 3.0, c.z0 + 0.6, trim);
    // the bars across the opening: the closed window's one for every 42 units
    let panes = (((c.hi - c.lo) / 42.0 + 0.5) as i32).max(2);
    for p in 1..panes {
        let u = c.lo + (c.hi - c.lo) * (p as f64) / (panes as f64);
        cut_box(b, fr, c, u - 1.5, u + 1.5, v_out - out * 2.0, v_out - out * 5.0, c.z0 + 0.6, c.z1 - 1.0, trim);
    }
}

fn leaf(b: &mut Batch, fr: &Frame, h: &HouseWalk, pal: &Pal, n: usize, rich: bool) {
    let l = h.leaves[n];
    let k = l.b;
    b.mat = MAT_WOOD | MAT_INDOOR;
    cuboid(b, fr, &k, pal.door);
    if rich {
        // a knob on each side, near the free end
        b.mat = MAT_PLAIN | MAT_INDOOR;
        let z = k.z0 + 32.0;
        if l.along_i {
            let u = k.a1 - 6.0;
            fr.cuboid(b, u - 1.5, u + 1.5, k.f0 - 2.3, k.f1 + 2.3, z, z + 3.0, pal.hex(0xb59a5c)); // (2.5 is where another door's leaf may stand)
        } else {
            let u = k.f1 - 6.0;
            fr.cuboid(b, k.a0 - 2.3, k.a1 + 2.3, u - 1.5, u + 1.5, z, z + 3.0, pal.hex(0xb59a5c));
        }
    }
}

// The steps outside the outer doors and, in the richer look, the little roof over the front one.
pub(crate) fn steps(b: &mut Batch, fr: &Frame, h: &HouseWalk, pal: &Pal) {
    let sill = h.floor_z(0);
    let base = h.spec.base;
    let roof = pal.roofs[h.spec.ri];
    let roof_mat = if (h.spec.ri + h.spec.wi) % 3 == 0 { MAT_TILE } else { MAT_SHINGLE };
    for n in 0..h.steps.len() {
        let s = h.steps[n];
        let foot = (base - 12.0).min(s.g - 4.0);
        b.mat = MAT_CONCRETE;
        cuboid(b, fr, &s.slab(0.0, PLATFORM, 17.0, foot, sill), pal.kerb);
        for m in 1..s.n + 1 {
            let top = sill - (sill - s.g) * (m as f64) / ((s.n + 1) as f64);
            let u0 = PLATFORM + TREAD_RUN * ((m - 1) as f64);
            cuboid(b, fr, &s.slab(u0, u0 + TREAD_RUN, 17.0, foot, top), pal.kerb);
        }
    }
    if !h.rich || crate::sites::of_sites(h.spec.civic) || premises::is(h.spec.civic) || flats::is(h.spec.civic) || barn::is(h.spec.civic) || crate::lodge::is(h.spec.civic) || crate::wharf::is(h.spec.civic) {
        return;
    }
    for n in 0..h.cuts.len() {
        let c = h.cuts[n];
        if !c.front || c.side < 0 {
            continue;
        }
        for q in 0..h.steps.len() {
            let s = h.steps[q];
            if s.side != c.side || s.mid != (c.lo + c.hi) * 0.5 {
                continue;
            }
            b.mat = roof_mat;
            cuboid(b, fr, &s.slab(0.0, 40.0, 25.0, sill + 82.0, sill + 88.0), roof);
            b.mat = MAT_PLAIN;
            // a post at each corner of it
            let whole = s.slab(33.0, 38.0, 23.0, base - 12.0, sill + 82.0);
            if s.side < 2 {
                fr.cuboid(b, whole.a0, whole.a0 + 5.0, whole.f0, whole.f1, whole.z0, whole.z1, pal.marker);
                fr.cuboid(b, whole.a1 - 5.0, whole.a1, whole.f0, whole.f1, whole.z0, whole.z1, pal.marker);
            } else {
                fr.cuboid(b, whole.a0, whole.a1, whole.f0, whole.f0 + 5.0, whole.z0, whole.z1, pal.marker);
                fr.cuboid(b, whole.a0, whole.a1, whole.f1 - 5.0, whole.f1, whole.z0, whole.z1, pal.marker);
            }
        }
    }
}

// The jagged edge of what is broken out of the walls: stumps of boards and lumps of plaster, each a little shorter or longer. They
// stand in from the wall's faces, and nothing collides with them.
fn ragged(b: &mut Batch, fr: &Frame, h: &HouseWalk, paint: &Paint) {
    b.mat = MAT_PLASTER;
    for i in 0..h.walls.len() {
        let w = h.walls[i];
        let (q0, q1) = if w.along_i { (w.b.f0 + 1.5, w.b.f1 - 1.5) } else { (w.b.a0 + 1.5, w.b.a1 - 1.5) };
        let list = h.hollows(i);
        for n in 0..list.len() {
            let (lo, hi) = (list[n].0, list[n].1);
            for m in 0..list[n].2.len() {
                let (z0, z1) = list[n].2[m];
                let mut k = 0;
                let mut z = z0 + 1.0;
                while z + 9.0 < z1 {
                    for side in 0..2 {
                        let u = if side == 0 { lo } else { hi };
                        let beyond = if side == 0 { lo - 1.0 } else { hi + 1.0 };
                        let len = 1.5 + 6.0 * uneven(u + q0, z);
                        if !h.open_at(i, beyond, z + 4.0, true) && len < (hi - lo) * 0.4 {
                            let (u0, u1) = if side == 0 { (u - 0.5, u + len) } else { (u - len, u + 0.5) };
                            let high = 5.0 + 3.0 * uneven(z, u);
                            if w.along_i {
                                fr.cuboid(b, u0, u1, q0, q1, z, z + high, paint.core);
                            } else {
                                fr.cuboid(b, q0, q1, u0, u1, z, z + high, paint.core);
                            }
                        }
                    }
                    k += 1;
                    z = z0 + 1.0 + 10.0 * (k as f64);
                }
            }
        }
    }
}

// A number from 0 to 1 that goes with a place.
fn uneven(a: f64, b: f64) -> f64 {
    let v = (a * 12.9898 + b * 78.233).abs() * 0.37;
    v - v.floor()
}

// Everything of an open house but its roof. `fr` is the house's frame relative to the chunk. A top storey that stands out over the others
// is left to sites.rs.
pub(crate) fn draw(b: &mut Batch, pal: &Pal, fr: &Frame, h: &HouseWalk, plan: &HousePlan, wall_mat: u8) {
    let paint = Paint { wall: crate::civic::wall_colour(pal, &h.spec), wall_mat: wall_mat, plinth: pal.plinth, trim: pal.marker, ceiling: pal.hex(0xf4f0e6), wood: pal.hex(0x957a60), tile: pal.hex(0xbba98c), core: pal.hex(if wall_mat == MAT_SIDING { 0x9b8058 } else if wall_mat == MAT_BRICK { 0x8a5140 } else { 0xa8a092 }) };
    // every edge of every wall, hole, room and stair cuts the grid, the same one for every storey, so that the storeys' faces meet
    let mut g = Grid { xs: Vec::new(), ys: Vec::new(), nx: 0, ny: 0 };
    add_line(&mut g.xs, h.a0, h.a0, h.a1);
    add_line(&mut g.xs, h.a1, h.a0, h.a1);
    add_line(&mut g.ys, h.f0, h.f0, h.f1);
    add_line(&mut g.ys, h.f1, h.f0, h.f1);
    for n in 0..h.walls.len() {
        let w = h.walls[n].b;
        add_line(&mut g.xs, w.a0, h.a0, h.a1);
        add_line(&mut g.xs, w.a1, h.a0, h.a1);
        add_line(&mut g.ys, w.f0, h.f0, h.f1);
        add_line(&mut g.ys, w.f1, h.f0, h.f1);
    }
    for n in 0..h.cuts.len() {
        let c = h.cuts[n];
        let lines = if c.along_i { &mut g.xs } else { &mut g.ys };
        let (lo, hi) = if c.along_i { (h.a0, h.a1) } else { (h.f0, h.f1) };
        add_line(lines, c.lo, lo, hi);
        add_line(lines, c.hi, lo, hi);
    }
    for n in 0..h.holes.len() {
        let c = h.holes[n];
        let lines = if c.along_i { &mut g.xs } else { &mut g.ys };
        let (lo, hi) = if c.along_i { (h.a0, h.a1) } else { (h.f0, h.f1) };
        add_line(lines, c.lo, lo, hi);
        add_line(lines, c.hi, lo, hi);
    }
    let storeys = if h.over > 0.0 { h.storeys - 1 } else { h.storeys };
    for k in 0..storeys {
        let rooms = &plan.floors[k].rooms;
        for r in 0..rooms.len() {
            for q in 0..rooms[r].rects.len() {
                let x = rooms[r].rects[q]; // the walls stand half a cell beyond
                add_line(&mut g.xs, h.a0 + (x[0] + 0.5) * h.spec.w / (plan.cw as f64), h.a0, h.a1);
                add_line(&mut g.xs, h.a0 + (x[2] + 0.5) * h.spec.w / (plan.cw as f64), h.a0, h.a1);
                add_line(&mut g.ys, h.f0 + (x[1] + 0.5) * h.spec.d / (plan.ch as f64), h.f0, h.f1);
                add_line(&mut g.ys, h.f0 + (x[3] + 0.5) * h.spec.d / (plan.ch as f64), h.f0, h.f1);
            }
        }
    }
    for n in 0..h.stairs.len() {
        let s = h.stairs[n].b;
        add_line(&mut g.xs, s.a0, h.a0, h.a1);
        add_line(&mut g.xs, s.a1, h.a0, h.a1);
        add_line(&mut g.ys, s.f0, h.f0, h.f1);
        add_line(&mut g.ys, s.f1, h.f0, h.f1);
    }
    g.nx = g.xs.len() - 1;
    g.ny = g.ys.len() - 1;
    let mut below: Vec<Cell> = Vec::new();
    for k in 0..storeys {
        let cells = cells_of(&g, h, plan, k);
        storey(b, fr, h, pal, &paint, &g, &cells, &below, k);
        below = cells;
    }
    for n in 0..h.stairs.len() {
        stair(b, fr, h, pal, n);
    }
    for n in 0..h.rails.len() {
        rail(b, fr, h, pal, n);
    }
    for n in 0..h.cuts.len() {
        let c = h.cuts[n];
        if c.floor >= storeys || h.window_gone(&c) {
            continue;
        }
        frame(b, fr, pal, &c, h.rich, frame_width(h, &c));
    }
    if h.holes.len() > 0 {
        ragged(b, fr, h, &paint);
    }
    for n in 0..h.leaves.len() {
        leaf(b, fr, h, pal, n, h.rich);
    }
    steps(b, fr, h, pal);
}
