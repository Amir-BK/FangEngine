// lying - the figure flat on the ground (docs/design/arms.md, "Lying down"): the way down and up, the crawl, the room it needs, how it lies on a
// slope, and its pose. The pose is made here from the skeleton, like the one in a boat (no recorded clip): a path from standing over the knees
// to the belly, the ankles and wrists put where they belong, so that nothing comes under the ground on the way. Whether it may lie, and what
// gets it up: survive_lying.rs.
//
// Model space as in motion.rs (+Y up, +Z forward, +X left, metres). The figure's place is the middle of its length.

use fang::anim::Pose;
use fang::math::{atan2, cos, sin, Quat, Vec3, PI, TWO_PI};
use survival::weapon;

use crate::character::Character;
use crate::obstacle::Obstacle;
use crate::rig::{self, Held};
use crate::rigdata;
use crate::survive_held::{self, shoulders, Reach, PALM};
use crate::world::World;

pub const DOWN: f32 = 0.7; // seconds to lie down
pub const UP: f32 = 0.9; // and to get up
const LIMP: f32 = 0.4; // and until the hands of one who dies lie on the ground
pub const CHEST_UP: f64 = 11.0; // lying, the chest (where shots count from, and what is seen) is so high over the ground
pub const EYE_UP: f64 = 14.0; // and the eye
pub const HALF: f64 = 28.0; // so far ahead of its place and behind it the figure must be free of walls
const THICK: f64 = 8.0; // and so far round that line
pub const STEEP: f32 = 0.70; // no lying on ground steeper than this (rise over run; 35 degrees)
const CRAWL: f32 = 24.0; // game units a second ahead,
const CRAWL_ASIDE: f32 = 16.0; // and aside or back
const CRAWL_ACCEL: f32 = 90.0;
const STOP: f32 = 500.0; // and what is left of a run goes so fast as one throws oneself down
const TURN: f32 = 3.0; // radians a second the body comes round
const STRIDE: f32 = 30.0; // game units to a cycle of the crawl
const SLOPE_AT: f64 = 22.0; // the ground is felt for so far ahead and behind,
const SLOPE_SIDE: f64 = 10.0; // and to the sides

// Where the wrists of empty hands lie, right and left.
const EMPTY: (Vec3, Vec3) = (Vec3 { x: -0.07, y: 0.045, z: 0.80 }, Vec3 { x: 0.08, y: 0.045, z: 0.79 });

// What the hands of a lying figure hold.
pub const NOTHING: u8 = 0;
pub const LONG: u8 = 1; // a long gun, both hands before the face
pub const PISTOL: u8 = 2;
pub const HAFT: u8 = 3; // a bat or a blade, lying along the ground

pub fn kind(w: u8) -> u8 {
    if w == weapon::FISTS {
        NOTHING
    } else if !weapon::def(w).gun {
        HAFT
    } else if w == weapon::PISTOL || w == weapon::REVOLVER {
        PISTOL
    } else {
        LONG
    }
}

#[derive(Clone, Copy)]
pub struct LieGrip {
    pub kind: u8,
    pub aside: f32,  // where the view is from where the body lies, radians, left positive
    pub rise: f32,   // and up
    pub reload: f32, // how far a reload has come, 0..1; below 0: none
    pub shot: f32,   // seconds since the last shot
    pub dead: bool,
}

// What a figure carries about for this.
#[derive(Clone, Copy)]
pub struct Lie {
    pub down: bool,     // lie down, or get up (Character::prone says how far it is)
    pub grip: LieGrip,  // as the fight last said
    aside: f32,         // the hands on their way there
    rise: f32,
    pub tip: f32,       // how the ground under it leans, ahead down positive
    roll: f32,          // left side up positive
    lift: f32,          // game units its place is above the ground under its middle
    pub head_rise: f64, // game units the ground under its head is above that under its middle, not below 0
    phase: f32,         // of the crawl, cycles
    limp: f32,          // 0 alive .. 1 the hands have let go
    moving: f32,        // 0 lying still .. 1 crawling
}

