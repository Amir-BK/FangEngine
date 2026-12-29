// ride - one step of a vehicle as the multiplayer server and its clients can both take it (docs/design/vehicles.md, V3), as walker.rs
// is for a figure on foot: always walker::STEP long, from what the driver presses (walker's Press, read another way, below), from the
// vehicle's state as bits (CarRide, BoatRide, AirRide, BikeRide; DiveRide is somebody who has jumped out) and from the world, and from nothing else: no frame time, camera, clock or dice.
// The rules are those of the game for one, called and not copied: cardrive::drive_style, boats::step_on, bikes::ride_step, flightlib's
// Player and Plane and flight.rs's sweep. World::settle has to have been asked for walker::NEAR chunks round `chunk()` before each step.
//
// A car goes through fences and posts if it is given a way through them (`drive_on`), and says which: the world is changed by whoever keeps it.
// Not in a step, because the game for one does these outside those rules: a car being freed after a while of pushing (Cars::work_free, which
// keeps a timer; fleet::works_free), a car or an aircraft running into a parked aircraft that is not in World's obstacle lists, and cameras,
// wake, engine sound and all else that is only seen or heard.
//
// Press for a vehicle (the two ends know from who sits where that it is one):
//   ahead, aside   car and boat: throttle and steering, 128 none, 255 full ahead or right. Aircraft: only the side of 128 counts, as the
//                  keys: ahead above pushes the nose down, below pulls; aside above rolls right.
//   held           the RIDE bits below. The high byte: the mouse wheel's notches in this step, as an i8.
//   yaw, pitch     aircraft: where the mouse's stick is, roll (right positive) and pitch (pull positive), each an i16 of -32767 to 32767
//                  (`turn_of_stick`). The client keeps the stick (flightlib's VirtualStick: mouse motion, sensitivity, the creeping
//                  back to the middle, freelook), so none of that is in the state. Car and boat: not read.
// On a bicycle: ahead, aside as keys; held: walker's SPRINT pedals hard; yaw, pitch not read.
// And for a dive: ahead, aside as keys; yaw, pitch where one looks, as on foot; held: OPEN, which may stay down (a lost press costs nothing).

use flightlib::helicopter::{HeliControls, HeliState};
use flightlib::model::{Controls, Crash, Plane};
use flightlib::player::{key_stick, Keys, Player};
use worldgen::airfield::Airfield;

use fang::math::{clamp, Quat, Vec3, PI};

use crate::angles;
use crate::bikes::{self, BikeState};
use crate::boatmodel;
use crate::boats::{self, BoatState};
use crate::cardrive::{self, CarState, Way};
use crate::carmodel::{WHEEL_X, WHEEL_Y};
use crate::feet::{angle_of, Press, STEP};
use crate::flight::{self, WorldGround, GU};
use crate::obstacle::Obstacle;
use crate::skydive::{self, Dive, Landed, Pull};
use crate::world::World;

// Press::held in a vehicle
pub const RUDDER_LEFT: u16 = 1;
pub const RUDDER_RIGHT: u16 = 2;
pub const MORE: u16 = 4; // the aircraft's lever up (Shift), down (Ctrl)
pub const LESS: u16 = 8;
pub const BRAKE: u16 = 16; // a car's handbrake, an aeroplane's wheel brakes
pub const FLAPS: u16 = 32; // these two act when they go down
pub const ASSIST: u16 = 64;
pub const OPEN: u16 = 128; // a dive: the parachute
pub const BELL: u16 = 16; // a bicycle's, where it has no handbrake: no step reads it, the server rings when it goes down

pub const SUBSTEPS: u32 = 4; // of the flight model in a step

const FAR: f64 = 4000000.0; // as Feet::sound

pub fn notches(n: i8) -> u16 {
    ((n as u8) as u16) << 8
}

pub fn turn_of_stick(v: f32) -> u16 {
    ((clamp(v, -1.0, 1.0) * 32767.0 + 0.5).floor() as i32 as i16) as u16
}

pub fn stick_of_turn(t: u16) -> f32 {
    (((t as i16) as f32) / 32767.0).max(-1.0)
}

fn lever(v: u8) -> f64 {
    (((v as f64) - 128.0) / 127.0).max(-1.0).min(1.0)
}

