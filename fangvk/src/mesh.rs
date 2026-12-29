// fangvk::mesh - the vertex format of the GPU backend and the conversion of fang's CPU-side geometry into it.
//
// A vertex is a position, a unit normal and a colour (20 bytes). The look is flat-shaded low-poly, so every triangle has its
// own three vertices that all carry the face normal and the face colour (no sharing, no index buffer); the lighting itself
// is done per fragment in the shader. Shapes that are drawn a great many times, the trees', are the exception: corners_once.

use fang::batch::{Batch, GRAIN_NONE};
use fang::color::Color;
use fang::math::{Mat4, Quat, Vec3};
use fang::skin::{SkinMesh, SoftMesh, SoftVert};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [i8; 4], // x, y, z as signed normalized bytes, and the material (Batch::mat; only the richer look reads it)
    pub color: [u8; 4],  // r, g, b, a (a batch's triangles: the grain of a level one, fang::batch; 255 is none)
}

pub const VERTEX_BYTES: usize = 20;

// A vertex as the words the graphics card reads.
pub fn vertex_words(v: &Vertex) -> [u32; VERTEX_BYTES / 4] {
    let n = v.normal;
    [v.pos[0].to_bits(), v.pos[1].to_bits(), v.pos[2].to_bits(), u32::from_le_bytes([n[0] as u8, n[1] as u8, n[2] as u8, n[3] as u8]), u32::from_le_bytes(v.color)]
}

// The corners of a list of triangles with every different one kept once, in the order in which they first come, and for each corner of `verts` the
// number of the one it is: what Gpu::upload_shape takes. The card then works out a corner once for all the triangles round it.
pub fn corners_once(verts: &[Vertex]) -> (Vec<Vertex>, Vec<u32>) {
    let mut size = 16usize;
    while size < verts.len() * 2 {
        size *= 2;
    }
    let mut table: Vec<u32> = vec![u32::MAX; size]; // numbers of kept corners: each is at the first place that was free from its own on
    let mut kept: Vec<Vertex> = Vec::new();
    let mut index: Vec<u32> = Vec::new();
    for v in verts.iter() {
        let words = vertex_words(v);
        let mut h = 0u32;
        for k in 0..words.len() {
            h = (h ^ words[k]).wrapping_mul(0x9E3779B1);
            h ^= h >> 15;
        }
        let mut at = (h as usize) & (size - 1);
        while table[at] != u32::MAX && vertex_words(&kept[table[at] as usize]) != words {
            at = (at + 1) & (size - 1);
        }
        if table[at] == u32::MAX {
            table[at] = kept.len() as u32;
            kept.push(*v);
        }
        index.push(table[at]);
    }
    (kept, index)
}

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

// Vertex i of a batch in a triangle with normal n, colour c, material m and grain g: a vertex with a colour and a normal of its own keeps those.
fn batch_vertex(b: &Batch, i: usize, n: Vec3, c: Color, m: u8, g: u8) -> Vertex {
    let mut v = Vertex::new(b.positions[i], n, c);
    if i < b.smooth_normals.len() && i < b.smooth_colors.len() {
        v = Vertex::new(b.positions[i], b.smooth_normals[i], b.smooth_colors[i]);
    }
    v.normal[3] = m as i8;
    v.color[3] = g;
    v
}

// Appends the triangles of a batch (positions as stored; the draw call adds the batch's offset).
pub fn push_batch(b: &Batch, out: &mut Vec<Vertex>) {
    let nv = b.positions.len();
    let nt = b.colors.len();
    if nv == 0 || nt == 0 || b.indices.len() < nt * 3 || b.normals.len() < nt {
        return;
    }
    out.reserve(nt * 3);
    let mut own = 0; // the next triangle whose corners have colours of their own
    for t in 0..nt {
        let ia = b.indices[t * 3] as usize;
        let ib = b.indices[t * 3 + 1] as usize;
        let ic = b.indices[t * 3 + 2] as usize;
        if ia >= nv || ib >= nv || ic >= nv {
            continue;
        }
        let n = b.normals[t];
        let c = b.colors[t];
        let m = if t < b.mats.len() { b.mats[t] } else { 0 };
        let g = if t < b.grains.len() { b.grains[t] } else { GRAIN_NONE };
        while own < b.corner_colors.len() && (b.corner_colors[own].0 as usize) < t {
            own += 1;
        }
        let mut cs = [c, c, c];
        if own < b.corner_colors.len() && b.corner_colors[own].0 as usize == t {
            cs = b.corner_colors[own].1;
        }
        out.push(batch_vertex(b, ia, n, cs[0], m, g));
        out.push(batch_vertex(b, ib, n, cs[1], m, g));
        out.push(batch_vertex(b, ic, n, cs[2], m, g));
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
        let m = if t < mesh.mats.len() { mesh.mats[t] as i8 } else { 0 };
        for p in [pa, pb, pc] {
            let mut v = Vertex::new(p, n, c);
            v.normal[3] = m;
            out.push(v);
        }
    }
}

