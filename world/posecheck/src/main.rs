// posecheck - the player's figure with something in its hands (worldlib's rig.rs, strikes.rs, survive_held.rs), headless.
//   posecheck [WEAPON]              checks every weapon, way of looking, gait and moment of a blow against the limits below
//   posecheck sheet WEAPON [WHAT]   a picture (FANG v2 frames, bridge/snapshot.mjs): the figure from behind, a front quarter, its right and
//                                   above. WEAPON: a name of NAMES below. WHAT: blow (default), blow2 (the second
//                                   one), met (one that meets something), look (the camera going round), hold (ready, walk, run, sneak),
//                                   lean (out to the left, aimed so, half, half to the right, all the way, crouched left and right, not aimed)
//                                   lie, lieup, crawl, flat: lying down (see lying_sheet)
//   posecheck sheet looks           the states of dress, rich figure and clay: columns a T-shirt; no top and no trousers; a vest over
//                                   nothing, a T-shirt, a hoodie, a jacket, a jacket with a hiking pack; a vest over a jacket, running.
//                                   Rows: front, back, a run from the side and behind (rich), with a pack; front and back (clay)
//   FANG_PARTS=WORD,WORD            what is fitted to the gun of a sheet (suppressor, red_dot, scope, foregrip, bipod, big_magazine ...)
//   FANG_KEYS=FILE                  a blow's keys from a file in place of strikes.rs's (18 numbers a line, as there; # a comment); the last one is held ready

use fang::batch::Batch;
use fang::color::Color;
use fang::host::Host;
use fang::math::{Mat4, Quat, Vec3, PI};
use fang::render::Renderer;
use fang::skin::SoftMesh;
use survival::fit::{self, SLOTS};
use survival::item::{self, ItemId};
use survival::weapon;
use worldlib::character::Character;
use worldlib::lying;
use worldlib::people::{self, Outfit};
use worldlib::rig;
use worldlib::rigdata;
use worldlib::strikes;
use worldlib::slung;
use worldlib::survive_held::{self, Holding, StanceBlend, PALM};

const DT: f32 = 1.0 / 60.0;
const W: i32 = 1600;
const H: i32 = 1000;
const NAMES: [&str; weapon::COUNT] = ["fists", "bat", "knife", "hatchet", "pistol", "shotgun", "rifle", "mosin", "garand", "winchester", "smg", "nail_bat", "spear", "ak", "carbine", "revolver", "sawn_off", "crossbow", "machete", "fire_axe", "crowbar", "sledgehammer"];

const CHEST: usize = 3;
const NECK: usize = 4;
const HEAD: usize = 5;
const LEFT: [usize; 3] = [7, 8, 9];
const RIGHT: [usize; 3] = [11, 12, 13];

// What the figure does while it is looked at.
#[derive(Clone, Copy)]
struct Doing {
    pace: u8, // 0 stands, 1 walks, 2 runs, 3 sprints
    sneak: bool,
    aside: f32,
    rise: f32,
    raised: bool,
    reload: f32,
    met: bool,
    lie: bool,
    close: bool, // beside the open door of a cupboard, or with no room at all for a gun
    give: f32,   // how much of what a gun can come back it has to (survive_room.rs), 0..1
    draw: f32,   // so much is a blow drawn in (survive_swing.rs), 0..1,
    stop: f32,   // and there in its way it is stopped, seconds from when it lands; 10: nowhere
}

const STANDING: Doing = Doing { pace: 0, sneak: false, aside: 0.0, rise: 0.0, raised: false, reload: -1.0, met: false, lie: false, close: false, give: 0.0, draw: 0.0, stop: 10.0 };

struct Figure {
    ch: Character,
    blend: StanceBlend,
    time: f32,
    swung: f32,
    swings: u32,
    close: f32,
    caught: (f32, f32), // Holding's
    keys: Vec<[f32; rig::NUMBERS]>,
    on: [Option<ItemId>; SLOTS], // what is fitted to the gun
}

// The weapon as it is drawn: the middle of the right fist, its x and its y, model space.
#[derive(Clone, Copy)]
struct Held {
    grip: Vec3,
    x: Vec3,
    y: Vec3,
}

fn between(ch: &Character, bone: usize) -> (Vec3, Vec3) {
    let m = ch.bones()[bone];
    (m.transform_point(Vec3::ZERO), m.transform_dir(Vec3::new(0.0, 1.0, 0.0)).normalized())
}

fn fist(ch: &Character, bone: usize) -> Vec3 {
    let (at, along) = between(ch, bone);
    at + along * PALM
}

impl Figure {
    fn new(keys: Vec<[f32; rig::NUMBERS]>) -> Figure {
        let mut ch = Character::new();
        ch.motion.survival = true;
        ch.place(0.0, 0.0, PI);
        Figure { ch: ch, blend: StanceBlend::new(), time: 0.0, swung: 10.0, swings: 0, close: 0.0, caught: (-1.0, 0.0), keys: keys, on: [None; SLOTS] }
    }

    // One step as the game has it (survive_fight.rs, pose_hands).
    fn step(&mut self, w: u8, d: &Doing) -> (Mat4, Held) {
        self.time += DT;
        self.swung += DT;
        self.close = survive_held::drawn_in(self.close, d.close, DT).max(d.draw);
        let t = strikes::clock(w, self.swung, d.met);
        if self.caught.0 >= 0.0 {
            self.caught.0 += DT;
        } else if self.swings > 0 && t >= d.stop && self.swung < 2.0 {
            self.caught = (0.0, t);
        }
        let ahead = (-fang::math::sin(self.ch.yaw), -fang::math::cos(self.ch.yaw));
        self.ch.sneaking = d.sneak;
        self.ch.lie.down = d.lie;
        let dir = if d.pace > 0 { Some(ahead) } else { None };
        if self.ch.prone > 0.0 {
            self.ch.crawl(DT, dir, None, false);
        } else {
            self.ch.step(DT, dir, None, d.pace == 1, d.pace == 3);
        }
        self.ch.animate(DT);
        let def = weapon::def(w);
        let h = Holding {
            weapon: w,
            aim: Vec3::new(0.0, 0.0, 1.0),
            raised: d.raised && def.gun,
            reload: if def.gun { d.reload } else { -1.0 },
            swung: self.swung,
            swings: self.swings,
            met: d.met,
            shot: 10.0,
            upm: self.ch.units_per_metre(),
            speed: self.ch.speed,
            sprint: d.pace == 3,
            crouch: self.ch.crouch,
            phase: self.ch.stride().unwrap_or(0.0),
            time: self.time,
            on: self.on,
            close: self.close,
            give: d.give * survive_held::most(w),
            caught: self.caught,
        };
        let (h, mut stance) = survive_held::arms_now(&mut self.blend, h, d.aside, d.rise, DT, false);
        if !self.keys.is_empty() {
            let t = strikes::clock(w, h.swung + DT, h.met).min(self.keys[self.keys.len() - 1][0]);
            stance.arms.key = Some(rig::moment(&self.keys, t));
        }
        self.ch.motion.arms_at(w, self.swung, self.swings, 10.0);
        self.ch.arms = stance.arms;
        self.ch.lie.grip = lying::LieGrip { kind: lying::kind(w), aside: d.aside, rise: survive_held::lie_rise(d.rise, self.on), reload: h.reload, shot: 10.0, dead: false };
        let (x, y) = (self.ch.x, self.ch.y);
        let m = self.ch.pose(x, y);
        let (mut hx, mut hy) = match self.ch.held {
            Some(h) if !def.gun => (h.haft, h.top),
            _ => (stance.forward, stance.up),
        };
        // (as survive_fight.rs has it)
        let lain = self.ch.lain();
        if lain > 0.0 && def.gun {
            hx = (hx * (1.0 - lain) + self.ch.lie_ahead() * lain).normalized();
            let flat = Vec3::new(0.0, 1.0, 0.0);
            hy = (hy * (1.0 - lain) + (flat - hx * flat.dot(hx)) * lain).normalized();
        }
        (m, Held { grip: fist(&self.ch, RIGHT[2]), x: hx.normalized(), y: hy })
    }

    fn strike(&mut self) {
        self.swung = -DT;
        self.caught = (-1.0, 0.0);
        self.swings += 1;
    }
}

fn degrees(cosine: f32) -> f32 {
    let c = cosine.max(-1.0).min(1.0);
    fang::math::atan2((1.0 - c * c).max(0.0).sqrt(), c) * 57.29578
}

// ---- the checks -------------------------------------------------------------------------------------------------------------

const FAULTS: usize = 7;
const JOINT: f32 = 25.0;
const JOINT_BLOW: f32 = 60.0; // as survivalcheck's motion has it for a blow
const WHAT: [&str; FAULTS] = [
    "an arm is in the trunk, cm",
    "a hand is off the weapon, cm",
    "a wrist bends, degrees",
    "a hand is rolled on its forearm, degrees",
    "an upper arm lies across the chest, degrees past straight ahead",
    "the head is turned on the chest, degrees",
    "the weapon is in the head or the trunk, cm",
];
const LIMIT: [f32; FAULTS] = [3.0, 2.0, 72.0, 48.0, 62.0, 75.0, 3.0];
// (a blow that is drawn in and stopped is between poses that were not made for one another, for a step or two)
const LIMIT_STOP: [f32; FAULTS] = [3.0, 5.0, 80.0, 48.0, 62.0, 75.0, 3.0];
const JOINT_STOP: f32 = 85.0;

// How deep a point is in the trunk: an upright ellipse about the spine, from the hips to below the shoulders; metres.
fn in_trunk(ch: &Character, p: Vec3, slim: f32) -> f32 {
    let low = between(ch, 0).0;
    let high = (between(ch, LEFT[0]).0 + between(ch, RIGHT[0]).0) * 0.5;
    let t = (p.y - low.y) / (high.y - low.y).max(0.1);
    if t < 0.0 || t > 0.86 {
        return 0.0;
    }
    let chest = between(ch, CHEST).0;
    let middle = if p.y < chest.y { low.lerp(chest, ((p.y - low.y) / (chest.y - low.y).max(0.05)).max(0.0).min(1.0)) } else { chest.lerp(high, ((p.y - chest.y) / (high.y - chest.y).max(0.05)).min(1.0)) };
    let across = between(ch, LEFT[0]).0 - between(ch, RIGHT[0]).0;
    let across = Vec3::new(across.x, 0.0, across.z).normalized();
    let front = across.cross(Vec3::new(0.0, 1.0, 0.0));
    let v = p - middle;
    let (a, b) = (v.dot(across) / (0.165 * slim), v.dot(front) / (0.125 * slim));
    let d = (a * a + b * b).sqrt();
    if d >= 1.0 { 0.0 } else { (1.0 - d) * 0.125 * slim }
}

