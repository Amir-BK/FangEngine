// boats - the boats of the sea and the lakes (docs/design/water.md, "Boats"; only with World::sea on): where they lie, the one the
// player is in with its motion and chase camera, the ones he has left, and what a renderer needs. The shape of the API is that of cars.rs.
//
// Where they lie is a pure function of the seed. `survey` goes once round the coast of the main island, the islets and the lakes and
// notes places (`Berth`: some candidate spots along a stretch of shore, and how many boats it takes). A berth is settled, a few at a
// time, when the camera comes near: its spots are tried in turn on the ground as the chunk generator would make it (Ctx), not on the
// loaded chunks, so the answer does not depend on what was loaded when. A boat there lies bow on the sand with its stern afloat.
//
// Every rule is on the still level (World::water_over). The swell only moves what is drawn (`Pose`), and no rule reads a pose.

use fang::batch::Batch;
use fang::host::Input;
use fang::math::{atan2, clamp, cos, sin, Mat4, Vec3, PI, TWO_PI};
use fang::render::Renderer;
use fang::skin::SkinMesh;
use worldgen::hash::{hash2, js_round, Seed};
use worldgen::island;
use worldgen::places;
use worldgen::organic_rng::{js_atan2, js_cos, js_sin};
use worldgen::roads::{town_at, OMT_F};
use worldgen::terrain::Ctx;

use crate::boatshown::Sea;
use crate::boatmodel::{self, at_rest, beam_at, boat_mesh, hull, Moving, FERRY, KINDS, MOTOR, PAINTS, ROW};
use crate::character::{BODY_RADIUS, CHASE_LOW, SIGHT_UP};
use crate::chunk::{surf, WATER_Y};
use crate::digest::Mix;
use crate::homing::{self, Clock};
use crate::rigdata;
use crate::obstacle::{Obstacle, KIND_BOAT};
use crate::town;
use crate::waves;
use crate::world::{Raft, World};

pub const BOAT_RADIUS: i32 = 7; // boats are solid and drawn from here this many chunks around the camera (less when the view is smaller); beyond it afar.rs has them
const SETTLED: i32 = 100; // and there from so many chunks off (3 km),
const FERRY_SETTLED: i32 = 200; // the ferry, which is 40 m long, from 6 km
pub(crate) const ENTER_RANGE: f64 = 60.0; // F takes a boat from this near its outline
pub const EXIT_SPEED: f64 = 90.0; // F gets out below this speed
const STANDING_DEPTH: f64 = 40.0; // water one gets out into standing up
const SETTLE_PER_FRAME: usize = 1; // berths worked out in a frame
pub(crate) const SUBSTEP: f64 = 0.02;

// ---------------------------------------------------------------- handling

pub const ROW_SPEED: f64 = 60.0; // about what strokes hold, units a second
pub const MOTOR_SPEED: f64 = 330.0;
pub const STROKE_SECONDS: f64 = 1.8;
const ROW_PULL: f64 = 120.0; // the hardest push of a stroke
const MOTOR_PUSH: f64 = 167.0; // the drag at MOTOR_SPEED
// The ferry: heavy, so slow to gather way and to stop, and wide in her turns.
pub const FERRY_SPEED: f64 = 300.0;
const FERRY_PUSH: f64 = 67.0; // the drag at FERRY_SPEED
const FERRY_SLOWING: f64 = 120.0; // how fast she eases onto a shore ahead
pub(crate) const FERRY_REACH: f64 = 100.0; // F takes her wheel from farther: from the walkway beside her berth too
const FERRY_SWELL: f64 = 0.2; // of the swell she follows
const BACKWARDS: f64 = 0.55; // backing water, against pulling
const SCREW_BACKWARDS: f64 = 0.45;

const TAU64: f64 = 6.283185307179586;

// ---------------------------------------------------------------- what is kept

#[derive(Clone, Copy)]
pub struct BoatState {
    pub x: f64,
    pub y: f64,
    pub angle: f64, // heading, 0 east, growing towards +y
    pub vx: f64,
    pub vy: f64,
    pub rate: f64,   // of turning, radians a second
    pub wheel: f64,  // the steering, -1 to 1; positive turns to port
    pub engine: f64, // the throttle as the motor has followed it, -1 to 1 (a rower: as the hands have it)
    pub stroke: f64, // where in the stroke the oars are, 0 to TAU: the blades are in the water below PI
    pub strokes: u32, // strokes begun, for the sound of the oars
    pub stuck: f64,  // seconds the player has pushed without getting anywhere
}

impl BoatState {
    pub fn at(x: f64, y: f64, angle: f64) -> BoatState {
        BoatState { x: x, y: y, angle: angle, vx: 0.0, vy: 0.0, rate: 0.0, wheel: 0.0, engine: 0.0, stroke: 0.0, strokes: 0, stuck: 0.0 }
    }

    // Forward speed, negative going astern.
    pub fn ahead(&self) -> f64 {
        self.vx * js_cos(self.angle) + self.vy * js_sin(self.angle)
    }

    pub fn speed(&self) -> f64 {
        (self.vx * self.vx + self.vy * self.vy).sqrt()
    }
}

// How a boat is drawn: the height of its waterline's middle, the nose up and the +y side down, radians.
#[derive(Clone, Copy)]
pub struct Pose {
    pub z: f64,
    pub pitch: f64,
    pub roll: f64,
}

#[derive(Clone, Copy)]
pub struct Boat {
    pub kind: u8,
    pub paint: u8,
    pub x: f64,
    pub y: f64,
    pub angle: f64,
    pub pose: Pose,
}

pub const AT_COAST: u8 = 0;
pub const AT_VILLAGE: u8 = 1;
pub const AT_START: u8 = 2;
pub const AT_LAKE: u8 = 3;
pub const AT_ISLET: u8 = 4;
pub const AT_FERRY: u8 = 5; // the ferry at the main island's landing
pub const AT_QUAY: u8 = 6; // a boat made fast beside a pier: its number in MOORED is Berth::of
// Those: the quay (worldgen::places), what kind, where its middle lies in the quay's frame, and its paint. Their bows look out to sea.
pub const MOORED: [(u8, u8, f64, f64, u8); 4] = [(places::PORT, MOTOR, 2320.0, 1404.0, 0), (places::FISHERS, MOTOR, 1250.0, -122.0, 1), (places::FISHERS, ROW, 860.0, 112.0, 2),
    (places::FERRY_ISLE, MOTOR, 1250.0, 607.0, 3)]; // (so that whoever is over there without the ferry gets back)
// Where she lies there, in the landing's frame: her bow to the end of the ramp, the walkway along her port side.
pub const FERRY_BERTH_A: f64 = 1318.0; // her bow
pub const FERRY_BERTH_O: f64 = 230.0; // her middle line

// A spot at a shore: a point near the waterline and the way up the land from it.
#[derive(Clone, Copy)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
    pub ix: f64,
    pub iy: f64,
}

// A place that takes `want` boats if its spots let them lie.
pub struct Berth {
    pub what: u8,
    pub of: u32, // the islet or lake it is at
    pub x: f64,  // where it is, for streaming
    pub y: f64,
    pub want: usize,
    pub spots: Vec<Spot>,
    pub settled: bool,
}

pub(crate) struct Standing {
    boat: Boat,
    berth: u32,
    pub(crate) taken: bool,
    batch: Batch,
    far: Batch,
    stamp: u32,
}

#[derive(Clone, Copy)]
pub struct Driven {
    pub state: BoatState,
    pub kind: u8,
    pub paint: u8,
    pub pose: Pose,
    pub spin: f64, // of the propeller, radians
    pub aground: bool,
    pub(crate) heave: [f64; 3], // the swell's height, pitch and roll as the hull has followed it
    pub(crate) trim: f64,
    pub(crate) lean: f64,
}

#[derive(Clone, Copy)]
pub struct WakePoint {
    pub x: f64, // where the stern was
    pub y: f64,
    pub angle: f64, // the heading there
    pub speed: f64,
    pub age: f64, // seconds
}

const WAKE_POINTS: usize = 24;
const WAKE_EVERY: f64 = 0.25;
const WAKE_LASTS: f64 = 6.0;

// A boat as a renderer draws it: the mesh (Boats::mesh), its bones and the model matrix.
pub struct BoatView {
    pub mesh: usize,
    pub bones: Vec<Mat4>,
    pub model: Mat4,
}

// How the hands of one who sits hold what `Seated` puts them at. Directions and places are in the vehicle's space.
#[derive(Clone, Copy)]
pub enum Grasp {
    Lap,                               // nothing: open hands
    Across,                            // the handles of the oars, from above
    Wheel { hub: Vec3, ahead: Vec3 }, // a steering wheel's rim from outside; `ahead` is square to the wheel, away from him
}

// The one in the boat, for drawing him (Character::sit): where the hull is, the seat and the floor under it, and his hands.
#[derive(Clone, Copy)]
pub struct Seated {
    pub clip: usize, // rigdata: sitting idle in the rowing boat, driving at the wheel
    pub x: f64,
    pub y: f64,
    pub angle: f64,
    pub pose: Pose,
    pub seat: Vec3, // the middle of the seat's top in the boat's space (renderer units: x ahead, y up, z to starboard)
    pub floor: f32, // the height of the floor there, renderer units
    pub aft: bool,  // he looks aft, as a rower does
    pub left: Vec3, // where his hands are, the boat's space
    pub right: Vec3,
    pub hold: Grasp,
    pub lean: f32, // of the back, radians, forward positive
}

impl Seated {
    // The boat's space to the renderer's, relative to its origin (ox, oy).
    pub fn frame(&self, ox: f64, oy: f64) -> Mat4 {
        model_matrix(self.x, self.y, self.angle, &self.pose, ox, oy)
    }
}

// The oars at `p` of a stroke (0 to TAU, the blades in the water below PI); `engine` above 0 pulling, below backing, 0 at rest.
pub fn rowing(p: f32, engine: f64) -> Moving {
    if engine == 0.0 {
        // resting on the oars, the blades just clear of the water
        return Moving { sweep: -0.25, dip: 0.16, steer: 0.0, spin: 0.0, shipped: false };
    }
    // in the water the blades go aft when pulling, forward when backing; they come back clear of it
    let way = if engine > 0.0 { 1.0 } else { -1.0 };
    let wet = sin(p);
    let dip = if wet > 0.0 { 0.16 + 0.24 * (wet * 2.5).min(1.0) } else { 0.16 + 0.12 * wet };
    Moving { sweep: way * 0.6 * cos(p), dip: dip, steer: 0.0, spin: 0.0, shipped: false }
}

// The one in a boat of a kind with its parts as `m` has them, at the origin on level water. A dead one slumps.
pub fn seated_in(kind: u8, m: &Moving, dead: bool) -> Seated {
    let (at, aft) = boatmodel::seat(kind);
    let grips = boatmodel::grips(kind, m);
    let motor = kind != ROW; // sits at a wheel
    // the back goes with the handles: forward to the catch, back at the finish
    let lean = if dead { 0.7 } else if motor { 0.12 } else { 0.04 + 0.42 * m.sweep };
    Seated {
        clip: if motor { rigdata::CLIP_DRIVE } else { rigdata::CLIP_SIT },
        x: 0.0,
        y: 0.0,
        angle: 0.0,
        pose: Pose { z: 0.0, pitch: 0.0, roll: 0.0 },
        seat: Vec3::new(at[0] * 0.01, at[2] * 0.01, at[1] * 0.01),
        floor: hull(kind).floor * 0.01,
        aft: aft,
        left: grips.0,
        right: grips.1,
        hold: match boatmodel::hub(kind) {
            _ if dead => Grasp::Lap,
            Some(hub) => Grasp::Wheel { hub: hub, ahead: Vec3::new(1.0, 0.0, 0.0) },
            None => Grasp::Across,
        },
        lean: lean,
    }
}

