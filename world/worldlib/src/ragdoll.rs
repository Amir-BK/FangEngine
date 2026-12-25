// ragdoll - a body with nobody in it: what a zombie becomes when a car throws it or something kills it. Fifteen points (the joints
// that matter) held together by sticks, stepped with position-based dynamics: they fall, slide, hit the ground, walls, trunks, parked
// cars and the car that is being driven, and come to rest. The rig's 22 bones follow the points, so the same skinned bodies are drawn.
//
// It starts from the bones the figure had in the frame before (start), so nothing jumps, and it can go back to a figure's bones (rise):
// that is how one that lives through it stands up again. Deterministic: only dt and the world go in.
//
// Points and bones are Vec3 and Mat4 in the renderer's axes (x, up, y) but in game units (the figure is 60 tall).

use fang::math::{Mat4, Quat, Vec3};

use crate::cardrive::{HALF_LENGTH, HALF_WIDTH};
use crate::obstacle::Obstacle;
use crate::rigdata::{BONES, PARENTS, REST_POS};
use crate::world::World;

pub const POINTS: usize = 15;
const SH_L: usize = 0; // the shoulders and the hips: the trunk
const SH_R: usize = 1;
const HIP_L: usize = 2;
const HIP_R: usize = 3;
const HEAD: usize = 4; // the middle of the skull
const EL_L: usize = 5;
const EL_R: usize = 6;
const HA_L: usize = 7;
const HA_R: usize = 8;
const KN_L: usize = 9;
const KN_R: usize = 10;
const AN_L: usize = 11;
const AN_R: usize = 12;
const TO_L: usize = 13;
const TO_R: usize = 14;

// The bone each point sits at the root of (the head's is moved up into the skull), its radius in game units at size 1, and how
// easily it is moved (the trunk is heavy).
const POINT_BONE: [usize; POINTS] = [7, 11, 14, 18, 5, 8, 12, 9, 13, 15, 19, 16, 20, 17, 21];
const RADIUS: [f32; POINTS] = [4.2, 4.2, 4.2, 4.2, 4.6, 2.4, 2.4, 2.0, 2.0, 2.8, 2.8, 2.6, 2.6, 1.6, 1.6];
const EASE: [f32; POINTS] = [0.45, 0.45, 0.4, 0.4, 0.8, 1.0, 1.0, 1.3, 1.3, 0.8, 0.8, 1.0, 1.0, 1.4, 1.4];
const SKULL: f32 = 0.11; // metres from the head bone's root to the middle of the skull

const GRAVITY: f32 = 330.0; // game units a second, a second: 9.9 m
const SUBSTEPS: f32 = 180.0; // a second
const ROUNDS: usize = 5; // over the sticks in a substep
const MOST_SPEED: f32 = 900.0;
const LOOSE: f32 = 380.0; // no point goes faster than this against the body as a whole: limbs flail, they do not whip
const LIMP: f32 = 1.5; // the share of that a point loses in a second
const AIR: f32 = 0.25; // the share of its speed a point loses in a second in the air,
const LYING: f32 = 2.5; // and on the ground, besides the friction
const FRICTION: f32 = 1.0;
const BOUNCE: f32 = 0.22;
const STILL: f32 = 9.0; // slower than this, all of it,
const STILL_FOR: f32 = 0.35; // for so many seconds, and it has come to rest
const TIRED: f32 = 5.0; // after so many seconds a slow one rests too,
const LONGEST: f32 = 9.0; // and after these any
const NEAR: f64 = 80.0; // obstacles this near its middle are asked for once a step

// The driven car as a body feels it: two boxes, the bonnet and boot below the cabin.
const CAR_CLEAR: f32 = 8.0; // under it there is room
const BONNET: f32 = 29.0;
const CABIN: f32 = 45.0;

const TURN_BACK: f32 = 0.35; // game units a round at most by which a joint bent the wrong way is put right: it eases over

const RIGID: u8 = 0;
const LEAST: u8 = 1; // no nearer than this
const MOST: u8 = 2; // no farther

#[derive(Clone, Copy)]
struct Stick {
    a: usize,
    b: usize,
    kind: u8,
    len: f32,
    hold: f32, // how much of the error a round takes away
}

