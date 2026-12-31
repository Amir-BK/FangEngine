// planar - figures cut in flat planes, head to boots: a man and a woman, their hair and beards, what they wear and carry, and the dead.
// Their shapes are data (planardata.rs, made by tools/planar-figures.sh); an outfit says which of them make a figure (survivor). Cloth and hair have one normal for each face; from plane to plane of skin the light
// turns part of the way (SMOOTH), so that a face is cut and not cracked. The dead are finished figures, each near and far, all flat, and
// take their colours from their look bytes (people.vert).

use fang::anim::Skeleton;
use fang::math::Vec3;
use fang::skin::SoftMesh;

use survival::item::{self, ItemId};

use crate::people::{self, Mien, Outfit};
use crate::planardata::*;
use crate::rigdata::BONE_NAMES;

type Points = &'static [[i16; 8]];
type Faces = &'static [[u16; 6]];
type Part = (Points, Faces);

const KINDS: usize = 41;

// The materials in the order of tools/planar/body.py's MATS: a colour, and the region that says what it is made of and, for a zombie, what
// it is painted with. An outfit changes some of the colours (colors).
const MATERIALS: [([u8; 3], u8); KINDS] = [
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
    ([168, 164, 152], people::R_SHIRT), // an undershirt
    ([52, 58, 45], people::R_COLLAR), // collar, cuffs and hem of a top
    ([104, 90, 66], people::R_VEST),
    ([74, 63, 47], people::R_VEST_TRIM),
    ([92, 96, 72], people::R_PACK_MAIN),
    ([70, 58, 42], people::R_PACK_ACCENT),
    ([58, 50, 42], people::R_PACK_STRAP),
    ([120, 108, 84], people::R_PACK_ROLL),
    ([120, 112, 96], people::R_METAL),
    ([74, 80, 62], people::R_CAP),
    ([52, 54, 48], people::R_HAT_TRIM),
    ([120, 116, 106], people::R_SHIRT), // socks
    // Zombie modular part-masking slots (people.vert: slot = raw_reg / 40, base = raw_reg % 40)
    ([112, 78, 66], people::R_CAP + 40),          // 31 opt_hat (slot 1, bit 2)
    ([78, 56, 48], people::R_HAT_TRIM + 40),      // 32 opt_hattrim (slot 1, bit 2)
    ([96, 98, 74], people::R_PACK_MAIN + 80),     // 33 opt_pack (slot 2, bit 3)
    ([60, 52, 44], people::R_PACK_STRAP + 80),    // 34 opt_strap (slot 2, bit 3)
    ([112, 100, 74], people::R_VEST + 120),       // 35 opt_vest (slot 3, bit 4)
    ([78, 66, 50], people::R_VEST_TRIM + 120),    // 36 opt_vesttrim (slot 3, bit 4)
    ([74, 78, 68], people::R_HAT_TRIM + 160),     // 37 opt_face (slot 4, bit 5)
    ([32, 34, 38], people::R_DARK + 160),         // 38 opt_glass (slot 4, bit 5)
    ([78, 62, 48], people::R_HAIR + 200),         // 39 opt_hair (slot 5, bit 6)
    ([142, 136, 120], people::R_METAL + 120),     // 40 opt_metal (slot 3, bit 4)
];
const SKIN: usize = 0;
const HAND: usize = 1;
const STUBBLE: usize = 2;
const LIP: usize = 3;
const IRIS: usize = 5;
const HAIR: usize = 8;
const TOP: usize = 9; // a jacket or a hoodie
const TEE: usize = 10;
const TROUSERS: usize = 11;
const BROW: usize = 16;
const WHISKER: usize = 17;
const SHAVED: usize = 18;
const UNDER: usize = 19;
const TRIM: usize = 20;
const VEST: usize = 21;
const PACK: usize = 23;
const HAT: usize = 28;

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

