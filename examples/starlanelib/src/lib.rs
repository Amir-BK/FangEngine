// Starlane: a 3D neon space trench shooter & ring runner on rattlib, shared by
// examples/starlane (software renderer) and examples/starlanevk (Vulkan / native Windows).
//
// Controls: Arrows / WASD steer and climb/dive, Space fires plasma bolts,
// Shift engages turbo boost, Enter restarts.

use rattlib::{cos, sin, sphere_box_touch, spheres_touch, vec3, App, Color, ImageId, Key, MeshId, Sound, Tone, Vec3, Wave, PI};

pub const W: i32 = 640;
pub const H: i32 = 360;

const TRENCH_HALF_W: f32 = 6.5;
const FLOOR_Y: f32 = 0.0;
const SHIP_MIN_X: f32 = -4.8;
const SHIP_MAX_X: f32 = 4.8;
const SHIP_MIN_Y: f32 = 1.1;
const SHIP_MAX_Y: f32 = 4.6;
const SHIP_SPEED_X: f32 = 7.5;
const SHIP_SPEED_Y: f32 = 5.5;
const SCROLL_NORMAL: f32 = 18.0;
const SCROLL_BOOST: f32 = 30.0;
const BOLT_SPEED: f32 = 88.0;
const BOLT_COOLDOWN: f32 = 0.16;
const FINISH_Z: f32 = 240.0;
const DRAW_FAR: f32 = 96.0;
const MAX_SHIELDS: i32 = 3;

const DRONE_COUNT: usize = 9;
const RING_COUNT: usize = 6;
const BARRIER_COUNT: usize = 4;
const MAX_BOLTS: usize = 16;
const MAX_SPARKS: usize = 48;

const DRONE_SPECS: [(f32, f32, f32); DRONE_COUNT] = [
    // Wave 1
    (0.0, 2.5, 46.0),
    (-2.6, 2.5, 62.0),
    (2.6, 2.5, 76.0),
    // Wave 2
    (0.0, 2.7, 108.0),
    (-2.8, 3.1, 124.0),
    (2.8, 2.3, 138.0),
    // Wave 3
    (0.0, 2.6, 168.0),
    (-2.2, 2.9, 186.0),
    (2.2, 2.4, 206.0),
];

const RING_SPECS: [(f32, f32, f32); RING_COUNT] = [
    (0.0, 2.5, 32.0),
    (-2.6, 2.5, 86.0),
    (2.6, 2.5, 98.0),
    (0.0, 2.7, 150.0),
    (2.2, 2.4, 196.0),
    (0.0, 2.5, 226.0),
];

const BARRIER_SPECS: [(f32, f32, f32, f32, f32); BARRIER_COUNT] = [
    // (x, y, cz, width, height)
    (4.0, 2.5, 54.0, 2.0, 5.0),
    (-4.0, 2.5, 92.0, 2.0, 5.0),
    (3.9, 2.5, 158.0, 2.0, 5.0),
    (-3.9, 2.5, 200.0, 2.0, 5.0),
];

pub struct Assets {
    pub ship_mesh: MeshId,
    pub wing_mesh: MeshId,
    pub floor_tex: ImageId,
    pub wall_tex: ImageId,
    pub shield_icon: ImageId,
    pub reticle: ImageId,
    pub engine: Sound,
    pub bgm: Sound,
}

#[derive(Clone, Copy)]
struct Bolt {
    active: bool,
    x: f32,
    y: f32,
    z: f32, // world z (starts at -1.0, travels negative)
}

#[derive(Clone, Copy)]
struct Spark {
    active: bool,
    pos: Vec3,
    vel: Vec3,
    life: f32,
    color: Color,
}

#[derive(Clone, Copy)]
pub struct Controls {
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
    pub fire: bool,
    pub boost: bool,
    pub restart: bool,
}

