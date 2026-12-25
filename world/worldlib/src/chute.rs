// chute - the parachute as it is seen (docs/design/vehicles.md, V1): a square ram-air canopy of nine cells, about 8 m by 3 m, curved down at
// the ends, with its lines to the shoulders; while it opens a rag, then narrow, then full; after the landing lying on the ground or the water
// downwind of where one came down. All of it is a function of plain numbers (place, way faced, how far open, the toggles, two colours, a
// time), not of `Game`, so that the canopy of another player can be drawn by the same (`far`: a mesh of a few triangles, without lines).
//
// The local frame is the figure's model space in game units (x its left, y up, z forward) with its origin at the hips; `rig` turns it into
// the world. Coordinates of the batch are the renderer's: (x - ox, height, y - oy) / 100.

use fang::batch::{Batch, MAT_PLAIN};
use fang::color::Color;
use fang::math::{sin, cos, Quat, Vec3, PI};

pub const HIP_HIGH: f64 = 30.0; // game units from the feet to the hips, about which the figure and its canopy turn
pub const PAIRS: u8 = 6; // of colours
pub const LIES: f32 = 8.0; // seconds the canopy lies where it came down
const FALLS_IN: f32 = 1.6; // and takes so long to fall together
const ROWS: usize = 6; // of the cloth that lies, from its front edge to the back
const CELLS: usize = 9;
const ARC: f32 = 0.78; // radians from the middle to an end
const RADIUS: f32 = 176.0; // of the arc: the span is then about 248 units, 7.5 m
const HIGH: f32 = 178.0; // game units from the hips to the middle of the wing
const CHORD: f32 = 96.0;
const BANK: f32 = 0.42; // radians leant over at the full turn

// The front, the thickest place, the middle and the back of a cell's section: z in shares of the chord, top and bottom in units.
const Z: [f32; 4] = [0.46, 0.26, -0.1, -0.54];
const TOP: [f32; 4] = [7.0, 15.0, 12.0, 0.4];
const UNDER: [f32; 4] = [-6.0, -4.0, -1.5, -0.4];

#[derive(Clone, Copy)]
pub struct Canopy {
    pub at: [f64; 3], // the jumper's feet: x, y, height, game units
    pub yaw: f32,     // the way the jumper faces (the cameras' heading)
    pub open: f32,    // 0 to 1
    pub tip: f32,     // the posture it is pulled out of (skydive::Dive::tip)
    pub brakes: f32,  // 0 to 1
    pub turn: f32,    // -1 left to 1 right
    pub hue: u8,      // which pair of colours
    pub time: f32,    // seconds, for its breathing
}

fn smooth(t: f32) -> f32 {
    let u = t.max(0.0).min(1.0);
    u * u * (3.0 - 2.0 * u)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

// How far one hangs upright under it, 0 to 1: the canopy swings the jumper up long before it is full.
pub fn hang(open: f32) -> f32 {
    smooth(open * 1.6)
}

// The angle of the body from upright in free fall, forwards: flat on the belly, head down with `tip` 1.
pub fn prone(tip: f32) -> f32 {
    0.5 * PI + 1.2 * tip.max(0.0) - 0.14 * (-tip).max(0.0)
}

// How the canopy leans, in the local frame: into a turn, and back a little with the toggles pulled.
pub fn lean(open: f32, turn: f32, brakes: f32) -> Quat {
    let h = hang(open);
    let roll = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), turn * BANK * h);
    roll.mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), -0.09 * brakes * h))
}

// How the jumper's body is turned in the local frame: as the canopy, and lying forwards as far as it does not hang yet.
pub fn body(open: f32, tip: f32, turn: f32, brakes: f32) -> Quat {
    lean(open, turn, brakes).mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), prone(tip) * (1.0 - hang(open))))
}

// The two colours.
fn colours(hue: u8) -> (Color, Color) {
    match hue % PAIRS {
        0 => (Color::rgb(206, 52, 42), Color::rgb(232, 226, 210)),
        1 => (Color::rgb(36, 84, 178), Color::rgb(236, 190, 44)),
        2 => (Color::rgb(228, 112, 30), Color::rgb(52, 58, 68)),
        3 => (Color::rgb(46, 140, 74), Color::rgb(228, 222, 200)),
        4 => (Color::rgb(122, 60, 158), Color::rgb(240, 148, 46)),
        _ => (Color::rgb(24, 148, 160), Color::rgb(30, 42, 96)),
    }
}

