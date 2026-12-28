// ragged - what is left standing into the holes broken out of a house's walls (breakwall.rs), so that a hole looks torn and not sawn:
// broken boards, stepped bricks, lumps, bars and laths by what the wall is made of, cracks round it and a heap at its foot. Things to
// look at only: nothing here stops a walker, sight or a shot, and a house with nothing broken gets not one triangle.
//
// The holes of one wall are taken together, as a grid of cells (broken, left whole, or an opening that is still there): teeth grow only
// where broken meets whole, so none stands in the middle of a hole or across a doorway or a window that is left. Where a tooth is and how
// long it is goes by its place in the wall and the lot, never by how many there are, so that nothing jumps when more breaks away.

use fang::batch::{Batch, GRAIN_NONE, MAT_PLAIN};
use crate::mats::{MAT_BRICK, MAT_INDOOR, MAT_PLASTER, MAT_SIDING, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use survival::breaking;
use worldgen::hash::hash2;
use worldgen::houseplan::HousePlan;

use crate::barn;
use crate::gfx::Pal;
use crate::housewalk::{Cut, HouseWalk};
use crate::interior::room_colour;
use crate::roompaint;
use crate::shapes::{quad_pts, tri_pts};
use crate::town::{self, Frame};

pub const HOUSE_MOST: usize = 6000; // triangles for one house, however much of it is broken
pub const WALL_MOST: usize = 900; // and for the holes of one wall, if they are no more than a car's
const LARGE_MOST: usize = 1600; // for a wall with more out of it
const PER_UNIT: f64 = 2.0; // triangles for a unit of an edge, drawn with everything
const CAR_PIECES: usize = 6; // a car takes out no more than these: two rows of three columns

const WHOLE: u8 = 0; // a cell of wall
const BROKEN: u8 = 1; // a broken piece of wall
const PANE: u8 = 2; // a broken window with nothing broken round it
const OPENING: u8 = 3; // a doorway or a window that is left

const BOARD: f64 = 6.0; // a board of the siding is this high, and a course of bricks as below: as look.frag draws them, from height 0
const COURSE: f64 = 3.0;
const HALF_BRICK: f64 = 4.25;
const PANE_REACH: f64 = 3.0; // what is left of a smashed window's frame
const FRAME: f64 = 8.0; // nothing that lies on a wall comes this near an opening: its frame and sill are there

// The colour of a wall where it is broken.
pub(crate) fn core_colour(pal: &Pal, wall_mat: u8) -> Color {
    if pal.rich && wall_mat == MAT_BRICK {
        return pal.hex(0x6f5449); // (as brown as those bricks have gone)
    }
    pal.hex(if wall_mat == MAT_SIDING { 0x9b8058 } else if wall_mat == MAT_BRICK { 0x8a5140 } else { 0xa8a092 })
}

// One wall with what is out of it, cut into cells by every edge.
struct Wall {
    u0: f64, // where the wall begins and ends
    u1: f64,
    q0: f64, // its two faces
    q1: f64,
    along_i: bool,
    floor: usize,
    out: f64, // towards outdoors along v (-1, 1), 0 for a partition
    stuff: u8,
    floor_z: f64,
    top: f64,
    us: Vec<f64>,
    zs: Vec<f64>,
    cells: Vec<u8>, // by rows of z
    pieces: usize,  // broken out of it
}

impl Wall {
    // What is at a place of the wall. (Beyond its ends and its heights there is wall.)
    fn kind(&self, u: f64, z: f64) -> u8 {
        let nu = self.us.len();
        let nz = self.zs.len();
        if u < self.us[0] || u > self.us[nu - 1] || z < self.zs[0] || z > self.zs[nz - 1] {
            return WHOLE;
        }
        let mut i = 0;
        while i + 2 < nu && u > self.us[i + 1] {
            i += 1;
        }
        let mut k = 0;
        while k + 2 < nz && z > self.zs[k + 1] {
            k += 1;
        }
        self.cells[k * (nu - 1) + i]
    }

    // How far the hole goes from an edge at (u, z) the way (du, dz), one of them 0 and the other 1 or -1, up to `most`.
    fn reach(&self, u: f64, z: f64, du: f64, dz: f64, most: f64) -> f64 {
        let (lines, start, way) = if du != 0.0 { (&self.us, u, du) } else { (&self.zs, z, dz) };
        let mut at = start;
        while (at - start) * way < most {
            let next = next_line(lines, at, way);
            if next == at {
                break;
            }
            let mid = (at + next) * 0.5;
            let k = if du != 0.0 { self.kind(mid, z) } else { self.kind(u, mid) };
            if k != BROKEN && k != PANE {
                break;
            }
            at = next;
        }
        ((at - start) * way).min(most)
    }

    // Is this place wall, and clear of any opening?
    fn bare(&self, u: f64, z: f64) -> bool {
        if u < self.u0 + 0.5 || u > self.u1 - 0.5 || z < self.floor_z + 0.5 || z > self.top - 0.5 {
            return false;
        }
        if self.kind(u, z) != WHOLE {
            return false;
        }
        for (du, dz) in [(FRAME, 0.0), (-FRAME, 0.0), (0.0, FRAME), (0.0, -FRAME)] {
            if self.kind(u + du, z + dz) == OPENING {
                return false;
            }
        }
        true
    }

    // Does the hole under (u, z) go down to the floor?
    fn to_floor(&self, u: f64, z: f64) -> bool {
        let mut at = z;
        while at > self.floor_z + 2.0 {
            let k = self.kind(u, at);
            if k != BROKEN && k != OPENING {
                return false;
            }
            at -= 6.0;
        }
        self.kind(u, self.floor_z + 1.0) == BROKEN
    }
}

// The first of the lines beyond `at` the way `way`; `at` if there is none.
fn next_line(lines: &Vec<f64>, at: f64, way: f64) -> f64 {
    let n = lines.len();
    if way > 0.0 {
        for i in 0..n {
            if lines[i] > at + 0.05 {
                return lines[i];
            }
        }
    } else {
        for i in 0..n {
            if lines[n - 1 - i] < at - 0.05 {
                return lines[n - 1 - i];
            }
        }
    }
    at
}

// An edge of a hole: along z at u = `at`, or along u at z = `at`; from `from` to `to`; `dir`: the way into the hole.
#[derive(Clone, Copy)]
struct Edge {
    upright: bool,
    at: f64,
    from: f64,
    to: f64,
    dir: f64,
    pane: bool,
}

struct Draw<'a> {
    b: &'a mut Batch,
    fr: &'a Frame,
    h: &'a HouseWalk,
    pal: &'a Pal,
    plan: &'a HousePlan,
    outer: Color,
    wall_mat: u8,
    core: Color,
    lot: (i32, i32),
}

