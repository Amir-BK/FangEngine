// sounding - what makes a sound in the world this frame: the engine and tyres of the driven car, the player's aeroplane, the nearest of
// the others, in a shared world the nearest cars and bicycles that others roll and the nearest aircraft of others, the air, the weather (weather_sounds.rs), and what rings once (survive_sounds.rs: steps, shots, doors, voices). Data only: it reads the game and changes nothing, knows no synthesiser, and names patches (sounds/*.patch),
// presets and inputs by their words. Whoever plays it (worldvk's sound.rs) looks them up.
//
// Places are metres from the camera, in the renderer's axes (x east, y up, z south); `motion` is how fast the thing moves away from
// the camera, m/s, both taken from the simulations and never from two frames, so that a camera that jumps is not heard as a rush past.

use fang::math::Vec3;
use flightlib::model::CameraKind;
use worldgen::biome::{biome_at, DESERT, SWAMP};
use worldgen::clearings;
use worldgen::edits::chunk_of;
use worldgen::relief;

use crate::bikemodel;
use crate::boatmodel::{FERRY, MOTOR, ROW};
use crate::boats::Driven;
use crate::cars::heavy;
use crate::convoy::Rolling;
use crate::fleet::{BIKE as KIND_BIKE, CAR as KIND_CAR};
use crate::fleetair;
use crate::flight::GU;
use crate::flightshown;
use crate::game::Game;
use crate::obstacle::Obstacle;
use crate::survive_signal;
use crate::survive_sounds::{Bare, Once};
use crate::weather_sounds::{self, Ear};
use crate::world::World;

pub const NEAREST: usize = 3; // of the other aeroplanes, so many are heard,
const FAR: f64 = 2500.0; // and none beyond this many metres
const CAR_NEAR: f32 = 16.0; // within so many metres (the chase camera is 14 away) a car is as loud as its patch
const PLANE_NEAR: f32 = 22.0;
const OPEN: f32 = 18000.0; // Hz: nothing in between,
const CABIN: f32 = 2200.0; // the walls of a cabin,
const HOUSE: f32 = 850.0; // or those of a house,
const NEAR_WALLS: f32 = 30.0; // metres round the ear within which a wall is looked for
const HOUSE_KEEPS: f32 = 0.55; // which also take this share of the loudness

// The keys: which sound it is from frame to frame.
const CAR: u32 = 1;
const CAR_TYRES: u32 = 2;
const PLANE: u32 = 3;
const PLANE_TYRES: u32 = 4;
const AIR: u32 = 5; // and 6: one on each side
const BOAT: u32 = 7;
const OTHERS: u32 = 100;
const WATER: u32 = 0x2000_0000; // and the number of the river's piece
const RADIO: u32 = 11; // the radio tower's signal (weather_sounds.rs has 7 to 10)
const LONE: u32 = 12;  // the other aircraft, flying on with nobody in it
const CLOTH: u32 = 13; // the parachute over one's head
const BIKE: u32 = 14;  // the bicycle ridden, and its tyres
const BIKE_TYRES: u32 = 15;
const BIKE_NEAR: f32 = 5.0; // (its camera is 6 m off)
const ROLLING: u32 = 0x4000_0000; // and twice the record's number: the others' vehicles of a shared world, 1 more for the tyres
const ROLLING_FAR: f32 = 250.0; // metres: none of them is heard from farther off
const FLYING: u32 = 0x1000_0000; // and the record's number: the engines of others' aircraft in a shared world,
const SAILING: u32 = 0x0800_0000; // and the record's number: the engines of others' motor boats and ferries,
const SAILING_NEAREST: usize = 2; // so many of them
const FLYING_NEAREST: usize = 2; // so many of them, the nearest,
const FLYING_FAR: f32 = 3000.0; // heard half as far as they are seen (fleetair::TOLD_FROM)

