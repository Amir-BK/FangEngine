// oldwear - what one may put on, as it lies about: garments folded or dropped, packs set down on their bottoms, hats. Each stays inside the
// room its first shape took (survive_loot.rs, `shaped`), which the loot goes by. The colours are those of `hues`; the inventory's pictures put
// what the figure wears in their place (worldvk's invpics.rs).

use fang::batch::{Batch, MAT_PLAIN};
use fang::color::Color;
use fang::math::{cos, sin, Vec3};
use survival::item::{self, ItemId};

use crate::mats::{MAT_CLOTH, MAT_ENAMEL};
use crate::olditems::{cut, swung};
use crate::shapes::{quad_pts, Local};
use crate::solids::{sheet, shell, tube, TAU};

// A thing's cloth, its straps or pocket, and what is dark on it: a brim, a roll.
pub fn hues(id: ItemId) -> [Color; 3] {
    let main = match id {
        item::DAYPACK => Color::rgb(122, 86, 62),
        item::FIELD_PACK => Color::rgb(98, 106, 72),
        item::HIKING_PACK => Color::rgb(62, 92, 112),
        item::TACTICAL_PACK => Color::rgb(74, 78, 62),
        item::CAP => Color::rgb(66, 94, 86),
        item::BEANIE => Color::rgb(118, 68, 56),
        item::BOONIE => Color::rgb(112, 106, 76),
        item::HELMET => Color::rgb(86, 92, 74),
        item::BANDANA => Color::rgb(122, 60, 50),
        item::SUNGLASSES => Color::rgb(30, 32, 36),
        item::JACKET => Color::rgb(68, 98, 88),
        item::HOODIE => Color::rgb(130, 78, 60),
        item::VEST => Color::rgb(88, 98, 70),
        item::TEE => Color::rgb(184, 178, 162),
        item::JEANS => Color::rgb(72, 88, 112),
        item::CARGO_PANTS => Color::rgb(92, 96, 72),
        _ => Color::rgb(112, 102, 88),
    };
    [main, Color::rgb(72, 54, 40), Color::rgb(44, 46, 50)]
}

pub fn draw(b: &mut Batch, f: &Local, id: ItemId) -> bool {
    let before = b.mat;
    b.mat = MAT_CLOTH;
    match id {
        item::DAYPACK | item::FIELD_PACK | item::HIKING_PACK | item::TACTICAL_PACK => pack(b, f, id),
        item::CAP => cap(b, f),
        item::BEANIE => beanie(b, f),
        item::BOONIE => boonie(b, f),
        item::HELMET => helmet(b, f),
        item::BANDANA => bandana(b, f),
        item::SUNGLASSES => sunglasses(b, f),
        item::JACKET => jacket(b, f),
        item::HOODIE => hoodie(b, f),
        item::VEST => vest(b, f),
        item::TEE => tee(b, f),
        item::JEANS | item::CARGO_PANTS => trousers(b, f, id),
        item::DIRTY_CLOTHES => heap(b, f),
        _ => {
            b.mat = before;
            return false;
        }
    }
    b.mat = MAT_PLAIN;
    true
}

// ---- cloth --------------------------------------------------------------------------------------------------------------

// Folded cloth from a0 to a1 along and d0 to d1 across, h0 to h1 high: its corners cut off, its edge a soft bulge.
fn fold(b: &mut Batch, f: &Local, a: [f32; 2], d: [f32; 2], h: [f32; 2], col: Color) {
    let high = h[1] - h[0];
    let mut rings = Vec::new();
    for (at, inset) in [(0.0, 0.3), (0.42, 0.0), (0.82, 0.22), (1.0, 0.75)] {
        let (a0, a1, d0, d1) = (a[0] + inset, a[1] - inset, d[0] + inset, d[1] - inset);
        let c = 0.7f32.min((d1 - d0) * 0.3).min((a1 - a0) * 0.3);
        let z = h[0] + high * at;
        rings.push(vec![f.at(a0 + c, z, d0), f.at(a1 - c, z, d0), f.at(a1, z, d0 + c), f.at(a1, z, d1 - c), f.at(a1 - c, z, d1), f.at(a0 + c, z, d1), f.at(a0, z, d1 - c), f.at(a0, z, d0 + c)]);
    }
    shell(b, &rings, false, true, col);
}