// A quad that is seen from the side `out` points to.
fn face(b: &mut Batch, p: [Vec3; 4], out: Vec3, c: Color) {
    let n = (p[2] - p[0]).cross(p[3] - p[1]);
    if n.dot(out) >= 0.0 {
        b.add_tri_pts(p[0], p[1], p[2], c);
        b.add_tri_pts(p[0], p[2], p[3], c);
    } else {
        b.add_tri_pts(p[0], p[2], p[1], c);
        b.add_tri_pts(p[0], p[3], p[2], c);
    }
}

// The same for an underside: seen from below, and lit as if from above, as the sun comes through the cloth.
fn under(b: &mut Batch, p: [Vec3; 4], out: Vec3, c: Color) {
    face(b, p, out, c);
    let n = b.normals.len();
    b.normals[n - 1] = out.normalized() * -1.0;
    b.normals[n - 2] = out.normalized() * -1.0;
}

// The normals as the triangles wind, for a renderer that culls by them (the software one): it has no light through the cloth.
pub fn as_wound(b: &mut Batch) {
    for t in 0..b.colors.len() {
        let pa = b.positions[b.indices[t * 3] as usize];
        let pb = b.positions[b.indices[t * 3 + 1] as usize];
        let pc = b.positions[b.indices[t * 3 + 2] as usize];
        b.normals[t] = (pb - pa).cross(pc - pa).normalized();
    }
}

// A thin band from a to d, seen from both sides.
fn line(b: &mut Batch, a: Vec3, d: Vec3, wide: f32, c: Color) {
    let way = d - a;
    let mut side = way.cross(Vec3::new(0.62, 0.0, 0.78));
    if side.length_sq() < 1.0e-10 {
        side = Vec3::new(1.0, 0.0, 0.0);
    }
    let s = side.normalized() * (wide * 0.5);
    let n = way.cross(s);
    face(b, [a - s, a + s, d + s, d - s], n, c);
    face(b, [a - s, a + s, d + s, d - s], n * -1.0, c);
}

// The shape in the local frame: how the canopy is at a moment.
struct Shape {
    span: f32,
    chord: f32,
    up: f32,
    rag: f32,
    left: f32,
    right: f32,
    time: f32,
}

fn shape(open: f32, brakes: f32, turn: f32, time: f32) -> Shape {
    let e = open.max(0.0).min(1.0);
    let span = if e < 0.3 { 0.07 + 0.55 * e } else { mix(0.235, 1.0, smooth((e - 0.3) / 0.7)) };
    let chord = mix(0.45, 1.0, smooth(e * 1.3));
    let up = mix(52.0, HIGH, smooth(e * 1.8));
    Shape { span: span, chord: chord, up: up, rag: 1.0 - e, left: brakes.max(-turn).max(0.0), right: brakes.max(turn).max(0.0), time: time }
}

impl Shape {
    // A point of the wing: `across` -1 (right end) to 1 (left end), station 0 (front) to 3 (back), `top` or underside. `swell` puffs it.
    fn point(&self, across: f32, station: usize, top: bool, swell: f32) -> Vec3 {
        let a = across * ARC;
        let (s, c) = (sin(a), cos(a));
        let breathe = 1.0 + 0.1 * sin(self.time * 2.3 + across * 4.0);
        let mut thick = if top { TOP[station] * swell * breathe } else { UNDER[station] };
        thick *= self.chord * (0.3 + 0.7 * self.span); // gathered up, the cells have no room to stand out
        // the toggles bring the back edge down, on the side that is pulled
        let pull = mix(self.right, self.left, smooth((across + 0.35) / 0.7));
        let droop = if station == 3 { 36.0 } else if station == 2 { 9.0 } else { 0.0 };
        thick -= droop * pull * (0.4 + 0.6 * across.abs());
        if station == 3 {
            thick += 1.4 * sin(self.time * 8.7 + across * 11.0);
        }
        let x = RADIUS * s * self.span;
        let y = self.up - RADIUS * (1.0 - c) * (0.35 + 0.65 * self.span);
        let z = Z[station] * CHORD * self.chord;
        let mut p = Vec3::new(x + s * thick, y + c * thick - z * 0.05, z);
        if self.rag > 0.001 {
            // (slowly along the span: neighbours go together, so that it writhes as cloth and does not stand up in spikes)
            let k = across * 1.6 + (station as f32) * 0.8 + if top { 0.0 } else { 0.25 };
            let amp = 8.0 * self.rag;
            p = p + Vec3::new(sin(self.time * 17.0 + k * 2.1), sin(self.time * 23.0 + k * 3.3), sin(self.time * 19.0 + k * 1.3)) * amp;
        }
        p
    }
}

