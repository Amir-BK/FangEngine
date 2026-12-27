// carmodel - the cars of the ZombieGame JavaScript game (public/car-model.js, carParts) for three of its styles, sedan, pickup and
// police, undamaged: the same boxes and wheels in the same order with the same numbers (tools/golden/cars.mjs compares them with the
// original), and the fang mesh made of them. Beyond STYLES (3), Fang adds sports, suv, truck and ambulance on the same 180 x 90 footprint.
//
// Car-local units are game units: x forward, +y the driver's side, z up from the ground. A box is (length, width, height) at the
// middle of its underside; a wheel is (radius, width) at its centre, with the axle along y. In the world, car-local y is turned by the
// same formula as game x, y (cardrive::world_point), so with a car heading east +y is south. In the mesh, Fang X is car x, Fang Y is
// car z and Fang Z is car y.

use fang::batch::MAT_PLAIN;
use crate::mats::{MAT_ENAMEL, MAT_GLASS};
use fang::color::Color;
use fang::math::{cos, sin, Vec3, TWO_PI};
use fang::skin::SkinMesh;

pub const SEDAN: u8 = 0;
pub const PICKUP: u8 = 1;
pub const POLICE: u8 = 2;
pub const STYLES: usize = 3; // original ZombieGame styles checked by tools/golden/cars.mjs
pub const SPORTS: u8 = 3;
pub const SUV: u8 = 4;
pub const TRUCK: u8 = 5;
pub const AMBULANCE: u8 = 6;
pub const ALL_STYLES: usize = 7;
pub const PAINTS: usize = 8;

pub const LENGTH: f64 = 180.0; // the footprint of every car (CAR in public/vehicles.js)
pub const WIDTH: f64 = 90.0;
pub const WHEEL_X: f64 = 56.0; // the axles, from the middle of the car
pub const WHEEL_Y: f64 = WIDTH / 2.0 - 4.0;
pub const WHEEL_R: f64 = 15.0;
pub const ROOF_TOP: f64 = 57.0; // the top of the roof slab: what a walker or an aeroplane meets

// Top collision height of a vehicle style.
pub fn roof_top(style: u8) -> f64 {
    match style {
        SPORTS => 50.0,
        SUV => 62.0,
        TRUCK => 74.0,
        AMBULANCE => 72.0,
        _ => ROOF_TOP,
    }
}

pub fn style_name(style: u8) -> &'static str {
    match style {
        SEDAN => "SEDAN",
        PICKUP => "PICKUP",
        POLICE => "POLICE",
        SPORTS => "SPORTS",
        SUV => "SUV",
        TRUCK => "TRUCK",
        AMBULANCE => "AMBULANCE",
        _ => "CAR",
    }
}

pub const ROLE_BODY: u8 = 0;
pub const ROLE_BED: u8 = 1;
pub const ROLE_GLASS: u8 = 2;
pub const ROLE_CHROME: u8 = 3;
pub const ROLE_TIRE: u8 = 4;
pub const ROLE_HEAD: u8 = 5;
pub const ROLE_TAIL: u8 = 6;
pub const ROLE_BLUE: u8 = 7;
pub const ROLE_RED: u8 = 8;
pub const ROLE_INSIDE: u8 = 11; // (9 and 10 are the military pickup's post and gun in the original)
pub const ROLE_WHITE: u8 = 12;
pub const ROLE_DARK: u8 = 13;

const L: f64 = LENGTH;
const W: f64 = WIDTH;
const SILL: f64 = 32.0; // top of the lower body
const ROOF: f64 = 52.0; // underside of the roof
const BED_FLOOR: f64 = SILL + 3.0;
const MARK_X: f64 = 14.0;
const DRIVER_Y: f64 = 22.0; // SEAT_ANCHORS[0].y
const DOOR_X: f64 = 20.0; // DOOR_LOCAL.x
const SIDES: [f64; 2] = [1.0, -1.0];

#[derive(Clone, Copy)]
pub struct CarBox {
    pub role: u8,
    pub part: u8, // which piece of the car it belongs to: the position of its id in carPartIds(style)
    pub wheel: bool,
    pub size: [f64; 3], // a box: length, width, height; a wheel: radius, width, 0
    pub at: [f64; 3],
}

