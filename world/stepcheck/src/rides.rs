// The rides: a car, a boat, the An-2 and the helicopter taken on by worldlib's ride.rs (docs/design/vehicles.md, V3), as main.rs walks
// figures. Each scripted ride is pressed by its own dice and by a driver that looks at the third vehicle, the one that is never put
// into bits and back. After every step the server's world and a client's have to agree to the last bit, and so does that third one.
// A hash of the state is printed for every second of ride, so that a difference between two builds says where it starts.
// `dives` does the same for somebody who has jumped out (skydive.rs), `bicycles` for a bicycle, and asks both worlds which ones stand there.

use std::time::Instant;

use fang::math::{atan2, clamp, Quat, Vec3, PI};
use flightlib::helicopter::HeliState;
use flightlib::model::{Crash, Plane};
use worldgen::airfield::Airfield;
use worldgen::isleroads::towns_of;
use worldlib::bikes::{self, BikeState, Placed};
use worldlib::boatmodel::{FERRY, MOTOR, ROW};
use worldlib::boats::{self, BoatState};
use worldlib::cardrive::{self, CarState};
use worldlib::carmodel::{roof_top, ALL_STYLES, SPORTS, SUV, TRUCK};
use worldlib::fingerprint::Mix;
use worldlib::flight::{self, GU};
use worldlib::obstacle::{Obstacle, KIND_BOX, KIND_CAR, KIND_FENCE};
use worldlib::ride::{self, Aircraft, AirRide, BikeRide, Boat, BoatRide, Car, CarRide, DiveRide, Flown};
use worldlib::skydive::{self, Dive};
use worldlib::walker::{self, Press, STEPS};
use worldlib::world::World;

use crate::{Check, Dice};

const WINGS: usize = 0;
const HELI: usize = 1;
const CAR: usize = 2;
const BOAT: usize = 3;
const NAMES: [&str; 4] = ["An-2", "helicopter", "car", "boat"];

#[derive(Clone, Copy)]
enum Live {
    Car(Car),
    Boat(Boat),
    Air(Aircraft),
}

#[derive(Clone, Copy, PartialEq)]
enum Bits {
    Car(CarRide),
    Boat(BoatRide),
    Air(AirRide),
}

impl Live {
    fn bits(&self) -> Bits {
        match self {
            Live::Car(c) => Bits::Car(c.ride()),
            Live::Boat(b) => Bits::Boat(b.ride()),
            Live::Air(a) => Bits::Air(a.ride()),
        }
    }

    // Game units in plan, and the speed over the ground in game units a second.
    fn place(&self) -> (f64, f64, f64) {
        match self {
            Live::Car(c) => (c.state.x, c.state.y, c.state.speed.abs()),
            Live::Boat(b) => (b.state.x, b.state.y, b.state.speed()),
            Live::Air(a) => {
                let p = a.place();
                let v = a.plane.vel;
                (p[0], p[1], ((v.x * v.x + v.y * v.y + v.z * v.z).sqrt() as f64) * GU)
            }
        }
    }
}

impl Bits {
    fn chunk(&self) -> [i32; 2] {
        match self {
            Bits::Car(r) => r.chunk(),
            Bits::Boat(r) => r.chunk(),
            Bits::Air(r) => r.chunk(),
        }
    }

