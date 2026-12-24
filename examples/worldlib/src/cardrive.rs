// cardrive - how a car moves: stepCar of the ZombieGame JavaScript game (public/vehicles.js) with the car's DRIVE constants and no
// fuel, and around it what this world adds: the handbrake, what stops a car (the obstacles of obstacle.rs, water, the aeroplane), and
// the car's pose on the ground.
//
// Positions are world game units, `angle` is the heading in the x, y plane (0 east, growing towards +y, which is south) and `steer`
// is the wheel, -1 to 1; a positive wheel turns towards smaller angles, which is to the driver's left. step_free is the original's
// arithmetic in f64 with V8's own sine and cosine (worldgen::organic_rng), so it agrees with the JavaScript to the last bit.

use fang::math::atan2;
use worldgen::organic_rng::{js_cos, js_sin};

use crate::chunk::WATER_Y;
use crate::flight::Flight;
use crate::obstacle::{Obstacle, KIND_CAR, KIND_FENCE, KIND_POLE, KIND_TRUNK};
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

// What differs from car to car. Coasting, reversing and the wheel's way back to the middle are the same for all.
#[derive(Clone, Copy)]
pub struct Tune {
    pub accel: f64,
    pub top: f64,
    pub brake: f64,
    pub turn: f64,  // radians a second at full lock
    pub wheel: f64, // how fast the wheel goes out to lock, a second
    pub fade: f64,  // the share of its turning a car has lost at MAX_SPEED and above
}

// The original's car, which nobody drives any more: step_free.
pub const ORIGINAL: Tune = Tune { accel: ACCEL, top: MAX_SPEED, brake: BRAKE, turn: STEER_RATE, wheel: STEER_IN, fade: HIGH_SPEED_GRIP };
// 70 km/h, quick on the wheel, and it keeps more of its turning at speed
pub const SEDAN: Tune = Tune { accel: 380.0, top: 648.0, brake: 700.0, turn: 2.35, wheel: 3.0, fade: 0.40 };
// 58 km/h: it pulls away harder than the sedan, but turns wider, answers the wheel later and needs longer to stop
pub const PICKUP: Tune = Tune { accel: 460.0, top: 540.0, brake: 600.0, turn: 1.95, wheel: 2.0, fade: 0.50 };
// about 90 km/h, and otherwise the original's
pub const POLICE: Tune = Tune { accel: 560.0, top: 830.0, brake: BRAKE, turn: STEER_RATE, wheel: STEER_IN, fade: HIGH_SPEED_GRIP };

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

// One step of the original's car with nothing in its way (stepCar up to its collision test). `throttle` and `steer` are -1 to 1.
pub fn step_free(car: &CarState, throttle: f64, steer: f64, dt: f64) -> CarState {
    step_tuned(car, &ORIGINAL, throttle, steer, dt)
}