impl Lie {
    pub fn new() -> Lie {
        let grip = LieGrip { kind: NOTHING, aside: 0.0, rise: 0.0, reload: -1.0, shot: 100.0, dead: false };
        Lie { down: false, grip: grip, aside: 0.0, rise: 0.0, tip: 0.0, roll: 0.0, lift: 0.0, head_rise: 0.0, phase: 0.0, moving: 0.0, limp: 0.0 }
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.max(0.0).min(1.0);
    t * t * (3.0 - 2.0 * t)
}

fn wrap(a: f32) -> f32 {
    let mut a = a;
    while a > PI {
        a -= TWO_PI;
    }
    while a < -PI {
        a += TWO_PI;
    }
    a
}

fn towards(v: f32, goal: f32, step: f32) -> f32 {
    if v < goal { (v + step).min(goal) } else { (v - step).max(goal) }
}

// The ground's lean at (x, y) for somebody lying along `yaw` with its place at height z: (ahead up, left up) as rise over run, and the heights
// ahead and behind.
fn ground_lean(world: &World, x: f64, y: f64, z: f64, yaw: f32) -> (f32, f32, f64, f64) {
    let (fx, fy) = (-(sin(yaw) as f64), -(cos(yaw) as f64));
    let (lx, ly) = (-(cos(yaw) as f64), sin(yaw) as f64);
    let front = world.stand(x + fx * SLOPE_AT, y + fy * SLOPE_AT, z);
    let back = world.stand(x - fx * SLOPE_AT, y - fy * SLOPE_AT, z);
    let left = world.stand(x + lx * SLOPE_SIDE, y + ly * SLOPE_SIDE, z);
    let right = world.stand(x - lx * SLOPE_SIDE, y - ly * SLOPE_SIDE, z);
    (((front - back) / (2.0 * SLOPE_AT)) as f32, ((left - right) / (2.0 * SLOPE_SIDE)) as f32, front, back)
}

// Is the ground at (x, y) too steep to lie on along `yaw`?
pub fn too_steep(world: &World, x: f64, y: f64, z: f64, yaw: f32) -> bool {
    let (ahead, aside, _, _) = ground_lean(world, x, y, z, yaw);
    ahead.abs() > STEEP || aside.abs() > STEEP
}

// Where the body of somebody lying at (x, y) along `yaw` would be pushed to by the walls and things about, or None if it is free.
fn pushed(world: &World, x: f64, y: f64, z: f64, yaw: f32, scratch: &mut Vec<Obstacle>) -> Option<(f64, f64)> {
    let (fx, fy) = (-(sin(yaw) as f64), -(cos(yaw) as f64));
    let (mut mx, mut my) = (x, y);
    let mut hit = false;
    for d in [HALF - THICK, 0.5 * HALF, THICK - HALF, -0.5 * HALF] {
        let (mut px, mut py) = (mx + fx * d, my + fy * d);
        let (ax, ay) = (px, py);
        world.collide_circle(&mut px, &mut py, THICK, z, scratch);
        if (px - ax).abs() + (py - ay).abs() > 0.5 {
            hit = true;
            mx += px - ax;
            my += py - ay;
        }
    }
    // (a thin wall between the middle and an end)
    for way in [1.0f64, -1.0] {
        let end = [x + fx * HALF * way, y + fy * HALF * way, z + 8.0];
        if world.sight_blocked([x, y, z + 8.0], end, scratch).is_some() {
            hit = true;
        }
    }
    if hit { Some((mx, my)) } else { None }
}

// Has somebody at (x, y) room to lie along `yaw`?
pub fn room(world: &World, x: f64, y: f64, z: f64, yaw: f32, scratch: &mut Vec<Obstacle>) -> bool {
    !world.collide || pushed(world, x, y, z, yaw, scratch).is_none()
}

impl Character {
    // 0 standing .. 1 flat, eased
    pub fn lain(&self) -> f32 {
        smooth(self.prone)
    }

    // A height in the world (not over the feet) that is `standing` while the figure is up, and `lying` over the ground under its head when
    // it lies.
    pub fn lowered(&self, standing: f64, lying: f64) -> f64 {
        if self.prone <= 0.0 {
            return standing;
        }
        standing + (self.z + lying + self.lie.head_rise - standing) * (self.lain() as f64)
    }

    // At once on its feet (a car, a ladder, a wardrobe, a new life).
    pub fn stand_up_now(&mut self) {
        if self.prone > 0.0 {
            self.held = None;
        }
        self.prone = 0.0;
        self.lie = Lie::new();
    }

