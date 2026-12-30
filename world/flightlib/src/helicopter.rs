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
    pub lever: f32,           // -0.5..0.5 where the pilot left the collective lever: 0 holds the height, it stays where it is let go, also through auto-hover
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
const RED: Color = Color { r: 135, g: 60, b: 46 };
const CREAM: Color = Color { r: 185, g: 176, b: 155 };
const GOLD: Color = Color { r: 170, g: 131, b: 70 };
const STEEL: Color = Color { r: 98, g: 108, b: 116 };
const DARK: Color = Color { r: 39, g: 46, b: 54 };
const LINING: Color = Color { r: 74, g: 77, b: 72 };
const SEAT: Color = Color { r: 84, g: 72, b: 56 };
use crate::an2::{GLASS, WINDSHIELD};

// The cabin's side is flat between these two stations and has two windows a side: the skin is left open behind them.
const SIDE: f32 = 1.04;
const OPEN_LOW: f32 = 0.03;
const OPEN_HIGH: f32 = 0.66;
const OPENINGS: [(f32, f32); 2] = [(-1.42, -0.46), (-0.17, 0.79)];
const ROWS: [f32; 2] = [-1.12, -0.02]; // where one sits, in front and behind (worldlib's flightshown.rs)

// The skin between two rings with the band of its windows left out (`open`), once more from within: the panes let one see it.
fn lining(m: &mut M, a: &[Vec3], b: &[Vec3], open: &[usize]) {
    let mut middle = Vec3::ZERO;
    for p in a.iter().chain(b.iter()) {
        middle = middle + *p * (1.0 / 24.0);
    }
    for i in 0..12 {
        if open.contains(&i) {
            continue;
        }
        let j = (i + 1) % 12;
        let mid = (a[i] + a[j] + b[j] + b[i]) * 0.25;
        m.quad(a[i], a[j], b[j], b[i], middle - mid, LINING);
    }
}

// The band of the cabin's skin with the windows in it, from without and from within: `a` and `b` are the rings before and behind.
fn window_band(m: &mut M, a: &[Vec3], b: &[Vec3], colour: Color) {
    let (front, back, low) = (a[3].z, b[3].z, a[3].y);
    for sign in [-1.0f32, 1.0] {
        let at = |y: f32, z: f32| Vec3::new(sign * SIDE, y, z);
        for (out, c) in [(sign, colour), (-sign, LINING)] {
            let out = Vec3::new(out, 0.0, 0.0);
            m.quad(at(low, front), at(low, back), at(OPEN_LOW, back), at(OPEN_LOW, front), out, c);
            m.quad(at(OPEN_HIGH, front), at(OPEN_HIGH, back), at(b[2].y, back), at(a[2].y, front), out, c);
            for (z0, z1) in [(front, OPENINGS[0].0), (OPENINGS[0].1, OPENINGS[1].0), (OPENINGS[1].1, back)] {
                m.quad(at(OPEN_LOW, z0), at(OPEN_LOW, z1), at(OPEN_HIGH, z1), at(OPEN_HIGH, z0), out, c);
            }
        }
    }
}

// Floor, back wall, instrument panel and four seats.
fn cabin(m: &mut M, back: &[Vec3]) {
    let up = Vec3::new(0.0, 1.0, 0.0);
    let floor = -0.72;
    let rows = [(-2.4, 0.62), (-2.27, 0.70), (-1.57, 0.88), (0.97, 0.88)];
    for k in 0..rows.len() - 1 {
        let ((a, wa), (b, wb)) = (rows[k], rows[k + 1]);
        m.quad(Vec3::new(-wa, floor, a), Vec3::new(wa, floor, a), Vec3::new(wb, floor, b), Vec3::new(-wb, floor, b), up, DARK);
    }
    let c = Vec3::new(0.0, 0.05, back[0].z);
    for i in 0..12 {
        m.tri(c, back[i], back[(i + 1) % 12], Vec3::new(0.0, 0.0, -1.0), LINING);
    }
    m.cuboid(Vec3::new(0.0, -0.45, -2.12), 0.17, 0.27, 0.16, DARK);
    m.cuboid(Vec3::new(0.0, -0.10, -2.12), 0.52, 0.10, 0.11, DARK);
    for z in ROWS {
        for x in [-0.4f32, 0.4] {
            m.cuboid(Vec3::new(x, -0.50, z), 0.21, 0.14, 0.23, SEAT);
            m.cuboid(Vec3::new(x, 0.00, z + 0.26), 0.21, 0.36, 0.05, SEAT);
            m.cuboid(Vec3::new(x, 0.44, z + 0.27), 0.12, 0.08, 0.04, SEAT);
        }
    }
}