fn faults(f: &Figure, w: u8, d: &Doing, h: &Held) -> [f32; FAULTS] {
    let ch = &f.ch;
    let gun = weapon::def(w).gun;
    let mut out = [0.0f32; FAULTS];
    let armed = [strikes::two_handed(w) || (gun && survive_held::gun_hold(w).map_or(true, |g| g.0)) || (gun && (d.raised || d.reload >= 0.0 || d.pace != 3)), true];
    let across = (between(ch, LEFT[0]).0 - between(ch, RIGHT[0]).0).normalized();
    for n in 0..2 {
        if !armed[n] {
            continue;
        }
        let bones = if n == 0 { LEFT } else { RIGHT };
        let (shoulder, elbow, wrist) = (between(ch, bones[0]).0, between(ch, bones[1]).0, between(ch, bones[2]).0);
        let palm = fist(ch, bones[2]);
        // the forearm and the fist whole, the upper arm from its middle on
        for k in 0..5 {
            let s = k as f32 / 4.0;
            out[0] = out[0].max(in_trunk(ch, elbow.lerp(wrist, s), 1.0));
        }
        out[0] = out[0].max(in_trunk(ch, palm, 1.0)).max(in_trunk(ch, shoulder.lerp(elbow, 0.75), 0.8));
        if n == 0 && !gun {
            // on the haft: how far the left fist is from its line
            let v = palm - h.grip;
            out[1] = (v - h.x * v.dot(h.x)).length().max((v.length() - rig::FISTS_APART).abs());
        }
        let bend = degrees(between(ch, bones[1]).1.dot(between(ch, bones[2]).1));
        out[2] = out[2].max(bend);
        // the roll of the hand's palm about the forearm, against how the two rest
        out[3] = out[3].max(rig_roll(ch, bones));
        let own = if n == 0 { across } else { -across };
        out[4] = out[4].max(degrees((elbow - shoulder).normalized().dot(own)) - 90.0);
    }
    let (c, e) = (ch.bones()[CHEST], ch.bones()[HEAD]);
    let front = |m: &Mat4| { let v = m.transform_dir(Vec3::new(0.0, 0.0, 1.0)); Vec3::new(v.x, 0.0, v.z).normalized() };
    out[5] = degrees(front(&c).dot(front(&e)));
    // the haft, from past the fists to its head (13 cm steps; a gun's stock is meant to touch)
    if !gun && w != weapon::FISTS {
        let long = strikes::long(w);
        let skull = between(ch, NECK).0.lerp(between(ch, HEAD).0 + between(ch, HEAD).1 * 0.13, 0.75);
        for k in 1..9 {
            let p = h.grip + h.x * (long * k as f32 / 8.0);
            out[6] = out[6].max(in_trunk(ch, p, 1.0)).max(0.12 - (p - skull).length());
        }
    }
    out[0] *= 100.0;
    out[1] *= 100.0;
    out[6] *= 100.0;
    out
}

// The roll of a hand about its forearm, from its rest, degrees.
fn rig_roll(ch: &Character, bones: [usize; 3]) -> f32 {
    let mats = ch.bones();
    let (f, h) = (mats[bones[1]], mats[bones[2]]);
    // at rest hand and forearm have nearly the same axes (rigdata::REST_ROT): the side axis of one seen in the other
    let along = f.transform_dir(Vec3::new(0.0, 1.0, 0.0)).normalized();
    let a = f.transform_dir(Vec3::new(1.0, 0.0, 0.0)).normalized();
    let hand_along = h.transform_dir(Vec3::new(0.0, 1.0, 0.0)).normalized();
    let b = h.transform_dir(Vec3::new(1.0, 0.0, 0.0)).normalized();
    // the bend taken off
    let axis = hand_along.cross(along);
    let b = if axis.length() > 0.001 { Quat::from_axis_angle(axis.normalized(), degrees(hand_along.dot(along)) / 57.29578).rotate(b) } else { b };
    degrees(a.dot(b))
}

struct Worst {
    v: [f32; FAULTS],
    at: [String; FAULTS],
    turn: f32, // the most the drawn weapon turns in a step, degrees,
    was: Option<Held>,
    joint: f32, // the most an arm's or the trunk's bone turns about its parent in a step, degrees
    joint_at: String,
    bones: Vec<Mat4>,
}

impl Worst {
    fn new() -> Worst {
        Worst { v: [0.0; FAULTS], at: Default::default(), turn: 0.0, was: None, joint: 0.0, joint_at: String::new(), bones: Vec::new() }
    }

    fn take(&mut self, f: &Figure, w: u8, d: &Doing, h: Held, at: &dyn Fn() -> String) {
        let v = faults(f, w, d, &h);
        for i in 0..FAULTS {
            if v[i] > self.v[i] {
                self.v[i] = v[i];
                self.at[i] = at();
            }
        }
        let mats = f.ch.bones();
        let mut local = Vec::new();
        for i in 0..14 {
            local.push(if i == 0 { mats[0] } else { mats[rigdata::PARENTS[i] as usize].inverse_rigid().mul(&mats[i]) });
        }
        if self.was.is_some() {
            for i in 1..14 {
                let t = self.bones[i].inverse_rigid().mul(&local[i]);
                let a = degrees((t.m[0] + t.m[5] + t.m[10] - 1.0) * 0.5);
                if a > self.joint {
                    self.joint = a;
                    self.joint_at = format!("{}, {}", rigdata::BONE_NAMES[i], at());
                }
            }
        }
        self.bones = local;
        if let Some(o) = self.was {
            self.turn = self.turn.max(degrees(o.x.dot(h.x)));
        }
        self.was = Some(h);
    }

    fn line(&self, name: &str, quick: bool) -> u32 {
        self.within(name, if quick { JOINT_BLOW } else { JOINT }, &LIMIT)
    }

    fn within(&self, name: &str, limit: f32, most: &[f32; FAULTS]) -> u32 {
        let mut bad = 0;
        if self.joint > limit {
            bad += 1;
            println!("FAIL  {}: a joint turns {} degrees in a step (at most {}): {}", name, self.joint.round() as i32, limit as i32, self.joint_at);
        }
        for i in 0..FAULTS {
            if self.v[i] > most[i] {
                bad += 1;
                println!("FAIL  {}: {}: {} (at most {}) {}", name, WHAT[i], self.v[i].round() as i32, most[i] as i32, self.at[i]);
            }
        }
        let n: Vec<String> = self.v.iter().map(|v| format!("{}", v.round() as i32)).collect();
        println!("{}  {}: {}; a step turns the weapon {}, a joint {}", if bad == 0 { "PASS" } else { "    " }, name, n.join(" "), self.turn.round() as i32, self.joint.round() as i32);
        bad
    }
}

const PACES: [&str; 4] = ["standing", "walking", "running", "sprinting"];

// ---- lying down (lying.rs) --------------------------------------------------------------------------------------------------

const LOW: usize = 6;
const LOW_WHAT: [&str; LOW] = [
    "something is under the ground, cm",
    "an arm is in the trunk, cm",
    "the left hand is off the gun, cm",
    "a wrist bends, degrees",
    "a hand is rolled on its forearm, degrees",
    "a knee bends backwards, cm",
];
const LOW_LIMIT: [f32; LOW] = [3.0, 4.0, 9.0, 80.0, 60.0, 5.0];

// The way the hips' front faces in a pose, given what it is in the hips' own frame.
fn front_of(ch: &Character, own: Vec3) -> Vec3 {
    ch.bones()[0].transform_dir(own).normalized()
}

fn low_faults(f: &Figure, w: u8, d: &Doing, h: &Held, own: Vec3) -> [f32; LOW] {
    let ch = &f.ch;
    let gun = weapon::def(w).gun;
    let at = |bone: usize| between(ch, bone).0;
    let mut out = [0.0f32; LOW];
    // the joints: hips, trunk, head, arms, legs, feet; and the fists
    for bone in [0, 1, 2, 3, 4, 5, 8, 9, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21] {
        out[0] = out[0].max(-at(bone).y);
    }
    out[0] = out[0].max(-fist(ch, LEFT[2]).y).max(-fist(ch, RIGHT[2]).y);
    let long = if gun { survive_held::muzzle(w).0 / ch.units_per_metre() } else { strikes::long(w) };
    if w != weapon::FISTS {
        for k in 1..9 {
            out[0] = out[0].max(-(h.grip + h.x * (long * k as f32 / 8.0)).y);
        }
    }
    // the trunk as a thick line from the hips over the chest to the neck
    let spine = [at(0), at(CHEST), at(NECK)];
    for n in 0..2 {
        let bones = if n == 0 { LEFT } else { RIGHT };
        let (elbow, wrist) = (at(bones[1]), at(bones[2]));
        for k in 0..5 {
            let p = elbow.lerp(wrist, k as f32 / 4.0);
            for s in 0..2 {
                let (a, b) = (spine[s], spine[s + 1]);
                let t = ((p - a).dot(b - a) / (b - a).length_sq()).max(0.0).min(1.0);
                out[1] = out[1].max(0.09 - (p - a.lerp(b, t)).length());
            }
        }
        out[3] = out[3].max(degrees(between(ch, bones[1]).1.dot(between(ch, bones[2]).1)));
        out[4] = out[4].max(rig_roll(ch, bones).abs());
    }
    if d.lie && ch.prone >= 1.0 && lying::kind(w) == lying::LONG && d.reload < 0.0 {
        let v = fist(ch, LEFT[2]) - h.grip;
        out[2] = (v - h.x * v.dot(h.x)).length();
    }
    let front = front_of(ch, own);
    for leg in [[14, 15, 16], [18, 19, 20]] {
        let (hip, knee, ankle) = (at(leg[0]), at(leg[1]), at(leg[2]));
        let line = (ankle - hip).normalized();
        let off = (knee - hip) - line * (knee - hip).dot(line);
        out[5] = out[5].max(-off.dot(front));
    }
    for i in [0, 1, 2, 5] {
        out[i] *= 100.0;
    }
    out
}

