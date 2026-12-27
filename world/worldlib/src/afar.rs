// afar - the vehicles that stand too far off for the ones that keep them (cars.rs, bikes.rs, boats.rs, flight.rs, flightshown.rs), which have them
// only round the camera, on chunks that are there: where each is and how it looks, for a renderer to draw as distant things (worldvk's
// afardraw.rs). Cars and boats are seen from 3 km, bicycles from 600 m, aircraft and the ferry from 6 km. It is a picture only: nothing here is solid or
// can be used, no rule asks for it, and it changes nothing of the game.
//
// What stands where the seed has it is worked out from the seed alone, by the same functions, a few chunks a frame, the nearest tiles of 8 x 8
// chunks first (`grow`). What the player has moved is where the keepers say, what others have moved where the server's records say. A vehicle is in
// `list` exactly while its keeper does not draw it, so it is always there once.

use fang::math::{Mat4, Vec3};
use fang::skin::SkinMesh;
use flightlib::model::Plane;
use worldgen::organic_rng::js_atan2;
use worldgen::terrain::Ctx;

use crate::bikemodel;
use crate::bikes::{self, Placed};
use crate::boatmodel::{self, hull, FERRY};
use crate::boats::{hull_point, Boat, Ground};
use crate::carbody;
use crate::cardrive::{world_point, CarState};
use crate::carmodel::{PAINTS, WHEEL_X, WHEEL_Y};
use crate::cars;
use crate::farforest::{tile_ready, TILE_CHUNKS, TILE_GU};
use crate::farhouses::PLAN_MARGIN;
use crate::convoy::Rolling;
use crate::fingerprint::Mix;
use crate::fleet::{self, Home, Stand, BIKE, BOAT, CAR, HELICOPTER, PLANE};
use crate::fleetair;
use crate::fleetboat;
use crate::flight::{picture_of, GU};
use crate::flightshown;
use crate::game::Game;
use crate::parkedcars::{may_park, parked_cars, Parked};
use crate::world::World;

pub const CARS_SEEN: f64 = 100000.0; // game units (3 km): there a car is two pixels long
pub const BIKES_SEEN: f64 = 20000.0;
pub const LARGE_SEEN: f64 = fleetair::TOLD_FROM as f64;
const CHUNKS: usize = 3; // worked out in a frame, half a millisecond; those that can have no car by the towns' plans do not count
const FILL: usize = 4000; // while the host fills the view,
const FILLED: f64 = 40000.0; // which is as far as it waits for them
const WAITS: usize = 32; // tiles passed over in a frame because what they read is not made yet
const STANDS: usize = 4; // vehicles that somebody moved whose ground is worked out in a frame
const AIR_AGAIN: f64 = 20000.0; // the airfields round here are asked for again after so far

// One of them.
#[derive(Clone, Copy)]
pub struct Far {
    pub kind: u8,
    pub looks: [u8; 3], // style, look, paint; a bicycle's kind and a boat's are the style
    pub at: [f64; 3],   // on the ground; of an aircraft its centre of gravity
    pub angle: f64,
    pub pitch: f32,
    pub roll: f32, // a bicycle's lean
    pub plane: Option<Plane>, // of an aircraft: as it stands or lies
}

impl Far {
    // Something that is another number for another vehicle, or for the same one elsewhere.
    fn mix(&self, m: &mut Mix) {
        m.word((self.kind as u64) << 24 | (self.looks[0] as u64) << 16 | (self.looks[1] as u64) << 8 | self.looks[2] as u64);
        for v in [self.at[0], self.at[1], self.at[2], self.angle] {
            m.word(v.to_bits());
        }
    }
}

// Another's vehicle under way, as it is drawn out here. Of a boat the nose and the lean are told as other things (fleetboat::told: the oars and the
// engine), and it floats on the water there, at `water`.
pub fn under_way(v: &Rolling, water: f64) -> Far {
    let looks = if v.kind == CAR { v.looks } else { [v.looks[0], 0, v.looks[2]] };
    let (z, pitch, roll) = if v.kind == BOAT { (water, 0.0, 0.0) } else { (v.z, v.pitch as f32, v.roll as f32) };
    Far { kind: v.kind, looks: looks, at: [v.x, v.y, z], angle: v.angle, pitch: pitch, roll: roll, plane: None }
}

