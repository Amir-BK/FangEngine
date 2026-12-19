// fang::mesh - indexed triangle meshes (CCW winding = front face) and generators.

use crate::math::Vec3;
use crate::rng::Rng;

pub struct Mesh {
    pub positions: Vec<Vec3>,
    pub indices: Vec<u32>,
    pub bounding_radius: f32,
}

impl Mesh {
    pub fn new() -> Mesh {
        Mesh { positions: Vec::new(), indices: Vec::new(), bounding_radius: 0.0 }
    }
    pub fn add_vertex(&mut self, p: Vec3) -> u32 {
        self.positions.push(p);
        (self.positions.len() - 1) as u32
    }
    pub fn add_triangle(&mut self, a: u32, b: u32, c: u32) {
        self.indices.push(a);
        self.indices.push(b);
        self.indices.push(c);
    }
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }
    // Largest vertex distance from the model-space origin.
    pub fn compute_bounds(&mut self) {
        let mut m = 0.0f32;
        for i in 0..self.positions.len() {
            let l = self.positions[i].length_sq();
            if l > m {
                m = l;
            }
        }
        self.bounding_radius = m.sqrt();
    }
}

// Axis-aligned cube centered at the origin with edge length `size`.
pub fn cube(size: f32) -> Mesh {
    let h = size * 0.5;
    let mut m = Mesh::new();
    // vertex index bits: x = bit0, y = bit1, z = bit2 (set = +h)
    for i in 0..8 {
        let x = if i & 1 != 0 { h } else { -h };
        let y = if i & 2 != 0 { h } else { -h };
        let z = if i & 4 != 0 { h } else { -h };
        m.add_vertex(Vec3::new(x, y, z));
    }
    // each face as a CCW quad seen from outside
    // +X: 1,3,7,5   -X: 0,4,6,2
    // +Y: 2,6,7,3   -Y: 0,1,5,4
    // +Z: 4,5,7,6   -Z: 0,2,3,1
    let quads: [[u32; 4]; 6] = [
        [1, 3, 7, 5],
        [0, 4, 6, 2],
        [2, 6, 7, 3],
        [0, 1, 5, 4],
        [4, 5, 7, 6],
        [0, 2, 3, 1],
    ];
    for q in 0..6 {
        m.add_triangle(quads[q][0], quads[q][1], quads[q][2]);
        m.add_triangle(quads[q][0], quads[q][2], quads[q][3]);
    }
    m.compute_bounds();
    m
}

// Midpoint lookup for icosphere subdivision, without HashMap: per-vertex linked lists.
struct EdgeCache {
    head: Vec<i32>,
    other: Vec<u32>,
    mid: Vec<u32>,
    next: Vec<i32>,
}

fn midpoint(mesh: &mut Mesh, cache: &mut EdgeCache, a: u32, b: u32) -> u32 {
    let mut lo = a;
    let mut hi = b;
    if lo > hi {
        lo = b;
        hi = a;
    }
    let mut e = cache.head[lo as usize];
    while e >= 0 {
        if cache.other[e as usize] == hi {
            return cache.mid[e as usize];
        }
        e = cache.next[e as usize];
    }
    let p = (mesh.positions[a as usize] + mesh.positions[b as usize]).normalized();
    let id = mesh.add_vertex(p);
    cache.other.push(hi);
    cache.mid.push(id);
    cache.next.push(cache.head[lo as usize]);
    cache.head[lo as usize] = (cache.other.len() - 1) as i32;
    id
}

fn push_tri(v: &mut Vec<u32>, a: u32, b: u32, c: u32) {
    v.push(a);
    v.push(b);
    v.push(c);
}

