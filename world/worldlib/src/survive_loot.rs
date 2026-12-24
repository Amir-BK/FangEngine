// survive_loot - the things that lie about in houses and are picked up one by one, the searching of bodies, the container window's
// state, and the things lying on the ground. Rules: survival::loot; where a thing lies: spots.rs. Owner: the loot slice.
//
// What a room holds is rolled from its seed (the world's, the house's, the storey and the room), so it does not depend on what was
// visited first, and so is where each thing lies. The things of the open houses round the player are laid out in `houses`; that is
// worked out again from the plan whenever the house is back or its furniture changes, so only what was taken is kept (`taken`).
// A thing goes with the piece it lies on: a piece that an edit file removes takes the untaken things on it with it (and the undoing of
// that brings them back); what was taken stays taken. The things on the open ground (and what was dropped) are in `ground`.

use fang::batch::{Batch, MAT_INDOOR, MAT_LIT, MAT_PLAIN};
use fang::color::Color;
use fang::math::{atan2, cos, sin, Vec3};
use fang::rng::Rng;
use survival::bag::Stack;
use survival::foe::FoeKind;
use survival::item;
use survival::loot::{self, Rolled};
use survival::weapon;
use worldgen::furnish::front_of;
use worldgen::furnish::{stands_on, Piece, NO_ROOM, PLACED, REMOVED, TABLE_LAMP};
use worldgen::houseplan::{HousePlan, ROOM_HALL};

use crate::furniture::{self, Place};
use crate::doors;
use crate::gfx::Pal;
use crate::character::Boom;
use crate::character::Character;
use crate::fingerprint::Mix;
use crate::housechange::{self, HouseChange};
use crate::housewalk::{self, HouseWalk};
use crate::nightlights;
use crate::shapes::{prism, pt, quad_pts};
use crate::spots::{self, Bounds, Home, Laid, LEAN, NO_PIECE};
use crate::survive::{Aim, EventKind, Step, Survival};
use crate::survive_foes::Body;
use crate::town::HouseSpec;
use crate::world::World;

const EYE: f64 = 40.0; // what one sees from, above the feet
const DOOR_FIRST: f64 = 30.0; // a door may be this much farther than what else E would work, and still goes first
const START_ROUND: f64 = 400.0; // of the things that lie about a new life's start
const BODY_LESS: f64 = 0.25; // what the camera looks at goes before what the figure faces
const FACING: f64 = 0.4; // the cosine of how far to the side a thing may be and still be "in front"
const TURN_COST: f64 = 40.0; // so much farther counts a thing that far to the side as one ahead
const BESIDE: f64 = 56.0; // and this near one need only not have it behind one
const AT_FEET: f64 = 30.0; // a thing on the ground this near comes before the cupboard beside it
const HAND_LOW: f64 = -14.0; // how far below and above the feet a hand reaches
const HAND_HIGH: f64 = 70.0;
const OPEN_ENOUGH: f64 = 0.6; // of a front's swing: what is behind it can be taken
const BODY_LEVEL: f64 = 30.0; // a body is on the player's own floor
const AIM_SPREAD: f64 = 7.0; // so near the middle of the view a thing is what one looks at, and so much more per unit of distance
const AIM_WIDEN: f64 = 0.015;
const GRACE: f64 = 0.25; // seconds after E in which the figure may still be coming to a stop
const DRAW_RANGE: f64 = 1500.0; // things on the ground
const INDOOR_RANGE: f64 = 800.0; // and in a house, from its middle beyond its reach
const NEAR_FRONTS: f64 = 500.0; // a shut piece farther off than this (beyond the house's reach) is one board
const HOUSES_A_STEP: u32 = 2; // so many houses have their things laid out in one step

const ON_GROUND: u8 = 0;
const IN_HOUSE: u8 = 1;
const ON_BODY: u8 = 2;
const ON_FRONT: u8 = 3; // a piece that opens (Key::n is its piece_key)
const IN_CRATE: u8 = 4; // survive_crate.rs
pub const NO_KEY: u32 = u32::MAX; // Thing::piece of one on the floor

#[derive(Clone, Copy)]
pub struct Ground {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub stack: Stack,
}

pub struct Search {
    pub done: f64, // seconds
    pub need: f64,
}

pub struct Container {
    pub title: &'static str,
    pub items: Vec<Stack>,
}

