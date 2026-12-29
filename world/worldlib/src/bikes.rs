// bikes - the bicycles (docs/design/vehicles.md, V2): where they stand (a function of the seed and a chunk, as the parked cars are), the
// step a ridden one takes (always 1/30 s, from what is pressed and from the world and from nothing else, so that a server can take the
// same one), getting on and off, the ones the player has left, the chase camera, and what a renderer needs. Without enable_bikes
// (game.rs) `Game` holds none and nothing here runs.
//
// A standing bicycle is put into its chunk's obstacle list, as a standing car is, so that walkers and cars stop at it. The world's own
// walls are not changed by it: nothing here is part of building a chunk.
//
// In a world shared with others (`shared`) the server has them, as it has the cars (cars.rs): what stands or lies in a chunk is what
// World::fleet_in says, and here they are only drawn.
//
// Lengths are game units, 100 of them 3 m; U is one metre.

use fang::batch::Batch;
use fang::host::{Input, BUTTON_LEFT, KEY_THRUST};
use fang::math::{atan2, clamp, cos, sin, Mat4, Vec3, PI, TWO_PI};
use fang::skin::SkinMesh;
use worldgen::civic;
use worldgen::edits::{self, chunk_of};
use worldgen::hash::{hash2, js_round, Seed};
use worldgen::island;
use worldgen::organic_rng::{js_cos, js_hypot, js_sin};
use worldgen::roads::{region_of, town_at, Lot, OMT_F, ROAD_HW, TOWN};
use worldgen::organic::OLot;
use worldgen::terrain::{lots_round, Cache, Ctx};

use crate::bikemodel::{bike_mesh, bone_rest, KINDS, PAINTS};
use crate::cardrive::{self, hits_box, CarState};
use crate::cars::{Cars, CAR_RADIUS};
use crate::character::{eased_back, Pedals, BODY_RADIUS, CHASE_LOW, SIGHT_UP};
use crate::convoy::{Convoy, Rolling};
use crate::digest::Mix;
use crate::feet::{self, Press};
use crate::fleet::{Standing, BIKE};
use crate::flight::Flight;
use crate::homing::{self, Clock};
use crate::obstacle::{Obstacle, KIND_BIKE, KIND_CAR, KIND_LOG};
use crate::parkedcars::{atan2_fine, parked_cars, Parked};
use crate::town::{self, HouseSpec};
use crate::world::World;

// ---------------------------------------------------------------- the numbers (the table of docs/design/vehicles.md)

pub const U: f64 = 100.0 / 3.0; // game units in a metre
pub const CRUISE: f64 = 10.0 * U; // (the figure runs at 5.6 and sprints at 8.7, on any ground: a bicycle beats it in the same gear)
pub const HARD: f64 = 14.0 * U;
pub const TOP: f64 = 19.0 * U; // the most it rolls downhill
pub const BACK: f64 = 1.0 * U; // walked backwards
pub const ON_GRASS: f64 = 0.75; // of the speed on a road
pub const ON_SAND: f64 = 0.65;
pub const HAND: f64 = 0.1 * U; // deeper water than this stops it
pub const HALF_LENGTH: f64 = 0.875 * U; // 1.75 m by 0.5 m
pub const HALF_WIDTH: f64 = 0.25 * U;
pub const STOPS_BELOW: f64 = 8.0 * U; // slower it only stops at what it runs into; faster one comes off
pub const FALLS_HARD: f64 = 13.0 * U; // and above this it hurts more
pub const GET_OFF: f64 = 3.0 * U; // F gets off below this
pub const LOCK: f64 = 0.675; // the front wheel's angle at full lock (34 degrees), as its tangent
const SHOWN: f64 = 0.27; // and it is never drawn turned by less than this at full lock (15 degrees): at speed the true angle, 3 to 5, is not seen
const CORNER: f64 = 5.0 * U; // how hard it is turned at the most (a second squared): so much up to CORNER_FROM,
const CORNER_FAST: f64 = 8.5 * U; // and so much from CORNER_TO on
const CORNER_FROM: f64 = 4.0 * U;
const CORNER_TO: f64 = 12.0 * U;
pub const LEANS_FROM: f64 = 9.0 * U; // slower it stays upright and only the front wheel turns; from here on it leans into a turn a little, the more the faster
const LEANS_TO: f64 = 16.0 * U;
const LEANS: f64 = 0.3; // and then so much of what the turn would ask of a real one,
const LEAN_IN: f64 = 7.0; // a second
pub const G: f64 = 9.81 * U;
const ACCEL: f64 = 6.5 * U; // from a stand; near the speed that is pedalled for less than a third of it
const ACCEL_HARD: f64 = 1.3; // and so much more when pedalled hard
const BRAKE: f64 = 7.0 * U;
const ROLLING: f64 = 0.4 * U; // what slows it when nothing is done,
const AIR: f64 = 0.007 / U; // and more the faster
const SOFT: f64 = 1.2 * U; // and more off the road, by what the ground takes of the speed
const CLIMB: f64 = 6.666666666666667; // up 1 in 10 pedalling gives 0.6 of the speed
const ROLLS_AWAY: f64 = -0.05; // from a stand it rolls off down a slope steeper than this
pub const REST: f64 = 0.15 * U; // slower than this and not pedalled, one puts a foot down
const STEER_IN: f64 = 4.0; // the steering, full in this share of a second,
const STEER_OUT: f64 = 6.0; // and straight again in this
const WHEELBASE: f64 = 1.08 * U;
const KERB: f64 = 14.0; // a higher step is run into
const LEDGE: f64 = 12.0; // a drop of up to this is ridden down; more is fallen
const COMES_OFF: f64 = 5.4 * U; // landing faster than this (a fall of 1.5 m)
const WHEEL_R: f64 = 0.34 * U;
const GEAR: f64 = 3.5; // turns of the wheels for one of the cranks
const DT: f64 = 1.0 / 30.0;
const AROUND: f64 = 120.0; // obstacles are looked for this far round

pub(crate) const ENTER_RANGE: f64 = 40.0; // F takes a bicycle from this near its outline
const ARM: f64 = 14.0; // and this high over the ground no wall may be in between: under the sill of a window (22 over the floor)
pub(crate) const LYING: f64 = 1.42; // radians over, of one that was fallen off
pub(crate) const ON_ITS_STAND: f32 = -0.14; // ... and of one that was left standing
pub const DOWN: f32 = 0.8; // seconds before the rider who came off is on their feet
pub const BELL_AGAIN: f32 = 0.4; // seconds: the bell rings no oftener
pub const HEIGHT: f64 = 1.05 * U; // the obstacle of one that stands,
const FLAT: f64 = 0.35 * U; // and of one that lies

// where they stand
const SHARE_TOWN: f64 = 1.0 / 7.0;
const SHARE_VILLAGE: f64 = 1.0 / 4.0; // villages, hamlets and farms
const DOORWAY: f64 = 48.0;        // from the door's middle to the nearer end of a bicycle: the step before it, and room to pass
const DOORWAY_PUBLIC: f64 = 80.0; // a public building's entrance is wider
const FROM_WALL: f64 = 3.0;
const WALL_LEAN: f32 = 0.12;
const WATER_CLEAR: f64 = 40.0;
const CAR_REACH: f64 = 150.0; // a parked car's middle this near over the chunk's border can reach a bicycle
pub const MAX_PER_CHUNK: usize = 24;

const RING: i32 = 2 * CAR_RADIUS + 1;
const FILL_PER_FRAME: usize = 1;
const CAM_BACK: f64 = 190.0;
const CAM_UP: f64 = 50.0;
const CAM_PITCH: f32 = -0.2;
const CAM_FAST: f64 = 25.0; // the camera falls back this far at speed,
const WIDER: f32 = 0.16; // and sees this much more
const RUSH_FROM: f64 = 6.0 * U; // from this speed on, all of it at RUSH_TO
const RUSH_TO: f64 = 15.0 * U;
const LOOK_HOLD: f32 = 2.5;
const STRIDE: f64 = 300.0;     // farther than this in one frame and one of the others' was put elsewhere: its wheels do not spin for it
const SLOWING: f64 = -0.25 * U; // one of the others' that loses more than this a second is not pedalled

// ---------------------------------------------------------------- where they stand

// A bicycle of the seed's: its middle, its heading, and what it looks like.
#[derive(Clone, Copy)]
pub struct Placed {
    pub x: f64,
    pub y: f64,
    pub angle: f64,
    pub lean: f32, // against the wall beside it
    pub kind: u8,
    pub paint: u8,
    pub n: i32,      // which of its chunk it is
    pub civic: u8,   // of the house it leans on
    pub town: bool,  // that house is one of a town's (not a village's or a farm's)
    pub house: (f64, f64),
}

// Does a house get bicycles, and how many at most? `draw` is the house's own, 0 to 1.
pub fn wanted(civic: u8, town: bool, draw: f64) -> usize {
    if civic == 0 {
        let share = if town { SHARE_TOWN } else { SHARE_VILLAGE };
        return if draw < share { 1 } else { 0 };
    }
    if civic == civic::SCHOOL || civic == civic::POLICE || civic == civic::TERMINAL {
        return 2 + (draw * 3.0) as usize;
    }
    0
}

