// doorways - what the game for one (survive_doors.rs) and the shared step (walker.rs) both ask of the doors: which one is in front of somebody, whether
// one stands in it, and the way through it for who walks a little beside its middle.

use fang::math::{cos, sin};
use survival::door;

use crate::doors::{hole, DoorAt, DoorRecord};
use crate::housewalk::{to_local, to_world, Block, Cut, HATCH, HEAD, STEP_UP};
use crate::obstacle::Obstacle;
use crate::world::World;

pub const BODY: f64 = 12.0; // the player's radius
const UNDER: f64 = 100.0; // a trap door is reached from so far below it
const EYE: f64 = 40.0; // what one sees from, above the feet
const BODY_LESS: f64 = 0.25; // what the camera looks at goes before what the figure faces
const GUIDE_FROM: f64 = 150.0; // game units before a door within which the way is mended,
const GUIDE_BESIDE: f64 = 34.0; // for one who walks no farther beside the hole than this,
const GUIDE_CLEAR: f64 = 17.0; // until the frame is this far from the player's middle
const GUIDE_COS: f64 = 0.8; // and walks this straight at the wall
const GUIDE_PACE: f64 = 95.0; // sideways, units a second
const GUIDE_SLOWEST: f64 = 25.0;
const GUIDE_FASTEST: f64 = 500.0;
const LOOK_COST: f64 = 60.0; // of two doors in reach the one looked at goes first: game units for a quarter turn away from it
const STRUCK_FIRST: f64 = 45.0; // and one that is being beaten down before one that is not, by so much, if one looks that way at all
pub const AHEAD: f64 = 0.6; // the cosine of how far beside the view a thing may be that one bars, takes the bars off or jumps through

// What E would do to a door.
#[derive(Clone, Copy)]
pub struct DoorUse {
    pub at: DoorAt,
    pub open: bool,     // it stands open
    pub occupied: bool, // somebody is in the way of shutting it,
    pub own: bool,      // the player
    pub barred: bool,   // bars hold it: E takes them off
    pub front: bool,    // the front door of the house
    pub bare: bool,     // it is shut and may be barred
    pub ahead: bool,    // the camera looks at it, not only the figure, and it is not off to a side: else B leaves it alone
    pub hatch: bool,    // it is a trap door
    pub worn: bool,     // its bars were struck, and there are boards to mend them
}

// Is a disc of radius r at (a, f), feet at z, in the box?
pub fn stands_in(b: &Block, a: f64, f: f64, z: f64, r: f64) -> bool {
    let ea = a - a.max(b.a0).min(b.a1);
    let ef = f - f.max(b.f0).min(b.f1);
    ea * ea + ef * ef < r * r && z + HEAD > b.z0 && z < b.z1
}

// Is a door on the storey of who stands at z? A trap door is reached from the ladder under it, too.
fn level_with(c: &Cut, b: &Block, z: f64) -> bool {
    z + if c.side == HATCH { UNDER } else { HEAD } >= b.z0 && z <= b.z0 + HEAD
}

// Who looks for a door: where the feet are, which way the camera and the figure look, and the door that was struck just now.
pub struct Seeker {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub gaze: f32,
    pub yaw: f32,
    pub struck: Option<(f64, f64, f64)>,
}

impl Seeker {
    // How far in front something (dx, dy) and so `l` away is, a cosine: in front of the camera, or a little less so of the figure, which
    // does not turn round with the camera while it stands.
    pub fn facing(&self, dx: f64, dy: f64, l: f64) -> f64 {
        let look = -((sin(self.gaze) as f64) * dx + (cos(self.gaze) as f64) * dy) / l;
        let body = -((sin(self.yaw) as f64) * dx + (cos(self.yaw) as f64) * dy) / l;
        look.max(body - BODY_LESS)
    }

