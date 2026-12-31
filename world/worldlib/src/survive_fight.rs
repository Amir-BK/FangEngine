// survive_fight - blows and shots, reloading and the weapon in hand. Rules: survival::weapon; poses and shapes: survive_held.
// Owner: the fight slice.
//
// One step: the wheel, a reload under way, the trigger or the blow, then the figure's arms are posed (Character::arms) and the
// weapon is put in the posed hand (Fight::held), and only then does the shot go: its tracer starts at that muzzle. The shot itself
// travels along the cross-hair's ray from abreast of the figure, as in ZombieGame's third person (vertical-aim.js aimOrigin).

use fang::batch::{Batch, MAT_PLAIN};
use fang::color::Color;
use fang::math::{atan2, cos, sin, Quat, Vec3, PI, TWO_PI};
use fang::rng::Rng;
use survival::bag::{Cell, Stack};
use survival::ballistics;
use survival::fit;
use survival::foe;
use survival::item;
use survival::needs::SWING_COST;
use survival::npc::GIRTH;
use survival::senses::{NOISE_MELEE, NOISE_SHOT};
use survival::item::ItemId;
use survival::weapon;

use crate::lying;
use crate::character::{LEVEL_TILT, wrap_angle, Boom, Character};
use crate::onslaught::Tracer;
use crate::strikes;
use crate::survive::{distance, Aim, EventKind, Step, Survival, CHEST};
use crate::survive_held::{self, Holding, MuzzleFlash, Overlay, StanceBlend, HAND_R, PALM};
use crate::survive_npchands::{Shooter, Struck};
use crate::survive_npcs::PLAYER;
use crate::survive_rounds::Flying;
use crate::survive_sights;
use crate::survive_steady;
use crate::world::World;

pub(crate) const TRACER_LIFE: f32 = 0.08;
const JOLT: f32 = 0.24; // seconds the picture is shaken by a blow that met something
const PUFF_LIFE: f64 = 0.3;
const MARK_LIFE: f64 = 0.22;
const MARKS: usize = 16; // no more than these at once
const GUN_READY: f64 = 0.7; // seconds the weapon stays up after a shot, ...
const BLOW_READY: f64 = 0.45; // ... and the figure keeps facing after a blow
const WINDOW_FAR: f64 = 1300.0; // game units: so far one shoots out of a car,
const WINDOW_COS: f64 = 0.86; // so near the middle of the picture somebody has to be (30 degrees),
const WINDOW_SHAKE: f64 = 0.03; // and so far off, in radians, the shaking car throws a shot
const GROUND_STEP: f64 = 30.0; // between two looks for the ground along a shot
const FIST_AHEAD: f64 = 6.0; // units from the chest to the fist that holds a gun

// Dust where a shot met a wall or the ground, or a mark on a zombie.
#[derive(Clone, Copy)]
pub struct Mark {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub age: f64,
    pub flesh: bool,
}

// The weapon in the hand as it is drawn: the middle of the fist in game units, its axes in the renderer's (x, up, y).
#[derive(Clone, Copy)]
pub struct InHand {
    pub weapon: u8,
    pub at: [f64; 3],
    pub forward: Vec3,
    pub up: Vec3,
    pub on: [Option<ItemId>; fit::SLOTS], // what is fitted to it
}

impl InHand {
    // The muzzle of a gun, in game units.
    pub fn muzzle(&self) -> [f64; 3] {
        let (x, y) = survive_held::muzzle_fitted(self.weapon, self.on);
        let f = self.forward.normalized();
        let u = (self.up - f * self.up.dot(f)).normalized();
        let d = f * x + u * y;
        [self.at[0] + d.x as f64, self.at[1] + d.z as f64, self.at[2] + d.y as f64]
    }
}

// A shot of somebody who is not the player: the gun, where it stands (its event's place), and the line its round goes along.
#[derive(Clone, Copy)]
pub struct Sent {
    pub weapon: u8,
    pub by: [f64; 3],
    pub from: [f64; 3],
    pub dir: [f64; 3],
    pub sure: bool, // it comes by whatever is in its way (the console's)
}

pub struct Fight {
    pub cooldown: f64,
    pub reload_left: f64, // of a reload under way; 0: none
    pub loaded: [u16; weapon::COUNT], // rounds in each gun
    pub swung: f64, // seconds since the last blow (for the hand's drawing)
    pub shot: f64,  // seconds since the last shot (for the muzzle flash)
    pub tracers: Vec<Tracer>,
    pub rounds: Vec<Flying>, // in the air (survive_rounds.rs; with ballistics only),
    pub sent: Vec<Sent>, // what others shot off in this step (survive_sounds.rs hears it go by),
    pub zero: [u8; weapon::COUNT], // and which of its distances each gun's sights are set to
    pub rng: Rng,
    pub reloading: u8, // the gun the reload under way is for
    pub bloom: f64,    // recoil bloom after the last shot (weapon::bloom_*)
    pub spread: f64,   // see spread_now
    pub ready: f64,    // seconds the figure stays turned to where it struck or shot
    pub swings: u32,
    pub(crate) met: bool, // the last blow met something (drawing only)
    pub warded: u32, // the zombie that blow is for (its id, 0: none): it does not get its bite in before the blow lands
    pub coming: f64, // seconds until the blow under way lands (weapon::wind_up); 0: none is
    pub marks: Vec<Mark>,
    pub near: bool, // beside the open door of a cupboard (survive_leaf.rs)
    pub close: f32, // and how far what is in the hands is drawn in for that, 0..1
    pub room: crate::survive_room::Room, // what room there is ahead for the gun
    pub swing: crate::survive_swing::Swing, // what the blow under way has come against
    pub held: Option<InHand>,
    pub slung: Vec<InHand>, // the long guns on the back, as they are drawn (slung.rs)
    pub unseen: bool, // the camera is squeezed against the player's back, who is not drawn then (look.frag): nor is what the hand holds
    pub soft: bool, // the flash of a shot is drawn as a soft glow (worldvk's shotdraw.rs), not as the star here
    left: [f64; 3], // from the player to where the last shot left: its flash is there while no gun is drawn, in a car or with the camera at the player's back (drawing only)
    last: u8, // the weapon of the step before
    blend: StanceBlend,
}

