// ballistics - bullets that take time, drop, lose speed and drift: the loads, a round's flight, zeroing the sights, what it
// meets and how the aim wanders (docs/design/aiming.md, "Rules of flight"). Pure, like weapon: the wind, the targets and the
// random numbers are passed in; walls and the ground are the caller's. z is up. Owner: the fight slice.

use fang::math::{cos, exp2, log2, sin, TWO_PI};

use crate::weapon::{self, Target};

// A round flies at a third of its real speed and loses speed three times as fast over the way: zombies are no farther than
// about 100 m, where a real rifle's drop would be seen by nobody.
pub const STRETCH: f64 = 3.0;
pub const METRE: f64 = 1.0 / 0.03; // a game unit is 3 cm
pub const GRAVITY: f64 = 330.0;

const STEP: f64 = 1.0 / 60.0; // the game's step, which zeroing counts on
const PART: f64 = 1.0 / 240.0; // the longest piece a step is followed in
const MAX_AGE: f64 = 3.0;
const SPENT_SHARE: f64 = 0.25; // of the muzzle speed
const FULL_SHARE: f64 = 0.92; // with this much of its speed a round still does all its damage: a pistol's for 12 m, a rifle's for 32 m;
const FALL_POWER: f32 = 1.3; // slower, damage goes with the share of that speed left to this power ...
const LEAST_DAMAGE: f64 = 0.35; // ... but never under this share of the muzzle's

const SHOT_PELLETS: u8 = 9;
const SHOT_DAMAGE: f64 = 0.62; // of one pellet
const SHOT_PATTERN: f64 = 0.05;
const SAWN_PATTERN: f64 = 0.10;

#[derive(Clone, Copy)]
pub struct Load {
    pub speed: f64, // units a second at the muzzle
    pub drag: f64,  // dv/ds = -drag * v
    pub pellets: u8,
    pub damage: f64,  // of one pellet at the muzzle
    pub pattern: f64, // half angle of the round pattern of pellets, radians
    pub scatter: f64, // half angle the load itself strays by, radians
}

// From the real muzzle speed (m/s) and the share of speed lost in a metre.
fn made(w: u8, speed: f64, lost: f64, scatter: f64) -> Load {
    Load { speed: speed * METRE / STRETCH, drag: lost / METRE * STRETCH, pellets: 1, damage: weapon::def(w).damage, pattern: 0.0, scatter: scatter }
}

// The load of a gun (anything that is not one of the others: the hunting rifle, as in weapon::def).
pub fn load(w: u8) -> Load {
    load_of(w).unwrap_or(made(weapon::RIFLE, 840.0, 0.00087, 0.0005))
}

// A shell's load: the shotgun's and the sawn-off's.
fn buckshot(w: u8, speed: f64, pattern: f64) -> Load {
    let mut shot = made(w, speed, 0.009, 0.0);
    shot.pellets = SHOT_PELLETS;
    shot.damage = SHOT_DAMAGE;
    shot.pattern = pattern;
    shot
}

// The load a gun has a line of its own for (survivalcheck walks them all).
pub fn load_of(w: u8) -> Option<Load> {
    Some(match w {
        weapon::PISTOL => made(w, 360.0, 0.0022, 0.003),
        weapon::SMG => made(w, 400.0, 0.0022, 0.004),
        weapon::SHOTGUN => buckshot(w, 400.0, SHOT_PATTERN),
        weapon::SAWN_OFF => buckshot(w, 380.0, SAWN_PATTERN),
        weapon::MOSIN => made(w, 860.0, 0.00087, 0.0005),
        weapon::GARAND => made(w, 853.0, 0.00087, 0.0005),
        weapon::WINCHESTER => made(w, 680.0, 0.0017, 0.0009),
        weapon::RIFLE => made(w, 840.0, 0.00087, 0.0005),
        weapon::AK => made(w, 715.0, 0.0014, 0.0011),
        weapon::CARBINE => made(w, 880.0, 0.0013, 0.0006),
        weapon::REVOLVER => made(w, 430.0, 0.0024, 0.0025),
        // (a bolt is slow enough as it is: its true speed and loss, not stretched)
        weapon::CROSSBOW => made(w, 110.0 * STRETCH, 0.0012 / STRETCH, 0.0012),
        _ => return None,
    })
}

const SHORT_ZEROS: [f64; 3] = [15.0, 25.0, 50.0];
const SHOT_ZEROS: [f64; 1] = [15.0];
const IRON_ZEROS: [f64; 4] = [25.0, 50.0, 75.0, 100.0];
const SCOPE_ZEROS: [f64; 4] = [50.0, 75.0, 100.0, 150.0];
const BOW_ZEROS: [f64; 4] = [10.0, 20.0, 30.0, 50.0];

