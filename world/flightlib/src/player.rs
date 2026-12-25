// player - what a person at a keyboard and mouse asks of the An-2, as `Controls`: the throttle lever (keys and wheel), the taxi range of
// the lever, the parking brake and the wheel brakes, the steering on the ground (rudder, differential braking and a heading hold) and the
// stick. The two programs that can be flown by hand (world/worldlib's flight.rs, world/flightview) call `Player::controls` once a
// frame with what the keys say; the scripted pilots (pilot.rs, the world's autopilot) do not use it, so their flights do not depend on it.
//
// On the ground the plane is steered by the tail wheel (it grips only below about 50 km/h) and by braking the main wheel on the inside of
// the turn: `Controls::steer_brake`. The rudder key gives both at once, the braking fading out between `BRAKE_FADE_FROM` and
// `BRAKE_FADE_TO` so that it cannot swing the plane round (or on to its nose) on the take-off roll, where the rudder in the slipstream
// takes over.

use fang::math::clamp;

use crate::model::{Controls, Plane};
use crate::pilot::{heading_rudder, wings_level};

pub const LEVER_RATE: f32 = 0.4; // the throttle lever's travel per second while a key is down
pub const WHEEL_NOTCH: f32 = 0.05; // and per notch of the mouse wheel
pub const TAXI_TOP: f32 = 0.30; // the lever's taxi range: 0 .. TAXI_TOP asks for a ground speed instead of a power
pub const TAXI_BLEND: f32 = 0.10; // above TAXI_TOP the taxi governor fades out over this much lever
pub const TAXI_SPEED: f32 = 6.5; // the ground speed at the top of the range, m/s (23 km/h)
const GOV_BASE: f32 = 0.04; // the governor's power at the speed it is asked for (the plane's rolling resistance on grass)
const GOV_GAIN: f32 = 0.10; // and its change per m/s of speed error
pub const BRAKE_FADE_FROM: f32 = 11.0; // m/s: the differential braking is whole below this ground speed (40 km/h) ...
pub const BRAKE_FADE_TO: f32 = 25.0; // ... and gone at this one (90 km/h)
pub const BRAKE_GAIN: f32 = 0.4; // the share of a wheel's full braking the pedal gives
const BRAKE_TOP: f32 = 0.6; // the most the brake key gives: more lifts the tail wheel off the ground (the plane noses over on to it when it stops)
const BRAKE_REST: f32 = 0.35; // the wheel brakes held at a standstill, as a share of the full braking ...
const BRAKE_EASE: f32 = 2.0; // ... and the ground speed (m/s) that adds the rest
pub const RUDDER_AIR: f32 = 0.7; // the rudder keys' travel in the air (on the ground they give the whole pedal)
const STICK_KEY_E: f32 = 0.5; // the pitch keys' travel
const STICK_KEY_A: f32 = 0.55; // and the roll keys'
const YAW_SETTLED: f32 = 0.02; // rad/s: the heading hold takes the heading it has once the plane turns slower than this

// What the keyboard and the mouse say this frame.
#[derive(Clone, Copy)]
pub struct Keys {
    pub elevator: f32, // pitch: + pulls (the keys and the virtual stick together, before the clamp)
    pub aileron: f32,  // roll: + right
    pub rudder: f32,   // -1 (left key), 0, +1 (right key): the pedal keys, not yet scaled
    pub throttle_up: bool,
    pub throttle_down: bool,
    pub notches: i32, // mouse wheel, + up (more throttle)
    pub space: bool,  // the wheel brakes
}

impl Keys {
    pub fn none() -> Keys {
        Keys { elevator: 0.0, aileron: 0.0, rudder: 0.0, throttle_up: false, throttle_down: false, notches: 0, space: false }
    }
}

// The power the engine is asked for by a lever at `lever` (0..1) for a plane rolling at `gs` m/s: the lever itself, except on the ground in
// the taxi range, where the lever asks for a ground speed (0 at the bottom, TAXI_SPEED at TAXI_TOP) and the engine is given what holds it:
// a plane on its wheels does not otherwise settle at a taxi speed (the engine pulls at any speed there, the rolling resistance is small).
pub fn throttle_command(lever: f32, gs: f32, on_ground: bool) -> f32 {
    if !on_ground || lever >= TAXI_TOP + TAXI_BLEND {
        return lever;
    }
    if lever <= 0.0 {
        return 0.0;
    }
    let want = TAXI_SPEED * lever.min(TAXI_TOP) / TAXI_TOP;
    let g = clamp(GOV_BASE + GOV_GAIN * (want - gs), 0.0, TAXI_TOP);
    if lever <= TAXI_TOP {
        return g;
    }
    let w = (lever - TAXI_TOP) / TAXI_BLEND;
    g + (lever - g) * w
}

// How much of the differential braking a ground speed (m/s) allows: 1 up to BRAKE_FADE_FROM, 0 from BRAKE_FADE_TO.
pub fn brake_fade(gs: f32) -> f32 {
    clamp((BRAKE_FADE_TO - gs) / (BRAKE_FADE_TO - BRAKE_FADE_FROM), 0.0, 1.0)
}

