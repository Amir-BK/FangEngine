// fleet - the cars, bicycles, boats and aircraft of a world that several play in (docs/design/vehicles.md, V4a and V4c). Server and clients call the same code, so
// everything here gives the same bits on both kinds of world and on every build. The seed says which vehicles there are and where
// (parkedcars.rs, bikes.rs); a record says how one of them is now, and hides the seed's. World::fleet holds the records, as World::doors
// holds the doors that are not as they were made. A vehicle that stands or lies is an obstacle at the end of its chunk's list; one that
// rolls is in no list. A step is ride.rs's; what one may do with a vehicle goes by the rules of the game for one (cars.rs, bikes.rs),
// which keeps its own vehicles and leaves this off: then nothing here runs. What is said of aircraft here is worked out in fleetair.rs, what of boats in fleetboat.rs.
//
// A chunk has its vehicles only while it and the eight round it are built in detail, since a vehicle's height is that of the ground under
// it, which may be the next chunk's. World::settle puts them into the chunks within `near` - 1 of the one asked for (those whose ring it
// has just made), World::stream_many into the chunks round every eye.

use survival::foe;
use worldgen::organic_rng::{js_cos, js_sin};
use worldgen::terrain::Ctx;

use crate::bikemodel;
use crate::boatmodel;
use crate::boats::{self, Boat};
use crate::bikes::{self, BikeState, Placed};
use crate::carbody;
use crate::cardrive::{self, car_obstacle, world_point, CarState, HALF_LENGTH, HALF_WIDTH};
pub use crate::cardrive::Way;
use crate::carmodel::{self, roof_top, ALL_STYLES, SPORTS, WHEEL_X, WHEEL_Y};
use crate::cars;
use crate::character::{Character, BODY_RADIUS};
use crate::chunk::WATER_Y;
use crate::fingerprint::Mix;
use crate::fleetair::{self, air_of};
use crate::fleetboat;
use crate::obstacle::{Obstacle, KIND_BIKE, KIND_BOAT, KIND_CAR, KIND_PLANE};
use crate::parkedcars::{atan2_fine, parked_cars, Parked, MAX_PER_CHUNK, STATION_N};
use crate::ride::{self, BikeRide, BoatRide, Car, CarRide, DiveRide, Flown};
use crate::walker::{self, Feet, Press};
use crate::world::World;

pub const CAR: u8 = 0;
pub const BIKE: u8 = 1;
pub use crate::fleetboat::BOAT; // 2
pub use crate::fleetair::{DIVER, HELICOPTER, PLANE};

// Stand::how
pub const GONE: u8 = 0;
pub const STANDS: u8 = 1;
pub const LIES_LEFT: u8 = 2;
pub const LIES_RIGHT: u8 = 3;
pub const ROLLS: u8 = 4; // or flies
pub const WRECK: u8 = 5; // an aircraft that has crashed and lies
pub const HELD: u8 = 6; // a car that has stood for a while with somebody in it: in use as one that ROLLS, but solid to everybody but itself (Way::own)

// Home::n of a car: the number of a kerb's or a car park's car as parkedcars.rs has it (Parked::n, below MAX_PER_CHUNK). Parked::n of a
// police car or of one that waits for the ferry does not fit: those are SPECIAL_N and on, as far above it as they are above STATION_N (a
// police car from 1000, the ferry's from 2000). A car that an edit file places is not the seed's and has no number: the shared world has none.
pub const SPECIAL_N: u16 = 1000;
const SPECIALS: u16 = 1010; // no chunk has a number this far above SPECIAL_N
pub const DOWN: u8 = 24; // inputs after a fall that count as nothing pressed: bikes::DOWN, at walker::STEPS a second

const HOME_FAR: i32 = 4000; // chunks: beyond this no home is, whatever a line says
const BESIDE_DEEP: f64 = 50.0; // a figure this far under a vehicle's floor is not inside it
const STOPPED: f64 = 0.5 * bikes::U; // a bicycle that loses all of more than this in a step has run into something (the brakes take a third)
const DRAG: f64 = 3.0 * bikes::U; // a bicycle without a rider loses speed so fast,
const TOPPLE: f64 = 1.2; // and goes over at so many radians a second:
const TIPPED: f64 = 0.15; // one that leans more than this, or is faster than one gets off at, falls; else it stands
const DT: f64 = 1.0 / 30.0;
const WRECK_HIGH: f64 = 60.0; // so far under its centre of gravity a wreck begins to be solid

// Where the figures of a car sit: forward and to the side of its middle; the driver's side is +y, as the doors of cars.rs.
const SEATS: [(f64, f64); 4] = [(15.0, 20.0), (15.0, -20.0), (-30.0, 20.0), (-30.0, -20.0)];

// Which of the seed's: n as above for a car, as bikes::bikes_in numbers them for a bicycle, 0 for an aircraft; (cx, cy) the chunk it stands in from the start.
#[derive(Clone, Copy, PartialEq)]
pub struct Home {
    pub kind: u8,
    pub cx: i32,
    pub cy: i32,
    pub n: u16,
}

// How a vehicle is. x, y and angle are the bits of f64; style is a car's style or a bicycle's kind, look a car's shape and wear (an aircraft has
// neither, nor a paint). A wreck lies as it came down: z is the height of its centre of gravity as walker::grid has it, pitch and roll are in
// 65536ths of a turn; 0 for all others, whose height is the ground's.
#[derive(Clone, Copy, PartialEq)]
pub struct Stand {
    pub home: Home,
    pub how: u8,
    pub x: u64,
    pub y: u64,
    pub angle: u64,
    pub style: u8,
    pub look: u8,
    pub paint: u8,
    pub z: u32,
    pub pitch: u16,
    pub roll: u16,
}

// A vehicle of the seed's as its chunk has it.
#[derive(Clone, Copy)]
pub struct Own {
    stand: Stand,
    lean: f32,
    obs: Obstacle,
    whole: bool, // it stands in this chunk: an aircraft beside its edge may have only something solid here
    solid: bool, // `obs` is something: an aircraft has up to three here, or none
}

// A vehicle that stands or lies in a chunk, for who draws it or wants to get in: `id` 0 is the seed's own, which no record names yet.
#[derive(Clone, Copy, PartialEq)]
pub struct Standing {
    pub id: u32,
    pub stand: Stand,
    pub lean: f32, // a bicycle's: against a wall, on its stand, or over
}

pub struct Fleet {
    pub(crate) on: bool,
    list: Vec<(u32, Stand)>, // the records, by id
    version: u32, // goes up with every change of them
    pub(crate) harbour: Option<fleetboat::Harbour>, // where the seed's boats lie, once somebody has asked
}

impl Fleet {
    pub(crate) fn new() -> Fleet {
        Fleet { on: false, list: Vec::new(), version: 0, harbour: None }
    }

    fn hides(&self, home: &Home) -> bool {
        self.list.iter().any(|r| r.1.home == *home)
    }
}

