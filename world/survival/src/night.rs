// night - when it is night, what the dark does to the senses, and the pack that comes: how many, which kinds, in which pulses,
// from where. Ported from ZombieGame's public/horde-rules.js and daynight.js. Owner: the night slice.

use crate::foe::{self, FoeKind};

pub const NIGHT_FROM: f64 = 20.0; // hours
pub const NIGHT_UNTIL: f64 = 5.5;
// The original's dusk: 4 of the 60 minutes of its day, so a fifteenth of ours, 1.6 clock hours.
pub const DUSK_HOURS: f64 = 1.6;
pub const WARNING_AT: f64 = 18.4; // the dusk warning (18:24): NIGHT_FROM - DUSK_HOURS
pub const NIGHT_SIGHT: f64 = 0.55; // of a zombie's sight by day
pub const TORCH_SIGHT: f64 = 0.70; // ours: and of a player with a torch on

pub const PACK_BASE: f64 = 6.0;
pub const PACK_PER_NIGHT: f64 = 4.0;
pub const PACK_CAP: usize = 120;
pub const PULSES: usize = 3;
pub const PULSE_AT: [f64; PULSES] = [0.0, 0.35, 0.7]; // as fractions of the time the pack takes to arrive
pub const PACK_FROM: f64 = 1400.0; // it arrives this far out ...
pub const PACK_SPREAD: f64 = 400.0; // ... or up to this much farther
pub const PACK_ARC: f64 = 0.6108652381980153; // and within this angle (35 degrees) of its direction

pub fn is_night(hour: f64) -> bool {
    hour >= NIGHT_FROM || hour < NIGHT_UNTIL
}

// daynight.js's smooth step
fn smooth(x: f64) -> f64 {
    x * x * (3.0 - 2.0 * x)
}

// The share of its daytime sight a zombie has at this hour: it falls over the dusk before the night, and comes back over the same
// span before the night ends (daynight.js).
pub fn sight_scale(hour: f64) -> f64 {
    let light = if hour >= WARNING_AT && hour < NIGHT_FROM {
        1.0 - smooth((hour - WARNING_AT) / DUSK_HOURS)
    } else if hour >= NIGHT_UNTIL - DUSK_HOURS && hour < NIGHT_UNTIL {
        smooth((hour - (NIGHT_UNTIL - DUSK_HOURS)) / DUSK_HOURS)
    } else if is_night(hour) {
        0.0
    } else {
        1.0
    };
    NIGHT_SIGHT + (1.0 - NIGHT_SIGHT) * light
}

// The horde of night `night` (the first is 1) as the original has it for one player with a beacon.
pub fn horde_size(night: u32) -> usize {
    let total = PACK_BASE + PACK_PER_NIGHT * (night as f64);
    (total.round() as usize).min(PACK_CAP)
}

// How many of them come in pulse `p` (0..PULSES). We have no beacon, so it is the original's half-size pack: each pulse of a
// quarter, 35 percent and the rest, halved upwards.
pub fn pulse_size(night: u32, p: usize) -> usize {
    (full_pulse(night, p) + 1) / 2
}

// The whole of pulse `p`, as a beacon would bring it: ours does when the radio tower is at full power (survive_signal.rs).
pub fn full_pulse(night: u32, p: usize) -> usize {
    let total = horde_size(night);
    let first = ((total as f64) * 0.25).round() as usize;
    let second = ((total as f64) * 0.35).round() as usize;
    if p == 0 {
        first
    } else if p == 1 {
        second
    } else {
        total - first - second
    }
}

// How many come on night `night`, all three pulses.
pub fn pack_size(night: u32) -> usize {
    pulse_size(night, 0) + pulse_size(night, 1) + pulse_size(night, 2)
}

// One of the eight directions the pack of a night comes from, as an angle in the world (x = cos, y = sin): from the seed and
// the night's number. `which` is 0, or 1 for the opposite one of a long night.
pub fn direction(seed: u32, night: u32, which: usize) -> f64 {
    let mut h = seed ^ night.wrapping_mul(0x9e37_79b9);
    h ^= h >> 16;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    let index = ((h % 8) as usize + which * 4) % 8;
    (index as f64) * 0.7853981633974483
}

// How many directions: two on every fourth night.
pub fn directions(night: u32) -> usize {
    if night > 0 && night % 4 == 0 {
        2
    } else {
        1
    }
}

// The kind of one of the pack, `roll` in [0, 1): ferals and (switched off, see foe::live_kind) brutes grow with the nights.
pub fn pack_kind(night: u32, roll: f64) -> FoeKind {
    let feral = (0.08 + 0.02 * (night as f64)).min(0.30);
    let brute = (0.04 + 0.01 * (night as f64)).min(0.15);
    if roll < feral {
        foe::FERAL
    } else if roll < feral + brute {
        foe::BRUTE
    } else {
        foe::WALKER
    }
}
