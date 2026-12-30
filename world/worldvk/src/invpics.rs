// invpics - pictures of the things themselves, for the inventory window and the hotbar: each item's mesh (survive_loot::item_meshes,
// what lies on the ground) seen from a side that shows what it is, and the player's figure as he is dressed. A picture is worked
// out once, on the CPU: projected, the faces turned away left out, shaded, sorted back to front. A frame only places it: the
// triangles go to the overlay (Gpu::hud_triangle), with a rim one pixel wide round the outline that fades out. No image, texture
// or shader of its own, so it is the same on every backend. Without the richer look the overlay takes no triangles.
// Clothes are drawn here as flat shapes (two folded slabs say nothing), and they, hats and packs in the colours the figure wears
// them in (Pictures::tint), which go by what was chosen for it in the launcher.

use fang::batch::Batch;
use fang::math::{cos, sin, Mat4, Vec3};
use fangvk::gpu::Gpu;
use fangvk::mesh::{push_batch, push_soft, Vertex};
use survival::bag;
use survival::item::{self, ItemId, Kind};
use survival::weapon;
use worldlib::character::Character;
use worldlib::clothes;
use worldlib::invwin::Rect;
use worldlib::people::{self, Outfit};
use worldlib::slung::{on_back, Guns};
use worldlib::survive_held::{build_fitted, build_weapon};
use worldlib::survive_loot::item_meshes;

const DEG: f32 = 0.017453292;
// (the light of the pictures: from the upper left, in front)
const LIGHT: (f32, f32, f32) = (-0.42, 0.70, 0.58);

#[derive(Clone, Copy)]
struct Tri {
    p: [[f32; 2]; 3], // in the picture's own box: 0 to its wide and high
    c: [[u8; 3]; 3],
    rim: u8, // bit k: the edge from corner k to the next is on the outline
}

pub struct Picture {
    tris: Vec<Tri>,
    wide: f32,
    high: f32,
    upright: bool, // (clothes) not laid along the box, only when the thing is turned
}

// A triangle before it is ordered: screen places (y down), how near, colours, and the corners in space (for the outline).
struct Face {
    p: [[f32; 2]; 3],
    near: f32,
    c: [[u8; 3]; 3],
    at: [[f32; 3]; 3],
    deep: [f32; 3], // how near each corner is
}

#[derive(Clone, Copy)]
struct View {
    cy: f32, // the turn about the upright
    sy: f32,
    ce: f32, // and how far above one looks from
    se: f32,
}

impl View {
    fn new(turn: f32, above: f32) -> View {
        let (a, e) = (turn * DEG, above * DEG);
        View { cy: cos(a), sy: sin(a), ce: cos(e), se: sin(e) }
    }

    fn turned(&self, p: [f32; 3]) -> [f32; 3] {
        [p[0] * self.cy - p[2] * self.sy, p[1], p[0] * self.sy + p[2] * self.cy]
    }

    // Where a point lands (x right, y down), and how near it is.
    fn project(&self, p: [f32; 3]) -> ([f32; 2], f32) {
        let q = self.turned(p);
        ([q[0], q[2] * self.se - q[1] * self.ce], q[1] * self.se + q[2] * self.ce)
    }

    // How much a face with this normal looks at the eye (0 or less: not at all), and how bright it is.
    fn lit(&self, n: [f32; 3]) -> (f32, f32) {
        let q = self.turned(n);
        let (right, up, out) = (q[0], q[1] * self.ce - q[2] * self.se, q[1] * self.se + q[2] * self.ce);
        let l = (right * LIGHT.0 + up * LIGHT.1 + out * LIGHT.2).max(0.0);
        (out, 0.58 + 0.56 * l)
    }
}

// A colour in the light, lifted a little so that dark things stand off the dark window.
fn shade(c: [u8; 3], light: f32) -> [u8; 3] {
    let one = |v: u8| (42.0 + (v as f32) * light * 0.93).min(255.0).max(0.0) as u8;
    [one(c[0]), one(c[1]), one(c[2])]
}

// A corner as a number: two corners at one place give the same one.
fn corner_key(p: [f32; 3]) -> u64 {
    let mut n = 0u64;
    for k in 0..3 {
        let q = (p[k] * 20000.0).round() as i64;
        n = n.wrapping_mul(1000003).wrapping_add(q as u64);
    }
    n
}