// The same for a car that goes, stops and turns in its own way.
pub fn step_tuned(car: &CarState, tune: &Tune, throttle: f64, steer: f64, dt: f64) -> CarState {
    let t = throttle.min(1.0).max(-1.0);
    let st = steer.min(1.0).max(-1.0);
    let mut speed = car.speed;
    if t > 0.0 {
        if speed < 0.0 {
            speed += tune.brake * dt;
            if speed > 0.0 {
                speed = 0.0;
            }
        } else {
            speed += tune.accel * t * dt;
        }
        speed = speed.min(tune.top.max(car.speed - COAST * dt));
    } else if t < 0.0 {
        if speed > 0.0 {
            speed -= tune.brake * (-t) * dt;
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
    let rate = if st == 0.0 || (wheel != 0.0 && sign(st) != sign(wheel)) { STEER_OUT } else { tune.wheel };
    wheel += (-rate * dt).max((rate * dt).min(st - wheel));
    let grip = 1.0 - tune.fade * (speed.abs() / MAX_SPEED).min(1.0);
    let turn = (speed / STEER_SPEED).min(1.0).max(-1.0) * grip;
    let angle = car.angle - wheel * tune.turn * turn * dt;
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
    if o.is_box() {
        return hits_box(car, o.x, o.y, o.ux, o.uy, o.hu, o.hv);
    }
    hits_circle(car, o.x, o.y, o.hu)
}

// Ours: does a car at this speed go through it? Fences, hedges and benches, and posts no higher than a street sign.
pub const SMASH_FROM: f64 = 170.0; // game units a second
pub const SMASH_KEEPS: f64 = 0.86; // of its speed, after each
// A street lamp: a post as thin as a sign's, but higher. It takes a faster car.
pub const LAMP_FROM: f64 = 250.0;
pub fn is_lamp(o: &Obstacle) -> bool {
    let high = o.top - o.z0;
    o.kind == KIND_POLE && o.hu < 5.5 && high > 160.0 && high < 180.0
}

// Trees and sheds take one as fast.
pub fn is_heavy(o: &Obstacle) -> bool {
    (o.kind == KIND_TRUNK && o.hu < 14.0) || (o.kind == KIND_FENCE && o.top - o.z0 >= 75.0 && o.hu < 60.0)
}

pub fn breaks(o: &Obstacle) -> bool {
    let high = o.top - o.z0;
    if o.kind == KIND_FENCE { high < 75.0 } else { o.kind == KIND_POLE && o.hu < 11.5 && high < 100.0 }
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

// May the car stand here? The chunks round the car must exist. `plane` is the aeroplane (None: none to run into).
pub fn blocked(car: &CarState, world: &World, plane: Option<&Flight>, scratch: &mut Vec<Obstacle>) -> bool {
    for k in 0..9 {
        let p = sample(car, k);
        if world.footing(p.0, p.1) < WATER_Y {
            return true; // no car drives into a lake
        }
    }
    if !world.collide {
        return false;
    }
    world.obstacles_near(car.x, car.y, REACH, scratch);
    for i in 0..scratch.len() {
        if hits_obstacle(car, &scratch[i]) {
            return true;
        }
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
pub fn step_car(car: &CarState, tune: &Tune, throttle: f64, steer: f64, dt: f64, world: &World, plane: Option<&Flight>, scratch: &mut Vec<Obstacle>) -> CarState {
    let next = step_tuned(car, tune, throttle, steer, dt);
    if blocked(&next, world, plane, scratch) {
        return CarState { x: car.x, y: car.y, angle: car.angle, speed: 0.0, steer: next.steer };
    }
    next
}

// Ours: a car that ran into something at speed turns a little aside and scrapes on, if that way is free; else it is thrown back, so that
// the driver has room to steer. `h` is the step's length.
const GLANCE_FROM: f64 = 80.0; // slower than this it just stops
const GLANCES: usize = 5; // how many ways are tried on each side,
const GLANCE_TURN: f64 = 0.05; // each this much farther round, radians,
const GLANCE_ASIDE: f64 = 3.0; // this much farther aside
const GLANCE_LOSS: f64 = 0.06; // and this much slower
const THROWN: f64 = 0.35; // of the speed, back

fn glance(car: &CarState, h: f64, world: &World, plane: Option<&Flight>, scratch: &mut Vec<Obstacle>) -> CarState {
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
            if !blocked(&next, world, plane, scratch) {
                return next;
            }
        }
    }
    CarState { x: car.x, y: car.y, angle: car.angle, speed: (-car.speed * THROWN).max(-REVERSE_MAX), steer: car.steer }
}

// One frame of the driver's controls: the handbrake (not in the original) shuts the throttle and brakes as hard as the foot brake.
pub fn drive(car: &CarState, tune: &Tune, throttle: f64, steer: f64, handbrake: bool, dt: f32, world: &World, plane: Option<&Flight>, scratch: &mut Vec<Obstacle>) -> CarState {
    let n = ((dt / SUBSTEP) as i32 + 1).max(1).min(8);
    let h = (dt as f64) / (n as f64);
    let mut c = *car;
    for _i in 0..n {
        let mut t = throttle;
        if handbrake {
            t = 0.0;
            if c.speed > 0.0 {
                c.speed = (c.speed - tune.brake * h).max(0.0);
            } else {
                c.speed = (c.speed + tune.brake * h).min(0.0);
            }
        }
        let next = step_car(&c, tune, t, steer, h, world, plane, scratch);
        // brakes do not take that much in one step: something stood in the way
        c = if next.speed == 0.0 && c.speed.abs() > GLANCE_FROM { glance(&c, h, world, plane, scratch) } else { next };
    }
    c
}

// How the car sits on the ground under its four wheels: the height of its middle, the pitch (nose up positive) and the roll (the +y
// side down positive), radians. The chunks under the wheels must exist.
pub fn ground_pose(world: &World, car: &CarState, wheel_x: f64, wheel_y: f64) -> (f64, f64, f64) {
    let mut h = [0.0f64; 4]; // front -y, front +y, rear -y, rear +y
    for k in 0..4 {
        let lx = if k < 2 { wheel_x } else { -wheel_x };
        let ly = if k % 2 == 0 { -wheel_y } else { wheel_y };
        let p = world_point(car, lx, ly);
        h[k] = world.footing(p.0, p.1).max(WATER_Y);
    }
    let z = (h[0] + h[1] + h[2] + h[3]) * 0.25;
    let pitch = atan2(((h[0] + h[1] - h[2] - h[3]) * 0.5) as f32, (2.0 * wheel_x) as f32);
    let roll = atan2(((h[0] + h[2] - h[1] - h[3]) * 0.5) as f32, (2.0 * wheel_y) as f32);
    (z, pitch as f64, roll as f64)
}
