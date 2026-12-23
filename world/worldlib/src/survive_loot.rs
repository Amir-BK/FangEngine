// survive_loot - the searching of cupboards and bodies, the container window's state, and the things lying on the ground. Rules:
// survival::loot. Owner: the loot slice.
//
// A container is a piece of furnish.rs in an open house; what it holds is rolled from its room's seed (the world's, the house's,
// the storey and the room), so it does not depend on what was visited first. What has been searched is kept here with what is
// left in it (`stored`), and the things on the floor of a house are put into `ground` once (`seeded`): both outlive the house.

use fang::batch::Batch;
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use fang::rng::Rng;
use survival::bag::Stack;
use survival::foe::FoeKind;
use survival::item;
use survival::loot::{self, Rolled};
use worldgen::furnish::{Piece, NO_ROOM, PLACED, REMOVED, TABLE_LAMP};
use worldgen::houseplan::{HousePlan, ROOM_HALL};

use crate::character::Boom;
use crate::character::Character;
use crate::fingerprint::Mix;
use crate::furniture::piece_box;
use crate::housechange::{self, HouseChange};
use crate::housewalk::{self, piece_block, HouseWalk};
use crate::shapes::{prism, pt, quad_pts};
use crate::survive::{EventKind, Step, Survival};
use crate::survive_foes::Body;
use crate::town::HouseSpec;
use crate::world::World;

const EYE: f64 = 40.0; // what one sees from, above the feet
const FACING: f64 = 0.4; // the cosine of how far to the side a thing may be and still be "in front"
const TURN_COST: f64 = 40.0; // so much farther counts a thing that far to the side as one ahead
const AT_FEET: f64 = 30.0; // a thing on the ground this near comes before the cupboard beside it
const SAME_FLOOR: f64 = 30.0;
const GRACE: f64 = 0.25; // seconds after E in which the figure may still be coming to a stop
const DRAW_RANGE: f64 = 1500.0;
const HOUSES_A_STEP: u32 = 2; // so many houses get their floor things in one step

const ON_GROUND: u8 = 0;
const IN_PIECE: u8 = 1;
const ON_BODY: u8 = 2;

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

// What names a container or a body for good: a piece by its house's lot and its place in the house's list of furniture.
#[derive(Clone, Copy, PartialEq)]
struct Key {
    what: u8,
    hx: i64,
    hy: i64,
    n: u32,
}

// What E would act on. A thing on the ground or a body is the point (x, y); a piece is a box in its house's frame.
#[derive(Clone, Copy)]
struct Target {
    key: Key,
    thing: u8, // the item on the ground, the piece's kind or the body's
    index: usize, // into ground, for a thing there
    x: f64,
    y: f64,
    z: f64, // the floor it stands on
    house: Option<HouseSpec>,
    a0: f64,
    a1: f64,
    f0: f64,
    f1: f64,
}

struct Stored {
    key: Key,
    items: Vec<Stack>,
}