// What sends it off: `low` and `high` are the speeds the feet and the head get along the unit vector (dx, dy) of the ground, `up`
// what everything gets upwards, `spin` radians a second about the upright.
#[derive(Clone, Copy)]
pub struct Kick {
    pub dx: f64,
    pub dy: f64,
    pub low: f32,
    pub high: f32,
    pub up: f32,
    pub spin: f32,
}

// The driven car at the end of the step.
#[derive(Clone, Copy)]
pub struct Bumper {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub fx: f64, // where its nose points (unit)
    pub fy: f64,
    pub speed: f64, // along that
}

pub struct Doll {
    pub id: u32,     // whose body
    pub slot: usize, // which of the drawer's places it has
    pub awake: bool, // still moving
    pub rising: bool,
    pub x: f64, // the middle of its hips (game units, z the height); while rising the place where it will stand
    pub y: f64,
    pub z: f64,
    pub bones: Vec<Mat4>, // the body: the rig's bones about (x, y, z)
    pub drawn: Vec<Mat4>, // what is drawn in their place for a moment, when not empty (the richer look's easing; no rule reads it)
    ox: f64, // what the points are relative to
    oy: f64,
    oz: f64,
    p: [Vec3; POINTS],
    was: [Vec3; POINTS],
    v: [Vec3; POINTS],
    start: [Vec3; POINTS],
    first: Vec<Mat4>, // the bones it began with, about the same origin
    turn: [Quat; BONES], // how far each has turned since
    sticks: Vec<Stick>,
    size: f32,
    pub age: f32,
    calm: f32,
}

// ---- small geometry ---------------------------------------------------------------------------------------------------------

fn at(m: &Mat4) -> Vec3 {
    Vec3::new(m.m[12], m.m[13], m.m[14])
}

fn column(m: &Mat4, c: usize) -> Vec3 {
    Vec3::new(m.m[c * 4], m.m[c * 4 + 1], m.m[c * 4 + 2])
}

fn from_columns(x: Vec3, y: Vec3, z: Vec3, t: Vec3) -> Mat4 {
    Mat4 { m: [x.x, x.y, x.z, 0.0, y.x, y.y, y.z, 0.0, z.x, z.y, z.z, 0.0, t.x, t.y, t.z, 1.0] }
}

// The rotation whose columns are the unit vectors x, y, z.
fn quat_of(x: Vec3, y: Vec3, z: Vec3) -> Quat {
    let trace = x.x + y.y + z.z;
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        Quat::new((y.z - z.y) / s, (z.x - x.z) / s, (x.y - y.x) / s, 0.25 * s)
    } else if x.x > y.y && x.x > z.z {
        let s = (1.0 + x.x - y.y - z.z).max(1.0e-9).sqrt() * 2.0;
        Quat::new(0.25 * s, (y.x + x.y) / s, (z.x + x.z) / s, (y.z - z.y) / s)
    } else if y.y > z.z {
        let s = (1.0 + y.y - x.x - z.z).max(1.0e-9).sqrt() * 2.0;
        Quat::new((y.x + x.y) / s, 0.25 * s, (z.y + y.z) / s, (z.x - x.z) / s)
    } else {
        let s = (1.0 + z.z - x.x - y.y).max(1.0e-9).sqrt() * 2.0;
        Quat::new((z.x + x.z) / s, (z.y + y.z) / s, 0.25 * s, (x.y - y.x) / s)
    };
    q.normalized()
}

// The frame with its x along `side` and its y as near `up` as that allows.
fn frame(side: Vec3, up: Vec3) -> Quat {
    let x = side.normalized();
    let z = x.cross(up).normalized();
    if x.length_sq() < 0.5 || z.length_sq() < 0.5 {
        return Quat::IDENTITY;
    }
    quat_of(x, z.cross(x), z)
}

// The shortest rotation that takes the direction of a to that of b.
fn swing(a: Vec3, b: Vec3) -> Quat {
    let u = a.normalized();
    let v = b.normalized();
    if u.length_sq() < 0.5 || v.length_sq() < 0.5 {
        return Quat::IDENTITY;
    }
    let c = u.dot(v);
    if c < -0.9999 {
        // about face: any axis square to it
        let other = if u.x.abs() < 0.8 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 1.0, 0.0) };
        let k = u.cross(other).normalized();
        return Quat::new(k.x, k.y, k.z, 0.0);
    }
    let k = u.cross(v);
    Quat::new(k.x, k.y, k.z, 1.0 + c).normalized()
}