fn low_check(only: &str) -> u32 {
    println!("      lying: under the ground cm, arm in the trunk cm, off the gun cm, wrist, roll, knee backwards cm");
    // the hips' front in their own frame, from a figure that stands
    let own = {
        let mut f = Figure::new(Vec::new());
        f.step(weapon::FISTS, &STANDING);
        f.ch.bones()[0].inverse_rigid().transform_dir(Vec3::new(0.0, 0.0, 1.0))
    };
    let mut bad = 0;
    for w in 0..weapon::COUNT as u8 {
        if only != "" && only != NAMES[w as usize] {
            continue;
        }
        let gun = weapon::def(w).gun;
        for what in ["down and up", "still", "crawling", "aiming"] {
            if (what == "aiming") && !gun {
                continue;
            }
            let mut worst = [0.0f32; LOW];
            let mut where_at: [String; LOW] = Default::default();
            let mut joint = 0.0f32;
            let mut joint_at = String::new();
            for walking in 0..(if what == "down and up" { 2 } else { 1 }) {
                let mut f = Figure::new(Vec::new());
                let mut d = STANDING;
                d.raised = what == "aiming";
                d.pace = walking;
                for _i in 0..60 {
                    f.step(w, &d);
                }
                d.lie = true;
                if what != "down and up" {
                    d.pace = 0;
                    for _i in 0..90 {
                        f.step(w, &d);
                    }
                    d.pace = if what == "crawling" { 1 } else { 0 };
                }
                let mut was: Vec<Mat4> = Vec::new();
                for i in 0..240 {
                    match what {
                        "down and up" => {
                            // down, up again, and back down half way through getting up
                            d.lie = i < 70 || (i >= 140 && i < 165) || i >= 180;
                            if d.lie {
                                d.pace = 0;
                            }
                        }
                        "still" => d.reload = if gun && i >= 60 && i < 180 { (i - 60) as f32 / 120.0 } else { -1.0 },
                        "aiming" => {
                            d.rise = 0.7 * fang::math::sin(i as f32 / 120.0 * PI);
                            d.aside = 0.8 * fang::math::sin(i as f32 / 80.0 * PI);
                        }
                        _ => {}
                    }
                    let (_, h) = f.step(w, &d);
                    let v = low_faults(&f, w, &d, &h, own);
                    for k in 0..LOW {
                        if v[k] > worst[k] {
                            worst[k] = v[k];
                            where_at[k] = format!("step {}, down {:.2}{}", i, f.ch.prone, if walking == 1 { ", from a walk" } else { "" });
                        }
                    }
                    let mats = f.ch.bones();
                    let local: Vec<Mat4> = (0..rigdata::BONES).map(|b| if b == 0 { mats[0] } else { mats[rigdata::PARENTS[b] as usize].inverse_rigid().mul(&mats[b]) }).collect();
                    if !was.is_empty() {
                        // (the feet's own turn is not seen)
                        for b in [1, 2, 3, 4, 5, 7, 8, 11, 12, 14, 15, 18, 19] {
                            let t = was[b].inverse_rigid().mul(&local[b]);
                            let a = degrees((t.m[0] + t.m[5] + t.m[10] - 1.0) * 0.5);
                            if a > joint {
                                joint = a;
                                joint_at = format!("{}, step {}, down {:.2}", rigdata::BONE_NAMES[b], i, f.ch.prone);
                            }
                        }
                    }
                    was = local;
                }
            }
            let name = format!("{} lying, {}", NAMES[w as usize], what);
            let before = bad;
            if joint > JOINT {
                bad += 1;
                println!("FAIL  {}: a joint turns {} degrees in a step (at most {}): {}", name, joint.round() as i32, JOINT as i32, joint_at);
            }
            for k in 0..LOW {
                if worst[k] > LOW_LIMIT[k] {
                    bad += 1;
                    println!("FAIL  {}: {}: {} (at most {}) {}", name, LOW_WHAT[k], worst[k].round() as i32, LOW_LIMIT[k] as i32, where_at[k]);
                }
            }
            let n: Vec<String> = worst.iter().map(|v| format!("{}", v.round() as i32)).collect();
            println!("{}  {}: {}; a joint {}", if bad == before { "PASS" } else { "    " }, name, n.join(" "), joint.round() as i32);
        }
    }
    bad
}

fn check(only: &str, keys: &Vec<[f32; rig::NUMBERS]>) -> u32 {
    println!("      in the trunk cm, off the weapon cm, wrist, roll, arm across, head, weapon in the body cm");
    let mut bad = 0;
    for w in 1..weapon::COUNT as u8 {
        let gun = weapon::def(w).gun;
        if only != "" && only != NAMES[w as usize] {
            continue;
        }
        // held ready: the camera all the way round, slowly, both ways, at every pace
        let mut worst = Worst::new();
        for pace in 0..4u8 {
            for sneak in 0..(if pace < 3 { 2 } else { 1 }) {
                let mut f = Figure::new(keys.clone());
                let mut d = STANDING;
                d.pace = pace;
                d.sneak = sneak == 1;
                for _i in 0..60 {
                    f.step(w, &d);
                }
                worst.was = None;
                for i in 0..480 {
                    let a = i as f32 / 480.0 * 4.0 * PI;
                    d.aside = if a < 2.0 * PI { wrapped(a) } else { wrapped(-a) };
                    let (_, h) = f.step(w, &d);
                    worst.take(&f, w, &d, h, &|| format!("{}{}, looking {} degrees aside", PACES[pace as usize], if d.sneak { " bent" } else { "" }, (d.aside * 57.29578).round() as i32));
                }
            }
        }
        bad += worst.line(&format!("{} held", NAMES[w as usize]), false);
        // held in, beside the open door of a cupboard, and into that and out of it again
        let mut worst = Worst::new();
        for pace in 0..3u8 {
            for sneak in 0..2 {
                let mut f = Figure::new(keys.clone());
                let mut d = STANDING;
                d.pace = pace;
                d.sneak = sneak == 1;
                for _i in 0..60 {
                    f.step(w, &d);
                }
                for i in 0..480 {
                    d.close = i % 160 < 110;
                    d.aside = 1.2 * fang::math::sin(i as f32 / 240.0 * PI);
                    let (_, h) = f.step(w, &d);
                    worst.take(&f, w, &d, h, &|| format!("{}{}, step {}, looking {} degrees aside", PACES[pace as usize], if d.sneak { " bent" } else { "" }, i, (d.aside * 57.29578).round() as i32));
                }
                worst.was = None;
            }
        }
        bad += worst.line(&format!("{} held in", NAMES[w as usize]), false);
        if gun {
            // aimed: up and down, and to the side as far as the feet lag behind; and loaded
            let mut worst = Worst::new();
            for sneak in 0..2 {
                for j in 0..5 {
                    let mut f = Figure::new(keys.clone());
                    let mut d = STANDING;
                    d.sneak = sneak == 1;
                    d.raised = true;
                    d.aside = (j as f32 - 2.0) * 0.3;
                    for i in 0..160 {
                        d.rise = if i < 40 { 0.0 } else { 0.7 * fang::math::sin((i - 40) as f32 / 120.0 * 2.0 * PI) };
                        let (_, h) = f.step(w, &d);
                        if i >= 40 {
                            worst.take(&f, w, &d, h, &|| format!("aimed {} aside, {} up{}", (d.aside * 57.29578).round() as i32, (d.rise * 57.29578).round() as i32, if d.sneak { ", bent" } else { "" }));
                        }
                    }
                    worst.was = None;
                }
            }
            bad += worst.line(&format!("{} aimed", NAMES[w as usize]), false);
            // aimed at what is so near that it has to come back, all the way, and then upright; and out of that again
            let mut worst = Worst::new();
            for sneak in 0..2 {
                for j in 0..5 {
                    let mut f = Figure::new(keys.clone());
                    let mut d = STANDING;
                    d.sneak = sneak == 1;
                    d.raised = true;
                    d.aside = (j as f32 - 2.0) * 0.3;
                    for _i in 0..60 {
                        f.step(w, &d);
                    }
                    for i in 0..480 {
                        d.rise = 0.5 * fang::math::sin(i as f32 / 160.0 * PI);
                        d.give = (1.0 - fang::math::cos(i as f32 / 60.0 * PI)) * 0.5;
                        d.close = i % 240 > 130 && i % 240 < 200;
                        let (_, h) = f.step(w, &d);
                        worst.take(&f, w, &d, h, &|| format!("{} back, close {}, aimed {} aside, {} up{}", (d.give * 100.0).round() as i32, d.close, (d.aside * 57.29578).round() as i32, (d.rise * 57.29578).round() as i32, if d.sneak { ", bent" } else { "" }));
                    }
                    worst.was = None;
                }
            }
            bad += worst.line(&format!("{} aimed without room", NAMES[w as usize]), false);
            let mut worst = Worst::new();
            let mut f = Figure::new(keys.clone());
            let mut d = STANDING;
            for i in 0..340 {
                // (the second time with no room ahead)
                d.close = i > 150;
                let i = i % 170;
                d.reload = if i < 20 { 0.0 } else { (i - 20) as f32 / 150.0 };
                let (_, h) = f.step(w, &d);
                if i == 0 {
                    worst.was = None;
                }
                if i >= 20 {
                    worst.take(&f, w, &d, h, &|| format!("{} of the way through loading", (d.reload * 100.0).round() as i32));
                }
            }
            bad += worst.line(&format!("{} loaded", NAMES[w as usize]), false);
        } else {
            for met in 0..2 {
                let mut worst = Worst::new();
                for pace in 0..4u8 {
                    for sneak in 0..(if pace < 3 { 2 } else { 1 }) {
                        let mut f = Figure::new(keys.clone());
                        let mut d = STANDING;
                        d.pace = pace;
                        d.sneak = sneak == 1;
                        d.met = met == 1;
                        for _i in 0..60 {
                            f.step(w, &d);
                        }
                        for n in 0..2 {
                            f.strike();
                            for i in 0..((weapon::def(w).cooldown * 60.0) as i32) {
                                let (_, h) = f.step(w, &d);
                                worst.take(&f, w, &d, h, &|| format!("{}{}, blow {}, step {}", PACES[pace as usize], if d.sneak { " bent" } else { "" }, n + 1, i));
                            }
                        }
                        worst.was = None;
                    }
                }
                bad += worst.line(&format!("{} swung{}", NAMES[w as usize], if met == 1 { " and met" } else { "" }), true);
            }
            // drawn in more and more, and stopped sooner and later, or not at all
            let mut worst = Worst::new();
            for pace in 0..2u8 {
                // (before a wall it is stopped as it lands, drawn in however far; later only by what is at the side, and hardly drawn in)
                for b in 0..5 {
                    for a in 0..(if b == 0 || b == 4 { 5 } else { 2 }) {
                        let mut f = Figure::new(keys.clone());
                        let mut d = STANDING;
                        d.pace = pace;
                        for _i in 0..60 {
                            f.step(w, &d);
                        }
                        d.met = b < 4;
                        d.stop = if b < 4 { strikes::MEET + 0.001 + 0.035 * b as f32 } else { 10.0 };
                        for n in 0..2 {
                            f.strike();
                            for i in 0..((weapon::def(w).cooldown * 60.0) as i32) {
                                // (drawn in while it comes round or goes back; when it is out it would be stopped)
                                let t = strikes::clock(w, f.swung + DT, d.met);
                                let held = i < 45 && (t <= strikes::MEET || t > 0.35 || f.caught.0 >= 0.0);
                                d.draw = if held { (a as f32 * 0.25).min(d.draw + DT / 0.05).max(d.draw - DT / 0.15) } else { (d.draw - DT / 0.15).max(0.0) };
                                let (_, h) = f.step(w, &d);
                                worst.take(&f, w, &d, h, &|| format!("{}, blow {}, step {}, {} drawn in, stopped at {}", PACES[pace as usize], n + 1, i, d.draw, d.stop));
                            }
                        }
                        worst.was = None;
                    }
                }
            }
            bad += worst.within(&format!("{} swung without room", NAMES[w as usize]), JOINT_STOP, &LIMIT_STOP);
        }
    }
    bad
}

