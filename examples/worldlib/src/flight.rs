// flight - the An-2 (examples/flightlib) in the world: the one aeroplane that stands on the apron of the airfield nearest the spawn, the
// player boarding and leaving it, the controls, the ground the flight model flies over (the world's own footing, water and runway),
// what the plane runs into, the cameras, and a scripted pilot (FANG_AUTOPILOT) for tests and captures.
//
// Everything about the plane that the game has to remember is in `Flight`; `Game` (game.rs) holds an `Option<Flight>` that is `Some` only
// when the world has airfields, calls `step_aboard` every frame while the player is aboard, and asks `view` / `parts` for the drawing.
//
// Units: the flight model works in metres (X east, Y up, Z south), the world in game units (1 m = 100/3 units; the world's x is X, its
// y is Z, its height is Y). The plane can be tens of kilometres from the world's origin, where an f32 metre position moves in steps of
// millimetres and the picture shakes: so the model works relative to an origin of its own (`Flight::origin`, f64 metres, whole multiples
// of ORIGIN_STEP) that follows the plane. Every conversion between the model's metres and game units adds it in f64, and everything that
// goes to the renderer is made in f64 relative to the chunk the camera is in (`ox`, `oy`).

use fang::host::{Input, KEY_B, KEY_R, KEY_V};
use fang::math::{atan2, clamp, cos, sin, Mat4, Quat, Vec3, PI};
use fang::render::Renderer;
use flightlib::an2::{An2, Part, Pose, DISC_ALPHA};
use flightlib::geom::CRASH_POINTS;
use flightlib::helicopter::{self, HeliControls, HeliState};
use fang::skin::SkinMesh;
use flightlib::model::{CameraKind, Controls, Crash, FlatGround, Ground, Plane, Surface, VirtualStick};
use flightlib::pilot::{heading_rudder, wrap_pi, Pilot};
use flightlib::player::{Keys, Player, key_stick};
use flightlib::units;
use worldgen::airfield::{Airfield, HALF_LEN, HALF_WID};

use crate::chunk::WATER_Y;
use crate::obstacle::Obstacle;
use crate::world::World;

pub const GU: f64 = 100.0 / 3.0; // game units per metre
pub const AUTO_OFF: u8 = 0;
pub const AUTO_TAKEOFF: u8 = 1;
pub const AUTO_CIRCUIT: u8 = 2;

const ORIGIN_STEP: f64 = 256.0; // metres: the model's origin is a whole multiple of this in X and in Z
const ORIGIN_REACH: f32 = 256.0; // the origin moves to the plane once the plane is farther than this from it, in X or in Z (at 2 km the cockpit view still moved by 0.2 px)
const CIRCUIT_AGL: f32 = 80.0; // the circuit's height above the ground, metres
const CIRCUIT_W: f32 = 800.0; // how far left of the runway the downwind leg is
const CIRCUIT_R: f32 = 350.0; // the turns' radius the legs are planned with
const CIRCUIT_GAMMA: f32 = -0.04; // the descent on the base leg and the turn onto final (the scripted landing's own is -0.075)
const CIRCUIT_CAP: f32 = -120.0; // where along the runway (from its centre, in the take-off direction) the base turn starts: the final approach starts here
const BOARD_REACH: f64 = 6.0; // metres from the fuselage's axis within which F boards
const ARRIVE_X: f32 = -3.2; // where the figure stands when it arrives (G): model metres, left of the nose and clear of the propeller
const ARRIVE_Z: f32 = -4.2;
const DOOR_X: f32 = -2.7; // where it steps out (F): beside the door, behind the wing
const DOOR_Z: f32 = 2.0;
const LEAVE_KMH: f32 = 5.0; // F leaves the plane on the ground below this speed
const SWEEP_POINTS: [usize; 9] = [0, 1, 2, 3, 4, 5, 6, 8, 9]; // crash points swept against the obstacles (geom::CRASH_POINTS indices)
const SWEEP_RADIUS: f64 = 10.0; // game units (30 cm)
const NEAR_REFRESH: f64 = 3000.0; // the airfield under the plane is looked up again after this many game units
// the fuselage as three walking obstacles: (model z, radius in metres)
const CABIN_CIRCLES: [(f32, f32); 3] = [(-1.55, 1.12), (0.2, 1.27), (1.55, 0.83)];
const BODY_CIRCLES: [(f32, f32); 3] = [(-4.0, 1.6), (-0.5, 1.9), (3.0, 1.6)];

// A fixed-point text of a number with one decimal, for the HUD.
pub fn tenths(v: f32) -> String {
    let neg = v < 0.0;
    let a = if neg { -v } else { v };
    let n = (a * 10.0 + 0.5) as i32;
    let mut s = String::new();
    if neg && n != 0 {
        s.push('-');
    }
    s.push_str(&format!("{}.{}", n / 10, n % 10));
    s
}

// The world as the flight model's ground: the footing (the terrain mesh with the roads and runways on it), never below the water
// surface; water below it; the runway and the apron of the airfield the plane is near.
pub struct WorldGround<'a> {
    pub world: &'a World,
    pub near: Option<Airfield>,
    pub origin: (f64, f64), // where the flight model's (x, z) = (0, 0) is, metres (Flight::origin)
}

