// Survival wildlife ecosystem (docs/design/ecosystem.md).
// A home belongs to a terrain chunk, with its own deterministic random stream.
// Keep a ring beyond drawing distance so that crossing a chunk border doesn't reset a chase.
use fang::batch::{Batch, MAT_PLAIN};
use fang::math::{atan2, cos, sin, TWO_PI};
use survival::bag::Stack;
use survival::fauna;
use survival::item;
use worldgen::biome::{biome_at, SWAMP};
use worldgen::hash::mix;

use crate::angles::wrap_angle;
use crate::animal;
use crate::housechange::{self, Raised};
use crate::obstacle::{Obstacle, KIND_BOX, KIND_TRUNK};
use crate::survive::Player;
use crate::survive_loot::Loot;
use crate::world::World;

pub const DEER: u8 = fauna::DEER;
pub const FOX: u8 = fauna::FOX;
pub const RABBIT: u8 = fauna::RABBIT;
pub const WOLF: u8 = fauna::WOLF;
pub const BOAR: u8 = fauna::BOAR;
pub const CROW: u8 = fauna::CROW;

const VIEW: f64 = 1650.0;
const MAX_ANIMALS: usize = 96; // round one player,
const MOST_IN_ALL: usize = 512; // and round all of them together: on a server each has an equal part of it
const SHOT_SPOOK: f64 = 1800.0;
const CROW_SHOT_SPOOK: f64 = 1600.0;
const CROW_ORBIT_RANGE: f64 = 1200.0;
const CROW_FLUSH_NOISE: f64 = 480.0;
const ZOMBIE_FEAR_RANGE: f64 = 380.0;
const CARCASS_SCAVENGE_RANGE: f64 = 650.0;

#[derive(Clone, Copy)]
pub struct Threat {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub kind: u8,
}

#[derive(Clone, Copy)]
pub struct FireSpot {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

pub struct EcoContext<'a> {
    pub hour: f64,
    pub rain: f64,
    pub shot: bool,
    pub shot_at: [f64; 3],
    pub zombies: &'a [Threat],
    pub zombie_bodies: &'a [[f64; 3]],
    pub fires: &'a [FireSpot],
}

impl<'a> EcoContext<'a> {
    pub fn quiet(shot: bool, shot_at: [f64; 3]) -> EcoContext<'a> {
        EcoContext {
            hour: 10.0,
            rain: 0.0,
            shot: shot,
            shot_at: shot_at,
            zombies: &[],
            zombie_bodies: &[],
            fires: &[],
        }
    }
}

// An animal has got at a player: which (Animal::id) and whom (the number in the list that step_among was given).
#[derive(Clone, Copy)]
pub struct PlayerHit {
    pub at: [f64; 3],
    pub damage: f64,
    pub bleed: bool,
    pub beast: u32,
    pub whom: usize,
}

pub struct EcoEvents {
    pub noises: Vec<([f64; 3], f64)>,
    pub player_hits: Vec<PlayerHit>,
    pub zombie_lures: Vec<([f64; 3], u32)>,
    pub calls: Vec<([f64; 3], u8)>,
}

impl EcoEvents {
    pub fn new() -> EcoEvents {
        EcoEvents { noises: Vec::new(), player_hits: Vec::new(), zombie_lures: Vec::new(), calls: Vec::new() }
    }

    pub fn clear(&mut self) {
        self.noises.clear();
        self.player_hits.clear();
        self.zombie_lures.clear();
        self.calls.clear();
    }
}

#[derive(Clone, Copy)]
pub struct Animal {
    pub id: u32,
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
    pub hp: f64,
    pub dead_age: f64,
    pub dressed: bool,
    pub altitude: f64,
    pub group: u32,
    pub attacking: f64,
    pub feeding: f64,
    pub anger: f64,
    home: (f64, f64),
    home_chunk: (i32, i32),
    goal: f32,
    moving: bool,
    timer: f64,
    seed: u32,
}

#[derive(Clone, Copy)]
struct GroupInfo {
    id: u32,
    cx: f64,
    cy: f64,
    count: u32,
    max_alarm: f64,
    leader_target: Option<(f64, f64)>,
}

#[derive(Clone, Copy)]
struct Snapshot {
    kind: u8,
    x: f64,
    y: f64,
    z: f64,
    hp: f64,
    dressed: bool,
    group: u32,
    alarm: f64,
}

pub struct Wildlife {
    pub animals: Vec<Animal>,
    on: bool, // whether animals live here; berries and mushrooms grow either way
    visited: Vec<(i32, i32)>,
    forage: Vec<(i32, i32)>,
    depleted: Vec<((i32, i32), f64)>,
    scratch: Vec<Obstacle>,
    groups: Vec<GroupInfo>,
    snap: Vec<Snapshot>,
    pending_dmg: Vec<(usize, f64)>,
    centre: (f64, f64), // the first player,
    eyes: Vec<(f64, f64)>, // and all of them, as of the last step
    room: usize, // so many animals there may be while those round one player are laid out
    refresh: f64,
    next_id: u32,
    next_group: u32,
}

fn dist(x: f64, y: f64) -> f64 {
    (x * x + y * y).sqrt()
}

fn chunk_at(p: (f64, f64)) -> (i32, i32) {
    ((p.0 / 1000.0).floor() as i32, (p.1 / 1000.0).floor() as i32)
}

