// traffic - the other aeroplanes in the sky (FANG_TRAFFIC=n in the binaries; off by default, and then nothing here runs).
//
// Each is an An-2 on a scripted path, not the flight model: the model needs the ground under its wheels, which exists only in the chunks
// round the camera, and the scripted pilot flies one circuit of one strip. A path is a list of legs (a line or an arc with a speed and a
// height), made of turn-straight-turn joins between poses: taxi from the apron, take off, climb, cruise to another airfield, join its
// pattern, land, roll out, taxi back to the apron, pivot, wait, and go again. The pads of an airfield are flat at its height, so the
// wheels need no terrain. Everything is a function of the seed and of the steps taken (the frame times of the input): no clock.
//
// The rules that keep them clear of the player: while the player is aboard near the home airfield, no aircraft flies lower than
// LOW_M inside the player's circuit box (a departure waits on the ground for that, an arrival circles beside its pattern), and no
// aircraft uses a strip the player is within STRIP_NEAR of. Cruise, overflight and holding heights are all above the player's circuit.
// Each aircraft has one airfield to itself (where it stands, or where it is going; strips close enough to cross count as one), so two
// do not meet on the ground. A route that would come within HILL_CLEAR of a mountain (the relief layer) is not taken.
//
// Lengths are metres (f64; x east, y south as in the world, heights up), headings radians (0 north, clockwise).

use fang::color::Color;
use fang::math::{atan2, clamp, cos, sin, Mat4, Vec3, PI};
use fang::render::Renderer;
use fang::skin::SkinMesh;
use flightlib::an2::{self, An2, Part, Surfaces, DISC_ALPHA};
use flightlib::geom::{MAIN_LEFT, MAIN_RIGHT, TAIL_WHEEL};
use flightlib::model::{attitude, rest_pose};
use flightlib::units;
use worldgen::airfield::{Airfield, MAX_REACH};
use worldgen::hash::Seed;
use worldgen::relief;
use worldgen::rng::MixRng;
use worldgen::roads::{town_at, Town, OMT_F, TOWN_REGION, VILLAGE};
use worldgen::terrain::altitude_at;

use crate::fingerprint::Mix;
use crate::flight::{tenths, PlaneView, GU};
use crate::world::World;

pub const MAX_TRAFFIC: usize = 16;

// what an aircraft is doing (the leg it is on)
pub const PARKED: u8 = 0;
pub const TAXI_OUT: u8 = 1;
pub const TAKEOFF: u8 = 2;
pub const CLIMB: u8 = 3;
pub const CRUISE: u8 = 4;
pub const HOLD: u8 = 5;
pub const PATTERN: u8 = 6;
pub const FINAL: u8 = 7;
pub const ROLLOUT: u8 = 8;
pub const TAXI_IN: u8 = 9;
pub const PIVOT: u8 = 10;
const STATE_NAMES: [&str; 11] = ["PARKED", "TAXI-OUT", "TAKEOFF", "CLIMB", "CRUISE", "HOLD", "PATTERN", "FINAL", "ROLLOUT", "TAXI-IN", "PIVOT"];

const GATE_NONE: u8 = 0;
const GATE_DEPART: u8 = 1; // parked: leaves when the time is up and a way out is open
const GATE_ARRIVE: u8 = 2; // a circle beside the pattern, flown only while the strip is closed

const SPOT_A: f64 = -255.0; // the parking place along the strip (metres from its middle, in the take-off direction); the player's is at -195
const SPOT_W: f64 = 41.0; // and beside it, on the apron's side
const ROLL_FROM: f64 = -230.0; // where the take-off roll begins
const TOUCHDOWN: f64 = -230.0;
const ROLL_RUN: f64 = 190.0; // take-off roll
const CLIMB_RUN: f64 = 700.0; // the straight climb after it
const CLIMB_TOP: f64 = 70.0; // the height at its end
const FAF_A: f64 = -850.0; // where the final approach begins
const FAF_H: f64 = 50.0;
const ENTRY_A: f64 = 250.0; // the pattern's entry, on the downwind leg
const ENTRY_W: f64 = 480.0;
const PATTERN_H: f64 = 110.0;
const CRUISE_H: f64 = 150.0; // the lowest cruising height; others fly 25, 50 and 75 m above it
const UP_GRADE: f64 = 0.09;
const DOWN_GRADE: f64 = 0.07;
const LOW_M: f64 = 125.0; // lower than this is kept out of the player's circuit box
const BOX_A0: f64 = -600.0; // the box, in the home strip's take-off frame: the player's left-hand circuit with room
const BOX_A1: f64 = 1900.0;
const BOX_W0: f64 = -1100.0;
const BOX_W1: f64 = 150.0;
const BOX_ON: f64 = 3000.0; // it applies while the player is aboard within this of the home field
const STRIP_NEAR: f64 = 500.0; // and a strip the player is this close to is closed
const RETIRE: f64 = 7000.0; // farther than this from the player an aircraft is put away
const SPAWN_LO: f64 = 2000.0; // and put back, parked, on a field between these distances
const SPAWN_HI: f64 = 5000.0;
const SCAN_M: f64 = 7500.0; // airfields are looked for this far round the player
const SCAN_AGAIN: f64 = 1500.0; // and again when the player has moved this far
const SCAN_FRAMES: u32 = 6; // one town every so many frames, its placement made a step a frame
const HILL_CLEAR: f64 = 30.0; // a route passes no closer than this above a mountain
const SHARED: f64 = 700.0; // airfields this close are one to the traffic (their strips may cross)
const HOP_LO: f64 = 1200.0; // a flight's destination is this far from where it starts
const HOP_HI: f64 = 6500.0;
const LOW_BEYOND: f64 = 350.0; // the distant mesh
const PROP_WITHIN: f64 = 900.0;

