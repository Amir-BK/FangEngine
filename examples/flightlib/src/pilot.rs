// pilot - simple scripted pilots: the checks (examples/flightcheck) and the viewer's demo flights use them, and a world can use them
// to fly a plane that no one is flying. They look only at the plane's state and make `Controls`.

use fang::math::{atan2, clamp, cos, sin, PI};

use crate::model::{Controls, Plane};

pub fn wrap_pi(a: f32) -> f32 {
    let mut x = a;
    while x > PI {
        x -= 2.0 * PI;
    }
    while x < -PI {
        x += 2.0 * PI;
    }
    x
}

// A rudder (-1..1) that holds a heading (radians, 0 north) on the ground or in the air.
pub fn heading_rudder(p: &Plane, heading: f32) -> f32 {
    let (_b, _p, hd) = p.bank_pitch_heading();
    let err = wrap_pi(hd - heading);
    let r_yaw = -p.omega.y;
    clamp(-3.0 * err - 1.5 * r_yaw, -1.0, 1.0)
}

// An aileron (-1..1) that keeps the wings level.
pub fn wings_level(p: &Plane) -> f32 {
    let (bank, _p, _h) = p.bank_pitch_heading();
    let p_roll = -p.omega.z;
    clamp(-2.0 * bank - 0.8 * p_roll, -1.0, 1.0)
}

// Holds an indicated airspeed with the elevator: the pitch attitude follows the speed error and the elevator the attitude.
#[derive(Clone, Copy)]
pub struct SpeedHold {
    pub integ: f32,
}

impl SpeedHold {
    pub fn new() -> SpeedHold {
        SpeedHold { integ: 0.0 }
    }
    // `min_pitch` (radians) is the least nose-up attitude it may ask for (keeps a climb-out from sinking back).
    pub fn elevator(&mut self, p: &Plane, ias_target: f32, min_pitch: f32, dt: f32) -> f32 {
        let rd = p.readouts();
        let err = rd.ias_kmh - ias_target; // too fast: pull up
        let (_b, pitch, _h) = p.bank_pitch_heading();
        let pitch_t = clamp(self.integ + 0.004 * err, min_pitch, 0.5);
        self.integ = clamp(self.integ + 0.0015 * err * dt, -0.4, 0.4);
        clamp(2.5 * (pitch_t - pitch) - 1.2 * p.omega.x, -1.0, 1.0)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Phase {
    Roll,
    Climb,
    Cruise,
    Approach,
    Rollout,
}

#[derive(Clone, Copy)]
pub struct Pilot {
    pub phase: Phase,
    pub heading: f32,
    pub sh: SpeedHold,
    pub time: f32,
    pub touch_sink: f32,
    pub touch_ias: f32,
    pub touch_x: f32,
    pub touch_z: f32,
    // a point (metres) of the line the approach is flown along, towards `heading`
    pub line_x: f32,
    pub line_z: f32,
    last_vy: f32,
}

impl Pilot {
    // Takes off from where the plane stands, along its heading: full power, flaps 0.5, climb at 140 km/h, then a gentle left circle.
    pub fn takeoff(p: &Plane) -> Pilot {
        let (_b, _p, hd) = p.bank_pitch_heading();
        Pilot::new(Phase::Roll, hd)
    }

    // Flies an approach from wherever the plane is (flaps and power set, a 4 degree path) and lands, brakes on.
    pub fn landing(p: &Plane) -> Pilot {
        let (_b, _p, hd) = p.bank_pitch_heading();
        let mut pi = Pilot::new(Phase::Approach, hd);
        pi.line_x = p.pos.x;
        pi.line_z = p.pos.z;
        pi
    }

    fn new(phase: Phase, heading: f32) -> Pilot {
        Pilot { phase: phase, heading: heading, sh: SpeedHold::new(), time: 0.0, touch_sink: 0.0, touch_ias: 0.0, touch_x: 0.0, touch_z: 0.0, line_x: 0.0, line_z: 0.0, last_vy: 0.0 }
    }

    pub fn controls(&mut self, p: &Plane, dt: f32) -> Controls {
        let rd = p.readouts();
        let mut c = Controls::new();
        self.time += dt;
        match self.phase {
            Phase::Roll => {
                c.throttle = 1.0;
                c.flaps = 0.5;
                c.rudder = heading_rudder(p, self.heading);
                c.aileron = wings_level(p);
                c.elevator = if rd.ias_kmh > 90.0 { 0.12 } else { 0.0 };
                if self.time > 3.0 && !rd.on_ground {
                    self.phase = Phase::Climb;
                }
            }
            Phase::Climb => {
                c.throttle = 1.0;
                c.flaps = if rd.altitude_agl > 30.0 { 0.0 } else { 0.5 };
                c.rudder = heading_rudder(p, self.heading);
                c.aileron = wings_level(p);
                let min_pitch = if rd.altitude_agl < 20.0 { 0.05 } else { -0.5 };
                c.elevator = self.sh.elevator(p, 140.0, min_pitch, dt);
                if rd.altitude_agl > 400.0 {
                    self.phase = Phase::Cruise;
                }
            }
            Phase::Cruise => {
                c.assist = true;
                c.throttle = 0.7;
                c.aileron = -0.4;
            }
            Phase::Approach => {
                let agl = rd.altitude_agl;
                c.assist = true;
                c.flaps = 1.0;
                let gam = if agl > 14.0 { -0.075 } else { clamp(-0.015 - 0.0075 * agl, -0.075, 0.0) };
                c.elevator = gam / 0.15;
                c.throttle = if agl < 12.0 { 0.0 } else { clamp(0.35 - 0.02 * (rd.ias_kmh - 108.0), 0.0, 0.8) };
                // fly the line: turn towards it by up to 0.25 rad of heading, banking at most 0.3 rad
                let cross = (p.pos.x - self.line_x) * cos(self.heading) + (p.pos.z - self.line_z) * sin(self.heading);
                let want = self.heading - clamp(0.004 * cross, -0.25, 0.25);
                let err = wrap_pi(want - rd.heading_deg * PI / 180.0);
                c.aileron = clamp(1.5 * err, -0.35, 0.35);
                if rd.on_ground {
                    self.phase = Phase::Rollout;
                    self.touch_sink = -self.last_vy;
                    self.touch_ias = rd.ias_kmh;
                    self.touch_x = p.pos.x;
                    self.touch_z = p.pos.z;
                }
            }
            Phase::Rollout => {
                c.throttle = 0.0;
                c.elevator = 0.3;
                c.brakes = 0.8;
                c.rudder = heading_rudder(p, self.heading);
            }
        }
        if self.phase == Phase::Approach {
            c.rudder = 0.0;
        }
        self.last_vy = p.vel.y;
        c
    }

    // The plane's positions have moved by (dx, dz) (Plane::shift): the points the pilot holds move with them.
    pub fn shift(&mut self, dx: f32, dz: f32) {
        self.line_x += dx;
        self.line_z += dz;
        self.touch_x += dx;
        self.touch_z += dz;
    }

    // The distance rolled since touchdown, metres.
    pub fn rollout_distance(&self, p: &Plane) -> f32 {
        let dx = p.pos.x - self.touch_x;
        let dz = p.pos.z - self.touch_z;
        (dx * dx + dz * dz).sqrt()
    }
}

// the heading of a velocity vector, radians, for scripts that fly a course
pub fn course(vx: f32, vz: f32) -> f32 {
    atan2(vx, -vz)
}
