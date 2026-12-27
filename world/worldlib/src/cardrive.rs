// cardrive - how a car moves: stepCar of the ZombieGame JavaScript game (public/vehicles.js) with the car's DRIVE constants and no
// fuel, and around it what this world adds: the handbrake, what stops a car (the obstacles of obstacle.rs, water, the aeroplane), and
// the car's pose on the ground.
//
// Positions are world game units, `angle` is the heading in the x, y plane (0 east, growing towards +y, which is south) and `steer`
// is the wheel, -1 to 1; a positive wheel turns towards smaller angles, which is to the driver's left. step_free is the original's
// arithmetic in f64 with V8's own sine and cosine (worldgen::organic_rng), so it agrees with the JavaScript to the last bit.

use fang::math::atan2;
use worldgen::organic_rng::{js_cos, js_sin};

use crate::carmodel::{AMBULANCE, POLICE, SPORTS, SUV, TRUCK};
use crate::flight::Flight;
use crate::obstacle::{Obstacle, KIND_CAR, KIND_FENCE, KIND_LOG, KIND_POLE, KIND_TRUNK};
use crate::world::World;

pub const ACCEL: f64 = 420.0;
pub const MAX_SPEED: f64 = 600.0;
pub const REVERSE_MAX: f64 = 140.0;
pub const BRAKE: f64 = 700.0;
pub const COAST: f64 = 300.0;
pub const STEER_RATE: f64 = 2.2;
pub const STEER_SPEED: f64 = 200.0;
pub const STEER_IN: f64 = 2.5;
pub const STEER_OUT: f64 = 5.0;
pub const HIGH_SPEED_GRIP: f64 = 0.45;

// Per-style handling parameters. Default matches ZombieGame's exact DRIVE constants above.
#[derive(Clone, Copy)]
pub struct VehicleSpec {
    pub accel: f64,
    pub max_speed: f64,
    pub reverse_max: f64,
    pub brake: f64,
    pub coast: f64,
    pub steer_rate: f64,
    pub steer_speed: f64,
    pub steer_in: f64,
    pub steer_out: f64,
    pub high_speed_grip: f64,
}

pub fn vehicle_spec(style: u8) -> VehicleSpec {
    match style {
        SPORTS => VehicleSpec {
            accel: 560.0,
            max_speed: 780.0,
            reverse_max: 160.0,
            brake: 840.0,
            coast: 280.0,
            steer_rate: 2.55,
            steer_speed: 190.0,
            steer_in: 3.2,
            steer_out: 5.8,
            high_speed_grip: 0.35,
        },
        POLICE => VehicleSpec {
            accel: 500.0,
            max_speed: 700.0,
            reverse_max: 155.0,
            brake: 800.0,
            coast: 290.0,
            steer_rate: 2.40,
            steer_speed: 195.0,
            steer_in: 2.9,
            steer_out: 5.4,
            high_speed_grip: 0.40,
        },
        AMBULANCE => VehicleSpec {
            accel: 470.0,
            max_speed: 660.0,
            reverse_max: 145.0,
            brake: 750.0,
            coast: 290.0,
            steer_rate: 2.25,
            steer_speed: 200.0,
            steer_in: 2.6,
            steer_out: 5.0,
            high_speed_grip: 0.42,
        },
        SUV => VehicleSpec {
            accel: 460.0,
            max_speed: 580.0,
            reverse_max: 145.0,
            brake: 740.0,
            coast: 310.0,
            steer_rate: 2.35,
            steer_speed: 190.0,
            steer_in: 2.7,
            steer_out: 5.2,
            high_speed_grip: 0.42,
        },
        TRUCK => VehicleSpec {
            accel: 310.0,
            max_speed: 480.0,
            reverse_max: 120.0,
            brake: 560.0,
            coast: 240.0,
            steer_rate: 1.85,
            steer_speed: 220.0,
            steer_in: 2.1,
            steer_out: 4.4,
            high_speed_grip: 0.50,
        },
        _ => VehicleSpec {
            accel: ACCEL,
            max_speed: MAX_SPEED,
            reverse_max: REVERSE_MAX,
            brake: BRAKE,
            coast: COAST,
            steer_rate: STEER_RATE,
            steer_speed: STEER_SPEED,
            steer_in: STEER_IN,
            steer_out: STEER_OUT,
            high_speed_grip: HIGH_SPEED_GRIP,
        },
    }
}