fn point_seg(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let vx = bx - ax;
    let vy = by - ay;
    let l2 = vx * vx + vy * vy;
    let mut t = 0.0;
    if l2 > 0.0 {
        t = (((px - ax) * vx + (py - ay) * vy) / l2).min(1.0).max(0.0);
    }
    let dx = px - (ax + t * vx);
    let dy = py - (ay + t * vy);
    js_hypot(dx, dy)
}

// The middle and the two ends of a bicycle.
fn along(x: f64, y: f64, angle: f64) -> [(f64, f64); 3] {
    let (c, s) = (js_cos(angle), js_sin(angle));
    [(x, y), (x + c * HALF_LENGTH, y + s * HALF_LENGTH), (x - c * HALF_LENGTH, y - s * HALF_LENGTH)]
}

// Is a bicycle there on the asphalt of a street or a road?
pub fn on_road(ctx: &Ctx, x: f64, y: f64, angle: f64) -> bool {
    let at = along(x, y, angle);
    for k in 0..ctx.opieces.len() {
        let p = ctx.opieces[k];
        for q in at.iter() {
            if point_seg(q.0, q.1, p.x1, p.y1, p.x2, p.y2) < p.hw + HALF_WIDTH {
                return true;
            }
        }
    }
    for k in 0..ctx.lat.nseg {
        let s = ctx.lat.seg[k];
        if ctx.lat.at(s[0], s[1]) == 0 || ctx.lat.at(s[2], s[3]) == 0 {
            continue;
        }
        let (ax, ay, bx, by) = ((s[0] as f64) * OMT_F, (s[1] as f64) * OMT_F, (s[2] as f64) * OMT_F, (s[3] as f64) * OMT_F);
        for q in at.iter() {
            if point_seg(q.0, q.1, ax, ay, bx, by) < ROAD_HW + HALF_WIDTH {
                return true;
            }
        }
    }
    false
}

pub fn in_water(ctx: &Ctx, x: f64, y: f64, angle: f64) -> bool {
    along(x, y, angle).iter().any(|q| ctx.depth(q.0, q.1) > -WATER_CLEAR)
}

// Does a bicycle there overlap a car of the list?
pub fn on_car(cars: &[Parked], x: f64, y: f64, angle: f64) -> bool {
    let (c, s) = (js_cos(angle), js_sin(angle));
    cars.iter().any(|p| hits_box(&CarState::at(p.x, p.y, p.angle), x, y, c, s, HALF_LENGTH, HALF_WIDTH))
}

// Does a bicycle there stand in a house (its footprint)?
fn in_house(h: &HouseSpec, x: f64, y: f64, angle: f64) -> bool {
    let (c, s) = (js_cos(angle), js_sin(angle));
    let m = town::house_centre(h);
    let (dx, dy) = (x - m.0, y - m.1);
    if dx * dx + dy * dy > 1000.0 * 1000.0 {
        return false;
    }
    // (the bicycle's extent along and across the house's front, which is how it stands against it)
    let lat = (-h.fy, h.fx);
    let ca = (c * lat.0 + s * lat.1).abs();
    let sa = (c * h.fx + s * h.fy).abs();
    let a = (dx * lat.0 + dy * lat.1).abs();
    let b = (dx * h.fx + dy * h.fy).abs();
    a < h.w * 0.5 + ca * HALF_LENGTH + sa * HALF_WIDTH && b < h.d * 0.5 + sa * HALF_LENGTH + ca * HALF_WIDTH
}

// Is a house of the grid one of a town's? (`Lot::town` says only that it stands on a street, as a village's houses do too.)
pub fn grid_lot_in_town(seed: &Seed, lot: &Lot) -> bool {
    let t = town_at(seed, region_of(lot.x), region_of(lot.y));
    lot.town && t.ok && t.class == TOWN
}

// The houses of the context that can matter to its chunk, and whether each is one of a town's.
fn houses_of(ctx: &Ctx, out: &mut Vec<(HouseSpec, bool)>) {
    for k in 0..ctx.nlots {
        let lot = ctx.lots[k];
        let s = town::grid_spec_of(&ctx.seed, &lot, ctx.lot_h[k]);
        if !town::house_gone(&ctx.edits, &s) {
            out.push((s, grid_lot_in_town(&ctx.seed, &lot)));
        }
    }
    for k in 0..ctx.olots.len() {
        let lot = ctx.olots[k];
        let s = town::organic_spec_of(&ctx.seed, &lot);
        if !town::house_gone(&ctx.edits, &s) {
            let in_town = lot.tx != worldgen::isleroads::FARM && town_at(&ctx.seed, lot.tx, lot.ty).class == TOWN;
            out.push((s, in_town));
        }
    }
}

// Place k of the eight a house offers along its front wall, in turn to each side of the door, farther out each time. None: past the wall's end.
fn spot(s: &HouseSpec, door: f64, first: f64, k: i32) -> Option<(f64, f64)> {
    let side = if k % 2 == 0 { first } else { -first };
    let a = door + side * ((if s.civic == 0 { DOORWAY } else { DOORWAY_PUBLIC }) + HALF_LENGTH + ((k / 2) as f64) * (2.0 * HALF_LENGTH + 6.0));
    if (a - s.shift).abs() + HALF_LENGTH * 0.5 > s.w * 0.5 {
        return None;
    }
    let b = s.front_b + HALF_WIDTH + FROM_WALL;
    let (lx, ly) = (-s.fy, s.fx);
    Some((s.lcx + lx * a + s.fx * b, s.lcy + ly * a + s.fy * b))
}

// Could the house put a bicycle into the chunk whose corner is (x0, y0)?
fn offers(s: &HouseSpec, x0: f64, y0: f64) -> bool {
    let (hx, hy) = (js_round(s.lcx) as i32, js_round(s.lcy) as i32);
    let draw = hash2(hx, hy, 371);
    if wanted(s.civic, false, draw) == 0 && wanted(s.civic, true, draw) == 0 {
        return false;
    }
    let door = s.door();
    let first = if hash2(hx, hy, 372) < 0.5 { 1.0 } else { -1.0 };
    (0..8).any(|k| spot(s, door, first, k).map_or(false, |(x, y)| x >= x0 && x < x0 + 1000.0 && y >= y0 && y < y0 + 1000.0))
}

// Could anything stand in the chunk at all? Asked of every lot there may be, without making a context, which most chunks then never need.
// False only where standing_bikes would find nothing.
fn may_stand(seed: &Seed, cache: &mut Cache, cx: i32, cy: i32) -> bool {
    let (x0, y0) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
    let mut lots: Vec<Lot> = Vec::new();
    let mut olots: Vec<OLot> = Vec::new();
    lots_round(seed, cache, cx, cy, &mut lots, &mut olots);
    lots.iter().any(|l| offers(&town::grid_spec_of(seed, l, 0.0), x0, y0)) || olots.iter().any(|l| offers(&town::organic_spec_of(seed, l), x0, y0))
}

// The bicycles standing in chunk (cx, cy) (those whose middle is in it), into `out`, which is emptied first. A house's are drawn from the
// house alone, so the answer does not depend on which chunk asks or on the order the chunks come in.
pub fn standing_bikes(seed: &Seed, cache: &mut Cache, cx: i32, cy: i32, out: &mut Vec<Placed>) {
    out.clear();
    if !may_stand(seed, cache, cx, cy) {
        return;
    }
    let ctx = Ctx::plan(seed, cache, cx, cy);
    let x0 = (cx as f64) * 1000.0;
    let y0 = (cy as f64) * 1000.0;
    let mut houses: Vec<(HouseSpec, bool)> = Vec::new();
    houses_of(&ctx, &mut houses);
    let mut cars: Vec<Parked> = Vec::new();
    let mut asked: Vec<(i32, i32)> = Vec::new();
    for h in 0..houses.len() {
        let (s, in_town) = (&houses[h].0, houses[h].1);
        // (nothing of a house reaches farther from its lot's origin)
        if s.lcx < x0 - 1500.0 || s.lcx > x0 + 2500.0 || s.lcy < y0 - 1500.0 || s.lcy > y0 + 2500.0 {
            continue;
        }
        let (hx, hy) = (js_round(s.lcx) as i32, js_round(s.lcy) as i32);
        let count = wanted(s.civic, in_town, hash2(hx, hy, 371));
        if count == 0 {
            continue;
        }
        let door = s.door();
        let (lx, ly) = (-s.fy, s.fx);
        let first = if hash2(hx, hy, 372) < 0.5 { 1.0 } else { -1.0 };
        let mut placed = 0;
        // places along the front wall, in turn to each side of the door, farther out each time
        for k in 0..8 {
            if placed >= count {
                break;
            }
            let (x, y) = match spot(s, door, first, k) {
                Some(p) => p,
                None => continue,
            };
            if !(x >= x0 && x < x0 + 1000.0 && y >= y0 && y < y0 + 1000.0) {
                placed += 1; // (that chunk's)
                continue;
            }
            let way = if hash2(hx, hy, 373 + k as i32) < 0.5 { 1.0 } else { -1.0 };
            let angle = atan2_fine(ly * way, lx * way);
            if in_water(&ctx, x, y, angle) || on_road(&ctx, x, y, angle) {
                continue;
            }
            if houses.iter().any(|o| in_house(&o.0, x, y, angle)) || ctx.edits.places.iter().any(|p| p.kind == edits::HOUSE && in_house(&town::placed_spec(p, 0.0), x, y, angle)) {
                continue;
            }
            // the parked cars of this chunk and of any beside it that could reach here
            let mut free = true;
            for dy in -1..2 {
                for dx in -1..2 {
                    let near = |d: i32, v: f64| d == 0 || (d < 0 && v < CAR_REACH) || (d > 0 && v > 1000.0 - CAR_REACH);
                    if !near(dx, x - x0) || !near(dy, y - y0) {
                        continue;
                    }
                    if !asked.contains(&(cx + dx, cy + dy)) {
                        asked.push((cx + dx, cy + dy));
                        let other = Ctx::plan(seed, cache, cx + dx, cy + dy);
                        let mut list: Vec<Parked> = Vec::new();
                        parked_cars(&other, &mut list);
                        cars.extend_from_slice(&list);
                    }
                    free = free && !on_car(&cars, x, y, angle);
                }
            }
            if !free || out.len() >= MAX_PER_CHUNK {
                continue;
            }
            // against the wall: its top goes towards the house
            let lean = if -(angle_right(angle).0 * -s.fx + angle_right(angle).1 * -s.fy) < 0.0 { WALL_LEAN } else { -WALL_LEAN };
            let kind = ((hash2(hx, hy, 383 + k as i32) * KINDS as f64) as usize).min(KINDS - 1) as u8;
            let paint = ((hash2(hx, hy, 393 + k as i32) * PAINTS as f64) as usize).min(PAINTS - 1) as u8;
            out.push(Placed { x: x, y: y, angle: angle, lean: lean, kind: kind, paint: paint, n: out.len() as i32, civic: s.civic, town: in_town, house: (s.lcx, s.lcy) });
            placed += 1;
        }
    }
}

