// planar - figures cut in flat planes, head to boots: a man and a woman, their hair and beards, and one zombie. Their shapes are data
// (planardata.rs, made by tools/planar-figures.sh). Cloth and hair have one normal for each face; from plane to plane of skin the light
// turns part of the way (SMOOTH), so that a face is cut and not cracked. The zombie is what Onslaught::set_planar puts in place of the
// near ones, and still takes its colours from its look bytes (people.vert).

use fang::anim::Skeleton;
use fang::math::Vec3;
use fang::skin::SoftMesh;

use crate::people::{self, Outfit};
use crate::planardata::*;
use crate::rigdata::BONE_NAMES;

type Points = &'static [[i16; 8]];
type Faces = &'static [[u16; 6]];

// The materials in the order of tools/planar/body.py's MATS: a colour, and the region that says what it is made of and, for a zombie, what
// it is painted with. An outfit changes some of the colours (colors).
const MATERIALS: [([u8; 3], u8); 19] = [
    ([196, 152, 124], people::R_SKIN),
    ([188, 144, 117], people::R_HAND),
    ([196, 152, 124], people::R_SKIN), // where stubble is
    ([164, 112, 95], people::R_LIP),
    ([192, 186, 174], people::R_EYE),
    ([84, 64, 48], people::R_IRIS),
    ([26, 22, 22], people::R_DARK),
    ([58, 42, 36], people::R_DARK), // the lid's edge
    ([74, 57, 47], people::R_HAIR),
    ([66, 74, 56], people::R_TOP),
    ([118, 120, 112], people::R_TOP), // the T-shirt
    ([70, 84, 102], people::R_THIGH),
    ([92, 68, 54], people::R_BOOT),
    ([56, 48, 42], people::R_SOLE),
    ([60, 48, 40], people::R_BELT), // laces
    ([34, 30, 30], people::R_DARK),
    ([58, 44, 36], people::R_HAIR), // brows
    ([70, 52, 42], people::R_HAIR), // a beard
    ([138, 106, 86], people::R_SKIN), // shaved hair
];
const SKIN: usize = 0;
const HAND: usize = 1;
const STUBBLE: usize = 2;
const LIP: usize = 3;
const HAIR: usize = 8;
const TEE: usize = 10;
const TROUSERS: usize = 11;
const BROW: usize = 16;
const WHISKER: usize = 17;
const SHAVED: usize = 18;

// people.rs's skins and in its order, less orange: these faces are lit as skin is, not as a toy's.
const SKINS: [[u8; 3]; people::SKIN_COUNT as usize] = [[196, 152, 124], [208, 170, 146], [172, 126, 96], [142, 99, 72], [98, 68, 50]];

const SMOOTH: f32 = 0.6; // how much of a corner's normal is the skin's round it
const FOLD: f32 = 0.35; // planes that turn away more than this (a cosine) keep their edge
const LIFT: f32 = 0.35; // how much the planes of a face that lean down are turned up to the light: in the shade they would look like a beard

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let c = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).max(0.0).min(255.0) as u8;
    [c(0), c(1), c(2)]
}

// A dye that has been washed and worn: nearer to grey.
fn worn(c: [u8; 3], t: f32) -> [u8; 3] {
    let grey = ((c[0] as u32 * 30 + c[1] as u32 * 59 + c[2] as u32 * 11) / 100) as u8;
    mix(c, [grey, grey, grey], t)
}

fn colors(o: &Outfit) -> [[u8; 3]; 19] {
    let mut c = [[0u8; 3]; 19];
    for i in 0..MATERIALS.len() {
        c[i] = MATERIALS[i].0;
    }
    let pal = o.palette();
    let skin = SKINS[o.skin as usize];
    let hair = worn(pal[people::R_HAIR as usize], 0.3);
    c[SKIN] = skin;
    c[HAND] = mix(skin, [0, 0, 0], 0.05);
    c[STUBBLE] = if o.beard == people::BEARD_NONE || o.beard == people::BEARD_MOUSTACHE { skin } else { mix(skin, hair, 0.5) };
    c[LIP] = mix(skin, [142, 66, 62], 0.42);
    c[HAIR] = hair;
    c[BROW] = mix(hair, [0, 0, 0], 0.22);
    c[WHISKER] = mix(hair, [0, 0, 0], 0.08);
    c[SHAVED] = mix(skin, hair, 0.45);
    c[TEE] = mix(worn(pal[people::R_TOP as usize], 0.45), [150, 146, 136], 0.12);
    c[TROUSERS] = mix(worn(pal[people::R_THIGH as usize], 0.55), [120, 116, 108], 0.1);
    c
}

