// survive_held - what one sees of a fight in the survival game: the arms posed on top of the clip (aiming, carrying, reloading,
// swinging), our own low-poly weapons, the muzzle flash, the puffs and the marks. Everything is built here in code. Owner: the
// fight slice. State and rules: survive_fight.rs.
//
// The arms work in the model's space (+Y up, +Z forward, +X the figure's left), in model metres; a weapon's own space has x along
// the barrel or haft from the middle of the fist, y up and z right, in game units (3 cm).

use fang::batch::{Batch, MAT_PLAIN};
use crate::mats::{MAT_LAMP, MAT_LIT};
use fang::color::Color;
use fang::math::{cos, sin, Vec3, PI, TWO_PI};
use survival::fit::{self, SLOTS};
use survival::item::{self, ItemId};
use survival::weapon;

pub use crate::reach::{pose_arms, pose_leg, shoulders, Overlay, Reach, HAND_R, PALM, UPPER_R};
use crate::character::{Boom, Character};
use crate::pumpgun;
use crate::rig;
use crate::shapes::pt;
use crate::solids::Here;
use crate::strikes;
use crate::survive::{EventKind, Step, Survival};

// ---- stances --------------------------------------------------------------------------------------------------------------

// What decides the stance.
#[derive(Clone, Copy)]
pub struct Holding {
    pub weapon: u8,
    pub aim: Vec3,    // where it shoots or strikes, a unit vector in the model's space
    pub raised: bool, // aiming, or just fired
    pub reload: f32,  // how far a reload has come, 0..1; below 0: none
    pub swung: f32,   // seconds since the last blow
    pub swings: u32,  // blows so far: the fists take turns
    pub met: bool,    // the last one met something
    pub shot: f32,    // seconds since the last shot
    pub upm: f32,     // game units to a model metre
    pub speed: f32,   // ground speed in game units/s
    pub sprint: bool, // sprinting
    pub crouch: f32,  // 0..1 stealth crouch
    pub phase: f32,   // stride cycle 0..1
    pub time: f32,    // elapsed seconds for subtle breathing
    pub on: [Option<ItemId>; SLOTS], // what is fitted to the gun
    pub close: f32, // 0..1, no room ahead (`drawn_in`, survive_room.rs): held upright by the shoulder
    pub give: f32, // model metres a gun comes back for want of room ahead (survive_room.rs)
    pub caught: (f32, f32), // seconds since a blow was stopped by something solid, below 0: it was not; and where in its way (survive_swing.rs)
}

// Beside the open door of a cupboard (`near`) what is in the hands is drawn in, and let out again after it: Holding::close from that of the
// step before.
pub fn drawn_in(close: f32, near: bool, dt: f32) -> f32 {
    if near { (close + dt / DRAW).min(1.0) } else { (close - dt / DRAW).max(0.0) }
}

pub(crate) const DRAW: f32 = 0.35; // seconds

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

#[derive(Clone, Copy)]
pub struct Stance {
    pub arms: Overlay,
    pub follow: bool,  // the weapon is drawn as the hand has it (nothing uses it now but an empty stance)
    pub forward: Vec3, // a gun's x and y, in the model's space; a weapon with a haft is drawn where the fists have it
    pub up: Vec3,
}

fn lerp_vec(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    a + (b - a) * t
}

fn lerp_reach(a: Reach, b: Reach, t: f32) -> Reach {
    let hand = lerp_vec(a.hand, b.hand, t);
    let pole = lerp_vec(a.pole, b.pole, t);
    let palm = lerp_vec(a.palm, b.palm, t);
    Reach {
        grip: lerp_vec(a.grip, b.grip, t),
        hand: if hand.length_sq() > 0.0001 { hand.normalized() } else { b.hand },
        pole: if pole.length_sq() > 0.0001 { pole.normalized() } else { b.pole },
        palm: if palm.length_sq() > 0.0001 { palm.normalized() } else { Vec3::ZERO },
    }
}

// Smoothly interpolates stances between frames so aiming, sprinting, reloading and carrying transition organically.
#[derive(Clone, Copy)]
pub struct StanceBlend {
    init: bool,
    cur: Stance,
}

impl StanceBlend {
    pub fn new() -> StanceBlend {
        StanceBlend {
            init: false,
            cur: Stance { arms: Overlay::none(), follow: true, forward: Vec3::new(0.0, 0.0, 1.0), up: Vec3::new(0.0, 1.0, 0.0) },
        }
    }

    pub fn reset(&mut self) {
        self.init = false;
        self.cur = Stance { arms: Overlay::none(), follow: true, forward: Vec3::new(0.0, 0.0, 1.0), up: Vec3::new(0.0, 1.0, 0.0) };
    }

    // `quick`: the least share of the way to the target taken in this step, for a blow (0: eased as usual).
    pub fn step(&mut self, target: Stance, dt: f32, snap: bool, quick: f32) -> Stance {
        if !self.init || snap {
            self.init = true;
            self.cur = target;
            return self.cur;
        }
        let k = (14.0 * dt).max(quick).min(1.0);
        let kf = (18.0 * dt).max(quick).min(1.0);
        if target.follow != self.cur.follow {
            self.cur.forward = target.forward;
            self.cur.up = target.up;
            self.cur.follow = target.follow;
        } else {
            let f = lerp_vec(self.cur.forward, target.forward, kf);
            self.cur.forward = if f.length_sq() > 0.0001 { f.normalized() } else { target.forward };
            let u = lerp_vec(self.cur.up, target.up, kf);
            self.cur.up = if u.length_sq() > 0.0001 { u.normalized() } else { target.up };
        }
        let tw = if target.arms.on { target.arms.weight } else { 0.0 };
        // a look round is slower than the hands
        let kl = (8.0 * dt).max(quick).min(1.0);
        let (chest, head, pitch) = if target.arms.on { (target.arms.chest, target.arms.head, target.arms.pitch) } else { (0.0, 0.0, 0.0) };
        self.cur.arms.chest += (chest - self.cur.arms.chest) * kl;
        self.cur.arms.head += (head - self.cur.arms.head) * kl;
        self.cur.arms.pitch += (pitch - self.cur.arms.pitch) * kl;
        let back = if target.arms.on { target.arms.back } else { 0.0 };
        self.cur.arms.back += (back - self.cur.arms.back) * k;
        match (self.cur.arms.key, target.arms.key) {
            (Some(a), Some(b)) => {
                self.cur.arms.key = Some(a.towards(&b, k));
                self.cur.arms.kw += (1.0 - self.cur.arms.kw) * k;
                self.cur.arms.two = target.arms.two;
            }
            (None, Some(b)) => {
                self.cur.arms.key = Some(b);
                self.cur.arms.kw = k;
                self.cur.arms.two = target.arms.two;
            }
            (Some(_), None) => {
                self.cur.arms.kw -= self.cur.arms.kw * k;
                if self.cur.arms.kw < 0.02 {
                    self.cur.arms.key = None;
                }
            }
            (None, None) => {}
        }
        self.cur.arms.weight += (tw - self.cur.arms.weight) * k;
        if target.arms.on {
            if !self.cur.arms.on {
                self.cur.arms.twist = target.arms.twist;
                self.cur.arms.lean = target.arms.lean;
                self.cur.arms.right = target.arms.right;
                self.cur.arms.left = target.arms.left;
                self.cur.arms.rw = 0.0;
                self.cur.arms.lw = 0.0;
                self.cur.arms.on = true;
            } else {
                self.cur.arms.twist += (target.arms.twist - self.cur.arms.twist) * k;
                self.cur.arms.lean += (target.arms.lean - self.cur.arms.lean) * k;
            }
            match (self.cur.arms.right, target.arms.right) {
                (Some(a), Some(b)) => {
                    self.cur.arms.right = Some(lerp_reach(a, b, k));
                    self.cur.arms.rw += (b_w(target.arms.rw) - self.cur.arms.rw) * k;
                }
                (None, Some(b)) => {
                    self.cur.arms.right = Some(b);
                    self.cur.arms.rw = k * b_w(target.arms.rw);
                }
                (Some(a), None) => {
                    self.cur.arms.rw += (0.0 - self.cur.arms.rw) * k;
                    self.cur.arms.right = if self.cur.arms.rw < 0.02 { None } else { Some(a) };
                }
                (None, None) => {
                    self.cur.arms.rw = 0.0;
                }
            }
            match (self.cur.arms.left, target.arms.left) {
                (Some(a), Some(b)) => {
                    self.cur.arms.left = Some(lerp_reach(a, b, k));
                    self.cur.arms.lw += (b_w(target.arms.lw) - self.cur.arms.lw) * k;
                }
                (None, Some(b)) => {
                    self.cur.arms.left = Some(b);
                    self.cur.arms.lw = k * b_w(target.arms.lw);
                }
                (Some(a), None) => {
                    self.cur.arms.lw += (0.0 - self.cur.arms.lw) * k;
                    self.cur.arms.left = if self.cur.arms.lw < 0.02 { None } else { Some(a) };
                }
                (None, None) => {
                    self.cur.arms.lw = 0.0;
                }
            }
        } else {
            self.cur.arms.twist += (0.0 - self.cur.arms.twist) * k;
            self.cur.arms.lean += (0.0 - self.cur.arms.lean) * k;
            if self.cur.arms.weight < 0.01 {
                self.cur.arms = Overlay::none();
            }
        }
        self.cur
    }
}

fn b_w(w: f32) -> f32 {
    if w <= 0.0 { 0.0 } else if w >= 1.0 { 1.0 } else { w }
}

// `v` without its part along the unit vector `n`, unit length.
fn across(v: Vec3, n: Vec3) -> Vec3 {
    let w = v - n * v.dot(n);
    if w.length() < 0.001 {
        return Vec3::new(1.0, 0.0, 0.0);
    }
    w.normalized()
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
            let s = ((t - k[i]) / (k[i + 1] - k[i])).max(0.0).min(1.0);
            let e = s * s * (3.0 - 2.0 * s);
            out = v[i] + (v[i + 1] - v[i]) * e;
        }
    }
    out
}

fn reach(f: &Frame, grip: Vec3, hand: Vec3, out: f32) -> Option<Reach> {
    Some(Reach { grip: grip, hand: hand, pole: f.at(out, -1.0, -0.25), palm: Vec3::ZERO })
}

fn reach_palm(f: &Frame, grip: Vec3, hand: Vec3, out: f32, palm: Vec3) -> Option<Reach> {
    let p = if palm.length_sq() > 0.0001 { palm.normalized() } else { Vec3::ZERO };
    Some(Reach { grip: grip, hand: hand, pole: f.at(out, -1.0, -0.25), palm: p })
}

// How a gun is held: with both hands on a long one, and how far along it the left hand is, in the gun's units (of a short one only the walk asks).
// survivalcheck walks all guns for a line here.
pub fn gun_hold(w: u8) -> Option<(bool, f32)> {
    Some(match w {
        weapon::PISTOL => (false, 9.5),
        weapon::SHOTGUN => (true, 11.2),
        weapon::RIFLE => (true, 9.5),
        weapon::MOSIN => (true, 12.5),
        weapon::GARAND => (true, 12.0),
        weapon::WINCHESTER => (true, 10.5),
        weapon::SMG => (true, 6.8),
        weapon::AK => (true, 8.0),
        weapon::CARBINE => (true, 7.6),
        weapon::REVOLVER => (false, 9.5),
        weapon::SAWN_OFF => (true, 4.4),
        weapon::CROSSBOW => (true, 7.0),
        _ => return None,
    })
}

