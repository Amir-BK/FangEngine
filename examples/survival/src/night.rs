// night - when it is night, what the dark does to the senses, and the pack that comes: how many, which kinds, in which pulses,
// from how far. Ported from ZombieGame's public/horde-rules.js. Owner: the night slice.

use crate::foe::{self, FoeKind};

pub const NIGHT_FROM: f64 = 20.0; // hours
pub const NIGHT_UNTIL: f64 = 5.5;
pub const WARNING_AT: f64 = 19.0; // the dusk warning
pub const NIGHT_SIGHT: f64 = 0.55; // of a zombie's sight by day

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

// The share of its daytime sight a zombie has at this hour.
pub fn sight_scale(hour: f64) -> f64 {
    if is_night(hour) {
        NIGHT_SIGHT
    } else {
        1.0
    }
}

// How many come on night `night` (the first is 1), for one player.
pub fn pack_size(night: u32) -> usize {
    let total = PACK_BASE + PACK_PER_NIGHT * (night as f64);
    (total.round() as usize).min(PACK_CAP)
}

// How many of them come in pulse `p` (0..PULSES): a quarter, 35 percent, the rest.
pub fn pulse_size(night: u32, p: usize) -> usize {
    let total = pack_size(night);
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