// The take-off frame of an airfield: `a` along the take-off direction from the strip's middle, `w` to its right.
#[derive(Clone, Copy)]
pub struct Frame {
    pub key_x: i32, // the town's region: which field this is
    pub key_y: i32,
    pub cx: f64,
    pub cy: f64,
    tx: f64,
    ty: f64,
    pub hd: f32,   // the take-off heading
    side: f64,     // +1: the apron is to the right of the take-off direction, -1 to the left
    pub run: f64,  // the height of the runway's surface
    pub apron: f64, // and of the apron's
}

impl Frame {
    pub fn of(af: &Airfield) -> Frame {
        let tx = -af.end * af.dx;
        let ty = -af.end * af.dy;
        Frame {
            key_x: af.tx,
            key_y: af.ty,
            cx: af.cx / GU,
            cy: af.cy / GU,
            tx: tx,
            ty: ty,
            hd: atan2(tx as f32, -(ty as f32)),
            side: -af.end * af.side,
            run: (af.alt + 3.0) / GU,
            apron: (af.alt + 4.0) / GU,
        }
    }

    pub fn point(&self, a: f64, w: f64) -> (f64, f64) {
        (self.cx + self.tx * a - self.ty * w, self.cy + self.ty * a + self.tx * w)
    }

    pub fn local(&self, x: f64, y: f64) -> (f64, f64) {
        let ex = x - self.cx;
        let ey = y - self.cy;
        (ex * self.tx + ey * self.ty, -ex * self.ty + ey * self.tx)
    }

    fn same(&self, o: &Frame) -> bool {
        self.key_x == o.key_x && self.key_y == o.key_y
    }

    fn dist(&self, x: f64, y: f64) -> f64 {
        length(self.cx - x, self.cy - y)
    }
}

fn length(x: f64, y: f64) -> f64 {
    (x * x + y * y).sqrt()
}

// A piece of a path. `turn` 0: a line from (x, y) along `hd`; +1 / -1: a right / left turn of radius `r` from there. The speed goes from
// v0 to v1 at a constant acceleration. Parked and pivoting legs stay at (x, y), and their "length" is seconds (speed 1).
#[derive(Clone, Copy)]
struct Leg {
    state: u8,
    gate: u8,
    ground: bool, // on the wheels, on the pad of `field`
    turn: f64,
    x: f64,
    y: f64,
    hd: f32,
    r: f64,
    len: f64,
    v0: f64,
    v1: f64,
    // in the air the height is min(z0 + up * d, z1 + down * (total - d), cap), d the distance along the chain of legs this one is in
    z0: f64,
    z1: f64,
    cap: f64,
    up: f64,
    down: f64,
    off: f64,
    total: f64,
}

impl Leg {
    fn new(state: u8, x: f64, y: f64, hd: f32, len: f64) -> Leg {
        Leg { state: state, gate: GATE_NONE, ground: true, turn: 0.0, x: x, y: y, hd: hd, r: 1.0, len: len, v0: 1.0, v1: 1.0, z0: 0.0, z1: 0.0, cap: 0.0, up: 0.0, down: 0.0, off: 0.0, total: 0.0 }
    }

    // where the path is `s` along it, and the heading there
    fn at(&self, s: f64) -> (f64, f64, f32) {
        if self.state == PARKED {
            return (self.x, self.y, self.hd);
        }
        if self.state == PIVOT {
            return (self.x, self.y, self.hd + PI * ((s / self.len.max(0.001)) as f32));
        }
        if self.turn == 0.0 {
            return (self.x + (sin(self.hd) as f64) * s, self.y - (cos(self.hd) as f64) * s, self.hd);
        }
        let h = self.hd + ((self.turn * s / self.r) as f32);
        let k = self.turn * self.r;
        (self.x + k * ((cos(self.hd) - cos(h)) as f64), self.y + k * ((sin(self.hd) - sin(h)) as f64), h)
    }

    fn height(&self, s: f64) -> f64 {
        let d = self.off + s;
        (self.z0 + self.up * d).min(self.z1 + self.down * (self.total - d)).min(self.cap)
    }

    fn speed(&self, s: f64) -> f64 {
        let f = (s / self.len.max(0.001)).max(0.0).min(1.0);
        (self.v0 * self.v0 + (self.v1 * self.v1 - self.v0 * self.v0) * f).sqrt()
    }
}

// The turns of the shortest turn-straight-turn path of radius r between two poses: the directions of the two turns (+1 right, -1 left),
// how far each turns (radians) and the straight's length and heading.
#[derive(Clone, Copy)]
struct Join {
    s0: f64,
    s1: f64,
    d0: f64,
    d1: f64,
    straight: f64,
    hd: f32,
}

// an angle brought into [0, 2 pi), a hair short of a whole turn counting as none
fn sweep_of(a: f32) -> f64 {
    let two = 2.0 * PI;
    let mut x = a - (a / two).floor() * two;
    if x > two - 0.003 {
        x = 0.0;
    }
    x as f64
}

fn join(x0: f64, y0: f64, h0: f32, x1: f64, y1: f64, h1: f32, r: f64) -> Join {
    let mut best = Join { s0: 1.0, s1: 1.0, d0: 0.0, d1: 0.0, straight: 0.0, hd: h0 };
    let mut bl = 1.0e18;
    for k in 0..4 {
        let s0 = if k < 2 { 1.0 } else { -1.0 };
        let s1 = if k == 0 || k == 2 { 1.0 } else { -1.0 };
        // the centres of the two turning circles
        let ax = x0 + s0 * r * (cos(h0) as f64);
        let ay = y0 + s0 * r * (sin(h0) as f64);
        let bx = x1 + s1 * r * (cos(h1) as f64);
        let by = y1 + s1 * r * (sin(h1) as f64);
        let dx = bx - ax;
        let dy = by - ay;
        let dist = length(dx, dy);
        let across = (s0 - s1) * r;
        if dist < across.abs() {
            continue;
        }
        let straight = (dist * dist - across * across).max(0.0).sqrt();
        let hd = atan2(dx as f32, -(dy as f32)) + atan2(across as f32, straight as f32);
        let d0 = sweep_of((s0 as f32) * (hd - h0));
        let d1 = sweep_of((s1 as f32) * (h1 - hd));
        let l = r * (d0 + d1) + straight;
        if l < bl {
            bl = l;
            best = Join { s0: s0, s1: s1, d0: d0, d1: d1, straight: straight, hd: hd };
        }
    }
    best
}