impl<'a> Draw<'a> {
    // A number from 0 to 1 that goes with a place of this wall.
    fn chance(&self, w: &Wall, x: f64, y: f64, salt: i32) -> f64 {
        let line = (w.q0 * 4.0).round() as i32 + w.floor as i32 * 7919 + if w.along_i { 104729 } else { 0 };
        hash2(((x * 4.0).round() as i32).wrapping_add(self.lot.0.wrapping_mul(31)), ((y * 4.0).round() as i32).wrapping_add(self.lot.1.wrapping_mul(17)).wrapping_add(line), 6011 + salt)
    }

    // The same, slowly changing along s.
    fn slow(&self, w: &Wall, s: f64, at: f64, long: f64, salt: i32) -> f64 {
        let k = (s / long).floor();
        let t = s / long - k;
        let a = self.chance(w, k, at, salt);
        a + (self.chance(w, k + 1.0, at, salt) - a) * t
    }

    fn point(&self, w: &Wall, u: f64, v: f64, z: f64) -> Vec3 {
        if w.along_i { self.fr.at(u, v, z) } else { self.fr.at(v, u, z) }
    }

    // What the face of a wall at v shows near u, z: outdoors the wall, indoors the room's paint, between them the core; its colour, its material and the
    // byte that goes with that (as interior.rs draws the wall beside it).
    fn skin(&self, w: &Wall, u: f64, v: f64) -> (Color, u8, u8) {
        let side = if v <= w.q0 + 0.05 { -1.0 } else if v >= w.q1 - 0.05 { 1.0 } else { return (self.core, MAT_PLASTER, GRAIN_NONE) };
        if side == w.out {
            return if w.stuff == breaking::RENDER { (self.pal.hex(0x8b7263), MAT_BRICK, GRAIN_NONE) } else { (self.outer, self.wall_mat, town::weathered(self.pal, &self.h.spec, self.h.top())) };
        }
        if barn::is(self.h.spec.civic) {
            return (barn::room_colour(self.pal, &self.h.spec), MAT_SIDING | MAT_INDOOR, GRAIN_NONE);
        }
        let at = if side < 0.0 { w.q0 - 4.0 } else { w.q1 + 4.0 };
        let (a, f) = if w.along_i { (u, at) } else { (at, u) };
        let h = self.h;
        let ci = (a - h.a0) / (h.a1 - h.a0) * (self.plan.cw as f64);
        let cj = (f - h.f0) / (h.f1 - h.f0) * (self.plan.ch as f64);
        let k = w.floor.min(self.plan.floors.len().max(1) - 1);
        let r = self.plan.floors[k].room_at(ci, cj, self.plan.cw, self.plan.ch);
        let room = if r >= 0 { self.plan.floors[k].rooms[r as usize].kind } else { worldgen::houseplan::ROOM_HALL };
        if self.pal.rich && !h.buried && room != crate::bunker::HUT {
            let q = roompaint::wall(self.pal, &h.spec, w.floor, r, room);
            return (q.col, q.mat, roompaint::height_byte(w.floor_z));
        }
        (room_colour(self.pal, room), if room == crate::bunker::HUT { MAT_SIDING } else { MAT_PLASTER } | MAT_INDOOR, GRAIN_NONE)
    }

    // A piece of the wall: the shape `p` (u, z), star-shaped about its first corner, from v0 to v1 of the thickness. `against` has a bit
    // for each side (from corner k to the next) that lies on the wall and is not seen.
    fn slab(&mut self, w: &Wall, p: &[(f64, f64)], v0: f64, v1: f64, against: u32) {
        let n = p.len();
        let mut mu = 0.0;
        let mut mz = 0.0;
        for k in 0..n {
            mu += p[k].0;
            mz += p[k].1;
        }
        let (mu, mz) = (mu / n as f64, mz / n as f64);
        let (iu, iz) = (p[0].0 + (mu - p[0].0) * 0.3, p[0].1 + (mz - p[0].1) * 0.3);
        let inside = self.point(w, iu, (v0 + v1) * 0.5, iz);
        for v in [v0, v1] {
            let (col, mat, grain) = self.skin(w, mu, v);
            self.b.mat = mat;
            self.b.grain = grain;
            for k in 2..n {
                let (a, b, c) = (self.point(w, p[0].0, v, p[0].1), self.point(w, p[k - 1].0, v, p[k - 1].1), self.point(w, p[k].0, v, p[k].1));
                tri_pts(self.b, a, b, c, inside, col);
            }
        }
        self.b.grain = GRAIN_NONE;
        // (a partition breaks pale, whatever the house is built of)
        let core = if w.stuff == breaking::PARTITION { core_colour(self.pal, MAT_PLASTER) } else { self.core };
        self.b.mat = MAT_PLASTER;
        for k in 0..n {
            if against & (1 << k) != 0 {
                continue;
            }
            let (a, c) = (p[k], p[(k + 1) % n]);
            if (a.0 - c.0).abs() + (a.1 - c.1).abs() < 0.05 {
                continue;
            }
            let (q0, q1, q2, q3) = (self.point(w, a.0, v0, a.1), self.point(w, c.0, v0, c.1), self.point(w, c.0, v1, c.1), self.point(w, a.0, v1, a.1));
            quad_pts(self.b, q0, q1, q2, q3, inside, core);
        }
    }

    // The faces of the wall that a piece stands between: a little proud where the render has come off.
    fn faces(&self, w: &Wall) -> (f64, f64) {
        if w.stuff != breaking::RENDER {
            (w.q0, w.q1)
        } else if w.out < 0.0 {
            (w.q0 - 0.3, w.q1)
        } else if w.out > 0.0 {
            (w.q0, w.q1 + 0.3)
        } else {
            (w.q0, w.q1)
        }
    }

    // How far a tooth of this edge may stand into the hole at s along it.
    fn most(&self, w: &Wall, e: &Edge, s: f64) -> f64 {
        if e.pane {
            return PANE_REACH;
        }
        let (u, z, du, dz) = if e.upright { (e.at, s, e.dir, 0.0) } else { (s, e.at, 0.0, e.dir) };
        let across = w.reach(u, z, du, dz, 120.0);
        let mut most;
        if e.upright {
            most = if across <= 48.0 { across * 0.2 } else { 16.0 };
            // (one walks through: no more than this where a head passes)
            if z > w.floor_z + 36.0 && z < w.floor_z + 68.0 && w.to_floor(u + du * 2.0, z) {
                most = most.min(10.0);
            }
        } else {
            most = (across * 0.25).min(if e.dir < 0.0 { 16.0 } else { 14.0 });
            if e.dir < 0.0 && z < w.floor_z + 80.0 && w.to_floor(u, z - 2.0) {
                most = most.min(10.0);
            }
        }
        most
    }

