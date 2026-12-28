// blazeshow - what is seen of a fire (survive_blaze.rs): where the flames of what burns stand, the smoke over it and in a house, the light it gives and its
// sparks. All of it follows from the game and its seconds; all that is kept is since when each column of smoke has risen and each burnt log was seen.
// Lengths are game units (3 cm). worldvk's blazedraw.rs draws it. Ours, not ZombieGame's.

use fang::math::{cos, exp2, log2, sin};
use survival::blaze;
use survival::breaking;
use worldgen::hash::mixed;

use crate::game::Game;
use crate::housewalk::{to_local, to_world, Cut, HouseWalk};
use crate::logs::Log;
use crate::roofcut::Roof;
use crate::survive::Survival;
use crate::survive_blaze::{home_of, House, Part, What};
use crate::survive_rounds::WIND_FULL;

pub const MOST_BALLS: usize = 900; // flames and balls of smoke in one picture, together
pub const MOST_FLAMES: usize = 500;
pub const MOST_SPARKS: usize = 160;
const MOST_WITHIN: usize = 180; // of the smoke, under the ceilings of the houses
const MOST_LEAKS: usize = 80;   // and out of their holes

// Where a flame stands: in front of a hole in a wall, on a roof, in a room, or out of doors.
pub const OPENING: u8 = 0;
pub const ROOF: u8 = 1;
pub const WITHIN: u8 = 2;
pub const OUTDOORS: u8 = 3;

const ALL: f64 = 1200.0;    // game units: nearer than this a fire has all its flames and balls (36 m),
const FEWER: f64 = 3500.0;  // to here half of them, larger, and beyond it a quarter
const ROOMS: f64 = 1600.0;  // what burns within a house is drawn so near
const LIFE: f64 = 26.0;     // seconds a ball of a column of smoke takes to its top
const BALLS: usize = 40;    // of a column, near by
const ROOFS_AFTER: f64 = 25.0; // seconds after which a part of the top storey is through the roof,
const ROOF_GROWS: f64 = 70.0;  // and more until it is all of it
const CRACKS_GLOW: f64 = 60.0; // seconds a burnt log glows

#[derive(Clone, Copy)]
pub struct Flame {
    pub at: [f64; 3], // its foot
    pub half: f64,
    pub high: f64,
    pub much: f32,
    pub seed: f32,
    pub from: u8, // OPENING, ROOF, WITHIN, OUTDOORS
}

#[derive(Clone, Copy)]
pub struct Smoke {
    pub at: [f64; 3],
    pub wide: f64, // its radius
    pub col: [u8; 3],
    pub thick: f32,
    pub seed: f32,
    pub turn: f32,
    pub floor: f64, // it fades out towards this height
    pub warm: f32,  // 1 just over the fire, which lights it at night; 0 far from it
}

#[derive(Clone, Copy)]
pub struct Lamp {
    pub at: [f64; 3],
    pub much: f32,  // as much as a patch of burning petrol is 1
    pub phase: f32, // of its flicker
}

#[derive(Clone, Copy)]
pub struct Spark {
    pub at: [f64; 3],
    pub vel: [f32; 3], // game units per second, for directional ember streaks ([0; 3]: static pulsing ember)
    pub half: f64,
    pub heat: f32, // 1 white hot, 0 about to go out
}

// A column of smoke: of a house, or of what burns out of doors within 600 units of each other.
struct Column {
    key: (i64, i64, u8),
    at: [f64; 3],  // where it comes off what burns
    spread: f64,   // and how wide that is
    strength: f64, // 0 to 1
    tone: u8,      // TONE_*
    began: f64,    // the game's seconds: none of its balls is older,
    ended: f64,    // and after this none left the fire (f64::MAX while it burns)
    seen: bool,
}

const TONE_WOOD: u8 = 0;
const TONE_STONE: u8 = 1;
const TONE_TREE: u8 = 2;

// A burnt log, and since when it has been seen so.
struct Charred {
    x: f64,
    y: f64,
    part: u8,
    since: f64,
    there: bool,
}

pub struct Show {
    pub flames: Vec<Flame>,
    pub smoke: Vec<Smoke>,
    pub lamps: Vec<Lamp>,
    pub sparks: Vec<Spark>,
    pub veil: f32, // how thick the smoke is about the eye, 0 to 1
    pub wind: [f32; 2], // normalized wind direction/strength in game (x, y)
    columns: Vec<Column>,
    charred: Vec<Charred>,
    last: f64,
}

// A number from 0 to 1 that goes with a place and k.
fn draw(x: f64, y: f64, k: i32) -> f64 {
    mixed(x, y, 7700 + k)
}

fn sinf(v: f64) -> f64 {
    sin((v % 6.283185307179586) as f32) as f64
}

fn cosf(v: f64) -> f64 {
    cos((v % 6.283185307179586) as f32) as f64
}

// v (0 to 1) to the power p.
fn power(v: f64, p: f64) -> f64 {
    if v <= 0.0 { 0.0 } else { exp2(log2(v as f32) * p as f32) as f64 }
}

fn rise(t: f64, from: f64, to: f64) -> f64 {
    let s = ((t - from) / (to - from)).max(0.0).min(1.0);
    s * s * (3.0 - 2.0 * s)
}

// Of the flames and balls of something `d` away, the share that is drawn.
fn detail(d: f64) -> f64 {
    if d < ALL { 1.0 } else if d < FEWER { 0.5 } else { 0.25 }
}

// Is there one more? `want` of them on average, `r` the chance's own number.
fn count(want: f64, r: f64) -> usize {
    (want + r).floor().max(0.0) as usize
}

// The part of the plan that a part of a house is, in the house's frame: from a, to a, from f, to f.
pub fn cell_of(h: &HouseWalk, house: &House, i: u8, j: u8) -> (f64, f64, f64, f64) {
    let (w, d) = ((h.a1 - h.a0) / house.along as f64, (h.f1 - h.f0) / house.deep as f64);
    let (a, f) = (h.a0 + i as f64 * w, h.f0 + j as f64 * d);
    (a, a + w, f, f + d)
}

