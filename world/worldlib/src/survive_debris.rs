// survive_debris - the planks that fly when a car goes through a fence, a hedge, a bench or a bin (Cars::smash, World::break_things).
// They fall, lie for a few seconds and are gone; nothing collides with them. Ours, not ZombieGame's.

use fang::batch::Batch;
use fang::color::Color;
use fang::math::{atan2, cos, sin, Vec3, TWO_PI};
use fang::rng::Rng;
use survival::breaking;

use crate::cars::Smashed;
use crate::grove::{self, GroveTree, Shapes};
use crate::obstacle::Obstacle;
use crate::shapes::{pt, quad_pts, SCALE};
use crate::survive::{EventKind, Step, Survival};
use crate::survive_loot::slab;
use crate::world::World;

const EACH: usize = 7; // pieces from one thing
const MOST: usize = 90;
const LASTS: f64 = 7.0; // seconds
const FALL: f64 = 1.3; // seconds a tree takes to fall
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
    stone: u8, // 0: none; else a lump of plaster (1) or brick (2)
}

// A tree, or a lamp's post, on its way down.
struct Felled {
    x: f64,
    y: f64,
    z: f64,
    ux: f64,
    uy: f64,
    high: f64,
    r: f64,
    tree: bool,
    age: f64,
    flat: f64,    // how far it leans when it lies, radians: the ground may rise or fall that way
    shape: Batch, // a branching tree as it stood, its foot at 0; empty: a plain tree or a post, which are made of boxes
}

pub struct Debris {
    bits: Vec<Bit>,
    felled: Vec<Felled>,
    shapes: Shapes,
    rng: Rng,
}

impl Debris {
    pub fn new(seed: u32) -> Debris {
        Debris { bits: Vec::new(), felled: Vec::new(), shapes: Shapes::new(), rng: Rng::new(seed | 1) }
    }

    pub fn count(&self) -> usize {
        self.bits.len()
    }

    // Pieces of something that was struck, or broke, at `at`: `count` of them, from `half` to either side, going the way (ux, uy) of
    // the blow. `stuff`: survival::breaking.
    pub fn burst(&mut self, at: [f64; 3], way: (f64, f64), count: usize, half: f64, stuff: u8) {
        for k in 0..count {
            if self.bits.len() >= MOST {
                self.bits.remove(0);
            }
            let r = &mut self.rng;
            let along = (r.next_f32() as f64 * 2.0 - 1.0) * half;
            let push = 20.0 + 70.0 * (r.next_f32() as f64);
            let stone = match stuff {
                breaking::PARTITION | breaking::RENDER => 1,
                breaking::BRICK => 2,
                breaking::POTTERY | breaking::STONE | breaking::CONCRETE => 1,
                _ => 0,
            };
            // (half of what comes off a tree is twigs)
            let green = stuff == breaking::LEAVES || (stuff == breaking::TREE && k % 2 == 0);
            let b = Bit {
                x: at[0] - way.1 * along,
                y: at[1] + way.0 * along,
                z: at[2] + 14.0 * (r.next_f32() as f64 - 0.5),
                vx: way.0 * push + (r.next_f32() as f64 - 0.5) * 110.0,
                vy: way.1 * push + (r.next_f32() as f64 - 0.5) * 110.0,
                vz: 30.0 + 90.0 * (r.next_f32() as f64),
                turn: r.next_f32() * TWO_PI,
                spin: (r.next_f32() - 0.5) * 16.0,
                long: if stone > 0 { 4.0 + 6.0 * (r.next_f32() as f64) } else if count < 4 { 3.0 + 5.0 * (r.next_f32() as f64) } else { 10.0 + 16.0 * (r.next_f32() as f64) },
                age: 0.0,
                green: green,
                metal: breaking::is_metal(stuff),
                stone: stone,
            };
            self.bits.push(b);
        }
    }

    // A trunk or a post falls over from its foot at `at`, the way (ux, uy), onto ground that is `rise` higher at its end. `grown`: the
    // branching tree it is.
    pub fn fell(&mut self, at: [f64; 3], way: (f64, f64), high: f64, r: f64, tree: bool, rise: f64, grown: Option<GroveTree>) {
        if self.felled.len() >= 4 {
            self.felled.remove(0);
        }
        let mut shape = Batch::new();
        if let Some(t) = grown {
            let mut t = t;
            t.x = 0.0;
            t.y = 0.0;
            t.h = 0.0;
            grove::ghost(&mut shape, &mut self.shapes, &t);
        }
        let flat = 1.53 - (atan2(rise as f32, high as f32) as f64);
        self.felled.push(Felled { x: at[0], y: at[1], z: at[2], ux: way.0, uy: way.1, high: high, r: r, tree: tree, age: 0.0, flat: flat, shape: shape });
    }
}

