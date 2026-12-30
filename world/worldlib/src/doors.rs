// doors - doors that open and shut (survival; docs/design/houses.md, "Doors that work"). `World::doors` is the book: which doors are not
// as they were made, by the house's lot and the door's place in its house. It outlives the chunks, so a door is as it was left when its
// house gets its rooms again, and the closed house, seen from farther off, shows its front door the same way (town.rs). The doors of an
// open house are in HouseWalk::doors: what they stop (housewalk.rs), and how they are drawn, here, each frame: a chunk's mesh does not
// change when a door does. With `Doors::worked` off (the world without survival) none of this is there: every door stands open, in the
// chunk's mesh.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_INDOOR, MAT_LIT, MAT_PLASTER, MAT_WOOD};
use fang::color::Color;
use fang::math::{cos, sin, Vec3, PI};

use crate::breakwall::WallHole;
use crate::barn;
use crate::gfx::Pal;
use crate::housewalk::{to_local, to_world, Block, Cut, HouseWalk, HATCH, HEAD};
use crate::roofs::RoofHole;
use crate::roompaint;
use crate::shapes::quad_pts;
use crate::solids::Here;
use crate::sites;
use crate::survive_fortify::Fort;
use crate::town::{Frame, HouseSpec};
use crate::world::World;
use crate::wreck::Wreck;

pub const FRONT_HALF: f64 = 21.0; // half the width of a front door that works; the planner's double one is wider than any door drawn from afar
pub const BRASS: u32 = 0xb59a5c; // of the knobs
const PLANK: u32 = 0xc49a5a; // of the boards a door is barred with
pub const SWING_TIME: f64 = 0.3; // seconds from shut to open
const JOLT_TIME: f64 = 0.25; // it shakes this long under a blow
const INNER_FAR: f64 = 1500.0; // doors between rooms are drawn this near only: farther off nobody sees them through a window
const SPAN: f64 = 1000.0; // as world.rs: nothing of a house is farther than this from the chunk that draws it

// A door that is not as it was made.
#[derive(Clone, Copy)]
pub struct DoorRecord {
    pub lot_x: f64, // the house's lot, which names it
    pub lot_y: f64,
    pub n: usize, // in HouseWalk::doors
    pub front: bool,
    pub open: bool,
    pub hp: f64, // 0 and below: broken down
    pub barred: bool,
    pub mends: u8,
}

// A part of a house that has burnt (survive_blaze.rs): it is black, and does not burn again.
#[derive(Clone, Copy)]
pub struct Burnt {
    pub lot_x: f64,
    pub lot_y: f64,
    pub floor: u8, // which part it is: survive_blaze::House
    pub i: u8,
    pub j: u8,
}

pub struct Doors {
    pub worked: bool, // doors are shut at first and can be worked; off: they all stand open for good
    pub full: f64,    // what a door bears
    pub list: Vec<DoorRecord>,
    pub wrecks: Vec<Wreck>,   // the furniture that was struck or broken (wreck.rs),
    pub holes: Vec<WallHole>, // and the pieces of the houses' walls that were struck or broken (breakwall.rs),
    hole_by_lot: Vec<((u64, u64), usize)>, // sorted index into `holes` keyed by (lot_x.to_bits(), lot_y.to_bits())
    pub roofs: Vec<RoofHole>, // the holes in their roofs (roofs.rs),
    pub forts: Vec<Fort>,     // what the houses are made fast with (survive_fortify.rs)
    pub burnt: Vec<Burnt>,    // and what of them has burnt,
    pub doused: Vec<Burnt>,   // of which these were put out, and can catch again
}

impl Doors {
    pub fn none() -> Doors {
        Doors { worked: false, full: 1.0, list: Vec::new(), wrecks: Vec::new(), holes: Vec::new(), hole_by_lot: Vec::new(), roofs: Vec::new(), forts: Vec::new(), burnt: Vec::new(), doused: Vec::new() }
    }

