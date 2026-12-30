// worldlib::pointed - what is under a point of the picture, in words, for a report (worldvk's report.rs): a zombie, an animal, a thing of the
// world, a house, the ground. It looks and changes nothing: a report is not on the tape of its session.

use crate::editor;
use crate::game::Game;
use crate::wildlife;

const METRES: f64 = 0.03; // of a game unit
const FOE_REACH: f64 = 6000.0;

// `eye` in game units (x east, y south, height), `dir` the way of the ray in the same axes, of any length.
pub fn pointed(game: &mut Game, eye: [f64; 3], dir: [f64; 3]) -> String {
    let n = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt().max(1.0e-9);
    let dir = [dir[0] / n, dir[1] / n, dir[2] / n];
    let (mut said, mut far) = editor::glance(game, eye, dir);
    let s = match &game.survival {
        Some(s) => s,
        None => return said,
    };
    let level = (dir[0] * dir[0] + dir[1] * dir[1]).sqrt(); // of the ray's length, as `far` is
    if let Some((i, t)) = s.foes.ray_hit(eye, dir, FOE_REACH) {
        if t * level < far {
            let z = &s.foes.list[i];
            far = t * level;
            said = format!("{} zombie {} at {} {}, {} m away", survival::foe::def(z.kind).name, z.id, z.x.round(), z.y.round(), (far * METRES).round());
        }
    }
    for a in s.wildlife.animals.iter() {
        let (base_name, r) = match a.kind {
            wildlife::DEER => ("deer", 30.0),
            wildlife::FOX => ("fox", 15.0),
            wildlife::RABBIT => ("rabbit", 10.0),
            wildlife::WOLF => ("wolf", 20.0),
            wildlife::BOAR => ("wild boar", 22.0),
            wildlife::CROW => ("crow", 10.0),
            _ => ("animal", 12.0),
        };
        let name = if a.alive() { format!("a {}", base_name) } else { format!("a dead {}", base_name) };
        let to = [a.x - eye[0], a.y - eye[1], a.z + a.altitude + r - eye[2]];
        let along = to[0] * dir[0] + to[1] * dir[1] + to[2] * dir[2];
        let off = to[0] * to[0] + to[1] * to[1] + to[2] * to[2] - along * along;
        if along > 0.0 && along * level < far && off < r * r {
            far = along * level;
            said = format!("{} at {} {}, {} m away", name, a.x.round(), a.y.round(), (far * METRES).round());
        }
    }
    said
}