    // The unevenness of an edge at s: two scales of it, 0 to 1.
    fn rough(&self, w: &Wall, e: &Edge, s: f64) -> f64 {
        let salt = if e.upright { 1 } else { 2 } + if e.dir > 0.0 { 0 } else { 2 };
        0.1 + 0.55 * self.slow(w, s, e.at, 23.0, salt) + 0.35 * self.chance(w, s, e.at, salt + 4)
    }

    // A point of an edge's tooth: `d` into the hole at s.
    fn on(e: &Edge, s: f64, d: f64) -> (f64, f64) {
        if e.upright { (e.at + e.dir * d, s) } else { (s, e.at + e.dir * d) }
    }

    // An uneven edge: teeth on a lattice of `step` fixed in the wall, v0 to v1 of the thickness. `spiky`: every other one long.
    fn strip(&mut self, w: &Wall, e: &Edge, step: f64, spiky: bool, v0: f64, v1: f64) {
        let lines = if e.upright { &w.zs } else { &w.us };
        let mut s = e.from;
        let mut n = (e.from / step).floor() + 1.0;
        while s < e.to - 0.05 {
            let mut t = (n * step + (self.chance(w, n * step, e.at, 21) - 0.5) * step * 0.6).min(e.to);
            if t - s < step * 0.3 {
                t = (s + step).min(e.to);
            }
            if e.to - t < step * 0.3 {
                t = e.to;
            }
            // (the hole beyond does not change within one tooth)
            let edge = next_line(lines, s, 1.0);
            if edge > s && edge < t {
                t = edge;
            }
            let room = self.most(w, e, (s + t) * 0.5);
            let d = self.depth(w, e, s, step, spiky).min(room);
            let c = self.depth(w, e, t, step, spiky).min(room);
            let p = [Self::on(e, s, 0.0), Self::on(e, t, 0.0), Self::on(e, t, c), Self::on(e, s, d)];
            let ends = if s > e.from + 0.05 { 1 << 3 } else { 0 } | if t < e.to - 0.05 { 1 << 1 } else { 0 };
            self.slab(w, &p, v0, v1, 1 | ends);
            s = t;
            if s >= n * step - step * 0.35 {
                n += 1.0;
            }
        }
    }

    fn depth(&self, w: &Wall, e: &Edge, s: f64, step: f64, spiky: bool) -> f64 {
        let most = self.most(w, e, s.max(e.from + 0.5).min(e.to - 0.5));
        let mut d = self.rough(w, e, s);
        if spiky {
            d *= if self.chance(w, (s / step).round(), e.at, 22) < 0.55 { 0.3 } else { 1.3 };
        }
        (most * d).min(most)
    }

    // The boards of an upright edge of a wooden wall, each broken off at a length of its own, its end slanted or pointed.
    fn boards(&mut self, w: &Wall, e: &Edge, high: f64, v0: f64, v1: f64) {
        let mut k = (e.from / high).floor();
        while k * high < e.to - 0.3 {
            let (z0, z1) = ((k * high).max(e.from), ((k + 1.0) * high).min(e.to));
            let room = self.most(w, e, z0 + 0.1).min(self.most(w, e, z1 - 0.1));
            k += 1.0;
            if z1 - z0 < 0.6 {
                continue;
            }
            let most = room;
            let at = k * high;
            let len = most * (0.15 + 0.85 * self.chance(w, at, e.at, 31) * (0.45 + 0.55 * self.slow(w, at, e.at, 29.0, 32) * 1.6).min(1.0));
            let slant = (self.chance(w, at, e.at, 33) - 0.5) * most * 0.7;
            let (a, b) = ((len - slant).max(0.4).min(most), (len + slant).max(0.4).min(most));
            // (the gap the boards had between them shows where they differ)
            let ends = 1;
            if self.chance(w, at, e.at, 34) < 0.35 && z1 - z0 > 4.0 {
                let tip = (len + most * 0.35).min(most);
                let p = [Self::on(e, z0, 0.0), Self::on(e, z0, a * 0.7), Self::on(e, z0 + (z1 - z0) * 0.35, tip), Self::on(e, z1, b * 0.55), Self::on(e, z1, 0.0)];
                self.slab(w, &p, v0, v1, 1 << 4);
            } else {
                let p = [Self::on(e, z0, 0.0), Self::on(e, z0, a), Self::on(e, z1, b), Self::on(e, z1, 0.0)];
                self.slab(w, &p, v0, v1, ends << 3);
            }
        }
    }

    // An edge of a brick wall: it steps by courses and half bricks, and a brick sticks out here and there.
    fn bricks(&mut self, w: &Wall, e: &Edge, long: f64, v0: f64, v1: f64) {
        // (upright: courses one over the other; level: bricks side by side, their height in courses)
        let step = if e.upright { COURSE * long } else { HALF_BRICK * 2.0 * long };
        let unit = if e.upright { HALF_BRICK } else { COURSE };
        let mut k = (e.from / step).floor();
        let mut run = e.from; // where the steps of one depth began
        let mut deep = 0.0;
        loop {
            let (s0, s1) = ((k * step).max(e.from), ((k + 1.0) * step).min(e.to));
            let done = s0 >= e.to - 0.3;
            let mut d = 0.0;
            if !done {
                let most = self.most(w, e, s0 + 0.1).min(self.most(w, e, s1 - 0.1));
                d = (most * self.rough(w, e, k * step) / unit).round() * unit;
                if self.chance(w, k * step, e.at, 41) < 0.14 {
                    d += unit;
                }
                while d > most {
                    d -= unit;
                }
                d = d.max(0.0);
            }
            if done || (d - deep).abs() > 0.1 {
                if deep > 0.1 && s0.min(e.to) - run > 0.3 {
                    let end = s0.min(e.to);
                    let p = [Self::on(e, run, 0.0), Self::on(e, run, deep), Self::on(e, end, deep), Self::on(e, end, 0.0)];
                    self.slab(w, &p, v0, v1, 1 << 3);
                }
                run = s0;
                deep = d;
            }
            if done {
                return;
            }
            k += 1.0;
        }
    }