// Do two vertices of a soft figure have the same normal in every pose?
fn same_normal(v: &SoftVert, w: &SoftVert) -> bool {
    let same = |a: Vec3, b: Vec3| a.x == b.x && a.y == b.y && a.z == b.z;
    v.bone[0] == w.bone[0] && v.weight == w.weight && same(v.normal[0], w.normal[0]) && (v.weight <= 0.0 || (v.bone[1] == w.bone[1] && same(v.normal[1], w.normal[1])))
}

fn mat_to_quat(m: &Mat4) -> Quat {
    let x = Vec3::new(m.m[0], m.m[1], m.m[2]);
    let y = Vec3::new(m.m[4], m.m[5], m.m[6]);
    let z = Vec3::new(m.m[8], m.m[9], m.m[10]);
    let trace = x.x + y.y + z.z;
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        Quat::new((y.z - z.y) / s, (z.x - x.z) / s, (x.y - y.x) / s, 0.25 * s)
    } else if x.x > y.y && x.x > z.z {
        let s = (1.0 + x.x - y.y - z.z).max(1.0e-9).sqrt() * 2.0;
        Quat::new(0.25 * s, (y.x + x.y) / s, (z.x + x.z) / s, (y.z - z.y) / s)
    } else if y.y > z.z {
        let s = (1.0 + y.y - x.x - z.z).max(1.0e-9).sqrt() * 2.0;
        Quat::new((y.x + x.y) / s, 0.25 * s, (z.y + y.z) / s, (z.x - x.z) / s)
    } else {
        let s = (1.0 + z.z - x.x - y.y).max(1.0e-9).sqrt() * 2.0;
        Quat::new((z.x + x.z) / s, (z.y + y.z) / s, 0.25 * s, (x.y - y.x) / s)
    };
    q.normalized()
}

fn is_rigid(m: &Mat4) -> bool {
    let l0 = m.m[0] * m.m[0] + m.m[1] * m.m[1] + m.m[2] * m.m[2];
    l0 > 0.96 && l0 < 1.04
}

// As push_skinned for a figure with smooth normals and soft joints (fang::skin::SoftMesh): each vertex is posed once, `posed` is
// working space kept by the caller, and the triangles are written out vertex by vertex as the buffers want them. Uses volume-preserving
// dual-quaternion skinning on blended joints when bone matrices are rigid, falling back to LBS for scaled bones (ragdolls).
pub fn push_soft(mesh: &SoftMesh, bones: &[Mat4], model: &Mat4, scratch: &mut Vec<Mat4>, posed: &mut Vec<Vertex>, out: &mut Vec<Vertex>) {
    push_soft_displaced(mesh, bones, model, &[], scratch, posed, out);
}

