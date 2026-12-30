// survive_fortify - making a house fast (docs/design/player-building.md, tier 0): boards or a metal sheet over its windows, patches over
// the holes in its walls, a beam behind a door. As in crafting (survive_craft.rs) a piece is planned first, which costs nothing; then
// materials are brought to it; then it is hammered together while the key is held, which is heard. A piece snaps to an opening the house
// has: a window, a broken piece of a wall (breakwall.rs), a shut door, a doorway whose door was beaten down. The pieces are kept with what else became of the houses, in
// Doors::forts, and an open house has what they stop in HouseWalk::boards. Rules: survival::structure. Ours, not ZombieGame's.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_INDOOR, MAT_WOOD};
use fang::color::Color;
use fang::host::KEY_T;
use fang::math::{cos, sin, Vec3};
use survival::bag::Stack;
use survival::breaking;
use survival::building;
use survival::craft;
use survival::door;
use survival::item::ItemId;
use survival::senses::Mind;
use survival::framing;
use survival::structure::{self, Stage, BAR, MAX_PARTS, PATCH, PLANKS, PLATE};

use crate::breakwall::same;
use crate::digest::Mix;
use crate::doors::{hole, DoorAt, Doors};
use crate::doorways::{stands_in, AHEAD, BODY};
use crate::housewalk::{enter_box, to_local, to_world, Block, Cut, HouseWalk, HEAD, STEP_UP};
use crate::shapes::quad_pts;
use crate::survive::{Aim, EventKind, Step, Survival};
use crate::survive_foes::wall_radius;
use crate::survive_loot;
use crate::survive_raise;
use crate::town::{Frame, HouseSpec};
use crate::world::World;

pub const NEXT: u8 = 255; // what the key asks for: whatever comes next there
pub const EVENT: u8 = 100; // added to a piece's kind in the events it shares with crafting
const HIGH: f64 = 78.0; // an opening that begins higher than this over the feet is out of reach
pub(crate) const WIDE: f64 = 70.0; // no beam is long enough for a wider door
const UNDER: f64 = 3.0; // the crosshair is on an opening, or no farther than this beside it
const NOTICE: f64 = 3.0; // seconds
const TOLD_FROM: f64 = 400.0; // the screen tells of blows on a piece this near
const TOUCH: f64 = 8.0; // a zombie this near to a piece is up against it
const BURST: f64 = 260.0; // as in survive_doors.rs: when a hole is open again, those who hunt somebody this near it
const BURST_HUNT: f64 = 30.0; // still know for so many seconds where the player is
const SEEN_FROM: f64 = 3000.0;
const CYAN: Color = Color { r: 120, g: 215, b: 255 };
const AMBER: Color = Color { r: 255, g: 215, b: 110 };

// A piece, planned or standing.
#[derive(Clone, Copy)]
pub struct Fort {
    pub id: u32,
    pub lot_x: f64, // the house's lot, which names it
    pub lot_y: f64,
    pub kind: u8, // structure::*
    pub cut: Cut, // the opening it is on,
    pub low: bool, // and the face of the wall: the low one, across it, or the high one
    pub stage: u8, // how many of its stages stand
    pub hp: f64,   // what they still bear,
    pub whole: f64, // and bore when the last was put up
    pub planned: bool, // the next stage is planned,
    pub filled: [u16; MAX_PARTS], // this much was brought for it,
    pub progress: f64, // and so many seconds were worked on it
    pub on: bool,  // a bar's beam is in its brackets
    pub x: f64,    // the middle of the opening, on that face
    pub y: f64,
    pub z: f64,
}

impl Fort {
    pub fn next(&self) -> Stage {
        structure::stage(self.kind, self.stage)
    }

    pub fn fed(&self) -> bool {
        self.filled.iter().any(|n| *n > 0)
    }

    // Is all there that the next stage takes?
    pub fn ready(&self) -> bool {
        self.planned && structure::all_fed(&self.next(), &self.filled)
    }

    // Is there anything of it, but for the plan?
    pub fn counts(&self) -> bool {
        self.stage > 0 || self.fed()
    }

    fn of(&self, s: &HouseSpec) -> bool {
        self.lot_x == s.lcx && self.lot_y == s.lcy
    }

    // What of it comes back when its house comes down: the parts of the stages that were whole, splinters of a broken one, and what was only brought for
    // the next.
    pub fn comes_back(&self, made: &mut Vec<(ItemId, u16)>) {
        for n in 0..self.stage {
            let stage = structure::stage(self.kind, n);
            if n + 1 < self.stage || structure::whole_enough(self.kind, self.stage, self.hp) {
                for p in stage.parts.iter() {
                    made.push((p.item, p.count));
                }
            } else {
                for p in breaking::remains(stage.stuff, 1.0) {
                    made.push((p.0, p.1));
                }
            }
        }
        if self.planned {
            let next = self.next();
            for n in 0..next.parts.len() {
                made.push((next.parts[n].item, self.filled[n]));
            }
        }
    }

    // Does it bar a door just now?
    fn bars(&self) -> bool {
        self.kind == BAR && self.stage > 0 && self.on
    }
}

// What a piece stops in an open house.
#[derive(Clone, Copy)]
pub struct Board {
    pub b: Block,
    pub body: bool,  // walkers (a window stops them anyhow),
    pub sight: bool, // sight and bullets,
    pub lens: bool,  // and the camera
    pub floor: f64,  // the floor of its opening
}

// How high the feet of somebody are who goes in there: from the ground outside one steps up to the floor, and the head goes with one.
fn feet(z: f64, floor: f64) -> f64 {
    if z > floor - STEP_UP { z.max(floor) } else { z }
}

impl Board {
    // Does it stop somebody whose feet are at z?
    pub fn stops(&self, z: f64) -> bool {
        let at = feet(z, self.floor);
        self.body && at + HEAD > self.b.z0 && at + STEP_UP < self.b.z1
    }
}

impl HouseWalk {
    // What the pieces on this house stop, from the book.
    pub fn fit_boards(&mut self, doors: &Doors) {
        self.boards.clear();
        for n in 0..doors.forts.len() {
            let f = &doors.forts[n];
            if f.stage == 0 || f.kind == BAR || !f.of(&self.spec) {
                continue;
            }
            let all = hole(&f.cut);
            let shut = structure::blocks_sight(f.kind, f.stage);
            let floor = self.floor_z(f.cut.floor);
            if f.kind == PATCH || shut {
                self.boards.push(Board { b: all, body: f.kind == PATCH, sight: shut, lens: true, floor: floor });
                continue;
            }
            for k in 0..f.stage {
                let quarter = (all.z1 - all.z0) * 0.25;
                let z = all.z0 + quarter * (structure::plank_at(k) as f64);
                self.boards.push(Board { b: Block::new(all.a0, all.a1, all.f0, all.f1, z, z + quarter), body: false, sight: true, lens: false, floor: floor });
            }
        }
    }
}

// An opening before the player.
#[derive(Clone, Copy)]
pub struct Opening {
    pub slot: usize,
    pub house: usize,
    pub kind: u8, // PLANKS: a window, for boards or a sheet; PATCH; BAR
    pub cut: Cut,
    pub low: bool,
    pub at: [f64; 3], // its middle, on the face the player is before
    pub miss: f64,    // how far beside it the crosshair is; 0: on it
    rank: f64,
}

// What the player is doing at a piece.
#[derive(Clone, Copy)]
pub struct Work {
    pub id: u32,
    pub key: u8, // the key that has to be held on: 1 E, 2 B, 0 none
    pub down: bool, // taking its last stage down, not putting one up
    pub done: f64, // seconds of that
}

pub struct Fortify {
    pub work: Option<Work>,
    pub spot: Option<Opening>, // the opening before the player,
    pub target: Option<Fort>,  // the piece on it, as it was at the end of the step,
    pub first: bool,           // which is under the crosshair: E is for it and not for a door beside it
    pub wants: bool,           // and could be fed or put up right now
    pub bar: Option<Fort>,     // the bar of the door that E would work,
    pub bar_wants: bool,       // the same of it
    pub bar_side: bool,        // and the player is on its side of the door
    pub offers: [bool; 4],     // with the bag open: is there an opening in reach for each kind?
    pub notice: &'static str,
    pub notice_left: f64,
    pub bashes: Vec<(u32, f64)>, // the blows of zombies on pieces in this step, and their damage
    pub born: Option<u32>,       // World::wiped when this life began: what was built is of that world
    pending: Option<u8>,
}

