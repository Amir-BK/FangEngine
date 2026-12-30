// fauna_sim - server-side island wildlife wrapper using whole-number walker coordinates,
// mirroring horde.rs so worldserver drives the exact same deterministic Wildlife ecosystem.

use fang::math::{cos, sin, TWO_PI};
use survival::fauna;
use worldgen::edits::chunk_of;

use crate::angles::wrap_angle;
use crate::survive::Player;
use crate::survive_loot::Loot;
use crate::walker::{angle_of, grid, lies_at};
use crate::wildlife::{EcoContext, EcoEvents, Threat, Wildlife, CROW};
use crate::world::World;

pub const IDLE: u8 = 0;
pub const GRAZE: u8 = 1;
pub const WALK: u8 = 2;
pub const RUN: u8 = 3;
pub const ATTACK: u8 = 4;
pub const DEAD: u8 = 5;
pub const DRESSED: u8 = 6;

const STEP_DT: f64 = 1.0 / 30.0;
const MOST_OUT: usize = 256;
const NEAR_CHUNKS: i32 = 3;

#[derive(Clone, Copy)]
pub struct Sight {
    pub x: u32,
    pub y: u32,
    pub z: u32,
    pub sneaks: bool,
    pub runs: bool,
    pub on_foot: bool,
}

#[derive(Clone, Copy)]
pub struct FoeSpot {
    pub x: u32,
    pub y: u32,
    pub z: u32,
    pub kind: u8,
    pub alive: bool,
}

#[derive(Clone, Copy)]
pub struct OutBeast {
    pub id: u32,
    pub x: u32,
    pub y: u32,
    pub z: u32,
    pub turn: u8,
    pub kind: u8,
    pub state: u8,
    pub flags: u8,
}

pub struct FaunaStep {
    pub noises: Vec<([u32; 3], u32)>,
}

pub struct FaunaSim {
    wildlife: Wildlife,
    loot: Loot,
    seed: u32,
    events: EcoEvents,
    zombies_buf: Vec<Threat>,
    bodies_buf: Vec<[f64; 3]>,
}

fn state_of(a: &crate::wildlife::Animal) -> u8 {
    if !a.alive() {
        if a.dressed { DRESSED } else { DEAD }
    } else if a.attacking > 0.6 {
        ATTACK
    } else if a.alarm > 0.0 || a.speed > fauna::def(a.kind).walk * 1.6 {
        RUN
    } else if a.speed > 4.0 {
        WALK
    } else if a.graze > 0.4 {
        GRAZE
    } else {
        IDLE
    }
}

fn flags_of(a: &crate::wildlife::Animal) -> u8 {
    let stag = if a.stag { 1u8 } else { 0u8 };
    let size_norm = ((a.size - 0.95) / 0.1 * 7.0 + 0.5).floor().max(0.0).min(7.0) as u8;
    let alt_step = (a.altitude / 24.0 + 0.5).floor().max(0.0).min(15.0) as u8;
    stag | ((size_norm & 7) << 1) | ((alt_step & 15) << 4)
}

fn turn_byte(yaw: f32) -> u8 {
    let mut u = wrap_angle(yaw) / TWO_PI;
    while u < 0.0 {
        u += 1.0;
    }
    while u >= 1.0 {
        u -= 1.0;
    }
    (u * 256.0) as u8
}

impl FaunaSim {
    pub fn new(seed: u32) -> FaunaSim {
        FaunaSim {
            wildlife: Wildlife::new(),
            loot: Loot::new(seed),
            seed: seed,
            events: EcoEvents::new(),
            zombies_buf: Vec::new(),
            bodies_buf: Vec::new(),
        }
    }

