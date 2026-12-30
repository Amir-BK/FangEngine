// waterfauna - freshwater and marine critters (trout, ducks, frogs, dragonflies, sea fish shoals, stingrays, sea turtles, crabs, jellyfish).
// Deterministic chunk-based spawning with natural per-species motion and compact low-poly articulated meshes.
// Drawn before the see-through water pass so underwater fauna receive depth tinting, caustics, and surface Fresnel automatically.

use fang::batch::{Batch, MAT_PLAIN};
use fang::color::Color;
use fang::math::{atan2, cos, sin, Vec3, TWO_PI};
use worldgen::hash::mix;
use worldgen::island;

use crate::angles::wrap_angle;
use crate::chunk::WATER_Y;
use crate::shapes::{quad_pts, tri_pts, Local};
use crate::waves;
use crate::world::World;

pub const TROUT: u8 = 0;
pub const DUCK: u8 = 1;
pub const FROG: u8 = 2;
pub const DRAGONFLY: u8 = 3;
pub const SEA_FISH: u8 = 4;
pub const RAY: u8 = 5;
pub const TURTLE: u8 = 6;
pub const CRAB: u8 = 7;
pub const JELLYFISH: u8 = 8;

const MAX_CRITTERS: usize = 220;
const VIEW: f64 = 2200.0;
const PI: f32 = 3.14159265;

#[derive(Clone, Copy)]
pub struct Critter {
    pub kind: u8,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub phase: f32,
    pub speed: f32,
    pub size: f32,
    pub home: (f64, f64),
    pub depth_off: f32,
    pub leap: f32,
    pub alarm: f32,
    pub goal: f32,
    pub timer: f32,
    pub school: u32,
    pub seed: u32,
}

pub struct WaterFauna {
    pub critters: Vec<Critter>,
    visited: Vec<(i32, i32)>,
    sh: u32,
    refresh: f64,
}

fn dist(x: f64, y: f64) -> f64 {
    (x * x + y * y).sqrt()
}

fn unit(seed: u32) -> f32 {
    (seed >> 8) as f32 / 16777216.0
}

fn has_chunk(world: &World, x: f64, y: f64) -> bool {
    world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32)
}

fn double_tri(b: &mut Batch, p0: Vec3, p1: Vec3, p2: Vec3, col: Color) {
    let n = (p1 - p0).cross(p2 - p0);
    let mid = (p0 + p1 + p2) * (1.0 / 3.0);
    tri_pts(b, p0, p1, p2, mid - n, col);
    tri_pts(b, p0, p2, p1, mid + n, col);
}

fn double_quad(b: &mut Batch, p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, col: Color) {
    let n = (p1 - p0).cross(p2 - p0);
    let mid = (p0 + p1 + p2 + p3) * 0.25;
    quad_pts(b, p0, p1, p2, p3, mid - n, col);
    quad_pts(b, p0, p3, p2, p1, mid + n, col);
}

impl WaterFauna {
    pub fn new() -> WaterFauna {
        WaterFauna { critters: Vec::new(), visited: Vec::new(), sh: 0, refresh: 0.0 }
    }

    pub fn clear(&mut self) {
        self.critters.clear();
        self.visited.clear();
        self.refresh = 0.0;
    }

    fn push_critter(&mut self, c: Critter) {
        if self.critters.len() < MAX_CRITTERS {
            self.critters.push(c);
        }
    }

    fn make(kind: u8, x: f64, y: f64, z: f64, yaw: f32, size: f32, depth_off: f32, school: u32, seed: u32) -> Critter {
        Critter {
            kind: kind,
            x: x,
            y: y,
            z: z,
            yaw: yaw,
            pitch: 0.0,
            phase: unit(mix(seed, 71)) * TWO_PI,
            speed: 0.0,
            size: size,
            home: (x, y),
            depth_off: depth_off,
            leap: 0.0,
            alarm: 0.0,
            goal: yaw,
            timer: 1.0 + 3.0 * unit(mix(seed, 73)),
            school: school,
            seed: seed,
        }
    }

