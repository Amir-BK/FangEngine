// shelves - what lies in the houses and the fronts one opens for it: laid out from a seed, with what became of it since; the search for what E would do;
// and the drawing. The game for one (survive_loot.rs, which rolls and lays the things) and the world shared with others both use it.

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_INDOOR, MAT_LIT};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use survival::bag::Stack;
use survival::item;
use survival::loot;
use worldgen::furnish::{front_of, Piece, REMOVED};
use worldgen::houseplan::HousePlan;

use crate::clutter::Keep;
use crate::doors;
pub use crate::doorways::score_of;
use crate::doorways::{DoorName, Seeker, FACING};
use crate::feet;
use crate::furniture::{self, Place};
use crate::gfx::Pal;
use crate::housewalk::{self, HouseWalk};
use crate::nightlights;
use crate::obstacle::Obstacle;
use crate::pieces::{furniture_stamp, mix, piece_key};
use crate::roomuse;
use crate::shapes::pt;
use crate::spots::{Bounds, LEAN};
use crate::survive::Aim;
use crate::survive_loot::{house_seed, item_meshes, lay_house_by, lay_house_with, round_table, word, Table};
use crate::town::HouseSpec;
use crate::world::World;

const EYE: f64 = 40.0; // what one sees from, above the feet
const BESIDE: f64 = 56.0; // and this near one need only not have it behind one
const AT_FEET: f64 = 30.0; // a thing on the ground this near comes before the cupboard beside it
const HAND_LOW: f64 = -14.0; // how far below and above the feet a hand reaches
const HAND_HIGH: f64 = 70.0;
const OPEN_ENOUGH: f64 = 0.6; // of a front's swing: what is behind it can be taken
const BODY_LEVEL: f64 = 30.0; // a body is on the player's own floor
const AIM_SPREAD: f64 = 7.0; // so near the middle of the view a thing is what one looks at, and so much more per unit of distance
const AIM_WIDEN: f64 = 0.015;
const INDOOR_RANGE: f64 = 800.0; // and in a house, from its middle beyond its reach
const NEAR_FRONTS: f64 = 500.0; // a shut piece farther off than this (beyond the house's reach) is one board
const ASK_AGAIN: f32 = 2.0; // seconds without an answer about a house
const SLACK: f64 = 25.0; // the server grants so much more than a client's own reach: the figure has gone on since
const HOUSES_A_STEP: u32 = 2; // so many houses have their things laid out in one step
const DRAW_RANGE: f64 = 1500.0; // things on the ground

pub const ON_GROUND: u8 = 0;
pub const IN_HOUSE: u8 = 1;
pub const ON_BODY: u8 = 2;
pub const ON_FRONT: u8 = 3; // a piece that opens (Key::n is its piece_key)
pub const IN_CRATE: u8 = 4; // survive_crate.rs
pub const FRONT_ID: u64 = 1 << 62; // with a piece_key: a front's id, beside the things'
pub const NO_KEY: u32 = u32::MAX; // Thing::piece of one on the floor

// What names a source or a target for good.
#[derive(Clone, Copy, PartialEq)]
pub struct Key {
    pub what: u8,
    pub hx: i64,
    pub hy: i64,
    pub n: u64,
}

// What E would act on, at (x, y, z).
#[derive(Clone, Copy)]
pub struct Target {
    pub key: Key,
    pub thing: u8, // the item, or the body's kind
    pub index: usize, // into ground, for a thing there
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub rx: f64, // where a line from the eye must get to: the thing, or the front it lies behind
    pub ry: f64,
}

// One thing lying in an open house.
#[derive(Clone, Copy)]
pub struct Thing {
    pub x: f64, // the middle of what it covers, or where a leaning one stands
    pub y: f64,
    pub z: f64, // its bottom
    pub turn: f32,
    pub scale: f64,
    pub lean: bool,
    pub tall: f64,
    pub lit: bool,
    pub piece: u32, // piece_key of what it lies on, or NO_KEY
    pub id: u64,    // which thing of the house it is, for good
    pub stack: Stack,
    pub inside: bool, // behind the fronts of its piece: seen and taken while they are open
    pub slide: (f64, f64), // how far its drawer takes it, fully out
    pub front: (f64, f64), // the point before the front one reaches to
}

impl Thing {
    // Where it is with its piece `open` (0 shut to 1).
    pub fn out(&self, open: f64) -> (f64, f64) {
        let e = open * open * (3.0 - 2.0 * open);
        (self.x + self.slide.0 * e, self.y + self.slide.1 * e)
    }

    // Where it is taken, its piece `open`, and the point that a line from the eye has to get to.
    fn grasp(&self, open: f64) -> ((f64, f64), (f64, f64)) {
        if self.inside {
            return (self.out(open), self.front);
        }
        if self.lean {
            // (a leaning one is taken by its middle)
            let out = 0.5 * self.tall / (sin(LEAN) as f64) * (cos(LEAN) as f64);
            let at = (self.x + (cos(self.turn) as f64) * out, self.y + (sin(self.turn) as f64) * out);
            return (at, at);
        }
        ((self.x, self.y), self.front)
    }

    // The id of the front that has to stand open for it, if it is behind one.
    pub fn behind(&self) -> Option<u64> {
        if self.inside {
            Some(FRONT_ID | self.piece as u64)
        } else {
            None
        }
    }
}

// A piece of a house that opens, as its fronts stand.
pub struct Opening {
    pub key: u32, // piece_key
    pub piece: Piece,
    pub cx: f64, // its middle in the world, its bottom and the way its front looks
    pub cy: f64,
    pub z: f64,
    pub fx: f64,
    pub fy: f64,
    pub swing: f64, // 0 shut, 1 open
    at: Place,      // the house, about its lot's place
    light: u8,
    mesh: Batch,    // the fronts as they stand
    board: Batch,   // and shut, as seen from far off
}

impl Opening {
    pub(crate) fn size(&self) -> (f64, f64) {
        let p = &self.piece;
        if p.turn % 2 == 0 {
            (p.hx * 2.0, p.hy * 2.0)
        } else {
            (p.hy * 2.0, p.hx * 2.0)
        }
    }

