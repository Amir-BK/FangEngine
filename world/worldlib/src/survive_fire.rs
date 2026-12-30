// survive_fire - fire bottles: G throws one where the cross-hair points. It breaks on the first thing in its way, on the ground or on
// a zombie, and what stands in the fire or walks through it burns on for a while. So does the player. Everybody near hears it break
// and comes to look, which makes it a lure too. The flames and their light are drawn by worldvk (daylight.rs). Ours, not ZombieGame's.

use fang::batch::Batch;
use fang::color::Color;
use survival::item;

use crate::shapes::prism;
use crate::survive::{Blow, EventKind, Step, Survival};
use crate::survive_blaze::wades;
use crate::world::World;

const SPEED: f64 = 620.0; // units a second as it leaves the hand,
const LIFT: f64 = 0.16; // and how much steeper than the cross-hair it goes
pub(crate) const GRAVITY: f64 = 330.0;
const WAIT: f64 = 0.7; // seconds between two throws
const TOUCH: f64 = 30.0; // it breaks on a zombie this near its middle
const LASTS: f64 = 14.0; // seconds a fire burns
pub const WIDE: f64 = 95.0; // its radius
const FULL: f64 = 0.35; // seconds until it has spread
const HEARD: f64 = 800.0; // how far the breaking is heard
const ALIGHT: f64 = 5.0; // seconds a zombie burns on
const BURNS: f64 = 0.62; // what that takes a second (a walker has 2.1)
const SCORCH: f64 = 5.0; // what it takes the player in each
const SCORCH_EVERY: f64 = 0.4; // of these
pub const PLAYER_ALIGHT: f64 = 4.5; // seconds the player burns on after leaving fire
const PLAYER_BURN_DMG: f64 = 3.0; // damage per burn tick while burning outside fire
const PLAYER_BURN_EVERY: f64 = 0.5; // seconds between ongoing burn ticks (6 HP/s)
const CAMP_PLAYER_TOUCH: f64 = 22.0; // stepping onto a lit campfire
const ZOMBIE_SPREAD_R: f64 = 28.0; // burning zombie igniting touching zombie
const ZOMBIE_SPREAD_MIN: f64 = 1.5; // burning zombie must have >1.5s burn left to pass fire on
const CAR_BURN_R: f64 = 85.0; // burning car igniting nearby zombies
const FLOOR: f64 = 60.0; // no farther up or down
const MOST: usize = 5; // fires at once

#[derive(Clone, Copy)]
pub struct Bottle {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    vx: f64,
    vy: f64,
    vz: f64,
    age: f64,
}

impl Bottle {
    pub(crate) fn thrown(at: [f64; 3], v: [f64; 3]) -> Bottle {
        Bottle { x: at[0], y: at[1], z: at[2], vx: v[0], vy: v[1], vz: v[2], age: 0.0 }
    }
}

#[derive(Clone, Copy)]
pub struct Fire {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub age: f64,
    pub wide: f64,  // how far it spreads from there,
    pub lasts: f64, // and seconds it burns
}

impl Fire {
    // How far it has spread, and how much is left of it: 0 to 1.
    pub fn strength(&self) -> f64 {
        (self.age / FULL).min(1.0).min((self.lasts - self.age) / 2.5).max(0.0)
    }
}

pub struct Fires {
    pub flying: Vec<Bottle>,
    pub burning: Vec<Fire>,
    pub player_burn: f64, // remaining seconds the player is on fire
    player_burn_wait: f64,
    wait: f64,
    scorch: f64,
    others: f64, // the same for everybody who is not the player
}

impl Fires {
    pub fn new() -> Fires {
        Fires { flying: Vec::new(), burning: Vec::new(), player_burn: 0.0, player_burn_wait: 0.0, wait: 0.0, scorch: 0.0, others: 0.0 }
    }
}

impl Survival {
    pub fn ignite_player(&mut self, seconds: f64) {
        if self.dead || self.rush.is_some() || seconds <= 0.0 {
            return;
        }
        if self.fires.player_burn <= 0.0 {
            let (x, y, z) = (self.player.x, self.player.y, self.player.z);
            self.event(EventKind::Catches, x, y, z + 30.0, 0.0);
            self.fires.player_burn_wait = PLAYER_BURN_EVERY;
        }
        self.fires.player_burn = self.fires.player_burn.max(seconds);
    }

    pub fn ignite_zombie(&mut self, i: usize, seconds: f64) {
        if i >= self.foes.list.len() || !self.foes.list[i].alive() || seconds <= 0.0 {
            return;
        }
        let was = self.foes.list[i].burn;
        self.foes.list[i].burn = was.max(seconds);
        if was <= 0.0 {
            let z = self.foes.list[i];
            self.event(EventKind::Catches, z.x, z.y, z.z + 30.0, 0.0);
        }
    }

