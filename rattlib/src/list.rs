// The draw list: what a frame asked for, as plain data. The software renderer and rattlib-vk both play it.

use fang::mesh::Mesh;

use crate::image::Image;
use crate::types::{Color, Vec2, Vec3};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Rect,
    RectOutline,
    Line,
    Circle,
    Triangle,
    Text,
    Cube,
    Sphere,
    Cylinder,
    Cone,
    Plane,
    Grid,
    Line3d,
    Mesh,
    Sprite,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Rect => "rect",
            Kind::RectOutline => "rect_outline",
            Kind::Line => "line",
            Kind::Circle => "circle",
            Kind::Triangle => "triangle",
            Kind::Text => "text",
            Kind::Cube => "cube",
            Kind::Sphere => "sphere",
            Kind::Cylinder => "cylinder",
            Kind::Cone => "cone",
            Kind::Plane => "plane",
            Kind::Grid => "grid",
            Kind::Line3d => "line3d",
            Kind::Mesh => "mesh",
            Kind::Sprite => "sprite",
        }
    }
    pub fn is_3d(self) -> bool {
        match self {
            Kind::Rect | Kind::RectOutline | Kind::Line | Kind::Circle | Kind::Triangle | Kind::Text | Kind::Sprite => false,
            _ => true,
        }
    }
}

// One draw call. What the numbers mean depends on the kind:
//   2D   p: rect x y w h | line x1 y1 x2 y2 | circle cx cy radius | triangle x1 y1 x2 y2 x3 y3 | text x y scale
//   3D   pos: the centre (line3d: one end; mesh: where its origin goes)
//        size: cube full size | sphere x = radius | cylinder, cone x = radius, y = height | plane x, z = full size |
//              grid x = spacing | line3d the other end | mesh x = scale
//        turn: yaw, pitch, roll    n: grid cells, or the mesh's number
// Pictures: sprite p = x y scale, src = the part of the picture (x y w h), flip, angle, color = the tint; a cube, plane or mesh
// with image >= 0 wears that picture, its color the tint.
#[derive(Clone)]
pub struct Cmd {
    pub kind: Kind,
    pub name: String, // empty when the call has no name
    pub color: Color,
    pub p: [i32; 6],
    pub pos: Vec3,
    pub size: Vec3,
    pub turn: Vec3,
    pub n: i32,
    pub text: String,
    pub image: i32, // the picture's number, -1 for none
    pub src: [i32; 4],
    pub flip: [bool; 2],
    pub angle: f32,
}

impl Cmd {
    pub fn new(kind: Kind, color: Color) -> Cmd {
        Cmd { kind: kind, name: String::new(), color: color, p: [0; 6], pos: Vec3::ZERO, size: Vec3::ZERO, turn: Vec3::ZERO, n: 0, text: String::new(), image: -1, src: [0; 4], flip: [false; 2], angle: 0.0 }
    }
}

#[derive(Clone)]
pub struct DrawList {
    pub width: i32,
    pub height: i32,
    pub clear: Color,
    pub eye: Vec3,    // the camera of the 3D calls of this frame
    pub target: Vec3, // what it looks at
    pub cmds: Vec<Cmd>,
}

// Shapes that are made once and used by many calls.
pub struct Assets {
    pub ball: Mesh,              // a unit sphere
    pub meshes: Vec<Vec<Vec3>>,  // the author's meshes: corners, three to a triangle
    pub uvs: Vec<Vec<Vec2>>,     // for each mesh, a picture position per corner, or nothing
    pub images: Vec<Image>,
}