fn colors(o: &Outfit) -> [[u8; 3]; KINDS] {
    let mut c = [[0u8; 3]; KINDS];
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
    c[IRIS] = pal[people::R_IRIS as usize];
    c[HAIR] = hair;
    c[BROW] = mix(hair, [0, 0, 0], 0.22);
    c[WHISKER] = mix(hair, [0, 0, 0], 0.08);
    c[SHAVED] = mix(skin, hair, 0.45);
    // dyes that have been washed and worn, and all of them a little dusty
    let cloth = |region: u8, wear: f32| mix(worn(pal[region as usize], wear), [146, 141, 130], 0.12);
    c[TOP] = cloth(people::R_TOP, 0.5);
    c[TRIM] = mix(c[TOP], [0, 0, 0], 0.24);
    c[TEE] = if o.top == people::TOP_VEST { cloth(people::R_SHIRT, 0.3) } else { cloth(people::R_TOP, 0.45) };
    c[UNDER] = mix(cloth(people::R_SHIRT, 0.3), [0, 0, 0], 0.12);
    c[TROUSERS] = cloth(people::R_THIGH, 0.55);
    c[VEST] = cloth(people::R_VEST, 0.2);
    c[VEST + 1] = cloth(people::R_VEST_TRIM, 0.2);
    for i in 0..4 {
        c[PACK + i] = cloth(people::R_PACK_MAIN + i as u8, 0.4); // main, accent, strap, roll
    }
    c[HAT] = cloth(people::R_CAP, 0.45);
    c[HAT + 1] = cloth(people::R_HAT_TRIM, 0.4);
    c
}

// Puts a part's faces into `m`; without `dye` they are the crowd's.
fn build(m: &mut SoftMesh, skel: &Skeleton, k: f32, points: &[[i16; 8]], faces: Faces, dye: Option<&[[u8; 3]; KINDS]>) {
    let head = BONE_NAMES.iter().position(|n| *n == "Head").unwrap_or(0);
    let spine2 = BONE_NAMES.iter().position(|n| *n == "Spine2").unwrap_or(0);
    let max_bone = skel.len().saturating_sub(1);
    let safe_bone = |b: i16| -> usize {
        let bi = b as usize;
        if bi <= max_bone {
            bi
        } else if bi == 34 {
            spine2
        } else {
            head
        }
    };
    let corners = |f: &[u16; 6]| if f[3] == f[0] { 3 } else { 4 };
    let place = |i: u16| {
        let p = &points[i as usize];
        Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) * (0.01 * k)
    };
    // of a quad the diagonals, so that one that is not quite flat has the normal between its halves; as long as the face is large
    let across = |f: &[u16; 6]| {
        if corners(f) == 3 { (place(f[1]) - place(f[0])).cross(place(f[2]) - place(f[0])) } else { (place(f[2]) - place(f[0])).cross(place(f[3]) - place(f[1])) }
    };
    let soft = |f: &[u16; 6]| (f[4] as usize) <= LIP;
    let sm = if dye.is_some() { SMOOTH } else { 0.48 };
    let lift = if dye.is_some() { LIFT } else { 0.18 };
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
    let mut first = vec![u32::MAX; points.len()]; // the first corner made at each point
    for f in faces.iter() {
        let n = corners(f);
        let flat = across(f).normalized();
        let what = (f[4] as usize).min(MATERIALS.len() - 1);
        let region = MATERIALS[what].1;
        let mut ids = [0u32; 4];
        for i in 0..n {
            let p = &points[f[i] as usize];
            let color = match dye {
                None => [region, p[6] as u8, p[7] as u8, f[5].min(255) as u8],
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
                normal = flat * (1.0 - sm) + sum.normalized() * sm;
                if p[3] as usize == head && normal.y < 0.5 {
                    normal.y += lift * (0.5 - normal.y);
                }
                normal = normal.normalized();
            }
            let b0 = safe_bone(p[3]);
            let b1 = safe_bone(p[4]);
            let w1 = if b0 == b1 { 0.0 } else { p[5] as f32 / 255.0 };
            ids[i] = m.add_vertex(skel, b0, b1, w1, place(f[i]), normal, color, people::material(region));
            let at = f[i] as usize;
            if first[at] == u32::MAX {
                first[at] = ids[i];
            }
            m.share(ids[i], first[at]);
        }
        for t in 2..n {
            m.indices.push(ids[0]);
            m.indices.push(ids[t - 1]);
            m.indices.push(ids[t]);
        }
    }
}

