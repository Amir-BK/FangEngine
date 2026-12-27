// windsock - the windsock of an airfield in the richer look: a mast (part of its chunk) and on it, drawn anew every frame (worldvk's sockdraw.rs), a
// swivel with a hoop and a sock of cloth. The cloth hangs on a chain of joints: each is pushed by the wind, pulled down, held to its length and to a
// largest bend, as a tube of cloth is. It hangs in calm air, lifts as the wind grows and stands out and flutters in a storm. The wind is the weather's
// (skies.rs), which is the same everywhere: so one chain does for all the socks of the world, near and far, and there is nothing to switch between.
// It goes in steps of its own length, whatever the frame rate, and is drawn between two of them. Lengths are game units (3 cm), the place is from
// the mast's foot, y up, z south. The plain look has the old sock (airfield.rs).

use fang::batch::{Batch, MAT_CLOTH, MAT_CONCRETE, MAT_PLAIN};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};

use crate::gfx::Pal;
use crate::shapes::{jit, link, prism};

const SEGS: usize = 10; // two to each of the five bands
const JOINTS: usize = SEGS + 1;
const LONG: f32 = 16.0; // of a segment: the sock is 4.8 m long
const MOUTH: f32 = 24.0; // the radius at the hoop, and at the tail
const TAIL: f32 = 12.0;
const SIDES: usize = 12;
const OUT: f32 = 31.0; // the hoop's middle from the mast's axis
const SINK: f32 = 14.0; // and below the mast's top

const STEP: f64 = 1.0 / 120.0;
const FULL: f32 = 600.0; // units a second in a wind of 1 (18 m/s), as survive_rounds.rs has it for the bullets
const FALL: f32 = 327.0; // units a second squared
const DRAG: f32 = 0.012; // by the square of the wind: a sock hangs within 20 degrees of straight down at 3 m/s and stands out from some 10 m/s on
const SWEEPS: usize = 6; // of the lengths and bends in a step: with four the cloth stretches by 7 % in the hardest gusts
const STRAIGHT: f32 = 1.93; // of two segments: the least from one joint to the next but one, a bend of 30 degrees
const SHED: f32 = 0.026; // the beat of the flutter, radians for each unit of wind: a fifth of the wind over the mouth's width, as eddies leave a pipe
const LATE: f64 = 0.5; // a longer time than this between two frames is a jump: the sock hangs anew

// Without weather: the light air that the plants and the dust have then.
const FAIR: (f64, f64) = (0.6435, 0.2);

const TWO_PI: f32 = 6.2831855;

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).max(0.0).min(1.0);
    t * t * (3.0 - 2.0 * t)
}

fn turned(a: f32) -> f32 {
    if a >= TWO_PI { a - TWO_PI } else { a }
}

// How the sock hangs at a moment.
#[derive(Clone, Copy)]
struct Pose {
    at: [Vec3; JOINTS], // from the hoop's height on the mast's axis; the first is the hoop's middle
    way: Vec3,          // where the hoop points, level and of length 1
    fill: f32,          // how much the wind fills it, 0 to 1
    wave: f32,          // the ripples' place, radians
}

pub struct Sock {
    now: Pose,
    was: Pose,
    speed: [Vec3; JOINTS],
    turn: f32, // of the hoop, radians a second
    beat: [f32; 4],
    time: Option<f64>, // up to which it is worked out (Game::seconds), None before the first time
    left: f64,         // of that not yet stepped
}

impl Sock {
    pub fn new() -> Sock {
        let p = Pose { at: [Vec3::ZERO; JOINTS], way: Vec3::new(1.0, 0.0, 0.0), fill: 0.0, wave: 0.0 };
        Sock { now: p, was: p, speed: [Vec3::ZERO; JOINTS], turn: 0.0, beat: [0.0; 4], time: None, left: 0.0 }
    }

    // Nobody sees one: the next time it starts as it hangs then.
    pub fn rest(&mut self) {
        self.time = None;
    }

    // On to the game's time `seconds`; `wind`: which way it blows (radians, 0 east, a quarter turn south) and how hard with its gust, None without weather.
    pub fn follow(&mut self, seconds: f64, wind: Option<(f64, f64)>) {
        let (dir, blow) = wind.unwrap_or(FAIR);
        let turns = dir / (TWO_PI as f64);
        let a = ((turns - turns.floor()) as f32) * TWO_PI;
        let hard = (blow as f32).max(0.0).min(1.5) * FULL;
        let gone = match self.time {
            Some(t) => seconds - t,
            None => -1.0,
        };
        self.time = Some(seconds);
        if gone < 0.0 || gone > LATE {
            self.hang(a, hard);
            return;
        }
        self.left += gone;
        while self.left >= STEP {
            self.left -= STEP;
            self.was = self.now;
            self.step(a, hard);
        }
    }