// A dead zombie that can be searched.
#[derive(Clone, Copy)]
pub struct BodyRef {
    pub id: u32,
    pub kind: FoeKind,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

// What names a source or a target for good.
#[derive(Clone, Copy, PartialEq)]
struct Key {
    what: u8,
    hx: i64,
    hy: i64,
    n: u64,
}

// What E would act on, at (x, y, z).
#[derive(Clone, Copy)]
struct Target {
    key: Key,
    thing: u8, // the item, or the body's kind
    index: usize, // into ground, for a thing there
    x: f64,
    y: f64,
    z: f64,
    rx: f64, // where a line from the eye must get to: the thing, or the front it lies behind
    ry: f64,
}

struct Stored {
    key: Key,
    items: Vec<Stack>,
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
    fn size(&self) -> (f64, f64) {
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
    fn handle(&self) -> (f64, f64, f64) {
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
    hx: i64,
    hy: i64,
    mid_x: f64,
    mid_y: f64,
    reach: f64,
    stamp: u32, // of the furniture they were laid on
    pub things: Vec<Thing>,
    pub openings: Vec<Opening>,
    ox: f64, // the lot's place, which the openings' meshes are about
    oy: f64,
}

// How many of a thing of a house have been taken.
#[derive(Clone, Copy)]
struct Gone {
    hx: i64,
    hy: i64,
    id: u64,
    count: u16,
}

pub struct Loot {
    pub ground: Vec<Ground>,
    pub search: Option<Search>,       // under way
    pub container: Option<Container>, // open in its window
    pub bodies: Vec<BodyRef>,         // more of them than the foes' own, for checks
    stored: Vec<Stored>,              // every searched body, with what is left in it
    pub houses: Vec<HouseThings>,     // the things of the open houses round the player
    gone: Vec<Gone>,                  // what was taken out of them
    opened: Vec<(i64, i64, u32)>,     // the pieces that stand open, by house and piece_key
    meshes: Vec<Batch>,               // of every item, as shape() makes it at the origin
    pub bounds: Vec<Bounds>,          // and what each takes up
    started: bool,                    // the things near the start are there
    target: Option<Target>,           // what E would do
    source: Option<Target>,           // of the search or the window
    pending: Vec<Stack>,              // what the search under way will find
    from_x: f64,                      // where it began
    from_y: f64,
    noises: u32,
    closed: bool, // the window was closed in this step: E does not open it again
}

impl Loot {
    // For Game::fingerprint.
    pub(crate) fn mix(&self, m: &mut Mix) {
        for g in self.ground.iter() {
            m.long(g.x);
            m.long(g.y);
            m.long(g.z);
            m.stack(&g.stack);
        }
        if let Some(s) = &self.search {
            m.long(s.done);
            m.long(s.need);
        }
        if let Some(c) = &self.container {
            for i in c.items.iter() {
                m.stack(i);
            }
        }
        for s in self.stored.iter() {
            m.int(s.key.n as i64);
            for i in s.items.iter() {
                m.stack(i);
            }
        }
        for h in self.houses.iter() {
            m.int(h.hx);
            m.int(h.hy);
            for t in h.things.iter() {
                m.long(t.x);
                m.long(t.y);
                m.long(t.z);
                m.stack(&t.stack);
            }
        }
        for g in self.gone.iter() {
            m.int(g.hx);
            m.int(g.hy);
            m.int(g.id as i64);
            m.int(g.count as i64);
        }
        for o in self.opened.iter() {
            m.int(o.0);
            m.int(o.1);
            m.int(o.2 as i64);
        }
    }

    pub fn new() -> Loot {
        let (meshes, bounds) = item_meshes();
        Loot { ground: Vec::new(), search: None, container: None, bodies: Vec::new(), stored: Vec::new(), houses: Vec::new(), gone: Vec::new(), opened: Vec::new(), meshes: meshes, bounds: bounds, started: false, target: None, source: None, pending: Vec::new(), from_x: 0.0, from_y: 0.0, noises: 0, closed: false }
    }

    fn gone_of(&self, hx: i64, hy: i64, id: u64) -> u16 {
        for g in self.gone.iter() {
            if g.hx == hx && g.hy == hy && g.id == id {
                return g.count;
            }
        }
        0
    }

    fn is_open(&self, hx: i64, hy: i64, key: u32) -> bool {
        self.opened.iter().any(|o| o.0 == hx && o.1 == hy && o.2 == key)
    }

    fn stored_at(&self, key: Key) -> Option<usize> {
        for i in 0..self.stored.len() {
            if self.stored[i].key == key {
                return Some(i);
            }
        }
        None
    }
}

fn mix(a: u32, b: u32) -> u32 {
    let mut h = a ^ b.wrapping_mul(0x9E3779B1);
    h ^= h >> 16;
    h = h.wrapping_mul(0x85EBCA6B);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2AE35);
    h ^ (h >> 16)
}

// The seed of one room of a house: `house` is the house's own loot seed (Survival::house_loot_seed).
pub fn room_seed(house: u32, floor: usize, room: usize) -> u32 {
    mix(mix(house, floor as u32 + 1), room as u32 + 101)
}

// What room `room` of storey `floor` holds, `kind` being its houseplan kind and `pieces` the house's furniture. `at` is an index
// into `pieces`, or loot::NOWHERE for a thing on the floor. A piece an edit file removed counts here all the same, so that the others
// hold what they held; what falls to it cannot be got at. One a file placed does not count (placed_things has its contents), nor does
// a table lamp, which holds nothing: the rolls go by how many pieces there are.
pub fn room_things(house: u32, pieces: &Vec<Piece>, floor: usize, room: usize, kind: u8, out: &mut Vec<Rolled>) {
    let mut own: Vec<usize> = Vec::new();
    let mut kinds: Vec<u8> = Vec::new();
    for i in 0..pieces.len() {
        if pieces[i].floor == floor && pieces[i].room == room && pieces[i].state != PLACED && pieces[i].kind != TABLE_LAMP {
            own.push(i);
            kinds.push(pieces[i].kind);
        }
    }
    roll_for(room_seed(house, floor, room), kind, &kinds, out);
    for i in 0..out.len() {
        if out[i].at != loot::NOWHERE {
            out[i].at = own[out[i].at];
        }
    }
}

// The same for a room of the building `civic`: nothing in a flat that has been cleared out (flats.rs).
pub fn things_in(civic: u8, house: u32, pieces: &Vec<Piece>, floor: usize, room: usize, kind: u8, out: &mut Vec<Rolled>) {
    room_things(house, pieces, floor, room, kind, out);
    if crate::flats::is(civic) && crate::flats::cleared(house, floor, room) {
        out.clear();
    }
}

// What a piece a file placed holds, as `at` 0: by its house, storey, kind and place alone, so that no other line changes it. `kind`
// is the houseplan kind of its room, as if it were the only piece there.
pub fn placed_things(house: u32, p: &Piece, kind: u8, out: &mut Vec<Rolled>) {
    roll_for(mix(house, place_hash(p)), kind, &vec![p.kind], out);
}

// The houseplan kind a piece a file placed is rolled as: a public building's by the building, wherever in it it stands; a house's by
// its room's kind, a hall's if it is in none.
pub fn placed_room_kind(spec: &HouseSpec, plan: &HousePlan, p: &Piece) -> u8 {
    if !worldgen::civic::homes(spec.civic) {
        crate::civic::SERVICE + spec.civic
    } else if p.room == NO_ROOM {
        ROOM_HALL
    } else {
        plan.floors[p.floor].rooms[p.room].kind
    }
}

fn place_hash(p: &Piece) -> u32 {
    let tenth = |v: f64| (v * 10.0).round() as i64 as u32;
    mix(mix(mix(p.floor as u32 + 1, p.kind as u32 + 1), tenth(p.x)), tenth(p.y))
}

// The number a piece's contents are kept under (Key::n): its place in the house's list for one of the seed's; for one a file placed,
// whose place in the list goes by the other lines, its storey, kind and place, with the top bit set.
pub fn piece_key(n: usize, p: &Piece) -> u32 {
    if p.state == PLACED {
        0x8000_0000 | place_hash(p)
    } else {
        n as u32
    }
}

// Where the piece kept under `key` is in the list now.
fn piece_of(pieces: &Vec<Piece>, key: u32) -> Option<usize> {
    for n in 0..pieces.len() {
        if piece_key(n, &pieces[n]) == key {
            return Some(n);
        }
    }
    None
}

// A shop's, a diner's and a station's rooms hold several things, each on a piece of its own: 3 to 6 in a shop, most of them on its
// floor, and 2 to 4 in a diner or a station's kiosk. False for a room of no such building.
fn premises_loot(seed: u32, kind: u8, kinds: &Vec<u8>, out: &mut Vec<Rolled>) -> bool {
    use crate::barn::HALL;
    use crate::lodge;
    use crate::premises::{BACKROOM, DINING, KIOSK, KITCHEN, LAVATORY, OFFICE, SALES, STOREROOM};
    let (least, more, list): (u32, u32, &[item::ItemId]) = match kind {
        SALES => (2, 2, &[item::BEANS, item::SOUP, item::CRACKERS, item::CHIPS, item::CHOCOLATE, item::CEREAL, item::PEANUT_BUTTER, item::WATER, item::WATER, item::SODA, item::SODA, item::SOAP, item::BATTERIES, item::TAPE]),
        STOREROOM => (1, 2, &[item::BEANS, item::SOUP, item::RATION_BAR, item::WATER, item::SOAP, item::BATTERIES, item::TAPE, item::FIRE_BOTTLE]),
        OFFICE => (0, 2, &[item::BATTERIES, item::TAPE, item::CHOCOLATE]),
        DINING => (1, 1, &[item::WATER, item::SODA, item::BREAD, item::APPLE]),
        KITCHEN => (1, 2, &[item::BREAD, item::SOUP, item::BEANS, item::CHEESE, item::JAM, item::WATER, item::KNIFE]),
        LAVATORY => (0, 2, &[item::SOAP]),
        KIOSK => (1, 2, &[item::TAPE, item::BATTERIES, item::CHOCOLATE, item::CHIPS, item::CRACKERS, item::WATER, item::SODA]),
        BACKROOM => (1, 2, &[item::SCRAP, item::SCRAP, item::TAPE, item::BATTERIES, item::WATER, item::FIRE_BOTTLE]),
        // a barn's: what a farm mends things with, and a hatchet now and then
        HALL => (2, 3, &[item::TWINE, item::TWINE, item::TWINE, item::SCRAP, item::SCRAP, item::SCRAP, item::TAPE, item::TAPE, item::CLOTH, item::CLOTH, item::CLOTH, item::FIRE_BOTTLE, item::HATCHET]),
        // the ski lodge's: what a kiosk sold and guests left behind, and what is needed on a mountain
        lodge::HALL => (2, 3, &[item::CHOCOLATE, item::CHOCOLATE, item::SOUP, item::CRACKERS, item::PEANUT_BUTTER, item::WATER, item::SODA, item::CLOTH]),
        lodge::SKIS => (2, 2, &[item::BANDAGE, item::BANDAGE, item::MEDKIT, item::TWINE, item::TAPE, item::CLOTH, item::CLOTH, item::SCRAP]),
        _ => return false,
    };
    let mut on: Vec<usize> = Vec::new();
    for i in 0..kinds.len() {
        if loot::searchable(kinds[i]) {
            on.push(i);
        }
    }
    if on.is_empty() {
        return true;
    }
    let count = ((least + mix(seed, 713) % more) as usize).min(on.len());
    let first = mix(seed, 714) as usize % on.len();
    for n in 0..count {
        let pick = list[mix(seed, 720 + n as u32) as usize % list.len()];
        let at = on[(first + n * (on.len() / count)) % on.len()];
        out.push(Rolled { stack: Stack { item: pick, count: item::def(pick).pickup }, at: at });
    }
    true
}

// The roll of one seed over a list of pieces of the kinds `kinds` in a room of houseplan kind `kind`: `at` indexes `kinds`.
fn roll_for(seed: u32, kind: u8, kinds: &Vec<u8>, out: &mut Vec<Rolled>) {
    if kind >= crate::civic::SERVICE {
        use worldgen::civic::{FIRE, POLICE, POWER, SCHOOL};
        use worldgen::outposts::{BASE, LAB, NUCLEAR, PRISON, WATCH};
        out.clear();
        if premises_loot(seed, kind, kinds, out) {
            return;
        }
        let roll = mix(seed, 713) % 100;
        if roll >= 68 {
            return;
        }
        let pick = match kind - crate::civic::SERVICE {
            POLICE => if roll < 6 { item::PISTOL } else if roll < 40 { item::AMMO_9 } else if roll < 45 { item::SMG } else { item::BANDAGE },
            FIRE => if roll < 12 { item::HATCHET } else if roll < 22 { item::MEDKIT } else { item::BANDAGE },
            SCHOOL => if roll < 20 { item::TAPE } else if roll < 42 { item::WATER } else { item::CRACKERS },
            POWER | NUCLEAR => if roll < 25 { item::BATTERIES } else if roll < 42 { item::TAPE } else { item::SCRAP },
            LAB => if roll < 14 { item::MEDKIT } else if roll < 44 { item::BANDAGE } else { item::SOAP },
            PRISON => if roll < 8 { item::KNIFE } else if roll < 35 { item::CLOTH } else { item::BEANS },
            BASE => if roll < 4 {
                item::MOSIN
            } else if roll < 10 {
                if roll < 7 { item::TACTICAL_PACK } else { item::BOONIE }
            } else if roll < 31 {
                item::AMMO_308
            } else if roll < 39 {
                item::SMG
            } else {
                item::MRE
            },
            WATCH | crate::sites::CONTROL => if roll < 28 { item::BATTERIES } else { item::WATER },
            crate::sites::HANGAR => if roll < 24 { item::TAPE } else if roll < 38 { item::BATTERIES } else { item::SCRAP },
            crate::sites::GATEHOUSE => if roll < 20 { item::AMMO_9 } else if roll < 40 { item::BATTERIES } else { item::WATER },
            crate::sites::STORE => if roll < 6 { item::AMMO_308 } else if roll < 26 { item::MRE } else if roll < 44 { item::TAPE } else { item::SCRAP },
            _ => return,
        };
        for n in 0..kinds.len() {
            let i = (n + mix(seed, 714) as usize) % kinds.len();
            if loot::searchable(kinds[i]) {
                out.push(Rolled { stack: Stack { item: pick, count: item::def(pick).pickup }, at: i });
                break;
            }
        }
        return;
    }
    loot::room_loot(seed, kind, kinds, out);
    // Keep the room's food budget. Where it landed determines what keeps there.
    for i in 0..out.len() {
        let at = out[i].at;
        let piece = if at == loot::NOWHERE { 0 } else { kinds[at] };
        let pick = mix(seed, 511 + i as u32) % 100;
        if item::def(out[i].stack.item).kind == item::Kind::Food && pick < 55 {
            if piece == loot::FRIDGE {
                out[i].stack.item = if pick < 32 { item::CHEESE } else { item::PEAR };
            } else if piece == loot::COUNTER {
                out[i].stack.item = if pick < 24 { item::JAM } else { item::BREAD };
            } else if kind == worldgen::houseplan::ROOM_KITCHEN || piece == loot::TABLE {
                out[i].stack.item = if pick < 30 { item::BREAD } else { item::PEAR };
            }
        }
    }
    // One independent chance per room. Prefer the furniture that normally holds the supply.
    if mix(seed, 710) % 100 < 26 {
        let start = (mix(seed, 711) as usize) % kinds.len().max(1);
        for k in 0..kinds.len() {
            let at = (start + k) % kinds.len();
            let id = match kinds[at] {
                loot::BASIN | loot::SINK | loot::BATH => item::SOAP,
                loot::DESK | loot::SHOE_CABINET => item::TAPE,
                loot::TV | loot::NIGHTSTAND => item::BATTERIES,
                loot::WARDROBE | loot::DRESSER | loot::COUNTER => item::TWINE,
                _ => continue,
            };
            out.push(Rolled { stack: Stack { item: id, count: item::def(id).pickup }, at: at });
            break;
        }
    }
    for i in 0..out.len() {
        // Vary the rifle in this room without changing rarity or consuming another loot roll.
        if out[i].stack.item == item::RIFLE {
            out[i].stack.item = match mix(seed, i as u32) % 4 {
                1 => item::MOSIN,
                2 => item::GARAND,
                3 => item::WINCHESTER,
                _ => item::RIFLE,
            };
        } else if out[i].stack.item == item::DAYPACK {
            if mix(seed, 900 + i as u32) % 4 == 0 {
                out[i].stack.item = item::FIELD_PACK;
            }
        } else if out[i].stack.item == item::JACKET {
            let v = mix(seed, 950 + i as u32) % 3;
            if v == 1 {
                out[i].stack.item = item::HOODIE;
            } else if v == 2 {
                out[i].stack.item = item::VEST;
            }
        }
    }
}

// The word for a piece that opens, in a prompt.
fn piece_word(kind: u8) -> &'static str {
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

// The word for an item in a prompt.
pub fn word(id: item::ItemId) -> &'static str {
    const SHORT: [&str; item::COUNT] = ["beans", "soup", "ration bar", "chips", "chocolate", "crackers", "apple", "peanut butter", "soda", "cereal", "MRE", "water", "bandages", "medkit", "bat", "knife", "hatchet", "pistol", "shotgun", "rifle", "rounds", "shells", "rifle rounds", "wood", "nails", "cloth", "scrap", "clothes", "Mosin-Nagant", "M1 Garand", "Winchester", "bread loaf", "cheese wedge", "pear", "strawberry jam", "wild berries", "field mushrooms", "twine", "duct tape", "batteries", "soap", "daypack", "field pack", "hiking pack", "tactical pack", "cap", "beanie", "boonie hat", "jacket", "hoodie", "vest", "cargo pants", "submachine gun", "fire bottle"];
    if (id as usize) < SHORT.len() {
        SHORT[id as usize]
    } else {
        item::def(id).name
    }
}

fn house_key(s: &HouseSpec) -> (i64, i64) {
    (s.lcx.floor() as i64, s.lcy.floor() as i64)
}

// The word for what is searched.
fn source_name(what: u8) -> &'static str {
    if what == IN_CRATE { "supply crate" } else { "body" }
}

