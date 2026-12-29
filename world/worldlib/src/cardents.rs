// cardents - what running into things does to the look of a car (docs/design/destruction.md, "Collisions"): its front or its tail is pushed in and
// crumpled, the bonnet stands up in a ridge, the paint is scraped down to the metal and the lamps go. Made from the whole car's mesh (carbody.rs).
//
// The mesh is in the renderer's units about the car's middle: x forward, y up, z to the side.

use fang::batch::MAT_PLAIN;
use crate::mats::{MAT_CARPAINT, MAT_LIT, MAT_TAILLAMP};
use fang::color::Color;
use fang::math::{sin, Vec3, PI};
use fang::skin::SkinMesh;
use survival::crash;

const FROM: f32 = 0.42; // from here to the car's end (0.9) it is pushed in,
const END: f32 = 0.90;
const EDGE: f32 = 0.14; // and there no edge of a face is longer than this, so that it can crumple

// How much an end has been through, by what running into things has cost the car there: 0 nothing to be seen, 1 dented, 2 crumpled.
pub fn degree(bent: f64) -> u8 {
    if bent < crash::BENT { 0 } else if bent < crash::CRUMPLED { 1 } else { 2 }
}

// How far into the crumpled zone the place `x` is, 0 to 1.
fn zone(x: f32, end: f32) -> f32 {
    ((x * end - FROM) / (END - FROM)).max(0.0).min(1.0)
}

// Where a point of the body goes. It asks nothing but the place, so that faces that met there still meet.
fn pushed(q: Vec3, end: f32, much: f32) -> Vec3 {
    let u = zone(q.x, end);
    if u <= 0.0 {
        return q;
    }
    // more on one corner than on the other, and unevenly
    let across = 0.76 + 0.24 * (q.z / 0.45) * end + 0.16 * sin(q.z * 9.0 + 1.1) + 0.10 * sin(q.z * 21.0 + q.y * 17.0);
    let back = u * u.sqrt() * 0.27 * much * across;
    // the upper edge folds up into a ridge half way, the bumper hangs
    let high = ((q.y - 0.27) / 0.08).max(0.0).min(1.0);
    let ridge = sin(PI * u.min(1.0)) * high * (0.10 + 0.03 * sin(q.z * 11.0));
    let hangs = (1.0 - high) * u * (0.015 + 0.035 * (0.5 - q.z * end / 0.9));
    let creased = 0.014 * u * much;
    Vec3::new(
        q.x - end * back + creased * sin(q.y * 61.0 + q.z * 43.0),
        q.y + (ridge - hangs) * much + creased * sin(q.x * 57.0 + q.z * 37.0),
        q.z * (1.0 + 0.05 * u * much * (1.0 - high)) + creased * sin(q.x * 47.0 + q.y * 53.0),
    )
}

// The mesh of a car whose front (`end` 1) or tail (-1) has been through `degree`.
pub fn crumple(m: &mut SkinMesh, end: f32, degree: u8) {
    if degree == 0 {
        return;
    }
    let much = if degree == 1 { 0.42 } else { 1.0 };
    // faces of the body that reach into the zone, cut until their edges are short
    let old = std::mem::replace(m, SkinMesh::new());
    m.radius = old.radius;
    m.positions = old.positions;
    m.bones = old.bones;
    let mut todo: Vec<([u32; 3], Color, u8)> = Vec::new();
    for t in (0..old.colors.len()).rev() {
        todo.push(([old.indices[t * 3], old.indices[t * 3 + 1], old.indices[t * 3 + 2]], old.colors[t], old.mats[t]));
    }
    while let Some((k, col, mat)) = todo.pop() {
        let p = [m.positions[k[0] as usize], m.positions[k[1] as usize], m.positions[k[2] as usize]];
        let near = m.bones[k[0] as usize] == 0 && p.iter().any(|q| zone(q.x, end) > 0.0);
        if near {
            let long = [(p[1] - p[0]).length(), (p[2] - p[1]).length(), (p[0] - p[2]).length()];
            let i = if long[0] >= long[1] && long[0] >= long[2] { 0 } else if long[1] >= long[2] { 1 } else { 2 };
            if long[i] > EDGE {
                let (a, b, c) = (k[i], k[(i + 1) % 3], k[(i + 2) % 3]);
                m.positions.push((p[i] + p[(i + 1) % 3]) * 0.5);
                m.bones.push(0);
                let mid = (m.positions.len() - 1) as u32;
                todo.push(([mid, b, c], col, mat));
                todo.push(([a, mid, c], col, mat));
                continue;
            }
        }
        let (col, mat) = if near { scraped((p[0] + p[1] + p[2]) * (1.0 / 3.0), end, degree, col, mat) } else { (col, mat) };
        m.mat = mat;
        m.add_tri(k[0], k[1], k[2], col);
    }
    m.mat = 0;
    for i in 0..m.positions.len() {
        if m.bones[i] == 0 {
            m.positions[i] = pushed(m.positions[i], end, much);
        }
    }
}

// The colour and the material of a face there: the paint is off in patches, and a lamp is broken (of a dented end the one on the side it was hit on).
fn scraped(c: Vec3, end: f32, degree: u8, col: Color, mat: u8) -> (Color, u8) {
    let u = zone(c.x, end);
    if mat == MAT_CARPAINT + MAT_LIT || mat == MAT_TAILLAMP + MAT_LIT {
        let hit = u > 0.8 && (degree == 2 || c.z * end > 0.0);
        return if hit { (Color::rgb(44, 42, 40), MAT_PLAIN) } else { (col, mat) };
    }
    if mat != MAT_CARPAINT || u < 0.2 {
        return (col, mat);
    }
    let cell = |v: f32| (v * 14.0 + 60.0) as u32;
    let h = cell(c.x).wrapping_mul(73856093) ^ cell(c.y).wrapping_mul(19349663) ^ cell(c.z).wrapping_mul(83492791);
    let h = ((h >> 9) % 100) as f32;
    let off = u * if degree == 1 { 26.0 } else { 46.0 };
    if h < off * 0.45 {
        (Color::rgb(126, 124, 122), MAT_PLAIN)
    } else if h < off {
        (Color::rgb((col.r as u32 * 5 / 9) as u8, (col.g as u32 * 5 / 9) as u8, (col.b as u32 * 5 / 9) as u8), MAT_PLAIN)
    } else {
        (col, mat)
    }
}
