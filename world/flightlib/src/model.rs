// model - a rigid-body flight model of the An-2, simple enough to read.
//
// Frames: see geom.rs. Body axes are the model frame (X right, Y up, nose to -Z); a pitch rate is the body X rate (nose up
// positive), a roll rate is minus the body Z rate (right wing down positive) and a yaw rate is minus the body Y rate (nose right
// positive). World axes: X east, Y up, Z south; heading 0 is north (-Z), 90 degrees is east (+X).
//
// The step is fixed at 120 Hz: `Plane::step(dt, ..)` collects the caller's dt and runs as many substeps as it holds, so a given
// sequence of inputs gives the same flight whatever frame rate drives it (to within the time left over in the collector).
// What is drawn (`model_matrix`, the cameras) is not the state after the last substep but the one between the last two that the time
// left over points at (`drawn_pos`): a frame rate that is not 120 Hz gets an uneven number of substeps a frame (at 144 Hz five frames
// of one and one of none), and the picture would shake with it. So the picture is one substep (8 ms) behind the state.
//
// What it models: lift and drag from the angle of attack with a flap- and slat-dependent stall that mushes rather than snaps,
// sideslip force, control and damping moments in all three axes proportional to the dynamic pressure, a propeller whose thrust
// falls with airspeed, a slipstream that adds dynamic pressure over the wing roots and the tail (so the controls bite and the wing
// lifts during the take-off roll and at the stall), engine torque, ground effect, three wheels as spring dampers with rolling,
// braking and side friction (deadbeat, so a parked plane really stands still), a steerable tail wheel, and crash detection.

use fang::math::{atan2, clamp, cos, exp2, sin, Mat4, Quat, Vec3, PI};

use crate::an2::{self, Pose, Surfaces};
use crate::geom::*;

pub const GRAVITY: f32 = 9.80665;
const RHO0: f32 = 1.225;
pub const MASS: f32 = 4500.0;
pub const STEP: f32 = 1.0 / 120.0;
const CHASE_RATE: f32 = 7.9; // per second: how fast the chase camera closes on its place (step_chase_cam's 0.062 a substep)

const S_WING: f32 = WING_AREA;
const CHORD: f32 = 2.4;
const SPAN_REF: f32 = 18.2;
const I_PITCH: f32 = 22000.0; // about the body X axis
const I_YAW: f32 = 33000.0; // about the body Y axis
const I_ROLL: f32 = 16000.0; // about the body Z axis

// Lift: slope per radian, the zero-lift angle (clean and the shift the flaps give), the stall angle measured from zero lift.
const CL_SLOPE: f32 = 5.0;
const ALPHA0: f32 = -0.05;
const ALPHA0_FLAP: f32 = -0.17; // extra zero-lift angle at full flaps (about +0.85 CL)
const X_STALL: f32 = 0.45; // stall angle from the zero-lift angle, clean (the slats are what makes it this large)
const X_STALL_FLAP: f32 = 0.12; // extra stall range from the zero-lift angle that full flaps add (the angle itself drops)
// Drag
const CD0: f32 = 0.036;
const CD0_FLAP: f32 = 0.045;
const K_INDUCED: f32 = 0.14;
// Moments
const CM0: f32 = 0.115;
const CM0_FLAP: f32 = -0.11;
const CM_ALPHA: f32 = -1.4;
const CM_ELEV: f32 = 1.2; // per radian of elevator
const CM_Q: f32 = -14.0;
const MAX_ELEV: f32 = 0.44; // radians of elevator at full stick
const CL_AIL: f32 = 0.05; // per unit of aileron
const CL_P: f32 = -0.45;
const CL_BETA: f32 = -0.09;
const CL_R: f32 = 0.10;
const CN_BETA: f32 = 0.12;
const CN_RUD: f32 = 0.07; // per radian
const MAX_RUD: f32 = 0.44;
const CN_R: f32 = -0.40;
const CN_AIL: f32 = -0.006;
const CY_BETA: f32 = -0.55;
// Engine
const P_MAX: f32 = 745000.0;
const T_STATIC: f32 = 14500.0;
const CLIMB_HELP: f32 = 0.5; // the part of the weight along a climbing path that is carried at high power
const DISC_AREA: f32 = 10.18;
const FS_WING: f32 = 0.08; // share of the slipstream's dynamic pressure that reaches the wing
const FS_TAIL: f32 = 0.10;
const ENGINE_TORQUE_MAX: f32 = 3200.0; // N m at full power
pub const IDLE_RPM: f32 = 700.0; // the engine with no power asked for,
const CATCHES_RPM: f32 = 120.0; // and what the starter turns it over with until it runs by itself
// Landing gear
const GEAR_K: f32 = 170000.0; // N per metre, per main wheel
const GEAR_C: f32 = 14000.0; // N s per metre
const TAIL_K: f32 = 60000.0;
const TAIL_C: f32 = 6000.0;
const HARD_LANDING_LOAD: f32 = 95000.0; // N on one main wheel
const MAIN_BRAKE_MU: f32 = 0.45;

#[derive(Clone, Copy, PartialEq)]
pub enum Surface {
    Runway,
    Grass,
    Dirt,
    Sand,
    Water,
}

impl Surface {
    // rolling resistance coefficient
    fn rolling(self) -> f32 {
        match self {
            Surface::Runway => 0.02,
            Surface::Grass => 0.045,
            Surface::Dirt => 0.06,
            Surface::Sand => 0.12,
            Surface::Water => 0.5,
        }
    }
    // side (tyre) friction coefficient
    fn grip(self) -> f32 {
        match self {
            Surface::Runway => 0.9,
            Surface::Grass => 0.65,
            Surface::Dirt => 0.6,
            Surface::Sand => 0.5,
            Surface::Water => 0.1,
        }
    }
}

// What the world tells the flight model: the ground height (metres, the same axes as the plane) and its surface under a point.
pub trait Ground {
    fn height(&self, x: f32, z: f32) -> f32;
    fn surface(&self, x: f32, z: f32) -> Surface;
}

// Level ground of one surface at one height.
pub struct FlatGround {
    pub level: f32,
    pub surface: Surface,
}

impl FlatGround {
    pub fn new(level: f32, surface: Surface) -> FlatGround {
        FlatGround { level: level, surface: surface }
    }
}

