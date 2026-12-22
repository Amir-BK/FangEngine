// From a draw call to what is filled: triangles and line segments in the world for 3D calls, runs of pixels for 2D calls. The
// software renderer and rattlib-vk both use these, so that the two draw the same shapes.

use fang::camera::Camera;
use fang::font;
use fang::math::{atan2, cos, sin, Mat4, Quat, Vec3 as FVec3, PI};

use crate::image::sprite_map;
use crate::list::{Assets, Cmd, Kind};
use crate::types::{vec2, vec3, Color, Vec2, Vec3};

pub const AMBIENT: f32 = 0.25;
// Towards the light: from above, a little from the right and from the camera's side.
pub const LIGHT: Vec3 = Vec3 { x: 0.4, y: 0.8, z: 0.5 };
pub const NEAR: f32 = 0.1;
pub const FAR: f32 = 1000.0;
const SIDES: usize = 16; // of a cylinder or cone

pub fn to_fang(v: Vec3) -> FVec3 {
    FVec3::new(v.x, v.y, v.z)
}

fn from_fang(v: FVec3) -> Vec3 {
    vec3(v.x, v.y, v.z)
}

// The camera at `eye` looking at `target`, with +y up on the screen (looking straight down, -z is up).
pub fn camera(eye: Vec3, target: Vec3) -> Camera {
    let f = (target - eye).normalized();
    let yaw = atan2(-f.x, -f.z);
    let pitch = atan2(f.y, (f.x * f.x + f.z * f.z).sqrt());
    let mut c = Camera::new();
    c.position = to_fang(eye);
    c.orientation = Quat::from_axis_angle(FVec3::new(0.0, 1.0, 0.0), yaw).mul(Quat::from_axis_angle(FVec3::new(1.0, 0.0, 0.0), pitch));
    c.near = NEAR;
    c.far = FAR;
    c
}

// One triangle of the world that faces the camera, with its unit normal.
#[derive(Clone, Copy)]
pub struct Tri {
    pub a: Vec3,
    pub b: Vec3,
    pub c: Vec3,
    pub n: Vec3,
    pub color: Color,
}

#[derive(Clone, Copy)]
pub struct Segment {
    pub a: Vec3,
    pub b: Vec3,
}

// Keeps the triangle if it faces the eye. A two-sided one (planes and the author's meshes, so that no winding order is wrong) is
// turned round to face it.
fn face(a: Vec3, b: Vec3, c: Vec3, eye: Vec3, two_sided: bool, color: Color, out: &mut Vec<Tri>) {
    let n = (b - a).cross(c - a).normalized();
    if n.dot(n) < 0.5 {
        return;
    }
    if n.dot(eye - a) > 0.0 {
        out.push(Tri { a: a, b: b, c: c, n: n, color: color });
    } else if two_sided && n.dot(eye - a) < 0.0 {
        out.push(Tri { a: a, b: c, c: b, n: -n, color: color });
    }
}

// The turn of a call as a matrix: yaw about +y after pitch about +x after roll about +z, then the move to `pos`.
fn placement(pos: Vec3, turn: Vec3) -> Mat4 {
    let r = Mat4::rotation_y(turn.x).mul(&Mat4::rotation_x(turn.y)).mul(&Mat4::rotation_z(turn.z));
    Mat4::translation(to_fang(pos)).mul(&r)
}

fn place(m: &Mat4, p: Vec3) -> Vec3 {
    from_fang(m.transform_point(to_fang(p)))
}

// The eight corners of a box, corner i at +x if i & 1, +y if i & 2, +z if i & 4.
fn box_corners(cmd: &Cmd, h: Vec3) -> [Vec3; 8] {
    let m = placement(cmd.pos, cmd.turn);
    let mut v = [Vec3::ZERO; 8];
    for i in 0..8 {
        let p = vec3(if i & 1 != 0 { h.x } else { -h.x }, if i & 2 != 0 { h.y } else { -h.y }, if i & 4 != 0 { h.z } else { -h.z });
        v[i] = place(&m, p);
    }
    v
}