// The unit vector to the right of a heading.
fn angle_right(angle: f64) -> (f64, f64) {
    (-js_sin(angle), js_cos(angle))
}

// ---------------------------------------------------------------- the step

// A ridden bicycle: all that its next step depends on (and what only the picture needs: lean, the turn of cranks and wheels).
#[derive(Clone, Copy, PartialEq)]
pub struct BikeState {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vz: f64, // falling
    pub angle: f64,
    pub speed: f64, // along the heading; below 0: walked back
    pub steer: f64, // -1 full left to 1 full right
    pub lean: f64,  // radians, right positive
    pub crank: f64, // how far the pedals have turned, radians
    pub spin: f64,  // and the wheels
    pub pedals: bool,
    pub hard: bool,
}

impl BikeState {
    // Standing at (x, y), heading `angle`, on what is there.
    pub fn at(world: &World, x: f64, y: f64, angle: f64) -> BikeState {
        BikeState { x: x, y: y, z: world.footing(x, y), vz: 0.0, angle: angle, speed: 0.0, steer: 0.0, lean: 0.0, crank: 0.0, spin: 0.0, pedals: false, hard: false }
    }
}

// 0 up to a, 1 from b on, and smooth between.
fn rise(v: f64, a: f64, b: f64) -> f64 {
    let t = ((v - a) / (b - a)).max(0.0).min(1.0);
    t * t * (3.0 - 2.0 * t)
}

// The tangent of the angle that the front wheel is turned by, right positive, with the handlebar `steer` of the way over: less the faster
// it goes.
pub fn tan_wheel(steer: f64, speed: f64) -> f64 {
    let v = speed.abs();
    let most = CORNER + (CORNER_FAST - CORNER) * rise(v, CORNER_FROM, CORNER_TO);
    let full = if v * v * LOCK > most * WHEELBASE { most * WHEELBASE / (v * v) } else { LOCK };
    steer * full
}

fn wrap64(a: f64) -> f64 {
    let two = 6.283185307179586;
    a - two * ((a + 3.141592653589793) / two).floor()
}

// Of the speed on a road, what the ground at a point gives.
pub fn ground_factor(world: &World, x: f64, y: f64) -> f64 {
    if world.base(x, y).1 > 0.0 {
        return 1.0;
    }
    let desert = worldgen::biome::biome_at(&world.seed, x, y) == worldgen::biome::DESERT;
    // (the sand along the sea)
    let beach = world.seed.island > 0 && island::sea_depth(&world.seed, x, y) > -island::BEACH;
    if desert || beach {
        ON_SAND
    } else {
        ON_GRASS
    }
}

// The obstacles round a bicycle whose footprint at (x, y, angle) they overlap. `old`: where it was; what it overlapped there does not
// hold it as long as it goes away from it (a bicycle that stood close against something can be taken out). A felled tree that it was in already, for
// it has come down on it, does not hold it at all.
fn blocked(near: &[Obstacle], x: f64, y: f64, angle: f64, z: f64, old: (f64, f64, f64)) -> bool {
    for o in near.iter() {
        if o.rooftop || !o.blocks_at(z) || !overlaps(o, x, y, angle) {
            continue;
        }
        let far = |a: f64, b: f64| (a - o.x) * (a - o.x) + (b - o.y) * (b - o.y);
        if overlaps(o, old.0, old.1, old.2) && far(x, y) > far(old.0, old.1) {
            continue;
        }
        if o.kind == KIND_LOG && near.iter().any(|b| b.kind == KIND_LOG && b.own_cx == o.own_cx && overlaps(b, old.0, old.1, old.2)) {
            continue;
        }
        return true;
    }
    false
}

// Does the footprint of a bicycle overlap an obstacle: the separating axes of two rectangles, or the nearest point to a circle.
pub fn overlaps(o: &Obstacle, x: f64, y: f64, angle: f64) -> bool {
    let cx = js_cos(angle);
    let cy = js_sin(angle);
    let dx = o.x - x;
    let dy = o.y - y;
    if !o.is_box() {
        let a = ((dx * cx + dy * cy).abs() - HALF_LENGTH).max(0.0);
        let b = ((dy * cx - dx * cy).abs() - HALF_WIDTH).max(0.0);
        return a * a + b * b <= o.hu * o.hu;
    }
    let c = (cx * o.ux + cy * o.uy).abs();
    let s = (cx * o.uy - cy * o.ux).abs();
    (dx * cx + dy * cy).abs() <= HALF_LENGTH + o.hu * c + o.hv * s
        && (dy * cx - dx * cy).abs() <= HALF_WIDTH + o.hu * s + o.hv * c
        && (dx * o.ux + dy * o.uy).abs() <= o.hu + HALF_LENGTH * c + HALF_WIDTH * s
        && (dy * o.ux - dx * o.uy).abs() <= o.hv + HALF_LENGTH * s + HALF_WIDTH * c
}

// May it be at (x, y): nothing solid, no step up, no deeper water, not the aeroplane.
fn way_is_free(world: &World, plane: Option<&Flight>, near: &[Obstacle], was: &BikeState, x: f64, y: f64, angle: f64) -> bool {
    if world.collide && blocked(near, x, y, angle, was.z, (was.x, was.y, was.angle)) {
        return false;
    }
    let way = if was.speed < 0.0 { -HALF_LENGTH } else { HALF_LENGTH };
    let (fx, fy) = (x + js_cos(angle) * way, y + js_sin(angle) * way);
    let (ox, oy) = (was.x + js_cos(was.angle) * way, was.y + js_sin(was.angle) * way);
    if world.footing(fx, fy) - was.z > KERB {
        return false;
    }
    if let Some(f) = plane {
        for q in along(x, y, angle).iter() {
            let (mut px, mut py) = *q;
            if f.push_walker(&mut px, &mut py, HALF_WIDTH) {
                return false;
            }
        }
    }
    let deep = world.water_over(fx, fy);
    deep <= HAND || deep <= world.water_over(ox, oy)
}

// The handlebar and the lean of one that is told its way (stage.rs): at `speed` round a bend of so many radians a unit, right positive.
pub fn round_a_bend(speed: f64, bend: f64) -> (f64, f64) {
    let steer = (bend * WHEELBASE / tan_wheel(1.0, speed).max(1.0e-6)).max(-1.0).min(1.0);
    (steer, rise(speed.abs(), LEANS_FROM, LEANS_TO) * LEANS * atan2((speed * speed * bend) as f32, G as f32) as f64)
}