fn either(woman: bool, his: Part, hers: Part) -> Part {
    if woman { hers } else { his }
}

// With a hat on, only what shows under it.
fn hair(woman: bool, cut: u8, hat: bool) -> Option<Part> {
    match (cut, hat) {
        (people::HAIR_SHORT, false) => Some(either(woman, (&MAN_HAIR_SHORT_POINTS, &MAN_HAIR_SHORT_FACES), (&WOMAN_HAIR_SHORT_POINTS, &WOMAN_HAIR_SHORT_FACES))),
        (people::HAIR_LONG, false) => Some(either(woman, (&MAN_HAIR_LONG_POINTS, &MAN_HAIR_LONG_FACES), (&WOMAN_HAIR_LONG_POINTS, &WOMAN_HAIR_LONG_FACES))),
        (people::HAIR_BUN, false) => Some(either(woman, (&MAN_HAIR_BUN_POINTS, &MAN_HAIR_BUN_FACES), (&WOMAN_HAIR_BUN_POINTS, &WOMAN_HAIR_BUN_FACES))),
        (people::HAIR_CREST, false) => Some(either(woman, (&MAN_HAIR_CREST_POINTS, &MAN_HAIR_CREST_FACES), (&WOMAN_HAIR_CREST_POINTS, &WOMAN_HAIR_CREST_FACES))),
        (people::HAIR_PONYTAIL, false) => Some(either(woman, (&MAN_HAIR_PONYTAIL_POINTS, &MAN_HAIR_PONYTAIL_FACES), (&WOMAN_HAIR_PONYTAIL_POINTS, &WOMAN_HAIR_PONYTAIL_FACES))),
        (people::HAIR_BOB, false) => Some(either(woman, (&MAN_HAIR_BOB_POINTS, &MAN_HAIR_BOB_FACES), (&WOMAN_HAIR_BOB_POINTS, &WOMAN_HAIR_BOB_FACES))),
        (people::HAIR_SHORT, true) => Some(either(woman, (&MAN_TUCKED_SHORT_POINTS, &MAN_TUCKED_SHORT_FACES), (&WOMAN_TUCKED_SHORT_POINTS, &WOMAN_TUCKED_SHORT_FACES))),
        (people::HAIR_LONG, true) => Some(either(woman, (&MAN_TUCKED_LONG_POINTS, &MAN_TUCKED_LONG_FACES), (&WOMAN_TUCKED_LONG_POINTS, &WOMAN_TUCKED_LONG_FACES))),
        (people::HAIR_BUN, true) => Some(either(woman, (&MAN_TUCKED_BUN_POINTS, &MAN_TUCKED_BUN_FACES), (&WOMAN_TUCKED_BUN_POINTS, &WOMAN_TUCKED_BUN_FACES))),
        (people::HAIR_CREST, true) => Some(either(woman, (&MAN_TUCKED_CREST_POINTS, &MAN_TUCKED_CREST_FACES), (&WOMAN_TUCKED_CREST_POINTS, &WOMAN_TUCKED_CREST_FACES))),
        (people::HAIR_PONYTAIL, true) => Some(either(woman, (&MAN_TUCKED_PONYTAIL_POINTS, &MAN_TUCKED_PONYTAIL_FACES), (&WOMAN_TUCKED_PONYTAIL_POINTS, &WOMAN_TUCKED_PONYTAIL_FACES))),
        (people::HAIR_BOB, true) => Some(either(woman, (&MAN_TUCKED_BOB_POINTS, &MAN_TUCKED_BOB_FACES), (&WOMAN_TUCKED_BOB_POINTS, &WOMAN_TUCKED_BOB_FACES))),
        _ => None,
    }
}