// A strip on something level: from p to q (along, across), `w` wide, at height h.
fn strip(b: &mut Batch, f: &Local, p: [f32; 2], q: [f32; 2], w: f32, h: f32, col: Color) {
    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
    let n = w * 0.5 / (dx * dx + dy * dy).sqrt().max(0.01);
    let (sx, sy) = (-dy * n, dx * n);
    quad_pts(b, f.at(p[0] + sx, h, p[1] + sy), f.at(q[0] + sx, h, q[1] + sy), f.at(q[0] - sx, h, q[1] - sy), f.at(p[0] - sx, h, p[1] - sy), f.at(p[0], h - 2.0, p[1]), col);
}

// Two sleeves laid over each other across a folded garment, their cuffs darker.
fn sleeves(b: &mut Batch, f: &Local, h: f32, col: Color) {
    for (s, up) in [(1.0f32, 0.0f32), (-1.0, 0.7)] {
        let g = swung(f, -1.4, h + up, s * 0.4, s * 1.12);
        fold(b, &g, [-4.2, 3.4], [-1.35, 1.35], [0.0, 0.95], col.scaled(if s > 0.0 { 0.92 } else { 1.04 }));
        fold(b, &g, [3.0, 4.4], [-1.2, 1.2], [0.05, 0.9], col.scaled(0.68));
        strip(b, &g, [-2.6, -0.5], [0.4, -0.2], 0.18, 0.99, col.scaled(0.74));
    }
}

fn jacket(b: &mut Batch, f: &Local) {
    let col = hues(item::JACKET)[0];
    let lining = Color::rgb(116, 96, 74);
    fold(b, f, [-6.6, 6.2], [-5.0, 5.0], [0.0, 1.6], col);
    // the front with its zip, open at the neck on the lining
    cut(b, f, &[[6.0, -1.9], [6.0, 1.9], [2.8, 0.2], [2.8, -0.2]], 1.55, 1.72, 1.0, lining, lining);
    strip(b, f, [2.9, 0.0], [-6.0, 0.0], 0.3, 1.66, Color::rgb(126, 122, 110));
    sleeves(b, f, 1.6, col);
    // the collar turned up
    for s in [-1.0f32, 1.0] {
        let c = [f.at(3.0, 1.7, s * 0.3), f.at(6.3, 1.7, s * 2.2), f.at(6.0, 2.9, s * 3.6), f.at(2.9, 2.3, s * 1.7)];
        sheet(b, c, col.scaled(1.12));
    }
    for s in [-1.0f32, 1.0] {
        strip(b, f, [1.8, s * 2.4], [1.8, s * 4.3], 0.35, 1.68, col.scaled(0.62));
    }
}

fn hoodie(b: &mut Batch, f: &Local) {
    let col = hues(item::HOODIE)[0];
    fold(b, f, [-6.6, 5.6], [-5.0, 5.0], [0.0, 1.6], col);
    sleeves(b, f, 1.6, col);
    // the hood fallen back, its mouth dark
    fold(b, f, [2.2, 6.8], [-3.2, 3.2], [1.4, 3.2], col.scaled(1.06));
    cut(b, f, &[[2.5, -1.9], [3.8, -2.2], [5.3, -1.2], [5.6, 0.0], [5.3, 1.2], [3.8, 2.2], [2.5, 1.9]], 3.1, 3.28, 1.0, col.scaled(0.42), col.scaled(0.5));
    for s in [-1.0f32, 1.0] {
        strip(b, f, [2.6, s * 0.8], [0.4, s * 1.2], 0.22, 3.42, Color::rgb(176, 168, 148));
    }
}