// One step of walker::STEP on, from what is pressed (ahead pedals, back brakes and then walks it back, aside steers, SPRINT pedals hard)
// and from the world, whose chunks round the bicycle have to be there. The second of the answer: it came off, at this speed.
pub fn ride_step(was: &BikeState, press: &Press, world: &World, plane: Option<&Flight>, near: &mut Vec<Obstacle>) -> (BikeState, Option<f64>) {
    let mut s = *was;
    let ahead = (press.ahead as i32) - 128;
    let aside = (press.aside as i32) - 128;
    let pedal = ahead > 0;
    let brake = ahead < 0;
    s.hard = pedal && press.held & feet::SPRINT != 0;
    s.pedals = pedal && s.speed >= 0.0;
    let (c, n) = (js_cos(s.angle), js_sin(s.angle));
    // the ground under the wheels
    let half = WHEELBASE * 0.5;
    let grade = ((world.footing(s.x + c * half, s.y + n * half) - world.footing(s.x - c * half, s.y - n * half)) / WHEELBASE).max(-0.5).min(0.5);
    let slope = G * grade / js_hypot(1.0, grade);
    let factor = ground_factor(world, s.x, s.y);
    let mut v = s.speed;
    let drag = ROLLING + AIR * v * v + (1.0 - factor) * SOFT;
    if pedal {
        if v < 0.0 {
            v = (v + BRAKE * DT).min(0.0);
        } else {
            let target = (if s.hard { HARD } else { CRUISE }) * factor / (1.0 + CLIMB * grade.max(0.0));
            if v < target {
                // (most of it at the start, so that it is off at once)
                let push = ACCEL * (if s.hard { ACCEL_HARD } else { 1.0 }) * (1.0 - 0.7 * v / target);
                v = (v + push * DT).min(target);
            } else {
                v = (v - (drag + slope) * DT).max(target);
            }
        }
    } else if brake {
        if v > 0.0 {
            v = (v - (BRAKE + drag) * DT).max(0.0);
        } else {
            v = (v - 1.5 * U * DT).max(-BACK);
        }
    } else if v > 0.0 {
        v = (v - (drag + slope) * DT).max(0.0);
        if v < REST && grade > ROLLS_AWAY {
            v = 0.0;
        }
    } else if v < 0.0 {
        v = (v + 3.0 * U * DT).min(0.0);
    } else if grade < ROLLS_AWAY {
        v = (-(slope + drag) * DT).max(0.0);
    }
    v = v.min(TOP);
    // the handlebar, the circle and the lean. The front wheel goes where it points and the rear one follows the frame: the rear wheel
    // rolls straight ahead, and the frame turns about it.
    let want = if aside > 0 { 1.0 } else if aside < 0 { -1.0 } else { 0.0 };
    let quick = if want * s.steer > 0.0 || s.steer == 0.0 { STEER_IN } else { STEER_OUT };
    s.steer += (want - s.steer).max(-quick * DT).min(quick * DT);
    let rate = v * tan_wheel(s.steer, v) / WHEELBASE;
    let upright = rise(v.abs(), LEANS_FROM, LEANS_TO) * LEANS * atan2((v * rate) as f32, G as f32) as f64;
    s.lean += (upright - s.lean) * LEAN_IN * DT;
    s.speed = v;
    let angle = wrap64(s.angle + rate * DT);
    let (hc, hn) = (js_cos(angle), js_sin(angle));
    let (mc, mn) = (js_cos(s.angle + rate * DT * 0.5), js_sin(s.angle + rate * DT * 0.5));
    let (nx, ny) = (s.x + mc * v * DT + (hc - c) * half, s.y + mn * v * DT + (hn - n) * half);
    let mut off = None;
    if v != 0.0 || angle != s.angle {
        world.obstacles_near(s.x, s.y, AROUND, near);
        let mut moved = *was;
        moved.speed = v;
        if way_is_free(world, plane, near, &moved, nx, ny, angle) {
            s.x = nx;
            s.y = ny;
            s.angle = angle;
        } else {
            // without the turn, straight on
            let (ax, ay) = (s.x + c * v * DT, s.y + n * v * DT);
            if angle != s.angle && v != 0.0 && way_is_free(world, plane, near, &moved, ax, ay, s.angle) {
                s.x = ax;
                s.y = ay;
            } else {
                if v.abs() >= STOPS_BELOW {
                    off = Some(v.abs());
                }
                s.speed = 0.0;
                s.lean = 0.0;
            }
        }
    }
    // up and down
    let ground = world.footing(s.x, s.y);
    if s.z - ground > LEDGE {
        s.vz -= G * DT;
        s.z += s.vz * DT;
    } else {
        s.z = ground;
    }
    if s.z <= ground {
        if s.vz < -COMES_OFF && off.is_none() {
            off = Some((-s.vz).max(s.speed.abs()));
            s.speed = 0.0;
        }
        s.z = ground;
        s.vz = 0.0;
    }
    s.spin = wrap64(s.spin + s.speed * DT / WHEEL_R);
    if s.pedals {
        s.crank = wrap64(s.crank + s.speed * DT / (WHEEL_R * GEAR));
    }
    (s, off)
}

// ---------------------------------------------------------------- the bicycles of a game

// A bicycle that stands, or lies, in a chunk.
#[derive(Clone, Copy)]
pub struct Bike {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub angle: f64,
    pub lean: f32,
    pub kind: u8,
    pub paint: u8,
    placed: i32, // Placed::n, or -1
    left: u32,   // for one the player left: its number (else 0)
}

impl Bike {
    pub fn lies(&self) -> bool {
        self.lean.abs() > 1.0
    }
}

struct Group {
    live: bool,
    cx: i32,
    cy: i32,
    placed: Vec<Placed>,
    bikes: Vec<Bike>,
    batch: Batch,
    far: Batch,
    stamp: u32,
    dirty: bool,
    stale: bool,
    mark: u64, // shared: World::fleet_mark as it was when the chunk was asked
}

#[derive(Clone, Copy)]
struct Taken {
    tag: u32,
    cx: i32,
    cy: i32,
    n: i32,
    at: (f64, f64), // where it stood
}

#[derive(Clone, Copy)]
struct LeftBike {
    tag: u32,
    id: u32,
    x: f64,
    y: f64,
    angle: f64,
    lean: f32,
    kind: u8,
    paint: u8,
    home: Option<Taken>, // the seed's one that it was; None: it was made (the console's)
    since: f64,          // of `clock`
}

// The one the player is on.
#[derive(Clone, Copy)]
pub struct Ridden {
    pub state: BikeState,
    before: BikeState, // a step earlier: the picture is between the two
    pub kind: u8,
    pub paint: u8,
}

// What survival needs to know of the rider.
#[derive(Clone, Copy)]
pub struct Riding {
    pub speed: f64,
    pub hard: bool,
}

pub struct BikeView {
    pub mesh: usize,
    pub bones: Vec<Mat4>,
    pub model: Mat4,
}

// The bicycle one rides in a shared world, between its last two steps (led.rs): `part` of the way from `was` to `now`.
#[derive(Clone, Copy)]
pub struct Saddle {
    pub id: u32,
    pub was: BikeState,
    pub now: BikeState,
    pub part: f64,
    pub kind: u8,
    pub paint: u8,
}

// One of the others' bicycles that rolls, as it is kept from frame to frame.
#[derive(Clone, Copy)]
struct Other {
    id: u32,
    x: f64,
    y: f64,
    spin: f64,  // how far its wheels have turned, radians,
    crank: f64, // and its cranks
    pace: f64,  // game units a second, either way,
    gains: f64, // and what it gains of them in a second, evened out
}

impl Other {
    // Are the cranks going round? As long as it goes forwards and does not slow down.
    fn pedals(&self, speed: f64) -> bool {
        speed > REST && self.gains > SLOWING
    }
}

// Is there a mesh that looks so?
pub(crate) fn drawn_as(looks: &[u8; 3]) -> bool {
    (looks[0] as usize) < KINDS && (looks[2] as usize) < PAINTS
}

pub struct Bikes {
    pub shared: bool, // the server has them: what stands where is fleet.rs's, what rolls convoy.rs's, and nothing here moves one
    under: u32,       // the record of the one that is shown as one's own there
    fleet: u32,       // World::fleet_version as the groups have it there
    others: Vec<Other>,
    meshes: Vec<SkinMesh>, // every kind in every paint, near and far
    groups: Vec<Group>,
    taken: Vec<Taken>,
    from: Option<Taken>, // the seed's one that the player is on
    clock: Clock,
    left: Vec<LeftBike>,
    pub ridden: Option<Ridden>,
    since: f64, // seconds since the last step
    pub steps: u64, // steps ridden (for the checks)
    tag: u32,
    edits_seen: u32,
    stamps: u32,
    next_left: u32,
    fell: f64,
    pub down: f32, // the rider is getting up, this many seconds more
    // what is heard once: how often the bell has rung and a rider has come off, and where the last one did
    pub rings: u32,
    pub spills: u32,
    pub spill_at: (f64, f64, f64),
    bell_held: bool, // its button was down a frame ago
    bell_wait: f32,
    bell_now: bool,  // it rang in this frame
    falls_left: bool, // the rider who is off stands on its right: it falls the other way, not on to him
    // the chase camera
    off: [f64; 3],
    follow_yaw: f32,
    look_yaw: f32,
    look_pitch: f32,
    idle: f32,
    freed: bool,
    pub cam_yaw: f32,
    pub cam_pitch: f32,
    rush: f32, // 0 to 1: how fast it goes, as the camera shows it
    near: Vec<Obstacle>,
}

fn wrap(a: f32) -> f32 {
    a - TWO_PI * ((a + PI) / TWO_PI).floor()
}

// The yaw of a figure or a camera that looks along the heading.
pub fn yaw_of(angle: f64) -> f32 {
    atan2(-(cos(angle as f32)), -(sin(angle as f32)))
}

fn model_matrix(x: f64, y: f64, z: f64, angle: f64, lean: f32, ox: f64, oy: f64) -> Mat4 {
    let t = Vec3::new(((x - ox) * 0.01) as f32, (z * 0.01) as f32, ((y - oy) * 0.01) as f32);
    Mat4::translation(t).mul(&Mat4::rotation_y(-(angle as f32))).mul(&Mat4::rotation_x(lean))
}

fn mesh_index(kind: u8, paint: u8, far: bool) -> usize {
    ((kind as usize) * PAINTS + (paint as usize)) * 2 + (far as usize)
}