impl<'a> WorldGround<'a> {
    pub fn new(world: &'a World, near: Option<Airfield>, origin: (f64, f64)) -> WorldGround<'a> {
        WorldGround { world: world, near: near, origin: origin }
    }

    // a point of the flight model's ground plan in game units
    fn game(&self, x: f32, z: f32) -> (f64, f64) {
        ((self.origin.0 + x as f64) * GU, (self.origin.1 + z as f64) * GU)
    }
}

// Is a point (game units) on the runway strip or the apron of an airfield?
pub fn on_strip(af: &Airfield, gx: f64, gy: f64) -> bool {
    let (u, v) = af.local(gx, gy);
    if u.abs() <= HALF_LEN && v.abs() <= HALF_WID {
        return true;
    }
    let a = af.apron();
    (u - a[0]).abs() <= a[2] && (v - a[1]).abs() <= a[3]
}

impl<'a> Ground for WorldGround<'a> {
    fn height(&self, x: f32, z: f32) -> f32 {
        let (gx, gy) = self.game(x, z);
        let f = self.world.footing(gx, gy);
        (f.max(WATER_Y) / GU) as f32
    }
    fn surface(&self, x: f32, z: f32) -> Surface {
        let (gx, gy) = self.game(x, z);
        if self.world.footing(gx, gy) < WATER_Y {
            return Surface::Water;
        }
        if let Some(af) = self.near {
            if on_strip(&af, gx, gy) {
                return Surface::Runway;
            }
        }
        Surface::Grass
    }
}

// What a renderer needs to draw the plane this frame (see Flight::view).
pub struct PlaneView {
    pub model: Mat4, // model metres to renderer units, relative to the renderer's origin
    pub pose: Pose,
    pub rpm: f32,
    pub low: bool,  // the distant variant
    pub prop: bool, // with the propeller (not in the cockpit view)
}

// The scripted pilot: taxi to the runway, line up, take off, climb straight (and, for the circuit, fly round and land).
pub struct Auto {
    pub mode: u8,
    pub started: bool, // the first frame has gone to the airfield and boarded
    pub phase: u8,     // 0 taxi, 1 take-off and climb, 2.. circuit legs
    pub pilot: Pilot,
    pub ht: f32,    // the take-off heading, radians (0 north)
    pub cx: f64,    // the runway's centre, metres of the world (not relative to Flight::origin)
    pub cz: f64,
    pub tx: f32, // the unit vector of the take-off direction (X east, Z south)
    pub tz: f32,
    pub t: f32, // seconds in this phase
}

impl Auto {
    fn new(plane: &Plane) -> Auto {
        Auto { mode: AUTO_OFF, started: false, phase: 0, pilot: Pilot::takeoff(plane), ht: 0.0, cx: 0.0, cz: 0.0, tx: 0.0, tz: -1.0, t: 0.0 }
    }
}

pub struct Flight {
    pub an2: An2,
    pub helicopter: Option<SkinMesh>,
    pub plane: Plane,         // its positions are metres from `origin`
    pub origin: (f64, f64),   // the flight model's (x, z) = (0, 0) in metres of the world; moved by `rebase_at` only
    pub placed: bool,  // the plane exists (it has been put on the apron)
    pub settled: bool, // it stands parked and is not simulated
    pub aboard: bool,
    pub cam_kind: CameraKind,
    pub stick: VirtualStick,
    pub ctl: Controls, // what the player has set apart from the throttle lever: flaps, assist
    pub player: Player, // the keys as controls: the lever, the parking brake and the wheel brakes, the ground steering
    pub home: Option<Airfield>,
    pub frame: u32,
    pub auto: Auto,
    pub eye: Vec3, // the camera as the plane gives it (metres from `origin`), before it is kept above the ground
    pub tgt: Vec3,
    pub up: Vec3,
    pub look: Quat, // the camera's orientation in the renderer's axes (with roll)
    pub cam_pitch: f32,
    pub cam_yaw: f32,
    home_checked: bool,
    spawn: (f64, f64),
    near: Option<Airfield>,
    near_at: (f64, f64),
    near_valid: bool,
    prev_keys: u64,
    scratch: Vec<Obstacle>,
}

impl Flight {
    pub fn new() -> Flight {
        let plane = Plane::parked(0.0, 0.0, 0.0, 0.0);
        Flight {
            an2: An2::new(),
            helicopter: None,
            plane: plane,
            origin: (0.0, 0.0),
            placed: false,
            settled: true,
            aboard: false,
            cam_kind: CameraKind::Chase,
            stick: VirtualStick::new(),
            ctl: Controls::new(),
            player: Player::new(),
            home: None,
            frame: 0,
            auto: Auto::new(&plane),
            eye: Vec3::ZERO,
            tgt: Vec3::ZERO,
            up: Vec3::new(0.0, 1.0, 0.0),
            look: Quat::IDENTITY,
            cam_pitch: 0.0,
            cam_yaw: 0.0,
            home_checked: false,
            spawn: (0.0, 0.0),
            near: None,
            near_at: (0.0, 0.0),
            near_valid: false,
            prev_keys: 0,
            scratch: Vec::new(),
        }
    }

