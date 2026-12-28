// statuepark_poses - any pose for the planar figures that are cast in stone (statues.rs): the trunk between hips and shoulders, a head that
// looks, legs and arms as chains of two bones that keep their lengths, feet flat or on their toes, hands that hold a shaft or lie open.
// Everything is in the artists' rest frame (cm, +Y up, +Z forward, the figure's left is +X). The figures themselves: statuepark_figures.rs.

use fang::math::{cos, sin, Vec3};

// The rest frame's joints (tools/planar/rig.py).
const HIP: [f32; 3] = [8.2, 85.9, 0.1];
const KNEE: [f32; 3] = [8.2, 49.0, -0.1];
const ANKLE: [f32; 3] = [8.2, 9.6, -3.3];
const BALL: [f32; 3] = [8.2, 0.0, 10.4]; // the foot turns about this when its heel is up
const SHOULDER: [f32; 3] = [17.7, 132.8, -6.0];
const ELBOW: [f32; 3] = [43.0, 132.8, -6.5];
const WRIST: [f32; 3] = [68.1, 132.8, -6.0];
const THIGH: f32 = 36.9;
const SHIN: f32 = 39.5;
const UPPER: f32 = 25.3;
const FORE: f32 = 25.1;
const PELVIS_Y: f32 = 86.0;
const AXIS_Z: f32 = -2.0; // the trunk turns about a line this far behind the figure's middle
const KNEE_HIGH: f32 = 5.6; // where the joint of a knee is that rests on the ground

pub const OPEN: u8 = 0;
pub const GRIP: u8 = 1; // round a shaft
pub const KNEE_HAND: u8 = 2; // open, on the knee of its side: `at` is from that knee

// A leg: its foot's ball on the ground, where its toes point (a turn to the left from forward), how far its heel is up, and where the knee
// is bent towards. A kneeling leg needs no ball and no knee: the knee goes to the ground under the hip and the foot behind it on its toes.
pub struct Leg {
    pub kneels: bool,
    pub ball: [f32; 3],
    pub turn: f32,
    pub heel: f32,
    pub knee: [f32; 3],
}

// A hand: where the wrist is (OPEN, KNEE_HAND) or the shaft's middle (GRIP); which way the fingers point; for an open hand the way its back looks, for a
// grip the shaft's direction towards the thumb. `curl` bends an open hand's fingers.
pub struct Hand {
    pub kind: u8,
    pub at: [f32; 3],
    pub fingers: [f32; 3],
    pub back: [f32; 3],
    pub curl: f32,
}

pub struct Arm {
    pub elbow: [f32; 3], // which way it is bent
    pub hand: Hand,
}

pub struct Spec {
    pub pelvis: [f32; 3],
    pub chest: [f32; 3], // the trunk leans from the pelvis towards this
    pub hips_turn: f32,
    pub chest_turn: f32,
    pub look: [f32; 3], // the head: turned to the left, bowed, tipped to its left shoulder
    pub legs: [Leg; 2], // left, right
    pub arms: [Arm; 2],
}

pub fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

pub fn a3(a: [f32; 3]) -> Vec3 {
    Vec3::new(a[0], a[1], a[2])
}

// Turned to the left about the upright line.
pub fn turned(p: Vec3, t: f32) -> Vec3 {
    v(p.x * cos(t) + p.z * sin(t), p.y, p.z * cos(t) - p.x * sin(t))
}

// `a` without what goes along the unit vector `n`, made one long.
fn across(a: Vec3, n: Vec3) -> Vec3 {
    (a - n * a.dot(n)).normalized()
}

// A bone as it stands: its upper joint, and where the rest frame's side and front have gone to.
#[derive(Clone, Copy)]
struct Bone {
    from: Vec3,
    to: Vec3,
    side: Vec3,
    front: Vec3,
    axis: Vec3,
}

// `p` turned as the shortest turn from the unit vector `from` to `to` turns it.
fn carried(from: Vec3, to: Vec3, p: Vec3) -> Vec3 {
    let k = from.cross(to);
    let c = from.dot(to);
    if c < -0.9 {
        return p;
    }
    p * c + k.cross(p) + k * (k.dot(p) / (1.0 + c))
}

// The joint in the middle of two bones that keep their lengths, bent towards `pole`; and where the second ends (short of `end` if out of reach).
fn chain(root: Vec3, end: Vec3, l1: f32, l2: f32, pole: Vec3) -> (Vec3, Vec3) {
    let line = end - root;
    let far = line.length();
    let d = far.max((l1 - l2).abs() + 0.5).min(l1 + l2 - 0.02);
    let u = line.normalized();
    let c = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d)).max(-1.0).min(1.0);
    let w = across(pole - root, u);
    (root + u * (l1 * c) + w * (l1 * (1.0 - c * c).max(0.0).sqrt()), root + u * d)
}