impl Fortify {
    pub fn new() -> Fortify {
        Fortify { work: None, spot: None, target: None, first: false, wants: false, bar: None, bar_wants: false, bar_side: false, offers: [false; 4], notice: "", notice_left: 0.0, bashes: Vec::new(), born: None, pending: None }
    }

    // Plans a piece of this kind (NEXT: what comes next) at the opening before the player, or takes the plan back, in the next step.
    pub fn ask(&mut self, kind: u8) {
        self.pending = Some(kind);
    }

    fn rest(&mut self) {
        self.work = None;
        self.spot = None;
        self.target = None;
        self.first = false;
        self.wants = false;
        self.bar = None;
        self.bar_wants = false;
        self.bar_side = false;
        self.offers = [false; 4];
        self.pending = None;
    }
}

pub fn mix(list: &Vec<Fort>, m: &mut Mix) {
    for f in list.iter() {
        m.long(f.lot_x);
        m.long(f.lot_y);
        m.int(f.kind as i64);
        m.long(f.cut.lo);
        m.long(f.cut.z0);
        m.flag(f.low);
        m.int(f.stage as i64);
        m.long(f.hp);
        m.flag(f.planned);
        for k in 0..MAX_PARTS {
            m.int(f.filled[k] as i64);
        }
        m.long(f.progress);
        m.flag(f.on);
    }
}

fn apart(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    ((ax - bx) * (ax - bx) + (ay - by) * (ay - by)).sqrt()
}

// What the screen calls it when it is struck.
fn told_name(f: &Fort) -> &'static str {
    match f.kind {
        PLANKS => "the boards",
        PLATE => "the window plate",
        PATCH if f.cut.door => "the boarded doorway",
        PATCH => "the wall patch",
        _ => "the door's beam",
    }
}

impl World {
    pub fn fort(&self, id: u32) -> Option<usize> {
        self.doors.forts.iter().position(|f| f.id == id)
    }

    // The open house a piece is on.
    fn fort_house(&self, f: &Fort) -> Option<(usize, usize)> {
        let (cx, cy) = ((f.lot_x / 1000.0).floor() as i32, (f.lot_y / 1000.0).floor() as i32);
        for dy in -1..2 {
            for dx in -1..2 {
                if let Some(i) = self.get(cx + dx, cy + dy) {
                    for k in 0..self.slots[i].open.len() {
                        if f.of(&self.slots[i].open[k].spec) {
                            return Some((i, k));
                        }
                    }
                }
            }
        }
        None
    }

    // The piece on an opening. A window has one on each face; a hole and a door have one.
    fn fort_on(&self, o: &Opening) -> Option<usize> {
        let s = &self.slots[o.slot].open[o.house].spec;
        for n in 0..self.doors.forts.len() {
            let f = &self.doors.forts[n];
            let window = f.kind == PLANKS || f.kind == PLATE;
            if (if window { PLANKS } else { f.kind }) == o.kind && f.of(s) && same(&f.cut, &o.cut) && (!window || f.low == o.low) {
                return Some(n);
            }
        }
        None
    }

    // Is there a piece on this window, on either face? Nobody goes out through it then.
    pub fn boarded(&self, s: &HouseSpec, c: &Cut) -> bool {
        self.doors.forts.iter().any(|f| f.kind != BAR && f.of(s) && same(&f.cut, c))
    }

    // The house of this lot stops what its pieces stop now.
    fn fit_forts(&mut self, lot_x: f64, lot_y: f64) {
        for idx in 0..self.open_slots.len() {
            let i = self.open_slots[idx];
            for k in 0..self.slots[i].open.len() {
                let h = &mut self.slots[i].open[k];
                if h.spec.lcx == lot_x && h.spec.lcy == lot_y {
                    h.fit_boards(&self.doors);
                }
            }
        }
    }

    // Puts a piece into the book; it gets a number of its own. False: there are as many as a world takes.
    pub fn add_fort(&mut self, f: Fort) -> bool {
        if self.doors.forts.len() >= structure::MOST {
            return false;
        }
        let mut id = 1;
        for g in self.doors.forts.iter() {
            id = id.max(g.id + 1);
        }
        let mut f = f;
        f.id = id;
        self.doors.forts.push(f);
        self.fit_forts(f.lot_x, f.lot_y);
        true
    }

    pub fn drop_fort(&mut self, i: usize) -> Fort {
        let f = self.doors.forts.remove(i);
        self.fit_forts(f.lot_x, f.lot_y);
        f
    }

    // The beam that holds a door shut now.
    pub fn beam_at(&self, at: DoorAt) -> Option<usize> {
        self.bar_at(at).filter(|i| self.doors.forts[*i].bars())
    }

    fn bar_at(&self, at: DoorAt) -> Option<usize> {
        let h = &self.slots[at.slot].open[at.house];
        let c = &h.cuts[h.doors[at.n].cut];
        self.doors.forts.iter().position(|f| f.kind == BAR && f.of(&h.spec) && same(&f.cut, c))
    }

    // What a door bears with its bars and its beam, and what it would if none of that had been struck.
    pub fn door_holds(&self, at: DoorAt) -> (f64, f64) {
        let mut left = self.door_hp(at).max(0.0);
        let mut whole = self.doors.full + if self.door_barred(at) { door::BARS } else { 0.0 };
        if let Some(i) = self.beam_at(at) {
            left += self.doors.forts[i].hp;
            whole += self.doors.forts[i].whole;
        }
        (left, whole)
    }

    // The piece that a walker of radius r at (x, y), feet at z, which wants to go along the unit vector (dx, dy), is up against: a patch
    // in its way, or a window that is boarded up.
    pub fn fort_ahead(&self, x: f64, y: f64, z: f64, r: f64, dx: f64, dy: f64) -> Option<u32> {
        let mut near = 1.0e12;
        let mut found = None;
        for f in self.doors.forts.iter() {
            if f.stage == 0 || f.kind == BAR || (f.x - x).abs() > 200.0 || (f.y - y).abs() > 200.0 {
                continue;
            }
            let (slot, house) = match self.fort_house(f) {
                Some(v) => v,
                None => continue,
            };
            let s = &self.slots[slot].open[house].spec;
            let b = hole(&f.cut);
            if feet(z, self.slots[slot].open[house].floor_z(f.cut.floor)) + HEAD < b.z0 || z > b.z1 {
                continue;
            }
            let (a, q) = to_local(s, x, y);
            let (da, dq) = (-s.fy * dx + s.fx * dy, s.fx * dx + s.fy * dy);
            let (ga, gq) = (a.max(b.a0).min(b.a1) - a, q.max(b.f0).min(b.f1) - q);
            let gap = (ga * ga + gq * gq).sqrt();
            if gap > r + TOUCH || (gap > 1.0e-6 && (ga * da + gq * dq) / gap < door::BASH_AHEAD) {
                continue;
            }
            // (of the two faces of a window the one it is before)
            let d = apart(x, y, f.x, f.y);
            if d < near {
                near = d;
                found = Some(f.id);
            }
        }
        found
    }

    // The first piece on the line from a to b, and how far along it is.
    pub fn fort_met(&self, a: [f64; 3], b: [f64; 3]) -> Option<(f64, usize)> {
        let mut best: Option<(f64, f64, usize)> = None;
        for n in 0..self.doors.forts.len() {
            let f = &self.doors.forts[n];
            if f.stage == 0 || f.kind == BAR || (f.x - a[0]).abs() > 300.0 || (f.y - a[1]).abs() > 300.0 {
                continue;
            }
            let (slot, house) = match self.fort_house(f) {
                Some(v) => v,
                None => continue,
            };
            let s = &self.slots[slot].open[house].spec;
            let (pa, pf) = to_local(s, a[0], a[1]);
            let (qa, qf) = to_local(s, b[0], b[1]);
            // (a little before the frame of a window, so that its boards are struck first)
            let t = enter_box([pa, pf, a[2]], [qa, qf, b[2]], &hole(&f.cut), if f.kind == PATCH { 0.0 } else { 1.0 });
            let d = apart(a[0], a[1], f.x, f.y);
            if t <= 1.0 && best.map(|m| t < m.0 - 1.0e-9 || (t < m.0 + 1.0e-9 && d < m.1)).unwrap_or(true) {
                best = Some((t, d, n));
            }
        }
        best.map(|m| (m.0, m.2))
    }