    // Rebuilds the sorted lot index to match `self.holes`.
    pub fn rebuild_hole_index(&mut self) {
        self.hole_by_lot.clear();
        self.hole_by_lot.reserve(self.holes.len());
        for (i, h) in self.holes.iter().enumerate() {
            self.hole_by_lot.push(((h.lot_x.to_bits(), h.lot_y.to_bits()), i));
        }
        self.hole_by_lot.sort_unstable();
    }

    // Appends a wall hole and inserts its lot key into the sorted index.
    pub fn push_hole(&mut self, h: WallHole) -> usize {
        let idx = self.holes.len();
        let entry = ((h.lot_x.to_bits(), h.lot_y.to_bits()), idx);
        self.holes.push(h);
        let pos = self.hole_by_lot.partition_point(|e| *e < entry);
        self.hole_by_lot.insert(pos, entry);
        idx
    }

    // Retains matching wall holes and rebuilds the sorted lot index once.
    pub fn retain_holes<F: FnMut(&WallHole) -> bool>(&mut self, f: F) {
        let before = self.holes.len();
        self.holes.retain(f);
        if self.holes.len() != before {
            self.rebuild_hole_index();
        }
    }

    pub fn clear_holes(&mut self) {
        self.holes.clear();
        self.hole_by_lot.clear();
    }

    pub fn set_holes(&mut self, holes: Vec<WallHole>) {
        self.holes = holes;
        self.rebuild_hole_index();
    }

    // Returns sorted index slice of `((lot_x_bits, lot_y_bits), hole_idx)` for `(lot_x, lot_y)`.
    pub fn holes_for(&self, lot_x: f64, lot_y: f64) -> &[((u64, u64), usize)] {
        let key = (lot_x.to_bits(), lot_y.to_bits());
        let lo = self.hole_by_lot.partition_point(|e| e.0 < key);
        let hi = self.hole_by_lot[lo..].partition_point(|e| e.0 == key) + lo;
        &self.hole_by_lot[lo..hi]
    }

    // Every house as it was made.
    pub fn clear(&mut self) {
        self.list.clear();
        self.wrecks.clear();
        self.clear_holes();
        self.roofs.clear();
        self.forts.clear();
        self.burnt.clear();
        self.doused.clear();
    }

    // What is kept of the house of this lot goes.
    pub fn forget(&mut self, lot_x: f64, lot_y: f64) {
        self.list.retain(|r| r.lot_x != lot_x || r.lot_y != lot_y);
        self.wrecks.retain(|r| r.lot_x != lot_x || r.lot_y != lot_y);
        self.retain_holes(|r| r.lot_x != lot_x || r.lot_y != lot_y);
        self.roofs.retain(|r| r.lot_x != lot_x || r.lot_y != lot_y);
        self.forts.retain(|r| r.lot_x != lot_x || r.lot_y != lot_y);
        self.burnt.retain(|r| r.lot_x != lot_x || r.lot_y != lot_y);
        self.doused.retain(|r| r.lot_x != lot_x || r.lot_y != lot_y);
    }

    pub fn is_burnt(&self, lot_x: f64, lot_y: f64, floor: u8, i: u8, j: u8) -> bool {
        self.burnt.iter().any(|b| b.lot_x == lot_x && b.lot_y == lot_y && b.floor == floor && b.i == i && b.j == j)
    }

    // Is it black, and still to burn: it was put out before it had?
    pub fn is_doused(&self, lot_x: f64, lot_y: f64, floor: u8, i: u8, j: u8) -> bool {
        self.doused.iter().any(|b| b.lot_x == lot_x && b.lot_y == lot_y && b.floor == floor && b.i == i && b.j == j)
    }

    // Water on a part of a house: what is black of it already can catch again from now on.
    pub(crate) fn wets(&mut self, lot_x: f64, lot_y: f64, floor: u8, i: u8, j: u8) {
        if self.is_burnt(lot_x, lot_y, floor, i, j) && !self.is_doused(lot_x, lot_y, floor, i, j) {
            self.doused.push(Burnt { lot_x: lot_x, lot_y: lot_y, floor: floor, i: i, j: j });
        }
    }

