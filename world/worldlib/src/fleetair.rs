// fleetair - what fleet.rs asks about aircraft and about somebody under a parachute, in a world that several play in (docs/design/vehicles.md,
// "Aircraft, jumps and parachutes"). Server and clients call the same code. The steps are ride.rs's (fly_on, dive); which aircraft there are, how one
// gets in and out, where one lands and what a crash is go by the rules of the game for one (flight.rs, skydive.rs, Game::touch_down).
//
// An aircraft's angle is the way of its nose in the x, y plane, as a car's; the flight model's heading is a quarter turn more.

use fang::math::{Vec3, PI};
use flightlib::helicopter::SKID;
use flightlib::model::{rest_pose, Plane};
use worldgen::airfield::Airfield;
use worldgen::organic_rng::{js_cos, js_sin};

use crate::bikes;
use crate::fleet::{figure, standing, Rolled};
use crate::flight::{self, GU};
use crate::housewalk::STEP_UP;
use crate::obstacle::{Obstacle, KIND_PLANE};
use crate::parkedcars::atan2_fine;
use crate::ride::{self, Aircraft, DiveRide, Flown};
use crate::skydive::{self, Dive, Landed};
use crate::survive_build;
use crate::walker::{self, Feet, Press};
use crate::world::World;

pub const PLANE: u8 = 3; // (2 is kept for boats)
pub const HELICOPTER: u8 = 4;
pub const DIVER: u8 = 5; // somebody in the air: a ride, never a record
pub const DIVERS: u32 = 2147483648; // a diver's number among what moves is this and the player's; a record's is below it
pub const TOLD_FROM: u32 = 200000; // aircraft are told of, and seen, within 6 km (game units)

const QUARTER: f64 = 1.5707963267948966;
const HIGHER: f32 = 2.0; // metres above the centre of gravity that a standing one stops walkers and cars (flight::BODY_TOP)
const FLOOR: f64 = 1.0; // metres from there down to the cabin's floor
const HEALTHY: f64 = 100.0; // survival's health
const LEVEL: u16 = 16384; // Press::pitch of one who looks straight ahead

// One of the seed's, on its spot.
#[derive(Clone, Copy, PartialEq)]
pub struct Parked {
    pub kind: u8,
    pub x: f64,
    pub y: f64,
    pub angle: f64,
}

pub fn is_aircraft(kind: u8) -> bool {
    kind == PLANE || kind == HELICOPTER
}

pub fn places(kind: u8) -> u8 {
    if kind == PLANE {
        8
    } else if kind == HELICOPTER {
        4
    } else {
        0
    }
}

