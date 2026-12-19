// fang::frame - RGBA8 framebuffer (top row first) with a float depth buffer.

use crate::color::Color;

fn iabs(v: i32) -> i32 {
    if v < 0 {
        return -v;
    }
    v
}

pub struct Framebuffer {
    pub width: i32,
    pub height: i32,
    pub color: Vec<u8>,
    pub depth: Vec<f32>,
}

impl Framebuffer {
    pub fn new(width: i32, height: i32) -> Framebuffer {
        let n = (width * height) as usize;
        Framebuffer { width: width, height: height, color: vec![0u8; n * 4], depth: vec![1.0f32; n] }
    }

    // Fill with a color (alpha 255) and reset depth to far (1.0).
    pub fn clear(&mut self, c: Color) {
        let n = (self.width * self.height) as usize;
        for i in 0..n {
            let o = i * 4;
            self.color[o] = c.r;
            self.color[o + 1] = c.g;
            self.color[o + 2] = c.b;
            self.color[o + 3] = 255;
            self.depth[i] = 1.0;
        }
    }

    // Fills rows y0..y1 (clipped) with a vertical blend from `top` (row y0) to `bottom` (row y1 - 1): colour only, depth is
    // untouched. For a sky behind a scene that is drawn afterwards.
    pub fn gradient_rows(&mut self, y0: i32, y1: i32, top: Color, bottom: Color) {
        let mut ya = y0;
        let mut yb = y1;
        if ya < 0 {
            ya = 0;
        }
        if yb > self.height {
            yb = self.height;
        }
        let mut sp = y1 - y0 - 1;
        if sp < 1 {
            sp = 1;
        }
        let span = sp as f32;
        let mut y = ya;
        while y < yb {
            let c = top.mix(bottom, ((y - y0) as f32) / span);
            let mut x = 0;
            while x < self.width {
                let o = ((y * self.width + x) * 4) as usize;
                self.color[o] = c.r;
                self.color[o + 1] = c.g;
                self.color[o + 2] = c.b;
                self.color[o + 3] = 255;
                x += 1;
            }
            y += 1;
        }
    }

    // Bounds-checked, ignores depth.
    pub fn set_pixel(&mut self, x: i32, y: i32, c: Color) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return;
        }
        let o = ((y * self.width + x) * 4) as usize;
        self.color[o] = c.r;
        self.color[o + 1] = c.g;
        self.color[o + 2] = c.b;
        self.color[o + 3] = 255;
    }

    // Filled rectangle, clipped to the screen; ignores depth.
    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Color) {
        let mut x0 = x;
        let mut y0 = y;
        let mut x1 = x + w;
        let mut y1 = y + h;
        if x0 < 0 {
            x0 = 0;
        }
        if y0 < 0 {
            y0 = 0;
        }
        if x1 > self.width {
            x1 = self.width;
        }
        if y1 > self.height {
            y1 = self.height;
        }
        let mut yy = y0;
        while yy < y1 {
            let mut xx = x0;
            while xx < x1 {
                let o = ((yy * self.width + xx) * 4) as usize;
                self.color[o] = c.r;
                self.color[o + 1] = c.g;
                self.color[o + 2] = c.b;
                self.color[o + 3] = 255;
                xx += 1;
            }
            yy += 1;
        }
    }

    // 2D line (Bresenham), clipped per pixel; ignores depth.
    pub fn line_2d(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: Color) {
        // refuse absurd lengths (would only waste time off-screen)
        let big = 1 << 20;
        if iabs(x0) > big || iabs(y0) > big || iabs(x1) > big || iabs(y1) > big {
            return;
        }
        let dx = iabs(x1 - x0);
        let dy = -iabs(y1 - y0);
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        let mut x = x0;
        let mut y = y0;
        loop {
            self.set_pixel(x, y, c);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }
}