    // The larger lump left in a corner of a hole, at (u, z), reaching the ways (du, dz) into it.
    fn corner(&mut self, w: &Wall, u: f64, z: f64, du: f64, dz: f64) {
        let high = w.reach(u + du * 2.0, z, 0.0, dz, 120.0);
        let lz = (12.0 + 10.0 * self.chance(w, u, z, 52)).min(high * 0.35);
        let mut wide: f64 = 120.0;
        for t in [0.5, lz * 0.5, lz - 0.5] {
            wide = wide.min(w.reach(u, z + dz * t, du, 0.0, 120.0));
        }
        let mut lu = (12.0 + 10.0 * self.chance(w, u, z, 51)).min(wide * 0.3);
        let head = z - w.floor_z > 36.0 && z - w.floor_z < 84.0 && w.to_floor(u + du * 2.0, z + dz * 2.0);
        if head && wide <= 48.0 {
            lu = lu.min(10.0);
        }
        if lu < 3.0 || lz < 3.0 {
            return;
        }
        let (v0, v1) = self.faces(w);
        if w.stuff == breaking::BRICK {
            let rows = (lz / COURSE).floor().max(1.0);
            let base = if dz > 0.0 { (z / COURSE).ceil() * COURSE } else { (z / COURSE).floor() * COURSE };
            let mut k = 0.0;
            while k < rows {
                let d = (lu * (1.0 - k / rows) / HALF_BRICK).round() * HALF_BRICK;
                let (a, b) = (base + dz * COURSE * k, base + dz * COURSE * (k + 1.0));
                if d > 0.1 {
                    let p = [(u, a.min(b)), (u + du * d, a.min(b)), (u + du * d, a.max(b)), (u, a.max(b))];
                    self.slab(w, &p, v0, v1, 1 << 3);
                }
                k += 1.0;
            }
            return;
        }
        let j = |n: i32| 0.75 + 0.5 * self.chance(w, u + du, z + dz, n);
        let (a, b) = (j(53), j(54));
        let p = [(u, z), (u + du * lu, z), (u + du * lu * 0.55 * a, z + dz * lz * 0.22), (u + du * lu * 0.36 * b, z + dz * lz * 0.58), (u + du * lu * 0.08, z + dz * lz * 0.7 * a), (u, z + dz * lz)];
        self.slab(w, &p, v0, v1, 1 | 1 << 5);
    }

    // Any box: the corners of its foot and of its top, in order round it; no foot is drawn.
    fn hexa(&mut self, p: [Vec3; 8], col: Color) {
        let mut inside = Vec3::ZERO;
        for k in 0..8 {
            inside = inside + p[k] * 0.125;
        }
        quad_pts(self.b, p[4], p[5], p[6], p[7], inside, col);
        for i in 0..4 {
            let j = (i + 1) % 4;
            quad_pts(self.b, p[i], p[j], p[j + 4], p[i + 4], inside, col);
        }
    }

    // A thin stick from a to b (u, v, z), `t` thick: a lath, a bent bar.
    fn stick(&mut self, w: &Wall, a: (f64, f64, f64), b: (f64, f64, f64), t: f64, col: Color) {
        // across it: in the plane of the wall, and through it
        let (lu, lz) = (b.0 - a.0, b.2 - a.2);
        let l = (lu * lu + lz * lz).sqrt().max(0.01);
        let (nu, nz) = (-lz / l * t * 0.5, lu / l * t * 0.5);
        let h = t * 0.5;
        let p = [
            self.point(w, a.0 - nu, a.1 - h, a.2 - nz),
            self.point(w, a.0 + nu, a.1 - h, a.2 + nz),
            self.point(w, a.0 + nu, a.1 + h, a.2 + nz),
            self.point(w, a.0 - nu, a.1 + h, a.2 - nz),
            self.point(w, b.0 - nu, b.1 - h, b.2 - nz),
            self.point(w, b.0 + nu, b.1 - h, b.2 + nz),
            self.point(w, b.0 + nu, b.1 + h, b.2 + nz),
            self.point(w, b.0 - nu, b.1 + h, b.2 - nz),
        ];
        // (the end at b is seen, the one at a is in the wall)
        self.hexa(p, col);
    }

    // The snapped studs in a wooden wall's thickness, near the corners of its hole.
    fn studs(&mut self, w: &Wall, e: &Edge) {
        if e.upright || e.pane || e.to - e.from < 20.0 {
            return;
        }
        let mid = (w.q0 + w.q1) * 0.5;
        let half = (w.q1 - w.q0) * 0.5 - 2.0;
        let col = self.pal.hex(0xa68a5e);
        for end in 0..2 {
            let u = if end == 0 { e.from + 6.0 } else { e.to - 6.0 };
            // (only where the hole goes on past the end of the edge: by a side that is left)
            let beside = if end == 0 { e.from - 2.0 } else { e.to + 2.0 };
            if w.kind(beside, e.at + e.dir * 2.0) != WHOLE || self.chance(w, u, e.at, 61) < 0.2 {
                continue;
            }
            let low = e.dir > 0.0 && e.at <= w.floor_z + 1.0;
            let mut long = 8.0 + 11.0 * self.chance(w, u, e.at, 62);
            long = long.min(if low { 10.0 } else { 19.0 }).min(w.reach(u, e.at, 0.0, e.dir, 40.0) * 0.4);
            let skew = (self.chance(w, u, e.at, 63) - 0.5) * 6.0;
            let z = e.at;
            let tip = z + e.dir * long;
            let p = [
                self.point(w, u - 2.5, mid - half, z),
                self.point(w, u + 2.5, mid - half, z),
                self.point(w, u + 2.5, mid + half, z),
                self.point(w, u - 2.5, mid + half, z),
                self.point(w, u - 2.5 + skew * 0.3, mid - half, tip - e.dir * 3.5),
                self.point(w, u + 1.5 + skew * 0.3, mid - half, tip + e.dir * 1.0),
                self.point(w, u + 1.5 + skew * 0.3, mid + half, tip),
                self.point(w, u - 2.5 + skew * 0.3, mid + half, tip - e.dir * 5.0),
            ];
            self.b.mat = MAT_WOOD;
            self.hexa(p, col);
        }
    }

