// fang::batch - a static, world-space triangle batch with per-triangle colours and cached face normals, for scenery
// that is built once and drawn every frame (terrain chunks, buildings, trees). Winding is CCW = front face, as in mesh.
//
// Positions are local to the batch; Renderer::draw_batch adds an offset (a pure translation) when drawing, which keeps
// positions small and exact in f32 for worlds far from the origin.

use crate::color::Color;
use crate::math::{atan2, Vec3, PI};

// What a triangle is made of. The software renderer does not look at it; the Vulkan backend's richer look (fangvk's look.frag) draws a
// pattern for each. Set Batch::mat before adding triangles.
pub const MAT_PLAIN: u8 = 0;
pub const MAT_SIDING: u8 = 1;
pub const MAT_BRICK: u8 = 2;
pub const MAT_PLASTER: u8 = 3;
pub const MAT_SHINGLE: u8 = 4;
pub const MAT_TILE: u8 = 5;
pub const MAT_GROUND: u8 = 6;
pub const MAT_ASPHALT: u8 = 7;
pub const MAT_GLASS: u8 = 8;
pub const MAT_FOLIAGE: u8 = 9;
pub const MAT_WATER: u8 = 10;
pub const MAT_WOOD: u8 = 11;
pub const MAT_BARK: u8 = 12;
pub const MAT_ROCK: u8 = 13;
pub const MAT_CONCRETE: u8 = 14;
pub const MAT_DIRT: u8 = 15;
pub const MAT_ENAMEL: u8 = 17; // glossy paint: the body of a car
pub const MAT_INDOOR: u8 = 64; // added to a material: inside a house, where the light of the room falls on it instead of the sky's
pub const MAT_PAINT: u8 = 16; // markings on a road: drawn plain, and they throw no shadow
pub const MAT_GRASS: u8 = 18; // blades of ground cover: shaded as the ground under them
// 20 to 22, 30 and 31 are free
pub const MAT_LAMP: u8 = 29; // the glass of a street lamp or porch lamp (with MAT_LIT); by day it looks like MAT_PLAIN
// Streets of the richer look (worldlib street.rs, fangvk street.glsl). Their corners carry data, not a colour and a normal.
pub const MAT_STREET: u8 = 26; // the road surface
pub const MAT_KERB: u8 = 27; // kerbstones, pavement and the face under them
pub const MAT_VERGE: u8 = 28; // the worn gravel where the ground meets the pavement
pub const MAT_LIT: u8 = 32; // added to a material: it can give light of its own (a lamp's glass, a window with somebody at home)
pub const MAT_CARPAINT: u8 = 23; // a car of the richer look: paint under a clear coat (and its lamp glass, with MAT_LIT)
pub const MAT_CARGLASS: u8 = 24; // its windows: the look lets what is behind them show through
pub const MAT_TAILLAMP: u8 = 25; // its tail lamps (with MAT_LIT): the drawing knows them by this and brightens them while it brakes
// 94 and 95 (30 and 31 with MAT_INDOOR) are the rain and the snow in the air (weather_scene.glsl); 30 and 31 are taken too: look.frag's CROWN and FARCROWN, which grove.vert and tree.vert give the branching trees
// the walls, floors and ceilings of rooms (fangvk's rooms.glsl): the numbers of ground, bark and earth, which no room has, with MAT_INDOOR
pub const MAT_ROOM_WALL: u8 = 64 + 6; // its grain is not one: it says how high the room's floor is
pub const MAT_ROOM_FLOOR: u8 = 64 + 12;
pub const MAT_ROOM_CEILING: u8 = 64 + 15;
pub const MAT_LEAF: u8 = 19; // small leaves: ferns, reeds and the sprays on the near trees' crowns

// Which way a pattern runs on a level triangle (the boards of a floor or a table), as a heading of 255 steps in half a turn. A wall and a roof
// have a direction of their own; a level face has none, and without a grain its pattern follows the axes of the world.
pub const GRAIN_NONE: u8 = 255;