// Faces become a picture: ordered back to front, the outline marked, moved into a box from (0, 0).
fn finish(faces: Vec<Face>) -> Picture {
    let mut faces = faces;
    faces.sort_by(|a, b| a.near.total_cmp(&b.near));
    // an edge that only one face has is on the outline
    let mut edges: Vec<(u64, usize)> = Vec::new();
    for i in 0..faces.len() {
        for k in 0..3 {
            let (a, b) = (corner_key(faces[i].at[k]), corner_key(faces[i].at[(k + 1) % 3]));
            let key = a.min(b).wrapping_mul(0x9E3779B97F4A7C15) ^ a.max(b);
            edges.push((key, i * 3 + k));
        }
    }
    edges.sort_by_key(|e| e.0);
    let mut rims: Vec<u8> = vec![0; faces.len()];
    for i in 0..edges.len() {
        let alone = (i == 0 || edges[i - 1].0 != edges[i].0) && (i + 1 == edges.len() || edges[i + 1].0 != edges[i].0);
        if alone {
            rims[edges[i].1 / 3] |= 1u8 << (edges[i].1 % 3);
        }
    }
    let (mut x0, mut y0, mut x1, mut y1) = (1.0e9f32, 1.0e9f32, -1.0e9f32, -1.0e9f32);
    for f in faces.iter() {
        for k in 0..3 {
            x0 = x0.min(f.p[k][0]);
            x1 = x1.max(f.p[k][0]);
            y0 = y0.min(f.p[k][1]);
            y1 = y1.max(f.p[k][1]);
        }
    }
    let mut tris: Vec<Tri> = Vec::new();
    for i in 0..faces.len() {
        let mut p = faces[i].p;
        for k in 0..3 {
            p[k] = [p[k][0] - x0, p[k][1] - y0];
        }
        tris.push(Tri { p: p, c: faces[i].c, rim: rims[i] });
    }
    Picture { tris: tris, wide: (x1 - x0).max(1.0e-6), high: (y1 - y0).max(1.0e-6), upright: false }
}

// From how a thing is turned and how far above it is seen.
fn view_of(id: ItemId) -> (f32, f32) {
    if id == item::BEANS || id == item::SOUP || id == item::SODA || id == item::PEANUT_BUTTER || id == item::APPLE {
        (0.0, 26.0)
    } else if id == item::WATER || id == item::FIRE_BOTTLE || id == item::EMPTY_BOTTLE || id == item::CANTEEN || id == item::HALF_CANTEEN || id == item::EMPTY_CANTEEN || id == item::GRENADE || id == item::GAS_BOTTLE {
        (0.0, 12.0)
    } else if id == item::BANDAGE {
        (0.0, 40.0)
    } else if id == item::MEDKIT {
        (0.0, 68.0)
    } else if id == item::AMMO_9 || id == item::SHELLS || id == item::AMMO_308 || id == item::AMMO_762 || id == item::AMMO_556 || id == item::AMMO_44 {
        (25.0, 48.0)
    } else if id == item::BOLTS {
        (0.0, 72.0)
    } else if id == item::RED_DOT || id == item::MUFFLER || id == item::SUPPRESSOR || id == item::SCOPE {
        (25.0, 30.0)
    } else if id == item::DAYPACK || id == item::FIELD_PACK || id == item::HIKING_PACK || id == item::TACTICAL_PACK {
        (68.0, 16.0)
    } else if id == item::CAP || id == item::BEANIE || id == item::BOONIE || id == item::HELMET || id == item::BANDANA || id == item::SUNGLASSES {
        (55.0, 30.0)
    } else if (id >= item::BREAD && id <= item::SOAP) || id == item::JAM_BREAD || id == item::CHEESE_BREAD {
        (20.0, 38.0)
    } else if id == item::RAW_MEAT || id == item::COOKED_MEAT || id == item::PELT {
        (25.0, 48.0)
    } else {
        (0.0, 72.0)
    }
}

