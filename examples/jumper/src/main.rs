// Jumper: hop along a row of platforms to the end.
use rattlib::{vec3, App, Color, Key};

const W: i32 = 480;
const H: i32 = 270;
const TOPS: [f32; 5] = [0.0, 0.6, 0.2, 0.8, 0.4];
const LOWEST: f32 = 0.0;
const SPACING: f32 = 4.0;
const SPEED: f32 = 5.0;
const GRAVITY: f32 = 20.0;
const JUMP: f32 = 8.0;

// Is the figure's centre over platform k (centre at z = -SPACING * k)?
fn over(x: f32, z: f32, k: usize) -> bool {
    let pz = -SPACING * (k as f32);
    x.abs() < 2.0 && (z - pz).abs() < 1.5
}

fn main() {
    let mut app = App::new("jumper", W, H);
    let mut x = 0.0f32;
    let mut y = TOPS[0] + 1.0;
    let mut z = 0.0f32;
    let mut vy = 0.0f32;
    let mut on_ground = true;
    let mut cur: usize = 0;
    let mut platform: i32 = 1;
    let mut falls: i32 = 0;

    while app.next() {
        // 1. input and rules
        let dt = app.dt();
        if app.down(Key::Right) {
            x += SPEED * dt;
        }
        if app.down(Key::Left) {
            x -= SPEED * dt;
        }
        if app.down(Key::Up) {
            z -= SPEED * dt;
        }
        if app.down(Key::Down) {
            z += SPEED * dt;
        }
        if on_ground && app.pressed(Key::Space) {
            vy = JUMP;
            on_ground = false;
        }
        if on_ground && !over(x, z, cur) {
            on_ground = false;
        }
        if !on_ground {
            vy -= GRAVITY * dt;
            y += vy * dt;
            if vy <= 0.0 {
                for k in 0..5 {
                    if over(x, z, k) && y - 1.0 <= TOPS[k] {
                        y = TOPS[k] + 1.0;
                        vy = 0.0;
                        on_ground = true;
                        cur = k;
                        platform = k as i32 + 1;
                        break;
                    }
                }
            }
        }
        if y < LOWEST - 10.0 {
            falls += 1;
            x = 0.0;
            z = 0.0;
            y = TOPS[0] + 1.0;
            vy = 0.0;
            on_ground = true;
            cur = 0;
            platform = 1;
        }

        // 2. picture
        app.camera_follow(vec3(x, y, z), vec3(0.0, 3.0, 6.0), 5.0);
        app.clear(Color::SKY);
        for k in 0..5 {
            let pz = -SPACING * (k as f32);
            app.name_i("plat", k as i32)
                .cube(vec3(0.0, TOPS[k] - 0.5, pz), vec3(4.0, 1.0, 2.0), Color::GREEN);
        }
        app.name("figure").cube(vec3(x, y, z), vec3(1.0, 2.0, 1.0), Color::RED);
        app.name("hud")
            .text(8, 8, 2, Color::WHITE, &format!("PLATFORM {}", platform));

        // 3. state
        app.state_f("x", x);
        app.state_f("y", y);
        app.state_f("z", z);
        app.state_b("on_ground", on_ground);
        app.state_i("platform", platform);
        app.state_i("falls", falls);
    }
}