// A path being made: the legs and the pose at its end.
struct Path {
    legs: Vec<Leg>,
    x: f64,
    y: f64,
    hd: f32,
}

impl Path {
    fn new(x: f64, y: f64, hd: f32) -> Path {
        Path { legs: Vec::new(), x: x, y: y, hd: hd }
    }

    fn push(&mut self, leg: Leg) {
        if leg.len < 0.01 {
            return;
        }
        let e = leg.at(leg.len);
        self.x = e.0;
        self.y = e.1;
        self.hd = e.2;
        self.legs.push(leg);
    }

    fn line(&mut self, state: u8, len: f64, v0: f64, v1: f64) {
        let mut l = Leg::new(state, self.x, self.y, self.hd, len);
        l.v0 = v0;
        l.v1 = v1;
        self.push(l);
    }

    fn arc(&mut self, state: u8, turn: f64, r: f64, sweep: f64, v: f64) {
        let mut l = Leg::new(state, self.x, self.y, self.hd, r * sweep);
        l.turn = turn;
        l.r = r;
        l.v0 = v;
        l.v1 = v;
        self.push(l);
    }

    // turn, fly straight and turn to arrive at (x, y) heading hd
    fn to(&mut self, state: u8, x: f64, y: f64, hd: f32, r: f64, v0: f64, v1: f64) {
        let j = join(self.x, self.y, self.hd, x, y, hd, r);
        self.arc(state, j.s0, r, j.d0, v0);
        self.hd = j.hd;
        self.line(state, j.straight, v0, v1);
        self.arc(state, j.s1, r, j.d1, v1);
        self.x = x;
        self.y = y;
        self.hd = hd;
    }

    // puts the legs from `from` on in the air with one height profile along them
    fn profile(&mut self, from: usize, z0: f64, z1: f64, cap: f64, up: f64, down: f64) {
        let mut total = 0.0;
        for i in from..self.legs.len() {
            total += self.legs[i].len;
        }
        let mut off = 0.0;
        for i in from..self.legs.len() {
            let l = &mut self.legs[i];
            l.ground = false;
            l.z0 = z0;
            l.z1 = z1;
            l.cap = cap;
            l.up = up;
            l.down = down;
            l.off = off;
            l.total = total;
            off += l.len;
        }
    }

    // from the path's end in the air (at height z) to the strip of `to` and on to its apron
    fn arrive(&mut self, z: f64, to: &Frame, pattern: f64, cruise: f64) {
        let e = to.point(ENTRY_A, pattern * ENTRY_W);
        let back = to.hd + PI;
        let start = self.legs.len();
        self.to(CRUISE, e.0, e.1, back, 250.0, 41.0, 37.0);
        self.profile(start, z, to.run + PATTERN_H, (to.run + cruise).max(z), UP_GRADE, DOWN_GRADE);
        // the circle that is flown while the strip is closed
        let start = self.legs.len();
        self.arc(HOLD, pattern, 220.0, 6.283185307179586, 36.0);
        let h = to.run + PATTERN_H;
        self.profile(start, h, h, h, 0.0, 0.0);
        if self.legs.len() > start {
            self.legs[start].gate = GATE_ARRIVE;
        }
        let f = to.point(FAF_A, 0.0);
        let start = self.legs.len();
        self.to(PATTERN, f.0, f.1, to.hd, 220.0, 36.0, 31.0);
        self.profile(start, h, to.run + FAF_H, h, 0.0, DOWN_GRADE);
        let start = self.legs.len();
        self.line(FINAL, TOUCHDOWN - FAF_A, 31.0, 27.0);
        self.profile(start, to.run + FAF_H, to.run, to.run + FAF_H, 0.0, FAF_H / (TOUCHDOWN - FAF_A));
        self.line(ROLLOUT, 240.0, 27.0, 5.0);
        let back_at = to.point(SPOT_A + 30.0, 0.0);
        self.to(TAXI_IN, back_at.0, back_at.1, back, 10.0, 5.0, 5.0);
        let spot = to.point(SPOT_A, to.side * SPOT_W);
        let away = to.hd + (to.side as f32) * PI * 0.5;
        self.to(TAXI_IN, spot.0, spot.1, away, 10.0, 4.0, 2.0);
        self.push(Leg::new(PIVOT, spot.0, spot.1, away, 6.0));
    }
}

// From the apron of `from` to the apron of `to` (the same field: a circuit), flying the pattern there on side `pattern` (+1 right of the
// take-off direction, -1 left).
fn trip(from: &Frame, to: &Frame, pattern: f64, cruise: f64) -> Vec<Leg> {
    let spot = from.point(SPOT_A, from.side * SPOT_W);
    let mut p = Path::new(spot.0, spot.1, from.hd - (from.side as f32) * PI * 0.5);
    let s = from.point(ROLL_FROM, 0.0);
    p.to(TAXI_OUT, s.0, s.1, from.hd, 10.0, 4.0, 4.0);
    p.line(TAKEOFF, ROLL_RUN, 1.0, 27.0);
    let start = p.legs.len();
    p.line(CLIMB, CLIMB_RUN, 27.0, 39.0);
    p.profile(start, from.run, from.run + CLIMB_TOP, from.run + CLIMB_TOP, CLIMB_TOP / CLIMB_RUN, 0.0);
    p.arrive(from.run + CLIMB_TOP, to, pattern, cruise);
    p.legs
}

struct Aircraft {
    legs: Vec<Leg>,
    li: usize,
    s: f64,
    to: Frame,   // the field this one has to itself: where it stands, or where it is going
    from: Frame, // where the flight started (the ground of the taxi out and the take-off)
    cruise: f64,
    trips: u32,
    // as it is now
    x: f64,
    y: f64,
    z: f64, // the height of the wheels' bottom (on the ground: the pad's surface)
    hd: f32,
    pitch: f32,
    bank: f32,
    v: f64,
    lift: f64, // raised over mountains
    prop: f32,
    rpm: f32,
    heard: f32, // the same as it is heard: an engine takes its time to run up
    elevator: f32,
}