pub struct Boats {
    meshes: Vec<SkinMesh>, // every kind in every paint, near and far
    pub berths: Vec<Berth>,
    pub(crate) standing: Vec<Standing>,
    pub(crate) left: Vec<Boat>,
    homes: Vec<(Option<usize>, f64)>, // in the game for one, of each of `left`: the one of `standing` that it was, and since when (of `clock`) it lies there
    from: Option<usize>, // the one of `standing` that the driven one was
    clock: Clock,
    pub driven: Option<Driven>,
    pub left_at: Option<(f64, f64)>, // where the boat the player got out of last lies (the map)
    start: (f64, f64),
    tag: u64,
    stamps: u32,
    pub(crate) wake: Vec<WakePoint>,
    wake_wait: f64,
    pub(crate) off: [f64; 3], // the chase camera, as cars.rs has it
    pub(crate) follow_yaw: f32,
    look_yaw: f32,
    look_pitch: f32,
    idle: f32,
    pub cam_yaw: f32,
    pub cam_pitch: f32,
    scratch: Vec<Obstacle>,
    pub(crate) shared: Option<Sea>, // a world that several play in: what the server has is drawn, and nothing moves (boatshown.rs)
}

const LOOK_HOLD: f32 = 2.5;
const CAM_UP: f64 = 80.0;
const FERRY_CAM_UP: f64 = 220.0; // over her wheelhouse

pub(crate) fn cam_up(kind: u8) -> f64 {
    if kind == FERRY { FERRY_CAM_UP } else { CAM_UP }
}
pub(crate) const CAM_PITCH: f32 = -0.24;

fn wrap(a: f32) -> f32 {
    a - TWO_PI * ((a + PI) / TWO_PI).floor()
}

fn wrap64(a: f64) -> f64 {
    a - TAU64 * ((a + 3.141592653589793) / TAU64).floor()
}

fn ease(v: f64, to: f64, step: f64) -> f64 {
    v + (to - v).max(-step).min(step)
}

fn smooth01(t: f64) -> f64 {
    let u = t.max(0.0).min(1.0);
    u * u * (3.0 - 2.0 * u)
}

// The point (lx forward, ly to starboard) of a boat at (x, y) heading `angle`.
pub fn hull_point(x: f64, y: f64, angle: f64, lx: f64, ly: f64) -> (f64, f64) {
    let c = js_cos(angle);
    let s = js_sin(angle);
    (x + lx * c - ly * s, y + lx * s + ly * c)
}

pub fn length(kind: u8) -> f64 {
    let h = hull(kind);
    (h.bow - h.stern) as f64
}

// The points of a hull that must float: the stern's corners and middle, amidships, the shoulders and the stem.
fn sample(kind: u8, k: usize) -> (f64, f64) {
    let h = hull(kind);
    if kind == FERRY {
        let x = h.stern + 4.0 + (h.bow - h.stern - 8.0) * ((k / 3) as f32) / 6.0;
        let side = (k % 3) as f32 - 1.0;
        return (x as f64, (side * h.half * 0.9) as f64);
    }
    let along: [f32; 4] = [h.stern + 3.0, (h.stern + h.bow) * 0.5, h.bow - (h.bow - h.stern) * 0.22, h.bow - 4.0];
    if k == 9 {
        return (along[3] as f64, 0.0);
    }
    let x = along[k / 3];
    let side = (k % 3) as f32 - 1.0;
    (x as f64, (side * beam_at(kind, x) * 0.85) as f64)
}

const SAMPLES: usize = 10;
const FERRY_SAMPLES: usize = 21; // seven stations of three: nothing as wide as the walkway gets between them

fn samples(kind: u8) -> usize {
    if kind == FERRY { FERRY_SAMPLES } else { SAMPLES }
}

// The outline of a boat as a box: its middle (the hull is not quite centred), half length and half beam.
pub(crate) fn outline(kind: u8, x: f64, y: f64, angle: f64) -> (f64, f64, f64, f64) {
    let h = hull(kind);
    let c = hull_point(x, y, angle, ((h.bow + h.stern) * 0.5) as f64, 0.0);
    (c.0, c.1, ((h.bow - h.stern) * 0.5) as f64, (h.half * if kind == FERRY { 1.0 } else { 0.9 }) as f64)
}

// Does the box (cx, cy), axis `angle`, half extents hl and hw, overlap the obstacle?
fn box_hits(cx: f64, cy: f64, angle: f64, hl: f64, hw: f64, o: &Obstacle) -> bool {
    let c = js_cos(angle);
    let s = js_sin(angle);
    let dx = o.x - cx;
    let dy = o.y - cy;
    if !o.is_box() {
        let a = ((dx * c + dy * s).abs() - hl).max(0.0);
        let b = ((dy * c - dx * s).abs() - hw).max(0.0);
        return a * a + b * b <= o.hu * o.hu;
    }
    let cc = (c * o.ux + s * o.uy).abs();
    let ss = (c * o.uy - s * o.ux).abs();
    (dx * c + dy * s).abs() <= hl + o.hu * cc + o.hv * ss
        && (dy * c - dx * s).abs() <= hw + o.hu * ss + o.hv * cc
        && (dx * o.ux + dy * o.uy).abs() <= o.hu + hl * cc + hw * ss
        && (dy * o.ux - dx * o.uy).abs() <= o.hv + hl * ss + hw * cc
}

// The distance from (x, y) to the outline of a boat, 0 on it.
pub(crate) fn outline_distance(kind: u8, bx: f64, by: f64, angle: f64, x: f64, y: f64) -> f64 {
    let o = outline(kind, bx, by, angle);
    let c = js_cos(angle);
    let s = js_sin(angle);
    let dx = x - o.0;
    let dy = y - o.1;
    let a = ((dx * c + dy * s).abs() - o.2).max(0.0);
    let b = ((dy * c - dx * s).abs() - o.3).max(0.0);
    (a * a + b * b).sqrt()
}

// How far the hull is stuck in the bottom: the sum over its points of what is missing under them to float. A river narrower than the
// boat is long counts as ground (there is no turning in it); so does a bridge's deck, through water_over.
pub fn grounding(world: &World, kind: u8, x: f64, y: f64, angle: f64) -> f64 {
    let draught = hull(kind).draught as f64;
    let net = if world.rivers { world.cache.network(&world.seed) } else { None };
    let mut sum = 0.0;
    for k in 0..samples(kind) {
        let l = sample(kind, k);
        let p = hull_point(x, y, angle, l.0, l.1);
        let mut short = draught - world.water_over(p.0, p.1);
        if let Some(n) = net {
            if let Some(h) = n.at(p.0, p.1) {
                if h.dist < h.half && 2.0 * h.half < length(kind) {
                    short = short.max(draught);
                }
            }
        }
        if short > 0.0 {
            sum += short;
        }
    }
    sum
}

// The first thing that stands which the boat at (x, y) would be in.
fn in_thing(world: &World, kind: u8, x: f64, y: f64, angle: f64, scratch: &mut Vec<Obstacle>) -> Option<(f64, f64)> {
    if !world.collide {
        return None;
    }
    let o = outline(kind, x, y, angle);
    let level = level_at(world, kind, x, y, angle);
    let draught = hull(kind).draught as f64;
    world.obstacles_near(o.0, o.1, o.2 + 6.0, scratch);
    for i in 0..scratch.len() {
        let t = &scratch[i];
        if t.top > level - draught && t.z0 < level + 45.0 && box_hits(o.0, o.1, angle, o.2, o.3, t) {
            return Some((t.x, t.y));
        }
    }
    None
}

// May the boat go from `from` to `to`? Never further onto the ground than it is, nor into something (deeper, if it is in it).
fn may_move(world: &World, kind: u8, from: &BoatState, to: &BoatState, scratch: &mut Vec<Obstacle>) -> bool {
    let next = grounding(world, kind, to.x, to.y, to.angle);
    if next > 0.0 && next > grounding(world, kind, from.x, from.y, from.angle) + 1.0e-6 {
        return false;
    }
    match in_thing(world, kind, to.x, to.y, to.angle, scratch) {
        None => true,
        Some(t) => {
            // out of what one is in already, one may
            match in_thing(world, kind, from.x, from.y, from.angle, scratch) {
                None => false,
                Some(_) => (to.x - t.0) * (to.x - t.0) + (to.y - t.1) * (to.y - t.1) > (from.x - t.0) * (from.x - t.0) + (from.y - t.1) * (from.y - t.1),
            }
        }
    }
}

// One step of the water and the engine on a boat, as if nothing were in its way.
pub fn step_free(kind: u8, s: &BoatState, throttle: f64, steer: f64, h: f64) -> BoatState {
    let mut n = *s;
    let t = throttle.max(-1.0).min(1.0);
    let st = steer.max(-1.0).min(1.0);
    let c = js_cos(s.angle);
    let q = js_sin(s.angle);
    let mut u = s.vx * c + s.vy * q; // ahead
    let mut w = s.vy * c - s.vx * q; // to starboard
    let out = st == 0.0 || st * s.wheel < 0.0;
    n.wheel = ease(s.wheel, st, h * if out { 4.0 } else { 2.5 });
    let push;
    let drag;
    if kind == FERRY {
        n.engine = ease(s.engine, t, h * 0.45);
        push = if n.engine > 0.0 { n.engine * FERRY_PUSH } else { n.engine * FERRY_PUSH * 0.7 };
        drag = 0.12 * u.abs() + 0.0003 * u * u + 4.0;
    } else if kind == MOTOR {
        n.engine = ease(s.engine, t, h * 1.6);
        push = if n.engine > 0.0 { n.engine * MOTOR_PUSH } else { n.engine * MOTOR_PUSH * SCREW_BACKWARDS };
        drag = 0.2 * u.abs() + 0.0009 * u * u + 3.0;
    } else {
        n.engine = t;
        let mut pull = 0.0;
        if t != 0.0 {
            let before = n.stroke;
            if before == 0.0 {
                n.strokes = n.strokes.wrapping_add(1);
            }
            n.stroke = before + h * TAU64 / STROKE_SECONDS;
            if n.stroke >= TAU64 {
                n.stroke = 0.0;
            }
            if n.stroke < 3.141592653589793 {
                pull = ROW_PULL * js_sin(n.stroke) * if t > 0.0 { t } else { t * BACKWARDS };
            }
        } else {
            n.stroke = 0.0;
        }
        push = pull;
        drag = 0.35 * u.abs() + 0.004 * u * u + 3.0;
    }
    u += push * h;
    if u > 0.0 {
        u = (u - drag * h).max(0.0);
    } else {
        u = (u + drag * h).min(0.0);
    }
    // the hull holds against going sideways, not all at once: in a turn the boat carries on as it went and its bow swings wide
    let grip: f64 = if kind == FERRY { 1.0 } else if kind == MOTOR { 1.7 } else { 2.5 };
    w -= w * (grip * h).min(1.0);
    // it turns only with way on, the other way round going astern
    let (most, at, quick) = if kind == FERRY { (0.2, 100.0, 0.7) } else if kind == MOTOR { (0.85, 90.0, 2.4) } else { (0.55, 28.0, 1.8) };
    let way = (u / at).max(-1.0).min(1.0);
    let want = -n.wheel * most * way;
    n.rate = s.rate + (want - s.rate) * (quick * h).min(1.0);
    n.vx = u * c - w * q;
    n.vy = u * q + w * c;
    n.angle = wrap64(s.angle + n.rate * h);
    n.x = s.x + n.vx * h;
    n.y = s.y + n.vy * h;
    n
}