// The figure solved: where its joints are (in its own frame), and where it stands among others.
pub struct Rig {
    pub pos: Vec3,
    pub turn: f32,
    pub size: f32,
    pub spec: Spec,
    pub head_size: f32,
    pub short: f32, // the worst that a foot or a hand falls short of its place, cm
    up: Vec3,
    neck: Vec3,
    look: [Vec3; 3], // the head's side, up and front
    pub hips: [Vec3; 2],
    pub knees: [Vec3; 2],
    pub ankles: [Vec3; 2],
    pub balls: [Vec3; 2],
    pub shoulders: [Vec3; 2],
    pub elbows: [Vec3; 2],
    pub wrists: [Vec3; 2],
    thigh: [Bone; 2],
    shin: [Bone; 2],
    upper: [Bone; 2],
    fore: [Bone; 2],
    feet: [(f32, f32); 2], // turn and heel
}

const NONE: Bone = Bone { from: Vec3::ZERO, to: Vec3::ZERO, side: Vec3::ZERO, front: Vec3::ZERO, axis: Vec3::ZERO };

// The way from the ball of a foot with its heel up to a point of it at rest.
fn tipped(d: Vec3, heel: f32) -> Vec3 {
    v(d.x, d.y * cos(heel) - d.z * sin(heel), d.z * cos(heel) + d.y * sin(heel))
}

impl Rig {
    pub fn solve(spec: Spec, pos: Vec3, turn: f32, size: f32) -> Rig {
        let up = (a3(spec.chest) - a3(spec.pelvis)).normalized();
        let mut r = Rig {
            pos: pos, turn: turn, size: size, head_size: 1.07, short: 0.0, up: up, neck: Vec3::ZERO, look: [Vec3::ZERO; 3],
            hips: [Vec3::ZERO; 2], knees: [Vec3::ZERO; 2], ankles: [Vec3::ZERO; 2], balls: [Vec3::ZERO; 2],
            shoulders: [Vec3::ZERO; 2], elbows: [Vec3::ZERO; 2], wrists: [Vec3::ZERO; 2],
            thigh: [NONE; 2], shin: [NONE; 2], upper: [NONE; 2], fore: [NONE; 2], feet: [(0.0, 0.0); 2], spec: spec,
        };
        r.neck = r.trunk(v(0.0, 142.0, -1.0));
        // the head leans a little with the trunk, then turns, bows and tips
        let [yaw, bow, tip] = r.spec.look;
        let upright = (v(0.0, 1.0, 0.0) * 0.7 + up * 0.3).normalized();
        let front = across(turned(v(0.0, 0.0, 1.0), yaw), upright);
        let f = front * cos(bow) - upright * sin(bow);
        let u = upright * cos(bow) + front * sin(bow);
        let side = u.cross(f);
        r.look = [side * cos(tip) - u * sin(tip), u * cos(tip) + side * sin(tip), f];
        for i in 0..2 {
            let s = if i == 0 { 1.0 } else { -1.0 };
            r.leg(i, s);
            r.arm(i, s);
        }
        r
    }

    fn leg(&mut self, i: usize, s: f32) {
        let hip = self.trunk(v(HIP[0] * s, HIP[1], HIP[2]));
        let (kneels, turn, heel, ball, pole) = (self.spec.legs[i].kneels, self.spec.legs[i].turn, self.spec.legs[i].heel, a3(self.spec.legs[i].ball), a3(self.spec.legs[i].knee));
        let rest = v(0.0, ANKLE[1] - BALL[1], ANKLE[2] - BALL[2]);
        let (knee, ankle, pole) = if kneels {
            // the knee on the ground, forward of the hip as far as the thigh leaves; the shin back from it
            let ahead = turned(v(0.0, 0.0, 1.0), turn);
            let down = hip.y - KNEE_HIGH;
            let knee = v(hip.x, KNEE_HIGH, hip.z) + ahead * (THIGH * THIGH - down * down).max(0.0).sqrt();
            let high = tipped(rest, heel).y;
            let rise = high - KNEE_HIGH;
            let ankle = v(knee.x, high, knee.z) - ahead * (SHIN * SHIN - rise * rise).max(0.0).sqrt();
            self.short = self.short.max((down - THIGH).max(0.0));
            (knee, ankle, hip + ahead * 100.0 - v(0.0, 100.0, 0.0))
        } else {
            let want = ball + turned(tipped(rest, heel), turn);
            let (knee, ankle) = chain(hip, want, THIGH, SHIN, pole);
            self.short = self.short.max((want - ankle).length());
            (knee, ankle, pole)
        };
        self.hips[i] = hip;
        self.knees[i] = knee;
        self.ankles[i] = ankle;
        self.balls[i] = ankle - turned(tipped(rest, heel), turn);
        self.feet[i] = (turn, heel);
        // the leg's side from the plane it is bent in
        let line = (ankle - hip).normalized();
        let forward = across(pole - hip, line);
        let side = if kneels { turned(v(1.0, 0.0, 0.0), turn) } else { forward.cross(line) };
        let bone = |from: Vec3, to: Vec3| {
            let axis = (to - from).normalized();
            let side = across(side, axis);
            Bone { from: from, to: to, side: side, front: axis.cross(side), axis: axis }
        };
        self.thigh[i] = bone(hip, knee);
        self.shin[i] = bone(knee, ankle);
    }