    fn populate(&mut self, world: &World, cx: i32, cy: i32) {
        let slot = match world.get(cx, cy) {
            Some(i) => &world.slots[i],
            None => return,
        };
        if !slot.detail || slot.stale {
            return;
        }
        self.visited.push((cx, cy));
        if self.critters.len() >= MAX_CRITTERS {
            return;
        }
        let key = mix(mix(world.seed.sh ^ 0x91e10da5, cx as u32), cy as u32);
        let mut spawned_school = false;
        let mut spawned_ray = false;
        let mut spawned_turtle = false;
        let mut spawned_crab = false;
        let mut spawned_jelly = false;
        let mut spawned_trout = false;
        let mut spawned_duck = false;
        let mut spawned_shore = false;
        for n in 0..14u32 {
            if self.critters.len() >= MAX_CRITTERS {
                break;
            }
            let sk = mix(key, 10 + n * 5);
            let x = cx as f64 * 1000.0 + 110.0 + 780.0 * unit(mix(sk, 1)) as f64;
            let y = cy as f64 * 1000.0 + 110.0 + 780.0 * unit(mix(sk, 2)) as f64;
            let w = world.water(x, y);
            let bed = world.surface(x, y);
            let over = w - bed;
            let sd = if world.seed.island > 0 { island::sea_depth(&world.seed, x, y) } else { -1000.0 };
            let is_sea = world.seed.island > 0 && sd > -40.0;
            if is_sea {
                if !spawned_crab && sd >= -35.0 && sd <= 55.0 && over >= -8.0 && over <= 16.0 && (mix(sk, 3) % 100) < 62 {
                    spawned_crab = true;
                    let count = 1 + (mix(sk, 4) % 3);
                    for i in 0..count {
                        let ck = mix(sk, 20 + i);
                        let ox = x + (unit(mix(ck, 1)) - 0.5) as f64 * 90.0;
                        let oy = y + (unit(mix(ck, 2)) - 0.5) as f64 * 90.0;
                        if has_chunk(world, ox, oy) {
                            let oz = world.surface(ox, oy);
                            self.push_critter(WaterFauna::make(CRAB, ox, oy, oz, unit(mix(ck, 3)) * TWO_PI, 0.85 + 0.35 * unit(mix(ck, 4)), 0.0, 0, ck));
                        }
                    }
                } else if !spawned_school && sd > 80.0 && over >= 25.0 && (mix(sk, 3) % 100) < 42 {
                    spawned_school = true;
                    let count = 6 + (mix(sk, 4) % 5);
                    let school = sk;
                    let syaw = unit(mix(sk, 5)) * TWO_PI;
                    for i in 0..count {
                        let fk = mix(sk, 40 + i);
                        let ox = x + (unit(mix(fk, 1)) - 0.5) as f64 * 170.0;
                        let oy = y + (unit(mix(fk, 2)) - 0.5) as f64 * 170.0;
                        if has_chunk(world, ox, oy) {
                            let fo = world.water_over(ox, oy);
                            if fo >= 20.0 {
                                let d = (14.0 + unit(mix(fk, 3)) * (fo as f32 * 0.55)).min(fo as f32 - 8.0).max(8.0);
                                let z = world.water(ox, oy) - d as f64;
                                self.push_critter(WaterFauna::make(SEA_FISH, ox, oy, z, syaw, 0.85 + 0.4 * unit(mix(fk, 4)), d, school, fk));
                            }
                        }
                    }
                } else if !spawned_ray && sd > 140.0 && over >= 35.0 && over <= 260.0 && (mix(sk, 3) % 100) < 20 {
                    spawned_ray = true;
                    let d_off = 14.0 + 14.0 * unit(mix(sk, 4));
                    self.push_critter(WaterFauna::make(RAY, x, y, bed + d_off as f64, unit(mix(sk, 5)) * TWO_PI, 0.9 + 0.35 * unit(mix(sk, 6)), d_off, 0, sk));
                } else if !spawned_turtle && sd > 180.0 && over >= 55.0 && (mix(sk, 3) % 100) < 15 {
                    spawned_turtle = true;
                    let d_off = 18.0 + 26.0 * unit(mix(sk, 4));
                    self.push_critter(WaterFauna::make(TURTLE, x, y, (w - d_off as f64).max(bed + 12.0), unit(mix(sk, 5)) * TWO_PI, 0.9 + 0.25 * unit(mix(sk, 6)), d_off, 0, sk));
                } else if !spawned_jelly && sd > 280.0 && over >= 75.0 && (mix(sk, 3) % 100) < 22 {
                    spawned_jelly = true;
                    let count = 2 + (mix(sk, 4) % 3);
                    for i in 0..count {
                        let jk = mix(sk, 60 + i);
                        let ox = x + (unit(mix(jk, 1)) - 0.5) as f64 * 180.0;
                        let oy = y + (unit(mix(jk, 2)) - 0.5) as f64 * 180.0;
                        if has_chunk(world, ox, oy) && world.water_over(ox, oy) >= 60.0 {
                            let d_off = 22.0 + 38.0 * unit(mix(jk, 3));
                            let z = (world.water(ox, oy) - d_off as f64).max(world.surface(ox, oy) + 18.0);
                            self.push_critter(WaterFauna::make(JELLYFISH, ox, oy, z, unit(mix(jk, 4)) * TWO_PI, 0.85 + 0.45 * unit(mix(jk, 5)), d_off, 0, jk));
                        }
                    }
                }
            } else if w > WATER_Y + 0.5 || sd < -40.0 {
                // Freshwater lake or river habitat.
                let (fx, fy) = world.flow(x, y);
                let fspeed = (fx * fx + fy * fy).sqrt();
                if !spawned_trout && over >= 10.0 && fspeed > 5.0 && (mix(sk, 3) % 100) < 68 {
                    spawned_trout = true;
                    let count = 2 + (mix(sk, 4) % 3);
                    let up_yaw = atan2(-fy as f32, -fx as f32);
                    for i in 0..count {
                        let tk = mix(sk, 80 + i);
                        let ox = x + (unit(mix(tk, 1)) - 0.5) as f64 * 110.0;
                        let oy = y + (unit(mix(tk, 2)) - 0.5) as f64 * 110.0;
                        if has_chunk(world, ox, oy) {
                            let fo = world.water_over(ox, oy);
                            if fo >= 9.0 {
                                let d = (fo as f32 * 0.45).max(5.0).min(24.0);
                                let z = world.water(ox, oy) - d as f64;
                                self.push_critter(WaterFauna::make(TROUT, ox, oy, z, up_yaw, 0.85 + 0.35 * unit(mix(tk, 3)), d, 0, tk));
                            }
                        }
                    }
                } else if !spawned_duck && over >= 10.0 && fspeed < 25.0 && (mix(sk, 3) % 100) < 42 {
                    spawned_duck = true;
                    let count = 2 + (mix(sk, 4) % 2);
                    for i in 0..count {
                        let dk = mix(sk, 100 + i);
                        let ox = x + (unit(mix(dk, 1)) - 0.5) as f64 * 140.0;
                        let oy = y + (unit(mix(dk, 2)) - 0.5) as f64 * 140.0;
                        if has_chunk(world, ox, oy) && world.water_over(ox, oy) >= 8.0 {
                            self.push_critter(WaterFauna::make(DUCK, ox, oy, world.water(ox, oy), unit(mix(dk, 3)) * TWO_PI, 0.9 + 0.2 * unit(mix(dk, 4)), 0.0, dk & 1, dk));
                        }
                    }
                } else if !spawned_shore && over >= -6.0 && over <= 10.0 && (mix(sk, 3) % 100) < 50 {
                    spawned_shore = true;
                    let fcount = 1 + (mix(sk, 4) % 2);
                    for i in 0..fcount {
                        let fk = mix(sk, 120 + i);
                        let ox = x + (unit(mix(fk, 1)) - 0.5) as f64 * 70.0;
                        let oy = y + (unit(mix(fk, 2)) - 0.5) as f64 * 70.0;
                        if has_chunk(world, ox, oy) {
                            let oz = world.surface(ox, oy).max(world.water(ox, oy) - 2.0);
                            self.push_critter(WaterFauna::make(FROG, ox, oy, oz, unit(mix(fk, 3)) * TWO_PI, 0.85 + 0.3 * unit(mix(fk, 4)), 0.0, 0, fk));
                        }
                    }
                    let dcount = 1 + (mix(sk, 5) % 2);
                    for i in 0..dcount {
                        let dk = mix(sk, 140 + i);
                        let ox = x + (unit(mix(dk, 1)) - 0.5) as f64 * 110.0;
                        let oy = y + (unit(mix(dk, 2)) - 0.5) as f64 * 110.0;
                        if has_chunk(world, ox, oy) {
                            let alt = 14.0 + 26.0 * unit(mix(dk, 3));
                            let oz = world.water(ox, oy).max(world.surface(ox, oy)) + alt as f64;
                            self.push_critter(WaterFauna::make(DRAGONFLY, ox, oy, oz, unit(mix(dk, 4)) * TWO_PI, 0.9 + 0.3 * unit(mix(dk, 5)), alt, 0, dk));
                        }
                    }
                }
            }
        }
    }