    // `thrown`: the key was pressed.
    pub fn fire_step(&mut self, s: &Step, world: &World, thrown: bool) {
        self.fires.wait -= s.dt;
        if thrown && self.fires.wait <= 0.0 && !self.dead && self.bag.spend(item::FIRE_BOTTLE, 1) == 1 {
            self.fires.wait = WAIT;
            let d = s.aim.dir;
            let c = s.aim.chest;
            self.fires.flying.push(Bottle { x: c[0], y: c[1], z: c[2] + 14.0, vx: d[0] * SPEED, vy: d[1] * SPEED, vz: (d[2] + LIFT) * SPEED, age: 0.0 });
            self.event(EventKind::Throws, c[0], c[1], c[2], 0.0);
        }
        let mut k = 0;
        while k < self.fires.flying.len() {
            let from = self.fires.flying[k];
            let mut b = from;
            b.age += s.dt;
            b.vz -= GRAVITY * s.dt;
            b.x += b.vx * s.dt;
            b.y += b.vy * s.dt;
            b.z += b.vz * s.dt;
            let mut at = None;
            if let Some(t) = world.sight_blocked([from.x, from.y, from.z], [b.x, b.y, b.z], &mut self.scratch) {
                // this side of what it hit
                let t = (t - 0.15).max(0.0);
                at = Some((from.x + (b.x - from.x) * t - b.vx * 0.02, from.y + (b.y - from.y) * t - b.vy * 0.02, from.z + (b.z - from.z) * t));
            }
            for i in 0..self.foes.list.len() {
                let z = &self.foes.list[i];
                if at.is_none() && z.alive() && (z.x - b.x).abs() < TOUCH && (z.y - b.y).abs() < TOUCH && b.z > z.z && b.z < z.z + 62.0 * survival::foe::def(z.kind).scale {
                    at = Some((z.x, z.y, z.z + 5.0));
                }
            }
            let ground = world.stand(b.x, b.y, b.z);
            if at.is_none() && (b.z <= ground || b.age > 4.0) {
                at = Some((b.x, b.y, ground));
            }
            match at {
                Some((x, y, z)) => {
                    self.fires.flying.remove(k);
                    let ground = world.stand(x, y, z);
                    self.set_fire(x, y, ground);
                }
                None => {
                    self.fires.flying[k] = b;
                    k += 1;
                }
            }
        }
        for f in self.fires.burning.iter_mut() {
            f.age += s.dt;
        }
        self.fires.burning.retain(|f| f.age < f.lasts);
        self.burn_foes(s, world, s.dt);
        self.fires.scorch -= s.dt;
        if self.dead {
            self.fires.player_burn = (self.fires.player_burn - s.dt).max(0.0);
        } else {
            let (x, y, z) = (self.player.x, self.player.y, self.player.z);
            let wet = self.player.on_foot && (self.player.swimming || wades(world, x, y, z));
            if wet && self.fires.player_burn > 0.0 {
                self.fires.player_burn = 0.0;
                self.event(EventKind::Hisses, x, y, z + 15.0, 0.0);
            }
            if self.player.on_foot {
                // (burning petrol, a part that burns, or a lit campfire: water puts out the latter two)
                let mut camp = false;
                let at = match self.in_fire(x, y, z) {
                    Some(f) => Some([f.x, f.y, f.z]),
                    None if wet => None,
                    None => match self.blaze.sears(x, y, z) {
                        Some(a) => Some(a),
                        None => {
                            let mut hit = None;
                            for p in self.craft.props.iter() {
                                if p.kind == survival::craft::PROP_CAMPFIRE && p.on && (z - p.z).abs() < 40.0 {
                                    let (dx, dy) = (x - p.x, y - p.y);
                                    if dx * dx + dy * dy < CAMP_PLAYER_TOUCH * CAMP_PLAYER_TOUCH {
                                        camp = true;
                                        hit = Some([p.x, p.y, p.z]);
                                        break;
                                    }
                                }
                            }
                            hit
                        }
                    },
                };
                if let Some(at) = at {
                    self.ignite_player(if camp { 3.5 } else { PLAYER_ALIGHT });
                    self.fires.player_burn_wait = PLAYER_BURN_EVERY;
                    if self.fires.scorch <= 0.0 {
                        self.fires.scorch = SCORCH_EVERY;
                        self.hurt_player_by(Blow::Fire, SCORCH, at, false);
                    }
                } else if self.fires.player_burn > 0.0 {
                    let prone = if self.lying || self.player.lying { 2.0 } else { 0.0 };
                    let rate = 1.0 + 2.5 * self.rain + prone;
                    self.fires.player_burn = (self.fires.player_burn - s.dt * rate).max(0.0);
                    self.fires.player_burn_wait -= s.dt;
                    if self.fires.player_burn > 0.0 && self.fires.player_burn_wait <= 0.0 {
                        self.fires.player_burn_wait = PLAYER_BURN_EVERY;
                        self.hurt_player_by(Blow::Fire, PLAYER_BURN_DMG, [x, y, z], false);
                    }
                }
                if self.fires.player_burn > 0.5 && !self.dead {
                    for i in 0..self.foes.list.len() {
                        let q = self.foes.list[i];
                        if q.alive() && q.burn < 1.0 && (q.z - z).abs() < 45.0 {
                            let (dx, dy) = (q.x - x, q.y - y);
                            if dx * dx + dy * dy < ZOMBIE_SPREAD_R * ZOMBIE_SPREAD_R && !wades(world, q.x, q.y, q.z) {
                                self.ignite_zombie(i, ALIGHT * 0.8);
                            }
                        }
                    }
                }
            }
        }
        self.burn_people(world, s.dt);
    }