// ---- fitted parts (survive_held.rs, `parts`) -------------------------------------------------------------------------------

const PARTS: usize = 4;
const PART_WHAT: [&str; PARTS] = [
    "a part is in the head or the trunk, cm",
    "a part is under the ground, cm",
    "the left hand is off the foregrip, cm",
    "the muzzle is off the suppressor's end, mm",
];
const PART_LIMIT: [f32; PARTS] = [3.0, 3.0, 4.0, 2.0];

// What is tried on a gun: each part it takes alone, and two ways of having all its places filled.
fn variants(w: u8) -> Vec<(String, [Option<ItemId>; SLOTS])> {
    let mut out = Vec::new();
    let all = [item::SUPPRESSOR, item::MUFFLER, item::RED_DOT, item::SCOPE, item::FOREGRIP, item::BIPOD, item::BIG_MAGAZINE];
    let mut full = [[None; SLOTS]; 2];
    for &p in all.iter() {
        if let (true, Some(slot)) = (fit::fits(w, p), fit::slot_of(p)) {
            let mut on = [None; SLOTS];
            on[slot] = Some(p);
            out.push((item::WORDS[p as usize].to_string(), on));
            // the first of a place goes into the first filling, the last into the second
            if full[0][slot].is_none() {
                full[0][slot] = Some(p);
            }
            full[1][slot] = Some(p);
        }
    }
    out.push(("all".to_string(), full[0]));
    if full[1] != full[0] {
        out.push(("all, the others".to_string(), full[1]));
    }
    out
}

// The points of what is fitted, model metres: the corners of its triangles and the middles of their sides.
fn part_points(f: &Figure, w: u8, h: &Held, lying: bool) -> Vec<Vec3> {
    let mut b = Batch::new();
    let y = h.y - h.x * h.y.dot(h.x);
    survive_held::build_parts(&mut b, w, h.grip, h.x, y.normalized(), f.on, lying, 100.0 / f.ch.units_per_metre());
    let mut out = Vec::new();
    for t in 0..b.triangle_count() {
        let p = [b.positions[b.indices[3 * t] as usize], b.positions[b.indices[3 * t + 1] as usize], b.positions[b.indices[3 * t + 2] as usize]];
        for i in 0..3 {
            out.push(p[i]);
            out.push(p[i].lerp(p[(i + 1) % 3], 0.5));
        }
    }
    out
}

fn part_faults(f: &Figure, w: u8, d: &Doing, h: &Held) -> [f32; PARTS] {
    let ch = &f.ch;
    let flat = d.lie && ch.prone >= 1.0;
    let mut out = [0.0f32; PARTS];
    let points = part_points(f, w, h, flat);
    let skull = between(ch, NECK).0.lerp(between(ch, HEAD).0 + between(ch, HEAD).1 * 0.13, 0.75);
    let (end, _) = survive_held::muzzle_fitted(w, f.on);
    let mut farthest = 0.0f32;
    for p in points.iter() {
        if !d.lie {
            out[0] = out[0].max(in_trunk(ch, *p, 1.0) * 100.0).max((0.12 - (*p - skull).length()) * 100.0);
        }
        out[1] = out[1].max(-p.y * 100.0);
        farthest = farthest.max((*p - h.grip).dot(h.x));
    }
    if f.on[fit::MUZZLE].is_some() {
        out[3] = (farthest * ch.units_per_metre() - end).abs() * 30.0;
    }
    if let Some((x, y)) = survive_held::grip_place(w) {
        if f.on[fit::RAIL] == Some(item::FOREGRIP) && !d.lie && d.reload < 0.0 {
            let upm = ch.units_per_metre();
            let up = (h.y - h.x * h.y.dot(h.x)).normalized();
            let at = h.grip + h.x * (x / upm) + up * ((y - survive_held::GRIP_FIST) / upm);
            out[2] = (fist(ch, LEFT[2]) - at).length() * 100.0;
        }
    }
    out
}

// Every gun with every part it takes, one at a time and all together: held, aimed, fired from, loaded and lying, the arms keep their limits and
// the parts stay out of the body and the ground. (A shot does not move the figure's arms here: its kick is survivalcheck's.)
fn fitted_check(only: &str) -> u32 {
    println!("      fitted: a part in the body cm, under the ground cm, left hand off the grip cm, muzzle off the can mm; then the arms as above");
    let own = {
        let mut f = Figure::new(Vec::new());
        f.step(weapon::FISTS, &STANDING);
        f.ch.bones()[0].inverse_rigid().transform_dir(Vec3::new(0.0, 0.0, 1.0))
    };
    let mut bad = 0;
    for w in 1..weapon::COUNT as u8 {
        if !fit::takes_parts(w) || (only != "" && only != NAMES[w as usize]) {
            continue;
        }
        for (name, on) in variants(w) {
            let mut worst = [0.0f32; PARTS];
            let mut where_at: [String; PARTS] = Default::default();
            let mut arms = Worst::new();
            let mut low = [0.0f32; LOW];
            // held at every pace, then aimed up and down and to the sides, then loaded; then down on the ground
            for part in ["held", "aimed", "loaded", "lying"] {
                let runs = match part { "held" => 4, "aimed" => 3, _ => 1 };
                for run in 0..runs {
                    let mut f = Figure::new(Vec::new());
                    f.on = on;
                    let mut d = STANDING;
                    if part == "held" {
                        d.pace = run;
                    }
                    d.raised = part == "aimed" || part == "lying";
                    if part == "aimed" {
                        d.aside = (run as f32 - 1.0) * 0.6;
                    }
                    for _i in 0..60 {
                        f.step(w, &d);
                    }
                    arms.was = None;
                    let steps = if part == "lying" { 420 } else { 160 };
                    for i in 0..steps {
                        let turn = i as f32 / steps as f32 * 2.0 * PI;
                        match part {
                            "held" => d.aside = wrapped(turn),
                            "aimed" => d.rise = 0.7 * fang::math::sin(turn),
                            "loaded" => d.reload = i as f32 / steps as f32,
                            _ => {
                                // down, still, loading, aiming about, crawling
                                d.lie = true;
                                d.reload = if i >= 90 && i < 180 { (i - 90) as f32 / 90.0 } else { -1.0 };
                                let aim = i >= 180 && i < 300;
                                d.rise = if aim { 0.7 * fang::math::sin((i - 180) as f32 / 60.0 * PI) } else { 0.0 };
                                d.aside = if aim { 0.8 * fang::math::sin((i - 180) as f32 / 40.0 * PI) } else { 0.0 };
                                d.pace = if i >= 300 { 1 } else { 0 };
                            }
                        }
                        let (_, h) = f.step(w, &d);
                        let v = part_faults(&f, w, &d, &h);
                        for k in 0..PARTS {
                            if v[k] > worst[k] {
                                worst[k] = v[k];
                                where_at[k] = format!("{}, run {}, step {}", part, run, i);
                            }
                        }
                        if part == "lying" {
                            let v = low_faults(&f, w, &d, &h, own);
                            for k in 0..LOW {
                                low[k] = low[k].max(v[k]);
                            }
                        } else {
                            arms.take(&f, w, &d, h, &|| format!("{}, run {}, step {}", part, run, i));
                        }
                    }
                }
            }
            let title = format!("{} with {}", NAMES[w as usize], name);
            let before = bad;
            bad += arms.line(&title, false);
            for k in 0..PARTS {
                if worst[k] > PART_LIMIT[k] {
                    bad += 1;
                    println!("FAIL  {}: {}: {} (at most {}) {}", title, PART_WHAT[k], worst[k].round() as i32, PART_LIMIT[k] as i32, where_at[k]);
                }
            }
            for k in 0..LOW {
                if low[k] > LOW_LIMIT[k] {
                    bad += 1;
                    println!("FAIL  {} lying: {}: {} (at most {})", title, LOW_WHAT[k], low[k].round() as i32, LOW_LIMIT[k] as i32);
                }
            }
            let n: Vec<String> = worst.iter().map(|v| format!("{}", v.round() as i32)).collect();
            println!("{}  {}, its parts: {}", if bad == before { "PASS" } else { "    " }, title, n.join(" "));
        }
    }
    bad
}