impl Ground for FlatGround {
    fn height(&self, _x: f32, _z: f32) -> f32 {
        self.level
    }
    fn surface(&self, _x: f32, _z: f32) -> Surface {
        self.surface
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Crash {
    None,
    HardLanding,
    WingTip,
    Nose,
    Belly,
    Tail,
    Water,
    Obstacle,
}

impl Crash {
    pub fn name(self) -> &'static str {
        match self {
            Crash::None => "none",
            Crash::HardLanding => "hard landing",
            Crash::WingTip => "wing tip strike",
            Crash::Nose => "nose / propeller strike",
            Crash::Belly => "belly strike",
            Crash::Tail => "tail strike",
            Crash::Water => "water",
            Crash::Obstacle => "obstacle",
        }
    }
}

// The pilot's inputs. elevator: +1 pulls the nose up; aileron: +1 rolls right; rudder: +1 yaws right; throttle 0..1; flaps 0..1
// (the An-2's take-off setting is about 0.5, landing 1.0); brakes 0..1 (both main wheels); steer_brake -1..1, the differential braking
// of the main wheels (+1 brakes the right wheel and turns the plane right, -1 the left; on top of `brakes`, 0 for every scripted pilot);
// trim -1..1 shifts the elevator's zero (+ nose up). With `assist` on, the elevator asks for a climb angle (0 holds the flight path level), the aileron for a bank angle (0 holds
// wings level) and the rudder is coordinated automatically; on the ground the assist does nothing. `engine` false cuts the engine.
#[derive(Clone, Copy)]
pub struct Controls {
    pub elevator: f32,
    pub aileron: f32,
    pub rudder: f32,
    pub throttle: f32,
    pub flaps: f32,
    pub brakes: f32,
    pub steer_brake: f32,
    pub trim: f32,
    pub assist: bool,
    pub engine: bool,
}

impl Controls {
    pub fn new() -> Controls {
        Controls { elevator: 0.0, aileron: 0.0, rudder: 0.0, throttle: 0.0, flaps: 0.0, brakes: 0.0, steer_brake: 0.0, trim: 0.0, assist: false, engine: true }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum CameraKind {
    Chase,
    Cockpit,
    FlyBy,
}

// The instruments.
#[derive(Clone, Copy)]
pub struct Readouts {
    pub ias_kmh: f32,
    pub ground_speed_kmh: f32,
    pub altitude_msl: f32,
    pub altitude_agl: f32,
    pub vertical_speed: f32, // m/s, + up
    pub heading_deg: f32,    // 0..360, 0 north
    pub pitch_deg: f32,
    pub bank_deg: f32, // + right wing down
    pub rpm: f32,
    pub flaps: f32,
    pub throttle: f32,
    pub g_load: f32,
    pub stall_warning: bool,
    pub on_ground: bool,
    pub aoa_deg: f32,
}

#[derive(Clone, Copy)]
pub struct Plane {
    pub pos: Vec3,   // centre of gravity, metres
    pub vel: Vec3,   // m/s, world axes
    pub att: Quat,   // body -> world
    pub omega: Vec3, // rad/s, body axes (X pitch up, Y yaw left, Z roll left)
    pub wind: Vec3,  // m/s, the air's own motion (default calm)
    pub power: f32,  // engine power fraction 0..1 (lags the throttle)
    pub throttle: f32,
    pub running: bool, // the engine has been started: the first power asked for does that, `shut_down` ends it
    pub rpm: f32,      // of the propeller's engine or the main rotor: it takes its time up and down, whoever sits inside
    pub flaps: f32,
    pub elev: f32,
    pub ail: f32,
    pub rud: f32,
    pub brakes: f32,
    pub steer_brk: f32, // the differential braking now (-1 left wheel .. +1 right wheel)
    pub prop_angle: f32,
    pub time: f32,
    pub crash: Crash,
    pub wheel_load: [f32; 3], // N on the left main, right main and tail wheel
    pub g_load: f32,
    pub alpha: f32,
    pub stall_frac: f32,
    ap_int: f32,
    acc: f32,
    prev_pos: Vec3, // `pos` and `att` before the last substep, for what is drawn
    prev_att: Quat,
    prev_cam_pos: Vec3,
    prev_prop_angle: f32,
    ground_below: f32,
    pub heli: Option<crate::helicopter::HeliState>,
    cam_pos: Vec3,
    cam_dir: Vec3,
    fly_pos: Vec3,
}

// The attitude of the plane sitting on its three wheels on level ground: the pitch (nose up) and the height of the centre of
// gravity above the ground when the wheels just touch.
pub fn rest_pose() -> (f32, f32) {
    let dy = MAIN_LEFT.y - TAIL_WHEEL.y;
    let dz = MAIN_LEFT.z - TAIL_WHEEL.z;
    let th = atan2(-dy, -dz);
    let c = fang::math::cos(th);
    let s = fang::math::sin(th);
    // height of a contact point after pitching nose up by th: y' = y cos - z sin
    let h = -(MAIN_LEFT.y * c - MAIN_LEFT.z * s);
    (th, h)
}

// How fast an engine's revolutions change, rpm per second. The An-2's starter turns the propeller over until it catches, then it runs up to
// its idle: 3.5 s. Cut, it stands after 7 s.
fn winds_up(rpm: f32) -> f32 {
    if rpm < CATCHES_RPM { 60.0 } else { 400.0 }
}

fn winds_down(rpm: f32) -> f32 {
    20.0 + 0.35 * rpm
}

fn sqrt4(x: f32) -> f32 {
    x.sqrt().sqrt()
}

// the lift curve in the angle from zero lift: odd, linear to 70% of the stall angle, rounded to the peak, then a gentle drop
fn lift_curve(x: f32, xs: f32) -> f32 {
    let ax = x.abs();
    let sgn = if x < 0.0 { -1.0 } else { 1.0 };
    let x1 = 0.7 * xs;
    let peak = CL_SLOPE * (x1 + 0.5 * (xs - x1));
    let v;
    if ax <= x1 {
        v = CL_SLOPE * ax;
    } else if ax <= xs {
        let d = ax - x1;
        v = CL_SLOPE * x1 + CL_SLOPE * d - CL_SLOPE * d * d / (2.0 * (xs - x1));
    } else {
        // post-stall: 35% down over the next 0.15 rad, then toward the flat-plate curve
        let u = clamp((ax - xs) / 0.15, 0.0, 1.0);
        let low = peak * (1.0 - 0.35 * u);
        let w = clamp((ax - xs - 0.15) / 0.5, 0.0, 1.0);
        let fp = 1.1 * fang::math::sin(2.0 * ax);
        v = low * (1.0 - w) + fp * w;
    }
    sgn * v
}

impl Plane {
    // A plane parked on level ground at (x, z) with `heading` (radians, 0 north, clockwise), ground at height `ground`, engine idle
    // (`cold` stops it).
    pub fn parked(x: f32, z: f32, heading: f32, ground: f32) -> Plane {
        let (th, h) = rest_pose();
        let mut p = Plane::blank(Vec3::new(x, ground + h, z), heading);
        p.att = attitude(heading, th, 0.0);
        p.hold_drawn();
        p.update_cameras();
        p.cam_pos = p.chase_target();
        p.prev_cam_pos = p.cam_pos;
        p.fly_pos = p.pos + Vec3::new(22.0, 4.0, 22.0);
        p
    }

    // A plane with its centre of gravity at `pos`, level, flying at `speed` m/s along `heading`. (`pos` is where the centre of
    // gravity is: a position near the ground needs `parked`.)
    pub fn new(pos: Vec3, heading: f32) -> Plane {
        Plane::airborne(pos, heading, 0.0)
    }

    pub fn airborne(pos: Vec3, heading: f32, speed: f32) -> Plane {
        let mut p = Plane::blank(pos, heading);
        p.vel = attitude(heading, 0.0, 0.0).rotate(Vec3::new(0.0, 0.0, -speed));
        p.power = 0.5;
        p.throttle = 0.5;
        p.rpm = 1500.0;
        let trim = trim_elevator(speed, 0.0, p.rho());
        p.elev = trim;
        p.ap_int = trim;
        p.cam_pos = p.chase_target();
        p.prev_cam_pos = p.cam_pos;
        p.fly_pos = p.pos + Vec3::new(22.0, 4.0, 22.0);
        p
    }

    fn blank(pos: Vec3, heading: f32) -> Plane {
        Plane {
            pos: pos,
            vel: Vec3::ZERO,
            att: attitude(heading, 0.0, 0.0),
            omega: Vec3::ZERO,
            wind: Vec3::ZERO,
            power: 0.05,
            throttle: 0.0,
            running: true,
            rpm: IDLE_RPM,
            flaps: 0.0,
            elev: 0.0,
            ail: 0.0,
            rud: 0.0,
            brakes: 0.0,
            steer_brk: 0.0,
            prop_angle: 0.0,
            time: 0.0,
            crash: Crash::None,
            wheel_load: [0.0, 0.0, 0.0],
            g_load: 1.0,
            alpha: 0.0,
            stall_frac: 0.0,
            ap_int: 0.0,
            acc: 0.0,
            prev_pos: pos,
            prev_att: attitude(heading, 0.0, 0.0),
            prev_cam_pos: pos,
            prev_prop_angle: 0.0,
            ground_below: pos.y,
            heli: None,
            cam_pos: pos,
            cam_dir: Vec3::new(0.0, 0.0, -1.0),
            fly_pos: pos,
        }
    }

    // The engine as one finds it that has stood for long.
    pub fn cold(&mut self) {
        self.running = false;
        self.rpm = 0.0;
        self.power = 0.0;
        self.throttle = 0.0;
    }

    // Whoever flew it leaves it standing: it does not move any more, and the engine is cut. The propeller or the rotor turns on for a while
    // (`run_down`).
    pub fn shut_down(&mut self) {
        self.vel = Vec3::ZERO;
        self.omega = Vec3::ZERO;
        self.throttle = 0.0;
        self.running = false;
        if self.heli.is_some() {
            self.heli = Some(crate::helicopter::HeliState::new());
        }
    }

    // `dt` seconds of an aircraft that stands with its engine cut: only the propeller or the rotor moves, slower and slower.
    pub fn run_down(&mut self, dt: f32) {
        self.acc += dt.max(0.0).min(5.0);
        while self.acc >= STEP {
            self.acc -= STEP;
            self.hold_drawn();
            self.power = approach(self.power, 0.0, STEP / 0.7);
            let slows = if self.heli.is_some() { crate::helicopter::winds_down(self.rpm) } else { winds_down(self.rpm) };
            self.rpm = approach(self.rpm, 0.0, slows * STEP);
            self.turn(STEP);
        }
    }

    // The same, exactly `n` substeps (as `substeps`).
    pub fn substeps_run_down(&mut self, n: u32) {
        self.acc = 0.0;
        self.run_down(((n as f32) + 0.5) * STEP);
        self.acc = 0.0;
    }

    // The propeller or the rotor turns on for `h` seconds.
    fn turn(&mut self, h: f32) {
        if self.heli.is_some() {
            self.prop_angle += self.rpm * (2.0 * PI / 60.0) * h;
            if self.prop_angle > 2.0 * PI {
                self.prop_angle -= 2.0 * PI;
                self.prev_prop_angle -= 2.0 * PI;
            }
            return;
        }
        self.prop_angle = self.prop_angle + self.rpm * (2.0 * PI / 60.0) * h * 0.5;
        if self.prop_angle > 2.0 * PI * 64.0 {
            self.prop_angle = self.prop_angle - 2.0 * PI * 64.0;
            self.prev_prop_angle = self.prev_prop_angle - 2.0 * PI * 64.0;
        }
    }

    // The propeller or the rotor is drawn just so.
    pub fn turned_to(&mut self, angle: f32) {
        self.prop_angle = angle;
        self.prev_prop_angle = angle;
    }

    // Sets the attitude from heading (radians), pitch (nose up) and bank (right wing down), all in radians.
    pub fn set_attitude(&mut self, heading: f32, pitch: f32, bank: f32) {
        self.att = attitude(heading, pitch, bank);
        self.hold_drawn();
    }

    // What is drawn is the state as it is now, with nothing left of the way from the one before (the plane was put somewhere or stopped).
    fn hold_drawn(&mut self) {
        self.prev_pos = self.pos;
        self.prev_att = self.att;
        self.prev_cam_pos = self.cam_pos;
        self.prev_prop_angle = self.prop_angle;
    }

    // Where the plane is drawn: between the positions before and after the last substep, at the time the collector holds.
    pub fn drawn_pos(&self) -> Vec3 {
        self.prev_pos.lerp(self.pos, clamp(self.acc / STEP, 0.0, 1.0))
    }

    // And where the chase camera is drawn.
    pub fn drawn_cam_pos(&self) -> Vec3 {
        self.prev_cam_pos.lerp(self.cam_pos, clamp(self.acc / STEP, 0.0, 1.0))
    }

    // And the propeller / main-rotor blade angle between the last two substeps.
    pub fn drawn_prop_angle(&self) -> f32 {
        let t = clamp(self.acc / STEP, 0.0, 1.0);
        self.prev_prop_angle + (self.prop_angle - self.prev_prop_angle) * t
    }

    // And how it is turned there.
    pub fn drawn_att(&self) -> Quat {
        let a = self.prev_att;
        let b = self.att;
        // (a plane that stands still keeps its attitude to the bit)
        if a.x == b.x && a.y == b.y && a.z == b.z && a.w == b.w {
            return b;
        }
        let dot = a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w;
        let s = if dot < 0.0 { -1.0 } else { 1.0 };
        let t = clamp(self.acc / STEP, 0.0, 1.0);
        Quat::new(
            a.x + (b.x * s - a.x) * t,
            a.y + (b.y * s - a.y) * t,
            a.z + (b.z * s - a.z) * t,
            a.w + (b.w * s - a.w) * t,
        )
        .normalized()
    }

    pub fn crashed(&self) -> bool {
        self.crash != Crash::None
    }
    pub fn crash_reason(&self) -> Crash {
        self.crash
    }

    // The world's verdict: the plane has hit something the flight model does not know (a building, a tree, a rock). It stops where
    // it is, as after any crash (the first reason stays). `reason` is usually Crash::Obstacle.
    pub fn crash_into(&mut self, reason: Crash) {
        if self.crash == Crash::None && reason != Crash::None {
            self.crash = reason;
            self.vel = Vec3::ZERO;
            self.omega = Vec3::ZERO;
            self.hold_drawn();
        }
    }

    // Puts a wreck there, turned so: whoever moves it does it by rules of their own.
    pub fn lay(&mut self, pos: Vec3, att: Quat) {
        self.pos = pos;
        self.att = att;
        self.vel = Vec3::ZERO;
        self.omega = Vec3::ZERO;
        self.hold_drawn();
    }

    // How far below 'pos' the wreck's lowest point is, as it is turned.
    pub fn wreck_height(&self) -> f32 {
        if self.heli.is_none() {
            return self.lowest_point();
        }
        let s = crate::helicopter::SKID;
        let pts = [Vec3::new(-1.1, -s, -1.5), Vec3::new(1.1, -s, -1.5), Vec3::new(-1.1, -s, 1.5), Vec3::new(1.1, -s, 1.5), Vec3::new(0.0, 0.0, -2.6), Vec3::new(0.0, 0.98, 6.46)];
        let mut m = 0.0f32;
        for i in 0..pts.len() {
            m = m.max(-self.att.rotate(pts[i]).y);
        }
        m
    }

    // What has run into something in the air does not stay there: it drops until its lowest point is at 'floor' (metres). Once a
    // frame, before the step; nothing happens to a plane that has not crashed, or crashed on the ground.
    pub fn fall(&mut self, dt: f32, floor: f32) {
        if self.crash != Crash::Obstacle {
            return;
        }
        let rest = floor + self.wreck_height();
        if self.pos.y <= rest {
            self.vel = Vec3::ZERO;
            return;
        }
        let h = dt.max(0.0).min(0.1);
        self.vel.y = self.vel.y - GRAVITY * h;
        self.pos.y = (self.pos.y + self.vel.y * h).max(rest);
        self.hold_drawn();
    }

    // Moves the plane and its cameras over the ground plan by (dx, dz) metres: for a host that keeps its own origin near the plane, so
    // that the f32 positions stay small (at 48 km one f32 step is 3.9 mm, which shows as a shaking picture). Nothing else changes.
    pub fn shift(&mut self, dx: f32, dz: f32) {
        let d = Vec3::new(dx, 0.0, dz);
        self.pos = self.pos + d;
        self.prev_pos = self.prev_pos + d;
        self.cam_pos = self.cam_pos + d;
        self.prev_cam_pos = self.prev_cam_pos + d;
        self.fly_pos = self.fly_pos + d;
    }

    // For a host that has the aircraft's state from elsewhere (a shared world's, worldlib's flightshown.rs) and only shows it: from now on
    // the plane is as `now` has it, drawn just so, and the cameras that look on go on from where they were, `dt` seconds after the frame
    // before. The chase camera lags as it does after `step`, and by as much at any frame rate. (`now`'s origin is this one's.)
    pub fn show(&mut self, now: &Plane, dt: f32) {
        let was = self.chase_target_at(self.pos, self.att);
        let (cam, fly) = (self.cam_pos, self.fly_pos);
        *self = *now;
        self.fly_pos = fly;
        self.cam_pos = cam;
        if dt > 0.0 {
            // the camera goes towards a point that goes from `was` to `want` in this time: what is left of the way there fades
            let want = self.chase_target_at(self.pos, self.att);
            let behind = (want - was) * (1.0 / (CHASE_RATE * dt));
            let left = exp2(-CHASE_RATE * dt * 1.4426950);
            self.cam_pos = want - behind + (cam - was + behind) * left;
        }
        self.acc = 0.0;
        self.hold_drawn();
        self.update_cameras();
    }

    // Puts the chase camera at its place behind the plane and the fly-by camera ahead of it at once (after the plane was put
    // somewhere, so that the first frame does not show the camera sliding from where it was).
    pub fn snap_cameras(&mut self) {
        self.cam_pos = self.chase_target_at(self.pos, self.att);
        self.fly_pos = self.pos + Vec3::new(22.0, 4.0, 22.0);
        self.hold_drawn();
        self.update_cameras();
    }

    // Advances by `dt` seconds (any size: the collector runs fixed 1/120 s substeps and keeps the remainder).
    pub fn step<G: Ground>(&mut self, dt: f32, c: &Controls, ground: &G) {
        self.acc += dt;
        let mut n = 0;
        while self.acc >= STEP && n < 600 {
            self.acc -= STEP;
            n += 1;
            self.substep(STEP, c, ground);
        }
        if n >= 600 {
            self.acc = 0.0;
        }
        self.update_cameras();
    }

    // For a host that takes the plane a fixed time on instead of by frame times (worldlib's ride.rs): exactly `n` substeps with nothing
    // in the collector before or after. No cameras that look on from outside are moved.
    pub fn substeps<G: Ground>(&mut self, n: u32, c: &Controls, ground: &G) {
        self.acc = 0.0;
        for _k in 0..n {
            self.substep(STEP, c, ground);
        }
    }

    // The same for the helicopter. (The half substep over is what makes the collector run exactly `n`.) `c.trim_notches` count once.
    pub fn substeps_helicopter<G: Ground>(&mut self, n: u32, c: &crate::helicopter::HeliControls, ground: &G) {
        self.acc = 0.0;
        self.step_helicopter(((n as f32) + 0.5) * STEP, c, ground);
        self.acc = 0.0;
    }

    // The two numbers of the flight that are not public and that the next substep reads: the assist's trim and the ground under the
    // plane. With the public ones that ride.rs keeps (and `heli`) they are all it reads.
    pub fn inner(&self) -> (f32, f32) {
        (self.ap_int, self.ground_below)
    }

    pub fn set_inner(&mut self, ap_int: f32, ground_below: f32) {
        self.ap_int = ap_int;
        self.ground_below = ground_below;
    }

    pub fn helicopter(x: f32, z: f32, heading: f32, ground: f32) -> Plane {
        let mut p = Plane::blank(Vec3::new(x, ground + crate::helicopter::SKID, z), heading);
        p.heli = Some(crate::helicopter::HeliState::new());
        p.ground_below = ground;
        p.wheel_load[0] = crate::helicopter::MASS * GRAVITY;
        p.cold();
        p.snap_cameras();
        p
    }

    // ARMA 2-style rotorcraft flight model: a collective lever that stays where it is left (with a notch that holds the height),
    // governor torque droop, a gentle let-down close to the ground,
    // cyclic pitch/roll attitude with inertia and gentle damping, ground effect (IGE),
    // effective translational lift (ETL), tail-rotor anti-torque coupling & weathervaning,
    // vortex ring state (VRS / settling with power) with forward-cyclic recovery,
    // and toggleable Auto-Hover assist. Fixed 120 Hz substeps.
    pub fn step_helicopter<G: Ground>(&mut self, dt: f32, c: &crate::helicopter::HeliControls, ground: &G) {
        if let Some(mut h) = self.heli {
            if !self.crashed() {
                if !h.skid_contact && !c.auto_hover && c.trim_notches != 0 {
                    // the wheel moves the lever by notches, and stops at 0 on the way
                    let to = clamp(h.lever + 0.03 * clamp(c.trim_notches as f32, -20.0, 20.0), -0.5, 0.5);
                    h.lever = if to * h.lever < 0.0 || to.abs() < 0.001 { 0.0 } else { to };
                }
                h.auto_hover = c.auto_hover;
                self.heli = Some(h);
                // the rotor starts when the lever is first raised
                if c.collective > 0.0 || c.trim_notches > 0 {
                    self.running = true;
                }
            }
        } else {
            return;
        }
        self.acc += dt.max(0.0).min(5.0);
        let mut n = 0;
        while self.acc >= STEP && n < 600 {
            self.acc -= STEP;
            n += 1;
            self.hold_drawn();
            if self.crashed() {
                self.time += STEP;
                continue;
            }
            let mut h = match self.heli {
                Some(x) => x,
                None => return,
            };
            self.time += STEP;

            // ---- geometry and airspeed
            let rho = self.rho();
            let sigma = rho / RHO0;
            let vrel = self.vel - self.wind;
            let vb = self.att.conjugate().rotate(vrel);
            let u_fwd = (-vb.z).max(0.0);
            let v_horiz = (vrel.x * vrel.x + vrel.z * vrel.z).sqrt();
            let (bank, pitch, _hd) = self.bank_pitch_heading();
            let up = self.att.rotate(Vec3::new(0.0, 1.0, 0.0));
            let agl = (self.pos.y - self.ground_below - crate::helicopter::SKID).max(0.0);
            let airborne = !h.skid_contact && self.wheel_load[0] < 1.0;

            // ---- Ground Effect (IGE) and Effective Translational Lift (ETL)
            let ige_lin = clamp(1.0 - agl / crate::helicopter::ROTOR_DIAM, 0.0, 1.0);
            h.ige = ige_lin * ige_lin;
            let etl_u = clamp((v_horiz - 4.0) / 11.0, 0.0, 1.0);
            h.etl = etl_u * etl_u * (3.0 - 2.0 * etl_u);

            // ---- Vortex Ring State (settling with power)
            let vrs_target = if airborne && agl > 4.0 && v_horiz < 9.0 && self.vel.y < -4.2 && h.collective > 0.38 {
                let sink_f = clamp((-self.vel.y - 4.2) / 4.0, 0.0, 1.0);
                let slow_f = clamp((9.0 - v_horiz) / 5.5, 0.0, 1.0);
                let col_f = clamp((h.collective - 0.38) / 0.35, 0.0, 1.0);
                sink_f * slow_f * (0.45 + 0.55 * col_f)
            } else {
                0.0
            };
            let vrs_rate = if vrs_target > h.vrs { 1.15 } else { 2.4 };
            h.vrs = approach(h.vrs, vrs_target, vrs_rate * STEP);

            // ---- collective control (the lever, or auto-hover)
            let ready = self.running && self.rpm >= crate::helicopter::MIN_FLY_RPM;
            let col_in = clamp(c.collective, -1.0, 1.0);
            let hover_col = crate::helicopter::HOVER_COLLECTIVE;
            if !ready {
                h.collective_cmd = 0.0;
            } else if h.auto_hover {
                // The lever stays where it was, so that switching hover off gives back the climb, the sink or the height held before it.
                // Who climbs or sinks in hover, or lands, has chosen another height: then it goes to its notch, which holds that one.
                if !airborne || col_in.abs() >= 0.02 {
                    h.lever = 0.0;
                }
                h.press = 0.0;
                h.notch = 0.0;
                if !airborne && col_in <= 0.0 {
                    h.collective_cmd = approach(h.collective_cmd, 0.0, 1.2 * STEP);
                } else {
                    let target_vy = if col_in > 0.0 { col_in * 6.5 } else { (col_in * 3.8).max(-crate::helicopter::soft_sink(agl)) };
                    let env = (1.0 + 0.15 * h.ige) * (1.0 + 0.16 * h.etl) * up.y.max(0.5);
                    let base_c = clamp(hover_col / env, 0.22, 0.72);
                    h.collective_cmd = clamp(base_c + clamp((target_vy - self.vel.y) * 0.14, -0.45, 0.48), 0.0, 1.0);
                }
            } else if !airborne {
                h.press = 0.0;
                h.notch = 0.0;
                if col_in > 0.0 {
                    h.lever = crate::helicopter::LIFT_OFF;
                    h.collective_cmd = approach(h.collective_cmd, hover_col + h.lever, 0.90 * STEP);
                } else {
                    h.lever = 0.0;
                    h.collective_cmd = approach(h.collective_cmd, 0.0, 0.85 * STEP);
                }
            } else {
                // the lever: a tap moves it a little, holding moves it faster and faster, and it stays where it is let go. In its notch
                // at 0 it rests for a moment, so that one finds the place where the height is held.
                if col_in.abs() < 0.02 {
                    h.press = 0.0;
                    h.notch = 0.0;
                } else {
                    if h.press * col_in < 0.0 {
                        h.press = 0.0;
                    }
                    h.press += if col_in > 0.0 { STEP } else { -STEP };
                    if h.notch > 0.0 {
                        h.notch -= STEP;
                    } else {
                        let rate = 0.16 + 0.75 * clamp((h.press.abs() - 0.15) / 0.8, 0.0, 1.0);
                        let to = clamp(h.lever + rate * col_in * STEP, -0.5, 0.5);
                        if to * h.lever < 0.0 {
                            h.lever = 0.0;
                            h.notch = 0.4;
                        } else {
                            h.lever = to;
                        }
                    }
                }
                let level = hover_col / ((1.0 + 0.15 * h.ige) * (1.0 + 0.12 * h.etl));
                let mut want = level + h.lever;
                if h.lever == 0.0 {
                    want += clamp(-0.14 * self.vel.y, -0.25, 0.25);
                }
                let soft = crate::helicopter::soft_sink(agl);
                if h.lever <= 0.0 && agl < crate::helicopter::CUSHION_AGL && v_horiz < 14.0 && self.vel.y < -soft {
                    want = want.max(level + clamp(0.16 * (-soft - self.vel.y), 0.0, 0.3));
                }
                h.collective_cmd = approach(h.collective_cmd, clamp(want, 0.0, 1.0), 1.6 * STEP);
            }
            h.collective = approach(h.collective, h.collective_cmd, 3.2 * STEP);

            // ---- rotor RPM, governor, torque load & droop
            let nom_rpm = crate::helicopter::NOMINAL_RPM;
            h.torque = clamp(0.14 + 0.98 * h.collective * h.collective * (1.0 - 0.14 * h.etl) * (0.4 + 0.6 * sigma), 0.0, 1.25);
            if !self.running {
                self.rpm = approach(self.rpm, 0.0, crate::helicopter::winds_down(self.rpm) * STEP);
            } else if self.rpm < 290.0 {
                self.rpm = approach(self.rpm, nom_rpm, crate::helicopter::winds_up(self.rpm) * STEP);
            } else {
                let droop = if h.torque > 0.96 { 45.0 * (h.torque - 0.96) } else { 0.0 };
                let autorot = if h.collective < 0.25 && self.vel.y < -3.0 { clamp((-self.vel.y - 3.0) * 1.5, 0.0, 8.0) } else { 0.0 };
                let rpm_target = clamp(nom_rpm - droop + autorot, 250.0, 342.0);
                let rpm_rate = if rpm_target < self.rpm { 22.0 } else { 42.0 };
                self.rpm = approach(self.rpm, rpm_target, rpm_rate * STEP);
            }
            self.turn(STEP);
            h.rotor_phase += self.rpm * (2.0 * PI / 60.0) * STEP;
            if h.rotor_phase > 2.0 * PI * 64.0 {
                h.rotor_phase -= 2.0 * PI * 64.0;
            }

            // ---- cyclic and pedal attitude dynamics
            let cyc_p = clamp(c.pitch, -1.0, 1.0);
            let cyc_r = clamp(c.roll, -1.0, 1.0);
            let ped = clamp(c.yaw, -1.0, 1.0);
            self.elev = approach(self.elev, cyc_p, 6.0 * STEP);
            self.ail = approach(self.ail, cyc_r, 6.0 * STEP);
            self.rud = approach(self.rud, ped, 6.0 * STEP);
            let nr = self.rpm / nom_rpm;
            let auth = if ready { clamp(nr * nr, 0.4, 1.15) } else { 0.0 };
            let q_pitch = self.omega.x;
            let p_roll = -self.omega.z;
            let r_yaw = -self.omega.y;
            let pitch_acc;
            let roll_acc;
            let yaw_acc;
            if !airborne {
                pitch_acc = -10.0 * pitch - 6.0 * q_pitch;
                roll_acc = -10.0 * bank - 6.0 * p_roll;
                yaw_acc = -5.0 * r_yaw + (if ready { 0.35 * self.rud } else { 0.0 });
            } else if h.auto_hover {
                let fwd_w = self.att.rotate(Vec3::new(0.0, 0.0, -1.0));
                let mut fh = Vec3::new(fwd_w.x, 0.0, fwd_w.z);
                if fh.length_sq() < 1.0e-6 {
                    fh = Vec3::new(0.0, 0.0, -1.0);
                } else {
                    fh = fh.normalized();
                }
                let rt = Vec3::new(-fh.z, 0.0, fh.x);
                let v_fwd_h = self.vel.dot(fh);
                let v_rt_h = self.vel.dot(rt);
                let want_fwd = -self.elev * 9.0;
                let want_rt = self.ail * 9.0;
                let want_pitch = clamp(0.11 * (v_fwd_h - want_fwd), -0.32, 0.32);
                let want_bank = clamp(0.11 * (want_rt - v_rt_h), -0.32, 0.32);
                pitch_acc = 5.5 * (want_pitch - pitch) - 3.6 * q_pitch;
                roll_acc = 6.0 * (want_bank - bank) - 3.8 * p_roll;
                yaw_acc = 3.2 * (self.rud * 1.15 - r_yaw);
            } else {
                let p_lim = if pitch > 0.65 {
                    -(pitch - 0.65) * 4.5
                } else if pitch < -0.65 {
                    -(pitch + 0.65) * 4.5
                } else {
                    0.0
                };
                let b_lim = if bank > 1.05 {
                    -(bank - 1.05) * 4.5
                } else if bank < -1.05 {
                    -(bank + 1.05) * 4.5
                } else {
                    0.0
                };
                let blowback = 0.008 * u_fwd + 0.015 * (u_fwd - 48.0).max(0.0);
                let buff_p = h.vrs * 0.45 * cos(h.rotor_phase * 0.41);
                let buff_r = h.vrs * 0.55 * sin(h.rotor_phase * 0.53);
                // coming down close to the ground with the stick let go: it leans against what is left of the drift
                let (mut stay_p, mut stay_r) = (0.0, 0.0);
                if agl < crate::helicopter::CUSHION_AGL && h.lever <= 0.0 && v_horiz < 9.0 && self.elev.abs() < 0.1 && self.ail.abs() < 0.1 {
                    let near = clamp((crate::helicopter::CUSHION_AGL - agl) / 8.0, 0.0, 1.0) * clamp((9.0 - v_horiz) / 3.0, 0.0, 1.0);
                    stay_p = near * clamp(-0.07 * vb.z, -0.16, 0.16);
                    stay_r = near * clamp(-0.07 * vb.x, -0.16, 0.16);
                }
                pitch_acc = self.elev * 1.75 * auth - 2.7 * q_pitch - 2.6 * (pitch - stay_p) + blowback + p_lim + buff_p;
                roll_acc = self.ail * 2.25 * auth - 2.9 * p_roll - 2.4 * (bank - stay_r) + b_lim + buff_r;
                let ped_auth = (2.65 - 1.35 * clamp(u_fwd / 45.0, 0.0, 1.0)) * auth;
                let torque_yaw = 0.34 * (h.collective - hover_col) * auth;
                let weathervane = 0.042 * vb.x * clamp(u_fwd / 12.0, 0.0, 2.2);
                let turn_coord = 0.65 * sin(bank) * clamp(u_fwd / 16.0, 0.0, 1.0);
                yaw_acc = self.rud * ped_auth + torque_yaw + weathervane + turn_coord - 2.4 * r_yaw;
            }
            self.omega = Vec3::new(
                clamp(self.omega.x + pitch_acc * STEP, -4.0, 4.0),
                clamp(self.omega.y - yaw_acc * STEP, -4.0, 4.0),
                clamp(self.omega.z - roll_acc * STEP, -4.0, 4.0),
            );
            let dq = self.att.mul(Quat::new(self.omega.x, self.omega.y, self.omega.z, 0.0));
            self.att = Quat::new(
                self.att.x + 0.5 * STEP * dq.x,
                self.att.y + 0.5 * STEP * dq.y,
                self.att.z + 0.5 * STEP * dq.z,
                self.att.w + 0.5 * STEP * dq.w,
            )
            .normalized();
            h.slip = approach(h.slip, clamp(vb.x / 10.0 - 0.35 * r_yaw, -1.0, 1.0), 6.0 * STEP);

            // ---- translational forces
            let h_mass = crate::helicopter::MASS;
            let t_base = if h.collective <= hover_col {
                0.12 + 0.88 * (h.collective / hover_col)
            } else {
                1.0 + 0.62 * ((h.collective - hover_col) / (1.0 - hover_col))
            };
            let ige_mult = 1.0 + 0.15 * h.ige;
            let etl_mult = 1.0 + 0.12 * h.etl;
            let vrs_mult = 1.0 - 0.38 * h.vrs;
            let inflow = clamp(1.0 - 0.022 * vb.y * (1.0 - 0.85 * h.vrs), 0.72, 1.25);
            let thrust = h_mass * GRAVITY * t_base * (nr * nr) * (0.35 + 0.65 * sigma) * ige_mult * etl_mult * vrs_mult * inflow;
            self.g_load = thrust / (h_mass * GRAVITY);
            let q_x = 0.5 * rho * vb.x * vb.x.abs() * 4.2 + 0.12 * h_mass * vb.x;
            let q_y = 0.5 * rho * vb.y * vb.y.abs() * 5.0 + 0.22 * h_mass * vb.y * (1.0 - 0.85 * h.vrs);
            let q_z = 0.5 * rho * vb.z * vb.z.abs() * 2.65 + 0.04 * h_mass * vb.z;
            let f_drag_w = self.att.rotate(Vec3::new(-q_x, -q_y, -q_z));
            let f_w = up * thrust + f_drag_w + Vec3::new(0.0, -h_mass * GRAVITY, 0.0);
            self.vel = self.vel + f_w * (STEP / h_mass);
            self.pos = self.pos + self.vel * STEP;

            // ---- skid ground contact and crash detection
            self.ground_below = ground.height(self.pos.x, self.pos.z);
            let floor = self.ground_below + crate::helicopter::SKID;
            if self.pos.y <= floor {
                let hs = (self.vel.x * self.vel.x + self.vel.z * self.vel.z).sqrt();
                if ground.surface(self.pos.x, self.pos.z) == Surface::Water {
                    self.crash_into(Crash::Water);
                } else if up.y < 0.82 {
                    self.crash_into(Crash::WingTip);
                } else if self.vel.y < -5.2 {
                    self.crash_into(Crash::HardLanding);
                } else if hs > 14.0 && (self.vel.y < -2.2 || up.y < 0.92) {
                    self.crash_into(Crash::HardLanding);
                }
                self.pos.y = floor;
                if !self.crashed() {
                    if self.vel.y < 0.0 {
                        self.vel.y = 0.0;
                    }
                    let net_down = (h_mass * GRAVITY - thrust * up.y).max(0.0);
                    if net_down > 1.0 {
                        h.skid_contact = true;
                        self.wheel_load[0] = net_down;
                        let dv = 0.55 * (net_down / h_mass) * STEP;
                        if hs <= dv {
                            self.vel.x = 0.0;
                            self.vel.z = 0.0;
                        } else {
                            let s = (hs - dv) / hs;
                            self.vel.x = self.vel.x * s;
                            self.vel.z = self.vel.z * s;
                        }
                    } else {
                        h.skid_contact = false;
                        self.wheel_load[0] = 0.0;
                    }
                }
            } else {
                h.skid_contact = false;
                self.wheel_load[0] = 0.0;
            }
            self.power = clamp(h.torque, 0.0, 1.0);
            self.throttle = h.collective;
            self.stall_frac = h.vrs;
            self.heli = Some(h);
            self.step_chase_cam();
        }
        if n >= 600 {
            self.acc = 0.0;
        }
        self.update_cameras();
    }

    fn rho(&self) -> f32 {
        let h = self.pos.y.max(0.0);
        RHO0 * (1.0 - 8.3e-5 * h).max(0.4)
    }

    // body-frame unit axes in the world
    fn forward(&self) -> Vec3 {
        self.att.rotate(Vec3::new(0.0, 0.0, -1.0))
    }

    pub fn bank_pitch_heading(&self) -> (f32, f32, f32) {
        let f = self.att.rotate(Vec3::new(0.0, 0.0, -1.0));
        let r = self.att.rotate(Vec3::new(1.0, 0.0, 0.0));
        let u = self.att.rotate(Vec3::new(0.0, 1.0, 0.0));
        let hz = (f.x * f.x + f.z * f.z).sqrt();
        let pitch = atan2(f.y, hz);
        let bank = atan2(-r.y, u.y);
        let mut hd = atan2(f.x, -f.z);
        if hd < 0.0 {
            hd += 2.0 * PI;
        }
        (bank, pitch, hd)
    }

    fn substep<G: Ground>(&mut self, h: f32, c: &Controls, ground: &G) {
        self.hold_drawn();
        if self.crash != Crash::None {
            self.time += h;
            return;
        }
        let rho = self.rho();
        let sigma = rho / RHO0;
        let vrel = self.vel - self.wind;
        let vb = self.att.conjugate().rotate(vrel);
        let va = vb.length();
        let u = -vb.z; // forward airspeed
        let alpha = if va > 0.5 { atan2(-vb.y, u) } else { 0.0 };
        let vh = (vb.y * vb.y + vb.z * vb.z).sqrt();
        let beta = if va > 0.5 { atan2(vb.x, vh) } else { 0.0 };
        self.alpha = alpha;
        let q_dyn = 0.5 * rho * va * va;
        let (bank, _pitch, _hd) = self.bank_pitch_heading();
        let p_roll = -self.omega.z;
        let q_pitch = self.omega.x;
        let r_yaw = -self.omega.y;

        // ---- stall state
        let flap = self.flaps;
        let xs = X_STALL + X_STALL_FLAP * flap;
        let a0 = ALPHA0 + ALPHA0_FLAP * flap;
        let xa = alpha - a0;
        let stall_frac = clamp((xa.abs() - (xs - 0.04)) / 0.12, 0.0, 1.0);
        self.stall_frac = stall_frac;

        // ---- weight on the wheels decides whether the assist may act (it is for flying)
        let on_wheels = self.wheel_load[0] + self.wheel_load[1] + self.wheel_load[2] > 0.3 * MASS * GRAVITY;

        // ---- control targets (pilot or assist)
        let mut e_t = c.elevator;
        let mut a_t = c.aileron;
        let mut r_t = c.rudder;
        let mut rate = 2.8;
        let assist_on = c.assist && !on_wheels && va > 15.0;
        if !assist_on {
            // the assist's trim follows the elevator, so that switching it on is smooth
            self.ap_int = clamp(self.elev, -0.5, 0.5);
        }
        if assist_on {
            let gs = clamp(50.0 / va.max(15.0), 0.6, 3.5);
            let bank_t = c.aileron * 0.8;
            a_t = clamp(2.2 * gs * (bank_t - bank), -1.0, 1.0);
            let hs = (vrel.x * vrel.x + vrel.z * vrel.z).sqrt();
            let gamma = atan2(vrel.y, hs.max(1.0));
            // the last of the stick asks for the steep climb that full power can do, while there is the speed for it
            let steep = clamp((c.elevator - 0.6) / 0.4, 0.0, 1.0) * clamp((self.power - 0.6) / 0.3, 0.0, 1.0) * clamp((va - 34.0) / 5.0, 0.0, 1.0);
            let gam_t = c.elevator * 0.15 + 0.15 * steep;
            let gerr = gam_t - gamma;
            self.ap_int = clamp(self.ap_int + 0.6 * gerr * h, -0.5, 0.5);
            let qc = clamp(2.2 * gerr, -0.3, 0.3);
            let gs2 = clamp(2500.0 / (va * va).max(400.0), 0.4, 3.0);
            e_t = self.ap_int + gs2 * 1.1 * (qc - q_pitch);
            // keep clear of the stall: pull no harder than the angle just under it
            let lim = xs - 0.10 + a0;
            if alpha > lim {
                e_t = e_t - 6.0 * (alpha - lim);
            }
            e_t = clamp(e_t, -1.0, 1.0);
            r_t = clamp(c.rudder + 3.0 * gs * beta, -1.0, 1.0);
            rate = 4.0;
        }
        self.elev = approach(self.elev, e_t, rate * h);
        self.ail = approach(self.ail, a_t, rate * h);
        self.rud = approach(self.rud, r_t, rate * 1.2 * h);
        self.brakes = approach(self.brakes, clamp(c.brakes, 0.0, 1.0), 4.0 * h);
        self.steer_brk = approach(self.steer_brk, clamp(c.steer_brake, -1.0, 1.0), 6.0 * h);
        self.throttle = approach(self.throttle, clamp(c.throttle, 0.0, 1.0), 0.9 * h);
        self.flaps = approach(self.flaps, clamp(c.flaps, 0.0, 1.0), 0.25 * h);
        // the engine starts when power is first asked for, and gives none before it idles; then its revolutions go with the power
        if c.engine && c.throttle > 0.0 {
            self.running = true;
        }
        let on = c.engine && self.running;
        let idles = on && self.rpm >= IDLE_RPM;
        let target_power = if idles { 0.05 + 0.95 * self.throttle } else { 0.0 };
        self.power = approach(self.power, target_power, h / 0.7);
        self.rpm = if idles {
            // (faster than the power can change them: only an engine that was caught still running down is slowed by this)
            approach(self.rpm, IDLE_RPM + 1500.0 * self.power, 2200.0 * h)
        } else if on {
            approach(self.rpm, IDLE_RPM, winds_up(self.rpm) * h)
        } else {
            approach(self.rpm, 0.0, winds_down(self.rpm) * h)
        };
        let delta_e = clamp(self.elev + if c.assist { 0.0 } else { 0.4 * c.trim }, -1.0, 1.0) * MAX_ELEV;
        let delta_r = self.rud * MAX_RUD;

        // ---- thrust
        let u_pos = u.max(0.0);
        let pwr = P_MAX * self.power * (0.3 + 0.7 * sigma);
        let tstat = T_STATIC * self.power * (1.35 - 0.35 * self.power) * (0.3 + 0.7 * sigma);
        let a_k = tstat * 0.001;
        let eta = clamp(0.55 + 0.0035 * u_pos, 0.55, 0.80); // the propeller works better the faster it flies
        let b_k = eta * pwr / u_pos.max(1.0) * 0.001;
        let mut thrust = 0.0;
        if a_k > 1.0e-6 && b_k > 1.0e-6 {
            let a4 = a_k * a_k * a_k * a_k;
            let b4 = b_k * b_k * b_k * b_k;
            thrust = 1000.0 * a_k * b_k / sqrt4(a4 + b4);
        }
        // windmilling / idling propeller drag
        let windmill = 0.5 * rho * u_pos * u_pos * DISC_AREA * if on { 0.06 * (1.0 - self.power) } else { 0.10 };
        thrust = thrust - windmill;
        let slip = thrust.max(0.0) / DISC_AREA;
        let q_wing = q_dyn + FS_WING * slip;
        let q_tail = q_dyn + FS_TAIL * slip;

        // The climb is helped (not the real An-2, which needs 8 m forward for one up, too little for the mountains it stands among): at high
        // power a part of the weight along the climbing path is carried. Level flight, take-off runs and landings are untouched.
        let climb = clamp(self.vel.y / va.max(20.0), 0.0, 0.35);
        let help = if on && !on_wheels { CLIMB_HELP * clamp((self.power - 0.6) / 0.3, 0.0, 1.0) * climb * MASS * GRAVITY } else { 0.0 };

        // ---- lift, drag, side force (body axes)
        let cl = lift_curve(xa, xs) + 0.0;
        let aoa_abs = alpha.abs();
        let mut cd = CD0 + CD0_FLAP * flap;
        // ground effect: induced drag drops near the ground (the wings are about 2 m above the centre of gravity's lowest point)
        let hw = (self.pos.y - self.ground_below + 0.4).max(0.5);
        let ge = clamp((10.0 * hw / SPAN_REF) * (10.0 * hw / SPAN_REF), 0.0, 1.0e6);
        let phi = ge / (1.0 + ge);
        let cd_induced = K_INDUCED * cl * cl * phi; // the induced drag follows the wing's own dynamic pressure
        let sin_a = fang::math::sin(aoa_abs);
        cd = cd + 1.3 * sin_a * sin_a * clamp((aoa_abs - 0.25) / 0.3, 0.0, 1.0);
        cd = cd + 0.9 * beta * beta;
        let mut f_b = Vec3::ZERO;
        if va > 0.5 {
            let vhat = vb * (1.0 / va);
            let ld = Vec3::new(0.0, -vhat.z, vhat.y);
            let ldl = ld.length();
            if ldl > 1.0e-3 {
                f_b = f_b + ld * (q_wing * S_WING * cl / ldl);
            }
            f_b = f_b - vhat * (S_WING * (q_dyn * cd + q_wing * cd_induced));
            f_b.x = f_b.x + q_dyn * S_WING * CY_BETA * beta + q_tail * S_WING * 0.12 * delta_r;
        }
        // thrust acts along the nose
        f_b.z = f_b.z - thrust - help;

        // ---- moments (pilot sense), then body axes
        let vr = va.max(12.0);
        let ail_eff = self.ail * (1.0 - 0.6 * stall_frac);
        let a_eff = clamp(alpha, -0.7, 0.7);
        let flap_cm = CM0 + CM0_FLAP * flap;
        let stall_nose = 0.30 * stall_frac;
        let m_pitch = S_WING * CHORD
            * (q_dyn * (flap_cm + CM_ALPHA * a_eff - stall_nose) + q_tail * (CM_ELEV * delta_e + CM_Q * (CHORD / (2.0 * vr)) * q_pitch));
        let qsb = q_dyn * S_WING * SPAN_REF;
        let torque = ENGINE_TORQUE_MAX * self.power;
        let l_roll = qsb * (CL_AIL * ail_eff + CL_P * (SPAN_REF / (2.0 * vr)) * p_roll + CL_BETA * beta + CL_R * (SPAN_REF / (2.0 * vr)) * r_yaw)
            - torque;
        let n_yaw = qsb * (CN_BETA * beta + CN_R * (SPAN_REF / (2.0 * vr)) * r_yaw + CN_AIL * ail_eff)
            + q_tail * S_WING * SPAN_REF * CN_RUD * delta_r
            - 0.8 * torque * clamp(1.0 - u_pos / 40.0, 0.0, 1.0);
        let mut m_b = Vec3::new(m_pitch, -n_yaw, -l_roll);

        // ---- gravity and contacts
        let mut f_w = self.att.rotate(f_b) + Vec3::new(0.0, -MASS * GRAVITY, 0.0);
        let w_omega = self.att.rotate(self.omega);
        let pts = [MAIN_LEFT, MAIN_RIGHT, TAIL_WHEEL];
        let mut new_load = [0.0f32; 3];
        let mut crash = Crash::None;
        let fwd = self.forward();
        let mut fh = Vec3::new(fwd.x, 0.0, fwd.z);
        if fh.length_sq() < 1.0e-6 {
            fh = Vec3::new(0.0, 0.0, -1.0);
        }
        fh = fh.normalized();
        let ground_speed = (self.vel.x * self.vel.x + self.vel.z * self.vel.z).sqrt();
        let steer = if ground_speed < 14.0 { self.rud * 0.5 * clamp(1.0 - ground_speed / 14.0, 0.0, 1.0) } else { 0.0 };
        let mut ground_here = ground.height(self.pos.x, self.pos.z);
        for i in 0..3 {
            let rb = pts[i];
            let rw = self.att.rotate(rb);
            let pw = self.pos + rw;
            let gh = ground.height(pw.x, pw.z);
            let pen = gh - pw.y;
            if i == 0 {
                ground_here = gh;
            }
            if pen <= 0.0 {
                continue;
            }
            let surf = ground.surface(pw.x, pw.z);
            if surf == Surface::Water {
                crash = Crash::Water;
            }
            let vc = self.vel + w_omega.cross(rw);
            let (k, cd_) = if i == 2 { (TAIL_K, TAIL_C) } else { (GEAR_K, GEAR_C) };
            let mut n = k * pen - cd_ * vc.y;
            if pen > 0.4 {
                n = n + 600000.0 * (pen - 0.4);
            }
            if n < 0.0 {
                n = 0.0;
            }
            new_load[i] = n;
            if i < 2 && n > HARD_LANDING_LOAD {
                crash = Crash::HardLanding;
            }
            // wheel axes on the ground: the heading (the tail wheel's steered), and the right-hand side
            let mut fw = fh;
            if i == 2 {
                let cs = fang::math::cos(steer);
                let sn = fang::math::sin(steer);
                // steer right = the wheel turns toward +X when the nose points to -Z
                fw = Vec3::new(fh.x * cs + fh.z * sn, 0.0, -fh.x * sn + fh.z * cs);
            }
            let rt = Vec3::new(-fw.z, 0.0, fw.x);
            let v_long = vc.dot(fw);
            let v_lat = vc.dot(rt);
            let mc = if i == 2 { 700.0 } else { 1500.0 };
            let mu_roll = surf.rolling();
            // the wheel brakes, and on top of them the differential braking of the wheel on the inside of the turn
            let mut brk = self.brakes;
            if i == 0 {
                brk = clamp(brk + (-self.steer_brk).max(0.0), 0.0, 1.0);
            } else if i == 1 {
                brk = clamp(brk + self.steer_brk.max(0.0), 0.0, 1.0);
            }
            let mu_brk = if i < 2 { MAIN_BRAKE_MU * brk } else { 0.0 };
            let f_long = -clamp(mc * v_long / h, -(mu_roll + mu_brk) * n, (mu_roll + mu_brk) * n);
            let f_lat = -clamp(mc * v_lat / h, -surf.grip() * n, surf.grip() * n);
            let fc = Vec3::new(0.0, n, 0.0) + fw * f_long + rt * f_lat;
            f_w = f_w + fc;
            let tb = self.att.conjugate().rotate(rw.cross(fc));
            m_b = m_b + tb;
        }
        self.wheel_load = new_load;
        self.ground_below = ground_here;
        // crash points
        for i in 0..CRASH_POINTS.len() {
            let pw = self.pos + self.att.rotate(CRASH_POINTS[i]);
            let gh = ground.height(pw.x, pw.z);
            if pw.y < gh && crash == Crash::None {
                crash = match CRASH_KIND[i] {
                    0 => Crash::WingTip,
                    1 => Crash::Nose,
                    2 => Crash::Belly,
                    _ => Crash::Tail,
                };
            }
        }
        if self.pos.y < ground.height(self.pos.x, self.pos.z) - 0.2 {
            crash = Crash::Belly;
        }

        // ---- integrate
        let acc_nongrav = (f_w - Vec3::new(0.0, -MASS * GRAVITY, 0.0)) * (1.0 / MASS);
        let up_w = self.att.rotate(Vec3::new(0.0, 1.0, 0.0));
        self.g_load = acc_nongrav.dot(up_w) / GRAVITY;
        // gyroscopic coupling of the rigid body
        let w = self.omega;
        let gyro = Vec3::new(w.y * w.z * (I_ROLL - I_YAW), w.z * w.x * (I_PITCH - I_ROLL), w.x * w.y * (I_YAW - I_PITCH));
        let wd = Vec3::new((m_b.x - gyro.x) / I_PITCH, (m_b.y - gyro.y) / I_YAW, (m_b.z - gyro.z) / I_ROLL);
        self.omega = self.omega + wd * h;
        self.vel = self.vel + f_w * (h / MASS);
        self.pos = self.pos + self.vel * h;
        let dq = self.att.mul(Quat::new(self.omega.x, self.omega.y, self.omega.z, 0.0));
        self.att = Quat::new(
            self.att.x + 0.5 * h * dq.x,
            self.att.y + 0.5 * h * dq.y,
            self.att.z + 0.5 * h * dq.z,
            self.att.w + 0.5 * h * dq.w,
        )
        .normalized();
        // propeller angle follows the engine rpm
        self.turn(h);
        self.time += h;
        self.step_chase_cam();
        if crash != Crash::None {
            self.crash = crash;
            self.vel = Vec3::ZERO;
            self.omega = Vec3::ZERO;
        }
    }

    // ---------------------------------------------------------------- instruments

    pub fn readouts(&self) -> Readouts {
        let rho = self.rho();
        let vrel = self.vel - self.wind;
        let q = 0.5 * rho * vrel.length_sq();
        let ias = (2.0 * q / RHO0).sqrt() * 3.6;
        let (bank, pitch, hd) = self.bank_pitch_heading();
        let gs = (self.vel.x * self.vel.x + self.vel.z * self.vel.z).sqrt();
        let lowest = if self.heli.is_some() { crate::helicopter::SKID } else { self.lowest_point() };
        let agl = self.pos.y - self.ground_below - lowest;
        let lim = X_STALL + X_STALL_FLAP * self.flaps + ALPHA0 + ALPHA0_FLAP * self.flaps - 0.08;
        let wheels = self.wheel_load[0] + self.wheel_load[1] + self.wheel_load[2];
        Readouts {
            ias_kmh: ias,
            ground_speed_kmh: gs * 3.6,
            altitude_msl: self.pos.y,
            altitude_agl: agl,
            vertical_speed: self.vel.y,
            heading_deg: hd * 180.0 / PI,
            pitch_deg: pitch * 180.0 / PI,
            bank_deg: bank * 180.0 / PI,
            rpm: self.rpm,
            flaps: self.flaps,
            throttle: match self.heli { Some(h) => h.collective, None => self.throttle },
            g_load: self.g_load,
            stall_warning: self.heli.is_none() && self.alpha > lim && wheels < 1.0 && ias > 20.0,
            on_ground: wheels > 1.0,
            aoa_deg: self.alpha * 180.0 / PI,
        }
    }

    // The height of the wheel bottoms below the centre of gravity (a positive number), for the height above ground.
    fn lowest_point(&self) -> f32 {
        let mut m = 0.0f32;
        let pts = [MAIN_LEFT, MAIN_RIGHT, TAIL_WHEEL];
        for i in 0..3 {
            let y = -self.att.rotate(pts[i]).y;
            if y > m {
                m = y;
            }
        }
        m
    }

    // Total mechanical energy per unit mass of the point mass (J/kg), for checks.
    pub fn specific_energy(&self) -> f32 {
        GRAVITY * self.pos.y + 0.5 * self.vel.length_sq()
    }

    // ---------------------------------------------------------------- matrices and cameras

    // The deflections of the control surfaces as they are now (for the model's pose).
    pub fn surfaces(&self) -> Surfaces {
        Surfaces { elevator: self.elev, aileron: self.ail, rudder: self.rud, flaps: self.flaps }
    }

    // The bone matrices of the An-2 mesh for the current surfaces and propeller angle.
    pub fn pose(&self) -> Pose {
        an2::pose(&self.surfaces(), self.drawn_prop_angle())
    }

    // model -> world, in metres (rotation and translation, no scale), as the plane is drawn
    pub fn model_matrix(&self) -> Mat4 {
        let mut m = Mat4::from_quat(self.drawn_att());
        let p = self.drawn_pos();
        m.m[12] = p.x;
        m.m[13] = p.y;
        m.m[14] = p.z;
        m
    }

    fn chase_target_at(&self, pos: Vec3, att: Quat) -> Vec3 {
        let f = att.rotate(Vec3::new(0.0, 0.0, -1.0));
        let mut fh = Vec3::new(f.x, 0.0, f.z);
        if fh.length_sq() < 1.0e-4 {
            fh = Vec3::new(0.0, 0.0, -1.0);
        }
        fh = fh.normalized();
        pos - fh * 24.0 + Vec3::new(0.0, 6.5, 0.0)
    }

    fn chase_target(&self) -> Vec3 {
        self.chase_target_at(self.drawn_pos(), self.drawn_att())
    }

    // Runs once per fixed 120 Hz substep so the chase camera tracks smoothly at any frame rate.
    fn step_chase_cam(&mut self) {
        let want = self.chase_target_at(self.pos, self.att);
        self.cam_pos = self.cam_pos.lerp(want, 0.062);
    }

    fn update_cameras(&mut self) {
        // the fly-by camera stays put until the plane is far away or has passed, then jumps ahead of it
        let pos = self.drawn_pos();
        let d = pos - self.fly_pos;
        let f = self.drawn_att().rotate(Vec3::new(0.0, 0.0, -1.0));
        let dist = d.length();
        let passed = d.dot(f) > 40.0;
        if dist > 220.0 || passed && dist > 60.0 {
            let mut fh = Vec3::new(f.x, 0.0, f.z);
            if fh.length_sq() < 1.0e-4 {
                fh = Vec3::new(0.0, 0.0, -1.0);
            }
            fh = fh.normalized();
            let side = Vec3::new(-fh.z, 0.0, fh.x);
            let mut p = pos + fh * (self.vel.length() * 2.0 + 40.0) + side * 18.0;
            p.y = pos.y.max(p.y - 0.0) - 2.0;
            if p.y < self.ground_below + 2.0 {
                p.y = self.ground_below + 2.0;
            }
            self.fly_pos = p;
        }
        self.cam_dir = (pos - self.drawn_cam_pos()).normalized();
    }

    // The camera as (eye, target, up), in metres in the world axes.
    pub fn camera(&self, kind: CameraKind) -> (Vec3, Vec3, Vec3) {
        let up = Vec3::new(0.0, 1.0, 0.0);
        let pos = self.drawn_pos();
        let att = self.drawn_att();
        match kind {
            CameraKind::Chase => {
                let eye = self.drawn_cam_pos();
                if self.heli.is_some() {
                    let f = att.rotate(Vec3::new(0.0, 0.0, -1.0));
                    let mut fh = Vec3::new(f.x, 0.0, f.z);
                    if fh.length_sq() < 1.0e-4 {
                        fh = Vec3::new(0.0, 0.0, -1.0);
                    } else {
                        fh = fh.normalized();
                    }
                    (eye, pos + fh * 2.0 + Vec3::new(0.0, 0.8, 0.0), up)
                } else {
                    (eye, pos + att.rotate(Vec3::new(0.0, 0.0, -1.0)) * 4.0 + Vec3::new(0.0, 1.0, 0.0), up)
                }
            }
            CameraKind::Cockpit => {
                let seat = if self.heli.is_some() { Vec3::new(0.4, 0.48, -1.12) } else { PILOT_EYE };
                let eye = pos + att.rotate(seat);
                let look = eye + att.rotate(Vec3::new(0.0, 0.0, -10.0));
                (eye, look, att.rotate(up))
            }
            CameraKind::FlyBy => (self.fly_pos, pos, up),
        }
    }
}

// The indicated airspeed, km/h, at which the wing is at the top of its lift curve in level 1 g flight with the flaps at `flaps`, engine
// idle (the slipstream over the wing roots lowers it). For the instruments.
pub fn stall_ias_kmh(flaps: f32) -> f32 {
    let xs = X_STALL + X_STALL_FLAP * flaps;
    (2.0 * MASS * GRAVITY / (RHO0 * S_WING * lift_curve(xs, xs))).sqrt() * 3.6
}

// The elevator setting (-1..1) that balances the pitching moment in level flight at `speed` m/s with the flaps at `flaps`.
pub fn trim_elevator(speed: f32, flaps: f32, rho: f32) -> f32 {
    let q = 0.5 * rho * speed.max(10.0) * speed.max(10.0);
    let cl = MASS * GRAVITY / (q * S_WING);
    let alpha = cl / CL_SLOPE + ALPHA0 + ALPHA0_FLAP * flaps;
    let cm = CM0 + CM0_FLAP * flaps + CM_ALPHA * alpha;
    clamp(-cm / CM_ELEV / MAX_ELEV, -1.0, 1.0)
}

fn approach(v: f32, target: f32, max_step: f32) -> f32 {
    let d = target - v;
    if d > max_step {
        return v + max_step;
    }
    if d < -max_step {
        return v - max_step;
    }
    target
}

// heading (clockwise from north, radians), pitch up, bank right wing down -> body-to-world attitude
pub fn attitude(heading: f32, pitch: f32, bank: f32) -> Quat {
    let qy = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), -heading);
    let qp = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), pitch);
    let qr = Quat::from_axis_angle(Vec3::new(0.0, 0.0, -1.0), bank);
    qy.mul(qp).mul(qr).normalized()
}