    // Before a piece, on the floor or the ground on its side of the wall.
    fn fort_foot(&self, f: &Fort) -> (f64, f64, f64) {
        let (x, y) = match self.fort_house(f) {
            Some((i, k)) => {
                let v = if f.low { f.cut.t0 - 14.0 } else { f.cut.t1 + 14.0 };
                let u = (f.cut.lo + f.cut.hi) * 0.5;
                let s = &self.slots[i].open[k].spec;
                if f.cut.along_i { to_world(s, u, v) } else { to_world(s, v, u) }
            }
            None => (f.x, f.y),
        };
        (x, y, self.stand(x, y, f.z))
    }

    // Is the opening of this piece gone: the window broken, or the door?
    fn fort_loose(&self, f: &Fort) -> bool {
        if f.kind == PLANKS || f.kind == PLATE {
            return self.doors.holes_for(f.lot_x, f.lot_y).iter().any(|&(_k, idx)| {
                let h = &self.doors.holes[idx];
                h.left <= 0.0 && same(&h.cut, &f.cut)
            });
        }
        if f.kind != BAR {
            return false;
        }
        match self.fort_house(f) {
            Some((i, k)) => {
                let h = &self.slots[i].open[k];
                h.doors.iter().any(|d| d.hp <= 0.0 && same(&h.cuts[d.cut], &f.cut))
            }
            None => false,
        }
    }
}

impl Survival {
    pub fn fort_say(&mut self, what: &'static str) {
        self.fort.notice = what;
        self.fort.notice_left = NOTICE;
    }

    // The key of it, before the step's others: where the mode has no cubes, T is the plan's.
    pub fn fort_keys(&mut self, pressed: u64, able: bool) {
        if able && !self.dead && self.mode.blueprint_build && !self.mode.voxel_build && !self.ui_open() && !self.raise.ended && pressed & KEY_T != 0 {
            // a piece of one's own house that is looked at goes before an opening; and where there is neither, a house is begun
            if self.raise_offers() {
                self.fort.ask(survive_raise::PIECE);
            } else if self.fort.spot.is_some() {
                self.fort.ask(NEXT);
            } else {
                self.raise_begin(self.raise.kind);
            }
        }
    }

    // The opening before the player that is looked at; `want`: one that a piece of this kind goes on.
    pub fn fort_seek(&mut self, world: &World, aim: &Aim, want: u8) -> Option<Opening> {
        let want = if want == PLATE { PLANKS } else { want };
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let (gx, gy) = (-(sin(self.gaze) as f64), -(cos(self.gaze) as f64));
        let mut best: Option<Opening> = None;
        if !world.doors.worked {
            return None;
        }
        let (ccx, ccy) = ((px / 1000.0).floor() as i32, (py / 1000.0).floor() as i32);
        for dy in -1..2 {
            for dx in -1..2 {
                let slot = match world.get(ccx + dx, ccy + dy) {
                    Some(i) => i,
                    None => continue,
                };
                for k in 0..world.slots[slot].open.len() {
                    let h = &world.slots[slot].open[k];
                    if (h.cx - px).abs() > h.reach || (h.cy - py).abs() > h.reach {
                        continue;
                    }
                    let (a, f) = to_local(&h.spec, px, py);
                    let e = to_local(&h.spec, aim.eye[0], aim.eye[1]);
                    let look = (-h.spec.fy * aim.look[0] + h.spec.fx * aim.look[1], h.spec.fx * aim.look[0] + h.spec.fy * aim.look[1]);
                    for n in 0..(h.cuts.len() + h.holes.len()) {
                        let c = if n < h.cuts.len() { h.cuts[n] } else { h.holes[n - h.cuts.len()] };
                        if c.side == crate::housewalk::HATCH {
                            continue;
                        }
                        let kind = if n >= h.cuts.len() {
                            PATCH
                        } else if !c.door {
                            PLANKS
                        } else if h.doors.iter().any(|q| q.cut == n && q.hp <= 0.0) {
                            PATCH // (a doorway without its door is closed as a hole is)
                        } else {
                            BAR
                        };
                        let (u, v) = if c.along_i { (a, f) } else { (f, a) };
                        let low = v < (c.t0 + c.t1) * 0.5;
                        let face = if low { c.t0 } else { c.t1 };
                        let d = if low { c.t0 - v } else { v - c.t1 };
                        if (want != NEXT && want != kind) || d < 0.0 || d > structure::REACH || u < c.lo - structure::SIDE || u > c.hi + structure::SIDE || c.z0 - pz > HIGH || c.z1 < pz + 4.0 {
                            continue;
                        }
                        if kind == PLANKS && (c.side < 0 || h.window_gone(&c)) || (kind == PATCH && c.door && c.hi - c.lo > WIDE) {
                            continue;
                        }
                        if kind == BAR {
                            // from inside only; a door between rooms from either side
                            let slides = h.spec.civic == crate::sites::HANGAR || (crate::barn::is(h.spec.civic) && c.front);
                            let shut = h.doors.iter().any(|q| q.cut == n && !q.open && q.hp > 0.0);
                            let out = (c.side == 0 || c.side == 2) == low;
                            if !shut || slides || c.hi - c.lo > WIDE || (c.side >= 0 && out) {
                                continue;
                            }
                        }
                        let q = u.max(c.lo).min(c.hi);
                        let near = if c.along_i { to_world(&h.spec, q, face) } else { to_world(&h.spec, face, q) };
                        let (wx, wy) = (near.0 - px, near.1 - py);
                        let far = (wx * wx + wy * wy).sqrt();
                        if far > 1.0 && (wx * gx + wy * gy) / far < AHEAD {
                            continue;
                        }
                        // where the crosshair meets the wall
                        let (eu, ev, lu, lv) = if c.along_i { (e.0, e.1, look.0, look.1) } else { (e.1, e.0, look.1, look.0) };
                        let mut miss = 150.0;
                        if (face - ev) * lv > 1.0e-6 {
                            let t = (face - ev) / lv;
                            let (mu, mz) = (eu + lu * t, aim.eye[2] + aim.look[2] * t);
                            let (ou, oz) = (mu - mu.max(c.lo).min(c.hi), mz - mz.max(c.z0).min(c.z1));
                            miss = (ou * ou + oz * oz).sqrt().min(miss);
                        }
                        let rank = miss + d * 0.2;
                        if best.map(|b| rank >= b.rank).unwrap_or(false) {
                            continue;
                        }
                        // nothing between, to a point a little on this side of it
                        let eye = [px, py, pz + 40.0];
                        let back = if far > 6.0 { 3.0 / far } else { 0.0 };
                        let to = [near.0 - wx * back, near.1 - wy * back, eye[2].max(c.z0 + 2.0).min(c.z1 - 2.0)];
                        if world.sight_blocked(eye, to, &mut self.scratch).is_some() {
                            continue;
                        }
                        let mid = (c.lo + c.hi) * 0.5;
                        let p = if c.along_i { to_world(&h.spec, mid, face) } else { to_world(&h.spec, face, mid) };
                        best = Some(Opening { slot: slot, house: k, kind: kind, cut: c, low: low, at: [p.0, p.1, (c.z0 + c.z1) * 0.5], miss: miss, rank: rank });
                    }
                }
            }
        }
        best
    }