// The hand that works the Mosin's bolt passes the scope: how near its middle comes to it, through a whole turn of the bolt, in units.
fn bolt_check(only: &str) -> u32 {
    if only != "" && only != "mosin" {
        return 0;
    }
    let mut on = [None; SLOTS];
    on[fit::SIGHT] = Some(item::SCOPE);
    let (x, y) = (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
    let mut b = Batch::new();
    survive_held::build_parts(&mut b, weapon::MOSIN, Vec3::ZERO, x, y, on, false, 100.0);
    let mut near = 1.0e9f32;
    for i in 0..101 {
        let h = Holding { weapon: weapon::MOSIN, aim: x, raised: true, reload: -1.0, swung: 10.0, swings: 0, met: false, shot: weapon::def(weapon::MOSIN).cooldown as f32 * i as f32 / 100.0, upm: 1.0, speed: 0.0, sprint: false, crouch: 0.0, phase: 0.0, time: 0.0, on: on, close: 0.0, give: 0.0, caught: (-1.0, 0.0) };
        let hand = survive_held::hand_motion(h, x, y);
        for t in 0..b.triangle_count() {
            let p = [b.positions[b.indices[3 * t] as usize], b.positions[b.indices[3 * t + 1] as usize], b.positions[b.indices[3 * t + 2] as usize]];
            near = near.min((p[0] - hand).length()).min(((p[0] + p[1] + p[2]) * (1.0 / 3.0) - hand).length());
        }
    }
    let ok = near >= 1.0;
    println!("{}  mosin with scope: the bolt's hand stays {:.1} units clear of it", if ok { "PASS" } else { "FAIL" }, near);
    if ok { 0 } else { 1 }
}

fn wrapped(a: f32) -> f32 {
    worldlib::character::wrap_angle(a)
}

// ---- the pictures -----------------------------------------------------------------------------------------------------------

// What FANG_PARTS names, for a sheet.
fn read_parts() -> [Option<ItemId>; SLOTS] {
    let mut on = [None; SLOTS];
    if let Ok(list) = std::env::var("FANG_PARTS") {
        for word in list.split(',') {
            match item::find(word).and_then(|p| fit::slot_of(p).map(|s| (s, p))) {
                Some((slot, p)) => on[slot] = Some(p),
                None => eprintln!("no part called {}", word),
            }
        }
    }
    on
}

fn sheet(w: u8, what: &str, keys: Vec<[f32; rig::NUMBERS]>) {
    let columns = 8;
    let mut r = Renderer::new(W, H);
    r.light_dir = Vec3::new(-0.35, 0.8, 0.5);
    r.ambient = 0.5;
    r.fog_color = Color::rgb(186, 200, 214);
    r.fog_start = 900.0;
    r.fog_end = 1000.0;
    let pitch = 12.0f32 * PI / 180.0;
    r.camera.fov_y = 20.0 * PI / 180.0;
    r.camera.near = 0.2;
    r.camera.far = 900.0;
    r.camera.orientation = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), -pitch);
    let dist = 14.0f32;
    r.camera.position = Vec3::new(0.0, fang::math::sin(pitch), fang::math::cos(pitch)) * dist;
    let up = Vec3::new(0.0, fang::math::cos(pitch), -fang::math::sin(pitch));
    let tall = 2.0 * dist * fang::math::tan(r.camera.fov_y * 0.5);
    let wide = tall * W as f32 / H as f32;
    let scale = tall / 4.0 / 0.82;
    // the steps after the click that are shown
    let steps: [i32; 8] = if weapon::wind_up(w) > 0.0 { [-1, 2, 4, 6, 7, 10, 16, 27] } else { [-1, 0, 2, 4, 7, 12, 20, 32] };
    let mut host = Host::new(W, H);
    while host.poll().is_some() {
        r.begin_frame(Color::rgb(186, 200, 214));
        for c in 0..columns {
            let mut f = Figure::new(keys.clone());
            dress_for_sheet(&mut f.ch);
            f.on = read_parts();
            let mut d = STANDING;
            d.met = what == "met";
            let mut last = None;
            if what == "look" {
                d.aside = wrapped((c as f32) * PI / 4.0);
            }
            if what == "hold" {
                d.pace = [0, 1, 1, 2, 2, 3, 3, 0][c];
                d.sneak = c == 7;
            }
            if what == "aim" {
                d.raised = true;
                d.rise = (c as f32 - 3.5) * 0.18;
            }
            if what == "load" || what == "loadin" {
                d.reload = (c as f32) / 7.0;
                d.close = what == "loadin"; // with no room ahead
            }
            if what == "room" {
                // aimed, and farther and farther back; the last two with no room at all
                d.raised = true;
                d.give = (c as f32 / 5.0).min(1.0);
                d.close = c > 5;
                d.sneak = c == 7;
            }
            if what == "lean" {
                d.raised = c != 0 && c != 7;
                d.sneak = c == 5 || c == 6;
                f.ch.peek.out = [-1.0, -1.0, -0.5, 0.5, 1.0, -1.0, 1.0, 1.0][c];
            }
            let settle = 70 + if what == "hold" { (c as i32 % 2) * 17 } else { 0 };
            for _i in 0..settle {
                last = Some(f.step(w, &d));
            }
            if what == "in" {
                // drawn in beside the open door of a cupboard, and there bent
                d.close = true;
                d.sneak = c == 7;
                for _i in 0..[0, 4, 8, 12, 16, 20, 40, 60][c] {
                    last = Some(f.step(w, &d));
                }
            }
            if what == "stop" {
                // against something at the side: a little drawn in, stopped as it is ahead, and back
                d.met = true;
                d.draw = 0.25;
                d.stop = 0.02;
            }
            if what == "blow" || what == "blow2" || what == "met" || what == "stop" {
                if what == "blow2" {
                    f.strike();
                    for _i in 0..48 {
                        last = Some(f.step(w, &d));
                    }
                }
                if steps[c] >= 0 {
                    f.strike();
                    for _i in 0..(steps[c] + 1) {
                        last = Some(f.step(w, &d));
                    }
                }
            }
            let (_, h) = match last {
                Some(l) => l,
                None => return,
            };
            let k = 0.01 * f.ch.units_per_metre();
            for row in 0..4 {
                // the model faces +Z, towards this camera: turned to show its back (as in the game), its front left, its right and its top
                let turn = [PI - 0.25, -0.6, PI * 0.5, PI][row];
                let at = Vec3::new(((c as f32) + 0.5) / columns as f32 * wide - wide * 0.5, 0.0, 0.0) + up * (tall * (0.5 - (row as f32 + 0.96) / 4.0));
                let mut m = Mat4::translation(at + if row == 3 { up * (tall * 0.11) } else { Vec3::ZERO });
                if row == 3 {
                    m = m.mul(&Mat4::rotation_x(PI * 0.5 - pitch));
                }
                let m = m.mul(&Mat4::rotation_y(turn)).mul(&Mat4::scaling(scale));
                draw_figure(&mut r, &f.ch, &m.mul(&Mat4::scaling(k)));
                if w != weapon::FISTS {
                    let grip = m.transform_point(h.grip * k);
                    let mut o = Batch::new();
                    survive_held::build_scaled(&mut o, w, grip, m.transform_dir(h.x).normalized(), m.transform_dir(h.y).normalized(), scale);
                    survive_held::build_parts(&mut o, w, grip, m.transform_dir(h.x).normalized(), m.transform_dir(h.y).normalized(), f.on, false, scale);
                    o.finish();
                    r.draw_batch(&o, Vec3::ZERO);
                }
            }
        }
        host.present(&r.fb);
    }
}

// Lying down (WHAT): lie (the way down), lieup (and up), crawl, flat (still: aiming level, down, up, to the sides, reloading). Five moments,
// the same four views, and a line at the ground.
fn lying_sheet(w: u8, what: &str) {
    const COLUMNS: usize = 5;
    let mut r = Renderer::new(W, H);
    r.light_dir = Vec3::new(-0.35, 0.8, 0.5);
    r.ambient = 0.5;
    r.fog_color = Color::rgb(186, 200, 214);
    r.fog_start = 900.0;
    r.fog_end = 1000.0;
    let pitch = 12.0f32 * PI / 180.0;
    r.camera.fov_y = 20.0 * PI / 180.0;
    r.camera.near = 0.2;
    r.camera.far = 900.0;
    r.camera.orientation = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), -pitch);
    let dist = 14.0f32;
    r.camera.position = Vec3::new(0.0, fang::math::sin(pitch), fang::math::cos(pitch)) * dist;
    let up = Vec3::new(0.0, fang::math::cos(pitch), -fang::math::sin(pitch));
    let tall = 2.0 * dist * fang::math::tan(r.camera.fov_y * 0.5);
    let wide = tall * W as f32 / H as f32;
    let scale = tall / 4.0 / 1.05;
    let mut host = Host::new(W, H);
    while host.poll().is_some() {
        r.begin_frame(Color::rgb(186, 200, 214));
        for c in 0..COLUMNS {
            let mut f = Figure::new(Vec::new());
            dress_for_sheet(&mut f.ch);
            f.on = read_parts();
            let mut d = STANDING;
            d.raised = true;
            let mut last = None;
            for _i in 0..70 {
                last = Some(f.step(w, &d));
            }
            d.lie = true;
            let (frames, aim): (usize, (f32, f32, f32)) = match what {
                "lie" => ([6, 13, 20, 28, 35][c], (0.0, 0.0, -1.0)),
                "lieup" => (60, (0.0, 0.0, -1.0)),
                "crawl" => (90 + 8 * c, (0.0, 0.0, -1.0)),
                _ => (90, [(0.0, 0.0, -1.0), (0.0, -0.3, -1.0), (0.0, 0.6, -1.0), (0.5, 0.1, -1.0), (0.0, 0.0, 0.5)][c]),
            };
            d.aside = aim.0;
            d.rise = aim.1;
            d.reload = aim.2;
            for i in 0..frames {
                d.pace = if what == "crawl" && i > 45 { 1 } else { 0 };
                last = Some(f.step(w, &d));
            }
            if what == "lieup" {
                d.lie = false;
                for _i in 0..[8, 18, 27, 36, 45][c] {
                    last = Some(f.step(w, &d));
                }
            }
            let (_, h) = match last {
                Some(l) => l,
                None => return,
            };
            let k = 0.01 * f.ch.units_per_metre();
            for row in 0..4 {
                let turn = [PI - 0.6, -0.6, PI * 0.5, PI][row];
                let at = Vec3::new(((c as f32) + 0.5) / COLUMNS as f32 * wide - wide * 0.5, 0.0, 0.0) + up * (tall * (0.5 - (row as f32 + 0.9) / 4.0));
                let mut m = Mat4::translation(at + if row == 3 { up * (tall * 0.11) } else { Vec3::ZERO });
                if row == 3 {
                    m = m.mul(&Mat4::rotation_x(PI * 0.5 - pitch));
                }
                let m = m.mul(&Mat4::rotation_y(turn)).mul(&Mat4::scaling(scale));
                draw_figure(&mut r, &f.ch, &m.mul(&Mat4::scaling(k)));
                if row != 3 {
                    // the ground: a line along the figure and one across it
                    let mut o = Batch::new();
                    let ink = Color::rgb(70, 60, 50);
                    for (a, b) in [(Vec3::new(0.0, 0.0, -1.1), Vec3::new(0.0, 0.0, 1.1)), (Vec3::new(-0.5, 0.0, 0.0), Vec3::new(0.5, 0.0, 0.0))] {
                        let (a, b) = (m.transform_point(a * k), m.transform_point(b * k));
                        let down = up * -0.006;
                        o.add_tri_pts(a, b, b + down, ink);
                        o.add_tri_pts(a, b + down, a + down, ink);
                        o.add_tri_pts(a, b + down, b, ink);
                        o.add_tri_pts(a, a + down, b + down, ink);
                    }
                    o.finish();
                    r.draw_batch(&o, Vec3::ZERO);
                }
                if w != weapon::FISTS {
                    let grip = m.transform_point(h.grip * k);
                    let mut o = Batch::new();
                    survive_held::build_scaled(&mut o, w, grip, m.transform_dir(h.x).normalized(), m.transform_dir(h.y).normalized(), scale);
                    survive_held::build_parts(&mut o, w, grip, m.transform_dir(h.x).normalized(), m.transform_dir(h.y).normalized(), f.on, d.lie && f.ch.prone >= 1.0, scale);
                    o.finish();
                    r.draw_batch(&o, Vec3::ZERO);
                }
            }
        }
        host.present(&r.fb);
    }
}