    pub fn step(&mut self, world: &World, cam: (f64, f64), player: (f64, f64, f64), seconds: f64, dt: f64) {
        if !world.sea {
            if !self.critters.is_empty() || !self.visited.is_empty() {
                self.clear();
            }
            return;
        }
        if world.seed.sh != self.sh {
            self.clear();
            self.sh = world.seed.sh;
        }
        let dt = dt.max(0.0).min(0.08);
        let cx = (cam.0 / 1000.0).floor() as i32;
        let cy = (cam.1 / 1000.0).floor() as i32;
        self.refresh -= dt;
        if self.refresh <= 0.0 {
            self.refresh = 0.45;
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
            for n in 0..self.critters.len() {
                let c = self.critters[n];
                let home = ((c.home.0 / 1000.0).floor() as i32, (c.home.1 / 1000.0).floor() as i32);
                if self.visited.contains(&home) {
                    self.critters[keep] = c;
                    keep += 1;
                }
            }
            self.critters.truncate(keep);
            for j in (cy - 2)..(cy + 3) {
                for i in (cx - 2)..(cx + 3) {
                    if !self.visited.contains(&(i, j)) {
                        self.populate(world, i, j);
                    }
                }
            }
        }
        let t = dt as f32;
        for i in 0..self.critters.len() {
            let mut c = self.critters[i];
            if dist(c.x - cam.0, c.y - cam.1) > VIEW + 600.0 || !has_chunk(world, c.x, c.y) {
                continue;
            }
            let pd = dist(c.x - player.0, c.y - player.1);
            let away = atan2((c.y - player.1) as f32, (c.x - player.0) as f32);
            c.alarm = (c.alarm - t).max(0.0);
            c.timer -= t;
            match c.kind {
                TROUT => {
                    let (fx, fy) = world.flow(c.x, c.y);
                    let fspd = (fx * fx + fy * fy).sqrt();
                    let up_yaw = if fspd > 2.0 { atan2(-fy as f32, -fx as f32) } else { c.goal };
                    if pd < 180.0 {
                        c.alarm = 1.6;
                        c.goal = away;
                    } else if c.alarm <= 0.0 {
                        let weave = 0.25 * sin(seconds as f32 * 1.4 + c.phase * 0.5);
                        c.goal = wrap_angle(up_yaw + weave);
                        // Occasional leap in rapids / flowing pools.
                        if c.leap <= 0.0 && fspd > 18.0 && c.timer <= 0.0 {
                            c.seed = mix(c.seed, 19);
                            c.timer = 2.8 + 4.2 * unit(c.seed);
                            if (mix(c.seed, 2) % 100) < 35 {
                                c.leap = 0.72;
                            }
                        }
                    }
                    let target_spd = if c.alarm > 0.0 { 95.0 } else { 14.0 };
                    c.yaw = wrap_angle(c.yaw + wrap_angle(c.goal - c.yaw).max(-4.0 * t).min(4.0 * t));
                    c.speed += (target_spd - c.speed) * (t * 5.0).min(1.0);
                    c.phase = wrap_angle(c.phase + t * (7.5 + c.speed * 0.14));
                    let nx = c.x + (cos(c.yaw) * c.speed * t) as f64;
                    let ny = c.y + (sin(c.yaw) * c.speed * t) as f64;
                    let move_x = if c.alarm > 0.0 { nx } else { c.home.0 + (c.x - c.home.0) * 0.96 + (cos(c.yaw) * 18.0 * t) as f64 };
                    let move_y = if c.alarm > 0.0 { ny } else { c.home.1 + (c.y - c.home.1) * 0.96 + (sin(c.yaw) * 18.0 * t) as f64 };
                    if has_chunk(world, move_x, move_y) && world.water_over(move_x, move_y) >= 8.0 {
                        c.x = move_x;
                        c.y = move_y;
                    } else {
                        c.goal = wrap_angle(c.yaw + PI * 0.8);
                    }
                    let w = world.water(c.x, c.y);
                    let bed = world.surface(c.x, c.y);
                    if c.leap > 0.0 {
                        c.leap = (c.leap - t).max(0.0);
                        let p = 1.0 - c.leap / 0.72;
                        let arc = 4.0 * p * (1.0 - p);
                        c.z = w - 4.0 + 38.0 * arc as f64;
                        c.pitch = (1.0 - 2.0 * p) * 0.75;
                    } else {
                        c.z = (w - c.depth_off as f64).max(bed + 4.0).min(w - 4.0);
                        c.pitch = 0.0;
                    }
                }
                DUCK => {
                    if pd < 260.0 {
                        c.alarm = 2.0;
                        c.goal = away;
                    } else if c.timer <= 0.0 {
                        c.seed = mix(c.seed, 29);
                        c.timer = 2.0 + 4.0 * unit(c.seed);
                        c.goal = if dist(c.x - c.home.0, c.y - c.home.1) > 420.0 {
                            atan2((c.home.1 - c.y) as f32, (c.home.0 - c.x) as f32)
                        } else {
                            wrap_angle(c.yaw + (unit(mix(c.seed, 3)) - 0.5) * 2.2)
                        };
                    }
                    let target_spd = if c.alarm > 0.0 { 52.0 } else { 18.0 };
                    c.yaw = wrap_angle(c.yaw + wrap_angle(c.goal - c.yaw).max(-1.8 * t).min(1.8 * t));
                    c.speed += (target_spd - c.speed) * (t * 3.0).min(1.0);
                    c.phase = wrap_angle(c.phase + t * (2.6 + c.speed * 0.06));
                    let nx = c.x + (cos(c.yaw) * c.speed * t) as f64;
                    let ny = c.y + (sin(c.yaw) * c.speed * t) as f64;
                    if has_chunk(world, nx, ny) && world.water_over(nx, ny) >= 6.0 {
                        c.x = nx;
                        c.y = ny;
                    } else {
                        c.goal = wrap_angle(c.yaw + PI * 0.85);
                        c.speed *= 0.4;
                    }
                    let over = world.water_over(c.x, c.y);
                    let open = world.openness(c.x, c.y);
                    c.z = world.water(c.x, c.y) + waves::height(c.x, c.y, seconds, over, open);
                    c.pitch = 0.06 * sin(c.phase);
                }
                FROG => {
                    if pd < 220.0 && c.alarm <= 0.0 {
                        c.alarm = 1.6;
                        c.goal = away;
                        c.leap = 0.5;
                    }
                    if c.alarm > 0.0 && c.leap <= 0.0 {
                        c.leap = 0.46;
                    }
                    if c.leap > 0.0 {
                        c.leap = (c.leap - t).max(0.0);
                        c.yaw = wrap_angle(c.yaw + wrap_angle(c.goal - c.yaw).max(-5.0 * t).min(5.0 * t));
                        let nx = c.x + (cos(c.yaw) * 62.0 * t) as f64;
                        let ny = c.y + (sin(c.yaw) * 62.0 * t) as f64;
                        if has_chunk(world, nx, ny) {
                            c.x = nx;
                            c.y = ny;
                        }
                        let p = 1.0 - c.leap / 0.48;
                        let arc = (4.0 * p * (1.0 - p)).max(0.0);
                        let base = world.surface(c.x, c.y).max(world.water(c.x, c.y) - 2.0);
                        c.z = base + 14.0 * arc as f64;
                        c.pitch = (1.0 - 2.0 * p) * 0.45;
                    } else {
                        c.z = world.surface(c.x, c.y).max(world.water(c.x, c.y) - 2.0);
                        c.pitch = 0.12;
                    }
                    c.phase = wrap_angle(c.phase + t * 2.2);
                }
                DRAGONFLY => {
                    if c.timer <= 0.0 {
                        c.seed = mix(c.seed, 37);
                        c.timer = 0.7 + 1.8 * unit(c.seed);
                        c.speed = if (mix(c.seed, 2) % 3) == 0 { 8.0 } else { 78.0 };
                        c.goal = if dist(c.x - c.home.0, c.y - c.home.1) > 260.0 {
                            atan2((c.home.1 - c.y) as f32, (c.home.0 - c.x) as f32)
                        } else {
                            unit(mix(c.seed, 3)) * TWO_PI
                        };
                        c.depth_off = 14.0 + 28.0 * unit(mix(c.seed, 4));
                    }
                    c.yaw = wrap_angle(c.yaw + wrap_angle(c.goal - c.yaw).max(-6.0 * t).min(6.0 * t));
                    c.phase = wrap_angle(c.phase + t * 42.0);
                    let nx = c.x + (cos(c.yaw) * c.speed * t) as f64;
                    let ny = c.y + (sin(c.yaw) * c.speed * t) as f64;
                    if has_chunk(world, nx, ny) {
                        c.x = nx;
                        c.y = ny;
                    }
                    let floor = world.water(c.x, c.y).max(world.surface(c.x, c.y));
                    let target_z = floor + c.depth_off as f64 + 3.5 * sin(seconds as f32 * 3.0 + c.phase * 0.1) as f64;
                    c.z += (target_z - c.z) * (t * 4.0).min(1.0) as f64;
                    c.pitch = 0.0;
                }
                SEA_FISH => {
                    // Coordinated shoal heading with gentle individual weave and scatter when player approaches.
                    let st = seconds as f32;
                    let s_phase = (c.school & 1023) as f32 * 0.00614;
                    let shoal_yaw = s_phase + st * 0.24 + 0.55 * sin(st * 0.17 + s_phase);
                    if pd < 230.0 {
                        c.alarm = 1.5;
                        c.goal = away;
                    } else if c.alarm <= 0.0 {
                        let weave = 0.22 * sin(st * 1.9 + c.phase * 0.4);
                        c.goal = wrap_angle(shoal_yaw + weave);
                        if dist(c.x - c.home.0, c.y - c.home.1) > 480.0 {
                            c.goal = atan2((c.home.1 - c.y) as f32, (c.home.0 - c.x) as f32);
                        }
                    }
                    let target_spd = if c.alarm > 0.0 { 118.0 } else { 42.0 };
                    c.yaw = wrap_angle(c.yaw + wrap_angle(c.goal - c.yaw).max(-3.6 * t).min(3.6 * t));
                    c.speed += (target_spd - c.speed) * (t * 4.5).min(1.0);
                    c.phase = wrap_angle(c.phase + t * (6.5 + c.speed * 0.10));
                    let nx = c.x + (cos(c.yaw) * c.speed * t) as f64;
                    let ny = c.y + (sin(c.yaw) * c.speed * t) as f64;
                    if has_chunk(world, nx, ny) && world.water_over(nx, ny) >= 18.0 {
                        c.x = nx;
                        c.y = ny;
                    } else {
                        c.goal = wrap_angle(c.yaw + PI * 0.75);
                    }
                    let w = world.water(c.x, c.y);
                    let bed = world.surface(c.x, c.y);
                    c.z = (w - c.depth_off as f64).max(bed + 6.0).min(w - 7.0);
                    c.pitch = 0.0;
                }
                RAY => {
                    if c.timer <= 0.0 {
                        c.seed = mix(c.seed, 41);
                        c.timer = 3.0 + 4.0 * unit(c.seed);
                        c.goal = if dist(c.x - c.home.0, c.y - c.home.1) > 600.0 {
                            atan2((c.home.1 - c.y) as f32, (c.home.0 - c.x) as f32)
                        } else {
                            wrap_angle(c.yaw + (unit(mix(c.seed, 2)) - 0.5) * 1.4)
                        };
                    }
                    c.yaw = wrap_angle(c.yaw + wrap_angle(c.goal - c.yaw).max(-0.9 * t).min(0.9 * t));
                    c.speed = 32.0;
                    c.phase = wrap_angle(c.phase + t * 2.1);
                    let nx = c.x + (cos(c.yaw) * c.speed * t) as f64;
                    let ny = c.y + (sin(c.yaw) * c.speed * t) as f64;
                    if has_chunk(world, nx, ny) && world.water_over(nx, ny) >= 30.0 {
                        c.x = nx;
                        c.y = ny;
                    } else {
                        c.goal = wrap_angle(c.yaw + PI * 0.8);
                    }
                    let bed = world.surface(c.x, c.y);
                    let w = world.water(c.x, c.y);
                    c.z = (bed + c.depth_off as f64).min(w - 14.0);
                    c.pitch = 0.04 * sin(c.phase);
                }
                TURTLE => {
                    if c.timer <= 0.0 {
                        c.seed = mix(c.seed, 53);
                        c.timer = 3.5 + 4.5 * unit(c.seed);
                        c.goal = if dist(c.x - c.home.0, c.y - c.home.1) > 580.0 {
                            atan2((c.home.1 - c.y) as f32, (c.home.0 - c.x) as f32)
                        } else {
                            wrap_angle(c.yaw + (unit(mix(c.seed, 2)) - 0.5) * 1.2)
                        };
                    }
                    c.yaw = wrap_angle(c.yaw + wrap_angle(c.goal - c.yaw).max(-0.65 * t).min(0.65 * t));
                    c.speed = 20.0;
                    c.phase = wrap_angle(c.phase + t * 1.6);
                    let nx = c.x + (cos(c.yaw) * c.speed * t) as f64;
                    let ny = c.y + (sin(c.yaw) * c.speed * t) as f64;
                    if has_chunk(world, nx, ny) && world.water_over(nx, ny) >= 40.0 {
                        c.x = nx;
                        c.y = ny;
                    } else {
                        c.goal = wrap_angle(c.yaw + PI * 0.8);
                    }
                    let w = world.water(c.x, c.y);
                    let bed = world.surface(c.x, c.y);
                    let bob = 0.5 + 0.5 * sin(seconds as f32 * 0.22 + (c.seed & 255) as f32 * 0.025);
                    let min_z = bed + 20.0;
                    let max_z = w - 12.0;
                    c.z = min_z + (max_z - min_z).max(0.0) * bob as f64;
                    c.pitch = 0.14 * cos(seconds as f32 * 0.22 + (c.seed & 255) as f32 * 0.025);
                }
                CRAB => {
                    // Scuttles sideways perpendicular to its facing yaw, darting toward the surf when startled.
                    if pd < 240.0 {
                        c.alarm = 1.8;
                        let sd_dir = world.seed.island > 0;
                        if sd_dir {
                            let to_sea = atan2(c.y as f32, c.x as f32);
                            c.goal = wrap_angle(to_sea - PI * 0.5);
                        } else {
                            c.goal = wrap_angle(away - PI * 0.5);
                        }
                    } else if c.timer <= 0.0 {
                        c.seed = mix(c.seed, 61);
                        c.timer = 1.0 + 2.6 * unit(c.seed);
                        c.speed = if (mix(c.seed, 2) % 3) == 0 { 0.0 } else { 22.0 };
                        c.goal = wrap_angle(c.yaw + (unit(mix(c.seed, 3)) - 0.5) * 2.0);
                    }
                    let spd = if c.alarm > 0.0 { 46.0 } else { c.speed };
                    c.yaw = wrap_angle(c.yaw + wrap_angle(c.goal - c.yaw).max(-3.0 * t).min(3.0 * t));
                    if spd > 1.0 {
                        c.phase = wrap_angle(c.phase + t * (9.0 + spd * 0.2));
                        let side_yaw = c.yaw + PI * 0.5;
                        let nx = c.x + (cos(side_yaw) * spd * t) as f64;
                        let ny = c.y + (sin(side_yaw) * spd * t) as f64;
                        if has_chunk(world, nx, ny) {
                            let over = world.water_over(nx, ny);
                            if over >= -16.0 && over <= 24.0 {
                                c.x = nx;
                                c.y = ny;
                            } else {
                                c.goal = wrap_angle(c.yaw + PI);
                            }
                        }
                    }
                    c.z = world.surface(c.x, c.y) + 0.5;
                    c.pitch = 0.0;
                }
                _ => {
                    // JELLYFISH: rhythmic bell pulse drifting in mid-water column.
                    c.phase = wrap_angle(c.phase + t * 1.45);
                    let pulse = sin(c.phase).max(0.0);
                    let w = world.water(c.x, c.y);
                    let bed = world.surface(c.x, c.y);
                    let drift_x = c.x + (cos(c.yaw) * 4.5 * t) as f64;
                    let drift_y = c.y + (sin(c.yaw) * 4.5 * t) as f64;
                    if has_chunk(world, drift_x, drift_y) && world.water_over(drift_x, drift_y) >= 45.0 {
                        c.x = drift_x;
                        c.y = drift_y;
                    }
                    let mid = (w - c.depth_off as f64).max(bed + 16.0).min(w - 14.0);
                    c.z = mid + 4.5 * pulse as f64;
                    c.pitch = 0.08 * sin(seconds as f32 * 0.5 + c.yaw);
                }
            }
            self.critters[i] = c;
        }
    }

