// The plain data an author works with: points, colours, rectangles. They are rattlib's own (not fang's) so that `pos += vel * dt`
// works and so that the colour names a game wants are all here.

use std::ops::{Add, AddAssign, Mul, MulAssign, Neg, Sub, SubAssign};

#[derive(Clone, Copy)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub fn vec2(x: f32, y: f32) -> Vec2 {
    Vec2 { x: x, y: y }
}

pub fn vec3(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3 { x: x, y: y, z: z }
}

impl Vec2 {
    pub fn new(x: f32, y: f32) -> Vec2 {
        Vec2 { x: x, y: y }
    }
    pub fn dot(self, o: Vec2) -> f32 {
        self.x * o.x + self.y * o.y
    }
    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }
    pub fn distance(self, o: Vec2) -> f32 {
        (self - o).length()
    }
    // Length 1, the same direction; zero stays zero.
    pub fn normalized(self) -> Vec2 {
        let l = self.length();
        if l < 1.0e-20 {
            return vec2(0.0, 0.0);
        }
        self * (1.0 / l)
    }
}

impl Vec3 {
    pub const ZERO: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 0.0 };

    pub fn new(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3 { x: x, y: y, z: z }
    }
    pub fn dot(self, o: Vec3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: Vec3) -> Vec3 {
        vec3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }
    pub fn distance(self, o: Vec3) -> f32 {
        (self - o).length()
    }
    // Length 1, the same direction; zero stays zero.
    pub fn normalized(self) -> Vec3 {
        let l = self.length();
        if l < 1.0e-20 {
            return Vec3::ZERO;
        }
        self * (1.0 / l)
    }
}

impl Add for Vec2 {
    type Output = Vec2;
    fn add(self, o: Vec2) -> Vec2 {
        vec2(self.x + o.x, self.y + o.y)
    }
}
impl Sub for Vec2 {
    type Output = Vec2;
    fn sub(self, o: Vec2) -> Vec2 {
        vec2(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f32> for Vec2 {
    type Output = Vec2;
    fn mul(self, s: f32) -> Vec2 {
        vec2(self.x * s, self.y * s)
    }
}
impl Neg for Vec2 {
    type Output = Vec2;
    fn neg(self) -> Vec2 {
        vec2(-self.x, -self.y)
    }
}
impl AddAssign for Vec2 {
    fn add_assign(&mut self, o: Vec2) {
        self.x += o.x;
        self.y += o.y;
    }
}
impl SubAssign for Vec2 {
    fn sub_assign(&mut self, o: Vec2) {
        self.x -= o.x;
        self.y -= o.y;
    }
}
impl MulAssign<f32> for Vec2 {
    fn mul_assign(&mut self, s: f32) {
        self.x *= s;
        self.y *= s;
    }
}

impl Add for Vec3 {
    type Output = Vec3;
    fn add(self, o: Vec3) -> Vec3 {
        vec3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, o: Vec3) -> Vec3 {
        vec3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<f32> for Vec3 {
    type Output = Vec3;
    fn mul(self, s: f32) -> Vec3 {
        vec3(self.x * s, self.y * s, self.z * s)
    }
}
impl Neg for Vec3 {
    type Output = Vec3;
    fn neg(self) -> Vec3 {
        vec3(-self.x, -self.y, -self.z)
    }
}
impl AddAssign for Vec3 {
    fn add_assign(&mut self, o: Vec3) {
        self.x += o.x;
        self.y += o.y;
        self.z += o.z;
    }
}
impl SubAssign for Vec3 {
    fn sub_assign(&mut self, o: Vec3) {
        self.x -= o.x;
        self.y -= o.y;
        self.z -= o.z;
    }
}
impl MulAssign<f32> for Vec3 {
    fn mul_assign(&mut self, s: f32) {
        self.x *= s;
        self.y *= s;
        self.z *= s;
    }
}

#[derive(Clone, Copy)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const BLACK: Color = Color { r: 0, g: 0, b: 0 };
    pub const WHITE: Color = Color { r: 255, g: 255, b: 255 };
    pub const GRAY: Color = Color { r: 140, g: 140, b: 150 };
    pub const LIGHT_GRAY: Color = Color { r: 200, g: 200, b: 205 };
    pub const DARK_GRAY: Color = Color { r: 70, g: 70, b: 80 };
    pub const RED: Color = Color { r: 230, g: 60, b: 50 };
    pub const GREEN: Color = Color { r: 70, g: 210, b: 90 };
    pub const DARK_GREEN: Color = Color { r: 40, g: 120, b: 60 };
    pub const BLUE: Color = Color { r: 70, g: 120, b: 240 };
    pub const DARK_BLUE: Color = Color { r: 20, g: 30, b: 70 };
    pub const SKY: Color = Color { r: 130, g: 190, b: 245 };
    pub const CYAN: Color = Color { r: 80, g: 220, b: 230 };
    pub const YELLOW: Color = Color { r: 245, g: 220, b: 70 };
    pub const ORANGE: Color = Color { r: 245, g: 150, b: 50 };
    pub const PURPLE: Color = Color { r: 160, g: 90, b: 220 };
    pub const PINK: Color = Color { r: 245, g: 120, b: 180 };
    pub const BROWN: Color = Color { r: 140, g: 95, b: 55 };

    pub fn rgb(r: u8, g: u8, b: u8) -> Color {
        Color { r: r, g: g, b: b }
    }
}

// A rectangle for the collision functions: x and y are the top left corner, w and h the full width and height.
#[derive(Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x: x, y: y, w: w, h: h }
    }
}