pub const HALF_LENGTH: f64 = 90.0;
pub const HALF_WIDTH: f64 = 45.0;
pub const KMH_PER_SPEED: f64 = 0.108; // a unit is 3 cm: units a second to km/h
const SUBSTEP: f32 = 0.02; // a long frame is driven in pieces no longer than this, seconds
const REACH: f64 = 101.0; // the farthest a point of a car is from its middle

#[derive(Clone, Copy)]
pub struct CarState {
    pub x: f64,
    pub y: f64,
    pub angle: f64,
    pub speed: f64,
    pub steer: f64,
}

impl CarState {
    pub fn at(x: f64, y: f64, angle: f64) -> CarState {
        CarState { x: x, y: y, angle: angle, speed: 0.0, steer: 0.0 }
    }
}

// The car-local point (lx forward, ly to the side) of a car at (x, y) heading `angle`, in the world (localToWorld).
pub fn world_point(car: &CarState, lx: f64, ly: f64) -> (f64, f64) {
    let c = js_cos(car.angle);
    let s = js_sin(car.angle);
    (car.x + lx * c - ly * s, car.y + lx * s + ly * c)
}

fn sign(v: f64) -> f64 {
    if v > 0.0 {
        1.0
    } else if v < 0.0 {
        -1.0
    } else {
        0.0
    }
}

// One step of the car with nothing in its way (stepCar up to its collision test). `throttle` and `steer` are -1 to 1.
pub fn step_free(car: &CarState, throttle: f64, steer: f64, dt: f64) -> CarState {
    let t = throttle.min(1.0).max(-1.0);
    let st = steer.min(1.0).max(-1.0);
    let mut speed = car.speed;
    if t > 0.0 {
        if speed < 0.0 {
            speed += BRAKE * dt;
            if speed > 0.0 {
                speed = 0.0;
            }
        } else {
            speed += ACCEL * t * dt;
        }
        speed = speed.min(MAX_SPEED.max(car.speed - COAST * dt));
    } else if t < 0.0 {
        if speed > 0.0 {
            speed -= BRAKE * (-t) * dt;
            if speed < 0.0 {
                speed = 0.0;
            }
        } else {
            speed -= ACCEL * (-t) * dt;
        }
        speed = speed.max(-REVERSE_MAX);
    } else {
        // no throttle: coast to a stop
        if speed > 0.0 {
            speed -= COAST * dt;
            if speed < 0.0 {
                speed = 0.0;
            }
        } else if speed < 0.0 {
            speed += COAST * dt;
            if speed > 0.0 {
                speed = 0.0;
            }
        }
    }
    // the wheel eases towards the input (faster back to the middle than out to lock), and grip falls off with speed
    let mut wheel = car.steer;
    let rate = if st == 0.0 || (wheel != 0.0 && sign(st) != sign(wheel)) { STEER_OUT } else { STEER_IN };
    wheel += (-rate * dt).max((rate * dt).min(st - wheel));
    let grip = 1.0 - HIGH_SPEED_GRIP * (speed.abs() / MAX_SPEED).min(1.0);
    let turn = (speed / STEER_SPEED).min(1.0).max(-1.0) * grip;
    let angle = car.angle - wheel * STEER_RATE * turn * dt;
    let c = js_cos(angle);
    let s = js_sin(angle);
    CarState { x: car.x + c * speed * dt, y: car.y + s * speed * dt, angle: angle, speed: speed, steer: wheel }
}