    pub fn draw(&self, ox: f64, oy: f64, out: &mut Batch) {
        out.mat = MAT_PLAIN;
        for c in self.critters.iter() {
            if c.kind == DRAGONFLY || dist(c.x - ox - 500.0, c.y - oy - 500.0) < 120000.0 {
                draw_critter(out, c, ox, oy);
            }
        }
    }
}

fn draw_critter(b: &mut Batch, c: &Critter, ox: f64, oy: f64) {
    let base = Local::new(c.x - ox, c.y - oy, c.z, c.yaw);
    let f = if c.pitch != 0.0 { base.tilt(base.origin, c.pitch) } else { base };
    let s = c.size;
    match c.kind {
        TROUT => draw_fish(b, &f, s * 1.15, c.phase, Color::rgb(72, 92, 68), Color::rgb(168, 178, 152), Color::rgb(122, 134, 108)),
        SEA_FISH => draw_fish(b, &f, s * 0.92, c.phase, Color::rgb(52, 82, 104), Color::rgb(174, 190, 198), Color::rgb(104, 132, 150)),
        DUCK => draw_duck(b, &f, s, c.phase, c.school == 0),
        FROG => draw_frog(b, &f, s),
        DRAGONFLY => draw_dragonfly(b, &f, s, c.phase),
        RAY => draw_ray(b, &f, s, c.phase),
        TURTLE => draw_turtle(b, &f, s, c.phase),
        CRAB => draw_crab(b, &f, s, c.phase),
        _ => draw_jellyfish(b, &f, s, c.phase, (c.seed & 1) == 0),
    }
}

