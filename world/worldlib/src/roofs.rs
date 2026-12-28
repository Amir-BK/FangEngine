// roofs - holes in the roofs of houses (docs/design/destruction.md, "A house takes the blow"): where a tree has come down on one. A hole goes through the roof
// and through the ceiling of the top storey under it. They are kept with the doors and the broken pieces of the walls (Doors::roofs), named by the house's lot
// and in the house's own frame, so that a house has them whether it is open or closed, and after it was out of sight. Ours, not ZombieGame's.

use fang::math::{cos, sin};
use survival::breaking;
use worldgen::hash::mixed;

use crate::doors::Doors;
use crate::breakwall::same;
use crate::housewalk::{to_local, HouseWalk, OUTER_T, SLAB};
use crate::obstacle::Obstacle;
use crate::ruins::stuff_of;
use crate::town::HouseSpec;
use crate::world::World;

pub const OF_A_HOUSE: usize = 8; // holes in one roof at most,
pub const MOST: usize = 240; // and in a world
pub const CORNERS: usize = 6;
pub const MOST_SHAPES: usize = 7;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RoofHole {
    pub lot_x: f64, // the house's lot
    pub lot_y: f64,
    pub a: f64, // its middle in the house's frame (housewalk::to_local),
    pub f: f64,
    pub ua: f64, // and the way of its long side there, a unit vector
    pub uf: f64,
    pub long: f64, // half its length,
    pub wide: f64, // and half its width, which is no more than that
    cached: [Shape; MOST_SHAPES],
    cached_n: u8,
}

// A convex piece of the outline of a hole: its corners in the house's frame (a, f), one after the other with the inside on their left.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shape {
    pub p: [(f64, f64); CORNERS],
}

impl Shape {
    pub fn covers(&self, a: f64, f: f64) -> bool {
        for i in 0..CORNERS {
            let (p, q) = (self.p[i], self.p[(i + 1) % CORNERS]);
            if (q.0 - p.0) * (f - p.1) - (q.1 - p.1) * (a - p.0) < 0.0 {
                return false;
            }
        }
        true
    }
}

impl RoofHole {
    // Builds a RoofHole from its fields and precomputes its unit-scale outline shapes once.
    pub fn from_fields(lot_x: f64, lot_y: f64, a: f64, f: f64, ua: f64, uf: f64, long: f64, wide: f64) -> RoofHole {
        let mut h = RoofHole { lot_x: lot_x, lot_y: lot_y, a: a, f: f, ua: ua, uf: uf, long: long, wide: wide, cached: [Shape { p: [(0.0, 0.0); CORNERS] }; MOST_SHAPES], cached_n: 0 };
        h.cached[0] = h.piece(0, 0.0, 0.0, h.long, h.wide * 0.72, 0.0, 1.0);
        let n = 2 + (h.long / 50.0).floor().max(0.0).min(4.0) as usize;
        for i in 0..n {
            let k = 10 + (i as i32) * 10;
            let t = ((i as f64 + 0.2 + 0.6 * h.draw(k)) / n as f64) * 2.0 - 1.0;
            let side = if i % 2 == 0 { 0.44 } else { -0.44 };
            h.cached[1 + i] = h.piece(k + 1, t * (h.long - 0.56 * h.wide), side * h.wide, 0.54 * h.wide, 0.42 * h.wide, (h.draw(k + 8) - 0.5) * 1.2, 1.0);
        }
        h.cached_n = (1 + n) as u8;
        h
    }

    // Returns a copy assigned to `(lot_x, lot_y)`, rebuilding cached shapes if the lot changed (since `draw()` hashes it).
    pub fn with_lot(self, lot_x: f64, lot_y: f64) -> RoofHole {
        if self.lot_x == lot_x && self.lot_y == lot_y {
            self
        } else {
            RoofHole::from_fields(lot_x, lot_y, self.a, self.f, self.ua, self.uf, self.long, self.wide)
        }
    }

    // Its middle at (x, y) of the world, its long side the way (dx, dy) there.
    pub fn new(s: &HouseSpec, x: f64, y: f64, dx: f64, dy: f64, long: f64, wide: f64) -> RoofHole {
        let (a, f) = to_local(s, x, y);
        let len = (dx * dx + dy * dy).sqrt().max(1.0e-9);
        let (dx, dy) = (dx / len, dy / len);
        RoofHole::from_fields(s.lcx, s.lcy, a, f, dy * s.fx - dx * s.fy, dx * s.fx + dy * s.fy, long, wide)
    }