fn chunk_of(x: f64, y: f64) -> [i32; 2] {
    [(x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32]
}

fn put32(out: &mut Vec<u8>, v: u32) {
    for k in 0..4 {
        out.push((v >> (8 * k)) as u8);
    }
}

fn put64(out: &mut Vec<u8>, v: u64) {
    for k in 0..8 {
        out.push((v >> (8 * k)) as u8);
    }
}

fn get32(b: &[u8], at: usize) -> u32 {
    let mut v = 0;
    for k in 0..4 {
        v |= (b[at + k] as u32) << (8 * k);
    }
    v
}

fn get64(b: &[u8], at: usize) -> u64 {
    let mut v = 0;
    for k in 0..8 {
        v |= (b[at + k] as u64) << (8 * k);
    }
    v
}

// ---------------------------------------------------------------- the car

#[derive(Clone, Copy)]
pub struct Car {
    pub state: CarState,
    pub style: u8,
    pub pose: (f64, f64, f64), // cardrive::ground_pose: height, nose up, +y side down
}

// The pose follows from the rest and the ground, so no step reads it; it is here for who draws the car.
#[derive(Clone, Copy, PartialEq)]
pub struct CarRide {
    pub x: u64,
    pub y: u64,
    pub angle: u64,
    pub speed: u64,
    pub steer: u64,
    pub z: u64,
    pub pitch: u64,
    pub roll: u64,
    pub style: u8,
}

impl Car {
    // A car at rest. The chunks under its wheels have to be there.
    pub fn at(world: &World, x: f64, y: f64, angle: f64, style: u8) -> Car {
        let state = CarState::at(x, y, angle);
        Car { state: state, style: style, pose: cardrive::ground_pose(world, &state, WHEEL_X, WHEEL_Y) }
    }

    pub fn ride(&self) -> CarRide {
        let s = &self.state;
        CarRide {
            x: s.x.to_bits(),
            y: s.y.to_bits(),
            angle: s.angle.to_bits(),
            speed: s.speed.to_bits(),
            steer: s.steer.to_bits(),
            z: self.pose.0.to_bits(),
            pitch: self.pose.1.to_bits(),
            roll: self.pose.2.to_bits(),
            style: self.style,
        }
    }

    pub fn sit_as(&mut self, r: &CarRide) {
        self.state = CarState { x: f64::from_bits(r.x), y: f64::from_bits(r.y), angle: f64::from_bits(r.angle), speed: f64::from_bits(r.speed), steer: f64::from_bits(r.steer) };
        self.pose = (f64::from_bits(r.z), f64::from_bits(r.pitch), f64::from_bits(r.roll));
        self.style = r.style;
    }

    pub fn go(&mut self, world: &World, press: &Press, way: Option<&mut Way>, scratch: &mut Vec<Obstacle>) {
        let throttle = lever(press.ahead);
        let steer = -lever(press.aside); // (a positive wheel turns left)
        let mut next = cardrive::drive_on(&self.state, self.style, throttle, steer, press.held & BRAKE != 0, STEP, world, None, way, scratch);
        next.angle = angles::wrap64(next.angle);
        self.state = next;
        self.pose = cardrive::ground_pose(world, &next, WHEEL_X, WHEEL_Y);
    }
}

impl CarRide {
    pub fn chunk(&self) -> [i32; 2] {
        chunk_of(f64::from_bits(self.x), f64::from_bits(self.y))
    }

    pub fn sound(&self) -> bool {
        let v = [self.angle, self.speed, self.steer, self.z, self.pitch, self.roll];
        let mut ok = f64::from_bits(self.x).abs() < FAR && f64::from_bits(self.y).abs() < FAR;
        for k in 0..v.len() {
            ok = ok && f64::from_bits(v[k]).is_finite();
        }
        ok
    }

    pub fn put(&self, out: &mut Vec<u8>) {
        for v in [self.x, self.y, self.angle, self.speed, self.steer, self.z, self.pitch, self.roll] {
            put64(out, v);
        }
        out.push(self.style);
    }

    // What `put` wrote; None: not that many bytes.
    pub fn get(b: &[u8]) -> Option<CarRide> {
        if b.len() != 65 {
            return None;
        }
        let f = |k: usize| get64(b, 8 * k);
        Some(CarRide { x: f(0), y: f(1), angle: f(2), speed: f(3), steer: f(4), z: f(5), pitch: f(6), roll: f(7), style: b[64] })
    }
}

// One step of a car. `body` is only worked in; what counts goes in and comes out in `ride`. A step that does not end in a sound state
// has not been taken, and the answer is false. (So for the boat and the aircraft too.)
pub fn drive(world: &World, body: &mut Car, ride: &mut CarRide, press: &Press, scratch: &mut Vec<Obstacle>) -> bool {
    drive_on(world, body, ride, press, None, scratch)
}

// The same with a way through what a car can knock down (cardrive::Way). None: nothing gives way.
pub fn drive_on(world: &World, body: &mut Car, ride: &mut CarRide, press: &Press, way: Option<&mut Way>, scratch: &mut Vec<Obstacle>) -> bool {
    body.sit_as(ride);
    body.go(world, press, way, scratch);
    let next = body.ride();
    if !next.sound() {
        return false;
    }
    *ride = next;
    true
}

// ---------------------------------------------------------------- the boat

#[derive(Clone, Copy)]
pub struct Boat {
    pub state: BoatState,
    pub kind: u8,
}

#[derive(Clone, Copy, PartialEq)]
pub struct BoatRide {
    pub x: u64,
    pub y: u64,
    pub angle: u64,
    pub vx: u64,
    pub vy: u64,
    pub rate: u64,
    pub wheel: u64,
    pub engine: u64,
    pub stroke: u64,
    pub stuck: u64,
    pub strokes: u32, // only for the sound of the oars
    pub kind: u8,
}

impl Boat {
    pub fn at(x: f64, y: f64, angle: f64, kind: u8) -> Boat {
        Boat { state: BoatState::at(x, y, angle), kind: kind }
    }

    pub fn ride(&self) -> BoatRide {
        let s = &self.state;
        BoatRide {
            x: s.x.to_bits(),
            y: s.y.to_bits(),
            angle: s.angle.to_bits(),
            vx: s.vx.to_bits(),
            vy: s.vy.to_bits(),
            rate: s.rate.to_bits(),
            wheel: s.wheel.to_bits(),
            engine: s.engine.to_bits(),
            stroke: s.stroke.to_bits(),
            stuck: s.stuck.to_bits(),
            strokes: s.strokes,
            kind: self.kind,
        }
    }

    pub fn sit_as(&mut self, r: &BoatRide) {
        let f = f64::from_bits;
        self.state = BoatState { x: f(r.x), y: f(r.y), angle: f(r.angle), vx: f(r.vx), vy: f(r.vy), rate: f(r.rate), wheel: f(r.wheel), engine: f(r.engine), stroke: f(r.stroke), strokes: r.strokes, stuck: f(r.stuck) };
        self.kind = r.kind;
    }

    // As Boats::step, a step being cut into whole substeps.
    pub fn go(&mut self, world: &World, press: &Press, scratch: &mut Vec<Obstacle>) {
        let throttle = lever(press.ahead);
        let steer = -lever(press.aside);
        let dt = STEP as f64;
        let n = ((dt / boats::SUBSTEP) as i32 + 1).max(1).min(8);
        let h = dt / (n as f64);
        for _i in 0..n {
            self.state = boats::step_on(world, self.kind, &self.state, throttle, steer, h, scratch);
        }
    }
}

impl BoatRide {
    pub fn chunk(&self) -> [i32; 2] {
        chunk_of(f64::from_bits(self.x), f64::from_bits(self.y))
    }

    pub fn sound(&self) -> bool {
        let v = [self.angle, self.vx, self.vy, self.rate, self.wheel, self.engine, self.stroke, self.stuck];
        let mut ok = f64::from_bits(self.x).abs() < FAR && f64::from_bits(self.y).abs() < FAR;
        for k in 0..v.len() {
            ok = ok && f64::from_bits(v[k]).is_finite();
        }
        ok
    }

    pub fn put(&self, out: &mut Vec<u8>) {
        for v in [self.x, self.y, self.angle, self.vx, self.vy, self.rate, self.wheel, self.engine, self.stroke, self.stuck] {
            put64(out, v);
        }
        put32(out, self.strokes);
        out.push(self.kind);
    }

    // What `put` wrote; None: not that many bytes, or no kind of boat.
    pub fn get(b: &[u8]) -> Option<BoatRide> {
        if b.len() != 85 || b[84] as usize >= boatmodel::KINDS {
            return None;
        }
        let f = |k: usize| get64(b, 8 * k);
        Some(BoatRide { x: f(0), y: f(1), angle: f(2), vx: f(3), vy: f(4), rate: f(5), wheel: f(6), engine: f(7), stroke: f(8), stuck: f(9), strokes: get32(b, 80), kind: b[84] })
    }
}

pub fn sail(world: &World, body: &mut Boat, ride: &mut BoatRide, press: &Press, scratch: &mut Vec<Obstacle>) -> bool {
    body.sit_as(ride);
    body.go(world, press, scratch);
    let next = body.ride();
    if !next.sound() {
        return false;
    }
    *ride = next;
    true
}

// ---------------------------------------------------------------- the bicycle

// All of a BikeState. Nothing but the picture reads the lean, the cranks and the wheels.
#[derive(Clone, Copy, PartialEq)]
pub struct BikeRide {
    pub at: [u64; 3],
    pub vz: u64,
    pub angle: u64,
    pub speed: u64,
    pub steer: u64,
    pub lean: u64,
    pub crank: u64,
    pub spin: u64,
    pub pedals: bool,
    pub hard: bool,
}

impl BikeRide {
    pub fn of(s: &BikeState) -> BikeRide {
        BikeRide {
            at: [s.x.to_bits(), s.y.to_bits(), s.z.to_bits()],
            vz: s.vz.to_bits(),
            angle: s.angle.to_bits(),
            speed: s.speed.to_bits(),
            steer: s.steer.to_bits(),
            lean: s.lean.to_bits(),
            crank: s.crank.to_bits(),
            spin: s.spin.to_bits(),
            pedals: s.pedals,
            hard: s.hard,
        }
    }

    pub fn state(&self) -> BikeState {
        let f = f64::from_bits;
        BikeState { x: f(self.at[0]), y: f(self.at[1]), z: f(self.at[2]), vz: f(self.vz), angle: f(self.angle), speed: f(self.speed), steer: f(self.steer), lean: f(self.lean), crank: f(self.crank), spin: f(self.spin), pedals: self.pedals, hard: self.hard }
    }

    pub fn chunk(&self) -> [i32; 2] {
        chunk_of(f64::from_bits(self.at[0]), f64::from_bits(self.at[1]))
    }

    pub fn sound(&self) -> bool {
        let mut ok = true;
        for k in 0..3 {
            ok = ok && f64::from_bits(self.at[k]).abs() < FAR;
        }
        for v in [self.vz, self.angle, self.speed, self.steer, self.lean, self.crank, self.spin] {
            ok = ok && f64::from_bits(v).is_finite();
        }
        ok
    }

    pub fn put(&self, out: &mut Vec<u8>) {
        for v in [self.at[0], self.at[1], self.at[2], self.vz, self.angle, self.speed, self.steer, self.lean, self.crank, self.spin] {
            put64(out, v);
        }
        out.push(self.pedals as u8 | (self.hard as u8) << 1);
    }

    // What `put` wrote; None: not that.
    pub fn get(b: &[u8]) -> Option<BikeRide> {
        if b.len() != 81 || b[80] > 3 {
            return None;
        }
        let f = |k: usize| get64(b, 8 * k);
        Some(BikeRide { at: [f(0), f(1), f(2)], vz: f(3), angle: f(4), speed: f(5), steer: f(6), lean: f(7), crank: f(8), spin: f(9), pedals: b[80] & 1 != 0, hard: b[80] & 2 != 0 })
    }
}

// One step of a bicycle. `off`: the speed at which the rider came off it with this step.
pub fn pedal(world: &World, ride: &mut BikeRide, press: &Press, near: &mut Vec<Obstacle>, off: &mut Option<f64>) -> bool {
    let (s, fell) = bikes::ride_step(&ride.state(), press, world, None, near);
    let next = BikeRide::of(&s);
    if !next.sound() {
        return false;
    }
    *ride = next;
    *off = fell;
    true
}

// ---------------------------------------------------------------- the An-2 and the helicopter

// What of Flight a step needs.
#[derive(Clone, Copy)]
pub struct Aircraft {
    pub rotor: bool,
    pub plane: Plane,       // metres from `origin`
    pub origin: (f64, f64), // as Flight::origin
    pub player: Player,
    pub flaps: f32,
    pub assist: bool, // the helicopter: auto hover
    pub held: u16,    // Press::held of the step before, for what acts when it goes down
    pub near_at: (f64, f64), // where the airfield under the plane was last looked up (Flight::refresh_near): which one it is follows
    pub near_valid: bool,
}

// A Plane's numbers that the next substep reads, then the helicopter's, then what turns keys into controls. Left out: `wind` (nothing
// sets it), `alpha`, `stall_frac`, `g_load` and the helicopter's `torque`, `ige`, `etl`, `auto_hover`, `slip` (each is made anew before
// it is read, or only instruments read it), and what is only for pictures: the collector `acc`, `prev_*`, the cameras `cam_pos`,
// `cam_dir`, `fly_pos`, `prop_angle` and `time`.
#[derive(Clone, Copy, PartialEq)]
pub struct AirRide {
    pub pos: [u32; 3],
    pub vel: [u32; 3],
    pub att: [u32; 4],
    pub omega: [u32; 3],
    pub power: u32,
    pub throttle: u32,
    pub rpm: u32,
    pub flaps: u32,
    pub elev: u32,
    pub ail: u32,
    pub rud: u32,
    pub brakes: u32,
    pub steer_brk: u32,
    pub wheel_load: [u32; 3],
    pub ap_int: u32,
    pub ground_below: u32,
    pub crash: u8,
    // the helicopter (zeros for the An-2)
    pub collective: u32,
    pub collective_cmd: u32,
    pub lever: u32,
    pub press: u32,
    pub notch: u32,
    pub vrs: u32,
    pub rotor_phase: u32,
    // the pilot's side
    pub hand_lever: u32, // the An-2's throttle lever (Player::lever)
    pub hold: u32,       // the heading kept on the ground
    pub flaps_set: u32,
    pub held: u16,
    pub flags: u8, // the FLAG bits below
    pub origin: [u64; 2],
    pub near_at: [u64; 2],
}

const FLAG_ROTOR: u8 = 1;
const FLAG_ASSIST: u8 = 2;
const FLAG_PARKING: u8 = 4;
const FLAG_TRACKING: u8 = 8;
const FLAG_SPACE: u8 = 16;
const FLAG_NEAR: u8 = 32;
const FLAG_SKIDS: u8 = 64;
const FLAG_RUNNING: u8 = 128; // Plane::running

fn crash_of(v: u8) -> Crash {
    let all = [Crash::None, Crash::HardLanding, Crash::WingTip, Crash::Nose, Crash::Belly, Crash::Tail, Crash::Water, Crash::Obstacle];
    all[(v as usize) % all.len()]
}

fn crash_number(c: Crash) -> u8 {
    let mut v = 0;
    while v < 7 && crash_of(v) != c {
        v += 1;
    }
    v
}

fn bits3(v: Vec3) -> [u32; 3] {
    [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()]
}

fn vec3(v: [u32; 3]) -> Vec3 {
    Vec3::new(f32::from_bits(v[0]), f32::from_bits(v[1]), f32::from_bits(v[2]))
}

impl Aircraft {
    // As Flight::board has it: somebody sits down in the aircraft where it stands.
    pub fn boarded(rotor: bool, plane: Plane, origin: (f64, f64)) -> Aircraft {
        let mut player = Player::new();
        player.board(&plane);
        if rotor {
            player.parking = false;
        }
        Aircraft { rotor: rotor, plane: plane, origin: origin, player: player, flaps: plane.flaps, assist: !rotor, held: 0, near_at: (0.0, 0.0), near_valid: false }
    }

    // New on its spot of an airfield, with somebody in it. The chunk of the spot has to be there.
    pub fn parked(world: &World, af: &Airfield, rotor: bool) -> Aircraft {
        let (plane, origin) = flight::parked(world, af, rotor);
        Aircraft::boarded(rotor, plane, origin)
    }

    // The centre of gravity in game units (x, y, height).
    pub fn place(&self) -> [f64; 3] {
        let p = self.plane.pos;
        [(self.origin.0 + p.x as f64) * GU, (self.origin.1 + p.z as f64) * GU, (p.y as f64) * GU]
    }

    pub fn ride(&self) -> AirRide {
        let p = &self.plane;
        let (ap_int, ground_below) = p.inner();
        let (hold, tracking, space) = self.player.inner();
        let h = match p.heli {
            Some(h) => h,
            None => HeliState::new(),
        };
        let heli = |v: f32| -> u32 { if self.rotor { v.to_bits() } else { 0 } };
        let flag = |on: bool, bit: u8| -> u8 { if on { bit } else { 0 } };
        AirRide {
            pos: bits3(p.pos),
            vel: bits3(p.vel),
            att: [p.att.x.to_bits(), p.att.y.to_bits(), p.att.z.to_bits(), p.att.w.to_bits()],
            omega: bits3(p.omega),
            power: p.power.to_bits(),
            throttle: p.throttle.to_bits(),
            rpm: p.rpm.to_bits(),
            flaps: p.flaps.to_bits(),
            elev: p.elev.to_bits(),
            ail: p.ail.to_bits(),
            rud: p.rud.to_bits(),
            brakes: p.brakes.to_bits(),
            steer_brk: p.steer_brk.to_bits(),
            wheel_load: [p.wheel_load[0].to_bits(), p.wheel_load[1].to_bits(), p.wheel_load[2].to_bits()],
            ap_int: ap_int.to_bits(),
            ground_below: ground_below.to_bits(),
            crash: crash_number(p.crash),
            collective: heli(h.collective),
            collective_cmd: heli(h.collective_cmd),
            lever: heli(h.lever),
            press: heli(h.press),
            notch: heli(h.notch),
            vrs: heli(h.vrs),
            rotor_phase: heli(h.rotor_phase),
            hand_lever: self.player.lever.to_bits(),
            hold: hold.to_bits(),
            flaps_set: self.flaps.to_bits(),
            held: self.held,
            flags: flag(self.rotor, FLAG_ROTOR)
                | flag(self.assist, FLAG_ASSIST)
                | flag(self.player.parking, FLAG_PARKING)
                | flag(tracking, FLAG_TRACKING)
                | flag(space, FLAG_SPACE)
                | flag(self.near_valid, FLAG_NEAR)
                | flag(self.rotor && h.skid_contact, FLAG_SKIDS)
                | flag(p.running, FLAG_RUNNING),
            origin: [self.origin.0.to_bits(), self.origin.1.to_bits()],
            near_at: [self.near_at.0.to_bits(), self.near_at.1.to_bits()],
        }
    }

    pub fn sit_as(&mut self, r: &AirRide) {
        let f = f32::from_bits;
        self.rotor = r.flags & FLAG_ROTOR != 0;
        let p = &mut self.plane;
        p.pos = vec3(r.pos);
        p.vel = vec3(r.vel);
        p.att = Quat::new(f(r.att[0]), f(r.att[1]), f(r.att[2]), f(r.att[3]));
        p.omega = vec3(r.omega);
        p.wind = Vec3::ZERO;
        p.power = f(r.power);
        p.throttle = f(r.throttle);
        p.running = r.flags & FLAG_RUNNING != 0;
        p.rpm = f(r.rpm);
        p.flaps = f(r.flaps);
        p.elev = f(r.elev);
        p.ail = f(r.ail);
        p.rud = f(r.rud);
        p.brakes = f(r.brakes);
        p.steer_brk = f(r.steer_brk);
        p.wheel_load = [f(r.wheel_load[0]), f(r.wheel_load[1]), f(r.wheel_load[2])];
        p.set_inner(f(r.ap_int), f(r.ground_below));
        p.crash = crash_of(r.crash);
        p.heli = if self.rotor {
            let mut h = HeliState::new();
            h.collective = f(r.collective);
            h.collective_cmd = f(r.collective_cmd);
            h.lever = f(r.lever);
            h.press = f(r.press);
            h.notch = f(r.notch);
            h.vrs = f(r.vrs);
            h.rotor_phase = f(r.rotor_phase);
            h.skid_contact = r.flags & FLAG_SKIDS != 0;
            Some(h)
        } else {
            None
        };
        self.player.lever = f(r.hand_lever);
        self.player.parking = r.flags & FLAG_PARKING != 0;
        self.player.set_inner(f(r.hold), r.flags & FLAG_TRACKING != 0, r.flags & FLAG_SPACE != 0);
        self.flaps = f(r.flaps_set);
        self.assist = r.flags & FLAG_ASSIST != 0;
        self.held = r.held;
        self.origin = (f64::from_bits(r.origin[0]), f64::from_bits(r.origin[1]));
        self.near_at = (f64::from_bits(r.near_at[0]), f64::from_bits(r.near_at[1]));
        self.near_valid = r.flags & FLAG_NEAR != 0;
    }

    // Flight::step_aboard without what is seen: the origin follows, the keys become controls, the airfield under the plane is looked up,
    // a wreck falls, the flight model runs, and what the plane ran into is a crash. (`world` is changed only in its caches, by the
    // look-up.)
    pub fn go(&mut self, world: &mut World, press: &Press, scratch: &mut Vec<Obstacle>) {
        self.follow();
        let rising = press.held & !self.held;
        self.held = press.held;
        if rising & ASSIST != 0 {
            self.assist = !self.assist;
        }
        let held = |bit: u16| -> bool { press.held & bit != 0 };
        let axis = |a: bool, b: bool| -> f32 { (if a { 1.0 } else { 0.0 }) - (if b { 1.0 } else { 0.0 }) };
        let (push, pull) = (press.ahead > 128, press.ahead < 128);
        let (right, left) = (press.aside > 128, press.aside < 128);
        let (stick_a, stick_e) = (stick_of_turn(press.yaw), stick_of_turn(press.pitch));
        let notches = ((press.held >> 8) as u8 as i8) as i32;
        let mut wings = Controls::new();
        let mut rotor = HeliControls::new();
        if self.rotor {
            rotor = HeliControls {
                pitch: clamp(stick_e + 0.78 * axis(pull, push), -1.0, 1.0),
                roll: clamp(stick_a + 0.80 * axis(right, left), -1.0, 1.0),
                yaw: axis(held(RUDDER_RIGHT), held(RUDDER_LEFT)),
                collective: axis(held(MORE), held(LESS)),
                trim_notches: notches,
                auto_hover: self.assist,
            };
        } else {
            if rising & FLAPS != 0 {
                self.flaps = if self.flaps < 0.25 {
                    0.5
                } else if self.flaps < 0.75 {
                    1.0
                } else {
                    0.0
                };
            }
            let mut base = Controls::new();
            base.assist = self.assist;
            base.flaps = self.flaps;
            let (e, a) = key_stick(stick_e, stick_a, pull, push, right, left);
            let k = Keys {
                elevator: e,
                aileron: a,
                rudder: axis(held(RUDDER_RIGHT), held(RUDDER_LEFT)),
                throttle_up: held(MORE),
                throttle_down: held(LESS),
                notches: notches,
                space: held(BRAKE),
            };
            wings = self.player.controls(&self.plane, &base, &k, STEP);
        }
        self.run(world, &wings, &rotor, scratch);
    }

    // The origin comes along.
    fn follow(&mut self) {
        if self.plane.pos.x.abs() > flight::ORIGIN_REACH || self.plane.pos.z.abs() > flight::ORIGIN_REACH {
            let at = self.place();
            let (origin, _) = flight::origin_at(at[0], at[1]);
            self.plane.shift((self.origin.0 - origin.0) as f32, (self.origin.1 - origin.1) as f32);
            self.origin = origin;
        }
    }

    // The step itself, with these controls (`wings` the An-2's, `rotor` the helicopter's). For one that was a wreck
    // before the step: the height (metres) of what it comes down on.
    fn run(&mut self, world: &mut World, wings: &Controls, rotor: &HeliControls, scratch: &mut Vec<Obstacle>) -> Option<f32> {
        let at = self.place();
        let (dx, dy) = (at[0] - self.near_at.0, at[1] - self.near_at.1);
        if !self.near_valid || dx * dx + dy * dy > flight::NEAR_REFRESH * flight::NEAR_REFRESH {
            self.near_at = (at[0], at[1]);
            self.near_valid = true;
        }
        let near = world.airfield_near(self.near_at.0, self.near_at.1);
        let mut under = None;
        if self.plane.crashed() {
            let floor = flight::under_wreck(world, &self.plane, self.origin, scratch);
            self.plane.fall(STEP, floor);
            under = Some(floor);
        }
        let before = self.plane;
        {
            let ground = WorldGround::new(world, near, self.origin);
            if self.rotor {
                self.plane.substeps_helicopter(SUBSTEPS, rotor, &ground);
            } else {
                self.plane.substeps(SUBSTEPS, wings, &ground);
            }
        }
        flight::sweep(world, self.rotor, &mut self.plane, self.origin, &before, None);
        under
    }

    // One step with nobody at the stick, as Flight::fly_alone has it by the frame; `alone`: how many there were before this one. The An-2
    // goes on with the stick let go and its lever creeping back, the helicopter's cyclic lies over and its collective sinks. True: it has
    // come to rest, as a wreck, or on its wheels with the engine run down. Left on the ground at less than walking speed it is parked at once.
    pub fn coast(&mut self, world: &mut World, alone: u16, scratch: &mut Vec<Obstacle>) -> bool {
        self.follow();
        let still = self.plane.vel.length_sq() == 0.0 && self.plane.omega.length_sq() == 0.0;
        if alone > 0 && !self.plane.crashed() && !self.plane.running && still {
            // parked: only the propeller or the rotor still turns
            self.plane.substeps_run_down(SUBSTEPS);
            return self.plane.rpm <= 0.0;
        }
        if alone == 0 {
            let rd = self.plane.readouts();
            if !self.plane.crashed() && rd.on_ground && rd.ground_speed_kmh < flight::LEAVE_KMH {
                self.park();
                return self.plane.rpm <= 0.0;
            }
            self.player.lever = self.plane.throttle;
        }
        self.held = 0;
        let mut wings = Controls::new();
        let time = (alone as f32 + 1.0) * STEP;
        wings.throttle = self.player.lever * clamp(1.0 - (time - flight::IDLES_AFTER) / flight::IDLES_OVER, 0.0, 1.0);
        wings.flaps = self.plane.flaps;
        let under = self.run(world, &wings, &flight::LET_GO, scratch);
        if self.plane.crashed() {
            let lies = self.plane.crash_reason() != Crash::Obstacle || under.map_or(false, |floor| self.plane.pos.y <= floor + self.plane.wreck_height() + 0.05);
            if lies {
                self.plane.vel = Vec3::ZERO;
                self.plane.omega = Vec3::ZERO;
            }
            return lies;
        }
        let stands = time > 2.0 && self.plane.readouts().on_ground && self.plane.vel.length_sq() < 0.25;
        if stands {
            self.park();
        }
        stands && self.plane.rpm <= 0.0
    }

    // Where somebody leaves it in the air, and how fast.
    pub fn leaves(&self) -> flight::Leaves {
        flight::leaves(&self.plane, self.origin)
    }

    // It stands, and the engine is cut: as Flight::leave.
    fn park(&mut self) {
        self.plane.shut_down();
        self.player.lever = 0.0;
    }

    // Somebody takes the stick of one that was without anybody: on the ground as Flight::board has it, in the air with the lever where it was
    // left and nothing braked.
    pub fn take(&mut self) {
        let lever = self.player.lever;
        let ground = self.plane.readouts().on_ground;
        self.player.board(&self.plane);
        if self.rotor || !ground {
            self.player.parking = false;
        }
        if !ground {
            self.player.lever = lever;
        }
        self.assist = !self.rotor;
        self.flaps = self.plane.flaps;
        self.held = 0;
    }
}

impl AirRide {
    // What `put` wrote; None: not that many bytes.
    pub fn get(b: &[u8]) -> Option<AirRide> {
        if b.len() != 184 || b[148] > 7 {
            return None;
        }
        let w = |k: usize| get32(b, 4 * k);
        let three = |k: usize| [w(k), w(k + 1), w(k + 2)];
        Some(AirRide {
            pos: three(0),
            vel: three(3),
            omega: three(6),
            wheel_load: three(9),
            att: [w(12), w(13), w(14), w(15)],
            power: w(16),
            throttle: w(17),
            rpm: w(18),
            flaps: w(19),
            elev: w(20),
            ail: w(21),
            rud: w(22),
            brakes: w(23),
            steer_brk: w(24),
            ap_int: w(25),
            ground_below: w(26),
            collective: w(27),
            collective_cmd: w(28),
            lever: w(29),
            press: w(30),
            notch: w(31),
            vrs: w(32),
            rotor_phase: w(33),
            hand_lever: w(34),
            hold: w(35),
            flaps_set: w(36),
            crash: b[148],
            held: (b[149] as u16) | ((b[150] as u16) << 8),
            flags: b[151],
            origin: [get64(b, 152), get64(b, 160)],
            near_at: [get64(b, 168), get64(b, 176)],
        })
    }

    pub fn chunk(&self) -> [i32; 2] {
        let p = vec3(self.pos);
        chunk_of((f64::from_bits(self.origin[0]) + p.x as f64) * GU, (f64::from_bits(self.origin[1]) + p.z as f64) * GU)
    }

    pub fn sound(&self) -> bool {
        let p = vec3(self.pos);
        let mut ok = ((f64::from_bits(self.origin[0]) + p.x as f64) * GU).abs() < FAR && ((f64::from_bits(self.origin[1]) + p.z as f64) * GU).abs() < FAR;
        let mut out: Vec<u32> = Vec::new();
        self.words(&mut out);
        for k in 0..out.len() {
            ok = ok && f32::from_bits(out[k]).is_finite();
        }
        ok && f64::from_bits(self.near_at[0]).is_finite() && f64::from_bits(self.near_at[1]).is_finite()
    }

    // Every f32 of it.
    fn words(&self, out: &mut Vec<u32>) {
        for list in [self.pos, self.vel, self.omega, self.wheel_load] {
            for v in list {
                out.push(v);
            }
        }
        for v in self.att {
            out.push(v);
        }
        for v in [self.power, self.throttle, self.rpm, self.flaps, self.elev, self.ail, self.rud, self.brakes, self.steer_brk, self.ap_int, self.ground_below] {
            out.push(v);
        }
        for v in [self.collective, self.collective_cmd, self.lever, self.press, self.notch, self.vrs, self.rotor_phase, self.hand_lever, self.hold, self.flaps_set] {
            out.push(v);
        }
    }

    pub fn put(&self, out: &mut Vec<u8>) {
        let mut words: Vec<u32> = Vec::new();
        self.words(&mut words);
        for k in 0..words.len() {
            put32(out, words[k]);
        }
        out.push(self.crash);
        out.push(self.held as u8);
        out.push((self.held >> 8) as u8);
        out.push(self.flags);
        for v in [self.origin[0], self.origin[1], self.near_at[0], self.near_at[1]] {
            put64(out, v);
        }
    }
}

pub fn fly(world: &mut World, body: &mut Aircraft, ride: &mut AirRide, press: &Press, scratch: &mut Vec<Obstacle>) -> bool {
    body.sit_as(ride);
    body.go(world, press, scratch);
    let next = body.ride();
    if !next.sound() {
        return false;
    }
    *ride = next;
    true
}

// An aircraft that somebody may leave in the air: its ride, and for how many steps nobody has been at the stick. 186 bytes.
#[derive(Clone, Copy, PartialEq)]
pub struct Flown {
    pub air: AirRide,
    pub alone: u16,
}

impl Flown {
    // What `put` wrote; None: not that many bytes.
    pub fn get(b: &[u8]) -> Option<Flown> {
        if b.len() != 186 {
            return None;
        }
        Some(Flown { air: AirRide::get(&b[0..184])?, alone: (b[184] as u16) | ((b[185] as u16) << 8) })
    }

    pub fn put(&self, out: &mut Vec<u8>) {
        self.air.put(out);
        out.push(self.alone as u8);
        out.push((self.alone >> 8) as u8);
    }

    // fleetair::PLANE or HELICOPTER.
    pub fn kind(&self) -> u8 {
        if self.air.flags & FLAG_ROTOR != 0 { crate::fleetair::HELICOPTER } else { crate::fleetair::PLANE }
    }

    // As numbers that one can fly on from.
    pub fn body(&self) -> Aircraft {
        let mut a = Aircraft::boarded(self.air.flags & FLAG_ROTOR != 0, Plane::new(Vec3::ZERO, 0.0), (0.0, 0.0));
        a.sit_as(&self.air);
        a
    }
}

// One step of it, with what is pressed or (None) with nobody at the stick. Some(true): it has come to rest (only without anybody at the
// stick). None: the next state would not be sound, and it stays as it was.
pub fn fly_on(world: &mut World, ride: &mut Flown, press: Option<&Press>, scratch: &mut Vec<Obstacle>) -> Option<bool> {
    let mut body = ride.body();
    let mut rests = false;
    let mut alone = 0;
    match press {
        Some(p) => {
            if ride.alone > 0 && !body.plane.crashed() {
                body.take();
            }
            body.go(world, p, scratch);
        }
        None => {
            rests = body.coast(world, ride.alone, scratch);
            alone = ride.alone.saturating_add(1);
        }
    }
    let next = Flown { air: body.ride(), alone: alone };
    if !next.air.sound() {
        return None;
    }
    *ride = next;
    Some(rests)
}

// ---------------------------------------------------------------- out of the door

// All of a Dive.
#[derive(Clone, Copy, PartialEq)]
pub struct DiveRide {
    pub at: [u64; 3],
    pub vel: [u64; 3],
    pub pulled_at: u64,
    pub yaw: u32,
    pub tip: u32,
    pub open: u32,
    pub brakes: u32,
    pub front: u32,
    pub turn: u32,
    pub flare: u32,
    pub state: u8,
    pub braking: bool,
}

impl DiveRide {
    // What `put` wrote; None: not that.
    pub fn get(b: &[u8]) -> Option<DiveRide> {
        if b.len() != 86 || b[84] > skydive::GLIDES || b[85] > 1 {
            return None;
        }
        let f = |k: usize| get64(b, 8 * k);
        let g = |k: usize| get32(b, 56 + 4 * k);
        Some(DiveRide {
            at: [f(0), f(1), f(2)],
            vel: [f(3), f(4), f(5)],
            pulled_at: f(6),
            yaw: g(0),
            tip: g(1),
            open: g(2),
            brakes: g(3),
            front: g(4),
            turn: g(5),
            flare: g(6),
            state: b[84],
            braking: b[85] == 1,
        })
    }

    pub fn of(d: &Dive) -> DiveRide {
        let (braking, pulled_at) = d.inner();
        DiveRide {
            at: [d.x.to_bits(), d.y.to_bits(), d.z.to_bits()],
            vel: [d.vx.to_bits(), d.vy.to_bits(), d.vz.to_bits()],
            pulled_at: pulled_at.to_bits(),
            yaw: d.yaw.to_bits(),
            tip: d.tip.to_bits(),
            open: d.open.to_bits(),
            brakes: d.brakes.to_bits(),
            front: d.front.to_bits(),
            turn: d.turn.to_bits(),
            flare: d.flare.to_bits(),
            state: d.state,
            braking: braking,
        }
    }

    pub fn dive(&self) -> Dive {
        let f = f64::from_bits;
        let g = f32::from_bits;
        let mut d = Dive::new(f(self.at[0]), f(self.at[1]), f(self.at[2]), [f(self.vel[0]), f(self.vel[1]), f(self.vel[2])], g(self.yaw));
        d.state = self.state;
        d.tip = g(self.tip);
        d.open = g(self.open);
        d.brakes = g(self.brakes);
        d.front = g(self.front);
        d.turn = g(self.turn);
        d.flare = g(self.flare);
        d.set_inner(self.braking, f(self.pulled_at));
        d
    }

    pub fn chunk(&self) -> [i32; 2] {
        chunk_of(f64::from_bits(self.at[0]), f64::from_bits(self.at[1]))
    }

    // The 86 bytes that `get` reads.
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.put(&mut out);
        out
    }

    pub fn sound(&self) -> bool {
        let mut ok = f64::from_bits(self.pulled_at).is_finite();
        for k in 0..3 {
            ok = ok && f64::from_bits(self.at[k]).abs() < FAR && f64::from_bits(self.vel[k]).is_finite();
        }
        for v in [self.yaw, self.tip, self.open, self.brakes, self.front, self.turn, self.flare] {
            ok = ok && f32::from_bits(v).is_finite();
        }
        ok
    }

    pub fn put(&self, out: &mut Vec<u8>) {
        for v in [self.at[0], self.at[1], self.at[2], self.vel[0], self.vel[1], self.vel[2], self.pulled_at] {
            put64(out, v);
        }
        for v in [self.yaw, self.tip, self.open, self.brakes, self.front, self.turn, self.flare] {
            put32(out, v);
        }
        out.push(self.state);
        out.push(self.braking as u8);
    }
}

// What a press means to somebody who falls or glides. `auto`: the parachute opens by itself near the ground (the mode says).
pub fn pull_of(press: &Press, auto: bool) -> Pull {
    let key = |v: u8| -> i8 { (v > 128) as i8 - (v < 128) as i8 };
    Pull { ahead: key(press.ahead), aside: key(press.aside), yaw: angle_of(press.yaw), pitch: angle_of(press.pitch) - PI * 0.5, open: press.held & OPEN != 0, auto: auto }
}

// One step of a dive. `landed` says whether and how it ended with this step.
pub fn dive(world: &World, ride: &mut DiveRide, press: &Press, auto: bool, landed: &mut Option<Landed>) -> bool {
    let mut d = ride.dive();
    let end = skydive::step(&mut d, world, &pull_of(press, auto));
    let next = DiveRide::of(&d);
    if !next.sound() {
        return false;
    }
    *ride = next;
    *landed = end;
    true
}