    // The door in front, if none of its score is better than `best` (less is better, as in survive_loot.rs). Who stands in it is for the caller to say.
    pub fn find(&self, world: &World, best: f64, near_by: &mut Vec<Obstacle>) -> Option<DoorUse> {
        let (px, py, pz) = (self.x, self.y, self.z);
        let mut near = 1.0e9;
        let mut found: Option<DoorUse> = None;
        let ccx = (px / 1000.0).floor() as i32;
        let ccy = (py / 1000.0).floor() as i32;
        for cy in (ccy - 1)..(ccy + 2) {
            for cx in (ccx - 1)..(ccx + 2) {
                let slot = match world.get(cx, cy) {
                    Some(i) => i,
                    None => continue,
                };
                for k in 0..world.slots[slot].open.len() {
                    let h = &world.slots[slot].open[k];
                    if (h.cx - px).abs() > h.reach || (h.cy - py).abs() > h.reach {
                        continue;
                    }
                    let (a, f) = to_local(&h.spec, px, py);
                    for n in 0..h.doors.len() {
                        let d = &h.doors[n];
                        let b = hole(&h.cuts[d.cut]);
                        let (mut ma, mf) = ((b.a0 + b.a1) * 0.5, (b.f0 + b.f1) * 0.5);
                        if h.spec.civic == crate::sites::HANGAR || crate::barn::is(h.spec.civic) && h.cuts[d.cut].front {
                            ma = a.max(b.a0 + 21.0).min(b.a1 - 21.0); // the big door is worked from anywhere before it
                        }
                        let whole = ((ma - a) * (ma - a) + (mf - f) * (mf - f)).sqrt();
                        if d.hp <= 0.0 || whole > door::REACH || !level_with(&h.cuts[d.cut], &b, pz) || (!d.open && b.has(a, f) && pz + STEP_UP > b.z0) {
                            continue;
                        }
                        let (qa, qf) = (a.max(b.a0).min(b.a1), f.max(b.f0).min(b.f1));
                        let gap = ((qa - a) * (qa - a) + (qf - f) * (qf - f)).sqrt();
                        let q = to_world(&h.spec, qa, qf);
                        let m = to_world(&h.spec, ma, mf);
                        let to_near = if gap < 1.0 { 1.0 } else { self.facing(q.0 - px, q.1 - py, gap) }; // in the doorway: whichever way
                        let to_mid = self.facing(m.0 - px, m.1 - py, whole.max(1.0));
                        let s = match score_of(gap, to_near.max(to_mid)) {
                            Some(s) => s,
                            None => continue,
                        };
                        let look = -((sin(self.gaze) as f64) * (m.0 - px) + (cos(self.gaze) as f64) * (m.1 - py)) / whole.max(1.0);
                        let struck = match self.struck {
                            Some(d) => (m.0 - d.0).abs() + (m.1 - d.1).abs() < 1.0 && (b.z0 - d.2).abs() < 1.0,
                            None => false,
                        };
                        // (from beside it the near post may be what one looks at)
                        let seen = if gap < 1.0 { 1.0 } else { look.max(-((sin(self.gaze) as f64) * (q.0 - px) + (cos(self.gaze) as f64) * (q.1 - py)) / gap) };
                        let barred = d.hp > world.doors.full;
                        let rank = s + LOOK_COST * (1.0 - look) - if struck && seen > 0.4 { STRUCK_FIRST } else { 0.0 };
                        // (bars do not come off a door beside the one that was meant)
                        if s >= best || rank >= near || (barred && seen < AHEAD) {
                            continue;
                        }
                        // a clear line, to a point a little on this side of it
                        let back = if gap > 6.0 { 3.0 / gap } else { 0.0 };
                        let to = [q.0 + (px - q.0) * back, q.1 + (py - q.1) * back, pz + EYE];
                        if world.sight_blocked([px, py, pz + EYE], to, near_by).is_some() {
                            continue;
                        }
                        near = rank;
                        found = Some(DoorUse { at: DoorAt { slot: slot, house: k, n: n }, open: d.open, occupied: false, own: false, front: h.cuts[d.cut].front, ahead: seen >= AHEAD, hatch: h.cuts[d.cut].side == HATCH, barred: barred, bare: !d.barred && h.cuts[d.cut].side != HATCH, worn: d.barred && !d.open && d.hp > 0.0 && d.hp < world.doors.full + door::BARS && d.mends < door::MENDS });
                    }
                }
            }
        }
        found
    }
}

// Does somebody of radius r, feet at (x, y, z), stand in the hole of a door?
pub fn in_door(world: &World, at: DoorAt, x: f64, y: f64, z: f64, r: f64) -> bool {
    let h = &world.slots[at.slot].open[at.house];
    let b = hole(&h.cuts[h.doors[at.n].cut]);
    let (a, f) = to_local(&h.spec, x, y);
    stands_in(&b, a, f, z, r)
}