// One step using explicit per-style handling parameters.
pub fn step_free_spec(car: &CarState, spec: &VehicleSpec, throttle: f64, steer: f64, dt: f64) -> CarState {
    let t = throttle.min(1.0).max(-1.0);
    let st = steer.min(1.0).max(-1.0);
    let mut speed = car.speed;
    if t > 0.0 {
        if speed < 0.0 {
            speed += spec.brake * dt;
            if speed > 0.0 {
                speed = 0.0;
            }
        } else {
            speed += spec.accel * t * dt;
        }
        speed = speed.min(spec.max_speed.max(car.speed - spec.coast * dt));
    } else if t < 0.0 {
        if speed > 0.0 {
            speed -= spec.brake * (-t) * dt;
            if speed < 0.0 {
                speed = 0.0;
            }
        } else {
            speed -= spec.accel * (-t) * dt;
        }
        speed = speed.max(-spec.reverse_max);
    } else {
        if speed > 0.0 {
            speed -= spec.coast * dt;
            if speed < 0.0 {
                speed = 0.0;
            }
        } else if speed < 0.0 {
            speed += spec.coast * dt;
            if speed > 0.0 {
                speed = 0.0;
            }
        }
    }
    let mut wheel = car.steer;
    let rate = if st == 0.0 || (wheel != 0.0 && sign(st) != sign(wheel)) { spec.steer_out } else { spec.steer_in };
    wheel += (-rate * dt).max((rate * dt).min(st - wheel));
    let grip = 1.0 - spec.high_speed_grip * (speed.abs() / spec.max_speed).min(1.0);
    let turn = (speed / spec.steer_speed).min(1.0).max(-1.0) * grip;
    let angle = car.angle - wheel * spec.steer_rate * turn * dt;
    let c = js_cos(angle);
    let s = js_sin(angle);
    CarState { x: car.x + c * speed * dt, y: car.y + s * speed * dt, angle: angle, speed: speed, steer: wheel }
}

// Are the brake lamps lit: the handbrake pulled, or the pedal against the way the car is going (step_free's two braking branches)?
pub fn braking(car: &CarState, throttle: f64, handbrake: bool) -> bool {
    handbrake || (throttle < 0.0 && car.speed > 0.0) || (throttle > 0.0 && car.speed < 0.0)
}

// ---------------------------------------------------------------- what a car runs into

// The car's footprint against a rectangle: centre (x, y), unit axis (ux, uy), half extents hu along it and hv across. The separating
// axis test on the two axes of each.
pub fn hits_box(car: &CarState, x: f64, y: f64, ux: f64, uy: f64, hu: f64, hv: f64) -> bool {
    let cx = js_cos(car.angle);
    let cy = js_sin(car.angle);
    let dx = x - car.x;
    let dy = y - car.y;
    // the cosine and sine of the angle between the two rectangles
    let c = (cx * ux + cy * uy).abs();
    let s = (cx * uy - cy * ux).abs();
    if (dx * cx + dy * cy).abs() > HALF_LENGTH + hu * c + hv * s {
        return false;
    }
    if (dy * cx - dx * cy).abs() > HALF_WIDTH + hu * s + hv * c {
        return false;
    }
    if (dx * ux + dy * uy).abs() > hu + HALF_LENGTH * c + HALF_WIDTH * s {
        return false;
    }
    if (dy * ux - dx * uy).abs() > hv + HALF_LENGTH * s + HALF_WIDTH * c {
        return false;
    }
    true
}

// The car's footprint against a circle (a trunk, a rock, the pole): the nearest point of the rectangle, found along the car's axes.
pub fn hits_circle(car: &CarState, x: f64, y: f64, r: f64) -> bool {
    let cx = js_cos(car.angle);
    let cy = js_sin(car.angle);
    let dx = x - car.x;
    let dy = y - car.y;
    let a = ((dx * cx + dy * cy).abs() - HALF_LENGTH).max(0.0);
    let b = ((dy * cx - dx * cy).abs() - HALF_WIDTH).max(0.0);
    a * a + b * b <= r * r
}

pub fn hits_obstacle(car: &CarState, o: &Obstacle) -> bool {
    // what is only overhead (a roof's chimney, a station's canopy) stops no car
    if o.rooftop {
        return false;
    }
    if o.is_box() {
        return hits_box(car, o.x, o.y, o.ux, o.uy, o.hu, o.hv);
    }
    hits_circle(car, o.x, o.y, o.hu)
}

// Does a car at this speed go through it? Of the towns' things: fences, hedges and benches, and posts no higher than a street sign.
pub const SMASH_FROM: f64 = 170.0; // game units a second
pub const SMASH_KEEPS: f64 = 0.86; // of its speed, after each
// A street lamp: a post as thin as a sign's, but higher. It takes a faster car.
pub const LAMP_FROM: f64 = 250.0;
pub fn is_lamp(o: &Obstacle) -> bool {
    let high = o.top - o.z0;
    o.prop && o.kind == KIND_POLE && o.hu < 5.5 && high > 160.0 && high < 180.0
}