    // Plans what was asked for at the opening before the player, or takes the plan there back.
    pub fn fort_plan(&mut self, world: &mut World, aim: &Aim, want: u8) {
        if !self.mode.blueprint_build {
            return;
        }
        let o = match self.fort_seek(world, aim, want) {
            Some(o) => o,
            None => {
                self.fort_say(match want {
                    PLANKS | PLATE => "Stand before a window",
                    PATCH => "Stand before a hole in a wall, or where a door was",
                    BAR => "Stand inside, before a shut door",
                    _ => "No window, hole or door here",
                });
                return;
            }
        };
        let i = match world.fort_on(&o) {
            Some(i) => i,
            None => {
                self.fort_new(world, &o, if want == NEXT { o.kind } else { want });
                return;
            }
        };
        let f = world.doors.forts[i];
        let other = want != NEXT && want != f.kind;
        if f.planned {
            if f.stage == 0 && f.kind == PLANKS && want == NEXT && !f.fed() {
                // boards, then a sheet of metal, then nothing
                self.fort_cancel(world, f.id);
                self.fort_new(world, &o, PLATE);
                return;
            }
            self.fort_cancel(world, f.id);
            if other && f.stage == 0 {
                self.fort_new(world, &o, want);
            }
        } else if other {
            self.fort_say("Take down what is there first");
        } else if f.stage < structure::stages(f.kind) {
            world.doors.forts[i].planned = true;
            self.event(EventKind::CraftPlaced, f.x, f.y, f.z, (EVENT + f.kind) as f64);
        } else {
            self.fort_say("No more goes on there");
        }
    }

    fn fort_new(&mut self, world: &mut World, o: &Opening, kind: u8) {
        let s = world.slots[o.slot].open[o.house].spec;
        let f = Fort { id: 0, lot_x: s.lcx, lot_y: s.lcy, kind: kind, cut: o.cut, low: o.low, stage: 0, hp: 0.0, whole: 0.0, planned: true, filled: [0; MAX_PARTS], progress: 0.0, on: false, x: o.at[0], y: o.at[1], z: o.at[2] };
        if world.add_fort(f) {
            self.event(EventKind::CraftPlaced, f.x, f.y, f.z, (EVENT + kind) as f64);
        } else {
            self.fort_say("No more pieces in this world");
        }
    }

    // Takes the plan of a piece back, with all that was brought for it. What stands of it stays.
    pub fn fort_cancel(&mut self, world: &mut World, id: u32) -> bool {
        let i = match world.fort(id) {
            Some(i) => i,
            None => return false,
        };
        let f = world.doors.forts[i];
        if !f.planned {
            return false;
        }
        let s = f.next();
        world.doors.forts[i].planned = false;
        world.doors.forts[i].filled = [0; MAX_PARTS];
        world.doors.forts[i].progress = 0.0;
        if f.stage == 0 {
            let _ = world.drop_fort(i);
        }
        if self.fort.work.map(|w| w.id == id).unwrap_or(false) {
            self.fort.work = None;
        }
        for k in 0..MAX_PARTS {
            self.fort_give(s.parts[k].item, f.filled[k]);
        }
        self.event(EventKind::CraftRefund, f.x, f.y, f.z, (EVENT + f.kind) as f64);
        true
    }

    // So many of a thing into the bag; what does not go in lies at the player's feet.
    pub(crate) fn fort_give(&mut self, id: ItemId, count: u16) {
        if count == 0 {
            return;
        }
        let got = self.bag.add(id, count);
        if got < count {
            let (x, y, z) = (self.player.x, self.player.y, self.player.z);
            self.drop_stack(Stack { item: id, count: count - got }, x, y, z);
            self.fort_say("Your pack is full: the rest lies at your feet");
        }
    }

    // What lies loose near a piece can be used without picking it up. Which thing on the ground is one of these?
    pub(crate) fn fort_lying(&self, x: f64, y: f64, id: ItemId) -> Option<usize> {
        for n in 0..self.loot.ground.len() {
            let g = &self.loot.ground[n];
            if g.stack.item == id && g.cargo.is_empty() && (g.z - self.player.z).abs() < 45.0 && apart(g.x, g.y, x, y) < craft::LOOSE_PULL {
                return Some(n);
            }
        }
        None
    }

    // Could something be brought to it now?
    fn fort_feeds(&self, f: &Fort) -> bool {
        let s = f.next();
        f.planned && (0..MAX_PARTS).any(|k| structure::missing(&s, &f.filled, k) > 0 && (self.bag.count(s.parts[k].item) > 0 || self.fort_lying(f.x, f.y, s.parts[k].item).is_some()))
    }

    // So many of a thing are in the bag, or lie loose near (x, y).
    fn fort_at_hand(&self, x: f64, y: f64, id: ItemId) -> u32 {
        let mut have = self.bag.count(id);
        for g in self.loot.ground.iter() {
            if g.stack.item == id && g.cargo.is_empty() && (g.z - self.player.z).abs() < 45.0 && apart(g.x, g.y, x, y) < craft::LOOSE_PULL {
                have += g.stack.count as u32;
            }
        }
        have
    }

    // Is there enough at hand for the whole next stage?
    fn fort_affords(&self, f: &Fort) -> bool {
        let s = f.next();
        (0..MAX_PARTS).all(|k| self.fort_at_hand(f.x, f.y, s.parts[k].item) >= s.parts[k].count as u32)
    }

    // Takes as many as `need` of a thing for something at (x, y): from the bag, then of what lies near it. How many that were.
    pub(crate) fn fort_fetch(&mut self, what: ItemId, need: u16, x: f64, y: f64) -> u16 {
        if need == 0 {
            return 0;
        }
        let before = self.bag.hand().map(|e| e.item);
        let mut came = self.bag.spend(what, need as u32) as u16;
        self.hand_changed(before);
        while came < need {
            let n = match self.fort_lying(x, y, what) {
                Some(n) => n,
                None => break,
            };
            let g = &mut self.loot.ground[n];
            let part = g.stack.count.min(need - came);
            came += part;
            if part == g.stack.count {
                self.loot.ground.remove(n);
            } else {
                g.stack.count -= part;
            }
        }
        came
    }

    // Brings what is at hand to the plan of a piece, from the bag first, then what lies near it. How many things that were.
    pub fn fort_feed(&mut self, world: &mut World, id: u32) -> u32 {
        let i = match world.fort(id) {
            Some(i) => i,
            None => return 0,
        };
        if !world.doors.forts[i].planned {
            return 0;
        }
        let s = world.doors.forts[i].next();
        let mut brought = 0u32;
        for k in 0..MAX_PARTS {
            let what = s.parts[k].item;
            let need = structure::missing(&s, &world.doors.forts[i].filled, k);
            let came = self.fort_fetch(what, need, world.doors.forts[i].x, world.doors.forts[i].y);
            if came > 0 {
                world.doors.forts[i].filled[k] += came;
                brought += came as u32;
                let f = world.doors.forts[i];
                self.event(EventKind::CraftPart, f.x, f.y, f.z, what as f64);
            }
        }
        brought
    }

    // The key at a piece whose next stage is planned: brings what is at hand, and once all is there the work begins, for as long as the
    // key is held. False: there was nothing to do.
    fn fort_press(&mut self, world: &mut World, id: u32, key: u8) -> bool {
        let came = self.fort_feed(world, id);
        let i = match world.fort(id) {
            Some(i) => i,
            None => return false,
        };
        if world.doors.forts[i].ready() {
            self.fort.work = Some(Work { id: id, key: key, down: false, done: 0.0 });
            return true;
        }
        came > 0
    }

    // E, if the piece before the player can be fed or put up. True if that was what E was for.
    pub fn fort_use(&mut self, world: &mut World) -> bool {
        match self.fort.target {
            Some(f) if self.fort.wants => self.fort_press(world, f.id, 1),
            _ => false,
        }
    }

    // E where it is for nothing else: the last stage comes down while it is held.
    pub fn fort_undo(&mut self) {
        if let Some(f) = self.fort.target {
            if f.planned {
                self.fort_say("Something is missing for it");
            } else if f.stage > 0 && f.kind != BAR {
                self.fort.work = Some(Work { id: f.id, key: 1, down: true, done: 0.0 });
            }
        }
    }

    // B where a door was: plans what comes next there, brings it, and puts it up for as long as it is held.
    fn fort_board_up(&mut self, world: &mut World, aim: &Aim) -> bool {
        if self.fort_doorway_prompt().is_none() {
            return false;
        }
        let o = match self.fort_seek(world, aim, PATCH).filter(|o| o.cut.door) {
            Some(o) => o,
            None => return false,
        };
        if world.fort_on(&o).is_none() {
            self.fort_new(world, &o, PATCH);
        }
        if let Some(i) = world.fort_on(&o) {
            world.doors.forts[i].planned = true;
            let id = world.doors.forts[i].id;
            let _ = self.fort_press(world, id, 2);
        }
        true
    }

