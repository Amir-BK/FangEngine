// Collision tests as pure functions. Touching counts (an edge or a point in common is a hit), so a ball resting on a box touches it.
// Boxes are given by their centre and FULL size, like app.cube; circles and spheres by centre and radius.

use crate::types::{vec3, Rect, Vec2, Vec3};

fn clamp(v: f32, lo: f32, hi: f32) -> f32 {
    v.max(lo).min(hi)
}

pub fn point_in_rect(p: Vec2, r: Rect) -> bool {
    p.x >= r.x && p.x <= r.x + r.w && p.y >= r.y && p.y <= r.y + r.h
}

pub fn point_in_circle(p: Vec2, center: Vec2, radius: f32) -> bool {
    let d = p - center;
    d.dot(d) <= radius * radius
}

pub fn rects_touch(a: Rect, b: Rect) -> bool {
    a.x <= b.x + b.w && b.x <= a.x + a.w && a.y <= b.y + b.h && b.y <= a.y + a.h
}

pub fn circles_touch(c1: Vec2, r1: f32, c2: Vec2, r2: f32) -> bool {
    point_in_circle(c1, c2, r1 + r2)
}

pub fn circle_rect_touch(center: Vec2, radius: f32, r: Rect) -> bool {
    let near = Vec2::new(clamp(center.x, r.x, r.x + r.w), clamp(center.y, r.y, r.y + r.h));
    point_in_circle(near, center, radius)
}

pub fn point_in_box(p: Vec3, center: Vec3, size: Vec3) -> bool {
    let d = p - center;
    d.x.abs() <= size.x * 0.5 && d.y.abs() <= size.y * 0.5 && d.z.abs() <= size.z * 0.5
}

pub fn point_in_sphere(p: Vec3, center: Vec3, radius: f32) -> bool {
    let d = p - center;
    d.dot(d) <= radius * radius
}

pub fn spheres_touch(c1: Vec3, r1: f32, c2: Vec3, r2: f32) -> bool {
    point_in_sphere(c1, c2, r1 + r2)
}

pub fn boxes_touch(c1: Vec3, size1: Vec3, c2: Vec3, size2: Vec3) -> bool {
    let d = c1 - c2;
    d.x.abs() <= (size1.x + size2.x) * 0.5 && d.y.abs() <= (size1.y + size2.y) * 0.5 && d.z.abs() <= (size1.z + size2.z) * 0.5
}

pub fn sphere_box_touch(center: Vec3, radius: f32, box_center: Vec3, size: Vec3) -> bool {
    let h = size * 0.5;
    let near = vec3(
        clamp(center.x, box_center.x - h.x, box_center.x + h.x),
        clamp(center.y, box_center.y - h.y, box_center.y + h.y),
        clamp(center.z, box_center.z - h.z, box_center.z + h.z),
    );
    point_in_sphere(near, center, radius)
}

// The distance from `origin` along `dir` (any length) to the first hit, 0 when the ray starts inside; None when it misses or dir is zero.
pub fn ray_sphere(origin: Vec3, dir: Vec3, center: Vec3, radius: f32) -> Option<f32> {
    let d = dir.normalized();
    if d.dot(d) < 0.5 {
        return None;
    }
    let to = center - origin;
    if to.dot(to) <= radius * radius {
        return Some(0.0);
    }
    let along = to.dot(d);
    let off2 = to.dot(to) - along * along;
    if along < 0.0 || off2 > radius * radius {
        return None;
    }
    Some(along - (radius * radius - off2).sqrt())
}

// As ray_sphere, for a box with its sides along x, y and z.
pub fn ray_box(origin: Vec3, dir: Vec3, center: Vec3, size: Vec3) -> Option<f32> {
    let d = dir.normalized();
    if d.dot(d) < 0.5 {
        return None;
    }
    let o = [origin.x, origin.y, origin.z];
    let v = [d.x, d.y, d.z];
    let c = [center.x, center.y, center.z];
    let s = [size.x, size.y, size.z];
    let mut near = 0.0f32;
    let mut far = 1.0e30f32;
    for i in 0..3 {
        let lo = c[i] - s[i] * 0.5;
        let hi = c[i] + s[i] * 0.5;
        if v[i].abs() < 1.0e-12 {
            if o[i] < lo || o[i] > hi {
                return None;
            }
            continue;
        }
        let a = (lo - o[i]) / v[i];
        let b = (hi - o[i]) / v[i];
        near = near.max(a.min(b));
        far = far.min(a.max(b));
        if near > far {
            return None;
        }
    }
    Some(near)
}