// Metres and m/s; the speed is in the renderer's axes (x east, y up, z south).
#[derive(Clone, Copy)]
pub struct TrafficSound {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vel: Vec3,
    pub rpm: f32, // 0: the engine is off
}

// What the traffic needs to know of the player, metres.
#[derive(Clone, Copy)]
pub struct PlayerAt {
    pub x: f64,
    pub y: f64,
    pub aboard: bool,
}

// One aircraft as a renderer draws it: which livery, and the view as for the player's plane.
pub struct TrafficView {
    pub skin: usize,
    pub view: PlaneView,
}

const TRIMS: [[u8; 3]; 6] = [[176, 40, 34], [36, 118, 64], [222, 124, 24], [36, 84, 150], [120, 56, 140], [30, 130, 140]];

// The An-2 with its blue trim (cheat line, wing tips, rudder, spinner) in another colour; the distant mesh, which has no trim, gets
// it on the tail.
fn livery(rgb: [u8; 3]) -> An2 {
    let mut a = An2::new();
    let c = Color::rgb(rgb[0], rgb[1], rgb[2]);
    recolour(&mut a.body, c);
    recolour(&mut a.spinner, c);
    let low = &mut a.low;
    let n = low.colors.len();
    for i in 0..n {
        let mut tail = i * 3 + 2 < low.indices.len();
        for k in 0..3 {
            let j = i * 3 + k;
            if tail && j < low.indices.len() {
                let v = low.indices[j] as usize;
                tail = v < low.positions.len() && low.positions[v].z > 3.0 && low.positions[v].y > 0.3;
            }
        }
        if tail {
            low.colors[i] = c;
        }
    }
    a
}

fn recolour(m: &mut SkinMesh, c: Color) {
    for i in 0..m.colors.len() {
        let o = m.colors[i];
        if o.r == 36 && o.g == 84 && o.b == 150 {
            m.colors[i] = c;
        }
    }
}

pub struct Traffic {
    pub wanted: usize,
    planes: Vec<Aircraft>,
    skins: Vec<An2>,
    fields: Vec<Frame>,
    home: Frame,
    started: bool,
    seed: Seed,
    // the search for airfields: the towns still to place, one at a time
    towns: Vec<Town>,
    next_town: usize,
    wait: u32,
    found: Vec<Frame>,
    scan_x: f64,
    scan_y: f64,
    player: PlayerAt,
}

impl Traffic {
    // For Game::fingerprint.
    pub(crate) fn mix(&self, m: &mut Mix) {
        m.int(self.found.len() as i64);
        m.int(self.next_town as i64);
        for p in self.planes.iter() {
            m.int(p.li as i64);
            m.int(p.trips as i64);
            m.long(p.s);
            m.long(p.x);
            m.long(p.y);
            m.long(p.z);
            m.long(p.v);
        }
    }

    pub fn new(wanted: usize) -> Traffic {
        let mut skins: Vec<An2> = Vec::new();
        for i in 0..TRIMS.len() {
            skins.push(livery(TRIMS[i]));
        }
        Traffic {
            wanted: wanted.min(MAX_TRAFFIC),
            planes: Vec::new(),
            skins: skins,
            fields: Vec::new(),
            home: Frame::of(&Airfield::none(0, 0, 0)),
            started: false,
            seed: Seed::new("traffic"),
            towns: Vec::new(),
            next_town: 0,
            wait: 0,
            found: Vec::new(),
            scan_x: 0.0,
            scan_y: 0.0,
            player: PlayerAt { x: 0.0, y: 0.0, aboard: false },
        }
    }

    pub fn count(&self) -> usize {
        self.planes.len()
    }

    // What plane i sounds like, wherever it is (views leaves out what is not in sight).
    pub fn sounding(&self, i: usize) -> TrafficSound {
        let a = &self.planes[i];
        TrafficSound { x: a.x, y: a.y, z: a.z, vel: Vec3::new(sin(a.hd), 0.0, -cos(a.hd)) * (a.v as f32), rpm: a.heard }
    }

    // A new seed: everything starts again.
    pub fn reset(&mut self) {
        self.started = false;
        self.planes.clear();
        self.fields.clear();
        self.towns.clear();
        self.next_town = 0;
    }

    // One frame of `dt` seconds. `home` is the player's airfield (nothing happens before it is known).
    pub fn update(&mut self, world: &mut World, home: Option<Airfield>, player: PlayerAt, dt: f32) {
        self.player = player;
        if self.started && self.seed.sh != world.seed.sh {
            self.reset();
        }
        if !self.started {
            if let Some(af) = home {
                self.start(world, &af);
                // where they are from the first frame on (a long step: the attitudes settle at once)
                for i in 0..self.planes.len() {
                    self.pose_of(world, i, 1.0);
                }
            }
            return;
        }
        self.scan(world);
        let step = (dt as f64).max(0.0).min(0.1);
        for i in 0..self.planes.len() {
            self.advance(world, i, step);
        }
    }

    // ------------------------------------------------------------ the airfields round the player

    fn towns_round(&self, world: &World, x: f64, y: f64) -> Vec<Town> {
        let seed = world.seed;
        let px = x * GU;
        let py = y * GU;
        let reach = SCAN_M * GU + MAX_REACH * 0.4;
        let span = (TOWN_REGION as f64) * OMT_F;
        let rx = (px / span + 0.5).floor() as i32;
        let ry = (py / span + 0.5).floor() as i32;
        let n = (reach / span).ceil() as i32 + 1;
        let mut out: Vec<Town> = Vec::new();
        for j in (ry - n)..(ry + n + 1) {
            for i in (rx - n)..(rx + n + 1) {
                let t = town_at(&seed, i, j);
                if !t.ok || t.class < VILLAGE {
                    continue;
                }
                if length((t.cx as f64) * OMT_F - px, (t.cy as f64) * OMT_F - py) <= reach {
                    out.push(t);
                }
            }
        }
        out
    }