// How far such a one is drawn, game units.
pub fn seen_from(v: &Rolling) -> f64 {
    if v.kind == BIKE {
        BIKES_SEEN
    } else if v.kind == BOAT && v.looks[0] == FERRY {
        LARGE_SEEN
    } else {
        CARS_SEEN
    }
}

// Those of `list` that a renderer makes one mesh of: a chunk's cars, its bicycles, or one of the others. `mark` is another number when they are
// others.
pub struct Patch {
    pub cx: i32,
    pub cy: i32,
    pub mark: u64,
    pub first: usize, // in `list`
    pub count: usize,
}

struct Tile {
    tx: i32,
    ty: i32,
    may: u64, // parkedcars::may_park
    cars: Vec<(i32, i32, i32, Far)>, // the chunk and Parked::n
    bikes: Vec<(i32, i32, i32, Far)>,
    cars_done: i32, // chunks
    bikes_done: i32,
}

// Where one that somebody has moved stands, by the ground of the generator.
struct Stood {
    key: [u64; 3], // its place and heading
    kind: u8,
    z: f64,
    pitch: f32,
    roll: f32,
    used: bool,
}

pub struct Afar {
    tag: (u32, bool, u32, u32, bool),
    edits_seen: u32,
    tiles: Vec<Tile>,
    todo: Vec<(f64, i32, i32)>, // tiles that are not worked out yet, the nearest last
    todo_at: Option<(i32, i32, i32, i32)>,
    stood: Vec<Stood>,
    harbour: Vec<(Home, Boat)>, // a shared world's: the seed's boats
    asked: Vec<usize>,          // and the berths they are from
    air: Vec<fleetair::Parked>, // a shared world's: the seed's aircraft round `air_at`
    air_at: Option<(f64, f64)>,
    pub list: Vec<Far>,
    pub patches: Vec<Patch>,
}

fn chunk(v: f64) -> i32 {
    (v / 1000.0).floor() as i32
}

fn tile_of(c: i32) -> i32 {
    c.div_euclid(TILE_CHUNKS)
}

// How a car stands on the generator's ground: ground_pose (cardrive.rs) without the chunks.
fn car_pose(world: &mut World, g: &mut Ground, x: f64, y: f64, angle: f64) -> (f64, f32, f32) {
    let car = CarState::at(x, y, angle);
    let mut h = [0.0f64; 4];
    for k in 0..4 {
        let p = world_point(&car, if k < 2 { WHEEL_X } else { -WHEEL_X }, if k % 2 == 0 { -WHEEL_Y } else { WHEEL_Y });
        let there = g.heights(world, p.0, p.1);
        h[k] = there.0.max(there.1);
    }
    let pitch = js_atan2((h[0] + h[1] - h[2] - h[3]) * 0.5, 2.0 * WHEEL_X);
    let roll = js_atan2((h[0] + h[2] - h[1] - h[3]) * 0.5, 2.0 * WHEEL_Y);
    ((h[0] + h[1] + h[2] + h[3]) * 0.25, pitch as f32, roll as f32)
}

impl Afar {
    pub fn new() -> Afar {
        Afar { tag: (0, false, 0, 0, false), edits_seen: 0, tiles: Vec::new(), todo: Vec::new(), todo_at: None, stood: Vec::new(), harbour: Vec::new(), asked: Vec::new(), air: Vec::new(), air_at: None, list: Vec::new(), patches: Vec::new() }
    }

    // Has everything that can be seen from here been worked out?
    pub fn is_done(&self) -> bool {
        self.todo_at.is_some() && self.todo.len() == 0
    }

    // Once a frame, before what is drawn is sent: works out some more, and makes `list` and `patches` anew. `may_make`: as tile_ready has it.
    pub fn update(&mut self, game: &mut Game, fill: bool, may_make: &mut bool) {
        let w = &game.world;
        let tag = (w.seed_idx as u32, w.organic, w.epoch, w.island, w.fleet_is_on());
        if tag != self.tag {
            *self = Afar::new();
            self.tag = tag;
            self.edits_seen = w.edits_stamp;
        }
        if w.edits_stamp != self.edits_seen {
            let seen = self.edits_seen;
            self.tiles.retain(|t| {
                let (x, y) = (t.tx as f64 * TILE_GU, t.ty as f64 * TILE_GU);
                !w.touched(seen, [x - 1000.0, y - 1000.0, x + TILE_GU + 1000.0, y + TILE_GU + 1000.0])
            });
            self.edits_seen = w.edits_stamp;
            self.todo_at = None;
        }
        let (x, y) = (game.cam.x, game.cam.y);
        let small = game.cars.is_some();
        if small {
            self.grow(&mut game.world, x, y, game.bikes.is_some(), fill, may_make);
        }
        self.gather(game, x, y, may_make);
    }