    // A new seed (or the first): the plane is gone until the airfield nearest to the spawn point is known and loaded.
    pub fn begin(&mut self, x: f64, y: f64) {
        self.spawn = (x, y);
        self.placed = false;
        self.settled = true;
        self.aboard = false;
        self.home = None;
        self.home_checked = false;
        self.near = None;
        self.near_valid = false;
        self.ctl = Controls::new();
        self.player = Player::new();
        self.stick = VirtualStick::new();
        self.auto.started = false;
        self.auto.phase = 0;
    }

    pub fn crashed(&self) -> bool {
        self.placed && self.plane.crashed()
    }

    // Moves the flight model's origin to the multiple of ORIGIN_STEP nearest the game point (gx, gy), with everything that is held in
    // metres from it (the plane, its cameras, the scripted pilot's points), and returns that point in the model's metres: whoever puts
    // a plane somewhere gives Plane the returned numbers. The shift is a whole number of metres, so it takes nothing from the positions.
    pub fn rebase_at(&mut self, gx: f64, gy: f64) -> (f32, f32) {
        let ox = (gx / GU / ORIGIN_STEP + 0.5).floor() * ORIGIN_STEP;
        let oz = (gy / GU / ORIGIN_STEP + 0.5).floor() * ORIGIN_STEP;
        let dx = (self.origin.0 - ox) as f32;
        let dz = (self.origin.1 - oz) as f32;
        self.plane.shift(dx, dz);
        self.auto.pilot.shift(dx, dz);
        self.origin = (ox, oz);
        ((gx / GU - ox) as f32, (gy / GU - oz) as f32)
    }

    // Keeps the plane near the model's origin.
    fn follow_origin(&mut self) {
        if self.plane.pos.x.abs() > ORIGIN_REACH || self.plane.pos.z.abs() > ORIGIN_REACH {
            let (px, py, _pz) = self.pos_game();
            self.rebase_at(px, py);
        }
    }

    // A point given in the flight model's metres, in game units (x, y, height).
    fn game_of(&self, p: Vec3) -> (f64, f64, f64) {
        ((self.origin.0 + p.x as f64) * GU, (self.origin.1 + p.z as f64) * GU, (p.y as f64) * GU)
    }

    // The plane's CG in game units (x, y, height).
    pub fn pos_game(&self) -> (f64, f64, f64) {
        self.game_of(self.plane.pos)
    }

    // Where the plane is drawn (Plane::drawn_pos), in game units; `pos_game` is where it is.
    fn drawn_game(&self) -> (f64, f64, f64) {
        self.game_of(self.plane.drawn_pos())
    }

    // The eye as the plane gives it (`eye`), in game units.
    pub fn eye_game(&self) -> (f64, f64, f64) {
        self.game_of(self.eye)
    }

    // A point of the plane's frame (model metres: x to starboard, z backwards) on the ground plan, as world game units, for the plane's heading.
    pub fn model_to_game(&self, mx: f32, mz: f32) -> (f64, f64) {
        let (_b, _p, hd) = self.plane.bank_pitch_heading();
        let fx = sin(hd);
        let fz = -cos(hd);
        let rx = cos(hd);
        let rz = sin(hd);
        let ox = rx * mx + fx * (-mz);
        let oz = rz * mx + fz * (-mz);
        ((self.origin.0 + (self.plane.pos.x + ox) as f64) * GU, (self.origin.1 + (self.plane.pos.z + oz) as f64) * GU)
    }

    // The airfield nearest to the spawn is the plane's home: looked up once per seed (it can place airfields: a few milliseconds each).
    fn find_home(&mut self, world: &mut World) {
        if self.home_checked {
            return;
        }
        self.home_checked = true;
        self.home = world.airfield_near(self.spawn.0, self.spawn.1);
    }

    // Puts the plane on the apron of its airfield once the chunk there is loaded (or at once if `force`: the chunks are the caller's to make).
    // True if it is placed now.
    pub fn try_place(&mut self, world: &mut World) -> bool {
        if self.placed {
            return true;
        }
        self.find_home(world);
        let af = match self.home {
            Some(a) => a,
            None => return false,
        };
        let p = af.park_pos();
        let cx = (p.0 / 1000.0).floor() as i32;
        let cy = (p.1 / 1000.0).floor() as i32;
        if !world.has(cx, cy) {
            return false;
        }
        self.park_fresh(world, &af);
        true
    }

    // A new plane on the parking spot of `af`, nose along the parking direction, settled on its wheels; the player is not aboard.
    pub fn park_fresh(&mut self, world: &World, af: &Airfield) {
        let p = af.park_pos();
        let d = af.park_dir();
        let heading = atan2(d.0 as f32, -(d.1 as f32));
        let ground = (world.footing(p.0, p.1) / GU) as f32;
        let (px, pz) = self.rebase_at(p.0, p.1);
        self.plane = if self.helicopter.is_some() {
            Plane::helicopter(px, pz, heading, ground)
        } else {
            let mut plane = Plane::parked(px, pz, heading, ground);
            // settle it on its springs on level ground at that height, so that the rest pose does not depend on when the chunk came
            let flat = FlatGround::new(ground, Surface::Runway);
            let mut c = Controls::new();
            c.brakes = 1.0;
            for _i in 0..240 {
                plane.step(1.0 / 60.0, &c, &flat);
            }
            plane.vel = Vec3::ZERO;
            plane.omega = Vec3::ZERO;
            plane.snap_cameras();
            plane
        };
        self.placed = true;
        self.settled = true;
        self.aboard = false;
        self.ctl = Controls::new();
        self.player = Player::new();
        self.stick = VirtualStick::new();
        self.near_valid = false;
        self.home = Some(*af);
    }