// Adds a standing bicycle to a chunk's batch, in the chunk's coordinates.
fn bake(b: &mut Batch, m: &SkinMesh, c: &Bike, ox: f64, oy: f64) {
    let model = model_matrix(c.x, c.y, c.z, c.angle, c.lean, ox, oy);
    let base = b.positions.len() as u32;
    for i in 0..m.positions.len() {
        let p = m.positions[i] + bone_rest(m.bones[i] as usize);
        b.add_vertex(model.transform_point(p));
    }
    for t in 0..m.colors.len() {
        b.mat = m.mats[t];
        b.add_tri(base + m.indices[t * 3], base + m.indices[t * 3 + 1], base + m.indices[t * 3 + 2], m.colors[t]);
    }
}

// The obstacle of a bicycle.
pub(crate) fn bike_box(x: f64, y: f64, z: f64, angle: f64, lies: bool) -> Obstacle {
    let mut o = Obstacle::new(KIND_BIKE);
    o.x = x;
    o.y = y;
    o.ux = js_cos(angle);
    o.uy = js_sin(angle);
    o.hu = HALF_LENGTH;
    o.hv = HALF_WIDTH;
    o.z0 = z - 5.0;
    o.top = z + if lies { FLAT } else { HEIGHT };
    o
}

fn bike_obstacle(c: &Bike) -> Obstacle {
    bike_box(c.x, c.y, c.z, c.angle, c.lies())
}

// How far (px, py) is from the outline of a bicycle at (x, y) heading `angle`.
pub(crate) fn outline(x: f64, y: f64, angle: f64, px: f64, py: f64) -> f64 {
    let (ux, uy) = (js_cos(angle), js_sin(angle));
    let a = (((px - x) * ux + (py - y) * uy).abs() - HALF_LENGTH).max(0.0);
    let b = (((py - y) * ux - (px - x) * uy).abs() - HALF_WIDTH).max(0.0);
    js_hypot(a, b)
}

// May a walker stand at (x, y) beside a bicycle?
pub(crate) fn free_spot(world: &World, plane: Option<&Flight>, x: f64, y: f64, near: &mut Vec<Obstacle>) -> bool {
    let z = world.footing(x, y);
    if world.water_over(x, y) > HAND {
        return false;
    }
    let mut px = x;
    let mut py = y;
    if world.collide && world.collide_circle(&mut px, &mut py, BODY_RADIUS, z, near) {
        return false;
    }
    if let Some(f) = plane {
        if f.push_walker(&mut px, &mut py, BODY_RADIUS) {
            return false;
        }
    }
    true
}

// Where the rider stands who gets off a bicycle: beside it, the left first (`first` -1: the right), else past an end. The third of the
// answer: how far to the right of the bicycle that is.
pub(crate) fn exit_spot(world: &World, x: f64, y: f64, angle: f64, first: f64, plane: Option<&Flight>, near: &mut Vec<Obstacle>) -> Option<(f64, f64, f64)> {
    let car = CarState::at(x, y, angle);
    let out = HALF_WIDTH + BODY_RADIUS + 4.0;
    let end = HALF_LENGTH + BODY_RADIUS + 4.0;
    for p in [(0.0, -out), (0.0, out), (20.0, -out), (-20.0, -out), (20.0, out), (-20.0, out), (-end, 0.0), (end, 0.0)] {
        let q = cardrive::world_point(&car, p.0, p.1 * first);
        if free_spot(world, plane, q.0, q.1, near) {
            return Some((q.0, q.1, p.1 * first));
        }
    }
    None
}

// Is something solid where one would stand (a porch, a wall of a public building, a fence)? Other vehicles do not count: a parked car
// has been kept clear of already.
fn in_something(world: &World, p: &Placed, z: f64, near: &mut Vec<Obstacle>) -> bool {
    if !world.collide {
        return false;
    }
    world.obstacles_near(p.x, p.y, AROUND, near);
    world.felled_near(p.x, p.y, AROUND, near);
    near.iter().any(|o| o.kind != KIND_BIKE && o.kind != KIND_CAR && o.kind != KIND_LOG && !o.rooftop && o.blocks_at(z + 6.0) && overlaps(o, p.x, p.y, p.angle))
}

// The bicycles that stand in chunk (cx, cy): the one answer for the game and for a server. They are those of standing_bikes that nothing else
// built there stands in (a wall, a trunk, a fence, what a player has built). The world, of the game's seed, town layout and edits, must have the
// chunk built with its detail and the eight round it built, since something of theirs may reach over the edge; for the answer a game with full
// detail gives, those eight with their detail too. False, and `out` empty, while the chunk or one round it is not there. Cars need not be
// streamed: the parked ones that matter are worked out from the seed.
pub fn bikes_in(world: &mut World, cx: i32, cy: i32, out: &mut Vec<Placed>) -> bool {
    out.clear();
    if !Cars::ready(world, cx, cy) {
        return false;
    }
    let seed = world.seed;
    standing_bikes(&seed, &mut world.cache, cx, cy, out);
    let mut near: Vec<Obstacle> = Vec::new();
    out.retain(|p| !in_something(world, p, world.footing(p.x, p.y), &mut near));
    true
}

impl Bikes {
    pub fn new() -> Bikes {
        let mut meshes: Vec<SkinMesh> = Vec::new();
        for k in 0..KINDS {
            for p in 0..PAINTS {
                meshes.push(bike_mesh(k as u8, p as u8, false));
                meshes.push(bike_mesh(k as u8, p as u8, true));
            }
        }
        let mut groups: Vec<Group> = Vec::new();
        for _i in 0..(RING * RING) {
            groups.push(Group { live: false, cx: 0, cy: 0, placed: Vec::new(), bikes: Vec::new(), batch: Batch::new(), far: Batch::new(), stamp: 0, dirty: false, stale: false, mark: 0 });
        }
        Bikes { shared: false, under: 0, fleet: 0, others: Vec::new(), meshes: meshes, groups: groups, taken: Vec::new(), from: None, clock: Clock::new(), left: Vec::new(), ridden: None, since: 0.0, steps: 0, tag: 0, edits_seen: 0, stamps: 0, next_left: 0, fell: 0.0, down: 0.0, rings: 0, spills: 0, spill_at: (0.0, 0.0, 0.0), bell_held: false, bell_wait: 0.0, bell_now: false, falls_left: false, off: [0.0; 3], follow_yaw: 0.0, look_yaw: 0.0, look_pitch: 0.0, idle: 0.0, freed: false, cam_yaw: 0.0, cam_pitch: 0.0, rush: 0.0, near: Vec::new() }
    }

    // For Game::fingerprint.
    pub(crate) fn mix(&self, m: &mut Mix) {
        if let Some(r) = &self.ridden {
            let v = [r.state.x, r.state.y, r.state.z, r.state.angle, r.state.speed, r.state.steer];
            for i in 0..v.len() {
                m.long(v[i]);
            }
        }
        for g in self.groups.iter() {
            if g.live {
                for c in g.bikes.iter() {
                    m.long(c.x);
                    m.long(c.y);
                }
            }
        }
        m.int(self.taken.len() as i64);
        m.int(self.left.len() as i64);
    }

    fn slot(cx: i32, cy: i32) -> usize {
        let a = ((cx % RING) + RING) % RING;
        let b = ((cy % RING) + RING) % RING;
        (b * RING + a) as usize
    }

    fn group_at(&self, cx: i32, cy: i32) -> Option<usize> {
        let i = Bikes::slot(cx, cy);
        let g = &self.groups[i];
        if g.live && g.cx == cx && g.cy == cy {
            return Some(i);
        }
        None
    }

    // Every bicycle stands where the seed has it again.
    pub fn start_over(&mut self) {
        self.taken.clear();
        self.left.clear();
        self.ridden = None;
        self.down = 0.0;
        for i in 0..self.groups.len() {
            self.groups[i].live = false;
        }
    }

    // Another seed or town layout is another world; other edits touch some of its chunks.
    fn retag(&mut self, world: &World) {
        if world.edits_stamp != self.edits_seen {
            for i in 0..self.groups.len() {
                let x = (self.groups[i].cx as f64) * 1000.0;
                let y = (self.groups[i].cy as f64) * 1000.0;
                if self.groups[i].live && world.touched(self.edits_seen, [x, y, x + 1000.0, y + 1000.0]) {
                    self.groups[i].stale = true;
                }
            }
            self.edits_seen = world.edits_stamp;
        }
        let tag = (world.seed_idx as u32) * 2 + (world.organic as u32);
        if tag != self.tag {
            self.tag = tag;
            for i in 0..self.groups.len() {
                self.groups[i].live = false;
            }
        }
    }

    // As Cars::draws and Cars::left_ones: of each its place, heading, lean, kind and paint.
    pub fn draws(&self, cx: i32, cy: i32, ccx: i32, ccy: i32, radius: i32) -> bool {
        let r = CAR_RADIUS.min(radius);
        (cx - ccx).abs() <= r && (cy - ccy).abs() <= r && self.group_at(cx, cy).is_some()
    }

    pub fn left_ones(&self) -> Vec<(f64, f64, f64, f32, u8, u8)> {
        self.left.iter().filter(|l| l.tag == self.tag).map(|l| (l.x, l.y, l.angle, l.lean, l.kind, l.paint)).collect()
    }

    pub fn is_taken(&self, cx: i32, cy: i32, n: i32) -> bool {
        self.taken.iter().any(|t| t.tag == self.tag && t.cx == cx && t.cy == cy && t.n == n)
    }