// Trees and sheds take one as fast.
pub fn is_heavy(o: &Obstacle) -> bool {
    (o.kind == KIND_TRUNK && o.hu < 14.0) || (o.prop && o.kind == KIND_FENCE && o.top - o.z0 >= 75.0 && o.hu < 60.0)
}

// (A village's hand pump is iron set in stone, and stands: no removal takes it out of the picture.)
pub fn breaks(o: &Obstacle) -> bool {
    let high = o.top - o.z0;
    o.prop && if o.kind == KIND_FENCE { high < 75.0 } else { o.kind == KIND_POLE && o.hu < 11.5 && o.hu != crate::townprops::PUMP_R && high < 100.0 }
}

// The obstacle of a car standing at height z.
pub fn car_obstacle(car: &CarState, z: f64, top: f64) -> Obstacle {
    let mut o = Obstacle::new(KIND_CAR);
    o.x = car.x;
    o.y = car.y;
    o.ux = js_cos(car.angle);
    o.uy = js_sin(car.angle);
    o.hu = HALF_LENGTH;
    o.hv = HALF_WIDTH;
    o.z0 = z - 5.0;
    o.top = z + top;
    o
}

// The nine points of the footprint that water and the aeroplane are tested at (the corners, the middles of the sides, the middle).
fn sample(car: &CarState, k: usize) -> (f64, f64) {
    world_point(car, ((k % 3) as f64 - 1.0) * HALF_LENGTH, ((k / 3) as f64 - 1.0) * HALF_WIDTH)
}

// Can a car knock it down at all, and does it at this speed?
pub fn can_give(o: &Obstacle) -> bool {
    breaks(o) || is_lamp(o) || is_heavy(o)
}

pub fn gives_way(o: &Obstacle, speed: f64) -> bool {
    let v = speed.abs();
    (v >= SMASH_FROM && breaks(o)) || (v > LAMP_FROM && (is_lamp(o) || is_heavy(o)))
}

// What stops a car of a shared world no more than air (docs/design/vehicles.md, "Through fences"), from where it is at the start of a step:
// what gives way to one so fast; what it is in already, for it has knocked that down, whether the lists of what is solid say so yet or not;
// and its own box, which is in them for everybody else while it stands with somebody in it. So a step needs to remember nothing, and is
// the same before and after the server has said that the fence is gone.
#[derive(Clone, Copy)]
pub struct Lets {
    from: CarState,
    own: Option<(u64, u64)>, // where that box stands, as bits
}

impl Lets {
    pub fn new(from: &CarState, own: Option<(u64, u64)>) -> Lets {
        Lets { from: *from, own: own }
    }

    fn through(&self, o: &Obstacle) -> bool {
        if o.kind == KIND_CAR {
            return self.own == Some((o.x.to_bits(), o.y.to_bits()));
        }
        can_give(o) && (gives_way(o, self.from.speed) || hits_obstacle(&self.from, o))
    }
}

// The floor of a house a car may be in.
#[derive(Clone, Copy)]
pub struct Floor {
    pub x: f64, // its lot's middle and front, which give the house's frame (housewalk::to_local),
    pub y: f64,
    pub fx: f64,
    pub fy: f64,
    pub a0: f64, // the footprint in that frame,
    pub a1: f64,
    pub f0: f64,
    pub f1: f64,
    pub z: f64, // and the height of the floor
}

// What a car that can burst into houses runs into there, instead of the one box of each house: the walls of the open houses that have
// holes, as they are (survive_crash.rs fills it for the car at hand). Empty in a world with every wall whole.
pub struct Rooms {
    pub lots: Vec<(f64, f64)>, // whose boxes these stand for
    pub solids: Vec<Obstacle>,
    pub floors: Vec<Floor>,
}

impl Rooms {
    pub fn new() -> Rooms {
        Rooms { lots: Vec::new(), solids: Vec::new(), floors: Vec::new() }
    }

    fn holds(&self, o: &Obstacle) -> bool {
        o.house && self.lots.iter().any(|l| l.0 == o.lot_x && l.1 == o.lot_y)
    }

