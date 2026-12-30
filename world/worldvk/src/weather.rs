// weather - what the weather of the game (worldlib's skies.rs) looks like: FANG_WEATHER=auto (the seed's own spells) or clear, mist, windy, rain, storm,
// snow, blizzard (held); the console's `weather WORD`. Needs the richer look (FANG_VK_LOOK=1) and brings a time of day with it. Without it nothing here
// does anything. FANG_REDUCE_FLASHES=1: lightning is one slow weak glow instead of a flicker.
//
// Two things leave this file. `Air`: what the weather does to the light of the hour (daylight.rs sends it on to every shader of the look, see
// fangvk's weather.glsl) and to the clouds. And the rain and snow in the air: streaks and flakes in two boxes round the camera, a small dense one and a
// wide one. Each has a place of its own in the box, which repeats through the world and falls with the wind. None is drawn under a roof.
// The rain and snow in the air: streaks and flakes in two boxes round the camera, a small dense one and a wide one. Each has a place of its own
// in the box, which repeats through the world and falls with the wind in TRUE world space (not glued to the camera). Streaks show the true
// relative velocity past the lens, and the wrap box leads forward along camera motion so fast driving/flying stays seamless. None is drawn under a roof.
// Adapted in part from dxu/wobble-fx (d5b1d66, MIT), modified: flake size distribution, tumbling glints, exposure-conserving streak thinning.

use fang::color::Color;
use fang::math::{cos, exp2, sin, Vec3};
use fang::rng::Rng;
use fangvk::gpu::Gpu;
use flightlib::model::CameraKind;
use fangvk::mesh::Vertex;
use worldgen::hash::hash2;
use worldgen::weather as rules;
use worldlib::game::Game;
use worldlib::obstacle::{Obstacle, KIND_BOX};
use worldlib::roofcut;
use worldlib::roofs::Shape;
use worldlib::sites;
use worldlib::skies::Skies;

use crate::daylight::Row;

const RAINDROP: i8 = 94; // the materials of weather_scene.glsl
const SNOWFLAKE: i8 = 95;

// The boxes: half their width and half their height, renderer units (3 m).
const NEAR: [f32; 2] = [3.6, 2.6];
const WIDE: [f32; 2] = [16.0, 9.0];
const DROPS: [usize; 2] = [900, 3200]; // at full rain, in each; the gaps between the sheets take about a quarter of them
const STORM_MORE: f32 = 0.6; // so many more of them in a full storm
const FLAKES: [usize; 2] = [1000, 3200]; // at full snow
const BLIZZARD_MORE: f32 = 0.7;
const MOST: usize = 5500; // in a box
const RAIN_FALLS: f32 = 3.0; // units a second (9 m/s)
const SNOW_FALLS: f32 = 0.42;
const SETTLE: f32 = 0.045; // seconds in which half of a change of the camera's speed is felt
const GUSTS_GO: f64 = 4.0; // units a second that sheets of rain, and the gusts in the plants, move at full wind
const SHUTTER_RAIN: f32 = 0.048; // seconds of relative motion that a rain streak shows
const SHUTTER_SNOW: f32 = 0.032; // seconds of relative motion that a moving flake shows
const LONGEST_RAIN: f32 = 1.65; // units
const LONGEST_SNOW: f32 = 0.95; // units
const ASIDE: f32 = 0.8; // more than half the longest streak reaches back into the picture
const CLEAR: f32 = 0.03; // of the sky has clouds, set clear by hand
const WINDY: f32 = 0.24;
const FAIR: f32 = 0.15; // on a fair day, on average, and so much more or less
const FAIR_MORE: f32 = 0.08;
const FAIR_SECONDS: f64 = 1500.0; // from one such change to the next
const OVER_CLOUDS: [f32; 2] = [215.0, 300.0]; // the air is empty above this height, units
const CLOUD_TOPS: [f32; 2] = [270.0, 400.0]; // and here one comes out of the clouds of bad weather into the sun
const MIST: f32 = 0.034; // how dense the mist of a still night is at its thickest, by unit of way: half is hidden 60 m away
const MIST_DEEP: f32 = 5.0; // and how deep it lies, units: about a house and a half
const MIST_GOES: f64 = 0.15; // units a second that its banks drift
const MIST_ROUND: f64 = 60.0; // it lies on the lowest ground this far round the camera, units, so that hills stand out of it
const EAVES: f64 = 30.0; // how far a roof keeps the rain off beyond its walls, game units
const LENS: f32 = 0.55; // nor nearer than this to any camera
const CABIN: f32 = 0.9; // nothing falls nearer than this to a camera in a cockpit, units