fn chunk_at(x: f64, y: f64) -> [i32; 2] {
    [(x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32]
}

fn is_vehicle(o: &Obstacle) -> bool {
    o.kind == KIND_CAR || o.kind == KIND_BIKE || o.kind == KIND_PLANE || o.kind == KIND_BOAT
}

pub fn is_kind(kind: u8) -> bool {
    kind == CAR || kind == BIKE || kind == BOAT || fleetair::is_aircraft(kind)
}

impl Stand {
    fn at(&self) -> (f64, f64, f64) {
        (f64::from_bits(self.x), f64::from_bits(self.y), f64::from_bits(self.angle))
    }

    // Every number is one, and the place is on the map (as Feet::sound).
    fn sound(&self) -> bool {
        let (x, y, angle) = self.at();
        x.abs() < 4000000.0 && y.abs() < 4000000.0 && angle.is_finite()
    }

    // Is there a mesh that looks so?
    fn is_drawn(&self) -> bool {
        let (style, look, paint) = (self.style as usize, self.look as usize, self.paint as usize);
        if self.home.kind == CAR {
            return style < ALL_STYLES && look < carbody::LOOKS && paint < carmodel::PAINTS;
        }
        if self.home.kind == BIKE {
            return style < bikemodel::KINDS && paint < bikemodel::PAINTS;
        }
        if self.home.kind == BOAT {
            return style < boatmodel::KINDS && look == 0 && paint < boatmodel::PAINTS;
        }
        style == 0 && look == 0 && paint == 0
    }

    // Can one of its kind be so?
    fn can_be(&self) -> bool {
        match self.how {
            STANDS | ROLLS => is_kind(self.home.kind),
            LIES_LEFT | LIES_RIGHT => self.home.kind == CAR || self.home.kind == BIKE,
            HELD => self.home.kind == CAR,
            WRECK => fleetair::is_aircraft(self.home.kind),
            _ => false,
        }
    }

    // Is somebody in it, or does it still move? Then it is drawn as what rolls, and not with what stands in its chunk.
    pub fn in_use(&self) -> bool {
        self.how == ROLLS || self.how == HELD
    }

    // Is it solid in a chunk, and in which?
    fn listed_in(&self) -> Option<[i32; 2]> {
        if self.how == GONE || self.how == ROLLS {
            return None;
        }
        let (x, y, _) = self.at();
        Some(chunk_at(x, y))
    }

    // The solid things of an aircraft that stands or lies.
    fn body(&self, world: &World) -> [Obstacle; 3] {
        let (x, y, angle) = self.at();
        let ground = if self.how == WRECK { (self.z as f64 - 2147483648.0) / 256.0 - WRECK_HIGH } else { world.footing(x, y) };
        fleetair::body_of(self.home.kind, x, y, angle, ground)
    }
}

// The boxes of a boat that lies there, and the chunk whose list has each.
fn boat_boxes(world: &World, s: &Stand) -> Vec<([i32; 2], Obstacle)> {
    let (x, y, angle) = s.at();
    fleetboat::solid(&fleetboat::lying(world, s.style, s.paint, x, y, angle))
}

// How a bicycle leans that stands or lies.
pub(crate) fn lean_of(how: u8) -> f32 {
    match how {
        LIES_LEFT => -(bikes::LYING as f32),
        LIES_RIGHT => bikes::LYING as f32,
        _ => bikes::ON_ITS_STAND,
    }
}

// The number of a parked car in Home.
pub(crate) fn car_number(n: i32) -> Option<u16> {
    if n >= 0 && n < MAX_PER_CHUNK as i32 {
        return Some(n as u16);
    }
    if n >= STATION_N && n - STATION_N < SPECIALS as i32 {
        return Some(SPECIAL_N + (n - STATION_N) as u16);
    }
    None
}

// The obstacle of a car or bicycle at a place. The chunk and those round it have to be built.
fn box_of(world: &World, kind: u8, x: f64, y: f64, angle: f64, style: u8, lies: bool) -> Obstacle {
    if kind == BIKE {
        return bikes::bike_box(x, y, world.footing(x, y), angle, lies);
    }
    let state = CarState::at(x, y, angle);
    let z = cardrive::ground_pose(world, &state, WHEEL_X, WHEEL_Y).0;
    car_obstacle(&state, z, roof_top(style))
}

fn parked_at(home: &Home, p: &Parked) -> Stand {
    Stand { home: *home, how: STANDS, x: p.x.to_bits(), y: p.y.to_bits(), angle: p.angle.to_bits(), style: p.style, look: p.look, paint: p.paint, z: 0, pitch: 0, roll: 0 }
}

fn flies_at(home: &Home, p: &fleetair::Parked) -> Stand {
    Stand { home: *home, how: STANDS, x: p.x.to_bits(), y: p.y.to_bits(), angle: p.angle.to_bits(), style: 0, look: 0, paint: 0, z: 0, pitch: 0, roll: 0 }
}

fn lies_at(home: &Home, b: &Boat) -> Stand {
    Stand { home: *home, how: STANDS, x: b.x.to_bits(), y: b.y.to_bits(), angle: b.angle.to_bits(), style: b.kind, look: 0, paint: b.paint, z: 0, pitch: 0, roll: 0 }
}

fn placed_at(home: &Home, p: &Placed) -> Stand {
    Stand { home: *home, how: STANDS, x: p.x.to_bits(), y: p.y.to_bits(), angle: p.angle.to_bits(), style: p.kind, look: 0, paint: p.paint, z: 0, pitch: 0, roll: 0 }
}

// The seed's vehicles of a chunk that has its ring: the parked cars, then the bicycles, each by its number (parked_cars makes the kerb's,
// the car park's, the police's and the ferry's in this order, so they come by their numbers), then the aircraft, then the boats.
fn own_of(world: &mut World, cx: i32, cy: i32) -> Vec<Own> {
    let seed = world.seed;
    let mut parked: Vec<Parked> = Vec::new();
    {
        let ctx = Ctx::new(&seed, &mut world.cache, cx, cy);
        parked_cars(&ctx, &mut parked);
    }
    let mut out: Vec<Own> = Vec::new();
    for k in 0..parked.len() {
        let p = parked[k];
        if let Some(n) = car_number(p.n) {
            let obs = box_of(world, CAR, p.x, p.y, p.angle, p.style, false);
            out.push(Own { stand: parked_at(&Home { kind: CAR, cx: cx, cy: cy, n: n }, &p), lean: 0.0, obs: obs, whole: true, solid: true });
        }
    }
    let mut stood: Vec<Placed> = Vec::new();
    bikes::bikes_in(world, cx, cy, &mut stood);
    for k in 0..stood.len() {
        let p = stood[k];
        let obs = box_of(world, BIKE, p.x, p.y, p.angle, p.kind, false);
        out.push(Own { stand: placed_at(&Home { kind: BIKE, cx: cx, cy: cy, n: p.n as u16 }, &p), lean: p.lean, obs: obs, whole: true, solid: true });
    }
    for p in fleetair::touching(world, cx, cy) {
        let spot = chunk_at(p.x, p.y);
        let stand = flies_at(&Home { kind: p.kind, cx: spot[0], cy: spot[1], n: 0 }, &p);
        let body = stand.body(world);
        out.push(Own { stand: stand, lean: 0.0, obs: body[0], whole: spot == [cx, cy], solid: false });
        for o in body {
            if chunk_at(o.x, o.y) == [cx, cy] {
                out.push(Own { stand: stand, lean: 0.0, obs: o, whole: false, solid: true });
            }
        }
    }
    for (c, n, b) in fleetboat::touching(world, cx, cy) {
        let stand = lies_at(&Home { kind: BOAT, cx: c[0], cy: c[1], n: n }, &b);
        let body = fleetboat::solid(&b);
        out.push(Own { stand: stand, lean: 0.0, obs: body[0].1, whole: c == [cx, cy], solid: false });
        for o in body {
            if o.0 == [cx, cy] {
                out.push(Own { stand: stand, lean: 0.0, obs: o.1, whole: false, solid: true });
            }
        }
    }
    out
}

impl World {
    // Switched on after walker::stamp: the chunks have their vehicles from the next settle or stream_many on.
    pub fn set_fleet(&mut self, on: bool) {
        self.fleet.on = on;
        self.fleet.harbour = None;
        for i in 0..self.slots.len() {
            if self.slots[i].live {
                self.fleet_strip(i);
                self.slots[i].seeds = None;
            }
        }
        self.fleet_decks();
    }

    // The decks of the ferries that lie, to stand on: the seed's if no record names her, and the records'. Wherever they are, loaded or not.
    fn fleet_decks(&mut self) {
        self.rafts.clear();
        if !self.fleet.on {
            return;
        }
        if let Some((c, n, b)) = fleetboat::ferry(self) {
            if !self.fleet.hides(&Home { kind: BOAT, cx: c[0], cy: c[1], n: n }) {
                self.rafts.push(boats::deck_of(&b));
            }
        }
        for k in 0..self.fleet.list.len() {
            let s = self.fleet.list[k].1;
            if s.home.kind == BOAT && s.style == boatmodel::FERRY && s.how == STANDS {
                let (x, y, angle) = s.at();
                self.rafts.push(boats::deck_of(&fleetboat::bare(s.style, s.paint, x, y, angle)));
            }
        }
    }

    // How the record `id` is from now on. GONE: there is none, and the seed's stands there again. Other numbers than one can stand at, or a
    // kind, a `how` or looks that there are none of, are not taken (false): whoever draws it asks no more.
    pub fn fleet_put(&mut self, id: u32, s: &Stand) -> bool {
        if s.how != GONE && (!s.can_be() || !s.sound() || !s.is_drawn()) {
            return false;
        }
        let mut at = 0;
        while at < self.fleet.list.len() && self.fleet.list[at].0 < id {
            at += 1;
        }
        let was = if at < self.fleet.list.len() && self.fleet.list[at].0 == id { Some(self.fleet.list[at].1) } else { None };
        // the chunks whose lists the change can reach: where it stood, where it stands, and the homes whose own it hides or shows
        let mut touched: Vec<[i32; 2]> = Vec::new();
        for r in [was, if s.how == GONE { None } else { Some(*s) }] {
            if let Some(r) = r {
                touched.push([r.home.cx, r.home.cy]);
                if let Some(c) = r.listed_in() {
                    touched.push(c);
                }
                if fleetair::is_aircraft(r.home.kind) {
                    // (it reaches over the edge of its chunk, here and on its spot)
                    if r.listed_in().is_some() {
                        let (x, y, angle) = r.at();
                        for o in fleetair::body_of(r.home.kind, x, y, angle, 0.0) {
                            touched.push(chunk_at(o.x, o.y));
                        }
                    }
                    for p in fleetair::parked_in(self, r.home.cx, r.home.cy) {
                        for o in fleetair::body_of(p.kind, p.x, p.y, p.angle, 0.0) {
                            touched.push(chunk_at(o.x, o.y));
                        }
                    }
                }
            }
        }
        // (so does a ferry)
        for r in [was, if s.how == GONE { None } else { Some(*s) }] {
            if let Some(r) = r.filter(|r| r.home.kind == BOAT) {
                let (x, y, angle) = r.at();
                let mut all: Vec<Boat> = Vec::new();
                if r.listed_in().is_some() {
                    all.push(fleetboat::bare(r.style, r.paint, x, y, angle));
                }
                if let Some(b) = home_boat(self, &r.home) {
                    all.push(b);
                }
                for b in all.iter() {
                    for o in fleetboat::solid(b) {
                        touched.push(o.0);
                    }
                }
            }
        }
        match was {
            Some(_) => {
                if s.how == GONE {
                    self.fleet.list.remove(at);
                } else {
                    self.fleet.list[at].1 = *s;
                }
            }
            None => {
                if s.how == GONE {
                    return true;
                }
                self.fleet.list.insert(at, (id, *s));
            }
        }
        self.fleet.version = self.fleet.version.wrapping_add(1);
        if !self.fleet.on {
            return true;
        }
        if s.home.kind == BOAT && (s.style == boatmodel::FERRY || was.map_or(false, |w| w.style == boatmodel::FERRY)) {
            self.fleet_decks();
        }
        // (at once, as a door is; where the ring is not there now, settle puts them in when it is)
        for k in 0..touched.len() {
            if let Some(i) = self.get(touched[k][0], touched[k][1]) {
                self.fleet_strip(i);
                self.fleet_dress(touched[k][0], touched[k][1]);
            }
        }
        true
    }

    // Goes up with every change of the records.
    pub fn fleet_version(&self) -> u32 {
        self.fleet.version
    }

    // A number that is another one when the records have something else standing in that chunk, or hide another of its own.
    pub fn fleet_mark(&self, cx: i32, cy: i32) -> u64 {
        let mut m = Mix::new();
        for (id, s) in self.fleet.list.iter() {
            let stands = !s.in_use() && s.listed_in() == Some([cx, cy]);
            if stands || (s.home.cx == cx && s.home.cy == cy) {
                m.word(*id as u64);
                m.word(((if s.in_use() { ROLLS } else { s.how } as u64) << 1) | (stands as u64));
                for v in [s.x, s.y, s.angle] {
                    m.word(if stands { v } else { 0 });
                }
            }
        }
        m.get()
    }

    // What stands and lies in a chunk, into `out`: the seed's that no record hides, then the records. Of a chunk that is there in full
    // (Cars::ready); one that has its vehicles in its list costs nothing but the going through it, for another the seed is asked.
    pub fn fleet_in(&mut self, cx: i32, cy: i32, out: &mut Vec<Standing>) {
        out.clear();
        let i = match self.get(cx, cy) {
            Some(i) => i,
            None => return,
        };
        let had = self.slots[i].seeds.take();
        let kept = had.is_some();
        let own = match had {
            Some(own) => own,
            None => own_of(self, cx, cy),
        };
        for o in own.iter() {
            if o.whole && !self.fleet.hides(&o.stand.home) {
                out.push(Standing { id: 0, stand: o.stand, lean: o.lean });
            }
        }
        for (id, s) in self.fleet.list.iter() {
            if !s.in_use() && s.listed_in() == Some([cx, cy]) {
                let lean = if s.home.kind == BIKE { lean_of(s.how) } else { 0.0 };
                out.push(Standing { id: *id, stand: *s, lean: lean });
            }
        }
        if kept {
            self.slots[i].seeds = Some(own);
        }
    }

    // Is this a shared world, whose vehicles are here?
    pub fn fleet_is_on(&self) -> bool {
        self.fleet.on
    }

    // The records of what stands or lies.
    pub(crate) fn fleet_standing(&self) -> impl Iterator<Item = Stand> + '_ {
        self.fleet.list.iter().filter(|r| !r.1.in_use() && r.1.how != GONE).map(|r| r.1)
    }

    // The records of the aircraft, with their numbers: those that stand, lie, or fly.
    pub fn fleet_aircraft(&self) -> impl Iterator<Item = &(u32, Stand)> {
        self.fleet.list.iter().filter(|r| fleetair::is_aircraft(r.1.home.kind))
    }

    // Where the box of a car in use stands while it is HELD: what Way::own takes, on the server and at its driver.
    pub fn fleet_own(&self, id: u32) -> Option<(u64, u64)> {
        self.fleet.list.iter().find(|r| r.0 == id && r.1.how == HELD).map(|r| (r.1.x, r.1.y))
    }

    // Is there a record of the seed's vehicle with this home, so that it is not where the seed has it?
    pub fn fleet_takes(&self, home: &Home) -> bool {
        self.fleet.hides(home)
    }

    // No records any more: a client that joins is told them all anew.
    pub fn reset_fleet(&mut self) {
        while self.fleet.list.len() > 0 {
            let (id, mut s) = self.fleet.list[self.fleet.list.len() - 1];
            s.how = GONE;
            self.fleet_put(id, &s);
        }
    }

    // The chunk in slot i without its vehicles.
    pub(crate) fn fleet_strip(&mut self, i: usize) {
        self.slots[i].obs.retain(|o| !is_vehicle(o));
        self.slots[i].fleeted = false;
    }

    // Are a chunk and the eight round it built in detail, and none of them to be built again?
    fn fleet_ring(&self, cx: i32, cy: i32) -> bool {
        for y in (cy - 1)..(cy + 2) {
            for x in (cx - 1)..(cx + 2) {
                match self.get(x, y) {
                    Some(i) => {
                        if !self.slots[i].detail || self.slots[i].stale {
                            return false;
                        }
                    }
                    None => return false,
                }
            }
        }
        true
    }

    // Puts chunk (cx, cy)'s vehicles into its list, if they are not there and can be: the seed's that no record hides and the records that
    // stand here, cars then bicycles then aircraft then boats. The same list whatever happened before.
    pub(crate) fn fleet_dress(&mut self, cx: i32, cy: i32) {
        if !self.fleet.on {
            return;
        }
        let i = match self.get(cx, cy) {
            Some(i) => i,
            None => return,
        };
        if self.slots[i].fleeted || !self.fleet_ring(cx, cy) {
            return;
        }
        let own = match self.slots[i].seeds.take() {
            Some(own) => own,
            None => own_of(self, cx, cy),
        };
        let mut records: Vec<(u8, Obstacle)> = Vec::new();
        for k in 0..self.fleet.list.len() {
            let s = self.fleet.list[k].1;
            if fleetair::is_aircraft(s.home.kind) {
                // (one that is far from here has no ground to stand on: only its place is asked first)
                let c = s.listed_in().unwrap_or([i32::MIN, 0]);
                if c[0].abs_diff(cx) <= 1 && c[1].abs_diff(cy) <= 1 {
                    for o in s.body(self) {
                        if chunk_at(o.x, o.y) == [cx, cy] {
                            records.push((s.home.kind, o));
                        }
                    }
                }
            } else if s.home.kind == BOAT {
                let c = s.listed_in().unwrap_or([i32::MIN, 0]);
                if c[0].abs_diff(cx) <= 1 && c[1].abs_diff(cy) <= 1 {
                    for o in boat_boxes(self, &s) {
                        if o.0 == [cx, cy] {
                            records.push((BOAT, o.1));
                        }
                    }
                }
            } else if s.listed_in() == Some([cx, cy]) {
                let (x, y, angle) = s.at();
                records.push((s.home.kind, box_of(self, s.home.kind, x, y, angle, s.style, s.how != STANDS && s.how != HELD)));
            }
        }
        self.fleet_strip(i);
        for kind in [CAR, BIKE, PLANE, HELICOPTER, BOAT] {
            for k in 0..own.len() {
                if own[k].solid && own[k].stand.home.kind == kind && !self.fleet.hides(&own[k].stand.home) {
                    self.slots[i].obs.push(own[k].obs);
                }
            }
            for k in 0..records.len() {
                if records[k].0 == kind {
                    self.slots[i].obs.push(records[k].1);
                }
            }
        }
        self.slots[i].seeds = Some(own);
        self.slots[i].fleeted = true;
    }

    // After an edit: what stands in the chunks round a changed one is to be worked out again (a bicycle goes by what is built beside it).
    pub(crate) fn fleet_forget(&mut self) {
        let mut stale: Vec<(i32, i32)> = Vec::new();
        for i in 0..self.slots.len() {
            if self.slots[i].live && self.slots[i].stale {
                stale.push((self.slots[i].cx, self.slots[i].cy));
            }
        }
        for k in 0..stale.len() {
            for dy in -1..2 {
                for dx in -1..2 {
                    if let Some(i) = self.get(stale[k].0 + dx, stale[k].1 + dy) {
                        // (they stay in the list until they are made anew, as the old chunk serves until then)
                        self.slots[i].fleeted = false;
                        self.slots[i].seeds = None;
                    }
                }
            }
        }
    }
}