pub struct Game {
    pub ship_x: f32,
    pub ship_y: f32,
    pub bank: f32,
    pub pitch: f32,
    pub dist: f32,
    pub time: f32,
    pub score: i32,
    pub kills: i32,
    pub rings: i32,
    pub shields: i32,
    pub invuln: f32,
    pub boosting: bool,
    pub won: bool,
    pub lost: bool,
    fire_cd: f32,
    drone_alive: [bool; DRONE_COUNT],
    ring_got: [bool; RING_COUNT],
    barrier_hit: [bool; BARRIER_COUNT],
    bolts: [Bolt; MAX_BOLTS],
    sparks: [Spark; MAX_SPARKS],
    spark_next: usize,
    // one-shot sound events raised in the last step
    ev_shoot: bool,
    ev_coin: bool,
    ev_boom: bool,
    ev_hit: bool,
    ev_boost: bool,
    ev_win: bool,
    ev_lose: bool,
    prev_boost: bool,
}

fn clamp_f(v: f32, lo: f32, hi: f32) -> f32 {
    v.max(lo).min(hi)
}

fn approach(v: f32, want: f32, step: f32) -> f32 {
    v + clamp_f(want - v, -step, step)
}

impl Game {
    pub fn new() -> Game {
        Game {
            ship_x: 0.0,
            ship_y: 2.5,
            bank: 0.0,
            pitch: 0.0,
            dist: 0.0,
            time: 0.0,
            score: 0,
            kills: 0,
            rings: 0,
            shields: MAX_SHIELDS,
            invuln: 0.0,
            boosting: false,
            won: false,
            lost: false,
            fire_cd: 0.0,
            drone_alive: [true; DRONE_COUNT],
            ring_got: [false; RING_COUNT],
            barrier_hit: [false; BARRIER_COUNT],
            bolts: [Bolt { active: false, x: 0.0, y: 0.0, z: 0.0 }; MAX_BOLTS],
            sparks: [Spark { active: false, pos: Vec3::ZERO, vel: Vec3::ZERO, life: 0.0, color: Color::YELLOW }; MAX_SPARKS],
            spark_next: 0,
            ev_shoot: false,
            ev_coin: false,
            ev_boom: false,
            ev_hit: false,
            ev_boost: false,
            ev_win: false,
            ev_lose: false,
            prev_boost: false,
        }
    }

    pub fn wave(&self) -> i32 {
        if self.dist < 85.0 {
            1
        } else if self.dist < 155.0 {
            2
        } else {
            3
        }
    }

    fn spawn_burst(&mut self, pos: Vec3, color: Color, count: usize) {
        for i in 0..count {
            let a = (i as f32) * (2.0 * PI / (count as f32)) + self.time;
            let spd = 5.0 + (i as f32 % 3.0) * 2.5;
            let vel = vec3(cos(a) * spd, sin(a) * spd * 0.8 + 1.5, ((i as f32) - (count as f32) * 0.5) * 1.4);
            let idx = self.spark_next % MAX_SPARKS;
            self.sparks[idx] = Spark { active: true, pos: pos, vel: vel, life: 0.55, color: color };
            self.spark_next = self.spark_next.wrapping_add(1);
        }
    }

    fn damage(&mut self) {
        if self.invuln > 0.0 || self.won || self.lost {
            return;
        }
        self.shields = (self.shields - 1).max(0);
        self.invuln = 1.1;
        self.ev_hit = true;
        self.spawn_burst(vec3(self.ship_x, self.ship_y, -0.5), Color::ORANGE, 8);
        if self.shields == 0 {
            self.lost = true;
            self.ev_lose = true;
        }
    }

    fn fire_bolt(&mut self) {
        for i in 0..MAX_BOLTS {
            if !self.bolts[i].active {
                self.bolts[i] = Bolt { active: true, x: self.ship_x, y: self.ship_y, z: -1.4 };
                self.fire_cd = BOLT_COOLDOWN;
                self.ev_shoot = true;
                return;
            }
        }
    }

    fn drone_pos(&self, i: usize) -> Vec3 {
        let (dx, dy, cz) = DRONE_SPECS[i];
        let bob = 0.22 * sin(self.time * 2.6 + (i as f32) * 1.3);
        vec3(dx, dy + bob, -(cz - self.dist))
    }

