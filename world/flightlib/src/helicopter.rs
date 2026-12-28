// Light utility helicopter. Same metres and axes as the An-2. The cabin, main rotor and tail rotor
// each follow one bone. The two rotor pivots are also the centres of the collision samples.
use fang::color::Color;
use fang::math::{cos, sin, Mat4, Quat, Vec3, PI};
use fang::skin::SkinMesh;

use crate::an2::{M, Part};

// Matching worldlib::mats values while keeping flightlib isolated from worldlib.
const MAT_PLAIN: u8 = 0;
const MAT_GLASS: u8 = 8;
const MAT_ENAMEL: u8 = 17;

pub const SKID: f32 = 1.42;
pub const MASS: f32 = 1600.0;
pub const ROTOR_RADIUS: f32 = 5.42;
pub const ROTOR_DIAM: f32 = 10.84;
pub const NOMINAL_RPM: f32 = 327.0;
pub const MIN_FLY_RPM: f32 = 315.0;
pub const VNE_KMH: f32 = 235.0;
pub const HOVER_COLLECTIVE: f32 = 0.50;

// How fast the rotor's revolutions change, rpm per second. The turbine takes its time to get the blades moving: 8 s from standing to
// MIN_FLY_RPM. Cut, it turns on for 17 s.
pub fn winds_up(rpm: f32) -> f32 {
    (14.0 + 0.25 * rpm).min(55.0)
}

pub fn winds_down(rpm: f32) -> f32 {
    6.0 + 0.12 * rpm
}

// The lever that lifts the helicopter clear of the ground without shooting up, as raising it there stops first.
pub const LIFT_OFF: f32 = 0.08;
// Close to the ground a helicopter that comes down slowly along its way is let down gently: the sink it is allowed, in m/s, at a height in
// metres (a drop that is much faster than this is not caught: the help has not the power).
pub const CUSHION_AGL: f32 = 25.0;

pub fn soft_sink(agl: f32) -> f32 {
    1.2 + 0.3 * agl
}

#[derive(Clone, Copy)]
pub struct HeliState {
    pub collective: f32,      // 0..1 current blade pitch
    pub collective_cmd: f32,  // 0..1 commanded collective
    pub lever: f32,           // -0.5..0.5 where the pilot left the collective lever: 0 holds the height, it stays where it is let go
    pub press: f32,           // seconds the lever has been moved the same way (+ up, - down); slow at first, for small corrections
    pub notch: f32,           // seconds the lever still rests in its notch at 0 although it is being moved on
    pub torque: f32,          // 0..1.25 engine torque load fraction (1.0 = max continuous)
    pub vrs: f32,             // 0..1 Vortex Ring State intensity
    pub etl: f32,             // 0..1 Effective Translational Lift factor
    pub ige: f32,             // 0..1 In-Ground-Effect cushion factor
    pub auto_hover: bool,     // ARMA 2 Auto-Hover toggle
    pub skid_contact: bool,
    pub slip: f32,            // -1..1 lateral slip / inclinometer ball
    pub rotor_phase: f32,     // accumulated phase for deterministic VRS buffet
}

impl HeliState {
    pub fn new() -> HeliState {
        HeliState {
            collective: 0.0,
            collective_cmd: 0.0,
            lever: 0.0,
            press: 0.0,
            notch: 0.0,
            torque: 0.0,
            vrs: 0.0,
            etl: 0.0,
            ige: 1.0,
            auto_hover: false,
            skid_contact: true,
            slip: 0.0,
            rotor_phase: 0.0,
        }
    }
}

#[derive(Clone, Copy)]
pub struct HeliControls {
    pub pitch: f32,        // -1 nose down / forward .. +1 nose up / flare
    pub roll: f32,         // -1 bank left .. +1 bank right
    pub yaw: f32,          // -1 pedal left .. +1 pedal right
    pub collective: f32,   // moves the lever: -1 down .. 0 leaves it .. +1 up
    pub trim_notches: i32, // mouse wheel notches
    pub auto_hover: bool,
}

impl HeliControls {
    pub fn new() -> HeliControls {
        HeliControls { pitch: 0.0, roll: 0.0, yaw: 0.0, collective: 0.0, trim_notches: 0, auto_hover: false }
    }
}