// Jumping and vaulting (WHAT): jump, hurdle, vault, window. Six moments across the arc,
// four angles each, with a ground line and a reference fence/sill bar at the obstacle height.
fn vault_sheet(w: u8, what: &str) {
    const COLUMNS: usize = 6;
    let mut r = Renderer::new(W, H);
    r.light_dir = Vec3::new(-0.35, 0.8, 0.5);
    r.ambient = 0.5;
    r.fog_color = Color::rgb(186, 200, 214);
    r.fog_start = 900.0;
    r.fog_end = 1000.0;
    let pitch = 10.0f32 * PI / 180.0;
    r.camera.fov_y = 20.0 * PI / 180.0;
    r.camera.near = 0.2;
    r.camera.far = 900.0;
    r.camera.orientation = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), -pitch);
    let dist = 16.0f32;
    r.camera.position = Vec3::new(0.0, fang::math::sin(pitch), fang::math::cos(pitch)) * dist;
    let up = Vec3::new(0.0, fang::math::cos(pitch), -fang::math::sin(pitch));
    let tall = 2.0 * dist * fang::math::tan(r.camera.fov_y * 0.5);
    let wide = tall * W as f32 / H as f32;
    let scale = tall / 4.0 / 1.45;
    let obs_h: f32 = if what == "hurdle" { 30.0 } else if what == "window" { 24.0 } else if what == "vault" { 42.0 } else { 0.0 };
    let moments: [f32; COLUMNS] = if what == "jump" { [0.08, 0.24, 0.42, 0.62, 0.78, 0.92] } else { [0.10, 0.26, 0.44, 0.60, 0.78, 0.94] };
    let mut host = Host::new(W, H);
    while host.poll().is_some() {
        r.begin_frame(Color::rgb(186, 200, 214));
        for c in 0..COLUMNS {
            let mut ch = Character::new();
            dress_for_sheet(&mut ch);
            ch.animate(0.0);
            let mut stance_opt = None;
            if w != weapon::FISTS {
                let mut blend = survive_held::StanceBlend::new();
                let holding = survive_held::Holding {
                    weapon: w,
                    aim: Vec3::new(0.0, 0.0, 1.0),
                    raised: true,
                    reload: -1.0,
                    swung: 10.0,
                    swings: 0,
                    met: false,
                    shot: 10.0,
                    upm: ch.units_per_metre(),
                    speed: 185.0,
                    sprint: false,
                    crouch: 0.0,
                    phase: 0.0,
                    time: 0.0,
                    on: [None; SLOTS],
                    close: 0.0,
                    give: 0.0,
                    caught: (-1.0, 0.0),
                };
                let (_, stance) = survive_held::arms_now(&mut blend, holding, 0.0, 0.0, 1.0 / 60.0, true);
                ch.arms = stance.arms;
                stance_opt = Some(stance);
            }
            worldlib::vault::pose_sheet_state(&mut ch, what, moments[c]);
            ch.pose(0.0, 0.0);
            let k = 0.01 * ch.units_per_metre();
            let foot_off = (ch.z as f32) * 0.01;
            let y_off = (ch.y as f32) * 0.01;
            for row in 0..4 {
                // behind, front quarter, side (right), above
                let turn = [PI - 0.5, -0.5, PI * 0.5, PI][row];
                let at = Vec3::new(((c as f32) + 0.5) / COLUMNS as f32 * wide - wide * 0.5, 0.0, 0.0) + up * (tall * (0.5 - (row as f32 + 0.88) / 4.0));
                let mut base = Mat4::translation(at + if row == 3 { up * (tall * 0.08) } else { Vec3::ZERO });
                if row == 3 {
                    base = base.mul(&Mat4::rotation_x(PI * 0.5 - pitch));
                }
                let base = base.mul(&Mat4::rotation_y(turn)).mul(&Mat4::scaling(scale));
                // Model sits at its true (x=0, z=foot_off, y=y_off) relative to the scene origin (obstacle at y=0, ground at z=0)
                let fig_m = base.mul(&Mat4::translation(Vec3::new(0.0, foot_off, y_off))).mul(&Mat4::rotation_y(PI)).mul(&Mat4::scaling(k));
                draw_figure(&mut r, &ch, &fig_m);
                if let Some(st) = stance_opt {
                    let hide_w = match ch.vault.active.map(|v| v.kind) {
                        Some(worldlib::vault::VaultKind::High) => true,
                        Some(worldlib::vault::VaultKind::Hurdle) | Some(worldlib::vault::VaultKind::Window) => ch.arms.two,
                        None => false,
                    };
                    if !hide_w && ch.bones().len() > survive_held::HAND_R {
                        let bones = ch.bones();
                        let wrist = bones[survive_held::HAND_R].transform_point(Vec3::ZERO);
                        let along = bones[survive_held::HAND_R].transform_dir(Vec3::new(0.0, 1.0, 0.0)).normalized();
                        let grip = fig_m.transform_point(wrist + along * survive_held::PALM);
                        let fwd = fig_m.transform_dir(st.forward).normalized();
                        let up_w = fig_m.transform_dir(st.up).normalized();
                        let mut wb = Batch::new();
                        survive_held::build_scaled(&mut wb, w, grip, fwd, up_w, scale);
                        wb.finish();
                        r.draw_batch(&wb, Vec3::ZERO);
                    }
                }
                if row != 3 {
                    let mut o = Batch::new();
                    let ink = Color::rgb(70, 60, 50);
                    for (a, b) in [(Vec3::new(0.0, 0.0, -0.55), Vec3::new(0.0, 0.0, 0.55)), (Vec3::new(-0.35, 0.0, 0.0), Vec3::new(0.35, 0.0, 0.0))] {
                        let (a, b) = (base.transform_point(a), base.transform_point(b));
                        let down = up * -0.006;
                        o.add_tri_pts(a, b, b + down, ink);
                        o.add_tri_pts(a, b + down, a + down, ink);
                        o.add_tri_pts(a, b + down, b, ink);
                        o.add_tri_pts(a, a + down, b + down, ink);
                    }
                    if obs_h > 0.0 {
                        let bh = obs_h * 0.01;
                        let bar = Color::rgb(138, 86, 48);
                        let p0 = base.transform_point(Vec3::new(-0.42, bh, 0.0));
                        let p1 = base.transform_point(Vec3::new(0.42, bh, 0.0));
                        let p0b = base.transform_point(Vec3::new(-0.42, bh - 0.025, 0.0));
                        let p1b = base.transform_point(Vec3::new(0.42, bh - 0.025, 0.0));
                        let b0 = base.transform_point(Vec3::new(-0.42, 0.0, 0.0));
                        let b1 = base.transform_point(Vec3::new(0.42, 0.0, 0.0));
                        let b0r = base.transform_point(Vec3::new(-0.395, 0.0, 0.0));
                        let b1l = base.transform_point(Vec3::new(0.395, 0.0, 0.0));
                        let p0r = base.transform_point(Vec3::new(-0.395, bh, 0.0));
                        let p1l = base.transform_point(Vec3::new(0.395, bh, 0.0));
                        // horizontal top rail
                        o.add_tri_pts(p0, p1, p1b, bar);
                        o.add_tri_pts(p0, p1b, p0b, bar);
                        o.add_tri_pts(p0, p1b, p1, bar);
                        o.add_tri_pts(p0, p0b, p1b, bar);
                        // side posts
                        for (tl, tr, bl, br) in [(p0, p0r, b0, b0r), (p1l, p1, b1l, b1)] {
                            o.add_tri_pts(bl, br, tr, bar);
                            o.add_tri_pts(bl, tr, tl, bar);
                            o.add_tri_pts(bl, tr, br, bar);
                            o.add_tri_pts(bl, tl, tr, bar);
                        }
                    }
                    o.finish();
                    r.draw_batch(&o, Vec3::ZERO);
                }
            }
        }
        host.present(&r.fb);
    }
}