fn chunk_of(x: f64, y: f64) -> [i32; 2] {
    [(x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32]
}

// The seed's aircraft near a chunk: those of every airfield whose pad reaches it (worldgen has placed them for the chunk already). Both of
// an airfield stand on its apron, so none that touches the chunk is missing.
fn about(world: &mut World, cx: i32, cy: i32) -> Vec<Parked> {
    let mut fields: Vec<Airfield> = Vec::new();
    let (x, y) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
    let seed = world.seed;
    let c = &mut world.cache;
    c.air.near(&seed, &mut c.towns, &mut c.lakes, x, y, x + 1000.0, y + 1000.0, &mut fields);
    let mut out: Vec<Parked> = Vec::new();
    for af in fields.iter() {
        let d = af.park_dir();
        for rotor in [false, true] {
            let p = flight::spot(af, rotor);
            out.push(Parked { kind: if rotor { HELICOPTER } else { PLANE }, x: p.0, y: p.1, angle: atan2_fine(d.1, d.0) });
        }
    }
    out
}

// The seed's aircraft of the airfields that a square of the world touches, for the picture: into `out`. False: an airfield there is not
// placed yet (that takes some milliseconds, and the host does it a step a frame), and `out` is as it was.
pub fn parked_over(world: &mut World, x0: f64, y0: f64, x1: f64, y1: f64, out: &mut Vec<Parked>) -> bool {
    let seed = world.seed;
    if world.cache.air.missing(&seed, x0, y0, x1, y1).is_some() {
        return false;
    }
    let mut fields: Vec<Airfield> = Vec::new();
    let c = &mut world.cache;
    c.air.near(&seed, &mut c.towns, &mut c.lakes, x0, y0, x1, y1, &mut fields);
    out.clear();
    on_the_aprons(&fields, out);
    true
}

// Which side a place is on: the pilot of an An-2 sits on the left, a helicopter's on the right (as flightlib's cockpit cameras have them),
// and the places behind go by the same sides.
pub fn on_the_left(kind: u8, place: u8) -> bool {
    (place % 2 == 0) != (kind == HELICOPTER)
}

// The two on each airfield's apron.
fn on_the_aprons(fields: &[Airfield], out: &mut Vec<Parked>) {
    for af in fields.iter() {
        let d = af.park_dir();
        for rotor in [false, true] {
            let p = flight::spot(af, rotor);
            out.push(Parked { kind: if rotor { HELICOPTER } else { PLANE }, x: p.0, y: p.1, angle: atan2_fine(d.1, d.0) });
        }
    }
}

// The seed's aircraft whose spot is in a chunk: at most one of a kind.
pub fn parked_in(world: &mut World, cx: i32, cy: i32) -> Vec<Parked> {
    let mut list = about(world, cx, cy);
    list.retain(|p| chunk_of(p.x, p.y) == [cx, cy]);
    list
}

// The seed's aircraft that have something solid in a chunk, also when they stand in the next one.
pub fn touching(world: &mut World, cx: i32, cy: i32) -> Vec<Parked> {
    let mut list = about(world, cx, cy);
    list.retain(|p| body_of(p.kind, p.x, p.y, p.angle, 0.0).iter().any(|o| chunk_of(o.x, o.y) == [cx, cy]));
    list
}

// What of a standing one, or of a wreck, is solid: the three circles of its fuselage that the game for one keeps walkers out of. Each belongs
// into the list of the chunk that its middle is in: they are farther apart than World::obstacles_near looks beyond a chunk's edge.
pub fn body_of(kind: u8, x: f64, y: f64, angle: f64, ground: f64) -> [Obstacle; 3] {
    let circles = if kind == HELICOPTER { flight::CABIN_CIRCLES } else { flight::BODY_CIRCLES };
    let cg = if kind == HELICOPTER { SKID } else { rest_pose().1 };
    let (c, s) = (js_cos(angle), js_sin(angle));
    let one = |k: usize| -> Obstacle {
        let back = circles[k].0 as f64 * GU;
        Obstacle::circle(KIND_PLANE, x - c * back, y - s * back, circles[k].1 as f64 * GU, ground, ground + (cg + HIGHER) as f64 * GU)
    };
    [one(0), one(1), one(2)]
}

// Within reach of its doors? As Flight::in_reach.
pub fn reaches(kind: u8, x: f64, y: f64, angle: f64, px: f64, py: f64) -> bool {
    let (nose, tail) = if kind == HELICOPTER { (2.4, -1.7) } else { (5.0, -5.5) };
    let (c, s) = (js_cos(angle), js_sin(angle));
    let (dx, dy) = (px - x, py - y);
    let along = (dx * c + dy * s).max(tail * GU).min(nose * GU);
    let (ex, ey) = (dx - c * along, dy - s * along);
    (ex * ex + ey * ey).sqrt() <= flight::BOARD_REACH * GU
}

// One that stands there, with somebody in it: on its wheels, on level ground at the height of that place.
pub fn stood(world: &World, kind: u8, x: f64, y: f64, angle: f64) -> Flown {
    let rotor = kind == HELICOPTER;
    let (plane, origin) = flight::stood_on((x, y), (angle + QUARTER) as f32, rotor, (world.footing(x, y) / GU) as f32);
    Flown { air: Aircraft::boarded(rotor, plane, origin).ride(), alone: 0 }
}

// Where an aircraft is and how it is, for all that is asked about it at once.
#[derive(Clone, Copy)]
pub struct Air {
    pub kind: u8,
    pub at: [f64; 3], // the centre of gravity, game units
    pub angle: f64,
    pub pitch: f64, // nose up, and the right wing down, radians
    pub roll: f64,
    pub vel: [f64; 3], // game units a second: x, y and up
    pub crashed: bool,
    pub flies: bool, // off the ground and high enough to jump
    pub grounded: bool, // whole, and on its wheels
    pub slow: bool,  // on the ground, and slower than one gets out at
    pub engine: f32, // how fast the propeller or the rotor turns, of the most
}

pub fn air_of(ride: &Flown) -> Air {
    let body = ride.body();
    let rd = body.plane.readouts();
    let (bank, pitch, _) = body.plane.bank_pitch_heading();
    let nose = body.plane.att.rotate(Vec3::new(0.0, 0.0, -1.0));
    let v = body.plane.vel;
    let crashed = body.plane.crashed();
    Air {
        kind: if body.rotor { HELICOPTER } else { PLANE },
        at: body.place(),
        angle: atan2_fine(nose.z as f64, nose.x as f64),
        pitch: pitch as f64,
        roll: bank as f64,
        vel: [v.x as f64 * GU, v.z as f64 * GU, v.y as f64 * GU],
        crashed: crashed,
        flies: !crashed && !rd.on_ground && rd.altitude_agl > flight::JUMP_AGL,
        grounded: !crashed && rd.on_ground,
        slow: !crashed && rd.on_ground && rd.ground_speed_kmh < flight::LEAVE_KMH,
        engine: (body.plane.rpm / if body.rotor { 327.0 } else { 2200.0 }).max(0.0).min(1.0),
    }
}

impl Air {
    pub fn chunk(&self) -> [i32; 2] {
        chunk_of(self.at[0], self.at[1])
    }

    // The attitude for the flight model's picture of it (heading, pitch, bank).
    pub fn heading(&self) -> f32 {
        (self.angle + QUARTER) as f32
    }

    // A point beside its axis: metres ahead of the centre of gravity and to the right, on the ground plan.
    fn beside(&self, ahead: f64, right: f64) -> (f64, f64) {
        let (c, s) = (js_cos(self.angle), js_sin(self.angle));
        (self.at[0] + (c * ahead - s * right) * GU, self.at[1] + (s * ahead + c * right) * GU)
    }

    // Where the figure of a place is while it sits there: two and two behind each other, the pilot in front.
    pub fn seat(&self, place: u8) -> Feet {
        let row = (place / 2) as f64;
        let (front, back) = if self.kind == HELICOPTER { (0.9, 1.0) } else { (2.2, 1.1) };
        let p = self.beside(front - back * row, if on_the_left(self.kind, place) { -0.45 } else { 0.45 });
        figure(p.0, p.1, self.at[2] - FLOOR * GU, self.angle)
    }

    // The chunks that have to be there by the time it comes: those round a figure there, and those along the way of the next second.
    pub fn chunks_soon(&self) -> Vec<[i32; 2]> {
        let mut all = figure(self.at[0], self.at[1], self.at[2], self.angle).chunks_soon();
        for k in 1..5 {
            let t = (k as f64) * 0.25;
            let c = chunk_of(self.at[0] + self.vel[0] * t, self.at[1] + self.vel[1] * t);
            if !all.contains(&c) {
                all.push(c);
            }
        }
        all
    }

    // Where one stands who gets out on the ground: beside the door, on the other side, or round about. `forced`: also at speed, and from the
    // air straight down. None: no room, or not `forced` and not slow enough.
    pub fn out(&self, world: &World, forced: bool, near: &mut Vec<Obstacle>) -> Option<Feet> {
        if !self.slow && !forced {
            return None;
        }
        if !self.flies {
            for right in [flight::DOOR_X as f64, -(flight::DOOR_X as f64)] {
                let p = self.beside(-(flight::DOOR_Z as f64), right);
                if open(world, p.0, p.1, near) {
                    return Some(standing(world, p.0, p.1, self.angle));
                }
            }
        }
        below(world, self.at[0], self.at[1], if self.flies { 0 } else { 4 }, near)
    }
}

// May one stand there under the open sky?
fn open(world: &World, x: f64, y: f64, near: &mut Vec<Obstacle>) -> bool {
    let z = world.footing(x, y);
    bikes::free_spot(world, None, x, y, near) && !world.indoors(x, y, z + 30.0) && !world.inside_building(x, y, z + 10.0, near)
}

// The nearest room to stand in round a place, on the ground, from the ring `first` on (each 60 game units wider). None: there is none, or it
// is the sea.
pub fn below(world: &World, x: f64, y: f64, first: u32, near: &mut Vec<Obstacle>) -> Option<Feet> {
    for ring in first..first + 16 {
        for k in 0..12 {
            let a = (k as f64) * (6.283185307179586 / 12.0);
            let far = 60.0 * ring as f64;
            let p = (x + js_cos(a) * far, y + js_sin(a) * far);
            if open(world, p.0, p.1, near) {
                return Some(standing(world, p.0, p.1, a));
            }
            if ring == 0 {
                break;
            }
        }
    }
    None
}

// Out of the door of one that flies: somebody in the air, with its speed. None: it does not fly.
pub fn jump(ride: &Flown) -> Option<DiveRide> {
    if !air_of(ride).flies {
        return None;
    }
    let l = ride.body().leaves();
    Some(DiveRide::of(&Dive::new(l.at[0], l.at[1], l.at[2], l.vel, l.yaw)))
}

// Where somebody in the air is, for all that asks where a player is.
pub fn feet_of(d: &DiveRide) -> Feet {
    let f = f64::from_bits;
    let mut feet = Feet::nowhere();
    feet.x = d.at[0];
    feet.y = d.at[1];
    feet.z = f(d.at[2]).to_bits();
    feet.yaw = d.yaw;
    feet
}

// The chunks that have to be there by the time somebody in the air comes: as Air::chunks_soon.
pub fn dive_soon(d: &DiveRide) -> Vec<[i32; 2]> {
    let f = f64::from_bits;
    let mut all = feet_of(d).chunks_soon();
    for k in 1..5 {
        let t = (k as f64) * 0.25 * GU;
        let c = chunk_of(f(d.at[0]) + f(d.vel[0]) * t, f(d.at[1]) + f(d.vel[1]) * t);
        if !all.contains(&c) {
            all.push(c);
        }
    }
    all
}

// Somebody in the air, as others are told: pitch is how far the figure is tipped and roll how it turns under
// the canopy (32768 none, 16384 either way the most), wheel how far the canopy is open and speed how far the brakes are pulled (of 255).
pub fn dive_rolls(d: &DiveRide) -> Rolled {
    let g = f32::from_bits;
    let feet = feet_of(d).seen();
    let part = |v: f32| -> f32 { v.max(0.0).min(1.0) * 255.0 + 0.5 };
    let quarter = |v: f32| -> u16 { ((v.max(-1.0).min(1.0) * 16384.0).floor() as i32 + 32768) as u16 };
    Rolled { x: feet.x, y: feet.y, z: feet.z, yaw: feet.yaw, pitch: quarter(g(d.tip)), roll: quarter(g(d.turn)), wheel: part(g(d.open)) as u8, speed: part(g(d.brakes)) as u16 }
}

// The tip, the turn, the canopy and the brakes again, as Dive has them.
pub fn dive_told(r: &Rolled) -> [f32; 4] {
    let quarter = |v: u16| -> f32 { (v as f32 - 32768.0) / 16384.0 };
    [quarter(r.pitch), quarter(r.roll), (r.wheel as f32) / 255.0, (r.speed as f32) / 255.0]
}

// One step in the air. The parachute opens by itself. Some: down with this step, and how. A state that would not be sound is not taken.
pub fn dive(world: &World, d: &mut DiveRide, press: &Press) -> Option<Landed> {
    let mut end = None;
    ride::dive(world, d, press, true, &mut end);
    end
}

// The figure that stands (or will swim, with its next step) where a dive has ended. On a roof that walkers do not know (a closed house's) it
// is put down beside the wall.
pub fn lands(world: &World, l: &Landed, near: &mut Vec<Obstacle>) -> Feet {
    if l.on == skydive::ROOF && world.stand(l.x, l.y, l.z) < l.z - STEP_UP {
        if let Some(mut f) = below(world, l.x, l.y, 1, near) {
            f.yaw = l.yaw.to_bits();
            return f;
        }
    }
    let mut f = standing(world, l.x, l.y, 0.0);
    f.yaw = l.yaw.to_bits();
    if l.on == skydive::ROOF {
        f.z = l.z.to_bits();
        f.depth = 0.0f64.to_bits();
    }
    f
}

// Does landing so kill somebody healthy, as a fall from the height that gives that speed does in survival?
pub fn kills(l: &Landed) -> bool {
    let high = l.speed * l.speed / (2.0 * 9.81) * GU;
    (high - survive_build::FALL_FREE).max(0.0) * survive_build::FALL_COSTS >= HEALTHY
}

// What an input counts as when what was pressed in it does not count (fleet::still is for the ground): at the stick the numbers of a look are
// where the stick is, so it is in the middle; in the air they are the way one turns to, so one goes on as one faces.
pub fn still_flying() -> Press {
    Press { ahead: 128, aside: 128, held: 0, yaw: 0, pitch: 0 }
}

pub fn still_diving(d: &DiveRide) -> Press {
    Press { ahead: 128, aside: 128, held: 0, yaw: walker::turn_of(f32::from_bits(d.yaw)), pitch: LEVEL }
}

// The flight model as others are told of it, for the picture: where, and which way (Air::heading, pitch and roll in radians).
pub fn picture(kind: u8, heading: f32, pitch: f32, roll: f32) -> Plane {
    let mut p = if kind == HELICOPTER { Plane::helicopter(0.0, 0.0, 0.0, 0.0) } else { Plane::new(Vec3::ZERO, 0.0) };
    p.set_attitude(heading, pitch.max(-PI * 0.5).min(PI * 0.5), roll);
    p
}
