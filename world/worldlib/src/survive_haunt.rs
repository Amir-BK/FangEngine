// survive_haunt - a house one walks into need not be as empty as it looks. The first time the player has been in a house for a few
// seconds and nobody alive is in it, there may be somebody after all: in another room or on another storey, out of sight. For a while
// it only stands there and moans; then it knocks something over, and comes. The first house of a life always has one. Its dice are
// its own. Ours, not ZombieGame's.

use fang::math::atan2;
use fang::rng::Rng;
use survival::foe;
use survival::senses::{self, Mind};

use crate::housewalk::{self, HouseWalk};
use crate::survive::{EventKind, Step, Survival};
use crate::survive_foes::Zombie;
use crate::world::World;

const SETTLED: f64 = 3.0; // seconds in a house after which it is looked at
const CHANCE: f32 = 0.6; // of a house that seemed empty, after the first
const STIRS: f64 = 9.0; // seconds until it comes,
const STIRS_SPREAD: f64 = 14.0; // or up to so many more
const CREAKS: [f64; 4] = [8.0, 7.4, 3.2, 2.7]; // seconds before that it is heard to shift its feet
const PATIENCE: f64 = 60.0; // seconds it goes on looking for the player
const LIES: f32 = 0.5; // so many of them lie there like a dead one, and get up when the player has come near and turns away
const LIES_LONGER: f64 = 22.0; // seconds more until such a one comes by itself
const LIES_NEAR: f64 = 105.0; // the player this near has seen it;
const LIES_TOUCH: f64 = 42.0; // this near it wakes at once,
const LIES_STAYS: f64 = 2.6; // and after so many seconds in any case
const NEAREST: f64 = 170.0; // it is no nearer than this, on the same storey
const LYING: f64 = 1.0e6;
const UNEASY: f64 = 3.5; // seconds before it comes the torch begins to flicker,
const BRUTE_UNEASY: f64 = 700.0; // and with a brute this near
const TRIES: usize = 8; // places looked at in a step
const GIVE_UP: u32 = 60; // steps after which the house is left empty

pub struct Haunt {
    house: Option<(i64, i64)>, // the one the player is in
    seconds: f64,
    seen: Vec<(i64, i64)>, // houses that have had their turn
    looking: u32,          // steps still to look for a place in
    pub who: Option<u32>,  // the one that waits
    wait: f64,             // until it stirs; below zero: since
    stirred: bool,
    pub chance: f32, // of one that plays dead
    pub lies: bool, // it plays dead,
    close: f64,     // the player has been near it for so long,
    nearest: f64,   // and as near as this
    pub count: u32,
    rng: Rng,
}

impl Haunt {
    pub fn new(seed: u32) -> Haunt {
        Haunt { house: None, seconds: 0.0, seen: Vec::new(), looking: 0, who: None, wait: 0.0, stirred: false, chance: LIES, lies: false, close: 0.0, nearest: 1.0e9, count: 0, rng: Rng::new(seed | 1) }
    }
}

// The open house the player stands in.
fn house_of(world: &World, x: f64, y: f64, z: f64) -> Option<(usize, usize)> {
    let cx = (x / 1000.0).floor() as i32;
    let cy = (y / 1000.0).floor() as i32;
    for dy in -1..2 {
        for dx in -1..2 {
            if let Some(slot) = world.get(cx + dx, cy + dy) {
                let open = &world.slots[slot].open;
                for k in 0..open.len() {
                    if open[k].indoors(x, y, z + 30.0) {
                        return Some((slot, k));
                    }
                }
            }
        }
    }
    None
}