    // The floor under (x, y), if it is in one of these houses.
    pub fn floor(&self, x: f64, y: f64) -> Option<f64> {
        for h in self.floors.iter() {
            let (dx, dy) = (x - h.x, y - h.y);
            let (a, f) = (-h.fy * dx + h.fx * dy, h.fx * dx + h.fy * dy);
            if a >= h.a0 && a <= h.a1 && f >= h.f0 && f <= h.f1 {
                return Some(h.z);
            }
        }
        None
    }
}

// May the car stand here? The chunks round the car must exist. `plane` is the aeroplane (None: none to run into).
pub fn blocked(car: &CarState, world: &World, plane: Option<&Flight>, scratch: &mut Vec<Obstacle>) -> bool {
    blocked_but(car, world, plane, None, scratch)
}

// The same, but for what `lets` lets it through.
pub fn blocked_but(car: &CarState, world: &World, plane: Option<&Flight>, lets: Option<&Lets>, scratch: &mut Vec<Obstacle>) -> bool {
    blocked_from(car, None, world, plane, lets, None, scratch)
}

// And for a car that can be inside a house.
pub fn blocked_in(car: &CarState, world: &World, plane: Option<&Flight>, rooms: &Rooms, scratch: &mut Vec<Obstacle>) -> bool {
    blocked_from(car, None, world, plane, None, Some(rooms), scratch)
}

// Is the car at `from` in one of the boxes of the log that `o` is a box of?
fn caught(from: &CarState, o: &Obstacle, near: &[Obstacle]) -> bool {
    near.iter().any(|b| b.kind == KIND_LOG && b.own_cx == o.own_cx && hits_obstacle(from, b))
}

// The same for a car that comes from `from`. A felled tree that it is in already, for it has come down on it, does not hold it: it drives out.
fn blocked_from(car: &CarState, from: Option<&CarState>, world: &World, plane: Option<&Flight>, lets: Option<&Lets>, rooms: Option<&Rooms>, scratch: &mut Vec<Obstacle>) -> bool {
    for k in 0..9 {
        let p = sample(car, k);
        if world.footing(p.0, p.1) < world.water(p.0, p.1) {
            return true; // no car drives into a lake
        }
    }
    if !world.collide {
        return false;
    }
    world.obstacles_near(car.x, car.y, REACH, scratch);
    for i in 0..scratch.len() {
        if hits_obstacle(car, &scratch[i]) && !lets.map_or(false, |l| l.through(&scratch[i])) && !rooms.map_or(false, |r| r.holds(&scratch[i])) {
            if scratch[i].kind == KIND_LOG && from.map_or(false, |f| caught(f, &scratch[i], scratch)) {
                continue;
            }
            return true;
        }
    }
    if rooms.map_or(false, |r| r.solids.iter().any(|o| hits_obstacle(car, o))) {
        return true;
    }
    if let Some(f) = plane {
        for k in 0..9 {
            let p = sample(car, k);
            let mut x = p.0;
            let mut y = p.1;
            if f.push_walker(&mut x, &mut y, 0.0) {
                return true;
            }
        }
    }
    false
}

// stepCar: the free step, and where that runs into something the car stops dead where it was (the wheel keeps turning).
pub fn step_car(car: &CarState, throttle: f64, steer: f64, dt: f64, world: &World, plane: Option<&Flight>, scratch: &mut Vec<Obstacle>) -> CarState {
    let next = step_free(car, throttle, steer, dt);
    if blocked_from(&next, Some(car), world, plane, None, None, scratch) {
        return CarState { x: car.x, y: car.y, angle: car.angle, speed: 0.0, steer: next.steer };
    }
    next
}

// One frame of the driver's controls: the handbrake (not in the original) shuts the throttle and brakes as hard as the foot brake.
pub fn drive(car: &CarState, throttle: f64, steer: f64, handbrake: bool, dt: f32, world: &World, plane: Option<&Flight>, scratch: &mut Vec<Obstacle>) -> CarState {
    let n = ((dt / SUBSTEP) as i32 + 1).max(1).min(8);
    let h = (dt as f64) / (n as f64);
    let mut c = *car;
    for _i in 0..n {
        let mut t = throttle;
        if handbrake {
            t = 0.0;
            if c.speed > 0.0 {
                c.speed = (c.speed - BRAKE * h).max(0.0);
            } else {
                c.speed = (c.speed + BRAKE * h).min(0.0);
            }
        }
        c = step_car(&c, t, steer, h, world, plane, scratch);
    }
    c
}

