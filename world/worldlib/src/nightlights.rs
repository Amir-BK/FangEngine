// nightlights - what of the world gives light in the evening, for the richer look only (Pal::rich): which windows have somebody at home
// behind them, the rooms of an open house that go with those windows, and where the street lamps and porch lamps stand. All of it is
// marks and lists that mean nothing by day; how a marked thing shines is the shaders' business (fangvk's night_scene.glsl) and the light
// of the lamps is worldvk's (daylight.rs).

use fang::batch::Batch;
use crate::mats::{MAT_INDOOR, MAT_LIT};
use worldgen::hash::hash2;
use worldgen::houseplan::HousePlan;

use crate::housewalk::HouseWalk;
use crate::town::HouseSpec;

pub const LIT_SHARE: f64 = 0.4; // of the rooms, in the evening
const PORCH_SHARE: f64 = 0.7; // of the houses leave a lamp on by the door

// A lamp: (x, y) and height in game units, and its kind.
pub const LAMP_STREET: f64 = 0.0;
pub const LAMP_PORCH: f64 = 1.0;
pub type Lamp = [f64; 4];

// Is somebody at home in this part of the house? A house has four parts a storey (left or right, front or back), so that a closed house,
// which has no rooms, and the same house open, which has, light the same windows: (a, f) is a place in the house's own frame.
pub fn at_home(s: &HouseSpec, storey: usize, a: f64, f: f64) -> bool {
    if crate::sites::of_sites(s.civic) {
        return s.civic == crate::sites::CONTROL; // the tower's cab is lit by night, also seen from afar
    }
    if crate::barn::is(s.civic) || crate::wharf::is(s.civic) {
        return false; // nobody lives there
    }
    // (a shop's and a diner's front room has windows on both halves: there the front and the back are the only parts)
    let part = if crate::flats::is(s.civic) {
        // a block's by flat: a flat to each side of the stairwell, and the stairwell
        if (a - s.shift).abs() < crate::flats::hall_half(s) { 2 } else if a > s.shift { 1 } else { 0 }
    } else {
        (if a > s.shift && !crate::premises::is(s.civic) { 1 } else { 0 }) + (if f > s.front_b - s.d * 0.5 { 2 } else { 0 })
    };
    hash2(s.lcx.floor() as i32, s.lcy.floor() as i32, 700 + (storey as i32) * 4 + part) < LIT_SHARE
}

// Whether the porch lamp of the house whose door is at (x, y) is on.
pub fn porch_on(x: f64, y: f64) -> bool {
    hash2(x.floor() as i32, y.floor() as i32, 743) < PORCH_SHARE
}

// Marks the inside of an open house (the triangles of `b` from `first` on that are indoors) with MAT_LIT where a room has somebody at
// home. A room goes by the part of the house its first window (a front one if it has one) is in, so that what one sees through the window from the street is what
// the closed house shows there; a room without a window goes by its middle. (ox, oy) is the chunk's corner.
pub fn mark_rooms(b: &mut Batch, first: usize, h: &HouseWalk, plan: &HousePlan, ox: f64, oy: f64) {
    let s = &h.spec;
    let lit = lit_rooms(h, plan);
    let low = h.floor_z(0);
    for t in first..b.mats.len() {
        if b.mats[t] & MAT_INDOOR == 0 {
            continue;
        }
        // The middle of the triangle's longest edge: the two halves of a quad share it, so they never disagree. A step off it is
        // in the room the face is seen from.
        let p = b.positions[b.indices[t * 3] as usize];
        let q = b.positions[b.indices[t * 3 + 1] as usize];
        let r = b.positions[b.indices[t * 3 + 2] as usize];
        let (pq, qr, rp) = ((q - p).length_sq(), (r - q).length_sq(), (p - r).length_sq());
        let m = if pq >= qr && pq >= rp {
            (p + q) * 0.5
        } else if qr >= rp {
            (q + r) * 0.5
        } else {
            (r + p) * 0.5
        };
        let n = b.normals[t];
        let x = (m.x as f64) * 100.0 + (n.x as f64) * 8.0 + ox - s.lcx;
        let y = (m.z as f64) * 100.0 + (n.z as f64) * 8.0 + oy - s.lcy;
        let z = (m.y as f64) * 100.0 + (n.y as f64) * 8.0;
        let a = -s.fy * x + s.fx * y;
        let f = s.fx * x + s.fy * y;
        let k = s.storey_at(z - low + s.base + 2.0).min(lit.len() - 1);
        if lit_at(&lit, h, plan, k, a, f) {
            b.mats[t] |= MAT_LIT;
        }
    }
}

// Is the room at (a, f) of storey k one of the lit ones?
pub fn lit_at(lit: &Vec<Vec<bool>>, h: &HouseWalk, plan: &HousePlan, k: usize, a: f64, f: f64) -> bool {
    let room = plan.floors[k].room_at((a - h.a0) * (plan.cw as f64) / h.spec.w, (f - h.f0) * (plan.ch as f64) / h.spec.d, plan.cw, plan.ch);
    room >= 0 && (room as usize) < lit[k].len() && lit[k][room as usize]
}

// Which rooms have somebody at home, storey by storey.
pub fn lit_rooms(h: &HouseWalk, plan: &HousePlan) -> Vec<Vec<bool>> {
    let s = &h.spec;
    let cw = plan.cw as f64;
    let ch = plan.ch as f64;
    let mid_a = (h.a0 + h.a1) * 0.5;
    let mid_f = (h.f0 + h.f1) * 0.5;
    let mut lit: Vec<Vec<bool>> = Vec::new();
    for k in 0..h.storeys {
        let floor = &plan.floors[k];
        let mut rooms: Vec<bool> = Vec::new();
        let mut known: Vec<bool> = Vec::new();
        for r in 0..floor.rooms.len() {
            let x = floor.rooms[r].rects[0];
            let a = h.a0 + (x[0] + x[2] + 1.0) * 0.5 * s.w / cw;
            let f = h.f0 + (x[1] + x[3] + 1.0) * 0.5 * s.d / ch;
            rooms.push(at_home(s, k, a, f));
            known.push(false);
        }
        // the front windows (side 1) speak first: they are what the street sees
        for n in 0..h.cuts.len() * 2 {
            let c = h.cuts[n % h.cuts.len()];
            if c.floor != k || c.door || c.side < 0 || (c.side == 1) != (n < h.cuts.len()) {
                continue;
            }
            let along = (c.lo + c.hi) * 0.5;
            let across = (c.t0 + c.t1) * 0.5;
            let (a, f) = if c.along_i { (along, across) } else { (across, along) };
            // a step in from the wall, to ask which room's window it is
            let ia = if c.along_i { a } else { a + if a < mid_a { 30.0 } else { -30.0 } };
            let jf = if c.along_i { f + if f < mid_f { 30.0 } else { -30.0 } } else { f };
            let r = floor.room_at((ia - h.a0) * cw / s.w, (jf - h.f0) * ch / s.d, plan.cw, plan.ch);
            if r >= 0 && (r as usize) < rooms.len() && !known[r as usize] {
                rooms[r as usize] = at_home(s, k, a, f);
                known[r as usize] = true;
            }
        }
        lit.push(rooms);
    }
    lit
}