fn draw_fish(b: &mut Batch, f: &Local, s: f32, phase: f32, back: Color, belly: Color, fin: Color) {
    let wag = sin(phase) * 2.2 * s;
    let nose = f.at(9.0 * s, 0.0, 0.0);
    let mid_t = f.at(1.0 * s, 2.7 * s, 0.0);
    let mid_b = f.at(1.0 * s, -2.5 * s, 0.0);
    let mid_l = f.at(1.0 * s, 0.0, -1.9 * s);
    let mid_r = f.at(1.0 * s, 0.0, 1.9 * s);
    let ped = f.at(-7.5 * s, 0.0, wag * 0.55);
    let tail_t = f.at(-12.5 * s, 3.0 * s, wag);
    let tail_b = f.at(-12.5 * s, -3.0 * s, wag);
    let c = f.at(0.5 * s, 0.0, 0.0);
    tri_pts(b, nose, mid_t, mid_l, c, back);
    tri_pts(b, nose, mid_r, mid_t, c, back);
    tri_pts(b, nose, mid_l, mid_b, c, belly);
    tri_pts(b, nose, mid_b, mid_r, c, belly);
    tri_pts(b, ped, mid_l, mid_t, c, back);
    tri_pts(b, ped, mid_t, mid_r, c, back);
    tri_pts(b, ped, mid_b, mid_l, c, belly);
    tri_pts(b, ped, mid_r, mid_b, c, belly);
    double_tri(b, ped, tail_t, tail_b, fin);
    double_tri(b, f.at(2.0 * s, 2.3 * s, 0.0), f.at(-3.2 * s, 4.4 * s, wag * 0.15), f.at(-3.6 * s, 1.5 * s, 0.0), fin);
}