// The way out of the house through a wall's piece, in the house's frame.
pub fn out_of(c: &Cut) -> (f64, f64) {
    let sign = if c.side == 0 || c.side == 2 { -1.0 } else { 1.0 };
    if c.along_i { (0.0, sign) } else { (sign, 0.0) }
}

// A burst window, not a piece broken out of the wall: it has a window's sill and height (housewalk.rs), which no row of the wall's pieces has.
fn is_window(h: &HouseWalk, c: &Cut) -> bool {
    let sill = c.z0 - h.floor_z(c.floor);
    sill > 15.0 && sill < 29.0 && c.z1 - c.z0 > 32.5 && c.z1 - c.z0 < 39.0
}

// The holes in the outer walls of a storey that are a part's: broken pieces and burst windows.
pub fn holes_of(h: &HouseWalk, house: &House, floor: u8, i: u8, j: u8) -> Vec<Cut> {
    let mut out = Vec::new();
    for c in h.holes.iter() {
        if c.side < 0 || c.floor != floor as usize {
            continue;
        }
        let (u, v) = ((c.lo + c.hi) * 0.5, (c.t0 + c.t1) * 0.5);
        let (a, f) = if c.along_i { (u, v) } else { (v, u) };
        if house.cell(h, a, f) == (i, j) {
            out.push(*c);
        }
    }
    out
}

struct Build<'a> {
    show: &'a mut Show,
    t: f64,
    wind: [f64; 2],
}

impl<'a> Build<'a> {
    fn flame(&mut self, at: [f64; 3], half: f64, high: f64, much: f64, seed: f64, from: u8) {
        if much > 0.01 {
            // keep the flame foot anchored on the fuel; puff.vert bends the upper body with wind
            self.show.flames.push(Flame { at: at, half: half, high: high, much: much.min(1.0) as f32, seed: (seed * 997.0) as f32, from: from });
        }
    }

    // Out of the holes of a part: flames that fill the upper part of each and lick over it, outwards and up the wall.
    fn holes(&mut self, h: &HouseWalk, p: &Part, holes: &Vec<Cut>, share: f64, grow: f64) {
        let v = p.vigour();
        let s = &h.spec;
        // a window has its share of them whatever else is broken out of the wall; the broken pieces divide the rest
        let pieces = holes.iter().filter(|c| !is_window(h, c)).count();
        let of_piece = (12.0 / pieces.max(1) as f64).min(3.0) * share;
        let larger = 1.0 / share.max(0.25).sqrt();
        for c in holes.iter() {
            let (oa, of) = out_of(c);
            let face = if c.side == 0 || c.side == 2 { c.t0 } else { c.t1 };
            let wide = c.hi - c.lo;
            let mid = (c.lo + c.hi) * 0.5;
            let inside = if c.along_i { to_world(s, mid, face) } else { to_world(s, face, mid) };
            if !p.flames(inside.0, inside.1, 40.0) {
                continue;
            }
            let key = (inside.0 + c.z0 * 3.0, inside.1 + c.lo);
            let n = count(if is_window(h, c) { 3.4 * share } else { of_piece }, draw(key.0, key.1, 1));
            for k in 0..n as i32 {
                let r = |m: i32| draw(key.0, key.1, 10 + k * 8 + m);
                // two of three lick out and up over it
                let lick = r(8) < 0.65;
                let u = c.lo + wide * (0.15 + 0.7 * r(0));
                let z = if lick { c.z1 - 26.0 + 16.0 * r(1) } else { c.z0 + (c.z1 - c.z0) * (0.05 + 0.25 * r(1)) };
                let out = if lick { 4.0 + 9.0 * r(2) } else { 1.0 + 6.0 * r(2) };
                let (a, f) = if c.along_i { (u + oa * out, face + of * out) } else { (face + oa * out, u + of * out) };
                let (x, y) = to_world(s, a, f);
                let over = if lick { (65.0 + 110.0 * r(3) * r(3) + 45.0 * r(7)) * v * grow } else { c.z1 - z + (35.0 + 40.0 * r(3)) * v * grow };
                let half = (wide * (0.34 + 0.28 * r(4))).max(14.0).min(38.0) * larger.sqrt();
                self.flame([x, y, z], half, over, v * (0.58 + 0.25 * r(5)), r(6), OPENING);
            }
        }
    }

    // Through the roof over a part of the top storey: a few fires on the slope and along the ridge that grow together as time goes.
    fn roof(&mut self, h: &HouseWalk, house: &House, p: &Part, i: u8, j: u8, share: f64) {
        let grow = rise(p.age, ROOFS_AFTER, ROOFS_AFTER + ROOF_GROWS);
        let v = p.vigour();
        if grow <= 0.0 || p.age >= p.lasts {
            return;
        }
        let s = &h.spec;
        let roof = Roof::new(s);
        let (mut a0, mut a1, mut f0, mut f1) = cell_of(h, house, i, j);
        if i == 0 {
            a0 -= roof.over;
        }
        if i + 1 == house.along {
            a1 += roof.over;
        }
        if j == 0 {
            f0 -= roof.over;
        }
        if j + 1 == house.deep {
            f1 += roof.over;
        }
        let larger = 1.0 / share.max(0.25).sqrt();
        let n = count((4.0 + 11.0 * grow) * share * (0.4 + 0.6 * v), draw(p.at[0], p.at[1], 2));
        for k in 0..n as i32 {
            let r = |m: i32| draw(p.at[0] + p.at[2], p.at[1], 100 + k * 8 + m);
            // about one of two places of its own, and wider about it as it grows
            let spot = |m: i32| draw(p.at[0] + p.at[2], p.at[1], 60 + (k % 2) * 4 + m);
            let wide = 0.25 + 0.75 * grow;
            let mut a = a0 + (a1 - a0) * (spot(0) + (r(0) - spot(0)) * wide);
            let mut f = f0 + (f1 - f0) * (spot(1) + (r(1) - spot(1)) * wide);
            if roof.pitched && k % 3 == 0 {
                // along the ridge
                let (u, w) = roof.uv(a, f);
                let back = roof.af(u, w * 0.1);
                a = back.0;
                f = back.1;
            }
            let (x, y) = to_world(s, a, f);
            if !p.flames(x, y, 70.0) {
                continue;
            }
            let z = roof.under(a, f) + roof.thick() - 2.0;
            let high = (26.0 + 210.0 * r(2) * r(2) * r(2) + 60.0 * r(3)) * (0.3 + 0.7 * grow) * (0.5 + 0.5 * v);
            let half = (18.0 + 40.0 * r(4) * r(4) + 0.08 * high) * (0.45 + 0.55 * grow) * larger;
            self.flame([x, y, z], half, high * larger.sqrt(), v * (0.46 + 0.3 * grow * r(6)), r(5), ROOF);
        }
    }