#[derive(Clone)]
pub struct Emitter {
    pub key: u32,
    pub patch: &'static str,
    pub preset: &'static str,
    pub at: Vec3,
    pub motion: Vec3,
    pub near: f32, // metres
    pub gain: f32,
    pub reach: f32,        // metres: so loud that it carries as far as this (fangsynth's mix::carry); 0: like the rest
    pub passes: f32,       // Hz: the highest pitch that gets through what is between it and the ear
    pub side: Option<f32>, // Some: it has no place, only a side (-1 left, 1 right)
    pub once: Option<f32>, // Some: it is played once, and began so many seconds ago
    pub inputs: Vec<(&'static str, f32)>,
}

// What gives a sound back round a place, each 0 to 1: open country, woods, house walls, slopes, the walls of a room (fangsynth's land.rs has them in
// this order). Within a room only the room counts.
pub fn lie(world: &World, x: f64, y: f64, z: f64) -> [f32; 5] {
    if world.indoors(x, y, z) {
        return [0.0, 0.0, 0.0, 0.0, 1.0];
    }
    // trees: here and 40 m round
    let mut wood = 0.0f32;
    // slopes: how much higher the land is 600 m and 1200 m off, by eight ways
    let mut rise = 0.0f32;
    for i in 0..8 {
        let a = (i as f32) * 0.785398;
        let (c, s) = (fang::math::cos(a) as f64, fang::math::sin(a) as f64);
        let (tx, ty) = (x + c * 40.0 * GU, y + s * 40.0 * GU);
        let (cx, cy) = (chunk_of(tx), chunk_of(ty));
        let forest = world.slots.get(world.slot_of(cx, cy)).map_or(false, |c| c.live && c.cx == cx && c.cy == cy && c.forest);
        if biome_at(&world.seed, tx, ty) != DESERT && world.surface(tx, ty) > world.water(tx, ty) {
            wood += 0.125 * clearings::trees(&world.seed, forest, tx, ty) as f32;
        }
        for far in [600.0, 1200.0] {
            // (the seed's mountains: the ground itself is only there near by)
            let up = if world.seed.relief { relief::height(&world.seed, x + c * far * GU, y + s * far * GU) - relief::height(&world.seed, x, y) } else { 0.0 };
            rise += 0.0625 * unit((up / GU / (far * 0.12)) as f32);
        }
    }
    let town = unit((world.houses_within(x, y, 90.0 * GU) as f32) / 6.0);
    let hills = unit(rise * 2.2);
    let wood = unit(wood * 1.2) * (1.0 - 0.6 * town);
    [unit(1.0 - wood - town - 0.7 * hills), wood, town, hills, 0.0]
}

// What wheels stand on: (asphalt, sand, mud), each 0 or 1; all 0 is grass.
pub fn ground(world: &World, x: f64, y: f64) -> (f32, f32, f32) {
    let foot = world.footing(x, y);
    if foot < world.water(x, y) {
        return (0.0, 0.0, 1.0);
    }
    if foot > world.surface(x, y) {
        return (1.0, 0.0, 0.0); // a road, a runway or an apron stands a little above the ground
    }
    let b = biome_at(&world.seed, x, y);
    (0.0, if b == DESERT { 1.0 } else { 0.0 }, if b == SWAMP { 1.0 } else { 0.0 })
}

fn unit(v: f32) -> f32 {
    v.max(0.0).min(1.0)
}

// How loud an aircraft's engine is by its revolutions, of what it is when it runs: it comes and goes as it winds up and down.
fn catches(rpm: f32, rotor: bool) -> f32 {
    unit(rpm / if rotor { 250.0 } else { 500.0 })
}

fn tyres(key: u32, preset: &'static str, at: Vec3, motion: Vec3, near: f32, speed: f32, skid: f32, g: (f32, f32, f32), snow: f32) -> Emitter {
    let mut inputs = vec![("speed", speed), ("skid", skid), ("road", g.0), ("sand", g.1), ("mud", g.2)];
    if snow > 0.01 {
        inputs.push(("snow", snow));
    }
    Emitter { key: key, patch: "tyres", preset: preset, at: at, motion: motion, near: near, gain: 1.0, reach: 0.0, passes: OPEN, side: None, once: None, inputs: inputs }
}

const CRANK_METRES: f32 = 7.48; // the road one turn of a bicycle's cranks takes it (bikes.rs: wheels of 0.68 m, 3.5 turns)
const RIVERS: usize = 3; // the loudest pieces of the rivers about are heard,
const RIVER_FAR: f64 = 260.0; // within so many metres

// The running water (Seed::flow): the falls and pieces of river that are loudest here, each where it is nearest.
fn rivers(game: &Game, cam: (f64, f64, f64), passes: f32, gain: f32, out: &mut Vec<Emitter>) {
    if !game.world.seed.flow {
        return;
    }
    let net = match game.world.cache.network(&game.world.seed) {
        Some(n) => n,
        None => return,
    };
    let mut list: Vec<u32> = Vec::new();
    net.near((cam.0 / 1000.0).floor() as i32, (cam.1 / 1000.0).floor() as i32, RIVER_FAR * GU, &mut list);
    let mut best: Vec<(f32, Emitter)> = Vec::new();
    for k in list {
        let g = &net.segs[k as usize];
        if g.lake {
            continue;
        }
        let l = g.long();
        let (dx, dy) = ((g.b[0] - g.a[0]) / l, (g.b[1] - g.a[1]) / l);
        let (x, y, z, near, rapid, fall);
        if g.lip > 0.0 {
            let (p, _) = g.brink();
            let half = g.brink_half();
            let s = ((cam.1 - p[1]) * dx - (cam.0 - p[0]) * dy).max(-half).min(half);
            x = p[0] - dy * s;
            y = p[1] + dx * s;
            z = g.ld;
            fall = ((g.lc - g.ld) / 200.0).min(1.0) as f32;
            rapid = 0.6;
            near = 4.0 + 5.0 * fall;
        } else {
            let t = (((cam.0 - g.a[0]) * dx + (cam.1 - g.a[1]) * dy) / l).max(0.0).min(1.0);
            x = g.a[0] + dx * l * t;
            y = g.a[1] + dy * l * t;
            z = g.level(t);
            fall = 0.0;
            rapid = unit(((g.la - g.lb) / l) as f32 * 6.0);
            near = 1.5 + 3.5 * rapid;
        }
        let at = Vec3::new(((x - cam.0) / GU) as f32, ((z - cam.2) / GU) as f32, ((y - cam.1) / GU) as f32);
        let far = at.length();
        let edge = unit((1.0 - far / RIVER_FAR as f32) * 4.0); // no edge at the end of the range
        let loud = (0.12 + 0.5 * rapid + 1.2 * fall) * near / far.max(near) * edge;
        if loud < 0.004 {
            continue;
        }
        let wide = unit((g.ha / 300.0) as f32);
        let e = Emitter { key: WATER | k, patch: "river", preset: "open", at: at, motion: Vec3::ZERO, near: near, gain: 0.8 * gain * edge, reach: 0.0, passes: passes, side: None, once: None, inputs: vec![("rapid", rapid), ("fall", fall), ("wide", wide)] };
        let mut i = 0;
        while i < best.len() && best[i].0 >= loud {
            i += 1;
        }
        best.insert(i, (loud, e));
        best.truncate(RIVERS);
    }
    for b in best {
        out.push(b.1);
    }
}

// Once a frame, dt seconds after the last: `once` is what rings from frame to frame.
pub fn sounds(game: &Game, once: &mut Once, dt: f32, out: &mut Vec<Emitter>) {
    out.clear();
    let cam = (game.cam.x, game.cam.y, game.cam.alt);
    let from_camera = |x: f64, y: f64, h: f64| -> Vec3 { Vec3::new(((x - cam.0) / GU) as f32, ((h - cam.2) / GU) as f32, ((y - cam.1) / GU) as f32) };
    let mut ear = Vec3::ZERO; // how fast the camera moves with what it follows, m/s
    let mut rush = 0.0; // how fast the air goes past it
    let mut passes = OPEN;
    let snow_cover = game.skies.as_ref().map_or(0.0, |s| s.cover as f32);

    if let Some(cars) = &game.cars {
        if let Some(d) = &cars.driven {
            let s = &d.state;
            let speed = (s.speed / GU) as f32;
            let a = s.angle as f32;
            ear = Vec3::new(fang::math::cos(a) * speed, 0.0, fang::math::sin(a) * speed);
            rush = speed.abs();
            let at = from_camera(s.x, s.y, d.z + 15.0);
            let preset = if heavy(d.style) { "pickup" } else { "car" };
            let t = &d.train;
            out.push(Emitter { key: CAR, patch: "motor", preset: preset, at: at, motion: Vec3::ZERO, near: CAR_NEAR, gain: 0.8, reach: 0.0, passes: OPEN, side: None, once: None, inputs: vec![("rpm", t.rpm), ("load", t.load), ("pop", t.pop)] });
            out.push(tyres(CAR_TYRES, preset, at, Vec3::ZERO, CAR_NEAR, speed.abs(), t.skid, ground(&game.world, s.x, s.y), snow_cover));
        }
    }

    // the outboard of a motor boat (the oars ring once a stroke: survive_sounds.rs)
    if let Some(boats) = &game.boats {
        if let Some(d) = &boats.driven {
            let s = &d.state;
            let speed = (s.speed() / GU) as f32;
            let a = s.angle as f32;
            ear = Vec3::new(fang::math::cos(a), 0.0, fang::math::sin(a)) * ((s.ahead() / GU) as f32);
            rush = speed;
            if d.kind == FERRY {
                // a big engine turning slowly, under the deck
                let at = from_camera(s.x, s.y, d.pose.z + 10.0);
                let load = s.engine.abs() as f32;
                out.push(Emitter { key: BOAT, patch: "motor", preset: "ferry", at: at, motion: Vec3::ZERO, near: CAR_NEAR, gain: 0.9, reach: 0.0, passes: OPEN, side: None, once: None, inputs: vec![("rpm", 500.0 + 1100.0 * load), ("load", load), ("pop", 0.0)] });
            } else if d.kind == MOTOR {
                let at = from_camera(s.x, s.y, d.pose.z + 15.0);
                let load = s.engine.abs() as f32;
                out.push(Emitter { key: BOAT, patch: "motor", preset: "outboard", at: at, motion: Vec3::ZERO, near: CAR_NEAR, gain: 0.8, reach: 0.0, passes: OPEN, side: None, once: None, inputs: vec![("rpm", 900.0 + 4300.0 * load), ("load", load), ("pop", 0.0)] });
            }
        }
    }

    sailing(game, &from_camera, ear, passes, out);

    // the bicycle ridden: the freewheel or the chain, and thin tyres
    if let Some(b) = &game.bikes {
        if let (Some(s), Some(r)) = (b.shown(), b.ridden) {
            let speed = (s.speed / GU) as f32;
            let a = s.angle as f32;
            ear = Vec3::new(fang::math::cos(a) * speed, 0.0, fang::math::sin(a) * speed);
            rush = speed.abs();
            let at = from_camera(s.x, s.y, s.z + 15.0);
            let pedal = if s.pedals { speed.abs() / CRANK_METRES } else { 0.0 };
            let kind = if r.kind == bikemodel::RUSTY { "rusty" } else { "ride" };
            out.push(Emitter { key: BIKE, patch: "bicycle", preset: kind, at: at, motion: Vec3::ZERO, near: BIKE_NEAR, gain: 1.0, reach: 0.0, passes: OPEN, side: None, once: None, inputs: vec![("speed", speed.max(0.0)), ("pedal", pedal)] });
            out.push(tyres(BIKE_TYRES, "bicycle", at, Vec3::ZERO, BIKE_NEAR, speed.abs(), 0.0, ground(&game.world, s.x, s.y), snow_cover));
        }
    }

    if let Some(f) = &game.flight {
        let p = &f.plane;
        if f.aboard {
            // the camera flies along, but for the one that stands and watches
            if f.cam_kind != CameraKind::FlyBy {
                ear = p.vel;
                rush = (p.vel - p.wind).length();
            }
            if f.cam_kind == CameraKind::Cockpit {
                passes = CABIN;
            }
        }
        // what was jumped out of is heard until it is down, and what was left standing until it has run down, also when the other one has been
        // boarded since
        let other = &f.other;
        if f.placed && other.plane.rpm > 0.0 && !other.plane.crashed() {
            let q = &other.plane;
            let at = from_camera((other.origin.0 + q.pos.x as f64) * GU, (other.origin.1 + q.pos.z as f64) * GU, (q.pos.y as f64) * GU);
            out.push(Emitter { key: LONE, patch: "motor", preset: "aeroplane", at: at, motion: q.vel - ear, near: PLANE_NEAR, gain: 0.9 * catches(q.rpm, other.rotor), reach: 0.0, passes: passes, side: None, once: None, inputs: vec![("rpm", q.rpm), ("load", q.power), ("pop", 0.0)] });
        }
        if f.placed && !p.crashed() && (p.rpm > 0.0 || !f.settled) {
            let q = f.pos_game();
            let at = from_camera(q.0, q.1, q.2);
            let motion = p.vel - ear;
            let gain = if passes < OPEN { 0.7 } else { 0.9 } * catches(p.rpm, f.rotor);
            if p.rpm > 0.0 {
                out.push(Emitter { key: PLANE, patch: "motor", preset: "aeroplane", at: at, motion: motion, near: PLANE_NEAR, gain: gain, reach: 0.0, passes: passes, side: None, once: None, inputs: vec![("rpm", p.rpm), ("load", p.power), ("pop", 0.0)] });
            }
            if p.wheel_load[0] + p.wheel_load[1] + p.wheel_load[2] > 500.0 {
                let along = (p.vel.x * p.vel.x + p.vel.z * p.vel.z).sqrt();
                let mut e = tyres(PLANE_TYRES, "aeroplane", at, motion, PLANE_NEAR, along, 0.0, ground(&game.world, q.0, q.1), snow_cover);
                e.passes = passes;
                out.push(e);
            }
        }
    }

    // the aeroplane of a round (airdrop.rs), whose passengers' camera flies along
    if let Some((q, v)) = game.carrier_heard() {
        if game.carried().is_some() {
            ear = v;
            rush = v.length();
        }
        let at = from_camera(q[0], q[1], q[2]);
        out.push(Emitter { key: LONE, patch: "motor", preset: "aeroplane", at: at, motion: v - ear, near: PLANE_NEAR, gain: 0.9, reach: 0.0, passes: passes, side: None, once: None, inputs: vec![("rpm", 2000.0), ("load", 0.6), ("pop", 0.0)] });
    }

    // out in the air: the wind in the ears by the speed through it, much less under a canopy, and the canopy's cloth
    if let Some((rushing, flap, speed, moving)) = game.air_sound() {
        ear = moving;
        rush = rushing;
        out.push(Emitter { key: CLOTH, patch: "flutter", preset: "canopy", at: Vec3::ZERO, motion: Vec3::ZERO, near: 1.0, gain: 0.8, reach: 0.0, passes: OPEN, side: Some(0.0), once: None, inputs: vec![("flap", flap), ("speed", speed)] });
    }

    if let Some(t) = &game.traffic {
        // the nearest few, by distance
        let mut near: Vec<(f64, usize)> = Vec::new();
        for i in 0..t.count() {
            let s = t.sounding(i);
            if s.rpm <= 0.0 {
                continue;
            }
            let v = from_camera(s.x * GU, s.y * GU, s.z * GU);
            let d = v.length() as f64;
            if d > FAR {
                continue;
            }
            let mut k = 0;
            while k < near.len() && near[k].0 <= d {
                k += 1;
            }
            near.insert(k, (d, i));
            near.truncate(NEAREST);
        }
        for n in &near {
            let s = t.sounding(n.1);
            let gain = 0.9 * unit((1.0 - n.0 / FAR) as f32 * 4.0); // no edge at the end of the range
            let at = from_camera(s.x * GU, s.y * GU, s.z * GU);
            out.push(Emitter { key: OTHERS + n.1 as u32, patch: "motor", preset: "aeroplane", at: at, motion: s.vel - ear, near: PLANE_NEAR, gain: gain, reach: 0.0, passes: passes, side: None, once: None, inputs: vec![("rpm", s.rpm), ("load", unit((s.rpm - 700.0) / 1500.0)), ("pop", 0.0)] });
        }
    }

    // the air: more wind higher up, leaves only near the ground and not in a desert
    let over = ((cam.2 - game.world.footing(cam.0, cam.1).max(game.world.water(cam.0, cam.1))) / GU).max(0.0) as f32;
    let dry = biome_at(&game.world.seed, cam.0, cam.1) == DESERT;
    let mut breeze = 0.22 + 0.45 * unit(over / 300.0);
    let mut leaves = (if dry { 0.1 } else { 0.7 }) * unit(1.0 - over / 45.0);
    if game.dive.is_some() {
        // one goes with the air: what is heard is the rush through it
        breeze *= 0.3;
        leaves = 0.0;
    }
    let indoors = game.char_mode && !game.aboard() && !game.driving() && !game.boating() && game.world.indoors(game.ch.x, game.ch.y, game.ch.z);
    let shelter = if indoors { 1.0 } else if passes < OPEN { 0.75 } else { 0.0 };
    for i in 0..2 {
        let side = if i == 0 { -0.75 } else { 0.75 };
        out.push(Emitter { key: AIR + i, patch: "wind", preset: "open", at: Vec3::ZERO, motion: Vec3::ZERO, near: 1.0, gain: 0.7, reach: 0.0, passes: OPEN, side: Some(side), once: None, inputs: vec![("breeze", breeze), ("leaves", leaves), ("rush", rush), ("shelter", shelter)] });
    }

    if let Some(s) = &game.skies {
        let cabin = if game.driving() || passes < OPEN { 1.0 } else { 0.0 };
        let ear = Ear { house: if indoors { 1.0 } else { 0.0 }, cabin: cabin, over: over, high: (cam.2 / GU) as f32, leaves: leaves };
        weather_sounds::sounds(s, &ear, dt, out);
    }

    let (walls, keeps) = if indoors { (HOUSE, HOUSE_KEEPS) } else { (passes, 1.0) };
    rolling(game, &from_camera, ear, walls, keeps, out);
    flying(game, &from_camera, ear, walls, keeps, out);
    rivers(game, cam, walls, keeps, out);
    crate::survive_sounds::fires(game, &from_camera, indoors, passes, HOUSE, HOUSE_KEEPS, out);
    radio(game, &from_camera, out);

    // what rings; from the other side of a house wall it is dull and faint, but not through an open door or a window
    once.step(game, dt);
    let mut scratch: Vec<Obstacle> = Vec::new();
    std::mem::swap(&mut scratch, &mut once.scratch);
    let head = [game.ch.x, game.ch.y, game.ch.z + 50.0];
    once.bare.clear();
    for r in &once.rings {
        if r.age < 0.0 {
            continue;
        }
        let at = from_camera(r.x, r.y, r.z);
        let far = at.length();
        // (from far off only what is round the ear is asked for; whoever shoots in a house far away is heard through its walls)
        let share = if far > NEAR_WALLS { (NEAR_WALLS / far) as f64 } else { 1.0 };
        let to = [head[0] + (r.x - head[0]) * share, head[1] + (r.y - head[1]) * share, (head[2] + (r.z - head[2]) * share).max(game.ch.z + 5.0)];
        let through = match r.inside {
            Some(inside) => inside != indoors && ((inside && share < 1.0) || game.world.sight_blocked(head, to, &mut scratch).is_some()),
            None => false,
        };
        let gain = if through { r.gain * HOUSE_KEEPS } else { r.gain };
        // (whoever shoots in a house far off, or has a hand on the door, is as above)
        if r.inside == Some(false) || (r.inside == Some(true) && share >= 1.0) {
            once.bare.push(Bare { key: r.key, to: to, share: share as f32, gain: r.gain, passes: passes });
        }
        out.push(Emitter { key: r.key, patch: r.patch, preset: r.preset, at: at, motion: Vec3::ZERO, near: r.near, gain: gain, reach: r.reach, passes: if through { HOUSE } else { passes }, side: None, once: Some(r.age), inputs: r.inputs.clone() });
    }
    once.scratch = scratch;
}

// In a shared world, the nearest three of the cars and bicycles that others roll: a car's engine as its keeper's drivetrain has it
// (cars.rs), its tyres, a bicycle's freewheel or chain, and theirs. `ear`: how fast the camera moves, so that one that goes by is heard to.
fn rolling<F: Fn(f64, f64, f64) -> Vec3>(game: &Game, from_camera: &F, ear: Vec3, passes: f32, keeps: f32, out: &mut Vec<Emitter>) {
    let led = match &game.led {
        Some(l) => l,
        None => return,
    };
    let own_car = game.cars.as_ref().and_then(|c| c.own());
    let own_bike = game.bikes.as_ref().and_then(|b| b.own());
    let mut near: Vec<(f32, &Rolling)> = Vec::new();
    for v in led.convoy.rolling.iter() {
        let another = (v.kind == KIND_CAR && own_car != Some(v.id)) || (v.kind == KIND_BIKE && own_bike != Some(v.id));
        let far = from_camera(v.x, v.y, v.z).length();
        if !another || far > ROLLING_FAR {
            continue;
        }
        let mut k = 0;
        while k < near.len() && near[k].0 <= far {
            k += 1;
        }
        near.insert(k, (far, v));
        near.truncate(NEAREST);
    }
    for &(far, v) in near.iter() {
        let speed = (v.speed / GU) as f32;
        let a = v.angle as f32;
        let motion = Vec3::new(fang::math::cos(a) * speed, 0.0, fang::math::sin(a) * speed) - ear;
        let gain = keeps * unit((1.0 - far / ROLLING_FAR) * 4.0); // no edge at the end of the range
        let key = ROLLING | ((v.id & 0x0fff_ffff) << 1);
        let at = from_camera(v.x, v.y, v.z + 15.0);
        let g = ground(&game.world, v.x, v.y);
        let snow_cover = game.skies.as_ref().map_or(0.0, |s| s.cover as f32);
        if v.kind == KIND_CAR {
            let preset = if heavy(v.looks[0]) { "pickup" } else { "car" };
            if let Some(t) = game.cars.as_ref().and_then(|c| c.other_train(v.id)) {
                out.push(Emitter { key: key, patch: "motor", preset: preset, at: at, motion: motion, near: CAR_NEAR, gain: 0.8 * gain, reach: 0.0, passes: passes, side: None, once: None, inputs: vec![("rpm", t.rpm), ("load", t.load), ("pop", t.pop)] });
                let mut e = tyres(key + 1, preset, at, motion, CAR_NEAR, speed.abs(), t.skid, g, snow_cover);
                e.gain = gain;
                e.passes = passes;
                out.push(e);
            }
        } else {
            let pedals = game.bikes.as_ref().map_or(false, |b| b.other_pedalling(v));
            let pedal = if pedals { speed.abs() / CRANK_METRES } else { 0.0 };
            let kind = if v.looks[0] == bikemodel::RUSTY { "rusty" } else { "ride" };
            out.push(Emitter { key: key, patch: "bicycle", preset: kind, at: at, motion: motion, near: BIKE_NEAR, gain: gain, reach: 0.0, passes: passes, side: None, once: None, inputs: vec![("speed", speed.max(0.0)), ("pedal", pedal)] });
            let mut e = tyres(key + 1, "bicycle", at, motion, BIKE_NEAR, speed.abs(), 0.0, g, snow_cover);
            e.gain = gain;
            e.passes = passes;
            out.push(e);
        }
    }
}

// In a shared world, the engines of the nearest two motor boats and ferries that others have under way (their oars ring once a stroke:
// survive_sounds.rs), as one's own sounds.
fn sailing<F: Fn(f64, f64, f64) -> Vec3>(game: &Game, from_camera: &F, ear: Vec3, passes: f32, out: &mut Vec<Emitter>) {
    let boats = match &game.boats {
        Some(b) => b,
        None => return,
    };
    let mut near: Vec<(f32, u32, Driven)> = Vec::new();
    for (id, d) in boats.sailing() {
        let far = from_camera(d.state.x, d.state.y, d.pose.z).length();
        if d.kind == ROW || far > ROLLING_FAR {
            continue;
        }
        let mut k = 0;
        while k < near.len() && near[k].0 <= far {
            k += 1;
        }
        near.insert(k, (far, id, d));
        near.truncate(SAILING_NEAREST);
    }
    for (far, id, d) in near {
        let s = &d.state;
        let motion = Vec3::new(fang::math::cos(s.angle as f32), 0.0, fang::math::sin(s.angle as f32)) * ((s.ahead() / GU) as f32) - ear;
        let gain = unit((1.0 - far / ROLLING_FAR) * 4.0);
        let load = s.engine.abs() as f32;
        let (preset, rpm, up, loud) = if d.kind == FERRY { ("ferry", 500.0 + 1100.0 * load, 10.0, 0.9) } else { ("outboard", 900.0 + 4300.0 * load, 15.0, 0.8) };
        out.push(Emitter { key: SAILING | (id & 0x00ff_ffff), patch: "motor", preset: preset, at: from_camera(s.x, s.y, d.pose.z + up), motion: motion, near: CAR_NEAR, gain: loud * gain, reach: 0.0, passes: passes, side: None, once: None, inputs: vec![("rpm", rpm), ("load", load), ("pop", 0.0)] });
    }
}

// In a shared world, the engines of the nearest two aircraft that others have, in the air or on the ground.
fn flying<F: Fn(f64, f64, f64) -> Vec3>(game: &Game, from_camera: &F, ear: Vec3, passes: f32, keeps: f32, out: &mut Vec<Emitter>) {
    let led = match &game.led {
        Some(l) => l,
        None => return,
    };
    let own = match (led.convoy.mine, &game.flight) {
        (Some(m), Some(f)) if f.aboard => m.id,
        _ => 0,
    };
    let mut near: Vec<(f32, &Rolling)> = Vec::new();
    for v in led.convoy.rolling.iter() {
        let far = from_camera(v.x, v.y, v.z).length();
        if !fleetair::is_aircraft(v.kind) || v.id == own || v.steer <= 0.0 || far > FLYING_FAR {
            continue;
        }
        let mut k = 0;
        while k < near.len() && near[k].0 <= far {
            k += 1;
        }
        near.insert(k, (far, v));
        near.truncate(FLYING_NEAREST);
    }
    for &(far, v) in near.iter() {
        let speed = (v.speed / GU) as f32;
        let a = v.angle as f32;
        let motion = Vec3::new(fang::math::cos(a) * speed, 0.0, fang::math::sin(a) * speed) - ear;
        let rotor = v.kind == fleetair::HELICOPTER;
        let turns = v.steer as f32 * flightshown::full_rpm(rotor);
        let gain = 0.9 * keeps * unit((1.0 - far / FLYING_FAR) * 4.0) * catches(turns, rotor); // no edge at the end of the range
        out.push(Emitter { key: FLYING | (v.id & 0x0fff_ffff), patch: "motor", preset: "aeroplane", at: from_camera(v.x, v.y, v.z), motion: motion, near: PLANE_NEAR, gain: gain, reach: 0.0, passes: passes, side: None, once: None, inputs: vec![("rpm", turns), ("load", v.steer as f32), ("pop", 0.0)] });
    }
}

// The radio tower's signal (survive_signal.rs): from the car's radio, which has no place, or from the tower and the hall.
fn radio<F: Fn(f64, f64, f64) -> Vec3>(game: &Game, from_camera: &F, out: &mut Vec<Emitter>) {
    let s = match &game.survival {
        Some(s) => &s.signal,
        None => return,
    };
    if s.source == survive_signal::SILENT || game.survival.as_ref().map(|v| v.dead).unwrap_or(false) {
        return;
    }
    let car = s.source == survive_signal::CAR_RADIO;
    let on = |b: bool| -> f32 { if b { 1.0 } else { 0.0 } };
    let inputs = vec![("buzz", on(s.buzzing())), ("key", on(s.keyed())), ("other", on(s.other_sender())), ("clear", s.quality as f32), ("static", on(car)), ("full", on(s.full()))];
    let (mut at, mut near, mut gain, mut side) = (Vec3::ZERO, 1.0, 0.45, Some(0.0));
    if let Some(station) = &s.station {
        if !car {
            side = None;
            if s.in_hall {
                at = from_camera(station.switch.0, station.switch.1, station.switch.2);
                near = 7.0;
                gain = 0.5;
            } else {
                // from the hut under its middle; it fades out at the edge of where it is heard
                let (x, y, z) = station.tower;
                at = from_camera(x, y, z + 100.0);
                near = if s.full() { 60.0 } else { 30.0 };
                let far = ((game.ch.x - x) * (game.ch.x - x) + (game.ch.y - y) * (game.ch.y - y)).sqrt();
                gain = 0.55 * unit(((s.carries() - far) / 300.0) as f32);
            }
        }
    }
    out.push(Emitter { key: RADIO, patch: "radio", preset: if car { "car" } else { "place" }, at: at, motion: Vec3::ZERO, near: near, gain: gain, reach: 0.0, passes: OPEN, side: side, once: None, inputs: inputs });
}