// A bone's rotation, and what is left of its matrix when that is taken out (its size, and a little shear).
fn split(m: &Mat4) -> (Quat, [Vec3; 3]) {
    let y = column(m, 1).normalized();
    let z = column(m, 0).cross(y).normalized();
    let x = y.cross(z);
    let mut rest = [Vec3::ZERO; 3];
    for c in 0..3 {
        let v = column(m, c);
        rest[c] = Vec3::new(x.dot(v), y.dot(v), z.dot(v));
    }
    (quat_of(x, y, z), rest)
}

fn smooth(t: f32) -> f32 {
    let u = t.max(0.0).min(1.0);
    u * u * (3.0 - 2.0 * u)
}

// ---- the body ---------------------------------------------------------------------------------------------------------------

impl Doll {
    // The body of `id`, whose bones about the point (x, y, z) are `bones` (game units, its own size in them): `size` is that of its
    // kind.
    pub fn new(id: u32, slot: usize, x: f64, y: f64, z: f64, bones: &[Mat4], size: f32) -> Doll {
        let mut first: Vec<Mat4> = Vec::new();
        for b in 0..BONES {
            first.push(if b < bones.len() { bones[b] } else { Mat4::IDENTITY });
        }
        let mut p = [Vec3::ZERO; POINTS];
        for i in 0..POINTS {
            p[i] = at(&first[POINT_BONE[i]]);
        }
        p[HEAD] = first[POINT_BONE[HEAD]].transform_point(Vec3::new(0.0, SKULL, 0.0));
        let mut doll = Doll { id: id, slot: slot, awake: true, rising: false, x: x, y: y, z: z, bones: Vec::new(), drawn: Vec::new(), ox: x, oy: y, oz: z, p: p, was: p, v: [Vec3::ZERO; POINTS], start: p, first: first, turn: [Quat::IDENTITY; BONES], sticks: Vec::new(), size: size, age: 0.0, calm: 0.0 };
        doll.tie();
        doll.follow();
        doll
    }

    fn span(&self, a: usize, b: usize) -> f32 {
        (self.p[a] - self.p[b]).length()
    }

    fn stick(&mut self, a: usize, b: usize, kind: u8, len: f32, hold: f32) {
        self.sticks.push(Stick { a: a, b: b, kind: kind, len: len, hold: hold });
    }

    fn tie(&mut self) {
        let trunk = (self.span(SH_L, HIP_L) + self.span(SH_R, HIP_R)) * 0.5;
        let neck = (self.span(HEAD, SH_L) + self.span(HEAD, SH_R)) * 0.5;
        // the trunk gives a little when it twists
        let l = self.span(SH_L, SH_R);
        self.stick(SH_L, SH_R, RIGID, l, 1.0);
        let l = self.span(HIP_L, HIP_R);
        self.stick(HIP_L, HIP_R, RIGID, l, 1.0);
        let pairs = [(SH_L, HIP_L, 0.9), (SH_R, HIP_R, 0.9), (SH_L, HIP_R, 0.5), (SH_R, HIP_L, 0.5), (HEAD, SH_L, 1.0), (HEAD, SH_R, 1.0)];
        for k in 0..pairs.len() {
            let (a, b, hold) = pairs[k];
            let l = self.span(a, b);
            self.stick(a, b, RIGID, l, hold);
        }
        // the head nods and rolls, but not into the chest
        self.stick(HEAD, HIP_L, LEAST, trunk + neck * 0.35, 0.5);
        self.stick(HEAD, HIP_R, LEAST, trunk + neck * 0.35, 0.5);
        for s in 0..2 {
            let upper = self.span(SH_L + s, EL_L + s);
            let fore = self.span(EL_L + s, HA_L + s);
            self.stick(SH_L + s, EL_L + s, RIGID, upper, 1.0);
            self.stick(EL_L + s, HA_L + s, RIGID, fore, 1.0);
            self.stick(SH_L + s, HA_L + s, LEAST, (upper + fore) * 0.35, 0.6);
            // the arms stay out of the trunk and the head
            self.stick(EL_L + s, SH_R - s, LEAST, upper * 0.8, 0.4);
            self.stick(EL_L + s, HIP_L + s, LEAST, trunk * 0.35, 0.4);
            self.stick(HA_L + s, HIP_R - s, LEAST, trunk * 0.3, 0.4);
            self.stick(HA_L + s, HEAD, LEAST, neck * 0.7, 0.4);
            let thigh = self.span(HIP_L + s, KN_L + s);
            let shin = self.span(KN_L + s, AN_L + s);
            let foot = self.span(AN_L + s, TO_L + s);
            self.stick(HIP_L + s, KN_L + s, RIGID, thigh, 1.0);
            self.stick(KN_L + s, AN_L + s, RIGID, shin, 1.0);
            self.stick(AN_L + s, TO_L + s, RIGID, foot, 1.0);
            self.stick(KN_L + s, TO_L + s, LEAST, (shin * shin + foot * foot).sqrt() * 0.95, 0.6);
            self.stick(KN_L + s, TO_L + s, MOST, shin + foot * 0.8, 0.6);
            self.stick(HIP_L + s, AN_L + s, LEAST, (thigh + shin) * 0.42, 0.6);
            self.stick(SH_L + s, KN_L + s, LEAST, (trunk + thigh) * 0.55, 0.5);
        }
        // the legs: neither through each other nor a split
        let thigh = self.span(HIP_L, KN_L);
        self.stick(KN_L, KN_R, LEAST, 5.0 * self.size, 0.5);
        self.stick(AN_L, AN_R, LEAST, 4.5 * self.size, 0.5);
        self.stick(KN_L, KN_R, MOST, thigh * 1.35, 0.5);
    }