    // Within a room: over the floor and up its sides, where the part is in flames.
    fn room(&mut self, h: &HouseWalk, house: &House, p: &Part, floor: u8, i: u8, j: u8, share: f64) {
        let v = p.vigour();
        let s = &h.spec;
        let (a0, a1, f0, f1) = cell_of(h, house, i, j);
        let z = h.floor_z(floor as usize);
        let tall = h.ceil_z(floor as usize) - z;
        let (na, nf) = (((a1 - a0) / 32.0).round().max(1.0) as i32, ((f1 - f0) / 32.0).round().max(1.0) as i32);
        for m in 0..nf {
            for n in 0..na {
                let key = (p.at[0] + n as f64 * 13.0 + p.at[2], p.at[1] + m as f64 * 7.0);
                let r = |k: i32| draw(key.0, key.1, 300 + k);
                if r(0) > share * 0.85 {
                    continue;
                }
                let a = a0 + (a1 - a0) * (n as f64 + 0.15 + 0.7 * r(1)) / na as f64;
                let f = f0 + (f1 - f0) * (m as f64 + 0.15 + 0.7 * r(2)) / nf as f64;
                let (x, y) = to_world(s, a, f);
                if !p.flames(x, y, 0.0) {
                    continue;
                }
                self.flame([x, y, z + 1.0], 9.0 + 15.0 * r(3) * r(3), (12.0 + 26.0 * r(4) + 34.0 * r(6) * r(6)) * v, v * (0.75 + 0.25 * r(7)), r(5), WITHIN);
            }
        }
        // up the walls of the house that the part has
        for side in 0..4 {
            let outer = match side {
                0 => j == 0,
                1 => j + 1 == house.deep,
                2 => i == 0,
                _ => i + 1 == house.along,
            };
            if !outer {
                continue;
            }
            let long = if side < 2 { a1 - a0 } else { f1 - f0 };
            let n = (long / 30.0).round().max(1.0) as i32;
            for k in 0..n {
                let r = |m: i32| draw(p.at[0] + side as f64 * 31.0 + k as f64 * 11.0, p.at[1] + p.at[2], 340 + m);
                if r(0) > share * 0.75 {
                    continue;
                }
                let u = (k as f64 + 0.2 + 0.6 * r(1)) / n as f64;
                let (a, f) = match side {
                    0 => (a0 + long * u, f0 + 13.0),
                    1 => (a0 + long * u, f1 - 13.0),
                    2 => (a0 + 13.0, f0 + long * u),
                    _ => (a1 - 13.0, f0 + long * u),
                };
                let (x, y) = to_world(s, a, f);
                if !p.flames(x, y, 6.0) {
                    continue;
                }
                let up = tall * 0.35 * r(2) * rise(v, 0.6, 1.0);
                self.flame([x, y, z + up], 9.0 + 8.0 * r(3), ((tall - up) * (0.35 + 0.65 * r(4)) * v).min(tall - up - 2.0), v * 0.9, r(5), WITHIN);
            }
        }
    }

    // What burns out of doors: in the crown of a tree, along a fence or a log, over a shed, a little on what one has built.
    fn outdoors(&mut self, p: &Part, share: f64) {
        let v = p.vigour();
        let key = (p.at[0], p.at[1] + p.at[2]);
        let r = |m: i32| draw(key.0, key.1, 500 + m);
        let larger = 1.0 / share.max(0.25).sqrt();
        match p.what {
            What::Thing { stuff, .. } if stuff == breaking::TREE => {
                let n = count(20.0 * share, r(0));
                for k in 0..n as i32 {
                    let q = |m: i32| r(10 + k * 8 + m);
                    let up = (k as f64 + q(0)) / n.max(1) as f64;
                    let reach = p.half.0 * (1.0 - 0.7 * up) * q(1).sqrt();
                    let turn = q(2) * 6.283;
                    let (x, y) = (p.at[0] + reach * cosf(turn), p.at[1] + reach * sinf(turn));
                    if !p.flames(x, y, 0.0) {
                        continue;
                    }
                    let tall = p.high * (0.10 + 0.14 * q(3)) * larger.sqrt();
                    let z = p.at[2] + p.high * (0.30 + 0.66 * up) - tall * 0.3;
                    self.flame([x, y, z], tall * (0.3 + 0.12 * q(4)) * larger.sqrt(), tall * (0.6 + 0.4 * v), v * (0.75 + 0.25 * q(5)), q(6), OUTDOORS);
                }
            }
            What::Room { .. } => {}
            _ => {
                let shed = is_a(p, breaking::SHED);
                // a wall of a house of one's own: up both of its faces and over its top; its floor: on top of that
                let built = matches!(p.what, What::Block { .. });
                let (wall, deck) = (built && p.half.1 < 6.0, built && p.high < 10.0);
                let (per, least, most, tall) = match p.what {
                    What::Block { .. } if wall => (4.0, 6.0, 10.0, 38.0),
                    What::Block { .. } | What::Prop { .. } | What::Board { .. } => (14.0, 3.0, 4.0, 22.0),
                    What::Heap { .. } => (20.0, 4.0, 7.0, 30.0),
                    What::Length { .. } => (18.0, 2.0, 9.0, 30.0),
                    _ => (if shed { 7.0 } else { 16.0 }, 3.0, if shed { 22.0 } else { 10.0 }, if shed { 55.0 } else { 34.0 }),
                };
                let n = count((2.0 * p.half.0 / per).max(least).min(most) * share, r(0));
                for k in 0..n as i32 {
                    let q = |m: i32| r(10 + k * 8 + m);
                    let along = p.half.0 * ((k as f64 + q(0)) / n.max(1) as f64 * 2.0 - 1.0);
                    let aside = if wall { (p.half.1 + 3.0 + 2.0 * q(1)) * if k % 2 == 0 { 1.0 } else { -1.0 } } else { p.half.1.max(3.0) * (q(1) * 2.0 - 1.0) };
                    let (x, y) = (p.at[0] + along * p.u.0 - aside * p.u.1, p.at[1] + along * p.u.1 + aside * p.u.0);
                    if !p.flames(x, y, if wall { 6.0 } else { 4.0 }) {
                        continue;
                    }
                    // a shed burns from its walls and, taller, from its top
                    let (z, high) = if shed {
                        if k % 3 == 0 { (p.at[2] + p.high - 14.0, tall * (0.8 + 0.9 * q(2))) } else { (p.at[2] + p.high * 0.5 * q(3), tall * (0.6 + 0.6 * q(2))) }
                    } else if deck {
                        (p.at[2] + p.high, tall * (0.5 + 0.8 * q(2)))
                    } else if let What::Heap { .. } = p.what {
                        (p.at[2] + p.high * 0.5 * q(3), tall * (0.4 + q(2)))
                    } else {
                        (p.at[2] + p.high * (0.15 + 0.6 * q(3)), tall * (0.5 + 0.8 * q(2)))
                    };
                    self.flame([x, y, z], high * (0.22 + 0.12 * q(4)) * larger, high * v * larger.sqrt(), v, q(5), OUTDOORS);
                }
            }
        }
    }

