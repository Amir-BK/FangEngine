// cars - the cars in the world (FANG_CARS=1; without it `Game` holds none and nothing here runs): the parked cars of the chunks near the
// camera (parkedcars.rs), the one the player is driving (cardrive.rs) with its chase camera, the ones the player has left, and what a
// renderer needs to draw them.
//
// The standing cars are kept by chunk, in a ring of slots like the world's: a chunk's parked cars are worked out once, at most
// FILL_PER_FRAME chunks a frame, their triangles are baked into one Batch in the chunk's own coordinates (drawn as the land is, and
// uploaded once by the Vulkan host), and their collision boxes are put into the chunk's obstacle list, so that walkers, zombies, the
// aeroplane and the driven car all stop at them. A car the player has taken is remembered as gone from its chunk, and one that was left
// stands where it was left for as long as the program runs (in the world of its seed and town layout).
//
// In a world shared with others (`shared`) the server has the cars: what stands in a chunk is what World::fleet_in says (fleet.rs), and
// the obstacle lists are fleet.rs's too. Here they are only drawn: the standing ones, one's own as the server has it, and the others
// that roll (convoy.rs), with what a report does not say of them, the turn of the wheels and the engine.

use fang::batch::Batch;
use fang::host::{Input, BUTTON_LEFT};
use fang::math::{atan2, clamp, cos, sin, Mat4, Vec3, PI, TWO_PI};
use fang::render::Renderer;
use fang::skin::SkinMesh;
use survival::breaking;
use survival::crash;
use survival::timber;
use worldgen::edits::Place;
use worldgen::terrain::Ctx;

use crate::angles::wrap64;
use crate::brush::Brush;
use crate::carbody;
use crate::cardents;
use crate::cardrive::{self, car_obstacle, ground_pose_in, hits_circle, hits_obstacle, world_point, CarState, Lets, Rooms, HALF_LENGTH, HALF_WIDTH};
use crate::carmodel::{bone_rest, car_mesh, roof_top, style_name, ALL_STYLES, AMBULANCE, BONES, PAINTS, PICKUP, TRUCK, WHEEL_R, WHEEL_X, WHEEL_Y};
use crate::character::{eased_back, BODY_RADIUS, CHASE_LOW, SIGHT_UP};
use crate::collide::{CHASE_MIN, CHASE_ROOM};
use crate::crashing::{self, Burst, Knock};
use crate::convoy::{Convoy, Rolling};
use crate::digest::Mix;
use crate::drivetrain::{self, Drivetrain, Rules};
use crate::fleet::{Standing, CAR};
use crate::obstacle::{KIND_FENCE, KIND_LOG, KIND_STAND};
use crate::flight::Flight;
use crate::homing::{self, Clock};
use crate::housechange::{self, Raised};
use crate::obstacle::{Obstacle, KIND_BIKE, KIND_CAR};
use crate::parkedcars::{parked_cars, placed_car, placed_numbers, Parked, MAX_PER_CHUNK, STATION_N};
use crate::seeds;
use crate::world::World;

pub const CAR_RADIUS: i32 = 7; // cars are kept and drawn this many chunks around the camera (less when the view is smaller)
const RING: i32 = 2 * CAR_RADIUS + 1;
const FILL_PER_FRAME: usize = 2; // chunks whose parked cars are worked out in a frame
const ARM: f64 = 14.0; // F takes a car with no wall in between, this high over the ground (under the sill of a window),
const ENTER_RANGE: f64 = 60.0; // from this near its outline,
const DOOR_RANGE: f64 = 40.0; // or this near the driver's door
const DOOR_X: f64 = 20.0;
const DOOR_Y: f64 = 70.0;
pub(crate) const BUMP_FROM: f64 = 80.0; // a car that loses all of more than this speed in a step has run into something
pub const EXIT_SPEED: f64 = 80.0; // F gets out below this speed (about 9 km/h)
const STEER_LOCK: f32 = 0.5; // how far the front wheels are drawn turned, radians at full lock
const CAM_BACK: f64 = 460.0; // the chase camera: its distance from a point above the car
const CAM_UP: f64 = 75.0;
const AT_ITS_END: f64 = 55.0; // so far from its middle, along it, a car that is run into is met at its front or its tail
const SHOCK_LASTS: f64 = 0.05; // seconds in which speed lost again belongs to the same collision
const SHAKES: f32 = 0.3; // seconds the picture shakes after the driver has been thrown about
const CAM_IN: f64 = 66.0; // in a house: the point above the car, and how near its walls the camera may come
const CAM_GAP: f64 = 6.0;
const CAM_UNDER: f64 = 86.0; // and how high over the floor it goes at most
const CAM_PITCH: f32 = -0.22;
const LOOK_HOLD: f32 = 2.5; // seconds after the mouse was last moved before the view comes back behind the car
const STRIDE: f64 = 300.0;  // farther than this in one frame and one of the others' was put elsewhere: its wheels do not spin for it
const STARTS: f64 = 20.0;   // game units a second gained in a second: slower than STARTS_FROM and gaining no more, a car is not being driven off
const STARTS_FROM: f64 = 5.0;
const ROLLS_OUT: f64 = -150.0; // losing more than this a second, the throttle is shut (cardrive::COAST is 300)

// What a car has been through (survival::crash).
#[derive(Clone, Copy)]
pub struct Condition {
    pub whole: f64, // 1 to 0,
    pub dead: f64,  // the seconds since its engine died, below 0 while it runs,
    pub bent: [f64; 2], // what of it running into things has cost at the front and at the tail,
    by: u32,        // and whose doing the end of its engine was: DRIVER, another's number, or 0: nobody's
}

pub const DRIVER: u32 = 1; // who plays (survive_npcs::PLAYER)

// What has come over a dead car in a step.
#[derive(Clone, Copy, PartialEq)]
enum Comes {
    Nothing,
    GoesUp,   // it has burned so long that its tank may go up (crash::GOES_UP),
    BurntOut, // and it is a black shell
}

// A car that has just burned so long: its middle, whose doing it was, and whether it is the one that is driven.
#[derive(Clone, Copy)]
pub struct Ripe {
    pub at: [f64; 3],
    pub by: u32,
    pub driven: bool,
}

impl Condition {
    pub fn new() -> Condition {
        Condition { whole: 1.0, dead: -1.0, bent: [0.0, 0.0], by: 0 }
    }

    // What is left of the light of its head lamps, 1 to 0: one is broken with a dented front, both with a crumpled one.
    pub fn lamps(&self) -> f32 {
        if self.shell() {
            return 0.0;
        }
        match cardents::degree(self.bent[0]) {
            0 => 1.0,
            1 => 0.55,
            _ => 0.0,
        }
    }

    // Burnt out.
    pub fn shell(&self) -> bool {
        self.dead >= crash::BURNS
    }

    // The one place a dead car's time goes by, driven or left: what is to happen so long after its engine died hangs here.
    fn age(&mut self, dt: f64) -> Comes {
        if self.dead < 0.0 {
            return Comes::Nothing;
        }
        let was = self.dead;
        self.dead += dt;
        if was < crash::BURNS && self.dead >= crash::BURNS {
            Comes::BurntOut
        } else if was < crash::GOES_UP && self.dead >= crash::GOES_UP {
            Comes::GoesUp
        } else {
            Comes::Nothing
        }
    }

    // It has gone up: a black shell from now on, crumpled at both ends.
    fn gone_up(&mut self) {
        self.dead = self.dead.max(crash::BURNS);
        for k in 0..2 {
            self.bent[k] = self.bent[k].max(crash::CRUMPLED);
        }
    }

    // It loses `part` of its condition by running into something with its front (`end` 1) or its tail (-1), or otherwise (0). True if that
    // kills the engine. `by`: whose doing it is.
    fn knocked(&mut self, part: f64, end: f64, by: u32) -> bool {
        if end != 0.0 {
            self.bent[(end < 0.0) as usize] += part;
        }
        self.take(part, by)
    }

    // The same without a trace.
    fn take(&mut self, part: f64, by: u32) -> bool {
        if part <= 0.0 || self.whole <= 0.0 {
            return false;
        }
        self.whole -= part;
        if self.whole >= 1.0e-6 {
            return false;
        }
        self.whole = 0.0;
        self.dead = 0.0;
        self.by = by;
        true
    }
}

// A harmed car, for its smoke and fire (daylight.rs): where it is, how it goes and how it is.
#[derive(Clone, Copy)]
pub struct HarmedCar {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub angle: f64,
    pub speed: f64,    // units a second along its heading; 0 of one that stands
    pub style: u8,
    pub driven: bool,
    pub whole: f64,
    pub dead: f64,     // seconds since its engine died, below 0 while it runs
    pub id: u32,       // a number of its own, for its smoke to differ from others'
}

// What a car is drawn as: its look, its paint and how its ends are bent (cardents::degree of the front, and of the tail times 3).
#[derive(Clone, Copy, PartialEq)]
struct Dress {
    look: u8,
    paint: u8,
    bent: u8,
}

// Bent where it ran into things; shot up it is as an old one, and a shell is black.
fn shown(c: Condition, look: u8, paint: u8) -> Dress {
    let bent = cardents::degree(c.bent[0]) + 3 * cardents::degree(c.bent[1]);
    if c.shell() {
        Dress { look: look % carbody::WORN, paint: carbody::BURNT, bent: bent }
    } else if c.whole < crash::DENTED && bent == 0 && look < carbody::WORN {
        Dress { look: look + carbody::WORN, paint: paint, bent: 0 }
    } else {
        Dress { look: look, paint: paint, bent: bent }
    }
}

// A car that stands somewhere in a chunk.
#[derive(Clone, Copy)]
pub struct Car {
    pub state: CarState,
    pub style: u8,
    pub paint: u8,
    pub look: u8, // shape and wear in the richer look (carbody.rs)
    pub z: f64,
    pub pitch: f64,
    pub roll: f64,
    parked: i32, // its number among the chunk's parked cars (Parked::n), or -1
    left: u32,   // for a car the player left: its number (else 0)
    pub cond: Condition, // (of a left one, as it was when the chunk's cars were worked out; the left one itself has the rest)
}

struct Group {
    live: bool,
    cx: i32,
    cy: i32,
    parked: Vec<Parked>,
    cars: Vec<Car>,
    batch: Batch,
    far: Batch,  // the richer look: the same cars with less to them, for a chunk far from the camera
    stamp: u32,  // changes whenever the batch does
    dirty: bool, // the chunk's obstacles do not have this list of cars yet
    stale: bool, // an edit has touched the chunk: its cars are to be worked out again, and stand as they are until then
    mark: u64,   // shared: World::fleet_mark as it was when the chunk was asked
}

#[derive(Clone, Copy)]
struct Taken {
    tag: u32,
    cx: i32,
    cy: i32,
    n: i32,
    at: (f64, f64), // where it stood
}

#[derive(Clone, Copy)]
struct LeftCar {
    tag: u32,
    id: u32,
    state: CarState,
    style: u8,
    paint: u8,
    look: u8,
    home: Option<Taken>, // the parked one that it was; None: it was made (the console's)
    since: f64,          // of `clock`
    cond: Condition,
}

// Has it the pickup's engine (slower, deeper), and not a car's?
pub fn heavy(style: u8) -> bool {
    style == PICKUP || style == TRUCK || style == AMBULANCE
}

// The engine and gears of a style of car.
fn rules_of(style: u8) -> &'static Rules {
    if heavy(style) { &drivetrain::PICKUP } else { &drivetrain::CAR }
}

// The car the player is in.
#[derive(Clone, Copy)]
pub struct Driven {
    pub state: CarState,
    pub style: u8,
    pub paint: u8,
    pub look: u8,
    pub z: f64,
    pub pitch: f64,
    pub roll: f64,
    pub spin: f64,    // how far the wheels have turned, radians
    pub bump: f64,     // the speed it ran into something at this frame, else 0
    pub braking: bool, // the brake lamps are lit
    pub train: Drivetrain, // the engine it would have, for the dials and the sound: nothing drives by it
    pub cond: Condition,
}