fn vest(b: &mut Batch, f: &Local) {
    let col = hues(item::VEST)[0];
    // (its outline has the holes for the arms and the neck)
    let half = [[-6.4f32, 4.9f32], [1.2, 4.9], [2.4, 3.7], [4.2, 3.6], [6.4, 4.2], [6.5, 2.3]];
    let mut outline = Vec::new();
    for q in half {
        outline.push([q[0], q[1]]);
    }
    outline.push([4.6, 0.0]);
    for q in half.iter().rev() {
        outline.push([q[0], -q[1]]);
    }
    cut(b, f, &outline, 0.0, 1.5, 0.94, col, col.scaled(0.78));
    strip(b, f, [4.2, 0.0], [-5.9, 0.0], 0.34, 1.58, Color::rgb(120, 116, 102));
    for s in [-1.0f32, 1.0] {
        for (a0, a1) in [(-5.4f32, -2.0f32), (-0.9, 1.7)] {
            let (d0, d1) = if s > 0.0 { (0.8, 4.0) } else { (-4.0, -0.8) };
            fold(b, f, [a0, a1], [d0, d1], [1.4, 2.7], col.scaled(0.94));
            // its flap with a button
            fold(b, f, [a1 - 1.1, a1 + 0.25], [d0 - 0.1, d1 + 0.1], [2.3, 3.1], col.scaled(1.1));
            strip(b, f, [a1 - 0.7, s * 2.4 - 0.25], [a1 - 0.7, s * 2.4 + 0.25], 0.5, 3.16, hues(item::VEST)[1]);
        }
        strip(b, f, [6.0, s * 2.7], [2.7, s * 2.7], 0.8, 1.56, col.scaled(0.72));
    }
}

fn tee(b: &mut Batch, f: &Local) {
    let col = hues(item::TEE)[0];
    for s in [-1.0f32, 1.0] {
        let g = swung(f, 3.9, 0.0, s * 3.6, s * 0.35);
        fold(b, &g, [-1.7, 1.9], [-1.5, 1.5], [0.0, 1.0], col.scaled(0.84));
    }
    fold(b, f, [-6.4, 6.0], [-4.3, 4.3], [0.2, 1.5], col);
    // folded once more, a finger's breadth short
    fold(b, f, [-6.7, 0.6], [-4.0, 4.1], [1.5, 2.6], col.scaled(1.04));
    strip(b, f, [0.1, -3.4], [-5.8, -3.0], 0.16, 2.66, col.scaled(0.8));
    strip(b, f, [-0.2, 1.9], [-4.6, 2.3], 0.16, 2.66, col.scaled(0.84));
    // the neck: its band round a dark hole
    cut(b, f, &[[5.9, -2.2], [4.2, -1.7], [3.4, -0.7], [3.4, 0.7], [4.2, 1.7], [5.9, 2.2]], 1.45, 1.62, 1.0, col.scaled(0.88), col.scaled(0.7));
    cut(b, f, &[[5.8, -1.6], [4.5, -1.2], [4.0, -0.5], [4.0, 0.5], [4.5, 1.2], [5.8, 1.6]], 1.5, 1.7, 1.0, col.scaled(0.44), col.scaled(0.5));
}