// Like push_soft, plus optional model-space vertex overrides (XPBD coat cloth simulation) with dynamic face-normal recomputation.
pub fn push_soft_displaced(mesh: &SoftMesh, bones: &[Mat4], model: &Mat4, overrides: &[(u32, Vec3)], scratch: &mut Vec<Mat4>, posed: &mut Vec<Vertex>, out: &mut Vec<Vertex>) {
    let nb = bones.len();
    scratch.clear();
    for b in 0..nb {
        scratch.push(model.mul(&bones[b]));
    }
    let use_dqs = nb > 0 && mesh.inv_bind.len() >= nb && is_rigid(&bones[0]) && is_rigid(&bones[nb - 1]);
    let mut dq_r: Vec<Quat> = Vec::new();
    let mut dq_d: Vec<Quat> = Vec::new();
    if use_dqs {
        for b in 0..nb {
            let sm = bones[b].mul(&mesh.inv_bind[b]);
            let qr = mat_to_quat(&sm);
            let tq = Quat::new(sm.m[12], sm.m[13], sm.m[14], 0.0).mul(qr);
            let qd = Quat::new(tq.x * 0.5, tq.y * 0.5, tq.z * 0.5, tq.w * 0.5);
            dq_r.push(qr);
            dq_d.push(qd);
        }
    }
    posed.clear();
    // The corners of a flat face have one normal, one after the other: it is turned once.
    let mut turned = [0i8; 3];
    for i in 0..mesh.verts.len() {
        let v = &mesh.verts[i];
        let a = v.bone[0] as usize;
        let b = v.bone[1] as usize;
        let known = a < nb && b < nb;
        let blended = known && v.weight > 0.0 && a != b;
        let first = if i < mesh.same.len() { mesh.same[i] as usize } else { i };
        let need_norm = i == 0 || !same_normal(v, &mesh.verts[i - 1]);
        let mut p = Vec3::ZERO;
        if use_dqs && blended {
            if first < i && !need_norm {
                let at = posed[first].pos;
                p = Vec3::new(at[0], at[1], at[2]);
            } else {
                let w = v.weight;
                let k = 1.0 - w;
                let qa = dq_r[a];
                let qb = dq_r[b];
                let s = if qa.dot(qb) < 0.0 { -w } else { w };
                let rx = qa.x * k + qb.x * s;
                let ry = qa.y * k + qb.y * s;
                let rz = qa.z * k + qb.z * s;
                let rw = qa.w * k + qb.w * s;
                let inv_l = 1.0 / (rx * rx + ry * ry + rz * rz + rw * rw).sqrt().max(1.0e-12);
                let r = Quat::new(rx * inv_l, ry * inv_l, rz * inv_l, rw * inv_l);
                if first < i {
                    let at = posed[first].pos;
                    p = Vec3::new(at[0], at[1], at[2]);
                } else {
                    let da = dq_d[a];
                    let db = dq_d[b];
                    let d = Quat::new((da.x * k + db.x * s) * inv_l, (da.y * k + db.y * s) * inv_l, (da.z * k + db.z * s) * inv_l, (da.w * k + db.w * s) * inv_l);
                    let tq = d.mul(r.conjugate());
                    let t = Vec3::new(tq.x * 2.0, tq.y * 2.0, tq.z * 2.0);
                    let pm = r.rotate(v.bind_pos) + t;
                    p = model.transform_point(pm);
                }
                if need_norm {
                    let n = model.transform_dir(r.rotate(v.bind_normal)).normalized();
                    turned = [snorm(n.x), snorm(n.y), snorm(n.z)];
                }
            }
        } else {
            if first < i {
                let at = posed[first].pos;
                p = Vec3::new(at[0], at[1], at[2]);
            } else if known {
                p = scratch[a].transform_point(v.at[0]);
                if v.weight > 0.0 && a != b {
                    p = p + (scratch[b].transform_point(v.at[1]) - p) * v.weight;
                }
            }
            if need_norm {
                let mut n = Vec3::ZERO;
                if known {
                    n = scratch[a].transform_dir(v.normal[0]);
                    if v.weight > 0.0 && a != b {
                        n = n + (scratch[b].transform_dir(v.normal[1]) - n) * v.weight;
                    }
                }
                let n = n.normalized();
                turned = [snorm(n.x), snorm(n.y), snorm(n.z)];
            }
        }
        posed.push(Vertex { pos: [p.x, p.y, p.z], normal: [turned[0], turned[1], turned[2], v.mat as i8], color: v.color });
    }
    let has_cloth = !overrides.is_empty();
    let mut touched: Vec<bool> = Vec::new();
    if has_cloth {
        touched = vec![false; posed.len()];
        for k in 0..overrides.len() {
            let (vid, mp) = overrides[k];
            let idx = vid as usize;
            if idx < posed.len() {
                let wp = model.transform_point(mp);
                posed[idx].pos = [wp.x, wp.y, wp.z];
                touched[idx] = true;
            }
        }
    }
    out.reserve(mesh.indices.len());
    if !has_cloth {
        for k in 0..mesh.indices.len() {
            let i = mesh.indices[k] as usize;
            if i < posed.len() {
                out.push(posed[i]);
            }
        }
    } else {
        let nt = mesh.indices.len() / 3;
        for t in 0..nt {
            let i0 = mesh.indices[t * 3] as usize;
            let i1 = mesh.indices[t * 3 + 1] as usize;
            let i2 = mesh.indices[t * 3 + 2] as usize;
            if i0 >= posed.len() || i1 >= posed.len() || i2 >= posed.len() {
                continue;
            }
            let mut v0 = posed[i0];
            let mut v1 = posed[i1];
            let mut v2 = posed[i2];
            if touched[i0] || touched[i1] || touched[i2] {
                let p0 = Vec3::new(v0.pos[0], v0.pos[1], v0.pos[2]);
                let p1 = Vec3::new(v1.pos[0], v1.pos[1], v1.pos[2]);
                let p2 = Vec3::new(v2.pos[0], v2.pos[1], v2.pos[2]);
                let n = (p1 - p0).cross(p2 - p0).normalized();
                if n.length_sq() > 0.25 {
                    let nx = snorm(n.x);
                    let ny = snorm(n.y);
                    let nz = snorm(n.z);
                    v0.normal = [nx, ny, nz, v0.normal[3]];
                    v1.normal = [nx, ny, nz, v1.normal[3]];
                    v2.normal = [nx, ny, nz, v2.normal[3]];
                }
            }
            out.push(v0);
            out.push(v1);
            out.push(v2);
        }
    }
}