    pub fn step(&mut self, c: Controls, dt: f32) {
        self.ev_shoot = false;
        self.ev_coin = false;
        self.ev_boom = false;
        self.ev_hit = false;
        self.ev_boost = false;
        self.ev_win = false;
        self.ev_lose = false;

        if c.restart {
            *self = Game::new();
            return;
        }

        self.time += dt;

        // Sparks always animate so explosion flashes finish cleanly
        for i in 0..MAX_SPARKS {
            if self.sparks[i].active {
                self.sparks[i].pos += self.sparks[i].vel * dt;
                self.sparks[i].life -= dt;
                if self.sparks[i].life <= 0.0 {
                    self.sparks[i].active = false;
                }
            }
        }

        if self.won || self.lost {
            self.boosting = false;
            self.prev_boost = false;
            return;
        }

        self.invuln = (self.invuln - dt).max(0.0);
        self.fire_cd = (self.fire_cd - dt).max(0.0);

        let mx = if c.right { 1.0 } else if c.left { -1.0 } else { 0.0 };
        let my = if c.up { 1.0 } else if c.down { -1.0 } else { 0.0 };
        self.ship_x = clamp_f(self.ship_x + mx * SHIP_SPEED_X * dt, SHIP_MIN_X, SHIP_MAX_X);
        self.ship_y = clamp_f(self.ship_y + my * SHIP_SPEED_Y * dt, SHIP_MIN_Y, SHIP_MAX_Y);
        self.bank = approach(self.bank, -mx * 0.48, 3.8 * dt);
        self.pitch = approach(self.pitch, my * 0.24, 2.8 * dt);

        self.boosting = c.boost;
        if self.boosting && !self.prev_boost {
            self.ev_boost = true;
        }
        self.prev_boost = self.boosting;

        let scroll = if self.boosting { SCROLL_BOOST } else { SCROLL_NORMAL };
        self.dist += scroll * dt;

        if c.fire && self.fire_cd <= 0.0 {
            self.fire_bolt();
        }

        // Advance bolts and test hits against drones
        for b in 0..MAX_BOLTS {
            if !self.bolts[b].active {
                continue;
            }
            self.bolts[b].z -= BOLT_SPEED * dt;
            if self.bolts[b].z < -DRAW_FAR {
                self.bolts[b].active = false;
                continue;
            }
            let bp = vec3(self.bolts[b].x, self.bolts[b].y, self.bolts[b].z);
            for i in 0..DRONE_COUNT {
                if !self.drone_alive[i] {
                    continue;
                }
                let dp = self.drone_pos(i);
                if spheres_touch(bp, 0.75, dp, 1.15) {
                    self.bolts[b].active = false;
                    self.drone_alive[i] = false;
                    self.kills += 1;
                    self.score += 150;
                    self.ev_boom = true;
                    self.spawn_burst(dp, Color::YELLOW, 8);
                    break;
                }
            }
        }

        let ship = vec3(self.ship_x, self.ship_y, 0.0);

        // Energy rings
        for i in 0..RING_COUNT {
            if self.ring_got[i] {
                continue;
            }
            let (rx, ry, cz) = RING_SPECS[i];
            let wz = -(cz - self.dist);
            if wz.abs() < 1.2 {
                let dx = self.ship_x - rx;
                let dy = self.ship_y - ry;
                if dx * dx + dy * dy <= 1.85 * 1.85 {
                    self.ring_got[i] = true;
                    self.rings += 1;
                    self.score += 100;
                    self.ev_coin = true;
                    self.spawn_burst(vec3(rx, ry, 0.0), Color::CYAN, 6);
                }
            }
        }

        // Drone collisions
        for i in 0..DRONE_COUNT {
            if !self.drone_alive[i] {
                continue;
            }
            let dp = self.drone_pos(i);
            if spheres_touch(ship, 0.62, dp, 0.85) {
                self.drone_alive[i] = false;
                self.damage();
            }
        }

        // Barrier collisions
        for i in 0..BARRIER_COUNT {
            if self.barrier_hit[i] {
                continue;
            }
            let (bx, by, cz, bw, bh) = BARRIER_SPECS[i];
            let wz = -(cz - self.dist);
            if sphere_box_touch(ship, 0.55, vec3(bx, by, wz), vec3(bw, bh, 1.2)) {
                self.barrier_hit[i] = true;
                self.damage();
            }
        }

        if self.dist >= FINISH_Z && !self.lost {
            self.won = true;
            self.score += 250 + self.shields * 100;
            self.ev_win = true;
        }
    }
}