// The seed's boat of a home.
fn home_boat(world: &mut World, home: &Home) -> Option<Boat> {
    let there = fleetboat::boats_in(world, home.cx, home.cy);
    if (home.n as usize) < there.len() { Some(there[home.n as usize]) } else { None }
}

// The seed's vehicle of a home, as it stands when nobody has touched it; None: the seed has no such one. Asks the generator alone, builds
// no chunk, and answers the same whether the chunk is there or not: a request from a line goes through this. A bicycle that bikes_in
// leaves out of the chunk (something built stands there) is named here all the same; `reaches` refuses it.
pub fn seeded(world: &mut World, home: &Home) -> Option<Stand> {
    if home.cx < -HOME_FAR || home.cx > HOME_FAR || home.cy < -HOME_FAR || home.cy > HOME_FAR {
        return None;
    }
    let seed = world.seed;
    // (out at sea, far from the island, nothing is to be asked: the generator would make towns and lakes to say so)
    let (mx, my) = ((home.cx as f64) * 1000.0, (home.cy as f64) * 1000.0);
    let far = 2.0 * (seed.island as f64);
    if seed.island > 0 && mx * mx + my * my > far * far {
        return None;
    }
    if home.kind == CAR {
        if home.n >= MAX_PER_CHUNK as u16 && (home.n < SPECIAL_N || home.n >= SPECIAL_N + SPECIALS) {
            return None;
        }
        let mut parked: Vec<Parked> = Vec::new();
        let ctx = Ctx::new(&seed, &mut world.cache, home.cx, home.cy);
        parked_cars(&ctx, &mut parked);
        for p in parked.iter() {
            if car_number(p.n) == Some(home.n) {
                return Some(parked_at(home, p));
            }
        }
    } else if home.kind == BIKE {
        if home.n as usize >= bikes::MAX_PER_CHUNK {
            return None;
        }
        let mut stood: Vec<Placed> = Vec::new();
        bikes::standing_bikes(&seed, &mut world.cache, home.cx, home.cy, &mut stood);
        for p in stood.iter() {
            if p.n == home.n as i32 {
                return Some(placed_at(home, p));
            }
        }
    } else if fleetair::is_aircraft(home.kind) && home.n == 0 {
        for p in fleetair::parked_in(world, home.cx, home.cy) {
            if p.kind == home.kind {
                return Some(flies_at(home, &p));
            }
        }
    } else if home.kind == BOAT {
        return home_boat(world, home).map(|b| lies_at(home, &b));
    }
    None
}