fn fore_len(w: u8, upm: f32) -> f32 {
    let d = match gun_hold(w) {
        Some(h) => h.1,
        None => 9.5,
    };
    d / upm
}

// ---- where the parts sit, in a gun's own space -------------------------------------------------------------------------------

// A gun's sights' places: x of the sight along the gun, the top of the receiver it stands on, and how high the middle of a red dot's
// window and the axis of a scope are over the barrel's space. survive_sights looks along the last two.
#[derive(Clone, Copy)]
pub struct SightPlace {
    pub x: f32,
    pub top: f32,
    pub dot: f32,
    pub scope: f32,
}

pub fn sight_place(w: u8) -> Option<SightPlace> {
    let (x, top, dot, scope) = match w {
        weapon::PISTOL => (-0.5, 2.2, 3.05, 3.05),
        weapon::SHOTGUN => (0.8, 2.2, 3.2, 3.2),
        weapon::SMG => (0.5, 2.3, 3.3, 3.3),
        // (the Mosin's scope is high enough for its bolt's knob)
        weapon::MOSIN => (1.5, 1.9, 3.0, 3.2),
        weapon::GARAND => (2.2, 1.9, 2.95, 2.95),
        weapon::AK => (1.5, 2.1, 3.25, 3.4),
        weapon::CARBINE => (1.5, 1.9, 3.6, 3.3),
        weapon::CROSSBOW => (-0.3, 1.65, 3.3, 3.05),
        _ => return None,
    };
    Some(SightPlace { x: x, top: top, dot: dot, scope: scope })
}

// Where a foregrip hangs: along the gun, and the underside of the fore-end there.
pub fn grip_place(w: u8) -> Option<(f32, f32)> {
    Some(match w {
        weapon::SMG => (7.2, 0.65),
        weapon::AK => (8.2, 0.25),
        weapon::CARBINE => (7.7, 0.45),
        _ => return None,
    })
}

// How far under the fore-end the left fist is round a foregrip.
pub const GRIP_FIST: f32 = 1.35;

// Where a bipod's legs are hinged: along the gun, and under the fore-end or the barrel there.
pub fn bipod_place(w: u8) -> Option<(f32, f32)> {
    Some(match w {
        weapon::RIFLE => (12.6, 0.3),
        weapon::MOSIN => (19.5, -0.1),
        weapon::GARAND => (17.5, -0.2),
        weapon::AK => (11.0, 0.7),
        weapon::CARBINE => (11.0, 0.45),
        _ => return None,
    })
}

// How long a suppressor is past the barrel's end, and how thick it is.
pub fn can(w: u8) -> (f32, f32) {
    if w == weapon::PISTOL { (4.5, 0.55) } else { (6.0, 0.65) }
}

// Where the shot leaves a gun as it is fitted: the barrel's end, or the suppressor's.
pub fn muzzle_fitted(w: u8, on: [Option<ItemId>; SLOTS]) -> (f32, f32) {
    let (x, y) = muzzle(w);
    if on[fit::MUZZLE].is_some() { (x + can(w).0, y) } else { (x, y) }
}

// How far up a lying figure's hands point a gun that wants to point `rise` up: not below level with a bipod or the extended magazine to rest
// on, which would else be in the ground.
pub fn lie_rise(rise: f32, on: [Option<ItemId>; SLOTS]) -> f32 {
    if on[fit::RAIL] == Some(item::BIPOD) || on[fit::MAGAZINE].is_some() { rise.max(0.0) } else { rise }
}

// Where the left hand holds a long gun, from the right fist in the gun's own space: (along, up), in units of `upm`. `lift`: how far up it is
// under a bare fore-end.
fn left_hold(h: &Holding, lift: f32) -> (f32, f32) {
    match grip_place(h.weapon) {
        Some((x, y)) if h.on[fit::RAIL] == Some(item::FOREGRIP) => (x / h.upm, (y - GRIP_FIST) / h.upm),
        _ => (fore_len(h.weapon, h.upm), lift),
    }
}

// How hard a shot kicks the arms up.
fn kick_of(w: u8) -> f32 {
    match w {
        weapon::PISTOL => 1.5,
        weapon::GARAND | weapon::WINCHESTER => 1.4,
        weapon::REVOLVER => 2.2,
        weapon::SAWN_OFF => 2.4,
        weapon::AK => 1.5,
        weapon::CARBINE => 1.1,
        weapon::CROSSBOW => 0.6,
        _ => 1.8,
    }
}

// Both hands on a long gun: `grip` the right hand's, the left one `fore` along it.
fn two_hands(f: &Frame, grip: Vec3, forward: Vec3, up: Vec3, fore: f32, lift: f32, round: bool, twist: f32, lean: f32) -> Stance {
    let side = forward.cross(up).normalized();
    let left = grip + forward * fore + up * lift;
    let r_palm = -side;
    // (round a foregrip the palm faces across the gun, under a fore-end it faces up)
    let l_palm = if round { (side + up * 0.2).normalized() } else { (up * 0.85 + side * 0.45).normalized() };
    let l_hand = if round { forward * 0.7 + side * 0.55 + up * 0.15 } else { forward * 0.35 + side * 0.85 + up * 0.28 };
    let arms = Overlay {
        on: true,
        twist: twist,
        lean: lean,
        weight: 1.0,
        rw: 1.0,
        lw: 1.0,
        key: None,
        kw: 0.0,
        two: false,
        chest: 0.0,
        head: 0.0,
        pitch: 0.0,
        back: 0.0,
        right: reach_palm(f, grip, forward, 0.72, r_palm),
        left: reach_palm(f, left, l_hand.normalized(), -0.55, l_palm),
    };
    Stance { arms: arms, follow: false, forward: forward, up: up }
}

fn sway(h: Holding, scale: f32) -> (f32, f32, f32, f32) {
    let breath_y = 0.005 * sin(h.time * 2.1);
    let breath_x = 0.0025 * cos(h.time * 1.05);
    let move_k = (h.speed / 185.0).max(0.0).min(1.3);
    let bob_x = 0.011 * move_k * sin(h.phase * TWO_PI);
    let bob_y = 0.012 * move_k * cos(h.phase * TWO_PI * 2.0);
    let sx = (breath_x + bob_x) * scale;
    let sy = (breath_y + bob_y) * scale;
    let syaw = 0.025 * move_k * sin(h.phase * TWO_PI) * scale;
    let spitch = 0.020 * move_k * cos(h.phase * TWO_PI * 2.0) * scale;
    (sx, sy, syaw, spitch)
}

// A gun that has no room ahead (docs/design/arms.md, "No room for the gun"): first the chest leans back, then the hands come back until it is
// held at the hip, or before the breast. Farther it cannot come.
const LEAN: f32 = 0.07; // model metres that leaning back makes,
const LEAN_BACK: f32 = 0.26; // and how far the chest leans for it, radians
const HIP: f32 = 0.19; // from the shoulder to the hip, of a gun whose fore-end is as far out as a shotgun's (of a shorter one the left arm would be in the belly)
const BREAST: f32 = 0.21; // from the straight arms to the breast

// How far a gun can come back and still be shot, model metres; and how much of that with the cheek still on it.
pub fn most(w: u8) -> f32 {
    LEAN + if gun_hold(w).map_or(false, |g| g.0) { hip(w) } else { BREAST }
}

fn hip(w: u8) -> f32 {
    let fore = gun_hold(w).map_or(0.0, |g| g.1);
    (HIP - (11.2 - fore) * 0.026).max(0.07).min(HIP)
}

// Upright before the shoulder: the way of the gun, and the right fist.
fn upright(long: bool, flat: &Frame) -> (Vec3, Vec3) {
    if long { (flat.at(-0.10, 0.97, 0.20).normalized(), flat.at(0.12, -0.04, 0.26)) } else { (flat.at(-0.10, 0.93, 0.34).normalized(), flat.at(0.10, -0.10, 0.25)) }
}