// The trunk leans over slowly at first, lies, and at last sinks into the ground; a tree has the stumps of its boughs on it.
fn felled(out: &mut Batch, f: &Felled, ox: f64, oy: f64) {
    let t = (f.age / FALL).min(1.0);
    let lean = (t * t * f.flat) as f32; // radians from upright: not quite level
    let (s, c) = (sin(lean) as f64, cos(lean) as f64);
    let sunk = (f.age - LASTS + 1.0).max(0.0) * 30.0;
    let foot = [f.x - ox, f.y - oy, f.z + 3.0 - sunk];
    // a point `h` up the trunk, `q` to its side and `p` before it
    let at = |h: f64, p: f64, q: f64| -> Vec3 {
        let a = s * h + c * p;
        pt(foot[0] + f.ux * a - f.uy * q, foot[2] + c * h - s * p + f.r * 0.5 * s, foot[1] + f.uy * a + f.ux * q)
    };
    if f.shape.triangle_count() > 0 {
        // the tree itself; the boughs under it are pressed flat
        let (us, uc) = (f.ux as f32, f.uy as f32);
        let (sl, cl) = (sin(lean), cos(lean));
        let (fx, fy, fz) = (((f.x - ox) * SCALE) as f32, ((f.z - sunk) * SCALE) as f32, ((f.y - oy) * SCALE) as f32);
        let slope = cos(f.flat as f32) / sin(f.flat as f32).max(0.2);
        let turned = |v: Vec3| -> Vec3 {
            let (p, q) = (v.x * us + v.z * uc, v.z * us - v.x * uc);
            let a = sl * v.y + cl * p;
            let mut up = cl * v.y - sl * p;
            let ground = slope * a;
            if up < ground {
                up = ground + (ground - up) * 0.12;
            }
            Vec3::new(fx + us * a - uc * q, fy + up, fz + uc * a + us * q)
        };
        let b = &f.shape;
        for k in 0..b.triangle_count() {
            let v = |i: usize| turned(b.positions[b.indices[k * 3 + i] as usize]);
            out.add_tri_pts(v(0), v(1), v(2), b.colors[k]);
        }
        return;
    }
    let bark = if f.tree { Color::rgb(98, 76, 56) } else { Color::rgb(96, 100, 106) };
    beam(out, &at, 0.0, f.high, f.r * 0.8, 0.0, 0.0, bark);
    if f.tree {
        for k in 0..7 {
            let h = f.high * (0.42 + 0.08 * (k as f64));
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let wide = f.high * (0.20 - 0.018 * (k as f64));
            // boughs with their leaves, each a flat box to one side of the trunk
            beam(out, &at, h, h + f.high * 0.09, wide * 0.5, side * wide * 0.45, if k % 3 == 0 { wide * 0.3 } else { -wide * 0.2 }, if k % 2 == 0 { Color::rgb(70, 104, 52) } else { Color::rgb(58, 90, 46) });
        }
    }
}

// A box along the trunk from `h0` to `h1`, `w` to either side of its middle (`q` to the side, `p` before).
fn beam(out: &mut Batch, at: &dyn Fn(f64, f64, f64) -> Vec3, h0: f64, h1: f64, w: f64, q: f64, p: f64, col: Color) {
    let inside = at((h0 + h1) * 0.5, p, q);
    let c = |k: usize, h: f64| -> Vec3 {
        let (a, b) = [(-w, -w), (w, -w), (w, w), (-w, w)][k % 4];
        at(h, p + a, q + b)
    };
    for k in 0..4 {
        quad_pts(out, c(k, h0), c(k + 1, h0), c(k + 1, h1), c(k, h1), inside, col);
    }
    quad_pts(out, c(0, h1), c(1, h1), c(2, h1), c(3, h1), inside, col);
    quad_pts(out, c(0, h0), c(1, h0), c(2, h0), c(3, h0), inside, col);
}