    // Sends it off (again).
    pub fn kick(&mut self, k: &Kick) {
        self.awake = true;
        self.rising = false;
        self.age = 0.0;
        self.calm = 0.0;
        let mid = self.middle();
        let tall = 58.0 * self.size;
        let mut low = self.p[0].y;
        for i in 1..POINTS {
            low = low.min(self.p[i].y);
        }
        for i in 0..POINTS {
            let h = ((self.p[i].y - low) / tall).max(0.0).min(1.0);
            let along = k.low + (k.high - k.low) * h;
            let r = self.p[i] - mid;
            self.v[i] = self.v[i] + Vec3::new(k.dx as f32 * along + r.z * k.spin, k.up, k.dy as f32 * along - r.x * k.spin);
        }
    }

    fn middle(&self) -> Vec3 {
        (self.p[HIP_L] + self.p[HIP_R]) * 0.5
    }

    // The fastest of its points, game units a second.
    pub fn speed(&self) -> f32 {
        let mut most = 0.0f32;
        for i in 0..POINTS {
            most = most.max(self.v[i].length_sq());
        }
        most.sqrt()
    }

    // How far the worst of its bones is from its length, as a share of it, and how deep the deepest point is in the ground (checks).
    pub fn faults(&self, world: &World) -> (f32, f32) {
        let mut worst = 0.0f32;
        for k in 0..self.sticks.len() {
            let s = self.sticks[k];
            if s.kind == RIGID && s.len > 0.0 {
                worst = worst.max((self.span(s.a, s.b) / s.len - 1.0).abs());
            }
        }
        let mut deep = 0.0f32;
        for i in 0..POINTS {
            deep = deep.max(self.ground(world, self.p[i]) - self.p[i].y);
        }
        (worst, deep)
    }

    // Lies again, moved by (dx, dy): what it lay on or in has changed (an edit's house).
    pub fn stir(&mut self, dx: f64, dy: f64) {
        self.ox += dx;
        self.oy += dy;
        self.x += dx;
        self.y += dy;
        if !self.rising {
            self.awake = true;
            self.age = 1.0e-6;
            self.calm = 0.0;
        }
    }

    // The height of what is under a point, in the points' frame.
    fn ground(&self, world: &World, p: Vec3) -> f32 {
        // in the deep sea a body floats at the surface
        let under = if world.sea { 8.0 } else { 25.0 };
        let h = world.stand(self.ox + p.x as f64, self.oy + p.z as f64, self.oz + p.y as f64).max(world.water(self.ox + p.x as f64, self.oy + p.z as f64) - under);
        (h - self.oz) as f32
    }

    // The height of what is under a point, in the points' frame.
    fn ground_with(&self, world: &World, houses: &[(usize, usize)], p: Vec3) -> f32 {
        // in the deep sea a body floats at the surface
        let under = if world.sea { 8.0 } else { 25.0 };
        let px = self.ox + p.x as f64;
        let py = self.oy + p.z as f64;
        let h = world.stand_in_list(houses, px, py, self.oz + p.y as f64).max(world.water(px, py) - under);
        (h - self.oz) as f32
    }