fn beard(woman: bool, kind: u8) -> Option<Part> {
    match kind {
        people::BEARD_MOUSTACHE => Some(either(woman, (&MAN_BEARD_MOUSTACHE_POINTS, &MAN_BEARD_MOUSTACHE_FACES), (&WOMAN_BEARD_MOUSTACHE_POINTS, &WOMAN_BEARD_MOUSTACHE_FACES))),
        people::BEARD_SHORT => Some(either(woman, (&MAN_BEARD_SHORT_POINTS, &MAN_BEARD_SHORT_FACES), (&WOMAN_BEARD_SHORT_POINTS, &WOMAN_BEARD_SHORT_FACES))),
        people::BEARD_FULL => Some(either(woman, (&MAN_BEARD_FULL_POINTS, &MAN_BEARD_FULL_FACES), (&WOMAN_BEARD_FULL_POINTS, &WOMAN_BEARD_FULL_FACES))),
        _ => None,
    }
}

fn hat(woman: bool, kind: u8) -> Option<Part> {
    match kind {
        people::HAT_CAP => Some(either(woman, (&MAN_CAP_POINTS, &MAN_CAP_FACES), (&WOMAN_CAP_POINTS, &WOMAN_CAP_FACES))),
        people::HAT_BEANIE => Some(either(woman, (&MAN_BEANIE_POINTS, &MAN_BEANIE_FACES), (&WOMAN_BEANIE_POINTS, &WOMAN_BEANIE_FACES))),
        people::HAT_BOONIE => Some(either(woman, (&MAN_BOONIE_POINTS, &MAN_BOONIE_FACES), (&WOMAN_BOONIE_POINTS, &WOMAN_BOONIE_FACES))),
        people::HAT_HELMET => Some(either(woman, (&MAN_HELMET_POINTS, &MAN_HELMET_FACES), (&WOMAN_HELMET_POINTS, &WOMAN_HELMET_FACES))),
        people::HAT_BANDANA => Some(either(woman, (&MAN_BANDANA_POINTS, &MAN_BANDANA_FACES), (&WOMAN_BANDANA_POINTS, &WOMAN_BANDANA_FACES))),
        people::HAT_SUNGLASSES => Some(either(woman, (&MAN_SUNGLASSES_POINTS, &MAN_SUNGLASSES_FACES), (&WOMAN_SUNGLASSES_POINTS, &WOMAN_SUNGLASSES_FACES))),
        _ => None,
    }
}

fn top(woman: bool, kind: u8) -> Part {
    match kind {
        people::TOP_JACKET => either(woman, (&MAN_JACKET_POINTS, &MAN_JACKET_FACES), (&WOMAN_JACKET_POINTS, &WOMAN_JACKET_FACES)),
        people::TOP_HOODIE => either(woman, (&MAN_HOODIE_POINTS, &MAN_HOODIE_FACES), (&WOMAN_HOODIE_POINTS, &WOMAN_HOODIE_FACES)),
        people::TOP_FLANNEL => either(woman, (&MAN_FLANNEL_POINTS, &MAN_FLANNEL_FACES), (&WOMAN_FLANNEL_POINTS, &WOMAN_FLANNEL_FACES)),
        people::TOP_COAT => either(woman, (&MAN_COAT_POINTS, &MAN_COAT_FACES), (&WOMAN_COAT_POINTS, &WOMAN_COAT_FACES)),
        people::TOP_NONE => either(woman, (&MAN_BARE_POINTS, &MAN_BARE_FACES), (&WOMAN_BARE_POINTS, &WOMAN_BARE_FACES)),
        _ => either(woman, (&MAN_TEE_POINTS, &MAN_TEE_FACES), (&WOMAN_TEE_POINTS, &WOMAN_TEE_FACES)),
    }
}

