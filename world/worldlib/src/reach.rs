// reach - arms and legs put where they have to be, on top of a clip: a hand to a grip, a foot to a pedal, a bone turned or pointed. What the hands
// hold in a fight, and how, is survive_held.rs.
//
// All in the model's space (+Y up, +Z forward, +X the figure's left), in model metres.

use fang::anim::{Pose, Skeleton};
use fang::math::{atan2, Quat, Vec3, PI};

use crate::rig::{self, Held, Key};

pub const UPPER_R: usize = 11;
pub const HAND_R: usize = 13;
const ARM_R: [usize; 3] = [11, 12, 13]; // upper arm, forearm, hand (rigdata::BONE_NAMES)
const ARM_L: [usize; 3] = [7, 8, 9];
const SHOULDER_L: usize = 6;
const SHOULDER_R: usize = 10;
const SPINE1: usize = 2;
const SPINE2: usize = 3;
const NECK: usize = 4;
const HEAD: usize = 5;

pub const PALM: f32 = 0.065; // from the wrist to the middle of the fist, model metres

// Where one hand goes: the middle of its fist from the middle of the shoulders, the way the hand points, the way the elbow goes,
// and the way the palm faces (ZERO skips palm roll alignment).
#[derive(Clone, Copy)]
pub struct Reach {
    pub grip: Vec3,
    pub hand: Vec3,
    pub pole: Vec3,
    pub palm: Vec3,
}

// Arms turned on top of the clip (Character::pose). `on` false: the clip as it is.
#[derive(Clone, Copy)]
pub struct Overlay {
    pub on: bool,
    pub twist: f32,  // the chest turned about the upright, left positive; the head still looks ahead
    pub lean: f32,   // cheek-weld head tilt toward the right shoulder when aiming long guns
    pub weight: f32, // 0: the clip, 1: the stance
    pub rw: f32,     // per-hand blend weights (0..1)
    pub lw: f32,
    pub key: Option<Key>, // a weapon with a haft, held or swung (rig.rs), and how much of it
    pub kw: f32,
    pub two: bool,
    pub chest: f32, // turned to the left after a look aside
    pub head: f32,
    pub pitch: f32, // vertical look-at pitch (radians, up positive)
    pub back: f32,  // the chest leant back, the head still level (radians): what is aimed has no room ahead
    pub right: Option<Reach>,
    pub left: Option<Reach>,
}

impl Overlay {
    pub fn none() -> Overlay {
        Overlay { on: false, twist: 0.0, lean: 0.0, weight: 0.0, rw: 0.0, lw: 0.0, key: None, kw: 0.0, two: false, chest: 0.0, head: 0.0, pitch: 0.0, back: 0.0, right: None, left: None }
    }
}

// The model-space rotation and position of bone `i` in `pose`.
pub(crate) fn bone_frame(skel: &Skeleton, pose: &Pose, i: usize) -> (Vec3, Quat) {
    let mut path = [0usize; 12];
    let mut n = 0;
    let mut k = i as i32;
    while k >= 0 && n < 12 {
        path[n] = k as usize;
        n += 1;
        k = skel.parents[k as usize];
    }
    let mut p = pose.root;
    let mut q = pose.rot[path[n - 1]];
    let mut m = n - 1;
    while m > 0 {
        m -= 1;
        let j = path[m];
        p = p + q.rotate(skel.rest_pos[j]);
        q = q.mul(pose.rot[j]);
    }
    (p, q)
}

// The rotation that takes the unit vector a onto the unit vector b.
fn between(a: Vec3, b: Vec3) -> Quat {
    let d = a.dot(b);
    if d < -0.999 {
        let side = a.cross(Vec3::new(1.0, 0.0, 0.0));
        let side = if side.length() < 0.01 { a.cross(Vec3::new(0.0, 0.0, 1.0)) } else { side };
        return Quat::from_axis_angle(side.normalized(), PI);
    }
    let c = a.cross(b);
    Quat::new(c.x, c.y, c.z, 1.0 + d).normalized()
}

