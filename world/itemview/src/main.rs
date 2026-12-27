// itemview - every thing that lies about, close, to look at what worldlib's survive_loot.rs and olditems.rs make of it. Software renderer, one frame
// (bridge/snapshot.mjs writes it to a PNG); tools/item-sheet.sh runs it.
//   itemview                 all of them, in the order of survival's item.rs, twelve in a row
//   itemview FROM TO         those with ids FROM to TO, six in a row; with `was` after them each as it was, before olditems.rs
//   itemview check           no picture: that each fits in the room it takes (the loot's rules go by that), and what it costs in triangles

use fang::batch::Batch;
use fang::color::Color;
use fang::host::Host;
use fang::math::{sin, cos, tan, Quat, Vec3, PI};
use fang::render::Renderer;
use survival::item;
use worldlib::shapes::{pt, quad_pts};
use worldlib::survive_loot::{item_meshes, shaped};

const W: i32 = 1600;
const H: i32 = 1000;
const GAP: f64 = 30.0; // from one to the next, larger than most
const OUT: f64 = 0.12; // so far it may stand out of its room: less than one sees

fn check() -> i32 {
    let (meshes, rooms) = item_meshes();
    let unit = pt(1.0, 0.0, 0.0).x as f64;
    let mut bad = 0;
    let (mut now, mut was) = (0, 0);
    for id in 0..item::COUNT {
        let (q, b) = (&rooms[id], &meshes[id]);
        let mut old = Batch::new();
        let _ = shaped(&mut old, 0.0, 0.0, 0.0, 0.0, id as u8);
        let mut far = 0.0f64;
        let mut foot = 1.0e9f64;
        for v in b.positions.iter() {
            let (x, y, z) = (v.x as f64 / unit, v.z as f64 / unit, v.y as f64 / unit);
            far = far.max(q.x0 - x).max(x - q.x1).max(q.y0 - y).max(y - q.y1).max(q.z0 - z).max(z - q.z1);
            foot = foot.min(z);
        }
        let hangs = foot - q.z0;
        now += b.triangle_count();
        was += old.triangle_count();
        let wrong = far > OUT || hangs > OUT;
        if wrong {
            bad += 1;
        }
        if wrong || b.triangle_count() != old.triangle_count() {
            println!("{} {:3} {}: {} triangles (was {}), {:.2} out of its room, {:.2} over the floor", if wrong { "FAIL" } else { "  ok" }, id, item::def(id as u8).name, b.triangle_count(), old.triangle_count(), far.max(0.0), hangs);
        }
    }
    println!("{} every thing fits in the room it takes and stands on the floor ({} do not); {} triangles for all of them, {} before", if bad == 0 { "PASS" } else { "FAIL" }, bad, now, was);
    bad
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "check" {
        std::process::exit(if check() == 0 { 0 } else { 1 });
    }
    let num: Vec<usize> = args.iter().skip(1).filter_map(|a| a.parse().ok()).collect();
    let was = args.iter().any(|a| a == "was");
    let (from, to, wide) = if num.len() >= 2 { (num[0], num[1].min(item::COUNT - 1), 6) } else { (0, item::COUNT - 1, 12) };
    let count = to + 1 - from;
    let rows = (count + wide - 1) / wide;
    let meshes = item_meshes().0;
    let mut b = Batch::new();
    let (x1, y1) = (wide as f64 * GAP, rows as f64 * GAP * 0.8);
    quad_pts(&mut b, pt(0.0, 0.0, 0.0), pt(x1, 0.0, 0.0), pt(x1, 0.0, y1), pt(0.0, 0.0, y1), pt(0.0, -9.0, 0.0), Color::rgb(118, 108, 96));
    for n in 0..count {
        let mut old = Batch::new();
        let _ = shaped(&mut old, 0.0, 0.0, 0.0, 0.0, (from + n) as u8);
        let one = if was { &old } else { &meshes[from + n] };
        // turned a little, as things lie, and seen from what is their front in the game
        let turn = 0.45f32;
        let at = pt((n % wide) as f64 * GAP + GAP * 0.5, 0.0, (n / wide) as f64 * GAP * 0.8 + GAP * 0.42);
        let base = b.positions.len() as u32;
        for v in one.positions.iter() {
            b.add_vertex(at + Vec3::new(v.x * cos(turn) + v.z * sin(turn), v.y, v.z * cos(turn) - v.x * sin(turn)));
        }
        for t in 0..one.colors.len() {
            b.add_tri(base + one.indices[3 * t], base + one.indices[3 * t + 1], base + one.indices[3 * t + 2], one.colors[t]);
        }
    }
    b.finish();
    let mut r = Renderer::new(W, H);
    r.light_dir = Vec3::new(-0.45, 0.8, 0.45);
    r.ambient = 0.45;
    r.fog_start = 900.0;
    r.fog_end = 1000.0;
    let fov = 20.0f32 * PI / 180.0;
    let pitch = 42.0f32 * PI / 180.0;
    let half = tan(fov * 0.5);
    let across = (x1 as f32) * 0.005 / (half * (W as f32) / (H as f32));
    let along = ((y1 as f32) * 0.005 * sin(pitch) + 0.06) / half;
    let dist = across.max(along) * 1.03;
    r.camera.fov_y = fov;
    r.camera.near = 0.05;
    r.camera.far = 900.0;
    r.camera.orientation = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), -pitch);
    r.camera.position = Vec3::new((x1 * 0.005) as f32, 0.02, (y1 * 0.005) as f32) + Vec3::new(0.0, sin(pitch), cos(pitch)) * dist;
    let mut host = Host::new(W, H);
    while host.poll().is_some() {
        r.begin_frame(Color::rgb(40, 44, 52));
        r.draw_batch(&b, Vec3::ZERO);
        host.present(&r.fb);
    }
}
