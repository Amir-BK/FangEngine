// Survival wildlife. A home belongs to a terrain chunk, with its own random stream.
// Keep a ring beyond drawing distance so that crossing a chunk border doesn't reset a chase.
use fang::batch::{Batch, MAT_PLAIN};
use fang::math::{atan2, cos, sin, TWO_PI};
use survival::bag::Stack;
use survival::item;
use worldgen::hash::mix;

use survival::senses;
use crate::angles::wrap_angle;
use crate::animal;
use crate::housechange::{self, Raised};
use crate::obstacle::{Obstacle, KIND_BOX, KIND_TRUNK};
use crate::survive::Player;
use crate::survive_loot::Loot;
use crate::world::World;

pub const DEER: u8 = 0;
pub const FOX: u8 = 1;
pub const RABBIT: u8 = 2;
const VIEW: f64 = 1650.0;

#[derive(Clone, Copy)]
pub struct Animal {
    pub kind: u8,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub stride: f32,
    pub idle: f32,
    pub speed: f32,
    pub alarm: f64,
    pub graze: f32, // 1 with its muzzle in the grass, 0 with its head up
    pub stag: bool,
    pub size: f32, // beside a middling one
    home: (f64, f64),
    goal: f32,
    moving: bool,
    timer: f64,
    seed: u32,
}

pub struct Wildlife {
    pub animals: Vec<Animal>,
    on: bool, // whether animals live here; berries and mushrooms grow either way
    visited: Vec<(i32, i32)>,
    forage: Vec<(i32, i32)>,
    scratch: Vec<Obstacle>,
    centre: (f64, f64),
    refresh: f64,
}

fn dist(x: f64, y: f64) -> f64 {
    (x * x + y * y).sqrt()
}

fn unit(seed: u32) -> f32 {
    (seed >> 8) as f32 / 16777216.0
}

// Terrain and paving come from the same mesh the walker uses. Keep a margin around
// obstacles, including the whole footprint of an open house, and reject steep banks.
fn clear(world: &World, x: f64, y: f64, r: f64, scratch: &mut Vec<Obstacle>) -> Option<f64> {
    let cx = (x / 1000.0).floor() as i32;
    let cy = (y / 1000.0).floor() as i32;
    let slot = match world.get(cx, cy) {
        Some(i) => &world.slots[i],
        None => return None,
    };
    let z = world.surface(x, y);
    if z <= world.water(x, y) || world.footing(x, y) > z {
        return None;
    }
    for a in slot.air.iter() {
        if a.pad_distance(x, y) < r {
            return None;
        }
    }
    for d in [-r, r] {
        let h = world.surface(x + d, y);
        let k = world.surface(x, y + d);
        if h <= world.water(x + d, y) || k <= world.water(x, y + d) || (h - z).abs().max((k - z).abs()) > r * 0.34 {
            return None;
        }
    }
    world.obstacles_near(x, y, r, scratch);
    for o in scratch.iter() {
        let mut u = x;
        let mut v = y;
        if o.push_out(&mut u, &mut v, r) {
            return None;
        }
    }
    Some(z)
}

impl Wildlife {
    pub fn new() -> Wildlife {
        Wildlife { animals: Vec::new(), on: true, visited: Vec::new(), forage: Vec::new(), scratch: Vec::new(), centre: (0.0, 0.0), refresh: 0.0 }
    }

    // As a life of the game begins: no animals until they are drawn anew and are good for something (docs/design/survival.md).
    pub fn without_animals() -> Wildlife {
        let mut w = Wildlife::new();
        w.on = false;
        w
    }

    // Animals or none. Nothing that has been laid out or picked changes: a patch is in the ledger, and an animal's place is only its own.
    pub fn set_on(&mut self, on: bool) {
        self.on = on;
        self.animals.clear();
        self.visited.clear();
        self.refresh = 0.0;
    }

    // The animals where a house now rises go beside it: walking, they keep out of walls, and one inside would stay there.
    pub fn make_way(&mut self, world: &mut World, raised: &Raised) {
        const ROUND: f64 = 30.0;
        for i in 0..self.animals.len() {
            let (x, y) = (self.animals[i].x, self.animals[i].y);
            if let Some(h) = raised.over(world, x, y, ROUND) {
                let (bx, by) = housechange::beside(&h, x, y, ROUND);
                let a = &mut self.animals[i];
                a.x = bx;
                a.y = by;
                a.home = (bx, by);
                a.moving = false;
                if world.has((bx / 1000.0).floor() as i32, (by / 1000.0).floor() as i32) {
                    a.z = world.surface(bx, by);
                }
            }
        }
    }

