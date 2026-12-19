// game::world - asteroids, bullets, particles and dust, all stored relative to the ship
// (the ship is always at the origin of the world cube; positions wrap toroidally).

use fang::color::Color;
use fang::math::{clamp, Vec3, TWO_PI};
use fang::rng::Rng;
use crate::game::tune;

pub const ROCK_COLORS: [Color; 6] = [
    Color { r: 150, g: 148, b: 145 },
    Color { r: 118, g: 118, b: 128 },
    Color { r: 156, g: 124, b: 94 },
    Color { r: 128, g: 98, b: 76 },
    Color { r: 172, g: 160, b: 138 },
    Color { r: 104, g: 100, b: 98 },
];

// Wraps a coordinate into [-CUBE/2, CUBE/2).
pub fn wrap1(v: f32) -> f32 {
    v - tune::CUBE * (v / tune::CUBE + 0.5).floor()
}

pub fn wrap3(v: Vec3) -> Vec3 {
    Vec3::new(wrap1(v.x), wrap1(v.y), wrap1(v.z))
}

fn wrap_dust(v: f32) -> f32 {
    v - tune::DUST_CUBE * (v / tune::DUST_CUBE + 0.5).floor()
}

#[derive(Clone, Copy)]
pub struct Asteroid {
    pub pos: Vec3, // relative to the ship
    pub vel: Vec3, // world velocity
    pub size: usize, // 0 large, 1 medium, 2 small
    pub variant: usize,
    pub radius: f32,
    pub axis: Vec3,
    pub angle: f32,
    pub spin: f32,
    pub color: Color,
    pub flash: f32,
}

#[derive(Clone, Copy)]
pub struct Bullet {
    pub pos: Vec3,
    pub vel: Vec3,
    pub life: f32,
}

#[derive(Clone, Copy)]
pub struct Particle {
    pub pos: Vec3,
    pub vel: Vec3,
    pub life: f32,
    pub max_life: f32,
    pub c0: Color, // colour when fresh
    pub c1: Color, // colour when about to die
    pub size: i32,
}

pub struct World {
    pub rng: Rng,
    pub asteroids: Vec<Asteroid>,
    pub bullets: Vec<Bullet>,
    pub particles: Vec<Particle>,
    pub next_particle: usize,
    pub dust: Vec<Vec3>,
}

impl World {
    pub fn new(seed: u32) -> World {
        let mut rng = Rng::new(seed);
        let mut dust: Vec<Vec3> = Vec::new();
        let h = tune::DUST_CUBE * 0.5;
        for _i in 0..tune::DUST_COUNT {
            dust.push(Vec3::new(rng.range(-h, h), rng.range(-h, h), rng.range(-h, h)));
        }
        World {
            rng: rng,
            asteroids: Vec::new(),
            bullets: Vec::new(),
            particles: Vec::new(),
            next_particle: 0,
            dust: dust,
        }
    }

    pub fn reset(&mut self) {
        self.asteroids = Vec::new();
        self.bullets = Vec::new();
        self.particles = Vec::new();
        self.next_particle = 0;
    }

    pub fn add_asteroid(&mut self, pos: Vec3, vel: Vec3, size: usize) {
        let jitter = self.rng.range(0.88, 1.12);
        let axis = self.rng.unit_vec3();
        let spin = self.rng.range(-0.8, 0.8) * (1.0 + (size as f32) * 0.7);
        let variant = (self.rng.next_u32() % (tune::ROCK_VARIANTS as u32)) as usize;
        let ci = (self.rng.next_u32() % 6) as usize;
        let shade = self.rng.range(0.82, 1.08);
        let angle = self.rng.range(0.0, TWO_PI);
        self.asteroids.push(Asteroid {
            pos: pos,
            vel: vel,
            size: size,
            variant: variant,
            radius: tune::ROCK_R[size] * jitter,
            axis: axis,
            angle: angle,
            spin: spin,
            color: ROCK_COLORS[ci].scaled(shade),
            flash: 0.0,
        });
    }