    // Where the figure arrives (G) beside a plane parked at the spot of `af`, and the yaw it faces (towards the plane's nose).
    pub fn arrival_at(af: &Airfield) -> (f64, f64, f32) {
        let p = af.park_pos();
        let d = af.park_dir();
        // forward (fx, fy), left (fy, -fx), in game axes
        let fx = d.0;
        let fy = d.1;
        let ax = p.0 + (fx * (-(ARRIVE_Z as f64)) + fy * (-(ARRIVE_X as f64))) * GU;
        let ay = p.1 + (fy * (-(ARRIVE_Z as f64)) + (-fx) * (-(ARRIVE_X as f64))) * GU;
        let tx = p.0 + fx * 2.0 * GU;
        let ty = p.1 + fy * 2.0 * GU;
        let yaw = atan2(-((tx - ax) as f32), -((ty - ay) as f32));
        (ax, ay, yaw)
    }

    // Is a point (game units) within reach of the plane's door, so that F boards? The plane has to be there and stand still.
    pub fn in_reach(&self, x: f64, y: f64) -> bool {
        self.axis_distance(x, y) <= BOARD_REACH * GU
    }

    // The distance of a point from the fuselage's axis (game units); 1e12 when there is no plane to board.
    pub fn axis_distance(&self, x: f64, y: f64) -> f64 {
        if !self.placed || self.aboard || self.plane.crashed() {
            return 1.0e12;
        }
        // distance to the fuselage's axis from the nose to the tail, on the ground plan
        let (nose, tail) = if self.helicopter.is_some() { (-2.4, 1.7) } else { (-5.0, 5.5) };
        let (nx, ny) = self.model_to_game(0.0, nose);
        let (tx, ty) = self.model_to_game(0.0, tail);
        let vx = tx - nx;
        let vy = ty - ny;
        let l2 = vx * vx + vy * vy;
        let mut t = 0.0;
        if l2 > 0.0 {
            t = (((x - nx) * vx + (y - ny) * vy) / l2).min(1.0).max(0.0);
        }
        let ex = x - (nx + vx * t);
        let ey = y - (ny + vy * t);
        (ex * ex + ey * ey).sqrt()
    }

    // The player boards: the engine runs, the parking brake is on, the assist is on, the camera is the chase.
    pub fn board(&mut self) {
        self.aboard = true;
        self.settled = false;
        self.ctl = Controls::new();
        self.ctl.assist = self.helicopter.is_none();
        self.ctl.flaps = self.plane.flaps;
        self.player = Player::new();
        self.player.board(&self.plane);
        if self.helicopter.is_some() {
            self.player.parking = false;
        }
        self.plane.snap_cameras();
        self.stick = VirtualStick::new();
    }

    // Can the player step out now (on the ground, stopped)?
    pub fn can_leave(&self) -> bool {
        let rd = self.plane.readouts();
        self.aboard && !self.plane.crashed() && rd.on_ground && rd.ground_speed_kmh < LEAVE_KMH
    }

    // The player leaves: the plane stands where it is, parked. Returns where the figure stands (beside the door) and its yaw.
    pub fn leave(&mut self) -> (f64, f64, f32) {
        self.aboard = false;
        self.settled = true;
        self.plane.vel = Vec3::ZERO;
        self.plane.omega = Vec3::ZERO;
        if self.helicopter.is_some() {
            self.plane.rpm = 0.0;
            self.plane.power = 0.0;
            self.plane.throttle = 0.0;
            self.plane.heli = Some(HeliState::new());
        }
        let (x, y) = self.model_to_game(DOOR_X, DOOR_Z);
        let (px, py, _pz) = self.pos_game();
        let yaw = atan2(-((px - x) as f32), -((py - y) as f32));
        (x, y, yaw)
    }

    // Walkers are kept out of the fuselage: three circles. True if the point moved.
    pub fn push_walker(&self, x: &mut f64, y: &mut f64, r: f64) -> bool {
        if !self.placed || self.aboard {
            return false;
        }
        let mut moved = false;
        let circles = if self.helicopter.is_some() { CABIN_CIRCLES } else { BODY_CIRCLES };
        for _pass in 0..2 {
            for k in 0..circles.len() {
                let (cx, cy) = self.model_to_game(0.0, circles[k].0);
                let rr = (circles[k].1 as f64) * GU + r;
                let dx = *x - cx;
                let dy = *y - cy;
                let d2 = dx * dx + dy * dy;
                if d2 < rr * rr {
                    let d = d2.sqrt();
                    if d > 1.0e-6 {
                        *x = cx + dx / d * rr;
                        *y = cy + dy / d * rr;
                    } else {
                        *x = cx + rr;
                    }
                    moved = true;
                }
            }
        }
        moved
    }