    fn field_of(world: &mut World, t: &Town) -> Airfield {
        let seed = world.seed;
        world.cache.air.get(&seed, &mut world.cache.towns, &mut world.cache.lakes, t)
    }

    // Once the player has moved on, looks for the airfields round the new place: a town every SCAN_FRAMES frames, placed a step a
    // frame and then taken whole, so that what is known does not depend on what the caches already held.
    fn scan(&mut self, world: &mut World) {
        if self.next_town >= self.towns.len() {
            if length(self.player.x - self.scan_x, self.player.y - self.scan_y) < SCAN_AGAIN {
                return;
            }
            self.scan_x = self.player.x;
            self.scan_y = self.player.y;
            self.towns = self.towns_round(world, self.scan_x, self.scan_y);
            self.next_town = 0;
            self.found.clear();
            self.wait = 0;
            return;
        }
        let t = self.towns[self.next_town];
        self.wait += 1;
        if self.wait < SCAN_FRAMES {
            let seed = world.seed;
            world.cache.air.step(&seed, &mut world.cache.towns, &mut world.cache.lakes, &t);
            return;
        }
        self.wait = 0;
        let af = Traffic::field_of(world, &t);
        if af.ok {
            self.found.push(Frame::of(&af));
        }
        self.next_town += 1;
        if self.next_town >= self.towns.len() {
            self.fields.clear();
            for i in 0..self.found.len() {
                self.fields.push(self.found[i]);
            }
        }
    }

    // ------------------------------------------------------------ the start

    fn start(&mut self, world: &mut World, home: &Airfield) {
        self.started = true;
        self.seed = world.seed;
        self.home = Frame::of(home);
        self.scan_x = self.player.x;
        self.scan_y = self.player.y;
        self.fields.clear();
        self.towns.clear();
        self.next_town = 0;
        let ts = self.towns_round(world, self.scan_x, self.scan_y);
        for i in 0..ts.len() {
            let af = Traffic::field_of(world, &ts[i]);
            if af.ok {
                self.fields.push(Frame::of(&af));
            }
        }
        // the other fields, nearest to the home one first
        let mut near: Vec<Frame> = Vec::new();
        for i in 0..self.fields.len() {
            let f = self.fields[i];
            if f.same(&self.home) {
                continue;
            }
            let d = f.dist(self.home.cx, self.home.cy);
            let mut at = near.len();
            near.push(f);
            while at > 0 && at < near.len() && near[at - 1].dist(self.home.cx, self.home.cy) > d {
                near[at] = near[at - 1];
                at -= 1;
            }
            near[at] = f;
        }
        self.planes.clear();
        for k in 0..self.wanted {
            self.spawn_first(k, &near);
        }
    }

    // The first places of the aircraft: one parked at the home field, one coming over it, one circling above it, the rest parked on
    // the fields round it.
    fn spawn_first(&mut self, k: usize, near: &Vec<Frame>) {
        let home = self.home;
        let mut g = self.dice(k, 0);
        let cruise = CRUISE_H + 25.0 * ((k % 4) as f64);
        if k == 0 {
            let mut a = self.blank(home, cruise);
            a.legs = self.parked(&home, 45.0 + 30.0 * g.next());
            self.planes.push(a);
            return;
        }
        if k == 1 || k == 2 {
            let z;
            let mut p;
            if k == 1 {
                // overhead, down the home strip against the take-off direction, on the circuit's side of it
                let s = home.point(4000.0, -170.0);
                z = home.run + 128.0;
                p = Path::new(s.0, s.1, home.hd + PI);
                p.line(CRUISE, 5200.0, 43.0, 43.0);
            } else {
                // circling over the far end of the home field
                let s = home.point(900.0, -500.0);
                z = home.run + 125.0;
                p = Path::new(s.0, s.1, home.hd);
                for _i in 0..2 {
                    p.arc(CRUISE, 1.0, 350.0, 6.283185307179586, 36.0);
                }
            }
            p.profile(0, z, z, z, 0.0, 0.0);
            let pick = self.first_free(near, k + 2);
            if pick >= near.len() {
                return;
            }
            let dest = near[pick];
            let mut a = self.blank(dest, cruise);
            p.arrive(z, &dest, -1.0, z - dest.run);
            a.legs = p.legs;
            if !self.clear_of_hills(&a.legs) {
                a.legs = self.parked(&dest, 20.0 + 30.0 * g.next()); // a mountain in the way: it starts on the ground instead
            }
            self.planes.push(a);
            return;
        }
        // parked round about: the second and third nearest first (the nearest is often on the far side of the runway's end)
        let pick = self.first_free(near, match_order(k - 3));
        if pick >= near.len() {
            return; // no field left for it: fewer in the sky
        }
        let field = near[pick];
        let waits = [2.0, 20.0, 34.0, 4.0, 50.0];
        let i = (k - 3) % waits.len();
        let mut a = self.blank(field, cruise);
        a.legs = self.parked(&field, waits[i] + 4.0 * g.next());
        self.planes.push(a);
    }

    // the index in `near` of the first field from `from` on that no aircraft has; near.len() if none
    fn first_free(&self, near: &Vec<Frame>, from: usize) -> usize {
        let n = near.len();
        for k in 0..n {
            let i = (from + k) % n;
            if !self.taken(&near[i], self.planes.len()) {
                return i;
            }
        }
        n
    }

    fn taken(&self, f: &Frame, me: usize) -> bool {
        for j in 0..self.planes.len() {
            // strips closer together than this may cross: they count as one
            if j != me && self.planes[j].to.dist(f.cx, f.cy) < SHARED {
                return true;
            }
        }
        false
    }

    fn dice(&self, k: usize, trips: u32) -> MixRng {
        let mut key = self.seed.key();
        key.word("traffic");
        key.int(k as i64);
        key.int(trips as i64);
        MixRng::from_key(&key)
    }