// A weapon as one holds it (the model in the hands tells more than the one on the ground), for a look from the side.
fn weapon_mesh(id: ItemId) -> Option<Batch> {
    let d = item::def(id);
    if d.kind != Kind::Weapon || d.weapon == weapon::FISTS {
        return None;
    }
    let mut b = Batch::new();
    build_weapon(&mut b, d.weapon, Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
    if b.indices.len() == 0 {
        None
    } else {
        Some(b)
    }
}

// ---- clothes: flat shapes -------------------------------------------------------------------------------------------

// The things one wears, whose pictures go by the outfit.
const WORN: [ItemId; 16] = [item::TEE, item::JEANS, item::CARGO_PANTS, item::HOODIE, item::JACKET, item::VEST, item::CAP, item::BEANIE, item::BOONIE, item::HELMET, item::BANDANA, item::SUNGLASSES, item::DAYPACK, item::FIELD_PACK, item::HIKING_PACK, item::TACTICAL_PACK];

// The colours of the figure wearing `id` and nothing else, with the looks of `chosen`: by the regions of its paint.
fn paint_of(id: ItemId, chosen: &Outfit) -> Vec<[u8; 3]> {
    let place = match id {
        item::TEE | item::HOODIE | item::JACKET => bag::TOP,
        item::VEST => bag::VEST,
        item::JEANS | item::CARGO_PANTS => bag::LEGS,
        item::CAP | item::BEANIE | item::BOONIE | item::HELMET | item::BANDANA | item::SUNGLASSES => bag::HEAD,
        _ => bag::BACK,
    };
    let on = [bag::Entry { item: id, count: 1, place: place, x: 0, y: 0, turned: false }];
    clothes::worn(&on, chosen).palette().to_vec()
}

// A quad of a shape on a board of 100 x 100, y down.
#[derive(Clone, Copy)]
struct Patch {
    p: [[f32; 2]; 4],
    tone: f32, // of its colour
    ink: u8,   // the region of the figure's paint it has the colour of; 0 (skin): the garment's own
}

fn patch(p: [[f32; 2]; 4], tone: f32) -> Patch {
    Patch { p: p, tone: tone, ink: 0 }
}

fn inked(mut p: Patch, region: u8) -> Patch {
    p.ink = region;
    p
}

fn rect(x0: f32, y0: f32, x1: f32, y1: f32, tone: f32) -> Patch {
    patch([[x0, y0], [x1, y0], [x1, y1], [x0, y1]], tone)
}

// The same on the other side of the middle.
fn mirrored(p: Patch) -> Patch {
    let m = |q: [f32; 2]| [100.0 - q[0], q[1]];
    inked(patch([m(p.p[1]), m(p.p[0]), m(p.p[3]), m(p.p[2])], p.tone), p.ink)
}

// The shape of a garment and the region of the figure's paint that is its main colour.
fn garment_shape(id: ItemId) -> Option<(Vec<Patch>, u8)> {
    let mut s: Vec<Patch> = Vec::new();
    let main: u8;
    if id == item::TEE || id == item::HOODIE || id == item::JACKET {
        main = people::R_TOP;
        // the trunk, then a sleeve each side: short on a T-shirt
        s.push(patch([[28.0, 16.0], [72.0, 16.0], [70.0, 92.0], [30.0, 92.0]], 1.0));
        let sleeve = if id == item::TEE { patch([[8.0, 36.0], [29.0, 16.0], [31.0, 40.0], [19.0, 50.0]], 0.92) } else { patch([[5.0, 80.0], [28.0, 16.0], [32.0, 42.0], [18.0, 84.0]], 0.9) };
        s.push(sleeve);
        s.push(mirrored(sleeve));
        if id == item::TEE {
            s.push(patch([[40.0, 16.0], [60.0, 16.0], [55.0, 23.0], [45.0, 23.0]], 0.62));
        } else if id == item::HOODIE {
            s.push(patch([[34.0, 18.0], [42.0, 3.0], [58.0, 3.0], [66.0, 18.0]], 0.82));
            s.push(patch([[40.0, 16.0], [60.0, 16.0], [52.0, 28.0], [48.0, 28.0]], 0.45));
            s.push(patch([[38.0, 58.0], [62.0, 58.0], [68.0, 80.0], [32.0, 80.0]], 0.76));
            s.push(rect(30.0, 86.0, 70.0, 92.0, 0.68));
        } else {
            let lapel = patch([[38.0, 12.0], [50.0, 30.0], [44.0, 34.0], [34.0, 18.0]], 1.25);
            let stripe = inked(rect(29.0, 41.0, 46.0, 46.0, 1.0), people::R_TRIM);
            s.push(stripe);
            s.push(mirrored(stripe));
            s.push(inked(patch([[38.0, 14.0], [62.0, 14.0], [52.0, 30.0], [48.0, 30.0]], 1.0), people::R_SHIRT));
            s.push(lapel);
            s.push(mirrored(lapel));
            s.push(rect(48.6, 30.0, 51.4, 90.0, 0.35));
            let pocket = rect(34.0, 62.0, 45.0, 66.0, 0.55);
            s.push(pocket);
            s.push(mirrored(pocket));
        }
    } else if id == item::VEST {
        main = people::R_VEST;
        let side = patch([[22.0, 10.0], [40.0, 10.0], [47.0, 88.0], [20.0, 88.0]], 1.0);
        let neck = patch([[40.0, 10.0], [42.0, 26.0], [50.0, 42.0], [47.0, 88.0]], 1.0);
        let pocket = inked(rect(25.0, 56.0, 43.0, 74.0, 1.0), people::R_VEST_TRIM);
        let top = inked(rect(27.0, 36.0, 41.0, 48.0, 1.1), people::R_VEST_TRIM);
        for p in [side, neck, pocket, top] {
            s.push(p);
            s.push(mirrored(p));
        }
        s.push(rect(47.0, 56.0, 53.0, 88.0, 0.8));
    } else if id == item::JEANS || id == item::CARGO_PANTS {
        main = people::R_THIGH;
        s.push(inked(rect(27.0, 6.0, 73.0, 16.0, 1.0), people::R_BELT));
        s.push(patch([[27.0, 16.0], [73.0, 16.0], [72.0, 36.0], [28.0, 36.0]], 1.0));
        let leg = patch([[28.0, 36.0], [50.0, 34.0], [44.0, 96.0], [26.0, 96.0]], 0.94);
        s.push(leg);
        s.push(mirrored(leg));
        s.push(rect(49.2, 16.0, 50.8, 36.0, 0.6));
        let hem = inked(patch([[26.3, 90.0], [44.6, 90.0], [44.0, 96.0], [26.0, 96.0]], 1.0), people::R_HEM);
        s.push(hem);
        s.push(mirrored(hem));
        if id == item::CARGO_PANTS {
            let pocket = rect(25.0, 50.0, 39.0, 68.0, 0.72);
            s.push(pocket);
            s.push(mirrored(pocket));
            let flap = rect(24.0, 48.0, 40.0, 53.0, 1.2);
            s.push(flap);
            s.push(mirrored(flap));
        }
    } else {
        return None;
    }
    if id == item::JEANS || id == item::CARGO_PANTS {
        // (their cells are wider than high: drawn broad, as folded once)
        for i in 0..s.len() {
            for k in 0..4 {
                s[i].p[k][0] = 50.0 + (s[i].p[k][0] - 50.0) * 1.7;
            }
        }
    }
    Some((s, main))
}

fn garment_picture(shape: &Vec<Patch>, main: u8, paint: &Vec<[u8; 3]>) -> Picture {
    let mut faces: Vec<Face> = Vec::new();
    for i in 0..shape.len() {
        let q = shape[i];
        let c = shade(paint[(if q.ink == 0 { main } else { q.ink }) as usize], 1.02 * q.tone);
        for half in [[0usize, 1, 2], [0, 2, 3]] {
            let mut p = [[0.0f32; 2]; 3];
            let mut at = [[0.0f32; 3]; 3];
            for k in 0..3 {
                p[k] = q.p[half[k]];
                // (only the trunk and the sleeves make the outline: what is sewn on lies inside it, on another level)
                at[k] = [q.p[half[k]][0] / 100.0, q.p[half[k]][1] / 100.0, 0.0];
            }
            faces.push(Face { p: p, near: i as f32, deep: [i as f32; 3], c: [c, c, c], at: at });
        }
    }
    let mut picture = finish(faces);
    picture.upright = true;
    picture
}

// A hat's or pack's colour on the figure in place of the one its bundle on the ground has (oldwear.rs, `hues`), as much lighter or darker as
// that is there. (The daypack has no roll: its lid has the colour of its pocket.)
fn dyed(id: ItemId, c: [u8; 3], paint: &Vec<[u8; 3]>) -> [u8; 3] {
    let regions = match id {
        item::CAP | item::BEANIE | item::BOONIE | item::HELMET | item::BANDANA | item::SUNGLASSES => [people::R_CAP, people::R_HAT_TRIM, people::R_HAT_TRIM],
        item::DAYPACK => [people::R_PACK_MAIN, people::R_PACK_ACCENT, people::R_PACK_ACCENT],
        item::FIELD_PACK | item::HIKING_PACK | item::TACTICAL_PACK => [people::R_PACK_MAIN, people::R_PACK_ACCENT, people::R_PACK_ROLL],
        _ => return c,
    };
    let sum = |q: [u8; 3]| q[0] as f32 + q[1] as f32 + q[2] as f32;
    let mut best = (60.0f32, 3usize, 1.0f32); // (farther from all three: steel, which stays)
    for (n, h) in worldlib::oldwear::hues(id).iter().enumerate() {
        let own = [h.r, h.g, h.b];
        let k = sum(c) / sum(own);
        let mut off = 60.0 * (k - 1.0).abs();
        for i in 0..3 {
            off += (c[i] as f32 - own[i] as f32 * k).abs();
        }
        if off < best.0 {
            best = (off, n, k);
        }
    }
    if best.1 == 3 {
        return c;
    }
    let q = paint[regions[best.1] as usize];
    let by = |x: u8| (x as f32 * best.2).min(255.0) as u8;
    [by(q[0]), by(q[1]), by(q[2])]
}

fn item_picture(id: ItemId, mesh: &Batch, chosen: &Outfit) -> Picture {
    let paint = paint_of(id, chosen);
    if let Some((shape, main)) = garment_shape(id) {
        return garment_picture(&shape, main, &paint);
    }
    let held = weapon_mesh(id);
    // (what is broad across rather than high is seen from above)
    let side = if id == item::CROSSBOW || id == item::FIRE_AXE || id == item::SLEDGE { (0.0, 90.0) } else { (0.0, 0.0) };
    let (mesh, (turn, above)) = match &held {
        Some(b) => (b, side),
        None => (mesh, view_of(id)),
    };
    let view = View::new(turn, above);
    let mut faces: Vec<Face> = Vec::new();
    for t in 0..mesh.indices.len() / 3 {
        let n = mesh.normals[t];
        let (out, light) = view.lit([n.x, n.y, n.z]);
        if out <= 0.01 {
            continue;
        }
        let col = mesh.colors[t];
        let c = shade(dyed(id, [col.r, col.g, col.b], &paint), light);
        let mut p = [[0.0f32; 2]; 3];
        let mut at = [[0.0f32; 3]; 3];
        let mut near = 0.0;
        let mut deep = [0.0f32; 3];
        for k in 0..3 {
            let v = mesh.positions[mesh.indices[t * 3 + k] as usize];
            at[k] = [v.x, v.y, v.z];
            let (s, d) = view.project(at[k]);
            p[k] = s;
            near += d / 3.0;
            deep[k] = d;
        }
        faces.push(Face { p: p, near: near, deep: deep, c: [c, c, c], at: at });
    }
    finish(faces)
}

// A long triangle has no one distance, so the order of the picture can be wrong round it: halved until no side is over `most`.
fn halved(list: Vec<Face>, most: f32) -> Vec<Face> {
    let mut todo = list;
    let mut done: Vec<Face> = Vec::new();
    while let Some(f) = todo.pop() {
        let mut long = (0.0f32, 0usize);
        for k in 0..3 {
            let (a, b) = (f.at[k], f.at[(k + 1) % 3]);
            let d = ((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1]) + (a[2] - b[2]) * (a[2] - b[2])).sqrt();
            if d > long.0 {
                long = (d, k);
            }
        }
        if long.0 <= most {
            done.push(f);
            continue;
        }
        let (i, j, k) = (long.1, (long.1 + 1) % 3, (long.1 + 2) % 3);
        let mid = |a: f32, b: f32| (a + b) * 0.5;
        let p = [mid(f.p[i][0], f.p[j][0]), mid(f.p[i][1], f.p[j][1])];
        let at = [mid(f.at[i][0], f.at[j][0]), mid(f.at[i][1], f.at[j][1]), mid(f.at[i][2], f.at[j][2])];
        let near = mid(f.deep[i], f.deep[j]);
        let c = [((f.c[i][0] as u16 + f.c[j][0] as u16) / 2) as u8, ((f.c[i][1] as u16 + f.c[j][1] as u16) / 2) as u8, ((f.c[i][2] as u16 + f.c[j][2] as u16) / 2) as u8];
        for (one, two) in [(i, true), (j, false)] {
            // (the way round stays)
            let q = if two { [one, 3, k] } else { [3, one, k] };
            let pick = |n: usize| if n == 3 { (p, at, near, c) } else { (f.p[n], f.at[n], f.deep[n], f.c[n]) };
            let (x, y, z) = (pick(q[0]), pick(q[1]), pick(q[2]));
            let deep = [x.2, y.2, z.2];
            todo.push(Face { p: [x.0, y.0, z.0], near: (deep[0] + deep[1] + deep[2]) / 3.0, deep: deep, c: [x.3, y.3, z.3], at: [x.1, y.1, z.1] });
        }
    }
    done
}