    pub fn step(&mut self, world: &World, players: &[Sight], zombies: &[FoeSpot], step: u32) -> FaunaStep {
        let mut out = FaunaStep { noises: Vec::new() };
        if players.is_empty() {
            return out;
        }
        self.zombies_buf.clear();
        self.bodies_buf.clear();
        for z in zombies.iter() {
            let p = lies_at([z.x, z.y, z.z]);
            if z.alive {
                self.zombies_buf.push(Threat { x: p.0, y: p.1, z: p.2, kind: z.kind });
            } else if self.bodies_buf.len() < 16 {
                self.bodies_buf.push([p.0, p.1, p.2]);
            }
        }
        // Survival's 30-minute day starting at 08:00.
        let secs = (step as f64) * STEP_DT;
        let hour = (8.0 + secs / 1800.0 * 24.0) % 24.0;
        let first = players[0];
        let fp = lies_at([first.x, first.y, first.z]);
        let player = Player {
            x: fp.0,
            y: fp.1,
            z: fp.2,
            yaw: 0.0,
            moving: false,
            sprinting: first.runs,
            sneaking: first.sneaks,
            lying: false,
            low: 0.0,
            rise: 0.0,
            aiming: false,
            on_foot: first.on_foot,
            climbing: false,
            indoors: false,
            in_reach: true,
            swimming: false,
            loud: 0.0,
        };
        let ctx = EcoContext {
            hour: hour,
            rain: 0.0,
            shot: false,
            shot_at: [fp.0, fp.1, fp.2],
            zombies: &self.zombies_buf,
            zombie_bodies: &self.bodies_buf,
            fires: &[],
        };
        self.events.clear();
        self.wildlife.step_eco(world, &player, self.seed, STEP_DT, &ctx, &mut self.loot, &mut self.events);
        self.loot.ground.clear();
        for (at, radius) in self.events.noises.iter() {
            let loud = (radius * 256.0).max(0.0).min(u32::MAX as f64) as u32;
            out.noises.push(([grid(at[0]), grid(at[1]), grid(at[2])], loud));
        }
        out
    }

    pub fn strike(&mut self, from: [u32; 3], aim: u16) -> Option<u32> {
        let (px, py, pz) = lies_at(from);
        let yaw = angle_of(aim);
        let fx = -(sin(yaw) as f64);
        let fy = -(cos(yaw) as f64);
        let mut best: Option<(f64, usize)> = None;
        for (i, a) in self.wildlife.animals.iter().enumerate() {
            if !a.alive() || a.kind == CROW || (a.z - pz).abs() > 45.0 {
                continue;
            }
            let dx = a.x - px;
            let dy = a.y - py;
            let d = (dx * dx + dy * dy).sqrt();
            if d > 95.0 {
                continue;
            }
            let dot = if d > 1.0 { (dx * fx + dy * fy) / d } else { 1.0 };
            if dot < 0.35 && d > 45.0 {
                continue;
            }
            if best.map_or(true, |b| d < b.0) {
                best = Some((d, i));
            }
        }
        if let Some((_, i)) = best {
            let chunk = ((self.wildlife.animals[i].x / 1000.0).floor() as i32, (self.wildlife.animals[i].y / 1000.0).floor() as i32);
            let kind = self.wildlife.animals[i].kind;
            let id = self.wildlife.animals[i].id;
            if self.wildlife.animals[i].hurt(35.0) {
                self.wildlife.mark_depleted(chunk, kind);
            }
            return Some(id);
        }
        None
    }

    pub fn dress(&mut self, from: [u32; 3], id: u32) -> Option<(u16, u16)> {
        let (px, py, pz) = lies_at(from);
        let idx = self.wildlife.animals.iter().position(|a| a.id == id && !a.alive() && !a.dressed)?;
        let a = self.wildlife.animals[idx];
        let dx = a.x - px;
        let dy = a.y - py;
        if dx * dx + dy * dy > 130.0 * 130.0 || (a.z - pz).abs() > 50.0 {
            return None;
        }
        self.wildlife.animals[idx].dressed = true;
        self.wildlife.animals[idx].dead_age = 0.0;
        let def = fauna::def(a.kind);
        Some((def.meat, def.pelt))
    }

    pub fn near(&self, cx: i32, cy: i32) -> Vec<OutBeast> {
        let mut out = Vec::new();
        for a in self.wildlife.animals.iter() {
            if out.len() >= MOST_OUT {
                break;
            }
            let ax = chunk_of(a.x);
            let ay = chunk_of(a.y);
            if (ax - cx).abs() > NEAR_CHUNKS || (ay - cy).abs() > NEAR_CHUNKS {
                continue;
            }
            out.push(OutBeast {
                id: a.id,
                x: grid(a.x),
                y: grid(a.y),
                z: grid(a.z),
                turn: turn_byte(a.yaw),
                kind: a.kind,
                state: state_of(a),
                flags: flags_of(a),
            });
        }
        out
    }
}