// The driven car as a renderer draws it: the mesh (Cars::mesh), its bones and the model matrix.
pub struct CarView {
    pub mesh: usize,
    pub bones: Vec<Mat4>,
    pub model: Mat4,
    pub braking: bool,
}

pub(crate) const STILL: f64 = 12.0; // slower than so many game units a second the car does not move
const TURNED: (f64, f64) = (0.3420201433256687, 0.9396926207859084); // cos and sin of 70 degrees: how a tree it fells turns off its way
const PUSHED: f64 = 90.0; // game units a second: how fast a log goes off that the car only leans on
const PUSHES: f32 = 0.35; // seconds on the pedals after which it pushes over what it leans on
const WORKS_FREE: f32 = 1.0; // and after which it is put on free ground
const ROOM_TO_GO: f64 = 45.0; // with this much room to drive on

// Something the driven car went through, as it stood, and what it is made of (survival::breaking).
#[derive(Clone, Copy)]
pub struct Smashed {
    pub o: Obstacle,
    pub stuff: u8,
}

fn smashed(o: &Obstacle) -> Smashed {
    Smashed { o: *o, stuff: crate::breakwall::stuff_of(o).map_or(breaking::PLANKS, |s| s.0) }
}

// The tree or street lamp `o` gives way to a car of this weight and speed that goes the way (hx, hy). What a fast car meets is torn off its foot and flies
// (logfly.rs); before a slow one it falls to the side it is on, 70 degrees from the car's way, so that the car does not run into its own log. How much of
// its speed the car keeps; None: the thing stands.
pub(crate) fn fell(world: &mut World, o: &Obstacle, car: (f64, f64), (hx, hy): (f64, f64), speed: f64, weight: f64, broken: &mut Vec<Smashed>) -> Option<f64> {
    let off = (o.x - car.0) * -hy + (o.y - car.1) * hx;
    let keeps = if speed >= timber::THROWS_FROM {
        if !world.knock_down(o, (hx, hy), (off / HALF_WIDTH).max(-1.0).min(1.0), speed, car) {
            return None;
        }
        timber::keeps(weight, timber::mass(o.hu, o.crown_top.max(o.top) - o.z0))
    } else {
        let side = if off >= 0.0 { 1.0 } else { -1.0 };
        if !world.fell_tree(o, (hx * TURNED.0 - hy * side * TURNED.1, hy * TURNED.0 + hx * side * TURNED.1), timber::STUMP.0, car) {
            return None;
        }
        cardrive::SMASH_KEEPS
    };
    broken.push(smashed(o));
    Some(keeps)
}

// Which of `near` a car standing at `next` knocks down, as World::break_things wants them, and the trees, which fall (`fell`); `fast`: lamps,
// young trees and sheds too.
pub(crate) fn in_the_way(next: &CarState, fast: bool, near: &Vec<Obstacle>, broken: &mut Vec<Smashed>, trees: &mut Vec<Obstacle>) -> Vec<(f64, f64, u8)> {
    let mut at: Vec<(f64, f64, u8)> = Vec::new();
    for i in 0..near.len() {
        let o = near[i];
        let heavy = cardrive::is_heavy(&o) && fast;
        let lamp = cardrive::is_lamp(&o) && fast;
        let mesh = cardrive::is_mesh(&o) && fast;
        if (cardrive::breaks(&o) || lamp || mesh || heavy) && cardrive::hits_obstacle(next, &o) {
            if o.kind == crate::obstacle::KIND_TRUNK || lamp {
                trees.push(o);
                continue;
            }
            at.push((o.x, o.y, o.kind));
            broken.push(smashed(&o));
        }
    }
    at
}

// One of the others' cars that rolls, as it is kept from frame to frame.
#[derive(Clone, Copy)]
struct Other {
    id: u32,
    x: f64,
    y: f64,
    spin: f64,  // how far its wheels have turned, radians
    pace: f64,  // game units a second, either way,
    gains: f64, // and what it gains of them in a second, evened out
    train: Drivetrain,
}

// What its driver presses, as far as the way it goes tells, -1 to 1 (for drivetrain.rs): the brake when its lamps are lit, nothing when
// it only rolls out, else what holds its speed and more the faster it gathers it.
pub fn pedal_of(speed: f64, gains: f64, slows: bool) -> f32 {
    let way: f64 = if speed < 0.0 { -1.0 } else { 1.0 };
    if slows {
        return -way as f32;
    }
    if (speed.abs() < STARTS_FROM && gains < STARTS) || gains < ROLLS_OUT {
        return 0.0;
    }
    (way * (0.35 + gains / 400.0).max(0.2).min(1.0)) as f32
}

// Is there a mesh that looks so?
pub(crate) fn drawn_as(looks: &[u8; 3]) -> bool {
    (looks[0] as usize) < ALL_STYLES && (looks[1] as usize) < carbody::LOOKS && (looks[2] as usize) < PAINTS
}

// The bones of a car whose wheels are steered and have turned so far.
fn bones_of(steer: f64, spin: f64) -> Vec<Mat4> {
    let steer = (steer as f32) * STEER_LOCK;
    let spin = Mat4::rotation_z(-(spin as f32));
    let mut bones: Vec<Mat4> = Vec::new();
    bones.push(Mat4::IDENTITY);
    for b in 1..BONES {
        let turn = if b <= 2 { Mat4::rotation_y(steer) } else { Mat4::IDENTITY };
        bones.push(Mat4::translation(bone_rest(b)).mul(&turn).mul(&spin));
    }
    bones
}

pub struct Cars {
    pub shared: bool, // the server has them: what stands where is fleet.rs's, what rolls convoy.rs's, and nothing here moves one
    under: u32,       // the record of the one that is shown as one's own there
    fleet: u32,       // World::fleet_version as the groups have it there
    others: Vec<Other>,
    pub smash: bool,           // fences give way (survival)
    pub smashed: Vec<Smashed>, // in this frame
    pub brushed: Vec<Brush>,   // the wild bushes it went over in this frame,
    pub met: Vec<Obstacle>,    // and what it ran into that no car knocks down (a petrol pump among them: survive_crash.rs)
    jolted: f64,               // of its condition the trees, lamps and logs that it met in this frame have cost it
    pub stuck: f32,            // seconds the driver has been on the pedals and the car has not moved
    pub struck: Vec<Knock>,    // what the car ran into in this frame, for survival to carry on with (survive_crash.rs)
    pub hurt: f64,             // the health the driver lost in this frame by stopping so fast
    pub dies: Vec<(f64, f64, f64, bool)>, // the engines that have died since survival was last told: where, and whether it is the driven one's,
    pub ripe: Vec<Ripe>,       // and those that have burned long enough to go up
    shock: f64,                // the speed lost in the collision under way, km/h,
    shock_for: f64,            // and for how many seconds more it is the same one
    shake: f32,                // seconds the picture still shakes from it,
    shake_size: f32,           // and how much
    pub crafted: Vec<(u32, u8, f64)>, // the crafted things it can run into: number, kind, what is left (survival says, before a step)
    pub snow: f64,                    // lying snow cover (0..1) for offline winter traction and drag; 0 in shared worlds
    rooms: Rooms,              // what stands in its way in houses with holes
    indoors: bool,             // the view is in the house with it
    meshes: Vec<SkinMesh>, // every style in every paint
    rich: bool,            // the world has the richer look: carbody's cars are drawn in place of carmodel's
    shapes: Vec<SkinMesh>, // every look in every paint, near and far, each made when a car of it first turns up
    bent: Vec<(Dress, bool, SkinMesh)>, // and those with a bent end that there have been (far: true); their numbers follow those of `shapes`
    groups: Vec<Group>,
    taken: Vec<Taken>,
    left: Vec<LeftCar>,
    from: Option<Taken>, // the parked car that the driven one was
    clock: Clock,
    pub driven: Option<Driven>,
    tag: u32,
    edits_seen: u32, // World::edits_stamp of the groups
    stamps: u32,
    next_left: u32,
    // the chase camera: its offset from the point above the car (game units: x, y, height), its heading, and the mouse's look on top
    off: [f64; 3],
    follow_yaw: f32,
    look_yaw: f32,
    freed: bool, // Alt was held: once it is let go the look goes back at once
    look_pitch: f32,
    idle: f32,
    pub cam_yaw: f32,
    pub cam_pitch: f32,
    unseen: f64, // how far out it may be for signs and awnings,
    seen: f64,   // and how far it is let: on the way there
    scratch: Vec<Obstacle>,
}

fn wrap(a: f32) -> f32 {
    a - TWO_PI * ((a + PI) / TWO_PI).floor()
}

fn model_matrix(state: &CarState, z: f64, pitch: f64, roll: f64, ox: f64, oy: f64) -> Mat4 {
    let t = Vec3::new(((state.x - ox) * 0.01) as f32, (z * 0.01) as f32, ((state.y - oy) * 0.01) as f32);
    Mat4::translation(t).mul(&Mat4::rotation_y(-(state.angle as f32))).mul(&Mat4::rotation_z(pitch as f32)).mul(&Mat4::rotation_x(roll as f32))
}

// Would F take a car that stands so from (x, y)? Then how far (x, y) is from its outline.
pub(crate) fn in_reach_of(s: &CarState, x: f64, y: f64) -> Option<f64> {
    let door = world_point(s, DOOR_X, DOOR_Y);
    let at_door = (x - door.0) * (x - door.0) + (y - door.1) * (y - door.1) <= DOOR_RANGE * DOOR_RANGE;
    let c = world_point(s, 1.0, 0.0);
    let ux = c.0 - s.x;
    let uy = c.1 - s.y;
    let a = (((x - s.x) * ux + (y - s.y) * uy).abs() - HALF_LENGTH).max(0.0);
    let b = (((y - s.y) * ux - (x - s.x) * uy).abs() - HALF_WIDTH).max(0.0);
    let d = (a * a + b * b).sqrt();
    if at_door || d <= ENTER_RANGE { Some(d) } else { None }
}

// The nearest free ground for a car that is wedged in, with room to drive on from there: `way` 1.0 ahead, -1.0 back. `own`: where its own box
// stands, in a shared world (cardrive::Lets).
pub(crate) fn free_ground(world: &World, plane: Option<&Flight>, car: &CarState, way: f64, own: Option<(u64, u64)>, scratch: &mut Vec<Obstacle>) -> Option<CarState> {
    // (nothing gives way to one that stands, and it is in nothing that far off)
    let lets = Lets::new(&CarState::at(FAR_OFF, FAR_OFF, 0.0), own);
    let lets = if own.is_some() { Some(&lets) } else { None };
    for ring in 1..41 {
        for k in 0..16 {
            let a = (k as f32) * (TWO_PI / 16.0);
            let r = 6.0 * (ring as f64);
            let at = CarState { x: car.x + (cos(a) as f64) * r, y: car.y + (sin(a) as f64) * r, angle: car.angle, speed: 0.0, steer: car.steer };
            // far off either way will do, and at last any place: fences can be pushed over from there
            let on = world_point(&at, if ring > 12 && k % 2 == 1 { -way } else { way } * ROOM_TO_GO, 0.0);
            let next = CarState { x: on.0, y: on.1, angle: at.angle, speed: 0.0, steer: at.steer };
            if !cardrive::blocked_but(&at, world, plane, lets, scratch) && (ring > 24 || !cardrive::blocked_but(&next, world, plane, lets, scratch)) {
                return Some(at);
            }
        }
    }
    None
}

const FAR_OFF: f64 = 1.0e9;

// May a walker stand at (x, y) beside a car?
fn free_spot(world: &World, plane: Option<&Flight>, x: f64, y: f64, rooms: Option<&Rooms>, near: &mut Vec<Obstacle>) -> bool {
    let z = rooms.and_then(|r| r.floor(x, y)).unwrap_or_else(|| world.footing(x, y));
    if z < world.water(x, y) {
        return false;
    }
    let mut px = x;
    let mut py = y;
    if world.collide && world.collide_circle(&mut px, &mut py, BODY_RADIUS, z, near) {
        return false;
    }
    if let Some(f) = plane {
        if f.push_walker(&mut px, &mut py, BODY_RADIUS) {
            return false;
        }
    }
    true
}