// One instance of a posed mesh for Gpu::horde_draw: the first three rows of its model matrix (a rotation, one uniform scale and a
// translation; the bottom row is (0, 0, 0, 1) and is not stored) and a colour the mesh's colours are multiplied by. This is the
// layout of the per-instance vertex binding that shaders/horde.vert reads (52 bytes, no padding).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HordeInstance {
    pub row0: [f32; 4],
    pub row1: [f32; 4],
    pub row2: [f32; 4],
    pub tint: [u8; 4], // r, g, b, a (the alpha is unused)
}

pub const INSTANCE_BYTES: usize = 52;

impl HordeInstance {
    // From a column-major matrix (fang::math::Mat4: element [column * 4 + row]).
    pub fn new(model: &Mat4, tint: Color) -> HordeInstance {
        let m = &model.m;
        HordeInstance {
            row0: [m[0], m[4], m[8], m[12]],
            row1: [m[1], m[5], m[9], m[13]],
            row2: [m[2], m[6], m[10], m[14]],
            tint: [tint.r, tint.g, tint.b, 255],
        }
    }
}

// Appends a flat ribbon from `a` to `b` that faces the camera at `eye` (a bullet's tracer): two triangles, once with each winding,
// so it shows from both sides. `normal` is the normal every vertex carries (pass the direction of the light to have it come out
// at full brightness).
pub fn push_ribbon(a: Vec3, b: Vec3, half_width: f32, eye: Vec3, normal: Vec3, color: Color, out: &mut Vec<Vertex>) {
    let axis = b - a;
    let mid = (a + b) * 0.5;
    let side = axis.cross(eye - mid).normalized() * half_width;
    if side.length_sq() <= 0.0 {
        return;
    }
    let p0 = a - side;
    let p1 = b - side;
    let p2 = b + side;
    let p3 = a + side;
    let v = |p: Vec3| Vertex::new(p, normal, color);
    out.push(v(p0));
    out.push(v(p1));
    out.push(v(p2));
    out.push(v(p0));
    out.push(v(p2));
    out.push(v(p3));
    out.push(v(p0));
    out.push(v(p2));
    out.push(v(p1));
    out.push(v(p0));
    out.push(v(p3));
    out.push(v(p2));
}

// One distant tree for Gpu::upload_trees / draw_trees: where it stands in its tile, how it is turned and shaped, its colour and size. This
// is the layout of the per-instance vertex binding that shaders/tree.vert reads (12 bytes, no padding): `pos` is read as four unorm16
// (x and z across 128 renderer units from the tile's corner, y in game units up to 65,535, and the turn and the shape packed as
// turn * 256 + shape, both bytes), `tint` as four unorm8 (the tree's colour, and its height in steps of 3 game units).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TreeInstance {
    pub pos: [u16; 4],
    pub tint: [u8; 4],
}

pub const TREE_INSTANCE_BYTES: usize = 12;

// One branching tree of a list (gpu/grove.rs): the layout of the per-instance vertex binding that shaders/grove.vert reads (40 bytes, no
// padding). A negative height is a felled tree, which is turned and leans; what the fields mean then is told in the shader.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct GroveInstance {
    pub foot: [f32; 4], // x, y, z in the renderer's space, and the height
    pub form: [f32; 4], // cos and sin of the turn, the spread (a factor on the shape's x and z), the share of the blades to keep
    pub leaf: [u8; 4],  // the crown's colour
    pub bark: [u8; 4],  // the trunk's
}