    // B at a door that has a bar, or a plan of one, or where a door was. True if that was what B was for.
    pub fn fort_bar_key(&mut self, world: &mut World, aim: &Aim) -> bool {
        let f = match self.fort.bar {
            Some(f) if self.fort.bar_side && self.barring.is_none() && !self.ui_open() && self.loot.search.is_none() => f,
            _ => return self.fort_board_up(world, aim),
        };
        let i = match world.fort(f.id) {
            Some(i) => i,
            None => return false,
        };
        if f.stage > 0 && !f.on {
            world.doors.forts[i].on = true;
            self.event(EventKind::Barred, f.x, f.y, f.z, 2.0);
            self.loud(building::HEARD);
            return true;
        }
        if f.planned {
            if self.fort_press(world, f.id, 2) {
                return true;
            }
            if f.stage > 0 {
                self.fort_say("Something is missing for it");
            }
            return f.stage > 0;
        }
        self.fort.work = Some(Work { id: f.id, key: 2, down: true, done: 0.0 });
        true
    }

    // E at a door that a beam holds. True if the door does not open now.
    pub fn fort_lift(&mut self, world: &mut World, at: DoorAt) -> bool {
        let i = match world.beam_at(at) {
            Some(i) => i,
            None => return false,
        };
        let f = world.doors.forts[i];
        if self.before(world, &f) {
            world.doors.forts[i].on = false;
            self.event(EventKind::Barred, f.x, f.y, f.z, 0.0);
        } else {
            self.fort_say("Barred from the other side");
        }
        true
    }

    // Is the player on the side of the wall a piece is on?
    fn before(&self, world: &World, f: &Fort) -> bool {
        match world.fort_house(f) {
            Some((i, k)) => {
                let (a, q) = to_local(&world.slots[i].open[k].spec, self.player.x, self.player.y);
                let v = if f.cut.along_i { q } else { a };
                (v < (f.cut.t0 + f.cut.t1) * 0.5) == f.low
            }
            None => false,
        }
    }

    // Runs once a step, after the hands have done all else. `able`: on foot, with the hands free. `held`: B is down.
    pub fn fort_step(&mut self, s: &Step, world: &mut World, able: bool, held: bool) {
        self.fort.notice_left = (self.fort.notice_left - s.dt).max(0.0);
        if self.fort.born.is_none() {
            self.fort.born = Some(world.wiped);
        }
        if !able || self.dead || self.leap.is_some() {
            self.fort.rest();
            return;
        }
        if let Some(want) = self.fort.pending.take() {
            if want == survive_raise::PIECE {
                let _ = self.raise_key(world);
            } else if want >= survive_raise::ASK && want != NEXT {
                if self.mode.blueprint_build {
                    self.raise_begin(want - survive_raise::ASK);
                }
            } else if (want != PLANKS && want != PLATE) || self.fort_seek(world, &s.aim, want).is_some() || !self.raise_cover(world, want == PLATE) {
                self.fort_plan(world, &s.aim, want);
            }
        }
        self.fort_work(s, world, held);
        self.fort.offers = [false; 4];
        if !self.mode.blueprint_build && world.doors.forts.is_empty() {
            return;
        }
        // what is before the player now, for the keys of the next step and for the screen
        self.fort.spot = self.fort_seek(world, &s.aim, NEXT);
        let on = match &self.fort.spot {
            Some(o) => world.fort_on(o),
            None => None,
        };
        self.fort.target = on.map(|i| world.doors.forts[i]);
        self.fort.first = self.fort.target.is_some() && self.fort.spot.map(|o| o.kind != BAR && o.miss < UNDER).unwrap_or(false);
        self.fort.wants = self.fort.target.map(|f| f.kind != BAR && (f.ready() || self.fort_feeds(&f))).unwrap_or(false);
        self.fort.bar = match &self.door {
            Some(u) if !u.open => world.bar_at(u.at).map(|i| world.doors.forts[i]),
            _ => None,
        };
        self.fort.bar_side = self.fort.bar.map(|f| self.before(world, &f)).unwrap_or(false);
        self.fort.bar_wants = self.fort.bar.map(|f| f.ready() || self.fort_feeds(&f)).unwrap_or(false);
        if self.bag_open {
            for k in 0..structure::KINDS {
                self.fort.offers[k as usize] = self.fort_seek(world, &s.aim, k).is_some() || ((k == PLANKS || k == PLATE) && self.raise_window().is_some());
            }
        }
    }

    // The hammering, and the taking down.
    fn fort_work(&mut self, s: &Step, world: &mut World, held: bool) {
        let mut w = match self.fort.work {
            Some(w) => w,
            None => return,
        };
        self.fort.work = None; // (it is put back where the work goes on)
        let i = match world.fort(w.id) {
            Some(i) => i,
            None => return,
        };
        let f = world.doors.forts[i];
        let (px, py) = (self.player.x, self.player.y);
        let struck = self.events.iter().any(|e| e.kind == EventKind::Hurt && (e.x != px || e.y != py));
        let holds = match w.key {
            1 => s.keys.interact_held,
            2 => held,
            _ => true,
        };
        let far = apart(px, py, f.x, f.y) - (f.cut.hi - f.cut.lo) * 0.5 > structure::REACH + structure::LEAVES;
        if struck || !holds || far || self.ui_open() || (!w.down && !f.ready()) || (w.down && f.stage == 0) {
            return;
        }
        if f.kind == BAR && !self.fort_shut(world, &f) {
            return;
        }
        let next = f.next();
        let (seconds, noise) = if w.down { (structure::TAKE_DOWN, structure::TAKE_HEARD) } else { (next.seconds, next.noise) };
        let before = if w.down { w.done } else { f.progress };
        let done = before + s.dt;
        if (done / structure::TICK).floor() > (before / structure::TICK).floor() {
            self.foes.noise(f.x, f.y, f.z, noise);
            self.event(EventKind::CraftTick, f.x, f.y, f.z, (EVENT + f.kind) as f64);
        }
        if done < seconds - 1.0e-9 {
            if w.down {
                w.done = done;
            } else {
                world.doors.forts[i].progress = done;
            }
            self.fort.work = Some(w);
            return;
        }
        if w.down {
            self.fort_down(world, i);
            if f.stage > 1 {
                w.done = 0.0;
                self.fort.work = Some(w);
            }
            return;
        }
        if f.kind == PATCH && f.stage == 0 && self.fort_crowded(world, &f) {
            self.fort_say("Somebody is in the way");
            return;
        }
        {
            let g = &mut world.doors.forts[i];
            g.stage += 1;
            // (what is under it is mended with it: a nearly broken beam under a plate would count as no beam)
            g.hp = structure::strength(g.kind, g.stage);
            g.whole = g.hp;
            g.planned = false;
            g.filled = [0; MAX_PARTS];
            g.progress = 0.0;
            g.on = g.kind == BAR;
        }
        world.fit_forts(f.lot_x, f.lot_y);
        self.foes.forget_ways();
        self.event(EventKind::CraftDone, f.x, f.y, f.z, (EVENT + f.kind) as f64);
        // with the key still down the next board follows, if there is one at hand
        let g = world.doors.forts[i];
        if w.key != 0 && structure::goes_on(g.kind, g.stage) && self.fort_affords(&g) {
            world.doors.forts[i].planned = true;
            let _ = self.fort_press(world, w.id, w.key);
        }
    }

    // For who is not the player (survive_npcday.rs), which sees to the parts and the time itself: one more stage stands on piece `id`.
    pub(crate) fn fort_raise(&mut self, world: &mut World, id: u32) {
        let i = match world.fort(id) {
            Some(i) => i,
            None => return,
        };
        let g = &mut world.doors.forts[i];
        g.stage += 1;
        g.hp = structure::strength(g.kind, g.stage);
        g.whole = g.hp;
        g.planned = false;
        g.filled = [0; MAX_PARTS];
        g.progress = 0.0;
        g.on = g.kind == BAR;
        let f = *g;
        world.fit_forts(f.lot_x, f.lot_y);
        self.foes.forget_ways();
        self.event(EventKind::CraftDone, f.x, f.y, f.z, (EVENT + f.kind) as f64);
    }

