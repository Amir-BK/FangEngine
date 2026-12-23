// Gallery: drive a hovercraft through six gates against the clock.
use rattlib::{atan2, cos, sin, spheres_touch, vec2, vec3, App, Color, Key, Sound, Tone, Vec2, Vec3, Wave, PI};

const W: i32 = 320;
const H: i32 = 180;
const LIMIT: f32 = 19.0; // the craft's centre stays this far from the middle; the walls stand at 20
const TURN: f32 = PI / 2.0; // radians a second: a quarter turn is 60 frames
const TOP_SPEED: f32 = 12.0; // units a second

const FLOOR: [&str; 8] = [
    "dddddddd",
    "dsssssss",
    "dsssssss",
    "dsssssss",
    "dsssssss",
    "dsssssss",
    "dsssssss",
    "dsssssss",
];

const WALL: [&str; 8] = [
    "mmmmmmmm",
    "mmmmmmmm",
    "mmmmmmmm",
    "dddddddd",
    "mmmmdmmm",
    "mmmmdmmm",
    "mmmmmmmm",
    "dddddddd",
];

const CRATE: [&str; 8] = [
    "kkkkkkkk",
    "kyyyyyyk",
    "kyyyyyyk",
    "kkkkkkkk",
    "kyyyyyyk",
    "kyyyyyyk",
    "kkkkkkkk",
    "kkkkkkkk",
];

const HOVER: [&str; 8] = [
    "oooooooo",
    "owwwwwwo",
    "owrrrrwo",
    "owrwwrwo",
    "owrwwrwo",
    "owrrrrwo",
    "owwwwwwo",
    "oooooooo",
];

const ARROW: [&str; 9] = [
    "....w....",
    "...www...",
    "..wwwww..",
    ".wwwwwww.",
    "wwwwwwwww",
    "...www...",
    "...www...",
    "...www...",
    "...www...",
];

// Adds a quad as two triangles. The picture covers (0,0) to (ua, va) across it.
fn quad(pos: &mut Vec<Vec3>, uv: &mut Vec<Vec2>, a: Vec3, b: Vec3, c: Vec3, d: Vec3, ua: f32, va: f32) {
    pos.push(a);
    pos.push(b);
    pos.push(c);
    pos.push(a);
    pos.push(c);
    pos.push(d);
    uv.push(vec2(0.0, 0.0));
    uv.push(vec2(ua, 0.0));
    uv.push(vec2(ua, va));
    uv.push(vec2(0.0, 0.0));
    uv.push(vec2(ua, va));
    uv.push(vec2(0.0, va));
}

// The floor: one quad, the picture repeated 10 times each way.
fn floor_parts() -> (Vec<Vec3>, Vec<Vec2>) {
    let mut pos = Vec::new();
    let mut uv = Vec::new();
    quad(
        &mut pos,
        &mut uv,
        vec3(-20.0, 0.0, -20.0),
        vec3(20.0, 0.0, -20.0),
        vec3(20.0, 0.0, 20.0),
        vec3(-20.0, 0.0, 20.0),
        10.0,
        10.0,
    );
    (pos, uv)
}

// The four walls, 4 units high, the picture repeated 10 times along and 2 up.
fn wall_parts() -> (Vec<Vec3>, Vec<Vec2>) {
    let mut pos = Vec::new();
    let mut uv = Vec::new();
    let h = 4.0;
    quad(&mut pos, &mut uv, vec3(-20.0, 0.0, -20.0), vec3(20.0, 0.0, -20.0), vec3(20.0, h, -20.0), vec3(-20.0, h, -20.0), 10.0, 2.0);
    quad(&mut pos, &mut uv, vec3(20.0, 0.0, 20.0), vec3(-20.0, 0.0, 20.0), vec3(-20.0, h, 20.0), vec3(20.0, h, 20.0), 10.0, 2.0);
    quad(&mut pos, &mut uv, vec3(-20.0, 0.0, 20.0), vec3(-20.0, 0.0, -20.0), vec3(-20.0, h, -20.0), vec3(-20.0, h, 20.0), 10.0, 2.0);
    quad(&mut pos, &mut uv, vec3(20.0, 0.0, -20.0), vec3(20.0, 0.0, 20.0), vec3(20.0, h, 20.0), vec3(20.0, h, -20.0), 10.0, 2.0);
    (pos, uv)
}

