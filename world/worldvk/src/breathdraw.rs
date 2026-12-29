// breathdraw - the breath of people in the cold: small soft balls of vapour (fangvk's Puff::breath) that leave the mouth with every breath out, slow
// down, rise a little and go with the wind. How cold it is says worldlib's skies.rs (Skies::chill), when and how hard somebody breathes out
// his own figure (Character::exhale), so the vapour goes with the chest: quick and thick after a sprint, none while the breath is held. Everybody who
// is drawn as a person has it (figures.rs collects the mouths); the dead have none, nor the zombies. A wisp stays where it was breathed, so that
// a head that turns does not take it along: hence a list, moved on by the game's own seconds, and a tape plays the same. Down the sights one's own
// figure is not drawn, so nothing is breathed over what one aims at. Pictures only.

use fang::color::Color;
use fang::math::{cos, exp2, sin, Vec3};
use fangvk::mesh::Puff;
use worldgen::hash::hash2;
use worldlib::game::Game;

use crate::figures::Mouth;

const A_SECOND: f64 = 14.0; // wisps that somebody who breathes out leaves in a second
const LASTS: f64 = 2.1;     // seconds, in calm air
const MOST: usize = 500;    // in the air at once
const FADES: [f32; 2] = [9.0, 13.0]; // units from the eye (27 to 39 m): thinner, and beyond it none
const NARROW: f32 = 0.014;  // the radius at the lips, units (4 cm),
const WIDE: f32 = 0.085;    // and at the end (26 cm)
const THICK: f32 = 0.55;    // how little one sees through one of them, at most
const LEAVES: f32 = 0.42;   // units a second (1.3 m/s) out of the mouth, more after a sprint
const SLOWS: f32 = 4.0;     // half of that is gone every 1 / SLOWS seconds
const RISES: f32 = 0.05;    // units a second: it is warm
const BLOWN: f32 = 0.9;     // units a second in the strongest wind; less than the wind itself, there is a head in front of it
const INDOORS: f64 = 0.6;   // of the cold outside is left in a house: nobody heats

struct Wisp {
    at: [f64; 3], // game units: x, y and the height
    go: Vec3,     // units a second, in the renderer's axes
    wind: Vec3,   // what that comes to
    age: f64,
    lasts: f64,
    thick: f32,
    seed: f32,
}

pub struct BreathDraw {
    list: Vec<Wisp>,
    last: f64, // the game's seconds at the last frame
    count: i32,
}

impl BreathDraw {
    pub fn new() -> BreathDraw {
        BreathDraw { list: Vec::new(), last: 0.0, count: 0 }
    }

    // Once a frame, when the figures have been drawn: their `mouths` (emptied here) breathe, and what hangs in the air goes into `puffs`.
    pub fn draw(&mut self, game: &Game, mouths: &mut Vec<Mouth>, puffs: &mut Vec<Puff>) {
        let now = game.seconds;
        let dt = now - self.last;
        let before = self.last;
        self.last = now;
        let skies = match &game.skies {
            Some(s) if dt >= 0.0 && dt < 1.0 => s,
            _ => {
                self.list.clear(); // no weather, or a jump in time
                mouths.clear();
                return;
            }
        };
        let eye = game.cam_pos;
        let blow = skies.blow.max(0.0).min(1.0);
        let a = skies.wind.dir as f32;
        let outside = Vec3::new(cos(a), 0.0, sin(a)) * (BLOWN * blow as f32);
        for w in self.list.iter_mut() {
            w.step(dt as f32);
        }
        self.list.retain(|w| w.age < w.lasts);
        // one wisp from everybody at each of these moments since the last frame (after a long one the last few will do)
        let end = (now * A_SECOND).floor();
        let first = (before * A_SECOND).floor().max(end - 4.0) + 1.0;
        for m in mouths.iter() {
            if first > end || (m.at - eye).length_sq() > FADES[1] * FADES[1] {
                continue;
            }
            let at = [m.at.x as f64 * 100.0 + game.ox, m.at.z as f64 * 100.0 + game.oy, m.at.y as f64 * 100.0];
            let mut cold = skies.chill(at[2]);
            if cold <= 0.01 || game.world.under(at[0], at[1], at[2]) {
                continue;
            }
            // (the height of the feet, more or less, is what a room asks for)
            let inside = game.world.indoors(at[0], at[1], at[2] - 45.0);
            if inside {
                cold *= INDOORS;
            }
            let wind = if inside { Vec3::new(0.0, 0.0, 0.0) } else { outside };
            let lasts = LASTS * (0.65 + 0.35 * cold) / (1.0 + if inside { 0.0 } else { 0.9 * blow });
            let mut k = first;
            while k <= end && self.list.len() < MOST {
                self.count = self.count.wrapping_add(1);
                let count = self.count;
                let dice = |n: i32| hash2(count, n, 733) as f32;
                let aside = Vec3::new(dice(1) - 0.5, dice(2) - 0.5, dice(3) - 0.5) * 0.10;
                let mut w = Wisp {
                    at: at,
                    go: m.out * (LEAVES * (0.55 + 0.45 * m.hard + 0.5 * m.fast)) + m.goes + aside,
                    wind: wind,
                    age: 0.0,
                    lasts: lasts * (0.75 + 0.5 * dice(4) as f64),
                    thick: THICK * cold as f32 * m.hard * (0.75 + 0.35 * m.fast),
                    seed: dice(5) * 997.0,
                };
                w.step((now - k / A_SECOND).max(0.0) as f32);
                self.list.push(w);
                k += 1.0;
            }
        }
        mouths.clear();
        for w in self.list.iter() {
            let at = Vec3::new(((w.at[0] - game.ox) * 0.01) as f32, (w.at[2] * 0.01) as f32, ((w.at[1] - game.oy) * 0.01) as f32);
            let far = (at - eye).length_sq().sqrt();
            let part = (w.age / w.lasts).min(1.0) as f32;
            let thin = (1.0 - part) * (1.0 - 0.6 * part) * (part * 12.0 + 0.35).min(1.0) * ((FADES[1] - far) / (FADES[1] - FADES[0])).max(0.0).min(1.0);
            if w.thick * thin < 0.004 {
                continue;
            }
            let wide = NARROW + (WIDE - NARROW) * (1.0 - (1.0 - part) * (1.0 - part));
            puffs.push(Puff::breath(at, wide, Color::rgb(236, 243, 250), w.thick * thin, w.seed, w.seed));
        }
    }
}

impl Wisp {
    fn step(&mut self, dt: f32) {
        // it comes to the wind's way: exactly, so that it is the same at every frame rate
        let left = exp2(-SLOWS * dt);
        let gone = (1.0 - left) / (SLOWS * 0.6931472);
        let to = self.wind + Vec3::new(0.0, RISES, 0.0);
        let way = to * dt + (self.go - to) * gone;
        self.go = to + (self.go - to) * left;
        self.at[0] += way.x as f64 * 100.0;
        self.at[1] += way.z as f64 * 100.0;
        self.at[2] += way.y as f64 * 100.0;
        self.age += dt as f64;
    }
}
