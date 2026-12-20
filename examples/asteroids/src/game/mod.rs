// game - Fang Asteroids: a 3D asteroids game on the Fang software engine.
//
// The ship always sits at the origin of a toroidal world cube; every other object stores its
// position relative to the ship and is wrapped each frame (see world.rs).

mod hud;
mod tune;
mod world;

use fang::color::Color;
use fang::font;
use fang::host::{Host, Input};
use fang::math::{clamp, Mat4, Quat, Vec3};
use fang::mesh;
use fang::mesh::Mesh;
use fang::render::Renderer;
use crate::game::world::{Particle, World};

const BG: Color = Color { r: 5, g: 7, b: 17 };

#[derive(Clone, Copy)]
enum Mode {
    Title,
    Playing,
    GameOver,
}

fn nlerp(a: Quat, b: Quat, t: f32) -> Quat {
    let mut s = 1.0;
    if a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w < 0.0 {
        s = -1.0;
    }
    Quat::new(
        a.x + (b.x * s - a.x) * t,
        a.y + (b.y * s - a.y) * t,
        a.z + (b.z * s - a.z) * t,
        a.w + (b.w * s - a.w) * t,
    )
    .normalized()
}

struct Game {
    r: Renderer,
    world: World,
    rocks: Vec<Mesh>,
    ship_mesh: Mesh,
    star_dir: Vec<Vec3>,
    star_col: Vec<Color>,
    star_size: Vec<i32>,

    mode: Mode,
    t: f32,

    // ship
    vel: Vec3,
    q: Quat,
    cam_q: Quat,
    yaw_rate: f32,
    pitch_rate: f32,
    bank: f32,
    alive: bool,
    thrusting: bool,
    invuln: f32,
    fire_cd: f32,
    gun: bool,
    respawn_t: f32,

    // game state
    score: u32,
    best: u32,
    lives: i32,
    wave: u32,
    wave_timer: f32,
    banner: f32,
    over_t: f32,
    flash: f32,
    shake: f32,
}

impl Game {
    fn new() -> Game {
        let mut r = Renderer::new(tune::W, tune::H);
        r.fog_color = BG;
        r.fog_start = tune::FOG_START;
        r.fog_end = tune::FOG_END;
        r.light_dir = Vec3::new(0.62, 0.55, 0.42);
        r.ambient = 0.3;

        let mut rocks: Vec<Mesh> = Vec::new();
        for i in 0..tune::ROCK_VARIANTS {
            rocks.push(mesh::rock(7 + (i as u32) * 13, 2, 0.26 + 0.02 * (i as f32)));
        }

        let mut world = World::new(20240611);
        let mut star_dir: Vec<Vec3> = Vec::new();
        let mut star_col: Vec<Color> = Vec::new();
        let mut star_size: Vec<i32> = Vec::new();
        let tints: [Color; 4] = [
            Color { r: 255, g: 200, b: 160 },
            Color { r: 160, g: 190, b: 255 },
            Color { r: 255, g: 150, b: 150 },
            Color { r: 190, g: 255, b: 205 },
        ];
        for i in 0..tune::STAR_COUNT {
            star_dir.push(world.rng.unit_vec3());
            if i % 22 == 0 {
                star_col.push(tints[(i / 22) % 4]);
                star_size.push(2);
            } else {
                let v = world.rng.range(70.0, 220.0);
                star_col.push(Color::rgb(v as u8, v as u8, (v * 1.1).min(255.0) as u8));
                star_size.push(1);
            }
        }

        let mut g = Game {
            r: r,
            world: world,
            rocks: rocks,
            ship_mesh: mesh::ship(),
            star_dir: star_dir,
            star_col: star_col,
            star_size: star_size,
            mode: Mode::Title,
            t: 0.0,
            vel: Vec3::ZERO,
            q: Quat::IDENTITY,
            cam_q: Quat::IDENTITY,
            yaw_rate: 0.0,
            pitch_rate: 0.0,
            bank: 0.0,
            alive: true,
            thrusting: false,
            invuln: 0.0,
            fire_cd: 0.0,
            gun: false,
            respawn_t: 0.0,
            score: 0,
            best: 0,
            lives: tune::START_LIVES,
            wave: 0,
            wave_timer: 0.0,
            banner: 0.0,
            over_t: 0.0,
            flash: 0.0,
            shake: 0.0,
        };
        g.world.spawn_near(10, 22.0, 60.0);
        g
    }

