// motion - what the player's figure does on top of its gait: weight (lean, turning on the spot in steps, standing about), feet fitted to
// the ground, crouched walking from its own clips, blows and recoil with the whole body, flinching, falling dead, reaching for things.
// Only for drawing: nothing here is read by the rules, and nothing here is on without survival or the dressed figure (character.rs
// keeps its old path then). Owner: docs/design/motion-and-things.md, slice 2.
//
// Time moves on in Character::animate and settle; pose() only reads. An action begins at t = 0 with no weight, so that a weapon put in
// the hand before the action was known (survive_fight.rs, pose_hands) still fits the figure drawn after it. Blows and shots are the
// exception: the rules let them count in the step of the click, so they are read a step ahead (LEAD).
//
// Model space: +Y up, +Z forward, +X the figure's left, metres. A turn about +X leans forward, about +Y turns left, about +Z leans
// to the right.

use fang::anim::{Animator, Pose, Skeleton};
use fang::math::{atan2, cos, sin, Quat, Vec3, PI, TWO_PI};
use survival::item;
use survival::weapon;

use crate::character::{wrap_angle, Character};
use crate::people;
use crate::reach::{self, Reach};
use crate::rig::{self, Held};
use crate::rigdata;
use crate::strikes;
use crate::survive::{Event, EventKind, BY_ANOTHER, SHUT_BY_ANOTHER};
use crate::world::World;

pub(crate) const SPINE0: usize = 1;
pub(crate) const SPINE1: usize = 2;
pub(crate) const SPINE2: usize = 3;
pub(crate) const NECK: usize = 4;
pub(crate) const HEAD: usize = 5;
const SHOULDER_L: usize = 6;
const ARM_L: [usize; 3] = [7, 8, 9];
const SHOULDER_R: usize = 10;
const ARM_R: [usize; 3] = [11, 12, 13];
const LEGS: [[usize; 3]; 2] = [[14, 15, 16], [18, 19, 20]];

// How much of a clip laid over the gait each bone takes: the trunk and the arms, the legs none.
const UPPER: [f32; 14] = [0.0, 0.5, 0.85, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0];
// ... of a punch: less of the boxer's hunch, and the eyes stay on what is struck
const PUNCH: [f32; 14] = [0.0, 0.3, 0.45, 0.65, 0.2, 0.1, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0];
const EVERY: [f32; 22] = [1.0; 22];

const LEAD: f32 = 1.0 / 60.0; // a blow and a shot are read this far ahead
const CROUCH_SHARE: f32 = 0.84; // of the crouched clips in a full crouch: as they are, the figure all but kneels
const CROUCH_FORWARD: f32 = 0.16; // the crouched clips stand this far behind their place
const CROUCH_LIFT: f32 = 0.14; // the hips over where those clips have them, metres,
const CROUCH_GATHER: f32 = 0.25; // and the feet this much nearer under them
const STEP_SECONDS: f32 = 0.16; // one small step of the feet of a figure that turns where it stands
const STEP_LIFT: f32 = 0.07;
const FOOT_SLACK: f32 = 0.16; // how far a planted foot may be from where the clip has it before it steps, metres
const FOOT_TWIST: f32 = 0.6; // ... or how far turned, radians
const FOOT_FAR: f32 = 0.36; // never farther than this: it is dragged
const CONTACT: f32 = 0.118; // a clip's ankle lower than this is a foot that is down (model metres)
const HELD_MOST: f32 = 0.3; // a foot held where it came down lets go when the clip has gone this far from it
const CROUCH_SPEED: f32 = 0.5; // the crouched walk's planted feet, metres a second: they ease in and out, so the hold below does the rest
const GROUND_MOST: f32 = 0.5; // the most a foot is moved up or down to the ground, metres
const DEATH_RATE: f32 = 1.35; // the fall is played this much faster than it was made
const HURTS: usize = 2; // blows taken that are still felt at once

fn smooth(t: f32) -> f32 {
    let u = t.max(0.0).min(1.0);
    u * u * (3.0 - 2.0 * u)
}

// 0 to 1 in `up` seconds, held for `hold`, back to 0 in `down`.
fn pulse(t: f32, up: f32, hold: f32, down: f32) -> f32 {
    if t < up {
        smooth(t / up)
    } else if t < up + hold {
        1.0
    } else {
        1.0 - smooth((t - up - hold) / down)
    }
}

fn towards(v: f32, goal: f32, rate: f32) -> f32 {
    v + (goal - v) * rate.max(0.0).min(1.0)
}

fn about_x(a: f32) -> Quat {
    Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), a)
}
fn about_y(a: f32) -> Quat {
    Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), a)
}
pub(crate) fn about_z(a: f32) -> Quat {
    Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), a)
}

// What the hand that is not holding anything does.
#[derive(Clone, Copy, PartialEq)]
pub enum Gesture {
    None,
    Take,    // something lying somewhere
    Stow,    // something out of an open window: no place to reach to
    Work,    // a door, a cupboard
    Eat,     // food and drink
    Bandage, // and what else mends
}

#[derive(Clone, Copy)]
struct Foot {
    planted: bool,
    x: f64, // where it stands, the world's
    y: f64,
    yaw: f32,    // and which way it points: the figure's heading when it was put down
    step: f32,   // 0..1 of a step under way, below 0: none
    from_x: f64, // where that step began
    from_y: f64,
    from_yaw: f32,
    left: Vec3,   // what was still off when the figure walked away, model metres
    left_yaw: f32,
    w: f32,       // how much of that is left
    spent: bool,  // it let go while still down: not to be held again before it has been lifted
    ground: f32,  // the ground under it above the figure's feet, model metres, eased
    slope: f32,   // ground pitch along the foot (radians, toe up positive)
}

const FOOT: Foot = Foot { planted: false, x: 0.0, y: 0.0, yaw: 0.0, step: -1.0, from_x: 0.0, from_y: 0.0, from_yaw: 0.0, left: Vec3::ZERO, left_yaw: 0.0, w: 0.0, spent: false, ground: 0.0, slope: 0.0 };

#[derive(Clone, Copy)]
struct Hurt {
    t: f32,
    from: Vec3, // towards who did it, model space, level
    force: f32, // 0..1; 0: none
}

const NO_HURT: Hurt = Hurt { t: 10.0, from: Vec3::ZERO, force: 0.0 };

pub struct Motion {
    pub survival: bool, // survival is on: the rest comes with it (the dressed figure alone moves with weight)
    crouched: Animator,
    carried: Pose,  // the gait's pose when its clip changed in the middle of a change,
    carry: f32,     // and how much of it is still seen
    time: f32,
    speed: f32,     // of the step before
    heading: f32,   // of the step before
    pub lean: f32,  // forward, radians
    pub roll: f32,  // into a turn, to the right
    exert: f32,     // 0 rested .. 1 just sprinted
    rolls: [f32; 2], // of the palms, as the step before was drawn (rig.rs)
    calm: f32,      // 0 busy .. 1 standing about
    still: f32,     // seconds of that
    feet: [Foot; 2],
    lag: f32,       // the hips come after a stair's sudden step, model metres
    height: f64,    // the figure's feet the step before
    settled: bool,  // settle() has run since the figure was placed
    blow: u8,       // weapon::*
    swung: f32,
    swings: u32,
    shot: f32,
    shot_force: f32,
    hurts: [Hurt; HURTS],
    wince: f32,
    gesture: Gesture,
    gesture_t: f32,
    goal: [f64; 3], // where the gesture reaches, game units
    at: [f64; 3],   // the same, eased
    pub dead: bool,
    dead_t: f32,
    pub fall_yaw: f32,   // turned so as to fall where there is room
    fall_tilt: f32,  // the ground along the body
    fall_looked: bool,
    pub health: f32,     // 0..1 for subtle injured posture (1.0 healthy)
    pub air_drop: f32,   // 0..1 smoothed airborne fall pose weight
    pub look_pitch: f32, // unarmed camera look pitch (radians, up positive)
    pub load: f32,       // 0..1 carried pack + weapon weight posture factor
    pub brake: f32,      // 0..1 hard-stop brace pulse
    pub hush: f32,       // 0..1 how far the breath is held (survive_steady.rs), or not to be seen: read by exhale() only
    pub indoors: f32,    // 0..1 smoothed indoor factor (tightens running hustle and calms bounce indoors)
    own: f32,            // where its time began (begin_at)
    sat: f32,            // seconds it has sat or ridden
}