// May this figure get in (on) from where it is? The reach of the game for one. One that does not roll has to be in its chunk's list, so the
// chunks round the figure have to be settled.
pub fn reaches(world: &World, feet: &Feet, s: &Stand, near: &mut Vec<Obstacle>) -> bool {
    if s.how == GONE || (s.how > ROLLS && s.how != HELD) || !s.sound() || !is_kind(s.home.kind) {
        return false;
    }
    let [x, y, _] = feet.place();
    let (sx, sy, angle) = s.at();
    if fleetair::is_aircraft(s.home.kind) {
        if !fleetair::reaches(s.home.kind, sx, sy, angle, x, y) {
            return false;
        }
        let o = s.body(world)[1];
        world.obstacles_near(o.x, o.y, 1.0, near);
        return s.how == ROLLS || near.iter().any(|p| p.kind == KIND_PLANE && p.x.to_bits() == o.x.to_bits() && p.y.to_bits() == o.y.to_bits());
    }
    if s.home.kind == BOAT {
        if !fleetboat::reaches(s.style, sx, sy, angle, x, y) {
            return false;
        }
        let o = fleetboat::solid(&fleetboat::bare(s.style, s.paint, sx, sy, angle))[0].1;
        world.obstacles_near(o.x, o.y, 1.0, near);
        return s.how == ROLLS || near.iter().any(|p| p.kind == KIND_BOAT && p.x.to_bits() == o.x.to_bits() && p.y.to_bits() == o.y.to_bits());
    }
    let close = if s.home.kind == BIKE { bikes::outline(sx, sy, angle, x, y) <= bikes::ENTER_RANGE } else { cars::in_reach_of(&CarState::at(sx, sy, angle), x, y).is_some() };
    if !close || s.how == ROLLS {
        return close;
    }
    let kind = if s.home.kind == BIKE { KIND_BIKE } else { KIND_CAR };
    world.obstacles_near(sx, sy, 1.0, near);
    near.iter().any(|o| o.kind == kind && o.x.to_bits() == s.x && o.y.to_bits() == s.y)
}