    // The tiles that can be seen, the nearest first: their cars, and the near ones' bicycles.
    fn grow(&mut self, world: &mut World, x: f64, y: f64, bikes: bool, fill: bool, may_make: &mut bool) {
        let here = (tile_of(chunk(x)), tile_of(chunk(y)), (x / (0.25 * TILE_GU)).floor() as i32, (y / (0.25 * TILE_GU)).floor() as i32);
        if self.todo_at != Some(here) {
            self.todo_at = Some(here);
            let away = |tx: i32, ty: i32| {
                let (dx, dy) = ((tx as f64 + 0.5) * TILE_GU - x, (ty as f64 + 0.5) * TILE_GU - y);
                (dx * dx + dy * dy).sqrt()
            };
            self.tiles.retain(|t| away(t.tx, t.ty) < CARS_SEEN + 2.0 * TILE_GU);
            self.todo.clear();
            let r = (CARS_SEEN / TILE_GU) as i32 + 1;
            let mut have = vec![0u8; ((2 * r + 1) * (2 * r + 1)) as usize]; // 1: the cars, 2: the bicycles too
            for t in self.tiles.iter() {
                let (i, j) = (t.tx - here.0 + r, t.ty - here.1 + r);
                if i >= 0 && j >= 0 && i <= 2 * r && j <= 2 * r && t.cars_done >= TILE_CHUNKS * TILE_CHUNKS {
                    have[(j * (2 * r + 1) + i) as usize] = if t.bikes_done >= TILE_CHUNKS * TILE_CHUNKS || !bikes { 2 } else { 1 };
                }
            }
            for j in 0..(2 * r + 1) {
                for i in 0..(2 * r + 1) {
                    let (tx, ty) = (here.0 + i - r, here.1 + j - r);
                    let d = away(tx, ty);
                    let had = have[(j * (2 * r + 1) + i) as usize];
                    if d < CARS_SEEN + 0.5 * TILE_GU && (had == 0 || (had == 1 && d < BIKES_SEEN + TILE_GU)) {
                        self.todo.push((d, tx, ty));
                    }
                }
            }
            self.todo.sort_by(|a, b| b.0.total_cmp(&a.0));
        }
        let mut left = if fill { FILL } else { CHUNKS };
        let mut waited = 0;
        let mut k = self.todo.len();
        while k > 0 && left > 0 && waited < WAITS {
            k -= 1;
            let (d, tx, ty) = self.todo[k];
            if fill && d > FILLED {
                break;
            }
            let mut ready = tile_ready(&world.seed, &mut world.cache, tx, ty, true, PLAN_MARGIN, may_make);
            while fill && !ready {
                *may_make = true;
                ready = tile_ready(&world.seed, &mut world.cache, tx, ty, true, PLAN_MARGIN, may_make);
            }
            if !ready {
                waited += 1;
                continue;
            }
            if self.work(world, tx, ty, bikes && d < BIKES_SEEN + TILE_GU, &mut left) {
                self.todo.remove(k);
            }
        }
    }