// How many chunks there are from a place to a chunk, along the axis on which it is more.
fn rings(p: (f64, f64), c: (i32, i32)) -> i32 {
    let at = chunk_at(p);
    (c.0 - at.0).abs().max((c.1 - at.1).abs())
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
        Wildlife {
            animals: Vec::new(),
            on: true,
            visited: Vec::new(),
            forage: Vec::new(),
            depleted: Vec::new(),
            scratch: Vec::new(),
            groups: Vec::new(),
            snap: Vec::new(),
            pending_dmg: Vec::new(),
            centre: (0.0, 0.0),
            eyes: Vec::new(),
            room: MAX_ANIMALS,
            refresh: 0.0,
            next_id: 1,
            next_group: 1,
        }
    }

    // Without animals: berries and mushrooms still grow in the exact same places.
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

    pub fn is_on(&self) -> bool {
        self.on
    }

    pub fn mark_depleted(&mut self, chunk: (i32, i32), kind: u8) {
        let dur = fauna::depletes_for(kind);
        for d in self.depleted.iter_mut() {
            if d.0 == chunk {
                if dur > d.1 {
                    d.1 = dur;
                }
                return;
            }
        }
        self.depleted.push((chunk, dur));
    }

    fn is_depleted(&self, cx: i32, cy: i32) -> bool {
        self.depleted.iter().any(|d| d.0 == (cx, cy))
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

    // Spawns a deterministic group of animals at `(x, y)` for scenes and checks, skipping underwater points.
    pub fn spawn_here(&mut self, world: &World, kind: u8, x: f64, y: f64, count: u32, stag: bool, dead: bool) -> u32 {
        if kind as usize >= fauna::COUNT {
            return 0;
        }
        let n = count.min(12);
        let gid = self.next_group;
        self.next_group = self.next_group.wrapping_add(1).max(1);
        let cx = (x / 1000.0).floor() as i32;
        let cy = (y / 1000.0).floor() as i32;
        let mut spawned = 0u32;
        for k in 0..n {
            if self.animals.len() >= MAX_ANIMALS {
                break;
            }
            let (tx, ty) = if k == 0 {
                (x, y)
            } else {
                let ang = ((k as f32) / (n as f32)) * TWO_PI + unit(mix(gid, k * 7 + 3)) * 0.5;
                let off = 45.0 + 50.0 * unit(mix(gid, k * 11 + 5)) as f64;
                (x + (cos(ang) as f64) * off, y + (sin(ang) as f64) * off)
            };
            let tz = world.surface(tx, ty);
            if tz <= world.water(tx, ty) {
                continue;
            }
            let mut a = Animal::new(kind, tx, ty, tz, mix(gid.wrapping_mul(131), k + 1));
            a.id = self.next_id;
            self.next_id = self.next_id.wrapping_add(1).max(1);
            a.group = gid;
            a.home = (x, y);
            a.home_chunk = (cx, cy);
            if kind == DEER {
                a.stag = stag && k == 0;
            } else {
                a.stag = false;
            }
            if kind == CROW {
                a.altitude = if dead { 180.0 + (k as f64) * 28.0 } else { 40.0 + (k as f64) * 28.0 };
            }
            if dead {
                a.hp = 0.0;
            }
            self.animals.push(a);
            spawned += 1;
        }
        spawned
    }

    fn spawn_group(&mut self, world: &World, cx: i32, cy: i32, kind: u8, count: u32, ax: f64, ay: f64, az: f64, key: u32) {
        let gid = self.next_group;
        self.next_group = self.next_group.wrapping_add(1).max(1);
        let r = fauna::def(kind).radius.max(10.0);
        let mut spawned = 0u32;
        for m in 0..(count * 3) {
            if spawned >= count || self.animals.len() >= self.room {
                break;
            }
            let (mx, my, mz) = if spawned == 0 {
                (ax, ay, az)
            } else {
                let s = mix(key, 100 + m * 2);
                let ang = unit(s) * TWO_PI;
                let off = 42.0 + 115.0 * unit(mix(key, 101 + m * 2)) as f64;
                let tx = ax + (cos(ang) as f64) * off;
                let ty = ay + (sin(ang) as f64) * off;
                match clear(world, tx, ty, r, &mut self.scratch) {
                    Some(v) => (tx, ty, v),
                    None => continue,
                }
            };
            let mut a = Animal::new(kind, mx, my, mz, mix(key, 200 + m));
            a.id = self.next_id;
            self.next_id = self.next_id.wrapping_add(1).max(1);
            a.group = gid;
            a.home = (ax, ay);
            a.home_chunk = (cx, cy);
            if kind == DEER {
                // First member of a herd is a stag ~50% of the time; rest are hinds.
                a.stag = spawned == 0 && (mix(key, 5) % 2 == 0);
            } else {
                a.stag = false;
            }
            if kind == CROW {
                // Half of flocks start perched, half circling low.
                a.altitude = if mix(key, 8) % 2 == 0 { 0.0 } else { 150.0 + 90.0 * unit(mix(key, 9 + m)) as f64 };
            }
            self.animals.push(a);
            spawned += 1;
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
        let deep_woods = trees >= 5;
        let elev = world.surface(cx as f64 * 1000.0 + 500.0, cy as f64 * 1000.0 + 500.0);
        let upland = elev > 1200.0;
        let biome = biome_at(&world.seed, cx as f64 * 1000.0 + 500.0, cy as f64 * 1000.0 + 500.0);
        let swamp = biome == SWAMP;

        let chance = if houses > 0 { 20 } else if wooded { 55 } else { 38 };
        let mut resident = mix(key, 1) % 100 < chance && !self.is_depleted(cx, cy);
        // The forage ledger outlives the animal ring. Once picked, a patch stays picked for this life.
        // Uses the exact same mix(key, 2) roll and candidate slots as before so forage is identical with animals on/off.
        let mut patch = houses == 0 && mix(key, 2) % 100 < (if wooded { 30 } else { 11 }) && !self.forage.contains(&(cx, cy));
        let pick = mix(key, 3) % 100;
        let (kind, count): (u8, u32) = if houses > 0 {
            // Built-up town chunks NEVER spawn wolves or boars.
            if pick < 15 {
                (FOX, 1)
            } else if pick < 32 {
                (CROW, 3 + (mix(key, 7) % 2))
            } else {
                (RABBIT, 2 + (mix(key, 7) % 2))
            }
        } else if swamp {
            if pick < 34 {
                (BOAR, 1 + (mix(key, 7) % 3))
            } else if pick < 52 {
                (FOX, 1)
            } else if pick < 72 {
                (CROW, 3 + (mix(key, 7) % 3))
            } else if pick < 88 {
                (DEER, 2)
            } else {
                (RABBIT, 2)
            }
        } else if deep_woods || upland {
            if pick < 16 {
                (WOLF, 2 + (mix(key, 7) % 2))
            } else if pick < 30 {
                (BOAR, 1 + (mix(key, 7) % 2))
            } else if pick < 42 {
                (FOX, 1 + (mix(key, 7) % 2))
            } else if pick < 70 {
                (DEER, 2 + (mix(key, 7) % 3))
            } else if pick < 84 {
                (RABBIT, 2 + (mix(key, 7) % 2))
            } else {
                (CROW, 3 + (mix(key, 7) % 2))
            }
        } else {
            // Open meadow
            if pick < 18 {
                (FOX, 1)
            } else if pick < 48 {
                (DEER, 2 + (mix(key, 7) % 2))
            } else if pick < 82 {
                (RABBIT, 2 + (mix(key, 7) % 2))
            } else {
                (CROW, 3)
            }
        };

        // Keep the slot consumption identical whether animals are on or off, so forage lands in the same spot.
        let want_resident_slot = mix(key, 1) % 100 < chance;
        let mut resident_slot_left = want_resident_slot;
        for n in 0..10u32 {
            if !patch && !resident_slot_left {
                break;
            }
            // All candidates are inside this chunk, even at its edge beside an unloaded neighbour.
            let x = cx as f64 * 1000.0 + 165.0 + 670.0 * unit(mix(key, 20 + n * 2)) as f64;
            let y = cy as f64 * 1000.0 + 165.0 + 670.0 * unit(mix(key, 21 + n * 2)) as f64;
            let z = match clear(world, x, y, 30.0, &mut self.scratch) {
                Some(v) => v,
                None => continue,
            };
            if resident_slot_left {
                if self.on && resident && self.animals.len() < self.room {
                    self.spawn_group(world, cx, cy, kind, count, x, y, z, key);
                }
                resident = false;
                resident_slot_left = false;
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

    // Backwards-compatible wrapper for callers without full ecosystem context.
    pub fn step(&mut self, world: &World, player: &Player, seed: u32, dt: f64, shot: bool, loot: &mut Loot) {
        let ctx = EcoContext::quiet(shot, [player.x, player.y, player.z]);
        let mut ev = EcoEvents::new();
        self.step_eco(world, player, seed, dt, &ctx, loot, &mut ev);
    }

    pub fn step_eco(&mut self, world: &World, player: &Player, seed: u32, dt: f64, ctx: &EcoContext, loot: &mut Loot, out: &mut EcoEvents) {
        self.step_among(world, &[*player], seed, dt, ctx, loot, out);
    }

    // The same among several players, as on a server: animals live round every one of them, and each minds the player who is nearest to it.
    pub fn step_among(&mut self, world: &World, players: &[Player], seed: u32, dt: f64, ctx: &EcoContext, loot: &mut Loot, out: &mut EcoEvents) {
        if players.is_empty() {
            return;
        }
        let far = self.eyes.len() != players.len() || self.eyes.iter().zip(players.iter()).any(|(e, p)| dist(e.0 - p.x, e.1 - p.y) > 500.0);
        self.eyes.clear();
        for p in players.iter() {
            self.eyes.push((p.x, p.y));
        }
        self.centre = self.eyes[0];

        // Age depletion timers.
        if !self.depleted.is_empty() {
            let mut keep = 0;
            for i in 0..self.depleted.len() {
                let left = self.depleted[i].1 - dt;
                if left > 0.0 {
                    self.depleted[keep] = (self.depleted[i].0, left);
                    keep += 1;
                }
            }
            self.depleted.truncate(keep);
        }

        self.refresh -= dt;
        if self.refresh <= 0.0 || far {
            self.refresh = 0.4;
            let mut keep = 0;
            for n in 0..self.visited.len() {
                let p = self.visited[n];
                if self.eyes.iter().any(|e| rings(*e, p) <= 3) && world.has(p.0, p.1) {
                    self.visited[keep] = p;
                    keep += 1;
                }
            }
            self.visited.truncate(keep);
            keep = 0;
            for n in 0..self.animals.len() {
                let a = self.animals[n];
                let home = a.home_chunk;
                if self.visited.contains(&home) || self.eyes.iter().any(|e| dist(a.x - e.0, a.y - e.1) < VIEW + 200.0) {
                    self.animals[keep] = a;
                    keep += 1;
                }
            }
            self.animals.truncate(keep);
            // (who is alone has room for all of them; of several nobody takes the animals of those who are looked after later)
            let part = MAX_ANIMALS.min(MOST_IN_ALL / players.len());
            for n in 0..players.len() {
                if !players[n].on_foot {
                    continue;
                }
                let e = self.eyes[n];
                let round = self.animals.iter().filter(|a| rings(e, a.home_chunk) <= 3 || dist(a.x - e.0, a.y - e.1) < VIEW + 200.0).count();
                self.room = self.animals.len() + part.saturating_sub(round);
                let (cx, cy) = chunk_at(e);
                for j in (cy - 2)..(cy + 3) {
                    for i in (cx - 2)..(cx + 3) {
                        if !self.visited.contains(&(i, j)) {
                            self.populate(world, i, j, seed, loot);
                        }
                    }
                }
            }
        }

        // Age carcasses and drop decayed/dressed bodies.
        let mut keep = 0;
        for i in 0..self.animals.len() {
            let mut a = self.animals[i];
            if !a.alive() {
                a.dead_age += dt;
                a.speed = 0.0;
                a.alarm = 0.0;
                a.anger = 0.0;
                let max_life = if a.dressed { 30.0 } else { fauna::def(a.kind).carcass_life };
                if a.dead_age >= max_life {
                    continue;
                }
            }
            self.animals[keep] = a;
            keep += 1;
        }
        self.animals.truncate(keep);

        // Build per-step snapshots and group centroids without allocating in inner loops.
        self.snap.clear();
        self.groups.clear();
        self.pending_dmg.clear();
        for a in self.animals.iter() {
            self.snap.push(Snapshot {
                kind: a.kind,
                x: a.x,
                y: a.y,
                z: a.z,
                hp: a.hp,
                dressed: a.dressed,
                group: a.group,
                alarm: a.alarm,
            });
            if a.group != 0 && a.hp > 0.0 {
                if let Some(g) = self.groups.iter_mut().find(|g| g.id == a.group) {
                    g.cx += a.x;
                    g.cy += a.y;
                    g.count += 1;
                    if a.alarm > g.max_alarm {
                        g.max_alarm = a.alarm;
                    }
                } else {
                    self.groups.push(GroupInfo { id: a.group, cx: a.x, cy: a.y, count: 1, max_alarm: a.alarm, leader_target: None });
                }
            }
        }
        for g in self.groups.iter_mut() {
            if g.count > 0 {
                g.cx /= g.count as f64;
                g.cy /= g.count as f64;
            }
        }

        let night = ctx.hour >= 18.0 || ctx.hour < 6.0;
        let heavy_rain = ctx.rain > 0.5;
        let n = self.animals.len();
        for i in 0..n {
            let mut a = self.animals[i];
            if !a.alive() {
                continue;
            }
            // (the nearest of those whom it can get at; if there is none, the nearest)
            let mut whom = 0;
            let (mut d, mut nearest) = (1.0e18, 1.0e18f64);
            for (k, p) in players.iter().enumerate() {
                let e = dist(a.x - p.x, a.y - p.y);
                nearest = nearest.min(e);
                let first = p.in_reach && !players[whom].in_reach;
                if k == 0 || first || (e < d && p.in_reach == players[whom].in_reach) {
                    whom = k;
                    d = e;
                }
            }
            if nearest > VIEW + 470.0 {
                continue;
            }
            let player = &players[whom];
            let (x, y) = (player.x, player.y);

            a.attacking = (a.attacking - dt).max(0.0);
            a.feeding = (a.feeding - dt).max(0.0);
            a.anger = (a.anger - dt).max(0.0);

            if a.kind == CROW {
                self.step_crow(&mut a, world, player, dt, ctx, out);
                self.animals[i] = a;
                continue;
            }

            let def = fauna::def(a.kind);
            let act = fauna::activity(a.kind, ctx.hour, ctx.rain);
            let shot_d = dist(a.x - ctx.shot_at[0], a.y - ctx.shot_at[1]);
            let heard_shot = ctx.shot && shot_d < SHOT_SPOOK;

            let mut flee = false;
            let mut chase = false;
            let mut goal = atan2((a.y - y) as f32, (a.x - x) as f32);
            let mut emit_alarm = false;

            // 1. Gunfire spooks all non-dead animals within SHOT_SPOOK.
            if heard_shot {
                flee = true;
                goal = atan2((a.y - ctx.shot_at[1]) as f32, (a.x - ctx.shot_at[0]) as f32);
                emit_alarm = a.alarm <= 0.1 && (a.kind == DEER || a.kind == WOLF);
            }

            // 2. Lit campfires repel wildlife.
            if !flee && !ctx.fires.is_empty() {
                let fire_r = fauna::campfire_fear_range(a.kind);
                for f in ctx.fires.iter() {
                    let fd = dist(a.x - f.x, a.y - f.y);
                    if fd < fire_r && (a.z - f.z).abs() < 200.0 {
                        flee = true;
                        goal = atan2((a.y - f.y) as f32, (a.x - f.x) as f32);
                        break;
                    }
                }
            }

            // 3. Zombies scare prey and keep predators wary.
            if !flee && !ctx.zombies.is_empty() {
                let mut best_zd = ZOMBIE_FEAR_RANGE;
                for z in ctx.zombies.iter() {
                    if (z.z - a.z).abs() > 140.0 {
                        continue;
                    }
                    let zd = dist(a.x - z.x, a.y - z.y);
                    if zd < best_zd {
                        best_zd = zd;
                        flee = true;
                        goal = atan2((a.y - z.y) as f32, (a.x - z.x) as f32);
                    }
                }
            }

            // 4. Shared herd/warren alarm stampede.
            let group_info = if a.group != 0 {
                self.groups.iter().copied().find(|g| g.id == a.group)
            } else {
                None
            };
            if !flee && (a.kind == DEER || a.kind == RABBIT) {
                if let Some(g) = group_info {
                    if g.max_alarm > 0.5 && dist(a.x - g.cx, a.y - g.cy) < 450.0 {
                        flee = true;
                        goal = atan2((a.y - g.cy) as f32, (a.x - g.cx) as f32);
                        if d < 700.0 {
                            goal = atan2((a.y - y) as f32, (a.x - x) as f32);
                        }
                    }
                }
            }

            // 5. Player detection, wolf stalking, and boar charging.
            if !flee && player.in_reach {
                let p_range = fauna::flee_range(a.kind, player.sneaking, player.lying, player.sprinting, player.on_foot, ctx.rain);
                let same_level = (player.z - a.z).abs() < 350.0;
                if a.kind == WOLF {
                    let alone_hurt = a.hp < def.hp * 0.35 && group_info.map_or(true, |g| g.count <= 1);
                    if alone_hurt && d < 420.0 && same_level {
                        flee = true;
                        goal = atan2((a.y - y) as f32, (a.x - x) as f32);
                    } else if same_level && (d < 220.0 || (night && d < 540.0) || (a.anger > 0.0 && d < 560.0)) {
                        chase = true;
                        goal = atan2((y - a.y) as f32, (x - a.x) as f32);
                        if a.anger <= 0.0 {
                            a.anger = 6.0;
                            out.noises.push(([a.x, a.y, a.z], 720.0));
                            out.calls.push(([a.x, a.y, a.z], WOLF));
                        }
                        if d <= def.attack_range && a.attacking <= 0.0 {
                            out.player_hits.push(PlayerHit { at: [a.x, a.y, a.z], damage: def.damage, bleed: (unit(mix(a.seed, 71)) as f64) < def.bleed, beast: a.id, whom: whom });
                            a.attacking = def.attack_cooldown;
                        }
                    }
                } else if a.kind == BOAR {
                    let provoke = same_level && ((!player.sneaking && d < 160.0) || a.anger > 0.0 && d < 480.0);
                    if provoke {
                        chase = true;
                        goal = atan2((y - a.y) as f32, (x - a.x) as f32);
                        if a.anger <= 0.0 {
                            a.anger = 6.0;
                            out.noises.push(([a.x, a.y, a.z], 520.0));
                            out.calls.push(([a.x, a.y, a.z], BOAR));
                        }
                        if d <= def.attack_range && a.attacking <= 0.0 {
                            out.player_hits.push(PlayerHit { at: [a.x, a.y, a.z], damage: def.damage, bleed: (unit(mix(a.seed, 73)) as f64) < def.bleed, beast: a.id, whom: whom });
                            a.attacking = def.attack_cooldown;
                        }
                    } else if d < p_range && same_level {
                        flee = true;
                        goal = atan2((a.y - y) as f32, (a.x - x) as f32);
                    }
                } else if d < p_range && same_level {
                    flee = true;
                    goal = atan2((a.y - y) as f32, (a.x - x) as f32);
                    emit_alarm = a.alarm <= 0.1 && a.kind == DEER;
                }
            }

            // 6. Predator <-> Prey & fear interactions + scavenging carcasses.
            if !flee && !chase {
                // Flee from feared predators.
                let fear_r = if a.kind == RABBIT { 360.0 } else { 420.0 };
                let mut best_fear = fear_r;
                for other in self.snap.iter() {
                    if other.hp <= 0.0 || !fauna::fears(a.kind, other.kind) {
                        continue;
                    }
                    let gap = dist(other.x - a.x, other.y - a.y);
                    if gap < best_fear {
                        best_fear = gap;
                        flee = true;
                        goal = atan2((a.y - other.y) as f32, (a.x - other.x) as f32);
                    }
                }
            }

            if !flee && !chase && a.feeding <= 0.0 && (a.kind == FOX || a.kind == WOLF) {
                let hunt_r = if a.kind == WOLF { 700.0 } else { 520.0 };
                let mut best_prey: Option<(usize, f64)> = None;
                for (j, other) in self.snap.iter().enumerate() {
                    if j == i || other.hp <= 0.0 || !fauna::can_hunt(a.kind, other.kind) {
                        continue;
                    }
                    let gap = dist(other.x - a.x, other.y - a.y);
                    if gap < hunt_r && best_prey.map_or(true, |b| gap < b.1) {
                        best_prey = Some((j, gap));
                    }
                }
                if let Some((j, gap)) = best_prey {
                    let target = self.snap[j];
                    chase = a.alarm <= 0.0;
                    goal = atan2((target.y - a.y) as f32, (target.x - a.x) as f32);
                    if a.kind == WOLF && a.group != 0 {
                        if let Some(g) = self.groups.iter_mut().find(|g| g.id == a.group) {
                            g.leader_target = Some((target.x, target.y));
                        }
                    }
                    if gap <= def.attack_range && a.attacking <= 0.0 {
                        self.pending_dmg.push((j, def.damage));
                        a.attacking = def.attack_cooldown;
                        if target.hp - def.damage <= 0.0 {
                            a.feeding = if a.kind == WOLF { 12.0 } else { 8.0 };
                            out.calls.push(([a.x, a.y, a.z], a.kind));
                        }
                    }
                } else {
                    // Scavenge nearby undressed carcasses.
                    let mut best_carc: Option<(f64, f64, f64)> = None;
                    for other in self.snap.iter() {
                        if other.hp > 0.0 || other.dressed || other.kind == CROW {
                            continue;
                        }
                        let gap = dist(other.x - a.x, other.y - a.y);
                        if gap < CARCASS_SCAVENGE_RANGE && best_carc.map_or(true, |b| gap < b.2) {
                            best_carc = Some((other.x, other.y, gap));
                        }
                    }
                    if let Some((cx, cy, gap)) = best_carc {
                        if gap > 30.0 {
                            a.moving = true;
                            goal = atan2((cy - a.y) as f32, (cx - a.x) as f32);
                        } else {
                            a.moving = false;
                            a.feeding = 4.0;
                            a.graze = (a.graze + dt as f32 * 2.0).min(1.0);
                        }
                    }
                }
            }

            // 7. Herd/pack cohesion for calm animals.
            let mut steer_home = false;
            if !flee && !chase && a.feeding <= 0.0 {
                if let Some(g) = group_info {
                    if g.count > 1 && dist(a.x - g.cx, a.y - g.cy) > 220.0 {
                        goal = atan2((g.cy - a.y) as f32, (g.cx - a.x) as f32);
                        steer_home = true;
                    }
                }
                // In heavy rain deer and rabbits hug cover near home.
                if heavy_rain && (a.kind == DEER || a.kind == RABBIT) && dist(a.x - a.home.0, a.y - a.home.1) > 120.0 {
                    goal = atan2((a.home.1 - a.y) as f32, (a.home.0 - a.x) as f32);
                    steer_home = true;
                }
            }

            if emit_alarm {
                let radius = if a.kind == WOLF { 720.0 } else { 420.0 };
                out.noises.push(([a.x, a.y, a.z], radius));
                out.calls.push(([a.x, a.y, a.z], a.kind));
            }

            // Feeding keeps predators crouched over the carcass briefly.
            let force_graze = a.feeding > 0.0 && !flee;
            if force_graze {
                a.moving = false;
            }
            if steer_home {
                a.moving = true;
            }

            a.advance_eco(world, dt, goal, flee, chase, act, force_graze, &mut self.scratch);
            if a.speed > def.run * 0.4 && d < 500.0 {
                out.zombie_lures.push(([a.x, a.y, a.z], a.id));
            }
            self.animals[i] = a;
        }

        // Apply predation damage collected during this step.
        for k in 0..self.pending_dmg.len() {
            let (idx, dmg) = self.pending_dmg[k];
            if idx < self.animals.len() && self.animals[idx].alive() {
                let killed = self.animals[idx].hurt(dmg);
                if killed {
                    let chunk = self.animals[idx].home_chunk;
                    let kind = self.animals[idx].kind;
                    self.mark_depleted(chunk, kind);
                }
            }
        }
        self.pending_dmg.clear();
    }

    fn step_crow(&self, a: &mut Animal, world: &World, player: &Player, dt: f64, ctx: &EcoContext, out: &mut EcoEvents) {
        let def = fauna::def(CROW);
        let d_player = dist(a.x - player.x, a.y - player.y);
        let shot_d = dist(a.x - ctx.shot_at[0], a.y - ctx.shot_at[1]);
        let perched = a.altitude < 10.0;

        let mut startled = ctx.shot && shot_d < CROW_SHOT_SPOOK;
        if perched && !startled {
            if player.in_reach && player.sprinting && d_player < 340.0 {
                startled = true;
            }
            if !startled {
                for other in self.snap.iter() {
                    if other.hp > 0.0 && other.kind == WOLF && dist(other.x - a.x, other.y - a.y) < 260.0 {
                        startled = true;
                        break;
                    }
                }
            }
            if !startled {
                for z in ctx.zombies.iter() {
                    if dist(z.x - a.x, z.y - a.y) < 220.0 {
                        startled = true;
                        break;
                    }
                }
            }
        }

        if startled {
            let was_calm = a.alarm <= 0.5;
            a.alarm = 4.5;
            a.goal = atan2((a.y - player.y) as f32, (a.x - player.x) as f32);
            if ctx.shot && shot_d < CROW_SHOT_SPOOK {
                a.goal = atan2((a.y - ctx.shot_at[1]) as f32, (a.x - ctx.shot_at[0]) as f32);
            }
            if was_calm {
                out.noises.push(([a.x, a.y, a.z], CROW_FLUSH_NOISE));
                out.calls.push(([a.x, a.y, a.z], CROW));
            }
        }

        a.alarm = (a.alarm - dt).max(0.0);
        a.timer -= dt;
        a.idle = wrap_angle(a.idle + dt as f32 * 1.8);

        // Find nearest undressed carcass or zombie body to circle overhead.
        let mut orbit_target: Option<(f64, f64)> = None;
        let mut best_d = CROW_ORBIT_RANGE;
        for other in self.snap.iter() {
            if other.hp <= 0.0 && !other.dressed && other.kind != CROW {
                let gap = dist(other.x - a.x, other.y - a.y);
                if gap < best_d {
                    best_d = gap;
                    orbit_target = Some((other.x, other.y));
                }
            }
        }
        for zb in ctx.zombie_bodies.iter() {
            let gap = dist(zb[0] - a.x, zb[1] - a.y);
            if gap < best_d {
                best_d = gap;
                orbit_target = Some((zb[0], zb[1]));
            }
        }

        let t = dt as f32;
        if a.alarm > 0.0 {
            let target_alt = 240.0;
            a.altitude += (target_alt - a.altitude) * (dt * 2.2).min(1.0);
            a.speed = def.run;
            a.yaw = wrap_angle(a.yaw + wrap_angle(a.goal - a.yaw).max(-4.0 * t).min(4.0 * t));
            a.graze = 0.0;
            a.x += (cos(a.yaw) * a.speed * t) as f64;
            a.y += (sin(a.yaw) * a.speed * t) as f64;
            a.stride = wrap_angle(a.stride + t * 14.0);
        } else if let Some((tx, ty)) = orbit_target {
            let want_alt = 180.0 + ((a.id % 5) as f64) * 32.0;
            a.altitude += (want_alt - a.altitude) * (dt * 1.4).min(1.0);
            let orbit_r = 160.0 + ((a.id % 4) as f64) * 35.0;
            let dir = atan2((a.y - ty) as f32, (a.x - tx) as f32);
            let side = if a.id & 1 == 0 { 1.0 } else { -1.0 };
            let radial = ((best_d - orbit_r) / 140.0).max(-0.8).min(0.8) as f32;
            a.goal = dir + side * 1.5707963 - side * radial;
            a.yaw = wrap_angle(a.yaw + wrap_angle(a.goal - a.yaw).max(-2.6 * t).min(2.6 * t));
            a.speed = def.run * 0.7;
            a.graze = 0.0;
            a.x += (cos(a.yaw) * a.speed * t) as f64;
            a.y += (sin(a.yaw) * a.speed * t) as f64;
            a.stride = wrap_angle(a.stride + t * 9.0);
        } else if a.altitude > 10.0 {
            // Calm airborne orbit around home.
            let dx = a.x - a.home.0;
            let dy = a.y - a.home.1;
            let hd = dist(dx, dy);
            let dir = atan2(dy as f32, dx as f32);
            let side = if a.id & 1 == 0 { 1.0 } else { -1.0 };
            let radial = ((hd - 240.0) / 180.0).max(-0.8).min(0.8) as f32;
            a.goal = dir + side * 1.5707963 - side * radial;
            a.yaw = wrap_angle(a.yaw + wrap_angle(a.goal - a.yaw).max(-2.0 * t).min(2.0 * t));
            a.speed = def.run * 0.6;
            a.graze = 0.0;
            a.x += (cos(a.yaw) * a.speed * t) as f64;
            a.y += (sin(a.yaw) * a.speed * t) as f64;
            a.stride = wrap_angle(a.stride + t * 8.0);
        } else {
            // Perched/foraging crow on ground.
            if a.timer <= 0.0 {
                a.seed = mix(a.seed, 53);
                a.moving = !a.moving;
                a.timer = 1.4 + 2.8 * unit(a.seed) as f64;
                a.goal = a.yaw + (unit(mix(a.seed, 1)) - 0.5) * 3.0;
                if dist(a.x - a.home.0, a.y - a.home.1) > 220.0 {
                    a.goal = atan2((a.home.1 - a.y) as f32, (a.home.0 - a.x) as f32);
                }
            }
            let target = if a.moving { def.walk } else { 0.0 };
            a.speed += (target - a.speed) * (t * 6.0).min(1.0);
            a.yaw = wrap_angle(a.yaw + wrap_angle(a.goal - a.yaw).max(-2.2 * t).min(2.2 * t));
            let peck = !a.moving && unit(mix(a.seed, 2)) < 0.7;
            a.graze = (a.graze + (if peck { 1.6 } else { -2.2 }) * t).max(0.0).min(1.0);
            if a.speed > 1.0 {
                let nx = a.x + (cos(a.yaw) * a.speed * t) as f64;
                let ny = a.y + (sin(a.yaw) * a.speed * t) as f64;
                if world.has((nx / 1000.0).floor() as i32, (ny / 1000.0).floor() as i32) {
                    let nz = world.surface(nx, ny);
                    if nz > world.water(nx, ny) {
                        a.x = nx;
                        a.y = ny;
                        a.z = nz;
                    }
                }
                a.stride = wrap_angle(a.stride + t * 10.0);
            }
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

    // First living animal struck by ray `from + t * dir` (unit dir) within `reach`: (index, t, headshot).
    pub fn ray_hit(&self, from: [f64; 3], dir: [f64; 3], reach: f64) -> Option<(usize, f64, bool)> {
        let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        if len < 1.0e-9 {
            return None;
        }
        let d = [dir[0] / len, dir[1] / len, dir[2] / len];
        let flat = d[0] * d[0] + d[1] * d[1];
        let mut best: Option<(usize, f64, bool)> = None;
        let mut near = reach;
        for (i, a) in self.animals.iter().enumerate() {
            if !a.alive() {
                continue;
            }
            let def = fauna::def(a.kind);
            let r = def.radius * 1.15;
            let h = def.height * 1.15;
            let base = a.z + a.altitude;
            if flat < 1.0e-9 {
                continue;
            }
            let ox = from[0] - a.x;
            let oy = from[1] - a.y;
            let t_mid = -(ox * d[0] + oy * d[1]) / flat;
            if t_mid < -r || t_mid > near + r {
                continue;
            }
            let px = ox + d[0] * t_mid;
            let py = oy + d[1] * t_mid;
            let off2 = px * px + py * py;
            if off2 > r * r {
                continue;
            }
            let half = (r * r - off2).sqrt() / flat.sqrt();
            let t_hit = (t_mid - half).max(0.0);
            if t_hit > near {
                continue;
            }
            let z_hit = from[2] + d[2] * t_hit;
            if z_hit < base - 2.0 || z_hit > base + h {
                continue;
            }
            let head = def.height >= 20.0 && z_hit >= base + h * 0.7;
            near = t_hit;
            best = Some((i, t_hit, head));
        }
        best
    }

    // Nearest living non-crow animal inside weapon `w`'s melee arc.
    pub fn melee_hit(&self, px: f64, py: f64, pz: f64, fx: f64, fy: f64, w: u8) -> Option<(usize, f64)> {
        let mut best: Option<(usize, f64)> = None;
        let mut near = 1.0e9;
        for (i, a) in self.animals.iter().enumerate() {
            if !a.alive() || a.kind == CROW || (a.z - pz).abs() >= 40.0 {
                continue;
            }
            let dx = a.x - px;
            let dy = a.y - py;
            let d2 = dx * dx + dy * dy;
            if d2 < near && survival::weapon::blow_reaches(w, dx, dy, fx, fy) {
                near = d2;
                best = Some((i, d2));
            }
        }
        best
    }

    // Nearest undressed non-crow carcass within reach in front of the player.
    pub fn carcass_near(&self, px: f64, py: f64, pz: f64, fx: f64, fy: f64) -> Option<usize> {
        let mut best: Option<(f64, usize)> = None;
        for (i, a) in self.animals.iter().enumerate() {
            if a.alive() || a.dressed || a.kind == CROW || (a.z - pz).abs() > 45.0 {
                continue;
            }
            let dx = a.x - px;
            let dy = a.y - py;
            let d = (dx * dx + dy * dy).sqrt();
            if d > 110.0 {
                continue;
            }
            let dot = if d > 1.0 { (dx * fx + dy * fy) / d } else { 1.0 };
            if dot < 0.25 && d > 42.0 {
                continue;
            }
            let score = d - dot * 25.0;
            if best.map_or(true, |b| score < b.0) {
                best = Some((score, i));
            }
        }
        best.map(|b| b.1)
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
        let def = fauna::def(kind);
        Animal {
            id: 0,
            kind: kind,
            x: x,
            y: y,
            z: z,
            yaw: yaw,
            stride: 0.0,
            idle: yaw,
            speed: 0.0,
            alarm: 0.0,
            graze: 0.0,
            stag: kind == DEER && mix(seed, 5) % 3 == 0,
            size: 0.95 + 0.1 * unit(mix(seed, 6)),
            hp: def.hp,
            dead_age: 0.0,
            dressed: false,
            altitude: 0.0,
            group: 0,
            attacking: 0.0,
            feeding: 0.0,
            anger: 0.0,
            home: (x, y),
            home_chunk: ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32),
            goal: yaw,
            moving: false,
            timer: 1.0 + 3.0 * unit(mix(seed, 4)) as f64,
            seed: seed,
        }
    }

    pub fn alive(&self) -> bool {
        self.hp > 0.0
    }

    // Reduces hp, clamps at 0.0, sets alarm/anger when wounded, returns true on lethal blow.
    pub fn hurt(&mut self, dmg: f64) -> bool {
        if self.hp <= 0.0 || !(dmg > 0.0) {
            return false;
        }
        self.hp = (self.hp - dmg).max(0.0);
        if self.hp <= 0.0 {
            self.speed = 0.0;
            self.alarm = 0.0;
            self.anger = 0.0;
            return true;
        }
        if self.kind == BOAR || self.kind == WOLF {
            self.anger = 6.0;
        } else {
            self.alarm = 3.0;
        }
        false
    }

    fn advance_eco(&mut self, world: &World, dt: f64, goal: f32, flee: bool, chase: bool, act: f64, force_graze: bool, scratch: &mut Vec<Obstacle>) {
        self.timer -= dt;
        self.alarm = (self.alarm - dt).max(0.0);
        if flee {
            self.alarm = 2.15;
            self.goal = goal;
        } else if chase {
            self.goal = goal;
        } else if self.alarm <= 0.0 && self.timer <= 0.0 && !force_graze {
            self.seed = mix(self.seed, 37);
            let move_prob = (0.28 + 0.45 * act) as f32;
            self.moving = unit(mix(self.seed, 3)) < move_prob;
            self.timer = (1.5 + 3.5 * unit(self.seed) as f64) / act.max(0.35);
            self.goal = self.yaw + (unit(mix(self.seed, 1)) - 0.5) * 3.5;
            if dist(self.x - self.home.0, self.y - self.home.1) > 330.0 {
                self.goal = atan2((self.home.1 - self.y) as f32, (self.home.0 - self.x) as f32);
            }
        } else if self.alarm <= 0.0 && !force_graze {
            // Keep steered goal when heading toward carcass or group centroid.
            self.goal = goal;
        }
        let run = self.alarm > 0.0 || chase;
        let def = fauna::def(self.kind);
        let pace = def.run;
        let walk = def.walk;
        let t = dt as f32;
        let target = if force_graze { 0.0 } else if run { pace } else if self.moving { walk } else { 0.0 };
        let turn = (if run { 8.0 } else { 2.0 }) * t;
        self.yaw = wrap_angle(self.yaw + wrap_angle(self.goal - self.yaw).max(-turn).min(turn));
        self.speed += (target - self.speed) * (t * 7.0).min(1.0);
        self.idle = wrap_angle(self.idle + t * 1.52);
        // two rests out of three it grazes; its head is up at once when something is there
        let grazes = force_graze || (!run && !self.moving && unit(mix(self.seed, 2)) < 0.67);
        let change = (if grazes { 0.9 } else if run { 5.0 } else { 1.4 }) * t;
        self.graze = (self.graze + if grazes { change } else { -change }).max(0.0).min(1.0);
        if self.speed < 0.5 {
            return;
        }
        let step = self.speed * t;
        let yaw = self.yaw;
        let r = def.radius;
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