#[derive(Clone, Copy)]
pub struct Player {
    pub lever: f32,     // the throttle lever, 0..1
    pub parking: bool,  // the parking brake (on at the start; the first throttle-up or a tap of the brake key lets it go)
    pub braking: bool,  // the wheel brakes are applied (for the HUD)
    hold: f32,          // the heading the plane keeps on the ground with the assist on, radians
    tracking: bool,     // the hold follows the plane's heading (it is turning, or has not touched down yet)
    prev_space: bool,
}

impl Player {
    pub fn new() -> Player {
        Player { lever: 0.0, parking: true, braking: false, hold: 0.0, tracking: true, prev_space: false }
    }

    // The player sits down in a plane: lever at idle, parking brake on, the heading hold on the way it points.
    pub fn board(&mut self, plane: &Plane) {
        let (_b, _p, hd) = plane.bank_pitch_heading();
        self.lever = 0.0;
        self.parking = true;
        self.braking = false;
        self.tracking = true;
        self.prev_space = false;
        self.hold = hd;
    }

    // The heading hold and the brake key as they are, for a host that keeps them as numbers (worldlib's ride.rs): the heading held,
    // whether the hold still follows the plane, whether the brake key was down.
    pub fn inner(&self) -> (f32, bool, bool) {
        (self.hold, self.tracking, self.prev_space)
    }

    pub fn set_inner(&mut self, hold: f32, tracking: bool, prev_space: bool) {
        self.hold = hold;
        self.tracking = tracking;
        self.prev_space = prev_space;
    }

    // The heading the hold keeps (radians, 0 north).
    pub fn held_heading(&self) -> f32 {
        self.hold
    }

    // One frame: `base` carries what the player has set apart from this (flaps, assist, trim), `k` what the keys and the mouse say.
    pub fn controls(&mut self, plane: &Plane, base: &Controls, k: &Keys, dt: f32) -> Controls {
        let rd = plane.readouts();
        let (_b, _p, hd) = plane.bank_pitch_heading();
        let gs = rd.ground_speed_kmh / 3.6;
        // the throttle lever; the parking brake lets go when the player asks for power
        let mut up = false;
        if k.throttle_up {
            self.lever = self.lever + LEVER_RATE * dt;
            up = true;
        }
        if k.throttle_down {
            self.lever = self.lever - LEVER_RATE * dt;
        }
        if k.notches != 0 {
            self.lever = self.lever + WHEEL_NOTCH * (clamp(k.notches as f32, -40.0, 40.0));
            if k.notches > 0 {
                up = true;
            }
        }
        self.lever = clamp(self.lever, 0.0, 1.0);
        if up {
            self.parking = false;
        }
        // the wheel brakes: the brake key holds them; a tap of it lets the parking brake go
        if self.prev_space && !k.space {
            self.parking = false;
        }
        self.prev_space = k.space;
        // (held, they ease off as the plane comes to rest: a plane braked hard to a stop rocks back on its tail wheel and strikes it)
        let brakes = if self.parking { 1.0 } else if k.space { BRAKE_TOP * clamp(BRAKE_REST + gs / BRAKE_EASE, 0.0, 1.0) } else { 0.0 };
        self.braking = brakes > 0.5;
        // the pedals: the whole travel on the ground, less in the air; the main wheel on the inside of the turn brakes with them
        let key = clamp(k.rudder, -1.0, 1.0);
        let mut ru = key * RUDDER_AIR;
        let mut sb = 0.0;
        let mut a = k.aileron;
        if rd.on_ground {
            ru = key;
            if key != 0.0 {
                sb = key * brake_fade(gs) * BRAKE_GAIN;
                self.hold = hd;
                self.tracking = true;
            } else if base.assist {
                // the plane keeps its heading and its wings level by itself: the heading it has once it has stopped turning (not the one
                // it had before the turn), and while it is slow, whatever it has
                let r_yaw = -plane.omega.y;
                if self.tracking && r_yaw.abs() < YAW_SETTLED {
                    self.tracking = false;
                }
                if self.tracking || rd.ground_speed_kmh < 8.0 {
                    self.hold = hd;
                }
                ru = heading_rudder(plane, self.hold);
                if a == 0.0 {
                    a = wings_level(plane);
                }
            } else {
                self.hold = hd;
            }
        } else {
            self.hold = hd;
            self.tracking = true;
        }
        let mut c = *base;
        c.elevator = clamp(k.elevator, -1.0, 1.0);
        c.aileron = clamp(a, -1.0, 1.0);
        c.rudder = clamp(ru, -1.0, 1.0);
        c.steer_brake = sb;
        c.brakes = brakes;
        // (the governor does not pull against the brakes: that stands the plane on its nose)
        c.throttle = if k.space && self.lever < TAXI_TOP + TAXI_BLEND { 0.0 } else { throttle_command(self.lever, gs, rd.on_ground) };
        c
    }
}

// The keys' pitch and roll for a stick that has `stick_e`, `stick_a` (the mouse's virtual stick): the same numbers in both programs.
pub fn key_stick(stick_e: f32, stick_a: f32, pull: bool, push: bool, right: bool, left: bool) -> (f32, f32) {
    let mut e = stick_e;
    let mut a = stick_a;
    if pull {
        e += STICK_KEY_E;
    }
    if push {
        e -= STICK_KEY_E;
    }
    if right {
        a += STICK_KEY_A;
    }
    if left {
        a -= STICK_KEY_A;
    }
    (e, a)
}