// Breaths a second.
const RESTED: f32 = 0.27;
const SPENT: f32 = 0.75; // just sprinted, or badly injured

impl Motion {
    // How hard it breathes, 0 rested .. 1 just sprinted.
    fn pants(&self) -> f32 {
        self.exert.max(self.badly_hurt() * 0.45)
    }

    // 0 .. 1 as its health goes from under a half to nothing.
    fn badly_hurt(&self) -> f32 {
        if !self.dead && self.health < 0.45 { ((0.45 - self.health) / 0.45).max(0.0).min(1.0) } else { 0.0 }
    }

    // The breath that leaves it now, 0 none (it breathes in, holds it, or is dead) .. 1, and how hard it breathes: the chest of Character::weigh as it goes in.
    pub fn exhale(&self) -> (f32, f32) {
        let fast = self.pants();
        if self.dead {
            return (0.0, fast);
        }
        let t = self.time + self.sat;
        let grows = RESTED * cos(t * TWO_PI * RESTED) * (1.0 - fast) + SPENT * cos(t * TWO_PI * SPENT) * fast;
        let most = RESTED * (1.0 - fast) + SPENT * fast;
        ((-grows / most).max(0.0).min(1.0) * (1.0 - self.hush.max(0.0).min(1.0)), fast)
    }

    // Time goes by for one who sits or rides, as far as his breath is concerned; nothing else of this moves there.
    pub(crate) fn sit(&mut self, dt: f32) {
        self.sat = (self.sat + dt) % 3600.0;
    }

    // For figures that are only drawn: begins its breath and its shifting about somewhere else, so that those made at one moment do not breathe as one.
    pub fn begin_at(&mut self, seconds: f32) {
        self.own = seconds;
        self.time = seconds;
    }

    // As it was made, for a figure that is put somewhere else.
    pub(crate) fn anew(&self, skel: &Skeleton) -> Motion {
        let mut m = Motion::new(skel);
        m.begin_at(self.own);
        m
    }

    pub fn new(skel: &Skeleton) -> Motion {
        Motion {
            survival: false,
            crouched: Animator::new(skel, rigdata::CLIP_CROUCH_IDLE),
            carried: skel.rest_pose(),
            carry: 0.0,
            time: 0.0,
            speed: 0.0,
            heading: 0.0,
            lean: 0.0,
            roll: 0.0,
            exert: 0.0,
            rolls: [0.0; 2],
            calm: 0.0,
            still: 0.0,
            feet: [FOOT; 2],
            lag: 0.0,
            height: 0.0,
            settled: false,
            blow: weapon::FISTS,
            swung: 10.0,
            swings: 0,
            shot: 10.0,
            shot_force: 0.0,
            hurts: [NO_HURT; HURTS],
            wince: 10.0,
            gesture: Gesture::None,
            gesture_t: 10.0,
            goal: [0.0; 3],
            at: [0.0; 3],
            dead: false,
            dead_t: 0.0,
            fall_yaw: 0.0,
            fall_tilt: 0.0,
            fall_looked: false,
            health: 1.0,
            air_drop: 0.0,
            look_pitch: 0.0,
            load: 0.0,
            hush: 0.0,
            indoors: 0.0,
            own: 0.0,
            sat: 0.0,
            brake: 0.0,
        }
    }

    pub(crate) fn carry_over(&mut self, seen: &Pose) {
        let mut now = Pose::new(rigdata::BONES);
        now.copy_from(seen);
        if self.carry > 0.0 {
            Pose::blend(seen, &self.carried, smooth(self.carry), &mut now);
        }
        self.carried.copy_from(&now);
        self.carry = 1.0;
    }

    // The blow and the shot as the rules have them this step (survive_fight.rs); `weapon::FISTS` and times of 10 when there is neither.
    pub fn arms_at(&mut self, w: u8, swung: f32, swings: u32, shot: f32) {
        self.blow = w;
        self.swung = swung;
        self.swings = swings;
        self.shot = shot;
        self.shot_force = match w {
            weapon::PISTOL => 0.45,
            weapon::SHOTGUN => 1.0,
            weapon::RIFLE => 0.95,
            weapon::MOSIN => 1.0,
            weapon::GARAND => 0.75,
            weapon::WINCHESTER => 0.8,
            weapon::AK => 0.7,
            weapon::CARBINE => 0.6,
            weapon::REVOLVER => 0.75,
            weapon::SAWN_OFF => 1.0,
            weapon::CROSSBOW => 0.2,
            _ => 0.0,
        };
    }

    // The hips drop by `deep` model metres and come back (a hard landing, skydive.rs).
    pub fn stumble(&mut self, deep: f32) {
        self.lag = -deep.max(0.0).min(0.38);
    }

    // How far the figure has fallen, 0..1.
    pub fn fallen(&self) -> f32 {
        if self.dead { smooth(self.dead_t / 0.2) } else { 0.0 }
    }

    // The turn and the tip of the whole figure about its feet: (heading added, forward, to the right), radians.
    pub fn tip(&self) -> (f32, f32, f32) {
        let f = self.fallen();
        let along = smooth((self.dead_t * DEATH_RATE - 0.5) / 0.6);
        (self.fall_yaw * smooth(self.dead_t / 0.45), self.fall_tilt * along, self.roll * (1.0 - f))
    }

    fn gesture_length(g: Gesture) -> f32 {
        match g {
            Gesture::Take | Gesture::Stow => 0.45,
            Gesture::Work => 0.55,
            Gesture::Eat => 1.2,
            Gesture::Bandage => 1.5,
            Gesture::None => 0.0,
        }
    }

    fn begin(&mut self, g: Gesture, goal: [f64; 3]) {
        let busy = self.gesture != Gesture::None && self.gesture_t < Motion::gesture_length(self.gesture) * 0.6;
        if busy && self.gesture == g {
            self.goal = goal; // the same again before the hand is back: it goes on to the new place
            self.gesture_t = self.gesture_t.min(0.18);
            return;
        }
        self.gesture = g;
        self.gesture_t = 0.0;
        self.goal = goal;
        self.at = goal;
    }

    // Where the gesture's hand is on its way there, 0..1.
    fn gesture_weight(&self) -> f32 {
        let t = self.gesture_t;
        match self.gesture {
            Gesture::Take | Gesture::Stow => pulse(t, 0.18, 0.06, 0.21),
            Gesture::Work => pulse(t, 0.2, 0.1, 0.25),
            Gesture::Eat => pulse(t, 0.3, 0.6, 0.3),
            Gesture::Bandage => pulse(t, 0.25, 1.0, 0.25),
            Gesture::None => 0.0,
        }
    }
}

// The two ankles of a pose (model space) and the way each foot is turned.
fn feet_of(skel: &Skeleton, pose: &Pose) -> [(Vec3, Quat); 2] {
    [reach::bone_frame(skel, pose, LEGS[0][2]), reach::bone_frame(skel, pose, LEGS[1][2])]
}

// A leg bent so that the ankle is at `to`, the knee staying on the side it is on, the foot turned `turn`.
fn leg(skel: &Skeleton, pose: &mut Pose, bones: [usize; 3], to: Vec3, turn: Quat) {
    let (hip, _) = reach::bone_frame(skel, pose, bones[0]);
    let (knee, _) = reach::bone_frame(skel, pose, bones[1]);
    let (ankle, foot) = reach::bone_frame(skel, pose, bones[2]);
    let a = skel.rest_pos[bones[1]].length();
    let b = skel.rest_pos[bones[2]].length();
    let way = to - hip;
    let d = way.length().max((a - b).max(b - a) + 0.01).min(a + b - 0.006);
    let u = way.normalized();
    let x = (a * a - b * b + d * d) / (2.0 * d);
    let h = (a * a - x * x).max(0.0).sqrt();
    // forward counts for a little, so that a leg that is straight does not bend backwards
    let pole = knee - (hip + ankle) * 0.5 + turn.rotate(Vec3::new(0.0, 0.0, 0.05));
    let side = (pole - u * pole.dot(u)).normalized();
    let new_knee = hip + u * x + side * h;
    reach::point(skel, pose, bones[0], new_knee - hip, 1.0);
    let (from, _) = reach::bone_frame(skel, pose, bones[1]);
    reach::point(skel, pose, bones[1], hip + u * d - from, 1.0);
    let parent = reach::bone_frame(skel, pose, bones[1]).1;
    pose.rot[bones[2]] = parent.conjugate().mul(turn.mul(foot)).normalized();
}