    // Once a frame with animate(): the way down and up, and the crawl's own time.
    pub(crate) fn lie_advance(&mut self, dt: f32) {
        let l = self.lie;
        if !l.down && self.prone <= 0.0 {
            return;
        }
        // (who dies on the way down or up falls flat)
        let down = l.down || l.grip.dead;
        self.prone = towards(self.prone, if down { 1.0 } else { 0.0 }, dt / if down { DOWN } else { UP });
        self.lie.limp = towards(l.limp, if l.grip.dead { 1.0 } else { 0.0 }, dt / LIMP);
        self.lie.moving = towards(l.moving, if self.speed > 2.0 { 1.0 } else { 0.0 }, dt / 0.3);
        self.lie.phase = l.phase + self.speed * dt / STRIDE;
        if self.lie.phase > 1.0 {
            self.lie.phase -= 1.0;
        }
        // looking far round behind, the hands give it up and point ahead again (continuous all the way round)
        let keep = ((2.6 - l.grip.aside.abs()) / 0.6).max(0.0).min(1.0);
        let aside = l.grip.aside.max(-0.5).min(0.5) * keep;
        let rise = l.grip.rise.max(-0.14).min(0.55);
        let k = (10.0 * dt).min(1.0);
        self.lie.aside = l.aside + (aside - l.aside) * k;
        self.lie.rise = l.rise + (rise - l.rise) * k;
        if self.prone <= 0.0 && !self.lie.down {
            self.held = None;
            self.lie = Lie::new();
        }
    }

    // For the sound of it (Character::stride): the crawl's time, while it crawls.
    pub(crate) fn crawl_stride(&self) -> Option<f32> {
        if self.speed > 2.0 { Some(self.lie.phase) } else { None }
    }

    // Where the hands of a lying figure point a gun, model space.
    pub fn lie_ahead(&self) -> Vec3 {
        let (aside, rise) = (self.lie.aside, self.lie.rise);
        Vec3::new(sin(aside) * cos(rise), sin(rise), cos(aside) * cos(rise))
    }

    // step() for a figure that lies, or is on the way: `face` is where it looks while it aims (it comes round to that), else it comes round
    // to where it crawls; `back`: the back key, which crawls backwards without turning round.
    pub fn crawl(&mut self, dt: f32, dir: Option<(f32, f32)>, face: Option<f32>, back: bool) {
        let flat = self.prone >= 1.0 && self.lie.down;
        let dir = if flat { dir } else { None };
        let mut target = 0.0f32;
        if flat {
            let heading = match (face, dir) {
                (Some(f), _) => Some(f),
                (None, Some((dx, dy))) => Some(if back { atan2(dx, dy) } else { atan2(-dx, -dy) }),
                (None, None) => None,
            };
            if let Some(h) = heading {
                let step = TURN * dt;
                self.yaw = wrap(self.yaw + (wrap(h - self.yaw) * (14.0 * dt).min(1.0)).max(-step).min(step));
            }
        }
        if let Some((dx, dy)) = dir {
            self.aside = wrap(atan2(-dx, -dy) - self.yaw);
            target = if cos(self.aside) > 0.7 { CRAWL } else { CRAWL_ASIDE };
        }
        self.speed = towards(self.speed, target, dt * if target > self.speed { CRAWL_ACCEL } else if flat { CRAWL_ACCEL * 3.0 } else { STOP });
        if self.speed <= 0.0 {
            self.aside = 0.0;
        }
        let d = (self.speed * dt) as f64;
        self.x -= (sin(self.yaw + self.aside) as f64) * d;
        self.y -= (cos(self.yaw + self.aside) as f64) * d;
        self.legs = 0.0;
        self.back = false;
    }

    // After the move: neither head nor feet go into a wall, and nobody crawls onto a slope too steep to lie on. The body is pushed out, or
    // else neither moves nor turns (ox, oy, yaw: where it was).
    pub fn lie_clear(&mut self, ox: f64, oy: f64, yaw: f32, world: &World, scratch: &mut Vec<Obstacle>) {
        if self.prone < 1.0 || !world.collide {
            return;
        }
        let mut stuck = false;
        if let Some((x, y)) = pushed(world, self.x, self.y, self.z, self.yaw, scratch) {
            self.x = x;
            self.y = y;
            stuck = pushed(world, x, y, self.z, self.yaw, scratch).is_some();
        }
        let steep = too_steep(world, self.x, self.y, self.z, self.yaw) && !too_steep(world, ox, oy, self.z, yaw);
        if steep || stuck {
            self.x = ox;
            self.y = oy;
            self.yaw = yaw;
            self.speed = 0.0;
        }
    }

