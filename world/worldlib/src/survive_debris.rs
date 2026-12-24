// survive_debris - the planks that fly when a car goes through a fence, a hedge, a bench or a bin (Cars::smash, World::break_things).
// They fall, lie for a few seconds and are gone; nothing collides with them. Ours, not ZombieGame's.

use fang::batch::Batch;
use fang::color::Color;
use fang::math::{cos, sin, TWO_PI};
use fang::rng::Rng;

use crate::survive::{EventKind, Step, Survival};
use crate::survive_loot::slab;
use crate::world::World;

const EACH: usize = 7; // pieces from one thing
const MOST: usize = 90;
const LASTS: f64 = 7.0; // seconds
const GRAVITY: f64 = 330.0; // game units a second a second

#[derive(Clone, Copy)]
struct Bit {
    x: f64,
    y: f64,
    z: f64,
    vx: f64,
    vy: f64,
    vz: f64,
    turn: f32,
    spin: f32,
    long: f64,
    age: f64,
    green: bool,
    metal: bool,
}

pub struct Debris {
    bits: Vec<Bit>,
    rng: Rng,
}

impl Debris {
    pub fn new(seed: u32) -> Debris {
        Debris { bits: Vec::new(), rng: Rng::new(seed | 1) }
    }

    pub fn count(&self) -> usize {
        self.bits.len()
    }
}

impl Survival {
    pub fn debris_step(&mut self, s: &Step, world: &World) {
        for i in 0..self.debris.bits.len() {
            let mut b = self.debris.bits[i];
            b.age += s.dt;
            let ground = world.footing(b.x, b.y) + 0.5;
            if b.z > ground || b.vz > 0.0 {
                b.vz -= GRAVITY * s.dt;
                b.x += b.vx * s.dt;
                b.y += b.vy * s.dt;
                b.z = (b.z + b.vz * s.dt).max(ground);
                b.turn += b.spin * (s.dt as f32);
            }
            self.debris.bits[i] = b;
        }
        self.debris.bits.retain(|b| b.age < LASTS);
        let cars = match s.cars {
            Some(c) => c,
            None => return,
        };
        let d = match cars.driven {
            Some(d) => d,
            None => return,
        };
        for i in 0..cars.smashed.len() {
            let t = cars.smashed[i];
            self.event(EventKind::Smash, t.x, t.y, d.z, d.state.speed.abs());
            let fast = d.state.speed * 0.8;
            let ux = cos(d.state.angle as f32) as f64;
            let uy = sin(d.state.angle as f32) as f64;
            for _k in 0..EACH {
                if self.debris.bits.len() >= MOST {
                    self.debris.bits.remove(0);
                }
                let r = &mut self.debris.rng;
                let along = (r.next_f32() as f64 - 0.5) * t.long;
                let push = 0.5 + 0.7 * (r.next_f32() as f64);
                let b = Bit {
                    x: t.x + t.ux * along,
                    y: t.y + t.uy * along,
                    z: d.z + 8.0 + 24.0 * (r.next_f32() as f64),
                    vx: ux * fast * push + (r.next_f32() as f64 - 0.5) * 160.0,
                    vy: uy * fast * push + (r.next_f32() as f64 - 0.5) * 160.0,
                    vz: 60.0 + 130.0 * (r.next_f32() as f64),
                    turn: r.next_f32() * TWO_PI,
                    spin: (r.next_f32() - 0.5) * 16.0,
                    long: 12.0 + 18.0 * (r.next_f32() as f64),
                    age: 0.0,
                    green: t.green,
                    metal: t.metal,
                };
                self.debris.bits.push(b);
            }
        }
    }

    pub fn debris_props(&self, ox: f64, oy: f64, out: &mut Batch) {
        for i in 0..self.debris.bits.len() {
            let b = self.debris.bits[i];
            let col = if b.metal { Color::rgb(96, 100, 106) } else if b.green { Color::rgb(70, 104, 52) } else { Color::rgb(170, 146, 112) };
            slab(out, b.x - ox, b.y - oy, b.z, b.turn, 0.0, b.long, 4.0, 2.0, col);
        }
    }
}
