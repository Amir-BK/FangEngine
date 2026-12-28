// rig - the rules of the player's skeleton when it holds and swings something: what a pose of a blow is, how the hands take hold of a
// haft, how far joints go, and how far the figure looks round before its feet have to turn. The poses themselves: strikes.rs.
// Checked by world/posecheck over every weapon, way of looking, gait and moment of a blow. Drawing only: nothing here is read by the rules.
//
// The rules: hands are placed from the CHEST, never from the camera, so arms cannot be dragged round the body; a grip out of reach
// brings the whole weapon nearer, so that no hand comes off it; a grip inside the body is moved out of it; the fists close round the
// haft, thumbs towards its head; the forearm takes its share of a wrist's roll; and the weapon is drawn where the fists have it.
//
// Model space as in motion.rs (+Y up, +Z forward, +X left, metres). A Key's places are (to the right, up, ahead) of the chest.

use fang::anim::{Pose, Skeleton};
use fang::math::{atan2, cos, sin, Quat, Vec3, PI};

use crate::reach::{bone_frame, point_palm, shoulders, turn, PALM};


const SPINE: [usize; 3] = [1, 2, 3];
const CHEST: usize = 3;
const NECK: usize = 4;
const HEAD: usize = 5;
const ARM_L: [usize; 3] = [7, 8, 9];
const ARM_R: [usize; 3] = [11, 12, 13];

pub const FISTS_APART: f32 = 0.1; // the left fist is this far behind the right one on a haft held in both
pub const STRETCH: f32 = 0.965; // of the arm's length, the farthest a wrist goes from its shoulder: an elbow never locks
const SLANT: f32 = 0.6; // how far a haft may lie along the hand (cosine): the wrist need not bend that much
const TIPPED: f32 = 0.5; // how much a hand leans to the little finger's side to keep the haft on the thumb's
const ROLL_MOST: f32 = 2.3; // how far a palm turns from where it rests, with the forearm, either way, radians,
const ROLL_STEP: f32 = 1.0; // and in one step of the game
const FOREARM_ROLL: f32 = 0.66; // of the wrist's roll, what the forearm takes
// the trunk as an upright ellipse round the spine: half its width and depth with an arm's thickness
pub const BODY_WIDE: f32 = 0.19;
pub const BODY_DEEP: f32 = 0.165;

const LOOK_CHEST: f32 = 0.42; // the most the chest turns after a look aside, radians,
const LOOK_HEAD: f32 = 0.85; // and the head on top of that
const NECK_MOST: f32 = 1.2; // however it came about, the most the head is turned on the chest
const LOOK_BACK: f32 = 2.0; // looking farther round than this the figure gives it up, and faces ahead again by
const LOOK_GONE: f32 = 2.9;

// One moment of a blow, or a way of holding: the weapon and the whole body with it.
#[derive(Clone, Copy)]
pub struct Key {
    pub t: f32,      // seconds from when it lands
    pub at: Vec3,    // the right fist from the middle of the shoulders: right, up, ahead
    pub dir: Vec3,   // the haft, towards its head
    pub edge: Vec3,  // where the weapon's own top is; a hatchet's blade is opposite
    pub hips: f32,   // turned to the left, radians
    pub chest: f32,  // ... on top of the hips
    pub lean: f32,   // bent forward
    pub side: f32,   // bent to the right
    pub sink: f32,   // the hips lower, metres
    pub right: f32,  // and moved
    pub ahead: f32,
    pub step: f32,   // the left foot forward, metres
}

pub const NUMBERS: usize = 18;

impl Key {
    pub fn from(n: &[f32; NUMBERS]) -> Key {
        Key {
            t: n[0],
            at: Vec3::new(n[1], n[2], n[3]),
            dir: Vec3::new(n[4], n[5], n[6]).normalized(),
            edge: Vec3::new(n[7], n[8], n[9]).normalized(),
            hips: n[10],
            chest: n[11],
            lean: n[12],
            side: n[13],
            sink: n[14],
            right: n[15],
            ahead: n[16],
            step: n[17],
        }
    }

    // All the numbers of a, b, c, ... each times its weight.
    fn sum(k: [&Key; 4], w: [f32; 4]) -> Key {
        let mut o = Key::from(&[0.0; NUMBERS]);
        for i in 0..4 {
            let (a, s) = (k[i], w[i]);
            o.t += a.t * s;
            o.at = o.at + a.at * s;
            o.dir = o.dir + a.dir * s;
            o.edge = o.edge + a.edge * s;
            o.hips += a.hips * s;
            o.chest += a.chest * s;
            o.lean += a.lean * s;
            o.side += a.side * s;
            o.sink += a.sink * s;
            o.right += a.right * s;
            o.ahead += a.ahead * s;
            o.step += a.step * s;
        }
        o.dir = unit(o.dir, k[1].dir);
        o.edge = unit(o.edge, k[1].edge);
        o
    }