    fn parked(&self, f: &Frame, seconds: f64) -> Vec<Leg> {
        let spot = f.point(SPOT_A, f.side * SPOT_W);
        let mut l = Leg::new(PARKED, spot.0, spot.1, f.hd - (f.side as f32) * PI * 0.5, seconds);
        l.gate = GATE_DEPART;
        let mut out: Vec<Leg> = Vec::new();
        out.push(l);
        out
    }

    fn blank(&self, field: Frame, cruise: f64) -> Aircraft {
        Aircraft { legs: Vec::new(), li: 0, s: 0.0, to: field, from: field, cruise: cruise, trips: 0, x: field.cx, y: field.cy, z: field.run, hd: field.hd, pitch: rest_pose().0, bank: 0.0, v: 0.0, lift: 0.0, prop: 0.0, rpm: 0.0, heard: 0.0, elevator: 0.0 }
    }

    // ------------------------------------------------------------ the rules

    fn box_on(&self) -> bool {
        self.player.aboard && self.home.dist(self.player.x, self.player.y) < BOX_ON
    }

    // May these legs, from `from` on up to the next place where the aircraft can wait, be flown now?
    fn open(&self, legs: &Vec<Leg>, from: usize, strip: &Frame) -> bool {
        if !self.player.aboard {
            return true;
        }
        if strip.dist(self.player.x, self.player.y) < STRIP_NEAR {
            return false;
        }
        if !self.box_on() {
            return true;
        }
        for i in from..legs.len() {
            let l = &legs[i];
            if l.gate == GATE_ARRIVE {
                break;
            }
            let steps = ((l.len / 40.0).ceil() as i32).max(1);
            for k in 0..(steps + 1) {
                let s = l.len * (k as f64) / (steps as f64);
                if !l.ground && l.height(s) - self.home.run > LOW_M {
                    continue;
                }
                let p = l.at(s);
                let q = self.home.local(p.0, p.1);
                if q.0 > BOX_A0 && q.0 < BOX_A1 && q.1 > BOX_W0 && q.1 < BOX_W1 {
                    return false;
                }
            }
        }
        true
    }

    // Do these legs pass well above every mountain? (Without the relief layer there is none in reach of their heights.)
    fn clear_of_hills(&self, legs: &Vec<Leg>) -> bool {
        if !self.seed.relief {
            return true;
        }
        for i in 0..legs.len() {
            let l = &legs[i];
            if l.ground {
                continue;
            }
            let steps = ((l.len / 100.0).ceil() as i32).max(1);
            for k in 0..(steps + 1) {
                let s = l.len * (k as f64) / (steps as f64);
                let p = l.at(s);
                let gx = p.0 * GU;
                let gy = p.1 * GU;
                let hill = relief::height(&self.seed, gx, gy) + worldgen::upland::height(&self.seed, gx, gy);
                if hill > 0.0 && (l.height(s) - HILL_CLEAR) * GU < altitude_at(&self.seed, gx, gy, 1.0e9) + relief::height(&self.seed, gx, gy) {
                    return false;
                }
            }
        }
        true
    }

    // Leaves: to a free field some way off (now and then round the pattern and back), if a way there is open now.
    fn depart(&mut self, i: usize) -> bool {
        if i >= self.planes.len() {
            return false;
        }
        let here = self.planes[i].to;
        let cruise = self.planes[i].cruise;
        let mut g = self.dice(i, self.planes[i].trips.wrapping_add(1));
        let circuit = g.next() < 0.2;
        let n = self.fields.len();
        let first = ((g.next() * (n as f64)) as usize).min(n.max(1) - 1);
        for k in 0..(n + 1) {
            let dest;
            if circuit && k == 0 || k == n {
                dest = here;
            } else {
                dest = self.fields[(first + k) % n];
                let d = dest.dist(here.cx, here.cy);
                if d < HOP_LO || d > HOP_HI || dest.dist(self.player.x, self.player.y) > RETIRE - 1000.0 || self.taken(&dest, i) {
                    continue;
                }
            }
            for side in 0..2 {
                let pattern = if side == 0 { -1.0 } else { 1.0 };
                let legs = trip(&here, &dest, pattern, cruise);
                if self.clear_of_hills(&legs) && self.open(&legs, 0, &here) && self.open(&legs, 0, &dest) {
                    let a = &mut self.planes[i];
                    a.legs = legs;
                    a.li = 0;
                    a.s = 0.0;
                    a.from = here;
                    a.to = dest;
                    a.trips = a.trips.wrapping_add(1);
                    return true;
                }
            }
        }
        false
    }

    // Puts an aircraft that has gone far off back, parked, on a free field not far from the player.
    fn retire(&mut self, i: usize) {
        if i >= self.planes.len() {
            return;
        }
        let a = &self.planes[i];
        if length(a.x - self.player.x, a.y - self.player.y) <= RETIRE || a.to.dist(self.player.x, self.player.y) <= SPAWN_HI {
            return;
        }
        let n = self.fields.len();
        if n == 0 {
            return;
        }
        let mut g = self.dice(i, self.planes[i].trips.wrapping_add(1000));
        let first = ((g.next() * (n as f64)) as usize).min(n - 1);
        for k in 0..n {
            let f = self.fields[(first + k) % n];
            let d = f.dist(self.player.x, self.player.y);
            if d < SPAWN_LO || d > SPAWN_HI || self.taken(&f, i) {
                continue;
            }
            let legs = self.parked(&f, 5.0 + 40.0 * g.next());
            let a = &mut self.planes[i];
            a.legs = legs;
            a.li = 0;
            a.s = 0.0;
            a.from = f;
            a.to = f;
            a.trips = a.trips.wrapping_add(1);
            a.lift = 0.0;
            a.bank = 0.0;
            a.pitch = rest_pose().0;
            a.x = f.point(SPOT_A, f.side * SPOT_W).0;
            a.y = f.point(SPOT_A, f.side * SPOT_W).1;
            return;
        }
    }

