// carbody - the cars of the richer look (Pal::rich): a body with shape in place of carmodel's boxes, for the same footprint (180 x 90),
// roof height (57) and wheel places, so that nothing the game's rules know of a car changes. Bone 0 is the body and bones 1 to 4 the
// wheels, as in carmodel::car_mesh, so the same code bakes, skins, steers and turns it.
//
// Six shapes in two sizes of detail. The shape and whether the car is old come from draws parkedcars.rs has always made (variant):
// a sedan in the game may look like a hatchback or an estate here and a pickup like a van, never anything longer, wider or taller.
// The far mesh has the same outline, colours and windows and leaves out what is smaller than a pixel from 60 m away.
//
// Built in car units (x forward, +y the driver's side, z up); a triangle is wound by the way it has to face (`out`). The glass is one
// layer: look.frag lets the inside show through it, so the inside is modelled and everything in it faces the windows.

use fang::batch::MAT_PLAIN;
use crate::mats::{MAT_CARGLASS, MAT_CARPAINT, MAT_ENAMEL, MAT_GLASS, MAT_LIT, MAT_TAILLAMP};
use fang::color::Color;
use fang::math::{cos, sin, Vec3, TWO_PI};
use fang::skin::SkinMesh;

use crate::carmodel::{bone_rest, paint_colour, AMBULANCE, PAINTS, PICKUP, POLICE, SPORTS, SUV, TRUCK, WHEEL_R, WHEEL_X};

pub const BODY_SEDAN: u8 = 0; // the first three are carmodel's styles
pub const BODY_PICKUP: u8 = 1;
pub const BODY_POLICE: u8 = 2;
pub const BODY_HATCH: u8 = 3;
pub const BODY_ESTATE: u8 = 4;
pub const BODY_VAN: u8 = 5;
pub const BODY_SPORTS: u8 = 6;
pub const BODY_SUV: u8 = 7;
pub const BODY_TRUCK: u8 = 8;
pub const BODY_AMBULANCE: u8 = 9;
pub const WORN: u8 = 16; // added to a shape: an old car
pub const LOOKS: usize = 32; // shapes and wear: variant() is below this
pub const BURNT: u8 = PAINTS as u8; // the paint of a burnt shell, after the real ones

const TYRELESS: f32 = 0.66; // of a wheel is left when the tyre has burnt off: the car stands lower on its rims

pub fn look_for_style(style: u8) -> u8 {
    match style {
        PICKUP => BODY_PICKUP,
        POLICE => BODY_POLICE,
        SPORTS => BODY_SPORTS,
        SUV => BODY_SUV,
        TRUCK => BODY_TRUCK,
        AMBULANCE => BODY_AMBULANCE,
        _ => BODY_SEDAN,
    }
}

pub fn body_name(look: u8) -> &'static str {
    match look % WORN {
        BODY_SEDAN => "SEDAN",
        BODY_PICKUP => "PICKUP",
        BODY_POLICE => "POLICE",
        BODY_HATCH => "HATCH",
        BODY_ESTATE => "ESTATE",
        BODY_VAN => "VAN",
        BODY_SPORTS => "SPORTS",
        BODY_SUV => "SUV",
        BODY_TRUCK => "TRUCK",
        BODY_AMBULANCE => "AMBULANCE",
        _ => "CAR",
    }
}

const WORN_SHARE: f64 = 0.28;
const SILL: f32 = 11.0; // the underside of the body between the wheels
const AXLE: f32 = WHEEL_R as f32;
const ARCH_R: f32 = 17.3;
const TYRE_HALF: f32 = 3.6; // half the tyre's width: with the rim on it, its face is at the car's side, y 45
const CAB_W: f32 = 39.0; // half widths of the cabin at the belt and at the roof: narrower than the body, leaning in
const ROOF_W: f32 = 32.0;
const ROOF_Z: f32 = 57.0;
const WELL_Y: f32 = 33.0; // the back wall of a wheel well
const FLOOR: f32 = 17.0; // of the inside

// The colour a braking car's tail lamps take (cardraw).
pub fn brake_red() -> Color {
    Color::rgb(220, 32, 38)
}

// What a parked car looks like, from two draws it has had since before there was a look: the one that made it a sedan or a pickup
// (`share` of them sedans) and the one that chose its paint.
pub fn variant(style: u8, style_draw: f64, share: f64, paint_draw: f64) -> u8 {
    let body = if style == PICKUP {
        let denom = (1.0 - share).max(0.0001);
        if (style_draw - share) / denom < 0.66 { BODY_PICKUP } else { BODY_VAN }
    } else if style == 0 {
        let v = style_draw / share.max(0.0001);
        if v < 0.5 { BODY_SEDAN } else if v < 0.76 { BODY_HATCH } else { BODY_ESTATE }
    } else {
        look_for_style(style)
    };
    if body == BODY_POLICE || body == BODY_AMBULANCE {
        return body;
    }
    let p = paint_draw * (PAINTS as f64);
    if p - p.floor() < WORN_SHARE { body + WORN } else { body }
}

// ---------------------------------------------------------------- the shapes

struct Shape {
    top: Vec<(f32, f32)>, // the belt line from tail to nose: (x, height); bonnet and boot lie on it
    cab: [f32; 4],        // x of the cabin's rear at the belt, rear at the roof, front at the roof, front at the belt
    panes: Vec<(f32, f32, u8)>, // the side of the cabin from the back: from u to u (0 to 1), and what it is (P_*)
    doors: Vec<f32>,      // the x of the cuts between doors
    bed: bool,
    box_rear: bool,
    roof_z: f32,
}

const P_PAINT: u8 = 0;
const P_GLASS: u8 = 1;
const P_BLACK: u8 = 2;

fn shape(body: u8) -> Shape {
    if body == BODY_PICKUP {
        return Shape {
            top: vec![(-88.0, 33.0), (-86.0, 35.0), (-20.0, 35.0), (40.0, 35.0), (66.0, 33.0), (82.0, 30.0), (88.0, 26.0)],
            cab: [-20.0, -16.0, 16.0, 40.0],
            panes: vec![(0.0, 0.09, P_PAINT), (0.09, 0.93, P_GLASS), (0.93, 1.0, P_PAINT)],
            doors: vec![33.0, -12.0],
            bed: true,
            box_rear: false,
            roof_z: ROOF_Z,
        };
    }
    if body == BODY_VAN {
        return Shape {
            top: vec![(-88.0, 34.0), (-84.0, 35.0), (-20.0, 35.0), (54.0, 34.0), (74.0, 30.0), (84.0, 27.0), (88.0, 23.0)],
            cab: [-87.0, -82.0, 30.0, 56.0],
            panes: vec![(0.0, 0.06, P_PAINT), (0.06, 0.34, P_PAINT), (0.34, 0.36, P_BLACK), (0.36, 0.62, P_GLASS), (0.62, 0.66, P_BLACK), (0.66, 0.95, P_GLASS), (0.95, 1.0, P_PAINT)],
            doors: vec![38.0, 6.0, -36.0],
            bed: false,
            box_rear: false,
            roof_z: ROOF_Z,
        };
    }
    if body == BODY_SPORTS {
        return Shape {
            top: vec![(-88.0, 30.0), (-82.0, 33.0), (-58.0, 33.0), (-24.0, 32.0), (28.0, 30.5), (62.0, 27.5), (84.0, 23.0), (88.0, 19.5)],
            cab: [-54.0, -28.0, 8.0, 32.0],
            panes: vec![(0.0, 0.14, P_PAINT), (0.14, 0.44, P_GLASS), (0.44, 0.50, P_BLACK), (0.50, 0.94, P_GLASS), (0.94, 1.0, P_PAINT)],
            doors: vec![26.0, -18.0],
            bed: false,
            box_rear: false,
            roof_z: 50.0,
        };
    }
    if body == BODY_SUV {
        return Shape {
            top: vec![(-88.0, 35.0), (-84.0, 37.0), (-20.0, 37.0), (42.0, 36.5), (68.0, 34.0), (84.0, 31.0), (88.0, 27.0)],
            cab: [-82.0, -76.0, 14.0, 38.0],
            panes: vec![(0.0, 0.06, P_PAINT), (0.06, 0.28, P_GLASS), (0.28, 0.33, P_BLACK), (0.33, 0.58, P_GLASS), (0.58, 0.63, P_BLACK), (0.63, 0.94, P_GLASS), (0.94, 1.0, P_PAINT)],
            doors: vec![32.0, -4.0, -38.0],
            bed: false,
            box_rear: false,
            roof_z: 61.0,
        };
    }
    if body == BODY_TRUCK {
        return Shape {
            top: vec![(-88.0, 26.0), (14.0, 26.0), (16.0, 36.0), (74.0, 36.0), (84.0, 32.0), (88.0, 26.0)],
            cab: [16.0, 22.0, 56.0, 76.0],
            panes: vec![(0.0, 0.08, P_PAINT), (0.08, 0.92, P_GLASS), (0.92, 1.0, P_PAINT)],
            doors: vec![68.0, 22.0],
            bed: false,
            box_rear: true,
            roof_z: 59.0,
        };
    }
    if body == BODY_AMBULANCE {
        return Shape {
            top: vec![(-88.0, 26.0), (12.0, 26.0), (14.0, 36.0), (72.0, 36.0), (84.0, 32.0), (88.0, 26.0)],
            cab: [14.0, 20.0, 54.0, 74.0],
            panes: vec![(0.0, 0.08, P_PAINT), (0.08, 0.92, P_GLASS), (0.92, 1.0, P_PAINT)],
            doors: vec![66.0, 20.0],
            bed: false,
            box_rear: true,
            roof_z: 59.0,
        };
    }
    let top = vec![(-88.0, 31.0), (-85.0, 34.5), (-56.0, 35.5), (-30.0, 35.0), (34.0, 34.0), (62.0, 31.5), (83.0, 28.0), (88.0, 24.0)];
    if body == BODY_HATCH {
        return Shape {
            top: top,
            cab: [-82.0, -64.0, 12.0, 36.0],
            panes: vec![(0.0, 0.13, P_PAINT), (0.13, 0.47, P_GLASS), (0.47, 0.53, P_BLACK), (0.53, 0.95, P_GLASS), (0.95, 1.0, P_PAINT)],
            doors: vec![31.0, -8.0, -37.0],
            bed: false,
            box_rear: false,
            roof_z: ROOF_Z,
        };
    }
    if body == BODY_ESTATE {
        return Shape {
            top: top,
            cab: [-87.0, -78.0, 12.0, 36.0],
            panes: vec![(0.0, 0.06, P_PAINT), (0.06, 0.27, P_GLASS), (0.27, 0.31, P_BLACK), (0.31, 0.57, P_GLASS), (0.57, 0.62, P_BLACK), (0.62, 0.95, P_GLASS), (0.95, 1.0, P_PAINT)],
            doors: vec![31.0, -8.0, -37.0],
            bed: false,
            box_rear: false,
            roof_z: ROOF_Z,
        };
    }
    Shape {
        top: top,
        cab: [-58.0, -38.0, 12.0, 36.0],
        panes: vec![(0.0, 0.17, P_PAINT), (0.17, 0.46, P_GLASS), (0.46, 0.53, P_BLACK), (0.53, 0.94, P_GLASS), (0.94, 1.0, P_PAINT)],
        doors: vec![31.0, -8.0, -37.0],
        bed: false,
        box_rear: false,
        roof_z: ROOF_Z,
    }
}

// Where the figure of one who sits at `place` (fleet.rs: 0 at the wheel, 1 beside him, 2 and 3 behind) is put, in the car's space (x
// ahead, y to the driver's side, z up): on the seats that `inside` builds, but sunk into them far enough that his head stays under the
// roof, as a standing figure is large for these cabins. None: that body has no such seat that can be seen.
pub fn seat_at(look: u8, place: u8) -> Option<[f32; 3]> {
    let s = shape(look % WORN);
    let y = if place == 0 || place == 2 { 18.0 } else { -18.0 };
    let z = s.roof_z - 39.0;
    if place < 2 {
        let front = s.cab[3] - 2.0;
        let sx = if s.bed { -6.0 } else if s.box_rear { s.cab[0] + 18.0 } else if front > 45.0 { 22.0 } else { 0.0 };
        return Some([sx + 5.5, y, z]);
    }
    if s.bed || s.box_rear || place > 3 {
        return None;
    }
    let bx = if s.cab[0] > -70.0 { s.cab[0] + 17.0 } else { -48.0 };
    Some([bx + 5.5, y, z])
}

