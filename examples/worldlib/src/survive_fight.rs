// survive_fight - blows and shots, reloading and the weapon in hand. Rules: survival::weapon. Owner: the fight slice.
// This version: one blow or one ray at a time, no spread, no recoil.

use fang::math::{cos, sin};
use fang::rng::Rng;
use survival::needs::SWING_COST;
use survival::senses::{NOISE_MELEE, NOISE_SHOT};
use survival::weapon;

use crate::character::Boom;
use crate::character::Character;
use crate::world::World;
use crate::onslaught::Tracer;
use crate::survive::{EventKind, Step, Survival, CHEST};

const TRACER_LIFE: f32 = 0.08;

pub struct Fight {
    pub cooldown: f64,
    pub reload_left: f64, // of a reload under way; 0: none
    pub loaded: [u16; weapon::COUNT], // rounds in each gun
    pub swung: f64, // seconds since the last blow (for the hand's drawing)
    pub shot: f64,  // seconds since the last shot (for the muzzle flash)
    pub tracers: Vec<Tracer>,
    pub rng: Rng,
}

impl Fight {
    pub fn new(seed: u32) -> Fight {
        Fight { cooldown: 0.0, reload_left: 0.0, loaded: [0; weapon::COUNT], swung: 10.0, shot: 10.0, tracers: Vec::new(), rng: Rng::new(seed | 1) }
    }
}

impl Survival {
    // Rounds in the gun in hand and in the bag (0, 0 for a blade or the fists).
    pub fn rounds(&self) -> (u16, u32) {
        let w = self.weapon();
        let def = weapon::def(w);
        if !def.gun {
            return (0, 0);
        }
        (self.fight.loaded[w as usize], self.bag.count(def.ammo))
    }

    // The wheel: the next (dir > 0) or previous weapon of the bag, the fists among them.
    pub fn cycle_weapon(&mut self, dir: i32) {
        // the places: the fists (an empty or weaponless pocket), then the pockets with a weapon
        let mut places: Vec<usize> = Vec::new();
        let mut fists = None;
        for i in 0..self.bag.slots.len() {
            let w = match self.bag.slot(i) {
                Some(s) => weapon::of_item(Some(s.item)),
                None => weapon::FISTS,
            };
            if w != weapon::FISTS {
                places.push(i);
            } else if fists.is_none() {
                fists = Some(i);
            }
        }
        if let Some(i) = fists {
            places.push(i);
        }
        let n = places.len();
        if n == 0 {
            return;
        }
        let mut at = n - 1;
        for k in 0..n {
            if places[k] == self.hand {
                at = k;
            }
        }
        let next = if dir > 0 { (at + 1) % n } else { (at + n - 1) % n };
        self.hand = places[next];
        self.fight.reload_left = 0.0;
    }

    pub fn fight_step(&mut self, s: &Step, world: &mut World, _ch: &mut Character, boom: &mut Boom) {
        let dt = s.dt;
        self.fight.cooldown = (self.fight.cooldown - dt).max(0.0);
        self.fight.swung += dt;
        self.fight.shot += dt;
        let mut k = 0;
        while k < self.fight.tracers.len() {
            self.fight.tracers[k].ttl -= dt as f32;
            if self.fight.tracers[k].ttl <= 0.0 {
                self.fight.tracers.remove(k);
            } else {
                k += 1;
            }
        }
        if s.keys.wheel != 0 {
            self.cycle_weapon(s.keys.wheel);
        }
        let w = self.weapon();
        let def = weapon::def(w);
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        if def.gun {
            if self.fight.reload_left > 0.0 {
                self.fight.reload_left -= dt;
                if self.fight.reload_left <= 0.0 {
                    self.fight.reload_left = 0.0;
                    let n = weapon::reload_amount(w, self.fight.loaded[w as usize], self.bag.count(def.ammo));
                    self.bag.spend(def.ammo, n as u32);
                    self.fight.loaded[w as usize] += n;
                    self.event(EventKind::Reloaded, px, py, pz, n as f64);
                }
                return;
            }
            if s.keys.reload && weapon::reload_amount(w, self.fight.loaded[w as usize], self.bag.count(def.ammo)) > 0 {
                self.fight.reload_left = def.reload;
                self.event(EventKind::Reload, px, py, pz, w as f64);
                return;
            }
            if !s.keys.attack_now || self.fight.cooldown > 0.0 {
                return;
            }
            self.fight.cooldown = def.cooldown;
            if self.fight.loaded[w as usize] == 0 {
                self.event(EventKind::Dry, px, py, pz, w as f64);
                return;
            }
            self.fight.loaded[w as usize] -= 1;
            self.fight.shot = 0.0;
            self.event(EventKind::Shot, px, py, pz, w as f64);
            self.foes.noise(px, py, pz, NOISE_SHOT * def.noise);
            let from = s.aim.chest;
            let dir = s.aim.dir;
            let far = [from[0] + dir[0] * def.reach, from[1] + dir[1] * def.reach, from[2] + dir[2] * def.reach];
            let mut reach = match world.sight_blocked(from, far, &mut self.scratch) {
                Some(t) => def.reach * t,
                None => def.reach,
            };
            if let Some((i, t)) = self.foes.ray_hit(from, dir, reach) {
                reach = t;
                self.hurt_zombie(world, i, def.damage, true, px, py, def.stagger, def.push);
            }
            self.fight.tracers.push(Tracer { ax: from[0], ay: from[1], az: from[2] as f32, bx: from[0] + dir[0] * reach, by: from[1] + dir[1] * reach, bz: (from[2] + dir[2] * reach) as f32, ttl: TRACER_LIFE });
            return;
        }
        if !s.keys.attack || self.fight.cooldown > 0.0 || !self.needs.can_swing(def.stamina) {
            return;
        }
        self.fight.cooldown = def.cooldown;
        self.fight.swung = 0.0;
        self.needs.spend(SWING_COST * def.stamina);
        self.event(EventKind::Swing, px, py, pz, w as f64);
        self.foes.noise(px, py, pz, NOISE_MELEE);
        // the blow goes where the figure faces the camera's way: the nearest zombie in the arc, with no wall between
        let yaw = boom.yaw;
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
            if d < near && weapon::blow_reaches(w, dx, dy, fx, fy) && world.sight_blocked([px, py, pz + CHEST], [z.x, z.y, z.z + CHEST], &mut self.scratch).is_none() {
                near = d;
                best = Some(i);
            }
        }
        if let Some(i) = best {
            self.hurt_zombie(world, i, def.damage, false, px, py, def.stagger, def.push);
        }
    }
}