// A rolled rim, recessed mouth and dark throat, facing forward or aft.
fn duct(m: &mut M, at: Vec3, radius: f32, dir: f32) {
    let mut rings = Vec::new();
    for (r, z) in [(0.88, -0.58), (1.0, -0.025), (0.77, 0.0)] {
        let mut ring = Vec::new();
        for k in 0..8 {
            let a = k as f32 * PI * 0.25;
            ring.push(at + Vec3::new(radius * r * cos(a), radius * r * sin(a), z * dir));
        }
        rings.push(ring);
    }
    m.loft(&rings, &[STEEL; 8], None, Some(DARK));
}

// Curve the glazing around the chin and pull the footwell in under it.
fn nose(i: usize, s: &[f32; 5]) -> Vec<Vec3> {
    let mut r = fus_ring(s);
    if i <= 3 {
        for k in [5, 8] {
            r[k].x *= 0.88;
        }
        for k in [6, 7] {
            r[k].x *= 0.83;
        }
        for k in [2, 11] {
            r[k].x *= 0.96;
        }
    }
    r
}

// A tubular runner swept up at the bow, with the worn steel underside.
fn skid(m: &mut M, x: f32) {
    let mut rings = Vec::new();
    for (z, y) in [(-2.48, -1.13), (-2.28, -1.28), (-2.05, -1.35), (1.79, -1.35)] {
        let mut ring = Vec::new();
        for k in 0..8 {
            let a = k as f32 * PI * 0.25;
            ring.push(Vec3::new(x + 0.069*cos(a), y + 0.069*sin(a), z));
        }
        rings.push(ring);
    }
    m.loft(&rings, &[STEEL, DARK, DARK, STEEL, DARK, STEEL, STEEL, DARK], Some(DARK), Some(DARK));
}

pub fn mesh() -> SkinMesh {
    painted(0)
}