    fn fort_shut(&self, world: &World, f: &Fort) -> bool {
        match world.fort_house(f) {
            Some((i, k)) => {
                let h = &world.slots[i].open[k];
                h.doors.iter().any(|d| !d.open && d.hp > 0.0 && same(&h.cuts[d.cut], &f.cut))
            }
            None => false,
        }
    }

    // Does somebody stand in the hole that is to be closed?
    fn fort_crowded(&self, world: &World, f: &Fort) -> bool {
        let (i, k) = match world.fort_house(f) {
            Some(v) => v,
            None => return true,
        };
        let s = &world.slots[i].open[k].spec;
        let b = hole(&f.cut);
        let (a, q) = to_local(s, self.player.x, self.player.y);
        if stands_in(&b, a, q, self.player.z, BODY - 1.0) {
            return true;
        }
        for z in self.foes.list.iter() {
            let (a, q) = to_local(s, z.x, z.y);
            if z.alive() && stands_in(&b, a, q, z.z, wall_radius(z.kind) - 1.0) {
                return true;
            }
        }
        self.npc_in(&b, s)
    }

    // The last stage of piece `i` comes off by hand. One that is more whole than broken gives back all it cost.
    fn fort_down(&mut self, world: &mut World, i: usize) {
        let f = world.doors.forts[i];
        if f.stage == 0 {
            return;
        }
        let s = structure::stage(f.kind, f.stage - 1);
        let good = structure::whole_enough(f.kind, f.stage, f.hp);
        {
            let g = &mut world.doors.forts[i];
            g.stage -= 1;
            g.hp = structure::strength(g.kind, g.stage);
            g.whole = g.hp;
        }
        if f.stage == 1 {
            let _ = world.drop_fort(i);
        } else {
            world.fit_forts(f.lot_x, f.lot_y);
        }
        if good {
            for k in 0..MAX_PARTS {
                self.fort_give(s.parts[k].item, s.parts[k].count);
            }
        } else {
            let p = world.fort_foot(&f);
            self.leave(world, s.stuff, 1.0, p.0, p.1, p.2);
        }
        self.foes.forget_ways();
        self.event(EventKind::CraftRefund, f.x, f.y, f.z, (EVENT + f.kind) as f64);
    }

    // The blows zombies landed on pieces in this step.
    pub fn bash_forts(&mut self, world: &mut World) {
        for n in 0..self.fort.bashes.len() {
            let (id, damage) = self.fort.bashes[n];
            // (one blow may have broken it before the next lands)
            if let Some(i) = world.fort(id) {
                let f = world.doors.forts[i];
                let near = (f.x - self.player.x).abs().max((f.y - self.player.y).abs()) < TOLD_FROM;
                self.foes.noise(f.x, f.y, f.z, door::THUD);
                if self.wear_fort(world, i, damage, near) && f.kind == PATCH {
                    // who was at it comes in, and knows for a while where to look
                    for k in 0..self.foes.list.len() {
                        let z = &mut self.foes.list[k];
                        if (z.mind == Mind::Hunt || z.mind == Mind::Chase) && z.alive() && (z.x - f.x).abs().max((z.y - f.y).abs()) < BURST {
                            z.hunt = z.hunt.max(BURST_HUNT);
                        }
                    }
                }
            }
        }
        self.fort.bashes.clear();
    }

    // Takes so much of what piece `i` bears. Stages it no longer bears go, the last one first, and a plan on top of them with them; what
    // was brought for that falls to the floor. True if nothing of it is left.
    pub fn wear_fort(&mut self, world: &mut World, i: usize, damage: f64, told: bool) -> bool {
        let f = world.doors.forts[i];
        if f.stage == 0 {
            return false;
        }
        let left = if f.hp - damage < 1.0e-6 { 0.0 } else { f.hp - damage };
        let stays = structure::standing(f.kind, left).min(f.stage);
        let (stuff, _size) = structure::face(f.kind, f.stage);
        self.event(EventKind::Chop, f.x, f.y, f.z, stuff as f64);
        if told {
            self.tell(stuff, left / f.whole.max(1.0), false);
            self.breaking.named = told_name(&f);
        }
        world.doors.forts[i].hp = left;
        if stays == f.stage {
            return false;
        }
        let foot = world.fort_foot(&f);
        world.doors.forts[i].stage = stays;
        world.doors.forts[i].planned = false;
        world.doors.forts[i].filled = [0; MAX_PARTS];
        world.doors.forts[i].progress = 0.0;
        if stays == 0 {
            let _ = world.drop_fort(i);
        } else {
            world.fit_forts(f.lot_x, f.lot_y);
        }
        self.fort_spill(&f, foot);
        for k in stays..f.stage {
            let q = structure::stage(f.kind, k).stuff;
            self.debris.burst([f.x, f.y, f.z], (0.0, 0.0), 6, 16.0, q);
            self.gone(q, 1.0, [f.x, f.y, f.z]);
            self.leave(world, q, 1.0, foot.0, foot.1, foot.2);
        }
        self.foes.forget_ways();
        stays == 0
    }

    // What was brought for the plan of a piece lies before it.
    fn fort_spill(&mut self, f: &Fort, at: (f64, f64, f64)) {
        if !f.planned {
            return;
        }
        let s = f.next();
        for k in 0..MAX_PARTS {
            if f.filled[k] > 0 {
                self.drop_stack(Stack { item: s.parts[k].item, count: f.filled[k] }, at.0 + (k as f64) * 5.0 - 5.0, at.1, at.2);
            }
        }
    }

    // A window or a door has just been broken: what was nailed to it comes down, whole as it is.
    pub fn forts_fall(&mut self, world: &mut World) {
        let mut i = 0;
        while i < world.doors.forts.len() {
            if !world.fort_loose(&world.doors.forts[i]) {
                i += 1;
                continue;
            }
            let f = world.drop_fort(i);
            let foot = world.fort_foot(&f);
            self.fort_spill(&f, foot);
            for k in 0..f.stage {
                let s = structure::stage(f.kind, k);
                if k + 1 < f.stage || structure::whole_enough(f.kind, f.stage, f.hp) {
                    for n in 0..MAX_PARTS {
                        if s.parts[n].count > 0 {
                            self.drop_stack(Stack { item: s.parts[n].item, count: s.parts[n].count }, foot.0 + (n as f64) * 5.0 - 5.0, foot.1 + (k as f64) * 3.0, foot.2);
                        }
                    }
                } else {
                    self.leave(world, s.stuff, 1.0, foot.0, foot.1, foot.2);
                }
            }
        }
    }

    // ---- words

    // How far the work at a piece is, 0 to 1, and what it is.
    pub fn fort_progress(&self) -> Option<(f64, &'static str)> {
        let w = match self.fort.work {
            Some(w) => w,
            None => return self.raise_progress().or_else(|| self.camp_progress()),
        };
        let f = match (self.fort.target, self.fort.bar) {
            (Some(f), _) if f.id == w.id => f,
            (_, Some(f)) if f.id == w.id => f,
            _ => return None,
        };
        if w.down {
            return Some(((w.done / structure::TAKE_DOWN).min(1.0), "taking it down"));
        }
        Some(((f.progress / f.next().seconds).min(1.0), "hammering"))
    }

    // What is still to come: "1 wood, 2 nails".
    fn fort_needs(&self, f: &Fort) -> String {
        let s = f.next();
        let mut out = String::new();
        for k in 0..MAX_PARTS {
            let n = structure::missing(&s, &f.filled, k);
            if n > 0 {
                if out.len() > 0 {
                    out.push_str(", ");
                }
                out.push_str(&format!("{} {}", n, survival::item::def(s.parts[k].item).name.to_lowercase()));
            }
        }
        out
    }

    fn fort_words(&self, f: &Fort, key: &str) -> String {
        let s = f.next();
        if f.ready() {
            return format!("Hold {}: put up the {}", key, s.name);
        }
        format!("{}: {}", s.name, self.fort_needs(f))
    }