    fn remesh(&mut self, pal: &Pal) {
        let mut b = Batch::new();
        furniture::add_fronts(&mut b, &self.piece, &self.at, pal, self.swing, self.light);
        self.mesh = b;
        let mut b = Batch::new();
        furniture::add_board(&mut b, &self.piece, &self.at, pal, self.light);
        self.board = b;
    }

    // The middle of its front, a little before it, as high as a hand goes for it.
    pub fn handle(&self) -> (f64, f64, f64) {
        let out = self.size().1 * 0.5 + 1.0;
        (self.cx + self.fx * out, self.cy + self.fy * out, self.z + (self.piece.height * 0.5).min(45.0))
    }

    // How far along the line from `eye` towards `look` (a unit vector) it meets the piece, if it does.
    pub fn hit(&self, eye: [f64; 3], look: [f64; 3]) -> Option<f64> {
        let (w, d) = self.size();
        // in its own measures: across the front, out of it, up
        let (dx, dy) = (eye[0] - self.cx, eye[1] - self.cy);
        let from = [dx * self.fy - dy * self.fx, dx * self.fx + dy * self.fy, eye[2] - self.z];
        let way = [look[0] * self.fy - look[1] * self.fx, look[0] * self.fx + look[1] * self.fy, look[2]];
        let lo = [-w * 0.5, -d * 0.5, 0.0];
        let hi = [w * 0.5, d * 0.5 + 1.0, self.piece.height];
        let (mut t0, mut t1) = (0.0f64, 1.0e9f64);
        for k in 0..3 {
            if way[k].abs() < 1.0e-9 {
                if from[k] < lo[k] || from[k] > hi[k] {
                    return None;
                }
                continue;
            }
            let a = (lo[k] - from[k]) / way[k];
            let b = (hi[k] - from[k]) / way[k];
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
        if t0 <= t1 {
            Some(t0)
        } else {
            None
        }
    }
}

// The things of one open house, as they lie now.
pub struct HouseThings {
    pub hx: i64,
    pub hy: i64,
    mid_x: f64,
    mid_y: f64,
    reach: f64,
    stamp: u32, // of the furniture they were laid on
    pub things: Vec<Thing>,
    pub openings: Vec<Opening>,
    ox: f64, // the lot's place, which the openings' meshes are about
    oy: f64,
}

impl HouseThings {
    // The bits of its lot's two numbers.
    pub fn lot(&self) -> (u64, u64) {
        (self.ox.to_bits(), self.oy.to_bits())
    }
}

// How many of a thing of a house have been taken.
#[derive(Clone, Copy)]
pub struct Gone {
    pub hx: i64,
    pub hy: i64,
    pub id: u64,
    pub count: u16,
}

// A thing that lies on the ground in a shared world, where the server has it.
#[derive(Clone, Copy)]
pub struct Lying {
    pub id: u32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub at: [u32; 3], // as the server has it, for its own test of who can reach it
    pub stack: Stack,
}

// What a server has said of a house: what its things are laid out from.
#[derive(Clone, Copy)]
struct Told {
    lot_x: u64, // the bits of its lot's two numbers
    lot_y: u64,
    seed: u32,
}

// The houses' things as they are now.
pub struct Shelves {
    pub seed: u32, // the game's: a house's own is made of it (survive_loot.rs, house_seed)
    pub arms: bool, // the newer weapons lie about (Survival::arms; a shared world always has them)
    pub round: bool, // a round of battle royale, with a table of its own
    pub explosives: f64, // how much of what goes up lies about (Mode::explosives); none in a shared world
    pub shared: bool, // a world shared with others: a house's seed and what became of it is for the server to say. Until then nothing lies in it, and it is shut
    told: Vec<Told>,
    asked: Vec<(u64, u64, f32)>, // houses that the server has been asked about, and seconds until it is asked again
    pub ask: Vec<(u64, u64)>, // those to ask it about now; whoever sends that empties it
    pub houses: Vec<HouseThings>, // the things of the open houses round the player
    pub gone: Vec<Gone>, // what was taken out of them
    pub opened: Vec<(i64, i64, u32)>, // the pieces that stand open, by house and piece_key
    pub lying: Vec<Lying>, // what lies on the ground in a shared world (the game for one has its own: survive_loot.rs)
    pub meshes: Vec<Batch>, // of every item, as shape() makes it at the origin
    pub bounds: Vec<Bounds>, // and what each takes up
}

impl Shelves {
    pub fn new(seed: u32) -> Shelves {
        let (meshes, bounds) = item_meshes();
        Shelves { seed: seed, arms: false, round: false, explosives: 0.0, shared: false, told: Vec::new(), asked: Vec::new(), ask: Vec::new(), houses: Vec::new(), gone: Vec::new(), opened: Vec::new(), lying: Vec::new(), meshes: meshes, bounds: bounds }
    }

    fn gone_of(&self, hx: i64, hy: i64, id: u64) -> u16 {
        for g in self.gone.iter() {
            if g.hx == hx && g.hy == hy && g.id == id {
                return g.count;
            }
        }
        0
    }

    pub fn is_open(&self, hx: i64, hy: i64, key: u32) -> bool {
        self.opened.iter().any(|o| o.0 == hx && o.1 == hy && o.2 == key)
    }

    // The seed the things of a house are laid out from; none while a shared world's server has not said.
    pub fn seed_of(&self, world: &World, spec: &HouseSpec) -> Option<u32> {
        let lot = (spec.lcx.to_bits(), spec.lcy.to_bits());
        if self.shared { self.told.iter().find(|t| t.lot_x == lot.0 && t.lot_y == lot.1).map(|t| t.seed) } else { Some(house_seed(self.seed, world, spec)) }
    }

    // Every thing of a house as it is laid out, whether it has been taken or not.
    pub fn laid(&self, seed: u32, h: &HouseWalk, plan: &HousePlan, pieces: &Vec<Piece>, out: &mut Vec<Thing>) {
        let table = if self.round { round_table(seed, plan) } else if self.shared || self.arms { Table::Arms } else { Table::Plain };
        let much = if self.shared { 0.0 } else { self.explosives };
        lay_house_by(seed, h, plan, pieces, &self.bounds, table, much, out);
    }

