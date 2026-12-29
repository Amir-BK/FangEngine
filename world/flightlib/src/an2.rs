// an2 - the Antonov An-2 as flat-shaded low-poly meshes built in code (no data files), in the plane's model frame of geom.rs: metres,
// origin at the centre of gravity, nose to -Z, +X to the pilot's right, +Y up.
//
// The meshes are fang SkinMeshes in which every vertex follows one bone, so a pose is one matrix per bone (Renderer::draw_skinned):
//   body   8 bones: 0 the airframe (fixed), 1 rudder, 2 left elevator, 3 right elevator, 4 left aileron (upper wing), 5 right aileron,
//          6 left flap (lower wing), 7 right flap
//   prop   1 bone: the four blades and the spinner, spinning about the propeller axis
//   spinner 1 bone: the spinner cone alone, drawn with the disc (the blades mesh has its own)
//   disc   1 bone: the fast-propeller stand-in, a full ring (grey blades, yellow tips) that is the same at every angle, so the spin
//          does not show; drawn blended (DISC_ALPHA) after everything opaque, see An2::disc_part
//   low    the whole plane as one bone in under 400 triangles, for the distance
// Livery: canvas upper fuselage, a blue cheat line, grey belly, matching rudder, wing tips and cowl lip, black and yellow
// propeller. No registration or airline mark.

use fang::color::Color;
use fang::math::{cos, sin, Mat4, Quat, Vec3, PI};
use fang::render::Renderer;
use fang::skin::SkinMesh;

use crate::geom::*;

pub const BONE_BODY: usize = 0;
pub const BONE_RUDDER: usize = 1;
pub const BONE_ELEV_L: usize = 2;
pub const BONE_ELEV_R: usize = 3;
pub const BONE_AIL_L: usize = 4;
pub const BONE_AIL_R: usize = 5;
pub const BONE_FLAP_L: usize = 6;
pub const BONE_FLAP_R: usize = 7;
pub const BODY_BONES: usize = 8;

// Largest deflections, radians.
pub const MAX_ELEVATOR_DEFLECTION: f32 = 0.5;
pub const MAX_AILERON_DEFLECTION: f32 = 0.45;
pub const MAX_RUDDER_DEFLECTION: f32 = 0.5;
pub const MAX_FLAP_DEFLECTION: f32 = 0.6;
// Above this engine speed (rpm) the blades are replaced by the disc.
pub const DISC_RPM: f32 = 1000.0;
// How much of the disc's own colour is blended over what is behind it (0..255).
pub const DISC_ALPHA: u8 = 70;

const WHITE: Color = Color { r: 221, g: 212, b: 188 };
const BLUE: Color = Color { r: 71, g: 117, b: 148 };
const BELLY: Color = Color { r: 156, g: 151, b: 137 };
const SILVER: Color = Color { r: 181, g: 178, b: 161 };
const WING_TOP: Color = Color { r: 213, g: 202, b: 177 };
const WING_UNDER: Color = Color { r: 152, g: 147, b: 135 };
const DARK: Color = Color { r: 44, g: 48, b: 54 };
const STRUT: Color = Color { r: 70, g: 76, b: 84 };
pub(crate) const GLASS: Color = Color { r: 52, g: 65, b: 70 };
pub(crate) const WINDSHIELD: Color = Color { r: 89, g: 110, b: 119 };
const PANE_LIGHT: Color = Color { r: 64, g: 80, b: 86 }; // the lighter half of a cabin window
const LINING: Color = Color { r: 62, g: 68, b: 64 };
const SEAT: Color = Color { r: 88, g: 74, b: 56 };
// What a pane is made of (SkinMesh::mats): the number of worldlib's MAT_CARGLASS, glass one sees through in the richer look. So there has to
// be something behind every pane: an inside, or a dark ground where it stands on a solid wall. All else is 0, plain.
pub const PANE_MAT: u8 = 24;

fn is_glass(c: Color) -> bool {
    [GLASS, WINDSHIELD, PANE_LIGHT].iter().any(|g| c.r == g.r && c.g == g.g && c.b == g.b)
}

const TYRE: Color = Color { r: 26, g: 26, b: 28 };
const HUB: Color = Color { r: 176, g: 178, b: 184 };
const YELLOW: Color = Color { r: 226, g: 190, b: 40 };
const BLADE: Color = Color { r: 30, g: 30, b: 34 };
const COWL: Color = Color { r: 99, g: 108, b: 107 };
const METAL: Color = Color { r: 110, g: 114, b: 120 };

// What the pilot has moved: the deflections of the surfaces as the model shows them (-1..1, flaps 0..1), as Plane::surfaces() gives.
#[derive(Clone, Copy)]
pub struct Surfaces {
    pub elevator: f32, // + pulls the nose up (trailing edge up)
    pub aileron: f32,  // + rolls right (right aileron up)
    pub rudder: f32,   // + yaws right (trailing edge to the left)
    pub flaps: f32,
}

impl Surfaces {
    pub fn neutral() -> Surfaces {
        Surfaces { elevator: 0.0, aileron: 0.0, rudder: 0.0, flaps: 0.0 }
    }
}

// The bone matrices of one pose.
#[derive(Clone, Copy)]
pub struct Pose {
    pub body: [Mat4; BODY_BONES],
    pub prop: Mat4,
}

// The pivot of a movable bone and the axis it turns about (model frame), for the matrices of `pose` and for anyone who wants them.
pub fn pivot(bone: usize) -> Vec3 {
    match bone {
        BONE_RUDDER => Vec3::new(0.0, 0.5, 5.55),
        BONE_ELEV_L => Vec3::new(-1.5, 0.5, 5.74),
        BONE_ELEV_R => Vec3::new(1.5, 0.5, 5.74),
        BONE_AIL_L => Vec3::new(-6.6, 1.8, -0.08),
        BONE_AIL_R => Vec3::new(6.6, 1.8, -0.08),
        BONE_FLAP_L => Vec3::new(-2.9, -0.48, 0.2),
        BONE_FLAP_R => Vec3::new(2.9, -0.48, 0.2),
        _ => Vec3::ZERO,
    }
}

fn rudder_axis() -> Vec3 {
    Vec3::new(0.0, 2.2, 0.23).normalized()
}

fn about(p: Vec3, axis: Vec3, angle: f32) -> Mat4 {
    Mat4::translation(p).mul(&Mat4::from_quat(Quat::from_axis_angle(axis, angle)))
}