    pub fn towards(&self, b: &Key, w: f32) -> Key {
        Key::sum([self, self, b, b], [0.0, 1.0 - w, w, 0.0])
    }
}

fn unit(v: Vec3, or: Vec3) -> Vec3 {
    if v.length_sq() > 0.0001 { v.normalized() } else { or }
}

// The moment `t` of a blow: through every key at speed, not from halt to halt.
pub fn moment(keys: &[[f32; NUMBERS]], t: f32) -> Key {
    let n = keys.len();
    let mut i = 0;
    while i + 2 < n && t >= keys[i + 1][0] {
        i += 1;
    }
    let b = Key::from(&keys[i]);
    let c = Key::from(&keys[(i + 1).min(n - 1)]);
    let len = (c.t - b.t).max(0.001);
    let u = ((t - b.t) / len).max(0.0).min(1.0);
    // a cubic whose speed at a key is that from the key before to the key after; still at both ends
    let first = i == 0;
    let last = i + 2 >= n;
    let a = if first { b } else { Key::from(&keys[i - 1]) };
    let d = if last { c } else { Key::from(&keys[i + 2]) };
    let (u2, u3) = (u * u, u * u * u);
    let mut m0 = (u3 - 2.0 * u2 + u) * len / (c.t - a.t).max(0.001);
    let mut m1 = (u3 - u2) * len / (d.t - b.t).max(0.001);
    if first {
        m0 = 0.0;
    }
    if last {
        m1 = 0.0;
    }
    let h0 = 2.0 * u3 - 3.0 * u2 + 1.0;
    let h1 = 3.0 * u2 - 2.0 * u3;
    Key::sum([&a, &b, &c, &d], [-m0, h0 - m1, h1 + m0, m1])
}

// ---- the body ---------------------------------------------------------------------------------------------------------------

fn about(axis: Vec3, a: f32) -> Quat {
    Quat::from_axis_angle(axis, a)
}
const X: Vec3 = Vec3 { x: 1.0, y: 0.0, z: 0.0 };
const Y: Vec3 = Vec3 { x: 0.0, y: 1.0, z: 0.0 };
const Z: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 1.0 };

// Which way the chest faces, to the left of the figure's own front.
pub fn facing(skel: &Skeleton, pose: &Pose) -> f32 {
    let front = skel.inverse_bind(CHEST).transform_dir(Z);
    let f = bone_frame(skel, pose, CHEST).1.rotate(front);
    atan2(f.x, f.z)
}

// The shares of chest and head in looking `yaw` to the left of where the figure faces. The feet do not turn with the camera; the
// rest of the way is the eyes'. Continuous all the way round.
pub fn look(yaw: f32) -> (f32, f32) {
    let far = yaw.abs();
    let keep = 1.0 - ((far - LOOK_BACK) / (LOOK_GONE - LOOK_BACK)).max(0.0).min(1.0);
    let keep = keep * keep * (3.0 - 2.0 * keep);
    let s = if yaw < 0.0 { -keep } else { keep };
    (s * (far * 0.4).min(LOOK_CHEST), s * (far * 0.6).min(LOOK_HEAD))
}

pub fn look_round(skel: &Skeleton, pose: &mut Pose, chest: f32, head: f32) {
    if chest != 0.0 {
        for i in 0..SPINE.len() {
            turn(skel, pose, SPINE[i], about(Y, chest / 3.0));
        }
    }
    if head != 0.0 {
        turn(skel, pose, NECK, about(Y, head * 0.4));
        turn(skel, pose, HEAD, about(Y, head * 0.6));
    }
}

// Distributes vertical look pitch (radians, up positive) smoothly across neck and head without disturbing arm/shoulder framing.
pub fn look_pitch(skel: &Skeleton, pose: &mut Pose, pitch: f32) {
    let p = pitch.max(-0.55).min(0.65);
    if p.abs() < 0.001 {
        return;
    }
    // Model space: rotation about +X leans forward (down), so looking UP uses -p.
    turn(skel, pose, NECK, about(X, -p * 0.42));
    turn(skel, pose, HEAD, about(X, -p * 0.58));
}

