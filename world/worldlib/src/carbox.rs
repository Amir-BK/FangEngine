// carbox - a car as a box on the ground: where it is, what it touches, and what of the towns' things gives way to one. How it drives is cardrive.rs.

use worldgen::organic_rng::{js_cos, js_sin};

use crate::obstacle::{Obstacle, KIND_CAR, KIND_FENCE, KIND_POLE, KIND_TRUNK, SIGN, TABLE, WIRE};

pub const HALF_LENGTH: f64 = 90.0;
pub const HALF_WIDTH: f64 = 45.0;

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
    o.prop && !is_sign(o) && o.kind == KIND_POLE && o.hu < 5.5 && high > 160.0 && high < 180.0
}

// A road sign, or one post of a sign that has two, however high it is: it gives way as other small posts do.
pub fn is_sign(o: &Obstacle) -> bool {
    o.prop && o.size == SIGN && (o.kind == KIND_POLE || o.kind == KIND_FENCE)
}

// A garden table with its chairs: boards.
pub fn is_table(o: &Obstacle) -> bool {
    o.prop && o.size == TABLE && o.kind == KIND_POLE
}

// A length of an airfield's fence, of wire between steel posts. It takes a car as fast as a lamp does.
pub fn is_mesh(o: &Obstacle) -> bool {
    o.prop && o.kind == KIND_FENCE && o.size == WIRE
}

// Trees and sheds take one as fast.
pub fn is_heavy(o: &Obstacle) -> bool {
    (o.kind == KIND_TRUNK && o.hu < 14.0) || (o.prop && !is_mesh(o) && !is_sign(o) && o.kind == KIND_FENCE && o.top - o.z0 >= 75.0 && o.hu < 60.0)
}

// (A village's hand pump is iron set in stone, and stands: no removal takes it out of the picture.)
pub fn breaks(o: &Obstacle) -> bool {
    let high = o.top - o.z0;
    is_sign(o) || is_table(o) || o.prop && !is_mesh(o) && if o.kind == KIND_FENCE { high < 75.0 } else { o.kind == KIND_POLE && o.hu < 11.5 && o.hu != crate::townprops::PUMP_R && high < 100.0 }
}

// Can a car knock it down at all, and does it at this speed?
pub fn can_give(o: &Obstacle) -> bool {
    breaks(o) || is_lamp(o) || is_mesh(o) || is_heavy(o)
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
