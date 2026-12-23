// survive_held - what one sees of a fight in the survival game: the arms posed on top of the clip (aiming, carrying, reloading,
// swinging), our own low-poly weapons, the muzzle flash, the puffs and the marks. Everything is built here in code. Owner: the
// fight slice. State and rules: survive_fight.rs.
//
// The arms work in the model's space (+Y up, +Z forward, +X the figure's left), in model metres; a weapon's own space has x along
// the barrel or haft from the middle of the fist, y up and z right, in game units (3 cm).

use fang::anim::{Pose, Skeleton};
use fang::batch::{Batch, MAT_LAMP, MAT_LIT, MAT_PLAIN};
use fang::color::Color;
use fang::math::{cos, sin, Quat, Vec3, PI, TWO_PI};
use survival::weapon;

pub const UPPER_R: usize = 11;
pub const HAND_R: usize = 13;
const ARM_R: [usize; 3] = [11, 12, 13]; // upper arm, forearm, hand (rigdata::BONE_NAMES)
const ARM_L: [usize; 3] = [7, 8, 9];
const SPINE1: usize = 2;
const SPINE2: usize = 3;
const NECK: usize = 4;

pub const PALM: f32 = 0.065; // from the wrist to the middle of the fist, model metres

// Where one hand goes: the middle of its fist from the middle of the shoulders, the way the hand points, the way the elbow goes.
#[derive(Clone, Copy)]
pub struct Reach {
    pub grip: Vec3,
    pub hand: Vec3,
    pub pole: Vec3,
}

// Arms turned on top of the clip (Character::pose). `on` false: the clip as it is.
#[derive(Clone, Copy)]
pub struct Overlay {
    pub on: bool,
    pub twist: f32,  // the chest turned about the upright, left positive; the head still looks ahead
    pub weight: f32, // 0: the clip, 1: the stance
    pub right: Option<Reach>,
    pub left: Option<Reach>,
}

impl Overlay {
    pub fn none() -> Overlay {
        Overlay { on: false, twist: 0.0, weight: 0.0, right: None, left: None }
    }
}