    // What a house's clutter keeps clear of: the places its things are laid, by their size.
    pub fn keep_off(&self, things: &Vec<Thing>, out: &mut Vec<Keep>) {
        for n in 0..things.len() {
            let t = things[n];
            let b = self.bounds[t.stack.item as usize];
            let half = (b.x1 - b.x0).max(b.y1 - b.y0) * 0.5 * t.scale;
            out.push(Keep { x: t.x, y: t.y, z0: t.z, z1: t.z + t.tall, r: 10.0 + half });
        }
    }

    // Lays out the things of the open houses round (x, y), those that are new or whose furniture has changed, and forgets those of houses
    // that are gone.
    pub fn keep(&mut self, world: &World, x: f64, y: f64) {
        let ccx = (x / 1000.0).floor() as i32;
        let ccy = (y / 1000.0).floor() as i32;
        let mut left = HOUSES_A_STEP;
        let mut seen: Vec<(i64, i64)> = Vec::new();
        for dy in -1..2 {
            for dx in -1..2 {
                let slot = match world.get(ccx + dx, ccy + dy) {
                    Some(i) => i,
                    None => continue,
                };
                let open = &world.slots[slot].open;
                for k in 0..open.len() {
                    let h = &open[k];
                    let (hx, hy) = house_key(&h.spec);
                    let at = match housewalk::find_plan(&world.plans, &h.spec) {
                        Some(p) if world.plans[p].ready() => p,
                        _ => continue,
                    };
                    seen.push((hx, hy));
                    let stamp = world.plans[at].laid;
                    let had = self.houses.iter().position(|t| t.hx == hx && t.hy == hy);
                    if let Some(i) = had {
                        if self.houses[i].stamp == stamp {
                            continue;
                        }
                    } else if left == 0 {
                        continue;
                    } else {
                        left -= 1;
                    }
                    let mut things: Vec<Thing> = Vec::new();
                    let lot = (h.spec.lcx.to_bits(), h.spec.lcy.to_bits());
                    if let Some(seed) = self.seed_of(world, &h.spec) {
                        self.laid(seed, h, &world.plans[at].plan, &world.plans[at].pieces, &mut things);
                    } else if !self.asked.iter().any(|a| a.0 == lot.0 && a.1 == lot.1) {
                        self.asked.push((lot.0, lot.1, ASK_AGAIN));
                        self.ask.push(lot);
                    }
                    let mut i = 0;
                    while i < things.len() {
                        let taken = self.gone_of(hx, hy, things[i].id);
                        if taken >= things[i].stack.count {
                            things.remove(i);
                        } else {
                            things[i].stack.count -= taken;
                            i += 1;
                        }
                    }
                    let mut list = openings(h, &world.plans[at].plan, &world.plans[at].pieces);
                    for o in list.iter_mut() {
                        o.swing = if self.is_open(hx, hy, o.key) { 1.0 } else { 0.0 };
                        o.remesh(&world.pal);
                    }
                    let house = HouseThings { hx: hx, hy: hy, mid_x: h.cx, mid_y: h.cy, reach: h.reach, stamp: stamp, things: things, openings: list, ox: h.spec.lcx, oy: h.spec.lcy };
                    match had {
                        Some(i) => self.houses[i] = house,
                        None => self.houses.push(house),
                    }
                }
            }
        }
        let mut i = 0;
        while i < self.houses.len() {
            let h = &self.houses[i];
            if seen.iter().any(|s| s.0 == h.hx && s.1 == h.hy) {
                i += 1;
            } else {
                // (what the server said of it goes, too: by the time one is back there it may be otherwise)
                let (hx, hy, lot) = (h.hx, h.hy, h.lot());
                self.houses.remove(i);
                if self.shared {
                    self.forget(hx, hy, lot);
                }
            }
        }
        // ... also of one that was not laid out again before it was left behind (told takes it out of the list)
        let mut i = 0;
        while i < self.told.len() {
            let lot = (self.told[i].lot_x, self.told[i].lot_y);
            let (hx, hy) = (f64::from_bits(lot.0).floor() as i64, f64::from_bits(lot.1).floor() as i64);
            if seen.iter().any(|s| *s == (hx, hy)) {
                i += 1;
            } else {
                self.forget(hx, hy, lot); // (its entry in `told` goes with it)
            }
        }
    }

    // Fronts on their way open or shut.
    pub fn swing(&mut self, world: &World, dt: f64) {
        let opened = &self.opened;
        for h in self.houses.iter_mut() {
            for o in h.openings.iter_mut() {
                let open = opened.iter().any(|q| q.0 == h.hx && q.1 == h.hy && q.2 == o.key);
                let part = dt / doors::SWING_TIME;
                let swing = if open { (o.swing + part).min(1.0) } else { (o.swing - part).max(0.0) };
                if swing != o.swing {
                    o.swing = swing;
                    o.remesh(&world.pal);
                }
            }
        }
    }

    // ---- what a server says (shared)

    // The line is a new one: nothing is known of any house.
    pub fn forget_all(&mut self) {
        self.told.clear();
        self.asked.clear();
        self.ask.clear();
        self.houses.clear();
        self.gone.clear();
        self.opened.clear();
        self.lying.clear();
    }

    // How a thing on the ground lies from now on, at `at` in 256ths (walker.rs, lies_at); with a count of 0 it is gone.
    pub fn lies(&mut self, id: u32, item: u8, count: u16, at: [u32; 3]) {
        let had = self.lying.iter().position(|l| l.id == id);
        if count == 0 {
            if let Some(i) = had {
                self.lying.remove(i);
            }
            return;
        }
        if item as usize >= item::COUNT {
            return; // (this game has no such thing)
        }
        let (x, y, z) = feet::lies_at(at);
        let l = Lying { id: id, x: x, y: y, z: z, at: at, stack: Stack { item: item, count: count } };
        match had {
            Some(i) => self.lying[i] = l,
            None => self.lying.push(l),
        }
    }

    fn forget(&mut self, hx: i64, hy: i64, lot: (u64, u64)) {
        self.told.retain(|t| t.lot_x != lot.0 || t.lot_y != lot.1);
        self.asked.retain(|a| a.0 != lot.0 || a.1 != lot.1);
        self.ask.retain(|a| *a != lot);
        self.gone.retain(|g| g.hx != hx || g.hy != hy);
        self.opened.retain(|o| o.0 != hx || o.1 != hy);
    }