// The straps of a pack lie on what is worn under them.
fn straps(woman: bool, o: &Outfit) -> Part {
    if vested(o) {
        either(woman, (&MAN_STRAPS_VEST_POINTS, &MAN_STRAPS_VEST_FACES), (&WOMAN_STRAPS_VEST_POINTS, &WOMAN_STRAPS_VEST_FACES))
    } else if o.top == people::TOP_JACKET || o.top == people::TOP_HOODIE || o.top == people::TOP_FLANNEL || o.top == people::TOP_COAT {
        either(woman, (&MAN_STRAPS_JACKET_POINTS, &MAN_STRAPS_JACKET_FACES), (&WOMAN_STRAPS_JACKET_POINTS, &WOMAN_STRAPS_JACKET_FACES))
    } else {
        either(woman, (&MAN_STRAPS_SHIRT_POINTS, &MAN_STRAPS_SHIRT_FACES), (&WOMAN_STRAPS_SHIRT_POINTS, &WOMAN_STRAPS_SHIRT_FACES))
    }
}

fn pack(kind: u8) -> Option<Part> {
    match kind {
        people::PACK_DAYPACK => Some((&PACK_DAYPACK_POINTS, &PACK_DAYPACK_FACES)),
        people::PACK_FIELD => Some((&PACK_FIELD_POINTS, &PACK_FIELD_FACES)),
        people::PACK_HIKING => Some((&PACK_HIKING_POINTS, &PACK_HIKING_FACES)),
        people::PACK_TACTICAL => Some((&PACK_TACTICAL_POINTS, &PACK_TACTICAL_FACES)),
        _ => None,
    }
}

fn vested(o: &Outfit) -> bool {
    o.top == people::TOP_VEST || o.vest != people::VEST_NONE
}

const PUPIL: usize = 6;
const MOUTH_REACH: f32 = 2.4; // cm: how far round a corner of the mouth a smile moves the skin

// The points of a head with a smile and a look to the side (Mien): the same faces, some corners moved. In centimetres, x to the figure's left.
fn expression(points: Points, faces: Faces, head: usize, mien: &Mien) -> Vec<[i16; 8]> {
    let smile = mien.smile as f32 / people::SMILES as f32;
    let eyes = mien.eyes as f32 / people::EYES as f32;
    let mut lips = vec![false; points.len()];
    let mut brows = vec![false; points.len()];
    let mut iris = vec![false; points.len()];
    for f in faces.iter() {
        for i in 0..4 {
            let at = f[i] as usize;
            match f[4] as usize {
                LIP => lips[at] = true,
                BROW => brows[at] = true,
                IRIS | PUPIL => iris[at] = points[at][3] as usize == head && points[at][2] > 0,
                _ => {}
            }
        }
    }
    let cm = |i: usize, j: usize| points[i][j] as f32;
    // the corners of the mouth: the outermost points of the lips
    let mut corner = [[0.0f32; 3]; 2];
    for i in 0..points.len() {
        if lips[i] {
            let side = if cm(i, 0) > 0.0 { 0 } else { 1 };
            if cm(i, 0).abs() > corner[side][0].abs() {
                corner[side] = [cm(i, 0), cm(i, 1), cm(i, 2)];
            }
        }
    }
    // the eyes' middles, and which points are of the iris or lie on one
    let mut eye = [[0.0f32; 3]; 2];
    let mut count = [0.0f32; 2];
    for i in 0..points.len() {
        if iris[i] && cm(i, 0).abs() < 600.0 {
            let side = if cm(i, 0) > 0.0 { 0 } else { 1 };
            for j in 0..3 {
                eye[side][j] += cm(i, j);
            }
            count[side] += 1.0;
        }
    }
    for side in 0..2 {
        for j in 0..3 {
            eye[side][j] /= count[side].max(1.0);
        }
    }
    let mut out: Vec<[i16; 8]> = points.to_vec();
    for i in 0..points.len() {
        if points[i][3] as usize != head {
            continue;
        }
        let (x, y, z) = (cm(i, 0), cm(i, 1), cm(i, 2));
        let (mut dx, mut dy, mut dz) = (0.0f32, 0.0f32, 0.0f32);
        let side = if x > 0.0 { 0 } else { 1 };
        // the mouth, one corner more than the other: a knowing one
        for (s, c) in corner.iter().enumerate() {
            let d = ((x - c[0]) * (x - c[0]) + (y - c[1]) * (y - c[1]) + (z - c[2]) * (z - c[2])).sqrt() / 100.0;
            let w = (1.0 - d / MOUTH_REACH).max(0.0) * smile * if s == 0 { 1.0 } else { 0.7 };
            dy += w * 170.0;
            dx += w * if s == 0 { 70.0 } else { -70.0 };
            dz -= w * 30.0;
        }
        if brows[i] {
            dy += smile * if x.abs() < 200.0 { -15.0 } else if side == 0 { 45.0 } else { 10.0 };
        }
        // the lower lids, pushed up by the cheeks
        let e = eye[side];
        if !iris[i] && !brows[i] && y < e[1] - 20.0 && y > e[1] - 130.0 && (x - e[0]).abs() < 170.0 && z > e[2] - 150.0 {
            dy += smile * 28.0;
        }
        for j in 0..points.len() {
            if iris[j] && (cm(j, 0) - x).abs() < 3.0 && (cm(j, 1) - y).abs() < 3.0 && (cm(j, 2) - z).abs() < 25.0 {
                dx += eyes * 55.0;
                dz += 12.0 * eyes.abs();
                break;
            }
        }
        out[i][0] = (x + dx) as i16;
        out[i][1] = (y + dy) as i16;
        out[i][2] = (z + dz) as i16;
    }
    out
}