    // Goes on with a tile. True once it is done.
    fn work(&mut self, world: &mut World, tx: i32, ty: i32, bikes: bool, left: &mut usize) -> bool {
        let all = TILE_CHUNKS * TILE_CHUNKS;
        let k = match self.tiles.iter().position(|t| t.tx == tx && t.ty == ty) {
            Some(k) => k,
            None => {
                let edited = !world.edits.is_empty();
                let may = may_park(&world.seed, &mut world.cache, edited, tx * TILE_CHUNKS, ty * TILE_CHUNKS);
                self.tiles.push(Tile { tx: tx, ty: ty, may: may, cars: Vec::new(), bikes: Vec::new(), cars_done: 0, bikes_done: 0 });
                *left -= 1;
                self.tiles.len() - 1
            }
        };
        let seed = world.seed;
        let mut parked: Vec<Parked> = Vec::new();
        let mut placed: Vec<Placed> = Vec::new();
        while *left > 0 && self.tiles[k].cars_done < all {
            let i = self.tiles[k].cars_done;
            let (cx, cy) = (tx * TILE_CHUNKS + i % TILE_CHUNKS, ty * TILE_CHUNKS + i / TILE_CHUNKS);
            if self.tiles[k].may >> i & 1 != 0 {
                *left -= 1;
                let ctx = Ctx::new(&seed, &mut world.cache, cx, cy);
                parked_cars(&ctx, &mut parked);
                let mut g = Ground::with(ctx);
                for p in parked.iter() {
                    let (z, pitch, roll) = car_pose(world, &mut g, p.x, p.y, p.angle);
                    self.tiles[k].cars.push((cx, cy, p.n, Far { kind: CAR, looks: [p.style, p.look, p.paint], at: [p.x, p.y, z], angle: p.angle, pitch: pitch, roll: roll, plane: None }));
                }
            }
            self.tiles[k].cars_done += 1;
        }
        while bikes && *left > 0 && self.tiles[k].bikes_done < all {
            let i = self.tiles[k].bikes_done;
            *left -= (i % 4 == 0) as usize; // (most have no house, which is told fast)
            let (cx, cy) = (tx * TILE_CHUNKS + i % TILE_CHUNKS, ty * TILE_CHUNKS + i / TILE_CHUNKS);
            bikes::standing_bikes(&seed, &mut world.cache, cx, cy, &mut placed);
            if placed.len() > 0 {
                let mut g = Ground::new();
                for p in placed.iter() {
                    let z = g.heights(world, p.x, p.y).0;
                    self.tiles[k].bikes.push((cx, cy, p.n, Far { kind: BIKE, looks: [p.kind, 0, p.paint], at: [p.x, p.y, z], angle: p.angle, pitch: 0.0, roll: p.lean, plane: None }));
                }
            }
            self.tiles[k].bikes_done += 1;
        }
        self.tiles[k].cars_done >= all && (!bikes || self.tiles[k].bikes_done >= all)
    }

    // How one that was moved stands at its place, or None while that is to be worked out.
    fn stand(&mut self, world: &mut World, kind: u8, x: f64, y: f64, angle: f64, budget: &mut usize) -> Option<(f64, f32, f32)> {
        let key = [x.to_bits(), y.to_bits(), angle.to_bits()];
        if let Some(s) = self.stood.iter_mut().find(|s| s.key == key && s.kind == kind) {
            s.used = true;
            return Some((s.z, s.pitch, s.roll));
        }
        if *budget == 0 {
            return None;
        }
        *budget -= 1;
        let mut g = Ground::new();
        let (z, pitch, roll) = if kind == CAR {
            car_pose(world, &mut g, x, y, angle)
        } else if kind == BOAT {
            // (boats::level_at)
            let aft = hull_point(x, y, angle, hull(FERRY).stern as f64 * 0.2, 0.0);
            (g.heights(world, x, y).1.max(g.heights(world, aft.0, aft.1).1), 0.0, 0.0)
        } else {
            (g.heights(world, x, y).0, 0.0, 0.0)
        };
        self.stood.push(Stood { key: key, kind: kind, z: z, pitch: pitch, roll: roll, used: true });
        Some((z, pitch, roll))
    }