#[derive(Clone, Copy)]
struct Door {
    x0: f64,
    x1: f64,
    front: bool,
}

struct Spec {
    rear: f64,
    front: f64,
    pillars: Vec<f64>,
    doors: Vec<Door>,
    hood: [f64; 3],  // x, length, width
    trunk: [f64; 3], // length 0: none
    bed: bool,
    police: bool, // the blue band and the light bar
}

fn spec(style: u8) -> Spec {
    if style == PICKUP {
        return Spec { rear: -17.0, front: 41.0, pillars: vec![12.0], doors: vec![Door { x0: -9.0, x1: 48.0, front: true }], hood: [61.0, 46.0, W - 10.0], trunk: [0.0, 0.0, 0.0], bed: true, police: false };
    }
    Spec {
        rear: -53.0,
        front: 33.0,
        pillars: vec![-34.0, 4.0],
        doors: vec![Door { x0: -8.0, x1: 48.0, front: true }, Door { x0: -62.0, x1: -8.0, front: false }],
        hood: [57.0, 54.0, W - 10.0],
        trunk: [-68.0, 36.0, W - 10.0],
        bed: false,
        police: style == POLICE,
    }
}

struct Parts {
    out: Vec<CarBox>,
    part: u8,
}

impl Parts {
    fn add(&mut self, role: u8, length: f64, width: f64, height: f64, x: f64, y: f64, z: f64) {
        self.out.push(CarBox { role: role, part: self.part, wheel: false, size: [length, width, height], at: [x, y, z] });
    }
    fn wheel(&mut self, role: u8, radius: f64, width: f64, x: f64, y: f64, z: f64) {
        self.out.push(CarBox { role: role, part: self.part, wheel: true, size: [radius, width, 0.0], at: [x, y, z] });
    }
    fn next(&mut self) {
        self.part += 1;
    }
}

// The chassis: lower body (middle slab, the flank strips between the doors), pillars, the dark cabin block, the police band, the bed floor.
fn core(p: &mut Parts, s: &Spec) {
    let t = SILL;
    let bw = W - 4.0;
    let gw = W - 14.0;
    let hw = bw / 2.0;
    let end = (L - 4.0) / 2.0;
    let pillar_y = W / 2.0 - 6.5;
    let mut xa = s.doors[0].x0;
    let mut xb = s.doors[0].x1;
    for d in s.doors.iter() {
        xa = xa.min(d.x0).min(d.x1);
        xb = xb.max(d.x0).max(d.x1);
    }
    p.add(ROLE_BODY, L - 4.0, bw - 16.0, 22.0, 0.0, 0.0, t - 22.0);
    for side in SIDES {
        let strips = [[xb, end], [-end, xa]];
        for i in 0..2 {
            let x0 = strips[i][0];
            let x1 = strips[i][1];
            p.add(ROLE_BODY, x1 - x0, 8.0, 22.0, (x0 + x1) / 2.0, side * (hw - 4.0), t - 22.0);
        }
    }
    for x in s.pillars.iter() {
        for side in SIDES {
            p.add(ROLE_BODY, 5.0, 3.0, 20.0, *x, side * pillar_y, t);
        }
    }
    p.add(ROLE_INSIDE, s.front - s.rear - 18.0, gw - 16.0, 14.0, (s.front + s.rear - 2.0) / 2.0, 0.0, t); // hidden behind the glass
    if s.police {
        for side in SIDES {
            let strips = [[xb, 87.0], [-87.0, xa]];
            for i in 0..2 {
                let x0 = strips[i][0];
                let x1 = strips[i][1];
                p.add(ROLE_BLUE, x1 - x0, 8.5, 6.0, (x0 + x1) / 2.0, side * (hw - 3.75), t - 13.0);
            }
        }
    }
    if s.bed {
        p.add(ROLE_BED, 70.0, gw, BED_FLOOR - SILL, -52.0, 0.0, t);
    }
}

