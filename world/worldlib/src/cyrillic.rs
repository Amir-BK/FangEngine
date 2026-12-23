// cyrillic - uppercase vector-stroke Cyrillic glyphs on a 6x10 integer grid (x: 0..=6 left-to-right,
// y: 0..=10 bottom-to-top) for crisp 3D road signs with zero texture files. Each stroke is [x0, y0, x1, y1].
// IDs match worldgen::townname (1=' ', 2='-', 3..=34=A..YA). Pure ASCII source.

use fang::batch::Batch;
use fang::color::Color;
use fang::math::Vec3;

use crate::shapes::quad_pts;

pub const GLYPH_W: f64 = 6.0;
pub const GLYPH_H: f64 = 10.0;

// Alphabet IDs 3..=34 correspond to Unicode U+0410..=U+042F (А..Я).
const S_HYPH: [[u8; 4]; 1] = [[1, 5, 5, 5]];
const S_A: [[u8; 4]; 3] = [[0, 0, 3, 10], [3, 10, 6, 0], [1, 4, 5, 4]];
const S_BE: [[u8; 4]; 7] = [[0, 0, 0, 10], [0, 10, 5, 10], [0, 5, 4, 5], [4, 5, 6, 3], [6, 3, 6, 2], [6, 2, 4, 0], [0, 0, 4, 0]];
const S_VE: [[u8; 4]; 8] = [[0, 0, 0, 10], [0, 10, 4, 10], [4, 10, 5, 8], [5, 8, 4, 5], [0, 5, 4, 5], [4, 5, 6, 3], [6, 3, 4, 0], [0, 0, 4, 0]];
const S_GE: [[u8; 4]; 2] = [[1, 0, 1, 10], [1, 10, 6, 10]];
const S_DE: [[u8; 4]; 6] = [[0, 0, 0, 2], [6, 0, 6, 2], [0, 2, 6, 2], [1, 2, 2, 10], [2, 10, 5, 10], [5, 10, 5, 2]];
const S_YE: [[u8; 4]; 4] = [[1, 0, 1, 10], [1, 10, 6, 10], [1, 5, 5, 5], [1, 0, 6, 0]];
const S_ZH: [[u8; 4]; 5] = [[3, 0, 3, 10], [0, 0, 3, 5], [3, 5, 6, 10], [0, 10, 3, 5], [3, 5, 6, 0]];
const S_ZE: [[u8; 4]; 7] = [[0, 8, 2, 10], [2, 10, 5, 9], [5, 9, 5, 6], [2, 5, 5, 6], [5, 5, 6, 2], [6, 2, 3, 0], [3, 0, 0, 2]];
const S_I: [[u8; 4]; 3] = [[0, 0, 0, 10], [0, 1, 6, 9], [6, 0, 6, 10]];
const S_YJ: [[u8; 4]; 5] = [[0, 0, 0, 9], [0, 1, 6, 8], [6, 0, 6, 9], [2, 10, 3, 9], [3, 9, 4, 10]];
const S_KA: [[u8; 4]; 3] = [[0, 0, 0, 10], [0, 5, 6, 10], [1, 6, 6, 0]];
const S_EL: [[u8; 4]; 3] = [[0, 0, 2, 10], [2, 10, 5, 10], [5, 0, 5, 10]];
const S_EM: [[u8; 4]; 4] = [[0, 0, 0, 10], [0, 10, 3, 3], [3, 3, 6, 10], [6, 0, 6, 10]];
const S_EN: [[u8; 4]; 3] = [[0, 0, 0, 10], [0, 5, 6, 5], [6, 0, 6, 10]];
const S_O: [[u8; 4]; 8] = [[1, 10, 5, 10], [5, 10, 6, 8], [6, 8, 6, 2], [6, 2, 5, 0], [5, 0, 1, 0], [1, 0, 0, 2], [0, 2, 0, 8], [0, 8, 1, 10]];
const S_PE: [[u8; 4]; 3] = [[0, 0, 0, 10], [0, 10, 6, 10], [6, 0, 6, 10]];
const S_ER: [[u8; 4]; 5] = [[0, 0, 0, 10], [0, 10, 4, 10], [4, 10, 6, 8], [6, 8, 4, 5], [0, 5, 4, 5]];
const S_ES: [[u8; 4]; 7] = [[6, 8, 4, 10], [4, 10, 2, 10], [2, 10, 0, 8], [0, 8, 0, 2], [0, 2, 2, 0], [2, 0, 4, 0], [4, 0, 6, 2]];
const S_TE: [[u8; 4]; 2] = [[0, 10, 6, 10], [3, 0, 3, 10]];
const S_U: [[u8; 4]; 2] = [[0, 10, 3, 4], [6, 10, 1, 0]];
const S_EF: [[u8; 4]; 5] = [[3, 0, 3, 10], [0, 3, 6, 3], [0, 7, 6, 7], [0, 3, 0, 7], [6, 3, 6, 7]];
const S_KHA: [[u8; 4]; 2] = [[0, 0, 6, 10], [0, 10, 6, 0]];
const S_TSE: [[u8; 4]; 4] = [[0, 2, 0, 10], [0, 2, 6, 2], [5, 2, 5, 10], [6, 0, 6, 2]];
const S_CHE: [[u8; 4]; 3] = [[0, 10, 0, 5], [0, 5, 6, 5], [6, 0, 6, 10]];
const S_SHA: [[u8; 4]; 4] = [[0, 0, 0, 10], [3, 0, 3, 10], [6, 0, 6, 10], [0, 0, 6, 0]];
const S_SHCHA: [[u8; 4]; 5] = [[0, 2, 0, 10], [2, 2, 2, 10], [5, 2, 5, 10], [0, 2, 6, 2], [6, 0, 6, 2]];
const S_HARD: [[u8; 4]; 6] = [[0, 10, 2, 10], [2, 0, 2, 10], [2, 5, 5, 5], [5, 5, 6, 3], [6, 3, 5, 0], [2, 0, 5, 0]];
const S_Y: [[u8; 4]; 6] = [[0, 0, 0, 10], [0, 5, 3, 5], [3, 5, 4, 3], [4, 3, 3, 0], [0, 0, 3, 0], [6, 0, 6, 10]];
const S_SOFT: [[u8; 4]; 5] = [[0, 0, 0, 10], [0, 5, 4, 5], [4, 5, 6, 3], [6, 3, 4, 0], [0, 0, 4, 0]];
const S_EE: [[u8; 4]; 8] = [[0, 8, 2, 10], [2, 10, 4, 10], [4, 10, 6, 8], [6, 8, 6, 2], [6, 2, 4, 0], [4, 0, 2, 0], [2, 0, 0, 2], [2, 5, 6, 5]];
const S_YU: [[u8; 4]; 8] = [[0, 0, 0, 10], [0, 5, 2, 5], [2, 2, 2, 8], [2, 8, 4, 10], [4, 10, 6, 8], [6, 8, 6, 2], [6, 2, 4, 0], [4, 0, 2, 2]];
const S_YA: [[u8; 4]; 6] = [[6, 0, 6, 10], [6, 10, 2, 10], [2, 10, 0, 8], [0, 8, 2, 5], [2, 5, 6, 5], [3, 5, 0, 0]];

