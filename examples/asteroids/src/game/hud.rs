// game::hud - 2D overlay: score/lives text, reticle, radar, nearest-asteroid indicator.

use fang::color::Color;
use fang::font;
use fang::frame::Framebuffer;
use fang::math::{clamp, cos, sin, Quat, Vec3, TWO_PI};
use fang::render::Renderer;
use crate::game::tune;
use crate::game::world::Asteroid;

fn ri(v: f32) -> i32 {
    (v + 0.5).floor() as i32
}

pub fn draw_centered(fb: &mut Framebuffer, y: i32, scale: i32, color: Color, text: &str) {
    let w = font::text_width(text, scale);
    font::draw_text(fb, (fb.width - w) / 2, y, scale, color, text);
}

// "LABEL 123" centred on the screen.
pub fn draw_centered_number(fb: &mut Framebuffer, y: i32, scale: i32, color: Color, label: &str, value: u32) {
    let mut digits = 1;
    let mut v = value;
    while v >= 10 {
        v = v / 10;
        digits += 1;
    }
    let lw = font::text_width(label, scale) + 6 * scale;
    let total = lw + digits * 6 * scale - scale;
    let x = (fb.width - total) / 2;
    font::draw_text(fb, x, y, scale, color, label);
    font::draw_number(fb, x + lw, y, scale, color, value);
}

pub fn draw_circle(fb: &mut Framebuffer, cx: i32, cy: i32, rad: f32, color: Color) {
    let n = 28;
    let mut px = cx + rad as i32;
    let mut py = cy;
    for i in 1..(n + 1) {
        let a = TWO_PI * (i as f32) / (n as f32);
        let x = cx + ri(cos(a) * rad);
        let y = cy + ri(sin(a) * rad);
        fb.line_2d(px, py, x, y, color);
        px = x;
        py = y;
    }
}

pub fn draw_ship_icon(fb: &mut Framebuffer, x: i32, y: i32, s: i32, color: Color) {
    fb.line_2d(x, y - s, x - s * 4 / 5, y + s * 7 / 10, color);
    fb.line_2d(x, y - s, x + s * 4 / 5, y + s * 7 / 10, color);
    fb.line_2d(x - s * 4 / 5, y + s * 7 / 10, x, y + s * 3 / 10, color);
    fb.line_2d(x + s * 4 / 5, y + s * 7 / 10, x, y + s * 3 / 10, color);
}

// Blend the whole screen toward `c` by alpha (0..1).
pub fn tint(fb: &mut Framebuffer, c: Color, alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    let a = clamp(alpha, 0.0, 1.0);
    let n = (fb.width * fb.height) as usize;
    for i in 0..n {
        let o = i * 4;
        let r = fb.color[o] as f32;
        let g = fb.color[o + 1] as f32;
        let b = fb.color[o + 2] as f32;
        fb.color[o] = fang::color::clamp_u8(r + (c.r as f32 - r) * a);
        fb.color[o + 1] = fang::color::clamp_u8(g + (c.g as f32 - g) * a);
        fb.color[o + 2] = fang::color::clamp_u8(b + (c.b as f32 - b) * a);
    }
}

// Aim reticle at a point `ahead` units in front of the ship's nose.
pub fn draw_reticle(r: &mut Renderer, target: Vec3, color: Color) {
    let p = r.project(target);
    if let Some((sx, sy, _z)) = p {
        let x = sx as i32;
        let y = sy as i32;
        r.fb.line_2d(x - 9, y, x - 4, y, color);
        r.fb.line_2d(x + 4, y, x + 9, y, color);
        r.fb.line_2d(x, y - 9, x, y - 4, color);
        r.fb.line_2d(x, y + 4, x, y + 9, color);
        r.fb.set_pixel(x, y, color);
    }
}

