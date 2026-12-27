// stance - how a figure stands that has nothing to do. The library's idle clip is a fighter's: knees bent, back round, arms off the body. A
// survivor who waits stands up straight with the arms hanging; the clip's own breath and sway go on, smaller. The zombies keep the clip,
// and so does whoever holds a weapon (Character::ease): the holds are made for that stand.

use fang::anim::{Clip, Pose, Skeleton};
use fang::math::{atan2, sin, Quat, Vec3, PI};

use crate::rig;
use crate::rigdata;
use crate::survive_held::{self, bone_frame, turn};

const CM: f32 = 0.01085; // a centimetre of the 180 cm figure in the skeleton's units
const UPRIGHT: f32 = 0.75; // how much of the clip's bend and turn is taken out of the back, the neck and the hips
const HIPS: f32 = 84.4; // their height, cm: a centimetre lower puts the knees six forward

const ARMS: [[usize; 3]; 2] = [[7, 8, 9], [11, 12, 13]];
const LEGS: [[usize; 3]; 2] = [[14, 15, 16], [18, 19, 20]];

// Turns a bone, and what hangs on it, so that `from` points along `to`.
fn aim(skel: &Skeleton, p: &mut Pose, bone: usize, from: Vec3, to: Vec3) {
    let (a, b) = (from.normalized(), to.normalized());
    let axis = a.cross(b);
    if axis.length() > 1e-5 {
        turn(skel, p, bone, Quat::from_axis_angle(axis.normalized(), atan2(axis.length(), a.dot(b))));
    }
}

// pose_leg leaves a limb a bend it never loses (rig::STRETCH), which is a crouch in a leg: here it is as long as it has to be.
fn straighten(skel: &Skeleton, p: &mut Pose, bones: [usize; 3], ankle: Vec3, toes: Vec3, pole: Vec3) {
    let at = |p: &Pose, b: usize| bone_frame(skel, p, b).0;
    let (hip, knee, foot) = (at(p, bones[0]), at(p, bones[1]), at(p, bones[2]));
    let (l1, l2) = ((knee - hip).length(), (foot - knee).length());
    let way = (ankle - hip).normalized();
    let d = (ankle - hip).length().min((l1 + l2) * 0.9995);
    let along = (l1 * l1 - l2 * l2 + d * d) / (2.0 * d);
    let out = (pole - way * pole.dot(way)).normalized();
    let bent = hip + way * along + out * (l1 * l1 - along * along).max(0.0).sqrt();
    aim(skel, p, bones[0], knee - hip, bent - hip);
    let (knee, foot) = (at(p, bones[1]), at(p, bones[2]));
    aim(skel, p, bones[1], foot - knee, hip + way * d - knee);
    let (foot, toe) = (at(p, bones[2]), at(p, bones[2] + 1));
    aim(skel, p, bones[2], toe - foot, toes);
}

pub fn relaxed(skel: &Skeleton, idle: &Clip) -> Clip {
    let mut c = Clip { fps: idle.fps, frames: idle.frames, bones: idle.bones, rot: Vec::new(), root: Vec::new() };
    for f in 0..idle.frames {
        let mut p = Pose { rot: Vec::new(), root: Vec3::ZERO };
        for b in 0..idle.bones {
            let q = rigdata::REST_ROT;
            let rest = Quat::new(q[b * 4], q[b * 4 + 1], q[b * 4 + 2], q[b * 4 + 3]);
            p.rot.push(idle.rot[f * idle.bones + b].nlerp(rest, UPRIGHT));
        }
        let was = idle.root[f];
        let first = idle.root[0];
        p.root = Vec3::new(was.x * 0.6, HIPS * CM + (was.y - first.y) * 0.15, -4.0 * CM + (was.z - first.z) * 0.5);
        let breath = sin(f as f32 / idle.frames as f32 * 2.0 * PI);
        for k in 0..2 {
            let s = if k == 0 { 1.0f32 } else { -1.0 };
            let upper = Vec3::new(s * (0.17 + 0.008 * breath), -1.0, -0.05).normalized();
            let fore = Vec3::new(s * 0.05, -1.0, 0.24 + 0.012 * breath).normalized();
            rig::bend(skel, &mut p, ARMS[k], upper, fore, Vec3::new(-1.0, 0.0, 0.0), 1.0);
            // the feet stay where they are, the left one a little ahead, the toes out
            let ankle = Vec3::new(s * 10.5, 9.6, if k == 0 { -0.5 } else { -4.5 }) * CM;
            let toes = Vec3::new(s * 3.2, -8.2, 13.3);
            let knee = Vec3::new(s * 0.2, 0.0, 1.0);
            survive_held::pose_leg(skel, &mut p, LEGS[k], ankle, toes, knee);
            straighten(skel, &mut p, LEGS[k], ankle, toes, knee);
        }
        for b in 0..idle.bones {
            c.rot.push(p.rot[b]);
        }
        c.root.push(p.root);
    }
    c
}
