// fang::skin - a rigidly skinned triangle mesh: every vertex follows exactly one bone, every triangle has its own colour.
// Vertices are stored in the space of their bone (the bind-pose position taken through the bone's inverse rest matrix), so
// drawing a pose is one matrix multiply per vertex with the bone's model-space matrix (Skeleton::world); see
// Renderer::draw_skinned. Winding is CCW = front face, as in fang::mesh.

use crate::anim::Skeleton;
use crate::color::Color;
use crate::math::Vec3;

pub struct SkinMesh {
    pub positions: Vec<Vec3>, // in the space of the vertex's bone
    pub bones: Vec<u32>,      // bone of each vertex
    pub indices: Vec<u32>,
    pub colors: Vec<Color>, // one per triangle
    pub radius: f32,        // bounding radius of the bind pose about the model origin
}

impl SkinMesh {
    pub fn new() -> SkinMesh {
        SkinMesh { positions: Vec::new(), bones: Vec::new(), indices: Vec::new(), colors: Vec::new(), radius: 0.0 }
    }

    // A vertex at `bind` (a model-space point in the skeleton's rest pose) that follows `bone`.
    pub fn add_vertex(&mut self, skel: &Skeleton, bone: usize, bind: Vec3) -> u32 {
        let local = skel.inverse_bind(bone).transform_point(bind);
        self.positions.push(local);
        self.bones.push(bone as u32);
        let l = bind.length();
        if l > self.radius {
            self.radius = l;
        }
        (self.positions.len() - 1) as u32
    }

    pub fn add_tri(&mut self, a: u32, b: u32, c: u32, color: Color) {
        self.indices.push(a);
        self.indices.push(b);
        self.indices.push(c);
        self.colors.push(color);
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }
}