    // A board that hangs by one nail from the wall beside a top corner of a hole.
    fn hanging(&mut self, w: &Wall, u: f64, z: f64, du: f64) {
        if w.out == 0.0 || self.chance(w, u, z, 71) < 0.45 {
            return;
        }
        let turn = (0.27 + 0.75 * self.chance(w, u, z, 72)) as f32;
        let long = 20.0 + 10.0 * self.chance(w, u, z, 73);
        let (c, s) = (cos(turn) as f64, sin(turn) as f64);
        let (pu, pz) = (u - du * 4.0, z + 2.0);
        let (eu, ez) = (du * c * long, -s * long);
        let (tu, tz) = (du * s * 2.8, c * 2.8);
        let p = [(pu - tu, pz - tz), (pu + eu - tu, pz + ez - tz), (pu + eu + tu * 0.6, pz + ez + tz * 0.6), (pu + tu, pz + tz)];
        // (not across a doorway or a window that is there)
        for k in 0..4 {
            if w.kind(p[k].0, p[k].1) == OPENING || p[k].0 < w.u0 || p[k].0 > w.u1 || p[k].1 < w.floor_z {
                return;
            }
        }
        let face = if w.out > 0.0 { w.q1 } else { w.q0 };
        let (v0, v1) = (face + w.out * 0.6, face + w.out * 2.4);
        let q = [
            self.point(w, p[0].0, v0, p[0].1),
            self.point(w, p[1].0, v0, p[1].1),
            self.point(w, p[2].0, v0, p[2].1),
            self.point(w, p[3].0, v0, p[3].1),
            self.point(w, p[0].0, v1, p[0].1),
            self.point(w, p[1].0, v1, p[1].1),
            self.point(w, p[2].0, v1, p[2].1),
            self.point(w, p[3].0, v1, p[3].1),
        ];
        self.b.mat = MAT_WOOD;
        let col = self.outer.scaled(0.78);
        self.hexa(q, col);
        // (its back is seen too, through the hole)
        let front = self.point(w, pu, v1, pz);
        quad_pts(self.b, q[0], q[1], q[2], q[3], front, col);
        let dark = self.pal.hex(0x3c3732);
        self.b.mat = MAT_PLAIN;
        let (nu, nz) = (pu + du * 1.5, pz);
        let head = [(nu - 0.7, nz - 0.7), (nu + 0.7, nz - 0.7), (nu + 0.7, nz + 0.7), (nu - 0.7, nz + 0.7)];
        let mut n = [Vec3::ZERO; 4];
        for k in 0..4 {
            n[k] = self.point(w, head[k].0, v1 + w.out * 0.2, head[k].1);
        }
        let inside = self.point(w, nu, v0, nz);
        quad_pts(self.b, n[0], n[1], n[2], n[3], inside, dark);
    }

    // The laths and the bars that stick out of an edge: in a partition wood, in concrete steel.
    fn sticks(&mut self, w: &Wall, e: &Edge, long: f64) {
        if e.pane {
            return;
        }
        let steel = w.stuff == breaking::CONCRETE;
        let step = if steel { 19.0 * long } else { 8.0 * long };
        let mid = (w.q0 + w.q1) * 0.5;
        if !steel && !e.upright {
            return;
        }
        let mut k = (e.from / step).ceil();
        while k * step < e.to {
            let s = k * step;
            k += 1.0;
            if self.chance(w, s, e.at, 81) < 0.3 {
                continue;
            }
            let most = self.most(w, e, s);
            let d = most * (0.55 + 0.45 * self.chance(w, s, e.at, 82));
            if d < 2.0 {
                continue;
            }
            let bend = (self.chance(w, s, e.at, 83) - 0.5) * 8.0;
            if steel {
                let col = self.pal.hex(0x4e3a30);
                self.b.mat = MAT_PLAIN;
                let v = mid + (self.chance(w, s, e.at, 84) - 0.5) * (w.q1 - w.q0) * 0.6;
                let (a, m, z) = (Self::on(e, s, 0.0), Self::on(e, s + bend * 0.2, d * 0.65), Self::on(e, s + bend, d));
                self.stick(w, (a.0, v, a.1), (m.0, v, m.1), 1.3, col);
                self.stick(w, (m.0, v, m.1), (z.0, v + bend * 0.3, z.1), 1.3, col);
            } else {
                let col = self.pal.hex(0x8f7653);
                self.b.mat = MAT_WOOD;
                let (a, z) = (Self::on(e, s, 0.0), Self::on(e, s + bend * 0.25, d));
                self.stick(w, (a.0, mid, a.1), (z.0, mid, z.1), 1.6, col);
            }
        }
    }

    // Where the render has come off round a hole in a rendered wall, outside.
    fn margin(&mut self, w: &Wall, e: &Edge, step: f64) {
        if e.pane || w.out == 0.0 {
            return;
        }
        let face = if w.out > 0.0 { w.q1 } else { w.q0 };
        let v = face + w.out * 0.3;
        let inside_v = face - w.out * 4.0;
        let col = self.pal.hex(0x8b7263);
        // how far out from the edge at s: no farther than there is bare wall
        let wide = |d: &Draw, s: f64| -> f64 {
            let most = 2.0 + 11.0 * d.slow(w, s, e.at, 17.0, 91) * d.chance(w, s, e.at, 92).max(0.35);
            let mut at = 0.0;
            while at < most {
                let (u, z) = Self::on(e, s, -(at + 1.0));
                if !w.bare(u, z) {
                    break;
                }
                at += 2.0;
            }
            at.min(most)
        };
        let mut s = e.from;
        let mut a = wide(self, s + 0.3);
        let mut n = (e.from / step).floor() + 1.0;
        while s < e.to - 0.05 {
            let mut t = (n * step).min(e.to);
            n += 1.0;
            if t - s < step * 0.3 {
                t = (s + step).min(e.to);
            }
            if e.to - t < step * 0.3 {
                t = e.to;
            }
            let b = wide(self, t - 0.3);
            if a > 0.1 || b > 0.1 {
                let (p0, p1, p2, p3) = (Self::on(e, s, -a), Self::on(e, t, -b), Self::on(e, t, 0.0), Self::on(e, s, 0.0));
                let q = [self.point(w, p0.0, v, p0.1), self.point(w, p1.0, v, p1.1), self.point(w, p2.0, v, p2.1), self.point(w, p3.0, v, p3.1)];
                let inside = self.point(w, p3.0, inside_v, p3.1);
                self.b.mat = MAT_BRICK;
                quad_pts(self.b, q[0], q[1], q[2], q[3], inside, col);
            }
            s = t;
            a = b;
        }
    }

    // Thin, dark, forked cracks out into the wall from a corner of a hole.
    fn cracks(&mut self, w: &Wall, u: f64, z: f64, du: f64, dz: f64) {
        if w.out == 0.0 || self.chance(w, u, z, 101) < 0.2 {
            return;
        }
        let face = if w.out > 0.0 { w.q1 } else { w.q0 };
        let v = face + w.out * 0.45;
        let col = self.outer.scaled(if w.stuff == breaking::BRICK { 0.3 } else { 0.42 });
        // away from the hole, somewhere between level and upright
        let lean = self.chance(w, u, z, 102);
        let (nu, nz) = (-du * (0.35 + 0.65 * lean), -dz * (1.0 - 0.65 * lean));
        let (mut pu, mut pz) = (u - du * 0.5, z - dz * 0.5);
        let total = 15.0 + 24.0 * self.chance(w, u, z, 103);
        let mut gone = 0.0;
        let mut k = 0;
        let mut thick = 0.7;
        while gone < total && k < 4 {
            let long = (total * (0.22 + 0.16 * self.chance(w, u + k as f64, z, 104))).min(total - gone);
            let jag = (self.chance(w, u, z + k as f64, 105) - 0.5) * 1.1;
            let (mu, mz) = (nu - nz * jag, nz + nu * jag);
            let l = (mu * mu + mz * mz).sqrt().max(0.01);
            let (mu, mz) = (mu / l, mz / l);
            if !self.crack(w, (pu, pz), (mu, mz), long, thick, v, face, col) {
                return;
            }
            if k == 1 && self.chance(w, u, z, 107) < 0.65 {
                let side = if self.chance(w, u, z, 106) < 0.5 { 0.9 } else { -0.9 };
                let (fu, fz) = (mu - mz * side, mz + mu * side);
                let l = (fu * fu + fz * fz).sqrt().max(0.01);
                self.crack(w, (pu, pz), (fu / l, fz / l), long * 0.9, thick * 0.6, v, face, col);
            }
            pu += mu * long;
            pz += mz * long;
            gone += long;
            thick *= 0.72;
            k += 1;
        }
    }