fn trousers(b: &mut Batch, f: &Local, id: ItemId) {
    let col = hues(id)[0];
    let jeans = id == item::JEANS;
    let thread = if jeans { Color::rgb(150, 116, 74) } else { col.scaled(0.66) };
    // one leg on the other
    fold(b, f, [-6.7, 6.6], [-4.3, 4.0], [0.0, 1.2], col.scaled(0.9));
    fold(b, f, [-6.4, 6.8], [-3.9, 4.2], [1.2, 2.4], col);
    // the waistband with its loops
    fold(b, f, [5.2, 6.9], [-4.1, 4.4], [1.1, 2.7], col.scaled(0.86));
    for d in [-2.8f32, 0.2, 3.2] {
        strip(b, f, [5.2, d], [6.5, d], 0.5, 2.78, col.scaled(1.16));
    }
    if jeans {
        // the legs turned up over it, the hem's pale inside, a pocket with its stitches and the leather label
        fold(b, f, [-6.6, -0.2], [-3.7, 4.0], [2.4, 3.6], col.scaled(1.05));
        strip(b, f, [-0.75, -3.3], [-0.75, 3.6], 0.7, 3.66, col.scaled(1.3));
        cut(b, f, &[[4.6, 0.9], [4.6, 3.7], [1.6, 3.7], [0.9, 2.3], [1.6, 0.9]], 2.4, 2.62, 0.97, col.scaled(0.94), thread);
        strip(b, f, [4.1, 1.0], [4.1, 3.6], 0.14, 2.68, thread);
        strip(b, f, [6.0, -2.4], [6.0, -0.8], 1.0, 2.8, hues(id)[1].scaled(1.5));
    } else {
        // the pocket on the thigh
        fold(b, f, [-3.4, 1.4], [-2.5, 2.7], [2.3, 3.4], col.scaled(0.95));
        fold(b, f, [0.2, 2.0], [-2.7, 2.9], [3.0, 3.8], col.scaled(1.1));
        strip(b, f, [0.9, -0.2], [0.9, 0.4], 0.6, 3.86, hues(id)[1]);
        strip(b, f, [-1.0, -2.2], [-1.0, 2.4], 0.14, 3.44, thread);
        strip(b, f, [-6.0, -0.2], [-3.8, 0.3], 0.18, 2.46, thread);
    }
}

// Worn things in a heap: a shirt under something darker, a sleeve hanging out, a sock.
fn heap(b: &mut Batch, f: &Local) {
    let col = hues(item::DIRTY_CLOTHES)[0];
    let lump = |b: &mut Batch, g: &Local, r: f32, h0: f32, h1: f32, seed: f32, c: Color| {
        let mut rings = Vec::new();
        for (at, wide) in [(0.0f32, 0.92f32), (0.3, 1.0), (0.72, 0.74), (0.95, 0.30)] {
            let mut ring = Vec::new();
            for k in 0..11 {
                let t = (k as f32) * (TAU / 11.0);
                let q = r * wide * (0.86 + 0.14 * sin(t * 3.0 + seed + at * 2.0));
                ring.push(g.at(q * 1.18 * cos(t), h0 + (h1 - h0) * at * (0.88 + 0.12 * cos(t * 2.0 + seed)), q * 0.94 * sin(t)));
            }
            rings.push(ring);
        }
        shell(b, &rings, false, true, c);
    };
    lump(b, f, 4.4, 0.0, 1.9, 0.4, Color::rgb(140, 132, 112));
    lump(b, &swung(f, 0.9, 0.0, -0.5, 0.8), 3.0, 1.0, 2.9, 2.1, col);
    lump(b, &swung(f, -2.0, 0.0, 0.9, 2.1), 2.2, 0.8, 2.3, 4.0, Color::rgb(84, 92, 98));
    let g = swung(f, 2.6, 0.0, 1.9, 0.5);
    fold(b, &g, [-1.8, 2.6], [-0.8, 0.8], [0.0, 0.8], col.scaled(0.86));
    fold(b, &g, [2.2, 2.9], [-0.7, 0.7], [0.05, 0.75], col.scaled(0.6));
    let g = swung(f, -3.2, 0.0, -2.6, 2.4);
    fold(b, &g, [-1.0, 1.4], [-0.55, 0.55], [0.0, 0.6], Color::rgb(152, 146, 130));
}

// ---- packs --------------------------------------------------------------------------------------------------------------

// A stuffed bag: rings of (height, back, front, half its width), its corners cut off; closed on top.
fn sack(b: &mut Batch, f: &Local, rings: &[[f32; 4]], col: Color) {
    let mut list = Vec::new();
    for q in rings {
        let (h, a0, a1, w) = (q[0], q[1], q[2], q[3]);
        let c = 0.30 * w.min((a1 - a0) * 0.5);
        list.push(vec![f.at(a0 + c, h, -w), f.at(a1 - c, h, -w), f.at(a1, h, c - w), f.at(a1, h, w - c), f.at(a1 - c, h, w), f.at(a0 + c, h, w), f.at(a0, h, w - c), f.at(a0, h, c - w)]);
    }
    shell(b, &list, false, true, col);
}