// The triangles of a 3D call that face the camera at `eye`. Grids and lines have none (see segments).
pub fn triangles(cmd: &Cmd, assets: &Assets, eye: Vec3, out: &mut Vec<Tri>) {
    let col = cmd.color;
    match cmd.kind {
        Kind::Cube => {
            let v = box_corners(cmd, cmd.size * 0.5);
            // counter-clockwise seen from outside: +x, -x, +y, -y, +z, -z
            let q: [[usize; 4]; 6] = [[1, 3, 7, 5], [0, 4, 6, 2], [2, 6, 7, 3], [0, 1, 5, 4], [4, 5, 7, 6], [0, 2, 3, 1]];
            for i in 0..6 {
                face(v[q[i][0]], v[q[i][1]], v[q[i][2]], eye, false, col, out);
                face(v[q[i][0]], v[q[i][2]], v[q[i][3]], eye, false, col, out);
            }
        }
        Kind::Plane => {
            let v = box_corners(cmd, vec3(cmd.size.x * 0.5, 0.0, cmd.size.z * 0.5));
            face(v[2], v[6], v[7], eye, true, col, out);
            face(v[2], v[7], v[3], eye, true, col, out);
        }
        Kind::Sphere => {
            let m = &assets.ball;
            let r = cmd.size.x;
            for t in 0..m.indices.len() / 3 {
                let a = from_fang(m.positions[m.indices[t * 3] as usize]) * r + cmd.pos;
                let b = from_fang(m.positions[m.indices[t * 3 + 1] as usize]) * r + cmd.pos;
                let c = from_fang(m.positions[m.indices[t * 3 + 2] as usize]) * r + cmd.pos;
                face(a, b, c, eye, false, col, out);
            }
        }
        Kind::Cylinder | Kind::Cone => {
            let m = placement(cmd.pos, cmd.turn);
            let r = cmd.size.x;
            let h = cmd.size.y * 0.5;
            let top_r = if cmd.kind == Kind::Cone { 0.0 } else { r };
            for i in 0..SIDES {
                let a0 = (i as f32) * (2.0 * PI / (SIDES as f32));
                let a1 = ((i + 1) as f32) * (2.0 * PI / (SIDES as f32));
                let b0 = place(&m, vec3(r * cos(a0), -h, -r * sin(a0)));
                let b1 = place(&m, vec3(r * cos(a1), -h, -r * sin(a1)));
                let t0 = place(&m, vec3(top_r * cos(a0), h, -top_r * sin(a0)));
                let t1 = place(&m, vec3(top_r * cos(a1), h, -top_r * sin(a1)));
                face(b0, b1, t1, eye, false, col, out);
                if cmd.kind == Kind::Cylinder {
                    face(b0, t1, t0, eye, false, col, out);
                    face(place(&m, vec3(0.0, h, 0.0)), t0, t1, eye, false, col, out);
                }
                face(place(&m, vec3(0.0, -h, 0.0)), b1, b0, eye, false, col, out);
            }
        }
        Kind::Mesh => {
            let id = cmd.n as usize;
            if id >= assets.meshes.len() {
                return;
            }
            let pts = &assets.meshes[id];
            let m = placement(cmd.pos, cmd.turn);
            let s = cmd.size.x;
            let mut i = 0;
            while i + 2 < pts.len() {
                face(place(&m, pts[i] * s), place(&m, pts[i + 1] * s), place(&m, pts[i + 2] * s), eye, true, col, out);
                i += 3;
            }
        }
        _ => {}
    }
}