    // This part of a house was put out: black, but it can catch again. False: it was black already.
    pub(crate) fn douses(&mut self, lot_x: f64, lot_y: f64, floor: u8, i: u8, j: u8) -> bool {
        if self.is_burnt(lot_x, lot_y, floor, i, j) {
            return false;
        }
        self.burnt.push(Burnt { lot_x: lot_x, lot_y: lot_y, floor: floor, i: i, j: j });
        self.doused.push(Burnt { lot_x: lot_x, lot_y: lot_y, floor: floor, i: i, j: j });
        true
    }

    // This part of a house is black from now on. False: it was already.
    pub(crate) fn burns(&mut self, lot_x: f64, lot_y: f64, floor: u8, i: u8, j: u8) -> bool {
        // (one that was put out and has burnt on is burnt out for good)
        self.doused.retain(|b| !(b.lot_x == lot_x && b.lot_y == lot_y && b.floor == floor && b.i == i && b.j == j));
        if self.is_burnt(lot_x, lot_y, floor, i, j) {
            return false;
        }
        self.burnt.push(Burnt { lot_x: lot_x, lot_y: lot_y, floor: floor, i: i, j: j });
        true
    }

    pub fn find(&self, s: &HouseSpec, n: usize) -> Option<usize> {
        for i in 0..self.list.len() {
            let r = &self.list[i];
            if r.lot_x == s.lcx && r.lot_y == s.lcy && r.n == n {
                return Some(i);
            }
        }
        None
    }

    // Is a house's front door open or gone?
    pub fn front_open(&self, s: &HouseSpec) -> bool {
        for i in 0..self.list.len() {
            let r = &self.list[i];
            if r.front && r.lot_x == s.lcx && r.lot_y == s.lcy {
                return r.open || r.hp <= 0.0;
            }
        }
        false
    }
}

// A door of an open house, hung in the hole `cut` at the jamb on its low (`side` -1) or high (1) end. It opens towards `dir` across the
// wall: by a quarter turn, or by half a one (`flat`), to lie against the wall. `rest` is where its leaf then is.
#[derive(Clone, Copy)]
pub struct Door {
    pub cut: usize,
    pub side: f64,
    pub dir: f64,
    pub flat: bool,
    pub rest: Block,
    pub in_way: bool, // open it stands in the room, and walkers go round it
    pub open: bool,
    pub hp: f64,       // above Doors::full: the bars still hold
    pub barred: bool,  // it has been barred once
    pub mends: u8,     // and nailed up again this often
    pub swing: f64,       // 0 shut, 1 open
    pub jolt: f64,        // seconds it still shakes
    pub lit: [bool; 2],   // is there light in the room on the low side of its wall, on the high side?
}

// Which door: the chunk's slot, the house there, the door in it. Good until the chunk is built again.
#[derive(Clone, Copy, PartialEq)]
pub struct DoorAt {
    pub slot: usize,
    pub house: usize,
    pub n: usize,
}

// The whole hole of a door.
pub fn hole(c: &Cut) -> Block {
    if c.along_i {
        Block::new(c.lo, c.hi, c.t0, c.t1, c.z0, c.z1)
    } else {
        Block::new(c.t0, c.t1, c.lo, c.hi, c.z0, c.z1)
    }
}

impl HouseWalk {
    // What door `n` stops: shut, its whole hole; open, its leaf if that stands in the room; broken down, nothing.
    pub fn door_block(&self, n: usize) -> Option<Block> {
        match self.open_leaf(n) {
            Some(b) => Some(b),
            None => self.shut_block(n),
        }
    }

    // The leaf of an open one, if it stands in the room.
    pub fn open_leaf(&self, n: usize) -> Option<Block> {
        let d = &self.doors[n];
        if d.hp > 0.0 && d.open && d.in_way {
            return Some(d.rest);
        }
        None
    }

    pub fn shut_block(&self, n: usize) -> Option<Block> {
        let d = &self.doors[n];
        if d.hp <= 0.0 || d.open {
            return None;
        }
        Some(hole(&self.cuts[d.cut]))
    }
}