    // The airfield nearest to the plane, kept for the ground's surface (looked up again after the plane has moved some way).
    fn refresh_near(&mut self, world: &mut World) {
        let (px, py, _pz) = self.pos_game();
        let dx = px - self.near_at.0;
        let dy = py - self.near_at.1;
        if !self.near_valid || dx * dx + dy * dy > NEAR_REFRESH * NEAR_REFRESH {
            self.near = world.airfield_near(px, py);
            self.near_at = (px, py);
            self.near_valid = true;
        }
    }

    // One frame with the player aboard: controls (the keys and mouse, or the scripted pilot), the flight model over the world's ground,
    // what the plane ran into, and the camera. The chunks around the plane are made at once: the ground has to exist under it.
    pub fn step_aboard(&mut self, world: &mut World, input: &Input, mouse_scale: f32) {
        let dt = input.dt;
        let rising = input.keys & !self.prev_keys;
        self.prev_keys = input.keys;
        self.frame = self.frame.wrapping_add(1);
        // before anything reads a position this frame
        self.follow_origin();
        if rising & KEY_V != 0 {
            self.cam_kind = match self.cam_kind {
                CameraKind::Chase => CameraKind::Cockpit,
                CameraKind::Cockpit => CameraKind::FlyBy,
                CameraKind::FlyBy => CameraKind::Chase,
            };
        }
        let drive = if self.helicopter.is_some() { Controls::new() } else if self.auto.mode != AUTO_OFF { self.auto_controls(dt) } else { self.keyboard_controls(input, rising, mouse_scale) };
        // the ground under and around the plane
        let (px, py, _pz) = self.pos_game();
        world.stream((px / 1000.0).floor() as i32, (py / 1000.0).floor() as i32, 1, 0);
        self.refresh_near(world);
        if self.plane.crashed() {
            let floor = self.under_wreck(&*world);
            self.plane.fall(dt, floor);
        }
        let before = self.plane;
        {
            let g = WorldGround::new(&*world, self.near, self.origin);
            if self.helicopter.is_some() {
                if rising & KEY_B != 0 {
                    self.ctl.assist = !self.ctl.assist;
                }
                self.stick.sensitivity = (1.0 / 90.0) * mouse_scale;
                self.stick.feed(input.mouse_dx(), input.mouse_dy(), dt);
                let axis = |a: bool, b: bool| -> f32 { (if a { 1.0 } else { 0.0 }) - (if b { 1.0 } else { 0.0 }) };
                let pitch = clamp(self.stick.elevator() + 0.78 * axis(input.down(), input.up()), -1.0, 1.0);
                let roll = clamp(self.stick.aileron() + 0.80 * axis(input.right(), input.left()), -1.0, 1.0);
                let yaw = axis(input.strafe_right(), input.strafe_left());
                let coll = axis(input.thrust() || input.page_up(), input.ctrl() || input.brake() || input.page_down());
                let hc = HeliControls {
                    pitch: pitch,
                    roll: roll,
                    yaw: yaw,
                    collective: coll,
                    trim_notches: input.wheel(),
                    auto_hover: self.ctl.assist,
                };
                self.plane.step_helicopter(dt, &hc, &g);
            } else {
                self.plane.step(dt, &drive, &g);
            }
        }
        self.sweep(&*world, &before);
        let (eye, tgt, up) = self.plane.camera(self.cam_kind);
        self.eye = eye;
        if self.helicopter.is_some() && self.cam_kind == CameraKind::Chase {
            let ahead = self.plane.drawn_pos() - eye;
            let h2 = ahead.x * ahead.x + ahead.z * ahead.z;
            let side = if h2 > 0.25 {
                Vec3::new(-ahead.z, 0.0, ahead.x) * (1.0 / h2.sqrt())
            } else {
                let r = self.plane.model_matrix();
                let mut s = Vec3::new(r.m[0], 0.0, r.m[2]);
                if s.length_sq() > 1.0e-4 {
                    s = s.normalized();
                } else {
                    s = Vec3::new(1.0, 0.0, 0.0);
                }
                s
            };
            self.eye = self.plane.drawn_pos().lerp(eye, 0.64) + Vec3::new(0.0, 1.25, 0.0) + side * 2.8;
        }
        self.tgt = tgt;
        self.up = up;
    }

    // The keys and the mouse as controls (as in examples/flightview): the stick and the pedal keys here, the lever, the brakes and the
    // steering on the ground in flightlib's `Player`.
    fn keyboard_controls(&mut self, input: &Input, rising: u64, mouse_scale: f32) -> Controls {
        let dt = input.dt;
        if rising & KEY_B != 0 {
            self.ctl.assist = !self.ctl.assist;
        }
        if rising & KEY_R != 0 {
            self.ctl.flaps = if self.ctl.flaps < 0.25 {
                0.5
            } else if self.ctl.flaps < 0.75 {
                1.0
            } else {
                0.0
            };
        }
        self.stick.sensitivity = (1.0 / 90.0) * mouse_scale;
        self.stick.feed(input.mouse_dx(), input.mouse_dy(), dt);
        // down pulls, up pushes, left and right roll
        let (e, a) = key_stick(self.stick.elevator(), self.stick.aileron(), input.down(), input.up(), input.right(), input.left());
        let mut ru = 0.0;
        if input.strafe_right() {
            ru += 1.0;
        }
        if input.strafe_left() {
            ru -= 1.0;
        }
        let k = Keys {
            elevator: e,
            aileron: a,
            rudder: ru,
            // Shift, Page Up and the wheel give power; Ctrl, X and Page Down take it away
            throttle_up: input.thrust() || input.page_up(),
            throttle_down: input.ctrl() || input.brake() || input.page_down(),
            notches: input.wheel(),
            space: input.fire(),
        };
        self.player.controls(&self.plane, &self.ctl, &k, dt)
    }

