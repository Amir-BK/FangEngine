// weather_sounds - the weather heard (skies.rs): rain, the wind with its gusts, the snow a blizzard drives along, and a thunder after every strike.
// sounding.rs puts it into the frame's list. It reads the game and changes nothing; without weather, and while nothing blows or falls, it adds
// nothing. The numbers are ZombieGame's (worldgen's weather_sound.rs and the knobs of sounds/rain.patch, gale.patch and thunder.patch).

use fang::math::Vec3;
use worldgen::weather::blizzard_amount;
use worldgen::weather_sound as rules;

use crate::skies::{Clap, Skies};
use crate::sounding::Emitter;

// The keys (sounding.rs has 1 to 6 and from 100 on, survive_sounds.rs counts up from 0x10000)
const RAIN: u32 = 7; // and 8: one on each side
const GALE: u32 = 9; // and 10
const THUNDER: u32 = 0x4000_0000;

const ASIDE: f32 = 0.75; // how far to its side each of the two is
const GROUND_FAR: f32 = 120.0; // metres above the ground at which no drop is heard to land any more
const CLOUD_TOPS: [f32; 2] = [810.0, 1200.0]; // metres above the sea: between these the rain and the snow end, as they do for the eye
const ROUND: f32 = 10.0; // metres: a thunder is put so near, for its side alone; the rules say how loud and how dull it is

// Where the ear is.
pub struct Ear {
    pub house: f32,  // 1 under the roof of a house
    pub cabin: f32,  // 1 in a car or a cockpit
    pub over: f32,   // metres above the ground,
    pub high: f32,   // and above the sea
    pub leaves: f32, // trees and bushes about, 0 to 1
}

// The same strike has the same key, and so the same thunder.
fn key_of(c: &Clap) -> u32 {
    let mut h = 2166136261u32;
    for v in [(c.strike.t * 1000.0) as i64 as u32, c.strike.x as i64 as u32, c.strike.y as i64 as u32] {
        h = (h ^ v).wrapping_mul(16777619);
        h ^= h >> 15;
    }
    THUNDER | (h & 0x00ff_ffff)
}

// dt: seconds since the frame before.
pub fn sounds(s: &Skies, ear: &Ear, dt: f32, out: &mut Vec<Emitter>) {
    let passes = rules::enclosure_cutoff(ear.house as f64, ear.cabin as f64) as f32;
    let keeps = rules::enclosure_gain(ear.house as f64, ear.cabin as f64) as f32;
    let cloud = ((ear.high - CLOUD_TOPS[0]) / (CLOUD_TOPS[1] - CLOUD_TOPS[0])).max(0.0).min(1.0);
    let below = 1.0 - cloud * cloud * (3.0 - 2.0 * cloud);
    let held = |key: u32, patch: &'static str, side: f32, inputs: Vec<(&'static str, f32)>| -> Emitter {
        Emitter { key: key, patch: patch, preset: "open", at: Vec3::ZERO, motion: Vec3::ZERO, near: 1.0, gain: 0.7 * keeps, reach: 0.0, passes: passes, side: Some(side), once: None, inputs: inputs }
    };

    let rain = s.rain as f32 * below;
    let wind = rules::wind_level(s.blow, s.snow) as f32;
    let pitch = rules::wind_pitch(s.blow, s.snow) as f32;
    let driven = blizzard_amount(s.snow, s.blow) as f32 * below;
    for i in 0..2 {
        let side = if i == 0 { -ASIDE } else { ASIDE };
        if rain > 0.0 {
            let ground = (1.0 - ear.over / GROUND_FAR).max(0.0).min(1.0);
            out.push(held(RAIN + i, "rain", side, vec![("rain", rain), ("storm", s.storm as f32), ("house", ear.house), ("cabin", ear.cabin), ("ground", ground)]));
        }
        if wind > 0.0 || driven > 0.0 {
            out.push(held(GALE + i, "gale", side, vec![("wind", wind), ("pitch", pitch), ("driven", driven), ("leaves", ear.leaves)]));
        }
    }

    for c in &s.claps {
        let age = (s.time - c.due) as f32;
        if c.quiet || age < 0.0 {
            continue;
        }
        // from where the flash was, whichever way one looks by now
        let to = Vec3::new((c.strike.x - c.from.0) as f32, 0.0, (c.strike.y - c.from.1) as f32);
        let far = to.length();
        let at = if far > 1.0 { to * (ROUND / far) } else { Vec3::ZERO };
        let since = if age < dt { 0.0 } else { age }; // the frame in which it begins
        out.push(Emitter {
            key: key_of(c),
            patch: "thunder",
            preset: "strike",
            at: at,
            motion: Vec3::ZERO,
            near: ROUND,
            gain: c.level as f32 * keeps,
            reach: 0.0,
            passes: passes,
            side: None,
            once: Some(since),
            inputs: vec![("far", rules::farness(c.away) as f32), ("crack", rules::crack_share(c.away) as f32)],
        });
    }
}