    // Time goes by: a house about which no answer came is asked for again.
    pub fn wait(&mut self, dt: f32) {
        for a in self.asked.iter_mut() {
            a.2 -= dt;
            if a.2 <= 0.0 {
                a.2 = ASK_AGAIN;
                self.ask.push((a.0, a.1));
            }
        }
    }

    // A house's seed and all that is not as the seed has it: (id, how many are taken, or that the front stands open).
    pub fn told(&mut self, lot_x: u64, lot_y: u64, seed: u32, marks: &[(u64, u16)]) {
        let at = match self.houses.iter().position(|h| h.lot() == (lot_x, lot_y)) {
            Some(i) => i,
            None => return, // (one has gone on since)
        };
        let (hx, hy) = (self.houses[at].hx, self.houses[at].hy);
        self.forget(hx, hy, (lot_x, lot_y));
        self.told.push(Told { lot_x: lot_x, lot_y: lot_y, seed: seed });
        for m in marks.iter() {
            if m.0 & FRONT_ID != 0 && m.0 >> 63 == 0 {
                self.opened.push((hx, hy, m.0 as u32));
            } else {
                self.gone.push(Gone { hx: hx, hy: hy, id: m.0, count: m.1 });
            }
        }
        self.houses.remove(at); // (laid out again with the next `keep`)
    }

    // One of them is so from now on.
    pub fn mark(&mut self, lot_x: u64, lot_y: u64, id: u64, count: u16) {
        if !self.told.iter().any(|t| t.lot_x == lot_x && t.lot_y == lot_y) {
            return; // (all of it is still to come)
        }
        // (its things may not be laid out yet: they will be by what is noted here)
        let (hx, hy) = (f64::from_bits(lot_x).floor() as i64, f64::from_bits(lot_y).floor() as i64);
        if id & FRONT_ID != 0 && id >> 63 == 0 {
            if self.is_open(hx, hy, id as u32) != (count > 0) {
                self.turn(hx, hy, id as u32);
            }
            return;
        }
        let had = self.gone_of(hx, hy, id);
        if count == had {
            return;
        }
        let left = self.thing(hx, hy, id).map_or(0, |t| t.stack.count);
        if count > had && left >= count - had {
            self.took(hx, hy, id, count - had);
            return;
        }
        self.gone.retain(|g| g.hx != hx || g.hy != hy || g.id != id);
        if count > 0 {
            self.gone.push(Gone { hx: hx, hy: hy, id: id, count: count });
        }
        if let Some(h) = self.houses.iter_mut().find(|h| h.lot() == (lot_x, lot_y)) {
            h.stamp = !h.stamp; // (laid out again)
        }
    }

    // What a server has said of a house, all of it: its seed and its marks, in order.
    pub fn known(&self, lot: (u64, u64)) -> Option<(u32, Vec<(u64, u16)>)> {
        let t = self.told.iter().find(|t| t.lot_x == lot.0 && t.lot_y == lot.1)?;
        let (hx, hy) = (f64::from_bits(lot.0).floor() as i64, f64::from_bits(lot.1).floor() as i64);
        let mut marks: Vec<(u64, u16)> = self.gone.iter().filter(|g| g.hx == hx && g.hy == hy).map(|g| (g.id, g.count)).collect();
        marks.extend(self.opened.iter().filter(|o| o.0 == hx && o.1 == hy).map(|o| (FRONT_ID | o.2 as u64, 1)));
        marks.sort();
        Some((t.seed, marks))
    }

    // What E does to a target of the houses, for the server: the lot, the id, and what is wanted of it (Ask::Take).
    pub fn wish(&self, t: &Target) -> Option<(u64, u64, u64, u8)> {
        let h = self.houses.iter().find(|h| h.hx == t.key.hx && h.hy == t.key.hy)?;
        let (lot_x, lot_y) = h.lot();
        if t.key.what == ON_FRONT {
            Some((lot_x, lot_y, FRONT_ID | t.key.n, if self.is_open(h.hx, h.hy, t.key.n as u32) { 0 } else { 1 }))
        } else if t.key.what == IN_HOUSE {
            Some((lot_x, lot_y, t.key.n, 1))
        } else {
            None
        }
    }

    pub fn is_thing(&self, t: &Target) -> bool {
        t.key.what == IN_HOUSE
    }

    // In words, for a prompt; None for what is neither of a house nor on the ground.
    pub fn words(&self, t: &Target) -> Option<String> {
        if t.key.what == ON_FRONT {
            Some(format!("{} {}", if self.is_open(t.key.hx, t.key.hy, t.key.n as u32) { "Close" } else { "Open" }, piece_word(t.thing)))
        } else if t.key.what == IN_HOUSE || t.key.what == ON_GROUND {
            Some(format!("Take {}", word(t.thing)))
        } else {
            None
        }
    }

    // Opens the front, or shuts it; whether it stands open now.
    pub fn turn(&mut self, hx: i64, hy: i64, key: u32) -> bool {
        let at = (hx, hy, key);
        match self.opened.iter().position(|o| *o == at) {
            Some(i) => {
                self.opened.remove(i);
                false
            }
            None => {
                self.opened.push(at);
                true
            }
        }
    }

    // Those things of a house that lie on or in the pieces with these keys (piece_key).
    pub fn things_on(&self, hx: i64, hy: i64, keys: &Vec<u32>) -> Vec<Thing> {
        let mut out = Vec::new();
        for h in self.houses.iter().filter(|h| h.hx == hx && h.hy == hy) {
            for t in h.things.iter().filter(|t| keys.contains(&t.piece)) {
                out.push(*t);
            }
        }
        out
    }

    // The thing of a house by its id, as it lies.
    pub fn thing(&self, hx: i64, hy: i64, id: u64) -> Option<Thing> {
        let h = self.houses.iter().find(|h| h.hx == hx && h.hy == hy)?;
        h.things.iter().find(|t| t.id == id).copied()
    }

