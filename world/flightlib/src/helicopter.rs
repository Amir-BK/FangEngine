// Light utility helicopter. Same metres and axes as the An-2. The cabin, main rotor and tail rotor
// each follow one bone. The two rotor pivots are also the centres of the collision samples.
use fang::color::Color;
use fang::math::{cos, sin, Mat4, Quat, Vec3, PI};
use fang::skin::SkinMesh;

use crate::an2::{fus_ring, M, Part};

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
const RED: Color = Color { r: 199, g: 54, b: 32 };
const CREAM: Color = Color { r: 238, g: 230, b: 204 };
const GOLD: Color = Color { r: 246, g: 181, b: 50 };
const STEEL: Color = Color { r: 98, g: 108, b: 116 };
const DARK: Color = Color { r: 39, g: 46, b: 54 };
const GLASS: Color = Color { r: 48, g: 79, b: 99 };
const SKY: Color = Color { r: 96, g: 143, b: 162 };

pub fn mesh() -> SkinMesh {
    let mut m = M::new();
    // Stations along the nose, doors and tapering tail boom. Keep the stripe continuous.
    let stations = [
        [-2.78, 0.52, -0.53, 0.02, 0.14],
        [-2.36, 0.91, -0.81, 0.53, 0.24],
        [-1.57, 1.04, -0.88, 0.98, 0.22],
        [0.98, 1.04, -0.88, 0.98, 0.22],
        [1.84, 0.69, -0.54, 0.89, 0.19],
        [2.57, 0.37, -0.03, 0.71, 0.12],
        [5.38, 0.21, 0.32, 0.74, 0.07],
        [5.65, 0.20, 0.35, 0.75, 0.07],
        [6.64, 0.14, 0.50, 0.78, 0.05],
    ];
    for k in 0..8 {
        let cap = if k == 0 { Some(RED) } else { None };
        let end = if k == 7 { Some(DARK) } else { None };
        let mut cols = [RED, RED, RED, GOLD, CREAM, CREAM, STEEL, CREAM, CREAM, GOLD, RED, RED];
        if k < 2 {
            cols[0] = SKY;
            cols[1] = GLASS;
            cols[2] = GLASS;
            cols[10] = GLASS;
            cols[11] = GLASS;
            m.rod(Vec3::new(0.0, stations[k][3], stations[k][0]), Vec3::new(0.0, stations[k+1][3], stations[k+1][0]), 0.07, 0.06, DARK);
        } else if k == 6 {
            cols = [CREAM; 12];
        }
        m.loft(&vec![fus_ring(&stations[k]), fus_ring(&stations[k+1])], &cols, cap, end);
    }
    // Paired doors with inset panes, grab handles, engine vents and skid tubes.
    for sign in [-1.0f32, 1.0] {
        let x = sign * 1.05;
        for z in [-0.94f32, 0.31] {
            m.cuboid(Vec3::new(x, 0.36, z), 0.016, 0.396, 0.572, DARK);
            m.cuboid(Vec3::new(x * 1.02, 0.36, z), 0.013, 0.35, 0.519, GLASS);
            m.cuboid(Vec3::new(x, -0.37, z + 0.43), 0.044, 0.035, 0.117, DARK);
            m.cuboid(Vec3::new(x, -0.41, z + 0.591), 0.013, 0.36, 0.012, STEEL);
            m.rod(Vec3::new(0.61 * sign, -0.66, z), Vec3::new(1.18 * sign, -1.35, z), 0.107, 0.105, STEEL);
        }
        m.cuboid(Vec3::new(sign * 1.18, -1.35, -0.12), 0.07, 0.07, 1.91, DARK);
        m.rod(Vec3::new(sign * 1.18, -1.35, -2.03), Vec3::new(sign * 1.18, -1.15, -2.48), 0.14, 0.14, DARK);
        m.cuboid(Vec3::new(sign * 1.18, -1.15, -2.48), 0.07, 0.071, 0.064, DARK);
        for i in 0..5 {
            m.cuboid(Vec3::new(sign * 0.624, 1.15, 0.42 + 0.16 * i as f32), 0.014, 0.11, 0.048, DARK);
        }
        m.cuboid(Vec3::new(sign * 0.4, 1.09, 1.61), 0.15, 0.12, 0.29, STEEL);
        m.cuboid(Vec3::new(sign * 0.4, 1.09, 1.91), 0.12, 0.093, 0.02, DARK);
        m.cuboid(Vec3::new(sign * 1.1, 0.52, 4.87), 0.2, 0.067, 0.33, GOLD);
    }
    m.plate(&[(0.92, -0.98), (1.4, -0.37), (1.4, 1.14), (0.87, 1.86)], -0.62, 0.62, CREAM, RED);
    m.plate(&[(0.53, 5.9), (1.98, 6.56), (1.98, 7.04), (0.44, 6.69), (-0.24, 6.38)], -0.1, 0.1, RED, RED);
    m.cuboid(Vec3::new(0.0, 2.0, 6.8), 0.11, 0.073, 0.245, GOLD);
    m.cuboid(Vec3::new(0.0, 0.52, 4.87), 1.1, 0.06, 0.33, RED);
    m.cuboid(Vec3::new(0.0, 1.65, 0.0), 0.11, 0.32, 0.11, STEEL);
    m.cuboid(Vec3::new(0.14, 0.98, 6.46), 0.14, 0.084, 0.084, STEEL);
    m.part(1, MAIN);
    m.cuboid(MAIN, 0.26, 0.11, 0.26, DARK);
    for k in 0..3 {
        let a = k as f32 * (2.0 * PI / 3.0);
        let d = Vec3::new(cos(a), 0.0, sin(a));
        m.rod(MAIN, MAIN + d * 0.85, 0.09, 0.14, STEEL);
        m.rod(MAIN + d * 0.85, MAIN + d * 5.02, 0.061, 0.30, DARK);
        m.rod(MAIN + d * 5.02, MAIN + d * 5.42, 0.061, 0.30, GOLD);
    }
    m.part(2, TAIL);
    m.cuboid(TAIL, 0.06, 0.86, 0.092, DARK);
    for sign in [-1.0f32, 1.0] {
        m.cuboid(TAIL + Vec3::new(0.0, sign * 0.75, 0.0), 0.063, 0.077, 0.096, CREAM);
    }
    m.m
}

pub fn part<'a>(mesh: &'a SkinMesh, angle: f32) -> Part<'a> {
    let main = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), angle);
    let tail = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), -5.0 * angle);
    Part { mesh: mesh, bones: vec![Mat4::IDENTITY, Mat4::translation(MAIN).mul(&Mat4::from_quat(main)), Mat4::translation(TAIL).mul(&Mat4::from_quat(tail))] }
}