// One step on the water as it is: the sandbank ahead slows it, the edge of the sea turns it back, the ground and what stands stop it,
// and a boat pushed at for a while gets itself off. The chunks round it must exist.
pub fn step_on(world: &World, kind: u8, s: &BoatState, throttle: f64, steer: f64, h: f64, scratch: &mut Vec<Obstacle>) -> BoatState {
    let mut n = step_free(kind, s, throttle, steer, h);
    let hu = hull(kind);
    // shoaling water ahead: ease onto it and do not hit it
    let v = (n.vx * n.vx + n.vy * n.vy).sqrt();
    if v > 25.0 {
        let reach = if n.ahead() >= 0.0 { hu.bow as f64 } else { -hu.stern as f64 };
        let heavy = kind == FERRY;
        let far = reach + v * if heavy { 1.3 } else { 0.7 };
        if world.water_over(n.x + n.vx / v * far, n.y + n.vy / v * far) < hu.draught as f64 {
            let k = (v - if heavy { FERRY_SLOWING } else { 260.0 } * h).max(25.0) / v;
            n.vx *= k;
            n.vy *= k;
        }
    }
    let stuck_in = grounding(world, kind, s.x, s.y, s.angle);
    if stuck_in > 0.0 {
        let k = 1.0 - 1.2 * h;
        n.vx *= k;
        n.vy *= k;
    } else if world.seed.flow {
        let (fx, fy) = world.flow(s.x, s.y);
        if fx * fx + fy * fy > 1.0e-4 {
            let nudge = if kind == FERRY { 0.22 } else { 0.42 };
            n.x += fx * nudge * h;
            n.y += fy * nudge * h;
        }
    }
    // the edge of the sea that can be sailed: turned back softly
    if world.seed.island > 0 {
        let over = island::sea_end(&world.seed, n.x, n.y) + 2500.0;
        if over > 0.0 {
            let r = (n.x * n.x + n.y * n.y).sqrt().max(1.0);
            let (ex, ey) = (n.x / r, n.y / r);
            let going = n.vx * ex + n.vy * ey;
            let mut less = 0.0;
            if going > 0.0 {
                less = going * ((over / 2500.0) * 6.0 * h).min(1.0);
                if over > 2500.0 {
                    less = going;
                }
            }
            less += over.min(2500.0) * 0.06 * h;
            n.vx -= ex * less;
            n.vy -= ey * less;
            n.x = s.x + n.vx * h;
            n.y = s.y + n.vy * h;
        }
    }
    let mut blocked = false;
    if !may_move(world, kind, s, &n, scratch) {
        blocked = true;
        let mut slide = n;
        slide.angle = s.angle;
        slide.rate = 0.0;
        let mut turn = n;
        turn.x = s.x;
        turn.y = s.y;
        turn.vx = 0.0;
        turn.vy = 0.0;
        if may_move(world, kind, s, &slide, scratch) {
            n = slide;
        } else if may_move(world, kind, s, &turn, scratch) {
            n = turn;
        } else {
            n.x = s.x;
            n.y = s.y;
            n.angle = s.angle;
            n.vx = 0.0;
            n.vy = 0.0;
            n.rate = 0.0;
        }
    }
    // pushed at without getting anywhere: off into deeper water
    let pushing = throttle != 0.0 && (blocked || (stuck_in > 0.0 && n.speed() < 6.0));
    n.stuck = if pushing { s.stuck + h } else if throttle != 0.0 { (s.stuck - 2.0 * h).max(0.0) } else { 0.0 };
    if n.stuck > 0.8 && stuck_in > 0.0 {
        shove(world, kind, &mut n, stuck_in, h, scratch);
    }
    n
}

// Moves a stuck boat the way that frees it most: a little at a time and only to less ground under it; after a long while straight
// towards the nearest place where it floats.
fn shove(world: &World, kind: u8, n: &mut BoatState, stuck_in: f64, h: f64, scratch: &mut Vec<Obstacle>) {
    let step = 16.0 * h;
    let mut best = stuck_in;
    let mut to: Option<(f64, f64, f64)> = None;
    for k in 0..10 {
        let mut x = n.x;
        let mut y = n.y;
        let mut a = n.angle;
        if k < 8 {
            let d = (k as f64) * 0.7853981633974483;
            x += js_cos(d) * step;
            y += js_sin(d) * step;
        } else {
            a += if k == 8 { 0.25 * h } else { -0.25 * h };
        }
        let g = grounding(world, kind, x, y, a);
        if g < best - 1.0e-6 && in_thing(world, kind, x, y, a, scratch).is_none() {
            best = g;
            to = Some((x, y, a));
        }
    }
    if let Some(t) = to {
        n.x = t.0;
        n.y = t.1;
        n.angle = t.2;
    }
    if n.stuck < 3.5 {
        return;
    }
    for ring in 1..16 {
        for k in 0..16 {
            let d = (k as f64) * 0.39269908169872414;
            let r = (ring as f64) * 30.0;
            let x = n.x + js_cos(d) * r;
            let y = n.y + js_sin(d) * r;
            if grounding(world, kind, x, y, n.angle) == 0.0 && in_thing(world, kind, x, y, n.angle, scratch).is_none() {
                n.x += js_cos(d) * 40.0 * h;
                n.y += js_sin(d) * 40.0 * h;
                return;
            }
        }
    }
}

// ---------------------------------------------------------------- the drawn pose

// The still level a boat floats at: the higher of the water under its stern and under its middle. (Beside a lake the water's height
// falls away under the land, so a bow that is up on the shore has none of its own.)
pub fn level_at(world: &World, kind: u8, x: f64, y: f64, angle: f64) -> f64 {
    let aft = hull_point(x, y, angle, hull(kind).stern as f64 + 4.0, 0.0);
    world.water(x, y).max(world.water(aft.0, aft.1))
}

// How a boat at rest lies on the still water: afloat level, or its bow up on the sand. (World heights of the loaded chunks.)
pub(crate) fn resting(world: &World, kind: u8, x: f64, y: f64, angle: f64) -> Pose {
    let h = hull(kind);
    if kind == FERRY {
        return Pose { z: level_at(world, kind, x, y, angle), pitch: 0.0, roll: 0.0 }; // she does not climb the beach
    }
    let fore = hull_point(x, y, angle, h.bow as f64 * 0.6, 0.0);
    Pose { z: level_at(world, kind, x, y, angle), pitch: 0.0, roll: 0.0 }.beached(kind, world.footing(fore.0, fore.1))
}

impl Pose {
    // With the sand at `ground` under the fore part and the stern afloat at `z`.
    fn beached(&self, kind: u8, ground: f64) -> Pose {
        let h = hull(kind);
        let rise = ground + h.draught as f64 * 0.7 - self.z;
        let p = (rise / ((h.bow as f64) * 0.6 - h.stern as f64)).max(0.0).min(0.12);
        Pose { z: self.z - (h.stern as f64) * p, pitch: p, roll: self.roll }
    }
}

// The swell under a hull at time t: how high, nose up and the +y side down.
fn swell(world: &World, kind: u8, x: f64, y: f64, angle: f64, t: f64) -> [f64; 3] {
    let hu = hull(kind);
    let fore = hu.bow as f64 * 0.7;
    let aft = hu.stern as f64 * 0.8;
    let side = hu.half as f64 * 0.8;
    let at: [(f64, f64); 4] = [(fore, 0.0), (aft, 0.0), (0.0, -side), (0.0, side)];
    let open = world.openness(x, y);
    let mut z = [0.0f64; 4];
    for k in 0..4 {
        let p = hull_point(x, y, angle, at[k].0, at[k].1);
        z[k] = waves::height(p.0, p.1, t, world.water_over(p.0, p.1), open);
    }
    let k = if kind == FERRY { FERRY_SWELL } else { 1.0 };
    [(z[0] + z[1] + z[2] + z[3]) * 0.25 * k, (z[0] - z[1]) / (fore - aft) * k, (z[2] - z[3]) / (2.0 * side) * k]
}

// What a leaning or trimmed hull must be lifted by for its floor to stay over the water.
fn lift(kind: u8, trim: f64, lean: f64) -> f64 {
    let h = hull(kind);
    trim.abs() * (-h.stern as f64) + lean.abs() * (h.half as f64) * 0.8
}

pub(crate) fn model_matrix(x: f64, y: f64, angle: f64, pose: &Pose, ox: f64, oy: f64) -> Mat4 {
    let t = Vec3::new(((x - ox) * 0.01) as f32, (pose.z * 0.01) as f32, ((y - oy) * 0.01) as f32);
    Mat4::translation(t).mul(&Mat4::rotation_y(-(angle as f32))).mul(&Mat4::rotation_z(pose.pitch as f32)).mul(&Mat4::rotation_x(pose.roll as f32))
}

// How a boat that was left lies on the swell at time t.
pub(crate) fn riding(world: &World, b: &Boat, t: f64) -> Pose {
    let w = swell(world, b.kind, b.x, b.y, b.angle, t);
    let still = resting(world, b.kind, b.x, b.y, b.angle);
    Pose { z: still.z + w[0], pitch: still.pitch + w[1], roll: w[2] }
}

pub(crate) fn mesh_index(kind: u8, paint: u8, far: bool) -> usize {
    ((kind as usize) * PAINTS + (paint as usize)) * 2 + (far as usize)
}

// Adds a standing boat to a batch in the coordinates of its chunk.
fn bake(b: &mut Batch, m: &SkinMesh, s: &Boat, ox: f64, oy: f64) {
    let model = model_matrix(s.x, s.y, s.angle, &s.pose, ox, oy);
    let bones = boatmodel::bones(s.kind, &at_rest());
    let base = b.positions.len() as u32;
    for i in 0..m.positions.len() {
        let p = bones[m.bones[i] as usize].transform_point(m.positions[i]);
        b.add_vertex(model.transform_point(p));
    }
    for t in 0..m.colors.len() {
        b.mat = m.mats[t];
        b.add_tri(base + m.indices[t * 3], base + m.indices[t * 3 + 1], base + m.indices[t * 3 + 2], m.colors[t]);
    }
}

fn chunk(v: f64) -> i32 {
    (v / 1000.0).floor() as i32
}

// ---------------------------------------------------------------- what a lying boat stops

const PARTS: usize = 4; // of the ferry's length: a box may not reach farther than a chunk is searched beyond (World::obstacles_near)

// A box of a boat's space: its middle (x ahead, y to starboard), its half extents and its top over the still water.
fn part(b: &Boat, x: f64, y: f64, hu: f64, hv: f64, top: f64) -> Obstacle {
    let c = hull_point(b.x, b.y, b.angle, x, y);
    let mut t = Obstacle::new(KIND_BOAT);
    t.x = c.0;
    t.y = c.1;
    t.ux = js_cos(b.angle);
    t.uy = js_sin(b.angle);
    t.hu = hu;
    t.hv = hv;
    t.z0 = b.pose.z - hull(b.kind).draught as f64 - 5.0;
    t.top = b.pose.z + top;
    t
}

// What stops people and other boats. A small boat is one low box. The ferry is her hull up to just under the deck (a walker on it is over
// that, a swimmer is not), and on it the rails and the walls of the wheelhouse.
pub fn boxes(b: &Boat) -> Vec<Obstacle> {
    let h = hull(b.kind);
    let mut out: Vec<Obstacle> = Vec::new();
    if b.kind != FERRY {
        let o = outline(b.kind, b.x, b.y, b.angle);
        let mut t = part(b, 0.0, 0.0, o.2, o.3, h.sheer as f64 + 2.0);
        t.x = o.0;
        t.y = o.1;
        out.push(t);
        return out;
    }
    let deck = h.floor as f64;
    let half = (h.bow - h.stern) as f64 * 0.5 / PARTS as f64;
    for k in 0..PARTS {
        let x = h.stern as f64 + half * (2 * k + 1) as f64;
        out.push(part(b, x, 0.0, half, h.half as f64, deck - 4.0));
        for side in 0..2 {
            let y = (if side == 0 { -1.0 } else { 1.0 }) * boatmodel::RAIL_Y as f64;
            out.push(part(b, x, y, half, 2.0, deck + boatmodel::RAIL_HIGH as f64));
        }
    }
    for w in boatmodel::wheelhouse_walls().iter() {
        let (x0, x1, y0, y1) = (w[0] as f64, w[1] as f64, w[2] as f64, w[3] as f64);
        out.push(part(b, (x0 + x1) * 0.5, (y0 + y1) * 0.5, (x1 - x0) * 0.5, (y1 - y0) * 0.5, deck + boatmodel::HOUSE_HIGH as f64));
    }
    out
}