impl Fight {
    // The picture's knock when a blow meets something, (up, clockwise) in radians: for the drawn camera only, nothing aims by it.
    pub fn jolt(&self) -> (f32, f32) {
        let t = self.swung as f32 - strikes::land(self.last) - strikes::MEET * strikes::pace(self.last);
        if !self.met || t < 0.0 || t > JOLT {
            return (0.0, 0.0);
        }
        let size = match self.last {
            weapon::BAT | weapon::NAIL_BAT => 1.0,
            weapon::FIRE_AXE => 1.1,
            weapon::SLEDGE => 1.35,
            weapon::CROWBAR => 0.75,
            weapon::MACHETE => 0.45,
            weapon::SPEAR => 0.9,
            weapon::HATCHET => 0.8,
            weapon::KNIFE => 0.35,
            _ => 0.5,
        };
        let left = 1.0 - t / JOLT;
        let e = left * left * cos(t * 48.0) * size;
        (-0.011 * e, -0.016 * e)
    }

    pub fn new(seed: u32) -> Fight {
        let mut zero = [0u8; weapon::COUNT];
        for w in 0..weapon::COUNT {
            zero[w] = ballistics::usual(w as u8) as u8;
        }
        Fight { near: false, close: 0.0, room: crate::survive_room::Room::new(), swing: crate::survive_swing::Swing::new(), cooldown: 0.0, reload_left: 0.0, loaded: [0; weapon::COUNT], swung: 10.0, shot: 10.0, tracers: Vec::new(), rounds: Vec::new(), sent: Vec::new(), zero: zero, rng: Rng::new(seed | 1), reloading: weapon::FISTS, bloom: weapon::BLOOM_BASE, spread: 0.0, ready: 0.0, swings: 0, met: false, warded: 0, coming: 0.0, marks: Vec::new(), held: None, slung: Vec::new(), unseen: false, soft: false, left: [0.0; 3], last: weapon::FISTS, blend: StanceBlend::new() }
    }

    // How far off the cross-hair a shot of the gun in hand may go, radians (the shotgun's fan included); 0 without a gun.
    pub fn spread_now(&self) -> f64 {
        self.spread
    }

    pub fn mark(&mut self, at: [f64; 3], flesh: bool) {
        if self.marks.len() >= MARKS {
            self.marks.remove(0);
        }
        self.marks.push(Mark { x: at[0], y: at[1], z: at[2], age: 0.0, flesh: flesh });
    }

    // A swing under way comes to nothing: the player got into something.
    pub fn drop_swing(&mut self) {
        self.swing = crate::survive_swing::Swing::new();
        self.coming = 0.0;
        self.met = false;
        self.swung = 10.0;
    }

    pub(crate) fn age(&mut self, dt: f64) {
        let mut k = 0;
        while k < self.tracers.len() {
            self.tracers[k].ttl -= dt as f32;
            if self.tracers[k].ttl <= 0.0 {
                self.tracers.remove(k);
            } else {
                k += 1;
            }
        }
        let mut k = 0;
        while k < self.marks.len() {
            self.marks[k].age += dt;
            if self.marks[k].age >= (if self.marks[k].flesh { MARK_LIFE } else { PUFF_LIFE }) {
                self.marks.remove(k);
            } else {
                k += 1;
            }
        }
    }
}

// Where a shot starts and goes: the cross-hair's ray from abreast of the figure, else from the eye towards what it meets.
// (x, y) and `eye`, a height: where the eye is; z: the feet.
pub(crate) fn shot_ray(world: &World, aim: Aim, x: f64, y: f64, z: f64, eye: f64, scratch: &mut Vec<crate::obstacle::Obstacle>) -> ([f64; 3], [f64; 3]) {
    let c = aim.chest;
    let along = ((c[0] - aim.eye[0]) * aim.look[0] + (c[1] - aim.eye[1]) * aim.look[1] + (c[2] - aim.eye[2]) * aim.look[2]).max(0.0);
    let from = [aim.eye[0] + aim.look[0] * along, aim.eye[1] + aim.look[1] * along, aim.eye[2] + aim.look[2] * along];
    let dx = from[0] - x;
    let dy = from[1] - y;
    let h = from[2] - z;
    if (dx * dx + dy * dy).sqrt() <= weapon::AIM_FROM_REACH && h >= 0.0 && h <= weapon::AIM_FROM_TOP && world.sight_blocked(c, from, scratch).is_none() {
        return (from, aim.look);
    }
    ([x, y, eye], aim.dir)
}

pub(crate) const BOLT_BACK: f32 = 0.6; // of the bolts that hit a zombie or the ground, so many lie there to be taken again

const SHOVE_COST: f64 = 22.0; // stamina
const SHOVE_WAIT: f64 = 0.9; // seconds between two
const SHOVE_REACH: f64 = 78.0; // game units, in front;
const SHOVE_TOUCH: f64 = 46.0; // on every side
const SHOVE_COS: f64 = 0.1; // the cosine of how far to the side is still in front
const SHOVE_PUSH: f64 = 42.0;
const SHOVE_REEL: f64 = 1.2; // seconds

impl Survival {
    // Rounds in the gun in hand and in the bag (0, 0 for a blade or the fists).
    pub fn rounds(&self) -> (u16, u32) {
        let w = self.weapon();
        let def = weapon::def(w);
        if !def.gun {
            return (0, 0);
        }
        (self.fight.loaded[w as usize], self.reserve(w))
    }

    // The wheel: the next (dir > 0) or previous kind of weapon one has, in the order of the ids, the fists among them. One for which there
    // is no room to put the other away is passed over.
    pub fn cycle_weapon(&mut self, dir: i32) {
        let mut kinds: Vec<u8> = Vec::new();
        for id in 0..item::COUNT {
            let what = id as u8;
            if weapon::of_item(Some(what)) != weapon::FISTS && self.bag.count(what) > 0 {
                kinds.push(what);
            }
        }
        // the places: 0 is the fists, then the kinds
        let n = kinds.len() + 1;
        let mut at = 0;
        if let Some(e) = self.bag.hand() {
            for k in 0..kinds.len() {
                if kinds[k] == e.item {
                    at = k + 1;
                }
            }
        }
        let mut next = at;
        for _step in 1..n {
            next = if dir > 0 { (next + 1) % n } else { (next + n - 1) % n };
            let done = if next == 0 {
                self.bag.put_away(&mut self.hand_from)
            } else {
                match self.bag.find(kinds[next - 1]) {
                    Some(cell) => self.bag.hold(cell, &mut self.hand_from),
                    None => false,
                }
            };
            if done {
                self.fight.reload_left = 0.0;
                return;
            }
        }
    }

    fn start_reload(&mut self, w: u8) {
        self.fight.reload_left = self.tuned(w).reload;
        self.fight.reloading = w;
        let (x, y, z) = (self.player.x, self.player.y, self.player.z);
        self.event(EventKind::Reload, x, y, z, w as f64);
    }

