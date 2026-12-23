// boatview - a picture of the boats of boatmodel.rs, to look at what they are made of. Software renderer, FANG v2 frames
// (bridge/snapshot.mjs writes them to a PNG).
//   boatview KIND [PAINT]    KIND row|motor: the boat from the side, above and both quarters, in water at its still level, and far off
//   boatview KIND PAINT DEG  one boat close up, turned DEG degrees
//   boatview paints KIND     the four paints
//   boatview sit KIND DEG [PHASE]  somebody in it, turned DEG degrees; PHASE of the rower's stroke in degrees (none: resting)
// From Git Bash (build first: bash tools/wsl.sh EXAMPLES=boatview tools/build-rustc.sh):
//   MSYS_NO_PATHCONV=1 node bridge/snapshot.mjs --frames 1 --out build/p.png -- wsl -d rattle -u root -- /mnt/.../build/boatview-rustc motor

use fang::batch::{Batch, MAT_PLAIN};
use fang::color::Color;
use fang::host::Host;
use fang::math::{Mat4, Quat, Vec3, PI};
use fang::render::Renderer;
use worldlib::boatmodel::{at_rest, boat_mesh, bones, Moving, MOTOR, ROW};
use worldlib::boats::{rowing, seated_in};
use worldlib::character::Character;
use worldlib::shapes::{pt, quad_pts};

const W: i32 = 1280;
const H: i32 = 900;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 3 && args[1] == "sit" {
        seated(if args[2] == "motor" { MOTOR } else { ROW }, args[3].parse().expect("a heading in degrees"), if args.len() > 4 { Some(args[4].parse().expect("a phase in degrees")) } else { None });
        return;
    }
    let paints = args.len() > 2 && args[1] == "paints";
    let name = if paints { &args[2] } else if args.len() > 1 { &args[1] } else { "" };
    if name != "row" && name != "motor" {
        eprintln!("usage: boatview row|motor [PAINT] | boatview paints row|motor");
        std::process::exit(2);
    }
    let kind = if name == "motor" { MOTOR } else { ROW };
    let paint: u8 = if !paints && args.len() > 2 { args[2].parse().expect("a paint") } else { if kind == ROW { 1 } else { 0 } };
    let close = args.len() > 3;
    let turn: f32 = if close { args[3].parse().expect("a heading in degrees") } else { 0.0 };
    let scale = if close { 2.9 } else if kind == MOTOR { 1.0f32 } else { 1.35 };
    let mut r = Renderer::new(W, H);
    r.light_dir = Vec3::new(-0.35, 0.8, 0.5);
    r.ambient = 0.45;
    r.fog_color = Color::rgb(186, 200, 214);
    r.fog_start = 900.0;
    r.fog_end = 1000.0;
    let pitch = 30.0f32 * PI / 180.0;
    r.camera.fov_y = 24.0 * PI / 180.0;
    r.camera.near = 0.2;
    r.camera.far = 900.0;
    r.camera.orientation = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), -pitch);
    let dist = 15.0f32;
    r.camera.position = Vec3::new(0.0, fang::math::sin(pitch), fang::math::cos(pitch)) * dist;
    // where each stands in the picture (x, y up), its heading, how far it is tipped towards the eye, and whether it is in water
    let views: [(f32, f32, f32, f32, bool, bool); 6] = [
        (-2.0, 1.55, 0.0, -30.0, false, false), // the side, level with the eye
        (2.0, 1.55, 0.0, 60.0, false, false),   // from straight above
        (-2.0, 0.0, 35.0, 0.0, true, false),    // bow quarter, afloat
        (2.0, 0.0, 145.0, 8.0, true, false),    // stern quarter, afloat
        (-2.0, -1.55, 215.0, 14.0, false, false),
        (2.0, -1.55, 35.0, 0.0, true, true),    // the far mesh
    ];
    let mut host = Host::new(W, H);
    while host.poll().is_some() {
        r.begin_frame(Color::rgb(186, 200, 214));
        for i in 0..(if close { 1 } else { 6 }) {
            let v = if close { (0.0, 0.0, turn, 6.0, true, false) } else { views[i] };
            let up = Vec3::new(0.0, fang::math::cos(pitch), -fang::math::sin(pitch));
            let at = Vec3::new(v.0, 0.0, 0.0) + up * v.1;
            let model = Mat4::translation(at)
                .mul(&Mat4::rotation_x(v.3 * PI / 180.0))
                .mul(&Mat4::rotation_y(v.2 * PI / 180.0))
                .mul(&Mat4::scaling(scale));
            let p = if paints { (i % 4) as u8 } else { paint };
            let mesh = boat_mesh(kind, p, v.5);
            let moving = if i == 3 && kind == ROW {
                Moving { sweep: 0.45, dip: 0.36, steer: 0.0, spin: 0.0, shipped: false }
            } else if i == 3 || i == 4 {
                Moving { sweep: -0.5, dip: 0.02, steer: 0.7, spin: 0.4, shipped: false }
            } else {
                at_rest()
            };
            let m = if i == 4 && kind == ROW { at_rest() } else { moving };
            let m = if close && i == 0 { Moving { sweep: 0.3, dip: 0.3, steer: 0.0, spin: 0.0, shipped: false } } else { m };
            r.draw_skinned(&mesh, &bones(kind, &m), &model);
            if v.4 {
                let mut water = Batch::new();
                water.mat = MAT_PLAIN;
                let q = [model.transform_point(pt(-115.0, 0.0, -55.0)), model.transform_point(pt(115.0, 0.0, -55.0)), model.transform_point(pt(115.0, 0.0, 55.0)), model.transform_point(pt(-115.0, 0.0, 55.0))];
                quad_pts(&mut water, q[0], q[1], q[2], q[3], model.transform_point(pt(0.0, -30.0, 0.0)), Color::rgb(46, 112, 150));
                water.finish();
                r.draw_batch(&water, Vec3::ZERO);
            }
            if i == 0 {
                eprintln!("triangles near {} far {}", mesh.triangle_count(), boat_mesh(kind, p, true).triangle_count());
            }
        }
        host.present(&r.fb);
    }
}