// Who walks at a doorway a little beside its middle is led into it, past the posts of a porch and the frame: from (lx, ly) to (x, y) in `dt` seconds, and
// where to instead. None: as it is.
pub fn guide(world: &World, (lx, ly): (f64, f64), (x, y): (f64, f64), z: f64, dt: f64, near_by: &mut Vec<Obstacle>) -> Option<(f64, f64)> {
    let (vx, vy) = (x - lx, y - ly);
    let pace = (vx * vx + vy * vy).sqrt();
    if dt <= 0.0 || pace < GUIDE_SLOWEST * dt || pace > GUIDE_FASTEST * dt {
        return None;
    }
    let mut near = GUIDE_FROM;
    let mut to: Option<(f64, f64)> = None;
    let ccx = (x / 1000.0).floor() as i32;
    let ccy = (y / 1000.0).floor() as i32;
    for cy in (ccy - 1)..(ccy + 2) {
        for cx in (ccx - 1)..(ccx + 2) {
            let slot = match world.get(cx, cy) {
                Some(i) => i,
                None => continue,
            };
            for k in 0..world.slots[slot].open.len() {
                let h = &world.slots[slot].open[k];
                if (h.cx - x).abs() > h.reach + GUIDE_FROM || (h.cy - y).abs() > h.reach + GUIDE_FROM {
                    continue;
                }
                let (a, f) = to_local(&h.spec, x, y);
                let (a0, f0) = to_local(&h.spec, lx, ly);
                for n in 0..h.doors.len() {
                    let cut = &h.cuts[h.doors[n].cut];
                    let b = hole(cut);
                    if cut.side == HATCH || z + HEAD < b.z0 || z > b.z0 + 30.0 {
                        continue;
                    }
                    let (ma, mf) = ((b.a0 + b.a1) * 0.5, (b.f0 + b.f1) * 0.5);
                    // along the wall, and across it
                    let (off, across, toward, half) = if cut.along_i {
                        (a - ma, (f - mf).abs(), (f - f0) * (mf - f), (b.a1 - b.a0) * 0.5)
                    } else {
                        (f - mf, (a - ma).abs(), (a - a0) * (ma - a), (b.f1 - b.f0) * 0.5)
                    };
                    let free = (half - GUIDE_CLEAR).max(2.0);
                    if across >= near || across < 1.0 || toward < GUIDE_COS * pace * across || off.abs() <= free || off.abs() > half + GUIDE_BESIDE {
                        continue;
                    }
                    let step = (off.abs() - free).min(GUIDE_PACE * dt);
                    let step = if off > 0.0 { -step } else { step };
                    near = across;
                    to = Some(if cut.along_i { to_world(&h.spec, a + step, f) } else { to_world(&h.spec, a, f + step) });
                }
            }
        }
    }
    let (mut x, mut y) = to?;
    world.collide_circle(&mut x, &mut y, BODY, z, near_by);
    world.push_houses(&mut x, &mut y, BODY, z);
    Some((x, y))
}

// ---- doors by name, for a world shared with others: what is said of one has to outlive the chunks

// Its house's lot (the bits of that place's two numbers), and which one in the house it is.
#[derive(Clone, Copy, PartialEq)]
pub struct DoorName {
    pub lot_x: u64,
    pub lot_y: u64,
    pub n: u16,
}

// DoorLeft::state
pub const OPEN: u8 = 1;
pub const FRONT: u8 = 2;
pub const BARRED: u8 = 4;

// How a door was left, in whole numbers.
#[derive(Clone, Copy, PartialEq)]
pub struct DoorLeft {
    pub state: u8,
    pub points: u16,
    pub mends: u8,
}

const SLACK: f64 = 25.0; // the server grants so much more than a client's own reach: the figure has gone on since
const FAR: f64 = 4000000.0; // no lot is farther from the map's middle

impl DoorName {
    pub fn lot(&self) -> (f64, f64) {
        (f64::from_bits(self.lot_x), f64::from_bits(self.lot_y))
    }

    // The chunk of its lot; None if there can be no such lot.
    pub fn area(&self) -> Option<[i32; 2]> {
        let (x, y) = self.lot();
        if x.abs() < FAR && y.abs() < FAR {
            Some([(x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32])
        } else {
            None
        }
    }
}

impl World {
    pub fn door_name(&self, at: DoorAt) -> DoorName {
        let s = &self.slots[at.slot].open[at.house].spec;
        DoorName { lot_x: s.lcx.to_bits(), lot_y: s.lcy.to_bits(), n: at.n as u16 }
    }

    // Where it is now, if its house has its rooms.
    pub fn door_named(&self, name: &DoorName) -> Option<DoorAt> {
        let area = name.area()?;
        let (x, y) = name.lot();
        for dy in -1..2 {
            for dx in -1..2 {
                let slot = match self.get(area[0] + dx, area[1] + dy) {
                    Some(i) => i,
                    None => continue,
                };
                for k in 0..self.slots[slot].open.len() {
                    let h = &self.slots[slot].open[k];
                    if h.spec.lcx == x && h.spec.lcy == y && (name.n as usize) < h.doors.len() {
                        return Some(DoorAt { slot: slot, house: k, n: name.n as usize });
                    }
                }
            }
        }
        None
    }

