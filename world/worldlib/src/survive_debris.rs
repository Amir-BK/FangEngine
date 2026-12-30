// survive_debris - what flies when something breaks (Cars::smash, World::break_things): the planks of a fence or a bench, the leaves of a hedge, which
// burst out of it, float down and lie, a road sign, which comes off its foot whole and tumbles (tumble.rs), and a length of an airfield's fence on its
// way down (airbase.rs). Pieces and leaves lie for a few seconds and are gone, signs stay where they fell until there are too many. Nothing collides
// with any of it. Ours, not ZombieGame's.

use fang::batch::Batch;
use fang::color::Color;
use fang::math::{atan2, cos, sin, Vec3, TWO_PI};
use fang::rng::Rng;
use survival::breaking;

use crate::airbase::{side_of, Laid};
use crate::brush::Brush;
use crate::carbox::{is_mesh, is_sign};
use crate::cars::Smashed;
use crate::eztree::HAZEL;
use crate::grove::{self, GroveTree, Shapes};
use crate::obstacle::Obstacle;
use crate::mats::MAT_FOLIAGE;
use crate::settle::{axes, V};
use crate::shapes::{beam, pt, quad_pts, tri_pts, SCALE};
use crate::survive::{EventKind, Step, Survival};
use crate::tumble::{Body, Ground};
use crate::world::World;

const EACH: usize = 7; // pieces from one thing
const MOST: usize = 90;
const LASTS: f64 = 7.0; // seconds
const FALL: f64 = 1.3; // seconds a tree takes to fall
const GRAVITY: f64 = 330.0; // game units a second a second
const MOST_LEAVES: usize = 1600;
const LEAVES_LAST: f64 = 9.0; // seconds
const LEAF_DRAG: f64 = 4.2;   // of its speed a second,
const LEAF_FALL: f64 = 34.0;  // and how fast it sinks at last
const WHIPS: f64 = 0.9; // seconds in which a length of fence still moves when it has come down
const MOST_SIGNS: usize = 10;  // that lie about
const SIGNS_SEEN: f64 = 9000.0; // game units
const SAPLING: f64 = 95.0; // game units: a young tree so high falls over, a lower one goes to leaves as a bush does
const PLATE_FOR: f64 = 4.0;   // seconds in which the second post of a sign knows that the plate has gone with the first
const GREENS: [Color; 4] = [Color { r: 104, g: 134, b: 85 }, Color { r: 121, g: 146, b: 91 }, Color { r: 88, g: 118, b: 70 }, Color { r: 138, g: 158, b: 96 }]; // (hedge.rs's)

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
    pitch: f32,
    pitch_spin: f32,
    roll: f32,
    long: f64,
    age: f64,
    metal: bool,
    stone: u8, // 0: none; else a lump of plaster (1) or brick (2)
    wire: bool, // thin and grey
    resting: bool,
}

// A tuft of leaves in the air.
#[derive(Clone, Copy)]
struct Leaf {
    at: V, // x, y, height
    v: V,
    turn: f32,
    tilt: f32,
    spin: f32,
    size: f64,
    late: f64, // of the second its fall sways in
    col: u8,
    age: f64,
    resting: bool,
}

// A road sign that was knocked off its foot.
struct Sign {
    shape: Vec<([V; 3], Color, u8)>, // as it stood: x, height, y
    from: V, // its centre then
    body: Body,
}

// A length of an airfield's fence that goes down.
struct Swing {
    at: (f64, f64),
    laid: Laid,
    takes: f64, // seconds
    age: f64,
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
    leaves: Vec<Leaf>,
    signs: Vec<Sign>,
    swings: Vec<Swing>,
    plates: Vec<(f64, f64, f64)>, // the first post of signs whose plate has just gone, and for how long
    shapes: Shapes,
    rng: Rng,
}