// The bone matrices for the surfaces' deflections and a propeller angle (radians).
pub fn pose(s: &Surfaces, prop_angle: f32) -> Pose {
    let x = Vec3::new(1.0, 0.0, 0.0);
    let el = -s.elevator * MAX_ELEVATOR_DEFLECTION;
    let ai = s.aileron * MAX_AILERON_DEFLECTION;
    let fl = s.flaps * MAX_FLAP_DEFLECTION;
    let mut body = [Mat4::IDENTITY; BODY_BONES];
    body[BONE_RUDDER] = about(pivot(BONE_RUDDER), rudder_axis(), -s.rudder * MAX_RUDDER_DEFLECTION);
    body[BONE_ELEV_L] = about(pivot(BONE_ELEV_L), x, el);
    body[BONE_ELEV_R] = about(pivot(BONE_ELEV_R), x, el);
    body[BONE_AIL_L] = about(pivot(BONE_AIL_L), x, ai);
    body[BONE_AIL_R] = about(pivot(BONE_AIL_R), x, -ai);
    body[BONE_FLAP_L] = about(pivot(BONE_FLAP_L), x, fl);
    body[BONE_FLAP_R] = about(pivot(BONE_FLAP_R), x, fl);
    let prop = Mat4::translation(PROP_HUB).mul(&Mat4::rotation_z(prop_angle));
    Pose { body: body, prop: prop }
}

// ------------------------------------------------------------------------------------------------ the builder

pub(crate) struct M {
    pub(crate) m: SkinMesh,
    bone: u32,
    pivot: Vec3,
}

fn centroid(r: &Vec<Vec3>) -> Vec3 {
    let mut s = Vec3::ZERO;
    for i in 0..r.len() {
        s = s + r[i];
    }
    s * (1.0 / (r.len() as f32))
}

impl M {
    pub(crate) fn new() -> M {
        M { m: SkinMesh::new(), bone: 0, pivot: Vec3::ZERO }
    }

    // The following geometry (given in model coordinates) follows `bone`, whose pivot in the model is `pivot`.
    pub(crate) fn part(&mut self, bone: usize, pivot: Vec3) {
        self.bone = bone as u32;
        self.pivot = pivot;
    }

    fn vtx(&mut self, p: Vec3) -> u32 {
        let l = p - self.pivot;
        self.m.positions.push(l);
        self.m.bones.push(self.bone);
        let r = p.length();
        if r > self.m.radius {
            self.m.radius = r;
        }
        (self.m.positions.len() - 1) as u32
    }

    // A triangle wound so that it faces the direction `out`.
    pub(crate) fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3, out: Vec3, col: Color) {
        let n = (b - a).cross(c - a);
        let ia = self.vtx(a);
        let ib = self.vtx(b);
        let ic = self.vtx(c);
        self.m.mat = if is_glass(col) { PANE_MAT } else { 0 };
        if n.dot(out) >= 0.0 {
            self.m.add_tri(ia, ib, ic, col);
        } else {
            self.m.add_tri(ia, ic, ib, col);
        }
    }

    pub(crate) fn quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, out: Vec3, col: Color) {
        self.tri(a, b, c, out, col);
        self.tri(a, c, d, out, col);
    }

    // A tube through consecutive rings of equal length (a convex section): quad k of each segment gets cols[k]; the ends are capped
    // when a cap colour is given. Every face is wound away from the loft's axis.
    pub(crate) fn loft(&mut self, rings: &Vec<Vec<Vec3>>, cols: &[Color], cap0: Option<Color>, cap1: Option<Color>) {
        let ns = rings.len();
        if ns < 2 {
            return;
        }
        let n = rings[0].len();
        for s in 0..(ns - 1) {
            let c0 = centroid(&rings[s]);
            let c1 = centroid(&rings[s + 1]);
            let ctr = (c0 + c1) * 0.5;
            for k in 0..n {
                let k1 = (k + 1) % n;
                let a = rings[s][k];
                let b = rings[s][k1];
                let c = rings[s + 1][k1];
                let d = rings[s + 1][k];
                let mid = (a + b + c + d) * 0.25;
                self.quad(a, b, c, d, mid - ctr, cols[k]);
            }
        }
        match cap0 {
            Some(col) => {
                let c0 = centroid(&rings[0]);
                let c1 = centroid(&rings[1]);
                for k in 0..n {
                    let k1 = (k + 1) % n;
                    self.tri(c0, rings[0][k], rings[0][k1], c0 - c1, col);
                }
            }
            None => {}
        }
        match cap1 {
            Some(col) => {
                let c0 = centroid(&rings[ns - 1]);
                let c1 = centroid(&rings[ns - 2]);
                for k in 0..n {
                    let k1 = (k + 1) % n;
                    self.tri(c0, rings[ns - 1][k], rings[ns - 1][k1], c0 - c1, col);
                }
            }
            None => {}
        }
    }

    // An axis-aligned box.
    pub(crate) fn cuboid(&mut self, c: Vec3, hx: f32, hy: f32, hz: f32, col: Color) {
        let r0 = vec![Vec3::new(c.x - hx, c.y - hy, c.z - hz), Vec3::new(c.x + hx, c.y - hy, c.z - hz), Vec3::new(c.x + hx, c.y + hy, c.z - hz), Vec3::new(c.x - hx, c.y + hy, c.z - hz)];
        let r1 = vec![Vec3::new(c.x - hx, c.y - hy, c.z + hz), Vec3::new(c.x + hx, c.y - hy, c.z + hz), Vec3::new(c.x + hx, c.y + hy, c.z + hz), Vec3::new(c.x - hx, c.y + hy, c.z + hz)];
        let cols = [col, col, col, col];
        self.loft(&vec![r0, r1], &cols, Some(col), Some(col));
    }

    // A streamlined rod from p0 to p1: thin across X, `d` across the other direction.
    pub(crate) fn rod(&mut self, p0: Vec3, p1: Vec3, w: f32, d: f32, col: Color) {
        let axis = (p1 - p0).normalized();
        let mut u = axis.cross(Vec3::new(0.0, 0.0, 1.0)).normalized();
        if u.length_sq() < 0.5 {
            u = Vec3::new(1.0, 0.0, 0.0);
        }
        let v = axis.cross(u).normalized();
        let a = u * (w * 0.5);
        let b = v * (d * 0.5);
        let r0 = vec![p0 + a + b, p0 - a + b, p0 - a - b, p0 + a - b];
        let r1 = vec![p1 + a + b, p1 - a + b, p1 - a - b, p1 + a - b];
        let cols = [col, col, col, col];
        self.loft(&vec![r0, r1], &cols, None, None);
    }

    // A flat plate: the polygon `poly` (points as (y, z)) extruded from x0 to x1, with a colour per edge and one for the faces.
    pub(crate) fn plate(&mut self, poly: &[(f32, f32)], x0: f32, x1: f32, edge: Color, face: Color) {
        let mut r0: Vec<Vec3> = Vec::new();
        let mut r1: Vec<Vec3> = Vec::new();
        let mut cols: Vec<Color> = Vec::new();
        for i in 0..poly.len() {
            r0.push(Vec3::new(x0, poly[i].0, poly[i].1));
            r1.push(Vec3::new(x1, poly[i].0, poly[i].1));
            cols.push(edge);
        }
        self.loft(&vec![r0, r1], &cols, Some(face), Some(face));
    }

    // A cylinder about the X axis: centre, radius, half width, sides; tread colour and cap colour.
    fn wheel(&mut self, c: Vec3, r: f32, hw: f32, sides: usize, tread: Color, cap: Color) {
        let mut r0: Vec<Vec3> = Vec::new();
        let mut r1: Vec<Vec3> = Vec::new();
        let mut cols: Vec<Color> = Vec::new();
        for k in 0..sides {
            let a = (k as f32) * 2.0 * PI / (sides as f32);
            r0.push(Vec3::new(c.x - hw, c.y + r * sin(a), c.z + r * cos(a)));
            r1.push(Vec3::new(c.x + hw, c.y + r * sin(a), c.z + r * cos(a)));
            cols.push(tread);
        }
        self.loft(&vec![r0, r1], &cols, Some(cap), Some(cap));
    }
}