impl Character {
    // Weight and the rest are on: the richer look's figure, or survival.
    pub(crate) fn lively(&self) -> bool {
        self.motion.survival || self.dressed.is_some()
    }

    // Is a foot held to a spot of the ground? (survivalcheck: never while swimming)
    pub fn planted(&self) -> bool {
        self.motion.feet[0].planted || self.motion.feet[1].planted
    }

    // A point of the world in the model's space.
    pub(crate) fn to_model(&self, x: f64, y: f64, z: f64) -> Vec3 {
        let v = Vec3::new(((x - self.x) as f32) / self.units_per_metre, ((z - self.z) as f32) / self.units_per_metre, ((y - self.y) as f32) / self.units_per_metre);
        about_y(self.yaw + PI).conjugate().rotate(v)
    }

    // And back: where in the world (x, y) a point of the model is.
    fn to_world(&self, p: Vec3) -> (f64, f64) {
        let v = about_y(self.yaw + PI).rotate(p);
        (self.x + (v.x * self.units_per_metre) as f64, self.y + (v.z * self.units_per_metre) as f64)
    }

    // The legs' phase of the crouched walk.
    pub(crate) fn crouched_stride(&self) -> Option<f32> {
        if self.motion.crouched.current() != rigdata::CLIP_CROUCH_WALK {
            return None;
        }
        let p = self.motion.crouched.phase() - rigdata::CLIP_SYNC[rigdata::CLIP_CROUCH_WALK] + rigdata::CLIP_SYNC[rigdata::CLIP_WALK];
        Some(p - p.floor())
    }

    // Moves on everything that takes time; after the gait's clip has been advanced.
    pub(crate) fn motion_advance(&mut self, dt: f32) {
        // crouched: its own clip, the stride in step with the walk's
        let want = if self.speed > 6.0 { rigdata::CLIP_CROUCH_WALK } else if self.speed < 3.0 { rigdata::CLIP_CROUCH_IDLE } else { self.motion.crouched.current() };
        if want != self.motion.crouched.current() {
            let phase = if want == rigdata::CLIP_CROUCH_WALK { self.anim.phase() - rigdata::CLIP_SYNC[rigdata::CLIP_WALK] + rigdata::CLIP_SYNC[want] } else { 0.0 };
            self.motion.crouched.play(want, phase, 0.22);
        }
        let natural = CROUCH_SPEED * self.units_per_metre;
        let mut rate = if natural > 0.0 { (self.speed / natural).max(0.6).min(3.3) } else { 1.0 };
        if self.back {
            rate = -rate;
        }
        let (r, p) = (self.motion.crouched.current(), self.motion.crouched.previous());
        let rr = if r == rigdata::CLIP_CROUCH_WALK { rate } else { 1.0 };
        let pr = if p == rigdata::CLIP_CROUCH_WALK { rate } else { 1.0 };
        self.motion.crouched.advance(&self.clips, dt, rr, pr);

        if let Some(h) = self.held {
            self.motion.rolls = h.rolls;
        }
        let speed = self.speed;
        let yaw = self.yaw;
        let aside = self.aside;
        let air_want = if self.drop > 45.0 && !self.swimming { ((self.drop - 45.0) / 140.0).min(1.0) as f32 } else { 0.0 };
        let pack_load: f32 = match self.outfit.pack {
            people::PACK_DAYPACK => 0.22,
            people::PACK_FIELD => 0.48,
            people::PACK_TACTICAL => 0.62,
            people::PACK_HIKING => 0.85,
            _ => 0.0,
        };
        let weapon_load: f32 = match self.motion.blow {
            weapon::SLEDGE => 0.30,
            weapon::RIFLE | weapon::SHOTGUN | weapon::MOSIN | weapon::GARAND | weapon::WINCHESTER | weapon::AK | weapon::CARBINE | weapon::FIRE_AXE => 0.18,
            weapon::SMG | weapon::BAT | weapon::NAIL_BAT | weapon::CROWBAR => 0.10,
            _ => 0.0,
        };
        let load_want = (pack_load + weapon_load).min(1.0);
        let m = &mut self.motion;
        m.load = towards(m.load, load_want, 4.0 * dt);
        m.air_drop = towards(m.air_drop, air_want, 10.0 * dt);
        m.sat = 0.0;
        m.time += dt;
        if m.time > 3600.0 {
            m.time -= 3600.0;
        }
        if dt > 0.0 {
            // leaning: with the pace, into its changes, and into a turn
            let change = ((speed - m.speed) / dt).max(-1400.0).min(900.0);
            if m.speed > 130.0 && change < -650.0 {
                m.brake = towards(m.brake, 1.0, 14.0 * dt);
            } else {
                m.brake = towards(m.brake, 0.0, 6.5 * dt);
            }
            let forward = cos(aside);
            let goal = (change * 0.00018 + (speed - 100.0).max(0.0) * 0.00018 * (1.0 - 0.55 * m.indoors)) * forward;
            m.lean = towards(m.lean, goal.max(-0.17).min(0.2), 7.0 * dt);
            let turn = wrap_angle(yaw - m.heading) / dt;
            let into = -turn.max(-6.0).min(6.0) * (speed / 185.0).min(1.3) * 0.035;
            let step = sin(aside) * (speed / 185.0).min(1.0) * -0.07; // and a little into a side step
            m.roll = towards(m.roll, (into + step).max(-0.17).min(0.17), 6.0 * dt);
        }
        m.speed = speed;
        m.heading = yaw;
        if speed > 230.0 {
            m.exert = (m.exert + dt * 0.3).min(1.0);
        } else {
            m.exert = (m.exert - dt * 0.12).max(0.0);
        }
        let busy = speed > 3.0 || m.dead || m.swung < 2.0 || m.shot < 3.0 || m.gesture != Gesture::None;
        if busy {
            m.still = 0.0;
            m.calm = towards(m.calm, 0.0, 8.0 * dt);
        } else {
            m.still += dt;
            m.calm = towards(m.calm, smooth((m.still - 0.4) / 0.8), 4.0 * dt);
        }
        for i in 0..HURTS {
            m.hurts[i].t += dt;
        }
        m.wince += dt;
        if m.gesture != Gesture::None {
            m.gesture_t += dt;
            if m.gesture_t >= Motion::gesture_length(m.gesture) {
                m.gesture = Gesture::None;
            }
        }
        for i in 0..3 {
            m.at[i] += (m.goal[i] - m.at[i]) * ((16.0 * dt).min(1.0) as f64);
        }
        if m.dead {
            m.dead_t += dt;
        }
        m.lag = towards(m.lag, 0.0, 11.0 * dt);
        m.carry = (m.carry - dt / 0.22).max(0.0);
    }