// The hips, the trunk and the head of a key, `w` of it; the feet are the caller's (motion.rs).
pub fn brace(skel: &Skeleton, pose: &mut Pose, k: &Key, w: f32) {
    turn(skel, pose, 0, about(Y, k.hips * w));
    for i in 0..SPINE.len() {
        turn(skel, pose, SPINE[i], about(Y, k.chest * w / 3.0));
    }
    // bent about the figure's own axes, low down first; the head stays up and on what is struck
    turn(skel, pose, SPINE[0], about(X, k.lean * w * 0.6).mul(about(Z, k.side * w * 0.5)));
    turn(skel, pose, SPINE[2], about(X, k.lean * w * 0.4).mul(about(Z, k.side * w * 0.5)));
    let back = -(k.hips + k.chest) * w;
    turn(skel, pose, NECK, about(Y, back * 0.42).mul(about(X, -k.lean * w * 0.5)));
    turn(skel, pose, HEAD, about(Y, back * 0.42).mul(about(X, -k.lean * w * 0.3)).mul(about(Z, -k.side * w * 0.6)));
    pose.root = pose.root + Vec3::new(-k.right, -k.sink, k.ahead) * w;
}

// ---- the hands --------------------------------------------------------------------------------------------------------------

// A place out of the trunk: `p` in the chest's axes about the spine, moved out to the nearest side if it is within.
fn clear(p: Vec3) -> Vec3 {
    let (x, z) = (p.x / BODY_WIDE, p.z / BODY_DEEP);
    let d = (x * x + z * z).sqrt();
    if d >= 1.0 || p.y > 0.06 || p.y < -0.6 {
        return p;
    }
    // ahead rather than back: hands are in front of one
    let z = z + (1.0 - d) * 0.8;
    let d = (x * x + z * z).sqrt().max(0.001);
    Vec3::new(x / d * BODY_WIDE, p.y, z / d * BODY_DEEP)
}

// One arm to a haft along `haft` with the middle of the fist at `fist`; `out` is +1 for the left arm, -1 for the right (its own side).
fn take(skel: &Skeleton, pose: &mut Pose, bones: [usize; 3], fist: Vec3, haft: Vec3, out: f32, front: Quat, w: f32, was: f32) -> f32 {
    let shoulder = bone_frame(skel, pose, bones[0]).0;
    let a = skel.rest_pos[bones[1]].length();
    let b = skel.rest_pos[bones[2]].length();
    // the elbow hangs down and out to its own side
    let pole = front.rotate(Vec3::new(0.62 * out, -1.0, -0.2));
    let mut hand = unit(fist - shoulder, Z);
    let mut elbow = shoulder;
    let mut hinge = X;
    let mut wrist = fist;
    for _i in 0..5 {
        wrist = fist - hand * PALM;
        let way = wrist - shoulder;
        let u = unit(way, Z);
        let d = way.length().max((a - b).max(b - a) + 0.02).min((a + b) * 0.998);
        let x = (a * a - b * b + d * d) / (2.0 * d);
        let h = (a * a - x * x).max(0.0).sqrt();
        let bent = unit(pole - u * pole.dot(u), Y);
        elbow = shoulder + u * x + bent * h;
        hinge = bent.cross(u);
        wrist = shoulder + u * d;
        // the hand goes on as the forearm does, but across the haft
        let fore = unit(wrist - elbow, Z);
        let along = fore.dot(haft);
        // (a haft that lies along the forearm leaves the fist on the thumb's side, which is the side the elbow bends to: the hand is
        // tipped the other way, to the little finger's)
        let away = fore.cross(hinge);
        let side = fore - haft * along + (away - haft * away.dot(haft)) * TIPPED;
        let side = unit(side, unit(away - haft * away.dot(haft), Z));
        let c = along.max(-SLANT).min(SLANT);
        hand = unit(hand + side * (1.0 - c * c).sqrt() + haft * c, side);
    }
    bend(skel, pose, bones, elbow - shoulder, wrist - elbow, hinge, w);
    // the thumb towards the haft's head: the palm's way follows
    let thumb = unit(haft - hand * haft.dot(hand), Y);
    let palm = if out > 0.0 { hand.cross(thumb) } else { thumb.cross(hand) };
    point_palm(skel, pose, bones[2], hand, palm, w);
    // the palm follows at the speed of a wrist, and never over the back: the fist stays where it is
    let r = roll(skel, pose, bones[2]);
    let to = r.max(was - ROLL_STEP).min(was + ROLL_STEP).max(-ROLL_MOST).min(ROLL_MOST);
    if to != r {
        pose.rot[bones[2]] = pose.rot[bones[2]].mul(about(Y, to - r)).normalized();
    }
    share_roll(skel, pose, bones);
    to
}

// The upper arm and the forearm along `upper` and `fore`, both rolled so that the elbow bends about `hinge` as an elbow does.
// (In the rest pose, arms out and palms down, the left one bends about straight down and the right one about straight up.)
pub(crate) fn bend(skel: &Skeleton, pose: &mut Pose, bones: [usize; 3], upper: Vec3, fore: Vec3, hinge: Vec3, w: f32) {
    let down = if bones[0] == ARM_L[0] { hinge } else { -hinge };
    point_palm(skel, pose, bones[0], upper, down, w);
    point_palm(skel, pose, bones[1], fore, down, w);
}