// ------------------------------------------------------------------------------------------------ the fuselage

// stations: z, half width, bottom, top, chamfer
const FUS: [[f32; 5]; 9] = [
    [-4.5, 0.60, -0.66, 0.95, 0.12],
    [-3.7, 0.78, -0.86, 1.05, 0.18],
    [-2.4, 0.90, -0.98, 1.15, 0.20],
    [-0.5, 0.95, -1.00, 1.15, 0.20],
    [1.6, 0.95, -1.00, 1.10, 0.20],
    [2.8, 0.85, -0.95, 1.00, 0.18],
    [4.3, 0.55, -0.72, 0.78, 0.12],
    [5.7, 0.30, -0.52, 0.52, 0.08],
    [6.6, 0.12, -0.42, 0.34, 0.04],
];

// half width, bottom and top of the fuselage at z (straight lines between the stations)
fn fus_at(z: f32) -> (f32, f32, f32) {
    for i in 0..(FUS.len() - 1) {
        let a = FUS[i];
        let b = FUS[i + 1];
        if z >= a[0] && z <= b[0] {
            let t = (z - a[0]) / (b[0] - a[0]);
            return (a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t);
        }
    }
    (FUS[0][1], FUS[0][2], FUS[0][3])
}

pub(crate) fn fus_ring(s: &[f32; 5]) -> Vec<Vec3> {
    let z = s[0];
    let hw = s[1];
    let bot = s[2];
    let top = s[3];
    let c = s[4];
    let h = top - bot;
    let hi = bot + 0.46 * h;
    let lo = bot + 0.34 * h;
    vec![
        Vec3::new(-hw + c, top, z),
        Vec3::new(hw - c, top, z),
        Vec3::new(hw, top - c, z),
        Vec3::new(hw, hi, z),
        Vec3::new(hw, lo, z),
        Vec3::new(hw, bot + c, z),
        Vec3::new(hw - c, bot, z),
        Vec3::new(-hw + c, bot, z),
        Vec3::new(-hw, bot + c, z),
        Vec3::new(-hw, lo, z),
        Vec3::new(-hw, hi, z),
        Vec3::new(-hw, top - c, z),
    ]
}

fn fuselage(m: &mut M) {
    m.part(BONE_BODY, Vec3::ZERO);
    let mut rings: Vec<Vec<Vec3>> = Vec::new();
    for i in 0..FUS.len() {
        rings.push(fus_ring(&FUS[i]));
    }
    let cols = [WHITE, WHITE, WHITE, BLUE, BELLY, BELLY, BELLY, BELLY, BELLY, BLUE, WHITE, WHITE];
    m.loft(&rings, &cols, Some(DARK), Some(WHITE));
    // Cargo door aft of the windows. Follow the changing section instead of
    // floating a straight panel out over the taper of the tail.
    for side in [-1.0f32, 1.0] {
        let skin = |z: f32, y: f32, d: f32| Vec3::new(side * (fus_at(z).0 + d), y, z);
        let out = Vec3::new(side, 0.0, 0.0);
        for (a, z) in [(2.19, 2.8), (2.8, 3.22)] {
            for h in [-0.56, 0.57] {
                m.rod(skin(a, h, 0.012), skin(z, h, 0.012), 0.032, 0.028, STRUT);
            }
        }
        for z in [2.19, 3.22] {
            m.rod(skin(z, -0.56, 0.012), skin(z, 0.57, 0.012), 0.03, 0.03, STRUT);
        }
        m.rod(skin(2.29, 0.11, 0.04), skin(2.51, 0.11, 0.04), 0.05, 0.055, DARK);
        for z in [2.34, 2.95] {
            m.rod(skin(z, -0.49, 0.0), skin(z, -1.08, 0.15), 0.035, 0.035, STRUT);
        }
        m.rod(skin(2.34, -1.08, 0.15), skin(2.95, -1.08, 0.15), 0.06, 0.09, STRUT);
        // Exhaust streak below the cockpit and a replacement sheet on the rear fuselage.
        m.quad(skin(-3.68, -0.4, 0.016), skin(-3.68, -0.64, 0.016), skin(-2.44, -0.66, 0.016), skin(-2.61, -0.58, 0.016), out, Color::rgb(110, 100, 87));
        m.quad(skin(3.38, 0.26, 0.012), skin(3.41, -0.34, 0.012), skin(4.06, -0.28, 0.012), skin(4.02, 0.29, 0.012), out, Color::rgb(180, 164, 128));
    }
    // the cabin windows: two rows of rounded panes standing a hand off the wall
    for side in 0..2 {
        let sg = if side == 0 { -1.0 } else { 1.0 };
        let zs = [-1.35, -0.7, -0.05, 0.6, 1.25, 1.9];
        for w in 0..zs.len() {
            let z = zs[w];
            let (hw, bot, top) = fus_at(z);
            let cy = bot + 0.69 * (top - bot);
            let x = sg * (hw + 0.028);
            window(m, x, cy, z, 0.21, 0.21, sg);
        }
        // two small panes for the cockpit's side glass
        let (hw, bot, top) = fus_at(-3.15);
        window(m, sg * (hw + 0.04), bot + 0.69 * (top - bot), -3.15, 0.24, 0.2, sg);
    }
}

// an eight-sided pane in the plane x = const, facing sg along X
fn window(m: &mut M, x: f32, cy: f32, cz: f32, hz: f32, hy: f32, sg: f32) {
    let mut ring: Vec<Vec3> = Vec::new();
    for k in 0..8 {
        let a = (k as f32) * PI / 4.0 + PI / 8.0;
        ring.push(Vec3::new(x, cy + hy * 1.1 * sin(a), cz + hz * 1.1 * cos(a)));
    }
    let c = Vec3::new(x, cy, cz);
    for k in 0..8 {
        let out = Vec3::new(sg, 0.0, 0.0);
        let a = ring[k];
        let b = ring[(k + 1) % 8];
        let rim = |v: Vec3| c + (v - c) * 1.17 - out * 0.018;
        m.quad(a, b, rim(b), rim(a), out, STRUT);
        m.tri(c, a, b, out, if k < 4 { GLASS } else { PANE_LIGHT });
        let ground = out * 0.016; // the wall behind it has no hole
        m.tri(c - ground, a - ground, b - ground, out, DARK);
    }
}