// All that the next step of a vehicle that is in use depends on.
#[derive(Clone, Copy, PartialEq)]
pub enum Ride {
    Car(CarRide),
    Bike(BikeRide),
    Boat(BoatRide),
    Air(Flown),
}

impl Ride {
    pub fn kind(&self) -> u8 {
        match self {
            Ride::Car(_) => CAR,
            Ride::Bike(_) => BIKE,
            Ride::Boat(_) => BOAT,
            Ride::Air(r) => r.kind(),
        }
    }

    // 65 bytes a car, 81 a bicycle, 85 a boat, 186 an aircraft.
    pub fn bytes(&self) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        match self {
            Ride::Car(r) => r.put(&mut out),
            Ride::Bike(r) => r.put(&mut out),
            Ride::Boat(r) => r.put(&mut out),
            Ride::Air(r) => r.put(&mut out),
        }
        out
    }

    // None: not the bytes of a sound state of that kind.
    pub fn from_bytes(kind: u8, b: &[u8]) -> Option<Ride> {
        if kind == CAR {
            let r = CarRide::get(b)?;
            if r.sound() && (r.style as usize) < ALL_STYLES {
                return Some(Ride::Car(r));
            }
        } else if kind == BIKE {
            let r = BikeRide::get(b)?;
            if r.sound() {
                return Some(Ride::Bike(r));
            }
        } else if kind == BOAT {
            let r = BoatRide::get(b)?;
            if r.sound() {
                return Some(Ride::Boat(r));
            }
        } else if fleetair::is_aircraft(kind) {
            let r = Flown::get(b)?;
            if r.air.sound() && r.kind() == kind {
                return Some(Ride::Air(r));
            }
        }
        None
    }

    pub fn chunk(&self) -> [i32; 2] {
        match self {
            Ride::Car(r) => r.chunk(),
            Ride::Bike(r) => r.chunk(),
            Ride::Boat(r) => r.chunk(),
            Ride::Air(r) => r.air.chunk(),
        }
    }

    // Slow enough to get out of, or off?
    pub fn slow(&self) -> bool {
        let speed = self.place().4;
        match self {
            Ride::Car(_) => speed.abs() < cars::EXIT_SPEED,
            Ride::Bike(_) => speed.abs() < bikes::GET_OFF,
            Ride::Boat(r) => fleetboat::slow(r),
            Ride::Air(r) => air_of(r).slow,
        }
    }

    // Is it in the air, so that getting out is a jump?
    pub fn flies(&self) -> bool {
        match self {
            Ride::Air(r) => air_of(r).flies,
            _ => false,
        }
    }

    // Has it crashed? Nobody gets in, and nobody is left in it.
    pub fn is_wreck(&self) -> bool {
        match self {
            Ride::Air(r) => air_of(r).crashed,
            _ => false,
        }
    }

    // Does a save keep it where it is? What flies, falls or hops is not kept: the seed's stands on its spot again.
    pub fn stays(&self) -> bool {
        match self {
            Ride::Air(r) => air_of(r).grounded,
            _ => true,
        }
    }

    // Out of the door of one that flies. None: it does not, and there is no jumping out of it.
    pub fn jump(&self) -> Option<DiveRide> {
        match self {
            Ride::Air(r) => fleetair::jump(r),
            _ => None,
        }
    }

    // What an input counts as when what was pressed in it does not count (`still` for the ground; at a stick a look would be the stick).
    pub fn still(&self, press: &Press) -> Press {
        match self {
            Ride::Air(_) => fleetair::still_flying(),
            _ => still(press),
        }
    }

    // x, y, height (a boat's: the sea's, whatever water it is on), heading and speed over the ground.
    fn place(&self) -> (f64, f64, f64, f64, f64) {
        let f = f64::from_bits;
        match self {
            Ride::Car(r) => (f(r.x), f(r.y), f(r.z), f(r.angle), f(r.speed)),
            Ride::Bike(r) => (f(r.at[0]), f(r.at[1]), f(r.at[2]), f(r.angle), f(r.speed)),
            Ride::Boat(r) => (f(r.x), f(r.y), WATER_Y, f(r.angle), fleetboat::state_of(r).ahead()),
            Ride::Air(r) => {
                let a = air_of(r);
                (a.at[0], a.at[1], a.at[2], a.angle, (a.vel[0] * a.vel[0] + a.vel[1] * a.vel[1]).sqrt())
            }
        }
    }
}

// Somebody gets in. The chunks round it have to be settled, and the record is to be put as ROLLS before the first step: its own box in the
// list would stop it.
pub fn starts(world: &World, s: &Stand) -> Ride {
    let (x, y, angle) = s.at();
    if s.home.kind == BIKE {
        return Ride::Bike(BikeRide::of(&BikeState::at(world, x, y, angle)));
    }
    if s.home.kind == BOAT {
        return Ride::Boat(fleetboat::begins(s.style, x, y, angle));
    }
    if fleetair::is_aircraft(s.home.kind) {
        return Ride::Air(fleetair::stood(world, s.home.kind, x, y, angle));
    }
    Ride::Car(Car::at(world, x, y, angle, s.style).ride())
}

// What a step came to: the speed it ran into something at (game units a second, 0: nothing), whether whoever is aboard is out of it (the
// rider came off the bicycle; an aircraft crashed), and whether it has come to rest.
#[derive(Clone, Copy, PartialEq)]
pub struct Went {
    pub bump: f64,
    pub fell: bool,
    pub rests: bool,
}

// What an input counts as when what was pressed in it does not count (it was pressed in another turn, or its player is down): a step
// with nothing pressed, that looks round as it did.
pub fn still(press: &Press) -> Press {
    Press { ahead: 128, aside: 128, held: 0, yaw: press.yaw, pitch: press.pitch }
}

// One step of walker::STEP. `press` None: nobody at the wheel. A state that would not be sound is not taken, and the vehicle rests.
// World::settle has to have been asked for walker::NEAR chunks round the ride's chunk. (`world` is changed only in its caches: which
// airfield an aircraft is over.)
pub fn step(world: &mut World, ride: &mut Ride, press: Option<&Press>, near: &mut Vec<Obstacle>) -> Went {
    step_on(world, ride, press, &mut Way::new(None), near)
}