    // The sweep of the plane's extremities from where they were at the start of the frame to where they are: a hit on a building, a tree,
    // a rock, the hangar or the pole is a crash (the terrain is the flight model's own business). Not while it stands still.
    fn sweep(&mut self, world: &World, before: &Plane) {
        if !world.collide || self.plane.crashed() {
            return;
        }
        if self.plane.vel.length_sq() < 0.0025 && self.plane.omega.length_sq() < 0.0001 {
            return;
        }
        let rotor = self.helicopter.is_some();
        let count = if rotor { 14 } else { SWEEP_POINTS.len() };
        for k in 0..count {
            let m = if rotor {
                match k {
                    0 => Vec3::new(0.0, 0.0, -2.6),
                    1 => Vec3::new(0.0, 0.98, 6.46),
                    2 => Vec3::new(-1.1, -1.2, 0.0),
                    3 => Vec3::new(1.1, -1.2, 0.0),
                    4 => Vec3::new(0.0, -0.5, 0.0),
                    5 => Vec3::new(0.0, 1.97, 0.0),
                    _ => {
                        let a = (k - 6) as f32 * PI / 4.0;
                        Vec3::new(5.3 * cos(a), 1.97, 5.3 * sin(a))
                    }
                }
            } else {
                CRASH_POINTS[SWEEP_POINTS[k]]
            };
            let a = before.pos + before.att.rotate(m);
            let b = self.plane.pos + self.plane.att.rotate(m);
            let (ax, ay, ah) = self.game_of(a);
            let (bx, by, bh) = self.game_of(b);
            let p0 = [ax, ay, ah];
            let p1 = [bx, by, bh];
            if let Some(h) = world.obstacle_sweep(p0, p1, SWEEP_RADIUS) {
                // the plane stops where the point touched
                let t = (h.t as f32).max(0.0).min(1.0);
                self.plane.pos = before.pos + (self.plane.pos - before.pos) * t;
                self.plane.crash_into(Crash::Obstacle);
                return;
            }
        }
    }

    // The height (metres) of what a wreck comes down on: the ground, the water, or the roof it is over. Never above the wreck.
    fn under_wreck(&mut self, world: &World) -> f32 {
        let (x, y, z) = self.pos_game();
        let bottom = z - (self.plane.wreck_height() as f64) * GU;
        let mut floor = world.footing(x, y).max(WATER_Y);
        if world.collide {
            world.obstacles_near(x, y, GU, &mut self.scratch);
            for k in 0..self.scratch.len() {
                let o = self.scratch[k];
                let mut px = x;
                let mut py = y;
                if o.is_box() && o.push_out(&mut px, &mut py, 1.0) {
                    floor = floor.max((o.top + o.rise).min(bottom));
                }
            }
        }
        (floor / GU) as f32
    }

    // The camera, kept off the ground, the water and the buildings: sets the world camera (game units) and the orientation. Call after the
    // chunks around the camera exist. `cam` is the game's (x, y, altitude).
    pub fn finish_camera(&mut self, world: &World, cam: &mut (f64, f64, f64)) {
        let (px, py, pz) = self.drawn_game();
        let (mut ex, mut ey, mut ez) = self.eye_game();
        if self.cam_kind != CameraKind::Cockpit && world.collide {
            // pull the eye in along the line from the plane where a building is in the way (not closer than 10 m)
            let steps = 12;
            let mut limit = 1.0f64;
            for i in 1..(steps + 1) {
                let f = (i as f64) / (steps as f64);
                let sx = px + (ex - px) * f;
                let sy = py + (ey - py) * f;
                let sz = pz + (ez - pz) * f;
                if world.inside_building(sx, sy, sz, &mut self.scratch) {
                    limit = ((i - 1) as f64) / (steps as f64);
                    break;
                }
            }
            if limit < 1.0 {
                let dx = ex - px;
                let dy = ey - py;
                let dz = ez - pz;
                let len = (dx * dx + dy * dy + dz * dz).sqrt().max(1.0);
                let t = limit.max(10.0 * GU / len).min(1.0);
                ex = px + dx * t;
                ey = py + dy * t;
                ez = pz + dz * t;
            }
        }
        let g = world.footing(ex, ey).max(WATER_Y);
        if ez < g + GU {
            ez = g + GU;
        }
        cam.0 = ex;
        cam.1 = ey;
        cam.2 = ez;
        // the orientation: from the eye to the target (metres, differences taken in f64)
        let (tx, ty, tz) = self.game_of(self.tgt);
        let d = Vec3::new(((tx - ex) / GU) as f32, ((tz - ez) / GU) as f32, ((ty - ey) / GU) as f32);
        self.look = units::look_quat(Vec3::ZERO, d, self.up);
        let h = (d.x * d.x + d.z * d.z).sqrt();
        self.cam_pitch = atan2(d.y, h.max(1.0e-4));
        self.cam_yaw = atan2(-d.x, -d.z);
    }