// A leaf that has been turned: `at` its hinge end in the wall's own directions (along it, across it), `way` the unit vector along it.
struct Turned<'a> {
    fr: &'a Frame,
    along_i: bool,
    at: (f64, f64),
    way: (f64, f64),
}

impl Turned<'_> {
    // The point `s` along the leaf and `w` across it, at height h.
    fn point(&self, s: f64, w: f64, h: f64) -> Vec3 {
        let u = self.at.0 + self.way.0 * s - self.way.1 * w;
        let v = self.at.1 + self.way.1 * s + self.way.0 * w;
        if self.along_i {
            self.fr.at(u, v, h)
        } else {
            self.fr.at(v, u, h)
        }
    }

    // A box of the leaf. `mats`: of the face towards -w, of the one towards +w, of the others.
    fn cuboid(&self, b: &mut Batch, s: (f64, f64), w: (f64, f64), h: (f64, f64), mats: [u8; 3], col: Color) {
        let inside = self.point((s.0 + s.1) * 0.5, (w.0 + w.1) * 0.5, (h.0 + h.1) * 0.5);
        let p = [self.point(s.0, w.0, h.0), self.point(s.1, w.0, h.0), self.point(s.1, w.1, h.0), self.point(s.0, w.1, h.0), self.point(s.0, w.0, h.1), self.point(s.1, w.0, h.1), self.point(s.1, w.1, h.1), self.point(s.0, w.1, h.1)];
        b.mat = mats[0];
        quad_pts(b, p[0], p[1], p[5], p[4], inside, col);
        b.mat = mats[1];
        quad_pts(b, p[2], p[3], p[7], p[6], inside, col);
        b.mat = mats[2];
        quad_pts(b, p[4], p[5], p[6], p[7], inside, col);
        quad_pts(b, p[0], p[1], p[2], p[3], inside, col);
        quad_pts(b, p[1], p[2], p[6], p[5], inside, col);
        quad_pts(b, p[3], p[0], p[4], p[7], inside, col);
    }

    // A panel on each side of the leaf, whose faces are at -half and half.
    fn panel(&self, b: &mut Batch, s: (f64, f64), half: f64, h: (f64, f64), mats: [u8; 2], col: Color) {
        for n in 0..2 {
            let w = if n == 0 { -half - 0.35 } else { half + 0.35 };
            b.mat = mats[n];
            quad_pts(b, self.point(s.0, w, h.0), self.point(s.1, w, h.0), self.point(s.1, w, h.1), self.point(s.0, w, h.1), self.point(s.0, 0.0, h.0), col);
        }
    }
}