// The canopy over a jumper who has pulled it, and its lines.
pub fn canopy(c: &Canopy, ox: f64, oy: f64, far: bool, b: &mut Batch) {
    b.mat = MAT_PLAIN;
    let hips = Vec3::new(((c.at[0] - ox) * 0.01) as f32, ((c.at[2] + HIP_HIGH) * 0.01) as f32, ((c.at[1] - oy) * 0.01) as f32);
    let yaw = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), c.yaw + PI);
    let wing = yaw.mul(lean(c.open, c.turn, c.brakes));
    let jumper = yaw.mul(body(c.open, c.tip, c.turn, c.brakes));
    let w = |p: Vec3| -> Vec3 { hips + wing.rotate(p * 0.01) };
    let j = |p: Vec3| -> Vec3 { hips + jumper.rotate(p * 0.01) };
    let out = |v: Vec3| -> Vec3 { wing.rotate(v) };
    let sh = shape(c.open, c.brakes, c.turn, c.time);
    let (one, two) = colours(c.hue);
    let across = |i: f32| -> f32 { i / (CELLS as f32) * 2.0 - 1.0 };
    let halves: usize = if far { 1 } else { 2 };
    let step: usize = if far { 3 } else { 1 };
    for cell in 0..CELLS {
        let col = if cell % 2 == 0 { one } else { two };
        for h in 0..halves {
            let (u0, u1) = (across(cell as f32 + (h as f32) / (halves as f32)), across(cell as f32 + ((h + 1) as f32) / (halves as f32)));
            // the cells stand up between their ribs
            let (s0, s1) = if far { (1.1, 1.1) } else if h == 0 { (0.85, 1.3) } else { (1.3, 0.85) };
            let up = out(Vec3::new(sin(u0 * ARC), cos(u0 * ARC), 0.0));
            let mut k = 0;
            while k < 3 {
                let n = k + step;
                face(b, [w(sh.point(u0, k, true, s0)), w(sh.point(u1, k, true, s1)), w(sh.point(u1, n, true, s1)), w(sh.point(u0, n, true, s0))], up, col);
                under(b, [w(sh.point(u0, k, false, 1.0)), w(sh.point(u1, k, false, 1.0)), w(sh.point(u1, n, false, 1.0)), w(sh.point(u0, n, false, 1.0))], up * -1.0, col.scaled(0.72));
                k = n;
            }
            // the mouth of the cell, open to the wind: dark inside
            let ahead = out(Vec3::new(0.0, 0.0, 1.0));
            face(b, [w(sh.point(u0, 0, true, s0)), w(sh.point(u1, 0, true, s1)), w(sh.point(u1, 0, false, 1.0)), w(sh.point(u0, 0, false, 1.0))], ahead, col.scaled(0.3));
        }
    }
    // the ends
    for e in 0..2 {
        let u = if e == 0 { -1.0 } else { 1.0 };
        let side = out(Vec3::new(u, 0.0, 0.0));
        let mut k = 0;
        while k < 3 {
            let n = k + step;
            face(b, [w(sh.point(u, k, true, 0.85)), w(sh.point(u, n, true, 0.85)), w(sh.point(u, n, false, 1.0)), w(sh.point(u, k, false, 1.0))], side, one.scaled(0.9));
            k = n;
        }
    }
    if far {
        return;
    }
    // a riser at each shoulder, and from it the lines to every other rib, front and back, and to the back edge the brake line
    let cord = Color::rgb(46, 48, 54);
    let strap = Color::rgb(34, 36, 40);
    for side in 0..2 {
        let s = if side == 0 { 1.0 } else { -1.0 };
        let shoulder = j(Vec3::new(7.0 * s, 17.0, 3.0));
        let ring = w(Vec3::new(10.0 * s * sh.span.max(0.4), 46.0, 2.0));
        line(b, shoulder, ring, 0.022, strap);
        for k in 0..3 {
            let u = s * across((CELLS - 2 * k) as f32);
            line(b, ring, w(sh.point(u, 1, false, 1.0)), 0.008, cord);
            line(b, ring, w(sh.point(u, 2, false, 1.0)), 0.008, cord);
        }
        line(b, ring, w(sh.point(s * across(7.5), 3, false, 1.0)), 0.008, cord);
        line(b, ring, w(sh.point(s * across(5.5), 3, false, 1.0)), 0.008, cord);
    }
}

// Where the canopy comes down: the landing, the way it blows (a unit vector over the ground, x and y), and what it lies on.
#[derive(Clone, Copy)]
pub struct Fallen {
    pub at: [f64; 3], // where one came down, game units
    pub yaw: f32,
    pub wind: (f64, f64),
    pub since: f32, // seconds since the landing
    pub hue: u8,
}