pub const GROVE_INSTANCE_BYTES: usize = 40;

// A soft ball of dust or smoke, or a tongue of flame, for Gpu::draw_puffs (gpu/puff.rs): the layout of the per-instance vertex binding that
// shaders/puff.vert reads (32 bytes, no padding). Made by Puff::cloud and Puff::flame only.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Puff {
    pub at: [f32; 3],
    pub wide: f32,      // a ball's radius; a flame: minus half its width
    pub own: [f32; 3],  // a ball: the ground's height it fades out towards, its seed (below 0: breath), its turn; a flame: its height, its seed, 0
    pub color: [u8; 4], // r, g, b, and how thick the ball is or how strong the flame burns
}

pub const PUFF_BYTES: usize = 32;

fn unorm(v: f32) -> u8 {
    (v.max(0.0).min(1.0) * 255.0 + 0.5) as u8
}

impl Puff {
    // A soft ball of dust or smoke at `at` (renderer units) with radius `wide`. `thick`: 0 to 1, how little one sees through its middle.
    // `seed`: its own pattern. `turn`: how far it has turned (radians). `ground`: it fades out towards this height, so that no edge shows
    // where it meets the ground.
    pub fn cloud(at: Vec3, wide: f32, color: Color, thick: f32, seed: f32, turn: f32, ground: f32) -> Puff {
        Puff { at: [at.x, at.y, at.z], wide: wide.max(0.0), own: [ground, seed.rem_euclid(997.0), turn], color: [color.r, color.g, color.b, unorm(thick)] }
    }

    // A wisp of breath in the cold: a small ball that is seen nearer to the eye than dust is (puff.vert knows it by its seed, below 0) and has no ground to fade
    // out towards.
    pub fn breath(at: Vec3, wide: f32, color: Color, thick: f32, seed: f32, turn: f32) -> Puff {
        Puff { at: [at.x, at.y, at.z], wide: wide.max(0.0), own: [at.y - 100.0, -1.0 - seed.rem_euclid(997.0), turn], color: [color.r, color.g, color.b, unorm(thick)] }
    }

    // A cloud/smoke puff with internal fire/ember under-glow (`ember`: 0 to 1, quantized into `own[1]` above 1024).
    pub fn hot_smoke(at: Vec3, wide: f32, color: Color, thick: f32, seed: f32, turn: f32, ground: f32, ember: f32) -> Puff {
        let h = (ember.max(0.0).min(1.0) * 63.0 + 0.5) as u32 as f32;
        Puff { at: [at.x, at.y, at.z], wide: wide.max(0.0), own: [ground, h * 1024.0 + seed.rem_euclid(997.0), turn], color: [color.r, color.g, color.b, unorm(thick)] }
    }

    // A tongue of flame that stands on `at`: half its width, its height, how strong it burns (0 to 1),
    // with horizontal renderer-space wind lean (`lean_x`, `lean_z` in -1..1).
    pub fn flame_wind(at: Vec3, wide: f32, high: f32, much: f32, seed: f32, lean_x: f32, lean_z: f32) -> Puff {
        let lx = unorm(lean_x.max(-1.0).min(1.0) * 0.5 + 0.5);
        let lz = unorm(lean_z.max(-1.0).min(1.0) * 0.5 + 0.5);
        Puff { at: [at.x, at.y, at.z], wide: -wide.max(0.001), own: [high, seed.rem_euclid(997.0), 0.0], color: [lx, lz, 255, unorm(much)] }
    }

    // A tongue of flame that stands on `at`: half its width, its height, how strong it burns (0 to 1).
    pub fn flame(at: Vec3, wide: f32, high: f32, much: f32, seed: f32) -> Puff {
        Puff::flame_wind(at, wide, high, much, seed, 0.0, 0.0)
    }

    // A soft camera-facing radial explosion flash (2 triangles, additive/glow blend like a flame).
    pub fn flash(at: Vec3, radius: f32, color: Color, strength: f32) -> Puff {
        let r = radius.max(0.001);
        Puff { at: [at.x, at.y, at.z], wide: -r, own: [r, 0.0, 1.0], color: [color.r, color.g, color.b, unorm(strength)] }
    }
}