// the glazed, bulged cockpit: a roof of glass that rises from the nose of the cabin and sinks back into it
fn canopy(m: &mut M) {
    // z, base half width, top half width, base y, top y
    let st = [[-4.0, 0.55, 0.32, 0.9, 0.95], [-3.55, 0.76, 0.5, 0.98, 1.45], [-2.0, 0.86, 0.58, 1.06, 1.52], [-1.3, 0.90, 0.6, 1.1, 1.3]];
    let mut rings: Vec<Vec<Vec3>> = Vec::new();
    for i in 0..st.len() {
        let s = st[i];
        rings.push(vec![Vec3::new(-s[1], s[3], s[0]), Vec3::new(-s[2], s[4], s[0]), Vec3::new(s[2], s[4], s[0]), Vec3::new(s[1], s[3], s[0])]);
    }
    // Split windscreen, brow and side pillars of the raised cockpit.
    for k in 0..3 {
        let a = &rings[k];
        let b = &rings[k + 1];
        for j in 0..4 {
            m.rod(a[j], b[j], 0.058, 0.058, WHITE);
        }
        for j in 0..3 {
            m.rod(a[j], a[j + 1], 0.06, 0.06, WHITE);
        }
        if k == 1 {
            for j in [0, 2] {
                m.rod((a[j] + b[j]) * 0.5, (a[j + 1] + b[j + 1]) * 0.5, 0.052, 0.052, WHITE);
            }
        }
    }
    m.rod(Vec3::new(0.0, 0.96, -4.0), Vec3::new(0.0, 1.46, -3.55), 0.05, 0.05, WHITE);
    let cols = [GLASS, WINDSHIELD, GLASS, WHITE];
    m.loft(&rings, &cols, Some(WINDSHIELD), Some(WHITE));
    cockpit(m, &st);
}

// What is seen through the canopy (`st`: its stations). The roof of the fuselage goes on under it, so the inside is a dark deck just over that
// roof, from pane to pane, with the backs of the two seats and the top of the instrument panel standing out of it, and a wall behind.
fn cockpit(m: &mut M, st: &[[f32; 5]; 4]) {
    // the canopy's half width at a height, and its top, at z
    let section = |z: f32| {
        let mut k = 0;
        while k < 2 && z > st[k + 1][0] {
            k += 1;
        }
        let t = (z - st[k][0]) / (st[k + 1][0] - st[k][0]);
        let at = |i: usize| st[k][i] + (st[k + 1][i] - st[k][i]) * t;
        (at(1), at(2), at(3), at(4))
    };
    let half = |z: f32, y: f32| {
        let (wide, narrow, base, top) = section(z);
        wide + (narrow - wide) * (y - base) / (top - base) - 0.012
    };
    let deck = |z: f32| fus_at(z).2 + 0.015;
    let up = Vec3::new(0.0, 1.0, 0.0);
    let rows = [-3.86, -3.7, -3.55, -2.4, -2.0, -1.36];
    for k in 0..rows.len() - 1 {
        let (a, b) = (rows[k], rows[k + 1]);
        let (wa, wb) = (half(a, deck(a)), half(b, deck(b)));
        m.quad(Vec3::new(-wa, deck(a), a), Vec3::new(wa, deck(a), a), Vec3::new(wb, deck(b), b), Vec3::new(-wb, deck(b), b), up, DARK);
    }
    let z = rows[rows.len() - 1];
    let (low, high) = (deck(z), section(z).3 - 0.01);
    let (wl, wh) = (half(z, low), half(z, high));
    m.quad(Vec3::new(-wl, low, z), Vec3::new(wl, low, z), Vec3::new(wh, high, z), Vec3::new(-wh, high, z), Vec3::new(0.0, 0.0, -1.0), LINING);
    m.cuboid(Vec3::new(0.0, 1.12, -3.42), 0.5, 0.07, 0.09, LINING);
    for side in [-1.0f32, 1.0] {
        m.cuboid(Vec3::new(side * -PILOT_EYE.x, 1.22, PILOT_EYE.z + 0.27), 0.2, 0.1, 0.045, SEAT);
    }
}

// the engine: the cowl, the open front with its nine cylinder heads and the dark inside, the exhaust collector
fn engine(m: &mut M) {
    m.part(BONE_BODY, Vec3::ZERO);
    let cy = 0.25;
    // z, radius
    let st = [[-4.45, 0.74], [-4.7, 0.84], [-5.05, 0.87], [-5.3, 0.84]];
    let sides = 12;
    let mut rings: Vec<Vec<Vec3>> = Vec::new();
    for i in 0..st.len() {
        let mut r: Vec<Vec3> = Vec::new();
        for k in 0..sides {
            let a = (k as f32) * 2.0 * PI / (sides as f32);
            r.push(Vec3::new(st[i][1] * cos(a), cy + st[i][1] * sin(a), st[i][0]));
        }
        rings.push(r);
    }
    let cols = [COWL; 12];
    m.loft(&rings, &cols, None, None);
    // the lip, a lighter ring around the front
    let mut lip: Vec<Vec<Vec3>> = Vec::new();
    let zr = [[-5.3, 0.84], [-5.34, 0.8], [-5.36, 0.66]];
    for i in 0..zr.len() {
        let mut r: Vec<Vec3> = Vec::new();
        for k in 0..sides {
            let a = (k as f32) * 2.0 * PI / (sides as f32);
            r.push(Vec3::new(zr[i][1] * cos(a), cy + zr[i][1] * sin(a), zr[i][0]));
        }
        lip.push(r);
    }
    // Return the lip to the dark backplate. Without this inner wall the sky
    // can show through the cowling at an oblique angle.
    let lc = [BLUE; 12];
    m.loft(&lip, &lc, None, None);
    // the dark inside of the cowl and the cylinder heads on it
    let mut inner: Vec<Vec3> = Vec::new();
    for k in 0..sides {
        let a = (k as f32) * 2.0 * PI / (sides as f32);
        inner.push(Vec3::new(0.66 * cos(a), cy + 0.66 * sin(a), -5.0));
    }
    for k in 0..sides {
        let j = (k + 1) % sides;
        let inward = Vec3::new(0.0, cy, -5.0) - inner[k];
        m.quad(lip[2][k], lip[2][j], inner[j], inner[k], inward, STRUT);
    }
    let c = Vec3::new(0.0, cy, -5.0);
    for k in 0..sides {
        m.tri(c, inner[k], inner[(k + 1) % sides], Vec3::new(0.0, 0.0, -1.0), DARK);
    }
    for k in 0..9 {
        let a = (k as f32) * 2.0 * PI / 9.0;
        m.cuboid(Vec3::new(0.46 * cos(a), cy + 0.46 * sin(a), -5.08), 0.09, 0.09, 0.09, METAL);
        let ray = |r: f32, z: f32| Vec3::new(r * cos(a), cy + r * sin(a), z);
        m.rod(ray(0.16, -5.22), ray(0.48, -5.18), 0.068, 0.076, SILVER);
        m.rod(ray(0.47, -5.12), ray(0.65, -5.12), 0.23, 0.16, STRUT);
    }
    // Curved exhaust collector runs back from the lower cowl.
    m.rod(Vec3::new(-0.43, -0.32, -4.66), Vec3::new(-0.68, -0.53, -4.23), 0.155, 0.155, STRUT);
    m.rod(Vec3::new(-0.68, -0.53, -4.23), Vec3::new(-0.82, -0.55, -3.63), 0.155, 0.155, DARK);
    // the gear housing in the middle
    let mut hubr: Vec<Vec<Vec3>> = Vec::new();
    for zz in 0..2 {
        let z = if zz == 0 { -5.0 } else { -5.34 };
        let mut r: Vec<Vec3> = Vec::new();
        for k in 0..8 {
            let a = (k as f32) * PI / 4.0;
            r.push(Vec3::new(0.2 * cos(a), cy + 0.2 * sin(a), z));
        }
        hubr.push(r);
    }
    let hc = [METAL; 8];
    m.loft(&hubr, &hc, None, Some(METAL));
}