// Somebody in a boat, close up: the software renderer's picture of Character::sit.
fn seated(kind: u8, turn: f32, phase: Option<f32>) {
    let mut r = Renderer::new(W, H);
    r.light_dir = Vec3::new(-0.35, 0.8, 0.5);
    r.ambient = 0.45;
    r.fog_color = Color::rgb(186, 200, 214);
    r.fog_start = 900.0;
    r.fog_end = 1000.0;
    let pitch = 14.0f32 * PI / 180.0;
    r.camera.fov_y = 24.0 * PI / 180.0;
    r.camera.near = 0.2;
    r.camera.far = 900.0;
    r.camera.orientation = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), -pitch);
    let back = if kind == MOTOR { 5.2f32 } else { 4.2 };
    r.camera.position = Vec3::new(0.0, 0.3 + fang::math::sin(pitch) * back, fang::math::cos(pitch) * back);
    let engine = if phase.is_some() { 1.0 } else { 0.0 };
    let m = if kind == MOTOR {
        Moving { sweep: 0.0, dip: 0.0, steer: 0.4, spin: 0.0, shipped: false }
    } else {
        rowing(phase.unwrap_or(0.0) * PI / 180.0, engine)
    };
    let mut ch = Character::new();
    ch.sit(seated_in(kind, &m, false), 0.5);
    let view = Mat4::rotation_y(turn * PI / 180.0);
    let mesh = boat_mesh(kind, if kind == ROW { 1 } else { 0 }, false);
    let mut host = Host::new(W, H);
    while host.poll().is_some() {
        r.begin_frame(Color::rgb(186, 200, 214));
        r.draw_skinned(&mesh, &bones(kind, &m), &view);
        let at = view.mul(&ch.pose(0.0, 0.0));
        r.draw_skinned(ch.mesh(), ch.bones(), &at);
        let mut water = Batch::new();
        water.mat = MAT_PLAIN;
        let q = [view.transform_point(pt(-115.0, 0.0, -55.0)), view.transform_point(pt(115.0, 0.0, -55.0)), view.transform_point(pt(115.0, 0.0, 55.0)), view.transform_point(pt(-115.0, 0.0, 55.0))];
        quad_pts(&mut water, q[0], q[1], q[2], q[3], view.transform_point(pt(0.0, -30.0, 0.0)), Color::rgb(46, 112, 150));
        water.finish();
        r.draw_batch(&water, Vec3::ZERO);
        host.present(&r.fb);
    }
}