impl Debris {
    // What broke has fallen: pieces, and of a tree or a lamp the trunk or the post, falling the way (ux, uy) of the blow. `grown`: the branching tree
    // that it is. `speed`: of the car that did it, 0 for a blow. Answers how high the ground is there.
    pub fn topples(&mut self, world: &World, o: &Obstacle, stuff: u8, way: (f64, f64), speed: f64, grown: Option<GroveTree>) -> f64 {
        let ground = world.footing(o.x, o.y);
        let long = if o.is_box() { o.hu.max(o.hv) } else { 6.0 };
        let count = if stuff == breaking::TREE { 16 } else { 8 };
        self.burst([o.x, o.y, ground + (o.top - ground).min(40.0) * 0.6], way, count, long, stuff);
        if speed > 0.0 {
            // (a car's own speed goes into them)
            for b in self.bits.iter_mut().rev().take(count) {
                b.vx += way.0 * speed * 0.6;
                b.vy += way.1 * speed * 0.6;
            }
        }
        if stuff == breaking::TREE || stuff == breaking::LAMP {
            // away from who felled it
            let high = if stuff == breaking::TREE { (o.crown_top.max(o.top) - ground).min(420.0) * 0.8 } else { o.top - ground };
            let rise = world.footing(o.x + way.0 * high * 0.7, o.y + way.1 * high * 0.7) - ground;
            let rise = (rise / 0.7).max(-high * 0.5).min(high * 0.5);
            self.fell([o.x, o.y, ground], way, high, if stuff == breaking::TREE { o.hu } else { 2.5 }, stuff == breaking::TREE, rise, grown);
        }
        ground
    }

    // `dt` seconds go by.
    pub fn step(&mut self, world: &World, dt: f64) {
        for i in 0..self.bits.len() {
            let mut b = self.bits[i];
            b.age += dt;
            let ground = world.footing(b.x, b.y) + 0.5;
            if b.z > ground || b.vz > 0.0 {
                b.vz -= GRAVITY * dt;
                b.x += b.vx * dt;
                b.y += b.vy * dt;
                b.z = (b.z + b.vz * dt).max(ground);
                b.turn += b.spin * (dt as f32);
            }
            self.bits[i] = b;
        }
        self.bits.retain(|b| b.age < LASTS);
        for i in 0..self.felled.len() {
            self.felled[i].age += dt;
        }
        self.felled.retain(|f| f.age < LASTS);
    }

    pub fn draw(&self, ox: f64, oy: f64, out: &mut Batch) {
        for i in 0..self.bits.len() {
            let b = self.bits[i];
            if b.stone > 0 {
                let col = if b.stone == 2 { Color::rgb(142, 80, 62) } else { Color::rgb(186, 178, 162) };
                slab(out, b.x - ox, b.y - oy, b.z, b.turn, 0.0, b.long, b.long * 0.7, 4.0, col);
                continue;
            }
            let col = if b.metal { Color::rgb(96, 100, 106) } else if b.green { Color::rgb(70, 104, 52) } else { Color::rgb(170, 146, 112) };
            slab(out, b.x - ox, b.y - oy, b.z, b.turn, 0.0, b.long, 4.0, 2.0, col);
        }
        for i in 0..self.felled.len() {
            felled(out, &self.felled[i], ox, oy);
        }
    }
}

impl Survival {
    pub fn debris_step(&mut self, s: &Step, world: &World) {
        self.debris.step(world, s.dt);
        let cars = match s.cars {
            Some(c) => c,
            None => return,
        };
        let d = match cars.driven {
            Some(d) => d,
            None => return,
        };
        for i in 0..cars.smashed.len() {
            self.planks(&cars.smashed[i], d.state.angle, d.state.speed, d.z);
        }
    }

    // What is left of a thing that a car at height `z` went through: it is heard, and its pieces fly.
    pub(crate) fn planks(&mut self, t: &Smashed, angle: f64, speed: f64, z: f64) {
        {
            self.event(EventKind::Smash, t.x, t.y, z, speed.abs());
            let fast = speed * 0.8;
            let ux = cos(angle as f32) as f64;
            let uy = sin(angle as f32) as f64;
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
                    z: z + 8.0 + 24.0 * (r.next_f32() as f64),
                    vx: ux * fast * push + (r.next_f32() as f64 - 0.5) * 160.0,
                    vy: uy * fast * push + (r.next_f32() as f64 - 0.5) * 160.0,
                    vz: 60.0 + 130.0 * (r.next_f32() as f64),
                    turn: r.next_f32() * TWO_PI,
                    spin: (r.next_f32() - 0.5) * 16.0,
                    long: 12.0 + 18.0 * (r.next_f32() as f64),
                    age: 0.0,
                    green: t.green,
                    metal: t.metal,
                    stone: 0,
                };
                self.debris.bits.push(b);
            }
        }
    }

    pub fn debris_props(&self, ox: f64, oy: f64, out: &mut Batch) {
        self.debris.draw(ox, oy, out);
    }
}