pub fn draw_radar(fb: &mut Framebuffer, asteroids: &Vec<Asteroid>, ship_q: Quat, nearest: i32) {
    let cx = tune::W - 52;
    let cy = tune::H - 52;
    let rad = 44.0f32;
    let rim = rad as i32;
    // disc background
    for dy in -rim..(rim + 1) {
        let f = (dy as f32) / rad;
        let half = (1.0 - f * f).max(0.0).sqrt() * rad;
        let hw = half as i32;
        fb.fill_rect(cx - hw, cy + dy, hw * 2 + 1, 1, Color::rgb(6, 14, 30));
    }
    let ring = Color::rgb(50, 100, 150);
    let dim = Color::rgb(24, 52, 82);
    draw_circle(fb, cx, cy, rad, ring);
    draw_circle(fb, cx, cy, rad * 0.5, dim);
    fb.line_2d(cx - rim, cy, cx + rim, cy, dim);
    fb.line_2d(cx, cy - rim, cx, cy + rim, dim);
    // forward marker and own ship
    fb.line_2d(cx, cy - rim - 3, cx, cy - rim + 3, Color::rgb(220, 230, 255));
    fb.fill_rect(cx - 1, cy - 1, 3, 3, Color::rgb(230, 240, 255));

    let inv = ship_q.conjugate();
    let k = rad / (tune::CUBE * 0.5);
    for i in 0..asteroids.len() {
        let a = asteroids[i];
        let l = inv.rotate(a.pos);
        // ship frame: +x right, +y up, -z ahead; radar is top-down with ahead = screen up
        let mut dx = l.x * k;
        let mut dy = l.z * k;
        let len = (dx * dx + dy * dy).sqrt();
        let maxr = rad - 3.0;
        if len > maxr {
            dx = dx * maxr / len;
            dy = dy * maxr / len;
        }
        let sx = cx + ri(dx);
        let sy = cy + ri(dy);
        let stem = ri(clamp(l.y * k * 1.2, -16.0, 16.0));
        let above = l.y >= 0.0;
        let mut col = if above { Color::rgb(140, 225, 255) } else { Color::rgb(255, 150, 90) };
        if (i as i32) == nearest {
            col = Color::WHITE;
        }
        let ex = sx;
        let ey = sy - stem;
        fb.line_2d(sx, sy, ex, ey, col.scaled(0.45));
        let sz = 3 - a.size as i32;
        fb.fill_rect(ex - sz / 2, ey - sz / 2, sz, sz, col);
    }
}

// Bracket around / arrow toward the nearest asteroid. `rel` is its ship-relative position.
pub fn draw_target(r: &mut Renderer, rel: Vec3, dist: f32, radius: f32) {
    let col = Color::rgb(255, 205, 90);
    let cam = r.camera;
    let d = cam.orientation.conjugate().rotate(rel - cam.position);
    let w = tune::W;
    let h = tune::H;
    if d.z < -0.5 {
        if let Some((sx, sy, _z)) = r.project(rel) {
            if sx > 16.0 && sx < (w - 16) as f32 && sy > 16.0 && sy < (h - 16) as f32 {
                let f = (h as f32) * 0.5 / fang::math::tan(cam.fov_y * 0.5);
                let hs = clamp(radius * f / (-d.z), 7.0, 46.0) as i32 + 4;
                let x = sx as i32;
                let y = sy as i32;
                let t = 4;
                // four corner brackets
                r.fb.line_2d(x - hs, y - hs, x - hs + t, y - hs, col);
                r.fb.line_2d(x - hs, y - hs, x - hs, y - hs + t, col);
                r.fb.line_2d(x + hs, y - hs, x + hs - t, y - hs, col);
                r.fb.line_2d(x + hs, y - hs, x + hs, y - hs + t, col);
                r.fb.line_2d(x - hs, y + hs, x - hs + t, y + hs, col);
                r.fb.line_2d(x - hs, y + hs, x - hs, y + hs - t, col);
                r.fb.line_2d(x + hs, y + hs, x + hs - t, y + hs, col);
                r.fb.line_2d(x + hs, y + hs, x + hs, y + hs - t, col);
                font::draw_number(&mut r.fb, x + hs + 4, y - 3, 1, col, dist as u32);
                return;
            }
        }
    }
    // off-screen: arrow on the screen edge
    let mut dx = d.x;
    let mut dy = -d.y;
    let l = (dx * dx + dy * dy).sqrt();
    if l < 1.0e-4 {
        dx = 0.0;
        dy = -1.0;
    } else {
        dx = dx / l;
        dy = dy / l;
    }
    let ex = (w as f32) * 0.5 - 34.0;
    let ey = (h as f32) * 0.5 - 30.0;
    let sx_scale = ex / dx.abs().max(1.0e-4);
    let sy_scale = ey / dy.abs().max(1.0e-4);
    let sc = sx_scale.min(sy_scale);
    let px = (w as f32) * 0.5 + dx * sc;
    let py = (h as f32) * 0.5 + dy * sc;
    let tipx = px + dx * 9.0;
    let tipy = py + dy * 9.0;
    let bx = px - dx * 5.0;
    let by = py - dy * 5.0;
    let nx = -dy * 6.0;
    let ny = dx * 6.0;
    let fb = &mut r.fb;
    fb.line_2d(ri(tipx), ri(tipy), ri(bx + nx), ri(by + ny), col);
    fb.line_2d(ri(tipx), ri(tipy), ri(bx - nx), ri(by - ny), col);
    fb.line_2d(ri(bx + nx), ri(by + ny), ri(bx - nx), ri(by - ny), col);
    let tx = ri(px - dx * 22.0) - 6;
    let ty = ri(py - dy * 16.0) - 3;
    font::draw_number(fb, tx, ty, 1, col, dist as u32);
}