// The chunk that keeps a box: a small boat's is the boat's own, each of the ferry's that of its middle.
pub(crate) fn box_chunk(b: &Boat, t: &Obstacle) -> (i32, i32) {
    if b.kind == FERRY { (chunk(t.x), chunk(t.y)) } else { (chunk(b.x), chunk(b.y)) }
}

// ---------------------------------------------------------------- where they lie

// The ground as the chunk generator makes it, chunk by chunk as it is asked for.
pub(crate) struct Ground {
    chunks: Vec<Ctx>,
}

impl Ground {
    pub(crate) fn new() -> Ground {
        Ground { chunks: Vec::new() }
    }

    pub(crate) fn with(ctx: Ctx) -> Ground {
        Ground { chunks: vec![ctx] }
    }

    fn at_chunk(&mut self, world: &mut World, cx: i32, cy: i32) -> usize {
        for i in 0..self.chunks.len() {
            if self.chunks[i].cx == cx && self.chunks[i].cy == cy {
                return i;
            }
        }
        let seed = world.seed;
        self.chunks.push(Ctx::new(&seed, &mut world.cache, cx, cy));
        self.chunks.len() - 1
    }

    // The height of the ground's mesh and of the still water at (x, y).
    pub(crate) fn heights(&mut self, world: &mut World, x: f64, y: f64) -> (f64, f64) {
        let (cx, cy) = (chunk(x), chunk(y));
        let i = self.at_chunk(world, cx, cy);
        let c = &self.chunks[i];
        let (ox, oy) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
        let mut hn = [0.0f32; 121];
        let mut wn = [0.0f32; 121];
        let ni = (((x - ox) / 100.0).floor() as i32).max(0).min(9) as usize;
        let nj = (((y - oy) / 100.0).floor() as i32).max(0).min(9) as usize;
        for b in 0..2 {
            for a in 0..2 {
                let k = (nj + b) * 11 + ni + a;
                let px = ox + ((ni + a) as f64) * 100.0;
                let py = oy + ((nj + b) as f64) * 100.0;
                let h = c.ground(px, py) + c.bed(px, py);
                hn[k] = h as f32;
                wn[k] = c.water_node(k, h) as f32;
            }
        }
        (surf(&hn, x - ox, y - oy), surf(&wn, x - ox, y - oy))
    }

    // Is (x, y) free of roads, houses and airfields?
    fn clear(&mut self, world: &mut World, x: f64, y: f64) -> bool {
        let i = self.at_chunk(world, chunk(x), chunk(y));
        let c = &self.chunks[i];
        let lx = (((x - (c.cx as f64) * 1000.0) / 100.0).round() as i32).max(0).min(10) as usize;
        let ly = (((y - (c.cy as f64) * 1000.0) / 100.0).round() as i32).max(0).min(10) as usize;
        if c.road_nodes[ly * 11 + lx] < 220.0 {
            return false;
        }
        for k in 0..c.air.len() {
            if c.air[k].footprint_distance(x, y) < 250.0 {
                return false;
            }
        }
        for k in 0..c.nlots {
            let lot = c.lots[k];
            if ((lot.x as f64) * OMT_F - x).abs() < 700.0 && ((lot.y as f64) * OMT_F - y).abs() < 700.0 {
                let s = town::grid_spec_of(&c.seed, &lot, 0.0);
                let m = town::house_centre(&s);
                let r = s.w.max(s.d) * 0.5 + 60.0;
                if (m.0 - x) * (m.0 - x) + (m.1 - y) * (m.1 - y) < r * r {
                    return false;
                }
            }
        }
        for k in 0..c.olots.len() {
            let lot = c.olots[k];
            if (lot.px - x).abs() < 700.0 && (lot.py - y).abs() < 700.0 {
                let s = town::organic_spec_of(&c.seed, &lot);
                let m = town::house_centre(&s);
                let r = s.w.max(s.d) * 0.5 + 60.0;
                if (m.0 - x) * (m.0 - x) + (m.1 - y) * (m.1 - y) < r * r {
                    return false;
                }
            }
        }
        true
    }
}

// A boat of `kind` drawn up at a spot: bow on the sand, stern afloat. None where the shore does not allow it.
fn settle(world: &mut World, g: &mut Ground, kind: u8, paint: u8, s: &Spot) -> Option<Boat> {
    if island::cliff_share(&world.seed, s.x, s.y) > 0.0 {
        return None;
    }
    if by_quay(world, s.x, s.y) {
        return None;
    }
    let h = hull(kind);
    let angle = js_atan2(s.iy, s.ix); // the bow up the land
    let draught = h.draught as f64;
    let (stern, fore) = (h.stern as f64 + 4.0, h.bow as f64 * 0.6);
    // from landward, the first place where the stern floats
    let mut at = 200.0;
    while at >= -900.0 {
        let x = s.x + s.ix * at;
        let y = s.y + s.iy * at;
        at -= 12.0;
        let p = hull_point(x, y, angle, stern, 0.0);
        let back = g.heights(world, p.0, p.1);
        if back.0 > back.1 - draught - 1.0 {
            continue;
        }
        let level = back.1;
        // the quarters float too, the fore part rests on the bottom, nothing under it is a bank
        let q = hull_point(x, y, angle, stern, (h.half * 0.5) as f64);
        let r = hull_point(x, y, angle, stern, (-h.half * 0.5) as f64);
        if g.heights(world, q.0, q.1).0 > level - draught || g.heights(world, r.0, r.1).0 > level - draught {
            return None;
        }
        // nor in a river's course where it meets the lake: the current would press it along the shore, and a rower cannot back off
        if world.rivers {
            if let Some(net) = world.cache.network(&world.seed) {
                for n in 0..6 {
                    for side in [-1.0, 0.0, 1.0] {
                        let o = hull_point(x, y, angle, stern - 24.0 * n as f64, h.half as f64 * side);
                        if net.at(o.0, o.1).map_or(false, |r| r.dist < r.half) {
                            return None;
                        }
                    }
                }
            }
        }
        let f = hull_point(x, y, angle, fore, 0.0);
        let bed = g.heights(world, f.0, f.1).0;
        if bed < level - draught || bed > level + 10.0 {
            return None;
        }
        let tip = hull_point(x, y, angle, h.bow as f64, 0.0);
        if g.heights(world, tip.0, tip.1).0 > level + 16.0 {
            return None;
        }
        if !g.clear(world, x, y) || !g.clear(world, tip.0, tip.1) || !g.clear(world, p.0, p.1) {
            return None;
        }
        let pose = Pose { z: level, pitch: 0.0, roll: 0.0 }.beached(kind, bed);
        return Some(Boat { kind: kind, paint: paint, x: x, y: y, angle: angle, pose: pose });
    }
    None
}

// A boat of `kind` afloat off a spot, her bow to the land, as near to it as she floats everywhere. None where more land lies before the shore.
fn afloat(world: &mut World, g: &mut Ground, kind: u8, s: &Spot) -> Option<Boat> {
    if by_quay(world, s.x, s.y) || island::cliff_share(&world.seed, s.x, s.y) > 0.0 {
        return None;
    }
    for k in 1..13 {
        let far = 1000.0 * (k as f64);
        if island::coast_dist(&world.seed, s.x - s.ix * far, s.y - s.iy * far) >= 0.0 {
            return None;
        }
    }
    let angle = js_atan2(s.iy, s.ix);
    let mut out = 300.0;
    while out < 1500.0 {
        let (x, y) = (s.x - s.ix * out, s.y - s.iy * out);
        out += 25.0;
        let mut deep = true;
        for k in 0..samples(kind) {
            let l = sample(kind, k);
            let p = hull_point(x, y, angle, l.0, l.1);
            let h = g.heights(world, p.0, p.1);
            deep = deep && h.1 - h.0 >= hull(kind).draught as f64 + 2.0;
        }
        if deep {
            return Some(Boat { kind: kind, paint: 0, x: x, y: y, angle: angle, pose: Pose { z: WATER_Y, pitch: 0.0, roll: 0.0 } });
        }
    }
    None
}

// May somebody stand or swim at (x, y)?
fn free_spot(world: &World, x: f64, y: f64, scratch: &mut Vec<Obstacle>) -> bool {
    let z = world.footing(x, y).max(world.water(x, y) - STANDING_DEPTH);
    let mut px = x;
    let mut py = y;
    !(world.collide && world.collide_solid(&mut px, &mut py, BODY_RADIUS, z, scratch))
}

// Where one gets out of a boat on to dry or shallow ground within reach: the nearest there is.
pub(crate) fn ashore(world: &World, kind: u8, s: &BoatState, scratch: &mut Vec<Obstacle>) -> Option<(f64, f64)> {
    let h = hull(kind);
    let out = h.half as f64 + BODY_RADIUS + 6.0;
    let level = level_at(world, kind, s.x, s.y, s.angle);
    // dry ground if there is any within reach, else shallows
    for pass in 0..2 {
        let most = if pass == 0 { 0.0 } else { STANDING_DEPTH };
        for ring in 0..6 {
            let more = (ring as f64) * 18.0;
            let mut best = 1.0e9;
            let mut found: Option<(f64, f64)> = None;
            for k in 0..16 {
                let (lx, ly) = if k < 10 {
                    // beside the hull, both sides
                    let along = h.stern as f64 + length(kind) * ((k / 2) as f64) / 4.0;
                    (along, if k % 2 == 0 { -out - more } else { out + more })
                } else {
                    // past the ends
                    let side = ((k % 3) as f64 - 1.0) * 30.0;
                    let end = if k < 13 { h.bow as f64 + BODY_RADIUS + 6.0 + more } else { h.stern as f64 - BODY_RADIUS - 6.0 - more };
                    (end, side)
                };
                let p = hull_point(s.x, s.y, s.angle, lx, ly);
                let deep = world.water_over(p.0, p.1);
                let up = world.footing(p.0, p.1) - level;
                if deep <= most && up < 45.0 && deep < best && free_spot(world, p.0, p.1, scratch) {
                    best = deep;
                    found = Some(p);
                }
            }
            if found.is_some() {
                return found;
            }
        }
    }
    None
}

// On to the ferry's own deck, before the wheelhouse's door.
pub(crate) fn on_deck(s: &BoatState) -> (f64, f64) {
    hull_point(s.x, s.y, s.angle, 0.0, boatmodel::DOOR_STEP as f64)
}

// The deck of a ferry that lies: what a walker stands on there (World::raft_surface).
pub(crate) fn deck_of(b: &Boat) -> Raft {
    let h = hull(FERRY);
    Raft { x: b.x, y: b.y, ux: js_cos(b.angle), uy: js_sin(b.angle), hl: h.bow as f64 + boatmodel::FLAP as f64, hw: h.half as f64, z: WATER_Y + h.floor as f64 }
}