    // ------------------------------------------------------------ one frame of one aircraft

    fn advance(&mut self, world: &World, i: usize, dt: f64) {
        if i >= self.planes.len() {
            return;
        }
        self.retire(i);
        let mut left = dt;
        for _pass in 0..8 {
            let a = &self.planes[i];
            if a.li >= a.legs.len() {
                break;
            }
            let l = a.legs[a.li];
            if l.gate == GATE_DEPART {
                let s = a.s + left;
                if s < l.len {
                    self.planes[i].s = s;
                } else if !self.depart(i) {
                    self.planes[i].s = (l.len - 1.0).max(0.0);
                }
                break;
            }
            if l.gate == GATE_ARRIVE && a.s == 0.0 && self.open(&a.legs, a.li + 1, &a.to) {
                self.planes[i].li += 1;
                continue;
            }
            let v = if l.state == PIVOT { 1.0 } else { l.speed(a.s).max(1.0) };
            let s = a.s + v * left;
            if s < l.len {
                self.planes[i].s = s;
                break;
            }
            left = (s - l.len) / v;
            let a = &mut self.planes[i];
            a.s = 0.0;
            if l.gate == GATE_ARRIVE {
                // round once more, unless the strip has opened
                if !self.open(&self.planes[i].legs, self.planes[i].li + 1, &self.planes[i].to) {
                    self.planes[i].s = 0.0001;
                } else {
                    self.planes[i].li += 1;
                }
                continue;
            }
            a.li += 1;
            if a.li >= a.legs.len() {
                // arrived: parked for a while
                let to = a.to;
                let mut g = self.dice(i, self.planes[i].trips.wrapping_add(500));
                let legs = self.parked(&to, 30.0 + 50.0 * g.next());
                let a = &mut self.planes[i];
                a.legs = legs;
                a.li = 0;
                a.from = to;
                break;
            }
        }
        self.pose_of(world, i, dt as f32);
    }

    // Where and how the aircraft is, from its leg: attitude eased so that nothing snaps where legs join.
    fn pose_of(&mut self, world: &World, i: usize, dt: f32) {
        if i >= self.planes.len() {
            return;
        }
        let relief_on = world.seed.relief;
        let a = &mut self.planes[i];
        if a.li >= a.legs.len() {
            return;
        }
        let l = a.legs[a.li];
        let s = a.s.min(l.len);
        let p = l.at(s);
        a.x = p.0;
        a.y = p.1;
        a.hd = p.2;
        a.v = if l.state == PARKED || l.state == PIVOT { 0.0 } else { l.speed(s) };
        let rest = rest_pose().0;
        let vf = a.v as f32;
        let pitch_to;
        let bank_to;
        if l.ground {
            let f = if l.state == TAXI_OUT || l.state == TAKEOFF || l.state == PARKED { a.from } else { a.to };
            let w = f.local(a.x, a.y).1;
            a.z = if w.abs() > 20.0 { f.apron } else { f.run };
            a.lift = 0.0;
            // the tail comes up with speed and goes down again as it slows; the nose lifts at the end of the take-off roll
            let mut t = rest * clamp((17.0 - vf) / 8.0, 0.0, 1.0);
            if l.state == TAKEOFF && l.len - s < 25.0 {
                t += 0.09;
            }
            pitch_to = t;
            bank_to = 0.0;
        } else {
            let z = l.height(s);
            let grade = (l.height((s + 1.0).min(l.len)) - l.height((s - 1.0).max(0.0))) / ((s + 1.0).min(l.len) - (s - 1.0).max(0.0)).max(0.001);
            let mut extra = 0.0;
            if relief_on && l.state != FINAL {
                let gx = a.x * GU;
                let gy = a.y * GU;
                let ground = (altitude_at(&world.seed, gx, gy, 1.0e9) + relief::height(&world.seed, gx, gy)) / GU;
                extra = (ground + 90.0 - z).max(0.0);
            }
            a.lift += (extra - a.lift).max(-4.0 * (dt as f64)).min(8.0 * (dt as f64));
            a.z = z + a.lift;
            let mut t = atan2(grade as f32, 1.0) + 0.03;
            if l.state == FINAL && l.len - s < 70.0 {
                // the flare: three points
                t = rest * (1.0 - ((l.len - s) as f32) / 70.0);
            }
            pitch_to = t;
            let turn = if l.turn == 0.0 { 0.0 } else { atan2(vf * vf, 9.81 * (l.r as f32)) };
            bank_to = clamp((l.turn as f32) * turn, -0.5, 0.5);
        }
        let dp = clamp(pitch_to - a.pitch, -0.25 * dt, 0.25 * dt);
        a.pitch += dp;
        let db = clamp(bank_to - a.bank, -0.4 * dt, 0.4 * dt);
        a.bank += db;
        a.elevator = if dt > 0.0 { clamp(4.0 * dp / dt, -0.6, 0.6) } else { 0.0 };
        a.rpm = if l.state == PARKED {
            if l.len - s < 9.0 {
                700.0
            } else {
                0.0
            }
        } else if l.ground && l.state != TAKEOFF {
            1100.0
        } else {
            1800.0
        };
        a.heard = if a.rpm <= 0.0 { 0.0 } else if a.heard <= 0.0 { a.rpm } else { a.heard + clamp(a.rpm - a.heard, -500.0 * dt, 350.0 * dt) };
        // the blades turn visibly only below the disc's speed (and slowly enough not to stand still on the screen)
        if a.rpm > 0.0 {
            a.prop += a.rpm * 0.006 * dt;
            if a.prop > 2.0 * PI {
                a.prop -= 2.0 * PI;
            }
        }
    }

    // ------------------------------------------------------------ drawing

