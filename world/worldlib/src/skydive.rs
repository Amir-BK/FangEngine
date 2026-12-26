// skydive - out of an aircraft in the air: free fall, the parachute and the landing (docs/design/vehicles.md, V1). What moves is `Dive`, a
// small struct of plain numbers, and `step` takes it exactly one walker::STEP on from the world and from what is pressed (`Pull`), and from
// nothing else: no frame time, no camera, no clock, no dice. A server can take the same step. `Diving` is what the game keeps beside it: the
// time that is left over, and the step before, to draw between the two (as led.rs does for the figure online).
//
// The place is in game units (x east, y south, z up, the feet), the speed in metres a second (vx east, vy south, vz up).

use fang::math::{clamp, cos, sin, PI};

use crate::character::{wrap_angle, BODY_RADIUS, SWIM_IN};
use crate::flight::GU;
use crate::housewalk::STEP_UP;
use crate::obstacle::{Obstacle, KIND_BLOCK, KIND_BOX, KIND_LOG};
use crate::walker::STEP;
use crate::world::World;

// Dive::state
pub const FALLS: u8 = 0;
pub const OPENS: u8 = 1; // the canopy fills
pub const GLIDES: u8 = 2;

// Landed::on
pub const GROUND: u8 = 0;
pub const ROOF: u8 = 1; // a roof, a deck, or what the player has built
pub const WATER: u8 = 2; // too deep to stand in

const G: f64 = 9.81;
const FALL_SPREAD: f64 = 48.0; // the steady falls of the three postures, m/s
const FALL_FLAT: f64 = 54.0;
const FALL_HEAD: f64 = 78.0;
const TIPS: f32 = 1.5; // of a posture's way a second
const AHEAD_FLAT: f64 = 6.0; // m/s ahead in free fall: flat,
const AHEAD_TIPPED: f64 = 18.0; // half over,
const AHEAD_HEAD: f64 = 8.0; // and head down
const ASIDE: f64 = 5.0;
const PUSH: f64 = 10.0; // m/s², the most the body's own shape takes her forwards or aside (and takes of the aircraft's speed)
const TURN_BODY: f32 = 3.0; // radians a second the body turns to where one looks
pub const OPEN_SECONDS: f32 = 2.4;
pub const MOST_SLOWING: f64 = 4.5 * G; // the canopy never does more
pub const AUTO_HEIGHT: f64 = 150.0; // metres above the ground, the device opens it
pub const AUTO_SPEED: f64 = 35.0; // if she still falls faster than this
const GLIDE: (f64, f64) = (10.5, 4.8); // ahead and down, m/s
const DIVE: (f64, f64) = (14.0, 7.5);
const BRAKED: (f64, f64) = (4.0, 3.4);
const TURN_CANOPY: f32 = 70.0 * PI / 180.0; // radians a second
const TURN_SINKS: f64 = 0.6; // so much faster she sinks at the full turn
const FLARE_FROM: f64 = 9.0; // m/s ahead: with less there is nothing to flare with
const FLARE_FLOATS: f32 = 1.2; // seconds
const FLARE_SINK: f64 = 1.2;
const FLARE_DROPS: f32 = 2.0; // seconds after it, until she flies again
const DROP_SINK: f64 = 5.5;
const BODY_HIGH: f64 = 56.0; // game units from the feet to the crown
const SAMPLE: f64 = 8.0; // game units: the way of a step is looked at this often

// What is pressed in one step.
#[derive(Clone, Copy, PartialEq)]
pub struct Pull {
    pub ahead: i8, // W 1, S -1
    pub aside: i8, // D 1 (to the right), A -1
    pub yaw: f32,  // where one looks: the cameras' heading,
    pub pitch: f32, // and how far up, radians, 0 level
    pub open: bool, // the parachute is to open
    pub auto: bool, // and opens by itself near the ground (the mode's mercy)
}