    // The smoke of a column: balls that left the fire one after the other, climb, widen and lean with the wind.
    fn column(&mut self, k: usize, share: f64) {
        let c = &self.show.columns[k];
        let n = count(BALLS as f64 * share.max(0.3), 0.5);
        let dt = LIFE / n as f64;
        let larger = (BALLS as f64 / n as f64).sqrt();
        let high = 900.0 + 1500.0 * c.strength;
        let (at, strength, tone, began, ended, spread) = (c.at, c.strength, c.tone, c.began, c.ended, c.spread);
        let first = ((self.t - LIFE) / dt).floor() as i64 + 1;
        let last = (self.t / dt).floor() as i64;
        for m in first..last + 1 {
            let born = m as f64 * dt;
            if born < began - dt || born > ended {
                continue;
            }
            let age = self.t - born;
            let part = (age / LIFE).max(0.0).min(1.0);
            let r = |j: i32| draw(at[0] + (m & 1023) as f64, at[1], 600 + j);
            let wide = (54.0 + spread * 0.60 * (1.0 - part) + 360.0 * power(part, 0.92)) * larger * (0.55 + 0.45 * strength) * (0.75 + 0.5 * r(0));
            let drift = age * (0.3 + 1.1 * part);
            let turn = r(1) * 6.283;
            // it does not go straight up: each ball curls to one side with gentle multi-frequency sway
            let off = 0.45 * wide * r(2) + spread * 0.3 * r(3);
            let x = at[0] + (self.wind[0] * 190.0 + 9.0) * drift + off * cosf(turn + 0.21 * age) + 0.14 * wide * sinf(0.47 * age + turn * 2.0);
            let y = at[1] + (self.wind[1] * 190.0 + 4.0) * drift + off * sinf(turn + 0.17 * age) + 0.14 * wide * cosf(0.39 * age + turn * 1.7);
            let z = at[2] + high * part * (1.35 - 0.35 * part) + 0.2 * wide * (r(4) - 0.5);
            let thick = 0.98 * (0.55 + 0.45 * strength).min(1.0) * rise(age, 0.0, 0.5) * (1.0 - part * part * part);
            // darkest at the fire, paler as the air gets into it
            let (low, top): ([f64; 3], [f64; 3]) = match tone {
                TONE_WOOD => ([34.0, 29.0, 26.0], [104.0, 100.0, 97.0]),
                TONE_STONE => ([56.0, 52.0, 49.0], [128.0, 125.0, 122.0]),
                _ => ([72.0, 66.0, 56.0], [148.0, 143.0, 134.0]),
            };
            let pale = (part * 1.2 + 0.25 * (r(5) - 0.5)).max(0.0).min(1.0);
            let col = [(low[0] + (top[0] - low[0]) * pale) as u8, (low[1] + (top[1] - low[1]) * pale) as u8, (low[2] + (top[2] - low[2]) * pale) as u8];
            self.show.smoke.push(Smoke { at: [x, y, z], wide: wide, col: col, thick: thick as f32, seed: (r(6) * 997.0) as f32, turn: (turn + 0.12 * age) as f32, floor: at[2] - 300.0, warm: (1.0 - part * 2.1).max(0.0) as f32 });
        }
    }