// Leaves out the triangles that nothing is seen of: what lies under hair and clothes must not come through where the order is wrong.
fn seen_only(faces: Vec<Face>) -> Vec<Face> {
    const ACROSS: f32 = 700.0; // dots over the figure's height
    let (mut x0, mut y0, mut x1, mut y1) = (1.0e9f32, 1.0e9f32, -1.0e9f32, -1.0e9f32);
    for f in faces.iter() {
        for p in f.p.iter() {
            (x0, x1) = (x0.min(p[0]), x1.max(p[0]));
            (y0, y1) = (y0.min(p[1]), y1.max(p[1]));
        }
    }
    let scale = ACROSS / (y1 - y0).max(1.0e-6);
    let slack = 1.5 / scale;
    let (w, h) = (((x1 - x0) * scale) as usize + 2, ACROSS as usize + 2);
    let mut depth = vec![-1.0e9f32; w * h];
    let mut keep = vec![false; faces.len()];
    for round in 0..2 {
        for (n, f) in faces.iter().enumerate() {
            let q: Vec<[f32; 2]> = f.p.iter().map(|p| [(p[0] - x0) * scale, (p[1] - y0) * scale]).collect();
            let area = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[1][1] - q[0][1]) * (q[2][0] - q[0][0]);
            if area.abs() < 1.0e-6 {
                continue;
            }
            let lo = [q[0][0].min(q[1][0]).min(q[2][0]), q[0][1].min(q[1][1]).min(q[2][1])];
            let hi = [q[0][0].max(q[1][0]).max(q[2][0]), q[0][1].max(q[1][1]).max(q[2][1])];
            let mut dots = 0;
            for y in (lo[1] as usize)..=(hi[1] as usize).min(h - 1) {
                for x in (lo[0] as usize)..=(hi[0] as usize).min(w - 1) {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let b = ((px - q[0][0]) * (q[2][1] - q[0][1]) - (py - q[0][1]) * (q[2][0] - q[0][0])) / area;
                    let c = ((q[1][0] - q[0][0]) * (py - q[0][1]) - (q[1][1] - q[0][1]) * (px - q[0][0])) / area;
                    if b < 0.0 || c < 0.0 || b + c > 1.0 {
                        continue;
                    }
                    dots += 1;
                    let d = f.deep[0] + (f.deep[1] - f.deep[0]) * b + (f.deep[2] - f.deep[0]) * c;
                    let at = &mut depth[y * w + x];
                    if round == 0 {
                        *at = at.max(d);
                    } else if d >= *at - slack * 0.25 {
                        keep[n] = true;
                    }
                }
            }
            if dots == 0 && round == 1 {
                // (smaller than a dot: by its middle)
                let (x, y) = (((q[0][0] + q[1][0] + q[2][0]) / 3.0) as usize, ((q[0][1] + q[1][1] + q[2][1]) / 3.0) as usize);
                keep[n] = f.near >= depth[y.min(h - 1) * w + x.min(w - 1)] - slack;
            }
        }
    }
    let mut n = 0;
    let mut faces = faces;
    faces.retain(|_| {
        n += 1;
        keep[n - 1]
    });
    faces
}