fn gun_stance(h: Holding, flat: &Frame) -> Stance {
    let y = Vec3::new(0.0, 1.0, 0.0);
    let long = gun_hold(h.weapon).map_or(false, |g| g.0);
    let round = h.on[fit::RAIL] == Some(item::FOREGRIP) && grip_place(h.weapon).is_some();
    // back on the gun at the end of a reload
    let (fx, fy) = left_hold(&h, -0.4 / h.upm);
    if h.reload >= 0.0 {
        let t = h.reload.max(0.0).min(1.0);
        // (with no room ahead the muzzle goes up)
        let steep = lerp_vec(flat.at(-0.46, 0.34, 0.82).normalized(), flat.at(-0.34, 0.94, 0.05).normalized(), smooth(h.close));
        let forward = steep.normalized();
        let up = across(y, forward);
        let side = forward.cross(up).normalized();
        // (so far out that the left forearm clears the belly, farther where it comes across to a short gun)
        let grip = flat.at(0.14, -0.21 + 0.03 * h.crouch + 0.06 * smooth(h.close), if long { 0.25 } else { 0.27 } + 0.07 * smooth(h.close));
        let left = if weapon::one_pull(h.weapon) {
            let load = loading(h.weapon, t, h.on[fit::SIGHT].is_some());
            grip + (forward * load.x + up * load.y + side * load.z) * (1.0 / h.upm)
        } else if let Some((well, low)) = magazine_of(h.weapon) {
            // the magazine: out, down and a full one in
            let low = if h.on[fit::MAGAZINE].is_some() { low + LONG_MAGAZINE } else { low };
            grip + (forward * well - up * (low + SMG_DROP * magazine_out(h.reload))) * (1.0 / h.upm)
        } else if h.weapon == weapon::SHOTGUN {
            // shell-by-shell motion from hip pouch up into underside loading gate (3 shells) then back to pump fore-end
            if t < 0.85 {
                let s = (t / 0.85) * 3.0;
                let f = s - s.floor();
                let lift = sin(f * PI);
                grip + forward * (0.09 + 0.04 * lift) - up * (0.14 - 0.13 * lift) - side * (0.07 * (1.0 - lift))
            } else {
                let u = (t - 0.85) / 0.15;
                let a = grip + forward * 0.09 - up * 0.02;
                let b = grip + forward * fx + up * fy;
                lerp_vec(a, b, u)
            }
        } else if long {
            // staged 4-phase magazine swap: magwell -> hip pouch -> insert fresh mag -> back to fore-end
            let mag = grip + forward * 0.11 - up * 0.05;
            let pouch = grip + forward * 0.03 - up * 0.21 - side * 0.08;
            let fore_pt = grip + forward * fx + up * fy;
            let k: [f32; 4] = [0.0, 0.32, 0.68, 1.0];
            let v: [Vec3; 4] = [mag, pouch, mag, fore_pt];
            along(&k, &v, t)
        } else {
            // pistol magazine swap from left hip into grip
            let mag = grip - up * 0.06 - side * 0.02;
            let pouch = grip - up * 0.22 - side * 0.10;
            let k: [f32; 4] = [0.0, 0.35, 0.72, 1.0];
            let v: [Vec3; 4] = [mag, pouch, mag, grip - up * 0.025 - side * 0.03];
            along(&k, &v, t)
        };
        let arms = Overlay {
            on: true,
            twist: -0.22,
            lean: 0.04,
            weight: 1.0,
            rw: 1.0,
            lw: 1.0,
            key: None,
            kw: 0.0,
            two: false,
            chest: 0.0,
            head: 0.0,
            pitch: 0.0,
            back: 0.0,
            // (with the muzzle up both come from below and before the belly: the wrists stay straight)
            right: reach_palm(flat, grip, lerp_vec(forward, flat.at(-0.1, 0.45, 0.8), smooth(h.close)).normalized(), 0.7, -side),
            left: reach_palm(flat, left, lerp_vec(forward * 0.6 + side * 0.75 + up * 0.2, flat.at(0.75, 0.35, 0.45), smooth(h.close)).normalized(), -0.6, (up * (0.6 + 0.15 * h.close) + side * (0.8 - 0.2 * h.close)).normalized()),
        };
        return Stance { arms: arms, follow: false, forward: forward, up: up };
    }
    if h.raised {
        let f = h.aim;
        let r = across(flat.right, f);
        let u = r.cross(f).normalized();
        // the kick of the shot, by the weapon's weight, up the arms (the body's share is motion.rs's)
        let back = (1.0 - h.shot / 0.16).max(0.0);
        let kick = back * back * kick_of(h.weapon);
        let (sx, sy, _syaw, _spitch) = sway(h, 0.15);
        if long {
            let mut forward = (f + u * (0.09 * kick)).normalized();
            let (lean, slid) = (h.give.min(LEAN) / LEAN, (h.give - LEAN).max(0.0).min(hip(h.weapon)));
            let q = slid / HIP;
            // Buttstock tucked cleanly into the right shoulder pocket; under the arm as it comes back.
            let mut grip = r * (0.165 + 0.075 * q + sx) - u * (0.035 + 0.215 * smooth((q * 1.6).min(1.0)) - sy) + f * (0.265 - slid - 0.045 * kick);
            let k = smooth(h.close);
            if h.close > 0.0 {
                let (way, at) = upright(true, flat);
                forward = lerp_vec(forward, way, k).normalized();
                grip = lerp_vec(grip, at, k);
            }
            let (ax, ay) = left_hold(&h, -0.5 / h.upm);
            let ax = ax - pumped(h.weapon, h.shot, h.reload) * pumpgun::STROKE as f32 / h.upm;
            let mut pose = two_hands(flat, grip, forward, across(lerp_vec(u, y, k), forward), ax, ay, round, -0.44 + 0.26 * q.max(k), 0.14 * (1.0 - q) * (1.0 - k));
            pose.arms.back = LEAN_BACK * lean * (1.0 - k);
            let move_by = hand_motion(h, forward, pose.up);
            let side = forward.cross(pose.up).normalized();
            // (at the hip the elbow is behind, and the hand comes up to the grip from it)
            let hip = q * (1.0 - k);
            pose.arms.right = reach_palm(flat, grip + move_by, (forward + side * (0.45 * hip) - u * (0.25 * hip)).normalized(), 0.72, -side);
            if let Some(a) = pose.arms.right.as_mut() {
                a.pole = lerp_vec(a.pole, flat.at(0.55, -0.55, -0.9), hip);
            }
            return pose;
        }
        let mut forward = (f + u * (0.22 * kick)).normalized();
        let (lean, slid) = (h.give.min(LEAN) / LEAN, (h.give - LEAN).max(0.0).min(BREAST));
        let q = slid / BREAST;
        // the arms out before the face, a little bent: the gun at the height of the chin, near the middle; and before the breast as it comes back
        let mut grip = r * (0.055 + 0.055 * q + sx) + u * (0.10 - 0.17 * smooth(q) + sy) + f * (0.53 - slid - 0.05 * kick);
        let k = smooth(h.close);
        if h.close > 0.0 {
            let (way, at) = upright(false, flat);
            forward = lerp_vec(forward, way, k).normalized();
            grip = lerp_vec(grip, at, k);
        }
        let cup = grip - u * 0.025 - r * 0.032 - f * 0.015;
        let arms = Overlay {
            on: true,
            twist: -0.18,
            lean: 0.0,
            weight: 1.0,
            rw: 1.0,
            lw: 1.0,
            key: None,
            kw: 0.0,
            two: false,
            chest: 0.0,
            head: 0.0,
            pitch: 0.0,
            back: LEAN_BACK * lean * (1.0 - k),
            right: reach_palm(flat, grip, forward, 0.62, -r),
            left: reach_palm(flat, cup, (forward + r * 0.55).normalized(), -0.62, r),
        };
        return Stance { arms: arms, follow: false, forward: forward, up: across(lerp_vec(u, y, k), forward) };
    }
    if long {
        let (sx, sy, syaw, spitch) = sway(h, 1.0);
        if h.sprint {
            // Two-handed diagonal port arms across the chest while sprinting.
            let forward = flat.at(-0.76 + syaw * 0.5, 0.28 + spitch, 0.59).normalized();
            let grip = flat.at(0.16 + sx, -0.22 + sy, 0.17);
            let k = smooth(h.close);
            let (way, at) = upright(true, flat);
            let forward = if h.close > 0.0 { lerp_vec(forward, way, k).normalized() } else { forward };
            let grip = if h.close > 0.0 { lerp_vec(grip, at, k) } else { grip };
            return two_hands(flat, grip, forward, across(y, forward), fx, fy, round, -0.18, 0.0);
        }
        // Two-handed low-ready patrol carry: right hand on grip/wrist, left hand cradling fore-end.
        let forward = flat.at(-0.62 + syaw, -0.16 + spitch, 0.76).normalized();
        let up = across(y, forward);
        let out = if h.weapon == weapon::SAWN_OFF { 0.16 } else { 0.14 }; // (its two hands are close together, and the left forearm by the belly)
        let grip = flat.at(0.16 + sx, -0.21 + 0.04 * h.crouch + sy, out + 0.04 * h.crouch);
        if h.close > 0.0 {
            // drawn in: before the shoulder, the muzzle up
            let k = smooth(h.close);
            let (way, at) = upright(true, flat);
            let forward = lerp_vec(forward, way, k).normalized();
            let grip = lerp_vec(grip, at + flat.at(sx, sy, 0.0), k);
            return two_hands(flat, grip, forward, across(y, forward), fx, fy, round, -0.22 + 0.04 * k, 0.0);
        }
        return two_hands(flat, grip, forward, up, fx, fy, round, -0.22, 0.0);
    }
    // A short gun that is not aimed.
    let (sx, sy, syaw, spitch) = sway(h, 0.75);
    if h.sprint {
        // in the right hand alone, which goes to and fro with the stride as the free one does, the muzzle ahead and down
        let swing = sin(h.phase * TWO_PI);
        let forward = flat.at(-0.10, -0.50 + 0.18 * swing, 0.86).normalized();
        let grip = flat.at(0.23, -0.30 + 0.05 * swing, 0.17 + 0.11 * swing);
        return short_hold(flat, grip, forward, across(y, forward), None, -0.06);
    }
    // In both hands low before the belt, the arms nearly hanging and the muzzle to the ground some way ahead.
    // (with no room ahead steeper, and nearer the belt)
    let near = smooth((h.give / 0.12).min(1.0));
    let forward = flat.at(-0.10 + syaw, -0.72 + spitch - 0.4 * near, 0.68 - 0.44 * near).normalized();
    let up = across(y, forward);
    let grip = flat.at(0.045 + sx, -0.36 + 0.06 * h.crouch + sy, 0.29 + 0.03 * h.crouch - 0.05 * near);
    let side = forward.cross(up).normalized();
    let cup = grip - up * 0.025 - side * 0.032 - forward * 0.015;
    short_hold(flat, grip, forward, up, Some(cup), -0.06)
}

// A short gun in the right hand, and the left one round it at `cup`, or free.
fn short_hold(f: &Frame, grip: Vec3, forward: Vec3, up: Vec3, cup: Option<Vec3>, twist: f32) -> Stance {
    let side = forward.cross(up).normalized();
    let arms = Overlay {
        on: true,
        twist: twist,
        lean: 0.0,
        weight: 1.0,
        rw: 1.0,
        lw: if cup.is_some() { 1.0 } else { 0.0 },
        key: None,
        kw: 0.0,
        two: false,
        chest: 0.0,
        head: 0.0,
        pitch: 0.0,
        back: 0.0,
        right: reach_palm(f, grip, forward, 0.65, -side),
        left: match cup {
            Some(c) => reach_palm(f, c, (forward + side * 0.55).normalized(), -0.65, side),
            None => None,
        },
    };
    Stance { arms: arms, follow: false, forward: forward, up: up }
}

fn melee_stance(h: Holding, f: &Frame) -> Stance {
    let mut arms = Overlay::none();
    if h.weapon != weapon::FISTS {
        // (the fists' blows are clips: motion.rs)
        arms.on = true;
        arms.weight = 1.0;
        arms.kw = 1.0;
        arms.two = strikes::two_handed(h.weapon);
        // read a step ahead: the knife counts in the step of the click, so it is out by the third
        let since = h.swung + 1.0 / 60.0;
        arms.key = Some(if striking(&h) {
            let k = if h.caught.0 >= 0.0 { strikes::bounced(h.weapon, h.swings, h.caught.1, h.caught.0) } else { strikes::blow(h.weapon, h.swings, since, h.met) };
            if h.close > 0.0 { k.towards(&strikes::close(h.weapon), h.close) } else { k }
        } else {
            rig::swayed(&strikes::ready(h.weapon, h.sprint).towards(&strikes::close(h.weapon), smooth(h.close)), h.time, h.phase, (h.speed / 185.0).max(0.0).min(1.3))
        });
    }
    Stance { arms: arms, follow: false, forward: f.front, up: Vec3::new(0.0, 1.0, 0.0) }
}