impl Debris {
    pub fn new(seed: u32) -> Debris {
        Debris { bits: Vec::new(), felled: Vec::new(), leaves: Vec::new(), signs: Vec::new(), swings: Vec::new(), plates: Vec::new(), shapes: Shapes::new(), rng: Rng::new(seed | 1) }
    }

    pub fn count(&self) -> usize {
        self.bits.len()
    }

    // The leaves in the air or on the ground, the signs that lie or fly, and the lengths of fence on their way down.
    pub fn others(&self) -> (usize, usize, usize) {
        (self.leaves.len(), self.signs.len(), self.swings.len())
    }

    // Leaves burst out of a thing whose middle is `at` and that reaches `half` along (ux, uy), `deep` across and `high` up and down, pushed on the way
    // `way` at `speed`.
    fn bursts(&mut self, at: V, (ux, uy): (f64, f64), (half, deep, high): (f64, f64, f64), way: (f64, f64), speed: f64, count: usize) {
        for k in 0..count {
            if self.leaves.len() >= MOST_LEAVES {
                self.leaves.remove(0);
            }
            let r = &mut self.rng;
            let mut any = || r.next_f32() as f64 * 2.0 - 1.0;
            let (a, b, c) = (any() * half, any() * deep, any() * high);
            // (outwards from the middle of the hedge, most of them slower than a few)
            let out = 100.0 + 250.0 * any().abs() * any().abs();
            let (ox, oy, oz) = (any(), any(), any() * 0.7 + 0.75);
            let l = (ox * ox + oy * oy + oz * oz).sqrt().max(0.2);
            let on = speed * (0.35 + 0.75 * any().abs());
            self.leaves.push(Leaf {
                at: [at[0] + ux * a - uy * b, at[1] + uy * a + ux * b, at[2] + c],
                v: [ox / l * out + way.0 * on, oy / l * out + way.1 * on, oz / l * out + 0.12 * on],
                turn: (any() * 3.14) as f32,
                tilt: (any() * 3.14) as f32,
                spin: (any() * 9.0) as f32,
                size: 0.9 + 1.5 * any().abs(),
                late: any() * 3.14,
                col: (k % 4) as u8,
                age: any() * 0.8,
                resting: false,
            });
        }
    }

    // What does not go to pieces: a hedge bursts into leaves, a sign comes off its foot, a length of wire fence goes down, each pushed the way `way`
    // (a unit vector) by something at `speed`, 0 for a blow. False: it is none of these.
    fn goes(&mut self, world: &mut World, o: &Obstacle, stuff: u8, way: (f64, f64), speed: f64) -> bool {
        let ground = world.footing(o.x, o.y);
        if stuff == breaking::LEAVES {
            let high = (o.top - ground).max(12.0) * 0.5;
            let (half, deep) = if o.is_box() { (o.hu, o.hv) } else { (o.hu, o.hu) };
            let count = (90.0 + half * 4.5).min(270.0) as usize;
            self.bursts([o.x, o.y, ground + high], (o.ux, o.uy), (half, deep, high), way, speed * 0.55, count);
            return true;
        }
        if is_mesh(o) {
            let side = side_of(o.ux, o.uy, way.0, way.1);
            let half = o.hu - 2.0; // (as airbase.rs made it)
            let ends = [[o.x - o.ux * half, o.y - o.uy * half], [o.x + o.ux * half, o.y + o.uy * half]];
            let mut near: Vec<Obstacle> = Vec::new();
            let mut posts = [true; 2];
            for e in 0..2 {
                world.obstacles_near(ends[e][0], ends[e][1], 8.0, &mut near);
                posts[e] = !near.iter().any(|q| is_mesh(q) && (q.x != o.x || q.y != o.y));
            }
            let laid = Laid::new(&world.pal, ends, [-o.uy * side, o.ux * side], posts, &|x, y| world.footing(x, y));
            if self.swings.len() >= 6 {
                self.swings.remove(0);
            }
            world.falls(o);
            self.swings.push(Swing { at: (o.x, o.y), laid: laid, takes: if speed > 0.0 { (150.0 / speed).max(0.22).min(0.6) } else { 0.85 }, age: 0.0 });
            // ends of wire that spring off
            self.burst([o.x, o.y, ground + 45.0], way, if speed > 0.0 { 9 } else { 5 }, half * 0.6, breaking::MESH);
            return true;
        }
        if is_sign(o) {
            return self.comes_off(world, o, ground, way, speed);
        }
        false
    }