    // As it hangs when this wind has blown for a while.
    fn hang(&mut self, a: f32, hard: f32) {
        let way = Vec3::new(cos(a), 0.0, sin(a));
        self.now.way = way;
        self.turn = 0.0;
        self.left = 0.0;
        self.now.fill = filled(hard);
        for i in 0..JOINTS {
            self.now.at[i] = way * (OUT + LONG * (i as f32));
            self.speed[i] = Vec3::ZERO;
        }
        for _k in 0..360 {
            self.step(a, hard);
        }
        self.was = self.now;
    }

    fn step(&mut self, a: f32, hard: f32) {
        let h = STEP as f32;
        // two slow beats by the clock, for air that is never quite steady, and two of the flutter, the quicker the harder it blows
        self.beat[0] = turned(self.beat[0] + 0.83 * h);
        self.beat[1] = turned(self.beat[1] + 1.94 * h);
        self.beat[2] = turned(self.beat[2] + SHED * hard * h);
        self.beat[3] = turned(self.beat[3] + 1.62 * SHED * hard * h);
        self.now.wave = self.beat[3];
        self.now.fill += (filled(hard) - self.now.fill) * (3.0 * h);
        let a = a + 0.07 * sin(self.beat[0]) + 0.05 * sin(self.beat[1]);
        let wind = Vec3::new(cos(a), 0.0, sin(a)) * hard;

        // the hoop follows the pull of the cloth, against the rub of its swivel: in light air it hardly turns
        let mut p = self.now;
        let pull = p.at[4] - p.at[0];
        let aside = p.way.x * pull.z - p.way.z * pull.x; // over a quarter of a turn it is the greatest
        let push = DRAG * hard * hard / FALL;
        self.turn += (aside * (0.3 * push.min(4.0) + 0.04) - self.turn * 3.2) * h;
        let (s, c) = (sin(self.turn * h), cos(self.turn * h));
        p.way = Vec3::new(p.way.x * c - p.way.z * s, 0.0, p.way.x * s + p.way.z * c).normalized();

        let before = p.at;
        p.at[0] = p.way * OUT;
        let level = Vec3::new(0.0 - sin(a), 0.0, cos(a));
        for i in 1..JOINTS {
            let f = (i as f32) / (SEGS as f32);
            let by = (wind - self.speed[i]).length();
            let rub = DRAG * by;
            // the flutter runs down the sock and grows towards the tail
            let shake = rub * hard * f * f * smooth(100.0, 480.0, hard);
            let mut v = self.speed[i];
            v = v + wind * (rub * h);
            v = v + level * (shake * 0.90 * h * sin(self.beat[2] - 3.4 * f));
            v.y += (shake * 0.65 * sin(self.beat[3] - 4.6 * f + 1.0) - FALL) * h;
            v = v * (1.0 / (1.0 + rub * h));
            p.at[i] = p.at[i] + v * h;
        }
        // held to its lengths, and no sharper a bend than the cloth's width lets it make; the hoop gives the way it begins
        let behind = p.at[0] - p.way * LONG;
        for _k in 0..SWEEPS {
            for i in 1..JOINTS {
                let d = p.at[i] - p.at[i - 1];
                let long = d.length().max(0.001);
                let off = d * ((long - LONG) / long);
                if i == 1 {
                    p.at[i] = p.at[i] - off;
                } else {
                    p.at[i - 1] = p.at[i - 1] + off * 0.5;
                    p.at[i] = p.at[i] - off * 0.5;
                }
                let from = if i == 1 { behind } else { p.at[i - 2] };
                let d = p.at[i] - from;
                let long = d.length().max(0.001);
                if long < STRAIGHT * LONG {
                    p.at[i] = p.at[i] + d * ((STRAIGHT * LONG - long) / long);
                }
            }
        }
        for i in 1..JOINTS {
            self.speed[i] = (p.at[i] - before[i]) * (1.0 / h);
        }
        self.now = p;
    }