// The model-space rotation and position of bone `i` in `pose`.
fn bone_frame(skel: &Skeleton, pose: &Pose, i: usize) -> (Vec3, Quat) {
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
fn turn(skel: &Skeleton, pose: &mut Pose, i: usize, r: Quat) {
    let parent = bone_frame(skel, pose, skel.parents[i] as usize).1;
    pose.rot[i] = parent.conjugate().mul(r).mul(parent).mul(pose.rot[i]).normalized();
}

// Bone `i` pointed along `dir` (its own +Y), `weight` of the way.
fn point(skel: &Skeleton, pose: &mut Pose, i: usize, dir: Vec3, weight: f32) {
    let parent = bone_frame(skel, pose, skel.parents[i] as usize).1;
    let now = parent.mul(pose.rot[i]);
    let along = now.rotate(Vec3::new(0.0, 1.0, 0.0));
    let new = parent.conjugate().mul(between(along, dir.normalized())).mul(now).normalized();
    pose.rot[i] = pose.rot[i].nlerp(new, weight);
}

// Two bones: the elbow is put where both reach, on the side `pole` says.
fn arm(skel: &Skeleton, pose: &mut Pose, bones: [usize; 3], middle: Vec3, to: Reach, weight: f32) {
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
    point(skel, pose, bones[0], elbow - shoulder, weight);
    let from = bone_frame(skel, pose, bones[1]).0;
    point(skel, pose, bones[1], shoulder + u * d - from, weight);
    point(skel, pose, bones[2], hand, weight);
}

pub fn pose_arms(skel: &Skeleton, pose: &mut Pose, o: &Overlay) {
    let up = Vec3::new(0.0, 1.0, 0.0);
    if o.twist != 0.0 {
        let half = Quat::from_axis_angle(up, o.twist * o.weight * 0.5);
        turn(skel, pose, SPINE1, half);
        turn(skel, pose, SPINE2, half);
        turn(skel, pose, NECK, Quat::from_axis_angle(up, -o.twist * o.weight * 0.85));
    }
    let middle = (bone_frame(skel, pose, ARM_L[0]).0 + bone_frame(skel, pose, ARM_R[0]).0) * 0.5;
    if let Some(r) = o.right {
        arm(skel, pose, ARM_R, middle, r, o.weight);
    }
    if let Some(r) = o.left {
        arm(skel, pose, ARM_L, middle, r, o.weight);
    }
}

// ---- stances --------------------------------------------------------------------------------------------------------------

// What decides the stance.
#[derive(Clone, Copy)]
pub struct Holding {
    pub weapon: u8,
    pub aim: Vec3,   // where it shoots or strikes, a unit vector in the model's space
    pub raised: bool, // aiming, or just fired
    pub reload: f32, // how far a reload has come, 0..1; below 0: none
    pub swung: f32,  // seconds since the last blow
    pub swings: u32, // blows so far: the fists take turns
    pub shot: f32,   // seconds since the last shot
    pub upm: f32,    // game units to a model metre
}

#[derive(Clone, Copy)]
pub struct Stance {
    pub arms: Overlay,
    pub follow: bool, // the weapon is carried loose: the hand, as the clip swings it, turns it
    pub forward: Vec3, // else: the weapon's x and y, in the model's space
    pub up: Vec3,
}

// `v` without its part along the unit vector `n`, unit length.
fn across(v: Vec3, n: Vec3) -> Vec3 {
    let w = v - n * v.dot(n);
    if w.length() < 0.001 {
        return Vec3::new(1.0, 0.0, 0.0);
    }
    w.normalized()
}

// How long a blow of this weapon is seen.
pub fn swing_time(w: u8) -> f32 {
    (weapon::def(w).cooldown as f32).min(0.45)
}

struct Frame {
    right: Vec3,
    up: Vec3,
    front: Vec3,
}

impl Frame {
    fn at(&self, right: f32, up: f32, front: f32) -> Vec3 {
        self.right * right + self.up * up + self.front * front
    }
}

fn along(k: &[f32; 4], v: &[Vec3; 4], t: f32) -> Vec3 {
    let mut out = v[0];
    for i in 0..3 {
        if t >= k[i] {
            let s = ((t - k[i]) / (k[i + 1] - k[i])).min(1.0);
            out = v[i] + (v[i + 1] - v[i]) * s;
        }
    }
    out
}

fn reach(f: &Frame, grip: Vec3, hand: Vec3, out: f32) -> Option<Reach> {
    Some(Reach { grip: grip, hand: hand, pole: f.at(out, -1.0, -0.25) })
}

// Both hands on a long gun: `grip` the right hand's, the left one `fore` along it.
fn two_hands(f: &Frame, grip: Vec3, forward: Vec3, up: Vec3, fore: f32, lift: f32, twist: f32) -> Stance {
    let side = forward.cross(up).normalized();
    let left = grip + forward * fore + up * lift;
    let arms = Overlay { on: true, twist: twist, weight: 1.0, right: reach(f, grip, forward, 0.7), left: reach(f, left, (forward * 0.35 + side * 0.9 + up * 0.25).normalized(), -0.6) };
    Stance { arms: arms, follow: false, forward: forward, up: up }
}

fn gun_stance(h: Holding, flat: &Frame) -> Stance {
    let y = Vec3::new(0.0, 1.0, 0.0);
    let long = h.weapon == weapon::SHOTGUN || h.weapon == weapon::RIFLE || h.weapon == weapon::SMG || weapon::classic(h.weapon);
    let fore = (if h.weapon == weapon::SHOTGUN { 11.0 } else if h.weapon == weapon::SMG { 6.8 } else { 8.0 }) / h.upm;
    if h.reload >= 0.0 {
        let forward = flat.at(-0.45, 0.4, 0.75).normalized();
        let up = across(y, forward);
        let grip = flat.at(0.12, -0.2, 0.26);
        // the other hand goes back and forth with the rounds
        let work = 0.05 * sin(h.reload * TWO_PI * 3.0);
        let left = if weapon::classic(h.weapon) {
            let load = loading(h.weapon, h.reload);
            grip + (forward * load.x + up * load.y + forward.cross(up) * load.z) * (1.0 / h.upm)
        } else if h.weapon == weapon::SMG {
            // the magazine: out, down and a full one in
            grip + (forward * SMG_WELL - up * (3.6 + SMG_DROP * magazine_out(h.reload))) * (1.0 / h.upm)
        } else {
            grip + forward * (if long { 0.16 } else { 0.03 }) - up * (0.08 + work)
        };
        let arms = Overlay { on: true, twist: -0.15, weight: 1.0, right: reach(flat, grip, forward, 0.7), left: reach(flat, left, (forward + flat.right * 0.7).normalized(), -0.6) };
        return Stance { arms: arms, follow: false, forward: forward, up: up };
    }
    if h.raised {
        let f = h.aim;
        let r = across(flat.right, f);
        let u = r.cross(f).normalized();
        let kick = (1.0 - h.shot / 0.12).max(0.0);
        if long {
            let forward = (f + u * (0.09 * kick)).normalized();
            let grip = r * 0.26 - u * 0.01 + f * (0.22 - 0.05 * kick);
            let mut pose = two_hands(flat, grip, forward, across(u, forward), fore, -0.9 / h.upm, -0.55);
            let move_by = hand_motion(h, forward, pose.up);
            pose.arms.right = reach(flat, grip + move_by, forward, 0.7);
            return pose;
        }
        let forward = (f + u * (0.25 * kick)).normalized();
        let grip = r * 0.20 + u * 0.06 + f * (0.42 - 0.06 * kick);
        let cup = grip - u * 0.03 - r * 0.035;
        let arms = Overlay { on: true, twist: -0.15, weight: 1.0, right: reach(flat, grip, forward, 0.6), left: reach(flat, cup, (forward + r * 0.55).normalized(), -0.6) };
        return Stance { arms: arms, follow: false, forward: forward, up: across(u, forward) };
    }
    if long {
        // carried in the right hand at the side, muzzle forward, out and down (across the body it would be hidden from behind)
        let forward = flat.at(0.34, -0.36, 0.87).normalized();
        let arms = Overlay { on: true, twist: 0.0, weight: 1.0, right: reach(flat, flat.at(0.29, -0.44, 0.06), forward, 0.8), left: None };
        return Stance { arms: arms, follow: false, forward: forward, up: across(y, forward) };
    }
    Stance { arms: Overlay::none(), follow: true, forward: flat.front, up: y }
}

fn melee_stance(h: Holding, f: &Frame) -> Stance {
    let y = Vec3::new(0.0, 1.0, 0.0);
    let idle = Stance { arms: Overlay::none(), follow: true, forward: f.front, up: y };
    let t = h.swung / swing_time(h.weapon);
    if t >= 1.0 {
        return idle;
    }
    let weight = if t < 0.65 { 1.0 } else { 1.0 - (t - 0.65) / 0.35 };
    let k: [f32; 4] = [0.0, 0.3, 0.65, 1.0];
    if h.weapon == weapon::FISTS {
        // a straight punch, right and left in turn, the other fist by the chin
        let side = if h.swings % 2 == 1 { 1.0 } else { -1.0 };
        let way: [Vec3; 4] = [f.at(0.2 * side, -0.08, 0.2), f.at(0.05 * side, 0.02, 0.56), f.at(0.14 * side, -0.08, 0.34), f.at(0.2 * side, -0.18, 0.22)];
        let punch = along(&k, &way, t);
        let guard = f.at(-0.11 * side, -0.02, 0.22);
        let a = reach(f, punch, f.front, 0.6 * side);
        let b = reach(f, guard, f.at(0.2 * side, 0.8, 0.5).normalized(), -0.6 * side);
        let right = if side > 0.0 { a } else { b };
        let left = if side > 0.0 { b } else { a };
        let arms = Overlay { on: true, twist: -0.3 * side, weight: weight, right: right, left: left };
        return Stance { arms: arms, follow: true, forward: f.front, up: y };
    }
    let (grips, dirs, twist) = if h.weapon == weapon::BAT {
        // from over the right shoulder across to the left
        ([f.at(0.22, -0.02, 0.15), f.at(0.2, -0.08, 0.42), f.at(-0.13, -0.14, 0.3), f.at(-0.12, -0.24, 0.24)],
         [f.at(0.75, 0.55, -0.35), f.at(0.55, 0.15, 0.8), f.at(-0.95, 0.12, 0.15), f.at(-0.8, -0.2, 0.4)],
         [-0.6, 0.0, 0.6, 0.3])
    } else if h.weapon == weapon::HATCHET {
        // a chop from above
        ([f.at(0.25, 0.2, 0.08), f.at(0.17, -0.02, 0.45), f.at(0.14, -0.28, 0.38), f.at(0.16, -0.3, 0.3)],
         [f.at(0.15, 0.75, -0.65), f.at(0.0, 0.2, 1.0), f.at(-0.1, -0.65, 0.75), f.at(-0.1, -0.7, 0.7)],
         [-0.35, 0.0, 0.3, 0.15])
    } else {
        // a thrust
        ([f.at(0.22, -0.2, 0.12), f.at(0.24, -0.04, 0.52), f.at(0.17, -0.16, 0.28), f.at(0.2, -0.24, 0.2)],
         [f.at(0.0, 0.0, 1.0), f.at(-0.12, 0.0, 1.0), f.at(0.0, -0.1, 1.0), f.at(0.0, -0.3, 1.0)],
         [-0.25, 0.3, 0.1, 0.0])
    };
    let grip = along(&k, &grips, t);
    let forward = along(&k, &dirs, t).normalized();
    let mut bend = twist[0];
    for i in 0..3 {
        if t >= k[i] {
            bend = twist[i] + (twist[i + 1] - twist[i]) * ((t - k[i]) / (k[i + 1] - k[i])).min(1.0);
        }
    }
    let hand = across(f.at(0.0, -0.2, 1.0), forward);
    let left = if h.weapon == weapon::BAT {
        reach(f, grip - forward * 0.07, hand, -0.6)
    } else {
        None
    };
    let arms = Overlay { on: true, twist: bend, weight: weight, right: reach(f, grip, hand, 0.7), left: left };
    Stance { arms: arms, follow: false, forward: forward, up: across(y, forward) }
}

pub fn stance(h: Holding) -> Stance {
    let y = Vec3::new(0.0, 1.0, 0.0);
    let front = across(h.aim, y);
    let flat = Frame { right: front.cross(y).normalized(), up: y, front: front };
    if weapon::def(h.weapon).gun {
        gun_stance(h, &flat)
    } else {
        melee_stance(h, &flat)
    }
}

// The x and y of a weapon carried loose in a hand that points along `hand`, with the figure facing `front` (all unit vectors).
pub fn carried(w: u8, hand: Vec3, front: Vec3) -> (Vec3, Vec3) {
    if w == weapon::PISTOL {
        return (hand, across(front, hand));
    }
    // a haft or a blade hangs from the fist, tipped forward and out: seen beside the leg, not hidden behind the body
    let out = front.cross(Vec3::new(0.0, 1.0, 0.0)).normalized();
    let f = (hand * 0.75 + front * 0.45 + out * 0.5).normalized();
    (f, across(front, f))
}

// Where the muzzle is in a gun's own space (x, y); (0, 0) for anything else.
pub fn muzzle(w: u8) -> (f32, f32) {
    match w {
        weapon::PISTOL => (4.8, 1.6),
        weapon::SHOTGUN => (24.0, 1.7),
        weapon::SMG => (12.6, 1.35),
        weapon::RIFLE => (25.0, 1.2),
        weapon::MOSIN => (30.5, 1.3),
        weapon::GARAND => (25.5, 1.3),
        weapon::WINCHESTER => (23.0, 1.3),
        _ => (0.0, 0.0),
    }
}

// ---- shapes ---------------------------------------------------------------------------------------------------------------

// A weapon's own space in a batch: the middle of the fist and the three axes, in renderer units.
#[derive(Clone, Copy)]
struct Space {
    o: Vec3,
    x: Vec3,
    y: Vec3,
    z: Vec3,
}

impl Space {
    fn at(&self, x: f32, y: f32, z: f32) -> Vec3 {
        self.o + (self.x * x + self.y * y + self.z * z) * 0.01
    }
}

fn quad(b: &mut Batch, p: [Vec3; 4], c: Color) {
    let i = b.add_vertex(p[0]);
    b.add_vertex(p[1]);
    b.add_vertex(p[2]);
    b.add_vertex(p[3]);
    b.add_quad(i, i + 1, i + 2, i + 3, c);
}

// A box from x0 to x1, y0 to y1, `w` to each side; its bottom slid `lean` along x, and at x1 it reaches from y2 to y3.
fn block(b: &mut Batch, s: Space, x0: f32, x1: f32, y0: f32, y1: f32, y2: f32, y3: f32, w: f32, lean: f32, c: Color) {
    let p = [s.at(x0 + lean, y0, -w), s.at(x1 + lean, y2, -w), s.at(x1 + lean, y2, w), s.at(x0 + lean, y0, w), s.at(x0, y1, -w), s.at(x1, y3, -w), s.at(x1, y3, w), s.at(x0, y1, w)];
    quad(b, [p[1], p[5], p[6], p[2]], c); // front
    quad(b, [p[0], p[3], p[7], p[4]], c); // back
    quad(b, [p[4], p[7], p[6], p[5]], c); // top
    quad(b, [p[0], p[1], p[2], p[3]], c); // bottom
    quad(b, [p[3], p[2], p[6], p[7]], c); // right
    quad(b, [p[0], p[4], p[5], p[1]], c); // left
}

fn slab(b: &mut Batch, s: Space, x0: f32, x1: f32, y0: f32, y1: f32, w: f32, c: Color) {
    block(b, s, x0, x1, y0, y1, y0, y1, w, 0.0, c);
}

// A six-sided rod along x at height y, from radius r0 at x0 to r1 at x1, closed at both ends.
fn rod(b: &mut Batch, s: Space, x0: f32, x1: f32, y: f32, z: f32, r0: f32, r1: f32, c: Color) {
    let n = 6;
    for k in 0..n {
        let a = TWO_PI * (k as f32) / (n as f32);
        let e = TWO_PI * ((k + 1) as f32) / (n as f32);
        let p = s.at(x0, y + cos(a) * r0, z + sin(a) * r0);
        let q = s.at(x0, y + cos(e) * r0, z + sin(e) * r0);
        let t = s.at(x1, y + cos(e) * r1, z + sin(e) * r1);
        let u = s.at(x1, y + cos(a) * r1, z + sin(a) * r1);
        quad(b, [p, q, t, u], c);
        b.add_tri_pts(s.at(x1, y, z), u, t, c);
        b.add_tri_pts(s.at(x0, y, z), q, p, c);
    }
}

// The weapon `w` with the middle of the fist at `o` (renderer units), its x along `forward` and its y along `up`.
pub fn build_weapon(b: &mut Batch, w: u8, o: Vec3, forward: Vec3, up: Vec3) {
    draw_action(b, w, o, forward, up, 10.0, -1.0, false);
}

pub fn draw_action(b: &mut Batch, w: u8, o: Vec3, forward: Vec3, up: Vec3, shot: f32, reload: f32, empty: bool) {
    let x = forward.normalized();
    let y = across(up, x);
    let s = Space { o: o, x: x, y: y, z: x.cross(y) };
    let steel = Color::rgb(74, 78, 86);
    let black = Color::rgb(40, 40, 44);
    let blade = Color::rgb(178, 182, 190);
    let wood = Color::rgb(132, 86, 50);
    let walnut = Color::rgb(96, 62, 40);
    let ash = Color::rgb(186, 142, 92);
    let tape = Color::rgb(58, 46, 40);
    b.mat = MAT_PLAIN;
    if weapon::classic(w) {
        classic(b, s, w, shot, reload, empty);
        return;
    }
    match w {
        weapon::PISTOL => {
            slab(b, s, -1.2, 4.8, 1.0, 2.2, 0.55, steel);
            slab(b, s, -0.9, 3.4, 0.4, 1.0, 0.45, black);
            block(b, s, -0.9, 0.6, -1.7, 0.5, -1.7, 0.5, 0.48, -0.7, black);
            slab(b, s, 0.6, 2.0, -0.2, 0.05, 0.18, black);
            slab(b, s, 1.8, 2.0, 0.0, 0.45, 0.18, black);
        }
        weapon::SHOTGUN => {
            block(b, s, -9.0, -2.8, -1.6, 0.9, -0.1, 1.7, 0.7, 0.0, wood);
            slab(b, s, -2.8, 4.0, 0.3, 2.2, 0.7, steel);
            block(b, s, -1.5, 0.3, -1.8, 0.4, -1.8, 0.4, 0.55, -0.8, wood);
            slab(b, s, 0.3, 2.2, -0.5, -0.25, 0.2, black);
            rod(b, s, 4.0, 24.0, 1.7, 0.0, 0.52, 0.52, steel);
            rod(b, s, 4.0, 20.0, 0.55, 0.0, 0.48, 0.48, black);
            slab(b, s, 8.0, 14.5, -0.15, 1.2, 0.85, wood);
        }
        weapon::SMG => {
            // a wire stock, the receiver with its bolt handle, a jacketed barrel and the magazine before the guard
            slab(b, s, -8.6, -2.6, 1.25, 1.6, 0.18, steel);
            block(b, s, -8.4, -2.6, -1.15, -0.8, 0.45, 0.8, 0.18, 0.0, steel);
            slab(b, s, -9.0, -8.4, -1.6, 1.75, 0.42, black);
            slab(b, s, -2.8, 5.6, 0.45, 2.1, 0.58, steel);
            slab(b, s, -2.2, 5.0, 2.1, 2.3, 0.3, black);
            block(b, s, -1.0, 0.5, -1.9, 0.5, -1.9, 0.5, 0.48, -0.6, black);
            slab(b, s, 0.5, 2.3, -0.35, -0.12, 0.18, black);
            slab(b, s, 1.3, 1.5, -0.12, 0.45, 0.12, black);
            slab(b, s, 2.5, 4.4, -0.5, 0.45, 0.5, black);
            slab(b, s, 5.6, 9.6, 0.65, 1.95, 0.55, black);
            rod(b, s, 9.6, 12.6, 1.35, 0.0, 0.34, 0.34, steel);
            slab(b, s, 9.0, 9.4, 1.95, 2.75, 0.14, black);
            slab(b, s, -2.0, -1.6, 2.3, 2.75, 0.3, black);
            let drop = if reload >= 0.0 { magazine_out(reload) } else { 0.0 };
            if drop < 0.97 {
                let y = -SMG_DROP * drop;
                block(b, s, SMG_WELL - 0.7, SMG_WELL + 0.7, y - 5.2, y - 0.3, y - 5.2, y - 0.3, 0.36, 0.5, steel);
            }
            // the bolt goes back and forth once a shot, and stays back on an empty magazine
            let t = shot / weapon::def(w).cooldown as f32;
            let back = if empty && reload < 0.0 { ramp(t, 0.0, 0.35) } else if reload >= 0.0 { 1.0 - ramp(reload, 0.84, 0.92) } else { ramp(t, 0.0, 0.35) - ramp(t, 0.4, 0.9) };
            slab(b, s, 3.6 - 2.4 * back, 4.2 - 2.4 * back, 1.4, 1.75, 1.15, blade);
        }
        weapon::RIFLE => {
            block(b, s, -10.0, -2.8, -2.0, 0.4, -0.5, 1.2, 0.6, 0.0, walnut);
            slab(b, s, -2.8, 4.0, 0.3, 1.6, 0.6, steel);
            block(b, s, -1.5, 0.3, -1.6, 0.4, -1.6, 0.4, 0.5, -0.7, walnut);
            block(b, s, 4.0, 13.0, 0.0, 1.0, 0.45, 1.1, 0.62, 0.0, walnut);
            rod(b, s, 4.0, 25.0, 1.2, 0.0, 0.4, 0.34, steel);
            rod(b, s, -1.8, 6.0, 2.8, 0.0, 0.55, 0.55, black);
            rod(b, s, 5.2, 7.2, 2.8, 0.0, 0.55, 0.85, black);
            slab(b, s, -0.6, 0.2, 1.6, 2.4, 0.25, black);
            slab(b, s, 3.2, 4.0, 1.6, 2.4, 0.25, black);
            slab(b, s, 0.9, 1.5, 0.9, 1.4, 1.3, steel);
        }
        weapon::BAT => {
            rod(b, s, -3.2, -2.5, 0.0, 0.0, 0.85, 0.85, ash);
            rod(b, s, -2.5, 5.0, 0.0, 0.0, 0.55, 0.55, tape);
            rod(b, s, 5.0, 15.0, 0.0, 0.0, 0.55, 1.2, ash);
            rod(b, s, 15.0, 23.8, 0.0, 0.0, 1.2, 1.35, ash);
            rod(b, s, 23.8, 24.8, 0.0, 0.0, 1.35, 0.8, ash);
        }
        weapon::KNIFE => {
            rod(b, s, -2.0, 1.5, 0.0, 0.0, 0.5, 0.5, black);
            slab(b, s, 1.5, 2.0, -0.95, 0.95, 0.45, steel);
            slab(b, s, 2.0, 6.0, -0.55, 0.75, 0.14, blade);
            block(b, s, 6.0, 8.0, -0.55, 0.75, 0.55, 0.75, 0.14, 0.0, blade);
        }
        weapon::HATCHET => {
            rod(b, s, -3.0, 11.0, 0.0, 0.0, 0.5, 0.55, wood);
            slab(b, s, 8.2, 10.8, -0.9, 0.9, 0.7, steel);
            slab(b, s, 8.4, 10.6, -2.2, -0.9, 0.35, steel);
            slab(b, s, 8.0, 11.0, -3.4, -2.2, 0.16, blade);
        }
        _ => {}
    }
}

// Everything added since triangle `from` gets one normal, whatever way it faces (a flame has no shaded side). It points back along
// the shot and up: the software renderer culls by the normal, and the shooter's camera is behind the muzzle, often below it.
fn flame(b: &mut Batch, from: usize, forward: Vec3) {
    let n = (Vec3::new(0.0, 0.5, 0.0) - forward).normalized();
    for t in from..b.normals.len() {
        b.normals[t] = n;
    }
}

// A flash at a muzzle (renderer units), pointing along `forward`. It shines of itself at night and lights nothing.
pub fn build_flash(b: &mut Batch, o: Vec3, forward: Vec3, size: f32) {
    let x = forward.normalized();
    let y = across(Vec3::new(0.0, 1.0, 0.0), x);
    let s = Space { o: o, x: x, y: y, z: x.cross(y) };
    let from = b.triangle_count();
    b.mat = MAT_LAMP + MAT_LIT;
    let outer = Color::rgb(255, 196, 70);
    let core = Color::rgb(255, 244, 186);
    for k in 0..3 {
        let a = PI * (k as f32) / 3.0;
        let cy = cos(a) * size;
        let cz = sin(a) * size;
        let c = if k == 0 { core } else { outer };
        let p = [s.at(0.0, 0.0, 0.0), s.at(size * 1.2, cy, cz), s.at(size * 3.0, 0.0, 0.0), s.at(size * 1.2, -cy, -cz)];
        quad(b, p, c);
        quad(b, [p[0], p[3], p[2], p[1]], c);
    }
    flame(b, from, x);
    b.mat = MAT_PLAIN;
}

// A small eight-sided lump: dust off a wall, a mark on a zombie.
pub fn build_lump(b: &mut Batch, o: Vec3, size: f32, c: Color) {
    let s = Space { o: o, x: Vec3::new(1.0, 0.0, 0.0), y: Vec3::new(0.0, 1.0, 0.0), z: Vec3::new(0.0, 0.0, 1.0) };
    let px = s.at(size, 0.0, 0.0);
    let mx = s.at(-size, 0.0, 0.0);
    let py = s.at(0.0, size, 0.0);
    let my = s.at(0.0, -size, 0.0);
    let pz = s.at(0.0, 0.0, size);
    let mz = s.at(0.0, 0.0, -size);
    b.mat = MAT_PLAIN;
    b.add_tri_pts(px, py, pz, c);
    b.add_tri_pts(pz, py, mx, c);
    b.add_tri_pts(mx, py, mz, c);
    b.add_tri_pts(mz, py, px, c);
    b.add_tri_pts(my, px, pz, c);
    b.add_tri_pts(my, pz, mx, c);
    b.add_tri_pts(my, mx, mz, c);
    b.add_tri_pts(my, mz, px, c);
}

// Timelines in fractions of the current shot or reload. Use the same curves for the hands and metalwork.
fn ramp(t: f32, a: f32, b: f32) -> f32 {
    let v = ((t - a) / (b - a)).max(0.0).min(1.0);
    v * v * (3.0 - 2.0 * v)
}

const SMG_WELL: f32 = 3.45; // where along the submachine gun its magazine is
const SMG_DROP: f32 = 6.0; // and how far down a hand takes it

// How far out of the gun the submachine gun's magazine is, 0 to 1, at `t` of a reload.
fn magazine_out(t: f32) -> f32 {
    ramp(t, 0.1, 0.35) - ramp(t, 0.5, 0.76)
}

fn cycle(w: u8, shot: f32, reload: f32, empty: bool) -> (f32, f32) {
    let t = shot / weapon::def(w).cooldown as f32;
    if w == weapon::GARAND {
        // Locks back after the last round.
        let back = if reload >= 0.0 {
            (if empty { 1.0 } else { ramp(reload, 0.0, 0.2) }) - ramp(reload, 0.72, 0.88)
        } else if empty {
            ramp(t, 0.0, 0.23)
        } else {
            ramp(t, 0.0, 0.23) - ramp(t, 0.29, 0.63)
        };
        return (0.0, back);
    }
    if w == weapon::WINCHESTER {
        let lever = if reload >= 0.0 { 0.0 } else { ramp(t, 0.14, 0.5) - ramp(t, 0.56, 0.94) };
        return (lever, lever);
    }
    if reload >= 0.0 {
        return (ramp(reload, 0.0, 0.1) - ramp(reload, 0.88, 1.0), ramp(reload, 0.1, 0.23) - ramp(reload, 0.74, 0.88));
    }
    (ramp(t, 0.14, 0.3) - ramp(t, 0.77, 0.91), ramp(t, 0.3, 0.5) - ramp(t, 0.56, 0.77))
}

pub fn hand_motion(h: Holding, f: Vec3, u: Vec3) -> Vec3 {
    if !h.raised || h.reload >= 0.0 || (h.weapon != weapon::MOSIN && h.weapon != weapon::WINCHESTER) {
        return Vec3::ZERO;
    }
    let (open, back) = cycle(h.weapon, h.shot, -1.0, false);
    let v = if h.weapon == weapon::MOSIN {
        let t = h.shot / weapon::def(h.weapon).cooldown as f32;
        let take = ramp(t, 0.04, 0.14) - ramp(t, 0.91, 1.0);
        (f * (1.7 - 3.6 * back) + u * (1.3 + 2.1 * sin(open * 1.28)) + f.cross(u) * (2.1 * cos(open * 1.28))) * take
    } else {
        f * (2.8 * (1.0 - cos(open * 1.05))) - u * (2.8 * sin(open * 1.05))
    };
    v * (1.0 / h.upm)
}

fn loading(w: u8, t: f32) -> Vec3 {
    if w == weapon::WINCHESTER {
        let feed = 0.5 + 0.5 * cos(t * TWO_PI * 7.0);
        return Vec3::new(3.6 - feed, -0.3 - 3.2 * feed, 1.0);
    }
    let height = ramp(t, 0.18, 0.34) - ramp(t, 0.4, 0.66);
    Vec3::new(4.9, 1.7 + 4.3 * height, -3.4 * (1.0 - ramp(t, 0.12, 0.36) + ramp(t, 0.67, 0.9)))
}

fn classic(b: &mut Batch, s: Space, w: u8, shot: f32, reload: f32, empty: bool) {
    let mosin = w == weapon::MOSIN;
    let lever = w == weapon::WINCHESTER;
    let wood = if mosin { Color::rgb(154, 77, 41) } else if lever { Color::rgb(178, 102, 46) } else { Color::rgb(111, 63, 38) };
    let iron = Color::rgb(49, 55, 64);
    let blue = Color::rgb(77, 87, 99);
    let silver = Color::rgb(162, 168, 171);
    let brass = Color::rgb(206, 153, 68);
    let end = muzzle(w).0;
    let fore = if mosin { 24.0 } else if lever { 14.0 } else { 21.0 };
    let (open, back) = cycle(w, shot, reload, empty);
    // Sloped comb, wrist, steel heel, fore-end and barrel bands.
    block(b, s, -10.7, -4.0, -3.2, 0.35, -1.3, 0.85, 0.72, 0.0, wood);
    block(b, s, -11.05, -10.7, -3.2, 0.35, -3.2, 0.35, 0.76, 0.0, iron);
    block(b, s, -4.0, 1.0, -1.3, 0.85, -0.45, 0.78, 0.61, 0.0, wood);
    block(b, s, 6.4, fore, -0.55, 1.2, 0.12, 1.25, 0.68, 0.0, wood);
    rod(b, s, 6.4, end, 1.3, 0.0, 0.45, 0.29, iron);
    if !lever {
        block(b, s, 8.4, fore, 1.15, 1.91, 1.15, 1.69, 0.56, 0.0, wood);
        slab(b, s, fore - 6.6, fore - 6.0, -0.23, 1.85, 0.73, blue);
    }
    slab(b, s, fore - 0.75, fore, -0.03, 1.75, 0.72, iron);
    slab(b, s, end - 1.35, end - 0.94, 1.54, 2.33, 0.15, blue);
    slab(b, s, 1.0, 6.4, -0.62, 0.99, 0.72, if lever { brass } else { wood });
    slab(b, s, 0.3, 6.7, 0.9, 1.35, 0.62, iron);
    slab(b, s, 1.54, 1.78, -1.32, -0.54, 0.12, iron);
    // Wrist pins, sling slots and the front sight base break up the long silhouette.
    let pin = Space { o: s.at(2.4, 0.22, 0.0), x: s.z, y: s.y, z: s.x * -1.0 };
    rod(b, pin, -0.76, 0.76, 0.0, 0.0, 0.145, 0.145, blue);
    rod(b, pin, -0.76, 0.76, 0.11, -3.22, 0.13, 0.13, iron);
    if mosin {
        slab(b, s, -9.6, -8.3, -1.37, -0.98, 0.746, brass);
        slab(b, s, -9.49, -8.41, -1.29, -1.06, 0.76, iron);
    }
    slab(b, s, end - 1.62, end - 0.72, 1.32, 1.8, 0.34, iron);
    // The bolt slides in its channel. The lever and the straight bolt handle have separate pivots.
    let slide = if mosin { 3.6 } else { 2.65 };
    let x = 1.7 - slide * back;
    rod(b, s, x - 0.8, x + 4.8, 1.4, 0.0, 0.52, 0.52, if mosin { silver } else { blue });
    if lever {
        rod(b, s, 6.4, end - 0.6, 0.57, 0.0, 0.36, 0.33, blue);
        slab(b, s, end - 3.0, end - 2.5, 0.18, 1.68, 0.42, iron);
        let a = open * 1.05;
        let loop_s = Space { o: s.at(2.9, -0.55, 0.0), x: s.x * cos(a) + s.y * sin(a), y: s.y * cos(a) - s.x * sin(a), z: s.z };
        slab(b, loop_s, -4.8, 0.0, -1.55, -1.26, 0.21, iron);
        slab(b, loop_s, -4.8, -4.45, -1.27, -0.12, 0.21, iron);
        slab(b, loop_s, -4.8, -0.1, -0.36, -0.1, 0.21, iron);
        slab(b, loop_s, -0.3, 0.0, -1.27, 0.1, 0.21, iron);
        block(b, s, 0.3, 0.8, 1.1, 2.35, 1.1, 2.35, 0.22, 0.6, iron);
    } else {
        slab(b, s, 0.5, 2.9, -1.73, -1.46, 0.24, iron);
        slab(b, s, 0.5, 0.78, -1.46, -0.45, 0.24, iron);
        slab(b, s, 2.65, 2.96, -1.52, -0.5, 0.24, iron);
        block(b, s, 2.7, 6.1, if mosin { -2.05 } else { -1.12 }, -0.55, -0.89, -0.55, 0.53, 0.0, iron);
        if mosin {
            let a = 1.28 * open;
            let bolt = Space { o: s.at(x, 1.4, 0.0), x: s.z * cos(a) + s.y * sin(a), y: s.y * cos(a) - s.z * sin(a), z: s.x * -1.0 };
            rod(b, bolt, 0.3, 2.1, 0.0, 0.0, 0.22, 0.17, silver);
            rod(b, bolt, 1.84, 2.52, 0.0, 0.0, 0.46, 0.38, blue);
            slab(b, s, 6.8, 8.3, 1.59, 2.12, 0.36, blue);
            slab(b, s, fore - 0.16, fore + 0.29, -0.02, 1.46, 0.36, blue);
            rod(b, s, fore - 0.2, end - 1.2, 0.17, 0.0, 0.12, 0.12, blue);
        } else {
            let op = Space { o: s.at(x + 3.4, 1.2, 0.91), x: s.x, y: s.y, z: s.z };
            slab(b, op, -0.45, 6.0, -0.48, -0.11, 0.18, blue);
            slab(b, op, -0.65, 0.25, -0.25, 0.58, 0.56, iron);
            slab(b, s, end - 1.6, end - 0.8, 0.16, 1.38, 0.4, iron);
            rod(b, s, fore, end - 0.65, 0.55, 0.0, 0.38, 0.35, blue);
            slab(b, s, -0.1, 0.95, 0.8, 2.32, 0.77, iron);
        }
    }
    if (lever && reload >= 0.0) || (reload > 0.18 && reload < 0.73) {
        let p = loading(w, reload);
        let clip = Space { o: s.at(p.x, p.y, p.z), x: s.x, y: s.y, z: s.z };
        if !lever {
            slab(b, clip, -1.05, -0.75, -0.75, 1.11, 0.58, blue);
            for i in 1..4 {
                rod(b, clip, -0.74, 0.95, (i as f32) * 0.47 - 0.75, 0.0, 0.22, 0.13, brass);
            }
        }
        rod(b, clip, -0.74, 0.95, -0.75, 0.0, 0.22, 0.13, brass);
    }
    let age = shot - (if mosin { 0.55 } else if lever { 0.31 } else { 0.05 });
    if age >= 0.0 && age < 0.5 && reload < 0.0 {
        let a = 14.0 * age;
        let eject = Space { o: s.at(4.1 - 7.0 * age, 2.0 + age * (39.0 - 140.0 * age), 0.8 + 28.0 * age), x: s.x * cos(a) + s.y * sin(a), y: s.y * cos(a) - s.x * sin(a), z: s.z };
        rod(b, eject, -0.65, 0.65, 0.0, 0.0, 0.2, 0.18, brass);
        if w == weapon::GARAND && empty {
            slab(b, eject, -1.5, 0.1, 1.5, 2.8, 0.46, blue);
        }
    }
}