// Bone `i` turned by `r`, a rotation in the model's space.
pub(crate) fn turn(skel: &Skeleton, pose: &mut Pose, i: usize, r: Quat) {
    if skel.parents[i] < 0 {
        pose.rot[i] = r.mul(pose.rot[i]).normalized();
        return;
    }
    let parent = bone_frame(skel, pose, skel.parents[i] as usize).1;
    pose.rot[i] = parent.conjugate().mul(r).mul(parent).mul(pose.rot[i]).normalized();
}

// Bone `i` pointed along `dir` (its own +Y), `weight` of the way.
pub(crate) fn point(skel: &Skeleton, pose: &mut Pose, i: usize, dir: Vec3, weight: f32) {
    let parent = bone_frame(skel, pose, skel.parents[i] as usize).1;
    let now = parent.mul(pose.rot[i]);
    let along = now.rotate(Vec3::new(0.0, 1.0, 0.0));
    let new = parent.conjugate().mul(between(along, dir.normalized())).mul(now).normalized();
    pose.rot[i] = pose.rot[i].nlerp(new, weight);
}

// Bone `i` pointed along `dir` (its own +Y) and rolled so its bind-pose palm points toward `palm`, `weight` of the way.
pub(crate) fn point_palm(skel: &Skeleton, pose: &mut Pose, i: usize, dir: Vec3, palm: Vec3, weight: f32) {
    if weight <= 0.001 {
        return;
    }
    let u = dir.normalized();
    let parent = bone_frame(skel, pose, skel.parents[i] as usize).1;
    let now = parent.mul(pose.rot[i]);
    let along = now.rotate(Vec3::new(0.0, 1.0, 0.0));
    let mut world_q = between(along, u).mul(now).normalized();
    if palm.length_sq() > 0.0001 {
        let local_palm = skel.inverse_bind(i).transform_dir(Vec3::new(0.0, -1.0, 0.0)).normalized();
        let cur_p = world_q.rotate(local_palm);
        let cur_proj = cur_p - u * cur_p.dot(u);
        let want_proj = palm - u * palm.dot(u);
        if cur_proj.length_sq() > 0.0001 && want_proj.length_sq() > 0.0001 {
            let a = cur_proj.normalized();
            let b = want_proj.normalized();
            let ang = atan2(a.cross(b).dot(u), a.dot(b));
            world_q = Quat::from_axis_angle(u, ang).mul(world_q).normalized();
        }
    }
    let new = parent.conjugate().mul(world_q).normalized();
    pose.rot[i] = pose.rot[i].nlerp(new, weight);
}

// Gently elevates and protracts the clavicle (LeftShoulder / RightShoulder) toward a target point so overhead swings,
// aims, and reaches look natural without hyper-extending the elbow.
pub(crate) fn shrug(skel: &Skeleton, pose: &mut Pose, shoulder_bone: usize, arm_bone: usize, target: Vec3, weight: f32) {
    if weight <= 0.001 {
        return;
    }
    let sh_pos = bone_frame(skel, pose, arm_bone).0;
    let d = target - sh_pos;
    if d.length_sq() < 0.0004 {
        return;
    }
    let u = d.normalized();
    let side = if shoulder_bone == SHOULDER_L { 1.0 } else { -1.0 };
    // Elevate gently when arm reaches up; slight protraction when reaching ahead/across
    let elev = ((u.y - 0.05).max(0.0) * 0.14).min(0.09) * weight;
    let fwd = ((u.z * 0.4 - u.x * side * 0.2).max(0.0) * 0.08).min(0.06) * weight;
    let chest_q = bone_frame(skel, pose, SPINE2).1;
    let r_elev = Quat::from_axis_angle(chest_q.rotate(Vec3::new(0.0, 0.0, 1.0)), side * elev);
    let r_fwd = Quat::from_axis_angle(chest_q.rotate(Vec3::new(0.0, 1.0, 0.0)), -side * fwd);
    turn(skel, pose, shoulder_bone, r_elev.mul(r_fwd));
}

