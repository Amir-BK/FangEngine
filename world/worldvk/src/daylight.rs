// daylight - the time of day of the richer look (FANG_VK_LOOK=1). FANG_TIME=HH:MM sets it, FANG_DAY=MINUTES lets a whole day pass in that
// many minutes of game time, and the period key steps it by an hour (with Shift: back). Without any of the three nothing here does
// anything and the look has the light it always had. The time belongs to this program, not to the game: no rule of the world reads it.
//
// The light is one function of the time (`Daylight::block`): the sun and the moon on their paths, and the colours of the hour from one
// table, KEYS, read between its rows. At 05:36 and 19:30 the light that casts shadows passes from moon to sun and back; its colour is
// zero there, so that nothing jumps. It goes to the shaders as one uniform block (fangvk's night.glsl), with the lamps near the camera.

use fang::batch::{Batch, MAT_PLAIN};
use worldlib::mats::{MAT_ENAMEL, MAT_LAMP, MAT_LIT};
use fang::color::Color;
use fang::host::Input;
use fang::math::{cos, sin, Vec3, PI};
use fangvk::gpu::{Environment, Gpu, DAY_FLOATS, DAY_HEAD, DAY_HEAVEN, DAY_LAMPS, DAY_MIST, DAY_ROOMS, DAY_ROOM_VECS, DAY_SNOW, DAY_STARS};
use fangvk::mesh::{push_batch, Puff, Vertex};
use survival::crash;
use worldlib::cardrive::HALF_LENGTH;
use worldlib::cars::HarmedCar;
use worldlib::survive_fire;
use worldlib::survive_held::MuzzleFlash;
use worldlib::game::Game;
use worldlib::nightlights::LAMP_PORCH;
use worldlib::roomlight::{RoomLight, VECS};
use worldlib::shapes::quad_pts;
use worldlib::tower;

use crate::heavens;
use crate::ink::WHITE;
use crate::screen;
use crate::weather::Air;

const _ROOMS_FIT: [u8; VECS] = [0; DAY_ROOM_VECS]; // (does not compile unless the shader's block has the room that roomlight.rs fills)
const RISE: f32 = 5.75; // the sun comes up and goes down, hours
const SET: f32 = 19.25;
const SUN_HIGH: f32 = 42.0; // its height at noon, degrees
const MOON_FROM: f32 = 5.6; // from this hour to MOON_TO the sun is the light that casts shadows, else the moon
const MOON_TO: f32 = 19.5;
const LOW_LIGHT: f32 = 9.0; // shadows are not made by a light lower than this, degrees: they would be streaks

const STREET_LAMPS: usize = 32; // the nearest of each kind that light the world (the rest only glow); DAY_LAMPS in all
const PORCH_LAMPS: usize = DAY_LAMPS - STREET_LAMPS;
const STREET_REACH: f32 = 75.0; // and no farther than this from the point the camera looks at, renderer units (3 m)
const PORCH_REACH: f32 = 36.0;
const FIRE_FLAMES: usize = 34; // of one fire, drawn as squares (without the richer look),
const PATCH_FLAMES: usize = 14; // and drawn as flames
const FIRE_LAMPS: usize = 8; // burning people give light while fewer lamps than this are taken
const FLARE_SPARKS: usize = 36; // of the flare on a supply crate,
const FLARE_HIGH: f32 = 7.0; // and how high they go
const SMOKE_SEEN: f64 = 13300.0; // game units (400 m) within which a harmed car smokes and burns to be seen,
const SMOKERS: usize = 4; // the nearest so many,
const SHELL_SMOKES: f64 = 60.0; // and seconds for which a burnt shell smokes on
const GLOW_FROM: f32 = 18.0; // a lamp farther than this gets a point of light over its head, which grows until GLOW_FULL
const GLOW_FULL: f32 = 55.0;
const STREET_LIGHT: f32 = 8.5; // how far a lamp's light goes (night_scene.glsl), renderer units
const PORCH_LIGHT: f32 = 2.8;
const CONE: f32 = 1.7; // the tangent of the half angle round the view direction that holds the whole picture
const FIXTURE: f32 = 40.0; // porch lanterns are drawn this near
// survival's nights: how much of the moon's light, the sky's colour and the light from all sides is gone at the darkest
const DARK_MOON: f32 = 0.62;
const DARK_SKY: f32 = 0.66;
const DARK_AIR: f32 = 0.78;
const DARK_LEAST: f32 = 0.6; // of a full moon's light on a night without one: with less there is nothing to see beyond the torch
const USED_EASE: f32 = 0.012; // of the way in a frame, as the eyes get used to the dark
const USED_MOST: f32 = 2.2;
const DEEP_EASE: f32 = 0.08; // the same into the bunker
const TORCH_EASE: f32 = 0.15; // of the way in a frame, as one goes in or out
const ROOM_EASE: f32 = 0.04; // the same for the eyes in a dim room by day,
const ROOM_MOST: f32 = 1.1; // which see so much more there: the windows glare
const TORCH_BY_DAY: f32 = 0.75;
const THROUGH_UP: f32 = 0.42; // the player's chest, renderer units
const THROUGH: f32 = 0.36; // so wide round it what is before it is seen through,
const THROUGH_CAR: f32 = 0.95; // and to a car
const WHO: usize = 52; // where the player's place is in the block (night.glsl's `who`)
const BAR_UP: f32 = 0.63; // the light bar over the road
const TORCH_UP: f32 = 0.44; // the torch over the player's feet and ahead of the player, renderer units
const TORCH_AHEAD: f32 = 0.10;
const EYES_DARK: f32 = 0.25; // of the night, or of a dim room: from there on the eyes of the one that follows shine
const EYES_AT: Vec3 = Vec3 { x: 0.0, y: 0.115, z: 0.09 }; // between them, from the head's joint, model metres
const EYES_APART: f32 = 0.011; // half of what they are apart, renderer units
const LABEL_SECONDS: f32 = 3.0; // the time is shown this long after a step

// One row an hour of the clock that has something to say. Colours are linear light.
//   hour | light of the sun or moon (3), how strong its shadows are | sky overhead (3) | sky at the horizon (3) | sky round the sun (3)
//   | light from the sky (3) | from the sides (3) | from below (3) | exposure | how much it is night | stars | lamps | windows lit
const WIDTH: usize = 28;
pub type Row = [f32; WIDTH];
const ROWS: usize = 17;
const NOON: [f32; 3] = [2.90, 2.70, 2.38];
const KEYS: [f32; WIDTH * ROWS] = [
    // night: a high moon, a deep blue sky
    0.0, 0.22, 0.31, 0.62, 0.8, 0.004, 0.008, 0.030, 0.015, 0.031, 0.075, 0.0, 0.0, 0.0, 0.095, 0.150, 0.32, 0.064, 0.096, 0.215, 0.034, 0.042, 0.075, 0.86, 1.0, 1.0, 1.0, 1.0,
    4.5, 0.22, 0.31, 0.62, 0.8, 0.004, 0.008, 0.030, 0.015, 0.031, 0.075, 0.0, 0.0, 0.0, 0.095, 0.150, 0.32, 0.064, 0.096, 0.215, 0.034, 0.042, 0.075, 0.86, 1.0, 1.0, 1.0, 1.0,
    5.2, 0.12, 0.16, 0.32, 0.4, 0.013, 0.024, 0.080, 0.080, 0.080, 0.16, 0.30, 0.12, 0.11, 0.14, 0.19, 0.38, 0.10, 0.12, 0.25, 0.05, 0.052, 0.08, 0.80, 0.85, 0.6, 1.0, 0.8,
    // dawn
    MOON_FROM, 0.0, 0.0, 0.0, 0.0, 0.050, 0.085, 0.24, 0.40, 0.26, 0.28, 1.3, 0.50, 0.28, 0.27, 0.31, 0.56, 0.29, 0.24, 0.32, 0.11, 0.095, 0.10, 0.68, 0.55, 0.15, 0.9, 0.7,
    6.1, 1.60, 0.78, 0.38, 0.65, 0.090, 0.16, 0.42, 0.80, 0.50, 0.42, 3.0, 1.25, 0.50, 0.36, 0.42, 0.68, 0.44, 0.34, 0.35, 0.17, 0.13, 0.11, 0.58, 0.18, 0.0, 0.45, 0.45,
    7.0, 2.60, 1.85, 1.12, 1.0, 0.105, 0.23, 0.60, 0.80, 0.68, 0.64, 2.8, 1.8, 0.95, 0.44, 0.54, 0.77, 0.42, 0.40, 0.42, 0.22, 0.18, 0.14, 0.50, 0.0, 0.0, 0.0, 0.1,
    8.5, 3.10, 2.75, 2.30, 1.0, 0.105, 0.26, 0.69, 0.62, 0.72, 0.87, 3.1, 2.7, 2.2, 0.41, 0.56, 0.82, 0.34, 0.36, 0.39, 0.19, 0.166, 0.12, 0.41, 0.0, 0.0, 0.0, 0.0,
    // day: near the light the look has without a time
    12.5, NOON[0], NOON[1], NOON[2], 1.0, 0.105, 0.265, 0.70, 0.56, 0.71, 0.90, NOON[0], NOON[1], NOON[2], 0.41, 0.558, 0.82, 0.33, 0.352, 0.385, 0.187, 0.165, 0.121, 0.37, 0.0, 0.0, 0.0, 0.0,
    16.0, 3.25, 2.92, 2.48, 1.0, 0.105, 0.26, 0.69, 0.58, 0.70, 0.88, 3.25, 2.9, 2.4, 0.41, 0.55, 0.82, 0.34, 0.35, 0.38, 0.19, 0.164, 0.12, 0.41, 0.0, 0.0, 0.0, 0.0,
    17.75, 3.00, 2.20, 1.36, 1.0, 0.105, 0.24, 0.62, 0.72, 0.67, 0.68, 2.9, 1.8, 0.85, 0.40, 0.52, 0.82, 0.41, 0.38, 0.40, 0.21, 0.17, 0.13, 0.47, 0.0, 0.0, 0.0, 0.0,
    // evening
    18.6, 2.50, 1.34, 0.56, 0.9, 0.085, 0.17, 0.48, 0.88, 0.52, 0.32, 3.2, 1.35, 0.40, 0.36, 0.42, 0.70, 0.46, 0.33, 0.30, 0.19, 0.13, 0.10, 0.54, 0.08, 0.0, 0.2, 0.45,
    19.1, 1.00, 0.42, 0.16, 0.45, 0.058, 0.100, 0.32, 0.78, 0.36, 0.23, 2.4, 0.75, 0.22, 0.30, 0.33, 0.60, 0.40, 0.26, 0.30, 0.15, 0.11, 0.10, 0.62, 0.3, 0.05, 0.7, 0.75,
    MOON_TO, 0.0, 0.0, 0.0, 0.0, 0.040, 0.070, 0.24, 0.42, 0.21, 0.24, 1.5, 0.45, 0.19, 0.27, 0.31, 0.60, 0.28, 0.23, 0.35, 0.11, 0.09, 0.105, 0.72, 0.55, 0.2, 1.0, 1.0,
    20.2, 0.08, 0.11, 0.22, 0.25, 0.013, 0.027, 0.10, 0.09, 0.085, 0.18, 0.34, 0.11, 0.10, 0.15, 0.22, 0.46, 0.11, 0.135, 0.28, 0.053, 0.056, 0.09, 0.80, 0.85, 0.7, 1.0, 1.0,
    21.0, 0.18, 0.25, 0.50, 0.65, 0.006, 0.013, 0.045, 0.024, 0.042, 0.10, 0.06, 0.02, 0.02, 0.11, 0.17, 0.37, 0.075, 0.11, 0.24, 0.040, 0.048, 0.08, 0.85, 0.95, 0.95, 1.0, 1.0,
    22.0, 0.22, 0.31, 0.62, 0.8, 0.004, 0.008, 0.030, 0.015, 0.031, 0.075, 0.0, 0.0, 0.0, 0.095, 0.150, 0.32, 0.064, 0.096, 0.215, 0.034, 0.042, 0.075, 0.86, 1.0, 1.0, 1.0, 1.0,
    24.0, 0.22, 0.31, 0.62, 0.8, 0.004, 0.008, 0.030, 0.015, 0.031, 0.075, 0.0, 0.0, 0.0, 0.095, 0.150, 0.32, 0.064, 0.096, 0.215, 0.034, 0.042, 0.075, 0.86, 1.0, 1.0, 1.0, 1.0,
];

