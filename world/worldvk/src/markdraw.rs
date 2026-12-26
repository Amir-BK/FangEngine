// markdraw - the map's markers (worldlib's markers.rs) in the world, to find the way by: a pin over the marked place with its name and how far it is,
// seen through whatever stands before it. Whether they are shown: the setting "Markers in World", and as long as nobody touched that the way to
// play (survival's mode.rs, `markers`).

use fang::camera::Camera;
use fang::color::Color;
use fang::math::{tan, Vec3};
use fangvk::gpu::Gpu;
use worldlib::farmap::Layer;
use worldlib::game::Game;
use worldlib::markers::world_of;
use worldlib::worldmap::METRE;

use crate::map::pin;
use crate::screen;

const OVER: f64 = 2.4 * METRE; // the pin's foot over the ground: over a head
const KEEP: usize = 60000; // vertices of the overlay they leave to what is drawn after them

// Under everything else of the overlay. `far`: the far view's maps, for the ground where there are no chunks. `last`: what the log was told.
pub fn draw(gpu: &mut Gpu, game: &Game, camera: &Camera, far: Option<&Layer>, last: &mut String) {
    // the windows that take the screen, the dead, and who looks down the sights have none (a pin stands just where one aims)
    if let Some(s) = &game.survival {
        if s.dead || s.ui_open() || s.sights.up {
            return;
        }
    }
    if game.led.as_ref().map_or(false, |l| l.bag_open) {
        return;
    }
    let (w, h) = (gpu.width() as f32, gpu.height() as f32);
    let u = (h / 720.0).max(0.7);
    let text = screen::size(12.0 * u);
    let z = 17.0 * u;
    let (forward, right, up) = (camera.forward(), camera.right(), camera.up());
    let focal = 0.5 * h / tan(0.5 * camera.fov_y);
    let (px, py, _) = game.at();
    // how far, which, and where on the screen
    let mut seen: Vec<(f64, usize, f32, f32)> = Vec::new();
    for i in game.markers.here(&world_of(&game.world)) {
        let m = &game.markers.list[i];
        let v = Vec3::new(((m.x - game.ox) * 0.01) as f32, ((ground(game, far, m.x, m.y) + OVER) * 0.01) as f32, ((m.y - game.oy) * 0.01) as f32) - camera.position;
        let d = v.dot(forward);
        if d < 0.3 {
            continue;
        }
        let x = 0.5 * w + v.dot(right) / d * focal;
        let y = 0.5 * h - v.dot(up) / d * focal;
        if x > -z && x < w + z && y > 0.0 && y < h + 2.0 * z {
            seen.push((((m.x - px) * (m.x - px) + (m.y - py) * (m.y - py)).sqrt() / METRE, i, x, y));
        }
    }
    if std::env::var("FANG_SURVHUD_LOG").is_ok() {
        let now = seen.iter().map(|s| format!(" {} ({} m)", game.markers.list[s.1].name, s.0 as i32 / 100 * 100)).collect::<String>();
        if now != *last {
            eprintln!("survhud: in the world:{}", now);
            *last = now;
        }
    }
    // the nearest lies on top, and of names that would lie over one another the nearest one's is there
    seen.sort_by(|a, b| b.0.total_cmp(&a.0));
    for s in seen.iter() {
        pin(gpu, s.2, s.3, z);
    }
    let mut taken: Vec<[i32; 4]> = Vec::new();
    for s in seen.iter().rev() {
        if gpu.hud_room() < KEEP {
            break;
        }
        let words = format!("{}  {}", game.markers.list[s.1].name, distance(s.0));
        let wide = gpu.hud_label_width(text, &words);
        let (x, y) = (s.2 as i32 - wide / 2, (s.3 - 1.3 * z) as i32 - 9 * text);
        let mine = [x - 2 * text, y - text, x + wide + 2 * text, y + 8 * text];
        if taken.iter().any(|t| mine[0] < t[2] && mine[2] > t[0] && mine[1] < t[3] && mine[3] > t[1]) {
            continue;
        }
        gpu.hud_label(x, y, text, WHITE, 0.95, &words);
        taken.push(mine);
    }
}

const WHITE: Color = Color { r: 255, g: 255, b: 255 };

// The height of the ground or the water at a place, however far off.
fn ground(game: &Game, far: Option<&Layer>, x: f64, y: f64) -> f64 {
    if game.world.get((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32).is_some() {
        return game.world.footing(x, y).max(game.world.water(x, y));
    }
    // (beyond the maps it is so far away that its height hardly shows)
    far.and_then(|l| l.ground_at(x, y)).map_or(0.0, |g| g.h)
}

fn distance(metres: f64) -> String {
    if metres < 1000.0 {
        format!("{} m", metres as i32)
    } else {
        format!("{}.{} km", metres as i32 / 1000, metres as i32 % 1000 / 100)
    }
}