fn draw_duck(b: &mut Batch, f: &Local, s: f32, phase: f32, drake: bool) {
    let body = if drake { Color::rgb(138, 128, 114) } else { Color::rgb(112, 92, 68) };
    let head = if drake { Color::rgb(34, 86, 56) } else { Color::rgb(104, 84, 62) };
    let bill = Color::rgb(198, 152, 46);
    let bob = sin(phase) * 0.35 * s;
    f.oval(b, f.at(0.0, 2.8 * s + bob, 0.0), 8.5 * s, 3.6 * s, 4.6 * s, body);
    f.oval(b, f.at(6.5 * s, 7.2 * s + bob, 0.0), 3.1 * s, 2.7 * s, 2.5 * s, head);
    // bill
    let b0 = f.at(9.0 * s, 6.9 * s + bob, -1.1 * s);
    let b1 = f.at(9.0 * s, 6.9 * s + bob, 1.1 * s);
    let b2 = f.at(12.2 * s, 6.4 * s + bob, 0.0);
    double_tri(b, b0, b1, b2, bill);
    // tail tuft
    let t0 = f.at(-7.5 * s, 3.4 * s + bob, -1.8 * s);
    let t1 = f.at(-7.5 * s, 3.4 * s + bob, 1.8 * s);
    let t2 = f.at(-11.2 * s, 5.2 * s + bob, 0.0);
    double_tri(b, t0, t1, t2, body);
}