// Where one steps out of a car: beside the doors, the side `first` (+1 the driver's) before the other, else past an end.
pub(crate) fn exit_spot(world: &World, s: &CarState, first: f64, plane: Option<&Flight>, near: &mut Vec<Obstacle>) -> Option<(f64, f64)> {
    exit_spot_in(world, s, first, plane, &Rooms::new(), near)
}

// The same out of a car that may stand in a house.
fn exit_spot_in(world: &World, s: &CarState, first: f64, plane: Option<&Flight>, rooms: &Rooms, near: &mut Vec<Obstacle>) -> Option<(f64, f64)> {
    let along = [20.0, -35.0, 60.0, -60.0, 0.0];
    let out = HALF_WIDTH + BODY_RADIUS + 8.0;
    for side in 0..2 {
        for k in 0..along.len() {
            let p = world_point(s, along[k], (if side == 0 { out } else { -out }) * first);
            if free_spot(world, plane, p.0, p.1, Some(rooms), near) {
                return Some(p);
            }
        }
    }
    for end in 0..2 {
        let reach = HALF_LENGTH + BODY_RADIUS + 8.0;
        let p = world_point(s, if end == 0 { -reach } else { reach }, 0.0);
        if free_spot(world, plane, p.0, p.1, Some(rooms), near) {
            return Some(p);
        }
    }
    // wedged in: anywhere round it under the open sky
    for ring in 0..4 {
        for k in 0..12 {
            let a = (k as f32) * TWO_PI / 12.0;
            let far = HALF_LENGTH + 20.0 + 30.0 * ring as f64;
            let p = (s.x + (cos(a) as f64) * far, s.y + (sin(a) as f64) * far);
            let z = world.footing(p.0, p.1);
            if free_spot(world, plane, p.0, p.1, Some(rooms), near) && !world.indoors(p.0, p.1, z + 30.0) && !world.inside_building(p.0, p.1, z + 10.0, near) {
                return Some(p);
            }
        }
    }
    None
}

// Adds a standing car to a chunk's batch, in the chunk's coordinates.
fn bake(b: &mut Batch, m: &SkinMesh, c: &Car, ox: f64, oy: f64) {
    let model = model_matrix(&c.state, c.z, c.pitch, c.roll, ox, oy);
    let base = b.positions.len() as u32;
    for i in 0..m.positions.len() {
        let p = m.positions[i] + bone_rest(m.bones[i] as usize);
        b.add_vertex(model.transform_point(p));
    }
    for t in 0..m.colors.len() {
        b.mat = m.mats[t];
        b.add_tri(base + m.indices[t * 3], base + m.indices[t * 3 + 1], base + m.indices[t * 3 + 2], m.colors[t]);
    }
}

fn car_at(world: &World, state: CarState, style: u8, paint: u8, look: u8, parked: i32, left: u32) -> Car {
    let mut rooms = Rooms::new(); // one that was left in a house stands on its floor
    crashing::rooms(world, state.x, state.y, style, &mut rooms);
    let p = ground_pose_in(world, &state, WHEEL_X, WHEEL_Y, Some(&rooms));
    Car { cond: Condition::new(), state: state, style: style, paint: paint, look: look, z: p.0, pitch: p.1, roll: p.2, parked: parked, left: left }
}

// Do the edits still place the car `t` stands for, in the world it was taken in?
fn still_placed(world: &World, t: &Taken) -> bool {
    let e = &world.edits;
    match seeds::seed_index(&e.world) {
        Some(s) => (s as u32) * 2 + (e.organic as u32) == t.tag && placed_numbers(e, t.cx, t.cy).contains(&t.n),
        None => false,
    }
}

// Where the mesh of a look in a paint is kept among the shapes.
fn shape_index(look: u8, paint: u8, far: bool) -> usize {
    ((look as usize) * (PAINTS + 1) + (paint as usize)) * 2 + (far as usize)
}

// And the plain ones: by style and paint, the burnt ones after them.
fn plain_index(style: u8, paint: u8) -> usize {
    if paint == carbody::BURNT {
        ALL_STYLES * PAINTS + (style as usize)
    } else {
        (style as usize) * PAINTS + (paint as usize)
    }
}

impl Cars {
    // For Game::fingerprint.
    pub(crate) fn mix(&self, m: &mut Mix) {
        if let Some(d) = &self.driven {
            m.int(d.style as i64);
            let v = [d.state.x, d.state.y, d.state.angle, d.state.speed, d.state.steer, d.z];
            for i in 0..v.len() {
                m.long(v[i]);
            }
        }
        for g in self.groups.iter() {
            if g.live {
                m.int(g.cx as i64);
                m.int(g.cy as i64);
                for c in g.cars.iter() {
                    m.long(c.state.x);
                    m.long(c.state.y);
                    m.long(c.state.angle);
                }
            }
        }
        m.int(self.taken.len() as i64);
        m.int(self.left.len() as i64);
        // (only where something is harmed: an unharmed world prints as it did)
        if let Some(d) = &self.driven {
            if d.cond.whole < 1.0 {
                m.long(d.cond.whole);
                m.long(d.cond.dead);
                m.long(d.cond.bent[0]);
                m.long(d.cond.bent[1]);
            }
        }
        for l in self.left.iter() {
            if l.cond.whole < 1.0 {
                m.long(l.cond.whole);
                m.long(l.cond.dead);
                m.long(l.cond.bent[0]);
                m.long(l.cond.bent[1]);
            }
        }
        m.real(self.follow_yaw);
    }

    pub fn new() -> Cars {
        let mut meshes: Vec<SkinMesh> = Vec::new();
        for s in 0..ALL_STYLES {
            for p in 0..PAINTS {
                meshes.push(car_mesh(s as u8, p as u8));
            }
        }
        for s in 0..ALL_STYLES {
            let mut m = car_mesh(s as u8, 0);
            carbody::burn(&mut m);
            meshes.push(m);
        }
        let mut groups: Vec<Group> = Vec::new();
        for _i in 0..(RING * RING) {
            groups.push(Group { live: false, cx: 0, cy: 0, parked: Vec::new(), cars: Vec::new(), batch: Batch::new(), far: Batch::new(), stamp: 0, dirty: false, stale: false, mark: 0 });
        }
        Cars {
            shared: false,
            under: 0,
            fleet: 0,
            others: Vec::new(),
            meshes: meshes,
            rich: false,
            shapes: Vec::new(),
            bent: Vec::new(),
            groups: groups,
            taken: Vec::new(),
            from: None,
            clock: Clock::new(),
            left: Vec::new(),
            driven: None,
            tag: 0,
            edits_seen: 0,
            smash: false,
            smashed: Vec::new(),
            brushed: Vec::new(),
            met: Vec::new(),
            jolted: 0.0,
            stuck: 0.0,
            struck: Vec::new(),
            hurt: 0.0,
            dies: Vec::new(),
            ripe: Vec::new(),
            shock: 0.0,
            shock_for: 0.0,
            shake: 0.0,
            shake_size: 0.0,
            crafted: Vec::new(),
            rooms: Rooms::new(),
            indoors: false,
            stamps: 0,
            next_left: 0,
            off: [0.0, 0.0, 0.0],
            follow_yaw: 0.0,
            look_yaw: 0.0,
            freed: false,
            look_pitch: 0.0,
            idle: 0.0,
            cam_yaw: 0.0,
            cam_pitch: 0.0,
            unseen: 1.0,
            seen: 1.0,
            snow: 0.0,
            scratch: Vec::new(),
        }
    }

    fn slot(cx: i32, cy: i32) -> usize {
        let a = ((cx % RING) + RING) % RING;
        let b = ((cy % RING) + RING) % RING;
        (b * RING + a) as usize
    }

    fn group_at(&self, cx: i32, cy: i32) -> Option<usize> {
        let i = Cars::slot(cx, cy);
        let g = &self.groups[i];
        if g.live && g.cx == cx && g.cy == cy {
            return Some(i);
        }
        None
    }

    // Every car stands where it is parked again, as nobody had ever driven one.
    pub fn start_over(&mut self) {
        self.taken.clear();
        self.left.clear();
        for i in 0..self.groups.len() {
            self.groups[i].live = false;
        }
    }

    // Another seed or town layout is another world: its chunks and their cars start over.
    fn retag(&mut self, world: &World) {
        if self.rich != world.is_rich() {
            self.rich = world.is_rich();
            for i in 0..self.groups.len() {
                self.groups[i].live = false;
            }
        }
        // other edits: the cars of the touched chunks are worked out again. A generated one keeps its number, and so does a placed one
        // while its line is there; one the player took whose line is gone is forgotten, so that placing it again shows it.
        if world.edits_stamp != self.edits_seen {
            let mut kept = 0;
            for i in 0..self.taken.len() {
                let n = self.taken[i].n;
                if n < MAX_PER_CHUNK as i32 || n >= STATION_N || still_placed(world, &self.taken[i]) {
                    self.taken[kept] = self.taken[i];
                    kept += 1;
                }
            }
            self.taken.truncate(kept);
            for i in 0..self.groups.len() {
                let x = (self.groups[i].cx as f64) * 1000.0;
                let y = (self.groups[i].cy as f64) * 1000.0;
                if self.groups[i].live && world.touched(self.edits_seen, [x, y, x + 1000.0, y + 1000.0]) {
                    self.groups[i].stale = true;
                }
            }
            self.edits_seen = world.edits_stamp;
        }
        let tag = (world.seed_idx as u32) * 2 + (world.organic as u32);
        if tag != self.tag {
            self.tag = tag;
            for i in 0..self.groups.len() {
                self.groups[i].live = false;
            }
        }
    }

    // The cars the player left where a house now rises go beside it (their chunks' cars are worked out again: the edits touched them).
    pub fn make_way(&mut self, world: &mut World, raised: &Raised) {
        let tag = (world.seed_idx as u32) * 2 + (world.organic as u32);
        let round = (HALF_LENGTH * HALF_LENGTH + HALF_WIDTH * HALF_WIDTH).sqrt();
        for i in 0..self.left.len() {
            let (x, y) = (self.left[i].state.x, self.left[i].state.y);
            if self.left[i].tag != tag {
                continue;
            }
            if let Some(h) = raised.over(world, x, y, round) {
                let (bx, by) = housechange::beside(&h, x, y, round);
                self.left[i].state.x = bx;
                self.left[i].state.y = by;
            }
        }
    }

    // The mesh of a car of the richer look is made if it is not there yet (its far one too).
    fn ensure(&mut self, look: u8, paint: u8) {
        while self.shapes.len() < carbody::LOOKS * (PAINTS + 1) * 2 {
            self.shapes.push(SkinMesh::new());
        }
        for far in [false, true] {
            let i = shape_index(look, paint, far);
            if self.shapes[i].indices.len() == 0 {
                self.shapes[i] = carbody::car_mesh(look, paint, far);
            }
        }
    }

    // And so is that of one with bent ends.
    fn ensure_dress(&mut self, d: Dress) {
        self.ensure(d.look, d.paint);
        if d.bent == 0 || self.bent.iter().any(|b| b.0 == d) {
            return;
        }
        for far in [false, true] {
            let mut m = carbody::car_mesh(d.look, d.paint, far);
            cardents::crumple(&mut m, 1.0, d.bent % 3);
            cardents::crumple(&mut m, -1.0, d.bent / 3);
            self.bent.push((d, far, m));
        }
    }

    // The number of its mesh (`mesh`).
    fn dress_index(&self, d: Dress, far: bool) -> usize {
        match self.bent.iter().position(|b| b.0 == d && b.1 == far) {
            Some(i) => self.shapes.len() + i,
            None => shape_index(d.look, d.paint, far),
        }
    }