    // Once a frame, after ground(): how the ground under it lies.
    pub(crate) fn lie_settle(&mut self, world: &World, dt: f32) {
        let (ahead, aside, front, back) = ground_lean(world, self.x, self.y, self.z, self.yaw);
        let most = 0.62;
        let tip = -atan2(ahead, 1.0).max(-most).min(most);
        let roll = atan2(aside, 1.0).max(-most).min(most);
        let lift = ((0.5 * (front + back) - self.z).max(0.0).min(12.0)) as f32;
        let k = if self.lie.moving > 0.0 || self.prone >= 1.0 { (10.0 * dt).min(1.0) } else { 1.0 };
        self.lie.tip += (tip - self.lie.tip) * k;
        self.lie.roll += (roll - self.lie.roll) * k;
        self.lie.lift += (lift - self.lie.lift) * k;
        self.lie.head_rise = (self.lie.lift as f64 - (self.lie.tip as f64) * 0.8 * SLOPE_AT).max(0.0);
    }

    // The tipping of the model to the slope, and how far up in model metres its origin goes: (tip, roll, up).
    pub(crate) fn lie_tip(&self) -> (f32, f32, f32) {
        let w = self.lain();
        (self.lie.tip * w, self.lie.roll * w, self.lie.lift * w / self.units_per_metre())
    }

    // `from`, on its way into the pose of one who lies (all of it from a quarter of the way down).
    pub(crate) fn lie_blend(&self, from: &Pose, held: Option<Held>) -> (Pose, Option<Held>) {
        let (p, haft) = self.lying_pose();
        let w = smooth(self.prone / 0.3);
        if w >= 1.0 {
            return (p, haft);
        }
        let mut out = Pose::new(rigdata::BONES);
        Pose::blend(from, &p, w, &mut out);
        // turning joint by joint between the two would take the feet under the ground: ankles and toes go the straight way
        let skel = &self.skel;
        for leg in [[14, 15, 16], [18, 19, 20]] {
            let foot = |q: &Pose| {
                let at = survive_held::bone_frame(skel, q, leg[2]);
                (at.0, at.1.rotate(Vec3::new(0.0, 1.0, 0.0)))
            };
            let ((a, along), (b, then)) = (foot(from), foot(&p));
            let knee = survive_held::bone_frame(skel, &out, leg[1]).0;
            let hip = survive_held::bone_frame(skel, &out, leg[0]).0;
            let ankle = a.lerp(b, w);
            let pole = knee - (hip + ankle) * 0.5 + Vec3::new(0.0, 0.0, 0.02);
            let toes = (along.lerp(then, w) + Vec3::new(0.0, 0.0, 0.02)).normalized();
            survive_held::pose_leg(skel, &mut out, leg, ankle, toes, pole);
        }
        (out, if w > 0.5 { haft } else { held })
    }