pub struct Loot {
    pub ground: Vec<Ground>,
    pub search: Option<Search>,       // under way
    pub container: Option<Container>, // open in its window
    pub bodies: Vec<BodyRef>,         // more of them than the foes' own, for checks
    stored: Vec<Stored>,              // every searched source, with what is left in it
    seeded: Vec<(i64, i64)>,          // the houses whose floor things are in `ground` (or gone from it)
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
        m.int(self.seeded.len() as i64);
        for s in self.stored.iter() {
            m.int(s.key.hx);
            m.int(s.key.hy);
            m.int(s.key.n as i64);
            for i in s.items.iter() {
                m.stack(i);
            }
        }
    }

    pub fn new() -> Loot {
        Loot { ground: Vec::new(), search: None, container: None, bodies: Vec::new(), stored: Vec::new(), seeded: Vec::new(), started: false, target: None, source: None, pending: Vec::new(), from_x: 0.0, from_y: 0.0, noises: 0, closed: false }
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

// What a piece a file placed holds, as `at` 0: by its house, storey, kind and place alone, so that no other line changes it. `kind`
// is the houseplan kind of its room, as if it were the only piece there.
pub fn placed_things(house: u32, p: &Piece, kind: u8, out: &mut Vec<Rolled>) {
    roll_for(mix(house, place_hash(p)), kind, &vec![p.kind], out);
}

// The houseplan kind a piece a file placed is rolled as: a public building's by the building, wherever in it it stands; a house's by
// its room's kind, a hall's if it is in none.
pub fn placed_room_kind(spec: &HouseSpec, plan: &HousePlan, p: &Piece) -> u8 {
    if spec.civic != 0 {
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

// The roll of one seed over a list of pieces of the kinds `kinds` in a room of houseplan kind `kind`: `at` indexes `kinds`.
fn roll_for(seed: u32, kind: u8, kinds: &Vec<u8>, out: &mut Vec<Rolled>) {
    if kind >= crate::civic::SERVICE {
        use worldgen::civic::{FIRE, POLICE, POWER, SCHOOL};
        use worldgen::outposts::{BASE, LAB, NUCLEAR, PRISON, WATCH};
        out.clear();
        let roll = mix(seed, 713) % 100;
        if roll >= 68 {
            return;
        }
        let pick = match kind - crate::civic::SERVICE {
            POLICE => if roll < 6 { item::PISTOL } else if roll < 40 { item::AMMO_9 } else { item::BANDAGE },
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

// The word for an item in a prompt.
fn word(id: item::ItemId) -> &'static str {
    const SHORT: [&str; item::COUNT] = ["beans", "soup", "ration bar", "chips", "chocolate", "crackers", "apple", "peanut butter", "soda", "cereal", "MRE", "water", "bandages", "medkit", "bat", "knife", "hatchet", "pistol", "shotgun", "rifle", "rounds", "shells", "rifle rounds", "wood", "nails", "cloth", "scrap", "clothes", "Mosin-Nagant", "M1 Garand", "Winchester", "bread loaf", "cheese wedge", "pear", "strawberry jam", "wild berries", "field mushrooms", "twine", "duct tape", "batteries", "soap", "daypack", "field pack", "hiking pack", "tactical pack", "cap", "beanie", "boonie hat", "jacket", "hoodie", "vest", "cargo pants"];
    if (id as usize) < SHORT.len() {
        SHORT[id as usize]
    } else {
        item::def(id).name
    }
}

fn house_key(s: &HouseSpec) -> (i64, i64) {
    (s.lcx.floor() as i64, s.lcy.floor() as i64)
}

// How far the player at (px, py) is from a target, and the point of it that is nearest.
fn nearest_point(t: &Target, px: f64, py: f64) -> (f64, f64, f64) {
    let (mut x, mut y) = (t.x, t.y);
    if let Some(h) = &t.house {
        let (a, f) = housewalk::to_local(h, px, py);
        let w = housewalk::to_world(h, a.max(t.a0).min(t.a1), f.max(t.f0).min(t.f1));
        x = w.0;
        y = w.1;
    }
    let dx = x - px;
    let dy = y - py;
    ((dx * dx + dy * dy).sqrt(), x, y)
}

fn reach_of(t: &Target) -> f64 {
    if t.key.what == ON_BODY {
        loot::BODY_REACH
    } else {
        loot::REACH
    }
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
fn slab(out: &mut Batch, x: f64, y: f64, z: f64, turn: f32, along: f64, len: f64, wide: f64, high: f64, col: Color) {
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
    if id >= item::BREAD && (id as usize) < item::COUNT {
        crate::provisions::draw(out, x, y, z, turn, id);
    } else if id == item::BEANS || id == item::SOUP || id == item::SODA || id == item::PEANUT_BUTTER {
        let label = if id == item::BEANS { Color::rgb(214, 150, 60) } else if id == item::SOUP { Color::rgb(184, 72, 52) } else if id == item::SODA { Color::rgb(206, 46, 46) } else { Color::rgb(170, 112, 54) };
        prism(out, x, y, z, 3.4, 2.0, 8, false, steel);
        prism(out, x, y, z + 2.0, 3.5, 4.5, 8, false, label);
        prism(out, x, y, z + 6.5, 3.4, 1.5, 8, true, pale);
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
    } else if survival::weapon::classic(item::def(id).weapon) {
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
        let what = [item::random_food(false, rng.next_f32() as f64), item::WATER, item::BAT];
        for i in 0..what.len() {
            let turn = self.player.yaw + ((i as f32) - 1.0) * 0.45 + 0.17;
            let far = 90.0 + 35.0 * (i as f64);
            let mut x = self.player.x - (sin(turn) as f64) * far;
            let mut y = self.player.y - (cos(turn) as f64) * far;
            let z = world.footing(x, y);
            world.collide_circle(&mut x, &mut y, 8.0, z, &mut self.scratch);
            let z = world.stand(x, y, self.player.z);
            self.loot.ground.push(Ground { x: x, y: y, z: z, stack: Stack { item: what[i], count: item::def(what[i]).pickup } });
        }
    }

    // A free spot on the floor of a room for a thing to lie.
    fn floor_spot(&self, world: &World, h: &HouseWalk, plan_at: usize, floor: usize, room: usize, rng: &mut Rng) -> Option<(f64, f64, f64)> {
        let plan = &world.plans[plan_at].plan;
        let rects = &plan.floors[floor].rooms[room].rects;
        if rects.is_empty() {
            return None;
        }
        let cell_a = h.spec.w / (plan.cw as f64);
        let cell_f = h.spec.d / (plan.ch as f64);
        let z = h.floor_z(floor);
        for n in 0..24 {
            let r = rects[n % rects.len()];
            let a = h.a0 + (r[0] + (r[2] - r[0]) * (rng.next_f32() as f64)) * cell_a;
            let f = h.f0 + (r[1] + (r[3] - r[1]) * (rng.next_f32() as f64)) * cell_f;
            let (mut x, mut y) = housewalk::to_world(&h.spec, a, f);
            let (wx, wy) = (x, y);
            if !world.push_houses(&mut x, &mut y, 10.0, z) && h.indoors(wx, wy, z + 5.0) && (world.stand(wx, wy, z) - z).abs() < 1.0 {
                return Some((wx, wy, z));
            }
        }
        None
    }

    // Puts the floor things of the open houses round the player into `ground`, each house once.
    fn seed_floors(&mut self, world: &World) {
        let ccx = (self.player.x / 1000.0).floor() as i32;
        let ccy = (self.player.y / 1000.0).floor() as i32;
        let mut left = HOUSES_A_STEP;
        let mut rolled: Vec<Rolled> = Vec::new();
        for dy in -1..2 {
            for dx in -1..2 {
                let slot = match world.get(ccx + dx, ccy + dy) {
                    Some(i) => i,
                    None => continue,
                };
                let open = &world.slots[slot].open;
                for k in 0..open.len() {
                    if left == 0 {
                        return;
                    }
                    let h = &open[k];
                    let key = house_key(&h.spec);
                    if self.loot.seeded.iter().any(|s| *s == key) {
                        continue;
                    }
                    let at = match housewalk::find_plan(&world.plans, &h.spec) {
                        Some(p) if world.plans[p].ready() => p,
                        _ => continue,
                    };
                    left -= 1;
                    self.loot.seeded.push(key);
                    let house = self.house_loot_seed(world, &h.spec);
                    for floor in 0..h.storeys.min(world.plans[at].plan.floors.len()) {
                        for room in 0..world.plans[at].plan.floors[floor].rooms.len() {
                            let kind = world.plans[at].plan.floors[floor].rooms[room].kind;
                            room_things(house, &world.plans[at].pieces, floor, room, kind, &mut rolled);
                            let mut rng = Rng::new(mix(room_seed(house, floor, room), 0x5b07));
                            for i in 0..rolled.len() {
                                if rolled[i].at != loot::NOWHERE {
                                    continue;
                                }
                                if let Some((x, y, z)) = self.floor_spot(world, h, at, floor, room, &mut rng) {
                                    self.loot.ground.push(Ground { x: x, y: y, z: z, stack: rolled[i].stack });
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // May a target be acted on from where the player stands? Its score (less is better), or None.
    fn score(&mut self, world: &World, t: &Target, best: f64) -> Option<f64> {
        if (t.z - self.player.z).abs() > SAME_FLOOR {
            return None;
        }
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let (d, qx, qy) = nearest_point(t, px, py);
        if d > reach_of(t) {
            return None;
        }
        let ahead_x = -(sin(self.player.yaw) as f64);
        let ahead_y = -(cos(self.player.yaw) as f64);
        let toward = |x: f64, y: f64| -> f64 {
            let dx = x - px;
            let dy = y - py;
            let l = (dx * dx + dy * dy).sqrt();
            if l < 12.0 {
                1.0
            } else {
                (dx * ahead_x + dy * ahead_y) / l
            }
        };
        let facing = toward(qx, qy).max(toward(t.x, t.y));
        let mut s = score_of(d, facing)?;
        if t.key.what == ON_GROUND && d <= AT_FEET {
            s -= AT_FEET;
        }
        if s >= best {
            return None;
        }
        // a clear line, to a point a little on this side of the thing's face
        let back = if d > 6.0 { 3.0 / d } else { 0.0 };
        let up = if t.key.what == IN_PIECE { 24.0 } else { 8.0 };
        let to = [qx + (px - qx) * back, qy + (py - qy) * back, t.z + up];
        if world.sight_blocked([px, py, pz + EYE], to, &mut self.scratch).is_some() {
            return None;
        }
        Some(s)
    }

    // The thing, piece or body E would act on, the nearest and most in front, and its score.
    fn find_target(&mut self, world: &World) -> (Option<Target>, f64) {
        let mut best: Option<Target> = None;
        let mut near = 1.0e12;
        let (px, py) = (self.player.x, self.player.y);
        for i in 0..self.loot.ground.len() {
            let g = self.loot.ground[i];
            if (g.x - px).abs() > loot::REACH || (g.y - py).abs() > loot::REACH {
                continue;
            }
            let key = Key { what: ON_GROUND, hx: 0, hy: 0, n: i as u32 };
            let t = Target { key: key, thing: g.stack.item, index: i, x: g.x, y: g.y, z: g.z, house: None, a0: 0.0, a1: 0.0, f0: 0.0, f1: 0.0 };
            if let Some(s) = self.score(world, &t, near) {
                near = s;
                best = Some(t);
            }
        }
        let bodies = self.bodies();
        for i in 0..bodies.len() {
            let b = bodies[i];
            let key = Key { what: ON_BODY, hx: 0, hy: 0, n: b.id };
            if self.emptied(key) {
                continue;
            }
            let t = Target { key: key, thing: b.kind, index: 0, x: b.x, y: b.y, z: b.z, house: None, a0: 0.0, a1: 0.0, f0: 0.0, f1: 0.0 };
            if let Some(s) = self.score(world, &t, near) {
                near = s;
                best = Some(t);
            }
        }
        let ccx = (px / 1000.0).floor() as i32;
        let ccy = (py / 1000.0).floor() as i32;
        for dy in -1..2 {
            for dx in -1..2 {
                let slot = match world.get(ccx + dx, ccy + dy) {
                    Some(i) => i,
                    None => continue,
                };
                let open = &world.slots[slot].open;
                for k in 0..open.len() {
                    let h = &open[k];
                    if (h.cx - px).abs() > h.reach + loot::REACH || (h.cy - py).abs() > h.reach + loot::REACH {
                        continue;
                    }
                    let at = match housewalk::find_plan(&world.plans, &h.spec) {
                        Some(p) if world.plans[p].ready() => p,
                        _ => continue,
                    };
                    let (hx, hy) = house_key(&h.spec);
                    for n in 0..world.plans[at].pieces.len() {
                        let p = world.plans[at].pieces[n];
                        if p.state == REMOVED || !loot::searchable(p.kind) || p.floor >= h.storeys {
                            continue;
                        }
                        let key = Key { what: IN_PIECE, hx: hx, hy: hy, n: piece_key(n, &p) };
                        if self.emptied(key) {
                            continue;
                        }
                        let b = piece_box(&p);
                        let (x, y) = housewalk::to_world(&h.spec, h.a0 + p.x, h.f0 + p.y);
                        let t = Target { key: key, thing: p.kind, index: n, x: x, y: y, z: h.floor_z(p.floor), house: Some(h.spec), a0: h.a0 + b.x0, a1: h.a0 + b.x1, f0: h.f0 + b.y0, f1: h.f0 + b.y1 };
                        if let Some(s) = self.score(world, &t, near) {
                            near = s;
                            best = Some(t);
                        }
                    }
                }
            }
        }
        (best, near)
    }

    // Searched and nothing left in it.
    fn emptied(&self, key: Key) -> bool {
        match self.loot.stored_at(key) {
            Some(i) => self.loot.stored[i].items.is_empty(),
            None => false,
        }
    }

    // What a search of a target will find.
    fn roll_source(&self, world: &World, t: &Target) -> Vec<Stack> {
        let mut out: Vec<Stack> = Vec::new();
        if t.key.what == ON_BODY {
            loot::body_contents(mix(mix(self.seed, 0xb0d7), t.key.n), t.thing, &mut out);
            return out;
        }
        let spec = match &t.house {
            Some(h) => *h,
            None => return out,
        };
        let at = match housewalk::find_plan(&world.plans, &spec) {
            Some(p) => p,
            None => return out,
        };
        // (by the key: a change of the file may have moved it in the list since)
        let n = match piece_of(&world.plans[at].pieces, t.key.n) {
            Some(n) => n,
            None => return out,
        };
        let p = world.plans[at].pieces[n];
        if p.state == REMOVED {
            return out;
        }
        let house = self.house_loot_seed(world, &spec);
        let mut rolled: Vec<Rolled> = Vec::new();
        let mut at_piece = n;
        if p.state == PLACED {
            placed_things(house, &p, placed_room_kind(&spec, &world.plans[at].plan, &p), &mut rolled);
            at_piece = 0;
        } else {
            let kind = world.plans[at].plan.floors[p.floor].rooms[p.room].kind;
            room_things(house, &world.plans[at].pieces, p.floor, p.room, kind, &mut rolled);
        }
        for i in 0..rolled.len() {
            if rolled[i].at == at_piece {
                loot::put_in(&mut out, rolled[i].stack);
            }
        }
        out
    }

    // The window of a searched source.
    fn open_window(&mut self, t: Target) {
        if let Some(i) = self.loot.stored_at(t.key) {
            let title = if t.key.what == ON_BODY { "body" } else { loot::container_name(t.thing) };
            let mut items: Vec<Stack> = Vec::new();
            for k in 0..self.loot.stored[i].items.len() {
                items.push(self.loot.stored[i].items[k]);
            }
            self.loot.container = Some(Container { title: title, items: items });
            self.loot.source = Some(t);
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
        let (d, _qx, _qy) = nearest_point(&t, px, py);
        if struck || s.keys.attack || (dx * dx + dy * dy).sqrt() > loot::MOVE_TOLERANCE || d > reach_of(&t) {
            self.loot.search = None;
            self.loot.source = None;
            return;
        }
        let whole = done.min(need).floor() as u32;
        while self.loot.noises < whole {
            self.loot.noises += 1;
            let quiet = if need > self.search_time(&t) { loot::SNEAK_NOISE } else { 1.0 };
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
        }
        let n = items.len() as f64;
        self.loot.stored.push(Stored { key: t.key, items: items });
        self.event(EventKind::SearchDone, t.x, t.y, t.z, n);
        self.open_window(t);
    }

    fn search_time(&self, t: &Target) -> f64 {
        if t.key.what == ON_BODY {
            loot::BODY_SECONDS
        } else {
            loot::SEARCH_SECONDS
        }
    }

    // E on what is in front: pick it up, open it again, or begin to search it.
    fn use_target(&mut self, world: &World, t: Target) {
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
        if self.loot.stored_at(t.key).is_some() {
            self.open_window(t);
            return;
        }
        let need = self.search_time(&t) * if self.sneaking { loot::SNEAK_TIME } else { 1.0 };
        self.loot.pending = self.roll_source(world, &t);
        self.loot.search = Some(Search { done: 0.0, need: need });
        self.loot.source = Some(t);
        self.loot.from_x = self.player.x;
        self.loot.from_y = self.player.y;
        self.loot.noises = 0;
        self.event(EventKind::SearchStarted, t.x, t.y, t.z, 0.0);
    }

    pub fn loot_step(&mut self, s: &Step, world: &mut World, _ch: &mut Character, _boom: &mut Boom) {
        if !self.loot.started {
            self.loot.started = true;
            self.start_things(world);
        }
        self.seed_floors(world);
        self.loot.target = None;
        if self.loot.container.is_some() {
            // the window shuts when its source is out of reach; E takes all, or shuts an empty one
            let empty = match &self.loot.container {
                Some(c) => c.items.is_empty(),
                None => true,
            };
            let far = match &self.loot.source {
                Some(t) => nearest_point(t, self.player.x, self.player.y).0 > reach_of(t),
                None => false,
            };
            if far || s.keys.attack || (s.keys.interact && empty) {
                self.close_container();
            } else if s.keys.interact {
                self.take_all();
            }
        } else if self.loot.search.is_some() {
            self.search_step(s);
        } else if !self.bag_open {
            let (target, score) = self.find_target(world);
            self.loot.target = target;
            self.door = self.find_door(world, score); // a door that is nearer than that
            if s.keys.interact && !self.loot.closed {
                if let Some(u) = self.door {
                    self.use_door(world, u);
                    self.door = self.find_door(world, score);
                } else if let Some(t) = self.loot.target {
                    self.use_target(world, t);
                    self.loot.target = if self.loot.search.is_none() && self.loot.container.is_none() { self.find_target(world).0 } else { None };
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
            return Some(if u.occupied { "Doorway blocked".to_string() } else if u.open { "Close door".to_string() } else { "Open door".to_string() });
        }
        let t = self.loot.target?;
        let mut words = String::new();
        if t.key.what == ON_GROUND {
            words.push_str("Take ");
            words.push_str(word(t.thing));
        } else {
            words.push_str(if self.loot.stored_at(t.key).is_some() { "Open " } else { "Search " });
            words.push_str(if t.key.what == ON_BODY { "body" } else { loot::container_name(t.thing) });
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
        let (x, y, z) = (self.player.x, self.player.y, self.player.z);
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

    // Houses changed, at once: the pieces of a changed house's furniture are numbered anew, so a search or a window on one ends, and
    // what its cupboards held is forgotten.
    pub(crate) fn loot_forget_houses(&mut self, world: &mut World, change: &mut HouseChange) {
        let on = match &self.loot.source {
            Some(t) => t.house,
            None => None,
        };
        if let Some(h) = on {
            if change.renamed(world, h.lcx, h.lcy) {
                self.close_container();
            }
        }
        let mut k = 0;
        while k < self.loot.stored.len() {
            let key = self.loot.stored[k].key;
            if key.what == IN_PIECE && change.renamed(world, key.hx as f64, key.hy as f64) {
                self.loot.stored.remove(k);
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

    // A search or a window on a piece that the edits took away, or put another in the place of, ends. (Its place in the list may
    // have moved: the key says which it is.)
    pub(crate) fn loot_follow_furniture(&mut self, world: &World) {
        let t = match self.loot.source {
            Some(t) => t,
            None => return,
        };
        let spec = match t.house {
            Some(h) => h,
            None => return,
        };
        let at = match housewalk::find_plan(&world.plans, &spec) {
            Some(p) if world.plans[p].ready() => p,
            _ => return,
        };
        let pieces = &world.plans[at].pieces;
        let there = match piece_of(pieces, t.key.n) {
            Some(n) => {
                let p = pieces[n];
                let b = piece_block(&spec, &p);
                p.state != REMOVED && p.kind == t.thing && b.a0 == t.a0 && b.a1 == t.a1 && b.f0 == t.f0 && b.f1 == t.f1
            }
            None => false,
        };
        if !there {
            self.close_container();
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
        for i in 0..self.loot.ground.len() {
            let g = self.loot.ground[i];
            if (g.x - self.player.x).abs() > DRAW_RANGE || (g.y - self.player.y).abs() > DRAW_RANGE {
                continue;
            }
            // each lies its own way, from where it is
            let turn = ((mix((g.x.floor() as i64) as u32, (g.y.floor() as i64) as u32) % 628) as f32) * 0.01;
            shape(out, g.x - ox, g.y - oy, g.z + 0.3, turn, g.stack.item);
        }
    }

    // How many stacks are left in the piece kept under `n` (piece_key: its place in the list for one of the seed's) of the house at
    // `spec`; None if not searched.
    pub fn left_in_piece(&self, spec: &HouseSpec, n: usize) -> Option<usize> {
        let (hx, hy) = house_key(spec);
        let i = self.loot.stored_at(Key { what: IN_PIECE, hx: hx, hy: hy, n: n as u32 })?;
        Some(self.loot.stored[i].items.len())
    }
}