// The distances in metres its sights can be set to.
pub fn zeros(w: u8) -> &'static [f64] {
    zeros_of(w).unwrap_or(&SCOPE_ZEROS)
}

pub fn zeros_of(w: u8) -> Option<&'static [f64]> {
    Some(match w {
        weapon::PISTOL => &SHORT_ZEROS,
        weapon::SMG => &SHORT_ZEROS,
        weapon::SHOTGUN => &SHOT_ZEROS,
        weapon::MOSIN => &IRON_ZEROS,
        weapon::GARAND => &IRON_ZEROS,
        weapon::WINCHESTER => &IRON_ZEROS,
        weapon::RIFLE => &SCOPE_ZEROS,
        weapon::AK => &IRON_ZEROS,
        weapon::CARBINE => &IRON_ZEROS,
        weapon::REVOLVER => &SHORT_ZEROS,
        weapon::SAWN_OFF => &SHOT_ZEROS,
        weapon::CROSSBOW => &BOW_ZEROS,
        _ => return None,
    })
}

// Which of them a gun is found with: the second, but for the shotgun's bead, which has one.
pub fn usual(w: u8) -> usize {
    1.min(zeros(w).len() - 1)
}

// How high over the start a round fired along x at `elevation` above level is when it has come `x` units, in still air. It is
// followed in the game's steps, and read off the straight piece of the step that gets there, as a target would meet it.
fn height_at(w: u8, elevation: f64, x: f64) -> f64 {
    let mut r = launch(w, [0.0, 0.0, 0.0], 0.0, elevation);
    while r.age < MAX_AGE {
        let (a, b) = step(&mut r, STEP, [0.0, 0.0]);
        if b[0] >= x {
            return a[2] + (b[2] - a[2]) * (x - a[0]) / (b[0] - a[0]);
        }
    }
    r.at[2]
}

// How far above the line of sight the barrel points, radians, so that the round crosses it at `zero` metres. The angles are
// small, so a change of angle moves the round there by that angle times the distance: one flight level and one to correct.
pub fn lift(w: u8, zero: f64) -> f64 {
    let x = zero * METRE;
    if x <= 0.0 {
        return 0.0;
    }
    let first = -height_at(w, 0.0, x) / x;
    first - height_at(w, first, x) / x
}

// How far a shot throws the muzzle up, radians. The shooter brings most of it back (KEPT is what stays), and has to do the rest.
pub const KEPT: f64 = 1.0 / 3.0;

pub fn climb(w: u8) -> f64 {
    climb_of(w).unwrap_or(0.042)
}

pub fn climb_of(w: u8) -> Option<f64> {
    Some(match w {
        weapon::PISTOL => 0.022,
        weapon::SMG => 0.008,
        weapon::SHOTGUN => 0.055,
        weapon::MOSIN => 0.045,
        weapon::GARAND => 0.034,
        weapon::WINCHESTER => 0.038,
        weapon::RIFLE => 0.042,
        weapon::AK => 0.013,
        weapon::CARBINE => 0.009,
        weapon::REVOLVER => 0.040,
        weapon::SAWN_OFF => 0.065,
        weapon::CROSSBOW => 0.012,
        _ => return None,
    })
}

#[derive(Clone, Copy)]
pub struct Round {
    pub weapon: u8,
    pub at: [f64; 3],
    pub v: [f64; 3],
    pub age: f64,    // seconds
    pub muzzle: f64, // the speed it left with
}

// A round leaving `from` exactly along yaw and pitch.
fn launch(w: u8, from: [f64; 3], yaw: f64, pitch: f64) -> Round {
    let speed = load(w).speed;
    let flat = cos(pitch as f32) as f64;
    let v = [speed * flat * cos(yaw as f32) as f64, speed * flat * sin(yaw as f32) as f64, speed * sin(pitch as f32) as f64];
    Round { weapon: w, at: from, v: v, age: 0.0, muzzle: speed }
}

// A round fired at yaw and pitch with the sights set to `zero` metres. `rolls` are two numbers in 0..1 that place it inside
// `cone` and the load's own scatter. The shotgun's pattern is not added here: the caller asks for it, as `cone`.
pub fn fire(w: u8, from: [f64; 3], yaw: f64, pitch: f64, zero: f64, rolls: (f64, f64), cone: f64) -> Round {
    let off = rolls.0.sqrt() * (cone + load(w).scatter);
    let round = (rolls.1 as f32) * TWO_PI;
    let turn = off * cos(round) as f64;
    let tip = off * sin(round) as f64;
    let p = (pitch + lift(w, zero) + tip).max(-1.5).min(1.5);
    launch(w, from, yaw + turn, p)
}