    fn lying_pose(&self) -> (Pose, Option<Held>) {
        let skel = &self.skel;
        let mut p = Pose::new(rigdata::BONES);
        for i in 0..rigdata::BONES {
            p.rot[i] = skel.rest_rot[i];
        }
        let u = self.prone;
        let l = self.lie;
        let grip = l.grip;
        let kind = grip.kind;
        let limp = smooth(l.limp);
        // the way down: standing (0), on the knees (0.45), on the hands (0.72), flat (1)
        let at = |k: [f32; 4]| -> f32 {
            const T: [f32; 4] = [0.0, 0.45, 0.72, 1.0];
            let mut i = 0;
            while i < 2 && u > T[i + 1] {
                i += 1;
            }
            let t = ((u - T[i]) / (T[i + 1] - T[i])).max(0.0).min(1.0);
            // (half eased: it does not stop at each of the four)
            k[i] + (k[i + 1] - k[i]) * 0.5 * (t + smooth(t))
        };
        let flat = smooth((u - 0.45) / 0.55);
        // the crawl: left elbow and right knee forward, then the other two
        let step = sin(l.phase * TWO_PI) * l.moving * flat;
        let pitch = at([0.04, 0.45, 1.0, 1.25]);
        let aim = if kind == LONG || kind == PISTOL { flat * (1.0 - limp) } else { 0.0 };
        let (aside, rise) = (l.aside * aim, l.rise * aim);
        p.root = Vec3::new(0.012 * step, at([0.91, 0.50, 0.31, 0.13]), at([-0.05, -0.10, -0.04, 0.0]));
        let x = Vec3::new(1.0, 0.0, 0.0);
        let y = Vec3::new(0.0, 1.0, 0.0);
        let z = Vec3::new(0.0, 0.0, 1.0);
        let about = |axis: Vec3, a: f32| Quat::from_axis_angle(axis, a);
        survive_held::turn(skel, &mut p, 0, about(x, pitch).mul(about(y, 0.05 * step)));
        // the chest comes up off the belly, more when the gun points up, and turns after it
        let arch = 0.09 * flat + 0.12 * rise;
        survive_held::turn(skel, &mut p, 2, about(x, -arch).mul(about(y, aside * 0.25)));
        survive_held::turn(skel, &mut p, 3, about(x, -arch).mul(about(y, aside * 0.25 - 0.07 * step)));
        // and the head stays up, looking ahead
        let down = pitch - 2.0 * arch;
        let nod = -0.5 * rise * (1.0 - limp) + 0.55 * limp;
        survive_held::turn(skel, &mut p, 4, about(x, -0.55 * down + 0.4 * nod).mul(about(y, aside * 0.2)));
        survive_held::turn(skel, &mut p, 5, about(x, -0.4 * down + 0.6 * nod).mul(about(y, aside * 0.2)));

        // the legs
        for k in 0..2 {
            let side = if k == 0 { 1.0 } else { -1.0 };
            let bones = if k == 0 { [14, 15, 16] } else { [18, 19, 20] };
            let drawn = (-step * side).max(0.0); // this knee drawn up to the side
            let ankle = Vec3::new(side * (at([0.095, 0.11, 0.13, 0.16]) + 0.12 * drawn), at([0.104, 0.12, 0.11, 0.08]), at([-0.03, -0.36, -0.56, -0.81]) + 0.30 * drawn);
            // the toes come round from ahead to behind by the side, never down through the ground; flat, the feet lie turned out
            let out = at([0.0, 1.3, 2.0, 2.3]);
            let toes = Vec3::new(side * sin(out), at([-0.52, -0.3, -0.2, -0.05]), cos(out)).normalized();
            let knee = Vec3::new(side * at([0.05, 0.1, 0.2, 0.5]), at([0.0, -0.2, -0.6, -1.0]), at([1.0, 1.0, 0.8, 0.1])).normalized();
            let pole = above(skel, &p, bones, ankle, knee, Vec3::new(side, 0.3, 0.0), 0.06);
            survive_held::pose_leg(skel, &mut p, bones, ankle, toes, pole);
        }

        // the wrists, where they are when flat, and where the hands are on the way there from hanging
        let kick = 0.035 * (1.0 - (grip.shot * 6.0).max(0.0).min(1.0));
        let fetch = if grip.reload >= 0.0 { sin(grip.reload.max(0.0).min(1.0) * PI) * (1.0 - limp) } else { 0.0 };
        let (mut right, mut left) = match kind {
            LONG => (Vec3::new(-0.07, 0.215, 0.68 - kick), Vec3::new(-0.025, 0.19, 0.88 - kick)),
            PISTOL => (Vec3::new(-0.04, 0.165, 0.95 - kick), Vec3::new(0.035, 0.15, 0.93 - kick)),
            HAFT => (Vec3::new(-0.20, 0.048, 0.78), Vec3::new(0.08, 0.045, 0.80)),
            _ => EMPTY,
        };
        right = right.lerp(EMPTY.0, limp);
        left = left.lerp(EMPTY.1, limp);
        if fetch > 0.0 {
            left = left.lerp(right + Vec3::new(0.07, -0.03, 0.02), fetch);
        }
        // the hands on the gun go where it points; holding one, the elbows only shift as one crawls
        let gun = kind == LONG || kind == PISTOL;
        let reach = if gun { 0.035 } else { 0.13 };
        left.z += reach * step;
        right.z -= reach * step;
        if !gun {
            left.y += 0.035 * step.max(0.0);
            right.y += 0.035 * (-step).max(0.0);
        }
        let middle = shoulders(skel, &p);
        let turned = about(y, aside).mul(about(x, -rise));
        if gun {
            let pivot = Vec3::new(0.0, middle.y, middle.z);
            right = pivot + turned.rotate(right - pivot);
            left = pivot + turned.rotate(left - pivot);
        }
        let ahead = turned.rotate(z);
        let hands = smooth((u - 0.2) / 0.75);
        for k in 0..2 {
            let side = if k == 0 { 1.0 } else { -1.0 };
            let bones = if k == 0 { [7, 8, 9] } else { [11, 12, 13] };
            let flat_at = if k == 0 { left } else { right };
            let hang = middle + Vec3::new(side * 0.22, -0.50, 0.12);
            let ready = middle + Vec3::new(side * 0.08, -0.30, 0.28);
            let from = if kind == NOTHING { hang } else { ready };
            let mut wrist = from.lerp(flat_at, hands);
            wrist.y = wrist.y.max(0.04);
            // never quite to the arm's whole length: near it the elbow would fly in with the first centimetre of give
            let shoulder = survive_held::bone_frame(skel, &p, bones[0]).0;
            let most = (skel.rest_pos[bones[1]].length() + skel.rest_pos[bones[2]].length()) * rig::STRETCH;
            let far = (wrist - shoulder).length();
            if far > most {
                wrist = shoulder + (wrist - shoulder) * (most / far);
            }
            let (hand, palm) = match kind {
                LONG | PISTOL => (ahead, Vec3::new(-side, 0.0, 0.0)),
                HAFT if k == 1 => (Vec3::new(0.25, -0.05, 1.0).normalized(), Vec3::new(1.0, 0.0, 0.0)),
                _ => open(side),
            };
            let (hand, palm) = (hand.lerp(open(side).0, limp).normalized(), palm.lerp(open(side).1, limp).normalized());
            let hand = Vec3::new(0.0, -1.0, 0.2).normalized().lerp(hand, hands).normalized();
            let palm = Vec3::new(-side, 0.0, 0.0).lerp(palm, hands).normalized();
            let wish = Vec3::new(side * 0.6, -1.0, -0.25).normalized();
            let pole = above(skel, &p, bones, wrist, wish, Vec3::new(side, 0.0, 0.0), 0.048);
            survive_held::arm(skel, &mut p, bones, Vec3::ZERO, Reach { grip: wrist + hand * PALM, hand: hand, pole: pole, palm: palm }, 1.0);
        }
        rig::neck_limit(skel, &mut p);
        let held = if kind == HAFT && !grip.dead {
            let haft = Vec3::new(0.12, 0.0, 1.0).normalized();
            Some(Held { haft: haft, top: y, rolls: [0.0; 2] })
        } else {
            None
        };
        (p, held)
    }
}

// A hand that holds nothing, flat on the ground: where it points, and its palm.
fn open(side: f32) -> (Vec3, Vec3) {
    (Vec3::new(-side * 0.35, -0.08, 1.0).normalized(), Vec3::new(0.0, -1.0, 0.0))
}

// Which way a knee or an elbow is to go (a Reach's pole) for a limb from where `bones` begins to `end`: towards `wish`, and if the joint
// would then be under `floor`, turned from there towards `out` as far as it takes.
fn above(skel: &fang::anim::Skeleton, pose: &Pose, bones: [usize; 3], end: Vec3, wish: Vec3, out: Vec3, floor: f32) -> Vec3 {
    let root = survive_held::bone_frame(skel, pose, bones[0]).0;
    let a = skel.rest_pos[bones[1]].length();
    let b = skel.rest_pos[bones[2]].length();
    let way = end - root;
    let d = way.length().max((a - b).max(b - a) + 0.01).min(a + b - 0.002);
    let u = way.normalized();
    let x = (a * a - b * b + d * d) / (2.0 * d);
    let h = (a * a - x * x).max(0.0).sqrt();
    let centre = root + u * x;
    let e = (wish - u * wish.dot(u)).normalized();
    let height = |v: Vec3| centre.y + h * v.y;
    if height(e) >= floor {
        return e;
    }
    // the way round the limb from `e` that leads up and out
    let mut o = u.cross(e);
    if o.dot(out) < 0.0 {
        o = -o;
    }
    let (mut before, mut was) = (e, height(e));
    for i in 1..33 {
        let turn = PI * (i as f32) / 32.0;
        let v = e * cos(turn) + o * sin(turn);
        let now = height(v);
        if now >= floor {
            let w = (floor - was) / (now - was).max(1.0e-6);
            return before.lerp(v, w).normalized();
        }
        before = v;
        was = now;
    }
    Vec3::new(out.x, 1.0, out.z).normalized()
}