    // After the figure has moved and been animated: the ground under each foot, the feet of a standing figure planted and stepping,
    // and where there is room to fall.
    pub fn settle(&mut self, world: &World, dt: f32) {
        if !self.lively() {
            return;
        }
        let inside = if world.indoors(self.x, self.y, self.z + 30.0) { 1.0 } else { 0.0 };
        self.motion.indoors = towards(self.motion.indoors, inside, 5.0 * dt);
        let upm = self.units_per_metre;
        // a stair lifts the figure at once: the hips come after
        let rise = (self.z - self.motion.height) as f32;
        if self.motion.settled && rise.abs() < 24.0 && !self.swimming && !self.climbing && !self.airborne() && !self.vaulting() {
            self.motion.lag = (self.motion.lag - rise / upm).max(-0.4).min(0.4);
        }
        self.motion.height = self.z;
        self.motion.settled = true;

        if self.airborne() || self.vaulting() {
            self.motion.lag = 0.0;
            for i in 0..2 {
                self.motion.feet[i].planted = false;
                self.motion.feet[i].w = 0.0;
                self.motion.feet[i].step = -1.0;
                self.motion.feet[i].ground = 0.0;
                self.motion.feet[i].slope = 0.0;
            }
            return;
        }

        if self.prone > 0.0 {
            self.lie_settle(world, dt);
            if self.prone > 0.3 {
                // nothing of the feet is planted while it lies
                for i in 0..2 {
                    self.motion.feet[i].planted = false;
                    self.motion.feet[i].w = 0.0;
                    self.motion.feet[i].step = -1.0;
                }
                self.motion.lag = 0.0;
                return;
            }
        }
        let gait = self.gait_pose();
        let base = feet_of(&self.skel, &gait);
        // (not while a stride is still fading into the stand: a foot put down then would stay where no stand has it)
        // (a swimmer has no feet on anything: what was planted is let go of as on a step)
        let standing = !self.swimming && !self.climbing && self.speed < 4.0 && !self.motion.dead && self.aside == 0.0 && self.gait == rigdata::CLIP_IDLE && self.anim.weight() >= 1.0;
        for i in 0..2 {
            let home = base[i].0;
            let (hx, hy) = self.to_world(home);
            let other_steps = self.motion.feet[1 - i].step >= 0.0;
            let yaw = self.yaw;
            let mut f = self.motion.feet[i];
            if standing {
                let far = self.to_model(f.x, f.y, self.z) - Vec3::new(home.x, 0.0, home.z);
                if !f.planted || far.x * far.x + far.z * far.z > 1.0 {
                    // put down where it is drawn now, what was left over and all
                    let (x, y) = self.to_world(home + f.left * f.w);
                    f.planted = true;
                    f.x = x;
                    f.y = y;
                    f.yaw = wrap_angle(yaw + f.left_yaw * f.w);
                    f.step = -1.0;
                }
                let off = self.to_model(f.x, f.y, self.z) - home;
                let far = (off.x * off.x + off.z * off.z).sqrt();
                let turned = wrap_angle(f.yaw - yaw);
                if f.step < 0.0 && !other_steps && (far > FOOT_SLACK || turned.abs() > FOOT_TWIST) {
                    f.step = 0.0;
                    f.from_x = f.x;
                    f.from_y = f.y;
                    f.from_yaw = f.yaw;
                }
                if f.step >= 0.0 {
                    f.step += dt / STEP_SECONDS;
                    let e = smooth(f.step);
                    f.x = f.from_x + (hx - f.from_x) * (e as f64);
                    f.y = f.from_y + (hy - f.from_y) * (e as f64);
                    f.yaw = wrap_angle(f.from_yaw + wrap_angle(yaw - f.from_yaw) * e);
                    if f.step >= 1.0 {
                        f.step = -1.0;
                    }
                }
                f.w = 0.0;
            } else {
                // on the move a foot that is down is held where it came down, so that it does not slide, and let go as it lifts
                let down = home.y < CONTACT && !self.motion.dead && !self.swimming && !self.climbing && self.speed >= 4.0;
                if !down {
                    f.spent = false;
                }
                if f.planted {
                    let off = self.to_model(f.x, f.y, self.z) - home;
                    let far = (off.x * off.x + off.z * off.z).sqrt();
                    if !down || far > HELD_MOST || f.step >= 0.0 {
                        f.left = Vec3::new(off.x.max(-HELD_MOST).min(HELD_MOST), 0.0, off.z.max(-HELD_MOST).min(HELD_MOST));
                        f.left_yaw = wrap_angle(f.yaw - yaw).max(-1.0).min(1.0);
                        f.w = 1.0;
                        f.planted = false;
                        f.spent = down;
                        f.step = -1.0;
                    }
                } else if down && !f.spent {
                    // where it is drawn now, what was left over and all
                    let (x, y) = self.to_world(home + f.left * f.w);
                    f.planted = true;
                    f.x = x;
                    f.y = y;
                    f.yaw = wrap_angle(yaw + f.left_yaw * f.w);
                    f.step = -1.0;
                }
                if !f.planted {
                    f.w = towards(f.w, 0.0, 12.0 * dt);
                }
            }
            // the ground under where it is drawn
            let (at_x, at_y) = if f.planted { (f.x, f.y) } else { (hx, hy) };
            let mut ground = 0.0;
            let mut want_slope = 0.0;
            if !self.wading && !self.swimming && !self.climbing {
                ground = ((world.stand(at_x, at_y, self.z + 16.0) - self.z) as f32) / upm;
                if ground.abs() > GROUND_MOST {
                    ground = 0.0; // a ledge or a roof's edge: not something to put a foot to
                }
                let fy = if f.planted { f.yaw } else { self.yaw };
                let fx = -(sin(fy) as f64);
                let fz = -(cos(fy) as f64);
                let toe = world.stand(at_x + fx * 9.0, at_y + fz * 9.0, self.z + 16.0);
                let heel = world.stand(at_x - fx * 6.0, at_y - fz * 6.0, self.z + 16.0);
                let rise = toe - heel;
                if rise.abs() < 12.0 {
                    want_slope = atan2(rise as f32, 15.0).max(-0.40).min(0.40);
                }
            }
            f.ground = towards(f.ground, ground, 16.0 * dt);
            f.slope = towards(f.slope, want_slope, 14.0 * dt);
            self.motion.feet[i] = f;
        }
        if self.motion.dead && !self.motion.fall_looked {
            self.motion.fall_looked = true;
            self.look_for_room(world);
        }
    }

    // The clip falls on its back: turned, if a wall is behind and there is room another way. And the ground along the body.
    fn look_for_room(&mut self, world: &World) {
        let turns: [f32; 5] = [0.0, PI, PI * 0.5, -PI * 0.5, PI * 0.75];
        let chest = [self.x, self.y, self.z + 22.0];
        let mut scratch = Vec::new();
        for k in 0..turns.len() {
            let yaw = self.yaw + turns[k];
            let far = [chest[0] + (sin(yaw) as f64) * 60.0, chest[1] + (cos(yaw) as f64) * 60.0, chest[2]];
            if world.sight_blocked(chest, far, &mut scratch).is_none() {
                self.motion.fall_yaw = turns[k];
                break;
            }
        }
        let yaw = self.yaw + self.motion.fall_yaw;
        let back = [self.x + (sin(yaw) as f64) * 42.0, self.y + (cos(yaw) as f64) * 42.0];
        let rise = (world.stand(back[0], back[1], self.z + 20.0) - self.z) as f32;
        // tipped forward (about +X) the back goes up
        self.motion.fall_tilt = if rise.abs() < 30.0 { atan2(rise, 42.0).max(-0.5).min(0.5) } else { 0.0 };
    }

    // What happened in a step of survival, the player then at (px, py). `on_foot`: not in a car, a boat or an aircraft, where eating is not
    // acted (the gesture would wait and be made after getting out).
    pub fn notice(&mut self, events: &[Event], px: f64, py: f64, on_foot: bool) {
        self.motion.survival = true;
        for i in 0..events.len() {
            let e = events[i];
            match e.kind {
                EventKind::Hurt => {
                    if e.x == px && e.y == py {
                        // hunger, bleeding: nobody did it
                        if self.motion.wince > 2.5 {
                            self.motion.wince = 0.0;
                        }
                    } else {
                        let v = self.to_model(e.x, e.y, self.z);
                        let from = Vec3::new(v.x, 0.0, v.z).normalized();
                        let mut oldest = 0;
                        for k in 1..HURTS {
                            if self.motion.hurts[k].t > self.motion.hurts[oldest].t {
                                oldest = k;
                            }
                        }
                        let force = (e.amount as f32 / 16.0).max(0.45).min(1.0);
                        self.motion.hurts[oldest] = Hurt { t: 0.0, from: from, force: force };
                    }
                }
                EventKind::PickedUp => {
                    // out of a window the place is the player's own
                    let g = if e.x == px && e.y == py { Gesture::Stow } else { Gesture::Take };
                    self.motion.begin(g, [e.x, e.y, e.z]);
                }
                EventKind::Door if e.amount != BY_ANOTHER && e.amount != SHUT_BY_ANOTHER => self.motion.begin(Gesture::Work, [e.x, e.y, self.z + 34.0]),
                EventKind::Opened if e.amount != BY_ANOTHER => self.motion.begin(Gesture::Work, [e.x, e.y, e.z]),
                EventKind::Used if on_foot => {
                    let what = e.amount as u8;
                    match item::def(what).kind {
                        item::Kind::Food | item::Kind::Drink => self.motion.begin(Gesture::Eat, [e.x, e.y, e.z]),
                        item::Kind::Heal => self.motion.begin(Gesture::Bandage, [e.x, e.y, e.z]),
                        _ => {}
                    }
                }
                EventKind::PlayerDied => {
                    self.motion.dead = true;
                    self.motion.dead_t = 0.0;
                    self.motion.fall_looked = false;
                    self.motion.gesture = Gesture::None;
                }
                _ => {}
            }
        }
    }