    fn gather(&mut self, game: &mut Game, x: f64, y: f64, may_make: &mut bool) {
        let (ccx, ccy, radius) = (game.ccx, game.ccy, game.world.radius);
        let within = |f: &Far, seen: f64| (f.at[0] - x) * (f.at[0] - x) + (f.at[1] - y) * (f.at[1] - y) < seen * seen;
        let mut list = std::mem::take(&mut self.list);
        list.clear();
        self.patches.clear();
        let shared = game.world.fleet_is_on();
        // the seed's cars and bicycles
        if let Some(cars) = &game.cars {
            for t in self.tiles.iter() {
                if t.cars.len() + t.bikes.len() == 0 {
                    continue;
                }
                let mut first = list.len();
                let mut last = (0, 0);
                for (cx, cy, n, f) in t.cars.iter() {
                    if last != (*cx, *cy) {
                        patch(&mut self.patches, &list, first, last);
                        first = list.len();
                        last = (*cx, *cy);
                    }
                    let gone = if shared { fleet::car_number(*n).map_or(true, |n| game.world.fleet_takes(&Home { kind: CAR, cx: *cx, cy: *cy, n: n })) } else { cars.took(&game.world, *cx, *cy, *n) };
                    if !gone && within(f, CARS_SEEN) && !cars.draws(*cx, *cy, ccx, ccy, radius) {
                        list.push(*f);
                    }
                }
                patch(&mut self.patches, &list, first, last);
                first = list.len();
                if let Some(bikes) = &game.bikes {
                    for (cx, cy, n, f) in t.bikes.iter() {
                        if last != (*cx, *cy) {
                            patch(&mut self.patches, &list, first, last);
                            first = list.len();
                            last = (*cx, *cy);
                        }
                        let gone = if shared { game.world.fleet_takes(&Home { kind: BIKE, cx: *cx, cy: *cy, n: *n as u16 }) } else { bikes.is_taken(*cx, *cy, *n) };
                        if !gone && within(f, BIKES_SEEN) && !bikes.draws(*cx, *cy, ccx, ccy, radius) {
                            list.push(*f);
                        }
                    }
                }
                patch(&mut self.patches, &list, first, last);
            }
        }
        // those that somebody has moved, and the boats
        for s in self.stood.iter_mut() {
            s.used = false;
        }
        let mut budget = STANDS;
        let mut loose: Vec<Far> = Vec::new();
        if shared {
            self.records(game, x, y, &mut budget, &mut loose);
            self.seed_boats(game, x, y, &mut loose);
            self.seed_aircraft(game, x, y, may_make, &mut budget, &mut loose);
        } else {
            let mut moved: Vec<(u8, [u8; 3], f64, f64, f64, f32)> = Vec::new();
            if let Some(c) = &game.cars {
                for (s, looks) in c.left_ones() {
                    if !c.draws(chunk(s.x), chunk(s.y), ccx, ccy, radius) {
                        moved.push((CAR, looks, s.x, s.y, s.angle, 0.0));
                    }
                }
            }
            if let Some(b) = &game.bikes {
                for (bx, by, angle, lean, kind, paint) in b.left_ones() {
                    if !b.draws(chunk(bx), chunk(by), ccx, ccy, radius) {
                        moved.push((BIKE, [kind, 0, paint], bx, by, angle, lean));
                    }
                }
            }
            for (kind, looks, mx, my, angle, lean) in moved {
                self.moved(&mut game.world, kind, looks, mx, my, angle, lean, (x, y), &mut budget, &mut loose);
            }
            if let Some(b) = &game.boats {
                for b in b.beyond(ccx, ccy, radius, game.ox, game.oy) {
                    loose.push(boat(&b));
                }
            }
            if let Some(f) = &game.flight {
                for (rotor, plane, origin) in f.beyond(&game.world, (x, y, game.cam.alt), game.reach) {
                    loose.push(aircraft(rotor, plane, origin));
                }
            }
        }
        self.stood.retain(|s| s.used);
        for f in loose.iter() {
            let large = f.plane.is_some() || (f.kind == BOAT && f.looks[0] == FERRY);
            if within(f, if large { LARGE_SEEN } else if f.kind == BIKE { BIKES_SEEN } else { CARS_SEEN }) {
                let first = list.len();
                list.push(*f);
                patch(&mut self.patches, &list, first, (chunk(f.at[0]), chunk(f.at[1])));
            }
        }
        self.list = list;
    }

    fn moved(&mut self, world: &mut World, kind: u8, looks: [u8; 3], mx: f64, my: f64, angle: f64, lean: f32, eye: (f64, f64), budget: &mut usize, out: &mut Vec<Far>) {
        let seen = if kind == BIKE { BIKES_SEEN } else { CARS_SEEN };
        if (mx - eye.0) * (mx - eye.0) + (my - eye.1) * (my - eye.1) > seen * seen {
            return;
        }
        if let Some((z, pitch, roll)) = self.stand(world, kind, mx, my, angle, budget) {
            out.push(Far { kind: kind, looks: looks, at: [mx, my, z], angle: angle, pitch: pitch, roll: if kind == BIKE { lean } else { roll }, plane: None });
        }
    }