    // People who are not players are burnt by what burns as the player is, and burn on for a while.
    fn burn_people(&mut self, world: &World, dt: f64) {
        if self.npcs.list.is_empty() {
            return;
        }
        let mut lit_now: Vec<(u32, [f64; 3], bool)> = Vec::new();
        let mut after: Vec<(u32, [f64; 3])> = Vec::new();
        let mut hiss: Vec<[f64; 3]> = Vec::new();
        self.fires.others -= dt;
        let check_direct = self.fires.others <= 0.0;
        let has_world_fire = self.blaze.any() || !self.fires.burning.is_empty() || self.craft.props.iter().any(|p| p.kind == survival::craft::PROP_CAMPFIRE && p.on);
        for i in 0..self.npcs.list.len() {
            let p = self.npcs.list[i].place();
            let dead = self.npcs.list[i].dead;
            let aloft = self.npcs.list[i].aloft();
            if dead {
                if self.npcs.list[i].burn > 0.0 {
                    self.npcs.list[i].burn = (self.npcs.list[i].burn - dt).max(0.0);
                }
                continue;
            }
            if aloft {
                continue;
            }
            let wet = wades(world, p[0], p[1], p[2]);
            if wet && self.npcs.list[i].burn > 0.0 {
                self.npcs.list[i].burn = 0.0;
                hiss.push([p[0], p[1], p[2] + 15.0]);
            }
            let mut in_direct = None;
            if has_world_fire && (check_direct || self.npcs.list[i].burn <= 0.0) {
                in_direct = match self.in_fire(p[0], p[1], p[2]) {
                    Some(f) => Some([f.x, f.y, f.z]),
                    None if wet => None,
                    None => self.blaze.sears(p[0], p[1], p[2]).or_else(|| {
                        for prop in self.craft.props.iter() {
                            if prop.kind == survival::craft::PROP_CAMPFIRE && prop.on && (p[2] - prop.z).abs() < 40.0 {
                                let (dx, dy) = (p[0] - prop.x, p[1] - prop.y);
                                if dx * dx + dy * dy < CAMP_PLAYER_TOUCH * CAMP_PLAYER_TOUCH {
                                    return Some([prop.x, prop.y, prop.z]);
                                }
                            }
                        }
                        None
                    }),
                };
            }
            if let Some(at) = in_direct {
                let id = self.npcs.list[i].id;
                let was = self.npcs.list[i].burn;
                self.npcs.list[i].burn = was.max(PLAYER_ALIGHT);
                if check_direct {
                    lit_now.push((id, at, was <= 0.0));
                } else if was <= 0.0 {
                    lit_now.push((id, at, true));
                }
            } else if self.npcs.list[i].burn > 0.0 {
                let was = self.npcs.list[i].burn;
                let rate = 1.0 + 2.5 * self.rain;
                let now = (was - dt * rate).max(0.0);
                self.npcs.list[i].burn = now;
                if (now / PLAYER_BURN_EVERY).floor() < (was / PLAYER_BURN_EVERY).floor() {
                    after.push((self.npcs.list[i].id, p));
                }
            }
        }
        if !lit_now.is_empty() && check_direct {
            self.fires.others = SCORCH_EVERY;
        }
        for p in hiss {
            self.event(EventKind::Hisses, p[0], p[1], p[2], 0.0);
        }
        for (id, at, fresh) in lit_now {
            if fresh {
                self.event(EventKind::Catches, at[0], at[1], at[2] + 30.0, 0.0);
            }
            if check_direct {
                self.npc_wounded(id, SCORCH, false, 0, at);
            }
        }
        for (id, at) in after {
            self.npc_wounded(id, PLAYER_BURN_DMG, false, 0, at);
        }
    }

