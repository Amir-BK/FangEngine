// pointerdraw - edit mode on the screen; worldlib's pointer.rs says what there is to see. The thing in the hand is drawn see-through
// where it would stand, a frame of corner brackets goes round the thing aimed at, and the words: what is aimed at under the middle of
// the view, at the bottom what is in the hand, the last answer and the keys.

use fang::camera::Camera;
use fang::color::Color;
use fang::math::{cos, sin, tan, Vec3, PI};
use fangvk::gpu::Gpu;
use fangvk::mesh::{push_batch, Vertex, VERTEX_BYTES};
use worldlib::game::Game;
use worldlib::pointer;
use worldlib::things::Thing;

use crate::console::Console;
use crate::screen;

const GHOST_ALPHA: u8 = 150;
const HUD_ROOM: usize = 1 << 20; // of the dynamic buffer, left for the words after the ghost: a buffer that overflows ends the run
const WHITE: Color = Color { r: 255, g: 255, b: 255 };
const GREY: Color = Color { r: 200, g: 200, b: 200 };
const SHADOW: Color = Color { r: 16, g: 16, b: 16 };

// After the game's update: what the view looks at, and the clicks' answers for the log.
pub fn aim(game: &mut Game, console: &Console) {
    pointer::aim(game);
    console.clicked(game.pointer.take_news());
}

// After everything opaque: the thing in the hand, see-through.
pub fn ghost(gpu: &mut Gpu, game: &Game, verts: &mut Vec<Vertex>) {
    let (b, cx, cy) = match game.pointer.ghost() {
        Some(g) => g,
        None => return,
    };
    verts.clear();
    push_batch(b, verts);
    // the batch is in its chunk's coordinates
    let x = (((cx as f64) * 1000.0 - game.ox) * 0.01) as f32;
    let z = (((cy as f64) * 1000.0 - game.oy) * 0.01) as f32;
    for i in 0..verts.len() {
        verts[i].pos[0] += x;
        verts[i].pos[2] += z;
    }
    if verts.len() * VERTEX_BYTES + HUD_ROOM <= gpu.dynamic_free() {
        gpu.draw_dynamic_blend(verts, GHOST_ALPHA);
    }
}

// The frame and the words, before the frame ends. `rich`: the richer look's clean overlay, else the plain HUD, whose font pixel is
// `scale` pixels.
pub fn hud(gpu: &mut Gpu, game: &Game, camera: &Camera, rich: bool, scale: i32) {
    let p = &game.pointer;
    if !p.shows(game) {
        return;
    }
    let (w, h) = (gpu.width(), gpu.height());
    let u = ((h as f32) / 720.0).max(0.7);
    let s = if rich { screen::size(14.0 * u) } else { scale };
    // round the box of a house or a piece of furniture, round a thing's cylinder
    let points: Option<Vec<[f64; 3]>> = match p.frame_box() {
        Some(b) => Some(b.to_vec()),
        None => p.frame().map(|t| ring(&t)),
    };
    if let Some(points) = points {
        brackets(gpu, game, camera, &points, u);
    }
    // the middle of the view, which is what is aimed with (rich survival has its own ticks there)
    if !(rich && game.survival.is_some()) {
        let k = (s / 2).max(1) + 1;
        let (cx, cy) = (w / 2, h / 2);
        gpu.hud_rect(cx - 4 * k - k / 2, cy - k / 2, 9 * k, k, WHITE);
        gpu.hud_rect(cx - k / 2, cy - 4 * k - k / 2, k, 9 * k, WHITE);
    }
    line(gpu, rich, h / 2 + 12 * s, s, WHITE, p.label());

    // the bottom: the keys, over them the hand and what is not saved, over that the last answer; each above what is there already
    let (keys_y, gap) = if rich {
        // (keys up from the foot of the frame, then the hand's line above the keys')
        let (base, gap) = if game.aboard() {
            (188.0, 18.0) // close between the instruments and "Hold Shift to lift off"
        } else if game.driving() {
            (225.0, 24.0) // over the instruments
        } else if game.survival.is_some() {
            (185.0, 24.0) // over the bars, the hotbar and what E would do
        } else {
            (20.0, 72.0) // over the line "F drive" or "F board" too
        };
        (h - (base * u) as i32 - 7 * s, (gap * u) as i32)
    } else {
        let above = match &game.survival {
            Some(sv) => 36 + 10 * (sv.report_lines(((w - 16 * scale) / (6 * scale)).max(1) as usize).len() as i32),
            None => 36,
        };
        (h - (above + 12) * scale, 12 * scale)
    };
    pairs(gpu, rich, keys_y, s, p.hints());
    let unsaved = game.editor.unsaved();
    let mut hand = p.held();
    if unsaved > 0 {
        if hand.len() > 0 {
            hand.push_str("    ");
        }
        hand.push_str(&format!("{} change{} not saved", unsaved, if unsaved == 1 { "" } else { "s" }));
    }
    line(gpu, rich, keys_y - gap, s, WHITE, &hand);
    if let Some(a) = p.answer() {
        let step = if rich { gap.min((24.0 * u) as i32) } else { 12 * scale };
        line(gpu, rich, keys_y - gap - step, s, GREY, a);
    }
}

