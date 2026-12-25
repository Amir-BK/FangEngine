// bikepose - what the figure does with a bicycle beside the seat itself (character.rs, pose_riding): the hands closed round the grips,
// and after coming off the going down and getting up (docs/design/vehicles.md, V2). Only the picture: no rule reads any of it, and where
// the figure is and when it may walk again are bikes.rs' and game.rs'.
//
// Poses are in the figure's model space: +Y up, +Z forward, +X its left, metres.

use fang::anim::{Pose, Skeleton};
use fang::math::{cos, sin, Mat4, Quat, Vec3};
use fang::skin::{SkinMesh, SoftMesh};

use crate::character::Character;
use crate::rigdata;
use crate::survive_held::{self, Reach, PALM};

const HAND_L: usize = 9;
const HAND_R: usize = 13;
const KNUCKLE: f32 = 0.06; // metres from the wrist: there the hand begins to curl,
const ROUND: f32 = 0.036;  // and so far off its palm's side is the middle of what it holds

// The way a hand lies on a bar (`side` 1 left, -1 right) and the way its palm looks: forward, a little down and in; down.
fn hand_on_bar(side: f32) -> (Vec3, Vec3) {
    let hand = Vec3::new(-0.2 * side, -0.3, 1.0).normalized();
    let down = Vec3::new(0.0, -1.0, 0.0);
    (hand, (down - hand * down.dot(hand)).normalized())
}

// The reach that puts a closed hand round `bar` (from the middle of the shoulders).
pub(crate) fn reach_bar(bar: Vec3, side: f32) -> Reach {
    let (hand, palm) = hand_on_bar(side);
    Reach { grip: bar + hand * (PALM - KNUCKLE) - palm * ROUND, hand: hand, pole: Vec3::new(side, -0.7, -0.3), palm: palm }
}

// How far the farther of the two reaches (the left first) is beyond its arm, metres; 0 or less: both are within.
pub(crate) fn short(skel: &Skeleton, pose: &Pose, reach: [Reach; 2]) -> f32 {
    let middle = survive_held::shoulders(skel, pose);
    let mut most = -1.0f32;
    for (i, arm) in [[7usize, 8, 9], [11, 12, 13]].iter().enumerate() {
        let shoulder = survive_held::bone_frame(skel, pose, arm[0]).0;
        let wrist = middle + reach[i].grip - reach[i].hand * PALM;
        let long = skel.rest_pos[arm[1]].length() + skel.rest_pos[arm[2]].length();
        most = most.max((wrist - shoulder).length() - (long - 0.012));
    }
    most
}

// A hand's bone: the way of its palm in the bone's own space (its +Y is along the hand).
fn palm_of(skel: &Skeleton, bone: usize) -> Vec3 {
    let p = skel.inverse_bind(bone).transform_dir(Vec3::new(0.0, -1.0, 0.0));
    let along = Vec3::new(0.0, 1.0, 0.0);
    (p - along * p.dot(along)).normalized()
}

// A point of the open hand, in its bone's space, curled: what is beyond the knuckles goes round the middle of the grip.
fn curl(at: Vec3, palm: Vec3) -> (Vec3, f32) {
    let past = at.y - KNUCKLE;
    if past <= 0.0 {
        return (at, 0.0);
    }
    let turn = (past / ROUND).min(3.6);
    let deep = at.dot(palm);
    let rest = at - Vec3::new(0.0, at.y, 0.0) - palm * deep;
    let r = ROUND - deep;
    (rest + Vec3::new(0.0, KNUCKLE + r * sin(turn), 0.0) + palm * (ROUND - r * cos(turn)), turn)
}

fn turned(n: Vec3, palm: Vec3, turn: f32) -> Vec3 {
    let along = Vec3::new(0.0, 1.0, 0.0);
    let (y, p) = (n.dot(along), n.dot(palm));
    n + along * (y * cos(turn) - p * sin(turn) - y) + palm * (y * sin(turn) + p * cos(turn) - p)
}

