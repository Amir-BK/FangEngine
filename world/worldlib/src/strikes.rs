// strikes - the poses of blows and of weapons held ready, as keys for rig.rs. Each line is one moment:
//   seconds from when it lands | right fist from the middle of the shoulders: right up ahead | haft: right up ahead | the weapon's top:
//   right up ahead | hips turned left, chest on top | lean, bend to the right | hips lower, moved right, ahead | left foot forward
// Made by Codex from rough drafts, by looking and by the limits of the check; the reach of the hatchet and the stab was then set to be farthest as they land,
// and the first two keys of the bat and the hatchet (the wind-up) were added. The last key of a blow is how the weapon is held ready.
// Look at them with tools/pose-sheet.sh, which also reads such lines from a file; tools/check-poses.sh checks them.

use survival::weapon;

use crate::rig::{moment, Key, NUMBERS};

pub const LAND: f32 = 0.05; // a blow without a wind-up lands this long after the click (the rules count it at once: it is out by the third step)

// Seconds from the click to the key at 0. A heavy weapon's blow counts after weapon::wind_up, in the step drawn as its MEET.
pub fn land(w: u8) -> f32 {
    let wind = weapon::wind_up(w) as f32;
    if wind > 0.0 { wind + 1.0 / 60.0 - MEET * pace(w) } else { LAND }
}

// How much longer than in its keys a weapon's blow takes: the heavy ones are the bat's swing, slower.
pub fn pace(w: u8) -> f32 {
    if w == weapon::FIRE_AXE {
        1.3
    } else if w == weapon::SLEDGE {
        1.6
    } else {
        1.0
    }
}

const BAT_RUN: [f32; NUMBERS] = [0.0, 0.1, -0.26, 0.25, 0.62, 0.7, 0.1, 0.0, 0.0, 1.0, 0.0, -0.1, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];