    // The gait's pose: the clip, crouched as far as the figure is, turned for a step aside.
    pub(crate) fn gait_pose(&self) -> Pose {
        let mut p = Pose::new(rigdata::BONES);
        if self.crouch > 0.0 {
            let w = self.crouch * self.crouch * (3.0 - 2.0 * self.crouch);
            let mut low = Pose::new(rigdata::BONES);
            low.copy_from(&self.motion.crouched.pose);
            low.root.z += CROUCH_FORWARD;
            Pose::blend(&self.anim.pose, &low, w * CROUCH_SHARE, &mut p);
            // as blended the back knee is all but on the ground: the hips up, the feet under them
            let as_made = feet_of(&self.skel, &p);
            p.root.y += CROUCH_LIFT * w;
            for i in 0..2 {
                let (hip, _) = reach::bone_frame(&self.skel, &p, LEGS[i][0]);
                let (foot, _) = as_made[i];
                let under = Vec3::new(foot.x, foot.y, hip.z + (foot.z - hip.z) * (1.0 - CROUCH_GATHER * w));
                leg(&self.skel, &mut p, LEGS[i], under, about_y(0.0));
            }
            // the clips look at the ground; a sneaking person looks ahead
            reach::turn(&self.skel, &mut p, NECK, about_x(-0.2 * w));
            reach::turn(&self.skel, &mut p, HEAD, about_x(-0.2 * w));
        } else {
            p.copy_from(&self.anim.pose);
        }
        if !self.swimming && !self.climbing && !self.motion.dead && self.crouch < 0.99 {
            let jog_share = if self.gait == rigdata::CLIP_JOG {
                self.anim.weight()
            } else if self.anim.previous() == rigdata::CLIP_JOG {
                1.0 - self.anim.weight()
            } else {
                0.0
            };
            let sprint_share = if self.gait == rigdata::CLIP_SPRINT {
                self.anim.weight()
            } else if self.anim.previous() == rigdata::CLIP_SPRINT {
                1.0 - self.anim.weight()
            } else {
                0.0
            };
            let run_share = (jog_share + sprint_share).min(1.0) * (1.0 - self.crouch);
            if run_share > 0.001 {
                let sync_gait = if self.gait == rigdata::CLIP_JOG || self.gait == rigdata::CLIP_SPRINT {
                    self.gait
                } else {
                    rigdata::CLIP_JOG
                };
                let mut wp = self.anim.phase() - rigdata::CLIP_SYNC[sync_gait] + rigdata::CLIP_SYNC[rigdata::CLIP_WALK];
                wp = wp - wp.floor();
                let walk_clip = &self.clips[rigdata::CLIP_WALK];
                let walk_t = wp * (walk_clip.frames as f32) / walk_clip.fps;
                let mut walk_p = Pose::new(rigdata::BONES);
                walk_clip.sample(walk_t, &mut walk_p);
                let slow_jog = 1.0 - smooth((self.speed - 90.0) / 95.0);
                let ind = self.motion.indoors;
                let jog_w = (0.28 + 0.22 * slow_jog + 0.18 * ind).min(0.58);
                let spr_w = (0.14 + 0.14 * ind).min(0.32);
                let walk_blend = (jog_share * jog_w + sprint_share * spr_w) * (1.0 - self.crouch);
                let mut blended = Pose::new(rigdata::BONES);
                Pose::blend(&p, &walk_p, walk_blend, &mut blended);
                p = blended;
                // Damp excessive vertical pogo-bounce on hips (stronger indoors where close camera exaggerates bob)
                let bounce_damp = (0.25 + 0.30 * ind) * run_share;
                p.root.y += (walk_p.root.y - p.root.y) * bounce_damp;
            }
        }
        let idle_share = if self.gait == rigdata::CLIP_IDLE {
            self.anim.weight()
        } else if self.anim.previous() == rigdata::CLIP_IDLE {
            1.0 - self.anim.weight()
        } else {
            0.0
        };
        let unarmed = if self.arms.on { (1.0 - self.arms.weight).max(0.0) } else { 1.0 };
        let stand_w = idle_share * (1.0 - smooth(self.speed / 16.0)) * (1.0 - self.crouch) * unarmed;
        if stand_w > 0.001 && !self.motion.dead && !self.swimming && !self.climbing {
            // Natural athletic contrapposto stance: shift weight slightly onto right support leg, open 3/4 pelvis & torso S-curve
            p.root.x -= 0.024 * stand_w;
            p.root.y -= 0.022 * stand_w;
            reach::turn(&self.skel, &mut p, 0, about_y(-0.10 * stand_w).mul(about_z(-0.035 * stand_w)));
            reach::turn(&self.skel, &mut p, SPINE0, about_z(0.040 * stand_w).mul(about_y(0.045 * stand_w)).mul(about_x(0.030 * stand_w)));
            reach::turn(&self.skel, &mut p, SPINE1, about_y(0.035 * stand_w));
            reach::turn(&self.skel, &mut p, SPINE2, about_y(0.025 * stand_w).mul(about_x(-0.015 * stand_w)));
            reach::turn(&self.skel, &mut p, NECK, about_y(-0.015 * stand_w));
            let cur_feet = feet_of(&self.skel, &p);
            let to_l = cur_feet[0].0 + Vec3::new(0.032 * stand_w, 0.0, 0.055 * stand_w);
            let to_r = cur_feet[1].0 + Vec3::new(-0.032 * stand_w, 0.0, -0.045 * stand_w);
            leg(&self.skel, &mut p, LEGS[0], to_l, about_y(0.11 * stand_w));
            leg(&self.skel, &mut p, LEGS[1], to_r, about_y(-0.16 * stand_w));
        }
        if self.motion.carry > 0.0 {
            let mut q = Pose::new(rigdata::BONES);
            Pose::blend(&p, &self.motion.carried, smooth(self.motion.carry), &mut q);
            p = q;
        }
        self.sidestep(&p)
    }

    // The whole pose of a lively figure: in the water the clips alone, and between, the layers fade with the figure's sinking in.
    // With it the haft and the top of a weapon in the hands (rig::hold).
    pub(crate) fn motion_pose(&self) -> (Pose, Option<Held>) {
        let dry = if self.limp { 0.0 } else { self.dry() };
        if dry >= 1.0 {
            return self.land_pose();
        }
        let mut wet = Pose::new(rigdata::BONES);
        if self.motion.carry > 0.0 {
            Pose::blend(&self.anim.pose, &self.motion.carried, smooth(self.motion.carry), &mut wet);
        } else {
            wet.copy_from(&self.anim.pose);
        }
        if dry <= 0.0 {
            return (wet, None);
        }
        let mut p = Pose::new(rigdata::BONES);
        let (land, held) = self.land_pose();
        Pose::blend(&wet, &land, dry, &mut p);
        (p, held)
    }