    // The plane as the renderer draws it this frame, or None when it is not in view: not placed, its chunk not loaded (while no one is
    // aboard), or farther than the fog lets it be seen. `cam` is the camera in game units, (ox, oy) the renderer's origin, `reach` the view
    // distance in renderer units.
    pub fn view(&self, world: &World, ox: f64, oy: f64, cam: (f64, f64, f64), reach: f32) -> Option<PlaneView> {
        if !self.placed {
            return None;
        }
        let (px, py, pz) = self.drawn_game();
        if !self.aboard && !world.has((px / 1000.0).floor() as i32, (py / 1000.0).floor() as i32) {
            return None;
        }
        let dx = px - cam.0;
        let dy = py - cam.1;
        let dz = pz - cam.2;
        let d2 = dx * dx + dy * dy + dz * dz;
        let lim = (reach as f64) * 100.0 + 800.0;
        if d2 > lim * lim {
            return None;
        }
        let near = 350.0 * GU;
        let mut m = units::render_matrix(&self.plane.model_matrix(), Vec3::ZERO);
        m.m[12] = ((px - ox) * 0.01) as f32;
        m.m[13] = (pz * 0.01) as f32;
        m.m[14] = ((py - oy) * 0.01) as f32;
        let rpm = if self.settled { 0.0 } else { self.plane.rpm };
        Some(PlaneView { model: m, pose: self.plane.pose(), rpm: rpm, low: d2 > near * near, prop: !(self.aboard && self.cam_kind == CameraKind::Cockpit) })
    }

    // Draws the plane with the software renderer.
    pub fn draw(&self, r: &mut Renderer, v: &PlaneView) {
        if self.helicopter.is_some() {
            for p in self.parts(v).iter() {
                r.draw_skinned(p.mesh, &p.bones, &v.model);
            }
            return;
        }
        self.an2.draw_with(r, &v.model, &v.pose, v.rpm, v.low, v.prop);
    }

    // Draws the see-through propeller disc of a plane at full power (software renderer); call it after everything opaque.
    pub fn draw_disc(&self, r: &mut Renderer, v: &PlaneView) {
        if self.helicopter.is_some() {
            return;
        }
        self.an2.draw_disc(r, &v.model, &v.pose, v.rpm, v.low, v.prop);
    }

    // How opaque the disc is drawn (0..255), for a renderer that blends it itself.
    pub fn disc_alpha(&self) -> u8 {
        DISC_ALPHA
    }