    // The reload under way.
    fn reload_step(&mut self, w: u8, dt: f64) {
        let def = weapon::def(w);
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        if self.fight.reload_left > 0.0 {
            if self.fight.reloading != w {
                self.fight.reload_left = 0.0;
            } else {
                self.fight.reload_left -= dt;
                if self.fight.reload_left <= 1.0e-9 {
                    self.fight.reload_left = 0.0;
                    let n = fit::reload_amount(self.tuned(w).magazine, self.fight.loaded[w as usize], self.reserve(w));
                    self.bag.spend(def.ammo, n as u32);
                    self.fight.loaded[w as usize] += n;
                    self.event(EventKind::Reloaded, px, py, pz, n as f64);
                }
            }
        }
    }

    // At the wheel: the gun in hand, or the first one in the bag, out of the window. Nobody can drive and aim, so whoever is about
    // where the camera looks is aimed at. Ours.
    pub fn drive_fight(&mut self, s: &Step, world: &mut World) {
        let dt = s.dt;
        self.fight.cooldown = (self.fight.cooldown - dt).max(0.0);
        self.fight.shot += dt;
        self.fight.age(dt);
        self.window_at = None;
        if s.keys.wheel != 0 {
            self.cycle_weapon(s.keys.wheel);
        }
        if !weapon::def(self.weapon()).gun {
            for i in 0..self.bag.list.len() {
                let e = self.bag.list[i];
                let w = weapon::of_item(Some(e.item));
                if weapon::def(w).gun && self.fight.loaded[w as usize] as u32 + self.bag.count(weapon::def(w).ammo) > 0 && self.bag.hold(Cell::of(&e), &mut self.hand_from) {
                    break;
                }
            }
        }
        let w = self.weapon();
        let def = weapon::def(w);
        if !def.gun {
            return;
        }
        self.reload_step(w, dt);
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let from = [px, py, pz + weapon::EYE_HEIGHT];
        // the one nearest to the line of sight, the nearer ones first
        let flat = (s.aim.look[0] * s.aim.look[0] + s.aim.look[1] * s.aim.look[1]).sqrt().max(0.01);
        let (lx, ly) = (s.aim.look[0] / flat, s.aim.look[1] / flat);
        let mut best = 1.0e9;
        let mut at = None;
        for i in 0..self.foes.list.len() {
            let z = self.foes.list[i];
            let (dx, dy) = (z.x - px, z.y - py);
            let d = (dx * dx + dy * dy).sqrt();
            if !z.alive() || z.knock > 0.0 || d > WINDOW_FAR.min(weapon::flight(w)) || d < 1.0 {
                continue;
            }
            let ahead = (dx * lx + dy * ly) / d;
            let score = d * (1.0 + (1.0 - ahead) * 12.0);
            if ahead < WINDOW_COS || score >= best {
                continue;
            }
            let chest = [z.x, z.y, z.z + 40.0 * foe::def(z.kind).scale];
            if world.sight_blocked(from, chest, &mut self.scratch).is_none() {
                best = score;
                at = Some(chest);
            }
        }
        self.window_at = at;
        let tuned = self.tuned(w);
        if s.keys.reload && self.fight.reload_left <= 0.0 && fit::reload_amount(tuned.magazine, self.fight.loaded[w as usize], self.reserve(w)) > 0 {
            self.start_reload(w);
        }
        let pull = s.keys.attack_now || (s.keys.attack && (!weapon::one_pull(w) || self.rush.is_some()));
        if !pull || self.fight.cooldown > 1.0e-9 || self.fight.reload_left > 0.0 {
            return;
        }
        if self.fight.loaded[w as usize] == 0 {
            if self.bag.count(def.ammo) > 0 {
                self.start_reload(w);
            } else {
                self.fight.cooldown = weapon::DRY_WAIT;
                self.event(EventKind::Dry, px, py, pz, w as f64);
            }
            return;
        }
        self.fight.loaded[w as usize] -= 1;
        self.fight.cooldown = def.cooldown;
        self.fight.shot = 0.0;
        self.event(EventKind::Shot, px, py, pz, w as f64);
        self.loud_shot(NOISE_SHOT * tuned.noise);
        let d = match at {
            Some(p) => [p[0] - from[0], p[1] - from[1], p[2] - from[2]],
            None => [lx, ly, 0.0],
        };
        let yaw = atan2(d[1] as f32, d[0] as f32) as f64;
        let slope = d[2] / (d[0] * d[0] + d[1] * d[1]).sqrt().max(1.0);
        let off = (self.fight.rng.next_f32() as f64 * 2.0 - 1.0) * (WINDOW_SHAKE + tuned.stray);
        // out of the window on that side
        let out = [(cos(yaw as f32) as f64) * 48.0, (sin(yaw as f32) as f64) * 48.0, weapon::EYE_HEIGHT - 8.0];
        let muzzle = [px + out[0], py + out[1], pz + out[2]];
        self.fight.left = out;
        if self.ballistics {
            self.send_at(w, from, d, off, at.is_some(), muzzle);
            return;
        }
        for k in 0..def.pellets {
            let a = (yaw + weapon::pellet_offset(w, k) + off) as f32;
            let b = weapon::Bullet { px: px, py: py, x: from[0], y: from[1], z: from[2], ux: cos(a) as f64, uy: sin(a) as f64, slope: slope };
            let by = self.player_shooter();
            self.pellet(world, b, w, muzzle, &by);
        }
    }

    // Nothing in the hands: in a car or the plane, and dead.
    pub fn fight_rest(&mut self, ch: &mut Character) {
        ch.arms = Overlay::none();
        ch.motion.arms_at(weapon::FISTS, 10.0, 0, 10.0);
        ch.invalidate_pose();
        self.fight.held = None;
        self.fight.reload_left = 0.0;
        self.fight.ready = 0.0;
        self.fight.coming = 0.0;
        self.fight.met = false; // or the picture's knock would stand still
        self.fight.spread = 0.0;
        self.fight.tracers.clear();
        self.fight.marks.clear();
        self.fight.blend.reset();
        self.fight.room = crate::survive_room::Room::new();
        self.fight.swing = crate::survive_swing::Swing::new();
    }