    // The bicycles standing in the chunk of group i, and their triangles.
    fn rebuild(&mut self, i: usize, world: &World) {
        let cx = self.groups[i].cx;
        let cy = self.groups[i].cy;
        let mut bikes: Vec<Bike> = Vec::new();
        for k in 0..self.groups[i].placed.len() {
            let p = self.groups[i].placed[k];
            if !self.is_taken(cx, cy, p.n) {
                let z = world.footing(p.x, p.y);
                bikes.push(Bike { x: p.x, y: p.y, z: z, angle: p.angle, lean: p.lean, kind: p.kind, paint: p.paint, placed: p.n, left: 0 });
            }
        }
        for l in self.left.iter() {
            if l.tag == self.tag && chunk_of(l.x) == cx && chunk_of(l.y) == cy {
                bikes.push(Bike { x: l.x, y: l.y, z: world.footing(l.x, l.y), angle: l.angle, lean: l.lean, kind: l.kind, paint: l.paint, placed: -1, left: l.id });
            }
        }
        self.bake_group(i, bikes);
    }

    // The bicycles of group i are these: their triangles.
    fn bake_group(&mut self, i: usize, bikes: Vec<Bike>) {
        let ox = (self.groups[i].cx as f64) * 1000.0;
        let oy = (self.groups[i].cy as f64) * 1000.0;
        let mut b = Batch::new();
        let mut far = Batch::new();
        for c in bikes.iter() {
            bake(&mut b, &self.meshes[mesh_index(c.kind, c.paint, false)], c, ox, oy);
            bake(&mut far, &self.meshes[mesh_index(c.kind, c.paint, true)], c, ox, oy);
        }
        b.finish();
        far.finish();
        self.stamps = self.stamps.wrapping_add(1);
        let g = &mut self.groups[i];
        g.bikes = bikes;
        g.batch = b;
        g.far = far;
        g.stamp = self.stamps;
        g.dirty = true;
    }

    // The bicycles standing and lying in the chunk of group i in a shared world: what the server has there (World::fleet_in). A chunk
    // that is not there any more is asked again when it is.
    fn ask(&mut self, i: usize, world: &mut World) {
        let (cx, cy) = (self.groups[i].cx, self.groups[i].cy);
        if !Cars::ready(world, cx, cy) {
            self.groups[i].live = false;
            return;
        }
        let mut standing: Vec<Standing> = Vec::new();
        world.fleet_in(cx, cy, &mut standing);
        let mut bikes: Vec<Bike> = Vec::new();
        for s in standing.iter() {
            let t = &s.stand;
            if t.home.kind == BIKE && drawn_as(&[t.style, t.look, t.paint]) {
                let (x, y) = (f64::from_bits(t.x), f64::from_bits(t.y));
                bikes.push(Bike { x: x, y: y, z: world.footing(x, y), angle: f64::from_bits(t.angle), lean: s.lean, kind: t.style, paint: t.paint, placed: -1, left: s.id });
            }
        }
        self.groups[i].mark = world.fleet_mark(cx, cy);
        self.bake_group(i, bikes);
    }

    // When the server's records have changed, the chunks that they reach are asked again, at once.
    fn follow(&mut self, world: &mut World) {
        if world.fleet_version() == self.fleet {
            return;
        }
        self.fleet = world.fleet_version();
        for i in 0..self.groups.len() {
            if self.groups[i].live && world.fleet_mark(self.groups[i].cx, self.groups[i].cy) != self.groups[i].mark {
                self.ask(i, world);
            }
        }
    }

    // Puts group i's bicycles into its chunk's obstacle list where they are not there (a chunk built again has lost them). The cars of
    // cars.rs stay the last of the list.
    fn sync(&mut self, i: usize, world: &mut World) {
        if self.shared {
            return;
        }
        let g = &mut self.groups[i];
        if !g.live || (!g.dirty && g.bikes.len() == 0) {
            return;
        }
        let w = match world.get(g.cx, g.cy) {
            Some(w) => w,
            None => return,
        };
        let obs = &mut world.slots[w].obs;
        if !g.dirty && obs.iter().any(|o| o.kind == KIND_BIKE) {
            return;
        }
        let mut cars: Vec<Obstacle> = Vec::new();
        let mut keep = 0;
        for k in 0..obs.len() {
            if obs[k].kind == KIND_CAR {
                cars.push(obs[k]);
            } else if obs[k].kind != KIND_BIKE {
                obs[keep] = obs[k];
                keep += 1;
            }
        }
        obs.truncate(keep);
        for c in g.bikes.iter() {
            obs.push(bike_obstacle(c));
        }
        obs.extend_from_slice(&cars);
        g.dirty = false;
    }

    fn fill(&mut self, world: &mut World, cx: i32, cy: i32) {
        let i = Bikes::slot(cx, cy);
        {
            let g = &mut self.groups[i];
            g.live = true;
            g.stale = false;
            g.cx = cx;
            g.cy = cy;
            if !self.shared {
                bikes_in(world, cx, cy, &mut g.placed);
            }
        }
        if self.shared {
            self.ask(i, world);
        } else {
            self.rebuild(i, world);
        }
    }

    // Once a frame, after the world has streamed.
    pub fn stream(&mut self, world: &mut World, ccx: i32, ccy: i32) {
        self.retag(world);
        if self.shared {
            self.follow(world);
        }
        let rad = CAR_RADIUS.min(world.radius - 1);
        let mut filled = 0;
        for ring in 0..(rad + 1) {
            for dy in -ring..(ring + 1) {
                for dx in -ring..(ring + 1) {
                    if filled >= FILL_PER_FRAME || (dx.abs() != ring && dy.abs() != ring) {
                        continue;
                    }
                    let want = match self.group_at(ccx + dx, ccy + dy) {
                        Some(i) => self.groups[i].stale,
                        None => true,
                    };
                    if want && Cars::ready(world, ccx + dx, ccy + dy) {
                        self.fill(world, ccx + dx, ccy + dy);
                        filled += 1;
                    }
                }
            }
        }
        for i in 0..self.groups.len() {
            if self.groups[i].stale && ((self.groups[i].cx - ccx).abs() > rad || (self.groups[i].cy - ccy).abs() > rad) {
                self.groups[i].live = false;
                self.groups[i].stale = false;
            }
            self.sync(i, world);
        }
    }

    // ---------------------------------------------------------------- getting on and off

    pub fn riding(&self) -> bool {
        self.ridden.is_some()
    }

    // The nearest bicycle that F would take from `feet` (x, y, height), not one behind a wall: the distance to its outline, its group and its number there.
    pub fn in_reach(&self, world: &World, feet: [f64; 3]) -> Option<(f64, usize, usize)> {
        let (x, y) = (feet[0], feet[1]);
        let mut best: Option<(f64, usize, usize)> = None;
        let mut bd = 1.0e12;
        for dy in -1..2 {
            for dx in -1..2 {
                let i = match self.group_at(chunk_of(x) + dx, chunk_of(y) + dy) {
                    Some(i) => i,
                    None => continue,
                };
                for k in 0..self.groups[i].bikes.len() {
                    let c = &self.groups[i].bikes[k];
                    let d = outline(c.x, c.y, c.angle, x, y);
                    if d > ENTER_RANGE || d >= bd {
                        continue;
                    }
                    // (the wall is looked for on the way to the nearest place of its middle line)
                    let (ux, uy) = (js_cos(c.angle), js_sin(c.angle));
                    let to = ((x - c.x) * ux + (y - c.y) * uy).max(-HALF_LENGTH).min(HALF_LENGTH);
                    let arm = feet[2].max(c.z) + ARM;
                    if !world.walled([x, y, arm], [c.x + ux * to, c.y + uy * to, arm]) {
                        bd = d;
                        best = Some((d, i, k));
                    }
                }
            }
        }
        best
    }

    // Gets on bicycle k of group i; (camera, yaw) is the view as it is, which the chase camera eases from.
    pub fn board(&mut self, world: &mut World, i: usize, k: usize, yaw: f32, camera: (f64, f64, f64)) {
        if i >= self.groups.len() || k >= self.groups[i].bikes.len() {
            return;
        }
        let c = self.groups[i].bikes[k];
        let mut from = None;
        if c.placed >= 0 {
            let t = Taken { tag: self.tag, cx: self.groups[i].cx, cy: self.groups[i].cy, n: c.placed, at: (c.x, c.y) };
            self.taken.push(t);
            from = Some(t);
        } else {
            for n in 0..self.left.len() {
                if self.left[n].id == c.left {
                    from = self.left.swap_remove(n).home;
                    break;
                }
            }
        }
        self.rebuild(i, world);
        self.sync(i, world);
        self.put_ridden(world, c.x, c.y, c.angle, c.kind, c.paint);
        self.from = from;
        self.off = [camera.0 - c.x, camera.1 - c.y, camera.2 - (c.z + CAM_UP)];
        self.follow_yaw = yaw;
        self.cam_yaw = yaw;
    }

    // On a bicycle at a place (the checks).
    pub fn put_ridden(&mut self, world: &World, x: f64, y: f64, angle: f64, kind: u8, paint: u8) {
        self.retag(world);
        let state = BikeState::at(world, x, y, angle);
        self.from = None;
        self.ridden = Some(Ridden { state: state, before: state, kind: kind, paint: paint });
        self.since = 0.0;
        self.fell = 0.0;
        self.down = 0.0;
        self.off = [0.0; 3];
        self.follow_yaw = yaw_of(angle);
        self.cam_yaw = self.follow_yaw;
        self.cam_pitch = CAM_PITCH;
        self.look_yaw = 0.0;
        self.look_pitch = 0.0;
        self.idle = LOOK_HOLD;
    }