// Both hands of a figure's mesh closed round a bar.
pub(crate) fn close_soft(skel: &Skeleton, m: &mut SoftMesh) {
    for bone in [HAND_L, HAND_R] {
        let palm = palm_of(skel, bone);
        for i in 0..m.verts.len() {
            let v = &mut m.verts[i];
            if v.bone[0] as usize != bone {
                continue;
            }
            let (at, turn) = curl(v.at[0], palm);
            v.at[0] = at;
            v.normal[0] = turned(v.normal[0], palm, turn);
            if v.bone[1] as usize == bone {
                v.at[1] = at;
                v.normal[1] = v.normal[0];
            }
        }
    }
}

pub(crate) fn close_skin(skel: &Skeleton, m: &mut SkinMesh) {
    for bone in [HAND_L, HAND_R] {
        let palm = palm_of(skel, bone);
        for i in 0..m.positions.len() {
            if m.bones[i] as usize == bone {
                m.positions[i] = curl(m.positions[i], palm).0;
            }
        }
    }
}

fn smooth(t: f32) -> f32 {
    let u = t.max(0.0).min(1.0);
    u * u * (3.0 - 2.0 * u)
}

// The moments of coming off, as shares of bikes::DOWN: tipping, lying, on hands and knees, on one knee, and from there to standing.
const LIES: f32 = 0.2;
const STIRS: f32 = 0.38;
const ON_FOURS: f32 = 0.62;
const KNEELS: f32 = 0.8;

impl Character {
    // For the checks: how far the getting up has come, and where a point of a bone is drawn (renderer's units; the point in the bone's
    // space, metres). The head is bone 5.
    pub fn rising(&self) -> Option<f32> {
        self.rising
    }

    pub fn bone_point(&mut self, bone: usize, at: Vec3, ox: f64, oy: f64) -> Vec3 {
        let m = self.pose(ox, oy);
        m.transform_point(self.mats[bone].transform_point(at))
    }

    // And the middle of what a closed hand holds: `side` -1 the left one, 1 the right.
    pub fn hand_grip(&mut self, side: f32, ox: f64, oy: f64) -> Vec3 {
        let bone = if side < 0.0 { HAND_L } else { HAND_R };
        let at = Vec3::new(0.0, KNUCKLE, 0.0) + palm_of(&self.skel, bone) * ROUND;
        self.bone_point(bone, at, ox, oy)
    }