    // The car a line of an edit file would place, on the ground as it is loaded, into a batch in the coordinates of its chunk: the
    // triangles the chunk's group gets when the line is added. False while the chunks round it are not there.
    pub fn ghost(&mut self, world: &World, p: &Place, b: &mut Batch) -> bool {
        let cx = (p.x / 1000.0).floor() as i32;
        let cy = (p.y / 1000.0).floor() as i32;
        if !Cars::ready(world, cx, cy) {
            return false;
        }
        let q = placed_car(p, -1);
        let c = car_at(world, CarState::at(q.x, q.y, q.angle), q.style, q.paint, q.look, q.n, 0);
        let ox = (cx as f64) * 1000.0;
        let oy = (cy as f64) * 1000.0;
        if world.is_rich() {
            self.ensure(c.look, c.paint);
            bake(b, &self.shapes[shape_index(c.look, c.paint, false)], &c, ox, oy);
        } else {
            bake(b, &self.meshes[(c.style as usize) * PAINTS + (c.paint as usize)], &c, ox, oy);
        }
        true
    }

    // Has the player taken the parked car `n` of chunk (cx, cy) in the world as it is?
    pub fn took(&self, world: &World, cx: i32, cy: i32, n: i32) -> bool {
        let tag = (world.seed_idx as u32) * 2 + (world.organic as u32);
        for t in self.taken.iter() {
            if t.tag == tag && t.cx == cx && t.cy == cy && t.n == n {
                return true;
            }
        }
        false
    }

    fn is_taken(&self, cx: i32, cy: i32, n: i32) -> bool {
        for t in self.taken.iter() {
            if t.tag == self.tag && t.cx == cx && t.cy == cy && t.n == n {
                return true;
            }
        }
        false
    }

    // The cars standing in the chunk of group i, their triangles and nothing else: the parked ones not taken and the ones left here.
    fn rebuild(&mut self, i: usize, world: &World) {
        let cx = self.groups[i].cx;
        let cy = self.groups[i].cy;
        let mut cars: Vec<Car> = Vec::new();
        for k in 0..self.groups[i].parked.len() {
            let p = self.groups[i].parked[k];
            if !self.is_taken(cx, cy, p.n) {
                cars.push(car_at(world, CarState::at(p.x, p.y, p.angle), p.style, p.paint, p.look, p.n, 0));
            }
        }
        for l in self.left.iter() {
            if l.tag == self.tag && (l.state.x / 1000.0).floor() as i32 == cx && (l.state.y / 1000.0).floor() as i32 == cy {
                cars.push(Car { cond: l.cond, ..car_at(world, l.state, l.style, l.paint, l.look, -1, l.id) });
            }
        }
        self.bake_group(i, cars);
    }

    // The standing cars of group i are these: their triangles.
    fn bake_group(&mut self, i: usize, cars: Vec<Car>) {
        let ox = (self.groups[i].cx as f64) * 1000.0;
        let oy = (self.groups[i].cy as f64) * 1000.0;
        let mut b = Batch::new();
        let mut far = Batch::new();
        for k in 0..cars.len() {
            let c = cars[k];
            let d = shown(c.cond, c.look, c.paint);
            if self.rich {
                self.ensure_dress(d);
                bake(&mut b, self.mesh(self.dress_index(d, false)), &c, ox, oy);
                bake(&mut far, self.mesh(self.dress_index(d, true)), &c, ox, oy);
            } else {
                bake(&mut b, &self.meshes[plain_index(c.style, d.paint)], &c, ox, oy);
            }
        }
        b.finish();
        far.finish();
        self.stamps = self.stamps.wrapping_add(1);
        let g = &mut self.groups[i];
        g.cars = cars;
        g.batch = b;
        g.far = far;
        g.stamp = self.stamps;
        g.dirty = true;
    }

    // The cars standing in the chunk of group i in a shared world: what the server has there (World::fleet_in). A chunk that is not there
    // any more is asked again when it is.
    fn ask(&mut self, i: usize, world: &mut World) {
        let (cx, cy) = (self.groups[i].cx, self.groups[i].cy);
        if !Cars::ready(world, cx, cy) {
            self.groups[i].live = false;
            return;
        }
        let mut standing: Vec<Standing> = Vec::new();
        world.fleet_in(cx, cy, &mut standing);
        let mut cars: Vec<Car> = Vec::new();
        for s in standing.iter() {
            let t = &s.stand;
            if t.home.kind == CAR && drawn_as(&[t.style, t.look, t.paint]) {
                let state = CarState::at(f64::from_bits(t.x), f64::from_bits(t.y), f64::from_bits(t.angle));
                cars.push(car_at(world, state, t.style, t.paint, t.look, -1, s.id));
            }
        }
        self.groups[i].mark = world.fleet_mark(cx, cy);
        self.bake_group(i, cars);
    }

    // When the server's records have changed, the chunks that they reach are asked again, at once: a car that is driven off is gone from
    // its place in the frame in which it is drawn rolling.
    fn follow(&mut self, world: &mut World) {
        if world.fleet_version() == self.fleet {
            return;
        }
        self.fleet = world.fleet_version();
        for i in 0..self.groups.len() {
            if self.groups[i].live && world.fleet_mark(self.groups[i].cx, self.groups[i].cy) != self.groups[i].mark {
                self.ask(i, world);
            }
        }
    }

    // Puts group i's cars into its chunk's obstacle list where they are not there (a chunk built again has lost them).
    fn sync(&mut self, i: usize, world: &mut World) {
        if self.shared {
            return;
        }
        let g = &mut self.groups[i];
        if !g.live || (!g.dirty && g.cars.len() == 0) {
            return;
        }
        let w = match world.get(g.cx, g.cy) {
            Some(w) => w,
            None => return,
        };
        let obs = &mut world.slots[w].obs;
        // (bikes.rs keeps its bicycles before them)
        let there = obs.iter().rev().find(|o| o.kind != KIND_BIKE).map_or(false, |o| o.kind == KIND_CAR);
        if there && !g.dirty {
            return;
        }
        let mut keep = 0;
        for k in 0..obs.len() {
            if obs[k].kind != KIND_CAR {
                obs[keep] = obs[k];
                keep += 1;
            }
        }
        obs.truncate(keep);
        for c in g.cars.iter() {
            let mut o = car_obstacle(&c.state, c.z, roof_top(c.style));
            if c.cond.shell() {
                o.size = 0.5; // (taken apart it gives half: survive_break.rs)
            }
            obs.push(o);
        }
        g.dirty = false;
    }

    // The ground of a chunk and of those round it is there (a car near the chunk's edge stands on the next one too).
    pub(crate) fn ready(world: &World, cx: i32, cy: i32) -> bool {
        match world.get(cx, cy) {
            Some(i) => {
                if !world.slots[i].detail {
                    return false;
                }
            }
            None => return false,
        }
        for dy in -1..2 {
            for dx in -1..2 {
                if !world.has(cx + dx, cy + dy) {
                    return false;
                }
            }
        }
        true
    }

    fn fill(&mut self, world: &mut World, cx: i32, cy: i32) {
        let i = Cars::slot(cx, cy);
        if self.shared {
            let g = &mut self.groups[i];
            g.live = true;
            g.stale = false;
            g.cx = cx;
            g.cy = cy;
            self.ask(i, world);
            return;
        }
        let seed = world.seed;
        let ctx = Ctx::new(&seed, &mut world.cache, cx, cy);
        {
            let g = &mut self.groups[i];
            g.live = true;
            g.stale = false;
            g.cx = cx;
            g.cy = cy;
            parked_cars(&ctx, &mut g.parked);
        }
        self.rebuild(i, world);
    }

    // Beside the driver's door of the parked car nearest to (x, y), and the heading that faces it: within `reach` chunks, or None.
    pub fn nearest_door(world: &mut World, x: f64, y: f64, reach: i32) -> Option<(f64, f64, f32)> {
        let seed = world.seed;
        let ccx = (x / 1000.0).floor() as i32;
        let ccy = (y / 1000.0).floor() as i32;
        let mut parked: Vec<Parked> = Vec::new();
        let mut best = 1.0e30;
        let mut found: Option<(f64, f64, f32)> = None;
        for cy in (ccy - reach)..(ccy + reach + 1) {
            for cx in (ccx - reach)..(ccx + reach + 1) {
                let ctx = Ctx::new(&seed, &mut world.cache, cx, cy);
                parked_cars(&ctx, &mut parked);
                for p in &parked {
                    let d = (p.x - x) * (p.x - x) + (p.y - y) * (p.y - y);
                    if d < best {
                        best = d;
                        let door = world_point(&CarState::at(p.x, p.y, p.angle), DOOR_X, DOOR_Y);
                        found = Some((door.0, door.1, atan2((door.0 - p.x) as f32, (door.1 - p.y) as f32)));
                    }
                }
            }
        }
        found
    }

    // Once a frame, after the world has streamed: the nearest chunks without their cars, or with stale ones, get them, a few at a time.
    pub fn stream(&mut self, world: &mut World, ccx: i32, ccy: i32) {
        self.retag(world);
        if self.shared {
            self.follow(world);
        }
        let rad = CAR_RADIUS.min(world.radius - 1);
        let mut filled = 0;
        for ring in 0..(rad + 1) {
            for dy in -ring..(ring + 1) {
                for dx in -ring..(ring + 1) {
                    if filled >= FILL_PER_FRAME || (dx.abs() != ring && dy.abs() != ring) {
                        continue;
                    }
                    let want = match self.group_at(ccx + dx, ccy + dy) {
                        Some(i) => self.groups[i].stale,
                        None => true,
                    };
                    if want && Cars::ready(world, ccx + dx, ccy + dy) {
                        self.fill(world, ccx + dx, ccy + dy);
                        filled += 1;
                    }
                }
            }
        }
        for i in 0..self.groups.len() {
            // a stale group out here would not be worked out again: it starts over when the camera comes to it
            if self.groups[i].stale && ((self.groups[i].cx - ccx).abs() > rad || (self.groups[i].cy - ccy).abs() > rad) {
                self.groups[i].live = false;
                self.groups[i].stale = false;
            }
            self.sync(i, world);
        }
    }

    // ---------------------------------------------------------------- getting in and out

    pub fn driving(&self) -> bool {
        self.driven.is_some()
    }

    // Are the cars of a chunk drawn from here (`group`), for the camera's chunk and the view's radius? Those of the others are afar.rs's.
    pub fn draws(&self, cx: i32, cy: i32, ccx: i32, ccy: i32, radius: i32) -> bool {
        let r = CAR_RADIUS.min(radius);
        (cx - ccx).abs() <= r && (cy - ccy).abs() <= r && self.group_at(cx, cy).is_some()
    }

    // The cars that the player has left: how each stands, and its style, look and paint.
    pub fn left_ones(&self) -> Vec<(CarState, [u8; 3])> {
        self.left.iter().filter(|l| l.tag == self.tag).map(|l| {
            let d = shown(l.cond, l.look, l.paint);
            (l.state, [l.style, d.look, d.paint])
        }).collect()
    }

    // The nearest standing car that F would take from `feet` (x, y, height), not one behind a wall: the distance to its outline, its group and its
    // number there.
    pub fn in_reach(&self, world: &World, feet: [f64; 3]) -> Option<(f64, usize, usize)> {
        let (x, y) = (feet[0], feet[1]);
        let mut best: Option<(f64, usize, usize)> = None;
        let mut bd = 1.0e12;
        let px = (x / 1000.0).floor() as i32;
        let py = (y / 1000.0).floor() as i32;
        for dy in -1..2 {
            for dx in -1..2 {
                let i = match self.group_at(px + dx, py + dy) {
                    Some(i) => i,
                    None => continue,
                };
                for k in 0..self.groups[i].cars.len() {
                    let s = self.groups[i].cars[k].state;
                    let d = match in_reach_of(&s, x, y) {
                        Some(d) if d < bd => d,
                        _ => continue,
                    };
                    // (the wall is looked for on the way to the nearest place of its middle line)
                    let c = world_point(&s, 1.0, 0.0);
                    let (ux, uy) = (c.0 - s.x, c.1 - s.y);
                    let to = ((x - s.x) * ux + (y - s.y) * uy).max(-HALF_LENGTH).min(HALF_LENGTH);
                    let arm = feet[2].max(world.footing(s.x, s.y)) + ARM;
                    if !world.walled([x, y, arm], [s.x + ux * to, s.y + uy * to, arm]) {
                        bd = d;
                        best = Some((d, i, k));
                    }
                }
            }
        }
        best
    }