const MAIN: Vec3 = Vec3 { x: 0.0, y: 1.97, z: 0.0 };
const TAIL: Vec3 = Vec3 { x: 0.28, y: 0.98, z: 6.46 };
const RED: Color = Color { r: 152, g: 44, b: 36 };
const CREAM: Color = Color { r: 206, g: 200, b: 180 };
const GOLD: Color = Color { r: 194, g: 146, b: 48 };
const STEEL: Color = Color { r: 86, g: 94, b: 102 };
const DARK: Color = Color { r: 36, g: 42, b: 48 };
const GLASS: Color = Color { r: 38, g: 56, b: 68 };
const SKY: Color = Color { r: 66, g: 92, b: 108 };

// Smooth 16-point rounded helicopter fuselage cross-section: z, half_w, bot, top.
fn heli_ring(s: &[f32; 4]) -> Vec<Vec3> {
    let z = s[0];
    let hw = s[1];
    let bot = s[2];
    let top = s[3];
    let cy = (bot + top) * 0.5;
    let hy = (top - bot) * 0.5;
    let mut ring: Vec<Vec3> = Vec::new();
    for k in 0..16 {
        // start at top center (theta = PI/2) and step clockwise around X-Y plane
        let a = PI * 0.5 - (k as f32) * (2.0 * PI / 16.0);
        let ca = cos(a);
        let sa = sin(a);
        // subtle squaring near the cabin floor/sides while staying smoothly rounded
        let x = ca * hw * (1.0 + 0.08 * (1.0 - sa * sa));
        let y = cy + sa * hy;
        ring.push(Vec3::new(x, y, z));
    }
    ring
}

// Per-face material-aware loft using `heli_ring` (16 segments).
fn loft_heli(m: &mut M, r0: &Vec<Vec3>, r1: &Vec<Vec3>, cols: &[Color; 16], mats: &[u8; 16], cap0: Option<Color>, cap1: Option<Color>) {
    let mut c0 = Vec3::ZERO;
    let mut c1 = Vec3::ZERO;
    for k in 0..16 {
        c0 = c0 + r0[k];
        c1 = c1 + r1[k];
    }
    c0 = c0 * (1.0 / 16.0);
    c1 = c1 * (1.0 / 16.0);
    let ctr = (c0 + c1) * 0.5;
    for k in 0..16 {
        let k1 = (k + 1) % 16;
        let mid = (r0[k] + r0[k1] + r1[k1] + r1[k]) * 0.25;
        m.m.mat = mats[k];
        let a = r0[k];
        let b = r0[k1];
        let c = r1[k1];
        let d = r1[k];
        m.quad_out(a, b, c, d, mid - ctr, cols[k]);
    }
    if let Some(col) = cap0 {
        m.m.mat = MAT_ENAMEL;
        for k in 0..16 {
            let k1 = (k + 1) % 16;
            m.tri_out(c0, r0[k], r0[k1], c0 - c1, col);
        }
    }
    if let Some(col) = cap1 {
        m.m.mat = MAT_PLAIN;
        for k in 0..16 {
            let k1 = (k + 1) % 16;
            m.tri_out(c1, r1[k], r1[k1], c1 - c0, col);
        }
    }
}

