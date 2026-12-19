// Fang demo: rock, cube, ship, icosphere, stars, and an object that flies through
// the camera's near plane. Arrow keys (left/right/up/down) rotate the camera.


use fang::color::Color;
use fang::font;
use fang::host::Host;
use fang::math::{Mat4, Quat, Vec3};
use fang::mesh;
use fang::render::Renderer;
use fang::rng::Rng;
use fang::math::{cos, sin};

fn main() {
    let width = 640;
    let height = 360;
    let mut host = Host::new(width, height);
    let mut r = Renderer::new(width, height);
    r.fog_color = Color::rgb(8, 10, 24);
    r.fog_start = 15.0;
    r.fog_end = 60.0;
    r.light_dir = Vec3::new(0.5, 0.8, 0.6);
    r.camera.position = Vec3::new(0.0, 0.0, 6.0);

    let rock = mesh::rock(3, 2, 0.25);
    let rock2 = mesh::rock(11, 2, 0.2);
    let cube = mesh::cube(1.4);
    let ship = mesh::ship();
    let ball = mesh::icosphere(2);

    // stars on a big sphere
    let mut rng = Rng::new(12345);
    let mut stars: Vec<Vec3> = Vec::new();
    for _i in 0..200 {
        stars.push(rng.unit_vec3() * 120.0);
    }

    let mut yaw = 0.0f32;
    let mut pitch = 0.0f32;
    let mut t = 0.0f32;
    let mut frame: u32 = 0;

    loop {
        let input = match host.poll() {
            Some(i) => i,
            None => break,
        };
        let dt = input.dt;
        t += dt;
        if input.left() {
            yaw += 1.2 * dt;
        }
        if input.right() {
            yaw -= 1.2 * dt;
        }
        if input.up() {
            pitch += 1.0 * dt;
        }
        if input.down() {
            pitch -= 1.0 * dt;
        }
        if input.restart() {
            yaw = 0.0;
            pitch = 0.0;
        }
        let qy = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), yaw);
        let qx = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), pitch);
        r.camera.orientation = qy.mul(qx).normalized();

        r.begin_frame(Color::rgb(8, 10, 24));

        for i in 0..stars.len() {
            r.draw_point_3d(stars[i], 1 + (i as i32 % 2), Color::rgb(220, 220, 255));
        }

        // axes at the origin
        r.draw_line_3d(Vec3::new(-2.0, -2.0, -3.0), Vec3::new(2.0, -2.0, -3.0), Color::RED);
        r.draw_line_3d(Vec3::new(-2.0, -2.0, -3.0), Vec3::new(-2.0, 0.0, -3.0), Color::GREEN);
        r.draw_line_3d(Vec3::new(-2.0, -2.0, -3.0), Vec3::new(-2.0, -2.0, -6.0), Color::BLUE);

        // slowly rotating rock
        let q = Quat::from_axis_angle(Vec3::new(0.3, 1.0, 0.2), t * 0.6);
        r.draw_mesh(&rock, &Mat4::trs(Vec3::new(-2.5, 0.5, -4.0), q, 1.2), Color::rgb(160, 140, 120));

        // cube at medium depth
        let q = Quat::from_axis_angle(Vec3::new(1.0, 1.0, 0.0), t * 0.9);
        r.draw_mesh(&cube, &Mat4::trs(Vec3::new(3.0, -0.5, -9.0), q, 1.0), Color::rgb(80, 150, 230));

        // ship
        let q = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), t * 0.8);
        r.draw_mesh(&ship, &Mat4::trs(Vec3::new(0.0, -0.6, -2.5), q, 1.5), Color::rgb(230, 230, 240));

        // far icosphere, partly fogged
        r.draw_mesh(&ball, &Mat4::trs(Vec3::new(2.0, 3.0, -40.0), Quat::IDENTITY, 6.0), Color::rgb(240, 120, 60));

        // wireframe ball
        r.draw_wire(&ball, &Mat4::trs(Vec3::new(-6.0, 2.0, -10.0), Quat::IDENTITY, 2.0), Color::GREEN);

        // object flying through the camera (crosses the near plane and goes behind)
        let oz = 6.0 + 10.0 * sin(t * 0.7);
        let ox = 0.25 * cos(t * 1.3);
        let q = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 1.0), t * 2.0);
        r.draw_mesh(&rock2, &Mat4::trs(Vec3::new(ox, 0.1, oz), q, 1.0), Color::rgb(200, 90, 90));

        font::draw_text(&mut r.fb, 8, 8, 2, Color::WHITE, "FANG DEMO");
        font::draw_text(&mut r.fb, 8, 28, 1, Color::YELLOW, "FRAME");
        font::draw_number(&mut r.fb, 44, 28, 1, Color::YELLOW, frame);

        host.present(&r.fb);
        frame += 1;
    }
}