// The figure as it stands, dressed in `outfit` and with `guns` on its back, seen from in front and a little to the side.
fn figure_picture(outfit: Outfit, guns: &Guns) -> Picture {
    let mut who = Character::new();
    who.set_rich(true);
    who.wear(outfit);
    who.animate(0.1); // (into its standing clip: before that it has its arms out)
    let _ = who.pose(0.0, 0.0);
    let mut verts: Vec<Vertex> = Vec::new();
    if let Some(mesh) = who.dressed() {
        let mut mats: Vec<Mat4> = Vec::new();
        let mut posed: Vec<Vertex> = Vec::new();
        push_soft(mesh, who.bones(), &Mat4::IDENTITY, &mut mats, &mut posed, &mut verts);
    }
    let mut back = Batch::new();
    for (w, at, x, y, on) in on_back(&who, &Mat4::IDENTITY, guns) {
        // (in model metres, as the figure is here)
        build_fitted(&mut back, w, at, x, y, on, 100.0 / who.units_per_metre());
    }
    push_batch(&back, &mut verts);
    let view = View::new(-22.0, 6.0);
    let mut faces: Vec<Face> = Vec::new();
    for t in 0..verts.len() / 3 {
        let mut p = [[0.0f32; 2]; 3];
        let mut at = [[0.0f32; 3]; 3];
        let mut c = [[0u8; 3]; 3];
        let mut near = 0.0;
        let mut deep = [0.0f32; 3];
        let mut out = 0.0;
        for k in 0..3 {
            let v = verts[t * 3 + k];
            let n = Vec3::new(v.normal[0] as f32, v.normal[1] as f32, v.normal[2] as f32).normalized();
            let (o, light) = view.lit([n.x, n.y, n.z]);
            out += o / 3.0;
            c[k] = shade([v.color[0], v.color[1], v.color[2]], light);
            at[k] = v.pos;
            let (s, d) = view.project(v.pos);
            p[k] = s;
            near += d / 3.0;
            deep[k] = d;
        }
        if out <= -0.05 {
            continue;
        }
        faces.push(Face { p: p, near: near, deep: deep, c: c, at: at });
    }
    finish(seen_only(halved(seen_only(faces), 0.045)))
}