    // `got` of it have been taken. Where it was, its drawer drawn out.
    pub fn took(&mut self, hx: i64, hy: i64, id: u64, got: u16) -> Option<(f64, f64)> {
        let h = self.houses.iter().position(|h| h.hx == hx && h.hy == hy)?;
        let i = self.houses[h].things.iter().position(|t| t.id == id)?;
        let t = self.houses[h].things[i];
        match self.gone.iter().position(|g| g.hx == hx && g.hy == hy && g.id == id) {
            Some(k) => self.gone[k].count += got,
            None => self.gone.push(Gone { hx: hx, hy: hy, id: id, count: got }),
        }
        if got == t.stack.count {
            self.houses[h].things.remove(i);
        } else {
            self.houses[h].things[i].stack.count -= got;
        }
        let open = self.houses[h].openings.iter().find(|o| o.key == t.piece).map_or(0.0, |o| o.swing);
        Some(if t.inside { t.out(open) } else { (t.x, t.y) })
    }

    // A thing on the ground, if it is near enough to (px, py) to be seen.
    pub fn draw_lying(&self, x: f64, y: f64, z: f64, stack: Stack, px: f64, py: f64, ox: f64, oy: f64, marked: bool, out: &mut Batch) {
        if (x - px).abs() > DRAW_RANGE || (y - py).abs() > DRAW_RANGE {
            return;
        }
        // each lies its own way, from where it is
        let turn = ((mix((x.floor() as i64) as u32, (y.floor() as i64) as u32) % 628) as f32) * 0.01;
        let q = &self.bounds[stack.item as usize];
        let t = Thing { x: x, y: y, z: z + 0.3, turn: turn, scale: 1.0, lean: false, tall: q.z1 - q.z0, lit: false, piece: NO_KEY, id: 0, stack: stack, inside: false, slide: (0.0, 0.0), front: (x, y) };
        draw_thing(out, &self.meshes[stack.item as usize], q, &t, ox, oy, 0, marked);
    }

    // The things and fronts, and what lies on the ground, as seen from (x, y), about (ox, oy); `marked`: what E would act on.
    pub fn draw(&self, x: f64, y: f64, ox: f64, oy: f64, marked: Option<&Target>, out: &mut Batch) {
        for l in self.lying.iter() {
            let aimed = marked.map_or(false, |m| m.key.what == ON_GROUND && m.key.n == l.id as u64);
            self.draw_lying(l.x, l.y, l.z, l.stack, x, y, ox, oy, aimed, out);
        }
        for h in self.houses.iter() {
            let far = INDOOR_RANGE + h.reach;
            let off = (h.mid_x - x).abs().max((h.mid_y - y).abs());
            if off > DRAW_RANGE {
                continue;
            }
            // the fronts, farther off than the things: no window shows a piece without them
            let shift = pt(h.ox - ox, 0.0, h.oy - oy);
            for o in h.openings.iter() {
                let plain = o.swing == 0.0 && off > NEAR_FRONTS + h.reach;
                append(out, if plain { &o.board } else { &o.mesh }, shift);
            }
            if off > far {
                continue;
            }
            for t in h.things.iter() {
                let aimed = marked.map_or(false, |m| m.key.what == IN_HOUSE && m.key.n == t.id && m.key.hx == h.hx && m.key.hy == h.hy);
                let item = t.stack.item as usize;
                let mut there = *t;
                if t.inside {
                    let open = h.openings.iter().find(|o| o.key == t.piece).map_or(0.0, |o| o.swing);
                    if open <= 0.0 {
                        continue;
                    }
                    let at = t.out(open);
                    there.x = at.0;
                    there.y = at.1;
                }
                draw_thing(out, &self.meshes[item], &self.bounds[item], &there, ox, oy, if t.lit { MAT_INDOOR | MAT_LIT } else { MAT_INDOOR }, aimed);
            }
        }
    }

    // Every thing of the houses, and of those on the ground of a shared world, within an arm of somebody.
    pub fn near_things(&self, who: &Seeker, out: &mut Vec<(Target, f64)>) {
        let (px, py, pz) = (who.x, who.y, who.z);
        for i in 0..self.lying.len() {
            let l = self.lying[i];
            if (l.x - px).abs() > loot::GROUND_REACH || (l.y - py).abs() > loot::GROUND_REACH {
                continue;
            }
            let key = Key { what: ON_GROUND, hx: 0, hy: 0, n: l.id as u64 };
            out.push((Target { key: key, thing: l.stack.item, index: i, x: l.x, y: l.y, z: l.z, rx: l.x, ry: l.y }, 6.0));
        }
        for h in self.houses.iter() {
            if (h.mid_x - px).abs() > h.reach + loot::REACH || (h.mid_y - py).abs() > h.reach + loot::REACH {
                continue;
            }
            for t in h.things.iter() {
                if (t.x - px).abs() > loot::REACH || (t.y - py).abs() > loot::REACH || t.z - pz < HAND_LOW || t.z - pz > HAND_HIGH {
                    continue;
                }
                let open = if t.inside { h.openings.iter().find(|o| o.key == t.piece).map_or(0.0, |o| o.swing) } else { 1.0 };
                if open < OPEN_ENOUGH {
                    continue;
                }
                let ((x, y), (rx, ry)) = t.grasp(open);
                let key = Key { what: IN_HOUSE, hx: h.hx, hy: h.hy, n: t.id };
                out.push((Target { key: key, thing: t.stack.item, index: 0, x: x, y: y, z: t.z, rx: rx, ry: ry }, t.tall));
            }
        }
    }

    // The things of the houses that somebody could take from where they stand, whichever way they face.
    pub fn takeable(&self, world: &World, who: &Seeker, out: &mut Vec<Key>, near_by: &mut Vec<Obstacle>) {
        let mut near: Vec<(Target, f64)> = Vec::new();
        self.near_things(who, &mut near);
        for i in 0..near.len() {
            let (t, tall) = near[i];
            if t.key.what == IN_HOUSE && reaches(world, who, IN_HOUSE, t.rx, t.ry, t.z, (tall * 0.6).max(4.0), near_by) {
                out.push(t.key);
            }
        }
    }