    // What is driven out of the holes of a house full of smoke.
    fn leaks(&mut self, h: &HouseWalk, house: &House, parts: &Vec<Part>, share: f64) {
        if house.smoke <= 0.05 {
            return;
        }
        let s = &h.spec;
        let open = h.holes.iter().filter(|c| c.side >= 0 && c.floor >= house.low as usize).count();
        let each = (MOST_LEAKS as f64 / 5.0 / open.max(1) as f64).min(1.0) * share;
        for c in h.holes.iter() {
            if c.side < 0 || c.floor < house.low as usize || self.show.smoke.len() >= MOST_BALLS - MOST_FLAMES {
                continue;
            }
            let face = if c.side == 0 || c.side == 2 { c.t0 } else { c.t1 };
            let mid = (c.lo + c.hi) * 0.5;
            let (oa, of) = out_of(c);
            let (a, f) = if c.along_i { (mid, face) } else { (face, mid) };
            let key = to_world(s, a + c.z0, f);
            if draw(key.0, key.1, 700) > each {
                continue;
            }
            let at = to_world(s, a, f);
            let burning = parts.iter().any(|p| matches!(p.what, What::Room { floor, .. } if floor as usize == c.floor) && p.flames(at.0, at.1, 40.0));
            // (where it burns in the hole the flames are before the smoke: that begins higher)
            let lift = if burning { 55.0 } else { 0.0 };
            for k in 0..5 {
                let r = |j: i32| draw(key.0, key.1, 701 + k * 4 + j);
                let q = self.t / 2.2 + r(0) * 0.25 + k as f64 / 5.0;
                let q = q - q.floor();
                let out = 8.0 + 80.0 * q;
                let (x, y) = to_world(s, a + oa * out + (r(1) - 0.5) * (c.hi - c.lo) * 0.5 * oa.abs().max(0.0), f + of * out);
                let lean = q * q * 130.0;
                let at = [x + self.wind[0] * lean, y + self.wind[1] * lean, c.z1 + 5.0 + lift + 260.0 * q];
                let thick = 0.6 * house.smoke * rise(q, 0.0, 0.3) * (1.0 - q);
                self.show.smoke.push(Smoke { at: at, wide: 14.0 + 70.0 * q, col: [44, 38, 33], thick: thick as f32, seed: (r(2) * 997.0) as f32, turn: (r(3) * 6.283 + q) as f32, floor: c.z0 - 100.0, warm: (0.6 - q).max(0.0) as f32 });
            }
        }
    }

    // Under the ceilings of the storeys that burn and of those above: the thicker it is, the lower it hangs, at 1 to a standing man's chest.
    fn within(&mut self, h: &HouseWalk, house: &House, ducked: bool, budget: &mut usize) {
        if house.smoke <= 0.02 {
            return;
        }
        let s = &h.spec;
        for k in house.low as usize..h.storeys {
            let (under, ceil) = smoke_under(h, house, k);
            let (w, d) = (h.a1 - h.a0 - 70.0, h.f1 - h.f0 - 70.0);
            let (na, nf) = ((w / 80.0).round().max(1.0) as i32, (d / 80.0).round().max(1.0) as i32);
            let layers = if ceil - under > 34.0 { 2 } else { 1 };
            for layer in 0..layers {
                for m in 0..nf {
                    for n in 0..na {
                        if *budget == 0 {
                            return;
                        }
                        let r = |j: i32| draw(s.lcx + n as f64 * 17.0 + k as f64 * 5.0, s.lcy + m as f64 * 23.0, 800 + layer * 8 + j);
                        let swim = self.t * (0.16 + 0.1 * r(0)) + r(1) * 6.283;
                        let a = h.a0 + 35.0 + w * (n as f64 + 0.2 + 0.6 * r(6)) / na as f64 + 14.0 * sinf(swim);
                        let f = h.f0 + 35.0 + d * (m as f64 + 0.2 + 0.6 * r(7)) / nf as f64 + 14.0 * cosf(swim * 0.8);
                        let (x, y) = to_world(s, a, f);
                        let z = if layer == 0 { ceil - 12.0 } else { under + 24.0 };
                        let thick = (0.45 + 0.4 * house.smoke) * (0.8 + 0.2 * r(2)) * rise(house.smoke, 0.0, 0.35) * if ducked { 0.5 } else { 1.0 };
                        self.show.smoke.push(Smoke { at: [x, y, z], wide: 50.0 + 12.0 * r(3), col: [72, 66, 60], thick: thick as f32, seed: (r(4) * 997.0) as f32, turn: (r(5) * 6.283 + 0.07 * self.t) as f32, floor: under - 5.0, warm: 0.0 });
                        *budget -= 1;
                    }
                }
            }
        }
    }

    // Sparks that go up with the smoke and go out; in a wind some fly far.
    fn sparks(&mut self, k: usize, share: f64) {
        let c = &self.show.columns[k];
        if c.ended < f64::MAX {
            return;
        }
        let (at, spread, strength) = (c.at, c.spread, c.strength);
        let strong = (self.wind[0] * self.wind[0] + self.wind[1] * self.wind[1]).sqrt();
        let n = count(80.0 * strength * share.max(0.3), 0.5);
        for m in 0..n as i32 {
            if self.show.sparks.len() >= MOST_SPARKS {
                break;
            }
            let h = |j: i32| draw(at[0] + m as f64 * 3.0, at[1], 900 + j);
            let far = strong >= blaze::SPARKS_FROM && m % 3 == 0;
            let lasts = (1.6 + 2.4 * h(0)) * if far { 2.2 } else { 1.0 };
            let run = self.t / lasts + h(1);
            let round = run.floor();
            let q = run - round;
            if q > 0.9 {
                continue;
            }
            let g = |j: i32| draw(at[0] + (round % 512.0), at[1] + m as f64 * 5.0, 920 + j);
            let turn = g(0) * 6.283;
            let off = spread * g(1).sqrt() * 0.7;
            let up = (120.0 + 560.0 * g(2)) * power(q, 0.85) * if far { 1.3 } else { 1.0 };
            let along = q * if far { 1500.0 } else { 260.0 };
            let swirl = 26.0 * q * sinf(self.t * (3.0 + 3.0 * g(3)) + turn);
            let x = at[0] + off * cosf(turn) + swirl + self.wind[0] * along;
            let y = at[1] + off * sinf(turn) + 26.0 * q * cosf(self.t * 3.3 + turn) + self.wind[1] * along;
            let z = at[2] - 20.0 + up;
            let dt_s = 0.025;
            let qp = (q - dt_s / lasts).max(0.0);
            let tp = self.t - dt_s;
            let upp = (120.0 + 560.0 * g(2)) * power(qp, 0.85) * if far { 1.3 } else { 1.0 };
            let alongp = qp * if far { 1500.0 } else { 260.0 };
            let xp = at[0] + off * cosf(turn) + 26.0 * qp * sinf(tp * (3.0 + 3.0 * g(3)) + turn) + self.wind[0] * alongp;
            let yp = at[1] + off * sinf(turn) + 26.0 * qp * cosf(tp * 3.3 + turn) + self.wind[1] * alongp;
            let zp = at[2] - 20.0 + upp;
            let inv_dt = 1.0 / dt_s;
            let vel = [((x - xp) * inv_dt) as f32, ((y - yp) * inv_dt) as f32, ((z - zp) * inv_dt) as f32];
            self.show.sparks.push(Spark { at: [x, y, z], vel: vel, half: 1.4 + 2.2 * g(4) * g(4), heat: (1.0 - q * q) as f32 });
        }
    }