    // Where the standing car nearest to (x, y) is, of those round here.
    pub fn nearest(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let mut best = 1.0e30;
        let mut found = None;
        for g in self.groups.iter() {
            if !g.live {
                continue;
            }
            for c in g.cars.iter() {
                let d = (c.state.x - x) * (c.state.x - x) + (c.state.y - y) * (c.state.y - y);
                if d < best {
                    best = d;
                    found = Some((c.state.x, c.state.y));
                }
            }
        }
        found
    }

    // Gets into car k of group i. `yaw`, (cx, cy, alt) are the camera as it is, so that the chase camera eases from there.
    pub fn board(&mut self, world: &mut World, i: usize, k: usize, yaw: f32, camera: (f64, f64, f64)) {
        if i >= self.groups.len() || k >= self.groups[i].cars.len() {
            return;
        }
        let c = self.groups[i].cars[k];
        let cond = self.condition(&c);
        if cond.dead >= 0.0 {
            return; // (one that burns or has burnt does not go anywhere)
        }
        if self.rich {
            self.ensure(c.look, c.paint);
        }
        self.from = self.leave_place(i, &c);
        self.shock_for = 0.0;
        self.driven = Some(Driven { state: CarState::at(c.state.x, c.state.y, c.state.angle), style: c.style, paint: c.paint, look: c.look, z: c.z, pitch: c.pitch, roll: c.roll, spin: 0.0, bump: 0.0, braking: false, train: Drivetrain::new(rules_of(c.style)), cond: cond });
        self.dress();
        self.rebuild(i, world);
        self.sync(i, world);
        self.off = [camera.0 - c.state.x, camera.1 - c.state.y, camera.2 - (c.z + CAM_UP)];
        self.follow_yaw = yaw;
        self.look_yaw = 0.0;
        self.look_pitch = 0.0;
        self.idle = LOOK_HOLD;
        self.cam_yaw = yaw;
        self.cam_pitch = CAM_PITCH;
        self.unseen = 1.0;
        self.seen = 1.0;
    }

    // Where the driver steps out: the driver's side first.
    fn exit_point(&mut self, world: &World, plane: Option<&Flight>) -> Option<(f64, f64)> {
        let s = match &self.driven {
            Some(d) => d.state,
            None => return None,
        };
        exit_spot_in(world, &s, 1.0, plane, &self.rooms, &mut self.scratch)
    }