// ---------------------------------------------------------------- mouse and keys

// A virtual stick for mouse flying: mouse motion moves it, it creeps back to the centre when the mouse is still.
#[derive(Clone, Copy)]
pub struct VirtualStick {
    pub x: f32, // + right
    pub y: f32, // + pull (nose up)
    pub sensitivity: f32,
    pub recentre: f32, // per second, the share of the deflection that returns
    pub invert: bool,
}

impl VirtualStick {
    pub fn new() -> VirtualStick {
        VirtualStick { x: 0.0, y: 0.0, sensitivity: 1.0 / 90.0, recentre: 0.35, invert: false }
    }
    // dx, dy: mouse motion in pixels (+ right, + down), dt in seconds. Moving the mouse down pulls the stick back (nose up) unless inverted.
    pub fn feed(&mut self, dx: i32, dy: i32, dt: f32) {
        self.x = clamp(self.x + (dx as f32) * self.sensitivity, -1.0, 1.0);
        let sy = if self.invert { -1.0 } else { 1.0 };
        self.y = clamp(self.y + (dy as f32) * self.sensitivity * sy, -1.0, 1.0);
        if dx == 0 && dy == 0 {
            let k = clamp(1.0 - self.recentre * dt, 0.0, 1.0);
            self.x = self.x * k;
            self.y = self.y * k;
        }
    }
    pub fn aileron(&self) -> f32 {
        self.x
    }
    pub fn elevator(&self) -> f32 {
        self.y
    }
}