// Puts a part's faces into `m`; without `dye` they are the crowd's.
fn build(m: &mut SoftMesh, skel: &Skeleton, k: f32, points: Points, faces: Faces, dye: Option<&[[u8; 3]; 19]>) {
    let head = BONE_NAMES.iter().position(|n| *n == "Head").unwrap_or(0);
    let corners = |f: &[u16; 6]| if f[3] == f[0] { 3 } else { 4 };
    let place = |i: u16| {
        let p = &points[i as usize];
        Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) * (0.01 * k)
    };
    // of a quad the diagonals, so that one that is not quite flat has the normal between its halves; as long as the face is large
    let across = |f: &[u16; 6]| {
        if corners(f) == 3 { (place(f[1]) - place(f[0])).cross(place(f[2]) - place(f[0])) } else { (place(f[2]) - place(f[0])).cross(place(f[3]) - place(f[1])) }
    };
    let soft = |f: &[u16; 6]| dye.is_some() && f[4] as usize <= LIP;
    // the planes of skin round every point
    let mut round: Vec<Vec<Vec3>> = Vec::new();
    for _ in 0..points.len() {
        round.push(Vec::new());
    }
    for f in faces.iter() {
        if soft(f) {
            for i in 0..corners(f) {
                round[f[i] as usize].push(across(f));
            }
        }
    }
    for f in faces.iter() {
        let n = corners(f);
        let flat = across(f).normalized();
        let what = (f[4] as usize).min(MATERIALS.len() - 1);
        let region = MATERIALS[what].1;
        let mut ids = [0u32; 4];
        for i in 0..n {
            let p = &points[f[i] as usize];
            let color = match dye {
                None => [region, p[6] as u8, p[7] as u8, 0],
                Some(c) => {
                    let c = |j: usize| ((c[what][j] as u32 * f[5] as u32) / 100).min(255) as u8;
                    [c(0), c(1), c(2), 255]
                }
            };
            let mut normal = flat;
            if soft(f) {
                let mut sum = Vec3::ZERO;
                for a in round[f[i] as usize].iter() {
                    if a.normalized().dot(flat) > FOLD {
                        sum = sum + *a;
                    }
                }
                normal = flat * (1.0 - SMOOTH) + sum.normalized() * SMOOTH;
                if p[3] as usize == head && normal.y < 0.5 {
                    normal.y += LIFT * (0.5 - normal.y);
                }
                normal = normal.normalized();
            }
            ids[i] = m.add_vertex(skel, p[3] as usize, p[4] as usize, p[5] as f32 / 255.0, place(f[i]), normal, color, people::material(region));
        }
        for t in 2..n {
            m.indices.push(ids[0]);
            m.indices.push(ids[t - 1]);
            m.indices.push(ids[t]);
        }
    }
}

fn hair(woman: bool, cut: u8) -> Option<(Points, Faces)> {
    match (woman, cut) {
        (false, people::HAIR_SHORT) => Some((&MAN_HAIR_SHORT_POINTS, &MAN_HAIR_SHORT_FACES)),
        (false, people::HAIR_LONG) => Some((&MAN_HAIR_LONG_POINTS, &MAN_HAIR_LONG_FACES)),
        (false, people::HAIR_BUN) => Some((&MAN_HAIR_BUN_POINTS, &MAN_HAIR_BUN_FACES)),
        (false, people::HAIR_CREST) => Some((&MAN_HAIR_CREST_POINTS, &MAN_HAIR_CREST_FACES)),
        (true, people::HAIR_SHORT) => Some((&WOMAN_HAIR_SHORT_POINTS, &WOMAN_HAIR_SHORT_FACES)),
        (true, people::HAIR_LONG) => Some((&WOMAN_HAIR_LONG_POINTS, &WOMAN_HAIR_LONG_FACES)),
        (true, people::HAIR_BUN) => Some((&WOMAN_HAIR_BUN_POINTS, &WOMAN_HAIR_BUN_FACES)),
        (true, people::HAIR_CREST) => Some((&WOMAN_HAIR_CREST_POINTS, &WOMAN_HAIR_CREST_FACES)),
        _ => None,
    }
}

fn beard(woman: bool, kind: u8) -> Option<(Points, Faces)> {
    match (woman, kind) {
        (false, people::BEARD_MOUSTACHE) => Some((&MAN_BEARD_MOUSTACHE_POINTS, &MAN_BEARD_MOUSTACHE_FACES)),
        (false, people::BEARD_SHORT) => Some((&MAN_BEARD_SHORT_POINTS, &MAN_BEARD_SHORT_FACES)),
        (false, people::BEARD_FULL) => Some((&MAN_BEARD_FULL_POINTS, &MAN_BEARD_FULL_FACES)),
        (true, people::BEARD_MOUSTACHE) => Some((&WOMAN_BEARD_MOUSTACHE_POINTS, &WOMAN_BEARD_MOUSTACHE_FACES)),
        (true, people::BEARD_SHORT) => Some((&WOMAN_BEARD_SHORT_POINTS, &WOMAN_BEARD_SHORT_FACES)),
        (true, people::BEARD_FULL) => Some((&WOMAN_BEARD_FULL_POINTS, &WOMAN_BEARD_FULL_FACES)),
        _ => None,
    }
}

// The man or the woman of a clamped outfit.
pub fn survivor(skel: &Skeleton, k: f32, o: &Outfit) -> SoftMesh {
    let dye = colors(o);
    let woman = o.body == people::BODY_WOMAN;
    let mut m = SoftMesh::new();
    if woman {
        build(&mut m, skel, k, &WOMAN_POINTS, &WOMAN_FACES, Some(&dye));
    } else {
        build(&mut m, skel, k, &MAN_POINTS, &MAN_FACES, Some(&dye));
    }
    if let Some((p, f)) = hair(woman, o.hair) {
        build(&mut m, skel, k, p, f, Some(&dye));
    }
    if let Some((p, f)) = beard(woman, o.beard) {
        build(&mut m, skel, k, p, f, Some(&dye));
    }
    m
}

pub fn zombie(skel: &Skeleton, k: f32) -> SoftMesh {
    let mut m = SoftMesh::new();
    build(&mut m, skel, k, &ZOMBIE_POINTS, &ZOMBIE_FACES, None);
    m
}