// One frame of the driver's controls using per-style handling parameters.
pub fn step_car_spec(car: &CarState, spec: &VehicleSpec, throttle: f64, steer: f64, dt: f64, world: &World, plane: Option<&Flight>, lets: Option<&Lets>, scratch: &mut Vec<Obstacle>) -> CarState {
    let next = step_free_spec(car, spec, throttle, steer, dt);
    if blocked_from(&next, Some(car), world, plane, lets, None, scratch) {
        return CarState { x: car.x, y: car.y, angle: car.angle, speed: 0.0, steer: next.steer };
    }
    next
}

// The same step for a car that can be inside a house.
fn step_in(car: &CarState, spec: &VehicleSpec, throttle: f64, steer: f64, dt: f64, world: &World, plane: Option<&Flight>, lets: Option<&Lets>, rooms: Option<&Rooms>, scratch: &mut Vec<Obstacle>) -> CarState {
    if rooms.is_none() {
        return step_car_spec(car, spec, throttle, steer, dt, world, plane, lets, scratch);
    }
    let next = step_free_spec(car, spec, throttle, steer, dt);
    if blocked_from(&next, Some(car), world, plane, lets, rooms, scratch) {
        return CarState { x: car.x, y: car.y, angle: car.angle, speed: 0.0, steer: next.steer };
    }
    next
}

// A car that ran into something at speed turns a little aside and scrapes on, if that way is free; else it is thrown back, so that
// the driver has room to steer. `h` is the step's length.
const GLANCE_FROM: f64 = 80.0; // slower than this it just stops
const GLANCES: usize = 5; // how many ways are tried on each side,
const GLANCE_TURN: f64 = 0.05; // each this much farther round, radians,
const GLANCE_ASIDE: f64 = 3.0; // this much farther aside
const GLANCE_LOSS: f64 = 0.06; // and this much slower
const THROWN: f64 = 0.35; // of the speed, back

fn glance(car: &CarState, h: f64, world: &World, plane: Option<&Flight>, lets: Option<&Lets>, rooms: Option<&Rooms>, scratch: &mut Vec<Obstacle>) -> CarState {
    for k in 1..(GLANCES + 1) {
        for i in 0..2 {
            let side = if i == 0 { 1.0 } else { -1.0 };
            let n = k as f64;
            let angle = car.angle + side * GLANCE_TURN * n;
            let speed = car.speed * (1.0 - GLANCE_LOSS * n);
            let c = js_cos(angle);
            let s = js_sin(angle);
            let aside = side * GLANCE_ASIDE * n;
            let next = CarState { x: car.x + c * speed * h - s * aside, y: car.y + s * speed * h + c * aside, angle: angle, speed: speed, steer: car.steer };
            if !blocked_from(&next, Some(car), world, plane, lets, rooms, scratch) {
                return next;
            }
        }
    }
    CarState { x: car.x, y: car.y, angle: car.angle, speed: (-car.speed * THROWN).max(-REVERSE_MAX), steer: car.steer }
}

pub fn drive_style(car: &CarState, style: u8, throttle: f64, steer: f64, handbrake: bool, dt: f32, world: &World, plane: Option<&Flight>, scratch: &mut Vec<Obstacle>) -> CarState {
    drive_on(car, style, throttle, steer, handbrake, dt, world, plane, None, scratch)
}

// How a car of a shared world is let through things: where its own box stands, if it does, and what it has knocked down, which its caller tells
// the world of after the step.
pub struct Way {
    pub own: Option<(u64, u64)>,
    pub broke: Vec<Obstacle>,
}

impl Way {
    pub fn new(own: Option<(u64, u64)>) -> Way {
        Way { own: own, broke: Vec::new() }
    }
}