// The man or the woman of a clamped outfit.
pub fn survivor(skel: &Skeleton, k: f32, o: &Outfit, mien: &Mien) -> SoftMesh {
    let mut dye = colors(o);
    if let Some(c) = mien.tint {
        dye[TOP] = c;
        dye[TEE] = c;
        dye[TRIM] = mix(c, [0, 0, 0], 0.16);
    }
    let woman = o.body == people::BODY_WOMAN;
    let mut parts: Vec<Part> = Vec::new();
    parts.push(either(woman, (&MAN_POINTS, &MAN_FACES), (&WOMAN_POINTS, &WOMAN_FACES)));
    parts.push(top(woman, o.top));
    if vested(o) {
        parts.push(either(woman, (&MAN_VEST_POINTS, &MAN_VEST_FACES), (&WOMAN_VEST_POINTS, &WOMAN_VEST_FACES)));
    }
    if o.pants == people::PANTS_NONE {
        parts.push(either(woman, (&MAN_SHORTS_POINTS, &MAN_SHORTS_FACES), (&WOMAN_SHORTS_POINTS, &WOMAN_SHORTS_FACES)));
    } else {
        parts.push(either(woman, (&MAN_JEANS_POINTS, &MAN_JEANS_FACES), (&WOMAN_JEANS_POINTS, &WOMAN_JEANS_FACES)));
    }
    if o.pants == people::PANTS_CARGO {
        parts.push(either(woman, (&MAN_CARGO_POINTS, &MAN_CARGO_FACES), (&WOMAN_CARGO_POINTS, &WOMAN_CARGO_FACES)));
    }
    if let Some(p) = pack(o.pack) {
        parts.push(p);
        parts.push(straps(woman, o));
        if o.pack == people::PACK_HIKING {
            parts.push(either(woman, (&MAN_BELT_POINTS, &MAN_BELT_FACES), (&WOMAN_BELT_POINTS, &WOMAN_BELT_FACES)));
        }
    }
    let tucked_hat = o.hat != people::HAT_NONE && o.hat != people::HAT_BANDANA && o.hat != people::HAT_SUNGLASSES;
    for p in [hair(woman, o.hair, tucked_hat), beard(woman, o.beard), hat(woman, o.hat)] {
        if let Some(p) = p {
            parts.push(p);
        }
    }
    let mut m = SoftMesh::new();
    let head = BONE_NAMES.iter().position(|n| *n == "Head").unwrap_or(0);
    for (i, (points, faces)) in parts.iter().enumerate() {
        // (the first part is the body, with the face)
        if i == 0 && (mien.smile != 0 || mien.eyes != 0) {
            let moved = expression(points, faces, head, mien);
            build(&mut m, skel, k, &moved, faces, Some(&dye));
        } else {
            build(&mut m, skel, k, points, faces, Some(&dye));
        }
    }
    m
}

