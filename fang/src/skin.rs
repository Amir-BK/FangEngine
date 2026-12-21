// fang::skin - a rigidly skinned triangle mesh: every vertex follows exactly one bone, every triangle has its own colour.
// Vertices are stored in the space of their bone (the bind-pose position taken through the bone's inverse rest matrix), so
// drawing a pose is one matrix multiply per vertex with the bone's model-space matrix (Skeleton::world); see
// Renderer::draw_skinned. Winding is CCW = front face, as in fang::mesh.

use crate::anim::Skeleton;
use crate::color::Color;
use crate::math::{Mat4, Vec3};

pub struct SkinMesh {
    pub positions: Vec<Vec3>, // in the space of the vertex's bone
    pub bones: Vec<u32>,      // bone of each vertex
    pub indices: Vec<u32>,
    pub colors: Vec<Color>, // one per triangle
    pub mats: Vec<u8>,      // one per triangle: what it is made of (fang::batch MAT_ constants; the software renderer does not look)
    pub mat: u8,            // what the next triangles are made of
    pub radius: f32,        // bounding radius of the bind pose about the model origin
}

impl SkinMesh {
    pub fn new() -> SkinMesh {
        SkinMesh { positions: Vec::new(), bones: Vec::new(), indices: Vec::new(), colors: Vec::new(), mats: Vec::new(), mat: 0, radius: 0.0 }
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
        self.mats.push(self.mat);
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }
}

// A skinned mesh held in one pose, in the skeleton's model space: the posed vertices, the unit normal of every triangle and
// the bounding sphere of the pose. One of these can be drawn any number of times, each with its own model matrix and tint
// (Renderer::draw_posed), which is how a crowd shares a few poses. The triangles' colours and indices stay in the SkinMesh.
pub struct PosedMesh {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>, // one per triangle, unit length (ZERO for a degenerate triangle)
    pub center: Vec3,       // bounding sphere of the posed vertices
    pub radius: f32,
}

impl PosedMesh {
    pub fn new() -> PosedMesh {
        PosedMesh { positions: Vec::new(), normals: Vec::new(), center: Vec3::ZERO, radius: 0.0 }
    }
}

impl SkinMesh {
    // Poses the mesh into `out`, reusing its buffers: `bones` are the model-space bone matrices of the pose
    // (Skeleton::world). A vertex whose bone is missing from `bones` goes to the origin.
    pub fn pose_into(&self, bones: &[Mat4], out: &mut PosedMesh) {
        let nv = self.positions.len();
        let nt = self.colors.len();
        out.positions.clear();
        out.normals.clear();
        out.center = Vec3::ZERO;
        out.radius = 0.0;
        if nv == 0 || nt == 0 || self.bones.len() < nv || self.indices.len() < nt * 3 {
            return;
        }
        let nb = bones.len();
        for i in 0..nv {
            let b = self.bones[i] as usize;
            if b < nb {
                out.positions.push(bones[b].transform_point(self.positions[i]));
            } else {
                out.positions.push(Vec3::ZERO);
            }
        }
        for t in 0..nt {
            let ia = self.indices[t * 3] as usize;
            let ib = self.indices[t * 3 + 1] as usize;
            let ic = self.indices[t * 3 + 2] as usize;
            if ia >= nv || ib >= nv || ic >= nv {
                out.normals.push(Vec3::ZERO);
                continue;
            }
            let pa = out.positions[ia];
            out.normals.push((out.positions[ib] - pa).cross(out.positions[ic] - pa).normalized());
        }
        let mut lo = out.positions[0];
        let mut hi = lo;
        for i in 1..nv {
            let p = out.positions[i];
            lo = Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
            hi = Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
        }
        let c = (lo + hi) * 0.5;
        let mut m = 0.0f32;
        for i in 0..nv {
            let l = (out.positions[i] - c).length_sq();
            if l > m {
                m = l;
            }
        }
        out.center = c;
        out.radius = m.sqrt();
    }
}