// Figures, the point and the exclamation mark (signs.rs counts the figures from 35).
const S_0: [[u8; 4]; 8] = [[2, 10, 4, 10], [4, 10, 5, 8], [5, 8, 5, 2], [5, 2, 4, 0], [4, 0, 2, 0], [2, 0, 1, 2], [1, 2, 1, 8], [1, 8, 2, 10]];
const S_1: [[u8; 4]; 3] = [[1, 7, 4, 10], [4, 10, 4, 0], [2, 0, 6, 0]];
const S_2: [[u8; 4]; 6] = [[0, 8, 2, 10], [2, 10, 4, 10], [4, 10, 6, 8], [6, 8, 6, 6], [6, 6, 0, 0], [0, 0, 6, 0]];
const S_3: [[u8; 4]; 8] = [[0, 10, 6, 10], [6, 10, 2, 6], [2, 6, 4, 6], [4, 6, 6, 4], [6, 4, 6, 2], [6, 2, 4, 0], [4, 0, 2, 0], [2, 0, 0, 2]];
const S_4: [[u8; 4]; 3] = [[4, 0, 4, 10], [4, 10, 0, 3], [0, 3, 6, 3]];
const S_5: [[u8; 4]; 7] = [[6, 10, 0, 10], [0, 10, 0, 6], [0, 6, 4, 6], [4, 6, 6, 4], [6, 4, 6, 2], [6, 2, 4, 0], [4, 0, 0, 0]];
const S_6: [[u8; 4]; 9] = [[5, 10, 2, 10], [2, 10, 0, 7], [0, 7, 0, 2], [0, 2, 2, 0], [2, 0, 4, 0], [4, 0, 6, 2], [6, 2, 6, 4], [6, 4, 4, 6], [4, 6, 0, 5]];
const S_7: [[u8; 4]; 2] = [[0, 10, 6, 10], [6, 10, 2, 0]];
const S_8: [[u8; 4]; 11] = [[1, 10, 5, 10], [5, 10, 6, 8], [6, 8, 5, 5], [5, 5, 1, 5], [1, 5, 0, 8], [0, 8, 1, 10], [5, 5, 6, 2], [6, 2, 5, 0], [5, 0, 1, 0], [1, 0, 0, 2], [0, 2, 1, 5]];
const S_9: [[u8; 4]; 9] = [[1, 0, 4, 0], [4, 0, 6, 3], [6, 3, 6, 8], [6, 8, 4, 10], [4, 10, 2, 10], [2, 10, 0, 8], [0, 8, 0, 6], [0, 6, 2, 4], [2, 4, 6, 5]];
const S_POINT: [[u8; 4]; 1] = [[2, 0, 3, 0]];
const S_BANG: [[u8; 4]; 2] = [[3, 10, 3, 3], [3, 0, 3, 1]];