    fn comes_off(&mut self, world: &World, o: &Obstacle, ground: f64, way: (f64, f64), speed: f64) -> bool {
        let (sign, corner, k) = match world.sign_of(o) {
            Some(s) => s,
            None => return false,
        };
        let mut parts = [sign.parts[k], (0, 0)];
        if !self.plates.iter().any(|p| p.0 == sign.posts[0][0] && p.1 == sign.posts[0][1]) {
            parts[1] = sign.parts[sign.parts.len() - 1];
            if sign.posts.len() > 1 {
                self.plates.push((sign.posts[0][0], sign.posts[0][1], 0.0));
            }
        }
        let b = &sign.shape;
        let mut shape: Vec<([V; 3], Color, u8)> = Vec::new();
        for (from, to) in parts {
            for t in from..to {
                let v = |n: usize| {
                    let p = b.positions[b.indices[t * 3 + n] as usize];
                    // (from the ground up: what was in it stays there)
                    [corner.0 + p.x as f64 / SCALE, (p.y as f64 / SCALE).max(ground + 2.0), corner.1 + p.z as f64 / SCALE]
                };
                shape.push(([v(0), v(1), v(2)], b.colors[t], b.mats[t]));
            }
        }
        if shape.is_empty() {
            return false;
        }
        let tris: Vec<[V; 3]> = shape.iter().map(|t| t.0).collect();
        let mut body = Body::of(&tris);
        let from = body.at;
        let aside = (self.rng.next_f32() as f64 - 0.5) * 0.5;
        let d = [way.0 - way.1 * aside, 0.0, way.1 + way.0 * aside];
        let l = (d[0] * d[0] + d[2] * d[2]).sqrt();
        if speed > 0.0 {
            // its foot is knocked from under it, a little off its middle, so that it turns about itself too
            let q = (self.rng.next_f32() as f64 - 0.5) * 16.0;
            let up = 0.30;
            let n = (1.0f64 + up * up).sqrt() * l;
            body.struck([o.x - way.1 * q, ground + 17.0, o.y + way.0 * q], [d[0] / n, up * l / n, d[2] / n], speed * 1.05);
        } else if l > 1.0e-6 {
            body.tips([o.x, ground, o.y], [d[0] / l, 0.0, d[2] / l], 0.9);
        }
        if self.signs.len() >= MOST_SIGNS {
            self.signs.remove(0);
        }
        self.signs.push(Sign { shape: shape, from: from, body: body });
        true
    }

    // Pieces of something that was struck, or broke, at `at`: `count` of them, from `half` to either side, going the way (ux, uy) of
    // the blow. `stuff`: survival::breaking.
    pub fn burst(&mut self, at: [f64; 3], way: (f64, f64), count: usize, half: f64, stuff: u8) {
        if stuff == breaking::LEAVES || stuff == breaking::TREE {
            // (half of what comes off a tree is bark and wood)
            self.bursts(at, (-way.1, way.0), (half, 6.0, 7.0), way, 30.0, count * if stuff == breaking::TREE { 2 } else { 6 });
            if stuff == breaking::LEAVES {
                return;
            }
        }
        for k in 0..count {
            if stuff == breaking::TREE && k % 2 == 0 {
                continue;
            }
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
            let b = Bit {
                x: at[0] - way.1 * along,
                y: at[1] + way.0 * along,
                z: at[2] + 14.0 * (r.next_f32() as f64 - 0.5),
                vx: way.0 * push + (r.next_f32() as f64 - 0.5) * 110.0,
                vy: way.1 * push + (r.next_f32() as f64 - 0.5) * 110.0,
                vz: 30.0 + 90.0 * (r.next_f32() as f64),
                turn: r.next_f32() * TWO_PI,
                spin: (r.next_f32() - 0.5) * 16.0,
                pitch: r.next_f32() * TWO_PI,
                pitch_spin: (r.next_f32() - 0.5) * 14.0,
                roll: r.next_f32() * TWO_PI,
                long: if stone > 0 { 4.0 + 6.0 * (r.next_f32() as f64) } else if count < 4 { 3.0 + 5.0 * (r.next_f32() as f64) } else { 10.0 + 16.0 * (r.next_f32() as f64) },
                age: 0.0,
                metal: breaking::is_metal(stuff),
                stone: stone,
                wire: stuff == breaking::MESH,
                resting: false,
            };
            self.bits.push(b);
        }
    }

