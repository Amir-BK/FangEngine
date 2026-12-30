// survive_loot - the things that lie about in houses and are picked up one by one, the searching of bodies, the container window's
// state, and the things lying on the ground. Rules: survival::loot; where a thing lies: spots.rs. Owner: the loot slice.
//
// What a room holds is rolled from its seed (the world's, the house's, the storey and the room), so it does not depend on what was
// visited first, and so is where each thing lies. The things of the open houses round the player are laid out in `houses`; that is
// worked out again from the plan whenever the house is back or its furniture changes, so only what was taken is kept (`taken`).
// A thing goes with the piece it lies on: a piece that an edit file removes takes the untaken things on it with it (and the undoing of
// that brings them back); what was taken stays taken. The things on the open ground (and what was dropped) are in `ground`.

use fang::batch::Batch;
use fang::color::Color;
use fang::math::{atan2, cos, sin, Vec3};
use fang::rng::Rng;
use survival::bag::{self, Entry, Stack, SHOWN};
use survival::foe::{self, FoeKind};
use survival::item;
use survival::loot::{self, Rolled};
use survival::weapon;
use worldgen::furnish::front_of;
use worldgen::furnish::{stands_on, Piece, NO_ROOM, PLACED, REMOVED, TABLE_LAMP};
use worldgen::houseplan::{HousePlan, ROOM_HALL, ROOM_KITCHEN};

pub use crate::pieces::piece_key;
pub(crate) use crate::pieces::{mix, place_hash};
use crate::digest::Mix;
use crate::doorways::Seeker;
use crate::character::Boom;
use crate::character::Character;
use crate::housechange::{self, HouseChange};
use crate::housewalk::{self, HouseWalk};
use crate::nightlights;
use crate::oldarms;
use crate::olditems;
use crate::shapes::{prism, pt, quad_pts, tri_pts};
use crate::shelves::{distance_to, house_key, reach_of, Key, Opening, Shelves, Target, Thing, IN_CRATE, IN_HOUSE, NO_KEY, ON_BODY, ON_FRONT, ON_GROUND};
use crate::spots::{self, Bounds, Home, Laid, NO_PIECE};
use crate::survive::{Aim, EventKind, Step, Survival};
use crate::people;
use crate::survive_foes::{gear_of, Body};
use crate::survive_blast::Lit;
use crate::survive_within::Within;
use crate::town::HouseSpec;
use crate::world::World;