const BOLT_MS: f64 = 180.0;
const BOLT_FAR: f64 = 8.0; // a bolt is drawn so many times farther off than the rules put it: they strike within 180 m, which is on one's head here
const BOLT_TOP: f32 = 235.0; // the base of the clouds
const BOLT_STEPS: usize = 18;

// What the weather does to the light and the air of this frame.
#[derive(Clone, Copy)]
pub struct Air {
    pub closed: f32, // how far the sky is closed, 0 to 1
    grey: f32,       // the same for the light where the camera is: above the clouds the sun shines
    rain: f32,
    snow: f32,
    storm: f32,
    blizzard: f32,
    dim: f32, // the share of the light that is gone
    pub wet: f32,
    pub cover: f32,
    pub depth: f32,
    pub car_snow: f32,
    pub wind_xz: [f32; 2],
    flash: f32,
    pub mist: [f32; 4], // night.glsl's mist
    mist_south: f32,    // and the last of its numbers
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).max(0.0).min(1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lum(c: &[f32]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

impl Air {
    fn new(s: &Skies, gentle: bool, height: f32) -> Air {
        let under = 1.0 - smooth(CLOUD_TOPS[0], CLOUD_TOPS[1], height);
        let blizzard = rules::blizzard_amount(s.snow, s.wind.strength) as f32;
        let (rain, snow, storm) = (s.rain as f32, s.snow as f32, s.storm as f32);
        let closed = (0.94 * rain).max(0.90 * snow).max(storm);
        let depth = ((s.cover as f32) * (0.85 + 0.25 * blizzard)).min(1.0);
        let a = s.wind.dir as f32;
        let blow = s.blow as f32;
        Air {
            closed: closed,
            grey: closed * under,
            rain: rain,
            snow: snow,
            storm: storm,
            blizzard: blizzard,
            dim: (rules::storm_dim(s.rain, s.storm) as f32).max(0.10 * snow + 0.12 * blizzard),
            wet: s.wet as f32,
            cover: s.cover as f32,
            depth: depth,
            car_snow: s.cover as f32,
            wind_xz: [cos(a) * blow, sin(a) * blow],
            flash: s.flash(gentle).0 as f32,
            mist: [0.0, MIST_DEEP, 0.0, 0.0],
            mist_south: 0.0,
        }
    }

    pub fn snow_fx(&self) -> [f32; 4] {
        [self.wind_xz[0], self.wind_xz[1], self.depth, self.car_snow]
    }

    // Changes the row of the hour (daylight.rs KEYS); `high` is the sine of the height of the light that casts the shadows.
    pub fn tint(&self, k: &mut Row, high: f32) {
        let g = self.grey;
        if g > 0.0 {
            // a closed sky spreads the light: the sun's own goes, and what the ground gets from all of the sky is what it had less `dim`
            let whole = lum(&k[1..4]) * high.max(0.12) + lum(&k[14..17]);
            let bright = lum(&k[8..11]); // of the horizon
            let grey = [0.93f32, 1.0, 1.10];
            let slate = [0.80f32, 1.0, 1.30];
            for c in 0..3 {
                let hue = mix(grey[c], slate[c], self.storm);
                let up = whole * (1.0 - self.dim) * hue;
                k[1 + c] *= 1.0 - 0.94 * g;
                k[14 + c] = mix(k[14 + c], up, g);
                k[17 + c] = mix(k[17 + c], up * 0.62, g);
                k[20 + c] = mix(k[20 + c], up * 0.30, g);
                let low = bright * mix(mix(0.80, 0.40, self.storm), 1.0, self.snow) * hue;
                k[8 + c] = mix(k[8 + c], low, g);
                k[5 + c] = mix(k[5 + c], low * mix(mix(0.62, 0.45, self.storm), 0.90, self.snow), g);
                k[11 + c] *= 1.0 - g;
            }
            k[4] *= 1.0 - 0.9 * g;
            k[25] *= 1.0 - g;
            // it gets dark enough for the lamps, and for a light in some windows
            let dark = smooth(0.45, 0.9, self.storm) * g;
            k[26] = k[26].max(0.75 * dark);
            k[27] = k[27].max(0.45 * dark);
        }
        if self.cover > 0.0 {
            // white ground lights things from below
            for c in 0..3 {
                k[20 + c] = mix(k[20 + c], 0.55 * k[14 + c] + 0.10 * k[1 + c], self.cover);
            }
        }
        if self.flash > 0.0 {
            let much = self.flash * 0.62 / k[23].max(0.1);
            let cold = [0.78f32, 0.88, 1.12];
            for c in 0..3 {
                k[14 + c] += much * cold[c];
                k[17 + c] += 0.7 * much * cold[c];
                k[20 + c] += 0.2 * much * cold[c];
                k[8 + c] += 0.55 * much * cold[c];
                k[5 + c] += 0.75 * much * cold[c];
            }
        }
    }

    // The two vectors of night.glsl's block; `eye` is the camera's height.
    pub fn block(&self, eye: f32) -> [f32; 8] {
        // how thick the air is at the ground, by unit of way, and how high it reaches
        let mut thick = 0.0024 * self.rain + 0.0030 * self.storm + 0.0030 * self.snow + 0.0150 * self.blizzard;
        if thick < 1.0e-6 {
            thick = 0.0;
        }
        let reach = mix(200.0, 90.0, self.blizzard);
        [self.wet, self.cover, self.rain, self.closed, thick, 1.0 / reach, eye, self.mist_south]
    }

    pub fn disc(&self) -> f32 {
        1.0 - self.grey
    }
}

// How much mist there is, 0 to 1. Not a spell of the rules, which are a port and know none: a night has it or not, by the seed and its number, and a
// wet day brings some; it gathers after dusk, is thickest before dawn and gone by half past nine. Wind and rain drive it away.
fn mist_of(s: &Skies, seed: u32, when: (f32, f32)) -> f32 {
    if s.misty {
        return 1.0;
    }
    if s.held == Some(rules::CLEAR) {
        return 0.0;
    }
    let (h, days) = when;
    let night = if h >= 12.0 { days as i32 + 1 } else { days as i32 };
    let much = smooth(0.45, 0.95, hash2(seed as i32, night, 7741) as f32).max(0.6 * s.wet as f32);
    let hour = if h >= 12.0 { 0.6 * smooth(19.5, 23.5, h) } else { (0.6 + 0.4 * smooth(0.0, 5.0, h)) * (1.0 - smooth(7.0, 9.5, h)) };
    much * hour * (1.0 - smooth(0.30, 0.60, s.wind.strength as f32)) * (1.0 - 0.8 * s.rain.max(s.snow) as f32)
}

// The lowest ground or water round the camera, renderer units.
fn low_ground(game: &Game) -> f32 {
    let x = game.cam_pos.x as f64 * 100.0 + game.ox;
    let y = game.cam_pos.z as f64 * 100.0 + game.oy;
    let mut low = 1.0e9f64;
    for i in 0..9 {
        let gx = x + ((i % 3) as f64 - 1.0) * MIST_ROUND * 100.0;
        let gy = y + ((i / 3) as f64 - 1.0) * MIST_ROUND * 100.0;
        if game.world.get((gx / 1000.0).floor() as i32, (gy / 1000.0).floor() as i32).is_some() {
            low = low.min(game.world.surface(gx, gy).max(game.world.water(gx, gy)));
        }
    }
    if low > 1.0e8 { 0.0 } else { (low * 0.01) as f32 }
}

pub struct Weather {
    gentle: bool,
    base: Vec<[f32; 4]>, // of every drop: its place in the box (0 to 1) and a number of its own
    gone: [f64; 3],      // how far the rain has come since the start, renderer units: with the wind and down
    drift: [f64; 3],     // the same for snow
    eye: [f64; 3],       // the camera at the last frame, world, renderer units
    moves: Vec3,         // its speed, units a second, eased
    blown: [f64; 2],     // how far the wind has come since the start, renderer units, east and south
    mist: f32,    // how much of it there is now, 0 to 1, eased
    mist_at: f32, // and the height it lies at
    verts: Vec<Vertex>,
    roofs: Vec<Obstacle>,
    near: Vec<Obstacle>,
    leaks: Vec<Leak>,
    pub cloud_pace: f64, // how much faster than on a fair day the clouds go
    pub brought: bool,   // the time of day is on for the weather's sake alone
    pub closed: f32,     // how far they close the sky
    pub fair: f32,       // how much of the sky has clouds when they do not
    clock: f64,          // seconds, for the days that come and go
    pub force: f32,      // how hard the wind blows, 0 to 1 (Gpu::look_sea)
    pub car_snow: f32,   // snow remaining on the driven car, 0 to 1
    pub car_shedding: f32, // how fast the driven car is shedding snow right now
    was_driving: bool,
}

const SHEETS: f64 = 640.0; // units: the sheets repeat, a whole number of waves of each of the two below

// How thick the rain is at a place among the sheets, as the share of the drops that fall there.
fn sheet(x: f32, z: f32) -> f32 {
    let k = 6.2831853 / SHEETS as f32;
    let a = sin(k * (21.0 * x + 13.0 * z));
    let b = sin(k * (-17.0 * x + 32.0 * z) + 0.8 * a);
    0.74 + 0.30 * a + 0.22 * b
}

fn part(x: f64) -> f32 {
    (x - x.floor()) as f32
}

// A hole in the roof of one of the buildings near by (roofs.rs): rain and snow come through it into the storey under the roof, and no farther.
struct Leak {
    lot: (f64, f64),
    shapes: Vec<Shape>,
    floor: f64,
}

// Is a point (game units) under the roof of one of these buildings?
fn sheltered(roofs: &Vec<Obstacle>, leaks: &Vec<Leak>, x: f64, y: f64, z: f64) -> bool {
    for i in 0..roofs.len() {
        let o = &roofs[i];
        let dx = x - o.x;
        let dy = y - o.y;
        let u = dx * o.ux + dy * o.uy;
        let v = -dx * o.uy + dy * o.ux;
        if u.abs() < o.hu + EAVES && v.abs() < o.hv + EAVES && z < o.top + 0.5 * o.rise {
            if o.house && !leaks.is_empty() {
                // in the house's own frame (housewalk::to_local)
                let (dx, dy) = (x - o.lot_x, y - o.lot_y);
                let (a, f) = (dx * o.ux + dy * o.uy, dx * o.uy - dy * o.ux);
                if leaks.iter().any(|l| l.lot == (o.lot_x, o.lot_y) && z > l.floor && l.shapes.iter().any(|s| s.covers(a, f))) {
                    continue;
                }
            }
            return true;
        }
    }
    false
}

// A quad from a to b, `half` wide to each side, facing the eye at the origin of `to`.
fn streak(out: &mut Vec<Vertex>, a: Vec3, b: Vec3, side: Vec3, mat: i8, down: bool) {
    streak_c(out, a, b, side, mat, down, 255);
}

fn streak_c(out: &mut Vec<Vertex>, a: Vec3, b: Vec3, side: Vec3, mat: i8, down: bool, bright: u8) {
    let n = Vec3::new(0.0, if down { -1.0 } else { 1.0 }, 0.0);
    let c = Color::rgb(bright, bright, bright);
    let corners = [a - side, b - side, b + side, a - side, b + side, a + side];
    for i in 0..6 {
        let mut v = Vertex::new(corners[i], n, c);
        v.normal[3] = mat;
        out.push(v);
    }
}

pub const AUTO: &str = "auto";

// FANG_WEATHER to the game; without it the world's own weather, but for a plain check and for a tape from before that (it would play differently).
pub fn from_env(game: &mut Game, look: bool) {
    if let Some(v) = crate::settings::weather() {
        if v == AUTO {
            if look {
                game.begin_weather();
            }
            return;
        }
        if v == "off" || v == "0" {
            return;
        }
        if !look {
            eprintln!("worldvk: FANG_WEATHER needs the richer look (FANG_VK_LOOK=1)");
            return;
        }
        game.skies = Skies::start(&game.world.seed, &v);
        if game.skies.is_none() {
            eprintln!("worldvk: ignoring FANG_WEATHER={} (want auto, off, clear, mist, windy, rain, storm, snow or blizzard)", v);
        }
    }
}

// The console's `weather WORD`: what to say about it.
pub fn command(game: &mut Game, word: &str) -> String {
    if game.led.is_some() && !word.is_empty() {
        return "the weather of a shared world is everybody's".to_string();
    }
    if word == "off" {
        game.skies = None;
    } else if !word.is_empty() {
        let mut s = match game.skies.take() {
            Some(s) => s,
            None => Skies::new(&game.world.seed),
        };
        let known = s.set(word);
        game.skies = Some(s);
        if !known {
            return "weather auto | clear | mist | windy | rain | storm | snow | blizzard | off".to_string();
        }
    }
    match &game.skies {
        Some(s) if s.misty => "mist until you say otherwise".to_string(),
        Some(s) => match s.held {
            Some(k) => format!("{} until you say otherwise", rules::WORDS[k as usize]),
            None => format!("the world's own weather, now {}", s.word()),
        },
        None => "no weather".to_string(),
    }
}

// The end of a flake: a triangle that turns the way streak()'s do.
fn cap_c(out: &mut Vec<Vertex>, a: Vec3, b: Vec3, c: Vec3, bright: u8) {
    let corners = [a, b, c];
    let col = Color::rgb(bright, bright, bright);
    for i in 0..3 {
        let mut v = Vertex::new(corners[i], Vec3::new(0.0, 1.0, 0.0), col);
        v.normal[3] = SNOWFLAKE;
        out.push(v);
    }
}

impl Weather {
    pub fn new() -> Weather {
        let gentle = match std::env::var("FANG_REDUCE_FLASHES") {
            Ok(v) => v.trim() == "1",
            Err(_) => false,
        };
        let mut rng = Rng::new(2026);
        let mut base = Vec::with_capacity(MOST);
        for _i in 0..MOST {
            base.push([rng.next_f32(), rng.next_f32(), rng.next_f32(), rng.next_f32()]);
        }
        Weather {
            gentle: gentle,
            base: base,
            gone: [0.0; 3],
            drift: [0.0; 3],
            eye: [0.0; 3],
            moves: Vec3::ZERO,
            blown: [0.0; 2],
            verts: Vec::new(),
            roofs: Vec::new(),
            near: Vec::new(),
            leaks: Vec::new(),
            cloud_pace: 1.0,
            brought: false,
            closed: 0.0,
            fair: FAIR,
            clock: 0.0,
            force: 0.0,
            mist: 0.0,
            mist_at: 0.0,
            car_snow: 0.0,
            car_shedding: 0.0,
            was_driving: false,
        }
    }

    // How much of the sky has clouds while it is fair: next to nothing with `weather clear`, many in a wind, and else now fewer and now more.
    fn fair_cover(&self, game: &Game) -> f32 {
        if let Some(s) = &game.skies {
            if s.held == Some(rules::CLEAR) {
                return CLEAR;
            }
            if s.now.spell == rules::WINDY {
                return WINDY;
            }
        }
        let a = (self.clock / FAIR_SECONDS * 6.283185307179586) as f32;
        FAIR + FAIR_MORE * (0.65 * sin(a) + 0.35 * sin(2.7 * a))
    }

    // Once a frame after the game's update: what is in the air moves on. Returns what the light needs, None without weather.
    // `when`: the hour and the midnights gone by.
    pub fn update(&mut self, game: &Game, dt: f32, when: (f32, f32)) -> Option<Air> {
        self.clock += dt as f64;
        let to = self.fair_cover(game);
        // a change of the weather by hand takes some seconds, and the first frame has it at once
        let ease = if self.clock <= dt as f64 { 1.0 } else { 1.0 - exp2(-dt / 3.0) };
        self.fair += (to - self.fair) * ease;
        let s = match &game.skies {
            Some(s) => s,
            None => {
                self.cloud_pace = 1.0;
                self.closed = 0.0;
                self.force = 0.0;
                return None;
            }
        };
        let mut air = Air::new(s, self.gentle, game.cam_pos.y);
        let ease = if self.clock <= dt as f64 { 1.0 } else { 1.0 - exp2(-dt / 4.0) };
        self.mist += (mist_of(s, game.world.seed.sh, when) - self.mist) * ease;
        if self.mist > 0.002 {
            let low = low_ground(game);
            let far = (low - self.mist_at).abs() > 120.0; // somewhere else at once
            self.mist_at += (low - self.mist_at) * (if far { 1.0 } else { ease });
            // the banks go with the wind, very slowly; in the period of the shaders' noise
            let go = self.clock * MIST_GOES;
            let east = (game.ox * 0.01 + game.cam_pos.x as f64 - go) % 4096.0;
            let south = (game.oy * 0.01 + game.cam_pos.z as f64 - 0.4 * go) % 4096.0;
            air.mist = [MIST * self.mist, MIST_DEEP, self.mist_at, east as f32];
            air.mist_south = south as f32;
        }
        let driven = game.cars.as_ref().and_then(|c| c.driven);
        let driving = driven.is_some();
        if driving {
            if !self.was_driving {
                self.car_snow = s.cover as f32;
            }
            let d = driven.unwrap();
            let speed_mps = (d.state.speed.abs() / 33.333) as f32;
            let shed = ((speed_mps - 1.5).max(0.0) * 0.065 * dt).min(self.car_snow);
            self.car_snow = (self.car_snow - shed).max(0.0);
            if speed_mps < 2.0 {
                self.car_snow = (self.car_snow + s.snow as f32 * 0.015 * dt).min(s.cover as f32);
            }
            self.car_shedding = if dt > 1.0e-4 { shed / dt } else { 0.0 };
        } else {
            self.car_snow = s.cover as f32;
            self.car_shedding = 0.0;
        }
        self.was_driving = driving;
        air.car_snow = self.car_snow;
        let step = dt as f64;
        let (rain, snow) = falls(s, &air);
        let eye = [game.ox * 0.01 + game.cam_pos.x as f64, game.cam_pos.y as f64, game.oy * 0.01 + game.cam_pos.z as f64];
        let mut d = Vec3::new((eye[0] - self.eye[0]) as f32, (eye[1] - self.eye[1]) as f32, (eye[2] - self.eye[2]) as f32);
        // a camera that jumps does not fly (allow high-speed flight up to 260 ru/s = 780 m/s)
        if dt <= 1.0e-4 || d.length() >= 260.0 * dt {
            d = Vec3::ZERO;
        }
        if dt > 1.0e-4 {
            self.moves = self.moves + (d * (1.0 / dt) - self.moves) * (1.0 - exp2(-dt / SETTLE));
        }
        // True world-space advection: particles fall through the world regardless of camera motion.
        let rain_step = rain * dt;
        let snow_step = snow * dt;
        self.gone[0] += rain_step.x as f64;
        self.gone[1] += rain_step.y as f64;
        self.gone[2] += rain_step.z as f64;
        self.drift[0] += snow_step.x as f64;
        self.drift[1] += snow_step.y as f64;
        self.drift[2] += snow_step.z as f64;
        let a = s.wind.dir as f32;
        self.blown[0] += cos(a) as f64 * s.blow * GUSTS_GO * step;
        self.blown[1] += sin(a) as f64 * s.blow * GUSTS_GO * step;
        self.eye = eye;
        self.cloud_pace = 1.0 + 3.0 * (s.wind.strength - 0.3).max(0.0);
        self.closed = air.closed;
        self.force = s.wind.strength as f32;
        Some(air)
    }

    // The wind for what grows, as Gpu::look_wind wants it.
    pub fn wind(&self, game: &Game) -> Option<([f32; 2], [f64; 2])> {
        let s = match &game.skies {
            Some(s) => s,
            None => return None,
        };
        let a = s.wind.dir as f32;
        let blow = s.blow as f32;
        Some(([cos(a) * blow, sin(a) * blow], [game.ox * 0.01 - self.blown[0], game.oy * 0.01 - self.blown[1]]))
    }

    // After everything opaque and the clouds: the rain, the snow and a bolt.
    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game) {
        let closed = match &game.flight {
            Some(f) => f.aboard && f.cam_kind == CameraKind::Cockpit,
            None => false,
        };
        let s = match &game.skies {
            Some(s) if gpu.look_on() => s,
            _ => return,
        };
        let mut air = Air::new(s, self.gentle, game.cam_pos.y);
        air.car_snow = self.car_snow;
        self.bolt(gpu, game, s);
        let open = 1.0 - smooth(OVER_CLOUDS[0], OVER_CLOUDS[1], game.cam_pos.y);
        if open <= 0.0 || (air.rain <= 0.0 && air.snow <= 0.0) {
            return;
        }
        // the roofs near by
        let ex = self.eye[0] * 100.0;
        let ey = self.eye[2] * 100.0;
        game.world.obstacles_near(ex, ey, WIDE[0] as f64 * 142.0 + EAVES, &mut self.near);
        self.roofs.clear();
        for i in 0..self.near.len() {
            if self.near[i].kind == KIND_BOX {
                self.roofs.push(self.near[i]);
            }
        }
        self.leaks.clear();
        if !game.world.doors.roofs.is_empty() {
            for o in self.roofs.iter().filter(|o| o.house) {
                for h in game.world.doors.roofs.iter().filter(|h| h.lot_x == o.lot_x && h.lot_y == o.lot_y) {
                    self.leaks.push(Leak { lot: (o.lot_x, o.lot_y), shapes: h.shapes(roofcut::CEIL), floor: o.top - sites::storey(o.civic) });
                }
            }
        }
        let (rain, snow) = falls(s, &air);
        for b in 0..2 {
            let more = 1.0 + STORM_MORE * air.storm;
            let n = ((DROPS[b] as f32) * more * air.rain * open) as usize;
            self.fill(game, b, n, RAINDROP, rain, closed);
            gpu.draw_dynamic_blend(&self.verts, if b == 0 { 62 } else { 78 });
            let more = 1.0 + BLIZZARD_MORE * air.blizzard;
            let n = ((FLAKES[b] as f32) * more * air.snow * open) as usize;
            self.fill(game, b, n, SNOWFLAKE, snow, closed);
            gpu.draw_dynamic_blend(&self.verts, 225);
        }
    }

    // The first n drops of box b as quads.
    fn fill(&mut self, game: &Game, b: usize, n: usize, mat: i8, falls: Vec3, closed: bool) {
        self.verts.clear();
        let half = if b == 0 { NEAR } else { WIDE };
        let snow = mat == SNOWFLAKE;
        let gone = if snow { &self.drift } else { &self.gone };
        let size = [2.0 * half[0] as f64, 2.0 * half[1] as f64, 2.0 * half[0] as f64];
        // Shift wrap center forward along camera velocity so fast vehicles/aircraft enter new particles far ahead.
        let speed = self.moves.length();
        let lead = if speed > 0.5 {
            self.moves * ((speed * 0.16).min(0.38 * half[0]) / speed)
        } else {
            Vec3::ZERO
        };
        let box_eye = [self.eye[0] + lead.x as f64, self.eye[1] + lead.y as f64, self.eye[2] + lead.z as f64];
        // where the box's own corner is in its period
        let mut at = [0.0f32; 3];
        for i in 0..3 {
            at[i] = part((gone[i] - box_eye[i]) / size[i] + 0.5 + 0.37 * b as f64);
        }
        let cam = game.cam_pos;
        let ahead = game.cam_orient.rotate(Vec3::new(0.0, 0.0, -1.0));
        // True relative velocity of each drop/flake as seen by the moving camera.
        let rel_vel = falls - self.moves;
        let mut way = if snow { rel_vel * SHUTTER_SNOW } else { rel_vel * SHUTTER_RAIN };
        let long = way.length();
        let max_len = if snow { LONGEST_SNOW } else { LONGEST_RAIN };
        if long > max_len {
            way = way * (max_len / long);
        }
        // the camera's place over the sheets of rain, which repeat every SHEETS
        let mut over = [0.0f32; 2];
        for i in 0..2 {
            over[i] = part((self.eye[2 * i] - self.blown[i]) / SHEETS) * SHEETS as f32;
        }
        let clock = game.seconds - (game.seconds / 6283.185307179586).floor() * 6283.185307179586;
        for i in 0..n.min(self.base.len()) {
            let p = self.base[i];
            let fx = p[0] + at[0];
            let fy = p[1] + at[1];
            let fz = p[2] + at[2];
            let mut rel = Vec3::new((fx - fx.floor() - 0.5) * size[0] as f32, (fy - fy.floor() - 0.5) * size[1] as f32, (fz - fz.floor() - 0.5) * size[2] as f32) + lead;
            // behind the camera, or too far aside for a screen of any shape: more than half of them
            if rel.dot(ahead) + ASIDE < 0.5 * rel.length() {
                continue;
            }
            if snow {
                // a flake does not fall straight; whole turns of the clock's period, so that nothing jumps
                let t = clock as f32 * (1.0 + (p[3] * 3.0).floor()) + p[3] * 40.0;
                rel = rel + Vec3::new(sin(t), 0.4 * sin(t * 2.0 + 1.0), cos(t)) * 0.06;
            }
            let d = rel.length();
            // they thin out towards the edge of the box, so that none comes or goes at once; the wide box leaves the middle to the small one
            let rel_box = rel - lead;
            let mut edge = 1.0 - smooth(0.75, 1.0, (rel_box.x.abs().max(rel_box.z.abs()) / half[0]).max(rel_box.y.abs() / half[1]));
            if !snow {
                let q = p[3] * 61.0;
                edge *= ((sheet(over[0] + rel.x, over[1] + rel.z) - q + q.floor()) * 6.0).max(0.0).min(1.0);
            }
            let lens_pad = (speed * 0.03).min(0.45);
            let from = if closed { CABIN } else if b == 0 { LENS + lens_pad } else { NEAR[0] * 0.6 };
            if edge <= 0.02 || d < from {
                continue;
            }
            let x = (game.ox * 0.01 + (cam.x + rel.x) as f64) * 100.0;
            let y = (game.oy * 0.01 + (cam.z + rel.z) as f64) * 100.0;
            let z = ((cam.y + rel.y) as f64) * 100.0;
            if (!self.roofs.is_empty() && sheltered(&self.roofs, &self.leaks, x, y, z)) || game.world.blocks.covered(x, y, z) {
                continue;
            }
            let here = cam + rel;
            if snow {
                // Cubic size distribution: mostly fine flakes, rare larger clumps; fall speed & sail vary per flake.
                let luck = p[3];
                let big = luck * luck * luck.sqrt();
                let r_base = (0.0028 + 0.0062 * big).max(d * 0.00105) * edge;
                // Exposure-conserving smear: long high-speed streaks thin out so they stay airy.
                let spread = if long > 0.08 { 1.0 / (1.0 + 0.42 * (long / r_base.max(0.004))) } else { 1.0 };
                let r = r_base * (0.55 + 0.45 * spread);
                // Mid-air flat crystal tumbling: flashes brightly when aligned, softens edge-on.
                let t = clock as f32 * (1.5 + 4.0 * luck) + luck * 40.0;
                let turned = sin(t).abs();
                let twinkle = (0.62 + 0.38 * turned) * (0.68 + 0.32 * spread);
                let bright = (twinkle.max(0.25).min(1.0) * 255.0 + 0.5) as u8;
                let up = rel.cross(Vec3::new(0.0, 1.0, 0.0)).cross(rel).normalized();
                // Bigger clumps fall slightly faster; lighter flakes sail further with the wind.
                let sail = 1.15 - 0.35 * luck;
                let tail = way * (0.5 * sail) - up * r;
                let side = tail.cross(rel).normalized() * r;
                if b == 0 {
                    // near by it has six corners: a third off each end is as wide as the middle
                    let (tip, mid) = (tail * 1.1, tail * 0.5);
                    streak_c(&mut self.verts, here - mid, here + mid, side, mat, false, bright);
                    cap_c(&mut self.verts, here - mid + side, here - tip, here - mid - side, bright);
                    cap_c(&mut self.verts, here + mid - side, here + tip, here + mid + side, bright);
                } else {
                    streak_c(&mut self.verts, here - tail, here + tail, side, mat, false, bright);
                }
            } else {
                let w = (0.0011f32).max(d * 0.00050) * edge;
                let side = way.cross(rel).normalized() * w;
                let l = way * (0.35 + 0.35 * p[3]);
                streak(&mut self.verts, here - l, here + l, side, mat, false);
            }
        }
    }

    // The bolt of the last strike, for as long as it shows: a crooked line from the clouds to the ground with two branches.
    fn bolt(&mut self, gpu: &mut Gpu, game: &Game, s: &Skies) {
        let b = match &s.bolt {
            Some(b) if !self.gentle => *b,
            _ => return,
        };
        let age = s.flash(false).1;
        if age <= 0.0 || age >= BOLT_MS || game.cam_pos.y > BOLT_TOP {
            return;
        }
        let x = ((b.from.0 + (b.strike.x - b.from.0) * BOLT_FAR - game.ox) * 0.01) as f32;
        let z = ((b.from.1 + (b.strike.y - b.from.1) * BOLT_FAR - game.oy) * 0.01) as f32;
        let mut rng = Rng::new((b.strike.t * 1000.0) as u32);
        self.verts.clear();
        let thin = exp2(-(age as f32) / 90.0);
        let mut at = Vec3::new(x + rng.range(-40.0, 40.0), BOLT_TOP, z + rng.range(-40.0, 40.0));
        for i in 0..BOLT_STEPS {
            let left = (BOLT_STEPS - i) as f32;
            let to = Vec3::new(x, -4.0, z);
            let mut next = at + (to - at) * (1.0 / left);
            if left > 1.0 {
                next = next + Vec3::new(rng.range(-7.0, 7.0), rng.range(-3.0, 3.0), rng.range(-7.0, 7.0));
            }
            self.piece(game, at, next, thin);
            if i == 5 || i == 10 {
                let (mut from, lean) = (next, Vec3::new(rng.range(-9.0, 9.0), -9.0, rng.range(-9.0, 9.0)));
                for k in 0..5 {
                    let tip = from + lean + Vec3::new(rng.range(-4.0, 4.0), rng.range(-2.0, 2.0), rng.range(-4.0, 4.0));
                    self.piece(game, from, tip, thin * (0.55 - 0.09 * k as f32));
                    from = tip;
                }
            }
            at = next;
        }
        gpu.draw_dynamic_blend(&self.verts, 255);
    }

    fn piece(&mut self, game: &Game, a: Vec3, b: Vec3, wide: f32) {
        let mid = (a + b) * 0.5 - game.cam_pos;
        let side = (b - a).cross(mid).normalized() * (mid.length() * 0.0021 * wide).max(0.02);
        streak(&mut self.verts, a, b, side, RAINDROP, true);
    }
}

// How the rain and the snow fall now, units a second.
fn falls(s: &Skies, air: &Air) -> (Vec3, Vec3) {
    let blow = s.blow as f32;
    let a = s.wind.dir as f32;
    let (east, south) = (cos(a), sin(a));
    let down = RAIN_FALLS * (1.0 + 0.35 * air.storm);
    let push = 1.5 * blow * blow.max(0.4);
    let rain = Vec3::new(east * push, -down, south * push);
    let down = SNOW_FALLS * (1.0 + 1.6 * air.blizzard);
    let push = down * rules::snow_slant(s.blow) as f32;
    (rain, Vec3::new(east * push, -down, south * push))
}