    fn put(&self, out: &mut Vec<u8>) {
        match self {
            Bits::Car(r) => r.put(out),
            Bits::Boat(r) => r.put(out),
            Bits::Air(r) => r.put(out),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Script {
    CarDice,
    CarAt,   // flat out at (tx, ty)
    CarAlong, // along the way to (tx, ty), off to one side and back now and then
    BoatDice,
    BoatSurf, // out, round, back towards the shore, astern
    Beached,  // starts bow on the sand, pushes on, backs off
    AirDice,  // anything on every control
    Take,     // the An-2 from the runway's end: up, turns, assist off and on, flaps
    Final,    // and down onto the runway to a stop
    Stall,
    Drop,
    Into,
    Tour, // the helicopter: up, about, hover, down
    Ring, // and into its own sink
}

struct Plan {
    name: &'static str,
    kind: usize,
    script: Script,
    live: Live,
    secs: u32,
    tx: f64,
    ty: f64,
    heading: f32,           // the runway's, radians from north
    other: Option<Obstacle>, // another car that stands there
}

// What a ride met.
#[derive(Clone, Copy)]
struct Met {
    steps: u32,
    apart: u32,
    bent: u32,
    unsound: u32,
    chunks: u32,
    fast: u32,    // chunk borders crossed at speed
    rebases: u32, // shifts of the flight model's origin
    top: f64,     // the most speed, game units a second
    bumps: u32,   // steps in which a car lost far more speed than brakes take, near what it was driven at
    edges: u32,   // times it left a road's surface or came onto one
    afloat: u32,
    aground: u32,
    far: f64, // from where it started
    airborne: u32,
    stall: f32,
    vrs: f32,
    crash: Crash,
    down: bool, // at the end: on the ground, at rest
    stuck: u32,    // steps aground and pushed at for so long that the boat is shoved off
    before: u32,   // steps in the air before the first crash
    crashed: f32,  // the height (metres) at which it crashed,
    ended: f32,    // and at the end
}

impl Met {
    fn new() -> Met {
        Met { steps: 0, apart: 0, bent: 0, unsound: 0, chunks: 0, fast: 0, rebases: 0, top: 0.0, bumps: 0, edges: 0, afloat: 0, aground: 0, far: 0.0, airborne: 0, stall: 0.0, vrs: 0.0, crash: Crash::None, down: false, stuck: 0, before: 0, crashed: 0.0, ended: 0.0 }
    }
}

// What is only worked in. Before every step it is filled with other numbers (`soil`), so that whatever a state forgot to hold is
// wrong and not left over, rightly, from the step before.
struct Bodies {
    car: Car,
    boat: Boat,
    air: Aircraft,
    near: Vec<Obstacle>,
}

impl Bodies {
    fn soil(&mut self) {
        self.car = Car { state: CarState { x: 1.0, y: 2.0, angle: 3.0, speed: 4.0, steer: 0.5 }, style: TRUCK, pose: (4.0, 5.0, 6.0) };
        self.boat = Boat { state: BoatState { x: 7.0, y: 8.0, angle: 1.0, vx: 9.0, vy: 10.0, rate: 0.3, wheel: 0.4, engine: 0.6, stroke: 2.0, strokes: 11, stuck: 1.2 }, kind: FERRY };
        let a = &mut self.air;
        a.rotor = !a.rotor;
        a.origin = (15.0, 16.0);
        a.flaps = 0.7;
        a.assist = !a.assist;
        a.held = 0xffff;
        a.near_at = (17.0, 18.0);
        a.near_valid = !a.near_valid;
        a.player.lever = 0.9;
        a.player.parking = !a.player.parking;
        a.player.set_inner(1.9, !a.rotor, a.rotor);
        let p = &mut a.plane;
        p.pos = Vec3::new(10.0, 1100.0, 12.0);
        p.vel = Vec3::new(13.0, 14.0, 15.0);
        p.att = Quat::new(0.5, 0.5, 0.5, 0.5);
        p.omega = Vec3::new(0.1, 0.2, 0.3);
        p.wind = Vec3::new(4.0, 5.0, 6.0);
        p.power = 0.8;
        p.throttle = 0.7;
        p.running = !p.running;
        p.rpm = 1234.0;
        p.flaps = 0.6;
        p.elev = 0.3;
        p.ail = -0.3;
        p.rud = 0.2;
        p.brakes = 0.4;
        p.steer_brk = -0.4;
        p.wheel_load = [111.0, 222.0, 333.0];
        p.alpha = 0.2;
        p.stall_frac = 0.9;
        p.g_load = 3.0;
        p.prop_angle = 5.0;
        p.time = 99.0;
        p.crash = Crash::Tail;
        p.set_inner(0.4, 77.0);
        p.heli = Some(HeliState { collective: 0.9, collective_cmd: 0.8, lever: 0.4, press: 1.0, notch: 0.3, torque: 1.1, vrs: 0.7, etl: 0.6, ige: 0.5, auto_hover: true, skid_contact: false, slip: 0.4, rotor_phase: 3.0 });
    }
}

#[derive(Clone, Copy)]
pub struct Cost {
    pub nanos: u64,
    pub steps: u64,
    pub built: u64, // chunks World::settle had to make for the server's world
}

pub struct Rides {
    bodies: [Bodies; 2], // the server's and the client's
    pub cost: [Cost; 4],
    pub bytes: [usize; 4],
}

// A press with the stick at (x right, y pull).
fn press(ahead: u8, aside: u8, held: u16, x: f32, y: f32) -> Press {
    Press { ahead: ahead, aside: aside, held: held, yaw: ride::turn_of_stick(x), pitch: ride::turn_of_stick(y) }
}

fn wrap(a: f32) -> f32 {
    a - 2.0 * PI * ((a + PI) / (2.0 * PI)).floor()
}

// The steering (128 straight) that turns a car or a boat heading `angle` towards (dx, dy).
fn steer_at(angle: f64, dx: f64, dy: f64) -> u8 {
    let err = wrap(atan2(dy as f32, dx as f32) - angle as f32);
    (128.0 + clamp(err * 200.0, -127.0, 127.0)) as u8
}

// The other car in its chunk's list, as Cars::sync keeps it there; a chunk that is built again has lost it.
fn stand_car(world: &mut World, o: &Obstacle) {
    if let Some(i) = world.get((o.x / 1000.0).floor() as i32, (o.y / 1000.0).floor() as i32) {
        let obs = &mut world.slots[i].obs;
        if obs.len() == 0 || obs[obs.len() - 1].kind != KIND_CAR {
            obs.push(*o);
        }
    }
}

fn take_car(world: &mut World, o: &Obstacle) {
    if let Some(i) = world.get((o.x / 1000.0).floor() as i32, (o.y / 1000.0).floor() as i32) {
        let obs = &mut world.slots[i].obs;
        if obs.len() > 0 && obs[obs.len() - 1].kind == KIND_CAR {
            obs.pop();
        }
    }
}

fn settle(many: &mut World, ring: &mut World, c: [i32; 2], other: &Option<Obstacle>) -> u32 {
    many.set_eyes(&[c]);
    let built = many.settle(c[0], c[1], walker::NEAR);
    ring.settle(c[0], c[1], walker::NEAR);
    if let Some(o) = other {
        stand_car(many, o);
        stand_car(ring, o);
    }
    built
}

// What the driver presses. `t` counts the steps; `s` is the vehicle that is never put into bits.
fn drive_by(plan: &Plan, s: &Live, t: u32, dice: &mut Dice, held: &mut Press, left: &mut u32) -> Press {
    let sec = (t as f32) / (STEPS as f32);
    let jog = ((dice.below(101) as i32) - 50) as f32 * 0.001; // the hand is not still
    match (plan.script, s) {
        (Script::CarDice, _) | (Script::BoatDice, _) => {
            if *left == 0 {
                *left = 5 + dice.below(60);
                held.ahead = [255, 255, 255, 255, 190, 128, 0, 60][dice.below(8) as usize];
                held.aside = [128, 128, 128, 255, 0, 190, 70, 128][dice.below(8) as usize];
                held.held = if dice.below(8) == 0 { ride::BRAKE } else { 0 };
            }
            *left -= 1;
            *held
        }
        (Script::CarAt, Live::Car(c)) => {
            let ahead = if sec > 8.0 { 0 } else { 255 };
            let aside = steer_at(c.state.angle, plan.tx - c.state.x, plan.ty - c.state.y) as i32 + (dice.below(11) as i32) - 5;
            press(ahead, aside.max(0).min(255) as u8, 0, 0.0, 0.0)
        }
        (Script::CarAlong, Live::Car(c)) => {
            let mut aside = steer_at(c.state.angle, plan.tx - c.state.x, plan.ty - c.state.y);
            // off the road to one side, over to the other, and back
            let part = t % 150;
            if part >= 60 && part < 80 {
                aside = if (t / 150) % 2 == 0 { 230 } else { 26 };
            }
            let brake = if sec > 12.0 && sec < 12.5 { ride::BRAKE } else { 0 };
            press(250 + dice.below(6) as u8, aside, brake, 0.0, 0.0)
        }
        (Script::BoatSurf, Live::Boat(b)) => {
            let out = (plan.tx - b.state.x, plan.ty - b.state.y); // (tx, ty): a point out at sea
            let back = plan.heading as f64 + 3.141592653589793;
            let (ahead, aside) = if sec < 10.0 {
                (255, steer_at(b.state.angle, out.0, out.1))
            } else if sec < 40.0 {
                (255, steer_at(b.state.angle, worldgen::organic_rng::js_cos(back), worldgen::organic_rng::js_sin(back)))
            } else {
                (0, 128)
            };
            press(ahead, aside, 0, 0.0, 0.0)
        }
        (Script::Take, Live::Air(a)) => {
            let rd = a.plane.readouts();
            let (_bank, _pitch, hd) = a.plane.bank_pitch_heading();
            let mut bits = 0;
            if sec < 3.5 {
                bits |= ride::MORE;
            }
            // (down for one step each, so that each press is seen)
            if t == 25 * STEPS || t == 28 * STEPS || t == 31 * STEPS {
                bits |= ride::FLAPS;
            }
            if t == 40 * STEPS || t == 42 * STEPS {
                bits |= ride::ASSIST;
            }
            if t == 45 * STEPS {
                bits |= ride::notches(-2);
            }
            if sec > 33.0 && sec < 33.4 {
                bits |= ride::RUDDER_RIGHT;
            }
            let mut x = 0.0;
            let mut y = 0.0;
            if rd.ias_kmh > 100.0 {
                y = 0.55;
            }
            if rd.altitude_agl > 30.0 {
                y = clamp((110.0 - rd.altitude_agl) * 0.02, -0.4, 0.6);
                let to = plan.heading + if sec < 20.0 { 0.0 } else if sec < 35.0 { -1.6 } else if sec < 50.0 { 1.6 } else { PI };
                x = clamp(1.5 * wrap(to - hd), -0.55, 0.55);
            }
            if a.assist == false && !rd.on_ground {
                // by hand: the stick's own pitch, gently
                y = 0.1;
                x = 0.0;
            }
            press(128, 128, bits, x + jog, y + jog)
        }
        (Script::Final, Live::Air(a)) => {
            let rd = a.plane.readouts();
            let (_bank, _pitch, hd) = a.plane.bank_pitch_heading();
            let p = a.place();
            // metres still to go to the touchdown point, and to the right of the line
            let (tx, ty) = (way_of(plan.heading).0 as f64, way_of(plan.heading).1 as f64);
            let along = ((plan.tx - p[0]) * tx + (plan.ty - p[1]) * ty) / GU;
            let off = (-(plan.tx - p[0]) * -ty - (plan.ty - p[1]) * tx) / GU;
            let want = (along * 0.06).max(0.0) as f32;
            let mut y = clamp(-0.33 + (want - rd.altitude_agl) * 0.04, -0.6, 0.3);
            let mut bits = 0;
            if rd.ias_kmh > 118.0 {
                bits |= ride::LESS;
            } else if rd.ias_kmh < 102.0 {
                bits |= ride::MORE;
            }
            if rd.altitude_agl < 5.0 {
                y = -0.06;
                bits = ride::LESS;
            }
            if rd.on_ground {
                // the tail held down, and the brakes only while it is
                y = 0.6;
                bits = ride::LESS;
                if rd.pitch_deg > 6.0 {
                    bits |= ride::BRAKE;
                }
            }
            let to = plan.heading - clamp(0.01 * off as f32, -0.4, 0.4);
            let x = if rd.on_ground { 0.0 } else { clamp(1.5 * wrap(to - hd), -0.4, 0.4) };
            press(128, 128, bits, x, y)
        }
        (Script::Beached, _) => press(if sec < 8.0 { 255 } else { 0 }, if sec < 14.0 { 128 } else { 255 }, 0, 0.0, 0.0),
        (Script::AirDice, _) => {
            if *left == 0 {
                *left = 3 + dice.below(40);
                held.ahead = [0, 128, 128, 255][dice.below(4) as usize];
                held.aside = [0, 128, 128, 255][dice.below(4) as usize];
                held.held = dice.below(128) as u16; // every bit
                if dice.below(4) == 0 {
                    held.held |= ride::notches((dice.below(9) as i8) - 4);
                }
                let stick = [-1.0f32, -0.4, 0.0, 0.0, 0.2, 0.5, 1.0];
                held.yaw = ride::turn_of_stick(stick[dice.below(7) as usize]);
                held.pitch = ride::turn_of_stick(stick[dice.below(7) as usize]);
            }
            *left -= 1;
            *held
        }
        (Script::Stall, _) => {
            let mut bits = 0;
            if t == 1 {
                bits |= ride::ASSIST; // by hand
            }
            if sec < 3.0 {
                bits |= ride::LESS;
            }
            if sec > 9.0 {
                bits |= ride::MORE;
            }
            let y = if sec < 1.0 { 0.1 } else if sec < 9.0 { 1.0 } else { -0.2 };
            press(128, if sec > 6.0 && sec < 7.0 { 255 } else { 128 }, bits, jog, y)
        }
        (Script::Drop, _) => press(128, 128, ride::LESS, jog, 0.2),
        (Script::Into, _) => press(128, 128, 0, 0.0, 0.07),
        (Script::Tour, Live::Air(a)) => {
            // (the rotor winds up first)
            let (sec, t) = (sec - 6.0, if t < 6 * STEPS { 0 } else { t - 6 * STEPS });
            let rd = a.plane.readouts();
            let (lever, skids) = match a.plane.heli {
                Some(h) => (h.lever, h.skid_contact),
                None => (0.0, true),
            };
            let mut bits = 0;
            let mut x = 0.0;
            let mut y = 0.0;
            if sec < 40.0 {
                // (the height by the lever, as with the keys)
                let want = clamp((32.0 - rd.altitude_agl) * 0.02, -0.14, 0.24);
                if skids || lever < want - 0.03 {
                    bits |= ride::MORE;
                } else if lever > want + 0.03 {
                    bits |= ride::LESS;
                }
            }
            if sec > 10.0 && sec < 20.0 {
                y = -0.3 + jog;
                x = if sec > 13.0 && sec < 16.0 { 0.3 } else if sec > 17.0 && sec < 19.0 { -0.3 } else { 0.0 };
            }
            if sec > 21.0 && sec < 24.0 {
                bits |= ride::RUDDER_LEFT;
            }
            if sec > 24.0 && sec < 30.0 {
                y = 0.25;
            }
            if t == 15 * STEPS {
                bits |= ride::notches(1);
            }
            if t == 32 * STEPS {
                bits |= ride::ASSIST; // auto hover, then back over its spot and gently down
            }
            if sec > 33.0 {
                // in auto hover the stick asks for a speed: towards the spot (tx, ty), in the helicopter's own frame
                let p = a.place();
                let (_bank, _pitch, hd) = a.plane.bank_pitch_heading();
                let (east, south) = (((plan.tx - p[0]) / GU) as f32, ((plan.ty - p[1]) / GU) as f32);
                let (fx, fy) = way_of(hd);
                let ahead = east * fx + south * fy;
                let right = -east * fy + south * fx;
                x = clamp(right * 0.03, -1.0, 1.0);
                y = clamp(-ahead * 0.03, -1.0, 1.0);
                if ahead * ahead + right * right < 144.0 {
                    bits |= ride::LESS;
                }
            }
            press(128, 128, bits, x, y)
        }
        (Script::Ring, _) => {
            if sec < 4.0 {
                press(128, 128, ride::MORE, 0.0, 0.0)
            } else {
                press(128, 128, ride::LESS, 0.0, -0.9)
            }
        }
        _ => press(128, 128, 0, 0.0, 0.0),
    }
}

// The unit way (east, south) of a heading from north.
fn way_of(heading: f32) -> (f32, f32) {
    (fang::math::sin(heading), -fang::math::cos(heading))
}

impl Rides {
    pub fn new() -> Rides {
        let body = || Bodies {
            car: Car { state: CarState::at(0.0, 0.0, 0.0), style: TRUCK, pose: (0.0, 0.0, 0.0) },
            boat: Boat::at(0.0, 0.0, 0.0, FERRY),
            air: Aircraft::boarded(true, Plane::airborne(Vec3::new(0.0, 1000.0, 0.0), 0.0, 10.0), (0.0, 0.0)),
            near: Vec::new(),
        };
        Rides { bodies: [body(), body()], cost: [Cost { nanos: 0, steps: 0, built: 0 }; 4], bytes: [0; 4] }
    }

    fn step(&mut self, end: usize, world: &mut World, bits: &mut Bits, p: &Press) -> bool {
        let b = &mut self.bodies[end];
        match bits {
            Bits::Car(r) => ride::drive(world, &mut b.car, r, p, &mut b.near),
            Bits::Boat(r) => ride::sail(world, &mut b.boat, r, p, &mut b.near),
            Bits::Air(r) => ride::fly(world, &mut b.air, r, p, &mut b.near),
        }
    }

    fn ride(&mut self, many: &mut World, ring: &mut World, plan: &Plan, dice: &mut Dice) -> Met {
        let mut met = Met::new();
        let mut straight = plan.live;
        let mut a = plan.live.bits();
        let mut b = a;
        let mut near: Vec<Obstacle> = Vec::new();
        let mut held = press(128, 128, 0, 0.0, 0.0);
        let mut left = 0;
        let mut hash = Mix::new();
        let mut bytes: Vec<u8> = Vec::new();
        let start = straight.place();
        let mut road = false;
        let mut said = false;
        for t in 0..plan.secs * STEPS {
            let built = settle(many, ring, a.chunk(), &plan.other);
            self.cost[plan.kind].built += built as u64;
            let p = drive_by(plan, &straight, t, dice, &mut held, &mut left);
            let was = straight;
            let chunk = a.chunk();
            self.bodies[0].soil();
            self.bodies[1].soil();
            let t0 = Instant::now();
            let ok = self.step(0, many, &mut a, &p);
            self.cost[plan.kind].nanos += t0.elapsed().as_nanos() as u64;
            self.cost[plan.kind].steps += 1;
            let ok2 = self.step(1, ring, &mut b, &p);
            match &mut straight {
                Live::Car(c) => c.go(ring, &p, None, &mut near),
                Live::Boat(s) => s.go(ring, &p, &mut near),
                Live::Air(s) => s.go(ring, &p, &mut near),
            }
            met.steps += 1;
            met.unsound += (!ok || !ok2) as u32;
            if a != b {
                met.apart += 1;
                b = a;
            }
            if straight.bits() != a {
                met.bent += 1;
                if !said {
                    said = true;
                    let (mut x, mut y) = (Vec::new(), Vec::new());
                    a.put(&mut x);
                    straight.bits().put(&mut y);
                    let mut k = 0;
                    while k < x.len() && x[k] == y[k] {
                        k += 1;
                    }
                    println!("      ride {}: first bent at step {}, byte {} of the state", plan.name, t, k);
                }
            }
            bytes.clear();
            a.put(&mut bytes);
            self.bytes[plan.kind] = bytes.len();
            for k in 0..bytes.len() {
                hash.word(bytes[k] as u64);
            }
            if (t + 1) % STEPS == 0 {
                println!("      ride {} {:3} s {:016x}", plan.name, (t + 1) / STEPS, hash.get());
            }
            // what it met
            let (x, y, v) = straight.place();
            met.top = met.top.max(v);
            met.far = met.far.max(((x - start.0) * (x - start.0) + (y - start.1) * (y - start.1)).sqrt());
            if a.chunk() != chunk {
                met.chunks += 1;
                met.fast += (v > 300.0) as u32;
            }
            match (&was, &straight) {
                (Live::Car(c0), Live::Car(c1)) => {
                    let lost = c0.state.speed.abs() - c1.state.speed.abs();
                    let turned = c0.state.speed > 80.0 && c1.state.speed < 0.0;
                    let by = ((x - plan.tx) * (x - plan.tx) + (y - plan.ty) * (y - plan.ty)).sqrt();
                    if (lost > 40.0 || turned) && (plan.script != Script::CarAt || by < 450.0) {
                        met.bumps += 1;
                    }
                    let on = ring.base(x, y).1 > 0.0;
                    if t > 0 && on != road {
                        met.edges += 1;
                    }
                    road = on;
                }
                (_, Live::Boat(s)) => {
                    let ground = boats::grounding(ring, s.kind, x, y, s.state.angle);
                    met.stuck += (ground > 0.0 && s.state.stuck > 0.8) as u32;
                    if ground > 0.0 || s.state.stuck > 0.0 {
                        met.aground += 1;
                    } else {
                        met.afloat += 1;
                    }
                }
                (Live::Air(s0), Live::Air(s1)) => {
                    met.rebases += (s0.origin != s1.origin) as u32;
                    let rd = s1.plane.readouts();
                    met.airborne += (!rd.on_ground && !s1.plane.crashed()) as u32;
                    met.stall = met.stall.max(s1.plane.stall_frac);
                    if let Some(h) = s1.plane.heli {
                        met.vrs = met.vrs.max(h.vrs);
                    }
                    met.ended = s1.plane.pos.y;
                    if met.crash == Crash::None && s1.plane.crashed() {
                        met.crashed = s1.plane.pos.y;
                    } else if !s1.plane.crashed() {
                        met.before += (!rd.on_ground) as u32;
                    }
                    met.crash = s1.plane.crash;
                    met.down = rd.on_ground && rd.ground_speed_kmh < 8.0 && !s1.plane.crashed();
                }
                _ => {}
            }
        }
        if let Some(o) = &plan.other {
            take_car(many, o);
            take_car(ring, o);
        }
        met
    }
}

// A thing of a kind round the island's towns with a clear way to it from (x, y) for a car heading `angle`.
pub(crate) fn run_at(many: &mut World, want: &dyn Fn(&Obstacle) -> bool) -> Option<(f64, f64, f64, Obstacle)> {
    let towns = towns_of(&many.seed);
    let mut near: Vec<Obstacle> = Vec::new();
    for q in towns.iter().take(30) {
        let c = [((q.cx as f64) * worldgen::roads::OMT_F / 1000.0).floor() as i32, ((q.cy as f64) * worldgen::roads::OMT_F / 1000.0).floor() as i32];
        many.set_eyes(&[c]);
        many.settle(c[0], c[1], walker::NEAR);
        let list: Vec<Obstacle> = match many.get(c[0], c[1]) {
            Some(i) => many.slots[i].obs.iter().filter(|o| want(o)).map(|o| *o).collect(),
            None => continue,
        };
        for o in list.iter().take(20) {
            for k in 0..16 {
                let angle = (k as f64) * 0.39269908169872414;
                let (dx, dy) = (worldgen::organic_rng::js_cos(angle), worldgen::organic_rng::js_sin(angle));
                let mut clear = true;
                for n in 0..24 {
                    let back = 800.0 - (n as f64) * 24.0;
                    let car = CarState::at(o.x - dx * back, o.y - dy * back, angle);
                    // (the last stretch may touch: it is the thing itself)
                    if back > o.reach() + 100.0 && cardrive::blocked(&car, many, None, &mut near) {
                        clear = false;
                        break;
                    }
                }
                if clear {
                    return Some((o.x - dx * 800.0, o.y - dy * 800.0, angle, *o));
                }
            }
        }
    }
    None
}

// A road near the landing with room on both sides of it: (from, to), from one side across to the other at a slant.
fn roads(many: &mut World, at: (f64, f64)) -> Option<((f64, f64), (f64, f64))> {
    let mut list: Vec<(f64, f64, f64, f64, f64)> = Vec::new();
    if let Some(net) = many.cache.laid(&many.seed) {
        for p in net.pieces.iter() {
            let len = ((p.x2 - p.x1) * (p.x2 - p.x1) + (p.y2 - p.y1) * (p.y2 - p.y1)).sqrt();
            let (mx, my) = ((p.x1 + p.x2) * 0.5, (p.y1 + p.y2) * 0.5);
            let far = (mx - at.0).abs().max((my - at.1).abs());
            if len > 100.0 && far < 60000.0 {
                list.push((far, mx, my, (p.x2 - p.x1) / len, (p.y2 - p.y1) / len));
            }
        }
    }
    list.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut near: Vec<Obstacle> = Vec::new();
    for p in list.iter().take(400) {
        let c = [(p.1 / 1000.0).floor() as i32, (p.2 / 1000.0).floor() as i32];
        many.set_eyes(&[c]);
        many.settle(c[0], c[1], walker::NEAR);
        // half along the road, half across it
        let (dx, dy) = ((p.3 - p.4) * 0.7071067811865476, (p.4 + p.3) * 0.7071067811865476);
        let angle = worldgen::organic_rng::js_atan2(dy, dx);
        let mut clear = true;
        for n in 0..41 {
            let d = -500.0 + (n as f64) * 25.0;
            let car = CarState::at(p.1 + dx * d, p.2 + dy * d, angle);
            if cardrive::blocked(&car, many, None, &mut near) {
                clear = false;
                break;
            }
        }
        if clear && many.base(p.1, p.2).1 > 0.0 {
            return Some(((p.1 - dx * 500.0, p.2 - dy * 500.0), (p.1 + dx * 500.0, p.2 + dy * 500.0)));
        }
    }
    None
}

// The model's origin for a game point, and the point in metres from it (flight.rs's rule).
fn from_origin(x: f64, y: f64) -> ((f64, f64), (f32, f32)) {
    let o = ((x / GU / 256.0 + 0.5).floor() * 256.0, (y / GU / 256.0 + 0.5).floor() * 256.0);
    (o, ((x / GU - o.0) as f32, (y / GU - o.1) as f32))
}

// An An-2 in the air over a game point, `agl` metres over `ground` (game units).
fn flying(at: (f64, f64), ground: f64, agl: f32, heading: f32, speed: f32) -> Aircraft {
    let (o, m) = from_origin(at.0, at.1);
    let mut a = Aircraft::boarded(false, Plane::airborne(Vec3::new(m.0, (ground / GU) as f32 + agl, m.1), heading, speed), o);
    a.player.parking = false;
    a
}

// The rides, and what each has to have met.
pub fn run(check: &mut Check, many: &mut World, ring: &mut World, land: (f64, f64)) -> Rides {
    let mut r = Rides::new();
    let mut dice = Dice { s: 20261226 };
    let mut mets: Vec<(&'static str, usize, Met)> = Vec::new();
    let mut plans: Vec<Plan> = Vec::new();
    let plan = |name: &'static str, kind: usize, script: Script, live: Live, secs: u32| -> Plan { Plan { name: name, kind: kind, script: script, live: live, secs: secs, tx: 0.0, ty: 0.0, heading: 0.0, other: None } };

    // ---- cars
    let find = |many: &mut World, ring: &mut World, at: (f64, f64)| {
        let c = [(at.0 / 1000.0).floor() as i32, (at.1 / 1000.0).floor() as i32];
        settle(many, ring, c, &None);
    };
    match roads(many, land) {
        Some((from, to)) => {
            let angle = worldgen::organic_rng::js_atan2(to.1 - from.1, to.0 - from.0);
            find(many, ring, from);
            let mut p = plan("road", CAR, Script::CarAlong, Live::Car(Car::at(ring, from.0, from.1, angle, SUV)), 20);
            p.tx = to.0 + (to.0 - from.0) * 4.0;
            p.ty = to.1 + (to.1 - from.1) * 4.0;
            plans.push(p);
        }
        None => check.line(false, "rides: a road to drive on"),
    }
    let wall = |o: &Obstacle| o.kind == KIND_BOX && !o.rooftop && !o.prop && o.hu > 60.0;
    let fence = |o: &Obstacle| o.kind == KIND_FENCE && !o.rooftop;
    let targets: [(&'static str, &dyn Fn(&Obstacle) -> bool); 2] = [("wall", &wall), ("fence", &fence)];
    for t in targets {
        match run_at(many, t.1) {
            Some((x, y, angle, o)) => {
                find(many, ring, (x, y));
                let mut p = plan(t.0, CAR, Script::CarAt, Live::Car(Car::at(ring, x, y, angle, SUV)), 12);
                p.tx = o.x;
                p.ty = o.y;
                plans.push(p);
            }
            None => check.line(false, &format!("rides: a {} with a clear way to it", t.0)),
        }
    }
    let home: Option<Airfield> = many.airfield_near(land.0, land.1);
    if let Some(af) = home {
        // flat out down the runway and on
        let from = af.world(af.end * 9000.0, -200.0);
        let angle = worldgen::organic_rng::js_atan2(-af.end * af.dy, -af.end * af.dx);
        find(many, ring, from);
        let mut p = plan("fast", CAR, Script::CarAlong, Live::Car(Car::at(ring, from.0, from.1, angle, SPORTS)), 30);
        p.tx = from.0 - af.end * af.dx * 100000.0;
        p.ty = from.1 - af.end * af.dy * 100000.0;
        plans.push(p);
        // and into another car that stands there
        let at = af.world(af.end * 6000.0, 150.0);
        let from = af.world(af.end * 7500.0, 150.0);
        let angle = worldgen::organic_rng::js_atan2(at.1 - from.1, at.0 - from.0);
        find(many, ring, at);
        let o = cardrive::car_obstacle(&CarState::at(at.0, at.1, angle + 1.2), ring.footing(at.0, at.1), roof_top(SUV));
        find(many, ring, from);
        let mut p = plan("car-box", CAR, Script::CarAt, Live::Car(Car::at(ring, from.0, from.1, angle, SPORTS)), 12);
        p.tx = at.0;
        p.ty = at.1;
        p.other = Some(o);
        plans.push(p);
    }
    // about the landing as the dice have it, every style
    for k in 0..ALL_STYLES {
        let mut at = (land.0, land.1);
        for _try in 0..40 {
            at = (land.0 + (dice.below(4000) as f64) - 2000.0, land.1 + (dice.below(4000) as f64) - 2000.0);
            find(many, ring, at);
            let mut near: Vec<Obstacle> = Vec::new();
            if !cardrive::blocked(&CarState::at(at.0, at.1, 0.0), ring, None, &mut near) {
                break;
            }
        }
        let angle = (dice.below(6283) as f64) * 0.001;
        let name = ["dice-sedan", "dice-style-1", "dice-style-2", "dice-style-3", "dice-style-4", "dice-style-5", "dice-style-6", "dice-style-7"][k % 8];
        plans.push(plan(name, CAR, Script::CarDice, Live::Car(Car::at(ring, at.0, at.1, angle, k as u8)), 30));
    }

    // ---- boats: from the beach at the landing
    let mut shore = land;
    let mut up = (0.0, 0.0);
    for _k in 0..400 {
        up = worldgen::island::inland(&many.seed, shore.0, shore.1);
        shore = (shore.0 - up.0 * 50.0, shore.1 - up.1 * 50.0);
        if worldgen::island::sea_depth(&many.seed, shore.0, shore.1) > 0.0 {
            break;
        }
    }
    let out = (shore.0 - up.0 * 20000.0, shore.1 - up.1 * 20000.0);
    let heading = worldgen::organic_rng::js_atan2(-up.1, -up.0);
    for kind in [MOTOR, ROW, FERRY] {
        let mut at = shore;
        for _k in 0..100 {
            find(many, ring, at);
            if boats::grounding(ring, kind, at.0, at.1, heading) == 0.0 {
                break;
            }
            at = (at.0 - up.0 * 25.0, at.1 - up.1 * 25.0);
        }
        let name = if kind == MOTOR { "surf" } else if kind == ROW { "oars" } else { "ferry" };
        let mut p = plan(name, BOAT, Script::BoatSurf, Live::Boat(Boat::at(at.0, at.1, heading, kind)), 50);
        p.tx = out.0;
        p.ty = out.1;
        p.heading = heading as f32;
        plans.push(p);
        let dice_name = if kind == MOTOR { "dice-motor" } else if kind == ROW { "dice-row" } else { "dice-ferry" };
        plans.push(plan(dice_name, BOAT, Script::BoatDice, Live::Boat(Boat::at(at.0, at.1, heading, kind)), 30));
    }

    for kind in [MOTOR, ROW] {
        let ashore = heading + 3.141592653589793;
        let mut at = shore;
        for _k in 0..100 {
            find(many, ring, at);
            if boats::grounding(ring, kind, at.0, at.1, ashore) > 0.0 {
                break;
            }
            at = (at.0 + up.0 * 5.0, at.1 + up.1 * 5.0);
        }
        let name = if kind == MOTOR { "beached" } else { "beached-row" };
        plans.push(plan(name, BOAT, Script::Beached, Live::Boat(Boat::at(at.0, at.1, ashore, kind)), 20));
    }

    // ---- the aircraft
    if let Some(af) = home {
        let (tx, ty) = (-af.end * af.dx, -af.end * af.dy);
        let ht = atan2(tx as f32, -(ty as f32));
        let start = af.world(af.end * 9200.0, 0.0);
        find(many, ring, start);
        let ground = ring.footing(start.0, start.1);
        let (o, m) = from_origin(start.0, start.1);
        let mut p = plan("take-off", WINGS, Script::Take, Live::Air(Aircraft::boarded(false, Plane::parked(m.0, m.1, ht, (ground / GU) as f32), o)), 62);
        p.heading = ht;
        plans.push(p);

        let td = af.world(af.end * 5000.0, 0.0);
        let from = (td.0 - tx * 400.0 * GU, td.1 - ty * 400.0 * GU);
        let mut air = flying(from, af.alt, 25.0, ht, 34.0);
        air.plane.flaps = 1.0;
        air.flaps = 1.0;
        air.player.lever = 0.35;
        let mut p = plan("landing", WINGS, Script::Final, Live::Air(air), 45);
        p.heading = ht;
        p.tx = td.0;
        p.ty = td.1;
        plans.push(p);

        plans.push(plan("stall", WINGS, Script::Stall, Live::Air(flying(start, af.alt, 250.0, ht, 34.0)), 20));
        let mut hard = flying(td, af.alt, 3.0, ht, 28.0);
        hard.player.lever = 0.0;
        hard.plane.vel.y = -7.0;
        plans.push(plan("hard-landing", WINGS, Script::Drop, Live::Air(hard), 10));

        let spot = flight::spot(&af, true);
        find(many, ring, spot);
        let mut tour = plan("heli", HELI, Script::Tour, Live::Air(Aircraft::parked(ring, &af, true)), 96);
        tour.tx = spot.0;
        tour.ty = spot.1;
        plans.push(tour);
        let ground = ring.footing(spot.0, spot.1);
        let (o, m) = from_origin(spot.0, spot.1);
        let mut h = Plane::helicopter(m.0, m.1, ht, (ground / GU) as f32);
        h.pos.y += 150.0;
        h.vel.y = -8.0;
        h.running = true;
        h.rpm = 327.0;
        h.wheel_load = [0.0, 0.0, 0.0];
        if let Some(mut s) = h.heli {
            s.skid_contact = false;
            s.collective = 0.7;
            s.collective_cmd = 0.7;
            s.lever = 0.2;
            h.heli = Some(s);
        }
        plans.push(plan("heli-sink", HELI, Script::Ring, Live::Air(Aircraft::boarded(true, h, o)), 20));
    } else {
        check.line(false, "rides: an airfield");
    }
    if let Some(af) = home {
        // across the runway and the apron, at the hangar
        let h = af.hangar();
        let target = af.world(h[0], h[1]);
        let from = af.world(h[0], -h[1]);
        let (dx, dy) = (target.0 - from.0, target.1 - from.1);
        let ht = atan2(dx as f32, -(dy as f32));
        find(many, ring, from);
        plans.push(plan("into-the-hangar", WINGS, Script::Into, Live::Air(flying(from, af.alt, 6.0, ht, 36.0)), 8));
        // and anything at all, high up
        let (o, m) = from_origin(from.0, from.1);
        plans.push(plan("dice-An-2", WINGS, Script::AirDice, Live::Air(flying(from, af.alt, 300.0, ht, 40.0)), 30));
        let mut h = Plane::helicopter(m.0, m.1, ht, (af.alt / GU) as f32);
        h.pos.y += 200.0;
        h.running = true;
        h.rpm = 327.0;
        h.wheel_load = [0.0, 0.0, 0.0];
        if let Some(mut s) = h.heli {
            s.skid_contact = false;
            s.collective = 0.5;
            s.collective_cmd = 0.5;
            h.heli = Some(s);
        }
        plans.push(plan("dice-helicopter", HELI, Script::AirDice, Live::Air(Aircraft::boarded(true, h, o)), 30));
        // what a vehicle nobody has touched is: made from the seed
        for rotor in [false, true] {
            find(many, ring, flight::spot(&af, rotor));
            let mut bytes: Vec<u8> = Vec::new();
            Aircraft::parked(ring, &af, rotor).ride().put(&mut bytes);
            let mut m = Mix::new();
            for k in 0..bytes.len() {
                m.word(bytes[k] as u64);
            }
            println!("      parked {} {:016x}", NAMES[rotor as usize], m.get());
        }
    }

    for p in plans.iter() {
        let met = r.ride(many, ring, p, &mut dice);
        println!(
            "      ride {}: {} steps, {:.0} m out, {} chunk borders, top {:.0} units/s, bumps {}, road edges {}, afloat {}, aground or held {}, shoved {}, airborne {}, origin moved {}, in the air before a crash {}, fallen {:.1} m, crash {}",
            p.name, met.steps, met.far * 0.03, met.chunks, met.top, met.bumps, met.edges, met.afloat, met.aground, met.stuck, met.airborne, met.rebases, met.before, met.crashed - met.ended, met.crash.name()
        );
        mets.push((p.name, p.kind, met));
    }

    for kind in 0..4 {
        let (mut n, mut apart, mut bent, mut unsound) = (0, 0, 0, 0);
        for m in mets.iter().filter(|m| m.1 == kind) {
            n += m.2.steps;
            apart += m.2.apart;
            bent += m.2.bent;
            unsound += m.2.unsound;
        }
        check.line(n > 0 && apart == 0, &format!("{}: the server's world and a client's agree on every step ({} of {} apart)", NAMES[kind], apart, n));
        check.line(bent == 0, &format!("{}: put into bits and back it goes as one that never was ({} apart)", NAMES[kind], bent));
        check.line(unsound == 0, &format!("{}: every step ends in a sound state", NAMES[kind]));
    }
    let of = |name: &str| -> Met {
        for m in mets.iter() {
            if m.0 == name {
                return m.2;
            }
        }
        Met::new()
    };
    check.line(of("road").edges >= 2, "a car went over a road's edge and back");
    check.line(of("wall").bumps >= 1, "and into a wall");
    check.line(of("fence").bumps >= 1, "and into a fence");
    check.line(of("car-box").bumps >= 1, "and into another car's box");
    check.line(of("fast").fast >= 10, "and over chunk borders at speed");
    check.line(of("surf").aground > 30 && of("surf").afloat > 300 && of("surf").far > 1500.0, "the motor boat went out through the shallows and was stopped at the shore again");
    check.line(of("beached").stuck > 30 && of("beached").far > 200.0 && of("beached-row").stuck > 30, "boats on the sand were pushed at until they were shoved, and astern");
    check.line(of("take-off").airborne > 30 * STEPS && of("take-off").rebases >= 2 && of("take-off").crash == Crash::None, "the An-2 took off, turned and flew, over shifts of its origin");
    check.line(of("landing").down, "and landed and stopped");
    check.line(of("stall").stall > 0.6, "and stalled");
    check.line(of("hard-landing").crash != Crash::None, "and was put down too hard");
    let hit = of("into-the-hangar");
    check.line(hit.crash == Crash::Obstacle && hit.before >= 15 && hit.crashed - hit.ended > 0.5, "and flew into the hangar, and the wreck fell");
    check.line(of("heli").airborne > 30 * STEPS && of("heli").down && of("heli").rebases >= 1, "the helicopter took off, flew about and landed");
    check.line(of("heli-sink").vrs > 0.2 && of("heli-sink").crash != Crash::None, "and came down in its own sink, and crashed");
    println!("      a car's state {} bytes, a boat's {}, an An-2's or a helicopter's {}", r.bytes[CAR], r.bytes[BOAT], r.bytes[WINGS]);
    r
}

// Aircraft that somebody has left (ride::fly_on): they fly on with nobody at the stick, come down and come to rest; one whose stick somebody
// takes in time flies on under it. On both worlds, through the bytes and back in every step, beside one that never is put into bits.
pub fn adrift(check: &mut Check, many: &mut World, ring: &mut World, land: (f64, f64)) {
    let af = match many.airfield_near(land.0, land.1) {
        Some(af) => af,
        None => {
            check.line(false, "aircraft left alone: an airfield");
            return;
        }
    };
    let ht = atan2((-af.end * af.dx) as f32, (af.end * af.dy) as f32);
    let high = |agl: f32| -> Aircraft { flying((af.cx, af.cy), af.alt, agl, ht, 42.0) };
    let hover = |agl: f32| -> Aircraft {
        let (o, m) = from_origin(af.cx, af.cy);
        let mut h = Plane::helicopter(m.0, m.1, ht, (af.alt / GU) as f32);
        h.pos.y += agl;
        h.running = true;
        h.rpm = 327.0;
        h.wheel_load = [0.0, 0.0, 0.0];
        if let Some(mut s) = h.heli {
            s.skid_contact = false;
            s.collective = 0.5;
            s.collective_cmd = 0.5;
            h.heli = Some(s);
        }
        Aircraft::boarded(true, h, o)
    };
    settle(many, ring, [(af.cx / 1000.0).floor() as i32, (af.cy / 1000.0).floor() as i32], &None);
    // (the name, how it starts, the seconds that somebody holds the stick from and to, the longest that it may take)
    let spot = flight::spot(&af, false);
    settle(many, ring, [(spot.0 / 1000.0).floor() as i32, (spot.1 / 1000.0).floor() as i32], &None);
    let stood = Aircraft::parked(ring, &af, false);
    let plans: [(&'static str, Aircraft, u32, u32, u32); 5] = [
        ("an An-2 left at 300 m", high(300.0), 0, 0, 400),
        ("an An-2 whose stick is taken after 15 s, for 20", high(300.0), 15, 35, 400),
        ("a helicopter left at 250 m", hover(250.0), 0, 0, 90),
        ("a helicopter whose stick is taken after 1 s, for 5", hover(400.0), 1, 6, 120),
        ("an An-2 left where it stands", stood, 0, 0, 5),
    ];
    let (mut steps, mut apart, mut bent, mut lost) = (0u32, 0u32, 0u32, 0u32);
    let mut near: Vec<Obstacle> = Vec::new();
    let press = press(128, 128, 0, 0.0, 0.0);
    for p in plans {
        let mut straight = p.1;
        let mut alone = 0u16;
        let mut a = Flown { air: p.1.ride(), alone: 0 };
        let mut b = a;
        let mut hash = Mix::new();
        let mut t = 0;
        let mut rests = false;
        let (mut low, mut held_ok) = (f32::MAX, true);
        while !rests && t < p.4 * STEPS {
            settle(many, ring, a.air.chunk(), &None);
            let hand = t >= p.2 * STEPS && t < p.3 * STEPS;
            let pressed = if hand { Some(&press) } else { None };
            let one = ride::fly_on(many, &mut a, pressed, &mut near);
            let two = ride::fly_on(ring, &mut b, pressed, &mut near);
            if hand {
                if alone > 0 {
                    straight.take();
                }
                straight.go(ring, &press, &mut near);
                alone = 0;
            } else {
                straight.coast(ring, alone, &mut near);
                alone += 1;
            }
            steps += 1;
            t += 1;
            if a != b || one != two {
                apart += 1;
                b = a;
            }
            bent += (straight.ride() != a.air || alone != a.alone) as u32;
            let mut bytes: Vec<u8> = Vec::new();
            a.put(&mut bytes);
            match Flown::get(&bytes) {
                Some(back) => {
                    let mut again: Vec<u8> = Vec::new();
                    back.put(&mut again);
                    lost += (again != bytes || Flown::get(&bytes[1..]).is_some()) as u32;
                    a = back;
                }
                None => lost += 1,
            }
            for k in 0..bytes.len() {
                hash.word(bytes[k] as u64);
            }
            low = low.min(straight.plane.readouts().altitude_agl);
            held_ok = held_ok && !(hand && straight.plane.crashed());
            rests = one == Some(true);
            if t % (5 * STEPS) == 0 {
                println!("      {} {:3} s {:016x}", p.0, t / STEPS, hash.get());
            }
        }
        let still = straight.plane.vel.length_sq() == 0.0 && straight.plane.omega.length_sq() == 0.0;
        println!("      {}: at rest after {} steps, {}, {:016x}", p.0, t, straight.plane.crash_reason().name(), hash.get());
        check.line(rests && still && held_ok, &format!("{} comes to rest", p.0));
        if p.4 == 5 {
            check.line(t == 1 && !straight.plane.crashed(), "and at once, in one piece");
        } else {
            check.line(t > 5 * STEPS && low < 5.0, &format!("and came all the way down first ({:.0} s)", t as f32 / STEPS as f32));
        }
    }
    check.line(steps > 0 && apart == 0, &format!("aircraft left alone: the server's world and a client's agree on every step ({} of {} apart)", apart, steps));
    check.line(bent == 0 && lost == 0, &format!("aircraft left alone: through the bytes and back they go as one that never was ({} apart, {} lost)", bent, lost));
}

// Jumps over the landing, over towns and off the shore, pressed by dice: free fall in every posture, the parachute pulled or (every
// other one) left to the device, turns and flares, down onto the ground, roofs and water. The last ones never pull it: spread out,
// straight down onto a house.
pub fn dives(check: &mut Check, many: &mut World, ring: &mut World, land: (f64, f64)) {
    let mut dice = Dice { s: 20261227 };
    let towns = towns_of(&many.seed);
    let (mut steps, mut apart, mut bent, mut unsound) = (0u32, 0u32, 0u32, 0u32);
    let (mut on, mut auto_opened, mut flared, mut aloft) = ([0u32; 3], 0u32, 0u32, 0u32);
    let mut size = 0;
    let mut bare = 0;
    for n in 0..53u32 {
        let falls = n >= 45;
        let mercy = !falls && n % 2 == 0;
        let spread = |dice: &mut Dice, r: u32| (dice.below(2 * r) as f64) - (r as f64);
        let mut at = land;
        if n % 3 == 1 {
            let q = &towns[(n as usize * 7) % towns.len()];
            at = ((q.cx as f64) * worldgen::roads::OMT_F, (q.cy as f64) * worldgen::roads::OMT_F);
        } else if n % 3 == 2 {
            let up = worldgen::island::inland(&many.seed, land.0, land.1);
            at = (land.0 - up.0 * 40000.0, land.1 - up.1 * 40000.0);
        }
        let (mut x, mut y) = (at.0 + spread(&mut dice, 1500), at.1 + spread(&mut dice, 1500));
        if falls {
            let q = &towns[(n as usize * 5) % towns.len()];
            let c = [((q.cx as f64) * worldgen::roads::OMT_F / 1000.0).floor() as i32, ((q.cy as f64) * worldgen::roads::OMT_F / 1000.0).floor() as i32];
            settle(many, ring, c, &None);
            if let Some(i) = many.get(c[0], c[1]) {
                if let Some(o) = many.slots[i].obs.iter().find(|o| o.kind == KIND_BOX && !o.rooftop && !o.prop && o.hu > 100.0 && o.hv > 100.0) {
                    x = o.x;
                    y = o.y;
                }
            }
        }
        settle(many, ring, [(x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32], &None);
        let up = many.footing(x, y).max(many.water(x, y)) + (200.0 + dice.below(250) as f64) * GU;
        let vel = if falls { [0.0, 0.0, 0.0] } else { [spread(&mut dice, 50), spread(&mut dice, 50), spread(&mut dice, 8)] };
        let mut straight = Dive::new(x, y, up, vel, (dice.below(6283) as f32) * 0.001);
        let mut a = DiveRide::of(&straight);
        let mut b = a;
        let pull_at = 20 + dice.below(100); // steps, for those without the device
        let mut held = press(128, 128, 0, 0.0, 0.0);
        let mut left = 0;
        let mut hash = Mix::new();
        let mut end = None;
        let mut t = 0;
        while end.is_none() && t < 200 * STEPS {
            settle(many, ring, a.chunk(), &None);
            if left == 0 {
                left = 10 + dice.below(60);
                held.ahead = [128, 128, 255, 0][dice.below(4) as usize];
                held.aside = [128, 128, 255, 0][dice.below(4) as usize];
                held.yaw = dice.below(65536) as u16;
                held.pitch = dice.below(32769) as u16;
            }
            left -= 1;
            if falls {
                held = press(0, 128, 0, 0.0, 0.0);
            }
            held.held = if !mercy && !falls && t >= pull_at { ride::OPEN } else { 0 };
            let fell = a.state == skydive::FALLS;
            let (mut e1, mut e2) = (None, None);
            unsound += !ride::dive(many, &mut a, &held, mercy, &mut e1) as u32;
            unsound += !ride::dive(ring, &mut b, &held, mercy, &mut e2) as u32;
            end = skydive::step(&mut straight, ring, &ride::pull_of(&held, mercy));
            steps += 1;
            t += 1;
            if a != b || e1 != e2 {
                apart += 1;
                b = a;
            }
            bent += (straight != a.dive() || DiveRide::of(&straight) != a || end != e1) as u32;
            auto_opened += (mercy && fell && a.state == skydive::OPENS) as u32;
            flared += (straight.flare == 0.0) as u32;
            let mut bytes: Vec<u8> = Vec::new();
            a.put(&mut bytes);
            size = bytes.len();
            unsound += (DiveRide::get(&bytes) != Some(a)) as u32;
            for k in 0..bytes.len() {
                hash.word(bytes[k] as u64);
            }
            if t % (5 * STEPS) == 0 {
                println!("      dive {} {:3} s {:016x}", n, t / STEPS, hash.get());
            }
        }
        match end {
            Some(l) => {
                on[(l.on as usize).min(2)] += 1;
                bare += (l.canopy == 0.0 && l.down > 40.0) as u32;
                println!("      dive {}: {} steps, down on {} at {:.2} m/s, {:.2} ahead, canopy {:.2}, {:016x}", n, t, ["the ground", "a roof", "the water"][(l.on as usize).min(2)], l.down, l.ahead, l.canopy, hash.get());
            }
            None => aloft += 1,
        }
    }
    check.line(steps > 0 && apart == 0, &format!("dives: the server's world and a client's agree on every step ({} of {} apart)", apart, steps));
    check.line(bent == 0, &format!("dives: put into bits and back it goes as one that never was ({} apart)", bent));
    check.line(unsound == 0 && aloft == 0, "dives: every step ends in a sound state, and every dive on something");
    check.line(on[0] >= 5 && on[1] >= 6 && on[2] >= 5 && bare >= 8 && auto_opened >= 10 && flared >= 10, &format!("they came down on the ground ({}), on roofs ({}) and on water ({}), {} of them without a canopy; the device opened for {}, and there were {} flares", on[0], on[1], on[2], bare, auto_opened, flared));
    println!("      a dive's state {} bytes", size);
}

// Rides on bicycles, from where the seed stands them in towns and from the landing down to the sea, pressed by dice, mostly ahead: roads, grass,
// sand, kerbs, walls and fences. Who has come off rides on from there.
pub fn bicycles(check: &mut Check, many: &mut World, ring: &mut World, land: (f64, f64)) {
    let mut dice = Dice { s: 20261228 };
    let towns = towns_of(&many.seed);
    let (mut steps, mut apart, mut bent, mut unsound) = (0u32, 0u32, 0u32, 0u32);
    let (mut asked, mut stood, mut other) = (0u32, 0u32, 0u32);
    let (mut thrown, mut stopped, mut fell, mut chunks, mut wet, mut fast) = (0u32, 0u32, 0u32, 0u32, 0u32, 0.0f64);
    let mut size = 0;
    let (mut near, mut near2): (Vec<Obstacle>, Vec<Obstacle>) = (Vec::new(), Vec::new());
    let (mut here, mut there): (Vec<Placed>, Vec<Placed>) = (Vec::new(), Vec::new());
    for n in 0..24u32 {
        let seaward = n % 4 == 3;
        let mut start = None;
        if !seaward {
            // the first that stands round a town's middle: both worlds have to name the same ones
            let q = &towns[(n as usize * 7) % towns.len()];
            let mid = [((q.cx as f64) * worldgen::roads::OMT_F / 1000.0).floor() as i32, ((q.cy as f64) * worldgen::roads::OMT_F / 1000.0).floor() as i32];
            for k in 0..25 {
                let c = [mid[0] + k % 5 - 2, mid[1] + k / 5 - 2];
                settle(many, ring, c, &None);
                let (one, two) = (bikes::bikes_in(many, c[0], c[1], &mut here), bikes::bikes_in(ring, c[0], c[1], &mut there));
                asked += 1;
                stood += here.len() as u32;
                let same = one && two && here.len() == there.len() && here.iter().zip(there.iter()).all(|(a, b)| a.x == b.x && a.y == b.y && a.angle == b.angle && a.n == b.n && a.kind == b.kind && a.paint == b.paint);
                other += !same as u32;
                if start.is_none() && here.len() > 0 {
                    start = Some((here[0].x, here[0].y, here[0].angle));
                }
            }
        }
        let up = worldgen::island::inland(&many.seed, land.0, land.1);
        let to_sea = atan2(-up.1 as f32, -up.0 as f32) as f64;
        // (from a little above the water's edge)
        let (mut sx, mut sy) = (land.0 + (dice.below(400) as f64) - 200.0, land.1 + (dice.below(400) as f64) - 200.0);
        let mut far = 0;
        while far < 2000 && worldgen::island::sea_depth(&many.seed, sx, sy) < -500.0 {
            sx -= up.0 * 50.0;
            sy -= up.1 * 50.0;
            far += 1;
        }
        let (x, y, angle) = start.unwrap_or((sx, sy, to_sea));
        settle(many, ring, [(x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32], &None);
        let mut straight = BikeState::at(ring, x, y, angle);
        // two begin in the air: one comes down softly, one so hard that the rider comes off
        let high = if n == 4 { 30.0 } else if n == 5 { 90.0 } else { 0.0 };
        straight.z += high;
        let mut first = BikeState::at(many, x, y, angle);
        first.z += high;
        let mut a = BikeRide::of(&first);
        let mut b = a;
        let mut held = press(255, 128, 0, 0.0, 0.0);
        let mut left = 45;
        let mut hash = Mix::new();
        for t in 1..60 * STEPS + 1 {
            let c = a.chunk();
            settle(many, ring, c, &None);
            if left == 0 {
                left = 10 + dice.below(60);
                held.ahead = [255, 255, 255, 255, 128, 0][dice.below(6) as usize];
                held.aside = if seaward && t < 20 * STEPS { 128 } else { [128, 128, 128, 255, 0][dice.below(5) as usize] };
                held.held = if dice.below(2) == 0 { walker::SPRINT } else { 0 };
            }
            left -= 1;
            let was = a.state().speed;
            let (mut e1, mut e2) = (None, None);
            unsound += !ride::pedal(many, &mut a, &held, &mut near, &mut e1) as u32;
            unsound += !ride::pedal(ring, &mut b, &held, &mut near2, &mut e2) as u32;
            let (next, e3) = bikes::ride_step(&straight, &held, ring, None, &mut near2);
            straight = next;
            steps += 1;
            if a != b || e1 != e2 {
                apart += 1;
                b = a;
            }
            bent += (BikeRide::of(&straight) != a || e3 != e1) as u32;
            let s = a.state();
            thrown += e1.is_some() as u32;
            stopped += (e1.is_none() && was > 1.0 && s.speed == 0.0 && held.ahead == 255) as u32;
            fell += (s.vz < 0.0) as u32;
            chunks += (a.chunk() != c) as u32;
            wet += (many.water_over(s.x, s.y) > 0.0) as u32;
            fast = fast.max(s.speed);
            if (e1.is_some() || s.speed == 0.0) && left > 20 {
                // back from it a little, turning
                held = press(0, if dice.below(2) == 0 { 0 } else { 255 }, 0, 0.0, 0.0);
                left = 20;
            }
            let mut bytes: Vec<u8> = Vec::new();
            a.put(&mut bytes);
            size = bytes.len();
            for k in 0..bytes.len() {
                hash.word(bytes[k] as u64);
            }
            if t % (10 * STEPS) == 0 {
                println!("      bicycle {} {:3} s {:016x}", n, t / STEPS, hash.get());
            }
        }
    }
    check.line(steps > 0 && apart == 0, &format!("bicycles: the server's world and a client's agree on every step ({} of {} apart)", apart, steps));
    check.line(bent == 0, &format!("bicycles: put into bits and back it goes as one that never was ({} apart)", bent));
    check.line(unsound == 0, "bicycles: every step ends in a sound state");
    check.line(stood >= 10 && other == 0, &format!("bicycles: both worlds name the same ones that stand there ({} in {} chunks, {} chunks apart)", stood, asked, other));
    check.line(
        thrown >= 5 && stopped >= 10 && chunks >= 50 && fell > 0 && wet > 0 && fast > 11.0 * bikes::U, // (pedalled hard on a road: grass gives 10.5)
        &format!("they came off {} times, were stopped {} times, went over {} chunk borders, fell for {} steps, stood in water for {}, and did {:.1} m/s at the most", thrown, stopped, chunks, fell, wet, fast / bikes::U),
    );
    println!("      a bicycle's state {} bytes", size);
}

// For `stepcheck times`: what a step costs and how many chunks it asks for, and how many a server with a view of VIEW chunks would
// build a second for a vehicle going straight at its top speed.
pub fn times(r: &Rides, names: &str, view: i32) {
    for kind in 0..4 {
        let c = r.cost[kind];
        let secs = (c.steps as f64) / (STEPS as f64);
        eprintln!("a step of a {}: {:.1} us over {} steps; settle built {:.1} chunks a second of ride", NAMES[kind], c.nanos as f64 / 1000.0 / (c.steps as f64), c.steps, c.built as f64 / secs);
    }
    // (cost: a world of its own for each, so that nothing is there already)
    for v in [("sports car", 780.0), ("motor boat", boats::MOTOR_SPEED), ("An-2", 2200.0), ("helicopter", 2175.0)] {
        for dir in [(1.0, 0.0), (0.7071067811865476, 0.7071067811865476)] {
            let mut w = World::for_many(names, view);
            w.pictures = false;
            walker::dress(&mut w);
            w.set_eyes(&[[0, 0]]);
            w.stream_many(0, 100000);
            let plans = w.plans_made;
            let (mut built, mut settled) = (0, 0);
            let secs = 20;
            let t0 = Instant::now();
            for t in 1..secs * STEPS + 1 {
                let s = (t as f64) * v.1 / (STEPS as f64);
                let c = [(s * dir.0 / 1000.0).floor() as i32, (s * dir.1 / 1000.0).floor() as i32];
                w.set_eyes(&[c]);
                settled += w.settle(c[0], c[1], walker::NEAR);
                built += w.stream_many(0, 100000);
            }
            eprintln!(
                "{} at {:.0} units/s {}: {:.1} chunks a second ({:.1} of them in the step's own settle), {:.1} house plans a second, {:.2} s of building for a second",
                v.0,
                v.1,
                if dir.1 == 0.0 { "east" } else { "south-east" },
                (settled as f64 + built as f64) / secs as f64,
                settled as f64 / secs as f64,
                (w.plans_made - plans) as f64 / secs as f64,
                t0.elapsed().as_secs_f64() / secs as f64
            );
        }
    }
}
