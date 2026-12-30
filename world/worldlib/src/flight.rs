// flight - the An-2 and the helicopter (world/flightlib) in the world: both stand on the apron of the airfield nearest the spawn. One of
// them is in use (`plane`: what is flown, or was last), the other waits (`other`), and boarding that one swaps the two. Here are the
// player boarding and leaving them, the controls, the ground the flight model flies over (the world's own footing, water and runway),
// what the plane runs into, the cameras, and a scripted pilot (FANG_AUTOPILOT) for tests and captures.
//
// One can jump out while off the ground (F held; the dive itself is skydive.rs). What was jumped out of flies on with nobody at the stick
// (`step_alone`, "adrift") until it is down, and a new one stands on the spot ten minutes after a crash.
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
use flightlib::broken;
use flightlib::an2::{An2, Part, Pose, DISC_ALPHA};
use flightlib::geom::CRASH_POINTS;
use flightlib::helicopter::{self, HeliControls};
use fang::skin::SkinMesh;
use flightlib::model::{CameraKind, Controls, Crash, FlatGround, Ground, Plane, Surface, VirtualStick};
use flightlib::pilot::{heading_rudder, wrap_pi, Pilot};
use flightlib::player::{Keys, Player, key_stick};
use flightlib::units;
use survival::plough::{GOES_UP, LEAST, STOPS};
use worldgen::airfield::{Airfield, HALF_LEN, HALF_WID};
use worldgen::island::{islet, Islet, ISLETS, ISLET_AIR};
use worldgen::terrain::Ctx;

use crate::cam::MOUSE_SENS;
use crate::character::{eased_back, wrap_angle};
use crate::fleetair::TOLD_FROM;
use crate::flightshown::Sky;
use crate::homing;
use crate::obstacle::Obstacle;
use crate::world::World;

pub const GU: f64 = 100.0 / 3.0; // game units per metre
pub const AUTO_OFF: u8 = 0;
pub const AUTO_TAKEOFF: u8 = 1;
pub const AUTO_CIRCUIT: u8 = 2;

const SINKS: f64 = 0.12; // metres it comes down in one, sent by the console
const ORIGIN_STEP: f64 = 256.0; // metres: the model's origin is a whole multiple of this in X and in Z
pub(crate) const ORIGIN_REACH: f32 = 256.0; // the origin moves to the plane once the plane is farther than this from it, in X or in Z (at 2 km the cockpit view still moved by 0.2 px)
const CIRCUIT_AGL: f32 = 80.0; // the circuit's height above the ground, metres
const CIRCUIT_W: f32 = 800.0; // how far left of the runway the downwind leg is
const CIRCUIT_R: f32 = 350.0; // the turns' radius the legs are planned with
const CIRCUIT_GAMMA: f32 = -0.04; // the descent on the base leg and the turn onto final (the scripted landing's own is -0.075)
const CIRCUIT_CAP: f32 = -120.0; // where along the runway (from its centre, in the take-off direction) the base turn starts: the final approach starts here
pub(crate) const BOARD_REACH: f64 = 6.0; // metres from the fuselage's axis within which F boards
const ARRIVE_X: f32 = -3.2; // where the figure stands when it arrives (G): model metres, left of the nose and clear of the propeller
const ARRIVE_Z: f32 = -4.2;
pub(crate) const DOOR_X: f32 = -2.7; // where it steps out (F): beside the door, behind the wing
pub(crate) const DOOR_Z: f32 = 2.0;
pub(crate) const LEAVE_KMH: f32 = 5.0; // F leaves the plane on the ground below this speed
pub const JUMP_HOLD: f32 = 0.5; // seconds F is held to jump out in the air
pub(crate) const JUMP_AGL: f32 = 3.0; // metres: lower than this nobody jumps (a bounce on the runway is no flight)
pub(crate) const IDLES_AFTER: f32 = 10.0; // seconds after the jump the An-2's lever begins to creep back,
pub(crate) const IDLES_OVER: f32 = 30.0; // over this long, so that it comes down in the end
// what a helicopter does that nobody holds: the cyclic lies over, the collective sinks
pub(crate) const LET_GO: HeliControls = HeliControls { pitch: 0.1, roll: 0.3, yaw: 0.0, collective: -0.5, trim_notches: 0, auto_hover: false };
const COMES_NEAR: f64 = 25000.0; // game units off the islet's shore: the aircraft are there before its airfield can be seen
pub const NEW_AFTER: f32 = 600.0; // seconds after a crash a new one stands on the spot,
pub const NEW_CLEAR: f64 = 150.0; // if the player is farther from it than this, metres
// What of the mouse moves the stick: none of it while freelook is held.
fn stick_motion(input: &Input) -> (i32, i32) {
    if input.alt() { (0, 0) } else { (input.mouse_dx(), input.mouse_dy()) }
}