pub fn mesh() -> SkinMesh {
    let mut m = M::new();
    // 12 sculpted stations including a 5-station curved teardrop nose and sleek tapering tail boom.
    let stations: [[f32; 4]; 12] = [
        [-3.02, 0.20, -0.34, -0.06],
        [-2.86, 0.50, -0.56, 0.08],
        [-2.58, 0.78, -0.74, 0.34],
        [-2.18, 0.96, -0.86, 0.72],
        [-1.55, 1.05, -0.90, 1.00],
        [0.98, 1.05, -0.90, 1.00],
        [1.86, 0.72, -0.56, 0.90],
        [2.60, 0.38, -0.04, 0.72],
        [5.35, 0.21, 0.30, 0.74],
        [5.65, 0.20, 0.34, 0.75],
        [6.64, 0.14, 0.48, 0.78],
        [6.74, 0.08, 0.52, 0.74],
    ];
    for k in 0..11 {
        let mut cols = [
            RED, RED, RED, RED, GOLD, CREAM, CREAM, STEEL,
            STEEL, CREAM, CREAM, GOLD, RED, RED, RED, RED,
        ];
        let mut mats = [MAT_ENAMEL; 16];
        if k == 0 {
            cols = [RED; 16];
        } else if k == 1 {
            // dark lower chin observation windows
            for i in [5, 6, 9, 10] {
                cols[i] = GLASS;
                mats[i] = MAT_GLASS;
            }
        } else if k == 2 || k == 3 {
            // panoramic wrap-around cockpit windscreen + chin glass
            for i in [0, 1, 2, 13, 14, 15] {
                cols[i] = if i == 0 || i == 15 { SKY } else { GLASS };
                mats[i] = MAT_GLASS;
            }
            if k == 2 {
                for i in [5, 6, 9, 10] {
                    cols[i] = GLASS;
                    mats[i] = MAT_GLASS;
                }
            }
        } else if k == 9 {
            cols = [CREAM; 16];
        } else if k == 10 {
            cols = [DARK; 16];
            mats = [MAT_PLAIN; 16];
        }
        let cap0 = if k == 0 { Some(RED) } else { None };
        let cap1 = if k == 10 { Some(DARK) } else { None };
        loft_heli(&mut m, &heli_ring(&stations[k]), &heli_ring(&stations[k + 1]), &cols, &mats, cap0, cap1);
    }
    // slender cockpit structural mullions & center windshield post
    m.m.mat = MAT_PLAIN;
    m.rod(Vec3::new(0.0, 0.06, -2.86), Vec3::new(0.0, 0.72, -2.18), 0.055, 0.055, DARK);
    m.rod(Vec3::new(0.0, 0.72, -2.18), Vec3::new(0.0, 1.00, -1.55), 0.055, 0.055, DARK);
    for sign in [-1.0f32, 1.0] {
        m.rod(Vec3::new(sign * 0.56, 0.08, -2.80), Vec3::new(sign * 0.74, 0.70, -2.18), 0.05, 0.05, DARK);
        m.rod(Vec3::new(sign * 0.74, 0.70, -2.18), Vec3::new(sign * 0.80, 0.98, -1.55), 0.05, 0.05, DARK);
    }
    // nose landing light housing & pitot tube
    m.cuboid(Vec3::new(0.0, -0.44, -2.96), 0.08, 0.06, 0.05, DARK);
    m.m.mat = MAT_ENAMEL;
    m.cuboid(Vec3::new(0.0, -0.44, -3.01), 0.065, 0.045, 0.015, CREAM);
    m.m.mat = MAT_PLAIN;
    m.rod(Vec3::new(0.32, -0.22, -2.90), Vec3::new(0.32, -0.22, -3.26), 0.018, 0.018, STEEL);

    // Paired cabin doors with recessed glass panes, flush handles, step rails & slender tubular landing skids.
    for sign in [-1.0f32, 1.0] {
        let x = sign * 1.05;
        for z in [-0.94f32, 0.31] {
            m.m.mat = MAT_PLAIN;
            m.cuboid(Vec3::new(x, 0.36, z), 0.016, 0.396, 0.572, DARK);
            m.m.mat = MAT_GLASS;
            m.cuboid(Vec3::new(x * 1.02, 0.36, z), 0.013, 0.35, 0.519, GLASS);
            m.m.mat = MAT_PLAIN;
            m.cuboid(Vec3::new(x, -0.37, z + 0.43), 0.036, 0.028, 0.11, DARK);
            // slender angled landing skid cross-tubes
            m.rod(Vec3::new(0.62 * sign, -0.66, z), Vec3::new(1.18 * sign, -1.35, z), 0.075, 0.075, STEEL);
        }
        // boarding step rail along skid cross-tube
        m.rod(Vec3::new(sign * 1.05, -1.16, -0.96), Vec3::new(sign * 1.05, -1.16, 0.32), 0.038, 0.038, STEEL);
        // slender tubular landing skid with smooth 3-segment upturned forward tip
        m.rod(Vec3::new(sign * 1.18, -1.35, 1.78), Vec3::new(sign * 1.18, -1.35, -1.85), 0.085, 0.085, DARK);
        m.rod(Vec3::new(sign * 1.18, -1.35, -1.85), Vec3::new(sign * 1.18, -1.29, -2.18), 0.082, 0.082, DARK);
        m.rod(Vec3::new(sign * 1.18, -1.29, -2.18), Vec3::new(sign * 1.18, -1.16, -2.44), 0.078, 0.078, DARK);
        m.rod(Vec3::new(sign * 1.18, -1.16, -2.44), Vec3::new(sign * 1.18, -0.98, -2.60), 0.072, 0.072, DARK);
        // turbine cowling side mesh intake vents & twin round exhaust tailpipes
        for i in 0..5 {
            m.cuboid(Vec3::new(sign * 0.62, 1.18, 0.38 + 0.16 * i as f32), 0.014, 0.10, 0.045, DARK);
        }
        m.rod(Vec3::new(sign * 0.38, 1.12, 1.56), Vec3::new(sign * 0.42, 1.12, 2.02), 0.19, 0.19, STEEL);
        m.cuboid(Vec3::new(sign * 0.42, 1.12, 2.02), 0.075, 0.075, 0.02, DARK);
        // horizontal stabilizer endplate fins
        m.m.mat = MAT_ENAMEL;
        m.plate(&[(0.28, 4.58), (0.76, 4.66), (0.76, 5.14), (0.28, 5.08)], sign * 1.08, sign * 1.14, GOLD, RED);
    }
    // contoured upper turbine cowling / doghouse with sloped intake nose
    m.m.mat = MAT_ENAMEL;
    m.plate(&[(0.94, -1.18), (1.36, -0.56), (1.42, 0.02), (1.40, 1.24), (0.86, 1.98)], -0.58, 0.58, CREAM, RED);
    // dorsal VHF whip antenna on tail boom
    m.m.mat = MAT_PLAIN;
    m.rod(Vec3::new(0.0, 0.72, 3.6), Vec3::new(0.0, 1.28, 3.78), 0.016, 0.016, DARK);
    // swept vertical tail fin + ventral tail-guard stinger
    m.m.mat = MAT_ENAMEL;
    m.plate(&[(0.52, 5.86), (1.98, 6.56), (1.98, 7.04), (0.44, 6.69), (-0.20, 6.38)], -0.09, 0.09, RED, RED);
    m.m.mat = MAT_PLAIN;
    m.rod(Vec3::new(0.0, 0.36, 6.08), Vec3::new(0.0, -0.36, 6.46), 0.04, 0.04, DARK);
    m.m.mat = MAT_ENAMEL;
    m.cuboid(Vec3::new(0.0, 2.0, 6.8), 0.11, 0.073, 0.245, GOLD);
    m.cuboid(Vec3::new(0.0, 0.52, 4.87), 1.1, 0.055, 0.33, RED);
    // main rotor mast, swashplate collar & tail rotor gearbox
    m.m.mat = MAT_PLAIN;
    m.rod(Vec3::new(0.0, 1.38, 0.0), Vec3::new(0.0, 1.98, 0.0), 0.15, 0.15, STEEL);
    m.cuboid(Vec3::new(0.0, 1.66, 0.0), 0.16, 0.06, 0.16, DARK);
    m.cuboid(Vec3::new(0.14, 0.98, 6.46), 0.14, 0.084, 0.084, STEEL);
    // main rotor hub & 3 slender blades with root grips and pitch links
    m.part(1, MAIN);
    m.cuboid(MAIN, 0.26, 0.10, 0.26, DARK);
    for k in 0..3 {
        let a = k as f32 * (2.0 * PI / 3.0);
        let d = Vec3::new(cos(a), 0.0, sin(a));
        m.rod(MAIN + d * 0.20 + Vec3::new(0.0, -0.28, 0.0), MAIN + d * 0.32, 0.024, 0.024, STEEL);
        m.rod(MAIN, MAIN + d * 0.85, 0.08, 0.13, STEEL);
        m.rod(MAIN + d * 0.85, MAIN + d * 5.02, 0.052, 0.28, DARK);
        m.rod(MAIN + d * 5.02, MAIN + d * 5.42, 0.052, 0.28, GOLD);
    }
    m.part(2, TAIL);
    m.cuboid(TAIL, 0.06, 0.86, 0.086, DARK);
    for sign in [-1.0f32, 1.0] {
        m.cuboid(TAIL + Vec3::new(0.0, sign * 0.75, 0.0), 0.063, 0.077, 0.092, CREAM);
    }
    m.m
}

pub fn part<'a>(mesh: &'a SkinMesh, angle: f32) -> Part<'a> {
    let main = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), angle);
    let tail = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), -5.0 * angle);
    Part { mesh: mesh, bones: vec![Mat4::IDENTITY, Mat4::translation(MAIN).mul(&Mat4::from_quat(main)), Mat4::translation(TAIL).mul(&Mat4::from_quat(tail))] }
}