    // The cracks of a burnt log that still glow.
    fn glowing(&mut self, l: &Log, age: f64) {
        let left = 1.0 - age / CRACKS_GLOW;
        for k in 0..l.n {
            if !l.has(k) {
                continue;
            }
            let (h0, h1) = l.ends(k);
            for m in 0..5 {
                if self.show.sparks.len() >= MOST_SPARKS {
                    return;
                }
                let r = |j: i32| draw(l.x + (k as i32 * 8 + m) as f64, l.y + l.part as f64, 950 + j);
                let h = h0 + (h1 - h0) * r(0);
                let p = l.point(h);
                // on the upper side of the trunk
                let turn = 3.14159 * (0.15 + 0.7 * r(1));
                let thick = l.thick(h) * 0.98;
                let side = cosf(turn) * thick;
                let heat = left * (0.28 + 0.2 * sinf(self.t * (1.3 + r(2)) + r(3) * 6.283));
                self.show.sparks.push(Spark { at: [p[0] - l.uy * side, p[1] + l.ux * side, p[2] + sinf(turn) * thick], vel: [0.0; 3], half: 0.6 + 1.0 * r(4) * left, heat: heat as f32 });
            }
        }
    }
}

// Where the smoke under the ceiling of storey k ends below, and the ceiling.
pub fn smoke_under(h: &HouseWalk, house: &House, k: usize) -> (f64, f64) {
    let (floor, ceil) = (h.floor_z(k), h.ceil_z(k));
    (ceil - (ceil - floor - 40.0).max(0.0) * house.smoke, ceil)
}

// The height of the player's own eyes over the floor he stands on: upright, crouched, flat.
fn head(game: &Game) -> f64 {
    let ch = &game.ch;
    ch.z + if ch.sneaking { 43.0 } else { 54.0 } - ch.prone as f64 * 32.0
}

// The storey of house h a point of the plan and the height z are in, if they are in it.
fn inside(h: &HouseWalk, x: f64, y: f64, z: f64) -> Option<usize> {
    let (a, f) = to_local(&h.spec, x, y);
    if !h.inside_footprint(a, f) {
        return None;
    }
    (0..h.storeys).find(|&k| z >= h.floor_z(k) - 6.0 && z < h.ceil_z(k) + 6.0)
}

// How thick the smoke is about the player's eyes, 0 to 1: the camera hangs over his shoulder, but it is what he can see that counts. Where
// the camera is in a house and he is not, it is the camera's eye.
fn about(game: &Game, s: &Survival, eye: [f64; 3]) -> f64 {
    for house in s.blaze.houses.iter() {
        let (i, n) = match home_of(&game.world, (house.spec.lcx, house.spec.lcy)) {
            Some(h) => h,
            None => continue,
        };
        let h = &game.world.slots[i].open[n];
        let near = (eye[0] - game.ch.x).abs() + (eye[1] - game.ch.y).abs() < 400.0;
        let his = if near { inside(h, game.ch.x, game.ch.y, game.ch.z + 1.0) } else { None };
        let at = match his {
            Some(k) => Some((k, head(game), 1.0, 13.0)),
            None => inside(h, eye[0], eye[1], eye[2]).map(|k| (k, eye[2], -9.0, 9.0)),
        };
        if let Some((k, z, from, to)) = at {
            if k >= house.low as usize {
                let under = smoke_under(h, house, k).0;
                return house.smoke * rise(z, under + from, under + to);
            }
        }
    }
    0.0
}

impl Show {
    pub fn new() -> Show {
        Show { flames: Vec::new(), smoke: Vec::new(), lamps: Vec::new(), sparks: Vec::new(), veil: 0.0, wind: [0.0, 0.0], columns: Vec::new(), charred: Vec::new(), last: 0.0 }
    }