impl Survival {
    pub fn haunt_step(&mut self, s: &Step, world: &World) {
        if !self.director.on || !self.mode.hunts || self.dead {
            return;
        }
        self.haunt_stirs(s, world);
        let at = if self.player.on_foot && self.player.indoors { house_of(world, self.player.x, self.player.y, self.player.z) } else { None };
        let (slot, k) = match at {
            Some(at) => at,
            None => {
                self.haunt.house = None;
                self.haunt.looking = 0;
                return;
            }
        };
        let h = &world.slots[slot].open[k];
        let key = (h.spec.lcx.floor() as i64, h.spec.lcy.floor() as i64);
        if self.haunt.house != Some(key) {
            self.haunt.house = Some(key);
            self.haunt.seconds = 0.0;
            self.haunt.looking = 0;
        }
        self.haunt.seconds += s.dt;
        if self.haunt.looking > 0 {
            self.haunt.looking -= 1;
            if self.haunt_place(s, world, h) {
                self.haunt.looking = 0;
            }
            return;
        }
        if self.haunt.seconds < SETTLED || self.haunt.seen.iter().any(|q| *q == key) {
            return;
        }
        self.haunt.seen.push(key);
        for i in 0..self.foes.list.len() {
            let z = &self.foes.list[i];
            if z.alive() && h.indoors(z.x, z.y, z.z + 30.0) {
                return;
            }
        }
        // (something has always been waiting in the wreck's hold: docs/design/landmarks.md)
        if self.haunt.count == 0 || self.haunt.rng.next_f32() < CHANCE || h.spec.civic == worldgen::civic::FREIGHTER {
            self.haunt.looking = GIVE_UP;
        }
    }

    // It has waited long enough: something falls over, and it comes.
    fn haunt_stirs(&mut self, s: &Step, world: &World) {
        let id = match self.haunt.who {
            Some(id) => id,
            None => return,
        };
        let before = self.haunt.wait;
        self.haunt.wait -= s.dt;
        let mut creaks = false;
        for at in CREAKS {
            creaks = creaks || (before > at && self.haunt.wait <= at);
        }
        for i in 0..self.foes.list.len() {
            let mut z = self.foes.list[i];
            if z.id != id || !z.alive() {
                continue;
            }
            if self.haunt.lies {
                if self.lies_still(s, world, &z) {
                    z.knock = LYING;
                    self.foes.list[i] = z;
                    return;
                }
                self.haunt.lies = false;
                self.haunt.stirred = self.haunt.wait > 0.0;
                self.haunt.wait = self.haunt.wait.min(0.0);
                z.knock = foe::GET_UP_SECONDS + s.dt;
                self.foes.list[i] = z;
                if self.haunt.stirred {
                    self.event(EventKind::Rises, z.x, z.y, z.z, 0.0);
                }
            }
            if self.haunt.wait > 0.0 && (z.mind == Mind::Chase || z.mind == Mind::Hunt) {
                self.haunt.who = None; // it has noticed the player by itself
                return;
            }
            if self.haunt.wait > 0.0 {
                if creaks {
                    self.event(EventKind::Creak, z.x, z.y, z.z, 0.0);
                }
                return;
            }
            // from then on it does not forget as long as the player stays: there may be doors to break on its way
            if self.haunt.wait < -PATIENCE || (self.haunt.stirred && !self.player.indoors) {
                break;
            }
            if z.mind != Mind::Chase {
                z.mind = Mind::Hunt;
            }
            z.hunt = senses::HUNT_MEMORY;
            if !self.unseen() {
                z.goal_x = self.player.x;
                z.goal_y = self.player.y;
            }
            z.after = 0;
            self.foes.list[i] = z;
            if !self.haunt.stirred {
                self.haunt.stirred = true;
                self.event(EventKind::Stirs, z.x, z.y, z.z, 0.0);
            }
            return;
        }
        self.haunt.who = None;
    }