// Unit-radius icosphere. subdivisions 0 = icosahedron (20 tris), each level x4.
pub fn icosphere(subdivisions: u32) -> Mesh {
    let mut m = Mesh::new();
    let t = (1.0 + 5.0f32.sqrt()) * 0.5;
    let base: [[f32; 3]; 12] = [
        [-1.0, t, 0.0],
        [1.0, t, 0.0],
        [-1.0, -t, 0.0],
        [1.0, -t, 0.0],
        [0.0, -1.0, t],
        [0.0, 1.0, t],
        [0.0, -1.0, -t],
        [0.0, 1.0, -t],
        [t, 0.0, -1.0],
        [t, 0.0, 1.0],
        [-t, 0.0, -1.0],
        [-t, 0.0, 1.0],
    ];
    for i in 0..12 {
        m.add_vertex(Vec3::new(base[i][0], base[i][1], base[i][2]).normalized());
    }
    let faces: [[u32; 3]; 20] = [
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    for f in 0..20 {
        m.add_triangle(faces[f][0], faces[f][1], faces[f][2]);
    }
    for _level in 0..subdivisions {
        let mut next: Vec<u32> = Vec::new();
        let mut cache = EdgeCache {
            head: vec![-1; m.positions.len()],
            other: Vec::new(),
            mid: Vec::new(),
            next: Vec::new(),
        };
        let tris = m.indices.len() / 3;
        for t in 0..tris {
            let a = m.indices[t * 3];
            let b = m.indices[t * 3 + 1];
            let c = m.indices[t * 3 + 2];
            let ab = midpoint(&mut m, &mut cache, a, b);
            let bc = midpoint(&mut m, &mut cache, b, c);
            let ca = midpoint(&mut m, &mut cache, c, a);
            push_tri(&mut next, a, ab, ca);
            push_tri(&mut next, b, bc, ab);
            push_tri(&mut next, c, ca, bc);
            push_tri(&mut next, ab, bc, ca);
        }
        m.indices = next;
    }
    m.compute_bounds();
    m
}

// Lumpy asteroid: an icosphere whose shared vertices are pushed radially by noise
// (same vertex moves for every triangle that uses it, so no cracks).
// roughness 0.0 = perfect sphere, 0.3 = very lumpy. Radius is about 1.
pub fn rock(seed: u32, subdivisions: u32, roughness: f32) -> Mesh {
    let mut m = icosphere(subdivisions);
    let mut rng = Rng::new(seed);
    // low-frequency lumps: a few random directions that push the surface out or in
    let mut dirs: [Vec3; 5] = [Vec3::ZERO; 5];
    let mut amps: [f32; 5] = [0.0; 5];
    for i in 0..5 {
        dirs[i] = rng.unit_vec3();
        amps[i] = rng.range(-1.0, 1.0);
    }
    for i in 0..m.positions.len() {
        let p = m.positions[i];
        let mut lump = 0.0;
        for k in 0..5 {
            let d = p.dot(dirs[k]);
            if d > 0.3 {
                lump += amps[k] * (d - 0.3);
            }
        }
        let noise = rng.range(-1.0, 1.0);
        let r = 1.0 + roughness * (0.6 * noise + 0.8 * lump);
        let r = if r < 0.3 { 0.3 } else { r };
        m.positions[i] = p * r;
    }
    m.compute_bounds();
    m
}

// Low-poly dart / arrowhead pointing along -Z, about 1 unit long (nose at z=-0.55, tail at z=0.45).
pub fn ship() -> Mesh {
    let mut m = Mesh::new();
    let n = m.add_vertex(Vec3::new(0.0, 0.0, -0.55)); // nose
    let l = m.add_vertex(Vec3::new(-0.42, -0.04, 0.45)); // left wing tip
    let r = m.add_vertex(Vec3::new(0.42, -0.04, 0.45)); // right wing tip
    let t = m.add_vertex(Vec3::new(0.0, 0.2, 0.3)); // top fin
    let b = m.add_vertex(Vec3::new(0.0, -0.14, 0.3)); // belly
    // Convex hull of 5 points; each face is wound so its normal points away from the centroid.
    let tris: [[u32; 3]; 6] = [
        [n, l, t],
        [n, t, r],
        [n, b, l],
        [n, r, b],
        [l, b, t],
        [r, t, b],
    ];
    let mut c = Vec3::ZERO;
    for i in 0..5 {
        c = c + m.positions[i];
    }
    c = c * 0.2;
    for i in 0..6 {
        let a = tris[i][0];
        let bb = tris[i][1];
        let cc = tris[i][2];
        let pa = m.positions[a as usize];
        let pb = m.positions[bb as usize];
        let pc = m.positions[cc as usize];
        let nrm = (pb - pa).cross(pc - pa);
        let mid = (pa + pb + pc) * (1.0 / 3.0);
        if nrm.dot(mid - c) >= 0.0 {
            m.add_triangle(a, bb, cc);
        } else {
            m.add_triangle(a, cc, bb);
        }
    }
    m.compute_bounds();
    m
}