fn length(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

// Carries the round on by `dt` seconds through air moving at `wind`, and answers the start and the end of the way. The drag
// works on the speed through the air, which is what makes a round drift.
pub fn step(r: &mut Round, dt: f64, wind: [f64; 2]) -> ([f64; 3], [f64; 3]) {
    let start = r.at;
    let drag = load(r.weapon).drag;
    let parts = (dt / PART).ceil().max(1.0) as u32;
    let h = dt / (parts as f64);
    for _ in 0..parts {
        let air = [r.v[0] - wind[0], r.v[1] - wind[1], r.v[2]];
        // exactly what a speed comes to in h under a drag of its square, without ever turning it round
        let keep = 1.0 / (1.0 + drag * length(air) * h);
        let v = [wind[0] + air[0] * keep, wind[1] + air[1] * keep, air[2] * keep - GRAVITY * h];
        // the mean of the speed before and after: the new one alone would drop too far
        r.at = [r.at[0] + (r.v[0] + v[0]) * 0.5 * h, r.at[1] + (r.v[1] + v[1]) * 0.5 * h, r.at[2] + (r.v[2] + v[2]) * 0.5 * h];
        r.v = v;
    }
    r.age += dt;
    (start, r.at)
}

// A round that goes by an ear, as it is heard.
pub struct Past {
    pub at: [f64; 3], // where on its way what is heard of it comes from
    pub late: f64,    // seconds after the shot
    pub miss: f64,    // metres from the ear, where it is nearest
    pub mach: f64,    // its speed there: above 1 it cracks, below it hums
}

const SOUND: f64 = 342.0; // metres a second
pub const CRACKS: f64 = 1.02; // mach
const CRACK_FAR: f64 = 60.0; // metres beside the ear
const HUM_FAR: f64 = 6.0;

// What an ear at `ear` hears of a round of gun `w` that leaves `from` along `dir` (a unit vector) and meets nothing. It goes by at its true speed, not at the
// one it is seen to fly with (STRETCH): only so is its crack there before the shot, as it is in truth. None: it goes nowhere near, or the ear is behind the
// gun or beside it, where the shock that a round drags along never comes.
pub fn past(w: u8, from: [f64; 3], dir: [f64; 3], ear: [f64; 3]) -> Option<Past> {
    let l = load(w);
    let slowed = if w == weapon::CROSSBOW { 1.0 } else { STRETCH }; // (see load_of)
    let (speed, lost) = (l.speed * slowed / METRE, l.drag * METRE / slowed);
    let r = [(ear[0] - from[0]) / METRE, (ear[1] - from[1]) / METRE, (ear[2] - from[2]) / METRE];
    let along = r[0] * dir[0] + r[1] * dir[1] + r[2] * dir[2];
    let miss = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2] - along * along).max(0.0).sqrt();
    if !(along > 0.0) || !(miss < CRACK_FAR) {
        return None;
    }
    let grown = |s: f64| exp2((lost * s * 1.442695).min(60.0) as f32) as f64; // e to the lost * s: by so much it is slower after s metres
    let mach = speed / grown(along) / SOUND;
    // the shock comes to the ear from a little before the place where the round is nearest
    let back = if mach > CRACKS { miss / (mach * mach - 1.0).sqrt() } else { 0.0 };
    if back >= along || (mach <= CRACKS && miss > HUM_FAR) {
        return None;
    }
    let s = along - back;
    let took = if lost > 0.0 { (grown(s) - 1.0) / (lost * speed) } else { s / speed };
    let at = [from[0] + dir[0] * s * METRE, from[1] + dir[1] * s * METRE, from[2] + dir[2] * s * METRE];
    Some(Past { at: at, late: took + (miss * miss + back * back).sqrt() / SOUND, miss: miss, mach: mach })
}

// Too slow or too old to count.
pub fn spent(r: &Round) -> bool {
    r.age > MAX_AGE || length(r.v) < r.muzzle * SPENT_SHARE
}

// What a body hit by it now takes.
pub fn damage(r: &Round) -> f64 {
    let share = (length(r.v) / r.muzzle / FULL_SHARE).min(1.0);
    let left = if share < 1.0 { exp2(FALL_POWER * log2(share as f32)) as f64 } else { 1.0 };
    load(r.weapon).damage * left.max(LEAST_DAMAGE).min(1.0)
}

