// walls - what stands out of the walls of a building in the richer look: flat pieces, ribs and boxes given along one of its four sides, and with them
// the concrete in a brick house, over its windows and between its storeys. Only the picture has them; the walls that are met are housewalk.rs's.

use fang::batch::{Batch, GRAIN_NONE};
use crate::mats::{MAT_BRICK, MAT_CONCRETE};
use fang::color::Color;
use fang::math::Vec3;

use crate::gfx::Pal;
use crate::shapes::quad_pts;
use crate::town::{wall_material, Frame, HouseSpec};

pub(crate) struct Walls<'a> {
    pub fr: &'a Frame,
    pub a: [f64; 2], // across its front
    pub f: [f64; 2], // from its back to its front
}

impl<'a> Walls<'a> {
    // Those of a building.
    pub fn of(fr: &'a Frame, s: &HouseSpec) -> Walls<'a> {
        Walls { fr: fr, a: [s.shift - s.w * 0.5, s.shift + s.w * 0.5], f: [s.front_b - s.d, s.front_b] }
    }

    // The place `u` along side `side` (0 front, 1 back, 2 and 3 the ends, as town::rich_window has them), `o` out of it, at height z.
    pub fn at(&self, side: usize, u: f64, o: f64, z: f64) -> Vec3 {
        if side == 0 {
            self.fr.at(u, self.f[1] + o, z)
        } else if side == 1 {
            self.fr.at(u, self.f[0] - o, z)
        } else if side == 2 {
            self.fr.at(self.a[1] + o, u, z)
        } else {
            self.fr.at(self.a[0] - o, u, z)
        }
    }

    // A flat piece `o` in front of it. One behind it (`o` below zero) looks into the room.
    pub fn flat(&self, b: &mut Batch, side: usize, u: [f64; 2], z: [f64; 2], o: f64, col: Color) {
        if u[1] - u[0] < 0.01 || z[1] - z[0] < 0.01 {
            return;
        }
        let behind = self.at(side, (u[0] + u[1]) * 0.5, if o < 0.0 { o + 10.0 } else { o - 10.0 }, (z[0] + z[1]) * 0.5);
        quad_pts(b, self.at(side, u[0], o, z[0]), self.at(side, u[1], o, z[0]), self.at(side, u[1], o, z[1]), self.at(side, u[0], o, z[1]), behind, col);
    }

    // What stands out of it by `o`: its face, and those of its sides that are seen (at the low end, at the high end, below, on top).
    pub fn rib(&self, b: &mut Batch, side: usize, u: [f64; 2], z: [f64; 2], o: f64, seen: [bool; 4], col: Color) {
        if u[1] - u[0] < 0.01 || z[1] - z[0] < 0.01 {
            return;
        }
        self.flat(b, side, u, z, o, col);
        let mid = self.at(side, (u[0] + u[1]) * 0.5, o * 0.5, (z[0] + z[1]) * 0.5);
        for n in 0..2 {
            if seen[n] {
                quad_pts(b, self.at(side, u[n], 0.0, z[0]), self.at(side, u[n], o, z[0]), self.at(side, u[n], o, z[1]), self.at(side, u[n], 0.0, z[1]), mid, col);
            }
        }
        // (a level face has no height to tell)
        let was = b.grain;
        b.grain = GRAIN_NONE;
        for n in 0..2 {
            if seen[2 + n] {
                quad_pts(b, self.at(side, u[0], 0.0, z[n]), self.at(side, u[1], 0.0, z[n]), self.at(side, u[1], o, z[n]), self.at(side, u[0], o, z[n]), mid, col);
            }
        }
        b.grain = was;
    }

    // A box in front of it, from `o[0]` to `o[1]`.
    pub fn block(&self, b: &mut Batch, side: usize, u: [f64; 2], o: [f64; 2], z: [f64; 2], col: Color) {
        if side == 0 {
            self.fr.cuboid(b, u[0], u[1], self.f[1] + o[0], self.f[1] + o[1], z[0], z[1], col);
        } else if side == 1 {
            self.fr.cuboid(b, u[0], u[1], self.f[0] - o[1], self.f[0] - o[0], z[0], z[1], col);
        } else if side == 2 {
            self.fr.cuboid(b, self.a[1] + o[0], self.a[1] + o[1], u[0], u[1], z[0], z[1], col);
        } else {
            self.fr.cuboid(b, self.a[0] - o[1], self.a[0] - o[0], u[0], u[1], z[0], z[1], col);
        }
    }
}

pub(crate) const ALL: [bool; 4] = [true; 4];

// Old concrete.
pub(crate) fn cement(pal: &Pal) -> Color {
    pal.hex(0x8b877a)
}

fn of_bricks(pal: &Pal, s: &HouseSpec) -> bool {
    pal.rich && s.civic == 0 && wall_material(s) == MAT_BRICK
}

// Between two storeys of a brick house a course of concrete goes round it.
pub(crate) fn courses(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec) {
    if !of_bricks(pal, s) {
        return;
    }
    let w = Walls::of(fr, s);
    b.mat = MAT_CONCRETE;
    for k in 1..s.storeys {
        let z = s.level(k) + 9.0;
        for side in 0..4 {
            let (lo, hi) = if side < 2 { (w.a[0], w.a[1]) } else { (w.f[0], w.f[1]) };
            w.rib(b, side, [lo - 1.3, hi + 1.3], [z, z + 8.0], 1.3, [false, false, true, true], cement(pal).scaled(0.88));
        }
    }
}

// The lintel of a window from u[0] to u[1] whose top is at z.
pub(crate) fn lintel(b: &mut Batch, fr: &Frame, pal: &Pal, s: &HouseSpec, side: usize, u: [f64; 2], z: f64, near: bool) {
    if !of_bricks(pal, s) {
        return;
    }
    let w = Walls::of(fr, s);
    let (u, z) = ([u[0] - 6.0, u[1] + 6.0], [z + 0.6, z + 8.6]);
    b.mat = MAT_CONCRETE;
    if near {
        w.rib(b, side, u, z, 1.3, ALL, cement(pal).scaled(0.88));
    } else {
        w.flat(b, side, u, z, 1.3, cement(pal).scaled(0.88));
    }
}
