// The game of roller, shared by examples/roller (software) and examples/rollervk (Vulkan): a ball on platforms above the sea,
// coins to collect and a flag to reach. +x is right, +y up, the course runs towards -z.

use rattlib::{sphere_box_touch, spheres_touch, vec3, App, Color, Key, MeshId, Sound, Vec3, PI};

pub const RADIUS: f32 = 0.5;
pub const COINS: usize = 6;
const SPEED: f32 = 5.0; // the ball's top speed along each axis, units a second
const GRAVITY: f32 = 22.0;
const JUMP: f32 = 8.0;

// (centre, full size)
pub const PLATFORMS: [(Vec3, Vec3); 4] = [
    (Vec3 { x: 0.0, y: -0.5, z: 0.0 }, Vec3 { x: 6.0, y: 1.0, z: 6.0 }),
    (Vec3 { x: 0.0, y: -0.5, z: -9.0 }, Vec3 { x: 3.0, y: 1.0, z: 8.0 }),
    (Vec3 { x: 3.0, y: -0.5, z: -14.5 }, Vec3 { x: 9.0, y: 1.0, z: 3.0 }),
    (Vec3 { x: 6.0, y: 0.0, z: -21.0 }, Vec3 { x: 4.0, y: 1.0, z: 6.0 }),
];

pub const COIN_AT: [Vec3; COINS] = [
    Vec3 { x: 0.0, y: 0.7, z: -2.0 },
    Vec3 { x: 0.0, y: 0.7, z: -7.0 },
    Vec3 { x: 0.0, y: 0.7, z: -11.0 },
    Vec3 { x: 3.0, y: 0.7, z: -14.5 },
    Vec3 { x: 6.0, y: 0.7, z: -14.5 },
    Vec3 { x: 6.0, y: 1.2, z: -20.0 },
];

pub const FLAG_AT: Vec3 = Vec3 { x: 6.0, y: 0.5, z: -23.0 };
pub const START: Vec3 = Vec3 { x: 0.0, y: 0.5, z: 1.5 };

#[derive(Clone, Copy)]
pub struct Controls {
    pub left: bool,
    pub right: bool,
    pub forward: bool,
    pub back: bool,
    pub jump: bool,
    pub restart: bool,
}

pub struct Game {
    pub ball: Vec3,
    pub velocity: Vec3,
    pub grounded: bool,
    pub taken: [bool; COINS],
    pub coins: i32,
    pub falls: i32,
    pub won: bool,
}

// Moves `v` towards `want` by at most `step`.
fn approach(v: f32, want: f32, step: f32) -> f32 {
    v + (want - v).max(-step).min(step)
}

impl Game {
    pub fn new() -> Game {
        Game { ball: START, velocity: Vec3::ZERO, grounded: true, taken: [false; COINS], coins: 0, falls: 0, won: false }
    }

    // The ball at `p` runs into the side of a platform.
    fn blocked(p: Vec3) -> bool {
        for i in 0..PLATFORMS.len() {
            let (c, s) = PLATFORMS[i];
            let inside = (p.x - c.x).abs() < s.x / 2.0 && (p.z - c.z).abs() < s.z / 2.0;
            if inside && p.y - RADIUS < c.y + s.y / 2.0 - 0.15 && p.y + RADIUS > c.y - s.y / 2.0 {
                return true;
            }
        }
        false
    }

    pub fn update(&mut self, c: Controls, dt: f32) {
        if c.restart {
            *self = Game::new();
            return;
        }
        if self.won {
            return;
        }
        let want_x = if c.right { SPEED } else if c.left { -SPEED } else { 0.0 };
        let want_z = if c.back { SPEED } else if c.forward { -SPEED } else { 0.0 };
        // less grip in the air
        let grip = if self.grounded { 30.0 } else { 8.0 };
        self.velocity.x = approach(self.velocity.x, want_x, grip * dt);
        self.velocity.z = approach(self.velocity.z, want_z, grip * dt);
        if c.jump && self.grounded {
            self.velocity.y = JUMP;
        }
        self.velocity.y -= GRAVITY * dt;

        let mut p = self.ball;
        p.x += self.velocity.x * dt;
        if Game::blocked(p) {
            p.x = self.ball.x;
            self.velocity.x = 0.0;
        }
        p.z += self.velocity.z * dt;
        if Game::blocked(p) {
            p.z = self.ball.z;
            self.velocity.z = 0.0;
        }
        p.y += self.velocity.y * dt;
        // land on the platform under the ball's middle
        self.grounded = false;
        for i in 0..PLATFORMS.len() {
            let (center, size) = PLATFORMS[i];
            let top = center.y + size.y / 2.0;
            let over = (p.x - center.x).abs() <= size.x / 2.0 && (p.z - center.z).abs() <= size.z / 2.0;
            if over && self.velocity.y <= 0.0 && p.y - RADIUS <= top && self.ball.y - RADIUS >= top - 0.2 {
                p.y = top + RADIUS;
                self.velocity.y = 0.0;
                self.grounded = true;
            }
        }
        self.ball = p;

        for i in 0..COINS {
            if !self.taken[i] && spheres_touch(self.ball, RADIUS, COIN_AT[i], 0.4) {
                self.taken[i] = true;
                self.coins += 1;
            }
        }
        let flag = vec3(FLAG_AT.x, FLAG_AT.y + 1.0, FLAG_AT.z);
        if self.coins == COINS as i32 && sphere_box_touch(self.ball, RADIUS, flag, vec3(1.0, 2.0, 1.0)) {
            self.won = true;
        }
        if self.ball.y < -6.0 {
            self.falls += 1;
            self.ball = START;
            self.velocity = Vec3::ZERO;
        }
    }
}