    // Does the one that plays dead go on lying there?
    fn lies_still(&mut self, s: &Step, world: &World, z: &Zombie) -> bool {
        if self.haunt.wait <= 0.0 || z.mind == Mind::Hunt || z.mind == Mind::Chase {
            return false;
        }
        let (dx, dy) = (z.x - self.player.x, z.y - self.player.y);
        let d = (dx * dx + dy * dy).sqrt();
        let from = [self.player.x, self.player.y, self.player.z + 45.0];
        let near = d < LIES_NEAR && (z.z - self.player.z).abs() < 40.0 && world.sight_blocked(from, [z.x, z.y, z.z + 20.0], &mut self.scratch).is_none();
        if near {
            self.haunt.close += s.dt;
            self.haunt.nearest = self.haunt.nearest.min(d);
        }
        let leaves = self.haunt.close > 0.0 && d > self.haunt.nearest + 25.0;
        !(leaves || self.haunt.close > LIES_STAYS || (near && d < LIES_TOUCH))
    }

    // How uneasy the torch is, 0 to 1: the one in the house is about to come, or a brute is near.
    pub fn unease(&self) -> f64 {
        let mut most = 0.0f64;
        if self.haunt.who.is_some() && self.player.indoors && self.haunt.wait < UNEASY {
            most = if self.haunt.wait > -2.0 { 1.0 } else { 0.0 };
        }
        for z in self.foes.list.iter() {
            if z.kind == foe::BRUTE && z.alive() {
                let d = ((z.x - self.player.x) * (z.x - self.player.x) + (z.y - self.player.y) * (z.y - self.player.y)).sqrt();
                most = most.max((1.0 - d / BRUTE_UNEASY).max(0.0));
            }
        }
        most
    }

    // Looks for a free spot out of sight in the house, any storey, and puts somebody there.
    fn haunt_place(&mut self, s: &Step, world: &World, h: &HouseWalk) -> bool {
        let (px, py, pz) = (self.player.x, self.player.y, self.player.z);
        for _try in 0..TRIES {
            let storey = ((self.haunt.rng.next_f32() * h.storeys as f32) as usize).min(h.storeys - 1);
            let floor = h.floor_z(storey);
            let a = h.a0 + 24.0 + (self.haunt.rng.next_f32() as f64) * (h.a1 - h.a0 - 48.0);
            let f = h.f0 + 24.0 + (self.haunt.rng.next_f32() as f64) * (h.f1 - h.f0 - 48.0);
            let (mut x, mut y) = housewalk::to_world(&h.spec, a, f);
            let near = (x - px) * (x - px) + (y - py) * (y - py) < NEAREST * NEAREST;
            if near && (floor - pz).abs() < 40.0 {
                continue;
            }
            if h.push(&mut x, &mut y, 16.0, floor) || !h.indoors(x, y, floor + 30.0) || (world.stand(x, y, floor) - floor).abs() > 1.0 {
                continue;
            }
            let head = [x, y, floor + 55.0];
            let legs = [x, y, floor + 15.0];
            if world.sight_blocked(s.aim.eye, head, &mut self.scratch).is_none() || world.sight_blocked(s.aim.eye, legs, &mut self.scratch).is_none() {
                continue;
            }
            if world.sight_blocked([px, py, pz + 45.0], head, &mut self.scratch).is_none() {
                continue;
            }
            let yaw = atan2((x - px) as f32, (y - py) as f32) + 3.0; // with its back to the player
            let id = self.foes.spawn(foe::WALKER, x, y, floor, yaw, Mind::Idle, false);
            self.haunt.who = Some(id);
            self.haunt.stirred = false;
            self.haunt.wait = STIRS + STIRS_SPREAD * (self.haunt.rng.next_f32() as f64);
            self.haunt.count += 1;
            self.haunt.lies = self.haunt.rng.next_f32() < self.haunt.chance && (self.haunt.count > 1 || self.haunt.chance >= 1.0);
            self.haunt.close = 0.0;
            self.haunt.nearest = 1.0e9;
            if self.haunt.lies {
                self.haunt.wait += LIES_LONGER;
                let last = self.foes.list.len() - 1;
                if self.foes.list[last].id == id {
                    self.topple(last, x + 20.0, y);
                    self.foes.list[last].knock = LYING;
                }
            }
            return true;
        }
        false
    }
}
