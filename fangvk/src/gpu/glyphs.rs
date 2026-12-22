// fangvk::gpu::glyphs - the letters of the richer look's HUD, drawn from strokes of our own (no font file): each character is a few
// polylines and arcs with round ends. They are turned once, at start, into a small image that holds for every texel the distance to the
// nearest stroke, so that one image gives smooth letters of any size and weight (text.frag).
//
// Units: a capital letter's strokes run from y 0 (the baseline) to y 12, small letters to 8, descenders down to -3.5; x starts at 0.

use fang::math::{cos, sin, PI};

// One stroke list per character, in the order of CHARS. In a list: "x y" pairs make a polyline, "a cx cy rx ry from to" adds an arc of an
// ellipse to it (degrees, counter-clockwise from +x when `to` is the larger one, else clockwise), and ";" starts the next polyline.
const CHARS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz .,:-+!?/%<>()='";
const STROKES: [&str; 78] = [
    "8 8 a 4 8 4 4 0 180 0 4 a 4 4 4 4 180 360 8 8",
    "1.5 9.5 4.5 12 4.5 0",
    "a 4 8.6 3.8 3.4 165 -35 0 0 8 0",
    "a 3.9 9 3.5 3 150 -90 a 3.9 3 4.1 3 90 -150",
    "5.8 0 5.8 12 0 3.6 8 3.6",
    "7.2 12 1 12 0.6 6.8 a 3.9 4.1 4.1 4.1 135 -145",
    "6.8 12 a 6 6.5 6 5.5 90 180 0 4 ; a 4 4 4 4 180 540",
    "0 12 8 12 2.6 0",
    "a 4 9.1 3.4 2.9 -90 270 ; a 4 3.1 4 3.1 90 450",
    "a 4 8 4 4 0 360 ; 8 8 8 6 a 2 6 6 6 0 -90 1.4 0",
    "0 0 4.2 12 8.4 0 ; 1.4 4 7 4",
    "0 0 0 12 4.2 12 a 4.2 9.1 3.1 2.9 90 -90 0 6.2 ; 4.6 6.2 a 4.6 3.1 3.4 3.1 90 -90 0 0",
    "a 4.6 6 4.6 6 46 314",
    "0 0 0 12 2.6 12 a 2.6 6 5.6 6 90 -90 0 0",
    "7.4 12 0 12 0 0 7.4 0 ; 0 6.2 6.4 6.2",
    "7.4 12 0 12 0 0 ; 0 6.2 6.4 6.2",
    "a 4.4 6 4.4 6 46 360 4.8 6",
    "0 0 0 12 ; 8 0 8 12 ; 0 6 8 6",
    "0 0 0 12",
    "6 12 6 3.4 a 3 3.4 3 3.4 0 -180",
    "0 0 0 12 ; 7.6 12 0 4.4 ; 2.8 7.2 8 0",
    "0 12 0 0 7 0",
    "0 0 0 12 5 3.6 10 12 10 0",
    "0 0 0 12 8 0 8 12",
    "a 4.6 6 4.6 6 0 360",
    "0 0 0 12 4.6 12 a 4.6 8.7 3.4 3.3 90 -90 0 5.4",
    "a 4.6 6 4.6 6 0 360 ; 5.6 3 9.2 -0.6",
    "0 0 0 12 4.6 12 a 4.6 8.7 3.4 3.3 90 -90 0 5.4 ; 4.4 5.4 8 0",
    "a 4 9 3.7 3 30 270 a 4 3 4 3 90 -150",
    "0 12 8 12 ; 4 12 4 0",
    "0 12 0 4 a 4 4 4 4 180 360 8 12",
    "0 12 4.2 0 8.4 12",
    "0 12 2.6 0 5.5 9 8.4 0 11 12",
    "0 0 8 12 ; 0 12 8 0",
    "0 12 4.1 5.8 8.2 12 ; 4.1 5.8 4.1 0",
    "0 12 8 12 0 0 8 0",
    // small letters
    "a 3.3 4 3.3 4 0 360 ; 6.6 8 6.6 0",
    "0 12 0 0 ; a 3.3 4 3.3 4 0 360",
    "a 3.5 4 3.5 4 46 314",
    "a 3.3 4 3.3 4 0 360 ; 6.6 12 6.6 0",
    "0 4.2 6.8 4.2 a 3.4 4.1 3.4 4.1 0 318",
    "4.6 12 4 12 a 4 10 2.2 2 90 180 1.8 0 ; 0 8 4.4 8",
    "a 3.3 4 3.3 4 0 360 ; 6.6 8 6.6 -0.8 a 3.4 -0.8 3.2 2.7 0 -150",
    "0 12 0 0 ; 0 5 a 3.1 5 3.1 3 180 0 6.2 0",
    "0 8 0 0 ; 0 11.2 0 11.4",
    "2.6 8 2.6 -1.4 a 0.4 -1.4 2.2 2.1 0 -130 ; 2.6 11.2 2.6 11.4",
    "0 12 0 0 ; 5.6 8 0 2.6 ; 2.2 4.6 6 0",
    "0 12 0 0",
    "0 8 0 0 ; 0 5.4 a 2.5 5.4 2.5 2.6 180 0 5 0 ; 5 5.4 a 7.5 5.4 2.5 2.6 180 0 10 0",
    "0 8 0 0 ; 0 5 a 3.1 5 3.1 3 180 0 6.2 0",
    "a 3.4 4 3.4 4 0 360",
    "0 8 0 -3.5 ; a 3.3 4 3.3 4 0 360",
    "a 3.3 4 3.3 4 0 360 ; 6.6 8 6.6 -3.5",
    "0 8 0 0 ; 0 4.6 a 3.8 4.6 3.8 3.4 180 60",
    "a 2.8 6 2.6 2 35 270 a 2.8 2 2.8 2 90 -145",
    "1.6 11 1.6 2.2 a 3.8 2.2 2.2 2.2 180 290 ; 0 8 4.6 8",
    "0 8 0 3 a 3.1 3 3.1 3 180 360 6.2 8 ; 6.2 8 6.2 0",
    "0 8 3.3 0 6.6 8",
    "0 8 2.3 0 4.7 6 7.1 0 9.4 8",
    "0 0 6 8 ; 0 8 6 0",
    "0 8 3.5 0 ; 7 8 2 -3.5",
    "0 8 6 8 0 0 6 0",
    // space and punctuation
    "",
    "0.2 0.1 0.2 0.3",
    "0.8 0.5 0 -2",
    "0.2 0.4 0.2 0.6 ; 0.2 6.6 0.2 6.8",
    "0.4 5 5 5",
    "0 5 7 5 ; 3.5 1.5 3.5 8.5",
    "0.2 12 0.2 3.6 ; 0.2 0.1 0.2 0.3",
    "a 3.4 9.2 3.4 2.8 160 -55 3.4 5 3.4 3.4 ; 3.4 0.1 3.4 0.3",
    "0 -1 5.8 13",
    "0 0 8 12 ; a 1.7 10 1.7 2 0 360 ; a 6.3 2 1.7 2 0 360",
    "6.6 10 0 6 6.6 2",
    "0 10 6.6 6 0 2",
    "a 4 5.5 4 7.5 120 240",
    "a -1.4 5.5 4 7.5 60 -60",
    "0 7.4 6.4 7.4 ; 0 3.8 6.4 3.8",
    "0.2 12 0.2 9",
];
const SPACE_INDEX: usize = 62;
const SPACE_WIDTH: f32 = 3.6;