// The colours of the hour: KEYS read between its rows.
fn row(hours: f32) -> Row {
    let mut i = 0;
    while i + 2 < ROWS && KEYS[(i + 1) * WIDTH] <= hours {
        i += 1;
    }
    let a = KEYS[i * WIDTH];
    let b = KEYS[(i + 1) * WIDTH];
    let t = ((hours - a) / (b - a)).max(0.0).min(1.0);
    let mut out = [0.0f32; WIDTH];
    for k in 0..WIDTH {
        out[k] = KEYS[i * WIDTH + k] * (1.0 - t) + KEYS[(i + 1) * WIDTH + k] * t;
    }
    out
}

// A compass azimuth (0 north, 90 east) and a height above the horizon, degrees, as a direction of the renderer (z is south).
fn direction(azimuth: f32, elevation: f32) -> Vec3 {
    let a = azimuth * PI / 180.0;
    let e = elevation * PI / 180.0;
    Vec3::new(cos(e) * sin(a), sin(e), -cos(e) * cos(a))
}

// The sun: up in the east, south at noon, down in the west. Returns azimuth and height, degrees.
fn sun_at(hours: f32) -> (f32, f32) {
    let day = SET - RISE;
    if hours >= RISE && hours <= SET {
        let p = (hours - RISE) / day;
        (75.0 + 210.0 * p, SUN_HIGH * sin(PI * p))
    } else {
        let q = ((hours - SET + 24.0) % 24.0) / (24.0 - day);
        (285.0 + 150.0 * q, -30.0 * sin(PI * q))
    }
}

// The moon goes the sun's way, `behind` hours after it (heavens.rs): a full one is highest at midnight.
fn moon_at(hours: f32, behind: f32) -> (f32, f32) {
    sun_at((hours - behind + 48.0) % 24.0)
}

// Where the light that casts the shadows comes from. It moves with every frame, as the disc in the sky does: in steps, however small, the end of a
// tower's shadow is seen to jump. (Gpu::look_begin keeps the edges from shimmering much meanwhile.)
fn light_direction(hours: f32, behind: f32) -> Vec3 {
    let (az, el) = if hours >= MOON_FROM && hours < MOON_TO { sun_at(hours) } else { moon_at(hours, behind) };
    direction(az, el.max(LOW_LIGHT))
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).max(0.0).min(1.0);
    t * t * (3.0 - 2.0 * t)
}

// A linear colour as the eye gets it at this exposure (look.glsl's lk_finish), for what the renderer wants as sRGB.
fn finished(r: f32, g: f32, b: f32, exposure: f32) -> Color {
    let one = |c: f32| -> u8 {
        let c = c * exposure;
        let c = ((c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14)).max(0.0).min(1.0);
        // the sRGB curve from square roots: within half a step of a byte where it matters
        let a = c.sqrt();
        let b = a.sqrt();
        let v = 0.662 * a + 0.684 * b - 0.3236 * b.sqrt() - 0.0225 * c;
        (v.max(0.0).min(1.0) * 255.0 + 0.5) as u8
    };
    Color::rgb(one(r), one(g), one(b))
}

// The nearest lamps of one kind, kept sorted: (distance squared from the focus, place, kind).
struct Nearest {
    cap: usize,
    list: Vec<(f32, Vec3)>,
}

impl Nearest {
    fn add(&mut self, d2: f32, at: Vec3) {
        if self.list.len() > self.cap && d2 >= self.list[self.cap].0 {
            return;
        }
        let mut i = self.list.len();
        while i > 0 && self.list[i - 1].0 > d2 {
            i -= 1;
        }
        self.list.insert(i, (d2, at));
        if self.list.len() > self.cap + 1 {
            self.list.pop();
        }
    }

    // The lamps and their strengths into the block from lamp `from` on; returns the next free one. A lamp's strength falls to nothing
    // towards the distance of the first one left out (or `reach`), so that none comes or goes with a jump.
    fn write(&self, block: &mut [f32], from: usize, reach: f32, sign: f32, on: f32) -> usize {
        let mut cut = reach;
        if self.list.len() > self.cap {
            cut = cut.min(self.list[self.cap].0.sqrt());
        }
        let mut n = from;
        for i in 0..self.list.len().min(self.cap) {
            let (d2, at) = self.list[i];
            let w = ((cut - d2.sqrt()) / (0.3 * cut).max(0.1)).max(0.0).min(1.0);
            if w <= 0.0 {
                continue;
            }
            let o = (DAY_HEAD + n) * 4;
            block[o] = at.x;
            block[o + 1] = at.y;
            block[o + 2] = at.z;
            block[o + 3] = sign * w * on;
            n += 1;
        }
        n
    }
}

pub struct Daylight {
    pub on: bool, // a time is set
    pub air: Option<Air>, // what the weather does to the light (weather.rs)
    hours: f32,
    days: f32,   // midnights gone by
    first: f32,  // the moon's phase at the start
    rate: f32, // hours a second of game time (FANG_DAY)
    prev_key: bool,
    label: f32, // seconds the time is still shown
    deep: f32, // is the eye in the bunker (worldlib's bunker.rs)? 0 to 1: no day gets there
    inside: f32, // how far the player has gone indoors, for the torch
    used: f32, // how used the eyes are to the dark, 0 to 1
    calm: bool, // no strong flashes (blastdraw.rs)
    rooms: RoomLight, // by which windows light gets into the rooms near the camera,
    dim: f32,  // and how used the eyes are to the one it is in,
    eye: [f64; 3], // where that was
    block: Vec<f32>,
    street: Nearest,
    porch: Nearest,
    extra: Batch, // the points of light of far lamps and the porch lanterns, made anew each frame
    pub shots: Vec<MuzzleFlash>, // the flashes of the shots just fired, set before `apply` (shotdraw.rs)
    pub puffs: Vec<Puff>, // the flames and the smoke of the fires, in the richer look; dustdraw.rs draws them with the dust
    pub blaze: crate::blazedraw::Blaze, // fire that goes from thing to thing
    trails: Vec<Trail>, // of the cars that smoke
    beacon: Batch, // the radio tower's lamp and the glow round it
    halo: Batch,
    lit: f32,  // how bright that lamp is now
    clock: f64, // the game's seconds where there is no survival to count them: a sum of the frames' times, so a session replays
    verts: Vec<Vertex>,
    dark: u32, // FANG_DARK, for pictures of rooms: 1 the power is out as in survival, 2 and a torch where the camera is
}

// FANG_TIME=HH:MM (also HH) as hours.
fn parse_time(v: &str) -> Option<f32> {
    let mut hm = [0u32; 2];
    let mut n = 0;
    for part in v.trim().split(':') {
        if n >= 2 {
            return None;
        }
        match part.parse::<u32>() {
            Ok(x) => hm[n] = x,
            Err(_) => return None,
        }
        n += 1;
    }
    if hm[0] > 23 || hm[1] > 59 {
        return None;
    }
    Some(hm[0] as f32 + hm[1] as f32 / 60.0)
}

// two digits
fn two(n: u32) -> String {
    let mut t = String::new();
    if n < 10 {
        t.push('0');
    }
    t.push_str(&n.to_string());
    t
}