    fn arm(&mut self, i: usize, s: f32) {
        let shoulder = self.trunk(v(SHOULDER[0] * s, SHOULDER[1], SHOULDER[2]));
        let hand = &self.spec.arms[i].hand;
        let want = if hand.kind == GRIP {
            // the wrist behind the shaft, on the side of the hand's back
            let d = a3(hand.back).normalized();
            let f = across(a3(hand.fingers), d);
            a3(hand.at) + f.cross(d) * (-s * 3.2) - f * 8.5
        } else if hand.kind == KNEE_HAND {
            self.knees[i] + a3(hand.at)
        } else {
            a3(hand.at)
        };
        let (elbow, wrist) = chain(shoulder, want, UPPER, FORE, a3(self.spec.arms[i].elbow));
        self.short = self.short.max((want - wrist).length());
        self.shoulders[i] = shoulder;
        self.elbows[i] = elbow;
        self.wrists[i] = wrist;
        let (u, f) = ((elbow - shoulder).normalized(), (wrist - elbow).normalized());
        let bent = u.cross(f) * (-s);
        // the up of the T-pose, carried over to the upper arm by the shortest turn (the bend of the elbow has the last word), and on to the
        // forearm by the turn at the elbow, so that the sleeve is not twisted there
        let y = carried(v(s, 0.0, 0.0), u, v(0.0, 1.0, 0.0));
        let up = across(bent * 2.0 + y * 0.45, u);
        let bone = |from: Vec3, to: Vec3, up: Vec3| {
            let along = (to - from).normalized();
            let up = across(up, along);
            Bone { from: from, to: to, side: up, front: (along * s).cross(up) * s, axis: along }
        };
        self.upper[i] = bone(shoulder, elbow, up);
        self.fore[i] = bone(elbow, wrist, carried(u, f, up));
    }

    pub fn trunk(&self, p: Vec3) -> Vec3 {
        let t = ((p.y - 90.0) / 35.0).max(0.0).min(1.0);
        let turn = self.spec.hips_turn + (self.spec.chest_turn - self.spec.hips_turn) * t;
        let side = across(turned(v(1.0, 0.0, 0.0), turn), self.up);
        let front = side.cross(self.up);
        a3(self.spec.pelvis) + self.up * (p.y - PELVIS_Y) + side * (p.x * 1.1) + front * ((p.z - AXIS_Z) * 1.1)
    }

    pub fn head(&self, p: Vec3) -> Vec3 {
        let d = (p - v(0.0, 144.6, 0.5)) * self.head_size;
        self.neck + self.look[1] * (d.y + 2.6) + self.look[0] * d.x + self.look[2] * d.z
    }

    // A point of a leg's or arm's bone; `y` and `z` as far from the bone's line as at rest, but for the width.
    fn along(b: &Bone, run: f32, side: f32, front: f32) -> Vec3 {
        b.from + b.axis * run + b.side * side + b.front * front
    }

    fn foot(&self, p: Vec3, i: usize, s: f32, toes: bool) -> Vec3 {
        let (turn, heel) = self.feet[i];
        let d = p - v(BALL[0] * s, BALL[1], BALL[2]);
        let d = if toes { d } else { tipped(d, heel) };
        self.balls[i] + turned(v(d.x * 1.05, d.y, d.z), turn)
    }