const BAT_CLOSE: [f32; NUMBERS] = [0.0, 0.14, -0.22, 0.28, 0.12, 0.98, 0.0, 0.0, 0.0, 1.0, 0.0, -0.06, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
const ONE_CLOSE: [f32; NUMBERS] = [0.0, 0.2, -0.33, 0.2, 0.05, 0.99, 0.05, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];

const BAT: [[f32; NUMBERS]; 10] = [
    [-0.135, 0.2, -0.1, 0.255, 0.74, 0.67, 0.005, 0.0, 1.0, 0.0, -0.14, -0.27, 0.055, 0.025, 0.048, 0.04, -0.035, 0.025],
    [-0.075, 0.235, -0.035, 0.19, 0.6, 0.62, -0.5, 0.0, 1.0, 0.0, -0.33, -0.62, -0.02, 0.06, 0.09, 0.06, -0.085, -0.02],
    [-0.029, 0.206, -0.134, 0.332, 0.98, 0.1, 0.14, 0.0, 1.0, 0.0, 0.035, -0.28, 0.09, 0.08, 0.095, 0.031, 0.01, 0.15],
    [0.0, 0.1, -0.055, 0.42, 0.805, -0.205, 0.705, 0.0, 1.0, 0.0, 0.285, 0.105, 0.16, 0.095, 0.119, -0.018, 0.116, 0.317],
    [0.045, -0.055, 0.01, 0.339, -0.385, -0.185, 0.91, 0.0, 1.0, 0.0, 0.475, 0.46, 0.162, 0.02, 0.095, -0.078, 0.157, 0.34],
    [0.106, -0.16, 0.056, 0.308, -0.98, 0.235, -0.075, 0.0, 1.0, 0.0, 0.53, 0.58, 0.1, -0.06, 0.065, -0.09, 0.135, 0.31],
    [0.174, -0.205, 0.12, 0.27, -0.725, 0.53, -0.48, 0.0, 1.0, 0.0, 0.49, 0.56, 0.045, -0.09, 0.04, -0.075, 0.1, 0.28],
    [0.33, -0.087, -0.045, 0.35, -0.44, 0.72, 0.52, 0.0, 1.0, 0.0, 0.26, 0.35, 0.08, -0.04, 0.054, -0.04, 0.058, 0.19],
    [0.48, 0.163, -0.157, 0.285, 0.54, 0.8, 0.2, 0.0, 1.0, 0.0, -0.125, -0.21, 0.1, 0.035, 0.065, 0.032, -0.02, 0.05],
    [0.595, 0.2, -0.1, 0.255, 0.74, 0.67, 0.005, 0.0, 1.0, 0.0, -0.14, -0.27, 0.055, 0.025, 0.048, 0.04, -0.035, 0.025],
];

// The sledgehammer: the bat's blow, but the head is too heavy to be carried as far round (and the arm would lie across the chest).
const SLEDGE: [[f32; NUMBERS]; 10] = [
    [-0.135, 0.2, -0.1, 0.255, 0.74, 0.67, 0.005, 0.0, 1.0, 0.0, -0.14, -0.27, 0.055, 0.025, 0.048, 0.04, -0.035, 0.025],
    [-0.075, 0.235, -0.035, 0.19, 0.6, 0.62, -0.5, 0.0, 1.0, 0.0, -0.33, -0.62, -0.02, 0.06, 0.09, 0.06, -0.085, -0.02],
    [-0.029, 0.206, -0.134, 0.332, 0.98, 0.1, 0.14, 0.0, 1.0, 0.0, 0.035, -0.28, 0.09, 0.08, 0.095, 0.031, 0.01, 0.15],
    [0.0, 0.1, -0.055, 0.42, 0.805, -0.205, 0.705, 0.0, 1.0, 0.0, 0.285, 0.105, 0.16, 0.095, 0.119, -0.018, 0.116, 0.317],
    [0.045, -0.055, 0.01, 0.339, -0.385, -0.185, 0.91, 0.0, 1.0, 0.0, 0.475, 0.46, 0.162, 0.02, 0.095, -0.078, 0.157, 0.34],
    [0.106, -0.120, 0.056, 0.308, -0.98, 0.235, -0.075, 0.0, 1.0, 0.0, 0.53, 0.58, 0.1, -0.06, 0.065, -0.09, 0.135, 0.31],
    [0.174, -0.154, 0.12, 0.27, -0.725, 0.53, -0.48, 0.0, 1.0, 0.0, 0.49, 0.56, 0.045, -0.09, 0.04, -0.075, 0.1, 0.28],
    [0.33, -0.065, -0.045, 0.35, -0.44, 0.72, 0.52, 0.0, 1.0, 0.0, 0.26, 0.35, 0.08, -0.04, 0.054, -0.04, 0.058, 0.19],
    [0.48, 0.163, -0.157, 0.285, 0.54, 0.8, 0.2, 0.0, 1.0, 0.0, -0.125, -0.21, 0.1, 0.035, 0.065, 0.032, -0.02, 0.05],
    [0.595, 0.2, -0.1, 0.255, 0.74, 0.67, 0.005, 0.0, 1.0, 0.0, -0.14, -0.27, 0.055, 0.025, 0.048, 0.04, -0.035, 0.025],
];
const HATCHET: [[f32; NUMBERS]; 10] = [
    [-0.135, 0.334, -0.075, 0.325, 0.349, 0.934, 0.086, 0.18, -0.005, -0.983, -0.13, -0.258, 0.015, 0.035, 0.036, 0.038, -0.034, 0.02],
    [-0.072, 0.35, 0.13, 0.2, 0.3, 0.76, -0.58, 0.2, -0.65, -0.73, -0.3, -0.52, -0.08, 0.065, 0.04, 0.05, -0.08, -0.02],
    [-0.028, 0.367, 0.133, 0.347, 0.435, 0.886, 0.128, 0.47, -0.17, -0.87, 0.08, -0.21, 0.045, 0.075, 0.065, 0.025, 0.03, 0.16],
    [0.0, 0.28, -0.063, 0.52, 0.505, 0.187, 0.84, 0.56, 0.666, -0.485, 0.24, 0.05, 0.137, 0.045, 0.106, -0.016, 0.12, 0.335],
    [0.041, 0.055, -0.21, 0.345, 0.35, -0.46, 0.825, 0.76, 0.644, -0.02, 0.398, 0.35, 0.204, -0.04, 0.153, -0.063, 0.165, 0.343],
    [0.108, -0.153, -0.321, 0.295, -0.651, -0.733, 0.171, 0.352, -0.114, 0.923, 0.496, 0.555, 0.242, -0.111, 0.172, -0.093, 0.145, 0.32],
    [0.172, -0.164, -0.306, 0.301, -0.748, -0.639, 0.166, 0.381, -0.211, 0.897, 0.476, 0.547, 0.221, -0.103, 0.152, -0.084, 0.122, 0.29],
    [0.268, 0.087, -0.124, 0.346, 0.365, -0.205, 0.948, 0.74, 0.654, -0.116, 0.131, 0.12, 0.12, -0.035, 0.08, -0.034, 0.059, 0.16],
    [0.37, 0.3, -0.065, 0.32, 0.235, 0.715, 0.66, 0.63, 0.415, -0.66, -0.112, -0.212, 0.018, 0.042, 0.045, 0.029, -0.018, 0.038],
    [0.455, 0.334, -0.075, 0.325, 0.349, 0.934, 0.086, 0.18, -0.005, -0.983, -0.13, -0.258, 0.015, 0.035, 0.036, 0.038, -0.034, 0.02],
];
const STAB: [[f32; NUMBERS]; 9] = [
    [-0.05, 0.183, -0.207, 0.252, -0.56, 0.248, 0.79, -0.36, 0.89, -0.29, -0.14, -0.22, 0.075, 0.025, 0.075, 0.046, -0.045, 0.02],
    [-0.029, 0.252, -0.153, 0.432, -0.137, 0.147, 0.979, -0.27, 0.95, -0.15, 0.052, -0.125, 0.139, 0.052, 0.099, 0.042, 0.09, 0.24],
    [0.0, 0.343, -0.083, 0.561, 0.271, 0.271, 0.924, -0.32, 0.934, -0.18, 0.195, 0.076, 0.263, 0.081, 0.142, 0.013, 0.241, 0.414],
    [0.035, 0.358, -0.064, 0.48, 0.35, 0.256, 0.901, -0.306, 0.943, -0.15, 0.18, 0.045, 0.235, 0.099, 0.157, -0.006, 0.215, 0.38],
    [0.077, 0.338, -0.091, 0.472, 0.055, 0.095, 0.985, -0.34, 0.93, -0.11, 0.195, 0.073, 0.229, 0.076, 0.137, -0.006, 0.195, 0.375],
    [0.148, 0.247, -0.165, 0.28, -0.395, 0.085, 0.92, -0.265, 0.96, -0.034, 0.086, -0.072, 0.156, 0.036, 0.095, 0.022, 0.092, 0.247],
    [0.207, 0.207, -0.22, 0.211, -0.535, 0.12, 0.831, -0.4, 0.91, -0.16, -0.082, -0.199, 0.077, 0.022, 0.064, 0.043, -0.012, 0.095],
    [0.29, 0.144, -0.16, 0.302, -0.63, 0.422, 0.715, -0.414, 0.734, -0.521, -0.114, -0.158, 0.038, 0.016, 0.045, 0.034, -0.036, 0.029],
    [0.355, 0.15, -0.174, 0.29, -0.586, 0.46, 0.73, -0.383, 0.756, -0.559, -0.072, -0.126, 0.058, 0.017, 0.052, 0.026, -0.022, 0.02],
];
const SLASH: [[f32; NUMBERS]; 9] = [
    [-0.05, 0.12, -0.153, 0.314, -0.726, 0.295, 0.62, -0.578, 0.458, -0.684, 0.024, 0.05, 0.056, -0.021, 0.071, 0.006, -0.026, 0.04],
    [-0.031, -0.052, -0.042, 0.36, -0.831, 0.113, 0.544, -0.514, 0.314, -0.798, 0.198, 0.472, 0.092, -0.096, 0.086, -0.034, 0.008, 0.112],
    [0.0, 0.212, -0.028, 0.458, 0.092, -0.369, 0.924, -0.934, 0.295, 0.21, -0.14, 0.096, 0.145, -0.041, 0.121, 0.01, 0.128, 0.285],
    [0.047, 0.482, -0.072, 0.313, 0.71, -0.448, 0.56, -0.443, 0.364, 0.818, -0.268, -0.21, 0.172, 0.069, 0.126, 0.075, 0.163, 0.32],
    [0.098, 0.59, -0.17, 0.24, 0.855, -0.5, 0.13, 0.05, 0.409, 0.911, -0.302, -0.317, 0.126, 0.119, 0.102, 0.087, 0.117, 0.28],
    [0.146, 0.53, -0.191, 0.229, 0.842, -0.5, 0.09, -0.012, 0.167, 0.986, -0.27, -0.28, 0.098, 0.11, 0.077, 0.079, 0.081, 0.232],
    [0.218, 0.315, -0.129, 0.282, 0.37, -0.34, 0.865, -0.72, 0.518, 0.459, -0.141, -0.168, 0.072, 0.042, 0.054, 0.041, 0.019, 0.119],
    [0.302, 0.165, -0.103, 0.276, -0.579, -0.157, 0.8, -0.622, 0.657, -0.445, -0.046, -0.095, 0.069, 0.008, 0.056, 0.019, -0.015, 0.031],
    [0.355, 0.15, -0.174, 0.29, -0.586, 0.46, 0.73, -0.383, 0.756, -0.559, -0.072, -0.126, 0.058, 0.017, 0.052, 0.026, -0.022, 0.02],
];

pub fn two_handed(w: u8) -> bool {
    w == weapon::BAT || w == weapon::NAIL_BAT || w == weapon::FIRE_AXE || w == weapon::SLEDGE
}

// How it is held: as a blow ends.
pub fn ready(w: u8, sprint: bool) -> Key {
    if sprint && two_handed(w) {
        return Key::from(&BAT_RUN);
    }
    let k = keys(w, 0);
    Key::from(&k[k.len() - 1])
}

// And where there is no room ahead: upright by the right shoulder.
pub fn close(w: u8) -> Key {
    Key::from(if two_handed(w) { &BAT_CLOSE } else { &ONE_CLOSE })
}

// The keys of the blow number `n`: the knife stabs and cuts by turns.
pub fn keys(w: u8, n: u32) -> &'static [[f32; NUMBERS]] {
    match keys_of(w, n) {
        Some(k) => k,
        None => if n % 2 == 1 { &STAB } else { &SLASH },
    }
}