    // Time goes on by dt seconds. `scratch` is working space.
    pub fn step(&mut self, dt: f32, world: &World, car: Option<Bumper>, scratch: &mut Vec<Obstacle>) {
        if !self.awake || self.rising || dt <= 0.0 {
            return;
        }
        if !world.has((self.x / 1000.0).floor() as i32, (self.y / 1000.0).floor() as i32) {
            self.awake = false; // nothing to lie on is loaded here
            return;
        }
        self.age += dt;
        // what stands near it; an open house is its walls, which the world knows
        world.obstacles_near(self.x, self.y, NEAR, scratch);
        if world.houses {
            let mut keep = 0;
            for k in 0..scratch.len() {
                if !world.opened(&scratch[k]) {
                    scratch[keep] = scratch[k];
                    keep += 1;
                }
            }
            scratch.truncate(keep);
        }
        let mut houses: Vec<(usize, usize)> = Vec::new();
        if world.houses {
            let mut max_r = 0.0f64;
            for i in 0..POINTS {
                let dx = self.ox + self.p[i].x as f64 - self.x;
                let dy = self.oy + self.p[i].z as f64 - self.y;
                max_r = max_r.max((dx * dx + dy * dy).sqrt());
            }
            let reach = max_r + (dt as f64) * ((MOST_SPEED as f64) + 900.0) + 120.0;
            world.open_houses_near(self.x, self.y, reach, &mut houses);
        }
        let n = ((dt * SUBSTEPS).ceil() as i32).max(1).min(18);
        let h = dt / (n as f32);
        for k in 0..n {
            let left = (dt - h * ((k + 1) as f32)) as f64;
            self.substep(h, world, car, left, scratch, &houses);
        }
        let fast = self.speed();
        if fast < STILL {
            self.calm += dt;
        } else {
            self.calm = 0.0;
        }
        if self.calm > STILL_FOR || (self.age > TIRED && fast < STILL * 4.0) || self.age > LONGEST {
            self.awake = false;
            self.v = [Vec3::ZERO; POINTS];
        }
        self.follow();
    }

    fn substep(&mut self, h: f32, world: &World, car: Option<Bumper>, left: f64, near: &[Obstacle], houses: &[(usize, usize)]) {
        for i in 0..POINTS {
            let mut v = self.v[i];
            v.y -= GRAVITY * h;
            v = v * (1.0 - AIR * h);
            let fast = v.length();
            if fast > MOST_SPEED {
                v = v * (MOST_SPEED / fast);
            }
            self.v[i] = v;
            self.was[i] = self.p[i];
            self.p[i] = self.p[i] + v * h;
        }
        for _r in 0..ROUNDS {
            self.hold();
        }
        let mut down = [false; POINTS];
        let mut bounce = [0.0f32; POINTS];
        let mut floors = [0.0f32; POINTS];
        for i in 0..POINTS {
            if let Some(c) = car {
                self.off_the_car(i, h, &c, left);
            }
            self.off_the_walls(i, world, near, houses);
            let r = RADIUS[i] * self.size;
            let floor = self.ground_with(world, houses, self.p[i]) + r;
            floors[i] = floor;
            if self.p[i].y < floor {
                let deep = floor - self.p[i].y;
                self.p[i].y = floor;
                down[i] = true;
                if self.v[i].y < -90.0 {
                    bounce[i] = -self.v[i].y * BOUNCE;
                }
                // friction: as much of the slide as the push from below allows
                let sx = self.p[i].x - self.was[i].x;
                let sz = self.p[i].z - self.was[i].z;
                let slide = (sx * sx + sz * sz).sqrt();
                if slide > 1.0e-6 {
                    let keep = 1.0 - (FRICTION * deep / slide).min(1.0);
                    self.p[i].x = self.was[i].x + sx * keep;
                    self.p[i].z = self.was[i].z + sz * keep;
                }
            }
        }
        // what the contacts have pulled apart goes together again, but not into the ground
        for _r in 0..2 {
            self.hold();
        }
        let mut mean = Vec3::ZERO;
        for i in 0..POINTS {
            if down[i] {
                self.p[i].y = self.p[i].y.max(floors[i]);
            }
            let mut v = (self.p[i] - self.was[i]) * (1.0 / h);
            if down[i] {
                v = v * (1.0 - LYING * h);
                v.y = v.y.min(0.0).max(-20.0) + bounce[i];
            }
            self.v[i] = v;
            mean = mean + v * (1.0 / (POINTS as f32));
        }
        for i in 0..POINTS {
            let own = self.v[i] - mean;
            let fast = own.length();
            let keep = if fast > LOOSE { LOOSE / fast } else { 1.0 - LIMP * h };
            self.v[i] = mean + own * keep;
        }
    }