    // The pose on the way up, `t` 0 to 1, and the figure's matrix. It ends in what the figure would stand in without it.
    pub(crate) fn pose_rising(&mut self, t: f32, ox: f64, oy: f64) -> Mat4 {
        self.held = None;
        let mut stands = self.sidestep(&self.anim.pose);
        if self.crouch > 0.0 {
            self.apply_stealth(&mut stands);
        }
        let mut p = Pose::new(rigdata::BONES);
        if t < LIES {
            let a = self.tipping(&stands);
            let b = self.lying(&stands);
            Pose::blend(&a, &b, smooth(t / LIES), &mut p);
        } else if t < STIRS {
            p.copy_from(&self.lying(&stands));
        } else if t < ON_FOURS {
            let a = self.lying(&stands);
            let b = self.on_fours(&stands);
            Pose::blend(&a, &b, smooth((t - STIRS) / (ON_FOURS - STIRS)), &mut p);
        } else if t < KNEELS {
            let a = self.on_fours(&stands);
            let b = self.kneeling(&stands);
            Pose::blend(&a, &b, smooth((t - ON_FOURS) / (KNEELS - ON_FOURS)), &mut p);
        } else {
            let a = self.kneeling(&stands);
            Pose::blend(&a, &stands, smooth((t - KNEELS) / (1.0 - KNEELS)), &mut p);
        }
        self.skel.world(&p, &mut self.mats);
        let k = 0.01 * self.units_per_metre;
        let pos = Vec3::new(((self.x - ox) * 0.01) as f32, (self.drawn_z() * 0.01) as f32, ((self.y - oy) * 0.01) as f32);
        Mat4::trs(pos, Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), self.yaw + fang::math::PI), k)
    }

    // Going over: the whole figure on its way to the ground.
    fn tipping(&self, stands: &Pose) -> Pose {
        let mut p = Pose::new(rigdata::BONES);
        p.copy_from(stands);
        p.root.y *= 0.75;
        survive_held::turn(&self.skel, &mut p, 0, Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), 0.7));
        p
    }

    // On its side, the knees drawn up.
    fn lying(&self, stands: &Pose) -> Pose {
        let mut p = Pose::new(rigdata::BONES);
        p.copy_from(stands);
        p.root.y = 0.2;
        survive_held::turn(&self.skel, &mut p, 0, Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), 1.45));
        let x = Vec3::new(1.0, 0.0, 0.0);
        for (i, bone) in [14usize, 18].iter().enumerate() {
            survive_held::turn(&self.skel, &mut p, *bone, Quat::from_axis_angle(x, -0.6 - 0.4 * (i as f32)));
            survive_held::turn(&self.skel, &mut p, *bone + 1, Quat::from_axis_angle(x, 1.1));
        }
        survive_held::turn(&self.skel, &mut p, 14, Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), -0.35)); // the upper leg rests on the lower
        for bone in [7usize, 11] {
            survive_held::turn(&self.skel, &mut p, bone, Quat::from_axis_angle(x, -0.9));
        }
        p
    }

    // The trunk `lean` forward with the hips `high`, legs and arms to the points given (the left ones first).
    fn low(&self, stands: &Pose, high: f32, lean: f32, ankles: [Vec3; 2], hands: [Vec3; 2]) -> Pose {
        let mut p = Pose::new(rigdata::BONES);
        p.copy_from(stands);
        p.root.y = high;
        let x = Vec3::new(1.0, 0.0, 0.0);
        survive_held::turn(&self.skel, &mut p, 0, Quat::from_axis_angle(x, lean));
        survive_held::turn(&self.skel, &mut p, 4, Quat::from_axis_angle(x, -0.35 * lean));
        survive_held::turn(&self.skel, &mut p, 5, Quat::from_axis_angle(x, -0.3 * lean));
        for i in 0..2 {
            let side = if i == 0 { 1.0 } else { -1.0 };
            let first = if i == 0 { 14 } else { 18 };
            // the knee forward and down, the foot behind it along the ground
            let toes = if ankles[i].z < 0.0 { Vec3::new(0.0, -0.5, -1.0) } else { Vec3::new(0.0, -0.2, 1.0) };
            survive_held::pose_leg(&self.skel, &mut p, [first, first + 1, first + 2], ankles[i], toes, Vec3::new(0.15 * side, -0.3, 1.0));
        }
        let middle = survive_held::shoulders(&self.skel, &p);
        let mut o = survive_held::Overlay::none();
        o.on = true;
        o.weight = 1.0;
        o.rw = 1.0;
        o.lw = 1.0;
        let reach = |to: Vec3, side: f32| -> Reach { Reach { grip: to - middle, hand: Vec3::new(0.0, -0.3, 1.0), pole: Vec3::new(side, 0.2, -0.6), palm: Vec3::ZERO } };
        o.left = Some(reach(hands[0], 1.0));
        o.right = Some(reach(hands[1], -1.0));
        survive_held::pose_arms(&self.skel, &mut p, &o, [0.0; 2]);
        p
    }

    fn on_fours(&self, stands: &Pose) -> Pose {
        self.low(stands, 0.5, 1.3, [Vec3::new(0.13, 0.1, -0.42), Vec3::new(-0.13, 0.1, -0.42)], [Vec3::new(0.2, 0.06, 0.55), Vec3::new(-0.2, 0.06, 0.55)])
    }

    // One foot planted, a hand on that knee, the other hand down.
    fn kneeling(&self, stands: &Pose) -> Pose {
        self.low(stands, 0.6, 0.55, [Vec3::new(0.14, 0.09, 0.32), Vec3::new(-0.13, 0.1, -0.4)], [Vec3::new(0.16, 0.6, 0.34), Vec3::new(-0.26, 0.4, 0.25)])
    }
}