// Where the way from `a` to `b` meets target `t`: the share of the way and the zone. A zombie is an upright cylinder.
fn meets(t: Target, a: [f64; 3], b: [f64; 3]) -> Option<(f64, u8)> {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    let px = a[0] - t.x;
    let py = a[1] - t.y;
    let radius = t.radius + weapon::HIT_SLACK;
    // the shares of the way inside the circle, seen from above
    let along = dx * dx + dy * dy;
    let out = px * px + py * py - radius * radius;
    let mut enter = 0.0;
    let mut leave = 1.0;
    if along > 0.0 {
        let half = px * dx + py * dy;
        let root = half * half - along * out;
        if root < 0.0 {
            return None;
        }
        let root = root.sqrt();
        enter = ((-half - root) / along).max(0.0);
        leave = ((-half + root) / along).min(1.0);
    } else if out > 0.0 {
        return None; // straight up or down, beside it
    }
    if enter > leave {
        return None;
    }
    let top = weapon::FIGURE_HEIGHT * t.scale;
    let h = a[2] + dz * enter - t.z;
    if h >= 0.0 && h <= top {
        return Some((enter, weapon::hit_zone(t.scale, h)));
    }
    // it came in under or over: does it get to the feet or the crown while still inside?
    let face = if h < 0.0 { 0.0 } else { top };
    if dz == 0.0 {
        return None;
    }
    let s = (t.z + face - a[2]) / dz;
    if s < enter || s > leave {
        return None;
    }
    Some((s, weapon::hit_zone(t.scale, face)))
}

// The first of the targets on the way from `a` to `b`: its index, weapon::ZONE_HEAD or ZONE_BODY, and the share of the way.
pub fn met(targets: &[Target], a: [f64; 3], b: [f64; 3]) -> Option<(usize, u8, f64)> {
    let mut best: Option<(usize, u8, f64)> = None;
    let mut near = 2.0;
    for i in 0..targets.len() {
        match meets(targets[i], a, b) {
            Some((share, zone)) => {
                if share < near {
                    near = share;
                    best = Some((i, zone, share));
                }
            }
            None => {}
        }
    }
    best
}

#[derive(Clone, Copy)]
pub struct Hold {
    pub crouch: f64, // 0 standing .. 1 crouched
    pub moving: bool,
    pub stamina: f64, // 0..100
    pub breath: f64,  // 0 breathing .. 1 held
    pub heavy: bool,  // a long gun
    pub prone: f64,   // 0 up .. 1 lying flat (docs/design/arms.md)
    pub factor: f64,  // times all of it: the way to play and what is fitted; 1: as above
}

// Each of yaw and pitch at most, for a long gun held standing, rested and breathing: together they stay within 0.0035 rad.
const SWAY: f64 = 0.0024;
const SWAY_CROUCHED: f64 = 0.5;
const SWAY_LIGHT: f64 = 1.4;
const SWAY_MOVING: f64 = 3.0;
const SWAY_TIRED: f64 = 2.2;
const SWAY_HELD: f64 = 0.12;
const SWAY_PRONE: f64 = 0.25;

// A sine of the given period in seconds. The turns are taken off in f64, so that it stays smooth late in a long game.
fn wave(t: f64, period: f64, offset: f32) -> f64 {
    let turns = t / period;
    sin((turns - turns.floor()) as f32 * TWO_PI + offset) as f64
}

// The yaw and pitch the muzzle wanders by at time `t`, radians.
pub fn sway(t: f64, h: Hold) -> (f64, f64) {
    let tired = 1.0 - h.stamina.max(0.0).min(100.0) / 100.0;
    let mut size = SWAY * (1.0 - (1.0 - SWAY_CROUCHED) * h.crouch.max(0.0).min(1.0));
    size *= 1.0 + (SWAY_TIRED - 1.0) * tired;
    size *= 1.0 - (1.0 - SWAY_HELD) * h.breath.max(0.0).min(1.0);
    if !h.heavy {
        size *= SWAY_LIGHT;
    }
    if h.moving {
        size *= SWAY_MOVING;
    }
    size *= 1.0 - (1.0 - SWAY_PRONE) * h.prone.max(0.0).min(1.0);
    size *= h.factor;
    let yaw = 0.6 * wave(t, 3.7, 0.0) + 0.4 * wave(t, 1.9, 1.3);
    let pitch = 0.6 * wave(t, 2.9, 0.7) + 0.4 * wave(t, 4.7, 2.1);
    (size * yaw, size * pitch)
}