    // One round over the sticks and the joints that bend one way only.
    fn hold(&mut self) {
        for k in 0..self.sticks.len() {
            let s = self.sticks[k];
            let d = self.p[s.b] - self.p[s.a];
            let l = d.length();
            if l < 1.0e-4 || (s.kind == LEAST && l >= s.len) || (s.kind == MOST && l <= s.len) {
                continue;
            }
            let c = (l - s.len) / l * s.hold / (EASE[s.a] + EASE[s.b]);
            self.p[s.a] = self.p[s.a] + d * (c * EASE[s.a]);
            self.p[s.b] = self.p[s.b] - d * (c * EASE[s.b]);
        }
        let side = (self.p[HIP_L] - self.p[HIP_R]).normalized();
        let up = (self.p[SH_L] + self.p[SH_R] - self.p[HIP_L] - self.p[HIP_R]).normalized();
        let front = side.cross(up);
        for s in 0..2 {
            let (hip, knee, ankle) = (HIP_L + s, KN_L + s, AN_L + s);
            // a knee bends forwards
            let ahead = (self.p[ankle] - self.p[hip]).cross(side).normalized();
            let k = (self.p[knee] - self.p[hip]).dot(ahead).max(-2.0 * TURN_BACK);
            if k < 0.0 {
                self.p[knee] = self.p[knee] - ahead * (k * 0.5);
                self.p[hip] = self.p[hip] + ahead * (k * 0.2);
                self.p[ankle] = self.p[ankle] + ahead * (k * 0.3);
            }
            // and a thigh does not go far back
            let thigh = self.p[knee] - self.p[hip];
            let over = (thigh.dot(front) + thigh.length() * 0.35).max(-2.0 * TURN_BACK);
            if over < 0.0 {
                self.p[knee] = self.p[knee] - front * (over * 0.4);
                self.p[hip] = self.p[hip] + front * (over * 0.2);
            }
        }
    }

    // Moves point i by `push`; it leaves along it no faster than `most` in this substep.
    fn shove(&mut self, i: usize, push: Vec3, most: f32) {
        let l = push.length();
        if l < 1.0e-9 {
            return;
        }
        let n = push * (1.0 / l);
        self.p[i] = self.p[i] + push;
        let gone = (self.p[i] - self.was[i]).dot(n);
        if gone > most {
            self.was[i] = self.was[i] + n * (gone - most);
        }
    }

    fn off_the_car(&mut self, i: usize, h: f32, c: &Bumper, left: f64) {
        // where the car was at the end of this substep
        let cx = c.x - c.fx * c.speed * left;
        let cy = c.y - c.fy * c.speed * left;
        let dx = self.ox + self.p[i].x as f64 - cx;
        let dy = self.oy + self.p[i].z as f64 - cy;
        let along = (dx * c.fx + dy * c.fy) as f32;
        let side = (-dx * c.fy + dy * c.fx) as f32;
        let r = RADIUS[i] * self.size;
        let hl = HALF_LENGTH as f32 + r;
        let hw = HALF_WIDTH as f32 + r;
        if along.abs() >= hl || side.abs() >= hw {
            return;
        }
        let high = (self.oz - c.z) as f32 + self.p[i].y;
        let top = r + if along > -52.0 && along < 30.0 { CABIN } else { BONNET };
        if high < CAR_CLEAR || high >= top {
            return;
        }
        let fx = c.fx as f32;
        let fy = c.fy as f32;
        let speed = c.speed as f32;
        let over = top - high;
        let end = hl - along.abs();
        let flank = hw - side.abs();
        let under = high - CAR_CLEAR;
        if under < over && under < end && under < flank {
            self.shove(i, Vec3::new(0.0, -under, 0.0), 0.0); // it goes over this part
        } else if over < end && over < flank {
            self.shove(i, Vec3::new(0.0, over, 0.0), 0.0);
            // the paint drags it along
            let pull = 2.0 * h;
            let gone = self.p[i] - self.was[i];
            self.p[i].x += (fx * speed * h - gone.x) * pull;
            self.p[i].z += (fy * speed * h - gone.z) * pull;
        } else if end < flank {
            let way = if along > 0.0 { 1.0 } else { -1.0 };
            self.shove(i, Vec3::new(fx * way * end, 0.0, fy * way * end), (speed * way).max(0.0) * h);
        } else {
            let way = if side > 0.0 { 1.0 } else { -1.0 };
            self.shove(i, Vec3::new(-fy * way * flank, 0.0, fx * way * flank), 60.0 * h);
        }
    }