// The keys a weapon has a line of its own for (survivalcheck walks them all).
pub fn keys_of(w: u8, n: u32) -> Option<&'static [[f32; NUMBERS]]> {
    Some(match w {
        weapon::BAT | weapon::NAIL_BAT | weapon::FIRE_AXE => &BAT,
        weapon::SLEDGE => &SLEDGE,
        weapon::HATCHET | weapon::CROWBAR => &HATCHET,
        weapon::MACHETE => &SLASH,
        weapon::KNIFE => if n % 2 == 1 { &STAB } else { &SLASH },
        // a spear stabs and sweeps as the knife does
        weapon::SPEAR => if n % 2 == 1 { &STAB } else { &SLASH },
        _ => return None,
    })
}

pub fn length(w: u8, n: u32) -> f32 {
    let k = keys(w, n);
    k[k.len() - 1][0] * pace(w) + land(w)
}

// A blow that met something stops in it for a moment, and what is left of its way takes that much less time to begin with.
// It stops a step before the weapon is ahead: there it is still seen beside the body, across what it meets.
pub const MEET: f32 = -0.018;
const STOP: f32 = 0.075;
const STOPPED: f32 = 0.12; // the share of its speed it keeps meanwhile

// The blow's own time `since` seconds after the click.
pub fn clock(w: u8, since: f32, met: bool) -> f32 {
    let t = (since - land(w)) / pace(w);
    if !met || t <= MEET {
        return t;
    }
    let since = t - MEET;
    if since < STOP { MEET + since * STOPPED } else { t - STOP * (1.0 - STOPPED) }
}