    fn start_game(&mut self) {
        self.world.reset();
        self.mode = Mode::Playing;
        self.score = 0;
        self.lives = tune::START_LIVES;
        self.wave = 0;
        self.wave_timer = 0.6;
        self.banner = 0.0;
        self.alive = true;
        self.vel = Vec3::ZERO;
        self.yaw_rate = 0.0;
        self.pitch_rate = 0.0;
        self.bank = 0.0;
        self.invuln = 1.0;
        self.fire_cd = 0.0;
        self.flash = 0.0;
        self.shake = 0.0;
    }

    fn respawn(&mut self) {
        self.alive = true;
        self.vel = Vec3::ZERO;
        self.yaw_rate = 0.0;
        self.pitch_rate = 0.0;
        self.bank = 0.0;
        self.invuln = tune::INVULN;
        self.fire_cd = 0.3;
        self.world.push_away(16.0);
    }

    fn kill_ship(&mut self, rock: usize) {
        self.alive = false;
        self.thrusting = false;
        self.lives -= 1;
        self.respawn_t = tune::RESPAWN_DELAY;
        self.flash = 0.5;
        self.shake = 0.7;
        let push = Vec3::ZERO;
        self.world.destroy(rock, push);
        self.world.burst(Vec3::ZERO, Color::rgb(170, 200, 255), 60, 22.0, 1.5, self.vel);
        self.world.burst(Vec3::ZERO, Color::rgb(255, 160, 70), 40, 14.0, 1.2, self.vel);
    }

    // ------------------------------------------------------------------ update

    fn update(&mut self, input: Input) {
        let dt = input.dt.min(tune::MAX_DT);
        self.t += dt;
        match self.mode {
            Mode::Title => self.update_title(input, dt),
            Mode::Playing => self.update_playing(input, dt),
            Mode::GameOver => self.update_over(input, dt),
        }
        let k = (tune::CAM_FOLLOW * dt).min(1.0);
        self.cam_q = nlerp(self.cam_q, self.q, k);
        if self.flash > 0.0 {
            self.flash -= dt;
        }
        if self.shake > 0.0 {
            self.shake -= dt;
        }
        if self.banner > 0.0 {
            self.banner -= dt;
        }
    }