    // All of it for one picture, seen from `eye`. Where nothing burns and nothing has lately, all the lists stay empty.
    pub fn frame(&mut self, game: &Game, eye: [f64; 3]) {
        self.flames.clear();
        self.smoke.clear();
        self.lamps.clear();
        self.sparks.clear();
        self.veil = 0.0;
        self.wind = [0.0, 0.0];
        let s = match &game.survival {
            Some(s) => s,
            None => return,
        };
        let t = s.seconds;
        if t < self.last {
            // a new life
            self.columns.clear();
            self.charred.clear();
        }
        self.last = t;
        let charred = game.world.logs.list.iter().any(|l| l.burnt);
        if !s.blaze.any() && self.columns.is_empty() && !charred {
            self.charred.clear();
            return;
        }
        let (wind, _) = s.blaze.held.unwrap_or(([s.wind[0] / WIND_FULL, s.wind[1] / WIND_FULL], s.rain));
        self.wind = [wind[0] as f32, wind[1] as f32];
        self.sources(game, s, t);
        let far = |x: f64, y: f64| ((x - eye[0]) * (x - eye[0]) + (y - eye[1]) * (y - eye[1])).sqrt();
        // the nearest first
        let mut order: Vec<(u64, usize)> = Vec::new();
        for (n, p) in s.blaze.parts.iter().enumerate() {
            if p.alight() {
                order.push((far(p.at[0], p.at[1]) as u64, n));
            }
        }
        order.sort_by_key(|o| o.0);
        // how many flames they would have, and so what share of them they get
        let mut want = 0.0;
        for &(d, n) in order.iter() {
            let each = match s.blaze.parts[n].what {
                What::Room { .. } => 30.0,
                What::Thing { stuff, .. } if stuff == breaking::TREE => 20.0,
                _ => 6.0,
            };
            want += each * detail(d as f64);
        }
        let less = (MOST_FLAMES as f64 / (want + 1.0)).min(1.0);
        let mut b = Build { show: self, t: t, wind: wind };
        for &(d, n) in order.iter() {
            let p = s.blaze.parts[n];
            let share = detail(d as f64) * less;
            match p.what {
                What::Room { lot_x, lot_y, floor, i, j } => {
                    let house = match s.blaze.house((lot_x, lot_y)) {
                        Some(h) => *h,
                        None => continue,
                    };
                    let (slot, at) = match home_of(&game.world, (lot_x, lot_y)) {
                        Some(h) => h,
                        None => continue,
                    };
                    let h = &game.world.slots[slot].open[at];
                    let grow = 0.6 + 0.4 * rise(p.age, 8.0, 40.0);
                    let holes = holes_of(h, &house, floor, i, j);
                    b.holes(h, &p, &holes, share, grow);
                    if floor + 1 == house.storeys {
                        b.roof(h, &house, &p, i, j, share);
                    }
                    if (d as f64) < ROOMS {
                        b.room(h, &house, &p, floor, i, j, share);
                    }
                }
                _ => b.outdoors(&p, share),
            }
        }
        // the smoke of the columns, the sparks, and what is in the houses
        let mut columns: Vec<(u64, usize)> = Vec::new();
        for (k, c) in b.show.columns.iter().enumerate() {
            columns.push((far(c.at[0], c.at[1]) as u64, k));
        }
        columns.sort_by_key(|c| c.0);
        let columns_room = (MOST_BALLS - MOST_FLAMES - MOST_WITHIN) / BALLS;
        for (rank, &(d, k)) in columns.iter().enumerate() {
            let share = detail(d as f64) * (columns_room as f64 / columns.len().max(1) as f64).min(1.0);
            // (more of them than can be drawn: the farthest are left out)
            if rank * 12 < MOST_BALLS - MOST_FLAMES - MOST_WITHIN {
                b.column(k, share);
            }
            b.sparks(k, detail(d as f64));
        }
        let mut within = MOST_WITHIN;
        // the nearest first, the one the eye is in before any: what is under their ceilings has to be shared out
        let mut houses: Vec<(u64, usize)> = Vec::new();
        for (k, house) in s.blaze.houses.iter().enumerate() {
            let spec = &house.spec;
            let (x, y) = to_world(spec, spec.shift, spec.front_b - spec.d * 0.5);
            houses.push((far(x, y) as u64, k));
        }
        houses.sort_by_key(|h| h.0);
        for &(d, k) in houses.iter() {
            let d = d as f64;
            let house = &s.blaze.houses[k];
            let (slot, at) = match home_of(&game.world, (house.spec.lcx, house.spec.lcy)) {
                Some(h) => h,
                None => continue,
            };
            let h = &game.world.slots[slot].open[at];
            if d < FEWER {
                b.leaks(h, house, &s.blaze.parts, detail(d));
            }
            if d < ROOMS {
                // (one who has got down under it sees: it is thinner for his camera, which is not)
                let ducked = inside(h, game.ch.x, game.ch.y, game.ch.z + 1.0).map_or(false, |k| head(game) < smoke_under(h, house, k).0 + 7.0);
                b.within(h, house, ducked, &mut within);
            }
        }
        b.lights(game, s);
        self.logs(game, t, wind, eye);
        self.veil = about(game, s, eye) as f32;
        // over the bounds the last go: out of doors the farthest, which came last
        self.flames.truncate(MOST_FLAMES);
        self.smoke.truncate(MOST_BALLS - self.flames.len());
    }

    // The columns: those of last picture that still burn, new ones, and those that only rise on.
    fn sources(&mut self, game: &Game, s: &Survival, t: f64) {
        for c in self.columns.iter_mut() {
            c.seen = false;
        }
        for house in s.blaze.houses.iter() {
            let h = &house.spec;
            let (mut sum, mut oldest) = (0.0, -1.0);
            for p in s.blaze.parts.iter() {
                if let What::Room { lot_x, lot_y, .. } = p.what {
                    if lot_x == h.lcx && lot_y == h.lcy && p.age >= 0.0 {
                        sum += p.vigour();
                        oldest = p.age.max(oldest);
                    }
                }
            }
            if sum <= 0.0 {
                continue;
            }
            let (slot, at) = match home_of(&game.world, (h.lcx, h.lcy)) {
                Some(v) => v,
                None => continue,
            };
            let walk = &game.world.slots[slot].open[at];
            let roof = Roof::new(h);
            let (x, y) = to_world(h, (walk.a0 + walk.a1) * 0.5, (walk.f0 + walk.f1) * 0.5);
            let tone = if house.wooden { TONE_WOOD } else { TONE_STONE };
            let spread = 0.4 * (walk.a1 - walk.a0 + walk.f1 - walk.f0) * 0.5;
            self.column_at((h.lcx as i64, h.lcy as i64, 1), [x, y, walk.top() + 0.5 * roof.rise], spread, (sum / 6.0).min(1.0), tone, t - oldest);
        }
        // what burns out of doors, gathered by where it is
        let mut groups: Vec<((i64, i64), [f64; 4], f64, f64)> = Vec::new(); // the cell, the weighted place and weight, the oldest, the highest
        for p in s.blaze.parts.iter() {
            if !p.alight() || matches!(p.what, What::Room { .. }) {
                continue;
            }
            let v = p.vigour().max(0.02) * if is_a(p, breaking::TREE) { 1.0 } else { 0.3 };
            let key = ((p.at[0] / 600.0).floor() as i64, (p.at[1] / 600.0).floor() as i64);
            let top = p.at[2] + p.high * 0.8;
            match groups.iter_mut().find(|g| g.0 == key) {
                Some(g) => {
                    g.1 = [g.1[0] + p.at[0] * v, g.1[1] + p.at[1] * v, g.1[2] + top * v, g.1[3] + v];
                    g.2 = g.2.max(p.age);
                    g.3 = g.3.max(top);
                }
                None => groups.push((key, [p.at[0] * v, p.at[1] * v, top * v, v], p.age, top)),
            }
        }
        for g in groups.iter() {
            let w = g.1[3].max(1.0e-6);
            let strength = (w / 3.0).min(1.0).max(0.12);
            self.column_at((g.0 .0, g.0 .1, 2), [g.1[0] / w, g.1[1] / w, g.1[2] / w], 60.0 + 100.0 * strength, strength, TONE_TREE, t - g.2);
        }
        for c in self.columns.iter_mut() {
            if !c.seen && c.ended == f64::MAX {
                c.ended = t;
            }
        }
        self.columns.retain(|c| t - c.ended < LIFE);
    }