pub const COLS: usize = 16;
const ROWS: usize = 5;
const PER_UNIT: usize = 4; // texels to a unit
// a cell of the image, in units: a glyph's strokes plus SPREAD around them
pub const SPREAD: f32 = 3.0; // the distance the image holds up to (texel 255)
pub const LEFT: f32 = -3.0;
pub const RIGHT: f32 = 14.0;
pub const BOTTOM: f32 = -6.5;
pub const TOP: f32 = 15.0;
const CELL_W: usize = 68; // (RIGHT - LEFT) * PER_UNIT
const CELL_H: usize = 86; // (TOP - BOTTOM) * PER_UNIT
pub const WIDTH: usize = COLS * CELL_W;
pub const HEIGHT: usize = ROWS * CELL_H;

pub struct Glyphs {
    pub widths: Vec<f32>, // of each glyph's strokes, units
    pub pixels: Vec<u8>,  // RGBA8, WIDTH x HEIGHT: the distance to the nearest stroke in all four bytes
}

// Which glyph a byte is drawn with; unknown characters are a space.
pub fn index(b: u8) -> usize {
    for i in 0..CHARS.len() {
        if CHARS[i] == b {
            return i;
        }
    }
    SPACE_INDEX
}

// The number at `at` in `text` (spaces before it skipped), and where it ends.
fn number(text: &[u8], at: usize) -> (f32, usize) {
    let mut i = at;
    while i < text.len() && text[i] == b' ' {
        i += 1;
    }
    let mut sign = 1.0f32;
    if i < text.len() && text[i] == b'-' {
        sign = -1.0;
        i += 1;
    }
    let mut v = 0.0f32;
    let mut scale = 0.0f32; // 0 before the decimal point, then the value of the next digit
    while i < text.len() && (text[i] == b'.' || (text[i] >= b'0' && text[i] <= b'9')) {
        if text[i] == b'.' {
            scale = 0.1;
        } else if scale == 0.0 {
            v = v * 10.0 + ((text[i] - b'0') as f32);
        } else {
            v += scale * ((text[i] - b'0') as f32);
            scale *= 0.1;
        }
        i += 1;
    }
    (sign * v, i)
}