// The line segments of a grid or a 3D line.
pub fn segments(cmd: &Cmd, out: &mut Vec<Segment>) {
    if cmd.kind == Kind::Line3d {
        out.push(Segment { a: cmd.pos, b: cmd.size });
    } else if cmd.kind == Kind::Grid {
        let m = placement(cmd.pos, cmd.turn);
        let half = (cmd.n as f32) * cmd.size.x * 0.5;
        for i in 0..cmd.n + 1 {
            let t = (i as f32) * cmd.size.x - half;
            out.push(Segment { a: place(&m, vec3(t, 0.0, -half)), b: place(&m, vec3(t, 0.0, half)) });
            out.push(Segment { a: place(&m, vec3(-half, 0.0, t)), b: place(&m, vec3(half, 0.0, t)) });
        }
    }
}

// ---------------------------------------------------------------- 3D with a picture

// A triangle that wears a picture: uv are places in the picture, in picture pixels, one for each corner; color is the tint.
#[derive(Clone, Copy)]
pub struct TexTri {
    pub a: Vec3,
    pub b: Vec3,
    pub c: Vec3,
    pub n: Vec3,
    pub uv: [Vec2; 3],
    pub color: Color,
}

// How bright a face with the unit normal `n` is, 0 to 1.
pub fn shade(n: Vec3) -> f32 {
    (AMBIENT + (1.0 - AMBIENT) * n.dot(LIGHT.normalized()).max(0.0)).min(1.0)
}

// As face, for a triangle with picture positions.
fn face_uv(v: [Vec3; 3], uv: [Vec2; 3], eye: Vec3, two_sided: bool, color: Color, out: &mut Vec<TexTri>) {
    let (a, b, c) = (v[0], v[1], v[2]);
    let n = (b - a).cross(c - a).normalized();
    if n.dot(n) < 0.5 {
        return;
    }
    if n.dot(eye - a) > 0.0 {
        out.push(TexTri { a: a, b: b, c: c, n: n, uv: uv, color: color });
    } else if two_sided && n.dot(eye - a) < 0.0 {
        out.push(TexTri { a: a, b: c, c: b, n: -n, uv: [uv[0], uv[2], uv[1]], color: color });
    }
}

// Where corner i of a box (see box_corners) reads the picture on face f (+x, -x, +y, -y, +z, -z), 0 to 1: upright on the four sides,
// its top towards -z on the top and towards +z underneath.
fn box_uv(f: usize, i: usize) -> Vec2 {
    let x = (i & 1) as f32;
    let y = ((i >> 1) & 1) as f32;
    let z = ((i >> 2) & 1) as f32;
    if f == 0 {
        vec2(1.0 - z, 1.0 - y)
    } else if f == 1 {
        vec2(z, 1.0 - y)
    } else if f == 2 {
        vec2(x, z)
    } else if f == 3 {
        vec2(x, 1.0 - z)
    } else if f == 4 {
        vec2(x, 1.0 - y)
    } else {
        vec2(1.0 - x, 1.0 - y)
    }
}

fn in_pixels(p: Vec2, w: f32, h: f32) -> Vec2 {
    vec2(p.x * w, p.y * h)
}