// The same, and what a car has knocked down in it comes into `way`: nothing in the step changes the world, so whoever keeps it has it felled
// (felled.rs) when everybody has moved. `way.own`: where the car's own box stands while it is HELD.
pub fn step_on(world: &mut World, ride: &mut Ride, press: Option<&Press>, way: &mut Way, near: &mut Vec<Obstacle>) -> Went {
    match ride {
        Ride::Car(r) => drive(world, r, press, way, near),
        Ride::Bike(r) => match press {
            Some(p) => pedal(world, r, p, near),
            None => riderless(world, r, near),
        },
        Ride::Boat(r) => match fleetboat::sail(world, r, press, near) {
            Some((bump, rests)) => Went { bump: bump, fell: false, rests: rests },
            None => NOT_TAKEN,
        },
        Ride::Air(r) => fly(world, r, press, near),
    }
}

const NOT_TAKEN: Went = Went { bump: 0.0, fell: false, rests: true };

fn drive(world: &World, r: &mut CarRide, press: Option<&Press>, way: &mut Way, near: &mut Vec<Obstacle>) -> Went {
    // without a driver it rolls out, no pedal pressed and the handbrake on
    let press = match press {
        Some(p) => *p,
        None => Press { ahead: 128, aside: 128, held: ride::BRAKE, yaw: 0, pitch: 0 },
    };
    let was = f64::from_bits(r.speed);
    let mut body = Car { state: CarState::at(0.0, 0.0, 0.0), style: 0, pose: (0.0, 0.0, 0.0) };
    if !ride::drive_on(world, &mut body, r, &press, Some(way), near) {
        return NOT_TAKEN;
    }
    let now = f64::from_bits(r.speed);
    let bump = if was.abs() > cars::BUMP_FROM && was * now <= 0.0 { was.abs() } else { 0.0 };
    Went { bump: bump, fell: false, rests: now == 0.0 }
}