    fn drift_ship(&mut self, dt: f32) {
        // dead / idle ship: slow spin, velocity bleeds off
        self.vel = self.vel * (1.0 - (1.2 * dt).min(0.9));
        let spin = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), 0.3 * dt);
        self.q = self.q.mul(spin).normalized();
    }

    fn update_title(&mut self, input: Input, dt: f32) {
        self.drift_ship(dt);
        self.world.update(dt, self.vel);
        if input.fire() || input.restart() {
            self.start_game();
        }
    }

    fn update_over(&mut self, input: Input, dt: f32) {
        self.over_t += dt;
        self.drift_ship(dt);
        self.world.update(dt, self.vel);
        let _ = self.world.collide_bullets(dt);
        if input.restart() || (input.fire() && self.over_t > 1.0) {
            self.start_game();
        }
    }

    fn update_playing(&mut self, input: Input, dt: f32) {
        if self.alive {
            self.control_ship(input, dt);
        } else {
            self.drift_ship(dt);
            self.respawn_t -= dt;
            if self.respawn_t <= 0.0 {
                if self.lives > 0 {
                    self.respawn();
                } else {
                    self.mode = Mode::GameOver;
                    self.over_t = 0.0;
                }
            }
        }

        self.world.update(dt, self.vel);
        let gained = self.world.collide_bullets(dt);
        self.score += gained;
        if self.score > self.best {
            self.best = self.score;
        }

        if self.alive {
            if self.invuln > 0.0 {
                self.invuln -= dt;
            } else if let Some(j) = self.world.ship_collision() {
                self.kill_ship(j);
            }
        }

        // waves
        if self.world.asteroids.len() == 0 {
            self.wave_timer -= dt;
            if self.wave_timer <= 0.0 {
                self.wave += 1;
                let mut n = 5 + self.wave as usize;
                if n > 14 {
                    n = 14;
                }
                self.world.spawn_wave(n);
                self.banner = 2.2;
                self.wave_timer = tune::WAVE_DELAY;
            }
        } else {
            self.wave_timer = tune::WAVE_DELAY;
        }
    }

    fn control_ship(&mut self, input: Input, dt: f32) {
        let mut ty = 0.0;
        if input.left() {
            ty += 1.0;
        }
        if input.right() {
            ty -= 1.0;
        }
        let mut tp = 0.0;
        if input.up() {
            tp += 1.0;
        }
        if input.down() {
            tp -= 1.0;
        }
        let k = (tune::TURN_RESP * dt).min(1.0);
        self.yaw_rate += (ty * tune::YAW_RATE - self.yaw_rate) * k;
        self.pitch_rate += (tp * tune::PITCH_RATE - self.pitch_rate) * k;
        let bank_target = self.yaw_rate / tune::YAW_RATE * 0.6;
        self.bank += (bank_target - self.bank) * (6.0 * dt).min(1.0);

        let dq = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), self.yaw_rate * dt)
            .mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), self.pitch_rate * dt));
        self.q = self.q.mul(dq).normalized();
        // the mouse aims too: dx yaws (right turns right), dy pitches (up pitches up), all at once
        let mx = input.mouse_dx();
        let my = input.mouse_dy();
        if mx != 0 || my != 0 {
            let dm = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), -(mx as f32) * tune::MOUSE_SENS)
                .mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), -(my as f32) * tune::MOUSE_SENS));
            self.q = self.q.mul(dm).normalized();
        }

        let fwd = self.q.rotate(Vec3::new(0.0, 0.0, -1.0));
        self.thrusting = input.thrust();
        if self.thrusting {
            self.vel = self.vel + fwd * (tune::THRUST * dt);
            let tail = self.q.rotate(Vec3::new(0.0, 0.0, 0.8));
            for _i in 0..3 {
                let dir = self.world.rng.unit_vec3();
                let back = self.world.rng.range(14.0, 22.0);
                let life = self.world.rng.range(0.25, 0.5);
                self.world.add_particle(Particle {
                    pos: tail + dir * 0.12,
                    vel: self.vel - fwd * back + dir * 1.2,
                    life: life,
                    max_life: life,
                    c0: Color::rgb(255, 235, 170),
                    c1: Color::rgb(190, 50, 15),
                    size: 2,
                });
            }
        }
        if input.brake() {
            self.vel = self.vel * (1.0 - (tune::BRAKE * dt).min(0.9));
        }
        self.vel = self.vel * (1.0 - tune::DRAG * dt);
        let sp = self.vel.length();
        if sp > tune::MAX_SPEED {
            self.vel = self.vel * (tune::MAX_SPEED / sp);
        }

        self.fire_cd -= dt;
        if input.fire() && self.fire_cd <= 0.0 {
            self.fire_cd = tune::FIRE_COOLDOWN;
            let mut side = 0.3;
            if self.gun {
                side = -0.3;
            }
            self.gun = !self.gun;
            let muzzle = self.q.rotate(Vec3::new(side, -0.05, -0.9));
            self.world.add_bullet(muzzle, self.vel + fwd * tune::BULLET_SPEED);
        }
    }

    // ------------------------------------------------------------------ render

    fn render(&mut self) {
        let speed = self.vel.length();
        let mut cam_pos = self.cam_q.rotate(Vec3::new(0.0, 2.0, 6.5 + speed * 0.04));
        if self.shake > 0.0 {
            let a = self.shake * 0.6;
            let sx = self.world.rng.range(-a, a);
            let sy = self.world.rng.range(-a, a);
            cam_pos = cam_pos + Vec3::new(sx, sy, 0.0);
        }
        self.r.camera.position = cam_pos;
        self.r.camera.orientation = self.cam_q;
        self.r.begin_frame(BG);

        self.draw_dust(speed);
        self.draw_asteroids();
        self.draw_ship();
        self.draw_bullets();
        self.draw_particles();
        self.draw_stars();
        self.draw_overlay(speed);
        if self.flash > 0.0 {
            hud::tint(&mut self.r.fb, Color::rgb(255, 245, 220), self.flash * 0.6);
        }
    }

    fn draw_stars(&mut self) {
        let cp = self.r.camera.position;
        let w = tune::W;
        let h = tune::H;
        for i in 0..self.star_dir.len() {
            let p = cp + self.star_dir[i] * 400.0;
            if let Some((sx, sy, _z)) = self.r.project(p) {
                let x = sx as i32;
                let y = sy as i32;
                let s = self.star_size[i];
                if x < 0 || y < 0 || x + s > w || y + s > h {
                    continue;
                }
                // only over empty space (so fully fogged asteroids don't hide stars)
                let o = ((y * w + x) * 4) as usize;
                if self.r.fb.color[o] == BG.r && self.r.fb.color[o + 1] == BG.g && self.r.fb.color[o + 2] == BG.b {
                    self.r.fb.fill_rect(x, y, s, s, self.star_col[i]);
                }
            }
        }
    }

    fn draw_dust(&mut self, speed: f32) {
        for i in 0..self.world.dust.len() {
            let p = self.world.dust[i];
            let d = p.length();
            let f = 1.0 - d / (tune::DUST_CUBE * 0.5);
            if f <= 0.0 {
                continue;
            }
            let c = Color::rgb(150, 175, 220).scaled(f * 0.8);
            if speed > 6.0 {
                let tail = p + self.vel * 0.025;
                self.r.draw_line_3d(p, tail, c);
            } else {
                self.r.draw_point_3d(p, 1, c);
            }
        }
    }

    fn draw_asteroids(&mut self) {
        let cp = self.r.camera.position;
        for i in 0..self.world.asteroids.len() {
            let a = self.world.asteroids[i];
            let d = (a.pos - cp).length();
            if d - a.radius * 1.4 > tune::FOG_END {
                continue;
            }
            let q = Quat::from_axis_angle(a.axis, a.angle);
            let m = Mat4::trs(a.pos, q, a.radius);
            let mut c = a.color;
            if a.flash > 0.0 {
                c = c.mix(Color::WHITE, clamp(a.flash / 0.2, 0.0, 1.0) * 0.9);
            }
            self.r.draw_mesh(&self.rocks[a.variant], &m, c);
        }
    }

    fn draw_ship(&mut self) {
        let mut show = false;
        match self.mode {
            Mode::Title => show = true,
            Mode::Playing => {
                if self.alive {
                    show = true;
                    if self.invuln > 0.0 && ((self.invuln * 8.0) as i32) % 2 == 0 {
                        show = false;
                    }
                }
            }
            Mode::GameOver => {}
        }
        if !show {
            return;
        }
        let roll = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), self.bank);
        let m = Mat4::trs(Vec3::ZERO, self.q.mul(roll), 1.5);
        self.r.draw_mesh(&self.ship_mesh, &m, Color::rgb(225, 230, 246));
        if self.thrusting {
            let tail = self.q.rotate(Vec3::new(0.0, 0.0, 0.85));
            self.r.draw_point_3d(tail, 4, Color::rgb(255, 150, 60));
            self.r.draw_point_3d(tail, 2, Color::rgb(255, 245, 200));
        }
    }

    fn draw_bullets(&mut self) {
        for i in 0..self.world.bullets.len() {
            let b = self.world.bullets[i];
            let tail = b.pos - (b.vel - self.vel) * 0.03;
            self.r.draw_line_3d(b.pos, tail, Color::rgb(255, 240, 150));
            self.r.draw_point_3d(b.pos, 2, Color::rgb(255, 255, 225));
        }
    }

    fn draw_particles(&mut self) {
        for i in 0..self.world.particles.len() {
            let p = self.world.particles[i];
            let f = clamp(p.life / p.max_life, 0.0, 1.0);
            let c = p.c1.mix(p.c0, f);
            let mut s = 1;
            if p.size > 1 && f > 0.4 {
                s = 2;
            }
            self.r.draw_point_3d(p.pos, s, c);
        }
    }

    fn draw_overlay(&mut self, speed: f32) {
        let white = Color::rgb(230, 238, 255);
        let dim = Color::rgb(120, 140, 175);
        match self.mode {
            Mode::Title => {
                hud::draw_centered(&mut self.r.fb, 36, 5, Color::rgb(120, 210, 255), "FANG ASTEROIDS");
                hud::draw_centered(&mut self.r.fb, 112, 2, white, "ARROWS OR WASD  STEER");
                hud::draw_centered(&mut self.r.fb, 132, 2, white, "SHIFT  THRUST    X  BRAKE");
                hud::draw_centered(&mut self.r.fb, 152, 2, white, "SPACE  FIRE    ENTER  RESTART");
                if ((self.t * 2.0) as i32) % 2 == 0 {
                    hud::draw_centered(&mut self.r.fb, 200, 3, Color::YELLOW, "PRESS FIRE");
                }
                if self.best > 0 {
                    hud::draw_centered_number(&mut self.r.fb, 330, 1, dim, "BEST", self.best);
                }
            }
            Mode::Playing => {
                self.draw_status(speed);
                if self.banner > 0.0 {
                    hud::draw_centered_number(&mut self.r.fb, 64, 3, Color::YELLOW, "WAVE", self.wave);
                }
                if self.alive {
                    let fwd = self.q.rotate(Vec3::new(0.0, 0.0, -1.0));
                    hud::draw_reticle(&mut self.r, fwd * 50.0, Color::rgb(120, 255, 170));
                }
                self.draw_navigation();
            }
            Mode::GameOver => {
                self.draw_status(speed);
                hud::draw_centered(&mut self.r.fb, 100, 5, Color::RED, "GAME OVER");
                hud::draw_centered_number(&mut self.r.fb, 156, 3, white, "SCORE", self.score);
                if self.score > 0 && self.score >= self.best {
                    hud::draw_centered(&mut self.r.fb, 190, 2, Color::YELLOW, "NEW BEST!");
                } else {
                    hud::draw_centered_number(&mut self.r.fb, 190, 2, dim, "BEST", self.best);
                }
                if self.over_t > 1.0 && ((self.t * 2.0) as i32) % 2 == 0 {
                    hud::draw_centered(&mut self.r.fb, 236, 2, Color::YELLOW, "PRESS FIRE TO RESTART");
                }
            }
        }
    }

    fn draw_status(&mut self, speed: f32) {
        let white = Color::rgb(230, 238, 255);
        let dim = Color::rgb(120, 140, 175);
        font::draw_text(&mut self.r.fb, 8, 6, 1, dim, "SCORE");
        font::draw_number(&mut self.r.fb, 8, 16, 2, white, self.score);
        font::draw_text(&mut self.r.fb, 8, 36, 1, dim, "BEST");
        font::draw_number(&mut self.r.fb, 38, 36, 1, dim, self.best);
        hud::draw_centered_number(&mut self.r.fb, 8, 2, Color::rgb(255, 215, 90), "WAVE", self.wave);
        let mut i = 0;
        while i < self.lives {
            hud::draw_ship_icon(&mut self.r.fb, tune::W - 20 - i * 22, 18, 8, Color::rgb(140, 220, 255));
            i += 1;
        }
        font::draw_text(&mut self.r.fb, 8, tune::H - 14, 1, dim, "SPD");
        font::draw_number(&mut self.r.fb, 32, tune::H - 14, 1, white, speed as u32);
    }

    fn draw_navigation(&mut self) {
        let mut nearest_idx = -1i32;
        if let Some((rel, dist, idx)) = self.world.nearest() {
            nearest_idx = idx as i32;
            let radius = self.world.asteroids[idx].radius;
            hud::draw_target(&mut self.r, rel, dist, radius);
        }
        hud::draw_radar(&mut self.r.fb, &self.world.asteroids, self.q, nearest_idx);
    }
}

pub fn run() {
    let mut host = Host::new(tune::W, tune::H);
    let mut game = Game::new();
    loop {
        let input = match host.poll() {
            Some(i) => i,
            None => break,
        };
        game.update(input);
        game.render();
        host.present(&game.r.fb);
    }
}