    fn column_at(&mut self, key: (i64, i64, u8), at: [f64; 3], spread: f64, strength: f64, tone: u8, began: f64) {
        match self.columns.iter_mut().find(|c| c.key == key) {
            Some(c) => {
                if c.ended < f64::MAX {
                    c.began = began;
                    c.ended = f64::MAX;
                }
                c.at = at;
                c.spread = spread;
                c.strength = strength;
                c.began = c.began.min(began);
                c.seen = true;
            }
            None => self.columns.push(Column { key: key, at: at, spread: spread, strength: strength, tone: tone, began: began, ended: f64::MAX, seen: true }),
        }
    }

    fn logs(&mut self, game: &Game, t: f64, wind: [f64; 2], eye: [f64; 3]) {
        for c in self.charred.iter_mut() {
            c.there = false;
        }
        for i in 0..game.world.logs.list.len() {
            let l = &game.world.logs.list[i];
            if !l.burnt {
                continue;
            }
            let since = match self.charred.iter_mut().find(|c| c.x == l.x && c.y == l.y && c.part == l.part) {
                Some(c) => {
                    c.there = true;
                    c.since
                }
                None => {
                    self.charred.push(Charred { x: l.x, y: l.y, part: l.part, since: t, there: true });
                    t
                }
            };
            let age = t - since;
            let (dx, dy) = (l.x - eye[0], l.y - eye[1]);
            if age < CRACKS_GLOW && l.lies() && dx * dx + dy * dy < FEWER * FEWER {
                let mut b = Build { show: self, t: t, wind: wind };
                b.glowing(l, age);
            }
        }
        self.charred.retain(|c| c.there);
    }
}

fn is_a(p: &Part, stuff: u8) -> bool {
    matches!(p.what, What::Thing { stuff: s, .. } if s == stuff)
}

impl<'a> Build<'a> {
    // One light for every two or three parts of a house, at a fixed place for each group, so that only its strength changes; one high over each
    // burning house for the smoke and the neighbours; and one for each group of what burns out of doors.
    fn lights(&mut self, game: &Game, s: &Survival) {
        for house in s.blaze.houses.iter() {
            let (slot, at) = match home_of(&game.world, (house.spec.lcx, house.spec.lcy)) {
                Some(v) => v,
                None => continue,
            };
            let h = &game.world.slots[slot].open[at];
            let spec = &h.spec;
            let mut groups: Vec<((u8, u8, u8), f64)> = Vec::new();
            let mut all = 0.0;
            for p in s.blaze.parts.iter() {
                if let What::Room { lot_x, lot_y, floor, i, j } = p.what {
                    if lot_x != spec.lcx || lot_y != spec.lcy || !p.alight() {
                        continue;
                    }
                    let key = (floor, i / 2, j / 2);
                    let v = p.vigour();
                    all += v;
                    match groups.iter_mut().find(|g| g.0 == key) {
                        Some(g) => g.1 += v,
                        None => groups.push((key, v)),
                    }
                }
            }
            for g in groups.iter() {
                let (floor, gi, gj) = g.0;
                let (a0, a1, f0, f1) = cell_of(h, house, gi * 2, gj * 2);
                let (a1, f1) = ((a1 + a1 - a0).min(h.a1), (f1 + f1 - f0).min(h.f1));
                let (mut a, mut f) = ((a0 + a1) * 0.5, (f0 + f1) * 0.5);
                // out before the wall that the group has, so that the street gets it
                if f1 >= h.f1 - 1.0 {
                    f = h.f1 + 70.0;
                } else if f0 <= h.f0 + 1.0 {
                    f = h.f0 - 70.0;
                } else if a0 <= h.a0 + 1.0 {
                    a = h.a0 - 70.0;
                } else if a1 >= h.a1 - 1.0 {
                    a = h.a1 + 70.0;
                }
                let (x, y) = to_world(spec, a, f);
                let phase = (draw(x, y, 40 + floor as i32) * 6.283) as f32;
                self.show.lamps.push(Lamp { at: [x, y, h.floor_z(floor as usize) + 55.0], much: (0.3 * g.1).min(0.7) as f32, phase: phase });
            }
            if all > 0.0 {
                let (x, y) = to_world(spec, (h.a0 + h.a1) * 0.5, (h.f0 + h.f1) * 0.5);
                let roof = Roof::new(spec);
                self.show.lamps.push(Lamp { at: [x, y, h.top() + roof.rise + 130.0], much: (0.14 * all).min(1.1) as f32, phase: 1.3 });
            }
        }
        for c in self.show.columns.iter() {
            if c.key.2 == 2 && c.ended == f64::MAX {
                let phase = (draw(c.key.0 as f64, c.key.1 as f64, 41) * 6.283) as f32;
                self.show.lamps.push(Lamp { at: [c.at[0], c.at[1], c.at[2]], much: (1.1 * c.strength).min(0.9) as f32, phase: phase });
            }
        }
    }
}