// Door `n` of a house as it stands now. `fr` is the house's frame relative to the origin of the batch.
fn draw_door(b: &mut Batch, fr: &Frame, h: &HouseWalk, n: usize, full: f64, pal: &Pal, wood: Color, brass: Color, plank: Color) {
    let d = &h.doors[n];
    let slides = h.spec.civic == sites::HANGAR || barn::is(h.spec.civic) && h.cuts[d.cut].front;
    if slides {
        let t = if d.hp <= 0.0 { 1.0 } else { d.swing + if d.open { 0.0 } else { 0.03 * d.jolt / JOLT_TIME } };
        let t = t * t * (3.0 - 2.0 * t);
        if barn::is(h.spec.civic) {
            barn::gate(b, fr, pal, &h.spec, t, wood);
        } else {
            sites::gate(b, fr, pal, &h.spec, t, wood);
        }
        return;
    }
    let c = &h.cuts[d.cut];
    if c.side == HATCH {
        crate::bunker::draw_leaf(b, fr, pal, &h.spec, d.swing + if d.open { 0.0 } else { 0.03 * d.jolt / JOLT_TIME }, d.hp <= 0.0);
        return;
    }
    let len = c.hi - c.lo - 2.0;
    let broken = d.hp <= 0.0;
    let t = if broken { 0.12 } else { d.swing };
    let e = t * t * (3.0 - 2.0 * t);
    // shut, an outer door is flush with the wall outside, where the closed house has it; an inner one with the wall it opens along
    let (v0, v1) = if c.side == 1 || c.side == 3 {
        (c.t1 - 1.0, c.t1 + 2.5)
    } else if c.side >= 0 {
        (c.t0 - 2.5, c.t0 + 1.0)
    } else if d.dir > 0.0 {
        (c.t1 - 3.0, c.t1)
    } else {
        (c.t0, c.t0 + 3.0)
    };
    let jamb = if d.side < 0.0 { c.lo } else { c.hi };
    let shut = (jamb - d.side, (v0 + v1) * 0.5);
    let r = if c.along_i { (d.rest.a0, d.rest.a1, d.rest.f0, d.rest.f1) } else { (d.rest.f0, d.rest.f1, d.rest.a0, d.rest.a1) };
    let open = if d.flat { (jamb, (r.2 + r.3) * 0.5) } else { ((r.0 + r.1) * 0.5, if d.dir > 0.0 { r.2 } else { r.3 }) };
    let shake = if broken || d.open { 0.0 } else { 0.05 * d.jolt / JOLT_TIME };
    let turn = (e as f32) * (if d.flat { PI } else { PI * 0.5 }) + shake as f32;
    let leaf = Turned { fr: fr, along_i: c.along_i, at: (shut.0 + (open.0 - shut.0) * e, shut.1 + (open.1 - shut.1) * e), way: (-d.side * (cos(turn) as f64), d.dir * (sin(turn) as f64)) };
    // what light falls on a face: of the room it looks into, or of the sky
    let mut room = [MAT_INDOOR, MAT_INDOOR];
    for k in 0..2 {
        if d.lit[k] {
            room[k] |= MAT_LIT;
        }
        if (k == 0 && (c.side == 0 || c.side == 2)) || (k == 1 && (c.side == 1 || c.side == 3)) {
            room[k] = 0;
        }
    }
    let into = room[if d.dir > 0.0 { 1 } else { 0 }];
    // +w looks towards higher v when the leaf runs up the wall, which it does from a hinge at the low end
    let mut faces = [into, into];
    if e < 0.5 {
        faces = if d.side < 0.0 { [room[0], room[1]] } else { [room[1], room[0]] };
    }
    let half = 0.5 * (v1 - v0) * (1.0 - e) + 1.5 * e;
    let z = (c.z0 + 0.5, c.z1 - 1.0);
    let painted = pal.rich && c.side < 0 && h.spec.civic != sites::SHED;
    let coat = if painted { MAT_PLASTER } else { MAT_WOOD };
    let wood = if painted { roompaint::inner_door(pal, &h.spec) } else { wood };
    let mats = [coat | faces[0], coat | faces[1], coat | into];
    if broken {
        // what is left hangs in the hinges
        leaf.cuboid(b, (0.0, len * 0.16), (-half, half), z, mats, wood);
        leaf.cuboid(b, (len * 0.16, len * 0.3), (-half, half), (z.0, z.0 + 17.0), mats, wood);
        leaf.cuboid(b, (len * 0.16, len * 0.24), (-half, half), (z.1 - 11.0, z.1), mats, wood);
        return;
    }
    let boarded = pal.rich && h.spec.civic == sites::SHED;
    leaf.cuboid(b, (0.0, len), (if boarded { 1.2 - half } else { -half }, half), z, mats, wood);
    if boarded {
        // planks on the outside, where its closed twin has them
        let o = leaf.point(0.0, 1.2 - half, 0.0);
        let q = Here { origin: o, u: leaf.point(1.0, 1.2 - half, 0.0) - o, w: leaf.point(0.0, 0.2 - half, 0.0) - o, up: leaf.point(0.0, 1.2 - half, 1.0) - o };
        crate::oldshed::planks(b, pal, &q, len, z.0, z.1, wood.scaled(1.2), crate::oldshed::key(h.spec.lcx, h.spec.lcy));
        let bars = ((d.hp - full) / survival::door::BARS * 3.0).ceil().max(0.0) as usize;
        for k in 0..bars.min(3) {
            let low = z.0 + 12.0 + 17.0 * (k as f64);
            leaf.cuboid(b, (-3.0, len + 3.0), (-half - 2.4, half + 2.0), (low, low + 7.0), mats, plank);
        }
        return;
    }
    if painted {
        // two panels; in some houses the upper one is frosted glass
        let (lo, hi) = ((5.0, len - 9.0), (z.0 + 38.0, z.1 - 6.0));
        let glazed = roompaint::chance(&h.spec, 0, 0.0, 7423) < 0.4 && h.spec.civic == 0;
        leaf.panel(b, lo, half, (z.0 + 7.0, z.0 + 31.0), [mats[0], mats[1]], wood.scaled(0.84));
        leaf.panel(b, lo, half, hi, [mats[0], mats[1]], if glazed { pal.hex(0x8e9a95) } else { wood.scaled(0.84) });
    }
    // a knob on each side, near the free end
    let knob = [MAT_PLAIN | faces[0], MAT_PLAIN | faces[1], MAT_PLAIN | into];
    leaf.cuboid(b, (len - 7.5, len - 4.5), (-half - 2.3, half + 2.3), (z.0 + 32.0, z.0 + 35.0), knob, brass);
    // three boards across it, on both sides; the last to go is the lowest
    let bars = ((d.hp - full) / survival::door::BARS * 3.0).ceil().max(0.0) as usize;
    for k in 0..bars.min(3) {
        let low = z.0 + 12.0 + 17.0 * (k as f64);
        leaf.cuboid(b, (-3.0, len + 3.0), (-half - 2.0, half + 2.0), (low, low + 7.0), mats, plank);
    }
}