    // A trunk or a post falls over from its foot at `at`, the way (ux, uy), onto ground that is `rise` higher at its end. `grown`: the
    // branching tree it is.
    pub fn fell(&mut self, at: [f64; 3], way: (f64, f64), high: f64, r: f64, tree: bool, rise: f64, grown: Option<GroveTree>) {
        if self.felled.len() >= 8 {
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

impl Debris {
    // What broke has fallen: pieces, and of a tree or a lamp the trunk or the post, falling the way (ux, uy) of the blow. `grown`: the branching tree
    // that it is. `speed`: of the car that did it, 0 for a blow. Answers how high the ground is there.
    pub fn topples(&mut self, world: &mut World, o: &Obstacle, stuff: u8, way: (f64, f64), speed: f64, grown: Option<GroveTree>) -> f64 {
        let ground = world.footing(o.x, o.y);
        if self.goes(world, o, stuff, way, speed) {
            return ground;
        }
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

    // A wild bush goes flat (brush.rs) before something at `speed` that goes the way `way`: it bursts into leaves, and a sapling falls over too.
    pub fn rustles(&mut self, world: &World, b: &Brush, way: (f64, f64), speed: f64) {
        let ground = world.footing(b.x, b.y);
        let r = (b.high * 0.3).min(40.0);
        let sapling = b.high >= SAPLING && b.grown.map_or(false, |t| t.species as usize != HAZEL);
        let count = if b.grown.map_or(false, |t| t.thin <= 0.0) { 0 } else { (b.high * if sapling { 0.4 } else { 1.3 }).max(24.0).min(150.0) as usize };
        self.bursts([b.x, b.y, ground + b.high * 0.5], (way.0, way.1), (r, r, b.high * 0.35), way, speed * 0.5, count);
        if sapling {
            let rise = world.footing(b.x + way.0 * b.high * 0.7, b.y + way.1 * b.high * 0.7) - ground;
            self.fell([b.x, b.y, ground], way, b.high, 2.0, true, (rise / 0.7).max(-b.high * 0.5).min(b.high * 0.5), b.grown);
        }
    }

    // `dt` seconds go by.
    pub fn step(&mut self, world: &mut World, dt: f64) {
        for i in 0..self.bits.len() {
            let mut b = self.bits[i];
            b.age += dt;
            if !b.resting {
                let ground = world.footing(b.x, b.y) + 0.5;
                b.vz -= GRAVITY * dt;
                b.x += b.vx * dt;
                b.y += b.vy * dt;
                b.z += b.vz * dt;
                b.turn += b.spin * (dt as f32);
                b.pitch += b.pitch_spin * (dt as f32);
                if b.z <= ground && b.vz <= 0.0 {
                    b.z = ground;
                    if b.vz < -45.0 {
                        b.vz = -b.vz * 0.32;
                        b.vx *= 0.55;
                        b.vy *= 0.55;
                        b.spin *= 0.5;
                        b.pitch_spin *= 0.5;
                    } else {
                        b.vx = 0.0;
                        b.vy = 0.0;
                        b.vz = 0.0;
                        b.pitch = 0.0;
                        b.pitch_spin = 0.0;
                        b.spin = 0.0;
                        b.resting = true;
                    }
                }
            }
            self.bits[i] = b;
        }
        self.bits.retain(|b| b.age < LASTS);
        for i in 0..self.felled.len() {
            self.felled[i].age += dt;
        }
        for l in self.leaves.iter_mut() {
            l.age += dt;
            if l.resting {
                continue;
            }
            // the air takes their speed, and they sway down
            let k = 1.0 / (1.0 + LEAF_DRAG * dt);
            let sway = 26.0 * sin((l.age * 5.0 + l.late) as f32) as f64;
            let (sx, sy) = (cos(l.late as f32) as f64 * sway, sin(l.late as f32) as f64 * sway);
            l.v = [sx + (l.v[0] - sx) * k, sy + (l.v[1] - sy) * k, -LEAF_FALL + (l.v[2] + LEAF_FALL) * k];
            for n in 0..3 {
                l.at[n] += l.v[n] * dt;
            }
            l.turn += l.spin * dt as f32;
            l.tilt += l.spin * 0.7 * dt as f32;
            if l.v[2] < 0.0 {
                let ground = world.footing(l.at[0], l.at[1]) + 0.6;
                if l.at[2] <= ground {
                    l.at[2] = ground;
                    l.tilt = 0.25 * sin(l.late as f32);
                    l.resting = true;
                }
            }
        }
        self.leaves.retain(|l| l.age < LEAVES_LAST);
        for s in self.signs.iter_mut().filter(|s| !s.body.rests) {
            let p = s.body.at;
            let g = world.footing(p[0], p[2]);
            let (gx, gz) = (world.footing(p[0] + 20.0, p[2]), world.footing(p[0], p[2] + 20.0));
            // (a step or a wall there is no slope)
            let slope = |h: f64| if (h - g).abs() < 16.0 { (h - g) / 20.0 } else { 0.0 };
            let _ = s.body.step(dt, &Ground { x: p[0], z: p[2], high: g, sx: slope(gx), sz: slope(gz) });
        }
        for s in self.swings.iter_mut() {
            s.age += dt;
        }
        // (until its chunk has it as it lies, it is drawn here)
        let down: Vec<(f64, f64)> = self.swings.iter().filter(|s| s.age < s.takes + WHIPS).map(|s| s.at).collect();
        world.still_fall(&down);
        self.swings.retain(|s| s.age < s.takes + WHIPS || (s.age < s.takes + 8.0 && world.to_repaint(s.at.0, s.at.1)));
        for p in self.plates.iter_mut() {
            p.2 += dt;
        }
        self.plates.retain(|p| p.2 < PLATE_FOR);
        self.felled.retain(|f| f.age < LASTS);
    }

    pub fn draw(&self, ox: f64, oy: f64, out: &mut Batch) {
        for i in 0..self.bits.len() {
            let b = self.bits[i];
            let scale = ((LASTS - b.age) / 0.6).max(0.0).min(1.0);
            if scale < 0.05 {
                continue;
            }
            let (cy, sy) = (cos(b.turn) as f64, sin(b.turn) as f64);
            let (cp, sp) = (cos(b.pitch) as f64, sin(b.pitch) as f64);
            let (cr, sr) = (cos(b.roll) as f64, sin(b.roll) as f64);
            let rot = |lx: f64, ly: f64, lz: f64| -> Vec3 {
                // roll around x, pitch around y, yaw around z
                let y1 = ly * cr - lz * sr;
                let z1 = ly * sr + lz * cr;
                let x2 = lx * cp + z1 * sp;
                let z2 = -lx * sp + z1 * cp;
                let x3 = x2 * cy - y1 * sy;
                let y3 = x2 * sy + y1 * cy;
                pt(b.x - ox + x3, b.z + z2, b.y - oy + y3)
            };
            if b.stone > 0 {
                let col = if b.stone == 2 { Color::rgb(142, 80, 62) } else { Color::rgb(186, 178, 162) };
                let s = b.long * 0.55 * scale;
                let v = [
                    rot(-s, -0.7 * s, -0.4 * s),
                    rot(s, -0.5 * s, -0.5 * s),
                    rot(0.1 * s, 0.9 * s, -0.3 * s),
                    rot(-0.2 * s, 0.0, 0.9 * s),
                ];
                let mid = (v[0] + v[1] + v[2] + v[3]) * 0.25;
                for f in [(0, 1, 2), (0, 1, 3), (0, 2, 3), (1, 2, 3)] {
                    tri_pts(out, v[f.0], v[f.1], v[f.2], mid, col);
                }
                continue;
            }
            let col = if b.wire { Color::rgb(128, 134, 128) } else if b.metal { Color::rgb(96, 100, 106) } else { Color::rgb(170, 146, 112) };
            let hl = b.long * 0.5 * scale;
            let hw = if b.wire { 0.45 } else { 2.0 } * scale;
            let hh = if b.wire { 0.45 } else { 1.0 } * scale;
            let taper = 0.6;
            let p = [
                rot(-hl, -hw, 0.0), rot(hl, -hw * taper, 0.0), rot(hl, hw * taper, 0.0), rot(-hl, hw, 0.0),
                rot(-hl, -hw, hh * 2.0), rot(hl, -hw * taper, hh * 2.0), rot(hl, hw * taper, hh * 2.0), rot(-hl, hw, hh * 2.0),
            ];
            let inside = pt(b.x - ox, b.z + hh, b.y - oy);
            quad_pts(out, p[4], p[5], p[6], p[7], inside, col);
            for k in 0..4 {
                let k2 = (k + 1) % 4;
                quad_pts(out, p[k], p[k2], p[k2 + 4], p[k + 4], inside, col);
            }
        }
        for i in 0..self.felled.len() {
            felled(out, &self.felled[i], ox, oy);
        }
        let was = out.mat;
        out.mat = MAT_FOLIAGE;
        for l in self.leaves.iter() {
            let size = l.size * ((LEAVES_LAST - l.age) / 1.5).max(0.0).min(1.0);
            let (ct, st) = (cos(l.turn), sin(l.turn));
            let lie = 0.95 * sin(l.tilt); // (they float more flat than on edge)
            let (ci, si) = (cos(lie), sin(lie));
            let mid = pt(l.at[0] - ox, l.at[2], l.at[1] - oy);
            let k = (size * SCALE) as f32;
            let u = Vec3::new(ct, 0.0, st) * (k * 1.5);
            let v = Vec3::new(-st * ci, si, ct * ci) * k;
            let n = u.cross(v);
            let col = GREENS[l.col as usize & 3];
            // a leaf shape, folded a little along its middle, seen from both sides
            let bend = n.normalized() * (k * 0.25);
            let p = [mid - u, mid + v + bend, mid + u, mid - v + bend];
            for inside in [mid + n.normalized(), mid - n.normalized()] {
                tri_pts(out, p[0], p[1], p[2], inside, col);
                tri_pts(out, p[0], p[2], p[3], inside, col);
            }
        }
        for s in self.signs.iter() {
            if (s.body.at[0] - ox).abs() > SIGNS_SEEN || (s.body.at[2] - oy).abs() > SIGNS_SEEN {
                continue;
            }
            let a = axes(s.body.turn);
            for (t, col, mat) in s.shape.iter() {
                let v = |n: usize| {
                    let p = s.body.place(&a, s.from, t[n]);
                    pt(p[0] - ox, p[1], p[2] - oy)
                };
                out.mat = *mat;
                out.add_tri_pts(v(0), v(1), v(2), *col);
            }
        }
        out.mat = was;
        for s in self.swings.iter() {
            let t = s.age / s.takes;
            // it lies after `takes`, and whips once more
            let lean = if t < 1.0 { t * (0.35 + 0.65 * t) } else { 1.0 - 0.09 * fang::math::exp2(-4.0 * (s.age - s.takes) as f32) as f64 * sin((s.age - s.takes) as f32 * 14.0).abs() as f64 };
            s.laid.draw(out, lean, ox, oy, true);
        }
        out.mat = was;
    }
}

impl Survival {
    pub fn debris_step(&mut self, s: &Step, world: &mut World) {
        self.debris.step(world, s.dt);
        let cars = match s.cars {
            Some(c) => c,
            None => return,
        };
        let d = match cars.driven {
            Some(d) => d,
            None => return,
        };
        self.brushed(world, &cars.brushed, d.state.angle, d.state.speed);
        for i in 0..cars.smashed.len() {
            self.planks(world, &cars.smashed[i], d.state.angle, d.state.speed, d.z);
        }
    }

    // The wild bushes that a car has gone over in this step: heard once, however many they are.
    pub(crate) fn brushed(&mut self, world: &World, list: &Vec<Brush>, angle: f64, speed: f64) {
        let on = if speed < 0.0 { -1.0 } else { 1.0 };
        let way = (cos(angle as f32) as f64 * on, sin(angle as f32) as f64 * on);
        for b in list.iter() {
            self.debris.rustles(world, b, way, speed.abs());
        }
        if let Some(b) = list.first() {
            self.event(EventKind::Smash, b.x, b.y, b.z, breaking::LEAVES as f64);
        }
    }

    // What is left of a thing that a car at height `z` went through: it is heard, and its pieces fly.
    pub(crate) fn planks(&mut self, world: &mut World, t: &Smashed, angle: f64, speed: f64, z: f64) {
        {
            let fast = speed * 0.8;
            let ux = cos(angle as f32) as f64;
            let uy = sin(angle as f32) as f64;
            let o = &t.o;
            self.event(EventKind::Smash, o.x, o.y, z, t.stuff as f64);
            let back = if speed < 0.0 { -1.0 } else { 1.0 };
            if self.debris.goes(world, o, t.stuff, (ux * back, uy * back), speed.abs()) {
                return;
            }
            let long = if o.is_box() { o.hu * 2.0 } else { o.hu.max(10.0) };
            let (metal, tree) = (breaking::is_metal(t.stuff), t.stuff == breaking::TREE);
            if tree {
                self.debris.bursts([o.x, o.y, z + 26.0], (ux, uy), (12.0, 12.0, 20.0), (ux * back, uy * back), speed.abs() * 0.4, 30);
            }
            for _k in 0..(if tree { EACH / 2 } else { EACH }) {
                if self.debris.bits.len() >= MOST {
                    self.debris.bits.remove(0);
                }
                let r = &mut self.debris.rng;
                let along = (r.next_f32() as f64 - 0.5) * long;
                let push = 0.5 + 0.7 * (r.next_f32() as f64);
                let b = Bit {
                    x: o.x + o.ux * along,
                    y: o.y + o.uy * along,
                    z: z + 8.0 + 24.0 * (r.next_f32() as f64),
                    vx: ux * fast * push + (r.next_f32() as f64 - 0.5) * 160.0,
                    vy: uy * fast * push + (r.next_f32() as f64 - 0.5) * 160.0,
                    vz: 60.0 + 130.0 * (r.next_f32() as f64),
                    turn: r.next_f32() * TWO_PI,
                    spin: (r.next_f32() - 0.5) * 16.0,
                    pitch: r.next_f32() * TWO_PI,
                    pitch_spin: (r.next_f32() - 0.5) * 14.0,
                    roll: r.next_f32() * TWO_PI,
                    long: 12.0 + 18.0 * (r.next_f32() as f64),
                    age: 0.0,
                    metal: metal,
                    stone: 0,
                    wire: false,
                    resting: false,
                };
                self.debris.bits.push(b);
            }
        }
    }

    pub fn debris_props(&self, ox: f64, oy: f64, out: &mut Batch) {
        self.debris.draw(ox, oy, out);
    }
}