    // A bicycle left at a place: standing, or lying where one came off it.
    pub fn leave_at(&mut self, world: &mut World, x: f64, y: f64, angle: f64, lies: bool, kind: u8, paint: u8) {
        self.retag(world);
        self.next_left = self.next_left.wrapping_add(1);
        let lean = if !lies { ON_ITS_STAND } else if self.falls_left { -(LYING as f32) } else { LYING as f32 };
        self.falls_left = false;
        self.left.push(LeftBike { tag: self.tag, id: self.next_left, x: x, y: y, angle: angle, lean: lean, kind: kind, paint: paint, home: None, since: self.clock.now });
        if let Some(i) = self.group_at(chunk_of(x), chunk_of(y)) {
            self.rebuild(i, world);
            self.sync(i, world);
        }
    }

    // As Cars::go_home.
    pub fn go_home(&mut self, world: &mut World, dt: f32, px: f64, py: f64) {
        if self.shared || !self.clock.tick(dt) {
            return;
        }
        let mut n = 0;
        while n < self.left.len() {
            let l = self.left[n];
            let h = match l.home {
                Some(h) if l.tag == self.tag && h.tag == l.tag && self.clock.is_due(l.since) => h,
                _ => {
                    n += 1;
                    continue;
                }
            };
            let away = homing::apart((l.x, l.y), (px, py), homing::CLEAR) && homing::apart(h.at, (px, py), homing::CLEAR);
            if !away || self.left.iter().any(|o| o.tag == l.tag && o.id != l.id && !homing::apart((o.x, o.y), h.at, 2.0 * HALF_LENGTH)) {
                n += 1;
                continue;
            }
            self.left.remove(n);
            self.taken.retain(|t| !(t.tag == h.tag && t.cx == h.cx && t.cy == h.cy && t.n == h.n));
            for (cx, cy) in [(chunk_of(l.x), chunk_of(l.y)), (h.cx, h.cy)] {
                if let Some(i) = self.group_at(cx, cy) {
                    self.rebuild(i, world);
                    self.sync(i, world);
                }
            }
        }
    }

    // The player is off, the bicycle stays where it is.
    pub fn abandon(&mut self, world: &mut World, lies: bool) {
        if let Some(r) = self.ridden.take() {
            self.leave_at(world, r.state.x, r.state.y, r.state.angle, lies, r.kind, r.paint);
            let from = self.from.take();
            if let Some(l) = self.left.last_mut() {
                l.home = from;
            }
        }
    }

    // Where the rider stands who gets off: the left first, else (there is always somewhere) where it is.
    pub fn beside(&mut self, world: &World, plane: Option<&Flight>) -> (f64, f64) {
        let r = match &self.ridden {
            Some(r) => r.state,
            None => return (0.0, 0.0),
        };
        match exit_spot(world, r.x, r.y, r.angle, 1.0, plane, &mut self.near) {
            Some(q) => {
                self.falls_left = q.2 > 0.0;
                (q.0, q.1)
            }
            None => (r.x, r.y),
        }
    }

    // ---------------------------------------------------------------- riding

    // One frame in the saddle: as many whole steps as fit, with what is pressed now. `breath`: the rider can still pedal hard.
    pub fn ride(&mut self, world: &mut World, plane: Option<&Flight>, input: &Input, breath: bool) {
        let mut r = match self.ridden {
            Some(r) => r,
            None => return,
        };
        let press = press_of(input, breath);
        self.fell = 0.0;
        self.since = (self.since + input.dt as f64).min(5.0 * DT);
        // (a hair under, so that the frames' times, which are not exact, do not lose a step)
        while self.since >= DT - 1.0e-6 {
            self.since -= DT;
            self.steps += 1;
            world.stream(chunk_of(r.state.x), chunk_of(r.state.y), 1, 0);
            r.before = r.state;
            let (next, off) = ride_step(&r.state, &press, world, plane, &mut self.near);
            r.state = next;
            if let Some(v) = off {
                self.fell = v;
                break;
            }
        }
        self.ridden = Some(r);
    }

    // A frame in a shared world: the bicycle one rides is there, or (None) one rides none. It moves nothing, and the camera follows.
    // `eye`: the camera as it is and its heading, which the chase camera eases from when one has got on.
    pub fn show(&mut self, world: &World, on: Option<&Saddle>, eye: (f64, f64, f64, f32), input: &Input, mouse_sens: f32) {
        let s = match on {
            Some(s) if (s.kind as usize) < KINDS && (s.paint as usize) < PAINTS => s,
            _ => {
                self.ridden = None;
                self.under = 0;
                return;
            }
        };
        if self.ridden.is_none() || self.under != s.id {
            self.put_ridden(world, s.now.x, s.now.y, s.now.angle, s.kind, s.paint);
            self.under = s.id;
            self.off = [eye.0 - s.now.x, eye.1 - s.now.y, eye.2 - (s.now.z + CAM_UP)];
            self.follow_yaw = eye.3;
            self.cam_yaw = eye.3;
        }
        self.ridden = Some(Ridden { state: s.now, before: s.was, kind: s.kind, paint: s.paint });
        self.since = s.part * DT;
        self.chase(input, mouse_sens);
    }

    // Once a frame in a shared world, after `stream`: the others' bicycles that roll. Their wheels turn by the way they have gone, and
    // their cranks while they do not slow down. (The convoy is the one of the frame before: what is drawn is asked of it anew.)
    pub fn others(&mut self, _world: &World, convoy: &Convoy, dt: f32) {
        let mut next: Vec<Other> = Vec::new();
        for v in convoy.rolling.iter() {
            if v.kind != BIKE || !drawn_as(&v.looks) {
                continue;
            }
            let mut o = match self.others.iter().find(|o| o.id == v.id) {
                Some(o) => *o,
                None => Other { id: v.id, x: v.x, y: v.y, spin: 0.0, crank: 0.0, pace: v.speed.abs(), gains: 0.0 },
            };
            if dt > 0.0 {
                let along = (v.x - o.x) * js_cos(v.angle) + (v.y - o.y) * js_sin(v.angle);
                let pace = v.speed.abs();
                o.gains += ((pace - o.pace) / (dt as f64) - o.gains) * (5.0 * dt as f64).min(1.0);
                o.pace = pace;
                if along.abs() < STRIDE {
                    o.spin = wrap64(o.spin + along / WHEEL_R);
                    if o.pedals(v.speed) {
                        o.crank = wrap64(o.crank + along / (WHEEL_R * GEAR));
                    }
                }
            }
            o.x = v.x;
            o.y = v.y;
            next.push(o);
        }
        self.others = next;
    }

    // The record of the bicycle that is shown as one's own in a shared world: it is not one of the others.
    pub fn own(&self) -> Option<u32> {
        if self.shared && self.ridden.is_some() { Some(self.under) } else { None }
    }

    // The rider of one of the others' bicycles, as Character::ride draws him. None: not a bicycle.
    pub fn other_pedals(&self, v: &Rolling) -> Option<Pedals> {
        if v.kind != BIKE || !drawn_as(&v.looks) {
            return None;
        }
        let o = self.others.iter().find(|o| o.id == v.id);
        let crank = o.map_or(0.0, |o| o.crank);
        let pedals = o.map_or(false, |o| o.pedals(v.speed));
        Some(Pedals { x: v.x, y: v.y, z: v.z, angle: v.angle, lean: v.roll as f32, crank: crank as f32, turned: turned_by(v.steer, v.speed), hard: pedals && v.speed > (CRUISE + HARD) * 0.5, stands: v.speed.abs() < REST })
    }

    // Do the cranks of one of the others' go round (for what is heard of it)?
    pub fn other_pedalling(&self, v: &Rolling) -> bool {
        self.others.iter().find(|o| o.id == v.id).map_or(false, |o| o.pedals(v.speed))
    }

    // One of the others' as it is drawn, relative to the renderer's origin (ox, oy); `far`: with less to it. None: not a bicycle.
    pub fn other_view(&self, v: &Rolling, far: bool, ox: f64, oy: f64) -> Option<BikeView> {
        if v.kind != BIKE || !drawn_as(&v.looks) {
            return None;
        }
        let (spin, crank) = self.others.iter().find(|o| o.id == v.id).map_or((0.0, 0.0), |o| (o.spin, o.crank));
        let bones = crate::bikemodel::bones(turned_by(v.steer, v.speed), spin as f32, crank as f32);
        Some(BikeView { mesh: mesh_index(v.looks[0], v.looks[2], far), bones: bones, model: model_matrix(v.x, v.y, v.z, v.angle, v.roll as f32, ox, oy) })
    }

    // The bicycles that stand or lie where the server has a record of them, in the chunks that are drawn: the record, the place, and
    // whether it lies.
    pub fn standing_records(&self, ccx: i32, ccy: i32, radius: i32, out: &mut Vec<(u32, f64, f64, bool)>) {
        let r = CAR_RADIUS.min(radius);
        for g in self.groups.iter() {
            if !self.shared || !g.live || (g.cx - ccx).abs() > r || (g.cy - ccy).abs() > r {
                continue;
            }
            for c in g.bikes.iter() {
                if c.left != 0 {
                    out.push((c.left, c.x, c.y, c.lies()));
                }
            }
        }
    }