// Where a smoking car has been in the last seconds: its smoke stays where it was let out, whatever the car does next.
struct Trail {
    id: u32,
    seed: f32,
    seen: bool,
    at: Vec<Was>,
}

#[derive(Clone, Copy)]
struct Was {
    t: f64,           // the game's seconds
    middle: [f64; 3], // the world's units
    bonnet: [f64; 3],
    v: [f64; 2],      // units a second
}

const SMOKE_LASTS: f64 = 1.0 / 0.42; // seconds, one ball of it
const SMOKE_BALLS: f64 = 30.0; // let out a second by a fast car; a slow one lets out every second of them, one that stands every fourth
const WAKE: f64 = 0.35; // seconds for which the car's wake still draws a ball along

impl Trail {
    // How it was at `t`; None: before it began to smoke.
    fn was(&self, t: f64) -> Option<Was> {
        let n = self.at.len();
        if n == 0 || t < self.at[0].t {
            return None;
        }
        let mut i = n - 1;
        while i > 0 && self.at[i].t > t {
            i -= 1;
        }
        let a = self.at[i];
        if i + 1 >= n {
            return Some(a);
        }
        let b = self.at[i + 1];
        let s = ((t - a.t) / (b.t - a.t).max(1.0e-6)).min(1.0);
        let mix = |p: [f64; 3], q: [f64; 3]| [p[0] + (q[0] - p[0]) * s, p[1] + (q[1] - p[1]) * s, p[2] + (q[2] - p[2]) * s];
        Some(Was { t: t, middle: mix(a.middle, b.middle), bonnet: mix(a.bonnet, b.bonnet), v: b.v })
    }
}

impl Daylight {
    // The trail of the car `w`, with where it is now.
    fn trail_of(&mut self, w: &HarmedCar, now: f64) -> usize {
        let (ax, ay) = (cos(w.angle as f32) as f64, sin(w.angle as f32) as f64);
        let ahead = HALF_LENGTH - 24.0;
        let is = Was { t: now, middle: [w.x, w.y, w.z], bonnet: [w.x + ax * ahead, w.y + ay * ahead, w.z + 36.0], v: [ax * w.speed, ay * w.speed] };
        let close = |t: &Trail| t.at.last().map_or(false, |q| (q.middle[0] - w.x).abs() + (q.middle[1] - w.y).abs() < 60.0);
        // (one that has been got out of has another number, and the same smoke)
        let k = match self.trails.iter().position(|t| t.id == w.id && close(t)).or_else(|| self.trails.iter().position(|t| !t.seen && close(t))) {
            Some(k) => k,
            None => {
                self.trails.push(Trail { id: w.id, seed: (w.x.abs() % 503.0) as f32 + (w.y.abs() % 251.0) as f32, seen: true, at: Vec::new() });
                self.trails.len() - 1
            }
        };
        let t = &mut self.trails[k];
        t.id = w.id;
        t.seen = true;
        if t.at.last().map_or(false, |q| q.t > now) {
            t.at.clear();
        }
        if t.at.last().map_or(true, |q| q.t < now) {
            t.at.push(is);
        }
        while t.at.len() > 2 && t.at[1].t < now - SMOKE_LASTS - 0.1 {
            t.at.remove(0);
        }
        k
    }

    // The smoke of the car with trail `n`: balls that climb `high` from where the car was when it let them out, and grow and fade there. From a fast
    // car they come closer together, are thinner, stream over its roof and climb less. `fire`: it burns, all of it.
    fn plume(&mut self, n: usize, game: &Game, camera_at: Vec3, now: f64, fire: bool, high: f32, wide: f32, thick: f32, col: Color) {
        let trail = &self.trails[n];
        let (wx, wz) = wind_xz(game);
        let last = (now * SMOKE_BALLS).floor();
        let count = (SMOKE_LASTS * SMOKE_BALLS) as usize;
        for back in 0..count {
            let j = last - back as f64;
            let born = j / SMOKE_BALLS;
            let was = match trail.was(born) {
                Some(w) => w,
                None => break,
            };
            let pace = ((was.v[0] * was.v[0] + was.v[1] * was.v[1]).sqrt() * 0.01) as f32; // renderer units a second
            let every = if pace > 2.4 { 1 } else if pace > 0.8 { 2 } else { 4 };
            if (j as i64).rem_euclid(every) != 0 {
                continue;
            }
            let age = now - born;
            let part = (age / SMOKE_LASTS) as f32;
            if part >= 1.0 {
                break;
            }
            let own = trail.seed + (j as i64).rem_euclid(997) as f32 * 17.0;
            let from = if fire { was.middle } else { was.bonnet };
            let fast = (pace / 4.0).min(1.0);
            let drawn = 0.4 * WAKE * age / (age + WAKE); // seconds of its way that it still goes along
            let base = Vec3::new(((from[0] + was.v[0] * drawn - game.ox) * 0.01) as f32, (from[2] * 0.01) as f32 + if fire { 0.7 } else { 0.0 }, ((from[1] + was.v[1] * drawn - game.oy) * 0.01) as f32);
            let climbs = high * (1.0 - 0.55 * fast);
            let lean = part * part * climbs * 0.45;
            let over = if fire { 0.0 } else { 0.34 * fast * (age as f32 * 7.0).min(1.0) };
            let p = base + Vec3::new(wx * lean + 0.35 * wide * sin(own + part * 1.4), part * climbs + over, wz * lean + 0.35 * wide * cos(own * 1.7 + part * 1.1));
            // (who drives looks along the whole trail, and it must not hide the car: it is thin there, and thinner the nearer it comes)
            let d = p - camera_at;
            let far = (d.x * d.x + d.y * d.y + d.z * d.z).sqrt();
            let clear = 1.0 - fast * (1.0 - ((far - 1.0) / 4.5).max(0.0).min(1.0));
            let much = thick * (1.0 - 0.55 * fast) * clear * (part * 5.0).min(1.0) * (1.0 - part);
            let ember = if fire { 0.55 * (1.0 - part * 2.0).max(0.0) } else { 0.0 };
            self.puffs.push(Puff::hot_smoke(p, wide * (0.55 + (1.0 + 0.5 * fast) * part), col, much, own, part, base.y - 10.0, ember));
        }
    }

    pub fn new(look: bool) -> Daylight {
        let mut d = Daylight {
            on: false,
            air: None,
            hours: 12.0,
            days: 0.0,
            first: heavens::FIRST,
            rate: 0.0,
            prev_key: false,
            label: 0.0,
            deep: 0.0,
            inside: 0.0,
            used: 0.0,
            calm: crate::blastdraw::calm(),
            rooms: RoomLight::new(),
            dim: 0.0,
            eye: [1.0e9; 3],
            block: vec![0.0; DAY_FLOATS],
            street: Nearest { cap: STREET_LAMPS, list: Vec::new() },
            porch: Nearest { cap: PORCH_LAMPS, list: Vec::new() },
            extra: Batch::new(),
            shots: Vec::new(), puffs: Vec::new(), blaze: crate::blazedraw::Blaze::new(),
            trails: Vec::new(),
            beacon: Batch::new(),
            halo: Batch::new(),
            lit: 0.0,
            clock: 0.0,
            verts: Vec::new(),
            dark: std::env::var("FANG_DARK").ok().and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(0),
        };
        let time = std::env::var("FANG_TIME").ok();
        let day = std::env::var("FANG_DAY").ok();
        if !look {
            // survival has a clock of its own that reads them too
            let survival = match std::env::var("FANG_SURVIVAL") {
                Ok(v) => v.trim() == "1",
                Err(_) => false,
            };
            if (time.is_some() || day.is_some()) && !survival {
                eprintln!("worldvk: FANG_TIME and FANG_DAY need the richer look (FANG_VK_LOOK=1)");
            }
            return d;
        }
        if let Some(v) = time {
            match parse_time(&v) {
                Some(h) => {
                    d.hours = h;
                    d.on = true;
                }
                None => eprintln!("worldvk: ignoring FANG_TIME={} (want HH:MM)", v),
            }
        }
        if let Some(v) = day {
            match v.trim().parse::<f32>() {
                Ok(minutes) if minutes > 0.0 => {
                    d.rate = 24.0 / (60.0 * minutes);
                    d.on = true;
                }
                _ => eprintln!("worldvk: ignoring FANG_DAY={} (want minutes, above zero)", v),
            }
        }
        d
    }

    // The console's `time HH:MM`. False if that is not a time.
    pub fn set(&mut self, text: &str) -> bool {
        match parse_time(text) {
            Some(h) => {
                self.hours = h;
                self.on = true;
                self.label = LABEL_SECONDS;
                true
            }
            None => false,
        }
    }

    pub fn hour(&self) -> f32 {
        self.hours
    }

    // The hour is kept elsewhere (survival's clock): the light takes it, every frame.
    pub fn follow(&mut self, hour: f32, day: u32) {
        self.hours = hour;
        self.days = day.max(1) as f32 - 1.0;
        self.on = true;
    }

    // Once a frame: the key and the passing of the day.
    pub fn update(&mut self, input: &Input, look: bool) {
        if !look {
            return;
        }
        self.clock += input.dt as f64;
        if input.period() && !self.prev_key {
            self.on = true;
            let step = if input.thrust() { 23.0 } else { 1.0 };
            self.hours += step;
            if input.thrust() {
                self.days = (self.days - 1.0).max(0.0); // back by an hour is on by 23 and a day less
            }
            self.label = LABEL_SECONDS + input.dt;
        }
        self.prev_key = input.period();
        if self.on {
            self.hours += self.rate * input.dt;
        }
        while self.hours >= 24.0 {
            self.hours -= 24.0;
            self.days += 1.0;
        }
        self.label = (self.label - input.dt).max(0.0);
    }

    fn moon(&self, h: f32) -> heavens::Moon {
        heavens::moon(self.first, self.days + h / 24.0)
    }