    pub fn fight_step(&mut self, s: &Step, world: &mut World, ch: &mut Character, boom: &mut Boom) {
        if !boom.shoulder {
            // a new boom: the life begins, or the player got out of a car or was moved
            boom.shoulder = true;
            boom.tilt = LEVEL_TILT;
        }
        let dt = s.dt;
        let before = self.fight.cooldown;
        // a cooldown that runs out within a step is owed to the next one, so that a held button keeps the weapon's own rate
        self.fight.cooldown = if before > 0.0 { before - dt } else { 0.0 };
        self.fight.swung += dt;
        self.fight.shot += dt;
        self.fight.ready = (self.fight.ready - dt).max(0.0);
        self.fight.age(dt);
        if s.keys.wheel != 0 {
            self.cycle_weapon(s.keys.wheel);
        }
        let w = self.weapon();
        let def = weapon::def(w);
        if w != self.fight.last {
            self.fight.last = w;
            self.fight.swing = crate::survive_swing::Swing::new();
            self.fight.swung = 10.0;
            self.fight.shot = 10.0;
            self.fight.ready = 0.0;
            self.fight.coming = 0.0;
            self.fight.bloom = weapon::BLOOM_BASE;
        }
        let mut lands = false;
        if self.fight.coming > 0.0 {
            self.fight.coming -= dt;
            if self.fight.coming <= 1.0e-9 {
                self.fight.coming = 0.0;
                lands = true;
            }
        }
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        self.room_step(s, world, ch, boom, w);
        self.reload_step(w, dt);
        // the recoil comes back from when the gun is ready again (recoil.js counts from the shot; at these guns' cooldowns
        // nothing would ever be left of it)
        let bloom = weapon::bloom_recovered(self.fight.bloom, (self.fight.shot - self.between_shots(w)).max(0.0));
        let tuned = self.tuned(w);
        let pull = s.keys.attack_now || (s.keys.attack && (!weapon::one_pull(w) || self.rush.is_some()));
        let free = self.fight.cooldown <= 1.0e-9;
        let mut fire = false;
        let mut blow = false;
        if def.gun {
            if s.keys.reload && self.fight.reload_left <= 0.0 && fit::reload_amount(tuned.magazine, self.fight.loaded[w as usize], self.reserve(w)) > 0 {
                self.start_reload(w);
            }
            if pull && free && self.fight.reload_left <= 0.0 {
                if self.fight.loaded[w as usize] > 0 && self.fight.room.full {
                    // (no room before the muzzle, nor for the round: it stays up, and the round in it. Whoever is close is shoved off)
                    self.fight.room.told = crate::survive_room::TOLD;
                    if s.keys.attack_now && !self.shoved_by(world, boom.yaw).is_empty() {
                        self.shove(world, boom.yaw);
                    }
                } else if self.fight.loaded[w as usize] > 0 {
                    fire = true;
                    self.fight.room.up = false; // (where it was held upright it comes down for this)
                    self.fight.loaded[w as usize] -= 1;
                    self.fight.cooldown += self.between_shots(w);
                    self.fight.shot = 0.0;
                    self.fight.ready = if weapon::one_pull(w) { GUN_READY.max(def.cooldown) } else { GUN_READY };
                    self.event(EventKind::Shot, px, py, pz, w as f64);
                } else if self.reserve(w) > 0 {
                    self.start_reload(w);
                } else {
                    self.fight.cooldown = weapon::DRY_WAIT;
                    self.fight.ready = GUN_READY;
                    self.event(EventKind::Dry, px, py, pz, w as f64);
                }
            }
        } else if pull && free && self.needs.can_swing(def.stamina) {
            blow = true;
            self.fight.cooldown += def.cooldown;
            self.fight.swung = 0.0;
            self.fight.swings += 1;
            self.fight.swing = crate::survive_swing::Swing::new();
            self.fight.met = false;
            self.fight.coming = weapon::wind_up(w);
            lands = self.fight.coming <= 0.0;
            self.fight.ready = BLOW_READY + self.fight.coming;
            self.fight.warded = 0;
            if !lands {
                if let Some((i, _near)) = self.struck_by(world, boom.yaw, w) {
                    self.fight.warded = self.foes.list[i].id;
                }
            }
            self.needs.spend(SWING_COST * def.stamina);
            self.event(EventKind::Swing, px, py, pz, w as f64);
        }
        if (fire || blow) && ch.prone <= 0.0 {
            // the figure turns at once to where it strikes; its legs keep going the way they were
            let to = self.rush_yaw().unwrap_or(boom.yaw);
            if ch.speed > 0.0 {
                ch.aside = wrap_angle(ch.yaw + ch.aside - to);
            }
            ch.yaw = to;
            self.player.yaw = ch.yaw;
        }
        let bloom_left = if fire { fit::bloom_after(bloom, tuned.bloom) } else { bloom };
        // down the sights what is left of the shaking counts half
        let sighted = boom.sights >= survive_sights::SWAP;
        let steady = if sighted { 0.5 } else { 1.0 };
        // with ballistics only the sights are exact (where there are any: FANG_SIGHTS)
        let rough = if self.ballistics && self.sights.allowed && self.player.aiming && !sighted { survive_steady::UNSIGHTED } else { 0.0 };
        let cone = rough + steady * weapon::cone(w, self.player.aiming, self.player.moving, self.player.sprinting, bloom_left);
        self.fight.spread = if def.gun { cone + tuned.stray + def.spread } else { 0.0 };
        self.pose_hands(s, world, ch, boom, w, fire);
        if fire {
            // the first shot of a burst leaves with the bloom as it was, not as it leaves it
            let cone = rough + steady * weapon::cone(w, self.player.aiming, self.player.moving, self.player.sprinting, bloom) + tuned.stray;
            self.fight.bloom = bloom_left;
            self.shoot(s, world, ch, w, cone);
            if self.ballistics {
                self.climb(w, boom);
            }
        }
        if lands {
            // where the camera looks now, not where it did at the click
            self.strike(world, &s.aim, boom.yaw, w);
        }
        self.swing_heard();
    }