impl Pull {
    pub fn nothing(yaw: f32) -> Pull {
        Pull { ahead: 0, aside: 0, yaw: yaw, pitch: 0.0, open: false, auto: false }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Dive {
    pub x: f64,
    pub y: f64,
    pub z: f64, // the feet
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    pub yaw: f32,    // the way the figure faces
    pub state: u8,   // FALLS, OPENS or GLIDES
    pub tip: f32,    // the posture in free fall: -1 spread out, 0 flat, 1 head down
    pub open: f32,   // how far the canopy is open, 0 to 1
    pub brakes: f32, // the toggles pulled, 0 to 1
    pub front: f32,  // W under the canopy, 0 to 1
    pub turn: f32,   // under the canopy, -1 (left) to 1
    pub flare: f32,  // seconds since the flare began; negative: none
    braking: bool,   // S was down in the step before
    pulled_at: f64,  // how fast she fell when it was pulled
}

// Where and how a dive ended.
#[derive(Clone, Copy, PartialEq)]
pub struct Landed {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub on: u8,      // GROUND, ROOF or WATER
    pub down: f64,   // m/s downwards as she touched,
    pub ahead: f64,  // and over the ground
    pub speed: f64,  // what counts for harm
    pub canopy: f32, // how far it was open
}

impl Dive {
    // Just out: at a place, with a speed (east, south, up, m/s), facing `yaw`.
    pub fn new(x: f64, y: f64, z: f64, vel: [f64; 3], yaw: f32) -> Dive {
        Dive { x: x, y: y, z: z, vx: vel[0], vy: vel[1], vz: vel[2], yaw: yaw, state: FALLS, tip: 0.0, open: 0.0, brakes: 0.0, front: 0.0, turn: 0.0, flare: -1.0, braking: false, pulled_at: 0.0 }
    }

    // The two numbers that nobody outside reads but the next step does, for a host that keeps a dive as bits (ride.rs).
    pub fn inner(&self) -> (bool, f64) {
        (self.braking, self.pulled_at)
    }

    pub fn set_inner(&mut self, braking: bool, pulled_at: f64) {
        self.braking = braking;
        self.pulled_at = pulled_at;
    }

    // Metres a second over the ground,
    pub fn speed_ahead(&self) -> f64 {
        (self.vx * self.vx + self.vy * self.vy).sqrt()
    }

    // and downwards.
    pub fn speed_down(&self) -> f64 {
        -self.vz
    }

    // Metres between the feet and what is under them (the chunk there has to be loaded).
    pub fn height(&self, world: &World) -> f64 {
        let mut near: Vec<Obstacle> = Vec::new();
        (self.z - floor(world, self.x, self.y, self.z, &mut near).0) / GU
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

// `v` goes towards `to` by no more than `most`.
fn toward(v: f32, to: f32, most: f32) -> f32 {
    v + clamp(to - v, -most, most)
}

// The height of the roof of a box at a point: of an open house as one stands on it.
fn roof_of(world: &World, o: &Obstacle, x: f64, y: f64) -> f64 {
    if world.houses && world.opened(o) { world.roof_top(o, x, y) } else { o.roof_at(x, y) }
}

// What is under somebody at (x, y) whose feet are at z: the height and what it is (GROUND, ROOF, WATER). Roofs and decks count from above.
pub fn floor(world: &World, x: f64, y: f64, z: f64, near: &mut Vec<Obstacle>) -> (f64, u8) {
    let mut high = world.footing(x, y);
    let mut on = GROUND;
    let water = world.water(x, y);
    if water - high > SWIM_IN {
        high = water;
        on = WATER;
    }
    if world.collide {
        world.obstacles_near(x, y, 1.0, near);
        for k in 0..near.len() {
            let o = near[k];
            let (mut px, mut py) = (x, y);
            if o.kind == KIND_BOX && o.push_out(&mut px, &mut py, 0.5) {
                let roof = roof_of(world, &o, x, y);
                if roof > high && roof <= z + STEP_UP {
                    high = roof;
                    on = ROOF;
                }
            }
        }
    }
    let built = world.blocks.surface(x, y, z);
    let deck = world.raft_surface(x, y, z);
    for s in [built, deck] {
        if let Some(h) = s {
            if h > high {
                high = h;
                on = ROOF;
            }
        }
    }
    (high, on)
}

// Moves a body at (x, y, z) out of the walls, trunks and rocks it is in. True if it moved.
fn walls(world: &World, x: &mut f64, y: &mut f64, z: f64, near: &mut Vec<Obstacle>) -> bool {
    if !world.collide {
        return false;
    }
    world.obstacles_near(*x, *y, BODY_RADIUS + 6.0, near);
    let mut moved = false;
    for k in 0..near.len() {
        let o = near[k];
        if o.kind == KIND_BLOCK && world.blocks.any() || o.kind == KIND_LOG {
            continue; // (they say themselves whom they stop)
        }
        let top = if o.is_box() { roof_of(world, &o, *x, *y) } else { o.top };
        if z + STEP_UP >= top || z + BODY_HIGH < o.z0 {
            continue;
        }
        moved = o.push_out(x, y, BODY_RADIUS) || moved;
    }
    moved = world.logs.any() && world.logs.push(world, x, y, BODY_RADIUS, z) || moved;
    world.blocks.push(x, y, BODY_RADIUS, z) || moved
}

// floor, and the felled trees: one lands on their hump, or on top of a trunk. (They are ground to a figure, and `floor` is also asked how far a tree
// falls, which does not rest on another: logs.rs.)
fn landing(world: &World, x: f64, y: f64, z: f64, near: &mut Vec<Obstacle>) -> (f64, u8) {
    let under = floor(world, x, y, z, near);
    if world.logs.any() {
        if let Some(h) = world.logs.surface(world, x, y, z) {
            if h > under.0 {
                return (h, GROUND);
            }
        }
    }
    under
}

// The speed and posture one step on, in free fall.
fn fall(d: &mut Dive, p: &Pull) {
    let dt = STEP as f64;
    let down = clamp(-p.pitch / 0.5, 0.0, 1.0); // how far one looks down, for W
    let goal = if p.ahead > 0 { 0.5 + 0.5 * down } else if p.ahead < 0 { -1.0 } else { 0.0 };
    d.tip = toward(d.tip, goal, TIPS * STEP);
    let t = d.tip as f64;
    let steady = if t < 0.0 { lerp(FALL_FLAT, FALL_SPREAD, -t) } else { lerp(FALL_FLAT, FALL_HEAD, t) };
    let w = -d.vz;
    d.vz = -(w + G * (1.0 - w * w.abs() / (steady * steady)) * dt);
    d.yaw = wrap_angle(d.yaw + clamp(wrap_angle(p.yaw - d.yaw), -TURN_BODY * STEP, TURN_BODY * STEP));
    let ahead = if p.ahead < 0 {
        0.0
    } else if t <= 0.0 {
        AHEAD_FLAT
    } else if t <= 0.5 {
        lerp(AHEAD_FLAT, AHEAD_TIPPED, t / 0.5)
    } else {
        lerp(AHEAD_TIPPED, AHEAD_HEAD, (t - 0.5) / 0.5)
    };
    let (s, c) = (sin(d.yaw) as f64, cos(d.yaw) as f64);
    let aside = ASIDE * (p.aside as f64);
    let ax = (-s * ahead + c * aside - d.vx) * 2.0;
    let ay = (-c * ahead - s * aside - d.vy) * 2.0;
    let a = (ax * ax + ay * ay).sqrt();
    let k = if a > PUSH { PUSH / a } else { 1.0 };
    d.vx += ax * k * dt;
    d.vy += ay * k * dt;
}

// The same under a canopy that opens or is open. The speed changes by no more than MOST_SLOWING.
fn glide(d: &mut Dive, p: &Pull) {
    let dt = STEP as f64;
    let flying = d.state == GLIDES;
    if d.state == OPENS {
        d.open = (d.open + STEP / OPEN_SECONDS).min(1.0);
        if d.open >= 0.9999 {
            d.open = 1.0;
            d.state = GLIDES;
        }
    }
    let braking = flying && p.ahead < 0;
    d.brakes = toward(d.brakes, if braking { 1.0 } else { 0.0 }, 4.0 * STEP);
    d.front = toward(d.front, if flying && p.ahead > 0 { 1.0 } else { 0.0 }, 2.0 * STEP);
    d.turn = toward(d.turn, if flying { p.aside as f32 } else { 0.0 }, 3.0 * STEP);
    d.tip = toward(d.tip, 0.0, TIPS * STEP);
    if !braking {
        d.flare = -1.0;
    } else if d.flare >= 0.0 {
        d.flare += STEP;
    } else if !d.braking && d.speed_ahead() >= FLARE_FROM {
        d.flare = 0.0;
    }
    d.braking = braking;
    d.yaw = wrap_angle(d.yaw - d.turn * TURN_CANOPY * STEP);
    let (b, f) = (d.brakes as f64, d.front as f64);
    let ahead = GLIDE.0 + (DIVE.0 - GLIDE.0) * f + (BRAKED.0 - GLIDE.0) * b;
    let mut sink = GLIDE.1 + (DIVE.1 - GLIDE.1) * f + (BRAKED.1 - GLIDE.1) * b;
    if d.flare >= 0.0 && d.flare < FLARE_FLOATS {
        sink = FLARE_SINK;
    } else if d.flare >= 0.0 && d.flare < FLARE_FLOATS + FLARE_DROPS {
        sink = DROP_SINK;
    }
    sink *= 1.0 + TURN_SINKS * (d.turn.abs() as f64);
    let (s, c) = (sin(d.yaw) as f64, cos(d.yaw) as f64);
    let e = d.open as f64;
    let w = -d.vz;
    let w1 = if d.state == OPENS {
        // she falls on under a ceiling that comes down to the canopy's sink: late, as a rag first and then full
        let from = d.pulled_at.max(30.0);
        (w + G * (1.0 - w * w.abs() / (FALL_FLAT * FALL_FLAT)) * dt).min(from + (sink - from) * e * e)
    } else {
        w + (sink - w) * (4.0 * dt).min(1.0)
    };
    let grip = if d.state == OPENS { e } else { 1.0 };
    let follow = (2.5 * dt).min(1.0) * grip;
    let mut dx = (-s * ahead - d.vx) * follow;
    let mut dy = (-c * ahead - d.vy) * follow;
    let mut dz = w - w1; // (up)
    let change = (dx * dx + dy * dy + dz * dz).sqrt();
    let most = MOST_SLOWING * dt;
    if change > most {
        let k = most / change;
        dx *= k;
        dy *= k;
        dz *= k;
    }
    d.vx += dx;
    d.vy += dy;
    d.vz += dz;
}

// One step. The chunks within one of the figure have to be loaded. Some(..): she has landed, and the dive is over.
pub fn step(d: &mut Dive, world: &World, p: &Pull) -> Option<Landed> {
    let mut near: Vec<Obstacle> = Vec::new();
    if d.state == FALLS {
        fall(d, p);
        let low = p.auto && -d.vz > AUTO_SPEED && d.height(world) < AUTO_HEIGHT;
        if p.open || low {
            d.state = OPENS;
            d.pulled_at = -d.vz;
        }
    } else {
        glide(d, p);
    }
    // the way of the step, looked at every few units: walls, roofs, the ground
    let dt = STEP as f64;
    let (dx, dy, dz) = (d.vx * GU * dt, d.vy * GU * dt, d.vz * GU * dt);
    let n = ((((dx * dx + dy * dy + dz * dz).sqrt() / SAMPLE).ceil()) as i32).max(1).min(64);
    let (x0, y0, z0) = (d.x, d.y, d.z);
    for k in 1..(n + 1) {
        let t = (k as f64) / (n as f64);
        let (mut x, mut y, z) = (x0 + dx * t, y0 + dy * t, z0 + dz * t);
        let (wx, wy) = (x, y);
        let hit = walls(world, &mut x, &mut y, d.z, &mut near);
        let under = landing(world, x, y, d.z, &mut near);
        d.x = x;
        d.y = y;
        d.z = z;
        if z <= under.0 {
            let down = (-d.vz).max(0.0);
            let ahead = d.speed_ahead();
            let speed = (down + ahead / 3.0) * if under.1 == WATER { 0.55 } else { 1.0 };
            d.z = under.0;
            return Some(Landed { x: x, y: y, z: under.0, yaw: d.yaw, on: under.1, down: down, ahead: ahead, speed: speed, canopy: d.open });
        }
        if hit {
            // she slides down it: what goes into the wall is lost, and with it the rest of this step's way
            let (nx, ny) = (x - wx, y - wy);
            let l = (nx * nx + ny * ny).sqrt();
            if l > 1.0e-9 {
                let into = (d.vx * nx + d.vy * ny) / l;
                if into < 0.0 {
                    d.vx -= into * nx / l;
                    d.vy -= into * ny / l;
                }
            }
            d.z = z0 + dz;
            let under = landing(world, x, y, z, &mut near);
            if d.z < under.0 {
                d.z = under.0; // the next step lands her
            }
            break;
        }
    }
    None
}

// A dive as the game keeps it, and what a renderer may ask of it.
#[derive(Clone, Copy)]
pub struct Diving {
    pub now: Dive,      // after the last step
    pub before: Dive,   // one step earlier: the picture is between the two
    since: f64,         // seconds since the last step
    pub since_pull: f32, // seconds since the parachute was pulled (0 before)
    pub opened: bool,   // the canopy became full in this frame
    pub pulled: bool,   // the pull happened in this frame
    wants_open: bool,   // the key was pressed since the last step
}

impl Diving {
    pub fn new(d: Dive) -> Diving {
        Diving { now: d, before: d, since: 0.0, since_pull: 0.0, opened: false, pulled: false, wants_open: false }
    }

    // A dive that somebody else steps (a shared world: led.rs goes ahead of the server): after the last two steps, the picture `part` of the
    // way from the one to the other. `was`: what was shown `dt` seconds before (None: she has just left the aircraft).
    pub fn shown_between(before: Dive, now: Dive, part: f64, was: Option<&Diving>, dt: f32) -> Diving {
        let mut d = Diving { now: now, before: before, since: part.max(0.0).min(1.0) * (STEP as f64), since_pull: 0.0, opened: false, pulled: false, wants_open: false };
        if let Some(w) = was {
            d.pulled = w.now.state == FALLS && now.state != FALLS;
            d.opened = w.now.state != GLIDES && now.state == GLIDES;
            d.since_pull = if now.state == FALLS { 0.0 } else { w.since_pull + dt };
        }
        d
    }

    // `dt` seconds have gone by with `pull` held; `pull.open` says that the key has just been pressed. Some(..): she has landed.
    pub fn advance(&mut self, world: &World, pull: &Pull, dt: f32) -> Option<Landed> {
        const BEHIND_MOST: f64 = 5.0; // steps made up after a slow frame
        let step_s = STEP as f64;
        self.opened = false;
        self.pulled = false;
        self.wants_open = self.wants_open || pull.open;
        self.since = (self.since + dt as f64).min(BEHIND_MOST * step_s);
        // (a tenth of a millisecond: frames of any length add up to the same steps)
        while self.since >= step_s - 1.0e-4 {
            self.since -= step_s;
            self.before = self.now;
            let mut p = *pull;
            p.open = self.wants_open;
            self.wants_open = false;
            let was = self.now.state;
            let end = step(&mut self.now, world, &p);
            self.pulled = self.pulled || (was == FALLS && self.now.state != FALLS);
            self.opened = self.opened || (was != GLIDES && self.now.state == GLIDES);
            if self.now.state != FALLS {
                self.since_pull += STEP;
            }
            if end.is_some() {
                return end;
            }
        }
        None
    }

    // How far the picture is between the last two steps, 0 to 1.
    pub fn between(&self) -> f32 {
        (self.since / (STEP as f64)).max(0.0).min(1.0) as f32
    }

    // The figure between its last two steps: its place and the way it faces.
    pub fn shown(&self) -> ([f64; 3], f32) {
        let t = (self.since / (STEP as f64)).max(0.0).min(1.0);
        let (a, b) = (&self.before, &self.now);
        ([lerp(a.x, b.x, t), lerp(a.y, b.y, t), lerp(a.z, b.z, t)], wrap_angle(a.yaw + wrap_angle(b.yaw - a.yaw) * t as f32))
    }
}