// What the hand is rolled about the forearm, from where it rests, partly taken by the forearm.
pub(crate) fn share_roll(skel: &Skeleton, pose: &mut Pose, bones: [usize; 3]) {
    let r = roll(skel, pose, bones[2]);
    let hand = pose.rot[bones[1]].mul(pose.rot[bones[2]]);
    pose.rot[bones[1]] = pose.rot[bones[1]].mul(about(Y, r * FOREARM_ROLL)).normalized();
    pose.rot[bones[2]] = pose.rot[bones[1]].conjugate().mul(hand).normalized();
}

pub fn roll(skel: &Skeleton, pose: &Pose, bone: usize) -> f32 {
    let q = skel.rest_rot[bone].conjugate().mul(pose.rot[bone]);
    let r = 2.0 * atan2(q.y, q.w);
    if r > PI { r - 2.0 * PI } else if r < -PI { r + 2.0 * PI } else { r }
}

// After everything else: the head no farther round than a neck lets it.
pub fn neck_limit(skel: &Skeleton, pose: &mut Pose) {
    let front = skel.inverse_bind(HEAD).transform_dir(Z);
    let f = bone_frame(skel, pose, HEAD).1.rotate(front);
    let off = atan2(f.x, f.z) - facing(skel, pose);
    let off = if off > PI { off - 2.0 * PI } else if off < -PI { off + 2.0 * PI } else { off };
    let over = if off > NECK_MOST { off - NECK_MOST } else if off < -NECK_MOST { off + NECK_MOST } else { 0.0 };
    if over != 0.0 {
        turn(skel, pose, NECK, about(Y, -over * 0.5));
        turn(skel, pose, HEAD, about(Y, -over * 0.5));
    }
}

// A weapon in the hands: its haft and its top, model space, and how far each palm is rolled (left, right), for the next step.
#[derive(Clone, Copy)]
pub struct Held {
    pub haft: Vec3,
    pub top: Vec3,
    pub rolls: [f32; 2],
}

// Both hands, or the right one, take hold of the weapon as `k` has it; `was`: the rolls of the step before.
pub fn hold(skel: &Skeleton, pose: &mut Pose, k: &Key, two: bool, w: f32, was: [f32; 2]) -> Held {
    let front = about(Y, facing(skel, pose));
    // (right, up, ahead) to the model's axes
    let to = |v: Vec3| front.rotate(Vec3::new(-v.x, v.y, v.z));
    let haft = to(k.dir).normalized();
    let edge = to(k.edge);
    let edge = unit(edge - haft * edge.dot(haft), Y);
    let middle = shoulders(skel, pose);
    let (sl, sr) = (bone_frame(skel, pose, ARM_L[0]).0, bone_frame(skel, pose, ARM_R[0]).0);
    let most = (skel.rest_pos[ARM_R[1]].length() + skel.rest_pos[ARM_R[2]].length()) * STRETCH;
    let mut grip = middle + to(k.at);
    for _i in 0..6 {
        let local = front.conjugate().rotate(grip - middle);
        let mut by = clear(local) - local;
        if two {
            let l = local - front.conjugate().rotate(haft * FISTS_APART);
            by = by + (clear(l) - l);
        }
        grip = grip + front.rotate(by);
        // as far as the arms go: the fist is a palm's length past the wrist, less for one that is held across
        for n in 0..(if two { 2 } else { 1 }) {
            let (s, p) = if n == 0 { (sr, grip) } else { (sl, grip - haft * FISTS_APART) };
            let way = p - s;
            let over = way.length() - (most + PALM * 0.75);
            if over > 0.0 {
                grip = grip - way.normalized() * over;
            }
        }
    }
    let mut rolls = was;
    rolls[1] = take(skel, pose, ARM_R, grip, haft, -1.0, front, w, was[1]);
    if two {
        rolls[0] = take(skel, pose, ARM_L, grip - haft * FISTS_APART, haft, 1.0, front, w, was[0]);
    }
    Held { haft: haft, top: edge, rolls: rolls }
}

// A small sway of a weapon that is held ready: breath, and the stride through the arms.
pub fn swayed(k: &Key, time: f32, phase: f32, pace: f32) -> Key {
    let mut o = *k;
    let turn = phase * 2.0 * PI;
    o.at.y += 0.006 * sin(time * 2.1) + 0.014 * pace * cos(turn * 2.0);
    o.at.x += 0.012 * pace * sin(turn);
    o.dir = unit(o.dir + Vec3::new(0.05 * pace * sin(turn), 0.04 * pace * cos(turn * 2.0), 0.03 * sin(time * 1.3)), o.dir);
    o
}