    // The light of an hour in the weather of now.
    // `least`: at night at least so much of a full moon's light is there, whatever its phase.
    fn light(&self, h: f32, least: f32) -> Row {
        let mut k = row(h);
        let moon = self.moon(h);
        if h < MOON_FROM || h >= MOON_TO {
            // KEYS has the light of a full moon, high up: a thin or a low one gives less, and without one the stars' light is left
            let up = (moon.light * smooth(1.0, 14.0, moon_at(h, moon.behind).1)).max(least);
            for c in 0..3 {
                k[1 + c] *= up;
                let less = 1.0 - 0.34 * (1.0 - up) * k[24];
                k[5 + c] *= less;
                k[8 + c] *= less;
                k[14 + c] *= less;
                k[17 + c] *= less;
                k[20 + c] *= less;
            }
            k[4] *= smooth(0.0, 0.25, up);
        }
        if let Some(a) = &self.air {
            a.tint(&mut k, light_direction(h, moon.behind).y);
        }
        k
    }

    // The hour and how many midnights have gone by, for what the weather does with them.
    pub fn when(&self) -> (f32, f32) {
        (self.hours, self.days)
    }

    // How far the lamps are on, 0 to 1 (a driven car's head lamps with them): 0 while no time of day is set. For the dashboard.
    pub fn lamps_on(&self) -> f32 {
        if self.on { self.light(self.hours, 0.0)[26] } else { 0.0 }
    }

    // The time on the screen for a few seconds after a step (only with the look).
    pub fn draw_label(&self, gpu: &mut Gpu) {
        if self.label <= 0.0 {
            return;
        }
        let minutes = (self.hours * 60.0 + 0.5) as u32 % 1440;
        let mut text = two(minutes / 60);
        text.push(':');
        text.push_str(&two(minutes % 60));
        let u = (gpu.height() as f32 / 720.0).max(0.7);
        let scale = screen::size(14.0 * u);
        let x = (gpu.width() - gpu.hud_words_width(scale, &text)) / 2;
        gpu.hud_words(x, (24.0 * u) as i32, scale, WHITE, self.label.min(1.0), &text);
    }

    // Before begin_frame: the light of the hour and the lamps to the renderer, and the sun or moon to the environment.
    pub fn apply(&mut self, gpu: &mut Gpu, game: &Game, camera_at: Vec3, forward: Vec3, env: &mut Environment) -> Result<(), String> {
        self.puffs.clear();
        if !self.on {
            // the plain look has no light of the hour, but what burns is to be seen in it too: small flames and the sparks
            self.extra = Batch::new();
            self.blaze.frame(game, camera_at);
            self.blaze.points(game, camera_at, false, &mut self.extra);
            return gpu.look_day(None);
        }
        let h = self.hours;
        // (a scene's `lights on`: as before it all happened)
        let dark = (game.survival.is_some() || self.dark > 0) && !game.stage.as_ref().map_or(false, |s| s.scene.lights);
        let mut k = self.light(h, if dark { DARK_LEAST } else { 0.0 });
        let clear = match &self.air {
            Some(a) => a.disc(),
            None => 1.0,
        };
        let below = game.world.under(camera_at.x as f64 * 100.0 + game.ox, camera_at.z as f64 * 100.0 + game.oy, camera_at.y as f64 * 100.0);
        self.deep += ((if below { 1.0 } else { 0.0 }) - self.deep) * DEEP_EASE;
        if self.deep < 0.004 {
            self.deep = 0.0;
        }
        if self.deep > 0.0 {
            // the hour is one of the night there, and nothing comes from the sky
            let dark = self.light(1.0, DARK_LEAST);
            for i in 1..k.len() {
                k[i] += (dark[i] - k[i]) * self.deep;
            }
            for i in 1..5 {
                k[i] *= 1.0 - self.deep;
            }
            k[27] *= 1.0 - self.deep;
        }
        if dark {
            // the power is out and nobody is at home: the moon is all there is
            let night = k[24];
            for i in 1..4 {
                k[i] *= 1.0 - DARK_MOON * night;
            }
            // (the glow round the sun with it: alone in a darkened sky it was a red wall)
            for i in 5..14 {
                k[i] *= 1.0 - DARK_SKY * night;
            }
            for i in 14..23 {
                k[i] *= 1.0 - DARK_AIR * night;
            }
            k[27] = -1.0; // no window is lit, and no room by day
        }
        let (saz, sel) = sun_at(h);
        let phase = self.moon(h);
        let (maz, mel) = moon_at(h, phase.behind);
        let sun = direction(saz, sel);
        let moon = direction(maz, mel);
        if let Some(s) = &game.survival {
            // without the torch the eyes get used to the dark, more so behind the slats of a wardrobe
            let goal = if s.hide.is_some() { 1.0 } else if s.torch || !s.player.on_foot { 0.0 } else { 0.45 };
            self.used += (goal * k[24] - self.used) * USED_EASE;
            k[23] *= 1.0 + USED_MOST * self.used;
        }
        let (exposure, night, stars, lamps, windows) = (k[23], k[24], k[25], k[26], k[27]);
        let street = if dark { 0.0 } else { lamps };
        for i in 0..self.block.len() {
            self.block[i] = 0.0;
        }
        let head: [f32; 36] = [
            sun.x, sun.y, sun.z, night,
            moon.x, moon.y, moon.z, stars,
            k[1], k[2], k[3], k[4],
            k[5], k[6], k[7], exposure,
            k[8], k[9], k[10], street,
            k[11], k[12], k[13], windows,
            k[14], k[15], k[16], smooth(-2.0, 1.0, sel) * clear,
            k[17], k[18], k[19], smooth(-1.0, 4.0, mel) * clear,
            k[20], k[21], k[22], 0.0,
        ];
        for i in 0..head.len() {
            self.block[i] = head[i];
        }
        if let Some(c) = &game.cars {
            if let Some(d) = c.driven {
                let a = d.state.angle as f32;
                let p = d.pitch as f32;
                let at = Vec3::new(((d.state.x - game.ox) * 0.01) as f32, (d.z * 0.01) as f32, ((d.state.y - game.oy) * 0.01) as f32);
                let on = lamps * d.cond.lamps();
                let car = [at.x, at.y, at.z, on, cos(a) * cos(p), sin(p), sin(a) * cos(p), (HALF_LENGTH * 0.01) as f32];
                for i in 0..8 {
                    self.block[36 + i] = car[i];
                }
            }
        }
        if let Some(a) = &self.air {
            let w = a.block(camera_at.y);
            for i in 0..8 {
                self.block[44 + i] = w[i];
            }
            for i in 0..4 {
                self.block[DAY_MIST * 4 + i] = a.mist[i];
            }
            let sfx = a.snow_fx();
            for i in 0..4 {
                self.block[DAY_SNOW * 4 + i] = sfx[i];
            }
        } else {
            for i in 0..4 {
                self.block[DAY_SNOW * 4 + i] = 0.0;
            }
        }
        self.block[46] = camera_at.y; // the air thins with the height, weather or not
        let turned = heavens::turn(h, self.days);
        let o = DAY_HEAVEN * 4;
        self.block[o] = phase.toward;
        self.block[o + 1] = phase.light;
        self.block[o + 2] = cos(turned);
        self.block[o + 3] = sin(turned);
        if stars > 0.0 {
            for i in 0..DAY_STARS {
                let s = heavens::star(i, turned);
                for c in 0..4 {
                    self.block[o + 4 + i * 4 + c] = s[c];
                }
            }
        }
        // the rooms of the houses near the camera, and the eyes that get used to them
        let key = light_direction(h, phase.behind);
        let eye = [camera_at.x as f64 * 100.0 + game.ox, camera_at.z as f64 * 100.0 + game.oy, camera_at.y as f64 * 100.0];
        self.rooms.gather(&game.world, eye, game.ox, game.oy, [key.x as f64, key.y as f64, key.z as f64], &mut self.block[DAY_ROOMS * 4..(DAY_ROOMS + DAY_ROOM_VECS) * 4]);
        let dim = if self.rooms.inside >= 0.0 { 1.0 - smooth(0.05, 0.90, self.rooms.inside as f32) } else { 0.0 };
        // (somebody who is somewhere else at once has been there a while)
        let far = (eye[0] - self.eye[0]).abs() + (eye[1] - self.eye[1]).abs() + (eye[2] - self.eye[2]).abs() > 300.0;
        self.eye = eye;
        self.dim += (dim - self.dim) * if far { 1.0 } else { ROOM_EASE };
        let exposure = exposure * (1.0 + ROOM_MOST * self.dim * (1.0 - night));
        self.block[15] = exposure;
        if self.dark == 2 && game.survival.is_none() {
            let from = camera_at + forward * TORCH_AHEAD;
            let torch = [from.x, from.y, from.z, lamps.max(TORCH_BY_DAY), forward.x, forward.y, forward.z, 0.0];
            for i in 0..8 {
                self.block[36 + i] = torch[i];
            }
        }
        if let Some(s) = &game.survival {
            // it shines in the dark, and by day in a house
            let goal = if s.player.indoors { 1.0 } else { 0.0 };
            self.inside += (goal - self.inside) * TORCH_EASE;
            let lamps = lamps.max(if self.inside < 0.02 { 0.0 } else { self.inside * TORCH_BY_DAY });
            // something is near, and the torch knows
            let uneasy = s.unease() as f32;
            let lamps = if uneasy > 0.0 {
                let t = s.seconds as f32;
                let dips = sin(t * 31.0) * sin(t * 17.3) + 0.6 * sin(t * 47.0) * sin(t * 5.1);
                if dips > 0.75 - 0.8 * uneasy { lamps * (1.0 - 0.9 * uneasy.max(0.5)) } else { lamps }
            } else {
                lamps
            };
            if s.torch && !s.dead && s.player.on_foot && lamps > 0.0 {
                let at = Vec3::new(((game.ch.x - game.ox) * 0.01) as f32, (game.ch.z * 0.01) as f32 + TORCH_UP, ((game.ch.y - game.oy) * 0.01) as f32);
                let from = at + forward * TORCH_AHEAD;
                let torch = [from.x, from.y, from.z, lamps, forward.x, forward.y, forward.z, 0.0];
                for i in 0..8 {
                    self.block[36 + i] = torch[i];
                }
            }
        }
        if let Some(s) = &game.survival {
            // what stands between the camera and the player, or the car, is seen through
            if game.squad.is_some() {
                self.block[WHO + 3] = 0.0;
            } else if s.player.on_foot && game.boom.sights >= worldlib::survive_sights::SWAP {
                // at the eye nothing stands between, and the gun and hands before it are not to be thinned out
                self.block[WHO + 3] = 0.0;
            } else if s.player.on_foot && !s.dead {
                let who = [((game.ch.x - game.ox) * 0.01) as f32, (game.ch.z * 0.01) as f32 + THROUGH_UP, ((game.ch.y - game.oy) * 0.01) as f32, if !s.player.indoors { THROUGH } else if s.player.aiming { 0.15 } else { 0.1 }];
                for i in 0..4 {
                    self.block[WHO + i] = who[i];
                }
            } else if game.driving() {
                for i in 0..3 {
                    self.block[WHO + i] = self.block[36 + i];
                }
                self.block[WHO + 3] = THROUGH_CAR;
            }
        }
        self.extra = Batch::new();
        let count = self.lamps(game, camera_at, forward, street);
        let count = self.flare(game, camera_at, night, count);
        self.blaze.frame(game, camera_at);
        let count = self.blaze.lamps(game, camera_at, &mut self.block, count, night, self.calm);
        if gpu.look_on() {
            self.blaze.puffs(game, night, &mut self.puffs);
        }
        self.blaze.points(game, camera_at, gpu.look_on(), &mut self.extra);
        let count = self.fires(game, camera_at, count, gpu.look_on());
        let count = self.wrecks(game, camera_at, night, count, gpu.look_on());
        let count = crate::blastdraw::lamps(game, &mut self.block, count, self.calm);
        let count = crate::shotdraw::lamps(game, &self.shots, &mut self.block, count, if self.calm { 0.0 } else { night });
        let count = self.bunker(game, camera_at, count);
        self.eyes(game, camera_at, night);
        self.tower(game, camera_at);
        self.block[35] = count as f32;
        if game.survival.as_ref().map(|s| s.siren).unwrap_or(false) {
            self.flash(game, camera_at, night, count);
        }

        env.light_dir = light_direction(h, phase.behind);
        env.fog_color = finished(k[8], k[9], k[10], exposure);
        env.sky_top = finished(k[5], k[6], k[7], exposure);
        env.sun_glow *= (1.0 - night) * clear;
        gpu.look_day(Some(&self.block))
    }