fn bumper(p: &mut Parts, s: f64) {
    p.add(ROLE_CHROME, 6.0, W, 8.0, s * (L / 2.0 - 3.0), 0.0, 9.0);
}

// The hood or the trunk lid.
fn lid(p: &mut Parts, d: &[f64; 3]) {
    p.add(ROLE_BODY, d[1], d[2], 4.0, d[0], 0.0, SILL);
}

// The roof and the mark on it above the driver.
fn roof(p: &mut Parts, s: &Spec) {
    let len = s.front - s.rear - 12.0;
    let x = (s.front + s.rear) / 2.0 - 4.0;
    let z = SILL + 20.0;
    p.add(ROLE_BODY, len, W - 10.0, 5.0, x, 0.0, z);
    p.add(ROLE_CHROME, 6.0, 18.0, 2.0, MARK_X, DRIVER_Y, ROOF + 5.0);
}

// Police: the red and blue light bar on the roof.
fn lightbar(p: &mut Parts) {
    let z = SILL + 25.0;
    p.add(ROLE_RED, 10.0, 24.0, 6.0, -14.0, -13.0, z);
    p.add(ROLE_BLUE, 10.0, 24.0, 6.0, -14.0, 13.0, z);
}

// An end window (the windscreen at the front, the rear window at the back).
fn pane(p: &mut Parts, xc: f64, len: f64) {
    p.add(ROLE_GLASS, len, W - 14.0, 20.0, xc, 0.0, SILL);
}

// One door (side +1 = the driver's side): its flank panel, its window glass, the police band along it and, on the driver's front
// door, the chrome moulding.
fn door(p: &mut Parts, s: &Spec, d: &Door, side: f64) {
    let t = SILL;
    let hw = (W - 4.0) / 2.0;
    let gy = (W - 14.0) / 2.0;
    let len = d.x1 - d.x0;
    let xc = (d.x0 + d.x1) / 2.0;
    let py = side * (hw - 4.0);
    let gx0 = d.x0.max(s.rear + 8.0);
    let gx1 = d.x1.min(s.front - 10.0);
    let glen = gx1 - gx0;
    let gxc = (gx0 + gx1) / 2.0;
    p.add(ROLE_BODY, len, 8.0, 22.0, xc, py, t - 22.0);
    p.add(ROLE_GLASS, glen, 8.0, 20.0, gxc, side * (gy - 4.0), t);
    if s.police {
        p.add(ROLE_BLUE, len, 8.5, 6.0, xc, side * (hw - 3.75), t - 13.0);
    }
    if d.front && side > 0.0 {
        p.add(ROLE_CHROME, 56.0, 2.0, 5.0, DOOR_X, W / 2.0 - 1.5, 19.0);
    }
}

fn lamp(p: &mut Parts, tail: bool, side: f64) {
    let role = if tail { ROLE_TAIL } else { ROLE_HEAD };
    let dir = if tail { -1.0 } else { 1.0 };
    let w = if tail { 16.0 } else { 18.0 };
    let h = if tail { 6.0 } else { 7.0 };
    let x = dir * (L / 2.0 - 1.5);
    let y = side * (if tail { 29.0 } else { 28.0 });
    let z = if tail { 21.0 } else { 20.0 };
    p.add(role, 3.0, w, h, x, y, z);
}

// One wheel: the tyre and the hub cap.
fn wheels(p: &mut Parts, ex: f64, side: f64) {
    let x = ex * WHEEL_X;
    let y = side * WHEEL_Y;
    p.wheel(ROLE_TIRE, WHEEL_R, 12.0, x, y, WHEEL_R);
    p.wheel(ROLE_CHROME, 7.0, 13.0, x, y, WHEEL_R);
}

// The side walls of the open bed (side +1 = left) and the tailgate.
fn bed_wall(p: &mut Parts, side: f64) {
    p.add(ROLE_BODY, 72.0, 4.0, 12.0, -52.0, side * (W / 2.0 - 4.0), SILL);
}

fn tailgate(p: &mut Parts) {
    p.add(ROLE_BODY, 4.0, W - 4.0, 12.0, -86.0, 0.0, SILL);
}