// The same with a `way` through fences and posts: each that the car is in now and was not before is knocked down, and costs some of its speed.
pub fn drive_on(car: &CarState, style: u8, throttle: f64, steer: f64, handbrake: bool, dt: f32, world: &World, plane: Option<&Flight>, way: Option<&mut Way>, scratch: &mut Vec<Obstacle>) -> CarState {
    driven_on(car, style, throttle, steer, handbrake, dt, world, plane, way, None, 1.0, scratch)
}

// The frame of a car that can be inside a house (survival for one).
// `power`: what a harmed one has left of its top speed and pull.
pub fn drive_in(car: &CarState, style: u8, throttle: f64, steer: f64, handbrake: bool, dt: f32, world: &World, plane: Option<&Flight>, rooms: &Rooms, power: f64, scratch: &mut Vec<Obstacle>) -> CarState {
    driven_on(car, style, throttle, steer, handbrake, dt, world, plane, None, Some(rooms), power, scratch)
}

fn driven_on(car: &CarState, style: u8, throttle: f64, steer: f64, handbrake: bool, dt: f32, world: &World, plane: Option<&Flight>, mut way: Option<&mut Way>, rooms: Option<&Rooms>, power: f64, scratch: &mut Vec<Obstacle>) -> CarState {
    let mut spec = vehicle_spec(style);
    spec.max_speed *= power;
    spec.accel *= power;
    let n = ((dt / SUBSTEP) as i32 + 1).max(1).min(8);
    let h = (dt as f64) / (n as f64);
    let mut c = *car;
    for _i in 0..n {
        let mut t = throttle;
        if handbrake {
            t = 0.0;
            if c.speed > 0.0 {
                c.speed = (c.speed - spec.brake * h).max(0.0);
            } else {
                c.speed = (c.speed + spec.brake * h).min(0.0);
            }
        }
        let lets = way.as_ref().map(|w| Lets::new(&c, w.own));
        let next = step_in(&c, &spec, t, steer, h, world, plane, lets.as_ref(), rooms, scratch);
        // brakes do not take that much in one step: something stood in the way
        let next = if next.speed == 0.0 && c.speed.abs() > GLANCE_FROM { glance(&c, h, world, plane, lets.as_ref(), rooms, scratch) } else { next };
        if let Some(w) = way.as_mut() {
            if world.collide && c.speed.abs() >= SMASH_FROM && (next.x != c.x || next.y != c.y) {
                world.obstacles_near(next.x, next.y, REACH, scratch);
                let mut keeps = 1.0;
                for o in scratch.iter() {
                    if gives_way(o, c.speed) && hits_obstacle(&next, o) && !hits_obstacle(&c, o) {
                        w.broke.push(*o);
                        keeps *= SMASH_KEEPS;
                    }
                }
                c = CarState { speed: next.speed * keeps, ..next };
                continue;
            }
        }
        c = next;
    }
    c
}

// How the car sits on the ground under its four wheels: the height of its middle, the pitch (nose up positive) and the roll (the +y
// side down positive), radians. The chunks under the wheels must exist.
pub fn ground_pose(world: &World, car: &CarState, wheel_x: f64, wheel_y: f64) -> (f64, f64, f64) {
    ground_pose_in(world, car, wheel_x, wheel_y, None)
}

// The same where a wheel may stand on the floor of a house.
pub fn ground_pose_in(world: &World, car: &CarState, wheel_x: f64, wheel_y: f64, rooms: Option<&Rooms>) -> (f64, f64, f64) {
    let mut h = [0.0f64; 4]; // front -y, front +y, rear -y, rear +y
    for k in 0..4 {
        let lx = if k < 2 { wheel_x } else { -wheel_x };
        let ly = if k % 2 == 0 { -wheel_y } else { wheel_y };
        let p = world_point(car, lx, ly);
        h[k] = match rooms.and_then(|r| r.floor(p.0, p.1)) {
            Some(z) => z,
            None => world.footing(p.0, p.1).max(world.water(p.0, p.1)),
        };
    }
    let z = (h[0] + h[1] + h[2] + h[3]) * 0.25;
    let pitch = atan2(((h[0] + h[1] - h[2] - h[3]) * 0.5) as f32, (2.0 * wheel_x) as f32);
    let roll = atan2(((h[0] + h[2] - h[1] - h[3]) * 0.5) as f32, (2.0 * wheel_y) as f32);
    (z, pitch as f64, roll as f64)
}