    // A shared world's records of what stands or lies, but for those that are drawn as near ones.
    fn records(&mut self, game: &mut Game, x: f64, y: f64, budget: &mut usize, out: &mut Vec<Far>) {
        let (ccx, ccy, radius) = (game.ccx, game.ccy, game.world.radius);
        let all: Vec<Stand> = game.world.fleet_standing().collect();
        for s in all {
            let (sx, sy, angle) = (f64::from_bits(s.x), f64::from_bits(s.y), f64::from_bits(s.angle));
            if (sx - x) * (sx - x) + (sy - y) * (sy - y) > LARGE_SEEN * LARGE_SEEN {
                continue;
            }
            let (cx, cy) = (chunk(sx), chunk(sy));
            let looks = [s.style, s.look, s.paint];
            match s.home.kind {
                CAR => {
                    if game.cars.as_ref().map_or(false, |c| !c.draws(cx, cy, ccx, ccy, radius)) && cars::drawn_as(&looks) {
                        self.moved(&mut game.world, CAR, looks, sx, sy, angle, 0.0, (x, y), budget, out);
                    }
                }
                BIKE => {
                    if game.bikes.as_ref().map_or(false, |b| !b.draws(cx, cy, ccx, ccy, radius)) && bikes::drawn_as(&looks) {
                        self.moved(&mut game.world, BIKE, looks, sx, sy, angle, fleet::lean_of(s.how), (x, y), budget, out);
                    }
                }
                BOAT => {
                    if game.boats.as_ref().map_or(false, |b| !b.has_chunk(cx, cy)) {
                        // (on the water of the generator)
                        if let Some((z, _, _)) = self.stand(&mut game.world, BOAT, sx, sy, angle, budget) {
                            out.push(Far { kind: BOAT, looks: [s.style, 0, s.paint], at: [sx, sy, z], angle: angle, pitch: 0.0, roll: 0.0, plane: None });
                        }
                    }
                }
                _ => {
                    if flightshown::is_near(game, sx, sy) {
                        continue;
                    }
                    let z = if s.how == fleet::WRECK { Some(0.0) } else { self.stand(&mut game.world, PLANE, sx, sy, angle, budget).map(|p| p.0) };
                    if let (Some(f), Some(z)) = (game.flight.as_mut(), z) {
                        let (plane, origin) = f.record_stands(&s, z);
                        out.push(aircraft(s.home.kind == HELICOPTER, plane, origin));
                    }
                }
            }
        }
    }

    // The seed's boats of a shared world: a berth a frame is asked for its own.
    fn seed_boats(&mut self, game: &mut Game, x: f64, y: f64, out: &mut Vec<Far>) {
        if game.boats.is_none() {
            return;
        }
        if let Some((i, there)) = fleetboat::berth_near(&mut game.world, &self.asked, x, y, CARS_SEEN, LARGE_SEEN) {
            self.asked.push(i);
            for (home, b) in there {
                if !self.harbour.iter().any(|h| h.0 == home) {
                    self.harbour.push((home, b));
                }
            }
        }
        if let Some(boats) = &game.boats {
            for (home, b) in self.harbour.iter() {
                if !game.world.fleet_takes(home) && !boats.has_chunk(home.cx, home.cy) {
                    out.push(boat(b));
                }
            }
        }
    }

    // And its aircraft, two on every airfield.
    fn seed_aircraft(&mut self, game: &mut Game, x: f64, y: f64, may_make: &mut bool, budget: &mut usize, out: &mut Vec<Far>) {
        if game.flight.is_none() {
            return;
        }
        if self.air_at.map_or(true, |a| (a.0 - x) * (a.0 - x) + (a.1 - y) * (a.1 - y) > AIR_AGAIN * AIR_AGAIN) {
            let r = LARGE_SEEN + AIR_AGAIN;
            if fleetair::parked_over(&mut game.world, x - r, y - r, x + r, y + r, &mut self.air) {
                self.air_at = Some((x, y));
            } else if *may_make {
                let c = &mut game.world.cache;
                if let Some(t) = c.air.missing(&game.world.seed, x - r, y - r, x + r, y + r) {
                    c.air.get(&game.world.seed, &mut c.towns, &mut c.lakes, &t);
                    *may_make = false;
                }
            }
        }
        for k in 0..self.air.len() {
            let p = self.air[k];
            let home = Home { kind: p.kind, cx: chunk(p.x), cy: chunk(p.y), n: 0 };
            if (p.x - x) * (p.x - x) + (p.y - y) * (p.y - y) > LARGE_SEEN * LARGE_SEEN || game.world.fleet_takes(&home) || flightshown::is_near(game, p.x, p.y) {
                continue;
            }
            let z = self.stand(&mut game.world, PLANE, p.x, p.y, p.angle, budget);
            if let (Some(f), Some((z, _, _))) = (game.flight.as_mut(), z) {
                let (plane, origin) = f.seed_stands(p.kind, p.x, p.y, p.angle, z);
                out.push(aircraft(p.kind == HELICOPTER, plane, origin));
            }
        }
    }
}