// How far it reaches from the fist, model metres.
pub fn long(w: u8) -> f32 {
    match w {
        weapon::BAT | weapon::NAIL_BAT => 0.7,
        weapon::SPEAR => 0.85,
        weapon::HATCHET => 0.33,
        weapon::FIRE_AXE => 0.66,
        weapon::SLEDGE => 0.68,
        weapon::CROWBAR => 0.58,
        weapon::MACHETE => 0.5,
        _ => 0.22,
    }
}

// A blow that was stopped by something solid (survive_swing.rs) stays there for as long as one that met something, and then goes back the
// way it came, to where it began to come forward, and from there to how the weapon is held ready.
const BACK: f32 = 0.34;
const CAME: f32 = -0.028; // (the end of the wind-up in all the keys)
pub const PAST: f32 = 0.12; // from here on it is on its way home already, and is not stopped any more

pub fn stopped(since: f32) -> bool {
    since < STOP + BACK
}

// `at`: where in its way it was stopped, so many seconds `since`.
pub fn bounced(w: u8, n: u32, at: f32, since: f32) -> Key {
    let u = ((since - STOP) / BACK).max(0.0).min(1.0);
    let home = ((u - 0.4) / 0.6).max(0.0);
    // (off at speed, and slowly home)
    moment(keys(w, n), at + (CAME - at) * (1.0 - (1.0 - u) * (1.0 - u))).towards(&ready(w, false), home * home * (3.0 - 2.0 * home))
}

pub fn blow(w: u8, n: u32, since: f32, met: bool) -> Key {
    moment(keys(w, n), clock(w, since, met))
}