pub fn make_assets(app: &mut App) -> Assets {
    // Sleek arrow-shaped starfighter fuselage
    let ship_mesh = app.mesh(&[
        // Top nose pyramid
        vec3(0.0, 0.25, -1.6),
        vec3(-0.6, 0.0, 0.8),
        vec3(0.6, 0.0, 0.8),
        // Bottom belly
        vec3(0.0, -0.22, -1.4),
        vec3(0.6, 0.0, 0.8),
        vec3(-0.6, 0.0, 0.8),
        // Cockpit ridge
        vec3(0.0, 0.52, -0.35),
        vec3(-0.34, 0.14, 0.65),
        vec3(0.34, 0.14, 0.65),
        // Rear engine plate
        vec3(-0.6, 0.0, 0.8),
        vec3(0.0, 0.35, 0.8),
        vec3(0.6, 0.0, 0.8),
    ]);

    // Swept side wings
    let wing_mesh = app.mesh(&[
        vec3(-0.45, 0.02, -0.4),
        vec3(-1.65, -0.1, 0.75),
        vec3(-0.45, 0.02, 0.75),
        vec3(0.45, 0.02, -0.4),
        vec3(0.45, 0.02, 0.75),
        vec3(1.65, -0.1, 0.75),
    ]);

    let floor_tex = app.image_text(
        &[
            "cdddddddcddddddd",
            "dgggggggdggggggg",
            "dgggggggdggggggg",
            "dgggggggdggggggg",
            "dgggggggdggggggg",
            "dgggggggdggggggg",
            "dgggggggdggggggg",
            "dgggggggdggggggg",
            "cdddddddcddddddd",
            "dgggggggdggggggg",
            "dgggggggdggggggg",
            "dgggggggdggggggg",
            "dgggggggdggggggg",
            "dgggggggdggggggg",
            "dgggggggdggggggg",
            "dgggggggdggggggg",
        ],
        &[
            ('c', Color::rgb(42, 195, 235)),
            ('d', Color::rgb(26, 72, 128)),
            ('g', Color::rgb(14, 24, 48)),
        ],
    );

    let wall_tex = app.image_text(
        &[
            "bbbbbbbbbbbbbbbb",
            "wssssssssssssssw",
            "wsnnnnnnnnnnnnsw",
            "wsnppppppppppnsw",
            "wsnppppppppppnsw",
            "wsnnnnnnnnnnnnsw",
            "wssssssssssssssw",
            "bbbbbbbbbbbbbbbb",
        ],
        &[
            ('b', Color::rgb(24, 34, 62)),
            ('w', Color::rgb(52, 108, 175)),
            ('s', Color::rgb(30, 56, 98)),
            ('n', Color::rgb(18, 28, 52)),
            ('p', Color::rgb(28, 42, 74)),
        ],
    );

    let shield_icon = app.image_text(
        &[
            ".cccccc.",
            "cwwbbwwc",
            "cwbbbbwc",
            "cbbbbbbc",
            "cbbbbbbc",
            ".cbbbbc.",
            "..cbbc..",
            "...cc...",
        ],
        &[
            ('c', Color::CYAN),
            ('b', Color::rgb(50, 140, 235)),
            ('w', Color::WHITE),
        ],
    );

    let reticle = app.image_text(
        &[
            "...c...",
            "..c.c..",
            ".c...c.",
            "c..w..c",
            ".c...c.",
            "..c.c..",
            "...c...",
        ],
        &[('c', Color::CYAN), ('w', Color::YELLOW)],
    );

    let mut hum = Tone::new(Wave::Saw, 75.0, 0.5);
    hum.attack = 0.0;
    hum.fade = 0.0;
    hum.volume = 0.09;
    let engine = app.sound("engine", hum);

    let bgm = app.music(
        "bgm",
        Wave::Triangle,
        0.2,
        "C4 E4 G4 B4 | A4 G4 E4 D4 | C4 E4 G4 C5 | B4 A4 G4 .",
    );

    app.volume(0.32).play_loop(bgm);

    Assets {
        ship_mesh: ship_mesh,
        wing_mesh: wing_mesh,
        floor_tex: floor_tex,
        wall_tex: wall_tex,
        shield_icon: shield_icon,
        reticle: reticle,
        engine: engine,
        bgm: bgm,
    }
}