// The line segments of one stroke list, as (x0, y0, x1, y1).
fn segments(spec: &str, out: &mut Vec<[f32; 4]>) {
    let text = spec.as_bytes();
    let mut i = 0usize;
    let mut have = false; // is there a point to draw on from?
    let mut x = 0.0f32;
    let mut y = 0.0f32;
    while i < text.len() {
        if text[i] == b' ' {
            i += 1;
        } else if text[i] == b';' {
            have = false;
            i += 1;
        } else if text[i] == b'a' {
            let mut v = [0.0f32; 6];
            let mut at = i + 1;
            for k in 0..6 {
                let (n, end) = number(text, at);
                v[k] = n;
                at = end;
            }
            i = at;
            let mut steps = (((v[5] - v[4]).abs() / 12.0) as i32) + 1;
            if steps < 2 {
                steps = 2;
            }
            for k in 0..(steps + 1) {
                let a = (v[4] + (v[5] - v[4]) * (k as f32) / (steps as f32)) * PI / 180.0;
                let nx = v[0] + v[2] * cos(a);
                let ny = v[1] + v[3] * sin(a);
                if have {
                    out.push([x, y, nx, ny]);
                }
                x = nx;
                y = ny;
                have = true;
            }
        } else {
            let (nx, at) = number(text, i);
            let (ny, end) = number(text, at);
            i = if end > i { end } else { i + 1 };
            if have {
                out.push([x, y, nx, ny]);
            }
            x = nx;
            y = ny;
            have = true;
        }
    }
}

// Draws every glyph into the distance image. A few milliseconds, once.
pub fn build() -> Glyphs {
    let mut widths: Vec<f32> = Vec::new();
    let mut pixels: Vec<u8> = vec![255u8; WIDTH * HEIGHT * 4];
    let mut segs: Vec<[f32; 4]> = Vec::new();
    let unit = 1.0 / (PER_UNIT as f32);
    for g in 0..STROKES.len() {
        segs.clear();
        segments(STROKES[g], &mut segs);
        let mut w = 0.0f32;
        for k in 0..segs.len() {
            w = w.max(segs[k][0]).max(segs[k][2]);
        }
        if g == SPACE_INDEX {
            w = SPACE_WIDTH;
        }
        widths.push(w);
        let cx = (g % COLS) * CELL_W;
        let cy = (g / COLS) * CELL_H;
        for k in 0..segs.len() {
            let s = segs[k];
            // only the texels the segment can be near
            let x0 = (((s[0].min(s[2]) - SPREAD - LEFT) * (PER_UNIT as f32)).max(0.0)) as usize;
            let x1 = ((((s[0].max(s[2]) + SPREAD - LEFT) * (PER_UNIT as f32)).max(0.0)) as usize + 1).min(CELL_W);
            let y0 = (((TOP - s[1].max(s[3]) - SPREAD) * (PER_UNIT as f32)).max(0.0)) as usize;
            let y1 = ((((TOP - s[1].min(s[3]) + SPREAD) * (PER_UNIT as f32)).max(0.0)) as usize + 1).min(CELL_H);
            let dx = s[2] - s[0];
            let dy = s[3] - s[1];
            let len2 = dx * dx + dy * dy;
            for py in y0..y1 {
                let y = TOP - ((py as f32) + 0.5) * unit;
                for px in x0..x1 {
                    let x = LEFT + ((px as f32) + 0.5) * unit;
                    let t = if len2 > 1.0e-8 { (((x - s[0]) * dx + (y - s[1]) * dy) / len2).max(0.0).min(1.0) } else { 0.0 };
                    let ex = x - s[0] - t * dx;
                    let ey = y - s[1] - t * dy;
                    let v = (((ex * ex + ey * ey).sqrt() / SPREAD).min(1.0) * 255.0 + 0.5) as u8;
                    let o = ((cy + py) * WIDTH + cx + px) * 4;
                    if v < pixels[o] {
                        pixels[o] = v;
                        pixels[o + 1] = v;
                        pixels[o + 2] = v;
                        pixels[o + 3] = v;
                    }
                }
            }
        }
    }
    Glyphs { widths: widths, pixels: pixels }
}

// The corners of a glyph's cell in the image, as texture coordinates (left, top, right, bottom).
pub fn cell(g: usize) -> [f32; 4] {
    let u = ((g % COLS) * CELL_W) as f32 / (WIDTH as f32);
    let v = ((g / COLS) * CELL_H) as f32 / (HEIGHT as f32);
    [u, v, u + (CELL_W as f32) / (WIDTH as f32), v + (CELL_H as f32) / (HEIGHT as f32)]
}