// The hovercraft: a box, nose at -z, the picture on every face.
fn craft_parts() -> (Vec<Vec3>, Vec<Vec2>) {
    let mut pos = Vec::new();
    let mut uv = Vec::new();
    let w = 0.7;
    let l = 1.2;
    let y0 = 0.1;
    let y1 = 0.5;
    quad(&mut pos, &mut uv, vec3(-w, y1, -l), vec3(w, y1, -l), vec3(w, y1, l), vec3(-w, y1, l), 1.0, 1.0);
    quad(&mut pos, &mut uv, vec3(-w, y0, l), vec3(w, y0, l), vec3(w, y0, -l), vec3(-w, y0, -l), 1.0, 1.0);
    quad(&mut pos, &mut uv, vec3(-w, y0, -l), vec3(-w, y0, l), vec3(-w, y1, l), vec3(-w, y1, -l), 1.0, 1.0);
    quad(&mut pos, &mut uv, vec3(w, y0, l), vec3(w, y0, -l), vec3(w, y1, -l), vec3(w, y1, l), 1.0, 1.0);
    quad(&mut pos, &mut uv, vec3(-w, y0, -l), vec3(w, y0, -l), vec3(w, y1, -l), vec3(-w, y1, -l), 1.0, 1.0);
    quad(&mut pos, &mut uv, vec3(w, y0, l), vec3(-w, y0, l), vec3(-w, y1, l), vec3(w, y1, l), 1.0, 1.0);
    (pos, uv)
}