// A corner of a triangle on its way to the frame.
#[derive(Clone, Copy)]
struct Spot {
    at: [f32; 2],
    c: [u8; 4],
}

fn between(a: Spot, b: Spot, y: f32) -> Spot {
    let d = b.at[1] - a.at[1];
    let t = if d.abs() < 1.0e-6 { 0.0 } else { (y - a.at[1]) / d };
    let mix = |p: u8, q: u8| ((p as f32) + ((q as f32) - (p as f32)) * t).max(0.0).min(255.0) as u8;
    Spot { at: [a.at[0] + (b.at[0] - a.at[0]) * t, y], c: [mix(a.c[0], b.c[0]), mix(a.c[1], b.c[1]), mix(a.c[2], b.c[2]), mix(a.c[3], b.c[3])] }
}

// Keeps what of a polygon lies on one side of the line y: below it (`below`) or above it. Answers how many corners are left.
fn cut(from: &[Spot; 6], n: usize, y: f32, below: bool, to: &mut [Spot; 6]) -> usize {
    let inside = |s: Spot| if below { s.at[1] >= y } else { s.at[1] <= y };
    let mut m = 0;
    for i in 0..n {
        let (a, b) = (from[i], from[(i + 1) % n]);
        if inside(a) && m < 6 {
            to[m] = a;
            m += 1;
        }
        if inside(a) != inside(b) && m < 6 {
            to[m] = between(a, b, y);
            m += 1;
        }
    }
    m
}