// ------------------------------------------------------------------------------------------------ wings and tail

// the section of a wing: heights above and below the chord line at chord fractions
const PT: [f32; 5] = [0.0, 0.1, 0.3, 0.8, 1.0];
const PU: [f32; 5] = [0.0, 0.068, 0.098, 0.05, 0.012];
const PL: [f32; 5] = [0.0, -0.032, -0.04, -0.012, 0.004];

fn prof(t: f32, a: &[f32; 5]) -> f32 {
    for i in 0..4 {
        if t >= PT[i] && t <= PT[i + 1] {
            let f = (t - PT[i]) / (PT[i + 1] - PT[i]);
            return a[i] + (a[i + 1] - a[i]) * f;
        }
    }
    a[4]
}

// the section ring of the part of the wing in front of the hinge at chord fraction h (seven points), at spanwise x
fn sec_pt(x: f32, y0: f32, z_le: f32, chord: f32, t: f32, up: bool) -> Vec3 {
    let yy = if up { prof(t, &PU) } else { prof(t, &PL) };
    Vec3::new(x, y0 + yy * chord, z_le + t * chord)
}

fn ring_main(x: f32, y0: f32, z_le: f32, chord: f32, h: f32) -> Vec<Vec3> {
    vec![
        sec_pt(x, y0, z_le, chord, 0.0, true),
        sec_pt(x, y0, z_le, chord, 0.1, true),
        sec_pt(x, y0, z_le, chord, 0.3, true),
        sec_pt(x, y0, z_le, chord, h, true),
        sec_pt(x, y0, z_le, chord, h, false),
        sec_pt(x, y0, z_le, chord, 0.3, false),
        sec_pt(x, y0, z_le, chord, 0.1, false),
    ]
}

// the section ring of the part behind the hinge (four points)
fn ring_aft(x: f32, y0: f32, z_le: f32, chord: f32, h: f32) -> Vec<Vec3> {
    vec![
        sec_pt(x, y0, z_le, chord, h, true),
        sec_pt(x, y0, z_le, chord, 1.0, true),
        sec_pt(x, y0, z_le, chord, 1.0, false),
        sec_pt(x, y0, z_le, chord, h, false),
    ]
}

fn shrink(r: &Vec<Vec3>, k: f32, dx: f32) -> Vec<Vec3> {
    let c = centroid(r);
    let mut o: Vec<Vec3> = Vec::new();
    for i in 0..r.len() {
        let p = c + (r[i] - c) * k;
        o.push(Vec3::new(p.x + dx, p.y, p.z));
    }
    o
}

// The part of a wing in front of the hinge from x0 to x1 (x0 < x1): top colour, bottom colour; `tip` is -1 for a rounded tip at x0,
// +1 at x1, 0 for none.
fn wing_main(m: &mut M, x0: f32, x1: f32, y0: f32, z_le: f32, chord: f32, h: f32, top: Color, bottom: Color, tip: i32) {
    let a = ring_main(x0, y0, z_le, chord, h);
    let b = ring_main(x1, y0, z_le, chord, h);
    let cols = [top, top, top, top, bottom, bottom, bottom];
    let mut rings = vec![a.clone(), b.clone()];
    if tip > 0 {
        rings.push(shrink(&b, 0.35, 0.35));
    }
    if tip < 0 {
        rings.insert(0, shrink(&a, 0.35, -0.35));
    }
    m.loft(&rings, &cols, Some(top), Some(top));
}

fn wing_aft(m: &mut M, x0: f32, x1: f32, y0: f32, z_le: f32, chord: f32, h: f32, top: Color, bottom: Color) {
    let a = ring_aft(x0, y0, z_le, chord, h);
    let b = ring_aft(x1, y0, z_le, chord, h);
    let cols = [top, top, bottom, bottom];
    m.loft(&vec![a, b], &cols, Some(top), Some(top));
}

const UP_Y: f32 = 1.68; // the upper wing's chord line
const UP_Z: f32 = -2.0;
const UP_C: f32 = 2.4;
const LO_Y: f32 = -0.58; // the lower wing's chord line
const LO_Z: f32 = -1.4;
const LO_C: f32 = 2.0;
const HINGE: f32 = 0.8;