const SWEEP_POINTS: [usize; 9] = [0, 1, 2, 3, 4, 5, 6, 8, 9]; // crash points swept against the obstacles (geom::CRASH_POINTS indices)
const SWEEP_RADIUS: f64 = 10.0; // game units (30 cm)
pub(crate) const NEAR_REFRESH: f64 = 3000.0; // the airfield under the plane is looked up again after this many game units
// the fuselage as three walking obstacles: (model z, radius in metres)
pub(crate) const CABIN_CIRCLES: [(f32, f32); 3] = [(-1.55, 1.12), (0.2, 1.27), (1.55, 0.83)];
const HELI_X: f64 = 24.0; // the helicopter's spot from the An-2's: metres to its right, and ahead of it
const HELI_Z: f64 = 8.0;
const CROWDED: f64 = 18.0; // metres: a fresh aircraft is not put this near the other one
const AT_SPOT: f64 = 6.0; // metres from its spot within which an aircraft counts as parked there
const BODY_TOP: f64 = 2.0; // metres above its CG up to which the other aircraft's fuselage is run into
pub(crate) const BODY_CIRCLES: [(f32, f32); 3] = [(-4.0, 1.6), (-0.5, 1.9), (3.0, 1.6)];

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
        (f.max(self.world.water(gx, gy)) / GU) as f32
    }
    fn surface(&self, x: f32, z: f32) -> Surface {
        let (gx, gy) = self.game(x, z);
        if self.world.footing(gx, gy) < self.world.water(gx, gy) {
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
    pub burnt: bool, // a black wreck
    pub model: Mat4, // model metres to renderer units, relative to the renderer's origin
    pub pose: Pose,
    pub rpm: f32,
    pub low: bool,  // the distant variant
    pub prop: bool, // with the propeller (not in the cockpit view)
    pub rotor: Option<f32>, // the helicopter, with its main rotor turned so far (None: an An-2)
}

// A plane that is drawn at `at` (game units), relative to the renderer's origin (ox, oy), the square of its distance from the eye `d2`.
pub(crate) fn picture_of(plane: &Plane, at: (f64, f64, f64), (ox, oy): (f64, f64), d2: f64, rpm: f32, prop: bool, rotor: bool) -> PlaneView {
    let near = 350.0 * GU;
    let mut m = units::render_matrix(&plane.model_matrix(), Vec3::ZERO);
    m.m[12] = ((at.0 - ox) * 0.01) as f32;
    m.m[13] = (at.2 * 0.01) as f32;
    m.m[14] = ((at.1 - oy) * 0.01) as f32;
    let turned = if rotor { Some(plane.drawn_prop_angle()) } else { None };
    PlaneView { burnt: false, model: m, pose: plane.pose(), rpm: rpm, low: d2 > near * near, prop: prop, rotor: turned }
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

// The aircraft that is not in use: it stands still, wherever it was left.
#[derive(Clone, Copy)]
pub struct Waiting {
    pub rotor: bool,
    pub plane: Plane,
    pub origin: (f64, f64), // as Flight::origin, its own
}

// The model's origin for a game point, and the point in metres from it.
pub(crate) fn origin_at(gx: f64, gy: f64) -> ((f64, f64), (f32, f32)) {
    let ox = (gx / GU / ORIGIN_STEP + 0.5).floor() * ORIGIN_STEP;
    let oz = (gy / GU / ORIGIN_STEP + 0.5).floor() * ORIGIN_STEP;
    ((ox, oz), ((gx / GU - ox) as f32, (gy / GU - oz) as f32))
}

// Where an aircraft of a kind is parked on an airfield (game units). The helicopter: HELI_X metres to the right of the An-2 and HELI_Z
// ahead of it, facing the same way: clear of its wings and its way to the runway, the hangar, and where the traffic parks (traffic.rs).
pub fn spot(af: &Airfield, rotor: bool) -> (f64, f64) {
    let p = af.park_pos();
    if !rotor {
        return p;
    }
    let d = af.park_dir();
    (p.0 + (d.0 * HELI_Z - d.1 * HELI_X) * GU, p.1 + (d.1 * HELI_Z + d.0 * HELI_X) * GU)
}

// An aircraft on its spot, at rest, and its origin. The An-2 is settled on its springs on level ground at that height, so that the rest
// pose does not depend on when the chunk came.
pub(crate) fn parked(world: &World, af: &Airfield, rotor: bool) -> (Plane, (f64, f64)) {
    let p = spot(af, rotor);
    parked_on(af, rotor, (world.footing(p.0, p.1) / GU) as f32)
}

// The same on ground of a given height (metres): for a spot whose chunk is not there.
fn parked_on(af: &Airfield, rotor: bool, ground: f32) -> (Plane, (f64, f64)) {
    let p = spot(af, rotor);
    let d = af.park_dir();
    stood_on(p, atan2(d.0 as f32, -(d.1 as f32)), rotor, ground)
}

// One at rest at a place (game units) with this heading, on level ground of that height (metres).
pub(crate) fn stood_on(p: (f64, f64), heading: f32, rotor: bool, ground: f32) -> (Plane, (f64, f64)) {
    let (origin, (px, pz)) = origin_at(p.0, p.1);
    if rotor {
        return (Plane::helicopter(px, pz, heading, ground), origin);
    }
    let mut plane = Plane::parked(px, pz, heading, ground);
    let flat = FlatGround::new(ground, Surface::Runway);
    let mut c = Controls::new();
    c.brakes = 1.0;
    for _i in 0..240 {
        plane.step(1.0 / 60.0, &c, &flat);
    }
    plane.vel = Vec3::ZERO;
    plane.omega = Vec3::ZERO;
    plane.cold();
    plane.snap_cameras();
    (plane, origin)
}

// A point of an aircraft's frame (model metres: x to starboard, z backwards) on the ground plan, as world game units, for its heading.
pub(crate) fn on_ground_plan(plane: &Plane, origin: (f64, f64), mx: f32, mz: f32) -> (f64, f64) {
    let (_b, _p, hd) = plane.bank_pitch_heading();
    let fx = sin(hd);
    let fz = -cos(hd);
    let rx = cos(hd);
    let rz = sin(hd);
    let ox = rx * mx + fx * (-mz);
    let oz = rz * mx + fz * (-mz);
    ((origin.0 + (plane.pos.x + ox) as f64) * GU, (origin.1 + (plane.pos.z + oz) as f64) * GU)
}

// The distance of a point from an aircraft's axis from the nose to the tail, on the ground plan (game units).
fn from_axis(rotor: bool, plane: &Plane, origin: (f64, f64), x: f64, y: f64) -> f64 {
    let (nose, tail) = if rotor { (-2.4, 1.7) } else { (-5.0, 5.5) };
    let (nx, ny) = on_ground_plan(plane, origin, 0.0, nose);
    let (tx, ty) = on_ground_plan(plane, origin, 0.0, tail);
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

// Moves a point (with a radius) out of an aircraft's fuselage: three circles. True if it moved.
pub fn push_out(rotor: bool, plane: &Plane, origin: (f64, f64), x: &mut f64, y: &mut f64, r: f64) -> bool {
    let mut moved = false;
    let circles = if rotor { CABIN_CIRCLES } else { BODY_CIRCLES };
    for _pass in 0..2 {
        for k in 0..circles.len() {
            let (cx, cy) = on_ground_plan(plane, origin, 0.0, circles[k].0);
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

// The points of an aircraft that crash it when they touch something (Flight::sweep), in its own metres.
fn extremities(rotor: bool) -> usize {
    if rotor { 14 } else { SWEEP_POINTS.len() }
}

fn extremity(rotor: bool, k: usize) -> Vec3 {
    if !rotor {
        return CRASH_POINTS[SWEEP_POINTS[k]];
    }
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
}

// The sweep of an aircraft's extremities from where they were at the start of the frame to where they are: a hit on a building, a tree,
// a rock, the hangar or the pole is a crash (the terrain is the flight model's own business), and so is one on the `other` aircraft where
// it stands. Not while it stands still.
pub(crate) fn sweep(world: &World, rotor: bool, plane: &mut Plane, origin: (f64, f64), before: &Plane, other: Option<&Waiting>) {
    if !world.collide || plane.crashed() {
        return;
    }
    if plane.vel.length_sq() < 0.0025 && plane.omega.length_sq() < 0.0001 {
        return;
    }
    let game_of = |p: Vec3| ((origin.0 + p.x as f64) * GU, (origin.1 + p.z as f64) * GU, (p.y as f64) * GU);
    for k in 0..extremities(rotor) {
        let m = extremity(rotor, k);
        let a = before.pos + before.att.rotate(m);
        let b = plane.pos + plane.att.rotate(m);
        let (ax, ay, ah) = game_of(a);
        let (bx, by, bh) = game_of(b);
        let p0 = [ax, ay, ah];
        let p1 = [bx, by, bh];
        if let Some(h) = world.obstacle_sweep(p0, p1, SWEEP_RADIUS) {
            // the plane stops where the point touched
            let t = (h.t as f32).max(0.0).min(1.0);
            plane.pos = before.pos + (plane.pos - before.pos) * t;
            plane.crash_into(Crash::Obstacle);
            return;
        }
        // the other aircraft, standing there
        if let Some(o) = other {
            let (mut x, mut y) = (bx, by);
            let top = ((o.plane.pos.y as f64) + BODY_TOP) * GU;
            if bh < top && push_out(o.rotor, &o.plane, o.origin, &mut x, &mut y, SWEEP_RADIUS) {
                plane.pos = before.pos;
                plane.crash_into(Crash::Obstacle);
                return;
            }
        }
    }
}

// The height (metres) of what a wreck comes down on: the ground, the water, or the roof it is over. Never above the wreck.
pub(crate) fn under_wreck(world: &World, plane: &Plane, origin: (f64, f64), scratch: &mut Vec<Obstacle>) -> f32 {
    let (x, y, z) = ((origin.0 + plane.pos.x as f64) * GU, (origin.1 + plane.pos.z as f64) * GU, (plane.pos.y as f64) * GU);
    let bottom = z - (plane.wreck_height() as f64) * GU;
    let mut floor = world.footing(x, y).max(world.water(x, y));
    if world.collide {
        world.obstacles_near(x, y, GU, scratch);
        for k in 0..scratch.len() {
            let o = scratch[k];
            let mut px = x;
            let mut py = y;
            if o.is_box() && o.push_out(&mut px, &mut py, 1.0) {
                floor = floor.max((o.top + o.rise).min(bottom));
            }
        }
    }
    (floor / GU) as f32
}

// Does something that stands there overlap an aircraft: its fuselage, or a point that would crash it as soon as it moves? `gap`: how far a
// point (x, y) on the ground plan is from the thing, which stands from height z0 to z1.
fn overlaps(rotor: bool, plane: &Plane, origin: (f64, f64), z0: f64, z1: f64, gap: &dyn Fn(f64, f64) -> f64) -> bool {
    let circles = if rotor { CABIN_CIRCLES } else { BODY_CIRCLES };
    if z0 < ((plane.pos.y as f64) + BODY_TOP) * GU {
        for k in 0..circles.len() {
            let (x, y) = on_ground_plan(plane, origin, 0.0, circles[k].0);
            if gap(x, y) < (circles[k].1 as f64) * GU {
                return true;
            }
        }
    }
    for k in 0..extremities(rotor) {
        let p = plane.pos + plane.att.rotate(extremity(rotor, k));
        let (x, y, h) = ((origin.0 + p.x as f64) * GU, (origin.1 + p.z as f64) * GU, (p.y as f64) * GU);
        // (as far as the sweep feels, and a little more: a parked one settles on its wheels)
        if h > z0 - SWEEP_RADIUS - 2.0 && h < z1 + SWEEP_RADIUS + 2.0 && gap(x, y) < SWEEP_RADIUS + 2.0 {
            return true;
        }
    }
    false
}

// Where a jumper leaves an aircraft, and how fast: the place in game units (the feet), the speed in m/s east, south and up, and the yaw.
#[derive(Clone, Copy)]
pub struct Leaves {
    pub at: [f64; 3],
    pub vel: [f64; 3],
    pub yaw: f32,
}

// Out of the door, on the left behind the wing, a little below.
pub(crate) fn leaves(plane: &Plane, origin: (f64, f64)) -> Leaves {
    let p = plane.pos + plane.att.rotate(Vec3::new(DOOR_X, -1.0, DOOR_Z));
    let (_b, _p, hd) = plane.bank_pitch_heading();
    let v = plane.vel;
    Leaves { at: [(origin.0 + p.x as f64) * GU, (origin.1 + p.z as f64) * GU, (p.y as f64) * GU], vel: [v.x as f64, v.z as f64, v.y as f64], yaw: wrap_angle(-hd) }
}

// The world as the ground of an aircraft that nobody is in and that may be far from the player: where the chunk is loaded it is
// WorldGround's, elsewhere the generator's own height (`far`, of the chunk the aircraft is over), and nothing is built or streamed for it.
struct AloneGround<'a> {
    loaded: WorldGround<'a>,
    far: &'a Ctx,
}

impl<'a> AloneGround<'a> {
    // Is the chunk at a point of the model's ground plan loaded? Its point in game units, too.
    fn at(&self, x: f32, z: f32) -> (bool, f64, f64) {
        let (gx, gy) = self.loaded.game(x, z);
        (self.loaded.world.has((gx / 1000.0).floor() as i32, (gy / 1000.0).floor() as i32), gx, gy)
    }
}

impl<'a> Ground for AloneGround<'a> {
    fn height(&self, x: f32, z: f32) -> f32 {
        let (has, gx, gy) = self.at(x, z);
        if has {
            return self.loaded.height(x, z);
        }
        (self.far.ground(gx, gy).max(self.loaded.world.water(gx, gy)) / GU) as f32
    }
    fn surface(&self, x: f32, z: f32) -> Surface {
        let (has, gx, gy) = self.at(x, z);
        if has {
            return self.loaded.surface(x, z);
        }
        if self.far.ground(gx, gy) < self.loaded.world.water(gx, gy) { Surface::Water } else { Surface::Grass }
    }
}

// The large islet that (x, y) is on or comes to, and its airfield, if it has one.
fn islet_at(world: &mut World, x: f64, y: f64) -> Option<(Islet, Airfield)> {
    let seed = world.seed;
    for i in 0..ISLETS {
        let e = islet(seed.sh, seed.island, i);
        if e.kind != ISLET_AIR || homing::apart((x, y), (e.x, e.y), e.r + COMES_NEAR) {
            continue;
        }
        if let Some(af) = world.airfield_near(e.x, e.y) {
            let p = spot(&af, false);
            if !homing::apart(p, (e.x, e.y), e.r) {
                return Some((e, af));
            }
        }
    }
    None
}

pub struct Flight {
    pub an2: An2,
    pub heli_mesh: SkinMesh,
    scheme: usize,
    pub rotor: bool,          // `plane` is the helicopter
    pub plane: Plane,         // its positions are metres from `origin`
    pub origin: (f64, f64),   // the flight model's (x, z) = (0, 0) in metres of the world; moved by `rebase_at` only
    pub other: Waiting,
    pub placed: bool,  // the plane exists (it has been put on the apron), and so does the other one
    pub settled: bool, // it stands parked and is not simulated
    pub aboard: bool,
    pub shared: bool,   // in a shared world: nothing here moves an aircraft, and `show` (flightshown.rs) says what one is in,
    pub at_stick: bool, // and whether one flies it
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
    // freelook: the camera's turn (left +) and pitch (up +) off where it would look
    free_yaw: f32,
    free_pitch: f32,
    pub(crate) shown_keys: u64, // a shared world's (flightshown.rs): the keys of the frame before,
    pub(crate) sky: Sky,       // and the aircraft that are not one's own
    home_checked: bool,
    spawn: (f64, f64),
    near: Option<Airfield>,
    near_at: (f64, f64),
    near_valid: bool,
    prev_keys: u64,
    scratch: Vec<Obstacle>,
    // By kind of aircraft ([An-2, helicopter]), so that they stay with it through `swap`:
    adrift: [bool; 2],  // jumped out of and not yet down
    alone_for: [f32; 2], // seconds since the jump,
    lever: [f32; 2],    // the power lever as it was left,
    wrecked: [f32; 2],  // seconds it has been a wreck that nobody sits in,
    left_for: [f32; 2], // seconds it has stood where somebody left it,
    fresh: [bool; 2],   // and whether nobody has been in it since it was put on a spot
    blown: [bool; 2],   // a wreck that has gone up (survival's blast)
    wrecks: [SkinMesh; 2],             // how they look then
    pub ploughs: [Option<Ploughs>; 2], // what has struck something, until there is a new one
    pub dry: bool,      // the tank is empty (airlift.rs): the helicopter comes down, and does not rise again,
    pub hangs: bool,    // and something hangs under it: the chase camera looks down on that
    over: f32,          // how far it does so by now, 0 to 1
    pub goes_on: bool,  // in survival what strikes something goes on through it
    looks_in: f32,      // seconds until it is seen again to where the two belong
    pub(crate) jump: f32, // seconds F has been held in the air; negative: not held since it was pressed there
    far: [Option<(i32, i32, Ctx)>; 2], // the generator's ground under an aircraft adrift far away, one for each kind
}

// One that has flown into something and goes on through it (survive_plough.rs).
#[derive(Clone, Copy)]
pub struct Ploughs {
    pub vel: [f64; 3], // metres a second: east, south, up
    pub went: f64,     // metres since it struck,
    pub age: f64,      // and seconds
    pub turns: f64,    // radians a second, seen from above
    pub wings: [f64; 2], // what the left and the right one have broken, in rounds
    pub hard: Option<f64>, // `went` where its body first met a wall or what holds it: a sign or a tree on the way does not blow it up
    pub holed: f64,    // `went` where it last opened a roof
    pub lies: bool,
}

impl Flight {
    pub fn new() -> Flight {
        let plane = Plane::parked(0.0, 0.0, 0.0, 0.0);
        let (an2, heli_mesh) = (An2::new(), helicopter::mesh());
        Flight {
            wrecks: [broken::plane(&an2.body), broken::helicopter(&heli_mesh)],
            ploughs: [None; 2],
            dry: false,
            hangs: false,
            over: 0.0,
            goes_on: false,
            an2: an2,
            heli_mesh: heli_mesh,
            scheme: 0,
            rotor: false,
            plane: plane,
            origin: (0.0, 0.0),
            other: Waiting { rotor: true, plane: Plane::helicopter(0.0, 0.0, 0.0, 0.0), origin: (0.0, 0.0) },
            placed: false,
            settled: true,
            aboard: false,
            shared: false,
            at_stick: false,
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
            free_yaw: 0.0,
            free_pitch: 0.0,
            home_checked: false,
            spawn: (0.0, 0.0),
            near: None,
            near_at: (0.0, 0.0),
            near_valid: false,
            prev_keys: 0,
            shown_keys: 0,
            sky: Sky::new(),
            scratch: Vec::new(),
            adrift: [false; 2],
            alone_for: [0.0; 2],
            lever: [0.0; 2],
            wrecked: [0.0; 2],
            left_for: [0.0; 2],
            fresh: [true; 2],
            blown: [false; 2],
            looks_in: 0.0,
            jump: -1.0,
            far: [None, None],
        }
    }

    // A new seed (or the first): the plane is gone until the airfield nearest to the spawn point is known and loaded.
    pub fn begin(&mut self, x: f64, y: f64) {
        self.aboard = false;
        self.adrift = [false; 2];
        self.wrecked = [0.0; 2];
        self.left_for = [0.0; 2];
        self.fresh = [true; 2];
        self.jump = -1.0;
        self.far = [None, None];
        if self.rotor {
            self.swap(); // it starts with the An-2
        }
        self.spawn = (x, y);
        self.placed = false;
        self.settled = true;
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

    // An aircraft that has crashed goes up, once: with somebody in it where it hits, else when it is down. That place (game units), and
    // whether somebody sat in it.
    pub(crate) fn wreck_to_blow(&mut self) -> Option<([f64; 3], bool)> {
        for rotor in [false, true] {
            let k = rotor as usize;
            let in_use = rotor == self.rotor;
            let (plane, origin) = if in_use { (&self.plane, self.origin) } else { (&self.other.plane, self.other.origin) };
            if !self.placed || !plane.crashed() {
                self.blown[k] = false;
                self.ploughs[k] = None;
            } else if !self.blown[k] && !self.adrift[k] && self.ploughs[k].map_or(true, |p| p.lies || p.hard.map_or(false, |h| p.went - h > GOES_UP[0] || p.vel[0].hypot(p.vel[1]) < STOPS) || p.age > GOES_UP[1]) {
                self.blown[k] = true;
                let at = [(origin.0 + plane.pos.x as f64) * GU, (origin.1 + plane.pos.z as f64) * GU, plane.pos.y as f64 * GU];
                return Some((at, in_use && self.aboard));
            }
        }
        None
    }

    // It has struck something at this speed (metres a second).
    fn struck(&mut self, rotor: bool, vel: Vec3) {
        if self.goes_on && !self.shared && vel.length() as f64 >= LEAST {
            self.ploughs[rotor as usize] = Some(Ploughs { vel: [vel.x as f64, vel.z as f64, vel.y as f64], went: 0.0, age: 0.0, turns: 0.0, wings: [0.0; 2], hard: None, holed: -100.0, lies: false });
        }
    }

    // One of the two, and its origin.
    pub(crate) fn craft(&mut self, rotor: bool) -> (&mut Plane, (f64, f64)) {
        if rotor == self.rotor { (&mut self.plane, self.origin) } else { (&mut self.other.plane, self.other.origin) }
    }

    // Where that one is, game units.
    pub fn craft_at(&self, rotor: bool) -> (f64, f64, f64) {
        let (p, o) = if rotor == self.rotor { (self.plane.pos, self.origin) } else { (self.other.plane.pos, self.other.origin) };
        ((o.0 + p.x as f64) * GU, (o.1 + p.z as f64) * GU, p.y as f64 * GU)
    }

    // An aircraft comes from `far` metres off at (x, y), going the way `heading`, `up` metres over the ground there (the console's word): with nobody in it, or
    // the one the player is in.
    pub fn sent(&mut self, rotor: bool, x: f64, y: f64, ground: f64, heading: f32, up: f64, far: f64, speed: f32) {
        let (px, py) = (x - sin(heading) as f64 * far * GU, y + cos(heading) as f64 * far * GU);
        let (origin, at) = origin_at(px, py);
        if self.shared {
            return;
        }
        if self.rotor != rotor {
            self.swap();
        }
        let k = self.rotor as usize;
        self.placed = true;
        self.settled = false;
        self.origin = origin;
        // (it comes down on it, not along the ground)
        let mut p = Plane::airborne(Vec3::new(at.0, (ground / GU + up + far * SINKS) as f32, at.1), heading, speed);
        p.vel.y = -speed * SINKS as f32;
        if rotor {
            p.heli = Some(helicopter::HeliState::new());
            p.running = true;
        }
        p.att = p.att.mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), -SINKS as f32)).normalized();
        self.plane = p;
        self.adrift[k] = !self.aboard;
        self.alone_for[k] = 0.0;
        self.lever[k] = 0.75;
        self.blown[k] = false;
        self.ploughs[k] = None;
        self.wrecked[k] = 0.0;
    }

    // Moves the flight model's origin to the multiple of ORIGIN_STEP nearest the game point (gx, gy), with everything that is held in
    // metres from it (the plane, its cameras, the scripted pilot's points), and returns that point in the model's metres: whoever puts
    // a plane somewhere gives Plane the returned numbers. The shift is a whole number of metres, so it takes nothing from the positions.
    pub fn rebase_at(&mut self, gx: f64, gy: f64) -> (f32, f32) {
        let (origin, at) = origin_at(gx, gy);
        let dx = (self.origin.0 - origin.0) as f32;
        let dz = (self.origin.1 - origin.1) as f32;
        self.plane.shift(dx, dz);
        self.auto.pilot.shift(dx, dz);
        self.origin = origin;
        at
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
        on_ground_plan(&self.plane, self.origin, mx, mz)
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
        if self.shared {
            return false;
        }
        if self.placed {
            return true;
        }
        self.find_home(world);
        let af = match self.home {
            Some(a) => a,
            None => return false,
        };
        for k in 0..2 {
            let p = spot(&af, k == 1);
            if !world.has((p.0 / 1000.0).floor() as i32, (p.1 / 1000.0).floor() as i32) {
                return false;
            }
        }
        self.park_fresh(world, &af);
        true
    }

    // The aircraft in use new on its spot of `af`, nose along the parking direction, settled; the player is not aboard. The other one stays
    // where it was left, but comes along to another airfield, and goes to its own spot when it stands in the way.
    pub fn park_fresh(&mut self, world: &World, af: &Airfield) {
        // Keep the same fleet colours through a flight, a respawn and a change of airfield.
        let scheme = world.seed_idx % 6;
        if self.scheme != scheme {
            self.scheme = scheme;
            self.heli_mesh = helicopter::painted(scheme % 3);
            self.an2 = An2::new();
            if scheme >= 3 {
                self.an2.trim(fang::color::Color::rgb(191, 125, 43));
            }
        }
        let p = spot(af, self.rotor);
        let other = self.other.rotor as usize;
        let mut along = !self.placed || (!self.adrift[other] && from_axis(self.other.rotor, &self.other.plane, self.other.origin, p.0, p.1) < CROWDED * GU);
        self.adrift[self.rotor as usize] = false;
        self.wrecked[self.rotor as usize] = 0.0;
        self.fresh[self.rotor as usize] = true;
        self.jump = -1.0;
        if let Some(h) = self.home {
            along = along || h.cx != af.cx || h.cy != af.cy;
        }
        if along {
            let (plane, origin) = parked(world, af, self.other.rotor);
            self.other.plane = plane;
            self.other.origin = origin;
            self.adrift[other] = false;
            self.wrecked[other] = 0.0;
            self.fresh[other] = true;
        }
        self.rebase_at(p.0, p.1);
        self.plane = parked(world, af, self.rotor).0;
        self.placed = true;
        self.settled = true;
        self.aboard = false;
        self.ctl = Controls::new();
        self.player = Player::new();
        self.stick = VirtualStick::new();
        self.near_valid = false;
        self.home = Some(*af);
    }

    // The other aircraft is the one in use from now on. Not while someone is aboard.
    pub fn swap(&mut self) {
        if self.aboard {
            return;
        }
        let was = Waiting { rotor: self.rotor, plane: self.plane, origin: self.origin };
        self.rotor = self.other.rotor;
        self.plane = self.other.plane;
        self.origin = self.other.origin;
        self.other = was;
        self.auto.pilot = Pilot::takeoff(&self.plane);
        self.near_valid = false;
    }

    // For someone who comes to `af`: if the aircraft in use is not on its spot there and the other one is, that one is taken.
    pub fn choose_parked(&mut self, af: &Airfield) {
        let adrift = self.adrift;
        let here = |rotor: bool, plane: &Plane, origin: (f64, f64)| -> bool {
            let p = spot(af, rotor);
            !adrift[rotor as usize] && from_axis(rotor, plane, origin, p.0, p.1) < AT_SPOT * GU
        };
        if self.placed && !here(self.rotor, &self.plane, self.origin) && here(self.other.rotor, &self.other.plane, self.other.origin) {
            self.swap();
        }
    }

    // Is the other aircraft the one that F at a point means?
    pub fn other_nearer(&self, x: f64, y: f64) -> bool {
        self.placed && !self.aboard && self.boardable(self.other.rotor, &self.other.plane, self.other.origin, x, y) < self.boardable(self.rotor, &self.plane, self.origin, x, y)
    }

    // The distance to one of the two as something to board: none for a wreck or for one that is up in the air.
    fn boardable(&self, rotor: bool, plane: &Plane, origin: (f64, f64), x: f64, y: f64) -> f64 {
        if plane.crashed() || self.adrift[rotor as usize] {
            return 1.0e12;
        }
        from_axis(rotor, plane, origin, x, y)
    }

    // Where the figure arrives (G) beside a plane parked at the spot of `af`, and the yaw it faces (towards the plane's nose).
    pub fn arrival_at(af: &Airfield, rotor: bool) -> (f64, f64, f32) {
        let p = spot(af, rotor);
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

    // Is a point (game units) within reach of a door, so that F boards? The aircraft has to be there and stand still.
    pub fn in_reach(&self, x: f64, y: f64) -> bool {
        self.axis_distance(x, y) <= BOARD_REACH * GU
    }

    // The distance of a point from the axis of the nearer aircraft's fuselage (game units); 1e12 when there is none to board.
    pub fn axis_distance(&self, x: f64, y: f64) -> f64 {
        if !self.placed || self.aboard {
            return 1.0e12;
        }
        self.boardable(self.rotor, &self.plane, self.origin, x, y).min(self.boardable(self.other.rotor, &self.other.plane, self.other.origin, x, y))
    }

    // The player boards: the parking brake is on, the assist is on, the camera is the chase. The engine is as it was, standing or still running
    // down, until power is asked for (flightlib's `Plane::running`).
    pub fn board(&mut self) {
        self.aboard = true;
        self.fresh[self.rotor as usize] = false;
        self.settled = false;
        self.ctl = Controls::new();
        self.ctl.assist = !self.rotor;
        self.ctl.flaps = self.plane.flaps;
        self.player = Player::new();
        self.player.board(&self.plane);
        if self.rotor {
            self.player.parking = false;
        }
        self.plane.snap_cameras();
        self.stick = VirtualStick::new();
    }

    // A new helicopter at a place (game units; the ground there in metres), with the player in it (airlift.rs).
    pub(crate) fn stand_at(&mut self, p: (f64, f64), heading: f32, ground: f32) {
        self.aboard = false;
        if !self.rotor {
            self.swap();
        }
        let k = self.rotor as usize;
        self.adrift[k] = false;
        self.wrecked[k] = 0.0;
        self.blown[k] = false;
        self.ploughs[k] = None;
        self.jump = -1.0;
        self.near_valid = false;
        self.rebase_at(p.0, p.1);
        self.plane = stood_on(p, heading, true, ground).0;
        self.placed = true;
        self.dry = false;
        self.board();
    }

    // Can the player step out now (on the ground, stopped)?
    pub fn can_leave(&self) -> bool {
        let rd = self.plane.readouts();
        self.aboard && !self.plane.crashed() && rd.on_ground && rd.ground_speed_kmh < LEAVE_KMH
    }

    // The player leaves: the plane stands where it is, parked, and its engine runs down (`step_alone`). Returns where the figure stands (beside the door) and its yaw.
    pub fn leave(&mut self) -> (f64, f64, f32) {
        self.aboard = false;
        self.settled = true;
        self.plane.shut_down();
        let (x, y) = self.model_to_game(DOOR_X, DOOR_Z);
        let (px, py, _pz) = self.pos_game();
        let yaw = atan2(-((px - x) as f32), -((py - y) as f32));
        (x, y, yaw)
    }

    // Walkers are kept out of the fuselages. True if the point moved.
    pub fn push_walker(&self, x: &mut f64, y: &mut f64, r: f64) -> bool {
        if !self.placed {
            return false;
        }
        let a = !self.aboard && !self.adrift[self.rotor as usize] && push_out(self.rotor, &self.plane, self.origin, x, y, r);
        let b = !self.adrift[self.other.rotor as usize] && push_out(self.other.rotor, &self.other.plane, self.other.origin, x, y, r);
        a || b
    }

    // Would something from height z0 to z1 stand in one of the aircraft that wait there? (`gap`: see `overlaps`.)
    pub fn in_parked(&self, z0: f64, z1: f64, gap: &dyn Fn(f64, f64) -> f64) -> bool {
        self.placed
            && ((!self.aboard && !self.adrift[self.rotor as usize] && overlaps(self.rotor, &self.plane, self.origin, z0, z1, gap))
                || (!self.adrift[self.other.rotor as usize] && overlaps(self.other.rotor, &self.other.plane, self.other.origin, z0, z1, gap)))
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
        let drive = if self.rotor { Controls::new() } else if self.auto.mode != AUTO_OFF { self.auto_controls(dt) } else { self.keyboard_controls(input, rising, mouse_scale) };
        // the ground under and around the plane
        let (px, py, _pz) = self.pos_game();
        world.stream((px / 1000.0).floor() as i32, (py / 1000.0).floor() as i32, 1, 0);
        self.refresh_near(world);
        if self.plane.crashed() && self.ploughs[self.rotor as usize].is_none() {
            let floor = under_wreck(&*world, &self.plane, self.origin, &mut self.scratch);
            self.plane.fall(dt, floor);
        }
        let before = self.plane;
        {
            let g = WorldGround::new(&*world, self.near, self.origin);
            if self.rotor {
                if rising & KEY_B != 0 {
                    self.ctl.assist = !self.ctl.assist;
                }
                let k = self.hands(input, mouse_scale);
                let axis = |a: bool, b: bool| -> f32 { (if a { 1.0 } else { 0.0 }) - (if b { 1.0 } else { 0.0 }) };
                let pitch = clamp(self.stick.elevator() + 0.78 * axis(input.down(), input.up()), -1.0, 1.0);
                let roll = clamp(self.stick.aileron() + 0.80 * axis(input.right(), input.left()), -1.0, 1.0);
                let coll = axis(k.throttle_up, k.throttle_down);
                // (with the line out the hover goes slowly: one aims with the hook)
                let (pitch, roll) = if self.hangs && self.ctl.assist { (0.55 * pitch, 0.55 * roll) } else { (pitch, roll) };
                let hc = HeliControls {
                    pitch: pitch,
                    roll: roll,
                    yaw: k.rudder,
                    collective: if self.dry { -1.0 } else { coll },
                    trim_notches: if self.dry { 0 } else { k.notches },
                    auto_hover: self.ctl.assist || self.dry, // (it comes down gently, whatever one was doing)
                };
                self.plane.step_helicopter(dt, &hc, &g);
            } else {
                self.plane.step(dt, &drive, &g);
            }
        }
        let other = if self.adrift[self.other.rotor as usize] { None } else { Some(&self.other) };
        let (was, vel) = (before.crashed(), before.vel);
        sweep(&*world, self.rotor, &mut self.plane, self.origin, &before, other);
        if !was && self.plane.crashed() {
            self.struck(self.rotor, vel);
        }
        self.aim(input, mouse_scale, None);
    }

    // Where the camera is this frame, now that the aircraft is where it is: behind it, standing by or in the cockpit, and turned by the
    // free look. `seat`: where one's eyes are in its space when one looks out from another place than the pilot's.
    pub(crate) fn aim(&mut self, input: &Input, mouse_scale: f32, seat: Option<Vec3>) {
        let (eye, tgt, up) = match seat {
            Some(seat) if self.cam_kind == CameraKind::Cockpit => {
                let att = self.plane.drawn_att();
                let eye = self.plane.drawn_pos() + att.rotate(seat);
                (eye, eye + att.rotate(Vec3::new(0.0, 0.0, -10.0)), att.rotate(Vec3::new(0.0, 1.0, 0.0)))
            }
            _ => self.plane.camera(self.cam_kind),
        };
        self.eye = eye;
        if self.rotor && self.cam_kind == CameraKind::Chase {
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
        // (with the line out: from higher up, and down on its end; on the way with a crate one looks ahead again)
        self.over += ((if self.hangs { 1.0 } else { 0.0 }) - self.over) * (2.0 * input.dt).min(1.0);
        if self.rotor && self.cam_kind == CameraKind::Chase && self.over > 0.001 {
            let slow = clamp(1.6 - (self.plane.vel.x * self.plane.vel.x + self.plane.vel.z * self.plane.vel.z).sqrt() / 9.0, 0.0, 1.0);
            self.eye = self.eye + Vec3::new(0.0, 9.0 * self.over * slow, 0.0);
            self.tgt = self.tgt.lerp(self.plane.drawn_pos() - Vec3::new(0.0, 14.0, 0.0), self.over * slow);
        }
        self.up = up;
        self.freelook(input, mouse_scale);
    }

    // The free look is let go of: who has just got in looks where the camera does.
    pub(crate) fn look_ahead(&mut self) {
        self.free_yaw = 0.0;
        self.free_pitch = 0.0;
    }

    // Alt held: the mouse looks around. Outside the camera goes around the aircraft; from the cockpit, and from where the fly-by
    // camera stands, it turns on the spot.
    fn freelook(&mut self, input: &Input, mouse_scale: f32) {
        if input.alt() {
            let sens = MOUSE_SENS * mouse_scale;
            self.free_yaw = wrap_angle(self.free_yaw - (input.mouse_dx() as f32) * sens);
            self.free_pitch = (self.free_pitch - (input.mouse_dy() as f32) * sens).max(-1.2).min(1.2);
        } else {
            self.free_yaw = eased_back(self.free_yaw, input.dt);
            self.free_pitch = eased_back(self.free_pitch, input.dt);
        }
        if self.free_yaw == 0.0 && self.free_pitch == 0.0 {
            return;
        }
        let up = self.up.normalized();
        let turn = Quat::from_axis_angle(up, self.free_yaw);
        let across = turn.rotate((self.tgt - self.eye).cross(up));
        if across.length_sq() < 1.0e-6 {
            return;
        }
        let tip = Quat::from_axis_angle(across.normalized(), self.free_pitch);
        let rot = |v: Vec3| tip.rotate(turn.rotate(v));
        if self.cam_kind == CameraKind::Chase {
            let at = self.plane.drawn_pos();
            self.eye = at + rot(self.eye - at);
            self.tgt = at + rot(self.tgt - at);
            self.up = rot(self.up);
        } else {
            self.tgt = self.eye + rot(self.tgt - self.eye);
        }
    }

    // The keys and the mouse as controls (as in world/flightview): the stick and the pedal keys here, the lever, the brakes and the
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
        let mut k = self.hands(input, mouse_scale);
        // down pulls, up pushes, left and right roll
        let (e, a) = key_stick(self.stick.elevator(), self.stick.aileron(), input.down(), input.up(), input.right(), input.left());
        k.elevator = e;
        k.aileron = a;
        self.player.controls(&self.plane, &self.ctl, &k, dt)
    }

    // The mouse moves the stick, and the keys that are not the arrows say what they say (elevator and aileron are left to whoever asks).
    // The game for one flies by it, and flightkeys.rs sends it to the server.
    pub(crate) fn hands(&mut self, input: &Input, mouse_scale: f32) -> Keys {
        self.stick.sensitivity = (1.0 / 90.0) * mouse_scale;
        let (mx, my) = stick_motion(input);
        self.stick.feed(mx, my, input.dt);
        let mut ru = 0.0;
        if input.strafe_right() {
            ru += 1.0;
        }
        if input.strafe_left() {
            ru -= 1.0;
        }
        Keys {
            elevator: 0.0,
            aileron: 0.0,
            rudder: ru,
            // Shift, Page Up and the wheel give power; Ctrl, X and Page Down take it away
            throttle_up: input.thrust() || input.page_up(),
            throttle_down: input.ctrl() || input.brake() || input.page_down(),
            notches: input.wheel(),
            space: input.fire(),
        }
    }

    // ---------------------------------------------------------------- out of the door, and what is left behind

    // Off the ground, with somebody aboard: F is for jumping.
    pub fn airborne(&self) -> bool {
        if !self.aboard || self.plane.crashed() {
            return false;
        }
        let rd = self.plane.readouts();
        !rd.on_ground && rd.altitude_agl > JUMP_AGL
    }

    // How much of the holding of F is done, 0 to 1.
    pub fn jump_progress(&self) -> f32 {
        (self.jump / JUMP_HOLD).max(0.0).min(1.0)
    }

    // Is the aircraft of this kind up in the air with nobody in it?
    pub fn is_adrift(&self, rotor: bool) -> bool {
        self.adrift[rotor as usize]
    }

    // One frame of F in the air (`down`: held, `pressed`: just now). Some(..): the player is out, and the aircraft is on its own.
    pub fn hold_jump(&mut self, down: bool, pressed: bool, dt: f32) -> Option<Leaves> {
        if !down || !self.airborne() {
            self.jump = -1.0;
            return None;
        }
        if pressed {
            self.jump = 0.0;
        }
        if self.jump < 0.0 {
            return None;
        }
        self.jump += dt;
        if self.jump < JUMP_HOLD - 1.0e-4 {
            return None;
        }
        Some(self.jump_out())
    }

    fn jump_out(&mut self) -> Leaves {
        let k = self.rotor as usize;
        self.aboard = false;
        self.settled = false;
        self.jump = -1.0;
        self.adrift[k] = true;
        self.alone_for[k] = 0.0;
        self.lever[k] = self.plane.throttle;
        leaves(&self.plane, self.origin)
    }

    // Once a frame, whoever flies: what is adrift flies on, and a wreck that has lain for NEW_AFTER is replaced on its spot, unless the
    // player (at px, py) is near that. One that was left somewhere goes back after homing::AFTER, and on the large islet, which one could not get
    // away from without one, both wait for whoever comes there without them.
    pub fn step_alone(&mut self, world: &mut World, dt: f32, px: f64, py: f64) {
        if self.shared {
            return;
        }
        self.looks_in -= dt;
        let mut looks = self.looks_in <= 0.0;
        let mut islet = None;
        if looks {
            self.looks_in = 1.0;
            islet = islet_at(world, px, py);
            if islet.is_some() && !self.placed {
                // (whoever comes over the sea without having seen the airfield at home: from nowhere to here, below)
                self.find_home(world);
                self.placed = true;
            }
            looks = self.placed;
        }
        for rotor in [false, true] {
            let k = rotor as usize;
            if self.adrift[k] {
                self.fly_alone(world, rotor, dt);
            }
            let crashed = if rotor == self.rotor { self.plane.crashed() } else { self.other.plane.crashed() };
            if !self.placed || self.adrift[k] || (self.aboard && rotor == self.rotor) {
                self.left_for[k] = 0.0;
                continue;
            }
            if crashed {
                self.wrecked[k] += dt;
            } else {
                self.left_for[k] += dt;
                let plane = if rotor == self.rotor { &mut self.plane } else { &mut self.other.plane };
                if plane.rpm > 0.0 {
                    plane.run_down(dt);
                }
            }
            if looks && if crashed { self.wrecked[k] >= NEW_AFTER } else { self.belongs_elsewhere(rotor, &islet, px, py) } {
                let field = islet.map(|i| i.1).or(self.home);
                self.replace(&mut *world, rotor, field, px, py);
            }
        }
    }

    // Does one that stands go back to a spot now? Never one that the player could see go.
    fn belongs_elsewhere(&self, rotor: bool, islet: &Option<(Islet, Airfield)>, px: f64, py: f64) -> bool {
        let k = rotor as usize;
        let (plane, origin) = if rotor == self.rotor { (&self.plane, self.origin) } else { (&self.other.plane, self.other.origin) };
        let at = ((origin.0 + plane.pos.x as f64) * GU, (origin.1 + plane.pos.z as f64) * GU);
        if !homing::apart(at, (px, py), homing::CLEAR_LARGE) {
            return false;
        }
        let long = self.left_for[k] as f64 >= homing::AFTER;
        if let Some((e, _)) = islet {
            // (one that is over there already is only fetched when it has been left for long)
            return long || homing::apart(at, (e.x, e.y), e.r);
        }
        let home = match &self.home {
            Some(a) => spot(a, rotor),
            None => return false,
        };
        (long || self.fresh[k]) && homing::apart(at, home, AT_SPOT * GU)
    }

    // A new one of a kind on its spot of `field`: once the player is away from it and the other one is not on it. Where the spot's chunk is not
    // loaded it stands on the generator's height, and nothing is built for it.
    fn replace(&mut self, world: &mut World, rotor: bool, field: Option<Airfield>, px: f64, py: f64) {
        let af = match field {
            Some(a) => a,
            None => return,
        };
        let p = spot(&af, rotor);
        let (dx, dy) = (px - p.0, py - p.1);
        if dx * dx + dy * dy <= (NEW_CLEAR * GU) * (NEW_CLEAR * GU) {
            return;
        }
        let (o_rotor, o_plane, o_origin) = if rotor == self.rotor { (self.other.rotor, self.other.plane, self.other.origin) } else { (self.rotor, self.plane, self.origin) };
        if !self.adrift[o_rotor as usize] && from_axis(o_rotor, &o_plane, o_origin, p.0, p.1) < CROWDED * GU {
            return;
        }
        let (cx, cy) = ((p.0 / 1000.0).floor() as i32, (p.1 / 1000.0).floor() as i32);
        let ground = if world.has(cx, cy) { world.footing(p.0, p.1) } else { Ctx::new(&world.seed, &mut world.cache, cx, cy).ground(p.0, p.1) };
        let (plane, origin) = parked_on(&af, rotor, (ground / GU) as f32);
        if rotor == self.rotor {
            self.plane = plane;
            self.origin = origin;
            self.settled = true;
            self.near_valid = false;
        } else {
            self.other.plane = plane;
            self.other.origin = origin;
        }
        self.adrift[rotor as usize] = false;
        self.wrecked[rotor as usize] = 0.0;
        self.left_for[rotor as usize] = 0.0;
        self.fresh[rotor as usize] = true;
    }

    // One frame of an aircraft with nobody at the stick. The An-2 goes on as it was with the stick let go and its lever creeping back;
    // the helicopter's cyclic lies over and its collective sinks. What it hits it crashes into, by the rules there are.
    fn fly_alone(&mut self, world: &mut World, rotor: bool, dt: f32) {
        let k = rotor as usize;
        let in_use = rotor == self.rotor;
        let (mut plane, mut origin) = if in_use { (self.plane, self.origin) } else { (self.other.plane, self.other.origin) };
        self.alone_for[k] += dt;
        if plane.pos.x.abs() > ORIGIN_REACH || plane.pos.z.abs() > ORIGIN_REACH {
            let (gx, gy) = ((origin.0 + plane.pos.x as f64) * GU, (origin.1 + plane.pos.z as f64) * GU);
            let (to, _at) = origin_at(gx, gy);
            plane.shift((origin.0 - to.0) as f32, (origin.1 - to.1) as f32);
            origin = to;
        }
        let (gx, gy) = ((origin.0 + plane.pos.x as f64) * GU, (origin.1 + plane.pos.z as f64) * GU);
        let (cx, cy) = ((gx / 1000.0).floor() as i32, (gy / 1000.0).floor() as i32);
        let far = match self.far[k].take() {
            Some(f) if f.0 == cx && f.1 == cy => f,
            _ => (cx, cy, Ctx::new(&world.seed, &mut world.cache, cx, cy)),
        };
        let floor;
        {
            let w: &World = world;
            let g = AloneGround { loaded: WorldGround::new(w, self.near, origin), far: &far.2 };
            floor = if w.has(cx, cy) { under_wreck(w, &plane, origin, &mut self.scratch) } else { g.height(plane.pos.x, plane.pos.z) };
            plane.fall(dt, floor);
            let before = plane;
            if rotor {
                plane.step_helicopter(dt, &LET_GO, &g);
            } else {
                let mut c = Controls::new();
                c.throttle = self.lever[k] * clamp(1.0 - (self.alone_for[k] - IDLES_AFTER) / IDLES_OVER, 0.0, 1.0);
                c.flaps = plane.flaps;
                plane.step(dt, &c, &g);
            }
            let beside = if in_use { self.other } else { Waiting { rotor: self.rotor, plane: self.plane, origin: self.origin } };
            let solid = !self.adrift[beside.rotor as usize] && (in_use || !self.aboard);
            let (was, vel) = (before.crashed(), before.vel);
            sweep(w, rotor, &mut plane, origin, &before, if solid { Some(&beside) } else { None });
            if !was && plane.crashed() {
                self.struck(rotor, vel);
            }
        }
        self.far[k] = Some(far);
        // down: a wreck that lies, or one that has set itself down and stands
        let lies = plane.crashed() && (self.ploughs[k].is_some() || plane.crash_reason().name() != Crash::Obstacle.name() || plane.pos.y <= floor + plane.wreck_height() + 0.05);
        let stands = !plane.crashed() && self.alone_for[k] > 2.0 && plane.readouts().on_ground && plane.vel.length_sq() < 0.25;
        if lies || stands {
            self.adrift[k] = false;
            plane.vel = Vec3::ZERO;
            plane.omega = Vec3::ZERO;
            if stands {
                plane.shut_down();
            }
            if in_use {
                self.settled = true;
            }
        }
        if in_use {
            self.plane = plane;
            self.origin = origin;
        } else {
            self.other.plane = plane;
            self.other.origin = origin;
        }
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
        let g = world.footing(ex, ey).max(world.water(ex, ey));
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

    // The plane as the renderer draws it this frame, or None when it is not in view: not placed, its chunk not loaded (while it stands and no one is
    // aboard), or farther than it is seen. `cam` is the camera in game units, (ox, oy) the renderer's origin, `reach` the view
    // distance in renderer units.
    pub fn view(&self, world: &World, ox: f64, oy: f64, cam: (f64, f64, f64), reach: f32) -> Option<PlaneView> {
        let rpm = if self.settled && self.plane.crashed() { 0.0 } else { self.plane.rpm };
        let prop = !(self.aboard && self.cam_kind == CameraKind::Cockpit);
        let seen = self.aboard || self.adrift[self.rotor as usize];
        self.view_of(world, self.rotor, &self.plane, self.origin, seen, rpm, prop, (ox, oy), cam, reach)
    }

    // The other aircraft, in the same way.
    pub fn view_other(&self, world: &World, ox: f64, oy: f64, cam: (f64, f64, f64), reach: f32) -> Option<PlaneView> {
        if self.shared {
            return None; // (there is no other one: `others`, flightshown.rs, has all of a shared world's)
        }
        let adrift = self.adrift[self.other.rotor as usize];
        let rpm = if !adrift && self.other.plane.crashed() { 0.0 } else { self.other.plane.rpm };
        self.view_of(world, self.other.rotor, &self.other.plane, self.other.origin, adrift, rpm, true, (ox, oy), cam, reach)
    }

    // The two that stand or lie where neither of these draws them: which it is, how it is, and its origin (afar.rs).
    pub(crate) fn beyond(&self, world: &World, cam: (f64, f64, f64), reach: f32) -> Vec<(bool, Plane, (f64, f64))> {
        let mut out: Vec<(bool, Plane, (f64, f64))> = Vec::new();
        if !self.placed || self.shared {
            return out;
        }
        if !self.aboard && !self.adrift[self.rotor as usize] && self.view(world, 0.0, 0.0, cam, reach).is_none() {
            out.push((self.rotor, self.plane, self.origin));
        }
        if !self.adrift[self.other.rotor as usize] && self.view_other(world, 0.0, 0.0, cam, reach).is_none() {
            out.push((self.other.rotor, self.other.plane, self.other.origin));
        }
        out
    }

    // (`aboard`: or in the air with nobody at the stick, which is seen from as far as in a shared world)
    fn view_of(&self, world: &World, rotor: bool, plane: &Plane, origin: (f64, f64), aboard: bool, rpm: f32, prop: bool, (ox, oy): (f64, f64), cam: (f64, f64, f64), reach: f32) -> Option<PlaneView> {
        if !self.placed {
            return None;
        }
        let q = plane.drawn_pos();
        let (px, py, pz) = ((origin.0 + q.x as f64) * GU, (origin.1 + q.z as f64) * GU, (q.y as f64) * GU);
        if !aboard && !world.has((px / 1000.0).floor() as i32, (py / 1000.0).floor() as i32) {
            return None;
        }
        let dx = px - cam.0;
        let dy = py - cam.1;
        let dz = pz - cam.2;
        let d2 = dx * dx + dy * dy + dz * dz;
        let lim = if aboard { TOLD_FROM as f64 } else { (reach as f64) * 100.0 + 800.0 };
        if d2 > lim * lim {
            return None;
        }
        let mut v = picture_of(plane, (px, py, pz), (ox, oy), d2, rpm, prop, rotor);
        v.burnt = self.blown[rotor as usize] && plane.crashed();
        Some(v)
    }

    // Draws the plane with the software renderer.
    pub fn draw(&self, r: &mut Renderer, v: &PlaneView) {
        if v.rotor.is_some() || v.burnt {
            for p in self.parts(v).iter() {
                r.draw_skinned(p.mesh, &p.bones, &v.model);
            }
            return;
        }
        self.an2.draw_with(r, &v.model, &v.pose, v.rpm, v.low, v.prop);
    }

    // Draws the see-through propeller disc of a plane at full power (software renderer); call it after everything opaque.
    pub fn draw_disc(&self, r: &mut Renderer, v: &PlaneView) {
        if v.rotor.is_some() || v.burnt {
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
        if v.rotor.is_some() || v.burnt {
            return None;
        }
        self.an2.disc_part(&v.pose, v.rpm, v.low, v.prop)
    }

    // The meshes and bones of the plane for a renderer that skins it itself: with `v.model` as the model matrix.
    pub fn parts<'a>(&'a self, v: &PlaneView) -> Vec<Part<'a>> {
        if v.burnt {
            return vec![Part { mesh: &self.wrecks[v.rotor.is_some() as usize], bones: vec![Mat4::IDENTITY] }];
        }
        if let Some(angle) = v.rotor {
            if !v.prop {
                return Vec::new(); // unobstructed pilot view
            }
            return vec![helicopter::part(&self.heli_mesh, angle)];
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