// The pieces of one style (SEDAN, PICKUP or POLICE use the exact ZombieGame layout; SPORTS, SUV, TRUCK and AMBULANCE are Fang's additions).
pub fn car_parts(style: u8) -> Vec<CarBox> {
    if style == SPORTS {
        return sports_parts();
    }
    if style == SUV {
        return suv_parts();
    }
    if style == TRUCK {
        return truck_parts();
    }
    if style == AMBULANCE {
        return ambulance_parts();
    }
    let s = spec(style);
    let mut p = Parts { out: Vec::new(), part: 0 };
    core(&mut p, &s);
    p.next();
    bumper(&mut p, 1.0);
    p.next();
    bumper(&mut p, -1.0);
    p.next();
    lid(&mut p, &s.hood);
    p.next();
    if s.trunk[1] > 0.0 {
        lid(&mut p, &s.trunk);
        p.next();
    }
    roof(&mut p, &s);
    p.next();
    if s.police {
        lightbar(&mut p);
        p.next();
    }
    pane(&mut p, s.front - 5.0, 10.0); // before the other glass: the first glass box is the windscreen
    p.next();
    pane(&mut p, s.rear + 4.0, 8.0);
    p.next();
    for d in s.doors.iter() {
        for side in SIDES {
            door(&mut p, &s, d, side);
            p.next();
        }
    }
    for side in SIDES {
        lamp(&mut p, false, side);
        p.next();
    }
    for side in SIDES {
        lamp(&mut p, true, side);
        p.next();
    }
    for ex in SIDES {
        for side in SIDES {
            wheels(&mut p, ex, side);
            p.next();
        }
    }
    if s.bed {
        bed_wall(&mut p, 1.0);
        p.next();
        bed_wall(&mut p, -1.0);
        p.next();
        tailgate(&mut p);
        p.next();
    }
    p.out
}

fn add_wheels_all(p: &mut Parts) {
    for ex in SIDES {
        for side in SIDES {
            wheels(p, ex, side);
            p.next();
        }
    }
}

fn sports_parts() -> Vec<CarBox> {
    let mut p = Parts { out: Vec::new(), part: 0 };
    let sill = SILL - 2.0; // 30
    let roof = ROOF - 6.0; // 46
    // Low wide body
    p.add(ROLE_BODY, L - 4.0, W - 2.0, 20.0, 0.0, 0.0, sill - 20.0);
    // Long low hood and short tail deck
    p.add(ROLE_BODY, 64.0, W - 8.0, 3.0, 56.0, 0.0, sill);
    p.add(ROLE_BODY, 28.0, W - 8.0, 3.0, -72.0, 0.0, sill);
    // Twin racing stripes along hood, roof and tail
    for side in SIDES {
        p.add(ROLE_WHITE, 62.0, 7.0, 0.8, 56.0, side * 7.5, sill + 3.0);
        p.add(ROLE_WHITE, 62.0, 7.0, 0.8, -14.0, side * 7.5, roof + 4.0);
        p.add(ROLE_WHITE, 26.0, 7.0, 0.8, -72.0, side * 7.5, sill + 3.0);
    }
    // Swept low cabin
    p.add(ROLE_GLASS, 64.0, W - 16.0, 16.0, -14.0, 0.0, sill);
    p.add(ROLE_INSIDE, 48.0, W - 28.0, 12.0, -14.0, 0.0, sill);
    p.add(ROLE_BODY, 62.0, W - 14.0, 4.0, -14.0, 0.0, roof);
    // Dark front splitter and rear wing spoiler
    p.add(ROLE_DARK, 8.0, W, 3.5, L / 2.0 - 2.0, 0.0, 8.5);
    p.add(ROLE_DARK, 6.0, W, 5.0, -(L / 2.0 - 2.0), 0.0, 9.0);
    for side in SIDES {
        p.add(ROLE_DARK, 6.0, 3.5, 11.0, -76.0, side * 26.0, sill + 3.0);
    }
    p.add(ROLE_DARK, 16.0, W - 4.0, 3.0, -78.0, 0.0, sill + 13.5);
    p.next();
    for side in SIDES {
        lamp(&mut p, false, side);
        p.next();
    }
    for side in SIDES {
        lamp(&mut p, true, side);
        p.next();
    }
    add_wheels_all(&mut p);
    p.out
}