    // The piece that opens whose front one looks at, or else (`aim` None) the one before the player with the best score under `best`.
    fn find_front(&self, world: &World, who: &Seeker, aim: Option<&Aim>, best: f64, near_by: &mut Vec<Obstacle>) -> Option<(Target, f64)> {
        let (px, py, pz) = (who.x, who.y, who.z);
        let mut near: Vec<(Target, f64, f64)> = Vec::new(); // with its place along the view, and its height
        for h in self.houses.iter() {
            if (h.mid_x - px).abs() > h.reach + loot::REACH || (h.mid_y - py).abs() > h.reach + loot::REACH {
                continue;
            }
            for o in h.openings.iter() {
                let (x, y, z) = o.handle();
                if (x - px).abs() > loot::REACH || (y - py).abs() > loot::REACH || o.z - pz < HAND_LOW || o.z - pz > HAND_HIGH {
                    continue;
                }
                // one stands before it, not behind
                if (px - o.cx) * o.fx + (py - o.cy) * o.fy < o.size().1 * 0.5 {
                    continue;
                }
                let along = match aim {
                    Some(a) => match o.hit(a.eye, a.look) {
                        Some(t) => t,
                        None => continue,
                    },
                    None => 0.0,
                };
                let key = Key { what: ON_FRONT, hx: h.hx, hy: h.hy, n: o.key as u64 };
                near.push((Target { key: key, thing: o.piece.kind, index: 0, x: x, y: y, z: z, rx: x, ry: y }, along, o.piece.height));
            }
        }
        near.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut score = best;
        let mut found = None;
        for i in 0..near.len() {
            let (t, _along, _tall) = near[i];
            if aim.is_some() {
                if distance_to(t.x, t.y, px, py) <= loot::REACH && reaches(world, who, t.key.what, t.x, t.y, t.z, 0.0, near_by) {
                    return Some((t, -1.0));
                }
            } else if let Some(s) = score_at(world, who, &t, 0.0, score, near_by) {
                score = s;
                found = Some((t, s));
            }
        }
        found
    }

    // The best of `things` that is in the piece whose front `front` is and can be taken; None while it is shut.
    fn find_inside(&self, world: &World, who: &Seeker, front: &Target, things: &Vec<(Target, f64)>, near_by: &mut Vec<Obstacle>) -> Option<Target> {
        let mut best = 1.0e12;
        let mut found = None;
        for i in 0..things.len() {
            let (t, tall) = things[i];
            if t.key.what != IN_HOUSE || t.key.hx != front.key.hx || t.key.hy != front.key.hy {
                continue;
            }
            let mut inside = false;
            for h in self.houses.iter() {
                if h.hx == t.key.hx && h.hy == t.key.hy {
                    inside = h.things.iter().any(|q| q.id == t.key.n && q.inside && q.piece as u64 == front.key.n);
                }
            }
            if !inside {
                continue;
            }
            if let Some(s) = score_at(world, who, &t, tall, best, near_by) {
                best = s;
                found = Some(t);
            }
        }
        found
    }

    // What of `things` (with how tall each is), of the fronts and of `bodies` E would act on, and its score: what the camera looks at, else the
    // nearest and most in front.
    pub fn find_target(&self, world: &World, who: &Seeker, aim: &Aim, things: &Vec<(Target, f64)>, bodies: &Vec<Target>, near_by: &mut Vec<Obstacle>) -> (Option<Target>, f64) {
        let mut best: Option<Target> = None;
        let mut near = 1.0e12;
        for i in 0..things.len() {
            let (t, tall) = things[i];
            if let Some(off) = aimed(aim, t.x, t.y, t.z + tall * 0.5) {
                if off < near && t.z - who.z >= HAND_LOW && t.z - who.z <= HAND_HIGH && reaches(world, who, t.key.what, t.rx, t.ry, t.z, (tall * 0.6).max(4.0), near_by) {
                    near = off;
                    best = Some(t);
                }
            }
        }
        if best.is_some() {
            // nothing else is nearer than what one looks at
            return (best, -1.0);
        }
        if let Some((t, s)) = self.find_front(world, who, Some(aim), 1.0e12, near_by) {
            // one that stands open is emptied before it is shut
            let inside = self.find_inside(world, who, &t, things, near_by);
            return (Some(inside.unwrap_or(t)), s);
        }
        for i in 0..things.len() {
            let (t, tall) = things[i];
            if let Some(s) = score_at(world, who, &t, tall, near, near_by) {
                near = s;
                best = Some(t);
            }
        }
        for t in bodies.iter() {
            if let Some(s) = score_at(world, who, t, 10.0, near, near_by) {
                near = s;
                best = Some(*t);
            }
        }
        if best.is_none() {
            if let Some((t, s)) = self.find_front(world, who, None, near, near_by) {
                let inside = self.find_inside(world, who, &t, things, near_by);
                return (Some(inside.unwrap_or(t)), s);
            }
        }
        (best, near)
    }
}

pub fn house_key(s: &HouseSpec) -> (i64, i64) {
    (s.lcx.floor() as i64, s.lcy.floor() as i64)
}

// The word for a piece that opens, in a prompt.
pub fn piece_word(kind: u8) -> &'static str {
    match kind {
        loot::WARDROBE => "wardrobe",
        loot::FRIDGE => "fridge",
        loot::DRESSER => "dresser",
        loot::NIGHTSTAND => "nightstand",
        loot::TV => "TV stand",
        loot::COUNTER | loot::SINK => "cupboard",
        _ => "shoe cabinet",
    }
}

pub fn reach_of(what: u8) -> f64 {
    if what == ON_BODY {
        loot::BODY_REACH
    } else if what == IN_CRATE {
        loot::CRATE_REACH
    } else if what == ON_GROUND {
        loot::GROUND_REACH
    } else {
        loot::REACH
    }
}

pub fn distance_to(x: f64, y: f64, px: f64, py: f64) -> f64 {
    ((x - px) * (x - px) + (y - py) * (y - py)).sqrt()
}

// Can somebody who is not the player (survive_npcday.rs), feet at (x, y, z), get at thing `t`, with what it is behind open: within an arm and `slack`
// more, and nothing between?
pub(crate) fn arm_reaches(world: &World, t: &Thing, x: f64, y: f64, z: f64, slack: f64, near_by: &mut Vec<Obstacle>) -> bool {
    let (at, to) = t.grasp(1.0);
    if distance_to(at.0, at.1, x, y) > loot::REACH + slack || t.z - z < HAND_LOW || t.z - z > HAND_HIGH {
        return false;
    }
    let d = distance_to(to.0, to.1, x, y);
    let back = if d > 6.0 { 3.0 / d } else { 0.0 };
    world.sight_blocked([x, y, z + EYE], [to.0 + (x - to.0) * back, to.1 + (y - to.1) * back, t.z + (t.tall * 0.6).max(4.0)], near_by).is_none()
}