    // Where the right fist and the haft of a weapon would be (game units; x, height, y the haft) with the hands as `arms`: tried, not kept.
    pub(crate) fn haft_as(&mut self, arms: crate::reach::Overlay) -> Option<([f64; 3], Vec3)> {
        let kept = self.arms;
        self.arms = arms;
        let (p, held) = self.motion_pose();
        self.arms = kept;
        let held = held?;
        let (wrist, turned) = crate::reach::bone_frame(&self.skel, &p, crate::reach::HAND_R);
        let fist = wrist + turned.rotate(Vec3::new(0.0, 1.0, 0.0)) * crate::reach::PALM;
        let (turn, tip, roll) = self.motion.tip();
        let q = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), self.yaw + PI + turn).mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), tip)).mul(Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), roll));
        let at = q.rotate(fist) * self.units_per_metre();
        Some(([self.x + at.x as f64, self.y + at.z as f64, self.drawn_z() + at.y as f64], q.rotate(held.haft).normalized()))
    }

    // The pose on land, with all the layers.
    fn land_pose(&self) -> (Pose, Option<Held>) {
        let mut p = self.gait_pose();
        let base = feet_of(&self.skel, &p);
        let m = &self.motion;
        let mut forward = [0.0f32; 2]; // how far a blow puts each foot forward
        let mut lifted = [0.0f32; 2];
        self.weigh(&mut p);
        self.lean_pose(&mut p);
        self.blows(&mut p, &mut forward, &mut lifted);
        self.recoil(&mut p);
        self.flinch(&mut p);
        self.gesture_body(&mut p);
        let mut held = None;
        // Apply jump torso/legs BEFORE weapon arm IK so both hands stay locked onto rifles/axes in the air
        self.apply_jump_body(&mut p);
        let mut arms_eff = self.arms;
        let hide_for_vault = match self.vault.active.map(|v| v.kind) {
            Some(crate::vault::VaultKind::High) => true,
            Some(crate::vault::VaultKind::Hurdle) | Some(crate::vault::VaultKind::Window) => self.arms.two,
            None => false,
        };
        let hold_arms = self.arms.on && !hide_for_vault;
        if hold_arms && self.vaulting() {
            arms_eff.lw = 0.0;
            arms_eff.left = None;
            arms_eff.two = false;
        }
        if hold_arms && (self.airborne() || self.vault.land_t > 0.0) {
            let dy_air = if self.airborne() { (-(self.vault.vz as f32) / 220.0).max(-1.0).min(1.0) * 0.042 } else { 0.0 };
            let dy_land = if self.vault.land_t > 0.0 { -0.055 * self.land_envelope() } else { 0.0 };
            let dy = dy_air + dy_land;
            if let Some(r) = arms_eff.right.as_mut() {
                r.grip.y += dy;
            }
            if let Some(l) = arms_eff.left.as_mut() {
                l.grip.y += dy;
            }
            if let Some(k) = arms_eff.key.as_mut() {
                k.at.y += dy;
            }
            arms_eff.pitch += dy * 1.4;
        }
        if hold_arms {
            held = reach::pose_arms(&self.skel, &mut p, &arms_eff, self.motion.rolls);
        }
        self.gesture_hands(&mut p);
        if hold_arms {
            rig::neck_limit(&self.skel, &mut p);
        }

        self.apply_land_compression(&mut p);

        // the legs: the feet where they stand, on the ground that is there
        if !self.airborne() && !self.vaulting() {
            let low = m.feet[0].ground.min(m.feet[1].ground).min(0.0);
            p.root.y += low + m.lag;
            if !m.dead && !self.swimming && !self.climbing {
                // subtle lateral pelvis tilt following hills & stairs while keeping the torso upright
                let tilt_g = (m.feet[0].ground - m.feet[1].ground).max(-0.26).min(0.26);
                if tilt_g.abs() > 0.01 {
                    reach::turn(&self.skel, &mut p, 0, about_z(tilt_g * 0.22));
                    reach::turn(&self.skel, &mut p, SPINE0, about_z(-tilt_g * 0.20));
                }
            }
            // Strict 3D leg-reach pelvis drop IK (prevents hyper-extended snapping knees on slopes, stairs, and wide strides)
            let mut targets = [Vec3::ZERO; 2];
            let mut near_g = [0.0f32; 2];
            let mut turned_a = [0.0f32; 2];
            for i in 0..2 {
                let f = m.feet[i];
                let (home, _) = base[i];
                let mut off = f.left * f.w;
                let mut turned = f.left_yaw * f.w;
                let mut lift = lifted[i];
                if f.planted {
                    let v = self.to_model(f.x, f.y, self.z) - home;
                    off = Vec3::new(v.x.max(-FOOT_FAR).min(FOOT_FAR), 0.0, v.z.max(-FOOT_FAR).min(FOOT_FAR));
                    turned = wrap_angle(f.yaw - self.yaw).max(-1.0).min(1.0);
                    if f.step >= 0.0 {
                        lift += STEP_LIFT * sin(f.step.min(1.0) * PI);
                    }
                }
                targets[i] = home + off + Vec3::new(0.0, f.ground + lift, forward[i]);
                near_g[i] = if f.planted && f.step < 0.0 { 1.0 } else { 1.0 - (home.y / 0.22).max(0.0).min(1.0) };
                turned_a[i] = turned;
            }
            if !m.dead && !self.swimming && !self.climbing {
                let mut extra_drop = 0.0f32;
                for i in 0..2 {
                    let (hip, _) = reach::bone_frame(&self.skel, &p, LEGS[i][0]);
                    let la = self.skel.rest_pos[LEGS[i][1]].length();
                    let lb = self.skel.rest_pos[LEGS[i][2]].length();
                    let max_reach = (la + lb) * 0.985;
                    let dx = targets[i].x - hip.x;
                    let dz = targets[i].z - hip.z;
                    let max_dy = (max_reach * max_reach - (dx * dx + dz * dz)).max(0.04).sqrt();
                    let need = (targets[i].y + max_dy) - hip.y;
                    if need < extra_drop {
                        extra_drop = need;
                    }
                }
                if extra_drop < -0.002 {
                    p.root.y += extra_drop.max(-0.24);
                }
            }
            for i in 0..2 {
                let f = m.feet[i];
                let to = targets[i];
                let turned = turned_a[i];
                let pitch = -f.slope * near_g[i];
                let (now, _) = reach::bone_frame(&self.skel, &p, LEGS[i][2]);
                if (to - now).length() > 0.002 || turned.abs() > 0.01 || pitch.abs() > 0.015 {
                    leg(&self.skel, &mut p, LEGS[i], to, about_y(turned).mul(about_x(pitch)));
                }
            }
        }

        self.apply_vault_pose(&mut p);

        if m.dead {
            let mut fall = Pose::new(rigdata::BONES);
            self.clips[rigdata::CLIP_DEATH].sample_once(m.dead_t * DEATH_RATE, &mut fall);
            p.layer(&fall, &EVERY, m.fallen());
        }
        (p, held)
    }

    // Lean, breath, the shifting of weight and the looking round.
    fn weigh(&self, p: &mut Pose) {
        let m = &self.motion;
        let skel = &self.skel;
        let lean = m.lean * (1.0 - self.crouch * 0.6);
        if lean != 0.0 {
            reach::turn(skel, p, SPINE0, about_x(lean * 0.55));
            reach::turn(skel, p, SPINE2, about_x(lean * 0.45));
            reach::turn(skel, p, NECK, about_x(-lean * 0.6));
            p.root.z += lean * 0.12;
            p.root.y -= lean.abs() * 0.08;
        }
        // breathing: quicker and deeper after a sprint or when badly injured
        let hurt_w = m.badly_hurt();
        let fast = m.pants();
        let breath = sin(m.time * TWO_PI * RESTED) * (1.0 - fast) + sin(m.time * TWO_PI * SPENT) * fast;
        let deep = 0.016 + 0.05 * fast;
        let quiet = if self.speed < 3.0 { 1.0 } else { 0.35 };
        reach::turn(skel, p, SPINE2, about_x(-breath * deep * quiet));
        reach::turn(skel, p, NECK, about_x(breath * deep * 0.7 * quiet));
        if fast > 0.01 {
            reach::turn(skel, p, SPINE0, about_x(0.1 * fast * quiet)); // and stooped a little
        }
        let unarmed = if self.arms.on { (1.0 - self.arms.weight).max(0.0) } else { 1.0 };
        if !m.dead && unarmed > 0.01 {
            // Natural relaxed clavicle drop; outward arm clearance when standing/walking, inward elbow tuck when running/sprinting
            let cw = unarmed;
            let drop = 0.060 * cw - 0.025 * breath * fast;
            reach::turn(skel, p, SHOULDER_L, about_z(-drop).mul(about_y(0.025 * cw)));
            reach::turn(skel, p, SHOULDER_R, about_z(drop).mul(about_y(-0.025 * cw)));
            let stand_arm = (1.0 - smooth(self.speed / 16.0)) * (1.0 - self.crouch);
            let walk_arm = (1.0 - smooth((self.speed - 55.0) / 55.0)) * (1.0 - self.crouch);
            let run_w = smooth((self.speed - 65.0) / 60.0) * (1.0 - self.crouch);
            let sprint_w = smooth((self.speed - 210.0) / 60.0) * (1.0 - self.crouch);
            let ind = m.indoors;
            let tuck = (0.20 + 0.06 * ind + 0.04 * sprint_w) * run_w * cw;
            let clear_l = (0.045 * walk_arm + 0.040 * stand_arm) * cw;
            let clear_r = (0.045 * walk_arm + 0.060 * stand_arm) * cw;
            let z_l = drop + clear_l - tuck;
            let z_r = drop + clear_r - tuck;
            reach::turn(skel, p, ARM_L[0], about_z(z_l).mul(about_x(-0.04 * stand_arm * cw)));
            reach::turn(skel, p, ARM_R[0], about_z(-z_r).mul(about_x(0.03 * stand_arm * cw)));
            if stand_arm > 0.01 {
                let sa = stand_arm * cw;
                reach::turn(skel, p, ARM_L[1], about_x(-0.14 * sa).mul(about_z(-0.03 * sa)));
                reach::turn(skel, p, ARM_R[1], about_x(-0.20 * sa).mul(about_z(0.04 * sa)));
            }
            if run_w > 0.01 {
                let rw = run_w * cw;
                // Forearms pump cleanly forward/inward instead of bowing out sideways
                reach::turn(skel, p, ARM_L[1], about_z(-0.10 * rw).mul(about_x((-0.10 - 0.06 * ind) * rw)));
                reach::turn(skel, p, ARM_R[1], about_z(0.10 * rw).mul(about_x((-0.10 - 0.06 * ind) * rw)));
                // Un-hunch upper thoracic spine into a strong, alert athletic posture (especially upright indoors)
                let lift = (1.0 - 0.35 * sprint_w) * rw;
                reach::turn(skel, p, SPINE1, about_x((-0.07 - 0.04 * ind) * lift));
                reach::turn(skel, p, SPINE2, about_x((-0.10 - 0.05 * ind) * lift));
                reach::turn(skel, p, NECK, about_x((0.10 + 0.05 * ind) * lift));
            }
        }
        if !m.dead && self.speed > 6.0 && unarmed > 0.01 {
            // Athletic locomotion biomechanics: phase-synced pelvis/ribcage counter-twist, Trendelenburg hip list, clavicle stride swing
            let move_w = smooth(self.speed / 45.0) * (1.0 - self.crouch * 0.5);
            let clip_damp = 1.0 - 0.45 * smooth((self.speed - 70.0) / 70.0);
            let us = unarmed * clip_damp;
            let sync = if self.gait < rigdata::CLIPS { rigdata::CLIP_SYNC[self.gait] } else { 0.0 };
            let sw = sin(TWO_PI * (self.anim.phase() - sync));
            let sprint_mul = if self.speed > 200.0 { 1.35 } else { 1.0 };
            reach::turn(skel, p, 0, about_y(0.065 * sw * move_w * us).mul(about_z(0.032 * sw * move_w * us)));
            reach::turn(skel, p, SPINE0, about_z(-0.030 * sw * move_w * us));
            reach::turn(skel, p, SPINE1, about_y(-0.045 * sw * move_w * us));
            reach::turn(skel, p, SPINE2, about_y(-0.065 * sw * move_w * us));
            reach::turn(skel, p, NECK, about_y(0.075 * sw * move_w * us));
            let sh_sw = 0.06 * sw * move_w * us * sprint_mul;
            reach::turn(skel, p, SHOULDER_L, about_y(sh_sw));
            reach::turn(skel, p, SHOULDER_R, about_y(sh_sw));
        }
        if hurt_w > 0.01 {
            // protective low-health hunch and slight side favor
            reach::turn(skel, p, SPINE0, about_x(0.10 * hurt_w).mul(about_z(0.04 * hurt_w)));
            reach::turn(skel, p, SPINE1, about_x(0.06 * hurt_w));
            reach::turn(skel, p, NECK, about_x(-0.08 * hurt_w));
        }
        if !m.dead && m.load > 0.05 && !self.arms.on {
            // physical counterbalance from carried backpack and weapon weight (unarmed so weapon IK limits stay exact)
            let ld = m.load * (1.0 - self.crouch * 0.5);
            reach::turn(skel, p, SPINE0, about_x(0.048 * ld));
            reach::turn(skel, p, SPINE1, about_x(0.032 * ld));
            reach::turn(skel, p, NECK, about_x(-0.065 * ld));
            p.root.y -= 0.015 * ld;
        }
        if !m.dead && m.brake > 0.01 && !self.arms.on {
            // brief counter-lean and knee compression on hard stops
            let bk = m.brake;
            reach::turn(skel, p, SPINE0, about_x(-0.08 * bk));
            p.root.y -= 0.035 * bk;
        }
        if !self.arms.on && m.look_pitch.abs() > 0.002 && !m.dead {
            rig::look_pitch(skel, p, m.look_pitch * 0.7);
        }
        if m.air_drop > 0.01 && !m.dead && !self.airborne() && !self.vaulting() {
            // airborne drop: slight tuck and arms raised for balance
            let ad = m.air_drop;
            reach::turn(skel, p, ARM_L[0], about_z(0.55 * ad));
            reach::turn(skel, p, ARM_R[0], about_z(-0.55 * ad));
            reach::turn(skel, p, SPINE0, about_x(-0.12 * ad));
            for i in 0..2 {
                reach::turn(skel, p, LEGS[i][0], about_x(-0.28 * ad));
                reach::turn(skel, p, LEGS[i][1], about_x(0.45 * ad));
            }
        }
        let calm = m.calm;
        if calm > 0.001 && !self.mien.held {
            // from one leg to the other, and back
            let shift = sin(m.time * TWO_PI / 7.3) + 0.35 * sin(m.time * TWO_PI / 3.1);
            let side = shift.max(-1.0).min(1.0) * calm;
            p.root.x += 0.05 * side;
            p.root.y -= 0.0024 * (1.0 + side.abs()) * calm; // (little: the knees stay straight)
            reach::turn(skel, p, SPINE0, about_z(0.045 * side)); // the chest stays over the middle
            // a look to one side, then after a while to the other
            let t = m.time - (m.time / 11.0).floor() * 11.0;
            let look = pulse(t - 2.0, 0.6, 1.1, 0.7) - 0.8 * pulse(t - 7.0, 0.5, 0.9, 0.6);
            let look = if self.arms.on { look * 0.6 * (1.0 - self.arms.head.abs()).max(0.0) } else { look } * calm;
            reach::turn(skel, p, SPINE1, about_y(look * 0.14));
            reach::turn(skel, p, NECK, about_y(look * 0.3));
            reach::turn(skel, p, HEAD, about_y(look * 0.36).mul(about_x(0.07 * look.abs())));
        }
    }

    // The trunk, the legs and, for the fists, the arms of a blow. The arms of the rest are rig::hold's, after this.
    fn blows(&self, p: &mut Pose, forward: &mut [f32; 2], lifted: &mut [f32; 2]) {
        let m = &self.motion;
        let w = m.blow;
        if let Some(k) = &self.arms.key {
            // a weapon held or swung: the whole body is in its keys (strikes.rs)
            if !m.dead {
                let e = self.arms.weight * self.arms.kw;
                rig::brace(&self.skel, p, k, e);
                let free = (1.0 - smooth(self.speed / 40.0)) * (1.0 - self.crouch);
                forward[0] += k.step * e * free;
                lifted[0] += 0.07 * sin(((m.swung + LEAD + strikes::LAND - strikes::land(w)) / 0.11).max(0.0).min(1.0) * PI) * free * e;
            }
            return;
        }
        if w != weapon::FISTS || m.swung > 1.0 || m.dead {
            return;
        }
        let r = m.swung + LEAD;
        let hit = smooth(r / 0.05); // there, when the rules say it lands
        let back = smooth((r - 0.1) / 0.26); // and snapped back
        let e = hit * (1.0 - back);
        if e <= 0.0 && r > 0.5 {
            return;
        }
        let skel = &self.skel;
        let jab = m.swings % 2 == 1;
        // the clip, its own time bent so that the arm is out at the third step
        let (clip, from, out, held, end) = if jab { (rigdata::CLIP_JAB, 4.0, 6.2, 9.0, 23.0) } else { (rigdata::CLIP_CROSS, 6.0, 9.0, 14.0, 28.0) };
        let frame = if r < 0.05 {
            from + (out - from) * (r / 0.05)
        } else if r < 0.1 {
            out + (held - out) * ((r - 0.05) / 0.05)
        } else {
            held + (end - held) * ((r - 0.1) / 0.24).min(1.0)
        };
        let mut c = Pose::new(rigdata::BONES);
        self.clips[clip].sample_once(frame / rigdata::CLIP_FPS, &mut c);
        // (from arms that hang it is a long way in three steps: evenly)
        p.layer(&c, &PUNCH, (r / 0.05).min(1.0) * (1.0 - smooth((r - 0.2) / 0.26)));
        // the trunk turns through it (the right shoulder comes forward with a turn to the left), leans and drives from the hips
        let (yaw, lean, drop, go) = (if jab { -0.16 } else { 0.32 }, 0.14, 0.05, 0.1);
        let twist = yaw * e;
        reach::turn(skel, p, 0, about_y(twist * 0.5));
        reach::turn(skel, p, SPINE1, about_y(twist * 0.4));
        reach::turn(skel, p, NECK, about_y(-twist * 0.7));
        reach::turn(skel, p, SPINE0, about_x(lean * e * 0.6));
        reach::turn(skel, p, SPINE2, about_x(lean * e * 0.4));
        reach::turn(skel, p, NECK, about_x(-lean * e * 0.6));
        reach::turn(skel, p, HEAD, about_x(-lean * e * 0.4));
        p.root.y -= drop * e;
        p.root.z += go * e;
        // a step into it, with the foot across from the striking hand, if the legs are not busy
        let free = 1.0 - smooth(self.speed / 40.0);
        let lead = if jab { 1 } else { 0 };
        forward[lead] += 0.27 * e * free;
        lifted[lead] += 0.07 * sin((r / 0.11).min(1.0) * PI) * free;
    }

    // A shot goes up the arm into the shoulder and the back.
    fn recoil(&self, p: &mut Pose) {
        let m = &self.motion;
        if m.shot > 0.6 || m.shot_force <= 0.0 || m.dead {
            return;
        }
        let t = m.shot + LEAD;
        let e = smooth(t / 0.04) * (1.0 - smooth((t - 0.05) / (0.18 + 0.2 * m.shot_force))) * m.shot_force;
        if e <= 0.0 {
            return;
        }
        let skel = &self.skel;
        reach::turn(skel, p, SPINE1, about_x(-0.09 * e));
        reach::turn(skel, p, SPINE2, about_y(-0.16 * e).mul(about_x(-0.11 * e)));
        reach::turn(skel, p, NECK, about_y(0.1 * e).mul(about_x(0.1 * e)));
        reach::turn(skel, p, HEAD, about_x(-0.07 * e));
        p.root.z -= 0.04 * e;
    }

    // Flinching away from what hurt.
    fn flinch(&self, p: &mut Pose) {
        let m = &self.motion;
        if m.dead {
            return;
        }
        let skel = &self.skel;
        for i in 0..HURTS {
            let h = m.hurts[i];
            if h.force <= 0.0 || h.t > 0.75 {
                continue;
            }
            let e = pulse(h.t, 0.07, 0.04, 0.5) * h.force;
            // the clips begin at the worst of it and come back; hard blows throw the head
            let clip = if h.force > 0.75 { rigdata::CLIP_HIT_HEAD } else { rigdata::CLIP_HIT_CHEST };
            let mut c = Pose::new(rigdata::BONES);
            self.clips[clip].sample_once((h.t - 0.07).max(0.0) * 0.8, &mut c);
            p.layer(&c, &UPPER, e);
            // bent away from it, the shoulder on that side going back
            let (front, side) = (h.from.z, h.from.x);
            reach::turn(skel, p, SPINE0, about_x(-0.2 * front * e).mul(about_z(0.2 * side * e)));
            reach::turn(skel, p, SPINE2, about_y(-0.42 * side * e).mul(about_x(-0.2 * front * e)).mul(about_z(0.12 * side * e)));
            reach::turn(skel, p, HEAD, about_x(-0.26 * front * e).mul(about_z(0.22 * side * e)));
            reach::turn(skel, p, ARM_L[0], about_z(0.35 * e));
            reach::turn(skel, p, ARM_R[0], about_z(-0.35 * e));
            // and knocked off the spot, the knees giving
            p.root.x -= side * 0.11 * e;
            p.root.z -= front * 0.11 * e;
            p.root.y -= 0.07 * e;
        }
        let w = pulse(m.wince, 0.15, 0.1, 0.4);
        if w > 0.0 {
            reach::turn(skel, p, SPINE2, about_x(0.1 * w));
            reach::turn(skel, p, HEAD, about_x(0.16 * w));
        }
    }

    // How high above the feet the gesture's place is, model metres.
    fn gesture_height(&self) -> f32 {
        ((self.motion.at[2] - self.z) as f32) / self.units_per_metre
    }

    // Down to it, round to it, head back for a drink.
    fn gesture_body(&self, p: &mut Pose) {
        let m = &self.motion;
        if m.gesture == Gesture::None || m.dead {
            return;
        }
        let e = m.gesture_weight();
        let skel = &self.skel;
        match m.gesture {
            Gesture::Take | Gesture::Work => {
                let to = self.to_model(m.at[0], m.at[1], m.at[2]);
                let turn = atan2(to.x, to.z.max(0.1)).max(-0.8).min(0.8);
                reach::turn(skel, p, SPINE1, about_y(turn * 0.4 * e));
                reach::turn(skel, p, SPINE2, about_y(turn * 0.4 * e));
                reach::turn(skel, p, NECK, about_y(turn * 0.2 * e));
                let h = self.gesture_height();
                if m.gesture == Gesture::Take {
                    // 1: on the floor, a crouch; 0: from table height on, a lean
                    let deep = 1.0 - smooth((h - 0.2) / 0.7);
                    let walking = 1.0 - 0.75 * smooth(self.speed / 60.0);
                    let stand = (1.0 - self.crouch) * walking;
                    p.root.y -= 0.55 * deep * e * stand;
                    p.root.z -= 0.04 * deep * e * stand;
                    let bend = 0.22 + 0.95 * deep;
                    reach::turn(skel, p, SPINE0, about_x(bend * 0.6 * e * walking));
                    reach::turn(skel, p, SPINE2, about_x(bend * 0.4 * e * walking));
                    reach::turn(skel, p, NECK, about_x(-0.2 * e));
                    if deep < 0.5 && h < 1.3 {
                        let mut c = Pose::new(rigdata::BONES);
                        self.clips[rigdata::CLIP_PICK_UP].sample_once(m.gesture_t * 1.9, &mut c);
                        p.layer(&c, &UPPER, e * 0.5);
                    }
                }
            }
            Gesture::Stow => {
                reach::turn(skel, p, HEAD, about_x(0.2 * e));
            }
            Gesture::Eat => {
                let swallow = e * (0.8 + 0.2 * sin(m.gesture_t * 9.0));
                reach::turn(skel, p, NECK, about_x(-0.1 * swallow));
                reach::turn(skel, p, HEAD, about_x(-0.22 * swallow));
            }
            Gesture::Bandage => {
                reach::turn(skel, p, SPINE2, about_x(0.12 * e));
                reach::turn(skel, p, HEAD, about_x(0.3 * e));
            }
            Gesture::None => {}
        }
    }

    // One hand (the left: the right has the weapon) or, for a bandage, both.
    fn gesture_hands(&self, p: &mut Pose) {
        let m = &self.motion;
        if m.gesture == Gesture::None || m.dead {
            return;
        }
        let e = m.gesture_weight();
        let skel = &self.skel;
        let shoulder_l = reach::bone_frame(skel, p, ARM_L[0]).0;
        let shoulder_r = reach::bone_frame(skel, p, ARM_R[0]).0;
        let middle = (shoulder_l + shoulder_r) * 0.5;
        let out = Vec3::new(0.7, -1.0, -0.25);
        let (to, hand) = match m.gesture {
            Gesture::Take | Gesture::Work => {
                let to = self.to_model(m.at[0], m.at[1], m.at[2]);
                // never through the body to what is behind it
                let to = Vec3::new(to.x, to.y, to.z.max(0.25));
                (to, (to - shoulder_l).normalized())
            }
            Gesture::Stow => {
                // to the hip, where the bag's strap is
                (Vec3::new(0.24, middle.y - 0.5, -0.02), Vec3::new(0.1, -1.0, 0.1).normalized())
            }
            Gesture::Eat => {
                let head = reach::bone_frame(skel, p, HEAD).0;
                (head + Vec3::new(0.03, -0.01, 0.13), Vec3::new(-0.5, 0.75, -0.2).normalized())
            }
            Gesture::Bandage => {
                // the right hand winds round the left forearm
                let a = m.gesture_t * TWO_PI * 2.2;
                let arm = middle + Vec3::new(0.02, -0.24, 0.3);
                let wound = arm + Vec3::new(-0.06 + 0.03 * sin(a * 0.5), 0.09 * sin(a), 0.09 * cos(a));
                let r = Reach { grip: wound - middle, hand: Vec3::new(0.9, -0.1, 0.3).normalized(), pole: Vec3::new(-0.7, -1.0, -0.25), palm: Vec3::ZERO };
                reach::arm(skel, p, ARM_R, middle, r, e);
                (arm, Vec3::new(-0.9, 0.05, 0.4).normalized())
            }
            Gesture::None => {
                return;
            }
        };
        // `to` is where the middle of the fist goes
        let r = Reach { grip: to - middle, hand: if hand.length_sq() > 0.0001 { hand } else { Vec3::new(0.0, 0.0, 1.0) }, pole: out, palm: Vec3::ZERO };
        reach::arm(skel, p, ARM_L, middle, r, e);
    }
}