fn draw_frog(b: &mut Batch, f: &Local, s: f32) {
    let green = Color::rgb(68, 108, 48);
    let belly = Color::rgb(154, 168, 108);
    f.oval(b, f.at(0.0, 1.9 * s, 0.0), 4.0 * s, 1.9 * s, 3.2 * s, green);
    f.oval(b, f.at(2.6 * s, 2.2 * s, 0.0), 2.1 * s, 1.5 * s, 2.4 * s, belly);
    for side in [-1.0f32, 1.0] {
        double_tri(b, f.at(-2.0 * s, 1.8 * s, side * 2.4 * s), f.at(-4.5 * s, 2.2 * s, side * 4.8 * s), f.at(-5.2 * s, 0.6 * s, side * 2.8 * s), green);
    }
}

fn draw_dragonfly(b: &mut Batch, f: &Local, s: f32, phase: f32) {
    let body = Color::rgb(38, 148, 164);
    let wing = Color::rgb(186, 214, 218);
    let flap = sin(phase) * 2.4 * s;
    f.oval(b, f.at(0.0, 0.0, 0.0), 5.6 * s, 0.65 * s, 0.7 * s, body);
    for side in [-1.0f32, 1.0] {
        double_tri(b, f.at(1.8 * s, 0.4 * s, 0.0), f.at(0.2 * s, 0.6 * s + flap, side * 7.8 * s), f.at(-0.6 * s, 0.4 * s, 0.0), wing);
        double_tri(b, f.at(0.4 * s, 0.3 * s, 0.0), f.at(-1.8 * s, 0.5 * s - flap * 0.8, side * 6.8 * s), f.at(-2.2 * s, 0.3 * s, 0.0), wing);
    }
}