fn belt(s: &Shape, x: f32) -> f32 {
    let n = s.top.len();
    if x <= s.top[0].0 {
        return s.top[0].1;
    }
    for i in 1..n {
        let a = s.top[i - 1];
        let b = s.top[i];
        if x <= b.0 {
            return a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0);
        }
    }
    s.top[n - 1].1
}

// ---------------------------------------------------------------- the builder

type P = [f32; 3]; // x, y, z in car units

fn p(x: f32, y: f32, z: f32) -> P {
    [x, y, z]
}

fn lerp(a: P, b: P, t: f32) -> P {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn fang_pos(a: P) -> Vec3 {
    Vec3::new(a[0] * 0.01, a[2] * 0.01, a[1] * 0.01)
}

struct Build {
    m: SkinMesh,
    bone: usize,
}

impl Build {
    fn vertex(&mut self, v: Vec3) -> u32 {
        let l = v.length();
        if l > self.m.radius {
            self.m.radius = l;
        }
        // a wheel's vertices are given about its centre already
        self.m.positions.push(v);
        self.m.bones.push(self.bone as u32);
        (self.m.positions.len() - 1) as u32
    }

    fn tri(&mut self, a: P, b: P, c: P, out: P, col: Color) {
        let va = fang_pos(a);
        let vb = fang_pos(b);
        let vc = fang_pos(c);
        let n = (vb - va).cross(vc - va);
        if n.length_sq() < 1.0e-12 {
            return;
        }
        let ia = self.vertex(va);
        let ib = self.vertex(vb);
        let ic = self.vertex(vc);
        if n.dot(fang_pos(out)) >= 0.0 {
            self.m.add_tri(ia, ib, ic, col);
        } else {
            self.m.add_tri(ia, ic, ib, col);
        }
    }

    // a, b, c, d in order round the face
    fn quad(&mut self, a: P, b: P, c: P, d: P, out: P, col: Color) {
        self.tri(a, b, c, out, col);
        self.tri(a, c, d, out, col);
    }

    // A box without its underside.
    fn cube(&mut self, x0: f32, x1: f32, y0: f32, y1: f32, z0: f32, z1: f32, col: Color) {
        self.quad(p(x0, y0, z1), p(x1, y0, z1), p(x1, y1, z1), p(x0, y1, z1), p(0.0, 0.0, 1.0), col);
        self.quad(p(x0, y0, z0), p(x1, y0, z0), p(x1, y0, z1), p(x0, y0, z1), p(0.0, -1.0, 0.0), col);
        self.quad(p(x0, y1, z0), p(x1, y1, z0), p(x1, y1, z1), p(x0, y1, z1), p(0.0, 1.0, 0.0), col);
        self.quad(p(x0, y0, z0), p(x0, y1, z0), p(x0, y1, z1), p(x0, y0, z1), p(-1.0, 0.0, 0.0), col);
        self.quad(p(x1, y0, z0), p(x1, y1, z0), p(x1, y1, z1), p(x1, y0, z1), p(1.0, 0.0, 0.0), col);
    }

    // A flat rectangle across the car at x, facing +x (dir 1) or -x: y from y0 to y1, height z0 to z1.
    fn plate(&mut self, x: f32, y0: f32, y1: f32, z0: f32, z1: f32, dir: f32, col: Color) {
        self.quad(p(x, y0, z0), p(x, y1, z0), p(x, y1, z1), p(x, y0, z1), p(dir, 0.0, 0.0), col);
    }
}

// The colours of one car.
#[derive(Clone, Copy)]
struct Paint {
    body: Color,
    mat: u8,
    trim: Color,  // black plastic
    dark: Color,  // wheel wells and the underside
    chrome: Color,
    seat: Color,
    inside: Color,
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::rgb(part(a.r, b.r, t), part(a.g, b.g, t), part(a.b, b.b, t))
}

fn part(x: u8, y: u8, t: f32) -> u8 {
    ((x as f32) + ((y as f32) - (x as f32)) * t) as u8
}

// The paints of the look: muted, grounded automotive finishes that sit naturally under daylight.
fn rich_paint(paint: u8) -> Color {
    match paint {
        0 => Color::rgb(118, 42, 42),
        1 => Color::rgb(54, 78, 108),
        2 => Color::rgb(48, 76, 62),
        3 => Color::rgb(174, 162, 134),
        4 => Color::rgb(168, 173, 178),
        5 => Color::rgb(44, 47, 52),
        6 => Color::rgb(96, 84, 78),
        7 => Color::rgb(142, 82, 48),
        _ => paint_colour(paint),
    }
}

fn paints(body: u8, paint: u8, worn: bool) -> Paint {
    let police = body == BODY_POLICE;
    let amb = body == BODY_AMBULANCE;
    let mut c = if police { Color::rgb(192, 194, 188) } else if amb { Color::rgb(194, 194, 186) } else { rich_paint(paint) };
    let mut mat = MAT_CARPAINT;
    if worn {
        c = mix(c, Color::rgb(132, 124, 112), 0.42);
        mat = MAT_PLAIN;
    }
    let warm = paint == 0 || paint == 3 || paint == 7 || paint == 2;
    Paint {
        body: c,
        mat: mat,
        trim: Color::rgb(32, 34, 38),
        dark: Color::rgb(20, 21, 24),
        chrome: if worn { Color::rgb(122, 118, 112) } else { Color::rgb(164, 168, 174) },
        seat: if warm { Color::rgb(116, 104, 90) } else { Color::rgb(82, 88, 96) },
        inside: Color::rgb(44, 46, 52),
    }
}

// ---------------------------------------------------------------- burnt out

// What a fire leaves of a car's mesh, this one's or carmodel's: no glass and no lamps, the paint black with rust come through in patches,
// and the tyres gone, so that it sits on its rims.
pub fn burn(m: &mut SkinMesh) {
    let down = (WHEEL_R as f32) * (1.0 - TYRELESS) * 0.01;
    for i in 0..m.positions.len() {
        let q = m.positions[i];
        m.positions[i] = if m.bones[i] == 0 { Vec3::new(q.x, q.y - down, q.z) } else { Vec3::new(q.x * TYRELESS, q.y * TYRELESS - down, q.z) };
    }
    let mut keep = 0;
    for t in 0..m.colors.len() {
        if m.mats[t] == MAT_CARGLASS || m.mats[t] == MAT_GLASS {
            continue;
        }
        let k = [m.indices[t * 3], m.indices[t * 3 + 1], m.indices[t * 3 + 2]];
        let bone = m.bones[k[0] as usize] as usize;
        let c = (m.positions[k[0] as usize] + m.positions[k[1] as usize] + m.positions[k[2] as usize]) * (1.0 / 3.0) + bone_rest(bone);
        // patches about half a metre across; more rust on what lies flat
        let cell = |v: f32| (v * 3.3 + 40.0) as u32;
        let h = cell(c.x).wrapping_mul(73856093) ^ cell(c.y).wrapping_mul(19349663) ^ cell(c.z).wrapping_mul(83492791);
        let h = (h >> 7) % 16;
        let col = if bone != 0 {
            Color::rgb(84, 60, 48)
        } else if h < 4 {
            Color::rgb(124, 72, 42)
        } else if h < 7 {
            Color::rgb(92, 56, 40)
        } else if h < 10 {
            Color::rgb(86, 81, 77)
        } else {
            Color::rgb(48, 44, 41)
        };
        for j in 0..3 {
            m.indices[keep * 3 + j] = k[j];
        }
        m.colors[keep] = col;
        m.mats[keep] = MAT_PLAIN;
        keep += 1;
    }
    m.colors.truncate(keep);
    m.mats.truncate(keep);
    m.indices.truncate(keep * 3);
}

// ---------------------------------------------------------------- from very far

// A car for afar.rs, from 200 m on, where it is 25 pixels long and less: the profile, the windows and the wheels of car_mesh in some 80
// triangles, all of it bone 0. `rich`: in the paints of this look, else in carmodel's.
pub fn speck(look: u8, paint: u8, rich: bool) -> SkinMesh {
    let body = look % WORN;
    let s = shape(body);
    let mut c = paints(body, paint, look >= WORN);
    if !rich && body != BODY_POLICE && body != BODY_AMBULANCE {
        c.body = paint_colour(paint);
    }
    let glass = Color::rgb(46, 56, 64);
    let boxed = s.box_rear;
    let mut b = Build { m: SkinMesh::new(), bone: 0 };
    // the flanks and the top of the lower body, along the belt line
    let mut line: Vec<(f32, f32)> = Vec::new();
    for q in s.top.iter() {
        if line.last().map_or(true, |l: &(f32, f32)| q.0 - l.0 > 5.0 || q.0 == 88.0) {
            line.push(*q);
        }
    }
    b.m.mat = c.mat;
    for k in 1..line.len() {
        let (a, e) = (line[k - 1], line[k]);
        b.quad(p(a.0, -40.0, a.1), p(e.0, -40.0, e.1), p(e.0, 40.0, e.1), p(a.0, 40.0, a.1), p(0.0, 0.0, 1.0), c.body);
        for side in [-1.0f32, 1.0] {
            b.quad(p(a.0, side * 44.0, SILL), p(e.0, side * 44.0, SILL), p(e.0, side * 40.0, e.1), p(a.0, side * 40.0, a.1), p(0.0, side, 0.2), c.body);
        }
    }
    let (tail, nose) = (belt(&s, -88.0), belt(&s, 88.0));
    b.plate(88.0, -41.0, 41.0, SILL, nose, 1.0, c.body);
    b.plate(-88.0, -41.0, 41.0, SILL, tail, -1.0, c.body);
    b.m.mat = MAT_PLAIN;
    b.plate(88.4, -40.0, 40.0, 9.5, 16.0, 1.0, c.trim);
    b.plate(-88.4, -40.0, 40.0, 9.5, 16.0, -1.0, c.trim);
    for side in [-1.0f32, 1.0] {
        for w in [-1.0f32, 1.0] {
            let (x, y) = (w * WHEEL_X as f32, side * 45.0);
            b.quad(p(x - 9.0, y, 0.5), p(x + 9.0, y, 0.5), p(x + 14.0, y, 13.0), p(x - 14.0, y, 13.0), p(0.0, side, 0.0), c.dark);
            b.quad(p(x - 14.0, y, 13.0), p(x + 14.0, y, 13.0), p(x + 9.0, y, 26.0), p(x - 9.0, y, 26.0), p(0.0, side, 0.0), c.dark);
        }
        let (y0, y1) = ((side * 24.0).min(side * 38.0), (side * 24.0).max(side * 38.0));
        b.m.mat = MAT_CARPAINT + MAT_LIT;
        b.plate(88.6, y0, y1, 17.5, nose - 1.5, 1.0, Color::rgb(228, 222, 196));
        b.m.mat = MAT_TAILLAMP;
        if !boxed {
            b.plate(-88.6, y0, y1, tail - 9.0, tail - 1.5, -1.0, Color::rgb(136, 20, 24));
        }
        b.m.mat = MAT_PLAIN;
    }
    // the cabin: its sides pane by pane (black counts as glass), its ends, its roof
    let at = |u: f32, side: f32, up: bool| {
        let x = if up { s.cab[1] + (s.cab[2] - s.cab[1]) * u } else { s.cab[0] + (s.cab[3] - s.cab[0]) * u };
        p(x, side * if up { ROOF_W } else { CAB_W }, if up { s.roof_z } else { belt(&s, x) - 0.5 })
    };
    let mut panes: Vec<(f32, f32, bool)> = Vec::new();
    for q in s.panes.iter() {
        let clear = q.2 != P_PAINT;
        match panes.last_mut() {
            Some(l) if l.2 == clear => l.1 = q.1,
            _ => panes.push((q.0, q.1, clear)),
        }
    }
    for side in [-1.0f32, 1.0] {
        for q in panes.iter() {
            b.m.mat = if q.2 { MAT_CARPAINT } else { c.mat };
            b.quad(at(q.0, side, false), at(q.1, side, false), at(q.1, side, true), at(q.0, side, true), p(0.0, side, 0.3), if q.2 { glass } else { c.body });
        }
    }
    b.m.mat = MAT_CARPAINT;
    b.quad(at(1.0, -1.0, false), at(1.0, 1.0, false), at(1.0, 1.0, true), at(1.0, -1.0, true), p(1.0, 0.0, 0.5), glass);
    b.quad(at(0.0, -1.0, false), at(0.0, 1.0, false), at(0.0, 1.0, true), at(0.0, -1.0, true), p(-1.0, 0.0, 0.5), if boxed { c.body } else { glass });
    b.m.mat = c.mat;
    b.quad(at(0.0, -1.0, true), at(1.0, -1.0, true), at(1.0, 1.0, true), at(0.0, 1.0, true), p(0.0, 0.0, 1.0), c.body);
    b.m.mat = MAT_ENAMEL;
    if body == BODY_TRUCK {
        b.cube(-87.0, 12.0, -43.5, 43.5, 24.0, 74.0, Color::rgb(178, 180, 176));
    } else if body == BODY_AMBULANCE {
        b.cube(-87.0, 10.0, -43.5, 43.5, 24.0, 72.0, Color::rgb(194, 194, 186));
        for side in [-1.0f32, 1.0] {
            b.quad(p(-86.0, side * 44.2, 32.0), p(9.0, side * 44.2, 32.0), p(9.0, side * 44.2, 37.5), p(-86.0, side * 44.2, 37.5), p(0.0, side, 0.0), Color::rgb(154, 34, 34));
        }
    } else if body == BODY_POLICE {
        b.cube(-18.0, -7.0, -23.0, 0.0, ROOF_Z, ROOF_Z + 6.0, Color::rgb(176, 38, 36));
        b.cube(-18.0, -7.0, 0.0, 23.0, ROOF_Z, ROOF_Z + 6.0, Color::rgb(36, 72, 152));
    }
    if paint == BURNT {
        burn(&mut b.m);
    }
    b.m
}

// ---------------------------------------------------------------- the lower body

// The cross-section of the lower body at x: half widths and heights of its lower edge, widest line, shoulder and top.
#[derive(Clone, Copy)]
struct Section {
    x: f32,
    low: f32, // half width of the lower edge
    mid: f32,
    top: f32,
    zb: f32, // the lower edge: the sill, or the wheel arch
    zm: f32,
    zs: f32,
    zt: f32,
    deck: f32, // the belt line: the height of the bonnet or boot between the wings
}

fn arch_height(x: f32) -> f32 {
    let dx = (x.abs() - (WHEEL_X as f32)).abs();
    if dx >= ARCH_R {
        return SILL;
    }
    (AXLE + (ARCH_R * ARCH_R - dx * dx).sqrt()).max(SILL)
}

fn section(s: &Shape, x: f32) -> Section {
    // the plan view: rounded in towards both ends
    let a = x.abs();
    let mid = if a <= 66.0 { 44.0 } else if a <= 82.0 { 44.0 - (a - 66.0) * 0.125 } else { 42.0 - (a - 82.0) * 0.6 };
    let zb = arch_height(x);
    // over a wheel that stands higher than the bonnet the wing rises with it, in one smooth curve over the arch
    let dx = x.abs() - (WHEEL_X as f32);
    let zt = belt(s, x).max(AXLE + ARCH_R + 2.6 - 0.012 * dx * dx);
    let zs = zt - 3.0;
    let zm = (zb + 2.0).max(23.0).min(zs - 0.5);
    Section { x: x, low: mid - 2.0, mid: mid, top: mid - 3.5, zb: zb.min(zm - 0.3), zm: zm, zs: zs, zt: zt, deck: belt(s, x) }
}

// The stations the body is lofted over: the profile's corners, the arches and the cabin's ends.
fn stations(s: &Shape, far: bool, out: &mut Vec<f32>) {
    out.clear();
    let mut all: Vec<f32> = vec![-88.0, -85.0, -82.0, -66.0, 66.0, 82.0, 85.0, 88.0, -20.0, 0.0, 20.0];
    for q in s.top.iter() {
        all.push(q.0);
    }
    all.push(s.cab[0]);
    all.push(s.cab[3]);
    let steps: usize = if far { 4 } else { 8 };
    for side in [-1.0f32, 1.0] {
        let c = side * (WHEEL_X as f32);
        for k in 0..(steps + 1) {
            let a = (k as f32) * (TWO_PI * 0.5) / (steps as f32);
            all.push(c + (ARCH_R - 0.05) * cos(a));
        }
        all.push(c - ARCH_R - 0.4);
        all.push(c + ARCH_R + 0.4);
    }
    // sorted, without near doubles
    while all.len() > 0 {
        let mut k = 0;
        for i in 1..all.len() {
            if all[i] < all[k] {
                k = i;
            }
        }
        let v = all.swap_remove(k);
        if out.len() == 0 || v > out[out.len() - 1] + 0.3 {
            out.push(v);
        }
    }
}

// The four points of a section on one side, from the lower edge up. `dent` pushes the middle of a front door in, on the side of its sign.
fn flank_points(q: &Section, side: f32, dent: f32) -> [P; 4] {
    let mut d = 0.0;
    if side * dent > 0.0 && q.x > -34.0 && q.x < 24.0 {
        d = dent.abs() * if q.x > -10.0 && q.x < 14.0 { 1.0 } else { 0.4 };
    }
    [p(q.x, side * q.low, q.zb), p(q.x, side * (q.mid - d), q.zm), p(q.x, side * (q.mid - 1.0 - d * 0.5), q.zs), p(q.x, side * q.top, q.zt)]
}

// The flank between two sections on one side (+1 the driver's): lower (subtly darkened), upper and shoulder bands.
fn flank(b: &mut Build, a: &Section, c: &Section, side: f32, col: Color, dent: f32) {
    let o = p(0.0, side, 0.0);
    let l = flank_points(a, side, dent);
    let r = flank_points(c, side, dent);
    let low_col = mix(col, Color::rgb(20, 21, 24), 0.16);
    b.quad(l[0], r[0], r[1], l[1], p(0.0, side, -0.2), low_col);
    b.quad(l[1], r[1], r[2], l[2], o, col);
    b.quad(l[2], r[2], r[3], l[3], p(0.0, side, 1.0), col);
}

fn deck_row(q: &Section) -> [P; 5] {
    [p(q.x, -q.top, q.zt), p(q.x, -q.top + 11.0, q.deck + 1.3), p(q.x, 0.0, q.deck + 1.7), p(q.x, q.top - 11.0, q.deck + 1.3), p(q.x, q.top, q.zt)]
}

// The top of the body between two sections, crowned: bonnet or boot.
fn deck(b: &mut Build, a: &Section, c: &Section, col: Color) {
    let up = p(0.0, 0.0, 1.0);
    let l = deck_row(a);
    let r = deck_row(c);
    for i in 0..4 {
        b.quad(l[i], r[i], r[i + 1], l[i + 1], up, col);
    }
}

// The nose or the tail: the last section closed, fanned from its middle.
fn cap(b: &mut Build, q: &Section, dir: f32, col: Color) {
    let o = p(dir, 0.0, 0.0);
    let centre = p(q.x, 0.0, (q.zb + q.zt) * 0.5);
    let ring: [P; 13] = [
        p(q.x, -q.low, q.zb),
        p(q.x, -q.mid, q.zm),
        p(q.x, -(q.mid - 1.0), q.zs),
        p(q.x, -q.top, q.zt),
        p(q.x, -q.top + 11.0, q.deck + 1.3),
        p(q.x, 0.0, q.deck + 1.7),
        p(q.x, q.top - 11.0, q.deck + 1.3),
        p(q.x, q.top, q.zt),
        p(q.x, q.mid - 1.0, q.zs),
        p(q.x, q.mid, q.zm),
        p(q.x, q.low, q.zb),
        p(q.x, 0.0, q.zb),
        p(q.x, -q.low, q.zb),
    ];
    for i in 0..12 {
        b.tri(centre, ring[i], ring[i + 1], o, col);
    }
}

fn lower_body(b: &mut Build, s: &Shape, c: &Paint, far: bool, dent: f32) {
    let mut xs: Vec<f32> = Vec::new();
    stations(s, far, &mut xs);
    let n = xs.len();
    b.m.mat = c.mat;
    for i in 1..n {
        let a = section(s, xs[i - 1]);
        let q = section(s, xs[i]);
        flank(b, &a, &q, 1.0, c.body, dent);
        flank(b, &a, &q, -1.0, c.body, dent);
        let xm = (xs[i - 1] + xs[i]) * 0.5;
        let cabin = xm > s.cab[0] && xm < s.cab[3];
        let bed = (s.bed || s.box_rear) && xm < s.cab[0] && xm > -84.0;
        if cabin || bed {
            // only the ledge beside the windows, or the rail of the bed
            let inner = if bed { 36.0 } else { CAB_W };
            for side in [-1.0f32, 1.0] {
                b.quad(p(a.x, side * a.top, a.zt), p(q.x, side * q.top, q.zt), p(q.x, side * inner.min(q.top), q.zt), p(a.x, side * inner.min(a.top), a.zt), p(0.0, 0.0, 1.0), if bed { c.trim } else { c.body });
            }
        } else {
            deck(b, &a, &q, c.body);
        }
    }
    cap(b, &section(s, xs[n - 1]), 1.0, c.body);
    cap(b, &section(s, xs[0]), -1.0, c.body);
}

// The wheel wells (dark, so that nothing shows through an arch), the moulding round each arch and the underside with the sills.
fn arches(b: &mut Build, body: u8, c: &Paint, far: bool) {
    let steps: usize = if far { 4 } else { 8 };
    let black = body == BODY_PICKUP || body == BODY_VAN || body == BODY_POLICE || body == BODY_SUV || body == BODY_TRUCK || body == BODY_AMBULANCE;
    for end in [-1.0f32, 1.0] {
        let cx = end * (WHEEL_X as f32);
        for side in [-1.0f32, 1.0] {
            for k in 0..steps {
                let a0 = (k as f32) * (TWO_PI * 0.5) / (steps as f32);
                let a1 = ((k + 1) as f32) * (TWO_PI * 0.5) / (steps as f32);
                let x0 = cx + ARCH_R * cos(a0);
                let x1 = cx + ARCH_R * cos(a1);
                let z0 = (AXLE + ARCH_R * sin(a0)).max(SILL);
                let z1 = (AXLE + ARCH_R * sin(a1)).max(SILL);
                b.m.mat = MAT_PLAIN;
                // the back wall and the roof of the well
                b.tri(p(cx, side * WELL_Y, 9.0), p(x0, side * WELL_Y, z0), p(x1, side * WELL_Y, z1), p(0.0, side, 0.0), c.dark);
                b.quad(p(x0, side * WELL_Y, z0), p(x1, side * WELL_Y, z1), p(x1, side * 42.0, z1), p(x0, side * 42.0, z0), p(-(x0 + x1 - 2.0 * cx), 0.0, -(z0 + z1 - 2.0 * AXLE)), c.dark);
                // the moulding, a little proud of the flank
                b.m.mat = if black { MAT_PLAIN } else { c.mat };
                let col = if black { c.trim } else { mix(c.body, c.dark, 0.3) };
                let lip = if black { 2.4 } else { 1.8 };
                let rr = ARCH_R + lip;
                let i0 = p(cx + (ARCH_R - 0.3) * cos(a0), side * 45.0, AXLE + (ARCH_R - 0.3) * sin(a0));
                let i1 = p(cx + (ARCH_R - 0.3) * cos(a1), side * 45.0, AXLE + (ARCH_R - 0.3) * sin(a1));
                let o0 = p(cx + rr * cos(a0), side * 44.6, AXLE + rr * sin(a0));
                let o1 = p(cx + rr * cos(a1), side * 44.6, AXLE + rr * sin(a1));
                b.quad(i0, i1, o1, o0, p(0.0, side, 0.0), col);
                // its edges, back to the flank
                b.quad(o0, o1, p(o1[0], side * 42.5, o1[2]), p(o0[0], side * 42.5, o0[2]), p(cos(a0), 0.0, sin(a0)), col);
                b.quad(i0, i1, p(i1[0], side * 41.0, i1[2]), p(i0[0], side * 41.0, i0[2]), p(-cos(a0), 0.0, -sin(a0)), col);
            }
        }
    }
    b.m.mat = MAT_PLAIN;
    // the underside, down to a hand above the road: no light shows under the car
    b.cube(-84.0, 84.0, -30.0, 30.0, 8.0, 15.0, c.dark);
    for side in [-1.0f32, 1.0] {
        let lo = side.min(0.0);
        let hi = side.max(0.0);
        // the sills between the wheels and the valances past them
        b.cube(-37.5, 37.5, lo * 42.0 + hi * 29.0, hi * 42.0 + lo * 29.0, 8.5, SILL + 0.2, c.trim);
        b.cube(-85.0, -75.0, lo * 39.0 + hi * 29.0, hi * 39.0 + lo * 29.0, 9.0, SILL + 0.2, c.trim);
        b.cube(75.0, 85.0, lo * 39.0 + hi * 29.0, hi * 39.0 + lo * 29.0, 9.0, SILL + 0.2, c.trim);
    }
}

// ---------------------------------------------------------------- the cabin

// The four corners of one side of the cabin: rear and front at the belt, rear and front at the roof.
fn cab_side(s: &Shape, side: f32) -> [P; 4] {
    let rear = s.cab[0];
    let front = s.cab[3];
    [p(rear, side * CAB_W, belt(s, rear)), p(front, side * CAB_W, belt(s, front)), p(s.cab[1], side * ROOF_W, s.roof_z - 2.0), p(s.cab[2], side * ROOF_W, s.roof_z - 2.0)]
}

// The point of a cabin side at a cut between its panes: u of the way along the belt, t of the way up to the roof. The two ends follow
// the slopes of the end windows; a cut between them stands upright, as far as the roof reaches.
fn on_cut(q: &[P; 4], u: f32, t: f32) -> P {
    let base = lerp(q[0], q[1], u);
    let x = if u <= 0.001 { q[2][0] } else if u >= 0.999 { q[3][0] } else { base[0].max(q[2][0] + 4.0).min(q[3][0] - 2.5) };
    lerp(base, p(x, q[2][1], q[2][2]), t)
}

// The point of a face given by its corners: u across, t from the belt to the roof.
fn on_side(q: &[P; 4], u: f32, t: f32) -> P {
    lerp(lerp(q[0], q[1], u), lerp(q[2], q[3], u), t)
}

// A windscreen or rear window between the belt's edge (`z`, at x0) and the roof's (at x1): glass in a frame of paint.
fn end_window(b: &mut Build, c: &Paint, x0: f32, z: f32, x1: f32, roof_z: f32, dir: f32, pillar: f32) {
    let o = p(dir, 0.0, 0.7);
    let zr = roof_z - 2.0;
    let left0 = p(x0, -CAB_W, z);
    let right0 = p(x0, CAB_W, z);
    let left1 = p(x1, -ROOF_W, zr);
    let right1 = p(x1, ROOF_W, zr);
    let q = [left0, right0, left1, right1];
    let e = pillar;
    b.m.mat = MAT_PLAIN;
    b.quad(on_side(&q, 0.0, 0.0), on_side(&q, 1.0, 0.0), on_side(&q, 1.0, 0.08), on_side(&q, 0.0, 0.08), o, c.trim); // the cowl or the lower seal
    b.m.mat = c.mat;
    b.quad(on_side(&q, 0.0, 0.08), on_side(&q, e, 0.08), on_side(&q, e, 0.9), on_side(&q, 0.0, 0.9), o, c.body);
    b.quad(on_side(&q, 1.0 - e, 0.08), on_side(&q, 1.0, 0.08), on_side(&q, 1.0, 0.9), on_side(&q, 1.0 - e, 0.9), o, c.body);
    // rubber gasket perimeter around clean smoked automotive glass (no painted glare stripes)
    let g = 0.018;
    let gv = 0.032;
    b.m.mat = MAT_PLAIN;
    b.quad(on_side(&q, e, 0.08), on_side(&q, e + g, 0.08), on_side(&q, e + g, 0.9), on_side(&q, e, 0.9), o, c.trim);
    b.quad(on_side(&q, 1.0 - e - g, 0.08), on_side(&q, 1.0 - e, 0.08), on_side(&q, 1.0 - e, 0.9), on_side(&q, 1.0 - e - g, 0.9), o, c.trim);
    b.quad(on_side(&q, e + g, 0.9 - gv), on_side(&q, 1.0 - e - g, 0.9 - gv), on_side(&q, 1.0 - e - g, 0.9), on_side(&q, e + g, 0.9), o, c.trim);
    b.m.mat = MAT_CARGLASS;
    let pane = Color::rgb(48, 60, 68);
    b.quad(on_side(&q, e + g, 0.08), on_side(&q, 1.0 - e - g, 0.08), on_side(&q, 1.0 - e - g, 0.9 - gv), on_side(&q, e + g, 0.9 - gv), o, pane);
    // the header, up to the crown of the roof
    b.m.mat = c.mat;
    b.quad(on_side(&q, 0.0, 0.9), on_side(&q, 1.0, 0.9), on_side(&q, 1.0, 1.0), on_side(&q, 0.0, 1.0), o, c.body);
    b.tri(left1, p(x1, -ROOF_W + 10.0, roof_z - 0.5), p(x1, 0.0, roof_z), o, c.body);
    b.tri(left1, p(x1, 0.0, roof_z), right1, o, c.body);
    b.tri(right1, p(x1, 0.0, roof_z), p(x1, ROOF_W - 10.0, roof_z - 0.5), o, c.body);
}

fn roof_row(x: f32, roof_z: f32) -> [P; 5] {
    [p(x, -ROOF_W, roof_z - 2.0), p(x, -ROOF_W + 10.0, roof_z - 0.5), p(x, 0.0, roof_z), p(x, ROOF_W - 10.0, roof_z - 0.5), p(x, ROOF_W, roof_z - 2.0)]
}

fn cabin(b: &mut Build, s: &Shape, body: u8, c: &Paint, far: bool) {
    // the two ends
    end_window(b, c, s.cab[3], belt(s, s.cab[3]), s.cab[2], s.roof_z, 1.0, 0.055);
    end_window(b, c, s.cab[0], belt(s, s.cab[0]), s.cab[1], s.roof_z, -1.0, 0.11);
    if !far {
        // two wipers parked at the foot of the windscreen, just proud of the glass
        let z = belt(s, s.cab[3]);
        let slope = (s.roof_z - 2.0 - z) / (s.cab[3] - s.cab[2]);
        b.m.mat = MAT_PLAIN;
        for y in [-24.0f32, 4.0] {
            let x0 = s.cab[3] - 2.4;
            let x1 = s.cab[3] - 4.6;
            let z0 = z + 2.4 * slope + 0.5;
            let z1 = z + 4.6 * slope + 0.5;
            b.quad(p(x0, y, z0), p(x1, y + 19.0, z1), p(x1 - 0.7, y + 19.0, z1 + 0.7 * slope), p(x0 - 0.7, y, z0 + 0.7 * slope), p(1.0, 0.0, 1.0), c.dark);
        }
    }
    // the sides
    for side in [-1.0f32, 1.0] {
        let q = cab_side(s, side);
        let o = p(0.0, side, 0.25);
        b.m.mat = MAT_PLAIN;
        b.quad(on_side(&q, 0.0, 0.0), on_side(&q, 1.0, 0.0), on_side(&q, 1.0, 0.09), on_side(&q, 0.0, 0.09), o, c.trim);
        b.m.mat = c.mat;
        b.quad(on_side(&q, 0.0, 0.88), on_side(&q, 1.0, 0.88), on_side(&q, 1.0, 1.0), on_side(&q, 0.0, 1.0), o, c.body);
        for k in 0..s.panes.len() {
            let w = s.panes[k];
            let mut col = c.body;
            b.m.mat = c.mat;
            if w.2 == P_GLASS {
                b.m.mat = MAT_CARGLASS;
                col = Color::rgb(48, 60, 68);
            } else if w.2 == P_BLACK {
                b.m.mat = MAT_PLAIN;
                col = c.trim;
            }
            b.quad(on_cut(&q, w.0, 0.09), on_cut(&q, w.1, 0.09), on_cut(&q, w.1, 0.88), on_cut(&q, w.0, 0.88), o, col);
        }
    }
    // the roof, crowned
    let l = roof_row(s.cab[1], s.roof_z);
    let r = roof_row(s.cab[2], s.roof_z);
    b.m.mat = c.mat;
    for i in 0..4 {
        b.quad(l[i], r[i], r[i + 1], l[i + 1], p(0.0, 0.0, 1.0), c.body);
    }
    if body == BODY_ESTATE && !far {
        b.m.mat = MAT_PLAIN;
        for side in [-1.0f32, 1.0] {
            b.cube(-70.0, 4.0, side * 27.0 - 1.2, side * 27.0 + 1.2, s.roof_z - 1.4, s.roof_z, c.trim);
        }
    }
}

// What can be seen through the windows: floor, door linings, dashboard, seats and the steering wheel.
fn inside(b: &mut Build, s: &Shape, c: &Paint, far: bool) {
    let rear = if s.bed || s.box_rear { s.cab[0] + 1.0 } else { s.cab[0] + 3.0 };
    let front = s.cab[3] - 2.0;
    let up = p(0.0, 0.0, 1.0);
    b.m.mat = MAT_PLAIN;
    b.quad(p(rear, -38.0, FLOOR), p(front, -38.0, FLOOR), p(front, 38.0, FLOOR), p(rear, 38.0, FLOOR), up, c.dark);
    for side in [-1.0f32, 1.0] {
        let y = side * 38.0;
        b.quad(p(rear, y, FLOOR), p(front, y, FLOOR), p(front, y, belt(s, front) - 0.5), p(rear, y, belt(s, rear) - 0.5), p(0.0, -side, 0.0), c.inside);
    }
    // the ends: the firewall, the back of the boot, and the roof's lining
    b.quad(p(front, -38.0, FLOOR), p(front, 38.0, FLOOR), p(front, 38.0, belt(s, front) - 0.5), p(front, -38.0, belt(s, front) - 0.5), p(-1.0, 0.0, 0.0), c.inside);
    b.quad(p(rear, -38.0, FLOOR), p(rear, 38.0, FLOOR), p(rear, 38.0, belt(s, rear) - 1.0), p(rear, -38.0, belt(s, rear) - 1.0), p(1.0, 0.0, 0.0), c.inside);
    b.quad(p(s.cab[1] + 1.0, -30.0, s.roof_z - 3.0), p(s.cab[2] - 1.0, -30.0, s.roof_z - 3.0), p(s.cab[2] - 1.0, 30.0, s.roof_z - 3.0), p(s.cab[1] + 1.0, 30.0, s.roof_z - 3.0), p(0.0, 0.0, -1.0), c.inside);
    // the dashboard
    let zd = belt(s, front) - 1.0;
    b.cube(front - 9.0, front, -37.0, 37.0, zd - 7.0, zd, c.trim);
    // front seats
    let sx = if s.bed { -6.0 } else if s.box_rear { s.cab[0] + 18.0 } else if front > 45.0 { 22.0 } else { 0.0 };
    for side in [-1.0f32, 1.0] {
        let y = side * 18.0;
        b.cube(sx - 2.0, sx + 13.0, y - 9.0, y + 9.0, FLOOR, FLOOR + 9.0, c.seat);
        let back_top = (s.roof_z - 10.0).min(46.0);
        seat_back(b, sx + 1.0, sx - 6.0, y, 9.0, back_top, c.seat);
        if !far {
            b.cube(sx - 9.0, sx - 5.0, y - 5.5, y + 5.5, back_top + 0.5, (s.roof_z - 4.0).min(52.5), c.seat);
        }
    }
    // the back bench, or in a van the second row
    if !s.bed && !s.box_rear {
        let bx = if s.cab[0] > -70.0 { s.cab[0] + 17.0 } else { -48.0 };
        b.cube(bx - 2.0, bx + 12.0, -32.0, 32.0, FLOOR, FLOOR + 9.0, c.seat);
        seat_back(b, bx + 1.0, bx - 6.0, 0.0, 32.0, 43.0, c.seat);
        if !far {
            for side in [-1.0f32, 1.0] {
                b.cube(bx - 9.0, bx - 5.5, side * 17.0 - 4.5, side * 17.0 + 4.5, 43.0, 47.5, c.seat);
            }
        }
    }
    if far {
        return;
    }
    // the steering wheel before the driver
    let cx = sx + 22.0;
    let cz = 36.0;
    let n: usize = 10;
    for k in 0..n {
        let a0 = (k as f32) * TWO_PI / (n as f32);
        let a1 = ((k + 1) as f32) * TWO_PI / (n as f32);
        b.quad(steer_rim(cx, cz, a0, 9.0), steer_rim(cx, cz, a1, 9.0), steer_rim(cx, cz, a1, 6.6), steer_rim(cx, cz, a0, 6.6), p(-1.0, 0.0, 0.5), c.dark);
    }
    b.quad(p(cx - 0.5, 9.0, cz - 1.0), p(cx - 0.5, 27.0, cz - 1.0), p(cx + 0.5, 27.0, cz + 1.0), p(cx + 0.5, 9.0, cz + 1.0), p(-1.0, 0.0, 0.5), c.dark);
}

// A point of the steering wheel's rim, which leans back.
fn steer_rim(cx: f32, cz: f32, a: f32, r: f32) -> P {
    p(cx + r * sin(a) * 0.45, 18.0 + r * cos(a), cz + r * sin(a) * 0.89)
}

// A leaning backrest from (x0, the floor's seat) to (x1, height z1).
fn seat_back(b: &mut Build, x0: f32, x1: f32, y: f32, half: f32, z1: f32, col: Color) {
    let z0 = FLOOR + 7.0;
    let t = 4.0;
    let (l, r) = (y - half, y + half);
    let (a, c, d, e) = (p(x0, l, z0), p(x1, l, z1), p(x1 - t, l, z1), p(x0 - t, l, z0));
    let (f, g, h, i) = (p(x0, r, z0), p(x1, r, z1), p(x1 - t, r, z1), p(x0 - t, r, z0));
    b.quad(a, f, g, c, p(1.0, 0.0, 0.3), col);
    b.quad(e, i, h, d, p(-1.0, 0.0, -0.3), col);
    b.quad(c, g, h, d, p(0.0, 0.0, 1.0), col);
    b.quad(a, c, d, e, p(0.0, -1.0, 0.0), col);
    b.quad(f, g, h, i, p(0.0, 1.0, 0.0), col);
}

// The open bed of a pickup: floor, the inner faces of its walls and the tailgate's top.
fn bed(b: &mut Build, s: &Shape, c: &Paint, far: bool) {
    let front = s.cab[0] - 0.5;
    let back = -84.0;
    let floor = 23.0;
    let up = p(0.0, 0.0, 1.0);
    b.m.mat = c.mat;
    let liner = mix(c.body, c.dark, 0.45);
    b.quad(p(back, -36.0, floor), p(front, -36.0, floor), p(front, 36.0, floor), p(back, 36.0, floor), up, liner);
    for side in [-1.0f32, 1.0] {
        let y = side * 36.0;
        b.quad(p(back, y, floor), p(front, y, floor), p(front, y, belt(s, front)), p(back, y, belt(s, back)), p(0.0, -side, 0.0), liner);
    }
    b.quad(p(front, -36.0, floor), p(front, 36.0, floor), p(front, 36.0, 35.0), p(front, -36.0, 35.0), p(-1.0, 0.0, 0.0), c.body);
    b.quad(p(back, -36.0, floor), p(back, 36.0, floor), p(back, 36.0, belt(s, back)), p(back, -36.0, belt(s, back)), p(1.0, 0.0, 0.0), liner);
    if far {
        return;
    }
    // ribs in the floor
    for k in 0..5 {
        let y = -24.0 + (k as f32) * 12.0;
        b.cube(back + 1.0, front - 2.0, y - 1.5, y + 1.5, floor, floor + 0.8, mix(c.body, c.dark, 0.65));
    }
}

// ---------------------------------------------------------------- the details

// The half width of the flank at height z (of the section at x): for what lies on it.
fn flank_y(q: &Section, z: f32) -> f32 {
    if z <= q.zm {
        let t = ((z - q.zb) / (q.zm - q.zb).max(0.1)).max(0.0);
        return q.low + (q.mid - q.low) * t;
    }
    if z <= q.zs {
        return q.mid - (z - q.zm) / (q.zs - q.zm).max(0.1);
    }
    (q.mid - 1.0) - 2.5 * (z - q.zs) / (q.zt - q.zs).max(0.1)
}

fn proud(q: &Section, side: f32, z: f32, by: f32) -> P {
    p(q.x, side * (flank_y(q, z) + by), z)
}

// A patch lying on a flank, just proud of it: (x0, z0) to (x1, z1), its two ends a little skew when `skew` is not 0.
fn on_flank(b: &mut Build, s: &Shape, side: f32, x0: f32, x1: f32, z0: f32, z1: f32, skew: f32, col: Color) {
    flank_patch(b, s, side, x0, x1, z0, z1, skew, 0.35, col);
}

// The same, over another patch.
fn on_flank_over(b: &mut Build, s: &Shape, side: f32, x0: f32, x1: f32, z0: f32, z1: f32, skew: f32, col: Color) {
    flank_patch(b, s, side, x0, x1, z0, z1, skew, 0.6, col);
}

fn flank_patch(b: &mut Build, s: &Shape, side: f32, x0: f32, x1: f32, z0: f32, z1: f32, skew: f32, by: f32, col: Color) {
    let a = section(s, x0);
    let c = section(s, x1);
    let o = p(0.0, side, 0.0);
    // follow the flank creases at zm and zs so tall vertical door cuts never clip across convex panel bends
    let mut zs: Vec<f32> = vec![z0];
    let z_lo = z0.min(z1);
    let z_hi = z0.max(z1);
    for k in [a.zm.min(c.zm), a.zs.min(c.zs)] {
        if k > z_lo + 0.4 && k < z_hi - 0.4 {
            zs.push(k);
        }
    }
    zs.push(z1);
    for i in 1..zs.len() {
        let za = zs[i - 1];
        let zb = zs[i];
        let ta = if (z1 - z0).abs() > 0.01 { (za - z0) / (z1 - z0) } else { 0.0 };
        let tb = if (z1 - z0).abs() > 0.01 { (zb - z0) / (z1 - z0) } else { 1.0 };
        let ska = skew * (1.0 - 2.0 * ta);
        let skb = skew * (1.0 - 2.0 * tb);
        b.quad(proud(&a, side, za, by), proud(&c, side, za + ska, by), proud(&c, side, zb + skb, by), proud(&a, side, zb, by), o, col);
    }
}

// Door cuts, handles, the mirrors and a police car's colours.
fn sides(b: &mut Build, s: &Shape, body: u8, c: &Paint, far: bool) {
    for side in [-1.0f32, 1.0] {
        if body == BODY_POLICE {
            b.m.mat = c.mat;
            let blue = Color::rgb(32, 54, 92);
            on_flank(b, s, side, -37.0, -8.0, SILL + 2.0, 31.0, 0.0, blue);
            on_flank(b, s, side, -8.0, 31.0, SILL + 2.0, 30.5, 0.0, blue);
        }
        // the mirror: dark arm/base and a sleeker body-coloured cap
        let mx = s.cab[3] - 7.0;
        let z = belt(s, mx) + 1.0;
        let y0 = side * 39.0;
        let y1 = side * 44.4;
        b.m.mat = MAT_PLAIN;
        b.cube(mx - 1.6, mx + 2.6, y1.min(side * 40.2), y1.max(side * 40.2), z, z + 2.2, c.trim);
        b.m.mat = c.mat;
        b.cube(mx - 1.6, mx + 2.6, y1.min(side * 40.2), y1.max(side * 40.2), z + 2.2, z + 5.6, c.body);
        // a rubbing strip low on the doors: wide enough to be seen from far off too
        if body != BODY_POLICE {
            b.m.mat = MAT_PLAIN;
            on_flank_over(b, s, side, s.doors[s.doors.len() - 1], s.doors[0], 17.0, 19.6, 0.0, c.trim);
        }
        if far {
            continue;
        }
        b.m.mat = MAT_PLAIN;
        b.cube(mx - 0.5, mx + 1.4, y0.min(side * 40.8), y0.max(side * 40.8), z, z + 1.4, c.trim);
        b.m.mat = MAT_ENAMEL;
        b.plate(mx - 1.8, y1.min(side * 40.6), y1.max(side * 40.6), z + 0.7, z + 5.0, -1.0, c.chrome);
        // door cuts, from the sill up to the windows; over an arch they stop above it
        b.m.mat = MAT_PLAIN;
        let cut = mix(c.body, c.dark, 0.72);
        for k in 0..s.doors.len() {
            let x = s.doors[k];
            let q = section(s, x);
            let low = q.zb.max(SILL + 1.5);
            on_flank_over(b, s, side, x - 0.45, x + 0.45, low, q.zt - 0.4, 0.0, cut);
        }
        for k in 0..(s.doors.len() - 1) {
            let a = s.doors[k];
            let d = s.doors[k + 1];
            on_flank_over(b, s, side, d, a, SILL + 1.5, SILL + 2.4, 0.0, cut);
            let z = belt(s, d) - 6.2;
            b.m.mat = MAT_PLAIN;
            on_flank_over(b, s, side, d + 4.2, d + 9.0, z - 0.4, z + 1.8, 0.0, c.trim);
            b.m.mat = MAT_ENAMEL;
            flank_patch(b, s, side, d + 4.8, d + 8.4, z + 0.1, z + 1.2, 0.0, 0.85, Color::rgb(112, 116, 122));
            b.m.mat = MAT_PLAIN;
        }
    }
}

// The bonnet's two shut lines, from the windscreen to the nose.
fn bonnet_lines(b: &mut Build, s: &Shape, c: &Paint) {
    b.m.mat = MAT_PLAIN;
    let cut = mix(c.body, c.dark, 0.65);
    let from = s.cab[3] + 2.0;
    for side in [-1.0f32, 1.0] {
        let steps: usize = 4;
        for k in 0..steps {
            let x0 = from + (87.5 - from) * (k as f32) / (steps as f32);
            let x1 = from + (87.5 - from) * ((k + 1) as f32) / (steps as f32);
            let y0 = side * (section(s, x0).top - 6.0);
            let y1 = side * (section(s, x1).top - 6.0);
            // on the crowned top: between the edge and the crown 11 units in
            let z0 = belt(s, x0) + 0.95;
            let z1 = belt(s, x1) + 0.95;
            b.quad(p(x0, y0, z0), p(x1, y1, z1), p(x1, y1 - side * 0.8, z1 + 0.1), p(x0, y0 - side * 0.8, z0 + 0.1), p(0.0, 0.0, 1.0), cut);
        }
    }
}

// Letters of our own for the number plates: 3 wide, 5 high, a row to every three bits from the top.
fn glyph(k: u32) -> u32 {
    let g: [u32; 12] = [0x7b6f, 0x2c97, 0x62a7, 0x628e, 0x5bc9, 0x798e, 0x79ef, 0x7292, 0x79a4, 0x7be4, 0x5fed, 0x7492];
    g[(k % 12) as usize]
}

// A number plate on an end of the car at x: six made-up characters from `seed`, the first three apart from the last.
fn number_plate(b: &mut Build, x: f32, z: f32, seed: u32, far: bool) {
    let dir = if x > 0.0 { 1.0 } else { -1.0 };
    b.m.mat = MAT_ENAMEL;
    if far {
        // the white and the letters' share of dark, as one
        b.plate(x, -13.0, 13.0, z, z + 7.0, dir, Color::rgb(196, 198, 200));
        return;
    }
    b.plate(x, -13.0, 13.0, z, z + 7.0, dir, Color::rgb(204, 204, 196));
    b.m.mat = MAT_PLAIN;
    let ink = Color::rgb(28, 34, 62);
    let mut h = seed.wrapping_mul(2654435761).wrapping_add(12345);
    for n in 0..6u32 {
        h = h.wrapping_mul(1664525).wrapping_add(1013904223);
        let g = glyph(h >> 16);
        // the reader's left is +y at the nose and -y at the tail
        let left = -11.4 + (n as f32) * 3.6 + if n >= 3 { 1.6 } else { 0.0 };
        for row in 0..5u32 {
            for col in 0..3u32 {
                if (g >> (14 - row * 3 - col)) & 1 == 0 {
                    continue;
                }
                let u = left + (col as f32) * 0.95;
                let zz = z + 5.8 - (row as f32) * 0.95;
                let y0 = if dir > 0.0 { -u - 0.95 } else { u };
                b.plate(x + dir * 0.25, y0, y0 + 0.95, zz - 0.95, zz, dir, ink);
            }
        }
    }
}

// One layer of a bumper, from z0 to z1, with a top when it is the upper one.
fn bumper(b: &mut Build, dir: f32, z0: f32, z1: f32, mat: u8, col: Color, top: bool) {
    b.m.mat = mat;
    let ring: [(f32, f32); 6] = [(79.0, -43.0), (86.5, -40.5), (89.4, -33.0), (89.4, 33.0), (86.5, 40.5), (79.0, 43.0)];
    for i in 0..5 {
        let a = ring[i];
        let d = ring[i + 1];
        let o = p(dir * (d.1 - a.1).abs(), (a.1 + d.1) * 0.02, 0.0);
        b.quad(p(dir * a.0, a.1, z0), p(dir * d.0, d.1, z0), p(dir * d.0, d.1, z1), p(dir * a.0, a.1, z1), o, col);
        if top {
            b.tri(p(dir * 80.0, 0.0, z1), p(dir * a.0, a.1, z1), p(dir * d.0, d.1, z1), p(0.0, 0.0, 1.0), col);
        }
    }
}

// Lamps, grille, bumpers and plates.
fn ends(b: &mut Build, s: &Shape, body: u8, c: &Paint, seed: u32, far: bool, cracked: f32) {
    let nose = belt(s, 88.0);
    let tail = belt(s, -88.0);
    let tough = body == BODY_PICKUP || body == BODY_VAN || body == BODY_SUV || body == BODY_TRUCK || body == BODY_AMBULANCE;
    // bumpers: a bar with its corners cut: black below, and above that black on the working cars and painted on the others
    let black = tough || body == BODY_POLICE || body == BODY_SPORTS;
    for dir in [-1.0f32, 1.0] {
        bumper(b, dir, 9.5, 13.5, MAT_PLAIN, c.trim, false);
        if black {
            bumper(b, dir, 13.5, 17.0, MAT_PLAIN, c.trim, true);
        } else {
            bumper(b, dir, 13.5, 17.0, c.mat, c.body, true);
        }
    }
    // lower bumper air intake slot at the nose
    b.m.mat = MAT_PLAIN;
    b.plate(89.6, -18.0, 18.0, 10.2, 12.8, 1.0, c.dark);
    // the nose: grille, lamps and their dark recessed bezels
    b.m.mat = MAT_PLAIN;
    let gz = nose - 1.5;
    b.plate(88.3, -18.0, 18.0, 17.0, gz, 1.0, c.dark);
    if !far {
        b.m.mat = MAT_ENAMEL;
        let bars: usize = if body == BODY_PICKUP { 3 } else { 2 };
        for k in 0..bars {
            let z = 17.0 + (gz - 17.0) * ((k + 1) as f32) / ((bars + 1) as f32);
            b.plate(88.55, -17.0, 17.0, z - 0.5, z + 0.5, 1.0, c.chrome);
        }
    }
    for side in [-1.0f32, 1.0] {
        let y0 = side * 21.0;
        let y1 = side * 34.0;
        b.m.mat = MAT_PLAIN;
        b.plate(88.3, y0.min(y1) - 1.0, y0.max(y1) + 1.0, 17.4, gz + 0.9, 1.0, c.trim);
        b.m.mat = MAT_CARPAINT + MAT_LIT;
        let glass = if side * cracked > 0.0 { Color::rgb(78, 80, 78) } else { Color::rgb(228, 222, 196) };
        b.plate(88.65, y0.min(y1), y0.max(y1), 18.2, gz, 1.0, glass);
        let a0 = side * 34.6;
        let a1 = side * 37.6;
        b.plate(88.55, a0.min(a1), a0.max(a1), 18.2, gz, 1.0, Color::rgb(196, 118, 34));
    }
    // the tail lamps, round the corner onto the flank (box-rear vehicles draw their own higher on the rear box)
    let red = Color::rgb(136, 20, 24);
    let amber = Color::rgb(184, 104, 28);
    let tz0 = tail - 9.0;
    let tz1 = tail - 1.5;
    if body != BODY_TRUCK && body != BODY_AMBULANCE {
        for side in [-1.0f32, 1.0] {
            let y0 = side * 24.0;
            let y1 = side * 39.0;
            b.m.mat = MAT_PLAIN;
            b.plate(-88.3, y0.min(y1) - 1.2, y0.max(y1) + 0.8, tz0 - 1.2, tz1 + 1.2, -1.0, c.trim);
            on_flank(b, s, side, -88.0, -81.5, tz0 - 1.0, tz1 + 1.0, 0.8, c.trim);
            b.m.mat = MAT_TAILLAMP + MAT_LIT;
            b.plate(-88.6, y0.min(y1), y0.max(y1), tz0, tz1, -1.0, red);
            on_flank_over(b, s, side, -88.0, -83.0, tz0, tz1, 0.8, red);
            if !far {
                // smoked amber upper turn strip and muted frosted reverse lens
                let t0 = side * 33.0;
                let t1 = side * 38.6;
                b.plate(-88.9, t0.min(t1), t0.max(t1), tz1 - 2.6, tz1 - 0.3, -1.0, amber);
                b.m.mat = MAT_ENAMEL;
                let r0 = side * 24.5;
                let r1 = side * 28.5;
                b.plate(-88.9, r0.min(r1), r0.max(r1), tz0 + 0.7, tz0 + 3.0, -1.0, Color::rgb(196, 198, 196));
            }
        }
    }
    if !far {
        // an exhaust pipe and, over the rear plate, a handle strip
        b.m.mat = MAT_PLAIN;
        b.cube(-89.5, -83.0, -27.0, -21.0, 8.0, 10.5, c.dark);
        b.m.mat = MAT_ENAMEL;
        b.plate(-88.6, -12.0, 12.0, tz1 - 0.6, tz1 + 0.6, -1.0, c.chrome);
    }
    number_plate(b, 89.75, 10.2, seed, far);
    if body == BODY_TRUCK || body == BODY_AMBULANCE {
        // clear of the rear step bumper so the plate is never clipped
        number_plate(b, -89.65, 10.8, seed, far);
    } else {
        number_plate(b, -88.7, tz0 - 1.0, seed, far);
    }
}

fn lightbar(b: &mut Build) {
    b.m.mat = MAT_PLAIN;
    b.cube(-19.0, -6.0, -24.0, 24.0, ROOF_Z - 0.5, ROOF_Z + 1.5, Color::rgb(32, 34, 38));
    b.m.mat = MAT_CARPAINT + MAT_LIT;
    b.cube(-18.0, -7.0, -23.0, -2.0, ROOF_Z + 1.5, ROOF_Z + 5.5, Color::rgb(176, 38, 36));
    b.cube(-18.0, -7.0, 2.0, 23.0, ROOF_Z + 1.5, ROOF_Z + 5.5, Color::rgb(36, 72, 152));
    b.m.mat = MAT_ENAMEL;
    b.cube(-17.0, -8.0, -2.0, 2.0, ROOF_Z + 1.5, ROOF_Z + 4.8, Color::rgb(168, 172, 178));
}

fn ambulance_lightbar(b: &mut Build, roof_z: f32) {
    b.m.mat = MAT_PLAIN;
    b.cube(31.0, 44.0, -24.0, 24.0, roof_z - 0.5, roof_z + 1.5, Color::rgb(32, 34, 38));
    b.m.mat = MAT_CARPAINT + MAT_LIT;
    b.cube(32.0, 43.0, -23.0, -4.0, roof_z + 1.5, roof_z + 5.5, Color::rgb(176, 36, 34));
    b.cube(32.0, 43.0, 4.0, 23.0, roof_z + 1.5, roof_z + 5.5, Color::rgb(176, 36, 34));
    b.m.mat = MAT_ENAMEL;
    b.cube(32.0, 43.0, -4.0, 4.0, roof_z + 1.5, roof_z + 5.5, Color::rgb(206, 208, 204));
}

// Sports coupe: twin racing stripes, low splitter, rear wing spoiler on twin struts, dual exhausts.
fn sports_trim(b: &mut Build, s: &Shape, c: &Paint, far: bool) {
    let stripe = Color::rgb(204, 206, 202);
    b.m.mat = MAT_ENAMEL;
    for side in [-1.0f32, 1.0] {
        let y0 = side * 7.5 - 3.0;
        let y1 = side * 7.5 + 3.0;
        // Hood stripes
        let steps = if far { 2 } else { 4 };
        for k in 0..steps {
            let x0 = s.cab[3] + 1.0 + (85.0 - s.cab[3]) * (k as f32) / (steps as f32);
            let x1 = s.cab[3] + 1.0 + (85.0 - s.cab[3]) * ((k + 1) as f32) / (steps as f32);
            let z0 = belt(s, x0) + 1.95;
            let z1 = belt(s, x1) + 1.95;
            b.quad(p(x0, y0, z0), p(x1, y0, z1), p(x1, y1, z1), p(x0, y1, z0), p(0.0, 0.0, 1.0), stripe);
        }
        // Roof stripes
        b.quad(p(s.cab[1] + 0.5, y0, s.roof_z + 0.35), p(s.cab[2] - 0.5, y0, s.roof_z + 0.35), p(s.cab[2] - 0.5, y1, s.roof_z + 0.35), p(s.cab[1] + 0.5, y1, s.roof_z + 0.35), p(0.0, 0.0, 1.0), stripe);
        // Boot stripes
        let b0 = belt(s, -83.0) + 1.95;
        let b1 = belt(s, s.cab[0]) + 1.95;
        b.quad(p(-83.0, y0, b0), p(s.cab[0], y0, b1), p(s.cab[0], y1, b1), p(-83.0, y1, b0), p(0.0, 0.0, 1.0), stripe);
    }
    // Rear wing spoiler
    b.m.mat = MAT_PLAIN;
    for side in [-1.0f32, 1.0] {
        b.cube(-81.0, -73.0, side * 24.0 - 1.8, side * 24.0 + 1.8, 32.0, 44.0, c.trim);
    }
    b.cube(-86.0, -70.0, -40.0, 40.0, 43.0, 45.6, c.trim);
    if !far {
        // Side endplates and low front splitter lip
        for side in [-1.0f32, 1.0] {
            let y = side * 40.0;
            b.cube(-86.5, -69.5, y.min(y - side * 1.4), y.max(y - side * 1.4), 41.5, 47.0, c.body);
        }
        b.cube(83.0, 90.0, -42.0, 42.0, 8.2, 10.0, c.dark);
        // Twin chrome exhaust tip on opposite side
        b.m.mat = MAT_ENAMEL;
        b.cube(-89.8, -83.0, 21.0, 27.0, 8.0, 10.5, c.chrome);
    }
}

// SUV: front bullbar, roof luggage rack, rear-mounted spare tire.
fn suv_gear(b: &mut Build, s: &Shape, c: &Paint, far: bool) {
    b.m.mat = MAT_PLAIN;
    // Roof rack rails & crossbars
    for side in [-1.0f32, 1.0] {
        b.cube(-68.0, 8.0, side * 26.5 - 1.4, side * 26.5 + 1.4, s.roof_z - 0.5, s.roof_z + 3.0, c.trim);
    }
    let cross_xs = if far { vec![-62.0f32, 2.0] } else { vec![-64.0f32, -40.0, -16.0, 6.0] };
    for x in cross_xs {
        b.cube(x - 1.4, x + 1.4, -26.5, 26.5, s.roof_z + 1.2, s.roof_z + 3.0, c.trim);
    }
    // Front tubular bullbar
    b.cube(88.5, 91.5, -24.0, 24.0, 27.0, 29.5, c.trim);
    b.cube(88.5, 91.5, -24.0, 24.0, 19.0, 21.5, c.trim);
    for side in [-1.0f32, 1.0] {
        b.cube(88.0, 91.5, side * 14.0 - 1.8, side * 14.0 + 1.8, 16.0, 30.0, c.trim);
    }
    // Rear-mounted spare tire
    let sx = -91.5;
    let cy = 0.0;
    let cz = 35.0;
    let rad = 14.0;
    let n: usize = if far { 8 } else { 12 };
    for k in 0..n {
        let a0 = (k as f32) * TWO_PI / (n as f32);
        let a1 = ((k + 1) as f32) * TWO_PI / (n as f32);
        let (y0, z0) = (cy + rad * cos(a0), cz + rad * sin(a0));
        let (y1, z1) = (cy + rad * cos(a1), cz + rad * sin(a1));
        b.m.mat = MAT_PLAIN;
        b.quad(p(-88.0, y0, z0), p(-88.0, y1, z1), p(sx, y1, z1), p(sx, y0, z0), p(0.0, cos(a0), sin(a0)), c.dark);
        b.tri(p(sx, cy, cz), p(sx, y0, z0), p(sx, y1, z1), p(-1.0, 0.0, 0.0), c.trim);
    }
    b.m.mat = MAT_ENAMEL;
    b.plate(sx - 0.3, -6.5, 6.5, cz - 6.5, cz + 6.5, -1.0, c.chrome);
}

// A utility box body with chamfered roof cant-rails so trucks and ambulances do not read as raw cubes.
fn chamfered_box(b: &mut Build, x0: f32, x1: f32, y0: f32, y1: f32, z0: f32, z1: f32, bev: f32, col: Color, roof_col: Color) {
    let zm = z1 - bev;
    let bx0 = x0 + bev;
    let bx1 = x1 - bev;
    let by0 = y0 + bev;
    let by1 = y1 - bev;
    // four vertical walls up to the cant-rail
    b.quad(p(x0, y0, z0), p(x1, y0, z0), p(x1, y0, zm), p(x0, y0, zm), p(0.0, -1.0, 0.0), col);
    b.quad(p(x0, y1, z0), p(x1, y1, z0), p(x1, y1, zm), p(x0, y1, zm), p(0.0, 1.0, 0.0), col);
    b.quad(p(x0, y0, z0), p(x0, y1, z0), p(x0, y1, zm), p(x0, y0, zm), p(-1.0, 0.0, 0.0), col);
    b.quad(p(x1, y0, z0), p(x1, y1, z0), p(x1, y1, zm), p(x1, y0, zm), p(1.0, 0.0, 0.0), col);
    // flat roof inset by bevel
    b.quad(p(bx0, by0, z1), p(bx1, by0, z1), p(bx1, by1, z1), p(bx0, by1, z1), p(0.0, 0.0, 1.0), roof_col);
    // four chamfered roof cant-rails
    b.quad(p(x0, y0, zm), p(x1, y0, zm), p(bx1, by0, z1), p(bx0, by0, z1), p(0.0, -1.0, 1.0), roof_col);
    b.quad(p(x0, y1, zm), p(x1, y1, zm), p(bx1, by1, z1), p(bx0, by1, z1), p(0.0, 1.0, 1.0), roof_col);
    b.quad(p(x0, y0, zm), p(x0, y1, zm), p(bx0, by1, z1), p(bx0, by0, z1), p(-1.0, 0.0, 1.0), roof_col);
    b.quad(p(x1, y0, zm), p(x1, y1, zm), p(bx1, by1, z1), p(bx1, by0, z1), p(1.0, 0.0, 1.0), roof_col);
}

// Box-rear multi-lens tail lamp cluster: ruby brake, amber turn and frosted reverse lenses in a dark housing.
fn box_taillamp(b: &mut Build, x: f32, cy: f32, z0: f32, z1: f32, side: f32) {
    let y0 = cy - 7.0;
    let y1 = cy + 7.0;
    b.m.mat = MAT_PLAIN;
    b.plate(x - 0.3, y0 - 0.8, y1 + 0.8, z0 - 0.6, z1 + 0.6, -1.0, Color::rgb(28, 30, 34));
    let (a0, a1) = if side < 0.0 { (y0, y0 + 3.8) } else { (y1 - 3.8, y1) };
    let (w0, w1) = if side < 0.0 { (y1 - 3.2, y1) } else { (y0, y0 + 3.2) };
    let (r0, r1) = if side < 0.0 { (a1 + 0.2, w0 - 0.2) } else { (w1 + 0.2, a0 - 0.2) };
    b.m.mat = MAT_TAILLAMP + MAT_LIT;
    b.plate(x - 0.65, r0, r1, z0, z1, -1.0, Color::rgb(138, 22, 24));
    b.plate(x - 0.65, a0, a1, z0, z1, -1.0, Color::rgb(188, 108, 28));
    b.m.mat = MAT_ENAMEL;
    b.plate(x - 0.65, w0, w1, z0, z1, -1.0, Color::rgb(196, 198, 194));
}

// Box truck: weathered aluminum cargo box with chamfered roof, corner extrusions, cab fairing, side underrun bars and multi-lens lamps.
fn cargo_box(b: &mut Build, c: &Paint, far: bool) {
    let shell = Color::rgb(178, 180, 176);
    let roof = Color::rgb(166, 168, 164);
    let trim = Color::rgb(148, 152, 158);
    let x0 = -87.0;
    let x1 = 12.0;
    let y0 = -43.5;
    let y1 = 43.5;
    let z0 = 24.0;
    let z1 = 74.0;
    b.m.mat = MAT_ENAMEL;
    chamfered_box(b, x0, x1, y0, y1, z0, z1, 2.2, shell, roof);
    // aluminum vertical corner extrusions
    if !far {
        for side in [-1.0f32, 1.0] {
            let sy = side * 43.5;
            let ya = sy.min(sy + side * 0.5);
            let yb = sy.max(sy + side * 0.5);
            b.cube(x0 - 0.4, x0 + 2.0, ya, yb, z0, z1 - 2.0, trim);
            b.cube(x1 - 2.0, x1 + 0.4, ya, yb, z0, z1 - 2.0, trim);
        }
        // sloped cab roof wind deflector fairing bridging cab roof to box front
        b.m.mat = MAT_PLAIN;
        let fy0 = -30.0;
        let fy1 = 30.0;
        let fairing_col = Color::rgb(166, 168, 166);
        b.quad(p(12.0, fy0, 72.0), p(34.0, fy0 + 2.0, 58.8), p(34.0, fy1 - 2.0, 58.8), p(12.0, fy1, 72.0), p(0.6, 0.0, 1.0), fairing_col);
        b.tri(p(12.0, fy0, 58.8), p(34.0, fy0 + 2.0, 58.8), p(12.0, fy0, 72.0), p(0.0, -1.0, 0.0), fairing_col);
        b.tri(p(12.0, fy1, 58.8), p(34.0, fy1 - 2.0, 58.8), p(12.0, fy1, 72.0), p(0.0, 1.0, 0.0), fairing_col);
    }
    b.m.mat = MAT_PLAIN;
    // Heavy rear bumper / step & rubber dock bumpers
    b.cube(-89.4, -85.0, -43.5, 43.5, 20.0, 24.0, c.trim);
    for side in [-1.0f32, 1.0] {
        b.cube(-90.4, -89.2, side * 36.0 - 2.5, side * 36.0 + 2.5, 20.6, 23.6, c.dark);
    }
    // Lower dark rocker skirt, side underrun bars & rear mudflaps
    for side in [-1.0f32, 1.0] {
        let sy = side * 43.5;
        b.cube(x0, x1, sy.min(sy + side * 0.7), sy.max(sy + side * 0.7), z0, z0 + 2.4, c.trim);
        if !far {
            b.cube(-28.0, 8.0, sy.min(sy - side * 2.0), sy.max(sy - side * 2.0), 14.5, 16.5, trim);
            b.cube(-28.0, 8.0, sy.min(sy - side * 2.0), sy.max(sy - side * 2.0), 18.5, 20.5, trim);
            b.cube(-86.5, -85.0, (side * 30.0).min(side * 42.0), (side * 30.0).max(side * 42.0), 8.5, 23.8, c.dark);
        }
    }
    // Side vertical stiffener ribs & rear roll-up shutter
    if !far {
        for side in [-1.0f32, 1.0] {
            let sy = side * 43.5;
            for k in 0..5 {
                let rx = -76.0 + (k as f32) * 19.5;
                b.cube(rx - 0.8, rx + 0.8, sy.min(sy + side * 0.65), sy.max(sy + side * 0.65), z0 + 2.6, z1 - 2.6, trim);
            }
        }
        // roll-up door side channels & slats
        b.plate(x0 - 0.35, -39.5, -37.2, z0 + 1.0, z1 - 3.6, -1.0, trim);
        b.plate(x0 - 0.35, 37.2, 39.5, z0 + 1.0, z1 - 3.6, -1.0, trim);
        let mut sz = z0 + 6.0;
        while sz < z1 - 4.5 {
            b.plate(x0 - 0.3, -37.0, 37.0, sz, sz + 0.7, -1.0, trim);
            sz += 6.0;
        }
        // shutter latch handle (above the multi-lens lamps)
        b.plate(x0 - 0.6, -8.0, 8.0, z0 + 6.4, z0 + 7.6, -1.0, c.dark);
    }
    // Multi-lens rear tail lamps cleanly above the rear step bumper & upper markers
    for side in [-1.0f32, 1.0] {
        box_taillamp(b, x0, side * 32.5, z0 + 1.2, z0 + 5.6, side);
        b.m.mat = MAT_TAILLAMP + MAT_LIT;
        let ly = side * 34.0;
        b.plate(x0 - 0.45, ly - 3.0, ly + 3.0, z1 - 5.2, z1 - 2.8, -1.0, Color::rgb(168, 28, 28));
    }
    // Front upper amber markers
    b.m.mat = MAT_CARPAINT + MAT_LIT;
    for side in [-1.0f32, 1.0] {
        let ly = side * 34.0;
        b.plate(x1 + 0.45, ly - 3.0, ly + 3.0, z1 - 5.2, z1 - 2.8, 1.0, Color::rgb(200, 132, 36));
    }
}

// Ambulance: warm off-white chamfered medical box with dark crimson stripes, twin rear door windows, HVAC unit, mudflaps and multi-lens lamps.
fn ambulance_box(b: &mut Build, c: &Paint, far: bool) {
    let shell = Color::rgb(194, 194, 186);
    let roof = Color::rgb(180, 180, 172);
    let stripe = Color::rgb(154, 34, 34);
    let rail = Color::rgb(148, 152, 158);
    let x0 = -87.0;
    let x1 = 10.0;
    let y0 = -43.5;
    let y1 = 43.5;
    let z0 = 24.0;
    let z1 = 72.0;
    b.m.mat = MAT_ENAMEL;
    chamfered_box(b, x0, x1, y0, y1, z0, z1, 2.6, shell, roof);
    // corner extrusions & roof HVAC unit
    if !far {
        for side in [-1.0f32, 1.0] {
            let sy = side * 43.5;
            let ya = sy.min(sy + side * 0.45);
            let yb = sy.max(sy + side * 0.45);
            b.cube(x0 - 0.35, x0 + 1.8, ya, yb, z0, z1 - 2.6, rail);
            b.cube(x1 - 1.8, x1 + 0.35, ya, yb, z0, z1 - 2.6, rail);
        }
        // roof-mounted medical HVAC pod
        b.cube(-58.0, -24.0, -17.0, 17.0, z1 - 0.2, z1 + 4.4, Color::rgb(192, 192, 186));
        b.m.mat = MAT_PLAIN;
        b.plate(-58.2, -12.0, 12.0, z1 + 0.8, z1 + 3.2, -1.0, c.dark);
    }
    // Side rescue stripes, dark lower rocker skirt and clean compact side cross above the stripe (zero overlap)
    for side in [-1.0f32, 1.0] {
        let sy = side * 43.5;
        let sa = sy.min(sy + side * 0.55);
        let sb = sy.max(sy + side * 0.55);
        b.m.mat = MAT_ENAMEL;
        b.cube(x0 + 0.4, x1 - 0.4, sa, sb, 32.0, 37.5, stripe);
        let cx = -32.0;
        let cz = 54.0;
        b.cube(cx - 8.5, cx + 8.5, sa, sb, cz - 2.6, cz + 2.6, stripe);
        b.cube(cx - 2.6, cx + 2.6, sa, sb, cz - 8.5, cz + 8.5, stripe);
        b.m.mat = MAT_PLAIN;
        b.cube(x0, x1, sa, sb, z0, z0 + 2.2, c.trim);
        if !far {
            b.cube(-86.5, -85.0, (side * 30.0).min(side * 42.0), (side * 30.0).max(side * 42.0), 8.5, 23.8, c.dark);
            // small upper smoked side window framed in rubber gasket
            b.cube(-74.8, -56.2, sa, sb, 47.2, 62.8, c.trim);
            b.m.mat = MAT_CARGLASS;
            let wa = sy.min(sy + side * 0.85);
            let wb = sy.max(sy + side * 0.85);
            b.cube(-73.5, -57.5, wa, wb, 48.5, 61.5, Color::rgb(46, 58, 66));
            b.m.mat = MAT_ENAMEL;
        }
    }
    // Rear double-door layout: split stripe with compact central medical cross below twin smoked rear windows
    b.m.mat = MAT_ENAMEL;
    b.plate(x0 - 0.35, -42.5, -10.5, 32.0, 37.5, -1.0, stripe);
    b.plate(x0 - 0.35, 10.5, 42.5, 32.0, 37.5, -1.0, stripe);
    b.plate(x0 - 0.35, -7.2, 7.2, 32.6, 36.9, -1.0, stripe);
    b.plate(x0 - 0.35, -2.2, 2.2, 27.6, 41.9, -1.0, stripe);
    // Diamond-plate rear step bumper
    b.m.mat = MAT_PLAIN;
    b.cube(-89.4, -85.0, -43.5, 43.5, 20.0, 24.0, c.trim);
    b.m.mat = MAT_ENAMEL;
    b.quad(p(-89.2, -39.0, 24.15), p(-85.0, -39.0, 24.15), p(-85.0, 39.0, 24.15), p(-89.2, 39.0, 24.15), p(0.0, 0.0, 1.0), Color::rgb(120, 124, 130));
    if !far {
        // vertical door split seam & dark recessed handles clear of the central cross
        b.m.mat = MAT_PLAIN;
        b.plate(x0 - 0.45, -0.45, 0.45, z0 + 0.5, z1 - 3.0, -1.0, c.dark);
        b.plate(x0 - 0.5, -13.5, -10.5, 40.5, 43.2, -1.0, c.trim);
        b.plate(x0 - 0.5, 10.5, 13.5, 40.5, 43.2, -1.0, c.trim);
        // twin smoked rear door windows with black rubber gaskets (zero coplanar overlap)
        for side in [-1.0f32, 1.0] {
            let y_in = side * 6.0;
            let y_out = side * 31.0;
            let (ya, yb) = (y_in.min(y_out), y_in.max(y_out));
            b.m.mat = MAT_PLAIN;
            b.plate(x0 - 0.35, ya, yb, 46.5, 61.5, -1.0, c.trim);
            b.m.mat = MAT_CARGLASS;
            b.plate(x0 - 0.65, ya + 1.4, yb - 1.4, 47.9, 60.1, -1.0, Color::rgb(46, 58, 66));
        }
    }
    // Multi-lens rear tail lamps cleanly above the rear step bumper & upper emergency beacons
    for side in [-1.0f32, 1.0] {
        box_taillamp(b, x0, side * 32.5, z0 + 1.2, z0 + 5.6, side);
    }
    b.m.mat = MAT_CARPAINT + MAT_LIT;
    for side in [-1.0f32, 1.0] {
        let ly = side * 31.0;
        b.plate(x0 - 0.45, ly - 5.5, ly + 5.5, z1 - 6.6, z1 - 3.2, -1.0, Color::rgb(176, 36, 34));
    }
}

// Rust where water sits: low on the doors, over an arch and along the roof's edge.
fn rust(b: &mut Build, s: &Shape, c: &Paint, seed: u32) {
    let rust = Color::rgb(98, 56, 34);
    let deep = Color::rgb(64, 38, 28);
    b.m.mat = MAT_PLAIN;
    let mut h = seed.wrapping_mul(2246822519).wrapping_add(7);
    for side in [-1.0f32, 1.0] {
        for k in 0..4 {
            h = h.wrapping_mul(1664525).wrapping_add(1013904223);
            let r = (h >> 16) % 1000;
            let x = -30.0 + (r as f32) * 0.06 + if k == 3 { 42.0 } else { 0.0 } - if k == 2 { 45.0 } else { 0.0 };
            let z = if k >= 2 { 22.0 } else { SILL + 2.0 + ((h >> 8) % 4) as f32 };
            let len = 5.0 + ((h >> 4) % 9) as f32;
            let x = x.max(-84.0).min(70.0);
            on_flank(b, s, side, x, x + len, z, z + 3.5, 1.4, rust);
            on_flank(b, s, side, x + len * 0.3, x + len * 0.7, z + 0.8, z + 2.6, 0.5, deep);
        }
    }
    // blisters on the bonnet: small ragged spots by its front edge
    let up = p(0.0, 0.0, 1.0);
    for k in 0..3 {
        h = h.wrapping_mul(1664525).wrapping_add(1013904223);
        let x = 64.0 + ((h >> 16) % 12) as f32;
        let y = -26.0 + ((h >> 8) % 20) as f32 + (k as f32) * 14.0;
        let z0 = belt(s, x) + 1.9;
        let z1 = belt(s, x + 5.0) + 1.9;
        let w = 2.0 + ((h >> 4) % 4) as f32;
        b.tri(p(x, y, z0), p(x + 7.0, y + 1.0, z1), p(x + 2.0, y + w + 1.0, z0), up, mix(rust, c.body, 0.45));
        b.tri(p(x + 7.0, y + 1.0, z1), p(x + 5.0, y + w + 3.0, z1), p(x + 2.0, y + w + 1.0, z0), up, mix(deep, c.body, 0.55));
    }
}

// ---------------------------------------------------------------- wheels

// Point k of n round a wheel at radius `rad`, `y` out along the axle.
fn ring(k: usize, n: usize, rad: f32, y: f32) -> P {
    let a = (k as f32) * TWO_PI / (n as f32);
    p(rad * cos(a), y, rad * sin(a))
}

fn spoke(a: f32, rad: f32, y: f32) -> P {
    p(rad * cos(a), y, rad * sin(a))
}

// A wheel about its bone: darker charcoal tyre, brushed gunmetal/steel rim lip, recessed brake drum and tapered 5-spokes.
fn wheel(b: &mut Build, out: f32, c: &Paint, far: bool, bare: bool) {
    let n: usize = if far { 10 } else { 16 };
    let r = AXLE;
    let tyre = Color::rgb(24, 25, 28);
    let wall = Color::rgb(36, 38, 42);
    let lip_col = if bare { Color::rgb(68, 62, 56) } else { Color::rgb(118, 122, 128) };
    let spoke_col = if bare { Color::rgb(62, 56, 50) } else { Color::rgb(104, 108, 114) };
    let barrel = Color::rgb(24, 26, 30);
    let rotor = Color::rgb(52, 54, 58);
    let face = p(0.0, out, 0.0);
    for k in 0..n {
        let a = ((k as f32) + 0.5) * TWO_PI / (n as f32);
        let radial = p(cos(a), 0.0, sin(a));
        b.m.mat = MAT_PLAIN;
        // tread, shoulders, outer sidewall
        b.quad(ring(k, n, r, -out * 2.6), ring(k + 1, n, r, -out * 2.6), ring(k + 1, n, r, out * 2.4), ring(k, n, r, out * 2.4), radial, tyre);
        b.quad(ring(k, n, r, out * 2.4), ring(k + 1, n, r, out * 2.4), ring(k + 1, n, r - 1.6, out * TYRE_HALF), ring(k, n, r - 1.6, out * TYRE_HALF), p(cos(a), out, sin(a)), wall);
        b.quad(ring(k, n, r, -out * 2.6), ring(k + 1, n, r, -out * 2.6), ring(k + 1, n, r - 1.6, -out * TYRE_HALF), ring(k, n, r - 1.6, -out * TYRE_HALF), p(cos(a), -out, sin(a)), wall);
        b.quad(ring(k, n, r - 1.6, out * TYRE_HALF), ring(k + 1, n, r - 1.6, out * TYRE_HALF), ring(k + 1, n, 10.2, out * TYRE_HALF), ring(k, n, 10.2, out * TYRE_HALF), face, wall);
        // the inner face, plain
        b.tri(p(0.0, -out * TYRE_HALF, 0.0), ring(k, n, r - 1.6, -out * TYRE_HALF), ring(k + 1, n, r - 1.6, -out * TYRE_HALF), p(0.0, -out, 0.0), c.dark);
        // outer rim lip with slight bevel and inner barrel wall down to recessed dish
        b.m.mat = MAT_ENAMEL;
        b.quad(ring(k, n, 10.2, out * TYRE_HALF + 0.05), ring(k + 1, n, 10.2, out * TYRE_HALF + 0.05), ring(k + 1, n, 8.7, out * (TYRE_HALF + 0.35)), ring(k, n, 8.7, out * (TYRE_HALF + 0.35)), face, lip_col);
        b.m.mat = MAT_PLAIN;
        b.quad(ring(k, n, 8.7, out * (TYRE_HALF + 0.35)), ring(k + 1, n, 8.7, out * (TYRE_HALF + 0.35)), ring(k + 1, n, 8.7, out * (TYRE_HALF - 1.3)), ring(k, n, 8.7, out * (TYRE_HALF - 1.3)), p(-cos(a), 0.0, -sin(a)), barrel);
        b.tri(p(0.0, out * (TYRE_HALF - 1.3), 0.0), ring(k, n, 8.7, out * (TYRE_HALF - 1.3)), ring(k + 1, n, 8.7, out * (TYRE_HALF - 1.3)), face, barrel);
        if !far {
            // dark iron brake rotor behind the spokes
            b.tri(p(0.0, out * (TYRE_HALF - 1.05), 0.0), ring(k, n, 6.2, out * (TYRE_HALF - 1.05)), ring(k + 1, n, 6.2, out * (TYRE_HALF - 1.05)), face, rotor);
        }
    }
    b.m.mat = MAT_ENAMEL;
    let spokes: usize = 5;
    let y = out * (TYRE_HALF + 0.1);
    for k in 0..spokes {
        let a = (k as f32) * TWO_PI / (spokes as f32);
        b.quad(spoke(a - 0.24, 2.0, y), spoke(a - 0.15, 8.85, y), spoke(a + 0.15, 8.85, y), spoke(a + 0.24, 2.0, y), face, spoke_col);
    }
    b.m.mat = MAT_PLAIN;
    let hub: usize = if far { 5 } else { 8 };
    for k in 0..hub {
        let a0 = (k as f32) * TWO_PI / (hub as f32);
        let a1 = ((k + 1) as f32) * TWO_PI / (hub as f32);
        let yh = out * (TYRE_HALF + 0.22);
        b.tri(p(0.0, out * (TYRE_HALF + 0.32), 0.0), p(2.4 * cos(a0), yh, 2.4 * sin(a0)), p(2.4 * cos(a1), yh, 2.4 * sin(a1)), face, c.trim);
    }
}

// ---------------------------------------------------------------- the whole car

// The mesh of one variant (see variant(); a police car is BODY_POLICE) in one paint, near or far.
pub fn car_mesh(look: u8, paint: u8, far: bool) -> SkinMesh {
    let worn = look >= WORN;
    let body = look % WORN;
    let s = shape(body);
    let c = paints(body, paint, worn);
    let seed = (look as u32) * 31 + (paint as u32) * 7 + 1;
    // an old car has a dent in a door, a broken head lamp or a bare wheel, by its paint
    let side = if paint % 2 == 0 { 1.0 } else { -1.0 };
    let dent = if worn && paint % 3 != 2 { 4.0 * side } else { 0.0 };
    let cracked = if worn && paint % 3 != 0 { -side } else { 0.0 };
    let mut b = Build { m: SkinMesh::new(), bone: 0 };
    lower_body(&mut b, &s, &c, far, dent);
    arches(&mut b, body, &c, far);
    cabin(&mut b, &s, body, &c, far);
    inside(&mut b, &s, &c, far);
    if s.bed {
        bed(&mut b, &s, &c, far);
    }
    sides(&mut b, &s, body, &c, far);
    if !far && s.cab[3] < 65.0 {
        bonnet_lines(&mut b, &s, &c);
    }
    ends(&mut b, &s, body, &c, seed, far, cracked);
    if body == BODY_POLICE {
        lightbar(&mut b);
    } else if body == BODY_SPORTS {
        sports_trim(&mut b, &s, &c, far);
    } else if body == BODY_SUV {
        suv_gear(&mut b, &s, &c, far);
    } else if body == BODY_TRUCK {
        cargo_box(&mut b, &c, far);
    } else if body == BODY_AMBULANCE {
        ambulance_box(&mut b, &c, far);
        ambulance_lightbar(&mut b, s.roof_z);
    }
    if worn && !far {
        rust(&mut b, &s, &c, seed);
    }
    for i in 0..4 {
        b.bone = 1 + i;
        let out = if i % 2 == 0 { 1.0 } else { -1.0 };
        wheel(&mut b, out, &c, far, worn && i == (paint as usize) % 4);
        // the bounding radius is about the car's middle, not the wheel's
        let l = bone_rest(1 + i).length() + (WHEEL_R as f32) * 0.01;
        if l > b.m.radius {
            b.m.radius = l;
        }
    }
    if paint == BURNT {
        burn(&mut b.m);
    }
    b.m
}