    fn populate(&mut self, world: &World, cx: i32, cy: i32, seed: u32, loot: &mut Loot) {
        let slot = match world.get(cx, cy) {
            Some(i) => &world.slots[i],
            None => return,
        };
        if !slot.detail || slot.stale {
            return;
        }
        self.visited.push((cx, cy));
        let mut trees = 0;
        let mut houses = 0;
        for o in slot.obs.iter() {
            if o.kind == KIND_TRUNK {
                trees += 1;
            } else if o.kind == KIND_BOX {
                houses += 1;
            }
        }
        let key = mix(mix(seed ^ 0x5fac81, cx as u32), cy as u32);
        let wooded = trees >= 4;
        let chance = if houses > 0 { 20 } else if wooded { 55 } else { 38 };
        let mut resident = mix(key, 1) % 100 < chance;
        // The forage ledger outlives the animal ring. Once picked, a patch stays picked for this life.
        let mut patch = houses == 0 && mix(key, 2) % 100 < (if wooded { 30 } else { 11 }) && !self.forage.contains(&(cx, cy));
        let pick = mix(key, 3) % 100;
        let kind = if houses > 0 { if pick < 15 { FOX } else { RABBIT } } else if pick < 23 { FOX } else if pick < (if wooded { 81 } else { 48 }) { DEER } else { RABBIT };
        for n in 0..10u32 {
            if !patch && !resident {
                break;
            }
            // All candidates are inside this chunk, even at its edge beside an unloaded neighbour.
            let x = cx as f64 * 1000.0 + 165.0 + 670.0 * unit(mix(key, 20 + n * 2)) as f64;
            let y = cy as f64 * 1000.0 + 165.0 + 670.0 * unit(mix(key, 21 + n * 2)) as f64;
            let z = match clear(world, x, y, 30.0, &mut self.scratch) {
                Some(v) => v,
                None => continue,
            };
            if resident {
                // (its place is used up also when there are no animals, so that the patch is where it always was)
                if self.on {
                    self.animals.push(Animal::new(kind, x, y, z, key));
                }
                resident = false;
                continue;
            }
            if patch {
                let shade = slot.obs.iter().any(|o| o.kind == KIND_TRUNK && dist(x - o.x, y - o.y) < 230.0);
                let food = if shade { item::MUSHROOMS } else { item::BERRIES };
                let _ = loot.lay(x, y, z, Stack { item: food, count: 1 }, Vec::new());
                self.forage.push((cx, cy));
                patch = false;
            }
        }
    }

    pub fn step(&mut self, world: &World, player: &Player, seed: u32, dt: f64, shot: bool, loot: &mut Loot) {
        let (x, y) = (player.x, player.y);
        let far = dist(self.centre.0 - x, self.centre.1 - y) > 500.0;
        self.centre = (x, y);
        self.refresh -= dt;
        if self.refresh <= 0.0 || far {
            self.refresh = 0.4;
            let cx = (x / 1000.0).floor() as i32;
            let cy = (y / 1000.0).floor() as i32;
            let mut keep = 0;
            for n in 0..self.visited.len() {
                let p = self.visited[n];
                if (p.0 - cx).abs() <= 3 && (p.1 - cy).abs() <= 3 && world.has(p.0, p.1) {
                    self.visited[keep] = p;
                    keep += 1;
                }
            }
            self.visited.truncate(keep);
            keep = 0;
            for n in 0..self.animals.len() {
                let a = self.animals[n];
                let home = ((a.home.0 / 1000.0).floor() as i32, (a.home.1 / 1000.0).floor() as i32);
                if self.visited.contains(&home) {
                    self.animals[keep] = a;
                    keep += 1;
                }
            }
            self.animals.truncate(keep);
            if player.on_foot {
                for j in (cy - 2)..(cy + 3) {
                    for i in (cx - 2)..(cx + 3) {
                        if !self.visited.contains(&(i, j)) {
                            self.populate(world, i, j, seed, loot);
                        }
                    }
                }
            }
        }
        for i in 0..self.animals.len() {
            let mut a = self.animals[i];
            let d = dist(a.x - x, a.y - y);
            if d > VIEW + 470.0 {
                continue;
            }
            let mut range = if a.kind == DEER { 430.0 } else { 260.0 };
            if player.lying {
                range *= senses::SIGHT_LYING / senses::SIGHT;
            } else if player.sneaking {
                range *= 0.44;
            } else if player.sprinting || !player.on_foot {
                range *= 1.65;
            }
            let mut flee = (d < range || shot) && (player.z - a.z).abs() < 350.0;
            let mut goal = atan2((a.y - y) as f32, (a.x - x) as f32);
            let mut chase = false;
            if !flee && a.kind != DEER {
                let mut best = if a.kind == RABBIT { 360.0 } else { 520.0 };
                for other in self.animals.iter() {
                    if (a.kind == RABBIT && other.kind == FOX) || (a.kind == FOX && other.kind == RABBIT) {
                        let dx = other.x - a.x;
                        let dy = other.y - a.y;
                        let gap = dist(dx, dy);
                        if gap < best {
                            best = gap;
                            flee = a.kind == RABBIT;
                            chase = !flee && a.alarm <= 0.0;
                            goal = if flee { atan2(-dy as f32, -dx as f32) } else { atan2(dy as f32, dx as f32) };
                        }
                    }
                }
            }
            a.advance(world, dt, goal, flee, chase, &mut self.scratch);
            self.animals[i] = a;
        }
    }