    pub fn door_left(&self, at: DoorAt) -> DoorLeft {
        let h = &self.slots[at.slot].open[at.house];
        let d = &h.doors[at.n];
        let mut state = 0;
        if d.open {
            state |= OPEN;
        }
        if h.cuts[d.cut].front {
            state |= FRONT;
        }
        if d.barred {
            state |= BARRED;
        }
        DoorLeft { state: state, points: d.hp.max(0.0).min(60000.0).round() as u16, mends: d.mends }
    }

    // Shut, whole and mended by nobody: there is no more to say of it.
    pub fn is_as_made(&self, left: &DoorLeft) -> bool {
        left.state & !FRONT == 0 && left.points as f64 >= self.doors.full && left.mends == 0
    }

    // How a door is that is as it was made, front door or not.
    pub fn as_made(&self, left: &DoorLeft) -> DoorLeft {
        DoorLeft { state: left.state & FRONT, points: self.doors.full.max(0.0).min(60000.0).round() as u16, mends: 0 }
    }

    // It is so from now on, whether its house is there or not. One that is as it was made is not kept in the list.
    pub fn leave_door(&mut self, name: &DoorName, left: &DoorLeft) {
        let area = match name.area() {
            Some(a) => a,
            None => return,
        };
        let (x, y) = name.lot();
        let r = DoorRecord { lot_x: x, lot_y: y, n: name.n as usize, front: left.state & FRONT != 0, open: left.state & OPEN != 0, hp: left.points as f64, barred: left.state & BARRED != 0, mends: left.mends };
        match (self.doors.list.iter().position(|d| d.lot_x == x && d.lot_y == y && d.n == r.n), self.is_as_made(left)) {
            (Some(i), true) => {
                self.doors.list.swap_remove(i);
            }
            (Some(i), false) => self.doors.list[i] = r,
            (None, true) => {}
            (None, false) => self.doors.list.push(r),
        }
        if let Some(at) = self.door_named(name) {
            let d = &mut self.slots[at.slot].open[at.house].doors[at.n];
            d.open = r.open;
            d.hp = r.hp;
            d.barred = r.barred;
            d.mends = r.mends;
        } else if r.front && self.pictures {
            // a closed house shows its front door, too
            if let Some(i) = self.get(area[0], area[1]) {
                self.slots[i].stale = true;
            }
        }
    }

    // The middle of its hole, on the ground plan.
    pub fn door_middle(&self, at: DoorAt) -> (f64, f64) {
        let h = &self.slots[at.slot].open[at.house];
        let b = hole(&h.cuts[h.doors[at.n].cut]);
        to_world(&h.spec, (b.a0 + b.a1) * 0.5, (b.f0 + b.f1) * 0.5)
    }

    // May somebody with the feet at (x, y, z) work the door at `at`? It is whole, within reach, and nothing is between.
    pub fn reaches_door(&self, at: DoorAt, x: f64, y: f64, z: f64, near_by: &mut Vec<Obstacle>) -> bool {
        let h = &self.slots[at.slot].open[at.house];
        let d = &h.doors[at.n];
        let b = hole(&h.cuts[d.cut]);
        let (a, f) = to_local(&h.spec, x, y);
        let (mut ma, mf) = ((b.a0 + b.a1) * 0.5, (b.f0 + b.f1) * 0.5);
        if h.spec.civic == crate::sites::HANGAR || crate::barn::is(h.spec.civic) && h.cuts[d.cut].front {
            ma = a.max(b.a0 + 21.0).min(b.a1 - 21.0);
        }
        let whole = ((ma - a) * (ma - a) + (mf - f) * (mf - f)).sqrt();
        if d.hp <= 0.0 || whole > door::REACH + SLACK || !level_with(&h.cuts[d.cut], &b, z) {
            return false;
        }
        let (qa, qf) = (a.max(b.a0).min(b.a1), f.max(b.f0).min(b.f1));
        let gap = ((qa - a) * (qa - a) + (qf - f) * (qf - f)).sqrt();
        let q = to_world(&h.spec, qa, qf);
        let back = if gap > 6.0 { 3.0 / gap } else { 0.0 };
        self.sight_blocked([x, y, z + EYE], [q.0 + (x - q.0) * back, q.1 + (y - q.1) * back, z + EYE], near_by).is_none()
    }
}

pub(crate) const FACING: f64 = 0.4; // the cosine of how far to the side a thing may be and still be "in front"
const TURN_COST: f64 = 40.0; // so much farther counts a thing that far to the side as one ahead

// The score of something `d` away, `facing` the cosine of how far to the side it is (less is better); None if it is not in front.
pub fn score_of(d: f64, facing: f64) -> Option<f64> {
    if facing < FACING {
        None
    } else {
        Some(d + (1.0 - facing) * TURN_COST)
    }
}