    // A supply crate that nobody has opened burns a flare: red sparks that go up from it, seen from far by day and night, and at night
    // its light on the ground as lamp `n`. Returns the next free lamp.
    fn flare(&mut self, game: &Game, eye: Vec3, night: f32, n: usize) -> usize {
        let s = match &game.survival {
            Some(s) => s,
            None => return n,
        };
        // one flare at a time: the radio tower's crate once one is near it, else the other
        let burns = |c: &worldlib::survive_crate::Crate| !c.open && c.high <= 0.0;
        let near = s.drops.answer.filter(|c| burns(c) && (c.x - game.ch.x).abs().max((c.y - game.ch.y).abs()) < 4000.0);
        let c = match near.or(s.drops.lying.filter(|c| burns(c))) {
            Some(c) => c,
            None => return n,
        };
        let foot = Vec3::new(((c.x - game.ox) * 0.01) as f32, ((c.z + 38.0) * 0.01) as f32, ((c.y - game.oy) * 0.01) as f32);
        for k in 0..FLARE_SPARKS {
            let part = ((s.seconds as f32 * 0.16 + (k * 7 % FLARE_SPARKS) as f32 / FLARE_SPARKS as f32) % 1.0).max(0.0);
            let sway = part * part * 0.9 + 0.04;
            let at = foot + Vec3::new(sway * sin(part * 9.0 + k as f32), part * FLARE_HIGH, sway * cos(part * 7.0 + k as f32 * 2.0));
            let to = at - eye;
            let far = to.length_sq().sqrt().max(0.1);
            let half = 0.026f32.max(far * 0.0022) * (1.0 - part * 0.7);
            point(&mut self.extra, at, to * (1.0 / far), half, Color::rgb(255, (40.0 + 70.0 * (1.0 - part)) as u8, 20));
        }
        // the fire itself keeps its size on the screen far off
        let to = foot - eye;
        let far = to.length_sq().sqrt().max(0.1);
        let lick = 1.0 + 0.25 * sin(s.seconds as f32 * 23.0) + 0.15 * sin(s.seconds as f32 * 37.0);
        point(&mut self.extra, foot, to * (1.0 / far), 0.075f32.max(far * 0.0105) * lick, Color::rgb(255, 44, 24));
        point(&mut self.extra, foot - to * (0.02 / far), to * (1.0 / far), 0.035f32.max(far * 0.005) * lick, Color::rgb(255, 114, 70));
        let o = (DAY_HEAD + n) * 4;
        if night < 0.1 || n >= DAY_LAMPS {
            return n;
        }
        self.block[o] = foot.x;
        self.block[o + 1] = foot.y + 1.2;
        self.block[o + 2] = foot.z;
        self.block[o + 3] = 2.0 + night * (0.78 + 0.14 * sin(s.seconds as f32 * 17.0) + 0.08 * sin(s.seconds as f32 * 29.0));
        n + 1
    }

    // The lamp on the radio tower's mast (worldlib's tower.rs has its rule): a red point that keeps its size however far off, and a faint glow
    // round it. It is drawn without the fog (draw), for it is seen from as far as the tower is.
    fn tower(&mut self, game: &Game, eye: Vec3) {
        self.beacon = Batch::new();
        self.halo = Batch::new();
        let t = match game.world.cache.laid(&game.world.seed) {
            Some(net) if net.civic => match &net.places.tower {
                Some(t) => t.at,
                None => return,
            },
            _ => return,
        };
        let (seconds, full) = match &game.survival {
            Some(s) => (s.seconds, s.signal.full()),
            None => (self.clock, false),
        };
        self.lit = tower::lamp(self.hours as f64, seconds, full);
        if self.lit <= 0.0 {
            return;
        }
        let at = Vec3::new(((t.x - game.ox) * 0.01) as f32, ((t.z + tower::LAMP_UP) * 0.01) as f32, ((t.y - game.oy) * 0.01) as f32);
        let to = at - eye;
        let far = to.length_sq().sqrt().max(0.5);
        let look = to * (1.0 / far);
        // (out of its own glass, towards the eye)
        let at = at - look * 0.3;
        let red = |k: f32| Color::rgb((255.0 * k) as u8, (34.0 * k) as u8, (22.0 * k) as u8);
        let dim = 0.45 + 0.55 * self.lit;
        point(&mut self.beacon, at, look, 0.13f32.max(far * 0.0027) * (0.7 + 0.3 * self.lit), red(dim));
        point(&mut self.halo, at - look * 0.05, look, 0.55f32.max(far * 0.010), red(1.0));
    }

    // The eyes of the one that follows (worldlib's survive_stalk.rs): red points in the dark, when it looks this way.
    fn eyes(&mut self, game: &Game, eye: Vec3, night: f32) {
        let s = match &game.survival {
            Some(s) => s,
            None => return,
        };
        if s.stalk.who == 0 || night.max(self.dim) < EYES_DARK {
            return;
        }
        for z in s.foes.list.iter() {
            if z.id != s.stalk.who || !z.alive() {
                continue;
            }
            let (fx, fy) = (-sin(z.yaw), -cos(z.yaw));
            let tall = survival::foe::def(z.kind).scale as f32;
            let foot = Vec3::new(((z.x - game.ox) * 0.01) as f32, (z.z * 0.01) as f32, ((z.y - game.oy) * 0.01) as f32);
            let mut head = foot + Vec3::new(fx * 0.075, 0.69 * tall, fy * 0.075);
            let mut look = Vec3::new(fx, 0.0, fy);
            let mut side = Vec3::new(fy, 0.0, -fx);
            // it leans, ducks and bites: the eyes are where its head is drawn
            if let Some(f) = s.stalker_face(&game.onslaught) {
                let root = f.head.transform_point(Vec3::ZERO);
                head = Vec3::new(((f.at[0] - game.ox) * 0.01) as f32, (f.at[2] * 0.01) as f32, ((f.at[1] - game.oy) * 0.01) as f32) + f.head.transform_point(EYES_AT) * 0.01;
                look = (f.head.transform_point(Vec3::new(0.0, 0.0, 1.0)) - root).normalized();
                side = (f.head.transform_point(Vec3::new(1.0, 0.0, 0.0)) - root).normalized();
            } else if z.knock > 0.0 {
                continue; // (it lies)
            }
            let to = eye - head;
            let far = to.length_sq().sqrt().max(0.1);
            if to.dot(look) / far < 0.3 {
                continue;
            }
            for k in 0..2 {
                let aside = (if k == 0 { EYES_APART } else { -EYES_APART }) * (1.0f32).max(far * 0.12);
                // (a little before the face, as seen from here; near by they are no larger than eyes)
                let at = head + side * aside + to * ((far * 0.03).min(0.22) / far);
                point(&mut self.extra, at, to * (-1.0 / far), 0.0032f32.max(far * 0.0023), Color::rgb(255, 60, 26));
            }
        }
    }