// Makes one of what has come into `list` since `first`.
fn patch(out: &mut Vec<Patch>, list: &Vec<Far>, first: usize, (cx, cy): (i32, i32)) {
    if list.len() == first {
        return;
    }
    let mut m = Mix::new();
    for f in list[first..].iter() {
        f.mix(&mut m);
    }
    out.push(Patch { cx: cx, cy: cy, mark: m.get(), first: first, count: list.len() - first });
}

fn boat(b: &Boat) -> Far {
    Far { kind: BOAT, looks: [b.kind, 0, b.paint], at: [b.x, b.y, b.pose.z], angle: b.angle, pitch: b.pose.pitch as f32, roll: b.pose.roll as f32, plane: None }
}

fn aircraft(rotor: bool, plane: Plane, origin: (f64, f64)) -> Far {
    let q = plane.drawn_pos();
    let at = [(origin.0 + q.x as f64) * GU, (origin.1 + q.z as f64) * GU, q.y as f64 * GU];
    let (roll, pitch, heading) = plane.bank_pitch_heading();
    Far { kind: if rotor { HELICOPTER } else { PLANE }, looks: [0; 3], at: at, angle: heading as f64, pitch: pitch, roll: roll, plane: Some(plane) }
}

// The meshes they are drawn with, made when the first one is seen that needs it.
pub struct Meshes {
    rich: bool,
    cars: Vec<Option<SkinMesh>>, // by look and paint
}

impl Meshes {
    pub fn new() -> Meshes {
        Meshes { rich: false, cars: Vec::new() }
    }

    // Calls `put` with each mesh of one, its bones and where it goes, from the corner (ox, oy), game units.
    pub fn parts(&mut self, game: &Game, f: &Far, ox: f64, oy: f64, put: &mut dyn FnMut(&SkinMesh, &[Mat4], &Mat4)) {
        let turned = |f: &Far| {
            let at = Vec3::new(((f.at[0] - ox) * 0.01) as f32, (f.at[2] * 0.01) as f32, ((f.at[1] - oy) * 0.01) as f32);
            Mat4::translation(at).mul(&Mat4::rotation_y(-(f.angle as f32))).mul(&Mat4::rotation_z(f.pitch)).mul(&Mat4::rotation_x(f.roll))
        };
        if f.kind == CAR {
            let rich = game.world.is_rich();
            if self.rich != rich || self.cars.len() == 0 {
                self.rich = rich;
                self.cars = (0..(carbody::LOOKS * (PAINTS + 1))).map(|_| None).collect(); // (and the burnt paint)
            }
            let i = f.looks[1] as usize * (PAINTS + 1) + f.looks[2] as usize;
            if i < self.cars.len() {
                let m = self.cars[i].get_or_insert_with(|| carbody::speck(f.looks[1], f.looks[2], rich));
                put(m, &[Mat4::translation(Vec3::ZERO)], &turned(f));
            }
        } else if f.kind == BIKE {
            if let Some(b) = &game.bikes {
                put(b.far_mesh(f.looks[0], f.looks[2]), &bikemodel::bones(0.0, 0.0, 0.0), &turned(f));
            }
        } else if f.kind == BOAT {
            if let Some(b) = &game.boats {
                put(b.far_mesh(f.looks[0], f.looks[2]), &boatmodel::bones(f.looks[0], &boatmodel::at_rest()), &turned(f));
            }
        } else if let (Some(p), Some(flight)) = (&f.plane, &game.flight) {
            let v = picture_of(p, (f.at[0], f.at[1], f.at[2]), (ox, oy), LARGE_SEEN * LARGE_SEEN, 0.0, true, f.kind == HELICOPTER);
            for part in flight.parts(&v).iter() {
                put(part.mesh, &part.bones, &v.model);
            }
        }
    }
}