fn fly(world: &mut World, r: &mut Flown, press: Option<&Press>, near: &mut Vec<Obstacle>) -> Went {
    let was = air_of(r);
    let rests = match ride::fly_on(world, r, press, near) {
        Some(rests) => rests,
        None => return NOT_TAKEN,
    };
    let crashes = !was.crashed && air_of(r).crashed;
    let v = was.vel;
    Went { bump: if crashes { (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() } else { 0.0 }, fell: crashes, rests: rests }
}

// Lies the bicycle down, to the side it leans to (upright: to the right).
fn lay(r: &mut BikeRide) {
    let side = if f64::from_bits(r.lean) < 0.0 { -1.0 } else { 1.0 };
    r.lean = (side * bikes::LYING).to_bits();
    r.speed = 0.0f64.to_bits();
    r.steer = 0.0f64.to_bits();
    r.pedals = false;
    r.hard = false;
}

fn pedal(world: &World, r: &mut BikeRide, press: &Press, near: &mut Vec<Obstacle>) -> Went {
    let was = f64::from_bits(r.speed);
    let mut off = None;
    if !ride::pedal(world, r, press, near, &mut off) {
        return NOT_TAKEN;
    }
    if let Some(v) = off {
        lay(r);
        return Went { bump: v, fell: true, rests: f64::from_bits(r.vz) == 0.0 };
    }
    let now = f64::from_bits(r.speed);
    let bump = if was.abs() > STOPPED && now == 0.0 { was.abs() } else { 0.0 };
    Went { bump: bump, fell: false, rests: now == 0.0 && f64::from_bits(r.vz) == 0.0 }
}

// A bicycle without a rider: slow and upright it stands, else it rolls on, goes over and lies, within a second or two.
fn riderless(world: &World, r: &mut BikeRide, near: &mut Vec<Obstacle>) -> Went {
    let mut s = r.state();
    let lies = s.lean.abs() >= bikes::LYING;
    let mut bump = 0.0;
    s.pedals = false;
    s.hard = false;
    if lies || (s.speed.abs() <= bikes::GET_OFF && s.lean.abs() <= TIPPED) {
        // where it is it stays; only a fall goes on
        s.speed = 0.0;
        s.steer = 0.0;
        if !lies {
            s.lean = 0.0;
        }
        let ground = world.footing(s.x, s.y);
        if s.z > ground {
            s.vz -= bikes::G * DT;
            s.z += s.vz * DT;
        }
        if s.z <= ground {
            s.z = ground;
            s.vz = 0.0;
        }
    } else {
        let side = if s.lean < 0.0 { -1.0 } else { 1.0 };
        let lean = (s.lean.abs() + TOPPLE * DT).min(bikes::LYING);
        let slower = (s.speed.abs() - DRAG * DT).max(0.0);
        s.speed = if s.speed < 0.0 { -slower } else { slower };
        let still = Press { ahead: 128, aside: 128, held: 0, yaw: 0, pitch: 0 };
        let (mut next, off) = bikes::ride_step(&s, &still, world, None, near);
        next.lean = side * lean;
        if let Some(v) = off {
            bump = v;
            next.lean = side * bikes::LYING;
        }
        if next.lean.abs() >= bikes::LYING {
            next.speed = 0.0;
            next.steer = 0.0;
        }
        s = next;
    }
    let next = BikeRide::of(&s);
    if !next.sound() {
        return NOT_TAKEN;
    }
    *r = next;
    let done = s.lean == 0.0 || s.lean.abs() >= bikes::LYING;
    Went { bump: bump, fell: false, rests: s.speed == 0.0 && s.vz == 0.0 && done }
}

// A figure at (x, y, z) looking along a heading.
pub(crate) fn figure(x: f64, y: f64, z: f64, angle: f64) -> Feet {
    let mut f = Feet::nowhere();
    f.x = x.to_bits();
    f.y = y.to_bits();
    f.z = z.to_bits();
    f.yaw = bikes::yaw_of(angle).to_bits();
    f
}

// A figure that stands at (x, y) on dry ground, as Character::ground would have it.
pub(crate) fn standing(world: &World, x: f64, y: f64, angle: f64) -> Feet {
    let (g, lift) = world.base(x, y);
    let road = (g + lift) - g;
    let mut f = figure(x, y, g + road, angle);
    f.road = road.to_bits();
    let depth = if world.sea { world.water(x, y) - (g + lift) } else { 0.0 };
    f.depth = depth.to_bits();
    f
}

// Where the figure of a place is while it sits there (a bicycle's rider: where the bicycle is).
pub fn seat(world: &World, ride: &Ride, place: u8) -> Feet {
    if let Ride::Air(r) = ride {
        return air_of(r).seat(place);
    }
    if let Ride::Boat(r) = ride {
        return fleetboat::seat(world, r, place);
    }
    let (x, y, z, angle, _) = ride.place();
    let mut p = (x, y);
    if ride.kind() == CAR && (place as usize) < SEATS.len() {
        let s = SEATS[place as usize];
        p = world_point(&CarState::at(x, y, angle), s.0, s.1);
    }
    figure(p.0, p.1, z, angle)
}

// Where the figure of a place stands when it gets out: a car's places on their own side first, a bicycle's rider not where it lies.
// Where there is no room beside, it looks round about, as for a car that is wedged in. None: there is no room anywhere, or it goes too
// fast to get out (cars::EXIT_SPEED, bikes::GET_OFF) and is not `forced` to. Out of an aircraft that flies one jumps (fleetair::jump); who is
// `forced` out of it stands on the ground below. The last one out of a ferry gets on to her deck, if she lies already (fleetboat::beside).
pub fn beside(world: &World, ride: &Ride, place: u8, forced: bool, near: &mut Vec<Obstacle>) -> Option<Feet> {
    if !forced && !ride.slow() {
        return None;
    }
    let (x, y, _, angle, _) = ride.place();
    let spot = match ride {
        Ride::Air(r) => return air_of(r).out(world, forced, near),
        Ride::Boat(r) => return fleetboat::beside(world, r, forced, near),
        Ride::Car(_) => {
            let side = if place % 2 == 0 { 1.0 } else { -1.0 };
            cars::exit_spot(world, &CarState::at(x, y, angle), side, None, near)
        }
        Ride::Bike(r) => {
            let side = if f64::from_bits(r.lean) < -1.0 { -1.0 } else { 1.0 };
            match bikes::exit_spot(world, x, y, angle, side, None, near) {
                Some(p) => Some((p.0, p.1)),
                None => round_about(world, x, y, near),
            }
        }
    };
    spot.map(|p| standing(world, p.0, p.1, angle))
}

// Anywhere round a bicycle under the open sky (cars::exit_spot does the same for a car).
fn round_about(world: &World, x: f64, y: f64, near: &mut Vec<Obstacle>) -> Option<(f64, f64)> {
    for ring in 0..4 {
        for k in 0..12 {
            let a = (k as f64) * (6.283185307179586 / 12.0);
            let far = bikes::HALF_LENGTH + 20.0 + 30.0 * ring as f64;
            let p = (x + js_cos(a) * far, y + js_sin(a) * far);
            let z = world.footing(p.0, p.1);
            if bikes::free_spot(world, None, p.0, p.1, near) && !world.indoors(p.0, p.1, z + 30.0) && !world.inside_building(p.0, p.1, z + 10.0, near) {
                return Some(p);
            }
        }
    }
    None
}

// The record of a vehicle that has come to rest. `looks`: style, look and paint, as Stand has them.
pub fn stands(ride: &Ride, home: &Home, looks: [u8; 3]) -> Stand {
    let (x, y, z, angle, _) = ride.place();
    let mut lies = (0, 0, 0);
    let how = match ride {
        Ride::Car(_) | Ride::Boat(_) => STANDS,
        Ride::Air(r) => {
            let a = air_of(r);
            if a.crashed {
                lies = (walker::grid(z), walker::turn_of(a.pitch as f32), walker::turn_of(a.roll as f32));
                WRECK
            } else {
                STANDS
            }
        }
        Ride::Bike(r) => {
            let lean = f64::from_bits(r.lean);
            if lean > 1.0 {
                LIES_RIGHT
            } else if lean < -1.0 {
                LIES_LEFT
            } else {
                STANDS
            }
        }
    };
    Stand { home: *home, how: how, x: x.to_bits(), y: y.to_bits(), angle: angle.to_bits(), style: looks[0], look: looks[1], paint: looks[2], z: lies.0, pitch: lies.1, roll: lies.2 }
}

// A vehicle that moves, as others are told of it (with its number, 25 bytes): x, y and z as walker::Seen has them; the heading (the angle in
// the x, y plane), nose up and +y side down (a bicycle's lean, right positive) in 65536ths of a turn, round and round; the wheel, 128 straight
// and 127 either way the ride's steer (a car's positive turns left, a bicycle's right), an aircraft's how fast its engine turns, 255 the most;
// the speed in 8ths of a game unit a second above 32768, below it backwards. A boat's nose and lean are its oars and its engine (fleetboat::told).
#[derive(Clone, Copy, PartialEq)]
pub struct Rolled {
    pub x: u32,
    pub y: u32,
    pub z: u32,
    pub yaw: u16,
    pub pitch: u16,
    pub roll: u16,
    pub wheel: u8,
    pub speed: u16,
}

pub fn rolls(ride: &Ride) -> Rolled {
    let (x, y, z, angle, speed) = ride.place();
    let f = f64::from_bits;
    let mut engine = None;
    let (pitch, roll, steer) = match ride {
        Ride::Car(r) => (f(r.pitch), f(r.roll), f(r.steer)),
        Ride::Bike(r) => (0.0, f(r.lean), f(r.steer)),
        Ride::Boat(r) => fleetboat::told(r),
        Ride::Air(r) => {
            let a = air_of(r);
            engine = Some(a.engine);
            (a.pitch, a.roll, 0.0)
        }
    };
    let wheel = match engine {
        Some(e) => (e * 255.0 + 0.5) as u8,
        None => (128.0 + steer.max(-1.0).min(1.0) * 127.0 + 0.5).floor() as u8,
    };
    let pace = (32768.0 + speed * 8.0 + 0.5).floor().max(0.0).min(65535.0) as u16;
    Rolled { x: walker::grid(x), y: walker::grid(y), z: walker::grid(z), yaw: walker::turn_of(angle as f32), pitch: walker::turn_of(pitch as f32), roll: walker::turn_of(roll as f32), wheel: wheel, speed: pace }
}

// A vehicle that rolls is solid to nobody, so one can come to rest on a figure. Walking pushes a figure out of what it walks into, but
// not one that stands still: this does, for vehicles only, since nothing else comes to anybody.
pub fn push_off(world: &World, x: &mut f64, y: &mut f64, z: f64, near: &mut Vec<Obstacle>) {
    if !world.fleet.on {
        return;
    }
    world.obstacles_near(*x, *y, BODY_RADIUS, near);
    for o in near.iter() {
        if is_vehicle(o) && o.blocks_at(z) {
            o.push_out(x, y, BODY_RADIUS);
        }
    }
}

// ---------------------------------------------------------------- a car against what is in its way: the server's to say, and nobody goes ahead by it

// The state of a car, with its height; None: it is another vehicle.
fn car_of(ride: &Ride) -> Option<(CarState, f64, u8)> {
    let f = f64::from_bits;
    match ride {
        Ride::Car(r) => Some((CarState { x: f(r.x), y: f(r.y), angle: f(r.angle), speed: f(r.speed), steer: f(r.steer) }, f(r.z), r.style)),
        _ => None,
    }
}

// Has it stayed where it was in a step in which it was driven? (cars.rs's STILL.)
pub fn stayed(was: &Ride, now: &Ride) -> bool {
    match (car_of(was), car_of(now)) {
        (Some(a), Some(b)) => (a.0.x - b.0.x).abs() + (a.0.y - b.0.y).abs() <= cars::STILL * DT,
        _ => false,
    }
}

// Is a press one that would drive a car, and which way? The handbrake holds it.
pub fn pushes(press: &Press) -> Option<bool> {
    if press.held & ride::BRAKE != 0 || press.ahead == 128 {
        return None;
    }
    Some(press.ahead > 128)
}

// Steps of driving in vain after which a car pushes over what it leans on, and after which it is put on free ground (cars.rs's PUSHES and WORKS_FREE).
pub const LEANS: u8 = 11;
pub const FREED: u8 = 30;

// What a car that is driven in vain leans on and pushes over: at the end that it is driven to.
pub fn leans_on(world: &World, ride: &Ride, ahead: bool, near: &mut Vec<Obstacle>) -> Vec<Obstacle> {
    let mut out: Vec<Obstacle> = Vec::new();
    if let Some((car, _, _)) = car_of(ride) {
        let to = world_point(&car, if ahead { LEAN } else { -LEAN }, 0.0);
        let next = CarState { x: to.0, y: to.1, ..car };
        world.obstacles_near(next.x, next.y, 160.0, near);
        for o in near.iter() {
            if cardrive::can_give(o) && cardrive::hits_obstacle(&next, o) {
                out.push(*o);
            }
        }
    }
    out
}

const LEAN: f64 = 10.0;

// A car that has been driven in vain for long, at rest on the nearest free ground with room to go on (`own`: as in Way). None: there is none near,
// or it is no car. The chunks round it have to be settled.
pub fn works_free(world: &World, ride: &Ride, ahead: bool, own: Option<(u64, u64)>, near: &mut Vec<Obstacle>) -> Option<Ride> {
    let (car, _, style) = car_of(ride)?;
    let at = cars::free_ground(world, None, &car, if ahead { 1.0 } else { -1.0 }, own, near)?;
    Some(Ride::Car(Car::at(world, at.x, at.y, at.angle, style).ride()))
}

// Are two cars in each other? One that waits is not solid (HELD) before the other is out of it.
pub fn meets(a: &Ride, b: &Ride) -> bool {
    match (car_of(a), car_of(b)) {
        (Some(a), Some(b)) => cardrive::hits_obstacle(&a.0, &car_obstacle(&b.0, b.1, 0.0)),
        _ => false,
    }
}

// A car that moves, as whoever is in its way has it.
#[derive(Clone, Copy)]
pub struct Bumper {
    car: CarState,
    ahead: (f64, f64), // the way it faces
    z: f64,
}

const FLOOR: f64 = 60.0; // one so much higher or lower than the car is not in its way (survive_foes.rs)
const ASIDE: f64 = 3.0; // game units a step that one is pushed aside, and half of what the car goes in it

// None: it is no car, or it stands.
pub fn bumper(ride: &Ride) -> Option<Bumper> {
    let (car, z, _) = car_of(ride)?;
    if car.speed == 0.0 {
        return None;
    }
    let to = world_point(&car, 1.0, 0.0);
    Some(Bumper { car: car, ahead: (to.0 - car.x, to.1 - car.y), z: z })
}

impl Bumper {
    // Does it knock down a zombie that it meets (foe.rs), or only push it?
    pub fn knocks(&self) -> bool {
        self.car.speed.abs() >= foe::CAR_MIN_HIT
    }

    // The way it faces and how fast it goes along it.
    pub fn going(&self) -> (f64, f64, f64) {
        (self.ahead.0, self.ahead.1, self.car.speed)
    }

    // How far a body of radius `r` at a place is to the side of its middle line; None: the car does not touch it.
    pub fn touches(&self, x: f64, y: f64, z: f64, r: f64) -> Option<f64> {
        let (dx, dy) = (x - self.car.x, y - self.car.y);
        let along = dx * self.ahead.0 + dy * self.ahead.1;
        let side = dy * self.ahead.0 - dx * self.ahead.1;
        if (z - self.z).abs() > FLOOR || along.abs() >= HALF_LENGTH + r || side.abs() >= HALF_WIDTH + r {
            return None;
        }
        Some(side)
    }

    // Where it pushes such a body in this step: aside, off its middle line, and no farther than beside it.
    pub fn aside(&self, x: f64, y: f64, z: f64, r: f64) -> Option<(f64, f64)> {
        let side = self.touches(x, y, z, r)?;
        let far = (ASIDE + 0.5 * self.car.speed.abs() * DT).min(HALF_WIDTH + r - side.abs()) * if side < 0.0 { -1.0 } else { 1.0 };
        Some((x - self.ahead.1 * far, y + self.ahead.0 * far))
    }
}

// A figure on foot in the way of a car, after the step in which the car has come: where it is then. None: it is not in its way, or cannot be
// pushed (it climbs or swims). Walls stop it, and then the car goes through it.
pub fn pushed(world: &World, body: &mut Character, feet: &Feet, by: &Bumper, near: &mut Vec<Obstacle>) -> Option<Feet> {
    if feet.state & (walker::CLIMBS | walker::SWIMS) != 0 {
        return None;
    }
    let [x, y, z] = feet.place();
    let to = by.aside(x, y, z, BODY_RADIUS)?;
    body.stand_as(feet, world);
    body.x = to.0;
    body.y = to.1;
    body.collide(x, y, world, near);
    body.ground(world);
    let next = body.feet();
    if next.sound() { Some(next) } else { None }
}

// The chunks that have to be there by the time the vehicle comes: those of Feet::chunks_soon, and those along the way of the next second.
pub fn chunks_soon(ride: &Ride) -> Vec<[i32; 2]> {
    if let Ride::Air(r) = ride {
        return air_of(r).chunks_soon();
    }
    let (x, y, z, angle, speed) = ride.place();
    let mut all = figure(x, y, z, angle).chunks_soon();
    let (c, s) = (js_cos(angle), js_sin(angle));
    for k in 1..5 {
        let d = speed * (k as f64) * 0.25;
        let at = chunk_at(x + c * d, y + s * d);
        if !all.contains(&at) {
            all.push(at);
        }
    }
    all
}

// How many places a vehicle has.
pub fn places(kind: u8, style: u8) -> u8 {
    if kind == CAR {
        if style == SPORTS { 2 } else { 4 }
    } else if kind == BIKE {
        1
    } else if kind == BOAT {
        fleetboat::places(style)
    } else {
        fleetair::places(kind)
    }
}

// A figure whose place is inside a standing vehicle's box (a save from before there were vehicles) is put beside it: where it stands then.
// None: it is in none. The chunks round it have to be settled.
pub fn clear(world: &World, feet: &Feet, near: &mut Vec<Obstacle>) -> Option<Feet> {
    let [x, y, z] = feet.place();
    world.obstacles_near(x, y, 1.0, near);
    let mut found: Option<Obstacle> = None;
    for o in near.iter() {
        let (dx, dy) = (x - o.x, y - o.y);
        if o.kind == KIND_PLANE {
            if z > o.z0 - BESIDE_DEEP && z < o.top && dx * dx + dy * dy < o.hu * o.hu {
                found = Some(*o);
                break;
            }
            continue;
        }
        if is_vehicle(o) && z > o.z0 - BESIDE_DEEP && z < o.top && (dx * o.ux + dy * o.uy).abs() < o.hu && (dy * o.ux - dx * o.uy).abs() < o.hv {
            found = Some(*o);
            break;
        }
    }
    let o = found?;
    if o.kind == KIND_PLANE {
        let mut f = fleetair::below(world, o.x, o.y, 4, near)?;
        f.yaw = feet.yaw;
        return Some(f);
    }
    let angle = atan2_fine(o.uy, o.ux);
    if o.kind == KIND_BOAT {
        // (a ferry is several boxes in a row: out of one may be into the next)
        let (mut px, mut py) = (x, y);
        for _ in 0..4 {
            for k in 0..near.len() {
                if near[k].kind == KIND_BOAT {
                    near[k].push_out(&mut px, &mut py, BODY_RADIUS);
                }
            }
            world.obstacles_near(px, py, 1.0, near);
        }
        let mut f = fleetboat::stands_or_swims(world, px, py, angle);
        f.yaw = feet.yaw;
        return Some(f);
    }
    let spot = if o.kind == KIND_CAR {
        cars::exit_spot(world, &CarState::at(o.x, o.y, angle), 1.0, None, near)
    } else {
        bikes::exit_spot(world, o.x, o.y, angle, 1.0, None, near).map(|p| (p.0, p.1))
    };
    // (no room anywhere: out through the nearest side, as walking would push it)
    let p = match spot {
        Some(p) => p,
        None => {
            let (mut px, mut py) = (x, y);
            o.push_out(&mut px, &mut py, BODY_RADIUS);
            (px, py)
        }
    };
    let mut f = standing(world, p.0, p.1, angle);
    f.yaw = feet.yaw;
    Some(f)
}