// May the player reach (x, y, z), `level` above or below the feet at most? A clear line from its eyes, to a point a little on this
// side of it.
fn reaches(world: &World, who: &Seeker, what: u8, x: f64, y: f64, z: f64, up: f64, near_by: &mut Vec<Obstacle>) -> bool {
    let (px, py, pz) = (who.x, who.y, who.z);
    let d = distance_to(x, y, px, py);
    if d > reach_of(what) {
        return false;
    }
    let back = if d > 6.0 { 3.0 / d } else { 0.0 };
    let to = [x + (px - x) * back, y + (py - y) * back, z + up];
    world.sight_blocked([px, py, pz + EYE], to, near_by).is_none()
}

// May a target be acted on from where the player stands? Its score (less is better), or None. `tall`: of the thing.
fn score_at(world: &World, who: &Seeker, t: &Target, tall: f64, best: f64, near_by: &mut Vec<Obstacle>) -> Option<f64> {
    let (px, py, pz) = (who.x, who.y, who.z);
    let rise = t.z - pz;
    if (t.key.what == ON_BODY && rise.abs() > BODY_LEVEL) || rise < HAND_LOW || rise > HAND_HIGH {
        return None;
    }
    let d = distance_to(t.x, t.y, px, py);
    if d > reach_of(t.key.what) {
        return None;
    }
    let mut facing = if d < 12.0 { 1.0 } else { who.facing(t.x - px, t.y - py, d) };
    let at_feet = t.key.what != ON_BODY && d <= AT_FEET && rise < 8.0;
    if at_feet || (t.key.what == ON_GROUND && d <= BESIDE && facing > 0.0) {
        facing = facing.max(FACING); // one need not turn round for what one stands on
    }
    let mut s = score_of(d, facing)?;
    if at_feet {
        s -= AT_FEET;
    }
    if s >= best || !reaches(world, who, t.key.what, t.rx, t.ry, t.z, (tall * 0.6).max(4.0), near_by) {
        return None;
    }
    Some(s)
}

// What the middle of the view is on: how far off the line through it (x, y, z) is, if near enough to count.
fn aimed(aim: &Aim, x: f64, y: f64, z: f64) -> Option<f64> {
    let d = [x - aim.eye[0], y - aim.eye[1], z - aim.eye[2]];
    let along = d[0] * aim.look[0] + d[1] * aim.look[1] + d[2] * aim.look[2];
    if along <= 0.0 {
        return None;
    }
    let off = [d[0] - aim.look[0] * along, d[1] - aim.look[1] * along, d[2] - aim.look[2] * along];
    let off = (off[0] * off[0] + off[1] * off[1] + off[2] * off[2]).sqrt();
    if off <= AIM_SPREAD + along * AIM_WIDEN {
        Some(off)
    } else {
        None
    }
}

// Where a vertex (x, y, z) of an item's mesh (in its own measures) is of a thing lying there, about (ox, oy).
pub fn place_vertex(t: &Thing, q: &Bounds, x: f64, y: f64, z: f64) -> (f64, f64, f64) {
    let (c, s) = (cos(t.turn) as f64, sin(t.turn) as f64);
    let across = y - (q.y0 + q.y1) * 0.5;
    if t.lean {
        // its length goes up and into the wall, its height out from it
        let (lc, ls) = (cos(LEAN) as f64, sin(LEAN) as f64);
        let along = (x - q.x0) * t.scale;
        let up = (z - q.z0) * t.scale;
        let into = along * lc - up * ls;
        return (t.x + c * into - s * across * t.scale, t.y + s * into + c * across * t.scale, t.z + along * ls + up * lc);
    }
    let along = (x - (q.x0 + q.x1) * 0.5) * t.scale;
    let across = across * t.scale;
    (t.x + c * along - s * across, t.y + s * along + c * across, t.z + (z - q.z0) * t.scale)
}

// A thing's triangles about (ox, oy); `marked`: it is what E would take, and is brighter.
pub fn draw_thing(out: &mut Batch, mesh: &Batch, q: &Bounds, t: &Thing, ox: f64, oy: f64, mats: u8, marked: bool) {
    let unit = pt(1.0, 0.0, 0.0).x as f64;
    let base = out.positions.len() as u32;
    for v in mesh.positions.iter() {
        let (x, y, z) = place_vertex(t, q, v.x as f64 / unit, v.z as f64 / unit, v.y as f64 / unit);
        out.add_vertex(pt(x - ox, z, y - oy));
    }
    let white = Color::rgb(255, 250, 225);
    for i in 0..mesh.colors.len() {
        out.mat = mesh.mats[i] | mats;
        let col = if marked { mesh.colors[i].mix(white, 0.32) } else { mesh.colors[i] };
        out.add_tri(base + mesh.indices[3 * i], base + mesh.indices[3 * i + 1], base + mesh.indices[3 * i + 2], col);
    }
    out.mat = MAT_PLAIN;
}

// The pieces of an open house that open, all shut.
fn openings(h: &HouseWalk, plan: &HousePlan, pieces: &Vec<Piece>) -> Vec<Opening> {
    let mut out: Vec<Opening> = Vec::new();
    if !h.hollow {
        return out;
    }
    let s = &h.spec;
    let lit = nightlights::lit_rooms(h, plan);
    let (px, py) = housewalk::to_world(s, h.a0, h.f0);
    let at = Place { x: px - s.lcx, y: py - s.lcy, ux: -s.fy, uy: s.fx, vx: s.fx, vy: s.fy, z: h.floor_z(0), storey: crate::sites::storey(s.civic), used: roomuse::HOME };
    for n in 0..pieces.len() {
        let p = pieces[n];
        if p.state == REMOVED || !furniture::opens(p.kind) || p.floor >= h.storeys {
            continue;
        }
        let (a, f) = (h.a0 + p.x, h.f0 + p.y);
        let (cx, cy) = housewalk::to_world(s, a, f);
        let (fx, fy) = front_of(p.turn);
        let light = if nightlights::lit_at(&lit, h, plan, p.floor, a, f) { MAT_INDOOR | MAT_LIT } else { MAT_INDOOR };
        let z = h.floor_z(0) + furniture::piece_box(&p, at.storey).z0;
        out.push(Opening { key: piece_key(n, &p), piece: p, cx: cx, cy: cy, z: z, fx: -s.fy * fx + s.fx * fy, fy: s.fx * fx + s.fy * fy, swing: 0.0, at: Place { used: roomuse::of(s, &p), ..at }, light: light, mesh: Batch::new(), board: Batch::new() });
    }
    out
}