    // One stretch of a crack, if it lies on bare wall all along.
    fn crack(&mut self, w: &Wall, p: (f64, f64), n: (f64, f64), long: f64, thick: f64, v: f64, face: f64, col: Color) -> bool {
        for t in [0.35, 0.7, 1.0] {
            if !w.bare(p.0 + n.0 * long * t, p.1 + n.1 * long * t) {
                return false;
            }
        }
        let (su, sz) = (-n.1 * thick * 0.5, n.0 * thick * 0.5);
        let (eu, ez) = (p.0 + n.0 * long, p.1 + n.1 * long);
        let q = [self.point(w, p.0 - su, v, p.1 - sz), self.point(w, eu - su * 0.7, v, ez - sz * 0.7), self.point(w, eu + su * 0.7, v, ez + sz * 0.7), self.point(w, p.0 + su, v, p.1 + sz)];
        let inside = self.point(w, p.0, face - w.out * 4.0, p.1);
        self.b.mat = MAT_PLAIN;
        quad_pts(self.b, q[0], q[1], q[2], q[3], inside, col);
        true
    }

    // What has come down, at the foot of a hole that reaches the floor: low, on both sides of the wall.
    fn heap(&mut self, w: &Wall, from: f64, to: f64, every: f64) {
        for side in 0..2 {
            let way = if side == 0 { -1.0 } else { 1.0 };
            let outdoors = way == w.out;
            if outdoors && w.floor > 0 {
                continue; // (it would hang in the air)
            }
            let face = if side == 0 { w.q0 } else { w.q1 };
            let level = if outdoors { self.h.spec.base } else { w.floor_z };
            let foot = if outdoors { self.h.floor_y } else { w.floor_z };
            // (every one, or only each second or fourth of the same)
            let step = if w.stuff == breaking::SIDING { 10.0 } else { 8.5 };
            let mut k = (from / (step * every)).floor() * every;
            while k * step < to {
                let s = k * step;
                k += every;
                let r = |d: &Draw, n: i32| d.chance(w, s, way * 3.0 + face, 110 + n);
                let u = s + step * r(self, 0);
                if u < from + 2.0 || u > to - 2.0 {
                    continue;
                }
                let near = r(self, 1) * r(self, 1);
                let v = face + way * (1.5 + 14.0 * near);
                let z = level + (1.0 - near) * 3.5 * r(self, 2);
                let turn = (r(self, 3) * 3.14) as f32;
                let (c, sn) = (cos(turn) as f64, sin(turn) as f64);
                let tilt = (r(self, 4) - 0.5) * 3.0;
                let what = r(self, 5);
                // long, wide, high
                let (long, wide, high, col, mat) = if w.stuff == breaking::SIDING {
                    let col = if what < 0.45 { self.outer.scaled(0.9) } else { self.core };
                    (7.0 + 8.0 * r(self, 6), 1.8 + r(self, 7), 1.6, col, MAT_WOOD)
                } else if w.stuff == breaking::BRICK {
                    (if what < 0.3 { 2.1 } else { 4.2 }, 2.0, 3.0, self.core.scaled(0.8 + 0.3 * what as f32), MAT_BRICK)
                } else if w.stuff == breaking::PARTITION {
                    if what < 0.35 {
                        (8.0 + 6.0 * r(self, 6), 0.9, 1.2, self.pal.hex(0x8f7653), MAT_WOOD)
                    } else {
                        (2.5 + 4.0 * r(self, 6), 2.0 + 3.0 * r(self, 7), 1.0, self.pal.hex(0xc4bfb2), MAT_PLASTER)
                    }
                } else {
                    let col = if what < 0.25 && w.stuff == breaking::RENDER { self.pal.hex(0x8b7263) } else { self.core.scaled(0.8 + 0.25 * what as f32) };
                    (2.5 + 4.0 * r(self, 6), 2.0 + 2.5 * r(self, 7), 1.2 + 2.2 * r(self, 2), col, MAT_PLASTER)
                };
                let corner = |d: &Draw, a: f64, b: f64, z: f64| -> Vec3 {
                    let du = a * long * c - b * wide * sn;
                    let dv = a * long * sn + b * wide * c;
                    // (never back through the wall)
                    let at = v + dv;
                    let at = if (at - face) * way < 0.4 { face + way * 0.4 } else { at };
                    d.point(w, u + du, at, z)
                };
                let low = foot - 0.2;
                let up = |a: f64| (z + high + a * tilt).max(level + 0.6).min(level + 8.0);
                self.b.mat = if outdoors { mat } else { mat | MAT_INDOOR };
                if mat == MAT_PLASTER {
                    // irregular 4-face pyramid grounded at foot - 0.2 (fewer tris and less boxy than a hexahedron)
                    let base = [
                        corner(self, -1.0, -0.8, low),
                        corner(self, 1.0, -0.6, low),
                        corner(self, 0.2, 1.0, low),
                    ];
                    let apex = corner(self, (r(self, 6) - 0.5) * 0.4, (r(self, 7) - 0.5) * 0.4, up(0.5));
                    let inside = (base[0] + base[1] + base[2] + apex) * 0.25;
                    for i in 0..3 {
                        tri_pts(self.b, base[i], base[(i + 1) % 3], apex, inside, col);
                    }
                    tri_pts(self.b, base[0], base[2], base[1], inside, col);
                } else {
                    let lump = 1.0;
                    let p = [
                        corner(self, -1.0, -1.0, low),
                        corner(self, 1.0, -1.0, low),
                        corner(self, 1.0, 1.0, low),
                        corner(self, -1.0, 1.0, low),
                        corner(self, -lump, -lump, up(-1.0)),
                        corner(self, lump, -lump * 0.7, up(1.0)),
                        corner(self, lump * 0.5, lump, up(0.6)),
                        corner(self, -lump * 0.8, lump * 0.6, up(-0.4)),
                    ];
                    self.hexa(p, col);
                }
            }
        }
    }