// Into the water beside the boat.
pub(crate) fn overboard(world: &World, kind: u8, s: &BoatState, scratch: &mut Vec<Obstacle>) -> Option<(f64, f64)> {
    let out = hull(kind).half as f64 + BODY_RADIUS + 6.0;
    for side in 0..2 {
        for k in 0..3 {
            let p = hull_point(s.x, s.y, s.angle, (k as f64 - 1.0) * 35.0, if side == 0 { -out } else { out });
            if free_spot(world, p.0, p.1, scratch) {
                return Some(p);
            }
        }
    }
    None
}

// ---------------------------------------------------------------- the survey

// How far out the shore round (mx, my) is along (ux, uy), from `far` inwards: 0 if there is no land on the way.
fn shore_from(seed: &Seed, mx: f64, my: f64, ux: f64, uy: f64, far: f64, step: f64) -> f64 {
    let mut r = far;
    while r > 0.0 && island::coast_dist(seed, mx + ux * r, my + uy * r) < 0.0 {
        r -= step;
    }
    if r <= 0.0 {
        return 0.0;
    }
    let mut lo = r;
    let mut hi = r + step;
    for _i in 0..9 {
        let m = (lo + hi) * 0.5;
        if island::coast_dist(seed, mx + ux * m, my + uy * m) < 0.0 {
            hi = m;
        } else {
            lo = m;
        }
    }
    lo
}

fn spot_at(seed: &Seed, x: f64, y: f64) -> Spot {
    let n = island::inland(seed, x, y);
    Spot { x: x, y: y, ix: n.0, iy: n.1 }
}

fn draw(seed: &Seed, x: f64, y: f64, salt: i32) -> f64 {
    hash2((js_round(x) as i32) ^ (seed.sh as i32), js_round(y) as i32, salt)
}

const RAYS: usize = 2400;

fn survey_coast(world: &World, start: (f64, f64), villages: &Vec<(f64, f64)>, out: &mut Vec<Berth>) {
    let seed = &world.seed;
    let far = island::land_radius(seed.island) + 120000.0 * island::main_scale(seed.island);
    let mut coast: Vec<(f64, f64)> = Vec::new();
    for i in 0..RAYS {
        let a = TAU64 * (i as f64) / (RAYS as f64);
        let (ux, uy) = (js_cos(a), js_sin(a));
        let r = shore_from(seed, 0.0, 0.0, ux, uy, far, 1500.0);
        coast.push((ux * r, uy * r));
    }
    let sandy = |i: usize| island::cliff_share(seed, coast[i].0, coast[i].1) == 0.0;
    // the one nearest the start first, with spots up to 250 m either way along the coast
    let mut best = 1.0e30;
    let mut near = 0;
    for i in 0..RAYS {
        let dx = coast[i].0 - start.0;
        let dy = coast[i].1 - start.1;
        let d = dx * dx + dy * dy;
        if d < best && sandy(i) {
            best = d;
            near = i;
        }
    }
    let mut spots: Vec<Spot> = Vec::new();
    let p = coast[near];
    spots.push(spot_at(seed, p.0, p.1));
    let n = island::inland(seed, p.0, p.1);
    for k in 1..33 {
        // along the shore, to both sides in turn
        let along = (((k + 1) / 2) as f64) * if k % 2 == 1 { 420.0 } else { -420.0 };
        let mx = p.0 - n.1 * along;
        let my = p.1 + n.0 * along;
        let m = island::inland(seed, mx, my);
        let d = island::coast_dist(seed, mx, my);
        let (x, y) = (mx - m.0 * d, my - m.1 * d);
        if (x - p.0) * (x - p.0) + (y - p.1) * (y - p.1) < 8000.0 * 8000.0 {
            spots.push(spot_at(seed, x, y));
        }
    }
    out.push(Berth { what: AT_START, of: 0, x: p.0, y: p.1, want: 1, spots: spots, settled: false });
    // then one every 400 to 900 m of sand, twice as close by the villages
    let mut run = 0.0;
    let mut next = 8000.0;
    for i in 1..RAYS {
        let a = coast[i - 1];
        let b = coast[i];
        if !sandy(i) {
            continue;
        }
        run += ((b.0 - a.0) * (b.0 - a.0) + (b.1 - a.1) * (b.1 - a.1)).sqrt().min(2500.0);
        if run < next {
            continue;
        }
        run = 0.0;
        let mut village = false;
        for k in 0..villages.len() {
            let dx = villages[k].0 - b.0;
            let dy = villages[k].1 - b.1;
            village = village || dx * dx + dy * dy < 20000.0 * 20000.0;
        }
        next = (13500.0 + 16000.0 * draw(seed, b.0, b.1, 481)) * if village { 0.5 } else { 1.0 };
        if (b.0 - p.0) * (b.0 - p.0) + (b.1 - p.1) * (b.1 - p.1) < 6000.0 * 6000.0 {
            continue;
        }
        let mut spots: Vec<Spot> = Vec::new();
        for k in 0..5 {
            let j = if k == 0 { i } else if k % 2 == 1 { i + (k + 1) / 2 } else { i - k / 2 };
            let c = coast[j % RAYS];
            spots.push(spot_at(seed, c.0, c.1));
        }
        out.push(Berth { what: if village { AT_VILLAGE } else { AT_COAST }, of: 0, x: b.0, y: b.1, want: if village && draw(seed, b.0, b.1, 482) < 0.5 { 2 } else { 1 }, spots: spots, settled: false });
    }
}

// One or two boats on every islet that has a sandy shore: spots all round it, those that face the main island first.
fn survey_islets(world: &World, out: &mut Vec<Berth>) {
    let seed = &world.seed;
    const TURNS: [f64; 16] = [0.0, 3.14159, 0.5, -0.5, 1.0, -1.0, 1.57, -1.57, 2.1, -2.1, 2.6, -2.6, 0.25, -0.25, 1.3, -1.3];
    for i in 0..island::ISLETS {
        let e = island::islet(seed.sh, seed.island, i);
        if e.kind == island::ISLET_NONE {
            continue;
        }
        let home = js_atan2(-e.y, -e.x);
        let mut spots: Vec<Spot> = Vec::new();
        for k in 0..TURNS.len() {
            let a = home + TURNS[k];
            let (ux, uy) = (js_cos(a), js_sin(a));
            let r = shore_from(seed, e.x, e.y, ux, uy, e.r * 1.3, 500.0);
            if r > 0.0 {
                let (x, y) = (e.x + ux * r, e.y + uy * r);
                if island::cliff_share(seed, x, y) == 0.0 {
                    spots.push(spot_at(seed, x, y));
                }
            }
        }
        if spots.len() > 0 {
            out.push(Berth { what: AT_ISLET, of: i as u32, x: e.x, y: e.y, want: if e.r < 10000.0 { 1 } else { 2 }, spots: spots, settled: false });
        }
    }
}

// One at about every other lake that is at least 60 m across.
fn survey_lakes(world: &World, out: &mut Vec<Berth>) {
    let net = match world.cache.network(&world.seed) {
        Some(n) => n,
        None => return,
    };
    let mut big = 0;
    for q in 0..net.pools.len() {
        let pool = &net.pools[q];
        let w = pool.w;
        let mut wet = 0;
        let mut shore: Vec<(i32, i32)> = Vec::new();
        for j in pool.j0..(pool.j0 + pool.h) {
            for i in pool.i0..(pool.i0 + w) {
                if !pool.has(i, j) {
                    continue;
                }
                wet += 1;
                if !(pool.has(i + 1, j) && pool.has(i - 1, j) && pool.has(i, j + 1) && pool.has(i, j - 1)) {
                    shore.push((i, j));
                }
            }
        }
        // as much water as a round lake of 60 m
        if wet < 314 || shore.len() == 0 {
            continue;
        }
        big += 1;
        if big % 2 == 0 {
            continue;
        }
        let mut spots: Vec<Spot> = Vec::new();
        for k in 0..24 {
            let at = shore[(k * shore.len() / 24 + (q * 7) % shore.len()) % shore.len()];
            // up the land: towards the dry nodes about it
            let mut ix = 0.0;
            let mut iy = 0.0;
            for dj in -3..4 {
                for di in -3..4 {
                    if !pool.has(at.0 + di, at.1 + dj) {
                        ix += di as f64;
                        iy += dj as f64;
                    }
                }
            }
            let l = (ix * ix + iy * iy).sqrt();
            if l > 0.5 {
                spots.push(Spot { x: (at.0 as f64) * 100.0, y: (at.1 as f64) * 100.0, ix: ix / l, iy: iy / l });
            }
        }
        if spots.len() > 0 {
            out.push(Berth { what: AT_LAKE, of: q as u32, x: spots[0].x, y: spots[0].y, want: 1, spots: spots, settled: false });
        }
    }
}

// Every place where boats lie in the world as it is.
pub fn survey(world: &World, start: (f64, f64)) -> Vec<Berth> {
    let mut out: Vec<Berth> = Vec::new();
    let seed = &world.seed;
    if !world.sea || seed.island == 0 {
        return out;
    }
    let mut villages: Vec<(f64, f64)> = Vec::new();
    let region = 40.0 * OMT_F; // roads.rs: a region of the lattice has one town at most
    let q = (island::land_radius(seed.island) / region) as i32 + 2;
    for ty in -q..(q + 1) {
        for tx in -q..(q + 1) {
            let t = town_at(seed, tx, ty);
            if t.ok {
                villages.push(((t.cx as f64) * OMT_F, (t.cy as f64) * OMT_F));
            }
        }
    }
    survey_coast(world, start, &villages, &mut out);
    survey_islets(world, &mut out);
    survey_lakes(world, &mut out);
    survey_ferry(world, &mut out); // last: the numbers of the other berths stay as they were
    survey_quays(world, &mut out);
    out
}

// The boats made fast at the piers.
fn survey_quays(world: &World, out: &mut Vec<Berth>) {
    let net = match world.cache.laid(&world.seed) {
        Some(n) if n.civic => n,
        _ => return,
    };
    for i in 0..MOORED.len() {
        if let Some(q) = net.places.quay(MOORED[i].0) {
            let (x, y) = q.at.at(MOORED[i].2, MOORED[i].3);
            out.push(Berth { what: AT_QUAY, of: i as u32, x: x, y: y, want: 1, spots: vec![Spot { x: x, y: y, ix: q.at.ux, iy: q.at.uy }], settled: false });
        }
    }
}

// Is (x, y) on one of the quays' floors (deck.rs) or so near one that a boat on the beach there would touch it? The ground that a berth is
// looked for on does not have them.
fn by_quay(world: &World, x: f64, y: f64) -> bool {
    const CLEAR: f64 = 420.0; // (a boat is settled up to 200 inland and 900 out from its spot, along the shore's slope)
    let net = match world.cache.laid(&world.seed) {
        Some(n) if n.civic => n,
        _ => return false,
    };
    for q in net.places.quays.iter() {
        let (a, o) = q.at.of(x, y);
        for d in q.decks.iter() {
            if a > d.a0 - CLEAR && a < d.a1 + CLEAR && o > d.o0 - CLEAR && o < d.o1 + CLEAR {
                return true;
            }
        }
    }
    false
}

// The ferry's berth at the main island's landing, where the landings are built (with public buildings, as deck.rs's floors).
pub(crate) fn ferry_berth(world: &World) -> Option<Berth> {
    let net = match world.cache.laid(&world.seed) {
        Some(n) if n.civic => n,
        _ => return None,
    };
    let q = net.places.quay(places::FERRY)?;
    let (x, y) = q.at.at(FERRY_BERTH_A - hull(FERRY).stern as f64, FERRY_BERTH_O);
    Some(Berth { what: AT_FERRY, of: 0, x: x, y: y, want: 1, spots: vec![Spot { x: x, y: y, ix: -q.at.ux, iy: -q.at.uy }], settled: false })
}

fn survey_ferry(world: &World, out: &mut Vec<Berth>) {
    if let Some(b) = ferry_berth(world) {
        out.push(b);
    }
}