fn suv_parts() -> Vec<CarBox> {
    let mut p = Parts { out: Vec::new(), part: 0 };
    let sill = SILL + 2.0; // 34
    let roof = ROOF + 5.0; // 57
    // Tall boxy lower body
    p.add(ROLE_BODY, L - 4.0, W - 4.0, 22.0, 0.0, 0.0, sill - 22.0);
    // Hood
    p.add(ROLE_BODY, 50.0, W - 8.0, 4.0, 62.0, 0.0, sill);
    // Full-length boxy cabin
    p.add(ROLE_GLASS, 112.0, W - 14.0, 23.0, -20.0, 0.0, sill);
    p.add(ROLE_INSIDE, 92.0, W - 26.0, 18.0, -20.0, 0.0, sill);
    for x in [-74.0, -34.0, 6.0, 34.0] {
        for side in SIDES {
            p.add(ROLE_BODY, 5.0, 4.0, 23.0, x, side * (W / 2.0 - 7.5), sill);
        }
    }
    p.add(ROLE_BODY, 116.0, W - 10.0, 5.0, -20.0, 0.0, roof);
    // Tough dark bumpers + front bullbar
    p.add(ROLE_DARK, 7.0, W, 9.0, L / 2.0 - 2.5, 0.0, 10.0);
    p.add(ROLE_DARK, 7.0, W, 9.0, -(L / 2.0 - 2.5), 0.0, 10.0);
    p.add(ROLE_DARK, 4.0, 50.0, 3.0, L / 2.0 + 1.0, 0.0, 28.0);
    p.add(ROLE_DARK, 4.0, 50.0, 3.0, L / 2.0 + 1.0, 0.0, 20.0);
    for side in SIDES {
        p.add(ROLE_DARK, 4.0, 3.5, 16.0, L / 2.0 + 1.0, side * 16.0, 16.0);
    }
    // Roof luggage rack
    for side in SIDES {
        p.add(ROLE_DARK, 90.0, 3.0, 3.0, -26.0, side * 30.0, roof + 5.0);
    }
    for x in [-66.0, -40.0, -14.0, 12.0] {
        p.add(ROLE_DARK, 3.0, 60.0, 2.5, x, 0.0, roof + 5.0);
    }
    // Rear-mounted spare tire box
    p.add(ROLE_TIRE, 9.0, 28.0, 28.0, -(L / 2.0 + 1.0), 0.0, 22.0);
    p.add(ROLE_CHROME, 10.0, 12.0, 12.0, -(L / 2.0 + 1.5), 0.0, 30.0);
    p.next();
    for side in SIDES {
        lamp(&mut p, false, side);
        p.next();
    }
    for side in SIDES {
        lamp(&mut p, true, side);
        p.next();
    }
    add_wheels_all(&mut p);
    p.out
}

fn truck_parts() -> Vec<CarBox> {
    let mut p = Parts { out: Vec::new(), part: 0 };
    // Dark chassis rails & heavy bumpers
    p.add(ROLE_DARK, L - 6.0, W - 16.0, 14.0, 0.0, 0.0, 10.0);
    p.add(ROLE_DARK, 8.0, W, 9.0, L / 2.0 - 2.0, 0.0, 10.0);
    p.add(ROLE_DARK, 8.0, W, 9.0, -(L / 2.0 - 2.0), 0.0, 10.0);
    // Forward painted cab
    p.add(ROLE_BODY, 64.0, W - 6.0, 22.0, 52.0, 0.0, 16.0);
    p.add(ROLE_GLASS, 56.0, W - 12.0, 18.0, 54.0, 0.0, 38.0);
    p.add(ROLE_INSIDE, 42.0, W - 24.0, 14.0, 52.0, 0.0, 38.0);
    p.add(ROLE_BODY, 62.0, W - 10.0, 5.0, 52.0, 0.0, 55.0);
    // Tall white rear cargo box
    p.add(ROLE_WHITE, 102.0, W - 2.0, 50.0, -35.0, 0.0, 24.0);
    p.add(ROLE_DARK, 4.0, W - 2.0, 4.0, -87.0, 0.0, 22.0);
    for side in SIDES {
        p.add(ROLE_RED, 6.0, 8.0, 3.0, -85.0, side * 34.0, 70.0);
        p.add(ROLE_HEAD, 4.0, 8.0, 3.0, 14.0, side * 34.0, 70.0);
    }
    p.next();
    for side in SIDES {
        lamp(&mut p, false, side);
        p.next();
    }
    for side in SIDES {
        lamp(&mut p, true, side);
        p.next();
    }
    add_wheels_all(&mut p);
    p.out
}