    // Burning petrol (worldlib's survive_fire.rs) and who walks about in flames. Each fire lights what is round it, day and night.
    // `soft`: flames and smoke (into `puffs`), else squares.
    fn fires(&mut self, game: &Game, eye: Vec3, n: usize, soft: bool) -> usize {
        let s = match &game.survival {
            Some(s) => s,
            None => return n,
        };
        let mut n = n;
        let t = s.seconds as f32;
        let wind = wind_xz(game);
        let (wx, wz) = (wind.0 * 0.75, wind.1 * 0.75);
        for f in s.fires.burning.iter() {
            let much = f.strength() as f32;
            let foot = Vec3::new(((f.x - game.ox) * 0.01) as f32, (f.z * 0.01) as f32, ((f.y - game.oy) * 0.01) as f32);
            let seed = (f.x.abs() % 503.0) as f32 + (f.y.abs() % 251.0) as f32;
            let flick = fire_flicker(t, seed, self.calm);
            let many = (if soft { PATCH_FLAMES } else { FIRE_FLAMES } as f64 * (f.wide / survive_fire::WIDE).max(0.5).min(1.6)) as usize;
            for k in 0..many {
                // spread across the round patch with a denser, taller hot core and licking outer rim
                let inner = k * 3 < many;
                let frac = (k as f32 + 0.5) / many as f32;
                let far = if inner { frac.sqrt() * 0.52 } else { (0.38 + 0.62 * frac).sqrt() } * (f.wide as f32) * 0.0095 * much;
                let turn = k as f32 * 2.39996 + seed * 0.17;
                let high = if inner { 0.78 - 0.18 * frac } else { 0.56 - 0.28 * (far / 0.95) };
                let at = foot + Vec3::new(cos(turn) * far, 0.0, sin(turn) * far);
                if soft {
                    // no two as high
                    let own = 0.78 + 0.55 * ((k * 5 % PATCH_FLAMES) as f32 / PATCH_FLAMES as f32);
                    let wide = (if inner { 0.16 } else { 0.12 }) + 0.12 * high * much;
                    self.puffs.push(Puff::flame_wind(at, wide, high * own * much, much, seed + k as f32 * 37.3, wx, wz));
                } else {
                    self.flame(eye, at, t, k, high * much, 0.062 * much);
                }
            }
            if soft {
                self.smoke(foot + Vec3::new(0.0, 0.48 * much, 0.0), t, seed, 10, 2.3, 0.58 * much, 0.54 * much, Color::rgb(48, 43, 39), wind, 0.62 * much);
                self.embers(eye, foot + Vec3::new(0.0, 0.20 * much, 0.0), t, seed, 16, 0.58 * much, 2.2 * much, wind);
            }
            n = self.glow(n, foot + Vec3::new(0.0, 0.55, 0.0), much * (0.72 * flick));
        }
        for p in s.craft.props.iter() {
            if !p.on {
                continue;
            }
            let foot = Vec3::new(((p.x - game.ox) * 0.01) as f32, (p.z * 0.01) as f32, ((p.y - game.oy) * 0.01) as f32);
            if p.kind == survival::craft::PROP_CAMPFIRE {
                let seed = (p.x.abs() % 503.0) as f32 + (p.y.abs() % 251.0) as f32;
                let flick = fire_flicker(t, seed, self.calm);
                for k in 0..(if soft { 8usize } else { 6 }) {
                    let turn = k as f32 * 2.39996;
                    let wide = if k == 0 { 0.0 } else { 0.048 + 0.024 * (k % 3) as f32 };
                    let at = foot + Vec3::new(cos(turn) * wide, 0.04, sin(turn) * wide);
                    if soft {
                        let (half, high) = if k == 0 { (0.10, 0.42) } else if k == 1 { (0.075, 0.30) } else { (0.052 + 0.01 * (k % 3) as f32, 0.16 + 0.05 * (k % 4) as f32) };
                        self.puffs.push(Puff::flame_wind(at, half, high, 1.0, seed + k as f32 * 37.3, wx * 0.75, wz * 0.75));
                    } else {
                        self.flame(eye, at, t * 0.85, k, 0.24, 0.042);
                    }
                }
                if soft {
                    // glowing coals nestled in the fire pit
                    for k in 0..7usize {
                        let turn = k as f32 * 2.39996 + seed;
                        let r = 0.02 + 0.09 * ((k as f32 + 0.5) / 7.0).sqrt();
                        let at = foot + Vec3::new(cos(turn) * r, 0.02 + 0.02 * ((k % 2) as f32), sin(turn) * r);
                        let to = at - eye;
                        let far = to.length_sq().sqrt();
                        if far > 0.15 && far < 80.0 {
                            let pulse = 0.5 + 0.5 * sin(t * (2.6 + 0.7 * k as f32) + seed);
                            let col = Color::rgb(255, (72.0 + 96.0 * pulse) as u8, (14.0 + 28.0 * pulse) as u8);
                            point(&mut self.extra, at, to * (1.0 / far), 0.012 + 0.008 * pulse, col);
                        }
                    }
                    self.smoke(foot + Vec3::new(0.0, 0.38, 0.0), t * 0.7, seed, 10, 1.4, 0.16, 0.42, Color::rgb(138, 134, 128), wind, 0.48);
                    self.embers(eye, foot + Vec3::new(0.0, 0.10, 0.0), t, seed, 12, 0.14, 1.25, wind);
                }
                n = self.glow(n, foot + Vec3::new(0.0, 0.36, 0.0), 0.58 * flick);
            } else if p.kind == survival::craft::PROP_WORK_LIGHT && n < DAY_LAMPS {
                let o = (DAY_HEAD + n) * 4;
                self.block[o] = foot.x;
                self.block[o + 1] = foot.y + 0.38;
                self.block[o + 2] = foot.z;
                self.block[o + 3] = 0.95; // warm-white steady lamp (0..2 range in night_scene.glsl)
                n += 1;
            }
        }
        if s.fires.player_burn > 0.0 {
            let foot = Vec3::new(((game.ch.x - game.ox) * 0.01) as f32, (game.ch.z * 0.01) as f32, ((game.ch.y - game.oy) * 0.01) as f32);
            let posture = if game.ch.prone > 0.5 { 0.30 } else if game.ch.crouch > 0.5 { 0.75 } else { 1.0 };
            let sights = game.boom.sights >= worldlib::survive_sights::SWAP;
            n = self.burn_figure(eye, foot, 1.0, !s.dead, posture, s.fires.player_burn, 31.7, t, wind, soft, sights, n);
        }
        for z in s.foes.list.iter() {
            if z.burn <= 0.0 {
                continue;
            }
            let tall = survival::foe::def(z.kind).scale as f32;
            let foot = Vec3::new(((z.x - game.ox) * 0.01) as f32, (z.z * 0.01) as f32, ((z.y - game.oy) * 0.01) as f32);
            n = self.burn_figure(eye, foot, tall, z.alive(), 1.0, z.burn, (z.id % 97) as f32 * 11.0, t, wind, soft, false, n);
        }
        for npc in s.npcs.list.iter() {
            if npc.burn <= 0.0 {
                continue;
            }
            let p = npc.place();
            let foot = Vec3::new(((p[0] - game.ox) * 0.01) as f32, (p[2] * 0.01) as f32, ((p[1] - game.oy) * 0.01) as f32);
            let posture = if npc.crouch > 0.5 { 0.75 } else { 1.0 };
            n = self.burn_figure(eye, foot, 1.0, !npc.dead, posture, npc.burn, (npc.id % 97) as f32 * 13.7, t, wind, soft, false, n);
        }
        n
    }

    // Flames, glow, smoke, embers, and dynamic light wrapping a burning player, zombie, or NPC.
    fn burn_figure(&mut self, eye: Vec3, foot: Vec3, tall: f32, alive: bool, posture: f32, burn: f64, seed: f32, t: f32, wind: (f32, f32), soft: bool, sights: bool, n: usize) -> usize {
        let heat = ((burn / 1.5).min(1.0).max(0.0)) as f32;
        if heat <= 0.01 {
            return n;
        }
        let (wx, wz) = (wind.0 * 0.75, wind.1 * 0.75);
        let fall = if alive { posture } else { 0.25 };
        let flick = fire_flicker(t, seed, self.calm);
        let to = eye - foot;
        let flat = (to.x * to.x + to.z * to.z).sqrt().max(0.001);
        let toward = Vec3::new(to.x / flat, 0.0, to.z / flat);
        if soft {
            let count = 8usize;
            for k in 0..count {
                let fk = k as f32;
                let turn = fk * 2.39996 + seed;
                let up = if sights {
                    0.02 + 0.048 * fk
                } else {
                    0.03 + 0.082 * fk
                };
                let wide = if alive { 0.07 + 0.035 * (k % 2) as f32 } else { 0.24 };
                let front = k % 2 == 1;
                let base = foot + Vec3::new(cos(turn) * wide, up * tall * fall, sin(turn) * wide);
                let at = if front && !sights { base + toward * 0.11 } else if sights { base - toward * 0.12 } else { base };
                let scale = 0.65 + 0.35 * heat;
                let (half, high) = if front {
                    (0.045 + 0.012 * (k % 3) as f32, (0.16 + 0.04 * (k % 4) as f32) * scale)
                } else {
                    (0.060 + 0.012 * (k % 3) as f32, (0.20 + 0.08 * (k % 4) as f32) * scale)
                };
                self.puffs.push(Puff::flame_wind(at, half * scale, high * if sights { 0.75 } else { 1.0 }, 0.88 * heat, seed + fk * 37.3, wx, wz));
            }
            self.smoke(foot + Vec3::new(0.0, 0.72 * tall * fall, 0.0), t, seed, 8, 1.25, 0.22 * (0.65 + 0.35 * heat), 0.45 * heat, Color::rgb(48, 43, 39), wind, 0.42 * heat);
            self.embers(eye, foot + Vec3::new(0.0, 0.35 * tall * fall, 0.0), t, seed, 7, 0.16, 1.05 * (0.6 + 0.4 * heat), wind);
        } else {
            for k in 0..14usize {
                let turn = k as f32 * 2.39996 + seed;
                let up = 0.05 + 0.045 * (k as f32);
                let wide = if alive { 0.10 } else { 0.28 };
                let at = foot + Vec3::new(cos(turn) * wide, up * tall * fall, sin(turn) * wide);
                self.flame(eye, at, t + seed, k, 0.28 * (0.55 + 0.45 * heat), 0.038 * (0.6 + 0.4 * heat));
            }
        }
        if n < FIRE_LAMPS || (sights && n < DAY_LAMPS) {
            self.glow(n, foot + Vec3::new(0.0, 0.5 * tall * fall, 0.0), 0.26 * heat * flick)
        } else {
            n
        }
    }