// Running, indoor hustle, and sprinting (WHAT): run, indoor, sprint. Eight moments across a stride cycle,
// four angles each: behind (close indoor camera angle), front quarter, side profile, above.
fn run_sheet(what: &str) {
    const COLUMNS: usize = 8;
    let mut r = Renderer::new(W, H);
    r.light_dir = Vec3::new(-0.35, 0.8, 0.5);
    r.ambient = 0.5;
    r.fog_color = Color::rgb(186, 200, 214);
    r.fog_start = 900.0;
    r.fog_end = 1000.0;
    let pitch = 10.0f32 * PI / 180.0;
    r.camera.fov_y = 20.0 * PI / 180.0;
    r.camera.near = 0.2;
    r.camera.far = 900.0;
    r.camera.orientation = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), -pitch);
    let dist = 16.0f32;
    r.camera.position = Vec3::new(0.0, fang::math::sin(pitch), fang::math::cos(pitch)) * dist;
    let up = Vec3::new(0.0, fang::math::cos(pitch), -fang::math::sin(pitch));
    let tall = 2.0 * dist * fang::math::tan(r.camera.fov_y * 0.5);
    let wide = tall * W as f32 / H as f32;
    let scale = tall / 4.0 / 1.15;
    let speed = if what == "sprint" { 290.0f32 } else { 185.0f32 };
    let indoor = if what == "indoor" { 1.0f32 } else { 0.0f32 };
    let clip = if what == "sprint" { rigdata::CLIP_SPRINT } else { rigdata::CLIP_JOG };
    let cycle_s = (rigdata::CLIP_FRAMES[clip] as f32) / rigdata::CLIP_FPS;
    let natural = rigdata::CLIP_SPEED[clip];
    let mut host = Host::new(W, H);
    while host.poll().is_some() {
        r.begin_frame(Color::rgb(186, 200, 214));
        for c in 0..COLUMNS {
            let mut ch = Character::new();
            dress_for_sheet(&mut ch);
            ch.motion.survival = true;
            ch.motion.indoors = indoor;
            ch.speed = speed;
            // Warm up through clip transition so weight == 1.0 in target gait
            for _i in 0..30 {
                ch.animate(1.0 / 60.0);
            }
            let rate = (speed / (natural * ch.units_per_metre())).max(0.5).min(1.3);
            let target_t = (c as f32) / (COLUMNS as f32) * cycle_s / rate;
            let steps = ((target_t / (1.0 / 120.0)).round() as usize).max(0);
            for _i in 0..steps {
                ch.animate(1.0 / 120.0);
            }
            ch.pose(0.0, 0.0);
            let k = 0.01 * ch.units_per_metre();
            for row in 0..4 {
                // behind, front quarter, side (right), above
                let turn = [PI, -0.5, PI * 0.5, PI][row];
                let at = Vec3::new(((c as f32) + 0.5) / COLUMNS as f32 * wide - wide * 0.5, 0.0, 0.0) + up * (tall * (0.5 - (row as f32 + 0.90) / 4.0));
                let mut base = Mat4::translation(at + if row == 3 { up * (tall * 0.08) } else { Vec3::ZERO });
                if row == 3 {
                    base = base.mul(&Mat4::rotation_x(PI * 0.5 - pitch));
                }
                let base = base.mul(&Mat4::rotation_y(turn)).mul(&Mat4::scaling(scale));
                let fig_m = base.mul(&Mat4::rotation_y(PI)).mul(&Mat4::scaling(k));
                draw_figure(&mut r, &ch, &fig_m);
                if row != 3 {
                    let mut o = Batch::new();
                    let ink = Color::rgb(70, 60, 50);
                    for (a, b) in [(Vec3::new(0.0, 0.0, -0.5), Vec3::new(0.0, 0.0, 0.5)), (Vec3::new(-0.35, 0.0, 0.0), Vec3::new(0.35, 0.0, 0.0))] {
                        let (a, b) = (base.transform_point(a), base.transform_point(b));
                        let down = up * -0.006;
                        o.add_tri_pts(a, b, b + down, ink);
                        o.add_tri_pts(a, b + down, a + down, ink);
                        o.add_tri_pts(a, b + down, b, ink);
                        o.add_tri_pts(a, a + down, b + down, ink);
                    }
                    o.finish();
                    r.draw_batch(&o, Vec3::ZERO);
                }
            }
        }
        host.present(&r.fb);
    }
}

// ---- the states of dress ------------------------------------------------------------------------------------------------------

fn dressed(column: usize) -> Outfit {
    let mut o = Outfit::default();
    o.pack = people::PACK_NONE;
    o.body = sheet_body().unwrap_or(people::BODY_MAN);
    o.top = [people::TOP_TEE, people::TOP_NONE, people::TOP_NONE, people::TOP_TEE, people::TOP_HOODIE, people::TOP_JACKET, people::TOP_JACKET, people::TOP_JACKET][column];
    o.top_color = [0, 0, 0, 6, 7, 3, 1, 3][column];
    if column == 1 {
        o.pants = people::PANTS_NONE;
    }
    if column >= 2 {
        o.vest = people::VEST_ON;
    }
    if column == 6 {
        o.pack = people::PACK_HIKING;
    }
    o
}

// The dressed figure's triangles posed and placed, each in the colour of its first corner (the software renderer draws no SoftMesh).
fn posed(mesh: &SoftMesh, bones: &[Mat4], model: &Mat4) -> Batch {
    let mut at = Vec::new();
    for v in mesh.verts.iter() {
        let p = bones[v.bone[0] as usize].transform_point(v.at[0]);
        let q = bones[v.bone[1] as usize].transform_point(v.at[1]);
        at.push(model.transform_point(p + (q - p) * v.weight));
    }
    let mut b = Batch::new();
    for t in 0..mesh.indices.len() / 3 {
        let i = [mesh.indices[t * 3] as usize, mesh.indices[t * 3 + 1] as usize, mesh.indices[t * 3 + 2] as usize];
        let c = mesh.verts[i[0]].color;
        b.add_tri_pts(at[i[0]], at[i[1]], at[i[2]], Color::rgb(c[0], c[1], c[2]));
    }
    b.finish();
    b
}

// The long guns on the back: every one of them with every pack on every body, standing, running and crouched. What of the figure (its arms left out) is
// inside a gun, and how far the first gun hangs from what is under it, both in cm.
fn slung_check(only: &str) -> u32 {
    const PACKS: usize = people::PACK_COUNT as usize;
    const BODIES: usize = people::BODY_COUNT as usize;
    let mut found = [(0.0f32, [0.0f32; PACKS * BODIES], (0, 0, 0, false)); GUNS_ON_BACK.len()];
    let asked = |w: u8| only == "" || only == "slung" || only == NAMES[w as usize];
    if !GUNS_ON_BACK.iter().any(|w| asked(*w)) {
        return 0;
    }
    for case in 0..PACKS * BODIES {
        let (body, pack) = (case / PACKS, case % PACKS);
        for pose in 0..3 {
            let mut f = Figure::new(Vec::new());
            f.ch.set_rich(true);
            let mut o = carrying(body as u8, pack as u8);
            if pose == 2 {
                // the thickest that is worn on a back
                o.top = people::TOP_HOODIE;
                o.vest = people::VEST_ON;
            }
            f.ch.set_outfit(o);
            let mut d = STANDING;
            d.pace = if pose == 1 { 2 } else { 0 };
            d.sneak = pose == 2;
            for i in 0..90 {
                f.step(weapon::FISTS, &d);
                if i < 50 || i % 5 != 0 {
                    continue;
                }
                for g in 0..GUNS_ON_BACK.len() {
                    for second in [false, true] {
                        let (inside, off) = gun_in_figure(&f.ch, GUNS_ON_BACK[g], second);
                        if inside > found[g].0 {
                            found[g].0 = inside;
                            found[g].2 = (body, pack, pose, second);
                        }
                        if !second && pose == 0 {
                            found[g].1[case] = found[g].1[case].max(off);
                        }
                    }
                }
            }
        }
    }
    let mut bad = 0;
    for g in 0..GUNS_ON_BACK.len() {
        let w = GUNS_ON_BACK[g];
        if !asked(w) {
            continue;
        }
        let (worst, far, at) = found[g];
        // (a crossbow on its belly touches only the two widest packs: at the shoulders the others' edges slant away from under it)
        let near = |k: usize| if k == people::PACK_NONE as usize { 5.8 } else if w == weapon::CROSSBOW && k != people::PACK_FIELD as usize && k != people::PACK_HIKING as usize { 7.5 } else { 2.2 };
        let good = worst < 1.0 && (0..BODIES).all(|b| (0..PACKS).all(|k| far[b * PACKS + k] < near(k)));
        println!("{}  on the back: {:<10} {:.1} cm in the figure (body, pack, pose, second: {:?}), off each pack of each body {:.1?} cm", if good { "PASS" } else { "FAIL" }, NAMES[w as usize], worst, at, far);
        if !good {
            bad += 1;
        }
    }
    bad
}

const GUNS_ON_BACK: [u8; 9] =
    [weapon::SHOTGUN, weapon::RIFLE, weapon::MOSIN, weapon::GARAND, weapon::WINCHESTER, weapon::SMG, weapon::AK, weapon::CARBINE, weapon::CROSSBOW];

// The figure of a sheet of poses: the clay one, or with FANG_BODY=1 or 2 the man in a jacket or the woman in a T-shirt with a pack.
fn dress_for_sheet(ch: &mut Character) {
    let body = match sheet_body() {
        Some(b) => b,
        None => return,
    };
    let mut o = carrying(body, if body == people::BODY_MAN { people::PACK_NONE } else { people::PACK_DAYPACK });
    o.top = if body == people::BODY_MAN { people::TOP_JACKET } else { people::TOP_TEE };
    ch.set_rich(true);
    ch.set_outfit(o);
}

fn draw_figure(r: &mut Renderer, ch: &Character, m: &Mat4) {
    match ch.dressed() {
        Some(soft) => r.draw_batch(&posed(soft, ch.bones(), m), Vec3::ZERO),
        None => r.draw_skinned(ch.mesh(), ch.bones(), m),
    }
}

// FANG_BODY: the body that the pictures show, 1 the man, 2 the woman; None: the clay figure where there is a choice.
fn sheet_body() -> Option<u8> {
    match std::env::var("FANG_BODY").unwrap_or_default().trim() {
        "1" => Some(people::BODY_MAN),
        "2" => Some(people::BODY_WOMAN),
        _ => None,
    }
}