    // Everything for one wall. `lod`: 0 all of it; 1 the same teeth with less lying and cracked; more: coarser teeth too, and fewer things.
    fn wall(&mut self, w: &Wall, edges: &Vec<Edge>, lod: usize, most: usize) {
        let long: f64 = if lod <= 1 { 1.0 } else if lod == 2 { 2.2 } else { 7.0 };
        let first = self.b.colors.len();
        let (v0, v1) = self.faces(w);
        // the teeth of the edges, then the corners, then the rest
        for e in edges.iter() {
            if self.b.colors.len() - first >= most {
                return;
            }
            if w.stuff == breaking::SIDING {
                if e.upright {
                    self.boards(w, e, BOARD * if lod < 2 { 1.0 } else { long.round() }, v0, v1);
                } else {
                    self.strip(w, e, 7.5 * long, true, v0, v1);
                }
            } else if w.stuff == breaking::BRICK {
                self.bricks(w, e, long, v0, v1);
            } else if w.stuff == breaking::PARTITION {
                // two skins of board
                self.strip(w, e, 8.0 * long, lod < 2, v0, v0 + 1.0);
                self.strip(w, e, 9.5 * long, lod < 2, v1 - 1.0, v1);
            } else {
                self.strip(w, e, 8.5 * long, false, v0, v1);
            }
        }
        if lod >= 3 {
            return;
        }
        // corners: where an upright edge and a level one meet round a piece of the hole
        for a in 0..edges.len() {
            let e = edges[a];
            if !e.upright || e.pane {
                continue;
            }
            for (z, dz) in [(e.from, 1.0), (e.to, -1.0)] {
                if self.b.colors.len() - first >= most {
                    return;
                }
                let met = edges.iter().any(|l| !l.upright && l.dir == dz && (l.at - z).abs() < 0.05 && (if e.dir > 0.0 { (l.from - e.at).abs() } else { (l.to - e.at).abs() }) < 0.05);
                if !met {
                    continue;
                }
                self.corner(w, e.at, z, e.dir, dz);
                if w.stuff == breaking::RENDER && w.out != 0.0 {
                    // (the margin goes round the corner)
                    let l = Edge { upright: false, at: z, from: if e.dir > 0.0 { e.at - 8.0 } else { e.at }, to: if e.dir > 0.0 { e.at } else { e.at + 8.0 }, dir: dz, pane: false };
                    self.margin(w, &l, 8.0);
                }
                if lod == 0 {
                    if w.stuff != breaking::PARTITION {
                        self.cracks(w, e.at, z, e.dir, dz);
                    }
                    if w.stuff == breaking::SIDING && dz < 0.0 {
                        self.hanging(w, e.at, z, e.dir);
                    }
                }
            }
        }
        for e in edges.iter() {
            if self.b.colors.len() - first >= most {
                return;
            }
            if w.stuff == breaking::RENDER {
                self.margin(w, e, 8.0 * long);
            } else if w.stuff == breaking::SIDING && lod < 2 {
                self.studs(w, e);
            } else if (w.stuff == breaking::CONCRETE || w.stuff == breaking::PARTITION) && lod < 2 {
                self.sticks(w, e, long);
            }
        }
        // the heap, where the hole reaches the floor
        let z = w.floor_z + 1.0;
        let mut open: Option<f64> = None;
        for i in 0..w.us.len() {
            let broken = i + 1 < w.us.len() && w.kind((w.us[i] + w.us[i + 1]) * 0.5, z) == BROKEN;
            if broken && open.is_none() {
                open = Some(w.us[i]);
            }
            if !broken {
                if let Some(from) = open {
                    if self.b.colors.len() - first >= most {
                        return;
                    }
                    self.heap(w, from, w.us[i], if lod == 0 { 1.0 } else if lod == 1 { 2.0 } else { 4.0 });
                    open = None;
                }
            }
        }
    }
}