    // The disc's mesh and bone for a renderer that skins it itself, drawn blended with DISC_ALPHA after everything opaque.
    pub fn disc_part<'a>(&'a self, v: &PlaneView) -> Option<Part<'a>> {
        if self.helicopter.is_some() {
            return None;
        }
        self.an2.disc_part(&v.pose, v.rpm, v.low, v.prop)
    }

    // The meshes and bones of the plane for a renderer that skins it itself: with `v.model` as the model matrix.
    pub fn parts<'a>(&'a self, v: &PlaneView) -> Vec<Part<'a>> {
        if let Some(mesh) = &self.helicopter {
            if !v.prop {
                return Vec::new(); // unobstructed pilot view
            }
            return vec![helicopter::part(mesh, self.plane.drawn_prop_angle())];
        }
        self.an2.parts(&v.pose, v.rpm, v.low, v.prop)
    }

    // ---------------------------------------------------------------- the scripted pilot

    // Starts the scripted pilot (mode AUTO_TAKEOFF or AUTO_CIRCUIT): the game sends it to the airfield and boards on the first frame.
    pub fn set_auto(&mut self, mode: u8) {
        self.auto.mode = mode;
        self.auto.started = false;
        self.auto.phase = 0;
    }

    // Sets up the take-off line from the airfield the plane is on: the take-off direction is along the longer run (away from the end the
    // apron is at), the centre line is the runway's.
    pub fn auto_setup(&mut self, af: &Airfield) {
        let tx = -af.end * af.dx;
        let ty = -af.end * af.dy;
        self.auto.tx = tx as f32;
        self.auto.tz = ty as f32;
        self.auto.ht = atan2(self.auto.tx, -self.auto.tz);
        self.auto.cx = af.cx / GU;
        self.auto.cz = af.cy / GU;
        self.auto.phase = 0;
        self.auto.t = 0.0;
    }

    // The runway's centre in the flight model's metres.
    fn centre(&self) -> (f32, f32) {
        ((self.auto.cx - self.origin.0) as f32, (self.auto.cz - self.origin.1) as f32)
    }

    // The signed distance of a point (metres from `origin`) from the take-off line, + to the right of the take-off direction, and along it.
    fn line_pos(&self, x: f32, z: f32) -> (f32, f32) {
        let (cx, cz) = self.centre();
        let ex = x - cx;
        let ez = z - cz;
        let right = ex * (-self.auto.tz) + ez * self.auto.tx;
        let along = ex * self.auto.tx + ez * self.auto.tz;
        (right, along)
    }

    fn auto_controls(&mut self, dt: f32) -> Controls {
        let rd = self.plane.readouts();
        let (_b, _p, hd) = self.plane.bank_pitch_heading();
        let mut c = Controls::new();
        self.auto.t += dt;
        self.player.parking = false;
        self.player.braking = false;
        if self.auto.phase == 0 {
            // taxi onto the runway: follow a heading that turns from the way the plane faces to the runway's as it comes to the centre line
            let (w, _along) = self.line_pos(self.plane.pos.x, self.plane.pos.z);
            let delta = clamp(0.05 * w, -1.5708, 1.5708);
            let hcmd = self.auto.ht - delta;
            c.rudder = heading_rudder(&self.plane, hcmd);
            let gs = rd.ground_speed_kmh / 3.6;
            c.throttle = clamp(0.16 + 0.1 * (4.5 - gs), 0.0, 0.6);
            if w.abs() < 6.0 && wrap_pi(hd - self.auto.ht).abs() < 0.3 {
                c.throttle = 1.0; // nearly lined up: the power comes on while the last of the turn is made
            }
            c.flaps = 0.5;
            if w.abs() < 3.0 && wrap_pi(hd - self.auto.ht).abs() < 0.07 {
                self.auto.phase = 1;
                self.auto.t = 0.0;
                self.auto.pilot = Pilot::takeoff(&self.plane);
                self.auto.pilot.heading = self.auto.ht;
            }
            return c;
        }
        if self.auto.phase == 1 {
            // the scripted pilot rolls and lifts the plane off; once it is clear of the ground the assist climbs it straight
            // (the heading it holds leans a little towards the centre line)
            let (w, _along) = self.line_pos(self.plane.pos.x, self.plane.pos.z);
            self.auto.pilot.heading = self.auto.ht - clamp(0.03 * w, -0.1, 0.1);
            let c = self.auto.pilot.controls(&self.plane, dt);
            if rd.altitude_agl > 4.0 && !rd.on_ground {
                self.auto.phase = 2;
                self.auto.t = 0.0;
            } else {
                return c;
            }
        }
        let (w, along) = self.line_pos(self.plane.pos.x, self.plane.pos.z);
        let agl = rd.altitude_agl;
        if self.auto.phase == 2 {
            // climbs straight on the take-off heading at the assist's climb angle, full power, the flaps in at 30 m
            c.assist = true;
            c.throttle = if agl > 500.0 { 0.7 } else { 1.0 };
            c.flaps = if agl > 30.0 { 0.0 } else { 0.5 };
            c.elevator = if agl > 500.0 { 0.0 } else { 0.55 };
            c.aileron = clamp(1.5 * wrap_pi(self.auto.ht - hd), -0.35, 0.35);
            if self.auto.mode == AUTO_CIRCUIT && agl >= CIRCUIT_AGL {
                self.auto.phase = 3;
                self.auto.t = 0.0;
            }
            return c;
        }
        if self.auto.phase <= 6 {
            // the left-hand circuit at CIRCUIT_AGL: crosswind (3), downwind (4), base (5), final turn (6); it starts to come down on the base turn
            let hcmd;
            let mut gam = 0.0;
            if self.auto.phase == 3 {
                hcmd = self.auto.ht - 0.5 * PI;
                if w <= -(CIRCUIT_W - CIRCUIT_R) {
                    self.auto.phase = 4;
                }
            } else if self.auto.phase == 4 {
                hcmd = self.auto.ht - PI;
                if along <= CIRCUIT_CAP {
                    self.auto.phase = 5;
                }
            } else if self.auto.phase == 5 {
                hcmd = self.auto.ht + 0.5 * PI;
                gam = CIRCUIT_GAMMA;
                if w >= -0.9 * CIRCUIT_R {
                    self.auto.phase = 6;
                }
            } else {
                // turns towards the runway's line, harder the further it is off it
                hcmd = self.auto.ht - clamp(0.01 * w, -1.0, 1.0);
                gam = CIRCUIT_GAMMA;
                if w.abs() < 30.0 && wrap_pi(hd - self.auto.ht).abs() < 0.15 {
                    // lined up: the scripted landing takes it from here
                    self.auto.phase = 7;
                    self.auto.pilot = Pilot::landing(&self.plane);
                    self.auto.pilot.heading = self.auto.ht;
                    let (cx, cz) = self.centre();
                    self.auto.pilot.line_x = cx;
                    self.auto.pilot.line_z = cz;
                }
            }
            if self.auto.phase <= 6 {
                c.assist = true;
                c.flaps = if gam < 0.0 { 1.0 } else { 0.5 };
                if gam < 0.0 {
                    c.throttle = clamp(0.35 - 0.02 * (rd.ias_kmh - 108.0), 0.0, 0.8);
                    c.elevator = gam / 0.15;
                } else {
                    c.throttle = clamp(0.7 + 0.01 * (140.0 - rd.ias_kmh), 0.3, 1.0);
                    c.elevator = clamp((CIRCUIT_AGL - agl) * 0.0667, -0.5, 0.5);
                }
                c.aileron = clamp(1.5 * wrap_pi(hcmd - hd), -0.55, 0.55);
                return c;
            }
        }
        self.auto.pilot.controls(&self.plane, dt)
    }
}