    fn hand(&self, p: Vec3, i: usize, s: f32) -> Vec3 {
        let hand = &self.spec.arms[i].hand;
        if hand.kind == GRIP {
            // the four fingers curl round the shaft, the thumb lies over them
            let d = a3(hand.back).normalized();
            let f = across(a3(hand.fingers), d);
            let n = f.cross(d) * (-s);
            let centre = a3(hand.at) + (self.wrists[i] - (a3(hand.at) + n * 3.2 - f * 8.5));
            let u = p.x.abs() - 77.2;
            let h = p.z + 6.0;
            let r = 3.15 + p.y - 132.8;
            if h > 4.7 {
                return centre + n * r + d * 4.5 + f * (u + 2.0);
            }
            let a = u.max(0.0) * 0.38;
            let radius = r + u.max(0.0) * 0.36;
            return centre + n * (radius * cos(a)) + d * h + f * (u.min(0.0) + 0.6 + radius * sin(a));
        }
        let f = a3(hand.fingers).normalized();
        let n = across(a3(hand.back), f);
        let t = f.cross(n) * s;
        let mut run = p.x * s - WRIST[0];
        let mut lift = p.y - WRIST[1];
        let u = run - 9.1;
        if u > 0.0 {
            let c = hand.curl * (u / 7.0);
            run = 9.1 + u * cos(c);
            lift -= u * sin(c);
        }
        self.wrists[i] + (f * run + n * lift + t * (p.z - WRIST[2])) * 1.06
    }

    // Where a point of the rest frame goes with one bone.
    fn bone(&self, p: Vec3, name: &str) -> Vec3 {
        let i = if p.x > 0.0 { 0 } else { 1 };
        let s = if p.x > 0.0 { 1.0 } else { -1.0 };
        match name {
            "Head" => self.head(p),
            "Neck" => self.trunk(p) * 0.5 + self.head(p) * 0.5,
            "LeftArm" | "RightArm" => Rig::along(&self.upper[i], (p.x * s - SHOULDER[0]) * 1.0, (p.y - SHOULDER[1]) * 1.1, (p.z - SHOULDER[2]) * 1.1),
            "LeftForeArm" | "RightForeArm" => Rig::along(&self.fore[i], p.x * s - ELBOW[0], (p.y - ELBOW[1]) * 1.1, (p.z - ELBOW[2]) * 1.1),
            "LeftHand" | "RightHand" => self.hand(p, i, s),
            "LeftUpLeg" | "RightUpLeg" => Rig::along(&self.thigh[i], HIP[1] - p.y, (p.x - HIP[0] * s) * 1.08, (p.z - HIP[2]) * 1.08),
            "LeftLeg" | "RightLeg" => Rig::along(&self.shin[i], KNEE[1] - p.y, (p.x - KNEE[0] * s) * 1.08, (p.z - KNEE[2]) * 1.08),
            "LeftFoot" | "RightFoot" => self.foot(p, i, s, false),
            "LeftToeBase" | "RightToeBase" => self.foot(p, i, s, true),
            _ => self.trunk(p),
        }
    }

    // The joint two bones share, if they do.
    fn shared(&self, p: Vec3, a: &str, b: &str) -> Option<Vec3> {
        let i = if p.x > 0.0 { 0 } else { 1 };
        let has = |one: &str, two: &str| (a.ends_with(one) && b.ends_with(two)) || (a.ends_with(two) && b.ends_with(one));
        if has("UpLeg", "LeftLeg") || has("UpLeg", "RightLeg") {
            Some(self.knees[i])
        } else if has("ForeArm", "LeftArm") || has("ForeArm", "RightArm") {
            Some(self.elbows[i])
        } else if has("ForeArm", "Hand") {
            Some(self.wrists[i])
        } else if has("Arm", "Spine2") {
            Some(self.shoulders[i])
        } else if has("UpLeg", "Hips") {
            Some(self.hips[i])
        } else {
            None
        }
    }

    // A point in the figure's own frame: between its two bones it turns round their joint and keeps its distance from it, so that a knee
    // or an elbow that is bent far does not fold flat. Nothing goes under the ground.
    fn own(&self, p: Vec3, bone: &str, other: &str, share: f32) -> Vec3 {
        let mut q = self.bone(p, bone);
        if share > 0.0 && bone != other {
            let w = self.bone(p, other);
            let mix = q + (w - q) * share;
            q = mix;
            if let Some(j) = self.shared(p, bone, other) {
                let d = mix - j;
                let long = (self.bone(p, bone) - j).length() * (1.0 - share) + (w - j).length() * share;
                let now = d.length();
                if now > 1.0 {
                    q = j + d * (long / now).min(1.25);
                }
            }
        }
        v(q.x, q.y.max(0.0), q.z)
    }

    // A point of a planar part, where the figures stand together.
    pub fn place(&self, p: Vec3, bone: &str, other: &str, share: f32) -> Vec3 {
        self.out(self.own(p, bone, other, share))
    }

    // From the figure's own frame to the one they stand in together, and back.
    pub fn out(&self, p: Vec3) -> Vec3 {
        self.pos + turned(p, self.turn) * self.size
    }

    pub fn back(&self, p: Vec3) -> Vec3 {
        turned(p - self.pos, -self.turn) * (1.0 / self.size)
    }

    // A direction of the figure's own frame.
    pub fn dir(&self, d: Vec3) -> Vec3 {
        turned(d, self.turn)
    }
}