fn chance(a: usize, b: usize) -> f32 {
    let h = ((a as u32).wrapping_mul(0x9e3779b1) ^ (b as u32).wrapping_mul(0x85ebca6b)).wrapping_mul(0xc2b2ae35);
    ((h >> 16) as f32) / 65536.0
}

// The canopy after the landing: it falls together downwind and lies there. `floor`: the height of the ground or the water at (x, y).
pub fn fallen(f: &Fallen, floor: &dyn Fn(f64, f64) -> f64, ox: f64, oy: f64, far: bool, b: &mut Batch) {
    if f.since < 0.0 || f.since >= LIES {
        return;
    }
    b.mat = MAT_PLAIN;
    let t = smooth(f.since / FALLS_IN);
    let gone = smooth((f.since - (LIES - 0.6)) / 0.6); // at the last it is pulled in
    let yaw = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), f.yaw + PI);
    let sh = shape(1.0, 0.0, 0.0, f.since);
    let (one, two) = colours(f.hue);
    let (dx, dy) = f.wind;
    let to = |x: f64, y: f64, h: f64| -> Vec3 { Vec3::new(((x - ox) * 0.01) as f32, (h * 0.01) as f32, ((y - oy) * 0.01) as f32) };
    // a point of the cloth: `i` across, two to a cell, and `row` from the front (0) to the back
    let cloth = |i: usize, row: usize| -> Vec3 {
        let u = (i as f32) / ((2 * CELLS) as f32) * 2.0 - 1.0;
        // where it was over the landing,
        let fly = yaw.rotate(sh.point(u, row / 2, true, 1.0));
        let from = (f.at[0] + fly.x as f64, f.at[1] + fly.z as f64, f.at[2] + HIP_HIGH + fly.y as f64);
        // and where it lies: across the wind, its front edge nearest, rumpled
        let v = (row as f32) / (ROWS as f32);
        let along = (85.0 + 92.0 * v + 9.0 * sin(u * 5.0 + 1.0) + 7.0 * (chance(i, row) - 0.5)) as f64;
        let aside = (u * 104.0 + 8.0 * sin(v * 5.0 + u * 3.0) + 6.0 * (chance(row, i + 11) - 0.5)) as f64;
        let (x, y) = (f.at[0] + dx * along - dy * aside, f.at[1] + dy * along + dx * aside);
        // low folds that run from the front to the back, no two the same, and flat at the edges
        let edge = ((1.0 - u.abs()) * 5.0).min(1.0) * (4.0 * v * (1.0 - v) + 0.35).min(1.0);
        let fold = (5.0 + 4.0 * sin(u * 17.0 + v * 2.2) + 3.0 * sin(u * 31.0 - v * 4.0) + 3.0 * chance(i + 23, row)) * edge;
        let h = floor(x, y) + 2.0 + fold.max(0.0) as f64;
        let k = t as f64;
        let billow = 34.0 * (sin(t * PI) as f64) * (1.0 - 0.9 * v as f64);
        let p = (from.0 + (x - from.0) * k, from.1 + (y - from.1) * k, from.2 + (h - from.2) * k + billow);
        let g = gone as f64;
        to(p.0 + (f.at[0] - p.0) * g, p.1 + (f.at[1] - p.1) * g, p.2)
    };
    let (wide, step): (usize, usize) = if far { (2, ROWS) } else { (1, 1) };
    let mut i = 0;
    while i < 2 * CELLS {
        let col = if (i / 2) % 2 == 0 { one } else { two };
        let mut k = 0;
        while k < ROWS {
            let n = k + step;
            let q = [cloth(i, k), cloth(i + wide, k), cloth(i + wide, n), cloth(i, n)];
            // both sides: it is seen from below while it comes down
            face(b, q, Vec3::new(0.0, 1.0, 0.0), col);
            face(b, q, Vec3::new(0.0, -1.0, 0.0), col.scaled(0.75));
            k = n;
        }
        i += wide;
    }
    if far {
        return;
    }
    let cord = Color::rgb(46, 48, 54);
    let harness = to(f.at[0] + dx * 8.0, f.at[1] + dy * 8.0, floor(f.at[0] + dx * 8.0, f.at[1] + dy * 8.0) + 3.0 + 40.0 * ((1.0 - t) as f64));
    for k in 0..4 {
        line(b, harness, cloth(2 + 4 * k + k / 2, 1), 0.007, cord);
    }
}