// The boats of a berth, where its spots let them lie. What a berth gets does not depend on the others.
pub(crate) fn boats_at(world: &mut World, berth: &Berth) -> Vec<Boat> {
    let mut g = Ground { chunks: Vec::new() };
    let mut there: Vec<Boat> = Vec::new();
    let what = berth.what;
    for k in 0..berth.spots.len() {
        if there.len() >= berth.want {
            break;
        }
        let s = berth.spots[k];
        if what == AT_FERRY || what == AT_QUAY {
            // they lie where the landing or the pier was built for them, with nothing to try
            let (kind, paint) = if what == AT_FERRY { (FERRY, 0) } else { (MOORED[berth.of as usize].1, MOORED[berth.of as usize].4) };
            there.push(Boat { kind: kind, paint: paint, x: s.x, y: s.y, angle: js_atan2(s.iy, s.ix), pose: Pose { z: WATER_Y, pitch: 0.0, roll: 0.0 } });
            break;
        }
        if there.iter().any(|b| (b.x - s.x) * (b.x - s.x) + (b.y - s.y) * (b.y - s.y) < 450.0 * 450.0) {
            continue;
        }
        let pick = draw(&world.seed, s.x, s.y, 483);
        // rowing boats by the lakes; a motor boat now and then on the coast, more often at a village
        let motor = if what == AT_LAKE { 0.0 } else if what == AT_VILLAGE { 0.35 } else if what == AT_ISLET { 0.25 } else { 0.18 };
        let kind = if pick < motor { MOTOR } else { ROW };
        let paint = ((draw(&world.seed, s.x, s.y, 484) * (PAINTS as f64)) as usize).min(PAINTS - 1) as u8;
        let mut b = settle(world, &mut g, kind, paint, &s);
        if b.is_none() && kind == MOTOR {
            b = settle(world, &mut g, ROW, paint, &s);
        }
        if let Some(b) = b {
            there.push(b);
        }
    }
    there
}

// ---------------------------------------------------------------- the fleet

impl Boats {
    pub fn new() -> Boats {
        let mut meshes: Vec<SkinMesh> = Vec::new();
        for k in 0..KINDS {
            for p in 0..PAINTS {
                meshes.push(boat_mesh(k as u8, p as u8, false));
                meshes.push(boat_mesh(k as u8, p as u8, true));
            }
        }
        Boats { meshes: meshes, berths: Vec::new(), standing: Vec::new(), left: Vec::new(), homes: Vec::new(), from: None, clock: Clock::new(), driven: None, left_at: None, start: (0.0, 0.0), tag: 0, stamps: 0, wake: Vec::new(), wake_wait: 0.0, off: [0.0, 0.0, 0.0], follow_yaw: 0.0, look_yaw: 0.0, look_pitch: 0.0, idle: 0.0, cam_yaw: 0.0, cam_pitch: 0.0, scratch: Vec::new(), shared: None }
    }

    // For a world that several play in (Game::enable_shared): the boats that lie are the server's records' and the seed's.
    pub fn shared() -> Boats {
        let mut b = Boats::new();
        b.shared = Some(Sea::new());
        b
    }

    // Where the player of this world starts: a boat lies on the coast nearest to it.
    pub fn set_start(&mut self, start: (f64, f64)) {
        if start != self.start {
            self.start = start;
            self.tag = 0;
        }
    }

    // For Game::fingerprint.
    pub fn mix(&self, m: &mut Mix) {
        if let Some(d) = &self.driven {
            m.int(d.kind as i64);
            let v = [d.state.x, d.state.y, d.state.angle, d.state.vx, d.state.vy, d.state.rate, d.state.wheel, d.state.engine, d.state.stroke, d.state.stuck];
            for i in 0..v.len() {
                m.long(v[i]);
            }
        }
        m.int(self.standing.len() as i64);
        for s in self.standing.iter() {
            m.flag(s.taken);
        }
        m.int(self.left.len() as i64);
        for b in self.left.iter() {
            m.long(b.x);
            m.long(b.y);
            m.long(b.angle);
        }
        m.real(self.follow_yaw);
    }

    // Another world (or the switch turned) starts over.
    fn retag(&mut self, world: &World) {
        let tag = 1 + ((world.seed.sh as u64) << 8) + ((world.organic as u64) << 1) + ((world.rivers as u64) << 2) + ((world.sea as u64) << 3) + ((world.relief as u64) << 4) + ((world.roads as u64) << 5) + ((world.seed.civic as u64) << 6) + ((world.island as u64) << 40);
        if tag == self.tag {
            return;
        }
        self.tag = tag;
        self.berths = survey(world, self.start);
        self.standing.clear();
        self.left.clear();
        self.homes.clear();
        self.from = None;
        self.left_at = None;
        self.driven = None;
        self.wake.clear();
    }

    pub(crate) fn launch(&mut self, b: Boat, berth: u32) {
        let ox = (chunk(b.x) as f64) * 1000.0;
        let oy = (chunk(b.y) as f64) * 1000.0;
        let mut batch = Batch::new();
        let mut far = Batch::new();
        bake(&mut batch, &self.meshes[mesh_index(b.kind, b.paint, false)], &b, ox, oy);
        bake(&mut far, &self.meshes[mesh_index(b.kind, b.paint, true)], &b, ox, oy);
        batch.finish();
        far.finish();
        self.stamps = self.stamps.wrapping_add(1);
        self.standing.push(Standing { boat: b, berth: berth, taken: false, batch: batch, far: far, stamp: self.stamps });
    }

    // Lays the boats of berth i where its spots let them.
    fn settle_berth(&mut self, world: &mut World, i: usize) {
        self.berths[i].settled = true;
        for b in boats_at(world, &self.berths[i]) {
            self.launch(b, i as u32);
        }
    }

    // Every boat lies where its berth is again, as nobody had ever been in one.
    pub fn start_over(&mut self) {
        self.tag = 0;
    }