fn wings(m: &mut M) {
    // Rib tapes and patches lie on the actual flat spans of the airfoil, clear of the hinges.
    for (y, z, chord, ribs) in [(UP_Y, UP_Z, UP_C, 9), (LO_Y, LO_Z, LO_C, 7)] {
        for side in [-1.0f32, 1.0] {
            let at = |x, t| sec_pt(x * side, y, z, chord, t, true) + Vec3::new(0.0, 0.009, 0.0);
            let up = Vec3::new(0.0, 1.0, 0.0);
            for i in 1..=ribs {
                let x = 0.86 * i as f32;
                for (a, b) in [(0.1, 0.3), (0.3, 0.79)] {
                    m.quad(at(x, a), at(x + 0.035, a), at(x + 0.035, b), at(x, b), up, Color::rgb(184, 173, 150));
                }
            }
            let x = if side > 0.0 { 4.38 } else { 2.65 };
            m.quad(at(x, 0.36), at(x + 0.67, 0.33), at(x + 0.73, 0.68), at(x, 0.71), up, Color::rgb(194, 178, 144));
        }
    }
    // upper wing: main part over the whole span in three pieces (blue tips), the fixed aft part in the middle, the ailerons
    m.part(BONE_BODY, Vec3::ZERO);
    wing_main(m, -8.1, 8.1, UP_Y, UP_Z, UP_C, HINGE, WING_TOP, WING_UNDER, 0);
    wing_main(m, -8.75, -8.1, UP_Y, UP_Z, UP_C, HINGE, BLUE, BLUE, -1);
    wing_main(m, 8.1, 8.75, UP_Y, UP_Z, UP_C, HINGE, BLUE, BLUE, 1);
    wing_aft(m, -4.4, 4.4, UP_Y, UP_Z, UP_C, HINGE, WING_TOP, WING_UNDER);
    wing_aft(m, -9.1, -8.7, UP_Y, UP_Z, UP_C, HINGE, BLUE, BLUE);
    wing_aft(m, 8.7, 9.1, UP_Y, UP_Z, UP_C, HINGE, BLUE, BLUE);
    m.part(BONE_AIL_L, pivot(BONE_AIL_L));
    wing_aft(m, -8.7, -4.4, UP_Y, UP_Z, UP_C, HINGE, WING_TOP, WING_UNDER);
    m.part(BONE_AIL_R, pivot(BONE_AIL_R));
    wing_aft(m, 4.4, 8.7, UP_Y, UP_Z, UP_C, HINGE, WING_TOP, WING_UNDER);
    // lower wing: shorter, flaps on the inner trailing edge
    m.part(BONE_BODY, Vec3::ZERO);
    wing_main(m, -6.2, 6.2, LO_Y, LO_Z, LO_C, HINGE, WING_TOP, WING_UNDER, 0);
    wing_main(m, -6.75, -6.2, LO_Y, LO_Z, LO_C, HINGE, BLUE, BLUE, -1);
    wing_main(m, 6.2, 6.75, LO_Y, LO_Z, LO_C, HINGE, BLUE, BLUE, 1);
    wing_aft(m, -1.0, 1.0, LO_Y, LO_Z, LO_C, HINGE, WING_TOP, WING_UNDER);
    wing_aft(m, -7.1, -4.8, LO_Y, LO_Z, LO_C, HINGE, WING_TOP, WING_UNDER);
    wing_aft(m, 4.8, 7.1, LO_Y, LO_Z, LO_C, HINGE, WING_TOP, WING_UNDER);
    m.part(BONE_FLAP_L, pivot(BONE_FLAP_L));
    wing_aft(m, -4.8, -1.0, LO_Y, LO_Z, LO_C, HINGE, WING_TOP, WING_UNDER);
    m.part(BONE_FLAP_R, pivot(BONE_FLAP_R));
    wing_aft(m, 1.0, 4.8, LO_Y, LO_Z, LO_C, HINGE, WING_TOP, WING_UNDER);
    m.part(BONE_BODY, Vec3::ZERO);
}

fn struts(m: &mut M) {
    m.part(BONE_BODY, Vec3::ZERO);
    let up_f = UP_Y - 0.05;
    let lo_t = LO_Y + 0.05;
    for side in 0..2 {
        let s = if side == 0 { -1.0 } else { 1.0 };
        // the I-struts of the interplane bracing: two pairs a side, front and rear spar
        let xs = [3.6, 6.3];
        for i in 0..2 {
            let x = s * xs[i];
            m.rod(Vec3::new(x, lo_t, LO_Z + 0.45), Vec3::new(x * 1.01, up_f, UP_Z + 0.5), 0.07, 0.2, STRUT);
            m.rod(Vec3::new(x, lo_t, LO_Z + 1.35), Vec3::new(x * 1.01, up_f, UP_Z + 1.65), 0.07, 0.2, STRUT);
        }
        // the cabane over the cabin: two struts a side from the roof to the upper wing
        m.rod(Vec3::new(s * 0.62, 1.0, -1.9), Vec3::new(s * 1.2, up_f, UP_Z + 0.4), 0.09, 0.16, STRUT);
        m.rod(Vec3::new(s * 0.62, 1.0, -0.4), Vec3::new(s * 1.2, up_f, UP_Z + 1.7), 0.09, 0.16, STRUT);
        // the bracing wires: crossed between the strut feet and heads
        m.rod(Vec3::new(s * 3.6, lo_t, LO_Z + 0.45), Vec3::new(s * 6.3, up_f, UP_Z + 0.5), 0.03, 0.03, DARK);
        m.rod(Vec3::new(s * 6.3, lo_t, LO_Z + 0.45), Vec3::new(s * 3.6, up_f, UP_Z + 0.5), 0.03, 0.03, DARK);
    }
}

fn tail(m: &mut M) {
    // tailplane: the fixed front part and two elevators, braced from below
    m.part(BONE_BODY, Vec3::ZERO);
    let y = 0.45;
    let z_le = 4.9;
    let c = 1.4;
    let h = 0.6;
    wing_main(m, -2.7, 2.7, y, z_le, c, h, WHITE, BELLY, 0);
    wing_main(m, -2.9, -2.7, y, z_le, c, h, WHITE, BELLY, -1);
    wing_main(m, 2.7, 2.9, y, z_le, c, h, WHITE, BELLY, 1);
    wing_aft(m, -0.35, 0.35, y, z_le, c, h, WHITE, BELLY);
    m.part(BONE_ELEV_L, pivot(BONE_ELEV_L));
    wing_aft(m, -2.9, -0.35, y, z_le, c, h, WHITE, BELLY);
    m.part(BONE_ELEV_R, pivot(BONE_ELEV_R));
    wing_aft(m, 0.35, 2.9, y, z_le, c, h, WHITE, BELLY);
    m.part(BONE_BODY, Vec3::ZERO);
    for side in 0..2 {
        let s = if side == 0 { -1.0 } else { 1.0 };
        m.rod(Vec3::new(s * 0.4, -0.38, 5.4), Vec3::new(s * 1.7, 0.41, 5.45), 0.05, 0.12, STRUT);
    }
    // the fin, with a long fillet forward onto the fuselage, and the rudder
    let fin = [(0.95, 2.7), (2.7, 5.25), (2.7, 5.78), (0.5, 5.55), (0.4, 4.0)];
    m.plate(&fin, -0.05, 0.05, WHITE, BLUE);
    m.part(BONE_RUDDER, pivot(BONE_RUDDER));
    let rud = [(0.5, 5.55), (2.7, 5.78), (2.65, 6.45), (0.38, 6.62)];
    m.plate(&rud, -0.045, 0.045, BLUE, BLUE);
    m.part(BONE_BODY, Vec3::ZERO);
}

