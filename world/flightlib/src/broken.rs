// broken - an aircraft that has flown into something and burnt, made out of its mesh: the nose pushed in, one wing torn off and lying beside it, the other
// broken in the middle with its end on the ground, the tail bent, the gear gone, and nearly all of it black. It is one bone's.
use fang::math::{Quat, Vec3};
use fang::color::Color;
use fang::skin::SkinMesh;

use crate::an2;
use crate::helicopter;

const FLOOR: f32 = -1.05; // its belly, which it lies on

fn turned(p: Vec3, about: Vec3, axis: Vec3, by: f32) -> Vec3 {
    about + Quat::from_axis_angle(axis, by).rotate(p - about)
}

// A number from 0 to 1 that goes with a place.
fn uneven(p: Vec3) -> f32 {
    let v = (p.x * 12.9898 + p.y * 78.233 + p.z * 37.719).abs() * 4.37;
    v - v.floor()
}

const X: Vec3 = Vec3 { x: 1.0, y: 0.0, z: 0.0 };
const Y: Vec3 = Vec3 { x: 0.0, y: 1.0, z: 0.0 };
const Z: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 1.0 };

// Where a corner of the aeroplane comes to be; `m` is the middle of its triangle, which says of what it is. None: it is gone.
fn of_plane(p: Vec3, m: Vec3) -> Option<Vec3> {
    let wing = m.z < 1.4 && m.x.abs() > 1.3;
    if !wing && m.y < -1.12 {
        return None; // the gear
    }
    if wing && m.x < 0.0 {
        if m.y < 0.9 {
            // the lower left one is a stump, and what tied the two together is gone
            return if m.x > -3.4 && m.y < -0.2 { Some(turned(p, Vec3::new(-1.3, -0.6, 0.0), Z, 0.10)) } else { None };
        }
        // the upper left one lies behind it on the ground
        let q = turned(p - Vec3::new(0.0, 1.68, 0.0), Vec3::new(-5.0, 0.0, -0.8), Y, 0.75);
        return Some(turned(q, Vec3::new(-5.0, 0.0, -0.8), Z, 0.05) + Vec3::new(-1.6, FLOOR + 0.28, 4.6));
    }
    if wing {
        if m.y < 0.9 {
            return if m.x < 5.2 && m.y < -0.2 { Some(turned(p, Vec3::new(1.3, -0.6, 0.0), Z, -0.07)) } else { None };
        }
        // the upper right one hangs, and its outer half more
        let q = if m.x > 4.6 { turned(p, Vec3::new(4.6, 1.68, -0.8), Z, -0.42) } else { p };
        return Some(turned(turned(q, Vec3::new(1.0, 1.68, -0.8), Z, -0.12), Vec3::new(1.0, 1.68, -0.8), Y, -0.16));
    }
    if m.z > 3.4 {
        let q = turned(p, Vec3::new(0.0, 0.2, 3.4), Y, 0.34);
        return Some(turned(turned(q, Vec3::new(0.0, 0.2, 3.4), X, 0.13), Vec3::new(0.0, 0.2, 3.4), Z, 0.22));
    }
    if p.z < -3.6 {
        // the engine is pushed into the body, and down
        let k = -3.6 - p.z;
        return Some(Vec3::new(p.x * 1.05 + 0.12 * k, p.y - 0.30 * k, -3.6 - 0.55 * k));
    }
    Some(p)
}

fn of_helicopter(p: Vec3, m: Vec3) -> Option<Vec3> {
    if m.y < -0.95 {
        return None; // the skids
    }
    if m.y > 1.75 && m.z < 4.5 {
        // the rotor: two blades are left, and droop
        let r = (p.x * p.x + p.z * p.z).sqrt();
        return if m.x.abs() < 0.6 || m.x > 0.0 && m.z.abs() < 1.0 { Some(p - Y * (0.045 * r * r)) } else { None };
    }
    if m.z > 2.7 {
        return Some(turned(turned(p, Vec3::new(0.0, 0.3, 2.7), Y, 0.7), Vec3::new(0.0, 0.3, 2.7), X, 0.22));
    }
    if p.z < -1.7 {
        let k = -1.7 - p.z;
        return Some(Vec3::new(p.x, p.y - 0.25 * k, -1.7 - 0.5 * k));
    }
    Some(p)
}

fn made(mesh: &SkinMesh, bind: &dyn Fn(usize) -> Vec3, to: &dyn Fn(Vec3, Vec3) -> Option<Vec3>) -> SkinMesh {
    let mut out = SkinMesh::new();
    for t in 0..mesh.colors.len() {
        let c = [bind(mesh.indices[t * 3] as usize), bind(mesh.indices[t * 3 + 1] as usize), bind(mesh.indices[t * 3 + 2] as usize)];
        let m = (c[0] + c[1] + c[2]) * (1.0 / 3.0);
        let q = [to(c[0], m), to(c[1], m), to(c[2], m)];
        if let [Some(a), Some(b), Some(d)] = q {
            for p in [a, b, d] {
                out.indices.push(out.positions.len() as u32);
                out.positions.push(p);
                out.bones.push(0);
                out.radius = out.radius.max(p.length());
            }
            // burnt through round the middle, where the fuel was; towards the ends of the wings and at the tail some of its paint is left
            let off = ((m.x.abs() - 5.5) / 5.0).max((m.z - 3.6) / 4.0).max(0.0).min(0.55);
            let k = uneven(m);
            let grey = 24.0 + 30.0 * k * k;
            let old = mesh.colors[t];
            let keeps = off * (0.35 + 0.65 * k);
            let mix = |a: u8, warm: f32| (grey * warm * (1.0 - keeps) + a as f32 * 0.72 * keeps) as u8;
            out.colors.push(Color::rgb(mix(old.r, 1.06), mix(old.g, 0.97), mix(old.b, 0.9)));
            out.mats.push(0);
        }
    }
    out
}

pub fn plane(body: &SkinMesh) -> SkinMesh {
    let pose = an2::pose(&an2::Surfaces::neutral(), 0.0);
    made(body, &|i| pose.body[body.bones[i] as usize].transform_point(body.positions[i]), &of_plane)
}

pub fn helicopter(mesh: &SkinMesh) -> SkinMesh {
    let part = helicopter::part(mesh, 0.4);
    made(mesh, &|i| part.bones[mesh.bones[i] as usize].transform_point(mesh.positions[i]), &of_helicopter)
}