// ---- the dead: finished figures (tools/planar/dead.py), near and far. Their vertices hold no colour but what people.vert paints from the look bytes.
const DEAD: [[Part; 2]; 12] = [
    [(&DEAD_SHIRT_NEAR_POINTS, &DEAD_SHIRT_NEAR_FACES), (&DEAD_SHIRT_FAR_POINTS, &DEAD_SHIRT_FAR_FACES)],
    [(&DEAD_JACKET_NEAR_POINTS, &DEAD_JACKET_NEAR_FACES), (&DEAD_JACKET_FAR_POINTS, &DEAD_JACKET_FAR_FACES)],
    [(&DEAD_TEE_NEAR_POINTS, &DEAD_TEE_NEAR_FACES), (&DEAD_TEE_FAR_POINTS, &DEAD_TEE_FAR_FACES)],
    [(&DEAD_HOODIE_NEAR_POINTS, &DEAD_HOODIE_NEAR_FACES), (&DEAD_HOODIE_FAR_POINTS, &DEAD_HOODIE_FAR_FACES)],
    [(&DEAD_VESTMAN_NEAR_POINTS, &DEAD_VESTMAN_NEAR_FACES), (&DEAD_VESTMAN_FAR_POINTS, &DEAD_VESTMAN_FAR_FACES)],
    [(&DEAD_WORKER_NEAR_POINTS, &DEAD_WORKER_NEAR_FACES), (&DEAD_WORKER_FAR_POINTS, &DEAD_WORKER_FAR_FACES)],
    [(&DEAD_SKIRT_NEAR_POINTS, &DEAD_SKIRT_NEAR_FACES), (&DEAD_SKIRT_FAR_POINTS, &DEAD_SKIRT_FAR_FACES)],
    [(&DEAD_SUIT_NEAR_POINTS, &DEAD_SUIT_NEAR_FACES), (&DEAD_SUIT_FAR_POINTS, &DEAD_SUIT_FAR_FACES)],
    [(&DEAD_BRUTE_NEAR_POINTS, &DEAD_BRUTE_NEAR_FACES), (&DEAD_BRUTE_FAR_POINTS, &DEAD_BRUTE_FAR_FACES)],
    [(&DEAD_GAUNT_NEAR_POINTS, &DEAD_GAUNT_NEAR_FACES), (&DEAD_GAUNT_FAR_POINTS, &DEAD_GAUNT_FAR_FACES)],
    [(&DEAD_POLICE_NEAR_POINTS, &DEAD_POLICE_NEAR_FACES), (&DEAD_POLICE_FAR_POINTS, &DEAD_POLICE_FAR_FACES)],
    [(&DEAD_SOLDIER_NEAR_POINTS, &DEAD_SOLDIER_NEAR_FACES), (&DEAD_SOLDIER_FAR_POINTS, &DEAD_SOLDIER_FAR_FACES)],
];
pub const DEAD_FIGURES: usize = DEAD.len();
// What each of them may have on that can be taken off it, as tools/planar/dead.py dresses it: on the head, on the back, over its clothes, on the
// face. (survivalcheck holds it against the faces of the figures.)
const GEAR: [[Option<ItemId>; 4]; 12] = [
    [Some(item::CAP), Some(item::DAYPACK), Some(item::VEST), Some(item::SUNGLASSES)],
    [Some(item::BEANIE), Some(item::DAYPACK), None, Some(item::BANDANA)],
    [Some(item::CAP), Some(item::DAYPACK), None, Some(item::SUNGLASSES)],
    [None, Some(item::DAYPACK), None, Some(item::BANDANA)],
    [Some(item::BEANIE), Some(item::DAYPACK), Some(item::VEST), Some(item::BANDANA)],
    [Some(item::CAP), Some(item::DAYPACK), Some(item::VEST), Some(item::BANDANA)],
    [Some(item::BEANIE), Some(item::DAYPACK), None, Some(item::SUNGLASSES)],
    [None, Some(item::DAYPACK), None, Some(item::SUNGLASSES)], // (what it has over its shirt is a tie)
    [None, Some(item::DAYPACK), None, None],
    [None, None, None, Some(item::BANDANA)],
    [Some(item::CAP), None, Some(item::VEST), Some(item::SUNGLASSES)],
    [Some(item::HELMET), Some(item::DAYPACK), Some(item::VEST), Some(item::BANDANA)],
];
const PEOPLE: u32 = 8; // the first so many are anybody
const WORKER: usize = 5;
const SUIT: usize = 7;
const BRUTE: usize = 8;
const GAUNT: usize = 9; // the small fast ones
const POLICE: usize = 10;
const SOLDIER: usize = 11;