    // One boat of each kind at the shore nearest to (x, y), apart from each other: the small ones drawn up on the beach, the ferry afloat where the open
    // sea is before her. The answer: how many kinds found no place. (The test map, testmap.rs.)
    pub fn lay_fleet(&mut self, world: &mut World, x: f64, y: f64) -> usize {
        const APART: f64 = 700.0;
        const RAYS_OUT: usize = 256;
        self.retag(world);
        // the shore all round, the nearest first
        let mut shore: Vec<(f64, Spot)> = Vec::new();
        for i in 0..RAYS_OUT {
            let a = TAU64 * (i as f64) / (RAYS_OUT as f64);
            let (ux, uy) = (js_cos(a), js_sin(a));
            let mut r = 0.0;
            while r < 60000.0 && island::coast_dist(&world.seed, x + ux * r, y + uy * r) > 0.0 {
                r += 50.0;
            }
            if r < 60000.0 {
                shore.push((r, spot_at(&world.seed, x + ux * r, y + uy * r)));
            }
        }
        shore.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(core::cmp::Ordering::Equal));
        let mut g = Ground { chunks: Vec::new() };
        let mut laid: Vec<Boat> = Vec::new();
        for kind in [ROW, MOTOR, FERRY] {
            for (_, s) in shore.iter() {
                if laid.iter().any(|b| (b.x - s.x) * (b.x - s.x) + (b.y - s.y) * (b.y - s.y) < APART * APART) {
                    continue;
                }
                let found = if kind == FERRY { afloat(world, &mut g, kind, s) } else { settle(world, &mut g, kind, 0, s) };
                if let Some(b) = found {
                    laid.push(b);
                    break;
                }
            }
        }
        // no boat of the seed's comes to lie in one of them
        self.berths.retain(|t| t.what == AT_QUAY || t.what == AT_FERRY || !laid.iter().any(|b| t.spots.iter().any(|s| (b.x - s.x) * (b.x - s.x) + (b.y - s.y) * (b.y - s.y) < 4.0 * APART * APART)));
        self.standing.clear();
        for b in self.berths.iter_mut() {
            b.settled = false;
        }
        for b in laid.iter() {
            let what = if b.kind == FERRY { AT_FERRY } else { AT_START };
            self.berths.push(Berth { what: what, of: 0, x: b.x, y: b.y, want: 1, spots: Vec::new(), settled: true });
            self.launch(*b, (self.berths.len() - 1) as u32);
        }
        KINDS - laid.len()
    }

    // Settles every berth at once (checks).
    pub fn settle_all(&mut self, world: &mut World) {
        self.retag(world);
        for i in 0..self.berths.len() {
            if !self.berths[i].settled {
                self.settle_berth(world, i);
            }
        }
    }

    // Where to stand on the land before the bow of a boat that lies near (x, y), and the way to look at it: the nearest berths' first.
    pub fn bows(&mut self, world: &mut World, x: f64, y: f64) -> Vec<(f64, f64, f32)> {
        self.retag(world);
        let mut order: Vec<(f64, usize)> = Vec::new();
        for (i, b) in self.berths.iter().enumerate() {
            order.push(((b.x - x) * (b.x - x) + (b.y - y) * (b.y - y), i));
        }
        order.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(core::cmp::Ordering::Equal));
        let mut out: Vec<(f64, f64, f32)> = Vec::new();
        for (_, i) in order.iter().take(8) {
            if self.berths[*i].what == AT_FERRY || self.berths[*i].what == AT_QUAY {
                continue; // there is no beach before their bows
            }
            if !self.berths[*i].settled {
                self.settle_berth(world, *i);
            }
            for s in self.standing.iter() {
                if s.berth as usize == *i && !s.taken {
                    let (c, q) = (js_cos(s.boat.angle), js_sin(s.boat.angle));
                    let off = hull(s.boat.kind).bow as f64 + 50.0;
                    out.push((s.boat.x + c * off, s.boat.y + q * off, atan2(c as f32, q as f32)));
                }
            }
        }
        out
    }

    // Once a frame, after the world has streamed: the berths near (ccx, ccy) get their boats, and the loaded chunks know of them.
    pub fn stream(&mut self, world: &mut World, ccx: i32, ccy: i32) {
        if self.shared.is_some() {
            self.lie(world, ccx, ccy, BOAT_RADIUS.min(world.radius - 1));
            return;
        }
        self.retag(world);
        if !world.sea {
            return;
        }
        let rad = BOAT_RADIUS.min(world.radius - 1);
        let mut done = 0;
        for i in 0..self.berths.len() {
            if done >= SETTLE_PER_FRAME {
                break;
            }
            let b = &self.berths[i];
            // an islet's spots go all round it
            let rad = if b.what == AT_FERRY { FERRY_SETTLED } else { SETTLED };
            if !b.settled && (chunk(b.x) - ccx).abs() <= rad && (chunk(b.y) - ccy).abs() <= rad {
                self.settle_berth(world, i);
                done += 1;
            }
        }
        self.sync(world, ccx, ccy, rad);
    }

    // Puts the boats that lie near into their chunks' obstacles where they are not (a chunk built again has lost them), and the ferry's deck
    // where one can stand on it.
    fn sync(&self, world: &mut World, ccx: i32, ccy: i32, rad: i32) {
        self.refloat(world);
        for i in 0..(self.standing.len() + self.left.len()) {
            let b = if i < self.standing.len() {
                if self.standing[i].taken {
                    continue;
                }
                self.standing[i].boat
            } else {
                self.left[i - self.standing.len()]
            };
            let (cx, cy) = (chunk(b.x), chunk(b.y));
            if (cx - ccx).abs() > rad || (cy - ccy).abs() > rad {
                continue;
            }
            for t in boxes(&b).iter() {
                let w = match world.get(box_chunk(&b, t).0, box_chunk(&b, t).1) {
                    Some(w) => w,
                    None => continue,
                };
                let obs = &mut world.slots[w].obs;
                let mut there = false;
                for k in 0..obs.len() {
                    there = there || (obs[k].kind == KIND_BOAT && obs[k].x == t.x && obs[k].y == t.y && obs[k].top == t.top);
                }
                if !there {
                    obs.push(*t);
                }
            }
        }
    }

    // The decks of the ferries that lie: what a walker stands on there (World::house_surface).
    fn refloat(&self, world: &mut World) {
        world.rafts.clear();
        for b in self.lying().iter() {
            if b.kind == FERRY {
                world.rafts.push(deck_of(b));
            }
        }
    }

    fn unlist(world: &mut World, b: &Boat) {
        for t in boxes(b).iter() {
            if let Some(w) = world.get(box_chunk(b, t).0, box_chunk(b, t).1) {
                let obs = &mut world.slots[w].obs;
                let mut keep = 0;
                for k in 0..obs.len() {
                    if !(obs[k].kind == KIND_BOAT && obs[k].x == t.x && obs[k].y == t.y) {
                        obs[keep] = obs[k];
                        keep += 1;
                    }
                }
                obs.truncate(keep);
            }
        }
    }

    // ---------------------------------------------------------------- getting in and out

    pub fn driving(&self) -> bool {
        self.driven.is_some()
    }

    // The boats that lie about: those of the berths not taken, then those the player left.
    pub fn lying(&self) -> Vec<Boat> {
        let mut out: Vec<Boat> = Vec::new();
        for s in self.standing.iter() {
            if !s.taken {
                out.push(s.boat);
            }
        }
        for b in self.left.iter() {
            out.push(*b);
        }
        out
    }

    // The berth of each boat that lies at one, with the boat (checks).
    pub fn berthed(&self) -> Vec<(usize, Boat)> {
        let mut out: Vec<(usize, Boat)> = Vec::new();
        for s in self.standing.iter() {
            out.push((s.berth as usize, s.boat));
        }
        out
    }

    // The nearest boat that F would take from (x, y): the distance to its outline and its number, for `board`.
    pub fn in_reach(&self, x: f64, y: f64) -> Option<(f64, usize)> {
        let mut best: Option<(f64, usize)> = None;
        let mut bd = ENTER_RANGE;
        for i in 0..(self.standing.len() + self.left.len()) {
            let b = if i < self.standing.len() {
                if self.standing[i].taken {
                    continue;
                }
                self.standing[i].boat
            } else {
                self.left[i - self.standing.len()]
            };
            if (b.x - x).abs() > 500.0 || (b.y - y).abs() > 500.0 {
                continue;
            }
            let d = outline_distance(b.kind, b.x, b.y, b.angle, x, y);
            if d <= bd || (b.kind == FERRY && best.is_none() && d <= FERRY_REACH) {
                bd = d;
                best = Some((d, i));
            }
        }
        best
    }

    // The kind of boat i (of in_reach).
    pub fn kind_of(&self, i: usize) -> u8 {
        if i < self.standing.len() {
            self.standing[i].boat.kind
        } else {
            self.left[i - self.standing.len()].kind
        }
    }

    pub(crate) fn begin(&mut self, b: &Boat) {
        self.left_at = None;
        self.driven = Some(Driven { state: BoatState::at(b.x, b.y, b.angle), kind: b.kind, paint: b.paint, pose: b.pose, spin: 0.0, aground: false, heave: [0.0, 0.0, 0.0], trim: b.pose.pitch, lean: 0.0 });
        self.wake.clear();
        self.look_yaw = 0.0;
        self.look_pitch = 0.0;
        self.idle = LOOK_HOLD;
    }

    // Gets into boat i (of in_reach). `yaw` and `camera` are the camera as it is, so that the chase camera eases from there.
    pub fn board(&mut self, world: &mut World, i: usize, yaw: f32, camera: (f64, f64, f64)) {
        let b;
        if i < self.standing.len() {
            if self.standing[i].taken {
                return;
            }
            self.standing[i].taken = true;
            b = self.standing[i].boat;
            self.from = Some(i);
        } else if i - self.standing.len() < self.left.len() {
            b = self.left.swap_remove(i - self.standing.len());
            self.from = self.homes.swap_remove(i - self.standing.len()).0;
        } else {
            return;
        }
        Boats::unlist(world, &b);
        self.refloat(world);
        self.begin(&b);
        self.off = [camera.0 - b.x, camera.1 - b.y, camera.2 - (b.pose.z + cam_up(b.kind))];
        self.follow_yaw = yaw;
        self.cam_yaw = yaw;
        self.cam_pitch = CAM_PITCH;
    }

    // Puts the player into a boat at a place (checks and the console).
    pub fn put_driven(&mut self, world: &World, x: f64, y: f64, angle: f64, kind: u8, paint: u8) {
        self.retag(world);
        let b = Boat { kind: kind, paint: paint, x: x, y: y, angle: angle, pose: resting(world, kind, x, y, angle) };
        self.from = None;
        self.begin(&b);
        self.off = [0.0, 0.0, 0.0];
        self.follow_yaw = atan2(-(cos(angle as f32)), -(sin(angle as f32)));
    }

    pub fn driven_label(&self) -> &'static str {
        match &self.driven {
            Some(d) => if d.kind == FERRY { "FERRY" } else if d.kind == MOTOR { "MOTOR BOAT" } else { "ROWING BOAT" },
            None => "BOAT",
        }
    }

    // How loud the boat is to who listens for it, 0 to 1 (survival).
    pub fn noise(&self) -> f64 {
        match &self.driven {
            Some(d) => {
                if d.kind != ROW {
                    0.2 + 0.8 * d.state.engine.abs()
                } else if d.state.engine != 0.0 {
                    0.04
                } else {
                    0.0
                }
            }
            None => 0.0,
        }
    }

    // The wake of the driven boat for drawing it (Game::wake_line): its line relative to (ox, oy) in renderer units, the oldest point first
    // (x, z, the age and how strong, 0 to 1), ending along the hull. Returns half the beam; nothing on land.
    pub fn wake_line(&self, ox: f64, oy: f64, out: &mut Vec<[f32; 4]>) -> f32 {
        let d = match &self.driven {
            Some(d) => d,
            None => return 0.0,
        };
        let strong = |speed: f64| -> f32 { ((speed / 260.0).min(1.0) as f32).sqrt() };
        for p in self.wake.iter() {
            out.push([((p.x - ox) * 0.01) as f32, ((p.y - oy) * 0.01) as f32, (p.age / WAKE_LASTS) as f32, strong(p.speed)]);
        }
        let h = hull(d.kind);
        let s = &d.state;
        for along in [h.stern as f64, 0.35 * (h.bow as f64)] {
            let p = hull_point(s.x, s.y, s.angle, along, 0.0);
            out.push([((p.0 - ox) * 0.01) as f32, ((p.1 - oy) * 0.01) as f32, 0.0, strong(s.speed())]);
        }
        h.half * 0.01
    }

    // One frame in the boat: up and down are ahead and astern, left and right steer, the mouse looks around. `t` is Game::seconds.
    // The chunks under the boat are made at once.
    pub fn step(&mut self, world: &mut World, input: &Input, mouse_sens: f32, t: f64) {
        let mut d = match self.driven {
            Some(d) => d,
            None => return,
        };
        let dt = input.dt as f64;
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
        world.stream(chunk(d.state.x), chunk(d.state.y), 1, 0);
        let n = ((dt / SUBSTEP) as i32 + 1).max(1).min(8);
        let h = dt / (n as f64);
        for _i in 0..n {
            d.state = step_on(world, d.kind, &d.state, throttle, steer, h, &mut self.scratch);
        }
        d.aground = grounding(world, d.kind, d.state.x, d.state.y, d.state.angle) > 0.0;
        self.pose(world, &mut d, dt, t);
        self.follow_wake(&d, dt);
        self.driven = Some(d);
        self.chase(&d, input, mouse_sens);
    }

    // The drawn hull: it follows the swell, trims when it planes and leans into a turn.
    pub(crate) fn pose(&self, world: &World, d: &mut Driven, dt: f64, t: f64) {
        let u = d.state.ahead();
        let w = swell(world, d.kind, d.state.x, d.state.y, d.state.angle, t);
        let k = (18.0 * dt).min(1.0);
        for i in 0..3 {
            d.heave[i] += (w[i] - d.heave[i]) * k;
        }
        let trim = if d.kind == FERRY {
            0.0
        } else if d.kind == MOTOR {
            // the bow rises as she gathers way and comes down again when she planes
            0.11 * smooth01(u / 140.0) * (1.0 - 0.75 * smooth01((u - 150.0) / 160.0))
        } else if d.state.engine != 0.0 && d.state.stroke < 3.141592653589793 {
            0.02 * js_sin(d.state.stroke) * d.state.engine
        } else {
            0.0
        };
        let lean = if d.kind == FERRY { 0.0 } else { (d.state.rate * u.abs() * 0.00045).max(-0.12).min(0.12) };
        let slow = (4.0 * dt).min(1.0);
        d.trim += (trim - d.trim) * slow;
        d.lean += (lean - d.lean) * slow;
        let level = level_at(world, d.kind, d.state.x, d.state.y, d.state.angle);
        let z = level + d.heave[0] + lift(d.kind, d.trim, d.lean);
        let mut pose = Pose { z: z, pitch: d.heave[1] + d.trim, roll: d.heave[2] + d.lean };
        if d.aground && d.kind != FERRY {
            let h = hull(d.kind);
            let fore = hull_point(d.state.x, d.state.y, d.state.angle, h.bow as f64 * 0.6, 0.0);
            let lying = Pose { z: level, pitch: 0.0, roll: 0.0 }.beached(d.kind, world.footing(fore.0, fore.1));
            if lying.pitch > pose.pitch {
                pose.pitch = lying.pitch;
                pose.z = pose.z.max(lying.z);
            }
        }
        d.pose = pose;
        d.spin = wrap64(d.spin + d.state.engine * 60.0 * dt);
    }

    pub(crate) fn follow_wake(&mut self, d: &Driven, dt: f64) {
        let mut keep = 0;
        for i in 0..self.wake.len() {
            self.wake[i].age += dt;
            if self.wake[i].age < WAKE_LASTS {
                self.wake[keep] = self.wake[i];
                keep += 1;
            }
        }
        self.wake.truncate(keep);
        self.wake_wait -= dt;
        if self.wake_wait <= 0.0 && d.state.speed() > 25.0 {
            self.wake_wait = WAKE_EVERY;
            if self.wake.len() >= WAKE_POINTS {
                self.wake.remove(0);
            }
            let p = hull_point(d.state.x, d.state.y, d.state.angle, hull(d.kind).stern as f64, 0.0);
            self.wake.push(WakePoint { x: p.0, y: p.1, angle: d.state.angle, speed: d.state.speed(), age: 0.0 });
        }
    }

    // The chase camera, as the cars' (cars.rs).
    pub(crate) fn chase(&mut self, d: &Driven, input: &Input, mouse_sens: f32) {
        let dt = input.dt;
        let a = d.state.angle as f32;
        let behind = atan2(-cos(a), -sin(a));
        self.follow_yaw = wrap(self.follow_yaw + wrap(behind - self.follow_yaw) * (2.5 * dt).min(1.0));
        let dx = input.mouse_dx();
        let dy = input.mouse_dy();
        if dx != 0 || dy != 0 {
            self.look_yaw = wrap(self.look_yaw - (dx as f32) * mouse_sens);
            self.look_pitch = clamp(self.look_pitch - (dy as f32) * mouse_sens, -0.8, SIGHT_UP - CAM_PITCH);
            self.idle = 0.0;
        } else {
            self.idle += dt;
            if self.idle > LOOK_HOLD && d.state.speed() > 20.0 {
                let k = 1.0 - (2.0 * dt).min(1.0);
                self.look_yaw = self.look_yaw * k;
                self.look_pitch = self.look_pitch * k;
            }
        }
        self.cam_yaw = wrap(self.follow_yaw + self.look_yaw);
        self.cam_pitch = clamp(CAM_PITCH + self.look_pitch, -1.0, SIGHT_UP);
        let low = self.cam_pitch.min(CHASE_LOW);
        let back = if d.kind == FERRY { 1250.0 } else if d.kind == MOTOR { 500.0 } else { 340.0 };
        let flat = back * (cos(low) as f64);
        let want = [(sin(self.cam_yaw) as f64) * flat, (cos(self.cam_yaw) as f64) * flat, -back * (sin(low) as f64)];
        let k = (8.0 * dt).min(1.0) as f64;
        for i in 0..3 {
            self.off[i] += (want[i] - self.off[i]) * k;
        }
    }

    // The camera in game units (x, y, altitude), pulled in where a building is in the way and kept above the ground and the water.
    pub fn camera(&mut self, world: &World) -> (f64, f64, f64) {
        let d = match self.driven {
            Some(d) => d,
            None => return (0.0, 0.0, 0.0),
        };
        let px = d.state.x;
        let py = d.state.y;
        let pz = level_at(world, d.kind, px, py, d.state.angle) + cam_up(d.kind);
        let mut t = 1.0f64;
        if world.collide {
            t = world.clear_way([px, py, pz], self.off, crate::collide::CHASE_ROOM, true, &mut self.scratch).max(crate::collide::CHASE_MIN);
        }
        let x = px + self.off[0] * t;
        let y = py + self.off[1] * t;
        let mut alt = pz + self.off[2] * t;
        let g = world.footing(x, y).max(world.water(x, y)) + 30.0;
        if alt < g {
            alt = g;
        }
        (x, y, alt)
    }

    // The boat stays where it is from now on.
    pub fn abandon(&mut self, world: &mut World) {
        let d = match self.driven {
            Some(d) => d,
            None => return,
        };
        let s = d.state;
        self.left.push(Boat { kind: d.kind, paint: d.paint, x: s.x, y: s.y, angle: s.angle, pose: resting(world, d.kind, s.x, s.y, s.angle) });
        self.homes.push((self.from.take(), self.clock.now));
        self.left_at = Some((s.x, s.y));
        self.driven = None;
        self.wake.clear();
        self.refloat(world);
    }

    // Once a frame in the game for one, the player at (px, py): a boat that was left somewhere lies at its berth again, by homing.rs.
    pub fn go_home(&mut self, world: &mut World, dt: f32, px: f64, py: f64) {
        if self.shared.is_some() || !self.clock.tick(dt) {
            return;
        }
        let mut n = 0;
        while n < self.left.len() && n < self.homes.len() {
            let (b, (home, since)) = (self.left[n], self.homes[n]);
            let k = match home {
                Some(k) if k < self.standing.len() && self.clock.is_due(since) => k,
                _ => {
                    n += 1;
                    continue;
                }
            };
            let h = self.standing[k].boat;
            let clear = if b.kind == FERRY { homing::CLEAR_LARGE } else { homing::CLEAR };
            let near = |a: &Boat| !homing::apart((a.x, a.y), (h.x, h.y), hull(a.kind).bow as f64 + hull(h.kind).bow as f64);
            let away = homing::apart((b.x, b.y), (px, py), clear) && homing::apart((h.x, h.y), (px, py), clear);
            if !away || self.left.iter().enumerate().any(|(i, a)| i != n && near(a)) {
                n += 1;
                continue;
            }
            Boats::unlist(world, &b);
            self.left.remove(n);
            self.homes.remove(n);
            if self.left_at == Some((b.x, b.y)) {
                self.left_at = None;
            }
            // (as a new one: the triangles of the old one went when they were on the graphics card)
            let berth = self.standing[k].berth;
            self.launch(h, berth);
            self.refloat(world);
        }
    }

    // Where the player gets out.
    fn exit_point(&mut self, world: &World) -> Option<(f64, f64)> {
        let d = match &self.driven {
            Some(d) => *d,
            None => return None,
        };
        if let Some(p) = ashore(world, d.kind, &d.state, &mut self.scratch) {
            return Some(p);
        }
        if d.kind == FERRY {
            return Some(on_deck(&d.state));
        }
        overboard(world, d.kind, &d.state, &mut self.scratch)
    }

    // F in the boat: gets out once it is slow. Returns where the figure is (standing, or swimming) and the camera's heading.
    pub fn leave(&mut self, world: &mut World) -> Option<(f64, f64, f32)> {
        let slow = match &self.driven {
            Some(d) => d.state.speed() < EXIT_SPEED,
            None => false,
        };
        if !slow {
            return None;
        }
        let p = match self.exit_point(world) {
            Some(p) => p,
            None => return None,
        };
        self.abandon(world);
        Some((p.0, p.1, self.cam_yaw))
    }

    // ---------------------------------------------------------------- drawing

    pub fn far_mesh(&self, kind: u8, paint: u8) -> &SkinMesh {
        self.mesh(mesh_index(kind, paint, true))
    }

    pub fn mesh(&self, i: usize) -> &SkinMesh {
        &self.meshes[i]
    }

    // What moves on the driven boat.
    pub(crate) fn moving(d: &Driven) -> Moving {
        let s = &d.state;
        let steer = s.wheel as f32;
        if d.kind != ROW {
            return Moving { sweep: 0.0, dip: 0.0, steer: steer, spin: d.spin as f32, shipped: false };
        }
        rowing(s.stroke as f32, s.engine)
    }

    // How the one in the driven boat sits, or None on land. A dead one slumps.
    pub fn seated(&self, dead: bool) -> Option<Seated> {
        let d = match &self.driven {
            Some(d) => d,
            None => return None,
        };
        let mut out = seated_in(d.kind, &Boats::moving(d), dead);
        out.x = d.state.x;
        out.y = d.state.y;
        out.angle = d.state.angle;
        out.pose = d.pose;
        Some(out)
    }

    // The driven boat as it is drawn, relative to the renderer's origin (ox, oy).
    pub fn driven_view(&self, ox: f64, oy: f64) -> Option<BoatView> {
        let d = match &self.driven {
            Some(d) => d,
            None => return None,
        };
        Some(BoatView { mesh: mesh_index(d.kind, d.paint, false), bones: boatmodel::bones(d.kind, &Boats::moving(d)), model: model_matrix(d.state.x, d.state.y, d.state.angle, &d.pose, ox, oy) })
    }

    // The boats the player has left, riding the swell at time t.
    pub fn left_views(&self, world: &World, ox: f64, oy: f64, t: f64) -> Vec<BoatView> {
        let mut out: Vec<BoatView> = Vec::new();
        let reach = (world.radius as f64) * 1000.0;
        for b in self.left.iter() {
            if (b.x - ox).abs() > reach || (b.y - oy).abs() > reach {
                continue;
            }
            let pose = riding(world, b, t);
            out.push(BoatView { mesh: mesh_index(b.kind, b.paint, false), bones: boatmodel::bones(b.kind, &at_rest()), model: model_matrix(b.x, b.y, b.angle, &pose, ox, oy) });
        }
        out
    }

    // The lids (boatmodel::lid) of every boat within `reach` game units of (x, y), as triangles relative to (ox, oy), renderer units.
    pub fn lids(&self, world: &World, x: f64, y: f64, reach: f64, ox: f64, oy: f64, t: f64, out: &mut Vec<Vec3>) {
        let mut add = |b: &Boat, pose: &Pose| {
            let m = model_matrix(b.x, b.y, b.angle, pose, ox, oy);
            for p in boatmodel::lid(b.kind).iter() {
                out.push(m.transform_point(*p));
            }
        };
        let near = |b: &Boat| (b.x - x).abs() < reach && (b.y - y).abs() < reach;
        for s in self.standing.iter() {
            if !s.taken && near(&s.boat) {
                add(&s.boat, &s.boat.pose);
            }
        }
        if self.shared.is_some() {
            for a in self.shown(world, t).iter() {
                let b = Boat { kind: a.kind, paint: a.paint, x: a.x, y: a.y, angle: a.angle, pose: a.pose };
                if near(&b) {
                    add(&b, &a.pose);
                }
            }
            return;
        }
        for b in self.left.iter() {
            if near(b) {
                add(b, &riding(world, b, t));
            }
        }
        if let Some(d) = &self.driven {
            add(&Boat { kind: d.kind, paint: d.paint, x: d.state.x, y: d.state.y, angle: d.state.angle, pose: d.pose }, &d.pose);
        }
    }

    pub fn group_count(&self) -> usize {
        self.standing.len()
    }

    // Those that lie farther off than `group` and `left_views` draw them (afar.rs).
    pub(crate) fn beyond(&self, ccx: i32, ccy: i32, radius: i32, ox: f64, oy: f64) -> Vec<Boat> {
        let r = BOAT_RADIUS.min(radius);
        let reach = (radius as f64) * 1000.0;
        let mut out: Vec<Boat> = self.standing.iter().filter(|s| !s.taken && ((chunk(s.boat.x) - ccx).abs() > r || (chunk(s.boat.y) - ccy).abs() > r)).map(|s| s.boat).collect();
        out.extend(self.left.iter().filter(|b| (b.x - ox).abs() > reach || (b.y - oy).abs() > reach));
        out
    }

    // Standing boat i when its chunk is within `radius` chunks (and BOAT_RADIUS) of (ccx, ccy), as Cars::group.
    pub fn group(&self, i: usize, ccx: i32, ccy: i32, radius: i32) -> Option<(i32, i32, u32, &Batch)> {
        let s = &self.standing[i];
        let r = BOAT_RADIUS.min(radius);
        let (cx, cy) = (chunk(s.boat.x), chunk(s.boat.y));
        if s.taken || (cx - ccx).abs() > r || (cy - ccy).abs() > r {
            return None;
        }
        Some((cx, cy, s.stamp, &s.batch))
    }

    pub fn group_far(&self, i: usize) -> Option<&Batch> {
        if self.standing[i].far.positions.len() == 0 {
            return None;
        }
        Some(&self.standing[i].far)
    }

    // Whether standing boat i is still present (not taken) with the given batch stamp.
    pub fn group_is_same(&self, i: usize, stamp: u32) -> bool {
        i < self.standing.len() && !self.standing[i].taken && self.standing[i].stamp == stamp
    }

    // Drops the CPU triangle batches of standing boat i after uploading them to the GPU (matching Scene::upload for chunks).
    pub fn drop_group_batches(&mut self, i: usize) {
        if i < self.standing.len() {
            self.standing[i].batch = Batch::new();
            self.standing[i].far = Batch::new();
        }
    }

    // Draws every boat in view with the software renderer; (ox, oy) is the renderer's origin, the corner of chunk (ccx, ccy).
    pub fn draw(&self, r: &mut Renderer, world: &World, ccx: i32, ccy: i32, ox: f64, oy: f64, t: f64) {
        for i in 0..self.group_count() {
            if let Some((cx, cy, _stamp, b)) = self.group(i, ccx, ccy, world.radius) {
                r.draw_batch(b, Vec3::new(((cx - ccx) * 10) as f32, 0.0, ((cy - ccy) * 10) as f32));
            }
        }
        if self.shared.is_some() {
            for a in self.shown(world, t).iter() {
                let v = self.view(a, ox, oy, ox, oy);
                r.draw_skinned(self.mesh(v.mesh), &v.bones, &v.model);
            }
            return;
        }
        for v in self.left_views(world, ox, oy, t).iter() {
            r.draw_skinned(self.mesh(v.mesh), &v.bones, &v.model);
        }
        if let Some(v) = self.driven_view(ox, oy) {
            r.draw_skinned(self.mesh(v.mesh), &v.bones, &v.model);
        }
    }
}