fn ambulance_parts() -> Vec<CarBox> {
    let mut p = Parts { out: Vec::new(), part: 0 };
    // Dark frame & bumpers
    p.add(ROLE_DARK, L - 6.0, W - 14.0, 14.0, 0.0, 0.0, 10.0);
    p.add(ROLE_DARK, 7.0, W, 9.0, L / 2.0 - 2.0, 0.0, 10.0);
    p.add(ROLE_DARK, 7.0, W, 9.0, -(L / 2.0 - 2.0), 0.0, 10.0);
    // White forward cab
    p.add(ROLE_WHITE, 64.0, W - 6.0, 22.0, 52.0, 0.0, 16.0);
    p.add(ROLE_GLASS, 56.0, W - 12.0, 18.0, 54.0, 0.0, 38.0);
    p.add(ROLE_INSIDE, 42.0, W - 24.0, 14.0, 52.0, 0.0, 38.0);
    p.add(ROLE_WHITE, 62.0, W - 10.0, 5.0, 52.0, 0.0, 55.0);
    // Tall white medical box
    p.add(ROLE_WHITE, 100.0, W - 2.0, 48.0, -36.0, 0.0, 24.0);
    // Red rescue stripe & crosses on both sides and rear
    for side in SIDES {
        p.add(ROLE_RED, 100.5, 2.0, 6.0, -36.0, side * (W / 2.0 - 1.0), 34.0);
        p.add(ROLE_RED, 22.0, 2.5, 7.0, -36.0, side * (W / 2.0 - 0.8), 52.0);
        p.add(ROLE_RED, 7.0, 2.5, 22.0, -36.0, side * (W / 2.0 - 0.8), 44.5);
    }
    p.add(ROLE_RED, 2.0, W - 2.0, 6.0, -86.5, 0.0, 34.0);
    p.add(ROLE_RED, 2.5, 20.0, 6.0, -86.5, 0.0, 52.0);
    p.add(ROLE_RED, 2.5, 6.0, 20.0, -86.5, 0.0, 45.0);
    // Red & white roof lightbar on the cab
    p.add(ROLE_RED, 10.0, 20.0, 6.0, 46.0, -14.0, 60.0);
    p.add(ROLE_WHITE, 10.0, 8.0, 6.0, 46.0, 0.0, 60.0);
    p.add(ROLE_RED, 10.0, 20.0, 6.0, 46.0, 14.0, 60.0);
    // Rear upper red beacons
    for side in SIDES {
        p.add(ROLE_RED, 5.0, 10.0, 5.0, -85.0, side * 32.0, 67.0);
    }
    p.next();
    for side in SIDES {
        lamp(&mut p, false, side);
        p.next();
    }
    for side in SIDES {
        lamp(&mut p, true, side);
        p.next();
    }
    add_wheels_all(&mut p);
    p.out
}

// ---------------------------------------------------------------- the mesh

pub const BONES: usize = 5; // the body and the four wheels (front left, front right, rear left, rear right, in carParts order)
const WHEEL_SIDES: usize = 10;

