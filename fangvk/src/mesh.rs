// fangvk::mesh - the vertex format of the GPU backend and the conversion of fang's CPU-side geometry into it.
//
// A vertex is a position, a unit normal and a colour (20 bytes). The look is flat-shaded low-poly, so every triangle has its
// own three vertices that all carry the face normal and the face colour (no sharing, no index buffer); the lighting itself
// is done per fragment in the shader.

use fang::batch::Batch;
use fang::color::Color;
use fang::math::{Mat4, Vec3};
use fang::skin::SkinMesh;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [i8; 4], // x, y, z as signed normalized bytes (the fourth is unused)
    pub color: [u8; 4],  // r, g, b, a
}

pub const VERTEX_BYTES: usize = 20;

// A unit-range float as a signed normalized byte.
fn snorm(v: f32) -> i8 {
    let c = v.max(-1.0).min(1.0);
    (c * 127.0 + if c < 0.0 { -0.5 } else { 0.5 }) as i8
}

impl Vertex {
    pub fn new(p: Vec3, n: Vec3, c: Color) -> Vertex {
        Vertex { pos: [p.x, p.y, p.z], normal: [snorm(n.x), snorm(n.y), snorm(n.z), 0], color: [c.r, c.g, c.b, 255] }
    }
}

// Appends the triangles of a batch (positions as stored; the draw call adds the batch's offset).
pub fn push_batch(b: &Batch, out: &mut Vec<Vertex>) {
    let nv = b.positions.len();
    let nt = b.colors.len();
    if nv == 0 || nt == 0 || b.indices.len() < nt * 3 || b.normals.len() < nt {
        return;
    }
    out.reserve(nt * 3);
    for t in 0..nt {
        let ia = b.indices[t * 3] as usize;
        let ib = b.indices[t * 3 + 1] as usize;
        let ic = b.indices[t * 3 + 2] as usize;
        if ia >= nv || ib >= nv || ic >= nv {
            continue;
        }
        let n = b.normals[t];
        let c = b.colors[t];
        out.push(Vertex::new(b.positions[ia], n, c));
        out.push(Vertex::new(b.positions[ib], n, c));
        out.push(Vertex::new(b.positions[ic], n, c));
    }
}

// Appends a skinned mesh in the pose given by `bones` (model-space bone matrices, as fang::anim::Skeleton::world writes them)
// and placed by `model`. The vertices are in world space (relative to whatever origin `model` uses). `scratch` is working
// space for the posed positions, kept by the caller so that a frame does not allocate.
pub fn push_skinned(mesh: &SkinMesh, bones: &[Mat4], model: &Mat4, scratch: &mut Vec<Mat4>, posed: &mut Vec<Vec3>, out: &mut Vec<Vertex>) {
    let nv = mesh.positions.len();
    let nt = mesh.colors.len();
    if nv == 0 || nt == 0 || mesh.bones.len() < nv || mesh.indices.len() < nt * 3 {
        return;
    }
    let nb = bones.len();
    scratch.clear();
    for b in 0..nb {
        scratch.push(model.mul(&bones[b]));
    }
    posed.clear();
    for i in 0..nv {
        let b = mesh.bones[i] as usize;
        if b < nb {
            posed.push(scratch[b].transform_point(mesh.positions[i]));
        } else {
            posed.push(Vec3::ZERO);
        }
    }
    out.reserve(nt * 3);
    for t in 0..nt {
        let ia = mesh.indices[t * 3] as usize;
        let ib = mesh.indices[t * 3 + 1] as usize;
        let ic = mesh.indices[t * 3 + 2] as usize;
        if ia >= nv || ib >= nv || ic >= nv {
            continue;
        }
        if (mesh.bones[ia] as usize) >= nb || (mesh.bones[ib] as usize) >= nb || (mesh.bones[ic] as usize) >= nb {
            continue;
        }
        let pa = posed[ia];
        let pb = posed[ib];
        let pc = posed[ic];
        let n = (pb - pa).cross(pc - pa).normalized();
        let c = mesh.colors[t];
        out.push(Vertex::new(pa, n, c));
        out.push(Vertex::new(pb, n, c));
        out.push(Vertex::new(pc, n, c));
    }
}