    // What E would do at the piece before the player. `early`: what goes before the things that lie there; else the rest.
    pub fn fort_prompt(&self, early: bool) -> Option<String> {
        let f = self.fort.target?;
        if f.kind == BAR || self.fort.wants != early {
            return None;
        }
        if self.fort.wants && !f.ready() {
            return Some(format!("Bring {}", self.fort_needs(&f)));
        }
        if f.planned {
            return Some(self.fort_words(&f, "E"));
        }
        if f.stage == 0 {
            return None;
        }
        Some(format!("Hold E: take down the {}", structure::stage(f.kind, f.stage - 1).name))
    }

    // What E does at a door with a beam before it.
    pub fn fort_door_prompt(&self) -> Option<String> {
        match self.fort.bar {
            Some(f) if f.bars() => Some(if self.fort.bar_side { "Lift the beam" } else { "Barred from the other side" }.to_string()),
            _ => None,
        }
    }

    // And B.
    pub fn fort_bar_prompt(&self) -> Option<String> {
        let f = match self.fort.bar.filter(|_f| self.fort.bar_side && self.barring.is_none() && !self.dead) {
            Some(f) => f,
            None => return self.fort_doorway_prompt().or_else(|| self.raise_bar_prompt()).or_else(|| self.camp_prompt()),
        };
        if f.stage > 0 && !f.on {
            return Some("put the beam up".to_string());
        }
        if f.planned {
            if self.fort.bar_wants && !f.ready() {
                return Some(format!("bring {}", self.fort_needs(&f)));
            }
            return if f.stage > 0 || self.fort.bar_wants { Some(self.fort_words(&f, "B")) } else { None };
        }
        Some(format!("Hold B: take down the {}", structure::stage(f.kind, f.stage - 1).name))
    }

    // What B would do where a door was beaten down, if all of it is at hand: the doorway takes what a hole in a wall takes.
    pub fn fort_doorway_prompt(&self) -> Option<String> {
        if !self.mode.blueprint_build || self.dead || self.ui_open() || self.loot.search.is_some() || self.barring.is_some() || self.fort.work.is_some() || self.hide_at.is_some() {
            return None;
        }
        // (a door within reach goes first, unless this is what one looks at)
        let o = self.fort.spot.filter(|o| o.kind == PATCH && o.cut.door && (self.door.is_none() || o.miss < UNDER))?;
        let (stage, brought) = match self.fort.target {
            Some(f) => (f.stage, if f.planned { f.filled } else { [0; MAX_PARTS] }),
            None => (0, [0; MAX_PARTS]),
        };
        if stage >= structure::stages(PATCH) {
            return None;
        }
        let s = structure::stage(PATCH, stage);
        if !(0..MAX_PARTS).all(|k| self.fort_at_hand(o.at[0], o.at[1], s.parts[k].item) >= structure::missing(&s, &brought, k) as u32) {
            return None;
        }
        Some(["Hold B: board up the doorway", "Hold B: planks across the doorway", "Hold B: metal over the planks"][stage as usize].to_string())
    }

    // What T would do here, for who has something to do it with.
    pub fn fort_hint(&self) -> Option<&'static str> {
        if let Some(words) = self.raise_hint() {
            return Some(words);
        }
        if !self.mode.blueprint_build || self.mode.voxel_build || self.dead || self.fort.work.is_some() || self.fort_doorway_prompt().is_some() {
            return None;
        }
        let o = self.fort.spot?;
        if let Some(f) = self.fort.target {
            if f.planned {
                return Some(if f.kind == PLANKS && f.stage == 0 && !f.fed() { "a metal plate instead" } else { "drop the plan" });
            }
        }
        let kind = self.fort.target.map(|f| f.kind).unwrap_or(o.kind);
        let stage = self.fort.target.map(|f| f.stage).unwrap_or(0);
        if stage >= structure::stages(kind) {
            return None;
        }
        let s = structure::stage(kind, stage);
        if (0..MAX_PARTS).any(|k| s.parts[k].count > 0 && self.bag.count(s.parts[k].item) == 0 && self.fort_lying(o.at[0], o.at[1], s.parts[k].item).is_none()) {
            return None;
        }
        Some(match (kind, stage) {
            (PLANKS, 0) => "board up the window",
            (PLANKS, _) => "one more plank",
            (PATCH, 0) => "patch the hole",
            (PATCH, 1) => "planks on the nailers",
            (PATCH, _) => "metal on the patch",
            (BAR, 0) => "a beam for the door",
            _ => "metal on the beam",
        })
    }

    // Console words: `fort` plans or takes back what comes next here, `fort planks|plate|patch|bar` one of these; `fort list`.
    pub fn fort_command(&mut self, arg: &str) -> String {
        if !self.mode.blueprint_build {
            return "not in this mode".to_string();
        }
        if arg == "list" {
            let mut out = String::from("fort:");
            for k in 0..structure::KINDS {
                out.push_str(&format!(" {}", structure::key(k)));
            }
            for k in 0..framing::PLACED {
                out.push_str(&format!(" {}", framing::key(framing::placed(k))));
            }
            return out;
        }
        if arg.is_empty() {
            self.fort.ask(NEXT);
            return "planning what comes next here".to_string();
        }
        match structure::find(arg) {
            Some(k) => {
                self.fort.ask(k);
                format!("planning: {}", structure::name(k))
            }
            None => self.raise_command(arg).unwrap_or("usage: fort [list | planks | plate | patch | bar | floor | wall | doorway | window]".to_string()),
        }
    }
}

// ---- how they look

// Draws at one opening, in directions of its own: `u` along the wall, `d` out from the face the piece is on, `z` the height.
struct Pen<'a> {
    fr: &'a Frame,
    c: Cut,
    low: bool,
}

impl Pen<'_> {
    fn at(&self, u: f64, d: f64, z: f64) -> Vec3 {
        let v = if self.low { self.c.t0 - d } else { self.c.t1 + d };
        if self.c.along_i { self.fr.at(u, v, z) } else { self.fr.at(v, u, z) }
    }

    // A box; its far end lies `tilt` higher than its near one.
    fn slab(&self, b: &mut Batch, u: (f64, f64), d: (f64, f64), z: (f64, f64), tilt: f64, col: Color) {
        let t = tilt * 0.5;
        let p = [self.at(u.0, d.0, z.0 - t), self.at(u.1, d.0, z.0 + t), self.at(u.1, d.1, z.0 + t), self.at(u.0, d.1, z.0 - t), self.at(u.0, d.0, z.1 - t), self.at(u.1, d.0, z.1 + t), self.at(u.1, d.1, z.1 + t), self.at(u.0, d.1, z.1 - t)];
        let inside = self.at((u.0 + u.1) * 0.5, (d.0 + d.1) * 0.5, (z.0 + z.1) * 0.5);
        quad_pts(b, p[4], p[5], p[6], p[7], inside, col);
        quad_pts(b, p[0], p[1], p[2], p[3], inside, col);
        for i in 0..4 {
            let j = (i + 1) % 4;
            quad_pts(b, p[i], p[j], p[j + 4], p[i + 4], inside, col);
        }
    }

    // A sheet of corrugated metal with its ribs and nails.
    fn sheet(&self, b: &mut Batch, u: (f64, f64), d: f64, z: (f64, f64)) {
        let (steel, rib, rust) = (Color::rgb(126, 128, 130), Color::rgb(150, 152, 152), Color::rgb(118, 82, 58));
        self.slab(b, u, (d, d + 1.0), z, 0.0, steel);
        let ribs = ((u.1 - u.0) / 9.0).floor().max(2.0) as i32;
        for k in 0..ribs {
            let m = u.0 + (u.1 - u.0) * ((k as f64) + 0.5) / (ribs as f64);
            self.slab(b, (m - 1.6, m + 1.6), (d + 1.0, d + 2.0), (z.0 + 0.4, z.1 - 0.4), 0.0, if k % 5 == 3 { rust } else { rib });
        }
        for q in [z.0 + 2.0, z.1 - 3.4] {
            for m in [u.0 + 1.2, u.1 - 2.6] {
                self.slab(b, (m, m + 1.4), (d + 1.0, d + 2.4), (q, q + 1.4), 0.0, Color::rgb(58, 56, 56));
            }
        }
    }

    // A board with two nails at each end.
    fn board(&self, b: &mut Batch, u: (f64, f64), d: (f64, f64), z: (f64, f64), tilt: f64, col: Color, room: u8) {
        b.mat = MAT_WOOD | room;
        self.slab(b, u, d, z, tilt, col);
        b.mat = MAT_PLAIN | room;
        let high = z.1 - z.0;
        for (m, t) in [(u.0 + 2.6, -tilt * 0.5), (u.1 - 3.6, tilt * 0.5)] {
            for q in [z.0 + high * 0.25, z.0 + high * 0.7] {
                self.slab(b, (m, m + 1.0), (d.1, d.1 + 0.5), (q + t, q + t + 1.0), 0.0, Color::rgb(66, 66, 70));
            }
        }
    }
}