// A polygon into the overlay, only its part between two lines of the frame.
fn put(gpu: &mut Gpu, corners: &[Spot], clip: (i32, i32)) {
    let mut a = [Spot { at: [0.0; 2], c: [0; 4] }; 6];
    let mut b = a;
    let mut n = corners.len().min(4);
    let (mut lo, mut hi) = (1.0e9f32, -1.0e9f32);
    for i in 0..n {
        a[i] = corners[i];
        lo = lo.min(corners[i].at[1]);
        hi = hi.max(corners[i].at[1]);
    }
    if hi <= clip.0 as f32 || lo >= clip.1 as f32 {
        return;
    }
    if lo < clip.0 as f32 || hi > clip.1 as f32 {
        n = cut(&a, n, clip.0 as f32, true, &mut b);
        n = cut(&b, n, clip.1 as f32, false, &mut a);
    }
    if n < 3 {
        return;
    }
    for i in 1..n - 1 {
        gpu.hud_triangle([a[0].at, a[i].at, a[i + 1].at], [a[0].c, a[i].c, a[i + 1].c]);
    }
}

impl Picture {
    // Into the box `r`, as large as it goes without being drawn out of shape by more than `give` (1: not at all). `quarters`: turned
    // that many quarter turns, clockwise on the screen.
    fn draw(&self, gpu: &mut Gpu, r: Rect, quarters: u8, give: f32, alpha: f32, clip: (i32, i32)) {
        self.draw_in(gpu, r, quarters, give, alpha, clip, (-1.0e9, 1.0e9));
    }

    // The same, with what is left or right of `sides` pressed flat on them.
    fn draw_in(&self, gpu: &mut Gpu, r: Rect, quarters: u8, give: f32, alpha: f32, clip: (i32, i32), sides: (f32, f32)) {
        if r.w < 2 || r.h < 2 || self.tris.is_empty() {
            return;
        }
        let odd = quarters % 2 == 1;
        let (wide, high) = if odd { (self.high, self.wide) } else { (self.wide, self.high) };
        let fit = ((r.w as f32) / wide).min((r.h as f32) / high);
        let sx = ((r.w as f32) / wide).min(fit * give);
        let sy = ((r.h as f32) / high).min(fit * give);
        let x0 = (r.x as f32) + 0.5 * ((r.w as f32) - wide * sx);
        let y0 = (r.y as f32) + 0.5 * ((r.h as f32) - high * sy);
        let a = (alpha.max(0.0).min(1.0) * 255.0) as u8;
        let place = |p: [f32; 2]| -> [f32; 2] {
            let q = match quarters % 4 {
                1 => [self.high - p[1], p[0]],
                2 => [self.wide - p[0], self.high - p[1]],
                3 => [p[1], self.wide - p[0]],
                _ => p,
            };
            [(x0 + q[0] * sx).max(sides.0).min(sides.1), y0 + q[1] * sy]
        };
        // (of a portrait only the head is in the box: the rest needs no room)
        let within = |t: &Tri| {
            let (p, q, r) = (place(t.p[0]), place(t.p[1]), place(t.p[2]));
            let beside = p[0] == q[0] && q[0] == r[0] && (p[0] <= sides.0 || p[0] >= sides.1);
            !beside && p[1].max(q[1]).max(r[1]) >= clip.0 as f32 - 1.0 && p[1].min(q[1]).min(r[1]) <= clip.1 as f32 + 1.0
        };
        if gpu.hud_room() < self.tris.iter().filter(|t| within(*t)).count() * 3 * 7 {
            return;
        }
        for t in self.tris.iter() {
            if !within(t) {
                continue;
            }
            let mut s = [Spot { at: [0.0; 2], c: [0; 4] }; 3];
            for k in 0..3 {
                s[k] = Spot { at: place(t.p[k]), c: [t.c[k][0], t.c[k][1], t.c[k][2], a] };
            }
            put(gpu, &s, clip);
            for k in 0..3 {
                if t.rim & (1u8 << k) == 0 {
                    continue;
                }
                let (p, q, other) = (s[k], s[(k + 1) % 3], s[(k + 2) % 3]);
                let (ex, ey) = (q.at[0] - p.at[0], q.at[1] - p.at[1]);
                let long = (ex * ex + ey * ey).sqrt();
                if long < 0.5 {
                    continue;
                }
                let (mut nx, mut ny) = (-ey / long, ex / long);
                if nx * (other.at[0] - p.at[0]) + ny * (other.at[1] - p.at[1]) > 0.0 {
                    nx = -nx;
                    ny = -ny;
                }
                let out = |v: Spot| Spot { at: [v.at[0] + nx, v.at[1] + ny], c: [v.c[0], v.c[1], v.c[2], 0] };
                put(gpu, &[p, q, out(q), out(p)], clip);
            }
        }
    }
}