fn main() {
    let mut app = App::new("gallery", W, H);

    let floor_img = app.image_text(&FLOOR, &[('d', Color::DARK_GRAY), ('s', Color::LIGHT_GRAY)]);
    let wall_img = app.image_text(&WALL, &[('m', Color::rgb(150, 90, 60)), ('d', Color::rgb(70, 40, 30))]);
    let crate_img = app.image_text(&CRATE, &[('k', Color::rgb(60, 35, 15)), ('y', Color::BROWN)]);
    let hover_img = app.image_text(
        &HOVER,
        &[('o', Color::DARK_BLUE), ('w', Color::WHITE), ('r', Color::RED)],
    );
    let arrow_img = app.image_text(&ARROW, &[('w', Color::WHITE)]);

    let (fp, fu) = floor_parts();
    let floor_mesh = app.mesh_uv(&fp, &fu);
    let (wp, wu) = wall_parts();
    let wall_mesh = app.mesh_uv(&wp, &wu);
    let (cp, cu) = craft_parts();
    let craft_mesh = app.mesh_uv(&cp, &cu);

    let mut hum = Tone::new(Wave::Saw, 90.0, 0.5); // 45 whole waves: it joins up with itself
    hum.attack = 0.0;
    hum.fade = 0.0;
    let engine = app.sound("engine", hum);

    // on the ring the craft drives when up and left are held (radius 12 / (PI/2)), in order
    let gates = [
        vec3(-2.3, 0.0, -2.04),
        vec3(-8.92, 0.0, 1.78),
        vec3(-8.92, 0.0, 9.42),
        vec3(-2.3, 0.0, 13.24),
        vec3(4.32, 0.0, 9.42),
        vec3(4.32, 0.0, 1.78),
    ];
    let gate_colors = [Color::RED, Color::YELLOW, Color::GREEN, Color::CYAN, Color::PURPLE, Color::ORANGE];
    let crates: [(f32, f32); 5] = [(-15.0, -6.0), (16.0, 0.0), (-6.0, -16.0), (16.0, 10.0), (-14.0, 12.0)];

    let mut x = 0.0f32;
    let mut z = 0.0f32;
    let mut yaw = 0.0f32;
    let mut speed = 0.0f32;
    let mut gate: i32 = 0;
    let mut time_left = 90.0f32;
    let mut won = false;
    let mut over = false;
    let mut bump_cool = 0.0f32;
    let mut engine_on = false;

    while app.next() {
        let dt = app.dt();

        // 1. rules: nothing moves once the game is won or lost
        if !won && !over {
            if app.down(Key::Left) {
                yaw += TURN * dt;
            }
            if app.down(Key::Right) {
                yaw -= TURN * dt;
            }
            let target = if app.down(Key::Down) {
                -4.0
            } else if app.down(Key::Up) {
                TOP_SPEED
            } else {
                0.0
            };
            let step = 8.0 * dt;
            if speed < target {
                speed = (speed + step).min(target);
            } else {
                speed = (speed - step).max(target);
            }
            x += -sin(yaw) * speed * dt;
            z += -cos(yaw) * speed * dt;

            // the walls: stop at the limit and bounce back, with a pause between sounds
            bump_cool = (bump_cool - dt).max(0.0);
            let mut hit = false;
            if x > LIMIT {
                x = LIMIT;
                hit = true;
            }
            if x < -LIMIT {
                x = -LIMIT;
                hit = true;
            }
            if z > LIMIT {
                z = LIMIT;
                hit = true;
            }
            if z < -LIMIT {
                z = -LIMIT;
                hit = true;
            }
            if hit {
                speed = -speed * 0.5;
                if bump_cool <= 0.0 {
                    app.play(Sound::HIT);
                    bump_cool = 0.5;
                }
            }

            // the gates, in order
            if gate < 6 && spheres_touch(vec3(x, 0.0, z), 1.0, gates[gate as usize], 1.5) {
                gate += 1;
                app.play(Sound::COIN);
                if gate == 6 {
                    won = true;
                    app.play(Sound::WIN);
                }
            }

            // the clock
            if !won {
                time_left -= dt;
                if time_left <= 0.0 {
                    time_left = 0.0;
                    over = true;
                    app.play(Sound::LOSE);
                }
            }
        }

        // the engine: it rises with the speed, and stops once at the end
        let running = !won && !over;
        if running {
            app.volume(0.3).pitch(1.0 + speed.max(0.0) * 0.1).play_loop(engine);
        } else if engine_on {
            app.stop(engine);
        }
        engine_on = running;

        // 2. picture: clear first, then draw back to front
        app.clear(Color::SKY);
        app.camera_orbit(vec3(x, 0.0, z), yaw, 0.5, 8.0);

        app.texture(floor_img);
        app.name("floor");
        app.draw_mesh(floor_mesh, vec3(0.0, 0.0, 0.0), 1.0, Color::WHITE);

        app.texture(wall_img);
        app.name("walls");
        app.draw_mesh(wall_mesh, vec3(0.0, 0.0, 0.0), 1.0, Color::WHITE);

        for &(cx, cz) in crates.iter() {
            app.texture(crate_img);
            app.cube(vec3(cx, 1.0, cz), vec3(2.0, 2.0, 2.0), Color::WHITE);
        }

        for i in 0..6 {
            let k = i as i32;
            let g = gates[i];
            let col = if k < gate {
                Color::DARK_GRAY
            } else if k == gate {
                gate_colors[i]
            } else {
                Color::LIGHT_GRAY
            };
            app.cube(vec3(g.x - 1.7, 1.5, g.z), vec3(0.3, 3.0, 0.3), col);
            app.cube(vec3(g.x + 1.7, 1.5, g.z), vec3(0.3, 3.0, 0.3), col);
            app.name_i("gate", k).cube(vec3(g.x, 3.0, g.z), vec3(3.4, 0.3, 0.3), col);
        }

        app.turn(yaw, 0.0, 0.0);
        app.texture(hover_img);
        app.name("craft");
        app.draw_mesh(craft_mesh, vec3(x, 0.0, z), 1.0, Color::WHITE);

        // 2D on top: the arrow points at the next gate, the clock and the result
        if running {
            let g = gates[gate as usize];
            let dx = g.x - x;
            let dz = g.z - z;
            let fx = -sin(yaw);
            let fz = -cos(yaw);
            let rx = cos(yaw);
            let rz = -sin(yaw);
            let a = dx * rx + dz * rz; // to the right of the craft
            let b = dx * fx + dz * fz; // ahead of the craft
            app.tint(gate_colors[gate as usize]);
            app.rotate(-atan2(a, b));
            app.name("arrow");
            app.sprite(arrow_img, W - 27 - 6, 6, 3);
        }
        app.name("gates").text(8, 8, 2, Color::WHITE, &format!("GATE {} OF 6", gate));
        app.name("clock").text(8, 28, 2, Color::WHITE, &format!("TIME {}", (time_left + 0.5) as i32));
        app.name("speed").text(8, 48, 2, Color::WHITE, &format!("SPEED {}", speed.max(0.0) as i32));
        if won {
            let s = "YOU WON";
            app.name("result").text((W - app.text_width(s, 3)) / 2, 70, 3, Color::YELLOW, s);
        }
        if over {
            let s = "TIME UP";
            app.name("result").text((W - app.text_width(s, 3)) / 2, 70, 3, Color::RED, s);
        }

        // 3. what the script can print and test
        app.state_i("gate", gate);
        app.state_f("speed", speed);
        app.state_f("time_left", time_left);
        app.state_b("won", won);
        app.state_b("over", over);
        app.state_f("x", x);
        app.state_f("z", z);
        app.state_f("heading", yaw);
        app.check(x.abs() <= LIMIT && z.abs() <= LIMIT, "the craft stays between the walls");
        app.check(time_left >= 0.0, "the clock never goes below zero");
    }
}