// Two bones: the elbow is put where both reach, on the side `pole` says.
pub(crate) fn arm(skel: &Skeleton, pose: &mut Pose, bones: [usize; 3], middle: Vec3, to: Reach, weight: f32) {
    if weight <= 0.001 {
        return;
    }
    if bones[0] == ARM_L[0] || bones[0] == ARM_R[0] {
        let sh_bone = if bones[0] == ARM_L[0] { SHOULDER_L } else { SHOULDER_R };
        shrug(skel, pose, sh_bone, bones[0], middle + to.grip, weight);
    }
    let shoulder = bone_frame(skel, pose, bones[0]).0;
    let hand = to.hand.normalized();
    let wrist = middle + to.grip - hand * PALM;
    let a = skel.rest_pos[bones[1]].length();
    let b = skel.rest_pos[bones[2]].length();
    let way = wrist - shoulder;
    let d = way.length().max((a - b).max(b - a) + 0.01).min(a + b - 0.002);
    let u = way.normalized();
    let x = (a * a - b * b + d * d) / (2.0 * d);
    let h = (a * a - x * x).max(0.0).sqrt();
    let side = (to.pole - u * to.pole.dot(u)).normalized();
    let elbow = shoulder + u * x + side * h;
    if to.palm.length_sq() > 0.0001 {
        rig::bend(skel, pose, bones, elbow - shoulder, shoulder + u * d - elbow, side.cross(u), weight);
    } else {
        point(skel, pose, bones[0], elbow - shoulder, weight);
        let from = bone_frame(skel, pose, bones[1]).0;
        point(skel, pose, bones[1], shoulder + u * d - from, weight);
    }
    point_palm(skel, pose, bones[2], hand, to.palm, weight);
    if to.palm.length_sq() > 0.0001 {
        rig::share_roll(skel, pose, bones);
    }
}

// The point midway between the shoulders, which a Reach's grip is from.
pub fn shoulders(skel: &Skeleton, pose: &Pose) -> Vec3 {
    (bone_frame(skel, pose, ARM_L[0]).0 + bone_frame(skel, pose, ARM_R[0]).0) * 0.5
}

// A leg (thigh, shin, foot) bent so that the ankle is at `ankle`, the foot along `toes`, the knee towards `pole`.
pub fn pose_leg(skel: &Skeleton, pose: &mut Pose, bones: [usize; 3], ankle: Vec3, toes: Vec3, pole: Vec3) {
    let grip = ankle + toes.normalized() * PALM;
    arm(skel, pose, bones, Vec3::ZERO, Reach { grip: grip, hand: toes, pole: pole, palm: Vec3::ZERO }, 1.0);
}

// Returns the weapon with a haft as the fists have it; `rolls`: Held's of the step before.
pub fn pose_arms(skel: &Skeleton, pose: &mut Pose, o: &Overlay, rolls: [f32; 2]) -> Option<Held> {
    let up = Vec3::new(0.0, 1.0, 0.0);
    rig::look_round(skel, pose, o.chest, o.head);
    rig::look_pitch(skel, pose, o.pitch);
    if o.back != 0.0 {
        let b = o.back * o.weight;
        let half = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), -b * 0.5);
        turn(skel, pose, SPINE1, half);
        turn(skel, pose, SPINE2, half);
        turn(skel, pose, NECK, Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), b * 0.8));
    }
    if o.twist != 0.0 {
        let half = Quat::from_axis_angle(up, o.twist * o.weight * 0.5);
        turn(skel, pose, SPINE1, half);
        turn(skel, pose, SPINE2, half);
        turn(skel, pose, NECK, Quat::from_axis_angle(up, -o.twist * o.weight * 0.85));
    }
    if o.lean != 0.0 {
        let w = o.lean * o.weight;
        let tilt = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), -w).mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), w * 0.45));
        turn(skel, pose, HEAD, tilt);
    }
    let mut held = None;
    if let Some(k) = &o.key {
        held = Some(rig::hold(skel, pose, k, o.two, o.weight * o.kw, rolls));
    }
    let middle = (bone_frame(skel, pose, ARM_L[0]).0 + bone_frame(skel, pose, ARM_R[0]).0) * 0.5;
    if let Some(r) = o.right {
        arm(skel, pose, ARM_R, middle, r, o.weight * o.rw);
    }
    if let Some(r) = o.left {
        arm(skel, pose, ARM_L, middle, r, o.weight * o.lw);
    }
    held
}