fn draw_trench(app: &mut App, assets: &Assets, g: &Game) {
    let seg_len = 16.0f32;
    let scroll = g.dist - (g.dist / seg_len).floor() * seg_len;
    for k in 0..7 {
        let z = -((k as f32) * seg_len - scroll) + 4.0;
        app.texture(assets.floor_tex).plane(vec3(0.0, FLOOR_Y, z), TRENCH_HALF_W * 2.0, seg_len, Color::WHITE);
        app.texture(assets.wall_tex).cube(vec3(-TRENCH_HALF_W - 0.5, 3.0, z), vec3(1.0, 6.0, seg_len), Color::WHITE);
        app.texture(assets.wall_tex).cube(vec3(TRENCH_HALF_W + 0.5, 3.0, z), vec3(1.0, 6.0, seg_len), Color::WHITE);
        // Neon top rim strips
        app.cube(vec3(-TRENCH_HALF_W, 6.1, z), vec3(0.25, 0.25, seg_len), Color::CYAN);
        app.cube(vec3(TRENCH_HALF_W, 6.1, z), vec3(0.25, 0.25, seg_len), Color::CYAN);
    }
}

fn draw_finish_gate(app: &mut App, g: &Game) {
    let wz = -(FINISH_Z - g.dist);
    if wz < -DRAW_FAR || wz > 3.0 {
        return;
    }
    app.cube(vec3(-TRENCH_HALF_W + 0.5, 3.5, wz), vec3(0.9, 7.0, 0.9), Color::YELLOW);
    app.cube(vec3(TRENCH_HALF_W - 0.5, 3.5, wz), vec3(0.9, 7.0, 0.9), Color::YELLOW);
    app.name("finish").cube(vec3(0.0, 6.5, wz), vec3(TRENCH_HALF_W * 2.0, 0.9, 0.9), Color::YELLOW);
}