fn draw_ray(b: &mut Batch, f: &Local, s: f32, phase: f32) {
    let top = Color::rgb(74, 84, 68);
    let belly = Color::rgb(162, 164, 148);
    let wave = sin(phase) * 3.2 * s;
    let tip = f.at(15.0 * s, 0.0, 0.0);
    let ridge = f.at(1.0 * s, 3.0 * s, 0.0);
    let under = f.at(1.0 * s, -1.6 * s, 0.0);
    let tail0 = f.at(-14.0 * s, 0.2 * s, 0.0);
    let tail1 = f.at(-34.0 * s, -0.5 * s, sin(phase - 0.9) * 3.0 * s);
    let wl = f.at(-1.0 * s, wave, -24.0 * s);
    let wr = f.at(-1.0 * s, wave, 24.0 * s);
    let c = f.at(0.0, 0.2 * s, 0.0);
    tri_pts(b, tip, ridge, wl, c, top);
    tri_pts(b, tip, wr, ridge, c, top);
    tri_pts(b, tail0, wl, ridge, c, top);
    tri_pts(b, tail0, ridge, wr, c, top);
    tri_pts(b, tip, wl, under, c, belly);
    tri_pts(b, tip, under, wr, c, belly);
    tri_pts(b, tail0, under, wl, c, belly);
    tri_pts(b, tail0, wr, under, c, belly);
    double_tri(b, tail0, f.at(-12.0 * s, 0.8 * s, 1.4 * s), tail1, top);
}

fn draw_turtle(b: &mut Batch, f: &Local, s: f32, phase: f32) {
    let shell = Color::rgb(68, 78, 48);
    let skin = Color::rgb(98, 108, 72);
    let sweep = sin(phase) * 3.4 * s;
    f.oval(b, f.at(0.0, 1.2 * s, 0.0), 14.5 * s, 5.2 * s, 11.5 * s, shell);
    f.oval(b, f.at(16.0 * s, 0.8 * s, 0.0), 4.6 * s, 3.0 * s, 3.4 * s, skin);
    for side in [-1.0f32, 1.0] {
        double_tri(
            b,
            f.at(7.0 * s, -0.4 * s, side * 9.0 * s),
            f.at(2.5 * s + sweep, -1.6 * s, side * 23.0 * s),
            f.at(-2.0 * s, -0.6 * s, side * 10.0 * s),
            skin,
        );
        double_tri(
            b,
            f.at(-9.0 * s, -0.6 * s, side * 7.5 * s),
            f.at(-17.5 * s, -1.2 * s, side * 14.5 * s),
            f.at(-13.5 * s, -0.6 * s, side * 5.0 * s),
            skin,
        );
    }
}

fn draw_crab(b: &mut Batch, f: &Local, s: f32, phase: f32) {
    let shell = Color::rgb(138, 66, 44);
    let leg = Color::rgb(156, 86, 56);
    f.oval(b, f.at(0.0, 2.2 * s, 0.0), 4.8 * s, 2.2 * s, 6.2 * s, shell);
    for side in [-1.0f32, 1.0] {
        // Claws in front.
        double_tri(b, f.at(3.5 * s, 2.0 * s, side * 4.2 * s), f.at(7.6 * s, 2.4 * s, side * 6.8 * s), f.at(6.8 * s, 1.2 * s, side * 3.0 * s), shell);
        // Three walking legs per side.
        for k in 0..3 {
            let off = (k as f32 - 1.0) * 2.2 * s;
            let lift = sin(phase + k as f32 * 1.4 + side) * 0.9 * s;
            double_tri(b, f.at(off, 1.8 * s, side * 5.2 * s), f.at(off, 0.3 * s + lift, side * 10.2 * s), f.at(off + 1.0 * s, 1.6 * s, side * 5.0 * s), leg);
        }
    }
}

fn draw_jellyfish(b: &mut Batch, f: &Local, s: f32, phase: f32, warm: bool) {
    let bell = if warm { Color::rgb(206, 152, 118) } else { Color::rgb(174, 154, 198) };
    let tent = if warm { Color::rgb(184, 118, 92) } else { Color::rgb(142, 124, 168) };
    let flare = 1.0 + 0.16 * sin(phase);
    let r = 8.5 * s * flare;
    let apex = f.at(0.0, 7.5 * s, 0.0);
    let c = f.at(0.0, 2.5 * s, 0.0);
    let sides = 6usize;
    let mut ring = [Vec3::ZERO; 6];
    for k in 0..sides {
        let a = (k as f32) * TWO_PI / (sides as f32);
        ring[k] = f.at(cos(a) * r, 0.0, sin(a) * r);
    }
    for k in 0..sides {
        let k1 = (k + 1) % sides;
        tri_pts(b, apex, ring[k], ring[k1], c, bell);
        // Trailing tentacle ribbon under each bell rim corner.
        let sway = sin(phase - 0.8 + k as f32) * 3.0 * s;
        let tip = f.at(cos((k as f32) * TWO_PI / 6.0) * r * 0.65 + sway, -19.0 * s, sin((k as f32) * TWO_PI / 6.0) * r * 0.65);
        double_quad(b, ring[k], ring[k1], tip + Vec3::new(0.0, 0.0, 0.008 * s), tip, tent);
    }
}