// Which of them zombie `id` is.
pub fn dead_figure(id: u32, brute: bool, runner: bool, dress: u8) -> usize {
    if brute {
        BRUTE
    } else if runner {
        GAUNT
    } else if dress == people::DRESS_POLICE {
        POLICE
    } else if dress == people::DRESS_SOLDIER {
        SOLDIER
    } else {
        ((id.wrapping_mul(0x9e3779b1) >> 16) % PEOPLE) as usize
    }
}

// The same with the bit of the look that shows it.
pub fn gear(which: usize) -> [(u8, Option<ItemId>); 4] {
    let g = GEAR[which.min(DEAD_FIGURES - 1)];
    [(people::LOOK_HAT, g[0]), (people::LOOK_PACK, g[1]), (people::LOOK_LAYER, g[2]), (people::LOOK_FACE, g[3])]
}

pub fn dead(skel: &Skeleton, k: f32, which: usize, lod: usize) -> SoftMesh {
    let (points, faces) = DEAD[which.min(DEAD_FIGURES - 1)][lod.min(1)];
    let mut m = SoftMesh::new();
    build(&mut m, skel, k, points, faces, None);
    m
}

// The look bytes of figure `which`: the last says whose clothes have colours of their own (people.vert's OUTFIT),
// and tunes the modular accessory bits in byte 2 so service roles keep their gear more often and hair never overlaps hats.
pub fn dead_look(bytes: [u8; 4], which: usize) -> [u8; 4] {
    let outfit = match which {
        POLICE => 1,
        SOLDIER => 2,
        WORKER => 3,
        SUIT => 4,
        _ => 0,
    };
    let mut b2 = bytes[2];
    if which == POLICE || which == SOLDIER || which == WORKER || which == SUIT {
        let mix = (bytes[0] as u32).wrapping_add((bytes[1] as u32).wrapping_mul(3));
        if which != SUIT {
            let keep_hat = (mix & 3) != 0; // ~75% keep cap/helmet
            b2 = (b2 & !4) | if keep_hat { 4 } else { 0 };
        }
        let keep_layer = if which == WORKER { mix % 5 < 2 } else { (mix % 5) != 0 }; // ~80% keep vest/pouches/tie, of the workers 40%
        b2 = (b2 & !16) | if keep_layer { 16 } else { 0 };
    }
    // Keep opt_hair coherent with opt_hat so hair and hats never overlap
    let has_hat = (b2 & 4) != 0;
    b2 = (b2 & !64) | if has_hat { 0 } else { 64 };
    [bytes[0], bytes[1], b2, outfit]
}