// Is a blow of a weapon under way?
pub fn striking(h: &Holding) -> bool {
    if h.caught.0 >= 0.0 {
        return strikes::stopped(h.caught.0);
    }
    !weapon::def(h.weapon).gun && h.weapon != weapon::FISTS && strikes::clock(h.weapon, h.swung, h.met) * strikes::pace(h.weapon) + strikes::land(h.weapon) < strikes::length(h.weapon, h.swings)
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

// What is held with its aim filled in, and how far the chest and the head look round for it: `aside` is how far to the left of the figure's
// front the camera looks (or a gun aims), `rise` how far up.
pub fn aimed(h: Holding, aside: f32, rise: f32) -> (Holding, f32, f32) {
    let mut h = h;
    // what is held ready stays before the chest, which with the head looks round as far as they go; only what is aimed goes with the
    // camera, and the chest with it: the feet are on their way there (Gait::face_camera)
    let (chest, head) = if h.raised { (aside.max(-0.7).min(0.7), 0.0) } else { rig::look(aside) };
    let side = if h.raised { aside.max(-1.0).min(1.0) } else { chest };
    h.aim = Vec3::new(sin(side) * cos(rise), sin(rise), cos(side) * cos(rise));
    (h, chest, head)
}

// The arms of one step, eased from the step before. Also what is held with its aim filled in.
pub fn arms_now(blend: &mut StanceBlend, h: Holding, aside: f32, rise: f32, dt: f32, snap: bool) -> (Holding, Stance) {
    let (h, chest, head) = aimed(h, aside, rise);
    let mut to = stance(h);
    to.arms.chest = chest;
    to.arms.head = head;
    let far = aside.abs();
    let keep = 1.0 - ((far - 2.0) / 0.9).max(0.0).min(1.0);
    to.arms.pitch = rise.max(-0.55).min(0.65) * keep * keep * (3.0 - 2.0 * keep);
    // a blow is not eased: it is out by the third step
    let quick = if striking(&h) { (0.65 + h.swung * 12.0).min(1.0) } else { 0.0 };
    (h, blend.step(to, dt, snap, quick))
}

// Where the muzzle is in a gun's own space (x, y); (0, 0) for anything else.
pub fn muzzle(w: u8) -> (f32, f32) {
    muzzle_of(w).unwrap_or((0.0, 0.0))
}

pub fn muzzle_of(w: u8) -> Option<(f32, f32)> {
    Some(match w {
        weapon::PISTOL => (4.8, 1.6),
        weapon::SHOTGUN => (24.0, 1.7),
        weapon::SMG => (12.6, 1.35),
        weapon::RIFLE => (25.0, 1.2),
        weapon::MOSIN => (30.5, 1.3),
        weapon::GARAND => (25.5, 1.3),
        weapon::WINCHESTER => (23.0, 1.3),
        weapon::AK => (19.5, 1.2),
        weapon::CARBINE => (20.0, 1.2),
        weapon::REVOLVER => (7.0, 1.95),
        weapon::SAWN_OFF => (11.2, 1.5),
        weapon::CROSSBOW => (13.6, 1.9),
        _ => return None,
    })
}

// ---- shapes ---------------------------------------------------------------------------------------------------------------

// A weapon's own space in a batch: the middle of the fist and the three axes, in renderer units.
#[derive(Clone, Copy)]
struct Space {
    o: Vec3,
    size: f32,
    x: Vec3,
    y: Vec3,
    z: Vec3,
}

impl Space {
    fn at(&self, x: f32, y: f32, z: f32) -> Vec3 {
        self.o + (self.x * x + self.y * y + self.z * z) * self.size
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
    draw_action(b, w, o, forward, up, 10.0, -1.0, false, [None; SLOTS], false);
}

// The same `size` times as large, for a picture of it.
pub fn build_scaled(b: &mut Batch, w: u8, o: Vec3, forward: Vec3, up: Vec3, size: f32) {
    draw_sized(b, w, o, forward, up, 10.0, -1.0, false, [None; SLOTS], false, 0.01 * size);
}

// With what is fitted to it, `size` times as large.
pub fn build_fitted(b: &mut Batch, w: u8, o: Vec3, forward: Vec3, up: Vec3, on: [Option<ItemId>; SLOTS], size: f32) {
    draw_sized(b, w, o, forward, up, 10.0, -1.0, false, on, false, 0.01 * size);
}

pub fn draw_action(b: &mut Batch, w: u8, o: Vec3, forward: Vec3, up: Vec3, shot: f32, reload: f32, empty: bool, on: [Option<ItemId>; SLOTS], lying: bool) {
    draw_sized(b, w, o, forward, up, shot, reload, empty, on, lying, 0.01);
}

// What was added since triangle `from` stays whole. Outdoors the look thins out what stands between the camera and the player (look.frag), and
// anything plain counts as that: the head of a sledgehammer over the shoulder was half gone. The glass of a lamp without its light looks as
// a plain thing does, and is left alone there.
pub fn keep_whole(b: &mut Batch, from: usize) {
    for m in b.mats[from..].iter_mut() {
        if *m == MAT_PLAIN {
            *m = MAT_LAMP;
        }
    }
}

// Only what is fitted to the gun `w`, placed as draw_action places it (posecheck looks at it alone).
pub fn build_parts(b: &mut Batch, w: u8, o: Vec3, forward: Vec3, up: Vec3, on: [Option<ItemId>; SLOTS], lying: bool, size: f32) {
    let x = forward.normalized();
    let y = across(up, x);
    let s = Space { o: o, size: 0.01 * size, x: x, y: y, z: x.cross(y) };
    b.mat = MAT_PLAIN;
    parts(b, s, w, -1.0, on, lying);
}

fn draw_sized(b: &mut Batch, w: u8, o: Vec3, forward: Vec3, up: Vec3, shot: f32, reload: f32, empty: bool, on: [Option<ItemId>; SLOTS], lying: bool, size: f32) {
    let x = forward.normalized();
    let y = across(up, x);
    let s = Space { o: o, size: size, x: x, y: y, z: x.cross(y) };
    let steel = Color::rgb(74, 78, 86);
    let black = Color::rgb(40, 40, 44);
    let blade = Color::rgb(178, 182, 190);
    let wood = Color::rgb(132, 86, 50);
    let walnut = Color::rgb(96, 62, 40);
    let ash = Color::rgb(186, 142, 92);
    let tape = Color::rgb(58, 46, 40);
    b.mat = MAT_PLAIN;
    if weapon::classic(w) {
        classic(b, s, w, shot, reload, empty, on);
        parts(b, s, w, reload, on, lying);
        return;
    }
    match w {
        weapon::PISTOL => {
            slab(b, s, -1.2, 4.8, 1.0, 2.2, 0.55, steel);
            slab(b, s, -0.9, 3.4, 0.4, 1.0, 0.45, black);
            block(b, s, -0.55, 0.6, -1.7, 0.5, -1.7, 0.5, 0.48, -0.35, black);
            slab(b, s, 0.6, 2.0, -0.2, 0.05, 0.18, black);
            slab(b, s, 1.8, 2.0, 0.0, 0.45, 0.18, black);
        }
        weapon::SHOTGUN => {
            let g = Here { origin: o, u: x * size, w: s.z * size, up: y * size };
            pumpgun::draw(b, &g, pumped(w, shot, reload) as f64, if reload < 0.0 { (shot - 0.42) as f64 } else { -1.0 });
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
            slab(b, s, 9.0, 9.4, 1.95, 2.75, 0.06, black);
            if on[fit::SIGHT].is_none() {
                slab(b, s, -2.0, -1.6, 2.3, 2.75, 0.3, black);
            }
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
            rod(b, s, -5.4, -4.7, 0.0, 0.0, 0.85, 0.85, ash);
            rod(b, s, -4.7, 5.0, 0.0, 0.0, 0.55, 0.55, tape);
            rod(b, s, 5.0, 15.0, 0.0, 0.0, 0.55, 1.2, ash);
            rod(b, s, 15.0, 23.8, 0.0, 0.0, 1.2, 1.35, ash);
            rod(b, s, 23.8, 24.8, 0.0, 0.0, 1.35, 0.8, ash);
        }
        weapon::NAIL_BAT => {
            rod(b, s, -5.4, -4.7, 0.0, 0.0, 0.85, 0.85, ash);
            rod(b, s, -4.7, 5.2, 0.0, 0.0, 0.58, 0.58, tape);
            rod(b, s, 5.2, 15.0, 0.0, 0.0, 0.55, 1.2, ash);
            rod(b, s, 15.0, 23.8, 0.0, 0.0, 1.2, 1.35, ash);
            rod(b, s, 23.8, 24.8, 0.0, 0.0, 1.35, 0.8, ash);
            slab(b, s, 16.0, 17.0, -3.2, 3.2, 0.22, steel);
            slab(b, s, 19.0, 20.0, -0.25, 0.25, 3.4, steel);
            slab(b, s, 21.6, 22.6, -3.0, 3.0, 0.22, steel);
        }
        weapon::SPEAR => {
            rod(b, s, -8.0, 24.0, 0.0, 0.0, 0.5, 0.55, wood);
            rod(b, s, 21.0, 24.5, 0.0, 0.0, 0.72, 0.72, Color::rgb(176, 148, 102));
            slab(b, s, 24.5, 29.0, -1.0, 1.0, 0.22, blade);
            block(b, s, 29.0, 31.8, -1.0, 1.0, -0.15, 0.15, 0.22, 0.0, blade);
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
        _ => newer(b, s, w, shot, reload, empty, on),
    }
    parts(b, s, w, reload, on, lying);
}

// Everything added since triangle `from` gets one normal, whatever way it faces (a flame has no shaded side). It points back along
// the shot and up: the software renderer culls by the normal, and the shooter's camera is behind the muzzle, often below it.
fn flame(b: &mut Batch, from: usize, forward: Vec3) {
    let n = (Vec3::new(0.0, 0.5, 0.0) - forward).normalized();
    for t in from..b.normals.len() {
        b.normals[t] = n;
    }
}

pub const FLASH_LIFE: f64 = 0.05; // seconds a flash at a muzzle is seen, ...
pub const GLOW_LIFE: f64 = 0.16; // ... and its light on what is round it, which fades slowly so that a burst does not flicker

// A shot's flash, for both who play and who do not. What it is beside the star built here, a soft glow and its light, is worldvk's shotdraw.rs.
#[derive(Clone, Copy)]
pub struct MuzzleFlash {
    pub weapon: u8,
    pub at: [f64; 3],  // the muzzle, in game units
    pub forward: Vec3, // the barrel's way, a unit vector in the renderer's (x, up, y)
    pub age: f64,      // seconds since the shot
    pub sights: bool,  // the player looks down the sights, or from where he stands: it must not hide what is aimed at
}

impl MuzzleFlash {
    // How wide it is, in the gun's own units.
    pub fn size(&self) -> f32 {
        match self.weapon {
            weapon::PISTOL => 2.0,
            weapon::SMG | weapon::REVOLVER => 2.3,
            weapon::SAWN_OFF => 4.0,
            _ => 3.2,
        }
    }

    pub fn build(&self, ox: f64, oy: f64, out: &mut Batch) {
        if self.age < FLASH_LIFE {
            let at = Vec3::new(((self.at[0] - ox) * 0.01) as f32, (self.at[2] * 0.01) as f32, ((self.at[1] - oy) * 0.01) as f32);
            build_flash(out, at, self.forward, self.size() * if self.sights { 0.6 } else { 1.0 });
        }
    }
}

// A flash at a muzzle (renderer units), pointing along `forward`. It shines of itself at night and lights nothing.
pub fn build_flash(b: &mut Batch, o: Vec3, forward: Vec3, size: f32) {
    let x = forward.normalized();
    let y = across(Vec3::new(0.0, 1.0, 0.0), x);
    let s = Space { o: o, size: 0.01, x: x, y: y, z: x.cross(y) };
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
    let s = Space { o: o, size: 0.01, x: Vec3::new(1.0, 0.0, 0.0), y: Vec3::new(0.0, 1.0, 0.0), z: Vec3::new(0.0, 0.0, 1.0) };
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
const SMG_DROP: f32 = 4.0; // and how far down a hand takes it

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

// How far back a pump gun's fore-end is, 0 to 1, and the left hand on it.
pub fn pumped(w: u8, shot: f32, reload: f32) -> f32 {
    if w != weapon::SHOTGUN || reload >= 0.0 {
        return 0.0;
    }
    let t = shot / weapon::def(w).cooldown as f32;
    ramp(t, 0.26, 0.46) - ramp(t, 0.54, 0.76)
}

pub fn hand_motion(h: Holding, f: Vec3, u: Vec3) -> Vec3 {
    if !h.raised || h.reload >= 0.0 || (h.weapon != weapon::MOSIN && h.weapon != weapon::WINCHESTER) {
        return Vec3::ZERO;
    }
    let (open, back) = cycle(h.weapon, h.shot, -1.0, false);
    let v = if h.weapon == weapon::MOSIN {
        let t = h.shot / weapon::def(h.weapon).cooldown as f32;
        let take = ramp(t, 0.04, 0.14) - ramp(t, 0.91, 1.0);
        let lift = open * bolt_lift(h.on);
        (f * (1.7 - 3.6 * back) + u * (1.3 + 2.1 * sin(lift)) + f.cross(u) * (2.1 * cos(lift))) * take
    } else {
        f * (2.8 * (1.0 - cos(open * 1.05))) - u * (2.8 * sin(open * 1.05))
    };
    v * (1.0 / h.upm)
}

// How far up the Mosin's bolt handle is turned, radians: under a scope less, so that knob and hand stay beside the tube.
fn bolt_lift(on: [Option<ItemId>; SLOTS]) -> f32 {
    if on[fit::SIGHT] == Some(item::SCOPE) { 0.6 } else { 1.28 }
}

// Where along a gun with a magazine its well is, and how far down the hand takes hold of it, in the gun's units.
fn magazine_of(w: u8) -> Option<(f32, f32)> {
    match w {
        weapon::SMG => Some((SMG_WELL, 3.6)),
        weapon::AK => Some((AK_WELL, 3.0)),
        weapon::CARBINE => Some((CARBINE_WELL, 2.8)),
        _ => None,
    }
}

// Where the left hand is while a gun is loaded round by round, in the gun's units from the right fist.
fn loading(w: u8, t: f32, sighted: bool) -> Vec3 {
    if w == weapon::REVOLVER {
        // six rounds from a pouch into the cylinder, which stands out to the left
        let feed = 0.5 + 0.5 * cos(t * TWO_PI * 6.0);
        return Vec3::new(1.0 - 1.4 * feed, 1.0 - 2.6 * feed, -1.8);
    }
    if w == weapon::SAWN_OFF {
        // broken open: two shells from the pouch into the breech, and shut by the fore-end
        let pouch = Vec3::new(-0.5, -4.6, -3.2);
        let breech = Vec3::new(1.6, 2.6, -0.4);
        let fore = Vec3::new(4.4, 0.3, 0.0);
        let k: [f32; 4] = [0.15, 0.4, 0.68, 0.9];
        let v: [Vec3; 4] = [fore, pouch, breech, fore];
        return along(&k, &v, t);
    }
    if w == weapon::CROSSBOW {
        // the string drawn back to the catch, then a bolt laid in
        let string = Vec3::new(BOW_SLACK, 2.0, -1.0);
        if t < 0.45 {
            return string + (Vec3::new(BOW_DRAWN, 2.0, -1.0) - string) * ramp(t, 0.15, 0.42);
        }
        let k: [f32; 4] = [0.45, 0.62, 0.82, 0.95];
        let v: [Vec3; 4] = [Vec3::new(BOW_DRAWN, 2.0, -1.0), Vec3::new(-1.0, -5.0, -3.0), Vec3::new(7.0, 2.4, -0.3), Vec3::new(7.0, 0.3, -0.2)];
        return along(&k, &v, t);
    }
    if w == weapon::WINCHESTER {
        let feed = 0.5 + 0.5 * cos(t * TWO_PI * 7.0);
        return Vec3::new(3.6 - feed, -0.3 - 3.2 * feed, 1.0);
    }
    let height = ramp(t, 0.18, 0.34) - ramp(t, 0.4, 0.66);
    // (beside a scope the Mosin's clip goes in a little from the left)
    let beside = if sighted && w == weapon::MOSIN { -1.3 } else { 0.0 };
    Vec3::new(4.9, 1.7 + 4.3 * height, beside - 3.4 * (1.0 - ramp(t, 0.12, 0.36) + ramp(t, 0.67, 0.9)))
}

const LONG_MAGAZINE: f32 = 0.8; // how much farther down the hand takes the extended one
const AK_WELL: f32 = 3.4;
const CARBINE_WELL: f32 = 3.3;
const BOW_SLACK: f32 = 9.9; // where along the crossbow the string lies loose,
const BOW_DRAWN: f32 = 3.0; // and where the catch holds it

// A four-sided bar from p to q in a weapon's space, `r` thick to each side: what does not run along an axis (a limb, a string, a bent end).
fn bar(b: &mut Batch, s: Space, p: [f32; 3], q: [f32; 3], r: f32, c: Color) {
    let p = Vec3::new(p[0], p[1], p[2]);
    let q = Vec3::new(q[0], q[1], q[2]);
    let d = (q - p).normalized();
    let side = d.cross(Vec3::new(0.0, 1.0, 0.0));
    let side = if side.length() < 0.01 { d.cross(Vec3::new(0.0, 0.0, 1.0)) } else { side };
    let u = side.normalized() * r;
    let v = u.cross(d).normalized() * r;
    let at = |e: Vec3| s.at(e.x, e.y, e.z);
    let ends = [u + v, v - u, -u - v, u - v];
    for k in 0..4 {
        let (a, e) = (ends[k], ends[(k + 1) % 4]);
        quad(b, [at(p + a), at(p + e), at(q + e), at(q + a)], c);
    }
    quad(b, [at(p + ends[3]), at(p + ends[2]), at(p + ends[1]), at(p + ends[0])], c);
    quad(b, [at(q + ends[0]), at(q + ends[1]), at(q + ends[2]), at(q + ends[3])], c);
}

// ---- what is fitted (docs/design/arms.md, "What is fitted") ------------------------------------------------------------------

// A hollow ring about a line along x at height y, from x0 to x1: a window one looks through.
fn hoop(b: &mut Batch, s: Space, x0: f32, x1: f32, y: f32, inner: f32, outer: f32, c: Color) {
    let n = 12;
    for k in 0..n {
        let a = TWO_PI * (k as f32) / (n as f32);
        let e = TWO_PI * ((k + 1) as f32) / (n as f32);
        let at = |x: f32, t: f32, r: f32| s.at(x, y + cos(t) * r, sin(t) * r);
        quad(b, [at(x0, a, outer), at(x0, e, outer), at(x1, e, outer), at(x1, a, outer)], c);
        quad(b, [at(x0, a, inner), at(x1, a, inner), at(x1, e, inner), at(x0, e, inner)], c);
        quad(b, [at(x1, a, inner), at(x1, a, outer), at(x1, e, outer), at(x1, e, inner)], c);
        quad(b, [at(x0, a, inner), at(x0, e, inner), at(x0, e, outer), at(x0, a, outer)], c);
    }
}

const DOT_WINDOW: (f32, f32) = (0.7, 0.86); // a red dot's window: inside and outside, on long guns,
const SMALL_WINDOW: (f32, f32) = (0.58, 0.72); // and on the pistol

// The window of the red dot on gun `w`: inside and outside.
pub fn dot_window(w: u8) -> (f32, f32) {
    if w == weapon::PISTOL { SMALL_WINDOW } else { DOT_WINDOW }
}

fn parts(b: &mut Batch, s: Space, w: u8, reload: f32, on: [Option<ItemId>; SLOTS], lying: bool) {
    let black = Color::rgb(34, 35, 40);
    let dark = Color::rgb(52, 55, 62);
    let steel = Color::rgb(86, 90, 98);
    if let Some(part) = on[fit::MUZZLE] {
        let (end, y) = muzzle(w);
        let (long, r) = can(w);
        if part == item::SUPPRESSOR {
            rod(b, s, end - 0.3, end + 0.3, y, 0.0, r * 0.75, r * 0.75, steel);
            rod(b, s, end + 0.3, end + long, y, 0.0, r, r, black);
            rod(b, s, end + long - 0.35, end + long - 0.05, y, 0.0, r * 1.06, r * 1.06, dark);
        } else {
            // a tin over the barrel, wider at the back than in front and not quite in line, taped on
            let tin = Color::rgb(128, 134, 112);
            let tape = Color::rgb(92, 72, 48);
            rod(b, s, end - 0.2, end + long * 0.55, y + 0.06, 0.05, r * 1.15, r, tin);
            rod(b, s, end + long * 0.55, end + long, y, 0.0, r * 0.82, r * 0.9, tin);
            rod(b, s, end - 0.7, end + 0.5, y, 0.0, r * 1.2, r * 1.2, tape);
            rod(b, s, end + long * 0.5, end + long * 0.66, y + 0.03, 0.02, r * 1.12, r * 1.12, tape);
        }
    }
    if let (Some(part), Some(p)) = (on[fit::SIGHT], sight_place(w)) {
        if w == weapon::CARBINE {
            slab(b, s, -1.9, 3.8, p.top, p.top + 0.12, 0.34, black); // the flat top
        }
        if part == item::RED_DOT {
            let (inner, outer) = dot_window(w);
            slab(b, s, p.x - 0.75, p.x + 0.55, p.top, p.top + 0.14, 0.42, dark);
            slab(b, s, p.x - 0.3, p.x + 0.35, p.top + 0.14, p.dot - outer + 0.06, 0.34, black);
            hoop(b, s, p.x - 0.25, p.x + 0.25, p.dot, inner, outer, black);
        } else {
            // the tube, its bell and its eyepiece, two rings on their feet and the turret
            let y = p.scope;
            // (no farther back than the head allows)
            let (x0, x1) = if w == weapon::CROSSBOW { (p.x - 0.4, p.x + 4.8) } else { (p.x - 1.9, p.x + 4.4) };
            rod(b, s, x0, x1, y, 0.0, 0.46, 0.46, black);
            rod(b, s, x0 - 0.6, x0 + 0.4, y, 0.0, 0.58, 0.54, black);
            rod(b, s, x1 - 0.4, x1 + 1.2, y, 0.0, 0.48, 0.72, black);
            for at in [x0 + 1.4, x1 - 1.6] {
                slab(b, s, at - 0.3, at + 0.3, p.top, y - 0.4, 0.2, dark);
                rod(b, s, at - 0.3, at + 0.3, y, 0.0, 0.58, 0.58, dark);
            }
            let mid = (x0 + x1) * 0.5;
            slab(b, s, mid - 0.34, mid + 0.34, y + 0.4, y + 0.82, 0.3, dark);
        }
    }
    if let Some(part) = on[fit::RAIL] {
        if part == item::FOREGRIP {
            if let Some((x, y)) = grip_place(w) {
                slab(b, s, x - 0.8, x + 0.8, y - 0.3, y, 0.5, dark);
                block(b, s, x - 0.5, x + 0.5, y - 2.5, y - 0.3, y - 2.5, y - 0.3, 0.42, 0.0, black);
                slab(b, s, x - 0.62, x + 0.62, y - 2.75, y - 2.5, 0.52, dark);
            }
        } else if let Some((x, y)) = bipod_place(w) {
            slab(b, s, x - 0.6, x + 0.5, y - 0.35, y + 0.1, 0.55, dark);
            for side in [-1.0f32, 1.0] {
                // folded forward along the barrel, or down to the ground, a little ahead and spread
                let (tip, foot) = if lying { ([x + 1.2, y - 5.6, 2.3 * side], 0.34) } else { ([x + 5.8, y - 0.35, 0.55 * side], 0.0) };
                bar(b, s, [x, y - 0.2, 0.45 * side], tip, 0.17, black);
                if foot > 0.0 {
                    slab(b, Space { size: s.size, o: s.at(tip[0], tip[1], tip[2]), x: s.x, y: s.y, z: s.z }, -foot, foot, -0.18, 0.12, foot, steel);
                } else {
                    slab(b, s, tip[0] - 0.2, tip[0] + 0.35, tip[1] - 0.25, tip[1] + 0.25, 0.75, black);
                }
            }
        }
    }
    if on[fit::MAGAZINE].is_some() {
        // the rest of a longer magazine under the short one, gone with it in a reload
        let drop = if reload >= 0.0 { magazine_out(reload) } else { 0.0 };
        if drop < 0.97 {
            let y = -SMG_DROP * drop;
            match w {
                weapon::PISTOL => {
                    block(b, s, -0.82, 0.18, -3.9, -1.7, -3.9, -1.7, 0.4, -0.35, steel);
                    slab(b, s, -1.32, -0.02, -4.25, -3.9, 0.52, black);
                }
                weapon::SMG => block(b, s, SMG_WELL - 0.2, SMG_WELL + 1.2, y - 7.6, y - 5.2, y - 7.6, y - 5.2, 0.36, 0.25, steel),
                weapon::AK => {
                    block(b, s, 4.95, 7.15, y - 6.2, y - 4.4, y - 6.2, y - 4.4, 0.4, 1.7, dark);
                }
                weapon::CARBINE => block(b, s, 2.85, 4.85, y - 6.1, y - 3.9, y - 6.1, y - 3.9, 0.38, 0.4, steel),
                _ => {}
            }
        }
    }
}

// The weapons of docs/design/arms.md.
fn newer(b: &mut Batch, s: Space, w: u8, shot: f32, reload: f32, empty: bool, on: [Option<ItemId>; SLOTS]) {
    let steel = Color::rgb(74, 78, 86);
    let black = Color::rgb(40, 40, 44);
    let dark = Color::rgb(56, 58, 62);
    let blade = Color::rgb(178, 182, 190);
    let wood = Color::rgb(166, 88, 40);
    let walnut = Color::rgb(96, 62, 40);
    let ash = Color::rgb(186, 142, 92);
    let brass = Color::rgb(206, 153, 68);
    let red = Color::rgb(190, 40, 34);
    let pale = Color::rgb(222, 214, 190);
    // the magazine of the two rifles while it is out of its well
    let drop = if reload >= 0.0 { magazine_out(reload) } else { 0.0 };
    // the handle on the bolt goes back and forth once a shot
    let t = shot / weapon::def(w).cooldown.max(0.01) as f32;
    let back = if weapon::def(w).gun { ramp(t, 0.0, 0.35) - ramp(t, 0.4, 0.9) } else { 0.0 };
    match w {
        weapon::AK => {
            // the wooden stock, slanting down to the shoulder
            block(b, s, -10.6, -2.8, -2.7, 0.3, -0.1, 1.4, 0.55, 0.0, wood);
            slab(b, s, -10.95, -10.6, -2.7, 0.3, 0.6, black);
            slab(b, s, -2.8, 5.2, 0.2, 1.7, 0.6, steel);
            block(b, s, -2.2, 4.4, 1.7, 2.1, 1.7, 1.95, 0.48, 0.0, black);
            block(b, s, -1.4, 0.2, -2.0, 0.3, -2.0, 0.3, 0.45, -0.7, walnut);
            slab(b, s, 0.3, 2.2, -0.45, -0.22, 0.18, black);
            slab(b, s, 1.0, 1.3, -0.22, 0.2, 0.1, black);
            // the curved magazine
            if drop < 0.97 {
                let y = -SMG_DROP * drop;
                block(b, s, 2.3, 4.5, y - 1.5, y + 0.2, y - 1.5, y + 0.2, 0.4, 0.45, dark);
                block(b, s, 2.75, 4.95, y - 3.0, y - 1.5, y - 3.0, y - 1.5, 0.4, 0.85, dark);
                block(b, s, 3.6, 5.8, y - 4.4, y - 3.0, y - 4.4, y - 3.0, 0.4, 1.35, dark);
            }
            // the handguard, and over the barrel the gas tube with its cover
            block(b, s, 5.2, 10.6, 0.1, 1.55, 0.45, 1.55, 0.68, 0.0, wood);
            slab(b, s, 5.6, 10.0, 1.8, 2.55, 0.46, wood);
            rod(b, s, 5.2, 13.4, 2.15, 0.0, 0.3, 0.3, steel);
            rod(b, s, 5.2, 19.5, 1.2, 0.0, 0.34, 0.3, black);
            slab(b, s, 12.8, 13.8, 0.85, 2.45, 0.36, black);
            slab(b, s, 17.1, 17.9, 0.8, 2.0, 0.3, black);
            slab(b, s, 17.35, 17.65, 2.0, 2.8, 0.08, black);
            rod(b, s, 18.5, 19.5, 1.2, 0.0, 0.45, 0.45, steel);
            if on[fit::SIGHT].is_none() {
                slab(b, s, 4.2, 5.2, 2.1, 2.45, 0.34, black);
            }
            slab(b, s, 3.0 - 1.8 * back, 3.6 - 1.8 * back, 1.35, 1.65, 1.1, blade);
        }
        weapon::CARBINE => {
            // the straight stock on its tube
            block(b, s, -10.4, -5.0, -2.1, 1.55, -0.2, 1.55, 0.48, 0.0, black);
            slab(b, s, -10.8, -10.4, -2.1, 1.55, 0.52, dark);
            rod(b, s, -5.0, -2.4, 1.15, 0.0, 0.34, 0.34, steel);
            slab(b, s, -2.6, 4.6, 0.3, 1.9, 0.58, dark);
            block(b, s, -1.4, 0.1, -2.1, 0.4, -2.1, 0.4, 0.42, -0.8, black);
            slab(b, s, 0.2, 2.2, -0.45, -0.22, 0.18, black);
            slab(b, s, 1.0, 1.3, -0.22, 0.3, 0.1, black);
            if drop < 0.97 {
                let y = -SMG_DROP * drop;
                block(b, s, 2.3, 4.3, y - 3.9, y + 0.3, y - 3.9, y + 0.3, 0.38, 0.55, steel);
            }
            // the round handguard with the grip under it
            rod(b, s, 4.6, 11.4, 1.2, 0.0, 0.82, 0.7, black);
            if on[fit::RAIL] != Some(item::FOREGRIP) {
                block(b, s, 7.1, 8.2, -2.7, 0.55, -2.7, 0.55, 0.4, -0.15, dark);
            }
            rod(b, s, 11.4, 18.6, 1.2, 0.0, 0.26, 0.26, steel);
            rod(b, s, 18.4, 20.0, 1.2, 0.0, 0.42, 0.42, black);
            // the carrying handle and the tower of the front sight
            // (a sight takes the handle's place)
            if on[fit::SIGHT].is_none() {
                slab(b, s, -1.7, -1.0, 1.9, 3.0, 0.28, black);
                slab(b, s, 2.9, 3.6, 1.9, 3.0, 0.28, black);
                slab(b, s, -1.9, 3.8, 3.0, 3.35, 0.32, black);
            }
            block(b, s, 11.5, 12.9, 1.3, 1.7, 1.3, 3.2, 0.16, 0.0, black);
            slab(b, s, -2.8 - 1.2 * back, -2.0 - 1.2 * back, 1.85, 2.15, 0.45, steel);
        }
        weapon::REVOLVER => {
            block(b, s, -1.3, 0.3, -2.3, 0.6, -2.3, 0.6, 0.5, -0.9, walnut);
            slab(b, s, -1.0, 0.2, 0.4, 2.3, 0.3, steel);
            slab(b, s, -1.0, 2.9, 2.2, 2.55, 0.28, steel);
            slab(b, s, -1.0, 2.9, 0.3, 0.65, 0.28, steel);
            slab(b, s, 2.5, 2.9, 0.3, 2.5, 0.3, steel);
            // the cylinder, swung out to the left to be filled
            let open = if reload >= 0.0 { ramp(reload, 0.0, 0.08) - ramp(reload, 0.9, 1.0) } else { 0.0 };
            let turn = Space { size: s.size, o: s.at(0.0, -0.6 * open, -1.5 * open), x: s.x, y: s.y, z: s.z };
            rod(b, turn, 0.2, 2.45, 1.45, 0.0, 0.98, 0.98, Color::rgb(112, 118, 130));
            for side in [-1.0f32, 1.0] {
                slab(b, turn, 0.9, 2.3, 1.3, 1.6, 1.0 * side, black);
            }
            rod(b, s, 2.9, 7.0, 1.95, 0.0, 0.36, 0.36, steel);
            slab(b, s, 2.9, 6.3, 1.2, 1.65, 0.2, steel);
            slab(b, s, 6.4, 6.9, 2.3, 2.7, 0.05, black);
            let cocked = if shot < 0.1 { 0.3 } else { 0.0 };
            // (no higher than the frame, or it would cover the front sight)
            slab(b, s, -1.7 + cocked, -0.9 + cocked, 1.9, 2.5 - cocked, 0.18, black);
            slab(b, s, 0.3, 2.0, -0.35, -0.12, 0.16, black);
            slab(b, s, 1.0, 1.25, -0.12, 0.35, 0.1, black);
        }
        weapon::SAWN_OFF => {
            // the stock cut down to a grip, the lock with its two hammers, and the barrels on their hinge
            block(b, s, -3.4, -0.8, -2.4, -0.7, 0.3, 1.7, 0.6, 0.0, walnut);
            slab(b, s, -3.55, -3.4, -2.45, -0.65, 0.64, black);
            slab(b, s, -0.8, 2.6, 0.3, 1.9, 0.78, steel);
            for side in [-0.45f32, 0.45] {
                let h = Space { size: s.size, o: s.at(0.0, 0.0, side), x: s.x, y: s.y, z: s.z };
                slab(b, h, -0.7, -0.1, 1.9, 2.05, 0.14, black); // (well under the line of sight)
            }
            slab(b, s, 0.2, 2.2, -0.45, -0.2, 0.18, black);
            slab(b, s, 0.8, 1.05, -0.2, 0.3, 0.1, black);
            let open = if reload >= 0.0 { ramp(reload, 0.0, 0.14) - ramp(reload, 0.8, 0.95) } else { 0.0 };
            let a = 0.6 * open;
            let hinge = Space { size: s.size, o: s.at(2.6, 0.6, 0.0), x: s.x * cos(a) - s.y * sin(a), y: s.y * cos(a) + s.x * sin(a), z: s.z };
            rod(b, hinge, 0.0, 8.6, 0.9, -0.5, 0.48, 0.48, steel);
            rod(b, hinge, 0.0, 8.6, 0.9, 0.5, 0.48, 0.48, steel);
            slab(b, hinge, 0.0, 8.6, 0.8, 1.1, 0.16, black);
            block(b, hinge, 0.2, 3.8, -0.3, 0.45, 0.0, 0.45, 0.82, 0.0, walnut);
            if reload > 0.6 && reload < 0.82 {
                for side in [-0.5f32, 0.5] {
                    rod(b, hinge, -0.9, 0.3, 0.9, side, 0.36, 0.36, red);
                    rod(b, hinge, -1.1, -0.9, 0.9, side, 0.4, 0.4, brass);
                }
            }
        }
        weapon::CROSSBOW => {
            block(b, s, -9.0, -2.6, -2.3, 0.9, -0.2, 1.4, 0.5, 0.0, walnut);
            slab(b, s, -9.3, -9.0, -2.3, 0.9, 0.55, black);
            block(b, s, -1.3, 0.3, -1.9, 0.5, -1.9, 0.5, 0.45, -0.7, walnut);
            slab(b, s, -2.8, 11.6, 0.5, 1.45, 0.55, walnut);
            slab(b, s, -1.0, 12.4, 1.45, 1.65, 0.24, steel);
            slab(b, s, 0.3, 2.2, -0.3, -0.1, 0.16, black);
            slab(b, s, 1.0, 1.25, -0.1, 0.5, 0.1, black);
            if on[fit::SIGHT].is_none() {
                slab(b, s, 2.6, 3.2, 1.65, 2.0, 0.4, black);
            }
            slab(b, s, 10.8, 12.2, 0.7, 1.9, 0.75, black);
            // the stirrup at the front
            for side in [-1.0f32, 1.0] {
                bar(b, s, [12.0, 0.9, 0.7 * side], [13.8, 0.2, 0.9 * side], 0.16, steel);
            }
            bar(b, s, [13.8, 0.2, -0.9], [13.8, 0.2, 0.9], 0.16, steel);
            // cocked: from the catch to the tips of the limbs, which it bends back
            let drawn = if reload >= 0.0 { ramp(reload, 0.15, 0.42) } else if empty { 0.0 } else { 1.0 };
            let nock = BOW_SLACK + (BOW_DRAWN - BOW_SLACK) * drawn;
            let tip = 10.2 - 0.8 * drawn;
            for side in [-1.0f32, 1.0] {
                bar(b, s, [11.8, 1.25, 0.5 * side], [11.4, 1.25, 4.2 * side], 0.34, black);
                bar(b, s, [11.4, 1.25, 4.2 * side], [tip, 1.25, 7.4 * side], 0.24, black);
                bar(b, s, [tip, 1.5, 7.3 * side], [nock, 1.75, 0.0], 0.07, pale);
            }
            // the bolt: gone with the shot, laid in again at the end of a reload
            if (reload < 0.0 && !empty) || reload > 0.8 {
                rod(b, s, BOW_DRAWN, 13.0, 1.9, 0.0, 0.17, 0.17, ash);
                block(b, s, 13.0, 14.2, 1.65, 2.15, 1.85, 1.95, 0.25, 0.0, blade);
                slab(b, s, BOW_DRAWN + 0.2, BOW_DRAWN + 1.8, 1.9, 2.55, 0.05, red);
                slab(b, s, BOW_DRAWN + 0.2, BOW_DRAWN + 1.8, 1.84, 1.96, 0.55, red);
            }
        }
        weapon::MACHETE => {
            rod(b, s, -2.6, -2.1, 0.0, 0.0, 0.66, 0.66, black);
            rod(b, s, -2.1, 1.2, 0.0, 0.0, 0.5, 0.52, black);
            slab(b, s, 1.2, 1.6, -0.8, 0.8, 0.42, steel);
            // the long flat blade, wider toward its end
            block(b, s, 1.6, 12.0, -0.55, 0.65, -1.0, 0.75, 0.11, 0.0, blade);
            block(b, s, 12.0, 15.6, -1.0, 0.75, -0.85, 0.85, 0.11, 0.0, blade);
            block(b, s, 15.6, 17.4, -0.85, 0.85, 0.3, 0.75, 0.11, 0.0, blade);
            slab(b, s, 1.6, 12.0, 0.4, 0.7, 0.15, steel);
        }
        weapon::FIRE_AXE => {
            rod(b, s, -6.4, -5.6, 0.0, 0.0, 0.8, 0.8, black);
            rod(b, s, -5.6, 2.0, 0.0, 0.0, 0.56, 0.56, black);
            rod(b, s, 2.0, 23.0, 0.0, 0.0, 0.56, 0.62, ash);
            // the head, its edge to the side the swing goes to
            let h = Space { size: s.size, o: s.o, x: s.x, y: s.z, z: -s.y };
            slab(b, h, 19.2, 22.6, -1.2, 1.0, 0.8, red);
            block(b, h, 19.4, 22.4, -2.8, -1.2, -2.8, -1.2, 0.45, 0.0, red);
            block(b, h, 18.2, 23.4, -4.0, -2.8, -4.0, -2.8, 0.16, 0.0, blade);
            block(b, h, 20.2, 21.6, 1.0, 2.2, 1.0, 2.2, 0.4, 0.0, red);
            block(b, h, 20.5, 21.3, 2.2, 3.4, 2.2, 3.4, 0.2, 0.0, red);
        }
        weapon::CROWBAR => {
            let paint = Color::rgb(48, 60, 92);
            rod(b, s, -5.0, 16.5, 0.0, 0.0, 0.42, 0.42, paint);
            // the flat end, a little turned up, and the hooked one with its claw
            bar(b, s, [-4.8, 0.0, 0.0], [-7.0, 0.5, 0.0], 0.28, paint);
            slab(b, s, -7.8, -6.8, 0.42, 0.62, 0.55, steel);
            bar(b, s, [16.3, 0.0, 0.0], [18.4, -0.4, 0.0], 0.4, paint);
            bar(b, s, [18.2, -0.3, 0.0], [19.6, -1.8, 0.0], 0.4, paint);
            bar(b, s, [19.6, -1.6, 0.0], [19.4, -3.4, 0.0], 0.38, paint);
            for side in [-0.3f32, 0.3] {
                bar(b, s, [19.4, -3.2, side], [18.4, -4.4, side * 1.6], 0.2, steel);
            }
        }
        weapon::SLEDGE => {
            rod(b, s, -6.4, -5.6, 0.0, 0.0, 0.82, 0.82, black);
            rod(b, s, -5.6, 1.5, 0.0, 0.0, 0.66, 0.6, black);
            rod(b, s, 1.5, 19.5, 0.0, 0.0, 0.56, 0.6, ash);
            // the block of the head, long the way it is swung
            let h = Space { size: s.size, o: s.o, x: s.x, y: s.z, z: -s.y };
            slab(b, h, 19.0, 23.6, -2.8, 2.8, 1.8, dark);
            slab(b, h, 19.4, 23.2, -3.7, -2.8, 1.5, steel);
            slab(b, h, 19.4, 23.2, 2.8, 3.7, 1.5, steel);
        }
        _ => {}
    }
}

fn classic(b: &mut Batch, s: Space, w: u8, shot: f32, reload: f32, empty: bool, on: [Option<ItemId>; SLOTS]) {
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
    slab(b, s, end - 1.35, end - 0.94, 1.54, 2.33, 0.08, blue);
    slab(b, s, 1.0, 6.4, -0.62, 0.99, 0.72, if lever { brass } else { wood });
    slab(b, s, 0.3, 6.7, 0.9, 1.35, 0.62, iron);
    slab(b, s, 1.54, 1.78, -1.32, -0.54, 0.12, iron);
    // Wrist pins, sling slots and the front sight base break up the long silhouette.
    let pin = Space { size: s.size, o: s.at(2.4, 0.22, 0.0), x: s.z, y: s.y, z: s.x * -1.0 };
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
        let loop_s = Space { size: s.size, o: s.at(2.9, -0.55, 0.0), x: s.x * cos(a) + s.y * sin(a), y: s.y * cos(a) - s.x * sin(a), z: s.z };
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
            let a = bolt_lift(on) * open;
            let bolt = Space { size: s.size, o: s.at(x, 1.4, 0.0), x: s.z * cos(a) + s.y * sin(a), y: s.y * cos(a) - s.z * sin(a), z: s.x * -1.0 };
            rod(b, bolt, 0.3, 2.1, 0.0, 0.0, 0.22, 0.17, silver);
            rod(b, bolt, 1.84, 2.52, 0.0, 0.0, 0.46, 0.38, blue);
            slab(b, s, 6.8, 8.3, 1.59, 2.12, 0.36, blue);
            slab(b, s, fore - 0.16, fore + 0.29, -0.02, 1.46, 0.36, blue);
            rod(b, s, fore - 0.2, end - 1.2, 0.17, 0.0, 0.12, 0.12, blue);
        } else {
            let op = Space { size: s.size, o: s.at(x + 3.4, 1.2, 0.91), x: s.x, y: s.y, z: s.z };
            slab(b, op, -0.45, 6.0, -0.48, -0.11, 0.18, blue);
            slab(b, op, -0.65, 0.25, -0.25, 0.58, 0.56, iron);
            slab(b, s, end - 1.6, end - 0.8, 0.16, 1.38, 0.4, iron);
            rod(b, s, fore, end - 0.65, 0.55, 0.0, 0.38, 0.35, blue);
            slab(b, s, -0.1, 0.95, 0.8, 1.95, 0.77, iron);
            slab(b, s, -0.1, 0.95, 1.95, 2.32, 0.34, iron); // the rear sight's block
        }
    }
    if (lever && reload >= 0.0) || (reload > 0.18 && reload < 0.73) {
        let p = loading(w, reload, on[fit::SIGHT].is_some());
        let clip = Space { size: s.size, o: s.at(p.x, p.y, p.z), x: s.x, y: s.y, z: s.z };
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
        let eject = Space { size: s.size, o: s.at(4.1 - 7.0 * age, 2.0 + age * (39.0 - 140.0 * age), 0.8 + 28.0 * age), x: s.x * cos(a) + s.y * sin(a), y: s.y * cos(a) - s.x * sin(a), z: s.z };
        rod(b, eject, -0.65, 0.65, 0.0, 0.0, 0.2, 0.18, brass);
        if w == weapon::GARAND && empty {
            slab(b, eject, -1.5, 0.1, 1.5, 2.8, 0.46, blue);
        }
    }
}

// ---- the arm that throws ---------------------------------------------------------------------------------------------------

const BACK: f32 = 0.25; // seconds in which the arm goes back with the thing in its fist, and comes down again
const SWING: f32 = 0.3; // over and forward,
const AFTER: f32 = 0.55; // and back to what it did before
const PUT: f32 = 0.4;   // both arms forward and down to put a thing down,
const RISEN: f32 = 0.6; // and up again

// What is seen of the arm that throws and lays; what leaves the hand and when is survive_blast.rs's. All of it is for the eye alone.
pub struct Toss {
    back: f32,       // how far the arm has gone back, 0 to 1
    thrown: f32,     // seconds since it threw (below 0: it did not),
    laid: f32,       // and since it put a thing down
    what: ItemId,    // what is in the fist
    thing: Option<([f64; 3], f32)>, // where that is drawn, and how it is turned
    view: Option<([f64; 3], [f64; 3])>, // seen from the eyes: the camera and its way, and the arm is drawn before it
    colors: [[u8; 3]; 3], // skin, sleeve, cuff
}

impl Toss {
    pub fn none() -> Toss {
        Toss { back: 0.0, thrown: -1.0, laid: -1.0, what: item::FIRE_BOTTLE, thing: None, view: None, colors: [[0; 3]; 3] }
    }

    // Before a step: nothing of it is shown until the step says so.
    pub fn unseen(&mut self) {
        self.thing = None;
        self.view = None;
    }

    fn idle(&self) -> bool {
        self.back <= 0.0 && self.thrown < 0.0 && self.laid < 0.0
    }
}

// One hand's place from the middle of the shoulders, and the way it points.
fn tossing(grip: Vec3, hand: Vec3, out: f32) -> Reach {
    Reach { grip: grip, hand: hand.normalized(), pole: Vec3::new(out, -0.55, -0.25).normalized(), palm: Vec3::ZERO }
}

// A piece of the arm seen from the eyes, a six-sided rod from one place (game units about the origin) to another.
fn forearm(out: &mut Batch, from: [f64; 3], to: [f64; 3], r0: f32, r1: f32, c: Color) {
    let (a, b) = (pt(from[0], from[2], from[1]), pt(to[0], to[2], to[1]));
    let long = (b - a).length().max(0.001);
    let x = (b - a) * (1.0 / long);
    let side = x.cross(Vec3::new(0.0, 1.0, 0.0));
    let y = if side.length_sq() > 0.001 { side.normalized().cross(x) } else { Vec3::new(1.0, 0.0, 0.0) };
    rod(out, Space { o: a, size: 0.01, x: x, y: y, z: x.cross(y) }, 0.0, long * 100.0, 0.0, 0.0, r0, r1, c);
}

// What the fight's arms give way to, `amount` of the way: the right arm to `right`, the left to `left`.
fn give_way(was: Overlay, right: Reach, left: Option<Reach>, twist: f32, amount: f32) -> Overlay {
    let mut o = was;
    let kept = if was.on { was.weight } else { 0.0 };
    let (rw, lw) = (if was.right.is_some() { kept * was.rw } else { 0.0 }, if was.left.is_some() { kept * was.lw } else { 0.0 });
    o.on = true;
    o.weight = 1.0;
    o.right = Some(match was.right { Some(r) if rw > 0.0 => lerp_reach(r, right, amount), _ => right });
    o.rw = rw + (1.0 - rw) * amount;
    match left {
        Some(l) => {
            o.left = Some(match was.left { Some(r) if lw > 0.0 => lerp_reach(r, l, amount), _ => l });
            o.lw = lw + (1.0 - lw) * amount;
        }
        None => o.lw = lw * (1.0 - amount),
    }
    o.twist = was.twist * kept * (1.0 - amount) + twist * amount;
    o.lean = was.lean * kept * (1.0 - amount);
    o.chest = was.chest * (1.0 - amount);
    o.key = None;
    o.kw = 0.0;
    o.two = false;
    o
}

impl Survival {
    // Once a step on foot, after the hands have their weapon (survive_fight.rs), whose arms this takes over for a while.
    pub fn toss_step(&mut self, s: &Step, ch: &mut Character, boom: &Boom) {
        let dt = s.dt as f32;
        let mut t = std::mem::replace(&mut self.toss, Toss::none());
        let held = self.blasts.held > 0.0;
        if held {
            t.what = self.blasts.chosen;
            t.back = (t.back + dt / BACK).min(1.0);
            t.thrown = -1.0;
            t.laid = -1.0;
        } else {
            t.back = (t.back - dt / BACK).max(0.0);
        }
        if t.thrown >= 0.0 {
            t.thrown += dt;
            if t.thrown > AFTER {
                t.thrown = -1.0;
            }
        }
        if t.laid >= 0.0 {
            t.laid += dt;
            if t.laid > RISEN {
                t.laid = -1.0;
            }
        }
        for e in self.events.iter() {
            if e.kind == EventKind::Throws {
                t.what = if e.amount as ItemId == 0 { item::FIRE_BOTTLE } else { e.amount as ItemId };
                t.thrown = 0.0;
                t.laid = -1.0;
                t.back = 0.0;
            } else if e.kind == EventKind::Lays {
                t.what = e.amount as ItemId;
                t.thrown = -1.0;
                t.laid = 0.0;
                t.back = 0.0;
            }
        }
        t.thing = None;
        t.view = None;
        if t.idle() {
            self.toss = t;
            return;
        }
        let thrown_kind = survival::blast::throw(t.what).speed > 0.0;
        // ready: the hand behind the ear, the other towards where it will go; a heavy thing that will be put down hangs at the side
        let ready = if thrown_kind {
            tossing(Vec3::new(-0.3, 0.13, -0.24), Vec3::new(0.0, 0.8, -0.6), -1.0)
        } else {
            tossing(Vec3::new(-0.3, -0.44, -0.06), Vec3::new(0.0, -1.0, 0.1), -1.0)
        };
        let ahead = tossing(Vec3::new(0.2, -0.04, 0.42), Vec3::new(0.0, -0.1, 1.0), 1.0);
        let (right, left, twist, amount) = if t.thrown >= 0.0 {
            let k = [0.0, 0.08, 0.16, SWING];
            let grip = along(&k, &[ready.grip, Vec3::new(-0.24, 0.36, 0.04), Vec3::new(-0.1, 0.12, 0.54), Vec3::new(0.06, -0.34, 0.36)], t.thrown);
            let hand = along(&k, &[ready.hand, Vec3::new(0.0, 1.0, 0.1), Vec3::new(0.0, 0.1, 1.0), Vec3::new(0.2, -0.8, 0.5)], t.thrown);
            let twist = along(&k, &[Vec3::new(-0.5, 0.0, 0.0), Vec3::new(-0.2, 0.0, 0.0), Vec3::new(0.25, 0.0, 0.0), Vec3::new(0.4, 0.0, 0.0)], t.thrown).x;
            let amount = 1.0 - ((t.thrown - SWING) / (AFTER - SWING)).max(0.0).min(1.0);
            (tossing(grip, hand, -1.0), Some(tossing(Vec3::new(0.22, -0.22, 0.18), Vec3::new(0.0, -0.6, 0.8), 1.0)), twist, amount)
        } else if t.laid >= 0.0 {
            let down = tossing(Vec3::new(-0.11, -0.46, 0.44), Vec3::new(0.0, -0.6, 0.8), -1.0);
            let both = tossing(Vec3::new(0.11, -0.46, 0.44), Vec3::new(0.0, -0.6, 0.8), 1.0);
            let amount = (t.laid / (PUT * 0.5)).min(1.0) * (1.0 - ((t.laid - PUT) / (RISEN - PUT)).max(0.0).min(1.0));
            (down, Some(both), 0.0, amount)
        } else {
            let a = t.back * t.back * (3.0 - 2.0 * t.back);
            (ready, if thrown_kind { Some(ahead) } else { None }, if thrown_kind { -0.5 } else { 0.0 }, a)
        };
        if amount > 0.0 {
            ch.arms = give_way(ch.arms, right, left, twist, amount);
            ch.invalidate_pose();
            self.fight.held = None; // (the weapon is let hang meanwhile)
        }
        let colors = ch.outfit.palette();
        t.colors = [colors[0], colors[3], colors[4]];
        let in_fist = t.thrown < 0.0 && t.laid < 0.0;
        if boom.sights >= crate::survive_sights::SWAP || boom.close {
            t.view = Some((s.aim.eye, s.aim.look));
        } else if in_fist {
            let model = ch.pose(ch.x, ch.y);
            let bones = ch.bones();
            if bones.len() > HAND_R {
                let wrist = bones[HAND_R].transform_point(Vec3::ZERO);
                let on = bones[HAND_R].transform_dir(Vec3::new(0.0, 1.0, 0.0)).normalized();
                let grip = model.transform_point(wrist + on * PALM);
                t.thing = Some(([ch.x + (grip.x as f64) * 100.0, ch.y + (grip.z as f64) * 100.0, (grip.y as f64) * 100.0], ch.yaw));
            }
        }
        self.toss = t;
    }

    // The thing in the fist, and seen from the eyes the arm that holds it.
    pub fn toss_props(&self, ox: f64, oy: f64, out: &mut Batch) {
        let t = &self.toss;
        if t.idle() {
            return;
        }
        let in_fist = t.thrown < 0.0 && t.laid < 0.0;
        let half = survival::blast::throw(t.what).half;
        if let Some((eye, look)) = t.view {
            // the camera's right and up, in the game's axes
            let flat = (look[0] * look[0] + look[1] * look[1]).sqrt().max(0.01);
            let right = [-look[1] / flat, look[0] / flat, 0.0];
            let up = [-look[2] * look[0] / flat, -look[2] * look[1] / flat, flat];
            if t.thrown > SWING {
                return; // (it has gone out of the picture)
            }
            // the fist: right of the eye, up beside it when ready, across and down as it throws (right, up, ahead, game units)
            let low = Vec3::new(16.0, -24.0, 34.0);
            let fist = if t.thrown >= 0.0 {
                let k = [0.0, 0.08, 0.16, SWING];
                along(&k, &[Vec3::new(17.0, -7.0, 34.0), Vec3::new(13.0, -1.0, 40.0), Vec3::new(4.0, -7.0, 50.0), Vec3::new(-6.0, -25.0, 42.0)], t.thrown)
            } else if t.laid >= 0.0 {
                let a = (t.laid / PUT).min(1.0);
                Vec3::new(12.0, -14.0 - 12.0 * a, 34.0 + 12.0 * a)
            } else {
                let a = t.back * t.back * (3.0 - 2.0 * t.back);
                low + (Vec3::new(17.0, -9.0, 34.0) - low) * a
            };
            let world = |x: f32, y: f32, z: f32| -> [f64; 3] {
                let (x, y, z) = (x as f64, y as f64, z as f64);
                [eye[0] + right[0] * x + up[0] * y + look[0] * z - ox, eye[1] + right[1] * x + up[1] * y + look[1] * z - oy, eye[2] + right[2] * x + up[2] * y + look[2] * z]
            };
            out.mat = MAT_PLAIN;
            let rgb = |c: [u8; 3]| Color::rgb(c[0], c[1], c[2]);
            let (skin, sleeve, cuff) = (rgb(t.colors[0]), rgb(t.colors[1]), rgb(t.colors[2]));
            let (x, y, z) = (fist.x, fist.y, fist.z);
            forearm(out, world(x + 9.0, y - 20.0, z - 12.0), world(x + 1.6, y - 4.4, z - 2.8), 3.6, 2.4, sleeve);
            forearm(out, world(x + 1.6, y - 4.4, z - 2.8), world(x + 0.8, y - 2.8, z - 1.8), 2.5, 1.9, cuff);
            forearm(out, world(x + 0.9, y - 3.2, z - 2.0), world(x, y - 0.3, z), 1.9, 2.1, skin);
            if in_fist {
                // (smaller than it lies on the ground, where it is made to be seen)
                let p = world(x, y, z);
                let from = out.positions.len();
                crate::survive_loot::shape(out, p[0], p[1], p[2] - half * 0.6, 0.9, t.what);
                let mid = pt(p[0], p[2], p[1]);
                for v in out.positions[from..].iter_mut() {
                    *v = mid + (*v - mid) * 0.65;
                }
            }
            return;
        }
        if let Some((p, yaw)) = t.thing {
            crate::survive_loot::shape(out, p[0] - ox, p[1] - oy, p[2] - half, yaw, t.what);
        }
    }
}