// Along points of (along, high, across).
fn cord(b: &mut Batch, f: &Local, points: &[[f32; 3]], r: f64, col: Color) {
    let mut path: Vec<Vec3> = Vec::new();
    let mut radius = Vec::new();
    for q in points {
        path.push(f.at(q[0], q[1], q[2]));
        radius.push(r);
    }
    tube(b, &path, &radius, 4, col);
}

// Its front looks along +a, its straps lie behind it.
fn pack(b: &mut Batch, f: &Local, id: ItemId) {
    let [main, leather, dark] = hues(id);
    let tall = if id == item::HIKING_PACK { 1.36f32 } else { 1.0 };
    let steel = Color::rgb(132, 128, 116);
    let aside = id == item::FIELD_PACK || id == item::HIKING_PACK; // pockets at its sides
    let w: f32 = if aside { 3.6 } else { 4.4 };
    let h = |z: f32| z * tall;
    sack(b, f, &[[0.0, -3.4, 3.9, w - 0.5], [h(1.1), -4.0, 4.7, w], [h(5.4), -4.0, 4.9, w], [h(8.4), -3.8, 4.2, w - 0.2], [h(9.4), -3.2, 3.2, w - 0.7]], main);
    if id == item::TACTICAL_PACK {
        // closed by a zip, rows of webbing, two pouches in front
        sack(b, f, &[[8.2, -3.9, 4.4, 4.3], [9.6, -3.8, 4.0, 4.1], [10.4, -2.8, 2.6, 3.2]], main.scaled(0.92));
        for z in [6.0f32, 7.3] {
            quad_pts(b, f.at(4.95, z, -3.0), f.at(4.95, z, 3.0), f.at(4.85, z + 0.7, 3.0), f.at(4.85, z + 0.7, -3.0), f.at(0.0, z, 0.0), leather);
        }
        for s in [-1.0f32, 1.0] {
            let g = Local { origin: f.at(0.0, 0.0, s * 2.05), front: f.front, up: f.up, side: f.side };
            sack(b, &g, &[[0.9, 4.4, 6.6, 1.6], [1.5, 4.4, 7.1, 1.8], [4.6, 4.4, 7.0, 1.8], [5.0, 4.4, 6.6, 1.6]], main.scaled(1.06));
            sack(b, &g, &[[4.0, 4.4, 7.3, 1.85], [5.1, 4.4, 7.2, 1.85], [5.5, 4.4, 6.2, 1.6]], main.scaled(0.86));
            cord(b, &g, &[[7.3, 5.0, 0.0], [7.35, 2.8, 0.0]], 0.3, dark);
        }
        b.mat = MAT_ENAMEL;
        cord(b, f, &[[4.3, 8.6, -3.8], [4.5, 8.7, 0.0], [4.3, 8.6, 3.8]], 0.14, steel);
        b.mat = MAT_CLOTH;
    } else {
        // the lid over the mouth, down in front
        sack(b, f, &[[h(7.7), -3.9, 4.8, w + 0.05], [h(8.9), -4.0, 4.5, w + 0.05], [h(9.9), -3.0, 3.0, w - 0.8]], main.scaled(1.08));
        let (z0, z1) = (h(5.6), h(8.0));
        let end = |z: f32, a: f32, ww: f32| vec![f.at(a - 0.5, z, -ww), f.at(a, z, -ww), f.at(a, z, ww), f.at(a - 0.5, z, ww)];
        shell(b, &vec![end(z0, 5.3, w - 1.0), end(z0 + 0.6, 5.4, w - 0.5), end(z1, 4.9, w - 0.25)], true, true, main.scaled(1.08));
        // the pocket below it
        sack(b, f, &[[h(0.9), 4.3, 6.2, 2.4], [h(1.4), 4.3, 6.9, 2.7], [h(4.2), 4.3, 6.7, 2.7], [h(4.9), 4.3, 5.8, 2.3]], main.scaled(0.93));
        for s in [-1.0f32, 1.0] {
            // straps with their buckles
            cord(b, f, &[[2.6, h(9.8), s * 1.7], [4.9, h(8.6), s * 1.7], [5.6, h(6.4), s * 1.7], [5.75, h(4.7), s * 1.7]], 0.36, leather);
            b.mat = MAT_ENAMEL;
            cord(b, f, &[[5.95, h(5.5), s * 1.7 - 0.55], [5.95, h(5.5), s * 1.7 + 0.55]], 0.3, steel);
            b.mat = MAT_CLOTH;
            if aside {
                let g = swung(f, 0.4, 0.0, s * 3.3, 0.0);
                sack(b, &g, &[[h(1.2), -1.9, 1.9, 0.9], [h(1.8), -2.1, 2.1, 1.15], [h(4.8), -2.1, 2.1, 1.15], [h(5.7), -1.6, 1.6, 0.7]], main.scaled(0.9));
            }
        }
    }
    if aside {
        // a blanket rolled up on top, tied on
        let z = h(9.9) + 0.45;
        let roll: Vec<Vec3> = [-4.2f32, -3.9, 3.9, 4.2].iter().map(|d| f.at(-0.4, z, *d)).collect();
        tube(b, &roll, &[1.1, 1.5, 1.5, 1.1], 9, dark);
        for s in [-1.0f32, 1.0] {
            let band: Vec<Vec3> = [2.05f32, 1.55].iter().map(|d| f.at(-0.4, z, s * *d)).collect();
            tube(b, &band, &[1.62, 1.62], 9, leather);
        }
    } else {
        cord(b, f, &[[-3.4, 9.8, -1.2], [-3.6, 11.3, -0.7], [-3.6, 11.3, 0.7], [-3.4, 9.8, 1.2]], 0.3, leather);
    }
    for s in [-1.0f32, 1.0] {
        cord(b, f, &[[-3.6, h(8.6), s * 1.5], [-5.7, h(7.0), s * 1.9], [-6.0, h(4.2), s * 2.5], [-3.9, h(1.2), s * 3.0]], 0.42, leather);
    }
}

