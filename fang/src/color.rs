// fang::color - 8-bit RGB color.

#[derive(Clone, Copy)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const BLACK: Color = Color { r: 0, g: 0, b: 0 };
    pub const WHITE: Color = Color { r: 255, g: 255, b: 255 };
    pub const RED: Color = Color { r: 230, g: 60, b: 50 };
    pub const GREEN: Color = Color { r: 70, g: 210, b: 90 };
    pub const BLUE: Color = Color { r: 70, g: 120, b: 240 };
    pub const YELLOW: Color = Color { r: 245, g: 220, b: 70 };
    pub const ORANGE: Color = Color { r: 245, g: 150, b: 50 };
    pub const CYAN: Color = Color { r: 80, g: 220, b: 230 };
    pub const GRAY: Color = Color { r: 140, g: 140, b: 150 };

    pub fn rgb(r: u8, g: u8, b: u8) -> Color {
        Color { r: r, g: g, b: b }
    }
    // Multiply brightness by s (clamped to 0..255).
    pub fn scaled(self, s: f32) -> Color {
        Color {
            r: clamp_u8(self.r as f32 * s),
            g: clamp_u8(self.g as f32 * s),
            b: clamp_u8(self.b as f32 * s),
        }
    }
    // Blend toward `o` by t in [0, 1].
    pub fn mix(self, o: Color, t: f32) -> Color {
        Color {
            r: clamp_u8(self.r as f32 + (o.r as f32 - self.r as f32) * t),
            g: clamp_u8(self.g as f32 + (o.g as f32 - self.g as f32) * t),
            b: clamp_u8(self.b as f32 + (o.b as f32 - self.b as f32) * t),
        }
    }
}

pub fn clamp_u8(v: f32) -> u8 {
    if v <= 0.0 {
        return 0;
    }
    if v >= 255.0 {
        return 255;
    }
    (v + 0.5) as u8
}