// Rescue, field and works aircraft share the same skin and rotor pivots.
pub fn painted(scheme: usize) -> SkinMesh {
    let (upper, lower, band) = match scheme {
        1 => (Color::rgb(83, 91, 62), Color::rgb(124, 124, 96), Color::rgb(55, 62, 50)),
        2 => (Color::rgb(173, 121, 53), Color::rgb(83, 96, 102), CREAM),
        _ => (RED, CREAM, GOLD),
    };
    let mut m = M::new();
    // Stations along the nose, doors and tapering tail boom. Keep the stripe continuous.
    let stations = [
        [-2.78, 0.31, -0.45, 0.06, 0.14],
        [-2.62, 0.66, -0.68, 0.41, 0.25],
        [-2.27, 0.93, -0.83, 0.78, 0.32],
        [-1.57, 1.04, -0.88, 0.98, 0.31],
        [0.98, 1.04, -0.88, 0.98, 0.22],
        [1.84, 0.69, -0.54, 0.89, 0.19],
        [2.57, 0.37, -0.03, 0.71, 0.12],
        [5.38, 0.21, 0.32, 0.74, 0.07],
        [5.65, 0.20, 0.35, 0.75, 0.07],
        [6.64, 0.14, 0.50, 0.78, 0.05],
    ];
    for k in 0..stations.len()-1 {
        let cap = if k == 0 { Some(lower) } else { None };
        let end = if k == 8 { Some(DARK) } else { None };
        let mut cols = [upper, upper, upper, band, lower, lower, STEEL, lower, lower, band, upper, upper];
        let a = nose(k, &stations[k]);
        let b = nose(k + 1, &stations[k + 1]);
        if k < 3 {
            // Wrap the glazing right round the nose, including the pilot's footlights.
            for i in [3, 4, 8, 9] {
                cols[i] = GLASS;
            }
            for i in [0, 1, 3, 5, 8, 10] {
                m.rod(a[i], b[i], 0.034, 0.034, lower);
            }
            if k != 0 {
                for i in [0, 1, 2, 3, 4, 8, 9, 10, 11] {
                    m.rod(b[i], b[(i + 1) % 12], 0.036, 0.036, lower);
                }
            }
            cols[0] = WINDSHIELD;
            cols[1] = GLASS;
            cols[2] = GLASS;
            cols[10] = GLASS;
            cols[11] = GLASS;
            m.rod(Vec3::new(0.0, stations[k][3], stations[k][0]), Vec3::new(0.0, stations[k+1][3], stations[k+1][0]), 0.07, 0.06, DARK);
        } else if k == 7 {
            cols = [lower; 12];
        }
        if k < 3 {
            lining(&mut m, &a, &b, &[0, 1, 2, 3, 4, 8, 9, 10, 11]);
            if k == 0 {
                let c = Vec3::new(0.0, -0.195, a[0].z);
                for i in 0..12 {
                    m.tri(c, a[i], a[(i + 1) % 12], Vec3::new(0.0, 0.0, 1.0), LINING);
                }
            }
        } else if k == 3 {
            lining(&mut m, &a, &b, &[2, 10]);
            window_band(&mut m, &a, &b, upper);
            cabin(&mut m, &b);
            // (the rest of it, without that band)
            let middle = Vec3::new(0.0, 0.05, 0.5 * (a[0].z + b[0].z));
            for i in (0..12).filter(|i| *i != 2 && *i != 10) {
                let j = (i + 1) % 12;
                m.quad(a[i], a[j], b[j], b[i], (a[i] + a[j] + b[j] + b[i]) * 0.25 - middle, cols[i]);
            }
            continue;
        }
        m.loft(&vec![a, b], &cols, cap, end);
    }
    // Landing lamp recessed in the chin fairing.
    m.cuboid(Vec3::new(0.0, -0.28, -2.79), 0.21, 0.106, 0.027, DARK);
    m.cuboid(Vec3::new(0.0, -0.28, -2.82), 0.159, 0.076, 0.01, Color::rgb(206, 196, 152));
    // Paired doors with inset panes, grab handles, engine vents and skid tubes.
    for sign in [-1.0f32, 1.0] {
        let x = sign * 1.05;
        for z in [-0.94f32, 0.31] {
            // the rubber round the pane, and the pane in two tints
            for y in [0.0, 0.72] {
                m.cuboid(Vec3::new(x, y, z), 0.016, 0.036, 0.572, DARK);
            }
            for u in [-0.546, 0.546] {
                m.cuboid(Vec3::new(x, 0.36, z + u), 0.016, 0.324, 0.026, DARK);
            }
            let pane = |h, u| Vec3::new(sign * 1.058, h, z + u);
            let out = Vec3::new(sign, 0.0, 0.0);
            m.quad(pane(0.69, -0.525), pane(0.69, 0.525), pane(0.52, 0.525), pane(0.42, -0.525), out, WINDSHIELD);
            m.quad(pane(0.42, -0.525), pane(0.52, 0.525), pane(0.03, 0.525), pane(0.03, -0.525), out, GLASS);
            m.cuboid(Vec3::new(x, -0.37, z + 0.43), 0.044, 0.035, 0.117, DARK);
            m.cuboid(Vec3::new(x, -0.41, z + 0.591), 0.013, 0.36, 0.012, STEEL);
            m.rod(Vec3::new(0.61 * sign, -0.66, z), Vec3::new(1.18 * sign, -1.35, z), 0.107, 0.105, STEEL);
        }
        skid(&mut m, sign * 1.18);
        // Hinges, latches, tread plate and the lower door shut lines.
        for z in [-1.49, -0.29, 0.91] {
            m.cuboid(Vec3::new(1.054*sign,-0.33,z), 0.014,0.34,0.009, DARK);
            for y in [-0.47, -0.11] {
                m.cuboid(Vec3::new(1.07*sign,y,z), 0.024,0.038,0.063, STEEL);
            }
        }
        for z in [-0.94, 0.31] {
            m.cuboid(Vec3::new(1.05*sign,-0.64,z), 0.021,0.019,0.55, DARK);
            m.cuboid(Vec3::new(1.18*sign,-1.34,z), 0.079,0.075,0.081, STEEL);
        }
        // Anti-slip ridges on the boarding step.
        for j in 0..8 {
            m.cuboid(Vec3::new(1.16*sign,-0.982,-0.92 + 0.17*j as f32),0.087,0.008,0.024,DARK);
        }
        for i in 0..5 {
            m.cuboid(Vec3::new(sign * 0.663, 1.16, 0.42 + 0.16 * i as f32), 0.036, 0.11, 0.048, DARK);
        }
        duct(&mut m, Vec3::new(sign * 0.34, 1.16, 1.98), 0.203, 1.0);
        duct(&mut m, Vec3::new(sign * 0.26, 1.18, -0.99), 0.174, -1.0);
        // Sliding door tracks, window gaskets and a step tied to the skid braces.
        let edge = sign * 1.079;
        m.cuboid(Vec3::new(edge, 0.76, 0.23), 0.023, 0.029, 0.76, STEEL);
        m.cuboid(Vec3::new(edge, -0.61, 0.24), 0.025, 0.022, 0.74, DARK);
        m.cuboid(Vec3::new(edge, 0.35, -0.72), 0.014, 0.36, 0.024, lower);
        m.cuboid(Vec3::new(sign * 1.16, -1.02, -0.315), 0.09, 0.032, 0.69, STEEL);
        for z in [-0.94, 0.31] {
            m.rod(Vec3::new(sign * 0.86, -1.02, z), Vec3::new(sign * 1.17, -1.02, z), 0.055, 0.055, DARK);
        }
        // Rear quarter light and mast braces.
        let q = |z: f32, y| Vec3::new(sign * (1.06 - (z - 0.98) * 0.35 / 0.86), y, z);
        let ground = Vec3::new(sign * 0.012, 0.0, 0.0); // (no hole behind this one)
        for (off, c) in [(Vec3::ZERO, GLASS), (ground, DARK)] {
            m.quad(q(1.12, 0.04) - off, q(1.62, 0.09) - off, q(1.62, 0.53) - off, q(1.12, 0.61) - off, Vec3::new(sign, 0.0, 0.0), c);
        }
        m.rod(Vec3::new(sign * 0.32, 1.39, 0.23), Vec3::new(sign * 0.13, 1.79, 0.0), 0.044, 0.044, STEEL);
        m.cuboid(Vec3::new(sign * 1.1, 0.52, 4.87), 0.2, 0.067, 0.33, band);
    }
    // Tapered engine nacelle, broken into access panels.
    let mut housing = Vec::new();
    for s in [[-0.86,0.54,0.94,1.38,0.08], [-0.34,0.66,0.93,1.52,0.13],
              [1.08,0.64,0.91,1.44,0.11], [1.72,0.55,0.84,1.32,0.08]] {
        housing.push(fus_ring(&s));
    }
    m.loft(&housing, &[upper,upper,upper,upper,upper,STEEL,DARK,STEEL,upper,upper,upper,upper], Some(upper), Some(STEEL));
    for sign in [-1.0f32, 1.0] {
        for z in [-0.36,0.25,1.05] {
            m.rod(Vec3::new(sign*0.657,1.0,z), Vec3::new(sign*0.657,1.33,z),0.016,0.022,DARK);
        }
        // Tail-plane braces and the hazard band at the rotor.
        m.rod(Vec3::new(sign*0.21,0.27,4.47), Vec3::new(sign*0.96,0.50,4.87),0.034,0.045,STEEL);
        let at = |y,z| Vec3::new(sign*0.107,y,z);
        m.quad(at(1.52,6.37), at(1.68,6.44), at(1.68,6.97), at(1.52,6.93),Vec3::new(sign,0.0,0.0),lower);
    }
    m.plate(&[(0.53, 5.9), (1.98, 6.56), (1.98, 7.04), (0.44, 6.69), (-0.24, 6.38)], -0.1, 0.1, upper, upper);
    m.cuboid(Vec3::new(0.0, 2.0, 6.8), 0.11, 0.073, 0.245, band);
    m.cuboid(Vec3::new(0.0, 0.52, 4.87), 1.1, 0.06, 0.33, upper);
    m.cuboid(Vec3::new(0.0, 1.46, 0.0), 0.29, 0.12, 0.32, DARK);
    m.cuboid(Vec3::new(0.0, 1.74, 0.0), 0.23, 0.043, 0.23, STEEL);
    m.rod(Vec3::new(0.0, 0.18, 6.1), Vec3::new(0.0, -0.52, 6.72), 0.05, 0.05, DARK);
    m.cuboid(Vec3::new(0.0, 1.65, 0.0), 0.11, 0.32, 0.11, STEEL);
    m.cuboid(Vec3::new(0.14, 0.98, 6.46), 0.14, 0.084, 0.084, STEEL);
    m.part(1, MAIN);
    m.cuboid(MAIN, 0.26, 0.11, 0.26, DARK);
    for k in 0..4 {
        let a = k as f32 * (PI * 0.5);
        let d = Vec3::new(cos(a), 0.0, sin(a));
        let hinge = MAIN + d * 0.51;
        m.cuboid(hinge, 0.117, 0.074, 0.117, DARK);
        m.rod(hinge, MAIN + d * 0.21 - Vec3::new(0.0, 0.2, 0.0), 0.037, 0.037, STEEL);
        m.rod(MAIN, MAIN + d * 0.85, 0.09, 0.14, STEEL);
        // Spanwise boxes keep the broad face horizontal on both axes.
        for (start, end, colour) in [(0.85, 5.02, DARK), (5.02, 5.42, GOLD)] {
            let reach = (end - start) * 0.5;
            let c = MAIN + d * ((start + end) * 0.5);
            if k % 2 == 0 {
                m.cuboid(c, reach, 0.03, 0.15, colour);
            } else {
                m.cuboid(c, 0.15, 0.03, reach, colour);
            }
        }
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
