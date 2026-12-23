// worldgen::weather_sound - the numbers of ZombieGame's weather sound (public/engine/weather/weather-sound-look.js) that the game itself works out:
// how loud and how high the wind is, what walls and a car take away, and what a strike sounds like from afar. Pure, f64 in the JavaScript's operation
// order; tools/golden/weather.mjs compares them with the original. Its numbers for the rain, the drops and the shape of a thunder are knobs of
// sounds/rain.patch and sounds/thunder.patch, where they can be tuned by ear.

use crate::weather::{exp, ln};

const WIND_FROM: f64 = 0.3; // every clear day has a breeze up to this: no sound of its own (sounds/wind.patch has the breeze)
const OPEN_CUTOFF: f64 = 18000.0; // Hz: nothing in between,
const INDOOR_CUTOFF: f64 = 600.0; // in a house,
const CABIN_CUTOFF: f64 = 3500.0; // in a car
const SPEED_OF_SOUND: f64 = 2500.0; // game units a second
const MAX_DELAY: f64 = 5.0; // seconds
const FULL_WITHIN: f64 = 1500.0; // game units: a thunder is as loud as it gets this near,
const MAX_AUDIBLE: f64 = 12000.0; // and not heard from here on
const CRACK_FULL: f64 = 800.0;
const CRACK_NONE: f64 = 3500.0;
const RUMBLE_SPAN: f64 = 9000.0;
pub const MAX_THUNDERS: usize = 3; // at once

fn clamp01(x: f64) -> f64 {
    x.min(1.0).max(0.0)
}

fn smooth(x: f64) -> f64 {
    let t = clamp01(x);
    t * t * (3.0 - 2.0 * t)
}

// Pitches move by ratio, not by Hz.
fn log_lerp(a: f64, b: f64, t: f64) -> f64 {
    a * exp(t * ln(b / a))
}

// windVoiceLevel: 0 to 1 by the wind's strength with the gust of the moment in it; snow in the air makes it softer.
pub fn wind_level(strength: f64, snow: f64) -> f64 {
    smooth((strength - WIND_FROM) / (1.0 - WIND_FROM)) * (1.0 - (1.0 - 0.8) * clamp01(snow))
}

// windVoicePitch: the lowest of its three bands, Hz; snow makes it lower.
pub fn wind_pitch(strength: f64, snow: f64) -> f64 {
    (220.0 + 480.0 * clamp01(strength)) * (1.0 - (1.0 - 0.7) * clamp01(snow))
}

// enclosureCutoff and enclosureGain: what is left of it all in a house and in a car (each 0 to 1): the highest pitch, Hz, and the loudness.
pub fn enclosure_cutoff(house: f64, cabin: f64) -> f64 {
    log_lerp(OPEN_CUTOFF, INDOOR_CUTOFF, clamp01(house)).min(log_lerp(OPEN_CUTOFF, CABIN_CUTOFF, clamp01(cabin)))
}

pub fn enclosure_gain(house: f64, cabin: f64) -> f64 {
    (1.0 - (1.0 - 0.5) * clamp01(house)) * (1.0 - (1.0 - 0.75) * clamp01(cabin))
}

// thunderDelay: seconds from the flash to the thunder of a strike `distance` game units away.
pub fn thunder_delay(distance: f64) -> f64 {
    (distance.max(0.0) / SPEED_OF_SOUND).min(MAX_DELAY)
}

// thunderLevel: 0 to 1, with the strike's power.
pub fn thunder_level(distance: f64, power: f64) -> f64 {
    let u = clamp01((distance - FULL_WITHIN) / (MAX_AUDIBLE - FULL_WITHIN));
    (1.0 - smooth(u)) * clamp01(power)
}

// crackShare: how much of the crack of the strike itself comes through.
pub fn crack_share(distance: f64) -> f64 {
    1.0 - smooth((distance - CRACK_FULL) / (CRACK_NONE - CRACK_FULL))
}

// farness: 0 to 1: the farther off, the longer and duller it rolls.
pub fn farness(distance: f64) -> f64 {
    clamp01(distance / RUMBLE_SPAN)
}

pub fn rumble_seconds(distance: f64) -> f64 {
    2.5 + (6.0 - 2.5) * farness(distance)
}