    // Spawns `count` large asteroids, never close to the ship (which sits at the origin).
    pub fn spawn_wave(&mut self, count: usize) {
        let h = tune::CUBE * 0.5;
        for _i in 0..count {
            let mut pos = Vec3::new(0.0, 0.0, -tune::SPAWN_CLEAR - 5.0);
            let mut tries = 0;
            while tries < 30 {
                let p = Vec3::new(
                    self.rng.range(-h, h),
                    self.rng.range(-h, h),
                    self.rng.range(-h, h),
                );
                if wrap3(p).length() > tune::SPAWN_CLEAR {
                    pos = p;
                    break;
                }
                tries += 1;
            }
            let dir = self.rng.unit_vec3();
            let speed = self.rng.range(2.0, 6.0);
            self.add_asteroid(pos, dir * speed, 0);
        }
    }

    // Title-screen scenery: asteroids drifting at moderate range around the origin.
    pub fn spawn_near(&mut self, count: usize, near: f32, far: f32) {
        for i in 0..count {
            let dir = self.rng.unit_vec3();
            let dist = self.rng.range(near, far);
            let vdir = self.rng.unit_vec3();
            let speed = self.rng.range(1.5, 4.0);
            let size = if i % 4 == 3 { 1 } else { 0 };
            self.add_asteroid(dir * dist, vdir * speed, size);
        }
    }

    pub fn add_particle(&mut self, p: Particle) {
        if self.particles.len() < tune::MAX_PARTICLES {
            self.particles.push(p);
        } else {
            let i = self.next_particle % tune::MAX_PARTICLES;
            self.particles[i] = p;
            self.next_particle = (i + 1) % tune::MAX_PARTICLES;
        }
    }

    // Debris/spark burst at `pos` (ship-relative) moving with `base_vel`.
    pub fn burst(&mut self, pos: Vec3, base: Color, count: usize, speed: f32, life: f32, base_vel: Vec3) {
        for i in 0..count {
            let dir = self.rng.unit_vec3();
            let spd = speed * self.rng.range(0.25, 1.0);
            let l = life * self.rng.range(0.5, 1.0);
            let spark = i % 3 == 0;
            let c0 = if spark { Color::rgb(255, 220, 140) } else { base.mix(Color::WHITE, 0.35) };
            let c1 = if spark { Color::rgb(190, 50, 20) } else { base.scaled(0.25) };
            let size = if i % 5 == 0 { 2 } else { 1 };
            let off = self.rng.range(0.0, 0.8);
            self.add_particle(Particle {
                pos: pos + dir * off,
                vel: base_vel + dir * spd,
                life: l,
                max_life: l,
                c0: c0,
                c1: c1,
                size: size,
            });
        }
    }

    pub fn add_bullet(&mut self, pos: Vec3, vel: Vec3) {
        self.bullets.push(Bullet { pos: pos, vel: vel, life: tune::BULLET_LIFE });
    }

    // Removes asteroid `idx`, spawning an explosion and (for large/medium) 2-3 children.
    pub fn destroy(&mut self, idx: usize, push: Vec3) {
        let a = self.asteroids[idx];
        let last = self.asteroids.len() - 1;
        self.asteroids[idx] = self.asteroids[last];
        self.asteroids.pop();
        let counts: [usize; 3] = [34, 20, 10];
        let speeds: [f32; 3] = [16.0, 11.0, 8.0];
        let lives: [f32; 3] = [1.3, 1.0, 0.8];
        self.burst(a.pos, a.color, counts[a.size], speeds[a.size], lives[a.size], a.vel);
        if a.size < 2 {
            let n = 2 + (self.rng.next_u32() % 2) as usize;
            for _k in 0..n {
                let dir = self.rng.unit_vec3();
                let pos = a.pos + dir * (a.radius * 0.45);
                let fly = self.rng.range(5.0, 11.0);
                let vel = a.vel + dir * fly + push * 2.0;
                self.add_asteroid(pos, vel, a.size + 1);
                let li = self.asteroids.len() - 1;
                self.asteroids[li].flash = 0.2;
            }
        }
    }