    // As it is drawn: between the last two steps.
    fn drawn(&self) -> Pose {
        let t = (self.left / STEP) as f32;
        let mut p = self.now;
        for i in 0..JOINTS {
            p.at[i] = self.was.at[i].lerp(self.now.at[i], t);
        }
        p.way = self.was.way.lerp(self.now.way, t).normalized();
        p.fill = mix(self.was.fill, self.now.fill, t);
        let mut w = self.now.wave - self.was.wave;
        if w < 0.0 {
            w += TWO_PI;
        }
        p.wave = self.was.wave + w * t;
        p
    }

    // The way the hoop points, and the joints from it to the tail, from the hoop's height on the mast's axis (weathercheck).
    pub fn hangs(&self) -> (Vec3, Vec<Vec3>) {
        let p = self.drawn();
        let mut out = Vec::new();
        for i in 0..JOINTS {
            out.push(p.at[i]);
        }
        (p.way, out)
    }

    // The swivel, the hoop and the cloth as triangles in the renderer's units. `foot`: the mast's foot there; `high`: the mast's height; `far`:
    // fewer of them, for where it is some pixels.
    pub fn shape(&self, pal: &Pal, foot: Vec3, high: f64, far: bool, b: &mut Batch) {
        let p = self.drawn();
        let top = foot + Vec3::new(0.0, (high as f32 - SINK) * 0.01, 0.0);
        cloth(pal, &p, top, far, b);
        iron(pal, &p, top, far, b);
    }
}

fn filled(hard: f32) -> f32 {
    smooth(70.0, 330.0, hard)
}

// The five bands, bleached by the sun and never washed.
fn dye(pal: &Pal, band: usize) -> Color {
    pal.hex(if band % 2 == 0 { 0x9c6a50 } else { 0x9a968a })
}

fn cloth(pal: &Pal, p: &Pose, top: Vec3, far: bool, b: &mut Batch) {
    // the rings round the chain, without twist from the hoop on
    let mut side = Vec3::new(0.0 - p.way.z, 0.0, p.way.x);
    let step = if far { 2 } else { 1 };
    let mut ring = [[Vec3::ZERO; SIDES]; JOINTS];
    let mut round = [(0.0f32, 0.0f32); SIDES];
    for k in 0..SIDES {
        let a = (k as f32) * (TWO_PI / (SIDES as f32));
        round[k] = (cos(a), sin(a));
    }
    for i in 0..JOINTS {
        let along = if i == 0 { p.way } else { (p.at[(i + 1).min(SEGS)] - p.at[i - 1]).normalized() };
        side = (side - along * along.dot(side)).normalized();
        let up = side.cross(along);
        let f = (i as f32) / (SEGS as f32);
        let r = mix(MOUTH, TAIL, f);
        // the hoop holds it open; farther down only the wind does, and without that it falls flat, in folds
        let open = p.fill.max(1.0 - 3.2 * f).max(0.0);
        let thin = mix(0.30, 1.0, open);
        let wide = (2.0 - thin * thin).sqrt();
        let slack = (1.0 - open) * 0.16;
        let beat = p.fill * 0.09 * f + 0.02 * open * f;
        if i % step != 0 {
            continue;
        }
        let mut k = 0;
        while k < SIDES {
            let a = (k as f32) * (TWO_PI / (SIDES as f32));
            let fold = 1.0 + slack * sin(4.0 * a + 0.9 * (i as f32)) + beat * sin(2.0 * a + p.wave - 7.0 * f) + beat * 0.7 * sin(3.0 * a - 1.0 - 9.0 * f + p.wave);
            let mut q = p.at[i] + (side * (round[k].0 * wide) + up * (round[k].1 * thin)) * (r * fold);
            if i == SEGS {
                q = q + along * (4.0 * jit(77, k as u32) as f32 - 2.0); // the frayed end
            }
            ring[i][k] = q;
            k += step;
        }
    }
    let mut out = [[Vec3::ZERO; SIDES]; JOINTS];
    let mut i = 0;
    while i < JOINTS {
        let mut k = 0;
        while k < SIDES {
            let over = ring[i][(k + step) % SIDES] - ring[i][(k + SIDES - step) % SIDES];
            let down = ring[(i + step).min(SEGS)][k] - ring[i.max(step) - step][k];
            let mut n = over.cross(down).normalized();
            if n.dot(ring[i][k] - p.at[i]) < 0.0 {
                n = n * -1.0;
            }
            out[i][k] = n;
            k += step;
        }
        i += step;
    }
    b.mat = MAT_CLOTH;
    let mut i = 0;
    while i < SEGS {
        let col = dye(pal, i / 2);
        for inner in 0..2 {
            let first = b.positions.len() as u32;
            for j in [i, i + step] {
                let mut k = 0;
                while k < SIDES {
                    // stained in patches, darkest at the seams and at the hem on the hoop
                    let mut c = 0.74 + 0.32 * jit(311 + j as u32, k as u32) as f32;
                    c *= if j == 0 { 0.62 } else if j % 2 == 0 { 0.86 } else { 1.0 };
                    if inner == 1 {
                        c *= 1.25 - 0.03 * (j as f32); // (its light side is in the shadow of the other) what light there is comes in at the mouth and through the cloth
                    }
                    b.add_vertex(top + ring[j][k] * 0.01);
                    b.smooth_normals.push(if inner == 1 { out[j][k] * -1.0 } else { out[j][k] });
                    b.smooth_colors.push(col.scaled(c));
                    k += step;
                }
            }
            let n = (SIDES / step) as u32;
            for k in 0..n {
                let k1 = (k + 1) % n;
                if inner == 0 {
                    b.add_quad(first + k, first + n + k, first + n + k1, first + k1, col);
                } else {
                    b.add_quad(first + k, first + k1, first + n + k1, first + n + k, col);
                }
            }
        }
        i += step;
    }
}

