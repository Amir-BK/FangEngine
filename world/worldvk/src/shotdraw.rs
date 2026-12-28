// shotdraw - what one sees of a shot beside the star at its muzzle (worldlib's survive_held.rs builds that): the streak of its round, the soft glow of
// the flash and the light it throws on what is round it. The player's and everybody's. Owner: the fight slice.

use fang::color::Color;
use fang::math::Vec3;
use fangvk::gpu::{DAY_HEAD, DAY_LAMPS};
use fangvk::mesh::{push_ribbon, Puff, Vertex};
use worldlib::game::Game;
use worldlib::survive_held::{MuzzleFlash, FLASH_LIFE, GLOW_LIFE};

const NEAR: f32 = 2.2; // a hundred game units each: nearer to the eye than this a streak is no wider on the screen than there
const LIT_FROM: f64 = 5000.0; // game units from the eye: no light from a shot farther off,
const LIT_BY: usize = 4; // and from no more than so many at once
const LIGHT: f32 = 0.55; // of a rifle's flash, as strong as a grenade's is 2.6

// A shot's streak from `a` to `b`, all of it: from the muzzle on. What is near the eye is drawn narrower, or from the hip in a narrow room, where the
// camera is right behind the gun, it would be a wall across the view.
pub fn streak(a: Vec3, b: Vec3, half: f32, eye: Vec3, light: Vec3, color: Color, out: &mut Vec<Vertex>) {
    let way = b - a;
    let long = way.length();
    if long < 1.0e-4 {
        return;
    }
    let d = way * (1.0 / long);
    // between which places along it it is near the eye
    let mid = (eye - a).dot(d);
    let off = (a + d * mid - eye).length_sq();
    if off >= NEAR * NEAR {
        push_ribbon(a, b, half, eye, light, color, out);
        return;
    }
    let reach = (NEAR * NEAR - off).sqrt();
    let from = (mid - reach).max(0.0).min(long);
    let to = (mid + reach).max(0.0).min(long);
    if from > 0.0 {
        push_ribbon(a, a + d * from, half, eye, light, color, out);
    }
    // in pieces, each as wide as its middle may be
    let mut s = from;
    while s < to - 1.0e-4 {
        let far = (a + d * s - eye).length();
        let e = (s + (far * 0.25).max(0.02)).min(to);
        let m = (a + d * ((s + e) * 0.5) - eye).length();
        push_ribbon(a + d * s, a + d * e, half * (m / NEAR).min(1.0), eye, light, color, out);
        s = e;
    }
    if to < long {
        push_ribbon(a + d * to, b, half, eye, light, color, out);
    }
}

// The glow of the flashes, into the puffs: three soft balls along the barrel's way, the biggest at the muzzle, so that from the side it is a tongue of
// fire and from behind a burst.
pub fn glow(game: &Game, flashes: &[MuzzleFlash], puffs: &mut Vec<Puff>) {
    for f in flashes.iter().filter(|f| f.age < FLASH_LIFE) {
        // (down the sights small and thin: it must not hide what is aimed at)
        let left = (1.0 - 0.7 * f.age / FLASH_LIFE) as f32 * if f.sights { 0.55 } else { 1.0 };
        let size = f.size() * 0.01 * if f.sights { 0.24 } else { 0.55 };
        let at = Vec3::new(((f.at[0] - game.ox) * 0.01) as f32, (f.at[2] * 0.01) as f32, ((f.at[1] - game.oy) * 0.01) as f32);
        for (ahead, wide, strong) in [(1.2f32, 4.4f32, 0.85f32), (3.2, 3.2, 0.7), (4.9, 2.2, 0.55)] {
            puffs.push(Puff::flash(at + f.forward * (size * ahead), size * wide, Color::rgb(255, 176, 74), left * strong));
        }
    }
}

// Their light, into the light's block from lamp `n` on (night_scene.glsl: from 6 a fire's light). Returns the next free one. The nearest to the eye first. By day
// (`night` 0) there is none to be seen.
pub fn lamps(game: &Game, flashes: &[MuzzleFlash], block: &mut [f32], n: usize, night: f32) -> usize {
    if night < 0.05 {
        return n;
    }
    let far = |f: &MuzzleFlash| (f.at[0] - game.cam.x) * (f.at[0] - game.cam.x) + (f.at[1] - game.cam.y) * (f.at[1] - game.cam.y);
    let mut near: Vec<&MuzzleFlash> = flashes.iter().filter(|f| f.age < GLOW_LIFE && far(f) < LIT_FROM * LIT_FROM).collect();
    near.sort_by(|a, b| far(a).partial_cmp(&far(b)).unwrap_or(std::cmp::Ordering::Equal));
    let mut n = n;
    for f in near.iter().take(LIT_BY) {
        if n >= DAY_LAMPS {
            break;
        }
        let left = (1.0 - f.age / GLOW_LIFE) as f32;
        let o = (DAY_HEAD + n) * 4;
        // (a little ahead of the muzzle, or the gun and the hands would have it all)
        block[o] = ((f.at[0] - game.ox) * 0.01) as f32 + f.forward.x * 0.3;
        block[o + 1] = (f.at[2] * 0.01) as f32 + f.forward.y * 0.3 + 0.1;
        block[o + 2] = ((f.at[1] - game.oy) * 0.01) as f32 + f.forward.z * 0.3;
        block[o + 3] = 6.0 + LIGHT * night * f.size() / 3.2 * left;
        n += 1;
    }
    n
}