    // The car that stands at (x, y) has been taken apart (survive_break.rs): it is gone from there. False if there is none.
    pub fn scrap(&mut self, world: &mut World, x: f64, y: f64) -> bool {
        let i = match self.group_at((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
            Some(i) => i,
            None => return false,
        };
        for k in 0..self.groups[i].cars.len() {
            let c = self.groups[i].cars[k];
            if (c.state.x - x).abs() > 0.01 || (c.state.y - y).abs() > 0.01 {
                continue;
            }
            self.leave_place(i, &c);
            self.rebuild(i, world);
            self.sync(i, world);
            return true;
        }
        false
    }

    // A standing car of group i stands there no more. The answer: the parked one that it is.
    fn leave_place(&mut self, i: usize, c: &Car) -> Option<Taken> {
        if c.parked >= 0 {
            let t = Taken { tag: self.tag, cx: self.groups[i].cx, cy: self.groups[i].cy, n: c.parked, at: (c.state.x, c.state.y) };
            self.taken.push(t);
            return Some(t);
        }
        for n in 0..self.left.len() {
            if self.left[n].id == c.left {
                return self.left.swap_remove(n).home;
            }
        }
        None
    }

    // Once a frame in the game for one, the player at (px, py): a car that was left somewhere is parked where it was at first again, by homing.rs.
    pub fn go_home(&mut self, world: &mut World, dt: f32, px: f64, py: f64) {
        if self.shared {
            return;
        }
        // a car that was left burning burns out
        let mut shells: Vec<(i32, i32)> = Vec::new();
        for n in 0..self.left.len() {
            let comes = self.left[n].cond.age(dt as f64);
            if comes == Comes::Nothing {
                continue;
            }
            let l = self.left[n];
            let (cx, cy) = ((l.state.x / 1000.0).floor() as i32, (l.state.y / 1000.0).floor() as i32);
            if comes == Comes::BurntOut {
                shells.push((cx, cy));
            } else if let (true, Some(i)) = (l.tag == self.tag, self.group_at(cx, cy)) {
                // (out of everybody's sight it only burns out)
                if let Some(c) = self.groups[i].cars.iter().find(|c| c.left == l.id) {
                    self.ripe.push(Ripe { at: [l.state.x, l.state.y, c.z], by: l.cond.by, driven: false });
                }
            }
        }
        for (cx, cy) in shells {
            if let Some(i) = self.group_at(cx, cy) {
                self.rebuild(i, world);
                self.sync(i, world);
            }
        }
        if !self.clock.tick(dt) {
            return;
        }
        let mut n = 0;
        while n < self.left.len() {
            let l = self.left[n];
            let h = match l.home {
                Some(h) if l.tag == self.tag && h.tag == l.tag && self.clock.is_due(l.since) => h,
                _ => {
                    n += 1;
                    continue;
                }
            };
            let at = (l.state.x, l.state.y);
            let away = homing::apart(at, (px, py), homing::CLEAR) && homing::apart(h.at, (px, py), homing::CLEAR);
            // (and nobody has left another one there)
            if !away || self.left.iter().any(|o| o.tag == l.tag && o.id != l.id && !homing::apart((o.state.x, o.state.y), h.at, 2.0 * HALF_LENGTH)) {
                n += 1;
                continue;
            }
            self.left.remove(n);
            self.taken.retain(|t| !(t.tag == h.tag && t.cx == h.cx && t.cy == h.cy && t.n == h.n));
            for (cx, cy) in [((at.0 / 1000.0).floor() as i32, (at.1 / 1000.0).floor() as i32), (h.cx, h.cy)] {
                if let Some(i) = self.group_at(cx, cy) {
                    self.rebuild(i, world);
                    self.sync(i, world);
                }
            }
        }
    }

    // The car stays where it is from now on.
    pub fn abandon(&mut self, world: &mut World) {
        let d = match self.driven {
            Some(d) => d,
            None => return,
        };
        self.next_left = self.next_left.wrapping_add(1);
        let state = CarState::at(d.state.x, d.state.y, d.state.angle);
        self.left.push(LeftCar { tag: self.tag, id: self.next_left, state: state, style: d.style, paint: d.paint, look: d.look, home: self.from.take(), since: self.clock.now, cond: d.cond });
        self.driven = None;
        if let Some(i) = self.group_at((state.x / 1000.0).floor() as i32, (state.y / 1000.0).floor() as i32) {
            self.rebuild(i, world);
            self.sync(i, world);
        }
    }

    // F in the car: gets out once it is slow and there is room. Returns where the figure stands and the camera's heading.
    pub fn leave(&mut self, world: &mut World, plane: Option<&Flight>) -> Option<(f64, f64, f32)> {
        let slow = match &self.driven {
            Some(d) => d.state.speed.abs() < EXIT_SPEED,
            None => false,
        };
        if !slow {
            return None;
        }
        let p = match self.exit_point(world, plane) {
            Some(p) => p,
            None => return None,
        };
        self.abandon(world);
        Some((p.0, p.1, self.cam_yaw))
    }

    // ---------------------------------------------------------------- driving

    // Puts the player into a car at a place (the checks of carcheck and the console's `car` command).
    pub fn put_driven(&mut self, world: &World, x: f64, y: f64, angle: f64, style: u8, paint: u8) {
        let look = carbody::look_for_style(style);
        self.put_driven_look(world, x, y, angle, style, look, paint);
    }

    pub fn put_driven_look(&mut self, world: &World, x: f64, y: f64, angle: f64, style: u8, look: u8, paint: u8) {
        let state = CarState::at(x, y, angle);
        self.retag(world);
        if self.rich {
            self.ensure(look, paint);
        }
        let c = car_at(world, state, style, paint, look, -1, 0);
        self.from = None;
        self.shock_for = 0.0;
        self.driven = Some(Driven { state: state, style: style, paint: paint, look: look, z: c.z, pitch: c.pitch, roll: c.roll, spin: 0.0, bump: 0.0, braking: false, train: Drivetrain::new(rules_of(style)), cond: Condition::new() });
        self.off = [0.0, 0.0, 0.0];
        self.follow_yaw = atan2(-(cos(angle as f32)), -(sin(angle as f32)));
        self.look_yaw = 0.0;
        self.look_pitch = 0.0;
        self.idle = LOOK_HOLD;
    }

    // What the car would run into in this frame and can go through is knocked down, and takes some of its speed.
    fn go_through(&mut self, world: &mut World, car: &mut CarState, style: u8, throttle: f64, dt: f32) {
        self.smashed.clear();
        self.brushed.clear();
        self.jolted = 0.0;
        if self.smash {
            // (they cost it a little speed, and nothing of its condition)
            let ahead = world_point(car, car.speed * (dt as f64), 0.0);
            self.brushed = world.car_flattens(&CarState { x: ahead.0, y: ahead.1, ..*car });
            for b in self.brushed.iter() {
                car.speed *= b.keeps();
            }
        }
        let push = self.stuck > PUSHES;
        if !self.smash || (car.speed.abs() < cardrive::SMASH_FROM && !push) {
            return;
        }
        // at speed what is right ahead; a car that only leans on something, what is at that end
        let far = if push {
            if throttle > 0.0 { 10.0 } else { -10.0 }
        } else {
            car.speed * (dt as f64) * 1.5 + if car.speed > 0.0 { 4.0 } else { -4.0 }
        };
        let ahead = world_point(car, far, 0.0);
        let next = CarState { x: ahead.0, y: ahead.1, angle: car.angle, speed: car.speed, steer: car.steer };
        world.obstacles_near(next.x, next.y, 160.0, &mut self.scratch);
        let mut trees: Vec<Obstacle> = Vec::new();
        let mut loose: Vec<usize> = Vec::new();
        for o in self.scratch.iter() {
            if o.kind == KIND_LOG && cardrive::hits_obstacle(&next, o) && !loose.contains(&(o.own_cx as usize)) {
                loose.push(o.own_cx as usize);
            }
        }
        let at = in_the_way(&next, push || car.speed.abs() > cardrive::LAMP_FROM, &self.scratch, &mut self.smashed, &mut trees);
        if !at.is_empty() {
            let back = if car.speed.abs() > 1.0 { car.speed < 0.0 } else { throttle < 0.0 };
            let on = if back { -1.0 } else { 1.0 };
            for t in self.smashed.iter() {
                world.thrown(&t.o, cos(car.angle as f32) as f64 * on, sin(car.angle as f32) as f64 * on);
            }
            if world.break_things(&at) {
                // (steel is felt, planks and leaves are not)
                if car.speed.abs() > cardrive::SMASH_FROM && self.smashed.iter().any(|t| cardrive::is_mesh(&t.o) || cardrive::is_sign(&t.o)) {
                    self.shake = SHAKES;
                    self.shake_size = ((car.speed.abs() / 900.0) as f32).max(0.3).min(0.7);
                }
                for _k in 0..at.len() {
                    car.speed *= cardrive::SMASH_KEEPS;
                }
            } else {
                self.smashed.clear();
            }
        }
        let back = if car.speed.abs() > 1.0 { car.speed < 0.0 } else { throttle < 0.0 };
        let (c, s) = (cos(car.angle as f32) as f64, sin(car.angle as f32) as f64);
        let (hx, hy) = if back { (-c, -s) } else { (c, s) };
        let weight = crash::weight(style);
        let fast = car.speed.abs();
        // (each log once in a frame, the last in the list first: the numbers of the others stay)
        loose.sort();
        for i in loose.iter().rev() {
            let speed = car.speed.abs().max(PUSHED);
            if let Some(mass) = world.shove_log(*i, (next.x + hx * HALF_LENGTH, next.y + hy * HALF_LENGTH), (hx, hy), speed) {
                car.speed *= timber::keeps(weight, mass);
            }
        }
        for o in trees {
            if let Some(keeps) = fell(world, &o, (car.x, car.y), (hx, hy), car.speed.abs(), weight, &mut self.smashed) {
                car.speed *= keeps;
            }
        }
        let lost = fast - car.speed.abs();
        if at.is_empty() && lost > 0.0 {
            // (fences and the like have their own price: crash::STREET)
            self.jolted = crash::loss(style, fast, car.speed.abs());
            self.shake = SHAKES;
            self.shake_size = ((lost * cardrive::KMH_PER_SPEED) as f32 / 14.0).max(0.25).min(1.3);
        }
    }

    // What the car loses, and its driver, by what it went through in this step and by stopping or slowing so fast (`collided`).
    fn collide(&mut self, world: &mut World, d: &mut Driven, before: &CarState, collided: bool, dt: f64) {
        let mut part = crash::STREET * (self.smashed.len() as f64) + self.jolted;
        let v = before.speed.abs();
        let after = if before.speed * d.state.speed <= 0.0 { 0.0 } else { d.state.speed.abs() };
        let end = if before.speed < 0.0 { -1.0 } else { 1.0 };
        let reach = v * dt + 6.0;
        let front = world_point(before, end * (HALF_LENGTH + reach), 0.0);
        self.shock_for -= dt;
        if self.shock_for <= 0.0 {
            self.shock = 0.0;
        }
        // (nothing comes of running into a thing slowly, nor of running into a lake's edge, which is no thing)
        if collided && (v >= crash::FROM || self.shock > 0.0) && world.footing(front.0, front.1) >= world.water(front.0, front.1) {
            part += crash::loss(d.style, v, after);
            let lost = self.shock + (v - after) * cardrive::KMH_PER_SPEED;
            self.hurt = crash::driver(lost) - crash::driver(self.shock);
            self.shock = lost;
            self.shock_for = SHOCK_LASTS;
            if self.hurt > 0.0 {
                self.shake = SHAKES;
                self.shake_size = (self.hurt as f32 / 30.0 + 0.4).min(1.5);
            }
            // the standing cars it has run into take the same
            let on = world_point(before, end * reach, 0.0);
            let probe = CarState::at(on.0, on.1, before.angle);
            let mut hit: Vec<(f64, f64, u8, f64)> = Vec::new();
            for g in self.groups.iter() {
                for c in g.cars.iter() {
                    let (ux, uy) = (cos(c.state.angle as f32) as f64, sin(c.state.angle as f32) as f64);
                    if g.live && cardrive::hits_box(&probe, c.state.x, c.state.y, ux, uy, HALF_LENGTH, HALF_WIDTH) {
                        // (met broadside it bends at neither end)
                        let along = (front.0 - c.state.x) * ux + (front.1 - c.state.y) * uy;
                        hit.push((c.state.x, c.state.y, c.style, if along.abs() > AT_ITS_END { along.signum() } else { 0.0 }));
                    }
                }
            }
            if v >= crash::FROM {
                world.obstacles_near(on.0, on.1, 160.0, &mut self.scratch);
                for o in self.scratch.iter() {
                    if (o.kind == KIND_STAND || o.kind == KIND_FENCE) && !o.prop && hits_obstacle(&probe, o) {
                        self.met.push(*o);
                    }
                }
            }
            for (x, y, style, at) in hit {
                self.harm_end(world, x, y, crash::loss(style, v, after), at, DRIVER);
            }
        }
        if d.cond.knocked(part, end, DRIVER) {
            self.dies.push((d.state.x, d.state.y, d.z, true));
        }
    }

    // The mesh the driven one is drawn with as it is now: dented or burnt out it is another.
    fn dress(&mut self) {
        if let Some(d) = self.driven {
            if self.rich {
                self.ensure_dress(shown(d.cond, d.look, d.paint));
            }
        }
    }

    // What a standing car has been through.
    fn condition(&self, c: &Car) -> Condition {
        self.left.iter().find(|l| c.left != 0 && l.id == c.left).map_or(c.cond, |l| l.cond)
    }

    // The standing car at (x, y) loses `part` of its condition (it was shot): from then on it is one that was left there, and goes home when
    // its time comes, if it was a parked one.
    pub fn harm_at(&mut self, world: &mut World, x: f64, y: f64, part: f64) -> bool {
        self.harm_end(world, x, y, part, 0.0, DRIVER)
    }

    // The standing car at (x, y) stood near something that went up: `part` of a common one's condition.
    pub fn blast_at(&mut self, world: &mut World, x: f64, y: f64, part: f64, by: u32) -> bool {
        let style = match self.group_at((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
            Some(i) => self.groups[i].cars.iter().find(|c| (c.state.x - x).abs() <= 0.01 && (c.state.y - y).abs() <= 0.01).map(|c| c.style),
            None => None,
        };
        match style {
            Some(style) => self.harm_end(world, x, y, part / crash::stout(style), 0.0, by),
            None => false,
        }
    }

    // And the driven one.
    pub fn blast_driven(&mut self, part: f64, by: u32) {
        if !self.smash || self.shared || part <= 0.0 {
            return;
        }
        if let Some(d) = &mut self.driven {
            if d.cond.take(part / crash::stout(d.style), by) {
                self.dies.push((d.state.x, d.state.y, d.z, true));
            }
        }
        self.dress();
    }

    // This one has gone up, the driven one or one that was left (Cars::ripe).
    pub fn goes_up(&mut self, world: &mut World, r: &Ripe) {
        if r.driven {
            if let Some(d) = &mut self.driven {
                d.cond.gone_up();
            }
            self.dress();
            return;
        }
        for l in self.left.iter_mut() {
            if l.tag == self.tag && l.state.x == r.at[0] && l.state.y == r.at[1] {
                l.cond.gone_up();
            }
        }
        if let Some(i) = self.group_at((r.at[0] / 1000.0).floor() as i32, (r.at[1] / 1000.0).floor() as i32) {
            self.rebuild(i, world);
            self.sync(i, world);
        }
    }

    // The standing car at (x, y) is beaten by hand and loses `part`. What is left of it, 1 to 0; None: there is none that this harms (one that burns,
    // or a shell). At 0 it is not set alight: whoever beats it takes it apart (survive_break.rs).
    pub fn beat(&mut self, world: &mut World, x: f64, y: f64, part: f64) -> Option<f64> {
        let left = self.whole_at(x, y)?;
        if !self.smash || self.shared || left <= 0.0 {
            return None;
        }
        if left - part <= 1.0e-6 {
            return Some(0.0);
        }
        self.harm_end(world, x, y, part, 0.0, DRIVER);
        Some(left - part)
    }

    // What is left of the standing car at (x, y).
    pub fn whole_at(&self, x: f64, y: f64) -> Option<f64> {
        let i = self.group_at((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32)?;
        let c = self.groups[i].cars.iter().find(|c| (c.state.x - x).abs() <= 0.01 && (c.state.y - y).abs() <= 0.01)?;
        Some(self.condition(c).whole)
    }

    // The same by something that ran into its front (`end` 1), its tail (-1) or its side (0).
    fn harm_end(&mut self, world: &mut World, x: f64, y: f64, part: f64, end: f64, by: u32) -> bool {
        if !self.smash || self.shared || part <= 0.0 {
            return false;
        }
        let i = match self.group_at((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
            Some(i) => i,
            None => return false,
        };
        for k in 0..self.groups[i].cars.len() {
            let c = self.groups[i].cars[k];
            if (c.state.x - x).abs() > 0.01 || (c.state.y - y).abs() > 0.01 {
                continue;
            }
            let mut cond = self.condition(&c);
            if cond.whole <= 0.0 {
                return false;
            }
            if cond.knocked(part, end, by) {
                self.dies.push((x, y, c.z, false));
            }
            let home = self.leave_place(i, &c);
            self.next_left = self.next_left.wrapping_add(1);
            self.left.push(LeftCar { tag: self.tag, id: self.next_left, state: c.state, style: c.style, paint: c.paint, look: c.look, home: home, since: self.clock.now, cond: cond });
            self.rebuild(i, world);
            self.sync(i, world);
            return true;
        }
        false
    }

    // The driven car loses `part` of its condition (zombies that it runs into).
    pub fn harm_driven(&mut self, part: f64) {
        if !self.smash || self.shared {
            return;
        }
        if let Some(d) = &mut self.driven {
            if d.cond.knocked(part, if d.state.speed < 0.0 { -1.0 } else { 1.0 }, DRIVER) {
                self.dies.push((d.state.x, d.state.y, d.z, true));
            }
        }
        self.dress();
    }

    // The picture's knock from a collision, (up, clockwise) in radians, as Fight::jolt: nothing aims by it.
    pub fn jolt(&self) -> (f32, f32) {
        if self.shake <= 0.0 || self.driven.is_none() {
            return (0.0, 0.0);
        }
        let left = self.shake / SHAKES;
        let e = left * left * cos((SHAKES - self.shake) * 48.0) * self.shake_size;
        (-0.014 * e, -0.02 * e)
    }

    // Every car that is not whole, within `far` of (x, y), the nearest first.
    pub fn harmed(&self, x: f64, y: f64, far: f64) -> Vec<HarmedCar> {
        let mut out: Vec<HarmedCar> = Vec::new();
        if let Some(d) = &self.driven {
            if d.cond.whole < 1.0 {
                out.push(HarmedCar { x: d.state.x, y: d.state.y, z: d.z, angle: d.state.angle, speed: d.state.speed, style: d.style, driven: true, whole: d.cond.whole, dead: d.cond.dead, id: 0 });
            }
        }
        for l in self.left.iter() {
            if l.cond.whole < 1.0 && l.tag == self.tag {
                let z = match self.group_at((l.state.x / 1000.0).floor() as i32, (l.state.y / 1000.0).floor() as i32) {
                    Some(i) => self.groups[i].cars.iter().find(|c| c.left == l.id).map(|c| c.z),
                    None => None,
                };
                if let Some(z) = z {
                    out.push(HarmedCar { x: l.state.x, y: l.state.y, z: z, angle: l.state.angle, speed: 0.0, style: l.style, driven: false, whole: l.cond.whole, dead: l.cond.dead, id: l.id });
                }
            }
        }
        out.retain(|h| (h.x - x) * (h.x - x) + (h.y - y) * (h.y - y) <= far * far);
        let d2 = |h: &HarmedCar| (h.x - x) * (h.x - x) + (h.y - y) * (h.y - y);
        let mut i = 1;
        while i < out.len() {
            let mut j = i;
            while j > 0 && d2(&out[j]) < d2(&out[j - 1]) {
                out.swap(j, j - 1);
                j -= 1;
            }
            i += 1;
        }
        out
    }

    // For checks and the console: the car at (x, y), driven or standing, is this much whole, its engine dead for `dead` seconds if at all;
    // what it has lost it lost by running into things, most of it with its front.
    pub fn set_whole(&mut self, world: &mut World, x: f64, y: f64, whole: f64, dead: f64) -> bool {
        let lost = 1.0 - whole.clamp(0.0, 1.0);
        let cond = Condition { whole: 1.0 - lost, dead: if whole <= 0.0 { dead.max(0.0) } else { -1.0 }, bent: [lost * 0.8, lost * 0.2], by: 0 };
        if let Some(d) = &mut self.driven {
            if (d.state.x - x).abs() <= 0.01 && (d.state.y - y).abs() <= 0.01 {
                d.cond = cond;
                self.dress();
                return true;
            }
        }
        // (a scratch makes it one that was left there; then its condition is written)
        if !self.harm_at(world, x, y, 1.0e-9) {
            return false;
        }
        let id = self.next_left;
        for l in self.left.iter_mut() {
            if l.id == id {
                l.cond = cond;
            }
        }
        if let Some(i) = self.group_at((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
            self.rebuild(i, world);
            self.sync(i, world);
        }
        true
    }

    // What the standing car k of group i has been through.
    pub fn condition_of(&self, i: usize, k: usize) -> Condition {
        self.groups.get(i).and_then(|g| g.cars.get(k)).map_or(Condition::new(), |c| self.condition(c))
    }

    // A car in survival is never lost for good: when the pedals have done nothing for a while it is put on the nearest free ground.
    fn work_free(&mut self, world: &World, plane: Option<&Flight>, car: &mut CarState, before: &CarState, throttle: f64, dt: f32) {
        let gone = (car.x - before.x).abs() + (car.y - before.y).abs();
        if !self.smash || throttle == 0.0 || gone > STILL * (dt as f64) {
            self.stuck = 0.0;
            return;
        }
        // in or beside a house with holes it is wedged only if it can go neither ahead nor back: a wall before it can be backed out of
        if !self.rooms.lots.is_empty() {
            let free = |way: f64, near: &mut Vec<Obstacle>| {
                let at = world_point(car, way * 4.0, 0.0);
                !cardrive::blocked_in(&CarState { x: at.0, y: at.1, ..*car }, world, plane, &self.rooms, near)
            };
            if free(1.0, &mut self.scratch) || free(-1.0, &mut self.scratch) {
                self.stuck = 0.0;
                return;
            }
        }
        self.stuck += dt;
        if self.stuck < WORKS_FREE {
            return;
        }
        self.stuck = PUSHES;
        if let Some(at) = free_ground(world, plane, car, if throttle > 0.0 { 1.0 } else { -1.0 }, None, &mut self.scratch) {
            *car = at;
            self.stuck = 0.0;
        }
    }

    pub fn driven_label(&self) -> &'static str {
        match &self.driven {
            Some(d) => {
                if self.rich {
                    carbody::body_name(d.look)
                } else {
                    style_name(d.style)
                }
            }
            None => "CAR",
        }
    }

    // One frame behind the wheel: up and down are the throttle and the brake (then reverse), left and right steer, fire is the
    // handbrake; the mouse looks around. The chunks under the car are made at once: it needs ground to stand on.
    pub fn step(&mut self, world: &mut World, plane: Option<&Flight>, input: &Input, mouse_sens: f32) {
        let mut d = match self.driven {
            Some(d) => d,
            None => return,
        };
        let dt = input.dt;
        let mut throttle = 0.0;
        if input.up() {
            throttle += 1.0;
        }
        if input.down() {
            throttle -= 1.0;
        }
        let mut steer = 0.0;
        if input.left() {
            steer += 1.0;
        }
        if input.right() {
            steer -= 1.0;
        }
        world.stream((d.state.x / 1000.0).floor() as i32, (d.state.y / 1000.0).floor() as i32, 1, 0);
        self.struck.clear();
        self.met.clear();
        self.hurt = 0.0;
        self.shake = (self.shake - dt).max(0.0);
        // with its engine dead the pedals only brake; a harmed one has less of its engine
        if d.cond.age(dt as f64) == Comes::GoesUp {
            self.ripe.push(Ripe { at: [d.state.x, d.state.y, d.z], by: d.cond.by, driven: true });
        }
        if d.cond.dead >= 0.0 {
            if throttle * d.state.speed >= 0.0 {
                throttle = 0.0;
            }
        }
        let power = crash::power(d.cond.whole);
        let breaks = self.smash && !self.shared;
        if breaks {
            crashing::rooms(world, d.state.x, d.state.y, d.style, &mut self.rooms);
        }
        self.go_through(world, &mut d.state, d.style, throttle, dt);
        let before = d.state;
        let burst = if breaks { crashing::burst(world, &before, d.style, d.z, dt as f64, &self.crafted, &mut self.struck) } else { Burst::Clear };
        if let Burst::Through(speed) = burst {
            // the walls that gave way are in what is solid until the house is made again: it waits where it is for this step
            d.state.speed = speed;
        } else {
            let winter = if !self.shared && self.snow > 0.1 {
                let on_road = world.footing(before.x, before.y) > world.surface(before.x, before.y) + 0.05;
                let sn = self.snow.min(1.0);
                let offroad_sn = if on_road { sn * 0.45 } else { sn };
                let mut spec = cardrive::vehicle_spec(d.style);
                spec.max_speed *= 1.0 - 0.14 * offroad_sn;
                spec.accel *= 1.0 - 0.18 * sn;
                spec.brake *= 1.0 - 0.30 * sn;
                spec.high_speed_grip = (spec.high_speed_grip + 0.22 * sn).min(0.75);
                spec.steer_out *= 1.0 - 0.20 * sn;
                Some(spec)
            } else {
                None
            };
            d.state = if let Some(spec) = winter {
                let rooms_opt = if self.rooms.lots.is_empty() { None } else { Some(&self.rooms) };
                cardrive::drive_in_spec(&before, spec, throttle, steer, input.fire(), dt, world, plane, rooms_opt, power, &mut self.scratch)
            } else if self.rooms.lots.is_empty() && power == 1.0 {
                cardrive::drive_style(&before, d.style, throttle, steer, input.fire(), dt, world, plane, &mut self.scratch)
            } else {
                cardrive::drive_in(&before, d.style, throttle, steer, input.fire(), dt, world, plane, &self.rooms, power, &mut self.scratch)
            };
            d.state.angle = wrap64(d.state.angle);
            // (held by its own handbrake it is not stuck)
            self.work_free(world, plane, &mut d.state, &before, if input.fire() { 0.0 } else { throttle }, dt);
        }
        // the speed lost at once, which brakes do not take
        let lost = if before.speed * d.state.speed <= 0.0 { before.speed.abs() } else { before.speed.abs() - d.state.speed.abs() };
        let ran = lost > cardrive::vehicle_spec(d.style).brake * (dt as f64) + 6.0;
        d.bump = if before.speed.abs() > BUMP_FROM && before.speed * d.state.speed <= 0.0 { before.speed.abs() } else { 0.0 };
        let through = match burst {
            Burst::Through(_) => {
                d.bump = lost;
                true
            }
            Burst::Holds(wears) => {
                if ran {
                    crashing::wear(world, &wears, &mut self.struck);
                }
                false
            }
            Burst::Clear => false,
        };
        if breaks {
            self.collide(world, &mut d, &before, through || ran, dt as f64);
        }
        d.braking = cardrive::braking(&before, throttle, input.fire());
        // the handbrake is a brake to the engine too, whichever way the car goes
        let pedal = if input.fire() { -(before.speed.max(-1.0).min(1.0)) } else { throttle };
        d.train.step(rules_of(d.style), d.state.speed as f32, cardrive::vehicle_spec(d.style).max_speed as f32, pedal as f32, steer as f32, dt);
        if !self.shared && self.snow > 0.1 {
            let speed_share = (d.state.speed.abs() / 300.0).min(1.0) as f32;
            let turn_or_brake = (steer.abs() as f32 * 0.45 + if d.braking { 0.55 } else { 0.0 }).min(1.0);
            d.train.skid = d.train.skid.max(speed_share * turn_or_brake * self.snow as f32 * 0.65);
        }
        // the wheels turn with the distance covered along the car's heading
        let h = world_point(&d.state, 1.0, 0.0);
        let along = (d.state.x - before.x) * (h.0 - d.state.x) + (d.state.y - before.y) * (h.1 - d.state.y);
        d.spin = wrap64(d.spin + along / WHEEL_R);
        // the body follows the ground under the wheels, smoothly
        let p = ground_pose_in(world, &d.state, WHEEL_X, WHEEL_Y, Some(&self.rooms));
        let kz = (15.0 * dt).min(1.0) as f64;
        let ka = (10.0 * dt).min(1.0) as f64;
        d.z += (p.0 - d.z) * kz;
        d.pitch += (p.1 - d.pitch) * ka;
        d.roll += (p.2 - d.roll) * ka;
        self.driven = Some(d);
        self.dress();
        self.chase(&d, input, mouse_sens);
    }

    // A frame in a shared world: the car one sits in is there, or (None) one sits in none. It moves nothing, and the camera follows.
    // `pedal`: what the driver presses, -1 to 1, for the engine; `bump`: the speed it ran into something at, else 0; `eye`: the camera
    // as it is and its heading, which the chase camera eases from when one has got in.
    pub fn show(&mut self, world: &World, v: Option<&Rolling>, pedal: f64, bump: f64, eye: (f64, f64, f64, f32), input: &Input, mouse_sens: f32) {
        let v = match v {
            Some(v) if (v.looks[0] as usize) < ALL_STYLES && (v.looks[1] as usize) < carbody::LOOKS && (v.looks[2] as usize) < PAINTS => v,
            _ => {
                self.driven = None;
                self.under = 0;
                return;
            }
        };
        if self.driven.is_none() || self.under != v.id {
            self.put_driven_look(world, v.x, v.y, v.angle, v.looks[0], v.looks[1], v.looks[2]);
            self.under = v.id;
            self.off = [eye.0 - v.x, eye.1 - v.y, eye.2 - (v.z + CAM_UP)];
            self.follow_yaw = eye.3;
            self.cam_yaw = eye.3;
            self.unseen = 1.0;
            self.seen = 1.0;
        }
        let mut d = match self.driven {
            Some(d) => d,
            None => return,
        };
        let before = d.state;
        d.state = CarState::at(v.x, v.y, v.angle);
        d.state.speed = v.speed;
        d.state.steer = v.steer;
        d.z = v.z;
        d.pitch = v.pitch;
        d.roll = v.roll;
        d.bump = bump;
        d.braking = v.slows;
        d.train.step(rules_of(d.style), v.speed as f32, cardrive::vehicle_spec(d.style).max_speed as f32, pedal as f32, v.steer as f32, input.dt);
        let h = world_point(&d.state, 1.0, 0.0);
        let along = (d.state.x - before.x) * (h.0 - d.state.x) + (d.state.y - before.y) * (h.1 - d.state.y);
        d.spin = wrap64(d.spin + along / WHEEL_R);
        self.driven = Some(d);
        self.chase(&d, input, mouse_sens);
    }

    // Once a frame in a shared world, after `stream`: the others' cars that roll. Their wheels turn by the way they have gone, and their
    // engines by the drivetrain that the driven one has. (The convoy is the one of the frame before: what is drawn is asked of it anew.)
    pub fn others(&mut self, _world: &World, convoy: &Convoy, dt: f32) {
        let mut next: Vec<Other> = Vec::new();
        for v in convoy.rolling.iter() {
            if v.kind != CAR || !drawn_as(&v.looks) {
                continue;
            }
            if self.rich {
                self.ensure(v.looks[1], v.looks[2]);
            }
            let rules = rules_of(v.looks[0]);
            let mut o = match self.others.iter().find(|o| o.id == v.id) {
                Some(o) => *o,
                None => Other { id: v.id, x: v.x, y: v.y, spin: 0.0, pace: v.speed.abs(), gains: 0.0, train: Drivetrain::new(rules) },
            };
            if dt > 0.0 {
                let state = CarState::at(v.x, v.y, v.angle);
                let h = world_point(&state, 1.0, 0.0);
                let along = (v.x - o.x) * (h.0 - v.x) + (v.y - o.y) * (h.1 - v.y);
                if along.abs() < STRIDE {
                    o.spin = wrap64(o.spin + along / WHEEL_R);
                }
                let pace = v.speed.abs();
                o.gains += ((pace - o.pace) / (dt as f64) - o.gains) * (5.0 * dt as f64).min(1.0);
                o.pace = pace;
                o.train.step(rules, v.speed as f32, cardrive::vehicle_spec(v.looks[0]).max_speed as f32, pedal_of(v.speed, o.gains, v.slows), v.steer as f32, dt);
            }
            o.x = v.x;
            o.y = v.y;
            next.push(o);
        }
        self.others = next;
    }

    // The record of the car that is shown as one's own in a shared world: it is not one of the others, though the convoy may have it too.
    pub fn own(&self) -> Option<u32> {
        if self.shared && self.driven.is_some() { Some(self.under) } else { None }
    }

    // The engine of one of the others', as `others` has it.
    pub fn other_train(&self, id: u32) -> Option<Drivetrain> {
        self.others.iter().find(|o| o.id == id).map(|o| o.train)
    }

    // One of the others' as it is drawn, relative to the renderer's origin (ox, oy); `far`: with less to it (the richer look only).
    // None: not a car, or its mesh has yet to be made (`others` does that).
    pub fn other_view(&self, v: &Rolling, far: bool, ox: f64, oy: f64) -> Option<CarView> {
        if v.kind != CAR || !drawn_as(&v.looks) {
            return None;
        }
        let mesh = if self.rich {
            let i = shape_index(v.looks[1], v.looks[2], far);
            if self.shapes.get(i).map_or(true, |m| m.indices.len() == 0) {
                return None;
            }
            i
        } else {
            (v.looks[0] as usize) * PAINTS + (v.looks[2] as usize)
        };
        let spin = self.others.iter().find(|o| o.id == v.id).map_or(0.0, |o| o.spin);
        let state = CarState::at(v.x, v.y, v.angle);
        Some(CarView { mesh: mesh, bones: bones_of(v.steer, spin), model: model_matrix(&state, v.z, v.pitch, v.roll, ox, oy), braking: v.slows })
    }

    // The standing cars that the server has a record of, in the chunks that are drawn (as `group` has them): the record and the place.
    pub fn standing_records(&self, ccx: i32, ccy: i32, radius: i32, out: &mut Vec<(u32, f64, f64)>) {
        let r = CAR_RADIUS.min(radius);
        for g in self.groups.iter() {
            if !self.shared || !g.live || (g.cx - ccx).abs() > r || (g.cy - ccy).abs() > r {
                continue;
            }
            for c in g.cars.iter() {
                if c.left != 0 {
                    out.push((c.left, c.state.x, c.state.y));
                }
            }
        }
    }

    // The chase camera: its heading eases after the car's, the mouse turns and tilts it, and it comes back when the mouse rests.
    fn chase(&mut self, d: &Driven, input: &Input, mouse_sens: f32) {
        let dt = input.dt;
        let a = d.state.angle as f32;
        let behind = atan2(-cos(a), -sin(a));
        self.follow_yaw = wrap(self.follow_yaw + wrap(behind - self.follow_yaw) * (4.0 * dt).min(1.0));
        let dx = input.mouse_dx();
        let dy = input.mouse_dy();
        if input.buttons & BUTTON_LEFT != 0 {
            self.idle = 0.0; // somebody shoots where the view is turned to
        }
        if dx != 0 || dy != 0 {
            self.look_yaw = wrap(self.look_yaw - (dx as f32) * mouse_sens);
            self.look_pitch = clamp(self.look_pitch - (dy as f32) * mouse_sens, -0.8, SIGHT_UP - CAM_PITCH);
            self.idle = 0.0;
        } else {
            self.idle += dt;
            if self.idle > LOOK_HOLD && d.state.speed.abs() > 20.0 {
                let k = 1.0 - (2.0 * dt).min(1.0);
                self.look_yaw = self.look_yaw * k;
                self.look_pitch = self.look_pitch * k;
            }
        }
        if input.alt() {
            self.idle = 0.0;
            self.freed = true;
        } else if self.freed {
            self.look_yaw = eased_back(self.look_yaw, dt);
            self.look_pitch = eased_back(self.look_pitch, dt);
            self.freed = dx == 0 && dy == 0 && (self.look_yaw != 0.0 || self.look_pitch != 0.0);
        }
        self.cam_yaw = wrap(self.follow_yaw + self.look_yaw);
        self.cam_pitch = clamp(CAM_PITCH + self.look_pitch, -1.0, SIGHT_UP);
        let low = self.cam_pitch.min(CHASE_LOW);
        let back = CAM_BACK * (cos(low) as f64);
        let want = [(sin(self.cam_yaw) as f64) * back, (cos(self.cam_yaw) as f64) * back, -CAM_BACK * (sin(low) as f64)];
        let k = (8.0 * dt).min(1.0) as f64;
        for i in 0..3 {
            self.off[i] += (want[i] - self.off[i]) * k;
        }
        self.seen += (self.unseen - self.seen) * if self.unseen < self.seen { k } else { k * 0.4 };
    }

    // The camera in game units (x, y, altitude), pulled in where a building is in the way and kept above the ground and water. Call
    // after the chunks around it exist.
    pub fn camera(&mut self, world: &World) -> (f64, f64, f64) {
        let d = match self.driven {
            Some(d) => d,
            None => return (0.0, 0.0, 0.0),
        };
        let px = d.state.x;
        let py = d.state.y;
        // In a house it looks from under the ceiling, and past its walls as they are; but as long as the end of the car towards it sticks
        // out of the hole, the view stays outside, and with a tall one, over whose roof there is little to see, as long as that end shows.
        let off = self.off;
        let round = (off[0] * off[0] + off[1] * off[1]).sqrt().max(1.0);
        let over = |r: f64| self.rooms.floor(px + off[0] * r / round, py + off[1] * r / round).is_some();
        let within = over(0.0);
        let tall = roof_top(d.style);
        let was = self.indoors;
        let mut indoors = within && over(HALF_LENGTH + if was { -10.0 } else { 10.0 });
        let mut shows = false;
        if indoors && tall + 8.0 > CAM_IN {
            let k = (HALF_LENGTH / round).min(1.0);
            let end = [px + off[0] * k, py + off[1] * k, d.z + tall * if was { 0.95 } else { 0.7 }];
            let to = [px + off[0], py + off[1], d.z + CAM_UP + off[2]];
            shows = world.house_enter(end, to, 1.0) >= 1.0 && world.clear_way(end, [to[0] - end[0], to[1] - end[1], to[2] - end[2]], CHASE_ROOM, false, &mut self.scratch) >= 1.0;
            indoors = !shows;
        }
        self.indoors = indoors;
        let pz = d.z + if indoors { CAM_IN.max(tall + 8.0) } else { CAM_UP };
        // (under the ceiling it goes back level)
        let bend = if indoors && off[2] > 0.0 { ((d.z + CAM_UNDER - pz) / off[2]).max(0.01).min(1.0) } else { 1.0 };
        let at = |k: f64| [px + off[0] * k, py + off[1] * k, pz + off[2] * k.min(bend)];
        let mut t = 1.0f64;
        if world.collide {
            if !shows {
                t = world.clear_way(at(0.0), [off[0], off[1], off[2] * bend], CHASE_ROOM, !within, &mut self.scratch).max(CHASE_MIN);
            }
            if within && !shows {
                let leg = |a: f64, b: f64| a + (b - a) * world.house_enter(at(a), at(b), CAM_GAP);
                let first = leg(if indoors { 0.0 } else { ((HALF_LENGTH + 10.0) / round).min(1.0) }, bend);
                let free = if first >= bend && bend < 1.0 { leg(bend, 1.0) } else { first };
                t = t.min(free.max(if indoors { 0.04 } else { CHASE_MIN }));
            }
            // (a sign one drives past does not make the camera leap: it goes there, in `step`; from in a house the edge of its roof is none)
            self.unseen = if within { 1.0 } else { world.screened(at(0.0), at(1.0)).max(CHASE_MIN) };
            t = t.min(self.seen);
        }
        let p = at(t);
        let (x, y) = (p[0], p[1]);
        let mut alt = p[2];
        let g = world.footing(x, y).max(world.water(x, y)) + 30.0;
        if alt < g {
            alt = g;
        }
        (x, y, alt)
    }

    // ---------------------------------------------------------------- drawing and reading

    // The mesh a CarView names: one of carmodel's, or in the richer look one of carbody's.
    pub fn mesh(&self, i: usize) -> &SkinMesh {
        if self.rich {
            return if i < self.shapes.len() { &self.shapes[i] } else { &self.bent[i - self.shapes.len()].2 };
        }
        &self.meshes[i]
    }

    // The driven car as it is drawn, relative to the renderer's origin (ox, oy).
    pub fn driven_view(&self, ox: f64, oy: f64) -> Option<CarView> {
        let d = match &self.driven {
            Some(d) => d,
            None => return None,
        };
        let bones = bones_of(d.state.steer, d.spin);
        let as_it_is = shown(d.cond, d.look, d.paint);
        let mesh = if self.rich { self.dress_index(as_it_is, false) } else { plain_index(d.style, as_it_is.paint) };
        Some(CarView { mesh: mesh, bones: bones, model: model_matrix(&d.state, d.z, d.pitch, d.roll, ox, oy), braking: d.braking })
    }

    pub fn group_count(&self) -> usize {
        self.groups.len()
    }

    // The standing cars of group i when its chunk is within `radius` chunks (and CAR_RADIUS) of (ccx, ccy): the chunk, a number that
    // changes when the batch does, and the batch in the chunk's coordinates.
    pub fn group(&self, i: usize, ccx: i32, ccy: i32, radius: i32) -> Option<(i32, i32, u32, &Batch)> {
        let g = &self.groups[i];
        let r = CAR_RADIUS.min(radius);
        if !g.live || g.cars.len() == 0 || (g.cx - ccx).abs() > r || (g.cy - ccy).abs() > r {
            return None;
        }
        Some((g.cx, g.cy, g.stamp, &g.batch))
    }

    // The far mesh of group i's cars (the richer look only): what `group` gives with less to it.
    pub fn group_far(&self, i: usize) -> Option<&Batch> {
        if !self.rich || self.groups[i].far.positions.len() == 0 {
            return None;
        }
        Some(&self.groups[i].far)
    }

    // Whether group i is still live with the given batch stamp and non-empty car list.
    pub fn group_is_same(&self, i: usize, stamp: u32) -> bool {
        i < self.groups.len() && self.groups[i].live && self.groups[i].stamp == stamp && self.groups[i].cars.len() > 0
    }

    // Drops the CPU triangle batches of group i after uploading them to the GPU (matching Scene::upload for chunks).
    pub fn drop_group_batches(&mut self, i: usize) {
        if i < self.groups.len() {
            self.groups[i].batch = Batch::new();
            self.groups[i].far = Batch::new();
        }
    }

    // Draws every car in view with the software renderer; (ox, oy) is the renderer's origin, the corner of chunk (ccx, ccy).
    pub fn draw(&self, r: &mut Renderer, ccx: i32, ccy: i32, ox: f64, oy: f64, radius: i32) {
        for i in 0..self.group_count() {
            if let Some((cx, cy, _stamp, b)) = self.group(i, ccx, ccy, radius) {
                r.draw_batch(b, Vec3::new(((cx - ccx) * 10) as f32, 0.0, ((cy - ccy) * 10) as f32));
            }
        }
        if let Some(v) = self.driven_view(ox, oy) {
            r.draw_skinned(self.mesh(v.mesh), &v.bones, &v.model);
        }
    }

    // The standing cars of the chunk of (x, y), for reports and checks.
    pub fn standing(&self, cx: i32, cy: i32, out: &mut Vec<Car>) {
        out.clear();
        if let Some(i) = self.group_at(cx, cy) {
            for c in self.groups[i].cars.iter() {
                out.push(*c);
            }
        }
    }

    // Does a standing car overlap an obstacle that is not a car (for checks)?
    pub fn overlaps(state: &CarState, o: &Obstacle) -> bool {
        if o.is_box() {
            return hits_obstacle(state, o);
        }
        hits_circle(state, o.x, o.y, o.hu)
    }
}