    // The centre of gravity of an aircraft (metres: x east, y up, z south) and its attitude's model matrix.
    fn model_of(&self, a: &Aircraft) -> (f64, f64, f64, Mat4) {
        let c = cos(a.pitch);
        let s = sin(a.pitch);
        // the lowest wheel below the centre of gravity at this pitch (the mains, or the tail wheel when the nose is high)
        let mains = -(MAIN_LEFT.y * c - MAIN_LEFT.z * s);
        let tail = -(TAIL_WHEEL.y * c - TAIL_WHEEL.z * s);
        let on_ground = a.li < a.legs.len() && a.legs[a.li].ground;
        let gear = mains.max(tail) - (if on_ground { 0.1 } else { 0.0 });
        let m = Mat4::from_quat(attitude(a.hd, a.pitch, a.bank));
        (a.x, a.z + (gear as f64), a.y, m)
    }

    // What to draw this frame: the aircraft within `range` game units of the camera that are not behind it. `cam` is the camera in
    // game units (x, y, height), `fwd` the way it looks (renderer axes), (ox, oy) the renderer's origin.
    pub fn views(&self, ox: f64, oy: f64, cam: (f64, f64, f64), fwd: Vec3, range: f64) -> Vec<TrafficView> {
        let mut out: Vec<TrafficView> = Vec::new();
        for i in 0..self.planes.len() {
            let a = &self.planes[i];
            let (x, h, y, pose) = self.model_of(a);
            let px = x * GU;
            let py = y * GU;
            let pz = h * GU;
            let dx = px - cam.0;
            let dy = py - cam.1;
            let dz = pz - cam.2;
            let d = length(length(dx, dy), dz);
            if d > range || (dx * (fwd.x as f64) + dz * (fwd.y as f64) + dy * (fwd.z as f64)) < -15.0 * GU {
                continue;
            }
            let mut m = units::render_matrix(&pose, Vec3::ZERO);
            m.m[12] = ((px - ox) * 0.01) as f32;
            m.m[13] = (pz * 0.01) as f32;
            m.m[14] = ((py - oy) * 0.01) as f32;
            let surfaces = Surfaces { elevator: a.elevator, aileron: 0.0, rudder: 0.0, flaps: flaps_of(a) };
            let low = d > LOW_BEYOND * GU;
            let prop = d < PROP_WITHIN * GU;
            out.push(TrafficView { skin: i % self.skins.len(), view: PlaneView { model: m, pose: an2::pose(&surfaces, a.prop), rpm: a.rpm, low: low, prop: prop, rotor: None } });
        }
        out
    }

    // The meshes and bones of one view, for a renderer that skins them itself.
    pub fn parts<'a>(&'a self, t: &TrafficView) -> Vec<Part<'a>> {
        self.skins[t.skin % self.skins.len()].parts(&t.view.pose, t.view.rpm, t.view.low, t.view.prop)
    }

    pub fn disc_part<'a>(&'a self, t: &TrafficView) -> Option<Part<'a>> {
        self.skins[t.skin % self.skins.len()].disc_part(&t.view.pose, t.view.rpm, t.view.low, t.view.prop)
    }

    // How opaque the discs are drawn (0..255), for a renderer that blends them itself.
    pub fn disc_alpha(&self) -> u8 {
        DISC_ALPHA
    }

    // The software renderer.
    pub fn draw(&self, r: &mut Renderer, t: &TrafficView) {
        self.skins[t.skin % self.skins.len()].draw_with(r, &t.view.model, &t.view.pose, t.view.rpm, t.view.low, t.view.prop);
    }

    pub fn draw_disc(&self, r: &mut Renderer, t: &TrafficView) {
        self.skins[t.skin % self.skins.len()].draw_disc(r, &t.view.model, &t.view.pose, t.view.rpm, t.view.low, t.view.prop);
    }

    // ------------------------------------------------------------ for the trace (FANG_TRAFFIC_TRACE)

    // One aircraft as text: its field, state, place in that field's take-off frame, the wheels' height above the runway, speed and
    // distance to the player. `low` is how far the lowest drawn wheel is above the pad (game units), from the matrix it is drawn with.
    pub fn trace(&self, i: usize) -> String {
        if i >= self.planes.len() {
            return String::new();
        }
        let a = &self.planes[i];
        let state = if a.li < a.legs.len() { a.legs[a.li].state } else { PARKED };
        let departing = state == TAXI_OUT || state == TAKEOFF || state == CLIMB || state == PARKED;
        let f = if departing { a.from } else { a.to };
        let q = f.local(a.x, a.y);
        let (_x, h, _y, m) = self.model_of(a);
        let wheels = [MAIN_LEFT, MAIN_RIGHT, TAIL_WHEEL];
        let mut low = 1.0e9;
        for k in 0..3 {
            let y = m.transform_point(wheels[k]).y as f64;
            if y < low {
                low = y;
            }
        }
        let above = (h + low - f.run) * GU;
        let name = STATE_NAMES[(state as usize).min(STATE_NAMES.len() - 1)];
        let at = format!("#{} {} field({},{}) to({},{}) a={} w={}", i, name, f.key_x, f.key_y, a.to.key_x, a.to.key_y, q.0 as i64, q.1 as i64);
        let mut heading = (a.hd * 180.0 / PI) as i64 % 360;
        if heading < 0 {
            heading += 360;
        }
        let motion = format!("wheels={}gu v={} hdg={}", tenths(above as f32), a.v as i64, heading);
        format!("{} {} dist={} at=({},{},{})", at, motion, length(a.x - self.player.x, a.y - self.player.y) as i64, (a.x * GU) as i64, (a.y * GU) as i64, (h * GU) as i64)
    }
}

fn flaps_of(a: &Aircraft) -> f32 {
    if a.li >= a.legs.len() {
        return 0.0;
    }
    let s = a.legs[a.li].state;
    if s == TAKEOFF || s == CLIMB {
        0.5
    } else if s == FINAL || s == ROLLOUT {
        1.0
    } else {
        0.0
    }
}

// which of the fields round the home one (nearest first) the k-th parked aircraft starts on
fn match_order(k: usize) -> usize {
    if k == 0 {
        1
    } else if k == 1 {
        2
    } else if k == 2 {
        0
    } else {
        k
    }
}