    // The bunker's lamps, which still burn: those of the storey the eye is on, and from the hut the one at the foot of the ladder.
    fn bunker(&mut self, game: &Game, eye: Vec3, n: usize) -> usize {
        let d = match &game.world.deep {
            Some(d) if game.world.houses => *d,
            _ => return n,
        };
        let open = self.deep > 0.0 || game.world.hatch_open();
        let mut n = n;
        for l in worldlib::bunker::lamps() {
            let p = d.lamp(&l);
            let at = Vec3::new(((p[0] - game.ox) * 0.01) as f32, (p[2] * 0.01) as f32, ((p[1] - game.oy) * 0.01) as f32);
            let to = at - eye;
            // (walls and floors do not stop them: none is let through a floor)
            if n >= DAY_LAMPS || to.length_sq() > 81.0 || to.y > 0.95 || to.y < if l.entry && open { -4.0 } else { -0.3 } {
                continue;
            }
            let o = (DAY_HEAD + n) * 4;
            self.block[o] = at.x;
            self.block[o + 1] = at.y;
            self.block[o + 2] = at.z;
            self.block[o + 3] = if l.red { -4.0 - 0.55 } else { -2.0 - 0.85 }; // (night_scene.glsl)
            n += 1;
        }
        n
    }

    // Harmed cars (worldlib's cars.rs): thin smoke from the bonnet, black when it is worse, flames from the bonnet and the windows while
    // one burns, and a little from the shell for a minute after. Only the few nearest, and nothing where every car is whole.
    fn wrecks(&mut self, game: &Game, eye: Vec3, night: f32, n: usize, soft: bool) -> usize {
        let cars = match &game.cars {
            Some(c) => c,
            None => return n,
        };
        let list = cars.harmed((eye.x as f64) * 100.0 + game.ox, (eye.z as f64) * 100.0 + game.oy, SMOKE_SEEN);
        let mut n = n;
        let t = game.seconds as f32;
        let wind = wind_xz(game);
        let (wx, wz) = (wind.0 * 0.75, wind.1 * 0.75);
        for q in self.trails.iter_mut() {
            q.seen = false;
        }
        for w in list.iter().filter(|w| w.whole < crash::SMOKES && w.dead < crash::BURNS + SHELL_SMOKES).take(SMOKERS) {
            let (dx, dy) = (cos(w.angle as f32), sin(w.angle as f32));
            let ahead = Vec3::new(dx, 0.0, dy);
            let side = Vec3::new(-dy, 0.0, dx);
            let middle = Vec3::new(((w.x - game.ox) * 0.01) as f32, (w.z * 0.01) as f32, ((w.y - game.oy) * 0.01) as f32);
            let bonnet = middle + ahead * (((HALF_LENGTH - 24.0) * 0.01) as f32) + Vec3::new(0.0, 0.36, 0.0);
            let trail = self.trail_of(w, game.seconds);
            let seed = (w.x.abs() % 503.0) as f32 + (w.y.abs() % 251.0) as f32;
            if w.dead < 0.0 {
                if soft && w.whole >= crash::SMOULDERS {
                    self.plume(trail, game, eye, game.seconds, false, 1.4, 0.24, 0.42, Color::rgb(132, 130, 128));
                } else if soft {
                    self.plume(trail, game, eye, game.seconds, false, 2.4, 0.40, 0.62, Color::rgb(34, 31, 29));
                }
            } else if w.dead < crash::BURNS {
                let much = ((w.dead as f32) * 0.7 + 0.3).min(1.0).min((crash::BURNS - w.dead) as f32 * 0.25 + 0.35);
                for k in 0..10usize {
                    // four on the bonnet, three out of the windows of each side
                    let at = if k < 4 {
                        bonnet + ahead * (0.14 * (k % 2) as f32 - 0.07) + side * (0.34 * (k / 2) as f32 - 0.17) + Vec3::new(0.0, -0.04, 0.0)
                    } else {
                        let way = if k % 2 == 0 { 1.0 } else { -1.0 };
                        middle + ahead * (0.26 * ((k - 4) / 2) as f32 - 0.36) + side * (way * 0.42) + Vec3::new(0.0, 0.4, 0.0)
                    };
                    if soft {
                        let high = 0.34 + 0.05 * ((k * 3) % 4) as f32;
                        self.puffs.push(Puff::flame_wind(at, 0.12, high * much, much, seed + k as f32 * 37.3, wx, wz));
                    } else {
                        self.flame(eye, at, t, k, 0.36 * much, 0.055 * much);
                    }
                }
                if soft {
                    self.plume(trail, game, eye, game.seconds, true, 4.4, 0.62, 0.62 * much, Color::rgb(28, 25, 23));
                    self.embers(eye, middle + Vec3::new(0.0, 0.55, 0.0), t, seed, 12, 0.55, 2.2 * much, wind);
                }
                n = if n < FIRE_LAMPS { self.glow(n, middle + Vec3::new(0.0, 0.9, 0.0), much * (0.6 + 0.07 * sin(t * 17.0)) * (0.25 + 0.75 * night)) } else { n };
            } else if soft {
                let left = 1.0 - ((w.dead - crash::BURNS) / SHELL_SMOKES) as f32;
                self.smoke(middle + Vec3::new(0.0, 0.45, 0.0), t * 0.7, seed, 8, 1.5, 0.22, 0.4 * left, Color::rgb(96, 92, 90), wind, 0.12 * left);
            }
        }
        self.trails.retain(|q| q.seen);
        n
    }

    // Smoke over a fire: `many` balls that climb `high` from `at` one after the other, grow and fade, drifting with `wind`.
    fn smoke(&mut self, at: Vec3, t: f32, seed: f32, many: usize, high: f32, wide: f32, thick: f32, col: Color, wind: (f32, f32), ember: f32) {
        for k in 0..many {
            let part = t * 0.42 + k as f32 / many as f32;
            let round = part.floor();
            let part = part - round;
            let own = seed + k as f32 * 17.0 + (round % 64.0) * 5.3;
            let lean = part * part * high * 0.55;
            let p = at + Vec3::new(wind.0 * lean + 0.32 * wide * sin(own + part * 1.4), part * high, wind.1 * lean + 0.32 * wide * cos(own * 1.7 + part * 1.1));
            let much = thick * (part * 5.0).min(1.0) * (1.0 - part);
            let hot = ember * (1.0 - part * 1.9).max(0.0);
            self.puffs.push(Puff::hot_smoke(p, wide * (0.55 + 1.0 * part), col, much, own, part, at.y - 10.0, hot));
        }
    }

    // Rising glowing ember streaks drifting with the wind above a fire.
    fn embers(&mut self, eye: Vec3, at: Vec3, t: f32, seed: f32, many: usize, spread: f32, high: f32, wind: (f32, f32)) {
        let to_fire = at - eye;
        let far_fire = to_fire.length_sq().sqrt();
        if far_fire > 90.0 {
            return;
        }
        for k in 0..many {
            let fk = k as f32;
            let rate = 0.45 + 0.28 * ((k * 7 % many.max(1)) as f32 / many.max(1) as f32);
            let phase = t * rate + seed * 0.13 + fk * 0.37;
            let round = phase.floor();
            let part = phase - round;
            if part > 0.88 {
                continue;
            }
            let own = seed + fk * 19.3 + (round % 64.0) * 7.1;
            let ang = own * 2.39996;
            let r = spread * (((k * 3 + 1) as f32 / (many.max(1) * 3) as f32)).sqrt();
            let pos = |p: f32| {
                let swirl = 0.16 * p;
                let lean = p * p * high * 0.55;
                at + Vec3::new(
                    cos(ang) * r + wind.0 * lean + swirl * sin(own + p * 8.5),
                    p * high * (1.2 - 0.2 * p),
                    sin(ang) * r + wind.1 * lean + swirl * cos(own * 1.3 + p * 7.3),
                )
            };
            let head = pos(part);
            let tail = pos((part - 0.022).max(0.0));
            let far = (head - eye).length_sq().sqrt();
            if far > 0.35 && far < 90.0 {
                let heat = (1.0 - part * part).max(0.0);
                let col = Color::rgb(255, (70.0 + 135.0 * heat * heat) as u8, (12.0 + 55.0 * heat * heat * heat) as u8);
                let half = (0.0022 + 0.0020 * heat).min(far * 0.0022).max(far * 0.0006);
                streak(&mut self.extra, head, tail, eye, half, col);
            }
        }
    }

    // One tongue of fire: three sparks that climb from `at` and shrink.
    fn flame(&mut self, eye: Vec3, at: Vec3, t: f32, k: usize, high: f32, half: f32) {
        for i in 0..3 {
            let part = (t * (1.5 + 0.13 * ((k % 5) as f32)) + k as f32 * 0.37 + i as f32 / 3.0) % 1.0;
            let p = at + Vec3::new(0.04 * sin(t * 7.0 + k as f32 * 1.7), part * high, 0.04 * cos(t * 6.0 + k as f32 * 2.3));
            let to = p - eye;
            let far = to.length_sq().sqrt().max(0.1);
            point(&mut self.extra, p, to * (1.0 / far), half * (1.0 - part * 0.8), Color::rgb(255, (112.0 - 70.0 * part) as u8, (34.0 - 14.0 * part) as u8));
        }
    }