// May somebody with the feet at `who` pick up what lies on the ground at `at`?
pub fn reaches_ground(world: &World, who: (f64, f64, f64), at: (f64, f64, f64), near_by: &mut Vec<Obstacle>) -> bool {
    let ((x, y, z), (tx, ty, tz)) = (who, at);
    let d = distance_to(tx, ty, x, y);
    if d > loot::GROUND_REACH + SLACK || tz - z < HAND_LOW - SLACK || tz - z > HAND_HIGH + SLACK {
        return false;
    }
    let back = if d > 6.0 { 3.0 / d } else { 0.0 };
    world.sight_blocked([x, y, z + EYE], [tx + (x - tx) * back, ty + (y - ty) * back, tz + 4.0], near_by).is_none()
}

// ---- the server's side: one house as its seed has it, for a wish of somebody in it

pub struct Stock {
    pub lot_x: u64,
    pub lot_y: u64,
    pub seed: u32,
    stamp: u32, // of its furniture
    things: Vec<Thing>,
    fronts: Vec<Opening>,
}

impl Stock {
    // None while its house has no rooms.
    pub fn lay(world: &World, lot_x: u64, lot_y: u64, seed: u32, bounds: &Vec<Bounds>) -> Option<Stock> {
        let (h, plan) = laid_house(world, lot_x, lot_y)?;
        let slot = &world.plans[plan];
        let mut things: Vec<Thing> = Vec::new();
        lay_house_with(seed, h, &slot.plan, &slot.pieces, bounds, true, &mut things);
        Some(Stock { lot_x: lot_x, lot_y: lot_y, seed: seed, stamp: furniture_stamp(&slot.pieces), things: things, fronts: openings(h, &slot.plan, &slot.pieces) })
    }

    pub fn thing(&self, id: u64) -> Option<Thing> {
        self.things.iter().find(|t| t.id == id).copied()
    }

    // May somebody with the feet at (x, y, z) take the thing `id`, or work the front `id`? What it is behind has to stand open; that is for the caller
    // to know (Thing::behind).
    pub fn reaches(&self, world: &World, id: u64, x: f64, y: f64, z: f64, near_by: &mut Vec<Obstacle>) -> bool {
        let (at, eye_to, bottom, up) = if id & FRONT_ID != 0 && id >> 63 == 0 {
            let o = match self.fronts.iter().find(|o| o.key as u64 == id & !FRONT_ID) {
                Some(o) => o,
                None => return false,
            };
            if (x - o.cx) * o.fx + (y - o.cy) * o.fy < o.size().1 * 0.5 - SLACK {
                return false;
            }
            let (hx, hy, hz) = o.handle();
            ((hx, hy), (hx, hy), o.z, hz - o.z)
        } else {
            match self.thing(id) {
                Some(t) => {
                    let (at, to) = t.grasp(1.0);
                    (at, to, t.z, (t.tall * 0.6).max(4.0))
                }
                None => return false,
            }
        };
        if distance_to(at.0, at.1, x, y) > loot::REACH + SLACK || bottom - z < HAND_LOW - SLACK || bottom - z > HAND_HIGH + SLACK {
            return false;
        }
        let d = distance_to(eye_to.0, eye_to.1, x, y);
        let back = if d > 6.0 { 3.0 / d } else { 0.0 };
        let to = [eye_to.0 + (x - eye_to.0) * back, eye_to.1 + (y - eye_to.1) * back, bottom + up];
        world.sight_blocked([x, y, z + EYE], to, near_by).is_none()
    }
}

// The house of a lot and its plan's place, if its rooms are there.
fn laid_house(world: &World, lot_x: u64, lot_y: u64) -> Option<(&HouseWalk, usize)> {
    let area = DoorName { lot_x: lot_x, lot_y: lot_y, n: 0 }.area()?;
    let (x, y) = (f64::from_bits(lot_x), f64::from_bits(lot_y));
    for dy in -1..2 {
        for dx in -1..2 {
            let slot = match world.get(area[0] + dx, area[1] + dy) {
                Some(i) => i,
                None => continue,
            };
            for h in world.slots[slot].open.iter() {
                if h.spec.lcx == x && h.spec.lcy == y {
                    let p = housewalk::find_plan(&world.plans, &h.spec)?;
                    return if world.plans[p].ready() { Some((h, p)) } else { None };
                }
            }
        }
    }
    None
}

// The houses laid out last.
pub struct Stocks {
    bounds: Vec<Bounds>,
    list: Vec<Stock>, // the one asked for last is at the end
}

const STOCKS_MOST: usize = 48;

impl Stocks {
    pub fn new() -> Stocks {
        Stocks { bounds: item_meshes().1, list: Vec::new() }
    }

    // The house of a lot as this seed has it; None while it has no rooms.
    pub fn of(&mut self, world: &World, lot_x: u64, lot_y: u64, seed: u32) -> Option<&Stock> {
        let (_, plan) = laid_house(world, lot_x, lot_y)?;
        let stamp = world.plans[plan].laid;
        let had = self.list.iter().position(|s| s.lot_x == lot_x && s.lot_y == lot_y);
        let s = match had.map(|i| self.list.remove(i)) {
            Some(s) if s.seed == seed && s.stamp == stamp => s,
            _ => Stock::lay(world, lot_x, lot_y, seed, &self.bounds)?,
        };
        if self.list.len() >= STOCKS_MOST {
            self.list.remove(0);
        }
        self.list.push(s);
        self.list.last()
    }
}

// The triangles of `from`, moved by `by`.
fn append(out: &mut Batch, from: &Batch, by: Vec3) {
    let base = out.positions.len() as u32;
    for v in from.positions.iter() {
        out.add_vertex(*v + by);
    }
    for i in 0..from.colors.len() {
        out.mat = from.mats[i];
        out.add_tri(base + from.indices[3 * i], base + from.indices[3 * i + 1], base + from.indices[3 * i + 2], from.colors[i]);
    }
    out.mat = MAT_PLAIN;
}