fn draw_entities(app: &mut App, g: &Game) {
    // Energy rings (4 glowing bars forming a square gate)
    for i in 0..RING_COUNT {
        if g.ring_got[i] {
            continue;
        }
        let (rx, ry, cz) = RING_SPECS[i];
        let wz = -(cz - g.dist);
        if wz < -DRAW_FAR || wz > 2.0 {
            continue;
        }
        let r = 1.45;
        let t = 0.22;
        if wz > -70.0 && wz < -1.0 {
            app.name_i("ring", i as i32).cube(vec3(rx, ry + r, wz), vec3(r * 2.0 + t, t, t), Color::CYAN);
        } else {
            app.cube(vec3(rx, ry + r, wz), vec3(r * 2.0 + t, t, t), Color::CYAN);
        }
        app.cube(vec3(rx, ry - r, wz), vec3(r * 2.0 + t, t, t), Color::CYAN);
        app.cube(vec3(rx - r, ry, wz), vec3(t, r * 2.0, t), Color::CYAN);
        app.cube(vec3(rx + r, ry, wz), vec3(t, r * 2.0, t), Color::CYAN);
    }

    // Trench barriers
    for i in 0..BARRIER_COUNT {
        if g.barrier_hit[i] {
            continue;
        }
        let (bx, by, cz, bw, bh) = BARRIER_SPECS[i];
        let wz = -(cz - g.dist);
        if wz < -DRAW_FAR || wz > 2.0 {
            continue;
        }
        if wz > -70.0 && wz < -1.0 {
            app.name_i("barrier", i as i32).cube(vec3(bx, by, wz), vec3(bw, bh, 0.9), Color::ORANGE);
        } else {
            app.cube(vec3(bx, by, wz), vec3(bw, bh, 0.9), Color::ORANGE);
        }
        app.cube(vec3(bx, bh + 0.15, wz), vec3(bw + 0.2, 0.3, 1.0), Color::RED);
    }

    // Enemy drones
    for i in 0..DRONE_COUNT {
        if !g.drone_alive[i] {
            continue;
        }
        let dp = g.drone_pos(i);
        if dp.z < -DRAW_FAR || dp.z > 2.0 {
            continue;
        }
        let spin = g.time * 3.2 + (i as f32);
        if dp.z > -70.0 && dp.z < -1.0 {
            app.name_i("drone", i as i32).turn(spin, 0.25, 0.0).cube(dp, vec3(1.1, 1.1, 1.1), Color::RED);
        } else {
            app.turn(spin, 0.25, 0.0).cube(dp, vec3(1.1, 1.1, 1.1), Color::RED);
        }
        app.turn(spin, 0.0, 0.0).cube(dp, vec3(2.2, 0.22, 0.45), Color::YELLOW);
    }

    // Plasma bolts
    for b in 0..MAX_BOLTS {
        if !g.bolts[b].active {
            continue;
        }
        let bp = vec3(g.bolts[b].x, g.bolts[b].y, g.bolts[b].z);
        app.cube(bp + vec3(-0.35, 0.0, 0.0), vec3(0.16, 0.16, 2.2), Color::YELLOW);
        app.cube(bp + vec3(0.35, 0.0, 0.0), vec3(0.16, 0.16, 2.2), Color::YELLOW);
    }

    // Sparks
    for i in 0..MAX_SPARKS {
        if g.sparks[i].active {
            let s = (g.sparks[i].life * 0.7).max(0.14);
            app.cube(g.sparks[i].pos, vec3(s, s, s), g.sparks[i].color);
        }
    }
}

fn draw_ship(app: &mut App, assets: &Assets, g: &Game) {
    // Brief blink after taking damage
    if g.invuln > 0.0 && ((g.time * 18.0) as i32) % 2 == 0 {
        return;
    }
    let pos = vec3(g.ship_x, g.ship_y, 0.0);
    app.name("ship").turn(0.0, g.pitch, g.bank).draw_mesh(assets.ship_mesh, pos, 1.0, Color::WHITE);
    app.turn(0.0, g.pitch, g.bank).draw_mesh(assets.wing_mesh, pos, 1.0, Color::CYAN);
    let glow_len = if g.boosting { 1.1 } else { 0.55 };
    let glow_col = if g.boosting { Color::YELLOW } else { Color::ORANGE };
    app.turn(0.0, g.pitch, g.bank).cube(pos + vec3(0.0, 0.05, 0.85 + glow_len * 0.5), vec3(0.34, 0.24, glow_len), glow_col);
}