fn gear(m: &mut M) {
    m.part(BONE_BODY, Vec3::ZERO);
    for side in 0..2 {
        let s = if side == 0 { -1.0 } else { 1.0 };
        let axle = Vec3::new(s * 1.75, -1.65, MAIN_LEFT.z);
        m.rod(Vec3::new(s * 0.62, -0.95, -0.95), axle + Vec3::new(s * 0.05, 0.05, 0.0), 0.12, 0.18, STRUT);
        m.rod(Vec3::new(s * 0.62, -0.95, -0.1), axle + Vec3::new(s * 0.05, 0.05, 0.0), 0.08, 0.12, STRUT);
        m.rod(Vec3::new(s * 0.2, -0.98, -0.5), Vec3::new(s * 0.2, -0.98, -0.5) + Vec3::new(s * 1.5, -0.5, 0.0), 0.05, 0.06, STRUT);
        m.rod(axle, Vec3::new(s * 0.85, -0.48, -1.49), 0.085, 0.085, SILVER);
        m.wheel(Vec3::new(s * 1.78, -1.65, MAIN_LEFT.z), 0.23, 0.165, 10, STRUT, METAL);
        m.wheel(Vec3::new(s * 1.78, -1.65, MAIN_LEFT.z), MAIN_WHEEL_RADIUS, 0.14, 12, TYRE, HUB);
    }
    // the tail wheel on its leaf
    m.rod(Vec3::new(0.0, -0.4, 4.95), Vec3::new(0.0, -0.82, 5.3), 0.1, 0.08, STRUT);
    m.wheel(Vec3::new(0.0, -0.82, 5.3), TAIL_WHEEL_RADIUS, 0.05, 8, TYRE, HUB);
}

// the propeller: four blades, twisted, black with yellow tips, and a spinner (the spin axis is local Z through the origin)
pub fn prop_mesh() -> SkinMesh {
    let mut m = M::new();
    m.part(0, PROP_HUB);
    let o = PROP_HUB;
    for b in 0..4 {
        let a = (b as f32) * PI / 2.0;
        let rad = Vec3::new(cos(a), sin(a), 0.0);
        let tan = Vec3::new(-sin(a), cos(a), 0.0);
        let ax = Vec3::new(0.0, 0.0, 1.0);
        // two sections: root and the start of the yellow tip, then the tip
        let secs = [[0.3f32, 0.2, 0.55], [1.5, 0.14, 0.28], [1.8, 0.12, 0.2]];
        let mut rings: Vec<Vec<Vec3>> = Vec::new();
        for i in 0..3 {
            let r = secs[i][0];
            let w = secs[i][1];
            let ph = secs[i][2];
            let ch = tan * cos(ph) + ax * sin(ph);
            let thick = ax * cos(ph) - tan * sin(ph);
            let c = o + rad * r;
            rings.push(vec![c + ch * w + thick * 0.012, c - ch * w + thick * 0.012, c - ch * w - thick * 0.012, c + ch * w - thick * 0.012]);
        }
        let cols = [BLADE, BLADE, BLADE, BLADE];
        let tipcols = [YELLOW; 4];
        // the blade proper (root to 1.5) and the tip (1.5 to 1.8)
        m.loft(&vec![rings[0].clone(), rings[1].clone()], &cols, Some(BLADE), None);
        m.loft(&vec![rings[1].clone(), rings[2].clone()], &tipcols, None, Some(YELLOW));
    }
    spinner(&mut m);
    m.m
}

// the spinner alone, for the plane with the disc
pub fn spinner_mesh() -> SkinMesh {
    let mut m = M::new();
    m.part(0, PROP_HUB);
    spinner(&mut m);
    m.m
}

// a cone from the hub forward (the part of the propeller mesh must be set)
fn spinner(m: &mut M) {
    let o = PROP_HUB;
    let mut rr: Vec<Vec<Vec3>> = Vec::new();
    let st = [[0.0f32, 0.3], [-0.2, 0.26], [-0.4, 0.0]];
    for i in 0..3 {
        let mut r: Vec<Vec3> = Vec::new();
        for k in 0..8 {
            let a = (k as f32) * PI / 4.0;
            r.push(o + Vec3::new(st[i][1] * cos(a), st[i][1] * sin(a), st[i][0]));
        }
        rr.push(r);
    }
    let sc = [BLUE; 8];
    m.loft(&rr, &sc, Some(BLUE), None);
}

fn polar(o: Vec3, r: f32, a: f32) -> Vec3 {
    o + Vec3::new(r * cos(a), r * sin(a), 0.0)
}

// the propeller disc: a full ring in 24 segments, radius 0.3 to 1.5 grey and 1.5 to 1.8 yellow, both faces (the renderer culls backfaces)
pub fn disc_mesh() -> SkinMesh {
    let mut m = M::new();
    m.part(0, PROP_HUB);
    let o = PROP_HUB;
    let segs = 24;
    let fwd = Vec3::new(0.0, 0.0, -1.0);
    for w in 0..segs {
        let a0 = (w as f32) * 2.0 * PI / (segs as f32);
        let a1 = ((w + 1) as f32) * 2.0 * PI / (segs as f32);
        m.quad(polar(o, 0.3, a0), polar(o, 1.5, a0), polar(o, 1.5, a1), polar(o, 0.3, a1), fwd, BLADE);
        m.quad(polar(o, 0.3, a0), polar(o, 1.5, a0), polar(o, 1.5, a1), polar(o, 0.3, a1), -fwd, BLADE);
        m.quad(polar(o, 1.5, a0), polar(o, 1.8, a0), polar(o, 1.8, a1), polar(o, 1.5, a1), fwd, YELLOW);
        m.quad(polar(o, 1.5, a0), polar(o, 1.8, a0), polar(o, 1.8, a1), polar(o, 1.5, a1), -fwd, YELLOW);
    }
    m.m
}

// ------------------------------------------------------------------------------------------------ the low-detail plane

fn low_mesh() -> SkinMesh {
    let mut m = M::new();
    m.part(0, Vec3::ZERO);
    // fuselage in six stations of six points
    let st = [[-4.5, 0.55, -0.6, 0.9], [-2.4, 0.9, -0.95, 1.1], [1.6, 0.95, -1.0, 1.05], [4.3, 0.5, -0.7, 0.7], [6.6, 0.1, -0.4, 0.3]];
    let mut rings: Vec<Vec<Vec3>> = Vec::new();
    for i in 0..st.len() {
        let z = st[i][0];
        let hw = st[i][1];
        let bot = st[i][2];
        let top = st[i][3];
        let mid = bot + 0.45 * (top - bot);
        rings.push(vec![Vec3::new(-hw * 0.6, top, z), Vec3::new(hw * 0.6, top, z), Vec3::new(hw, mid, z), Vec3::new(hw * 0.6, bot, z), Vec3::new(-hw * 0.6, bot, z), Vec3::new(-hw, mid, z)]);
    }
    let cols = [WHITE, WHITE, BELLY, BELLY, BELLY, WHITE];
    m.loft(&rings, &cols, Some(DARK), Some(WHITE));
    // cowl: a short eight-sided drum
    let mut cr: Vec<Vec<Vec3>> = Vec::new();
    for zz in 0..2 {
        let z = if zz == 0 { -4.45 } else { -5.3 };
        let mut r: Vec<Vec3> = Vec::new();
        for k in 0..8 {
            let a = (k as f32) * PI / 4.0;
            r.push(Vec3::new(0.85 * cos(a), 0.25 + 0.85 * sin(a), z));
        }
        cr.push(r);
    }
    let cc = [BLUE; 8];
    m.loft(&cr, &cc, Some(COWL), Some(DARK));
    // wings as plain slabs
    m.cuboid(Vec3::new(0.0, UP_Y + 0.05, UP_Z + 1.2), 9.1, 0.1, 1.2, WING_TOP);
    m.cuboid(Vec3::new(0.0, LO_Y + 0.05, LO_Z + 1.0), 7.1, 0.08, 1.0, WING_TOP);
    // tail
    m.cuboid(Vec3::new(0.0, 0.5, 5.6), 2.8, 0.06, 0.7, WHITE);
    let fin = [(0.4, 3.2), (2.7, 5.3), (2.7, 6.45), (0.4, 6.6)];
    m.plate(&fin, -0.05, 0.05, WHITE, BLUE);
    // struts as flat ribbons, gear as two stubs and two boxes
    for side in 0..2 {
        let s = if side == 0 { -1.0 } else { 1.0 };
        m.rod(Vec3::new(s * 4.0, LO_Y, -0.6), Vec3::new(s * 4.0, UP_Y, -0.9), 0.1, 0.25, STRUT);
        m.rod(Vec3::new(s * 6.2, LO_Y, -0.6), Vec3::new(s * 6.2, UP_Y, -0.9), 0.1, 0.25, STRUT);
        m.rod(Vec3::new(s * 0.6, -0.95, -0.5), Vec3::new(s * 1.75, -1.65, MAIN_LEFT.z), 0.1, 0.15, STRUT);
        m.cuboid(Vec3::new(s * 1.78, -1.65, MAIN_LEFT.z), 0.14, 0.5, 0.5, TYRE);
    }
    m.cuboid(Vec3::new(0.0, -0.82, 5.3), 0.05, 0.2, 0.2, TYRE);
    m.m
}