// Stage `n` of a piece. `on`: a bar's beam is in its brackets.
fn draw_stage(b: &mut Batch, p: &Pen, kind: u8, n: u8, on: bool) {
    let c = p.c;
    let outer = c.side >= 0 && (c.side == 0 || c.side == 2) == p.low;
    let room = if outer { 0 } else { MAT_INDOOR };
    let woods = [Color::rgb(168, 128, 78), Color::rgb(150, 112, 68), Color::rgb(180, 142, 92), Color::rgb(140, 104, 62)];
    let wood = woods[n as usize % 4];
    match kind {
        PLANKS => {
            // over the frame, which stands out of the wall (interior.rs)
            let d = if outer { 5.3 } else { 1.8 };
            let quarter = (c.z1 - c.z0) * 0.25;
            let z = c.z0 + quarter * (structure::plank_at(n) as f64);
            let tilt = [1.4, -1.8, 0.8, -1.0][n as usize % 4];
            let from = if n % 2 == 0 { 8.0 } else { 6.5 };
            p.board(b, (c.lo - from, c.hi + from), (d, d + 2.0), (z + 0.9, z + quarter - 0.5), tilt, wood, room);
        }
        PLATE => {
            b.mat = MAT_PLAIN | room;
            p.sheet(b, (c.lo - 6.5, c.hi + 6.5), if outer { 5.3 } else { 1.8 }, (c.z0 + 0.8, c.z1 + 4.5));
        }
        PATCH => {
            let deep = c.t1 - c.t0;
            if n == 0 {
                // studs, and what they are nailed to
                b.mat = MAT_WOOD | room;
                let (d0, d1) = (-deep + 2.6, -2.6);
                p.slab(b, (c.lo + 0.2, c.hi - 0.2), (d0, d1), (c.z0 + 0.2, c.z0 + 2.8), 0.0, wood);
                p.slab(b, (c.lo + 0.2, c.hi - 0.2), (d0, d1), (c.z1 - 2.8, c.z1 - 0.2), 0.0, wood);
                for u in [c.lo + 0.2, (c.lo + c.hi) * 0.5 - 1.6, c.hi - 3.4] {
                    p.slab(b, (u, u + 3.2), (d0, d1), (c.z0 + 2.8, c.z1 - 2.8), 0.0, woods[2]);
                }
            } else if n == 1 {
                // boards on both faces, so that it is shut from either side
                let rows = ((c.z1 - c.z0) / 8.5).round().max(1.0);
                for k in 0..rows as i32 {
                    let high = (c.z1 - c.z0) / rows;
                    let z = c.z0 + high * (k as f64);
                    let col = woods[(k as usize * 3 + 1) % 4];
                    p.board(b, (c.lo + 0.3, c.hi - 0.3), (-2.6, -0.6), (z + 0.35, z + high - 0.35), 0.0, col, room);
                    b.mat = MAT_WOOD | if c.side >= 0 && !outer { 0 } else { MAT_INDOOR };
                    p.slab(b, (c.lo + 0.3, c.hi - 0.3), (-deep + 0.6, -deep + 2.6), (z + 0.35, z + high - 0.35), 0.0, col);
                }
            } else {
                b.mat = MAT_PLAIN | room;
                p.sheet(b, (c.lo - 2.0, c.hi + 2.0), 0.3, (c.z0 + 0.3, c.z1 + 1.5));
            }
        }
        _ => {
            let z = c.z0 + 34.0;
            let (iron, steel) = (Color::rgb(64, 64, 68), Color::rgb(128, 130, 134));
            if n == 0 {
                // a bracket on each side of the door
                b.mat = MAT_PLAIN | room;
                for u in [c.lo - 9.0, c.hi + 6.0] {
                    p.slab(b, (u, u + 3.0), (0.0, 1.8), (z - 5.0, z + 9.0), 0.0, iron);
                    p.slab(b, (u, u + 3.0), (1.8, 7.4), (z - 2.0, z - 0.2), 0.0, iron);
                    p.slab(b, (u, u + 3.0), (6.4, 7.4), (z - 0.2, z + 4.0), 0.0, iron);
                }
            }
            // the beam in them, or leaning on the wall beside the door
            let long = (c.hi - c.lo + 26.0).min(66.0);
            b.mat = if n == 0 { MAT_WOOD | room } else { MAT_PLAIN | room };
            if n == 0 && on {
                p.slab(b, (c.lo - 13.0, c.hi + 13.0), (2.2, 6.2), (z, z + 7.0), 0.0, woods[1]);
            } else if n == 0 {
                p.slab(b, (c.hi + 11.0, c.hi + 18.0), (0.6, 4.6), (c.z0 + 0.3, c.z0 + long), 0.0, woods[1]);
            } else if on {
                p.slab(b, (c.lo - 4.0, c.hi + 4.0), (6.2, 7.0), (z + 1.0, z + 6.0), 0.0, steel);
            } else {
                p.slab(b, (c.hi + 12.0, c.hi + 17.0), (4.6, 5.4), (c.z0 + 8.0, c.z0 + long - 8.0), 0.0, steel);
            }
        }
    }
}

impl World {
    // The pieces that stand, and what was brought to those that are planned, for a batch about (ox, oy); (x, y) is where they are seen
    // from. Both renderers draw them, with the doors.
    pub fn draw_forts(&self, x: f64, y: f64, ox: f64, oy: f64, b: &mut Batch) {
        for f in self.doors.forts.iter() {
            if (f.x - x).abs() > SEEN_FROM || (f.y - y).abs() > SEEN_FROM {
                continue;
            }
            let (i, k) = match self.fort_house(f) {
                Some(v) => v,
                None => continue,
            };
            let s = &self.slots[i].open[k].spec;
            let fr = Frame { x: s.lcx - ox, y: s.lcy - oy, fx: s.fx, fy: s.fy };
            let p = Pen { fr: &fr, c: f.cut, low: f.low };
            for n in 0..f.stage {
                draw_stage(b, &p, f.kind, n, f.on);
            }
            b.mat = MAT_PLAIN;
            if f.fed() {
                let foot = self.fort_foot(f);
                let next = f.next();
                for n in 0..MAX_PARTS {
                    if f.filled[n] > 0 {
                        let off = (n as f64) * 12.0 - 12.0;
                        let (ux, uy) = if f.cut.along_i { (-s.fy, s.fx) } else { (s.fx, s.fy) };
                        survive_loot::shape(b, foot.0 + ux * off - ox, foot.1 + uy * off - oy, foot.2 + 0.25, (n as f32) * 0.7, next.parts[n].item);
                    }
                }
            }
        }
        b.mat = MAT_PLAIN;
        self.draw_raising(x, y, ox, oy, b);
    }

    // The plans, to be drawn see-through: blue while something is missing, amber when it only has to be put up.
    pub fn draw_fort_plans(&self, ox: f64, oy: f64, b: &mut Batch) {
        for f in self.doors.forts.iter() {
            if !f.planned {
                continue;
            }
            let (i, k) = match self.fort_house(f) {
                Some(v) => v,
                None => continue,
            };
            let s = &self.slots[i].open[k].spec;
            let fr = Frame { x: s.lcx - ox, y: s.lcy - oy, fx: s.fx, fy: s.fy };
            let from = b.colors.len();
            draw_stage(b, &Pen { fr: &fr, c: f.cut, low: f.low }, f.kind, f.stage, true);
            let col = if f.ready() { AMBER } else { CYAN };
            for n in from..b.colors.len() {
                b.colors[n] = col;
            }
        }
        b.mat = MAT_PLAIN;
        self.draw_raise_plans(ox, oy, b);
    }
}
