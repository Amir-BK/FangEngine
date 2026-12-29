use fang::skin::SkinMesh;
use fangvk::mesh::Vertex;
use worldlib::mats::MAT_CARGLASS;

// world.vert unpacks the rest position (6/5/5 bits) and the face colour
// (RGB565) so the weathering stays fixed to each moving part. The panes keep what they are: the look draws them as it does a car's.
pub fn surfaces(mesh: &SkinMesh, verts: &mut [Vertex]) {
    if mesh.indices.len() != verts.len() {
        return;
    }
    let q = |v: f32, limit: f32| (v + 0.5).max(0.0).min(limit) as u32;
    for t in 0..mesh.colors.len() {
        if mesh.mats[t] == MAT_CARGLASS {
            continue;
        }
        let c = mesh.colors[t];
        let rgb = ((c.r as u32 >> 3) << 11) | ((c.g as u32 >> 2) << 5) | (c.b as u32 >> 3);
        for j in 0..3 {
            let k = 3 * t + j;
            let p = mesh.positions[mesh.indices[k] as usize];
            let xyz = q(p.x / 0.30 + 32.0, 63.0)
                | (q(p.y / 0.20 + 16.0, 31.0) << 6)
                | (q(p.z / 0.50 + 16.0, 31.0) << 11);
            verts[k].color = [xyz as u8, (xyz >> 8) as u8, rgb as u8, (rgb >> 8) as u8];
            verts[k].normal[3] = 89;
        }
    }
}
