// heavens - what stands in the night sky (docs/design/sky.md): the brightest stars at their places, how the sky has turned at an hour, and the moon
// with its phase. All of it is a function of the hour and the days gone by; no rule of the world reads it. FANG_MOON=0..1 is the phase at the start.

use fang::math::{cos, sin, PI};

pub const MONTH: f32 = 8.0; // days of the game from one new moon to the next, so that every night differs from the last
const FIRST: f32 = 0.40; // the phase at midnight before the first day: a moon short of full on the first night
const NIGHTFALL: f32 = 19.0; // the stars' hour angle at midnight, hours: summer, with the Milky Way overhead

const RED: f32 = 2.0; // added to a star's brightness (night.glsl)
const BLUE: f32 = 4.0;

// Right ascension (hours), declination (degrees), magnitude, colour. Rounded places of the real stars.
pub const STARS: [[f32; 4]; 64] = [
    // the Plough, and the Little Bear's ends
    [11.06, 61.75, 1.8, RED], [11.03, 56.38, 2.4, 0.0], [11.90, 53.69, 2.4, 0.0], [12.26, 57.03, 3.3, 0.0], [12.90, 55.96, 1.8, 0.0], [13.40, 54.93, 2.2, 0.0],
    [13.79, 49.31, 1.9, BLUE], [2.53, 89.26, 2.0, 0.0], [14.85, 74.16, 2.1, RED], [15.35, 71.83, 3.0, 0.0],
    // Cassiopeia, Perseus, Auriga
    [0.15, 59.15, 2.3, 0.0], [0.68, 56.54, 2.2, RED], [0.95, 60.72, 2.4, BLUE], [1.43, 60.24, 2.7, 0.0], [1.91, 63.67, 3.4, BLUE], [3.41, 49.86, 1.8, 0.0], [3.14, 40.96, 2.2, BLUE],
    [5.28, 46.00, 0.1, 0.0], [5.99, 44.95, 1.9, 0.0],
    // Lyra, the Swan, the Eagle
    [18.62, 38.78, 0.0, BLUE], [20.69, 45.28, 1.3, 0.0], [20.37, 40.26, 2.2, 0.0], [19.75, 45.13, 2.9, BLUE], [20.77, 33.97, 2.5, RED], [19.51, 27.96, 3.1, RED],
    [19.85, 8.87, 0.8, 0.0], [19.77, 10.61, 2.7, RED],
    // Pegasus and Andromeda
    [23.08, 15.21, 2.5, BLUE], [23.06, 28.08, 2.4, RED], [0.22, 15.18, 2.8, BLUE], [0.14, 29.09, 2.1, BLUE], [1.16, 35.62, 2.1, RED], [2.07, 42.33, 2.1, RED],
    // Orion and his dogs
    [5.92, 7.41, 0.5, RED], [5.24, -8.20, 0.1, BLUE], [5.42, 6.35, 1.6, BLUE], [5.53, -0.30, 2.2, BLUE], [5.60, -1.20, 1.7, BLUE], [5.68, -1.94, 1.8, BLUE], [5.80, -9.67, 2.1, BLUE],
    [6.75, -16.72, -1.4, BLUE], [7.65, 5.22, 0.4, 0.0],
    // the Bull, the Twins, the Lion, the Virgin, Arcturus
    [4.60, 16.51, 0.9, RED], [5.44, 28.61, 1.7, BLUE], [3.79, 24.11, 2.9, BLUE], [7.58, 31.89, 1.6, 0.0], [7.76, 28.03, 1.1, RED], [10.14, 11.97, 1.4, BLUE], [11.82, 14.57, 2.1, 0.0], [10.33, 19.84, 2.1, RED],
    [13.42, -11.16, 1.0, BLUE], [14.26, 19.18, 0.0, RED], [15.58, 26.71, 2.2, 0.0],
    // the Scorpion and the Archer, low in the south
    [16.49, -26.43, 1.0, RED], [16.01, -22.62, 2.3, BLUE], [16.09, -19.81, 2.6, BLUE], [16.84, -34.29, 2.3, RED], [17.56, -37.10, 1.6, BLUE], [18.40, -34.38, 1.9, 0.0], [18.92, -26.30, 2.1, BLUE], [18.35, -29.83, 2.7, RED],
    [19.04, -29.88, 2.6, 0.0],
    // Ophiuchus, and Fomalhaut
    [17.58, 12.56, 2.1, 0.0], [22.96, -29.62, 1.2, 0.0],
];

// How far the sky has turned, radians: the right ascension that stands in the south.
pub fn turn(hours: f32, days: f32) -> f32 {
    let h = (NIGHTFALL + hours + 0.066 * days) % 24.0;
    h * PI / 12.0
}

// Where a star stands: the inverse of night_sky.glsl's lk_among_stars. The pole is 45 degrees up in the north (z is south, x east).
pub fn star(i: usize, turned: f32) -> [f32; 4] {
    const R: f32 = 0.70710678;
    let s = STARS[i];
    let dec = s[1] * PI / 180.0;
    let angle = turned - s[0] * PI / 12.0;
    let south = cos(dec) * cos(angle);
    let west = cos(dec) * sin(angle);
    let pole = sin(dec);
    // each magnitude is a good two times fainter; the eye does not see it as so much
    let bright = (1.0 - (s[2] + 1.4) * 0.19).max(0.06).min(1.0);
    [-west, (south + pole) * R, (south - pole) * R, bright * 0.98 + s[3]]
}

pub struct Moon {
    pub toward: f32, // how much its lit side faces us: -1 new, 1 full
    pub light: f32,  // how bright it is, 0 to 1
    pub behind: f32, // hours that it comes after the sun
}

// The phase at the start: FANG_MOON, else the usual.
pub fn first_phase() -> f32 {
    match std::env::var("FANG_MOON") {
        Ok(v) => match v.trim().parse::<f32>() {
            Ok(p) if p >= 0.0 && p <= 1.0 => p,
            _ => {
                eprintln!("worldvk: ignoring FANG_MOON={} (want 0 to 1: 0 new, 0.5 full)", v);
                FIRST
            }
        },
        Err(_) => FIRST,
    }
}

// The moon `days` after the start (with the hour as a part of a day).
pub fn moon(first: f32, days: f32) -> Moon {
    let p = (first + days / MONTH) % 1.0;
    let toward = -cos(2.0 * PI * p);
    let lit = 0.5 + 0.5 * toward;
    Moon { toward: toward, light: lit * lit.sqrt(), behind: 24.0 * p }
}