    pub fn set_fire(&mut self, x: f64, y: f64, z: f64) {
        let wide = self.rush.as_ref().map_or(WIDE, |r| r.fire_wide.max(WIDE));
        self.burn_at(x, y, z, wide, 1.0);
        self.foes.noise(x, y, z, HEARD);
        self.event(EventKind::Bursts, x, y, z, 0.0);
    }

    // Petrol burns there, `wide` units round and so many times as long as a bottle's: without the breaking of one (a blast is heard by itself).
    pub(crate) fn burn_at(&mut self, x: f64, y: f64, z: f64, wide: f64, times: f64) {
        if self.fires.burning.len() >= MOST {
            self.fires.burning.remove(0);
        }
        self.fires.burning.push(Fire { x: x, y: y, z: z, age: 0.0, wide: wide, lasts: LASTS * times });
    }

    fn in_fire(&self, x: f64, y: f64, z: f64) -> Option<Fire> {
        for f in self.fires.burning.iter() {
            let r = f.wide * f.strength();
            if (x - f.x) * (x - f.x) + (y - f.y) * (y - f.y) < r * r && (z - f.z).abs() < FLOOR {
                return Some(*f);
            }
        }
        None
    }

    fn burn_foes(&mut self, s: &Step, world: &World, dt: f64) {
        let mut hot_cars: Vec<(f64, f64, f64)> = Vec::new();
        if let Some(c) = s.cars {
            for car in c.harmed(self.player.x, self.player.y, 4000.0).iter() {
                if car.dead >= 0.0 && car.dead < survival::crash::BURNS {
                    hot_cars.push((car.x, car.y, car.z));
                }
            }
        }
        let mut spreaders: Vec<(f64, f64, f64)> = Vec::new();
        let decay = dt * (1.0 + 1.5 * self.rain);
        for i in 0..self.foes.list.len() {
            let mut z = self.foes.list[i];
            if !z.alive() {
                if z.burn > 0.0 {
                    self.foes.list[i].burn = (z.burn - decay).max(0.0);
                }
                continue;
            }
            let by_car = !hot_cars.is_empty() && hot_cars.iter().any(|c| (c.2 - z.z).abs() < FLOOR && (c.0 - z.x) * (c.0 - z.x) + (c.1 - z.y) * (c.1 - z.y) < CAR_BURN_R * CAR_BURN_R);
            if self.in_fire(z.x, z.y, z.z).is_some() || self.blaze.sears(z.x, z.y, z.z).is_some() || by_car {
                let was = z.burn;
                z.burn = ALIGHT;
                if was <= 0.0 {
                    self.event(EventKind::Catches, z.x, z.y, z.z + 30.0, 0.0);
                }
            }
            if z.burn <= 0.0 {
                continue;
            }
            if wades(world, z.x, z.y, z.z) {
                self.foes.list[i].burn = 0.0;
                self.event(EventKind::Hisses, z.x, z.y, z.z + 10.0, 0.0);
                continue;
            }
            z.burn -= decay;
            if z.burn > ZOMBIE_SPREAD_MIN {
                spreaders.push((z.x, z.y, z.z));
            }
            let last = z.hp <= BURNS * dt;
            if !last {
                z.hp -= BURNS * dt;
            }
            self.foes.list[i] = z;
            if last {
                self.hurt_zombie(world, i, z.hp + 0.001, false, z.x + z.face_x, z.y + z.face_y, 0.0, 0.0);
            }
        }
        if !spreaders.is_empty() {
            for j in 0..self.foes.list.len() {
                let q = self.foes.list[j];
                if !q.alive() || q.burn >= 1.0 {
                    continue;
                }
                let near = spreaders.iter().any(|sp| (sp.2 - q.z).abs() < 45.0 && (sp.0 - q.x) * (sp.0 - q.x) + (sp.1 - q.y) * (sp.1 - q.y) < ZOMBIE_SPREAD_R * ZOMBIE_SPREAD_R);
                if near && !wades(world, q.x, q.y, q.z) {
                    self.ignite_zombie(j, ALIGHT * 0.85);
                }
            }
        }
    }

    pub fn fire_props(&self, ox: f64, oy: f64, out: &mut Batch) {
        for b in self.fires.flying.iter() {
            prism(out, b.x - ox, b.y - oy, b.z, 2.6, 8.0, 6, true, Color::rgb(70, 110, 60));
            prism(out, b.x - ox, b.y - oy, b.z + 8.0, 1.2, 4.0, 5, true, Color::rgb(230, 220, 200));
        }
    }
}