// ---- hats ---------------------------------------------------------------------------------------------------------------

fn round(f: &Local, r: f32, h: f32, k: usize, sides: usize) -> Vec3 {
    let t = (k as f32) * (TAU / (sides as f32));
    f.at(r * cos(t), h, r * sin(t))
}

// A crown: each of its bands (radius, height) to the next, every other gore a little darker.
fn crown(b: &mut Batch, f: &Local, bands: &[[f32; 2]], sides: usize, wide: usize, col: Color, other: Color) {
    let inside = f.at(0.0, bands[0][1], 0.0);
    for n in 0..bands.len() - 1 {
        let (p, q) = (bands[n], bands[n + 1]);
        for k in 0..sides {
            let c = if (k / wide) % 2 == 0 { col } else { other };
            quad_pts(b, round(f, p[0], p[1], k, sides), round(f, p[0], p[1], k + 1, sides), round(f, q[0], q[1], k + 1, sides), round(f, q[0], q[1], k, sides), inside, c);
        }
    }
}

fn cap(b: &mut Batch, f: &Local) {
    let [main, _, dark] = hues(item::CAP);
    crown(b, f, &[[4.7, 0.1], [4.85, 1.1]], 12, 1, main.scaled(0.78), main.scaled(0.78));
    crown(b, f, &[[4.8, 1.1], [4.6, 2.5], [3.5, 3.8], [1.7, 4.5], [0.0, 4.65]], 12, 2, main, main.scaled(0.9));
    crown(b, f, &[[0.6, 4.5], [0.5, 4.8], [0.0, 4.8]], 6, 1, dark, dark);
    // the peak, bent down at its sides
    let at = |k: usize, out: bool| {
        let t = -1.05 + 2.1 * (k as f32) / 6.0;
        let bend = 1.1 - 0.75 * (t / 1.05) * (t / 1.05);
        if out { f.at(3.9 + 3.6 * cos(t * 1.25).max(0.0), bend * 0.72, 4.5 * sin(t)) } else { f.at(4.6 * cos(t), bend, 4.6 * sin(t)) }
    };
    for k in 0..6 {
        sheet(b, [at(k, false), at(k + 1, false), at(k + 1, true), at(k, true)], dark);
    }
}