    pub fn is_of(&self, s: &HouseSpec) -> bool {
        self.lot_x == s.lcx && self.lot_y == s.lcy
    }

    // How far (a, f) is from its middle, along its long side and across it.
    pub fn along(&self, a: f64, f: f64) -> (f64, f64) {
        let (da, df) = (a - self.a, f - self.f);
        (da * self.ua + df * self.uf, df * self.ua - da * self.uf)
    }

    // A number of its own for each thing about it, 0 to 1: the same for everybody who draws it.
    pub fn draw(&self, n: i32) -> f64 {
        mixed(self.lot_x + self.a * 3.0, self.lot_y + self.f * 3.0, 5600 + n)
    }

    // The piece about (u, v), along and across, `l` long and `w` wide each way from there, turned by `turn`; all of the hole `part` as large as it is.
    fn piece(&self, n: i32, u: f64, v: f64, l: f64, w: f64, turn: f64, part: f64) -> Shape {
        let side = |k: i32| w * (0.75 + 0.25 * self.draw(n + k));
        let tip = |k: i32| w * 0.6 * (self.draw(n + k) - 0.5);
        let p = [(-l, tip(0)), (-0.6 * l, -side(1)), (0.6 * l, -side(2)), (l, tip(3)), (0.6 * l, side(4)), (-0.6 * l, side(5))];
        let (s, c) = (sin(turn as f32) as f64, cos(turn as f32) as f64);
        let mut out = Shape { p: [(0.0, 0.0); CORNERS] };
        for i in 0..CORNERS {
            let (x, y) = (part * (u + p[i].0 * c - p[i].1 * s), part * (v + p[i].0 * s + p[i].1 * c));
            out.p[i] = (self.a + x * self.ua - y * self.uf, self.f + x * self.uf + y * self.ua);
        }
        out
    }

    // Its torn outline: a long piece down the middle, and smaller ones that stick out of it to the left and to the right. None reaches beyond `long` and
    // `wide`. `part`: so large, of 1 (the ceiling under it is torn open a little less).
    pub fn shapes(&self, part: f64) -> Vec<Shape> {
        let n = self.cached_n as usize;
        let mut out: Vec<Shape> = Vec::with_capacity(n);
        if (part - 1.0).abs() < 1.0e-12 {
            out.extend_from_slice(&self.cached[..n]);
            return out;
        }
        for i in 0..n {
            let src = &self.cached[i];
            let mut sh = Shape { p: [(0.0, 0.0); CORNERS] };
            for k in 0..CORNERS {
                sh.p[k] = (self.a + (src.p[k].0 - self.a) * part, self.f + (src.p[k].1 - self.f) * part);
            }
            out.push(sh);
        }
        out
    }

    // Is (a, f), in the house's frame, in it? `part` as in `shapes`.
    pub fn covers(&self, a: f64, f: f64, part: f64) -> bool {
        if part <= 1.0e-9 {
            return false;
        }
        let (u, v) = self.along(a, f);
        if u.abs() > self.long * part || v.abs() > self.wide * part {
            return false;
        }
        let (sa, sf) = if (part - 1.0).abs() < 1.0e-12 {
            (a, f)
        } else {
            (self.a + (a - self.a) / part, self.f + (f - self.f) / part)
        };
        let n = self.cached_n as usize;
        self.cached[..n].iter().any(|s| s.covers(sa, sf))
    }

    // Could it have been made so? (One from a file.)
    pub fn is_sound(&self) -> bool {
        (self.ua * self.ua + self.uf * self.uf - 1.0).abs() < 1.0e-3 && self.wide > 1.0 && self.long >= self.wide && self.long < 2000.0
    }
}

// Can the roof of this house be broken open? One of concrete holds, and so do those of the buildings that never come down.
pub fn may_open(s: &HouseSpec) -> bool {
    match stuff_of(s) {
        Some(k) => k != breaking::CONCRETE,
        None => false,
    }
}

impl Doors {
    // The hole in the roof of this house over (x, y).
    pub fn roof_hole(&self, s: &HouseSpec, x: f64, y: f64) -> Option<&RoofHole> {
        if self.roofs.is_empty() {
            return None;
        }
        let (a, f) = to_local(s, x, y);
        self.roofs.iter().find(|h| h.is_of(s) && h.covers(a, f, 1.0))
    }
}