    // The light of a fire as lamp `n` (6 and its strength: night_scene.glsl). Returns the next free lamp.
    fn glow(&mut self, n: usize, at: Vec3, much: f32) -> usize {
        let o = (DAY_HEAD + n) * 4;
        if n >= DAY_LAMPS || much <= 0.0 {
            return n;
        }
        self.block[o] = at.x;
        self.block[o + 1] = at.y;
        self.block[o + 2] = at.z;
        self.block[o + 3] = 6.0 + much;
        n + 1
    }

    // The light bar of a police car whose siren is on: red and blue by turns.
    fn flash(&mut self, game: &Game, eye: Vec3, night: f32, n: usize) {
        let s = match &game.survival {
            Some(s) => s,
            None => return,
        };
        let a = s.siren_yaw as f32;
        let (px, py, pz) = s.siren_at;
        let red = (s.seconds * 3.2) as u32 % 2 == 0;
        let side = if red { 0.11 } else { -0.11 };
        let at = Vec3::new(((px - game.ox) * 0.01) as f32 - sin(a) * side, (pz * 0.01) as f32 + BAR_UP, ((py - game.oy) * 0.01) as f32 + cos(a) * side);
        let to = at - eye;
        let far = to.length_sq().sqrt().max(0.1);
        let col = if red { Color::rgb(255, 40, 30) } else { Color::rgb(50, 90, 255) };
        point(&mut self.extra, at - to * (0.4 / far), to * (1.0 / far), 0.055, col);
        let o = (DAY_HEAD + n) * 4;
        if night > 0.1 && n < DAY_LAMPS {
            // it sweeps the street round the car at night
            self.block[o] = at.x;
            self.block[o + 1] = at.y + 0.3;
            self.block[o + 2] = at.z;
            self.block[o + 3] = if red { 2.0 } else { 4.0 } + 0.7 * night;
            self.block[35] = (n + 1) as f32;
        }
    }

    // The lamps of the loaded chunks: the nearest into the block, the far ones as points of light in `extra`, porch lanterns near by.
    // By day (on = 0) only the lanterns, which are there whenever a time is set, so that none appears at dusk.
    fn lamps(&mut self, game: &Game, eye: Vec3, forward: Vec3, on: f32) -> usize {
        self.street.list.clear();
        self.porch.list.clear();
        // the nearest to a point a little ahead, on the ground plan: from the air too the lamps one looks at light their street
        let fx = eye.x + forward.x * 14.0;
        let fz = eye.z + forward.z * 14.0;
        let rad = game.world.radius;
        for dy in -rad..(rad + 1) {
            for dx in -rad..(rad + 1) {
                let i = match game.world.get(game.ccx + dx, game.ccy + dy) {
                    Some(i) => i,
                    None => continue,
                };
                let chunk = &game.world.slots[i];
                for n in 0..chunk.lamps.len() {
                    let l = chunk.lamps[n];
                    let at = Vec3::new(((l[0] - game.ox) * 0.01) as f32, (l[2] * 0.01) as f32, ((l[1] - game.oy) * 0.01) as f32);
                    let porch = l[3] == LAMP_PORCH;
                    let d2 = (at.x - fx) * (at.x - fx) + (at.z - fz) * (at.z - fz);
                    let to = at - eye;
                    let z = to.dot(forward);
                    // only a lamp whose light can reach into the view: a cone wide enough for any window, round by the lamp's reach
                    let reach = if porch { PORCH_LIGHT } else { STREET_LIGHT };
                    let wide = z.max(0.0) * CONE + reach * 2.0;
                    if on <= 0.0 || z < -reach || to.length_sq() - z * z > wide * wide {
                        // nothing to light with
                    } else if porch {
                        if d2 < PORCH_REACH * PORCH_REACH {
                            self.porch.add(d2, at);
                        }
                    } else if d2 < STREET_REACH * STREET_REACH {
                        self.street.add(d2, at);
                    }
                    if z <= 0.0 {
                        continue;
                    }
                    let far = to.length_sq().sqrt();
                    if porch && far < FIXTURE {
                        lantern(&mut self.extra, at);
                    }
                    let grown = smooth(GLOW_FROM, GLOW_FULL, far) * on;
                    if grown > 0.0 {
                        // about a pixel and a half across at any distance, so that a town far off still twinkles
                        let half = far * if porch { 0.0011 } else { 0.0021 } * grown;
                        point(&mut self.extra, at - to * (0.25 / far), to * (1.0 / far), half, Color::rgb(255, 233, 176));
                    }
                }
            }
        }
        if on <= 0.0 {
            return 0;
        }
        let next = self.street.write(&mut self.block, 0, STREET_REACH, 1.0, on);
        self.porch.write(&mut self.block, next, PORCH_REACH, -1.0, on)
    }

    // After the scenery: the points of light and the lanterns.
    pub fn draw(&mut self, gpu: &mut Gpu) {
        if self.on && self.beacon.triangle_count() > 0 {
            self.verts.clear();
            push_batch(&self.beacon, &mut self.verts);
            gpu.draw_beacon(&self.verts, 255);
            self.verts.clear();
            push_batch(&self.halo, &mut self.verts);
            gpu.draw_beacon(&self.verts, (46.0 * self.lit) as u8);
        }
        // (with no hour's light there is nothing in `extra` but a fire's)
        if self.extra.triangle_count() == 0 {
            return;
        }
        self.verts.clear();
        push_batch(&self.extra, &mut self.verts);
        gpu.draw_dynamic(&self.verts);
    }
}

// Organic multi-frequency flicker for fires and glowing embers.
fn fire_flicker(t: f32, seed: f32, calm: bool) -> f32 {
    let amp = if calm { 0.3 } else { 1.0 };
    let v = 0.09 * sin(t * 11.3 + seed) + 0.06 * sin(t * 23.7 + seed * 1.7) + 0.04 * sin(t * 39.1 + seed * 2.3);
    (0.92 + amp * v).max(0.6).min(1.2)
}

// Horizontal wind direction and strength (0..1) in renderer space (x, z).
fn wind_xz(game: &Game) -> (f32, f32) {
    if let Some(s) = &game.skies {
        let a = s.wind.dir as f32;
        let k = (0.08 + 0.85 * s.blow as f32).min(1.0);
        return (cos(a) * k, sin(a) * k);
    }
    if let Some(s) = &game.survival {
        let wx = (s.wind[0] / worldlib::survive_rounds::WIND_FULL) as f32;
        let wz = (s.wind[1] / worldlib::survive_rounds::WIND_FULL) as f32;
        let len = (wx * wx + wz * wz).sqrt();
        if len > 1.0 {
            return (wx / len, wz / len);
        }
        return (wx, wz);
    }
    (0.15, 0.08)
}

// A small diamond facing the eye (`look` is from the eye to it).
pub(crate) fn point(b: &mut Batch, at: Vec3, look: Vec3, half: f32, col: Color) {
    let side = look.cross(Vec3::new(0.0, 1.0, 0.0));
    let side = if side.length_sq() > 1.0e-6 { side.normalized() } else { Vec3::new(1.0, 0.0, 0.0) };
    let up = side.cross(look);
    b.mat = MAT_LAMP | MAT_LIT;
    quad_pts(b, at - side * half, at - up * half, at + side * half, at + up * half, at + look, col);
    // and a second one across it, so that it is nearly round
    let (s, u) = (side * (half * 0.707), up * (half * 0.707));
    quad_pts(b, at - s - u, at + s - u, at + s + u, at - s + u, at + look, col);
}

// A camera-facing tapered streak from `tail` (narrow) to `head` (wide), for fast glowing embers and sparks.
pub(crate) fn streak(b: &mut Batch, head: Vec3, tail: Vec3, eye: Vec3, half: f32, col: Color) {
    let to = head - eye;
    let side = (head - tail).cross(to);
    if side.length_sq() < 1.0e-12 {
        let far = to.length_sq().sqrt().max(0.1);
        point(b, head, to * (1.0 / far), half, col);
        return;
    }
    let side = side.normalized() * half;
    b.mat = MAT_LAMP | MAT_LIT;
    quad_pts(b, tail - side * 0.25, head - side, head + side, tail + side * 0.25, head + to, col);
}

// A porch lantern: a pane of glass with a dark cap, about 12 cm across.
fn lantern(b: &mut Batch, at: Vec3) {
    cuboid(b, at, 0.022, -0.04, 0.035, MAT_LAMP | MAT_LIT, Color::rgb(255, 233, 176));
    cuboid(b, at, 0.032, 0.035, 0.055, MAT_ENAMEL, Color::rgb(52, 55, 60));
    b.mat = MAT_PLAIN;
}

fn cuboid(b: &mut Batch, at: Vec3, half: f32, low: f32, high: f32, mat: u8, col: Color) {
    b.mat = mat;
    let p = |x: f32, y: f32, z: f32| at + Vec3::new(x * half, y, z * half);
    let inside = at + Vec3::new(0.0, (low + high) * 0.5, 0.0);
    let corners = [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    for i in 0..4 {
        let a = corners[i];
        let c = corners[(i + 1) % 4];
        quad_pts(b, p(a.0, low, a.1), p(c.0, low, c.1), p(c.0, high, c.1), p(a.0, high, a.1), inside, col);
    }
    quad_pts(b, p(-1.0, high, -1.0), p(1.0, high, -1.0), p(1.0, high, 1.0), p(-1.0, high, 1.0), inside, col);
    quad_pts(b, p(-1.0, low, -1.0), p(1.0, low, -1.0), p(1.0, low, 1.0), p(-1.0, low, 1.0), inside, col);
}