    fn off_the_walls(&mut self, i: usize, world: &World, near: &[Obstacle], houses: &[(usize, usize)]) {
        if near.is_empty() && houses.is_empty() {
            return;
        }
        let r = (RADIUS[i] * self.size) as f64;
        let x0 = self.ox + self.p[i].x as f64;
        let y0 = self.oy + self.p[i].z as f64;
        let z = self.oz + self.p[i].y as f64;
        let mut x = x0;
        let mut y = y0;
        for k in 0..near.len() {
            if near[k].blocks_at(z) {
                near[k].push_out(&mut x, &mut y, r);
            }
        }
        if !houses.is_empty() {
            world.push_house_list(houses, &mut x, &mut y, r, z - r);
        }
        if x != x0 || y != y0 {
            self.shove(i, Vec3::new((x - x0) as f32, 0.0, (y - y0) as f32), 0.0);
        }
    }

    // ---- the bones ----------------------------------------------------------------------------------------------------------

    // Turns bone `b` so that what pointed along `from` at the start points along `to`: from where it was the last time, drawn a
    // little to its parent's twist, so that a limb neither flips nor winds itself up.
    fn aim(&mut self, b: usize, parent: Quat, from: Vec3, to: Vec3) {
        let mine = swing(self.turn[b].rotate(from), to).mul(self.turn[b]);
        let theirs = swing(parent.rotate(from), to).mul(parent);
        let q = mine.nlerp(theirs, 0.12);
        self.turn[b] = swing(q.rotate(from), to).mul(q).normalized();
    }

    // Lays the bones along the points.
    fn follow(&mut self) {
        let p = self.p;
        let o = self.start;
        let hips = (p[HIP_L] + p[HIP_R]) * 0.5;
        let hips0 = (o[HIP_L] + o[HIP_R]) * 0.5;
        let neck = (p[SH_L] + p[SH_R]) * 0.5;
        let neck0 = (o[SH_L] + o[SH_R]) * 0.5;
        let low = frame(p[HIP_L] - p[HIP_R], neck - hips).mul(frame(o[HIP_L] - o[HIP_R], neck0 - hips0).conjugate()).normalized();
        let high = frame(p[SH_L] - p[SH_R], neck - hips).mul(frame(o[SH_L] - o[SH_R], neck0 - hips0).conjugate()).normalized();
        let mut j = [Vec3::ZERO; BONES]; // where each bone's root is now
        let mut j0 = [Vec3::ZERO; BONES];
        for b in 0..BONES {
            j0[b] = at(&self.first[b]);
        }
        // the trunk: it twists between the hips and the shoulders
        self.turn[0] = low;
        self.turn[1] = low.nlerp(high, 0.33);
        self.turn[2] = low.nlerp(high, 0.67);
        self.turn[3] = high;
        j[0] = hips + low.rotate(j0[0] - hips0);
        j[1] = j[0] + self.turn[0].rotate(j0[1] - j0[0]);
        j[2] = j[1] + self.turn[1].rotate(j0[2] - j0[1]);
        j[3] = neck + high.rotate(j0[3] - neck0);
        // neck and head
        j[4] = j[3] + high.rotate(j0[4] - j0[3]);
        self.aim(5, high, o[HEAD] - j0[4], p[HEAD] - j[4]);
        self.turn[4] = high.nlerp(self.turn[5], 0.5);
        j[5] = p[HEAD] + self.turn[5].rotate(j0[5] - o[HEAD]);
        for s in 0..2 {
            // the shoulder blade goes with the chest, the hand with the forearm, the toes with the foot
            let arm = 7 + 4 * s;
            self.turn[arm - 1] = high;
            j[arm - 1] = p[SH_L + s] + high.rotate(j0[arm - 1] - o[SH_L + s]);
            self.aim(arm, high, o[EL_L + s] - o[SH_L + s], p[EL_L + s] - p[SH_L + s]);
            let t = self.turn[arm];
            self.aim(arm + 1, t, o[HA_L + s] - o[EL_L + s], p[HA_L + s] - p[EL_L + s]);
            self.turn[arm + 2] = self.turn[arm + 1];
            j[arm] = p[SH_L + s];
            j[arm + 1] = p[EL_L + s];
            j[arm + 2] = p[HA_L + s];
            let leg = 14 + 4 * s;
            self.aim(leg, low, o[KN_L + s] - o[HIP_L + s], p[KN_L + s] - p[HIP_L + s]);
            let t = self.turn[leg];
            self.aim(leg + 1, t, o[AN_L + s] - o[KN_L + s], p[AN_L + s] - p[KN_L + s]);
            let t = self.turn[leg + 1];
            self.aim(leg + 2, t, o[TO_L + s] - o[AN_L + s], p[TO_L + s] - p[AN_L + s]);
            self.turn[leg + 3] = self.turn[leg + 2];
            j[leg] = p[HIP_L + s];
            j[leg + 1] = p[KN_L + s];
            j[leg + 2] = p[AN_L + s];
            j[leg + 3] = p[TO_L + s];
        }
        self.x = self.ox + hips.x as f64;
        self.y = self.oy + hips.z as f64;
        self.z = self.oz + hips.y as f64;
        self.bones.clear();
        for b in 0..BONES {
            let q = self.turn[b];
            let m = &self.first[b];
            self.bones.push(from_columns(q.rotate(column(m, 0)), q.rotate(column(m, 1)), q.rotate(column(m, 2)), j[b] - hips));
        }
    }