// How near a wall between rooms a trunk that is sampled along its line counts as on it.
const BY: f64 = 6.0;

// What is left under a hole. A person falls through to the floor of the top storey; a trunk comes down until a wall holds it.
impl World {
    // The open house whose box `o` is, if there is a hole in its roof over (x, y).
    pub(crate) fn holed(&self, o: &Obstacle, x: f64, y: f64) -> Option<&HouseWalk> {
        if self.doors.roofs.is_empty() || !o.house || !self.doors.roofs.iter().any(|r| r.lot_x == o.lot_x && r.lot_y == o.lot_y) {
            return None;
        }
        let i = self.get(o.own_cx, o.own_cy)?;
        let h = self.slots[i].open.iter().find(|h| h.spec.lcx == o.lot_x && h.spec.lcy == o.lot_y)?;
        self.doors.roof_hole(&h.spec, x, y)?;
        Some(h)
    }

    // The top of what still stands of the outer wall of this side (Cut::side) at `u` along it, on the top storey: the lowest whole piece there
    // under the broken ones. At the lowest the ceiling of the storey below it (of a house of one storey, its floor).
    pub(crate) fn wall_top(&self, h: &HouseWalk, side: i32, u: f64) -> f64 {
        let top = h.storeys - 1;
        let mut z = h.top();
        for column in h.outer_columns(side, top).iter() {
            let c = column[0].0;
            if u < c.lo || u > c.hi {
                continue;
            }
            for (cut, _window) in column.iter() {
                if !self.doors.holes_for(h.spec.lcx, h.spec.lcy).iter().any(|&(_k, idx)| {
                    let w = &self.doors.holes[idx];
                    w.left <= 0.0 && same(&w.cut, cut)
                }) {
                    break;
                }
                z = cut.z0;
            }
        }
        z.max(if top > 0 { h.floor_z(top) - SLAB } else { h.floor_z(0) })
    }

    // What a trunk comes to rest on at (a, f) of the house's frame, under a hole: the outer wall there, a wall between rooms, else the floor.
    pub(crate) fn rests_in(&self, h: &HouseWalk, a: f64, f: f64) -> f64 {
        let top = h.storeys - 1;
        let (a0, a1, f0, f1) = h.foot(top);
        let mut wall: Option<f64> = None;
        for (side, at, u) in [(0, f < f0 + OUTER_T, a), (1, f > f1 - OUTER_T, a), (2, a < a0 + OUTER_T, f), (3, a > a1 - OUTER_T, f)] {
            if at {
                let z = self.wall_top(h, side, u);
                wall = Some(wall.map_or(z, |w| w.max(z)));
            }
        }
        if let Some(z) = wall {
            return z;
        }
        for i in 0..h.walls.len() {
            let w = h.walls[i];
            let u = if w.along_i { a } else { f };
            if w.floor == top && a >= w.b.a0 - BY && a <= w.b.a1 + BY && f >= w.b.f0 - BY && f <= w.b.f1 + BY && !h.open_at(i, u, h.ceil_z(top) - 4.0, false) {
                return h.ceil_z(top);
            }
        }
        h.floor_z(top)
    }
}

impl HouseWalk {
    // The holes in the roof of this house.
    pub(crate) fn add_roofs(&mut self, doors: &Doors) {
        for h in doors.roofs.iter() {
            if h.is_of(&self.spec) {
                self.roofs.push(*h);
            }
        }
    }
}

impl World {
    // Breaks a hole into the roof of a house, and the house is made again with it. False: that roof holds, has enough of them, or is not under the hole.
    pub fn open_roof(&mut self, s: &HouseSpec, h: RoofHole) -> bool {
        let has = self.doors.roofs.iter().filter(|r| r.is_of(s)).count();
        let over = (h.a - s.shift).abs() < s.w * 0.5 && h.f < s.front_b && h.f > s.front_b - s.d;
        if !may_open(s) || !over || !h.is_sound() || has >= OF_A_HOUSE || self.doors.roofs.len() >= MOST {
            return false;
        }
        self.doors.roofs.push(h.with_lot(s.lcx, s.lcy));
        let (cx, cy) = self.drawn_by(s);
        if let Some(i) = self.get(cx, cy) {
            self.slots[i].stale = true;
        }
        true
    }
}