const START_ROUND: f64 = 400.0; // of the things that lie about a new life's start
pub const DOOR_FIRST: f64 = 30.0; // a door may be this much farther than what else E would work, and still goes first
pub const NPC_BODY: u32 = 1 << 31; // with an NPC's number: its body's id among the BodyRefs, which no zombie's comes to
const GRACE: f64 = 0.25; // seconds after E in which the figure may still be coming to a stop
pub struct Ground {
    pub id: u32, // its own among these, from 1 on
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub stack: Stack,
    pub cargo: Vec<Entry>, // what is in it, if it is a garment (place INSIDE, as gamerules_rs::pack::part gives it)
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

struct Stored {
    key: Key,
    items: Vec<Stack>,
}

pub struct Loot {
    pub ground: Vec<Ground>,
    pub search: Option<Search>,       // under way
    pub container: Option<Container>, // open in its window
    pub shown: [u32; SHOWN],          // the garments on the ground whose grids the window shows, by slot (Ground::id; 0: free)
    made: u32,                        // the last id given to a thing on the ground
    pub within: Vec<Within>,          // the things of a house within reach, while a window is open (survive_within.rs),
    pub(crate) named: u32,            // and the last number given to one
    pub bodies: Vec<BodyRef>,         // more of them than the foes' own, for checks
    stored: Vec<Stored>,              // every searched body, with what is left in it
    rummaged: Vec<Stored>,            // what NPCs left on a zombie's body that the player has not searched (survive_npcday.rs)
    pub shelves: Shelves,             // the things and fronts of the houses
    pub(crate) started: bool,         // the things near the start are there
    pub(crate) target: Option<Target>,           // what E would do
    pub(crate) source: Option<Target>, // of the search or the window
    pending: Vec<Stack>,              // what the search under way will find
    from_x: f64,                      // where it began
    from_y: f64,
    noises: u32,
    closed: bool, // the window was closed in this step: E does not open it again
    bodies_scratch: Vec<BodyRef>,
    lying_scratch: Vec<Body>,
    things_scratch: Vec<(Target, f64)>,
    dead_scratch: Vec<Target>,
}

impl Loot {
    // For Game::fingerprint.
    pub(crate) fn mix(&self, m: &mut Mix) {
        for g in self.ground.iter() {
            m.long(g.x);
            m.long(g.y);
            m.long(g.z);
            m.stack(&g.stack);
            m.int(g.id as i64);
            for e in g.cargo.iter() {
                m.entry(e);
            }
        }
        if self.shown.iter().all(|&id| id == 0) {
            m.word(u64::MAX);
        } else {
            for &id in self.shown.iter() {
                m.int(id as i64);
            }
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
        for s in self.rummaged.iter() {
            m.int(s.key.n as i64);
            for i in s.items.iter() {
                m.stack(i);
            }
        }
        for h in self.shelves.houses.iter() {
            m.int(h.hx);
            m.int(h.hy);
            for t in h.things.iter() {
                m.long(t.x);
                m.long(t.y);
                m.long(t.z);
                m.stack(&t.stack);
            }
        }
        for g in self.shelves.gone.iter() {
            m.int(g.hx);
            m.int(g.hy);
            m.int(g.id as i64);
            m.int(g.count as i64);
        }
        for o in self.shelves.opened.iter() {
            m.int(o.0);
            m.int(o.1);
            m.int(o.2 as i64);
        }
    }

    // `seed`: the game's.
    pub fn new(seed: u32) -> Loot {
        Loot { ground: Vec::new(), search: None, container: None, shown: [0; SHOWN], made: 0, within: Vec::new(), named: 0, bodies: Vec::new(), stored: Vec::new(), rummaged: Vec::new(), shelves: Shelves::new(seed), started: false, target: None, source: None, pending: Vec::new(), from_x: 0.0, from_y: 0.0, noises: 0, closed: false, bodies_scratch: Vec::new(), lying_scratch: Vec::new(), things_scratch: Vec::new(), dead_scratch: Vec::new() }
    }

    // A thing comes to lie on the ground, with what is in it. Answers its id.
    pub fn lay(&mut self, x: f64, y: f64, z: f64, stack: Stack, cargo: Vec<Entry>) -> u32 {
        self.made += 1;
        let id = self.made;
        self.ground.push(Ground { id: id, x: x, y: y, z: z, stack: stack, cargo: cargo });
        id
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

// The loot seed of a house in a game with this seed: the game's and the lot's.
pub fn house_seed(seed: u32, world: &World, spec: &HouseSpec) -> u32 {
    mix(seed, housewalk::house_seed(&world.seed, spec))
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
    room_things_with(house, pieces, floor, room, kind, Table::Plain, out);
}

// What the rooms of a game's houses are filled from.
#[derive(Clone, Copy, PartialEq)]
pub enum Table {
    Plain,
    Arms,                  // the newer weapons too
    Round { sure: usize }, // battle royale's own (loot::round_room); this room of the ground floor has a gun for certain
}

fn room_things_with(house: u32, pieces: &Vec<Piece>, floor: usize, room: usize, kind: u8, table: Table, out: &mut Vec<Rolled>) {
    let mut own: Vec<usize> = Vec::new();
    let mut kinds: Vec<u8> = Vec::new();
    for i in 0..pieces.len() {
        if pieces[i].floor == floor && pieces[i].room == room && pieces[i].state != PLACED && pieces[i].kind != TABLE_LAMP {
            own.push(i);
            kinds.push(pieces[i].kind);
        }
    }
    let seed = room_seed(house, floor, room);
    match table {
        Table::Round { sure } => loot::round_room(seed, floor == 0 && room == sure, kind, &kinds, out),
        _ => roll_with(seed, kind, &kinds, table == Table::Arms, out),
    }
    for i in 0..out.len() {
        if out[i].at != loot::NOWHERE {
            out[i].at = own[out[i].at];
        }
    }
}

// The same for a room of the building `civic`: nothing in a flat that has been cleared out (flats.rs).
pub fn things_in(civic: u8, house: u32, pieces: &Vec<Piece>, floor: usize, room: usize, kind: u8, out: &mut Vec<Rolled>) {
    things_in_with(civic, house, pieces, floor, room, kind, Table::Plain, out);
}

pub fn things_in_with(civic: u8, house: u32, pieces: &Vec<Piece>, floor: usize, room: usize, kind: u8, table: Table, out: &mut Vec<Rolled>) {
    room_things_with(house, pieces, floor, room, kind, table, out);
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
        _ => match crate::wharf::supplies(kind) {
            Some(s) => s,
            None => return false,
        },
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

// What the room of a public building may hold to wear (loot::garment): packs and vests where police and soldiers were, work
// clothes in sheds, port and industry, what a hiker takes along up on the mountain.
fn place_clothes(kind: u8) -> loot::Chances {
    use crate::{barn, bunker, lighthouse, lodge, portside, premises, sheds, ship, sites, transmitter};
    use worldgen::civic::{FIRE, POLICE, POWER, SCHOOL};
    use worldgen::outposts::{BASE, NUCLEAR, PRISON, WATCH};
    const SERVICE: u8 = crate::civic::SERVICE;
    const POLICE_ROOM: u8 = SERVICE + POLICE;
    const SCHOOL_ROOM: u8 = SERVICE + SCHOOL;
    const FIRE_ROOM: u8 = SERVICE + FIRE;
    const POWER_ROOM: u8 = SERVICE + POWER;
    const NUCLEAR_ROOM: u8 = SERVICE + NUCLEAR;
    const PRISON_ROOM: u8 = SERVICE + PRISON;
    const BASE_ROOM: u8 = SERVICE + BASE;
    const WATCH_ROOM: u8 = SERVICE + WATCH;
    const CONTROL_ROOM: u8 = SERVICE + sites::CONTROL;
    const HANGAR_ROOM: u8 = SERVICE + sites::HANGAR;
    const GATE_ROOM: u8 = SERVICE + sites::GATEHOUSE;
    const STORE_ROOM: u8 = SERVICE + sites::STORE;
    match kind {
        POLICE_ROOM => &[(item::VEST, 150), (item::JACKET, 60), (item::CAP, 60), (item::TACTICAL_PACK, 50)],
        BASE_ROOM => &[(item::VEST, 120), (item::CARGO_PANTS, 80), (item::BOONIE, 60), (item::TACTICAL_PACK, 80)],
        GATE_ROOM => &[(item::VEST, 80), (item::JACKET, 60), (item::CAP, 60)],
        WATCH_ROOM => &[(item::BOONIE, 120), (item::JACKET, 60), (item::VEST, 60), (item::HIKING_PACK, 80)],
        CONTROL_ROOM => &[(item::JACKET, 100), (item::CAP, 50)],
        bunker::BUNKS => &[(item::VEST, 120), (item::CARGO_PANTS, 120), (item::BOONIE, 80), (item::JACKET, 80)],
        bunker::STORES | bunker::ARMOURY => &[(item::VEST, 160), (item::TACTICAL_PACK, 160)],
        PRISON_ROOM => &[(item::TEE, 100), (item::JEANS, 100), (item::BEANIE, 50)],
        SCHOOL_ROOM => &[(item::DAYPACK, 180), (item::HOODIE, 40), (item::CAP, 30)],
        FIRE_ROOM => &[(item::JACKET, 150), (item::CARGO_PANTS, 100)],
        POWER_ROOM | NUCLEAR_ROOM | HANGAR_ROOM => &[(item::CARGO_PANTS, 100), (item::JACKET, 60), (item::CAP, 40)],
        STORE_ROOM => &[(item::CARGO_PANTS, 80), (item::JACKET, 50), (item::VEST, 40), (item::FIELD_PACK, 80)],
        premises::BACKROOM => &[(item::CARGO_PANTS, 120), (item::CAP, 80), (item::FIELD_PACK, 40)],
        barn::HALL => &[(item::CARGO_PANTS, 120), (item::JACKET, 90), (item::CAP, 60), (item::HIKING_PACK, 60)],
        lodge::HALL => &[(item::JACKET, 120), (item::BEANIE, 90), (item::HOODIE, 60), (item::HIKING_PACK, 60)],
        lodge::SKIS => &[(item::JACKET, 180), (item::BEANIE, 120), (item::CARGO_PANTS, 80), (item::HIKING_PACK, 120)],
        portside::WAREHOUSE_ROOM => &[(item::CARGO_PANTS, 180), (item::JACKET, 120)],
        portside::FISH_ROOM => &[(item::JACKET, 120), (item::CARGO_PANTS, 80), (item::BEANIE, 60)],
        portside::LOBBY => &[(item::JACKET, 100), (item::CAP, 50)],
        sheds::SHED | sheds::BENCH => &[(item::CARGO_PANTS, 100), (item::JACKET, 80), (item::BEANIE, 70)],
        ship::CABIN => &[(item::TEE, 60), (item::JEANS, 60), (item::HOODIE, 100), (item::JACKET, 100), (item::BEANIE, 50)],
        ship::HOLD => &[(item::CARGO_PANTS, 100), (item::FIELD_PACK, 80)],
        lighthouse::WATCHROOM => &[(item::JACKET, 150), (item::BEANIE, 100)],
        transmitter::OPERATOR => &[(item::HOODIE, 120), (item::CAP, 80)],
        _ => &[],
    }
}

// ---- the newer weapons, their rounds and what is fitted to a gun (docs/design/arms.md, "Where they are found"); only with the switch for them

// What a room of a kind may hold of them, or of what water is carried in: (item, in how many of 1000 such rooms). One draw over the list, so that each comes as often as it says and
// no room has two.
pub fn place_arms(kind: u8) -> loot::Chances {
    use crate::{barn, bunker, lodge, portside, premises, sheds, ship, sites};
    use worldgen::civic::{FIRE, POLICE, SCHOOL};
    use worldgen::outposts::{BASE, WATCH};
    const SERVICE: u8 = crate::civic::SERVICE;
    const POLICE_ROOM: u8 = SERVICE + POLICE;
    const SCHOOL_ROOM: u8 = SERVICE + SCHOOL;
    const FIRE_ROOM: u8 = SERVICE + FIRE;
    const BASE_ROOM: u8 = SERVICE + BASE;
    const WATCH_ROOM: u8 = SERVICE + WATCH;
    const HANGAR_ROOM: u8 = SERVICE + sites::HANGAR;
    const GATE_ROOM: u8 = SERVICE + sites::GATEHOUSE;
    match kind {
        BASE_ROOM => &[(item::AK, 40), (item::CARBINE, 60), (item::SUPPRESSOR, 40), (item::RED_DOT, 40), (item::SCOPE, 30), (item::FOREGRIP, 30), (item::BIPOD, 30), (item::BIG_MAGAZINE, 40), (item::AMMO_762, 60), (item::AMMO_556, 60), (item::CANTEEN, 40), (item::EMPTY_CANTEEN, 60)],
        worldgen::houseplan::ROOM_BEDROOM => &[(item::AK, 2), (item::REVOLVER, 8), (item::AMMO_44, 6)],
        GATE_ROOM => &[(item::CARBINE, 30), (item::HALF_CANTEEN, 40)],
        POLICE_ROOM => &[(item::REVOLVER, 40), (item::SUPPRESSOR, 20), (item::RED_DOT, 40), (item::BIG_MAGAZINE, 30)],
        barn::HALL => &[(item::REVOLVER, 10), (item::SAWN_OFF, 12), (item::CROSSBOW, 12), (item::MACHETE, 20), (item::SLEDGE, 20), (item::BOLTS, 10), (item::EMPTY_CANTEEN, 40)],
        lodge::HALL => &[(item::REVOLVER, 10), (item::CROSSBOW, 20), (item::SCOPE, 20), (item::CANTEEN, 60)],
        sheds::SHED => &[(item::SAWN_OFF, 8), (item::CROSSBOW, 10), (item::MACHETE, 25), (item::CROWBAR, 30), (item::BOLTS, 10), (item::EMPTY_CANTEEN, 40)],
        sheds::BENCH => &[(item::SAWN_OFF, 10), (item::CROWBAR, 40)],
        WATCH_ROOM => &[(item::CROSSBOW, 25), (item::SCOPE, 40), (item::HALF_CANTEEN, 100)],
        portside::WAREHOUSE_ROOM => &[(item::MACHETE, 20), (item::CROWBAR, 40), (item::SLEDGE, 20)],
        FIRE_ROOM => &[(item::FIRE_AXE, 150), (item::EMPTY_CANTEEN, 60)],
        ship::HOLD => &[(item::FIRE_AXE, 40)],
        SCHOOL_ROOM => &[(item::FIRE_AXE, 15)],
        // (the island's one bunker: worth the climb)
        bunker::ARMOURY => &[(item::CARBINE, 260), (item::AK, 220), (item::BIG_MAGAZINE, 120), (item::SUPPRESSOR, 100), (item::SCOPE, 100), (item::RED_DOT, 100), (item::FOREGRIP, 100)],
        bunker::GUARD => &[(item::CARBINE, 120), (item::REVOLVER, 80), (item::RED_DOT, 60)],
        bunker::OFFICER => &[(item::REVOLVER, 250)],
        bunker::STORES => &[(item::CROWBAR, 80), (item::EMPTY_CANTEEN, 120)],
        bunker::MESS => &[(item::HALF_CANTEEN, 120)],
        bunker::HUT => &[(item::CROWBAR, 60), (item::MACHETE, 40), (item::EMPTY_CANTEEN, 80)],
        premises::BACKROOM => &[(item::CROWBAR, 40), (item::EMPTY_BOTTLE, 80)],
        HANGAR_ROOM => &[(item::SLEDGE, 30)],
        worldgen::houseplan::ROOM_KITCHEN => &[(item::EMPTY_BOTTLE, 80), (item::EMPTY_CANTEEN, 8)],
        premises::KITCHEN | premises::DINING => &[(item::EMPTY_BOTTLE, 120)],
        _ => &[],
    }
}

// That of one room, if it has one, in a piece that holds things (on the floor where there is none); a gun with a pile of its rounds. By draws
// nobody else takes (1200 and 1201), after everything else, so that nothing that is found without them moves.
fn weapons_of(seed: u32, kind: u8, kinds: &Vec<u8>, out: &mut Vec<Rolled>) {
    let list = place_arms(kind);
    let pick = mix(seed, 1200) % 1000;
    let mut sum = 0;
    let mut what = None;
    for i in 0..list.len() {
        sum += list[i].1;
        if pick < sum {
            what = Some(list[i].0);
            break;
        }
    }
    let what = match what {
        Some(w) => w,
        None => return,
    };
    let mut into: Vec<usize> = Vec::new();
    for i in 0..kinds.len() {
        if loot::searchable(kinds[i]) {
            into.push(i);
        }
    }
    let at = if into.is_empty() { loot::NOWHERE } else { into[mix(seed, 1201) as usize % into.len()] };
    out.push(Rolled { stack: Stack { item: what, count: item::def(what).pickup }, at: at });
    let gun = weapon::def(item::def(what).weapon);
    if item::def(what).kind == item::Kind::Weapon && gun.gun {
        out.push(Rolled { stack: Stack { item: gun.ammo, count: item::def(gun.ammo).pickup }, at: at });
    }
}

// The garment a room has beside its other things (at most one): in a wardrobe or a drawer if the room has one, else in another
// piece that holds things; a room with none of those has none.
fn dress(seed: u32, kind: u8, kinds: &Vec<u8>, out: &mut Vec<Rolled>) -> bool {
    let list = if kind >= crate::civic::SERVICE { place_clothes(kind) } else { loot::home_clothes(kind) };
    let what = match loot::garment(seed, list) {
        Some(w) => w,
        None => return false,
    };
    let mut into: Vec<usize> = Vec::new();
    for i in 0..kinds.len() {
        if kinds[i] == loot::WARDROBE || kinds[i] == loot::DRESSER {
            into.push(i);
        }
    }
    if into.is_empty() {
        for i in 0..kinds.len() {
            if loot::searchable(kinds[i]) {
                into.push(i);
            }
        }
    }
    if into.is_empty() {
        return false;
    }
    let at = into[mix(seed, 960) as usize % into.len()];
    out.push(Rolled { stack: Stack { item: what, count: 1 }, at: at });
    true
}

// The roll of one seed over a list of pieces of the kinds `kinds` in a room of houseplan kind `kind`: `at` indexes `kinds`.
pub fn roll_for(seed: u32, kind: u8, kinds: &Vec<u8>, out: &mut Vec<Rolled>) {
    things_for(seed, kind, kinds, out);
    // (last, so that nothing above takes it for one of its own and changes it)
    let mut garment: Vec<Rolled> = Vec::new();
    if dress(seed, kind, kinds, &mut garment) {
        out.push(garment[0]);
    }
}

// The same, and with `arms` what the room has of the newer weapons.
pub fn roll_with(seed: u32, kind: u8, kinds: &Vec<u8>, arms: bool, out: &mut Vec<Rolled>) {
    roll_for(seed, kind, kinds, out);
    if arms {
        weapons_of(seed, kind, kinds, out);
    }
}

// ---- what goes up (docs/design/destruction.md, "Explosives"): in how many of a hundred rooms, all times Mode::explosives

const GRENADES_STORE: f64 = 100.0 / 3.0; // the barracks' arms room and an airfield's store hut: one or two
const GRENADES_POLICE: f64 = 10.0; // the police's evidence room: one
const CHARGES_STORE: f64 = 20.0; // an airfield's store hut, the freighter's hold, a power station
const BOTTLES_KITCHEN: f64 = 100.0 / 9.0; // a home's kitchen
const BOTTLES_BACK: f64 = 100.0 / 3.0; // a shop's store room, a diner's kitchen, a fisherman's shed and smokehouse
const ROUND_GRENADES: [f64; 2] = [3.7, 1.8]; // in a round: in a room, and in each of its pieces with fronts; a little rarer than fire bottles
const ROUND_CHARGES: [f64; 2] = [0.9, 0.45];

fn hundredth(rng: &mut Rng) -> f64 {
    (rng.next_f32() as f64) * 100.0
}

// What goes up that one room has, after everything else it holds and by a generator of its own, so that nothing that is found without them moves.
// `arms_room`: one of the barracks' or the police's (civicrooms.rs). A gas bottle stands on the floor, the rest lie where a room's things do.
pub fn explosives_in(house: u32, pieces: &Vec<Piece>, floor: usize, room: usize, kind: u8, round: bool, arms_room: bool, much: f64, out: &mut Vec<Rolled>) {
    use crate::{premises, sheds, ship, sites};
    use worldgen::civic::{POLICE, POWER};
    const SERVICE: u8 = crate::civic::SERVICE;
    let mut into: Vec<usize> = Vec::new();
    for i in 0..pieces.len() {
        let p = &pieces[i];
        if p.floor == floor && p.room == room && p.state != PLACED && p.kind != TABLE_LAMP && loot::searchable(p.kind) {
            into.push(i);
        }
    }
    let mut rng = Rng::new(room_seed(house, floor, room) ^ 0x60A7_B175);
    // where a thing of the room lies: in one of its pieces, and on the floor where there is none
    let pick = (rng.next_f32() * (into.len() as f32)) as usize;
    let at = if into.is_empty() { loot::NOWHERE } else { into[pick.min(into.len() - 1)] };
    let grenade = hundredth(&mut rng);
    let second = hundredth(&mut rng);
    let charge = hundredth(&mut rng);
    let bottle = hundredth(&mut rng);
    let one = |what: item::ItemId, at: usize| Rolled { stack: Stack { item: what, count: 1 }, at: at };
    let kitchen = kind == ROOM_KITCHEN;
    if round {
        // (four in ten of a room's lie open on the floor)
        let lies = if second < 40.0 { loot::NOWHERE } else { at };
        if grenade < ROUND_GRENADES[0] * much {
            out.push(one(item::GRENADE, lies));
        }
        if charge < ROUND_CHARGES[0] * much {
            out.push(one(item::CHARGE, lies));
        }
        for i in 0..into.len() {
            let g = hundredth(&mut rng);
            let c = hundredth(&mut rng);
            if !loot::has_fronts(pieces[into[i]].kind) || out.iter().any(|o| o.at == into[i]) {
                continue;
            }
            if g < ROUND_GRENADES[1] * much {
                out.push(one(item::GRENADE, into[i]));
            } else if c < ROUND_CHARGES[1] * much {
                out.push(one(item::CHARGE, into[i]));
            }
        }
        if (kitchen || kind == premises::KITCHEN) && bottle < BOTTLES_KITCHEN * much {
            out.push(one(item::GAS_BOTTLE, loot::NOWHERE));
        }
        return;
    }
    let store = kind == SERVICE + sites::STORE;
    let police = kind == SERVICE + POLICE;
    let military = store || (arms_room && !police);
    let grenades = if military { GRENADES_STORE } else if arms_room { GRENADES_POLICE } else { 0.0 };
    if grenade < grenades * much {
        out.push(one(item::GRENADE, at));
        if military && second < 50.0 {
            out.push(one(item::GRENADE, at));
        }
    }
    if (store || kind == ship::HOLD || kind == SERVICE + POWER) && charge < CHARGES_STORE * much {
        out.push(one(item::CHARGE, at));
    }
    let back = kind == premises::STOREROOM || kind == premises::KITCHEN || kind == sheds::SHED || kind == sheds::BENCH;
    let bottles = if kitchen { BOTTLES_KITCHEN } else if back { BOTTLES_BACK } else { 0.0 };
    if bottle < bottles * much {
        out.push(one(item::GAS_BOTTLE, loot::NOWHERE));
    }
}

// All of a room but that garment.
fn things_for(seed: u32, kind: u8, kinds: &Vec<u8>, out: &mut Vec<Rolled>) {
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
    // One independent chance per room, but not in one that has a garment (dress): a house is not to be fuller for its clothes.
    // Prefer the furniture that normally holds the supply.
    if mix(seed, 710) % 100 < 26 && loot::garment(seed, loot::home_clothes(kind)).is_none() {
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
pub fn word(id: item::ItemId) -> &'static str {
    const SHORT: [&str; item::COUNT] = ["beans", "soup", "ration bar", "chips", "chocolate", "crackers", "apple", "peanut butter", "soda", "cereal", "MRE", "water", "bandages", "medkit", "bat", "knife", "hatchet", "pistol", "shotgun", "rifle", "rounds", "shells", "rifle rounds", "wood", "nails", "cloth", "scrap", "clothes", "Mosin-Nagant", "M1 Garand", "Winchester", "bread loaf", "cheese wedge", "pear", "strawberry jam", "wild berries", "field mushrooms", "twine", "duct tape", "batteries", "soap", "daypack", "field pack", "hiking pack", "tactical pack", "cap", "beanie", "boonie hat", "jacket", "hoodie", "vest", "cargo pants", "submachine gun", "fire bottle", "T-shirt", "jeans", "nail bat", "wooden spear", "jam bread", "cheese bread", "AK-47", "service rifle", "revolver", "sawn-off", "crossbow", "machete", "fire axe", "crowbar", "sledgehammer", "7.62 rounds", "5.56 rounds", ".44 rounds", "bolts", "suppressor", "scrap suppressor", "red dot sight", "rifle scope", "foregrip", "bipod", "extended magazine", "empty bottle", "canteen", "half-full canteen", "empty canteen", "grenade", "pipe bomb", "charge", "gas bottle", "helmet", "bandana", "sunglasses", "raw meat", "cooked meat", "pelt"];
    if (id as usize) < SHORT.len() {
        SHORT[id as usize]
    } else {
        item::def(id).name
    }
}

// The word for what is searched.
fn source_name(what: u8) -> &'static str {
    if what == IN_CRATE { "supply crate" } else { "body" }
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

// Where a lit thing's own frame lies: the foot of it in the world, and its three axes as the renderer has them (x, up, south): its length, what
// is up on it, its width. It tumbles end over end while it flies fast and comes to lie flat as it slows; one on a wall lies flat against that.
fn lit_frame(l: &Lit) -> ([f64; 3], Vec3, Vec3, Vec3) {
    let half = survival::blast::throw(l.what).half;
    if l.off[2] < 0.5 {
        let up = Vec3::new(l.off[0] as f32, 0.0, l.off[1] as f32);
        let along = Vec3::new(-l.off[1] as f32, 0.0, l.off[0] as f32);
        let back = half * 0.5;
        return ([l.at[0] - l.off[0] * back, l.at[1] - l.off[1] * back, l.at[2]], along, up, along.cross(up));
    }
    let speed = (l.v[0] * l.v[0] + l.v[1] * l.v[1] + l.v[2] * l.v[2]).sqrt();
    let flat = (l.roll / 3.14159265 + 0.5).floor() * 3.14159265;
    let tilt = (flat + (l.roll - flat) * (speed / 150.0).min(1.0)) as f32;
    let (c, s) = (cos(l.yaw as f32), sin(l.yaw as f32));
    let (ct, st) = (cos(tilt), sin(tilt));
    let x = Vec3::new(c * ct, st, s * ct);
    let y = Vec3::new(-c * st, ct, -s * st);
    // (it tumbles about its middle, so the foot goes round that)
    let foot = [l.at[0] - y.x as f64 * half, l.at[1] - y.z as f64 * half, l.at[2] - y.y as f64 * half];
    (foot, x, y, Vec3::new(-s, 0.0, c))
}

// The place `along` the length of a lit thing and `up` over its foot.
pub fn lit_point(l: &Lit, along: f64, up: f64) -> [f64; 3] {
    let (foot, x, y, _) = lit_frame(l);
    [foot[0] + x.x as f64 * along + y.x as f64 * up, foot[1] + x.z as f64 * along + y.z as f64 * up, foot[2] + x.y as f64 * along + y.y as f64 * up]
}

// The shape of a lit thing where it is and as it is turned, about (ox, oy) as the origin.
pub fn lit_shape(out: &mut Batch, ox: f64, oy: f64, l: &Lit) {
    let (v, t) = (out.positions.len(), out.normals.len());
    shape(out, 0.0, 0.0, 0.0, 0.0, l.what);
    let (foot, x, y, z) = lit_frame(l);
    let at = pt(foot[0] - ox, foot[2], foot[1] - oy);
    for p in out.positions[v..].iter_mut() {
        *p = at + x * p.x + y * p.y + z * p.z;
    }
    for n in out.normals[t..].iter_mut() {
        *n = x * n.x + y * n.y + z * n.z;
    }
}

// A round bar lying along `turn`, its middle `z` high, from `from` to `to` along it and `r` thick to each side, closed at both ends.
fn bar(out: &mut Batch, x: f64, y: f64, z: f64, turn: f32, from: f64, to: f64, r: f64, col: Color) {
    const SIDES: usize = 8;
    let (ux, uy) = (cos(turn) as f64, sin(turn) as f64);
    let at = |a: f64, k: usize| -> Vec3 {
        let w = (k as f32 + 0.5) / SIDES as f32 * 6.2831853;
        let (side, up) = (cos(w) as f64 * r, sin(w) as f64 * r);
        pt(x + ux * a - uy * side, z + up, y + uy * a + ux * side)
    };
    let mid = |a: f64| pt(x + ux * a, z, y + uy * a);
    let inside = mid((from + to) * 0.5);
    for k in 0..SIDES {
        quad_pts(out, at(from, k), at(to, k), at(to, k + 1), at(from, k + 1), inside, col);
        tri_pts(out, mid(from), at(from, k), at(from, k + 1), inside, col);
        tri_pts(out, mid(to), at(to, k), at(to, k + 1), inside, col);
    }
}

// A round body about the upright through (x, y): its outline as (height over z, radius) from the foot up, one side of it dented at the middle ring
// `dent` (none: outside the outline).
fn turned(out: &mut Batch, x: f64, y: f64, z: f64, turn: f32, outline: &[(f64, f64)], dent: usize, col: Color) {
    const SIDES: usize = 10;
    let at = |i: usize, k: usize| -> Vec3 {
        let w = turn + (k % SIDES) as f32 / SIDES as f32 * 6.2831853;
        let pushed = if i == dent && k % SIDES == 1 { 0.74 } else { 1.0 };
        let r = outline[i].1 * pushed;
        pt(x + cos(w) as f64 * r, z + outline[i].0, y + sin(w) as f64 * r)
    };
    for i in 1..outline.len() {
        let inside = pt(x, z + (outline[i - 1].0 + outline[i].0) * 0.5, y);
        for k in 0..SIDES {
            quad_pts(out, at(i - 1, k), at(i - 1, k + 1), at(i, k + 1), at(i, k), inside, col);
        }
    }
}

// A round ribbed grenade with its lever down one side and the ring of its pin.
fn grenade(out: &mut Batch, x: f64, y: f64, z: f64, turn: f32) {
    let green = Color::rgb(78, 92, 56);
    let groove = Color::rgb(40, 48, 30);
    let steel = Color::rgb(150, 154, 160);
    let brass = Color::rgb(186, 156, 84);
    prism(out, x, y, z, 1.5, 0.5, 8, false, green);
    prism(out, x, y, z + 0.5, 2.3, 1.0, 8, true, green);
    prism(out, x, y, z + 1.5, 2.1, 0.35, 8, false, groove);
    prism(out, x, y, z + 1.85, 2.6, 1.1, 8, true, green);
    prism(out, x, y, z + 2.95, 2.1, 0.35, 8, false, groove);
    prism(out, x, y, z + 3.3, 2.3, 1.0, 8, true, green);
    prism(out, x, y, z + 4.3, 1.4, 0.6, 8, true, green);
    prism(out, x, y, z + 4.9, 0.85, 1.1, 8, true, steel);
    // the lever: over the top and down the side
    slab(out, x, y, z + 5.7, turn, 1.1, 2.2, 1.1, 0.45, steel);
    slab(out, x, y, z + 2.4, turn, 2.65, 0.5, 1.1, 3.5, steel);
    // the ring, standing out from the other side
    for (along, up, len, high) in [(-1.7, 4.9, 1.9, 0.4), (-1.7, 6.5, 1.9, 0.4), (-0.9, 5.2, 0.4, 1.4), (-2.5, 5.2, 0.4, 1.4)] {
        slab(out, x, y, z + up, turn, along, len, 0.4, high, brass);
    }
}

// A length of pipe with a cap on each end, tape round its middle and a fuse out of one end.
fn pipe_bomb(out: &mut Batch, x: f64, y: f64, z: f64, turn: f32) {
    let iron = Color::rgb(108, 112, 118);
    let cap = Color::rgb(66, 68, 72);
    let tape = Color::rgb(174, 62, 44);
    let cord = Color::rgb(206, 190, 150);
    bar(out, x, y, z + 2.1, turn, -4.2, 4.2, 1.55, iron);
    bar(out, x, y, z + 2.1, turn, -5.6, -3.9, 2.1, cap);
    bar(out, x, y, z + 2.1, turn, 3.9, 5.6, 2.1, cap);
    bar(out, x, y, z + 2.1, turn, -1.7, 1.2, 1.82, tape);
    // the fuse: out of the cap and up
    bar(out, x, y, z + 2.2, turn, 5.6, 6.5, 0.28, cord);
    slab(out, x, y, z + 2.0, turn, 6.6, 0.45, 0.45, 1.8, cord);
}

// A packed charge: a brick of it in sand-coloured wrapping, two turns of tape, a small case with its lamp and a wire.
fn charge(out: &mut Batch, x: f64, y: f64, z: f64, turn: f32) {
    let sand = Color::rgb(166, 150, 104);
    let tape = Color::rgb(58, 60, 46);
    let case = Color::rgb(70, 78, 62);
    let wire = Color::rgb(200, 74, 44);
    // (in lengths side by side, the two taped ones a little fatter: a band laid over one long block shows through it in a small picture)
    slab(out, x, y, z, turn, -3.875, 1.25, 6.6, 3.4, sand);
    slab(out, x, y, z, turn, -2.6, 1.3, 7.0, 3.75, tape);
    slab(out, x, y, z, turn, 0.0, 3.9, 6.6, 3.4, sand);
    slab(out, x, y, z, turn, 2.6, 1.3, 7.0, 3.75, tape);
    slab(out, x, y, z, turn, 3.875, 1.25, 6.6, 3.4, sand);
    slab(out, x, y, z + 3.4, turn, 0.2, 3.4, 3.4, 1.2, case);
    slab(out, x, y, z + 3.6, turn, -2.9, 2.8, 0.45, 0.45, wire);
    slab(out, x, y, z + 2.6, turn, -4.55, 0.45, 0.45, 1.45, wire);
    slab(out, x, y, z + 4.6, turn, 0.6, 1.0, 1.0, 0.55, Color::rgb(228, 56, 40));
}

// A red gas bottle, dented, on its foot ring, with the valve on top inside its collar.
fn gas_bottle(out: &mut Batch, x: f64, y: f64, z: f64, turn: f32) {
    let red = Color::rgb(184, 56, 40);
    let dark = Color::rgb(92, 36, 30);
    let steel = Color::rgb(150, 154, 160);
    let brass = Color::rgb(188, 156, 80);
    turned(out, x, y, z, turn, &[(0.0, 4.6), (1.3, 4.6)], 9, dark);
    turned(out, x, y, z, turn, &[(1.0, 4.4), (2.2, 5.3), (6.8, 5.3), (11.0, 5.3), (12.6, 4.5), (13.5, 3.0), (14.0, 1.2)], 2, red);
    // the paler band that says what it is
    turned(out, x, y, z, turn, &[(9.0, 5.36), (10.4, 5.36)], 9, Color::rgb(230, 214, 186));
    // the valve and its wheel
    prism(out, x, y, z + 13.9, 0.95, 1.6, 6, false, brass);
    prism(out, x, y, z + 15.5, 1.8, 0.6, 8, true, steel);
    // the collar: two cheeks and the grip over them
    for side in [-1.0, 1.0] {
        slab(out, x, y, z + 12.8, turn + 1.5708, side * 2.9, 0.7, 3.4, 4.2, red);
        slab(out, x, y, z + 16.4, turn + 1.5708, side * 2.2, 2.1, 3.4, 0.7, red);
    }
}

// The plain arms as one holds them, laid down in the room that their first shapes took (shaped, below): how large, how far along and across, how high
// their middle lies, and whether their upper side points to the other side.
fn laid(id: item::ItemId) -> Option<(f32, f32, f32, f32, bool)> {
    Some(match id {
        item::BAT => (0.99, -8.6, 0.0, 1.25, false),
        item::KNIFE => (1.25, -3.3, 0.0, 0.5, false),
        item::HATCHET => (1.07, -4.8, -0.9, 0.75, false),
        item::PISTOL => (2.0, -2.2, -2.9, 1.2, true),
        item::SHOTGUN => (0.92, -6.4, 0.0, 0.92, false),
        item::SPEAR => (0.9, -7.7, 0.0, 0.6, false),
        _ => return None,
    })
}

// Our own small shapes for a thing on the ground, a little larger than life so that they are seen.
// (olditems.rs has the newer ones, and ages the colours of the others)
pub fn shape(out: &mut Batch, x: f64, y: f64, z: f64, turn: f32, id: item::ItemId) {
    if olditems::draw(out, x, y, z, turn, id) {
        return;
    }
    let first = out.colors.len();
    if let Some((size, along, across, high, flip)) = laid(id) {
        let axis = Vec3::new(cos(turn), 0.0, sin(turn));
        let side = Vec3::new(-sin(turn), 0.0, cos(turn));
        let o = pt(x, z, y) + (axis * along + side * across + Vec3::new(0.0, high, 0.0)) * 0.01;
        crate::survive_held::build_scaled(out, item::def(id).weapon, o, axis, if flip { side } else { side * -1.0 }, size);
    } else {
        let _ = shaped(out, x, y, z, turn, id);
    }
    if oldarms::arm(id) {
        for c in out.colors[first..].iter_mut() {
            *c = oldarms::dulled(*c);
        }
    } else if olditems::ages(id) {
        for c in out.colors[first..].iter_mut() {
            *c = olditems::aged(*c);
        }
    }
}

// The same; false: the thing has no shape of its own and got the grey slab (survivalcheck walks all of them).
pub fn shaped(out: &mut Batch, x: f64, y: f64, z: f64, turn: f32, id: item::ItemId) -> bool {
    // a grey slab with a dark one across: scrap and nails, and what nobody has given a shape
    let grey = |out: &mut Batch| {
        slab(out, x, y, z, turn, 0.0, 9.0, 5.0, 2.0, Color::rgb(120, 126, 134));
        slab(out, x, y, z + 2.0, turn + 0.9, 0.0, 7.0, 3.0, 1.6, Color::rgb(44, 46, 50));
    };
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
    } else if id == item::GRENADE {
        grenade(out, x, y, z, turn);
    } else if id == item::PIPE_BOMB {
        pipe_bomb(out, x, y, z, turn);
    } else if id == item::CHARGE {
        charge(out, x, y, z, turn);
    } else if id == item::GAS_BOTTLE {
        gas_bottle(out, x, y, z, turn);
    } else if id == item::WATER {
        prism(out, x, y, z, 3.0, 9.0, 8, true, Color::rgb(96, 168, 222));
        prism(out, x, y, z + 9.0, 1.4, 2.5, 6, false, Color::rgb(150, 204, 236));
        prism(out, x, y, z + 11.5, 1.7, 1.5, 6, true, pale);
    } else if id == item::EMPTY_BOTTLE {
        // clear, and its cap beside it
        prism(out, x, y, z, 3.0, 9.0, 8, true, Color::rgb(206, 220, 224));
        prism(out, x, y, z + 9.0, 1.4, 2.5, 6, true, Color::rgb(186, 204, 210));
        prism(out, x + 4.6, y, z, 1.7, 1.2, 6, true, Color::rgb(70, 120, 176));
    } else if id == item::CANTEEN || id == item::HALF_CANTEEN || id == item::EMPTY_CANTEEN {
        // a field flask in its cover; how far the blue goes up is how full it is (bands on top of each other: one round the other shows through in the pictures)
        let olive = Color::rgb(92, 102, 62);
        let wet = if id == item::CANTEEN { 6.4 } else if id == item::HALF_CANTEEN { 3.2 } else { 0.0 };
        prism(out, x, y, z, 4.6, 0.8, 10, false, olive);
        if wet > 0.0 {
            prism(out, x, y, z + 0.8, 4.6, wet, 10, false, Color::rgb(96, 168, 222));
        }
        prism(out, x, y, z + 0.8 + wet, 4.6, 7.2 - wet, 10, true, olive);
        prism(out, x, y, z + 8.0, 1.8, 1.8, 8, false, steel);
        prism(out, x, y, z + 9.8, 2.1, 1.6, 8, true, dark);
    } else if id == item::AMMO_9 || id == item::SHELLS || id == item::AMMO_308 || id == item::AMMO_762 || id == item::AMMO_556 || id == item::AMMO_44 {
        let box_col = if id == item::SHELLS { Color::rgb(176, 48, 40) } else if id == item::AMMO_308 { Color::rgb(70, 92, 60) } else if id == item::AMMO_762 { Color::rgb(150, 82, 44) } else if id == item::AMMO_556 { Color::rgb(64, 84, 112) } else if id == item::AMMO_44 { Color::rgb(222, 214, 190) } else { Color::rgb(196, 160, 64) };
        slab(out, x, y, z, turn, 0.0, 10.0, 7.0, 5.0, box_col);
        slab(out, x, y, z + 5.0, turn, 0.0, 10.0, 2.5, 0.6, dark);
    } else if id == item::BAT {
        slab(out, x, y, z, turn, -13.0, 2.0, 3.4, 3.4, dark);
        slab(out, x, y, z, turn, -6.0, 12.0, 2.2, 2.2, wood);
        slab(out, x, y, z, turn, 8.0, 16.0, 4.0, 4.0, Color::rgb(188, 140, 84));
    } else if id == item::NAIL_BAT {
        slab(out, x, y, z, turn, -13.0, 2.0, 3.4, 3.4, dark);
        slab(out, x, y, z, turn, -6.0, 12.0, 2.4, 2.4, Color::rgb(96, 100, 106));
        slab(out, x, y, z, turn, 8.0, 16.0, 4.0, 4.0, Color::rgb(188, 140, 84));
        slab(out, x, y, z + 1.2, turn, 10.0, 1.4, 9.5, 1.2, steel);
        slab(out, x, y, z + 2.6, turn + 0.35, 13.0, 1.4, 9.5, 1.2, steel);
    } else if id == item::SPEAR {
        slab(out, x, y, z, turn, 0.0, 30.0, 2.0, 2.0, wood);
        slab(out, x, y, z + 0.2, turn, 11.0, 4.0, 2.8, 2.6, Color::rgb(176, 148, 102));
        slab(out, x, y, z + 0.3, turn, 17.5, 7.0, 2.8, 1.1, pale);
    } else if id == item::JAM_BREAD || id == item::CHEESE_BREAD {
        let top = if id == item::JAM_BREAD { Color::rgb(176, 46, 56) } else { Color::rgb(228, 194, 72) };
        slab(out, x, y, z, turn, 0.0, 10.0, 7.0, 2.4, Color::rgb(172, 124, 72));
        slab(out, x, y, z + 2.4, turn, 0.0, 8.6, 5.8, 0.8, top);
    } else if id == item::RAW_MEAT {
        slab(out, x, y, z, turn, 0.0, 10.0, 6.8, 2.6, Color::rgb(166, 52, 48));
        slab(out, x, y, z + 0.4, turn, 0.0, 10.8, 7.4, 0.9, Color::rgb(218, 200, 186));
        slab(out, x, y, z + 0.6, turn, 4.6, 2.8, 2.6, 1.4, Color::rgb(226, 220, 204));
    } else if id == item::COOKED_MEAT {
        slab(out, x, y, z, turn, 0.0, 10.0, 6.8, 2.6, Color::rgb(112, 62, 34));
        slab(out, x, y, z + 2.4, turn, -2.0, 1.4, 6.0, 0.5, Color::rgb(46, 30, 22));
        slab(out, x, y, z + 2.4, turn, 1.6, 1.4, 6.0, 0.5, Color::rgb(46, 30, 22));
        slab(out, x, y, z + 0.6, turn, 4.6, 2.8, 2.4, 1.3, Color::rgb(218, 206, 184));
    } else if id == item::PELT {
        slab(out, x, y, z, turn, 0.0, 12.0, 8.8, 2.0, Color::rgb(122, 92, 66));
        slab(out, x, y, z + 1.8, turn, 0.0, 10.8, 7.6, 1.4, Color::rgb(164, 138, 110));
        slab(out, x, y, z + 0.8, turn, 0.0, 1.6, 9.2, 2.8, Color::rgb(176, 152, 108));
    } else if id == item::PISTOL {
        slab(out, x, y, z, turn, 1.0, 13.0, 3.2, 2.6, dark);
        slab(out, x - (sin(turn) as f64) * -3.6, y + (cos(turn) as f64) * -3.6, z, turn, -3.5, 4.0, 6.0, 2.4, Color::rgb(70, 56, 46));
    } else if id == item::SMG || survival::weapon::classic(item::def(id).weapon) || id == item::AK || id == item::CARBINE || id == item::SAWN_OFF || id == item::MACHETE || id == item::CROWBAR {
        // lying on its side
        let axis = Vec3::new(cos(turn), 0.0, sin(turn));
        let up = Vec3::new(sin(turn), 0.0, -cos(turn));
        crate::survive_held::build_weapon(out, item::def(id).weapon, pt(x, z + 1.0, y) - axis * 0.08, axis, up);
    } else if id == item::REVOLVER {
        let axis = Vec3::new(cos(turn), 0.0, sin(turn));
        let up = Vec3::new(sin(turn), 0.0, -cos(turn));
        crate::survive_held::build_scaled(out, item::def(id).weapon, pt(x, z + 1.4, y) - axis * 0.04, axis, up, 1.35);
    } else if id == item::CROSSBOW || id == item::FIRE_AXE || id == item::SLEDGE {
        // flat: a crossbow on its stock, and a head with a side to the floor
        let axis = Vec3::new(cos(turn), 0.0, sin(turn));
        let high = if id == item::CROSSBOW { 2.4 } else if id == item::SLEDGE { 1.8 } else { 0.9 };
        crate::survive_held::build_weapon(out, item::def(id).weapon, pt(x, z + high, y) - axis * 0.06, axis, Vec3::new(0.0, 1.0, 0.0));
    } else if id == item::BOLTS {
        for k in 0..3 {
            let t = turn + 0.07 * ((k as f32) - 1.0);
            let at = (k as f64 - 1.0) * 1.6;
            let (bx, by) = (x - (sin(turn) as f64) * at, y + (cos(turn) as f64) * at);
            slab(out, bx, by, z, t, 0.0, 11.0, 0.6, 0.6, Color::rgb(186, 142, 92));
            slab(out, bx, by, z, t, 6.0, 1.6, 1.0, 0.8, steel);
            slab(out, bx, by, z, t, -4.6, 2.6, 1.5, 0.9, Color::rgb(190, 40, 34));
        }
    } else if id == item::SUPPRESSOR {
        slab(out, x, y, z, turn, 0.0, 9.0, 2.6, 2.6, dark);
        slab(out, x, y, z + 0.3, turn, 5.0, 1.4, 1.8, 2.0, steel);
    } else if id == item::MUFFLER {
        slab(out, x, y, z, turn, 0.0, 8.0, 3.0, 3.0, steel);
        slab(out, x, y, z, turn, -2.2, 1.6, 3.4, 3.4, wood);
        slab(out, x, y, z, turn, 2.2, 1.6, 3.4, 3.4, wood);
    } else if id == item::RED_DOT {
        slab(out, x, y, z, turn, 0.0, 5.0, 3.0, 1.2, dark);
        slab(out, x, y, z + 1.2, turn, 0.6, 2.6, 3.0, 2.6, dark);
        slab(out, x, y, z + 1.9, turn, 2.0, 0.3, 2.0, 1.4, Color::rgb(220, 50, 40));
    } else if id == item::SCOPE {
        slab(out, x, y, z + 0.6, turn, 0.0, 10.0, 1.8, 1.8, dark);
        slab(out, x, y, z, turn, 5.6, 2.6, 2.8, 3.0, dark);
        slab(out, x, y, z + 0.2, turn, -5.6, 2.4, 2.4, 2.6, dark);
        slab(out, x, y, z + 2.4, turn, 0.0, 1.4, 1.4, 1.0, steel);
    } else if id == item::FOREGRIP {
        slab(out, x, y, z, turn, 0.0, 6.0, 2.0, 1.4, steel);
        slab(out, x, y, z, turn + 1.3, 3.0, 6.0, 2.2, 1.8, dark);
    } else if id == item::BIPOD {
        slab(out, x, y, z, turn + 0.3, 4.0, 9.0, 0.9, 0.9, steel);
        slab(out, x, y, z, turn - 0.3, 4.0, 9.0, 0.9, 0.9, steel);
        slab(out, x, y, z, turn, -0.8, 2.6, 3.0, 2.0, dark);
    } else if id == item::BIG_MAGAZINE {
        slab(out, x, y, z, turn, -2.6, 5.0, 3.4, 1.6, dark);
        slab(out, x, y, z, turn + 0.25, 1.6, 5.0, 3.4, 1.6, dark);
        slab(out, x, y, z + 0.4, turn + 0.25, 4.4, 0.8, 2.6, 0.8, Color::rgb(196, 160, 64));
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
    } else if id == item::HELMET {
        prism(out, x, y, z, 5.8, 3.0, 8, true, Color::rgb(86, 92, 74));
        prism(out, x, y, z + 3.0, 4.2, 2.2, 8, true, Color::rgb(86, 92, 74));
    } else if id == item::BANDANA {
        slab(out, x, y, z, turn, 0.0, 9.0, 6.0, 1.2, Color::rgb(126, 64, 52));
    } else if id == item::SUNGLASSES {
        slab(out, x, y, z, turn, 0.0, 3.0, 7.0, 1.6, dark);
    } else if id == item::JACKET || id == item::HOODIE || id == item::VEST || id == item::CARGO_PANTS || id == item::TEE || id == item::JEANS {
        let col = if id == item::JACKET { Color::rgb(38, 128, 112) } else if id == item::HOODIE { Color::rgb(156, 72, 48) } else if id == item::VEST { Color::rgb(82, 98, 62) } else if id == item::TEE { Color::rgb(198, 194, 182) } else if id == item::JEANS { Color::rgb(62, 86, 122) } else { Color::rgb(82, 90, 62) };
        slab(out, x, y, z, turn, 0.0, 14.0, 11.0, 2.2, col);
        slab(out, x, y, z + 2.2, turn + 0.2, 0.5, 10.0, 8.0, 1.8, col);
    } else if id == item::NAILS || id == item::SCRAP {
        grey(out);
    } else {
        grey(out);
        return false;
    }
    true
}

// What a client and the server have to have alike beside the world itself, as a sum: what is rolled in every kind of room, what every item is to an
// inventory (gamerules' tables), and what the seeds of a few houses lay out in the open ones round the chunk (cx, cy).
pub fn rules(world: &World, cx: i32, cy: i32) -> u32 {
    let mut sum = 0u32;
    let mut out: Vec<Rolled> = Vec::new();
    let every: Vec<u8> = (0..32u8).collect();
    for kind in 0..128u8 {
        for seed in 0..24u32 {
            roll_with(mix(seed, 0x101), kind, &every, true, &mut out);
            for q in out.iter() {
                sum = mix(sum, ((q.stack.item as u32) << 24) | ((q.stack.count as u32) << 8) | (q.at as u32 & 255));
            }
        }
    }
    for id in 0..item::COUNT {
        let d = item::def(id as u8);
        let ((wide, high), (across, down)) = (bag::shape(id as u8, false), bag::grid(id as u8));
        sum = mix(sum, ((d.stack as u32) << 16) | d.pickup as u32);
        sum = mix(sum, ((wide as u32) << 24) | ((high as u32) << 16) | ((across as u32) << 8) | down as u32);
        sum = mix(sum, bag::slot(id as u8) as u32);
    }
    let (_, bounds) = item_meshes();
    let mut things: Vec<Thing> = Vec::new();
    for q in 0..9 {
        let slot = match world.get(cx + q % 3 - 1, cy + q / 3 - 1) {
            Some(i) => i,
            None => continue,
        };
        for h in world.slots[slot].open.iter() {
            let plan = match housewalk::find_plan(&world.plans, &h.spec) {
                Some(p) if world.plans[p].ready() => &world.plans[p],
                _ => continue,
            };
            for seed in 1..4u32 {
                lay_house_with(seed, h, &plan.plan, &plan.pieces, &bounds, true, &mut things);
                for t in things.iter() {
                    sum = mix(mix(mix(sum, t.id as u32), (t.id >> 32) as u32), ((t.stack.item as u32) << 24) | ((t.stack.count as u32) << 8) | t.inside as u32);
                }
            }
        }
    }
    sum
}

// The meshes of all items at the origin, along x, and what each takes up. (That of its first shape, whatever it looks like now: where things lie
// goes by it, for the client and the server alike.)
pub fn item_meshes() -> (Vec<Batch>, Vec<Bounds>) {
    let mut meshes: Vec<Batch> = Vec::new();
    let mut bounds: Vec<Bounds> = Vec::new();
    let unit = pt(1.0, 0.0, 0.0).x as f64;
    for id in 0..item::COUNT {
        let mut b = Batch::new();
        let _ = shaped(&mut b, 0.0, 0.0, 0.0, 0.0, id as u8);
        let mut q = Bounds { x0: 1.0e9, x1: -1.0e9, y0: 1.0e9, y1: -1.0e9, z0: 1.0e9, z1: -1.0e9 };
        for v in b.positions.iter() {
            let (x, y, z) = (v.x as f64 / unit, v.z as f64 / unit, v.y as f64 / unit);
            q = Bounds { x0: q.x0.min(x), x1: q.x1.max(x), y0: q.y0.min(y), y1: q.y1.max(y), z0: q.z0.min(z), z1: q.z1.max(z) };
        }
        let mut seen = Batch::new();
        shape(&mut seen, 0.0, 0.0, 0.0, 0.0, id as u8);
        meshes.push(seen);
        bounds.push(q);
    }
    (meshes, bounds)
}

// Where the things of one open house lie: what its rooms and the pieces a file placed hold, each on its place.
pub fn lay_house(house: u32, h: &HouseWalk, plan: &HousePlan, pieces: &Vec<Piece>, bounds: &Vec<Bounds>, out: &mut Vec<Thing>) {
    lay_house_by(house, h, plan, pieces, bounds, Table::Plain, 0.0, out);
}

// `arms`: the newer weapons too. A shared world always has them.
pub fn lay_house_with(house: u32, h: &HouseWalk, plan: &HousePlan, pieces: &Vec<Piece>, bounds: &Vec<Bounds>, arms: bool, out: &mut Vec<Thing>) {
    lay_house_by(house, h, plan, pieces, bounds, if arms { Table::Arms } else { Table::Plain }, 0.0, out);
}

// The table of a round for this house.
pub fn round_table(house: u32, plan: &HousePlan) -> Table {
    Table::Round { sure: mix(house, 1300) as usize % plan.floors.first().map_or(1, |f| f.rooms.len().max(1)) }
}

// `much`: how much of what goes up lies there (Mode::explosives; none in a shared world, whose server knows nothing of it).
pub fn lay_house_by(house: u32, h: &HouseWalk, plan: &HousePlan, pieces: &Vec<Piece>, bounds: &Vec<Bounds>, table: Table, much: f64, out: &mut Vec<Thing>) {
    out.clear();
    let s = &h.spec;
    let built = crate::civicrooms::in_the_way(s);
    let home = Home { plan: plan, w: s.w, d: s.d, planned: worldgen::civic::homes(s.civic), pieces: pieces, built: &built };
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
            things_in_with(s.civic, house, pieces, floor, room, plan.floors[floor].rooms[room].kind, table, &mut rolled);
            // (what goes up comes after all of that; a flat that has been cleared out has none)
            if much > 0.0 && !(crate::flats::is(s.civic) && crate::flats::cleared(house, floor, room)) {
                let round = match table {
                    Table::Round { .. } => true,
                    _ => false,
                };
                explosives_in(house, pieces, floor, room, plan.floors[floor].rooms[room].kind, round, crate::civicrooms::arms_room(s, floor, room), much, &mut rolled);
            }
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
                    // (a gas bottle stands on the floor, or is not there)
                    if rolled[i].stack.item == item::GAS_BOTTLE && l.piece != NO_PIECE {
                        continue;
                    }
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

impl Survival {
    // The dead that can be searched: the zombies lying about, what a check has put into loot.bodies, and the dead NPCs.
    pub(crate) fn fill_bodies(&mut self) {
        self.loot.bodies_scratch.clear();
        for i in 0..self.loot.bodies.len() {
            self.loot.bodies_scratch.push(self.loot.bodies[i]);
        }
        self.foes.bodies(&mut self.loot.lying_scratch);
        for i in 0..self.loot.lying_scratch.len() {
            let b = self.loot.lying_scratch[i];
            self.loot.bodies_scratch.push(BodyRef { id: b.id, kind: b.kind, x: b.x, y: b.y, z: b.z });
        }
        if self.npcs.on {
            for n in self.npcs.list.iter() {
                // (0 is the place of the one that takes its step just now)
                if n.dead && n.id != 0 {
                    let p = n.place();
                    self.loot.bodies_scratch.push(BodyRef { id: NPC_BODY | n.id, kind: 0, x: p[0], y: p[1], z: p[2] });
                }
            }
        }
    }

    // Body `k` of the last fill_bodies.
    pub(crate) fn body_at(&self, k: usize) -> Option<BodyRef> {
        self.loot.bodies_scratch.get(k).copied()
    }

    // ---- bodies and who is not the player (survive_npcday.rs)

    // Is the player searching this one, or looking into it?
    pub(crate) fn body_in_hand(&self, id: u32) -> bool {
        self.loot.source.map_or(false, |t| t.key.what == ON_BODY && t.key.n == id as u64)
    }

    // What is on a body now: what is left of a searched one, else what a search would find.
    pub fn body_holds(&self, id: u32, kind: FoeKind) -> Vec<Stack> {
        let key = Key { what: ON_BODY, hx: 0, hy: 0, n: id as u64 };
        if let Some(i) = self.loot.stored_at(key) {
            return self.loot.stored[i].items.clone();
        }
        self.roll_source(&Target { key: key, thing: kind, index: 0, x: 0.0, y: 0.0, z: 0.0, rx: 0.0, ry: 0.0 })
    }

    // An NPC has taken from a body, and this stays on it. One the player has not searched is still to be searched.
    pub(crate) fn body_keeps(&mut self, id: u32, items: Vec<Stack>) {
        let key = Key { what: ON_BODY, hx: 0, hy: 0, n: id as u64 };
        if let Some(i) = self.loot.stored_at(key) {
            self.loot.stored[i].items = items;
            return;
        }
        if id & NPC_BODY != 0 {
            if let Some(i) = self.npcs.at(id & !NPC_BODY) {
                if self.npcs.list[i].dead {
                    self.npcs.list[i].day.left = items;
                    return;
                }
            }
        }
        match self.loot.rummaged.iter().position(|s| s.key == key) {
            Some(i) => self.loot.rummaged[i].items = items,
            None => self.loot.rummaged.push(Stored { key: key, items: items }),
        }
    }

    // What NPCs have to do with what is on an unsearched body: a dead one's own things, or what was left of a zombie's.
    fn npc_body(&self, key: Key) -> Option<Vec<Stack>> {
        let id = key.n as u32;
        if id & NPC_BODY != 0 {
            // (one that has lain its time out has nothing: it is no zombie to draw things for)
            return Some(match self.npcs.at(id & !NPC_BODY) {
                Some(i) if self.npcs.list[i].dead => self.npcs.list[i].day.left.clone(),
                _ => Vec::new(),
            });
        }
        self.loot.rummaged.iter().find(|s| s.key == key).map(|s| s.items.clone())
    }

    // The loot seed of a house: the world's and the lot's.
    pub fn house_loot_seed(&self, world: &World, spec: &HouseSpec) -> u32 {
        house_seed(self.seed, world, spec)
    }

    // Food, water and a bat a few steps ahead, once in a life; a bandage and a fire bottle too where the mode has mercy.
    fn start_things(&mut self, world: &World) {
        let mut rng = Rng::new(mix(self.seed, 0x57a27));
        // the bat nearest: somebody is on the way (survive_director.rs, opening)
        let what = [item::BAT, item::WATER, item::random_food(false, rng.next_f32() as f64), item::BANDAGE, item::FIRE_BOTTLE];
        let count = if self.mode.mercy { what.len() } else { 3 };
        for i in 0..count {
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
            let _ = self.loot.lay(x, y, z, Stack { item: what[i], count: item::def(what[i]).pickup }, Vec::new());
        }
    }

    // The things and fronts of the houses round the player, every step: a hollow cupboard shows its fronts from a car or the air too.
    pub fn loot_keep(&mut self, world: &World, dt: f64) {
        self.loot.shelves.arms = self.arms;
        self.loot.shelves.round = self.mode.round;
        self.loot.shelves.explosives = self.mode.explosives;
        self.loot.shelves.keep(world, self.player.x, self.player.y);
        self.loot.shelves.swing(world, dt);
    }

    // The pieces of the house at `spec` that open, as they stand.
    pub fn openings_in(&self, spec: &HouseSpec) -> Option<&Vec<Opening>> {
        let (hx, hy) = house_key(spec);
        self.loot.shelves.houses.iter().find(|h| h.hx == hx && h.hy == hy).map(|h| &h.openings)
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
        self.loot.shelves.houses.iter().find(|h| h.hx == hx && h.hy == hy).map(|h| &h.things)
    }

    // The thing or body E would act on, and its score.
    fn find_target(&mut self, world: &World, aim: &Aim) -> (Option<Target>, f64) {
        let who = self.seeker(None);
        self.loot.things_scratch.clear();
        for i in 0..self.loot.ground.len() {
            let g = &self.loot.ground[i];
            if (g.x - who.x).abs() > loot::GROUND_REACH || (g.y - who.y).abs() > loot::GROUND_REACH {
                continue;
            }
            let key = Key { what: ON_GROUND, hx: 0, hy: 0, n: i as u64 };
            self.loot.things_scratch.push((Target { key: key, thing: g.stack.item, index: i, x: g.x, y: g.y, z: g.z, rx: g.x, ry: g.y }, 6.0));
        }
        self.loot.shelves.near_things(&who, &mut self.loot.things_scratch);
        for c in [self.drops.lying, self.drops.answer].into_iter().flatten() {
            let key = Key { what: IN_CRATE, hx: 0, hy: 0, n: c.n as u64 };
            if c.high <= 0.0 && !self.emptied(key) {
                self.loot.things_scratch.push((Target { key: key, thing: 0, index: 0, x: c.x, y: c.y, z: c.z, rx: c.x, ry: c.y }, 26.0));
            }
        }
        self.fill_bodies();
        self.loot.dead_scratch.clear();
        for i in 0..self.loot.bodies_scratch.len() {
            let b = self.loot.bodies_scratch[i];
            let key = Key { what: ON_BODY, hx: 0, hy: 0, n: b.id as u64 };
            if self.loot.stored_at(key).map_or(true, |idx| !self.loot.stored[idx].items.is_empty()) {
                self.loot.dead_scratch.push(Target { key: key, thing: b.kind, index: 0, x: b.x, y: b.y, z: b.z, rx: b.x, ry: b.y });
            }
        }
        self.loot.shelves.find_target(world, &who, aim, &self.loot.things_scratch, &self.loot.dead_scratch, &mut self.scratch)
    }

    // Has supply crate `n` been opened?
    pub fn crate_searched(&self, n: u32) -> bool {
        self.loot.stored_at(Key { what: IN_CRATE, hx: 0, hy: 0, n: n as u64 }).is_some()
    }

    // For the check of what lies in the supply crate `n`.
    #[doc(hidden)]
    pub fn crate_probe(&self, n: u32) -> Vec<Stack> {
        self.roll_source(&Target { key: Key { what: IN_CRATE, hx: 0, hy: 0, n: n as u64 }, thing: 0, index: 0, x: 0.0, y: 0.0, z: 0.0, rx: 0.0, ry: 0.0 })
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
        if self.npcs.on && t.key.what == ON_BODY {
            if let Some(items) = self.npc_body(t.key) {
                return items;
            }
        }
        // (in a shared world none of what goes up is ever rolled)
        let much = if self.loot.shelves.shared { 0.0 } else { self.mode.explosives };
        if t.key.what == IN_CRATE {
            loot::crate_contents(n, &mut out);
            // every other crate has two grenades besides (the one that answers the tower is three crates)
            let (first, many) = if n >= loot::BIG_CRATE { (n - loot::BIG_CRATE, 3) } else { (n, 1) };
            for k in 0..many {
                if ((mix(mix(self.seed, 0xc4a7), first + k) % 2000) as f64) < 1000.0 * much {
                    loot::put_in(&mut out, Stack { item: item::GRENADE, count: 1 });
                    loot::put_in(&mut out, Stack { item: item::GRENADE, count: 1 });
                }
            }
            return out;
        }
        loot::body_contents(mix(mix(self.seed, 0xb0d7), n), t.thing, self.arms || self.loot.shelves.shared, &mut out);
        // (the newer rounds do not count here: what would have been in the pocket without them still is)
        if !out.iter().any(|st| st.item != item::DIRTY_CLOTHES && st.item != item::AMMO_556 && st.item != item::AMMO_762) {
            if let Some(id) = loot::in_pocket(mix(mix(self.seed, 0x90c7), n) % 100) {
                loot::put_in(&mut out, Stack { item: id, count: item::def(id).pickup });
            }
        }
        if self.mode.round {
            // (nobody eats in a round: who had nothing else has a bandage)
            let had = out.len();
            out.retain(|st| item::def(st.item).food == 0.0 && item::def(st.item).water == 0.0);
            if out.is_empty() && had > 0 {
                loot::put_in(&mut out, Stack { item: item::BANDAGE, count: 1 });
            }
        }
        // one dead soldier in eight has a grenade (by dice of its own)
        if t.thing == foe::SOLDIER && ((mix(mix(self.seed, 0x64e7), n) % 8000) as f64) < 1000.0 * much {
            loot::put_in(&mut out, Stack { item: item::GRENADE, count: 1 });
        }
        // What it is seen to wear. A pack that the rows give is the one on its back, and none where there is none. The pack comes last: who takes
        // all takes that first, and has its room for the rest.
        let packed = out.iter().position(|st| bag::slot(st.item) == bag::BACK).map(|i| out.remove(i));
        let mut on: Vec<(u8, item::ItemId)> = Vec::new();
        gear_of(n, t.thing, &mut on);
        on.reverse();
        for of_pack in [false, true] {
            for g in on.iter().filter(|g| (g.0 == people::LOOK_PACK) == of_pack) {
                out.push(if of_pack { packed.unwrap_or(Stack { item: g.1, count: 1 }) } else { Stack { item: g.1, count: 1 } });
            }
        }
        out
    }

    // What has been taken off a zombie's body of what it wore (people::LOOK_*), by the player or by somebody else: it is not drawn there any more.
    pub(crate) fn body_lacks(&self, id: u32, kind: FoeKind) -> u8 {
        let key = Key { what: ON_BODY, hx: 0, hy: 0, n: id as u64 };
        let left = match self.loot.stored_at(key) {
            Some(i) => &self.loot.stored[i].items,
            None => match self.loot.rummaged.iter().find(|s| s.key == key) {
                Some(s) => &s.items,
                None => return 0, // nobody has been at it
            },
        };
        let mut on: Vec<(u8, item::ItemId)> = Vec::new();
        gear_of(id, kind, &mut on);
        let mut lacks = 0;
        for (bit, what) in on {
            if !left.iter().any(|s| bag::slot(s.item) == bag::slot(what) && (bit == people::LOOK_PACK || s.item == what)) {
                lacks |= bit;
            }
        }
        lacks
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
            let quiet = if self.sneaking || self.player.lying { loot::SNEAK_NOISE } else { 1.0 };
            let z = self.player.z;
            self.foes.noise(px, py, z, loot::NOISE_RADIUS * quiet);
        }
        if done < need - 1.0e-9 {
            self.loot.search = Some(Search { done: done, need: need });
            return;
        }
        self.loot.search = None;
        // (an NPC may have been at the body meanwhile; and a dead NPC's gun has its rounds beside it, not in it)
        let mut fresh = true;
        if self.npcs.on && t.key.what == ON_BODY {
            self.loot.pending = self.roll_source(&t);
            fresh = t.key.n as u32 & NPC_BODY == 0;
        }
        let mut items: Vec<Stack> = Vec::new();
        for i in 0..self.loot.pending.len() {
            items.push(self.loot.pending[i]);
            if fresh {
                self.not_empty(self.loot.pending[i].item);
            }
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
            self.take_ground(t.index);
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
        let need = if t.key.what == IN_CRATE { loot::CRATE_SECONDS } else { loot::BODY_SECONDS } * if self.sneaking || self.player.lying { loot::SNEAK_TIME } else { 1.0 };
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
        self.seeker(None).facing(dx, dy, l)
    }

    // Who looks for something to do: the player, as it stands. `struck`: the door that was struck just now.
    pub fn seeker(&self, struck: Option<(f64, f64, f64)>) -> Seeker {
        Seeker { x: self.player.x, y: self.player.y, z: self.player.z, gaze: self.gaze, yaw: self.player.yaw, struck: struck }
    }

    // E on a piece that opens. Opening it makes one noise; shutting it none.
    fn work_front(&mut self, t: Target) {
        let at = (t.key.hx, t.key.hy, t.key.n as u32);
        let open = self.loot.shelves.turn(at.0, at.1, at.2);
        if open {
            let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
            let quiet = if self.sneaking || self.player.lying { loot::SNEAK_NOISE } else { 1.0 };
            self.foes.noise(px, py, pz, loot::NOISE_RADIUS * quiet);
        }
        self.event(EventKind::Opened, t.x, t.y, t.z, if open { 1.0 } else { 0.0 });
    }

    // Thing `i` of the ground into one's things: a garment with all that is in it (onto the body where its place is free), anything else as
    // much as goes.
    pub(crate) fn take_ground(&mut self, i: usize) {
        let g = &self.loot.ground[i];
        let (x, y, z) = (g.x, g.y, g.z);
        let (what, count) = (g.stack.item, g.stack.count);
        let before = self.bag.hand().map(|e| e.item);
        let (got, gone) = if bag::is_clothing(what) {
            let mut parted: Vec<Entry> = Vec::new();
            parted.push(bag::loose(what, count));
            for k in 0..g.cargo.len() {
                parted.push(g.cargo[k]);
            }
            if self.take_garment(&parted) {
                (count, true)
            } else {
                (0, false)
            }
        } else {
            let got = self.bag.add(what, count);
            (got, got == count)
        };
        if got == 0 {
            self.event(EventKind::NoRoom, x, y, z, what as f64);
            return;
        }
        self.event(EventKind::PickedUp, x, y, z, what as f64);
        if gone {
            let _ = self.loot.ground.remove(i);
        } else {
            self.loot.ground[i].stack.count -= got;
        }
        if self.bag.hand().map(|e| e.item) != before {
            self.hand_from = None;
        }
    }

    // What lay on or in piece `n` of the house at `spec`, and on what stands on it, falls to the floor (at height `floor`) where the piece
    // was: it is broken.
    pub fn spill(&mut self, spec: &HouseSpec, pieces: &Vec<Piece>, n: usize, floor: f64) {
        let (hx, hy) = house_key(spec);
        let mut keys: Vec<u32> = Vec::new();
        keys.push(piece_key(n, &pieces[n]));
        for k in 0..pieces.len() {
            if pieces[k].state != REMOVED && stands_on(&pieces[k], &pieces[n]) {
                keys.push(piece_key(k, &pieces[k]));
            }
        }
        for t in self.loot.shelves.things_on(hx, hy, &keys) {
            self.loot.shelves.took(hx, hy, t.id, t.stack.count);
            let _ = self.loot.lay(t.x, t.y, floor, t.stack, Vec::new());
        }
    }

    // One thing of a house into the bag (as much as goes).
    pub(crate) fn take_thing(&mut self, hx: i64, hy: i64, id: u64) {
        let t = match self.loot.shelves.thing(hx, hy, id) {
            Some(t) => t,
            None => return,
        };
        let got = self.take_in(t.stack);
        if got == 0 {
            self.event(EventKind::NoRoom, t.x, t.y, t.z, t.stack.item as f64);
            return;
        }
        self.not_empty(t.stack.item);
        if let Some((x, y)) = self.loot.shelves.took(hx, hy, id, got) {
            self.event(EventKind::PickedUp, x, y, t.z, t.stack.item as f64);
        }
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
        } else if let Some(k) = self.crate_open() {
            // a crate shuts when it is out of reach, and the bag with it (E opened both); E takes what there is room for, or shuts an
            // empty one
            let g = &self.camp.stores[k].g;
            let (id, far, empty) = (g.id, !self.crate_near(g), g.cargo.len() == 0);
            let struck = self.events.iter().any(|e| e.kind == EventKind::Hurt && (e.x != self.player.x || e.y != self.player.y));
            if far || struck || s.keys.attack || (s.keys.interact && empty) {
                self.bag_open = false;
            } else if s.keys.interact {
                self.take_all_lying(id);
            }
        } else if self.loot.search.is_some() {
            self.search_step(s);
        } else if !self.bag_open && self.signal.at_switch {
            // the radio tower's switch, looked at, goes before all else
            if s.keys.interact && !self.loot.closed {
                self.throw_switch();
            }
        } else if !self.bag_open {
            let (target, score) = self.find_target(world, &s.aim);
            self.loot.target = target;
            self.camp.aside = target.is_some() && score < 0.0;
            // a door that is nearer than that, or not much farther: bodies lie in doorways, and the door is what matters then (what one
            // looks straight at goes before any door)
            let score = if score < 0.0 { score } else { score + DOOR_FIRST };
            self.door = self.find_door(world, score);
            if s.keys.interact && !self.loot.closed {
                let boards = self.fort.first; // (what is looked at goes before a door beside it)
                if self.raise_early() && self.raise_use(world) {
                    // (a plan or a door of one's own house, looked at)
                } else if let Some(u) = self.door.filter(|_u| !boards) {
                    self.use_door(world, u);
                    self.door = self.find_door(world, score);
                } else if self.craft.target.is_some() || self.craft.target_prop.is_some() {
                    if !self.craft_use_world() {
                        if let Some(t) = self.loot.target {
                            self.use_target(t);
                            self.loot.target = if self.loot.search.is_none() && self.loot.container.is_none() { self.find_target(world, &s.aim).0 } else { None };
                        }
                    }
                } else if self.fort_use(world) {
                    // (that was for a plan on a window or a hole)
                } else if self.raise_use(world) {
                    // (and that for one of a house of one's own, or its door)
                } else if let Some(t) = self.loot.target {
                    self.use_target(t);
                    self.loot.target = if self.loot.search.is_none() && self.loot.container.is_none() { self.find_target(world, &s.aim).0 } else { None };
                } else if let Some(cid) = self.carcass_target {
                    self.dress_start(cid);
                } else if !self.raise_lacks() {
                    self.fort_undo();
                }
            }
        }
        self.loot.closed = false;
        self.look_within(world);
    }

    // What E would do here, in words; None if nothing.
    pub fn use_prompt(&self) -> Option<String> {
        // (one who sits on a bicycle that stands may use things too)
        if self.dead || !(self.player.on_foot || self.ride.map_or(false, |r| r.speed < crate::bikes::REST)) {
            return None;
        }
        if let Some(c) = &self.loot.container {
            return Some(if c.items.is_empty() { "Close".to_string() } else { "Take all".to_string() });
        }
        if let Some(k) = self.crate_open() {
            return Some(if self.camp.stores[k].g.cargo.len() == 0 { "Close".to_string() } else { "Take all".to_string() });
        }
        if self.bag_open || self.loot.search.is_some() {
            return None;
        }
        if self.signal.at_switch {
            if !self.mode.beacon {
                return Some("The switch is dead".to_string());
            }
            return Some(if self.signal.full() { "Switch the tower back to its hum" } else { "Switch the tower to full power" }.to_string());
        }
        if let Some(words) = self.raise_prompt(true).filter(|_w| self.raise_early()) {
            return Some(words);
        }
        if let Some(u) = self.door.as_ref().filter(|_u| !self.fort.first) {
            if let Some(words) = self.fort_door_prompt() {
                return Some(words);
            }
            if u.hatch {
                return Some(if u.occupied { "The trap door is in use" } else if u.open { "Close trap door" } else { "Open trap door" }.to_string());
            }
            return Some(if u.occupied { "Doorway blocked".to_string() } else if u.open { "Close door".to_string() } else if u.barred { "Take the bars off".to_string() } else { "Open door".to_string() });
        }
        if let Some(cp) = self.craft_prompt() {
            return Some(cp);
        }
        if let Some(words) = self.fort_prompt(true).or_else(|| self.raise_prompt(true)) {
            return Some(words);
        }
        let t = match self.loot.target {
            Some(t) => t,
            None => {
                if let Some(cid) = self.carcass_target {
                    if let Some(a) = self.wildlife.animals.iter().find(|a| a.id == cid && !a.alive() && !a.dressed) {
                        return Some(format!("Hold E: dress the {}{}", survival::fauna::def(a.kind).name, if self.has_blade() { " (blade)" } else { "" }));
                    }
                }
                return self.raise_prompt(false).or_else(|| self.fort_prompt(false));
            }
        };
        let mut words = String::new();
        if let Some(w) = self.loot.shelves.words(&t) {
            words = w;
        } else {
            words.push_str(if self.loot.stored_at(t.key).is_some() { "Open " } else { "Search " });
            words.push_str(source_name(t.key.what));
        }
        Some(words)
    }

    // How far the search, dressing, or cooking under way is, 0 to 1.
    pub fn search_progress(&self) -> Option<f64> {
        if !self.player.on_foot {
            return None;
        }
        if let Some((_, done, need)) = self.dress {
            return Some((done / need).min(1.0));
        }
        if let Some(p) = self.craft_cook_progress() {
            return Some(p);
        }
        match &self.loot.search {
            Some(s) => Some((s.done / s.need).min(1.0)),
            None => None,
        }
    }

    pub fn drop_stack(&mut self, stack: Stack, x: f64, y: f64, z: f64) {
        if self.rush.is_some() {
            return; // (nothing is picked up in Onslaught)
        }
        let _ = self.loot.lay(x, y, z, stack, Vec::new());
        self.event(EventKind::Dropped, x, y, z, stack.item as f64);
    }

    // The same for what `gamerules_rs::pack::part` gave: the thing first, what is in it behind.
    pub fn drop_parted(&mut self, parted: &[Entry], x: f64, y: f64, z: f64) {
        if parted.len() == 0 {
            return;
        }
        let mut cargo: Vec<Entry> = Vec::new();
        for k in 1..parted.len() {
            cargo.push(parted[k]);
        }
        let _ = self.loot.lay(x, y, z, Stack { item: parted[0].item, count: parted[0].count }, cargo);
        self.event(EventKind::Dropped, x, y, z, parted[0].item as f64);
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

    // Thing `i` of the open container is down to `rest` (0: gone).
    pub(crate) fn container_keeps(&mut self, i: usize, rest: u16) {
        if let Some(c) = self.loot.container.as_mut() {
            if i < c.items.len() {
                if rest == 0 {
                    c.items.remove(i);
                } else {
                    c.items[i].count = rest;
                }
            }
        }
        self.keep_window();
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
        let got = self.take_in(s);
        if got == 0 {
            let (x, y, z) = (self.player.x, self.player.y, self.player.z);
            self.event(EventKind::NoRoom, x, y, z, s.item as f64);
            return;
        }
        self.container_keeps(i, s.count - got);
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
        while k < self.loot.shelves.gone.len() {
            let g = self.loot.shelves.gone[k];
            if change.renamed(world, g.hx as f64, g.hy as f64) {
                self.loot.shelves.gone.remove(k);
            } else {
                k += 1;
            }
        }
        let mut k = 0;
        while k < self.loot.shelves.opened.len() {
            let o = self.loot.shelves.opened[k];
            if change.renamed(world, o.0 as f64, o.1 as f64) {
                self.loot.shelves.opened.remove(k);
            } else {
                k += 1;
            }
        }
        let mut k = 0;
        while k < self.loot.shelves.houses.len() {
            let (hx, hy) = (self.loot.shelves.houses[k].hx, self.loot.shelves.houses[k].hy);
            if change.renamed(world, hx as f64, hy as f64) {
                self.loot.shelves.houses.remove(k);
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
                z = world.floor_under(x, y, z);
            } else if change.over(world, x, y, 8.0, false).is_some() {
                z = world.floor_under(x, y, z);
            } else {
                // (a new house's ground may have come up over it)
                z = z.max(world.bare_ground(x, y, z));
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
            let g = &self.loot.ground[i];
            let aimed = marked.map_or(false, |m| m.key.what == ON_GROUND && m.index == i);
            self.loot.shelves.draw_lying(g.x, g.y, g.z, g.stack, self.player.x, self.player.y, ox, oy, aimed, out);
        }
        self.loot.shelves.draw(self.player.x, self.player.y, ox, oy, marked.as_ref(), out);
    }
}