// The sleeve that turns on the mast, the hoop, and the arms from one to the other.
fn iron(pal: &Pal, p: &Pose, top: Vec3, far: bool, b: &mut Batch) {
    b.mat = MAT_PLAIN;
    let steel = pal.hex(0x6b675f);
    let rust = pal.hex(0x6a4531);
    let side = Vec3::new(0.0 - p.way.z, 0.0, p.way.x);
    let up = Vec3::new(0.0, 1.0, 0.0);
    let to = |v: Vec3| -> Vec3 { top + v * 0.01 };
    let n = if far { 6 } else { SIDES };
    let mid = p.way * OUT;
    let rim = |k: usize| -> Vec3 {
        let a = ((k % n) as f32) * (TWO_PI / (n as f32));
        side * cos(a) + up * sin(a)
    };
    // the hoop: a rod of three sides, wide enough to show over the hem
    let corner = |k: usize, q: usize| -> Vec3 {
        let (r, s) = [(2.2, 0.0), (-0.8, 1.7), (-0.8, -1.7)][q % 3];
        to(mid + rim(k) * (MOUTH + r) + p.way * s)
    };
    for k in 0..n {
        let col = if k % 5 == 2 { rust } else { steel };
        for q in 0..3 {
            b.add_tri_pts(corner(k, q), corner(k + 1, q), corner(k + 1, q + 1), col);
            b.add_tri_pts(corner(k, q), corner(k + 1, q + 1), corner(k, q + 1), col);
        }
    }
    link(b, to(up * -17.0), to(up * 16.0), 6.2, 6.2, rust);
    link(b, to(up * 14.0), to(mid + up * MOUTH), 1.5, 1.2, steel);
    link(b, to(up * -14.0), to(mid - up * MOUTH), 1.5, 1.2, steel);
    if !far {
        link(b, to(Vec3::ZERO), to(mid + side * MOUTH), 1.3, 1.1, steel);
        link(b, to(Vec3::ZERO), to(mid - side * MOUTH), 1.3, 1.1, steel);
    }
}

// The mast in its chunk: a concrete foot, a tube in three lengths, each narrower, with a collar where they meet, and the paint of old warning bands.
pub fn mast(b: &mut Batch, pal: &Pal, x: f64, y: f64, base: f64, high: f64) {
    b.mat = MAT_CONCRETE;
    prism(b, x, y, base - 6.0, 17.0, 10.0, 8, true, pal.hex(0x77736a));
    b.mat = MAT_PLAIN;
    let paint = pal.hex(0x8f8c82);
    let worn = pal.hex(0x7c5444);
    let rust = pal.hex(0x5f4233);
    let part = high / 6.0;
    for k in 0..6 {
        let r = 7.0 - 0.8 * ((k / 2) as f64);
        prism(b, x, y, base + (k as f64) * part, r, part, 8, k == 5, if k % 2 == 0 { paint } else { worn });
        if k % 2 == 0 {
            prism(b, x, y, base + (k as f64) * part + if k == 0 { 4.0 } else { -3.0 }, r + 1.6, 6.0, 8, true, rust);
        }
    }
}