// The flag's cloth, about its own origin.
pub fn make_flag(app: &mut App) -> MeshId {
    app.mesh(&[vec3(0.0, 0.0, 0.0), vec3(1.1, -0.35, 0.0), vec3(0.0, -0.7, 0.0)])
}

pub fn draw(app: &mut App, g: &Game, flag: MeshId) {
    app.clear(Color::SKY);
    app.camera_follow(g.ball, vec3(0.0, 6.0, 8.0), 6.0);

    app.plane(vec3(3.0, -7.0, -12.0), 80.0, 80.0, Color::BLUE);
    for i in 0..PLATFORMS.len() {
        let (center, size) = PLATFORMS[i];
        app.name_i("platform", i as i32).cube(center, size, if i % 2 == 0 { Color::GREEN } else { Color::DARK_GREEN });
    }
    let spin = app.time() * 3.0;
    for i in 0..COINS {
        if !g.taken[i] {
            app.name_i("coin", i as i32).turn(spin, PI / 2.0, 0.0).cylinder(COIN_AT[i], 0.4, 0.12, Color::YELLOW);
        }
    }
    let pole = vec3(FLAG_AT.x, FLAG_AT.y + 1.0, FLAG_AT.z);
    app.name("pole").cylinder(pole, 0.08, 2.0, Color::WHITE);
    app.name("flag").draw_mesh(flag, vec3(FLAG_AT.x + 0.08, FLAG_AT.y + 2.0, FLAG_AT.z), 1.0, Color::RED);
    app.name("ball").sphere(g.ball, RADIUS, Color::ORANGE);

    let score = format!("COINS {}/{}", g.coins, COINS);
    app.name("score").text(10, 10, 2, Color::WHITE, &score);
    if g.won {
        let words = "YOU WIN";
        let x = (app.width() - app.text_width(words, 4)) / 2;
        app.name("message").text(x, 80, 4, Color::WHITE, words);
    }
}

// One frame of the whole game: input, rules, picture, state.
pub fn frame(app: &mut App, g: &mut Game, flag: MeshId) {
    let controls = Controls {
        left: app.down(Key::Left),
        right: app.down(Key::Right),
        forward: app.down(Key::Up),
        back: app.down(Key::Down),
        jump: app.pressed(Key::Space),
        restart: app.pressed(Key::Enter),
    };
    let (grounded, coins, falls, won) = (g.grounded, g.coins, g.falls, g.won);
    g.update(controls, app.dt());
    // what the player hears, told by what changed
    if controls.jump && grounded && !won {
        app.play(Sound::JUMP);
    } else if !grounded && g.grounded && !controls.restart {
        app.volume(0.5).play(Sound::BOUNCE); // landing
    }
    if g.coins > coins {
        app.pitch(1.0 + 0.06 * (coins as f32)).play(Sound::COIN);
    }
    if g.falls > falls {
        app.play(Sound::LOSE);
    }
    if g.won && !won {
        app.play(Sound::WIN);
    }
    draw(app, g, flag);

    app.state_i("coins", g.coins);
    app.state_i("falls", g.falls);
    app.state_f("x", g.ball.x);
    app.state_f("y", g.ball.y);
    app.state_f("z", g.ball.z);
    app.state_b("won", g.won);

    app.check(g.ball.y > -7.0 && g.ball.y < 10.0, "the ball stays near the course");
    app.check(g.coins >= 0 && g.coins <= COINS as i32, "no coin is counted twice");
}