fn carrying(body: u8, pack: u8) -> Outfit {
    let mut o = Outfit::default();
    o.body = body;
    o.pack = pack;
    o
}

fn gun_in_figure(ch: &Character, w: u8, second: bool) -> (f32, f32) {
    let (soft, (at, x, y)) = match (ch.dressed(), slung::place(ch, w, second)) {
        (Some(s), Some(p)) => (s, p),
        _ => return (100.0, 100.0),
    };
    let z = x.cross(y);
    let upm = ch.units_per_metre();
    let cm = 100.0 / upm;
    let (end, _) = survive_held::muzzle(w);
    // half of a gun's thickness; a crossbow lies on its belly
    let bow = w == weapon::CROSSBOW;
    let half = if bow { 2.0 } else { 0.6 };
    let (mut inside, mut off) = (0.0f32, 1000.0f32);
    let point = |i: usize| {
        let v = soft.verts[i];
        let p = ch.bones()[v.bone[0] as usize].transform_point(v.at[0]);
        let q = ch.bones()[v.bone[1] as usize].transform_point(v.at[1]);
        p + (q - p) * v.weight
    };
    for t in 0..soft.indices.len() / 3 {
        let i = [soft.indices[t * 3] as usize, soft.indices[t * 3 + 1] as usize, soft.indices[t * 3 + 2] as usize];
        let b = soft.verts[i[0]].bone[0] as usize;
        if b >= 7 && b <= 13 && b != 10 {
            continue;
        }
        let p = [point(i[0]), point(i[1]), point(i[2])];
        // points all over the triangle
        for a in 0..7 {
            for c in 0..(7 - a) {
                let (u, v) = (a as f32 / 6.0, c as f32 / 6.0);
                let r = (p[0] + (p[1] - p[0]) * u + (p[2] - p[0]) * v - at) * upm;
                let (gx, gy, gz) = if bow { (r.dot(x), r.dot(z), r.dot(y) + 0.3) } else { (r.dot(x), r.dot(y), r.dot(z)) };
                let (low, high) = if bow { (-0.6, 0.6) } else { (if gx > 10.0 { -0.1 } else { -1.6 }, 2.0) }; // (before the magazine there is only fore-end and barrel)
                if gx < -9.0 || gx > end || gy < low || gy > high {
                    continue;
                }
                if gz.abs() < half {
                    // how far it would have to go to be out of the gun, by the nearest side
                    let out = (half - gz.abs()).min(gx + 9.0).min(end - gx).min(gy - low).min(high - gy);
                    inside = inside.max(out * cm);
                }
                off = off.min((gz.abs() - half).max(0.0) * cm);
            }
        }
    }
    (inside, off)
}

// The states of dress; or the guns on the back.
fn looks(guns: bool) {
    const COLUMNS: usize = 8;
    let rows_of = if guns { 4 } else { 6 };
    let (wide_px, high_px) = (1600, if guns { 1400 } else { 2100 });
    let mut r = Renderer::new(wide_px, high_px);
    r.light_dir = Vec3::new(-0.35, 0.6, 0.7);
    r.ambient = 0.5;
    r.fog_color = Color::rgb(186, 200, 214);
    r.fog_start = 900.0;
    r.fog_end = 1000.0;
    let pitch = 6.0f32 * PI / 180.0;
    r.camera.fov_y = 20.0 * PI / 180.0;
    r.camera.near = 0.2;
    r.camera.far = 900.0;
    r.camera.orientation = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), -pitch);
    let dist = 14.0f32;
    r.camera.position = Vec3::new(0.0, fang::math::sin(pitch), fang::math::cos(pitch)) * dist;
    let up = Vec3::new(0.0, fang::math::cos(pitch), -fang::math::sin(pitch));
    let tall = 2.0 * dist * fang::math::tan(r.camera.fov_y * 0.5);
    let wide = tall * wide_px as f32 / high_px as f32;
    let scale = tall / rows_of as f32 / 0.74;
    let mut host = Host::new(wide_px, high_px);
    while host.poll().is_some() {
        r.begin_frame(Color::rgb(186, 200, 214));
        for row in 0..rows_of {
            let rich = row < 4;
            let running = !guns && (row == 2 || row == 3);
            for c in 0..COLUMNS {
                let mut f = Figure::new(Vec::new());
                f.ch.set_rich(rich);
                // the two rows of a run: eight moments of one figure
                let o = if guns { carrying(sheet_body().unwrap_or(people::BODY_MAN), if c < 5 { c as u8 } else if c == 6 { people::PACK_DAYPACK } else { people::PACK_NONE }) } else if running { dressed(if row == 2 { 5 } else { 6 }) } else { dressed(c) };
                f.ch.set_outfit(o);
                let mut d = STANDING;
                if running || c == if guns { 5 } else { 7 } {
                    d.pace = 2;
                }
                d.sneak = guns && c == 6;
                let steps = 70 + if running { c * 5 } else { 0 };
                for _i in 0..steps {
                    f.step(weapon::FISTS, &d);
                }
                let front = row == 0 || row == 4;
                let turn = if guns { [PI, PI - 0.8, PI * 0.5, -0.3][row] } else if running { if c % 2 == 0 { PI * 0.5 + 0.3 } else { PI - 0.6 } } else if front { -0.12 } else { PI - 0.12 };
                let place = Vec3::new((c as f32 + 0.5) / COLUMNS as f32 * wide - wide * 0.5, 0.0, 0.0) + up * (tall * (0.5 - (row as f32 + 0.93) / rows_of as f32));
                let m = Mat4::translation(place).mul(&Mat4::rotation_y(turn)).mul(&Mat4::scaling(scale * 0.01 * f.ch.units_per_metre()));
                match f.ch.dressed() {
                    Some(soft) => {
                        let b = posed(soft, f.ch.bones(), &m);
                        r.draw_batch(&b, Vec3::ZERO);
                    }
                    None => r.draw_skinned(f.ch.mesh(), f.ch.bones(), &m),
                }
                if guns {
                    let two = [[weapon::AK, weapon::MOSIN], [weapon::SMG, weapon::CARBINE], [weapon::CROSSBOW, weapon::SHOTGUN]][if c == 7 { 2 } else { c % 2 }];
                    let mut b = Batch::new();
                    for (w, at, x, y, on) in slung::on_back(&f.ch, &m, &[Some((two[0], [None; SLOTS])), Some((two[1], [None; SLOTS]))]) {
                        survive_held::build_fitted(&mut b, w, at, x, y, on, scale);
                    }
                    b.finish();
                    r.draw_batch(&b, Vec3::ZERO);
                }
            }
        }
        host.present(&r.fb);
    }
}

fn read_keys() -> Vec<[f32; rig::NUMBERS]> {
    let mut out = Vec::new();
    let path = match std::env::var("FANG_KEYS") {
        Ok(p) => p,
        Err(_) => return out,
    };
    let text = std::fs::read_to_string(&path).expect("the file of FANG_KEYS");
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").replace(',', " ");
        let n: Vec<f32> = line.split_whitespace().map(|s| s.parse().expect("a number")).collect();
        if n.is_empty() {
            continue;
        }
        if n.len() != rig::NUMBERS {
            eprintln!("{} numbers in a line of {}, not {}: {}", n.len(), path, rig::NUMBERS, line);
            std::process::exit(2);
        }
        let mut k = [0.0; rig::NUMBERS];
        for i in 0..rig::NUMBERS {
            k[i] = n[i];
        }
        out.push(k);
    }
    out
}

// A figure at rest takes up a weapon and puts it away again: nothing of the trunk and the legs may jump.
fn ease_check(only: &str) -> u32 {
    if only != "" && only != "ease" {
        return 0;
    }
    const MOST: f32 = 4.0; // cm in a step: a foot that is set down elsewhere is the quickest
    let mut bad = 0;
    for w in [weapon::RIFLE, weapon::PISTOL, weapon::BAT] {
        let mut f = Figure::new(Vec::new());
        let joints = |f: &mut Figure, w: u8| -> Vec<Vec3> {
            f.step(w, &STANDING);
            (0..22).filter(|b| *b < 6 || *b > 13).map(|b| between(&f.ch, b).0 * 100.0).collect()
        };
        for _i in 0..90 {
            joints(&mut f, weapon::FISTS);
        }
        let mut last = joints(&mut f, weapon::FISTS);
        let (mut most, mut when) = (0.0f32, 0);
        for i in 0..180 {
            let now = joints(&mut f, if i < 90 { w } else { weapon::FISTS });
            for b in 0..now.len() {
                let d = (now[b] - last[b]).length();
                if d > most {
                    most = d;
                    when = i;
                }
            }
            last = now;
        }
        let good = most < MOST;
        println!("{}  taken up and put away: {:<8} at most {:.1} cm in a step (step {})", if good { "PASS" } else { "FAIL" }, NAMES[w as usize], most, when);
        if !good {
            bad += 1;
        }
    }
    bad
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 2 && args[1] == "sheet" && args[2] == "looks" {
        looks(false);
        return;
    }
    if args.len() > 2 && args[1] == "sheet" && args[2] == "slung" {
        looks(true);
        return;
    }
    if args.len() > 2 && args[1] == "sheet" {
        for w in 0..NAMES.len() {
            if NAMES[w] == args[2] {
                let what = if args.len() > 3 { &args[3] } else { "blow" };
                if what == "lie" || what == "lieup" || what == "crawl" || what == "flat" {
                    lying_sheet(w as u8, what);
                } else if what == "jump" || what == "hurdle" || what == "vault" || what == "window" {
                    vault_sheet(w as u8, what);
                } else if what == "run" || what == "indoor" || what == "sprint" {
                    run_sheet(what);
                } else {
                    sheet(w as u8, what, read_keys());
                }
                return;
            }
        }
        eprintln!("no weapon called {}", args[2]);
        std::process::exit(2);
    }
    let only = if args.len() > 1 { &args[1] } else { "" };
    let bad = check(only, &read_keys()) + low_check(only) + fitted_check(only) + bolt_check(only) + slung_check(only) + ease_check(only);
    if bad > 0 {
        println!("{} FAILED", bad);
        std::process::exit(1);
    }
    println!("ALL PASS");
}