// The centre of a wheel's bone in the mesh's frame (fang units). Bone 0, the body, is at the origin.
pub fn bone_rest(bone: usize) -> Vec3 {
    if bone == 0 {
        return Vec3::ZERO;
    }
    let x = if bone <= 2 { WHEEL_X } else { -WHEEL_X };
    let y = if bone % 2 == 1 { WHEEL_Y } else { -WHEEL_Y };
    Vec3::new((x * 0.01) as f32, (WHEEL_R * 0.01) as f32, (y * 0.01) as f32)
}

// The body colour of a paint: the game's CAR_COLORS through the clay() tone its client draws them with (public/art-style.js).
pub fn paint_colour(paint: u8) -> Color {
    match paint {
        0 => Color::rgb(186, 95, 95),   // #b23a3a
        1 => Color::rgb(74, 118, 184),  // #2f5fa8
        2 => Color::rgb(86, 161, 112),  // #3e8e5a
        3 => Color::rgb(211, 199, 125), // #d6c24a
        4 => Color::rgb(228, 228, 228), // #c9c9c9
        5 => Color::rgb(61, 61, 61),    // #2b2b2b
        6 => Color::rgb(157, 119, 181), // #8a4fb0
        _ => Color::rgb(208, 153, 98),  // #d9822b
    }
}

// The colour of a role on a car (PALETTE.car of the game; police and ambulance are white whatever their paint; the bed is a shade darker).
fn role_colour(role: u8, style: u8, paint: u8) -> Color {
    let body = if style == POLICE || style == AMBULANCE { Color::rgb(255, 255, 255) } else { paint_colour(paint) };
    match role {
        ROLE_BODY => body,
        ROLE_BED => body.scaled(0.84),
        ROLE_GLASS => Color::rgb(61, 71, 88),
        ROLE_CHROME => Color::rgb(250, 250, 251),
        ROLE_TIRE => Color::rgb(51, 53, 60),
        ROLE_HEAD => Color::rgb(255, 243, 196),
        ROLE_TAIL => Color::rgb(217, 101, 90),
        ROLE_BLUE => Color::rgb(76, 116, 201),
        ROLE_RED => Color::rgb(204, 100, 100),
        ROLE_WHITE => Color::rgb(240, 242, 246),
        ROLE_DARK => Color::rgb(42, 44, 48),
        _ => Color::rgb(93, 88, 82),
    }
}

fn vertex(m: &mut SkinMesh, bone: usize, p: Vec3) -> u32 {
    let l = p.length();
    if l > m.radius {
        m.radius = l;
    }
    m.positions.push(p - bone_rest(bone));
    m.bones.push(bone as u32);
    (m.positions.len() - 1) as u32
}

// A triangle wound so that it faces away from the point `inside`.
fn face(m: &mut SkinMesh, bone: usize, a: Vec3, b: Vec3, c: Vec3, inside: Vec3, col: Color) {
    let n = (b - a).cross(c - a);
    let mid = (a + b + c) * (1.0 / 3.0);
    let ia = vertex(m, bone, a);
    let ib = vertex(m, bone, b);
    let ic = vertex(m, bone, c);
    if n.dot(mid - inside) >= 0.0 {
        m.add_tri(ia, ib, ic, col);
    } else {
        m.add_tri(ia, ic, ib, col);
    }
}

fn quad(m: &mut SkinMesh, a: Vec3, b: Vec3, c: Vec3, d: Vec3, inside: Vec3, col: Color) {
    face(m, 0, a, b, c, inside, col);
    face(m, 0, a, c, d, inside, col);
}