fn draw_hud(app: &mut App, assets: &Assets, g: &Game) {
    // Aim reticle near screen centre shifted slightly with ship position
    let rx = W / 2 + (g.ship_x * 16.0) as i32 - 7;
    let ry = H / 2 - ((g.ship_y - 2.5) * 14.0) as i32 - 22;
    app.name("reticle").sprite(assets.reticle, rx, ry, 2);

    // Top bar
    let score_text = format!("SCORE {}", g.score);
    app.name("hud_score").text(10, 10, 2, Color::WHITE, &score_text);
    let wave_text = format!("WAVE {}/3", g.wave());
    let wx = (W - app.text_width(&wave_text, 2)) / 2;
    app.name("hud_wave").text(wx, 10, 2, Color::CYAN, &wave_text);

    for i in 0..g.shields {
        app.name_i("shield", i).sprite(assets.shield_icon, W - 28 - i * 20, 8, 2);
    }

    // Bottom progress bar and stats
    let prog = clamp_f(g.dist / FINISH_Z, 0.0, 1.0);
    app.rect(10, H - 18, 160, 8, Color::DARK_GRAY);
    app.rect(10, H - 18, (160.0 * prog) as i32, 8, if g.boosting { Color::YELLOW } else { Color::CYAN });
    let stats = format!("KILLS {}  RINGS {}", g.kills, g.rings);
    app.name("hud_stats").text(W - app.text_width(&stats, 2) - 10, H - 22, 2, Color::LIGHT_GRAY, &stats);

    if g.won {
        let msg = "SECTOR CLEAR";
        let mx = (W - app.text_width(msg, 4)) / 2;
        app.name("message").text(mx, 118, 4, Color::YELLOW, msg);
        let sub = "PRESS ENTER TO FLY AGAIN";
        let sx = (W - app.text_width(sub, 2)) / 2;
        app.text(sx, 162, 2, Color::WHITE, sub);
    } else if g.lost {
        let msg = "HULL BREACH";
        let mx = (W - app.text_width(msg, 4)) / 2;
        app.name("message").text(mx, 118, 4, Color::RED, msg);
        let sub = "PRESS ENTER TO TRY AGAIN";
        let sx = (W - app.text_width(sub, 2)) / 2;
        app.text(sx, 162, 2, Color::WHITE, sub);
    }
}

fn play_audio(app: &App, assets: &Assets, g: &Game) {
    if !g.won && !g.lost {
        let pitch = if g.boosting { 1.45 } else { 1.0 + g.bank.abs() * 0.12 };
        app.volume(0.55).pitch(pitch).play_loop(assets.engine);
    } else {
        app.stop(assets.engine);
    }
    if g.ev_shoot {
        app.volume(0.45).play(Sound::SHOOT);
    }
    if g.ev_coin {
        app.volume(0.55).play(Sound::COIN);
    }
    if g.ev_boom {
        app.volume(0.35).play(Sound::EXPLOSION);
    }
    if g.ev_hit {
        app.volume(0.55).play(Sound::HIT);
    }
    if g.ev_boost {
        app.volume(0.4).play(Sound::POWERUP);
    }
    if g.ev_win {
        app.volume(0.55).play(Sound::WIN);
    }
    if g.ev_lose {
        app.volume(0.55).play(Sound::LOSE);
    }
}

pub fn frame(app: &mut App, assets: &Assets, g: &mut Game) {
    let controls = Controls {
        left: app.down(Key::Left),
        right: app.down(Key::Right),
        up: app.down(Key::Up),
        down: app.down(Key::Down),
        fire: app.pressed(Key::Space),
        boost: app.down(Key::Shift),
        restart: app.pressed(Key::Enter),
    };
    let dt = app.dt().min(0.05);
    g.step(controls, dt);
    play_audio(app, assets, g);

    app.clear(Color::rgb(6, 10, 26));
    let boost_back = if g.boosting { 1.2 } else { 0.0 };
    app.camera_look(
        vec3(g.ship_x * 0.45, g.ship_y + 2.3, 8.2 + boost_back),
        vec3(g.ship_x * 0.3, g.ship_y * 0.72 + 0.6, -26.0),
    );

    draw_trench(app, assets, g);
    draw_finish_gate(app, g);
    draw_entities(app, g);
    draw_ship(app, assets, g);
    draw_hud(app, assets, g);

    app.state_f("x", g.ship_x);
    app.state_f("y", g.ship_y);
    app.state_f("dist", g.dist);
    app.state_i("score", g.score);
    app.state_i("kills", g.kills);
    app.state_i("rings", g.rings);
    app.state_i("shields", g.shields);
    app.state_i("wave", g.wave());
    app.state_b("won", g.won);
    app.state_b("lost", g.lost);

    app.check(g.ship_x >= SHIP_MIN_X && g.ship_x <= SHIP_MAX_X, "ship stays inside trench width");
    app.check(g.ship_y >= SHIP_MIN_Y && g.ship_y <= SHIP_MAX_Y, "ship stays inside trench height");
    app.check(g.shields >= 0 && g.shields <= MAX_SHIELDS, "shields in 0..=3");
    app.check(g.score >= 0, "score is non-negative");
}