impl World {
    // The doors of the open houses, for a batch about (ox, oy); (x, y) is where they are seen from.
    pub fn draw_doors(&self, x: f64, y: f64, ox: f64, oy: f64, b: &mut Batch) {
        if !self.doors.worked {
            return;
        }
        let brass = roompaint::aged(&self.pal, BRASS);
        let plank = self.pal.hex(PLANK);
        for idx in 0..self.open_slots.len() {
            let i = self.open_slots[idx];
            for k in 0..self.slots[i].open.len() {
                let h = &self.slots[i].open[k];
                let fr = Frame { x: h.spec.lcx - ox, y: h.spec.lcy - oy, fx: h.spec.fx, fy: h.spec.fy };
                let near = (h.cx - x).abs().max((h.cy - y).abs()) < INNER_FAR;
                for n in 0..h.doors.len() {
                    if near || h.cuts[h.doors[n].cut].side >= 0 {
                        draw_door(b, &fr, h, n, self.doors.full, &self.pal, sites::wood(&self.pal, &h.spec), brass, plank);
                    }
                }
            }
        }
        b.mat = MAT_PLAIN;
        self.draw_forts(x, y, ox, oy, b);
    }

    // Doors on their way open or shut, and those that shake.
    pub fn step_doors(&mut self, dt: f64) {
        for idx in 0..self.open_slots.len() {
            let i = self.open_slots[idx];
            for k in 0..self.slots[i].open.len() {
                let doors = &mut self.slots[i].open[k].doors;
                for n in 0..doors.len() {
                    let d = &mut doors[n];
                    let part = dt / SWING_TIME;
                    d.swing = if d.open { (d.swing + part).min(1.0) } else { (d.swing - part).max(0.0) };
                    d.jolt = (d.jolt - dt).max(0.0);
                }
            }
        }
    }

    fn note_door(&mut self, at: DoorAt) {
        let h = &self.slots[at.slot].open[at.house];
        let d = &h.doors[at.n];
        let r = DoorRecord { lot_x: h.spec.lcx, lot_y: h.spec.lcy, n: at.n, front: h.cuts[d.cut].front, open: d.open, hp: d.hp, barred: d.barred, mends: d.mends };
        match self.doors.find(&h.spec, at.n) {
            Some(i) => self.doors.list[i] = r,
            None => self.doors.list.push(r),
        }
    }