    // ---- getting up -----------------------------------------------------------------------------------------------------------

    // The way it would face if it were set on its feet from how it lies: (x, y), not a unit vector.
    pub fn facing(&self) -> (f64, f64) {
        let up = self.p[SH_L] + self.p[SH_R] - self.p[HIP_L] - self.p[HIP_R];
        let front = (self.p[HIP_L] - self.p[HIP_R]).cross(up);
        let f = swing(up, Vec3::new(0.0, 1.0, 0.0)).rotate(front);
        (f.x as f64, f.z as f64)
    }

    // Begins to get up at (x, y, z), where its feet will be: from here on rise() moves the bones, and the points are done with.
    pub fn begin_rise(&mut self, x: f64, y: f64, z: f64) {
        let off = Vec3::new((self.x - x) as f32, (self.z - z) as f32, (self.y - y) as f32);
        self.first.clear();
        for b in 0..self.bones.len() {
            let m = self.bones[b];
            let t = at(&m) + off;
            self.first.push(from_columns(column(&m, 0), column(&m, 1), column(&m, 2), t));
        }
        self.x = x;
        self.y = y;
        self.z = z;
        self.awake = false;
        self.rising = true;
    }

    // `u` (0..1) of the way from how it lay to `goal`, the bones of the figure it will be (about its feet).
    pub fn rise(&mut self, u: f32, goal: &[Mat4]) {
        if !self.rising || goal.len() < BONES || self.first.len() < BONES {
            return;
        }
        blend(&self.first, goal, smooth(u), &mut self.bones);
    }
}

// The bones `w` (0..1) of the way from `from` to `to` (both about one point), in `out`. Bone by bone from the hips, each turning on
// its parent's end, so that nothing shrinks on the way.
pub fn blend(from: &[Mat4], to: &[Mat4], w: f32, out: &mut Vec<Mat4>) {
    out.clear();
    if from.len() < BONES || to.len() < BONES {
        return;
    }
    for b in 0..BONES {
        let (qa, ka) = split(&from[b]);
        let (qb, kb) = split(&to[b]);
        let q = qa.slerp(qb, w);
        let mut c = [Vec3::ZERO; 3];
        for k in 0..3 {
            c[k] = q.rotate(ka[k].lerp(kb[k], w));
        }
        let mut t = at(&from[b]).lerp(at(&to[b]), w);
        if b > 0 {
            let up = PARENTS[b].max(0) as usize;
            let rest = Vec3::new(REST_POS[b * 3], REST_POS[b * 3 + 1], REST_POS[b * 3 + 2]);
            let ea = at(&from[b]) - from[up].transform_point(rest);
            let eb = at(&to[b]) - to[up].transform_point(rest);
            t = out[up].transform_point(rest) + ea.lerp(eb, w);
        }
        out.push(from_columns(c[0], c[1], c[2], t));
    }
}
