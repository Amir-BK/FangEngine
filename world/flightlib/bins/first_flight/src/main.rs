// first_flight - an An-2 takes off by itself from a flat field, and a picture is taken from behind: prints its flight and writes flight.ppm.

use std::io::Write;

use fang::color::Color;
use fang::math::{Mat4, Quat, Vec3};
use fang::mesh::Mesh;
use fang::render::Renderer;
use flightlib::an2::An2;
use flightlib::model::{CameraKind, FlatGround, Plane, Surface};
use flightlib::pilot::Pilot;
use flightlib::units;

fn main() {
    let ground = FlatGround::new(0.0, Surface::Grass);
    let mut plane = Plane::parked(0.0, 0.0, 0.0, 0.0); // metres; heading 0 is north, -z
    let mut pilot = Pilot::takeoff(&plane);
    let dt = 1.0 / 60.0;
    for frame in 0..1501 {
        let controls = pilot.controls(&plane, dt);
        plane.step(dt, &controls, &ground);
        if frame % 300 == 0 {
            let r = plane.readouts();
            println!("{:>2} s  {:>3.0} km/h  {:>3.0} m high  {}", frame / 60, r.ias_kmh, r.altitude_agl.max(0.0), if r.on_ground { "on the ground" } else { "flying" });
        }
    }
    if plane.crashed() {
        println!("crashed: {}", plane.crash_reason().name());
    }

    let mut r = Renderer::new(640, 360);
    let sky = Color::rgb(150, 184, 214);
    r.fog_color = sky;
    let (eye, target, up) = plane.camera(CameraKind::Chase);
    r.camera.position = units::to_render(eye); // the picture is in renderer units, 3 m each
    r.camera.orientation = units::look_quat(eye, target, up);
    r.begin_frame(sky);
    // a field of squares below, to see the height by
    let mut square = Mesh::new();
    let a = square.add_vertex(Vec3::new(-8.0, 0.0, -8.0));
    let b = square.add_vertex(Vec3::new(-8.0, 0.0, 8.0));
    let c = square.add_vertex(Vec3::new(8.0, 0.0, 8.0));
    let d = square.add_vertex(Vec3::new(8.0, 0.0, -8.0));
    square.add_triangle(a, b, c);
    square.add_triangle(a, c, d);
    square.compute_bounds();
    let still = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), 0.0);
    let below = units::to_render(plane.pos);
    for j in -20..21 {
        for i in -20..21 {
            let at = Vec3::new(((below.x / 16.0).floor() + (i as f32)) * 16.0, 0.0, ((below.z / 16.0).floor() + (j as f32)) * 16.0);
            let color = if (i + j) & 1 == 0 { Color::rgb(116, 142, 78) } else { Color::rgb(134, 156, 88) };
            r.draw_mesh(&square, &Mat4::trs(at, still, 1.0), color);
        }
    }
    let an2 = An2::new();
    an2.draw(&mut r, &units::render_matrix(&plane.model_matrix(), Vec3::ZERO), &plane.pose(), plane.rpm, false);

    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice("P6\n640 360\n255\n".as_bytes());
    for i in 0..640 * 360 {
        out.extend_from_slice(&r.fb.color[i * 4..i * 4 + 3]);
    }
    let written = std::fs::File::create("flight.ppm").and_then(|mut f| f.write_all(&out));
    if written.is_err() {
        println!("flight.ppm cannot be written here");
    }
}