    // Once a frame, dt seconds after the last: the bell rings on a press of its button, from the saddle, when nothing else has the
    // buttons (`free`). Not part of the step: nothing of the ride goes by it.
    pub fn bell(&mut self, held: bool, free: bool, dt: f32) {
        self.bell_wait = (self.bell_wait - dt).max(0.0);
        self.bell_now = held && !self.bell_held && free && self.ridden.is_some() && self.bell_wait <= 0.0;
        if self.bell_now {
            self.rings = self.rings.wrapping_add(1);
            self.bell_wait = BELL_AGAIN - 0.001; // (a hair under, as the steps)
        }
        self.bell_held = held;
    }

    pub fn bell_now(&self) -> bool {
        self.bell_now
    }

    // The rider comes off: down for a moment, and it is heard. Call it while still on.
    pub fn spill(&mut self) {
        self.down = DOWN;
        self.spills = self.spills.wrapping_add(1);
        if let Some(r) = &self.ridden {
            self.spill_at = (r.state.x, r.state.y, r.state.z);
        }
    }

    // The speed at which the rider came off in this frame's steps, else 0.
    pub fn fell(&self) -> f64 {
        self.fell
    }

    // For survival: of the rider now.
    pub fn riding_now(&self) -> Option<Riding> {
        match &self.ridden {
            Some(r) => Some(Riding { speed: r.state.speed.abs(), hard: r.state.hard }),
            None => None,
        }
    }

    // The bicycle between its last two steps, as it is drawn and as the rider sits on it.
    pub fn shown(&self) -> Option<BikeState> {
        let r = match &self.ridden {
            Some(r) => r,
            None => return None,
        };
        let t = (self.since / DT).max(0.0).min(1.0);
        let (a, b) = (&r.before, &r.state);
        let mix = |a: f64, b: f64| a + (b - a) * t;
        let turn = |a: f64, b: f64| a + wrap64(b - a) * t;
        let mut s = r.state;
        s.x = mix(a.x, b.x);
        s.y = mix(a.y, b.y);
        s.z = mix(a.z, b.z);
        s.angle = turn(a.angle, b.angle);
        s.lean = mix(a.lean, b.lean);
        s.crank = turn(a.crank, b.crank);
        s.spin = turn(a.spin, b.spin);
        Some(s)
    }

    pub fn pedals(&self) -> Option<Pedals> {
        let s = self.shown()?;
        Some(Pedals { x: s.x, y: s.y, z: s.z, angle: s.angle, lean: s.lean as f32, crank: s.crank as f32, turned: turned(&s), hard: s.hard && s.pedals, stands: s.speed.abs() < REST })
    }

    // The chase camera: its heading eases after the bicycle's, the mouse looks round, and it comes back when the mouse rests.
    pub fn chase(&mut self, input: &Input, mouse_sens: f32) {
        let s = match self.shown() {
            Some(s) => s,
            None => return,
        };
        let dt = input.dt;
        self.follow_yaw = wrap(self.follow_yaw + wrap(yaw_of(s.angle) - self.follow_yaw) * (4.0 * dt).min(1.0));
        let dx = input.mouse_dx();
        let dy = input.mouse_dy();
        if input.buttons & BUTTON_LEFT != 0 {
            self.idle = 0.0;
        }
        if dx != 0 || dy != 0 {
            self.look_yaw = wrap(self.look_yaw - (dx as f32) * mouse_sens);
            self.look_pitch = clamp(self.look_pitch - (dy as f32) * mouse_sens, -0.8, SIGHT_UP - CAM_PITCH);
            self.idle = 0.0;
        } else {
            self.idle += dt;
            if self.idle > LOOK_HOLD && s.speed.abs() > 20.0 {
                let k = 1.0 - (2.0 * dt).min(1.0);
                self.look_yaw = self.look_yaw * k;
                self.look_pitch = self.look_pitch * k;
            }
        }
        if input.alt() {
            self.idle = 0.0;
            self.freed = true;
        } else if self.freed {
            self.look_yaw = eased_back(self.look_yaw, dt);
            self.look_pitch = eased_back(self.look_pitch, dt);
            self.freed = dx == 0 && dy == 0 && (self.look_yaw != 0.0 || self.look_pitch != 0.0);
        }
        self.cam_yaw = wrap(self.follow_yaw + self.look_yaw);
        self.cam_pitch = clamp(CAM_PITCH + self.look_pitch, -1.0, SIGHT_UP);
        let low = self.cam_pitch.min(CHASE_LOW);
        let far = CAM_BACK + CAM_FAST * self.rush as f64;
        let back = far * (cos(low) as f64);
        let want = [(sin(self.cam_yaw) as f64) * back, (cos(self.cam_yaw) as f64) * back, -far * (sin(low) as f64)];
        let k = (8.0 * dt).min(1.0) as f64;
        for i in 0..3 {
            self.off[i] += (want[i] - self.off[i]) * k;
        }
    }

    // Once a frame: the view widens with the speed, and is itself again soon after.
    pub fn hurry(&mut self, dt: f32) {
        let want = self.ridden.map_or(0.0, |r| rise(r.state.speed, RUSH_FROM, RUSH_TO)) as f32;
        self.rush += (want - self.rush) * (3.0 * dt).min(1.0);
        if want == 0.0 && self.rush < 0.002 {
            self.rush = 0.0;
        }
    }

    // The field of view is so many times as wide.
    pub fn wider(&self) -> f32 {
        1.0 + WIDER * self.rush
    }

    // The camera in game units (x, y, altitude), pulled in where a building is in the way and kept above the ground and water.
    pub fn camera(&mut self, world: &World) -> (f64, f64, f64) {
        let s = match self.shown() {
            Some(s) => s,
            None => return (0.0, 0.0, 0.0),
        };
        let pz = s.z + CAM_UP;
        let mut t = 1.0f64;
        if world.collide {
            for i in 1..13 {
                let f = (i as f64) / 12.0;
                if world.inside_building(s.x + self.off[0] * f, s.y + self.off[1] * f, pz + self.off[2] * f, &mut self.near) {
                    t = (((i - 1) as f64) / 12.0).max(0.25);
                    break;
                }
            }
        }
        let x = s.x + self.off[0] * t;
        let y = s.y + self.off[1] * t;
        let mut alt = pz + self.off[2] * t;
        let g = world.footing(x, y).max(world.water(x, y)) + 20.0;
        if alt < g {
            alt = g;
        }
        (x, y, alt)
    }

    // ---------------------------------------------------------------- drawing and reading

    pub fn far_mesh(&self, kind: u8, paint: u8) -> &SkinMesh {
        self.mesh(mesh_index(kind, paint, true))
    }

    pub fn mesh(&self, i: usize) -> &SkinMesh {
        &self.meshes[i]
    }

    // The ridden bicycle as it is drawn, relative to the renderer's origin (ox, oy).
    pub fn ridden_view(&self, ox: f64, oy: f64) -> Option<BikeView> {
        let s = self.shown()?;
        let r = self.ridden?;
        let bones = crate::bikemodel::bones(turned(&s), s.spin as f32, s.crank as f32);
        Some(BikeView { mesh: mesh_index(r.kind, r.paint, false), bones: bones, model: model_matrix(s.x, s.y, s.z, s.angle, s.lean as f32, ox, oy) })
    }

    pub fn group_count(&self) -> usize {
        self.groups.len()
    }

    // The standing bicycles of group i when its chunk is within `radius` chunks of (ccx, ccy): the chunk, a number that changes when
    // the batch does, and the batch in the chunk's coordinates.
    pub fn group(&self, i: usize, ccx: i32, ccy: i32, radius: i32) -> Option<(i32, i32, u32, &Batch)> {
        let g = &self.groups[i];
        let r = CAR_RADIUS.min(radius);
        if !g.live || g.bikes.len() == 0 || (g.cx - ccx).abs() > r || (g.cy - ccy).abs() > r {
            return None;
        }
        Some((g.cx, g.cy, g.stamp, &g.batch))
    }

    pub fn group_far(&self, i: usize) -> &Batch {
        &self.groups[i].far
    }

    // The bicycles of a chunk, for checks.
    pub fn standing(&self, cx: i32, cy: i32, out: &mut Vec<Bike>) {
        out.clear();
        if let Some(i) = self.group_at(cx, cy) {
            out.extend_from_slice(&self.groups[i].bikes);
        }
    }
}

// How far the handlebar is turned as it is drawn, radians: as the step has it, so that it goes where its front wheel points.
fn turned(s: &BikeState) -> f32 {
    turned_by(s.steer, s.speed)
}

// The front wheel's angle as it is drawn, radians: so much that one sees it steer (SHOWN). No part of the step.
pub fn turned_by(steer: f64, speed: f64) -> f32 {
    atan2((steer * tan_wheel(1.0, speed).max(SHOWN)) as f32, 1.0)
}

// What the keys say, as walker::Press has it.
pub fn press_of(input: &Input, breath: bool) -> Press {
    let mut ahead = 128;
    if input.up() {
        ahead += 127;
    }
    if input.down() {
        ahead -= 128;
    }
    let mut aside = 128;
    if input.right() {
        aside += 127;
    }
    if input.left() {
        aside -= 128;
    }
    let held = if breath && input.keys & KEY_THRUST != 0 { feet::SPRINT } else { 0 };
    Press { ahead: ahead as u8, aside: aside as u8, held: held, yaw: 0, pitch: 0 }
}