    // Integrates everything for one frame. Positions stay ship-relative, so the ship's own
    // velocity is subtracted from all world velocities.
    pub fn update(&mut self, dt: f32, ship_vel: Vec3) {
        for i in 0..self.asteroids.len() {
            let a = self.asteroids[i];
            self.asteroids[i].pos = wrap3(a.pos + (a.vel - ship_vel) * dt);
            self.asteroids[i].angle = a.angle + a.spin * dt;
            if a.flash > 0.0 {
                self.asteroids[i].flash = a.flash - dt;
            }
        }
        let mut i = 0usize;
        while i < self.bullets.len() {
            let b = self.bullets[i];
            let life = b.life - dt;
            if life <= 0.0 {
                let last = self.bullets.len() - 1;
                self.bullets[i] = self.bullets[last];
                self.bullets.pop();
            } else {
                self.bullets[i].pos = wrap3(b.pos + (b.vel - ship_vel) * dt);
                self.bullets[i].life = life;
                i += 1;
            }
        }
        let mut i = 0usize;
        while i < self.particles.len() {
            let p = self.particles[i];
            let life = p.life - dt;
            if life <= 0.0 {
                let last = self.particles.len() - 1;
                self.particles[i] = self.particles[last];
                self.particles.pop();
            } else {
                self.particles[i].pos = p.pos + (p.vel - ship_vel) * dt;
                self.particles[i].vel = p.vel * (1.0 - 0.6 * dt);
                self.particles[i].life = life;
                i += 1;
            }
        }
        for i in 0..self.dust.len() {
            let d = self.dust[i] - ship_vel * dt;
            self.dust[i] = Vec3::new(wrap_dust(d.x), wrap_dust(d.y), wrap_dust(d.z));
        }
    }

    // Swept bullet-vs-asteroid tests. Returns the score earned.
    pub fn collide_bullets(&mut self, dt: f32) -> u32 {
        let mut gained = 0u32;
        let mut i = 0usize;
        while i < self.bullets.len() {
            let b = self.bullets[i];
            let mut hit: Option<usize> = None;
            for j in 0..self.asteroids.len() {
                let a = self.asteroids[j];
                let d1 = wrap3(b.pos - a.pos);
                let seg = (b.vel - a.vel) * dt;
                let d0 = d1 - seg;
                let l2 = seg.length_sq();
                let mut t = 0.0;
                if l2 > 1.0e-8 {
                    t = clamp(-d0.dot(seg) / l2, 0.0, 1.0);
                }
                let c = d0 + seg * t;
                let rr = a.radius * 0.95 + 0.5;
                if c.length_sq() < rr * rr {
                    hit = Some(j);
                    break;
                }
            }
            if let Some(j) = hit {
                let a = self.asteroids[j];
                gained += tune::ROCK_SCORE[a.size];
                let push = (b.vel - a.vel).normalized();
                self.burst(b.pos, Color::rgb(255, 230, 170), 6, 9.0, 0.35, a.vel);
                let last = self.bullets.len() - 1;
                self.bullets[i] = self.bullets[last];
                self.bullets.pop();
                self.destroy(j, push);
            } else {
                i += 1;
            }
        }
        gained
    }

    // Index of an asteroid touching the ship (at the origin), if any.
    pub fn ship_collision(&self) -> Option<usize> {
        for j in 0..self.asteroids.len() {
            let a = self.asteroids[j];
            let r = a.radius * 0.85 + tune::SHIP_RADIUS;
            if a.pos.length_sq() < r * r {
                return Some(j);
            }
        }
        None
    }

    // Nearest asteroid: (relative position, distance, index).
    pub fn nearest(&self) -> Option<(Vec3, f32, usize)> {
        let mut best = -1i32;
        let mut best_d = 1.0e12f32;
        for j in 0..self.asteroids.len() {
            let d = self.asteroids[j].pos.length_sq();
            if d < best_d {
                best_d = d;
                best = j as i32;
            }
        }
        if best < 0 {
            return None;
        }
        let a = self.asteroids[best as usize];
        Some((a.pos, best_d.sqrt(), best as usize))
    }

    // Shoves asteroids out of a clear radius around the ship (used on respawn).
    pub fn push_away(&mut self, clear: f32) {
        for j in 0..self.asteroids.len() {
            let a = self.asteroids[j];
            let lim = clear + a.radius;
            let l = a.pos.length();
            if l < lim {
                let mut dir = Vec3::new(0.0, 0.0, -1.0);
                if l > 1.0e-3 {
                    dir = a.pos * (1.0 / l);
                }
                self.asteroids[j].pos = dir * lim;
            }
        }
    }
}
