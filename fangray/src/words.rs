// fangray::words - a few lines of text as a small picture, which Tracer::label lays over the window: white on nearly black, in fangvk's letters.
use fangvk::faces::{index, FACES};

const FACE: usize = 2; // 10 x 20
const PAD: usize = 10;
const GAP: usize = 2; // between letters
const LINE: usize = 22;

// Width, height and four bytes a pixel; size: how many pixels wide a point of a letter is.
pub fn picture(lines: &[String], size: usize) -> (usize, usize, Vec<u8>) {
    let letters = FACES[FACE].letters;
    let size = size.max(1);
    let long = |s: &String| s.chars().map(|c| letters[index(c)].0 as usize + GAP).sum::<usize>();
    let w = (lines.iter().map(long).max().unwrap_or(0) + 2 * PAD) * size;
    let h = (lines.len() * LINE + 2 * PAD - 2) * size;
    let mut out = Vec::with_capacity(w * h * 4);
    for _ in 0..w * h {
        out.extend([14, 14, 14, 255]);
    }
    for (n, s) in lines.iter().enumerate() {
        let mut x = PAD;
        for c in s.chars() {
            let (wide, rows) = letters[index(c)];
            for (y, row) in rows.iter().enumerate() {
                for i in 0..wide as usize {
                    if row >> i & 1 == 0 {
                        continue;
                    }
                    for p in 0..size * size {
                        let at = (((PAD + n * LINE + y) * size + p / size) * w + (x + i) * size + p % size) * 4;
                        if let Some(q) = out.get_mut(at..at + 3) {
                            q.fill(235);
                        }
                    }
                }
            }
            x += wide as usize + GAP;
        }
    }
    (w, h, out)
}
