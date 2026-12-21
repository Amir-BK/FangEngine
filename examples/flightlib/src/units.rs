// units - conversions between the flight model's metres and the world's units.
//
// The world (examples/worldlib) works in game units: 1 metre = 100/3 game units, and 1 game unit = 0.01 renderer units, so one metre
// is 1/3 of a renderer unit. Its game x is the renderer's X, its game y is the renderer's Z (shapes.rs `pt`), and the height is Y.
// The flight model works in metres in the renderer's axes (X east, Y up, Z south): `to_render` is a pure scale, and
// `to_game` / `from_game` turn a point into (game x, game y, height in game units) and back.

use fang::math::{Mat4, Quat, Vec3};

pub const GAME_UNITS_PER_METRE: f32 = 100.0 / 3.0;
pub const RENDER_PER_METRE: f32 = 1.0 / 3.0;
pub const KMH_PER_MS: f32 = 3.6;

// The uniform scale of a model matrix that draws a model built in metres in renderer units.
pub fn model_scale() -> f32 {
    RENDER_PER_METRE
}

// metres (X east, Y up, Z south) -> renderer units
pub fn to_render(p: Vec3) -> Vec3 {
    p * RENDER_PER_METRE
}

pub fn from_render(p: Vec3) -> Vec3 {
    p * (1.0 / RENDER_PER_METRE)
}

// metres -> (game x, game y, height) in game units
pub fn to_game(p: Vec3) -> (f32, f32, f32) {
    (p.x * GAME_UNITS_PER_METRE, p.z * GAME_UNITS_PER_METRE, p.y * GAME_UNITS_PER_METRE)
}

// (game x, game y, height) in game units -> metres
pub fn from_game(x: f32, y: f32, h: f32) -> Vec3 {
    Vec3::new(x / GAME_UNITS_PER_METRE, h / GAME_UNITS_PER_METRE, y / GAME_UNITS_PER_METRE)
}

// The model matrix that draws a part (built in metres in the plane's frame) at the plane's pose: `pose` is the plane's
// model-to-world matrix in metres (Plane::model_matrix), `origin_m` the world position of the renderer's origin in metres
// (zero for a world whose renderer origin is the metre origin). The result maps model metres to renderer units.
pub fn render_matrix(pose: &Mat4, origin_m: Vec3) -> Mat4 {
    let mut m = *pose;
    m.m[12] = (m.m[12] - origin_m.x) * RENDER_PER_METRE;
    m.m[13] = (m.m[13] - origin_m.y) * RENDER_PER_METRE;
    m.m[14] = (m.m[14] - origin_m.z) * RENDER_PER_METRE;
    for i in 0..3 {
        m.m[i] = m.m[i] * RENDER_PER_METRE;
        m.m[4 + i] = m.m[4 + i] * RENDER_PER_METRE;
        m.m[8 + i] = m.m[8 + i] * RENDER_PER_METRE;
    }
    m
}

// The orientation of a fang Camera (it looks down its local -Z with +Y up) that looks from `eye` toward `target` with `up` as the
// rough up direction. Positions in any one unit.
pub fn look_quat(eye: Vec3, target: Vec3, up: Vec3) -> Quat {
    let mut z = (eye - target).normalized();
    if z.length_sq() < 0.5 {
        z = Vec3::new(0.0, 0.0, 1.0);
    }
    let mut x = up.cross(z).normalized();
    if x.length_sq() < 0.5 {
        x = Vec3::new(1.0, 0.0, 0.0);
    }
    let y = z.cross(x);
    // rotation matrix with columns x, y, z -> quaternion
    let m00 = x.x;
    let m10 = x.y;
    let m20 = x.z;
    let m01 = y.x;
    let m11 = y.y;
    let m21 = y.z;
    let m02 = z.x;
    let m12 = z.y;
    let m22 = z.z;
    let tr = m00 + m11 + m22;
    if tr > 0.0 {
        let s = (tr + 1.0).sqrt() * 2.0;
        return Quat::new((m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s).normalized();
    }
    if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        return Quat::new(0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s).normalized();
    }
    if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        return Quat::new((m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s).normalized();
    }
    let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
    Quat::new((m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s).normalized()
}