// A box of the car, without its underside (no camera gets below a car).
fn add_box(m: &mut SkinMesh, b: &CarBox, col: Color) {
    let x0 = ((b.at[0] - b.size[0] * 0.5) * 0.01) as f32;
    let x1 = ((b.at[0] + b.size[0] * 0.5) * 0.01) as f32;
    let y0 = (b.at[2] * 0.01) as f32;
    let y1 = ((b.at[2] + b.size[2]) * 0.01) as f32;
    let z0 = ((b.at[1] - b.size[1] * 0.5) * 0.01) as f32;
    let z1 = ((b.at[1] + b.size[1] * 0.5) * 0.01) as f32;
    let inside = Vec3::new((x0 + x1) * 0.5, (y0 + y1) * 0.5, (z0 + z1) * 0.5);
    let l = [x0, y0, z0];
    let h = [x1, y1, z1];
    quad(m, corner(&l, &h, 2), corner(&l, &h, 3), corner(&l, &h, 7), corner(&l, &h, 6), inside, col); // top
    quad(m, corner(&l, &h, 0), corner(&l, &h, 1), corner(&l, &h, 3), corner(&l, &h, 2), inside, col);
    quad(m, corner(&l, &h, 4), corner(&l, &h, 5), corner(&l, &h, 7), corner(&l, &h, 6), inside, col);
    quad(m, corner(&l, &h, 0), corner(&l, &h, 4), corner(&l, &h, 6), corner(&l, &h, 2), inside, col);
    quad(m, corner(&l, &h, 1), corner(&l, &h, 5), corner(&l, &h, 7), corner(&l, &h, 3), inside, col);
}

// Corner k of a box from `l` to `h`: bit 0 takes the high x, bit 1 the high y, bit 2 the high z.
fn corner(l: &[f32; 3], h: &[f32; 3], k: usize) -> Vec3 {
    Vec3::new(if k & 1 != 0 { h[0] } else { l[0] }, if k & 2 != 0 { h[1] } else { l[1] }, if k & 4 != 0 { h[2] } else { l[2] })
}

// A wheel as a prism along the axle, with its outer face only (the inner one is against the body). Every second wedge of the hub cap
// is a shade darker, so that the wheel can be seen to turn.
fn add_wheel(m: &mut SkinMesh, bone: usize, b: &CarBox, col: Color) {
    let cx = (b.at[0] * 0.01) as f32;
    let cy = (b.at[2] * 0.01) as f32;
    let cz = (b.at[1] * 0.01) as f32;
    let r = (b.size[0] * 0.01) as f32;
    let half = (b.size[1] * 0.005) as f32;
    let out = if b.at[1] > 0.0 { half } else { -half };
    let inside = Vec3::new(cx, cy, cz);
    let cap = Vec3::new(cx, cy, cz + out);
    for k in 0..WHEEL_SIDES {
        let a0 = (k as f32) * (TWO_PI / (WHEEL_SIDES as f32));
        let a1 = ((k + 1) as f32) * (TWO_PI / (WHEEL_SIDES as f32));
        let x0 = cx + r * cos(a0);
        let y0 = cy + r * sin(a0);
        let x1 = cx + r * cos(a1);
        let y1 = cy + r * sin(a1);
        let p0 = Vec3::new(x0, y0, cz - half);
        let p1 = Vec3::new(x1, y1, cz - half);
        let q0 = Vec3::new(x0, y0, cz + half);
        let q1 = Vec3::new(x1, y1, cz + half);
        face(m, bone, p0, p1, q1, inside, col);
        face(m, bone, p0, q1, q0, inside, col);
        let shade = if b.role == ROLE_CHROME && k % 2 == 1 { col.scaled(0.68) } else { col };
        face(m, bone, cap, Vec3::new(x0, y0, cz + out), Vec3::new(x1, y1, cz + out), inside, shade);
    }
}

// The mesh of one style in one paint: bone 0 is the body, bones 1 to 4 the wheels (their vertices about the wheel's centre).
pub fn car_mesh(style: u8, paint: u8) -> SkinMesh {
    let boxes = car_parts(style);
    let mut m = SkinMesh::new();
    let mut wheel = 0usize;
    for b in boxes.iter() {
        let col = role_colour(b.role, style, paint);
        m.mat = match b.role {
            ROLE_BODY | ROLE_BED | ROLE_CHROME | ROLE_BLUE | ROLE_RED | ROLE_WHITE => MAT_ENAMEL,
            ROLE_GLASS => MAT_GLASS,
            _ => MAT_PLAIN,
        };
        if b.wheel {
            add_wheel(&mut m, 1 + wheel / 2, b, col);
            wheel += 1;
        } else {
            add_box(&mut m, b, col);
        }
    }
    m
}