fn line(lines: &mut Vec<f64>, v: f64) {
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

fn in_wall(floor: usize, along_i: bool, q0: f64, q1: f64, c: &Cut) -> bool {
    c.floor == floor && c.along_i == along_i && c.t1.min(q1) - c.t0.max(q0) > 0.5
}

// Wall i as cells, if a piece of it is broken.
fn wall_of(h: &HouseWalk, i: usize) -> Option<Wall> {
    let r = h.walls[i];
    let k = r.floor;
    let (u0, u1, q0, q1) = if r.along_i { (r.b.a0, r.b.a1, r.b.f0, r.b.f1) } else { (r.b.f0, r.b.f1, r.b.a0, r.b.a1) };
    let holes: Vec<Cut> = h.holes.iter().filter(|c| in_wall(k, r.along_i, q0, q1, c)).cloned().collect();
    if holes.is_empty() {
        return None;
    }
    let stuff = h.wall_stuff(i)?;
    let cuts: Vec<Cut> = h.cuts.iter().filter(|c| in_wall(k, r.along_i, q0, q1, c)).cloned().collect();
    // a window that is broken and nothing round it: only the pane and its frame are gone, the wall is as it was
    let alone = |w: &Cut| !holes.iter().any(|c| !crate::breakwall::same(c, w) && c.lo < w.hi + 0.5 && c.hi > w.lo - 0.5 && c.z0 < w.z1 + 0.5 && c.z1 > w.z0 - 0.5);
    let side = holes[0].side;
    let out = if side < 0 { 0.0 } else if side == 1 || side == 3 { 1.0 } else { -1.0 };
    let mut w = Wall { u0: u0, u1: u1, q0: q0, q1: q1, along_i: r.along_i, floor: k, out: out, stuff: stuff, floor_z: h.floor_z(k), top: h.wall_z1(k), us: Vec::new(), zs: Vec::new(), cells: Vec::new(), pieces: holes.len() };
    line(&mut w.us, u0);
    line(&mut w.us, u1);
    line(&mut w.zs, h.wall_z0(k));
    line(&mut w.zs, h.wall_z1(k));
    for c in holes.iter().chain(cuts.iter()) {
        line(&mut w.us, c.lo);
        line(&mut w.us, c.hi);
        line(&mut w.zs, c.z0);
        line(&mut w.zs, c.z1);
    }
    for j in 0..w.zs.len() - 1 {
        for n in 0..w.us.len() - 1 {
            let (u, z) = ((w.us[n] + w.us[n + 1]) * 0.5, (w.zs[j] + w.zs[j + 1]) * 0.5);
            let holds = |c: &Cut| u > c.lo && u < c.hi && z > c.z0 && z < c.z1;
            let kind = match holes.iter().find(|c| holds(c)) {
                Some(c) => {
                    if cuts.iter().any(|q| !q.door && crate::breakwall::same(q, c) && alone(q)) { PANE } else { BROKEN }
                }
                None => {
                    if cuts.iter().any(|c| holds(c)) { OPENING } else { WHOLE }
                }
            };
            w.cells.push(kind);
        }
    }
    Some(w)
}

// Where broken meets whole, the stretches in one line joined.
fn edges_of(w: &Wall) -> Vec<Edge> {
    let mut out: Vec<Edge> = Vec::new();
    let nu = w.us.len() - 1;
    let nz = w.zs.len() - 1;
    for upright in [true, false] {
        let (lines, along) = if upright { (&w.us, &w.zs) } else { (&w.zs, &w.us) };
        for l in 0..lines.len() {
            for dir in [1.0, -1.0] {
                let mut run: Option<(f64, bool)> = None;
                let n = if upright { nz } else { nu };
                for s in 0..n + 1 {
                    let mut edge: Option<bool> = None;
                    if s < n {
                        // the cell on the hole's side of the line, and the one beyond it
                        let inner: i32 = if dir > 0.0 { l as i32 } else { l as i32 - 1 };
                        let outer: i32 = if dir > 0.0 { l as i32 - 1 } else { l as i32 };
                        let count = (lines.len() - 1) as i32;
                        let at = |c: i32| -> u8 {
                            if c < 0 || c >= count { WHOLE } else if upright { w.cells[s * nu + c as usize] } else { w.cells[c as usize * nu + s] }
                        };
                        let k = at(inner);
                        // (no sill where the hole goes down to the floor: one would stumble over it)
                        let floor = !upright && dir > 0.0 && lines[l] <= w.floor_z + 0.5;
                        if (k == BROKEN || k == PANE) && at(outer) == WHOLE && !floor {
                            edge = Some(k == PANE);
                        }
                    }
                    if let Some((from, pane)) = run {
                        if edge != Some(pane) {
                            out.push(Edge { upright: upright, at: lines[l], from: from, to: along[s], dir: dir, pane: pane });
                            run = None;
                        }
                    }
                    if run.is_none() {
                        if let Some(pane) = edge {
                            run = Some((along[s], pane));
                        }
                    }
                }
            }
        }
    }
    out
}

fn cut_back(b: &mut Batch, tris: usize, verts: usize) {
    b.positions.truncate(verts);
    b.indices.truncate(tris * 3);
    b.colors.truncate(tris);
    b.mats.truncate(tris);
    b.grains.truncate(tris);
    b.normals.truncate(tris);
}

// Analytical estimate of triangles `Draw::wall` would emit at `lod`, avoiding repeated trial builds.
fn estimate_tris(w: &Wall, edges: &[Edge], lod: usize) -> usize {
    let long: f64 = if lod <= 1 { 1.0 } else if lod == 2 { 2.2 } else { 7.0 };
    let mut est = 0usize;
    for e in edges.iter() {
        let len = (e.to - e.from).max(0.0);
        let segs = if w.stuff == breaking::SIDING && e.upright {
            (len / (BOARD * if lod < 2 { 1.0 } else { long.round() })).ceil()
        } else if w.stuff == breaking::BRICK {
            (len / ((if e.upright { COURSE } else { HALF_BRICK * 2.0 }) * long)).ceil()
        } else {
            (len / (8.5 * long)).ceil()
        };
        let per_seg = if w.stuff == breaking::PARTITION { 18.0 } else { 10.0 };
        est += (segs * per_seg) as usize;
        if lod < 3 {
            if w.stuff == breaking::RENDER {
                est += (len / (8.0 * long) * 2.0) as usize;
            } else if w.stuff == breaking::SIDING && lod < 2 && !e.upright {
                est += 20;
            } else if (w.stuff == breaking::CONCRETE || w.stuff == breaking::PARTITION) && lod < 2 {
                est += (len / (12.0 * long) * 10.0) as usize;
            }
        }
    }
    if lod < 3 {
        let floor_len: f64 = edges.iter().filter(|e| !e.upright).map(|e| e.to - e.from).sum();
        let every = if lod == 0 { 1.0 } else if lod == 1 { 2.0 } else { 4.0 };
        est += (floor_len * 0.5 / (9.0 * every) * 10.0) as usize;
    }
    est
}

// What stands into the holes of a house's walls. `fr` is the house's frame relative to the chunk.
pub(crate) fn add(b: &mut Batch, fr: &Frame, h: &HouseWalk, plan: &HousePlan, pal: &Pal) {
    if h.holes.is_empty() {
        return;
    }
    let mut walls: Vec<(Wall, Vec<Edge>, f64)> = Vec::new();
    let mut around = 0.0; // how long all their edges are
    for i in 0..h.walls.len() {
        if let Some(w) = wall_of(h, i) {
            let edges = edges_of(&w);
            let long: f64 = edges.iter().map(|e| e.to - e.from).sum();
            around += long;
            walls.push((w, edges, long));
        }
    }
    let wall_mat = town::wall_material(&h.spec);
    let (tris, was, grain) = (b.colors.len(), b.mat, b.grain);
    b.grain = GRAIN_NONE;
    let mut d = Draw { b: b, fr: fr, h: h, pal: pal, plan: plan, outer: crate::civic::wall_colour(pal, &h.spec), wall_mat: wall_mat, core: core_colour(pal, wall_mat), lot: (h.spec.lcx.round() as i32, h.spec.lcy.round() as i32) };
    for (w, edges, long) in walls.iter() {
        // each wall its share of the house's triangles, by the length of its edges, picked analytically before building
        let cap = if w.pieces <= CAR_PIECES { WALL_MOST } else { LARGE_MOST };
        let most = ((HOUSE_MOST as f64 * long / f64::max(around, 1.0)) as usize).min(cap);
        let mut chosen = 3usize;
        for lod in 0..4 {
            if estimate_tris(w, edges, lod) <= most {
                chosen = lod;
                break;
            }
        }
        let _ = PER_UNIT;
        let (tris, verts) = (d.b.colors.len(), d.b.positions.len());
        d.wall(w, edges, chosen, most);
        if d.b.colors.len() - tris > most && chosen < 3 {
            cut_back(d.b, tris, verts);
            d.wall(w, edges, chosen + 1, most);
        }
    }
    // (never more, however a house is made)
    if d.b.colors.len() - tris > HOUSE_MOST {
        let v = d.b.positions.len();
        cut_back(d.b, tris + HOUSE_MOST, v);
    }
    d.b.mat = was;
    d.b.grain = grain;
}

// The same alone, for the checks: the house's triangles about the point (ox, oy) of the world.
pub fn of_house(b: &mut Batch, pal: &Pal, h: &HouseWalk, plan: &HousePlan, ox: f64, oy: f64) {
    let s = &h.spec;
    let fr = Frame { x: s.lcx - ox, y: s.lcy - oy, fx: s.fx, fy: s.fy };
    add(b, &fr, h, plan, pal);
}