// ------------------------------------------------------------------------------------------------ the whole

// One mesh of the plane to be drawn and the bone matrices it is posed with (see An2::parts).
pub struct Part<'a> {
    pub mesh: &'a SkinMesh,
    pub bones: Vec<Mat4>,
}

pub struct An2 {
    pub body: SkinMesh,
    pub prop: SkinMesh,
    pub spinner: SkinMesh,
    pub disc: SkinMesh,
    pub low: SkinMesh,
}

impl An2 {
    pub fn new() -> An2 {
        let mut m = M::new();
        fuselage(&mut m);
        canopy(&mut m);
        engine(&mut m);
        wings(&mut m);
        struts(&mut m);
        tail(&mut m);
        gear(&mut m);
        An2 { body: m.m, prop: prop_mesh(), spinner: spinner_mesh(), disc: disc_mesh(), low: low_mesh() }
    }

    // The same enamel on the tips, spinner (both propeller speeds) and far tail.
    pub fn trim(&mut self, colour: Color) {
        for mesh in [&mut self.body, &mut self.prop, &mut self.spinner, &mut self.low] {
            for i in 0..mesh.colors.len() {
                let c = mesh.colors[i];
                if c.r == BLUE.r && c.g == BLUE.g && c.b == BLUE.b {
                    mesh.colors[i] = colour;
                }
            }
        }
    }

    // triangles of the detailed plane with the blades, of the detailed plane with the spinner and the disc instead, and of the
    // low-detail plane (without a propeller)
    pub fn triangle_counts(&self) -> (usize, usize, usize) {
        let prop = self.spinner.triangle_count() + self.disc.triangle_count();
        (self.body.triangle_count() + self.prop.triangle_count(), self.body.triangle_count() + prop, self.low.triangle_count())
    }

    // The box (min, max, model metres) around the body in the rest pose, the propeller blades excluded.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let pose = pose(&Surfaces::neutral(), 0.0);
        let mut lo = Vec3::new(1.0e9, 1.0e9, 1.0e9);
        let mut hi = Vec3::new(-1.0e9, -1.0e9, -1.0e9);
        for i in 0..self.body.positions.len() {
            let p = pose.body[self.body.bones[i] as usize].transform_point(self.body.positions[i]);
            lo = Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
            hi = Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
        }
        (lo, hi)
    }

    // Draws the opaque plane: `model` maps model metres to the renderer (units::render_matrix), `pose` the bones, `rpm` picks the
    // blades or the spinner alone (the disc is drawn separately, see draw_disc), `low` the distant variant.
    pub fn draw(&self, r: &mut Renderer, model: &Mat4, pose: &Pose, rpm: f32, low: bool) {
        self.draw_with(r, model, pose, rpm, low, true);
    }

    // What draw_with draws, as data: the body (the low variant when `low`) and then the propeller or the spinner, each with its bones, for a
    // renderer that skins the plane itself (the Vulkan world). `model` is the same matrix as for draw_with.
    pub fn parts<'a>(&'a self, pose: &Pose, rpm: f32, low: bool, prop: bool) -> Vec<Part<'a>> {
        let mut out: Vec<Part<'a>> = Vec::new();
        if low {
            out.push(Part { mesh: &self.low, bones: vec![Mat4::IDENTITY] });
        } else {
            let mut bones: Vec<Mat4> = Vec::new();
            for i in 0..BODY_BONES {
                bones.push(pose.body[i]);
            }
            out.push(Part { mesh: &self.body, bones: bones });
        }
        if !prop {
            return out;
        }
        if rpm >= DISC_RPM {
            out.push(Part { mesh: &self.spinner, bones: vec![pose.prop] });
        } else {
            out.push(Part { mesh: &self.prop, bones: vec![pose.prop] });
        }
        out
    }

    // The see-through disc of a plane at full power, to be drawn blended with DISC_ALPHA after everything opaque; None when the
    // propeller is not drawn or turns slowly enough for the blades. (`_low`: the distant plane has the same disc.)
    pub fn disc_part<'a>(&'a self, pose: &Pose, rpm: f32, _low: bool, prop: bool) -> Option<Part<'a>> {
        if !prop || rpm < DISC_RPM {
            return None;
        }
        Some(Part { mesh: &self.disc, bones: vec![pose.prop] })
    }

    // Draws the disc blended (software renderer), if there is one.
    pub fn draw_disc(&self, r: &mut Renderer, model: &Mat4, pose: &Pose, rpm: f32, low: bool, prop: bool) {
        if self.disc_part(pose, rpm, low, prop).is_some() {
            r.draw_skinned_blend(&self.disc, &[pose.prop], model, DISC_ALPHA);
        }
    }

    // The same, with the propeller left out when `prop` is false (the view from the cockpit does not want the blades in the way).
    pub fn draw_with(&self, r: &mut Renderer, model: &Mat4, pose: &Pose, rpm: f32, low: bool, prop: bool) {
        if low {
            r.draw_skinned(&self.low, &[Mat4::IDENTITY], model);
        } else {
            r.draw_skinned(&self.body, &pose.body, model);
        }
        if !prop {
            return;
        }
        if rpm >= DISC_RPM {
            r.draw_skinned(&self.spinner, &[pose.prop], model);
        } else {
            r.draw_skinned(&self.prop, &[pose.prop], model);
        }
    }
}