pub fn glyph_strokes(id: u8) -> &'static [[u8; 4]] {
    match id {
        2 => &S_HYPH,
        3 => &S_A,
        4 => &S_BE,
        5 => &S_VE,
        6 => &S_GE,
        7 => &S_DE,
        8 => &S_YE,
        9 => &S_ZH,
        10 => &S_ZE,
        11 => &S_I,
        12 => &S_YJ,
        13 => &S_KA,
        14 => &S_EL,
        15 => &S_EM,
        16 => &S_EN,
        17 => &S_O,
        18 => &S_PE,
        19 => &S_ER,
        20 => &S_ES,
        21 => &S_TE,
        22 => &S_U,
        23 => &S_EF,
        24 => &S_KHA,
        25 => &S_TSE,
        26 => &S_CHE,
        27 => &S_SHA,
        28 => &S_SHCHA,
        29 => &S_HARD,
        30 => &S_Y,
        31 => &S_SOFT,
        32 => &S_EE,
        33 => &S_YU,
        34 => &S_YA,
        35 => &S_0,
        36 => &S_1,
        37 => &S_2,
        38 => &S_3,
        39 => &S_4,
        40 => &S_5,
        41 => &S_6,
        42 => &S_7,
        43 => &S_8,
        44 => &S_9,
        45 => &S_POINT,
        46 => &S_BANG,
        _ => &[],
    }
}

// Emit one flat 3D stroke quad on a sign face whose origin is `origin`, horizontal right vector is `right`
// (unit), vertical up vector is `up` (unit), and outward normal is `normal` (unit).
// `u0, v0, u1, v1` are in the sign face's local units; `hw` is half the stroke thickness.
pub fn add_stroke_quad(b: &mut Batch, origin: Vec3, right: Vec3, up: Vec3, normal: Vec3, u0: f32, v0: f32, u1: f32, v1: f32, hw: f32, col: Color) {
    let du = u1 - u0;
    let dv = v1 - v0;
    let len = (du * du + dv * dv).sqrt();
    if len < 1e-4 {
        return;
    }
    // Slight endcap extension so corners join cleanly without notches.
    let tu = du / len;
    let tv = dv / len;
    let nu = -tv;
    let nv = tu;
    let cap = hw * 0.65;
    let au = u0 - tu * cap;
    let av = v0 - tv * cap;
    let bu = u1 + tu * cap;
    let bv = v1 + tv * cap;
    let p0 = origin + right * (au - nu * hw) + up * (av - nv * hw);
    let p1 = origin + right * (au + nu * hw) + up * (av + nv * hw);
    let p2 = origin + right * (bu + nu * hw) + up * (bv + nv * hw);
    let p3 = origin + right * (bu - nu * hw) + up * (bv - nv * hw);
    // Outward winding helper: quad_pts picks orientation facing away from `behind`.
    let behind = origin - normal * 10.0;
    quad_pts(b, p0, p1, p2, p3, behind, col);
}

// Render a sequence of Cyrillic letter IDs centered horizontally at `origin` (vertical center at origin),
// fitting cleanly inside `max_w` x `cell_h`.
pub fn add_text(b: &mut Batch, origin: Vec3, right: Vec3, up: Vec3, normal: Vec3, ids: &[u8], max_w: f32, cell_h: f32, stroke_hw: f32, col: Color) {
    let n = ids.len();
    if n == 0 {
        return;
    }
    let gap_ratio: f32 = 0.34;
    let unit_w = cell_h * 0.56;
    let mut advance = unit_w * (1.0 + gap_ratio);
    let raw_total = (n as f32) * advance - unit_w * gap_ratio;
    let mut scale_x: f32 = 1.0;
    if raw_total > max_w && raw_total > 1e-4 {
        scale_x = max_w / raw_total;
        advance *= scale_x;
    }
    let gw = unit_w * scale_x;
    let total_w = (n as f32) * advance - unit_w * gap_ratio * scale_x;
    let u_start = -0.5 * total_w;
    let v_base = -0.5 * cell_h;
    let sx = gw / (GLYPH_W as f32);
    let sy = cell_h / (GLYPH_H as f32);
    let hw = stroke_hw * scale_x.max(0.6);

    for i in 0..n {
        let id = ids[i];
        let strokes = glyph_strokes(id);
        let u0_char = u_start + (i as f32) * advance;
        for k in 0..strokes.len() {
            let s = strokes[k];
            let x0 = u0_char + (s[0] as f32) * sx;
            let y0 = v_base + (s[1] as f32) * sy;
            let x1 = u0_char + (s[2] as f32) * sx;
            let y1 = v_base + (s[3] as f32) * sy;
            add_stroke_quad(b, origin, right, up, normal, x0, y0, x1, y1, hw, col);
        }
    }
}
