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
    wait: f64,
    scorch: f64,
    others: f64, // the same for everybody who is not the player
}

impl Fires {
    pub fn new() -> Fires {
        Fires { flying: Vec::new(), burning: Vec::new(), wait: 0.0, scorch: 0.0, others: 0.0 }
    }
}

impl Survival {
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
        self.burn_foes(world, s.dt);
        self.fires.scorch -= s.dt;
        if self.player.on_foot && !self.dead && self.fires.scorch <= 0.0 {
            let (x, y, z) = (self.player.x, self.player.y, self.player.z);
            // (burning petrol, or a part that burns: water puts out only the latter)
            let at = match self.in_fire(x, y, z) {
                Some(f) => Some([f.x, f.y, f.z]),
                None => self.blaze.sears(x, y, z).filter(|_a| !wades(world, x, y, z)),
            };
            if let Some(at) = at {
                self.fires.scorch = SCORCH_EVERY;
                self.hurt_player_by(Blow::Fire, SCORCH, at, false);
            }
        }
        self.burn_people(world, s.dt);
    }

    // People who are not players are burnt by what burns as the player is.
    fn burn_people(&mut self, world: &World, dt: f64) {
        self.fires.others -= dt;
        if !self.blaze.any() || self.fires.others > 0.0 {
            return;
        }
        let mut burnt: Vec<(u32, [f64; 3])> = Vec::new();
        for n in self.npcs.list.iter() {
            let p = n.place();
            if !n.dead && !n.aloft() && !wades(world, p[0], p[1], p[2]) {
                if let Some(at) = self.blaze.sears(p[0], p[1], p[2]) {
                    burnt.push((n.id, at));
                }
            }
        }
        if burnt.len() > 0 {
            self.fires.others = SCORCH_EVERY;
        }
        for (id, at) in burnt {
            self.npc_wounded(id, SCORCH, false, 0, at);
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

    fn burn_foes(&mut self, world: &World, dt: f64) {
        for i in 0..self.foes.list.len() {
            let mut z = self.foes.list[i];
            if !z.alive() {
                if z.burn > 0.0 {
                    self.foes.list[i].burn = z.burn - dt;
                }
                continue;
            }
            if self.in_fire(z.x, z.y, z.z).is_some() || self.blaze.sears(z.x, z.y, z.z).is_some() {
                z.burn = ALIGHT;
            }
            if z.burn <= 0.0 {
                continue;
            }
            if wades(world, z.x, z.y, z.z) {
                self.foes.list[i].burn = 0.0;
                continue;
            }
            z.burn -= dt;
            let last = z.hp <= BURNS * dt;
            if !last {
                z.hp -= BURNS * dt;
            }
            self.foes.list[i] = z;
            if last {
                self.hurt_zombie(world, i, z.hp + 0.001, false, z.x + z.face_x, z.y + z.face_y, 0.0, 0.0);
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
