// planar - the planar test pair: one survivor and one zombie cut in flat planes, head to boots, to judge that look in the game before
// everything else is redone in it. Their shapes are data (planardata.rs, made by tools/planar-figures.sh); every face has one normal.
// The survivor is the face "Test" and wears its own clothes whatever the outfit says; the zombie is what Onslaught::set_planar
// puts in place of the near ones. The zombie's clothes and skin still take their colours from its look bytes (people.vert).

use fang::anim::Skeleton;
use fang::math::Vec3;
use fang::skin::SoftMesh;

use crate::people;
use crate::planardata::{SURVIVOR_FACES, SURVIVOR_POINTS, ZOMBIE_FACES, ZOMBIE_POINTS};

// The materials in the order of tools/planar/body.py's MATS: the survivor's colour, and the region that says what it is made of and,
// for a zombie, what it is painted with.
const MATERIALS: [([u8; 3], u8); 18] = [
    ([192, 148, 120], people::R_SKIN),
    ([184, 140, 112], people::R_HAND),
    ([146, 112, 92], people::R_SKIN), // stubble
    ([164, 112, 95], people::R_LIP),
    ([192, 186, 174], people::R_EYE),
    ([84, 64, 48], people::R_IRIS),
    ([26, 22, 22], people::R_DARK),
    ([58, 42, 36], people::R_DARK), // the lid's edge
    ([74, 57, 47], people::R_HAIR),
    ([66, 74, 56], people::R_TOP),
    ([62, 69, 53], people::R_SEAM),
    ([52, 50, 44], people::R_SEAM), // the lining
    ([142, 138, 132], people::R_SHIRT),
    ([70, 84, 102], people::R_THIGH),
    ([92, 68, 54], people::R_BOOT),
    ([56, 48, 42], people::R_SOLE),
    ([60, 48, 40], people::R_BELT), // laces
    ([34, 30, 30], people::R_DARK),
];

fn build(skel: &Skeleton, k: f32, points: &[[i16; 8]], faces: &[[u16; 6]], crowd: bool) -> SoftMesh {
    let mut m = SoftMesh::new();
    for f in faces.iter() {
        let n = if f[3] == f[0] { 3 } else { 4 };
        let at = |i: usize| {
            let p = &points[f[i] as usize];
            Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) * (0.01 * k)
        };
        // of a quad the diagonals, so that one that is not quite flat has the normal between its halves
        let normal = if n == 3 { (at(1) - at(0)).cross(at(2) - at(0)) } else { (at(2) - at(0)).cross(at(3) - at(1)) };
        let normal = normal.normalized();
        let (rgb, region) = MATERIALS[(f[4] as usize).min(MATERIALS.len() - 1)];
        let mut ids = [0u32; 4];
        for i in 0..n {
            let p = &points[f[i] as usize];
            let color = if crowd {
                [region, p[6] as u8, p[7] as u8, 0]
            } else {
                let c = |j: usize| ((rgb[j] as u32 * f[5] as u32) / 100).min(255) as u8;
                [c(0), c(1), c(2), 255]
            };
            ids[i] = m.add_vertex(skel, p[3] as usize, p[4] as usize, p[5] as f32 / 255.0, at(i), normal, color, people::material(region));
        }
        for t in 2..n {
            m.indices.push(ids[0]);
            m.indices.push(ids[t - 1]);
            m.indices.push(ids[t]);
        }
    }
    m
}

pub fn survivor(skel: &Skeleton, k: f32) -> SoftMesh {
    build(skel, k, &SURVIVOR_POINTS, &SURVIVOR_FACES, false)
}

pub fn zombie(skel: &Skeleton, k: f32) -> SoftMesh {
    build(skel, k, &ZOMBIE_POINTS, &ZOMBIE_FACES, true)
}