    pub fn draw(&self, ox: f64, oy: f64, out: &mut Batch) {
        out.mat = MAT_PLAIN;
        for a in self.animals.iter() {
            if dist(a.x - self.centre.0, a.y - self.centre.1) < VIEW {
                animal::draw(out, a, ox, oy);
            }
        }
    }
}

// It goes on by a part of a stride at the speed it has, and this is how far that takes it: for checks.
pub fn goes(a: &mut Animal, strides: f32) -> f32 {
    let far = strides * TWO_PI / animal::pace(a);
    a.x += (cos(a.yaw) * far) as f64;
    a.y += (sin(a.yaw) * far) as f64;
    a.stride = wrap_angle(a.stride + strides * TWO_PI);
    far
}

// These, wherever they are: for pictures.
pub fn draw_all(list: &[Animal], ox: f64, oy: f64, out: &mut Batch) {
    out.mat = MAT_PLAIN;
    for a in list.iter() {
        animal::draw(out, a, ox, oy);
    }
}

impl Animal {
    pub fn new(kind: u8, x: f64, y: f64, z: f64, seed: u32) -> Animal {
        let yaw = unit(seed) * TWO_PI;
        Animal { kind: kind, x: x, y: y, z: z, yaw: yaw, stride: 0.0, idle: yaw, speed: 0.0, alarm: 0.0, graze: 0.0, stag: mix(seed, 5) % 3 == 0, size: 0.95 + 0.1 * unit(mix(seed, 6)), home: (x,y), goal: yaw, moving: false, timer: 1.0 + 3.0 * unit(mix(seed, 4)) as f64, seed: seed }
    }

    fn advance(&mut self, world: &World, dt: f64, goal: f32, flee: bool, chase: bool, scratch: &mut Vec<Obstacle>) {
        self.timer -= dt;
        self.alarm = (self.alarm - dt).max(0.0);
        if flee {
            self.alarm = 2.15;
            self.goal = goal;
        } else if chase {
            self.goal = goal;
        } else if self.alarm <= 0.0 && self.timer <= 0.0 {
            self.seed = mix(self.seed, 37);
            self.moving = !self.moving;
            self.timer = 1.5 + 3.5 * unit(self.seed) as f64;
            self.goal = self.yaw + (unit(mix(self.seed, 1)) - 0.5) * 3.5;
            if dist(self.x - self.home.0, self.y - self.home.1) > 330.0 {
                self.goal = atan2((self.home.1 - self.y) as f32, (self.home.0 - self.x) as f32);
            }
        }
        let run = self.alarm > 0.0 || chase;
        let pace = if self.kind == DEER { 219.0 } else if self.kind == FOX { 149.0 } else { 172.0 };
        let t = dt as f32;
        let target = if run { pace } else if self.moving { pace * 0.15 } else { 0.0 };
        let turn = (if run { 8.0 } else { 2.0 }) * t;
        self.yaw = wrap_angle(self.yaw + wrap_angle(self.goal - self.yaw).max(-turn).min(turn));
        self.speed += (target - self.speed) * (t * 7.0).min(1.0);
        self.idle = wrap_angle(self.idle + t * 1.52);
        // two rests out of three it grazes; its head is up at once when something is there
        let grazes = !run && !self.moving && unit(mix(self.seed, 2)) < 0.67;
        let change = (if grazes { 0.9 } else if run { 5.0 } else { 1.4 }) * t;
        self.graze = (self.graze + if grazes { change } else { -change }).max(0.0).min(1.0);
        if self.speed < 0.5 {
            return;
        }
        let step = self.speed * t;
        let yaw = self.yaw;
        let r = if self.kind == DEER { 21.0 } else if self.kind == FOX { 12.0 } else { 7.0 };
        for bend in [0.0f32, 0.87, -0.87, 1.65, -1.65] {
            let x = self.x + (cos(yaw + bend) * step) as f64;
            let y = self.y + (sin(yaw + bend) * step) as f64;
            if let Some(z) = clear(world, x, y, r, scratch) {
                if (z - self.z).abs() < 2.0 + step as f64 * 0.4 {
                    self.x = x;
                    self.y = y;
                    self.z = z;
                    self.yaw = yaw + bend;
                    self.stride = wrap_angle(self.stride + step * animal::pace(self));
                    return;
                }
            }
        }
        self.goal = yaw + 3.0;
        self.speed = 0.0;
    }
}