fn beanie(b: &mut Batch, f: &Local) {
    let main = hues(item::BEANIE)[0];
    // the knit's ribs, and the edge turned up
    crown(b, f, &[[4.5, 1.9], [4.55, 2.9], [3.9, 3.9], [2.2, 4.6], [0.0, 4.75]], 20, 1, main, main.scaled(0.82));
    crown(b, f, &[[4.6, 0.0], [4.95, 0.4], [4.95, 1.9], [4.5, 2.3]], 20, 1, main.scaled(0.92), main.scaled(0.72));
}

fn boonie(b: &mut Batch, f: &Local) {
    let [main, _, dark] = hues(item::BOONIE);
    crown(b, f, &[[4.5, 0.6], [4.45, 3.3], [3.7, 4.3], [0.0, 4.45]], 12, 3, main, main.scaled(0.93));
    crown(b, f, &[[4.62, 1.0], [4.62, 1.9], [4.4, 1.95]], 12, 1, dark, dark);
    // a brim that has been sat on
    let edge = |k: usize| {
        let t = (k as f32) * (TAU / 16.0);
        f.at(7.7 * cos(t), 0.5 + 0.42 * sin(t * 2.0 + 0.6) + 0.18 * sin(t * 5.0), 7.7 * sin(t))
    };
    for k in 0..16 {
        sheet(b, [round(f, 4.4, 0.95, k, 16), round(f, 4.4, 0.95, k + 1, 16), edge(k + 1), edge(k)], main.scaled(if k % 2 == 0 { 0.9 } else { 0.86 }));
    }
}

// It stands on its rim, the strap out beside it.
fn helmet(b: &mut Batch, f: &Local) {
    let [main, strap, dark] = hues(item::HELMET);
    b.mat = MAT_PLAIN;
    crown(b, f, &[[5.3, 0.1], [5.35, 1.0]], 12, 1, dark, dark);
    crown(b, f, &[[5.25, 1.0], [5.0, 2.6], [4.1, 4.1], [2.4, 5.0], [0.0, 5.2]], 12, 3, main, main.scaled(0.92));
    b.mat = MAT_CLOTH;
    strip(b, f, [3.6, 3.8], [4.2, 5.2], 0.6, 0.12, strap);
    strip(b, f, [4.2, 5.2], [0.4, 5.3], 0.6, 0.12, strap);
}

// Folded to a triangle and once more.
fn bandana(b: &mut Batch, f: &Local) {
    let main = hues(item::BANDANA)[0];
    fold(b, f, [-4.4, 4.4], [-2.8, 2.8], [0.0, 0.7], main.scaled(0.86));
    fold(b, f, [-3.4, 2.9], [-2.3, 1.7], [0.7, 1.2], main);
}

// They lie on their lenses' lower edge, the sides folded in behind.
fn sunglasses(b: &mut Batch, f: &Local) {
    let lens = hues(item::SUNGLASSES)[0];
    b.mat = MAT_ENAMEL;
    for s in [-1.0f32, 1.0] {
        let (near, far) = (s * 0.4, s * 3.2);
        sheet(b, [f.at(0.0, 0.1, near), f.at(0.0, 0.1, far), f.at(0.35, 1.5, far), f.at(0.35, 1.6, near)], lens);
        sheet(b, [f.at(0.35, 1.45, far), f.at(0.35, 1.2, far), f.at(1.1, 1.0, -far * 0.7), f.at(1.1, 1.25, -far * 0.7)], lens.scaled(0.8));
    }
    sheet(b, [f.at(0.3, 1.25, -0.45), f.at(0.3, 1.25, 0.45), f.at(0.35, 1.6, 0.45), f.at(0.35, 1.6, -0.45)], lens);
}