fn reach_of(what: u8) -> f64 {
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

fn distance_to(x: f64, y: f64, px: f64, py: f64) -> f64 {
    ((x - px) * (x - px) + (y - py) * (y - py)).sqrt()
}

// The score of something `d` away, `facing` the cosine of how far to the side it is (less is better); None if it is not in front.
pub fn score_of(d: f64, facing: f64) -> Option<f64> {
    if facing < FACING {
        None
    } else {
        Some(d + (1.0 - facing) * TURN_COST)
    }
}

// A box lying at (x, y) with its bottom at z: `len` along the direction `turn`, `wide` across, `high` up.
pub fn slab(out: &mut Batch, x: f64, y: f64, z: f64, turn: f32, along: f64, len: f64, wide: f64, high: f64, col: Color) {
    let ux = cos(turn) as f64;
    let uy = sin(turn) as f64;
    let cx = x + ux * along;
    let cy = y + uy * along;
    let corner = |a: f64, b: f64, h: f64| -> Vec3 { pt(cx + ux * a - uy * b, z + h, cy + uy * a + ux * b) };
    let l = len * 0.5;
    let w = wide * 0.5;
    let inside = pt(cx, z + high * 0.5, cy);
    quad_pts(out, corner(-l, -w, high), corner(l, -w, high), corner(l, w, high), corner(-l, w, high), inside, col);
    quad_pts(out, corner(-l, -w, 0.0), corner(l, -w, 0.0), corner(l, -w, high), corner(-l, -w, high), inside, col);
    quad_pts(out, corner(-l, w, 0.0), corner(l, w, 0.0), corner(l, w, high), corner(-l, w, high), inside, col);
    quad_pts(out, corner(-l, -w, 0.0), corner(-l, w, 0.0), corner(-l, w, high), corner(-l, -w, high), inside, col);
    quad_pts(out, corner(l, -w, 0.0), corner(l, w, 0.0), corner(l, w, high), corner(l, -w, high), inside, col);
}

// Our own small shapes for a thing on the ground, a little larger than life so that they are seen.
pub fn shape(out: &mut Batch, x: f64, y: f64, z: f64, turn: f32, id: item::ItemId) {
    let dark = Color::rgb(44, 46, 50);
    let steel = Color::rgb(120, 126, 134);
    let wood = Color::rgb(146, 100, 56);
    let pale = Color::rgb(232, 230, 222);
    if id >= item::BREAD && id <= item::SOAP {
        crate::provisions::draw(out, x, y, z, turn, id);
    } else if id == item::BEANS || id == item::SOUP || id == item::SODA || id == item::PEANUT_BUTTER {
        let label = if id == item::BEANS { Color::rgb(214, 150, 60) } else if id == item::SOUP { Color::rgb(184, 72, 52) } else if id == item::SODA { Color::rgb(206, 46, 46) } else { Color::rgb(170, 112, 54) };
        prism(out, x, y, z, 3.4, 2.0, 8, false, steel);
        prism(out, x, y, z + 2.0, 3.5, 4.5, 8, false, label);
        prism(out, x, y, z + 6.5, 3.4, 1.5, 8, true, pale);
    } else if id == item::FIRE_BOTTLE {
        prism(out, x, y, z, 3.0, 8.0, 8, true, Color::rgb(64, 112, 58));
        prism(out, x, y, z + 8.0, 1.4, 3.0, 6, false, Color::rgb(80, 132, 72));
        slab(out, x, y, z + 10.5, turn, 1.2, 3.6, 2.2, 4.0, Color::rgb(226, 88, 40));
    } else if id == item::WATER {
        prism(out, x, y, z, 3.0, 9.0, 8, true, Color::rgb(96, 168, 222));
        prism(out, x, y, z + 9.0, 1.4, 2.5, 6, false, Color::rgb(150, 204, 236));
        prism(out, x, y, z + 11.5, 1.7, 1.5, 6, true, pale);
    } else if id == item::AMMO_9 || id == item::SHELLS || id == item::AMMO_308 {
        let box_col = if id == item::SHELLS { Color::rgb(176, 48, 40) } else if id == item::AMMO_308 { Color::rgb(70, 92, 60) } else { Color::rgb(196, 160, 64) };
        slab(out, x, y, z, turn, 0.0, 10.0, 7.0, 5.0, box_col);
        slab(out, x, y, z + 5.0, turn, 0.0, 10.0, 2.5, 0.6, dark);
    } else if id == item::BAT {
        slab(out, x, y, z, turn, -13.0, 2.0, 3.4, 3.4, dark);
        slab(out, x, y, z, turn, -6.0, 12.0, 2.2, 2.2, wood);
        slab(out, x, y, z, turn, 8.0, 16.0, 4.0, 4.0, Color::rgb(188, 140, 84));
    } else if id == item::PISTOL {
        slab(out, x, y, z, turn, 1.0, 13.0, 3.2, 2.6, dark);
        slab(out, x - (sin(turn) as f64) * -3.6, y + (cos(turn) as f64) * -3.6, z, turn, -3.5, 4.0, 6.0, 2.4, Color::rgb(70, 56, 46));
    } else if id == item::SMG || survival::weapon::classic(item::def(id).weapon) {
        let axis = Vec3::new(cos(turn), 0.0, sin(turn));
        let up = Vec3::new(sin(turn), 0.0, -cos(turn));
        crate::survive_held::build_weapon(out, item::def(id).weapon, pt(x, z + 1.0, y) - axis * 0.08, axis, up);
    } else if id == item::SHOTGUN || id == item::RIFLE {
        slab(out, x, y, z, turn, 6.0, 26.0, 2.0, 2.0, dark);
        slab(out, x, y, z, turn, -12.0, 12.0, 4.0, 2.6, wood);
        slab(out, x, y, z, turn, -2.0, 9.0, 3.2, 2.8, steel);
        if id == item::RIFLE {
            slab(out, x, y, z + 2.8, turn, -1.0, 10.0, 1.6, 1.6, dark);
        }
    } else if id == item::KNIFE || id == item::HATCHET {
        slab(out, x, y, z, turn, -4.0, 8.0, 2.2, 1.8, wood);
        if id == item::KNIFE {
            slab(out, x, y, z, turn, 4.5, 9.0, 2.0, 0.8, pale);
        } else {
            slab(out, x, y, z, turn, 2.0, 5.0, 2.0, 1.8, wood);
            slab(out, x, y, z, turn, 5.5, 3.0, 8.0, 1.8, steel);
        }
    } else if id == item::BANDAGE {
        prism(out, x, y, z, 3.6, 4.0, 8, true, pale);
        prism(out, x, y, z + 4.0, 1.2, 0.4, 6, true, Color::rgb(190, 184, 172));
    } else if id == item::MEDKIT {
        slab(out, x, y, z, turn, 0.0, 12.0, 9.0, 5.0, pale);
        slab(out, x, y, z + 5.0, turn, 0.0, 6.0, 2.0, 0.5, Color::rgb(200, 40, 40));
        slab(out, x, y, z + 5.0, turn, 0.0, 2.0, 6.0, 0.6, Color::rgb(200, 40, 40));
    } else if id == item::APPLE {
        prism(out, x, y, z, 2.8, 4.6, 7, true, Color::rgb(192, 56, 44));
        prism(out, x, y, z + 4.6, 0.5, 1.6, 4, true, wood);
    } else if item::def(id).kind == item::Kind::Food {
        let col = if id == item::MRE { Color::rgb(138, 122, 74) } else if id == item::CEREAL { Color::rgb(63, 127, 208) } else if id == item::CHOCOLATE { Color::rgb(107, 63, 38) } else { Color::rgb(216, 180, 80) };
        slab(out, x, y, z, turn, 0.0, 9.0, 6.0, 3.0, col);
        slab(out, x, y, z + 3.0, turn, 0.0, 9.0, 2.0, 0.5, pale);
    } else if id == item::WOOD {
        slab(out, x, y, z, turn, 0.0, 22.0, 5.0, 2.4, wood);
        slab(out, x, y, z + 2.4, turn + 0.2, 1.0, 20.0, 4.0, 2.4, Color::rgb(168, 124, 76));
    } else if id == item::CLOTH || id == item::DIRTY_CLOTHES {
        let col = if id == item::CLOTH { Color::rgb(186, 178, 160) } else { Color::rgb(108, 98, 84) };
        slab(out, x, y, z, turn, 0.0, 11.0, 9.0, 1.6, col);
        slab(out, x, y, z + 1.6, turn + 0.7, 1.0, 7.0, 6.0, 1.4, col);
    } else if id == item::DAYPACK || id == item::FIELD_PACK || id == item::HIKING_PACK || id == item::TACTICAL_PACK {
        let col = if id == item::DAYPACK { Color::rgb(122, 86, 62) } else if id == item::FIELD_PACK { Color::rgb(98, 106, 72) } else if id == item::HIKING_PACK { Color::rgb(48, 96, 128) } else { Color::rgb(74, 78, 62) };
        let h = if id == item::HIKING_PACK { 14.0 } else { 10.0 };
        slab(out, x, y, z, turn, 0.0, 13.0, 9.0, h, col);
        slab(out, x, y, z + h, turn, 0.0, 9.0, 4.0, 2.0, dark);
        slab(out, x, y, z + 3.0, turn, 5.5, 4.0, 7.0, 4.0, Color::rgb(72, 54, 40));
    } else if id == item::CAP || id == item::BEANIE || id == item::BOONIE {
        let col = if id == item::CAP { Color::rgb(48, 108, 96) } else if id == item::BEANIE { Color::rgb(126, 64, 52) } else { Color::rgb(112, 106, 76) };
        prism(out, x, y, z, if id == item::BOONIE { 8.0 } else { 5.0 }, 1.2, 8, true, col);
        prism(out, x, y, z + 1.2, 4.8, 3.6, 8, true, col);
        if id == item::CAP {
            slab(out, x, y, z + 0.6, turn, 5.0, 5.0, 7.0, 0.9, dark);
        }
    } else if id == item::JACKET || id == item::HOODIE || id == item::VEST || id == item::CARGO_PANTS {
        let col = if id == item::JACKET { Color::rgb(38, 128, 112) } else if id == item::HOODIE { Color::rgb(156, 72, 48) } else if id == item::VEST { Color::rgb(82, 98, 62) } else { Color::rgb(82, 90, 62) };
        slab(out, x, y, z, turn, 0.0, 14.0, 11.0, 2.2, col);
        slab(out, x, y, z + 2.2, turn + 0.2, 0.5, 10.0, 8.0, 1.8, col);
    } else {
        slab(out, x, y, z, turn, 0.0, 9.0, 5.0, 2.0, steel);
        slab(out, x, y, z + 2.0, turn + 0.9, 0.0, 7.0, 3.0, 1.6, dark);
    }
}

// The meshes of all items at the origin, along x, and what each takes up.
pub fn item_meshes() -> (Vec<Batch>, Vec<Bounds>) {
    let mut meshes: Vec<Batch> = Vec::new();
    let mut bounds: Vec<Bounds> = Vec::new();
    let unit = pt(1.0, 0.0, 0.0).x as f64;
    for id in 0..item::COUNT {
        let mut b = Batch::new();
        shape(&mut b, 0.0, 0.0, 0.0, 0.0, id as u8);
        let mut q = Bounds { x0: 1.0e9, x1: -1.0e9, y0: 1.0e9, y1: -1.0e9, z0: 1.0e9, z1: -1.0e9 };
        for v in b.positions.iter() {
            let (x, y, z) = (v.x as f64 / unit, v.z as f64 / unit, v.y as f64 / unit);
            q = Bounds { x0: q.x0.min(x), x1: q.x1.max(x), y0: q.y0.min(y), y1: q.y1.max(y), z0: q.z0.min(z), z1: q.z1.max(z) };
        }
        meshes.push(b);
        bounds.push(q);
    }
    (meshes, bounds)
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
fn draw_thing(out: &mut Batch, mesh: &Batch, q: &Bounds, t: &Thing, ox: f64, oy: f64, mats: u8, marked: bool) {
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

// Where the things of one open house lie: what its rooms and the pieces a file placed hold, each on its place.
pub fn lay_house(house: u32, h: &HouseWalk, plan: &HousePlan, pieces: &Vec<Piece>, bounds: &Vec<Bounds>, out: &mut Vec<Thing>) {
    out.clear();
    let s = &h.spec;
    let home = Home { plan: plan, w: s.w, d: s.d, planned: worldgen::civic::homes(s.civic), pieces: pieces };
    let lit = nightlights::lit_rooms(h, plan);
    let mut rolled: Vec<Rolled> = Vec::new();
    let mut things: Vec<(item::ItemId, usize)> = Vec::new();
    let mut laid: Vec<Option<Laid>> = Vec::new();
    let mut own: Vec<usize> = Vec::new();
    let mut add = |l: &Laid, stack: Stack, id: u64| {
        // (a piece a file placed where the thing would be hides it)
        for n in 0..pieces.len() {
            let p = &pieces[n];
            if p.state == PLACED && n != l.piece && p.floor == l.floor && p.blocks && p.rect().has(l.x, l.y) && l.h < p.base + p.height {
                return;
            }
        }
        if l.piece != NO_PIECE && pieces[l.piece].state == REMOVED {
            return;
        }
        let (a, f) = (h.a0 + l.x, h.f0 + l.y);
        let (x, y) = housewalk::to_world(s, a, f);
        let (dx, dy) = (cos(l.turn) as f64, sin(l.turn) as f64);
        let turn = atan2((s.fx * dx + s.fy * dy) as f32, (-s.fy * dx + s.fx * dy) as f32);
        let piece = if l.piece == NO_PIECE { NO_KEY } else { piece_key(l.piece, &pieces[l.piece]) };
        let z = h.floor_z(l.floor) + l.h + 0.05;
        let (mut slide, mut front) = ((0.0, 0.0), (x, y));
        if l.inside {
            let p = &pieces[l.piece];
            let (fx, fy) = front_of(p.turn);
            let (wx, wy) = (-s.fy * fx + s.fx * fy, s.fx * fx + s.fy * fy);
            let d = if p.turn % 2 == 0 { p.hy * 2.0 } else { p.hx * 2.0 };
            let out = d * 0.5 + 1.0 - ((l.x - p.x) * fx + (l.y - p.y) * fy);
            slide = (wx * l.slide, wy * l.slide);
            front = (x + wx * out, y + wy * out);
        }
        out.push(Thing { x: x, y: y, z: z, turn: turn, scale: l.scale, lean: l.lean, tall: l.tall, lit: nightlights::lit_at(&lit, h, plan, l.floor, a, f), piece: piece, id: id, stack: stack, inside: l.inside, slide: slide, front: front });
    };
    for floor in 0..h.storeys.min(plan.floors.len()) {
        for room in 0..plan.floors[floor].rooms.len() {
            things_in(s.civic, house, pieces, floor, room, plan.floors[floor].rooms[room].kind, &mut rolled);
            things.clear();
            for i in 0..rolled.len() {
                things.push((rolled[i].stack.item, if rolled[i].at == loot::NOWHERE { NO_PIECE } else { rolled[i].at }));
            }
            own.clear();
            for n in 0..pieces.len() {
                if pieces[n].floor == floor && pieces[n].room == room && pieces[n].state != PLACED {
                    own.push(n);
                }
            }
            spots::lay(&home, floor, room, &own, &things, bounds, mix(room_seed(house, floor, room), 0x5b07), h.hollow, &mut laid);
            for i in 0..laid.len() {
                if let Some(l) = laid[i] {
                    add(&l, rolled[i].stack, ((floor as u64) << 40) | ((room as u64) << 24) | i as u64);
                }
            }
        }
    }
    for n in 0..pieces.len() {
        let p = pieces[n];
        if p.state != PLACED || p.floor >= h.storeys.min(plan.floors.len()) {
            continue;
        }
        placed_things(house, &p, placed_room_kind(s, plan, &p), &mut rolled);
        things.clear();
        for i in 0..rolled.len() {
            things.push((rolled[i].stack.item, if rolled[i].at == loot::NOWHERE { NO_PIECE } else { n }));
        }
        own.clear();
        own.push(n);
        spots::lay(&home, p.floor, p.room, &own, &things, bounds, mix(mix(house, place_hash(&p)), 0x5b07), h.hollow, &mut laid);
        for i in 0..laid.len() {
            if let Some(l) = laid[i] {
                add(&l, rolled[i].stack, (1u64 << 63) | ((piece_key(n, &p) as u64) << 8) | i as u64);
            }
        }
    }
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
    let at = Place { x: px - s.lcx, y: py - s.lcy, ux: -s.fy, uy: s.fx, vx: s.fx, vy: s.fy, z: h.floor_z(0), storey: crate::sites::storey(s.civic) };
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
        out.push(Opening { key: piece_key(n, &p), piece: p, cx: cx, cy: cy, z: z, fx: -s.fy * fx + s.fx * fy, fy: s.fx * fx + s.fy * fy, swing: 0.0, at: at, light: light, mesh: Batch::new(), board: Batch::new() });
    }
    out
}

// Changes when the furniture of a house does.
fn furniture_stamp(pieces: &Vec<Piece>) -> u32 {
    let mut h = pieces.len() as u32;
    for p in pieces.iter() {
        h = mix(h, mix(place_hash(p), p.state as u32));
    }
    h
}

impl Survival {
    // The dead that can be searched: the zombies lying about, and what a check has put into loot.bodies.
    fn bodies(&self) -> Vec<BodyRef> {
        let mut out: Vec<BodyRef> = Vec::new();
        for i in 0..self.loot.bodies.len() {
            out.push(self.loot.bodies[i]);
        }
        let mut lying: Vec<Body> = Vec::new();
        self.foes.bodies(&mut lying);
        for i in 0..lying.len() {
            let b = lying[i];
            out.push(BodyRef { id: b.id, kind: b.kind, x: b.x, y: b.y, z: b.z });
        }
        out
    }

    // The loot seed of a house: the world's and the lot's.
    pub fn house_loot_seed(&self, world: &World, spec: &HouseSpec) -> u32 {
        mix(self.seed, housewalk::house_seed(&world.seed, spec))
    }

    // Food, water and a bat a few steps ahead, once in a life.
    fn start_things(&mut self, world: &World) {
        let mut rng = Rng::new(mix(self.seed, 0x57a27));
        // the bat nearest: somebody is on the way (survive_director.rs, opening)
        let what = [item::BAT, item::WATER, item::random_food(false, rng.next_f32() as f64), item::BANDAGE, item::FIRE_BOTTLE];
        for i in 0..what.len() {
            let turn = self.player.yaw + [-0.10, 0.52, -0.62, 0.18, -0.24][i];
            let far = if i == 4 { 140.0 } else { 90.0 + 35.0 * (i as f64) };
            let mut x = self.player.x - (sin(turn) as f64) * far;
            let mut y = self.player.y - (cos(turn) as f64) * far;
            let z = world.footing(x, y);
            world.collide_circle(&mut x, &mut y, 8.0, z, &mut self.scratch);
            let z = world.stand(x, y, self.player.z);
            // (beside a base the last life's may still lie there)
            if self.loot.ground.iter().any(|g| g.stack.item == what[i] && (g.x - x).abs().max((g.y - y).abs()) < START_ROUND) {
                continue;
            }
            self.loot.ground.push(Ground { x: x, y: y, z: z, stack: Stack { item: what[i], count: item::def(what[i]).pickup } });
        }
    }

    // Lays out the things of the open houses round the player, those that are new or whose furniture has changed, and forgets those of
    // houses that are gone.
    fn keep_houses(&mut self, world: &World) {
        let ccx = (self.player.x / 1000.0).floor() as i32;
        let ccy = (self.player.y / 1000.0).floor() as i32;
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
                    let stamp = furniture_stamp(&world.plans[at].pieces);
                    let had = self.loot.houses.iter().position(|t| t.hx == hx && t.hy == hy);
                    if let Some(i) = had {
                        if self.loot.houses[i].stamp == stamp {
                            continue;
                        }
                    } else if left == 0 {
                        continue;
                    } else {
                        left -= 1;
                    }
                    let mut things: Vec<Thing> = Vec::new();
                    lay_house(self.house_loot_seed(world, &h.spec), h, &world.plans[at].plan, &world.plans[at].pieces, &self.loot.bounds, &mut things);
                    let mut i = 0;
                    while i < things.len() {
                        let taken = self.loot.gone_of(hx, hy, things[i].id);
                        if taken >= things[i].stack.count {
                            things.remove(i);
                        } else {
                            things[i].stack.count -= taken;
                            i += 1;
                        }
                    }
                    let mut list = openings(h, &world.plans[at].plan, &world.plans[at].pieces);
                    for o in list.iter_mut() {
                        o.swing = if self.loot.is_open(hx, hy, o.key) { 1.0 } else { 0.0 };
                        o.remesh(&world.pal);
                    }
                    let house = HouseThings { hx: hx, hy: hy, mid_x: h.cx, mid_y: h.cy, reach: h.reach, stamp: stamp, things: things, openings: list, ox: h.spec.lcx, oy: h.spec.lcy };
                    match had {
                        Some(i) => self.loot.houses[i] = house,
                        None => self.loot.houses.push(house),
                    }
                }
            }
        }
        let mut i = 0;
        while i < self.loot.houses.len() {
            let h = &self.loot.houses[i];
            if seen.iter().any(|s| s.0 == h.hx && s.1 == h.hy) {
                i += 1;
            } else {
                self.loot.houses.remove(i);
            }
        }
    }

    // The things and fronts of the houses round the player, every step: a hollow cupboard shows its fronts from a car or the air too.
    pub fn loot_keep(&mut self, world: &World, dt: f64) {
        self.keep_houses(world);
        self.swing_fronts(world, dt);
    }

    // Fronts on their way open or shut.
    fn swing_fronts(&mut self, world: &World, dt: f64) {
        let loot = &mut self.loot;
        for h in loot.houses.iter_mut() {
            for o in h.openings.iter_mut() {
                let open = loot.opened.iter().any(|q| q.0 == h.hx && q.1 == h.hy && q.2 == o.key);
                let part = dt / doors::SWING_TIME;
                let swing = if open { (o.swing + part).min(1.0) } else { (o.swing - part).max(0.0) };
                if swing != o.swing {
                    o.swing = swing;
                    o.remesh(&world.pal);
                }
            }
        }
    }

    // The pieces of the house at `spec` that open, as they stand.
    pub fn openings_in(&self, spec: &HouseSpec) -> Option<&Vec<Opening>> {
        let (hx, hy) = house_key(spec);
        self.loot.houses.iter().find(|h| h.hx == hx && h.hy == hy).map(|h| &h.openings)
    }

    // The piece that opens that E would work, by its piece_key.
    pub fn marked_front(&self) -> Option<u32> {
        match self.loot.target {
            Some(t) if t.key.what == ON_FRONT => Some(t.key.n as u32),
            _ => None,
        }
    }

    // The thing of a house that E would take, by its id.
    pub fn marked_thing(&self) -> Option<u64> {
        match self.loot.target {
            Some(t) if t.key.what == IN_HOUSE => Some(t.key.n),
            _ => None,
        }
    }

    // The things lying in the house at `spec`, as laid out; None if it has none laid out yet.
    pub fn things_in(&self, spec: &HouseSpec) -> Option<&Vec<Thing>> {
        let (hx, hy) = house_key(spec);
        self.loot.houses.iter().find(|h| h.hx == hx && h.hy == hy).map(|h| &h.things)
    }

    // May the player reach (x, y, z), `level` above or below the feet at most? A clear line from its eyes, to a point a little on this
    // side of it.
    fn reaches(&mut self, world: &World, what: u8, x: f64, y: f64, z: f64, up: f64) -> bool {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let d = distance_to(x, y, px, py);
        if d > reach_of(what) {
            return false;
        }
        let back = if d > 6.0 { 3.0 / d } else { 0.0 };
        let to = [x + (px - x) * back, y + (py - y) * back, z + up];
        world.sight_blocked([px, py, pz + EYE], to, &mut self.scratch).is_none()
    }

    // May a target be acted on from where the player stands? Its score (less is better), or None. `tall`: of the thing.
    fn score(&mut self, world: &World, t: &Target, tall: f64, best: f64) -> Option<f64> {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let rise = t.z - pz;
        if (t.key.what == ON_BODY && rise.abs() > BODY_LEVEL) || rise < HAND_LOW || rise > HAND_HIGH {
            return None;
        }
        let d = distance_to(t.x, t.y, px, py);
        if d > reach_of(t.key.what) {
            return None;
        }
        let mut facing = if d < 12.0 { 1.0 } else { self.facing(t.x - px, t.y - py, d) };
        let at_feet = t.key.what != ON_BODY && d <= AT_FEET && rise < 8.0;
        if at_feet || (t.key.what == ON_GROUND && d <= BESIDE && facing > 0.0) {
            facing = facing.max(FACING); // one need not turn round for what one stands on
        }
        let mut s = score_of(d, facing)?;
        if at_feet {
            s -= AT_FEET;
        }
        if s >= best || !self.reaches(world, t.key.what, t.rx, t.ry, t.z, (tall * 0.6).max(4.0)) {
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

    // Every thing within an arm of the player: on the ground, and in the houses.
    fn near_things(&self, out: &mut Vec<(Target, f64)>) {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        for i in 0..self.loot.ground.len() {
            let g = self.loot.ground[i];
            if (g.x - px).abs() > loot::GROUND_REACH || (g.y - py).abs() > loot::GROUND_REACH {
                continue;
            }
            let key = Key { what: ON_GROUND, hx: 0, hy: 0, n: i as u64 };
            out.push((Target { key: key, thing: g.stack.item, index: i, x: g.x, y: g.y, z: g.z, rx: g.x, ry: g.y }, 6.0));
        }
        for h in self.loot.houses.iter() {
            if (h.mid_x - px).abs() > h.reach + loot::REACH || (h.mid_y - py).abs() > h.reach + loot::REACH {
                continue;
            }
            for t in h.things.iter() {
                if (t.x - px).abs() > loot::REACH || (t.y - py).abs() > loot::REACH || t.z - pz < HAND_LOW || t.z - pz > HAND_HIGH {
                    continue;
                }
                let (mut x, mut y, mut tall) = (t.x, t.y, t.tall);
                let (mut rx, mut ry) = t.front;
                if t.inside {
                    let open = h.openings.iter().find(|o| o.key == t.piece).map_or(0.0, |o| o.swing);
                    if open < OPEN_ENOUGH {
                        continue;
                    }
                    let at = t.out(open);
                    x = at.0;
                    y = at.1;
                } else if t.lean {
                    // (a leaning one is taken by its middle)
                    let out = 0.5 * t.tall / (sin(LEAN) as f64) * (cos(LEAN) as f64);
                    x += (cos(t.turn) as f64) * out;
                    y += (sin(t.turn) as f64) * out;
                    tall = t.tall;
                    rx = x;
                    ry = y;
                }
                let key = Key { what: IN_HOUSE, hx: h.hx, hy: h.hy, n: t.id };
                out.push((Target { key: key, thing: t.stack.item, index: 0, x: x, y: y, z: t.z, rx: rx, ry: ry }, tall));
            }
        }
    }

    // The piece that opens whose front one looks at, or else (`aim` None) the one before the player with the best score under `best`.
    fn find_front(&mut self, world: &World, aim: Option<&Aim>, best: f64) -> Option<(Target, f64)> {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let mut near: Vec<(Target, f64, f64)> = Vec::new(); // with its place along the view, and its height
        for h in self.loot.houses.iter() {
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
                if distance_to(t.x, t.y, px, py) <= loot::REACH && self.reaches(world, t.key.what, t.x, t.y, t.z, 0.0) {
                    return Some((t, -1.0));
                }
            } else if let Some(s) = self.score(world, &t, 0.0, score) {
                score = s;
                found = Some((t, s));
            }
        }
        found
    }

    // The best of `things` that is in the piece whose front `front` is and can be taken; None while it is shut.
    fn find_inside(&mut self, world: &World, front: &Target, things: &Vec<(Target, f64)>) -> Option<Target> {
        let mut best = 1.0e12;
        let mut found = None;
        for i in 0..things.len() {
            let (t, tall) = things[i];
            if t.key.what != IN_HOUSE || t.key.hx != front.key.hx || t.key.hy != front.key.hy {
                continue;
            }
            let mut inside = false;
            for h in self.loot.houses.iter() {
                if h.hx == t.key.hx && h.hy == t.key.hy {
                    inside = h.things.iter().any(|q| q.id == t.key.n && q.inside && q.piece as u64 == front.key.n);
                }
            }
            if !inside {
                continue;
            }
            if let Some(s) = self.score(world, &t, tall, best) {
                best = s;
                found = Some(t);
            }
        }
        found
    }

    // The thing or body E would act on, and its score: what the camera looks at, else the nearest and most in front.
    fn find_target(&mut self, world: &World, aim: &Aim) -> (Option<Target>, f64) {
        let mut things: Vec<(Target, f64)> = Vec::new();
        self.near_things(&mut things);
        if let Some(c) = self.drops.lying {
            let key = Key { what: IN_CRATE, hx: 0, hy: 0, n: c.n as u64 };
            if c.high <= 0.0 && !self.emptied(key) {
                things.push((Target { key: key, thing: 0, index: 0, x: c.x, y: c.y, z: c.z, rx: c.x, ry: c.y }, 26.0));
            }
        }
        let mut best: Option<Target> = None;
        let mut near = 1.0e12;
        for i in 0..things.len() {
            let (t, tall) = things[i];
            if let Some(off) = Survival::aimed(aim, t.x, t.y, t.z + tall * 0.5) {
                if off < near && t.z - self.player.z >= HAND_LOW && t.z - self.player.z <= HAND_HIGH && self.reaches(world, t.key.what, t.rx, t.ry, t.z, (tall * 0.6).max(4.0)) {
                    near = off;
                    best = Some(t);
                }
            }
        }
        if best.is_some() {
            // nothing else is nearer than what one looks at
            return (best, -1.0);
        }
        if let Some((t, s)) = self.find_front(world, Some(aim), 1.0e12) {
            // one that stands open is emptied before it is shut
            let inside = self.find_inside(world, &t, &things);
            return (Some(inside.unwrap_or(t)), s);
        }
        for i in 0..things.len() {
            let (t, tall) = things[i];
            if let Some(s) = self.score(world, &t, tall, near) {
                near = s;
                best = Some(t);
            }
        }
        let bodies = self.bodies();
        for i in 0..bodies.len() {
            let b = bodies[i];
            let key = Key { what: ON_BODY, hx: 0, hy: 0, n: b.id as u64 };
            if self.emptied(key) {
                continue;
            }
            let t = Target { key: key, thing: b.kind, index: 0, x: b.x, y: b.y, z: b.z, rx: b.x, ry: b.y };
            if let Some(s) = self.score(world, &t, 10.0, near) {
                near = s;
                best = Some(t);
            }
        }
        if best.is_none() {
            if let Some((t, s)) = self.find_front(world, None, near) {
                let inside = self.find_inside(world, &t, &things);
                return (Some(inside.unwrap_or(t)), s);
            }
        }
        (best, near)
    }

    // Has supply crate `n` been opened?
    pub fn crate_searched(&self, n: u32) -> bool {
        self.loot.stored_at(Key { what: IN_CRATE, hx: 0, hy: 0, n: n as u64 }).is_some()
    }

    // For the check's timing of what E would act on.
    #[doc(hidden)]
    pub fn find_probe(&mut self, world: &World, aim: &Aim) -> bool {
        self.find_target(world, aim).0.is_some()
    }

    // Searched and nothing left in it.
    fn emptied(&self, key: Key) -> bool {
        match self.loot.stored_at(key) {
            Some(i) => self.loot.stored[i].items.is_empty(),
            None => false,
        }
    }

    // What a search of a body will find.
    fn roll_source(&self, t: &Target) -> Vec<Stack> {
        let mut out: Vec<Stack> = Vec::new();
        let n = t.key.n as u32;
        if t.key.what == IN_CRATE {
            loot::crate_contents(n, &mut out);
            return out;
        }
        loot::body_contents(mix(mix(self.seed, 0xb0d7), n), t.thing, &mut out);
        if !out.iter().any(|st| st.item != item::DIRTY_CLOTHES) {
            if let Some(id) = loot::in_pocket(mix(mix(self.seed, 0x90c7), n) % 100) {
                loot::put_in(&mut out, Stack { item: id, count: item::def(id).pickup });
            }
        }
        out
    }

    // The window of a searched source.
    fn open_window(&mut self, t: Target) {
        if let Some(i) = self.loot.stored_at(t.key) {
            let mut items: Vec<Stack> = Vec::new();
            for k in 0..self.loot.stored[i].items.len() {
                items.push(self.loot.stored[i].items[k]);
            }
            self.loot.container = Some(Container { title: source_name(t.key.what), items: items });
            self.loot.source = Some(t);
            // the container's window shows the bag as well: one opened during the search goes into it, and closes with it
            self.bag_open = false;
        }
    }

    // The search under way, one step on: it ends without effect if the player moves, attacks, is struck or loses the source.
    fn search_step(&mut self, s: &Step) {
        let t = match self.loot.source {
            Some(t) => t,
            None => {
                self.loot.search = None;
                return;
            }
        };
        let (done, need) = match &self.loot.search {
            Some(q) => (q.done + s.dt, q.need),
            None => return,
        };
        let (px, py) = (self.player.x, self.player.y);
        if done <= GRACE {
            self.loot.from_x = px;
            self.loot.from_y = py;
        }
        let dx = px - self.loot.from_x;
        let dy = py - self.loot.from_y;
        // a blow comes from somewhere else than where the player stands; hunger and bleeding do not
        let struck = self.events.iter().any(|e| e.kind == EventKind::Hurt && (e.x != px || e.y != py));
        let d = distance_to(t.x, t.y, px, py);
        if struck || s.keys.attack || (dx * dx + dy * dy).sqrt() > loot::MOVE_TOLERANCE || d > reach_of(t.key.what) {
            self.loot.search = None;
            self.loot.source = None;
            return;
        }
        let whole = done.min(need).floor() as u32;
        while self.loot.noises < whole {
            self.loot.noises += 1;
            let quiet = if self.sneaking { loot::SNEAK_NOISE } else { 1.0 };
            let z = self.player.z;
            self.foes.noise(px, py, z, loot::NOISE_RADIUS * quiet);
        }
        if done < need - 1.0e-9 {
            self.loot.search = Some(Search { done: done, need: need });
            return;
        }
        self.loot.search = None;
        let mut items: Vec<Stack> = Vec::new();
        for i in 0..self.loot.pending.len() {
            items.push(self.loot.pending[i]);
            self.not_empty(self.loot.pending[i].item);
        }
        let n = items.len() as f64;
        self.loot.stored.push(Stored { key: t.key, items: items });
        self.event(EventKind::SearchDone, t.x, t.y, t.z, n);
        self.open_window(t);
    }

    // A gun that is found has some rounds in it.
    pub fn not_empty(&mut self, what: item::ItemId) {
        let w = item::def(what).weapon;
        let holds = weapon::def(w).magazine;
        if holds > 0 {
            let some = (holds + 1) / 2;
            self.fight.loaded[w as usize] = self.fight.loaded[w as usize].max(some);
        }
    }

    // E on what is in front: pick it up, open a searched body again, or begin to search one.
    fn use_target(&mut self, t: Target) {
        if t.key.what == ON_GROUND {
            let mut g = self.loot.ground[t.index];
            let got = self.bag.add(g.stack.item, g.stack.count);
            if got > 0 {
                self.event(EventKind::PickedUp, g.x, g.y, g.z, g.stack.item as f64);
                if got == g.stack.count {
                    self.loot.ground.remove(t.index);
                } else {
                    g.stack.count -= got;
                    self.loot.ground[t.index] = g;
                }
            }
            return;
        }
        if t.key.what == ON_FRONT {
            self.work_front(t);
            return;
        }
        if t.key.what == IN_HOUSE {
            self.take_thing(t.key.hx, t.key.hy, t.key.n);
            return;
        }
        if self.loot.stored_at(t.key).is_some() {
            self.open_window(t);
            return;
        }
        let need = if t.key.what == IN_CRATE { loot::CRATE_SECONDS } else { loot::BODY_SECONDS } * if self.sneaking { loot::SNEAK_TIME } else { 1.0 };
        self.loot.pending = self.roll_source(&t);
        self.loot.search = Some(Search { done: 0.0, need: need });
        self.loot.source = Some(t);
        self.loot.from_x = self.player.x;
        self.loot.from_y = self.player.y;
        self.loot.noises = 0;
        self.event(EventKind::SearchStarted, t.x, t.y, t.z, 0.0);
    }

    // How far in front something (dx, dy) and so `l` away is, a cosine: in front of the camera, or a little less so of the figure, which
    // does not turn round with the camera while it stands.
    pub fn facing(&self, dx: f64, dy: f64, l: f64) -> f64 {
        let look = -((sin(self.gaze) as f64) * dx + (cos(self.gaze) as f64) * dy) / l;
        let body = -((sin(self.player.yaw) as f64) * dx + (cos(self.player.yaw) as f64) * dy) / l;
        look.max(body - BODY_LESS)
    }

    // E on a piece that opens. Opening it makes one noise; shutting it none.
    fn work_front(&mut self, t: Target) {
        let at = (t.key.hx, t.key.hy, t.key.n as u32);
        let open = match self.loot.opened.iter().position(|o| *o == at) {
            Some(i) => {
                self.loot.opened.remove(i);
                false
            }
            None => {
                self.loot.opened.push(at);
                if !self.drawers_seen.contains(&at) {
                    self.drawers_seen.push(at);
                    self.drawer_new = true;
                }
                true
            }
        };
        if open {
            let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
            let quiet = if self.sneaking { loot::SNEAK_NOISE } else { 1.0 };
            self.foes.noise(px, py, pz, loot::NOISE_RADIUS * quiet);
        }
        self.event(EventKind::Opened, t.x, t.y, t.z, if open { 1.0 } else { 0.0 });
    }

    // What lay on or in piece `n` of the house at `spec`, and on what stands on it, falls to the floor (at height `floor`) where the piece
    // was: it is broken.
    pub fn spill(&mut self, spec: &HouseSpec, pieces: &Vec<Piece>, n: usize, floor: f64) {
        let (hx, hy) = house_key(spec);
        let h = match self.loot.houses.iter().position(|h| h.hx == hx && h.hy == hy) {
            Some(h) => h,
            None => return,
        };
        let mut keys: Vec<u32> = Vec::new();
        keys.push(piece_key(n, &pieces[n]));
        for k in 0..pieces.len() {
            if pieces[k].state != REMOVED && stands_on(&pieces[k], &pieces[n]) {
                keys.push(piece_key(k, &pieces[k]));
            }
        }
        let mut i = 0;
        while i < self.loot.houses[h].things.len() {
            let t = self.loot.houses[h].things[i];
            if !keys.contains(&t.piece) {
                i += 1;
                continue;
            }
            self.loot.houses[h].things.remove(i);
            match self.loot.gone.iter().position(|g| g.hx == hx && g.hy == hy && g.id == t.id) {
                Some(k) => self.loot.gone[k].count += t.stack.count,
                None => self.loot.gone.push(Gone { hx: hx, hy: hy, id: t.id, count: t.stack.count }),
            }
            self.loot.ground.push(Ground { x: t.x, y: t.y, z: floor, stack: t.stack });
        }
    }

    // One thing of a house into the bag (as much as goes).
    fn take_thing(&mut self, hx: i64, hy: i64, id: u64) {
        let h = match self.loot.houses.iter().position(|h| h.hx == hx && h.hy == hy) {
            Some(h) => h,
            None => return,
        };
        let i = match self.loot.houses[h].things.iter().position(|t| t.id == id) {
            Some(i) => i,
            None => return,
        };
        let t = self.loot.houses[h].things[i];
        let got = self.bag.add(t.stack.item, t.stack.count);
        if got == 0 {
            return;
        }
        self.not_empty(t.stack.item);
        match self.loot.gone.iter().position(|g| g.hx == hx && g.hy == hy && g.id == id) {
            Some(k) => self.loot.gone[k].count += got,
            None => self.loot.gone.push(Gone { hx: hx, hy: hy, id: id, count: got }),
        }
        if got == t.stack.count {
            self.loot.houses[h].things.remove(i);
        } else {
            self.loot.houses[h].things[i].stack.count -= got;
        }
        let open = self.loot.houses[h].openings.iter().find(|o| o.key == t.piece).map_or(0.0, |o| o.swing);
        let (x, y) = if t.inside { t.out(open) } else { (t.x, t.y) };
        self.event(EventKind::PickedUp, x, y, t.z, t.stack.item as f64);
    }

    pub fn loot_step(&mut self, s: &Step, world: &mut World, _ch: &mut Character, boom: &mut Boom) {
        self.gaze = boom.yaw;
        if !self.loot.started {
            self.loot.started = true;
            self.start_things(world);
        }
        self.loot.target = None;
        if self.loot.container.is_some() {
            // the window shuts when its source is out of reach; E takes all, or shuts an empty one
            let empty = match &self.loot.container {
                Some(c) => c.items.is_empty(),
                None => true,
            };
            let far = match &self.loot.source {
                Some(t) => distance_to(t.x, t.y, self.player.x, self.player.y) > reach_of(t.key.what),
                None => false,
            };
            // nor does one go on rummaging while being bitten
            let struck = self.events.iter().any(|e| e.kind == EventKind::Hurt && (e.x != self.player.x || e.y != self.player.y));
            if far || struck || s.keys.attack || (s.keys.interact && empty) {
                self.close_container();
            } else if s.keys.interact {
                self.take_all();
            }
        } else if self.loot.search.is_some() {
            self.search_step(s);
        } else if !self.bag_open {
            let (target, score) = self.find_target(world, &s.aim);
            self.loot.target = target;
            // a door that is nearer than that, or not much farther: bodies lie in doorways, and the door is what matters then (what one
            // looks straight at goes before any door)
            let score = if score < 0.0 { score } else { score + DOOR_FIRST };
            self.door = self.find_door(world, score);
            if self.door.is_none() && score >= 0.0 && world.blocks.any() {
                self.find_built_door(world);
            }
            if s.keys.interact && !self.loot.closed {
                if let Some(u) = self.door {
                    self.use_door(world, u);
                    self.door = self.find_door(world, score);
                } else if self.building.door.is_some() {
                    self.use_built_door(world);
                } else if let Some(t) = self.loot.target {
                    self.use_target(t);
                    self.loot.target = if self.loot.search.is_none() && self.loot.container.is_none() { self.find_target(world, &s.aim).0 } else { None };
                }
            }
        }
        self.loot.closed = false;
    }

    // What E would do here, in words; None if nothing.
    pub fn use_prompt(&self) -> Option<String> {
        if self.dead || !self.player.on_foot {
            return None;
        }
        if let Some(c) = &self.loot.container {
            return Some(if c.items.is_empty() { "Close".to_string() } else { "Take all".to_string() });
        }
        if self.bag_open || self.loot.search.is_some() {
            return None;
        }
        if let Some(u) = &self.door {
            return Some(if u.occupied { "Doorway blocked".to_string() } else if u.open { "Close door".to_string() } else if u.barred { "Take the bars off".to_string() } else { "Open door".to_string() });
        }
        if let Some((_at, open)) = self.building.door {
            return Some((if open { "Close door" } else { "Open door" }).to_string());
        }
        let t = self.loot.target?;
        let mut words = String::new();
        if t.key.what == ON_FRONT {
            words.push_str(if self.loot.is_open(t.key.hx, t.key.hy, t.key.n as u32) { "Close " } else { "Open " });
            words.push_str(piece_word(t.thing));
        } else if t.key.what == ON_GROUND || t.key.what == IN_HOUSE {
            words.push_str("Take ");
            words.push_str(word(t.thing));
        } else {
            words.push_str(if self.loot.stored_at(t.key).is_some() { "Open " } else { "Search " });
            words.push_str(source_name(t.key.what));
        }
        Some(words)
    }

    // How far the search under way is, 0 to 1.
    pub fn search_progress(&self) -> Option<f64> {
        if !self.player.on_foot {
            return None;
        }
        match &self.loot.search {
            Some(s) => Some((s.done / s.need).min(1.0)),
            None => None,
        }
    }

    pub fn drop_stack(&mut self, stack: Stack, x: f64, y: f64, z: f64) {
        self.loot.ground.push(Ground { x: x, y: y, z: z, stack: stack });
        self.event(EventKind::Dropped, x, y, z, stack.item as f64);
    }

    // What is left in the window stays in its source.
    fn keep_window(&mut self) {
        let key = match &self.loot.source {
            Some(t) => t.key,
            None => return,
        };
        if let Some(i) = self.loot.stored_at(key) {
            let mut items: Vec<Stack> = Vec::new();
            if let Some(c) = &self.loot.container {
                for k in 0..c.items.len() {
                    items.push(c.items[k]);
                }
                self.loot.stored[i].items = items;
            }
        }
    }

    // Thing `i` of the open container into the bag (as much as goes).
    pub fn take_from_container(&mut self, i: usize) {
        let s = match &self.loot.container {
            Some(c) => {
                if i >= c.items.len() {
                    return;
                }
                c.items[i]
            }
            None => return,
        };
        let got = self.bag.add(s.item, s.count);
        if got == 0 {
            return;
        }
        if let Some(c) = self.loot.container.as_mut() {
            if got == s.count {
                c.items.remove(i);
            } else {
                c.items[i] = Stack { item: s.item, count: s.count - got };
            }
        }
        self.keep_window();
        let (x, y, z) = match &self.loot.source {
            Some(t) => (t.x, t.y, t.z),
            None => (self.player.x, self.player.y, self.player.z),
        };
        self.event(EventKind::PickedUp, x, y, z, s.item as f64);
    }

    pub fn take_all(&mut self) {
        let n = match &self.loot.container {
            Some(c) => c.items.len(),
            None => 0,
        };
        let mut i = n;
        while i > 0 {
            i -= 1;
            self.take_from_container(i);
        }
    }

    // Houses changed, at once: what was taken out of a changed house is forgotten with its name.
    pub(crate) fn loot_forget_houses(&mut self, world: &mut World, change: &mut HouseChange) {
        let mut k = 0;
        while k < self.loot.gone.len() {
            let g = self.loot.gone[k];
            if change.renamed(world, g.hx as f64, g.hy as f64) {
                self.loot.gone.remove(k);
            } else {
                k += 1;
            }
        }
        let mut k = 0;
        while k < self.loot.opened.len() {
            let o = self.loot.opened[k];
            if change.renamed(world, o.0 as f64, o.1 as f64) {
                self.loot.opened.remove(k);
            } else {
                k += 1;
            }
        }
        let mut k = 0;
        while k < self.loot.houses.len() {
            let (hx, hy) = (self.loot.houses[k].hx, self.loot.houses[k].hy);
            if change.renamed(world, hx as f64, hy as f64) {
                self.loot.houses.remove(k);
            } else {
                k += 1;
            }
        }
    }

    // Then, when the chunks are built again: what lay on their floors, or lies where a new one stands, lies on the ground beside.
    pub(crate) fn loot_follow_houses(&mut self, world: &mut World, change: &mut HouseChange) {
        for k in 0..self.loot.ground.len() {
            let (mut x, mut y, mut z) = (self.loot.ground[k].x, self.loot.ground[k].y, self.loot.ground[k].z);
            if !world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
                continue;
            }
            if let Some(h) = change.over(world, x, y, 8.0, true) {
                let (bx, by) = housechange::beside(&h, x, y, 8.0);
                x = bx;
                y = by;
                z = world.stand(x, y, z);
            } else if change.over(world, x, y, 8.0, false).is_some() {
                z = world.stand(x, y, z);
            } else {
                // (a new house's ground may have come up over it)
                z = z.max(world.footing(x, y));
            }
            self.loot.ground[k].x = x;
            self.loot.ground[k].y = y;
            self.loot.ground[k].z = z;
        }
    }

    // Shuts the window and ends a search.
    pub fn close_container(&mut self) {
        self.loot.closed = self.loot.container.is_some();
        self.loot.container = None;
        self.loot.search = None;
        self.loot.source = None;
    }

    pub fn loot_props(&self, ox: f64, oy: f64, out: &mut Batch) {
        let marked = self.loot.target;
        for i in 0..self.loot.ground.len() {
            let g = self.loot.ground[i];
            if (g.x - self.player.x).abs() > DRAW_RANGE || (g.y - self.player.y).abs() > DRAW_RANGE {
                continue;
            }
            // each lies its own way, from where it is
            let turn = ((mix((g.x.floor() as i64) as u32, (g.y.floor() as i64) as u32) % 628) as f32) * 0.01;
            let q = &self.loot.bounds[g.stack.item as usize];
            let t = Thing { x: g.x, y: g.y, z: g.z + 0.3, turn: turn, scale: 1.0, lean: false, tall: q.z1 - q.z0, lit: false, piece: NO_KEY, id: 0, stack: g.stack, inside: false, slide: (0.0, 0.0), front: (g.x, g.y) };
            let aimed = marked.map_or(false, |m| m.key.what == ON_GROUND && m.index == i);
            draw_thing(out, &self.loot.meshes[g.stack.item as usize], q, &t, ox, oy, 0, aimed);
        }
        for h in self.loot.houses.iter() {
            let far = INDOOR_RANGE + h.reach;
            let off = (h.mid_x - self.player.x).abs().max((h.mid_y - self.player.y).abs());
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
                draw_thing(out, &self.loot.meshes[item], &self.loot.bounds[item], &there, ox, oy, if t.lit { MAT_INDOOR | MAT_LIT } else { MAT_INDOOR }, aimed);
            }
        }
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