// The triangles of a cube, plane or mesh that wears a picture: the same triangles as `triangles` gives, each with its places.
pub fn textured_triangles(cmd: &Cmd, assets: &Assets, eye: Vec3, out: &mut Vec<TexTri>) {
    if cmd.image < 0 || cmd.image as usize >= assets.images.len() {
        return;
    }
    let w = assets.images[cmd.image as usize].width as f32;
    let h = assets.images[cmd.image as usize].height as f32;
    let col = cmd.color;
    match cmd.kind {
        Kind::Cube => {
            let v = box_corners(cmd, cmd.size * 0.5);
            let q: [[usize; 4]; 6] = [[1, 3, 7, 5], [0, 4, 6, 2], [2, 6, 7, 3], [0, 1, 5, 4], [4, 5, 7, 6], [0, 2, 3, 1]];
            for i in 0..6 {
                let uv = [in_pixels(box_uv(i, q[i][0]), w, h), in_pixels(box_uv(i, q[i][1]), w, h), in_pixels(box_uv(i, q[i][2]), w, h), in_pixels(box_uv(i, q[i][3]), w, h)];
                face_uv([v[q[i][0]], v[q[i][1]], v[q[i][2]]], [uv[0], uv[1], uv[2]], eye, false, col, out);
                face_uv([v[q[i][0]], v[q[i][2]], v[q[i][3]]], [uv[0], uv[2], uv[3]], eye, false, col, out);
            }
        }
        Kind::Plane => {
            let v = box_corners(cmd, vec3(cmd.size.x * 0.5, 0.0, cmd.size.z * 0.5));
            let (a, b, c, d) = (vec2(0.0, 0.0), vec2(0.0, h), vec2(w, h), vec2(w, 0.0));
            face_uv([v[2], v[6], v[7]], [a, b, c], eye, true, col, out);
            face_uv([v[2], v[7], v[3]], [a, c, d], eye, true, col, out);
        }
        Kind::Mesh => {
            let id = cmd.n as usize;
            if id >= assets.meshes.len() || id >= assets.uvs.len() || assets.uvs[id].len() != assets.meshes[id].len() {
                return;
            }
            let pts = &assets.meshes[id];
            let uvs = &assets.uvs[id];
            let m = placement(cmd.pos, cmd.turn);
            let s = cmd.size.x;
            let mut i = 0;
            while i + 2 < pts.len() {
                let v = [place(&m, pts[i] * s), place(&m, pts[i + 1] * s), place(&m, pts[i + 2] * s)];
                face_uv(v, [in_pixels(uvs[i], w, h), in_pixels(uvs[i + 1], w, h), in_pixels(uvs[i + 2], w, h)], eye, true, col, out);
                i += 3;
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------- 2D

// The pixels x0..x1 (x1 not included) of row y.
#[derive(Clone, Copy)]
pub struct Span {
    pub y: i32,
    pub x0: i32,
    pub x1: i32,
}

pub fn floor_i(v: f32) -> i32 {
    v.floor() as i32
}

pub fn ceil_i(v: f32) -> i32 {
    -floor_i(-v)
}

fn floor_f64(v: f64) -> i32 {
    v.floor() as i32
}

fn span(y: i32, x0: i32, x1: i32, width: i32, height: i32, out: &mut Vec<Span>) {
    if y < 0 || y >= height {
        return;
    }
    let a = x0.max(0);
    let b = x1.min(width);
    if a < b {
        out.push(Span { y: y, x0: a, x1: b });
    }
}

fn fill_box(x: i32, y: i32, w: i32, h: i32, width: i32, height: i32, out: &mut Vec<Span>) {
    for row in y.max(0)..(y + h).min(height) {
        span(row, x, x + w, width, height, out);
    }
}

// The rows of a triangle whose pixel centres are inside it. Each edge is worked from its upper end, so that two triangles that
// share an edge agree on every pixel of it: none is filled twice and none is left out.
pub fn triangle_spans(x: [f32; 3], y: [f32; 3], width: i32, height: i32, out: &mut Vec<Span>) {
    let top = y[0].min(y[1]).min(y[2]);
    let bottom = y[0].max(y[1]).max(y[2]);
    let first = ceil_i(top - 0.5).max(0);
    let end = ceil_i(bottom - 0.5).min(height);
    for row in first..end {
        let cy = (row as f64) + 0.5;
        let mut lo = 1.0e30f64;
        let mut hi = -1.0e30f64;
        for k in 0..3 {
            let mut a = k;
            let mut b = (k + 1) % 3;
            if y[a] > y[b] {
                a = (k + 1) % 3;
                b = k;
            }
            let ya = y[a] as f64;
            let yb = y[b] as f64;
            if cy >= ya && cy < yb {
                let cx = (x[a] as f64) + ((x[b] as f64) - (x[a] as f64)) * ((cy - ya) / (yb - ya));
                lo = lo.min(cx);
                hi = hi.max(cx);
            }
        }
        if hi >= lo {
            let a = floor_f64((lo - 0.5).max(-2.0).min((width as f64) + 2.0));
            let b = floor_f64((hi - 0.5).max(-2.0).min((width as f64) + 2.0));
            // pixel i is in when lo <= i + 0.5 < hi
            let x0 = if (a as f64) + 0.5 >= lo { a } else { a + 1 };
            let x1 = if (b as f64) + 0.5 < hi { b + 1 } else { b };
            span(row, x0, x1, width, height, out);
        }
    }
}

// A one pixel wide line, both ends included. Only the part on the screen is walked, however far off the ends are.
pub fn line_spans(x0: i32, y0: i32, x1: i32, y1: i32, width: i32, height: i32, out: &mut Vec<Span>) {
    let dx = (x1 - x0) as i64;
    let dy = (y1 - y0) as i64;
    let steps = dx.abs().max(dy.abs());
    if steps == 0 {
        span(y0, x0, x0 + 1, width, height, out);
        return;
    }
    let mut from: i64 = 0;
    let mut to: i64 = steps;
    // narrow the walk to where the longer axis is on the screen
    let (start, delta, size) = if dx.abs() >= dy.abs() { (x0 as i64, dx, width as i64) } else { (y0 as i64, dy, height as i64) };
    if delta > 0 {
        from = from.max(-start);
        to = to.min(size - 1 - start);
    } else {
        from = from.max(start - (size - 1));
        to = to.min(start);
    }
    let mut i = from;
    while i <= to {
        let x = (x0 as i64) + (2 * dx * i + steps).div_euclid(2 * steps);
        let y = (y0 as i64) + (2 * dy * i + steps).div_euclid(2 * steps);
        if x >= 0 && x < width as i64 && y >= 0 && y < height as i64 {
            span(y as i32, x as i32, x as i32 + 1, width, height, out);
        }
        i += 1;
    }
}

// Glyphs the engine's font does not have.
const EXTRA: [(u8, [u8; 7]); 11] = [
    (b'=', [0x00, 0x00, 0x1F, 0x00, 0x1F, 0x00, 0x00]),
    (b'(', [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02]),
    (b')', [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08]),
    (b'_', [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F]),
    (b'\'', [0x04, 0x04, 0x08, 0x00, 0x00, 0x00, 0x00]),
    (b'"', [0x0A, 0x0A, 0x00, 0x00, 0x00, 0x00, 0x00]),
    (b'#', [0x0A, 0x0A, 0x1F, 0x0A, 0x1F, 0x0A, 0x0A]),
    (b'*', [0x00, 0x04, 0x15, 0x0E, 0x15, 0x04, 0x00]),
    (b'[', [0x0E, 0x08, 0x08, 0x08, 0x08, 0x08, 0x0E]),
    (b']', [0x0E, 0x02, 0x02, 0x02, 0x02, 0x02, 0x0E]),
    (b';', [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x04, 0x08]),
];

pub fn has_glyph(ch: char) -> bool {
    if ch.is_ascii_alphanumeric() || " .,:-+!?/%<>".contains(ch) {
        return true;
    }
    for i in 0..EXTRA.len() {
        if EXTRA[i].0 as char == ch {
            return true;
        }
    }
    false
}

fn glyph(ch: char) -> [u8; 7] {
    for i in 0..EXTRA.len() {
        if EXTRA[i].0 as char == ch {
            return EXTRA[i].1;
        }
    }
    font::glyph_rows(if has_glyph(ch) { ch as u8 } else { b' ' })
}

// The width in pixels of `text` at `scale` (6 pixels a character, none after the last); its height is 7 * scale.
pub fn text_width(text: &str, scale: i32) -> i32 {
    let n = text.chars().count().min(100000) as i32;
    if n == 0 {
        return 0;
    }
    let s = scale.max(1).min(64);
    n * 6 * s - s
}

fn text_spans(x: i32, y: i32, scale: i32, text: &str, width: i32, height: i32, out: &mut Vec<Span>) {
    let mut cx = x;
    for ch in text.chars() {
        if cx >= width {
            break;
        }
        if cx + 5 * scale > 0 {
            let rows = glyph(ch);
            for row in 0..7 {
                for col in 0..5 {
                    if (rows[row] >> (4 - col)) & 1 != 0 {
                        fill_box(cx + (col as i32) * scale, y + (row as i32) * scale, scale, scale, width, height, out);
                    }
                }
            }
        }
        cx += 6 * scale;
    }
}

// The box a 2D call covers before the screen cuts it: x0, y0, x1, y1 (x1 and y1 not included). Empty when x1 <= x0 or y1 <= y0.
pub fn bounds_2d(cmd: &Cmd) -> (i32, i32, i32, i32) {
    let p = cmd.p;
    match cmd.kind {
        Kind::Rect | Kind::RectOutline => (p[0], p[1], p[0] + p[2], p[1] + p[3]),
        Kind::Circle => (p[0] - p[2], p[1] - p[2], p[0] + p[2], p[1] + p[2]),
        Kind::Line => (p[0].min(p[2]), p[1].min(p[3]), p[0].max(p[2]) + 1, p[1].max(p[3]) + 1),
        Kind::Triangle => (p[0].min(p[2]).min(p[4]), p[1].min(p[3]).min(p[5]), p[0].max(p[2]).max(p[4]), p[1].max(p[3]).max(p[5])),
        Kind::Text => (p[0], p[1], p[0] + text_width(&cmd.text, p[2]), p[1] + 7 * p[2]),
        Kind::Sprite => {
            let m = sprite_map(cmd);
            (m.x0, m.y0, m.x1, m.y1)
        }
        _ => (0, 0, 0, 0),
    }
}

// The pixels of a 2D call that are on a screen of width x height.
pub fn spans(cmd: &Cmd, width: i32, height: i32, out: &mut Vec<Span>) {
    let p = cmd.p;
    match cmd.kind {
        Kind::Rect => fill_box(p[0], p[1], p[2], p[3], width, height, out),
        Kind::RectOutline => {
            if p[2] > 0 && p[3] > 0 {
                fill_box(p[0], p[1], p[2], 1, width, height, out);
                if p[3] > 1 {
                    fill_box(p[0], p[1] + p[3] - 1, p[2], 1, width, height, out);
                }
                fill_box(p[0], p[1] + 1, 1, p[3] - 2, width, height, out);
                if p[2] > 1 {
                    fill_box(p[0] + p[2] - 1, p[1] + 1, 1, p[3] - 2, width, height, out);
                }
            }
        }
        Kind::Circle => {
            // (x, y) is a corner between pixels, as for a rectangle: radius r covers 2r x 2r pixels
            let r = p[2] as f64;
            for row in (p[1] - p[2]).max(0)..(p[1] + p[2]).min(height) {
                let d = (row as f64) + 0.5 - (p[1] as f64);
                let h = (r * r - d * d).max(0.0).sqrt();
                let x0 = -floor_f64(-((p[0] as f64) - h - 0.5));
                let x1 = floor_f64((p[0] as f64) + h - 0.5) + 1;
                span(row, x0, x1, width, height, out);
            }
        }
        Kind::Line => line_spans(p[0], p[1], p[2], p[3], width, height, out),
        Kind::Triangle => {
            let x = [p[0] as f32, p[2] as f32, p[4] as f32];
            let y = [p[1] as f32, p[3] as f32, p[5] as f32];
            triangle_spans(x, y, width, height, out);
        }
        Kind::Text => text_spans(p[0], p[1], p[2], &cmd.text, width, height, out),
        _ => {}
    }
}