    // Opens or shuts a door. (Whether somebody stands in it is the caller's question.)
    pub fn set_door(&mut self, at: DoorAt, open: bool) {
        let d = &mut self.slots[at.slot].open[at.house].doors[at.n];
        if d.hp <= 0.0 {
            return;
        }
        d.open = open;
        self.note_door(at);
    }

    // Bars a shut door, if that has not been done before.
    pub fn bar_door(&mut self, at: DoorAt, more: f64) {
        let d = &mut self.slots[at.slot].open[at.house].doors[at.n];
        if d.hp <= 0.0 || d.open || d.barred {
            return;
        }
        d.hp += more;
        d.barred = true;
        self.note_door(at);
    }

    // Nails a barred door that was struck up again, no better than it was. After `most` times there are no boards left.
    pub fn mend_door(&mut self, at: DoorAt, more: f64, bars: f64, most: u8) {
        let whole = self.doors.full + bars;
        let d = &mut self.slots[at.slot].open[at.house].doors[at.n];
        if d.hp <= 0.0 || d.open || !d.barred || d.mends >= most {
            return;
        }
        d.hp = (d.hp + more).min(whole);
        d.mends += 1;
        self.note_door(at);
    }

    // Takes the bars off. Bars nobody has struck can be used again.
    pub fn unbar_door(&mut self, at: DoorAt, more: f64) {
        let full = self.doors.full;
        let d = &mut self.slots[at.slot].open[at.house].doors[at.n];
        if d.hp <= full {
            return;
        }
        d.barred = d.hp < full + more || d.mends > 0;
        if d.barred {
            d.mends = 255; // the boards are spent
        }
        d.hp = full;
        self.note_door(at);
    }

    // It shakes under a blow that its beam took.
    pub fn shake_door(&mut self, at: DoorAt) {
        self.slots[at.slot].open[at.house].doors[at.n].jolt = JOLT_TIME;
    }

    // A blow on a shut door. True if it breaks it down.
    pub fn hit_door(&mut self, at: DoorAt, damage: f64) -> bool {
        let d = &mut self.slots[at.slot].open[at.house].doors[at.n];
        if d.hp <= 0.0 || d.open {
            return false;
        }
        d.hp -= damage;
        d.jolt = JOLT_TIME;
        let broken = d.hp <= 0.0;
        self.note_door(at);
        broken
    }

    // The player's blow on a door, shut or open, that takes `part` of the strength of an unbarred one. True if it breaks it down.
    pub fn hack_door(&mut self, at: DoorAt, part: f64) -> bool {
        let damage = self.doors.full * part;
        let d = &mut self.slots[at.slot].open[at.house].doors[at.n];
        if d.hp <= 0.0 {
            return false;
        }
        d.hp = if d.hp - damage < 1.0e-6 { 0.0 } else { d.hp - damage };
        d.jolt = JOLT_TIME;
        let broken = d.hp <= 0.0;
        self.note_door(at);
        broken
    }

    // Every door as it was made (a new life). A closed house that shows an open front door is built again.
    pub fn reset_doors(&mut self) {
        self.mend_walls();
        self.mend_furniture();
        self.blocks.clear();
        self.doors.list.clear();
        self.doors.forts.clear();
        for i in 0..self.slots.len() {
            if self.slots[i].live && self.slots[i].ajar > 0 {
                self.empty_slot(i);
            }
            for k in 0..self.slots[i].open.len() {
                self.slots[i].open[k].boards.clear();
                let doors = &mut self.slots[i].open[k].doors;
                for n in 0..doors.len() {
                    doors[n].open = false;
                    doors[n].swing = 0.0;
                    doors[n].jolt = 0.0;
                    doors[n].hp = self.doors.full;
                    doors[n].barred = false;
                    doors[n].mends = 0;
                }
            }
        }
    }

    pub fn door_hp(&self, at: DoorAt) -> f64 {
        self.slots[at.slot].open[at.house].doors[at.n].hp
    }

    pub fn door_barred(&self, at: DoorAt) -> bool {
        self.slots[at.slot].open[at.house].doors[at.n].barred
    }