// Who is chosen on the menu's character page: the figure, and its head from near. (Not Pictures: that makes every item's picture too.)
pub struct Portrait {
    of: Outfit,
    figure: Picture,
}

impl Portrait {
    pub fn new(of: Outfit) -> Portrait {
        Portrait { of: of, figure: figure_picture(of, &[None; 2]) }
    }

    pub fn shows(&self, o: &Outfit) -> bool {
        self.of == *o
    }

    pub fn whole(&self, gpu: &mut Gpu, r: Rect) {
        self.figure.draw(gpu, r, 0, 1.0, 1.0, (r.y, r.y + r.h));
    }

    // The head and the shoulders fill the box `r`; what is below them is cut off.
    pub fn head(&self, gpu: &mut Gpu, r: Rect) {
        const PART: f32 = 0.235; // of the figure's height
        let high = ((r.h as f32) / PART) as i32;
        let all = Rect { x: r.x - high, y: r.y, w: r.w + 2 * high, h: high };
        self.figure.draw_in(gpu, all, 0, 1.0, 1.0, (r.y, r.y + r.h), (r.x as f32, (r.x + r.w) as f32));
    }
}

pub struct Pictures {
    items: Vec<Picture>,
    figure: Picture,
    dressed: Option<(Outfit, Guns)>,
    tinted: Outfit, // whose colours the clothes' pictures have
}

impl Pictures {
    // All items' pictures, once.
    pub fn new() -> Pictures {
        let (meshes, _bounds) = item_meshes();
        let chosen = Outfit::default();
        let mut items: Vec<Picture> = Vec::new();
        for id in 0..meshes.len() {
            items.push(item_picture(id as ItemId, &meshes[id], &chosen));
        }
        Pictures { items: items, figure: Picture { tris: Vec::new(), wide: 1.0, high: 1.0, upright: true }, dressed: None, tinted: chosen }
    }

    // The clothes' pictures in the colours of `chosen`, worked out again only when those are others.
    pub fn tint(&mut self, chosen: Outfit) {
        if self.tinted == chosen {
            return;
        }
        self.tinted = chosen;
        let (meshes, _bounds) = item_meshes();
        for id in WORN.iter() {
            self.items[*id as usize] = item_picture(*id, &meshes[*id as usize], &chosen);
        }
    }

    // The figure is worked out again only when what it wears has changed.
    pub fn dress(&mut self, outfit: Outfit, guns: Guns) {
        if self.dressed == Some((outfit, guns)) {
            return;
        }
        self.dressed = Some((outfit, guns));
        self.figure = figure_picture(outfit, &guns);
    }

    // A thing into the box `r` (that of its cells, less a margin): along the box's long side, and `turned` a quarter further.
    pub fn item(&self, gpu: &mut Gpu, id: ItemId, r: Rect, turned: bool, alpha: f32, clip: (i32, i32)) {
        let i = id as usize;
        if i >= self.items.len() {
            return;
        }
        let p = &self.items[i];
        let (w, h) = bag::shape(id, false);
        let (of, is) = ((w as f32) / (h as f32), p.wide / p.high);
        let mut quarters = if p.upright {
            0
        } else if (of < 0.87 && is > 1.15) || (of > 1.15 && is < 0.87) {
            3
        } else {
            0
        };
        if turned {
            quarters = (quarters + 1) % 4;
        }
        p.draw(gpu, r, quarters, 1.25, alpha, clip);
    }

    // The same in the middle of a box that is not its cells (a place on the body, a key of the hotbar): no larger than `cell` a cell.
    pub fn item_within(&self, gpu: &mut Gpu, id: ItemId, r: Rect, cell: i32, alpha: f32) {
        let (w, h) = bag::shape(id, false);
        let (w, h) = (w as i32 * cell, h as i32 * cell);
        // (shrunk to the box as a whole, so that its shape stays)
        let part = 1.0f32.min((r.w as f32) / (w.max(1) as f32)).min((r.h as f32) / (h.max(1) as f32));
        let (w, h) = (((w as f32) * part) as i32, ((h as f32) * part) as i32);
        let inner = Rect { x: r.x + (r.w - w) / 2, y: r.y + (r.h - h) / 2, w: w, h: h };
        self.item(gpu, id, inner, false, alpha, (r.y, r.y + r.h));
    }

    pub fn figure(&self, gpu: &mut Gpu, r: Rect) {
        self.figure.draw(gpu, r, 0, 1.0, 1.0, (r.y, r.y + r.h));
    }
}