// The grain along (x, z); there and back are the same.
pub fn grain_along(x: f32, z: f32) -> u8 {
    let mut a = atan2(z, x);
    if a < 0.0 {
        a += PI;
    }
    (((a * (255.0 / PI) + 0.5) as i32) % 255) as u8
}

pub struct Batch {
    pub positions: Vec<Vec3>,
    pub indices: Vec<u32>,
    pub colors: Vec<Color>, // one per triangle
    pub normals: Vec<Vec3>, // one per triangle, unit length (ZERO for a degenerate triangle)
    pub mats: Vec<u8>,      // one per triangle (MAT_ constants)
    pub mat: u8,            // what the next triangles are made of
    pub grains: Vec<u8>,    // one per triangle: which way its pattern runs if it is level (grain_along, or GRAIN_NONE)
    pub grain: u8,          // that of the next triangles
    // The first vertices of the batch may carry a colour and a normal of their own (both lists the same length, or empty): a renderer
    // that can blend across a triangle uses them in place of the triangle's, so that rolling ground shows no facets.
    pub smooth_colors: Vec<Color>,
    pub smooth_normals: Vec<Vec3>,
    // Triangles, by their number and in rising order, whose corners have each a colour of their own (soot that fades across a wall); the same
    // renderer blends those.
    pub corner_colors: Vec<(u32, [Color; 3])>,
    pub center: Vec3,       // bounding sphere
    pub radius: f32,
}

impl Batch {
    pub fn new() -> Batch {
        Batch { positions: Vec::new(), indices: Vec::new(), colors: Vec::new(), normals: Vec::new(), mats: Vec::new(), mat: MAT_PLAIN, grains: Vec::new(), grain: GRAIN_NONE, smooth_colors: Vec::new(), smooth_normals: Vec::new(), corner_colors: Vec::new(), center: Vec3::ZERO, radius: 0.0 }
    }
    pub fn add_vertex(&mut self, p: Vec3) -> u32 {
        self.positions.push(p);
        (self.positions.len() - 1) as u32
    }
    // One triangle with its colour; the face normal is computed here, once.
    pub fn add_tri(&mut self, a: u32, b: u32, c: u32, color: Color) {
        let pa = self.positions[a as usize];
        let pb = self.positions[b as usize];
        let pc = self.positions[c as usize];
        self.indices.push(a);
        self.indices.push(b);
        self.indices.push(c);
        self.colors.push(color);
        self.mats.push(self.mat);
        self.grains.push(self.grain);
        self.normals.push((pb - pa).cross(pc - pa).normalized());
    }
    // A quad a-b-c-d (CCW seen from the front) as two triangles.
    pub fn add_quad(&mut self, a: u32, b: u32, c: u32, d: u32, color: Color) {
        self.add_tri(a, b, c, color);
        self.add_tri(a, c, d, color);
    }
    // Convenience: three new vertices and a triangle.
    pub fn add_tri_pts(&mut self, a: Vec3, b: Vec3, c: Vec3, color: Color) {
        let ia = self.add_vertex(a);
        let ib = self.add_vertex(b);
        let ic = self.add_vertex(c);
        self.add_tri(ia, ib, ic, color);
    }
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }
    // Computes the bounding sphere (centre of the axis-aligned box, farthest vertex). Call once after building.
    pub fn finish(&mut self) {
        let n = self.positions.len();
        if n == 0 {
            self.center = Vec3::ZERO;
            self.radius = 0.0;
            return;
        }
        let mut lo = self.positions[0];
        let mut hi = self.positions[0];
        for i in 1..n {
            let p = self.positions[i];
            lo = Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
            hi = Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
        }
        let c = (lo + hi) * 0.5;
        let mut m = 0.0f32;
        for i in 0..n {
            let l = (self.positions[i] - c).length_sq();
            if l > m {
                m = l;
            }
        }
        self.center = c;
        self.radius = m.sqrt();
    }
}

// What a figure is made of (worldlib's people.rs; only the richer look reads them).
pub const MAT_SKIN: u8 = 20;
pub const MAT_CLOTH: u8 = 21;
pub const MAT_SHEEN: u8 = 22; // hair and leather: a soft highlight