    // The middle of a door, at the height of its sill.
    // The hole a door is in: its eight corners (x, y, height). None if there is no such door now.
    pub fn door_corners(&self, at: DoorAt) -> Option<[[f64; 3]; 8]> {
        let h = self.slots.get(at.slot)?.open.get(at.house)?;
        let b = hole(&h.cuts[h.doors.get(at.n)?.cut]);
        let mut out = [[0.0f64; 3]; 8];
        for k in 0..8 {
            let (x, y) = to_world(&h.spec, if k & 1 == 0 { b.a0 } else { b.a1 }, if k & 2 == 0 { b.f0 } else { b.f1 });
            out[k] = [x, y, if k & 4 == 0 { b.z0 } else { b.z1 }];
        }
        Some(out)
    }

    pub fn door_place(&self, at: DoorAt) -> (f64, f64, f64) {
        let h = &self.slots[at.slot].open[at.house];
        let b = hole(&h.cuts[h.doors[at.n].cut]);
        let (x, y) = to_world(&h.spec, (b.a0 + b.a1) * 0.5, (b.f0 + b.f1) * 0.5);
        (x, y, b.z0)
    }

    // The shut door that a walker of radius r at (x, y), feet at z, which wants to go along the unit vector (dx, dy), is up against: not
    // more than `touch` away and ahead (the cosine is at least `ahead`); the one whose middle is nearest.
    pub fn door_ahead(&self, x: f64, y: f64, z: f64, r: f64, dx: f64, dy: f64, touch: f64, ahead: f64) -> Option<DoorAt> {
        self.door_by(x, y, z, r, dx, dy, touch, ahead, false)
    }

    // The same of an open door whose leaf stands in the room: the one whose leaf it is up against.
    pub fn leaf_ahead(&self, x: f64, y: f64, z: f64, r: f64, dx: f64, dy: f64, touch: f64, ahead: f64) -> Option<DoorAt> {
        self.door_by(x, y, z, r, dx, dy, touch, ahead, true)
    }

    fn door_by(&self, x: f64, y: f64, z: f64, r: f64, dx: f64, dy: f64, touch: f64, ahead: f64, open: bool) -> Option<DoorAt> {
        let mut best = 1.0e12;
        let mut found = None;
        let cx0 = ((x - SPAN) / 1000.0).floor() as i32;
        let cx1 = ((x + SPAN) / 1000.0).floor() as i32;
        let cy0 = ((y - SPAN) / 1000.0).floor() as i32;
        let cy1 = ((y + SPAN) / 1000.0).floor() as i32;
        for cy in cy0..(cy1 + 1) {
            for cx in cx0..(cx1 + 1) {
                let i = match self.get(cx, cy) {
                    Some(i) => i,
                    None => continue,
                };
                for k in 0..self.slots[i].open.len() {
                    let h = &self.slots[i].open[k];
                    if (h.cx - x).abs() > h.reach || (h.cy - y).abs() > h.reach {
                        continue;
                    }
                    let (a, f) = to_local(&h.spec, x, y);
                    let da = -h.spec.fy * dx + h.spec.fx * dy;
                    let df = h.spec.fx * dx + h.spec.fy * dy;
                    for n in 0..h.doors.len() {
                        let b = match if open { h.open_leaf(n) } else { h.shut_block(n) } {
                            Some(b) => b,
                            None => continue,
                        };
                        if z + HEAD < b.z0 || z > b.z1 {
                            continue;
                        }
                        let ga = a.max(b.a0).min(b.a1) - a;
                        let gf = f.max(b.f0).min(b.f1) - f;
                        let gap = (ga * ga + gf * gf).sqrt();
                        if gap > r + touch || (gap > 1.0e-6 && (ga * da + gf * df) / gap < ahead) {
                            continue;
                        }
                        let ma = (b.a0 + b.a1) * 0.5 - a;
                        let mf = (b.f0 + b.f1) * 0.5 - f;
                        if ma * ma + mf * mf < best {
                            best = ma * ma + mf * mf;
                            found = Some(DoorAt { slot: i, house: k, n: n });
                        }
                    }
                }
            }
        }
        found
    }
}