    // Where the arms point, how far to the left of the figure's front and how far up.
    pub(crate) fn pointing(&mut self, s: &Step, world: &World, ch: &Character, boom: &Boom, w: u8) -> (f32, f32) {
        let eye = ch.aloft(ch.z + weapon::EYE_HEIGHT, lying::EYE_UP);
        let (origin, dir) = shot_ray(world, s.aim, eye[0], eye[1], ch.z, eye[2], &mut self.scratch);
        // the arms point from about the shoulder at what the cross-hair is on (far enough for a wall at arm's length)
        let tx = s.aim.target[0] - origin[0];
        let ty = s.aim.target[1] - origin[1];
        let tz = s.aim.target[2] - origin[2];
        let far = (tx * tx + ty * ty + tz * tz).sqrt().max(150.0);
        let mut over = origin[2] + dir[2] * far - ch.z - 48.0;
        if ch.prone > 0.0 {
            over = origin[2] + dir[2] * far - ch.lowered(ch.z + 48.0, lying::CHEST_UP);
        }
        let at = Vec3::new((origin[0] + dir[0] * far - eye[0]) as f32, over as f32, (origin[1] + dir[1] * far - eye[1]) as f32);
        let turned = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), ch.yaw + PI);
        let local = turned.conjugate().rotate(at.normalized());
        let swung_at = turned.conjugate().rotate(Vec3::new(-sin(boom.yaw), 0.0, -cos(boom.yaw)));
        let want = if weapon::def(w).gun { local } else { swung_at };
        (atan2(want.x, want.z), atan2(want.y, (want.x * want.x + want.z * want.z).sqrt()).max(-1.0).min(1.0))
    }

    // What the figure has in its hands, and what it is doing with it.
    pub(crate) fn holding(&self, ch: &Character, w: u8) -> Holding {
        let def = weapon::def(w);
        let phase = match ch.stride() {
            Some(p) => p,
            None => 0.0,
        };
        Holding {
            weapon: w,
            aim: Vec3::new(0.0, 0.0, 1.0),
            raised: def.gun && (self.player.aiming || self.fight.ready > 0.0),
            reload: if self.fight.reload_left > 0.0 { (1.0 - self.fight.reload_left / self.tuned(w).reload) as f32 } else { -1.0 },
            swung: self.fight.swung as f32,
            swings: self.fight.swings,
            met: self.fight.met,
            shot: self.fight.shot as f32,
            upm: ch.units_per_metre(),
            speed: ch.speed,
            sprint: self.player.sprinting,
            crouch: ch.crouch,
            phase: phase,
            time: self.seconds as f32,
            on: self.fitted.on(w),
            close: self.fight.close,
            give: self.fight.room.give / ch.units_per_metre(),
            caught: (self.fight.swing.caught, self.fight.swing.at),
        }
    }

    // The arms for what the figure is doing, and the weapon where the posed hand then is.
    fn pose_hands(&mut self, s: &Step, world: &mut World, ch: &mut Character, boom: &Boom, w: u8, snap: bool) {
        let def = weapon::def(w);
        let (aside, rise) = self.pointing(s, world, ch, boom, w);
        let turned = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), ch.yaw + PI);
        if def.gun || w == weapon::FISTS {
            self.room_ease(w, s.dt as f32, snap);
        } else {
            ch.motion.arms_at(w, self.fight.swung as f32, self.fight.swings, self.fight.shot as f32);
            self.swing_step(world, ch, (aside, rise), w, s.dt as f32);
        }
        let holding = self.holding(ch, w);
        let (holding, stance) = survive_held::arms_now(&mut self.fight.blend, holding, aside, rise, s.dt as f32, snap);
        ch.motion.arms_at(w, holding.swung, holding.swings, holding.shot);
        ch.arms = stance.arms;
        // and what of it a figure that lies holds (lying.rs)
        ch.lie.grip = lying::LieGrip { kind: lying::kind(w), aside: aside, rise: survive_held::lie_rise(rise + ch.lie.tip, holding.on), reload: holding.reload, shot: holding.shot, dead: false };
        ch.invalidate_pose();
        self.fight.held = None;
        if def.gun && boom.sights >= survive_sights::SWAP {
            self.fight.held = Some(self.sights_held(s.aim, ch, boom, holding));
            return;
        }
        let hide_for_vault = match ch.vault.active.map(|v| v.kind) {
            Some(crate::vault::VaultKind::High) => true,
            Some(crate::vault::VaultKind::Hurdle) | Some(crate::vault::VaultKind::Window) => ch.arms.two,
            None => false,
        };
        if w == weapon::FISTS || boom.close || hide_for_vault {
            return;
        }
        let model = ch.pose(ch.x, ch.y);
        let bones = ch.bones();
        if bones.len() <= HAND_R {
            return;
        }
        let wrist = bones[HAND_R].transform_point(Vec3::ZERO);
        let along = bones[HAND_R].transform_dir(Vec3::new(0.0, 1.0, 0.0)).normalized();
        let grip = model.transform_point(wrist + along * PALM);
        let (mut forward, mut up) = match ch.held {
            Some(h) if !def.gun => (model.transform_dir(h.haft).normalized(), model.transform_dir(h.top).normalized()),
            _ => (turned.rotate(stance.forward), turned.rotate(stance.up)),
        };
        let lain = ch.lain();
        if lain > 0.0 && def.gun {
            // lying, the gun points where the hands do
            let along = model.transform_dir(ch.lie_ahead()).normalized();
            forward = (forward * (1.0 - lain) + along * lain).normalized();
            let flat = Vec3::new(0.0, 1.0, 0.0);
            up = (up * (1.0 - lain) + (flat - forward * flat.dot(forward)) * lain).normalized();
        }
        // While the right hand cycles a rifle the left hand still holds the fore-end steady.
        let grip = grip - model.transform_dir(survive_held::hand_motion(holding, stance.forward, stance.up)) * (1.0 - lain);
        let place = [ch.x + (grip.x as f64) * 100.0, ch.y + (grip.z as f64) * 100.0, (grip.y as f64) * 100.0];
        self.fight.held = Some(InHand { weapon: w, at: place, forward: forward, up: up, on: holding.on });
    }

    // The trigger pull: the noise, then each pellet, all off the same hand by the same error (attack-rules.js shotAngles).
    fn shoot(&mut self, s: &Step, world: &mut World, ch: &Character, w: u8, cone: f64) {
        let def = weapon::def(w);
        let (px, py) = (self.player.x, self.player.y);
        self.loud_shot(NOISE_SHOT * self.tuned(w).noise);
        let eye = ch.aloft(ch.z + weapon::EYE_HEIGHT, lying::EYE_UP);
        let (origin, dir) = shot_ray(world, s.aim, eye[0], eye[1], ch.z, eye[2], &mut self.scratch);
        let muzzle = match self.fight.held {
            Some(h) => h.muzzle(),
            None => {
                // (with the camera at the player's back no gun is drawn: it leaves where the muzzle would be)
                let c = s.aim.chest;
                let far = FIST_AHEAD + survive_held::muzzle(w).0 as f64;
                [c[0] + dir[0] * far, c[1] + dir[1] * far, c[2] + dir[2] * far]
            }
        };
        self.fight.left = [muzzle[0] - px, muzzle[1] - py, muzzle[2] - self.player.z];
        let yaw = atan2(dir[1] as f32, dir[0] as f32) as f64;
        let pitch = atan2(dir[2] as f32, (dir[0] * dir[0] + dir[1] * dir[1]).sqrt() as f32) as f64;
        let off = (self.fight.rng.next_f32() as f64).sqrt() * cone;
        let round = self.fight.rng.next_f32() * TWO_PI;
        let turn = off * cos(round) as f64;
        let tip = off * sin(round) as f64;
        if self.ballistics {
            let zero = self.zero_of(w);
            self.send_off(w, origin, yaw + turn, pitch + tip, zero, muzzle, distance(origin, s.aim.target));
            return;
        }
        for k in 0..def.pellets {
            let a = (yaw + weapon::pellet_offset(w, k) + turn) as f32;
            let p = (pitch + tip).max(-1.5).min(1.5) as f32;
            let b = weapon::Bullet { px: px, py: py, x: origin[0], y: origin[1], z: origin[2], ux: cos(a) as f64, uy: sin(a) as f64, slope: (sin(p) / cos(p)) as f64 };
            let by = self.player_shooter();
            self.pellet(world, b, w, muzzle, &by);
        }
    }

    // One bullet: stopped by what stands in its way or the ground, and it hurts the first zombie or person on it. `by`: whose it is. What it met.
    pub(crate) fn pellet(&mut self, world: &mut World, b: weapon::Bullet, w: u8, muzzle: [f64; 3], by: &Shooter) -> Option<Struck> {
        let def = weapon::def(w);
        let far = weapon::flight(w);
        let len = (1.0 + b.slope * b.slope).sqrt();
        let d = [b.ux / len, b.uy / len, b.slope / len];
        let from = [b.x, b.y, b.z];
        let reach = far * len;
        let to = [from[0] + d[0] * reach, from[1] + d[1] * reach, from[2] + d[2] * reach];
        let mut t = match world.sight_blocked(from, to, &mut self.scratch) {
            Some(t) => t,
            None => 1.0,
        };
        // the ground, which sight_blocked does not know
        let mut ground = false;
        let steps = ((reach * t / GROUND_STEP).ceil() as i32).max(1);
        for i in 1..(steps + 1) {
            let f = t * (i as f64) / (steps as f64);
            let x = from[0] + d[0] * reach * f;
            let y = from[1] + d[1] * reach * f;
            let z = from[2] + d[2] * reach * f;
            if world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) && world.in_earth(x, y, z) {
                t = f;
                ground = true;
                break;
            }
        }
        if self.rush.is_some() && by.by == PLAYER {
            self.rush_round(world, from, d, reach * t, t < 1.0, w, muzzle);
            return None;
        }
        // the zombies it could meet
        let mut targets: Vec<weapon::Target> = Vec::new();
        let mut index: Vec<usize> = Vec::new();
        let chest = [b.px, b.py, by.chest];
        for i in 0..self.foes.list.len() {
            let z = self.foes.list[i];
            if !z.alive() {
                continue;
            }
            let kind = foe::def(z.kind);
            let touching = weapon::point_blank(z.x - b.px, z.y - b.py, b.ux, b.uy, kind.radius);
            if !touching && weapon::segment_distance(z.x, z.y, from[0], from[1], from[0] + b.ux * far, from[1] + b.uy * far) > kind.radius + weapon::HIT_SLACK {
                continue;
            }
            if touching && world.sight_blocked(chest, [z.x, z.y, z.z + CHEST * kind.scale], &mut self.scratch).is_some() {
                continue;
            }
            if !touching && world.blocks.shields(from, to, z.x, z.y) {
                continue;
            }
            targets.push(weapon::Target { x: z.x, y: z.y, z: z.z, radius: kind.radius, scale: kind.scale });
            index.push(i);
        }
        // and, after them in `targets`, the people
        let mut people: Vec<weapon::Target> = Vec::new();
        let mut who: Vec<u32> = Vec::new();
        self.npc_targets(by.by, &mut people, &mut who);
        let mut them: Vec<u32> = Vec::new();
        for k in 0..people.len() {
            let o = people[k];
            let touching = weapon::point_blank(o.x - b.px, o.y - b.py, b.ux, b.uy, o.radius);
            if !touching && weapon::segment_distance(o.x, o.y, from[0], from[1], from[0] + b.ux * far, from[1] + b.uy * far) > o.radius + weapon::HIT_SLACK {
                continue;
            }
            if touching && world.sight_blocked(chest, [o.x, o.y, o.z + CHEST * o.scale], &mut self.scratch).is_some() {
                continue;
            }
            if !touching && world.blocks.shields(from, to, o.x, o.y) {
                continue;
            }
            targets.push(o);
            them.push(who[k]);
        }
        let mut met: Option<Struck> = None;
        let hit_res = weapon::shot_hit(&targets, b, w, far * t);
        let hit_dist = match hit_res {
            Some((_, _, along)) => along * len,
            None => reach * t,
        };
        let animal_hit = if self.wildlife.is_on() {
            self.wildlife.ray_hit(from, d, hit_dist).filter(|&(ai, at_d, _)| {
                let a = self.wildlife.animals[ai];
                let hp = [from[0] + d[0] * at_d, from[1] + d[1] * at_d, from[2] + d[2] * at_d];
                !world.blocks.shields(from, hp, a.x, a.y)
            })
        } else {
            None
        };
        let end = if let Some((ai, at_d, head)) = animal_hit {
            let at = [from[0] + d[0] * at_d, from[1] + d[1] * at_d, from[2] + d[2] * at_d];
            let damage = if head { def.damage * 1.8 } else { def.damage };
            self.hurt_animal(ai, damage, at);
            self.fight.mark(at, true);
            if w == weapon::CROSSBOW {
                self.bolt_of(world, at, by);
            }
            at
        } else {
            match hit_res {
            Some((k, zone, along)) if k >= index.len() => {
                let id = them[k - index.len()];
                met = Some(Struck::Person(id));
                let o = self.person_place(id);
                let near = (along - targets[k].radius * 0.6).max(0.0);
                let at = [from[0] + b.ux * near, from[1] + b.uy * near, from[2] + b.slope * near];
                self.person_hit(id, def.damage, zone == weapon::ZONE_HEAD, at, by);
                self.fight.mark(at, true);
                if w == weapon::CROSSBOW {
                    self.bolt_of(world, [o[0], o[1], o[2] + 8.0], by);
                }
                at
            }
            Some((k, zone, along)) => {
                let i = index[k];
                met = Some(Struck::Zombie(i));
                let z = self.foes.list[i];
                let kind = foe::def(z.kind);
                let head = zone == weapon::ZONE_HEAD;
                // a head shot counts two and a half times and no vest helps against it
                let damage = if head { def.damage * weapon::HEADSHOT_MULT } else { def.damage };
                let push = if z.kind == foe::BRUTE { weapon::KNOCK_BRUTE } else { def.push };
                if self.hurt_zombie_by(world, i, damage, !head, b.px, b.py, def.stagger, push, by.by) && head && by.by == PLAYER {
                    self.event(EventKind::Headshot, z.x, z.y, z.z, z.kind as f64);
                }
                let near = (along - kind.radius * 0.6).max(0.0);
                let at = [from[0] + b.ux * near, from[1] + b.uy * near, from[2] + b.slope * near];
                self.fight.mark(at, true);
                if w == weapon::CROSSBOW {
                    self.bolt_of(world, [z.x, z.y, z.z + 8.0], by);
                }
                at
            }
            None => {
                let at = [from[0] + d[0] * reach * t, from[1] + d[1] * reach * t, from[2] + d[2] * reach * t];
                if t < 1.0 {
                    self.fight.mark(at, false);
                    // (only the player's rounds wear what they hit)
                    if by.by == PLAYER {
                        self.chip(world, at, d, w);
                    }
                    if w == weapon::CROSSBOW && ground {
                        self.bolt_of(world, at, by);
                    }
                }
                at
            }
        }
        };
        self.npc_passed(from, end, by, met);
        self.round_past(world, from, end, def.damage, by.by);
        // a bolt draws no streak
        if w != weapon::CROSSBOW {
            self.fight.tracers.push(Tracer { ax: muzzle[0], ay: muzzle[1], az: muzzle[2] as f32, bx: end[0], by: end[1], bz: end[2] as f32, ttl: TRACER_LIFE });
        }
        met
    }

    // The bolt of `by` has come down at `at`: the player's is drawn for now, an NPC's was drawn when it was shot.
    pub(crate) fn bolt_of(&mut self, world: &World, at: [f64; 3], by: &Shooter) {
        if by.by == PLAYER {
            self.bolt_back(world, at);
        } else if by.bolt {
            self.bolt_lies(world, at);
        }
    }

    // A bolt that has come down at `at`: in 6 cases of 10 it lies there to be taken again. (The draw is made for a bolt only, so that no other
    // gun's shots move.)
    pub(crate) fn bolt_back(&mut self, world: &World, at: [f64; 3]) {
        if self.fight.rng.next_f32() < BOLT_BACK {
            self.bolt_lies(world, at);
        }
    }

    fn bolt_lies(&mut self, world: &World, at: [f64; 3]) {
        let z = world.stand(at[0], at[1], at[2]);
        let _ = self.loot.lay(at[0], at[1], z, Stack { item: item::BOLTS, count: 1 }, Vec::new());
    }

    // A blow goes where the camera looks: the nearest zombie in the weapon's arc, with no wall between.
    // Where there is nobody it goes into what stands there (survive_break.rs).
    fn strike(&mut self, world: &mut World, aim: &Aim, yaw: f32, w: u8) {
        let def = weapon::def(w);
        let (px, py) = (self.player.x, self.player.y);
        self.loud(NOISE_MELEE);
        let fx = -(sin(yaw) as f64);
        let fy = -(cos(yaw) as f64);
        let by = self.player_shooter();
        let person = self.person_struck(world, by.by, by.from, by.chest, yaw, w);
        if let Some((i, near)) = self.struck_by(world, yaw, w).filter(|z| person.map_or(true, |p| z.1 <= p.1)) {
            let z = self.foes.list[i];
            let kind = foe::def(z.kind);
            let d = near.sqrt().max(1.0);
            let at = [z.x - (z.x - px) / d * kind.radius * 0.6, z.y - (z.y - py) / d * kind.radius * 0.6, z.z + 38.0 * kind.scale];
            self.hurt_zombie(world, i, def.damage, false, px, py, def.stagger, def.push);
            self.fight.mark(at, true);
            self.fight.met = true;
        } else if let Some((who, far)) = person {
            let o = self.person_place(who);
            let d = far.sqrt().max(1.0);
            let at = [o[0] - (o[0] - px) / d * GIRTH * 0.6, o[1] - (o[1] - py) / d * GIRTH * 0.6, o[2] + 38.0];
            self.person_hit(who, def.damage, false, at, &by);
            self.fight.mark(at, true);
            self.fight.met = true;
        } else if let Some((ai, far)) = if self.wildlife.is_on() { self.wildlife.melee_hit(px, py, self.player.z, fx, fy, w) } else { None } {
            let a = self.wildlife.animals[ai];
            let ar = survival::fauna::def(a.kind).radius;
            let d = far.sqrt().max(1.0);
            let at = [a.x - (a.x - px) / d * ar * 0.6, a.y - (a.y - py) / d * ar * 0.6, a.z + survival::fauna::def(a.kind).height * 0.6];
            if world.sight_blocked([px, py, self.player.lowered(self.player.z + CHEST, lying::CHEST_UP)], at, &mut self.scratch).is_none() {
                self.hurt_animal(ai, def.damage, at);
                self.fight.mark(at, true);
                self.fight.met = true;
            }
        } else if self.hack(world, aim, fx, fy, w) {
            self.fight.met = true;
        }
    }

    // The nearest zombie a blow of weapon `w` along `yaw` would meet now, and the square of how far it is.
    fn struck_by(&mut self, world: &World, yaw: f32, w: u8) -> Option<(usize, f64)> {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let fx = -(sin(yaw) as f64);
        let fy = -(cos(yaw) as f64);
        let mut best: Option<usize> = None;
        let mut near = 1.0e9;
        for i in 0..self.foes.list.len() {
            let z = self.foes.list[i];
            if !z.alive() || (z.z - pz).abs() >= 40.0 {
                continue;
            }
            let dx = z.x - px;
            let dy = z.y - py;
            let d = dx * dx + dy * dy;
            if d < near && weapon::blow_reaches(w, dx, dy, fx, fy) && world.sight_blocked([px, py, self.player.lowered(pz + CHEST, lying::CHEST_UP)], [z.x, z.y, z.z + CHEST], &mut self.scratch).is_none() {
                near = d;
                best = Some(i);
            }
        }
        best.map(|i| (i, near))
    }

    // Reduces animal hp, emits AnimalHit / AnimalDied, and marks chunk depleted on kill.
    // `damage` as weapons count it, made for zombies (a walker has 2.1). Animals have health as people do, and lose it by the same measure.
    pub fn hurt_animal(&mut self, i: usize, damage: f64, at: [f64; 3]) -> bool {
        let damage = survival::npc::harm(damage, false, self.mode.flesh);
        if i >= self.wildlife.animals.len() || !self.wildlife.animals[i].alive() {
            return false;
        }
        let kind = self.wildlife.animals[i].kind;
        let chunk = (
            (self.wildlife.animals[i].x / 1000.0).floor() as i32,
            (self.wildlife.animals[i].y / 1000.0).floor() as i32,
        );
        let killed = self.wildlife.animals[i].hurt(damage);
        self.event(EventKind::AnimalHit, at[0], at[1], at[2], damage);
        if killed {
            self.wildlife.mark_depleted(chunk, kind);
            let a = self.wildlife.animals[i];
            self.event(EventKind::AnimalDied, a.x, a.y, a.z, kind as f64);
        }
        killed
    }

    // Whom a shove would reach now, and how far off each is.
    fn shoved_by(&mut self, world: &World, yaw: f32) -> Vec<(usize, f64)> {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let fx = -(sin(yaw) as f64);
        let fy = -(cos(yaw) as f64);
        let mut out = Vec::new();
        for i in 0..self.foes.list.len() {
            let z = self.foes.list[i];
            let dx = z.x - px;
            let dy = z.y - py;
            let d = (dx * dx + dy * dy).sqrt();
            if !z.alive() || z.knock > 0.0 || (z.z - pz).abs() >= 40.0 || d > SHOVE_REACH || (d > SHOVE_TOUCH && dx * fx + dy * fy < SHOVE_COS * d) {
                continue;
            }
            if world.sight_blocked([px, py, self.player.lowered(pz + CHEST, lying::CHEST_UP)], [z.x, z.y, z.z + CHEST], &mut self.scratch).is_some() {
                continue;
            }
            out.push((i, d));
        }
        out
    }

    // Both hands against whoever is close in front: they reel back, and the nearest falls over. It costs stamina, hurts nobody and is
    // the way out of a crowd. Ours.
    pub fn shove(&mut self, world: &World, yaw: f32) {
        if self.shove_wait > 0.0 || self.needs.stamina < SHOVE_COST {
            return;
        }
        self.shove_wait = SHOVE_WAIT;
        self.needs.spend(SHOVE_COST);
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        let mut nearest: Option<usize> = None;
        let mut near = 1.0e9;
        let mut count = 0;
        for (i, d) in self.shoved_by(world, yaw) {
            let z = self.foes.list[i];
            count += 1;
            if z.kind == foe::BRUTE {
                continue; // nobody shoves one of those
            }
            if d < near {
                near = d;
                nearest = Some(i);
            }
            self.foes.list[i].stagger = z.stagger.max(SHOVE_REEL);
            self.push_zombie(world, i, px, py, SHOVE_PUSH);
        }
        if let Some(i) = nearest {
            self.topple(i, px, py);
        }
        self.event(EventKind::Shove, px, py, pz, count as f64);
    }

    // Is the black round a scope drawn (Sights::scope_props), so that one sees only what is in its circle?
    pub fn scope_shown(&self) -> bool {
        self.fight.held.is_some() && !self.fight.unseen && self.sights.scoped()
    }

    // Could the player look through a scope the next moment: on foot, with a gun in hand that has one? What a scope shows is made ready then.
    pub fn scope_at_hand(&self) -> bool {
        let w = self.weapon();
        self.sights.allowed && !self.dead && self.player.on_foot && survive_sights::gun_fitted(w, self.fitted.on(w)[fit::SIGHT]).scope
    }

    // The flash of the player's last shot and the light it leaves: at the gun in the hands, or where the shot left if none is drawn. None: long past,
    // a gun without one, or nothing to be seen of it (through a scope).
    pub fn muzzle_flash(&self) -> Option<MuzzleFlash> {
        let w = self.weapon();
        if self.fight.shot > survive_held::GLOW_LIFE || !weapon::def(w).gun || !self.tuned(w).flash || self.dead {
            return None;
        }
        let age = self.fight.shot;
        match self.fight.held {
            Some(h) if h.weapon == w && !self.fight.unseen && !self.sights.scoped() => Some(MuzzleFlash { weapon: w, at: h.muzzle(), forward: h.forward.normalized(), age: age, sights: self.sights.view }),
            None if !self.sights.scoped() => {
                let o = self.fight.left;
                let at = [self.player.x + o[0], self.player.y + o[1], self.player.z + o[2]];
                Some(MuzzleFlash { weapon: w, at: at, forward: Vec3::new(o[0] as f32, 0.0, o[1] as f32).normalized(), age: age, sights: self.player.on_foot })
            }
            _ => None,
        }
    }

    // The weapon in hand, the muzzle flash and the marks, for Survival::props.
    pub fn fight_props(&self, ox: f64, oy: f64, out: &mut Batch) {
        let place = |p: [f64; 3]| Vec3::new(((p[0] - ox) * 0.01) as f32, (p[2] * 0.01) as f32, ((p[1] - oy) * 0.01) as f32);
        if let Some(h) = self.fight.held.filter(|_h| !self.fight.unseen) {
            let tuned = self.tuned(h.weapon);
            let reload = if self.fight.reload_left > 0.0 { (1.0 - self.fight.reload_left / tuned.reload) as f32 } else { -1.0 };
            if self.sights.scoped() {
                // through the scope there is no gun, no hand and no flash
                self.scope_props(ox, oy, out);
            } else {
                let from = out.mats.len();
                survive_held::draw_action(out, h.weapon, place(h.at), h.forward, h.up, self.fight.shot as f32, reload, self.fight.loaded[h.weapon as usize] == 0, h.on, self.player.lying);
                if !self.player.indoors {
                    survive_held::keep_whole(out, from);
                }
                if self.sights.view {
                    self.sights_props(h, place(h.at), out);
                }
            }
        }
        if let Some(f) = self.muzzle_flash().filter(|_f| !self.fight.soft) {
            f.build(ox, oy, out);
        }
        for h in self.fight.slung.iter() {
            let from = out.mats.len();
            survive_held::draw_action(out, h.weapon, place(h.at), h.forward, h.up, 10.0, -1.0, self.fight.loaded[h.weapon as usize] == 0, h.on, false);
            if !self.player.indoors {
                survive_held::keep_whole(out, from);
            }
        }
        for i in 0..self.fight.marks.len() {
            let m = self.fight.marks[i];
            let age = m.age as f32;
            if m.flesh {
                survive_held::build_lump(out, place([m.x, m.y, m.z]), 1.3 - 3.0 * age, Color::rgb(126, 34, 30));
            } else {
                survive_held::build_lump(out, place([m.x, m.y, m.z + 12.0 * m.age]), 1.2 + 8.0 * age, Color::rgb(188, 180, 166));
            }
        }
        out.mat = MAT_PLAIN;
    }
}