fn word(gpu: &mut Gpu, rich: bool, x: i32, y: i32, scale: i32, c: Color, text: &str) {
    if rich {
        gpu.hud_label(x, y, scale, c, 1.0, text);
    } else {
        gpu.hud_text(x + scale, y + scale, scale, SHADOW, text);
        gpu.hud_text(x, y, scale, c, text);
    }
}

// A line in the middle, its top at `y`; smaller if the frame is too narrow for it.
fn line(gpu: &mut Gpu, rich: bool, y: i32, scale: i32, c: Color, text: &str) {
    if text.len() == 0 {
        return;
    }
    let units = 6 * (text.len() as i32);
    let scale = scale.min((gpu.width() - 20) / units).max(1);
    let x = (gpu.width() - units * scale) / 2;
    word(gpu, rich, x, y, scale, c, text);
}

// The keys: key, what, key, what, ... in the middle.
fn pairs(gpu: &mut Gpu, rich: bool, y: i32, scale: i32, list: &[&str]) {
    let mut units = -12; // the width in font pixels; 5 between a key and what it does, 12 before the next key
    for i in 0..list.len() {
        units += 6 * (list[i].len() as i32) + if i % 2 == 0 { 5 } else { 12 };
    }
    let scale = scale.min((gpu.width() - 20) / units.max(1)).max(1);
    let mut x = (gpu.width() - units * scale) / 2;
    for i in 0..list.len() {
        let key = i % 2 == 0;
        word(gpu, rich, x, y, scale, if key { WHITE } else { GREY }, list[i]);
        x += (6 * (list[i].len() as i32) + if key { 5 } else { 12 }) * scale;
    }
}

// Points round a thing's cylinder, at its foot and its top in turn.
fn ring(t: &Thing) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    for k in 0..16 {
        let a = ((k / 2) as f32) * PI / 4.0;
        out.push([t.x + t.r * (cos(a) as f64), t.y + t.r * (sin(a) as f64), if k % 2 == 0 { t.z0 } else { t.top }]);
    }
    out
}

// The screen rectangle round some points (x, y, height): left, top, right, bottom. None if it is all behind the eye or off the screen.
fn bounds(game: &Game, camera: &Camera, points: &[[f64; 3]], w: i32, h: i32) -> Option<(i32, i32, i32, i32)> {
    let (forward, right, up) = (camera.forward(), camera.right(), camera.up());
    let focal = 0.5 * (h as f32) / tan(0.5 * camera.fov_y);
    let (mut x0, mut y0, mut x1, mut y1) = (1.0e9f32, 1.0e9f32, -1.0e9f32, -1.0e9f32);
    let mut ahead = 0;
    for k in 0..points.len() {
        let (x, y, z) = (points[k][0], points[k][1], points[k][2]);
        let at = Vec3::new(((x - game.ox) * 0.01) as f32, (z * 0.01) as f32, ((y - game.oy) * 0.01) as f32);
        let v = at - camera.position;
        let d = v.dot(forward);
        if d > 0.05 {
            ahead += 1;
        }
        // a point beside or behind the eye goes far out to its side
        let d = d.max(0.05);
        let sx = 0.5 * (w as f32) + v.dot(right) / d * focal;
        let sy = 0.5 * (h as f32) - v.dot(up) / d * focal;
        x0 = x0.min(sx);
        x1 = x1.max(sx);
        y0 = y0.min(sy);
        y1 = y1.max(sy);
    }
    let edge = 3.0f32;
    let out = (x0.max(edge) as i32, y0.max(edge) as i32, x1.min((w as f32) - edge) as i32, y1.min((h as f32) - edge) as i32);
    if ahead > 0 && out.2 > out.0 && out.3 > out.1 {
        Some(out)
    } else {
        None
    }
}

fn widened(a: i32, b: i32, least: i32) -> (i32, i32) {
    if b - a >= least {
        return (a, b);
    }
    let a = (a + b - least) / 2;
    (a, a + least)
}

fn brackets(gpu: &mut Gpu, game: &Game, camera: &Camera, points: &[[f64; 3]], u: f32) {
    let (x0, y0, x1, y1) = match bounds(game, camera, points, gpu.width(), gpu.height()) {
        Some(b) => b,
        None => return,
    };
    // a post or a bush far off still gets a frame that can be seen round it
    let least = (28.0 * u) as i32;
    let (x0, x1) = widened(x0, x1, least);
    let (y0, y1) = widened(y0, y1, least);
    let thick = ((2.0 * u) as i32).max(2);
    let long = ((x1 - x0).min(y1 - y0) / 3).min((24.0 * u) as i32).max(3 * thick);
    // white on a dark edge, so that it shows on snow and at night
    for pass in 0..2 {
        let (c, g) = if pass == 0 { (SHADOW, 1) } else { (WHITE, 0) };
        for k in 0..4 {
            let x = if k % 2 == 0 { x0 } else { x1 - long };
            let y = if k / 2 == 0 { y0 } else { y1 - thick };
            gpu.hud_rect(x - g, y - g, long + 2 * g, thick + 2 * g, c);
            let x = if k % 2 == 0 { x0 } else { x1 - thick };
            let y = if k / 2 == 0 { y0 } else { y1 - long };
            gpu.hud_rect(x - g, y - g, thick + 2 * g, long + 2 * g, c);
        }
    }
}
